//! Torrents in the app (M15, D-014). One librqbit session for the whole app, started the first
//! time a torrent needs it (no listening port or DHT for people who never use torrents). Each
//! torrent download is a [`Run`]: it starts the session if needed, adds or resumes its torrent,
//! and reads its progress for the list and the progress window, as the engine's downloads do.
//!
//! The download list is the truth: on start, torrents the session restored but the list no
//! longer has are forgotten (their files stay), and the rest wait paused until started.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock, mpsc};

use mdm_engine::Snapshot;
use mdm_engine::download::State;
use mdm_torrent::{Config, Phase, Torrents};
use serde::{Deserialize, Serialize};

use crate::torrentsleft::{Record, Turn};

/// What a torrent download keeps in the list (downloads.json). `Eq` is not derived: its live
/// `up_speed` is an `f64`, and nothing compares a whole spec for equality.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TorrentSpec {
    /// The info hash, 40 hex digits; the .torrent itself is in [`torrent_file`].
    pub hash: String,
    /// The chosen files (indexes into the torrent's list); None: all of them.
    pub files: Option<Vec<usize>>,
    /// Where its files go (a multi-file torrent's own folder included).
    pub folder: PathBuf,
    /// Whether Add torrent adds its own outer folder. Old downloads retain that policy.
    /// `folder` is already resolved and is used directly when resuming, either way.
    #[serde(default = "subfolder_by_default")]
    pub create_subfolder: bool,
    /// Authority to delete objects created by this download. Missing on older rows.
    #[serde(default)]
    pub ownership: Option<crate::torrent_ownership::Ownership>,
    /// Bytes sent to peers, in all its runs (librqbit counts only the current one: from 0
    /// again at each resume and each start of the app). Kept by [`Accountant`].
    #[serde(default)]
    pub uploaded: u64,
    /// Seconds it has spent sharing once finished, in all its runs.
    #[serde(default)]
    pub seeded_secs: u64,
    /// Peers connected to it now (#357), for the list's "Peers" column; every connected peer,
    /// seeders and leechers alike. Live only: never saved, and zero whenever there is no torrent
    /// session or the session has no numbers for it.
    #[serde(skip)]
    pub peers: usize,
    /// What it sends to peers right now, bytes/s (#357), for the list's "Upload speed" column.
    /// Live only, like [`peers`](Self::peers): never saved, zero without a session or stats.
    #[serde(skip)]
    pub up_speed: f64,
    /// Its own upload limit, bytes/s (None: only Torrent settings' limit for all torrents).
    #[serde(default)]
    pub upload_limit: Option<u64>,
    /// Downloaded in order (#39): its files' start first, to watch a video while it
    /// downloads. Off: the rarest pieces first, as BitTorrent clients usually do (better for
    /// the swarm, and no slower). Torrents kept from before have it off.
    #[serde(default)]
    pub in_order: bool,
    /// In order: each file's first and last pieces first (a video's index is often at its
    /// end, and a player reads it before anything plays).
    #[serde(default = "first_and_last_first")]
    pub ends_first: bool,
    /// The public tracker list it got last (#1776): that list's stamp
    /// (`mdm_torrent::public_trackers::Cache::stamp`; 0: none yet). Another list (a newer fetch
    /// that changed, another address) is added again, which adds only its new trackers; the same
    /// list never twice. A private torrent records it too: it was looked at, and gets nothing.
    #[serde(default)]
    pub public_list: u64,
    /// Its own share limits and what happens when one is reached (#2738); None: Torrent
    /// settings' limits for all torrents, and sharing stops.
    #[serde(default)]
    pub share: Option<OwnShare>,
    /// Seconds it has been shared, once finished, without sending anything since it last did
    /// (in all its runs): for [`OwnShare::idle_minutes`].
    #[serde(default)]
    pub idle_secs: u64,
    /// The other peers with the whole torrent as last counted while it ran (#2746): for
    /// Torrent settings' "other seeds" limit, kept so a stopped torrent stays stopped.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub other_seeds: u32,
    /// Its chosen files' priorities (#2738): each file's level by its index in the torrent
    /// (`mdm_torrent::FilePriority::level`: 0 Normal, 1 High, 2 Maximum), trailing Normal ones
    /// left out; empty: all Normal. A file not chosen ([`files`](Self::files)) is Skip,
    /// whatever this says.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub priorities: Vec<u8>,
}

/// A torrent's own share limits (#2738), in place of Torrent settings' for all torrents: each
/// one that is set stops it, the first reached.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnShare {
    /// Stop at this share ratio, in hundredths (150: 1.50).
    #[serde(default)]
    pub ratio: Option<u32>,
    /// Stop after sharing this many minutes once finished.
    #[serde(default)]
    pub minutes: Option<u32>,
    /// Stop after this many minutes of sharing without sending anything.
    #[serde(default)]
    pub idle_minutes: Option<u32>,
    /// What happens then.
    #[serde(default)]
    pub then: ShareEnd,
}

impl OwnShare {
    /// As [`SharingLimits`]: the ones set, each at least its smallest value.
    pub fn limits(&self) -> SharingLimits {
        SharingLimits {
            ratio: self.ratio.map(|r| f64::from(r.max(1)) / 100.0),
            secs: self.minutes.map(|m| u64::from(m.max(1)) * 60),
            idle_secs: self.idle_minutes.map(|m| u64::from(m.max(1)) * 60),
            seeds: None,
        }
    }
}

/// What happens to a finished torrent when it reaches a share limit (#2738).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShareEnd {
    /// It stops being shared and stays in the list (as Torrent settings' limits do).
    #[default]
    Stop,
    /// It goes from the list; its files stay.
    Remove,
    /// It goes from the list with the files MDM made for it (asked once, when chosen).
    RemoveWithFiles,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// What happens to `spec` when it reaches a share limit: its own choice, else it stops sharing.
pub fn share_end(spec: &TorrentSpec) -> ShareEnd {
    spec.share.map_or(ShareEnd::Stop, |s| s.then)
}

fn subfolder_by_default() -> bool {
    true
}

fn first_and_last_first() -> bool {
    true
}

impl TorrentSpec {
    /// A multi-file download whose row points to a shared destination, not an owned folder.
    pub fn shares_folder(&self, dest: &Path) -> bool {
        !self.create_subfolder && self.folder == dest
    }

    /// The order its pieces are downloaded in (#39).
    pub fn order(&self) -> mdm_torrent::PieceOrder {
        if self.in_order {
            mdm_torrent::PieceOrder::InOrder {
                first_and_last_first: self.ends_first,
            }
        } else {
            mdm_torrent::PieceOrder::RarestFirst
        }
    }
}

/// What a finished torrent's sharing is doing now (#2577), for its row and its progress window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ShareNow {
    /// Not shared (it stopped, a limit was reached, or sharing is off).
    #[default]
    Off,
    /// Shared, until the share ratio `stops_at` (None: no ratio limit).
    On { stops_at: Option<f64> },
    /// Paused while the connection is metered (`crate::metered`).
    Metered,
    /// Waiting, not shared, for the answer to "Keep sharing?".
    Asking,
}

impl ShareNow {
    /// The list's Status for a finished torrent (None: "Complete", as any download).
    pub fn text(self) -> Option<String> {
        match self {
            ShareNow::Off | ShareNow::Asking => None,
            ShareNow::On { stops_at: None } => {
                // i18n: a finished torrent's status in the list: it is being shared (uploaded) to other people now
                Some(crate::i18n::t("Sharing").to_owned())
            }
            ShareNow::On { stops_at: Some(r) } => Some(crate::i18n::fmt(
                // i18n: a finished torrent's status in the list: it is being shared (uploaded) to other people now, and stops by itself at the share ratio {ratio} (e.g. 1.00: once it has sent as much as it downloaded). Short: the Status column is narrow
                crate::i18n::t("Sharing · stops at {ratio}"),
                &[("ratio", &crate::i18n::decimal(r, 2))],
            )),
            ShareNow::Metered => Some(
                // i18n: a finished torrent's status in the list: its sharing (uploading to others) is paused because the internet connection is metered (mobile data, a hotspot). Very short, about 16 letters: the Status column is narrow and cuts longer text
                crate::i18n::t("Paused (metered)").to_owned(),
            ),
        }
    }

    /// Being shared, or paused for a metered connection: Stop stops it.
    pub fn stoppable(self) -> bool {
        matches!(self, ShareNow::On { .. } | ShareNow::Metered)
    }
}

/// The progress window's "Sharing" row (#2577): a finished torrent's sharing now; else what
/// it will do once it finishes (`shares`: Keep sharing on and answered; `asked`: "Keep
/// sharing?" answered; `stops_at`: the share ratio limit).
pub fn sharing_row(
    now: ShareNow,
    finished: bool,
    shares: bool,
    asked: bool,
    stops_at: Option<f64>,
) -> String {
    let t = |s: &'static str| crate::i18n::t(s).to_owned();
    if finished {
        return match now {
            ShareNow::On { .. } => now.text().unwrap_or_default(),
            // i18n: a finished torrent's sharing in its progress window: paused because the connection is metered (mobile data, a hotspot)
            ShareNow::Metered => t("Paused while the connection is metered"),
            // i18n: a finished torrent's sharing in its progress window: it waits for the answer to "Keep sharing?"
            ShareNow::Asking => t("Waiting for your answer"),
            // i18n: a finished torrent's sharing in its progress window: it isn't shared now
            ShareNow::Off => t("Not sharing"),
        };
    }
    match (shares, asked, stops_at) {
        (true, _, Some(r)) => crate::i18n::fmt(
            // i18n: a torrent's sharing in its progress window, while it downloads: it goes on after the download finishes, until the share ratio {ratio} (e.g. 1.00)
            crate::i18n::t("Goes on after the download finishes, until a share ratio of {ratio}"),
            &[("ratio", &crate::i18n::decimal(r, 2))],
        ),
        // i18n: a torrent's sharing, when Torrent settings keep it on
        (true, _, None) => t("Goes on after the download finishes"),
        // i18n: a torrent's sharing in its progress window, while it downloads: MDM asks whether to keep sharing once it finishes (asked once)
        (false, false, _) => t("You are asked when the download finishes"),
        (false, true, _) => t("Stops when the download finishes"),
    }
}

/// How a torrent's run shares once it finishes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sharing {
    /// It goes on sharing (Keep sharing, answered yes; or a finished torrent started by hand).
    Keep,
    /// It stops, like any download.
    Stop,
    /// Never answered (#2577): it waits finished, paused and not shared, for "Keep sharing?"
    /// (`Host::take_waiting`).
    Ask,
}

/// Torrent settings' seeding limits (`Settings::sharing_limits`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SharingLimits {
    /// Stop at this share ratio (sent ÷ what is there).
    pub ratio: Option<f64>,
    /// Stop after this many seconds of sharing once finished.
    pub secs: Option<u64>,
    /// Stop after this many seconds of sharing without sending anything (a torrent's own
    /// limits only, #2738).
    pub idle_secs: Option<u64>,
    /// Stop once this many other peers have the whole torrent (Torrent settings', #2746).
    pub seeds: Option<u32>,
}

/// Which seeding limit a finished torrent reached.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reached {
    /// The share ratio it reached.
    Ratio(f64),
    /// The seconds it shared.
    Time(u64),
    /// The seconds it was shared without sending anything (#2738).
    Idle(u64),
    /// How many other peers had the whole torrent (#2746).
    Seeds(u32),
}

/// Whether `spec`, with `done` bytes there, has reached a seeding limit (the ratio first): its
/// own limits when it has them (#2738), else `limits`, Torrent settings' for all torrents.
pub fn sharing_limit_reached(
    spec: &TorrentSpec,
    done: u64,
    limits: SharingLimits,
) -> Option<Reached> {
    let limits = spec.share.map_or(limits, |s| s.limits());
    let ratio = share_ratio(spec.uploaded, done);
    if let Some(r) = limits.ratio
        && done > 0
        && ratio >= r
    {
        return Some(Reached::Ratio(ratio));
    }
    if let Some(s) = limits.secs
        && spec.seeded_secs >= s
    {
        return Some(Reached::Time(spec.seeded_secs));
    }
    if let Some(s) = limits.idle_secs
        && spec.idle_secs >= s
    {
        return Some(Reached::Idle(spec.idle_secs));
    }
    if let Some(n) = limits.seeds
        && spec.other_seeds >= n
    {
        return Some(Reached::Seeds(spec.other_seeds));
    }
    None
}

/// No session is running: nothing is connected and nothing is moving, whatever the list last
/// showed (#357).
pub fn clear_live<'a>(specs: impl Iterator<Item = &'a mut TorrentSpec>) {
    specs.for_each(|t| {
        t.peers = 0;
        t.up_speed = 0.0;
    });
}

/// A torrent's share ratio: what it sent to peers against what it has. Zero while it has nothing.
pub fn share_ratio(sent: u64, done: u64) -> f64 {
    if done == 0 {
        0.0
    } else {
        sent as f64 / done as f64
    }
}

/// [`share_ratio`] as the interface writes it, in the list and the progress window's General tab:
/// two decimals, `0.00` while it has nothing.
pub fn share_ratio_text(sent: u64, done: u64) -> String {
    crate::i18n::decimal(share_ratio(sent, done), 2)
}

/// Adds up what each torrent sent, run after run: librqbit's count starts at 0 again each time
/// a torrent resumes (and is 0 while it is paused), so a smaller count than the last one seen
/// is all new.
#[derive(Default)]
pub struct Accountant {
    seen: std::collections::HashMap<String, u64>,
}

impl Accountant {
    /// The bytes `hash` sent since it was last seen; `live` is librqbit's count now.
    pub fn sent(&mut self, hash: &str, live: u64) -> u64 {
        let last = self.seen.insert(hash.to_owned(), live);
        match last {
            Some(last) if live >= last => live - last,
            // First seen in this run of the app, or a new count since: all of it is new.
            _ => live,
        }
    }

    /// Forget torrents no longer in the list.
    pub fn keep(&mut self, hashes: &HashSet<String>) {
        self.seen.retain(|h, _| hashes.contains(h));
    }
}

/// Our torrent data: librqbit's resume data and DHT nodes, and a copy of each .torrent.
pub fn state_dir() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join("torrents"))
}

pub fn torrent_file(hash: &str) -> Option<PathBuf> {
    state_dir().map(|d| d.join("files").join(format!("{hash}.torrent")))
}

pub fn save_torrent(hash: &str, bytes: &[u8]) -> std::io::Result<()> {
    let path = torrent_file(hash)
        // i18n: an error: the app has no folder for its own data
        .ok_or_else(|| std::io::Error::other(crate::i18n::t("no data folder").to_owned()))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Through a temporary file: Add trackers rewrites it, and a half-written copy would lose
    // the torrent.
    let tmp = path.with_extension("torrent.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, &path)
}

/// Torrent → Save .torrent file as... (#2738): the .torrent kept for `hash` written to `to`.
pub fn export_torrent(hash: &str, to: &Path) -> std::io::Result<()> {
    let kept = torrent_file(hash)
        .ok_or_else(|| std::io::Error::other(crate::i18n::t("no data folder").to_owned()))?;
    copy_kept(&kept, to)
}

/// `from`'s bytes written to `to`: read whole first, so a `to` that is `from` itself (the data
/// folder chosen in the Save dialog) is rewritten with the same bytes, never emptied.
fn copy_kept(from: &Path, to: &Path) -> std::io::Result<()> {
    let bytes = std::fs::read(from)?;
    std::fs::write(to, bytes)
}

/// The name Save .torrent file as... suggests for the torrent named `name`: one plain file
/// name ending in `.torrent`.
pub fn torrent_file_name(name: &str) -> String {
    let name = mdm_engine::naming::sanitize(name);
    let stem = name.trim_end_matches(".torrent");
    let stem = if stem.is_empty() { "download" } else { stem };
    format!("{stem}.torrent")
}

/// A change of a torrent's kept files, beside the window.
type Change = Box<dyn FnOnce() + Send>;

/// MDM's own files for the torrents of the list, in its data folder: the .torrent kept for each
/// and the record of a single file's new name (#517). A torrent's Delete changes them beside the
/// window, on a thread of their own, one change after the other (an antivirus or a busy disk
/// could hold the window on them); a torrent added while changes are under way has its files
/// written after them, so a Delete never takes away the files of the same torrent added again,
/// and what reads them for a torrent ([`read_kept`]) waits for that torrent's changes first.
pub struct KeptFiles {
    /// None when no thread could be made: then each change is made on the caller's.
    tx: Option<mpsc::Sender<(String, Change)>>,
    /// The changes handed over and not made yet, by torrent (lowercase info hash).
    pending: Arc<(Mutex<HashMap<String, usize>>, Condvar)>,
}

impl KeptFiles {
    fn new() -> KeptFiles {
        let pending: Arc<(Mutex<HashMap<String, usize>>, Condvar)> = Arc::default();
        let (tx, rx) = mpsc::channel::<(String, Change)>();
        let spawned = std::thread::Builder::new()
            .name("torrent files".into())
            .spawn({
                let pending = pending.clone();
                move || {
                    for (hash, change) in rx {
                        let began = std::time::Instant::now();
                        change();
                        if began.elapsed() >= std::time::Duration::from_secs(1) {
                            tracing::info!(
                                "torrents: a kept file's change took {} ms, beside the window",
                                began.elapsed().as_millis()
                            );
                        }
                        KeptFiles::done(&pending, &hash);
                    }
                }
            });
        let tx = match spawned {
            Ok(_) => Some(tx),
            Err(e) => {
                tracing::warn!("torrents: no thread for the kept files ({e}); changed at once");
                None
            }
        };
        KeptFiles { tx, pending }
    }

    fn done(pending: &(Mutex<HashMap<String, usize>>, Condvar), hash: &str) {
        let (map, cv) = pending;
        let mut map = map.lock().unwrap();
        if let Some(n) = map.get_mut(hash) {
            *n -= 1;
            if *n == 0 {
                map.remove(hash);
            }
        }
        cv.notify_all();
    }

    /// Make `change` to torrent `hash`'s kept files after the changes before. Returns at once.
    pub fn change(&self, hash: &str, change: impl FnOnce() + Send + 'static) {
        let hash = hash.to_ascii_lowercase();
        *self
            .pending
            .0
            .lock()
            .unwrap()
            .entry(hash.clone())
            .or_default() += 1;
        let job = (hash, Box::new(change) as Change);
        let (hash, change) = match &self.tx {
            Some(tx) => match tx.send(job) {
                Ok(()) => return,
                Err(mpsc::SendError(job)) => job,
            },
            None => job,
        };
        change();
        KeptFiles::done(&self.pending, &hash);
    }

    /// Whether any change is under way (a torrent added now has its files written after them).
    pub fn changing(&self) -> bool {
        !self.pending.0.lock().unwrap().is_empty()
    }

    /// Whether torrent `hash`'s files are being changed. Never waits.
    pub fn changing_for(&self, hash: &str) -> bool {
        self.pending
            .0
            .lock()
            .unwrap()
            .contains_key(&hash.to_ascii_lowercase())
    }

    /// Wait until torrent `hash`'s changes are made (on a thread that may wait).
    pub fn settle(&self, hash: &str) {
        let hash = hash.to_ascii_lowercase();
        let (map, cv) = &*self.pending;
        let map = map.lock().unwrap();
        let _unused = cv.wait_while(map, |m| m.contains_key(&hash)).unwrap();
    }
}

/// The kept files' changes, for the whole app.
pub fn kept_files() -> &'static KeptFiles {
    static KEPT: OnceLock<KeptFiles> = OnceLock::new();
    KEPT.get_or_init(KeptFiles::new)
}

/// The .torrent kept for `hash`, read once its changes under way are made ([`KeptFiles`]), on
/// the torrents' own tasks.
pub async fn read_kept(hash: &str) -> Result<Vec<u8>, String> {
    if kept_files().changing_for(hash) {
        let h = hash.to_owned();
        let _ = tokio::task::spawn_blocking(move || kept_files().settle(&h)).await;
    }
    let file = torrent_file(hash).ok_or_else(|| crate::i18n::t("no data folder").to_owned())?;
    std::fs::read(&file).map_err(|_| {
        // i18n: an error: the copy of the .torrent file the app keeps is missing
        crate::i18n::t("the .torrent file kept for it is gone").to_owned()
    })
}

/// The torrent's largest chosen video or sound file (#1682: what Preview opens), from its own
/// list (the .torrent kept for it): never a file of the user's beside its files. None: it has
/// none. Each torrent's list is read once (the menu asks while it is shown).
pub fn preview_file(spec: &TorrentSpec) -> Option<PathBuf> {
    type Files = Vec<Option<(PathBuf, u64)>>;
    static LISTS: std::sync::LazyLock<std::sync::Mutex<HashMap<String, Files>>> =
        std::sync::LazyLock::new(Default::default);
    let mut lists = LISTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let files = lists.entry(spec.hash.clone()).or_insert_with(|| {
        torrent_file(&spec.hash)
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|b| mdm_torrent::files_from_bytes(&b).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|f| (!f.padding).then_some((f.path, f.size)))
            .collect()
    });
    files
        .iter()
        .enumerate()
        .filter(|(i, _)| spec.files.as_ref().is_none_or(|chosen| chosen.contains(i)))
        .filter_map(|(_, f)| f.as_ref())
        // Only a plain path inside the torrent's folder.
        .filter(|(p, _)| {
            p.components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
        })
        .filter(|(p, _)| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(crate::model::Category::playable)
        })
        .max_by_key(|(_, size)| *size)
        .map(|(p, _)| spec.folder.join(p))
}

/// A magnet link for a torrent in the list, with its trackers, from the .torrent kept for it.
pub fn magnet_of(hash: &str) -> Option<String> {
    let bytes = std::fs::read(torrent_file(hash)?).ok()?;
    mdm_torrent::magnet_link(&bytes)
}

/// Whether a web address is a .torrent file's (Add URL, the browser): its path ends in
/// `.torrent`, or the browser named the file so or gave its type.
pub fn is_torrent_url(url: &url::Url, name: Option<&str>, mime: Option<&str>) -> bool {
    let ends = |s: &str| s.to_ascii_lowercase().ends_with(".torrent");
    matches!(url.scheme(), "http" | "https")
        && (ends(url.path())
            || name.is_some_and(ends)
            || mime.is_some_and(|m| {
                m.split(';')
                    .next()
                    .is_some_and(|m| m.trim().eq_ignore_ascii_case("application/x-bittorrent"))
            }))
}

/// A .torrent on the web: its address and the request it goes with (`App::request_parts`: the
/// browser's cookies and Referer, a site login, Proxy / Socks).
#[derive(Clone)]
pub struct Remote {
    pub url: url::Url,
    pub parts: crate::app::RequestParts,
}

