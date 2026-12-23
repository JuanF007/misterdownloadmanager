//! Mister Download Manager updating itself: how this copy was installed, the release file that
//! replaces it, and that file fetched and checked against the release's SHA256SUMS.txt, whose
//! signature by MDM's release key ([`crate::signed_by_mdm`]) is checked first. Putting the file
//! in place is the app's (`crates/app/src/update.rs`): it has to close itself to do it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{Error, signed_by_mdm, sum_for};

/// How this copy of MDM was installed: what an update replaces, and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Install {
    /// Windows, the setup program.
    Installer,
    /// Windows, the portable zip (a `data` folder next to the program).
    PortableZip,
    /// Windows, the plain zip.
    PlainZip,
    /// macOS, the app from the .dmg.
    Dmg,
    AppImage,
    Deb,
    Rpm,
    /// Linux, the plain programs.
    TarGz,
    /// Linux, a package of another package manager (pacman, …): that package manager updates
    /// it, never MDM.
    System,
    /// Built here: never updated from a release.
    Source,
}

impl Install {
    /// This copy's, from where its program is (found once: on Linux it asks the package
    /// managers).
    pub fn detect() -> Install {
        static FOUND: std::sync::OnceLock<Install> = std::sync::OnceLock::new();
        *FOUND.get_or_init(Install::find)
    }

    fn find() -> Install {
        if cfg!(debug_assertions) {
            return Install::Source;
        }
        if mdm_ipc::portable_dir().is_some() {
            return Install::PortableZip;
        }
        let Some(exe) = std::env::current_exe().ok() else {
            return Install::Source;
        };
        let dir = exe.parent().unwrap_or(Path::new("."));
        if cfg!(windows) {
            // The installer leaves its uninstaller next to the program; the zips don't.
            return if dir.join("unins000.exe").is_file() {
                Install::Installer
            } else {
                Install::PlainZip
            };
        }
        if cfg!(target_os = "macos") {
            return if app_bundle(&exe).is_some() {
                Install::Dmg
            } else {
                Install::Source
            };
        }
        if std::env::var_os("APPIMAGE").is_some() {
            return Install::AppImage;
        }
        // A Flatpak: Flatpak updates it (its programs are read-only, in /app), so MDM only says
        // there's a new version, as for another package manager's copy. Every Flatpak sandbox
        // has /.flatpak-info at its root.
        if Path::new("/.flatpak-info").is_file() {
            return Install::System;
        }
        linux_package(&exe, &|tool, args| {
            std::process::Command::new(tool)
                .args(args)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        })
    }

    /// As the bug report form words it (.github/ISSUE_TEMPLATE/bug.yml, "Installed with").
    pub fn label(self) -> &'static str {
        match self {
            Install::Installer => "The installer (setup.exe)",
            Install::PortableZip => "The portable zip",
            Install::PlainZip => "The plain zip",
            Install::Dmg => "The .dmg",
            Install::AppImage => "The AppImage",
            Install::Deb => "The .deb",
            Install::Rpm => "The .rpm",
            Install::TarGz => "The .tar.gz",
            Install::System => "Another package manager",
            Install::Source => "Built from source",
        }
    }

    pub const ALL: [Install; 10] = [
        Install::Installer,
        Install::PortableZip,
        Install::PlainZip,
        Install::Dmg,
        Install::AppImage,
        Install::Deb,
        Install::Rpm,
        Install::TarGz,
        Install::System,
        Install::Source,
    ];

    /// The release files of `version` that replace this kind of copy on this build's processor
    /// ([`Arch::THIS`]), and Windows 7's when this is its build ([`WINDOWS_7`]), the one to take
    /// first first: see [`Install::assets_of`].
    pub fn assets(self, version: &str) -> Vec<String> {
        self.assets_of(Arch::THIS, WINDOWS_7, version)
    }

    /// [`Install::assets_of`] for a build for Windows 10 or later (or another system).
    pub fn assets_on(self, arch: Option<Arch>, version: &str) -> Vec<String> {
        self.assets_of(arch, false, version)
    }

    /// The release files of `version` that replace this kind of copy built for `arch` (the names
    /// tools/installer/build.ps1, build-linux.sh and build-macos.sh give them), the one to take
    /// first first. The x64 Windows files keep the names they had before there were others
    /// (`setup.exe`, `portable.zip`, `x64.zip`), so every copy installed before finds its update;
    /// the others name their processor (`setup-arm64.exe`, `portable-x86.zip`, `arm64.zip`).
    /// `windows_7`: a copy of Windows 7's build (docs/windows-7.md), which updates only to its own
    /// files, named `win7` and the processor (`setup-win7-x64.exe`, `portable-win7-x86.zip`,
    /// `win7-x64.zip`): never to the others, which don't start on Windows 7, and the others never
    /// to its own (none for ARM64, which Windows 7 never ran on). The
    /// Linux files are named without "-experimental" from the release after 0.2.4
    /// (build-linux.sh), and the macOS ones may lose it too: the plain name is looked for first,
    /// then the `…-experimental` one of the releases before. None for a build from source, or for
    /// a processor MDM publishes nothing for (32-bit Linux or Mac; `None`, see [`Arch::THIS`]).
    pub fn assets_of(self, arch: Option<Arch>, windows_7: bool, version: &str) -> Vec<String> {
        let Some(arch) = arch else {
            return Vec::new();
        };
        // Windows 7's own names for Windows' three kinds (the other kinds are other systems',
        // which a Windows 7 build never is).
        let windows_kind = matches!(
            self,
            Install::Installer | Install::PortableZip | Install::PlainZip
        );
        if windows_7 && windows_kind {
            let tail = match (self, arch) {
                (_, Arch::Arm64) => return Vec::new(),
                (Install::Installer, _) => format!("setup-win7-{}.exe", arch.name()),
                (Install::PortableZip, _) => format!("portable-win7-{}.zip", arch.name()),
                _ => format!("win7-{}.zip", arch.name()),
            };
            return vec![format!("MisterDownloadManager-{version}-{tail}")];
        }
        let windows = |kind: &str| match arch {
            Arch::X64 => kind.to_owned(),
            other => format!("{kind}-{}", other.name()),
        };
        let linux = matches!(
            self,
            Install::AppImage | Install::Deb | Install::Rpm | Install::TarGz
        );
        let (tail, ext) = match (self, arch) {
            (Install::System | Install::Source, _) => return Vec::new(),
            (Install::Installer, _) => (windows("setup"), ".exe"),
            (Install::PortableZip, _) => (windows("portable"), ".zip"),
            (Install::PlainZip, _) => (arch.name().to_owned(), ".zip"),
            // One app per processor (tools/installer/build-macos.sh, #25). 0.2.4 and older look
            // for the universal one, find it missing and offer the release's page instead.
            (Install::Dmg, Arch::Arm64) => ("macos-arm64".to_owned(), ".dmg"),
            (Install::Dmg, Arch::X64) => ("macos-x86_64".to_owned(), ".dmg"),
            (_, Arch::X64) if linux => ("linux-x86_64".to_owned(), self.linux_ext()),
            (_, Arch::Arm64) if linux => ("linux-arm64".to_owned(), self.linux_ext()),
            _ => return Vec::new(),
        };
        let name = |tail: &str| format!("MisterDownloadManager-{version}-{tail}{ext}");
        match (self, arch) {
            (Install::Installer | Install::PortableZip | Install::PlainZip, _) => vec![name(&tail)],
            // Linux on ARM came after "-experimental" went: it has no older name.
            (_, Arch::Arm64) if linux => vec![name(&tail)],
            _ => vec![name(&tail), name(&format!("{tail}-experimental"))],
        }
    }

    /// A Linux file's extension.
    fn linux_ext(self) -> &'static str {
        match self {
            Install::AppImage => ".AppImage",
            Install::Deb => ".deb",
            Install::Rpm => ".rpm",
            _ => ".tar.gz",
        }
    }
}

/// Whether this is Windows 7's build (Rust's `win7` targets, docs/windows-7.md): it draws with
/// OpenGL only, has no browser-like connection, and updates only to Windows 7's release files
/// ([`Install::assets_of`]).
pub const WINDOWS_7: bool = cfg!(target_vendor = "win7");

/// The processor a release file is built for, as the Windows files' names say it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    /// 64-bit Intel and AMD (x86-64).
    X64,
    /// 64-bit ARM: Windows on ARM, Linux on ARM, Apple Silicon.
    Arm64,
    /// 32-bit Intel and AMD (Windows).
    X86,
}

impl Arch {
    /// This build's processor. A copy built for x64 and run emulated on an ARM PC says x64: it
    /// updates to the x64 files until the ARM build is installed. None for a processor MDM
    /// publishes nothing for (a build from source on RISC-V, ...): it never updates itself.
    pub const THIS: Option<Arch> = if cfg!(target_arch = "x86_64") {
        Some(Arch::X64)
    } else if cfg!(target_arch = "aarch64") {
        Some(Arch::Arm64)
    } else if cfg!(target_arch = "x86") {
        Some(Arch::X86)
    } else {
        None
    };

