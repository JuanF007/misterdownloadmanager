//! The phone browser's native calls (`BrowserNative.kt`): what its screens ask of the app
//! (`mdm_app::phonebrowser`: texts, the edition's refusals, downloads and videos handed to the
//! engine) and the ad blocker (`mdm_adblock`), asked from WebView's threads for every request.

use jni::objects::{JObject, JString};

/// A Java string argument as Rust's, "" for null.
fn text(env: &mut jni::Env, s: &JString) -> jni::errors::Result<String> {
    if s.is_null() {
        return Ok(String::new());
    }
    s.try_to_string(env)
}

/// Rust's string to Java's; `None` as null.
fn java<'a>(env: &mut jni::Env<'a>, s: Option<String>) -> jni::errors::Result<JString<'a>> {
    match s {
        Some(s) => env.new_string(s),
        None => Ok(JString::default()),
    }
}

/// `BrowserNative.nativeTexts()`: every word the browser shows, in the interface's language.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_BrowserNative_nativeTexts<'local>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
) -> JString<'local> {
    env.with_env(|env| java(env, Some(mdm_app::phonebrowser::texts_json())))
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `BrowserNative.nativeNotice()`: what the browser says as it comes to the front (Download
/// video, opened from it, added the video), once; null when nothing.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_BrowserNative_nativeNotice<'local>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
) -> JString<'local> {
    env.with_env(|env| java(env, mdm_app::phonebrowser::take_notice()))
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `BrowserNative.nativeEngines()`: the search engines to choose from (JSON).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_BrowserNative_nativeEngines<
    'local,
>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
) -> JString<'local> {
    env.with_env(|env| java(env, Some(mdm_app::phonebrowser::engines_json())))
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `BrowserNative.nativeRefused(url)`: why this edition doesn't offer `url` (null: it does).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_BrowserNative_nativeRefused<
    'local,
>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    url: JString<'local>,
) -> JString<'local> {
    env.with_env(|env| {
        let url = text(env, &url)?;
        java(env, mdm_app::phonebrowser::refused(&url))
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `BrowserNative.nativeDownload(json)`: a caught download to MDM; null when it was added, else
/// why not.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_BrowserNative_nativeDownload<
    'local,
>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    json: JString<'local>,
) -> JString<'local> {
    env.with_env(|env| {
        let json = text(env, &json)?;
        java(env, mdm_app::phonebrowser::download(&json).err())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `BrowserNative.nativeVideo(json)`: a video page to the Download video window; null when it
/// went, else why not.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_BrowserNative_nativeVideo<'local>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    json: JString<'local>,
) -> JString<'local> {
    env.with_env(|env| {
        let json = text(env, &json)?;
        java(env, mdm_app::phonebrowser::video(&json).err())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `BrowserNative.nativeClickNLoad(path, body, origin, private)`: a page's Click'n'Load post, from
/// the origin WebView names; what the browser does next (JSON: `reply`, `show`, `say`, `offer`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_BrowserNative_nativeClickNLoad<
    'local,
>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    path: JString<'local>,
    body: JString<'local>,
    origin: JString<'local>,
    private: jni::sys::jint,
) -> JString<'local> {
    env.with_env(|env| {
        let path = text(env, &path)?;
        let body = text(env, &body)?;
        let origin = text(env, &origin)?;
        let next = mdm_app::phonebrowser::click_n_load(&path, &body, &origin, private != 0);
        java(env, Some(next))
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `BrowserNative.nativeClickNLoadShown()`: Show was tapped: MDM comes in front for the links.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_BrowserNative_nativeClickNLoadShown<
    'local,
>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
) {
    env.with_env(|_| -> jni::errors::Result<()> {
        mdm_app::phonebrowser::click_n_load_shown();
        Ok(())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `BrowserNative.nativeAddLink(url)`: a page's address to MDM's Add link.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_BrowserNative_nativeAddLink<
    'local,
>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    url: JString<'local>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let url = text(env, &url)?;
        mdm_app::phonebrowser::add_link(&url);
        Ok(())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `BrowserNative.nativeShowTab(name)`: the browser's bottom bar asked for another of MDM's
/// pages (`downloads`, `queues`, `settings`): MDM's screen shows it when it comes to the front.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_BrowserNative_nativeShowTab<
    'local,
>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    name: JString<'local>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let name = text(env, &name)?;
        mdm_app::phonebrowser::show_tab(&name);
        Ok(())
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `BrowserNative.nativeFetchList(url, path)`: a block list downloaded with MDM's engine; null
/// when it is in place, else why not.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_BrowserNative_nativeFetchList<
    'local,
>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    url: JString<'local>,
    path: JString<'local>,
) -> JString<'local> {
    env.with_env(|env| {
        let url = text(env, &url)?;
        let path = text(env, &path)?;
        let out = mdm_app::phonebrowser::fetch_list(&url, std::path::Path::new(&path)).err();
        java(env, out)
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `BrowserNative.nativeAdblockLoad(dir, rebuild)`: the blocker loaded from the lists' folder
/// (its saved engine, or the lists compiled). The rules compiled, 0 when the saved engine was
/// read, -1 when there was nothing to load.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_BrowserNative_nativeAdblockLoad<
    'local,
>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    dir: JString<'local>,
    rebuild: jni::sys::jint,
) -> jni::sys::jint {
    env.with_env(|env| -> jni::errors::Result<jni::sys::jint> {
        let dir = text(env, &dir)?;
        let started = std::time::Instant::now();
        Ok(
            match mdm_adblock::load_dir(std::path::Path::new(&dir), rebuild != 0) {
                Ok(rules) => {
                    log::info!(
                        "the ad blocker: loaded in {} ms ({rules} rules compiled)",
                        started.elapsed().as_millis()
                    );
                    i32::try_from(rules).unwrap_or(i32::MAX)
                }
                Err(e) => {
                    log::info!("the ad blocker: {e}");
                    -1
                }
            },
        )
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `BrowserNative.nativeBlock(url, source, accept, mainFrame)`: 1 when the request is blocked.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_BrowserNative_nativeBlock<'local>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    url: JString<'local>,
    source: JString<'local>,
    accept: JString<'local>,
    main_frame: jni::sys::jint,
) -> jni::sys::jint {
    env.with_env(|env| -> jni::errors::Result<jni::sys::jint> {
        let url = text(env, &url)?;
        let source = text(env, &source)?;
        let accept = text(env, &accept)?;
        let kind = mdm_adblock::request_type(&url, &accept, main_frame != 0);
        Ok(jni::sys::jint::from(mdm_adblock::should_block(
            &url, &source, kind,
        )))
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `BrowserNative.nativeCosmetic(url)`: the page's hiding rules (JSON, `mdm_adblock::cosmetic`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_BrowserNative_nativeCosmetic<
    'local,
>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    url: JString<'local>,
) -> JString<'local> {
    env.with_env(|env| {
        let url = text(env, &url)?;
        java(env, Some(mdm_adblock::cosmetic(&url)))
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `BrowserNative.nativeHidden(classes, ids, exceptions)`: the generic hiding rules for them.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_misterdownloadmanager_android_BrowserNative_nativeHidden<'local>(
    mut env: jni::EnvUnowned<'local>,
    _this: JObject<'local>,
    classes: JString<'local>,
    ids: JString<'local>,
    exceptions: JString<'local>,
) -> JString<'local> {
    env.with_env(|env| {
        let classes = text(env, &classes)?;
        let ids = text(env, &ids)?;
        let exceptions = text(env, &exceptions)?;
        java(env, Some(mdm_adblock::hidden(&classes, &ids, &exceptions)))
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}
