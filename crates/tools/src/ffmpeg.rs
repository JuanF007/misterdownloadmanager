//! ffmpeg for merging video and audio (D-011, user 2026-10-30): MDM's own build (#2316), ffmpeg
//! made from its source with only what MDM uses (about a tenth of a general-purpose build) for
//! x64, ARM64 and 32-bit Windows (`mdm-ffmpeg-<ffmpeg version>-<build date>-<win64|winarm64|win32>.zip`),
//! and, as a tar.xz, for Linux on x64 and ARM64 (static: any distribution) and macOS 11 and later
//! on Intel and Apple silicon (`…-<linux-x86_64|linux-aarch64|macos-x86_64|macos-arm64>.tar.xz`,
//! #2737), built and published by github.com/anefzaoui/mdm-ffmpeg (#2733); on Windows, where the
//! list names none, BtbN's LGPL "shared" build of a stable line
//! (`…-win64-lgpl-shared-X.Y.zip`, `…-winarm64-…`; none for 32-bit Windows), which MDMs from before
//! #2316 keep taking. Downloaded on first need, its `bin/` unpacked into `tools/ffmpeg/<version>/`,
//! switched to atomically, the previous version kept. On Linux and macOS the system's ffmpeg is
//! used until one is installed here (Helpers, or Install ffmpeg in Download video).
//!
//! Which build, and the SHA-256 it must have, come from MDM's own list of the builds its
//! maintainers checked (`ffmpeg-builds.txt`, made by `tools/release/ffmpeg_list.py`), signed with
//! MDM's release key ([`crate::signed_by_mdm`]) and published with each release of MDM
//! (release.yml), as its `SHA256SUMS.txt` is. The list must carry that signature, must be no older
//! than the newest one this copy of MDM has seen (its sequence number, kept in
//! `tools/ffmpeg/builds-list.json`), and the zip is installed only when its SHA-256 is the one the
//! list gives. Nothing a release says is trusted on its own (BtbN's checksum file, GitHub's
//! digest): a list that can't be fetched or checked means no ffmpeg is installed.
//!
//! MDM's Windows installer and zips bring the build the list names for their processor (#2350,
//! [`BUNDLED`]): on the first start with no ffmpeg ([`place_bundled`]), or at the first need
//! before any download, it is checked against the list this MDM was built with (the one its
//! release signs and publishes) and placed in `tools/ffmpeg/<version>/` as a downloaded build is,
//! so the updates above treat it as theirs. Missing, or not the build the list names, it is
//! passed over and ffmpeg is downloaded as before.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::autoupdate::Got;
use crate::{Error, Installed, mark_downloaded, newer};

/// MDM's signed list of the ffmpeg builds it installs, a file of its latest release; its
/// signature is the same address with `.sig`.
const LIST: &str =
    "https://github.com/anefzaoui/misterdownloadmanager/releases/latest/download/ffmpeg-builds.txt";
/// The list's first line: what it is, and its format.
const FORMAT: &str = "mdm-ffmpeg-builds 1";
/// The newest list's sequence number this copy of MDM has seen, in `tools/ffmpeg/`.
const SEEN: &str = "builds-list.json";
/// Where MDM's Windows installer and zips put the build of ffmpeg they bring, from the program's
/// folder (tools/installer/build.ps1 and mdm.iss): mdm-ffmpeg's zip as the list names it, under a
/// name that stays the same from one version to the next, so an update replaces it.
pub const BUNDLED: [&str; 2] = ["ffmpeg", "ffmpeg.zip"];
/// The list this MDM was built with: the one its release signs and publishes (release.yml), so
/// the build [`BUNDLED`] must be is the one the signed list names.
const BUILT_WITH: &str = include_str!("../../../tools/release/ffmpeg-builds.txt");

/// Why MDM's signed list of ffmpeg builds let no build in.
#[derive(Debug, thiserror::Error)]
pub enum ListError {
    /// It couldn't be fetched (why).
    #[error("it couldn't be downloaded ({0})")]
    Unavailable(Box<Error>),
    /// Its signature isn't by MDM's release key, or it has none.
    #[error("it isn't signed by MDM's release key")]
    Unsigned,
    /// An older list than one already seen: never gone back to.
    #[error("it is older than one already seen (number {got}, {seen} before)")]
    Older { got: u64, seen: u64 },
    /// Not a list this MDM can read (what is wrong).
    #[error("it can't be read: {0}")]
    Unreadable(String),
    /// It names no build for this system and processor.
    #[error("it names no build for {0}")]
    NoBuild(String),
    /// The downloaded build's SHA-256 isn't the one the list gives.
    #[error("the downloaded build isn't the one it names")]
    NotListed,
}

/// The name of MDM's own build for this system and processor (`win64`, `winarm64`, `win32`, BtbN's
/// names for the first two; `linux-x86_64`, `macos-arm64`…); None where it has none.
pub fn build() -> Option<&'static str> {
    build_for(std::env::consts::OS, std::env::consts::ARCH)
}

/// Whether MDM downloads an ffmpeg of its own on this system ([`build`]): not in a Flatpak, whose
/// ffmpeg comes with its runtime. Where it doesn't, the person's own (chosen in Helpers) or the
/// system's is used.
pub fn available() -> bool {
    build().is_some() && !in_flatpak()
}

/// Whether MDM runs in a Flatpak (its `/.flatpak-info`). Looked at once per run: [`available`] is
/// asked as windows are painted, and the window's thread makes no file call frame after frame
/// (diskwatch.rs). Linux only: a Flatpak runs nowhere else, and Windows would look on its drive.
fn in_flatpak() -> bool {
    #[cfg(target_os = "linux")]
    {
        static IN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *IN.get_or_init(|| std::path::Path::new("/.flatpak-info").is_file())
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// [`build`] for a system and a processor, as Rust names them (`std::env::consts`). Windows 7's
/// build of MDM (docs/windows-7.md) takes the same builds: mdm-ffmpeg's, whose x64 and x86 builds
/// use Windows' own msvcrt.dll and start on a bare Windows 7 SP1 (no KB2999226).
fn build_for(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("windows", "x86_64") => Some("win64"),
        ("windows", "aarch64") => Some("winarm64"),
        ("windows", "x86") => Some("win32"),
        ("linux", "x86_64") => Some("linux-x86_64"),
        ("linux", "aarch64") => Some("linux-aarch64"),
        ("macos", "x86_64") => Some("macos-x86_64"),
        ("macos", "aarch64") => Some("macos-arm64"),
        _ => None,
    }
}

/// The archive MDM's own build for `build` comes in: a zip on Windows, else a tar.xz.
fn archive_of(build: &str) -> &'static str {
    if build.starts_with("win") {
        ".zip"
    } else {
        ".tar.xz"
    }
}

/// The version MDM gives its own build named `name` for `build` (`win64`):
/// `mdm-ffmpeg-9.1-20261203-win64.zip` → `9.1.20261203`, ffmpeg's stable line then the build's
/// date (mdm-ffmpeg's release tag), as BtbN's are numbered; the same for Linux's and macOS's
/// (`…-linux-x86_64.tar.xz`). None for another name, another processor's or another archive.
fn own_version(name: &str, build: &str) -> Option<String> {
    let rest = name
        .strip_prefix("mdm-ffmpeg-")?
        .strip_suffix(&format!("-{build}{}", archive_of(build)))?;
    let (version, date) = rest.rsplit_once('-')?;
    let parts: Vec<&str> = version.split('.').collect();
    let numeric = |v: &str| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit());
    let ok = (2..=3).contains(&parts.len())
        && parts.iter().all(|p| numeric(p))
        && date.len() == 8
        && numeric(date);
    ok.then(|| format!("{}.{}.{date}", parts[0], parts[1]))
}

/// The stable line of an LGPL shared asset for `build` (`win64`, `winarm64`), named as BtbN's
/// `latest` release names it (`ffmpeg-n9.0-latest-win64-lgpl-shared-9.0.zip`) or as a dated build
/// does (`ffmpeg-n9.0.2-47-gb204e94e90-win64-lgpl-shared-9.0.zip`) → `9.0`. Never the development
/// (`master`, `ffmpeg-N-…`) builds, nor another processor's.
fn stable_line<'a>(name: &'a str, build: &str) -> Option<&'a str> {
    let rest = name.strip_prefix("ffmpeg-n")?.strip_suffix(".zip")?;
    let (head, line) = rest.rsplit_once(&format!("-{build}-lgpl-shared-"))?;
    let numeric = |v: &str| !v.is_empty() && v.split('.').all(|p| p.parse::<u32>().is_ok());
    let (version, build) = head.split_once('-')?;
    let of_line = version == line || version.starts_with(&format!("{line}."));
    let build_ok = build == "latest"
        || build.split_once("-g").is_some_and(|(n, hash)| {
            n.parse::<u32>().is_ok() && hash.chars().all(|c| c.is_ascii_hexdigit())
        });
    (numeric(line) && numeric(version) && of_line && build_ok).then_some(line)
}

/// One build the list names.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Build {
    /// The system and the processor, as Rust names them (`windows`, `x86_64`).
    os: String,
    arch: String,
    /// MDM's version for it: its stable line, then its build's date (`9.0.20261031`).
    version: String,
    sha256: [u8; 32],
    /// Where it is downloaded from, and its file name (the address's last part).
    url: String,
    name: String,
}

/// MDM's list of the ffmpeg builds it installs, of Mesa's software renderer (`mesa` lines,
/// [`crate::mesa`], #476) and of the helpers MDM's Windows 7 build installs (`helper` lines,
/// [`crate::win7`]): one list, signed once.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct List {
    /// Each new list's is higher than the one before.
    pub(crate) sequence: u64,
    /// BtbN's builds (`build` lines): what MDMs from before #2316 install.
    builds: Vec<Build>,
    /// MDM's own builds (`own` lines, #2316), taken first.
    own: Vec<Build>,
    pub(crate) mesa: Vec<crate::mesa::Build>,
    /// Each file of a helper the list names (`helper` lines).
    pub(crate) helpers: Vec<crate::win7::File>,
}

