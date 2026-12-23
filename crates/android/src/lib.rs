//! `libmdm.so`: Mister Download Manager on Android. The Android project (android/) runs it in a
//! GameActivity (`MainActivity`), whose native thread starts here, in [`android_main`]: the app's
//! folders are set, HTTPS is given Android's certificate checks, the helper programs the APK
//! carries are unpacked, and then the app runs as on the desktop (`mdm_app::android::run`).

#![cfg(target_os = "android")]
// `android_main` is an exported C function and the activity's folders come through JNI: this
// crate is Android's FFI, as win32.rs is Windows'.
#![allow(unsafe_code)]

use std::path::PathBuf;

mod browser;

use egui_winit::winit::platform::android::activity::AndroidApp;
use jni::objects::{JObject, JString, JValue};
use jni::{Env, JavaVM, jni_sig, jni_str};

/// The activity's native thread (android-activity calls it once the activity is created): the
/// app until the activity ends.
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("mdm"),
    );
    // The activity hears how the start-up goes (android/…/Startup.kt): a stage, the first frame,
    // or why it stopped. Set before anything can fail, and independent of the Host, which
    // MainActivity gives only after this thread has started (a fast start drew its first frames
    // before it, and the old `ready` call through the Host found none and was lost: the launch
    // screen stayed, the blue window).
    install_reporter(&app);
    mdm_app::android::set_startup_reporter(Box::new(report));
    if let Some(reporter) = REPORTER.get() {
        reporter.stage("engine-starting");
    }
    // A panic must not leave the activity with a launch screen and no engine: it is caught here
    // (this frame is Rust's, so nothing unwinds into GameActivity's C++), logged, and reported.
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| start(app)));
    if let Err(payload) = outcome {
        let why = panic_text(payload.as_ref());
        log::error!("the app's start-up panicked: {why}");
        if let Some(reporter) = REPORTER.get() {
            reporter.failed("engine-starting", &why);
        }
    }
}

/// The app until the activity ends, as [`android_main`] runs it: every way it can stop is
/// reported to the activity, so none of them leaves an empty window.
fn start(app: AndroidApp) {
    let folders = match folders(&app) {
        Ok(f) => f,
        Err(e) => {
            log::error!("the activity's folders: {e}");
            // The stage names are StartupMachine's (Startup.kt shows them in the phone's
            // language): the folders are part of starting the engine.
            report(mdm_app::android::StartupReport::Failed {
                stage: "engine-starting",
                why: &e,
            });
            return;
        }
    };
    // The list, settings and logs: the app's private files; downloads: the phone's Download
    // folder; yt-dlp's Python, ffmpeg, QuickJS and 7-Zip from the APK, unpacked.
    use_folders(&folders);
    report(mdm_app::android::StartupReport::Stage("ui-initializing"));
    if let Err(e) = mdm_app::android::run(app) {
        log::error!("the app stopped: {e}");
        if !mdm_app::android::ending() {
            report(mdm_app::android::StartupReport::Failed {
                stage: "ui-initializing",
                why: &e.to_string(),
            });
        }
    } else if !mdm_app::android::ending() {
        // The window loop ended without the activity asking it to: the interface would stay as
        // it was drawn, with nothing behind it.
        log::warn!("the engine stopped before the window closed");
        report(mdm_app::android::StartupReport::Failed {
            stage: "ui-initializing",
            why: "the engine stopped before the window closed",
        });
    }
}

/// A panic's message, for the activity's error screen and the log.
fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&'static str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "a panic with no message".to_owned()
    }
}

/// The activity's start-up reports (android/…/Startup.kt): `MainActivity.startupStage`,
/// `startupReady` and `startupFailed`. Held as the activity's global reference and the VM, so a
/// report can be made from any thread (the app's, a panicking one), before or after the Host.
struct Reporter {
    vm: JavaVM,
    activity: jni::refs::Global<JObject<'static>>,
}

static REPORTER: std::sync::OnceLock<Reporter> = std::sync::OnceLock::new();

