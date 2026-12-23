//! The phone's own web browser (Android): what its native screens (`BrowserActivity.kt` and
//! the files beside it) ask of the app, and what the app asks of them.
//!
//! The browser is Android's WebView in an activity of its own, drawn with Android's views in
//! MDM's colours (see android/README.md, "The browser"): pages, tabs, the address bar and its
//! shield are Kotlin's. The app's side is here:
//! - every word the browser shows, in the interface's language ([`texts_json`]);
//! - a download the browser caught (its name, type, size, cookies, user agent and page), handed
//!   to MDM's engine as the desktop's browser extension hands one ([`download`]); a video page,
//!   to the Download video window, where its quality is chosen ([`video`]);
//! - the links a page's Click'n'Load button sends ([`click_n_load`]), while Settings → Link
//!   grabber takes them: to Link grabber, once its site is allowed, as on the desktop (cnl.rs);
//! - what the Google Play edition doesn't offer (YouTube, edition.rs): asked before the
//!   browser offers a download or a video ([`refused`]), and again where the download is added;
//! - the search engines to choose from ([`ENGINES`]), and the browser's settings, kept by the
//!   Android side (its preferences, read on every request without a call into the app) and
//!   read and changed here for Settings → Browser ([`setting`], [`set_setting`], [`act`]).

use serde::Deserialize;

/// A search engine the address bar can search with: its id (kept in the settings), its name
/// and the address a search goes to, `{q}` the words (escaped by the browser), and its home.
pub struct Engine {
    pub id: &'static str,
    pub name: &'static str,
    pub search: &'static str,
    pub home: &'static str,
}

/// The search engines to choose from. The first is the default, and a new tab's page until
/// another is chosen: Google (the one most people know); then the privacy-friendly ones. Someone
/// who chose one keeps it (the browser keeps the choice, `search`); someone who never chose
/// follows the default.
pub const ENGINES: &[Engine] = &[
    Engine {
        id: "google",
        name: "Google",
        search: "https://www.google.com/search?q={q}",
        home: "https://www.google.com/",
    },
    Engine {
        id: "duckduckgo",
        name: "DuckDuckGo",
        search: "https://duckduckgo.com/?q={q}",
        home: "https://duckduckgo.com/",
    },
    Engine {
        id: "startpage",
        name: "Startpage",
        search: "https://www.startpage.com/do/search?q={q}",
        home: "https://www.startpage.com/",
    },
    Engine {
        id: "brave",
        name: "Brave Search",
        search: "https://search.brave.com/search?q={q}",
        home: "https://search.brave.com/",
    },
    Engine {
        id: "mojeek",
        name: "Mojeek",
        search: "https://www.mojeek.com/search?q={q}",
        home: "https://www.mojeek.com/",
    },
    Engine {
        id: "qwant",
        name: "Qwant",
        search: "https://www.qwant.com/?q={q}",
        home: "https://www.qwant.com/",
    },
    Engine {
        id: "ecosia",
        name: "Ecosia",
        search: "https://www.ecosia.org/search?q={q}",
        home: "https://www.ecosia.org/",
    },
    Engine {
        id: "bing",
        name: "Bing",
        search: "https://www.bing.com/search?q={q}",
        home: "https://www.bing.com/",
    },
];

/// The engines as the browser reads them: `[{"id","name","search","home"}, …]`.
pub fn engines_json() -> String {
    let list: Vec<serde_json::Value> = ENGINES
        .iter()
        .map(|e| {
            serde_json::json!({ "id": e.id, "name": e.name, "search": e.search, "home": e.home })
        })
        .collect();
    serde_json::Value::Array(list).to_string()
}

/// A setting of the browser's, as Settings → Browser shows it. The values are the Android side's
/// own (`BrowserPrefs.kt`): `"1"` / `"0"` for a switch, an engine's id, an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    /// Ad and tracker blocking (the shields), on by default. Each site's shield is the page's
    /// own (its address bar), remembered for the site.
    AdBlock,
    /// The search engine's id ([`ENGINES`]), Google by default.
    Search,
    /// The page a new tab opens: an address, or empty for the search engine's own home.
    Home,
    /// When the block lists were last brought up to date (seconds since 1970), read only; empty
    /// until they first are.
    ListsUpdated,
    /// How many rules the block lists hold, read only.
    ListRules,
    /// Where the lists are, read only: `ready` (loaded), `updating`, `failed` (none ever loaded,
    /// and the last try failed; tried again by itself) or `none` (not downloaded yet). Until
    /// `ready`, nothing is blocked, and Settings → Browser says so ("Ad blocking starts once its
    /// lists have downloaded.") with Update now ([`Action::UpdateLists`]).
    ListsStatus,
}

impl Setting {
    fn key(self) -> &'static str {
        match self {
            Setting::AdBlock => "adblock",
            Setting::Search => "search",
            Setting::Home => "home",
            Setting::ListsUpdated => "listsUpdated",
            Setting::ListRules => "listRules",
            Setting::ListsStatus => "listsStatus",
        }
    }
}

/// A setting's value (None: the app runs without the Android side, or it isn't set).
pub fn setting(which: Setting) -> Option<String> {
    crate::android::browser_call("get", Some(which.key()), None)
        .ok()
        .flatten()
}

/// Changes a setting; the browser uses the new value at once (its next request, its next tab).
pub fn set_setting(which: Setting, value: &str) -> Result<(), String> {
    if matches!(
        which,
        Setting::ListsUpdated | Setting::ListRules | Setting::ListsStatus
    ) {
        return Err("read only".into());
    }
    crate::android::browser_call("set", Some(which.key()), Some(value)).map(|_| ())
}

/// What Settings → Browser does besides its settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// The block lists downloaded again now (in the background), and the blocker rebuilt.
    UpdateLists,
    /// Cookies, site data (storage, cache), the history and the tabs' pages forgotten.
    ClearData,
    /// The history only.
    ClearHistory,
}

