//! Updating in place (Help → Check for updates → Update now): this copy's release file, fetched
//! and checked in the background (`mdm_tools::update`: the release's signed checksum list), then
//! put where this copy is, on a thread of its own too (unpacking, `tar`, `hdiutil`, `ditto`: the
//! window's thread waits for none of them, #222). MDM closes for it; the new copy starts with
//! `/updated`, waits for the old one to be gone, and removes what the update set aside.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mdm_tools::update::{Arch, Install, Progress, WINDOWS_7};

/// The switch the updated copy starts with.
pub const UPDATED: &str = "/updated";

/// What follows once the file is in place.
#[derive(Debug)]
pub enum Next {
    /// MDM closes once this has started: the new copy (or the installer, which starts it).
    /// Started on the worker, but only when not cancelled meanwhile ([`Job::drop`]: closing the
    /// window starts nothing).
    Restart,
    /// Handed to the system's package installer (a .deb or .rpm): MDM stays open.
    Opened,
}

/// The release file this copy updates from, when `assets` (name, address) has it (by either of
/// its names, [`Install::assets`]: the one for this build's own processor, x64, ARM64 or 32-bit,
/// and Windows 7's own files for its build) and the signature of the release's checksum list.
pub fn asset_for(install: Install, version: &str, assets: &[(String, String)]) -> Option<String> {
    asset_of(install, Arch::THIS, WINDOWS_7, version, assets)
}

/// Whether this copy should offer, once, to become the regular one: it is Windows 7's build
/// (docs/windows-7.md), and this PC runs Windows 10 or later, where the regular build draws with
/// Direct3D 12 and has the browser-like connection. Windows 8 and 8.1 keep Windows 7's build:
/// the regular one needs Windows 10.
pub fn offers_switch() -> bool {
    #[cfg(windows)]
    {
        WINDOWS_7 && crate::win32::windows_10_or_later()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// The regular build's release file that replaces this Windows 7 copy, the same kind of copy for
/// the same processor ([`offers_switch`]): the installer's setup over the installed one (the same
/// AppId, the same folder), a zip's files over the zip's. The list and settings stay where they
/// are, as in any update.
pub fn regular_asset_for(
    install: Install,
    version: &str,
    assets: &[(String, String)],
) -> Option<String> {
    asset_of(install, Arch::THIS, false, version, assets)
}

/// [`asset_for`] for a copy built for `arch`, for Windows 10 or later.
#[cfg(test)]
fn asset_on(
    install: Install,
    arch: Option<Arch>,
    version: &str,
    assets: &[(String, String)],
) -> Option<String> {
    asset_of(install, arch, false, version, assets)
}

/// [`asset_for`] for a copy built for `arch`, Windows 7's build if `windows_7`.
fn asset_of(
    install: Install,
    arch: Option<Arch>,
    windows_7: bool,
    version: &str,
    assets: &[(String, String)],
) -> Option<String> {
    let has = |n: &str| assets.iter().any(|(a, _)| a == n);
    if !(has("SHA256SUMS.txt") && has("SHA256SUMS.txt.sig")) {
        return None;
    }
    install
        .assets_of(arch, windows_7, version)
        .into_iter()
        .find(|n| has(n))
}

/// Where update files are kept until the next start.
pub(crate) fn folder() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join("updates"))
}

/// A release file on its way: its progress, then the checked file put in place ([`apply`]), or
/// why not. Dropped (Cancel, the window closed), it stops.
pub struct Job {
    pub progress: Arc<Progress>,
    slot: Arc<Mutex<Option<Result<Next, String>>>>,
    /// The file is downloaded and being put in place (Cancel can't stop that).
    installing: Arc<AtomicBool>,
    cancelled: Arc<AtomicBool>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        self.task.abort();
    }
}

