//! Extracting archives when their download completes (#37): a Link grabber package's that says
//! so, or every archive with Options → Archives → "Extract archives when their download
//! completes"; and right-click → Extract on a finished one. A split archive waits for its last
//! volume. One archive at a time, on a thread of its own (mdm-extract does the work, into a
//! staging folder, so a failure leaves only the archive); each extracted file is marked as
//! downloaded from the archive's site, as the archive is. Afterwards the archive goes to the
//! Recycle Bin (the Trash) only when its package or Options says so.
//!
//! Every archive is tried without a password first. Only one that turns out to need one is
//! tried with its package's password, then with each of Options → Archives → Archive passwords
//! in turn, and only then is its password asked. A password that opened it moves to the top of
//! that list, as does one typed with "Remember it" (unticked at first). 7-Zip gets each one on
//! its standard input, never on its command line (mdm-extract).

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use mdm_extract::{Error, Report, volume_key};

use egui::vec2;

use crate::dialogs::{Outcome, window};
use crate::model::{Item, Status};
use crate::settings::Settings;
use crate::winui::{self, ButtonKind, LIGHT_BG, LIGHT_TEXT, r};

/// One archive to extract: its downloads (a split one's every volume) and where it goes.
#[derive(Clone)]
struct Job {
    /// The downloads of its volumes, the first volume's first (its log tells the outcome).
    ids: Vec<u64>,
    /// The first volume (what is extracted).
    archive: PathBuf,
    /// Every volume's file (what goes to the Recycle Bin afterwards).
    files: Vec<PathBuf>,
    /// The password being tried: none at first, so an archive that needs none never meets one.
    password: Option<String>,
    /// The passwords still to try, in order, once it turns out to need one: the package's
    /// (typed in Link grabber or sent with the links), then Options'.
    vault: Vec<String>,
    /// The package's password, if it has one.
    package: Option<String>,
    /// The package's password is one of Options' archive passwords already.
    package_saved: bool,
    /// The password being tried came from `vault`.
    from_vault: bool,
    /// The log said "Trying the saved archive passwords...".
    noted: bool,
    /// Keep the password in Options' list once it opens the archive: one that is in the list
    /// already (it moves to the top), or one typed in the password window with "Remember it"
    /// ticked. Never a package's own that isn't in the list: nobody chose to save it (a web
    /// page may have sent it).
    keep: bool,
    delete: bool,
    /// Options → Archives: in place with HatchZip, when it is installed.
    in_place: bool,
    /// Right-click → Extract (said again, a missing 7-Zip, each time).
    by_hand: bool,
    subfolder: mdm_extract::Subfolder,
    /// Where the archive came from, for the mark on what it holds.
    url: url::Url,
    referer: Option<String>,
}

/// An archive's outcome, from its thread: the report, and with "delete the archive" whether it
/// went to the Trash (moved there on that thread too: `gio trash`, `trash`, the Finder, which
/// may ask first, are programs the window's thread doesn't wait for, #222).
type Slot = Arc<Mutex<Option<(Result<Report, Error>, Option<bool>)>>>;

struct Running {
    job: Job,
    result: Slot,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct Extracts {
    queue: VecDeque<Job>,
    running: Option<Running>,
    /// First volumes queued, running or extracted this session: a set is extracted once (a
    /// failure lets it be tried again, by another volume arriving or by Extract).
    seen: HashSet<PathBuf>,
    /// An archive that needs its password (or another one): asked in a small window.
    pub ask: Option<PasswordDialog>,
    /// A 7z or RAR archive and no 7-Zip: said in a small window (once a session when it was
    /// extracted by itself; each time Extract is chosen).
    pub needs_7zip: Option<ToolDialog>,
    told_7zip: bool,
    /// Passwords to put first in Options' archive passwords, in the order they opened an
    /// archive (none typed without "Remember it"). The app takes them (`take_vault`).
    to_vault: Vec<String>,
}

/// Archives extracted and then removed this session (to the Recycle Bin, or in place), with the
/// folder their files went to: Open on such an archive opens that folder (#3391).
static GONE_TO: Mutex<Vec<(PathBuf, PathBuf)>> = Mutex::new(Vec::new());

pub(crate) fn remember_gone(files: &[PathBuf], folder: &Path) {
    let mut gone = GONE_TO.lock().unwrap_or_else(|e| e.into_inner());
    for f in files {
        gone.push((f.clone(), folder.to_path_buf()));
    }
}

/// Where the files of `archive` went, when it was extracted and then removed this session.
pub fn extracted_to(archive: &Path) -> Option<PathBuf> {
    GONE_TO
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .rev()
        .find(|(a, _)| a == archive)
        .map(|(_, folder)| folder.clone())
}

/// Is this file name an archive's (or one volume of one)? By name only: the first bytes decide
/// once it is extracted.
pub fn archive_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    volume_key(&lower).is_some()
        || [
            ".zip", ".7z", ".rar", ".tar", ".tgz", ".tar.gz", ".txz", ".tar.xz", ".gz", ".xz",
        ]
        .iter()
        .any(|e| lower.ends_with(e) && lower.len() > e.len())
}

/// The volumes of the archive `item` is part of, among `items`: the downloads in its folder (and
/// its package, if it has one) whose names are volumes of the same set, in volume order. One
/// item for an archive in one file.
pub(crate) fn volume_set<'a>(item: &'a Item, items: &'a [Item]) -> Vec<(u32, &'a Item)> {
    let Some(v) = volume_key(&item.file_name) else {
        return vec![(1, item)];
    };
    let dir = item.dest.parent();
    let pkg = item.package.as_ref().map(|p| p.id);
    let mut set: Vec<(u32, &Item)> = items
        .iter()
        .filter(|i| i.dest.parent() == dir && i.package.as_ref().map(|p| p.id) == pkg)
        .filter_map(|i| {
            let w = volume_key(&i.file_name)?;
            (w.kind == v.kind && w.base.to_lowercase() == v.base.to_lowercase())
                .then_some((w.index, i))
        })
        .collect();
    set.sort_by_key(|(n, _)| *n);
    set.dedup_by_key(|(n, _)| *n);
    set
}

impl Extracts {
    pub fn new(hide_auto_7zip_notice: bool) -> Self {
        Self {
            told_7zip: hide_auto_7zip_notice,
            ..Default::default()
        }
    }

    /// Download `id` just finished: queue its archive when it is to be extracted and its last
    /// volume is there.
    pub fn finished(&mut self, id: u64, items: &[Item], settings: &Settings) {
        let Some(item) = items.iter().find(|i| i.id == id) else {
            return;
        };
        let wanted = match &item.package {
            Some(p) => p.extract,
            None => settings.extract_auto,
        };
        // Its test found it damaged (#1661): left as it is (Extract still tries it).
        // A download that just finished is a new file, even at a path extracted before this
        // session (the same name again, the first archive deleted after extracting, #3389).
        if wanted && !item.damaged {
            self.enqueue(item, items, settings, false, true);
        }
    }

    /// Right-click → Extract (or a download finishing): queue `item`'s archive. Extract
    /// (`by_hand`) tries again an archive already extracted.
    pub fn offer(&mut self, item: &Item, items: &[Item], settings: &Settings, by_hand: bool) {
        self.enqueue(item, items, settings, by_hand, by_hand);
    }