    /// `x64`, `arm64`, `x86`.
    pub fn name(self) -> &'static str {
        match self {
            Arch::X64 => "x64",
            Arch::Arm64 => "arm64",
            Arch::X86 => "x86",
        }
    }
}

/// Linux: which package manager's package `exe` is, asking each whether it owns the file
/// (`owns(program, arguments)`: it ran and said yes). The .deb's (dpkg), the .rpm's (rpm), or
/// another's (pacman; a program in /usr/bin none of them owns): those MDM leaves to the system's
/// updates. Else the plain programs (.tar.gz), which MDM replaces itself. A path that isn't
/// UTF-8 is never one of the packages'.
fn linux_package(exe: &Path, owns: &dyn Fn(&str, &[&str]) -> bool) -> Install {
    let Some(path) = exe.to_str() else {
        return Install::TarGz;
    };
    if owns("dpkg-query", &["--search", path]) {
        Install::Deb
    } else if owns("rpm", &["--query", "--file", path]) {
        Install::Rpm
    } else if owns("pacman", &["--query", "--owns", path])
        || exe.parent() == Some(Path::new("/usr/bin"))
    {
        Install::System
    } else {
        Install::TarGz
    }
}

/// The `.app` bundle a macOS program runs from (`X.app/Contents/MacOS/program`).
pub fn app_bundle(exe: &Path) -> Option<PathBuf> {
    let bundle = exe.parent()?.parent()?.parent()?;
    (bundle.extension().is_some_and(|e| e == "app")
        && exe.parent()?.file_name().is_some_and(|n| n == "MacOS"))
    .then(|| bundle.to_owned())
}

/// How far a download is: bytes so far, and of how many (0 while unknown).
#[derive(Default, Debug)]
pub struct Progress {
    pub got: AtomicU64,
    pub total: AtomicU64,
    /// Set, the download stops, its files closed by the time the fetch returns (dropping the
    /// fetch leaves the engine to end by itself, its resume state written after that).
    pub stop: std::sync::atomic::AtomicBool,
}

impl Progress {
    pub fn fraction(&self) -> Option<f32> {
        let total = self.total.load(Ordering::Relaxed);
        (total > 0).then(|| self.got.load(Ordering::Relaxed) as f32 / total as f32)
    }
}

/// Fetch release file `name` from `assets` (name, download address) into `dir` with MDM's own
/// engine (`net`), after checking the release's SHA256SUMS.txt is signed by MDM's key, and check
/// the file against it. Returns the file.
pub async fn fetch(
    assets: &[(String, String)],
    name: &str,
    dir: &Path,
    net: &mdm_engine::Options,
    progress: &Progress,
) -> Result<PathBuf, Error> {
    let url = |file: &str| {
        assets
            .iter()
            .find(|(n, _)| n == file)
            .map(|(_, u)| u.clone())
            .ok_or_else(|| Error::Missing(file.to_owned()))
    };
    let client = crate::client(net, &url("SHA256SUMS.txt")?)?;
    let sums = crate::signed_list(
        &client,
        &url("SHA256SUMS.txt")?,
        &url("SHA256SUMS.txt.sig")?,
        signed_by_mdm,
    )
    .await?;
    let expected =
        sum_for(&sums, name).ok_or_else(|| Error::Missing(format!("checksum for {name}")))?;
    std::fs::create_dir_all(dir)?;
    let file = dir.join(name);
    // Downloaded under a name of its own, renamed once it checks out.
    let part = dir.join(format!("{name}.download"));
    crate::fetch_verified(&url(name)?, &part, expected, net, Some(progress)).await?;
    std::fs::rename(&part, &file)?;
    crate::mark_downloaded(&file, &url(name)?);
    Ok(file)
}

/// The largest checksum list taken: a few lines, one per release file.
const LIST_LIMIT: u64 = 64 * 1024;

/// What a checksum list without a signature gives for release file `name`: its SHA-256, and the
/// size its server announces for `url` (None when it doesn't say). For Android's update, whose
/// trust is the app's signing certificate, checked by the app and again by Android itself: the
/// sum here only finds a damaged or incomplete file, never who made it. The desktop's files,
/// which nothing else vouches for, take [`fetch`] and its signed list.
pub async fn unsigned_entry(
    list: &str,
    url: &str,
    name: &str,
    net: &mdm_engine::Options,
) -> Result<([u8; 32], Option<u64>), Error> {
    let mut answer = crate::client(net, list)?
        .get(list)
        .send()
        .await?
        .error_for_status()?;
    let mut body = Vec::new();
    while let Some(chunk) = answer.chunk().await? {
        if (body.len() + chunk.len()) as u64 > LIST_LIMIT {
            return Err(Error::BadRelease("the checksum list is too long".into()));
        }
        body.extend_from_slice(&chunk);
    }
    let sum = sum_for(&String::from_utf8_lossy(&body), name)
        .ok_or_else(|| Error::Missing(format!("checksum for {name}")))?;
    let head = crate::client(net, url)?
        .head(url)
        .send()
        .await?
        .error_for_status()?;
    let size = head
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok()?.parse().ok())
        .filter(|n| *n > 0);
    Ok((sum, size))
}

/// Fetch `url` into `path` with MDM's own engine, accepted only with this SHA-256 (and `size`,
/// when known); a file that doesn't match is removed. See [`unsigned_entry`].
pub async fn fetch_summed(
    url: &str,
    path: &Path,
    sum: [u8; 32],
    size: Option<u64>,
    net: &mdm_engine::Options,
    progress: &Progress,
) -> Result<(), Error> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::fetch_verified_sized(url, path, sum, size, net, Some(progress)).await
}

/// Everything a fetch of `path` leaves: the file, its unfinished part and its resume state.
pub fn discard(path: &Path) {
    for file in [
        path.to_owned(),
        mdm_engine::naming::part_path(path),
        mdm_engine::state::state_path(path),
    ] {
        match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                tracing::warn!("{}: {e}", file.display());
            }
            _ => {}
        }
    }
}

/// Unpack every file of `zip` into `dest`, keeping its folders (nothing can climb out of it).
pub fn unzip(zip: &Path, dest: &Path) -> Result<(), Error> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(zip)?)
        .map_err(|e| Error::BadRelease(e.to_string()))?;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| Error::BadRelease(e.to_string()))?;
        let Some(path) = entry.enclosed_name() else {
            continue;
        };
        let out = dest.join(path);
        if entry.is_dir() {
            std::fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::io::copy(&mut entry, &mut std::fs::File::create(&out)?)?;
    }
    Ok(())
}

/// The one folder an unpacked release holds (its files are inside it), or `dir` itself.
pub fn single_folder(dir: &Path) -> PathBuf {
    let entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|r| r.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    match entries.as_slice() {
        [only] if only.is_dir() => only.clone(),
        _ => dir.to_owned(),
    }
}

/// The folder in the program's own that [`replace_files`] moves the replaced files into. Only MDM
/// makes it, so the next start ([`clear_replaced`]) can empty it without guessing whose a file is:
/// a `notes.old` or a `backup.old` folder beside the program is the person's.
const REPLACED: &str = ".mdm-replaced";

/// Where the running program `exe` belongs. On Linux a running program's path follows its file:
/// once an update has replaced it (its window closed meanwhile, so the new one wasn't started), it
/// reads `<path> (deleted)`, or after an earlier version's update it is in [`REPLACED`], and its
/// place is the folder above.
pub fn program_place(exe: PathBuf) -> PathBuf {
    let exe = match exe.to_str().and_then(|e| e.strip_suffix(" (deleted)")) {
        Some(was) if cfg!(target_os = "linux") && !exe.exists() => PathBuf::from(was),
        _ => exe,
    };
    match (exe.parent(), exe.file_name()) {
        (Some(dir), Some(name)) if dir.ends_with(REPLACED) => dir.with_file_name(name),
        _ => exe,
    }
}

/// The file operations of an update's replacing and of its repair: each is one step, before which
/// the tests stop it or make it fail (`tests::Disk`).
mod disk {
    use std::io::Result;
    use std::path::Path;

