//! An unfinished download as one file, to go on with it on another computer (#2698).
//!
//! Right-click → Export unfinished download... (and Tasks → Export → Unfinished download...)
//! writes a stopped download's data so far, its segments, its address and referrer and its file
//! name to `<file name>.mdmpart`; Tasks → Import → Unfinished download... on another computer
//! reads it into a folder the person picks, and the download comes into the list stopped: Resume
//! goes on from where it stopped there.
//!
//! The file is a ZIP (the `zip` crate, already in the workspace) of two stored entries:
//!
//! - `mdm-unfinished.json`: `{ "mdm_unfinished": 1, "mdm_version": "0.6.0", "file_name",
//!   "referer", "page", "description", "resume": <the engine's resume state>, "private": ... }`.
//!   The resume state is the engine's own (`mdm_engine::state::ResumeState`: the addresses, the
//!   size, the validators, the segments), its `dest` only the file's name: no folder of the
//!   computer it came from.
//! - `data.bin`: the bytes on disk of each segment, `[start, cursor)`, one after the other in the
//!   segments' order (a 6 GB file stopped at 1 GB makes a 1 GB package, not a 6 GB one).
//!
//! Request headers and cookies hold sign-ins: they are in it (`private`) only when the person
//! ticks it in the export window, which says so; without it, a sign-in in an address is taken
//! out too. A "Use authorization" password is never written anywhere (memory only, model.rs).
//!
//! Imported, the file is untrusted ([`read`]): its sizes are capped, nothing in it names a place
//! on this computer (the file's name must be a plain name, and the person picks the folder), its
//! addresses must be web or FTP ones (as Add URL takes them; a torrent is never in one), and its
//! segments must lie inside the file, in order, apart, and hold exactly the data it carries,
//! whose checksum is checked as it is written ([`take`]). Anything else refuses the whole file
//! with the reason, and nothing of it stays on the disk. A file that changed on the server since
//! the export is caught by the resume's own checks (`If-Range` with its validators, the overlap
//! check): the app then starts it again from the beginning and says so (`Item::from_package`).
//!
//! Torrents, videos, galleries, ZIP picks and downloads through a debrid account aren't
//! exported: their unfinished data is their helper's or the torrent session's, not one part
//! file and one resume state (a torrent's folder copied and the same torrent added again goes on
//! by its own piece check).

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};

use mdm_engine::planner::SavedSegment;
use mdm_engine::state::{ResumeState, state_path};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{Category, Item, Status};

/// The format written now: `"mdm_unfinished": 1`. A file with a higher number is refused (its
/// data may be laid out in a way this version can't read).
pub const FORMAT: u64 = 1;
/// The key that says a file is an unfinished download's package, its format's number.
const TAG: &str = "mdm_unfinished";
/// The package's extension: `<file name>.mdmpart`.
pub const EXTENSION: &str = "mdmpart";
/// Its entries.
const MANIFEST: &str = "mdm-unfinished.json";
const DATA: &str = "data.bin";
/// The largest description read; a real one is a few hundred bytes.
const MAX_MANIFEST: u64 = 1 << 20;
/// The largest file a package may be of (16 TiB).
pub const MAX_SIZE: u64 = 1 << 44;
/// The most segments a package may list (the engine's are a few dozen).
const MAX_SEGMENTS: usize = 4096;
/// How much is copied at a time.
const CHUNK: usize = 1 << 20;

/// The file pickers' keys (`winui::start_pick`).
pub const PICK_EXPORT: &str = "app-export-unfinished";
pub const PICK_IMPORT: &str = "app-import-unfinished";
const PICK_FOLDER: &str = "app-import-unfinished-folder";

/// A download's request data that holds sign-ins: in a package only when the person ticks it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Private {
    /// Its own request headers (Properties → Connection), Cookie and Authorization among them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<(String, String)>,
    /// The browser's cookies it was started with (`Cookie`), memory only in the list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cookies: Option<String>,
}

impl Private {
    pub fn is_empty(&self) -> bool {
        self.headers.is_empty() && self.cookies.as_deref().is_none_or(str::is_empty)
    }
}

/// The package's description of the download.
#[derive(Serialize, Deserialize)]
struct Manifest {
    mdm_unfinished: u64,
    #[serde(default)]
    mdm_version: Option<String>,
    file_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    referer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    page: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    description: String,
    resume: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    private: Option<Private>,
}

/// Whether the download can be exported now: one of MDM's own engine (not a torrent, video,
/// gallery, ZIP pick or debrid download), stopped part-way with bytes on disk, not moving, and
/// not known to be one its server can't resume. Its resume state is read only by the export.
pub fn exportable(i: &Item) -> bool {
    i.engine_file()
        && i.live.is_none()
        && i.move_from.is_none()
        && matches!(i.status, Status::Stopped | Status::Error | Status::Queued)
        && i.downloaded > 0
        && i.resumable != Some(false)
        && mdm_engine::supported(&i.url)
}