    /// [`offer`](Self::offer): `again`, an archive already extracted is queued again (unless it
    /// is waiting already).
    fn enqueue(
        &mut self,
        item: &Item,
        items: &[Item],
        settings: &Settings,
        by_hand: bool,
        again: bool,
    ) {
        if item.status != Status::Complete
            || item.torrent.is_some()
            || item.video.is_some()
            || !archive_name(&item.file_name)
        {
            return;
        }
        let set = volume_set(item, items);
        // Every volume downloaded, numbered from 1 with none missing in between (a later one
        // may still be to come: the extractor says so then).
        if set.iter().any(|(_, i)| i.status != Status::Complete)
            || set.iter().enumerate().any(|(k, (n, _))| *n != k as u32 + 1)
        {
            return;
        }
        let (_, first) = set[0];
        let archive = first.dest.clone();
        let waiting = self.queue.iter().any(|j| j.archive == archive)
            || self
                .running
                .as_ref()
                .is_some_and(|r| r.job.archive == archive);
        if again && !waiting {
            self.seen.remove(&archive);
        }
        if !self.seen.insert(archive.clone()) {
            return;
        }
        let pkg = item.package.as_ref();
        let package = pkg
            .and_then(|p| p.password.clone())
            .filter(|p| !p.is_empty());
        let saved = settings.archive_password_list();
        let package_saved = package.as_ref().is_some_and(|p| saved.contains(p));
        let vault = package
            .iter()
            .cloned()
            .chain(saved.into_iter().filter(|p| Some(p) != package.as_ref()))
            .collect();
        self.queue.push_back(Job {
            ids: set.iter().map(|(_, i)| i.id).collect(),
            files: set.iter().map(|(_, i)| i.dest.clone()).collect(),
            archive,
            password: None,
            vault,
            package,
            package_saved,
            from_vault: false,
            noted: false,
            keep: false,
            delete: pkg.map_or(settings.extract_delete, |p| p.delete_after),
            in_place: settings.extract_in_place,
            by_hand,
            subfolder: settings.extract_into(),
            url: first.url.clone(),
            referer: first.context.referer.clone(),
        });
    }

    /// Is download `id`'s archive (one of its volumes) being extracted now?
    pub fn extracting(&self, id: u64) -> bool {
        self.running
            .as_ref()
            .is_some_and(|r| r.job.ids.contains(&id))
    }

    /// The downloads whose archive is queued or being extracted: their finishing isn't over
    /// (a "when done" waits for them, #2535). Not one waiting for its password: that is asked,
    /// and it is left until Extract.
    pub fn busy_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.queue
            .iter()
            .chain(self.running.as_ref().map(|r| &r.job))
            .flat_map(|j| j.ids.iter().copied())
    }

    /// Stop extracting the archive of any of `ids` (they are being deleted), and forget the
    /// ones queued.
    pub fn forget(&mut self, ids: &[u64]) {
        if let Some(r) = &self.running
            && r.job.ids.iter().any(|i| ids.contains(i))
        {
            r.cancel.store(true, Ordering::Relaxed);
        }
        self.queue
            .retain(|j| !j.ids.iter().any(|i| ids.contains(i)));
    }

    /// Closing: the archive being extracted stops (its staging folder goes). A moment is given
    /// for that: 7-Zip or HatchZip, ended by the extraction's thread, doesn't end with MDM.
    pub fn stop(&mut self) {
        if let Some(r) = &self.running {
            r.cancel.store(true, Ordering::Relaxed);
            let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
            while r.result.lock().unwrap().is_none() && std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
        self.queue.clear();
    }

    /// An archive done: its outcome into the log; the next one started. True when an item
    /// changed (the list is saved).
    pub fn poll(&mut self, items: &mut [Item], ctx: &egui::Context) -> bool {
        let mut changed = false;
        let done = self
            .running
            .as_ref()
            .and_then(|r| r.result.lock().unwrap().take());
        if let Some((result, trashed)) = done
            && let Some(run) = self.running.take()
        {
            self.finish(run.job, result, trashed, items);
            changed = true;
        }
        if self.running.is_none()
            && let Some(job) = self.queue.pop_front()
        {
            if let Some(i) = items.iter_mut().find(|i| i.id == job.ids[0]) {
                i.note(crate::i18n::t("Extracting the archive..."));
            }
            self.running = Some(start(job, ctx));
            changed = true;
        }
        changed
    }

    fn finish(
        &mut self,
        job: Job,
        result: Result<Report, Error>,
        trashed: Option<bool>,
        items: &mut [Item],
    ) {
        let name = job
            .archive
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let note = |items: &mut [Item], text: String| {
            if let Some(i) = items.iter_mut().find(|i| i.id == job.ids[0]) {
                i.note(text);
            }
        };
        let report = match result {
            Ok(r) => r,
            Err(Error::NeedsPassword | Error::WrongPassword) if !job.vault.is_empty() => {
                // It needs a password: the package's, then each of Options' archive passwords,
                // before asking; the log says so once, at the first saved one.
                let saved = Some(&job.vault[0]) != job.package.as_ref();
                if saved && !job.noted {
                    // i18n: in a download's log: an encrypted archive is being tried with the passwords saved in Options → Archives
                    note(
                        items,
                        crate::i18n::t("Trying the saved archive passwords...").to_owned(),
                    );
                }
                let mut job = job;
                job.noted |= saved;
                job.password = Some(job.vault.remove(0));
                job.from_vault = true;
                job.keep = saved || job.package_saved;
                self.queue.push_front(job);
                return;
            }
            Err(e @ (Error::NeedsPassword | Error::WrongPassword)) => {
                self.seen.remove(&job.archive);
                note(items, failed(&name, &e));
                // Asked once at a time; a second archive waiting for its password is told in its
                // log, to try again with Extract. None of the saved ones fit: "it needs a
                // password", the last one tried never shown.
                if self.ask.is_none() {
                    let wrong = matches!(e, Error::WrongPassword) && !job.from_vault;
                    self.ask = Some(PasswordDialog::new(job, wrong));
                }
                return;
            }
            Err(e) => {
                self.seen.remove(&job.archive);
                note(items, failed(&name, &e));
                if matches!(e, Error::NoTool) && (job.by_hand || !self.told_7zip) {
                    self.told_7zip = true;
                    self.needs_7zip = Some(ToolDialog {
                        name,
                        dont_show: (!job.by_hand).then_some(false),
                    });
                }
                return;
            }
        };
        if job.keep
            && let Some(pw) = &job.password
        {
            self.to_vault.push(pw.clone());
        }
        let folder = crate::i18n::ltr(&report.folder.display().to_string());
        note(
            items,
            crate::i18n::fmt(
                // i18n: in a download's log: {n} is a number of files, {folder} where they went
                &crate::i18n::tn(
                    report.files,
                    "Extracted {n} file to {folder}",
                    "Extracted {n} files to {folder}",
                ),
                &[("folder", &folder)],
            ),
        );
        if !report.skipped.is_empty() {
            note(
                items,
                // i18n: in a download's log, after extracting: entries of the archive not written (links, names that would leave the folder, entries under a file of the archive where a folder should be)
                crate::i18n::tn(
                    report.skipped.len() as u64,
                    "{n} entry was left out (a link, a name leading outside the folder, or a file in its way)",
                    "{n} entries were left out (links, names leading outside the folder, or files in their way)",
                ),
            );
            for (entry, why) in &report.skipped {
                tracing::info!("extract: left out {entry:?}: {why}");
            }
        }
        if report.renamed > 0 {
            note(
                items,
                // i18n: in a download's log, after extracting
                crate::i18n::tn(
                    report.renamed,
                    "{n} file had the name of a file there already and was numbered",
                    "{n} files had the name of a file there already and were numbered",
                ),
            );
        }
        if report.in_place {
            note(
                items,
                // i18n: in a download's log: HatchZip (a program's name) extracted the archive in place, removing it as it went
                crate::i18n::t(
                    "HatchZip extracted it in place: the archive was removed as its files came out",
                )
                .to_owned(),
            );
        }
        if let Some(left) = &report.left {
            note(
                items,
                crate::i18n::fmt(
                    // i18n: in a download's log, after HatchZip (a program's name) extracted in place: the entries left out (links, unsafe names) were not deleted, they are still in {folder}
                    crate::i18n::t("The entries left out are still in {folder}"),
                    &[("folder", &crate::i18n::ltr(&left.display().to_string()))],
                ),
            );
        }
        if trashed == Some(true) || report.in_place {
            remember_gone(&job.files, &report.folder);
        }
        if let Some(gone) = trashed {
            let text = match (gone, cfg!(windows)) {
                // i18n: in a download's log: the downloaded archive, after it was extracted
                (true, true) => crate::i18n::t("The archive was moved to the Recycle Bin"),
                // i18n: in a download's log (Linux and macOS): the downloaded archive, after it was extracted
                (true, false) => crate::i18n::t("The archive was moved to the Trash"),
                // i18n: in a download's log: the downloaded archive, after it was extracted
                (false, true) => {
                    crate::i18n::t("The archive could not be moved to the Recycle Bin: it was kept")
                }
                // i18n: in a download's log (Linux and macOS): the downloaded archive, after it was extracted
                (false, false) => {
                    crate::i18n::t("The archive could not be moved to the Trash: it was kept")
                }
            };
            note(items, text.to_owned());
        }
    }

    /// The password window's answer: extract again with it (kept in Options' list when asked
    /// to, once it fits), or leave the archive.
    pub fn answer(&mut self, answer: Option<(String, bool)>) {
        let Some(ask) = self.ask.take() else { return };
        if let Some((pw, remember)) = answer {
            let mut job = ask.job;
            job.password = Some(pw);
            job.vault.clear();
            job.from_vault = false;
            job.keep = remember;
            if self.seen.insert(job.archive.clone()) {
                self.queue.push_front(job);
            }
        }
    }

    /// The passwords for the top of Options' archive passwords, each once.
    pub fn take_vault(&mut self) -> Vec<String> {
        std::mem::take(&mut self.to_vault)
    }
}