/// Fetch a .torrent from the web with MDM's own downloader, as `remote` says; at most
/// `mdm_torrent::MAX_TORRENT_FILE` (a bigger file isn't a torrent, and is stopped there).
pub async fn fetch_torrent(remote: Remote) -> Result<Vec<u8>, String> {
    let not = || crate::errors::torrent(&mdm_torrent::TorrentError::NotATorrent);
    fetch_small(remote, mdm_torrent::MAX_TORRENT_FILE)
        .await?
        .ok_or_else(not)
}

/// Fetch a small file from the web (a .torrent, an RSS feed) with MDM's own downloader, as
/// `remote` says, into memory: None when it is bigger than `max` bytes (stopped there). Its
/// temporary file, resume state and part file are removed.
pub async fn fetch_small(remote: Remote, max: u64) -> Result<Option<Vec<u8>>, String> {
    use mdm_engine::download::{Destination, Download, Request};
    let dir = state_dir().ok_or(crate::i18n::t("no data folder"))?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!(
        "fetched-{}.part-of-mdm",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let dl = Download::start(
        Request {
            url: remote.url,
            headers: remote.parts.headers,
            dest: Destination::File(path.clone()),
        },
        remote.parts.opts,
    );
    let too_big = loop {
        let s = dl.snapshot();
        if s.size.is_some_and(|z| z > max) || s.downloaded > max {
            dl.cancel();
            break true;
        }
        if matches!(s.state, State::Done | State::Failed | State::Cancelled) {
            break false;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    };
    let res = dl.wait().await;
    let bytes = if too_big {
        Ok(None)
    } else {
        match res {
            Ok(_) => std::fs::read(&path)
                .map(|b| (b.len() as u64 <= max).then_some(b))
                .map_err(|e| e.to_string()),
            Err(e) => Err(crate::errors::describe(&e)),
        }
    };
    // The file, its resume state, and the part file a stopped one leaves.
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(mdm_engine::state::state_path(&path));
    let _ = std::fs::remove_file(mdm_engine::naming::part_path(&path));
    bytes
}

/// The blocklist as MDM converted it (mdm_torrent::blocklist), in the torrent data folder.
pub const BLOCKLIST_FILE: &str = "blocklist.p2p";
/// The address it was fetched from (another address: fetched again).
const BLOCKLIST_SOURCE: &str = "blocklist.source";
/// How often a blocklist is fetched again.
pub const BLOCKLIST_DAYS: u64 = 7;

/// When the blocklist at `url` was last converted (None: never, or from another address).
pub fn blocklist_updated(url: &str) -> Option<std::time::SystemTime> {
    let dir = state_dir()?;
    let source = std::fs::read_to_string(dir.join(BLOCKLIST_SOURCE)).ok()?;
    (source.trim() == url.trim())
        .then(|| {
            std::fs::metadata(dir.join(BLOCKLIST_FILE))
                .ok()?
                .modified()
                .ok()
        })
        .flatten()
}

/// Fetch and convert the blocklist at `url` (#40) when it was never converted, comes from
/// another address now, or is older than `BLOCKLIST_DAYS`; in the background, one at a time
/// (`busy`), with MDM's own downloader (Proxy / Socks applies). A list that isn't one keeps the
/// last good one. The torrent session reads it when it starts.
pub fn refresh_blocklist(
    rt: &tokio::runtime::Handle,
    url: &str,
    busy: &Arc<std::sync::atomic::AtomicBool>,
) {
    use std::sync::atomic::Ordering;
    let url = url.trim().to_owned();
    let Some(dir) = state_dir() else { return };
    let Ok(parsed) = url::Url::parse(&url) else {
        return;
    };
    let fresh = blocklist_updated(&url)
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < std::time::Duration::from_secs(BLOCKLIST_DAYS * 86_400));
    if url.is_empty() || fresh || busy.swap(true, Ordering::SeqCst) {
        return;
    }
    let busy = busy.clone();
    rt.spawn(async move {
        let _ = std::fs::create_dir_all(&dir);
        let download = dir.join("blocklist.download");
        let fetched =
            mdm_engine::fetch(parsed, &download, crate::settings::own_net(), |_, _| {}).await;
        match fetched {
            Ok(_) => match std::fs::read(&download)
                .ok()
                .as_deref()
                .and_then(mdm_torrent::blocklist::convert)
            {
                Some(list) => {
                    let tmp = dir.join(format!("{BLOCKLIST_FILE}.tmp"));
                    if std::fs::write(&tmp, &list.text).is_ok()
                        && std::fs::rename(&tmp, dir.join(BLOCKLIST_FILE)).is_ok()
                    {
                        let _ = std::fs::write(dir.join(BLOCKLIST_SOURCE), &url);
                        tracing::info!(
                            "blocklist: {} ranges ({} lines skipped)",
                            list.ranges,
                            list.skipped
                        );
                    }
                }
                None => tracing::warn!("blocklist: {url} is not a list MDM can read"),
            },
            Err(e) => tracing::warn!("blocklist: {e}"),
        }
        let _ = std::fs::remove_file(&download);
        let _ = std::fs::remove_file(mdm_engine::state::state_path(&download));
        busy.store(false, Ordering::SeqCst);
    });
}

/// The public tracker list (#1776): its last good copy, read from the torrent data folder on
/// first use (`mdm_torrent::public_trackers::Cache`, the file the command line reads too), and
/// fetched again with MDM's own downloader in the background: once a day, an hour after a fetch
/// that failed. A torrent added meanwhile never waits for it: it takes the list as last fetched,
/// or none yet, and gets the list once it comes (`App::public_list_to_torrents`).
#[derive(Clone, Default)]
pub struct PublicTrackers {
    cache: Arc<Mutex<Option<mdm_torrent::public_trackers::Cache>>>,
    busy: Arc<std::sync::atomic::AtomicBool>,
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn with_added(
    torrent: &[u8],
    add: impl FnOnce(&[u8]) -> Option<Vec<u8>>,
) -> Option<(Vec<u8>, usize)> {
    if mdm_torrent::trackers::private(torrent) {
        return None;
    }
    Some(match add(torrent) {
        Some(with) => {
            let added = mdm_torrent::trackers::listed(&with)
                .len()
                .saturating_sub(mdm_torrent::trackers::listed(torrent).len());
            (with, added)
        }
        None => (torrent.to_vec(), 0),
    })
}

/// A torrent's kept bytes with the public list added (#1776): the one code for a torrent being
/// added and one already in the list. None when it is private (BEP 27): it never gets them.
/// Otherwise the bytes (as they were when the list adds nothing) and how many trackers were new.
/// Each tracker goes through `trackers::allowed` and is added by `trackers::add`
/// (`mdm_torrent::public_trackers::add_to`): the info dictionary stays byte for byte.
pub fn with_public_list(torrent: &[u8], list: &[String]) -> Option<(Vec<u8>, usize)> {
    with_added(torrent, |t| mdm_torrent::public_trackers::add_to(t, list))
}

/// A torrent's kept bytes with the user's own trackers added (#1959): new public torrents only.
/// None when it is private (BEP 27): it never gets them. Otherwise the bytes (as they were when
/// nothing was new) and how many trackers were added.
pub fn with_extra_trackers(torrent: &[u8], list: &[String]) -> Option<(Vec<u8>, usize)> {
    with_added(torrent, |t| mdm_torrent::trackers::add_if_public(t, list))
}

impl PublicTrackers {
    /// `f` on the cache (read from the data folder the first time) and that folder. None
    /// without a data folder.
    fn with<R>(
        &self,
        f: impl FnOnce(&mut mdm_torrent::public_trackers::Cache, &Path) -> R,
    ) -> Option<R> {
        let dir = state_dir()?;
        let mut cache = self.cache.lock().unwrap();
        let cache = cache.get_or_insert_with(|| mdm_torrent::public_trackers::Cache::load(&dir));
        Some(f(cache, &dir))
    }

    /// The list last fetched from `url` and its stamp (`Cache::stamp`, what a torrent records
    /// once it got it); None while there is none. Never waits for a fetch.
    pub fn current(&self, url: &str) -> Option<(u64, Vec<String>)> {
        self.with(|c, _| Some((c.stamp(url)?, c.trackers(url).to_vec())))
            .flatten()
    }

    /// Fetch the list at `url` when it is due (`Cache::due`: a day after a good fetch, an hour
    /// after one that failed; another address at once), one fetch at a time, through Options →
    /// Proxy / Socks, Connection → DNS and the chosen network adapter (`settings::own_net`). The
    /// try is recorded before it starts, so MDM closed or crashing during it still waits the
    /// hour, and the last good list stays. While the chosen adapter is disconnected (its kill
    /// switch), nothing is tried.
    pub fn refresh(&self, rt: &tokio::runtime::Handle, url: &str) {
        use std::sync::atomic::Ordering;
        let url = url.trim().to_owned();
        let Ok(parsed) = url::Url::parse(&url) else {
            return;
        };
        if !matches!(parsed.scheme(), "http" | "https")
            || matches!(crate::settings::own_route(), mdm_engine::Route::Down { .. })
            || self.busy.swap(true, Ordering::SeqCst)
        {
            return;
        }
        let now = unix_now();
        let due = self.with(|c, dir| {
            if !c.due(&url, now) {
                return None;
            }
            c.tried(&url, now);
            if let Err(e) = c.save(dir) {
                tracing::warn!("public trackers: the list's cache wasn't saved: {e}");
            }
            Some(dir.to_owned())
        });
        let Some(Some(dir)) = due else {
            self.busy.store(false, Ordering::SeqCst);
            return;
        };
        let this = self.clone();
        rt.spawn(async move {
            let fetched =
                mdm_torrent::public_trackers::download(&url, &dir, crate::settings::own_net())
                    .await;
            match fetched {
                Ok(body) => {
                    this.with(|c, dir| match c.fetched(&url, &body, unix_now()) {
                        Some(n) => {
                            if let Err(e) = c.save(dir) {
                                tracing::warn!("public trackers: the list wasn't saved: {e}");
                            }
                            tracing::info!("public trackers: {n} from {url}");
                        }
                        None => tracing::warn!(
                            "public trackers: {url} sent no tracker MDM may contact; the last \
                             list stays"
                        ),
                    });
                }
                Err(e) => tracing::warn!("public trackers: {url}: {e}; the last list stays"),
            }
            this.busy.store(false, Ordering::SeqCst);
        });
    }
}

/// How the torrent session is held to the network adapter as it is (#35, #143): None without
/// one chosen; else why torrents can't start (it isn't connected).
pub fn route_bind(route: &mdm_engine::Route) -> Result<Option<mdm_torrent::Bind>, String> {
    mdm_torrent::Bind::for_route(route).map_err(|adapter| {
        crate::i18n::fmt(
            // i18n: an error: the network adapter chosen in Options (a VPN's, usually) is off or gone; {adapter} its name
            crate::i18n::t("the network adapter {adapter} is not connected"),
            &[("adapter", &adapter)],
        )
    })
}

/// The app's one session, started on first use, as Torrent settings say (`set_config`); it
/// stops when no torrent needs it (`stop_if_idle`), and a new one takes the settings of then.
#[derive(Clone)]
pub struct Host {
    cell: Arc<tokio::sync::Mutex<Option<Arc<Torrents>>>>,
    /// The settings the next session starts with (None: they can't be met, see
    /// Settings::torrent_config) and those of the one running.
    wanted: Arc<Mutex<Option<Config>>>,
    running: Arc<Mutex<Option<Config>>>,
    /// The global cap (D-012), bytes/s: every torrent together stays under it (`set_cap`).
    cap: Arc<Mutex<Option<u64>>>,
    /// Torrent settings' upload limit for all torrents together, bytes/s (`set_upload`).
    upload: Arc<Mutex<Option<u64>>>,
    /// The torrents an action is busy with (`act`): taken out of the session and added again,
    /// or paused a moment. Their `Run` shows them checking meanwhile.
    busy: Arc<Mutex<HashSet<String>>>,
    /// What each finished action says, by info hash, for its event log (`take_outcomes`).
    outcomes: Arc<Mutex<Vec<Outcome>>>,
    /// The torrents that finished waiting for "Keep sharing?" (#2577, `Sharing::Ask`), paused
    /// in the session, by info hash, until the app takes them (`take_waiting`).
    waiting: Arc<Mutex<Vec<String>>>,
    deleting: Arc<Mutex<HashMap<String, Vec<PathBuf>>>>,
    /// One of `deleting` is over.
    deleted: Arc<Condvar>,
    recording: Arc<Mutex<Recording>>,
    /// Held while a delete is written down, so that a record with no look never replaces a full
    /// one.
    writing: Arc<Mutex<()>>,
    initializing: Arc<Mutex<HashMap<String, OwnershipReady>>>,
}

type OwnershipReady = tokio::sync::watch::Receiver<Option<Result<(), String>>>;

/// The other downloads' paths, which a torrent's delete never touches: worked out as its files
/// go, so that thousands deleted together don't hold the whole list's paths each (#3368).
pub type Protected = Box<dyn FnOnce() -> Vec<PathBuf> + Send>;

struct DeleteRequest {
    spec: TorrentSpec,
    dest: PathBuf,
    files: bool,
    protected: Protected,
    name: String,
    file: Option<PathBuf>,
    data: Option<PathBuf>,
    /// Where it is written down until its files are gone (torrentsleft.rs); None: nowhere.
    records: Option<PathBuf>,
    /// An earlier run's, gone on with.
    left: Option<(Record, Arc<StayedAtStart>)>,
}

/// The files of the torrents an earlier run left that stay after all, said in one message once
/// the last of them is through.
struct StayedAtStart {
    /// How many aren't through yet, and what stayed.
    left: Mutex<(usize, Vec<crate::deleter::Failure>)>,
}

impl StayedAtStart {
    fn through(&self, stayed: Option<crate::deleter::Failure>) {
        let mut left = self.left.lock().unwrap();
        left.0 -= 1;
        left.1.extend(stayed);
        if left.0 == 0
            && let Some(text) = crate::deleter::failures_text(&left.1)
        {
            crate::dialogs::tell(crate::i18n::mark("Delete"), text);
        }
    }
}

/// A delete not written down yet.
#[derive(Clone)]
struct Unrecorded {
    since: std::time::Instant,
    /// None: the torrent's files stay, so an older record of it goes.
    record: Option<Record>,
    /// Written down without a look at its files ([`Host::write_deletes_down`]).
    bare: bool,
}

/// The deletes not written down yet, by info hash.
type Recording = HashMap<String, Unrecorded>;

/// How long the list's save waits for a delete to be written down: a drive that doesn't answer
/// holds the look at its files, never the list for good.
const RECORD_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// A torrent action (#39): the list's right-click menu (Torrent), or the Files tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Read and check every piece again.
    Recheck,
    /// Ask the trackers for peers again now.
    Reannounce,
    /// Trackers to add, by address (kept in its .torrent, `torrent_file`).
    AddTrackers(Vec<String>),
    /// The public tracker list to add (#1776), unless it is private (`with_public_list`).
    AddPublicList(Vec<String>),
    /// The files to download from now on (indexes into the torrent's list); `pause`: it isn't
    /// running in the list (stopped, or finished and shared), so it is held paused, not left to
    /// fetch the files out of sight.
    Choose { files: Vec<usize>, pause: bool },
    /// A tracker replaced by these (Edit tracker, #2738), or taken away when there are none
    /// (Remove tracker); kept in its .torrent.
    EditTracker { from: String, to: Vec<String> },
    /// Peers to ask now, by address (Add peers, #2738), for as long as the session runs.
    AddPeers(Vec<std::net::SocketAddr>),
    /// A peer banned by hand (Ban this peer, #2738): `all`, every banned address, holds in the
    /// session at once, and every torrent talking to `ip` now lets it go.
    Ban {
        ip: std::net::IpAddr,
        all: Vec<std::net::IpAddr>,
    },
    /// Rename a file or a folder inside it (#2738): part `depth` (0: the top) of file `index`'s
    /// path becomes `name` (`mdm_torrent::rename_plugin::plan`), on disk too, while it
    /// downloads or shares.
    Rename {
        index: usize,
        depth: usize,
        name: String,
    },
}

/// A finished action: on which torrent, what was asked, and what it did or why it couldn't.
pub struct Outcome {
    pub hash: String,
    pub act: Act,
    pub res: Result<Done, String>,
}

/// What a finished action did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    /// The check started (the app notes what it found once it ends).
    Rechecking,
    Reannounced,
    /// How many trackers were new.
    TrackersAdded(usize),
    /// The public list: how many of its trackers were new; None: a private torrent, left as it
    /// is.
    PublicListAdded(Option<usize>),
    Chosen,
    /// A tracker edited (true) or removed (false).
    TrackerEdited(bool),
    /// How many of the peers were new to it.
    PeersAdded(usize),
    Banned,
    /// Renamed: its record of what it made, now at the new paths (None: the row has none);
    /// and why it isn't back in the session, if it isn't (it starts again from Resume).
    Renamed(Option<crate::torrent_ownership::Ownership>, Option<String>),
}

impl Host {
    /// A host whose first session takes `wanted`: Torrent settings as the list was read
    /// (`Settings::torrent_config`), never the engine's defaults. A magnet link Windows starts
    /// MDM for is handled at the first frame, before the clock's first `set_config`: a session
    /// started then took the defaults, the DHT, local discovery, UPnP and incoming connections
    /// on whatever Torrent settings said, and kept them while it ran.
    pub fn new(wanted: Option<Config>) -> Self {
        let host = Host {
            cell: Arc::new(tokio::sync::Mutex::new(None)),
            wanted: Arc::new(Mutex::new(None)),
            running: Arc::new(Mutex::new(None)),
            cap: Arc::new(Mutex::new(None)),
            upload: Arc::new(Mutex::new(None)),
            busy: Arc::new(Mutex::new(HashSet::new())),
            outcomes: Arc::new(Mutex::new(Vec::new())),
            waiting: Arc::new(Mutex::new(Vec::new())),
            deleting: Arc::new(Mutex::new(HashMap::new())),
            deleted: Default::default(),
            recording: Default::default(),
            writing: Default::default(),
            initializing: Arc::new(Mutex::new(HashMap::new())),
        };
        host.set_config(wanted);
        host
    }

    /// Do `act` on `spec`'s torrent, in the background; its outcome comes back through
    /// `take_outcomes`. `known`: the list's torrents (for a session it starts).
    pub fn act(
        &self,
        rt: &tokio::runtime::Handle,
        known: HashSet<String>,
        spec: &TorrentSpec,
        dest: PathBuf,
        protected: Vec<PathBuf>,
        act: Act,
    ) {
        let (host, spec) = (self.clone(), spec.clone());
        self.busy.lock().unwrap().insert(spec.hash.clone());
        rt.spawn(async move {
            let res = host
                .act_now(known, &spec, &dest, protected, act.clone())
                .await;
            host.busy.lock().unwrap().remove(&spec.hash);
            host.outcomes.lock().unwrap().push(Outcome {
                hash: spec.hash,
                act,
                res,
            });
        });
    }

    async fn act_now(
        &self,
        known: HashSet<String>,
        spec: &TorrentSpec,
        dest: &Path,
        protected: Vec<PathBuf>,
        act: Act,
    ) -> Result<Done, String> {
        let err = |e: mdm_torrent::TorrentError| crate::errors::torrent(&e);
        let hash = spec.hash.as_str();
        match act {
            Act::EditTracker { from, to } => {
                let bytes = read_kept(hash).await?;
                // i18n: an error: Edit or Remove tracker on a tracker the torrent doesn't have (any more)
                let gone = || crate::i18n::t("the torrent doesn't have this tracker").to_owned();
                let with = mdm_torrent::trackers::edit(&bytes, &from, &to).ok_or_else(gone)?;
                if with != bytes {
                    save_torrent(hash, &with).map_err(|e| e.to_string())?;
                    // The running session's copy too, as Add trackers does.
                    if let Some(t) = self.get().filter(|t| t.has(hash)) {
                        t.readd(hash, &with, false).await.map_err(err)?;
                    }
                }
                Ok(Done::TrackerEdited(!to.is_empty()))
            }
            Act::AddPeers(peers) => {
                // i18n: an error: Add peers on a torrent that isn't running
                let not_running = || crate::i18n::t("the torrent isn't running").to_owned();
                let t = self.get().filter(|t| t.has(hash)).ok_or_else(not_running)?;
                let bytes = read_kept(hash).await?;
                let added = t.add_peers(hash, &bytes, &peers).await.map_err(err)?;
                Ok(Done::PeersAdded(added))
            }
            Act::Ban { ip, all } => {
                let Some(t) = self.get() else {
                    return Ok(Done::Banned);
                };
                t.set_banned(&all);
                // Each torrent talking to it now is added again, its pieces kept: the
                // connection goes, and the session's filter keeps it from coming back.
                for h in t.hashes() {
                    let talking = t.peers(&h).iter().any(|p| {
                        p.addr
                            .parse::<std::net::SocketAddr>()
                            .is_ok_and(|a| a.ip() == ip)
                    });
                    if talking {
                        let bytes = read_kept(&h).await?;
                        t.readd(&h, &bytes, false).await.map_err(err)?;
                    }
                }
                Ok(Done::Banned)
            }
            Act::AddTrackers(more) => {
                let bytes = read_kept(hash).await?;
                let with = mdm_torrent::trackers::add(&bytes, &more)
                    .ok_or_else(|| err(mdm_torrent::TorrentError::NotATorrent))?;
                let added = mdm_torrent::trackers::listed(&with).len()
                    - mdm_torrent::trackers::listed(&bytes).len();
                if with != bytes {
                    save_torrent(hash, &with).map_err(|e| e.to_string())?;
                    // The running session's copy too; a session isn't started for it (the
                    // next one adds it from the file).
                    if let Some(t) = self.get().filter(|t| t.has(hash)) {
                        t.readd(hash, &with, false).await.map_err(err)?;
                    }
                }
                Ok(Done::TrackersAdded(added))
            }
            Act::AddPublicList(list) => {
                let bytes = read_kept(hash).await?;
                let Some((with, added)) = with_public_list(&bytes, &list) else {
                    return Ok(Done::PublicListAdded(None));
                };
                if with != bytes {
                    save_torrent(hash, &with).map_err(|e| e.to_string())?;
                    // The running session's copy too, as Add trackers does.
                    if let Some(t) = self.get().filter(|t| t.has(hash)) {
                        t.readd(hash, &with, false).await.map_err(err)?;
                    }
                }
                Ok(Done::PublicListAdded(Some(added)))
            }
            Act::Recheck => {
                let t = self.session(known).await?;
                let bytes = read_kept(hash).await?;
                if t.has(hash) {
                    t.readd(hash, &bytes, true).await.map_err(err)?;
                } else {
                    // Not in the session: drop any preserved piece map so Recheck hashes all pieces.
                    t.clear_piece_map(hash).await;
                    // Added paused, which checks what is there. The engine opens (and sizes) every
                    // file at its paths when it checks, so they are checked and handed over first,
                    // as at Start.
                    prepare_storage(self, spec, dest, protected).await?;
                    t.add(&bytes, &spec.folder, spec.files.clone(), Vec::new(), true)
                        .await
                        .map_err(|e| {
                            // Not added: nothing will take the handles it was given.
                            revoke_grant(hash);
                            err(e)
                        })?;
                }
                Ok(Done::Rechecking)
            }
            Act::Reannounce => {
                if let Some(t) = self.get().filter(|t| t.has(hash)) {
                    t.reannounce(hash).await.map_err(err)?;
                }
                Ok(Done::Reannounced)
            }
            Act::Choose { files, pause } => {
                // A file ticked now whose bytes are in a parts file (or kept in one by the
                // running storage) has no file yet: it must be made and get them, even on a
                // finished torrent whose session stopped while idle, so the session is started
                // for it. Otherwise a stopped session only keeps the choice (Resume uses it).
                let reopen = chosen_with_parts(
                    state_dir().map(|d| d.join("session")).as_deref(),
                    hash,
                    &files,
                );
                let running = match self.get() {
                    Some(t) => Some(t),
                    None if reopen => Some(self.session(known).await?),
                    None => None,
                };
                if let Some(t) = running {
                    // The files' priorities go with the files chosen (#2738).
                    t.set_priorities(hash, spec.priorities.clone());
                    if !t.has(hash) {
                        let bytes = read_kept(hash).await?;
                        // Its ticked files are made (or checked) and handed over as at Start,
                        // before it is added; a ticked file's bytes in a parts file go into it
                        // as the engine opens it.
                        prepare_storage(self, spec, dest, protected).await?;
                        t.add(&bytes, &spec.folder, Some(files.clone()), Vec::new(), pause)
                            .await
                            .map_err(|e| {
                                revoke_grant(hash);
                                err(e)
                            })?;
                        return Ok(Done::Chosen);
                    }
                    // In the session: librqbit doesn't open its files again when the choice
                    // changes, so the file is made (checked as at Start) and the torrent opened
                    // again on it, its pieces kept; what the parts file held goes into it.
                    if reopen {
                        prepare_storage(self, spec, dest, protected).await?;
                    }
                    t.choose(hash, &files.iter().copied().collect())
                        .await
                        .map_err(err)?;
                    if reopen {
                        let bytes = read_kept(hash).await?;
                        t.readd(hash, &bytes, false).await.map_err(|e| {
                            revoke_grant(hash);
                            err(e)
                        })?;
                    }
                    if pause {
                        if t.stats(hash).is_ok_and(|s| s.phase == Phase::Finished) {
                            t.release(hash).await.map_err(err)?;
                        } else {
                            t.pause(hash).await.map_err(err)?;
                        }
                    }
                }
                Ok(Done::Chosen)
            }
            Act::Rename { index, depth, name } => {
                self.rename_inside(spec, dest, protected, index, depth, &name)
                    .await
            }
        }
    }