/// What an export takes from the list's row (on the window's thread; the disk is read beside it).
#[derive(Clone, Debug)]
pub struct Source {
    pub dest: PathBuf,
    pub file_name: String,
    pub referer: Option<String>,
    pub page: Option<String>,
    pub description: String,
    pub size: Option<u64>,
    pub downloaded: u64,
    /// What it has of request data that holds sign-ins (written only when ticked).
    pub private: Private,
}

impl Source {
    pub fn of(i: &Item) -> Source {
        Source {
            dest: i.dest.clone(),
            file_name: i.file_name.clone(),
            referer: i.referer.clone(),
            page: i.page.clone(),
            description: i.description.clone(),
            size: i.size,
            downloaded: i.downloaded,
            private: Private {
                headers: i.own.headers.clone(),
                cookies: i.context.cookies.clone().filter(|c| !c.is_empty()),
            },
        }
    }

    /// The package's name the Save dialog proposes: `<file name>.mdmpart`.
    pub fn package_name(&self) -> String {
        let name = mdm_engine::naming::sanitize(&self.file_name);
        let name = if name.trim().is_empty() {
            "download".to_owned()
        } else {
            name
        };
        format!("{name}.{EXTENSION}")
    }
}

/// Why a package isn't imported (or a download not exported).
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// Not a ZIP, no description, a description that isn't one, or a file cut short.
    NotPackage,
    /// Exported by a newer MDM, in a format this one can't read.
    Newer(Option<String>),
    /// Its file name isn't a plain name (a folder, `..`, a drive or a device in it).
    Name,
    /// An address that isn't a web or FTP one (`file:`, `javascript:`, a magnet link...).
    Address,
    /// Its sizes don't add up: segments outside the file, overlapping or out of order, too many,
    /// a file too large, or data that isn't what the segments hold.
    Sizes,
    /// Its data couldn't be read back as it was written (a checksum that doesn't match, an end
    /// cut short).
    Damaged,
    /// Export: the download has no resume state or part file to go on from (its server can't
    /// resume, or they were removed).
    NotResumable,
    /// The system's reason (a disk full, a folder that can't be written...).
    Io(String),
}

impl Refused {
    /// The reason, in the interface language.
    pub fn text(&self) -> String {
        use crate::i18n::{fmt, t};
        match self {
            Refused::NotPackage => t(
                // i18n: Import unfinished download: the file picked isn't one (not made by Export unfinished download, or cut short while it was copied)
                "This file isn't an unfinished download exported by Mister Download Manager, or it is cut short.",
            )
            .into(),
            Refused::Newer(version) => fmt(
                // i18n: Import unfinished download: the file was made by a newer MDM; {version} is its version number (like 0.7.0)
                t("This file was exported by a newer Mister Download Manager ({version}): update this one to import it."),
                &[("version", &crate::i18n::ltr(version.as_deref().unwrap_or("?")))],
            ),
            Refused::Name => t(
                // i18n: Import unfinished download refuses the file: the file name in it has a folder, .. or a device name in it
                "The file name in it isn't a plain file name (it has a folder or .. in it), so it isn't imported.",
            )
            .into(),
            Refused::Address => t(
                // i18n: Import unfinished download refuses the file: its address isn't http, https or ftp (a file: or javascript: address, for example)
                "Its address isn't a web or FTP address (http, https, ftp), so it isn't imported.",
            )
            .into(),
            Refused::Sizes => t(
                // i18n: Import unfinished download refuses the file: the parts it lists don't match its data (outside the file, overlapping, or more or less data than they say)
                "Its sizes don't add up (the parts it lists don't match the data in it), so it isn't imported.",
            )
            .into(),
            Refused::Damaged => t(
                // i18n: Import unfinished download: the file's data didn't read back as it was written (damaged on the drive or cut short); nothing of it was kept
                "Its data is damaged (it doesn't read back as it was written), so it isn't imported.",
            )
            .into(),
            Refused::NotResumable => t(
                // i18n: Export unfinished download: the download has nothing on the disk to go on from (its server can't resume, or its unfinished file was removed)
                "This download can't go on from where it stopped (its unfinished file isn't there), so there is nothing to export.",
            )
            .into(),
            Refused::Io(e) => fmt(
                // i18n: Export or Import unfinished download couldn't read or write a file; {error} is the system's reason
                t("The file could not be read or written: {error}"),
                &[("error", e)],
            ),
        }
    }
}

impl From<std::io::Error> for Refused {
    fn from(e: std::io::Error) -> Self {
        Refused::Io(e.to_string())
    }
}

/// Whether `segments` are a `size`-byte file's: each inside it and not empty, its cursor
/// between its start and end, in order and apart, at most [`MAX_SEGMENTS`].
pub fn segments_fit(size: u64, segments: &[SavedSegment]) -> bool {
    if size == 0 || size > MAX_SIZE || segments.len() > MAX_SEGMENTS {
        return false;
    }
    let mut after = 0;
    for s in segments {
        if s.start < after || s.start >= s.end || s.cursor < s.start || s.cursor > s.end {
            return false;
        }
        if s.end > size {
            return false;
        }
        after = s.end;
    }
    true
}