    #[cfg(test)]
    type Before = Box<dyn FnMut(&'static str, &Path, &Path) -> Result<()>>;
    #[cfg(test)]
    thread_local! {
        pub static BEFORE: std::cell::RefCell<Option<Before>> = const { std::cell::RefCell::new(None) };
    }

    #[cfg_attr(not(test), allow(unused_variables, clippy::unnecessary_wraps))]
    fn before(step: &'static str, from: &Path, to: &Path) -> Result<()> {
        #[cfg(test)]
        if let Some(before) = BEFORE.with_borrow_mut(|b| b.as_mut().map(|b| b(step, from, to))) {
            return before;
        }
        Ok(())
    }

    /// A test that stops or fails steps updates thousands of folders: a flush is a step there, but
    /// isn't asked of the disk (half an hour of waiting on a slow one).
    #[cfg(test)]
    fn only_a_step() -> bool {
        BEFORE.with_borrow(|b| b.is_some())
    }
    #[cfg(not(test))]
    fn only_a_step() -> bool {
        false
    }

    pub fn rename(from: &Path, to: &Path) -> Result<()> {
        before("rename", from, to)?;
        std::fs::rename(from, to)
    }

    pub fn copy(from: &Path, to: &Path) -> Result<()> {
        before("copy", from, to)?;
        #[cfg(test)]
        {
            let whole = std::fs::read(from)?;
            std::fs::write(to, &whole[..whole.len() / 2])?;
            before("copy, half written", from, to)?;
        }
        std::fs::copy(from, to)?;
        flush(to)
    }

    pub fn write(path: &Path, text: &str) -> Result<()> {
        before("write", path, path)?;
        std::fs::write(path, text)?;
        flush(path)
    }

    pub fn hard_link(from: &Path, to: &Path) -> Result<()> {
        before("hard link", from, to)?;
        std::fs::hard_link(from, to)
    }

    /// Have the file's content on the disk, not only in memory. A file that can't be opened for
    /// it (an antivirus reads it) is left to the system.
    pub fn flush(path: &Path) -> Result<()> {
        before("flush", path, path)?;
        if only_a_step() {
            return Ok(());
        }
        // Windows flushes only what is open for writing.
        match std::fs::OpenOptions::new()
            .read(true)
            .write(cfg!(windows))
            .open(path)
        {
            Ok(file) => mdm_engine::disk::flush(&file),
            Err(e) => {
                tracing::debug!("update: {} isn't flushed ({e})", path.display());
                Ok(())
            }
        }
    }

    /// Have the names in the folder on the disk, where the file system can: never a reason for an
    /// update to fail. Windows has no such call, and NTFS keeps the order of its changes.
    pub fn flush_folder(path: &Path) {
        let _ = before("flush folder", path, path);
        #[cfg(unix)]
        if !only_a_step()
            && let Ok(folder) = std::fs::File::open(path)
        {
            let _ = mdm_engine::disk::flush(&folder);
        }
    }

    pub fn remove_file(path: &Path) -> Result<()> {
        before("remove", path, path)?;
        std::fs::remove_file(path)
    }

    pub fn create_dir_all(path: &Path) -> Result<()> {
        before("create folder", path, path)?;
        std::fs::create_dir_all(path)
    }

    pub fn remove_dir_all(path: &Path) -> Result<()> {
        before("remove folder", path, path)?;
        std::fs::remove_dir_all(path)
    }
}

/// The folder an update works in, in the program's own: the new files wait there, whole, until
/// each takes its place. Only MDM makes it. In it:
///
/// - `new`: the new files not in their place yet;
/// - `list`: every file of the update by its path, `=` before one that replaces a file and `+`
///   before one that is only in the new version. Nothing in the program's folder changes before
///   it is written;
/// - `out`: files taken out of the way that still run.
const UPDATE: &str = ".mdm-update";

/// Put every file of folder `new` into `target` (the program's folder), keeping `keep` (a
/// portable copy's `data`). The replaced files go into [`REPLACED`], by their path from `target`.
///
/// MDM or the computer can stop at any moment, and the program in `target` has to start again:
///
/// 1. The new files are first brought into [`UPDATE`], on the program's own drive (copied when
///    they come from another one), and written out. A full disk ends the update here.
/// 2. Each takes its place in one step ([`Update::put`]), MDM's program last. A stop before that
///    one leaves the old program, which undoes the others at its start; a stop after it leaves
///    the new version, complete ([`clear_replaced`]).
///
/// When a file can't be put in place, the folder is left as it was.
pub fn replace_files(new: &Path, target: &Path, keep: &[&str]) -> Result<(), Error> {
    let update = Update::of(target);
    if !update.settle() {
        return Err(Error::Io(std::io::Error::other(
            "the files of an update that was stopped are in use",
        )));
    }
    let done = update.bring(new, keep).and_then(|files| {
        files
            .iter()
            .try_for_each(|(to, added)| update.put(to, *added))
    });
    disk::flush_folder(target);
    update.settle();
    Ok(done?)
}

/// An update of the program in the folder `target`, under way or stopped.
struct Update<'a> {
    target: &'a Path,
    work: PathBuf,
}

/// A file, not a folder, is at `path` (a link is not followed).
fn is_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| !m.is_dir())
}

impl Update<'_> {
    fn of(target: &Path) -> Update<'_> {
        Update {
            target,
            work: target.join(UPDATE),
        }
    }

    /// The new file waiting to be put at `file`, a path from the program's folder.
    fn waiting(&self, file: &Path) -> PathBuf {
        self.work.join("new").join(file)
    }

    /// Where the file that was at `file` is kept.
    fn replaced(&self, file: &Path) -> PathBuf {
        self.target.join(REPLACED).join(file)
    }

    /// A name for a file to be taken out of the way.
    fn out(&self) -> std::io::Result<PathBuf> {
        let out = self.work.join("out");
        disk::create_dir_all(&out)?;
        let mut names = (0u32..).map(|n| out.join(n.to_string()));
        Ok(names.find(|p| !p.exists()).expect("a free name"))
    }

    /// Bring the files of `new` onto the program's drive and write the list. The files in the
    /// order they are put in place, each with whether only the new version has it.
    fn bring(&self, new: &Path, keep: &[&str]) -> std::io::Result<Vec<(PathBuf, bool)>> {
        let mut files = Vec::new();
        files_in(new, Path::new(""), keep, &mut files)?;
        files.sort_by_key(|f| (PROGRAMS.iter().any(|p| f == Path::new(p)), f.clone()));
        let (mut list, mut order) = (String::new(), Vec::new());
        for file in files {
            let path: Option<Vec<&str>> = file.iter().map(|part| part.to_str()).collect();
            let path = path
                .map(|p| p.join("/"))
                .filter(|p| !p.contains('\n'))
                .ok_or(std::io::ErrorKind::InvalidFilename)?;
            let (from, to) = (new.join(&file), self.waiting(&file));
            disk::create_dir_all(to.parent().unwrap_or(&self.work))?;
            // Another drive: copied.
            if disk::rename(&from, &to).is_err() {
                disk::copy(&from, &to)?;
            }
            // Written out before anything is replaced: after a power cut, a name can be there
            // without the file's content.
            disk::flush(&to)?;
            let added = std::fs::symlink_metadata(self.target.join(&file)).is_err();
            list += &format!("{}{path}\n", if added { '+' } else { '=' });
            order.push((file, added));
        }
        let part = self.work.join("list.part");
        disk::write(&part, &list)?;
        disk::rename(&part, &self.work.join("list"))?;
        disk::flush_folder(&self.work);
        Ok(order)
    }

    /// Put the waiting `file` in its place. Its name always has a file, the old one or the new:
    /// the old one gets a second name in [`REPLACED`] first, then the new one takes the first name
    /// in one step. Windows refuses that step for a running program, except when the program has
    /// such a second name (seen on Windows 11, NTFS).
    ///
    /// Where a file has one name only (FAT32, exFAT), its copy is kept instead, and a program
    /// running on Windows has to be moved away before the new one is moved in: the one moment
    /// with nothing at the name, between two renames.
    fn put(&self, file: &Path, added: bool) -> std::io::Result<()> {
        let (from, to) = (self.waiting(file), self.target.join(file));
        disk::create_dir_all(to.parent().unwrap_or(self.target))?;
        if added {
            if is_file(&to) {
                return Err(std::io::ErrorKind::AlreadyExists.into());
            }
            return disk::rename(&from, &to);
        }
        let old = self.replaced(file);
        disk::create_dir_all(old.parent().unwrap_or(self.target))?;
        // One an earlier update replaced, still running.
        if is_file(&old) && disk::remove_file(&old).is_err() {
            disk::rename(&old, &self.out()?)?;
        }
        let kept = disk::hard_link(&to, &old).is_ok()
            || match disk::copy(&to, &old) {
                Ok(()) => true,
                Err(_) => {
                    // The part of it that fitted.
                    let _ = disk::remove_file(&old);
                    false
                }
            };
        if kept && disk::rename(&from, &to).is_ok() {
            return Ok(());
        }
        let away = if kept { self.out()? } else { old };
        disk::rename(&to, &away)?;
        disk::rename(&from, &to).inspect_err(|_| {
            let _ = disk::rename(&away, &to);
        })
    }

    /// Finish what an update left, stopped or not. When one of its files still waits, those put
    /// in place are undone: MDM's program is the last, so it is the old one. False when that
    /// can't be done yet (a file in use): the next start tries again.
    fn settle(&self) -> bool {
        if !std::fs::symlink_metadata(&self.work).is_ok_and(|m| m.is_dir()) {
            return true;
        }
        let path = self.work.join("list");
        match std::fs::read_to_string(&path) {
            Ok(list) => {
                let files: Vec<(&Path, bool)> = list
                    .lines()
                    .filter_map(|l| {
                        let (added, file) = match l.split_at_checked(1)? {
                            ("+", file) => (true, file),
                            ("=", file) => (false, file),
                            _ => return None,
                        };
                        // Only ever a file in the program's folder.
                        let inside = |c| matches!(c, std::path::Component::Normal(_));
                        let file = Path::new(file);
                        file.components().all(inside).then_some((file, added))
                    })
                    .collect();
                if files.iter().any(|(file, _)| is_file(&self.waiting(file))) {
                    let mut undone = true;
                    for (file, added) in files {
                        if let Err(e) = self.undo(file, added) {
                            tracing::warn!("update: {} isn't put back ({e})", file.display());
                            undone = false;
                        }
                    }
                    if !undone {
                        return false;
                    }
                }
                // First: without it, what is left in the folder means nothing.
                if let Err(e) = disk::remove_file(&path) {
                    tracing::warn!("update: its list isn't removed ({e})");
                    return false;
                }
            }
            // Stopped before it replaced anything, or settled already.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                tracing::warn!("update: its list can't be read ({e})");
                return false;
            }
        }
        // A program in `out` that still runs waits for the next start.
        let _ = disk::remove_dir_all(&self.work);
        true
    }

    /// Put back what was at `file` before the update. Done twice, it changes nothing more.
    fn undo(&self, file: &Path, added: bool) -> std::io::Result<()> {
        let (to, old) = (self.target.join(file), self.replaced(file));
        let replaced = !is_file(&self.waiting(file));
        if added {
            if replaced && is_file(&to) && disk::remove_file(&to).is_err() {
                disk::rename(&to, &self.out()?)?;
            }
            return Ok(());
        }
        // Not kept, or put back already.
        if !is_file(&old) {
            return Ok(());
        }
        if !replaced && is_file(&to) {
            // Still in its place: this is only its second name. In use, the next start removes it.
            let _ = disk::remove_file(&old);
            return Ok(());
        }
        if disk::rename(&old, &to).is_err() {
            // The new one runs already (the browser started its host).
            disk::rename(&to, &self.out()?)?;
            disk::rename(&old, &to)?;
        }
        Ok(())
    }
}