pub fn act(what: Action) -> Result<(), String> {
    let op = match what {
        Action::UpdateLists => "updateLists",
        Action::ClearData => "clearData",
        Action::ClearHistory => "clearHistory",
    };
    crate::android::browser_call(op, None, None).map(|_| ())
}

/// The browser's bottom bar chose another of MDM's pages (`downloads`, `queues`, `settings`):
/// MDM's screen shows it as it comes to the front, the browser's tabs kept as they are.
pub fn show_tab(name: &str) {
    crate::android::show_tab(name);
}

/// A video page went from the browser to Download video: when that closes, the browser comes
/// back (Back from it returns to the page, not to MDM's last page).
pub static FROM_BROWSER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// What the browser says when it is in front again ([`take_notice`]): Download video, opened
/// from it, added the video ("Downloading Talk.mp4"); the app goes back to the page then.
pub static NOTICE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The browser's notice ([`NOTICE`]), once.
pub fn take_notice() -> Option<String> {
    NOTICE.lock().ok()?.take()
}

/// How the browser comes in front of the app's screen (phone.rs, built on every system for the
/// bottom bar's sake).
pub(crate) use crate::app::phone::BrowserEntry as Entry;

/// The browser on screen, at `url` in a new tab (None: as it was left, or its home page),
/// coming in as `entry` says.
pub(crate) fn open(url: Option<&str>, entry: Entry) {
    if let Err(e) = crate::android::browser_call("open", url, Some(entry.name())) {
        tracing::warn!("the browser didn't open: {e}");
    }
}

/// Why this edition doesn't download from or offer `address` (edition.rs), in the interface's
/// language; None when it does. The browser asks before it offers a download or a video.
pub fn refused(address: &str) -> Option<String> {
    crate::edition::refused(address)
}

/// MDM's Look as the app last said it ([`note_look`]): 0 as the phone is, 1 light, 2 dark.
static LOOK: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// MDM's Look now (Settings → Look: as the phone is, light or dark), for the browser, whose
/// screen is Android's own and reads it from [`texts_json`] (#2478). The app says it each frame.
pub fn note_look(look: crate::phonebrowser::Look) {
    LOOK.store(look as u8, std::sync::atomic::Ordering::Relaxed);
}

/// MDM's Look ([`note_look`]): what Settings → Look chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Phone = 0,
    Light = 1,
    Dark = 2,
}

/// The browser's word for [`note_look`]'s Look: `system`, `light` or `dark`.
fn look() -> &'static str {
    match LOOK.load(std::sync::atomic::Ordering::Relaxed) {
        1 => "light",
        2 => "dark",
        _ => "system",
    }
}

/// A download the browser caught (WebView's `DownloadListener`), as `BrowserDownloads.kt` sends
/// it.
#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Caught {
    pub url: String,
    /// The file name, from its Content-Disposition, its address and its type.
    pub name: Option<String>,
    pub mime: Option<String>,
    /// Its size, when the server said (Content-Length); none or a negative one otherwise.
    pub size: Option<i64>,
    /// The page it was started from (its tab's address): the Referer, and the page kept with
    /// the download (Refresh download address).
    pub page: Option<String>,
    /// The cookies WebView sends to the download's address (`a=1; b=2`).
    pub cookies: Option<String>,
    pub user_agent: Option<String>,
    /// From a private tab: not written to the saved list (as a private window's download).
    pub private: bool,
    /// Asked first in MDM's own Add a link sheet (its name, size, Save to, Start / Later), as
    /// a link added in the app is: a download the page started, a link or an image chosen.
    /// Without it, added and started at once (Video found's "Download this file").
    pub ask: bool,
}

impl Caught {
    /// The command the app's command channel takes for it: added and started at once, as the
    /// extension's download is, or shown first in the Add a link sheet ([`Caught::ask`]).
    fn command(self) -> mdm_ipc::Command {
        let blank = |s: Option<String>| s.filter(|v| !v.trim().is_empty());
        let page = blank(self.page);
        mdm_ipc::Command {
            url: Some(self.url),
            name: blank(self.name)
                .map(|n| plain_name(&n))
                .filter(|n| !n.is_empty()),
            mime: blank(self.mime),
            size: self
                .size
                .and_then(|s| u64::try_from(s).ok())
                .filter(|s| *s > 0),
            referer: page.clone(),
            page_url: page,
            cookies: blank(self.cookies),
            user_agent: blank(self.user_agent),
            private: self.private,
            silent: !self.ask,
            ..Default::default()
        }
    }
}