/// Bytes of the data the segments hold (each `[start, cursor)`).
fn held(segments: &[SavedSegment]) -> u64 {
    segments.iter().map(|s| s.cursor - s.start).sum()
}

/// A web or FTP address, as Add URL takes one for MDM's engine.
fn address_ok(u: &url::Url) -> bool {
    mdm_engine::supported(u)
}

/// The package's description for `src` with its resume state `state`: without `private`, no
/// request header, no cookie and no sign-in in any address.
fn manifest(src: &Source, state: &ResumeState, private: bool) -> Result<Vec<u8>, Refused> {
    let mut resume = serde_json::to_value(state).map_err(|e| Refused::Io(e.to_string()))?;
    // Only the file's name: no folder of this computer goes along.
    resume["dest"] = Value::String(src.file_name.clone());
    let m = Manifest {
        mdm_unfinished: FORMAT,
        mdm_version: Some(env!("CARGO_PKG_VERSION").to_owned()),
        file_name: src.file_name.clone(),
        referer: src.referer.clone(),
        page: src.page.clone(),
        description: src.description.clone(),
        resume,
        private: (private && !src.private.is_empty()).then(|| src.private.clone()),
    };
    let mut v = serde_json::to_value(&m).map_err(|e| Refused::Io(e.to_string()))?;
    if !private && let Some(o) = v.as_object_mut() {
        o.remove("private");
        // `https://me:pw@host/...` in its address, the referrer or the page.
        for (_, field) in o.iter_mut() {
            crate::settingsio::scrub_logins(field, false);
        }
    }
    serde_json::to_vec_pretty(&v).map_err(|e| Refused::Io(e.to_string()))
}

/// Progress of a copy beside the window: bytes done, and a stop asked.
#[derive(Clone, Default)]
pub struct Copying {
    pub done: Arc<AtomicU64>,
    pub stop: Arc<AtomicBool>,
}

impl Copying {
    fn add(&self, n: u64) -> Result<(), Refused> {
        self.done.fetch_add(n, Ordering::Relaxed);
        if self.stop.load(Ordering::Relaxed) {
            // i18n: Export or Import unfinished download was stopped with Cancel while it copied
            return Err(Refused::Io(crate::i18n::t("Cancelled").into()));
        }
        Ok(())
    }
}