/// The list in `text`: [`FORMAT`] first, then `sequence <number>` and a line
/// `build <os> <arch> <version> <sha256> <address>` for each system BtbN builds for, a line
/// `own <os> <arch> <version> <sha256> <address>` for each of MDM's own builds (an MDM from
/// before them passes over these lines and keeps taking BtbN's), and a line
/// `mesa <os> <arch> <version> <sha256> <size> <address> <file>=<sha256>…` for each system Mesa's
/// software renderer is offered on ([`crate::mesa::Build`]), and a line
/// `helper <tool> <os> <arch> <version> <name> <sha256> <size> <address>` for each file of a helper
/// MDM installs from this list (Windows 7's yt-dlp and QuickJS, [`crate::win7::File`]). Blank
/// lines and `#` comments are skipped, and lines of another kind left for a later MDM (an MDM from
/// before the `mesa` or `helper` lines passes over them: the format stays [`FORMAT`], which every
/// MDM that reads the list reads); a line of these kinds that isn't as it should be makes the whole
/// list unreadable.
pub(crate) fn parse(text: &str) -> Result<List, ListError> {
    let bad = |what: String| ListError::Unreadable(what);
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'));
    let head = lines.next().unwrap_or_default();
    if head.split_whitespace().ne(FORMAT.split_whitespace()) {
        return Err(bad("not a list of ffmpeg builds this MDM reads".into()));
    }
    let mut sequence = None;
    let mut builds: Vec<Build> = Vec::new();
    let mut own: Vec<Build> = Vec::new();
    let mut mesa: Vec<crate::mesa::Build> = Vec::new();
    let mut helpers: Vec<crate::win7::File> = Vec::new();
    for line in lines {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words[..] {
            ["mesa", ..] => {
                let build = crate::mesa::Build::parse(&words[1..]).map_err(bad)?;
                if mesa
                    .iter()
                    .any(|m| m.os == build.os && m.arch == build.arch)
                {
                    return Err(bad(format!(
                        "two Mesa builds for {} {}",
                        build.os, build.arch
                    )));
                }
                mesa.push(build);
            }
            ["helper", ..] => {
                let file = crate::win7::File::parse(&words[1..]).map_err(bad)?;
                crate::win7::File::fits(&helpers, &file).map_err(bad)?;
                helpers.push(file);
            }
            ["sequence", n] => {
                let n = n
                    .parse::<u64>()
                    .map_err(|_| bad(format!("sequence number {n:?}")))?;
                if sequence.replace(n).is_some() {
                    return Err(bad("two sequence numbers".into()));
                }
            }
            [kind @ ("build" | "own"), os, arch, version, sum, url] => {
                let builds = if kind == "own" { &mut own } else { &mut builds };
                let numeric = version
                    .split('.')
                    .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
                if !numeric {
                    return Err(bad(format!("version {version:?}")));
                }
                let sha256: [u8; 32] = hex::decode(sum)
                    .ok()
                    .and_then(|v| v.try_into().ok())
                    .ok_or_else(|| bad(format!("SHA-256 {sum:?}")))?;
                let name = url::Url::parse(url)
                    .ok()
                    .filter(|u| matches!(u.scheme(), "https" | "http"))
                    .and_then(|u| Some(u.path_segments()?.next_back()?.to_owned()))
                    .filter(|n| !n.is_empty())
                    .ok_or_else(|| bad(format!("address {url:?}")))?;
                if builds.iter().any(|b| b.os == os && b.arch == arch) {
                    return Err(bad(format!("two builds for {os} {arch}")));
                }
                builds.push(Build {
                    os: os.into(),
                    arch: arch.into(),
                    version: version.into(),
                    sha256,
                    url: url.into(),
                    name,
                });
            }
            ["sequence", ..] | ["build", ..] | ["own", ..] => {
                return Err(bad(format!("line {line:?}")));
            }
            _ => {}
        }
    }
    let sequence = sequence.ok_or_else(|| bad("no sequence number".into()))?;
    Ok(List {
        sequence,
        builds,
        own,
        mesa,
        helpers,
    })
}

impl List {
    /// Its build for `os` and `arch` (as Rust names them): MDM's own when it names one, which
    /// must be named as MDM's build for that processor and carry that name's version; else
    /// BtbN's LGPL shared build for that processor, its version of that build's stable line.
    fn build_for(&self, os: &str, arch: &str) -> Result<&Build, ListError> {
        let none = || ListError::NoBuild(format!("{os} {arch}"));
        let btbn = build_for(os, arch).ok_or_else(none)?;
        if let Some(own) = self.own.iter().find(|b| b.os == os && b.arch == arch) {
            let version = own_version(&own.name, btbn).ok_or_else(|| {
                ListError::Unreadable(format!("{} isn't MDM's build for {btbn}", own.name))
            })?;
            if own.version != version {
                return Err(ListError::Unreadable(format!(
                    "version {} for {}",
                    own.version, own.name
                )));
            }
            return Ok(own);
        }
        let build = self
            .builds
            .iter()
            .find(|b| b.os == os && b.arch == arch)
            .ok_or_else(none)?;
        let line = stable_line(&build.name, btbn).ok_or_else(|| {
            ListError::Unreadable(format!("{} isn't an LGPL build for {btbn}", build.name))
        })?;
        if !build.version.starts_with(&format!("{line}.")) {
            return Err(ListError::Unreadable(format!(
                "version {} for ffmpeg {line}",
                build.version
            )));
        }
        Ok(build)
    }
}

/// Where the list comes from, and whose signature it must carry.
pub(crate) struct Source<'a> {
    /// The list's address; its signature's is the same with `.sig`.
    pub list: &'a str,
    pub signed: &'a (dyn Fn(&[u8], &[u8]) -> bool + Sync),
}

/// What `tools/ffmpeg/builds-list.json` keeps.
#[derive(Default, Serialize, Deserialize)]
struct Seen {
    sequence: u64,
}

/// The newest list's sequence number seen in `root` (0 for none).
fn seen(root: &Path) -> u64 {
    std::fs::read(root.join(SEEN))
        .ok()
        .and_then(|t| serde_json::from_slice::<Seen>(&t).ok())
        .unwrap_or_default()
        .sequence
}

/// The list from `source`, accepted only with its signature and when it is no older than the
/// newest one seen in `root`, which it then becomes (`tools/ffmpeg/`, and `tools/mesa/` for
/// Mesa's lines: each keeps its own).
pub(crate) async fn checked_list(
    root: &Path,
    net: &mdm_engine::Options,
    source: &Source<'_>,
) -> Result<List, ListError> {
    let fetched = async {
        let client = crate::client(net, source.list)?;
        let text = crate::get_bytes(&client, source.list).await?;
        let sig = crate::get_bytes(&client, &format!("{}.sig", source.list)).await?;
        Ok::<_, Error>((text, sig))
    };
    let (text, sig) = fetched
        .await
        .map_err(|e| ListError::Unavailable(Box::new(e)))?;
    if !(source.signed)(&text, &sig) {
        return Err(ListError::Unsigned);
    }
    let list =
        parse(std::str::from_utf8(&text).map_err(|_| ListError::Unreadable("not text".into()))?)?;
    let seen = seen(root);
    if list.sequence < seen {
        return Err(ListError::Older {
            got: list.sequence,
            seen,
        });
    }
    if list.sequence > seen {
        let json = serde_json::to_vec_pretty(&Seen {
            sequence: list.sequence,
        })
        .map_err(|e| ListError::Unreadable(e.to_string()))?;
        let kept = std::fs::create_dir_all(root)
            .and_then(|()| craft_atomic::atomic_write(&root.join(SEEN), &json));
        if let Err(e) = kept {
            return Err(ListError::Unavailable(Box::new(Error::Io(e))));
        }
    }
    Ok(list)
}

/// The list's address: MDM's latest release's.
pub(crate) fn list_url() -> String {
    // The real app's tests only (feature `test-update`, never in a release): a list on a lab
    // server, signed with the test key MDM_TEST_UPDATE_KEY names (`signed_by_mdm`).
    #[cfg(feature = "test-update")]
    if let Ok(url) = std::env::var("MDM_TEST_FFMPEG_LIST") {
        return url;
    }
    LIST.to_owned()
}

/// The ffmpeg to use: the person's own (`chosen`, #51), else MDM's install in `dir`
/// (`dir/ffmpeg/current.json`), if any and still there; else the system's own. Its `exe` is
/// `ffmpeg(.exe)`; yt-dlp is given its folder.
pub fn installed(dir: &Path) -> Option<Installed> {
    let own = crate::chosen::chosen(dir, crate::chosen::Helper::Ffmpeg).or_else(|| own(dir));
    // Android: the APK's own (android.rs); none can be downloaded and run there.
    #[cfg(target_os = "android")]
    return own.or_else(crate::android::ffmpeg);
    #[cfg(not(target_os = "android"))]
    // The system's only where MDM has no build of its own here (#2731).
    own.or_else(|| crate::system::without_own("ffmpeg", available()))
}

/// MDM's own install in `dir`.
fn own(dir: &Path) -> Option<Installed> {
    crate::autoupdate::current_in(&dir.join("ffmpeg"))
}

/// Install the build MDM's signed list names into `dir` unless the installed one is as new, the
/// zip downloaded with MDM's engine (`net`), counted into `progress`.
pub async fn install_latest(
    dir: &Path,
    net: &mdm_engine::Options,
    progress: Option<&crate::update::Progress>,
) -> Result<Installed, Error> {
    // The person's own copy: theirs to update (#51).
    if let Some(mine) = crate::chosen::chosen(dir, crate::chosen::Helper::Ffmpeg) {
        return Ok(mine);
    }
    install_with(dir, net, progress, None).await?;
    own(dir).ok_or_else(|| Error::Missing("ffmpeg after its install".into()))
}

/// [`install_latest`] for `autoupdate`: the build the list names, installed when it is newer than
/// the version in use and than `floor` (a version the person went back from), switched to now or
/// once the runs using ffmpeg end.
pub(crate) async fn install_with(
    dir: &Path,
    net: &mdm_engine::Options,
    progress: Option<&crate::update::Progress>,
    floor: Option<&str>,
) -> Result<Got, Error> {
    // No copy of MDM's own yet: the one that came with MDM, when it brings one (#2350), without
    // a download. The automatic check replaces it when the signed list names a newer one.
    if own(dir).is_none()
        && let Some(zip) = bundled_zip()
    {
        match place_from(
            dir,
            &zip,
            BUILT_WITH,
            (std::env::consts::OS, std::env::consts::ARCH),
        ) {
            Ok(Some(settled)) => {
                let (crate::autoupdate::Settled::Switched(i)
                | crate::autoupdate::Settled::Staged(i)) = &settled;
                return Ok(Got {
                    latest: i.version.clone(),
                    settled: Some(settled),
                });
            }
            Ok(None) => {}
            Err(e) => tracing::warn!(
                "the ffmpeg that came with MDM wasn't used ({e}): it is downloaded instead"
            ),
        }
    }
    let list = list_url();
    let source = Source {
        list: &list,
        signed: &crate::signed_by_mdm,
    };
    let system = (std::env::consts::OS, std::env::consts::ARCH);
    install_from(dir, net, progress, floor, &source, system).await
}

