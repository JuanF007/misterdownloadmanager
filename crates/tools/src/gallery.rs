//! gallery-dl (#58): image galleries (Wikimedia Commons, Flickr, DeviantArt, Pixiv…) as yt-dlp
//! is for video pages. An optional helper, installed the same way: a release from its own page
//! (Codeberg), its `SHA256SUMS` checked against its author's OpenPGP key (pinned in
//! `keys/gallery-dl.asc`), the program against that list, kept in `tools/gallery-dl/<version>/`
//! with the previous version, never older; or the person's own copy (`chosen`). It runs in the
//! same kind of job (Windows) or process group (Linux, macOS) as yt-dlp does (`proc::spawn`), so
//! Stop and MDM's end take it and all it started.
//!
//! A download is a folder: gallery-dl prints each file it saves (one path a line, `# path` for
//! one already there), and skips what is already there when started again, so a gallery started
//! again fetches only its new images.
//!
//! MDM's engine downloads the files (#769): gallery-dl first lists each one, its address and the
//! path it would save it to (`--print prepare-after:…`, nothing downloaded), the engine brings
//! them in several at once into those paths, under the speed limits, and gallery-dl then runs as
//! before: it finds them there and fetches only what the engine couldn't have (a site that wants
//! headers of its own, a sign-in). A gallery-dl too old to list them (before 1.32) downloads them all
//! itself, as before.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::proc::{self, FromBrowser, ProcError, Spawned};
use crate::video::{Progress, State};
use crate::{Error, Installed, chosen};

/// gallery-dl's author's signing key (Mike Fährmann, fingerprint
/// 3E09F5908333DD83DBDCE7375680CA389D365A88): the same key on keys.openpgp.org, on his GitHub
/// account and on his Codeberg account. It signs each release's `SHA256SUMS`.
const KEY: &str = include_str!("../keys/gallery-dl.asc");
/// Where releases come from (Gitea's API, as GitHub's: `tag_name`, `assets`).
const RELEASES: &str = "https://codeberg.org/api/v1/repos/mikf/gallery-dl/releases/latest";
/// MDM as sites see it: gallery-dl's own name is refused by some (Wikimedia's servers answer
/// 429 to unnamed tools); this one says who asks and where to read about it.
pub const USER_AGENT: &str = concat!(
    "MisterDownloadManager/",
    env!("CARGO_PKG_VERSION"),
    " (+https://misterdownloadmanager.com) gallery-dl"
);

/// gallery-dl's program for this system and processor in its releases: see [`asset_for`].
pub fn asset() -> Option<&'static str> {
    asset_for(crate::OS, std::env::consts::ARCH)
}

/// gallery-dl's program in its releases for a system and a processor, as Rust names them
/// (`std::env::consts`). It builds for 64-bit and 32-bit Windows and for Linux on x86-64; Windows
/// on ARM runs the x64 one (Windows 11 runs x64 programs on ARM). None on macOS (no build: Homebrew's
/// `gallery-dl`, chosen in Helpers, works there) and on Linux on ARM (the same, from the system's
/// packages or pip). Windows 7 (`windows7`, [`crate::OS`]): the 32-bit one on either processor,
/// the only one still built with Python 3.8, the last Python that runs on Windows 7 (its
/// `executables.yml`; the 64-bit one is built with a newer Python). Not yet tried on Windows 7.
fn asset_for(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("windows7", "x86_64" | "x86") => Some("gallery-dl_x86.exe"),
        ("windows", "x86_64" | "aarch64") => Some("gallery-dl.exe"),
        ("windows", "x86") => Some("gallery-dl_x86.exe"),
        ("linux", "x86_64") => Some("gallery-dl.bin"),
        _ => None,
    }
}

/// Whether `sums` carries a valid signature `sig` by gallery-dl's author's key.
pub fn signed_by_gallery_dl(sums: &[u8], sig: &[u8]) -> bool {
    crate::signed_by(KEY, sums, sig)
}

/// The oldest gallery-dl MDM can drive: `--directory` (the files right in the gallery's own
/// folder) came in 1.20.0. Debian 11's 1.17 lacks it; Ubuntu 22.04's 1.20.5 and every later
/// distribution's has it (#236).
pub const OLDEST: &str = "1.20.0";

/// What a gallery-dl release accepts of the options MDM passes, past those every release from
/// [`OLDEST`] has (`--extractor-info`, `--sleep`, `--range`, `--limit-rate`, `--cookies`,
/// `--proxy`, `--ignore-config`). Each release from 1.17 to 1.30 was asked in mdm-lab (#236):
/// argparse refuses an option it doesn't know, so one too many fails the whole download, as
/// `--no-input` did with Ubuntu 24.04's 1.26.9.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accepts {
    /// `--no-input` (1.27.1): never a question on the console. Without it the same holds, as
    /// MDM gives it no input to read (`proc::spawn`): a question ends it instead of waiting.
    pub no_input: bool,
    /// `--user-agent` (1.24.0); before it, the same setting as `-o user-agent=…`.
    pub user_agent: bool,
    /// `--print` with its `prepare-after` event and the file's `{_url}` and `{_path}` (1.32.0):
    /// the files listed without downloading, for MDM's engine (#769). Asked of each release
    /// (2026-11-11): 1.27.0 has no `--print`; 1.27.7 to 1.29.0 print `None` for both and download
    /// the files; 1.31.0 prints `None`; 1.32.0 lists them.
    pub print: bool,
}

impl Accepts {
    /// For `version` as gallery-dl prints it (`1.26.9`, `1.31.0-dev`). A version that can't be
    /// read is taken as a recent one, as before #236. The system's copy (#571), whose version
    /// isn't asked (finding it starts no program), gets what every release MDM drives accepts:
    /// a distribution's may be one of the oldest.
    pub fn of(version: &str) -> Accepts {
        if version == crate::SYSTEM {
            return Accepts {
                no_input: false,
                user_agent: false,
                print: false,
            };
        }
        let at_least = |v: &str| release(version).is_none_or(|have| Some(have) >= release(v));
        Accepts {
            no_input: at_least("1.27.1"),
            user_agent: at_least("1.24.0"),
            print: at_least("1.32.0"),
        }
    }
}

