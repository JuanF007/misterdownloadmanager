//! The Help menu (D-020): the user guide and the home page on the website (docs/ made into
//! pages, in the interface language), problem reports on GitHub (pre-filled), update checks
//! against GitHub Releases (on demand, and at every start and once a day while running), About,
//! Keyboard shortcuts and Tell a friend.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui::{pos2, vec2};

use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, r};

/// The repository: problem reports, releases, source, licences.
pub const REPO: &str = "https://github.com/anefzaoui/misterdownloadmanager";
/// The creator's GitHub Sponsors page: Help → Support MDM, About's last line. The website, the
/// extension's popup and the repository's Sponsor button (.github/FUNDING.yml) point there too.
pub const SPONSORS: &str = "https://github.com/sponsors/anefzaoui";
pub(crate) const LATEST: &str =
    "https://api.github.com/repos/anefzaoui/misterdownloadmanager/releases/latest";
/// The repository on GitHub (`owner/name`): its release pages when GitHub's API refuses for its
/// rate limit (#1337).
const REPO_PATH: &str = "anefzaoui/misterdownloadmanager";
/// The running version (`0.6.0-pre.1` between releases, `0.6.0` for one): mdm-version, from
/// Cargo.toml's one line.
pub const VERSION: &str = mdm_version::VERSION;

/// The version About shows: [`VERSION`], or on Android the package's own `versionName` (the same
/// version unless a build was given another, android/RELEASING.md).
#[cfg(target_os = "android")]
pub fn shown_version() -> &'static str {
    crate::android::version()
}

/// The version About shows: [`VERSION`] (Android's is the package's own).
#[cfg(not(target_os = "android"))]
pub fn shown_version() -> &'static str {
    VERSION
}
pub const COMMIT: &str = env!("MDM_COMMIT");
/// While MDM runs, the automatic check comes again this often (it also checks at every start).
pub const CHECK_EVERY: i64 = 24 * 3600;
/// The check at start waits this long (the window, the list and the downloads first).
pub const CHECK_AFTER_START: std::time::Duration = std::time::Duration::from_secs(5);

/// The official website: the home page and the user guide, docs/*.md made into pages by
/// tools/website/build.py. GitHub (REPO) keeps what is GitHub's: issues, releases, the source.
pub const SITE: &str = "https://misterdownloadmanager.com";

/// The website's languages besides English, its folders (`/de/help/`): tools/website/sitei18n.py's
/// LANGS, which a test keeps this list equal to. English is at the root.
const SITE_LANGS: &[&str] = &[
    "es", "pt-br", "pt", "fr", "de", "ru", "ar", "zh-hans", "ja", "ko", "tr", "it", "id", "vi",
    "hi", "fa", "pl", "uk", "nl", "th", "bn",
];

/// The website's folder for the interface language `code` (a catalog's code: `de`, `pt-br`,
/// `es-mx`…): the language itself, else its base language (`es-mx` reads `/es/`, `fr-ca`
/// `/fr/`), else none, English. `zh-hant` stays English: the site has Simplified Chinese only.
fn site_lang(code: &str) -> Option<&'static str> {
    let code = code.to_ascii_lowercase();
    let base = code.split(['-', '_']).next().unwrap_or_default();
    SITE_LANGS
        .iter()
        .find(|l| **l == code)
        .or_else(|| SITE_LANGS.iter().find(|l| **l == base))
        .copied()
}

/// The website's address of a user guide page in the language `lang` (an interface language
/// code): `doc` is the page's file in docs/ with an optional section (`"video.md"`,
/// `"README.md#tutorials"`; the guide's contents are README.md), `""` the home page. The mapping
/// is build.py's: docs/README.md is /help/, docs/<page>.md /help/<page>.html.
pub fn page_url(doc: &str, lang: &str) -> String {
    let (file, anchor) = match doc.split_once('#') {
        Some((file, anchor)) => (file, format!("#{anchor}")),
        None => (doc, String::new()),
    };
    let path = match file {
        "" => "/".to_owned(),
        "README.md" => "/help/".to_owned(),
        page => format!("/help/{}.html", page.strip_suffix(".md").unwrap_or(page)),
    };
    let folder = site_lang(lang).map(|l| format!("/{l}")).unwrap_or_default();
    format!("{SITE}{folder}{path}{anchor}")
}

/// The website's page that thanks everyone who sent a pull request, opened an issue or joined a
/// conversation (About's **Contributors**), in the language `lang` when the site has it. Not a
/// guide page: [`page_url`] would map it under `/help/`.
pub(crate) fn contributors_page(lang: &str) -> String {
    let folder = site_lang(lang).map(|l| format!("/{l}")).unwrap_or_default();
    format!("{SITE}{folder}/contributors.html")
}

/// The website's privacy policy (what MDM sends and keeps), in the language `lang` when the site
/// has it: About's **Privacy policy** and the phone's Settings → Help. Google Play asks for it
/// inside the app, not only on the store's listing.
pub fn privacy_page(lang: &str) -> String {
    let folder = site_lang(lang).map(|l| format!("/{l}")).unwrap_or_default();
    format!("{SITE}{folder}/privacy.html")
}

/// [`privacy_page`] in the browser, in the interface language. Never in an off-screen test run
/// (MDM_OFFSCREEN), whose clicks come from scripts.
pub fn open_privacy() {
    if !crate::offscreen() {
        crate::launch::open(privacy_page(crate::i18n::code()));
    }
}

/// Open a page of the user guide on the website, in the interface language when the site has
/// it (`doc` as page_url takes it: `"video.md"`, `"README.md#tutorials"`, `""` the home page).
/// Never in an off-screen test run (MDM_OFFSCREEN), whose clicks come from scripts, not from a
/// person at the browser.
pub fn open_page(doc: &str) {
    if !crate::offscreen() {
        crate::launch::open(page_url(doc, crate::i18n::code()));
    }
}

/// Help → Support MDM and About's link: the Sponsors page in the browser. Asked for only: MDM
/// never brings it up by itself, and never in an off-screen test run (MDM_OFFSCREEN), whose
/// clicks come from scripts, not from a person at the browser.
pub fn support() {
    if !crate::offscreen() {
        crate::launch::open(SPONSORS);
    }
}

/// A new GitHub issue on the Bug report form (.github/ISSUE_TEMPLATE/bug.yml), filled with
/// what MDM knows: its version, the system and its version, how it was installed, the
/// language. The parameters are the form's field ids (all text fields: GitHub's page drops a
/// dropdown's value from the address).
pub fn report_problem() {
    // On a thread of its own: the fields ask the system (macOS: `sw_vers`), which the window's
    // thread doesn't wait for (#222).
    let _ = std::thread::Builder::new()
        .name("report-problem".into())
        .spawn(|| {
            let enc =
                |s: &str| url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
            let url = report_fields().iter().fold(
                format!("{REPO}/issues/new?template=bug.yml"),
                |url, (k, v)| format!("{url}&{k}={}", enc(v)),
            );
            let _ = open::that_detached(url);
        });
}

/// The Bug report form's fields MDM fills in: (field id, value).
fn report_fields() -> Vec<(&'static str, String)> {
    #[cfg(windows)]
    let os_version = crate::win32::windows_version();
    #[cfg(unix)]
    let os_version = crate::unix::os_version();
    let os = if cfg!(windows) {
        if os_version.contains("Windows 10") {
            "Windows 10"
        } else {
            "Windows 11"
        }
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "macOS (Apple Silicon)"
        } else {
            "macOS (Intel)"
        }
    } else if cfg!(target_os = "linux") {
        "Linux"
    } else {
        "Other"
    };
    // The processor of a Windows or Linux build other than x64's (Windows on ARM, 32-bit, Linux
    // on ARM): a bug may be its build's alone. The Mac's is in "os" already. Windows 7's build
    // (docs/windows-7.md) says so too.
    let processor = match mdm_tools::update::Arch::THIS {
        Some(mdm_tools::update::Arch::Arm64) if !cfg!(target_os = "macos") => ", ARM64",
        Some(mdm_tools::update::Arch::X86) => ", 32-bit",
        _ => "",
    };
    let windows_7 = if mdm_tools::update::WINDOWS_7 {
        ", Windows 7 build"
    } else {
        ""
    };
    let build = format!("{processor}{windows_7}");
    let mut fields = vec![
        ("os", os.to_owned()),
        ("os-version", os_version),
        ("version", format!("{VERSION} ({COMMIT}{build})")),
        ("language", crate::i18n::code().to_owned()),
    ];
    fields.push((
        "install",
        mdm_tools::update::Install::detect().label().to_owned(),
    ));
    fields
}

// ---------------------------------------------------------------------------------------------
// Updates

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    pub notes: String,
    /// The release's page (its files are there too).
    pub page: String,
    /// Its files: (name, download address); Update now takes this copy's from them.
    pub assets: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Latest,
    Newer(Release),
}

pub type Slot = Arc<Mutex<Option<Result<Found, String>>>>;

/// Ask GitHub for the latest release in the background; the answer lands in the slot. Whatever
/// goes wrong, even a panic in the check, lands there as a failed check (#1123): the slot never
/// stays empty, which would leave Check for updates waiting for good.
pub fn check(rt: &tokio::runtime::Handle, ctx: &egui::Context) -> Slot {
    check_against(rt, ctx, VERSION, None)
}

/// [`check`] by Android's own updater (android/selfupdate.rs): against the package's version,
/// from a test's `feed` when it took one.
#[cfg(self_update)]
pub fn check_from(rt: &tokio::runtime::Handle, ctx: &egui::Context, feed: Option<String>) -> Slot {
    check_against(rt, ctx, shown_version(), feed)
}