/// [`install_with`] from the list at `source`, for `system` (its OS and processor, as Rust names
/// them).
async fn install_from(
    dir: &Path,
    net: &mdm_engine::Options,
    progress: Option<&crate::update::Progress>,
    floor: Option<&str>,
    source: &Source<'_>,
    (os, arch): (&str, &str),
) -> Result<Got, Error> {
    let Some(own_build) = build_for(os, arch) else {
        return Err(Error::Missing(if cfg!(windows) {
            "ffmpeg build for this processor (choose your own ffmpeg in Helpers)".into()
        } else {
            "ffmpeg build for this system (install ffmpeg)".into()
        }));
    };
    let root = dir.join("ffmpeg");
    let _installing = crate::autoupdate::installing(&root, "ffmpeg")?;
    let list = checked_list(&root, net, source)
        .await
        .map_err(Error::FfmpegList)?;
    let build = list.build_for(os, arch).map_err(Error::FfmpegList)?;
    let version = build.version.clone();
    // Never the same again, never older, never at or below `floor`.
    if own(dir).is_some_and(|c| !newer(&version, &c.version))
        || floor.is_some_and(|f| !newer(&version, f))
    {
        return Ok(Got {
            latest: version,
            settled: None,
        });
    }
    // Already here (staged, or kept after going back): switched to, not downloaded again.
    if let Some(here) = crate::autoupdate::kept(&root, &version) {
        let settled = Some(crate::autoupdate::settle(&root, here)?);
        return Ok(Got {
            latest: version,
            settled,
        });
    }
    let exe = download_build(build, own_build, &root, &root, net, progress).await?;
    tracing::info!("ffmpeg {version} verified against MDM's signed list and installed");
    let settled = Some(crate::autoupdate::settle(
        &root,
        Installed {
            version: version.clone(),
            exe,
        },
    )?);
    Ok(Got {
        latest: version,
        settled,
    })
}

/// Download `build` (for `own_build`, `win64`) to a file in `root` (MDM's own build: about 7 MB;
/// BtbN's: 80), checked against the SHA-256 the list gives, and unpack it into
/// `into/<version>/`: its program.
async fn download_build(
    build: &Build,
    own_build: &str,
    root: &Path,
    into: &Path,
    net: &mdm_engine::Options,
    progress: Option<&crate::update::Progress>,
) -> Result<PathBuf, Error> {
    let version = &build.version;
    std::fs::create_dir_all(root)?;
    // Named by its checksum: one build's cut-off download resumes, never another's. A zip on
    // Windows, a tar.xz on Linux and macOS (only MDM's own builds come as one).
    let tar_xz = build.name.ends_with(".tar.xz");
    let kind = if tar_xz { "tar.xz" } else { "zip" };
    let zip_path = root.join(format!("ffmpeg-{}.{kind}", hex::encode(&build.sha256[..8])));
    match crate::fetch_verified(&build.url, &zip_path, build.sha256, net, progress).await {
        Err(Error::BadChecksum) => return Err(Error::FfmpegList(ListError::NotListed)),
        got => got?,
    }
    let exe = if own_build.starts_with("win") {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    let res = if tar_xz {
        unpack_tar_xz(&zip_path, into, version, exe)
    } else {
        unpack(&zip_path, into, version, &build.url)
    };
    let _ = std::fs::remove_file(&zip_path);
    res
}

/// The build of ffmpeg MDM's installer or zip brought ([`BUNDLED`], beside the program), if
/// there.
fn bundled_zip() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let zip = exe.parent()?.join(BUNDLED[0]).join(BUNDLED[1]);
    zip.is_file().then_some(zip)
}

/// At a start (#2350): where no ffmpeg is there to use (none chosen, none of MDM's own, none of the
/// system's), the build MDM's installer or zip brought ([`BUNDLED`]) is placed in the tools folder
/// `dir` as MDM's own copy, as a downloaded one is, after the same check: its SHA-256 must be the
/// one the list this MDM was built with gives. Returns it once placed. Nothing brought (Linux,
/// macOS, Android, a build made without it), or a build that fails its check, places nothing:
/// ffmpeg is then downloaded when first needed, as before. Makes file calls: off the window's
/// thread.
pub fn place_bundled(dir: &Path) -> Option<Installed> {
    let zip = bundled_zip()?;
    if !available() || installed(dir).is_some() {
        return None;
    }
    let system = (std::env::consts::OS, std::env::consts::ARCH);
    match place_from(dir, &zip, BUILT_WITH, system) {
        Ok(placed) => placed.map(
            |(crate::autoupdate::Settled::Switched(i) | crate::autoupdate::Settled::Staged(i))| i,
        ),
        Err(e) => {
            tracing::warn!(
                "the ffmpeg that came with MDM wasn't placed ({e}): it is downloaded when needed"
            );
            None
        }
    }
}

/// [`installed`], else the build MDM's installer or zip brought, placed now ([`place_bundled`]):
/// for what runs without the app's start (the command line). Makes file calls.
pub fn installed_or_bundled(dir: &Path) -> Option<Installed> {
    installed(dir).or_else(|| place_bundled(dir))
}

/// Place the build in `zip` into the tools folder `dir` as MDM's own copy for `system` (its OS and
/// processor, as Rust names them), when it is the build `list` names for it (its SHA-256) and
/// neither a copy the person chose nor one of MDM's own is there; switched to as a downloaded
/// build is ([`crate::autoupdate::settle`]: at once, or staged while a run uses ffmpeg). None: one
/// was there already.
fn place_from(
    dir: &Path,
    zip: &Path,
    list: &str,
    (os, arch): (&str, &str),
) -> Result<Option<crate::autoupdate::Settled>, Error> {
    if crate::chosen::chosen(dir, crate::chosen::Helper::Ffmpeg).is_some() {
        return Ok(None);
    }
    let root = dir.join("ffmpeg");
    std::fs::create_dir_all(&root)?;
    let _installing = crate::autoupdate::installing(&root, "ffmpeg")?;
    if own(dir).is_some() {
        return Ok(None);
    }
    let list = parse(list).map_err(Error::FfmpegList)?;
    let build = list.build_for(os, arch).map_err(Error::FfmpegList)?;
    let exe = unpack_brought(zip, build, &root)?;
    let version = build.version.clone();
    tracing::info!("ffmpeg {version} that came with MDM checked against its list: placed");
    let settled = crate::autoupdate::settle(&root, Installed { version, exe })?;
    Ok(Some(settled))
}

/// Unpack `zip` into `into/<version>/`, once it is `build` (its SHA-256): its program.
fn unpack_brought(zip: &Path, build: &Build, into: &Path) -> Result<PathBuf, Error> {
    if crate::sha256_of(zip)? != build.sha256 {
        return Err(Error::FfmpegList(ListError::NotListed));
    }
    if build.name.ends_with(".tar.xz") {
        let exe = if build.os == "windows" {
            "ffmpeg.exe"
        } else {
            "ffmpeg"
        };
        unpack_tar_xz(zip, into, &build.version, exe)
    } else {
        unpack(zip, into, &build.version, &build.url)
    }
}

// ---- Repair (#3540) ----------------------------------------------------------------------------

/// What came of an ffmpeg that failed a download ([`mend`]).
#[derive(Clone, Debug)]
pub enum Mended {
    /// Left as it is: it starts, or it isn't MDM's own copy (the person's or the system's is only
    /// reported), or what stops it isn't its files.
    Left,
    /// A fresh copy is in its place, and starts: the download may go on.
    Repaired,
    /// MDM installed it again and it can't start all the same (or no longer): no second time now.
    Again,
    /// It couldn't be installed again (why).
    Failed(std::sync::Arc<Error>),
}

/// The last repair here: of which program, when it ended, what came of it.
static LAST_REPAIR: std::sync::Mutex<Option<(PathBuf, std::time::Instant, Mended)>> =
    std::sync::Mutex::new(None);
/// One repair at a time in this copy of MDM; the install lock keeps other copies' apart.
static REPAIRING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// How long a repair waits for another install of ffmpeg under way (an update's, another copy of
/// MDM's repair) to end.
const REPAIR_WAITS: std::time::Duration = std::time::Duration::from_secs(120);

/// A build and the list it is checked against, for a repair to take as the one that came with MDM
/// ([`bring`], tests).
static BROUGHT: std::sync::RwLock<Option<(PathBuf, String)>> = std::sync::RwLock::new(None);

/// Tests only: a repair takes the build in this file, checked against this list, as the one that
/// came with MDM. Does nothing in a release build.
#[doc(hidden)]
pub fn bring(brought: Option<(PathBuf, String)>) {
    if cfg!(debug_assertions) {
        *BROUGHT.write().unwrap_or_else(|e| e.into_inner()) = brought;
    }
}

/// Where a repair takes its fresh copy from.
struct Fresh<'a> {
    /// The build that came with MDM, and the list that must name it.
    brought: Option<(PathBuf, String)>,
    /// Else the one MDM's signed list (`source`) names, downloaded this way.
    net: Option<&'a mdm_engine::Options>,
    source: Source<'a>,
    system: (&'a str, &'a str),
}

/// MDM's own ffmpeg `exe` (in the tools folder `dir`) failed a download whose run began at `began`:
/// when it can't start (a file of it missing, damaged or blocked), it is installed again (#3540),
/// in its place, so that every download under way goes on naming the right one, and asked to
/// start. The fresh copy is the one that came with MDM, where there is one no older than the
/// broken one, else a download; both are checked as a first install is. `again`: this download had
/// it repaired already.
///
/// - Never a copy the person chose, nor the system's: [`Mended::Left`]. Android's and a Flatpak's
///   come with the app or its runtime, which alone can mend them: left too.
/// - One repair for all the downloads it fails at once: the others wait, and get what came of it.
/// - Once in [`crate::autoupdate::HEAL_EVERY`]: when something takes the new copy away again (a
///   security program), that is said, and it isn't installed over and over.
///
/// `say` is told as a repair starts and ends, for the download's log. Runs programs and makes file
/// calls: for a download's own thread.
pub async fn mend(
    dir: &Path,
    exe: &Path,
    net: Option<&mdm_engine::Options>,
    began: std::time::Instant,
    again: bool,
    say: &(dyn Fn(String) + Sync),
) -> Mended {
    if !available() || crate::helpers_frozen() {
        return Mended::Left;
    }
    let for_tests = BROUGHT.read().unwrap_or_else(|e| e.into_inner()).clone();
    let list = list_url();
    let fresh = Fresh {
        brought: for_tests.or_else(|| Some((bundled_zip()?, BUILT_WITH.to_owned()))),
        net,
        source: Source {
            list: &list,
            signed: &crate::signed_by_mdm,
        },
        system: (std::env::consts::OS, std::env::consts::ARCH),
    };
    mend_with(dir, exe, &fresh, began, again, say).await
}