    /// [`Act::Rename`]: the torrent out of the session for a moment (its files closed; it reads
    /// as it was meanwhile), the file or folder renamed on disk (never over anything there),
    /// the new paths kept for the engine (`rename_plugin`) and in its record
    /// (`Ownership::renamed`), then back in the session as it was, its pieces kept. Anything
    /// that fails before the end is undone, in reverse.
    async fn rename_inside(
        &self,
        spec: &TorrentSpec,
        dest: &Path,
        protected: Vec<PathBuf>,
        index: usize,
        depth: usize,
        name: &str,
    ) -> Result<Done, String> {
        use mdm_torrent::rename_plugin;
        let err = |e: mdm_torrent::TorrentError| crate::errors::torrent(&e);
        let hash = spec.hash.as_str();
        let data = state_dir().ok_or_else(|| crate::i18n::t("no data folder").to_owned())?;
        let session_dir = data.join("session");
        let bytes = read_kept(hash).await?;
        let b2 = bytes.clone();
        let (files, original) = tokio::task::spawn_blocking(move || {
            crate::torrent_rename::ensure_loaded();
            (
                mdm_torrent::files_from_bytes(&b2),
                rename_plugin::original_files(&b2),
            )
        })
        .await
        .map_err(|e| e.to_string())?;
        let files = files.map_err(err)?;
        let plan = rename_plugin::plan(&files, index, depth, name).map_err(|e| plan_error(&e))?;
        if plan.moved.is_empty() {
            return Ok(Done::Renamed(spec.ownership.clone(), None));
        }
        let owner = match &spec.ownership {
            Some(o) => o.clone(),
            None => crate::torrent_ownership::Ownership::recover(&bytes, hash)
                .map_err(|e| e.to_string())?,
        };
        let session = self.get().filter(|t| t.has(hash));
        let detached = match &session {
            Some(t) => t.detach_for_a_moment(hash).await.map_err(err)?,
            None => None,
        };
        let (from, to) = (spec.folder.join(&plan.from), spec.folder.join(&plan.to));
        // Each step; on a failure, the ones before it undone in reverse, and the torrent back
        // as it was at its old paths.
        let done = async {
            let (f2, t2) = (from.clone(), to.clone());
            tokio::task::spawn_blocking(move || rename_on_disk(&f2, &t2))
                .await
                .map_err(|e| e.to_string())??;
            let (sd, h2, moved, orig) = (
                session_dir.clone(),
                hash.to_owned(),
                plan.moved.clone(),
                original.clone(),
            );
            let kept = tokio::task::spawn_blocking(move || {
                rename_plugin::set_renamed_files(&sd, &h2, &moved, &orig)
            })
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r.map_err(|e| e.to_string()));
            if let Err(why) = kept {
                undo_disk(&from, &to).await;
                return Err(why);
            }
            let (o2, d2, pf, pt) = (
                owner.clone(),
                data.clone(),
                plan.from.clone(),
                plan.to.clone(),
            );
            let now = tokio::task::spawn_blocking(move || o2.renamed(&d2, &pf, &pt))
                .await
                .map_err(|e| e.to_string())
                .and_then(|r| r.map_err(|e| e.to_string()));
            if now.is_err() {
                // The engine's paths back too, then the files.
                let back: Vec<(usize, PathBuf)> = plan
                    .moved
                    .iter()
                    .filter_map(|(i, _)| files.get(*i).map(|f| (*i, f.path.clone())))
                    .collect();
                let (sd, h2, orig) = (session_dir.clone(), hash.to_owned(), original.clone());
                let _ = tokio::task::spawn_blocking(move || {
                    rename_plugin::set_renamed_files(&sd, &h2, &back, &orig)
                })
                .await;
                undo_disk(&from, &to).await;
            }
            now
        }
        .await;
        // Back in the session (at the new paths, or at the old ones when it failed), handed
        // over as at Start.
        let (at, result) = match done {
            Ok(now) => {
                let mut at = spec.clone();
                at.ownership = Some(now.clone());
                let kept = spec.ownership.as_ref().map(|_| now);
                (at, Ok(kept))
            }
            Err(why) => (spec.clone(), Err(why)),
        };
        let mut sharing = None;
        if let Some(t) = &session {
            revoke_grant(hash);
            let back = match prepare_storage(self, &at, dest, protected).await {
                Ok(_) => t
                    .attach(hash, &bytes, &spec.folder, spec.files.clone(), detached)
                    .await
                    .map_err(err),
                Err(e) => Err(e),
            };
            if let Err(e) = back {
                t.forget_moment(hash);
                sharing = Some(e);
            }
        }
        result.map(|kept| Done::Renamed(kept, sharing))
    }

    /// Whether an action is busy with this torrent.
    pub fn busy(&self, hash: &str) -> bool {
        self.busy.lock().unwrap().contains(hash) || self.deleting.lock().unwrap().contains_key(hash)
    }

    pub fn deletion_claims(&self) -> Vec<PathBuf> {
        self.deleting
            .lock()
            .unwrap()
            .values()
            .flatten()
            .cloned()
            .collect()
    }

    pub fn initialize_ownership(
        &self,
        rt: &tokio::runtime::Handle,
        spec: &TorrentSpec,
        dest: &Path,
        existing: Vec<crate::torrent_ownership::Consent>,
    ) {
        let Some(owner) = spec.ownership.clone() else {
            return;
        };
        let (tx, rx) = tokio::sync::watch::channel(None);
        self.initializing
            .lock()
            .unwrap()
            .insert(owner.token.clone(), rx);
        let (folder, dest) = (spec.folder.clone(), dest.to_owned());
        let (initializing, token) = (self.initializing.clone(), owner.token.clone());
        rt.spawn_blocking(move || {
            let result = state_dir()
                .ok_or_else(|| crate::i18n::t("no data folder").to_owned())
                .and_then(|data| {
                    owner
                        .initialize(&data, &folder, &dest, &existing)
                        .map_err(|e| e.to_string())
                });
            tx.send_replace(Some(result));
            // Whoever waits has the answer; a failure doesn't stay until MDM is restarted.
            initializing.lock().unwrap().remove(&token);
        });
    }

    async fn ownership_ready(
        &self,
        owner: &crate::torrent_ownership::Ownership,
    ) -> Result<(), String> {
        let receiver = self.initializing.lock().unwrap().get(&owner.token).cloned();
        if let Some(mut receiver) = receiver {
            loop {
                if let Some(result) = receiver.borrow().clone() {
                    return result;
                }
                receiver.changed().await.map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    /// Rename a finished torrent's file or folder on disk through the host's busy guard.
    ///
    /// Returns `Err(hold)` when another host action is currently busy with `spec.hash` so the
    /// caller can retry on a later tick. When `keep_sharing` is on:
    /// - a renamed multi-file folder torrent is re-attached at the new folder with its saved
    ///   piece bitmap, rate limits and piece order;
    /// - if the rename fails after detaching, the torrent is re-attached at `spec.folder` so
    ///   sharing does not stop.
    #[allow(clippy::too_many_arguments)]
    pub fn rename_finished(
        &self,
        rt: &tokio::runtime::Handle,
        known: HashSet<String>,
        spec: &TorrentSpec,
        from: PathBuf,
        initial_to: PathBuf,
        hold: Option<mdm_engine::naming::Reservation>,
        is_dir: bool,
        keep_sharing: bool,
        tx: std::sync::mpsc::Sender<(Result<PathBuf, String>, Option<String>)>,
    ) -> Result<(), Option<mdm_engine::naming::Reservation>> {
        {
            let mut busy = self.busy.lock().unwrap();
            if busy.contains(&spec.hash) {
                return Err(hold);
            }
            busy.insert(spec.hash.clone());
        }
        let (host, spec) = (self.clone(), spec.clone());
        rt.spawn(async move {
            let mut sharing_error: Option<String> = None;
            let session = if keep_sharing && is_dir {
                match host.session(known).await {
                    Ok(t) => Some(t),
                    Err(e) => {
                        sharing_error = Some(e);
                        None
                    }
                }
            } else {
                host.get()
            };
            let detached = match &session {
                Some(t) => t.detach(&spec.hash).await.ok().flatten(),
                None => None,
            };
            let mut res = crate::deferred_rename::rename_entry_io(&from, &initial_to);
            for _ in 1..6 {
                match &res {
                    Ok(()) => break,
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => break,
                    Err(_) => {
                        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                        res = crate::deferred_rename::rename_entry_io(&from, &initial_to);
                    }
                }
            }
            let final_res = match res {
                Ok(()) => {
                    drop(hold);
                    Ok(initial_to)
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    crate::deferred_rename::rename_reserved_or_number(
                        &from, initial_to, hold, is_dir,
                    )
                    .map_err(|e| e.to_string())
                }
                Err(e) => {
                    drop(hold);
                    Err(e.to_string())
                }
            };
            let reattach_at = match &final_res {
                Ok(actual_to) if is_dir => Some(actual_to.as_path()),
                Err(_) if detached.is_some() => Some(spec.folder.as_path()),
                _ => None,
            };
            if keep_sharing
                && let Some(t) = &session
                && let Some(folder) = reattach_at
            {
                match read_kept(&spec.hash).await {
                    Ok(bytes) => {
                        // The engine opens the files again: at the new folder it may only
                        // open what MDM checks there first (the old grant is for the old one).
                        let mut at = spec.clone();
                        at.folder = folder.to_owned();
                        let single_at = match &final_res {
                            Ok(to) => to.clone(),
                            Err(_) => from.clone(),
                        };
                        revoke_grant(&spec.hash);
                        let attached = match prepare_storage(&host, &at, &single_at, Vec::new())
                            .await
                        {
                            Ok(_) => t
                                .attach(&spec.hash, &bytes, folder, spec.files.clone(), detached)
                                .await
                                .map_err(|e| crate::errors::torrent(&e)),
                            Err(e) => Err(e),
                        };
                        if let Err(e) = attached {
                            sharing_error = Some(e);
                        }
                    }
                    Err(why) => sharing_error = Some(why),
                }
            }
            host.busy.lock().unwrap().remove(&spec.hash);
            let _ = tx.send((final_res, sharing_error));
        });
        Ok(())
    }

    /// The torrents that finished, paused, waiting for "Keep sharing?" since last asked, by
    /// info hash (#2577).
    pub fn take_waiting(&self) -> Vec<String> {
        std::mem::take(&mut *self.waiting.lock().unwrap())
    }

    /// Pause (`on` false) or share again (`on` true) finished torrents in the session, by info
    /// hash: a metered connection's pause (#2577), and the answer to "Keep sharing?" for one
    /// waiting for it. One no longer in the session is left out.
    pub fn hold_sharing(&self, rt: &tokio::runtime::Handle, hashes: Vec<String>, on: bool) {
        let Some(t) = self.get() else {
            return;
        };
        if hashes.is_empty() {
            return;
        }
        rt.spawn(async move {
            for h in hashes {
                if !t.has(&h) {
                    continue;
                }
                let done = if on {
                    t.resume(&h).await
                } else {
                    t.pause(&h).await
                };
                if let Err(e) = done {
                    tracing::info!(
                        "torrents: {h} was not {}: {e}",
                        if on { "resumed" } else { "paused" }
                    );
                }
            }
        });
    }

    /// The finished actions' outcomes since last asked, by info hash.
    pub fn take_outcomes(&self) -> Vec<Outcome> {
        std::mem::take(&mut *self.outcomes.lock().unwrap())
    }

    /// Torrent settings' upload limit for all torrents (None: unlimited), for the session.
    /// Cheap: called each frame, as `set_cap`; a session that starts takes it at once.
    pub fn set_upload(&self, rate: Option<u64>) {
        *self.upload.lock().unwrap() = rate;
        if let Some(t) = self.get() {
            t.set_upload_limit(rate);
        }
    }

    /// The torrents' share of the global cap now (None: off), for the session's download limit:
    /// torrents together stay under it (`App::apply_global_limit` splits the cap with file
    /// downloads). Cheap: called each frame; the session's limit changes only when it
    /// differs (`Torrents::set_download_limit`), and a session that starts takes it at once.
    pub fn set_cap(&self, rate: Option<u64>) {
        *self.cap.lock().unwrap() = rate;
        if let Some(t) = self.get() {
            t.set_download_limit(rate);
        }
    }

    /// The settings for the next session (Torrent settings changed, or at start).
    pub fn set_config(&self, mut cfg: Option<Config>) {
        if let Some(cfg) = &mut cfg {
            cfg.require_authorization = true;
            // A ban (or one lifted) holds at once in the running session; its blocklist takes
            // it when the session starts again (`settings_changed`).
            if let Some(t) = self.get() {
                t.set_banned(&cfg.banned);
                // Encryption (#2654) too, for the connections made from now on: the session
                // needn't start again for it.
                t.set_encryption(cfg.encryption);
                if let Some(running) = self.running.lock().unwrap().as_mut() {
                    running.encryption = cfg.encryption;
                }
            }
        }
        *self.wanted.lock().unwrap() = cfg;
    }

    /// The session if it already runs.
    pub fn get(&self) -> Option<Arc<Torrents>> {
        self.cell.try_lock().ok().and_then(|s| s.clone())
    }

    /// Whether the running session was started with other settings than those wanted now.
    pub fn settings_changed(&self) -> bool {
        self.get().is_some() && *self.running.lock().unwrap() != *self.wanted.lock().unwrap()
    }

    /// The session, started if needed. `known`: the torrents the list has (the rest of what
    /// the session restores is forgotten).
    pub async fn session(&self, known: HashSet<String>) -> Result<Arc<Torrents>, String> {
        let mut cell = self.cell.lock().await;
        if let Some(t) = cell.as_ref() {
            return Ok(t.clone());
        }
        // i18n: an error: the app has no folder for its torrent data
        state_dir().ok_or(crate::i18n::t("no data folder for torrents"))?;
        // Held to the adapter as it is now, not as it was when the settings were last read.
        let bind = route_bind(&crate::settings::own_route())?;
        let mut cfg = self.wanted.lock().unwrap().clone().ok_or_else(|| {
            // i18n: an error: Torrent settings ask for the proxy, and Options → Proxy / Socks has no SOCKS5 one
            crate::i18n::t(
                "Torrent settings say to use the proxy, but Proxy / Socks has no SOCKS5 proxy",
            )
            .to_owned()
        })?;
        cfg.bind = bind;
        let t = Torrents::start(cfg.clone()).await.map_err(|e| {
            crate::i18n::fmt(
                // i18n: an error, with the reason
                crate::i18n::t("torrents could not start: {error}"),
                &[("error", &e.to_string())],
            )
        })?;
        for hash in t.hashes() {
            if known.contains(&hash) {
                let _ = t.pause(&hash).await;
            } else {
                let _ = t.remove(&hash, false).await;
            }
        }
        t.set_download_limit(*self.cap.lock().unwrap());
        t.set_upload_limit(*self.upload.lock().unwrap());
        let t = Arc::new(t);
        *cell = Some(t.clone());
        *self.running.lock().unwrap() = Some(cfg);
        Ok(t)
    }

    /// Stop the session now, whatever it is doing (the network adapter changed, #35: its sockets
    /// were bound to the one before, or to none). The next one starts as things are then.
    pub fn stop_now(&self, rt: &tokio::runtime::Handle) {
        let Some(t) = self.cell.try_lock().ok().and_then(|mut s| s.take()) else {
            return;
        };
        *self.running.lock().unwrap() = None;
        rt.spawn(async move { t.stop().await });
    }

    /// Stop the session when no torrent needs it (`idle`) and Torrent settings say so, or its
    /// settings changed: it stops listening, and the next one starts with the new ones.
    pub fn stop_if_idle(&self, rt: &tokio::runtime::Handle, idle: bool, stop_idle: bool) {
        if !idle || !(stop_idle || self.settings_changed()) {
            return;
        }
        let Some(t) = self.cell.try_lock().ok().and_then(|mut s| s.take()) else {
            return;
        };
        *self.running.lock().unwrap() = None;
        rt.spawn(async move { t.stop().await });
    }

    /// Keep sharing (true) or stop sharing (false) finished torrents: `jobs` are the list's
    /// complete ones. Sharing starts the session if needed. A torrent the session did not
    /// restore (the engine restores only what MDM has checked, so none at start) is checked and
    /// added as at Start, asking nobody: one that needs a question is left for the person.
    pub fn set_sharing(
        &self,
        rt: &tokio::runtime::Handle,
        known: HashSet<String>,
        jobs: Vec<ShareJob>,
        on: bool,
    ) {
        if jobs.is_empty() || (!on && self.get().is_none()) {
            return;
        }
        let host = self.clone();
        rt.spawn(async move {
            let Ok(t) = host.session(known).await else {
                return;
            };
            // The other downloads' files are looked at once for the whole batch.
            let cache = Arc::new(crate::torrent_ownership::ClaimCache::default());
            for job in jobs {
                let h = job.spec.hash.clone();
                if !on {
                    let _ = t.release(&h).await;
                } else if t.has(&h) {
                    let _ = t.resume(&h).await;
                } else if host.hold(&h) {
                    // Held like any action: a delete in the first seconds waits for it, instead
                    // of finding the files made again under it.
                    let shared = host.share(&t, &job, &cache).await;
                    host.busy.lock().unwrap().remove(&h);
                    if let Err(e) = shared {
                        tracing::info!("torrents: {h} is not shared again: {e}");
                    }
                }
            }
        });
    }

    /// Take the busy guard for `hash`, unless an action or a deletion already has it.
    fn hold(&self, hash: &str) -> bool {
        !self.deleting.lock().unwrap().contains_key(hash)
            && self.busy.lock().unwrap().insert(hash.to_owned())
    }

    async fn share(
        &self,
        t: &Arc<Torrents>,
        job: &ShareJob,
        cache: &Arc<crate::torrent_ownership::ClaimCache>,
    ) -> Result<(), String> {
        let mut protected = self.deletion_claims();
        for (id, paths) in job.claims.iter() {
            if *id != job.id {
                protected.extend(paths.iter().cloned());
            }
        }
        prepare_storage_as(
            self,
            &job.spec,
            &job.dest,
            protected,
            false,
            Some(cache.clone()),
        )
        .await?;
        let bytes = read_kept(&job.spec.hash).await?;
        t.add(
            &bytes,
            &job.spec.folder,
            job.spec.files.clone(),
            Vec::new(),
            false,
        )
        .await
        .map_err(|e| {
            revoke_grant(&job.spec.hash);
            crate::errors::torrent(&e)
        })?;
        Ok(())
    }

    /// Forget a torrent, using the saved metadata if completion or an idle session
    /// already released its engine handle. Deletion never needs to start the network.
    pub fn forget(
        &self,
        rt: &tokio::runtime::Handle,
        spec: &TorrentSpec,
        dest: &Path,
        files: bool,
        protected: Protected,
        name: String,
    ) {
        self.start_delete(
            rt,
            DeleteRequest {
                spec: spec.clone(),
                dest: dest.to_owned(),
                files,
                protected,
                name,
                file: torrent_file(&spec.hash),
                data: state_dir(),
                records: crate::torrentsleft::folder(),
                left: None,
            },
        );
    }

    /// Go on with the torrents' deletes MDM's end cut short, beside the caller: `listed`, the
    /// info hashes on the list (one added again since keeps its files), `claims`, every path the
    /// list holds. Their hashes and paths are taken before this returns, as by any delete.
    pub fn resume_deletes(
        &self,
        rt: &tokio::runtime::Handle,
        listed: &HashSet<String>,
        claims: Vec<PathBuf>,
    ) {
        if let Some(records) = crate::torrentsleft::folder() {
            self.resume_deletes_in(rt, listed, claims, records, state_dir());
        }
    }

    fn resume_deletes_in(
        &self,
        rt: &tokio::runtime::Handle,
        listed: &HashSet<String>,
        claims: Vec<PathBuf>,
        records: PathBuf,
        data: Option<PathBuf>,
    ) {
        let mut left = crate::torrentsleft::left(&records);
        left.retain(|r| {
            let again = listed.iter().any(|h| h.eq_ignore_ascii_case(&r.spec.hash));
            if again {
                tracing::info!("torrents: a deleted torrent is on the list: its files stay");
                crate::torrentsleft::remove(&records, &r.spec.hash);
            }
            !again
        });
        // What each of them had: theirs too when its drive is away and it waits.
        let had: Vec<Vec<PathBuf>> = left.iter().map(|r| claimed(&r.spec, &r.dest)).collect();
        let stayed = Arc::new(StayedAtStart {
            left: Mutex::new((left.len(), Vec::new())),
        });
        for (n, r) in left.into_iter().enumerate() {
            let others = had.iter().enumerate().filter(|(m, _)| *m != n);
            let mut protected = claims.clone();
            protected.extend(others.flat_map(|(_, paths)| paths.iter().cloned()));
            let file =
                (data.as_ref()).map(|d| d.join("files").join(format!("{}.torrent", r.spec.hash)));
            self.start_delete(
                rt,
                DeleteRequest {
                    spec: r.spec.clone(),
                    dest: r.dest.clone(),
                    files: r.files,
                    protected: Box::new(move || protected),
                    name: r.name.clone(),
                    file,
                    data: data.clone(),
                    records: Some(records.clone()),
                    left: Some((r, stayed.clone())),
                },
            );
        }
    }

    /// Whether a torrent's delete isn't written down yet: the list is saved without its row only
    /// after that ([`crate::deleter::Deleter::recording`]).
    pub fn recording_deletes(&self) -> bool {
        (self.recording.lock().unwrap().values()).any(|r| r.since.elapsed() < RECORD_WAIT)
    }

    /// Wait for the deletes under way, for at most `wait` (MDM's end). True when none is left.
    pub fn finish_deletes(&self, wait: std::time::Duration) -> bool {
        let deleting = self.deleting.lock().unwrap();
        let left = self
            .deleted
            .wait_timeout_while(deleting, wait, |d| !d.is_empty());
        left.unwrap().0.is_empty()
    }

    /// What isn't written down yet is now, its files not looked at: the next start then deletes
    /// none of them, and says so ([`crate::deleter::Deleter::write_down`]).
    pub fn write_deletes_down(&self, wait: std::time::Duration) -> bool {
        if !self.unwritten_deletes() {
            return true;
        }
        let (host, (tx, rx)) = (self.clone(), mpsc::channel::<()>());
        let written = std::thread::Builder::new().spawn(move || {
            let _writing = host.writing.lock().unwrap();
            let recording = host.recording.lock().unwrap().clone();
            if let Some(dir) = crate::torrentsleft::folder() {
                for (hash, r) in recording.into_iter().filter(|(_, r)| !r.bare) {
                    write_record(&dir, &hash, r.record.as_ref());
                    if let Some(r) = host.recording.lock().unwrap().get_mut(&hash) {
                        r.bare = true;
                    }
                }
            }
            let _ = tx.send(());
        });
        let in_time = written.is_ok() && rx.recv_timeout(wait).is_ok();
        if !in_time {
            tracing::warn!("torrents: a delete under way wasn't written down in time");
        }
        in_time
    }

    /// Whether [`Host::write_deletes_down`] has something to write.
    pub fn unwritten_deletes(&self) -> bool {
        self.recording.lock().unwrap().values().any(|r| !r.bare)
    }

    /// The delete of `hash` written down in `dir`, its files as they are now.
    fn record_delete(&self, dir: &Path, hash: &str, file: Option<&Path>) -> Option<Record> {
        let mut record = self.recording.lock().unwrap().get(hash)?.record.clone();
        if let Some(r) = &mut record {
            r.note(payload(&r.spec, &r.dest, file));
        }
        let _writing = self.writing.lock().unwrap();
        write_record(dir, hash, record.as_ref());
        self.recording.lock().unwrap().remove(hash);
        record
    }

    fn start_delete(&self, rt: &tokio::runtime::Handle, request: DeleteRequest) {
        let DeleteRequest {
            spec,
            dest,
            files,
            protected,
            name,
            file,
            data,
            records,
            left,
        } = request;
        let claims = claimed(&spec, &dest);
        if records.is_some() && left.is_none() {
            let record = files.then(|| Record::new(spec.clone(), dest.clone(), name.clone()));
            (self.recording.lock().unwrap()).insert(
                spec.hash.clone(),
                Unrecorded {
                    since: std::time::Instant::now(),
                    record,
                    bare: false,
                },
            );
        }
        self.deleting
            .lock()
            .unwrap()
            .insert(spec.hash.clone(), claims);
        let host = self.clone();
        let rename_dir = data.as_ref().map(|p| p.join("session"));
        let (left, stayed) = left.unzip();
        rt.spawn(async move {
            // Written down before anything of it goes; or an earlier run's record, looked at.
            let mut broke = None;
            let (turn, record) = {
                let (host, records, file) = (host.clone(), records.clone(), file.clone());
                let hash = spec.hash.clone();
                tokio::task::spawn_blocking(move || {
                    let on = Turn::On(Vec::new());
                    match (records, left) {
                        (Some(dir), Some(mut r)) => {
                            let paths = payload(&r.spec, &r.dest, file.as_deref());
                            (r.turn(&dir, &paths), Some(r))
                        }
                        (Some(dir), None) => (on, host.record_delete(&dir, &hash, file.as_deref())),
                        (None, _) => (on, None),
                    }
                })
                .await
                .unwrap_or_else(|e| {
                    // It broke (MDM's own fault): nothing goes, and that is said. Ended with MDM:
                    // the next start's, by its record.
                    if e.is_panic() && stayed.is_none() {
                        broke = Some(e.to_string());
                        (Turn::On(Vec::new()), None)
                    } else {
                        (Turn::Away, None)
                    }
                })
            };
            let (files, changed, given_up) = match turn {
                Turn::On(changed) => (files, changed, false),
                Turn::GivenUp(there) => (false, Vec::new(), there),
                Turn::Away => {
                    tracing::info!("torrents: a deleted torrent's files can't be reached: a later start's");
                    host.deleting.lock().unwrap().remove(&spec.hash);
                    host.deleted.notify_all();
                    if let Some(s) = stayed {
                        s.through(None);
                    }
                    return;
                }
            };
            let stays = changed.clone();
            let protected: Protected = Box::new(move || {
                let mut paths = protected();
                paths.extend(stays);
                paths
            });
            let record = record.zip(records.clone());
            let result = async {
                if let Some(e) = broke {
                    host.recording.lock().unwrap().remove(&spec.hash);
                    return Err(e);
                }
                // The saved renames, read once, beside the window (a removal by a share limit
                // runs in its tick, #2738): its thread never reads a file.
                let _ = tokio::task::spawn_blocking(crate::torrent_rename::ensure_loaded).await;
                if let Some(owner) = &spec.ownership {
                    host.ownership_ready(owner).await?;
                }
                let session = host.cell.lock().await.clone();
                let data = data.ok_or_else(|| crate::i18n::t("no data folder").to_owned())?;
                forget_torrent(
                    session,
                    file,
                    spec.clone(),
                    dest,
                    files,
                    protected,
                    data,
                    record,
                )
                .await
            }
            .await;
            let (mut unsure, mut failed) = (false, None);
            match result {
                Ok(mut kept) => {
                    if let Some(dir) = rename_dir {
                        mdm_torrent::rename_plugin::remove_renamed_file(&dir, &spec.hash);
                    }
                    // Not sure they are what was deleted before MDM closed: said so.
                    kept.retain(|p| !changed.contains(p));
                    unsure = given_up || !changed.is_empty();
                    if !kept.is_empty() {
                        crate::dialogs::tell(
                            crate::i18n::mark("Delete"),
                            crate::i18n::fmt(
                                // i18n: said after Delete with files when some files stayed on the disk; {file} is the download's name; the files' paths follow it
                                crate::i18n::t("{file}: these files stayed on the disk, because MDM didn't create them or another download uses them:"),
                                &[("file", &crate::i18n::isolate(&name))],
                            ) + "\n\n"
                                + &file_list(kept.iter().map(|p| p.as_path())),
                        );
                    }
                }
                Err(error) => failed = Some(error),
            }
            if let Some(owner) = &spec.ownership {
                host.initializing.lock().unwrap().remove(&owner.token);
            }
            let failed = unsure.then(crate::deleter::kept_text).or(failed);
            let failed = failed.map(|error| crate::deleter::Failure { name, error });
            match (stayed, failed) {
                (Some(s), failed) => s.through(failed),
                (None, Some(f)) => {
                    if let Some(text) = crate::deleter::failures_text(&[f]) {
                        crate::dialogs::tell(crate::i18n::mark("Delete"), text);
                    }
                }
                (None, None) => {}
            }
            // Its files are gone, or were said to stay.
            if let Some(dir) = records {
                let hash = spec.hash.clone();
                let over = move || crate::torrentsleft::remove(&dir, &hash);
                let _ = tokio::task::spawn_blocking(over).await;
            }
            // Keep both the hash and its paths reserved until every old side effect is done.
            host.deleting.lock().unwrap().remove(&spec.hash);
            host.deleted.notify_all();
        });
    }
}

/// What a torrent claims on the disk: its files with a record of them, else its path.
fn claimed(spec: &TorrentSpec, dest: &Path) -> Vec<PathBuf> {
    (spec.ownership.as_ref()).map_or_else(|| vec![dest.to_owned()], |o| o.paths(&spec.folder, dest))
}

/// The files a torrent's delete may take: by its record, else (added before records) by its
/// .torrent, `file`. None when that doesn't read: nothing goes then.
fn payload(spec: &TorrentSpec, dest: &Path, file: Option<&Path>) -> Vec<PathBuf> {
    if spec.ownership.is_some() {
        return claimed(spec, dest);
    }
    let listed = (file.and_then(|f| mdm_torrent::read_file(f).ok()))
        .and_then(|bytes| mdm_torrent::files_from_bytes(&bytes).ok())
        .unwrap_or_default();
    let files: Vec<_> = listed.iter().filter(|f| !f.padding).collect();
    match files.len() {
        1 => vec![dest.to_owned()],
        _ => files.iter().map(|f| spec.folder.join(&f.path)).collect(),
    }
}

/// `record` written in `dir`; None: an older one of that torrent goes.
fn write_record(dir: &Path, hash: &str, record: Option<&Record>) {
    match record {
        // The files go all the same (a full disk is why they are deleted, maybe).
        Some(r) => {
            if let Err(e) = r.write(dir) {
                tracing::warn!("torrents: what is being deleted can't be written down ({e})");
            }
        }
        None => crate::torrentsleft::remove(dir, hash),
    }
}

#[allow(clippy::too_many_arguments)]
async fn forget_torrent(
    session: Option<Arc<Torrents>>,
    file: Option<PathBuf>,
    spec: TorrentSpec,
    dest: PathBuf,
    files: bool,
    protected: Protected,
    data: PathBuf,
    record: Option<(Record, PathBuf)>,
) -> Result<Vec<PathBuf>, String> {
    if let Some(t) = session {
        if t.has(&spec.hash)
            && let Err(e) = t.remove(&spec.hash, false).await
            && t.has(&spec.hash)
        {
            return Err(e.to_string());
        }
        t.clear_piece_map(&spec.hash).await;
    }
    // Nothing of this torrent may be opened by the engine on an old grant from now on.
    revoke_grant(&spec.hash);
    tokio::task::spawn_blocking(move || {
        let mut kept = Vec::new();
        if files {
            let protected = protected();
            let file = file.as_ref().ok_or_else(|| {
                crate::i18n::t("the .torrent file kept for it is gone").to_owned()
            })?;
            let bytes = mdm_torrent::read_file(file).map_err(|e| e.to_string())?;
            let meta =
                mdm_torrent::librqbit::torrent_from_bytes(&bytes).map_err(|e| e.to_string())?;
            if !meta.info_hash.as_string().eq_ignore_ascii_case(&spec.hash) {
                return Err(
                    // i18n: error when deleting a torrent: the .torrent file MDM kept is another torrent's
                    crate::i18n::t("The saved .torrent file does not match this download")
                        .to_owned(),
                );
            }
            let listed = mdm_torrent::files_from_bytes(&bytes).map_err(|e| e.to_string())?;
            let single = listed.iter().filter(|f| !f.padding).count() == 1;
            match spec.ownership.as_ref() {
                Some(owner) => {
                    owner
                        .validate(&bytes, &spec.hash)
                        .map_err(|e| e.to_string())?;
                    kept = owner
                        .delete(
                            &data,
                            &spec.folder,
                            &dest,
                            !spec.create_subfolder,
                            &protected,
                        )
                        .map_err(|e| e.to_string())?;
                }
                // Added before ownership records, one file: it goes as it always did, by
                // name, when it is a plain file inside the folder it was saved to and no
                // other download claims it.
                None if single => {
                    crate::torrent_ownership::delete_single_file(&spec.folder, &dest, &protected)
                        .map_err(|e| e.to_string())?;
                }
                // Added before ownership records, with the outer folder MDM made for it: its
                // files go as they always did, except what another download claims.
                None if spec.create_subfolder && spec.folder == dest => {
                    crate::torrent_ownership::delete_outer_folder(&bytes, &spec.folder, &protected)
                        .map_err(|e| e.to_string())?;
                }
                None => {
                    return Err(crate::i18n::t(
                        // i18n: error when deleting a torrent added by an older MDM that saved no record of its files: they stay on the disk
                        "The files were kept because this older download has no ownership record",
                    )
                    .to_owned());
                }
            }
        }
        // From here on only MDM's own records of it are left: a later start doesn't look for its
        // files without them.
        if let Some((mut record, dir)) = record.filter(|(r, _)| r.files) {
            record.files = false;
            write_record(&dir, &spec.hash, Some(&record));
        }
        // The parts of the pieces its unticked files shared: MDM's own, gone with it.
        let session_dir = data.join("session");
        if let Err(e) = mdm_torrent::authorized_storage::remove_parts(&session_dir, &spec.hash) {
            tracing::warn!("torrent {}: its parts files stayed: {e}", spec.hash);
        }
        let map = mdm_torrent::piece_map_file(&session_dir, &spec.hash);
        if let Err(e) = std::fs::remove_file(&map)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!("torrent {}: its piece map stayed: {e}", spec.hash);
        }
        // Keep the metadata and rename mapping if deletion failed, for recovery.
        if let Some(file) = file {
            match std::fs::remove_file(file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
                _ => {}
            }
        }
        if let Some(owner) = &spec.ownership {
            owner.forget(&data).map_err(|e| e.to_string())?;
        }
        Ok(kept)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// A torrent added before ownership records whose files MDM's own engine wrote: it has its
/// outer folder (the one MDM made for it) or is one file. What is at its paths is taken as
/// agreed to; a torrent saved straight in Save to (new in this version) never qualifies.
fn owns_what_is_there(
    spec: &TorrentSpec,
    owner: &crate::torrent_ownership::Ownership,
    dest: &Path,
) -> bool {
    spec.ownership.is_none()
        && (owner.files.len() == 1 || (spec.create_subfolder && spec.folder == dest))
}

/// Up to eight paths, one to a line, then how many more: for a question or a notice.
fn file_list<'a>(paths: impl ExactSizeIterator<Item = &'a Path>) -> String {
    let total = paths.len();
    let mut text = String::new();
    for path in paths.take(8) {
        text.push_str(&crate::i18n::isolate(&path.display().to_string()));
        text.push('\n');
    }
    if total > 8 {
        text.push_str(&crate::i18n::fmt(
            // i18n: number of additional files in a list of files
            &crate::i18n::tn(
                (total - 8) as u64,
                "And {n} other file.",
                "And {n} other files.",
            ),
            &[("n", &crate::i18n::integer((total - 8) as u64))],
        ));
    }
    text
}

/// A finished torrent to share again: its row, and what every row of the list claims (by row),
/// for the check before it is added.
pub struct ShareJob {
    pub id: u64,
    pub spec: TorrentSpec,
    pub dest: PathBuf,
    pub claims: Arc<Vec<(u64, Vec<PathBuf>)>>,
}

/// Whether one of the files ticked now (`files`) has its bytes in a parts file under `session`
/// (the torrents' session folder), or is kept in one by the running storage: it has no file
/// yet, and ticking it must make it.
fn chosen_with_parts(session: Option<&Path>, hash: &str, files: &[usize]) -> bool {
    session.is_some_and(|s| {
        files
            .iter()
            .any(|i| mdm_torrent::authorized_storage::has_parts(s, hash, *i))
    })
}

/// A rename on disk taken back (a later step failed).
async fn undo_disk(from: &Path, to: &Path) {
    let (f2, t2) = (from.to_owned(), to.to_owned());
    let _ = tokio::task::spawn_blocking(move || {
        if f2.symlink_metadata().is_err() && t2.symlink_metadata().is_ok() {
            let _ = crate::deferred_rename::rename_entry_io(&t2, &f2);
        }
    })
    .await;
}

/// Rename `from` to `to` (one name changed, in the same folder) on disk, never over anything
/// there; nothing at `from` (a file not made yet): nothing to do, as long as `to` is free. A
/// file another program holds is tried again for a moment.
fn rename_on_disk(from: &Path, to: &Path) -> Result<(), String> {
    let taken = || {
        crate::i18n::fmt(
            // i18n: Rename inside a torrent refused: something with the new name is already in its folder on the disk; {name} the new name
            crate::i18n::t("Something named {name} is already in the torrent's folder"),
            &[(
                "name",
                &crate::i18n::isolate(&to.file_name().unwrap_or_default().to_string_lossy()),
            )],
        )
    };
    if from.symlink_metadata().is_err() {
        return if to.symlink_metadata().is_ok() {
            Err(taken())
        } else {
            Ok(())
        };
    }
    let mut res = crate::deferred_rename::rename_entry_io(from, to);
    for _ in 1..6 {
        match &res {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {
                std::thread::sleep(std::time::Duration::from_millis(40));
                res = crate::deferred_rename::rename_entry_io(from, to);
            }
            _ => break,
        }
    }
    res.map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            taken()
        } else {
            crate::i18n::fmt(
                // i18n: Rename inside a torrent failed on the disk; {error} the system's reason
                crate::i18n::t("It couldn't be renamed on the disk: {error}"),
                &[("error", &e.to_string())],
            )
        }
    })
}

