//! The download list on disk: `%APPDATA%\misterdownloadmanager\downloads.json`, written with craft-atomic.
//! Also holds the list's column layout (order, widths, visibility, sort).
//!
//! Generations: `downloads.json.bak` is the list before the last save; `.1.bak` and `.2.bak`
//! are older, rotated at most every `GENERATION_EVERY` and only when the list changed. Loading
//! takes the newest that parses. A damaged list is kept as `.corrupt-<unix time>.bak` (a damaged
//! generation as `.corrupt-<unix time>.gen<n>.bak`), its sign-ins stay in the keychain as long as
//! it is there, and a list that exists but can't be read is never overwritten.
//!
//! Going back to an older MDM (#3043): the list says which MDM saved it (`saved_by`), and every
//! save also writes `downloads.json.newest.bak`, a copy no older MDM touches (0.5.2 knows only the
//! list, its generations and its `.corrupt-*.bak`). An older MDM that can't read this version's
//! list puts it aside and starts an empty one; started again, this version finds a list an older
//! one wrote that has none of its downloads, and brings its own back, with the downloads added
//! meanwhile ([`restore_newer`]). A list the older MDM could read and went on with is kept as it
//! saved it. A copy a newer MDM wrote is never written over here.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::list::Layout;
use crate::model::{Item, Status};
use crate::queue::Queue;
use crate::settings::Settings;

#[derive(Deserialize, Default)]
struct ListFile {
    next_id: u64,
    items: Vec<Item>,
    #[serde(default)]
    columns: Option<Layout>,
    #[serde(default = "earlier_settings")]
    settings: Settings,
    #[serde(default)]
    queues: Vec<Queue>,
    /// The list format: 2 since queues default to 4 files at once (D-012), 3 since "No
    /// proxy/socks" is direct whatever the browser box says (#2730).
    #[serde(default)]
    version: u32,
    /// The MDM that saved it (its version, `0.6.1`); none before 0.6.1 (#3043).
    #[serde(default)]
    saved_by: Option<String>,
}

/// A list without settings is an earlier version's: no first start (category folders).
fn earlier_settings() -> Settings {
    Settings {
        category_folders_initialized: true,
        ..Settings::default()
    }
}

/// The list format written now (a list backup says it too, listbackup.rs).
pub(crate) const VERSION: u32 = 3;

/// The settings of a list saved in format `version`, as this version reads them.
fn upgraded(mut settings: Settings, version: u32) -> Settings {
    if version < 3 {
        // "No proxy/socks" with the browser's box ticked went through the system's proxy before
        // #2730: "Use system settings", once. A list saved since keeps a "No proxy/socks"
        // chosen again, even saved by 0.6.0 in between (format 2, `proxy_2730` kept).
        settings.proxy_from_before_2730();
    }
    settings.proxy_2730 = true;
    settings
}

pub struct Loaded {
    pub next_id: u64,
    pub items: Vec<Item>,
    pub columns: Option<Layout>,
    pub settings: Settings,
    pub queues: Vec<Queue>,
}

pub fn path() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join("downloads.json"))
}

/// Load the list; a missing file gives an empty list, a damaged one is kept aside.
pub fn load() -> Loaded {
    let (loaded, trouble) = load_noted();
    if trouble.is_some() {
        *start_trouble().lock().unwrap() = trouble;
    }
    loaded
}

/// What the start has to say about the list it read, once: the app's first frame tells it.
pub fn take_trouble() -> Option<Trouble> {
    start_trouble().lock().unwrap().take()
}

/// Whether the list wasn't read as it stood, and that wasn't said yet ([`take_trouble`]).
pub fn in_trouble() -> bool {
    start_trouble().lock().unwrap().is_some()
}

fn start_trouble() -> &'static Mutex<Option<Trouble>> {
    static TROUBLE: Mutex<Option<Trouble>> = Mutex::new(None);
    &TROUBLE
}

/// [`load`], and why the list wasn't read as it stood, when it wasn't.
fn load_noted() -> (Loaded, Option<Trouble>) {
    let empty = Loaded {
        next_id: 1,
        items: Vec::new(),
        columns: None,
        settings: Settings::default(),
        queues: Vec::new(),
    };
    let Some(p) = path() else {
        return (empty, None);
    };
    load_from_noted(&p, empty)
}

/// Only the settings, read without touching anything (the command line's debrid accounts,
/// #44): the list as `load` would take it (the file, else its newest generation), but a damaged
/// file is left where it is for the app to deal with. None: no list, or none that reads.
pub fn settings_only() -> Option<Settings> {
    #[derive(Deserialize)]
    struct Only {
        #[serde(default)]
        settings: Settings,
        #[serde(default)]
        version: u32,
    }
    let p = path()?;
    let read = |p: &Path| {
        let bytes = std::fs::read(p).ok()?;
        let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
        serde_json::from_slice::<Only>(json)
            .ok()
            .map(|o| upgraded(o.settings, o.version))
    };
    read(&p).or_else(|| {
        [
            backup_path(&p),
            generation_path(&p, 1),
            generation_path(&p, 2),
        ]
        .iter()
        .find_map(|g| read(g))
    })
}

/// How often an older generation is kept.
const GENERATION_EVERY: Duration = Duration::from_secs(10 * 60);

/// Where a newer MDM's copy of the list is ([`newest_path`]) for lists loaded here: never
/// written over, so going forward again finds it.
fn newer_copy_held() -> &'static Mutex<HashSet<PathBuf>> {
    static HELD: std::sync::OnceLock<Mutex<HashSet<PathBuf>>> = std::sync::OnceLock::new();
    HELD.get_or_init(Default::default)
}

/// Lists that exist but couldn't be read (permissions, a lock), or that don't read and couldn't
/// be put aside: never saved over.
fn blocked() -> &'static Mutex<HashSet<PathBuf>> {
    static BLOCKED: std::sync::OnceLock<Mutex<HashSet<PathBuf>>> = std::sync::OnceLock::new();
    BLOCKED.get_or_init(Default::default)
}

/// What this process knows of a list's files without reading them again.
#[derive(Default)]
struct Remembered {
    /// The list the path last held, as written by [`write`] or loaded from its own file: what
    /// the next save's backups are made from, so the file isn't read again just before it is
    /// replaced.
    list: Option<Vec<u8>>,
    /// A hash of what this process last wrote to its `.1.bak`: whether the list changed since is
    /// told from it, so `.1.bak` isn't read just before it becomes `.2.bak`.
    first_gen: Option<u64>,
}

fn remembered_lists() -> &'static Mutex<HashMap<PathBuf, Remembered>> {
    static REMEMBERED: std::sync::OnceLock<Mutex<HashMap<PathBuf, Remembered>>> =
        std::sync::OnceLock::new();
    REMEMBERED.get_or_init(Default::default)
}

fn remember(p: &Path, bytes: &[u8]) {
    remembered_lists()
        .lock()
        .unwrap()
        .entry(p.to_owned())
        .or_default()
        .list = Some(bytes.to_vec());
}

fn remembered(p: &Path) -> Option<Vec<u8>> {
    remembered_lists()
        .lock()
        .unwrap()
        .get(p)
        .and_then(|r| r.list.clone())
}

fn hash_of(bytes: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

fn forget(p: &Path) {
    remembered_lists().lock().unwrap().remove(p);
}

#[cfg(test)]
pub(crate) fn load_from(p: &Path, empty: Loaded) -> Loaded {
    load_from_noted(p, empty).0
}

/// Why a list wasn't read as it stood.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// It didn't parse; `kept` is the file's name where it was put aside (its own name when it
    /// couldn't be). `copy`: an earlier copy of the list was found and is open.
    Damaged { kept: String, copy: bool },
    /// It is there but couldn't be read (permissions, a lock); not saved over. `copy`: as above.
    Unreadable { copy: bool },
}

impl Trouble {
    /// What the start says about it.
    pub fn said(&self) -> String {
        use crate::i18n::{fmt, t};
        match self {
            Trouble::Damaged { kept, copy: true } => fmt(
                t("The download list was damaged. An earlier copy is open; the damaged one is kept as {file}."),
                &[("file", &crate::i18n::ltr(kept))],
            ),
            Trouble::Damaged { kept, copy: false } => fmt(
                t("The download list was damaged and no earlier copy could be read. MDM starts with an empty list; the damaged one is kept as {file}."),
                &[("file", &crate::i18n::ltr(kept))],
            ),
            Trouble::Unreadable { copy: true } => t(
                "The download list can't be read. An earlier copy is open; changes aren't saved until it can be.",
            )
            .to_owned(),
            Trouble::Unreadable { copy: false } => t(
                "The download list can't be read. MDM starts with an empty list and doesn't save over the real one.",
            )
            .to_owned(),
        }
    }
}