/// Every file under `dir`/`sub`, by its path from `dir`, without the names in `keep`.
fn files_in(
    dir: &Path,
    sub: &Path,
    keep: &[&str],
    files: &mut Vec<PathBuf>,
) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir.join(sub))? {
        let name = entry?.file_name();
        if keep.iter().any(|k| name == *k) {
            continue;
        }
        let file = sub.join(name);
        if dir.join(&file).is_dir() {
            files_in(dir, &file, &[], files)?;
        } else {
            files.push(file);
        }
    }
    Ok(())
}

/// At a start of the program in `dir`: an update that was stopped is undone, or finished when all
/// its files are in place ([`Update::settle`]); then the files an update replaced ([`REPLACED`])
/// are removed. One still in use (the old program ending) waits for the next start, and one with
/// nothing in its place (an earlier version's update, ended there by a power cut) goes back to it.
pub fn clear_replaced(dir: &Path) {
    fn clear(replaced: &Path, target: &Path) {
        for entry in std::fs::read_dir(replaced).into_iter().flatten().flatten() {
            let (old, new) = (entry.path(), target.join(entry.file_name()));
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                clear(&old, &new);
            } else if std::fs::symlink_metadata(&new).is_ok() {
                let _ = disk::remove_file(&old);
            } else {
                let _ = disk::rename(&old, &new);
            }
        }
        // Only once it is empty.
        let _ = std::fs::remove_dir(replaced);
    }
    // Not before: they are what a stopped update is undone with.
    if !Update::of(dir).settle() {
        return;
    }
    let replaced = dir.join(REPLACED);
    if std::fs::symlink_metadata(&replaced).is_ok_and(|m| m.is_dir()) {
        clear(&replaced, dir);
    }
}

/// MDM's own program in the Windows zips and in the Linux tar.gz.
const PROGRAMS: [&str; 2] = ["misterdownloadmanager.exe", "misterdownloadmanager"];

/// The files an MDM package puts in the program's folder itself: the Windows zips'
/// (tools/installer/build.ps1) and the Linux tar.gz's (build-linux.sh).
const OWN_FILES: [&str; 13] = [
    "misterdownloadmanager.exe",
    "misterdownloadmanager-nmhost.exe",
    "misterdownloadmanager-cli.exe",
    "misterdownloadmanager-mcp.exe",
    "LICENSE.txt",
    "ATTRIBUTION.txt",
    "misterdownloadmanager",
    "misterdownloadmanager-nmhost",
    "misterdownloadmanager-cli",
    "misterdownloadmanager-mcp",
    "mdm-firefox.xpi",
    "LICENSE",
    "ATTRIBUTION.md",
];
/// The folders only an MDM package writes there: the browser add-on's.
const OWN_FOLDERS: [&str; 2] = ["extension", "extension-chromium"];