/// Why a rename inside a torrent is refused, in the interface language.
pub fn plan_error(e: &mdm_torrent::rename_plugin::PlanError) -> String {
    use mdm_torrent::rename_plugin::PlanError as P;
    match e {
        // i18n: tooltip on the disabled Rename box for a single-file torrent
        P::SingleFile => crate::i18n::t("A single-file torrent keeps its name").to_owned(),
        // i18n: Rename inside a torrent: the file or folder isn't in it (any more)
        P::NoSuchEntry => crate::i18n::t("This file isn't in the torrent").to_owned(),
        P::BadName(_) => crate::i18n::t(
            // i18n: Rename inside a torrent refused: the name typed can't be a file or folder name
            "This name can't be used: it is empty, holds a character such as / \\ : * ? \" < > |, or ends with a dot or a space",
        )
        .to_owned(),
        P::Taken(path) => crate::i18n::fmt(
            // i18n: Rename inside a torrent refused: another of its files or folders has this name already; {name} its path in the torrent
            crate::i18n::t("Another file or folder of this torrent is already named {name}"),
            &[("name", &crate::i18n::isolate(path))],
        ),
    }
}

/// The engine may not open a torrent's files on the grant it was given for another folder or
/// another time: used when MDM itself moves, renames or deletes them.
pub fn revoke_grant(hash: &str) {
    held().lock().unwrap().remove(hash);
    if let Some(data) = state_dir() {
        mdm_torrent::authorized_storage::forget(&data.join("session"), hash);
    }
}

/// The objects each torrent's files were last handed to the engine as (by file index): a
/// paused torrent keeps writing to those, so a resume can tell that a file was swapped.
type Held = Mutex<HashMap<String, Vec<(usize, crate::torrent_ownership::Identity)>>>;
fn held() -> &'static Held {
    static HELD: OnceLock<Held> = OnceLock::new();
    HELD.get_or_init(Default::default)
}

/// Check what is at the torrent's paths and hand the engine its files. `Ok(true)` when a
/// torrent already in the session still holds a different object than the one now at a path.
async fn prepare_storage(
    host: &Host,
    spec: &TorrentSpec,
    dest: &Path,
    protected: Vec<PathBuf>,
) -> Result<bool, String> {
    prepare_storage_as(host, spec, dest, protected, true, None).await
}