fn load_from_noted(p: &Path, mut empty: Loaded) -> (Loaded, Option<Trouble>) {
    let p = p.to_owned();
    let mut trouble = None;
    // A list that is there, readable or not, or a generation of one: an earlier start's. Even
    // when none of them reads, this isn't a first start (category folders, `Settings`).
    let there = |q: &Path| {
        !matches!(std::fs::symlink_metadata(q),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound)
    };
    empty.settings.category_folders_initialized |= there(&p)
        || [
            backup_path(&p),
            generation_path(&p, 1),
            generation_path(&p, 2),
        ]
        .iter()
        .any(|g| there(g));
    // Only a list read from its own file is remembered; one from a generation is not.
    forget(&p);
    let parsed = match std::fs::read(&p) {
        Ok(bytes) => parse_bytes(&bytes)
            .inspect(|_| remember(&p, &bytes))
            .or_else(|| {
                // Damaged: keep it aside (never overwrite an earlier one) and use a generation.
                let stamp = now_stamp();
                let aside = aside_path(&p, &format!("{stamp}.bak"));
                let named = |f: &Path| {
                    f.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default()
                };
                let kept = if keep_aside(&p, &aside) {
                    named(&aside)
                } else {
                    // The only copy, still in its place: not saved over.
                    blocked().lock().unwrap().insert(p.clone());
                    named(&p)
                };
                let copy = generation_or_aside(&p, stamp);
                trouble = Some(Trouble::Damaged {
                    kept,
                    copy: copy.is_some(),
                });
                copy
            }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => generation_or_aside(&p, now_stamp()),
        // There but unreadable: work from a generation, and don't save over the real list.
        Err(_) => {
            blocked().lock().unwrap().insert(p.clone());
            let copy = newest_generation(&p);
            trouble = Some(Trouble::Unreadable {
                copy: copy.is_some(),
            });
            copy
        }
    };
    let parsed = restore_newer(&p, parsed);
    let loaded = match parsed {
        Some(mut f) => {
            for i in &mut f.items {
                // The page it came from is sent again (#795): the browser's other context
                // (cookies, User-Agent) is memory only.
                i.context.referer = i.referer.clone();
                // A list an older MDM saved dropped the layout of a torrent saved straight in
                // Save to; its address still says so. Its folder is shared, never its own.
                if let Some(t) = &mut i.torrent {
                    if crate::torrents::url_marks_direct(&i.url) {
                        t.create_subfolder = false;
                    } else if !t.create_subfolder {
                        // Migrate folderless rows written before the durable marker existed.
                        // An older build may drop new fields, but preserves this address.
                        crate::torrents::mark_direct(&mut i.url);
                    }
                }
                // Downloads that were running when the app closed are now stopped (resumable).
                if i.status == Status::Downloading {
                    i.status = Status::Stopped;
                    // Android: the app was ended without saying so (its process killed); the
                    // download goes on at this start (`crate::interrupted`).
                    #[cfg(target_os = "android")]
                    crate::interrupted::note(&[i.id]);
                }
                // Each row as saved: the downloads' own folders aren't touched here. Their resume
                // states (the record of what is on disk) are read beside the window once it is
                // open (resumeread.rs, `App::read_resume_states`): a folder that doesn't answer
                // held the window for 21 s before its first frame.
            }
            if f.version < 2 {
                // Before version 2 nothing could set "files at the same time" (no Scheduler),
                // so every 1 there is the old default: IDM's (and our) default is 4.
                for q in f.queues.iter_mut().filter(|q| q.files_at_once == 1) {
                    q.files_at_once = 4;
                }
            }
            let mut settings = upgraded(f.settings, f.version);
            settings.list_known_browsers();
            // An earlier version's default File types, untouched, become today's (#208); a list
            // the user edited stays as it is.
            if let Some(types) = mdm_ipc::capture::upgraded_types(&settings.auto_types) {
                settings.auto_types = types.into();
            }
            Loaded {
                next_id: f.next_id.max(1),
                items: f.items,
                columns: f.columns,
                settings,
                queues: f.queues,
            }
        }
        None => empty,
    };
    (loaded, trouble)
}

/// The list file at `p`, if it reads and parses.
fn parse(p: &Path) -> Option<ListFile> {
    parse_bytes(&std::fs::read(p).ok()?)
}

/// A UTF-8 byte-order mark is tolerated (editors and PowerShell add one).
fn parse_bytes(bytes: &[u8]) -> Option<ListFile> {
    let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    serde_json::from_slice::<ListFile>(json).ok()
}

/// The list as this version (or a newer one) last saved it, which no older MDM writes (#3043).
pub(crate) fn newest_path(p: &Path) -> PathBuf {
    p.with_extension("json.newest.bak")
}

/// The version of MDM that saved `bytes` (its `saved_by`), read without reading the rest: a newer
/// MDM's list may not read here.
fn saved_by_of(bytes: &[u8]) -> Option<String> {
    #[derive(Deserialize)]
    struct Only {
        saved_by: Option<String>,
    }
    let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    serde_json::from_slice::<Only>(json).ok()?.saved_by
}

/// `a` is a newer version than `b` (`0.6.10` after `0.6.9`; a pre-release before its release).
fn newer_than(a: &str, b: &str) -> bool {
    crate::settingsio::newer_version(a, b)
}

/// The same download: the same address saved to the same file.
fn same_download(a: &Item, b: &Item) -> bool {
    a.url == b.url && a.dest == b.dest
}

/// How long after an older MDM put 0.6.0's list aside (it kept no copy of its own) its downloads
/// are still brought back: a copy older than that is left where it is.
const ASIDE_RECENT: u64 = 30 * 24 * 3600;

/// How many lists of an older MDM's ([`older_path`]) are kept: the newest ones.
const OLDER_KEPT: usize = 3;

/// The list as this version last saved it, when an older MDM couldn't read it and started a list
/// of its own (#3043): back, with the downloads the older one added. The older MDM's list is kept
/// beside it at the first save (`.older-<unix time>.bak`, [`write`]).
///
/// The copy is this version's ([`newest_path`]). An older MDM couldn't read the list when it put
/// one aside after the copy was saved, or when there is no list now: then the copy comes back,
/// settings included, whatever it holds; or, when the list put aside reads here, that list (an
/// MDM between, 0.6.0 say, went on with it after the copy was saved). Otherwise `list` is the latest, as it is: one the older
/// MDM read and went on with (its deletions stay), or one this version or a newer one saved,
/// which is all that is read then. A copy that doesn't read here (a newer MDM's) leaves `list` as
/// it is, unless the list put aside after it reads here.
///
/// A list 0.6.0 saved has no copy: when there is none, the newest one an older MDM put aside as
/// `.corrupt-<unix time>.bak` in the last [`ASIDE_RECENT`] that no 0.6.1 or later saved, and that
/// reads here, gives its downloads back to the list as it is (whose settings stay).
fn restore_newer(p: &Path, list: Option<ListFile>) -> Option<ListFile> {
    let ours = env!("CARGO_PKG_VERSION");
    let newest = newest_path(p);
    let copy_bytes = std::fs::read(&newest).ok();
    let copy_by = copy_bytes.as_deref().and_then(saved_by_of);
    if copy_by.as_deref().is_some_and(|v| newer_than(v, ours)) {
        newer_copy_held().lock().unwrap().insert(p.to_owned());
    }
    // Saved by this version or a newer one, and no newer MDM's copy since: the list is the latest.
    if let Some(by) = list.as_ref().and_then(|l| l.saved_by.as_deref())
        && !copy_by.as_deref().is_some_and(|c| newer_than(c, by))
    {
        return list;
    }
    let (copy, from, ours_copy) = match copy_bytes {
        Some(bytes) => {
            // Saved (to the second) before the older MDM put a list aside.
            let saved = std::fs::metadata(&newest)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(u64::MAX, |d| d.as_secs());
            let unread = aside_stamps(p).iter().any(|(stamp, _)| *stamp >= saved);
            if !(unread || list.is_none()) {
                return list;
            }
            // The list put aside is newer than the copy when it reads here: an MDM between this
            // one and the older one (0.6.0, or this version itself) went on with it after the copy
            // was saved. That list comes back, not the copy.
            match newest_aside(p) {
                Some((stamp, aside, at)) if stamp >= saved => (aside, at, true),
                _ => match parse_bytes(&bytes) {
                    Some(copy) => (copy, newest, true),
                    None => return list,
                },
            }
        }
        None => match newest_aside(p) {
            Some((stamp, copy, at))
                if now_stamp().saturating_sub(stamp) <= ASIDE_RECENT
                    && copy.saved_by.is_none()
                    && !copy.items.is_empty() =>
            {
                (copy, at, false)
            }
            _ => return list,
        },
    };
    let (back, kept, added) = merge(list.unwrap_or_default(), copy, ours_copy);
    tracing::warn!(
        "the list: an older MDM couldn't read it and started its own; {kept} downloads kept, \
         {added} brought back from {}",
        from.file_name()
            .map_or(String::new(), |n| n.to_string_lossy().into_owned()),
    );
    restored().lock().unwrap().insert(p.to_owned());
    Some(back)
}

/// The list an older MDM saved (`older`) and this version's copy of it, as one: what it gives back,
/// how many downloads were in the first, and how many came from the second.
///
/// The older MDM went on from a generation of this version's list that it could read when more
/// than one download is in both under the same id (the same address and file): its state of those
/// stays, as do its deletions, and the copy brings only the downloads saved after that generation
/// (an id above every one they share). Else the copy's list, and what the older one added.
/// `copy_settings` false (0.6.0's list put aside): the older list stays as it is, and only gets
/// the copy's downloads.
fn merge(older: ListFile, copy: ListFile, copy_settings: bool) -> (ListFile, usize, usize) {
    let shared: Vec<u64> = older
        .items
        .iter()
        .filter(|i| {
            copy.items
                .iter()
                .any(|c| c.id == i.id && same_download(c, i))
        })
        .map(|i| i.id)
        .collect();
    let (mut back, extra) = if shared.len() > 1 {
        let top = shared.iter().copied().max().unwrap_or(0);
        let mut back = older;
        if copy_settings {
            back.settings = copy.settings;
        }
        let extra: Vec<Item> = copy.items.into_iter().filter(|c| c.id > top).collect();
        (back, extra)
    } else if copy_settings {
        let items = older.items;
        (copy, items)
    } else {
        let items = copy.items;
        (older, items)
    };
    let mut next = back
        .next_id
        .max(back.items.iter().map(|i| i.id + 1).max().unwrap_or(1));
    let (mut added, kept) = (0, back.items.len());
    for mut i in extra {
        if back.items.iter().any(|c| same_download(c, &i)) {
            continue;
        }
        i.id = next;
        next += 1;
        added += 1;
        back.items.push(i);
    }
    back.next_id = next;
    (back, kept, added)
}

/// Lists brought back by [`restore_newer`] at this start: saved at once ([`restored_at_load`]),
/// and the list the older MDM saved is kept beside it then ([`write`]). A load that saves nothing
/// (the crash window's) leaves the files as they are.
fn restored() -> &'static Mutex<HashSet<PathBuf>> {
    static RESTORED: std::sync::OnceLock<Mutex<HashSet<PathBuf>>> = std::sync::OnceLock::new();
    RESTORED.get_or_init(Default::default)
}

/// Whether the list was brought back at load ([`restore_newer`]): the app saves it then.
pub fn restored_at_load() -> bool {
    path().is_some_and(|p| restored().lock().unwrap().contains(&p))
}

/// Where the list an older MDM saved is kept when this version's comes back in its place.
fn older_path(p: &Path, stamp: u64) -> PathBuf {
    p.with_extension(format!("json.older-{stamp}.bak"))
}

/// Before the first save of a list brought back ([`restored`]): the older MDM's list, still at
/// `p`, is kept beside it, and only the newest [`OLDER_KEPT`] of those stay.
fn keep_older(p: &Path) {
    if !restored().lock().unwrap().remove(p) || !p.exists() {
        return;
    }
    if let Err(e) = std::fs::copy(p, older_path(p, now_stamp())) {
        tracing::warn!("the list: the older version's list can't be kept aside ({e})");
    }
    let mut kept = older_lists(p);
    kept.sort_by_key(|(stamp, _)| std::cmp::Reverse(*stamp));
    for (_, f) in kept.into_iter().skip(OLDER_KEPT) {
        let _ = std::fs::remove_file(f);
    }
}

/// The files beside `p` named `<its name>.<mark><unix time>.bak`, with their times.
fn stamped(p: &Path, mark: &str) -> Vec<(u64, PathBuf)> {
    let (Some(dir), Some(name)) = (p.parent(), p.file_name()) else {
        return Vec::new();
    };
    let prefix = format!("{}.{mark}", name.to_string_lossy());
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let stamp = name
                .strip_prefix(&prefix)?
                .strip_suffix(".bak")?
                .parse()
                .ok()?;
            Some((stamp, e.path()))
        })
        .collect()
}

/// The older MDMs' lists kept beside `p` ([`older_path`]).
fn older_lists(p: &Path) -> Vec<(u64, PathBuf)> {
    stamped(p, "older-")
}

/// The copies an older MDM put aside as `.corrupt-<unix time>.bak`, with their times.
fn aside_stamps(p: &Path) -> Vec<(u64, PathBuf)> {
    stamped(p, "corrupt-")
}

