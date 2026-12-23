//! Android's platform calls, which `unix.rs` re-exports under the names the rest of the app calls
//! on Linux and macOS (as `win32.rs` holds Windows'). What only Java can do there (the keystore,
//! exact alarms, wake locks) the Android app does for the core through a [`Host`], given once at
//! its start ([`set_host`]).
//!
//! Built on this system too with the `android-core` feature, so its tests run here:
//! `cargo test -p mdm-app --features android-core --lib android`.
//!
//! [`run`] is the app on Android: the desktop's start-up (lib.rs `app`) without what a phone has
//! no use for, and eframe's window on the Android app's activity.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

pub mod handed;
pub mod notices;
// The full edition's own updater: not in the Google Play edition (build.rs, edition.rs).
#[cfg(self_update)]
pub mod selfupdate;

/// What the window does, done without a window: while the activity is in the background
/// (stopped, its window taken away), eframe runs no pass, and nothing would start a queue's next
/// download, finish a completed one or run the Scheduler. This thread ticks the app as the
/// desktop's headless mode does (`App::tick` in a pass of its own context), as long as there is
/// such work, and the transfer job or service keeps the process running meanwhile.
#[cfg(target_os = "android")]
mod background {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Condvar, Mutex, Weak};
    use std::time::Duration;

    /// Whether the activity is in front (started); false once it is stopped.
    static VISIBLE: AtomicBool = AtomicBool::new(true);
    static WAKE: (Mutex<()>, Condvar) = (Mutex::new(()), Condvar::new());
    /// How many times it has been started.
    static STARTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    /// `MainActivity.onStart` (true) and `onStop` (false).
    pub fn visible(on: bool) {
        if on {
            STARTS.fetch_add(1, Ordering::SeqCst);
        }
        VISIBLE.store(on, Ordering::SeqCst);
        WAKE.1.notify_all();
    }

    /// Whether the activity is in front.
    pub fn in_front() -> bool {
        VISIBLE.load(Ordering::SeqCst)
    }

    /// How many times the activity has been started: whether the person was away since.
    #[cfg(self_update)]
    pub fn starts() -> u64 {
        STARTS.load(Ordering::SeqCst)
    }

    pub fn start(app: Weak<Mutex<crate::app::App>>) {
        let spawned = std::thread::Builder::new()
            .name("background".into())
            .spawn(move || run(&app));
        if let Err(e) = spawned {
            tracing::warn!("the background runner didn't start: {e}");
        }
    }

    /// The activity was destroyed while downloads ran, and the app goes on without a screen
    /// (`MainActivity.onDestroy`, #2200): once nothing has run for [`END_AFTER`], it ends.
    static DETACHED: AtomicBool = AtomicBool::new(false);

    /// How long the app stays without a screen once nothing downloads, before it ends: a tick
    /// or two for a queue's next start. Short: once the transfer job or service is gone,
    /// Android freezes the process within about ten seconds (Android 14's cached-app freezer),
    /// and it would end only when thawed.
    const END_AFTER: Duration = Duration::from_secs(3);

    /// `MainActivity.onDestroy` with downloads running ([`DETACHED`]).
    pub fn detached() {
        DETACHED.store(true, Ordering::SeqCst);
        WAKE.1.notify_all();
    }

    /// A queue's start time is near (the Scheduler's alarm went off, #2515): until this instant
    /// the app is ticked whether anything runs or not, so the Scheduler sees the start come and
    /// starts the queue; without a screen, the app doesn't end before it. With the local time
    /// the alarm was set for, which the Scheduler's clock starts from in an app that hasn't
    /// ticked yet (one started for the alarm, [`super::run_headless`]): a start that came while
    /// it was starting still counts.
    static DUE: Mutex<Option<(std::time::Instant, Option<chrono::NaiveDateTime>)>> =
        Mutex::new(None);

    /// The Scheduler's alarm: ticked until `until`, its clock from `since` if it has none yet.
    pub fn due(until: std::time::Instant, since: Option<chrono::NaiveDateTime>) {
        let mut due = DUE.lock().unwrap_or_else(|e| e.into_inner());
        // Two alarms close together: the later end, the earlier clock.
        let until = due.map_or(until, |(u, _)| u.max(until));
        let since = match (due.and_then(|(_, s)| s), since) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        *due = Some((until, since));
        drop(due);
        WAKE.1.notify_all();
    }

    /// Whether a start is due now, and the clock to start from (once).
    fn take_due(now: std::time::Instant) -> (bool, Option<chrono::NaiveDateTime>) {
        let mut due = DUE.lock().unwrap_or_else(|e| e.into_inner());
        match due.as_mut() {
            Some((until, since)) if now < *until => (true, since.take()),
            Some(_) => {
                *due = None;
                (false, None)
            }
            None => (false, None),
        }
    }

    pub fn run(app: &Weak<Mutex<crate::app::App>>) {
        // A context of its own: the window's is left to the window's passes.
        let ctx = egui::Context::default();
        let mut idle_since: Option<std::time::Instant> = None;
        // A start was due at the last turn: once it isn't any more and nothing runs, the
        // service the alarm started goes (`dueEnd`).
        let mut was_due = false;
        loop {
            let (due, since) = take_due(std::time::Instant::now());
            if VISIBLE.load(Ordering::SeqCst) {
                // The window ticks the Scheduler itself; its clock is the window's. A service the
                // alarm started before the app came in front goes once nothing runs.
                if was_due
                    && !due
                    && let Some(shared) = app.upgrade()
                    && !super::lock(&shared).background_busy()
                {
                    super::due_over();
                }
                was_due = due;
                let guard = WAKE.0.lock().unwrap_or_else(|e| e.into_inner());
                let _ = WAKE.1.wait_timeout(guard, Duration::from_secs(5));
                continue;
            }
            // The app ended (the activity destroyed): so does this.
            let Some(shared) = app.upgrade() else { return };
            let mut app = super::lock(&shared);
            if let Some(since) = since {
                app.scheduler_since(since);
            }
            // The phone browser's downloads, added now: they start with the app in the
            // background, as the browser said they did.
            let mut quiet = super::take_quiet();
            let running = app.background_busy() || !quiet.is_empty();
            let busy = running || due;
            if was_due && !due && !running && !DETACHED.load(Ordering::SeqCst) {
                // The start came and nothing runs (the queue had nothing to download): the
                // service that kept the app running for it goes.
                super::due_over();
            }
            was_due = due;
            if DETACHED.load(Ordering::SeqCst) {
                if !busy && idle_since.is_none() {
                    tracing::info!("no screen and nothing runs: the app ends in a moment");
                }
                if busy {
                    idle_since = None;
                } else if idle_since
                    .get_or_insert_with(std::time::Instant::now)
                    .elapsed()
                    >= END_AFTER
                {
                    // No screen and nothing to do: the app ends as Exit ends it, its process
                    // with it (the next start begins afresh).
                    tracing::info!("nothing runs and the app has no screen: it ends");
                    app.end_within(Duration::from_millis(2500));
                    drop(app);
                    mdm_crash::logs::flush(Duration::from_secs(2));
                    if let Some(h) = super::host() {
                        h.exit();
                    }
                    return;
                }
            }
            if busy || super::notices::resumes_waiting() {
                super::take_stops(&mut app);
                let mut out = ctx.run_pass(egui::RawInput::default(), |ctx| {
                    for cmd in std::mem::take(&mut quiet) {
                        app.handle_command(cmd, ctx);
                    }
                    app.background_tick(ctx);
                });
                // Nothing is drawn from this context.
                out.textures_delta.clear();
            }
            super::after_tick(&mut app);
            drop(app);
            std::thread::sleep(if busy {
                Duration::from_millis(500)
            } else {
                Duration::from_secs(2)
            });
        }
    }
}

/// The Scheduler's alarm went off (`AlarmReceiver`, through `crates/android`, #2515): the queue
/// that starts at `start` (seconds since 1970, UTC) is near, its alarm set for `at`. The app is
/// ticked through the start, whether its screen is there or not, and its Scheduler starts the
/// queue as at any start time: once, whatever else sees the time come.
#[cfg(target_os = "android")]
pub fn alarm(at: i64, start: i64) {
    use chrono::TimeZone;
    let now = chrono::Utc::now().timestamp();
    // Through the start, and a few seconds after it for a slow first tick.
    let left = u64::try_from(start.saturating_sub(now)).unwrap_or(0);
    let until = std::time::Instant::now() + Duration::from_secs(left + 20);
    // The clock starts a second before the alarm (and before the start, when the alarm is the
    // start itself): the Scheduler counts a start the clock passes, not one it starts on.
    let from = if start > 0 { at.min(start) } else { at } - 1;
    let since = (at > 0)
        .then(|| chrono::Local.timestamp_opt(from, 0).single())
        .flatten()
        .map(|t| t.naive_local());
    tracing::info!("the Scheduler's alarm: a queue starts in {left} s; the app ticks through it");
    background::due(until, since);
}

/// Queues to start, by name, from their due notice (`MainActivity`, #2515): started at the next
/// tick, the app's window's or the background runner's.
#[cfg(target_os = "android")]
static QUEUE_STARTS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A queue's due notice was tapped (Android didn't let MDM start the queue by itself): it starts
/// once the app runs.
#[cfg(target_os = "android")]
pub fn start_queue_asked(name: &str) {
    tracing::info!("a queue's due notice was tapped");
    QUEUE_STARTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(name.to_owned());
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}

/// A start was due and nothing runs: the service that kept the app running for it may go
/// (unless downloads keep it).
#[cfg(target_os = "android")]
fn due_over() {
    tracing::info!("the queue's start has passed and nothing runs");
    if let Some(h) = host() {
        let _ = h.query("dueEnd", None);
    }
}

/// `MainActivity.onStart` / `onStop`: the activity in front or not (`background`).
#[cfg(target_os = "android")]
pub fn visible_changed(on: bool) {
    tracing::info!(
        "the activity is {}",
        if on { "in front" } else { "in the background" }
    );
    background::visible(on);
    if on {
        // Downloads the browser handed over that the background runner hasn't added yet: the
        // window's tick adds them now.
        for cmd in take_quiet() {
            hand(cmd);
        }
    } else if let Some(app) = RUNNING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(std::sync::Weak::upgrade)
    {
        let _ = std::thread::Builder::new()
            .name("activity-stop".into())
            .spawn(move || {
                lock(&app).flush_background();
            });
    }
}

/// Whether the activity is in front (always, where there is none).
#[cfg(self_update)]
fn in_front() -> bool {
    #[cfg(target_os = "android")]
    return background::in_front();
    #[cfg(not(target_os = "android"))]
    true
}

/// How many times the activity has been started.
#[cfg(self_update)]
fn starts() -> u64 {
    #[cfg(target_os = "android")]
    return background::starts();
    #[cfg(not(target_os = "android"))]
    0
}

/// What only the Android side can do, called from the core's threads.
pub trait Host: Send + Sync + 'static {
    /// Sign-ins (debrid accounts, site logins, the proxy's password) in the Android keystore:
    /// `op` is `probe`, `read`, `write`, `delete` or `list`. `Ok(None)` for "not there"; a
    /// list's accounts come one per line.
    fn keychain(
        &self,
        op: &str,
        service: &str,
        account: &str,
        secret: Option<&str>,
    ) -> Result<Option<String>, String>;
    /// The Scheduler's alarm for a queue's start, or none (None): an exact alarm that starts
    /// the queue while the app is closed (#2515), or, while Alarms & reminders doesn't allow
    /// MDM's exact alarms ([`exact_alarms`]), an inexact one at the start that offers a notice.
    fn wake_at(&self, alarm: Option<&Alarm>) -> Result<(), String>;
    /// Hold the CPU and Wi-Fi awake while downloads run (`Some(why)`), or let go (None).
    fn keep_awake(&self, reason: Option<&str>) -> bool;
    /// Send the app's activity to the background, as Home does (Back on the main screen); the
    /// downloads go on. False when there's no activity to send.
    fn to_back(&self) -> bool;
    /// Hand `target` to the app Android picks for it: `kind` is `url` (a web page), `view` (a
    /// file, opened by the app set for its type), `chooser` (a file, the system's choice of apps:
    /// Open with) or `folder` (the system's Downloads, as Android has no folder view to give).
    fn open(&self, kind: &str, target: &str) -> Result<(), String>;
    /// The downloads' notification (while the downloads keep the phone awake): `line` says how
    /// they go ("2 downloading, 1.25 MB/sec"), and `stop` is its Stop All button's label.
    fn status(&self, line: &str, stop: &str);
    /// The clipboard (Android's, only while the app is in front): `op` is `get` (its text, None
    /// when it holds none), `set` (`text` on it) or `changes` (a number that changes whenever a
    /// new clip is copied, so the watch for copied links reads it only then).
    fn clipboard(&self, op: &str, text: Option<&str>) -> Result<Option<String>, String>;
    /// Android's picker, waiting for the person: `kind` is `folder` (its path on the shared
    /// storage) or `file` (a copy in the app's cache MDM can read); `dir`, where to start. None:
    /// cancelled, or a place MDM can't use.
    fn pick(&self, kind: &str, dir: Option<&str>) -> Option<String>;
    /// The downloads' own notifications: `json` holds each running one (its name, how far, its
    /// figures) and those just completed, with the words their notifications need
    /// ([`notices::notices_json`]).
    fn downloads(&self, json: &str);
    /// The app's version as its package says it (its `versionName`, which a build can set
    /// ahead of the workspace's: `0.6.0-pre`), None if not known.
    fn version(&self) -> Option<String> {
        None
    }
    /// Start the app again in a new process, this one ending (`Restart.kt`): its window's loop
    /// ended though nobody asked ([`run`]).
    fn restart(&self) {}
    /// The phone's browser (`Browser.kt`, [`crate::phonebrowser`]): `op` is `open` (on screen,
    /// `a` an address to open in a new tab), `get` / `set` (its setting `a`, set to `b`),
    /// `updateLists`, `clearData` or `clearHistory`.
    fn browser(
        &self,
        _op: &str,
        _a: Option<&str>,
        _b: Option<&str>,
    ) -> Result<Option<String>, String> {
        Err("no browser".into())
    }
    /// The interface's own asks of the activity: `haptic` (a light tick), `bars` with `dark`
    /// or `light` (the status and navigation bars' icons drawn for a dark or a light page), and
    /// `ready` (the first frame is drawn: the launch screen goes).
    fn ui(&self, _what: &str, _arg: Option<&str>) {}
    /// Android's own text selection toolbar (a floating action mode over the app's view,
    /// [`crate::phonesel`]): around `rect` (the view's pixels: left, top, right, bottom), its
    /// `items` (`cut`, `copy`, `paste`, `share=<label>`, `selectAll`, one a line) and the apps that act on the
    /// selected `text` (they may give text back when `editable`); None: it goes. What is tapped
    /// comes back through [`selection_action`].
    fn selection_bar(&self, _rect: Option<[i32; 4]>, _items: &str, _text: &str, _editable: bool) {}
    /// A question to the activity that answers (`Platform.call`): `notifyState` (`on`, `ask`:
    /// never asked yet, or `off`), `notifyAsk` (Android's question, once), `online` (`1` or
    /// `0`), `metered` (`1,mobile`, `0,wifi`: the active network metered or not, and its kind;
    /// empty without one), `shareText` (Android's share sheet with `arg`).
    fn query(&self, _what: &str, _arg: Option<&str>) -> Result<Option<String>, String> {
        Err("not answered here".into())
    }
    /// End the app's process: it has no screen and nothing runs any more (`background`); the
    /// running downloads' notifications go with it.
    fn exit(&self) {}
    /// A file or folder in a folder picked on a removable drive, through the grant the picker
    /// gave (`Docs.kt`, [`DocFolders`]): `op` is `covers` (`1` or `0`), `stat` (`d` a folder,
    /// `f<size>` a file), `mkdirs`, `rename` (to the name `arg`: the name it has now) or `delete`.
    /// `Ok(None)`: nothing is there; `Err("exists")`: the name is taken.
    fn doc(&self, _op: &str, _path: &str, _arg: Option<&str>) -> Result<Option<String>, String> {
        Err("no documents here".into())
    }
    /// The file at `path` in such a folder, open: `op` `create` (a new one, to read and write) or
    /// `open` (to read, and to write with `write`). `Ok(None)`: nothing is there.
    fn doc_file(
        &self,
        _op: &str,
        _path: &str,
        _write: bool,
    ) -> Result<Option<std::fs::File>, String> {
        Err("no documents here".into())
    }
}

