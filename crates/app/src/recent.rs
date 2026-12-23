//! The browser popup's list of downloads (#1496): what MDM answers its native host. Each
//! download as the automation API lists it ([`info`], shared with `query: list`), whether a
//! finished one's file is still where it was saved ([`OnDisk`]), and the key of its file type's
//! icon ([`icon_key`]), sent once per type and size. The app's side (the answer, the buttons) is
//! in app.rs: `recent_answer`, `recent_act`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mdm_ipc::api::DownloadInfo;

use crate::fileicons::{Kind, What};
use crate::model::{Item, Status};

/// One download as the automation API and the browser popup list it. `remote`: for a paired
/// device (#141), which sees no folder of this computer's, nor a password in an address.
/// `exists`: whether a finished one's file is still there, when known ([`OnDisk`]).
pub fn info(i: &Item, remote: bool, exists: Option<bool>) -> DownloadInfo {
    let url = if remote {
        let mut u = i.url.clone();
        let _ = u.set_password(None);
        u.to_string()
    } else {
        i.url.to_string()
    };
    let complete = i.status == Status::Complete;
    DownloadInfo {
        id: i.id,
        file: i.file_name.clone(),
        url,
        path: if remote {
            String::new()
        } else {
            i.dest.to_string_lossy().into_owned()
        },
        status: format!("{:?}", i.status),
        size: i.size,
        downloaded: i.downloaded,
        speed: if i.live.is_some() { i.rate() as u64 } else { 0 },
        added: i.added.clone(),
        category: i.category.key().into_owned(),
        error: i.error.clone().filter(|_| i.status == Status::Error),
        left: i.seconds_left().map(|s| s.round().max(0.0) as u64),
        exists: exists.filter(|_| complete),
        // Its last event is its completion (or what came after: a rename, a check).
        finished: i.log.last().map(|(at, _)| *at).filter(|_| complete),
        kind: kind(i).map(str::to_owned),
        redownload: i.can_redownload(),
        icon: None,
    }
}

/// What downloads `i` when it isn't a plain file ([`DownloadInfo::kind`]).
fn kind(i: &Item) -> Option<&'static str> {
    if i.torrent.is_some() || i.remote.is_some() {
        Some("torrent")
    } else if i.video.is_some() {
        Some("video")
    } else if i.gallery.is_some() {
        Some("gallery")
    } else {
        None
    }
}

/// The popup's key for the icon of a download's file type: its extension, lowercase (`zip`);
/// `_` for a file without one; `folder` for a gallery's folder and a torrent named without an
/// extension (its folder).
pub fn icon_key(i: &Item) -> String {
    let folder = i.gallery.is_some() || i.zip.is_some();
    match What::of(Kind::File(&i.file_name)) {
        _ if folder => "folder".into(),
        What::File(Some(ext)) => ext,
        _ if i.torrent.is_some() || i.remote.is_some() => "folder".into(),
        _ => "_".into(),
    }
}

/// What the system is asked for an icon key ([`icon_key`]).
pub fn icon_what(key: &str) -> What {
    match key {
        "folder" => What::Folder,
        "_" => What::File(None),
        ext => What::File(Some(ext.to_owned())),
    }
}

/// Before opening something at the browser popup's request (a file, its folder, the share
/// sheet, a progress window): pass on the right to come to the front that the browser's native
/// host gave MDM, so it doesn't open behind the browser (Windows; Linux and macOS have no such
/// lock to lift).
pub fn pass_foreground() {
    #[cfg(windows)]
    crate::win32::pass_foreground();
}

/// How long what was seen of a file stands before it is looked at again: the popup asks every
/// second or two while it is open.
const FRESH: Duration = Duration::from_secs(4);
/// Paths kept at most; past it, those not asked about for a minute are forgotten.
const KEPT: usize = 2000;