/// [`prepare_storage`]; `ask` false (nobody is there to answer: sharing at start) stops at the
/// first file that needs a question instead of asking it.
async fn prepare_storage_as(
    host: &Host,
    spec: &TorrentSpec,
    dest: &Path,
    protected: Vec<PathBuf>,
    ask: bool,
    cache: Option<Arc<crate::torrent_ownership::ClaimCache>>,
) -> Result<bool, String> {
    if let Some(owner) = &spec.ownership {
        host.ownership_ready(owner).await?;
    }
    // Files renamed inside it (#2738) are checked at their new paths: the saved renames read
    // once, off the window's thread.
    let _ = tokio::task::spawn_blocking(crate::torrent_rename::ensure_loaded).await;
    let data = state_dir().ok_or_else(|| crate::i18n::t("no data folder").to_owned())?;
    let path =
        torrent_file(&spec.hash).ok_or_else(|| crate::i18n::t("no data folder").to_owned())?;
    let bytes = tokio::task::spawn_blocking(move || mdm_torrent::read_file(&path)).await
        .map_err(|e| e.to_string())?.map_err(|_| crate::i18n::t(
            // i18n: starting an old torrent whose cached metadata was lost; re-adding can restore it without deleting data
            "The saved .torrent file is missing or unreadable. Add the torrent again to recover its metadata; keep its existing files.",
        ).to_owned())?;
    let owner = match &spec.ownership {
        Some(owner) => owner.clone(),
        None => crate::torrent_ownership::Ownership::recover(&bytes, &spec.hash)
            .map_err(|e| e.to_string())?,
    };
    owner
        .validate(&bytes, &spec.hash)
        .map_err(|e| e.to_string())?;
    let (scan_owner, scan_folder, scan_dest) =
        (owner.clone(), spec.folder.clone(), dest.to_owned());
    let collision = tokio::task::spawn_blocking(move || {
        crate::torrent_ownership::conflicts_cached(
            &scan_owner.paths(&scan_folder, &scan_dest),
            &protected,
            true,
            cache.as_deref(),
        )
    })
    .await
    .map_err(|e| e.to_string())?;
    if !collision.is_empty() {
        return Err(crate::i18n::t(
            // i18n: starting a torrent whose destination another listed download claims
            "Another download already claims this torrent's destination",
        )
        .to_owned());
    }
    // Added before ownership records, with the folder MDM made for it (or one file): what is
    // there, MDM's own engine wrote, so resuming or sharing it after an update asks nothing.
    if owns_what_is_there(spec, &owner, dest) {
        let (owner3, data3, folder3, dest3) = (
            owner.clone(),
            data.clone(),
            spec.folder.clone(),
            dest.to_owned(),
        );
        tokio::task::spawn_blocking(move || owner3.adopt_existing(&data3, &folder3, &dest3))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
    }
    let mut fresh = Vec::new();
    for _ in 0..3 {
        let (owner2, data2, folder2, dest2) = (
            owner.clone(),
            data.clone(),
            spec.folder.clone(),
            dest.to_owned(),
        );
        let wanted = spec.files.clone();
        // Nobody asked (`ask` false: sharing a finished torrent again): a file that is gone is
        // not made, or the engine would fetch it again unseen, under a row that says Complete
        // (#3308).
        let result = tokio::task::spawn_blocking(move || {
            owner2.prepare_as(&data2, &folder2, &dest2, fresh, wanted.as_deref(), ask)
        })
        .await
        .map_err(|e| e.to_string())?;
        match result {
            Ok(prepared) => {
                let (owner, folder, dest, ledger, wanted) = (
                    owner.clone(),
                    spec.folder.clone(),
                    dest.to_owned(),
                    data.clone(),
                    spec.files.clone(),
                );
                let now = crate::torrent_ownership::identities_of(&prepared);
                let swapped = held()
                    .lock()
                    .unwrap()
                    .insert(spec.hash.clone(), now.clone())
                    .is_some_and(|was| crate::torrent_ownership::swapped(&was, &now));
                let hash = spec.hash.clone();
                // A file the engine closed to stay within its budget of open files (or was
                // handed closed) is given again as at Start, and only if it is the very object
                // it was handed (`held`).
                let open_one: mdm_torrent::authorized_storage::OpenOne = {
                    let (owner, folder, dest, hash) = (
                        owner.clone(),
                        spec.folder.clone(),
                        dest.to_owned(),
                        spec.hash.clone(),
                    );
                    Arc::new(move |index| {
                        let want = held().lock().unwrap().get(&hash).and_then(|ids| {
                            ids.iter().find(|(i, _)| *i == index).map(|(_, id)| *id)
                        });
                        owner.open_one(&folder, &dest, index, want)
                    })
                };
                mdm_torrent::authorized_storage::authorize_lazily(
                    &data.join("session"),
                    &spec.hash,
                    &spec.folder,
                    prepared,
                    Arc::new(move || {
                        // A later init (re-added, restarted after an error) takes new handles:
                        // they are what the engine holds from then on. Files ticked since are
                        // prepared again before (`Act::Choose`), with a grant of their own.
                        // Shared without asking, it makes no file then either (paused while the
                        // connection was metered, a file deleted meanwhile).
                        let prepared = owner.prepare_as(
                            &ledger,
                            &folder,
                            &dest,
                            Vec::new(),
                            wanted.as_deref(),
                            ask,
                        )?;
                        held().lock().unwrap().insert(
                            hash.clone(),
                            crate::torrent_ownership::identities_of(&prepared),
                        );
                        Ok(prepared)
                    }),
                    open_one,
                );
                return Ok(swapped);
            }
            Err(error) => {
                let files =
                    crate::torrent_ownership::take_consent(error).map_err(|e| e.to_string())?;
                if !ask {
                    return Err(crate::i18n::t(
                        // i18n: the user refused write permission for existing files when starting a torrent
                        "The torrent was not started because permission to use existing files was declined.",
                    ).to_owned());
                }
                let mut text = crate::i18n::t(
                    // i18n: question before starting/resuming a torrent that would modify files MDM did not create; Yes authorizes writes, No leaves files unchanged
                    "MDM didn't create these files. Starting the torrent can resize them and replace their contents, including unticked files that share pieces. Use them for this torrent?",
                ).to_owned();
                text.push_str("\n\n");
                text.push_str(&file_list(files.iter().map(|f| f.path.as_path())));
                if !crate::dialogs::confirm(crate::i18n::mark("Use existing torrent files"), text)
                    .await
                {
                    return Err(crate::i18n::t(
                        // i18n: the user refused write permission for existing files when starting a torrent
                        "The torrent was not started because permission to use existing files was declined.",
                    ).to_owned());
                }
                fresh = files;
            }
        }
    }
    Err(crate::i18n::t(
        // i18n: files kept appearing while the user was confirming a torrent start; stop rather than repeat questions indefinitely
        "The destination keeps changing. Stop changes to its files and try starting the torrent again.",
    ).to_owned())
}

enum RunState {
    Starting,
    Ready(Arc<Torrents>),
    Failed(String),
}

/// Off-screen test runs only (MDM_OFFSCREEN): peers every torrent added tries first, from
/// MDM_LAB_PEERS (`127.0.0.1:6881,…`), the local test swarm (`crates/torrent/examples/swarm.rs`):
/// with no DHT, no local discovery and no incoming connections, a test copy finds it so.
pub(crate) fn lab_peers() -> Vec<std::net::SocketAddr> {
    if !crate::offscreen() {
        return Vec::new();
    }
    std::env::var("MDM_LAB_PEERS")
        .unwrap_or_default()
        .split(',')
        .filter_map(|a| a.trim().parse().ok())
        .collect()
}

/// A starting [`Run`] is in the session (added or resumed as `t`): Ready, and what was set
/// while it started handed to the engine. Under the limit's, the order's and the priorities'
/// locks, each taken before the state's as its setter does (`Run::set_speed_limit`,
/// `Run::set_order`, `Run::set_priorities`), so a change made meanwhile is either seen here or
/// applied there once it is Ready. librqbit keeps a torrent's limits only while the session
/// runs: set them each start.
fn become_ready(
    t: &Arc<Torrents>,
    hash: &str,
    state: &Mutex<RunState>,
    own: &Mutex<(Option<u64>, Option<u64>)>,
    order: &Mutex<mdm_torrent::PieceOrder>,
    priorities: &Mutex<Vec<u8>>,
) {
    let own = own.lock().unwrap();
    let order = order.lock().unwrap();
    let priorities = priorities.lock().unwrap();
    *state.lock().unwrap() = RunState::Ready(t.clone());
    let _ = t.set_torrent_limits(hash, own.0, own.1);
    // Added just now: still checking its files, no piece asked for yet.
    let _ = t.set_order(hash, *order);
    // Set before the add (or resume) too; a change since reaches the engine only now (#2738).
    t.set_priorities(hash, priorities.clone());
}

/// A running torrent download.
pub struct Run {
    state: Arc<Mutex<RunState>>,
    rt: tokio::runtime::Handle,
    hash: String,
    url: url::Url,
    stopped: Arc<Mutex<bool>>,
    /// What it does once finished (D-018, #2577).
    sharing: Sharing,
    /// Where it tells it finished waiting for "Keep sharing?" (`Host::waiting`).
    waiting: Arc<Mutex<Vec<String>>>,
    /// Where its files are (`TorrentSpec::folder`).
    folder: PathBuf,
    /// Its files' Mark-of-the-Web (#40): 0 not yet, 1 once librqbit created them, 2 finished.
    marked: Arc<std::sync::atomic::AtomicU8>,
    /// Its own limits, bytes/s, (download, upload): the download one from the Speed Limiter's
    /// "for one file" or the progress window, the upload one from the progress window
    /// (`TorrentSpec::upload_limit`). Set on the torrent once it is in the session, and again
    /// on each change.
    limit: Arc<Mutex<(Option<u64>, Option<u64>)>>,
    /// The order its pieces are downloaded in (`TorrentSpec::order`): set once it is in the
    /// session, and again on each change.
    order: Arc<Mutex<mdm_torrent::PieceOrder>>,
    /// Its files' priorities (`TorrentSpec::priorities`, #2738): handed to the session before
    /// it is added or resumed, and again on each change.
    priorities: Arc<Mutex<Vec<u8>>>,
    /// The torrents an action is busy with (`Host::act`): while this one is, it shows as
    /// checking, with the bytes last seen (`last`: done, total), not as gone or stopped.
    busy: Arc<Mutex<HashSet<String>>>,
    last: Mutex<(u64, Option<u64>)>,
    releasing: Arc<std::sync::atomic::AtomicBool>,
}

/// The origin a torrent's files are marked with: not one website, and never the magnet link
/// (its trackers), as Windows' guidance for an unknown source says (and qBittorrent does).
const TORRENT_ORIGIN: &str = "about:internet";

/// Mark `files` (padding left out) under `folder` as downloaded from the internet, as web
/// downloads are (Windows' zone, so SmartScreen and Office's Protected View check them; macOS'
/// quarantine; Linux's origin attribute, which nothing enforces). Every file of the torrent,
/// ticked or not: librqbit creates them all.
fn mark_files(folder: &Path, files: &[mdm_torrent::FileEntry]) {
    for f in files.iter().filter(|f| !f.padding) {
        let path = folder.join(&f.path);
        if !path.is_file() {
            continue;
        }
        crate::webmark::mark(&path, TORRENT_ORIGIN, None);
    }
}

/// What the progress window's torrent tabs show.
#[derive(Clone, PartialEq)]
pub struct Details {
    /// Each file (padding left out): its index in the torrent's list, its entry, chosen?,
    /// bytes there.
    pub files: Vec<(usize, mdm_torrent::FileEntry, bool, u64)>,
    pub piece_length: u32,
    pub peers: Vec<mdm_torrent::Peer>,
    /// Its web seeds (#2155), while it runs.
    pub web_seeds: Vec<mdm_torrent::WebSeed>,
    pub trackers: Vec<String>,
    pub pieces: Vec<bool>,
    pub stats: Option<mdm_torrent::Stats>,
}

impl Run {
    /// Start (or resume) `spec`'s torrent, at most `limit` bytes/s down for this torrent (and
    /// its own upload limit, `spec.upload_limit`).
    pub fn start(
        host: &Host,
        rt: &tokio::runtime::Handle,
        item: &crate::model::Item,
        known: HashSet<String>,
        limit: Option<u64>,
        sharing: Sharing,
        protected: Vec<PathBuf>,
    ) -> Run {
        let spec = item.torrent.as_ref().expect("torrent run has a spec");
        let (dest, url) = (item.dest.clone(), item.url.clone());
        let state = Arc::new(Mutex::new(RunState::Starting));
        let own = Arc::new(Mutex::new((limit, spec.upload_limit)));
        let order = Arc::new(Mutex::new(spec.order()));
        let priorities = Arc::new(Mutex::new(spec.priorities.clone()));
        let priorities2 = priorities.clone();
        let busy = host.busy.clone();
        let waiting = host.waiting.clone();
        let (out, host, spec2, own2) = (state.clone(), host.clone(), spec.clone(), own.clone());
        let order2 = order.clone();
        rt.spawn(async move {
            let res = async {
                let swapped = prepare_storage(&host, &spec2, &dest, protected).await?;
                let t = host.session(known).await?;
                // Its files' priorities before it asks any peer for a piece: the add below
                // hands them to the engine, a resume finds them set.
                t.set_priorities(&spec2.hash, priorities2.lock().unwrap().clone());
                if swapped {
                    if t.has(&spec2.hash) {
                        // A file was replaced while it was stopped: the engine still writes to
                        // the old one. Take it out of the session, and add it again below on the
                        // handles just checked.
                        t.remove(&spec2.hash, false)
                            .await
                            .map_err(|e| crate::errors::torrent(&e))?;
                    } else {
                        t.clear_piece_map(&spec2.hash).await;
                    }
                }
                if t.has(&spec2.hash) {
                    // Its order before it asks any peer for a piece.
                    let _ = t.set_order(&spec2.hash, *order2.lock().unwrap());
                    t.resume(&spec2.hash)
                        .await
                        .map_err(|e| crate::errors::torrent(&e))?;
                } else {
                    let bytes = read_kept(&spec2.hash).await?;
                    t.add(
                        &bytes,
                        &spec2.folder,
                        spec2.files.clone(),
                        lab_peers(),
                        false,
                    )
                    .await
                    .map_err(|e| {
                        // Not added: nothing will take the handles it was given.
                        revoke_grant(&spec2.hash);
                        crate::errors::torrent(&e)
                    })?;
                }
                Ok::<_, String>(t)
            }
            .await;
            match res {
                Ok(t) => become_ready(&t, &spec2.hash, &out, &own2, &order2, &priorities2),
                Err(e) => *out.lock().unwrap() = RunState::Failed(e),
            }
        });
        Run {
            state,
            rt: rt.clone(),
            hash: spec.hash.clone(),
            url,
            stopped: Arc::new(Mutex::new(false)),
            sharing,
            waiting,
            folder: spec.folder.clone(),
            marked: Arc::new(std::sync::atomic::AtomicU8::new(0)),
            limit: own,
            order,
            priorities,
            busy,
            last: Mutex::new((0, None)),
            releasing: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    /// Mark its files once librqbit has created them (it leaves Checking) and again once it
    /// finishes, off the window's thread (reading which files it has waits on librqbit too).
    fn mark_when(&self, t: &Arc<Torrents>, phase: Phase) {
        use std::sync::atomic::Ordering;
        // Paused: perhaps never started, its files not created yet.
        let step = match phase {
            Phase::Downloading => 1,
            Phase::Finished => 2,
            Phase::Checking | Phase::Paused | Phase::Error => return,
        };
        if self.marked.fetch_max(step, Ordering::SeqCst) >= step {
            return;
        }
        let (t, hash, folder) = (t.clone(), self.hash.clone(), self.folder.clone());
        self.rt.spawn_blocking(move || {
            if let Some((files, _, _)) = t.files(&hash) {
                mark_files(&folder, &files);
            }
        });
    }

    fn session(&self) -> Option<Arc<Torrents>> {
        match &*self.state.lock().unwrap() {
            RunState::Ready(t) => Some(t.clone()),
            _ => None,
        }
    }

    /// What the list shows. On the window's thread: the session's numbers as last read
    /// (`Torrents::seen`), never waiting on librqbit (#693).
    pub fn snapshot(&self) -> Snapshot {
        let mut s = Snapshot {
            state: State::Probing,
            url: self.url.clone(),
            file: None,
            size: None,
            downloaded: 0,
            resumable: Some(true),
            segments: Vec::new(),
            connections: Vec::new(),
            error: None,
            failure: None,
            events: Vec::new(),
            // A torrent has peers, not one server (#140).
            server: None,
            at_service: None,
            finishing: None,
            kept: None,
            checksum_warning: None,
            mirrors: Vec::new(),
        };
        if *self.stopped.lock().unwrap() {
            s.state = State::Cancelled;
            if let Some(st) = self.session().and_then(|t| t.seen(&self.hash)) {
                s.downloaded = st.done;
                s.size = Some(st.total);
            }
            return s;
        }
        if self.busy.lock().unwrap().contains(&self.hash) {
            s.state = State::Verifying;
            (s.downloaded, s.size) = *self.last.lock().unwrap();
            return s;
        }
        let t = match &*self.state.lock().unwrap() {
            RunState::Starting => return s,
            RunState::Failed(e) => {
                s.state = State::Failed;
                s.error = Some(e.clone());
                return s;
            }
            RunState::Ready(t) => t.clone(),
        };
        let Some(st) = t.seen(&self.hash) else {
            let (done, size) = *self.last.lock().unwrap();
            if size.is_some_and(|total| total > 0 && done >= total) {
                s.state = State::Done;
                s.downloaded = done;
                s.size = size;
                return s;
            }
            s.state = State::Failed;
            // i18n: an error: the torrent is gone from the torrent session
            s.error = Some(crate::i18n::t("the torrent is no longer there").into());
            return s;
        };
        s.downloaded = st.done;
        s.size = Some(st.total);
        *self.last.lock().unwrap() = (st.done, s.size);
        s.state = match st.phase {
            Phase::Checking => State::Verifying,
            Phase::Downloading => State::Downloading,
            Phase::Finished => State::Done,
            Phase::Paused => State::Cancelled,
            Phase::Error => State::Failed,
        };
        s.error = st.error;
        self.mark_when(&t, st.phase);
        // Done: it goes on sharing when the person said yes (D-018 as changed in #2577: on,
        // with guard rails), stops when they said no, and, never asked yet, waits paused, not
        // shared, for the answer.
        if s.state == State::Done {
            match self.sharing {
                Sharing::Keep => {}
                Sharing::Stop => self.release_in_background(&t),
                Sharing::Ask => self.hold_for_answer(&t),
            }
        }
        s
    }

    /// Paused in the session (not released: Yes shares it at once), and told to the app once.
    fn hold_for_answer(&self, t: &Arc<Torrents>) {
        if self
            .releasing
            .swap(true, std::sync::atomic::Ordering::AcqRel)
        {
            return;
        }
        self.waiting.lock().unwrap().push(self.hash.clone());
        self.pause_in_background(t);
    }

    fn pause_in_background(&self, t: &Arc<Torrents>) {
        let (t, hash) = (t.clone(), self.hash.clone());
        self.rt.spawn(async move {
            let _ = t.pause(&hash).await;
        });
    }

    fn release_in_background(&self, t: &Arc<Torrents>) {
        if self
            .releasing
            .swap(true, std::sync::atomic::Ordering::AcqRel)
        {
            return;
        }
        let (t, hash) = (t.clone(), self.hash.clone());
        self.rt.spawn(async move {
            let _ = t.release(&hash).await;
        });
    }

    /// Stop: a completed run leaves the session; an incomplete one pauses to resume later.
    pub fn cancel(&self) {
        *self.stopped.lock().unwrap() = true;
        if let Some(t) = self.session() {
            if t.seen(&self.hash)
                .is_some_and(|s| s.phase == Phase::Finished)
            {
                self.release_in_background(&t);
            } else {
                self.pause_in_background(&t);
            }
        }
    }

    /// This torrent's own download limit (#39: not every torrent's): now if it is in the
    /// session, else once it is.
    pub fn set_speed_limit(&self, rate: Option<u64>) {
        let mut own = self.limit.lock().unwrap();
        own.0 = rate;
        if let Some(t) = self.session() {
            let _ = t.set_torrent_limits(&self.hash, own.0, own.1);
        }
    }

    pub fn speed_limit(&self) -> Option<u64> {
        self.limit.lock().unwrap().0
    }

    /// The order its pieces are downloaded in (#39): now if it is in the session, else once it
    /// is.
    pub fn set_order(&self, order: mdm_torrent::PieceOrder) {
        let mut own = self.order.lock().unwrap();
        *own = order;
        if let Some(t) = self.session() {
            let _ = t.set_order(&self.hash, order);
        }
    }

    /// Its files' priorities (#2738): now if it is in the session, else once it is.
    pub fn set_priorities(&self, levels: Vec<u8>) {
        let mut own = self.priorities.lock().unwrap();
        own.clone_from(&levels);
        if let Some(t) = self.session() {
            t.set_priorities(&self.hash, levels);
        }
    }

    /// This torrent's own upload limit: now if it is in the session, else once it is.
    pub fn set_upload_limit(&self, rate: Option<u64>) {
        let mut own = self.limit.lock().unwrap();
        own.1 = rate;
        if let Some(t) = self.session() {
            let _ = t.set_torrent_limits(&self.hash, own.0, own.1);
        }
    }

    /// Bytes received from peers since it last started (for the global cap, which HTTP
    /// downloads share with torrents); None until it is in the session.
    pub fn fetched(&self) -> Option<u64> {
        let t = self.session()?;
        t.seen(&self.hash).map(|s| s.fetched)
    }

    pub fn details(&self) -> Details {
        self.session()
            .and_then(|t| details_of(&t, &self.hash))
            .unwrap_or(Details {
                files: Vec::new(),
                piece_length: 0,
                peers: Vec::new(),
                web_seeds: Vec::new(),
                trackers: Vec::new(),
                pieces: Vec::new(),
                stats: None,
            })
    }
}

/// A peer's program as its torrent's Peers tab shows it, said encrypted when its connection is
/// (#2654); the desktop's and the phone's.
pub fn peer_client_text(q: &mdm_torrent::Peer) -> String {
    let client = q.client.as_deref().unwrap_or("");
    match (q.encrypted, client.is_empty()) {
        (false, _) => client.to_owned(),
        // i18n: a torrent's Peers tab: the connection to this peer is encrypted (its program unknown)
        (true, true) => crate::i18n::t("Encrypted").to_owned(),
        (true, false) => crate::i18n::fmt(
            // i18n: a torrent's Peers tab: {client} = the peer's torrent program (e.g. qBittorrent 5.0), and the connection to it is encrypted
            crate::i18n::t("{client}, encrypted"),
            &[("client", client)],
        ),
    }
}

/// A torrent's Peers tab's Encrypted column (#2654): Yes, or nothing for a plain connection.
pub fn encrypted_text(encrypted: bool) -> &'static str {
    if encrypted {
        // i18n: a torrent's Peers tab, the Encrypted column: the connection to this peer is encrypted
        crate::i18n::t("Yes")
    } else {
        ""
    }
}

/// What a web seed (#2155) is doing, for its row in a torrent's Peers tab (where a peer's
/// program is): in use, fetching now, or dropped (a piece that failed its check, a server that
/// kept failing).
pub fn web_seed_text(w: &mdm_torrent::WebSeed) -> &'static str {
    if w.error.is_some() {
        // i18n: a torrent's Peers tab: a web seed (a web server with the torrent's files) MDM stopped using: it sent bad data or kept failing
        crate::i18n::t("Web seed, dropped")
    } else if w.busy {
        // i18n: a torrent's Peers tab: a web seed (a web server with the torrent's files) a piece is being downloaded from now
        crate::i18n::t("Web seed, downloading")
    } else {
        // i18n: a torrent's Peers tab: a web seed (a web server with the torrent's files) the torrent uses
        crate::i18n::t("Web seed")
    }
}

/// What the progress window's torrent tabs show for `hash`, from the session: a `Run`'s
/// torrent, or a finished one still shared without a `Run` (None: not in the session). As last
/// read: the window's thread never waits on librqbit (#693).
pub fn details_of(t: &Torrents, hash: &str) -> Option<Details> {
    let stats = t.seen(hash)?;
    let done = stats.file_done.clone();
    let (entries, chosen, piece_length) = t.seen_files(hash).unwrap_or_default();
    let swarm = t.seen_swarm(hash);
    Some(Details {
        files: entries
            .into_iter()
            .enumerate()
            .filter(|(_, f)| !f.padding)
            .map(|(i, f)| {
                let on = chosen.as_ref().is_none_or(|c| c.contains(&i));
                (i, f, on, done.get(i).copied().unwrap_or(0))
            })
            .collect(),
        piece_length,
        peers: swarm.peers,
        web_seeds: swarm.web_seeds,
        trackers: swarm.trackers,
        pieces: swarm.pieces,
        stats: Some(stats),
    })
}