/// The engine's way to a folder picked on a removable drive (#3243, [`mdm_engine::docs`]):
/// Android 11 and later refuse writing there by path whatever the picker granted, so its files
/// are made, written, renamed and deleted through the grant ([`Host::doc`], `Docs.kt`). Only a
/// path on a removable volume (`/storage/<volume>/...`, not the phone's own `/storage/emulated`)
/// with a kept grant is; the phone's own storage keeps its path.
pub struct DocFolders;

impl DocFolders {
    fn ask(op: &str, path: &std::path::Path, arg: Option<&str>) -> std::io::Result<Option<String>> {
        let host = host().ok_or_else(|| std::io::Error::other("no Android host"))?;
        host.doc(op, &path.to_string_lossy(), arg)
            .map_err(doc_error)
    }

    fn file(op: &str, path: &std::path::Path, write: bool) -> std::io::Result<std::fs::File> {
        let host = host().ok_or_else(|| std::io::Error::other("no Android host"))?;
        host.doc_file(op, &path.to_string_lossy(), write)
            .map_err(doc_error)?
            .ok_or_else(|| std::io::ErrorKind::NotFound.into())
    }
}

/// Whether `path` is on a removable volume: `/storage/<volume>/...`, not the phone's own storage.
pub fn removable(path: &std::path::Path) -> bool {
    let mut parts = path.components();
    let root = matches!(parts.next(), Some(std::path::Component::RootDir));
    let storage = parts.next().is_some_and(|c| c.as_os_str() == "storage");
    let volume = parts.next().and_then(|c| match c {
        std::path::Component::Normal(v) => v.to_str(),
        _ => None,
    });
    root && storage && volume.is_some_and(|v| v != "emulated" && v != "self" && !v.is_empty())
}

/// `Docs.kt`'s reason as an I/O error: `exists` a taken name, `name` one the drive doesn't allow,
/// `no access` a grant gone, `refused` nothing made, `gone` nothing there to change, `not a
/// folder` a file where a folder was asked for.
fn doc_error(why: String) -> std::io::Error {
    match why.as_str() {
        "exists" => std::io::ErrorKind::AlreadyExists.into(),
        "gone" => std::io::ErrorKind::NotFound.into(),
        "not a folder" => std::io::ErrorKind::NotADirectory.into(),
        "name" => std::io::ErrorKind::InvalidFilename.into(),
        "no access" | "refused" => std::io::ErrorKind::PermissionDenied.into(),
        _ => std::io::Error::other(why),
    }
}

/// `Docs.kt`'s answer to `mkdirs`: the folder is there.
fn made(answer: Option<String>) -> std::io::Result<()> {
    answer
        .map(|_| ())
        .ok_or_else(|| std::io::ErrorKind::NotFound.into())
}

/// `Docs.kt`'s answer to `rename` (the name the file has now) as where the file renamed to
/// `to`'s name is. No answer: nothing was there to rename (a drive pulled, a part file deleted),
/// never a rename done under the name asked for.
fn renamed_to(to: &std::path::Path, answer: Option<String>) -> std::io::Result<std::path::PathBuf> {
    let now = answer.ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))?;
    Ok(to.with_file_name(now))
}

/// `Docs.kt`'s `stat`: `d` a folder, `f<size>` a file.
fn doc_entry(answer: &str) -> std::io::Result<mdm_engine::docs::Entry> {
    match answer.strip_prefix('f') {
        _ if answer == "d" => Ok(mdm_engine::docs::Entry::Dir),
        Some(n) => n
            .parse()
            .map(mdm_engine::docs::Entry::File)
            .map_err(|_| std::io::Error::other(format!("unexpected answer: {answer}"))),
        None => Err(std::io::Error::other(format!(
            "unexpected answer: {answer}"
        ))),
    }
}

impl mdm_engine::docs::Folders for DocFolders {
    fn covers(&self, path: &std::path::Path) -> bool {
        removable(path) && matches!(Self::ask("covers", path, None), Ok(Some(a)) if a == "1")
    }
    fn stat(&self, path: &std::path::Path) -> std::io::Result<Option<mdm_engine::docs::Entry>> {
        Self::ask("stat", path, None)?
            .map(|a| doc_entry(&a))
            .transpose()
    }
    fn make_dirs(&self, dir: &std::path::Path) -> std::io::Result<()> {
        made(Self::ask("mkdirs", dir, None)?)
    }
    fn create_new(&self, path: &std::path::Path) -> std::io::Result<std::fs::File> {
        Self::file("create", path, true)
    }
    fn open(&self, path: &std::path::Path, write: bool) -> std::io::Result<std::fs::File> {
        Self::file("open", path, write)
    }
    fn rename(
        &self,
        from: &std::path::Path,
        to: &std::path::Path,
    ) -> std::io::Result<std::path::PathBuf> {
        let name = to
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
        renamed_to(to, Self::ask("rename", from, Some(name))?)
    }
    fn remove(&self, path: &std::path::Path) -> std::io::Result<()> {
        match Self::ask("delete", path, None)? {
            Some(_) => Ok(()),
            None => Err(std::io::ErrorKind::NotFound.into()),
        }
    }
}

/// [`Host::browser`], for [`crate::phonebrowser`].
pub fn browser_call(op: &str, a: Option<&str>, b: Option<&str>) -> Result<Option<String>, String> {
    host().ok_or("no host")?.browser(op, a, b)
}

/// [`Host::query`]: the activity's answer (None: none, or no activity).
pub fn query(what: &str, arg: Option<&str>) -> Option<String> {
    match host()?.query(what, arg) {
        Ok(v) => v,
        Err(e) => {
            tracing::debug!("the activity's {what}: {e}");
            None
        }
    }
}

/// Whether the downloads' notifications can show: `on`, `ask` (Android hasn't asked yet: the
/// app asks at the first download) or `off` (refused, or turned off in Android's settings).
/// Read again at most every 2 s (the person may come back from Android's settings).
pub fn notifications() -> &'static str {
    static LAST: Mutex<Option<(std::time::Instant, &'static str)>> = Mutex::new(None);
    let mut last = LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((at, v)) = *last
        && at.elapsed() < Duration::from_secs(2)
    {
        return v;
    }
    let v = match query("notifyState", None).as_deref() {
        Some("off") => "off",
        Some("ask") => "ask",
        _ => "on",
    };
    *last = Some((std::time::Instant::now(), v));
    v
}

/// Android's question about notifications, at a moment that explains it (the first download);
/// asked once (the activity keeps whether it was).
pub fn ask_notifications() {
    if notifications() == "ask" {
        let _ = query("notifyAsk", None);
    }
}

/// Whether Settings → Alarms & reminders allows MDM's exact alarms (Android 12 and later ask the
/// person; Android 14 and later don't allow them by themselves): a queue's start time then
/// starts the queue while the app is closed (#2515); without them a notice at the start time
/// offers to (#2476).
/// True where Android doesn't ask, or can't tell. Read again at most every 2 s (the person may
/// come back from Android's settings).
pub fn exact_alarms() -> bool {
    static LAST: Mutex<Option<(std::time::Instant, bool)>> = Mutex::new(None);
    let mut last = LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((at, v)) = *last
        && at.elapsed() < Duration::from_secs(2)
    {
        return v;
    }
    let v = query("exactAlarms", None).as_deref() != Some("0");
    *last = Some((std::time::Instant::now(), v));
    v
}

/// Android's Settings → Alarms & reminders page for MDM, where the person allows its exact
/// alarms. False when the phone has no such page.
pub fn ask_exact_alarms() -> bool {
    host().is_some_and(|h| h.query("exactAlarmsAsk", None).is_ok())
}

/// The phone's active network (#2577, `crate::metered`): metered unless it is Wi-Fi or Ethernet
/// that Android doesn't call metered (a phone shares over Wi-Fi only), and its kind ("wifi",
/// "mobile") as its name. None without an active network or the activity's answer.
pub fn network_state() -> Option<crate::metered::NetState> {
    let answer = query("metered", None)?;
    let (metered, kind) = answer.split_once(',')?;
    Some(crate::metered::NetState {
        metered: metered != "0",
        network: kind.to_owned(),
    })
}

/// Whether the phone has a network that reaches the internet (Android's view of it), read
/// again at most every 2 s. True when it can't be told.
pub fn online() -> bool {
    static LAST: Mutex<Option<(std::time::Instant, bool)>> = Mutex::new(None);
    let mut last = LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((at, v)) = *last
        && at.elapsed() < Duration::from_secs(2)
    {
        return v;
    }
    let v = query("online", None).as_deref() != Some("0");
    *last = Some((std::time::Instant::now(), v));
    v
}

/// How the phone's region writes dates and times (Settings → System → Languages & region), for
/// Regional's "as the system's region writes them" (#2481): Android sets no locale variables
/// for an app, so the language's convention read from them was always day first and 24-hour.
/// Read again at most every 2 s (the person may change it while MDM runs). None without the
/// activity's answer.
pub fn region_formats() -> Option<crate::regional::Regional> {
    static LAST: Mutex<Option<(std::time::Instant, Option<crate::regional::Regional>)>> =
        Mutex::new(None);
    let mut last = LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((at, v)) = *last
        && at.elapsed() < Duration::from_secs(2)
    {
        return v;
    }
    let v = query("regionFormats", None).and_then(|a| parse_region(&a));
    *last = Some((std::time::Instant::now(), v));
    v
}

/// The activity's answer to `regionFormats`: `mdy,0,0` (the date's order as Android's
/// `DateFormat.getDateFormatOrder` gives it, a 24-hour clock, the week's first day).
fn parse_region(answer: &str) -> Option<crate::regional::Regional> {
    use crate::regional::{DateOrder, Regional};
    let mut parts = answer.split(',');
    let order = parts.next()?.trim();
    let clock24 = parts.next()?.trim() == "1";
    let week_start = parts
        .next()?
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|d| *d <= 6)?;
    let order = match order.chars().next()? {
        'y' => DateOrder::Ymd,
        'm' => DateOrder::Mdy,
        'd' => DateOrder::Dmy,
        _ => return None,
    };
    Some(Regional {
        custom: false,
        order,
        clock24,
        week_start,
    })
}

/// The title of the notification over several downloads that completed at once (#2481), here
/// for the catalogs (tools/i18n reads this folder's files, not `android/`'s).
pub(crate) fn completed_together(n: u64) -> String {
    crate::i18n::fmt(
        &crate::i18n::tn(
            n,
            // i18n: a notification's title over several downloads that completed at once; {n} = how many
            "{n} download complete",
            "{n} downloads complete",
        ),
        &[("n", &crate::i18n::integer(n))],
    )
}

/// Android's time picker (its clock face, the phone's 12 or 24 hours), waiting for the person:
/// the time chosen, None when cancelled. From a thread of the app's own ([`crate::winui::start_pick`]).
pub fn pick_time(h: u8, m: u8) -> Option<(u8, u8)> {
    let answer = host()?.pick("time", Some(&format!("{h:02}:{m:02}")))?;
    let (h, m) = answer.split_once(':')?;
    Some((h.parse().ok()?, m.parse().ok()?))
}

/// The browser's bottom bar asked for another of MDM's pages, taken by the next frame.
static SHOW_TAB: Mutex<Option<String>> = Mutex::new(None);

/// MDM's page `name` (`downloads`, `queues`, `settings`) shown when its screen comes to the front.
pub fn show_tab(name: &str) {
    *SHOW_TAB
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(name.to_owned());
    #[cfg(target_os = "android")]
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}

/// The app's screen drawn once more: something waits for it.
pub fn wake() {
    #[cfg(target_os = "android")]
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}

/// The page the browser asked for, once.
pub fn take_tab() -> Option<String> {
    SHOW_TAB
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
}

/// Whether Android's own text selection toolbar can show ([`Host::selection_bar`]).
pub fn selection_bar_supported() -> bool {
    host().is_some()
}

/// What the selection toolbar showed last ([`selection_bar`]): it is told only of a change.
type BarShown = Option<([i32; 4], String, String, bool)>;
static BAR_SHOWN: std::sync::Mutex<BarShown> = std::sync::Mutex::new(None);