/// [`mend`] with a copy from `fresh`.
async fn mend_with(
    dir: &Path,
    exe: &Path,
    fresh: &Fresh<'_>,
    began: std::time::Instant,
    again: bool,
    say: &(dyn Fn(String) + Sync),
) -> Mended {
    if mine(dir, exe).is_none() {
        return Mended::Left;
    }
    let _one = REPAIRING.lock().await;
    let last = || LAST_REPAIR.lock().unwrap_or_else(|e| e.into_inner());
    // Repaired (or tried) for another download since this run began: that repair is this one's.
    let shared = last()
        .as_ref()
        .filter(|(of, ended, _)| of == exe && *ended >= began)
        .map(|(_, _, got)| got.clone());
    if let Some(got) = shared {
        return got;
    }
    let got = mend_alone(dir, exe, fresh, began, again, say)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!("MDM's own ffmpeg couldn't be installed again: {e}");
            Mended::Failed(std::sync::Arc::new(e))
        });
    if !matches!(got, Mended::Left) {
        *last() = Some((exe.to_owned(), std::time::Instant::now(), got.clone()));
    }
    got
}

/// MDM's own copy, when `exe` is it (its program may be gone) and the person chose no other.
fn mine(dir: &Path, exe: &Path) -> Option<Installed> {
    if crate::chosen::chosen(dir, crate::chosen::Helper::Ffmpeg).is_some() {
        return None;
    }
    let root = dir.join("ffmpeg");
    let current = std::fs::read(root.join("current.json")).ok()?;
    serde_json::from_slice::<Installed>(&current)
        .ok()
        .filter(|i| i.exe == exe && exe.starts_with(&root))
}

/// [`mend_with`]'s work, one at a time.
async fn mend_alone(
    dir: &Path,
    exe: &Path,
    fresh: &Fresh<'_>,
    began: std::time::Instant,
    again: bool,
    say: &(dyn Fn(String) + Sync),
) -> Result<Mended, Error> {
    use crate::autoupdate::{self as au, Tool};
    let root = dir.join("ffmpeg");
    let waits = std::time::Instant::now() + REPAIR_WAITS;
    let _installing = loop {
        match au::installing(&root, "ffmpeg") {
            Err(Error::Busy(_)) if std::time::Instant::now() < waits => {
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
            got => break got?,
        }
    };
    // As it is now: another copy of MDM may have mended or changed it meanwhile.
    let Some(current) = mine(dir, exe) else {
        return Ok(Mended::Left);
    };
    let repaired = au::read(dir).of(Tool::Ffmpeg).repaired;
    let now = au::unix_now();
    let why = match answers(exe) {
        Err(e) if e.broken => e.why,
        Err(_) => return Ok(Mended::Left),
        Ok(()) => {
            let since = now - began.elapsed().as_secs() as i64;
            return Ok(match repaired {
                Some(at) if at >= since => Mended::Repaired,
                _ => Mended::Left,
            });
        }
    };
    if again || repaired.is_some_and(|at| (0..au::HEAL_EVERY).contains(&(now - at))) {
        tracing::warn!("MDM's own ffmpeg can't start again after its repair: {why}");
        return Ok(Mended::Again);
    }
    tracing::warn!("MDM's own ffmpeg can't start ({why}): installing it again");
    say(format!(
        "MDM's own ffmpeg can't start ({why}): installing it again"
    ));
    // Unpacked beside it first (a folder that passes for no version), then file by file into its
    // place.
    let aside = root.join(".repair");
    let _ = std::fs::remove_dir_all(&aside);
    let placed = match fresh_copy(&current, &root, &aside, fresh).await {
        Ok((version, new)) => put_in_place(&new, exe).map(|()| version),
        Err(e) => Err(e),
    };
    let _ = std::fs::remove_dir_all(&aside);
    let version = placed?;
    if version != current.version {
        let now = Installed {
            version: version.clone(),
            exe: exe.to_owned(),
        };
        let json = serde_json::to_vec_pretty(&now).map_err(std::io::Error::other)?;
        craft_atomic::atomic_write(&root.join("current.json"), &json)?;
    }
    au::change(dir, |s| {
        let t = s.tools.entry(Tool::Ffmpeg.name().to_owned()).or_default();
        t.repaired = Some(au::unix_now());
    });
    Ok(match answers(exe) {
        Ok(()) => {
            tracing::info!("MDM's own ffmpeg {version} installed again: it starts");
            say(format!("ffmpeg {version} is installed again"));
            Mended::Repaired
        }
        Err(e) => {
            tracing::warn!("MDM's own ffmpeg {version} installed again can't start: {e}");
            Mended::Again
        }
    })
}

/// Whether `exe` answers `-version`, as yt-dlp asks it. One just written may be held for a moment
/// by another program starting then (Linux): asked again, for 2 s at most.
fn answers(exe: &Path) -> Result<(), crate::proc::NoStart> {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        match crate::proc::starts(exe, "-version", std::time::Duration::from_secs(20)) {
            Err(e) if e.busy && std::time::Instant::now() < until => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            got => return got,
        }
    }
}

/// A checked copy of ffmpeg no older than `current`, unpacked into `aside/<version>/`: its version
/// and its program. The one that came with MDM, else the one MDM's signed list names.
async fn fresh_copy(
    current: &Installed,
    root: &Path,
    aside: &Path,
    fresh: &Fresh<'_>,
) -> Result<(String, PathBuf), Error> {
    let (os, arch) = fresh.system;
    // Never an older one in its place: an update to the version the folder is named after would
    // then be unpacked over the copy in use.
    let older = |version: &str| newer(&current.version, version);
    if let Some((zip, list)) = &fresh.brought {
        let list = parse(list).map_err(Error::FfmpegList)?;
        let build = list.build_for(os, arch).map_err(Error::FfmpegList)?;
        if !older(&build.version) {
            match unpack_brought(zip, build, aside) {
                Ok(exe) => {
                    tracing::info!("ffmpeg {} that came with MDM is used again", build.version);
                    return Ok((build.version.clone(), exe));
                }
                Err(e) => tracing::warn!(
                    "the ffmpeg that came with MDM wasn't used ({e}): it is downloaded instead"
                ),
            }
        }
    }
    let missing = || Error::Missing("ffmpeg build to install again".into());
    let (Some(net), Some(own_build)) = (fresh.net, build_for(os, arch)) else {
        return Err(missing());
    };
    let list = checked_list(root, net, &fresh.source)
        .await
        .map_err(Error::FfmpegList)?;
    let build = list.build_for(os, arch).map_err(Error::FfmpegList)?;
    if older(&build.version) {
        return Err(missing());
    }
    let exe = download_build(build, own_build, root, aside, net, None).await?;
    tracing::info!("ffmpeg {} downloaded again", build.version);
    Ok((build.version.clone(), exe))
}

/// Move the files of the build whose program is `new` over those of the one whose program is
/// `exe`, the program itself last.
fn put_in_place(new: &Path, exe: &Path) -> Result<(), Error> {
    let folder_of = |p: &Path| p.parent().map(Path::to_owned).unwrap_or_default();
    let (from, to) = (folder_of(new), folder_of(exe));
    std::fs::create_dir_all(&to)?;
    let mut files: Vec<PathBuf> = std::fs::read_dir(&from)?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    files.sort_by_key(|f| f == new);
    for f in files {
        let name = f.file_name().unwrap_or_default();
        // A security program may hold a file just written for a moment.
        crate::video::retrying(|| std::fs::rename(&f, to.join(name)))?;
    }
    Ok(())
}

/// `root/<version>/`, the folder a build is unpacked into, made; a version that isn't a plain
/// folder name is refused.
fn version_folder(root: &Path, version: &str) -> Result<PathBuf, Error> {
    if version.is_empty() || version.contains(['/', '\\', ':']) || version.starts_with('.') {
        return Err(Error::BadRelease(format!("version {version:?}")));
    }
    let folder = root.join(version);
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// Unpack a tar.xz's `bin/` (Linux's and macOS's builds: `ffmpeg`, `ffprobe`, their licences)
/// into `root/<version>/`: plain files directly in a `bin` folder, by their own name (nothing can
/// climb out, no link is followed); the programs made runnable. `exe`: the program that must be
/// there (`ffmpeg`).
fn unpack_tar_xz(archive: &Path, root: &Path, version: &str, exe: &str) -> Result<PathBuf, Error> {
    let folder = version_folder(root, version)?;
    // The whole archive is decompressed in memory: MDM's own builds are about 50 MB unpacked.
    let mut tar_bytes = Vec::new();
    lzma_rs::xz_decompress(
        &mut std::io::BufReader::new(std::fs::File::open(archive)?),
        &mut tar_bytes,
    )
    .map_err(|e| Error::BadRelease(format!("xz: {e}")))?;
    let mut tar = tar::Archive::new(std::io::Cursor::new(tar_bytes));
    for entry in tar.entries()? {
        let mut entry = entry?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path()?.into_owned();
        let plain = path
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)));
        let in_bin = path
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|p| p == "bin");
        let Some(name) = path.file_name().map(|n| n.to_owned()) else {
            continue;
        };
        if !plain || !in_bin {
            continue;
        }
        let dest = folder.join(&name);
        let mut out = std::fs::File::create(&dest)?;
        std::io::copy(&mut entry, &mut out)?;
        drop(out);
        // ffmpeg and ffprobe (the archive marks them so), runnable by their owner and others.
        #[cfg(unix)]
        if entry.header().mode().is_ok_and(|m| m & 0o111 != 0) {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755))?;
        }
    }
    let exe = folder.join(exe);
    if !exe.is_file() {
        return Err(Error::Missing("ffmpeg in the build".into()));
    }
    Ok(exe)
}