/// A torrent the session doesn't hold (finished and not shared, or stopped; #2477, #2800):
/// what its kept .torrent file says, and what its piece map says is there (each file's bytes,
/// the pieces), as the session would. Without a piece map, a `complete` one's chosen files are
/// whole. No peers or live numbers: those are the session's. None when the file is gone or isn't
/// this torrent. Reads the disk: off the window's thread ([`kept_details_soon`]).
pub fn kept_details(spec: &TorrentSpec, complete: bool) -> Option<Details> {
    let bytes = mdm_torrent::read_file(&torrent_file(&spec.hash)?).ok()?;
    let map = state_dir()
        .map(|d| mdm_torrent::piece_map_file(&d.join("session"), &spec.hash))
        .and_then(|m| std::fs::read(m).ok());
    kept_details_from(spec, &bytes, map.as_deref(), complete)
}

fn kept_details_from(
    spec: &TorrentSpec,
    bytes: &[u8],
    map: Option<&[u8]>,
    complete: bool,
) -> Option<Details> {
    let meta = mdm_torrent::librqbit::torrent_from_bytes(bytes).ok()?;
    if !meta.info_hash.as_string().eq_ignore_ascii_case(&spec.hash) {
        return None;
    }
    let piece_length = meta.info.data.piece_length;
    let entries = mdm_torrent::files_from_bytes(bytes).ok()?;
    // Each file's bytes as the piece map has them (padding files included, as listed).
    let mapped = map.and_then(|m| mdm_torrent::file_done_from_map(bytes, m));
    let total: u64 = entries.iter().map(|f| f.size).sum();
    let pieces = match map {
        Some(m) if mapped.is_some() && piece_length > 0 => (0..total
            .div_ceil(u64::from(piece_length)))
            .map(|p| m[(p / 8) as usize] & (0x80 >> (p % 8)) != 0)
            .collect(),
        _ => Vec::new(),
    };
    Some(Details {
        files: entries
            .into_iter()
            .enumerate()
            .filter(|(_, f)| !f.padding)
            .map(|(i, f)| {
                let on = spec.files.as_ref().is_none_or(|c| c.contains(&i));
                let done = match &mapped {
                    Some(m) => m.get(i).copied().unwrap_or(0).min(f.size),
                    None if complete && on => f.size,
                    None => 0,
                };
                (i, f, on, done)
            })
            .collect(),
        piece_length,
        peers: Vec::new(),
        web_seeds: Vec::new(),
        trackers: mdm_torrent::trackers::listed(bytes),
        pieces,
        stats: None,
    })
}

/// What a torrent window asks [`kept_details`] for: its hash, its chosen files, finished.
pub type KeptKey = (String, Option<Vec<usize>>, bool);
/// [`kept_details`]'s answers for one torrent window (the progress window's, the phone's page).
pub type KeptDetails = crate::launch::Asked<KeptKey, Option<Details>>;

/// A torrent window's [`kept_details`], read off the window's thread (#743) and again when its
/// files or its standing change (or after 5 s): the last answer meanwhile, None before the first.
pub fn kept_details_soon(
    asked: &KeptDetails,
    spec: &TorrentSpec,
    complete: bool,
    ctx: &egui::Context,
) -> Option<Details> {
    let key = (spec.hash.clone(), spec.files.clone(), complete);
    let spec = spec.clone();
    asked
        .get_or_last(
            &key,
            std::time::Duration::from_secs(5),
            std::time::Duration::ZERO,
            Some(ctx),
            move |_| kept_details(&spec, complete),
        )
        .flatten()
}

/// What a torrent's window shows (the progress window's tabs, the phone's torrent page): its
/// run's numbers; else, finished and still shared, the session's; else, out of the session
/// (finished and not shared, or stopped, #2800), what its kept files say ([`kept_details_soon`]).
pub fn window_details(
    item: &crate::model::Item,
    host: Option<&Host>,
    kept: &KeptDetails,
    ctx: &egui::Context,
) -> Option<Details> {
    if let Some(crate::model::Job::Torrent(run)) = item.live.as_ref().map(|l| &*l.dl) {
        return Some(run.details());
    }
    let spec = item.torrent.as_ref()?;
    host.and_then(Host::get)
        .and_then(|t| details_of(&t, &spec.hash))
        .or_else(|| {
            item.live.is_none().then(|| {
                let complete = item.status == crate::model::Status::Complete;
                kept_details_soon(kept, spec, complete, ctx)
            })?
        })
}

/// A magnet link for a torrent (what the list shows as its address).
pub fn magnet_url(hash: &str, name: &str) -> url::Url {
    let mut u = url::Url::parse(&format!("magnet:?xt=urn:btih:{hash}")).expect("valid magnet");
    u.query_pairs_mut().append_pair("dn", name);
    u
}

/// The query key that marks a row saved without an outer folder. An older MDM keeps a row's
/// address as it is but drops the fields it does not know (`create_subfolder`, `ownership`),
/// so this is what lets this one see, when it reads the row back, that its folder is the
/// shared Save to folder and not a folder of the torrent's own.
const DIRECT_MARK: &str = "x.mdm";

/// A magnet link for a torrent saved straight in Save to (see [`DIRECT_MARK`]).
pub fn direct_magnet_url(hash: &str, name: &str) -> url::Url {
    let mut u = magnet_url(hash, name);
    mark_direct(&mut u);
    u
}

pub fn mark_direct(url: &mut url::Url) {
    if url.scheme() == "magnet" && !url_marks_direct(url) {
        url.query_pairs_mut().append_pair(DIRECT_MARK, "direct");
    }
}

/// Whether a row's address says it was saved straight in Save to.
pub fn url_marks_direct(url: &url::Url) -> bool {
    url.scheme() == "magnet"
        && url
            .query_pairs()
            .any(|(k, v)| k == DIRECT_MARK && v == "direct")
}

/// The file the list row stands for: the torrent's folder, or its one file.
pub fn dest_for(
    meta: &mdm_torrent::Meta,
    dir: &Path,
    files: Option<&[usize]>,
    create_subfolder: bool,
) -> PathBuf {
    let folder = meta.folder_in_with_subfolder(dir, create_subfolder);
    let chosen: Vec<&mdm_torrent::FileEntry> = meta
        .files
        .iter()
        .enumerate()
        .filter(|(i, f)| !f.padding && files.is_none_or(|c| c.contains(i)))
        .map(|(_, f)| f)
        .collect();
    match chosen.as_slice() {
        [one] if meta.files.iter().filter(|f| !f.padding).count() == 1 => folder.join(&one.path),
        _ => folder,
    }
}

/// A torrent through a debrid account (#44): the files ticked in Add torrent, `files` (indexes
/// into `meta.files`), as the service is given them: their paths in the torrent, `/`-separated,
/// padding files left out (None: all of them); and their total size.
pub fn remote_choice(
    meta: &mdm_torrent::Meta,
    files: Option<&[usize]>,
) -> (Option<Vec<String>>, u64) {
    let ticked: Vec<&mdm_torrent::FileEntry> = meta
        .files
        .iter()
        .enumerate()
        .filter(|(i, f)| !f.padding && files.is_none_or(|c| c.contains(i)))
        .map(|(_, f)| f)
        .collect();
    let size = ticked.iter().map(|f| f.size).sum();
    if ticked.len() == meta.files.iter().filter(|f| !f.padding).count() {
        return (None, size);
    }
    let paths = ticked
        .iter()
        .map(|f| {
            f.path
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/")
        })
        .collect();
    (Some(paths), size)
}