/// Export: `src`'s package written to `to` (beside the window's thread). It is written under a
/// temporary name beside `to` and named only once whole, so a stop or a full disk leaves no half
/// package behind. The bytes of data written.
pub fn export(src: &Source, private: bool, to: &Path, copying: &Copying) -> Result<u64, Refused> {
    // Stopped a moment ago: its last bytes and state are written first (#1328).
    mdm_engine::naming::wait_settled(&src.dest);
    let state = ResumeState::load(&state_path(&src.dest)).map_err(|_| Refused::NotResumable)?;
    if !segments_fit(state.size, &state.segments) {
        return Err(Refused::Sizes);
    }
    let part_path = mdm_engine::naming::part_path(&src.dest);
    let mut part = std::fs::File::open(&part_path).map_err(|_| Refused::NotResumable)?;
    if part.metadata()?.len() != state.size {
        return Err(Refused::Sizes);
    }
    let text = manifest(src, &state, private)?;
    let mut tmp = to.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let written = (|| -> Result<u64, Refused> {
        let file = std::fs::File::create(&tmp)?;
        let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(file));
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        zip.start_file(MANIFEST, stored).map_err(zip_error)?;
        zip.write_all(&text)?;
        let total = held(&state.segments);
        zip.start_file(DATA, stored.large_file(total >= u64::from(u32::MAX)))
            .map_err(zip_error)?;
        let mut buf = vec![0u8; CHUNK];
        for s in &state.segments {
            part.seek(SeekFrom::Start(s.start))?;
            let mut left = s.cursor - s.start;
            while left > 0 {
                let n = left.min(CHUNK as u64) as usize;
                part.read_exact(&mut buf[..n])?;
                zip.write_all(&buf[..n])?;
                left -= n as u64;
                copying.add(n as u64)?;
            }
        }
        let out = zip.finish().map_err(zip_error)?;
        let file = out
            .into_inner()
            .map_err(|e| Refused::Io(e.error().to_string()))?;
        mdm_engine::disk::flush(&file)?;
        Ok(total)
    })();
    match written {
        Ok(total) => {
            std::fs::rename(&tmp, to)?;
            Ok(total)
        }
        Err(e) => {
            // Only the temporary file this export made.
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

fn zip_error(e: zip::result::ZipError) -> Refused {
    match e {
        zip::result::ZipError::Io(e) => Refused::Io(e.to_string()),
        _ => Refused::NotPackage,
    }
}

/// An unfinished download read from a package, checked ([`read`]), not on the disk yet.
#[derive(Clone, Debug)]
pub struct Incoming {
    /// The package.
    pub file: PathBuf,
    pub version: Option<String>,
    pub file_name: String,
    pub referer: Option<String>,
    pub page: Option<String>,
    pub description: String,
    /// The engine's resume state (its `dest` set by [`take`]).
    pub state: ResumeState,
    /// Request headers and cookies, when the person who exported it ticked them.
    pub private: Option<Private>,
}

impl Incoming {
    /// Bytes of the file it holds.
    pub fn held(&self) -> u64 {
        held(&self.state.segments)
    }
}

/// Import, the file chosen: the package read and checked (beside the window's thread). Its
/// data is checked again as it is written ([`take`]).
pub fn read(path: &Path) -> Result<Incoming, Refused> {
    let file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file)).map_err(zip_error)?;
    let text = {
        let entry = zip.by_name(MANIFEST).map_err(zip_error)?;
        if entry.size() > MAX_MANIFEST || entry.compression() != zip::CompressionMethod::Stored {
            return Err(Refused::NotPackage);
        }
        let mut text = Vec::new();
        entry
            .take(MAX_MANIFEST + 1)
            .read_to_end(&mut text)
            .map_err(|_| Refused::Damaged)?;
        text
    };
    let v: Value = serde_json::from_slice(&text).map_err(|_| Refused::NotPackage)?;
    let format = v
        .get(TAG)
        .and_then(Value::as_u64)
        .ok_or(Refused::NotPackage)?;
    if format > FORMAT {
        let version = v
            .get("mdm_version")
            .and_then(Value::as_str)
            .map(str::to_owned);
        return Err(Refused::Newer(version));
    }
    let m: Manifest = serde_json::from_value(v).map_err(|_| Refused::NotPackage)?;
    let mut state: ResumeState =
        serde_json::from_value(m.resume).map_err(|_| Refused::NotPackage)?;
    if state.version != mdm_engine::state::VERSION {
        return Err(Refused::Newer(m.mdm_version));
    }
    if !crate::listbackup::plain_file_name(&m.file_name) {
        return Err(Refused::Name);
    }
    if !address_ok(&state.url) || !address_ok(&state.final_url) {
        return Err(Refused::Address);
    }
    if !segments_fit(state.size, &state.segments) {
        return Err(Refused::Sizes);
    }
    let want = held(&state.segments);
    {
        let data = zip.by_name(DATA).map_err(zip_error)?;
        if data.compression() != zip::CompressionMethod::Stored
            || data.size() != want
            || data.compressed_size() != want
            || want > len
        {
            return Err(Refused::Sizes);
        }
    }
    // Set by `take`; nothing of the computer it came from.
    state.dest = PathBuf::from(&m.file_name);
    Ok(Incoming {
        file: path.to_owned(),
        version: m.mdm_version,
        file_name: m.file_name,
        referer: m
            .referer
            .filter(|r| url::Url::parse(r).is_ok_and(|u| address_ok(&u))),
        page: m
            .page
            .filter(|p| url::Url::parse(p).is_ok_and(|u| address_ok(&u))),
        description: m.description,
        state,
        private: m.private.filter(|p| !p.is_empty()),
    })
}

/// `place` numbered: `dir/stem (n).ext`.
fn numbered(place: &Path, n: u32) -> PathBuf {
    let stem = place
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = match place.extension() {
        Some(ext) => format!("{stem} ({n}).{}", ext.to_string_lossy()),
        None => format!("{stem} ({n})"),
    };
    place.with_file_name(name)
}

/// The place in `folder` an import saves to: the file's name, numbered when that name, its part
/// file or its resume state is there already (nothing there is ever replaced).
fn free_place(folder: &Path, name: &str) -> Option<PathBuf> {
    let first = folder.join(name);
    let taken = |p: &Path| {
        p.exists() || mdm_engine::naming::part_path(p).exists() || state_path(p).exists()
    };
    std::iter::once(first.clone())
        .chain((2..1000).map(|n| numbered(&first, n)))
        .find(|p| !taken(p))
}