impl Job {
    pub fn start(
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        install: Install,
        assets: Vec<(String, String)>,
        name: String,
    ) -> Job {
        let progress = Arc::new(Progress::default());
        let slot = Arc::new(Mutex::new(None));
        let installing = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::new(AtomicBool::new(false));
        let (p, out, busy, canc, ctx) = (
            progress.clone(),
            slot.clone(),
            installing.clone(),
            cancelled.clone(),
            ctx.clone(),
        );
        // Repaint while it runs, for the progress bar.
        let ticker = ctx.clone();
        let net = crate::settings::own_net();
        let task = rt.spawn(async move {
            let fetched = match folder() {
                Some(dir) => mdm_tools::update::fetch(&assets, &name, &dir, &net, &p)
                    .await
                    .map_err(|e| e.to_string()),
                None => Err("no data folder".into()),
            };
            let res = match fetched {
                Ok(file) => {
                    busy.store(true, Ordering::Release);
                    ctx.request_repaint();
                    tokio::task::spawn_blocking(move || apply(install, &file, &canc))
                        .await
                        .map_err(|e| e.to_string())
                        .and_then(|r| r)
                }
                Err(e) => Err(e),
            };
            *out.lock().unwrap() = Some(res);
            ctx.request_repaint();
        });
        ticker.request_repaint_after(Duration::from_millis(200));
        Job {
            progress,
            slot,
            installing,
            cancelled,
            task,
        }
    }

    /// The update put in place (what follows), or why not, once it ended.
    pub fn result(&self) -> Option<Result<Next, String>> {
        self.slot.lock().unwrap().take()
    }

    /// The file is downloaded and being put in place.
    pub fn installing(&self) -> bool {
        self.installing.load(Ordering::Acquire)
    }
}

/// The folder a zip or a tar.gz is unpacked into, in [`folder`]: there until the next start.
const UNPACKED: &str = "new";
/// The one earlier versions (0.5.2, 0.6.0's previews) unpacked into: it says one of them made the
/// update.
const OLDER_UNPACKED: &str = "unpacked";

