//! Downloads' files deleted beside the window (#1170). Delete and Shift+Delete, Delete All
//! Completed and the automation API's `delete` take their rows off the list at once; the files
//! go here, on a thread of their own, one batch after the other in the order they were deleted.
//! Windows can take seconds over one delete (a disk waking up, an antivirus scanning the file,
//! a network or USB drive, a file another program holds), and the window waited for each: 8 s in
//! #1170's report, for one file.
//!
//! A deleted download's place stays held ([`mdm_engine::naming::reserve`]) from the moment its
//! row leaves the list until its files are gone, so a download added meanwhile under that name
//! (or a video under that stem) is numbered as it would be for a file still there: what is
//! deleted here is only ever what the deleted download had, never a file of one that came after.
//!
//! Two threads: one looks for a batch's files and writes down what goes ([`crate::undeleted`]),
//! the other deletes. A batch deleted while thousands of files of the one before still go is so
//! written down at once, and MDM's end or a crash leaves nothing behind that the next start
//! doesn't know of ([`Deleter::resume`]).

use std::collections::{BTreeMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::time::{Duration, Instant};

use mdm_engine::naming::{self, Reservation};
use mdm_tools::video::Looks;

use crate::undeleted::{self, Doom, Entry, Journal, Now};

/// Files found when their download's turn comes, not when it is deleted (a video's leftovers:
/// looking for them reads its folder, once for all those deleted together).
pub type Later = Box<dyn Fn(&mut Looks) -> Vec<PathBuf> + Send>;

/// Whether a file stays because the list holds it, asked at a later start ([`Deleter::resume`]);
/// `true`: one found by its name, which stays too when it could be a listed download's.
pub type Listed = Box<dyn Fn(&Path, bool) -> bool + Send>;

/// A path as it is compared with others: letter case aside.
fn low(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// How a file is deleted (`std::fs::remove_file`; the tests' own).
type Remove = dyn Fn(&Path) -> io::Result<()> + Send + Sync;

/// How a finished file goes to the system's bin ([`crate::trash::to_bin`]; the tests' own). Only
/// for a file promised to the bin: one it refuses stays.
type Bin = dyn Fn(&Path) -> io::Result<()> + Send + Sync;

/// What goes from the disk with one download taken off the list.
pub struct Doomed {
    /// Its name as the list shows it: said when its file can't go.
    name: String,
    /// Where it is saved.
    place: PathBuf,
    /// It was complete: its finished file at `place` goes, and one that can't is said.
    finished: bool,
    /// What else it left there, looked for in its turn.
    later: Option<Later>,
    /// `place`, held from the moment its row left the list. None: another download in this
    /// process held it then (one of this row's that has just stopped and is letting go), or it
    /// is being cleared for a download to start there (`clearing`).
    hold: Option<Reservation>,
    /// Its files go so that a download starts at `place` afresh ([`Doomed::clearing`]): the
    /// downloads starting in its folder wait for them meanwhile.
    clearing: Option<naming::Clearing>,
    /// Files never deleted with it: other downloads' places (letter case aside).
    spare: Vec<PathBuf>,
    /// The finished files of those deleted with it ([`low`]): each goes, or stays, with its own
    /// download, never as what this one left beside it.
    others: Arc<HashSet<String>>,
    /// Its finished file goes to the system's bin (#2661, [`crate::trash`]), as the delete
    /// question promised: decided there, once, never again here. One the bin refuses stays,
    /// and is said: never deleted for good instead.
    to_bin: bool,
}

impl Doomed {
    /// A download's files, as its row leaves the list (on the window's thread: no disk here).
    pub fn new(name: String, place: PathBuf, finished: bool, later: Option<Later>) -> Doomed {
        let hold = naming::reserve(&place);
        Doomed {
            name,
            place,
            finished,
            later,
            hold,
            clearing: None,
            spare: Vec::new(),
            others: Default::default(),
            to_bin: false,
        }
    }

    /// A download's files deleted for a download that starts at `place` afresh, under the same
    /// name (a Redownload, a duplicate overwritten, a restart under the same name). Its name
    /// isn't held, so that the next download takes it; instead the downloads that start in its
    /// folder, and the looks that number a name there, wait until these files are gone
    /// ([`naming::clear`]): none starts writing at `place` before then, nor finds the old state.
    pub fn clearing(name: String, place: PathBuf, finished: bool, later: Option<Later>) -> Doomed {
        let clearing = Some(naming::clear(&place));
        Doomed {
            name,
            place,
            finished,
            later,
            hold: None,
            clearing,
            spare: Vec::new(),
            others: Default::default(),
            to_bin: false,
        }
    }

    /// Whether its finished file goes to the bin (#2661): true, only there; false, for good.
    /// As the delete question said (`crate::trash::Bins`).
    pub fn binned(mut self, to_bin: bool) -> Doomed {
        self.to_bin = to_bin;
        self
    }

    /// These files stay, whatever else goes: other downloads' places.
    pub fn sparing(mut self, spare: Vec<PathBuf>) -> Doomed {
        self.spare = spare;
        self
    }

    /// What goes, in order: its resume state and part file, what it left beside them, then its
    /// finished file (last: its name stays taken on the disk as long as anything of it is
    /// there), never a spared one. Its leftovers are looked for here, so this is off the
    /// window's thread.
    fn files(&self, looks: &mut Looks) -> (Vec<Doom>, Option<Doom>) {
        let spare: Vec<String> = self.spare.iter().map(|p| low(p)).collect();
        let own = low(&self.place);
        let kept = |f: &Doom| {
            let path = low(&f.path);
            !spare.contains(&path) && !(f.beside && path != own && self.others.contains(&path))
        };
        let mut working = vec![
            Doom::new(mdm_engine::state::state_path(&self.place), false),
            Doom::new(naming::part_path(&self.place), false),
        ];
        for f in self.later.as_ref().map(|l| l(looks)).unwrap_or_default() {
            if !working.iter().any(|w| w.path == f) && !(self.finished && f == self.place) {
                working.push(Doom::new(f, true));
            }
        }
        working.retain(kept);
        let finished = Some(Doom::new(self.place.clone(), false));
        let finished = finished.filter(|f| self.finished && kept(f));
        (working, finished)
    }

    /// [`Doomed::files`], all of them in order (tests).
    #[cfg(test)]
    pub fn all_files(self) -> Vec<PathBuf> {
        let (working, finished) = self.files(&mut Looks::default());
        (working.into_iter().chain(finished))
            .map(|f| f.path)
            .collect()
    }
}

/// A download's files, looked for and written down: what is left is to delete them.
struct Ready {
    doomed: Doomed,
    working: Vec<Doom>,
    finished: Option<Doom>,
    /// Its number in the batch's record.
    line: Option<usize>,
    /// From an earlier run's record: each file goes only if it is the very file recorded.
    left: bool,
}

impl Ready {
    /// Looked for now, each file as it is now noted.
    fn new(doomed: Doomed, looks: &mut Looks) -> Ready {
        // Paused a moment before and still writing to a slow disk (#1328): its last write and
        // its resume state come first, so neither comes back after the delete.
        naming::wait_settled(&doomed.place);
        let (mut working, mut finished) = doomed.files(looks);
        for f in working.iter_mut().chain(&mut finished) {
            f.note();
        }
        Ready {
            doomed,
            working,
            finished,
            line: None,
            left: false,
        }
    }

    /// What the record says of it. None when it has nothing on the disk.
    fn entry(&self) -> Option<Entry> {
        let d = &self.doomed;
        let files: Vec<Doom> = (self.working.iter().chain(&self.finished))
            .filter(|f| f.there)
            .cloned()
            .collect();
        let entry = Entry {
            name: d.name.clone(),
            place: d.place.clone(),
            finished: d.finished,
            to_bin: d.to_bin,
            clearing: d.clearing.is_some(),
            files,
        };
        entry.checked()
    }

    /// One of an earlier run's record, its place held again.
    fn left(line: usize, e: Entry) -> Ready {
        let (mut working, mut finished) = (Vec::new(), None);
        for f in e.files {
            if f.path == e.place {
                finished = Some(f);
            } else {
                working.push(f);
            }
        }
        Ready {
            doomed: if e.clearing {
                Doomed::clearing(e.name, e.place, e.finished, None)
            } else {
                Doomed::new(e.name, e.place, e.finished, None)
            }
            .binned(e.to_bin),
            working,
            finished,
            line: Some(line),
            left: true,
        }
    }
}

/// A finished file that couldn't be deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub name: String,
    pub error: String,
}

/// How long a deleted download's place may stay held by its own run that has just stopped,
/// before the place is taken for another download's and its files are left alone.
const LET_GO: Duration = Duration::from_secs(2);

/// The finished files that couldn't go in this run ([`low`]), each said to have stayed: never
/// deleted after all as what another download left beside it.
type Stayed = Mutex<HashSet<String>>;

/// How one download's delete went.
enum Went {
    /// Its files are gone, or aren't its own any more.
    Done,
    /// Its finished file (an earlier run's: any of its files) stays, and is said.
    Stayed(Failure),
    /// An earlier run's, on a drive that isn't there now: a later start's.
    Away,
}

/// One download's files: its resume state and part file, what it left beside them, then its
/// finished file, last, so its name stays taken on the disk as long as anything of it is there.
/// A file already gone is no failure, and only the finished file's are told: the rest is the
/// download's own working data.
fn delete_one(r: &mut Ready, remove: &Remove, bin: &Bin, stayed: &Stayed) -> Went {
    let d = &mut r.doomed;
    naming::wait_settled(&d.place);
    let held = d.hold.is_some();
    let hold = d.hold.take().or_else(|| {
        let until = Instant::now() + LET_GO;
        loop {
            if let Some(h) = naming::reserve(&d.place) {
                break Some(h);
            }
            if Instant::now() >= until {
                break None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });
    let Some(hold) = hold else {
        tracing::warn!(
            "delete: another download is saving as {} now; the deleted one's files stay",
            d.place.display()
        );
        return Went::Done;
    };
    // Not held as its files were looked for (its own run may have been letting go still): looked
    // for again.
    if !held && !r.left {
        (r.working, r.finished) = d.files(&mut Looks::default());
    }
    // A place cleared for a download on the list: another file there now is that one's, begun
    // since, and nothing to say.
    let clearing = d.clearing.is_some();
    let told = |f: &Doom| !clearing || f.seen.is_none();
    let mut kept = false;
    for f in &r.working {
        if f.beside && stayed.lock().unwrap().contains(&low(&f.path)) {
            continue;
        }
        let goes = if r.left {
            match f.now() {
                Now::Same => true,
                Now::Gone => false,
                Now::Away => return Went::Away,
                Now::Other => {
                    kept |= told(f);
                    false
                }
            }
        } else {
            // Found by its name a while ago: not one that took the name since.
            !(f.beside && f.replaced())
        };
        if goes {
            let _ = remove(&f.path);
        }
    }
    if r.left {
        match r.finished.as_ref().map(Doom::now) {
            Some(Now::Away) => return Went::Away,
            Some(Now::Other) => {
                kept |= r.finished.as_ref().is_some_and(told);
                r.finished = None;
            }
            _ => {}
        }
    }
    // The finished file to the bin, where it can be had back (#2661); for good where the
    // delete question said so. Nothing is decided again here: one the bin refuses stays,
    // never deleted for good instead.
    let gone = |f: &Path| if d.to_bin { bin(f) } else { remove(f) };
    let error = match r.finished.take().map(|f| gone(&f.path)) {
        Some(Err(e)) if e.kind() != io::ErrorKind::NotFound => Some(e.to_string()),
        _ => kept.then(kept_text),
    };
    if error.is_some() {
        stayed.lock().unwrap().insert(low(&d.place));
    }
    // Its place let go first, then the downloads waiting in its folder go on: the one that
    // starts there finds its name free.
    drop(hold);
    drop(d.clearing.take());
    error.map_or(Went::Done, |error| {
        Went::Stayed(Failure {
            name: std::mem::take(&mut d.name),
            error,
        })
    })
}

/// Why a file an earlier run was to delete stays.
pub fn kept_text() -> String {
    // i18n: after "{file} could not be deleted from the disk: ": MDM was closed while it was still deleting, and at its next start can't be sure it is still the same file
    crate::i18n::t("MDM was closed first, and the file may have changed since, so it was kept")
        .to_owned()
}

/// A batch, in order, marked in its record as it goes; the finished files that couldn't go.
fn delete_batch(
    batch: Vec<Ready>,
    mut journal: Option<Journal>,
    remove: &Remove,
    bin: &Bin,
    refused: &Stayed,
) -> Vec<Failure> {
    let (mut failures, mut stayed) = (Vec::new(), Vec::new());
    let (mut away, mut tried) = (0, false);
    for mut r in batch {
        if r.left && !tried {
            tried = true;
            // A drive that isn't there isn't a try.
            let there = r
                .doomed
                .place
                .parent()
                .is_some_and(mdm_engine::docs::is_dir);
            if let Some(j) = journal.as_mut().filter(|_| there) {
                j.trying();
            } else {
                tried = false;
            }
        }
        match delete_one(&mut r, remove, bin, refused) {
            Went::Done => {
                if let (Some(j), Some(n)) = (&mut journal, r.line) {
                    j.mark(n);
                }
            }
            // Not marked: said once the batch is through, by the next start if this one ends.
            Went::Stayed(f) => {
                failures.push(f);
                stayed.extend(r.line);
            }
            Went::Away => away += 1,
        }
    }
    if away > 0 {
        tracing::info!("delete: {away} deleted download(s)' files are on a drive that is away");
        if let Some(mut j) = journal {
            stayed.into_iter().for_each(|n| j.mark(n));
        }
    } else if let Some(j) = journal {
        j.remove();
    }
    failures
}

/// What is said of a batch's failures: one message however many there were, the first named.
pub fn failures_text(failures: &[Failure]) -> Option<String> {
    let first = failures.first()?;
    let mut text = crate::i18n::fmt(
        // i18n: a message: a deleted download's file stayed on the disk; {file} = its name
        crate::i18n::t("{file} could not be deleted from the disk: {error}"),
        &[
            ("file", &crate::i18n::isolate(&first.name)),
            ("error", &first.error),
        ],
    );
    let more = failures.len() as u64 - 1;
    if more > 0 {
        // A blank line: a single break is flowed away in every language but English
        // (winui::paragraph).
        text.push_str("\n\n");
        text += &crate::i18n::tn(
            // i18n: the message's next line: how many more deleted files stayed on the disk
            more,
            "{n} more file could not be deleted either.",
            "{n} more files could not be deleted either.",
        );
    }
    Some(text)
}

/// What the thread that looks is handed, in order.
enum Work {
    /// A batch, and its number while it isn't written down yet.
    Delete(Vec<Doomed>, u64),
    Rewrite(Rewrite),
    /// What earlier runs left.
    Resume(Listed),
    /// One of them, read already.
    Left(Next),
}

/// What it hands on to the thread that deletes.
enum Next {
    Delete(Vec<Ready>, Option<Journal>),
    Rewrite(Rewrite),
}

/// A download's own file at a place rewritten ([`Deleter::rewrite`]); the downloads that start in
/// its folder wait meanwhile.
struct Rewrite(Box<dyn FnOnce() + Send>, naming::Clearing);

impl Rewrite {
    fn run(self) {
        let began = Instant::now();
        (self.0)();
        drop(self.1);
        if began.elapsed() >= Duration::from_secs(1) {
            tracing::info!(
                "rewrite: a download's own file took {} ms, beside the window",
                began.elapsed().as_millis()
            );
        }
    }
}

/// How long the list's save waits for a batch to be written down ([`Deleter::recording`]): a
/// drive that doesn't answer holds the look at its files, never the list for good.
const RECORD_WAIT: Duration = Duration::from_secs(10);

/// What the window's thread and the deleter's share.
struct Core {
    remove: Box<Remove>,
    bin: Box<Bin>,
    report: Box<dyn Fn(Vec<Failure>) + Send + Sync>,
    pending: (Mutex<usize>, Condvar),
    /// Where the batches are written down; None: nowhere.
    records: Option<PathBuf>,
    /// This run's records are named so, then the batch's number.
    run: String,
    /// The batches handed over and not written down yet, as far as is known without a look; none
    /// of a batch's once that much of it is ([`Deleter::write_down`]).
    unrecorded: Mutex<BTreeMap<u64, (Instant, Vec<Entry>)>>,
    /// Held while one is written, so that a record with no look never replaces a full one.
    writing: Mutex<()>,
    stayed: Stayed,
}

impl Core {
    fn done(&self) {
        *self.pending.0.lock().unwrap() -= 1;
        self.pending.1.notify_all();
    }

    fn write(&self, batch: u64, entries: Vec<Entry>) -> Option<Journal> {
        let dir = self.records.as_ref().filter(|_| !entries.is_empty())?;
        let clears = entries.iter().all(|e| e.clearing);
        let kind = if clears { undeleted::CLEARING } else { "" };
        Journal::write(dir, &format!("{}-{batch:06}{kind}", self.run), entries)
            // The files go all the same (a full disk is why they are deleted, maybe).
            .inspect_err(|e| {
                tracing::warn!("delete: what is being deleted can't be written down ({e})");
            })
            .ok()
    }

    /// A batch looked for and written down.
    fn ready(&self, mut batch: Vec<Doomed>, number: u64) -> Next {
        let mut looks = Looks::default();
        if batch.iter().any(|d| d.later.is_some()) {
            let finished = batch.iter().filter(|d| d.finished);
            let others: Arc<HashSet<String>> = Arc::new(finished.map(|d| low(&d.place)).collect());
            for d in &mut batch {
                d.others = others.clone();
            }
        }
        let mut ready: Vec<Ready> = (batch.into_iter())
            .map(|d| Ready::new(d, &mut looks))
            .collect();
        let mut entries = Vec::new();
        if self.records.is_some() {
            for r in &mut ready {
                if let Some(e) = r.entry() {
                    r.line = Some(entries.len());
                    entries.push(e);
                }
            }
        }
        let _writing = self.writing.lock().unwrap();
        let journal = self.write(number, entries);
        self.unrecorded.lock().unwrap().remove(&number);
        Next::Delete(ready, journal)
    }

    /// What earlier runs left, less what the list holds (`listed`): the places they cleared for a
    /// download on the list, or the rest.
    fn left(&self, listed: &Listed, clearing: bool) -> Vec<Next> {
        let Some(dir) = &self.records else {
            return Vec::new();
        };
        let mut next = Vec::new();
        for left in undeleted::left(dir, clearing) {
            let mut entries = left.entries;
            entries.retain_mut(|(_, e)| {
                e.files.retain(|f| !listed(&f.path, f.beside));
                !listed(&e.place, false)
            });
            if left.given_up {
                let failures: Vec<Failure> = (entries.into_iter())
                    .filter(|(_, e)| {
                        // In a cleared place another file is the new download's.
                        (e.files.iter().map(Doom::now))
                            .any(|now| now == Now::Same || !e.clearing && now == Now::Other)
                    })
                    .map(|(_, e)| Failure {
                        name: e.name,
                        error: kept_text(),
                    })
                    .collect();
                tracing::warn!(
                    "delete: an earlier run's deletes are given up: {} download(s)' files stay",
                    failures.len()
                );
                left.journal.remove();
                if !failures.is_empty() {
                    (self.report)(failures);
                }
                continue;
            }
            tracing::info!(
                "delete: MDM ended before {} deleted download(s)' files were gone: going on",
                entries.len()
            );
            let ready = entries
                .into_iter()
                .map(|(n, e)| Ready::left(n, e))
                .collect();
            next.push(Next::Delete(ready, Some(left.journal)));
        }
        next
    }

    fn carry_out(&self, next: Next) {
        match next {
            Next::Rewrite(r) => r.run(),
            Next::Delete(batch, journal) => {
                let (many, began) = (batch.len(), Instant::now());
                let failures =
                    delete_batch(batch, journal, &*self.remove, &*self.bin, &self.stayed);
                // What a disk held, for a report's log.
                if began.elapsed() >= Duration::from_secs(1) {
                    tracing::info!(
                        "delete: {many} deleted download(s)' files took {} ms, beside the window",
                        began.elapsed().as_millis()
                    );
                }
                if !failures.is_empty() {
                    (self.report)(failures);
                }
            }
        }
        self.done();
    }

    /// `work` made ready and handed on, in order.
    fn prepare(&self, work: Work, mut hand_on: impl FnMut(Next)) {
        match work {
            Work::Delete(batch, number) => hand_on(self.ready(batch, number)),
            Work::Rewrite(r) => hand_on(Next::Rewrite(r)),
            Work::Left(next) => hand_on(next),
            Work::Resume(listed) => {
                let left = self.left(&listed, false);
                *self.pending.0.lock().unwrap() += left.len();
                left.into_iter().for_each(hand_on);
                self.done();
            }
        }
    }
}

/// The threads that delete, and the batches they have yet to finish. They start with the first
/// batch (most runs of MDM delete nothing), and end once this is dropped and their work done.
pub struct Deleter {
    /// None inside when no thread could be made: then each batch goes on the caller's.
    tx: std::cell::OnceCell<Option<mpsc::Sender<Work>>>,
    core: Arc<Core>,
    batches: std::cell::Cell<u64>,
}

impl Deleter {
    /// Deleting from the disk; a batch's failures told in the main window's notice
    /// (`dialogs::tell`), which `wake` has drawn.
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Deleter {
        Deleter::recording_in(
            undeleted::folder(),
            // Through a folder's grant on a removable drive (#3243), else by path.
            mdm_engine::docs::remove_file,
            crate::trash::to_bin,
            move |failures| {
                if let Some(text) = failures_text(&failures) {
                    crate::dialogs::tell(crate::i18n::mark("Delete"), text);
                    wake();
                }
            },
        )
    }

    /// [`Deleter::new`] with its own way to delete a file and to say what failed; a file sent
    /// to the bin is deleted the same way, as a test build's bin does (`trash::to_bin`) (tests).
    #[cfg(test)]
    pub(crate) fn with(
        remove: impl Fn(&Path) -> io::Result<()> + Send + Sync + 'static,
        report: impl Fn(Vec<Failure>) + Send + Sync + 'static,
    ) -> Deleter {
        let remove = Arc::new(remove);
        let bin = remove.clone();
        Deleter::with_bin(move |p| (*remove)(p), move |p| (*bin)(p), report)
    }

    /// [`Deleter::new`] with its own way to delete a file, to send a finished one to the bin,
    /// and to say what failed (tests).
    #[cfg(test)]
    pub(crate) fn with_bin(
        remove: impl Fn(&Path) -> io::Result<()> + Send + Sync + 'static,
        bin: impl Fn(&Path) -> io::Result<()> + Send + Sync + 'static,
        report: impl Fn(Vec<Failure>) + Send + Sync + 'static,
    ) -> Deleter {
        Deleter::recording_in(None, remove, bin, report)
    }

    /// [`Deleter::new`] with its own ways, and the batches written down in `records`.
    pub(crate) fn recording_in(
        records: Option<PathBuf>,
        remove: impl Fn(&Path) -> io::Result<()> + Send + Sync + 'static,
        bin: impl Fn(&Path) -> io::Result<()> + Send + Sync + 'static,
        report: impl Fn(Vec<Failure>) + Send + Sync + 'static,
    ) -> Deleter {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let core = Arc::new(Core {
            remove: Box::new(remove),
            bin: Box::new(bin),
            report: Box::new(report),
            pending: Default::default(),
            records,
            run: format!(
                "{:014}-{}",
                now.unwrap_or_default().as_millis(),
                std::process::id()
            ),
            unrecorded: Default::default(),
            writing: Default::default(),
            stayed: Default::default(),
        });
        Deleter {
            tx: Default::default(),
            core,
            batches: Default::default(),
        }
    }

    /// The two threads, started: each ends when what hands it work is gone.
    fn start(&self) -> Option<mpsc::Sender<Work>> {
        let (tx, rx) = mpsc::channel::<Work>();
        let (next_tx, next_rx) = mpsc::channel::<Next>();
        let deleting = std::thread::Builder::new()
            .name("delete files".into())
            .spawn({
                let core = self.core.clone();
                move || next_rx.into_iter().for_each(|next| core.carry_out(next))
            });
        let looking = deleting.and_then(|_| {
            let core = self.core.clone();
            std::thread::Builder::new()
                .name("files to delete".into())
                .spawn(move || {
                    for work in rx {
                        core.prepare(work, |next| {
                            // The other thread gone (it can't be): here.
                            if let Err(mpsc::SendError(next)) = next_tx.send(next) {
                                core.carry_out(next);
                            }
                        });
                    }
                })
        });
        looking
            .inspect_err(|e| {
                tracing::warn!("delete: no thread to delete files on ({e}); they go at once");
            })
            .ok()
            .map(|_| tx)
    }

    fn hand_over(&self, work: Work) {
        *self.core.pending.0.lock().unwrap() += 1;
        let work = match self.tx.get_or_init(|| self.start()) {
            Some(tx) => match tx.send(work) {
                Ok(()) => return,
                Err(mpsc::SendError(work)) => work,
            },
            None => work,
        };
        self.core.prepare(work, |next| self.core.carry_out(next));
    }

    /// Delete these downloads' files, after the batches before. Returns at once.
    pub fn delete(&self, batch: Vec<Doomed>) {
        if batch.is_empty() {
            return;
        }
        let number = self.batches.get() + 1;
        self.batches.set(number);
        if self.core.records.is_some() {
            let entries: Vec<Entry> = (batch.iter())
                .map(|d| Entry {
                    clearing: d.clearing.is_some(),
                    ..Entry::new(d.name.clone(), d.place.clone(), d.finished, d.to_bin)
                })
                .collect();
            if !entries.is_empty() {
                let mut unrecorded = self.core.unrecorded.lock().unwrap();
                unrecorded.insert(number, (Instant::now(), entries));
            }
        }
        self.hand_over(Work::Delete(batch, number));
    }

    /// Go on with what an earlier run of MDM left when it ended in the middle of a delete: each
    /// file that is still the very file it was, never one `listed` says the list holds. Beside
    /// the caller; returns at once.
    ///
    /// The places it was clearing for a download on the list are read here, so that this one
    /// doesn't start before its old files are gone; `started` says what of theirs the list holds
    /// (that download, not begun, doesn't).
    pub fn resume(&self, listed: Listed, started: &Listed) {
        for next in self.core.left(started, true) {
            self.hand_over(Work::Left(next));
        }
        self.hand_over(Work::Resume(listed));
    }

    /// Whether an earlier run left something ([`Deleter::resume`]).
    pub fn left_over(&self) -> bool {
        self.core.records.as_deref().is_some_and(undeleted::any)
    }

    /// A batch handed over a moment ago isn't written down yet: the list is saved without its
    /// rows only after that, so that a crash in between leaves them on one of the two.
    pub fn recording(&self) -> bool {
        (self.core.unrecorded.lock().unwrap().values())
            .any(|(since, _)| since.elapsed() < RECORD_WAIT)
    }

    /// Rewrite a download's own file at `place` (its resume state: File Properties' new address,
    /// #1170's follow-ups) with `job`, after the deletes before, beside the caller; returns at
    /// once. The downloads that start in its folder meanwhile, the one of `place` among them,
    /// wait until it is done ([`naming::clear`]), so none reads it half-way or before.
    pub fn rewrite(&self, place: &Path, job: impl FnOnce() + Send + 'static) {
        // After the last save of a download paused a moment before (#1328), which would write
        // over it.
        let at = place.to_owned();
        let job = move || {
            naming::wait_settled(&at);
            job();
        };
        self.hand_over(Work::Rewrite(Rewrite(Box::new(job), naming::clear(place))));
    }

    /// Wait until every batch handed over is deleted, for at most `wait` (MDM's end: a disk that
    /// holds a delete doesn't hold the exit). True when none is left. The next start goes on
    /// with what is.
    pub fn finish(&self, wait: Duration) -> bool {
        let (n, done) = &self.core.pending;
        let left = n.lock().unwrap();
        let (left, _) = done.wait_timeout_while(left, wait, |n| *n > 0).unwrap();
        *left == 0
    }

    /// MDM ends: a batch still not written down (the drive its files are on doesn't answer) is
    /// now, its files not looked at. The next start then can't tell them from others, so it
    /// deletes none and says so. For at most `wait`; once for each batch. False when that wasn't
    /// long enough.
    pub fn write_down(&self, wait: Duration) -> bool {
        if !self.unwritten() {
            return true;
        }
        let (core, (tx, rx)) = (self.core.clone(), mpsc::channel::<()>());
        let written = std::thread::Builder::new().spawn(move || {
            let _writing = core.writing.lock().unwrap();
            let batches = core.unrecorded.lock().unwrap().clone();
            for (number, (_, entries)) in batches {
                if core.write(number, entries).is_some()
                    && let Some((_, entries)) = core.unrecorded.lock().unwrap().get_mut(&number)
                {
                    entries.clear();
                }
            }
            let _ = tx.send(());
        });
        let in_time = written.is_ok() && rx.recv_timeout(wait).is_ok();
        if !in_time {
            tracing::warn!("delete: what is still being deleted wasn't written down in time");
        }
        in_time
    }

    /// Whether [`Deleter::write_down`] has something to write.
    pub fn unwritten(&self) -> bool {
        (self.core.unrecorded.lock().unwrap().values()).any(|(_, entries)| !entries.is_empty())
    }

    /// The records' disk doesn't answer until this is dropped (tests).
    #[cfg(test)]
    pub(crate) fn hold_records(&self) -> mpsc::Sender<()> {
        let (core, (tx, rx), (held, is_held)) =
            (self.core.clone(), mpsc::channel(), mpsc::channel());
        std::thread::spawn(move || {
            let _writing = core.writing.lock().unwrap();
            held.send(()).unwrap();
            let _: Result<(), _> = rx.recv();
        });
        is_held.recv().unwrap();
        tx
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use super::*;

    fn doomed(place: &Path, finished: bool) -> Doomed {
        Doomed::new(
            place.file_name().unwrap().to_string_lossy().into_owned(),
            place.to_owned(),
            finished,
            None,
        )
    }

    /// A deleter whose deletes are recorded (and then made by `remove`), its failures sent back.
    #[allow(clippy::type_complexity)]
    fn recorded(
        remove: impl Fn(&Path) -> io::Result<()> + Send + Sync + 'static,
    ) -> (
        Deleter,
        Arc<Mutex<Vec<PathBuf>>>,
        mpsc::Receiver<Vec<Failure>>,
    ) {
        let seen: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let deleter = Deleter::with(
            {
                let seen = seen.clone();
                move |p| {
                    seen.lock().unwrap().push(p.to_owned());
                    remove(p)
                }
            },
            move |f| {
                let _ = tx.lock().unwrap().send(f);
            },
        );
        (deleter, seen, rx)
    }

    /// Each download's files in turn, in the order deleted, batch after batch: its state and
    /// part file, then what it left, then its finished file (an unfinished one has none).
    #[test]
    fn files_go_in_order_the_finished_one_last() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let (a, b, c) = (d.join("a.zip"), d.join("b.iso"), d.join("c.mp4"));
        for f in [
            &a,
            &naming::part_path(&b),
            &mdm_engine::state::state_path(&b),
            &d.join("c.f137.mp4"),
        ] {
            std::fs::write(f, b"x").unwrap();
        }
        let (deleter, seen, failures) = recorded(|p| std::fs::remove_file(p));
        let left = d.join("c.f137.mp4");
        let later: Later = Box::new(move |_| vec![left.clone()]);
        deleter.delete(vec![doomed(&a, true), doomed(&b, false)]);
        deleter.delete(vec![Doomed::new(
            "c.mp4".into(),
            c.clone(),
            true,
            Some(later),
        )]);
        assert!(deleter.finish(Duration::from_secs(10)));
        let state = mdm_engine::state::state_path;
        assert_eq!(
            *seen.lock().unwrap(),
            vec![
                state(&a),
                naming::part_path(&a),
                a.clone(),
                state(&b),
                naming::part_path(&b),
                state(&c),
                naming::part_path(&c),
                d.join("c.f137.mp4"),
                c.clone(),
            ]
        );
        assert_eq!(std::fs::read_dir(d).unwrap().count(), 0, "all gone");
        // A finished file already gone (c.mp4 never was there) isn't a failure.
        assert!(failures.try_recv().is_err());
    }

    /// A finished file that can't go is said, once a batch for all of them; a state or part
    /// file that can't, or a file gone already, isn't; the rest of the batch still goes.
    #[test]
    fn failures_are_collected_per_batch() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let names = ["held 1.bin", "gone.bin", "held 2.bin", "fine.bin"];
        for n in ["held 1.bin", "held 2.bin", "fine.bin"] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        let (deleter, seen, failures) = recorded(|p| {
            let name = p.file_name().unwrap().to_string_lossy();
            if name.starts_with("held") {
                Err(io::Error::new(io::ErrorKind::PermissionDenied, "in use"))
            } else {
                std::fs::remove_file(p)
            }
        });
        deleter.delete(names.iter().map(|n| doomed(&d.join(n), true)).collect());
        let told = failures.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(
            told,
            vec![
                Failure {
                    name: "held 1.bin".into(),
                    error: "in use".into()
                },
                Failure {
                    name: "held 2.bin".into(),
                    error: "in use".into()
                },
            ]
        );
        assert!(deleter.finish(Duration::from_secs(10)));
        assert!(failures.try_recv().is_err(), "one report for the batch");
        assert!(!d.join("fine.bin").exists());
        assert!(seen.lock().unwrap().contains(&d.join("gone.bin")));
        let text = failures_text(&told).unwrap();
        assert!(
            text.contains("held 1.bin") && text.contains("in use"),
            "{text}"
        );
        assert!(text.contains("1 more file could not be deleted"), "{text}");
        assert!(!failures_text(&told[..1]).unwrap().contains("more"));
        // Its own line in every language (a translation's single breaks are flowed away).
        assert!(text.contains("\n\n1 more"), "{text}");
        assert_eq!(failures_text(&[]), None);
    }

    /// #2661: a binned download's finished file goes to the bin, its state and part file for
    /// good; one the bin refuses stays on the disk and is said, never deleted for good instead
    /// (#2946: the question promised the bin from the list's size, and the file on the disk
    /// turned out too big for it); one the question said goes for good (a drive with no bin)
    /// never reaches the bin.
    #[test]
    fn a_finished_file_goes_to_the_bin_or_stays() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let bin_dir = d.join("bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        let (film, refused, share, plain) = (
            d.join("film.mkv"),
            d.join("refused.iso"),
            d.join("share.zip"),
            d.join("plain.bin"),
        );
        for f in [
            &film,
            &naming::part_path(&film),
            &mdm_engine::state::state_path(&film),
            &refused,
            &share,
            &plain,
        ] {
            std::fs::write(f, b"x").unwrap();
        }
        let removed: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
        let binned: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
        let (tx, failures) = mpsc::channel();
        let tx = Mutex::new(tx);
        let deleter = Deleter::with_bin(
            {
                let removed = removed.clone();
                move |p| {
                    removed.lock().unwrap().push(p.to_owned());
                    std::fs::remove_file(p)
                }
            },
            {
                let (binned, bin_dir) = (binned.clone(), bin_dir.clone());
                move |p| {
                    binned.lock().unwrap().push(p.to_owned());
                    let name = p.file_name().unwrap().to_string_lossy().into_owned();
                    match name.as_str() {
                        // Bigger on the disk than the list said, too big for the bin: stopped.
                        "refused.iso" => Err(io::Error::other("the bin can't take it")),
                        _ => std::fs::rename(p, bin_dir.join(&name)),
                    }
                }
            },
            move |f| {
                let _ = tx.lock().unwrap().send(f);
            },
        );
        deleter.delete(vec![
            doomed(&film, true).binned(true),
            doomed(&refused, true).binned(true),
            doomed(&share, true).binned(false),
            doomed(&plain, true),
        ]);
        let told = failures.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(deleter.finish(Duration::from_secs(10)));
        assert_eq!(
            told,
            vec![Failure {
                name: "refused.iso".into(),
                error: "the bin can't take it".into()
            }]
        );
        // In the bin, where it can be had back; its working files gone for good.
        assert!(!film.exists());
        assert!(bin_dir.join("film.mkv").exists());
        assert!(!naming::part_path(&film).exists());
        assert!(!mdm_engine::state::state_path(&film).exists());
        // Refused: still on the disk, never removed.
        assert!(refused.exists());
        let removed = removed.lock().unwrap().clone();
        assert!(!removed.contains(&refused), "{removed:?}");
        assert!(!removed.contains(&film), "{removed:?}");
        // Said to go for good (no bin on its drive): the bin never asked.
        assert!(!share.exists() && removed.contains(&share));
        assert!(!plain.exists() && removed.contains(&plain));
        assert_eq!(*binned.lock().unwrap(), vec![film, refused]);
    }

    /// The window hands a batch over and goes on: a delete the disk holds for seconds holds the
    /// deleter's thread only. Its place stays taken meanwhile: a download added under its name
    /// is numbered, and the name is free once its files are gone.
    #[test]
    fn a_slow_disk_never_holds_the_caller() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let file = d.join("slow.bin");
        std::fs::write(&file, b"x").unwrap();
        let (go, wait) = mpsc::channel::<()>();
        let wait = Mutex::new(wait);
        let (deleter, _, _) = recorded(move |p| {
            if p.extension().is_some_and(|e| e == "bin") {
                // The disk answers when the test says so (at most 30 s).
                let _ = wait.lock().unwrap().recv_timeout(Duration::from_secs(30));
            }
            std::fs::remove_file(p)
        });
        let began = Instant::now();
        deleter.delete(vec![doomed(&file, true)]);
        deleter.delete(vec![doomed(&d.join("next.bin"), true)]);
        assert!(
            began.elapsed() < Duration::from_millis(500),
            "{:?}",
            began.elapsed()
        );
        assert!(
            !deleter.finish(Duration::from_millis(200)),
            "still deleting"
        );
        assert!(file.exists());
        assert_eq!(naming::unique_path(d, "slow.bin"), d.join("slow (1).bin"));
        go.send(()).unwrap();
        go.send(()).unwrap();
        assert!(deleter.finish(Duration::from_secs(10)));
        assert!(!file.exists());
        assert_eq!(naming::unique_path(d, "slow.bin"), d.join("slow.bin"));
    }

    /// No thread before there is something to delete; and none is left once the deleter is
    /// dropped, what it was handed done first.
    #[test]
    fn its_threads_start_with_a_delete_and_end_with_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.zip");
        std::fs::write(&file, b"x").unwrap();
        let (deleter, _, _) = recorded(|p| std::fs::remove_file(p));
        // Each thread holds one, the deleter another.
        let core = Arc::downgrade(&deleter.core);
        assert_eq!(core.strong_count(), 1, "none yet");
        assert!(deleter.finish(Duration::ZERO));
        deleter.delete(vec![doomed(&file, true)]);
        drop(deleter);
        let until = Instant::now() + Duration::from_secs(30);
        while core.strong_count() > 0 {
            assert!(Instant::now() < until, "a thread is left");
            // sleep-ok: a poll interval
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!file.exists());
    }

    /// A rewrite waits for the deletes before it, beside the caller, and the downloads starting
    /// in its folder wait for it.
    #[test]
    fn a_rewrite_goes_in_turn_and_holds_its_folders_starts() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let (gone, state) = (d.join("gone.bin"), d.join("kept.bin.mdm.json"));
        std::fs::write(&gone, b"x").unwrap();
        std::fs::write(&state, b"old").unwrap();
        let gate = Arc::new(Mutex::new(()));
        let held = gate.lock().unwrap();
        let (deleter, _, _) = recorded({
            let gate = gate.clone();
            move |p| {
                drop(gate.lock().unwrap());
                std::fs::remove_file(p)
            }
        });
        let began = Instant::now();
        deleter.delete(vec![doomed(&gone, true)]);
        let at = state.clone();
        deleter.rewrite(&d.join("kept.bin"), move || {
            std::fs::write(&at, b"new").unwrap();
        });
        assert!(
            began.elapsed() < Duration::from_millis(500),
            "the caller never waits"
        );
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(
            std::fs::read(&state).unwrap(),
            b"old",
            "after the delete before it"
        );
        assert!(naming::being_cleared(d), "its folder's starts wait");
        drop(held);
        assert!(deleter.finish(Duration::from_secs(10)));
        assert_eq!(std::fs::read(&state).unwrap(), b"new");
        assert!(!gone.exists() && !naming::being_cleared(d));
    }

    /// A place another download holds (for longer than its own run takes to let go) is that
    /// download's now: nothing of it is deleted.
    #[test]
    fn a_place_another_download_holds_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let place = dir.path().join("taken.bin");
        let part = naming::part_path(&place);
        std::fs::write(&part, b"another download's").unwrap();
        let other = naming::reserve(&place).unwrap();
        let (deleter, seen, _) = recorded(|p| std::fs::remove_file(p));
        deleter.delete(vec![doomed(&place, false)]);
        assert!(deleter.finish(LET_GO + Duration::from_secs(10)));
        assert!(part.exists());
        assert!(seen.lock().unwrap().is_empty());
        drop(other);
        // One whose own run lets go meanwhile: its files go.
        let held = naming::reserve(&place).unwrap();
        deleter.delete(vec![doomed(&place, false)]);
        std::thread::sleep(Duration::from_millis(200));
        drop(held);
        assert!(deleter.finish(Duration::from_secs(10)));
        assert!(!part.exists());
    }

    /// A finished file that looks like what a video left beside it ("Talk.f137.mp4", "Talk.mp4"),
    /// refused by the bin: said to stay, it does. The video's delete never takes it, in the same
    /// batch, whichever comes first, nor in a later one.
    #[test]
    fn a_file_that_stays_never_goes_as_what_a_video_left() {
        for order in ["before", "after", "a batch before"] {
            let dir = tempfile::tempdir().unwrap();
            let d = dir.path();
            let (own, video) = (d.join("Talk.f137.mp4"), d.join("Talk.mp4"));
            let left = d.join("Talk.f140.m4a");
            for f in [&own, &video, &left] {
                std::fs::write(f, b"x").unwrap();
            }
            let (tx, failures) = mpsc::channel();
            let deleter = Deleter::with_bin(
                |p| std::fs::remove_file(p),
                |p| match p.ends_with("Talk.f137.mp4") {
                    true => Err(io::Error::other("too big for the bin")),
                    false => std::fs::remove_file(p),
                },
                move |f| tx.send(f).unwrap(),
            );
            // As it is found on the disk, its letters' case its own.
            let beside = vec![d.join("Talk.f137.mp4"), left.clone()];
            let later: Later = Box::new(move |_| beside.clone());
            let one = doomed(&own, true).binned(true);
            let talk = Doomed::new("Talk.mp4".into(), video.clone(), true, Some(later));
            let talk = talk.binned(true);
            match order {
                "before" => deleter.delete(vec![one, talk]),
                "after" => deleter.delete(vec![talk, one]),
                _ => {
                    deleter.delete(vec![one]);
                    deleter.delete(vec![talk]);
                }
            }
            assert!(deleter.finish(Duration::from_secs(10)));
            assert_eq!(names(d), ["Talk.f137.mp4"], "{order}");
            let said: Vec<String> = failures.try_iter().flatten().map(|f| f.name).collect();
            assert_eq!(said, ["Talk.f137.mp4"], "{order}");
        }
    }

    // MDM ended in the middle of a delete, and its next start ([`Deleter::resume`]).

    /// A place cleared for a download that starts there afresh, MDM ended before its old files
    /// were gone: the next start finishes that before the download can start there. What that
    /// download has made since stays, and nothing is said.
    #[test]
    fn a_place_being_cleared_as_mdm_ended_is_cleared_first() {
        for begun in [false, true] {
            let (_dir, d, records) = folders();
            let place = d.join("setup.exe");
            let state = mdm_engine::state::state_path(&place);
            std::fs::write(&place, b"the old one").unwrap();
            std::fs::write(&state, b"old state").unwrap();
            let batch = vec![Doomed::clearing(
                "setup.exe".into(),
                place.clone(),
                true,
                None,
            )];
            ends_after(0, &d, &records, batch);
            assert_eq!(names(&records).len(), 1);
            if begun {
                std::fs::remove_file(&place).unwrap();
                std::fs::write(&place, b"the new one").unwrap();
            }
            // The list holds the place; of a download not begun, nothing is there yet.
            let (gate, open) = mpsc::channel::<()>();
            let (gate, open) = (gate, Mutex::new(open));
            let (tx, said) = mpsc::channel();
            let deleter = Deleter::recording_in(
                Some(records.clone()),
                move |p| {
                    let _ = open.lock().unwrap().recv_timeout(Duration::from_secs(30));
                    std::fs::remove_file(p)
                },
                |p| std::fs::remove_file(p),
                move |f| tx.send(f).unwrap(),
            );
            let listed = place.clone();
            deleter.resume(Box::new(move |p, _| p == listed), &none_listed());
            // A download starting there waits from before `resume` returned.
            let (at, waited) = (place.clone(), Arc::new(AtomicBool::new(false)));
            let through = waited.clone();
            let start = std::thread::spawn(move || {
                naming::wait_cleared(at.parent().unwrap());
                through.store(true, Ordering::SeqCst);
                at.exists()
            });
            // sleep-ok: gives a start that doesn't wait the time to go wrong
            std::thread::sleep(Duration::from_millis(100));
            assert!(!waited.load(Ordering::SeqCst), "it started too early");
            drop(gate);
            assert_eq!(start.join().unwrap(), begun);
            assert!(deleter.finish(Duration::from_secs(30)));
            assert!(!state.exists());
            if begun {
                assert_eq!(std::fs::read(&place).unwrap(), b"the new one");
            }
            assert_eq!(said.try_iter().flatten().count(), 0);
            assert_eq!(names(&records), [""; 0]);
        }
    }

    /// The download there has begun or is complete (the list holds the place): nothing goes.
    #[test]
    fn a_place_cleared_for_a_download_begun_since_is_left_alone() {
        let (_dir, d, records) = folders();
        let place = d.join("setup.exe");
        std::fs::write(&place, b"the old one").unwrap();
        let clear = Doomed::clearing("setup.exe".into(), place.clone(), true, None);
        ends_after(0, &d, &records, vec![clear]);
        let deleter = Deleter::recording_in(
            Some(records.clone()),
            |p| std::fs::remove_file(p),
            |p| std::fs::remove_file(p),
            |_| {},
        );
        let held: Listed = Box::new(move |p, _| p == place);
        deleter.resume(none_listed(), &held);
        assert!(deleter.finish(Duration::from_secs(30)));
        assert_eq!(names(&d), ["bin", "setup.exe"]);
        assert_eq!(names(&records), [""; 0]);
    }

    /// Downloads whose files go, with what they left: `ours` are all the files.
    fn several(d: &Path) -> (Vec<Doomed>, Vec<PathBuf>) {
        let part = naming::part_path(&d.join("half.iso"));
        let state = mdm_engine::state::state_path(&d.join("half.iso"));
        let ours = vec![
            d.join("a.zip"),
            state,
            part,
            d.join("film.f137.mp4"),
            d.join("film.mp4"),
            d.join("binned.pdf"),
            d.join("z.zip"),
        ];
        for f in &ours {
            std::fs::write(f, b"downloaded").unwrap();
        }
        let left = d.join("film.f137.mp4");
        let later: Later = Box::new(move |_| vec![left.clone()]);
        let batch = vec![
            doomed(&d.join("a.zip"), true),
            doomed(&d.join("half.iso"), false),
            Doomed::new("film.mp4".into(), d.join("film.mp4"), true, Some(later)),
            doomed(&d.join("binned.pdf"), true).binned(true),
            doomed(&d.join("z.zip"), true),
        ];
        (batch, ours)
    }

    /// An MDM that ends (its delete thread does) as it comes to its `cut`th file that is there.
    fn ends_after(cut: usize, d: &Path, records: &Path, batch: Vec<Doomed>) {
        let places: Vec<PathBuf> = batch.iter().map(|b| b.place.clone()).collect();
        let gone = Arc::new(AtomicUsize::new(0));
        let ended = Arc::new(AtomicBool::new(false));
        let end = ended.clone();
        let one = move |p: &Path, go: &dyn Fn() -> io::Result<()>| {
            if p.exists() && gone.fetch_add(1, Ordering::SeqCst) >= cut {
                end.store(true, Ordering::SeqCst);
                panic!("MDM ends here (the test's)");
            }
            go()
        };
        let one = Arc::new(one);
        let (bin, other) = (d.join("bin"), one.clone());
        let deleter = Deleter::recording_in(
            Some(records.to_owned()),
            move |p| one(p, &|| std::fs::remove_file(p)),
            move |p| other(p, &|| std::fs::rename(p, bin.join(p.file_name().unwrap()))),
            |_| {},
        );
        deleter.delete(batch);
        // Over once done, or once its ended thread holds no place any more.
        let until = Instant::now() + Duration::from_secs(30);
        let free = || places.iter().all(|p| naming::reserve(p).is_some());
        while !deleter.finish(Duration::ZERO) && !(ended.load(Ordering::SeqCst) && free()) {
            assert!(Instant::now() < until, "it never ended");
            // sleep-ok: a poll interval
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The next start: what it says stayed, and what it removed for good.
    fn next_start(d: &Path, records: &Path, listed: Listed) -> (Vec<String>, Vec<PathBuf>) {
        let removed: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
        let said: Arc<Mutex<Vec<String>>> = Arc::default();
        let (r, t, bin) = (removed.clone(), said.clone(), d.join("bin"));
        let deleter = Deleter::recording_in(
            Some(records.to_owned()),
            move |p| {
                r.lock().unwrap().push(p.to_owned());
                std::fs::remove_file(p)
            },
            move |p| match p.file_name().unwrap().to_str() {
                Some("refused.pdf") => Err(io::Error::other("the bin can't take it")),
                name => std::fs::rename(p, bin.join(name.unwrap())),
            },
            move |f| t.lock().unwrap().extend(f.into_iter().map(|f| f.name)),
        );
        deleter.resume(listed, &none_listed());
        assert!(deleter.finish(Duration::from_secs(30)));
        let said = said.lock().unwrap().clone();
        let removed = removed.lock().unwrap().clone();
        (said, removed)
    }

    fn none_listed() -> Listed {
        Box::new(|_, _| false)
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut all: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        all.sort();
        all
    }

    fn folders() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (d, records) = (dir.path().join("Downloads"), dir.path().join("deleting"));
        std::fs::create_dir_all(d.join("bin")).unwrap();
        (dir, d, records)
    }

    /// Wherever MDM ends, before the first file, between any two or after the last, its next
    /// start leaves the folder and the bin as if it had never ended, says nothing, and keeps no
    /// record.
    #[test]
    fn wherever_mdm_ends_the_next_start_deletes_the_rest() {
        for cut in 0..=7 {
            let (_dir, d, records) = folders();
            std::fs::write(d.join("film.txt"), b"the person's").unwrap();
            let (batch, _) = several(&d);
            ends_after(cut, &d, &records, batch);
            let (said, _) = next_start(&d, &records, none_listed());
            assert_eq!(names(&d), ["bin", "film.txt"], "ended after {cut}");
            assert_eq!(names(&d.join("bin")), ["binned.pdf"], "ended after {cut}");
            assert_eq!(said, [""; 0], "ended after {cut}");
            assert_eq!(names(&records), [""; 0], "ended after {cut}");
        }
    }

    /// What is not the deleted file any more stays at the next start, and is said: another file
    /// of that name (of its size and time, even), one changed since, a folder. The others go.
    #[test]
    fn another_file_at_a_deleted_ones_name_stays() {
        let (_dir, d, records) = folders();
        let (batch, ours) = several(&d);
        ends_after(0, &d, &records, batch);
        let (new, twin, edited) = (&ours[0], &ours[4], &ours[6]);
        std::fs::remove_file(new).unwrap();
        std::fs::write(new, b"another file").unwrap();
        let time = std::fs::metadata(twin).unwrap().modified().unwrap();
        std::fs::remove_file(twin).unwrap();
        std::fs::write(twin, b"DOWNLOADED").unwrap();
        let f = std::fs::File::options().write(true).open(twin).unwrap();
        f.set_modified(time).unwrap();
        drop(f);
        std::fs::write(edited, b"downloaded, and more").unwrap();
        std::fs::remove_file(&ours[5]).unwrap();
        std::fs::create_dir(&ours[5]).unwrap();
        let (said, _) = next_start(&d, &records, none_listed());
        assert_eq!(
            names(&d),
            ["a.zip", "bin", "binned.pdf", "film.mp4", "z.zip"]
        );
        assert_eq!(said, ["a.zip", "film.mp4", "binned.pdf", "z.zip"]);
        assert_eq!(names(&records), [""; 0]);
    }

    /// A file the list holds stays, with all of its download's; so does one found by its name
    /// that may be a listed download's.
    #[test]
    fn what_the_list_holds_stays() {
        let (_dir, d, records) = folders();
        let (batch, ours) = several(&d);
        ends_after(0, &d, &records, batch);
        let (place, beside) = (d.join("half.iso"), ours[3].clone());
        let (said, _) = next_start(
            &d,
            &records,
            Box::new(move |p, by_name| p == place || by_name && p == beside),
        );
        assert_eq!(
            names(&d),
            [
                "bin",
                "film.f137.mp4",
                "half.iso.mdm.json",
                "half.iso.mdm.part"
            ]
        );
        assert_eq!(said, [""; 0], "it is in the list: nothing to say");
    }

    /// A video's kept part whose recorded path has other letters' case than its download's (the
    /// look lets it go) is finished with the rest at the next start. One that isn't in the
    /// folder at all stays out of the record, which holds the others all the same.
    #[test]
    fn a_part_with_another_letter_case_costs_the_batch_nothing() {
        let (dir, d, records) = folders();
        let (mut batch, ours) = several(&d);
        let film = d.join("film.mp4");
        let cased = |p: &Path| PathBuf::from(p.to_string_lossy().replace("Downloads", "downloads"));
        let part = cased(&d.join("Film.faud-English.mp4"));
        // Where letter case matters, another folder, which the look takes too.
        std::fs::create_dir_all(part.parent().unwrap()).unwrap();
        std::fs::write(&part, b"kept part").unwrap();
        let elsewhere = dir.path().join("film.f1.mp4");
        std::fs::write(&elsewhere, b"another folder's").unwrap();
        let found = vec![part.clone(), elsewhere.clone(), ours[3].clone()];
        batch[2] = {
            // Its place is let go first: the new one holds it.
            batch[2].hold = None;
            let later: Later = Box::new(move |_| found.clone());
            Doomed::new("film.mp4".into(), film, true, Some(later))
        };
        ends_after(0, &d, &records, batch);
        let (said, _) = next_start(&d, &records, none_listed());
        assert_eq!(names(&d), ["bin"]);
        assert!(!part.exists());
        assert!(elsewhere.exists());
        assert_eq!(said, [""; 0]);
        assert_eq!(names(&records), [""; 0]);
    }

    /// A file taken back out of the bin after MDM ended is the very file it was; it was dealt
    /// with, so it stays.
    #[test]
    fn a_file_taken_back_out_of_the_bin_stays() {
        let (_dir, d, records) = folders();
        let (batch, ours) = several(&d);
        ends_after(6, &d, &records, batch);
        std::fs::rename(d.join("bin/binned.pdf"), &ours[5]).unwrap();
        next_start(&d, &records, none_listed());
        assert_eq!(names(&d), ["bin", "binned.pdf"]);
    }

    /// The bin's choice is kept over the end: one it refuses then stays and is said, never
    /// deleted for good.
    #[test]
    fn one_the_bin_refuses_at_the_next_start_stays() {
        let (_dir, d, records) = folders();
        let refused = d.join("refused.pdf");
        std::fs::write(&refused, b"x").unwrap();
        ends_after(0, &d, &records, vec![doomed(&refused, true).binned(true)]);
        let (said, removed) = next_start(&d, &records, none_listed());
        assert!(refused.exists());
        assert_eq!(said, ["refused.pdf"]);
        assert!(removed.is_empty());
    }

    /// A record that is damaged, a newer MDM's, old, dated ahead, or that names a file no such
    /// download has: nothing is deleted. Only the newer MDM's is kept.
    #[test]
    fn a_record_that_cant_be_trusted_deletes_nothing() {
        let day = 24 * 3600;
        let change = |what: &'static str, r: &mut serde_json::Value, d: &Path| match what {
            "newer" => r["version"] = 2.into(),
            "old" => r["made"] = (r["made"].as_u64().unwrap() - 31 * day).into(),
            "ahead" => r["made"] = (r["made"].as_u64().unwrap() + 2 * day).into(),
            "elsewhere" => {
                let other = d.join("bin").join("film.f137.mp4");
                std::fs::write(&other, b"x").unwrap();
                let e = r["entries"].as_array_mut().unwrap();
                e[2]["files"][0]["path"] = serde_json::to_value(other).unwrap();
            }
            _ => unreachable!("{what}"),
        };
        for what in ["cut short", "newer", "old", "ahead", "elsewhere"] {
            let (_dir, d, records) = folders();
            let (batch, ours) = several(&d);
            ends_after(0, &d, &records, batch);
            let file = records.join(&names(&records)[0]);
            let json = std::fs::read(&file).unwrap();
            let json = if what == "cut short" {
                json[..json.len() - 20].to_vec()
            } else {
                let mut r = serde_json::from_slice(&json).unwrap();
                change(what, &mut r, &d);
                serde_json::to_vec(&r).unwrap()
            };
            std::fs::write(&file, json).unwrap();
            let (said, removed) = next_start(&d, &records, none_listed());
            assert!(ours.iter().all(|f| f.exists()), "{what}: {:?}", names(&d));
            assert!(removed.is_empty(), "{what}");
            // An old one is known well enough to say what stays.
            let known = matches!(what, "old" | "ahead");
            assert_eq!(said.len(), if known { 5 } else { 0 }, "{what}: {said:?}");
            assert_eq!(
                names(&records).len(),
                usize::from(what == "newer"),
                "{what}"
            );
        }
    }

    /// Files on a drive that is away wait for a start that finds it.
    #[test]
    fn files_on_a_drive_that_is_away_wait_for_it() {
        let (_dir, d, records) = folders();
        let (batch, _) = several(&d);
        ends_after(0, &d, &records, batch);
        let away = d.with_file_name("away");
        std::fs::rename(&d, &away).unwrap();
        for _ in 0..=3 {
            let (said, _) = next_start(&d, &records, none_listed());
            assert_eq!(said, [""; 0]);
        }
        std::fs::rename(&away, &d).unwrap();
        next_start(&d, &records, none_listed());
        assert_eq!(names(&d), ["bin"]);
        assert_eq!(names(&records), [""; 0]);
    }

    /// A delete that takes MDM down with it at every start is given up after three.
    #[test]
    fn a_delete_that_ends_every_start_is_given_up() {
        let (_dir, d, records) = folders();
        let (batch, ours) = several(&d);
        ends_after(0, &d, &records, batch);
        for _ in 0..3 {
            let deleter = Deleter::recording_in(
                Some(records.clone()),
                |_| panic!("MDM ends here (the test's)"),
                |_| Ok(()),
                |_| {},
            );
            let tries = || {
                let marks = names(&records).into_iter().find(|n| n.ends_with(".done"));
                marks.map_or(0, |m| {
                    let text = std::fs::read_to_string(records.join(m)).unwrap();
                    text.lines().count()
                })
            };
            let before = tries();
            deleter.resume(none_listed(), &none_listed());
            let until = Instant::now() + Duration::from_secs(30);
            while tries() == before || naming::reserve(&ours[6]).is_none() {
                assert!(Instant::now() < until, "it never ended");
                // sleep-ok: a poll interval
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        let (said, removed) = next_start(&d, &records, none_listed());
        assert!(removed.is_empty());
        assert_eq!(said.len(), 5, "{said:?}");
        assert_eq!(names(&records), [""; 0]);
    }

    /// A batch deleted while the disk still holds the one before is written down all the same,
    /// and only then may the list be saved without its rows.
    #[test]
    fn every_batch_is_written_down_before_its_turn() {
        let (_dir, d, records) = folders();
        let (a, b) = (d.join("a.zip"), d.join("b.zip"));
        for f in [&a, &b] {
            std::fs::write(f, b"x").unwrap();
        }
        let gate: Arc<Mutex<()>> = Arc::default();
        let held = gate.lock().unwrap();
        let hold = gate.clone();
        let deleter = Deleter::recording_in(
            Some(records.clone()),
            move |p| {
                drop(hold.lock().unwrap());
                std::fs::remove_file(p)
            },
            |_| Ok(()),
            |_| {},
        );
        deleter.delete(vec![doomed(&a, true)]);
        deleter.delete(vec![doomed(&b, true)]);
        let until = Instant::now() + Duration::from_secs(9);
        while deleter.recording() {
            assert!(Instant::now() < until, "never written down");
            // sleep-ok: a poll interval
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(undeleted::left(&records, false).len(), 2);
        assert!(a.exists() && b.exists());
        drop(held);
        assert!(deleter.finish(Duration::from_secs(30)));
        assert_eq!(names(&d), ["bin"]);
        assert_eq!(names(&records), [""; 0]);
    }

    /// MDM's end while the drive doesn't answer the look at the files: they are written down
    /// without it, and the next start, which can't tell them from others, says so.
    #[test]
    fn a_batch_not_looked_at_is_written_down_at_the_end() {
        let (_dir, d, records) = folders();
        let film = d.join("film.mp4");
        std::fs::write(&film, b"x").unwrap();
        let gate: Arc<Mutex<()>> = Arc::default();
        let held = gate.lock().unwrap();
        let hold = gate.clone();
        let later: Later = Box::new(move |_| {
            drop(hold.lock().unwrap());
            Vec::new()
        });
        let deleter = Deleter::recording_in(Some(records.clone()), |_| Ok(()), |_| Ok(()), |_| {});
        deleter.delete(vec![Doomed::new(
            "film.mp4".into(),
            film.clone(),
            true,
            Some(later),
        )]);
        assert!(deleter.recording(), "the list waits");
        assert!(!deleter.finish(Duration::ZERO));
        deleter.write_down(Duration::from_secs(30));
        let left = undeleted::left(&records, false);
        assert_eq!(left.len(), 1);
        let files = &left[0].entries[0].1.files;
        let file = files.iter().find(|f| f.path == film).unwrap();
        assert_eq!(file.now(), Now::Other, "never deleted by a later start");
        drop(held);
        assert!(deleter.finish(Duration::from_secs(30)));
    }
}