/// Android's selection toolbar for the frame's selection (`ask`, in points; `ppp`, the view's
/// pixels per point), or none: told to the activity when that changes.
pub fn selection_bar(ask: Option<&crate::phonesel::BarAsk>, ppp: f32) {
    let want: BarShown = ask.map(|a| {
        let r = a.rect;
        (
            [
                (r.min.x * ppp).round() as i32,
                (r.min.y * ppp).round() as i32,
                (r.max.x * ppp).round() as i32,
                (r.max.y * ppp).round() as i32,
            ],
            a.items.join("\n"),
            a.text.clone(),
            a.editable,
        )
    });
    let mut shown = BAR_SHOWN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if *shown == want {
        return;
    }
    *shown = want.clone();
    drop(shown);
    if let Some(h) = host() {
        match want {
            Some((rect, items, text, editable)) => {
                h.selection_bar(Some(rect), &items, &text, editable)
            }
            None => h.selection_bar(None, "", "", false),
        }
    }
}

/// What was tapped in Android's selection toolbar, waiting for the next frame.
static SELECTION_TAPS: std::sync::Mutex<Vec<crate::phonesel::Action>> =
    std::sync::Mutex::new(Vec::new());

/// `MainActivity.nativeSelection(what, text)`: an item of the selection toolbar was tapped
/// (`cut`, `copy`, `paste`, `selectAll`), an app gave a text back for the selection (`replace`),
/// or Android closed the toolbar itself (`closed`); the next frame acts on it.
pub fn selection_action(what: &str, text: Option<String>) {
    let Some(action) = crate::phonesel::Action::named(what, text) else {
        tracing::debug!("selection toolbar: unknown {what}");
        return;
    };
    if action == crate::phonesel::Action::Closed {
        // Closed by Android: it isn't showing any more.
        *BAR_SHOWN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }
    SELECTION_TAPS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(action);
    #[cfg(target_os = "android")]
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}

/// The selection toolbar's next tap ([`selection_action`]), once.
pub fn take_selection_action() -> Option<crate::phonesel::Action> {
    let mut taps = SELECTION_TAPS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    (!taps.is_empty()).then(|| taps.remove(0))
}

/// A light haptic tick (a switch, a long press, a primary action), as the phone's settings allow.
pub fn haptic() {
    if let Some(h) = host() {
        h.ui("haptic", None);
    }
}

/// The status and navigation bars' icons for a `dark` page or a light one, said when it changes.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn bars(dark: bool) {
    static LAST: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);
    let v = u8::from(dark);
    if LAST.swap(v, std::sync::atomic::Ordering::Relaxed) != v
        && let Some(h) = host()
    {
        h.ui("bars", Some(if dark { "dark" } else { "light" }));
    }
}

/// The start-up, reported to the activity (android/…/Startup.kt, through crates/android's JNI
/// calls): the launch screen waits for [`StartupReport::FirstFrame`], and a failure shows
/// [`StartupReport::Failed`] in its place rather than a window in the page's colour that never
/// changes.
///
/// Set once at the start of `android_main`, before anything can fail: the Host is given later
/// (MainActivity.onCreate), so this cannot go through it.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub enum StartupReport<'a> {
    /// A stage was reached (the names `StartupMachine` uses).
    Stage(&'a str),
    /// The first frames are drawn: the launch screen may go.
    FirstFrame,
    /// The engine stopped before its first frame: the stage it stopped at, and why.
    Failed { stage: &'a str, why: &'a str },
}

/// Where the reports go (crates/android's JNI calls into the activity). One per process.
#[cfg(target_os = "android")]
static STARTUP_REPORTER: OnceLock<Box<dyn for<'a> Fn(StartupReport<'a>) + Send + Sync>> =
    OnceLock::new();

/// Gives the start-up reports a way to the activity. Once per process: later calls are ignored
/// (one activity starts the app in a process).
#[cfg(target_os = "android")]
pub fn set_startup_reporter(reporter: Box<dyn for<'a> Fn(StartupReport<'a>) + Send + Sync>) {
    let _ = STARTUP_REPORTER.set(reporter);
}

/// Reports a stage, the first frame, or a failure; nothing where no activity asked (tests, a
/// platform without one).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn startup_report(report: StartupReport<'_>) {
    #[cfg(target_os = "android")]
    if let Some(reporter) = STARTUP_REPORTER.get() {
        reporter(report);
    }
    #[cfg(not(target_os = "android"))]
    let _ = report;
}

/// The first frames are drawn: the launch screen can go (once), and the time since the process
/// started is logged (the cold start's measure).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn first_frame() {
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if DONE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    match since_process_start() {
        Some(ms) => tracing::info!("first frame drawn {ms} ms after the process started"),
        None => tracing::info!("first frame drawn"),
    }
    // Through the activity itself, not only the Host: MainActivity gives the Host after
    // GameActivity has started this thread, and a fast start draws its first frames before
    // that. Asking the Host then found none, and the signal was lost for good — the launch
    // screen stayed (the blue window). The report is idempotent on the activity's side.
    startup_report(StartupReport::FirstFrame);
    if let Some(h) = host() {
        h.ui("ready", None);
    }
}

/// Milliseconds since this process started: `/proc/self/stat`'s start time (clock ticks since
/// boot, 100 a second on Android) against `/proc/uptime`. None where they can't be read.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn since_process_start() -> Option<u64> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    // The fields after the command's name (in parentheses, which may hold spaces).
    let rest = stat.rsplit_once(')')?.1;
    let start_ticks: f64 = rest.split_whitespace().nth(19)?.parse().ok()?;
    let uptime: f64 = std::fs::read_to_string("/proc/uptime")
        .ok()?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let ms = (uptime - start_ticks / 100.0) * 1000.0;
    (ms.is_finite() && ms >= 0.0).then_some(ms as u64)
}

/// The clipboard's text ([`Host::clipboard`]), as lib.rs `clipboard_text` reads it elsewhere.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn clipboard_read() -> crate::clipboard::Read {
    match host().map(|h| h.clipboard("get", None)) {
        Some(Ok(Some(text))) => crate::clipboard::Read::Text(text),
        Some(Ok(None)) => crate::clipboard::Read::NoText,
        Some(Err(e)) => {
            tracing::debug!("clipboard: not read now ({e})");
            crate::clipboard::Read::Failed
        }
        None => crate::clipboard::Read::NoText,
    }
}

/// `text` on the clipboard; whether it took it.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn clipboard_write(text: &str) -> bool {
    host().is_some_and(|h| h.clipboard("set", Some(text)).is_ok())
}

/// A number that changes with each new clip ([`Host::clipboard`]'s `changes`), for the watch.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn clipboard_changes() -> Option<u64> {
    host()?
        .clipboard("changes", None)
        .ok()
        .flatten()
        .and_then(|n| n.parse().ok())
}

/// [`Host::open`]: a page, a file or a folder handed to Android's apps (`launch::open`, Open and
/// Open with, Open folder).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn open_with_system(kind: &str, target: &str) -> Result<(), String> {
    host()
        .ok_or_else(|| "no Android host".to_owned())?
        .open(kind, target)
        // Java's reasons for the person, in the interface's language (they were shown in
        // English inside a German sentence).
        .map_err(|e| match e.as_str() {
            // i18n: why a file couldn't be opened on the phone: no app installed handles its type
            "no app on this phone opens it" => {
                crate::i18n::t("no app on this phone opens it").to_owned()
            }
            // i18n: why a web page couldn't be opened on the phone: the address isn't a web page
            "not a web page" => crate::i18n::t("not a web page").to_owned(),
            _ => e,
        })
}

/// The package's versionCode (Play's build number), as About shows it beside the version.
pub fn version_code() -> Option<&'static str> {
    static CODE: OnceLock<Option<String>> = OnceLock::new();
    CODE.get_or_init(|| query("versionCode", None)).as_deref()
}

/// Back on the main screen: the app goes to the background ([`Host::to_back`]).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn to_back() -> bool {
    host().is_some_and(|h| h.to_back())
}

static HOST: OnceLock<Arc<dyn Host>> = OnceLock::new();

/// The Android app's [`Host`], given once before the core starts; false when one was given
/// already (the first stays).
pub fn set_host(host: Arc<dyn Host>) -> bool {
    // Asked once, here (the host's first call, not from the window's thread).
    if let Some(v) = host.version().filter(|v| !v.trim().is_empty()) {
        let _ = VERSION_NAME.set(v);
    }
    HOST.set(host).is_ok()
}

/// The package's `versionName` ([`Host::version`]), once the host gave it.
static VERSION_NAME: OnceLock<String> = OnceLock::new();

/// The version About shows: the Android package's own (Settings → About on the phone says
/// what the system and the store say), else the workspace's ([`crate::help::VERSION`]).
pub fn version() -> &'static str {
    VERSION_NAME
        .get()
        .map_or(crate::help::VERSION, String::as_str)
}

fn host() -> Option<&'static Arc<dyn Host>> {
    HOST.get()
}