/// Put `file` (checked) in place of this `install`. Long (unpacking, copying, programs waited
/// for): never on the window's thread ([`Job`] runs it).
fn apply(install: Install, file: &Path, cancelled: &AtomicBool) -> Result<Next, String> {
    // Tests only (feature `test-update`): "Installing the update..." held this many seconds.
    #[cfg(feature = "test-update")]
    if let Some(secs) = std::env::var("MDM_TEST_UPDATE_HOLD")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
    {
        std::thread::sleep(Duration::from_secs(secs));
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = mdm_tools::update::program_place(exe);
    let dir = exe.parent().ok_or("no program folder")?.to_owned();
    let unpack_dir = || -> Result<PathBuf, String> {
        let d = folder().ok_or("no data folder")?.join(UNPACKED);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        Ok(d)
    };
    let restart = |program: &Path| -> Result<Next, String> {
        if cancelled.load(Ordering::Acquire) {
            return Err("cancelled".into());
        }
        let mut cmd = Command::new(program);
        cmd.arg(UPDATED);
        cmd.spawn().map_err(|e| e.to_string())?;
        Ok(Next::Restart)
    };
    match install {
        // The installer closes MDM itself (/exit), installs where it was (the same install
        // mode), and starts it again (/relaunch, tools/installer/mdm.iss).
        Install::Installer => {
            if cancelled.load(Ordering::Acquire) {
                return Err("cancelled".into());
            }
            let mut cmd = Command::new(file);
            cmd.args([
                "/VERYSILENT",
                "/SUPPRESSMSGBOXES",
                "/NORESTART",
                "/relaunch=1",
            ]);
            cmd.spawn().map_err(|e| e.to_string())?;
            Ok(Next::Restart)
        }
        Install::PortableZip | Install::PlainZip => {
            let out = unpack_dir()?;
            mdm_tools::update::unzip(file, &out).map_err(|e| e.to_string())?;
            let new = mdm_tools::update::single_folder(&out);
            // A portable copy's list and settings stay where they are.
            mdm_tools::update::replace_files(&new, &dir, &["data"]).map_err(|e| e.to_string())?;
            restart(&exe)
        }
        Install::TarGz => {
            let out = unpack_dir()?;
            let ok = Command::new("tar")
                .arg("-xzf")
                .arg(file)
                .arg("-C")
                .arg(&out)
                .status()
                .is_ok_and(|s| s.success());
            if !ok {
                return Err("couldn't unpack the update".into());
            }
            let new = mdm_tools::update::single_folder(&out);
            mdm_tools::update::replace_files(&new, &dir, &[]).map_err(|e| e.to_string())?;
            restart(&exe)
        }
        Install::AppImage => {
            let target = std::env::var_os("APPIMAGE")
                .map(PathBuf::from)
                .ok_or("not running as an AppImage")?;
            let staged = target.with_extension("AppImage.new");
            std::fs::copy(file, &staged).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))
                    .map_err(|e| e.to_string())?;
            }
            std::fs::rename(&staged, &target).map_err(|e| e.to_string())?;
            restart(&target)
        }
        Install::Dmg => {
            let bundle = mdm_tools::update::app_bundle(&exe).ok_or("not in an app bundle")?;
            let mount = folder().ok_or("no data folder")?.join("mount");
            std::fs::create_dir_all(&mount).map_err(|e| e.to_string())?;
            let run = |c: &mut Command| c.status().is_ok_and(|s| s.success());
            if !run(Command::new("hdiutil")
                .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
                .arg(&mount)
                .arg(file))
            {
                return Err("couldn't open the update's disk image".into());
            }
            let name = bundle.file_name().ok_or("no app name")?.to_owned();
            let staged = bundle.with_extension("app.new");
            let _ = std::fs::remove_dir_all(&staged);
            let copied = run(Command::new("ditto")
                .arg("--noqtn")
                .arg(mount.join(&name))
                .arg(&staged));
            run(Command::new("hdiutil").arg("detach").arg(&mount));
            if !copied {
                let _ = std::fs::remove_dir_all(&staged);
                return Err("couldn't copy the new app".into());
            }
            #[cfg(target_os = "macos")]
            let swap = crate::unix::swap_places;
            // Only a Mac has this kind of copy; the tests run everywhere.
            #[cfg(not(target_os = "macos"))]
            let swap = |_: &Path, _: &Path| Ok(false);
            put_app(
                &bundle,
                &staged,
                cancelled,
                &swap,
                &|from, to| std::fs::rename(from, to),
                &|app| {
                    let mut cmd = Command::new("open");
                    cmd.arg("-n").arg(app).args(["--args", UPDATED]);
                    cmd.spawn().map(|_| ())
                },
            )
        }
        // Installing a package needs the administrator: the system's installer asks.
        Install::Deb | Install::Rpm => {
            if cancelled.load(Ordering::Acquire) {
                return Err("cancelled".into());
            }
            open::that_detached(file).map_err(|e| e.to_string())?;
            Ok(Next::Opened)
        }
        Install::System => Err("installed by the system's package manager: update it there".into()),
        Install::Source => Err("built from source: update it from the repository".into()),
    }
}

/// A Mac's update, once the new app is copied beside the old one: `staged` takes `bundle`'s place
/// ([`replace_app`]) and is started. Cancelled before that, the old app stays and the copy goes;
/// cancelled after it, the new app is in place but isn't started.
fn put_app(
    bundle: &Path,
    staged: &Path,
    cancelled: &AtomicBool,
    swap: &dyn Fn(&Path, &Path) -> std::io::Result<bool>,
    rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
    start: &dyn Fn(&Path) -> std::io::Result<()>,
) -> Result<Next, String> {
    if cancelled.load(Ordering::Acquire) {
        let _ = std::fs::remove_dir_all(staged);
        return Err("cancelled".into());
    }
    if let Err(e) = replace_app(bundle, staged, swap, rename) {
        // With no app in its place, the new copy may be the one the person needs: it stays.
        if bundle.exists() {
            let _ = std::fs::remove_dir_all(staged);
        }
        return Err(e.to_string());
    }
    if cancelled.load(Ordering::Acquire) {
        return Err("cancelled".into());
    }
    start(bundle).map_err(|e| e.to_string())?;
    Ok(Next::Restart)
}