/// Gives the start-up reports a way to the activity, once per process.
fn install_reporter(app: &AndroidApp) {
    if REPORTER.get().is_some() {
        return;
    }
    // SAFETY: android-activity's JavaVM and its activity, a global reference that outlives this.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    let attached = vm.attach_current_thread(|env| -> jni::errors::Result<_> {
        let activity = unsafe { JObject::from_raw(env, app.activity_as_ptr().cast()) };
        env.new_global_ref(&activity)
    });
    match attached {
        Ok(activity) => {
            let _ = REPORTER.set(Reporter { vm, activity });
        }
        Err(e) => log::warn!("the activity can't be told of the start-up: {e}"),
    }
}

impl Reporter {
    /// One call into the activity. A failure is logged, never raised: a report must not break
    /// the start-up it reports on.
    fn call<F>(&self, what: &str, f: F)
    where
        F: FnOnce(&mut Env, &JObject<'_>) -> jni::errors::Result<()>,
    {
        let done = self.vm.attach_current_thread(|env| f(env, &self.activity));
        if let Err(e) = done {
            log::warn!("the activity's {what} report: {e}");
        }
    }

    fn stage(&self, stage: &str) {
        self.call("stage", |env, activity| {
            let stage = env.new_string(stage)?;
            env.call_method(
                activity,
                jni_str!("startupStage"),
                jni_sig!("(Ljava/lang/String;)V"),
                &[JValue::Object(&stage)],
            )?;
            Ok(())
        });
    }

    fn first_frame(&self) {
        self.call("first frame", |env, activity| {
            env.call_method(activity, jni_str!("startupReady"), jni_sig!("()V"), &[])?;
            Ok(())
        });
    }

    fn failed(&self, stage: &str, why: &str) {
        self.call("failure", |env, activity| {
            let stage = env.new_string(stage)?;
            let why = env.new_string(why)?;
            env.call_method(
                activity,
                jni_str!("startupFailed"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V"),
                &[JValue::Object(&stage), JValue::Object(&why)],
            )?;
            Ok(())
        });
    }
}

/// mdm_app's start-up reports, made into the activity's calls.
fn report(report: mdm_app::android::StartupReport<'_>) {
    use mdm_app::android::StartupReport;
    let Some(reporter) = REPORTER.get() else {
        return;
    };
    match report {
        StartupReport::Stage(stage) => reporter.stage(stage),
        StartupReport::FirstFrame => reporter.first_frame(),
        StartupReport::Failed { stage, why } => reporter.failed(stage, why),
    }
}

/// Where the app keeps and finds things.
struct Folders {
    /// `getFilesDir()/mdm`: the list, settings, logs, the helpers once unpacked.
    data: PathBuf,
    /// `getCacheDir()`: temporary files.
    cache: PathBuf,
    /// `getApplicationInfo().nativeLibraryDir`: the programs the APK carries.
    native_lib: PathBuf,
    /// The phone's Download folder (`Environment.getExternalStoragePublicDirectory`).
    downloads: Option<PathBuf>,
}

/// The activity's folders, and HTTPS given Android's own certificate checks (and the user's
/// CAs) while the activity is at hand.
fn folders(app: &AndroidApp) -> Result<Folders, String> {
    let data = app
        .internal_data_path()
        .ok_or("no internal data folder")?
        .join("mdm");
    // SAFETY: android-activity's JavaVM and its activity, a global reference that outlives this.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| -> jni::errors::Result<Result<Folders, String>> {
        // SAFETY: the activity's global reference, valid while the activity lives; not deleted.
        let activity = unsafe { JObject::from_raw(env, app.activity_as_ptr().cast()) };
        context_folders(env, activity, data)
    })
    .map_err(|e| e.to_string())?
}

/// A context's folders (the activity's, or the application's for a start without a screen,
/// [`Java_com_misterdownloadmanager_android_Headless_nativeStart`]), `data` the app's own, and
/// HTTPS given Android's own certificate checks (and the user's CAs).
fn context_folders<'local>(
    env: &mut Env<'local>,
    context: JObject<'local>,
    data: PathBuf,
) -> jni::errors::Result<Result<Folders, String>> {
    let native_lib = native_library_dir(env, &context)?;
    let cache = cache_dir(env, &context)?;
    let downloads = public_downloads(env).ok();
    if let Err(e) = rustls_platform_verifier::android::init_with_env(env, context) {
        return Ok(Err(format!("certificate checks: {e}")));
    }
    Ok(Ok(Folders {
        data,
        cache,
        native_lib,
        downloads,
    }))
}