/// A file name a page gave, as a name only: no folder in it, nothing a file system refuses.
fn plain_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = last
        .chars()
        .map(|c| match c {
            ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').to_owned();
    if cleaned.is_empty() || cleaned == ".." {
        String::new()
    } else {
        cleaned
    }
}

/// A download the browser caught ([`Caught`] as JSON), to MDM: it starts at once and shows in
/// Downloads under its own name. Err: why not (this edition doesn't download from there, or the
/// browser sent something unreadable), in the interface's language when it is for the person.
pub fn download(json: &str) -> Result<(), String> {
    let caught: Caught = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if !(caught.url.starts_with("http://")
        || caught.url.starts_with("https://")
        || caught.url.starts_with("ftp://"))
    {
        // i18n: the phone's browser: a page's download MDM can't take (made by the page itself, a blob: or data: address)
        return Err(crate::i18n::t("This download is made by the page itself, and can't be handed to Mister Download Manager.").to_owned());
    }
    if let Some(why) = refused(&caught.url).or_else(|| caught.page.as_deref().and_then(refused)) {
        return Err(why);
    }
    // Asked in MDM's sheet: once it is answered (Start, Later, Cancel, a duplicate's question),
    // the app goes back to the page, as from Download video (phonesystem.rs).
    if caught.ask {
        FROM_BROWSER.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    crate::android::hand_command(caught.command());
    Ok(())
}

/// A video page the browser found a video on, as `BrowserMedia.kt` sends it.
#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Video {
    /// The page's address (what yt-dlp looks up when the page played no stream).
    pub page: String,
    /// The stream the page played (an HLS or DASH playlist, its first): what yt-dlp looks up,
    /// as when that address is typed in Add a link (#2479); the page is its referrer.
    pub stream: Option<String>,
    pub title: Option<String>,
    pub cookies: Option<String>,
    pub user_agent: Option<String>,
    pub private: bool,
}

/// A video the browser found ([`Video`] as JSON), to the Download video window (its qualities,
/// its sound, where it goes). Err: why not, as [`download`]'s.
pub fn video(json: &str) -> Result<(), String> {
    let v: Video = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let cmd = video_command(v)?;
    FROM_BROWSER.store(true, std::sync::atomic::Ordering::Relaxed);
    crate::android::hand_command(cmd);
    Ok(())
}

/// [`video`]'s command: the stream the page played when it played one (yt-dlp reads no
/// player's code, so the page alone has "no video" on it, #2479), else the page; the page is
/// the referrer either way.
fn video_command(v: Video) -> Result<mdm_ipc::Command, String> {
    let web = |s: &str| s.starts_with("http://") || s.starts_with("https://");
    if !web(&v.page) {
        return Err("not a web page".into());
    }
    if let Some(why) = refused(&v.page) {
        return Err(why);
    }
    let blank = |s: Option<String>| s.filter(|v| !v.trim().is_empty());
    let stream = v.stream.filter(|s| web(s)).filter(|s| refused(s).is_none());
    Ok(mdm_ipc::Command {
        video_page: Some(stream.unwrap_or_else(|| v.page.clone())),
        video_title: blank(v.title),
        page_url: Some(v.page.clone()),
        referer: Some(v.page),
        cookies: blank(v.cookies),
        user_agent: blank(v.user_agent),
        private: v.private,
        ..Default::default()
    })
}

/// Click'n'Load's side of the browser: the switch and the sites answered as the app last said
/// them ([`note_click_n_load`]), and the posts waiting for the app's screen.
#[derive(Default)]
struct ClickNLoad {
    on: bool,
    sites: Vec<(String, bool)>,
    intake: mdm_cnl::Intake,
    waiting: Vec<mdm_cnl::Found>,
    raised: crate::cnl::Raised,
}

/// What the browser does after a page's post: the page's answer, whether MDM comes in front for
/// it, and what the browser says itself (`offer`: with Show, which brings MDM in front).
#[derive(Debug, Default, PartialEq, serde::Serialize)]
struct Handed {
    reply: String,
    show: bool,
    say: Option<String>,
    offer: bool,
}

impl ClickNLoad {
    fn post(
        &mut self,
        path: &str,
        body: &str,
        origin: &str,
        private: bool,
        at: std::time::Instant,
    ) -> Handed {
        use mdm_cnl::Refused;
        let answer = |reply: &str, say: Option<&str>| Handed {
            reply: reply.to_owned(),
            say: say.map(str::to_owned),
            ..Default::default()
        };
        if !self.on {
            return answer("failed: off", None);
        }
        let taken = self
            .intake
            .take(path, body.as_bytes(), mdm_cnl::site_of(origin));
        let mut found = match taken {
            Ok(found) => found,
            Err(why) => {
                let say = match why {
                    Refused::TooMany => None,
                    Refused::TooLong | Refused::Unread("failed: too many links") => {
                        Some(crate::i18n::fmt(
                            // i18n: the phone's browser: a message: a page's Click'n'Load button (it sends a site's links to MDM) sent too much; {n} is 500
                            crate::i18n::t(
                                "This page sent too many links. MDM takes {n} at a time.",
                            ),
                            &[("n", &crate::i18n::integer(mdm_cnl::MAX_LINKS as u64))],
                        ))
                    }
                    Refused::Unread(_) => Some(
                        // i18n: the phone's browser: a message: a page's Click'n'Load button (it sends a site's links to MDM) sent nothing MDM can use
                        crate::i18n::t("MDM can't read the links this page sent.").to_owned(),
                    ),
                };
                return answer(why.answer(), say.as_deref());
            }
        };
        found.private = private;
        let said = found
            .site
            .as_ref()
            .and_then(|s| self.sites.iter().find(|(k, _)| k == s))
            .map(|(_, allowed)| *allowed);
        if said == Some(false) {
            // As on the desktop: dropped, and the page isn't told.
            tracing::info!("Click'n'Load: a post from a blocked site, dropped");
            return answer("success", None);
        }
        if self.waiting.len() >= crate::cnl::WAITING {
            return answer("failed: not taken", None);
        }
        tracing::info!(
            "Click'n'Load: {} links from a page of the browser",
            found.package.links.len()
        );
        let show = self.raised.may(&found.site, at);
        // i18n: the phone's browser: a message with a Show button: the page's Click'n'Load button sent its links, waiting in MDM's Link grabber
        let wait = crate::i18n::t("This page's links wait in Link grabber.");
        let say = (!show).then(|| wait.to_owned());
        self.waiting.push(found);
        Handed {
            show,
            offer: !show,
            say,
            ..answer("success", None)
        }
    }
}

static CLICK_N_LOAD: std::sync::LazyLock<std::sync::Mutex<ClickNLoad>> =
    std::sync::LazyLock::new(Default::default);

fn click_n_load_now() -> std::sync::MutexGuard<'static, ClickNLoad> {
    CLICK_N_LOAD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Settings → Link grabber's switch and the sites answered (site, allowed), said by the app each
/// frame. Never on in an edition without it, whatever imported settings say.
pub fn note_click_n_load(on: bool, sites: &[(String, bool)]) {
    let mut c = click_n_load_now();
    c.on = on && crate::edition::CLICK_N_LOAD;
    if !c.on {
        c.waiting.clear();
    }
    if c.sites != sites {
        c.sites = sites.to_vec();
    }
}

/// A page's Click'n'Load post (`/flash/<path>`, its form `body`) from `origin`, the one WebView
/// names, never the page: read and limited as the desktop's listener does (mdm_cnl), then kept
/// for the app's screen, which asks about the site and shows Link grabber. What the browser does
/// next, as JSON ([`Handed`]).
pub fn click_n_load(path: &str, body: &str, origin: &str, private: bool) -> String {
    let handed = click_n_load_now().post(path, body, origin, private, std::time::Instant::now());
    if handed.show {
        click_n_load_shown();
    }
    serde_json::to_string(&handed).unwrap_or_default()
}

/// MDM comes in front for a page's links: closing Link grabber goes back to the page.
pub fn click_n_load_shown() {
    FROM_BROWSER.store(true, std::sync::atomic::Ordering::Relaxed);
    crate::android::wake();
}

/// The posts waiting for the app's screen, once.
pub(crate) fn take_click_n_load() -> Vec<mdm_cnl::Found> {
    std::mem::take(&mut click_n_load_now().waiting)
}

/// A block list (EasyList, EasyPrivacy) downloaded with MDM's own engine into `to`, put in place
/// whole once it is there and reads as a filter list (a captive portal's page is not one). The
/// browser's lists thread calls it; Err says why not.
pub fn fetch_list(url: &str, to: &std::path::Path) -> Result<(), String> {
    let url = url::Url::parse(url).map_err(|e| e.to_string())?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let remote = crate::torrents::Remote {
        url,
        parts: crate::app::RequestParts {
            headers: Default::default(),
            opts: Default::default(),
        },
    };
    let bytes = rt
        .block_on(crate::torrents::fetch_small(remote, 32 << 20))?
        .ok_or("the list is too large")?;
    if !bytes.starts_with(b"[Adblock") {
        return Err("not a filter list".into());
    }
    let part = to.with_extension("part");
    std::fs::write(&part, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&part, to).map_err(|e| e.to_string())
}

/// Settings → Browser's side of the phone's browser (`phone::set_browser_settings`): each row's
/// state from the browser's own settings ([`setting`]), and a tap acting on them ([`set_setting`],
/// [`act`]) or opening the browser's own page for what needs a choice or a confirmation.
pub(crate) struct SettingsRows;

impl SettingsRows {
    /// The block lists as a sentence: why nothing is blocked yet, or when they were updated.
    fn lists_line() -> String {
        use crate::i18n::t;
        let status = setting(Setting::ListsStatus).unwrap_or_default();
        let waiting = t("Ad blocking starts once its lists have downloaded.");
        match status.as_str() {
            "ready" => {
                let rules = setting(Setting::ListRules).unwrap_or_else(|| "0".into());
                match setting(Setting::ListsUpdated)
                    .and_then(|s| s.parse::<i64>().ok())
                    .and_then(|s| chrono::DateTime::from_timestamp(s, 0))
                {
                    Some(at) => crate::i18n::fmt(
                        t("Updated {when}, {n} rules"),
                        &[
                            (
                                "when",
                                &crate::app::phone::phone_when(
                                    at.with_timezone(&chrono::Local).naive_local(),
                                ),
                            ),
                            ("n", &crate::i18n::ltr(&rules)),
                        ],
                    ),
                    // Loaded, with no update time (lists put there by hand, an older build): its
                    // own state, not the switch's sentence again (N8).
                    None => crate::i18n::fmt(
                        // i18n: the phone's Settings → Browser: the block lists are loaded; {n} = how many rules
                        t("Loaded, {n} rules"),
                        &[("n", &crate::i18n::ltr(&rules))],
                    ),
                }
            }
            // The lists' own state only (the switch above says what it means for blocking).
            "updating" => t("Updating…").to_owned(),
            "failed" => {
                t("The block lists couldn't be downloaded. They are tried again later.").to_owned()
            }
            _ => {
                let _ = waiting;
                t("Not downloaded yet").to_owned()
            }
        }
    }
}

impl crate::app::phone::BrowserSettings for SettingsRows {
    fn state(
        &self,
        item: crate::app::phone::BrowserSetting,
    ) -> crate::app::phone::BrowserSettingState {
        use crate::app::phone::{BrowserSetting as Row, BrowserSettingState as State};
        use crate::i18n::t;
        match item {
            Row::AdBlock => {
                let on = setting(Setting::AdBlock).as_deref() != Some("0");
                let ready = setting(Setting::ListsStatus).as_deref() == Some("ready");
                State {
                    on: Some(on),
                    // Until the lists load, blocking waits for them: said under the switch.
                    summary: Some(if on && !ready {
                        t("Ad blocking starts once its lists have downloaded.").to_owned()
                    } else {
                        t("With the EasyList and EasyPrivacy lists. Each site's shield turns it off for that site.").to_owned()
                    }),
                }
            }
            Row::UpdateBlockLists => State {
                on: None,
                summary: Some(Self::lists_line()),
            },
            Row::ClearData => State {
                on: None,
                summary: Some(
                    t("Signs you out of sites, and forgets the history and the open tabs' pages.")
                        .to_owned(),
                ),
            },
            Row::HomePage => State {
                on: None,
                summary: Some(match setting(Setting::Home).filter(|h| !h.is_empty()) {
                    Some(home) => crate::i18n::ltr(&home),
                    None => t("The search engine's page").to_owned(),
                }),
            },
            Row::SearchEngine => {
                let id = setting(Setting::Search).unwrap_or_default();
                let name = ENGINES
                    .iter()
                    .find(|e| e.id == id)
                    .unwrap_or(&ENGINES[0])
                    .name;
                State {
                    on: None,
                    summary: Some(name.to_owned()),
                }
            }
        }
    }

    fn act(&self, item: crate::app::phone::BrowserSetting) {
        use crate::app::phone::BrowserSetting as Row;
        let done = match item {
            Row::AdBlock => {
                let on = setting(Setting::AdBlock).as_deref() != Some("0");
                set_setting(Setting::AdBlock, if on { "0" } else { "1" })
            }
            Row::UpdateBlockLists => act(Action::UpdateLists),
            // Asked first, in the browser's own settings page (a confirmation sheet over it).
            Row::ClearData => {
                crate::android::browser_call("settings", Some("clear"), None).map(|_| ())
            }
            // A choice: the browser's settings page, where the engines and the home page are.
            Row::HomePage | Row::SearchEngine => {
                crate::android::browser_call("settings", None, None).map(|_| ())
            }
        };
        if let Err(e) = done {
            tracing::warn!("Settings → Browser: {e}");
        }
    }
}

/// A page's address handed to MDM's Add link (the browser's menu, "Add to MDM").
pub fn add_link(url: &str) {
    crate::android::links_given(url);
}

/// Every word the browser shows, English to the interface's language, as one JSON object the
/// browser reads when it opens (and again when the language changes). The browser falls back to
/// the English for a text missing here, so a text the Kotlin side adds is still shown; each one
/// is added here too, for its translations.
pub fn texts_json() -> String {
    // Each one is translated where it is shown: here, for the browser.
    const TEXTS: &[&str] = &[
        // The app's bottom bar, drawn in the browser too (phone.rs Tab::label).
        "Downloads",
        "Browser",
        "Queues",
        "Settings",
        // i18n: the phone's browser: the snackbar's button after a download started: show it in MDM's Downloads
        "View",
        // i18n: the phone's browser: a button over a private tab: close every private tab (their history and cookies go)
        "Close private tabs",
        // i18n: the phone's browser: the snackbar after the private tabs closed
        "Private tabs closed",
        // i18n: the phone's browser: the shield's count under it, "3 blocked"
        "{n} blocked",
        // i18n: the phone's browser's shield sheet: no count yet, the block lists aren't there
        "Lists not downloaded yet",
        // i18n: the phone's browser: the shield before the block lists are there
        "Ad blocking starts soon",
        // i18n: the phone's browser: the address bar's hint
        "Search or type an address",
        // i18n: the phone's browser: a button, back to the page before
        "Back",
        // i18n: the phone's browser: a button, forward to the next page
        "Forward",
        // i18n: the phone's browser: a button, load the page again
        "Reload",
        // i18n: the phone's browser: a button, stop loading the page
        "Stop",
        // i18n: the phone's browser: a button, the home page
        "Home",
        // i18n: the phone's browser: a button, the tabs (its count is drawn on it)
        "Tabs",
        // i18n: the phone's browser: a button, its menu
        "Menu",
        // i18n: the phone's browser: a command, a new tab
        "New tab",
        // i18n: the phone's browser: a command, a new private tab (no history, its own cookies)
        "New private tab",
        // i18n: the phone's browser: the tab switcher's heading for the usual tabs
        "Tabs",
        // i18n: the phone's browser: the tab switcher's heading for the private tabs
        "Private",
        // i18n: the phone's browser: a button in the tab switcher, close every tab shown
        "Close all",
        // i18n: the phone's browser: a button, close a tab
        "Close tab",
        // i18n: the phone's browser: a button in the tab switcher, show the tabs as a grid
        "Grid",
        // i18n: the phone's browser: a button in the tab switcher, show the tabs as a list
        "List",
        // i18n: the phone's browser: a private tab's empty page
        "Private tab: what you see here isn't kept in the history, and its cookies are forgotten when the last private tab closes.",
        // i18n: the phone's browser: the tab switcher when there are no tabs
        "No tabs",
        // i18n: the phone's browser: a tab with no title yet
        "New tab",
        // i18n: the phone's browser's menu: share the page's address
        "Share",
        // i18n: the phone's browser's menu: find words in the page
        "Find in page",
        // i18n: the phone's browser's menu: a switch, ask sites for their computer version
        "Desktop site",
        // i18n: the phone's browser's menu: open the page in another app (another browser)
        "Open in another app",
        // i18n: the phone's browser's menu: hand the page's address to MDM's Add link
        "Add to MDM",
        // i18n: the phone's browser's menu: copy the page's address
        "Copy address",
        // i18n: the phone's browser's menu: the pages seen
        "History",
        // i18n: the phone's browser's menu: the browser's settings
        "Settings",
        // i18n: the phone's browser's menu: back to MDM's downloads
        "Downloads",
        // i18n: the phone's browser: find in page's hint
        "Find in page",
        // i18n: the phone's browser: find in page: no match; {n} is not used
        "No matches",
        // i18n: the phone's browser: find in page: which match of how many; {i} = this one, {n} = how many
        "{i} of {n}",
        // i18n: the phone's browser: a button, the next match
        "Next",
        // i18n: the phone's browser: a button, the match before
        "Previous",
        // i18n: the phone's browser: a button, close the find bar or a sheet
        "Close",
        // i18n: the phone's browser: the security indicator: the page came over HTTPS
        "Connection is secure",
        // i18n: the phone's browser: the security indicator: the page came over plain HTTP
        "Connection is not secure",
        // i18n: the phone's browser: the security indicator: a certificate error
        "This site's certificate isn't valid. The page wasn't loaded.",
        // i18n: the phone's browser, the lock's sheet: under "Connection is secure"
        "What you send and see here is encrypted on its way to and from this site.",
        // i18n: the phone's browser, the lock's sheet: under "Connection is not secure" (a page over plain HTTP)
        "What you send and see here can be read or changed on its way: don't type a password or a card number on this site.",
        // i18n: the phone's browser, the lock's sheet: why a site's certificate isn't valid
        "The certificate has expired.",
        // i18n: the phone's browser, the lock's sheet: why a site's certificate isn't valid (its start date is still to come)
        "The certificate isn't valid yet.",
        // i18n: the phone's browser, the lock's sheet: why a site's certificate isn't valid (it names another site)
        "The certificate is for another site.",
        // i18n: the phone's browser, the lock's sheet: why a site's certificate isn't valid (an unknown certificate authority)
        "The certificate isn't from an authority this phone trusts.",
        // i18n: the phone's browser, the lock's sheet: why a site's certificate isn't valid
        "The certificate's dates aren't valid.",
        // i18n: the phone's browser, the lock's sheet: why a site's certificate isn't valid (any other reason)
        "The certificate isn't valid.",
        // i18n: the phone's browser, the lock's sheet: the heading over the site's certificate's details
        "Certificate",
        // i18n: the phone's browser, the lock's sheet: who the certificate was issued to (the site)
        "Issued to",
        // i18n: the phone's browser, the lock's sheet: who issued the certificate (its authority)
        "Issued by",
        // i18n: the phone's browser, the lock's sheet: the first day the certificate is valid
        "Valid from",
        // i18n: the phone's browser, the lock's sheet: the last day the certificate is valid
        "Valid until",
        // i18n: the phone's browser, the lock's sheet: the certificate's SHA-256 fingerprint (a technical term, keep "SHA-256")
        "SHA-256 fingerprint",
        // i18n: the phone's browser, the lock's sheet: the connection's protocol and cipher ("TLSv1.3 · TLS_AES_128_GCM_SHA256")
        "Connection",
        // i18n: the phone's browser, the lock's sheet: a value still being asked from the site
        "Checking…",
        // i18n: the phone's browser, the lock's sheet: a value that couldn't be read
        "Unknown",
        // i18n: the phone's browser, the lock's sheet: a row (and the page it opens) with every certificate from the site's to its authority's
        "Certificate chain",
        // i18n: the phone's browser, the lock's sheet: the site didn't answer the check for its certificate chain
        "The chain couldn't be read.",
        // i18n: the phone's browser, the lock's sheet: how many certificates the chain has; {n} a number
        "Certificates: {n}",
        // i18n: the phone's browser, the certificate chain's page: its first line; {host} the site's name
        "As {host} sent it just now, the site's own certificate first.",
        // i18n: the phone's browser, the certificate chain's page: the chain read for this page starts with another certificate than the page's (a site with several certificates)
        "The site answered this check with another certificate than the page's: sites with several certificates do.",
        // i18n: the phone's browser: the shield (ad blocking) for this site, on; {n} = ads and trackers blocked on this page
        "Shield up: {n} blocked on this page",
        // i18n: the phone's browser: the shield for this site, off
        "Shield down for this site",
        // i18n: the phone's browser: the shield's sheet: a switch, block ads and trackers on this site
        "Block ads and trackers on this site",
        // i18n: the phone's browser: the shield's sheet when blocking is off in Settings
        "Ad blocking is off in Settings.",
        // i18n: the phone's browser: the shield's sheet and the settings while no block list has ever loaded (no blocking yet)
        "Ad blocking starts once its lists have downloaded.",
        // i18n: the phone's browser: a button, download the block lists now
        "Update now",
        // i18n: the phone's browser: the shield's sheet: the counts; {ads} = ads and trackers blocked on this page
        "Ads and trackers blocked: {ads}",
        // i18n: the phone's browser: the shield's sheet: requests the page made; {n} = how many
        "Requests on this page: {n}",
        // i18n: the phone's browser: a chip over the page: a video was found
        "Video found",
        // i18n: the phone's browser: Video found's sheet: download the page's video file itself, with MDM (no helper needed)
        "Download this file",
        // i18n: the phone's browser: Video found's sheet: open Download video for the page's qualities and formats (yt-dlp)
        "More qualities and formats",
        // i18n: the phone's browser: the download sheet's title
        "Download file",
        // i18n: the phone's browser: the download sheet: the file's size is not known
        "Size unknown",
        "{n} KB",
        "{n} MB",
        "{n} GB",
        // i18n: the phone's browser: the download sheet: a button, download with MDM
        "Download",
        // i18n: the phone's browser: a button, cancel
        "Cancel",
        // i18n: the phone's browser: a snackbar once a download was handed to MDM; {name} = the file name
        "Downloading {name}",
        // i18n: the phone's browser: a snackbar's button, show MDM's downloads
        "Show",
        // i18n: the phone's browser: a link's long-press sheet: open it in a new tab
        "Open in new tab",
        // i18n: the phone's browser: a link's long-press sheet: open it in a new private tab
        "Open in private tab",
        // i18n: the phone's browser: a link's long-press sheet: copy its address
        "Copy link",
        // i18n: the phone's browser: a link's long-press sheet: share its address
        "Share link",
        // i18n: the phone's browser: a link's long-press sheet: download it with MDM
        "Download link",
        // i18n: the phone's browser: an image's long-press sheet: download it with MDM
        "Download image",
        // i18n: the phone's browser: a snackbar: an address copied
        "Copied",
        // i18n: the phone's browser's settings page's title
        "Browser settings",
        // i18n: the phone's browser's settings: a switch, block ads and trackers (all sites)
        "Block ads and trackers",
        // i18n: the phone's browser's settings: under "Block ads and trackers"; EasyList and EasyPrivacy are names
        "With the EasyList and EasyPrivacy lists. Each site's shield turns it off for that site.",
        // i18n: the phone's browser's settings: a button, download the block lists again
        "Update block lists",
        // i18n: the phone's browser's settings: when the lists were updated; {when} = a date and time
        "Updated {when}, {n} rules",
        // i18n: the phone's browser's settings: the lists were never downloaded
        "Not downloaded yet",
        // i18n: the phone's browser's settings: the lists are downloading
        "Updating…",
        // i18n: the phone's browser's settings: the lists couldn't be downloaded
        "The block lists couldn't be downloaded. They are tried again later.",
        // i18n: the phone's browser's settings: the search engine
        "Search engine",
        // i18n: the phone's browser's settings: the page new tabs open
        "Home page",
        // i18n: the phone's browser's settings: home page: the search engine's own page
        "The search engine's page",
        // i18n: the phone's browser's settings: home page: an address the person types
        "An address",
        // i18n: the phone's browser's settings: a button, forget cookies, site data and the history
        "Clear cookies and site data",
        // i18n: the phone's browser's settings: under "Clear cookies and site data"
        "Signs you out of sites, and forgets the history and the open tabs' pages.",
        // i18n: the phone's browser's settings: a button, forget the history only
        "Clear history",
        // i18n: the phone's browser's settings: a snackbar once cleared
        "Cleared",
        // i18n: the phone's browser's settings: a section, the block lists' licences
        "The block lists are EasyList and EasyPrivacy (easylist.to), downloaded by the app; the blocker is Brave's adblock-rust (MPL-2.0).",
        // i18n: the phone's browser: the history page when empty
        "No pages yet",
        // i18n: the phone's browser: a page couldn't be loaded; {error} = why, as WebView says
        "This page couldn't be loaded: {error}",
        // i18n: the phone's browser: a button, try loading the page again
        "Try again",
        // i18n: the phone's browser: OK
        "OK",
    ];
    // English (the key the browser looks a text up by) to its translation; `t` gives the
    // English itself when the language has none.
    let mut map = serde_json::Map::new();
    for en in TEXTS {
        map.insert(
            (*en).to_owned(),
            serde_json::Value::String(crate::i18n::t(en).to_owned()),
        );
    }
    // MDM's Look, which the browser's own bars follow (#2478): `dark`, `light`, or `system` (as
    // the phone is).
    map.insert(
        "__look".to_owned(),
        serde_json::Value::String(look().to_owned()),
    );
    // Whether pages' Click'n'Load is taken (Settings → Link grabber).
    map.insert(
        "__cnl".to_owned(),
        serde_json::Value::Bool(click_n_load_now().on),
    );
    // The interface's direction (the app's language, which may differ from the phone's).
    map.insert(
        "__rtl".to_owned(),
        serde_json::Value::Bool(crate::i18n::rtl()),
    );
    // The interface's language: the dates the browser writes itself (a certificate's).
    map.insert(
        "__lang".to_owned(),
        serde_json::Value::String(crate::i18n::code().to_owned()),
    );
    serde_json::Value::Object(map).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_texts_are_keyed_by_their_english() {
        // In English (no language set in a test), every text is its own key.
        let json: serde_json::Value = serde_json::from_str(&texts_json()).unwrap();
        let map = json.as_object().unwrap();
        for (k, v) in map.iter().filter(|(k, _)| !k.starts_with("__")) {
            assert_eq!(Some(k.as_str()), v.as_str());
        }
        assert!(map.contains_key("Search or type an address"));
    }

    /// Every text the browser's Kotlin side asks for by its English (`tr("…")`) is in the
    /// browser's words, so it is translated: a text missing here shows in English.
    #[test]
    fn every_text_the_browser_shows_is_listed() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../android/app/src/main/java/com/misterdownloadmanager/android");
        let json: serde_json::Value = serde_json::from_str(&texts_json()).unwrap();
        let listed = json.as_object().unwrap();
        let mut missing = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("kt") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            for (at, _) in source.match_indices("tr(\"") {
                // `tr(` itself, not the end of another name (`attr(`).
                if source[..at]
                    .chars()
                    .last()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
                {
                    continue;
                }
                let rest = &source[at + 4..];
                let Some(end) = rest.find('"') else { continue };
                let text = &rest[..end];
                if !listed.contains_key(text) {
                    missing.push(format!(
                        "{}: {text}",
                        path.file_name().unwrap().to_string_lossy()
                    ));
                }
            }
        }
        assert!(missing.is_empty(), "not in texts_json: {missing:#?}");
    }

    #[test]
    fn a_caught_download_keeps_its_name_cookies_and_page() {
        let caught: Caught = serde_json::from_str(
            r#"{"url":"https://example.com/get?id=1","name":"../../report 2026.pdf","mime":"application/pdf",
                "size":12345,"page":"https://example.com/files","cookies":"sid=1; a=2",
                "user_agent":"Mozilla/5.0 (Linux; Android 14)","private":true}"#,
        )
        .unwrap();
        let cmd = caught.command();
        assert_eq!(cmd.url.as_deref(), Some("https://example.com/get?id=1"));
        assert_eq!(cmd.name.as_deref(), Some("report 2026.pdf"));
        assert_eq!(cmd.size, Some(12345));
        assert_eq!(cmd.referer.as_deref(), Some("https://example.com/files"));
        assert_eq!(cmd.page_url.as_deref(), Some("https://example.com/files"));
        assert_eq!(cmd.cookies.as_deref(), Some("sid=1; a=2"));
        assert!(cmd.private && cmd.silent);
    }

    #[test]
    fn unknown_sizes_and_blank_fields_are_left_out() {
        let caught: Caught = serde_json::from_str(
            r#"{"url":"https://example.com/a","size":-1,"name":" ","cookies":""}"#,
        )
        .unwrap();
        let cmd = caught.command();
        assert_eq!(cmd.size, None);
        assert_eq!(cmd.name, None);
        assert_eq!(cmd.cookies, None);
    }

    #[test]
    fn plain_names_only() {
        assert_eq!(plain_name("a/b\\c.zip"), "c.zip");
        assert_eq!(plain_name(".."), "");
        assert_eq!(plain_name("x:y?.txt"), "x_y_.txt");
        assert_eq!(plain_name("..."), "");
    }

    /// #2479: Video found on a page that plays an HLS stream looks the stream up (yt-dlp finds
    /// no video in the page, whose player's code fetches it), with the page as its referrer; a
    /// page with no stream is looked up itself; a stream that isn't a web address is ignored.
    #[test]
    fn video_found_looks_the_pages_stream_up() {
        let page = "https://site.example/watch/1";
        let stream = "https://cdn.example/v/master.m3u8";
        let cmd = video_command(Video {
            page: page.into(),
            stream: Some(stream.into()),
            title: Some("Clip".into()),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(cmd.video_page.as_deref(), Some(stream));
        assert_eq!(cmd.referer.as_deref(), Some(page));
        assert_eq!(cmd.page_url.as_deref(), Some(page));
        assert_eq!(cmd.video_title.as_deref(), Some("Clip"));
        let json = format!(r#"{{"page":"{page}","stream":null,"title":"Clip"}}"#);
        let plain = video_command(serde_json::from_str(&json).unwrap()).unwrap();
        assert_eq!(plain.video_page.as_deref(), Some(page));
        let blob = video_command(Video {
            page: page.into(),
            stream: Some("blob:https://site.example/1".into()),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(blob.video_page.as_deref(), Some(page));
        assert!(
            video_command(Video {
                page: "file:///sdcard/a.html".into(),
                ..Default::default()
            })
            .is_err()
        );
    }

    /// A page's Click'n'Load, from the browser's hand-over to what the app's screen takes.
    #[test]
    fn a_pages_click_n_load_waits_for_the_app() {
        let t = std::time::Instant::now();
        let plain = "urls=https%3A%2F%2Ff.example%2F1.rar&source=https%3A%2F%2Fallowed.example%2F";
        let site = "https://links.example";
        let mut c = ClickNLoad::default();
        // Off (the default): nothing is taken, nothing comes in front.
        let off = c.post("add", plain, site, false, t);
        assert!(!off.show && off.say.is_none() && off.reply.starts_with("failed"));
        assert!(c.waiting.is_empty());
        c.on = true;
        c.sites = vec![
            ("allowed.example".into(), true),
            ("blocked.example".into(), false),
        ];
        // The encrypted form, made with OpenSSL (key 00112233445566778899aabbccddeeff).
        let sealed = "KJHRTJEIsB49pOZo/MYbUkzPjBWm66Rx6kFaQMHvqlrPpSX5kAKPBs/cEhmcax8lgut24oU3TLAR+oFybLM7kNNht5d+7rvNK0TzvQQzMLS34ocY+rZ4EEOlTdM6o5zHQgHTCXGvREgKG1JkZCDqY0lAFmSGcewKBYQyKu8qYvI=";
        let sealed: String = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("crypted", sealed)
            .append_pair(
                "jk",
                "function f(){ return '00112233445566778899aabbccddeeff';}",
            )
            .append_pair("package", "Holiday")
            .finish();
        let first = c.post("addcrypted2", &sealed, site, false, t);
        assert!(first.show && first.say.is_none());
        assert_eq!(first.reply, "success");
        assert_eq!(c.waiting[0].site.as_deref(), Some("links.example"));
        assert_eq!(
            c.waiting[0].package.links,
            vec![
                "https://files.example/holiday.part1.rar",
                "https://files.example/holiday.part2.rar",
                "https://files.example/holiday.part3.rar"
            ]
        );
        // Again within the minute: kept, offered with Show, MDM not brought in front.
        let again = c.post("add", plain, site, true, t);
        assert!(!again.show && again.offer && again.say.is_some());
        // The page's own `source` never stands for its origin.
        assert_eq!(c.waiting[1].site.as_deref(), Some("links.example"));
        assert!(c.waiting[1].private && !c.waiting[0].private);
        // A sandboxed frame: an unknown site.
        assert!(c.post("add", plain, "null", false, t).show);
        assert_eq!(c.waiting[2].site, None);
        // Blocked: dropped without a word.
        let blocked = c.post("add", plain, "https://blocked.example", false, t);
        assert!(!blocked.show && blocked.say.is_none());
        assert_eq!(c.waiting.len(), 3);
        // What can't be read, and what is too long, are said.
        let bad = c.post("add", "urls=x", "https://b.example", false, t);
        assert!(!bad.show && !bad.offer && bad.say.is_some());
        let long = "a".repeat(mdm_cnl::MAX_BODY + 1);
        let long = c.post("add", &long, "https://b.example", false, t);
        assert!(!long.show && long.say.is_some());
        // No more than the inbox holds.
        for i in 0..crate::cnl::WAITING {
            c.post("add", plain, &format!("https://s{i}.example"), false, t);
        }
        assert_eq!(c.waiting.len(), crate::cnl::WAITING);
    }

    #[test]
    fn a_page_made_download_is_refused_with_a_reason() {
        assert!(download(r#"{"url":"blob:https://example.com/1"}"#).is_err());
        assert!(download(r#"{"url":"data:text/plain,hi"}"#).is_err());
    }

    #[test]
    fn settings_rows_without_the_browser_say_blocking_waits_for_its_lists() {
        use crate::app::phone::{BrowserSetting, BrowserSettings};
        // No Android side here: the defaults, as a first start shows them.
        let rows = SettingsRows;
        let ad = rows.state(BrowserSetting::AdBlock);
        assert_eq!(ad.on, Some(true));
        assert_eq!(
            ad.summary.as_deref(),
            Some("Ad blocking starts once its lists have downloaded.")
        );
        assert_eq!(
            rows.state(BrowserSetting::SearchEngine).summary.as_deref(),
            Some("Google")
        );
        assert_eq!(
            rows.state(BrowserSetting::HomePage).summary.as_deref(),
            Some("The search engine's page")
        );
        assert_eq!(rows.state(BrowserSetting::ClearData).on, None);
    }

    #[test]
    fn the_default_engine_comes_first() {
        assert_eq!(ENGINES[0].id, "google");
        let json: serde_json::Value = serde_json::from_str(&engines_json()).unwrap();
        assert_eq!(json.as_array().unwrap().len(), ENGINES.len());
        assert!(ENGINES.iter().all(|e| e.search.contains("{q}")));
    }

    /// #2478: the browser's bars follow MDM's Look, which the app says each frame.
    #[test]
    fn the_browser_is_told_mdms_look() {
        let look_now = || {
            let json: serde_json::Value = serde_json::from_str(&texts_json()).unwrap();
            json["__look"].as_str().unwrap().to_owned()
        };
        note_look(Look::Dark);
        assert_eq!(look_now(), "dark");
        note_look(Look::Light);
        assert_eq!(look_now(), "light");
        note_look(Look::Phone);
        assert_eq!(look_now(), "system");
    }
}