/// Tests only: the 7-Zip program to use instead of the one installed; empty or `none`: as if
/// 7-Zip weren't installed (the "needs 7-Zip" message). Never set for users.
const TEST_7ZIP: &str = "MDM_TEST_7ZIP";

/// The 7-Zip program chosen in Options → Archives (`Settings::seven_zip_path`, #1525; empty:
/// none), kept here for the extractions, which run beside the window.
static CHOSEN_7ZIP: std::sync::RwLock<String> = std::sync::RwLock::new(String::new());

/// Keep the chosen 7-Zip program as the settings have it (written only when it changes).
pub fn share_chosen_7zip(path: &str) {
    if *CHOSEN_7ZIP.read().unwrap() != path {
        *CHOSEN_7ZIP.write().unwrap() = path.to_owned();
    }
}

/// 7-Zip's program, which extracts 7z and RAR archives: the one chosen in Options → Archives,
/// else the installed one (Options → Archives says which), or a test's `MDM_TEST_7ZIP`.
pub fn seven_zip() -> Option<PathBuf> {
    let chosen = CHOSEN_7ZIP.read().unwrap().clone();
    seven_zip_for(&chosen)
}

/// [`seven_zip`] with `chosen` as the chosen program (Options' draft): it while it is there,
/// else the one found, so a chosen program removed since doesn't leave archives unextracted.
pub fn seven_zip_for(chosen: &str) -> Option<PathBuf> {
    match std::env::var_os(TEST_7ZIP) {
        Some(v) if v.is_empty() || v.eq_ignore_ascii_case("none") => None,
        Some(v) => Some(PathBuf::from(v)),
        None => Some(PathBuf::from(chosen))
            .filter(|p| !chosen.is_empty() && p.is_file())
            .or_else(found_7zip),
    }
}

/// The 7-Zip found here: on Android the APK's own (mdm-tools), elsewhere one installed
/// ([`mdm_extract::find_7zip`]).
fn found_7zip() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    if let Some(exe) = mdm_tools::android::seven_zip() {
        return Some(exe);
    }
    mdm_extract::find_7zip()
}

/// How long [`is_7zip`] lets a program run before taking it for hung and ending it: a breaker
/// for a program that never ends, never the time an answer is judged by. 7-Zip answers in
/// milliseconds, but started from a process at Idle priority (Task Manager's Efficiency mode, a
/// test run beside builds) on a busy computer it waited seconds for the processor, up to 10 s
/// measured: a 5 s limit took the real 7-Zip for "not 7-Zip".
const HUNG: std::time::Duration = std::time::Duration::from_secs(60);

/// Whether `exe` answers as 7-Zip's command line (#1525: a program chosen in Options →
/// Archives): run with nothing to do, it lists its commands, the one MDM uses among them, and
/// ends. A program with a window (an archiver's: `peazip.exe`, `7zFM.exe`, `7zG.exe`) isn't it:
/// on Windows that is read from its file, which isn't run ([`opens_a_window`]); on Linux it is
/// run without a display, where such a program ends at once ([`check_command`]). One that is
/// still running after [`HUNG`] is ended and isn't it. Never on the window's thread.
pub fn is_7zip(exe: &Path) -> bool {
    if opens_a_window(exe) {
        tracing::info!("7-Zip check: {} has a window, not run", exe.display());
        return false;
    }
    match mdm_tools::proc::output(check_command(exe), "7-Zip", HUNG) {
        Ok(out) => lists_extract(&String::from_utf8_lossy(&out)),
        Err(mdm_tools::proc::ProcError::Timeout(_)) => {
            tracing::warn!(
                "7-Zip check: {} still ran after {} s, ended",
                exe.display(),
                HUNG.as_secs()
            );
            false
        }
        Err(_) => false,
    }
}

/// [`is_7zip`]'s run of `exe`: no arguments, and no display (X11's `DISPLAY`, Wayland's
/// `WAYLAND_DISPLAY`), so a program with a window ends at once on Linux and the BSDs instead of
/// showing it until [`HUNG`]; 7-Zip's command line needs none.
fn check_command(exe: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(exe);
    cmd.env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
    cmd
}

/// Whether `exe` is a Windows program with a window, read from its file's header (never run): a
/// command line program, a file that isn't a Windows program or one that can't be read (an app
/// execution alias such as NanaZip's `NanaZipC.exe`) isn't.
fn opens_a_window(exe: &Path) -> bool {
    use std::io::Read;
    let mut head = Vec::new();
    std::fs::File::open(exe)
        .and_then(|f| f.take(64 * 1024).read_to_end(&mut head))
        .is_ok()
        && windows_gui(&head)
}