/// Import, the folder chosen: the part file made in `folder` (beside the window's thread), the
/// package's data written at its places, its checksum checked, then its resume state. On any
/// failure nothing of it stays (only the files this import made are removed). Its place.
pub fn take(inc: &Incoming, folder: &Path, copying: &Copying) -> Result<PathBuf, Refused> {
    if !folder.is_absolute() || !folder.is_dir() {
        return Err(Refused::Io(
            // i18n: Import unfinished download: the folder typed or picked isn't there
            crate::i18n::t("The folder isn't there.").into(),
        ));
    }
    let dest = free_place(folder, &inc.file_name).ok_or(Refused::Name)?;
    let _reserved = mdm_engine::naming::reserve(&dest)
        // i18n: Import unfinished download: another download of MDM is saving to the same place right now
        .ok_or_else(|| Refused::Io(crate::i18n::t("The file is in use").into()))?;
    let part_path = mdm_engine::naming::part_path(&dest);
    let mut part = mdm_engine::state::create_part(&dest, inc.state.size)?;
    let written = (|| -> Result<(), Refused> {
        // From the web, as the engine marks every file it downloads (Mark of the Web).
        crate::webmark::mark(&part_path, inc.state.url.as_str(), inc.referer.as_deref());
        let file = std::fs::File::open(&inc.file)?;
        let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file)).map_err(zip_error)?;
        let mut data = zip.by_name(DATA).map_err(zip_error)?;
        if data.size() != inc.held() || data.compression() != zip::CompressionMethod::Stored {
            return Err(Refused::Sizes);
        }
        let mut buf = vec![0u8; CHUNK];
        for s in &inc.state.segments {
            part.seek(SeekFrom::Start(s.start))?;
            let mut left = s.cursor - s.start;
            while left > 0 {
                let n = left.min(CHUNK as u64) as usize;
                data.read_exact(&mut buf[..n])
                    .map_err(|_| Refused::Damaged)?;
                part.write_all(&buf[..n])?;
                left -= n as u64;
                copying.add(n as u64)?;
            }
        }
        // At its end the entry's reader checks its CRC-32.
        let mut end = [0u8; 1];
        if data.read(&mut end).map_err(|_| Refused::Damaged)? != 0 {
            return Err(Refused::Damaged);
        }
        mdm_engine::disk::flush(&part)?;
        let mut state = inc.state.clone();
        state.dest = dest.clone();
        state.write(&state_path(&dest))?;
        Ok(())
    })();
    match written {
        Ok(()) => Ok(dest),
        Err(e) => {
            drop(part);
            // Only what this import made: its part file and resume state.
            let _ = std::fs::remove_file(&part_path);
            let _ = std::fs::remove_file(state_path(&dest));
            Err(e)
        }
    }
}

/// The list's row for an import written at `dest`: stopped, its bytes so far counted, its
/// address, referrer and page, and its request headers and cookies when the package has them.
pub fn item(inc: &Incoming, id: u64, dest: PathBuf) -> Item {
    let url = inc.state.url.clone();
    let category = Category::of_site(&inc.file_name, url.host_str());
    let mut i = Item::new(id, url, dest, category);
    i.size = Some(inc.state.size);
    i.downloaded = inc.held();
    i.status = Status::Stopped;
    i.resumable = Some(true);
    i.checksum.clone_from(&inc.state.checksum);
    i.description.clone_from(&inc.description);
    i.set_referer(inc.referer.clone());
    i.page.clone_from(&inc.page);
    i.from_package = true;
    if let Some(p) = &inc.private {
        i.own.headers.clone_from(&p.headers);
        i.context.cookies.clone_from(&p.cookies);
    }
    i
}

/// A size and a share of it: `1.20 GB of 2.00 GB (60%)`.
fn so_far(done: u64, size: u64) -> String {
    let share = if size == 0 {
        0.0
    } else {
        done as f64 / size as f64
    };
    crate::i18n::fmt(
        // i18n: how much of an unfinished download is on the disk; {done} and {size} are sizes like 1.20 GB, {percent} like 60%
        crate::i18n::t("{done} of {size} ({percent})"),
        &[
            ("done", &crate::i18n::ltr(&crate::model::size(done))),
            ("size", &crate::i18n::ltr(&crate::model::size(size))),
            (
                "percent",
                &crate::i18n::ltr(&crate::i18n::percent(share, 0)),
            ),
        ],
    )
}

/// A copy running beside the window: its progress, and its result once it ends.
struct Running<T> {
    copying: Copying,
    total: u64,
    rx: Receiver<Result<T, Refused>>,
}

impl<T: Send + 'static> Running<T> {
    fn start(
        ctx: &egui::Context,
        total: u64,
        job: impl FnOnce(&Copying) -> Result<T, Refused> + Send + 'static,
    ) -> Self {
        let copying = Copying::default();
        let (tx, rx) = channel();
        let (c, ctx) = (copying.clone(), ctx.clone());
        crate::launch::spawn("unfinished download", move || {
            let _ = tx.send(job(&c));
            ctx.request_repaint();
        });
        Running { copying, total, rx }
    }

    fn fraction(&self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        (self.copying.done.load(Ordering::Relaxed) as f64 / self.total as f64).min(1.0) as f32
    }
}

/// What the export window did.
pub enum Exported {
    /// Export... was clicked: the Save dialog is to be asked.
    Pick,
    /// Written: the package, and the bytes of data in it.
    Saved(PathBuf, u64),
    Failed(Refused),
    Cancel,
}

/// Export unfinished download: what goes in the file, "Include request headers and cookies",
/// Export... and Cancel; then the copy's progress.
pub struct ExportWindow {
    pub id: u64,
    pub src: Source,
    /// "Include request headers and cookies": off until the person ticks it.
    pub private: bool,
    running: Option<(PathBuf, Running<u64>)>,
}

impl ExportWindow {
    pub fn new(id: u64, src: Source) -> Self {
        ExportWindow {
            id,
            src,
            private: false,
            running: None,
        }
    }