/// The newest copy an older MDM put aside as `.corrupt-<unix time>.bak` (it couldn't read it) that
/// reads here: its time, the list, and where it is. A copy this version put aside (damaged)
/// doesn't read here either.
fn newest_aside(p: &Path) -> Option<(u64, ListFile, PathBuf)> {
    let mut found = aside_stamps(p);
    found.sort_by_key(|(stamp, _)| std::cmp::Reverse(*stamp));
    found.into_iter().find_map(|(stamp, f)| {
        let bytes = std::fs::read(&f).ok()?;
        // Whether it reads, without asking the keychain; then read for real.
        crate::secrets::prepared(|| parse_bytes(&bytes))?;
        Some((stamp, parse_bytes(&bytes)?, f))
    })
}

/// The list before the last save.
fn backup_path(p: &Path) -> PathBuf {
    p.with_extension("json.bak")
}

/// Older generations: `.1.bak` (at least `GENERATION_EVERY` old when replaced), `.2.bak`.
fn generation_path(p: &Path, n: u32) -> PathBuf {
    p.with_extension(format!("json.{n}.bak"))
}

/// Seconds since 1970: what a copy put aside is named after.
fn now_stamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Where a copy of the list at `p` that doesn't read is put aside: `<its name>.corrupt-<rest>`.
fn aside_path(p: &Path, rest: &str) -> PathBuf {
    p.with_extension(format!("json.corrupt-{rest}"))
}

/// Put `file`, which doesn't read, aside as `to`: renamed, or copied when another program holds
/// it open and Windows won't rename it. False when neither could be.
fn keep_aside(file: &Path, to: &Path) -> bool {
    let kept = std::fs::rename(file, to).or_else(|_| std::fs::copy(file, to).map(drop));
    if let Err(e) = &kept {
        tracing::warn!("the list: {} can't be put aside ({e})", file.display());
    }
    kept.is_ok()
}

/// The copies of the list at `p` put aside because they didn't read ([`aside_path`]), this
/// version's copy for older versions ([`newest_path`]) and the older versions' lists kept beside
/// it ([`older_path`]). Their sign-ins stay in the keychain while they are there (secrets.rs).
pub(crate) fn put_aside(p: &Path) -> std::io::Result<Vec<PathBuf>> {
    let (Some(dir), Some(name)) = (
        p.parent(),
        aside_path(p, "").file_name().map(|n| n.to_owned()),
    ) else {
        return Ok(Vec::new());
    };
    let name = name.to_string_lossy().into_owned();
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with(&name) && entry.file_type()?.is_file() {
            found.push(entry.path());
        }
    }
    // The copy for going back to an older MDM and forward again (#3043): a newer version's may
    // name sign-ins this list doesn't; and the older MDMs' lists kept when it came back, whose
    // settings may name some too.
    let newest = newest_path(p);
    if newest.is_file() {
        found.push(newest);
    }
    found.extend(older_lists(p).into_iter().map(|(_, f)| f));
    Ok(found)
}

/// The newest generation of the list at `p` that parses. One that doesn't is put aside under
/// `stamp`, as the list itself is: the saves that follow rotate the generations, and would write
/// over what may be the only other copy of it.
fn generation_or_aside(p: &Path, stamp: u64) -> Option<ListFile> {
    let mut newest = None;
    for (n, g) in [backup_path(p), generation_path(p, 1), generation_path(p, 2)]
        .iter()
        .enumerate()
    {
        let Ok(bytes) = std::fs::read(g) else {
            continue;
        };
        // Past the newest, only whether it reads: its sign-ins aren't asked of the keychain.
        let list = match newest {
            None => parse_bytes(&bytes),
            Some(_) => crate::secrets::prepared(|| parse_bytes(&bytes)),
        };
        match list {
            Some(list) => newest = newest.or(Some(list)),
            None => {
                keep_aside(g, &aside_path(p, &format!("{stamp}.gen{n}.bak")));
            }
        }
    }
    newest
}

fn newest_generation(p: &Path) -> Option<ListFile> {
    [backup_path(p), generation_path(p, 1), generation_path(p, 2)]
        .iter()
        .find_map(|g| parse(g))
}

/// Before a save: the current list becomes `.bak`, and every `GENERATION_EVERY` (when it
/// changed) also `.1.bak`, the old `.1.bak` moving to `.2.bak`. Only a list that parses is kept:
/// a damaged file never replaces a good generation.
///
/// `previous` is the list as last written or loaded (it was a valid list then): the file isn't
/// read again, which Acronis Active Protection counts as the first half of a ransomware's
/// "read, then replace". Without it, the file is read and must parse.
fn keep_generations(p: &Path, previous: Option<&[u8]>) {
    let current: Cow<[u8]> = match previous {
        Some(bytes) => Cow::Borrowed(bytes),
        None => {
            let Ok(bytes) = std::fs::read(p) else {
                return;
            };
            // Read as it is on the disk: its keychain references aren't opened (secrets.rs),
            // which would ask the keychain on every save, and on the window's thread at the last
            // one.
            if crate::secrets::prepared(|| parse_bytes(&bytes)).is_none() {
                return;
            }
            Cow::Owned(bytes)
        }
    };
    let current = &*current;
    let hash = std::cell::LazyCell::new(|| hash_of(current));
    let _ = std::fs::write(backup_path(p), current);
    let (g1, g2) = (generation_path(p, 1), generation_path(p, 2));
    let g1_age = std::fs::metadata(&g1)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok());
    // Changed since `.1.bak` was written: by what this process wrote there, else (after a
    // start, before it has) by reading it.
    let written = || remembered_lists().lock().unwrap().get(p)?.first_gen;
    let changed = || match written() {
        Some(h) => h != *hash,
        None => std::fs::read(&g1).ok().as_deref() != Some(current),
    };
    let due = match g1_age {
        None => true,
        Some(age) => age >= GENERATION_EVERY && changed(),
    };
    if due {
        if g1.exists() {
            let _ = std::fs::rename(&g1, &g2);
        }
        if std::fs::write(&g1, current).is_ok() {
            remembered_lists()
                .lock()
                .unwrap()
                .entry(p.to_owned())
                .or_default()
                .first_gen = Some(*hash);
        }
    }
}

/// The list written here and now (tests; the app hands it to its [`Saver`]).
#[cfg(test)]
pub(crate) fn save_to(
    p: &Path,
    next_id: u64,
    items: &[Item],
    columns: &Layout,
    settings: &Settings,
    queues: &[Queue],
) -> std::io::Result<()> {
    let json = encode(p, next_id, items, columns, settings, queues)?;
    write(p, &json)
}

/// The list as it is written (refused when it couldn't be read at start: not overwritten).
fn encode(
    p: &Path,
    next_id: u64,
    items: &[Item],
    columns: &Layout,
    settings: &Settings,
    queues: &[Queue],
) -> std::io::Result<Vec<u8>> {
    if blocked().lock().unwrap().contains(p) {
        return Err(std::io::Error::other(
            "the download list could not be read at start; not overwriting it",
        ));
    }
    #[derive(Serialize)]
    struct ListRef<'a> {
        version: u32,
        saved_by: &'static str,
        next_id: u64,
        items: Vec<&'a Item>,
        columns: &'a Layout,
        settings: &'a Settings,
        queues: &'a [Queue],
    }
    // A private window's downloads live in memory only, as the browser keeps them, unless
    // Options → General → "Keep private-window downloads in the list" is on: then they are
    // saved like any other (their request context, cookies included, is never written: memory
    // only for every download). Read back, a row is no longer private in memory but keeps its
    // saved private-window mark (`Item::private_window`), which keeps it apart from normal
    // windows' downloads; so turning the option off later leaves the rows already saved, and a
    // private row of this session goes from the next save.
    let keep_private = settings.keep_private_downloads;
    // The secrets as the disk keeps them: keychain references, or sealed (secrets.rs, #44).
    let settings = &settings.for_disk();
    crate::secrets::prepared(|| {
        serde_json::to_vec_pretty(&ListRef {
            version: VERSION,
            saved_by: env!("CARGO_PKG_VERSION"),
            next_id,
            items: items
                .iter()
                .filter(|i| keep_private || !i.context.private)
                .collect(),
            columns,
            settings,
            queues,
        })
    })
    .map_err(std::io::Error::other)
}

/// Write the encoded list: the earlier ones kept as generations, the new one atomically (and
/// flushed to the disk: slow while a big download writes, hence [`Saver`]).
fn write(p: &Path, json: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = p.parent() {
        mdm_ipc::private_dir(dir)?;
    }
    // A list brought back after an older MDM couldn't read it (#3043): the older one's list,
    // still in its place, is kept beside it first.
    keep_older(p);
    keep_generations(p, remembered(p).as_deref());
    // Its copy for going back to an older MDM (#3043), first: a save cut short leaves the copy
    // newer than the list, never older. Unless a newer MDM's copy is there.
    if !newer_copy_held().lock().unwrap().contains(p)
        && let Err(e) = mdm_ipc::private_write(&newest_path(p), json)
    {
        tracing::warn!("the list: its copy for older versions can't be written ({e})");
    }
    // The list holds the saved logins: its owner's only (the folder too).
    mdm_ipc::private_write(p, json)?;
    remember(p, json);
    // On the disk now: keychain entries it no longer names can go, but those a copy of it put
    // aside still names.
    crate::secrets::vault().after_write_of(p);
    Ok(())
}

/// Saves the list on a thread of its own. The write ends with a flush to the disk, which waited
/// for every byte a big download had written meanwhile: on the window's thread it froze MDM for
/// seconds (a crash report caught it: "freeze in store::save"). The newest list waiting replaces
/// an older one not yet written. Any file the window keeps saving goes the same way
/// ([`Saver::writing`]): Windows holding every write on C: for a shadow copy held the window
/// with it (#513).
pub struct Saver {
    shared: std::sync::Arc<(std::sync::Mutex<SaverState>, std::sync::Condvar)>,
}

#[derive(Default)]
struct SaverState {
    /// What to write next, and its number ([`SaverState::queued`] then).
    waiting: Option<(std::path::PathBuf, Vec<u8>, u64)>,
    writing: bool,
    /// The [`Saver`] is gone: its thread ends once nothing waits.
    closed: bool,
    /// The last write's outcome, not yet taken.
    outcome: Option<Result<(), String>>,
    /// How many lists were handed over; the number of the last one written, and how that went
    /// ([`Written`]: a list handed over later is written in its place, and holds what it held).
    queued: u64,
    written: u64,
    written_error: Option<String>,
}

/// The list as handed to the saver at one moment ([`Saver::last_queued`]): whether it (or a newer
/// one, written in its place) is on the disk now. A download's files move only once the list
/// that names their new place is saved (#1739).
pub struct Written {
    shared: std::sync::Arc<(std::sync::Mutex<SaverState>, std::sync::Condvar)>,
    number: u64,
}

impl Written {
    /// Wait until that list, or a newer one, is written: how its write went. A saver that
    /// writes nothing for two minutes counts as failed (its thread gone, a disk that holds it).
    pub fn wait(&self) -> Result<(), String> {
        let (lock, cv) = &*self.shared;
        let s = lock.lock().unwrap_or_else(|e| e.into_inner());
        let (s, timeout) = cv
            .wait_timeout_while(s, std::time::Duration::from_secs(120), |s| {
                s.written < self.number
            })
            .unwrap_or_else(|e| e.into_inner());
        if timeout.timed_out() && s.written < self.number {
            return Err("the download list was not saved in time".into());
        }
        s.written_error.clone().map_or(Ok(()), Err)
    }
}