/// Whether `head`, the start of a file, is a Windows program's whose subsystem is "Windows GUI"
/// (2): the DOS header's `MZ`, at its offset 0x3C where the `PE\0\0` signature is, then the
/// 20-byte file header and the optional header, whose subsystem is at its byte 68 (PE32 and
/// PE32+ alike).
fn windows_gui(head: &[u8]) -> bool {
    const SUBSYSTEM_WINDOWS_GUI: u16 = 2;
    let bytes = |at: usize, n: usize| head.get(at..at.checked_add(n)?);
    let word = |at: usize| bytes(at, 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let Some(pe) = bytes(0x3C, 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) else {
        return false;
    };
    let pe = pe as usize;
    bytes(0, 2) == Some(&b"MZ"[..])
        && bytes(pe, 4) == Some(&b"PE\0\0"[..])
        && pe
            .checked_add(4 + 20 + 68)
            .and_then(word)
            .is_some_and(|subsystem| subsystem == SUBSYSTEM_WINDOWS_GUI)
}

/// 7-Zip's list of commands has the one MDM extracts with, as 7z, 7za, 7zz and NanaZipC print
/// it.
fn lists_extract(usage: &str) -> bool {
    usage.contains("x : eXtract files with full paths")
}

/// Tests only: the HatchZip program to use instead of the one installed; empty or `none`: as
/// if it weren't installed. Never set for users.
const TEST_HATCHZIP: &str = "MDM_TEST_HATCHZIP";

/// HatchZip's command line program (hatchzip.dev), optional: the installed one, or a test's
/// `MDM_TEST_HATCHZIP`.
pub fn hatch_zip() -> Option<PathBuf> {
    match std::env::var_os(TEST_HATCHZIP) {
        Some(v) if v.is_empty() || v.eq_ignore_ascii_case("none") => None,
        Some(v) => Some(PathBuf::from(v)),
        None => mdm_extract::find_hatchzip(),
    }
}

/// Why `name` wasn't extracted, for its download's log.
fn failed(name: &str, e: &Error) -> String {
    crate::i18n::fmt(
        // i18n: in a download's log: {name} is the archive's file name, {why} the reason
        crate::i18n::t("Couldn't extract {name}: {why}"),
        &[
            ("name", &crate::i18n::isolate(name)),
            ("why", &reason(name, e)),
        ],
    )
}

/// Why archive `name` wasn't extracted (or tested, archtest.rs), the words after "Couldn't
/// extract {name}: ".
pub(crate) fn reason(name: &str, e: &Error) -> String {
    match e {
        // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: ")
        Error::NeedsPassword => crate::i18n::t("it needs a password").to_owned(),
        // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: ")
        Error::WrongPassword => crate::i18n::t("the password is wrong").to_owned(),
        // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: ")
        Error::MissingVolume(0) => crate::i18n::t("a volume of it is missing").to_owned(),
        Error::MissingVolume(n) => crate::i18n::fmt(
            // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: "); {n} is the volume's number
            crate::i18n::t("volume {n} of it is missing"),
            &[("n", &crate::i18n::integer(u64::from(*n)))],
        ),
        Error::Damaged(why) => {
            tracing::info!("extract: {name}: {why}");
            // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: ")
            crate::i18n::t("it is damaged, or not the archive its name says").to_owned()
        }
        Error::TooBig { would, limit } => crate::i18n::fmt(
            // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: "); sizes like "4.00 GB"
            crate::i18n::t(
                "it would write {size}, more than the {limit} there is room or reason for",
            ),
            &[
                ("size", &crate::model::size(*would)),
                ("limit", &crate::model::size(*limit)),
            ],
        ),
        // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: ")
        Error::TooMany => crate::i18n::t("it holds too many files or folders").to_owned(),
        // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: "); 7-Zip is a program's name
        Error::NoTool => {
            crate::i18n::t("7z and RAR archives need 7-Zip, which isn't installed").to_owned()
        }
        Error::NoRoom(_) => {
            // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: "); HatchZip is a program's name
            crate::i18n::t(
                "there isn't enough free space for its files, HatchZip says; nothing was changed",
            )
            .to_owned()
        }
        Error::Partial(folder) => crate::i18n::fmt(
            // i18n: why an archive wasn't extracted in place (after "Couldn't extract {name}: "); {folder} holds the files extracted so far
            crate::i18n::t(
                "it stopped partway. The files extracted so far are in {folder}, the rest is still in the archive: Extract continues",
            ),
            &[("folder", &crate::i18n::ltr(&folder.display().to_string()))],
        ),
        Error::Unplaced { to, left, why } => crate::i18n::fmt(
            // i18n: why an archive wasn't extracted in place (after "Couldn't extract {name}: "); HatchZip took its files out (the archive is gone), but moving them stopped: {to} holds those moved, {left} the others, {error} the system's reason
            crate::i18n::t(
                "its files came out, but moving them stopped ({error}). Those moved are in {to}, the others still in {left}; nothing was deleted",
            ),
            &[
                ("error", why.as_str()),
                ("to", &crate::i18n::ltr(&to.display().to_string())),
                ("left", &crate::i18n::ltr(&left.display().to_string())),
            ],
        ),
        // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: ")
        Error::Unsupported => crate::i18n::t("it is not an archive MDM extracts").to_owned(),
        // i18n: why an archive wasn't extracted (after "Couldn't extract {name}: ")
        Error::Cancelled => crate::i18n::t("it was stopped").to_owned(),
        Error::Io(e) => crate::errors::describe(&mdm_engine::Error::Io(Arc::new(
            std::io::Error::new(e.kind(), e.to_string()),
        ))),
    }
}

fn start(job: Job, ctx: &egui::Context) -> Running {
    let result: Slot = Arc::default();
    let cancel = Arc::new(AtomicBool::new(false));
    let (slot, stop, ctx) = (result.clone(), cancel.clone(), ctx.clone());
    let j = job.clone();
    let spawned = std::thread::Builder::new()
        .name("extract".into())
        .spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&j, &stop)))
                .unwrap_or_else(|_| Err(Error::Damaged("the decoder failed".into())));
            // Extracted: the archive (and its volumes) to the Trash, when asked.
            let in_place = r.as_ref().is_ok_and(|r| r.in_place);
            let trashed = (r.is_ok() && j.delete && !in_place).then(|| {
                let present: Vec<PathBuf> =
                    j.files.iter().filter(|f| f.exists()).cloned().collect();
                // The shared bin (#2661): one the bin can't take is kept, never deleted for good.
                crate::trash::all_to_bin(&present)
            });
            *slot.lock().unwrap() = Some((r, trashed));
            ctx.request_repaint();
        });
    if let Err(e) = spawned {
        *result.lock().unwrap() = Some((Err(Error::Io(e)), None));
    }
    Running {
        job,
        result,
        cancel,
    }
}

fn run(job: &Job, cancel: &AtomicBool) -> Result<Report, Error> {
    let dest = job
        .archive
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let size: u64 = job
        .files
        .iter()
        .filter_map(|f| f.metadata().ok())
        .map(|m| m.len())
        .sum();
    let mut limits = mdm_extract::Limits::for_archive(size);
    // No more than the disk has room for (keeping the engine's margin free).
    if let Some(v) = mdm_engine::disk::volume_of(&dest) {
        limits.total = limits
            .total
            .min(v.free.saturating_sub(mdm_engine::disk::MARGIN));
    }
    let hook = crate::app::mark_hook(&job.url, job.referer.as_deref());
    let mut on_file = |p: &Path| (hook.0)(p);
    let mut policy = mdm_extract::Policy {
        dest,
        subfolder: job.subfolder,
        password: job.password.clone(),
        limits,
        tool: seven_zip(),
        hatchzip: hatch_zip(),
        in_place: job.in_place,
        runs: mdm_ipc::data_dir().map(|d| d.join("hatchzip-runs")),
        on_file: &mut on_file,
        cancel: Some(cancel),
    };
    mdm_extract::extract(&job.archive, &mut policy)
}

/// "7-Zip needed": a 7z or RAR archive, and 7-Zip isn't installed. Get 7-Zip opens its site.
pub struct ToolDialog {
    name: String,
    /// Offered only for a reminder raised by automatic extraction.
    dont_show: Option<bool>,
}

