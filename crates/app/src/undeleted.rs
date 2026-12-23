//! What is still to be deleted of downloads whose files go ([`crate::deleter`]), written beside
//! the list before the first of them goes: their rows leave the list at once, so an MDM closed,
//! ended by Windows or crashed in the middle of thousands of them left the rest on the disk, and
//! nothing knew. The next start finishes them.
//!
//! One record per batch, `deleting/<batch>.json`, written once; `deleting/<batch>.done` gets a
//! line as each download's files have gone. Both go when the batch is done.
//!
//! A record names files to delete, maybe days later, so each must still be the very file it was
//! ([`Seen`]): anything else at that name is somebody's, and stays. A record that doesn't read,
//! a newer MDM's, or an old one ([`MAX_AGE`]) deletes nothing.

use std::collections::HashSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mdm_engine::{docs, naming, state};
use serde::{Deserialize, Serialize};

#[cfg(unix)]
use crate::unix::torrent_file_identity_at as identity_at;
#[cfg(windows)]
use crate::win32::torrent_file_identity_at as identity_at;

/// The record's format.
const VERSION: u32 = 1;

/// How long a record is good for: a drive taken away meanwhile may come back, but what was
/// decided months ago isn't carried out any more.
const MAX_AGE: Duration = Duration::from_secs(30 * 24 * 3600);

/// How many starts in a row may end before one file more is gone (a delete that takes MDM down
/// with it), after which the rest is left alone.
pub const MAX_TRIES: usize = 3;

/// A file as it was when its deletion was handed over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    /// Its volume, its own number there and its birth: another file that takes its name has
    /// others.
    pub id: [u64; 5],
    len: u64,
    /// Last written, since 1970: seconds, nanoseconds.
    modified: (u64, u32),
}

/// The file at `path` now; `None` when it is one that can't be told from another (a folder, a
/// FAT or exFAT drive, a folder reached through a document provider).
pub fn look(path: &Path) -> io::Result<Option<Seen>> {
    if docs::covered(path) {
        return if docs::exists(path) {
            Ok(None)
        } else {
            Err(io::ErrorKind::NotFound.into())
        };
    }
    let meta = std::fs::symlink_metadata(path)?;
    if meta.is_dir() {
        return Ok(None);
    }
    let modified = (meta.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    Ok(match (identity_at(path), modified) {
        (Ok(id), Some(m)) => Some(Seen {
            id,
            len: meta.len(),
            modified: (m.as_secs(), m.subsec_nanos()),
        }),
        _ => None,
    })
}

/// A file to delete.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Doom {
    pub path: PathBuf,
    /// None: never looked at, or one that can't be told from another. Then a later start
    /// doesn't delete it.
    pub seen: Option<Seen>,
    /// Found beside the download by its name (a video's streams), not its own by its path.
    pub beside: bool,
    /// Something was there when it was looked at.
    #[serde(skip)]
    pub there: bool,
}

/// What is at a recorded file's path at a later start.
#[derive(Debug, PartialEq, Eq)]
pub enum Now {
    /// The very file, untouched.
    Same,
    Gone,
    /// Its folder isn't there, or doesn't answer: a drive taken away.
    Away,
    /// Another file, one changed since, or one that can't be told.
    Other,
}

impl Doom {
    pub fn new(path: PathBuf, beside: bool) -> Doom {
        Doom {
            path,
            seen: None,
            beside,
            there: false,
        }
    }

    /// The file as it is now, noted.
    pub fn note(&mut self) {
        let seen = look(&self.path);
        self.there = !matches!(&seen, Err(e) if e.kind() == io::ErrorKind::NotFound);
        self.seen = seen.ok().flatten();
    }

    pub fn now(&self) -> Now {
        match look(&self.path) {
            Ok(now) if now.is_some() && now == self.seen => Now::Same,
            Ok(_) => Now::Other,
            Err(e) if e.kind() != io::ErrorKind::NotFound => Now::Away,
            Err(_) if self.path.parent().is_some_and(docs::is_dir) => Now::Gone,
            Err(_) => Now::Away,
        }
    }

    /// Another file has taken its name since it was looked at.
    pub fn replaced(&self) -> bool {
        match (&self.seen, look(&self.path)) {
            (Some(was), Ok(Some(now))) => was.id != now.id,
            _ => false,
        }
    }
}