/// Where the app keeps its files once its folders are known: the list, settings and logs in its
/// private files, downloads in the phone's Download folder (MDM's own folder in it), and the
/// helpers the APK carries unpacked on a thread of their own.
fn use_folders(folders: &Folders) {
    mdm_ipc::set_data_dir(folders.data.clone());
    if let Some(public) = &folders.downloads {
        mdm_app::android::set_downloads_dir(public.join("MisterDownloadManager"));
    }
    mdm_tools::android::init(&folders.native_lib, &folders.data, &folders.cache);
}

/// `context.getFilesDir().getAbsolutePath()`: android-activity's `internal_data_path`.
fn files_dir(env: &mut Env, context: &JObject) -> jni::errors::Result<PathBuf> {
    let dir = env
        .call_method(
            context,
            jni_str!("getFilesDir"),
            jni_sig!("()Ljava/io/File;"),
            &[],
        )?
        .l()?;
    let path = env
        .call_method(
            &dir,
            jni_str!("getAbsolutePath"),
            jni_sig!("()Ljava/lang/String;"),
            &[],
        )?
        .l()?;
    let path = env.cast_local::<JString>(path)?;
    Ok(PathBuf::from(path.try_to_string(env)?))
}

/// `Headless.nativeStart(context, platform, at, start)`: the Scheduler's alarm went off with no
/// app running in this process (#2515, android/…/Alarms.kt): the app starts without a screen,
/// for the queue that starts at `start` (its alarm set for `at`; seconds since 1970, UTC), in
/// MDM's foreground download service, on a thread of its own
/// ([`mdm_app::android::run_headless`]). 1 once it is on its way, 0 when it couldn't start.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_Headless_nativeStart<'local>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    context: JObject<'local>,
    platform: JObject<'local>,
    at: jni::sys::jlong,
    start: jni::sys::jlong,
) -> jni::sys::jint {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("mdm"),
    );
    env.with_env(|env| -> jni::errors::Result<jni::sys::jint> {
        let host = JavaHost {
            vm: env.get_java_vm()?,
            platform: env.new_global_ref(&platform)?,
        };
        mdm_app::android::set_host(std::sync::Arc::new(host));
        let data = files_dir(env, &context)?.join("mdm");
        let folders = match context_folders(env, context, data)? {
            Ok(f) => f,
            Err(e) => {
                log::error!("the app's folders, for the Scheduler's alarm: {e}");
                return Ok(0);
            }
        };
        use_folders(&folders);
        let spawned = std::thread::Builder::new()
            .name("headless".into())
            .spawn(move || {
                let outcome =
                    std::panic::catch_unwind(|| mdm_app::android::run_headless(at, start));
                match outcome {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => log::error!("the app didn't start for the queue: {e}"),
                    Err(p) => log::error!(
                        "the app's start for the queue panicked: {}",
                        panic_text(p.as_ref())
                    ),
                }
            });
        Ok(jni::sys::jint::from(spawned.is_ok()))
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `Headless.nativeAlarm(at, start)`: the Scheduler's alarm went off while the app runs in this
/// process (its screen open or in the background): it is ticked through the start
/// ([`mdm_app::android::alarm`]).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_Headless_nativeAlarm(
    _env: *mut jni::sys::JNIEnv,
    _this: jni::sys::jobject,
    at: jni::sys::jlong,
    start: jni::sys::jlong,
) {
    mdm_app::android::alarm(at, start);
}

/// `MainActivity.nativeStartQueue(name)`: a queue's due notice tapped
/// ([`mdm_app::android::start_queue_asked`]).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_MainActivity_nativeStartQueue<
    'local,
>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    name: JString<'local>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let name = name.try_to_string(env)?;
        mdm_app::android::start_queue_asked(&name);
        Ok(())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `context.getApplicationInfo().nativeLibraryDir`.
fn native_library_dir(env: &mut Env, context: &JObject) -> jni::errors::Result<PathBuf> {
    let info = env
        .call_method(
            context,
            jni_str!("getApplicationInfo"),
            jni_sig!("()Landroid/content/pm/ApplicationInfo;"),
            &[],
        )?
        .l()?;
    let dir = env
        .get_field(
            &info,
            jni_str!("nativeLibraryDir"),
            jni_sig!("Ljava/lang/String;"),
        )?
        .l()?;
    let dir = env.cast_local::<JString>(dir)?;
    Ok(PathBuf::from(dir.try_to_string(env)?))
}

/// `Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)`.
fn public_downloads(env: &mut Env) -> jni::errors::Result<PathBuf> {
    let kind = env.new_string("Download")?;
    let dir = env
        .call_static_method(
            jni_str!("android/os/Environment"),
            jni_str!("getExternalStoragePublicDirectory"),
            jni_sig!("(Ljava/lang/String;)Ljava/io/File;"),
            &[JValue::Object(&kind)],
        )?
        .l()?;
    let path = env
        .call_method(
            &dir,
            jni_str!("getAbsolutePath"),
            jni_sig!("()Ljava/lang/String;"),
            &[],
        )?
        .l()?;
    let path = env.cast_local::<JString>(path)?;
    Ok(PathBuf::from(path.try_to_string(env)?))
}

/// `context.getCacheDir().getAbsolutePath()`.
fn cache_dir(env: &mut Env, context: &JObject) -> jni::errors::Result<PathBuf> {
    let dir = env
        .call_method(
            context,
            jni_str!("getCacheDir"),
            jni_sig!("()Ljava/io/File;"),
            &[],
        )?
        .l()?;
    let path = env
        .call_method(
            &dir,
            jni_str!("getAbsolutePath"),
            jni_sig!("()Ljava/lang/String;"),
            &[],
        )?
        .l()?;
    let path = env.cast_local::<JString>(path)?;
    Ok(PathBuf::from(path.try_to_string(env)?))
}

/// `MainActivity.nativeBack()`: the system's back gesture or button reached the activity's back
/// dispatcher (Android 13 and later send no key for it); the app closes the window in front.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_MainActivity_nativeBack(
    _env: *mut jni::sys::JNIEnv,
    _this: jni::sys::jobject,
) {
    mdm_app::android::back_pressed();
}