impl Saver {
    /// The download list's.
    pub fn new() -> Saver {
        Saver::writing("list saver", write)
    }

    /// A saver thread of its own, `name`, writing what it is handed with `write` (the RSS feeds',
    /// rss.rs).
    pub fn writing(name: &str, write: fn(&Path, &[u8]) -> std::io::Result<()>) -> Saver {
        let shared = std::sync::Arc::new((
            std::sync::Mutex::new(SaverState::default()),
            std::sync::Condvar::new(),
        ));
        let worker = shared.clone();
        let _ = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let (lock, cv) = &*worker;
                loop {
                    let (p, json, number) = {
                        let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
                        while s.waiting.is_none() {
                            if s.closed {
                                return;
                            }
                            s = cv.wait(s).unwrap_or_else(|e| e.into_inner());
                        }
                        s.writing = true;
                        s.waiting.take().expect("checked")
                    };
                    let r = write(&p, &json).map_err(|e| e.to_string());
                    let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
                    s.writing = false;
                    s.written = number;
                    s.written_error = r.clone().err();
                    s.outcome = Some(r);
                    cv.notify_all();
                }
            });
        Saver { shared }
    }

    /// Hand the list to the saver thread; an error here is one of encoding (the list refused).
    pub fn save(
        &self,
        next_id: u64,
        items: &[Item],
        columns: &Layout,
        settings: &Settings,
        queues: &[Queue],
    ) -> std::io::Result<()> {
        let Some(p) = path() else { return Ok(()) };
        let json = encode(&p, next_id, items, columns, settings, queues)?;
        self.queue(p, json);
        Ok(())
    }

    /// Hand `json` to the saver thread, to be written as `p`.
    pub fn queue(&self, p: std::path::PathBuf, json: Vec<u8>) {
        let (lock, cv) = &*self.shared;
        let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
        s.queued += 1;
        s.waiting = Some((p, json, s.queued));
        cv.notify_all();
    }

    /// The list handed over last ([`Saver::save`]), to wait for on another thread.
    pub fn last_queued(&self) -> Written {
        let number = self
            .shared
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .queued;
        Written {
            shared: self.shared.clone(),
            number,
        }
    }

    /// The outcome of the last write, once.
    pub fn outcome(&self) -> Option<Result<(), String>> {
        self.shared
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .outcome
            .take()
    }

    /// Wait until nothing is waiting or being written (MDM closing), or until `deadline` (the
    /// session ending, which can't wait for a disk that holds its writes). True when all of it
    /// was written.
    pub fn flush_until(&self, deadline: Option<std::time::Instant>) -> bool {
        let (lock, cv) = &*self.shared;
        let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
        while s.waiting.is_some() || s.writing {
            s = match deadline {
                None => cv.wait(s).unwrap_or_else(|e| e.into_inner()),
                Some(d) => {
                    let left = d.saturating_duration_since(std::time::Instant::now());
                    if left.is_zero() {
                        return false;
                    }
                    cv.wait_timeout(s, left)
                        .unwrap_or_else(|e| e.into_inner())
                        .0
                }
            };
        }
        true
    }
}

impl Drop for Saver {
    /// The thread writes what it was handed, then ends. Never waits for it
    /// ([`Saver::flush_until`] does).
    fn drop(&mut self) {
        let (lock, cv) = &*self.shared;
        lock.lock().unwrap_or_else(|e| e.into_inner()).closed = true;
        cv.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdm_engine::state::{ResumeState, state_path};

    fn empty() -> Loaded {
        Loaded {
            next_id: 1,
            items: Vec::new(),
            columns: None,
            settings: Settings::default(),
            queues: Vec::new(),
        }
    }

    #[test]
    fn the_saver_writes_the_newest_list_off_the_calling_thread() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let layout = crate::list::ListState::default().layout();
        let saver = Saver::new();
        for id in [3, 5] {
            let json = encode(&p, id, &[], &layout, &Settings::default(), &[]).unwrap();
            saver.queue(p.clone(), json);
        }
        assert!(saver.flush_until(None));
        assert_eq!(saver.outcome(), Some(Ok(())));
        assert_eq!(load_from(&p, empty()).next_id, 5);
    }