/// `1.26.9` as (1, 26, 9): the leading digits of its first three parts (`0-dev` is 0).
fn release(version: &str) -> Option<(u32, u32, u32)> {
    let mut parts = version.trim().trim_start_matches('v').split('.').map(|p| {
        let digits: String = p.chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<u32>().ok()
    });
    let major = parts.next()??;
    let minor = parts.next()??;
    Some((major, minor, parts.next().flatten().unwrap_or(0)))
}

/// Whether a gallery-dl of `version` is older than [`OLDEST`] (one that can't be read isn't).
pub fn too_old(version: &str) -> bool {
    release(version).is_some_and(|have| Some(have) < release(OLDEST))
}

/// The gallery-dl to use: the person's own (`chosen`), else MDM's install in `dir`; else the
/// system's (#571, as yt-dlp's: a package manager's, Homebrew's or pip's, kept up to date by
/// it). A chosen one too old for MDM ([`too_old`], chosen before #236 checked) is passed over;
/// [`chosen_too_old`] names it, for the Helpers window to say so.
pub fn installed(dir: &Path) -> Option<Installed> {
    let own = chosen::chosen(dir, chosen::Helper::GalleryDl)
        .filter(|mine| !too_old(&mine.version))
        .or_else(|| own(dir));
    // The system's only where MDM has no build of its own here (#2731).
    own.or_else(|| crate::system::without_own("gallery-dl", asset().is_some()))
}

/// The person's own gallery-dl when it is too old for MDM, so passed over.
pub fn chosen_too_old(dir: &Path) -> Option<Installed> {
    chosen::chosen(dir, chosen::Helper::GalleryDl).filter(|mine| too_old(&mine.version))
}

fn own(dir: &Path) -> Option<Installed> {
    crate::autoupdate::current_in(&dir.join("gallery-dl"))
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// Install the latest gallery-dl into `dir` unless the installed one is as new, downloaded with
/// MDM's engine (`net`), counted into `progress`. The person's own copy is theirs to update. A
/// system copy doesn't count as installed here: this is the way to MDM's own instead (Helpers,
/// #571), which then wins ([`installed`]).
pub async fn install_latest(
    dir: &Path,
    net: &mdm_engine::Options,
    progress: Option<&crate::update::Progress>,
) -> Result<Installed, Error> {
    if let Some(mine) = chosen::chosen(dir, chosen::Helper::GalleryDl) {
        return Ok(mine);
    }
    install_with(dir, net, progress, None).await?;
    own(dir).ok_or_else(|| Error::Missing("gallery-dl after its install".into()))
}

/// [`install_latest`] for `autoupdate`: the newest release, installed when it is newer than the
/// version in use and than `floor` (a version the person went back from), switched to now or once
/// the runs using gallery-dl end.
pub(crate) async fn install_with(
    dir: &Path,
    net: &mdm_engine::Options,
    progress: Option<&crate::update::Progress>,
    floor: Option<&str>,
) -> Result<crate::autoupdate::Got, Error> {
    // Android: its wheel (pure Python, named by its version), which the APK's Python runs
    // (android.rs); signed in the same SHA256SUMS.
    if asset().is_none() && !cfg!(target_os = "android") {
        return Err(Error::Missing(
            "build for this system: install gallery-dl with the system's packages (Homebrew, pip) and choose it in Helpers".into(),
        ));
    }
    let root = dir.join("gallery-dl");
    let _installing = crate::autoupdate::installing(&root, "gallery-dl")?;
    let client = crate::client(net, RELEASES)?;
    let body = crate::get_bytes(&client, RELEASES).await?;
    let release: Release =
        serde_json::from_slice(&body).map_err(|e| Error::BadRelease(e.to_string()))?;
    let wheel = release
        .assets
        .iter()
        .map(|a| a.name.clone())
        .find(|n| n.starts_with("gallery_dl-") && n.ends_with("-py3-none-any.whl"));
    let asset: &str = match asset() {
        Some(a) => a,
        None => wheel
            .as_deref()
            .ok_or_else(|| Error::Missing("gallery-dl's wheel in its release".into()))?,
    };
    let version = release.tag_name.trim_start_matches('v').to_owned();
    let none = || crate::autoupdate::Got {
        latest: version.clone(),
        settled: None,
    };
    if own(dir).is_some_and(|current| !crate::newer(&version, &current.version))
        || floor.is_some_and(|f| !crate::newer(&version, f))
    {
        return Ok(none()); // never the same again, never older
    }
    // Already here (staged, or kept after going back): switched to, not downloaded again.
    if let Some(here) = crate::autoupdate::kept(&root, &version) {
        let settled = Some(crate::autoupdate::settle(&root, here)?);
        return Ok(crate::autoupdate::Got {
            latest: version,
            settled,
        });
    }
    let url = |name: &str| {
        release
            .assets
            .iter()
            .find(|a| a.name == name)
            .map(|a| a.browser_download_url.clone())
            .ok_or_else(|| Error::Missing(name.to_owned()))
    };
    let sums = crate::signed_list(
        &client,
        &url("SHA256SUMS")?,
        &url("SHA256SUMS.sig")?,
        signed_by_gallery_dl,
    )
    .await?;
    let expected = crate::sum_for(&sums, asset)
        .ok_or_else(|| Error::Missing(format!("checksum for {asset}")))?;
    let exe_url = url(asset)?;
    std::fs::create_dir_all(&root)?;
    // Named by its checksum: one release's cut-off download resumes, never another's.
    let download = root.join(format!(
        "gallery-dl-{}.download",
        hex::encode(&expected[..8])
    ));
    crate::fetch_verified(&exe_url, &download, expected, net, progress).await?;
    let program = std::fs::read(&download)?;
    let _ = std::fs::remove_file(&download);
    if Sha256::digest(&program).as_slice() != expected {
        return Err(Error::BadChecksum);
    }
    let placed = crate::place(dir, "gallery-dl", &version, asset, &program, &exe_url)?;
    tracing::info!("gallery-dl {version} verified and installed");
    let settled = Some(crate::autoupdate::settle(&root, placed)?);
    Ok(crate::autoupdate::Got {
        latest: version,
        settled,
    })
}

/// Whether gallery-dl has a way to read `url` (a gallery, a user's page, a post…). Asked
/// offline: its extractors are matched against the address, nothing is fetched (`-E`, about a
/// second, most of it the program starting).
pub fn handles(tool: &Installed, url: &str) -> Result<bool, ProcError> {
    let cmd = proc::gallery_dl(tool, &["--extractor-info".into()], url)?;
    match proc::output(cmd, "gallery-dl", Duration::from_secs(30)) {
        Ok(_) => Ok(true),
        // Its words since 1.24, and before (#236: a distribution's may be that old).
        Err(ProcError::Failed { message, .. })
            if message.contains("Unsupported URL")
                || message.contains("No suitable extractor found") =>
        {
            Ok(false)
        }
        Err(e) => Err(e),
    }
}

/// A gallery's name, for its folder and its row: its site and the address's last part
/// (`commons.wikimedia.org - Category_Birds`), else its site; safe as a folder name.
pub fn name_of(page: &url::Url) -> String {
    let last = page
        .path_segments()
        .and_then(|mut s| s.rfind(|s| !s.is_empty()))
        .map(|s| {
            percent_encoding::percent_decode_str(s)
                .decode_utf8_lossy()
                .replace('_', " ")
        });
    let host = page
        .host_str()
        .unwrap_or("gallery")
        .trim_start_matches("www.");
    let name = match last {
        Some(l) => format!("{host} - {l}"),
        None => host.to_owned(),
    };
    mdm_engine::naming::sanitize(&name)
}

/// What a gallery download is asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ask {
    /// At most this many files, the first ones gallery-dl lists (on most sites the newest).
    pub limit: Option<u64>,
    /// Bytes/s, for each file.
    pub rate: Option<u64>,
}

