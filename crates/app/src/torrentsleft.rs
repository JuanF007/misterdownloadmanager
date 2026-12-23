//! The files of deleted torrents still to go, written beside the list before the first of them
//! goes, as [`crate::undeleted`] does for downloads: a torrent's row leaves the list at once, so
//! an MDM closed or crashed in the middle of its delete left the rest on the disk, and nothing
//! knew. The next start finishes it ([`crate::torrents::Host::resume_deletes`]).
//!
//! One record per torrent, `deleting-torrents/<info hash>.json`. The torrent's own record of what
//! it made (`torrent_ownership.rs`) and its .torrent stay until its files are gone, and say what
//! may go, as in any delete. This one says that they are to go, and what each file was as it was
//! asked: one that isn't that very file any more, untouched, stays. A torrent on the list again,
//! or one deleted since with its files kept, drops its record.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use mdm_engine::docs;
use serde::{Deserialize, Serialize};

use crate::torrents::TorrentSpec;
use crate::undeleted::{self, Doom, Now};

const VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    version: u32,
    /// When it was written (since 1970, seconds).
    made: u64,
    pub spec: TorrentSpec,
    pub dest: PathBuf,
    pub name: String,
    /// Its files are still to go; false: only MDM's own records of it.
    pub files: bool,
    /// Its files as they were. One that isn't here stays.
    seen: Vec<Doom>,
    /// How many starts in a row went on with it before one file more was gone, and how many
    /// were there then.
    tries: usize,
    there: usize,
}

/// What a later start does with a record.
#[derive(Debug, PartialEq, Eq)]
pub enum Turn {
    /// Goes on; these files aren't what they were, and stay.
    On(Vec<PathBuf>),
    /// Too old, or tried too often: its files stay; whether any is there.
    GivenUp(bool),
    /// Its drive isn't there: a later start's.
    Away,
}

/// Where the records are.
pub fn folder() -> Option<PathBuf> {
    // A unit test's deletes are its own: never written into this computer's data folder.
    if cfg!(test) {
        return None;
    }
    mdm_ipc::data_dir().map(|d| d.join("deleting-torrents"))
}

fn at(dir: &Path, hash: &str) -> PathBuf {
    dir.join(format!("{}.json", hash.to_ascii_lowercase()))
}

/// Torrent `hash`'s record is over.
pub fn remove(dir: &Path, hash: &str) {
    undeleted::remove_own(&at(dir, hash));
}

impl Record {
    pub fn new(spec: TorrentSpec, dest: PathBuf, name: String) -> Record {
        let made = (SystemTime::now().duration_since(UNIX_EPOCH)).unwrap_or_default();
        Record {
            version: VERSION,
            made: made.as_secs(),
            spec,
            dest,
            name,
            files: true,
            seen: Vec::new(),
            tries: 0,
            there: 0,
        }
    }

    /// Its files (`paths`) as they are now, noted.
    pub fn note(&mut self, paths: Vec<PathBuf>) {
        self.seen = (paths.into_iter())
            .filter(|p| p.to_str().is_some())
            .map(|p| {
                let mut file = Doom::new(p, false);
                file.note();
                file
            })
            .filter(|f| f.there)
            .collect();
    }

    pub fn write(&self, dir: &Path) -> io::Result<()> {
        let json = serde_json::to_vec(self).map_err(io::Error::other)?;
        mdm_ipc::private_dir(dir)?;
        mdm_ipc::private_write(&at(dir, &self.spec.hash), &json)
    }

    /// Whether MDM can have written it, as `path`.
    fn sound(&self, path: &Path) -> bool {
        let hash = &self.spec.hash;
        self.version == VERSION
            && hash.len() == 40
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
            && path.file_name() == at(Path::new(""), hash).file_name()
            && self.spec.folder.is_absolute()
            && self.dest.is_absolute()
    }

    /// A later start's turn at it: `paths`, the torrent's files. Written down in `dir`, so that
    /// one that takes MDM down with it isn't tried for ever.
    pub fn turn(&mut self, dir: &Path, paths: &[PathBuf]) -> Turn {
        let folder = &self.spec.folder;
        if self.files && !docs::is_dir(folder) && !folder.parent().is_some_and(docs::is_dir) {
            // Months later it isn't carried out any more: its record goes.
            return if undeleted::fresh(self.made) {
                Turn::Away
            } else {
                Turn::GivenUp(true)
            };
        }
        if !self.files {
            return Turn::On(Vec::new());
        }
        let seen: HashMap<&Path, &Doom> = self.seen.iter().map(|f| (&*f.path, f)).collect();
        let (mut changed, mut there) = (Vec::new(), 0);
        for p in paths {
            let now = match seen.get(&**p) {
                Some(f) => f.now(),
                // Not there as it was asked, or never looked at.
                None => match Doom::new(p.clone(), false).now() {
                    Now::Same => Now::Other,
                    now => now,
                },
            };
            match now {
                Now::Same => there += 1,
                Now::Other => {
                    there += 1;
                    changed.push(p.clone());
                }
                Now::Gone | Now::Away => {}
            }
        }
        if self.tries == 0 || there < self.there {
            self.tries = 0;
        }
        if !undeleted::fresh(self.made) || self.tries >= undeleted::MAX_TRIES {
            return Turn::GivenUp(there > 0);
        }
        self.tries += 1;
        self.there = there;
        if let Err(e) = self.write(dir) {
            tracing::warn!("delete: a torrent's record can't be written ({e})");
        }
        Turn::On(changed)
    }
}

/// The torrents earlier runs left in `dir`. One that doesn't read deletes nothing and goes; a
/// newer MDM's is left to it.
pub fn left(dir: &Path) -> Vec<Record> {
    let mut paths: Vec<PathBuf> = (std::fs::read_dir(dir).into_iter().flatten())
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    paths.sort();
    (paths.into_iter())
        .filter_map(|p| {
            let bytes = std::fs::read(&p)
                .inspect_err(|e| tracing::warn!("delete: a torrent's record can't be read ({e})"))
                .ok()?;
            if undeleted::newer(&bytes, VERSION) {
                tracing::info!("delete: a newer MDM's record of a deleted torrent is left to it");
                return None;
            }
            match serde_json::from_slice::<Record>(&bytes) {
                Ok(r) if r.sound(&p) => Some(r),
                _ => {
                    tracing::warn!("delete: a deleted torrent's record is damaged: nothing goes");
                    undeleted::remove_own(&p);
                    None
                }
            }
        })
        .collect()
}