/// Unpack the zip's `bin/` (ffmpeg.exe, ffprobe.exe and their DLLs) into `root/<version>/`.
fn unpack(zip_path: &Path, root: &Path, version: &str, from: &str) -> Result<PathBuf, Error> {
    let folder = version_folder(root, version)?;
    let mut zip = zip::ZipArchive::new(std::fs::File::open(zip_path)?)
        .map_err(|e| Error::BadRelease(e.to_string()))?;
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| Error::BadRelease(e.to_string()))?;
        // Only plain files directly in a `bin` folder, by their own name (nothing can climb out).
        let Some(path) = entry.enclosed_name() else {
            continue;
        };
        let in_bin = path
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|p| p == "bin");
        let Some(name) = path.file_name().map(|n| n.to_owned()) else {
            continue;
        };
        if !entry.is_file() || !in_bin {
            continue;
        }
        let dest = folder.join(&name);
        let mut out = std::fs::File::create(&dest)?;
        std::io::copy(&mut entry, &mut out)?;
        if Path::new(&name).extension().is_some_and(|e| e == "exe") {
            mark_downloaded(&dest, from);
        }
    }
    let exe = folder.join("ffmpeg.exe");
    if !exe.is_file() {
        return Err(Error::Missing("ffmpeg.exe in the build".into()));
    }
    Ok(exe)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(name: &str) -> Option<&str> {
        stable_line(name, "win64")
    }

    #[test]
    fn picks_stable_lgpl_shared_builds_only() {
        assert_eq!(
            line("ffmpeg-n9.0-latest-win64-lgpl-shared-9.0.zip"),
            Some("9.0")
        );
        assert_eq!(line("ffmpeg-n9.0-latest-win64-lgpl-9.0.zip"), None);
        assert_eq!(line("ffmpeg-master-latest-win64-lgpl-shared.zip"), None);
        assert_eq!(line("ffmpeg-n9.0-latest-win64-gpl-shared-9.0.zip"), None);
        assert_eq!(line("ffmpeg-n8.1-latest-win64-lgpl-shared-9.0.zip"), None);
        // A dated build's names (what GitHub calls "latest" while BtbN remakes its own).
        assert_eq!(
            line("ffmpeg-n9.0.2-47-gb204e94e90-win64-lgpl-shared-9.0.zip"),
            Some("9.0")
        );
        assert_eq!(
            line("ffmpeg-n8.1.3-34-ga35157abb9-win64-lgpl-shared-8.1.zip"),
            Some("8.1")
        );
        for other in [
            "ffmpeg-N-128406-g1fe6854fd9-win64-lgpl-shared.zip",
            "ffmpeg-n9.0.2-47-gb204e94e90-win64-lgpl-9.0.zip",
            "ffmpeg-n9.0.2-47-gb204e94e90-win64-gpl-shared-9.0.zip",
            "ffmpeg-n9.0.2-47-gb204e94e90-linux64-lgpl-shared-9.0.tar.xz",
            "ffmpeg-n8.1.3-34-ga35157abb9-win64-lgpl-shared-9.0.zip",
            "ffmpeg-n9.0.2-x-gzz-win64-lgpl-shared-9.0.zip",
            // Windows on ARM's: not x64's.
            "ffmpeg-n9.0-latest-winarm64-lgpl-shared-9.0.zip",
        ] {
            assert_eq!(line(other), None, "{other}");
        }
    }

    #[test]
    fn unpacks_only_bin_files() {
        let dir = tempfile::tempdir().unwrap();
        let zip_path = dir.path().join("b.zip");
        {
            use std::io::Write;
            let mut w = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            for (name, data) in [
                ("ffmpeg-n9.0/bin/ffmpeg.exe", "exe"),
                ("ffmpeg-n9.0/bin/avcodec-62.dll", "dll"),
                ("ffmpeg-n9.0/doc/readme.txt", "doc"),
                ("ffmpeg-n9.0/LICENSE.txt", "lic"),
            ] {
                w.start_file(name, opts).unwrap();
                w.write_all(data.as_bytes()).unwrap();
            }
            w.finish().unwrap();
        }
        let exe = unpack(&zip_path, dir.path(), "9.0.20261028", "https://x/").unwrap();
        let folder = exe.parent().unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "exe");
        assert!(folder.join("avcodec-62.dll").is_file());
        assert!(!folder.join("readme.txt").exists());
        assert!(!folder.join("LICENSE.txt").exists());
    }

    /// Each processor takes BtbN's build for it, never another's: x64's on x64, ARM64's on
    /// Windows on ARM; 32-bit Windows (BtbN builds none for it) only MDM's own, other systems
    /// none.
    #[test]
    fn each_processor_takes_its_own_build() {
        assert_eq!(build_for("windows", "x86_64"), Some("win64"));
        assert_eq!(build_for("windows", "aarch64"), Some("winarm64"));
        assert_eq!(build_for("windows", "x86"), Some("win32"));
        // MDM's own for Linux and macOS (#2737); none for another system.
        assert_eq!(build_for("linux", "x86_64"), Some("linux-x86_64"));
        assert_eq!(build_for("linux", "aarch64"), Some("linux-aarch64"));
        assert_eq!(build_for("macos", "x86_64"), Some("macos-x86_64"));
        assert_eq!(build_for("macos", "aarch64"), Some("macos-arm64"));
        assert_eq!(build_for("freebsd", "x86_64"), None);
        assert_eq!(build_for("linux", "riscv64"), None);
        let flatpak = Path::new("/.flatpak-info").is_file();
        assert_eq!(available(), build().is_some() && !flatpak);
        assert_eq!(
            stable_line(
                "ffmpeg-n9.0.2-57-gd838f9f9ae-winarm64-lgpl-shared-9.0.zip",
                "winarm64"
            ),
            Some("9.0")
        );
        // The list's build for each processor is that processor's.
        let list = parse(&list_text(
            1,
            &[
                (
                    "x86_64",
                    &[1; 32],
                    "https://x/ffmpeg-n9.0.2-1-gabc-win64-lgpl-shared-9.0.zip",
                ),
                (
                    "aarch64",
                    &[2; 32],
                    "https://x/ffmpeg-n9.0.2-1-gabc-win64-lgpl-shared-9.0.zip",
                ),
            ],
        ))
        .unwrap();
        assert_eq!(list.build_for("windows", "x86_64").unwrap().sha256, [1; 32]);
        // x64's file named as ARM64's build: refused.
        assert!(matches!(
            list.build_for("windows", "aarch64"),
            Err(ListError::Unreadable(_))
        ));
        assert!(matches!(
            list.build_for("windows", "x86"),
            Err(ListError::NoBuild(_))
        ));
    }

    /// MDM's own build (#2316) is taken before BtbN's for its processor, named as that
    /// processor's and versioned as its name says; a processor it names none for keeps BtbN's,
    /// and 32-bit Windows, which BtbN builds none for, has MDM's. A line of it that isn't as it
    /// should be makes the list unreadable (an MDM from before #2316 passes over these lines).
    #[test]
    fn takes_mdms_own_build_first() {
        let v = |name: &str, build: &str| own_version(name, build);
        assert_eq!(
            v("mdm-ffmpeg-9.1-20261203-win64.zip", "win64").as_deref(),
            Some("9.1.20261203")
        );
        assert_eq!(
            v("mdm-ffmpeg-9.0.3-20261203-win32.zip", "win32").as_deref(),
            Some("9.0.20261203")
        );
        for other in [
            "mdm-ffmpeg-9.1-20261203-win32.zip",
            "mdm-ffmpeg-9.1-20261203-winarm64.zip",
            "mdm-ffmpeg-9.1-2026120-win64.zip",
            "mdm-ffmpeg-9-20261203-win64.zip",
            "mdm-ffmpeg-9.x-20261203-win64.zip",
            "mdm-ffmpeg-9.1.2.3-20261203-win64.zip",
            "ffmpeg-9.1-20261203-win64.zip",
            "mdm-ffmpeg-9.1-20261203-win64.7z",
            "mdm-ffmpeg-9.1-20261203-win64.tar.xz",
        ] {
            assert_eq!(v(other, "win64"), None, "{other}");
        }
        // Linux's and macOS's come as a tar.xz (#2737), versioned alike.
        assert_eq!(
            v(
                "mdm-ffmpeg-9.1-20261207-linux-x86_64.tar.xz",
                "linux-x86_64"
            )
            .as_deref(),
            Some("9.1.20261207")
        );
        assert_eq!(
            v("mdm-ffmpeg-9.1-20261207-macos-arm64.tar.xz", "macos-arm64").as_deref(),
            Some("9.1.20261207")
        );
        for (other, build) in [
            ("mdm-ffmpeg-9.1-20261207-linux-x86_64.zip", "linux-x86_64"),
            (
                "mdm-ffmpeg-9.1-20261207-linux-aarch64.tar.xz",
                "linux-x86_64",
            ),
            ("mdm-ffmpeg-9.1-20261207-macos-x86_64.tar.xz", "macos-arm64"),
            (
                "mdm-ffmpeg-9.1-20261207-linux-x86_64.tar.gz",
                "linux-x86_64",
            ),
        ] {
            assert_eq!(v(other, build), None, "{other}");
        }
        let btbn = list_text(
            1,
            &[
                (
                    "x86_64",
                    &[1; 32],
                    "https://x/ffmpeg-n9.0.2-1-gabc-win64-lgpl-shared-9.0.zip",
                ),
                (
                    "aarch64",
                    &[2; 32],
                    "https://x/ffmpeg-n9.0.2-1-gabc-winarm64-lgpl-shared-9.0.zip",
                ),
            ],
        );
        let sum = hex::encode([3; 32]);
        let own = |arch: &str, version: &str, name: &str| {
            format!("own windows {arch} {version} {sum} https://x/v1/{name}\n")
        };
        let list = parse(&format!(
            "{btbn}{}{}",
            own(
                "x86_64",
                "9.1.20261203",
                "mdm-ffmpeg-9.1-20261203-win64.zip"
            ),
            own("x86", "9.1.20261203", "mdm-ffmpeg-9.1-20261203-win32.zip")
        ))
        .unwrap();
        let x64 = list.build_for("windows", "x86_64").unwrap();
        assert_eq!(
            (x64.name.as_str(), x64.sha256),
            ("mdm-ffmpeg-9.1-20261203-win64.zip", [3; 32])
        );
        assert_eq!(
            list.build_for("windows", "x86").unwrap().version,
            "9.1.20261203"
        );
        // No own build for ARM64 in this list: BtbN's.
        assert_eq!(
            list.build_for("windows", "aarch64").unwrap().sha256,
            [2; 32]
        );
        // Another processor's file, or a version its name doesn't give: refused, never BtbN's
        // in its place.
        for bad in [
            own(
                "x86_64",
                "9.1.20261203",
                "mdm-ffmpeg-9.1-20261203-winarm64.zip",
            ),
            own(
                "x86_64",
                "9.1.20261204",
                "mdm-ffmpeg-9.1-20261203-win64.zip",
            ),
            own(
                "x86_64",
                "9.1.20261203",
                "ffmpeg-n9.1-latest-win64-lgpl-shared-9.1.zip",
            ),
        ] {
            let list = parse(&format!("{btbn}{bad}")).unwrap();
            assert!(
                matches!(
                    list.build_for("windows", "x86_64"),
                    Err(ListError::Unreadable(_))
                ),
                "{bad}"
            );
        }
        for bad in [
            format!("{btbn}own windows x86_64 9.1.20261203 {sum}\n"),
            format!(
                "{btbn}{}",
                own("x86_64", "9.x.1", "mdm-ffmpeg-9.1-20261203-win64.zip")
            ),
            format!(
                "{btbn}{}{}",
                own("x86", "9.1.1", "a.zip"),
                own("x86", "9.1.1", "b.zip")
            ),
        ] {
            assert!(
                matches!(parse(&bad), Err(ListError::Unreadable(_))),
                "{bad}"
            );
        }
    }

    /// A list naming a build for each of `builds` (processor, SHA-256, address), Windows', version
    /// 9.0.20261031, with this sequence number.
    fn list_text(sequence: u64, builds: &[(&str, &[u8; 32], &str)]) -> String {
        let mut text = format!("# A test list\n{FORMAT}\nsequence {sequence}\n");
        for (arch, sum, url) in builds {
            text += &format!(
                "build windows {arch} 9.0.20261031 {} {url}\n",
                hex::encode(sum)
            );
        }
        text
    }

    /// The list release.yml signs and publishes with each release reads; names MDM's own build
    /// for each processor MDM installs ffmpeg on, from a release of anefzaoui/mdm-ffmpeg (#2733);
    /// and keeps, for MDMs from before their own, an LGPL shared build from a dated release of
    /// BtbN's (whose files stay; its `latest` release's change each day), at an address of GitHub's.
    #[test]
    fn the_list_a_release_publishes_reads() {
        let list = parse(include_str!("../../../tools/release/ffmpeg-builds.txt")).unwrap();
        assert!(list.sequence > 0);
        let release = |build: &Build| {
            let (repo, tag) = build
                .url
                .strip_prefix("https://github.com/")
                .and_then(|rest| rest.strip_suffix(&format!("/{}", build.name)))
                .and_then(|rest| rest.split_once("/releases/download/"))
                .unwrap();
            (repo.to_owned(), tag.to_owned())
        };
        for arch in ["x86_64", "aarch64", "x86"] {
            let build = list.build_for("windows", arch).unwrap();
            assert!(list.own.contains(build), "{arch}: not MDM's own");
            let (repo, tag) = release(build);
            assert_eq!(repo, "anefzaoui/mdm-ffmpeg");
            assert_eq!(
                build.name,
                format!(
                    "mdm-ffmpeg-{tag}-{}.zip",
                    build_for("windows", arch).unwrap()
                )
            );
        }
        for arch in ["x86_64", "aarch64"] {
            let build = list
                .builds
                .iter()
                .find(|b| b.os == "windows" && b.arch == arch)
                .unwrap();
            let (repo, tag) = release(build);
            assert!(repo.ends_with("/FFmpeg-Builds"), "{repo}");
            assert!(tag.starts_with("autobuild-"), "{tag}");
        }
    }

    /// What isn't a list of this format, or a line of it that isn't as it should be, is
    /// refused whole; comments, blank lines and lines of a kind a later MDM adds are passed over.
    #[test]
    fn lists_that_cant_be_read() {
        let good = list_text(7, &[("x86_64", &[1; 32], "https://x/a.zip")]);
        let list = parse(&format!("{good}\n# note\nsigned-by someone\n")).unwrap();
        assert_eq!(list.sequence, 7);
        assert_eq!(list.builds[0].name, "a.zip");
        let sum = hex::encode([1; 32]);
        for bad in [
            String::new(),
            "mdm-ffmpeg-builds 2\nsequence 1\n".into(),
            format!("sequence 1\n{FORMAT}\n"),
            format!("{FORMAT}\n"),
            format!("{FORMAT}\nsequence x\n"),
            format!("{FORMAT}\nsequence -1\n"),
            format!("{FORMAT}\nsequence 1\nsequence 2\n"),
            format!("{FORMAT}\nsequence 1\nbuild windows x86_64 9.0.1 {sum}\n"),
            format!("{FORMAT}\nsequence 1\nbuild windows x86_64 9.0.x {sum} https://x/a.zip\n"),
            format!("{FORMAT}\nsequence 1\nbuild windows x86_64 ../9 {sum} https://x/a.zip\n"),
            format!(
                "{FORMAT}\nsequence 1\nbuild windows x86_64 9.0.1 {} https://x/a.zip\n",
                &sum[2..]
            ),
            format!("{FORMAT}\nsequence 1\nbuild windows x86_64 9.0.1 {sum} file:///C:/a.zip\n"),
            format!("{FORMAT}\nsequence 1\nbuild windows x86_64 9.0.1 {sum} https://x/\n"),
            format!(
                "{FORMAT}\nsequence 1\nbuild windows x86_64 9.0.1 {sum} https://x/a.zip\nbuild windows x86_64 9.0.1 {sum} https://x/b.zip\n"
            ),
        ] {
            assert!(
                matches!(parse(&bad), Err(ListError::Unreadable(_))),
                "{bad:?}"
            );
        }
    }

    /// A zip of BtbN's layout holding `exe` as its ffmpeg.exe.
    fn zip_of(path: &Path, exe: &str) {
        use std::io::Write;
        let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        for (name, data) in [
            ("ffmpeg-n9.0/bin/ffmpeg.exe", exe),
            ("ffmpeg-n9.0/bin/avcodec-62.dll", "dll"),
            ("ffmpeg-n9.0/LICENSE.txt", "lic"),
        ] {
            w.start_file(name, opts).unwrap();
            w.write_all(data.as_bytes()).unwrap();
        }
        w.finish().unwrap();
    }

    /// MDM's own build end to end (#2316): the list's `own` line for 32-bit Windows, which BtbN
    /// builds none for, is installed under the version its name gives.
    #[tokio::test]
    async fn installs_mdms_own_build() {
        let files = tempfile::tempdir().unwrap();
        let f = files.path();
        let name = "mdm-ffmpeg-9.1-20261203-win32.zip";
        zip_of(&f.join(name), "MDM's own build");
        let lab = mdm_labserver::LabServer::start(mdm_labserver::Config {
            files: Some(f.to_owned()),
            ..Default::default()
        })
        .await
        .unwrap();
        let key = crate::openpgp::TestKey::new();
        let public = key.public_armored();
        let signed = move |data: &[u8], sig: &[u8]| crate::signed_by(&public, data, sig);
        let sum: [u8; 32] =
            <sha2::Sha256 as sha2::Digest>::digest(std::fs::read(f.join(name)).unwrap()).into();
        let text = format!(
            "{FORMAT}\nsequence 3\nown windows x86 9.1.20261203 {} {}\n",
            hex::encode(sum),
            lab.url(&format!("/files/{name}"))
        );
        std::fs::write(f.join("list.txt"), &text).unwrap();
        std::fs::write(f.join("list.txt.sig"), key.sign(text.as_bytes())).unwrap();
        let tools = tempfile::tempdir().unwrap();
        let d = tools.path();
        let got = install(d, &lab.url("/files/list.txt"), "x86", &signed)
            .await
            .unwrap();
        assert_eq!(got.latest, "9.1.20261203");
        let now = own(d).unwrap();
        assert_eq!(now.version, "9.1.20261203");
        assert_eq!(
            std::fs::read_to_string(&now.exe).unwrap(),
            "MDM's own build"
        );
    }

    /// A tar.xz at `path` holding `files` (path, contents, mode), as mdm-ffmpeg makes Linux's and
    /// macOS's builds.
    fn tar_xz_of(path: &Path, files: &[(&str, &str, u32)]) {
        let mut tar = tar::Builder::new(Vec::new());
        for (name, data, mode) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(*mode);
            header.set_entry_type(tar::EntryType::Regular);
            header.set_cksum();
            tar.append_data(&mut header, name, data.as_bytes()).unwrap();
        }
        let raw = tar.into_inner().unwrap();
        let mut xz = Vec::new();
        lzma_rs::xz_compress(&mut std::io::Cursor::new(raw), &mut xz).unwrap();
        std::fs::write(path, xz).unwrap();
    }

    /// Linux's and macOS's builds (#2737): only the plain files of a `bin` folder come out of the
    /// tar.xz, ffmpeg and ffprobe runnable (on Linux and macOS); one without ffmpeg is refused.
    #[test]
    fn unpacks_a_tar_xz_bin_only() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("b.tar.xz");
        let top = "mdm-ffmpeg-9.1-20261207-linux-x86_64";
        tar_xz_of(
            &archive,
            &[
                (&format!("{top}/bin/ffmpeg"), "ffmpeg", 0o755),
                (&format!("{top}/bin/ffprobe"), "ffprobe", 0o755),
                (&format!("{top}/bin/LICENSE-ffmpeg.txt"), "lic", 0o644),
                (&format!("{top}/README.txt"), "readme", 0o644),
                (&format!("{top}/doc/notes.txt"), "no", 0o644),
            ],
        );
        let root = dir.path().join("ffmpeg");
        let exe = unpack_tar_xz(&archive, &root, "9.1.20261207", "ffmpeg").unwrap();
        assert_eq!(exe, root.join("9.1.20261207").join("ffmpeg"));
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "ffmpeg");
        let folder = exe.parent().unwrap();
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["LICENSE-ffmpeg.txt", "ffmpeg", "ffprobe"]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = |n: &str| folder.join(n).metadata().unwrap().permissions().mode() & 0o777;
            assert_eq!(mode("ffmpeg"), 0o755);
            assert_eq!(mode("ffprobe"), 0o755);
            assert_eq!(mode("LICENSE-ffmpeg.txt") & 0o111, 0);
        }
        // No ffmpeg in it: refused.
        let empty = dir.path().join("e.tar.xz");
        tar_xz_of(&empty, &[(&format!("{top}/bin/ffprobe"), "ffprobe", 0o755)]);
        assert!(unpack_tar_xz(&empty, &root, "9.1.20261208", "ffmpeg").is_err());
        // Not an xz: refused.
        std::fs::write(&empty, b"not xz").unwrap();
        assert!(unpack_tar_xz(&empty, &root, "9.1.20261209", "ffmpeg").is_err());
    }

    /// MDM's own build for Linux and macOS end to end (#2737): the list's `own` line for the
    /// system is installed from its tar.xz, its SHA-256 checked, under the version its name gives,
    /// `ffmpeg` (no `.exe`) the program; a list naming only Windows' builds names none here.
    #[tokio::test]
    async fn installs_mdms_own_build_on_linux_and_macos() {
        let files = tempfile::tempdir().unwrap();
        let f = files.path();
        let lab = mdm_labserver::LabServer::start(mdm_labserver::Config {
            files: Some(f.to_owned()),
            ..Default::default()
        })
        .await
        .unwrap();
        let key = crate::openpgp::TestKey::new();
        let public = key.public_armored();
        let signed = move |data: &[u8], sig: &[u8]| crate::signed_by(&public, data, sig);
        for (os, arch, build) in [
            ("linux", "x86_64", "linux-x86_64"),
            ("linux", "aarch64", "linux-aarch64"),
            ("macos", "x86_64", "macos-x86_64"),
            ("macos", "aarch64", "macos-arm64"),
        ] {
            let name = format!("mdm-ffmpeg-9.1-20261207-{build}.tar.xz");
            let top = name.trim_end_matches(".tar.xz");
            tar_xz_of(
                &f.join(&name),
                &[
                    (&format!("{top}/bin/ffmpeg"), build, 0o755),
                    (&format!("{top}/bin/ffprobe"), "ffprobe", 0o755),
                ],
            );
            let sum: [u8; 32] =
                <sha2::Sha256 as sha2::Digest>::digest(std::fs::read(f.join(&name)).unwrap())
                    .into();
            let text = format!(
                "{FORMAT}\nsequence 4\nown windows x86 9.1.20261207 {} {}\nown {os} {arch} 9.1.20261207 {} {}\n",
                hex::encode([1; 32]),
                lab.url("/files/mdm-ffmpeg-9.1-20261207-win32.zip"),
                hex::encode(sum),
                lab.url(&format!("/files/{name}"))
            );
            let list = format!("list-{build}.txt");
            std::fs::write(f.join(&list), &text).unwrap();
            std::fs::write(f.join(format!("{list}.sig")), key.sign(text.as_bytes())).unwrap();
            let tools = tempfile::tempdir().unwrap();
            let d = tools.path();
            let net = crate::net(mdm_engine::Proxy::None);
            let url = lab.url(&format!("/files/{list}"));
            let source = Source {
                list: &url,
                signed: &signed,
            };
            let got = install_from(d, &net, None, None, &source, (os, arch))
                .await
                .unwrap();
            assert_eq!(got.latest, "9.1.20261207", "{build}");
            let now = own(d).unwrap();
            assert_eq!(now.exe.file_name().unwrap(), "ffmpeg", "{build}");
            assert_eq!(std::fs::read_to_string(&now.exe).unwrap(), build);
            // The download isn't kept.
            let left: Vec<_> = std::fs::read_dir(d.join("ffmpeg"))
                .unwrap()
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().ends_with(".tar.xz"))
                .collect();
            assert!(left.is_empty(), "{left:?}");
        }
        // A list naming Windows' builds only: none for Linux.
        let text = format!(
            "{FORMAT}\nsequence 5\nown windows x86 9.1.20261207 {} https://x/mdm-ffmpeg-9.1-20261207-win32.zip\n",
            hex::encode([1; 32])
        );
        std::fs::write(f.join("win.txt"), &text).unwrap();
        std::fs::write(f.join("win.txt.sig"), key.sign(text.as_bytes())).unwrap();
        let tools = tempfile::tempdir().unwrap();
        let net = crate::net(mdm_engine::Proxy::None);
        let url = lab.url("/files/win.txt");
        let source = Source {
            list: &url,
            signed: &signed,
        };
        let err = install_from(tools.path(), &net, None, None, &source, ("linux", "x86_64")).await;
        assert!(
            matches!(err, Err(Error::FfmpegList(ListError::NoBuild(_)))),
            "{err:?}"
        );
    }

    /// [`install_from`] for Windows on `arch`, from the list at `list` checked with `signed`.
    async fn install(
        dir: &Path,
        list: &str,
        arch: &str,
        signed: &(dyn Fn(&[u8], &[u8]) -> bool + Sync),
    ) -> Result<Got, Error> {
        let net = crate::net(mdm_engine::Proxy::None);
        let source = Source { list, signed };
        install_from(dir, &net, None, None, &source, ("windows", arch)).await
    }

    /// End to end against a lab server: a list signed by a key made here (as MDM's release key
    /// signs the real one) and a zip it names are installed; a zip that isn't the one the list
    /// names, a list signed by another key, an older list than one already seen and no list at
    /// all are refused, and nothing of them is installed.
    #[tokio::test]
    async fn installs_only_a_build_a_signed_list_names() {
        let sum = |data: &[u8]| -> [u8; 32] { <sha2::Sha256 as sha2::Digest>::digest(data).into() };
        let files = tempfile::tempdir().unwrap();
        let f = files.path();
        let x64 = "ffmpeg-n9.0.2-39-g7adfbe40dc-win64-lgpl-shared-9.0.zip";
        let arm = "ffmpeg-n9.0.2-39-g7adfbe40dc-winarm64-lgpl-shared-9.0.zip";
        zip_of(&f.join(x64), "the checked build");
        zip_of(&f.join(arm), "a build nobody checked");
        let lab = mdm_labserver::LabServer::start(mdm_labserver::Config {
            files: Some(f.to_owned()),
            ..Default::default()
        })
        .await
        .unwrap();
        let key = crate::openpgp::TestKey::new();
        let other = crate::openpgp::TestKey::new();
        let public = key.public_armored();
        let signed = move |data: &[u8], sig: &[u8]| crate::signed_by(&public, data, sig);
        // `name` and its signature by `by`.
        let publish = |name: &str, text: &str, by: &crate::openpgp::TestKey| {
            std::fs::write(f.join(name), text).unwrap();
            std::fs::write(f.join(format!("{name}.sig")), by.sign(text.as_bytes())).unwrap();
            lab.url(&format!("/files/{name}"))
        };
        let x64_sum = sum(&std::fs::read(f.join(x64)).unwrap());
        // The ARM64 line names another zip's SHA-256 than the one served.
        let good = list_text(
            5,
            &[
                ("x86_64", &x64_sum, &lab.url(&format!("/files/{x64}"))),
                ("aarch64", &[7; 32], &lab.url(&format!("/files/{arm}"))),
            ],
        );

        // Accepted: the list's signature is the key's, and the zip is the one it names.
        let tools = tempfile::tempdir().unwrap();
        let d = tools.path();
        let list = publish("good.txt", &good, &key);
        let got = install(d, &list, "x86_64", &signed).await.unwrap();
        assert_eq!(got.latest, "9.0.20261031");
        assert!(got.settled.is_some());
        let now = own(d).unwrap();
        assert_eq!(now.version, "9.0.20261031");
        assert_eq!(
            std::fs::read_to_string(&now.exe).unwrap(),
            "the checked build"
        );
        assert_eq!(seen(&d.join("ffmpeg")), 5);
        // The same list again: nothing new to install.
        let again = install(d, &list, "x86_64", &signed).await.unwrap();
        assert!(again.settled.is_none());

        // A zip that isn't the one the list names: refused, and not kept.
        let arm_tools = tempfile::tempdir().unwrap();
        let err = install(arm_tools.path(), &list, "aarch64", &signed).await;
        assert!(
            matches!(err, Err(Error::FfmpegList(ListError::NotListed))),
            "{err:?}"
        );
        assert!(own(arm_tools.path()).is_none());
        let zips: Vec<_> = std::fs::read_dir(arm_tools.path().join("ffmpeg"))
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".zip"))
            .collect();
        assert!(zips.is_empty(), "{zips:?}");

        // Signed by another key: refused, wherever it came from.
        let fresh = tempfile::tempdir().unwrap();
        let forged = publish("forged.txt", &good, &other);
        let err = install(fresh.path(), &forged, "x86_64", &signed).await;
        assert!(
            matches!(err, Err(Error::FfmpegList(ListError::Unsigned))),
            "{err:?}"
        );
        // A signature of another text: refused too.
        std::fs::write(
            f.join("forged.txt"),
            good.replace("sequence 5", "sequence 9"),
        )
        .unwrap();
        std::fs::write(f.join("forged.txt.sig"), key.sign(good.as_bytes())).unwrap();
        let err = install(fresh.path(), &forged, "x86_64", &signed).await;
        assert!(
            matches!(err, Err(Error::FfmpegList(ListError::Unsigned))),
            "{err:?}"
        );
        assert!(own(fresh.path()).is_none());

        // Older than the list seen before (5): refused, though signed.
        let old = publish("old.txt", &good.replace("sequence 5", "sequence 4"), &key);
        let err = install(d, &old, "x86_64", &signed).await;
        assert!(
            matches!(
                err,
                Err(Error::FfmpegList(ListError::Older { got: 4, seen: 5 }))
            ),
            "{err:?}"
        );
        assert_eq!(seen(&d.join("ffmpeg")), 5);

        // No list (or no signature): nothing installed.
        let err = install(fresh.path(), &lab.url("/files/none.txt"), "x86_64", &signed).await;
        assert!(
            matches!(err, Err(Error::FfmpegList(ListError::Unavailable(_)))),
            "{err:?}"
        );
        std::fs::write(f.join("unsigned.txt"), &good).unwrap();
        let err = install(
            fresh.path(),
            &lab.url("/files/unsigned.txt"),
            "x86_64",
            &signed,
        )
        .await;
        assert!(
            matches!(err, Err(Error::FfmpegList(ListError::Unavailable(_)))),
            "{err:?}"
        );
        assert!(own(fresh.path()).is_none());
    }

    /// The list line for MDM's own x64 build `name` (version 9.1 and the date in its name) at
    /// `url`, with the SHA-256 of the file at `zip`.
    fn own_line(zip: &Path, version: &str, url: &str) -> String {
        let sum: [u8; 32] =
            <sha2::Sha256 as sha2::Digest>::digest(std::fs::read(zip).unwrap()).into();
        format!("own windows x86_64 {version} {} {url}\n", hex::encode(sum))
    }

    /// #2350: the build MDM's installer brought is placed as MDM's own copy, in its version's
    /// folder with `current.json`, as a downloaded one is; once, never over a copy already there;
    /// and a zip that isn't the build the list names is refused, nothing placed.
    #[test]
    fn places_the_build_that_came_with_mdm() {
        let files = tempfile::tempdir().unwrap();
        let zip = files.path().join("ffmpeg.zip");
        zip_of(&zip, "the build that came with MDM");
        let url = "https://github.com/anefzaoui/mdm-ffmpeg/releases/download/9.1-20261207/mdm-ffmpeg-9.1-20261207-win64.zip";
        let list = format!(
            "{FORMAT}\nsequence 4\n{}",
            own_line(&zip, "9.1.20261207", url)
        );
        let system = ("windows", "x86_64");

        let tools = tempfile::tempdir().unwrap();
        let d = tools.path();
        let placed = place_from(d, &zip, &list, system).unwrap();
        assert!(
            matches!(&placed, Some(crate::autoupdate::Settled::Switched(i)) if i.version == "9.1.20261207"),
            "{placed:?}"
        );
        let now = own(d).unwrap();
        assert_eq!(now.version, "9.1.20261207");
        assert_eq!(
            now.exe,
            d.join("ffmpeg").join("9.1.20261207").join("ffmpeg.exe")
        );
        assert_eq!(
            std::fs::read_to_string(&now.exe).unwrap(),
            "the build that came with MDM"
        );
        assert!(now.exe.with_file_name("avcodec-62.dll").is_file());
        // The automatic updates see it as theirs.
        assert_eq!(
            crate::autoupdate::own(d, crate::autoupdate::Tool::Ffmpeg),
            Some(now.clone())
        );
        // The zip stays where the installer put it.
        assert!(zip.is_file());
        // Once: a copy of MDM's own is there now.
        assert!(place_from(d, &zip, &list, system).unwrap().is_none());

        // Another build than the one the list names: refused, nothing placed.
        let other = tempfile::tempdir().unwrap();
        let wrong = files.path().join("other.zip");
        zip_of(&wrong, "a build nobody checked");
        let err = place_from(other.path(), &wrong, &list, system);
        assert!(
            matches!(err, Err(Error::FfmpegList(ListError::NotListed))),
            "{err:?}"
        );
        assert!(own(other.path()).is_none());
        assert!(!other.path().join("ffmpeg").join("9.1.20261207").exists());
        // A processor the list names no build for: refused too.
        let err = place_from(other.path(), &zip, &list, ("windows", "aarch64"));
        assert!(
            matches!(err, Err(Error::FfmpegList(ListError::NoBuild(_)))),
            "{err:?}"
        );
        assert!(own(other.path()).is_none());
    }

    /// #2350: the copy placed from MDM's installer is updated as a downloaded one is: a signed
    /// list naming a newer build replaces it, the placed one kept to go back to.
    #[tokio::test]
    async fn a_newer_listed_build_replaces_the_one_that_came_with_mdm() {
        let files = tempfile::tempdir().unwrap();
        let f = files.path();
        let bundled = f.join("ffmpeg.zip");
        zip_of(&bundled, "the build that came with MDM");
        let old_url = "https://github.com/anefzaoui/mdm-ffmpeg/releases/download/9.1-20261207/mdm-ffmpeg-9.1-20261207-win64.zip";
        let built_with = format!(
            "{FORMAT}\nsequence 4\n{}",
            own_line(&bundled, "9.1.20261207", old_url)
        );
        let tools = tempfile::tempdir().unwrap();
        let d = tools.path();
        place_from(d, &bundled, &built_with, ("windows", "x86_64"))
            .unwrap()
            .unwrap();

        let name = "mdm-ffmpeg-9.1-20261231-win64.zip";
        zip_of(&f.join(name), "a newer build");
        let lab = mdm_labserver::LabServer::start(mdm_labserver::Config {
            files: Some(f.to_owned()),
            ..Default::default()
        })
        .await
        .unwrap();
        let key = crate::openpgp::TestKey::new();
        let public = key.public_armored();
        let signed = move |data: &[u8], sig: &[u8]| crate::signed_by(&public, data, sig);
        let text = format!(
            "{FORMAT}\nsequence 5\n{}",
            own_line(
                &f.join(name),
                "9.1.20261231",
                &lab.url(&format!("/files/{name}"))
            )
        );
        std::fs::write(f.join("list.txt"), &text).unwrap();
        std::fs::write(f.join("list.txt.sig"), key.sign(text.as_bytes())).unwrap();
        let got = install(d, &lab.url("/files/list.txt"), "x86_64", &signed)
            .await
            .unwrap();
        assert_eq!(got.latest, "9.1.20261231");
        let now = own(d).unwrap();
        assert_eq!(now.version, "9.1.20261231");
        assert_eq!(std::fs::read_to_string(&now.exe).unwrap(), "a newer build");
        assert_eq!(
            crate::autoupdate::previous_in(&d.join("ffmpeg")).map(|p| p.version),
            Some("9.1.20261207".to_owned())
        );
    }

    /// #3540: a copy that can't start, with none brought by MDM (or only an older one), is installed
    /// again from the signed list, in its place, under the version it now is; a build that isn't
    /// the one the list names leaves everything as it was.
    #[tokio::test]
    async fn a_broken_copy_is_installed_again_from_the_signed_list() {
        let files = tempfile::tempdir().unwrap();
        let f = files.path();
        let name = "mdm-ffmpeg-9.1-20261231-win64.zip";
        zip_of(&f.join(name), "a newer build");
        let lab = mdm_labserver::LabServer::start(mdm_labserver::Config {
            files: Some(f.to_owned()),
            ..Default::default()
        })
        .await
        .unwrap();
        let key = crate::openpgp::TestKey::new();
        let public = key.public_armored();
        let signed = move |data: &[u8], sig: &[u8]| crate::signed_by(&public, data, sig);
        let line = own_line(
            &f.join(name),
            "9.1.20261231",
            &lab.url(&format!("/files/{name}")),
        );
        let publish = |file: &str, line: &str| {
            let text = format!("{FORMAT}\nsequence 5\n{line}");
            std::fs::write(f.join(file), &text).unwrap();
            std::fs::write(f.join(format!("{file}.sig")), key.sign(text.as_bytes())).unwrap();
            lab.url(&format!("/files/{file}"))
        };
        let good = publish("good.txt", &line);
        let sum = line.split(' ').nth(4).unwrap();
        let wrong = publish("wrong.txt", &line.replace(sum, &hex::encode([7; 32])));
        // What came with MDM is older than the broken copy: not used.
        let brought = f.join("ffmpeg.zip");
        zip_of(&brought, "an older build");
        let older = format!(
            "{FORMAT}\nsequence 4\n{}",
            own_line(
                &brought,
                "9.1.20261201",
                "https://x/mdm-ffmpeg-9.1-20261201-win64.zip"
            )
        );
        let net = crate::net(mdm_engine::Proxy::None);
        let tools = tempfile::tempdir().unwrap();
        let d = tools.path();
        let root = d.join("ffmpeg");
        let exe = root.join("9.1.20261207").join("ffmpeg.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, "").unwrap();
        let was = Installed {
            version: "9.1.20261207".into(),
            exe: exe.clone(),
        };
        std::fs::write(root.join("current.json"), serde_json::to_vec(&was).unwrap()).unwrap();
        let mend = async |list: &str| {
            let fresh = Fresh {
                brought: Some((brought.clone(), older.clone())),
                net: Some(&net),
                source: Source {
                    list,
                    signed: &signed,
                },
                system: ("windows", "x86_64"),
            };
            mend_with(d, &exe, &fresh, std::time::Instant::now(), false, &|_| ()).await
        };

        let got = mend(&wrong).await;
        assert!(
            matches!(&got, Mended::Failed(e) if matches!(**e, Error::FfmpegList(ListError::NotListed))),
            "{got:?}"
        );
        assert_eq!(std::fs::read(&exe).unwrap(), b"", "left as it was");
        assert_eq!(own(d), Some(was));

        // Installed again (this test's build is no program: it can't start either, and says so).
        let got = mend(&good).await;
        assert!(matches!(got, Mended::Again), "{got:?}");
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "a newer build");
        assert!(exe.with_file_name("avcodec-62.dll").is_file());
        assert_eq!(
            own(d),
            Some(Installed {
                version: "9.1.20261231".into(),
                exe: exe.clone()
            }),
            "in its place, under its version"
        );
        assert!(!root.join(".repair").exists());

        // Broken again within the time: not installed a second time.
        std::fs::write(&exe, "").unwrap();
        let got = mend(&good).await;
        assert!(matches!(got, Mended::Again), "{got:?}");
        assert_eq!(std::fs::read(&exe).unwrap(), b"");
    }

    /// #2350: the list this MDM is built with names MDM's own build for each Windows processor
    /// its installers are made for, and the installer and the zips put that build where
    /// [`BUNDLED`] looks for it (tools/installer/build.ps1, mdm.iss).
    #[test]
    fn the_installer_brings_the_build_the_list_names() {
        let list = parse(BUILT_WITH).unwrap();
        for arch in ["x86_64", "aarch64", "x86"] {
            let build = list.build_for("windows", arch).unwrap();
            assert!(list.own.contains(build), "{arch}: not MDM's own");
        }
        let [folder, file] = BUNDLED;
        let ps1 = include_str!("../../../tools/installer/build.ps1").replace("\r\n", "\n");
        assert!(
            ps1.contains(&format!("(Join-Path $stage \"{folder}\\{file}\")")),
            "build.ps1's zips"
        );
        let iss = include_str!("../../../tools/installer/mdm.iss").replace("\r\n", "\n");
        assert!(
            iss.contains(&format!(
                "DestDir: \"{{app}}\\{folder}\"; DestName: \"{file}\""
            )),
            "mdm.iss"
        );
    }
}