/// After an update made by a version before [`REPLACED`] (0.5.2, 0.6.0's previews), which renamed
/// each replaced file to `<name>.old` where it was: those of the package's own names go, each beside the file that replaced it. One still
/// in use (the browser's host) is moved into [`REPLACED`], for a later start.
pub fn remove_old_names(dir: &Path) {
    fn remove(dir: &Path, name: &Path) {
        let old = dir.join(format!("{}.old", name.display()));
        if dir.join(name).is_file() && old.is_file() && std::fs::remove_file(&old).is_err() {
            let to = dir.join(REPLACED).join(name);
            if let Some(folder) = to.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            let _ = std::fs::rename(&old, &to);
        }
    }
    fn in_own_folder(dir: &Path, folder: &Path) {
        for entry in std::fs::read_dir(dir.join(folder))
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = folder.join(entry.file_name());
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                in_own_folder(dir, &path);
            } else if path.extension().is_some_and(|e| e == "old") {
                remove(dir, &path.with_extension(""));
            }
        }
    }
    for name in OWN_FILES {
        remove(dir, Path::new(name));
    }
    for folder in OWN_FOLDERS {
        if std::fs::symlink_metadata(dir.join(folder)).is_ok_and(|m| m.is_dir()) {
            in_own_folder(dir, Path::new(folder));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A server for `files` (published name → fixture file), one answer per connection.
    fn serve(files: Vec<(&'static str, &'static str)>) -> String {
        use std::io::{BufRead, BufReader, Write};
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten() {
                let mut line = String::new();
                BufReader::new(&conn).read_line(&mut line).unwrap();
                let path = line
                    .split(' ')
                    .nth(1)
                    .unwrap_or("/")
                    .trim_start_matches('/');
                let body = files
                    .iter()
                    .find(|(name, _)| *name == path)
                    .and_then(|(_, f)| std::fs::read(dir.join(f)).ok());
                let mut out = &conn;
                match body {
                    Some(b) => {
                        let head = format!(
                            "HTTP/1.1 200 OK
Content-Length: {}
Connection: close

",
                            b.len()
                        );
                        let _ = out.write_all(head.as_bytes());
                        let _ = out.write_all(&b);
                    }
                    None => {
                        let _ = out.write_all(
                            b"HTTP/1.1 404 Not Found
Content-Length: 0
Connection: close

",
                        );
                    }
                }
            }
        });
        base
    }

    #[tokio::test]
    async fn a_release_file_is_taken_only_from_a_list_signed_by_mdm() {
        let zip = "MisterDownloadManager-9.9.9-x64.zip";
        let setup = "MisterDownloadManager-9.9.9-setup.exe";
        let assets = |base: &str| -> Vec<(String, String)> {
            ["SHA256SUMS.txt", "SHA256SUMS.txt.sig", zip, setup]
                .iter()
                .map(|n| (n.to_string(), format!("{base}/{n}")))
                .collect()
        };
        let base = serve(vec![
            ("SHA256SUMS.txt", "mdm-SHA256SUMS.txt"),
            ("SHA256SUMS.txt.sig", "mdm-SHA256SUMS.txt.sig"),
            (zip, zip),
            // Not what the signed list says it is.
            (setup, "mdm-SHA256SUMS.txt"),
        ]);
        let dir = tempfile::tempdir().unwrap();
        // Through MDM's own engine, as the app fetches it.
        let net = crate::net(mdm_engine::Proxy::None);
        let progress = Progress::default();
        let file = fetch(&assets(&base), zip, dir.path(), &net, &progress)
            .await
            .unwrap();
        let len = std::fs::metadata(&file).unwrap().len();
        assert_eq!(progress.got.load(Ordering::Relaxed), len);
        assert_eq!(progress.fraction(), Some(1.0));
        let out = dir.path().join("out");
        unzip(&file, &out).unwrap();
        assert_eq!(
            std::fs::read(single_folder(&out).join("misterdownloadmanager.exe")).unwrap(),
            b"new program"
        );
        // A file that isn't the one the signed list names is refused, and not kept.
        let err = fetch(
            &assets(&base),
            setup,
            dir.path(),
            &net,
            &Progress::default(),
        )
        .await;
        assert!(matches!(err, Err(Error::BadChecksum)), "{err:?}");
        assert!(!dir.path().join(setup).exists());
        // Nothing of it is left behind (its part file, its resume state).
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(setup))
            .collect();
        assert!(left.is_empty(), "{left:?}");
        // A list signed by another key (yt-dlp's real one) is refused.
        let base = serve(vec![
            ("SHA256SUMS.txt", "SHA2-256SUMS"),
            ("SHA256SUMS.txt.sig", "SHA2-256SUMS.sig"),
            (zip, zip),
        ]);
        let err = fetch(&assets(&base), zip, dir.path(), &net, &Progress::default()).await;
        assert!(matches!(err, Err(Error::BadSignature)), "{err:?}");
    }

    #[test]
    fn every_kind_has_its_release_file() {
        let x64 = Some(Arch::X64);
        assert_eq!(
            Install::Installer.assets_on(x64, "0.2.2"),
            ["MisterDownloadManager-0.2.2-setup.exe"]
        );
        assert_eq!(
            Install::PortableZip.assets_on(x64, "0.2.2"),
            ["MisterDownloadManager-0.2.2-portable.zip"]
        );
        assert_eq!(
            Install::PlainZip.assets_on(x64, "0.2.2"),
            ["MisterDownloadManager-0.2.2-x64.zip"]
        );
        // Linux and macOS: the plain name first, then the one up to 0.2.x.
        for (install, ext) in [
            (Install::TarGz, ".tar.gz"),
            (Install::AppImage, ".AppImage"),
            (Install::Deb, ".deb"),
            (Install::Rpm, ".rpm"),
        ] {
            assert_eq!(
                install.assets_on(x64, "1.0.0"),
                [
                    format!("MisterDownloadManager-1.0.0-linux-x86_64{ext}"),
                    format!("MisterDownloadManager-1.0.0-linux-x86_64-experimental{ext}"),
                ]
            );
        }
        // The .dmg for the Mac's own processor.
        for (arch, name) in [(Arch::Arm64, "arm64"), (Arch::X64, "x86_64")] {
            assert_eq!(
                Install::Dmg.assets_on(Some(arch), "1.0.0"),
                [
                    format!("MisterDownloadManager-1.0.0-macos-{name}.dmg"),
                    format!("MisterDownloadManager-1.0.0-macos-{name}-experimental.dmg"),
                ]
            );
        }
        assert!(Install::Source.assets_on(x64, "1.0.0").is_empty());
        let labels: std::collections::HashSet<_> = Install::ALL.iter().map(|i| i.label()).collect();
        assert_eq!(labels.len(), Install::ALL.len());
    }

    /// Windows on ARM and 32-bit Windows (and Linux on ARM) update to their own processor's
    /// files, never to x64's; what isn't published (32-bit Linux or Mac) is none.
    #[test]
    fn each_processor_updates_to_its_own_files() {
        let (arm, x86) = (Some(Arch::Arm64), Some(Arch::X86));
        assert_eq!(
            Install::Installer.assets_on(arm, "1.0.0"),
            ["MisterDownloadManager-1.0.0-setup-arm64.exe"]
        );
        assert_eq!(
            Install::PortableZip.assets_on(arm, "1.0.0"),
            ["MisterDownloadManager-1.0.0-portable-arm64.zip"]
        );
        assert_eq!(
            Install::PlainZip.assets_on(arm, "1.0.0"),
            ["MisterDownloadManager-1.0.0-arm64.zip"]
        );
        assert_eq!(
            Install::Installer.assets_on(x86, "1.0.0"),
            ["MisterDownloadManager-1.0.0-setup-x86.exe"]
        );
        assert_eq!(
            Install::PortableZip.assets_on(x86, "1.0.0"),
            ["MisterDownloadManager-1.0.0-portable-x86.zip"]
        );
        assert_eq!(
            Install::PlainZip.assets_on(x86, "1.0.0"),
            ["MisterDownloadManager-1.0.0-x86.zip"]
        );
        for (install, ext) in [
            (Install::TarGz, ".tar.gz"),
            (Install::AppImage, ".AppImage"),
            (Install::Deb, ".deb"),
            (Install::Rpm, ".rpm"),
        ] {
            // Linux on ARM came after "-experimental" went.
            assert_eq!(
                install.assets_on(arm, "1.0.0"),
                [format!("MisterDownloadManager-1.0.0-linux-arm64{ext}")]
            );
            assert!(install.assets_on(x86, "1.0.0").is_empty());
        }
        assert!(Install::Dmg.assets_on(x86, "1.0.0").is_empty());
        // A processor MDM publishes nothing for never updates itself.
        for install in Install::ALL {
            assert!(install.assets_on(None, "1.0.0").is_empty());
        }
        // Each kind, processor and Windows (7, or 10 and later) has a name of its own: no copy
        // takes another's file, so a Windows 7 copy never updates to a file that doesn't start
        // there, nor a Windows 10 copy to Windows 7's.
        let windows = |i: Install| {
            matches!(
                i,
                Install::Installer | Install::PortableZip | Install::PlainZip
            )
        };
        let mut seen = std::collections::HashMap::new();
        for arch in [Arch::X64, Arch::Arm64, Arch::X86] {
            for install in Install::ALL {
                // Windows 7's names are for Windows' own three kinds only.
                let lines: &[bool] = if windows(install) {
                    &[false, true]
                } else {
                    &[false]
                };
                for &win7 in lines {
                    for name in install.assets_of(Some(arch), win7, "1.0.0") {
                        assert_eq!(name.contains("-win7-"), win7, "{name}");
                        if let Some(other) = seen.insert(name.clone(), (install, arch, win7)) {
                            panic!("{name}: {other:?} and {:?}", (install, arch, win7));
                        }
                    }
                }
            }
        }
        // Windows 7's build: Windows' three kinds for x64 and x86, none for ARM64; the other
        // kinds (other systems', never a Windows 7 build's) as they are.
        for install in Install::ALL {
            for arch in [Arch::X64, Arch::X86] {
                let names = install.assets_of(Some(arch), true, "1.0.0");
                if windows(install) {
                    assert_eq!(names.len(), 1, "{install:?} {arch:?}");
                } else {
                    assert_eq!(names, install.assets_on(Some(arch), "1.0.0"));
                }
            }
            if windows(install) {
                assert!(
                    install
                        .assets_of(Some(Arch::Arm64), true, "1.0.0")
                        .is_empty()
                );
            }
            assert!(install.assets_of(None, true, "1.0.0").is_empty());
        }
        // This build's own: Windows 7's files if it is Windows 7's.
        assert_eq!(
            Install::Installer.assets("1.0.0"),
            Install::Installer.assets_of(Arch::THIS, WINDOWS_7, "1.0.0")
        );
    }

    /// The Windows names are build.ps1's and mdm.iss's: x64's as before, the others with their
    /// processor.
    #[test]
    fn the_windows_names_are_build_ps1_s() {
        let script = include_str!("../../../tools/installer/build.ps1").replace("\r\n", "\n");
        assert!(script.contains(
            "\nNew-Zip \"MisterDownloadManager-$version-portable$suffix\" $true\nNew-Zip \"MisterDownloadManager-$version-$plain\" $false\n"
        ));
        assert!(script.contains(
            "$suffix = if ($Windows7) { \"-win7-$Arch\" } elseif ($Arch -eq \"x64\") { \"\" } else { \"-$Arch\" }"
        ));
        assert!(script.contains("$plain = if ($Windows7) { \"win7-$Arch\" } else { $Arch }"));
        assert!(script.contains("[ValidateSet(\"x64\", \"arm64\", \"x86\")]"));
        let iss = include_str!("../../../tools/installer/mdm.iss").replace("\r\n", "\n");
        assert!(iss.contains(
            "#ifdef Win7\nOutputBaseFilename=MisterDownloadManager-{#AppVersion}-setup-win7-{#Arch}\n#elif Arch == \"x64\"\nOutputBaseFilename=MisterDownloadManager-{#AppVersion}-setup\n#else\nOutputBaseFilename=MisterDownloadManager-{#AppVersion}-setup-{#Arch}\n#endif"
        ));
        // Windows 7's build (-Windows7), x64 and x86.
        for arch in [Arch::X64, Arch::X86] {
            let a = arch.name();
            assert_eq!(
                Install::Installer.assets_of(Some(arch), true, "1.0.0"),
                [format!("MisterDownloadManager-1.0.0-setup-win7-{a}.exe")]
            );
            assert_eq!(
                Install::PortableZip.assets_of(Some(arch), true, "1.0.0"),
                [format!("MisterDownloadManager-1.0.0-portable-win7-{a}.zip")]
            );
            assert_eq!(
                Install::PlainZip.assets_of(Some(arch), true, "1.0.0"),
                [format!("MisterDownloadManager-1.0.0-win7-{a}.zip")]
            );
        }
        // The version from tools/release/version.py: the names say its display form, Windows'
        // file version its four numbers (a pre-release's below its release's).
        assert!(script.contains("\"/DAppVersion=$version\", \"/DFileVersion=$($forms.win4)\""));
        assert!(iss.contains("\nVersionInfoVersion={#FileVersion}\n"));
        for arch in [Arch::X64, Arch::Arm64, Arch::X86] {
            let (a, suffix) = match arch {
                Arch::X64 => ("x64", String::new()),
                other => (other.name(), format!("-{}", other.name())),
            };
            assert_eq!(
                Install::Installer.assets_on(Some(arch), "1.0.0"),
                [format!("MisterDownloadManager-1.0.0-setup{suffix}.exe")]
            );
            assert_eq!(
                Install::PortableZip.assets_on(Some(arch), "1.0.0"),
                [format!("MisterDownloadManager-1.0.0-portable{suffix}.zip")]
            );
            assert_eq!(
                Install::PlainZip.assets_on(Some(arch), "1.0.0"),
                [format!("MisterDownloadManager-1.0.0-{a}.zip")]
            );
        }
    }

    /// The Linux names looked for first are the ones tools/installer/build-linux.sh gives its
    /// files ("$name" plus the extension), so a release and Update now agree.
    #[test]
    fn the_linux_names_are_build_linux_sh_s() {
        let script = include_str!("../../../tools/installer/build-linux.sh").replace("\r\n", "\n");
        assert!(
            script.contains("\nname=\"MisterDownloadManager-$version-linux-$arch\"\n"),
            "build-linux.sh names its files differently"
        );
        // The packages' own versions (0.6.0~pre.1: apt and dnf upgrade it to 0.6.0).
        assert!(
            script.contains("\nVersion: $version_deb\n")
                && script.contains("\nVersion: $version_rpm\n")
        );
        // Its processors, as the names say them.
        for (machine, arch) in [("x86_64", "x86_64"), ("aarch64", "arm64")] {
            assert!(
                script.contains(&format!("\n  {machine}) arch={arch} ")),
                "build-linux.sh builds no {machine}"
            );
        }
        for (install, ext) in [
            (Install::TarGz, ".tar.gz"),
            (Install::AppImage, ".AppImage"),
            (Install::Deb, ".deb"),
            (Install::Rpm, ".rpm"),
        ] {
            assert!(
                script.contains(&format!("\"$dist/$name{ext}\"")),
                "build-linux.sh makes no {ext}"
            );
            assert_eq!(
                install.assets_on(Some(Arch::X64), "1.0.0")[0],
                format!("MisterDownloadManager-1.0.0-linux-x86_64{ext}")
            );
            assert_eq!(
                install.assets_on(Some(Arch::Arm64), "1.0.0")[0],
                format!("MisterDownloadManager-1.0.0-linux-arm64{ext}")
            );
        }
    }

    /// Linux: the package manager that owns the program decides; the plain programs elsewhere.
    #[test]
    fn a_linux_copy_knows_its_package_manager() {
        let owner = |who: &'static str| {
            move |tool: &str, args: &[&str]| {
                assert_eq!(args.last(), Some(&"/usr/bin/misterdownloadmanager"));
                tool == who
            }
        };
        let exe = Path::new("/usr/bin/misterdownloadmanager");
        assert_eq!(linux_package(exe, &owner("dpkg-query")), Install::Deb);
        assert_eq!(linux_package(exe, &owner("rpm")), Install::Rpm);
        // An Arch package (pacman), or in /usr/bin with no package manager MDM knows: the
        // system's.
        assert_eq!(linux_package(exe, &owner("pacman")), Install::System);
        assert_eq!(linux_package(exe, &owner("none")), Install::System);
        // On Debian with rpm's tools installed too: still the .deb's.
        let both = |tool: &str, _: &[&str]| tool == "dpkg-query" || tool == "rpm";
        assert_eq!(linux_package(exe, &both), Install::Deb);
        // The .tar.gz unpacked in the home folder, /opt or /usr/local: MDM's own to replace.
        let nobody = |_: &str, _: &[&str]| false;
        let home = Path::new("/home/me/MisterDownloadManager/misterdownloadmanager");
        assert_eq!(linux_package(home, &nobody), Install::TarGz);
        assert_eq!(
            linux_package(Path::new("/opt/mdm/misterdownloadmanager"), &nobody),
            Install::TarGz
        );
        assert_eq!(
            linux_package(Path::new("/usr/local/bin/misterdownloadmanager"), &nobody),
            Install::TarGz
        );
        // MDM updates neither another package manager's copy nor a build of its own.
        assert!(Install::System.assets("1.0.0").is_empty());
    }

    #[test]
    fn bundles_on_a_mac() {
        let exe = Path::new(
            "/Applications/Mister Download Manager.app/Contents/MacOS/misterdownloadmanager",
        );
        assert_eq!(
            app_bundle(exe).as_deref(),
            Some(Path::new("/Applications/Mister Download Manager.app"))
        );
        assert_eq!(
            app_bundle(Path::new("/usr/bin/misterdownloadmanager")),
            None
        );
    }

    fn write(root: &Path, files: &[(&str, &str)]) {
        for (path, text) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    /// Every file under `root`, by its path from there, with what is in it.
    fn files(root: &Path) -> Vec<(String, String)> {
        fn walk(root: &Path, dir: &Path, found: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(root, &path, found);
                } else {
                    let name = path.strip_prefix(root).unwrap().to_string_lossy();
                    let text = std::fs::read_to_string(&path).unwrap();
                    found.push((name.replace('\\', "/"), text));
                }
            }
        }
        let mut found = Vec::new();
        walk(root, root, &mut found);
        found.sort();
        found
    }

    fn expect(list: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut list: Vec<_> = list
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        list.sort();
        list
    }

    /// What a person keeps beside a portable copy, with names an update's clean-up once took.
    const THEIRS: [(&str, &str); 4] = [
        ("backup-2025.old/thesis.docx", "mine"),
        ("data/downloads.json", "mine"),
        ("notes.old", "mine"),
        ("sub/deep/config.old", "mine"),
    ];

    #[test]
    fn an_update_replaces_its_files_and_the_next_start_removes_only_those() {
        let root = tempfile::tempdir().unwrap();
        let (new, target) = (root.path().join("new"), root.path().join("app"));
        write(
            &new,
            &[
                ("mdm.exe", "new"),
                ("extension/manifest.json", "new"),
                ("data", "must not land"),
            ],
        );
        write(&target, &THEIRS);
        write(
            &target,
            &[("mdm.exe", "old"), ("extension/manifest.json", "old")],
        );
        replace_files(&new, &target, &["data"]).unwrap();
        let updated = [("extension/manifest.json", "new"), ("mdm.exe", "new")];
        let aside = [
            (".mdm-replaced/extension/manifest.json", "old"),
            (".mdm-replaced/mdm.exe", "old"),
        ];
        assert_eq!(
            files(&target),
            expect(&[&THEIRS[..], &updated, &aside].concat())
        );
        clear_replaced(&target);
        assert_eq!(files(&target), expect(&[&THEIRS[..], &updated].concat()));
        assert!(!target.join(REPLACED).exists());
        // The starts after it have nothing to remove.
        clear_replaced(&target);
        assert_eq!(files(&target), expect(&[&THEIRS[..], &updated].concat()));
    }

    /// One file that can't be put in place (an antivirus, a file in the way) and the folder is as
    /// it was, the files replaced before it too: the program in it starts again.
    #[test]
    fn an_update_that_fails_leaves_the_folder_as_it_was() {
        let root = tempfile::tempdir().unwrap();
        let (new, target) = (root.path().join("new"), root.path().join("app"));
        let names = ["a.exe", "b.exe", "c.exe", "d.exe", "extension/x.js"];
        write(&target, &THEIRS);
        for name in names {
            write(&new, &[(name, "new")]);
            write(&target, &[(name, "old")]);
        }
        write(&new, &[("added-1.txt", "new"), ("zz-added.txt", "new")]);
        // In the way of where c.exe is moved to: a folder that isn't empty.
        write(&target, &[(".mdm-replaced/c.exe/in-the-way", "x")]);
        let before = files(&target);
        replace_files(&new, &target, &[]).unwrap_err();
        assert_eq!(files(&target), before);
        // Out of the way, the same update goes through, in the same session.
        std::fs::remove_dir_all(target.join(REPLACED)).unwrap();
        for name in names {
            write(&new, &[(name, "new")]);
        }
        replace_files(&new, &target, &[]).unwrap();
        clear_replaced(&target);
        for name in names {
            assert_eq!(std::fs::read_to_string(target.join(name)).unwrap(), "new");
        }
    }

    /// An update ended between moving a file away and putting the new one in place left the
    /// only copy in the folder the next start empties: it goes back instead.
    #[test]
    fn a_replaced_file_with_nothing_in_its_place_goes_back() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path();
        write(
            target,
            &[
                ("mdm.exe", "new"),
                (".mdm-replaced/mdm.exe", "old"),
                (".mdm-replaced/mdm-nmhost.exe", "old"),
                (".mdm-replaced/extension/background.js", "old"),
            ],
        );
        std::fs::create_dir(target.join("extension")).unwrap();
        clear_replaced(target);
        assert_eq!(
            files(target),
            expect(&[
                ("extension/background.js", "old"),
                ("mdm-nmhost.exe", "old"),
                ("mdm.exe", "new"),
            ])
        );
        assert!(!target.join(REPLACED).exists());
    }

    /// The disk a test's update runs on.
    #[derive(Clone, Copy, Debug)]
    struct Disk {
        /// False: FAT32 and exFAT, where a file has one name only.
        hard_links: bool,
        /// The update's folder is on another drive: its files are copied, not moved.
        other_drive: bool,
        /// The program's name can't be given to another file while it runs (Windows, for a file
        /// with one name).
        busy: bool,
    }

    const NTFS: Disk = Disk {
        hard_links: true,
        other_drive: false,
        busy: false,
    };
    const DISKS: [Disk; 3] = [
        NTFS,
        Disk {
            other_drive: true,
            ..NTFS
        },
        Disk {
            hard_links: false,
            other_drive: true,
            busy: false,
        },
    ];

    /// What a step met: nothing, the computer's end (nothing after it runs), or an error.
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Meets {
        End,
        Error,
        /// From this step on nothing more fits.
        FullDisk,
    }

    /// Run `work` on `disk` until step number `at` (from 0), which meets `what`. The result, or
    /// None when it was ended there; and the step met, None when there are fewer.
    fn until<T>(
        disk: Disk,
        what: Meets,
        at: usize,
        work: impl FnOnce() -> T,
    ) -> (Option<T>, Option<String>) {
        let met = std::rc::Rc::new(std::cell::RefCell::new(None));
        let (seen, mut step) = (met.clone(), 0);
        disk::BEFORE.set(Some(Box::new(move |name, from, to| {
            let here = step == at;
            let after = step >= at;
            step += 1;
            if here {
                *seen.borrow_mut() = Some(format!("{at}: {name} {}", to.display()));
            }
            match what {
                Meets::End if here => std::panic::resume_unwind(Box::new("ended")),
                Meets::Error if here => return Err(std::io::ErrorKind::PermissionDenied.into()),
                Meets::FullDisk if after && (name.starts_with("copy") || name == "write") => {
                    return Err(std::io::ErrorKind::StorageFull.into());
                }
                _ => {}
            }
            if name == "hard link" && !disk.hard_links {
                return Err(std::io::ErrorKind::Unsupported.into());
            }
            if name == "rename" {
                if disk.other_drive && from.components().any(|c| c.as_os_str() == "updates") {
                    return Err(std::io::ErrorKind::CrossesDevices.into());
                }
                let program = to
                    .file_name()
                    .is_some_and(|n| PROGRAMS.iter().any(|p| n == *p));
                if disk.busy && program && to.parent().unwrap().ends_with("app") && to.exists() {
                    return Err(std::io::ErrorKind::PermissionDenied.into());
                }
            }
            Ok(())
        })));
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
        disk::BEFORE.set(None);
        let met = met.borrow_mut().take();
        (done.ok(), met)
    }

    /// A portable copy in `app` and its update unpacked in `updates/new`, as the Windows zip's
    /// (`program` 0) or the Linux tar.gz's (1): the folder as it is, and as it is once updated.
    #[allow(clippy::type_complexity)]
    fn portable_copy(
        root: &Path,
        program: usize,
    ) -> (
        PathBuf,
        PathBuf,
        Vec<(String, String)>,
        Vec<(String, String)>,
    ) {
        let (new, app) = (root.join("updates/new"), root.join("app"));
        let both: &[&str] = if program == 0 {
            &[
                "misterdownloadmanager-nmhost.exe",
                "LICENSE.txt",
                "extension/chromium/background.js",
            ]
        } else {
            &[
                "misterdownloadmanager-nmhost",
                "mdm-firefox.xpi",
                "extension-chromium/background.js",
            ]
        };
        for name in both.iter().chain([&PROGRAMS[program]]) {
            write(&app, &[(name, "the old file")]);
            write(&new, &[(name, "the new file")]);
        }
        write(&app, &THEIRS);
        // Only in the new version: one before the program's name and one after it.
        let added = [("ffmpeg/ffmpeg.zip", "added"), ("zz-added.txt", "added")];
        write(&new, &added);
        let before = files(&app);
        let mut after = before.clone();
        for (_, text) in after.iter_mut().filter(|(_, t)| t == "the old file") {
            *text = "the new file".into();
        }
        after.extend(expect(&added));
        after.sort();
        (new, app, before, after)
    }

    /// The program is there and whole, as it was or as the update brings it: MDM starts.
    fn starts(app: &Path, program: usize) -> Result<(), String> {
        match std::fs::read_to_string(app.join(PROGRAMS[program])) {
            Ok(t) if t == "the old file" || t == "the new file" => Ok(()),
            Ok(t) => Err(format!("the program is {t:?}")),
            Err(e) => Err(format!("no program ({e})")),
        }
    }

    /// The computer stops (a power cut, MDM ended) at any step of a portable copy's update, or at
    /// any step of the repair that follows: the program is there and whole, and the next start
    /// leaves one version's files, never some of each, and nothing of the person's touched.
    #[test]
    fn an_update_stopped_at_any_step_leaves_a_program_that_starts() {
        let mut wrong = Vec::new();
        for (disk, program) in DISKS.into_iter().flat_map(|d| [(d, 0), (d, 1)]) {
            'steps: for at in 0.. {
                for again in 0.. {
                    let root = tempfile::tempdir().unwrap();
                    let (new, app, before, after) = portable_copy(root.path(), program);
                    let (_, step) = until(disk, Meets::End, at, || {
                        replace_files(&new, &app, &["data"])
                    });
                    let mut check = |when: &str, whole: bool| {
                        let now = files(&app);
                        let what = match starts(&app, program) {
                            Err(e) => e,
                            Ok(()) if whole && now != before && now != after => {
                                format!("files of both versions: {now:?}")
                            }
                            Ok(()) => return,
                        };
                        let step = step.as_deref().unwrap_or("none").replace('\\', "/");
                        let step =
                            step.replace(&root.path().display().to_string().replace('\\', "/"), "");
                        wrong.push(format!(
                            "{} on {disk:?}, stopped before step {step}{when}: {what}",
                            PROGRAMS[program]
                        ));
                    };
                    check("", false);
                    let (_, repair) = until(disk, Meets::End, again, || clear_replaced(&app));
                    check(", and the next start's repair too", false);
                    clear_replaced(&app);
                    check(", then started", true);
                    if step.is_none() {
                        assert_eq!(files(&app), after, "{disk:?}: an update that isn't stopped");
                    }
                    // The repair is the same for the tar.gz.
                    if repair.is_none() || program == 1 {
                        if step.is_none() {
                            break 'steps;
                        }
                        break;
                    }
                }
            }
        }
        wrong.dedup();
        assert!(
            wrong.is_empty(),
            "{} stops:\n{}",
            wrong.len(),
            wrong.join("\n")
        );
    }

    /// Any one step fails (an antivirus holds a file), or the disk is full from a step on: the
    /// update is in place whole, or it says it failed and the folder is as it was.
    #[test]
    fn an_update_with_a_failing_step_or_a_full_disk_leaves_one_version() {
        for (disk, program) in DISKS.into_iter().flat_map(|d| [(d, 0), (d, 1)]) {
            for what in [Meets::Error, Meets::FullDisk] {
                for at in 0.. {
                    let root = tempfile::tempdir().unwrap();
                    let (new, app, before, after) = portable_copy(root.path(), program);
                    let (done, step) =
                        until(disk, what, at, || replace_files(&new, &app, &["data"]));
                    let at = format!("{what:?} on {disk:?} at step {step:?}: {done:?}");
                    starts(&app, program).unwrap_or_else(|e| panic!("{at}: {e}"));
                    let want = if done.unwrap().is_ok() { after } else { before };
                    clear_replaced(&app);
                    assert_eq!(files(&app), want, "{at}");
                    if step.is_none() {
                        break;
                    }
                }
            }
        }
    }

    /// Windows on a drive without hard links (a USB stick): a running program's name can't be
    /// given to the new one directly, so one step has nothing there. The old program is whole in
    /// [`REPLACED`] then, and every other step leaves a program that starts.
    #[test]
    fn without_hard_links_a_running_program_is_away_for_one_step_only() {
        let disk = Disk {
            hard_links: false,
            other_drive: true,
            busy: true,
        };
        let mut away = Vec::new();
        for at in 0.. {
            let root = tempfile::tempdir().unwrap();
            let (new, app, before, after) = portable_copy(root.path(), 0);
            let (_, step) = until(disk, Meets::End, at, || {
                replace_files(&new, &app, &["data"])
            });
            if let Err(e) = starts(&app, 0) {
                let kept = std::fs::read_to_string(app.join(REPLACED).join(PROGRAMS[0]));
                assert_eq!(kept.unwrap(), "the old file", "{step:?}: {e}");
                away.push(step.clone());
            }
            clear_replaced(&app);
            let now = files(&app);
            assert!(now == before || now == after, "{step:?}: {now:?}");
            if step.is_none() {
                assert_eq!(now, after);
                break;
            }
        }
        assert_eq!(away.len(), 1, "{away:?}");
    }

    /// The same with real programs running from the folder, MDM's and the browser's host, which
    /// is what Windows lets be moved but not replaced: MDM ended at any step, what is left starts.
    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn a_running_copys_update_stopped_at_any_step_leaves_a_program_that_starts() {
        use std::process::{Command, Stdio};
        let (program, host) = if cfg!(windows) {
            (PROGRAMS[0], "misterdownloadmanager-nmhost.exe")
        } else {
            (PROGRAMS[1], "misterdownloadmanager-nmhost")
        };
        // A shell: it waits while its input is open, and `exit 7` says that it started.
        let shell = if cfg!(windows) {
            let system = std::env::var_os("SystemRoot").unwrap();
            std::fs::read(Path::new(&system).join("System32").join("cmd.exe")).unwrap()
        } else {
            std::fs::read("/bin/sh").unwrap()
        };
        let new_shell = [&shell[..], b"the new version"].concat();
        let put = |path: &Path, bytes: &[u8]| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        };
        let run = |path: &Path| {
            Command::new(path)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .unwrap()
        };
        let mut wrong = Vec::new();
        for at in 0.. {
            let root = tempfile::tempdir().unwrap();
            let (new, app) = (root.path().join("updates/new"), root.path().join("app"));
            for name in [program, host] {
                put(&app.join(name), &shell);
                put(&new.join(name), &new_shell);
            }
            let (mut mdm, mut browsers) = (run(&app.join(program)), run(&app.join(host)));
            let (_, step) = until(NTFS, Meets::End, at, || replace_files(&new, &app, &[]));
            mdm.kill().unwrap();
            mdm.wait().unwrap();
            let started = Command::new(app.join(program))
                .args([if cfg!(windows) { "/c" } else { "-c" }, "exit 7"])
                .status()
                .map(|s| s.code());
            // The browser still runs its host at the next start, and has ended by the one after.
            clear_replaced(&app);
            let first = [program, host].map(|n| std::fs::read(app.join(n)).ok());
            browsers.kill().unwrap();
            browsers.wait().unwrap();
            clear_replaced(&app);
            let left = std::fs::read_dir(&app).unwrap().count();
            let whole = first[0] == first[1]
                && (first[0].as_ref() == Some(&shell) || first[0].as_ref() == Some(&new_shell));
            if !matches!(started, Ok(Some(7))) || !whole || left != 2 {
                let sizes = first.each_ref().map(|f| f.as_ref().map(Vec::len));
                wrong.push(format!(
                    "stopped before step {step:?}: started {started:?}; the program and the host \
                     after the next start: {sizes:?} bytes of {} or {}; {left} names left",
                    shell.len(),
                    new_shell.len()
                ));
            }
            if step.is_none() {
                assert_eq!(first[0].as_ref(), Some(&new_shell));
                break;
            }
        }
        assert!(
            wrong.is_empty(),
            "{} stops:\n{}",
            wrong.len(),
            wrong.join("\n")
        );
    }

    /// Earlier versions' updates left `<name>.old` files: only the package's own go, beside what replaced
    /// them.
    #[test]
    fn after_an_older_versions_update_only_the_packages_own_names_go() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path();
        let stay = [
            ("misterdownloadmanager.exe", "new"),
            ("LICENSE.txt", "new"),
            ("extension/chromium/background.js", "new"),
            // Nothing replaced these, so no update set them aside.
            ("misterdownloadmanager-cli.exe.old", "mine"),
            ("extension/chromium/orphan.old", "mine"),
            ("misterdownloadmanager-settings.old", "mine"),
        ];
        write(target, &[&THEIRS[..], &stay].concat());
        write(
            target,
            &[
                ("misterdownloadmanager.exe.old", "old"),
                ("LICENSE.txt.old", "old"),
                ("extension/chromium/background.js.old", "old"),
            ],
        );
        remove_old_names(target);
        assert_eq!(files(target), expect(&[&THEIRS[..], &stay].concat()));
    }

    /// A program still running (Windows won't delete it, but lets it move): out of the way now,
    /// removed by a start after it ended.
    #[cfg(windows)]
    #[test]
    fn a_replaced_program_still_running_goes_at_a_later_start() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path();
        let (host, old) = (OWN_FILES[1], format!("{}.old", OWN_FILES[1]));
        write(target, &[(host, "new")]);
        // Any program that waits: run from the file, as the browser runs its host.
        let system = std::env::var_os("SystemRoot").unwrap();
        std::fs::copy(
            Path::new(&system).join("System32").join("cmd.exe"),
            target.join(&old),
        )
        .unwrap();
        let mut running = std::process::Command::new(target.join(&old))
            .arg("/k")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        remove_old_names(target);
        assert!(!target.join(&old).exists());
        assert!(target.join(REPLACED).join(host).exists());
        clear_replaced(target);
        assert!(target.join(REPLACED).join(host).exists(), "still running");
        running.kill().unwrap();
        running.wait().unwrap();
        clear_replaced(target);
        assert_eq!(files(target), expect(&[(host, "new")]));
    }

    #[test]
    fn a_program_an_update_moved_away_still_knows_its_place() {
        let place = PathBuf::from("/opt/mdm/misterdownloadmanager");
        let moved = PathBuf::from("/opt/mdm/.mdm-replaced/misterdownloadmanager");
        assert_eq!(program_place(moved), place);
        assert_eq!(program_place(place.clone()), place);
        let replaced = PathBuf::from("/opt/mdm/misterdownloadmanager (deleted)");
        let linux = cfg!(target_os = "linux");
        assert_eq!(
            program_place(replaced.clone()),
            if linux { place } else { replaced }
        );
    }

    /// The package's own names are the build scripts'.
    #[test]
    fn the_packages_own_names_are_the_build_scripts() {
        let ps1 = include_str!("../../../tools/installer/build.ps1").replace("\r\n", "\n");
        let programs = ps1.split_once("$programs = ").unwrap().1;
        let programs: Vec<&str> = programs
            .split_once("\n\n")
            .unwrap()
            .0
            .split(',')
            .map(|p| p.trim().trim_matches('"'))
            .collect();
        assert_eq!(programs, OWN_FILES[..4]);
        assert!(
            ps1.contains("foreach ($exe in $programs) { Copy-Item (Join-Path $bin $exe) $stage }")
        );
        for name in ["LICENSE.txt", "ATTRIBUTION.txt", r"extension\chromium"] {
            assert!(
                ps1.contains(&format!(r#"(Join-Path $stage "{name}")"#)),
                "{name}"
            );
        }
        let sh = include_str!("../../../tools/installer/build-linux.sh").replace("\r\n", "\n");
        assert!(sh.contains(&format!("programs=({})", OWN_FILES[6..10].join(" "))));
        assert!(sh.contains(r#""$plain/extension-chromium""#));
        assert!(sh.contains(r#"mdm-firefox.xpi" "$plain/""#));
        assert!(sh.contains(r#"cp "$root/LICENSE" "$root/ATTRIBUTION.md" "$plain/""#));
    }

    #[test]
    fn a_zip_unpacks_into_its_folder_and_nothing_climbs_out() {
        use std::io::Write;
        let root = tempfile::tempdir().unwrap();
        let zip_path = root.path().join("r.zip");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        w.start_file("MisterDownloadManager-9.9.9-x64/mdm.exe", opts)
            .unwrap();
        w.write_all(b"exe").unwrap();
        w.start_file("../escape.txt", opts).unwrap();
        w.write_all(b"no").unwrap();
        w.finish().unwrap();
        let out = root.path().join("out");
        unzip(&zip_path, &out).unwrap();
        let folder = single_folder(&out);
        assert_eq!(std::fs::read(folder.join("mdm.exe")).unwrap(), b"exe");
        assert!(!root.path().join("escape.txt").exists());
    }
}