/// The one run per process: waits for a previous run to have ended, at most 15 s. None when it
/// hasn't: the caller reports a start-up failure instead of waiting for ever behind a screen that
/// never ended (the launch screen would stay).
#[cfg(target_os = "android")]
fn wait_for_previous_run(
    lock: &'static std::sync::Mutex<()>,
) -> Option<std::sync::MutexGuard<'static, ()>> {
    const PREVIOUS_RUN_WAIT: Duration = Duration::from_secs(15);
    let deadline = std::time::Instant::now() + PREVIOUS_RUN_WAIT;
    loop {
        match lock.try_lock() {
            Ok(guard) => return Some(guard),
            Err(std::sync::TryLockError::Poisoned(e)) => return Some(e.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => {
                if std::time::Instant::now() >= deadline {
                    tracing::warn!("the previous screen hasn't ended: not starting a second run");
                    return None;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

/// One run of the app per process, with its screen ([`run`]) or without ([`run_headless`]).
#[cfg(target_os = "android")]
static ONE_RUN: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The data folder (`mdm_ipc::set_data_dir`), made if need be, with panics written to its
/// crash.log as on the desktop (and on to the default hook: logcat).
#[cfg(target_os = "android")]
fn data_folder() -> Result<std::path::PathBuf, String> {
    let data = mdm_ipc::data_dir().ok_or("no data folder")?;
    std::fs::create_dir_all(&data).map_err(|e| e.to_string())?;
    let _ = mdm_ipc::private_dir(&data);
    let default_hook = std::panic::take_hook();
    let at = data.clone();
    std::panic::set_hook(Box::new(move |info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let _ = std::fs::write(at.join("crash.log"), format!("{info}\n\n{bt}"));
        default_hook(info);
    }));
    Ok(data)
}

/// The list and the settings, read once the downloads' resume states have their place, and the
/// log begun (`what`: how this start is logged).
#[cfg(target_os = "android")]
fn open_list(data: &std::path::Path, what: &str) -> crate::store::Loaded {
    // The downloads' resume states in the app's own storage, not beside the files in the
    // phone's shared storage (`mdm_engine::state::keep_states_in` says why): set before the
    // list is read and any download starts.
    let states = data.join("states");
    let states_kept = mdm_engine::state::keep_states_in(states.clone());
    // Folders picked on a removable drive, written through their grants (#3243).
    mdm_engine::docs::set(Box::new(DocFolders));
    let mut loaded = crate::store::load();
    // An earlier build kept them beside the files: those of unfinished downloads move in once,
    // so the downloads go on from where they were.
    let adopted = if states_kept.is_ok() {
        loaded
            .items
            .iter()
            .filter(|i| i.status != crate::model::Status::Complete)
            .filter(|i| mdm_engine::state::adopt_beside(&i.dest))
            .count()
    } else {
        0
    };
    // A phone's first start: the list's rows show each download's progress, and the system's
    // notification its end; the desktop's progress and "Download complete" windows, which would
    // cover the whole screen there, open only when asked for (Options can have them back).
    if loaded.items.is_empty() && !loaded.settings.language_asked {
        loaded.settings.show_progress = false;
        loaded.settings.show_complete = false;
    }
    mdm_crash::logs::init(data, mdm_crash::logs::APP);
    tracing::info!(
        "Mister Download Manager {} ({}) {what}",
        crate::help::VERSION,
        crate::help::COMMIT
    );
    if adopted > 0 {
        tracing::info!("{adopted} resume state(s) moved from beside their downloads");
    }
    // A save a crash cut short left its staging file among the states.
    match states_kept {
        Ok(()) => {
            match craft_atomic::sweep_temp_files(&states, std::time::Duration::from_secs(3600)) {
                Ok(0) => {}
                Ok(n) => tracing::info!("removed {n} staging file(s) an interrupted save left"),
                Err(e) => tracing::warn!("staging files not swept: {e}"),
            }
        }
        Err(e) => tracing::warn!("resume states kept beside the downloads: {e}"),
    }
    loaded
}

/// The app without a screen, for the Scheduler's alarm while MDM is closed (#2515): Android
/// blocks an app's screen from opening by itself from the background, so the alarm
/// (`AlarmReceiver`) starts MDM's foreground download service, which starts this on a thread of
/// its own (`crates/android`'s `Headless.nativeStart`). The app runs as while its screen is
/// closed with downloads going on ([`activity_detached`]): the background runner ticks it
/// through the queue's start (`at`, `start`: [`alarm`]), its Scheduler starts the queue, the
/// downloads go on with their notifications, the stop time stops them, and once nothing runs
/// the process ends. Opened meanwhile, MDM's screen ends this as it ends a detached run
/// (`MainActivity.onCreate`) and starts in a new process, where the downloads and the queue go
/// on. Returns when the app has ended (the process ends with it).
#[cfg(target_os = "android")]
pub fn run_headless(at: i64, start: i64) -> Result<(), String> {
    let data = data_folder()?;
    let Some(_one) = wait_for_previous_run(&ONE_RUN) else {
        return Err("the previous run hasn't ended".into());
    };
    ENDING.store(false, std::sync::atomic::Ordering::SeqCst);
    let Some(_instance) = mdm_ipc::instance_lock() else {
        return Err("the data folder is in use".into());
    };
    crate::clock::start();
    let (tx, commands) = std::sync::mpsc::channel();
    // Nothing to wake: the background runner ticks the app on its own.
    let nothing: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
    let sink = mdm_ipc::Sink::new(tx, nothing);
    if !crate::edition::SELF_UPDATE {
        mdm_tools::freeze_helpers();
    }
    notices::start(Arc::new(HostTeller));
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let loaded = open_list(
        &data,
        "starting on Android without a screen, for a queue's start",
    );
    let ctx = egui::Context::default();
    let app = Arc::new(Mutex::new(crate::app::App::new(
        &ctx,
        rt.handle().clone(),
        commands,
        sink,
        loaded,
        crate::Start::Shown,
    )));
    *RUNNING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::downgrade(&app));
    // No screen, and none to wait for: the runner ends the app once nothing runs.
    background::visible(false);
    background::detached();
    alarm(at, start);
    background::run(&Arc::downgrade(&app));
    drop(app);
    drop(rt);
    Ok(())
}

/// The app on Android, until its activity ends: `crates/android`'s `android_main` calls it once
/// the data folder is set (`mdm_ipc::set_data_dir`) and the [`Host`] given. As the desktop's
/// start-up (lib.rs `app`), without the crash monitor's process (Android starts no second copy of
/// the app), the command line, the hand-over to a running copy (one process holds the activity)
/// and the notification-area icon.
#[cfg(target_os = "android")]
pub fn run(
    android_app: egui_winit::winit::platform::android::activity::AndroidApp,
) -> eframe::Result {
    let no_start = |why: &str| eframe::Error::AppCreation(why.to_owned().into());
    let data = data_folder().map_err(|e| no_start(&e))?;
    // Android may start the activity again in the same process (opened again after Back, or
    // after the system destroyed it): this run waits for the last one to have ended (its
    // activity's destruction ends it, [`activity_ending`]) and saved the list. Bounded: a run
    // that never ended would otherwise wait here for ever, with the launch screen up.
    let Some(_one) = wait_for_previous_run(&ONE_RUN) else {
        return Err(no_start("the previous screen hasn't ended"));
    };
    ENDING.store(false, std::sync::atomic::Ordering::SeqCst);
    let Some(_instance) = mdm_ipc::instance_lock() else {
        return Err(no_start("the data folder is in use"));
    };
    crate::clock::start();
    crate::theme::prepare_fonts();
    let (tx, commands) = std::sync::mpsc::channel();
    let window: Arc<OnceLock<egui::Context>> = Default::default();
    let wake = window.clone();
    let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        if let Some(ctx) = wake.get() {
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    });
    let sink = mdm_ipc::Sink::new(tx.clone(), wake.clone());
    // The file and folder pickers ("..." buttons): Android's, through the Host.
    let _ = rfd::set_picker(Box::new(|kind, dir| {
        let kind = match kind {
            rfd::Pick::Folder => "folder",
            rfd::Pick::File => "file",
        };
        let dir = dir.map(|d| d.to_string_lossy().into_owned());
        host()?
            .pick(kind, dir.as_deref())
            .map(std::path::PathBuf::from)
    }));
    // The bottom bar's Browser opens the phone's browser (phonebrowser.rs, BrowserActivity).
    crate::app::phone::set_browser(Box::new(|url, entry| {
        crate::phonebrowser::open(url.as_deref(), entry)
    }));
    // Settings → Browser's rows read and change the browser's own settings.
    crate::app::phone::set_browser_settings(Box::new(crate::phonebrowser::SettingsRows));
    // Links other apps hand over (Share, a link opened with MDM) reach the app from here on,
    // those that came before it started first.
    links_channel(Some((tx.clone(), wake.clone())));
    // An edition that doesn't update its helpers from outside its store (edition.rs): the
    // helpers stay as the APK ships them.
    if !crate::edition::SELF_UPDATE {
        mdm_tools::freeze_helpers();
    }
    // The notifications, told from a thread of their own: the window draws no frames while the
    // app is in the background (`notices`).
    notices::start(Arc::new(HostTeller));
    let _ = mdm_ipc::serve(tx, move || wake());
    let rt = tokio::runtime::Runtime::new().map_err(|e| no_start(&e.to_string()))?;
    let handle = rt.handle().clone();
    let loaded = open_list(&data, "starting on Android");
    let z = crate::scale::startup(loaded.settings.interface_size);
    crate::theme::init_smooth_text(loaded.settings.smooth_text);
    crate::theme::set_ui_font(loaded.settings.interface_font.clone(), false, false);
    crate::theme::init_text_size(loaded.settings.interface_text_size);
    let _ = loaded.settings.for_disk();
    let _ = ACTIVITY.set(android_app.clone());
    let options = eframe::NativeOptions {
        android_app: Some(android_app),
        viewport: crate::window_builder().with_title(crate::MAIN_TITLE),
        ..Default::default()
    };
    let result = eframe::run_native(
        crate::APP_ID,
        options,
        Box::new(move |cc| {
            crate::scale::start(&cc.egui_ctx, z);
            let _ = window.set(cc.egui_ctx.clone());
            crate::clipboard::wake(&cc.egui_ctx);
            let _ = CONTEXT.set(cc.egui_ctx.clone());
            let app = Arc::new(std::sync::Mutex::new(crate::app::App::new(
                &cc.egui_ctx,
                handle,
                commands,
                sink,
                loaded,
                crate::Start::Shown,
            )));
            // The queues that ran when the app last ended run on (#2515).
            lock(&app).resume_queues(&crate::interrupted::take_queues());
            // What the window does without a window: the queues, a download's end, the
            // Scheduler, while the app is in the background (`background`).
            background::start(Arc::downgrade(&app));
            warm_video_tool();
            *RUNNING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::downgrade(&app));
            Ok(Box::new(OnAndroid {
                app,
                typed: String::new(),
                typing: false,
                interrupted: crate::interrupted::take(),
                applied: 1.0,
                frames: 0,
                keyboard: None,
                field: None,
            }))
        }),
    );
    links_channel(None);
    tracing::info!("the activity ended");
    // Neither Exit nor the activity's end: the window's loop ended by itself. eframe ended it
    // when a window event came before its window existed, as winit sends one for a
    // configuration change taken in place (a SIM registering, an overlay installed) in the
    // first instants after the start; our eframe now waits for the window then (#2179). Should
    // the loop still end unasked, the app starts again instead of being gone, in a new process
    // (one window event loop per process).
    let asked = QUIT_ASKED.load(std::sync::atomic::Ordering::SeqCst)
        || ENDING.load(std::sync::atomic::Ordering::SeqCst);
    if !asked {
        tracing::warn!("the window's loop ended before the app was closed: starting again");
    }
    mdm_crash::logs::flush(std::time::Duration::from_secs(2));
    if !asked && let Some(h) = host() {
        h.restart();
    }
    result
}

/// yt-dlp run once in the background a moment after the start, once the helpers are unpacked
/// (#2201): a phone's first video look-up otherwise pays Python's and the zipapp's cold start
/// (seconds on a phone) on top of the page's. Nothing when it isn't installed (the full edition
/// before its first use).
#[cfg(target_os = "android")]
fn warm_video_tool() {
    let spawned = std::thread::Builder::new()
        .name("warm-up".into())
        .spawn(|| {
            // After the first frames: the start's own reads go first.
            std::thread::sleep(std::time::Duration::from_secs(3));
            let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
            while mdm_tools::android::helpers().is_none() {
                if std::time::Instant::now() >= until {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            let Some(tool) = mdm_tools::tools_dir()
                .as_deref()
                .and_then(mdm_tools::installed)
            else {
                return;
            };
            if let Some(took) = mdm_tools::proc::warm_up(&tool.exe) {
                tracing::info!("yt-dlp warmed up in {} ms", took.as_millis());
            }
        });
    if let Err(e) = spawned {
        tracing::warn!("the warm-up didn't start: {e}");
    }
}

/// Exit (File → Exit, Exit when done...) was asked: the window's loop ending is meant
/// ([`run`]).
static QUIT_ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `App::quit`: the app closes because it was asked to.
pub fn quit_asked() {
    QUIT_ASKED.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// The app's window, for what reaches it from Java between frames ([`back_pressed`]).
#[cfg(target_os = "android")]
static CONTEXT: OnceLock<egui::Context> = OnceLock::new();

/// Back gestures and Back presses Java has seen since the last frame ([`back_pressed`]).
#[cfg(target_os = "android")]
static BACKS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The display's density (Android's `DisplayMetrics.density`: 1 at 160 dpi) and the user's font
/// scale (`Configuration.fontScale`), as `MainActivity` last gave them; (0, 1) before it has.
static DISPLAY: std::sync::Mutex<(f32, f32)> = std::sync::Mutex::new((0.0, 1.0));

/// The display's factor in the window's zoom now ([`OnAndroid::follow_display`]), as bits.
static DEVICE_ZOOM: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f80_0000);

/// `MainActivity`: the display's density and the user's font scale, at the start and at each
/// configuration change (the screen turned, another display, the system's font size).
pub fn display_changed(density: f32, font_scale: f32, animator_scale: f32) {
    *DISPLAY.lock().unwrap_or_else(|e| e.into_inner()) = (density, font_scale);
    // "Remove animations" (the animator's scale 0): the phone's loaders and transitions keep
    // still (phonekit).
    crate::phonekit::set_reduced_motion(animator_scale <= 0.0);
    // Slower or quicker, as the developer options set it: the app's motions follow too.
    if animator_scale > 0.0 {
        crate::phonekit::set_motion_scale(animator_scale);
    }
    CONFIG_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    #[cfg(target_os = "android")]
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}

/// How far the soft keyboard covers the window from its bottom, in pixels (0: no keyboard), as
/// `MainActivity` last said ([`keyboard_changed`]).
static KEYBOARD_PX: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The system's bars and the display's cutout over the window, in pixels (top, bottom, left,
/// right), as `MainActivity` last said ([`insets_changed`]): the window is drawn edge to edge,
/// behind them, and the content kept out of them.
static BARS_PX: std::sync::Mutex<[u32; 4]> = std::sync::Mutex::new([0; 4]);

/// `MainActivity`: the system bars' (and the cutout's) insets changed, in pixels.
pub fn insets_changed(top: i32, bottom: i32, left: i32, right: i32) {
    let px = [top, bottom, left, right].map(|v| u32::try_from(v).unwrap_or(0));
    let mut bars = BARS_PX.lock().unwrap_or_else(|e| e.into_inner());
    if *bars != px {
        *bars = px;
        #[cfg(target_os = "android")]
        if let Some(ctx) = CONTEXT.get() {
            ctx.request_repaint();
        }
    }
}

/// The system bars' insets in `ctx`'s points (top, bottom, left, right).
pub fn bar_insets(ctx: &egui::Context) -> [f32; 4] {
    let ppp = ctx.pixels_per_point().max(0.1);
    BARS_PX
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .map(|v| v as f32 / ppp)
}

/// `MainActivity`: the soft keyboard came, went or changed its height (its window insets): how
/// many pixels of the window's bottom it covers. The window keeps its size (resizing it as the
/// keyboard comes laid every page out again in the middle of the keyboard's own animation, and
/// the text box whose keyboard it was lost it: the keyboard went and came back again and again);
/// the content rect egui lays out in leaves it out instead (`OnAndroid::raw_input_hook`): the
/// phone's sheets and pages and the desktop layout's windows (a tablet, a phone turned) stand
/// above it.
pub fn keyboard_changed(px: i32) {
    let px = u32::try_from(px).unwrap_or(0);
    if KEYBOARD_PX.swap(px, std::sync::atomic::Ordering::Relaxed) != px {
        #[cfg(target_os = "android")]
        if let Some(ctx) = CONTEXT.get() {
            ctx.request_repaint();
        }
    }
}

/// The soft keyboard's height over the window, in `ctx`'s points (0 without one).
pub fn keyboard_height(ctx: &egui::Context) -> f32 {
    let px = KEYBOARD_PX.load(std::sync::atomic::Ordering::Relaxed);
    px as f32 / ctx.pixels_per_point().max(0.1)
}

/// How many configuration changes [`display_changed`] has seen: the theme looks at the phone's
/// light or dark setting again when it moves (`theme::system_changed`).
static CONFIG_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn config_generation() -> u64 {
    CONFIG_GENERATION.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether the phone shows its dark theme (Android's night mode), as the activity's
/// configuration says; None before the activity runs, or where nothing says.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn system_dark() -> Option<bool> {
    #[cfg(target_os = "android")]
    {
        use egui_winit::winit::platform::android::activity::ndk::configuration::{
            Configuration, UiModeNight,
        };
        // Read afresh from the app's resources: the activity's copy wasn't updated when the
        // phone's dark theme was switched while the app ran (the emulator's screenshots).
        let config = Configuration::from_asset_manager(&ACTIVITY.get()?.asset_manager());
        match config.ui_mode_night() {
            UiModeNight::Yes => Some(true),
            UiModeNight::No => Some(false),
            _ => None,
        }
    }
    #[cfg(not(target_os = "android"))]
    None
}

fn display() -> (f32, f32) {
    *DISPLAY.lock().unwrap_or_else(|e| e.into_inner())
}

/// The display's factor in the window's zoom ([`OnAndroid::follow_display`]): 1 until it is
/// known. `crate::scale` keeps it under the interface size the settings give.
pub fn applied_device_zoom() -> f32 {
    f32::from_bits(DEVICE_ZOOM.load(std::sync::atomic::Ordering::Relaxed))
}

/// The zoom that makes egui draw at the display's own density (`density`, Android's: 1 at 160
/// dpi) where winit's scale (`native`) is another, times the user's font scale (Android's
/// accessibility font size, 0.85 to 2). 1 while the density isn't known.
pub fn device_zoom(density: f32, font_scale: f32, native: f32) -> f32 {
    if !(density > 0.0 && native > 0.0 && density.is_finite() && native.is_finite()) {
        return 1.0;
    }
    let font = if font_scale.is_finite() {
        font_scale.clamp(0.85, 2.0)
    } else {
        1.0
    };
    density / native * font
}

/// Where links other apps hand over go ([`links_given`]): the app's command channel and what
/// wakes it, while the app runs; the links that came while it didn't.
type LinkChannel = (
    std::sync::mpsc::Sender<mdm_ipc::Incoming>,
    Arc<dyn Fn() + Send + Sync>,
);
static LINKS: std::sync::Mutex<(Vec<mdm_ipc::Command>, Option<LinkChannel>)> =
    std::sync::Mutex::new((Vec::new(), None));

/// The app's command channel for handed-over links (None when the app ends); the links that
/// waited for it go now.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn links_channel(channel: Option<LinkChannel>) {
    let mut links = LINKS.lock().unwrap_or_else(|e| e.into_inner());
    links.1 = channel;
    let waiting = std::mem::take(&mut links.0);
    drop(links);
    for cmd in waiting {
        hand(cmd);
    }
}

/// Text another app handed MDM (`MainActivity`: Share, or a link opened with MDM): each link in
/// it goes to the app as the desktop's command line gives one (Download File Info opens for it).
/// Before the app runs, they wait for it.
pub fn links_given(text: &str) {
    for url in links_in(text) {
        hand_link(url);
    }
}

/// A file another app handed MDM (`MainActivity`: a `.torrent` opened or shared), copied into
/// the app's cache: Add torrent opens for it, as for one given on the desktop's command line.
pub fn file_given(path: &str) {
    hand_link(path.to_owned());
}

/// The emulator's smoke test (android/README.md): `url` downloaded at once, with no Download File
/// Info, as the desktop's `/n` does. `MainActivity` takes it only in a debug build.
/// `show:<window>` instead opens that window, as the desktop's `/show <window>` does (the
/// emulator's screenshots of each screen, tools/shots/android.sh).
pub fn test_download(url: &str) {
    if let Some(window) = url.strip_prefix("show:") {
        hand(mdm_ipc::Command {
            show: Some(window.to_owned()),
            ..Default::default()
        });
        return;
    }
    hand(mdm_ipc::Command {
        url: Some(url.to_owned()),
        silent: true,
        ..Default::default()
    });
}

/// The emulator's queue test (android/README.md): each address (by whitespace) added to the main
/// queue as Download Later adds one, then the queue started. `MainActivity` takes it only in a
/// debug build.
pub fn test_queue(urls: &str) {
    for url in urls.split_whitespace() {
        hand(mdm_ipc::Command {
            url: Some(url.to_owned()),
            later: true,
            ..Default::default()
        });
    }
    hand(mdm_ipc::Command {
        start_queue: true,
        ..Default::default()
    });
}

/// A command from the phone's browser (a download it caught, a video page) to the app, through
/// the same gate as every link Android hands over ([`hand`]). A download that starts at once
/// (`silent`, asked in the browser's own sheet) while MDM's screen is in the background is added
/// by the background runner: the commands the window handles wait for the window, and the
/// browser is in front.
pub fn hand_command(cmd: mdm_ipc::Command) {
    #[cfg(target_os = "android")]
    if cmd.silent
        && !background::in_front()
        && cmd
            .url
            .as_deref()
            .and_then(crate::edition::refused)
            .is_none()
    {
        QUIET.lock().unwrap_or_else(|e| e.into_inner()).push(cmd);
        background::visible(false);
        return;
    }
    hand(cmd);
}

/// The browser's downloads waiting for the background runner ([`hand_command`]).
#[cfg(target_os = "android")]
static QUIET: std::sync::Mutex<Vec<mdm_ipc::Command>> = std::sync::Mutex::new(Vec::new());

#[cfg(target_os = "android")]
fn take_quiet() -> Vec<mdm_ipc::Command> {
    std::mem::take(&mut *QUIET.lock().unwrap_or_else(|e| e.into_inner()))
}

fn hand_link(url: String) {
    hand(mdm_ipc::Command {
        url: Some(url),
        ..Default::default()
    });
}

/// `cmd` to the app, or kept for it until it runs.
fn hand(cmd: mdm_ipc::Command) {
    // The one gate every link Android hands over passes (Share, a link opened with MDM, a
    // browser's download, a `.torrent`, the test extras): an address this edition doesn't
    // download from (edition.rs) is said and goes no further. The app's own entries (a typed
    // or pasted address, the clipboard, a video page, a download's start) ask edition.rs too.
    // The page it comes from counts too.
    if let Some(why) = [cmd.url.as_deref(), cmd.page_url.as_deref()]
        .into_iter()
        .flatten()
        .find_map(crate::edition::refused)
    {
        tracing::info!("an address this edition doesn't download from, not added");
        crate::dialogs::tell("Mister Download Manager", why);
        #[cfg(target_os = "android")]
        if let Some(ctx) = CONTEXT.get() {
            ctx.request_repaint();
        }
        return;
    }
    let mut links = LINKS.lock().unwrap_or_else(|e| e.into_inner());
    let unsent = match links.1.as_ref() {
        Some((tx, wake)) => match tx.send(mdm_ipc::Incoming { cmd, reply: None }) {
            Ok(()) => {
                wake();
                None
            }
            Err(std::sync::mpsc::SendError(back)) => Some(back.cmd),
        },
        None => Some(cmd),
    };
    if let Some(cmd) = unsent {
        links.0.push(cmd);
    }
}

/// The links in `text`, as a page's shared text has them ("Look at this: https://…"): web, FTP
/// and magnet addresses, in order, without the punctuation a sentence puts after them.
pub fn links_in(text: &str) -> Vec<String> {
    const SCHEMES: [&str; 4] = ["http://", "https://", "ftp://", "magnet:?"];
    let mut out: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let word = word.trim_start_matches(['(', '<', '"', '\'']);
        let lower = word.to_ascii_lowercase();
        if !SCHEMES.iter().any(|s| lower.starts_with(s)) {
            continue;
        }
        let link = word.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', '>', '"', '\'']);
        if link.len() > 9 && !out.iter().any(|l| l == link) {
            out.push(link.to_owned());
        }
    }
    out
}

/// The soft keyboard's action key (Done, Go) since the last frame ([`editor_action`]).
#[cfg(target_os = "android")]
static ENTERS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The soft keyboard's action key (its Done or Go, where a keyboard shows Enter): the next frame
/// gets it as Enter, which the text box answers as on the desktop (Add URL's OK).
#[cfg(target_os = "android")]
pub fn editor_action() {
    ENTERS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}

/// Whether Back has something to close: a window besides the main one, the drawer or a menu
/// sheet, as of the last frame. Without one, the activity goes to the background as Home sends
/// it (`MainActivity`'s back callback), the downloads going on.
#[cfg(target_os = "android")]
static BACK_CLOSES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Back, as the system's back gesture or button (the activity's back dispatcher, which Android
/// 13 and later use instead of a key): the next frame gets it as Esc ([`OnAndroid`]).
#[cfg(target_os = "android")]
pub fn back_pressed() {
    BACKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}

/// The activity is being destroyed ([`activity_ending`]): the app closes as Exit closes it.
#[cfg(target_os = "android")]
static ENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the activity is ending: a [`run`] that returns after this is the app closing, not the
/// engine stopping before its window (which [`StartupReport::Failed`] reports).
#[cfg(target_os = "android")]
pub fn ending() -> bool {
    ENDING.load(std::sync::atomic::Ordering::SeqCst)
}

/// The app while it runs, for the activity's end ([`activity_ending`]), which can't wait for a
/// frame.
#[cfg(target_os = "android")]
static RUNNING: std::sync::Mutex<Option<std::sync::Weak<std::sync::Mutex<crate::app::App>>>> =
    std::sync::Mutex::new(None);

/// The activity is being destroyed (the system relaunches it for a change it doesn't hand over,
/// or reclaims it): what Exit does at its end is done now, on the activity's thread: the
/// downloads stop and save where they are (they go on at the next start), the list and the
/// settings are written. `MainActivity` then ends the process (and starts the app again for a
/// relaunch): a process runs one window's event loop (winit can't make a second), so the app's
/// thread could neither go on in the activity Android makes next nor end by itself while no
/// window draws, and the activity's destruction, which waits for that thread, held the phone's
/// input until Android said the app wasn't responding.
#[cfg(target_os = "android")]
pub fn activity_ending() {
    activity_end();
}

/// `MainActivity.onDestroy` while downloads run: the activity goes, the app stays without a
/// screen and its downloads go on in the background (#2200); it ends once nothing runs
/// (`background`).
#[cfg(target_os = "android")]
pub fn activity_detached() {
    tracing::info!("the screen is closed: the downloads go on without it");
    background::detached();
}

#[cfg(target_os = "android")]
fn activity_end() {
    ENDING.store(true, std::sync::atomic::Ordering::SeqCst);
    let app = RUNNING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(std::sync::Weak::upgrade);
    let Some(app) = app else {
        return;
    };
    // On a thread of its own, waited for a bounded time: the activity's thread is Android's
    // main thread, which must answer within 5 s (the window's thread or the background one
    // may be in the middle of a pass, a disk slow to take the list).
    let (done, finished) = std::sync::mpsc::channel();
    let ended = std::thread::Builder::new()
        .name("activity-end".into())
        .spawn(move || {
            let mut app = app
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            app.end_within(std::time::Duration::from_millis(2500));
            let _ = done.send(());
        });
    if ended.is_err()
        || finished
            .recv_timeout(std::time::Duration::from_millis(3200))
            .is_err()
    {
        tracing::warn!("the activity ends before the app could save everything");
    }
}

/// The app as eframe runs it on Android: Back is Esc, which closes the window in front as on the
/// desktop. A key's Back (a keyboard's, an emulator's KEYCODE_BACK) comes to the window as
/// winit's BrowserBack; the gesture's through [`back_pressed`].
#[cfg(target_os = "android")]
struct OnAndroid {
    /// Shared with the background runner, which ticks it while the activity has no window
    /// (`background`); the window's passes and its ticks take turns.
    app: Arc<std::sync::Mutex<crate::app::App>>,
    /// The soft keyboard's text as last seen ([`typed_events`]).
    typed: String,
    /// Whether a text box had the keys at the last frame (the keyboard shown for it).
    typing: bool,
    /// The downloads running when the app last ended, to resume (`crate::interrupted::take`).
    interrupted: Vec<u64>,
    /// The display's factor in the window's zoom now ([`device_zoom`]).
    applied: f32,
    /// Frames drawn so far (the launch screen goes after the second, [`first_frame`]).
    frames: u32,
    /// The soft keyboard's kind last told to the activity (phonekit's `Keyboard`).
    keyboard: Option<crate::phonekit::Keyboard>,
    /// The text box with the keys as the keyboard was last told it ([`sync_field`]): its id,
    /// its text and its cursor (characters).
    field: Option<(egui::Id, String, (usize, usize))>,
}

/// The app, waited for if the background runner is ticking it.
#[cfg(target_os = "android")]
fn lock(app: &std::sync::Mutex<crate::app::App>) -> std::sync::MutexGuard<'_, crate::app::App> {
    app.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// After the window's tick or the background runner's: the notifications' stops taken as the
/// user's, and the running downloads listed for the notifications' thread when they changed.
#[cfg(target_os = "android")]
fn after_tick(app: &mut crate::app::App) {
    static WATCHED: std::sync::Mutex<Vec<(u64, usize)>> = std::sync::Mutex::new(Vec::new());
    let running = app.running_jobs();
    let mut watched = WATCHED.lock().unwrap_or_else(|e| e.into_inner());
    if running != *watched {
        notices::publish(app.watch_list());
        *watched = running;
    }
    // While a queue has downloads to start, the service stays between two of them.
    notices::set_busy(app.background_busy());
}

/// The notifications' Stop and Stop All (their downloads stopped already, perhaps in the
/// background): the user's own stops, so no queue starts them again.
#[cfg(target_os = "android")]
fn take_stops(app: &mut crate::app::App) {
    // A queue's due notice tapped (#2515): the queue starts, as its own Start starts it.
    for name in std::mem::take(&mut *QUEUE_STARTS.lock().unwrap_or_else(|e| e.into_inner())) {
        if app.start_queue_named(&name) {
            tracing::info!("the queue's due notice: the queue starts");
        } else {
            tracing::warn!("the queue's due notice: no such queue any more");
        }
    }
    let (all, ids) = notices::take_stops();
    if all {
        tracing::info!("the notification's Stop All");
        app.stop_all();
    }
    for id in ids {
        tracing::info!("the notification's Stop for download {id}");
        app.stop_by_hand(id);
    }
    // A download's notification's Cancel.
    for id in notices::take_cancels() {
        tracing::info!("the notification's Cancel for download {id}");
        app.cancel_download(id);
    }
    // A paused download's notification's Resume.
    for id in notices::take_resumes() {
        tracing::info!("the notification's Resume for download {id}");
        app.resume_from_notice(id);
    }
}

/// The activity, for its soft keyboard's text (GameActivity's text input state).
#[cfg(target_os = "android")]
static ACTIVITY: OnceLock<egui_winit::winit::platform::android::activity::AndroidApp> =
    OnceLock::new();

#[cfg(target_os = "android")]
impl eframe::App for OnAndroid {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.follow_display(ctx);
        let app = self.app.clone();
        let mut app = lock(&app);
        take_stops(&mut app);
        eframe::App::logic(&mut *app, ctx, frame);
        // What was downloading when the app last ended goes on.
        if !self.interrupted.is_empty() {
            let ids = std::mem::take(&mut self.interrupted);
            app.resume_interrupted(&ids);
        }
        after_tick(&mut app);
        drop(app);
        // The activity's window is gone and no frame is drawn: eframe's logic-only pass gets
        // here, and the closed window ends `run`.
        if ENDING.load(std::sync::atomic::Ordering::SeqCst) {
            tracing::info!("the activity is being destroyed: closing");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let app = self.app.clone();
        let mut app = lock(&app);
        eframe::App::ui(&mut *app, ui, frame);
        // A text's selection is what Back closes first (#2556).
        let closes = crate::crash::other_windows()
            || app.phone_overlay(ui.ctx())
            || crate::phonesel::active(ui.ctx());
        BACK_CLOSES.store(closes, std::sync::atomic::Ordering::Relaxed);
        // The browser's bars follow the Look chosen here (#2478).
        crate::phonebrowser::note_look(app.phone_look());
        drop(app);
        self.sync_field(ui.ctx());
        // The bars' icons follow the page's light or dark; the launch screen stays until the
        // second frame is drawn (the first lays the fonts out).
        bars(crate::theme::colors().dark);
        self.frames += 1;
        if self.frames == 2 {
            first_frame();
        } else if self.frames == 1 {
            ui.ctx().request_repaint();
        }
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        // The soft keyboard covers the window's bottom: egui leaves a safe area's insets out of
        // the content rect, so what is laid out stays above it. The window keeps its size.
        // The window is drawn edge to edge: the system's bars and the cutout are left out of the
        // content rect too (the pages paint their own colour behind them).
        let screen = ctx.viewport_rect().height();
        let covered = keyboard_height(ctx).min(screen * 0.7);
        let [top, bottom, left, right] = bar_insets(ctx);
        raw.safe_area_insets = Some(egui::SafeAreaInsets(egui::epaint::MarginF32 {
            top,
            bottom: covered.max(bottom),
            left,
            right,
        }));
        self.typed_events(ctx, raw);
        // Back: a key's (BrowserBack) and the gesture's ([`back_pressed`]).
        let mut backs = BACKS.swap(0, std::sync::atomic::Ordering::Relaxed);
        raw.events.retain(|e| match e {
            egui::Event::Key {
                key: egui::Key::BrowserBack,
                pressed,
                ..
            } => {
                backs += u32::from(*pressed);
                false
            }
            _ => true,
        });
        // Nothing for Back to close: the app goes to the background, as Android's apps do.
        if backs > 0 && !BACK_CLOSES.load(std::sync::atomic::Ordering::Relaxed) && to_back() {
            backs = 0;
        }
        // A text's selection takes the first Back itself: as Esc, the sheet or the page drawn
        // around the text would close first, with the selection on (#2556).
        if backs > 0 && crate::phonesel::take_back(ctx) {
            backs -= 1;
        }
        let enters = ENTERS.swap(0, std::sync::atomic::Ordering::Relaxed);
        for pressed in (0..enters).flat_map(|_| [true, false]) {
            raw.events.push(egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
        // Else Back is Esc, which closes the window, the drawer or the menu in front.
        for pressed in (0..backs).flat_map(|_| [true, false]) {
            raw.events.push(egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
    }
}

#[cfg(target_os = "android")]
impl OnAndroid {
    /// The display's density and the user's font scale (Android's, [`display_changed`]) in the
    /// window's zoom, followed as they change (another density when the screen changes, the
    /// font size in the system's settings): winit's scale is the configuration's density, and
    /// the zoom makes up the difference to the display's own and adds the font scale. The
    /// interface size MDM's settings give stays on top ([`crate::scale::device`]).
    fn follow_display(&mut self, ctx: &egui::Context) {
        let native = ctx
            .input(|i| i.viewport().native_pixels_per_point)
            .unwrap_or(1.0);
        let (density, font_scale) = display();
        // Every screen on Android is the phone's (`phone::active`, in either orientation), built
        // in dp from phonekit's parts: the font size set in Android's settings scales the text
        // only, as Android's own apps do (rows grow with their text). Zooming everything by it
        // where the screen is wide (a phone on its side) halved the width at 200 %, which then
        // took the bottom bar, the bars and all drawn twice as large over the list.
        crate::phonekit::set_text_scale(font_scale);
        let want = device_zoom(density, 1.0, native);
        if (want - self.applied).abs() < 0.001 {
            return;
        }
        tracing::info!(
            "display: density {density}, font scale {font_scale}, winit's scale {native}: zoom x{want}"
        );
        ctx.set_zoom_factor(ctx.zoom_factor() / self.applied * want);
        self.applied = want;
        DEVICE_ZOOM.store(want.to_bits(), std::sync::atomic::Ordering::Relaxed);
    }

    /// The soft keyboard's typing. GameActivity hands the keyboard's text to the app as a text
    /// input state (the whole text being edited), which winit doesn't pass on: the change since
    /// the last frame becomes egui's events (Backspaces for what went, then the text that came),
    /// for the text box that has the keys. Without one, the state starts again empty.
    fn typed_events(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        use egui_winit::winit::platform::android::activity::input::{TextInputState, TextSpan};
        let Some(activity) = ACTIVITY.get() else {
            return;
        };
        if !ctx.egui_wants_keyboard_input() {
            // No text box has the keys any more (its dialog closed): the keyboard goes.
            if std::mem::take(&mut self.typing) {
                activity.hide_soft_input(false);
            }
            self.keyboard = None;
            self.field = None;
            if !self.typed.is_empty() {
                self.typed.clear();
                activity.set_text_input_state(TextInputState {
                    text: String::new(),
                    selection: TextSpan { start: 0, end: 0 },
                    compose_region: None,
                });
            }
            return;
        }
        self.typing = true;
        // The keyboard the box wants (phonekit): numbers, an address, or text; told to the
        // activity when it changes. A frame that didn't say (the box not drawn in it: a sheet's
        // sizing pass, a page's first frame) keeps the box's keyboard: telling the activity
        // restarts the keyboard, which then jumps between its layouts while the user types.
        let kind = match crate::phonekit::take_keyboard() {
            Some(k) => k,
            None => self.keyboard.unwrap_or_default(),
        };
        if self.keyboard != Some(kind) {
            use egui_winit::winit::platform::android::activity::input::{
                ImeOptions, InputType, TextInputAction,
            };
            let input = match kind {
                crate::phonekit::Keyboard::Number => {
                    InputType::TYPE_CLASS_NUMBER | InputType::TYPE_NUMBER_FLAG_DECIMAL
                }
                crate::phonekit::Keyboard::Url => {
                    InputType::TYPE_CLASS_TEXT | InputType::TYPE_TEXT_VARIATION_URI
                }
                crate::phonekit::Keyboard::Text => InputType::TYPE_CLASS_TEXT,
            };
            // Never Android's full-screen keyboard (extract mode, a phone on its side): the box
            // and its sheet stay in sight above the keys. (The crate spells it IMG_.)
            activity.set_ime_editor_info(
                input,
                TextInputAction::Done,
                ImeOptions::IMG_FLAG_NO_EXTRACT_UI | ImeOptions::IME_FLAG_NO_FULLSCREEN,
            );
            self.keyboard = Some(kind);
            // The keyboard starts again: it is told the box's text and cursor again.
            if let Some((_, text, sel)) = &self.field {
                activity.set_text_input_state(ime_state(text, *sel));
            }
        }
        let state = activity.text_input_state();
        let now = state.text;
        if now == self.typed {
            // The keyboard moved the cursor itself (Gboard's swipe along the space bar): the box's
            // cursor follows, a tap on the box no longer placing it (phonekit's `field`).
            if let Some((id, text, sel)) = &mut self.field
                && *text == now
            {
                let (a, b) = (state.selection.start, state.selection.end);
                let ime_sel = (a.min(b), a.max(b));
                if ime_sel != utf16_span(text, *sel)
                    && let Some(mut edit) = egui::text_edit::TextEditState::load(ctx, *id)
                {
                    let at = |u: usize| chars_at_utf16(text, u);
                    let range = egui::text::CCursorRange::two(
                        egui::text::CCursor::new(at(ime_sel.0)),
                        egui::text::CCursor::new(at(ime_sel.1)),
                    );
                    edit.cursor.set_char_range(Some(range));
                    edit.store(ctx, *id);
                    *sel = (at(ime_sel.0), at(ime_sel.1));
                    ctx.request_repaint();
                }
            }
            return;
        }
        // The change lands where the keyboard made it: the box's text it replaced becomes the
        // box's selection, which what came replaces (a word typed over a selected one, a letter
        // typed in the middle, #2556). A box whose text isn't the keyboard's: from its end.
        let (lo, hi, middle) = typed_edit(&self.typed, &now);
        let placed = self
            .field
            .as_ref()
            .filter(|(_, text, _)| *text == self.typed)
            .and_then(|(id, _, _)| {
                let mut state = egui::text_edit::TextEditState::load(ctx, *id)?;
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(lo),
                        egui::text::CCursor::new(hi),
                    )));
                state.store(ctx, *id);
                Some(())
            })
            .is_some();
        let (gone, came) = if placed {
            // A removal with nothing in its place: one Backspace takes the selection.
            let empty = middle.split('\n').next().is_none_or(str::is_empty);
            (usize::from(lo < hi && empty), middle)
        } else {
            typed_change(&self.typed, &now)
        };
        for pressed in (0..gone).flat_map(|_| [true, false]) {
            raw.events.push(egui::Event::Key {
                key: egui::Key::Backspace,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
        // A line break is the keyboard's Enter (its action key, or Enter typed): a key press,
        // which a one-line text box answers (Add URL's OK), not text.
        for (k, part) in came.split('\n').enumerate() {
            if k > 0 {
                for pressed in [true, false] {
                    raw.events.push(egui::Event::Key {
                        key: egui::Key::Enter,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
            if !part.is_empty() {
                raw.events.push(egui::Event::Text(part.to_owned()));
            }
        }
        self.typed = now;
    }

    /// After the frame: the keyboard is told the text box's own text and cursor whenever they
    /// aren't what it holds. A box that gets the keys while it already holds text (an address
    /// filled in from the clipboard, a share, the browser) starts the keyboard with that text,
    /// so its Backspace (one, held, or a word at a time) has something to delete; text the app
    /// changed itself (Paste, Clear, a look-up's address) and a cursor moved by a tap reach the
    /// keyboard too. Every egui text box says its text in its output events (the accessibility
    /// ones): no box has to report itself.
    fn sync_field(&mut self, ctx: &egui::Context) {
        let Some(activity) = ACTIVITY.get() else {
            return;
        };
        if !ctx.egui_wants_keyboard_input() {
            return;
        }
        let Some(id) = ctx.memory(|m| m.focused()) else {
            return;
        };
        let said = ctx.output(|o| {
            o.events.iter().rev().find_map(|e| {
                let w = e.widget_info();
                (w.role == egui::Role::TextInput)
                    .then(|| w.current_text_value.clone())
                    .flatten()
            })
        });
        // A kit field says its own text each frame it has the keys (phonekit's `field`): the
        // events say nothing for one given the keys by a tap on its box.
        let kit = crate::phonekit::take_field_text()
            .filter(|(k, _)| *k == id)
            .map(|(_, t)| t);
        let said = kit.or(said);
        let known = match (&self.field, said) {
            (_, Some(text)) => text,
            (Some((was, text, _)), None) if *was == id => text.clone(),
            // A box that has the keys but said nothing yet: its first frame comes next.
            _ => return,
        };
        // A password box says bullets, not its text: the keyboard isn't told those.
        if !known.is_empty()
            && known
                .chars()
                .all(|c| c == egui::epaint::text::PASSWORD_REPLACEMENT_CHAR || c == '\u{34F}')
        {
            return;
        }
        let chars = known.chars().count();
        let sel = egui::text_edit::TextEditState::load(ctx, id)
            .and_then(|s| s.cursor.char_range())
            .map_or((chars, chars), |r| {
                let (a, b) = (r.primary.index.0, r.secondary.index.0);
                (a.min(b).min(chars), a.max(b).min(chars))
            });
        let same_box = self.field.as_ref().is_some_and(|(was, _, _)| *was == id);
        let ime = activity.text_input_state();
        // The keyboard typed since this frame's input was read: its text comes as the next
        // frame's events first (else that typing would be lost).
        if same_box && ime.text != self.typed {
            ctx.request_repaint();
            return;
        }
        // The keyboard holds the box's text and cursor already (it typed them): left alone, so
        // the word it is composing (its suggestions, its autocorrection) goes on undisturbed.
        let want = utf16_span(&known, sel);
        let (a, b) = (ime.selection.start, ime.selection.end);
        if same_box && ime.text == known && (a.min(b), a.max(b)) == want {
            self.typed = known.clone();
            self.field = Some((id, known, sel));
            return;
        }
        tracing::debug!(
            "keyboard told the box's text ({} chars, cursor {:?})",
            chars,
            sel
        );
        activity.set_text_input_state(ime_state(&known, sel));
        self.typed = known.clone();
        self.field = Some((id, known, sel));
    }
}

/// The keyboard's state for a text box: its text, its cursor or selection (`sel`, characters;
/// the activity counts UTF-16 units, as Java does) and nothing being composed.
#[cfg(target_os = "android")]
fn ime_state(
    text: &str,
    sel: (usize, usize),
) -> egui_winit::winit::platform::android::activity::input::TextInputState {
    use egui_winit::winit::platform::android::activity::input::{TextInputState, TextSpan};
    let (start, end) = utf16_span(text, sel);
    TextInputState {
        text: text.to_owned(),
        selection: TextSpan { start, end },
        compose_region: None,
    }
}

/// `sel` (character offsets in `text`) as UTF-16 offsets, the units Android's text uses.
pub fn utf16_span(text: &str, sel: (usize, usize)) -> (usize, usize) {
    let at = |n: usize| text.chars().take(n).map(char::len_utf16).sum::<usize>();
    (at(sel.0), at(sel.1))
}

/// The character offset in `text` at UTF-16 offset `u` (Android's), [`utf16_span`]'s inverse.
pub fn chars_at_utf16(text: &str, u: usize) -> usize {
    let mut units = 0;
    for (k, c) in text.chars().enumerate() {
        if units >= u {
            return k;
        }
        units += c.len_utf16();
    }
    text.chars().count()
}

/// What changed from `old` to `new` (a soft keyboard's text, [`OnAndroid::typed_events`]): how
/// many characters went from the end of what they share, and what came after it.
pub fn typed_change(old: &str, new: &str) -> (usize, String) {
    let shared = old
        .char_indices()
        .zip(new.chars())
        .take_while(|((_, a), b)| a == b)
        .last()
        .map_or(0, |((i, a), _)| i + a.len_utf8());
    (old[shared..].chars().count(), new[shared..].to_owned())
}

/// What changed from `old` to `new` (a soft keyboard's text): the characters of `old` it
/// replaced (`lo..hi`, what they share before and after left out) and what came in their place.
pub fn typed_edit(old: &str, new: &str) -> (usize, usize, String) {
    let (o, n): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
    let pre = o.iter().zip(&n).take_while(|(a, b)| a == b).count();
    let room = o.len().min(n.len()) - pre;
    let post = o
        .iter()
        .rev()
        .zip(n.iter().rev())
        .take(room)
        .take_while(|(a, b)| a == b)
        .count();
    (pre, o.len() - post, n[pre..n.len() - post].iter().collect())
}

/// One of Android's font families (/system/etc/fonts.xml): its name (`sans-serif`…) or the
/// languages it is for (`und-Arab`, `zh-Hans`, `ja`…), and its regular font's file and face index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontFamily {
    pub name: Option<String>,
    pub langs: Vec<String>,
    pub file: std::path::PathBuf,
    pub index: u32,
}

/// Android's font families, in the order the system falls back through them (fonts.xml's own),
/// read once. Empty where there is no fonts.xml (the tests' Linux).
pub fn font_families() -> &'static [FontFamily] {
    static FAMILIES: OnceLock<Vec<FontFamily>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let xml = std::fs::read_to_string("/system/etc/fonts.xml").unwrap_or_default();
        parse_fonts_xml(&xml, std::path::Path::new("/system/fonts"))
    })
}

/// fonts.xml's families: each one's regular upright font (weight 400, else its first), in
/// `dir`. A family whose file isn't named is left out.
pub fn parse_fonts_xml(xml: &str, dir: &std::path::Path) -> Vec<FontFamily> {
    let Ok(doc) = roxmltree::Document::parse(xml) else {
        return Vec::new();
    };
    doc.root_element()
        .children()
        .filter(|n| n.has_tag_name("family"))
        .filter_map(|family| {
            let fonts: Vec<_> = family
                .children()
                .filter(|n| n.has_tag_name("font") && n.attribute("style") != Some("italic"))
                .collect();
            let font = fonts
                .iter()
                .find(|f| f.attribute("weight").is_none_or(|w| w == "400"))
                .or(fonts.first())?;
            // The file is the font element's own text (an <axis> may follow it).
            let file = font
                .children()
                .filter(|n| n.is_text())
                .filter_map(|n| n.text())
                .map(str::trim)
                .find(|t| !t.is_empty())?;
            Some(FontFamily {
                name: family.attribute("name").map(str::to_owned),
                langs: family
                    .attribute("lang")
                    .unwrap_or_default()
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect(),
                file: dir.join(file),
                index: font
                    .attribute("index")
                    .and_then(|index| index.parse().ok())
                    .unwrap_or_default(),
            })
        })
        .collect()
}

/// The system's medium font: the sans-serif family's weight-500 upright face (Material's Medium,
/// for titles, labels and buttons), with the axis values fonts.xml gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct MediumFont {
    pub file: std::path::PathBuf,
    pub index: u32,
    /// Variation axes and values (`wght` 500 on a variable Roboto); none for a static file.
    pub axes: Vec<(String, f32)>,
}

/// [`parse_medium_font`] of the system's fonts.xml, read once.
pub fn medium_font() -> Option<&'static MediumFont> {
    static MEDIUM: OnceLock<Option<MediumFont>> = OnceLock::new();
    MEDIUM
        .get_or_init(|| {
            let xml = std::fs::read_to_string("/system/etc/fonts.xml").unwrap_or_default();
            parse_medium_font(&xml, std::path::Path::new("/system/fonts"))
        })
        .as_ref()
}

/// fonts.xml's sans-serif family's weight-500 upright font (Roboto-Medium.ttf on older systems,
/// the variable Roboto at `wght` 500 on newer ones); else, when its regular font is variable
/// (has a `wght` axis), that font at `wght` 500. None when the family has neither.
pub fn parse_medium_font(xml: &str, dir: &std::path::Path) -> Option<MediumFont> {
    let doc = roxmltree::Document::parse(xml).ok()?;
    let family = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("family") && n.attribute("name") == Some("sans-serif"))?;
    let upright: Vec<_> = family
        .children()
        .filter(|n| n.has_tag_name("font") && n.attribute("style") != Some("italic"))
        .collect();
    let font_of = |font: &roxmltree::Node| -> Option<MediumFont> {
        let file = font
            .children()
            .filter(|n| n.is_text())
            .filter_map(|n| n.text())
            .map(str::trim)
            .find(|t| !t.is_empty())?;
        let axes = font
            .children()
            .filter(|n| n.has_tag_name("axis"))
            .filter_map(|a| {
                let tag = a.attribute("tag")?;
                let value = a.attribute("stylevalue")?.parse::<f32>().ok()?;
                // A tag is four printable ASCII letters (egui refuses others).
                (tag.len() == 4 && tag.bytes().all(|b| (0x20..=0x7e).contains(&b)))
                    .then(|| (tag.to_owned(), value))
            })
            .collect();
        Some(MediumFont {
            file: dir.join(file),
            index: font
                .attribute("index")
                .and_then(|index| index.parse().ok())
                .unwrap_or_default(),
            axes,
        })
    };
    if let Some(medium) = upright
        .iter()
        .find(|f| f.attribute("weight") == Some("500"))
    {
        return font_of(medium);
    }
    let regular = upright
        .iter()
        .find(|f| f.attribute("weight").is_none_or(|w| w == "400"))?;
    let mut font = font_of(regular)?;
    let wght = font.axes.iter_mut().find(|(tag, _)| tag == "wght")?;
    wght.1 = 500.0;
    Some(font)
}

static DOWNLOADS: OnceLock<std::path::PathBuf> = OnceLock::new();

/// Where downloads go unless Options says otherwise: the phone's Download folder, MDM's own
/// folder in it (given by `crates/android` at the start). Made if it isn't there: it is MDM's,
/// and the first download shouldn't ask to create it (Download File Info asks for a folder
/// the user typed).
pub fn set_downloads_dir(dir: std::path::PathBuf) {
    if let Err(e) = std::fs::create_dir_all(&dir) {
        tracing::warn!("the downloads folder {}: {e}", dir.display());
    }
    let _ = DOWNLOADS.set(dir);
}

/// [`set_downloads_dir`]'s folder (the desktop's Downloads has no counterpart here).
pub fn downloads_dir() -> Option<std::path::PathBuf> {
    DOWNLOADS.get().cloned()
}

/// The default browser, for the User-Agent of links added by hand: none known here.
pub fn default_browser() -> Option<mdm_engine::agent::Found> {
    None
}

/// A file type's icon from the system: none here (MDM's own are drawn).
pub fn file_icon(_what: &crate::fileicons::What, _px: u32) -> Option<crate::fileicons::Native> {
    None
}

/// The system's picture of a file, for the preview pane: none asked of Android yet (the pane
/// shows the type's icon).
pub fn thumbnail(_path: &std::path::Path, _px: u32) -> Option<crate::preview::Picture> {
    None
}

/// The Scheduler's alarm, as the Android app sets it ([`Host::wake_at`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alarm {
    /// When it goes off (seconds since 1970, UTC): [`crate::wake::LEAD`] before the start.
    pub at: i64,
    /// The queue's start (seconds since 1970, UTC).
    pub start: i64,
    /// The queue's name.
    pub queue: String,
    /// What the phone shows for it, in the app's language, kept by the Android app for when it
    /// goes off with the app closed ([`alarm_words`]).
    pub words: String,
}

/// The Scheduler's start time, as the host's alarm: `(at, start, queue)` (seconds since 1970,
/// UTC), or none.
pub fn wake_at(at: Option<(i64, i64, &str)>) -> Result<(), String> {
    let alarm = at.map(|(at, start, queue)| Alarm {
        at,
        start,
        queue: queue.to_owned(),
        words: alarm_words(queue),
    });
    match host() {
        Some(h) => h.wake_at(alarm.as_ref()),
        None => Err("no Android host".into()),
    }
}

/// What the alarm's notifications say, as JSON for the Android app: `waiting` (the ongoing
/// notification while the queue's start comes, MDM closed), `due_title` and `due_text` (the
/// notice when Android doesn't let MDM start it by itself: a tap starts it).
pub fn alarm_words(queue: &str) -> String {
    // The main queue's name is shown in the app's language, as everywhere.
    let name = [("queue", crate::i18n::t(queue))];
    serde_json::json!({
        "waiting": crate::i18n::fmt(
            // i18n: the phone's notification while Mister Download Manager, closed, waits a moment for a queue's start time to start it; {queue} = the queue's name
            crate::i18n::t("Starting the queue \"{queue}\" at its start time"),
            &name,
        ),
        "due_title": crate::i18n::fmt(
            // i18n: the phone's notice at a queue's start time when Android doesn't let Mister Download Manager start it while it is closed; {queue} = the queue's name
            crate::i18n::t("The queue \"{queue}\" is due to start"),
            &name,
        ),
        // i18n: the phone's notice at a queue's start time, under "The queue … is due to start": a tap opens Mister Download Manager and starts the queue
        "due_text": crate::i18n::t("Tap to start it now"),
    })
    .to_string()
}

/// Whether the Scheduler can start the app at a time: with the host's exact alarm, once there
/// is a host.
pub fn wake_support() -> crate::wake::Support {
    if host().is_some() {
        crate::wake::Support::Ready
    } else {
        crate::wake::Support::NoAlarm
    }
}

/// A wake lock and a Wi-Fi lock while downloads run (the host's), and with them the service
/// that keeps the app running in the background.
pub fn keep_awake(reason: Option<&str>) -> bool {
    notices::note_reason(reason);
    host().is_some_and(|h| h.keep_awake(reason))
}

/// The notifications' thread tells the [`Host`] ([`notices::Teller`]).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
struct HostTeller;

impl notices::Teller for HostTeller {
    fn status(&self, line: &str, stop: &str) {
        if let Some(h) = host() {
            h.status(line, stop);
        }
    }
    fn downloads(&self, json: &str) {
        if let Some(h) = host() {
            h.downloads(json);
        }
    }
    fn awake(&self, reason: Option<&str>) {
        if let Some(h) = host() {
            h.keep_awake(reason);
        }
    }
}

fn keychain(
    op: &str,
    service: &str,
    account: &str,
    secret: Option<&str>,
) -> Result<Option<String>, crate::secrets::Fault> {
    let Some(h) = host() else {
        return Err(crate::secrets::Fault::Missing);
    };
    h.keychain(op, service, account, secret)
        .map_err(crate::secrets::Fault::Failed)
}

pub fn keychain_probe(service: &str) -> Result<(), crate::secrets::Fault> {
    keychain("probe", service, "", None).map(|_| ())
}

pub fn keychain_read(
    service: &str,
    account: &str,
) -> Result<Option<String>, crate::secrets::Fault> {
    keychain("read", service, account, None)
}

pub fn keychain_write(
    service: &str,
    account: &str,
    _label: &str,
    secret: &str,
) -> Result<(), crate::secrets::Fault> {
    keychain("write", service, account, Some(secret)).map(|_| ())
}

pub fn keychain_delete(service: &str, account: &str) -> Result<(), crate::secrets::Fault> {
    keychain("delete", service, account, None).map(|_| ())
}

pub fn keychain_list(service: &str) -> Result<Vec<String>, crate::secrets::Fault> {
    keychain("list", service, "", None).map(|l| {
        l.unwrap_or_default()
            .lines()
            .filter(|a| !a.is_empty())
            .map(str::to_owned)
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::Fault;
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    /// #2481: the phone's region as the activity reads it: a US phone writes month first and
    /// 12-hour, a German one day first and 24-hour, Japan year first; an answer it can't read
    /// leaves the language's convention.
    #[test]
    fn the_phones_region_writes_dates_its_way() {
        use crate::regional::DateOrder;
        let us = parse_region("mdy,0,0").unwrap();
        assert_eq!(
            (us.order, us.clock24, us.week_start),
            (DateOrder::Mdy, false, 0)
        );
        let de = parse_region("dmy,1,1").unwrap();
        assert_eq!(
            (de.order, de.clock24, de.week_start),
            (DateOrder::Dmy, true, 1)
        );
        assert_eq!(parse_region("ymd,1,0").unwrap().order, DateOrder::Ymd);
        assert!(!parse_region("mdy,0,0").unwrap().custom);
        assert_eq!(parse_region(""), None);
        assert_eq!(parse_region("mdy,0,9"), None);
        assert_eq!(parse_region("xyz,1,1"), None);
    }

    /// The Android app's side, as a test stands in for it: a keystore in memory, the alarm and
    /// the wake lock remembered.
    #[derive(Default)]
    struct Fake {
        keys: Mutex<BTreeMap<(String, String), String>>,
        alarm: Mutex<Option<Alarm>>,
        awake: Mutex<Option<String>>,
        opened: Mutex<Vec<String>>,
        clip: Mutex<(Option<String>, u64)>,
        bars: Mutex<Vec<String>>,
    }

    impl Host for Fake {
        fn selection_bar(&self, rect: Option<[i32; 4]>, items: &str, text: &str, editable: bool) {
            self.bars
                .lock()
                .unwrap()
                .push(format!("{rect:?} {items} {text} {editable}"));
        }
        fn keychain(
            &self,
            op: &str,
            service: &str,
            account: &str,
            secret: Option<&str>,
        ) -> Result<Option<String>, String> {
            let mut keys = self.keys.lock().unwrap();
            let key = (service.to_owned(), account.to_owned());
            match op {
                "probe" => Ok(None),
                "read" => Ok(keys.get(&key).cloned()),
                "write" => {
                    keys.insert(key, secret.ok_or("no secret")?.to_owned());
                    Ok(None)
                }
                "delete" => Ok(keys.remove(&key).map(|_| String::new())),
                "list" => Ok(Some(
                    keys.keys()
                        .filter(|(s, _)| s == service)
                        .map(|(_, a)| format!("{a}\n"))
                        .collect(),
                )),
                _ => Err(format!("unknown op {op}")),
            }
        }
        fn wake_at(&self, alarm: Option<&Alarm>) -> Result<(), String> {
            *self.alarm.lock().unwrap() = alarm.cloned();
            Ok(())
        }
        fn keep_awake(&self, reason: Option<&str>) -> bool {
            *self.awake.lock().unwrap() = reason.map(str::to_owned);
            true
        }
        fn to_back(&self) -> bool {
            true
        }
        fn downloads(&self, json: &str) {
            self.opened
                .lock()
                .unwrap()
                .push(format!("downloads {json}"));
        }
        fn pick(&self, kind: &str, _dir: Option<&str>) -> Option<String> {
            Some(format!("/picked/{kind}"))
        }
        fn clipboard(&self, op: &str, text: Option<&str>) -> Result<Option<String>, String> {
            let mut clip = self.clip.lock().unwrap();
            match op {
                "get" => Ok(clip.0.clone()),
                "set" => {
                    clip.0 = text.map(str::to_owned);
                    clip.1 += 1;
                    Ok(None)
                }
                "changes" => Ok(Some(clip.1.to_string())),
                _ => Err(format!("unknown op {op}")),
            }
        }
        fn status(&self, line: &str, stop: &str) {
            self.opened
                .lock()
                .unwrap()
                .push(format!("status {line} / {stop}"));
        }
        fn open(&self, kind: &str, target: &str) -> Result<(), String> {
            self.opened.lock().unwrap().push(format!("{kind} {target}"));
            Ok(())
        }
    }

    /// A queue's name (a constant: a literal given to `wake_at` would be taken for a text to
    /// translate, as it hands the name on to `i18n::t`).
    const QUEUE: &str = "night";

    /// One test for the whole module: the host is given once per process.
    #[test]
    fn calls_reach_the_host() {
        assert!(matches!(keychain_probe("mdm"), Err(Fault::Missing)));
        assert!(wake_at(Some((1, 61, QUEUE))).is_err());
        assert_eq!(wake_support(), crate::wake::Support::NoAlarm);
        assert!(!keep_awake(Some("downloads")));
        assert!(!to_back(), "no activity to send back yet");
        assert!(open_with_system("view", "/sdcard/Download/a.bin").is_err());

        let fake = Arc::new(Fake::default());
        assert!(set_host(fake.clone()));
        assert!(!set_host(Arc::new(Fake::default())), "the first host stays");

        assert!(keychain_probe("mdm").is_ok());
        assert_eq!(keychain_read("mdm", "debrid").unwrap(), None);
        keychain_write("mdm", "debrid", "label", "token-1").unwrap();
        keychain_write("mdm", "proxy", "label", "secret").unwrap();
        keychain_write("other", "x", "label", "y").unwrap();
        assert_eq!(
            keychain_read("mdm", "debrid").unwrap().as_deref(),
            Some("token-1")
        );
        assert_eq!(keychain_list("mdm").unwrap(), ["debrid", "proxy"]);
        keychain_delete("mdm", "debrid").unwrap();
        assert_eq!(keychain_list("mdm").unwrap(), ["proxy"]);

        assert_eq!(wake_support(), crate::wake::Support::Ready);
        // The alarm carries the start and the queue, and the words its notices show while the
        // app is closed (#2515), the queue named in them.
        wake_at(Some((1_800_000_000, 1_800_000_060, QUEUE))).unwrap();
        let alarm = fake.alarm.lock().unwrap().clone().unwrap();
        assert_eq!((alarm.at, alarm.start), (1_800_000_000, 1_800_000_060));
        assert_eq!(alarm.queue, QUEUE);
        let words: serde_json::Value = serde_json::from_str(&alarm.words).unwrap();
        for key in ["waiting", "due_title", "due_text"] {
            assert!(words[key].as_str().is_some_and(|w| !w.is_empty()), "{key}");
        }
        assert!(words["due_title"].as_str().unwrap().contains(QUEUE));
        wake_at(None).unwrap();
        assert_eq!(*fake.alarm.lock().unwrap(), None);
        assert!(keep_awake(Some("downloads")));
        assert_eq!(fake.awake.lock().unwrap().as_deref(), Some("downloads"));
        assert!(keep_awake(None));
        assert_eq!(*fake.awake.lock().unwrap(), None);
        assert!(to_back());
        assert_eq!(clipboard_read(), crate::clipboard::Read::NoText);
        let before = clipboard_changes();
        assert!(clipboard_write("https://example.com/a.zip"));
        assert_ne!(clipboard_changes(), before);
        assert_eq!(
            clipboard_read(),
            crate::clipboard::Read::Text("https://example.com/a.zip".into())
        );
        open_with_system("chooser", "/sdcard/Download/a.bin").unwrap();
        assert_eq!(
            *fake.opened.lock().unwrap(),
            ["chooser /sdcard/Download/a.bin"]
        );

        assert!(default_browser().is_none());

        // #2556: the selection toolbar is told of a change only, and its taps come back once.
        let ask = crate::phonesel::BarAsk {
            rect: egui::Rect::from_min_max(egui::pos2(10.0, 20.0), egui::pos2(60.0, 40.0)),
            items: vec!["copy".into(), "selectAll".into()],
            text: "example".into(),
            editable: false,
        };
        assert!(selection_bar_supported());
        selection_bar(Some(&ask), 2.0);
        selection_bar(Some(&ask), 2.0);
        selection_bar(None, 2.0);
        assert_eq!(
            *fake.bars.lock().unwrap(),
            [
                "Some([20, 40, 120, 80]) copy\nselectAll example false",
                "None   false"
            ]
        );
        selection_action("copy", None);
        selection_action("replace", Some("exemple".into()));
        selection_action("unknown", None);
        assert_eq!(take_selection_action(), Some(crate::phonesel::Action::Copy));
        assert_eq!(
            take_selection_action(),
            Some(crate::phonesel::Action::Replace("exemple".into()))
        );
        assert_eq!(take_selection_action(), None);
    }

    /// The display's own density wins over winit's, and the font scale applies on top, kept
    /// within Android's range; an unknown density changes nothing.
    #[test]
    fn the_zoom_follows_the_display_and_the_font_scale() {
        assert_eq!(device_zoom(2.625, 1.0, 2.625), 1.0);
        assert_eq!(device_zoom(2.625, 1.0, 1.0), 2.625);
        assert_eq!(device_zoom(3.5, 1.3, 3.5), 1.3);
        assert_eq!(device_zoom(2.0, 5.0, 2.0), 2.0);
        assert_eq!(device_zoom(2.0, 0.5, 2.0), 0.85);
        assert_eq!(device_zoom(0.0, 1.3, 2.0), 1.0);
        assert_eq!(device_zoom(2.0, f32::NAN, 2.0), 1.0);
    }

    /// Shared text's links: in order, once each, without a sentence's punctuation.
    #[test]
    fn links_are_found_in_shared_text() {
        assert_eq!(
            links_in("Look at this: https://example.com/a.zip, and (http://x.org/b.iso)."),
            ["https://example.com/a.zip", "http://x.org/b.iso"]
        );
        assert_eq!(
            links_in("magnet:?xt=urn:btih:abc&dn=x\nftp://h/f.bin https://example.com/a.zip"),
            ["magnet:?xt=urn:btih:abc&dn=x", "ftp://h/f.bin"]
                .into_iter()
                .chain(["https://example.com/a.zip"])
                .collect::<Vec<_>>()
        );
        assert!(links_in("no links here, just www.example.com").is_empty());
        assert_eq!(
            links_in("HTTPS://Example.com/x https://Example.com/x"),
            ["HTTPS://Example.com/x", "https://Example.com/x"]
        );
    }

    /// The soft keyboard's text, frame to frame: typed on, corrected, replaced.
    #[test]
    fn typed_text_becomes_backspaces_and_text() {
        assert_eq!(typed_change("", "h"), (0, "h".to_owned()));
        assert_eq!(typed_change("http", "https:/"), (0, "s:/".to_owned()));
        assert_eq!(typed_change("helo", "hello"), (1, "lo".to_owned()));
        assert_eq!(typed_change("abc", ""), (3, String::new()));
        assert_eq!(typed_change("same", "same"), (0, String::new()));
        assert_eq!(typed_change("наб", "набо"), (0, "о".to_owned()));
        assert_eq!(typed_change("日本", "日本語"), (0, "語".to_owned()));
        assert_eq!(typed_change("café", "cafe"), (1, "e".to_owned()));
    }

    /// #2556: a keyboard's change is the part of the text it replaced and what came there, so
    /// a word typed over a selection, or a letter in the middle, lands where it was typed.
    #[test]
    fn typed_text_replaces_where_it_was_typed() {
        assert_eq!(typed_edit("", "h"), (0, 0, "h".to_owned()));
        assert_eq!(typed_edit("helo", "hello"), (3, 3, "l".to_owned()));
        assert_eq!(typed_edit("abcdef", "abcXdef"), (3, 3, "X".to_owned()));
        assert_eq!(
            typed_edit("https://example.com/a", "https://mirror.com/a"),
            (8, 15, "mirror".to_owned())
        );
        assert_eq!(typed_edit("abc def", "abc "), (4, 7, String::new()));
        assert_eq!(typed_edit("aaa", "aaaa"), (3, 3, "a".to_owned()));
        assert_eq!(typed_edit("same", "same"), (4, 4, String::new()));
        assert_eq!(typed_edit("наб", "набо"), (3, 3, "о".to_owned()));
        assert_eq!(typed_edit("日本語", "日語"), (1, 2, String::new()));
    }

    /// fonts.xml as Android 14 writes it: named families, language families (one with two
    /// languages, one variable font with axes), italics passed over.
    #[test]
    fn fonts_xml_is_read_in_its_order() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<familyset version="23">
    <family name="sans-serif">
        <font weight="100" style="normal">Roboto-Regular.ttf
            <axis tag="wght" stylevalue="100" />
        </font>
        <font weight="400" style="normal">Roboto-Regular.ttf
            <axis tag="wght" stylevalue="400" />
        </font>
        <font weight="400" style="italic">Roboto-Italic.ttf</font>
    </family>
    <alias name="arial" to="sans-serif" />
    <family lang="und-Arab" variant="elegant">
        <font weight="400" style="normal">NotoNaskhArabic-Regular.ttf</font>
        <font weight="700" style="normal">NotoNaskhArabic-Bold.ttf</font>
    </family>
    <family lang="zh-Hans">
        <font weight="400" style="normal" index="2">NotoSansCJK-Regular.ttc</font>
    </family>
    <family lang="und-Zsye und-Zsym">
        <font weight="400" style="normal">NotoColorEmoji.ttf</font>
    </family>
    <family lang="und-Thai"><font style="italic">ItalicOnly.ttf</font></family>
</familyset>"#;
        let dir = std::path::Path::new("/system/fonts");
        let got = parse_fonts_xml(xml, dir);
        let files: Vec<_> = got.iter().map(|f| f.file.clone()).collect();
        assert_eq!(
            files,
            [
                dir.join("Roboto-Regular.ttf"),
                dir.join("NotoNaskhArabic-Regular.ttf"),
                dir.join("NotoSansCJK-Regular.ttc"),
                dir.join("NotoColorEmoji.ttf"),
            ]
        );
        assert_eq!(got[0].name.as_deref(), Some("sans-serif"));
        assert_eq!(got[1].langs, ["und-Arab"]);
        assert_eq!(
            got.iter().map(|family| family.index).collect::<Vec<_>>(),
            [0, 0, 2, 0]
        );
        assert_eq!(got[3].langs, ["und-Zsye", "und-Zsym"]);
        assert!(parse_fonts_xml("not xml", dir).is_empty());
    }

    /// Material's Medium: the sans-serif family's weight-500 font as fonts.xml names it (a
    /// variable Roboto with its axes, or a static Roboto-Medium.ttf), else its variable regular
    /// font at weight 500; none when neither is there.
    #[test]
    fn the_medium_font_is_found() {
        let dir = std::path::Path::new("/system/fonts");
        let variable = r#"<familyset>
    <family name="sans-serif">
        <font weight="400" style="normal">Roboto-Regular.ttf
            <axis tag="ital" stylevalue="0" />
            <axis tag="wdth" stylevalue="100" />
            <axis tag="wght" stylevalue="400" />
        </font>
        <font weight="500" style="italic">Roboto-Italic.ttf
            <axis tag="wght" stylevalue="500" />
        </font>
        <font weight="500" style="normal">Roboto-Regular.ttf
            <axis tag="ital" stylevalue="0" />
            <axis tag="wdth" stylevalue="100" />
            <axis tag="wght" stylevalue="500" />
        </font>
    </family>
</familyset>"#;
        let m = parse_medium_font(variable, dir).unwrap();
        assert_eq!(m.file, dir.join("Roboto-Regular.ttf"));
        assert_eq!(
            m.axes,
            [
                ("ital".to_owned(), 0.0),
                ("wdth".to_owned(), 100.0),
                ("wght".to_owned(), 500.0)
            ]
        );
        let static_files = r#"<familyset><family name="sans-serif">
            <font weight="400" style="normal">Roboto-Regular.ttf</font>
            <font weight="500" style="normal">Roboto-Medium.ttf</font>
        </family></familyset>"#;
        let m = parse_medium_font(static_files, dir).unwrap();
        assert_eq!((m.file, m.axes.len()), (dir.join("Roboto-Medium.ttf"), 0));
        let only_regular = r#"<familyset><family name="sans-serif">
            <font weight="400" style="normal">Roboto-Regular.ttf<axis tag="wght" stylevalue="400"/></font>
        </family></familyset>"#;
        let m = parse_medium_font(only_regular, dir).unwrap();
        assert_eq!(m.axes, [("wght".to_owned(), 500.0)]);
        let no_axis = r#"<familyset><family name="sans-serif">
            <font weight="400" style="normal">DroidSans.ttf</font>
        </family></familyset>"#;
        assert_eq!(parse_medium_font(no_axis, dir), None);
        assert_eq!(parse_medium_font("not xml", dir), None);
    }

    /// The keyboard is told a box's cursor in UTF-16 units: an emoji counts two, an accent one.
    #[test]
    fn cursor_in_utf16_units() {
        assert_eq!(utf16_span("https://a.b/c", (13, 13)), (13, 13));
        assert_eq!(utf16_span("", (0, 0)), (0, 0));
        assert_eq!(utf16_span("é😀x", (2, 3)), (3, 4));
        assert_eq!(chars_at_utf16("é😀x", 3), 2);
        assert_eq!(chars_at_utf16("abc", 9), 3);
        // What the keyboard deleted from the end of the box's own text: one Backspace each.
        assert_eq!(
            typed_change("https://a.b/c", "https://a.b/"),
            (1, String::new())
        );
        assert_eq!(typed_change("https://a.b/c", ""), (13, String::new()));
    }

    /// #3243: only a removable volume's paths go through a folder's grant; the phone's own
    /// storage, the app's own and odd paths keep theirs.
    #[test]
    fn removable_volumes_only() {
        use std::path::Path;
        assert!(removable(Path::new("/storage/4A60-E415/Cinema")));
        assert!(removable(Path::new("/storage/4A60-E415")));
        assert!(!removable(Path::new("/storage/emulated/0/Download")));
        assert!(!removable(Path::new("/storage/self/primary/Download")));
        assert!(!removable(Path::new(
            "/data/user/0/com.misterdownloadmanager.android/files"
        )));
        assert!(!removable(Path::new("storage/4A60-E415/Cinema")));
        assert!(!removable(Path::new("/storage")));
    }

    /// `Docs.kt`'s answers as the engine takes them.
    #[test]
    fn document_answers() {
        use mdm_engine::docs::Entry;
        assert_eq!(doc_entry("d").unwrap(), Entry::Dir);
        assert_eq!(doc_entry("f1234").unwrap(), Entry::File(1234));
        assert!(doc_entry("f").is_err() && doc_entry("x").is_err());
        assert_eq!(
            doc_error("exists".into()).kind(),
            std::io::ErrorKind::AlreadyExists
        );
        assert_eq!(
            doc_error("no access".into()).kind(),
            std::io::ErrorKind::PermissionDenied
        );
    }

    /// A part file gone before its rename (the drive pulled, the file deleted): the rename
    /// fails, never reported done under the name asked for (the row would show Complete with
    /// its bytes left in the part file); a folder that couldn't be made fails too.
    #[test]
    fn a_rename_or_folder_of_nothing_fails() {
        let to = std::path::Path::new("/storage/2A05-1508/Cinema/film.mkv");
        assert_eq!(
            renamed_to(to, None).unwrap_err().kind(),
            std::io::ErrorKind::NotFound
        );
        assert_eq!(
            renamed_to(to, Some("film (1).mkv".into())).unwrap(),
            to.with_file_name("film (1).mkv")
        );
        assert_eq!(made(None).unwrap_err().kind(), std::io::ErrorKind::NotFound);
        assert!(made(Some(String::new())).is_ok());
        assert_eq!(
            doc_error("gone".into()).kind(),
            std::io::ErrorKind::NotFound
        );
        assert_eq!(
            doc_error("not a folder".into()).kind(),
            std::io::ErrorKind::NotADirectory
        );
    }
}