/// `MainActivity.nativeEnding()`: the activity is being destroyed. Its native side then waits for
/// `android_main` to return, so the app closes first (`mdm_app::android::activity_ending`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_MainActivity_nativeEnding(
    _env: *mut jni::sys::JNIEnv,
    _this: jni::sys::jobject,
) {
    mdm_app::android::activity_ending();
}

/// `MainActivity.nativeDetached()`: the activity is destroyed while downloads run, and the app
/// goes on without a screen (`mdm_app::android::activity_detached`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_MainActivity_nativeDetached(
    _env: *mut jni::sys::JNIEnv,
    _this: jni::sys::jobject,
) {
    mdm_app::android::activity_detached();
}

/// `MainActivity.nativeHost(platform)`: Kotlin's `Platform` (the keystore, exact alarms, wake
/// locks and the downloads' foreground service), given to the app as its host once per process.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_MainActivity_nativeHost<'local>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    platform: JObject<'local>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let host = JavaHost {
            vm: env.get_java_vm()?,
            platform: env.new_global_ref(&platform)?,
        };
        mdm_app::android::set_host(std::sync::Arc::new(host));
        Ok(())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// The Kotlin `Platform` (android/…/Platform.kt), called from the app's threads.
struct JavaHost {
    vm: JavaVM,
    platform: jni::refs::Global<JObject<'static>>,
}