impl ToolDialog {
    /// OK returns whether future automatic reminders should be suppressed.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<bool> {
        if crate::app::phone::active(ctx) {
            return self.phone(ctx);
        }
        window(
            ctx,
            "needs-7zip",
            // i18n: window title: 7-Zip (a program's name) must be installed
            "7-Zip needed",
            [
                400.0,
                if self.dont_show.is_some() {
                    146.0
                } else {
                    118.0
                },
            ],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let line = crate::i18n::fmt(
                    // i18n: in the "7-Zip needed" window: {name} is the archive's file name; 7-Zip is a program's name
                    crate::i18n::t(
                        "{name} is a 7z or RAR archive. MDM extracts those with 7-Zip, which isn't installed.",
                    ),
                    &[("name", &crate::i18n::isolate(&self.name))],
                );
                winui::paragraph(
                    &p,
                    o.x + 11.0,
                    o.y + 21.0,
                    &line,
                    LIGHT_TEXT(),
                    o.x + 389.0,
                    14.0,
                );
                winui::paragraph(
                    &p,
                    o.x + 11.0,
                    o.y + 56.0,
                    if cfg!(target_os = "linux") {
                        // i18n: in the "7-Zip needed" window, under why (Linux: 7-Zip comes from the distribution's packages, named 7zip or p7zip)
                        crate::i18n::t(
                            "Install your system's 7zip (or p7zip) package, then right-click the download and choose Extract.",
                        )
                    } else {
                        // i18n: in the "7-Zip needed" window, under why
                        crate::i18n::t(
                            "Install 7-Zip (free), then right-click the download and choose Extract.",
                        )
                    },
                    winui::MUTED(),
                    o.x + 389.0,
                    14.0,
                );
                let buttons_y = if let Some(mute) = &mut self.dont_show {
                    winui::checkbox_light(
                        ui,
                        o + egui::vec2(12.0, 85.0),
                        mute,
                        "Don't show this dialog again",
                        true,
                    );
                    114.0
                } else {
                    86.0
                };
                let row = winui::buttons_light_right(
                    ui,
                    o,
                    389.0,
                    buttons_y,
                    &[
                        // i18n: button: opens 7-Zip's website (7-Zip is a program's name)
                        (crate::i18n::mark("Get 7-Zip"), ButtonKind::Normal),
                        (crate::i18n::mark("OK"), ButtonKind::Default),
                    ],
                );
                if row[0].clicked() {
                    crate::launch::open("https://www.7-zip.org/");
                }
                if winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if row[1].clicked() || winui::enter_pressed(ui) {
                    Outcome::Done(self.dont_show.unwrap_or(false))
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// "Password for an archive": asked when one is encrypted (again when the password was wrong).
pub struct PasswordDialog {
    job: Job,
    wrong: bool,
    password: String,
    /// "Remember it in Options → Archives": unticked until the user ticks it.
    remember: bool,
    focused: bool,
}

impl PasswordDialog {
    fn new(job: Job, wrong: bool) -> Self {
        let password = if wrong {
            job.password.clone().unwrap_or_default()
        } else {
            String::new()
        };
        PasswordDialog {
            job,
            wrong,
            password,
            // Unticked: a password is kept only when the user chooses to.
            remember: false,
            focused: false,
        }
    }

    /// `Done(Some((password, remember)))`: extract with it; `Done(None)` or Closed: leave the
    /// archive.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<Option<(String, bool)>> {
        if crate::app::phone::active(ctx) {
            return self.phone(ctx);
        }
        let name = self
            .job
            .archive
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        window(
            ctx,
            "archive-password",
            "Archive password",
            [380.0, 136.0],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let line = crate::i18n::fmt(
                    if self.wrong {
                        // i18n: in Archive password: {name} is the archive's file name
                        crate::i18n::t("Wrong password for {name}. Type it again:")
                    } else {
                        // i18n: in Archive password: {name} is the archive's file name
                        crate::i18n::t("{name} is protected by a password:")
                    },
                    &[("name", &crate::i18n::isolate(&name))],
                );
                winui::fit(
                    ui,
                    &p,
                    o.x + 11.0,
                    o.y + 21.0,
                    &line,
                    if self.wrong {
                        winui::ERROR()
                    } else {
                        LIGHT_TEXT()
                    },
                    o.x + 369.0,
                    "archive-password-line",
                );
                let edit = winui::password_light(
                    ui,
                    r(o, 11.0, 31.0, 358.0, 23.0),
                    &mut self.password,
                    true,
                );
                // i18n: what a screen reader calls the Archive password window's box
                let label = crate::i18n::t("Archive password");
                ui.ctx().accesskit_node_builder(edit.id, |n| {
                    n.set_label(label);
                    // UI Automation's id (a password box's name is not read out to tools).
                    n.set_author_id("archive-password");
                });
                if !self.focused {
                    edit.request_focus();
                    self.focused = true;
                }
                winui::checkbox_light(
                    ui,
                    o + vec2(11.0, 62.0),
                    &mut self.remember,
                    // i18n: in Archive password: check box: keep the password typed in Options → Archives → Archive passwords, to try it on the next encrypted archives
                    "Remember it for other archives",
                    true,
                );
                let has = !self.password.is_empty();
                // As wide as their labels in this language (#192).
                let [ok_at, skip_at] = winui::buttons_to_right(
                    &ui.painter().clone(),
                    369.0,
                    8.0,
                    &[("Extract", 73.0), ("Cancel", 73.0)],
                    160.0,
                )[..] else {
                    unreachable!("two buttons")
                };
                let ok = winui::button_light(
                    ui,
                    r(o, ok_at.0, 104.0, ok_at.1, 21.0),
                    // i18n: button: extract the archive with the password typed
                    "Extract",
                    if has {
                        ButtonKind::Default
                    } else {
                        ButtonKind::Disabled
                    },
                    false,
                )
                .clicked();
                let skip = winui::button_light(
                    ui,
                    r(o, skip_at.0, 104.0, skip_at.1, 21.0),
                    "Cancel",
                    ButtonKind::Normal,
                    false,
                )
                .clicked();
                if skip || winui::escape_pressed(ui) {
                    Outcome::Done(None)
                } else if (ok || winui::enter_pressed(ui)) && has {
                    Outcome::Done(Some((std::mem::take(&mut self.password), self.remember)))
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

impl ToolDialog {
    /// The window for archive `name` (`/show needs-7zip`).
    pub(crate) fn named(name: &str) -> Self {
        ToolDialog {
            name: name.to_owned(),
            dont_show: Some(false),
        }
    }

    /// The phone's "7-Zip needed": why, and OK. Android has no 7-Zip to install: the line about
    /// installing it and Get 7-Zip are the desktop's only.
    fn phone(&mut self, ctx: &egui::Context) -> Outcome<bool> {
        use crate::phonekit::{self as kit, AskOut};
        let t = kit::tones();
        let line = crate::i18n::fmt(
            crate::i18n::t(
                "{name} is a 7z or RAR archive. MDM extracts those with 7-Zip, which isn't installed.",
            ),
            &[("name", &crate::i18n::isolate(&self.name))],
        );
        // (cfg: a desktop's MDM_PHONE preview keeps Get 7-Zip, which opens its site.)
        let desktop = !cfg!(target_os = "android");
        let mut buttons = Vec::new();
        if desktop {
            buttons.push((crate::i18n::t("Get 7-Zip"), kit::Style::Outlined, true));
        }
        buttons.push((crate::i18n::t("OK"), kit::Style::Primary, true));
        let ok = buttons.len() - 1;
        let mute = self.dont_show.map(|checked| {
            kit::Row::new(crate::i18n::t("Don't show this dialog again"))
                .trailing(kit::Trailing::Switch(checked))
        });
        match kit::ask_sheet(
            ctx,
            egui::Id::unique("needs-7zip-phone"),
            crate::i18n::t("7-Zip needed"),
            &[(line.as_str(), t.on_surface)],
            mute.as_slice(),
            &buttons,
        ) {
            AskOut::Row(_) => {
                if let Some(checked) = &mut self.dont_show {
                    *checked = !*checked;
                }
                Outcome::Open
            }
            AskOut::Button(k) if k == ok => Outcome::Done(self.dont_show.unwrap_or(false)),
            AskOut::Button(_) => {
                crate::launch::open("https://www.7-zip.org/");
                Outcome::Open
            }
            AskOut::Closed => Outcome::Closed,
            AskOut::Open => Outcome::Open,
        }
    }
}

impl PasswordDialog {
    /// The phone's "Archive password": why, a full-width password field (label above), the
    /// "remember it" switch row, Cancel and Extract (only with a password typed).
    fn phone(&mut self, ctx: &egui::Context) -> Outcome<Option<(String, bool)>> {
        use crate::phonekit::{self as kit, Row, Trailing};
        let name = self
            .job
            .archive
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let t = kit::tones();
        let line = crate::i18n::fmt(
            if self.wrong {
                crate::i18n::t("Wrong password for {name}. Type it again:")
            } else {
                crate::i18n::t("{name} is protected by a password:")
            },
            &[("name", &crate::i18n::isolate(&name))],
        );
        let ink = if self.wrong { t.error } else { t.on_surface };
        let has = !self.password.is_empty();
        let id = egui::Id::unique("archive-password-phone");
        let (submitted, foot, closed) = kit::sheet_with_footer(
            ctx,
            id,
            Some(crate::i18n::t("Archive password")),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let w = ui.available_width();
                let g = kit::layout(ui, &line, kit::Type::BodyMedium.font(), ink, w - 48.0, 0);
                let (r, _) =
                    ui.allocate_exact_size(egui::vec2(w, g.size().y + 12.0), egui::Sense::hover());
                kit::draw_from_start(ui, g, kit::start_x(r, 24.0), r.min.y);
                let mut field = ui.new_child(
                    egui::UiBuilder::new().max_rect(
                        ui.available_rect_before_wrap()
                            .shrink2(egui::vec2(24.0, 0.0)),
                    ),
                );
                let out = kit::field(
                    &mut field,
                    id.with("field"),
                    crate::i18n::t("Archive password"),
                    &mut self.password,
                    kit::Keyboard::Text,
                    true,
                    "",
                    None,
                );
                if !self.focused {
                    out.response.request_focus();
                    self.focused = true;
                }
                let used = field.min_rect().height();
                ui.allocate_exact_size(egui::vec2(w, used + 8.0), egui::Sense::hover());
                let row = Row::new(crate::i18n::t("Remember it for other archives"))
                    .trailing(Trailing::Switch(self.remember));
                if kit::row(ui, id.with("remember"), &row).clicked() {
                    self.remember = !self.remember;
                }
                out.submitted
            },
            16.0 + 48.0 + 16.0,
            |ui, foot| {
                let bw = (foot.width() - 32.0 - 8.0) / 2.0;
                let x0 = kit::start_x(foot, 16.0);
                let dir = if crate::winui::rtl() { -1.0 } else { 1.0 };
                let cancel = kit::button(
                    ui,
                    kit::from_start(x0, foot.min.y + 16.0, bw, 48.0),
                    id.with("cancel"),
                    crate::i18n::t("Cancel"),
                    kit::Style::Outlined,
                    true,
                    false,
                )
                .clicked();
                let go = kit::button(
                    ui,
                    kit::from_start(x0 + dir * (bw + 8.0), foot.min.y + 16.0, bw, 48.0),
                    id.with("go"),
                    crate::i18n::t("Extract"),
                    kit::Style::Primary,
                    has,
                    false,
                )
                .clicked();
                (cancel, go)
            },
        );
        let (cancel, go) = foot;
        if cancel || closed {
            Outcome::Done(None)
        } else if (go || submitted) && has {
            kit::haptic();
            Outcome::Done(Some((self.password.clone(), self.remember)))
        } else {
            Outcome::Open
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Category, PackageTag};
    use mdm_extract::VolumeKind;

    /// #1525: a program chosen in Options → Archives is 7-Zip's command line when it lists the
    /// command MDM extracts with, as 7z, 7zz and NanaZipC do; anything else isn't.
    #[test]
    fn a_program_is_7zip_when_it_lists_its_extract_command() {
        let usage = "\n7-Zip 24.08 (x64) : Copyright (c) 1999-2024 Igor Pavlov : 2024-08-11\n\n\
            Usage: 7z <command> [<switches>...] <archive_name> [<file_names>...] [@listfile]\n\n\
            <Commands>\n  a : Add files to archive\n  x : eXtract files with full paths\n";
        assert!(lists_extract(usage));
        assert!(lists_extract(&usage.replace("7-Zip 24.08", "NanaZip 5.0")));
        assert!(!lists_extract(""));
        assert!(!lists_extract("ffmpeg version 8.0 Copyright (c) 2000-2025"));
    }

    /// The 7-Zip found on this computer, when there is one, answers as 7-Zip's command line
    /// (the real program, run as Options → Archives runs a chosen one). Its answer is waited for:
    /// a run at Idle priority beside builds took up to 10 s, past the 5 s it once had.
    #[test]
    fn the_7zip_found_here_answers_as_7zip() {
        if let Some(exe) = mdm_extract::find_7zip() {
            assert!(!opens_a_window(&exe), "{}", exe.display());
            assert!(is_7zip(&exe), "{}", exe.display());
        }
    }

    /// The start of a Windows program: `MZ`, the PE header at 0x80, `subsystem` in its optional
    /// header (`machine`: x64's, the optional header PE32+'s).
    fn pe_head(subsystem: u16) -> Vec<u8> {
        let mut head = vec![0u8; 0x200];
        head[..2].copy_from_slice(b"MZ");
        head[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        head[0x80..0x84].copy_from_slice(b"PE\0\0");
        head[0x84..0x86].copy_from_slice(&0x8664u16.to_le_bytes());
        head[0x98..0x9A].copy_from_slice(&0x20Bu16.to_le_bytes());
        head[0x80 + 92..0x80 + 94].copy_from_slice(&subsystem.to_le_bytes());
        head
    }

    /// A program with a window (an archiver's, picked by mistake) is known from its header and
    /// never run, so it neither shows its window nor waits out the check's limit; a command line
    /// program, or anything that isn't a whole Windows program's header, is run and answers.
    #[test]
    fn a_program_with_a_window_is_known_from_its_header() {
        assert!(windows_gui(&pe_head(2)));
        assert!(!windows_gui(&pe_head(3)), "a command line program");
        let mut cut = pe_head(2);
        cut.truncate(0x80 + 93);
        assert!(!windows_gui(&cut), "cut short");
        let mut far = pe_head(2);
        far[0x3C..0x40].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(!windows_gui(&far), "a header beyond the file");
        assert!(!windows_gui(b"#!/bin/sh\necho\n"));
        assert!(!windows_gui(b""));
        // Real programs: this test's own (a console's) and Windows' File Explorer (a window's),
        // read only.
        let me = std::env::current_exe().unwrap();
        assert!(!opens_a_window(&me), "{}", me.display());
        if let Some(windows) = std::env::var_os("SystemRoot") {
            let explorer = Path::new(&windows).join("explorer.exe");
            assert!(opens_a_window(&explorer), "{}", explorer.display());
            let cmd = Path::new(&windows).join("System32").join("cmd.exe");
            assert!(!opens_a_window(&cmd), "{}", cmd.display());
        }
        // 7-Zip's own window, beside its command line where 7-Zip is installed.
        let window = mdm_extract::find_7zip().map(|exe| exe.with_file_name("7zFM.exe"));
        if let Some(fm) = window.filter(|fm| fm.is_file()) {
            assert!(opens_a_window(&fm), "{}", fm.display());
        }
        assert!(!opens_a_window(Path::new("no-such-program.exe")));
    }

    /// The check runs a program without a display: on Linux one with a window ends at once
    /// instead of showing it.
    #[test]
    fn the_check_runs_a_program_without_a_display() {
        let cmd = check_command(Path::new("7z"));
        let envs: Vec<_> = cmd.get_envs().collect();
        for var in ["DISPLAY", "WAYLAND_DISPLAY"] {
            assert!(
                envs.contains(&(std::ffi::OsStr::new(var), None)),
                "{var} kept"
            );
        }
        assert_eq!(cmd.get_args().count(), 0);
    }

    /// #1525: the chosen program is the one used while its file is there; none chosen, or one
    /// removed since, is the one MDM finds.
    #[test]
    fn the_chosen_7zip_is_used_while_it_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let own = dir.path().join("7z.exe");
        std::fs::write(&own, b"").unwrap();
        assert_eq!(seven_zip_for(&own.display().to_string()), Some(own.clone()));
        let found = mdm_extract::find_7zip();
        assert_eq!(seven_zip_for(""), found);
        std::fs::remove_file(&own).unwrap();
        assert_eq!(seven_zip_for(&own.display().to_string()), found);
    }

    fn item(id: u64, name: &str, status: Status, pkg: Option<u64>) -> Item {
        let mut i = Item::new(
            id,
            format!("https://x.org/{name}").parse().unwrap(),
            PathBuf::from("dl").join(name),
            Category::Compressed,
        );
        i.status = status;
        i.package = pkg.map(|id| PackageTag {
            id,
            name: "p".into(),
            extract: true,
            ..Default::default()
        });
        i
    }

    #[test]
    fn names_of_archives() {
        for n in [
            "a.zip",
            "A.7Z",
            "b.part2.rar",
            "c.r00",
            "d.7z.003",
            "e.tar.gz",
            "f.tgz",
            "g.xz",
        ] {
            assert!(archive_name(n), "{n}");
        }
        for n in ["a.exe", "zip", ".zip", "notes.txt", "movie.mkv"] {
            assert!(!archive_name(n), "{n}");
        }
    }

    #[test]
    fn a_muted_automatic_7zip_reminder_still_explains_a_manual_extract() {
        let mut q = Extracts::new(true);
        let settings = Settings {
            extract_auto: true,
            ..Default::default()
        };
        let mut items = vec![item(1, "sample.rar", Status::Complete, None)];
        q.finished(1, &items, &settings);
        let automatic = q.queue.pop_front().unwrap();
        q.finish(automatic, Err(Error::NoTool), None, &mut items);
        assert!(q.needs_7zip.is_none());
        assert!(!items[0].log.is_empty());
        q.offer(&items[0], &items, &settings, true);
        let manual = q.queue.pop_front().unwrap();
        q.finish(manual, Err(Error::NoTool), None, &mut items);
        assert!(q.needs_7zip.unwrap().dont_show.is_none());
    }

    /// #3391: an archive extracted and removed opens as the folder its files went to.
    #[test]
    fn an_archive_removed_after_extracting_opens_its_folder() {
        let archive = PathBuf::from("dl").join("gone-3391.zip");
        assert_eq!(extracted_to(&archive), None);
        remember_gone(std::slice::from_ref(&archive), Path::new("dl/gone-3391"));
        assert_eq!(extracted_to(&archive), Some(PathBuf::from("dl/gone-3391")));
    }

    /// #3389: an archive downloaded again to the path of one extracted (and deleted) before is
    /// extracted too, not skipped as done; once, while it waits.
    #[test]
    fn the_same_name_downloaded_again_is_extracted_again() {
        let s = Settings {
            extract_auto: true,
            ..Default::default()
        };
        let items = vec![item(1, "archive.zip", Status::Complete, None)];
        let mut q = Extracts::default();
        q.finished(1, &items, &s);
        q.finished(1, &items, &s);
        assert_eq!(q.queue.len(), 1, "queued once while it waits");
        q.queue.pop_front();
        q.finished(1, &items, &s);
        assert_eq!(q.queue.len(), 1, "the new download is extracted");
    }

    #[test]
    fn a_split_archive_waits_for_every_volume() {
        let s = Settings {
            extract_auto: true,
            ..Default::default()
        };
        let mut items = vec![
            item(1, "m.part1.rar", Status::Complete, Some(7)),
            item(2, "m.part2.rar", Status::Downloading, Some(7)),
            item(3, "m.part3.rar", Status::Complete, Some(7)),
            // Another package's volume of the same name is not this set's.
            item(4, "m.part2.rar", Status::Complete, Some(8)),
        ];
        let mut q = Extracts::default();
        q.finished(1, &items, &s);
        q.finished(3, &items, &s);
        assert!(q.queue.is_empty(), "volume 2 is still downloading");
        items[1].status = Status::Complete;
        q.finished(2, &items, &s);
        assert_eq!(q.queue.len(), 1);
        let job = &q.queue[0];
        assert_eq!(job.ids, [1, 2, 3]);
        assert_eq!(job.archive, PathBuf::from("dl").join("m.part1.rar"));
        assert_eq!(job.files.len(), 3);
        // Once only, whichever volume finishes last.
        q.finished(3, &items, &s);
        assert_eq!(q.queue.len(), 1);
        // A gap (volume 2 of another set missing) waits.
        let gap = vec![
            item(5, "g.7z.001", Status::Complete, None),
            item(6, "g.7z.003", Status::Complete, None),
        ];
        q.finished(6, &gap, &s);
        assert_eq!(q.queue.len(), 1);
        assert_eq!(
            volume_key("g.7z.001").map(|v| v.kind),
            Some(VolumeKind::Split)
        );
    }

    #[test]
    fn saved_passwords_are_tried_before_asking_and_the_one_that_fits_goes_first() {
        let settings = Settings {
            archive_passwords: "one\ntwo\npkg".into(),
            ..Default::default()
        };
        let mut items = vec![item(1, "a.7z", Status::Complete, Some(5))];
        items[0].package.as_mut().unwrap().password = Some("pkg".into());
        let mut q = Extracts::default();
        q.finished(1, &items, &settings);
        // Without a password first; then the package's, then the list's, without it twice.
        let job = q.queue.pop_front().unwrap();
        assert_eq!(job.password, None);
        assert_eq!(job.vault, vec!["pkg", "one", "two"]);
        q.finish(job, Err(Error::NeedsPassword), None, &mut items);
        let job = q.queue.pop_front().unwrap();
        assert_eq!(job.password.as_deref(), Some("pkg"));
        let tries = |items: &[Item]| {
            items[0]
                .log
                .iter()
                .filter(|(_, t)| t.contains("saved archive passwords"))
                .count()
        };
        assert_eq!(tries(&items), 0, "the package's isn't a saved one");
        let wrong = || Err(Error::WrongPassword);
        q.finish(job, wrong(), None, &mut items);
        let job = q.queue.pop_front().unwrap();
        assert_eq!(
            (job.password.as_deref(), job.from_vault),
            (Some("one"), true)
        );
        assert!(q.ask.is_none(), "not asked while saved ones are left");
        q.finish(job, wrong(), None, &mut items);
        let job = q.queue.pop_front().unwrap();
        assert_eq!(job.password.as_deref(), Some("two"));
        // The log says it once.
        assert_eq!(tries(&items), 1);
        // "two" fits: it goes first in Options' list.
        q.finish(job.clone(), Ok(Report::default()), None, &mut items);
        assert_eq!(q.take_vault(), vec!["two"]);
        let mut s = settings.clone();
        s.remember_archive_password("two");
        assert_eq!(s.archive_password_list(), vec!["two", "one", "pkg"]);

        // None fits: asked, the last one tried not shown in the box, "Remember it" unticked.
        let mut job = job;
        job.vault.clear();
        q.finish(job, wrong(), None, &mut items);
        let ask = q.ask.as_ref().unwrap();
        assert!(ask.password.is_empty() && !ask.wrong && !ask.remember);
        // Typed, with "Remember it": tried, and kept for the list once it fits.
        q.answer(Some(("typed".into(), true)));
        assert!(
            q.take_vault().is_empty(),
            "not before it opened the archive"
        );
        let job = q.queue.pop_front().unwrap();
        assert_eq!(job.password.as_deref(), Some("typed"));
        assert!(job.vault.is_empty());
        q.finish(job.clone(), Ok(Report::default()), None, &mut items);
        assert_eq!(q.take_vault(), vec!["typed"]);
        // Without "Remember it": used once, never kept.
        let mut job = job;
        q.finish(job.clone(), wrong(), None, &mut items);
        q.answer(Some(("once".into(), false)));
        job = q.queue.pop_front().unwrap();
        q.finish(job, Ok(Report::default()), None, &mut items);
        assert!(q.take_vault().is_empty());
    }

    /// What is extracted from a download is marked as it is (its address without its login), a
    /// torrent's delivered through a debrid account (its address is the magnet link) as the
    /// internet.
    #[test]
    fn extracted_files_are_marked_as_their_archive() {
        // A ZIP holding one empty file, setup.exe, stored (an empty file's CRC is 0).
        let name = b"setup.exe";
        let le16 = |v: usize| (v as u16).to_le_bytes();
        let le32 = |v: usize| (v as u32).to_le_bytes();
        // Version 2.0, no flags, stored, 00:00 on 1980-01-01, CRC and both sizes 0.
        let common = [&le16(20)[..], &[0; 4], &[0, 0, 0x21, 0], &[0; 12]].concat();
        let local = [
            &b"PK\x03\x04"[..],
            &common,
            &le16(name.len()),
            &le16(0),
            name,
        ]
        .concat();
        let central = [
            &b"PK\x01\x02"[..],
            &le16(20),
            &common,
            &le16(name.len()),
            &[0; 12],
            &le32(0),
            name,
        ]
        .concat();
        let end = [
            &b"PK\x05\x06"[..],
            &[0; 4],
            &le16(1),
            &le16(1),
            &le32(central.len()),
            &le32(local.len()),
            &le16(0),
        ]
        .concat();
        let zip = [local, central, end].concat();
        let t = tempfile::tempdir().unwrap();
        for (k, (url, named)) in [
            (
                "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=tools",
                crate::webmark::INTERNET,
            ),
            (
                "ftp://user:pw@files.test/tools.zip",
                "ftp://files.test/tools.zip",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let dir = t.path().join(k.to_string());
            std::fs::create_dir(&dir).unwrap();
            let archive = dir.join("tools.zip");
            std::fs::write(&archive, &zip).unwrap();
            let mut i = item(1, "tools.zip", Status::Complete, None);
            i.url = url.parse().unwrap();
            i.dest = archive.clone();
            let mut q = Extracts::default();
            q.offer(&i, std::slice::from_ref(&i), &Settings::default(), true);
            let job = q.queue.pop_front().expect("queued");
            let report = run(&job, &AtomicBool::new(false)).unwrap();
            assert_eq!(report.files, 1, "{url}");
            crate::webmark::assert_marked(&report.folder.join("setup.exe"), named, None);
        }
    }

    #[test]
    fn a_package_password_is_never_saved_by_itself() {
        // Sent with the links by a page, or typed in Link grabber: used, not kept, unless it is
        // one of Options' archive passwords already (then it moves to the top).
        let mut items = vec![
            item(1, "a.rar", Status::Complete, Some(5)),
            item(2, "b.rar", Status::Complete, Some(6)),
            item(3, "c.rar", Status::Complete, Some(7)),
        ];
        for (i, pw) in [(0, "from-the-site"), (1, "other-site"), (2, "unused")] {
            items[i].package.as_mut().unwrap().password = Some(pw.into());
        }
        let mut q = Extracts::default();
        let s = Settings {
            archive_passwords: "first\nother-site".into(),
            ..Default::default()
        };
        // a and b need theirs, and both open in the same pass. a's isn't in the list: not
        // kept. b's is: it goes to the top.
        q.finished(1, &items, &s);
        q.finished(2, &items, &s);
        let (a, b) = (q.queue.pop_front().unwrap(), q.queue.pop_front().unwrap());
        q.finish(a, Err(Error::NeedsPassword), None, &mut items);
        let a = q.queue.pop_front().unwrap();
        q.finish(b, Err(Error::NeedsPassword), None, &mut items);
        let b = q.queue.pop_front().unwrap();
        q.finish(a, Ok(Report::default()), None, &mut items);
        q.finish(b, Ok(Report::default()), None, &mut items);
        assert_eq!(q.take_vault(), vec!["other-site"]);
        // c opens without a password: its package's is never tried, nor kept.
        q.finished(3, &items, &s);
        let job = q.queue.pop_front().unwrap();
        assert_eq!(job.password, None);
        q.finish(job, Ok(Report::default()), None, &mut items);
        assert!(q.take_vault().is_empty());
        // One that doesn't fit isn't kept.
        let mut items = vec![item(4, "d.rar", Status::Complete, Some(8))];
        items[0].package.as_mut().unwrap().password = Some("wrong".into());
        q.finished(4, &items, &s);
        let job = q.queue.pop_front().unwrap();
        q.finish(job, Err(Error::NeedsPassword), None, &mut items);
        let job = q.queue.pop_front().unwrap();
        q.finish(job, Err(Error::WrongPassword), None, &mut items);
        assert!(q.take_vault().is_empty());
    }

    #[test]
    fn only_what_is_asked_for_is_extracted() {
        let off = Settings::default();
        let items = vec![
            item(1, "a.zip", Status::Complete, None),
            item(2, "b.zip", Status::Complete, Some(3)),
            item(3, "c.exe", Status::Complete, Some(3)),
        ];
        let mut q = Extracts::default();
        // Off in Options: an archive outside a package stays as it is.
        q.finished(1, &items, &off);
        assert!(q.queue.is_empty());
        // Its package says extract.
        q.finished(2, &items, &off);
        assert_eq!(q.queue.len(), 1);
        // Not an archive.
        q.finished(3, &items, &off);
        assert_eq!(q.queue.len(), 1);
        // By hand, whatever Options says (not twice while it waits).
        q.offer(&items[0], &items, &off, true);
        q.offer(&items[0], &items, &off, true);
        assert_eq!(q.queue.len(), 2);
        assert!(!q.queue[0].delete, "Options' default keeps the archive");
    }
}