/// [`check`] against `current` instead of this copy's version: a Windows 7 copy's offer to switch
/// to the regular build (`Updates::switch`) takes the latest release even when it is this
/// version.
fn check_against(
    rt: &tokio::runtime::Handle,
    ctx: &egui::Context,
    current: &'static str,
    feed: Option<String>,
) -> Slot {
    let slot: Slot = Arc::new(Mutex::new(None));
    let (out, ctx) = (slot.clone(), ctx.clone());
    let task = rt.spawn(latest(current, feed));
    rt.spawn(async move {
        let res = settled(task.await);
        *out.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(res);
        ctx.request_repaint();
    });
    slot
}

/// The check's task ended: its answer, or a failed check when it panicked (or was cancelled).
fn settled(joined: Result<Result<Found, String>, tokio::task::JoinError>) -> Result<Found, String> {
    joined.unwrap_or_else(|e| {
        tracing::warn!("the update check stopped: {e}");
        Err(crate::i18n::t("Mister Download Manager hit an internal error").to_owned())
    })
}

/// Where the check reads: GitHub's API (`feed`), else, when it refuses for its rate limit
/// (#1337), github.com's release pages (`web`) and the repository's files at the release's tag
/// (`raw`).
struct Sources {
    feed: String,
    web: String,
    raw: String,
}

async fn latest(current: &str, feed: Option<String>) -> Result<Found, String> {
    // MDM_UPDATE_FEED: another address for the latest release (tests of Update now, as
    // MDM_DATA_DIR is for a separate list); MDM_UPDATE_WEB and MDM_UPDATE_RAW: other addresses
    // for GitHub's pages and files (tests of the way around the API's rate limit: the lab
    // server's fake GitHub, `/gh/web` and `/gh/raw`).
    let var = |name: &str, default: &str| std::env::var(name).unwrap_or_else(|_| default.into());
    let sources = Sources {
        feed: feed.unwrap_or_else(|| var("MDM_UPDATE_FEED", LATEST)),
        web: var("MDM_UPDATE_WEB", mdm_tools::github::WEB),
        raw: var("MDM_UPDATE_RAW", mdm_tools::github::RAW),
    };
    // Options' proxy, DNS and network adapter, as MDM's own downloads have them (#36, #35,
    // #1558: a SOCKS proxy too), within 20 s a step.
    let net = mdm_engine::Options {
        connect_timeout: Duration::from_secs(20),
        read_timeout: Duration::from_secs(20),
        ..crate::settings::own_net()
    };
    let client_for = |url: &str, follow: bool| -> Result<reqwest::Client, String> {
        let url = url::Url::parse(url).map_err(|e| e.to_string())?;
        if follow {
            mdm_engine::http_client(&net, &url)
        } else {
            mdm_engine::hop_client(&net, &url)
        }
        .map_err(|e| e.to_string())
    };
    let client = client_for(&sources.feed, true)?;
    // GitHub's pages are read without following their redirects: where `releases/latest` sends
    // MDM is the answer (mdm_tools::github::latest_tag).
    let pages = |url: &str| client_for(url, false);
    let install = mdm_tools::update::Install::detect();
    fetch(&client, &pages, &sources, current, install).await
}

/// The latest release against the running `current` version: from GitHub's API at
/// `sources.feed` (`client`), else, when it refuses for its rate limit, from its pages with
/// `pages`' clients (one for each server, following no redirect), the files this copy updates
/// from (`install`) as the release has them. When the pages fail too, the check fails as GitHub
/// refusing too many requests from this network.
async fn fetch(
    client: &reqwest::Client,
    pages: &(dyn Fn(&str) -> Result<reqwest::Client, String> + Sync),
    sources: &Sources,
    current: &str,
    install: mdm_tools::update::Install,
) -> Result<Found, String> {
    use mdm_tools::github::Api;
    let body = match mdm_tools::github::api_get(client, &sources.feed).await {
        Ok(Api::Answer(body)) => body,
        Ok(Api::RateLimited(refusal)) => {
            return match from_pages(pages, sources, current, install).await {
                Ok(found) => Ok(found),
                Err(e) => {
                    tracing::warn!("the update check on GitHub's pages failed too: {e}");
                    // Worded as the helpers' downloads word it: "api.github.com refused the
                    // request (403 Forbidden): too many requests from your network for now".
                    Err(crate::errors::tools(&refusal))
                }
            };
        }
        // No release published yet: nothing newer than this.
        Err(mdm_tools::Error::Http(e)) if e.status() == Some(reqwest::StatusCode::NOT_FOUND) => {
            return Ok(Found::Latest);
        }
        Err(mdm_tools::Error::Http(e)) => {
            // A connection MDM makes anyway, to a server that is up: when it fails, the network
            // check works out why (#2545).
            crate::netcheck::note(&sources.feed, &e);
            return Err(e.to_string());
        }
        Err(e) => return Err(e.to_string()),
    };
    parse_release(&String::from_utf8_lossy(&body), current)
}

/// The latest release from GitHub's pages, without its API (#1337): its tag from where
/// `releases/latest` redirects, its date and notes from its section of CHANGELOG.md at that tag
/// (release.yml's source for them; none when it can't be read), and of its files the signed
/// checksum list and the ones this copy updates from (`install`), those the release has (asked
/// without downloading them). Update now checks them as it checks the API's.
async fn from_pages(
    pages: &(dyn Fn(&str) -> Result<reqwest::Client, String> + Sync),
    sources: &Sources,
    current: &str,
    install: mdm_tools::update::Install,
) -> Result<Found, String> {
    use mdm_tools::github;
    let client = pages(&github::latest_page(&sources.web, REPO_PATH))?;
    let tag = github::latest_tag(&client, &sources.web, REPO_PATH)
        .await
        .map_err(|e| e.to_string())?;
    tracing::info!("the latest release is {tag}, from GitHub's pages");
    let version = version_of(&tag)?;
    if !newer(version, current) {
        return Ok(Found::Latest);
    }
    let log = github::file_at(&sources.raw, REPO_PATH, &tag, "CHANGELOG.md");
    let (date, notes) = match changelog(pages, &log).await {
        Ok(text) => changelog_section(&text, version).unwrap_or_default(),
        Err(e) => {
            tracing::warn!("{log}: {e}");
            Default::default()
        }
    };
    let mut names = vec!["SHA256SUMS.txt".to_owned(), "SHA256SUMS.txt.sig".to_owned()];
    names.extend(install.assets(version));
    #[cfg(self_update)]
    names.extend(crate::android::selfupdate::files_of(version));
    let mut assets = Vec::new();
    for name in names {
        let url = github::download_url(&sources.web, REPO_PATH, &tag, &name);
        let there = client.head(&url).send().await.is_ok_and(|r| {
            let s = r.status();
            s.is_success() || s.is_redirection()
        });
        if there {
            assets.push((name, url));
        }
    }
    Ok(Found::Newer(Release {
        version: version.to_owned(),
        date,
        notes,
        page: github::release_page(&sources.web, REPO_PATH, &tag),
        assets,
    }))
}

/// The text at `url` (CHANGELOG.md at a tag).
async fn changelog(
    pages: &(dyn Fn(&str) -> Result<reqwest::Client, String> + Sync),
    url: &str,
) -> Result<String, String> {
    pages(url)?
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| e.to_string())?
        .text()
        .await
        .map_err(|e| e.to_string())
}

/// `version`'s date and notes in CHANGELOG.md: its section (`## [X.Y.Z] - YYYY-MM-DD` up to the
/// next `## `), as release.yml makes a release's notes from it.
fn changelog_section(text: &str, version: &str) -> Option<(String, String)> {
    let head = format!("## [{version}]");
    let mut lines = text.lines();
    let title = lines.by_ref().find(|l| l.starts_with(&head))?;
    let date = title[head.len()..]
        .trim_start_matches([' ', '-', '–'])
        .chars()
        .take(10)
        .collect();
    let notes: Vec<&str> = lines.take_while(|l| !l.starts_with("## ")).collect();
    Some((date, notes.join("\n").trim().to_owned()))
}

/// The version a release's tag names (`v0.5.2` → `0.5.2`), or why there is none.
fn version_of(tag: &str) -> Result<&str, String> {
    // A number MDM can't read ("next", "1.x") would compare as 0 and pass for older: no answer
    // is better than a wrong one.
    mdm_version::tag_version(tag).ok_or_else(|| {
        // i18n: why updates could not be checked: the newest release on the site has no number
        crate::i18n::t("the release has no version").to_owned()
    })
}