impl JavaHost {
    /// `platform.call(what, a, b, c, d)`, Platform's one entry: it answers `ok:<value>`, `none`
    /// (or null), or `err:<why>`.
    fn call(&self, what: &str, args: [Option<&str>; 4]) -> Result<Option<String>, String> {
        let text = self
            .vm
            .attach_current_thread(|env| -> jni::errors::Result<Option<String>> {
                let what = env.new_string(what)?;
                let mut strings = Vec::new();
                for a in args {
                    strings.push(match a {
                        Some(a) => env.new_string(a)?,
                        None => JString::default(),
                    });
                }
                let out = env
                    .call_method(
                        &self.platform,
                        jni_str!("call"),
                        jni_sig!(
                            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;"
                        ),
                        &[
                            JValue::Object(&what),
                            JValue::Object(&strings[0]),
                            JValue::Object(&strings[1]),
                            JValue::Object(&strings[2]),
                            JValue::Object(&strings[3]),
                        ],
                    )?
                    .l()?;
                if out.is_null() {
                    return Ok(None);
                }
                let out = env.cast_local::<JString>(out)?;
                Ok(Some(out.try_to_string(env)?))
            })
            .map_err(|e| e.to_string())?;
        match text.as_deref() {
            None | Some("none") => Ok(None),
            Some(t) => match t.split_once(':') {
                Some(("ok", value)) => Ok(Some(value.to_owned())),
                Some(("err", why)) => Err(why.to_owned()),
                _ => Err(format!("unexpected answer: {t}")),
            },
        }
    }
}

impl mdm_app::android::Host for JavaHost {
    fn keychain(
        &self,
        op: &str,
        service: &str,
        account: &str,
        secret: Option<&str>,
    ) -> Result<Option<String>, String> {
        self.call("keychain", [Some(op), Some(service), Some(account), secret])
    }

    fn wake_at(&self, alarm: Option<&mdm_app::android::Alarm>) -> Result<(), String> {
        // `at,start` (seconds since 1970, UTC), the queue, and its notices' words (JSON).
        let times = alarm.map(|a| format!("{},{}", a.at, a.start));
        let kind = self.call(
            "wakeAt",
            [
                times.as_deref(),
                alarm.map(|a| a.queue.as_str()),
                alarm.map(|a| a.words.as_str()),
                None,
            ],
        )?;
        // Settings → Alarms & reminders doesn't allow MDM's exact alarms (#2476).
        if kind.as_deref() == Some("inexact") {
            log::info!(
                "the start time's alarm is inexact (Alarms & reminders is off for MDM): \
                 with MDM closed it offers a notice"
            );
        }
        Ok(())
    }

    fn keep_awake(&self, reason: Option<&str>) -> bool {
        self.call("keepAwake", [reason, None, None, None]).is_ok()
    }

    fn to_back(&self) -> bool {
        self.call("toBack", [None; 4]).is_ok()
    }

    fn downloads(&self, json: &str) {
        if let Err(e) = self.call("downloads", [Some(json), None, None, None]) {
            log::warn!("the downloads' notifications: {e}");
        }
    }

    fn pick(&self, kind: &str, dir: Option<&str>) -> Option<String> {
        match self.call("pick", [Some(kind), dir, None, None]) {
            Ok(path) => path,
            Err(e) => {
                log::warn!("the picker: {e}");
                None
            }
        }
    }

    fn clipboard(&self, op: &str, text: Option<&str>) -> Result<Option<String>, String> {
        self.call("clipboard", [Some(op), text, None, None])
    }

    fn status(&self, line: &str, stop: &str) {
        if let Err(e) = self.call("status", [Some(line), Some(stop), None, None]) {
            log::warn!("the downloads' notification: {e}");
        }
    }

    fn open(&self, kind: &str, target: &str) -> Result<(), String> {
        self.call("open", [Some(kind), Some(target), None, None])
            .map(|_| ())
    }

    fn doc(&self, op: &str, path: &str, arg: Option<&str>) -> Result<Option<String>, String> {
        self.call("doc", [Some(op), Some(path), arg, None])
    }