    /// A saver dropped right after a list was handed over still writes it.
    #[test]
    fn a_dropped_saver_writes_what_it_was_handed() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let layout = crate::list::ListState::default().layout();
        let saver = Saver::new();
        let json = encode(&p, 9, &[], &layout, &Settings::default(), &[]).unwrap();
        saver.queue(p.clone(), json);
        let written = saver.last_queued();
        drop(saver);
        written.wait().unwrap();
        assert_eq!(load_from(&p, empty()).next_id, 9);
    }

    /// #1739: a list handed over can be waited for on another thread, until it (or a newer one)
    /// is on the disk; a write that failed says so.
    #[test]
    fn a_list_handed_over_can_be_waited_for() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let layout = crate::list::ListState::default().layout();
        let saver = Saver::new();
        let json = encode(&p, 7, &[], &layout, &Settings::default(), &[]).unwrap();
        saver.queue(p.clone(), json);
        let written = saver.last_queued();
        std::thread::spawn(move || written.wait())
            .join()
            .unwrap()
            .unwrap();
        assert_eq!(
            load_from(&p, empty()).next_id,
            7,
            "on the disk once waited for"
        );
        fn refused(_: &Path, _: &[u8]) -> std::io::Result<()> {
            Err(std::io::Error::other("disk full"))
        }
        let failing = Saver::writing("failing saver", refused);
        failing.queue(p.clone(), b"{}".to_vec());
        let e = failing.last_queued().wait().unwrap_err();
        assert!(e.contains("disk full"), "{e}");
    }

    /// #513: handing a file to a saver never waits for the disk (Windows held every write on C:
    /// for 8 s while it made a shadow copy, and the window with them when it wrote itself); it
    /// is written once the disk lets go, the newest handed over.
    #[test]
    fn a_saver_hands_over_at_once_while_the_disk_holds_its_writes() {
        use std::sync::{Condvar, Mutex};
        static HELD: (Mutex<bool>, Condvar) = (Mutex::new(true), Condvar::new());
        fn held_write(p: &Path, bytes: &[u8]) -> std::io::Result<()> {
            let (held, cv) = &HELD;
            let mut held = held.lock().unwrap();
            while *held {
                held = cv.wait(held).unwrap();
            }
            crate::rss::write(p, bytes)
        }
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("rss.json");
        let saver = Saver::writing("test saver", held_write);
        let start = std::time::Instant::now();
        for n in 0..50u8 {
            saver.queue(p.clone(), vec![b'0' + n % 10]);
        }
        assert!(start.elapsed() < Duration::from_secs(1));
        assert!(
            !p.exists() && saver.outcome().is_none(),
            "the disk holds it"
        );
        // The session's end waits for it only until its deadline.
        let waited = std::time::Instant::now();
        assert!(!saver.flush_until(Some(waited + Duration::from_millis(100))));
        assert!(waited.elapsed() < Duration::from_secs(5));
        *HELD.0.lock().unwrap() = false;
        HELD.1.notify_all();
        assert!(saver.flush_until(Some(std::time::Instant::now() + Duration::from_secs(30))));
        assert_eq!(saver.outcome(), Some(Ok(())));
        assert_eq!(std::fs::read(&p).unwrap(), b"9");
    }

    #[test]
    fn a_damaged_list_falls_back_to_the_previous_generation() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let layout = crate::list::ListState::default().layout();
        save_to(&p, 7, &[], &layout, &Settings::default(), &[]).unwrap();
        save_to(&p, 9, &[], &layout, &Settings::default(), &[]).unwrap();
        assert_eq!(load_from(&p, empty()).next_id, 9);
        std::fs::write(&p, b"{ not json").unwrap();
        let back = load_from(&p, empty());
        assert_eq!(
            back.next_id, 7,
            "the backup holds the generation before the last save"
        );
        let kept = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().contains(".corrupt-"));
        assert!(kept, "damaged file kept aside");
    }

    /// A list cut short (power lost in the middle of a write) is told at the start: an earlier
    /// copy is open, and the damaged file's name is said. A good list says nothing.
    #[test]
    fn a_list_cut_short_is_told_and_the_earlier_copy_opens() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let layout = crate::list::ListState::default().layout();
        save_to(&p, 3, &[], &layout, &Settings::default(), &[]).unwrap();
        save_to(&p, 4, &[], &layout, &Settings::default(), &[]).unwrap();
        assert_eq!(load_from_noted(&p, empty()).1, None);
        let whole = std::fs::read(&p).unwrap();
        std::fs::write(&p, &whole[..whole.len() / 2]).unwrap();
        let (back, trouble) = load_from_noted(&p, empty());
        assert_eq!(back.next_id, 3);
        let Some(Trouble::Damaged { kept, copy: true }) = trouble else {
            panic!("{trouble:?}");
        };
        assert!(kept.contains(".corrupt-") && dir.path().join(&kept).exists());
    }

    /// With no earlier copy either, the list starts empty, and says so and where the damaged
    /// one is.
    #[test]
    fn a_damaged_list_with_no_copy_starts_empty_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        std::fs::write(&p, b"{ not json").unwrap();
        let (back, trouble) = load_from_noted(&p, empty());
        assert!(back.items.is_empty());
        let Some(Trouble::Damaged { kept, copy: false }) = trouble else {
            panic!("{trouble:?}");
        };
        assert!(kept.contains(".corrupt-"));
        assert!(
            Trouble::Damaged { kept, copy: false }
                .said()
                .contains("empty list")
        );
    }

    /// #69: a playlist of thousands, one download each: the list is encoded (on the window's
    /// thread, at most once a second) and read back quickly. Measured, printed with
    /// `--nocapture`; the bound is loose for debug builds. The bound is on the processor time
    /// the encoding used, the work it costs the window's thread: the clock also counts the time
    /// a busy computer kept the thread waiting for a processor (0.12 s of work took 5.3 s by the
    /// clock beside 512 busy threads and other tests).
    #[test]
    fn a_list_of_thousands_saves_and_loads_quickly() {
        #[cfg(unix)]
        use crate::unix::thread_cpu_time;
        #[cfg(windows)]
        use crate::win32::thread_cpu_time;
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let layout = crate::list::ListState::default().layout();
        let items: Vec<Item> = (1..=6000u64)
            .map(|id| {
                let url =
                    url::Url::parse(&format!("https://www.youtube.com/watch?v=v{id:010}")).unwrap();
                let dest = dir
                    .path()
                    .join("A long playlist")
                    .join(format!("Video number {id} of a long playlist.mp4"));
                let mut i = Item::new(id, url, dest, crate::model::Category::Video);
                i.note("Added from a playlist (yt-dlp)");
                i.video = Some(crate::model::VideoSpec {
                    selector: "bv*[height<=1080]+ba/b[height<=1080]".into(),
                    subs: Default::default(),
                    external_subs: Vec::new(),
                    parts: Vec::new(),
                    named: false,
                    chapter_files: Vec::new(),
                    duration: None,
                    part: None,
                    container: Default::default(),
                });
                i
            })
            .collect();
        let t = std::time::Instant::now();
        let work = thread_cpu_time();
        let json = encode(&p, 6001, &items, &layout, &Settings::default(), &[]).unwrap();
        let encoded = t.elapsed();
        let encoding_work = thread_cpu_time() - work;
        write(&p, &json).unwrap();
        let written = t.elapsed() - encoded;
        let t = std::time::Instant::now();
        assert!(parse_bytes(&json).is_some());
        let parsed = t.elapsed();
        let t = std::time::Instant::now();
        let _ = std::fs::read(&p).unwrap();
        let first_read = t.elapsed();
        let t = std::time::Instant::now();
        let back = load_from(&p, empty());
        let loaded = t.elapsed();
        println!("first read of the new file (an antivirus may scan it): {first_read:?}");
        assert_eq!(back.items.len(), 6000);
        println!(
            "6000 downloads: {} KB, encoded in {encoded:?} ({encoding_work:?} of processor time), written in {written:?}; parsed in {parsed:?}, loaded (parse and checks) in {loaded:?}",
            json.len() / 1024
        );
        assert!(
            encoding_work < Duration::from_secs(3),
            "{encoding_work:?} of processor time ({encoded:?} by the clock)"
        );
    }

    fn save_n(p: &Path, n: u64) {
        let layout = crate::list::ListState::default().layout();
        save_to(p, n, &[], &layout, &Settings::default(), &[]).unwrap();
    }

    /// A normal download (1) and a private window's (2), each with the browser's cookies.
    fn normal_and_private(dir: &Path) -> Vec<Item> {
        [(1, false), (2, true)]
            .into_iter()
            .map(|(id, private)| {
                let url = url::Url::parse(&format!("https://files.example.com/f{id}.zip")).unwrap();
                let mut i = Item::new(
                    id,
                    url,
                    dir.join(format!("f{id}.zip")),
                    crate::model::Category::Compressed,
                );
                i.context.private = private;
                i.private_window = private;
                i.context.cookies = Some(format!("sid=secret{id}"));
                i
            })
            .collect()
    }

    fn saved_ids(p: &Path) -> Vec<u64> {
        load_from(p, empty()).items.iter().map(|i| i.id).collect()
    }

    /// Downloads `names` (`a.zip`...) with ids from `first`.
    fn downloads(dir: &Path, names: &[&str], first: u64) -> Vec<Item> {
        names
            .iter()
            .zip(first..)
            .map(|(name, id)| {
                let url = url::Url::parse(&format!("https://files.example.com/{name}")).unwrap();
                Item::new(id, url, dir.join(name), crate::model::Category::Compressed)
            })
            .collect()
    }

    fn names(items: &[Item]) -> Vec<String> {
        let mut n: Vec<String> = items.iter().map(|i| i.file_name.clone()).collect();
        n.sort();
        n
    }

    /// The list as an MDM older than 0.6.1 writes it: no `saved_by`.
    fn older_list(p: &Path, items: &[Item]) {
        let next = items.iter().map(|i| i.id + 1).max().unwrap_or(1);
        let json = serde_json::json!({ "next_id": next, "version": 2, "items": items });
        std::fs::write(p, serde_json::to_vec_pretty(&json).unwrap()).unwrap();
    }

    /// What 0.5.2 does with a list it can't read: puts it aside as `.corrupt-<time>.bak`, then
    /// saves a list of its own (`items`, what was added there). `went_on`: it read a generation
    /// instead, and its list holds that generation's downloads too.
    fn older_mdm_cant_read(p: &Path, items: &[Item]) {
        let aside = aside_path(p, &format!("{}.bak", now_stamp()));
        std::fs::rename(p, &aside).unwrap();
        older_list(p, items);
        forget(p);
    }

    /// #3043: 0.6.x, then 0.5.2 (which can't read 0.6's list and starts an empty one, where a
    /// download is added), then 0.6.x again: the list is back, with the download 0.5.2 added.
    #[test]
    fn going_back_to_an_older_mdm_that_cant_read_the_list_doesnt_lose_it() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let layout = crate::list::ListState::default().layout();
        let settings = Settings {
            language: Some("de".into()),
            ..Settings::default()
        };
        let ours = downloads(dir.path(), &["a.zip", "b.zip", "c.zip"], 1);
        save_to(&p, 4, &ours, &layout, &settings, &[]).unwrap();
        older_mdm_cant_read(&p, &downloads(dir.path(), &["d.zip"], 1));
        let back = load_from(&p, empty());
        assert_eq!(names(&back.items), ["a.zip", "b.zip", "c.zip", "d.zip"]);
        let mut ids: Vec<u64> = back.items.iter().map(|i| i.id).collect();
        ids.dedup();
        assert_eq!(
            ids.len(),
            4,
            "every download keeps an id of its own: {ids:?}"
        );
        assert!(back.next_id > *ids.iter().max().unwrap());
        assert_eq!(
            back.settings.language.as_deref(),
            Some("de"),
            "this version's settings come back too"
        );
        // Saved, the next start finds it as it is: nothing added twice, nothing put aside again.
        save_to(&p, back.next_id, &back.items, &layout, &back.settings, &[]).unwrap();
        forget(&p);
        let again = load_from(&p, empty());
        assert_eq!(names(&again.items), ["a.zip", "b.zip", "c.zip", "d.zip"]);
        let older = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".older-"))
            .count();
        assert_eq!(older, 1, "the older version's list is kept beside it, once");
    }

    /// The reporter's own path (#3370): 0.6.0 saved the list (no copy, no `saved_by`), 0.5.2
    /// couldn't read it and put it aside; this version takes it back from there.
    #[test]
    fn a_list_0_6_0_saved_comes_back_from_the_older_mdms_aside_copy() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        older_list(&p, &downloads(dir.path(), &["a.zip", "b.zip"], 1));
        older_mdm_cant_read(&p, &downloads(dir.path(), &["d.zip"], 1));
        let back = load_from(&p, empty());
        assert_eq!(names(&back.items), ["a.zip", "b.zip", "d.zip"]);
    }

    /// 0.6.0's list put aside long ago (past `ASIDE_RECENT`) is left where it is: nothing comes
    /// back from it into a list used since.
    #[test]
    fn a_list_put_aside_long_ago_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        older_list(&p, &downloads(dir.path(), &["a.zip", "b.zip"], 1));
        let long_ago = now_stamp() - ASIDE_RECENT - 3600;
        std::fs::rename(&p, aside_path(&p, &format!("{long_ago}.bak"))).unwrap();
        older_list(&p, &downloads(dir.path(), &["d.zip"], 1));
        assert_eq!(names(&load_from(&p, empty()).items), ["d.zip"]);
    }

    /// An older MDM that could read the list went on with it: what it deleted stays deleted, and
    /// nothing is brought back.
    #[test]
    fn a_list_the_older_mdm_read_is_kept_as_it_saved_it() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let layout = crate::list::ListState::default().layout();
        let ours = downloads(dir.path(), &["a.zip", "b.zip", "c.zip"], 1);
        save_to(&p, 4, &ours, &layout, &Settings::default(), &[]).unwrap();
        let mut theirs = downloads(dir.path(), &["a.zip", "b.zip"], 1);
        theirs.extend(downloads(dir.path(), &["d.zip"], 4));
        older_list(&p, &theirs);
        forget(&p);
        assert_eq!(
            names(&load_from(&p, empty()).items),
            ["a.zip", "b.zip", "d.zip"]
        );
    }

    /// The older MDM couldn't read the list but read an older generation, and went on from it:
    /// its state of those downloads stays, and the ones added since that generation come back.
    #[test]
    fn going_on_from_an_older_generation_brings_back_what_it_lacked() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let layout = crate::list::ListState::default().layout();
        let ours = downloads(dir.path(), &["a.zip", "b.zip", "c.zip"], 1);
        save_to(&p, 3, &ours[..2], &layout, &Settings::default(), &[]).unwrap();
        save_to(&p, 4, &ours, &layout, &Settings::default(), &[]).unwrap();
        let mut theirs = downloads(dir.path(), &["a.zip", "b.zip"], 1);
        theirs[0].status = Status::Complete;
        theirs.extend(downloads(dir.path(), &["d.zip"], 3));
        older_mdm_cant_read(&p, &theirs);
        let back = load_from(&p, empty());
        assert_eq!(names(&back.items), ["a.zip", "b.zip", "c.zip", "d.zip"]);
        let a = back.items.iter().find(|i| i.file_name == "a.zip").unwrap();
        assert_eq!(
            a.status,
            Status::Complete,
            "the older version's state of it"
        );
    }

    /// Every way of going back and forth keeps every download: the older MDM reads the list or
    /// not, deletes one of ours or not, adds one or not. Only a download it read and deleted is
    /// gone after.
    #[test]
    fn going_back_and_forth_never_loses_a_download() {
        for reads in [true, false] {
            for deletes in [true, false] {
                for adds in [true, false] {
                    let dir = tempfile::tempdir().unwrap();
                    let p = dir.path().join("downloads.json");
                    let layout = crate::list::ListState::default().layout();
                    let ours = downloads(dir.path(), &["a.zip", "b.zip", "c.zip"], 1);
                    save_to(&p, 4, &ours, &layout, &Settings::default(), &[]).unwrap();
                    let mut theirs = if reads {
                        downloads(dir.path(), &["a.zip", "b.zip", "c.zip"], 1)
                    } else {
                        Vec::new()
                    };
                    if reads && deletes {
                        theirs.retain(|i| i.file_name != "b.zip");
                    }
                    let first = if reads { 4 } else { 1 };
                    if adds {
                        theirs.extend(downloads(dir.path(), &["d.zip"], first));
                    }
                    if reads {
                        older_list(&p, &theirs);
                        forget(&p);
                    } else {
                        older_mdm_cant_read(&p, &theirs);
                    }
                    let mut want = vec!["a.zip", "b.zip", "c.zip"];
                    if reads && deletes {
                        want.retain(|n| *n != "b.zip");
                    }
                    if adds {
                        want.push("d.zip");
                    }
                    let got = names(&load_from(&p, empty()).items);
                    assert_eq!(got, want, "reads {reads}, deletes {deletes}, adds {adds}");
                }
            }
        }
    }

    /// #3043 review: a list with no downloads but settings 0.5.2 couldn't read (a debrid
    /// account) comes back too, settings and all: 0.5.2's defaults don't replace them.
    #[test]
    fn a_list_without_downloads_comes_back_with_its_settings() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let layout = crate::list::ListState::default().layout();
        let settings = Settings {
            language: Some("de".into()),
            ..Settings::default()
        };
        save_to(&p, 1, &[], &layout, &settings, &[]).unwrap();
        older_mdm_cant_read(&p, &[]);
        let back = load_from(&p, empty());
        assert_eq!(back.settings.language.as_deref(), Some("de"));
    }

    /// The older MDM went on from a generation and deleted a download there: it stays deleted,
    /// the one saved after that generation comes back, and this version's settings stay.
    #[test]
    fn going_on_from_a_generation_keeps_what_was_deleted_there() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let layout = crate::list::ListState::default().layout();
        let settings = Settings {
            language: Some("de".into()),
            ..Settings::default()
        };
        let ours = downloads(dir.path(), &["a.zip", "b.zip", "c.zip", "e.zip"], 1);
        save_to(&p, 5, &ours, &layout, &settings, &[]).unwrap();
        // Its generation held a, b and c; b deleted there, d added.
        let mut theirs = downloads(dir.path(), &["a.zip", "b.zip", "c.zip"], 1);
        theirs.retain(|i| i.file_name != "b.zip");
        theirs.extend(downloads(dir.path(), &["d.zip"], 4));
        older_mdm_cant_read(&p, &theirs);
        let back = load_from(&p, empty());
        assert_eq!(names(&back.items), ["a.zip", "c.zip", "d.zip", "e.zip"]);
        assert_eq!(back.settings.language.as_deref(), Some("de"));
    }

    /// A `.corrupt` copy is taken only for a list 0.6.0 saved: not when this version's copy is
    /// there (even one that doesn't read here, a newer MDM's), nor one a later version saved.
    #[test]
    fn a_corrupt_copy_is_taken_only_for_0_6_0s_list() {
        // A newer MDM's copy that doesn't read here, and a copy put aside before it was saved
        // (one already brought back, say): not taken.
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        std::fs::write(
            newest_path(&p),
            br#"{ "saved_by": "99.0.0", "next_id": "x" }"#,
        )
        .unwrap();
        older_list(&p, &downloads(dir.path(), &["a.zip", "b.zip"], 1));
        let before = now_stamp() - 3600;
        std::fs::rename(&p, aside_path(&p, &format!("{before}.bak"))).unwrap();
        older_list(&p, &downloads(dir.path(), &["d.zip"], 1));
        assert_eq!(names(&load_from(&p, empty()).items), ["d.zip"]);
        // Review N2: the newer MDM's copy, then this version for a while (a, b), then 0.5.2
        // couldn't read that list and put it aside after the copy: the list this version left
        // comes back.
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        std::fs::write(
            newest_path(&p),
            br#"{ "saved_by": "99.0.0", "next_id": "x" }"#,
        )
        .unwrap();
        older_list(&p, &downloads(dir.path(), &["a.zip", "b.zip"], 1));
        older_mdm_cant_read(&p, &downloads(dir.path(), &["d.zip"], 1));
        assert_eq!(
            names(&load_from(&p, empty()).items),
            ["a.zip", "b.zip", "d.zip"]
        );
        // A copy put aside that this version (or a later one) saved, and no copy of its own.
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let layout = crate::list::ListState::default().layout();
        let ours = downloads(dir.path(), &["a.zip", "b.zip"], 1);
        save_to(&p, 3, &ours, &layout, &Settings::default(), &[]).unwrap();
        std::fs::remove_file(newest_path(&p)).unwrap();
        older_mdm_cant_read(&p, &downloads(dir.path(), &["d.zip"], 1));
        assert_eq!(names(&load_from(&p, empty()).items), ["d.zip"]);
    }

    /// The older MDM's list is kept at the first save of the list brought back, not at a load
    /// that saves nothing (the crash window's), and only the newest few of those stay. The
    /// keychain keeps what they name.
    #[test]
    fn the_older_list_is_kept_once_and_only_the_newest_few() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let layout = crate::list::ListState::default().layout();
        let ours = downloads(dir.path(), &["a.zip", "b.zip"], 1);
        save_to(&p, 3, &ours, &layout, &Settings::default(), &[]).unwrap();
        for stamp in [100, 200, 300, 400] {
            std::fs::write(older_path(&p, stamp), b"{}").unwrap();
        }
        older_mdm_cant_read(&p, &downloads(dir.path(), &["d.zip"], 1));
        let _ = load_from(&p, empty());
        restored().lock().unwrap().remove(&p);
        let back = load_from(&p, empty());
        assert_eq!(older_lists(&p).len(), 4, "loads alone keep nothing more");
        save_to(&p, back.next_id, &back.items, &layout, &back.settings, &[]).unwrap();
        let mut kept: Vec<u64> = older_lists(&p).into_iter().map(|(s, _)| s).collect();
        kept.sort();
        assert_eq!(kept.len(), OLDER_KEPT);
        assert!(kept[..2] == [300, 400], "the newest stay: {kept:?}");
        let held = put_aside(&p).unwrap();
        assert!(
            older_lists(&p).iter().all(|(_, f)| held.contains(f)),
            "the keychain keeps what they name"
        );
    }

    /// #3043 review N1: 0.6.1 saved its copy, then 0.6.0 went on with the list for a while (x
    /// added, y deleted), then 0.5.2 couldn't read it and put it aside. The list 0.6.0 left (put
    /// aside after the copy, and it reads here) comes back, not the older copy: x stays, y
    /// stays deleted, and 0.5.2's download is added.
    #[test]
    fn a_list_put_aside_after_the_copy_comes_back_instead_of_the_copy() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let layout = crate::list::ListState::default().layout();
        let ours = downloads(dir.path(), &["a.zip", "b.zip", "y.zip"], 1);
        save_to(&p, 4, &ours, &layout, &Settings::default(), &[]).unwrap();
        // 0.6.0 (no `saved_by`, no copy written): y deleted, x added.
        let mut theirs = downloads(dir.path(), &["a.zip", "b.zip"], 1);
        theirs.extend(downloads(dir.path(), &["x.zip"], 4));
        older_list(&p, &theirs);
        forget(&p);
        older_mdm_cant_read(&p, &downloads(dir.path(), &["d.zip"], 1));
        let back = load_from(&p, empty());
        assert_eq!(names(&back.items), ["a.zip", "b.zip", "d.zip", "x.zip"]);
    }

    /// A list that doesn't read here, with no copy of this version's and no generation: put
    /// aside as it is, and MDM starts with an empty list (nothing is made up from elsewhere).
    #[test]
    fn a_list_that_doesnt_read_with_no_copy_at_all_starts_empty() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let bytes = br#"{ "next_id": 2, "version": 2, "items": "not a list" }"#;
        std::fs::write(&p, bytes).unwrap();
        let loaded = load_from(&p, empty());
        assert!(loaded.items.is_empty());
        assert!(!restored().lock().unwrap().contains(&p));
        let aside: Vec<_> = aside_stamps(&p);
        assert_eq!(aside.len(), 1, "put aside once: {aside:?}");
        assert_eq!(std::fs::read(&aside[0].1).unwrap(), bytes);
        assert!(!newest_path(&p).exists());
    }

    /// A newer MDM's copy (one this version may not read) is never written over: going forward
    /// to it again finds it.
    #[test]
    fn a_newer_mdms_copy_is_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let newer = br#"{ "saved_by": "99.0.0", "next_id": "not this version's" }"#;
        std::fs::write(newest_path(&p), newer).unwrap();
        let _ = load_from(&p, empty());
        let layout = crate::list::ListState::default().layout();
        save_n(&p, 2);
        save_to(&p, 3, &[], &layout, &Settings::default(), &[]).unwrap();
        assert_eq!(std::fs::read(newest_path(&p)).unwrap(), newer);
        // This version's own list says who saved it, and so does its copy.
        let bytes = std::fs::read(&p).unwrap();
        assert_eq!(
            saved_by_of(&bytes).as_deref(),
            Some(env!("CARGO_PKG_VERSION"))
        );
    }

    /// #1581: kept by default; unticked, a private window's downloads aren't written.
    #[test]
    fn a_private_windows_downloads_are_saved_by_default_and_not_when_unticked() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let layout = crate::list::ListState::default().layout();
        let items = normal_and_private(dir.path());
        let settings = Settings::default();
        assert!(settings.keep_private_downloads, "on by default");
        save_to(&p, 3, &items, &layout, &settings, &[]).unwrap();
        assert_eq!(saved_ids(&p), [1, 2]);
        // A list from before the option, or from before #1581 (its default saved), reads with
        // it on.
        for old in [
            serde_json::json!({}),
            serde_json::json!({"keep_private_downloads": false}),
        ] {
            let old: Settings = serde_json::from_value(old).unwrap();
            assert!(old.keep_private_downloads);
        }
        let unticked = Settings {
            keep_private_downloads: false,
            ..Settings::default()
        };
        save_to(&p, 3, &items, &layout, &unticked, &[]).unwrap();
        assert_eq!(saved_ids(&p), [1]);
        assert!(
            !load_from(&p, empty()).settings.keep_private_downloads,
            "kept unticked"
        );
    }

    #[test]
    fn with_the_option_on_a_private_windows_downloads_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let layout = crate::list::ListState::default().layout();
        let items = normal_and_private(dir.path());
        let settings = Settings {
            keep_private_downloads: true,
            ..Settings::default()
        };
        save_to(&p, 3, &items, &layout, &settings, &[]).unwrap();
        let loaded = load_from(&p, empty());
        assert!(loaded.settings.keep_private_downloads, "the option is kept");
        assert_eq!(
            loaded.items.iter().map(|i| i.id).collect::<Vec<_>>(),
            [1, 2]
        );
        // The private-window mark is saved, for private rows only; the context is not.
        assert!(loaded.items[1].private_window && !loaded.items[1].context.private);
        assert!(!loaded.items[0].private_window);
        let json_check = std::fs::read_to_string(&p).unwrap();
        assert_eq!(json_check.matches("\"private_window\"").count(), 1);
        // Their cookies stay in memory, as every download's do.
        let json = std::fs::read_to_string(&p).unwrap();
        assert!(!json.contains("secret"), "{json}");
        assert!(loaded.items.iter().all(|i| i.context.cookies.is_none()));
        // Turning the option off later keeps the rows already saved (read back, none is
        // marked private) ...
        let off = Settings {
            keep_private_downloads: false,
            ..Settings::default()
        };
        save_to(&p, 3, &loaded.items, &layout, &off, &[]).unwrap();
        assert_eq!(saved_ids(&p), [1, 2]);
        // ... while a private row still in memory goes from the next save.
        save_to(&p, 3, &items, &layout, &off, &[]).unwrap();
        assert_eq!(saved_ids(&p), [1]);
    }

    /// Pretend `.1.bak` was written `age` ago.
    fn age_generation(p: &Path, age: Duration) {
        let f = std::fs::File::options()
            .write(true)
            .open(generation_path(p, 1))
            .unwrap();
        f.set_modified(std::time::SystemTime::now() - age).unwrap();
    }

    #[test]
    fn older_generations_rotate_at_most_every_ten_minutes() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        save_n(&p, 1);
        save_n(&p, 2); // .1 = list 1
        save_n(&p, 3); // too soon: .1 stays list 1
        assert_eq!(parse(&generation_path(&p, 1)).unwrap().next_id, 1);
        age_generation(&p, Duration::from_secs(11 * 60));
        save_n(&p, 4); // .1 = list 3, .2 = list 1
        assert_eq!(parse(&generation_path(&p, 1)).unwrap().next_id, 3);
        assert_eq!(parse(&generation_path(&p, 2)).unwrap().next_id, 1);
        assert_eq!(parse(&backup_path(&p)).unwrap().next_id, 3);
    }

    #[test]
    fn saving_backs_up_the_last_written_list_without_reading_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        save_n(&p, 1);
        save_n(&p, 2);
        std::fs::write(&p, b"{ not a list").unwrap();
        save_n(&p, 3);
        assert_eq!(parse(&backup_path(&p)).unwrap().next_id, 2);
    }

    /// Whether the list changed since `.1.bak` was written is told from what this process wrote
    /// there, not by reading it again; after a start, before it has written one, by reading it.
    #[test]
    fn the_older_backup_is_compared_without_reading_it_again() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let (g1, g2) = (generation_path(&p, 1), generation_path(&p, 2));
        save_n(&p, 1);
        save_n(&p, 2); // .1 = list 1
        // What is in `.1.bak` now reads as the list as it is: it isn't read, so it is rotated.
        std::fs::copy(&p, &g1).unwrap();
        age_generation(&p, Duration::from_secs(11 * 60));
        save_n(&p, 3);
        assert_eq!(parse(&g2).map(|l| l.next_id), Some(2), "rotated");
        assert_eq!(parse(&g1).unwrap().next_id, 2);
        // After a start, nothing written to it yet: read, the same list, so not rotated.
        forget(&p);
        std::fs::remove_file(&g2).unwrap();
        std::fs::copy(&p, &g1).unwrap();
        age_generation(&p, Duration::from_secs(11 * 60));
        save_n(&p, 4);
        assert!(!g2.exists(), "not rotated");
    }

    /// A list loaded from its own file is remembered; one loaded from a generation is not.
    #[test]
    fn only_a_list_loaded_from_its_own_file_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        save_n(&p, 1);
        forget(&p);
        load_from(&p, empty());
        assert_eq!(remembered(&p), Some(std::fs::read(&p).unwrap()));

        std::fs::copy(&p, generation_path(&p, 1)).unwrap();
        std::fs::write(&p, b"damaged").unwrap();
        forget(&p);
        assert_eq!(load_from(&p, empty()).next_id, 1);
        assert_eq!(remembered(&p), None);
    }

    #[test]
    fn loading_falls_back_through_the_generations() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        save_n(&p, 1);
        save_n(&p, 2);
        std::fs::write(&p, b"broken").unwrap();
        std::fs::write(backup_path(&p), b"broken too").unwrap();
        assert_eq!(load_from(&p, empty()).next_id, 1, "from .1.bak");
    }

    /// #208: 0.2.x's File types, never edited, gain today's types (DMG, DEB...); an edited list
    /// is kept as it is.
    #[test]
    fn an_untouched_file_types_list_gains_todays_types() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let old = "3GP 7Z AAC ACE AIF APK ARJ ASF AVI BIN BZ2 EXE GZ GZIP IMG ISO LZH M4A M4V MKV MOV MP3 MP4 MPA MPE MPEG MPG MSI MSU OGG OGV PDF PLJ PPS PPT QT R0* R1* RA RAR RM RMVB SEA SIT SITX TAR TIF TIFF WAV WMA WMV Z ZIP";
        let list = |types: &str| {
            serde_json::json!({ "next_id": 1, "items": [], "settings": { "auto_types": types } })
                .to_string()
        };
        std::fs::write(&p, list(old)).unwrap();
        let s = load_from(&p, empty()).settings;
        assert_eq!(s.auto_types, mdm_ipc::capture::DEFAULT_AUTO_TYPES);
        assert!(
            mdm_ipc::capture::type_listed(&s.auto_types, "MDM-0.3.0.dmg")
                && mdm_ipc::capture::type_listed(&s.auto_types, "mdm_0.3.0_amd64.deb")
        );
        let edited = format!("{old} NZB");
        std::fs::write(&p, list(&edited)).unwrap();
        assert_eq!(load_from(&p, empty()).settings.auto_types, edited);
    }

    /// An update keeps the category folders it never made (the user may have deleted them);
    /// only a first start, with no list yet, prepares them.
    #[test]
    fn an_existing_list_counts_as_past_the_first_start() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        assert!(!load_from(&p, empty()).settings.category_folders_initialized);
        for list in [
            serde_json::json!({ "next_id": 1, "items": [], "settings": { "language": "de" } }),
            serde_json::json!({ "next_id": 1, "items": [] }),
        ] {
            std::fs::write(&p, list.to_string()).unwrap();
            assert!(load_from(&p, empty()).settings.category_folders_initialized);
        }
        let list = serde_json::json!({
            "next_id": 1, "items": [], "settings": { "category_folders_initialized": false },
        });
        std::fs::write(&p, list.to_string()).unwrap();
        assert!(!load_from(&p, empty()).settings.category_folders_initialized);
    }

    /// A list that doesn't read, with no generation that does, is still an earlier start's: it
    /// is kept aside and the empty list that replaces it makes no category folders.
    #[test]
    fn a_damaged_list_counts_as_past_the_first_start() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        std::fs::write(&p, b"{ not a list").unwrap();
        let loaded = load_from(&p, empty());
        assert!(loaded.items.is_empty());
        assert!(loaded.settings.category_folders_initialized);
        assert!(!p.exists(), "the damaged list is kept aside");
        // No list, only a generation that doesn't read: not a first start either.
        let other = tempfile::tempdir().unwrap();
        let q = other.path().join("downloads.json");
        std::fs::write(backup_path(&q), b"{ not a list either").unwrap();
        assert!(load_from(&q, empty()).settings.category_folders_initialized);
    }

    /// Loading the list reads nothing in the downloads' folders (their resume states are read
    /// beside the window, `App::read_resume_states`): each row comes as saved, a state on the
    /// disk notwithstanding.
    #[test]
    fn loading_the_list_leaves_the_downloads_folders_alone() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let dest = dir.path().join("master.mp4");
        let url = "http://files.test/a/master.mp4";
        let row = |id: u64, url: &str| {
            serde_json::json!({
                "id": id, "url": url, "file_name": "master.mp4", "dest": dest, "size": 100,
                "downloaded": 0, "status": "Queued", "category": "Video", "description": "",
                "last_try": null, "error": null, "resumable": null,
            })
        };
        let list = serde_json::json!({
            "next_id": 3, "version": 2,
            "items": [row(1, url), row(2, "http://files.test/b/master.mp4")],
        });
        std::fs::write(&p, list.to_string()).unwrap();
        let (a, b): (url::Url, url::Url) = (url.parse().unwrap(), url.parse().unwrap());
        ResumeState::new(a, b, dest.clone(), 777, Default::default())
            .write(&state_path(&dest))
            .unwrap();
        let loaded = load_from(&p, empty());
        assert_eq!(loaded.items[0].size, Some(100));
        assert_eq!(loaded.items[1].size, Some(100));
    }

    /// #2730, once on upgrade: "No proxy/socks" with "Use proxy/socks from a browser's request if
    /// there are download errors" ticked, in a list saved before #2730, went through the system's
    /// proxy: it loads as "Use system settings", which it was, chosen by a click or not. With the
    /// box unticked it went direct, and stays "No proxy/socks"; another mode stays as it is. A
    /// list this version saved keeps "No proxy/socks" (chosen again after the upgrade).
    #[test]
    fn no_proxy_from_before_2730_loads_as_the_systems_settings_once() {
        let mode = |version: Option<u32>, settings: serde_json::Value| {
            let dir = tempfile::tempdir().unwrap();
            let p = dir.path().join("downloads.json");
            let mut list = serde_json::json!({ "next_id": 1, "items": [], "settings": settings });
            if let Some(v) = version {
                list["version"] = v.into();
            }
            std::fs::write(&p, list.to_string()).unwrap();
            load_from(&p, empty()).settings.proxy_mode
        };
        for version in [None, Some(1), Some(2)] {
            for chosen in [false, true] {
                let old = serde_json::json!({
                    "proxy_mode": 0, "proxy_from_browser": true, "proxy_none_chosen": chosen,
                });
                assert_eq!(mode(version, old), 1, "list {version:?}, chosen {chosen}");
            }
            let unticked = serde_json::json!({
                "proxy_mode": 0, "proxy_from_browser": false, "proxy_none_chosen": true,
            });
            assert_eq!(mode(version, unticked), 0, "list {version:?}, box unticked");
            let manual = serde_json::json!({ "proxy_mode": 3, "proxy_from_browser": true });
            assert_eq!(mode(version, manual), 3, "list {version:?}, manual");
        }
        // Saved by this version, "No proxy/socks" stays, read back again and again.
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let chosen = Settings {
            proxy_mode: 0,
            proxy_none_chosen: true,
            ..Settings::default()
        };
        assert!(chosen.proxy_from_browser);
        let layout = crate::list::ListState::default().layout();
        let mut saved = chosen;
        for _ in 0..2 {
            save_to(&p, 1, &[], &layout, &saved, &[]).unwrap();
            saved = load_from(&p, empty()).settings;
            assert_eq!(saved.proxy_mode, 0, "No proxy/socks kept");
            assert_eq!(saved.proxy(), mdm_engine::Proxy::Direct);
        }
    }

    /// #2730: "No proxy/socks" chosen in this version, the list then saved by 0.6.0 (format 2,
    /// with the settings' keys it doesn't know kept, #1891) and read here again: still "No
    /// proxy/socks", never switched a second time.
    #[test]
    fn no_proxy_chosen_stays_after_0_6_0_saved_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let chosen = Settings {
            proxy_mode: 0,
            proxy_none_chosen: true,
            ..Settings::default()
        };
        let layout = crate::list::ListState::default().layout();
        save_to(&p, 1, &[], &layout, &chosen, &[]).unwrap();
        // As 0.6.0 saves it again: format 2, every setting it was given kept.
        let mut list: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!(list["settings"]["proxy_2730"], true);
        list["version"] = 2.into();
        std::fs::write(&p, list.to_string()).unwrap();
        let back = load_from(&p, empty()).settings;
        assert_eq!(back.proxy_mode, 0, "No proxy/socks kept");
        assert_eq!(back.proxy(), mdm_engine::Proxy::Direct);
        // Without the key (0.6.0's own list): switched, once.
        list["settings"]
            .as_object_mut()
            .unwrap()
            .remove("proxy_2730");
        std::fs::write(&p, list.to_string()).unwrap();
        assert_eq!(load_from(&p, empty()).settings.proxy_mode, 1);
    }

    #[test]
    fn old_lists_get_four_files_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let old = r#"{"next_id":3,"items":[],"queues":[{"name":"Main download queue",
            "files_at_once":1,"items":[],"sync":false}]}"#;
        std::fs::write(&p, old).unwrap();
        assert_eq!(load_from(&p, empty()).queues[0].files_at_once, 4);
        // Written as version 2, a 1 chosen in the Scheduler stays.
        let mut q = Queue::new("Main download queue", false);
        q.files_at_once = 1;
        let layout = crate::list::ListState::default().layout();
        save_to(&p, 3, &[], &layout, &Settings::default(), &[q]).unwrap();
        assert_eq!(load_from(&p, empty()).queues[0].files_at_once, 1);
    }

    #[test]
    fn an_unreadable_list_is_never_saved_over() {
        let dir = tempfile::tempdir().unwrap();
        // A directory where the file should be: it exists, but reading it fails.
        let p = dir.path().join("downloads.json");
        std::fs::create_dir(&p).unwrap();
        let _ = load_from(&p, empty());
        let layout = crate::list::ListState::default().layout();
        assert!(save_to(&p, 5, &[], &layout, &Settings::default(), &[]).is_err());
        assert!(p.is_dir());
    }

    #[test]
    fn a_damaged_file_never_replaces_a_good_backup() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let layout = crate::list::ListState::default().layout();
        save_to(&p, 3, &[], &layout, &Settings::default(), &[]).unwrap();
        save_to(&p, 4, &[], &layout, &Settings::default(), &[]).unwrap();
        std::fs::write(&p, b"garbage").unwrap();
        // As after a restart: nothing remembered, so the file is read, and refused.
        forget(&p);
        save_to(&p, 5, &[], &layout, &Settings::default(), &[]).unwrap();
        assert_eq!(parse(&backup_path(&p)).unwrap().next_id, 3);
    }

    /// #2116: a download interrupted by crash/force-close reloads Stopped with its last saved
    /// active_ms unchanged, no live session, and no time added while MDM was closed.
    #[test]
    fn crashed_downloading_item_reloads_stopped_with_same_active_ms() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let mut item = Item::new(
            1,
            "https://files.example.com/big.iso".parse().unwrap(),
            dir.path().join("big.iso"),
            crate::model::Category::General,
        );
        item.status = Status::Downloading;
        item.active_ms = Some(12_345);
        let layout = crate::list::ListState::default().layout();
        save_to(&p, 2, &[item], &layout, &Settings::default(), &[]).unwrap();
        let raw = std::fs::read_to_string(&p).unwrap();
        assert!(!raw.contains("active_at"), "Instant is never persisted");
        let loaded = load_from(&p, empty());
        assert_eq!(loaded.items.len(), 1);
        assert_eq!(loaded.items[0].status, Status::Stopped);
        assert!(loaded.items[0].live.is_none());
        assert_eq!(loaded.items[0].active_ms(), Some(12_345));
    }

    // ---- A list that doesn't read, and its sign-ins ----

    use crate::secrets::{Memory, Vault, with_vault};
    use std::sync::Arc;

    fn vault_on(mem: &Arc<Memory>) -> Arc<Vault> {
        Arc::new(Vault::new(
            Box::new(mem.clone()),
            "MDM-test-unit",
            "cafe0001",
            true,
            false,
        ))
    }

    fn kept(mem: &Memory) -> usize {
        mem.entries.lock().unwrap().len()
    }

    /// Settings with three saved sign-ins: a proxy's, a debrid account's, a site's.
    fn with_sign_ins() -> Settings {
        Settings {
            proxy_host: "10.0.0.1".into(),
            proxy_port: "3128".into(),
            proxy_pass: "proxy-s3cret".into(),
            debrid_accounts: vec![crate::settings::DebridAccount {
                id: 1,
                user: "me".into(),
                secret: r#"{"kind":"token","token":"rd-s3cret"}"#.into(),
                ..Default::default()
            }],
            site_logins: vec![("example.com".into(), "me".into(), "site-s3cret".into())],
            ..Default::default()
        }
    }

    /// `rounds` saves of `settings`, each a change, ten minutes apart: the generations rotate.
    fn saves(p: &Path, v: &Arc<Vault>, settings: &Settings, rounds: std::ops::Range<u64>) {
        let layout = crate::list::ListState::default().layout();
        for next_id in rounds {
            if generation_path(p, 1).exists() {
                age_generation(p, Duration::from_secs(11 * 60));
            }
            save_to(p, next_id, &[], &layout, settings, &[]).unwrap();
            v.run_once();
        }
    }

    /// A day of use: the list at `p` and its three generations, each naming the sign-ins.
    fn a_days_saves(p: &Path, mem: &Arc<Memory>) -> [PathBuf; 4] {
        let v = vault_on(mem);
        with_vault(&v, || saves(p, &v, &with_sign_ins(), 40..46));
        assert_eq!(kept(mem), 3);
        let files = [
            p.to_owned(),
            backup_path(p),
            generation_path(p, 1),
            generation_path(p, 2),
        ];
        for f in &files {
            assert!(parse(f).is_some(), "{}", f.display());
        }
        files
    }

    /// `f` with a setting's value this build doesn't know (a newer MDM's, a hand edit): its bytes.
    fn made_unreadable(f: &Path) -> Vec<u8> {
        let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(f).unwrap()).unwrap();
        v["settings"]["view"] = "ViewThisBuildDoesntKnow".into();
        let bytes = serde_json::to_vec_pretty(&v).unwrap();
        std::fs::write(f, &bytes).unwrap();
        assert!(parse(f).is_none(), "one unknown value: it doesn't parse");
        bytes
    }

    fn corrupt_copies(dir: &Path) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|f| f.to_string_lossy().contains(".corrupt-"))
            .collect();
        found.sort();
        found
    }

    /// A list that doesn't read is put aside with every generation that doesn't either, and the
    /// sign-ins they refer to stay in the keychain, at this start and the ones after it: mended
    /// and put back, the list finds them. The first save of the empty list removed all three,
    /// and the saves after it wrote over the generations.
    #[test]
    fn a_list_that_doesnt_read_keeps_its_sign_ins_and_its_copies() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let mem = Arc::new(Memory::default());
        let originals = a_days_saves(&p, &mem).map(|f| made_unreadable(&f));
        // The newer MDM that wrote them wrote its copy for older versions too (#3043): it doesn't
        // read here either, and is never written over.
        let newest = newest_path(&p);
        made_unreadable(&newest);
        let mut newer: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&newest).unwrap()).unwrap();
        newer["saved_by"] = "99.0.0".into();
        std::fs::write(&newest, serde_json::to_vec_pretty(&newer).unwrap()).unwrap();

        for start in 0..3 {
            let v = vault_on(&mem);
            with_vault(&v, || {
                let loaded = load_from(&p, empty());
                assert!(loaded.settings.proxy_pass.is_empty(), "starts empty");
                saves(&p, &v, &loaded.settings, 1 + start * 10..5 + start * 10);
            });
            assert_eq!(kept(&mem), 3, "start {start} removed a sign-in");
        }
        let aside = corrupt_copies(dir.path());
        assert_eq!(aside.len(), 4, "{aside:?}");
        for original in &originals {
            assert!(
                aside.iter().any(|f| std::fs::read(f).unwrap() == *original),
                "a copy of the list was written over"
            );
        }

        // What this build couldn't read taken out of it, and put back.
        let list = aside.iter().find(|f| !f.to_string_lossy().contains(".gen"));
        let mut mended: serde_json::Value =
            serde_json::from_slice(&std::fs::read(list.unwrap()).unwrap()).unwrap();
        mended["settings"].as_object_mut().unwrap().remove("view");
        std::fs::write(&p, serde_json::to_vec(&mended).unwrap()).unwrap();
        with_vault(&vault_on(&mem), || {
            let s = load_from(&p, empty()).settings;
            assert_eq!(s.proxy_pass, "proxy-s3cret");
            assert_eq!(s.site_logins[0].2, "site-s3cret");
            assert!(s.debrid_accounts[0].secret.contains("rd-s3cret"));
        });

        // The copies put aside deleted (and the newer MDM's copy): the next save that names none
        // takes them.
        for f in aside.iter().chain([&newest]) {
            std::fs::remove_file(f).unwrap();
        }
        newer_copy_held().lock().unwrap().remove(&p);
        let v = vault_on(&mem);
        with_vault(&v, || saves(&p, &v, &Settings::default(), 50..51));
        assert_eq!(kept(&mem), 0);
    }

    /// A sign-in taken out of the settings leaves the keychain at the next save, as before: the
    /// ordinary generations that still name it don't hold it there.
    #[test]
    fn a_removed_sign_in_still_goes_at_the_next_save() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let mem = Arc::new(Memory::default());
        a_days_saves(&p, &mem);
        let v = vault_on(&mem);
        with_vault(&v, || {
            let mut s = load_from(&p, empty()).settings;
            s.site_logins.clear();
            saves(&p, &v, &s, 50..51);
        });
        assert_eq!(kept(&mem), 2);
    }

    /// A list another program holds open (Windows then refuses to rename it) is copied aside: its
    /// sign-ins stay all the same.
    #[cfg(windows)]
    #[test]
    fn a_damaged_list_held_open_is_copied_aside() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("downloads.json");
        let mem = Arc::new(Memory::default());
        let files = a_days_saves(&p, &mem);
        let original = made_unreadable(&p);
        for f in &files[1..] {
            std::fs::remove_file(f).unwrap();
        }
        // Read and written by others meanwhile, but neither renamed nor deleted.
        let held = std::fs::File::options()
            .read(true)
            .share_mode(0x1 | 0x2)
            .open(&p)
            .unwrap();
        assert!(std::fs::rename(&p, dir.path().join("moved")).is_err());
        let v = vault_on(&mem);
        with_vault(&v, || {
            let loaded = load_from(&p, empty());
            drop(held);
            saves(&p, &v, &loaded.settings, 1..3);
        });
        let aside = corrupt_copies(dir.path());
        assert_eq!(aside.len(), 1, "{aside:?}");
        assert_eq!(std::fs::read(&aside[0]).unwrap(), original);
        assert_eq!(kept(&mem), 3);
    }

    /// The copy put aside is read for its sign-ins whatever is wrong with it: bytes that aren't
    /// text, an end cut off after them, a script's UTF-16.
    #[test]
    fn a_damaged_copys_sign_ins_are_found() {
        type Damage = fn(Vec<u8>) -> Vec<u8>;
        let damages: [(&str, Damage); 3] = [
            ("bytes that aren't text", |mut b| {
                b.splice(1..1, [0xff, 0x00, 0xc3, 0x28]);
                b
            }),
            ("its end cut off", |mut b| {
                b.truncate(b.len() - 3);
                b
            }),
            ("UTF-16", |b| {
                let text = String::from_utf8(b).unwrap();
                let units = std::iter::once(0xfeff).chain(text.encode_utf16());
                units.flat_map(u16::to_le_bytes).collect()
            }),
        ];
        for (what, damage) in damages {
            let dir = tempfile::tempdir().unwrap();
            let p = dir.path().join("downloads.json");
            let mem = Arc::new(Memory::default());
            for f in a_days_saves(&p, &mem) {
                let bytes = damage(std::fs::read(&f).unwrap());
                std::fs::write(&f, bytes).unwrap();
                assert!(parse(&f).is_none(), "{what}");
            }
            let v = vault_on(&mem);
            with_vault(&v, || {
                let loaded = load_from(&p, empty());
                saves(&p, &v, &loaded.settings, 1..3);
            });
            assert_eq!(kept(&mem), 3, "{what}");
        }
    }
}