/// GitHub's latest-release JSON against the running `current` version.
fn parse_release(json: &str, current: &str) -> Result<Found, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let version = version_of(v["tag_name"].as_str().unwrap_or(""))?;
    if !newer(version, current) {
        return Ok(Found::Latest);
    }
    let s = |k: &str| v[k].as_str().unwrap_or("").to_owned();
    Ok(Found::Newer(Release {
        version: version.to_owned(),
        date: s("published_at").chars().take(10).collect(),
        notes: s("body"),
        page: s("html_url"),
        assets: v["assets"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| {
                        Some((
                            x["name"].as_str()?.to_owned(),
                            x["browser_download_url"].as_str()?.to_owned(),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }))
}

/// `a` is a later version than `b`: SemVer's order (a pre-release before its release,
/// `0.6.0-pre.1` < `0.6.0-pre.2` < `0.6.0`), mdm-version's.
pub fn newer(a: &str, b: &str) -> bool {
    mdm_version::newer(a, b)
}

/// Help → Check for updates... (and the automatic check when it finds one).
pub struct Updates {
    slot: Option<Slot>,
    result: Option<Result<Found, String>>,
    /// Update now: the release file on its way (crate::update).
    job: Option<crate::update::Job>,
    /// What Update now came to, when it didn't close MDM.
    status: Option<UpdateStatus>,
    /// Update now pressed by a test (`/show update-now`, feature `test-update`).
    press: bool,
    /// A Windows 7 copy on Windows 10 or later, offered once to become the regular copy
    /// (update.rs `offers_switch`): the latest release's regular file instead of Windows 7's.
    switch: bool,
}

#[derive(Clone, Debug)]
enum UpdateStatus {
    Failed(String),
    /// A .deb or .rpm, opened in the system's package installer.
    Opened,
}

impl Updates {
    /// Update now, as if pressed (`/show update-now`: Update now's end-to-end tests).
    #[cfg(feature = "test-update")]
    pub fn press_update_now(&mut self) {
        self.press = true;
    }

    pub fn check(rt: &tokio::runtime::Handle, ctx: &egui::Context) -> Self {
        Updates {
            slot: Some(check(rt, ctx)),
            result: None,
            job: None,
            status: None,
            press: false,
            switch: false,
        }
    }

    /// A Windows 7 copy on Windows 10 or later: the offer, once, to switch to the regular copy
    /// of the latest release (update.rs `offers_switch`); "Not now" leaves this copy as it is.
    pub fn switch(rt: &tokio::runtime::Handle, ctx: &egui::Context) -> Self {
        Updates {
            slot: Some(check_against(rt, ctx, "0.0.0", None)),
            result: None,
            job: None,
            status: None,
            press: false,
            switch: true,
        }
    }

    /// The automatic check found `release`.
    pub fn found(release: Release) -> Self {
        Updates {
            slot: None,
            result: Some(Ok(Found::Newer(release))),
            job: None,
            status: None,
            press: false,
            switch: false,
        }
    }

    /// `weekly`: the automatic check (its switch is here, under the answer). `Done(true)`:
    /// the update is going in place, MDM closes for it (and starts again).
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        rt: &tokio::runtime::Handle,
        weekly: &mut bool,
    ) -> Outcome<bool> {
        if let Some(r) = self.slot.as_ref().and_then(|s| s.lock().unwrap().take()) {
            self.result = Some(r);
            self.slot = None;
        }
        let install = mdm_tools::update::Install::detect();
        // The release file arrived (checked) and is in place (on the job's thread): MDM closes
        // once the new copy (or the installer) has started.
        if let Some(res) = self.job.as_ref().and_then(crate::update::Job::result) {
            self.job = None;
            match res {
                Ok(crate::update::Next::Restart) => return Outcome::Done(true),
                Ok(crate::update::Next::Opened) => self.status = Some(UpdateStatus::Opened),
                Err(e) => self.status = Some(UpdateStatus::Failed(e)),
            }
        }
        if self.job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let result = self.result.clone();
        // Compact unless there are release notes to show (then a window of its own size).
        let notes = matches!(result, Some(Ok(Found::Newer(_))));
        // One window that grows when notes arrive (a second id made a new window flash up).
        let (id, h) = ("updates", if notes { 250.0 } else { 96.0 });
        let bottom = h - 32.0;
        window(
            ctx,
            id,
            "Check for updates",
            [440.0, h],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let ink = winui::TEXT();
                let right = o.x + 429.0;
                let mut download = None;
                match &result {
                    None => {
                        winui::text(
                            &p,
                            o.x + 11.0,
                            o.y + 24.0,
                            crate::i18n::t("Checking for updates..."),
                            ink,
                        );
                        spoken_line(
                            ui,
                            r(o, 11.0, 10.0, 418.0, 20.0),
                            "update-line",
                            crate::i18n::t("Checking for updates..."),
                        );
                    }
                    Some(Ok(Found::Latest)) => {
                        let line = crate::i18n::fmt(
                            crate::i18n::t(
                                "You have the latest version of Mister Download Manager ({version}).",
                            ),
                            &[("version", VERSION)],
                        );
                        winui::paragraph(&p, o.x + 11.0, o.y + 24.0, &line, ink, right, 13.0);
                        spoken_line(ui, r(o, 11.0, 10.0, 418.0, 22.0), "update-line", &line);
                    }
                    Some(Err(e)) => {
                        let line = crate::i18n::fmt(
                            crate::i18n::t("Updates could not be checked: {error}"),
                            &[("error", e)],
                        );
                        let (rect, cut) =
                            winui::text_fit(&p, o.x + 11.0, o.y + 24.0, &line, ink, right);
                        if cut {
                            winui::full_on_hover(ui, rect, "update-error", &line);
                        }
                        spoken_line(ui, r(o, 11.0, 10.0, 418.0, 22.0), "update-line", &line);
                    }
                    Some(Ok(Found::Newer(rel))) => {
                        let line = if self.switch {
                            crate::i18n::t(
                                // i18n: Check for updates, offered once by the copy of MDM made for Windows 7 when it runs on Windows 10 or 11: what it is
                                "This copy of Mister Download Manager is made for Windows 7, and this PC runs a newer Windows.",
                            )
                            .to_owned()
                        } else {
                            crate::i18n::fmt(
                                crate::i18n::t(
                                    "Mister Download Manager {version} is available (released {date}).",
                                ),
                                &[("version", &rel.version), ("date", &rel.date)],
                            )
                        };
                        winui::fit(
                            ui,
                            &p,
                            o.x + 11.0,
                            o.y + 24.0,
                            &line,
                            ink,
                            right,
                            "update-line",
                        );
                        spoken_line(ui, r(o, 11.0, 10.0, 418.0, 22.0), "update-line", &line);
                        // A package of another package manager (pacman, …): that one updates it.
                        let have = if self.switch {
                            crate::i18n::fmt(
                                // i18n: Check for updates, under the line saying this copy is made for Windows 7: the offer; {version} = the regular copy's version, like 0.6.0
                                crate::i18n::t(
                                    "Switch to the regular copy ({version})? Your list and settings stay.",
                                ),
                                &[("version", &rel.version)],
                            )
                        } else if install == mdm_tools::update::Install::System {
                            crate::i18n::fmt(
                                // i18n: Check for updates, under the new version's line, when MDM was installed by the Linux system's package manager (pacman, ...), which MDM can't update itself
                                crate::i18n::t(
                                    "You have version {version}, from your system's package manager: update it there.",
                                ),
                                &[("version", VERSION)],
                            )
                        } else {
                            crate::i18n::fmt(
                                crate::i18n::t("You have version {version}."),
                                &[("version", VERSION)],
                            )
                        };
                        winui::fit(
                            ui,
                            &p,
                            o.x + 11.0,
                            o.y + 42.0,
                            &have,
                            winui::MUTED(),
                            right,
                            "update-have",
                        );
                        spoken_line(ui, r(o, 11.0, 32.0, 418.0, 18.0), "update-have", &have);
                        winui::text(
                            &p,
                            o.x + 11.0,
                            o.y + 66.0,
                            crate::i18n::t("What's new:"),
                            ink,
                        );
                        spoken_line(
                            ui,
                            r(o, 11.0, 54.0, 418.0, 18.0),
                            "update-whatsnew",
                            crate::i18n::t("What's new:"),
                        );
                        let notes = egui::Rect::from_min_max(
                            pos2(o.x + 11.0, o.y + 74.0),
                            pos2(right, o.y + 206.0),
                        );
                        // English, as the paragraph is laid out; made where it is on screen.
                        // Read-only text: the read-only field's look (it drew a square box of its own).
                        winui::field_frame(&p, winui::rect(notes), winui::FieldLook::ReadOnly);
                        // Release notes run longer than the box: it scrolls (issue #5).
                        winui::scroll_text(
                            ui,
                            egui::Id::unique("update-notes"),
                            notes,
                            &plain_notes(&rel.notes),
                            ink,
                            13.0,
                            true,
                        );
                        // The notes as a read-only text of its own: a reader walks them line by
                        // line instead of hearing one very long name (#1190).
                        spoken_text(
                            ui,
                            winui::rect(notes),
                            "update-notes",
                            &plain_notes(&rel.notes),
                        );
                        download = Some(rel.clone());
                    }
                }
                // Update now when this copy's file is in the signed release (and it hasn't just
                // failed); else Download opens the release's page.
                let asset = download.as_ref().and_then(|rel| {
                    if self.switch {
                        crate::update::regular_asset_for(install, &rel.version, &rel.assets)
                    } else {
                        crate::update::asset_for(install, &rel.version, &rel.assets)
                    }
                    .filter(|_| !matches!(self.status, Some(UpdateStatus::Failed(_))))
                });
                // The switch's button: what it does, instead of Update now.
                let update_label = if self.switch {
                    // i18n: button: replace MDM's Windows 7 copy with the regular one (the list and settings stay), then restart
                    crate::i18n::mark("Switch now")
                } else {
                    // i18n: button: download and install the new version, then restart
                    crate::i18n::mark("Update now")
                };
                // Another package manager's copy: no Update now nor Download, the notes only.
                let managed = install == mdm_tools::update::Install::System;
                let close_label = if self.job.is_some() {
                    // i18n: button: stop downloading the update
                    crate::i18n::mark("Cancel")
                } else if download.is_some() && !managed && self.switch {
                    // i18n: button: keep MDM's Windows 7 copy (the offer to switch isn't made again)
                    crate::i18n::mark("Not now")
                } else if download.is_some() && !managed {
                    // i18n: button: not now (download the update later)
                    crate::i18n::mark("Later")
                } else {
                    crate::i18n::mark("OK")
                };
                // The first button: Retry after a failed check, Update now or Download for a new
                // version.
                let first = if matches!(result, Some(Err(_))) {
                    Some("Retry")
                } else if download.is_some() && !managed {
                    Some(if asset.is_some() {
                        update_label
                    } else {
                        "Download"
                    })
                } else {
                    None
                };
                // The buttons as wide as their labels in this language (#192), the row ending
                // where it ends in English.
                let row: Vec<(&str, f32)> = first
                    .into_iter()
                    .chain([close_label])
                    .map(|l| (l, 73.0))
                    .collect();
                let placed = winui::buttons_to_right(&p, 429.0, 9.0, &row, 150.0);
                let (first_at, close_at) = (placed[0], placed[placed.len() - 1]);
                // Under the answer: how Update now is going, else the automatic check's switch,
                // up to 8 px before the buttons (as in English with two). In English, as the text
                // pens take it (a right-to-left window placed the status over its buttons when
                // given the mirrored rect).
                let status_right = (first_at.0 - 8.0).min(266.0);
                let status_rc = egui::Rect::from_min_size(
                    o + vec2(11.0, bottom),
                    vec2(status_right - 11.0, 21.0),
                );
                if let Some(job) = &self.job {
                    let installing = job.installing();
                    // Put in place: a bar that moves, no percent.
                    let fraction = job.progress.fraction().filter(|_| !installing);
                    let line = if installing {
                        // i18n: Check for updates, after Update now downloaded it: unpacking and putting the new version in place
                        crate::i18n::t("Installing the update...").to_owned()
                    } else {
                        crate::i18n::fmt(
                            // i18n: Check for updates, while Update now downloads; {percent} like "42%"
                            crate::i18n::t("Downloading the update... {percent}"),
                            &[(
                                "percent",
                                &fraction.map_or(String::new(), |f| {
                                    crate::i18n::percent(f64::from(f), 0)
                                }),
                            )],
                        )
                    };
                    winui::text(&p, status_rc.left(), status_rc.top() + 9.0, &line, ink);
                    winui::progress_bar(
                        &p,
                        winui::rect(egui::Rect::from_min_size(
                            pos2(status_rc.left(), status_rc.top() + 15.0),
                            vec2(status_rc.width(), 4.0),
                        )),
                        fraction,
                        ui.input(|i| i.time),
                    );
                } else if let Some(status) = &self.status {
                    let line = match status {
                        UpdateStatus::Failed(e) => crate::i18n::fmt(
                            crate::i18n::t("The update couldn't be installed: {error}"),
                            &[("error", e)],
                        ),
                        UpdateStatus::Opened => {
                            crate::i18n::t("The update is open in your system's package installer.")
                                .to_owned()
                        }
                    };
                    let (rect, cut) = winui::text_fit(
                        &p,
                        status_rc.left(),
                        status_rc.top() + 14.0,
                        &line,
                        ink,
                        status_rc.right(),
                    );
                    if cut {
                        winui::full_on_hover(ui, rect, "update-status", &line);
                    }
                } else {
                    // Its caption stops before the buttons (a longer translation ends in "...").
                    winui::checkbox_until(
                        ui,
                        o + vec2(11.0, bottom + 4.0),
                        weekly,
                        // i18n: check box in the update window: look for a new version every time MDM starts
                        "Check for updates at every start",
                        true,
                        Some(o.x + status_right),
                    );
                }
                // Enter presses the default button, as in the other dialogs.
                let mut enter = winui::enter_pressed(ui);
                // A check that failed can be tried again.
                let at = r(o, first_at.0, bottom, first_at.1, 21.0);
                if matches!(result, Some(Err(_))) {
                    // i18n: button: check for updates again
                    let retry = winui::button(ui, at, "Retry", ButtonKind::Default, false, None);
                    if retry.clicked() || enter {
                        self.slot = Some(check(rt, ui.ctx()));
                        self.result = None;
                        enter = false;
                    }
                }
                if let Some(rel) = download.as_ref().filter(|_| !managed) {
                    if let Some(asset) = asset {
                        let idle = self.job.is_none();
                        let kind = if idle {
                            ButtonKind::Default
                        } else {
                            ButtonKind::Disabled
                        };
                        let update = winui::button(ui, at, update_label, kind, false, None);
                        if update.clicked()
                            || (enter && idle)
                            || (idle && std::mem::take(&mut self.press))
                        {
                            self.status = None;
                            self.job = Some(crate::update::Job::start(
                                rt,
                                ui.ctx(),
                                install,
                                rel.assets.clone(),
                                asset,
                            ));
                        }
                    } else if winui::button(ui, at, "Download", ButtonKind::Default, false, None)
                        .clicked()
                        || enter
                    {
                        crate::launch::open(&rel.page);
                        return Outcome::Done(false);
                    }
                }
                // Being put in place: nothing can stop that, so no Cancel (nor Esc) meanwhile.
                let installing = self
                    .job
                    .as_ref()
                    .is_some_and(crate::update::Job::installing);
                let kind = if installing {
                    ButtonKind::Disabled
                } else if download.is_some() || matches!(result, Some(Err(_))) {
                    ButtonKind::Normal
                } else {
                    ButtonKind::Default
                };
                let close = winui::button(
                    ui,
                    r(o, close_at.0, bottom, close_at.1, 21.0),
                    close_label,
                    kind,
                    false,
                    None,
                )
                .clicked();
                if installing {
                    Outcome::Open
                } else if close && self.job.is_some() {
                    // Cancel: the download stops, the window stays (Update now again, Later).
                    self.job = None;
                    Outcome::Open
                } else if close || winui::escape_pressed(ui) || (enter && download.is_none()) {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// Release notes (Markdown) as plain lines: headings, bullets, emphasis marks, link addresses
/// and the full list's `<details>` tags dropped (a link keeps its text, the list its title). A
/// paragraph or bullet wrapped over several lines in the Markdown is one line again (the box
/// wraps it to its own width).
fn plain_notes(md: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut joinable = false;
    for raw in md.lines() {
        let l = raw.trim();
        // The fold a release keeps its full list in (tools/release/notes.py, #3246): its tags go,
        // its title stays.
        let l = l.strip_prefix("<details>").unwrap_or(l);
        let l = (l.strip_prefix("<summary>"))
            .and_then(|s| s.strip_suffix("</summary>"))
            .unwrap_or(l);
        if l.is_empty() || l == "</details>" {
            // One empty line however many in a row (the fold's end stands between two).
            if out.last().is_some_and(|x| !x.is_empty()) {
                out.push(String::new());
            }
            joinable = false;
            continue;
        }
        let heading = l.starts_with('#');
        let bullet = l.strip_prefix("- ").or_else(|| l.strip_prefix("* "));
        let text = link_texts(l.trim_start_matches('#').trim_start())
            .replace("**", "")
            .replace('`', "");
        match (bullet, out.last_mut()) {
            (None, Some(last)) if joinable && !heading => {
                last.push(' ');
                last.push_str(&text);
            }
            (Some(b), _) => {
                let b = link_texts(b).replace("**", "").replace('`', "");
                out.push(format!("• {b}"));
            }
            _ => out.push(text),
        }
        joinable = !heading;
    }
    out.join("\n")
}

/// `[text](address)` becomes `text`.
fn link_texts(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let Some(close) = after.find("](") else { break };
        let Some(end) = after[close + 2..].find(')') else {
            break;
        };
        out.push_str(&rest[..open]);
        out.push_str(&after[..close]);
        rest = &after[close + 2 + end + 1..];
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------------------------------------
// About

/// MDM's maintainer and his GitHub profile: About's credit line on Android. A name: never
/// translated.
pub(crate) const AUTHOR: (&str, &str) = ("Ahmed Nefzaoui", "https://github.com/anefzaoui");

/// A template's text and its `{name}` placeholders, in its order: `("Made by ", None)`,
/// `("author", Some(..))`... (a translation may put them the other way round).
pub(crate) fn template_parts<'a>(template: &'a str, names: &[&str]) -> Vec<(&'a str, bool)> {
    let mut out = Vec::new();
    let mut rest = template;
    while !rest.is_empty() {
        let next = names
            .iter()
            .filter_map(|n| {
                let tag = format!("{{{n}}}");
                rest.find(&tag).map(|i| (i, tag.len()))
            })
            .min();
        match next {
            Some((i, len)) => {
                if i > 0 {
                    out.push((&rest[..i], false));
                }
                out.push((&rest[i + 1..i + len - 1], true));
                rest = &rest[i + len..];
            }
            None => {
                out.push((rest, false));
                break;
            }
        }
    }
    out
}

pub struct About;

impl About {
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        // A long translation pushes the links and OK down; the window grows with them.
        let extra = crate::dialogs::grow_extra(ctx, "about");
        window(
            ctx,
            "about",
            "About Mister Download Manager",
            [
                420.0,
                236.0 + extra + crate::app::phone::phone_buttons_extra(ctx, 1),
            ],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let ink = winui::TEXT();
                crate::logo::paint(ui, winui::r(o, 16.0, 16.0, 48.0, 48.0));
                winui::text(
                    &p,
                    o.x + 80.0,
                    o.y + 28.0,
                    crate::i18n::t("Mister Download Manager"),
                    ink,
                );
                spoken_line(
                    ui,
                    r(o, 80.0, 14.0, 324.0, 18.0),
                    "about-name",
                    crate::i18n::t("Mister Download Manager"),
                );
                let version = crate::i18n::fmt(
                    crate::i18n::t("Version {version} ({commit})"),
                    &[("version", shown_version()), ("commit", COMMIT)],
                );
                // Copyable: bug reports ask for it. A read-only text box to a screen reader,
                // which says it ("Version ...": no name of its own, no second node).
                winui::select_fit_named(
                    ui,
                    o.x + 80.0,
                    o.y + 46.0,
                    &version,
                    winui::MUTED(),
                    o.x + 404.0,
                    false,
                    None,
                    "about-version",
                );
                let about = crate::i18n::t(
                    "The download manager you already know, rebuilt to be faster. Free and open source under the GNU GPL, version 3 or later. Videos are found by yt-dlp; torrents run on librqbit.",
                );
                let lines =
                    winui::paragraph(&p, o.x + 80.0, o.y + 72.0, about, ink, o.x + 404.0, 13.0);
                spoken_line(
                    ui,
                    r(o, 80.0, 60.0, 324.0, 13.0 * lines as f32 + 4.0),
                    "about-text",
                    about,
                );
                let mut below = o.y + 72.0 + 13.0 * lines as f32;
                // Who makes it: the maintainer and the contributors, each a link (his GitHub
                // profile; the website's contributors page in this language). On Android (and in
                // the phone's preview on a desktop, MDM_PHONE).
                if cfg!(target_os = "android") || crate::app::phone::active(ui.ctx()) {
                    // i18n: About on Android: who makes MDM; {author} is the maintainer's name and {contributors} the word "contributors", both shown as links (keep both placeholders)
                    let template = crate::i18n::t("{author} and {contributors}");
                    // i18n: About on Android: the link to the website's list of the people who contributed to MDM, in "{author} and {contributors}"
                    let contributors = crate::i18n::mark("contributors");
                    let base = below + 6.0;
                    let mut x = o.x + 80.0;
                    for (part, tag) in template_parts(template, &["author", "contributors"]) {
                        match (tag, part) {
                            (true, "author") => {
                                if winui::link(ui, &p, x, base, AUTHOR.0, "android-author") {
                                    crate::launch::open(AUTHOR.1);
                                }
                                x += winui::text_width(&p, AUTHOR.0);
                            }
                            (true, _) => {
                                if winui::link(ui, &p, x, base, contributors, "android-people")
                                    && !crate::offscreen()
                                {
                                    crate::launch::open(contributors_page(crate::i18n::code()));
                                }
                                x += winui::text_width(&p, crate::i18n::t(contributors));
                            }
                            (false, text) => {
                                winui::text(&p, x, base, text, winui::MUTED());
                                x += winui::text_width(&p, text);
                            }
                        }
                    }
                    below += 6.0 + 13.0;
                }
                // The links in a row, 18 px apart; one that would pass the paragraph's right
                // edge (a long translation) starts the next row.
                let (mut x, mut y) = (o.x + 80.0, below + 14.0);
                let mut place = |label: &str| {
                    let w = winui::text_width(&p, crate::i18n::t(label));
                    if x > o.x + 80.0 && x + w > o.x + 404.0 {
                        (x, y) = (o.x + 80.0, y + 16.0);
                    }
                    let at = (x, y);
                    x += w + 18.0;
                    at
                };
                let (home, source, people, credits, privacy) = (
                    place("Home page"),
                    place("Source code"),
                    place("Contributors"),
                    place("Licenses and credits"),
                    // i18n: About's link: the website's privacy policy (what MDM sends and keeps)
                    place("Privacy policy"),
                );
                if winui::link(ui, &p, home.0, home.1, "Home page", "home") {
                    open_page("");
                }
                if winui::link(ui, &p, source.0, source.1, "Source code", "source") {
                    crate::launch::open(REPO);
                }
                // Who sent the pull requests, opened the issues and joined the conversations: the
                // website builds the list from GitHub at every build, so it is never stale.
                if winui::link(ui, &p, people.0, people.1, "Contributors", "contributors")
                    && !crate::offscreen()
                {
                    crate::launch::open(contributors_page(crate::i18n::code()));
                }
                if winui::link(
                    ui,
                    &p,
                    credits.0,
                    credits.1,
                    "Licenses and credits",
                    "credits",
                ) {
                    crate::launch::open(format!("{REPO}/blob/main/ATTRIBUTION.md"));
                }
                if winui::link(ui, &p, privacy.0, privacy.1, "Privacy policy", "privacy") {
                    open_privacy();
                }
                // Its own row under them: the creator's Sponsors page (Help → Support MDM).
                y += 22.0;
                if winui::link(
                    ui,
                    &p,
                    o.x + 80.0,
                    y,
                    "Support MDM on GitHub Sponsors",
                    "support",
                ) {
                    support();
                }
                // The last row ends above OK (at 204 when it fits as planned).
                crate::dialogs::grow_px(ui.ctx(), "about", y + 12.0 - (o.y + 194.0));
                let ok_at = if crate::app::phone::active(ui.ctx()) {
                    crate::app::phone::button_rects(o, 204.0 + extra, 420.0, 1, true).0[0]
                } else {
                    r(o, 336.0, 204.0 + extra, 73.0, 21.0)
                };
                let ok = winui::button(ui, ok_at, "OK", ButtonKind::Default, false, None).clicked();
                if ok || winui::escape_pressed(ui) || winui::enter_pressed(ui) {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

// ---------------------------------------------------------------------------------------------
// Keyboard shortcuts

/// Every shortcut the main window answers (keep in step with `app.rs` and `list.rs`).
const SHORTCUTS: [(&str, &str); 30] = [
    ("Ctrl+N", "Add a download (Add URL)"),
    (
        "Ctrl+B",
        "Download the links in the clipboard (Add batch download from clipboard)",
    ),
    ("Ctrl+F", "Find a download"),
    ("F3", "Find the next match"),
    ("Enter", "Open the selected download"),
    ("Alt+Enter", "Properties of the selected download"),
    // #1368, as Explorer's (where no menu bar title of the language takes P).
    ("Alt+P", "Show or hide the preview pane"),
    ("Ctrl+M / F2", "Move or rename the selected download"),
    ("Delete", "Delete the selected downloads (asks first)"),
    (
        "Shift+Delete",
        "Delete the selected downloads and their files (asks first)",
    ),
    ("Ctrl+A", "Select all downloads"),
    ("Ctrl+click", "Select or unselect one more download"),
    ("Shift+click", "Select every download up to this one"),
    ("Drag on blank space", "Select the downloads in the box"),
    ("Up / Down", "Select the previous / next download"),
    (
        "Shift+Up / Shift+Down",
        "Make the selection longer or shorter",
    ),
    ("Ctrl+Up / Ctrl+Down", "Move without changing the selection"),
    (
        "Ctrl+Space",
        "Select or unselect the download with the dotted outline",
    ),
    ("Page Up / Page Down", "Move a page up / down"),
    ("Home / End", "Select the first / last download"),
    (
        "Type a name",
        "Jump to the download whose name starts with it",
    ),
    ("Shift+F10", "Open the selected download's menu"),
    // #1190: the toolbar is one Tab stop, its buttons along the arrows.
    (
        "Tab / Shift+Tab",
        "Move between the toolbar, the categories and the download list",
    ),
    ("Left / Right", "In the toolbar: the previous / next button"),
    ("Enter / Space", "In the toolbar: press the button"),
    ("Down / Alt+Down", "In the toolbar: open a button's menu"),
    (
        "Shift+F10 / Menu",
        "In the categories: the selected category's menu",
    ),
    ("Esc", "Close a menu or dialog"),
    // View → Interface size (#262), in every window.
    (
        "Ctrl++ / Ctrl+-",
        "Make everything larger / smaller (View → Interface size)",
    ),
    ("Ctrl+0", "Everything at its normal size (100%)"),
];

/// The list's keys, as written in it (`chrome::key_label`'s test).
#[cfg(test)]
pub fn shortcut_keys() -> impl Iterator<Item = &'static str> {
    SHORTCUTS.iter().map(|s| s.0)
}

/// A block of a help window for a screen reader: painted text is invisible to one on its own,
/// and a reader reads what has the focus, so each block becomes a focusable label of its own —
/// as the static text of a native dialog is (#1190).
fn spoken_line(
    ui: &egui::Ui,
    rect: egui::Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    text: &str,
) -> egui::Response {
    let resp = ui.interact(
        rect,
        egui::Id::unique(id),
        egui::Sense::focusable_noninteractive(),
    );
    winui::expose(&resp, egui::Role::Label, text, true, None);
    // The first block of a window takes the focus when nothing else has it, so a reader hears
    // what the window says as soon as it opens (later blocks leave the focus alone).
    if resp.ctx.memory(|m| m.focused()).is_none() {
        resp.request_focus();
    }
    resp
}

/// A long text shown in a scrolling box, for a screen reader: a read-only text it can walk line
/// by line, rather than one very long name read out in a single breath.
fn spoken_text(
    ui: &egui::Ui,
    rect: egui::Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    text: &str,
) -> egui::Response {
    let resp = ui.interact(
        rect,
        egui::Id::unique(id),
        egui::Sense::focusable_noninteractive(),
    );
    winui::expose(&resp, egui::Role::MultilineTextInput, "", true, None);
    resp.ctx.accesskit_node_builder(resp.id, |n| {
        n.set_value(text);
        n.set_read_only();
    });
    resp
}

pub struct Shortcuts;

impl Shortcuts {
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        let rows = SHORTCUTS.len() as f32;
        window(
            ctx,
            "shortcuts",
            "Keyboard shortcuts",
            [520.0, 52.0 + 18.0 * rows + 20.0],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let ink = winui::TEXT();
                for (i, (keys, what)) in SHORTCUTS.iter().enumerate() {
                    let y = o.y + 24.0 + 18.0 * i as f32;
                    // As this system writes it: ⌘N on macOS, the translated key names elsewhere.
                    let keys = crate::chrome::key_label(keys);
                    winui::fit(
                        ui,
                        &p,
                        o.x + 16.0,
                        y,
                        &keys,
                        ink,
                        o.x + 174.0,
                        ("keys", y as i32),
                    );
                    let what = crate::i18n::t(what);
                    winui::fit(
                        ui,
                        &p,
                        o.x + 184.0,
                        y,
                        what,
                        ink,
                        o.x + 504.0,
                        ("what", y as i32),
                    );
                    // The line for a screen reader: drawn text is invisible to one on its own and
                    // a reader reads what has the focus, so each line is a focusable label of its
                    // own, and Tab walks them (#1190).
                    spoken_line(
                        ui,
                        r(o, 8.0, y - 15.0, 504.0, 17.0),
                        ("shortcut", i),
                        &format!("{keys}, {what}"),
                    );
                }
                let y = 24.0 + 18.0 * rows + 6.0;
                let ok = winui::button(
                    ui,
                    r(o, 436.0, y, 73.0, 21.0),
                    "OK",
                    ButtonKind::Default,
                    false,
                    None,
                )
                .clicked();
                if ok
                    || ui.input(|i| {
                        i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter)
                    })
                {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

// ---------------------------------------------------------------------------------------------
// Tell a friend

pub struct TellFriend {
    /// What became of Copy or Email: the line under the message, and whether it is a failure.
    said: Option<(&'static str, bool)>,
}

impl TellFriend {
    pub fn new() -> Self {
        TellFriend { said: None }
    }

    pub(crate) fn message() -> String {
        crate::i18n::fmt(
            crate::i18n::t(
                "I download with Mister Download Manager: fast, free, and it looks like the download manager you already know. {link}",
            ),
            &[("link", SITE)],
        )
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        let message = Self::message();
        // The message's box grows with a long translation, the window with it.
        let extra = crate::dialogs::grow_extra(ctx, "tell-a-friend");
        window(
            ctx,
            "tell-a-friend",
            "Tell a friend",
            [420.0, 168.0 + extra],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let ink = winui::TEXT();
                winui::text(
                    &p,
                    o.x + 11.0,
                    o.y + 21.0,
                    crate::i18n::t("Send this to a friend:"),
                    ink,
                );
                spoken_line(
                    ui,
                    r(o, 11.0, 8.0, 398.0, 18.0),
                    "tell-first",
                    crate::i18n::t("Send this to a friend:"),
                );
                let rect = egui::Rect::from_min_max(
                    pos2(o.x + 11.0, o.y + 30.0),
                    pos2(o.x + 409.0, o.y + 106.0 + extra),
                );
                // English, as the paragraph is laid out; made where it is on screen.
                // Read-only text: the read-only field's look (it drew a square box of its own).
                winui::field_frame(&p, winui::rect(rect), winui::FieldLook::ReadOnly);
                spoken_line(ui, winui::rect(rect), "tell-message", &message);
                let lines = winui::paragraph(
                    &p,
                    rect.left() + 6.0,
                    rect.top() + 17.0,
                    &message,
                    ink,
                    rect.right() - 6.0,
                    13.0,
                );
                crate::dialogs::grow_to(ui.ctx(), "tell-a-friend", lines, 5);
                let o = o + vec2(0.0, extra);
                // The buttons as wide as their labels in this language (#192), the row ending
                // where it ends in English.
                let [copy_at, email_at, close_at] = winui::buttons_to_right(
                    &p,
                    409.0,
                    9.0,
                    &[("Copy", 73.0), ("Email", 73.0), ("Close", 73.0)],
                    130.0,
                )[..] else {
                    unreachable!("three buttons")
                };
                if let Some((said, failed)) = self.said {
                    // Short of the buttons beside it (a long translation: "...", whole on hover).
                    let c = if failed {
                        winui::ERROR()
                    } else {
                        winui::MUTED()
                    };
                    winui::fit(
                        ui,
                        &p,
                        o.x + 11.0,
                        o.y + 150.0,
                        crate::i18n::t(said),
                        c,
                        o.x + copy_at.0 - 6.0,
                        "copied",
                    );
                }
                let copy = winui::button(
                    ui,
                    r(o, copy_at.0, 136.0, copy_at.1, 21.0),
                    "Copy",
                    ButtonKind::Default,
                    false,
                    None,
                )
                .clicked()
                    || winui::enter_pressed(ui);
                let email = winui::button(
                    ui,
                    r(o, email_at.0, 136.0, email_at.1, 21.0),
                    "Email",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                let close = winui::button(
                    ui,
                    r(o, close_at.0, 136.0, close_at.1, 21.0),
                    "Close",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                // The user asked for it: the message goes to the clipboard (a busy clipboard
                // says so; it showed nothing).
                let to_clipboard = crate::set_clipboard;
                if copy {
                    self.said = Some(if to_clipboard(&message) {
                        (crate::i18n::mark("Copied to the clipboard."), false)
                    } else {
                        // i18n: Tell a friend: Copy failed (another program holds the clipboard)
                        (crate::i18n::mark("The clipboard is busy: try again."), true)
                    });
                }
                if email {
                    let enc = |s: &str| {
                        url::form_urlencoded::byte_serialize(s.as_bytes())
                            .collect::<String>()
                            .replace('+', "%20")
                    };
                    let subject = crate::i18n::t("Mister Download Manager");
                    let opened = open::that_detached(format!(
                        "mailto:?subject={}&body={}",
                        enc(subject),
                        enc(&message)
                    ));
                    // No mail program: the message is copied instead, and said so.
                    if opened.is_err() {
                        self.said = Some(if to_clipboard(&message) {
                            // i18n: Tell a friend: Email found no mail program, so the message was copied
                            (
                                crate::i18n::mark(
                                    "No mail app: the message is copied, paste it in your mail.",
                                ),
                                false,
                            )
                        } else {
                            // i18n: Tell a friend: Email found no mail program
                            (crate::i18n::mark("No mail app opened."), true)
                        });
                    }
                }
                if close || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(newer("0.2.0", "0.1.0"));
        assert!(newer("0.10.0", "0.9.9"));
        assert!(newer("1.0", "0.9.9"));
        assert!(
            newer("1.0.0", "1.0.0-rc.1"),
            "a release is newer than its pre-release"
        );
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("0.1.0-beta", "0.1.0"));
        assert!(!newer("0.0.9", "0.1.0"));
        // Numbered pre-releases (main between releases): tools/release/version-cases.json has
        // the rest, tested in mdm-version.
        assert!(newer("0.6.0-pre.2", "0.6.0-pre.1"));
        assert!(newer("0.6.0-pre.10", "0.6.0-pre.2"));
        assert!(newer("0.6.0-pre.1", "0.5.2"));
        assert!(!newer("0.6.0-pre.1", "0.6.0"));
    }

    /// What the update check answers a pre-release (main's builds) and a release, by the tag
    /// GitHub names as the latest.
    #[test]
    fn a_pre_release_is_offered_its_release_and_nothing_older() {
        let feed = |tag: &str| {
            format!(r#"{{"tag_name":"{tag}","published_at":"2026-12-04T10:00:00Z","assets":[]}}"#)
        };
        let latest =
            |tag: &str, current: &str| parse_release(&feed(tag), current).unwrap() == Found::Latest;
        assert!(
            latest("v0.5.2", "0.6.0-pre.1"),
            "an older release isn't offered"
        );
        assert!(!latest("v0.6.0", "0.6.0-pre.1"), "its release is");
        assert!(
            latest("v0.6.0-pre.1", "0.6.0-pre.1"),
            "the same build isn't"
        );
        assert!(
            !latest("v0.6.0-pre.2", "0.6.0-pre.1"),
            "a later pre-release is newer"
        );
        assert!(
            latest("v0.6.0-pre.1", "0.6.0"),
            "a release is never offered its pre-release"
        );
        assert!(!latest("v0.6.0", "0.5.2"));
        assert!(
            !latest("v0.6.0-rc.1", "0.6.0-pre.1"),
            "SemVer: rc after pre"
        );
    }

    #[test]
    fn a_release_is_read_from_github() {
        let json = r###"{"tag_name":"v0.2.0","published_at":"2026-11-05T10:00:00Z",
            "html_url":"https://github.com/x/y/releases/tag/v0.2.0","body":"## New\n- Faster",
            "assets":[{"name":"SHA256SUMS.txt","browser_download_url":"https://x/SHA256SUMS.txt"}]}"###;
        assert_eq!(
            parse_release(json, "0.1.0").unwrap(),
            Found::Newer(Release {
                version: "0.2.0".into(),
                date: "2026-11-05".into(),
                notes: "## New\n- Faster".into(),
                page: "https://github.com/x/y/releases/tag/v0.2.0".into(),
                assets: vec![("SHA256SUMS.txt".into(), "https://x/SHA256SUMS.txt".into())],
            })
        );
        assert_eq!(parse_release(json, "0.2.0").unwrap(), Found::Latest);
        assert!(parse_release("{}", "0.1.0").is_err());
    }

    // #1123: whatever GitHub (or a proxy, or a captive portal) answers, the check fails with a
    // reason and never panics.
    #[test]
    fn a_bad_answer_is_a_failed_check() {
        let bad = [
            // Malformed or cut-off JSON, or not JSON at all.
            r#"{"tag_name":"v0.6.0","assets":["#,
            "",
            "<html><body>Sign in to the Wi-Fi</body></html>",
            // An empty release list, or no release at all.
            "[]",
            "null",
            r#"{"tag_name":""}"#,
            r#"{"tag_name":"v"}"#,
            // Version strings that don't parse.
            r#"{"tag_name":"next"}"#,
            r#"{"tag_name":"v1.x"}"#,
            r#"{"tag_name":"v١.٢"}"#,
            r#"{"tag_name":"v0..6"}"#,
            r#"{"tag_name":"v99999999999999999999999.0"}"#,
            r#"{"tag_name":"v0.6.-rc"}"#,
            r#"{"tag_name":42}"#,
        ];
        for json in bad {
            assert!(parse_release(json, VERSION).is_err(), "{json:?} was taken");
        }
        // Odd but readable answers still work: a pre-release, missing fields, a short date,
        // and text that isn't ASCII where the date is cut.
        let odd = r#"{"tag_name":"V9.0.0-rc.1","published_at":"2026-ü","assets":{"x":1}}"#;
        match parse_release(odd, "0.1.0").unwrap() {
            Found::Newer(r) => {
                assert_eq!(r.version, "9.0.0-rc.1");
                assert_eq!(r.date, "2026-ü");
                assert!(r.assets.is_empty() && r.notes.is_empty() && r.page.is_empty());
            }
            f => panic!("{f:?}"),
        }
    }

    #[test]
    fn a_check_that_panics_is_a_failed_check() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let joined = rt.block_on(async {
            tokio::spawn(async { panic!("a test panic in the update check") }).await
        });
        assert!(settled(joined).is_err());
        let fine = rt.block_on(async { tokio::spawn(async { Ok(Found::Latest) }).await });
        assert_eq!(settled(fine), Ok(Found::Latest));
    }

    /// A local server that answers every request with `status` and `body` (a fixture: the
    /// tests never ask GitHub).
    async fn feed(status: &'static str, body: &'static str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf).await;
                let reply = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(reply.as_bytes()).await;
                let _ = s.shutdown().await;
            }
        });
        format!("http://{addr}/repos/x/y/releases/latest")
    }

    /// A client as the check's, without the system's proxy; for GitHub's pages, following no
    /// redirect.
    fn test_client(redirects: bool) -> reqwest::Client {
        let policy = if redirects {
            reqwest::redirect::Policy::default()
        } else {
            reqwest::redirect::Policy::none()
        };
        reqwest::Client::builder()
            .no_proxy()
            .redirect(policy)
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap()
    }

    fn pages(_: &str) -> Result<reqwest::Client, String> {
        Ok(test_client(false))
    }

    /// A port on this computer that refuses every connection for as long as the socket lives:
    /// bound, never listened on. A port bound, read and let go could be given to another test's
    /// server meanwhile, and a request meant to be refused then waited on that server (#1575).
    fn refusing() -> (tokio::net::TcpSocket, std::net::SocketAddr) {
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket.bind(([127, 0, 0, 1], 0).into()).unwrap();
        let addr = socket.local_addr().unwrap();
        (socket, addr)
    }

    /// The API at `feed`; GitHub's pages at `closed`, a port that refuses (`refusing`).
    fn api_only(feed: &str, closed: std::net::SocketAddr) -> Sources {
        Sources {
            feed: feed.to_owned(),
            web: format!("http://{closed}/web"),
            raw: format!("http://{closed}/raw"),
        }
    }

    #[test]
    fn the_check_reads_the_feed_and_fails_softly() {
        use mdm_tools::update::Install;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let client = test_client(true);
            let (_refusing, closed) = refusing();
            let check = |feed: String| {
                let client = client.clone();
                async move {
                    fetch(
                        &client,
                        &pages,
                        &api_only(&feed, closed),
                        "0.5.2",
                        Install::Source,
                    )
                    .await
                }
            };
            let newer = feed(
                "200 OK",
                r#"{"tag_name":"v9.0.0","published_at":"2026-12-01T00:00:00Z"}"#,
            )
            .await;
            assert!(matches!(
                check(newer).await,
                Ok(Found::Newer(r)) if r.version == "9.0.0" && r.date == "2026-12-01"
            ));
            let none = feed("404 Not Found", r#"{"message":"Not Found"}"#).await;
            assert_eq!(check(none).await, Ok(Found::Latest));
            for (status, body) in [
                // GitHub's rate limit, and its pages not answering either.
                ("403 Forbidden", r#"{"message":"API rate limit exceeded"}"#),
                (
                    "403 Forbidden",
                    r#"{"message":"Repository access blocked"}"#,
                ),
                ("500 Internal Server Error", ""),
                ("200 OK", r#"{"tag_name":"v9.0.0","#),
                ("200 OK", "[]"),
                ("200 OK", r#"{"tag_name":"latest"}"#),
            ] {
                let url = feed(status, body).await;
                assert!(check(url).await.is_err(), "{status} {body}");
            }
            // Nothing listening: a network error.
            assert!(check(format!("http://{closed}/latest")).await.is_err());
        });
    }

    /// #1337: GitHub's API refuses for its rate limit (the lab server's fake GitHub). The check
    /// finds the latest release on the pages: its version from where `releases/latest`
    /// redirects, its date and notes from CHANGELOG.md at its tag, and of its files the signed
    /// list and this copy's, those the release has (for a Linux .tar.gz copy the plain name, not
    /// the "-experimental" one it hasn't); Update now takes it. When the pages fail too, the
    /// check says GitHub refused too many requests from this network.
    #[test]
    fn a_rate_limited_check_reads_the_release_pages() {
        use mdm_tools::update::{Arch, Install};
        let files = tempfile::tempdir().unwrap();
        let repo = files.path().join("gh").join(REPO_PATH);
        let release = repo.join("v9.9.9");
        std::fs::create_dir_all(&release).unwrap();
        std::fs::write(repo.join("LATEST"), "v9.9.9").unwrap();
        let linux = Install::TarGz.assets_on(Arch::THIS, "9.9.9");
        let mut published = vec!["SHA256SUMS.txt", "SHA256SUMS.txt.sig"];
        published.extend(linux.first().map(String::as_str));
        for name in &published {
            std::fs::write(release.join(name), name).unwrap();
        }
        std::fs::write(
            release.join("CHANGELOG.md"),
            "# Changelog\n\n## [Unreleased]\n\n## [9.9.9] - 2026-12-24\n\n### Fixed\n\n- **Check for updates** works behind a shared address.\n\n## [9.9.8] - 2026-12-01\n\n- Older.\n",
        )
        .unwrap();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let lab = mdm_labserver::LabServer::start(mdm_labserver::Config {
                files: Some(files.path().to_owned()),
                ..Default::default()
            })
            .await
            .unwrap();
            let client = test_client(true);
            let sources = Sources {
                feed: lab.url(&format!("/gh/api/repos/{REPO_PATH}/releases/latest")),
                web: lab.url("/gh/web"),
                raw: lab.url("/gh/raw"),
            };
            let web = sources.web.clone();
            let found = fetch(&client, &pages, &sources, "0.5.2", Install::TarGz).await;
            let Ok(Found::Newer(rel)) = found else {
                panic!("{found:?}")
            };
            assert_eq!(rel.version, "9.9.9");
            assert_eq!(rel.date, "2026-12-24");
            assert_eq!(
                plain_notes(&rel.notes),
                "Fixed\n\n• Check for updates works behind a shared address."
            );
            assert_eq!(rel.page, format!("{web}/{REPO_PATH}/releases/tag/v9.9.9"));
            let want: Vec<(String, String)> = published
                .iter()
                .map(|n| {
                    (
                        (*n).to_owned(),
                        format!("{web}/{REPO_PATH}/releases/download/v9.9.9/{n}"),
                    )
                })
                .collect();
            assert_eq!(rel.assets, want);
            assert_eq!(
                crate::update::asset_for(Install::TarGz, &rel.version, &rel.assets),
                linux.first().cloned()
            );
            // Not newer than this copy: the latest.
            assert_eq!(
                fetch(&client, &pages, &sources, "9.9.9", Install::TarGz).await,
                Ok(Found::Latest)
            );
            // No CHANGELOG.md at the tag: no date nor notes, the files all the same.
            std::fs::remove_file(release.join("CHANGELOG.md")).unwrap();
            let found = fetch(&client, &pages, &sources, "0.5.2", Install::TarGz).await;
            assert!(
                matches!(&found, Ok(Found::Newer(r)) if r.notes.is_empty() && r.assets == want),
                "{found:?}"
            );
            // No release on the pages either: GitHub refused too many requests.
            std::fs::remove_file(repo.join("LATEST")).unwrap();
            let err = fetch(&client, &pages, &sources, "0.5.2", Install::TarGz)
                .await
                .unwrap_err();
            assert!(
                err.contains("127.0.0.1")
                    && err.contains("403")
                    && err.contains("too many requests"),
                "{err}"
            );
        });
    }

    #[test]
    fn notes_become_plain_lines() {
        assert_eq!(
            plain_notes("## New\n- **Faster** `x`\n* b"),
            "New\n• Faster x\n• b"
        );
        assert_eq!(
            plain_notes("Tell us in an [issue](https://x/issues), or [the guide](docs/a.md#b)."),
            "Tell us in an issue, or the guide."
        );
        assert_eq!(plain_notes("[not a link] and [x]"), "[not a link] and [x]");
        // Hard-wrapped Markdown: one line per paragraph and per bullet.
        assert_eq!(
            plain_notes("Fixes for\nthe Mac.\n\n### Fixed\n\n- **Menus** did\n  nothing.\n- Paste"),
            "Fixes for the Mac.\n\nFixed\n\n• Menus did nothing.\n• Paste"
        );
        // The fold a release keeps its full list in (#3246), as 0.6.0's notes have it: its title
        // stays, its tags go, and the empty lines round its end make one.
        assert_eq!(
            plain_notes(
                "- New\n\n<details><summary>All 2 changes</summary>\n\n### Added\n\n- A\n- B\n\n\
                 </details>\n\nIn full: [the log](x)"
            ),
            "• New\n\nAll 2 changes\n\nAdded\n\n• A\n• B\n\nIn full: the log"
        );
        // Its tags on lines of their own, as GitHub's own examples write them.
        assert_eq!(
            plain_notes("<details>\n<summary>All</summary>\n\n- A\n</details>\nEnd"),
            "All\n\n• A\n\nEnd"
        );
    }

    #[test]
    fn the_report_fills_fields_the_bug_form_has() {
        let form = include_str!("../../../.github/ISSUE_TEMPLATE/bug.yml").replace("\r\n", "\n");
        let has = |line: String| form.contains(&format!("{line}\n"));
        let fields = report_fields();
        for (id, _) in &fields {
            assert!(has(format!("id: {id}")), "no field {id} in bug.yml");
            // Filled as text: GitHub's page put a dropdown's value from the address back to none.
            let field = form
                .split(&format!(
                    "id: {id}
"
                ))
                .next()
                .unwrap();
            assert!(
                field.ends_with(
                    "- type: input
    "
                ),
                "{id} isn't a text field"
            );
        }
        assert!(fields.iter().any(|(id, _)| *id == "install"));
        // Every value Install::label() and report_fields() can give, on any system, is one the
        // field's description names.
        let named = |v: &str| {
            [format!("{v}, "), format!("{v} or "), format!(" or {v}.")]
                .iter()
                .any(|s| form.contains(s.as_str()))
        };
        for install in mdm_tools::update::Install::ALL {
            assert!(named(install.label()), "{}", install.label());
        }
        for option in [
            "Windows 11",
            "Windows 10",
            "macOS (Apple Silicon)",
            "macOS (Intel)",
            "Linux",
            "Other",
        ] {
            assert!(named(option), "{option}");
        }
    }

    #[test]
    fn help_pages_are_the_websites_in_the_interface_language() {
        let at = |doc, lang| page_url(doc, lang);
        assert_eq!(
            at("README.md", "en"),
            "https://misterdownloadmanager.com/help/"
        );
        assert_eq!(
            at("README.md#tutorials", "en"),
            "https://misterdownloadmanager.com/help/#tutorials"
        );
        assert_eq!(
            at("video.md", "de"),
            "https://misterdownloadmanager.com/de/help/video.html"
        );
        assert_eq!(
            at("queues-and-scheduler.md#the-scheduler-window", "ar"),
            "https://misterdownloadmanager.com/ar/help/queues-and-scheduler.html#the-scheduler-window"
        );
        assert_eq!(at("", "fr"), "https://misterdownloadmanager.com/fr/");
        assert_eq!(at("", "en"), "https://misterdownloadmanager.com/");
        // The site's folders: its own codes, a region read as its language, else English.
        for (lang, folder) in [
            ("pt-br", "/pt-br"),
            ("pt", "/pt"),
            ("zh-hans", "/zh-hans"),
            ("es-mx", "/es"),
            ("fr-ca", "/fr"),
            ("zh-hant", ""),
            ("sv", ""),
            ("ca-es-valencia", ""),
            ("he", ""),
            ("", ""),
        ] {
            assert_eq!(
                at("options.md", lang),
                format!("https://misterdownloadmanager.com{folder}/help/options.html"),
                "{lang}"
            );
        }
    }

    /// The repository's root.
    fn root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn the_site_languages_are_the_websites() {
        // tools/website/sitei18n.py: `LANGS = [` then one `("code", …),` per language.
        let py = std::fs::read_to_string(root().join("tools/website/sitei18n.py")).unwrap();
        let list = py.split("\nLANGS = [").nth(1).unwrap();
        let codes: Vec<&str> = list
            .split("\n]")
            .next()
            .unwrap()
            .lines()
            .filter_map(|l| l.trim().strip_prefix("(\"")?.split('"').next())
            .collect();
        assert_eq!(codes, SITE_LANGS);
    }

    #[test]
    fn a_templates_links_in_its_own_order() {
        let names = ["author", "contributors"];
        assert_eq!(
            template_parts("{author} and {contributors}", &names),
            vec![("author", true), (" and ", false), ("contributors", true)]
        );
        assert_eq!(
            template_parts("{contributors} y {author}.", &names),
            vec![
                ("contributors", true),
                (" y ", false),
                ("author", true),
                (".", false)
            ]
        );
        assert_eq!(template_parts("no tags", &names), vec![("no tags", false)]);
    }

    #[test]
    fn the_contributors_page_is_the_websites_in_every_language() {
        // English is at the root (SITE_LANGS leaves it out); the others get their folder, as
        // page_url's pages do.
        assert_eq!(
            contributors_page("en"),
            "https://misterdownloadmanager.com/contributors.html"
        );
        assert_eq!(
            contributors_page("de"),
            "https://misterdownloadmanager.com/de/contributors.html"
        );
        // A regional code reads its base language.
        assert_eq!(
            contributors_page("es-mx"),
            "https://misterdownloadmanager.com/es/contributors.html"
        );
        // The site has Simplified Chinese only.
        assert_eq!(
            contributors_page("zh-hant"),
            "https://misterdownloadmanager.com/contributors.html"
        );
    }

    /// Every user guide page the program links to (`doc` as page_url takes it): the literal
    /// pages given to open_page and the Help menu (`Cmd::HelpPage`) in the app's source, the
    /// extension window's tutorial and help sections, and every website help address written in
    /// a crate or in the browser extension.
    fn linked_docs() -> Vec<String> {
        let mut docs = vec![mdm_ipc::extension::GUIDE_DOC.to_owned()];
        // The sections Options' Test browser integration opens (extension::checks' reasons).
        for why in ["options", "not-installed"] {
            docs.push(mdm_ipc::extension::help_doc(why));
        }
        let calls = regex::Regex::new(r#"(?:open_page|HelpPage)\(\s*"([^"]+)""#).unwrap();
        let site =
            regex::Regex::new(r"https://misterdownloadmanager\.com/help/([\w.-]*)(#[\w-]+)?")
                .unwrap();
        let mut files = vec![];
        let mut dirs = vec![root().join("crates"), root().join("extension")];
        while let Some(dir) = dirs.pop() {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let path = e.path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|x| x == "rs" || x == "js") {
                    files.push(path);
                }
            }
        }
        let app = root().join("crates").join("app");
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap();
            if f.starts_with(&app) {
                docs.extend(calls.captures_iter(&text).map(|c| c[1].to_owned()));
            }
            for c in site.captures_iter(&text) {
                let page = match &c[1] {
                    "" => "README.md".to_owned(),
                    p => format!("{}.md", p.strip_suffix(".html").unwrap_or(p)),
                };
                docs.push(format!("{page}{}", c.get(2).map_or("", |a| a.as_str())));
            }
        }
        docs.sort();
        docs.dedup();
        docs
    }

    /// A heading's section id as the website's Markdown (Python-Markdown's toc) makes it: its
    /// own `{#id}`, else its text in lower case, letters, digits, `_` and `-` kept, spaces `-`.
    fn heading_id(line: &str) -> Option<String> {
        let text = line.trim_start_matches('#');
        if text.len() == line.len() || !text.starts_with(' ') {
            return None;
        }
        if let Some((_, id)) = text.split_once("{#") {
            return Some(id.trim_end().trim_end_matches('}').to_owned());
        }
        let link = regex::Regex::new(r"\[([^\]]*)\]\([^)]*\)").unwrap();
        let kept: String = link
            .replace_all(text, "$1")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' '))
            .collect::<String>()
            .trim()
            .to_lowercase();
        let dashes = regex::Regex::new(r"[-\s]+").unwrap();
        Some(dashes.replace_all(&kept, "-").into())
    }

    #[test]
    fn every_linked_help_page_and_section_is_in_the_guide() {
        let docs = linked_docs();
        assert!(docs.len() >= 8, "{docs:?}");
        for doc in &docs {
            let (file, anchor) = doc.split_once('#').unwrap_or((doc, ""));
            let Ok(text) = std::fs::read_to_string(root().join("docs").join(file)) else {
                panic!("{doc}: docs/{file} isn't there: the website has no such page");
            };
            if !anchor.is_empty() {
                let ids: Vec<String> = text.lines().filter_map(heading_id).collect();
                assert!(
                    ids.iter().any(|id| id == anchor),
                    "{doc}: no section #{anchor} in docs/{file} ({ids:?})"
                );
            }
        }
    }

    /// The same pages on a built website: `python tools/website/build.py` (MDM_SITE_PREVIEW=1
    /// is enough, English), then `MDM_SITE_DIR=target/site cargo test -p mdm-app --
    /// --ignored linked_help_pages_are_on_the_built_site`: each page is a file there, with its
    /// section's id.
    #[test]
    #[ignore = "needs the website built, in MDM_SITE_DIR"]
    fn linked_help_pages_are_on_the_built_site() {
        let out = std::path::PathBuf::from(std::env::var("MDM_SITE_DIR").expect("MDM_SITE_DIR"));
        for doc in linked_docs() {
            let url = page_url(&doc, "en");
            let path = url.strip_prefix(SITE).unwrap();
            let (path, anchor) = path.split_once('#').unwrap_or((path, ""));
            let mut file = out.join(path.trim_start_matches('/'));
            if path.ends_with('/') {
                file.push("index.html");
            }
            let Ok(html) = std::fs::read_to_string(&file) else {
                panic!("{doc}: {url} isn't built ({})", file.display());
            };
            if !anchor.is_empty() {
                let id = format!("id=\"{anchor}\"");
                assert!(html.contains(&id), "{doc}: {url} has no #{anchor}");
            }
            println!("{doc} -> {url}: ok");
        }
    }
}