    fn doc_file(&self, op: &str, path: &str, write: bool) -> Result<Option<std::fs::File>, String> {
        let mode = if write { "rw" } else { "r" };
        let Some(fd) = self.call("doc", [Some(op), Some(path), Some(mode), None])? else {
            return Ok(None);
        };
        let fd: std::os::fd::RawFd = fd
            .parse()
            .ok()
            .filter(|fd| *fd >= 0)
            .ok_or_else(|| format!("not a file descriptor: {fd}"))?;
        // SAFETY: Docs.kt detached this descriptor from its ParcelFileDescriptor for us
        // (`detachFd`): it is open, and nothing else owns or closes it.
        Ok(Some(unsafe {
            <std::fs::File as std::os::fd::FromRawFd>::from_raw_fd(fd)
        }))
    }

    fn restart(&self) {
        if let Err(e) = self.call("restart", [None; 4]) {
            log::warn!("starting the app again: {e}");
        }
    }

    fn browser(
        &self,
        op: &str,
        a: Option<&str>,
        b: Option<&str>,
    ) -> Result<Option<String>, String> {
        self.call("browser", [Some(op), a, b, None])
    }

    fn ui(&self, what: &str, arg: Option<&str>) {
        if let Err(e) = self.call(what, [arg, None, None, None]) {
            log::warn!("the activity's {what}: {e}");
        }
    }

    fn selection_bar(&self, rect: Option<[i32; 4]>, items: &str, text: &str, editable: bool) {
        let rect = rect.map(|[l, t, r, b]| format!("{l},{t},{r},{b}"));
        let editable = if editable { "1" } else { "0" };
        if let Err(e) = self.call(
            "selectionBar",
            [rect.as_deref(), Some(items), Some(text), Some(editable)],
        ) {
            log::warn!("selection toolbar: {e}");
        }
    }

    fn query(&self, what: &str, arg: Option<&str>) -> Result<Option<String>, String> {
        self.call(what, [arg, None, None, None])
    }

    fn exit(&self) {
        if let Err(e) = self.call("exit", [None; 4]) {
            log::warn!("ending the app: {e}");
        }
    }

    fn version(&self) -> Option<String> {
        match self.call("version", [None; 4]) {
            Ok(v) => v,
            Err(e) => {
                log::warn!("the app's version: {e}");
                None
            }
        }
    }
}

/// `MainActivity.nativeEditorAction()`: the soft keyboard's action key (Done, Go), which the
/// app takes as Enter (`mdm_app::android::editor_action`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_MainActivity_nativeEditorAction(
    _env: *mut jni::sys::JNIEnv,
    _this: jni::sys::jobject,
) {
    mdm_app::android::editor_action();
}

/// `MainActivity.nativeSelection(what, text)`: the text selection toolbar's tap, or a text an
/// app gave back for the selection (`mdm_app::android::selection_action`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_MainActivity_nativeSelection<
    'local,
>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    what: JString<'local>,
    text: JString<'local>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let what = what.try_to_string(env)?;
        let text = if text.is_null() {
            None
        } else {
            Some(text.try_to_string(env)?)
        };
        mdm_app::android::selection_action(&what, text);
        Ok(())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `MainActivity.nativeLinks(text)`: text another app handed MDM (Share, or a link opened with
/// it); its links go to the app ([`mdm_app::android::links_given`]).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_MainActivity_nativeLinks<'local>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    text: JString<'local>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let text = text.try_to_string(env)?;
        mdm_app::android::links_given(&text);
        Ok(())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `MainActivity.nativeHanded(json)`: a download another app handed over, with what came with it
/// ([`mdm_app::android::handed`]).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_MainActivity_nativeHanded<'local>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    json: JString<'local>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let json = json.try_to_string(env)?;
        mdm_app::android::handed::given(&json);
        Ok(())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `StopReceiver.nativeStopAll()`: the service's notification's Stop All. The downloads stop at
/// once, the app in front or not (`mdm_app::android::notices`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_StopReceiver_nativeStopAll(
    _env: *mut jni::sys::JNIEnv,
    _this: jni::sys::jobject,
) {
    mdm_app::android::notices::stop_all();
}

/// `StopReceiver.nativeResume(id)`: a paused download's notification's Resume (the window
/// resumes it, `mdm_app::android::notices::take_resumes`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_StopReceiver_nativeResume(
    _env: *mut jni::sys::JNIEnv,
    _this: jni::sys::jobject,
    id: jni::sys::jlong,
) {
    if let Ok(id) = u64::try_from(id) {
        mdm_app::android::notices::resume(id);
    }
}