/// Paths kept of the files saved (to mark them as downloaded from the web at the end); a
/// gallery past this many still downloads, its later files unmarked.
const KEEP_PATHS: usize = 100_000;

#[derive(Default)]
struct Shared {
    progress: Progress,
    /// Files saved this run, files already there (skipped).
    saved: u64,
    there: u64,
    /// The files saved this run (at most `KEEP_PATHS`).
    files: Vec<PathBuf>,
    /// Every file gallery-dl reported for this gallery (`Saved` + `There`, at most `KEEP_PATHS`),
    /// each once, in the order reported.
    known: Vec<PathBuf>,
    /// `known`'s paths, to tell one already listed at once: a gallery's lines number up to
    /// `KEEP_PATHS`, so searching `known` for each would take time squared, with the lock held.
    known_set: HashSet<PathBuf>,
    /// The files MDM's engine saved this run (#769), counted among gallery-dl's `There`.
    by_engine: u64,
}

impl Shared {
    /// Lists `p` among `known`, once.
    fn know(&mut self, p: PathBuf) {
        if self.known.len() < KEEP_PATHS && !self.known_set.contains(&p) {
            self.known_set.insert(p.clone());
            self.known.push(p);
        }
    }
}

/// MDM's engine for a gallery's files (#769).
struct ByEngine<'a> {
    engine: crate::streams::Engine,
    agent: String,
    tool: &'a Installed,
    url: &'a str,
    folder: &'a Path,
    list_args: &'a [String],
}