/// Whether finished downloads' files are still where they were saved, looked at off the
/// window's thread (a sleeping disk or a network folder can take seconds to answer, #751) and
/// kept a few seconds ([`FRESH`]).
#[derive(Clone, Default)]
pub struct OnDisk {
    seen: Arc<Mutex<HashMap<PathBuf, Seen>>>,
}

#[derive(Clone, Copy)]
struct Seen {
    /// None until first looked at.
    there: Option<bool>,
    /// When it was last looked at (None: never).
    at: Option<Instant>,
    /// A look is under way.
    looking: bool,
    /// When it was last asked about.
    asked: Instant,
}

impl OnDisk {
    /// What is known of each of `paths` now (None: not looked at yet). Those not looked at for
    /// [`FRESH`] are looked at again, together, by `look` (on the runtime's blocking threads in
    /// the app: [`OnDisk::there_all`]).
    pub fn known(&self, paths: &[&Path], look: impl FnOnce(Vec<PathBuf>)) -> Vec<Option<bool>> {
        let now = Instant::now();
        let mut stale = Vec::new();
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        if seen.len() > KEPT {
            seen.retain(|_, s| now.duration_since(s.asked) < Duration::from_secs(60));
        }
        let known = paths
            .iter()
            .map(|p| {
                let s = seen.entry(p.to_path_buf()).or_insert(Seen {
                    there: None,
                    at: None,
                    looking: false,
                    asked: now,
                });
                s.asked = now;
                if !s.looking && s.at.is_none_or(|at| now.duration_since(at) >= FRESH) {
                    s.looking = true;
                    stale.push(p.to_path_buf());
                }
                s.there
            })
            .collect();
        drop(seen);
        if !stale.is_empty() {
            look(stale);
        }
        known
    }

    /// [`OnDisk::known`], the stale ones looked at on `rt`'s blocking threads.
    pub fn there_all(&self, paths: &[&Path], rt: &tokio::runtime::Handle) -> Vec<Option<bool>> {
        let me = self.clone();
        self.known(paths, move |stale| {
            rt.spawn_blocking(move || me.look_now(&stale));
        })
    }

    /// Look at `paths` now (waits on the disk) and keep what was seen.
    pub fn look_now(&self, paths: &[PathBuf]) {
        let found: Vec<bool> = paths.iter().map(|p| p.exists()).collect();
        let now = Instant::now();
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        for (p, there) in paths.iter().zip(found) {
            if let Some(s) = seen.get_mut(p) {
                *s = Seen {
                    there: Some(there),
                    at: Some(now),
                    looking: false,
                    asked: s.asked,
                };
            }
        }
    }

    /// What was last seen of `path` (None: never looked at).
    pub fn last(&self, path: &Path) -> Option<bool> {
        let seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        seen.get(path).and_then(|s| s.there)
    }
}

/// What a look at the place of a finished download's file found ([`look_at`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// The file; or its folder is out of reach too (an unplugged drive, an offline share), which
    /// says nothing about the file.
    There,
    /// No file: an archive MDM extracted and then removed, the folder its files went to still
    /// there. Open opens that folder (#3391), so the download isn't missing; what needs the
    /// archive itself has nothing to work on.
    Extracted,
    /// No file: moved or deleted since.
    Gone,
}

/// The answer of [`MissingFiles::scan_all`]: each download's id, its file's place, and what was
/// found there.
pub type MissingScan = std::sync::mpsc::Receiver<Vec<(u64, PathBuf, Found)>>;

/// Look for a finished download's file at `path` (`model::finished_file_gone`). Looks at the
/// disk: never on the window's thread.
fn look_at(path: &Path) -> Found {
    if !crate::model::finished_file_gone(Status::Complete, path) {
        Found::There
    } else if crate::extractq::extracted_to(path).is_some_and(|folder| folder.is_dir()) {
        Found::Extracted
    } else {
        Found::Gone
    }
}

/// Paths kept at most in [`MissingFiles`] before unseen/old entries are trimmed.
const MISSING_KEPT: usize = 4096;