    /// The Save dialog answered: the package written there.
    pub fn save(&mut self, ctx: &egui::Context, to: PathBuf) {
        if self.running.is_some() {
            return;
        }
        let (src, private, file) = (self.src.clone(), self.private, to.clone());
        let total = self.src.downloaded;
        let run = Running::start(ctx, total, move |c| export(&src, private, &file, c));
        self.running = Some((to, run));
    }

    /// The window's text above its check box.
    pub fn lines(&self) -> Vec<String> {
        use crate::i18n::{fmt, isolate, t};
        let mut out = vec![fmt(
            // i18n: Export unfinished download: the download and how much of it is on the disk; {file} = its name; {so_far} = like "1.20 GB of 2.00 GB (60%)"
            t("{file}: {so_far} downloaded."),
            &[
                ("file", &isolate(&self.src.file_name)),
                (
                    "so_far",
                    &so_far(self.src.downloaded, self.src.size.unwrap_or(0)),
                ),
            ],
        )];
        // i18n: Export unfinished download: what the file holds and how it is used on the other computer (Tasks → Import → Unfinished download...)
        out.push(t("The file holds the data downloaded so far, its address, referrer and file name. On another computer, Tasks → Import → Unfinished download... goes on from where it stopped.").into());
        out
    }

    pub fn show(&mut self, ctx: &egui::Context) -> crate::dialogs::Outcome<Exported> {
        use crate::dialogs::{Outcome, grow_extra, grow_to, question};
        use crate::winui::{self, ButtonKind, r};
        const W: f32 = 460.0;
        const ID: &str = "part-export";
        if let Some((to, run)) = &self.running
            && let Ok(out) = run.rx.try_recv()
        {
            let to = to.clone();
            self.running = None;
            return Outcome::Done(match out {
                Ok(n) => Exported::Saved(to, n),
                Err(e) => Exported::Failed(e),
            });
        }
        let text = self.lines().join("\n\n");
        let extra = grow_extra(ctx, ID);
        let has_private = !self.src.private.is_empty();
        let running = self.running.as_ref().map(|(_, r)| r.fraction());
        let ticked = &mut self.private;
        let stop = self.running.as_ref().map(|(_, r)| r.copying.stop.clone());
        if running.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        question(
            ctx,
            ID,
            // i18n: title of the window that exports a stopped download (its data so far) to one file, to go on with it on another computer
            crate::i18n::mark("Export unfinished download"),
            [W, 176.0 + extra],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let lines = winui::paragraph(
                    &p,
                    o.x + 12.0,
                    o.y + 22.0,
                    &text,
                    winui::TEXT(),
                    o.x + W - 12.0,
                    13.0,
                );
                grow_to(ui.ctx(), ID, lines, 4);
                let o = o + egui::vec2(0.0, extra);
                // i18n: Export unfinished download: tick to put the download's request headers and cookies in the file too
                let caption = crate::i18n::mark("Include request headers and cookies");
                winui::checkbox(
                    ui,
                    o + egui::vec2(12.0, 74.0),
                    ticked,
                    caption,
                    has_private && running.is_none(),
                );
                let warn = if has_private {
                    // i18n: Export unfinished download, under "Include request headers and cookies": why they are left out unless ticked
                    crate::i18n::t("They hold private data: whoever has the file can use your sign-ins on that site.")
                } else {
                    // i18n: Export unfinished download, under "Include request headers and cookies" when the download has none
                    crate::i18n::t("This download has no request headers or cookies of its own.")
                };
                winui::paragraph(
                    &p,
                    o.x + 32.0,
                    o.y + 108.0,
                    warn,
                    winui::MUTED(),
                    o.x + W - 12.0,
                    13.0,
                );
                if let Some(f) = running {
                    winui::progress_bar(
                        &p,
                        r(o, 12.0, 143.0, W - 200.0, 16.0),
                        Some(f),
                        ui.input(|i| i.time),
                    );
                }
                // i18n: button of the Export unfinished download window: asks where to save the file
                let export = crate::i18n::mark("Export...");
                let row = [(export, 80.0), ("Cancel", 80.0)];
                let at = winui::buttons_to_right(&p, W - 12.0, 8.0, &row, 200.0);
                let mut out = Outcome::Open;
                for (k, ((label, _), (x, bw))) in row.iter().zip(at).enumerate() {
                    let kind = match (k, running.is_some()) {
                        (0, false) => ButtonKind::Default,
                        (0, true) => ButtonKind::Disabled,
                        _ => ButtonKind::Normal,
                    };
                    if winui::button(ui, r(o, x, 140.0, bw, 23.0), label, kind, false, None)
                        .clicked()
                    {
                        out = if k == 0 {
                            Outcome::Done(Exported::Pick)
                        } else {
                            Outcome::Done(Exported::Cancel)
                        };
                    }
                }
                if matches!(out, Outcome::Open) && running.is_none() && winui::enter_pressed(ui) {
                    out = Outcome::Done(Exported::Pick);
                }
                if winui::escape_pressed(ui) {
                    out = Outcome::Done(Exported::Cancel);
                }
                out
            },
        )
        .map_cancel(stop)
    }
}