impl ByEngine<'_> {
    /// List the gallery's files with gallery-dl, then download the ones not there yet with the
    /// engine. What it couldn't have is left for gallery-dl's run after it.
    fn run(
        &self,
        shared: &Mutex<Shared>,
        child: &Mutex<Option<Spawned>>,
        current: &crate::streams::Current,
    ) {
        let note = |s: String| {
            shared
                .lock()
                .unwrap()
                .progress
                .events
                .push((SystemTime::now(), s))
        };
        let stdout = {
            let mut slot = child.lock().unwrap();
            if shared.lock().unwrap().progress.state == State::Stopped {
                return;
            }
            let spawned = proc::gallery_dl(self.tool, self.list_args, self.url)
                .and_then(|cmd| proc::spawn(cmd, "gallery-dl"));
            match spawned {
                Ok(mut s) => {
                    let out = s.child.stdout.take().expect("piped");
                    *slot = Some(s);
                    out
                }
                Err(e) => {
                    note(format!("gallery-dl couldn't list the files: {e}"));
                    return;
                }
            }
        };
        let mut files: Vec<(url::Url, PathBuf)> = Vec::new();
        // To gallery-dl's end (#1521: not to that of whatever it started).
        let mut output = proc::Output::read(stdout, MAX_LINE);
        while let Some(buf) = output.next_line(|| proc::ended(child)) {
            if let Some(f) = listed(&String::from_utf8_lossy(&buf), self.folder) {
                files.push(f);
            }
        }
        if output.held_open() {
            proc::note_held_open("gallery-dl");
        }
        // Its end, and its words if it listed nothing.
        let failure = {
            let mut slot = child.lock().unwrap();
            let Some(mut s) = slot.take() else {
                return; // stopped
            };
            let _ = s.child.wait();
            s.failure().to_string()
        };
        let todo: Vec<(url::Url, PathBuf)> =
            files.iter().filter(|(_, p)| !p.exists()).cloned().collect();
        note(format!(
            "gallery-dl listed {} files ({} already there)",
            files.len(),
            files.len() - todo.len()
        ));
        if files.is_empty() {
            note(format!("gallery-dl listed no files: {failure}"));
        }
        if todo.is_empty() || shared.lock().unwrap().progress.state == State::Stopped {
            return;
        }
        let mut headers = reqwest::header::HeaderMap::new();
        for (k, v) in [
            (reqwest::header::USER_AGENT, self.agent.as_str()),
            (reqwest::header::REFERER, self.url),
        ] {
            if let Ok(v) = reqwest::header::HeaderValue::from_str(v) {
                headers.insert(k, v);
            }
        }
        let pieces: Vec<crate::pieces::Piece> = todo
            .iter()
            .map(|(u, _)| crate::pieces::Piece {
                url: u.clone(),
                range: None,
                key: None,
            })
            .collect();
        let paths: Vec<PathBuf> = todo.iter().map(|(_, p)| p.clone()).collect();
        let token = tokio_util::sync::CancellationToken::new();
        current.set_pieces(Some(token.clone()));
        let pieces_shared = Arc::new(crate::pieces::Shared::default());
        let relist: crate::pieces::Relist =
            Arc::new(|| Err("a gallery's files are listed once".to_owned()));
        let task = self.engine.handle.spawn(crate::pieces::download(
            pieces,
            crate::pieces::Target::Files(paths.clone()),
            headers,
            self.engine.opts.clone(),
            current.limiter(),
            token.clone(),
            pieces_shared.clone(),
            relist,
            None,
        ));
        let mut cancelled = false;
        while !task.is_finished() {
            {
                let mut sh = shared.lock().unwrap();
                for n in pieces_shared.take_notes() {
                    sh.progress.events.push((SystemTime::now(), n));
                }
                let connections = pieces_shared.connections();
                sh.progress.speed = connections.iter().map(|c| c.speed).sum::<u64>() as f64;
                sh.progress.downloaded = pieces_shared.downloaded();
                sh.progress.engine = Some(crate::streams::View {
                    segments: Vec::new(),
                    connections,
                    server: None,
                    // A gallery's files each have their own: its page stands for them.
                    address: None,
                    growing: None,
                });
                if sh.progress.state == State::Stopped && !cancelled {
                    cancelled = true;
                    token.cancel();
                }
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let _ = self.engine.handle.block_on(task);
        current.set_pieces(None);
        let mut sh = shared.lock().unwrap();
        for n in pieces_shared.take_notes() {
            sh.progress.events.push((SystemTime::now(), n));
        }
        let saved: Vec<PathBuf> = paths.into_iter().filter(|p| p.exists()).collect();
        sh.by_engine = saved.len() as u64;
        sh.progress.downloaded = pieces_shared.downloaded();
        sh.progress.speed = 0.0;
        sh.progress.engine = None;
        for p in saved {
            if sh.files.len() < KEEP_PATHS {
                sh.files.push(p);
            }
        }
    }
}

impl Default for Progress {
    fn default() -> Self {
        Progress {
            state: State::Running,
            downloaded: 0,
            total: None,
            speed: 0.0,
            events: Vec::new(),
            side_files: Vec::new(),
            chapter_files: Vec::new(),
            sub_problems: Vec::new(),
            engine: None,
            helper: None,
            merging: None,
            merge_failed: None,
            no_picture: None,
            ffmpeg: None,
            recorded: 0,
            recording: false,
            starting: false,
        }
    }
}

/// A gallery downloading into a folder.
pub struct GalleryJob {
    shared: Arc<Mutex<Shared>>,
    child: Arc<Mutex<Option<Spawned>>>,
    /// The engine's part (#769): its stop and its speed limit.
    current: Arc<crate::streams::Current>,
    /// gallery-dl downloads now (its run after the engine's, or all of it).
    on_helper: Arc<std::sync::atomic::AtomicBool>,
}

/// The line gallery-dl prints for each file it lists (`--print`): its address and its path.
const LISTED: &str = "prepare-after:MDMG {_url}\t{_path}";

/// A listed file (`MDMG <address>\t<path>`) inside `folder`, the gallery's own: none other.
/// Every part of its path under `folder` is a plain name.
fn listed(line: &str, folder: &Path) -> Option<(url::Url, PathBuf)> {
    let (url, path) = line.strip_prefix("MDMG ")?.split_once('\t')?;
    let url = url::Url::parse(url.trim()).ok()?;
    let path = PathBuf::from(path.trim_end_matches(['\r', '\n']));
    let mut under = path.strip_prefix(folder).ok()?.components().peekable();
    let inside = under.peek().is_some() && under.all(|c| matches!(c, Component::Normal(_)));
    (matches!(url.scheme(), "http" | "https") && inside && path.file_name().is_some())
        .then_some((url, path))
}

impl GalleryJob {
    /// Download `url`'s files into `folder`, the gallery's own.
    /// `engine`: MDM's engine, which downloads the files gallery-dl lists (#769); without it, or
    /// with a gallery-dl too old to list them, gallery-dl downloads them itself. `saved` is shown
    /// each file saved, on the job's own thread before the job says it is done (#1103): the
    /// app's mark that they came from the internet, never written on the window's thread.
    pub fn start(
        tool: &Installed,
        url: &str,
        folder: &Path,
        ask: &Ask,
        browser: &FromBrowser,
        engine: Option<crate::streams::Engine>,
        saved: Option<mdm_engine::FileHook>,
    ) -> Result<GalleryJob, ProcError> {
        // gallery-dl runs in a folder of its own (#834) and prints absolute paths: compare and
        // download into the same absolute folder, or nothing it lists counts as inside it.
        let folder = crate::workdir::absolute(folder);
        let mut ours: Vec<String> = vec![
            // The files right in `folder` (the gallery's own), not in subfolders of the site's.
            "--directory".into(),
            folder.to_string_lossy().into_owned(),
            // One file a second at most: gentle with the sites (Wikimedia answers 429 to
            // faster tools) and with the person's line.
            "--sleep".into(),
            "1".into(),
        ];
        if let Some(n) = ask.limit.filter(|n| *n > 0) {
            ours.extend(["--range".into(), format!("1-{n}")]);
        }
        if let Some(r) = ask.rate.filter(|r| *r > 0) {
            ours.extend(["--limit-rate".into(), r.to_string()]);
        }
        // The browser's cookies and User-Agent (gallery-dl has no Referer option: left out).
        let (theirs, cookies) = browser.args(url)?;
        let theirs = browser_args(theirs, Accepts::of(&tool.version));
        // What the engine sends: the same User-Agent, and the page as the Referer, as a
        // browser showing the gallery would.
        let agent = theirs
            .iter()
            .position(|a| a == "--user-agent")
            .and_then(|i| theirs.get(i + 1))
            .cloned()
            .or_else(|| {
                theirs
                    .iter()
                    .find_map(|a| a.strip_prefix("user-agent=").map(str::to_owned))
            })
            .unwrap_or_else(|| USER_AGENT.to_owned());
        ours.extend(theirs);
        std::fs::create_dir_all(&folder).map_err(|e| ProcError::Start("gallery-dl".into(), e))?;
        let engine = engine.filter(|_| Accepts::of(&tool.version).print);
        // The listing: gallery-dl's own options, no wait between files (nothing is downloaded).
        let list_args: Vec<String> = {
            let mut a = Vec::new();
            let mut it = ours.iter();
            while let Some(x) = it.next() {
                if x == "--sleep" || x == "--limit-rate" {
                    it.next();
                } else {
                    a.push(x.clone());
                }
            }
            a.extend(["--print".into(), LISTED.into()]);
            a
        };
        for a in &list_args {
            proc::safe(a)?;
        }
        let shared = Arc::new(Mutex::new(Shared::default()));
        let child = Arc::new(Mutex::new(None));
        let current = Arc::new(crate::streams::Current::new(
            engine.as_ref().and_then(|e| e.opts.speed_limit),
        ));
        let on_helper = Arc::new(std::sync::atomic::AtomicBool::new(engine.is_none()));
        let (sh, ch, folder) = (shared.clone(), child.clone(), folder);
        let (cur, helper) = (current.clone(), on_helper.clone());
        let (tool, url) = (tool.clone(), url.to_owned());
        std::thread::spawn(move || {
            let _cookies = cookies;
            // MDM's own gallery-dl, held for the whole download (#1544): its lock file opened and
            // locked here, before anything runs, never where the job is started (the window's
            // thread, which a slow disk or an antivirus held meanwhile).
            let _hold = crate::autoupdate::Hold::of([tool.exe.as_path()]);
            if let Some(engine) = engine {
                let by_engine = ByEngine {
                    engine,
                    agent,
                    tool: &tool,
                    url: &url,
                    folder: &folder,
                    list_args: &list_args,
                };
                by_engine.run(&sh, &ch, &cur);
                if sh.lock().unwrap().progress.state == State::Stopped {
                    return;
                }
            }
            helper.store(true, std::sync::atomic::Ordering::Release);
            let spawned =
                proc::gallery_dl(&tool, &ours, &url).and_then(|cmd| proc::spawn(cmd, "gallery-dl"));
            let stdout = {
                let mut slot = ch.lock().unwrap();
                if sh.lock().unwrap().progress.state == State::Stopped {
                    return;
                }
                match spawned {
                    Ok(mut s) => {
                        let out = s.child.stdout.take().expect("piped");
                        *slot = Some(s);
                        out
                    }
                    Err(e) => {
                        let mut sh = sh.lock().unwrap();
                        sh.progress.state = State::Failed(e.to_string());
                        return;
                    }
                }
            };
            // To gallery-dl's end (#1521: not to that of whatever it started).
            let mut output = proc::Output::read(stdout, MAX_LINE);
            read(|| output.next_line(|| proc::ended(&ch)), &sh);
            if output.held_open() {
                proc::note_held_open("gallery-dl");
            }
            finish(&sh, &ch, folder, saved.as_ref());
        });
        Ok(GalleryJob {
            shared,
            child,
            current,
            on_helper,
        })
    }

    /// A new speed limit (bytes/s): the engine's part takes it at once (#769); gallery-dl took
    /// its limit as it started.
    pub fn set_speed_limit(&self, rate: Option<u64>) {
        self.current.set_limit(rate);
    }

    pub fn speed_limit(&self) -> Option<u64> {
        self.current.limit()
    }

    /// gallery-dl downloads now (its run after the engine's, or all of it): a new speed limit
    /// then takes starting it again (#708).
    pub fn on_helper(&self) -> bool {
        self.on_helper.load(std::sync::atomic::Ordering::Acquire)
    }

    /// Its progress. Stopped only once the engine's part has ended (its files closed).
    pub fn progress(&self) -> Progress {
        let mut p = self.shared.lock().unwrap().progress.clone();
        if p.state == State::Stopped && self.current.busy() {
            p.state = State::Running;
            p.speed = 0.0;
        }
        p
    }

    /// The files saved so far this run (asked once, at the end: not every frame).
    pub fn saved(&self) -> Vec<PathBuf> {
        self.shared.lock().unwrap().files.clone()
    }

    /// Every file gallery-dl reported for this gallery (`Saved` + `There` across resumed runs).
    pub fn known_files(&self) -> Vec<PathBuf> {
        self.shared.lock().unwrap().known.clone()
    }

    /// End gallery-dl and all it started, and the engine's part; what was saved stays.
    pub fn stop(&self) {
        {
            let mut sh = self.shared.lock().unwrap();
            if sh.progress.state == State::Running {
                sh.progress.state = State::Stopped;
            }
        }
        self.current.cancel();
        if let Some(mut s) = self.child.lock().unwrap().take() {
            s.kill();
        }
    }
}

impl Drop for GalleryJob {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The browser's context (`FromBrowser::args`, made for yt-dlp) as gallery-dl takes it: its
/// cookies, and its User-Agent or MDM's (`--user-agent`, or `-o user-agent=…` before 1.24); no
/// Referer, Origin (`--add-header`), or yt-dlp's browser-store opt-out, which gallery-dl has no
/// option for (it never reads Options' video cookie store).
fn browser_args(theirs: Vec<String>, accepts: Accepts) -> Vec<String> {
    let mut out = Vec::new();
    let mut agent = None;
    let mut theirs = theirs.into_iter();
    while let Some(a) = theirs.next() {
        match a.as_str() {
            "--referer" | "--add-header" => {
                theirs.next();
            }
            "--no-cookies-from-browser" => {}
            "--user-agent" => agent = theirs.next(),
            "--cookies" => {
                out.push(a);
                out.extend(theirs.next());
            }
            _ => out.push(a),
        }
    }
    let agent = agent.unwrap_or_else(|| USER_AGENT.to_owned());
    if accepts.user_agent {
        out.extend(["--user-agent".into(), agent]);
    } else {
        out.extend(["-o".into(), format!("user-agent={agent}")]);
    }
    out
}

/// What one line of gallery-dl's says: a file saved, or one already there.
#[derive(Debug, PartialEq)]
enum Line {
    Saved(PathBuf),
    There(PathBuf),
}

fn parse_line(line: &str) -> Option<Line> {
    let line = line.trim_end_matches(['\r', '\n']);
    if let Some(p) = line.strip_prefix("# ") {
        return Some(Line::There(PathBuf::from(p)));
    }
    let p = Path::new(line);
    p.is_absolute().then(|| Line::Saved(p.to_owned()))
}

/// The longest piece of a gallery-dl line read as one ([`proc::Output`]): a path is at most a
/// few thousand bytes, and a longer line is no path.
const MAX_LINE: usize = 64 * 1024;

/// Count gallery-dl's files as it prints them (`next`: its next line, [`MAX_LINE`] at most).
fn read(mut next: impl FnMut() -> Option<Vec<u8>>, shared: &Mutex<Shared>) {
    let started = Instant::now();
    while let Some(buf) = next() {
        let text = String::from_utf8_lossy(&buf);
        let Some(line) = parse_line(&text) else {
            continue;
        };
        let mut sh = shared.lock().unwrap();
        match line {
            Line::Saved(p) => {
                sh.saved += 1;
                sh.progress.downloaded += std::fs::metadata(&p).map_or(0, |m| m.len());
                if sh.files.len() < KEEP_PATHS {
                    sh.files.push(p.clone());
                }
                sh.know(p);
            }
            Line::There(p) => {
                sh.there += 1;
                sh.know(p);
            }
        }
        let secs = started.elapsed().as_secs_f64().max(0.5);
        sh.progress.speed = sh.progress.downloaded as f64 / secs;
    }
}

/// gallery-dl's end: what it saved and what it couldn't, said in the download's log; each saved
/// file shown to `saved` first.
fn finish(
    shared: &Mutex<Shared>,
    child: &Mutex<Option<Spawned>>,
    folder: PathBuf,
    saved: Option<&mdm_engine::FileHook>,
) {
    // Polled with the lock free in between, so `stop` never waits on it.
    let (code, failure) = loop {
        let mut slot = child.lock().unwrap();
        let Some(s) = slot.as_mut() else {
            return; // stopped
        };
        match s.child.try_wait() {
            Ok(Some(st)) => {
                // Let the stderr reader catch up with the last lines.
                std::thread::sleep(Duration::from_millis(50));
                break (st.code(), s.failure().to_string());
            }
            Ok(None) => {}
            Err(e) => break (None, e.to_string()),
        }
        drop(slot);
        std::thread::sleep(Duration::from_millis(100));
    };
    child.lock().unwrap().take();
    // Before Done, with the progress unlocked: a disk slow to take the mark keeps this thread
    // waiting, never a window reading the progress (#1103).
    if let Some(hook) = saved {
        let files = shared.lock().unwrap().files.clone();
        for file in files.iter().filter(|f| f.is_file()) {
            (hook.0)(file);
        }
    }
    let mut sh = shared.lock().unwrap();
    let (saved, there, engine) = (sh.saved, sh.there, sh.by_engine);
    sh.progress.speed = 0.0;
    sh.progress.events.push((
        SystemTime::now(),
        if engine > 0 {
            format!(
                "MDM saved {engine} files, gallery-dl {saved} ({} already there)",
                there.saturating_sub(engine)
            )
        } else {
            format!("gallery-dl saved {saved} files ({there} already there)")
        },
    ));
    sh.progress.state = match code {
        Some(0) => State::Done(folder),
        // Some files couldn't be had (4: a download failed): the rest is saved, and starting
        // it again tries those only.
        _ if saved + there > 0 => {
            sh.progress
                .events
                .push((SystemTime::now(), format!("Some files failed: {failure}")));
            State::Done(folder)
        }
        _ => State::Failed(failure),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` read as gallery-dl's output is ([`proc::Output`]).
    fn read_text(text: impl Into<Vec<u8>>, shared: &Mutex<Shared>) {
        let mut output = proc::Output::read(std::io::Cursor::new(text.into()), MAX_LINE);
        read(|| output.next_line(|| false), shared);
    }

    /// A gallery whose files are all there already (every file MDM's engine saved comes back so,
    /// #769) is read in time linear in its files: each line's path is told from those listed at
    /// once, not searched for among them, with the lock `progress` waits on held.
    #[test]
    fn a_gallery_already_there_is_read_in_linear_time() {
        let lines = |n: usize| {
            let mut text = String::new();
            for i in 0..n {
                text.push_str(&format!(
                    "# /gallery/image-{i:09}.jpg
"
                ));
            }
            text.into_bytes()
        };
        mdm_labserver::growth::assert_linear(2_000, lines, |text| {
            let shared = Mutex::new(Shared::default());
            read_text(text, &shared);
            let sh = shared.into_inner().unwrap();
            assert_eq!(sh.there as usize, sh.known.len());
            sh.known.len()
        });
        // Each path listed once, in the order reported, a file saved as well as there included.
        let shared = Mutex::new(Shared::default());
        let saved = std::env::temp_dir().join("mdm-gallery-known-once.jpg");
        let text = format!(
            "# /g/a.jpg
# /g/b.jpg
# /g/a.jpg
{}
{}
",
            saved.display(),
            saved.display()
        );
        read_text(text, &shared);
        let sh = shared.into_inner().unwrap();
        assert_eq!((sh.there, sh.saved), (3, 2));
        assert_eq!(
            sh.known,
            [PathBuf::from("/g/a.jpg"), PathBuf::from("/g/b.jpg"), saved]
        );
    }

    /// A listed file counts only as one of the gallery folder's own (or its subfolders'), each
    /// part of its path a name.
    #[test]
    fn a_listed_file_is_one_of_the_folders_own() {
        let folder = std::env::temp_dir().join("mdm-gallery-listed");
        let line = |p: &Path| format!("MDMG https://img.test/a.jpg\t{}\n", p.display());
        for p in [folder.join("a.jpg"), folder.join("sub").join("a.jpg")] {
            let (url, path) = listed(&line(&p), &folder).expect("inside");
            assert_eq!((url.as_str(), path), ("https://img.test/a.jpg", p));
        }
        for p in [
            folder.clone(),
            folder.join("..").join("a.jpg"),
            folder.join("sub").join("..").join("..").join("a.jpg"),
            folder.join("sub").join("..").join("a.jpg"),
            folder.join("sub").join(".."),
            std::env::temp_dir().join("a.jpg"),
        ] {
            assert_eq!(listed(&line(&p), &folder), None, "{}", p.display());
        }
        let not_web = format!("MDMG file:///a.jpg\t{}", folder.join("a.jpg").display());
        assert_eq!(listed(&not_web, &folder), None);
    }

    const SUMS: &[u8] = include_bytes!("../tests/fixtures/gallery-dl-SHA256SUMS");
    const SIG: &[u8] = include_bytes!("../tests/fixtures/gallery-dl-SHA256SUMS.sig");

    #[test]
    fn a_real_release_list_is_signed_by_the_pinned_key() {
        assert!(signed_by_gallery_dl(SUMS, SIG));
        let mut forged = SUMS.to_vec();
        forged[0] = if forged[0] == b'0' { b'1' } else { b'0' };
        assert!(!signed_by_gallery_dl(&forged, SIG));
        // Each key signs for itself only.
        assert!(!crate::signed_by_ytdlp(SUMS, SIG));
        let sums = String::from_utf8_lossy(SUMS);
        assert_eq!(
            hex::encode(crate::sum_for(&sums, "gallery-dl.exe").unwrap()),
            "4dda3f14efbc8a8e616af1fc7e1e88d795995326b47692453e620117254dec18"
        );
    }

    /// Each processor MDM is published for takes gallery-dl's build for it, or the x64 one on
    /// Windows on ARM, and the release's signed list has a checksum for each.
    #[test]
    fn gallery_dl_has_a_build_for_each_windows_processor() {
        let sums = String::from_utf8_lossy(SUMS);
        for (os, arch, want) in [
            ("windows", "x86_64", "gallery-dl.exe"),
            ("windows", "aarch64", "gallery-dl.exe"),
            ("windows", "x86", "gallery-dl_x86.exe"),
            ("windows7", "x86_64", "gallery-dl_x86.exe"),
            ("windows7", "x86", "gallery-dl_x86.exe"),
            ("linux", "x86_64", "gallery-dl.bin"),
        ] {
            assert_eq!(asset_for(os, arch), Some(want), "{os} {arch}");
            assert!(
                crate::sum_for(&sums, want).is_some(),
                "{want} not in the list"
            );
        }
        for (os, arch) in [
            ("linux", "aarch64"),
            ("macos", "aarch64"),
            ("macos", "x86_64"),
        ] {
            assert_eq!(asset_for(os, arch), None, "{os} {arch}");
        }
        assert_eq!(asset(), asset_for(crate::OS, std::env::consts::ARCH));
    }

    /// #236: each release gets only the options it accepts, as found by asking every release
    /// from 1.17 to 1.30 (Ubuntu 24.04's 1.26.9 refused `--no-input`).
    #[test]
    fn each_release_gets_only_the_options_it_accepts() {
        let accepts = |v: &str| {
            let a = Accepts::of(v);
            (a.no_input, a.user_agent)
        };
        assert_eq!(accepts("1.20.0"), (false, false));
        assert_eq!(accepts("1.23.5"), (false, false));
        assert_eq!(accepts("1.24.0"), (false, true));
        assert_eq!(accepts("1.26.9"), (false, true));
        assert_eq!(accepts("1.27.0"), (false, true));
        assert_eq!(accepts("1.27.1"), (true, true));
        assert_eq!(accepts("1.32.19"), (true, true));
        assert_eq!(accepts("1.31.0-dev"), (true, true));
        assert_eq!(accepts("2.0"), (true, true));
        // One that can't be read: as recent as MDM's own.
        assert_eq!(accepts("unknown"), (true, true));
        // The system's, not asked (#571): what every release from 1.20.0 accepts.
        assert_eq!(accepts("system"), (false, false));
        // #769: the files listed for MDM's engine, from 1.32.0 (earlier ones printed `None`).
        let print = |v: &str| Accepts::of(v).print;
        assert!(!print("1.27.7") && !print("1.31.0") && !print("system"));
        assert!(print("1.32.0") && print("1.32.19") && print("unknown"));
        assert!(!too_old("system"));
        assert!(too_old("1.17.0") && too_old("1.19.3") && too_old("0.9"));
        assert!(!too_old("1.20.0") && !too_old("1.26.9") && !too_old("unknown"));

        let args = |v: &str| -> Vec<String> {
            let tool = Installed {
                version: v.into(),
                exe: "gallery-dl".into(),
            };
            proc::gallery_dl(&tool, &["--sleep".into(), "1".into()], "https://x.test/g")
                .unwrap()
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(
            args("1.26.9"),
            ["--sleep", "1", "--ignore-config", "--", "https://x.test/g"]
        );
        assert_eq!(
            args("1.27.1"),
            [
                "--sleep",
                "1",
                "--ignore-config",
                "--no-input",
                "--",
                "https://x.test/g"
            ]
        );
    }

    /// The browser's User-Agent (else MDM's) and cookies, as each release takes them; its
    /// Referer and Origin (#900) never, which gallery-dl has no option for.
    #[test]
    fn the_browsers_context_as_each_release_takes_it() {
        let theirs = || -> Vec<String> {
            [
                "--referer",
                "https://x.test/",
                "--user-agent",
                "Firefox/150",
                "--add-header",
                "Origin:https://x.test",
                "--cookies",
                "/c.txt",
            ]
            .map(String::from)
            .to_vec()
        };
        let new = Accepts::of("1.30.0");
        let old = Accepts::of("1.20.5");
        assert_eq!(
            browser_args(theirs(), new),
            ["--cookies", "/c.txt", "--user-agent", "Firefox/150"]
        );
        assert_eq!(
            browser_args(theirs(), old),
            ["--cookies", "/c.txt", "-o", "user-agent=Firefox/150"]
        );
        assert_eq!(browser_args(Vec::new(), new), ["--user-agent", USER_AGENT]);
        let private = FromBrowser {
            private: true,
            ..Default::default()
        };
        let (args, _) = private.args("https://x.test/g").unwrap();
        assert_eq!(browser_args(args, new), ["--user-agent", USER_AGENT]);
        assert_eq!(
            browser_args(Vec::new(), old),
            ["-o".to_owned(), format!("user-agent={USER_AGENT}")]
        );
    }

    /// A gallery-dl chosen before #236 checked, too old for MDM: MDM's own copy instead.
    #[test]
    fn a_chosen_release_too_old_gives_way_to_mdms_own() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("old-gallery-dl");
        std::fs::write(&exe, b"x").unwrap();
        let json = serde_json::json!({ "gallery-dl": { "version": "1.17.0", "exe": exe } });
        std::fs::write(dir.path().join("programs.json"), json.to_string()).unwrap();
        // Not the old one: on Linux and macOS a gallery-dl the system has may stand in (#571).
        assert!(
            installed(dir.path()).is_none_or(|i| i.version != "1.17.0"),
            "not the old one"
        );
        assert_eq!(
            chosen_too_old(dir.path()).map(|i| i.version).as_deref(),
            Some("1.17.0")
        );
        let own = crate::put(
            dir.path(),
            "gallery-dl",
            "1.32.19",
            asset().unwrap_or("gallery-dl"),
            b"x",
            "https://x/",
        )
        .unwrap();
        assert_eq!(installed(dir.path()), Some(own));
    }

    #[test]
    fn its_lines_are_files_saved_or_already_there() {
        let saved = if cfg!(windows) {
            r"C:\Users\x\Pictures\wikimediacommons\Birds\Rhea (de11b288).jpg"
        } else {
            "/home/x/Pictures/wikimediacommons/Birds/Rhea (de11b288).jpg"
        };
        assert_eq!(
            parse_line(&format!("{saved}\r\n")),
            Some(Line::Saved(PathBuf::from(saved)))
        );
        assert_eq!(
            parse_line(&format!("# {saved}")),
            Some(Line::There(PathBuf::from(saved)))
        );
        assert_eq!(parse_line("[wikimedia][info] something"), None);
        assert_eq!(parse_line(""), None);
    }

    #[test]
    fn a_long_output_is_counted_without_holding_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.jpg");
        std::fs::write(&file, vec![0u8; 1000]).unwrap();
        let mut text = String::new();
        for _ in 0..5000 {
            text.push_str(&format!("{}\n# {}\n", file.display(), file.display()));
        }
        text.push_str(&"x".repeat(200_000));
        text.push('\n');
        let shared = Mutex::new(Shared::default());
        read_text(text, &shared);
        let sh = shared.lock().unwrap();
        assert_eq!((sh.saved, sh.there), (5000, 5000));
        assert_eq!(sh.progress.downloaded, 5_000_000);
    }

    #[test]
    fn a_gallery_is_named_by_its_address() {
        let u = |s: &str| url::Url::parse(s).unwrap();
        assert_eq!(
            name_of(&u(
                "https://commons.wikimedia.org/wiki/Category:Featured_pictures_of_birds"
            )),
            "commons.wikimedia.org - Category_Featured pictures of birds"
        );
        assert_eq!(
            name_of(&u(
                "https://www.flickr.com/photos/nasawebbtelescope/albums/72177720313923911/"
            )),
            "flickr.com - 72177720313923911"
        );
        assert_eq!(name_of(&u("https://imgur.com/")), "imgur.com");
    }

    #[test]
    fn installs_go_in_their_own_folder() {
        let dir = tempfile::tempdir().unwrap();
        let name = asset().unwrap_or("gallery-dl");
        let now = crate::put(
            dir.path(),
            "gallery-dl",
            "1.32.19",
            name,
            b"x",
            "https://x/",
        )
        .unwrap();
        assert_eq!(installed(dir.path()), Some(now));
        assert!(crate::own_ytdlp(dir.path()).is_none(), "not yt-dlp's");
    }

    /// As a video's (video.rs): a gallery's start (on the app's window thread) never opens or
    /// locks gallery-dl's lock file; the job's own thread holds it before it runs anything. Here
    /// a switch holds gallery-dl alone: the start returns all the same, the job runs nothing
    /// until the switch is done, then goes on.
    #[test]
    fn a_start_leaves_the_helpers_lock_to_its_own_thread() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::autoupdate::Tool::GalleryDl.root(&dir.path().join("tools"));
        let folder = root.join("1.32.19");
        std::fs::create_dir_all(&folder).unwrap();
        // Not a program: its run fails at once, after the hold.
        let exe = folder.join("gallery-dl.exe");
        std::fs::write(&exe, b"not a program").unwrap();
        let tool = crate::make_current(
            &root,
            Installed {
                version: "1.32.19".into(),
                exe,
            },
        )
        .unwrap();
        let switch = crate::autoupdate::alone(&root).expect("nothing holds it yet");
        let out = dir.path().join("gallery");
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let ask = Ask {
                limit: None,
                rate: None,
            };
            let job = GalleryJob::start(
                &tool,
                "https://gallery.example/album",
                &out,
                &ask,
                &FromBrowser::default(),
                None,
                None,
            );
            let _ = tx.send(job);
        });
        // A deadline for a failure only: the start returns at once. Before, it waited on the
        // switch's lock for as long as the switch held it (here, for ever).
        let job = match rx.recv_timeout(Duration::from_secs(120)) {
            Ok(Ok(job)) => job,
            Ok(Err(e)) => panic!("refused: {e}"),
            Err(_) => {
                drop(switch);
                panic!("the start waited for the helper's lock");
            }
        };
        assert_eq!(job.progress().state, State::Running, "nothing ran");
        drop(switch);
        let until = Instant::now() + Duration::from_secs(120);
        while job.progress().state == State::Running {
            assert!(Instant::now() < until, "the job never went on");
            std::thread::sleep(Duration::from_millis(10)); // sleep-ok: polls the job's thread, with a deadline
        }
        assert!(
            matches!(job.progress().state, State::Failed(_)),
            "{:?}",
            job.progress().state
        );
    }
}