/// Lazy, non-blocking cache of whether finished downloads' files are missing on disk
/// ([`look_at`]). No fixed-interval polling: checks run
/// off the window's thread only when requested for unseen visible rows, after window focus
/// returns, when a menu opens on them (#3674), on download completion/move/rename/remove/
/// redownload, or on an explicit full scan (#2574).
#[derive(Clone, Default)]
pub struct MissingFiles {
    entries: Arc<Mutex<HashMap<PathBuf, MissingEntry>>>,
}

#[derive(Clone, Copy, Default)]
struct MissingEntry {
    found: Option<Found>,
    in_flight: Option<u64>,
    generation: u64,
}

/// Which paths [`MissingFiles`] looks at.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    /// Those never seen.
    Unseen,
    /// All but those being looked at, what was seen of them forgotten.
    Anew,
    /// All, what was seen of them kept until the answer comes.
    Again,
}

impl MissingFiles {
    /// Cached missing state for `path` (`false` while unseen or if its parent folder is missing).
    pub fn is_missing(&self, path: &Path) -> bool {
        self.found(path) == Some(Found::Gone)
    }

    /// Whether `path` has no file, as last seen: missing, or an archive extracted and then
    /// removed (`false` while unseen or if its parent folder is missing).
    pub fn no_file(&self, path: &Path) -> bool {
        matches!(self.found(path), Some(Found::Gone | Found::Extracted))
    }

    fn found(&self, path: &Path) -> Option<Found> {
        let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        entries.get(path).and_then(|e| e.found)
    }

    /// Cached check result (`None` when never checked or invalidated).
    #[cfg(test)]
    pub fn cached(&self, path: &Path) -> Option<bool> {
        self.found(path).map(|found| found == Found::Gone)
    }

    /// Queue background checks for any `paths` not yet cached or already in flight.
    pub fn request_unseen(
        &self,
        paths: &[&Path],
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
    ) {
        let batch = self.collect_batch(paths, Look::Unseen);
        self.spawn_check(batch, rt, ctx);
    }

    /// Invalidate `paths` and immediately re-check them off the UI thread (used when window focus
    /// returns for visible completed rows).
    pub fn invalidate_and_request(
        &self,
        paths: &[&Path],
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
    ) {
        let batch = self.collect_batch(paths, Look::Anew);
        self.spawn_check(batch, rt, ctx);
    }

    /// Look at `paths` again off the UI thread: a menu opens on them (#3674). What was seen of
    /// them stays until the answer comes, so the menu's entries change once at most. A look
    /// under way may have read the disk before now: this one's answer counts, not that one's.
    pub fn recheck(&self, paths: &[&Path], rt: &tokio::runtime::Handle, ctx: &egui::Context) {
        let batch = self.collect_batch(paths, Look::Again);
        self.spawn_check(batch, rt, ctx);
    }

    fn collect_batch(&self, paths: &[&Path], look: Look) -> Vec<(PathBuf, u64)> {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if entries.len() > MISSING_KEPT {
            let keep: std::collections::HashSet<&Path> = paths.iter().copied().collect();
            entries.retain(|p, e| e.in_flight.is_some() || keep.contains(p.as_path()));
        }
        let mut batch = Vec::new();
        let mut queued = std::collections::HashSet::new();
        for &p in paths {
            if !queued.insert(p) {
                continue;
            }
            let entry = entries.entry(p.to_path_buf()).or_default();
            // A look still under way answers soon enough: a second one would only wait beside
            // it (an offline share can take long to answer, and focus can come and go meanwhile).
            if look == Look::Again || (look == Look::Anew && entry.in_flight.is_none()) {
                entry.generation = entry.generation.wrapping_add(1);
                if look == Look::Anew {
                    entry.found = None;
                }
                entry.in_flight = Some(entry.generation);
                batch.push((p.to_path_buf(), entry.generation));
            } else if entry.found.is_none() && entry.in_flight.is_none() {
                entry.in_flight = Some(entry.generation);
                batch.push((p.to_path_buf(), entry.generation));
            }
        }
        batch
    }