/// One download's files.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub place: PathBuf,
    /// Its finished file, at `place`, goes too.
    pub finished: bool,
    /// ... to the system's bin, as the delete question said.
    pub to_bin: bool,
    /// They go so that a download on the list starts at `place` afresh (a duplicate
    /// overwritten, a restart under the same name).
    #[serde(default)]
    pub clearing: bool,
    pub files: Vec<Doom>,
}

impl Entry {
    /// A download's own files, not looked at yet.
    pub fn new(name: String, place: PathBuf, finished: bool, to_bin: bool) -> Entry {
        let mut files = vec![state::state_path(&place), naming::part_path(&place)];
        if finished {
            files.push(place.clone());
        }
        Entry {
            name,
            place,
            finished,
            to_bin,
            clearing: false,
            files: files.into_iter().map(|f| Doom::new(f, false)).collect(),
        }
    }

    /// Whether `f` is a file such a download can have: its own, or one in its folder under its
    /// name, letter case aside as when it was looked for. A record that names another isn't one
    /// MDM wrote.
    fn can_have(&self, f: &Doom) -> bool {
        let low = |s: &std::ffi::OsStr| s.to_string_lossy().to_lowercase();
        if !f.beside {
            let own = Entry::new(String::new(), self.place.clone(), self.finished, false).files;
            return own.iter().any(|o| o.path == f.path);
        }
        let (Some(dir), Some(stem)) = (self.place.parent(), self.place.file_stem()) else {
            return false;
        };
        let (there, name) = (f.path.parent(), f.path.file_name());
        there.is_some_and(|d| low(d.as_os_str()) == low(dir.as_os_str()))
            && low(f.path.as_os_str()) != low(self.place.as_os_str())
            && name
                .and_then(|n| low(n).strip_prefix(&low(stem)).map(str::to_owned))
                .is_some_and(|rest| rest.starts_with('.') || rest.starts_with(" - "))
    }

    fn sound(&self) -> bool {
        self.place.is_absolute() && self.files.iter().all(|f| self.can_have(f))
    }

    /// Without what a later start would refuse, or what can't be written: one odd file never
    /// costs the batch its record.
    pub fn checked(mut self) -> Option<Entry> {
        let files = std::mem::take(&mut self.files);
        self.files = (files.into_iter())
            .filter(|f| f.path.to_str().is_some() && self.can_have(f))
            .collect();
        (self.place.is_absolute() && !self.files.is_empty()).then_some(self)
    }
}

#[derive(Serialize, Deserialize)]
struct Record {
    version: u32,
    /// When it was written (since 1970, seconds).
    made: u64,
    entries: Vec<Entry>,
}

/// Only its format, whatever else a newer one holds.
#[derive(Deserialize)]
struct Format {
    version: u32,
}

/// Whether a record is a newer MDM's than one that writes `version`.
pub fn newer(bytes: &[u8], version: u32) -> bool {
    serde_json::from_slice(bytes).is_ok_and(|f: Format| f.version > version)
}

/// Whether a record `made` then (since 1970, seconds) is still good ([`MAX_AGE`]). From the
/// future (a clock set back since): its age isn't known, so it is old too.
pub fn fresh(made: u64) -> bool {
    let made = UNIX_EPOCH.checked_add(Duration::from_secs(made));
    let day = Duration::from_secs(24 * 3600);
    made.is_some_and(|made| match made.elapsed() {
        Ok(age) => age <= MAX_AGE,
        Err(ahead) => ahead.duration() <= day,
    })
}

/// Where the records are.
pub fn folder() -> Option<PathBuf> {
    // A unit test's deletes are its own: never written into this computer's data folder.
    if cfg!(test) {
        return None;
    }
    mdm_ipc::data_dir().map(|d| d.join("deleting"))
}

/// A batch's record on the disk.
pub struct Journal {
    json: PathBuf,
    done: PathBuf,
    marks: Option<std::fs::File>,
}

impl Journal {
    fn at(json: PathBuf) -> Journal {
        Journal {
            done: json.with_extension("done"),
            json,
            marks: None,
        }
    }