#[cfg(test)]
mod tests {
    #[test]
    fn saving_a_torrent_file_copies_the_kept_one() {
        let tmp = tempfile::tempdir().unwrap();
        let kept = tmp.path().join("kept.torrent");
        std::fs::write(&kept, b"d4:infod4:name1:aee").unwrap();
        let to = tmp.path().join("chosen.torrent");
        super::copy_kept(&kept, &to).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"d4:infod4:name1:aee");
        // The kept file chosen as the target stays whole.
        super::copy_kept(&kept, &kept).unwrap();
        assert_eq!(std::fs::read(&kept).unwrap(), b"d4:infod4:name1:aee");
        // A folder that isn't there: an error to show, nothing made.
        let gone = tmp.path().join("no-such-folder").join("x.torrent");
        assert!(super::copy_kept(&kept, &gone).is_err());
        assert!(!gone.exists());
    }

    #[test]
    fn a_saved_torrent_file_is_named_after_the_torrent() {
        use super::torrent_file_name as name;
        assert_eq!(name("Open Movie Night"), "Open Movie Night.torrent");
        assert_eq!(name("clip.mkv"), "clip.mkv.torrent");
        assert_eq!(name("set.torrent"), "set.torrent");
        assert!(!name("a/b\\c:d").contains(['/', '\\', ':']));
        assert_eq!(name(""), "download.torrent");
    }

    use super::*;

    /// A session started before the clock's first `set_config` (a magnet link Windows started
    /// MDM for, handled at the first frame) takes Torrent settings, not the engine's defaults:
    /// the DHT switched off stays off, and so do local discovery, UPnP and incoming connections.
    #[test]
    fn the_first_session_takes_torrent_settings_not_the_engines_defaults() {
        let mut s = crate::settings::Settings {
            torrent_dht: false,
            torrent_lsd: false,
            torrent_upnp: false,
            torrent_incoming: false,
            ..Default::default()
        };
        let dir = tempfile::tempdir().unwrap();
        let host = Host::new(s.torrent_config(dir.path().to_owned()));
        let wanted = host.wanted.lock().unwrap().clone().unwrap();
        assert_eq!(
            (wanted.dht, wanted.lsd, wanted.upnp, wanted.listen),
            (false, false, false, false)
        );
        assert!(wanted.require_authorization, "as set_config gives it");
        // Torrent settings that can't be met (the proxy asked, none set): none, so no session
        // starts around the proxy either.
        s.torrent_proxy = true;
        let host = Host::new(s.torrent_config(dir.path().to_owned()));
        assert!(host.wanted.lock().unwrap().is_none());
    }

    #[test]
    fn a_debrid_torrent_is_given_the_ticked_files_paths_and_size() {
        let file = |p: &str, size, padding| mdm_torrent::FileEntry {
            path: p.split('/').collect(),
            size,
            padding,
        };
        let meta = mdm_torrent::Meta {
            name: "Lab Show".into(),
            info_hash: "h".into(),
            files: vec![
                file("video.mkv", 2 << 20, false),
                file(".pad/100", 100, true),
                file("extras/notes.txt", 64 << 10, false),
            ],
            piece_length: 1 << 18,
            torrent: Vec::new(),
            peers: Vec::new(),
        };
        // All ticked (or the dialog's None): all, and no padding in the size.
        assert_eq!(remote_choice(&meta, None), (None, (2 << 20) + (64 << 10)));
        assert_eq!(
            remote_choice(&meta, Some(&[0, 2])),
            (None, (2 << 20) + (64 << 10))
        );
        assert_eq!(
            remote_choice(&meta, Some(&[2])),
            (Some(vec!["extras/notes.txt".to_owned()]), 64 << 10)
        );
        // A padding file's index never counts.
        assert_eq!(
            remote_choice(&meta, Some(&[0, 1])),
            (Some(vec!["video.mkv".to_owned()]), 2 << 20)
        );
    }

    /// #1776: the public list on a torrent's kept bytes, for one being added and one already in
    /// the list alike: after its own trackers, the info hash the same, refused trackers left out;
    /// a private one never; a torrent that has them all, as it was. A spec saved before it reads
    /// as having no list yet.
    #[test]
    fn the_public_list_goes_to_public_torrents_only() {
        let info = |private: bool| {
            format!(
                "d6:lengthi5e4:name1:a12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaa{}e",
                if private { "7:privatei1e" } else { "" }
            )
        };
        let torrent = |private: bool| {
            let own = "http://own.example/announce";
            format!("d8:announce{}:{own}4:info{}e", own.len(), info(private)).into_bytes()
        };
        let list: Vec<String> = [
            "udp://tracker.opentrackr.org:1337/announce",
            "https://tracker.example.org/announce",
            "http://192.168.1.1/announce",
        ]
        .map(String::from)
        .to_vec();
        let hash = |t: &[u8]| {
            mdm_torrent::librqbit::torrent_from_bytes(t)
                .unwrap()
                .info_hash
        };
        let public = torrent(false);
        let (with, added) = with_public_list(&public, &list).unwrap();
        assert_eq!(added, 2);
        assert_eq!(
            mdm_torrent::trackers::listed(&with),
            [
                "http://own.example/announce",
                "udp://tracker.opentrackr.org:1337/announce",
                "https://tracker.example.org/announce"
            ]
        );
        assert_eq!(hash(&with), hash(&public));
        // Again (at the next start, or the same list fetched again): nothing new.
        assert_eq!(with_public_list(&with, &list), Some((with.clone(), 0)));
        // A newer list: only its new tracker.
        let mut newer = list.clone();
        newer.push("udp://tracker.new.example.org:6969/announce".into());
        let (again, added) = with_public_list(&with, &newer).unwrap();
        assert_eq!(added, 1);
        assert_eq!(hash(&again), hash(&public));
        // Private: never.
        assert_eq!(with_public_list(&torrent(true), &list), None);
        assert_eq!(with_public_list(b"not a torrent", &list), None);
        // User's own trackers (#1959): public only, ordered own -> extra -> public, deduped.
        let extra = [
            "https://own-extra.example/announce".to_owned(),
            "https://tracker.example.org/announce".to_owned(),
            "http://127.0.0.1:6969/announce".to_owned(),
        ];
        let (with_own, n_own) = with_extra_trackers(&public, &extra).unwrap();
        assert_eq!(n_own, 2);
        let (with_both, n_pub) = with_public_list(&with_own, &list).unwrap();
        assert_eq!(n_pub, 1);
        assert_eq!(
            mdm_torrent::trackers::listed(&with_both),
            [
                "http://own.example/announce",
                "https://own-extra.example/announce",
                "https://tracker.example.org/announce",
                "udp://tracker.opentrackr.org:1337/announce",
            ]
        );
        assert_eq!(hash(&with_both), hash(&public));
        assert_eq!(with_extra_trackers(&torrent(true), &extra), None);
        assert_eq!(with_extra_trackers(b"not a torrent", &extra), None);
        // A spec saved before #1776 has no list yet.
        let mut saved = serde_json::to_value(a_spec()).unwrap();
        saved.as_object_mut().unwrap().remove("public_list");
        let read: TorrentSpec = serde_json::from_value(saved).unwrap();
        assert_eq!(read.public_list, 0);
    }

    fn a_spec() -> TorrentSpec {
        TorrentSpec {
            ownership: None,
            hash: "h".into(),
            files: None,
            folder: "f".into(),
            create_subfolder: true,
            uploaded: 0,
            seeded_secs: 0,
            peers: 0,
            up_speed: 0.0,
            upload_limit: None,
            in_order: false,
            ends_first: true,
            public_list: 0,
            share: None,
            idle_secs: 0,
            other_seeds: 0,
            priorities: Vec::new(),
        }
    }

    /// #2738: priorities set while a torrent starts (its start read them before the add, and
    /// it isn't Ready yet) reach the engine once it is in the session, not at the next change
    /// or start; once Ready, a change reaches it at once.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn priorities_set_while_it_starts_reach_the_engine() {
        use mdm_torrent::librqbit;
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("a.bin"), b"abc").unwrap();
        std::fs::write(source.join("b.bin"), b"defg").unwrap();
        let spawner = librqbit::spawn_utils::BlockingSpawner::new(1);
        let made = librqbit::create_torrent(
            &source,
            librqbit::CreateTorrentOptions {
                name: Some("Set"),
                trackers: Vec::new(),
                piece_length: Some(16384),
            },
            &spawner,
        )
        .await
        .unwrap();
        let bytes = made.as_bytes().unwrap().to_vec();
        let session = Arc::new(
            Torrents::start(Config {
                offline: true,
                dht: false,
                require_authorization: false,
                ..Config::new(tmp.path().join("session"))
            })
            .await
            .unwrap(),
        );
        let hash = session
            .add(&bytes, &tmp.path().join("out"), None, Vec::new(), true)
            .await
            .unwrap();
        // A run being started, with the priorities its start read before the add: none.
        let run = Run {
            state: Arc::new(Mutex::new(RunState::Starting)),
            rt: tokio::runtime::Handle::current(),
            hash: hash.clone(),
            url: magnet_url(&hash, "Set"),
            stopped: Arc::new(Mutex::new(false)),
            sharing: Sharing::Stop,
            waiting: Arc::default(),
            folder: tmp.path().join("out"),
            marked: Arc::default(),
            limit: Arc::new(Mutex::new((None, None))),
            order: Arc::new(Mutex::new(mdm_torrent::PieceOrder::RarestFirst)),
            priorities: Arc::new(Mutex::new(Vec::new())),
            busy: Arc::default(),
            last: Mutex::new((0, None)),
            releasing: Arc::default(),
        };
        session.set_priorities(&hash, run.priorities.lock().unwrap().clone());
        // Set (Maximum on the second file) while it starts: kept with the run only.
        run.set_priorities(vec![0, 2]);
        assert!(session.priorities(&hash).is_empty(), "not Ready yet");
        // In the session now: the engine has what was set meanwhile.
        become_ready(
            &session,
            &hash,
            &run.state,
            &run.limit,
            &run.order,
            &run.priorities,
        );
        assert_eq!(session.priorities(&hash), [0, 2]);
        // Ready: a change reaches the engine at once.
        run.set_priorities(vec![1]);
        assert_eq!(session.priorities(&hash), [1]);
        session.stop().await;
    }

    /// A torrent of one 12 MB file in 4 MB pieces, a copy on 127.0.0.1 that has it all, and a
    /// session without it: what the speed's tests download over (#3670).
    struct Pair {
        tmp: tempfile::TempDir,
        bytes: Vec<u8>,
        hash: String,
        seeder: Arc<Torrents>,
        session: Arc<Torrents>,
    }

    const PIECE: u64 = 4 << 20;
    /// How fast it comes: a piece takes 8 s, longer than the 5 s without a byte after which a
    /// speed is 0.
    const PACE: u64 = 512 << 10;

    impl Pair {
        async fn new() -> Pair {
            use mdm_torrent::librqbit;
            let tmp = tempfile::tempdir().unwrap();
            let source = tmp.path().join("source");
            std::fs::create_dir_all(&source).unwrap();
            let data: Vec<u8> = (0..3 * PIECE / 4)
                .flat_map(|i| (i as u32).wrapping_mul(2_654_435_761).to_le_bytes())
                .collect();
            std::fs::write(source.join("a.bin"), data).unwrap();
            let spawner = librqbit::spawn_utils::BlockingSpawner::new(1);
            let options = librqbit::CreateTorrentOptions {
                name: Some("Set"),
                trackers: Vec::new(),
                piece_length: Some(PIECE as u32),
            };
            let made = librqbit::create_torrent(&source, options, &spawner)
                .await
                .unwrap();
            let bytes = made.as_bytes().unwrap().to_vec();
            let start = async |name: &str| {
                let config = Config {
                    offline: true,
                    dht: false,
                    require_authorization: false,
                    ..Config::new(tmp.path().join(name))
                };
                Arc::new(Torrents::start(config).await.unwrap())
            };
            let (seeder, session) = (start("seeder").await, start("session").await);
            let hash = seeder
                .add(&bytes, &source, None, Vec::new(), false)
                .await
                .unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
            while seeder.stats(&hash).unwrap().phase != Phase::Finished {
                assert!(std::time::Instant::now() < deadline, "seeder never checked");
                // sleep-ok: a pause between polls, under the deadline above
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            session.set_download_limit(Some(PACE));
            Pair {
                tmp,
                bytes,
                hash,
                seeder,
                session,
            }
        }

        /// It downloads, from the seeder when `peer`; its row, as the list has it.
        async fn download(&self, peer: bool) -> crate::model::Item {
            let peers = peer.then(|| self.seeder.listen_addr().expect("seeder listens"));
            let out = self.tmp.path().join("out");
            self.session
                .add(&self.bytes, &out, None, peers.into_iter().collect(), false)
                .await
                .unwrap();
            let mut item = crate::model::Item::new(
                1,
                magnet_url(&self.hash, "Set"),
                out,
                crate::model::Category::General,
            );
            item.torrent = Some(a_spec());
            item.size = Some(3 * PIECE);
            self.run(&mut item);
            item
        }

        /// The row's torrent runs (again).
        fn run(&self, item: &mut crate::model::Item) {
            let run = Run {
                state: Arc::new(Mutex::new(RunState::Ready(self.session.clone()))),
                rt: tokio::runtime::Handle::current(),
                hash: self.hash.clone(),
                url: item.url.clone(),
                stopped: Arc::new(Mutex::new(false)),
                sharing: Sharing::Stop,
                waiting: Arc::default(),
                folder: self.tmp.path().join("out"),
                marked: Arc::default(),
                limit: Arc::new(Mutex::new((None, None))),
                order: Arc::new(Mutex::new(mdm_torrent::PieceOrder::RarestFirst)),
                priorities: Arc::new(Mutex::new(Vec::new())),
                busy: Arc::default(),
                last: Mutex::new((0, None)),
                releasing: Arc::default(),
            };
            let job = crate::model::Job::Torrent(run);
            item.live = Some(crate::model::Live::new(job, item.downloaded));
            item.status = crate::model::Status::Downloading;
        }

        async fn stop(self) {
            self.session.stop().await;
            self.seeder.stop().await;
        }
    }

    /// The row read ten times a second, as the window reads it, for `secs` seconds from its
    /// first byte; its speed must be the one the session's bytes really come at, measured here
    /// beside it (however slowly a busy computer lets them come), once both had 3 s to settle.
    async fn shows_what_arrives(item: &mut crate::model::Item, secs: f64) {
        use crate::model::{SPEED_TAU, average};
        use std::time::{Duration, Instant};
        let deadline = Instant::now() + Duration::from_secs(60);
        let mut first = None;
        // The bytes last counted and when, when one last came, and their average.
        let (mut last, mut moved) = ((Instant::now(), 0), Instant::now());
        let mut avg = 0.0;
        // The real speed at each reading: the figure shown is up to a second older.
        let mut real: Vec<(Instant, f64)> = Vec::new();
        let (mut compared, mut off) = (0, Vec::new());
        loop {
            item.poll();
            let crate::model::Job::Torrent(run) = &*item.live.as_ref().expect("it runs").dl else {
                unreachable!()
            };
            let (now, fetched) = (Instant::now(), run.fetched().unwrap_or(0));
            assert!(now < deadline, "no byte came");
            if fetched > last.1 {
                moved = now;
            }
            if let Some(first) = first {
                let dt = now.duration_since(last.0).as_secs_f64();
                avg = average(avg, fetched - last.1, dt, SPEED_TAU);
                let t = now.duration_since(first).as_secs_f64();
                if t >= secs {
                    break;
                }
                real.push((now, avg / (1.0 - (-t / SPEED_TAU).exp())));
                let lately = real
                    .iter()
                    .filter(|(at, _)| now.duration_since(*at) <= Duration::from_secs(1))
                    .map(|(_, r)| *r);
                let (lo, hi) =
                    lately.fold((f64::MAX, 0.0f64), |(lo, hi), r| (lo.min(r), hi.max(r)));
                // Nothing for nearly 5 s: the speed shown may be 0 by now.
                if t >= 3.0 && now.duration_since(moved) < Duration::from_secs(4) {
                    compared += 1;
                    let shown = item.rate();
                    if !(lo * 0.75..=hi * 1.35).contains(&shown) {
                        off.push(format!(
                            "{shown:.0} shown at {t:.1} s, really {lo:.0} to {hi:.0}"
                        ));
                    }
                }
            } else if fetched > 0 {
                first = Some(now);
            }
            last = (now, fetched);
            // sleep-ok: the interval the window reads at, under the deadline above
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(compared > 0, "no byte came for long");
        assert!(off.is_empty(), "bytes a second: {off:#?}");
    }

    /// #3670: with pieces that take 8 s each, the speed shown is the one the bytes arrive at from
    /// the first piece on, never 0, nor a whole piece at once; after a pause and a resume too,
    /// where the count of what arrived starts over.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_torrents_speed_follows_its_bytes_not_its_pieces() {
        let pair = Pair::new().await;
        let mut item = pair.download(true).await;
        shows_what_arrives(&mut item, 10.0).await;
        assert!(item.downloaded.is_multiple_of(PIECE), "checked pieces only");

        pair.session.pause(&pair.hash).await.unwrap();
        item.live = None;
        assert_eq!(item.rate(), 0.0);
        pair.session.resume(&pair.hash).await.unwrap();
        pair.run(&mut item);
        shows_what_arrives(&mut item, 7.0).await;
        assert!(item.seconds_left().is_some_and(|s| s > 1.0));
        pair.stop().await;
    }

    /// #3670: a piece that fails its check did arrive: its speed shows, and nothing of it counts
    /// as downloaded.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_piece_that_fails_its_check_shows_its_speed_and_no_progress() {
        let pair = Pair::new().await;
        // The seeder's file changes after its check: every piece it sends is wrong.
        let file = pair.tmp.path().join("source").join("a.bin");
        let mut data = std::fs::read(&file).unwrap();
        for piece in data.chunks_mut(PIECE as usize) {
            let last = piece.len() - 1;
            piece[last] ^= 0xff;
        }
        {
            use std::io::{Seek, Write};
            let mut f = std::fs::OpenOptions::new().write(true).open(&file).unwrap();
            f.rewind().unwrap();
            f.write_all(&data).unwrap();
        }
        let mut item = pair.download(true).await;
        shows_what_arrives(&mut item, 6.5).await;
        // Wait for the check itself: the piece is thrown away with its peer.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while pair.session.stats(&pair.hash).unwrap().fetched < PIECE {
            assert!(std::time::Instant::now() < deadline, "the piece never came");
            // sleep-ok: a pause between polls, under the deadline above
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        item.poll();
        assert_eq!(item.downloaded, 0);
        pair.stop().await;
    }

    /// #3670: no peer, no byte: no speed and no time left.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_torrent_without_peers_shows_no_speed() {
        let pair = Pair::new().await;
        let mut item = pair.download(false).await;
        let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while std::time::Instant::now() < until {
            item.poll();
            assert_eq!((item.rate(), item.seconds_left()), (0.0, None));
            // sleep-ok: the interval the window reads at; the 2 s watched are the point
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        pair.stop().await;
    }

    /// #2477: a finished torrent the session doesn't hold shows what its kept .torrent says:
    /// its files (the chosen ones whole), its trackers; never another torrent's file.
    #[test]
    fn a_finished_torrents_page_reads_its_kept_file() {
        let info = "d5:filesld6:lengthi5e4:pathl5:a.bineed6:lengthi7e4:pathl5:b.bineee\
                    4:name3:set12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaae";
        let own = "http://own.example/announce";
        let bytes = format!("d8:announce{}:{own}4:info{info}e", own.len()).into_bytes();
        let hash = mdm_torrent::librqbit::torrent_from_bytes(&bytes)
            .unwrap()
            .info_hash
            .as_string();
        let mut spec = a_spec();
        spec.hash = hash;
        spec.files = Some(vec![1]);
        let d = kept_details_from(&spec, &bytes, None, true).unwrap();
        let files: Vec<(String, bool, u64)> = d
            .files
            .iter()
            .map(|(_, f, on, done)| (f.path.display().to_string(), *on, *done))
            .collect();
        assert_eq!(
            files,
            [
                ("a.bin".to_owned(), false, 0),
                ("b.bin".to_owned(), true, 7)
            ]
        );
        assert_eq!(d.trackers, [own]);
        assert_eq!(d.piece_length, 16384);
        assert!(d.stats.is_none() && d.peers.is_empty());
        // Another torrent's file under its name: nothing.
        spec.hash = "ab".repeat(20);
        assert!(kept_details_from(&spec, &bytes, None, true).is_none());
    }

    /// #2800: a torrent out of the session that isn't finished (a finished one given more
    /// files, held paused) shows what its piece map has, file by file and piece by piece, not
    /// its chosen files whole.
    #[test]
    fn a_torrent_out_of_the_session_shows_its_piece_map() {
        let info = "d5:filesld6:lengthi16384e4:pathl5:a.bineed6:lengthi16384e4:pathl5:b.bineee\
                    4:name3:set12:piece lengthi16384e6:pieces40:aaaaaaaaaaaaaaaaaaaabbbbbbbbbbbbbbbbbbbbe";
        let bytes = format!("d4:info{info}e").into_bytes();
        let hash = mdm_torrent::librqbit::torrent_from_bytes(&bytes)
            .unwrap()
            .info_hash
            .as_string();
        let mut spec = a_spec();
        spec.hash = hash;
        spec.files = None;
        // The first piece (a.bin) is there, the second (b.bin) not yet.
        let d = kept_details_from(&spec, &bytes, Some(&[0x80]), false).unwrap();
        let done: Vec<(bool, u64)> = d.files.iter().map(|f| (f.2, f.3)).collect();
        assert_eq!(done, [(true, 16384), (true, 0)]);
        assert_eq!(d.pieces, [true, false]);
        // No piece map: a finished one's chosen files are whole, a stopped one's say nothing.
        spec.files = Some(vec![0]);
        let whole = kept_details_from(&spec, &bytes, None, true).unwrap();
        assert_eq!(whole.files[0].3, 16384);
        assert_eq!(whole.files[1].3, 0);
        let stopped = kept_details_from(&spec, &bytes, None, false).unwrap();
        assert!(stopped.files.iter().all(|f| f.3 == 0));
    }

    #[test]
    fn direct_only_an_older_torrent_with_its_own_folder_or_one_file_takes_what_is_there() {
        use crate::torrent_ownership::{Claim, Ownership};
        let owner = |n: usize| Ownership {
            token: "0".repeat(64),
            files: (0..n)
                .map(|index| Claim {
                    index,
                    path: format!("f{index}").into(),
                })
                .collect(),
        };
        let dest = PathBuf::from("f");
        // Added before records, with the outer folder MDM made: its own engine wrote the files.
        assert!(owns_what_is_there(&a_spec(), &owner(3), &dest));
        // Added before records, one file.
        let mut other = a_spec();
        other.folder = "elsewhere".into();
        assert!(owns_what_is_there(&other, &owner(1), &dest));
        // Saved straight in Save to: never a torrent of an older MDM.
        let mut direct = a_spec();
        direct.create_subfolder = false;
        assert!(!owns_what_is_there(&direct, &owner(3), &dest));
        // A folder that is not the torrent's destination is not its own.
        assert!(!owns_what_is_there(&other, &owner(3), &dest));
        // A torrent with a record is asked about what is not its own, as always.
        let mut recorded = a_spec();
        recorded.ownership = Some(owner(3));
        assert!(!owns_what_is_there(&recorded, &owner(3), &dest));
    }

    #[tokio::test]
    async fn direct_delete_reserves_hash_and_paths_until_old_metadata_cleanup_finishes() {
        let tmp = tempfile::tempdir().unwrap();
        let host = Host::new(state_dir().map(Config::new));
        let mut spec = a_spec();
        spec.folder = tmp.path().join("output");
        spec.ownership = Some(crate::torrent_ownership::Ownership {
            token: mdm_ipc::random_token(),
            files: vec![crate::torrent_ownership::Claim {
                index: 0,
                path: "README.txt".into(),
            }],
        });
        let (ready, receiver) = tokio::sync::watch::channel(None);
        host.initializing
            .lock()
            .unwrap()
            .insert(spec.ownership.as_ref().unwrap().token.clone(), receiver);
        let file = tmp.path().join("same-hash.torrent");
        std::fs::write(&file, b"old metadata").unwrap();
        let dest = spec.folder.join("README.txt");
        host.start_delete(
            &tokio::runtime::Handle::current(),
            DeleteRequest {
                spec: spec.clone(),
                dest: dest.clone(),
                files: false,
                protected: Box::new(Vec::new),
                name: "old row".into(),
                file: Some(file.clone()),
                data: Some(tmp.path().to_owned()),
                records: None,
                left: None,
            },
        );
        assert!(host.busy(&spec.hash), "a quick re-add must be rejected");
        assert_eq!(host.deletion_claims(), vec![dest]);
        tokio::task::yield_now().await;
        assert!(file.exists(), "old delete is held before touching metadata");
        ready.send_replace(Some(Ok(())));
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while host.busy(&spec.hash) {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        assert!(!file.exists());
        assert!(host.deletion_claims().is_empty());
        std::fs::write(&file, b"new add's metadata").unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        assert_eq!(std::fs::read(file).unwrap(), b"new add's metadata");
    }

    #[tokio::test]
    async fn direct_delete_failure_is_shown_and_keeps_metadata_for_recovery() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("keep.torrent");
        std::fs::write(&file, b"keep metadata").unwrap();
        let host = Host::new(state_dir().map(Config::new));
        let spec = a_spec();
        let name = format!("delete-error-{}", mdm_ipc::random_token());
        host.start_delete(
            &tokio::runtime::Handle::current(),
            DeleteRequest {
                spec: spec.clone(),
                dest: tmp.path().join("unrelated"),
                files: true,
                protected: Box::new(Vec::new),
                name: name.clone(),
                file: Some(file.clone()),
                data: None,
                records: None,
                left: None,
            },
        );
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while host.busy(&spec.hash) {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        assert!(
            crate::dialogs::told()
                .iter()
                .any(|(title, text)| *title == "Delete" && text.contains(&name))
        );
        assert_eq!(std::fs::read(file).unwrap(), b"keep metadata");
    }

    #[test]
    fn direct_rows_say_so_in_their_address_where_an_older_build_keeps_it() {
        let hash = "0123456789abcdef0123456789abcdef01234567";
        let plain = magnet_url(hash, "Set");
        let direct = direct_magnet_url(hash, "Set");
        assert!(!url_marks_direct(&plain));
        assert!(url_marks_direct(&direct));
        // The mark is a magnet's: another address is left as it is, not marked at every load.
        let mut web = url::Url::parse("https://example.org/a.torrent").unwrap();
        mark_direct(&mut web);
        assert_eq!(web.as_str(), "https://example.org/a.torrent");
        // What an older build saves of a row: the address, but not the fields it does not know.
        let older: TorrentSpec = serde_json::from_str(&format!(
            r#"{{"hash":"{hash}","files":null,"folder":"Downloads"}}"#
        ))
        .unwrap();
        assert!(
            older.create_subfolder,
            "the default an older row is read with"
        );
        assert_eq!(
            direct.query_pairs().find(|(k, _)| k == "xt").unwrap().1,
            "urn:btih:".to_owned() + hash,
            "the link is still the torrent's"
        );
    }

    #[test]
    fn direct_layout_survives_restart_and_old_downloads_keep_their_folder() {
        let old: TorrentSpec =
            serde_json::from_str(r#"{"hash":"h","files":null,"folder":"Downloads/Set"}"#).unwrap();
        assert!(old.create_subfolder);
        let mut direct = old;
        direct.create_subfolder = false;
        direct.folder = "Downloads".into();
        let saved = serde_json::to_string(&direct).unwrap();
        let restored: TorrentSpec = serde_json::from_str(&saved).unwrap();
        assert!(!restored.create_subfolder);
        assert_eq!(restored.folder, Path::new("Downloads"));
        assert!(restored.shares_folder(Path::new("Downloads")));
        assert!(
            !restored.shares_folder(Path::new("Downloads/one.bin")),
            "a single file does not represent the shared directory"
        );
    }

    #[tokio::test]
    async fn direct_deletion_survives_detached_and_stopped_sessions() {
        use mdm_torrent::librqbit;
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source");
        std::fs::create_dir_all(source.join("nested")).unwrap();
        std::fs::write(source.join("a.bin"), b"abc").unwrap();
        std::fs::write(source.join("nested/b.bin"), b"defg").unwrap();
        let spawner = librqbit::spawn_utils::BlockingSpawner::new(1);
        let made = librqbit::create_torrent(
            &source,
            librqbit::CreateTorrentOptions {
                name: Some("Set"),
                trackers: Vec::new(),
                piece_length: Some(16384),
            },
            &spawner,
        )
        .await
        .unwrap();
        let bytes = made.as_bytes().unwrap().to_vec();
        let hash = librqbit::torrent_from_bytes(&bytes)
            .unwrap()
            .info_hash
            .as_string();
        let session = Arc::new(
            Torrents::start(Config {
                offline: true,
                dht: false,
                require_authorization: false,
                ..Config::new(tmp.path().join("session"))
            })
            .await
            .unwrap(),
        );
        for lifecycle in 0..3 {
            for sentinel in [false, true] {
                let output = tmp.path().join(format!("case-{lifecycle}-{sentinel}"));
                std::fs::create_dir_all(&output).unwrap();
                let data = tmp.path().join("ownership-state");
                let owner = crate::torrent_ownership::Ownership {
                    token: mdm_ipc::random_token(),
                    files: mdm_torrent::files_from_bytes(&bytes)
                        .unwrap()
                        .into_iter()
                        .enumerate()
                        .map(|(index, f)| crate::torrent_ownership::Claim {
                            index,
                            path: f.path,
                        })
                        .collect(),
                };
                owner.initialize(&data, &output, &output, &[]).unwrap();
                owner.prepare(&data, &output, &output).unwrap();
                std::fs::write(output.join("a.bin"), b"abc").unwrap();
                std::fs::write(output.join("nested/b.bin"), b"defg").unwrap();
                if sentinel {
                    std::fs::write(output.join("keep.txt"), b"unrelated").unwrap();
                }
                let file = tmp.path().join("saved.torrent");
                std::fs::write(&file, &bytes).unwrap();
                let mut spec = a_spec();
                spec.hash = hash.clone();
                spec.folder = output.clone();
                spec.create_subfolder = false;
                spec.ownership = Some(owner);
                if lifecycle < 2 {
                    session
                        .add(&bytes, &output, None, Vec::new(), true)
                        .await
                        .unwrap();
                    if lifecycle == 1 {
                        session.remove(&hash, false).await.unwrap();
                    }
                }
                let live = (lifecycle < 2).then(|| session.clone());
                forget_torrent(
                    live,
                    Some(file.clone()),
                    spec,
                    output.clone(),
                    true,
                    Box::new(Vec::new),
                    data,
                    None,
                )
                .await
                .unwrap();
                assert!(!file.exists());
                assert!(!output.join("a.bin").exists());
                assert!(!output.join("nested").exists());
                assert!(
                    output.is_dir(),
                    "the shared destination survives even empty"
                );
                if sentinel {
                    assert_eq!(
                        std::fs::read(output.join("keep.txt")).unwrap(),
                        b"unrelated"
                    );
                }
            }
        }
        session.stop().await;
    }

    // A torrent's delete MDM's end cut short, and its next start ([`Host::resume_deletes`]).

    /// A torrent of three files on the disk, as MDM made it, with its .torrent and records.
    struct OnDisk {
        _tmp: tempfile::TempDir,
        data: PathBuf,
        records: PathBuf,
        folder: PathBuf,
        spec: TorrentSpec,
    }

    impl OnDisk {
        async fn new(owned: bool) -> OnDisk {
            use mdm_torrent::librqbit;
            let tmp = tempfile::tempdir().unwrap();
            let source = tmp.path().join("source");
            std::fs::create_dir_all(source.join("sub")).unwrap();
            for name in ["a.bin", "b.bin", "sub/c.bin"] {
                std::fs::write(source.join(name), name).unwrap();
            }
            let made = librqbit::create_torrent(
                &source,
                librqbit::CreateTorrentOptions {
                    name: Some("Set"),
                    trackers: Vec::new(),
                    piece_length: Some(16384),
                },
                &librqbit::spawn_utils::BlockingSpawner::new(1),
            )
            .await
            .unwrap();
            let bytes = made.as_bytes().unwrap().to_vec();
            let hash = librqbit::torrent_from_bytes(&bytes)
                .unwrap()
                .info_hash
                .as_string();
            let data = tmp.path().join("torrents");
            let folder = tmp.path().join("Downloads").join("Set");
            std::fs::create_dir_all(data.join("files")).unwrap();
            std::fs::create_dir_all(folder.parent().unwrap()).unwrap();
            std::fs::write(data.join("files").join(format!("{hash}.torrent")), &bytes).unwrap();
            let mut spec = a_spec();
            spec.folder = folder.clone();
            if owned {
                let owner = crate::torrent_ownership::Ownership::recover(&bytes, &hash).unwrap();
                owner.initialize(&data, &folder, &folder, &[]).unwrap();
                owner.prepare(&data, &folder, &folder).unwrap();
                spec.ownership = Some(owner);
            }
            spec.hash = hash;
            std::fs::create_dir_all(folder.join("sub")).unwrap();
            for name in ["a.bin", "b.bin", "sub/c.bin"] {
                std::fs::write(folder.join(name), name).unwrap();
            }
            let records = tmp.path().join("deleting-torrents");
            OnDisk {
                _tmp: tmp,
                data,
                records,
                folder,
                spec,
            }
        }

        /// Its delete written down, MDM ended before any file went.
        fn asked(&self) {
            let mut record = Record::new(self.spec.clone(), self.folder.clone(), "Set".to_owned());
            let file = self.torrent();
            record.note(payload(&self.spec, &self.folder, Some(&file)));
            record.write(&self.records).unwrap();
        }

        fn torrent(&self) -> PathBuf {
            (self.data.join("files")).join(format!("{}.torrent", self.spec.hash))
        }

        async fn next_start(&self, listed: &[&str], claims: Vec<PathBuf>) {
            let host = Host::new(None);
            let listed = listed.iter().map(|h| h.to_string()).collect();
            host.resume_deletes_in(
                &tokio::runtime::Handle::current(),
                &listed,
                claims,
                self.records.clone(),
                Some(self.data.clone()),
            );
            let over = tokio::task::spawn_blocking(move || {
                host.finish_deletes(std::time::Duration::from_secs(60))
            });
            assert!(over.await.unwrap(), "it never ended");
        }

        fn left(&self) -> Vec<&'static str> {
            let mut names = vec!["a.bin", "b.bin", "sub/c.bin", "mine.txt"];
            names.retain(|n| self.folder.join(n).exists());
            names
        }

        fn recorded(&self) -> bool {
            self.records
                .join(format!("{}.json", self.spec.hash))
                .exists()
        }
    }

    /// The rest of its files goes, with its folder, its .torrent and the record; a file that
    /// isn't the torrent's stays, and the folder with it.
    #[tokio::test]
    async fn the_next_start_deletes_the_rest_of_a_torrent() {
        for owned in [true, false] {
            for foreign in [false, true] {
                let t = OnDisk::new(owned).await;
                t.asked();
                std::fs::remove_file(t.folder.join("a.bin")).unwrap();
                if foreign {
                    std::fs::write(t.folder.join("mine.txt"), b"the person's").unwrap();
                }
                t.next_start(&[], Vec::new()).await;
                let stays: &[&str] = if foreign { &["mine.txt"] } else { &[] };
                assert_eq!(t.left(), stays, "owned: {owned}");
                assert_eq!(t.folder.exists(), foreign, "owned: {owned}");
                assert!(!t.torrent().exists() && !t.recorded());
            }
        }
    }

    /// Added again since: its files are that one's, and its .torrent.
    #[tokio::test]
    async fn a_torrent_added_again_keeps_its_files() {
        let t = OnDisk::new(true).await;
        t.asked();
        t.next_start(&[&t.spec.hash.to_uppercase()], Vec::new())
            .await;
        assert_eq!(t.left(), ["a.bin", "b.bin", "sub/c.bin"]);
        assert!(t.torrent().exists() && !t.recorded());
    }

    /// A file changed or replaced since, and one the list or another torrent holds, stay.
    #[tokio::test]
    async fn what_isnt_surely_the_deleted_torrents_stays() {
        for owned in [true, false] {
            let t = OnDisk::new(owned).await;
            t.asked();
            std::fs::remove_file(t.folder.join("a.bin")).unwrap();
            std::fs::write(t.folder.join("a.bin"), b"another").unwrap();
            t.next_start(&[], vec![t.folder.join("b.bin")]).await;
            assert_eq!(t.left(), ["a.bin", "b.bin"], "owned: {owned}");
            let t = OnDisk::new(owned).await;
            t.asked();
            std::fs::write(t.folder.join("sub/c.bin"), b"edited, longer").unwrap();
            t.next_start(&[], Vec::new()).await;
            assert_eq!(t.left(), ["sub/c.bin"], "owned: {owned}");
        }
    }

    /// Another deleted torrent's record names the same file: neither delete takes it.
    #[tokio::test]
    async fn a_file_two_deleted_torrents_want_stays() {
        let t = OnDisk::new(true).await;
        t.asked();
        let mut other = t.spec.clone();
        other.hash = "ab".repeat(20);
        other.ownership = None;
        let record = Record::new(other, t.folder.join("b.bin"), "Other".to_owned());
        record.write(&t.records).unwrap();
        t.next_start(&[], Vec::new()).await;
        assert_eq!(t.left(), ["b.bin"]);
    }

    /// Its drive isn't there: the record waits for a start that finds it.
    #[tokio::test]
    async fn a_torrent_on_a_drive_that_is_away_waits_for_it() {
        let t = OnDisk::new(true).await;
        t.asked();
        let downloads = t.folder.parent().unwrap().to_owned();
        let away = downloads.with_file_name("away");
        std::fs::rename(&downloads, &away).unwrap();
        for _ in 0..5 {
            t.next_start(&[], Vec::new()).await;
        }
        assert!(t.recorded() && t.torrent().exists());
        std::fs::rename(&away, &downloads).unwrap();
        t.next_start(&[], Vec::new()).await;
        assert_eq!(t.left(), [""; 0]);
        assert!(!t.recorded());
    }

    /// A record that is damaged, a newer MDM's, old, dated ahead or under another torrent's
    /// name deletes nothing; nor does one written as MDM ended, with no look at the files.
    #[tokio::test]
    async fn a_torrents_record_that_cant_be_trusted_deletes_nothing() {
        for what in ["cut", "newer", "old", "ahead", "misnamed", "no look"] {
            let t = OnDisk::new(true).await;
            t.asked();
            let at = t.records.join(format!("{}.json", t.spec.hash));
            let json = std::fs::read(&at).unwrap();
            let mut r: serde_json::Value = serde_json::from_slice(&json).unwrap();
            let made = r["made"].as_u64().unwrap();
            let day = 24 * 3600;
            match what {
                "newer" => r["version"] = 2.into(),
                "old" => r["made"] = (made - 31 * day).into(),
                "ahead" => r["made"] = (made + 2 * day).into(),
                "misnamed" => r["spec"]["hash"] = "cd".repeat(20).into(),
                "no look" => r["seen"] = serde_json::json!([]),
                _ => {}
            }
            let mut json = serde_json::to_vec(&r).unwrap();
            if what == "cut" {
                json.truncate(json.len() - 20);
            }
            std::fs::write(&at, json).unwrap();
            t.next_start(&[], Vec::new()).await;
            assert_eq!(t.left(), ["a.bin", "b.bin", "sub/c.bin"], "{what}");
            assert_eq!(t.recorded(), what == "newer", "{what}");
        }
    }

    /// Its files gone and MDM ended before its own records were: only those go, and a file at
    /// one of its places since stays.
    #[tokio::test]
    async fn a_torrent_whose_files_are_gone_only_loses_its_records() {
        let t = OnDisk::new(true).await;
        let mut record = Record::new(t.spec.clone(), t.folder.clone(), "Set".to_owned());
        record.files = false;
        record.write(&t.records).unwrap();
        t.next_start(&[], Vec::new()).await;
        assert_eq!(t.left(), ["a.bin", "b.bin", "sub/c.bin"]);
        assert!(!t.torrent().exists() && !t.recorded());
    }

    /// Writing it down breaks: no file goes, the person is told, and nothing waits for it.
    #[tokio::test]
    async fn a_torrents_delete_that_breaks_is_said_and_deletes_nothing() {
        let t = OnDisk::new(true).await;
        let host = Host::new(None);
        let writing = host.writing.clone();
        let broken = std::thread::spawn(move || {
            let _writing = writing.lock().unwrap();
            panic!("a lock left broken (the test's)");
        });
        assert!(broken.join().is_err());
        host.start_delete(
            &tokio::runtime::Handle::current(),
            DeleteRequest {
                spec: t.spec.clone(),
                dest: t.folder.clone(),
                files: true,
                protected: Box::new(Vec::new),
                name: "The one that broke".into(),
                file: Some(t.torrent()),
                data: Some(t.data.clone()),
                records: Some(t.records.clone()),
                left: None,
            },
        );
        let over = host.clone();
        let over = tokio::task::spawn_blocking(move || {
            over.finish_deletes(std::time::Duration::from_secs(60))
        });
        assert!(over.await.unwrap());
        assert_eq!(t.left(), ["a.bin", "b.bin", "sub/c.bin"]);
        assert!(!host.recording_deletes() && !host.unwritten_deletes());
        // Other tests' messages may be there too: they are put back.
        let (ours, others): (Vec<_>, Vec<_>) = (crate::dialogs::told().into_iter())
            .partition(|(_, text)| text.contains("The one that broke"));
        others
            .into_iter()
            .for_each(|(t, text)| crate::dialogs::tell(t, text));
        assert_eq!(ours.len(), 1);
    }

    /// A delete is written down before a file goes and its record goes at its end; one that
    /// keeps the files writes none, and drops an older one's.
    #[tokio::test]
    async fn a_torrents_delete_is_written_down_first() {
        for files in [true, false] {
            let t = OnDisk::new(true).await;
            if !files {
                t.asked();
            }
            let host = Host::new(None);
            let (records, folder) = (t.records.clone(), t.folder.clone());
            let hash = t.spec.hash.clone();
            let (tx, seen) = mpsc::channel();
            host.start_delete(
                &tokio::runtime::Handle::current(),
                DeleteRequest {
                    spec: t.spec.clone(),
                    dest: t.folder.clone(),
                    files,
                    // Asked for as its files are about to go.
                    protected: Box::new(move || {
                        let record = std::fs::read(records.join(format!("{hash}.json")));
                        let _ = tx.send((record.is_ok(), folder.join("a.bin").exists()));
                        Vec::new()
                    }),
                    name: "Set".into(),
                    file: Some(t.torrent()),
                    data: Some(t.data.clone()),
                    records: Some(t.records.clone()),
                    left: None,
                },
            );
            assert!(host.recording_deletes(), "the list's save waits");
            let over = host.clone();
            let over = tokio::task::spawn_blocking(move || {
                over.finish_deletes(std::time::Duration::from_secs(60))
            });
            assert!(over.await.unwrap());
            assert!(!host.recording_deletes() && !t.recorded());
            assert_eq!(t.left().is_empty(), files);
            if files {
                assert_eq!(seen.try_recv(), Ok((true, true)));
            }
        }
    }

    /// A file ticked on a torrent out of the session (finished, its session stopped while
    /// idle, or after MDM starts again) whose bytes are in a parts file needs the session: its
    /// parts file on the disk says so.
    #[test]
    fn a_ticked_file_with_bytes_in_parts_needs_the_session() {
        let tmp = tempfile::tempdir().unwrap();
        let session = tmp.path().join("session");
        let hash = "ab".repeat(20);
        let parts = session.join(format!("{hash}.parts"));
        std::fs::create_dir_all(&parts).unwrap();
        std::fs::write(parts.join("3"), b"shared piece").unwrap();
        assert!(chosen_with_parts(Some(&session), &hash, &[0, 3]));
        assert!(!chosen_with_parts(Some(&session), &hash, &[0, 1]));
        assert!(!chosen_with_parts(Some(&session), &"cd".repeat(20), &[3]));
        assert!(!chosen_with_parts(None, &hash, &[3]));
    }

    #[tokio::test]
    async fn forget_torrent_clears_preserved_piece_map_when_out_of_session() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let session_dir = data.join("session");
        std::fs::create_dir_all(&session_dir).unwrap();
        let hash = "ab".repeat(20);
        let map = mdm_torrent::piece_map_file(&session_dir, &hash);
        std::fs::write(&map, [0xff]).unwrap();
        let mut spec = a_spec();
        spec.hash = hash.clone();

        forget_torrent(
            None,
            None,
            spec,
            tmp.path().join("dest"),
            false,
            Box::new(Vec::new),
            data,
            None,
        )
        .await
        .unwrap();
        assert!(
            !map.exists(),
            "Delete removes preserved .bitv even when out of session"
        );
    }

    /// #357: the ratio the list and the General tab share, and the seeding limit's.
    /// #2577: with the new default limit, sharing stops once it has sent as much as it has.
    #[test]
    fn sharing_stops_at_a_ratio_of_one_by_default() {
        let limits = crate::settings::Settings::default().sharing_limits();
        let mut spec = a_spec();
        spec.uploaded = 999;
        assert_eq!(sharing_limit_reached(&spec, 1000, limits), None);
        spec.uploaded = 1000;
        assert_eq!(
            sharing_limit_reached(&spec, 1000, limits),
            Some(Reached::Ratio(1.0))
        );
    }

    /// #2577: a finished torrent's row says whether it shares, and why not.
    #[test]
    fn a_finished_torrents_sharing_in_words() {
        assert_eq!(ShareNow::Off.text(), None);
        assert_eq!(ShareNow::Asking.text(), None);
        assert_eq!(
            ShareNow::On {
                stops_at: Some(1.0)
            }
            .text()
            .as_deref(),
            Some("Sharing · stops at 1.00")
        );
        assert_eq!(
            ShareNow::On { stops_at: None }.text().as_deref(),
            Some("Sharing")
        );
        // Whole in the Status column at its default width (#2584's review).
        assert_eq!(
            ShareNow::Metered.text().as_deref(),
            Some("Paused (metered)")
        );
        assert!(ShareNow::Metered.stoppable() && !ShareNow::Asking.stoppable());
        assert_eq!(
            sharing_row(ShareNow::Off, false, false, false, None),
            "You are asked when the download finishes"
        );
        assert_eq!(
            sharing_row(ShareNow::Off, false, true, true, Some(1.0)),
            "Goes on after the download finishes, until a share ratio of 1.00"
        );
        assert_eq!(
            sharing_row(ShareNow::Off, false, false, true, Some(1.0)),
            "Stops when the download finishes"
        );
    }

    #[test]
    fn a_torrents_share_ratio() {
        assert_eq!(share_ratio(0, 0), 0.0);
        assert_eq!(share_ratio(500, 0), 0.0, "nothing taken: no ratio");
        assert_eq!(share_ratio(500, 1000), 0.5);
        assert_eq!(
            share_ratio_text(0, 0),
            "0.00",
            "as the General tab writes it"
        );
        assert_eq!(share_ratio_text(500, 1000), "0.50");
        assert_eq!(share_ratio_text(2000, 1000), "2.00");
        assert_eq!(share_ratio_text(1, 3), "0.33");
    }

    /// #357: a torrent's live numbers aren't kept across a restart: they aren't saved and an old
    /// value in the file is ignored, so a stopped torrent can't show a stale count or rate.
    #[test]
    fn a_torrents_live_numbers_are_not_saved() {
        let mut t = a_spec();
        t.peers = 7;
        t.up_speed = 4096.0;
        let saved = serde_json::to_value(&t).unwrap();
        assert!(saved.get("peers").is_none(), "the count isn't written");
        assert!(saved.get("up_speed").is_none(), "the rate isn't written");
        let mut with_old = saved.clone();
        with_old["peers"] = 9.into();
        with_old["seeders"] = 9.into();
        with_old["up_speed"] = 999.0.into();
        let loaded: TorrentSpec = serde_json::from_value(with_old).unwrap();
        assert_eq!(
            loaded.peers, 0,
            "an old value in the file doesn't come back"
        );
        assert_eq!(loaded.up_speed, 0.0, "nor does an old rate");
    }

    /// #357: with no session running, the columns say nobody is connected and nothing is moving.
    #[test]
    fn no_session_means_no_live_numbers() {
        let mut specs = [a_spec(), a_spec()];
        specs[0].peers = 3;
        specs[0].up_speed = 4096.0;
        specs[1].peers = 12;
        specs[1].up_speed = 1024.0;
        clear_live(specs.iter_mut());
        assert_eq!([specs[0].peers, specs[1].peers], [0, 0]);
        assert_eq!([specs[0].up_speed, specs[1].up_speed], [0.0, 0.0]);
    }

    /// #39: what a torrent sent adds up across its runs: librqbit's count is 0 while paused
    /// and starts again at 0 on each resume.
    #[test]
    fn sent_bytes_add_up_across_resumes() {
        let mut a = Accountant::default();
        let mut total = 0;
        for live in [100, 250, 250, 0, 0, 40, 90] {
            total += a.sent("h", live);
        }
        assert_eq!(total, 250 + 90, "first run 250, then 90 after the pause");
        // Another torrent counts on its own; a forgotten one starts afresh.
        assert_eq!(a.sent("other", 30), 30);
        a.keep(&HashSet::from(["other".to_owned()]));
        assert_eq!(a.sent("h", 90), 90);
    }

    /// #39: a torrent kept from before downloads the rarest pieces first; asked, in order, with
    /// each file's first and last pieces first unless that is turned off.
    #[test]
    fn the_piece_order_kept_and_chosen() {
        let old: TorrentSpec =
            serde_json::from_str(r#"{"hash":"h","files":null,"folder":"f"}"#).unwrap();
        assert_eq!((old.in_order, old.ends_first), (false, true));
        assert_eq!(old.order(), mdm_torrent::PieceOrder::RarestFirst);
        let mut spec = old.clone();
        spec.in_order = true;
        assert_eq!(
            spec.order(),
            mdm_torrent::PieceOrder::InOrder {
                first_and_last_first: true
            }
        );
        spec.ends_first = false;
        assert_eq!(
            spec.order(),
            mdm_torrent::PieceOrder::InOrder {
                first_and_last_first: false
            }
        );
        let back: TorrentSpec =
            serde_json::from_str(&serde_json::to_string(&spec).unwrap()).unwrap();
        assert_eq!(back, spec);
    }

    /// #2738: a torrent's own limits replace Torrent settings' (theirs don't apply to it then),
    /// time without uploading among them; its choice of what happens is kept with it.
    #[test]
    fn a_torrents_own_share_limits_come_first() {
        let mut spec: TorrentSpec =
            serde_json::from_str(r#"{"hash":"h","files":null,"folder":"set"}"#).unwrap();
        assert_eq!(spec.share, None, "older lists: Torrent settings' limits");
        assert_eq!(share_end(&spec), ShareEnd::Stop);
        let global = SharingLimits {
            ratio: Some(1.0),
            ..Default::default()
        };
        spec.uploaded = 150;
        assert_eq!(
            sharing_limit_reached(&spec, 100, global),
            Some(Reached::Ratio(1.5))
        );
        spec.share = Some(OwnShare {
            ratio: Some(200),
            idle_minutes: Some(30),
            then: ShareEnd::RemoveWithFiles,
            ..Default::default()
        });
        assert_eq!(sharing_limit_reached(&spec, 100, global), None);
        spec.idle_secs = 30 * 60;
        assert_eq!(
            sharing_limit_reached(&spec, 100, global),
            Some(Reached::Idle(1800))
        );
        spec.uploaded = 200;
        assert_eq!(
            sharing_limit_reached(&spec, 100, global),
            Some(Reached::Ratio(2.0)),
            "the ratio first"
        );
        assert_eq!(share_end(&spec), ShareEnd::RemoveWithFiles);
        let saved: TorrentSpec =
            serde_json::from_str(&serde_json::to_string(&spec).unwrap()).unwrap();
        assert_eq!((saved.share, saved.idle_secs), (spec.share, 1800));
    }

    /// #39: a finished torrent stops being shared at the share ratio or after the time set,
    /// whichever comes first; with both off, never.
    #[test]
    fn seeding_limits_are_reached() {
        let spec = |uploaded, seeded_secs| TorrentSpec {
            ownership: None,
            hash: "h".into(),
            files: None,
            folder: "f".into(),
            create_subfolder: true,
            uploaded,
            seeded_secs,
            peers: 0,
            up_speed: 0.0,
            upload_limit: None,
            in_order: false,
            ends_first: true,
            public_list: 0,
            share: None,
            idle_secs: 0,
            other_seeds: 0,
            priorities: Vec::new(),
        };
        let off = SharingLimits::default();
        let ratio2 = SharingLimits {
            ratio: Some(2.0),
            ..Default::default()
        };
        let hour = SharingLimits {
            secs: Some(3600),
            ..Default::default()
        };
        let both = SharingLimits {
            ratio: Some(2.0),
            secs: Some(3600),
            ..Default::default()
        };
        assert_eq!(sharing_limit_reached(&spec(10_000, 99_999), 100, off), None);
        assert_eq!(sharing_limit_reached(&spec(199, 0), 100, ratio2), None);
        assert_eq!(
            sharing_limit_reached(&spec(200, 0), 100, ratio2),
            Some(Reached::Ratio(2.0))
        );
        assert_eq!(sharing_limit_reached(&spec(0, 3599), 100, hour), None);
        assert_eq!(
            sharing_limit_reached(&spec(0, 3600), 100, hour),
            Some(Reached::Time(3600))
        );
        assert_eq!(
            sharing_limit_reached(&spec(250, 4000), 100, both),
            Some(Reached::Ratio(2.5))
        );
        assert_eq!(
            sharing_limit_reached(&spec(500, 0), 0, ratio2),
            None,
            "nothing there yet"
        );
    }

    /// Discussion #2746: other seeds stop sharing once there are as many as set, kept on the
    /// spec (the most seen), and the other limits still come first.
    #[test]
    fn enough_other_seeds_stop_sharing() {
        let mut spec = TorrentSpec {
            ownership: None,
            hash: "h".into(),
            files: None,
            folder: "f".into(),
            create_subfolder: true,
            uploaded: 0,
            seeded_secs: 0,
            peers: 0,
            up_speed: 0.0,
            upload_limit: None,
            in_order: false,
            ends_first: true,
            public_list: 0,
            share: None,
            idle_secs: 0,
            other_seeds: 2,
            priorities: Vec::new(),
        };
        let three = SharingLimits {
            seeds: Some(3),
            ..Default::default()
        };
        assert_eq!(sharing_limit_reached(&spec, 100, three), None);
        spec.other_seeds = 3;
        assert_eq!(
            sharing_limit_reached(&spec, 100, three),
            Some(Reached::Seeds(3))
        );
        let off = SharingLimits::default();
        assert_eq!(sharing_limit_reached(&spec, 100, off), None, "off");
        spec.uploaded = 200;
        assert_eq!(
            sharing_limit_reached(
                &spec,
                100,
                SharingLimits {
                    ratio: Some(2.0),
                    ..three
                }
            ),
            Some(Reached::Ratio(2.0))
        );
        // A torrent's own limits (#2738) have no seed count: Torrent settings' doesn't apply.
        spec.uploaded = 0;
        spec.share = Some(OwnShare::default());
        assert_eq!(sharing_limit_reached(&spec, 100, three), None);
    }

    /// #2654: an encrypted peer says so after its program, or alone when the program is unknown.
    #[test]
    fn an_encrypted_peer_says_so() {
        let peer = |client: Option<&str>, encrypted| mdm_torrent::Peer {
            addr: "1.2.3.4:6881".into(),
            client: client.map(str::to_owned),
            fetched: 0,
            uploaded: 0,
            kind: None,
            encrypted,
        };
        assert_eq!(peer_client_text(&peer(Some("qB 5.0"), false)), "qB 5.0");
        assert_eq!(
            peer_client_text(&peer(Some("qB 5.0"), true)),
            "qB 5.0, encrypted"
        );
        assert_eq!(peer_client_text(&peer(None, true)), "Encrypted");
        assert_eq!(peer_client_text(&peer(None, false)), "");
    }

    /// #39: a .torrent's web address, by its path, the name the browser gave or its type.
    #[test]
    fn torrent_addresses_are_recognised() {
        let u = |s: &str| url::Url::parse(s).unwrap();
        assert!(is_torrent_url(
            &u("https://x.example/a/Set.TORRENT?k=1"),
            None,
            None
        ));
        assert!(is_torrent_url(
            &u("http://x.example/dl?id=7"),
            Some("set.torrent"),
            None
        ));
        assert!(is_torrent_url(
            &u("http://x.example/dl?id=7"),
            None,
            Some("application/x-bittorrent; charset=binary")
        ));
        assert!(!is_torrent_url(
            &u("http://x.example/set.zip"),
            Some("set.zip"),
            Some("application/zip")
        ));
        assert!(!is_torrent_url(
            &u("ftp://x.example/set.torrent"),
            None,
            None
        ));
        assert!(!is_torrent_url(
            &u("http://x.example/set.torrent.html"),
            None,
            None
        ));
    }

    #[test]
    fn magnet_links_carry_the_name() {
        let u = magnet_url("0123456789abcdef0123456789abcdef01234567", "A & B");
        assert_eq!(u.scheme(), "magnet");
        assert!(u.as_str().contains("dn=A+%26+B"), "{u}");
    }

    /// #40: a torrent's files get the internet zone, with no address but `about:internet`
    /// (never the magnet link); padding files and files not there are left alone.
    #[cfg(windows)]
    #[test]
    fn torrent_files_are_marked_from_the_internet() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sub/a.exe"), b"x").unwrap();
        std::fs::write(dir.path().join(".pad0"), b"").unwrap();
        let entry = |p: &str, padding| mdm_torrent::FileEntry {
            path: PathBuf::from(p),
            size: 1,
            padding,
        };
        mark_files(
            dir.path(),
            &[
                entry("sub/a.exe", false),
                entry(".pad0", true),
                entry("gone.bin", false),
            ],
        );
        let zone = |p: &Path| {
            let mut s = p.as_os_str().to_owned();
            s.push(":Zone.Identifier");
            std::fs::read_to_string(s).ok()
        };
        assert_eq!(
            zone(&dir.path().join("sub/a.exe")).as_deref(),
            Some("[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=about:internet\r\n")
        );
        assert_eq!(
            zone(&dir.path().join(".pad0")),
            None,
            "padding isn't marked"
        );
        assert!(!dir.path().join("gone.bin").exists(), "nothing created");
    }
}