/// What the import window did.
pub enum Imported {
    /// Written at its place: the package as read, and the place.
    Added(Box<Incoming>, PathBuf),
    Failed(Refused),
    Cancel,
}

/// Import unfinished download: what the file holds, where it saves to (a folder the person
/// picks, its category's folder at first), Import and Cancel; then the copy's progress.
pub struct ImportWindow {
    pub incoming: Incoming,
    /// The folder it saves to, as typed or picked.
    pub folder: String,
    running: Option<Running<PathBuf>>,
}

impl ImportWindow {
    pub fn new(incoming: Incoming, folder: PathBuf) -> Self {
        ImportWindow {
            incoming,
            folder: folder.display().to_string(),
            running: None,
        }
    }

    /// Import: the data written into the folder chosen, beside the window's thread.
    pub fn start(&mut self, ctx: &egui::Context) {
        if self.running.is_some() {
            return;
        }
        let inc = self.incoming.clone();
        let folder = PathBuf::from(self.folder.trim());
        self.running = Some(Running::start(ctx, inc.held(), move |c| {
            take(&inc, &folder, c)
        }));
    }

    /// The window's text above the folder.
    pub fn lines(&self) -> Vec<String> {
        use crate::i18n::{fmt, isolate, ltr, t};
        let inc = &self.incoming;
        let host = inc.state.url.host_str().unwrap_or_default();
        let mut out = vec![fmt(
            // i18n: Import unfinished download: what the file holds; {file} = the download's name; {so_far} = like "1.20 GB of 2.00 GB (60%)"; {site} = the site it comes from (like example.com); {version} = the MDM that exported it (like 0.6.0)
            t(
                "{file}: {so_far} downloaded from {site}, exported by Mister Download Manager {version}.",
            ),
            &[
                ("file", &isolate(&inc.file_name)),
                ("so_far", &so_far(inc.held(), inc.state.size)),
                ("site", &ltr(host)),
                ("version", &ltr(inc.version.as_deref().unwrap_or("?"))),
            ],
        )];
        if inc.private.is_some() {
            // i18n: Import unfinished download: the file carries request headers or cookies (sign-ins) from the computer it was exported on
            out.push(t("It holds request headers or cookies (private data, sign-ins) from the computer it was exported on: they are used for this download only.").into());
        }
        // i18n: Import unfinished download: what happens after Import
        out.push(t("It comes into the list stopped: Resume goes on from where it stopped. If the file changed on the server since, it starts again from the beginning.").into());
        out
    }

    pub fn show(&mut self, ctx: &egui::Context) -> crate::dialogs::Outcome<Imported> {
        use crate::dialogs::{Outcome, grow_extra, grow_to, question};
        use crate::winui::{self, ButtonKind, r};
        const W: f32 = 460.0;
        const ID: &str = "part-import";
        if let Some(run) = &self.running
            && let Ok(out) = run.rx.try_recv()
        {
            self.running = None;
            return Outcome::Done(match out {
                Ok(dest) => Imported::Added(Box::new(self.incoming.clone()), dest),
                Err(e) => Imported::Failed(e),
            });
        }
        if let Some(dir) = winui::picked(ctx, PICK_FOLDER) {
            self.folder = dir.display().to_string();
        }
        let text = self.lines().join("\n\n");
        let extra = grow_extra(ctx, ID);
        let running = self.running.as_ref().map(Running::fraction);
        let stop = self.running.as_ref().map(|r| r.copying.stop.clone());
        if running.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        let folder = &mut self.folder;
        let mut go = false;
        let out = question(
            ctx,
            ID,
            // i18n: title of the window that imports an unfinished download exported on another computer, to go on with it here
            crate::i18n::mark("Import unfinished download"),
            [W, 150.0 + extra],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let lines = winui::paragraph(
                    &p,
                    o.x + 12.0,
                    o.y + 22.0,
                    &text,
                    winui::TEXT(),
                    o.x + W - 12.0,
                    13.0,
                );
                grow_to(ui.ctx(), ID, lines, 5);
                let o = o + egui::vec2(0.0, extra);
                // i18n: Import unfinished download: the label of the folder the file is saved to
                let save_to = crate::i18n::mark("Save to:");
                let lw = winui::text(
                    &p,
                    o.x + 12.0,
                    o.y + 96.0,
                    crate::i18n::t(save_to),
                    winui::TEXT(),
                )
                .width();
                let (bx, bw) =
                    winui::buttons_to_right(&p, W - 12.0, 8.0, &[("Browse...", 73.0)], 160.0)[0];
                let fx = 12.0 + lw + 8.0;
                winui::edit(
                    ui,
                    r(o, fx, 82.0, bx - 8.0 - fx, 23.0),
                    folder,
                    running.is_none(),
                    false,
                );
                let browse_kind = if running.is_none() {
                    ButtonKind::Normal
                } else {
                    ButtonKind::Disabled
                };
                if winui::button(
                    ui,
                    r(o, bx, 82.0, bw, 23.0),
                    "Browse...",
                    browse_kind,
                    false,
                    None,
                )
                .clicked()
                {
                    // i18n: title of the folder picker of Import unfinished download
                    let title = crate::i18n::t("Save the unfinished download to").to_owned();
                    let typed = PathBuf::from(folder.trim());
                    winui::start_pick(ui.ctx(), PICK_FOLDER, move || {
                        let mut pick = crate::winui::file_dialog(&title);
                        if typed.is_dir() {
                            pick = pick.set_directory(&typed);
                        }
                        pick.pick_folder()
                    });
                }
                if let Some(f) = running {
                    winui::progress_bar(
                        &p,
                        r(o, 12.0, 117.0, W - 200.0, 16.0),
                        Some(f),
                        ui.input(|i| i.time),
                    );
                }
                // i18n: button of the Import unfinished download window: writes the data into the folder and adds the download to the list
                let import = crate::i18n::mark("Import");
                let row = [(import, 80.0), ("Cancel", 80.0)];
                let at = winui::buttons_to_right(&p, W - 12.0, 8.0, &row, 200.0);
                let can = running.is_none() && !folder.trim().is_empty();
                let mut out = Outcome::Open;
                for (k, ((label, _), (x, bw))) in row.iter().zip(at).enumerate() {
                    let kind = match (k, can) {
                        (0, true) => ButtonKind::Default,
                        (0, false) => ButtonKind::Disabled,
                        _ => ButtonKind::Normal,
                    };
                    if winui::button(ui, r(o, x, 114.0, bw, 23.0), label, kind, false, None)
                        .clicked()
                    {
                        if k == 0 {
                            go = true;
                        } else {
                            out = Outcome::Done(Imported::Cancel);
                        }
                    }
                }
                if can && winui::enter_pressed(ui) {
                    go = true;
                }
                if winui::escape_pressed(ui) {
                    out = Outcome::Done(Imported::Cancel);
                }
                out
            },
        );
        if go {
            self.start(ctx);
        }
        out.map_cancel(stop)
    }
}