/// `StopReceiver.nativeCancel(id)`: a download's notification's Cancel.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_StopReceiver_nativeCancel(
    _env: *mut jni::sys::JNIEnv,
    _this: jni::sys::jobject,
    id: jni::sys::jlong,
) {
    if let Ok(id) = u64::try_from(id) {
        mdm_app::android::notices::cancel(id);
    }
}

/// `StopReceiver.nativeStop(id)`: a download's own notification's Stop.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_StopReceiver_nativeStop(
    _env: *mut jni::sys::JNIEnv,
    _this: jni::sys::jobject,
    id: jni::sys::jlong,
) {
    // A notification's id is a download's; a negative one is none of them.
    if let Ok(id) = u64::try_from(id) {
        mdm_app::android::notices::stop(id);
    }
}

/// `MainActivity.nativeFile(path)`: a `.torrent` another app handed MDM, copied into the app's
/// cache ([`mdm_app::android::file_given`]).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_MainActivity_nativeFile<'local>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    path: JString<'local>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let path = path.try_to_string(env)?;
        mdm_app::android::file_given(&path);
        Ok(())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `MainActivity.nativeTestDownload(url)`: the emulator's smoke test, in a debug build only
/// (`MainActivity` checks): `url` downloaded at once ([`mdm_app::android::test_download`]).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_MainActivity_nativeTestDownload<
    'local,
>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    url: JString<'local>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let url = url.try_to_string(env)?;
        mdm_app::android::test_download(&url);
        Ok(())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `MainActivity.nativeTestQueue(urls)`: the emulator's queue test, in a debug build only
/// (`MainActivity` checks): the addresses (separated by spaces) added to the main queue, which
/// starts ([`mdm_app::android::test_queue`]).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_MainActivity_nativeTestQueue<
    'local,
>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    urls: JString<'local>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let urls = urls.try_to_string(env)?;
        mdm_app::android::test_queue(&urls);
        Ok(())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `MainActivity.nativeDisplay(density, fontScale, animatorScale)`: the display's density, the
/// user's font scale and the animations' scale (0: "Remove animations"), at the start and at
/// each configuration change ([`mdm_app::android::display_changed`]).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_MainActivity_nativeDisplay(
    _env: *mut jni::sys::JNIEnv,
    _this: jni::sys::jobject,
    density: jni::sys::jfloat,
    font_scale: jni::sys::jfloat,
    animator_scale: jni::sys::jfloat,
) {
    mdm_app::android::display_changed(density, font_scale, animator_scale);
}

/// `MainActivity.nativeInsets(top, bottom, left, right)`: the system bars' and the cutout's
/// insets over the window, in pixels ([`mdm_app::android::insets_changed`]).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_MainActivity_nativeInsets(
    _env: *mut jni::sys::JNIEnv,
    _this: jni::sys::jobject,
    top: jni::sys::jint,
    bottom: jni::sys::jint,
    left: jni::sys::jint,
    right: jni::sys::jint,
) {
    mdm_app::android::insets_changed(top, bottom, left, right);
}

/// `MainActivity.nativeKeyboard(px)`: the soft keyboard's height over the window
/// ([`mdm_app::android::keyboard_changed`]).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_MainActivity_nativeKeyboard(
    _env: *mut jni::sys::JNIEnv,
    _this: jni::sys::jobject,
    px: jni::sys::jint,
) {
    mdm_app::android::keyboard_changed(px);
}

/// `MainActivity.nativeVisible(visible)`: `onStart` (true) and `onStop` (false)
/// ([`mdm_app::android::visible_changed`]).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_MainActivity_nativeVisible(
    _env: *mut jni::sys::JNIEnv,
    _this: jni::sys::jobject,
    visible: jni::sys::jint,
) {
    // An int (1 in front, 0 not): jboolean's Rust type differs between jni-sys versions.
    mdm_app::android::visible_changed(visible != 0);
}