#[cfg(test)]
mod kept_files_tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// A Delete's changes on a disk that takes its time hold neither the caller nor the other
    /// torrents: `change` returns at once, the changes are made in order, and only what reads the
    /// same torrent's files waits for them.
    #[test]
    fn a_slow_change_holds_only_its_own_torrents_readers() {
        let kept = KeptFiles::new();
        let gate = Arc::new(Mutex::new(()));
        let held = gate.lock().unwrap();
        let order = Arc::new(Mutex::new(Vec::new()));
        let at = Instant::now();
        for n in 0..3 {
            let (gate, order) = (gate.clone(), order.clone());
            kept.change("ABC", move || {
                drop(gate.lock().unwrap());
                order.lock().unwrap().push(n);
            });
        }
        assert!(
            at.elapsed() < Duration::from_secs(5),
            "the caller never waits"
        );
        assert!(kept.changing() && kept.changing_for("abc"));
        assert!(!kept.changing_for("def"));
        kept.settle("def");
        let kept = Arc::new(kept);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn({
            let kept = kept.clone();
            move || {
                kept.settle("Abc");
                let _ = tx.send(());
            }
        });
        assert!(
            rx.recv_timeout(Duration::from_millis(200)).is_err(),
            "its reader waits"
        );
        drop(held);
        rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(*order.lock().unwrap(), [0, 1, 2]);
        assert!(!kept.changing());
    }
}