/// The app at `bundle` replaced by `staged`; the old one ends as `.app.old`, which the next start
/// removes ([`tidy`]). MDM can end between any two lines here, so the new app first takes the
/// `.app.old` name and then trades places with the old one in one step (`swap`, which says false
/// where the volume can't): a complete app is at `bundle` all along.
fn replace_app(
    bundle: &Path,
    staged: &Path,
    swap: &dyn Fn(&Path, &Path) -> std::io::Result<bool>,
    rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let old = bundle.with_extension("app.old");
    if !bundle.exists() {
        // An earlier update stopped half-way: `.app.old` may be the only app left, so it stays
        // until the new one is in place.
        return rename(staged, bundle);
    }
    let _ = std::fs::remove_dir_all(&old);
    rename(staged, &old)?;
    match swap(&old, bundle) {
        Ok(true) => return Ok(()),
        Ok(false) => rename(&old, staged)?,
        Err(e) => {
            let _ = rename(&old, staged);
            return Err(e);
        }
    }
    // Two steps, on a volume that can't swap: the old app comes back if the second one fails.
    rename(bundle, &old)?;
    if let Err(e) = rename(staged, bundle) {
        let _ = rename(&old, bundle);
        return Err(e);
    }
    Ok(())
}

/// The single-instance lock for a copy started by an update (`/updated`): the old copy may
/// still be saving and closing, so it is waited for (up to 20 s).
pub fn lock_after_update() -> Option<std::fs::File> {
    let start = Instant::now();
    loop {
        if let Some(lock) = mdm_ipc::instance_lock() {
            return Some(lock);
        }
        if start.elapsed() > Duration::from_secs(20) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// At start, once this is the running copy: what an update set aside (the old programs, a
/// Mac's old app) and its downloaded files are removed. `after_update`: this start is an
/// update's restart ([`UPDATED`]).
pub fn tidy(after_update: bool) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if let Some(dir) = exe.parent() {
        tidy_programs(dir, folder().as_deref(), after_update);
    }
    if let Some(bundle) = mdm_tools::update::app_bundle(&exe) {
        let _ = std::fs::remove_dir_all(bundle.with_extension("app.old"));
    }
    if let Some(dir) = folder() {
        // A running installer (it starts the new copy before it ends) keeps its file: the next
        // start removes it.
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// In the program's folder `dir`, only what an update itself set aside goes, never a file or a
/// folder told by the end of its name: it may be the person's. Earlier versions renamed
/// the files they replaced in place: an update one of them made is told by its [`OLDER_UNPACKED`]
/// folder in `updates`, at the restart it ends with.
fn tidy_programs(dir: &Path, updates: Option<&Path>, after_update: bool) {
    mdm_tools::update::clear_replaced(dir);
    if after_update && updates.is_some_and(|u| u.join(OLDER_UNPACKED).is_dir()) {
        mdm_tools::update::remove_old_names(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const X64: Option<Arch> = Some(Arch::X64);

    /// The `.old` files an older MDM's update left go at the restart it ends with, and at no
    /// other: not at an ordinary start, nor at the restart of an update this MDM made, when one
    /// beside the program is a copy the person kept.
    #[test]
    fn old_names_go_only_after_an_older_versions_update() {
        let root = tempfile::tempdir().unwrap();
        let (dir, updates) = (root.path().join("app"), root.path().join("updates"));
        let old = dir.join("misterdownloadmanager.exe.old");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("misterdownloadmanager.exe"), "new").unwrap();
        std::fs::write(&old, "old").unwrap();
        tidy_programs(&dir, None, true);
        std::fs::create_dir_all(updates.join(UNPACKED)).unwrap();
        tidy_programs(&dir, Some(&updates), true);
        std::fs::create_dir_all(updates.join(OLDER_UNPACKED)).unwrap();
        tidy_programs(&dir, Some(&updates), false);
        assert!(old.exists());
        tidy_programs(&dir, Some(&updates), true);
        assert!(!old.exists());
        assert!(dir.join("misterdownloadmanager.exe").exists());
    }

    #[test]
    fn only_a_signed_release_with_this_copys_file_updates_it() {
        let a = |names: &[&str]| -> Vec<(String, String)> {
            names
                .iter()
                .map(|n| (n.to_string(), format!("https://x/{n}")))
                .collect()
        };
        let full = a(&[
            "MisterDownloadManager-0.2.2-setup.exe",
            "SHA256SUMS.txt",
            "SHA256SUMS.txt.sig",
        ]);
        assert_eq!(
            asset_on(Install::Installer, X64, "0.2.2", &full).as_deref(),
            Some("MisterDownloadManager-0.2.2-setup.exe")
        );
        // An unsigned release, another kind's file, a build from source: no.
        let unsigned = a(&["MisterDownloadManager-0.2.2-setup.exe", "SHA256SUMS.txt"]);
        assert_eq!(asset_on(Install::Installer, X64, "0.2.2", &unsigned), None);
        assert_eq!(asset_on(Install::PortableZip, X64, "0.2.2", &full), None);
        assert_eq!(asset_on(Install::Source, X64, "0.2.2", &full), None);
    }

    /// Linux's and macOS's files lose "-experimental" in a release: a copy finds its file by
    /// either name, the plain one first.
    #[test]
    fn a_release_names_linux_files_either_way() {
        let release = |names: &[&str]| -> Vec<(String, String)> {
            names
                .iter()
                .chain(&["SHA256SUMS.txt", "SHA256SUMS.txt.sig"])
                .map(|n| (n.to_string(), format!("https://x/{n}")))
                .collect()
        };
        let old = "MisterDownloadManager-0.3.0-linux-x86_64-experimental.AppImage";
        let new = "MisterDownloadManager-0.3.0-linux-x86_64.AppImage";
        let deb = "MisterDownloadManager-0.3.0-linux-x86_64.deb";
        for (assets, want) in [
            (release(&[old]), Some(old)),
            (release(&[new, deb]), Some(new)),
            (release(&[old, new]), Some(new)),
            (release(&[deb]), None),
        ] {
            assert_eq!(
                asset_on(Install::AppImage, X64, "0.3.0", &assets).as_deref(),
                want,
                "{assets:?}"
            );
        }
        assert_eq!(
            asset_on(Install::Deb, X64, "0.3.0", &release(&[new, deb])).as_deref(),
            Some(deb)
        );
        // Unsigned: neither.
        let unsigned = vec![(new.to_string(), format!("https://x/{new}"))];
        assert_eq!(asset_on(Install::AppImage, X64, "0.3.0", &unsigned), None);
    }

    /// A release with every processor's files: each copy takes its own processor's, an x64 copy
    /// run emulated on an ARM PC x64's (until the ARM build is installed).
    #[test]
    fn each_processor_takes_its_own_file() {
        let names = [
            "MisterDownloadManager-1.0.0-setup.exe",
            "MisterDownloadManager-1.0.0-setup-arm64.exe",
            "MisterDownloadManager-1.0.0-setup-x86.exe",
            "MisterDownloadManager-1.0.0-portable.zip",
            "MisterDownloadManager-1.0.0-portable-arm64.zip",
            "MisterDownloadManager-1.0.0-portable-x86.zip",
            "MisterDownloadManager-1.0.0-x64.zip",
            "MisterDownloadManager-1.0.0-arm64.zip",
            "MisterDownloadManager-1.0.0-x86.zip",
            "MisterDownloadManager-1.0.0-linux-x86_64.AppImage",
            "MisterDownloadManager-1.0.0-linux-arm64.AppImage",
            "MisterDownloadManager-1.0.0-linux-x86_64.deb",
            "MisterDownloadManager-1.0.0-linux-arm64.deb",
            "SHA256SUMS.txt",
            "SHA256SUMS.txt.sig",
        ];
        let assets: Vec<(String, String)> = names
            .iter()
            .map(|n| (n.to_string(), format!("https://x/{n}")))
            .collect();
        let (arm, x86) = (Some(Arch::Arm64), Some(Arch::X86));
        for (install, arch, want) in [
            (Install::Installer, X64, "setup.exe"),
            (Install::Installer, arm, "setup-arm64.exe"),
            (Install::Installer, x86, "setup-x86.exe"),
            (Install::PortableZip, X64, "portable.zip"),
            (Install::PortableZip, arm, "portable-arm64.zip"),
            (Install::PortableZip, x86, "portable-x86.zip"),
            (Install::PlainZip, X64, "x64.zip"),
            (Install::PlainZip, arm, "arm64.zip"),
            (Install::PlainZip, x86, "x86.zip"),
            (Install::AppImage, X64, "linux-x86_64.AppImage"),
            (Install::AppImage, arm, "linux-arm64.AppImage"),
            (Install::Deb, arm, "linux-arm64.deb"),
        ] {
            assert_eq!(
                asset_on(install, arch, "1.0.0", &assets).as_deref(),
                Some(format!("MisterDownloadManager-1.0.0-{want}").as_str()),
                "{install:?} {arch:?}"
            );
        }
        // A release from before the ARM builds: an ARM copy finds nothing to update to (the
        // release's page is offered), never x64's file.
        let x64_only: Vec<(String, String)> = assets
            .iter()
            .filter(|(n, _)| !n.contains("arm64") && !n.contains("x86."))
            .cloned()
            .collect();
        assert_eq!(asset_on(Install::Installer, arm, "1.0.0", &x64_only), None);
        assert_eq!(asset_on(Install::AppImage, arm, "1.0.0", &x64_only), None);
        // This build asks for its own processor's (Windows 7's build: see below).
        if !WINDOWS_7 {
            assert_eq!(
                asset_for(Install::Installer, "1.0.0", &assets),
                asset_on(Install::Installer, Arch::THIS, "1.0.0", &assets)
            );
        }
        // A release without Windows 7's files: a Windows 7 copy finds nothing to update to (the
        // release's page is offered), never the files that don't start on Windows 7.
        for install in [Install::Installer, Install::PortableZip, Install::PlainZip] {
            for arch in [X64, Some(Arch::X86)] {
                assert_eq!(asset_of(install, arch, true, "1.0.0", &assets), None);
            }
        }
    }

    /// A release with Windows 7's files too: a Windows 7 copy takes its own, every other copy
    /// its own as before.
    #[test]
    fn windows_7_copies_take_windows_7_files_only() {
        let names = [
            "MisterDownloadManager-1.0.0-setup.exe",
            "MisterDownloadManager-1.0.0-setup-x86.exe",
            "MisterDownloadManager-1.0.0-setup-win7-x64.exe",
            "MisterDownloadManager-1.0.0-setup-win7-x86.exe",
            "MisterDownloadManager-1.0.0-portable.zip",
            "MisterDownloadManager-1.0.0-portable-x86.zip",
            "MisterDownloadManager-1.0.0-portable-win7-x64.zip",
            "MisterDownloadManager-1.0.0-portable-win7-x86.zip",
            "MisterDownloadManager-1.0.0-x64.zip",
            "MisterDownloadManager-1.0.0-x86.zip",
            "MisterDownloadManager-1.0.0-win7-x64.zip",
            "MisterDownloadManager-1.0.0-win7-x86.zip",
            "SHA256SUMS.txt",
            "SHA256SUMS.txt.sig",
        ];
        let assets: Vec<(String, String)> = names
            .iter()
            .map(|n| (n.to_string(), format!("https://x/{n}")))
            .collect();
        let x86 = Some(Arch::X86);
        for (install, arch, win7, want) in [
            (Install::Installer, X64, true, "setup-win7-x64.exe"),
            (Install::Installer, x86, true, "setup-win7-x86.exe"),
            (Install::PortableZip, X64, true, "portable-win7-x64.zip"),
            (Install::PortableZip, x86, true, "portable-win7-x86.zip"),
            (Install::PlainZip, X64, true, "win7-x64.zip"),
            (Install::PlainZip, x86, true, "win7-x86.zip"),
            (Install::Installer, X64, false, "setup.exe"),
            (Install::Installer, x86, false, "setup-x86.exe"),
            (Install::PortableZip, X64, false, "portable.zip"),
            (Install::PlainZip, x86, false, "x86.zip"),
        ] {
            assert_eq!(
                asset_of(install, arch, win7, "1.0.0", &assets).as_deref(),
                Some(format!("MisterDownloadManager-1.0.0-{want}").as_str()),
                "{install:?} {arch:?} Windows 7: {win7}"
            );
        }
        // No Windows 7 build for ARM64.
        assert_eq!(
            asset_of(
                Install::Installer,
                Some(Arch::Arm64),
                true,
                "1.0.0",
                &assets
            ),
            None
        );
        // This build asks for its own kind's files.
        assert_eq!(
            asset_for(Install::Installer, "1.0.0", &assets),
            asset_of(Install::Installer, Arch::THIS, WINDOWS_7, "1.0.0", &assets)
        );
        // The switch from Windows 7's build to the regular one takes the regular files of the
        // same kind and processor, never Windows 7's.
        for install in [Install::Installer, Install::PortableZip, Install::PlainZip] {
            assert_eq!(
                regular_asset_for(install, "1.0.0", &assets),
                asset_of(install, Arch::THIS, false, "1.0.0", &assets)
            );
            assert!(
                regular_asset_for(install, "1.0.0", &assets).is_none_or(|n| !n.contains("win7")),
                "{install:?}"
            );
        }
        // Only Windows 7's build offers it, and only on Windows 10 or later.
        if !WINDOWS_7 {
            assert!(!offers_switch());
        }
    }

    #[test]
    fn dropped_before_apply_spawns_starts_nothing() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let cancelled = Arc::new(AtomicBool::new(false));
        let job = Job {
            progress: Arc::new(Progress::default()),
            slot: Arc::new(Mutex::new(None)),
            installing: Arc::new(AtomicBool::new(false)),
            cancelled: cancelled.clone(),
            task: rt.spawn(async {}),
        };
        assert!(!cancelled.load(Ordering::Acquire));
        drop(job);
        assert!(cancelled.load(Ordering::Acquire));

        let res = apply(Install::Installer, Path::new("setup.exe"), &cancelled);
        assert_eq!(res.unwrap_err(), "cancelled");
    }

    /// A Mac's Applications folder: the app, and its new version copied beside it.
    struct Apps {
        _root: tempfile::TempDir,
        bundle: PathBuf,
        staged: PathBuf,
        old: PathBuf,
    }

    impl Apps {
        fn new() -> Apps {
            let root = tempfile::tempdir().unwrap();
            let bundle = root.path().join("Mister Download Manager.app");
            let apps = Apps {
                staged: bundle.with_extension("app.new"),
                old: bundle.with_extension("app.old"),
                bundle,
                _root: root,
            };
            Apps::put(&apps.bundle, "old");
            Apps::put(&apps.staged, "new");
            apps
        }

        fn put(app: &Path, version: &str) {
            std::fs::create_dir_all(app.join("Contents")).unwrap();
            std::fs::write(app.join("Contents/version"), version).unwrap();
        }

        /// Which version is under each name: the app's, `.app.new`, `.app.old`.
        fn versions(&self) -> [Option<String>; 3] {
            [&self.bundle, &self.staged, &self.old]
                .map(|app| std::fs::read_to_string(app.join("Contents/version")).ok())
        }

        fn is(&self, bundle: Option<&str>, staged: Option<&str>, old: Option<&str>) {
            let want = [bundle, staged, old].map(|v| v.map(str::to_owned));
            assert_eq!(self.versions(), want, "[app, .app.new, .app.old]");
        }
    }

    /// The system's own swap on a Mac; elsewhere its result, for the steps around it.
    fn swap(a: &Path, b: &Path) -> std::io::Result<bool> {
        #[cfg(target_os = "macos")]
        return crate::unix::swap_places(a, b);
        #[cfg(not(target_os = "macos"))]
        {
            let aside = a.with_extension("aside");
            std::fs::rename(a, &aside)?;
            std::fs::rename(b, a)?;
            std::fs::rename(&aside, b)?;
            Ok(true)
        }
    }

    fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
        std::fs::rename(from, to)
    }

    /// #3651: whatever step MDM ends after, a complete app is under the app's name.
    #[test]
    fn a_macs_update_keeps_an_app_in_place_at_every_step() {
        let apps = Apps::new();
        let seen = std::cell::RefCell::new(Vec::new());
        let note = || seen.borrow_mut().push(apps.versions()[0].clone());
        let started = std::cell::Cell::new(0);
        let res = put_app(
            &apps.bundle,
            &apps.staged,
            &AtomicBool::new(false),
            &|a, b| swap(a, b).inspect(|_| note()),
            &|from, to| rename(from, to).inspect(|()| note()),
            &|app| {
                assert_eq!(app, apps.bundle);
                started.set(started.get() + 1);
                Ok(())
            },
        );
        assert!(matches!(res, Ok(Next::Restart)), "{res:?}");
        assert!(
            seen.borrow().iter().all(Option::is_some),
            "the app after each step: {:?}",
            seen.borrow()
        );
        apps.is(Some("new"), None, Some("old"));
        assert_eq!(started.get(), 1);
    }

    /// #3651: on a volume that can't swap, the old app comes back when the new one can't take
    /// its place, and a later try works.
    #[test]
    fn a_macs_failed_update_puts_the_old_app_back() {
        let apps = Apps::new();
        let put = |fails: bool| {
            put_app(
                &apps.bundle,
                &apps.staged,
                &AtomicBool::new(false),
                &|_, _| Ok(false),
                &|from, to| {
                    if fails && from == apps.staged && to == apps.bundle {
                        return Err(std::io::Error::other("refused"));
                    }
                    rename(from, to)
                },
                &|_| if fails { panic!("started") } else { Ok(()) },
            )
        };
        assert_eq!(put(true).unwrap_err(), "refused");
        apps.is(Some("old"), None, None);
        Apps::put(&apps.staged, "new");
        assert!(put(false).is_ok());
        apps.is(Some("new"), None, Some("old"));
    }

    /// A swap that fails leaves the old app where it was.
    #[test]
    fn a_macs_failed_swap_leaves_the_old_app() {
        let apps = Apps::new();
        let res = put_app(
            &apps.bundle,
            &apps.staged,
            &AtomicBool::new(false),
            &|_, _| Err(std::io::Error::other("refused")),
            &rename,
            &|_| panic!("started"),
        );
        assert_eq!(res.unwrap_err(), "refused");
        apps.is(Some("old"), None, None);
    }

    /// #3651: MDM closed before the swap keeps the old app and drops the copy; closed after it,
    /// the new app is in place and nothing is started.
    #[test]
    fn a_macs_cancelled_update_starts_nothing() {
        let apps = Apps::new();
        let cancelled = AtomicBool::new(true);
        let put = |cancelled: &AtomicBool| {
            put_app(
                &apps.bundle,
                &apps.staged,
                cancelled,
                &|a, b| swap(a, b).inspect(|_| cancelled.store(true, Ordering::Release)),
                &rename,
                &|_| panic!("started"),
            )
        };
        assert_eq!(put(&cancelled).unwrap_err(), "cancelled");
        apps.is(Some("old"), None, None);
        Apps::put(&apps.staged, "new");
        cancelled.store(false, Ordering::Release);
        assert_eq!(put(&cancelled).unwrap_err(), "cancelled");
        apps.is(Some("new"), None, Some("old"));
    }

    /// #3651: with only `.app.old` left by an earlier update, a try that fails too keeps it, and
    /// one that works puts the app back.
    #[test]
    fn a_macs_update_never_removes_the_only_app_left() {
        let apps = Apps::new();
        std::fs::rename(&apps.bundle, &apps.old).unwrap();
        let put = |fails: bool| {
            put_app(
                &apps.bundle,
                &apps.staged,
                &AtomicBool::new(false),
                &swap,
                &|from, to| {
                    if fails {
                        return Err(std::io::Error::other("refused"));
                    }
                    rename(from, to)
                },
                &|_| Ok(()),
            )
        };
        assert_eq!(put(true).unwrap_err(), "refused");
        apps.is(None, Some("new"), Some("old"));
        assert!(put(false).is_ok());
        apps.is(Some("new"), None, Some("old"));
    }
}