trait MapCancel {
    /// A Cancel (or the window closed) while a copy runs stops the copy first: its result,
    /// which says so, closes the window instead.
    fn map_cancel(self, stop: Option<Arc<AtomicBool>>) -> Self;
}

impl<T: CancelLike> MapCancel for crate::dialogs::Outcome<T> {
    fn map_cancel(self, stop: Option<Arc<AtomicBool>>) -> Self {
        use crate::dialogs::Outcome;
        let Some(stop) = stop else { return self };
        match self {
            Outcome::Closed => {
                stop.store(true, Ordering::Relaxed);
                Outcome::Open
            }
            Outcome::Done(t) if t.is_cancel() => {
                stop.store(true, Ordering::Relaxed);
                Outcome::Open
            }
            other => other,
        }
    }
}

trait CancelLike {
    fn is_cancel(&self) -> bool;
}

impl CancelLike for Exported {
    fn is_cancel(&self) -> bool {
        matches!(self, Exported::Cancel)
    }
}

impl CancelLike for Imported {
    fn is_cancel(&self) -> bool {
        matches!(self, Imported::Cancel)
    }
}

/// What the notice says once a package was written.
pub fn saved_text(path: &Path, src: &Source) -> String {
    crate::i18n::fmt(
        // i18n: Export unfinished download is done; {file} = the package's name; {so_far} = like "1.20 GB of 2.00 GB (60%)"
        crate::i18n::t(
            "Saved to {file}, with {so_far} downloaded. Import it on the other computer with Tasks → Import → Unfinished download...",
        ),
        &[
            (
                "file",
                &crate::i18n::isolate(
                    &path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                ),
            ),
            ("so_far", &so_far(src.downloaded, src.size.unwrap_or(0))),
        ],
    )
}

/// What the notice says once an import is in the list.
pub fn imported_text(inc: &Incoming) -> String {
    crate::i18n::fmt(
        // i18n: Import unfinished download is done; {file} = the download's name; {percent} = how much of it was downloaded, like 78%
        crate::i18n::t("{file} is in the list, stopped at {percent}: Resume goes on from there."),
        &[
            ("file", &crate::i18n::isolate(&inc.file_name)),
            (
                "percent",
                &crate::i18n::ltr(&crate::i18n::percent(
                    inc.held() as f64 / inc.state.size.max(1) as f64,
                    0,
                )),
            ),
        ],
    )
}

/// What the notice and the download's log say when its resume found the file changed on the
/// server since it was exported.
pub fn changed_text(name: &str) -> String {
    crate::i18n::fmt(
        // i18n: an imported unfinished download's file changed on the server since it was exported, so its data can't be used: MDM downloads it again from the start; {file} = its name
        crate::i18n::t(
            "{file} changed on the server since it was exported, so the data brought with it can't be used: it is downloading again from the beginning.",
        ),
        &[("file", &crate::i18n::isolate(name))],
    )
}

#[cfg(test)]
mod tests;