    fn spawn_check(
        &self,
        batch: Vec<(PathBuf, u64)>,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
    ) {
        if batch.is_empty() {
            return;
        }
        let me = self.clone();
        let ctx = ctx.clone();
        rt.spawn_blocking(move || {
            let results: Vec<(PathBuf, u64, Found)> = batch
                .into_iter()
                .map(|(p, generation)| {
                    let found = look_at(&p);
                    (p, generation, found)
                })
                .collect();
            me.apply_results(results);
            ctx.request_repaint();
        });
    }

    fn apply_results(&self, results: Vec<(PathBuf, u64, Found)>) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        for (path, generation, found) in results {
            if let Some(entry) = entries.get_mut(&path)
                && entry.generation == generation
            {
                entry.found = Some(found);
                entry.in_flight = None;
            }
        }
    }

    /// Invalidate cached status for `path` (e.g., on completion, move, rename, or redownload).
    pub fn invalidate(&self, path: &Path) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = entries.get_mut(path) {
            entry.generation = entry.generation.wrapping_add(1);
            entry.found = None;
            entry.in_flight = None;
        }
    }

    /// Record fresh results from an on-demand scan.
    pub fn set_known(&self, results: &[(PathBuf, Found)]) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        for (path, found) in results {
            let entry = entries.entry(path.clone()).or_default();
            entry.generation = entry.generation.wrapping_add(1);
            entry.found = Some(*found);
            entry.in_flight = None;
        }
    }

    /// Remove `path` from the cache when no download references it anymore.
    pub fn forget(&self, path: &Path) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        entries.remove(path);
    }

    /// Run a fresh on-demand scan over `(id, path)` pairs on a blocking worker thread, waking the
    /// UI when done.
    pub fn scan_all(
        items: Vec<(u64, PathBuf)>,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
    ) -> MissingScan {
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        rt.spawn_blocking(move || {
            let results: Vec<(u64, PathBuf, Found)> = items
                .into_iter()
                .map(|(id, path)| {
                    let found = look_at(&path);
                    (id, path, found)
                })
                .collect();
            let _ = tx.send(results);
            ctx.request_repaint();
        });
        rx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str) -> Item {
        Item::new(
            7,
            "https://files.example.com/a".parse().unwrap(),
            PathBuf::from(format!("/tmp/{name}")),
            crate::model::Category::General,
        )
    }

    #[test]
    fn icon_keys_go_by_type() {
        assert_eq!(icon_key(&item("Report.PDF")), "pdf");
        assert_eq!(icon_key(&item("README")), "_");
        let mut g = item("cats.zip");
        g.gallery = Some(Default::default());
        assert_eq!(icon_key(&g), "folder");
        assert_eq!(icon_what("folder"), What::Folder);
        assert_eq!(icon_what("_"), What::File(None));
        assert_eq!(icon_what("zip"), What::File(Some("zip".into())));
    }

    /// A finished download as the popup gets it: its state, when it finished, whether its file
    /// is there; the same row for a paired device without its folder or the address's password.
    #[test]
    fn a_download_as_listed() {
        let mut i = item("a.zip");
        i.url = "https://user:secret@files.example.com/a.zip"
            .parse()
            .unwrap();
        i.status = Status::Complete;
        i.log.push((1_800_000_000, "Complete".into()));
        let d = info(&i, false, Some(false));
        assert_eq!(d.status, "Complete");
        assert_eq!((d.exists, d.finished), (Some(false), Some(1_800_000_000)));
        assert!(d.redownload && d.kind.is_none() && d.left.is_none());
        assert!(d.url.contains("secret") && d.path.ends_with("a.zip"));
        let r = info(&i, true, None);
        assert!(!r.url.contains("secret") && r.path.is_empty() && r.exists.is_none());
        // Not finished: neither when, nor whether its file is there.
        i.status = Status::Stopped;
        let d = info(&i, false, Some(true));
        assert_eq!((d.exists, d.finished), (None, None));
    }

    /// Each path is looked at once while fresh, then again; what was seen is kept.
    #[test]
    fn files_are_looked_at_once_while_fresh() {
        let dir = tempfile::tempdir().unwrap();
        let here = dir.path().join("here.bin");
        std::fs::write(&here, b"x").unwrap();
        let gone = dir.path().join("gone.bin");
        let disk = OnDisk::default();
        let mut asked = Vec::new();
        let first = disk.known(&[&here, &gone], |stale| asked.push(stale));
        assert_eq!(first, [None, None]);
        assert_eq!(asked.len(), 1);
        disk.look_now(&asked[0]);
        let mut again = 0;
        let second = disk.known(&[&here, &gone], |_| again += 1);
        assert_eq!(second, [Some(true), Some(false)]);
        assert_eq!(again, 0, "fresh: not looked at again");
        assert_eq!(disk.last(&gone), Some(false));
        // A look under way isn't asked for twice.
        let other = dir.path().join("other.bin");
        let mut looks = 0;
        disk.known(&[&other], |_| looks += 1);
        disk.known(&[&other], |_| looks += 1);
        assert_eq!(looks, 1);
    }

    #[test]
    fn missing_files_checks_lazily_and_skips_unplugged_parent() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let here = dir.path().join("here.bin");
        std::fs::write(&here, b"ok").unwrap();
        let gone = dir.path().join("gone.bin");
        let unplugged = dir.path().join("unplugged-drive").join("video.mp4");

        let cache = MissingFiles::default();
        assert!(!cache.is_missing(&gone), "unseen defaults to not missing");
        assert_eq!(cache.cached(&gone), None);

        let ctx = egui::Context::default();
        cache.request_unseen(&[&here, &gone, &unplugged], rt.handle(), &ctx);
        let deadline = Instant::now() + Duration::from_secs(60);
        while Instant::now() < deadline {
            if cache.cached(&here).is_some()
                && cache.cached(&gone).is_some()
                && cache.cached(&unplugged).is_some()
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(cache.cached(&here), Some(false));
        assert_eq!(cache.cached(&gone), Some(true));
        assert_eq!(
            cache.cached(&unplugged),
            Some(false),
            "unplugged drive / missing parent dir never counts as missing"
        );
        assert!(cache.is_missing(&gone));
        assert!(!cache.is_missing(&unplugged));

        // Recreate gone.bin; without invalidation, cached value remains until invalidated.
        std::fs::write(&gone, b"restored").unwrap();
        cache.request_unseen(&[&gone], rt.handle(), &ctx);
        assert!(cache.is_missing(&gone), "request_unseen does not re-poll");

        // Invalidate & recheck updates cached state.
        cache.invalidate_and_request(&[&gone], rt.handle(), &ctx);
        let deadline = Instant::now() + Duration::from_secs(60);
        while Instant::now() < deadline && cache.cached(&gone).is_none() {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(cache.cached(&gone), Some(false));
        assert!(!cache.is_missing(&gone));

        cache.forget(&gone);
        assert_eq!(cache.cached(&gone), None);
    }

    /// #3391: an archive MDM extracted and then removed isn't missing (the list's grey row and its
    /// tip, Delete Missing) while the folder its files went to is there; without it, it is.
    #[test]
    fn an_extracted_and_removed_archive_is_not_missing() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("not-missing-3391.zip");
        let folder = dir.path().join("not-missing-3391");
        std::fs::create_dir(&folder).unwrap();
        assert_eq!(look_at(&archive), Found::Gone, "nothing extracted");
        crate::extractq::remember_gone(std::slice::from_ref(&archive), &folder);
        assert_eq!(look_at(&archive), Found::Extracted, "its folder is there");
        std::fs::remove_dir(&folder).unwrap();
        assert_eq!(look_at(&archive), Found::Gone, "its folder is gone too");
    }
}