    /// `entries` written down as `<batch>.json` in `dir`.
    pub fn write(dir: &Path, batch: &str, entries: Vec<Entry>) -> io::Result<Journal> {
        let made = (SystemTime::now().duration_since(UNIX_EPOCH)).unwrap_or_default();
        let record = Record {
            version: VERSION,
            made: made.as_secs(),
            entries,
        };
        let json = serde_json::to_vec(&record).map_err(io::Error::other)?;
        mdm_ipc::private_dir(dir)?;
        let journal = Journal::at(dir.join(format!("{batch}.json")));
        mdm_ipc::private_write(&journal.json, &json)?;
        Ok(journal)
    }

    fn line(&mut self, line: &str) {
        if self.marks.is_none() {
            self.marks = std::fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(&self.done)
                .ok();
        }
        // One write each: cut short by the process's end, it has no line end and isn't read.
        if let Some(f) = &mut self.marks {
            let _ = f.write_all(format!("{line}\n").as_bytes());
        }
    }

    /// Entry `n`'s files are dealt with: no later start looks at them again (one taken back out
    /// of the bin is the person's).
    pub fn mark(&mut self, n: usize) {
        self.line(&n.to_string());
    }

    /// A later start is about to delete from it.
    pub fn trying(&mut self) {
        self.line("try");
    }

    /// The batch is done.
    pub fn remove(mut self) {
        self.marks = None;
        // The marks last: alone they do nothing, the record alone would ask for all again.
        if remove_own(&self.json) {
            remove_own(&self.done);
        }
    }
}

/// One of the records' own files gone.
pub fn remove_own(path: &Path) -> bool {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            tracing::warn!("delete: a record of what was deleted can't be removed ({e})");
            false
        }
        _ => true,
    }
}

/// What the names of the records of places cleared for a download on the list end with: they are
/// read before any download can start ([`left`]).
pub const CLEARING: &str = "-clear";

/// A batch an earlier run left.
pub struct Left {
    pub journal: Journal,
    /// What isn't dealt with yet, by its number in the record.
    pub entries: Vec<(usize, Entry)>,
    /// Too old, or tried too often: nothing of it is deleted any more.
    pub given_up: bool,
}

/// Whether an earlier run left any.
pub fn any(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|mut d| d.next().is_some())
}

/// The batches earlier runs left in `dir`, the oldest first: those that cleared a place for a
/// download on the list ([`CLEARING`]), or the others.
pub fn left(dir: &Path, clearing: bool) -> Vec<Left> {
    let mut files: Vec<PathBuf> = (std::fs::read_dir(dir).into_iter().flatten())
        .filter_map(|e| Some(e.ok()?.path()))
        .collect();
    files.sort();
    let is = |p: &Path, ext: &str| p.extension().is_some_and(|e| e == ext);
    for f in files.iter().filter(|f| is(f, "done")) {
        if !f.with_extension("json").exists() {
            remove_own(f);
        }
    }
    let clears = |p: &Path| {
        p.file_stem()
            .is_some_and(|n| n.to_string_lossy().ends_with(CLEARING))
    };
    (files.into_iter())
        .filter(|f| is(f, "json") && clears(f) == clearing)
        .filter_map(read)
        .collect()
}

fn read(json: PathBuf) -> Option<Left> {
    let journal = Journal::at(json);
    let bytes = match std::fs::read(&journal.json) {
        Ok(b) => b,
        Err(e) => {
            tracing::warn!("delete: a record of files still to delete can't be read ({e})");
            return None;
        }
    };
    if newer(&bytes, VERSION) {
        tracing::info!("delete: a newer MDM's record of files still to delete is left to it");
        return None;
    }
    let record = match serde_json::from_slice::<Record>(&bytes) {
        Ok(r) if r.version == VERSION && r.entries.iter().all(Entry::sound) => r,
        _ => {
            tracing::warn!("delete: a damaged record of files still to delete: nothing deleted");
            journal.remove();
            return None;
        }
    };
    let marks = std::fs::read_to_string(&journal.done).unwrap_or_default();
    let whole = marks.rfind('\n').map_or("", |end| &marks[..end]);
    let done: HashSet<usize> = whole.lines().filter_map(|l| l.parse().ok()).collect();
    let tries = whole.lines().rev().take_while(|l| *l == "try").count();
    Some(Left {
        journal,
        entries: (record.entries.into_iter().enumerate())
            .filter(|(n, _)| !done.contains(n))
            .collect(),
        given_up: !fresh(record.made) || tries >= MAX_TRIES,
    })
}
