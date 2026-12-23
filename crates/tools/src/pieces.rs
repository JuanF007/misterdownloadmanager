//! A stream in pieces downloaded by MDM's engine (#769): HLS (yt-dlp's `m3u8_native`) and DASH
//! (`http_dash_segments`), brought in as yt-dlp's own downloaders for them (hlsnative,
//! dashsegments) do, by MDM: the pieces listed (an HLS media playlist read as hlsnative reads it,
//! DASH's from yt-dlp's `fragments`), downloaded several at once (as many as Options →
//! Connection gives a file) over the engine's connections (proxy, network adapter, DNS), under
//! the speed limits, each kept on disk once whole so that a stop goes on from the pieces there,
//! AES-128 pieces decrypted with the playlist's key, and joined in order into the file yt-dlp
//! looks for: what hlsnative would have written. yt-dlp then fixes it up and merges it with ffmpeg
//! as after its own download.
//!
//! A piece refused (401, 403, 404, 410: its signed address expired) has the list asked of yt-dlp
//! again (`relink`), and the pieces go on from the new one.
//!
//! A piece gone for good (404, 410 in the new list too, or no new list to be had: a playlist's
//! one-time token used up) is skipped, as yt-dlp's own downloaders skip a fragment they can't
//! get (`--skip-unavailable-fragments`, its default, #3285): the stream is joined without it,
//! the log saying which one. As in yt-dlp, the first piece is never skipped; nor are more than
//! [`GONE_IN_A_ROW`] one after another (a list that no longer holds, not a piece lost here and
//! there): those still fail the stream. A piece that still holds no media after its retries
//! (answered with only a picture, or nothing, #3146) is skipped the same way, within the same
//! limits.
//!
//! A piece refused as a program's (the site's bot check, Cloudflare's and others', or a 412:
//! `browserlike::refuses_programs`, #1289) is asked again the way a browser connects, as the
//! engine asks a download's file (#668), and every piece after it goes that way from the start
//! (so do the keys). A stream whose playlist only came that way starts so. When that is refused
//! too, the stream fails with the site's refusal: a new list wouldn't get past it.
//!
//! The same connections bring a gallery's files in (gallery-dl's list, #769): each piece is then a
//! file of its own ([`Target::Files`]), saved where gallery-dl would save it, and one that can't
//! be had is left for gallery-dl rather than failing the others.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mdm_engine::browserlike::{self, Connection};
use mdm_engine::coding::{self, Coding};
use mdm_engine::download::{ConnStatus, ConnView, SegmentView};
use mdm_engine::limiter::Limiter;
use reqwest::header::{HeaderMap, HeaderValue, RANGE};
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use url::Url;

/// One piece: its address, a part of it (`start`, length) when the playlist names one, and the
/// key it is encrypted with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub url: Url,
    pub range: Option<(u64, u64)>,
    pub key: Option<Key>,
}

/// An AES-128 key's address and the piece's IV.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub uri: Url,
    pub iv: [u8; 16],
}

/// Why a playlist's pieces can't be MDM's to download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unlisted {
    /// No end yet: a live stream still being recorded.
    Live,
    /// Encrypted otherwise than with AES-128 (SAMPLE-AES, a DRM's): its method.
    Protected(String),
    /// Not a media playlist with pieces (a master playlist, an empty one).
    NoPieces,
    /// A key's IV that isn't `0x` and up to 32 hex digits: its pieces can't be decrypted.
    BadIv,
}

/// An attribute list (`METHOD=AES-128,URI="k.bin",IV=0x01`): names and values, quotes taken off.
fn attributes(s: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut rest = s.trim();
    while !rest.is_empty() {
        let Some((name, after)) = rest.split_once('=') else {
            break;
        };
        let (value, next) = if let Some(q) = after.strip_prefix('"') {
            match q.split_once('"') {
                Some((v, n)) => (v, n.trim_start_matches(',').trim_start()),
                None => (q, ""),
            }
        } else {
            match after.split_once(',') {
                Some((v, n)) => (v, n.trim_start()),
                None => (after, ""),
            }
        };
        out.insert(name.trim().to_ascii_uppercase(), value.trim().to_owned());
        rest = next;
    }
    out
}

/// An IV as the playlist writes it (`0x` and up to 32 hex digits), right-aligned in 16 bytes;
/// anything else is none.
fn iv_of(s: &str) -> Option<[u8; 16]> {
    let hex = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))?;
    // ASCII hex digits only, so the padding below (counted in characters) and the slices
    // (in bytes) agree: a multi-byte character would have a slice end inside it.
    if hex.is_empty() || hex.len() > 32 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let padded = format!("{hex:0>32}");
    let mut iv = [0u8; 16];
    for (i, b) in iv.iter_mut().enumerate() {
        *b = u8::from_str_radix(&padded[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(iv)
}

/// The IV of the piece numbered `sequence` when the playlist gives none: 8 zero bytes, then the
/// number, big-endian (hlsnative's `struct.pack('>8xq', media_sequence)`).
fn sequence_iv(sequence: u64) -> [u8; 16] {
    let mut iv = [0u8; 16];
    iv[8..].copy_from_slice(&sequence.to_be_bytes());
    iv
}

/// `url` with yt-dlp's `extra_param_to_segment_url` (or `_key_url`) query added.
fn with_query(mut url: Url, extra: Option<&str>) -> Url {
    if let Some(extra) = extra.filter(|e| !e.is_empty()) {
        let query = match url.query() {
            Some(q) if !q.is_empty() => format!("{q}&{extra}"),
            _ => extra.to_owned(),
        };
        url.set_query(Some(&query));
    }
    url
}

/// An HLS media playlist's pieces, read as yt-dlp's hlsnative reads them: `#EXT-X-MAP`'s init
/// section first where it stands, each piece's key (`#EXT-X-KEY`, AES-128 or none) with its IV
/// (the playlist's, else the piece's sequence number), byte ranges (`#EXT-X-BYTERANGE`, an
/// offset left out following on from the range before), addresses taken from `base`, with
/// yt-dlp's extra queries for pieces and keys.
pub fn hls(
    text: &str,
    base: &Url,
    extra_query: Option<&str>,
    extra_key_query: Option<&str>,
) -> Result<Vec<Piece>, Unlisted> {
    let mut pieces = Vec::new();
    // The next piece's number; none past the last a u64 holds, where a playlist can't go on.
    let mut sequence = Some(0u64);
    let mut key: Option<(Url, Option<[u8; 16]>)> = None;
    let mut range: Option<(u64, u64)> = None;
    let mut range_end = 0u64;
    let mut ended = false;
    let join = |uri: &str| base.join(uri).ok();
    let key_for = |key: &Option<(Url, Option<[u8; 16]>)>, sequence: u64| {
        key.as_ref().map(|(uri, iv)| Key {
            uri: uri.clone(),
            iv: iv.unwrap_or_else(|| sequence_iv(sequence)),
        })
    };
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if !line.starts_with('#') {
            let url = join(line).ok_or(Unlisted::NoPieces)?;
            let n = sequence.ok_or(Unlisted::NoPieces)?;
            pieces.push(Piece {
                url: with_query(url, extra_query),
                range: range.take(),
                key: key_for(&key, n),
            });
            sequence = n.checked_add(1);
        } else if let Some(v) = line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
            sequence = Some(v.trim().parse().unwrap_or(0));
        } else if let Some(v) = line.strip_prefix("#EXT-X-KEY:") {
            let a = attributes(v);
            match a.get("METHOD").map(String::as_str) {
                Some("NONE") => key = None,
                Some("AES-128") => {
                    let uri = a
                        .get("URI")
                        .and_then(|u| join(u))
                        .ok_or(Unlisted::NoPieces)?;
                    // An IV given but unreadable fails the stream, as hlsnative fails it,
                    // rather than decrypting with another.
                    let iv = match a.get("IV") {
                        Some(iv) => Some(iv_of(iv).ok_or(Unlisted::BadIv)?),
                        None => None,
                    };
                    key = Some((with_query(uri, extra_key_query), iv));
                }
                other => return Err(Unlisted::Protected(other.unwrap_or("?").to_owned())),
            }
        } else if let Some(v) = line.strip_prefix("#EXT-X-MAP:") {
            let a = attributes(v);
            let url = a
                .get("URI")
                .and_then(|u| join(u))
                .ok_or(Unlisted::NoPieces)?;
            let part = a.get("BYTERANGE").and_then(|r| byte_range(r, 0));
            pieces.push(Piece {
                url: with_query(url, extra_query),
                range: part,
                key: key_for(&key, sequence.ok_or(Unlisted::NoPieces)?),
            });
        } else if let Some(v) = line.strip_prefix("#EXT-X-BYTERANGE:") {
            if let Some(r) = byte_range(v, range_end) {
                range_end = r.0 + r.1;
                range = Some(r);
            }
        } else if line.starts_with("#EXT-X-ENDLIST") {
            ended = true;
        } else if line.starts_with("#EXT-X-STREAM-INF") {
            return Err(Unlisted::NoPieces);
        }
    }
    if !ended {
        return Err(Unlisted::Live);
    }
    if pieces.is_empty() {
        return Err(Unlisted::NoPieces);
    }
    Ok(pieces)
}

/// `<length>[@<offset>]`: (offset, length), the offset `after` when left out. None for one that
/// can't be read, as for a part past the last byte a u64 counts ([`part`]).
fn byte_range(s: &str, after: u64) -> Option<(u64, u64)> {
    let (len, at) = match s.trim().split_once('@') {
        Some((l, o)) => (l.trim().parse().ok()?, o.trim().parse().ok()?),
        None => (s.trim().parse().ok()?, after),
    };
    part(at, len)
}

/// A piece's part, `len` bytes from `start`, when its last byte (asked as `bytes=start-last`,
/// at least one byte) is one a u64 counts; None otherwise.
fn part(start: u64, len: u64) -> Option<(u64, u64)> {
    start.checked_add(len.max(1))?;
    Some((start, len))
}

/// A DASH format's pieces from yt-dlp (`fragments`, each its `url`, or a `path` from
/// `fragment_base_url`, with an optional `byte_range` {start, end} or `range` "a-b").
pub fn dash(format: &Value) -> Option<Vec<Piece>> {
    let base = format
        .get("fragment_base_url")
        .and_then(Value::as_str)
        .and_then(|b| Url::parse(b).ok());
    let fragments = format.get("fragments")?.as_array()?;
    let pieces: Option<Vec<Piece>> = fragments
        .iter()
        .map(|f| {
            let url = match f.get("url").and_then(Value::as_str) {
                Some(u) => Url::parse(u).ok()?,
                None => base.as_ref()?.join(f.get("path")?.as_str()?).ok()?,
            };
            let range = match (f.get("byte_range"), f.get("range").and_then(Value::as_str)) {
                (Some(r), _) => {
                    let start = r.get("start")?.as_u64()?;
                    let end = r.get("end")?.as_u64()?;
                    Some(part(start, end.checked_sub(start)?)?)
                }
                (None, Some(r)) => {
                    let (a, b) = r.split_once('-')?;
                    let (a, b): (u64, u64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
                    Some(part(a, b.checked_sub(a)?.checked_add(1)?)?)
                }
                (None, None) => None,
            };
            Some(Piece {
                url,
                range,
                key: None,
            })
        })
        .collect();
    pieces.filter(|p| !p.is_empty())
}

/// AES-128-CBC with `key` and `iv` over `data`, then its PKCS#7 padding taken off as yt-dlp's
/// `unpad_pkcs7` does (by the last byte). None: not whole blocks, or no such key.
pub fn decrypt(data: &[u8], key: &[u8; 16], iv: &[u8; 16]) -> Option<Vec<u8>> {
    use aws_lc_rs::cipher::{AES_128, DecryptingKey, DecryptionContext, UnboundCipherKey};
    if data.is_empty() || !data.len().is_multiple_of(16) {
        return None;
    }
    let k = DecryptingKey::cbc(UnboundCipherKey::new(&AES_128, key).ok()?).ok()?;
    let mut buf = data.to_vec();
    let n = k
        .decrypt(&mut buf, DecryptionContext::Iv128((*iv).into()))
        .ok()?
        .len();
    buf.truncate(n);
    let pad = *buf.last()? as usize;
    if (1..=16).contains(&pad) && pad <= buf.len() {
        buf.truncate(buf.len() - pad);
    }
    Some(buf)
}

/// The most a piece reserves for its body up front, whatever length an answer announces (the
/// body still grows to the piece's real size).
const PIECE_RESERVE: u64 = 1 << 20;

/// The most a piece sent compressed may uncompress to ([`uncoded`]): a piece is seconds of a
/// video, never this much.
const PIECE_MOST: usize = 512 << 20;

/// The most a key sent compressed may uncompress to; more is no AES-128 key.
const KEY_MOST: usize = 1 << 10;

/// `body`, an answer held whole, as it was before the server compressed it for the way with
/// `codings` (its `Content-Encoding`, #3430). MDM's own connection asks for no coding and leaves
/// one as it came (a download's file is decoded by the engine, `mdm_engine::coding`), yet some
/// servers compress a small answer anyway: a key's 16 bytes came as a 36-byte gzip stream. The
/// browser-like connection undoes its own codings, its answer then without the header. Err:
/// what's wrong with it, as "came compressed (gzip): <why>".
pub(crate) fn uncoded(body: Vec<u8>, codings: &[Coding], most: usize) -> Result<Vec<u8>, String> {
    if codings.is_empty() {
        return Ok(body);
    }
    coding::decode_bytes(&body, codings, most).map_err(|e| match e {
        coding::DecodeError::Data(c, why) => format!("came compressed ({c}): {why}"),
        coding::DecodeError::Io(e) => format!("came compressed: {e}"),
    })
}

/// The most files of a gallery downloaded at once (#769): Wikimedia's servers answer 429 Too
/// Many Requests to more (measured: 8 at once, 2 of them refused, again and again).
pub const GALLERY_AT_ONCE: u32 = 4;

/// Where the pieces go: joined into one file (a stream's, with its name for the pieces: yt-dlp's
/// format id), or each a file of its own (a gallery's).
#[derive(Clone, Debug)]
pub enum Target {
    Join(PathBuf, String),
    Files(Vec<PathBuf>),
}

/// Where a stream's pieces wait until they are joined: `<file>.mdm.pieces`.
pub fn folder(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".mdm.pieces");
    PathBuf::from(s)
}

/// A piece's file in the folder: `<index>` once whole.
fn piece_file(dir: &Path, i: usize) -> PathBuf {
    dir.join(format!("{i:06}"))
}

/// What the pieces in their folder are, as the run that downloaded them listed them: a line for
/// the stream, then one for each piece ([`identity`]).
const LIST: &str = "list";

/// What piece `p` is, for a later run to tell it's the same one: its file's name (the address's
/// last part: a new signature changes the query, or a folder of the path, a CDN the server) and
/// its part of that file.
fn identity(p: &Piece) -> String {
    let name = p
        .url
        .path_segments()
        .and_then(|mut s| s.next_back())
        .filter(|n| !n.is_empty())
        .unwrap_or(p.url.path());
    match p.range {
        Some((start, len)) => format!("{name} {start}+{len}"),
        None => name.to_owned(),
    }
}

/// The pieces an earlier run left in `dir` that aren't this list's (`pieces` of stream `tag`):
/// another stream's (yt-dlp chose another quality: the site offers a new one, #769), or another
/// piece at the same place (the playlist changed). They are removed, and this list is written
/// for the next run. How many went, and how many of the first pieces are still the same ones
/// (what an earlier run joined of them still counts, [`Joiner`]). A folder an earlier MDM left
/// without a list is taken as it is.
fn forget_others(dir: &Path, tag: &str, pieces: &[Piece]) -> (usize, usize) {
    let now: Vec<String> = std::iter::once(format!("stream {tag}"))
        .chain(pieces.iter().map(identity))
        .collect();
    let mut gone = 0;
    let mut same_start = pieces.len();
    if let Ok(was) = std::fs::read_to_string(dir.join(LIST)) {
        let was: Vec<&str> = was.lines().collect();
        let stream = was.first().copied() == now.first().map(String::as_str);
        for i in 0..pieces.len().max(was.len().saturating_sub(1)) {
            let same = stream && i < pieces.len() && was.get(i + 1).copied() == Some(&*now[i + 1]);
            if !same {
                same_start = same_start.min(i);
                if std::fs::remove_file(piece_file(dir, i)).is_ok() {
                    gone += 1;
                }
            }
        }
    }
    let _ = std::fs::write(dir.join(LIST), now.join("\n"));
    (gone, same_start)
}

/// What the joined pieces hold, told from their first bytes: the kind of file a player opens
/// them as while they come (#2541). A stream's own file name (yt-dlp's) may say otherwise: HLS's
/// MPEG-TS pieces are joined into a `.mp4` that yt-dlp remakes once they are all in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    /// MPEG-TS (HLS's usual pieces).
    Ts,
    /// MP4 (HLS's fMP4 pieces after their init section, DASH's MP4 pieces).
    Mp4,
    /// WebM (DASH's WebM pieces).
    Webm,
    /// AAC in ADTS frames, perhaps after an ID3 tag (HLS's packed audio).
    Aac,
}

impl Container {
    /// Told from the first bytes of the joined pieces; none when they are none of these (or
    /// too few to tell).
    pub fn sniff(b: &[u8]) -> Option<Container> {
        let adts = |b: &[u8]| b.len() >= 2 && b[0] == 0xff && b[1] & 0xf6 == 0xf0;
        if b.len() >= 4 && b[0] == 0x47 && b.get(188).is_none_or(|&s| s == 0x47) {
            return Some(Container::Ts);
        }
        if b.len() >= 8 && matches!(&b[4..8], b"ftyp" | b"styp" | b"moov" | b"moof" | b"sidx") {
            return Some(Container::Mp4);
        }
        if b.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
            return Some(Container::Webm);
        }
        if adts(b) {
            return Some(Container::Aac);
        }
        // An ID3 tag (HLS packed audio's timestamp), its size in four 7-bit bytes, then ADTS.
        if b.len() >= 10 && b.starts_with(b"ID3") {
            let size = b[6..10]
                .iter()
                .fold(0usize, |s, &x| (s << 7) | usize::from(x & 0x7f));
            return b
                .get(10 + size..)
                .filter(|r| adts(r))
                .map(|_| Container::Aac);
        }
        None
    }

    /// The extension a player knows it by.
    pub fn ext(self) -> &'static str {
        match self {
            Container::Ts => "ts",
            Container::Mp4 => "mp4",
            Container::Webm => "webm",
            Container::Aac => "aac",
        }
    }
}

/// A stream's joined pieces as they grow (#2541): its part file, how much of it is joined, in
/// order from the start, and what it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Growing {
    pub part: PathBuf,
    pub bytes: u64,
    pub container: Option<Container>,
}

/// The journal of the pieces joined so far, in the pieces' folder: each joined piece's end in
/// the part file, one a line; a piece gone for good (#3285) is joined as no bytes, its line
/// the end before it and [`MISSING`].
const JOINED: &str = "joined";

/// What a journal's line says after the end of a piece joined as missing (#3285).
const MISSING: &str = " missing";

/// The most pieces gone for good one after another that are skipped (#3285); one more fails the
/// stream: pieces gone in a row are a list that no longer holds (its addresses expired, on a
/// server that answers that with 404), not a piece lost here and there.
const GONE_IN_A_ROW: usize = 2;

/// How many first bytes tell the [`Container`].
const SNIFF: usize = 1024;

/// The pieces joined in order into the stream's part file as they come (#2541), each piece's
/// file removed once its bytes are in: the part grows from the start, so it plays while the rest
/// comes (Preview), the disk holds each byte once, and the end is a rename, not a copy of the
/// whole stream. What is joined is in the journal ([`JOINED`]), written after the bytes, before
/// the piece's file goes: a stop (or a crash) goes on from there.
struct Joiner {
    dir: PathBuf,
    part: PathBuf,
    /// The part file and the journal, open while pieces come (closed by [`Joiner::finish`]).
    out: Option<(std::fs::File, std::fs::File)>,
    /// Each joined piece's end in the part file.
    ends: Vec<u64>,
    /// The pieces gone for good (#3285): joined as no bytes when their turn comes. Shared with
    /// the connections, which add to it ([`Run::gone`]).
    gone: Arc<Mutex<BTreeSet<usize>>>,
    n: usize,
    container: Option<Container>,
    /// Tests: the journal's line is written, then its write fails (a drive that drops off).
    #[cfg(test)]
    fail_journal: bool,
}

/// The journal's ends, as far as they hold: whole lines only (a line cut short by a full disk
/// is no end), each past the one before (a line written twice is no new piece), but a piece
/// joined as missing (#3285), whose end is the one before; and which pieces those are.
fn journal_ends(text: &str) -> (Vec<u64>, BTreeSet<usize>) {
    let mut ends: Vec<u64> = Vec::new();
    let mut missing = BTreeSet::new();
    for line in text.split_inclusive('\n') {
        let Some(line) = line.strip_suffix('\n').map(str::trim) else {
            break;
        };
        let (number, gone) = match line.strip_suffix(MISSING) {
            Some(n) => (n.trim(), true),
            None => (line, false),
        };
        let Ok(e) = number.parse::<u64>() else {
            break;
        };
        let last = ends.last().copied();
        let follows = match gone {
            true => e == last.unwrap_or(0),
            false => last.is_none_or(|l| l < e),
        };
        if !follows {
            break;
        }
        if gone {
            missing.insert(ends.len());
        }
        ends.push(e);
    }
    (ends, missing)
}

/// The journal in `dir` written anew as `ends` say (the pieces of `gone` among them joined as
/// missing), and opened to add to.
fn write_journal(
    dir: &Path,
    ends: &[u64],
    gone: &BTreeSet<usize>,
) -> std::io::Result<std::fs::File> {
    let lines: String = ends
        .iter()
        .enumerate()
        .map(|(i, e)| match gone.contains(&i) {
            true => format!("{e}{MISSING}\n"),
            false => format!("{e}\n"),
        })
        .collect();
    std::fs::write(dir.join(JOINED), lines)?;
    std::fs::OpenOptions::new()
        .append(true)
        .open(dir.join(JOINED))
}

impl Joiner {
    /// The joiner of the `n` pieces in `dir` into `path`'s part file, going on from what an
    /// earlier run joined of the first `keep` (the pieces still the same, [`forget_others`]);
    /// the rest of the part file, from a stop or a crash between its bytes and its journal
    /// line, is cut off (that piece's file is still there, joined again).
    fn open(dir: &Path, path: &Path, n: usize, keep: usize) -> std::io::Result<Joiner> {
        use std::io::{Read, Seek, SeekFrom};
        let part = mdm_engine::naming::part_path(path);
        let (mut ends, mut gone) = match std::fs::read_to_string(dir.join(JOINED)) {
            Ok(text) => journal_ends(&text),
            Err(_) => Default::default(),
        };
        ends.truncate(keep.min(n));
        let mut out = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&part)?;
        let len = out.metadata()?.len();
        // A part shorter than its journal (changed by hand): only what it holds counts.
        while ends.last().is_some_and(|e| *e > len) {
            ends.pop();
        }
        gone.retain(|i| *i < ends.len());
        let at = ends.last().copied().unwrap_or(0);
        out.set_len(at)?;
        let mut container = None;
        if at > 0 {
            let mut head = vec![0; SNIFF.min(at as usize)];
            out.seek(SeekFrom::Start(0))?;
            out.read_exact(&mut head)?;
            container = Container::sniff(&head);
        }
        out.seek(SeekFrom::Start(at))?;
        let journal = write_journal(dir, &ends, &gone)?;
        Ok(Joiner {
            dir: dir.to_owned(),
            part,
            out: Some((out, journal)),
            ends,
            gone: Arc::new(Mutex::new(gone)),
            n,
            container,
            #[cfg(test)]
            fail_journal: false,
        })
    }

    fn joined(&self) -> usize {
        self.ends.len()
    }

    fn bytes(&self) -> u64 {
        self.ends.last().copied().unwrap_or(0)
    }

    fn growing(&self) -> Growing {
        Growing {
            part: self.part.clone(),
            bytes: self.bytes(),
            container: self.container,
        }
    }

    /// Every whole piece next in order joined (a piece gone for good as no bytes, #3285); how
    /// many. A piece that can't be written leaves the part file as it was before it (its file
    /// stays, joined again later).
    fn catch_up(&mut self) -> std::io::Result<usize> {
        use std::io::{Seek, SeekFrom, Write};
        let mut joined = 0;
        while self.ends.len() < self.n {
            let i = self.ends.len();
            let start = self.ends.last().copied().unwrap_or(0);
            let file = piece_file(&self.dir, i);
            let data = match std::fs::read(&file) {
                Ok(d) => Some(d),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(e),
            };
            let gone = self.gone.lock().unwrap().clone();
            let Some((out, journal)) = self.out.as_mut() else {
                return Err(std::io::Error::other("the stream's file is closed"));
            };
            let Some(data) = data else {
                if !gone.contains(&i) {
                    break;
                }
                // Gone for good: no bytes, its line says so.
                let written = writeln!(journal, "{start}{MISSING}")
                    .and_then(|()| mdm_engine::disk::flush_data(journal));
                if let Err(e) = written {
                    match write_journal(&self.dir, &self.ends, &gone) {
                        Ok(j) => *journal = j,
                        Err(_) => self.out = None,
                    }
                    return Err(e);
                }
                self.ends.push(start);
                joined += 1;
                continue;
            };
            let end = start + data.len() as u64;
            #[cfg(test)]
            let fail = self.fail_journal;
            #[cfg(not(test))]
            let fail = false;
            let written = out
                .write_all(&data)
                .and_then(|()| mdm_engine::disk::flush_data(out))
                .and_then(|()| writeln!(journal, "{end}"))
                .and_then(|()| match fail {
                    true => Err(std::io::Error::other("the journal can't be written")),
                    false => mdm_engine::disk::flush_data(journal),
                });
            if let Err(e) = written {
                // Back to before this piece, the part and the journal both: the journal never
                // says more than the part holds, nor a piece twice. One that can't be set back
                // closes the joining (the stream then fails at its end rather than join wrong).
                let back = out
                    .set_len(start)
                    .and_then(|()| out.seek(SeekFrom::Start(start)).map(drop))
                    .and_then(|()| write_journal(&self.dir, &self.ends, &gone));
                match back {
                    Ok(j) => *journal = j,
                    Err(_) => self.out = None,
                }
                return Err(e);
            }
            if self.ends.is_empty() {
                self.container = Container::sniff(&data[..data.len().min(SNIFF)]);
            }
            self.ends.push(end);
            // Its bytes are in the part and the journal says so: the piece's own file goes (one
            // the system won't let go of yet is left; the folder goes as the stream ends).
            let _ = std::fs::remove_file(&file);
            joined += 1;
        }
        Ok(joined)
    }

    /// All `n` pieces joined: the part file becomes `path`, and the stream's size. The part a
    /// program holds open and won't let be renamed (a player Preview opened it in, Windows) is
    /// copied to `path` instead, and left for the app to remove once the program lets go (its
    /// path is the second value): what yt-dlp does with `path` next (remaking it, merging it,
    /// removing it) can't then be refused for the player's sake.
    fn finish(&mut self, path: &Path) -> std::io::Result<(u64, Option<PathBuf>)> {
        if self.ends.len() != self.n {
            return Err(std::io::Error::other(format!(
                "piece {} isn't there",
                self.ends.len() + 1
            )));
        }
        // Closed before it is renamed (Windows renames no file open without sharing that).
        if let Some((out, _)) = self.out.take() {
            mdm_engine::disk::flush(&out)?;
        }
        let size = self.bytes();
        let renamed = craft_atomic::retry_rename(craft_atomic::RenameRetry::platform(), || {
            std::fs::rename(&self.part, path)
        });
        match renamed {
            Ok(()) => Ok((size, None)),
            Err(e) if self.part.exists() && !path.exists() => {
                let copy = self.dir.join("copy");
                let copied =
                    std::fs::copy(&self.part, &copy).and_then(|_| std::fs::rename(&copy, path));
                if copied.is_err() {
                    let _ = std::fs::remove_file(&copy);
                    return Err(e);
                }
                Ok((size, Some(self.part.clone())))
            }
            Err(e) => Err(e),
        }
    }
}

impl Run {
    /// "the piece", or "the file" for a gallery's.
    fn one(&self) -> &'static str {
        if self.files.is_some() {
            "the file"
        } else {
            "the piece"
        }
    }

    /// The next piece to download, a given-back one first. None: no piece is left, and the
    /// connection that asked no longer counts as going. Under `given_back`'s lock, as
    /// [`Run::give_back`]: a piece given back always finds a connection that takes it.
    fn take(&self) -> Option<usize> {
        let n = self.pieces.lock().unwrap().len();
        let mut given_back = self.given_back.lock().unwrap();
        let next = || Some(self.next.fetch_add(1, Ordering::SeqCst)).filter(|i| *i < n);
        let i = given_back.pop().or_else(next);
        if i.is_none() {
            self.going.fetch_sub(1, Ordering::SeqCst);
        }
        i
    }

    /// Whether [`Run::take`] would find a piece.
    fn pieces_left(&self) -> bool {
        let n = self.pieces.lock().unwrap().len();
        !self.given_back.lock().unwrap().is_empty() || self.next.load(Ordering::SeqCst) < n
    }

    /// Give piece `i` back. True: more connections are going than may (`at_most`), and the one
    /// that gave it back closes (it no longer counts as going).
    fn give_back(&self, i: usize) -> bool {
        let mut given_back = self.given_back.lock().unwrap();
        given_back.push(i);
        let most = self.at_most.load(Ordering::SeqCst);
        self.going
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |g| {
                (g > most).then(|| g - 1)
            })
            .is_ok()
    }

    /// Where piece `i` is saved once whole.
    fn file(&self, i: usize) -> PathBuf {
        match &self.files {
            Some(f) => f[i].clone(),
            None => piece_file(&self.dir, i),
        }
    }
}

/// What the pieces show while they come: bytes in, the pieces whole, each connection.
#[derive(Default)]
pub struct Shared {
    downloaded: AtomicU64,
    /// Bytes of the pieces whole, and how many.
    whole_bytes: AtomicU64,
    whole: AtomicUsize,
    /// Each piece's progress: (bytes in, its length when the server said it).
    each: Mutex<Vec<(u64, Option<u64>)>>,
    conns: Mutex<Vec<ConnView>>,
    notes: Mutex<Vec<String>>,
    /// A stream's pieces joined so far (#2541), while they come.
    growing: Mutex<Option<Growing>>,
    /// The part file a program held at the end, copied rather than renamed ([`Joiner::finish`]).
    kept: Mutex<Option<PathBuf>>,
    /// The pieces gone for good and skipped (#3285), from 0, as the stream ended.
    missing: Mutex<Vec<usize>>,
}

impl Shared {
    /// The stream's pieces joined so far, in order from its start (#2541): what Preview plays.
    pub fn growing(&self) -> Option<Growing> {
        self.growing.lock().unwrap().clone()
    }

    /// The part file a program (a player Preview opened) held as the stream ended: its bytes were
    /// copied to the stream's file, and it is left to remove once the program lets go.
    pub fn kept(&self) -> Option<PathBuf> {
        self.kept.lock().unwrap().clone()
    }

    /// The pieces gone for good that the stream was joined without (#3285), from 0.
    pub fn missing(&self) -> Vec<usize> {
        self.missing.lock().unwrap().clone()
    }

    fn note(&self, s: String) {
        self.notes.lock().unwrap().push(s);
    }

    /// The log lines since the last call.
    pub fn take_notes(&self) -> Vec<String> {
        std::mem::take(&mut *self.notes.lock().unwrap())
    }

    pub fn downloaded(&self) -> u64 {
        self.downloaded.load(Ordering::Relaxed)
    }

    /// The stream's size as far as it can be told: the pieces whole tell their average; before
    /// any, `estimate` (yt-dlp's). Never under what came.
    pub fn total(&self, pieces: usize, estimate: Option<u64>) -> Option<u64> {
        let whole = self.whole.load(Ordering::Relaxed);
        let bytes = self.whole_bytes.load(Ordering::Relaxed);
        let t = if whole == pieces && whole > 0 {
            Some(bytes)
        } else if whole >= 3 || (whole > 0 && estimate.is_none()) {
            Some(bytes / whole as u64 * pieces as u64)
        } else {
            estimate
        };
        t.map(|t| t.max(self.downloaded()))
    }

    /// The pieces as segments of a stream `total` long, each an equal share of it.
    pub fn segments(&self, total: u64) -> Vec<SegmentView> {
        let each = self.each.lock().unwrap();
        let n = each.len().max(1) as u64;
        each.iter()
            .enumerate()
            .map(|(i, (got, len))| {
                let start = total * i as u64 / n;
                let end = total * (i as u64 + 1) / n;
                let frac = match len {
                    Some(l) if *l > 0 => (*got as f64 / *l as f64).min(1.0),
                    _ if *got > 0 => 0.5,
                    _ => 0.0,
                };
                SegmentView {
                    start,
                    cursor: start + ((end - start) as f64 * frac) as u64,
                    end,
                }
            })
            .collect()
    }

    pub fn connections(&self) -> Vec<ConnView> {
        self.conns.lock().unwrap().clone()
    }
}

/// How the pieces of a stream ended.
#[derive(Debug)]
pub enum Ended {
    /// Joined into the stream's file.
    Done(u64),
    Stopped,
    Failed(String),
    /// The site refused the first pieces to MDM's own connection and to the browser-like one,
    /// before any piece came (#3370): the stream is yt-dlp's to download. What was refused.
    Refused(String),
}

/// Asks yt-dlp again for the stream's pieces (a refused piece: their addresses expired).
pub type Relist = Arc<dyn Fn() -> Result<Vec<Piece>, String> + Send + Sync>;

/// A refused piece: its address is dead (401, 403), as against one to try again.
enum PieceError {
    /// The piece can't be had from this list (its key refused, it can't be decrypted).
    Dead(String),
    /// 401 or 403: its address expired, or the site refuses MDM's own connection (a bot check
    /// that says nothing of itself, #3370).
    Forbidden(String),
    /// 404 or 410: the address is dead, or the piece gone for good from the server (#3285).
    Gone(String),
    /// The piece holds no media (#3146): empty, or only the picture a server dresses its pieces
    /// with. Asked again as `Again` is; still none after the retries, skipped as a piece gone
    /// for good is ([`skip_gone`]).
    Empty(String),
    Again(String),
    /// 429 or 503: the server wants fewer requests (for this long, when it says).
    Busy(String, Option<Duration>),
    /// The server, or the CDN in front of it, is down for now (500, 502, 504, Cloudflare's
    /// 520-524 and 530): tried again for `DOWN_PATIENCE`, then as `Again`.
    Down(String),
    /// The site's bot check refused it on the browser-like connection too (#1289): neither a
    /// new list nor another try gets past it.
    Refused(String),
    Stopped,
}

/// How long a piece whose server is down (`PieceError::Down`) is tried again before the stream
/// fails: a site behind Cloudflare is often back within minutes.
const DOWN_PATIENCE: Duration = Duration::from_secs(600);

/// A busy server (429, 503) leaves a stream at least this many connections: one alone fetched
/// the last pieces one after another, which looked stuck at 99 %.
const BUSY_AT_LEAST: usize = 2;

/// What every connection shares.
struct Run {
    /// MDM's own connection.
    direct: Direct,
    /// The browser-like connection, once a piece needed it (or the playlist did): every request
    /// goes on it from then on (#1289).
    browser: Mutex<Option<Connection>>,
    /// The engine's options, the browser-like connection's (its proxy, DNS, adapter).
    opts: mdm_engine::Options,
    headers: HeaderMap,
    pieces: Mutex<Vec<Piece>>,
    /// Bumped when the list is asked again: a piece of an older list asks again with the new.
    generation: AtomicU64,
    next: AtomicUsize,
    /// Pieces a connection gave back (the server was busy): taken before `next`.
    given_back: Mutex<Vec<usize>>,
    /// Connections still going.
    going: AtomicUsize,
    /// How many of a stream's connections may go on: halved each time the server is busy again
    /// after a pause, never below [`BUSY_AT_LEAST`].
    at_most: AtomicUsize,
    /// A connection has found no piece left: the ones waiting out a pause look again.
    none_left: tokio::sync::Notify,
    /// The connections a busy server turned away (429, 503) wait this long before they ask
    /// again: the `Retry-After` it gave, or a backoff that grows with `busy_streak`.
    busy_until: Mutex<Option<Instant>>,
    /// Pauses since the last piece came whole: the backoff's step. One step counts for a whole
    /// pause, however many connections the server turned away in it.
    busy_streak: AtomicU32,
    keys: tokio::sync::Mutex<HashMap<Url, [u8; 16]>>,
    dir: PathBuf,
    /// Each piece a file of its own (`Target::Files`): one that fails is left out, not fatal.
    files: Option<Vec<PathBuf>>,
    /// A stream's pieces gone for good and skipped (#3285), an earlier run's too: the joiner's.
    gone: Arc<Mutex<BTreeSet<usize>>>,
    /// A stream's pieces joined into its file as they come (#2541); none for a gallery's.
    joiner: Option<Arc<Mutex<Joiner>>>,
    /// The pieces an earlier run joined already: none of them is downloaded again.
    joined_before: usize,
    /// A piece couldn't be joined as it came (the log said so once).
    join_failed: AtomicBool,
    /// A piece came in this run (#3370): a refusal after that is no longer of the first pieces.
    came: AtomicBool,
    limiter: Arc<Limiter>,
    global: Option<Arc<Limiter>>,
    cancel: CancellationToken,
    shared: Arc<Shared>,
    max_retries: u32,
    retry_delay: Duration,
    relist: Relist,
    relisted: tokio::sync::Mutex<(u32, Option<Instant>)>,
    /// A part was answered with the whole file (the log says so once).
    whole_for_parts: AtomicBool,
}

/// Download `pieces` (a piece already whole is kept), `connections` at once, with `headers`,
/// under `limiter` (the download's own limit) and the engine's `opts` (its client, the limit for
/// all downloads, retries); then join them in order into the `target` file, or leave each in its
/// own (a gallery's: a file already there isn't counted as downloaded now). With `browser`, the
/// browser-like connection the playlist needed, every piece goes on it from the start.
#[allow(clippy::too_many_arguments)]
pub async fn download(
    pieces: Vec<Piece>,
    target: Target,
    headers: HeaderMap,
    opts: mdm_engine::Options,
    limiter: Arc<Limiter>,
    cancel: CancellationToken,
    shared: Arc<Shared>,
    relist: Relist,
    browser: Option<Connection>,
) -> Ended {
    let (path, tag, files) = match target {
        Target::Join(p, tag) => (Some(p), tag, None),
        Target::Files(f) => (None, String::new(), Some(f)),
    };
    let dir = match (&path, &files) {
        (Some(p), _) => folder(p),
        (None, Some(f)) => f
            .first()
            .and_then(|f| f.parent())
            .map(Path::to_owned)
            .unwrap_or_default(),
        (None, None) => unreachable!(),
    };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return Ended::Failed(format!("Cannot make the pieces' folder: {e}"));
    }
    if files.as_ref().is_some_and(|f| f.len() != pieces.len()) {
        return Ended::Failed("a file for each piece".into());
    }
    let Some(first) = pieces.first() else {
        return Ended::Failed("no pieces".into());
    };
    let direct = Direct::new(&opts);
    if let Err(e) = direct.client(&first.url) {
        return Ended::Failed(e);
    }
    let n = pieces.len();
    // An earlier run's pieces count only for the same stream and the same pieces; so does
    // what it joined of them.
    let mut joiner = None;
    if let (None, Some(path)) = (&files, &path) {
        let (gone, same_start) = forget_others(&dir, &tag, &pieces);
        if gone > 0 {
            shared.note(format!(
                "{gone} pieces on disk were of another list (another quality, or the playlist changed): downloaded again"
            ));
        }
        match Joiner::open(&dir, path, n, same_start) {
            Ok(j) => joiner = Some(j),
            Err(e) => return Ended::Failed(format!("Cannot open the stream's file: {e}")),
        }
    }
    let joined_before = joiner.as_ref().map_or(0, Joiner::joined);
    let gone = joiner
        .as_ref()
        .map_or_else(Default::default, |j| j.gone.clone());
    // The pieces already whole (an earlier run's), joined or not.
    {
        let mut each = shared.each.lock().unwrap();
        *each = vec![(0, None); n];
        if let Some(j) = &joiner {
            let mut start = 0;
            for (slot, end) in each.iter_mut().zip(&j.ends) {
                let len = end - start;
                start = *end;
                *slot = (len, Some(len));
            }
            shared.downloaded.fetch_add(j.bytes(), Ordering::Relaxed);
            shared.whole_bytes.fetch_add(j.bytes(), Ordering::Relaxed);
            shared.whole.fetch_add(j.joined(), Ordering::Relaxed);
            *shared.growing.lock().unwrap() = Some(j.growing());
        }
        for (i, slot) in each.iter_mut().enumerate().skip(joined_before) {
            // A gallery's file already there is gallery-dl's to tell ("already there").
            if files.is_some() {
                break;
            }
            if let Ok(m) = std::fs::metadata(piece_file(&dir, i)) {
                *slot = (m.len(), Some(m.len()));
                shared.downloaded.fetch_add(m.len(), Ordering::Relaxed);
                shared.whole_bytes.fetch_add(m.len(), Ordering::Relaxed);
                shared.whole.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    let had = shared.whole.load(Ordering::Relaxed);
    if had > 0 {
        shared.note(format!("Resuming: {had} of {n} pieces on disk"));
    }
    // A gallery's files: at most `GALLERY_AT_ONCE` at once, gentle with the sites (Wikimedia's
    // answer 429 to more).
    let most = if files.is_some() {
        GALLERY_AT_ONCE
    } else {
        u32::MAX
    };
    let connections = opts.connections().min(most).min(n as u32).max(1) as usize;
    let noun = if files.is_some() { "files" } else { "pieces" };
    shared.note(format!(
        "{n} {noun}, {connections} at once, from {}",
        first.url.host_str().unwrap_or("?")
    ));
    *shared.conns.lock().unwrap() = (0..connections)
        .map(|i| ConnView {
            id: i as u32,
            downloaded: 0,
            status: ConnStatus::Connecting,
            speed: 0,
            mirror: None,
        })
        .collect();
    if browser.is_some() {
        shared.note("The pieces go on the way a browser connects, as the playlist did".into());
    }
    let run = Arc::new(Run {
        direct,
        browser: Mutex::new(browser),
        opts: opts.clone(),
        headers,
        pieces: Mutex::new(pieces),
        generation: AtomicU64::new(0),
        next: AtomicUsize::new(0),
        given_back: Default::default(),
        going: AtomicUsize::new(connections),
        at_most: AtomicUsize::new(connections),
        none_left: Default::default(),
        busy_until: Mutex::new(None),
        busy_streak: AtomicU32::new(0),
        keys: Default::default(),
        dir: dir.clone(),
        files,
        gone,
        joiner: joiner.map(|j| Arc::new(Mutex::new(j))),
        joined_before,
        join_failed: AtomicBool::new(false),
        came: AtomicBool::new(false),
        limiter,
        global: opts.global.clone(),
        cancel,
        shared: shared.clone(),
        max_retries: opts.max_retries,
        retry_delay: opts.retry_delay,
        relist,
        relisted: Default::default(),
        whole_for_parts: AtomicBool::new(false),
    });
    let mut set = tokio::task::JoinSet::new();
    for c in 0..connections {
        set.spawn(connection(run.clone(), c));
    }
    let mut failure = None;
    while let Some(r) = set.join_next().await {
        match r {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                if failure.is_none() {
                    failure = Some(e);
                }
                run.cancel.cancel();
            }
            Err(_) => failure = Some(PieceError::Again("a connection stopped".into())),
        }
    }
    match failure {
        Some(PieceError::Stopped) => return Ended::Stopped,
        // Refused both ways before any piece came (#3370): yt-dlp's to download.
        Some(PieceError::Refused(e)) if !run.came.load(Ordering::SeqCst) => {
            // Nothing of it in the user's folder then: no empty part file, no pieces' folder
            // (yt-dlp makes the file its own way).
            if let (Some(path), Some(joiner), 0) = (&path, &run.joiner, had) {
                joiner.lock().unwrap().out = None;
                let _ = std::fs::remove_file(mdm_engine::naming::part_path(path));
                let _ = std::fs::remove_dir_all(&dir);
            }
            return Ended::Refused(e);
        }
        Some(
            PieceError::Dead(e)
            | PieceError::Forbidden(e)
            | PieceError::Gone(e)
            | PieceError::Empty(e)
            | PieceError::Again(e)
            | PieceError::Down(e)
            | PieceError::Busy(e, _)
            | PieceError::Refused(e),
        ) => {
            return Ended::Failed(e);
        }
        None if run.cancel.is_cancelled() => return Ended::Stopped,
        None => {}
    }
    let (Some(path), Some(joiner)) = (path, run.joiner.clone()) else {
        return Ended::Done(shared.downloaded());
    };
    // What wasn't joined as it came (a piece that couldn't be written then), then the file.
    let joined = tokio::task::spawn_blocking(move || {
        let mut j = joiner.lock().unwrap();
        j.catch_up()?;
        let finished = j.finish(&path)?;
        let _ = std::fs::remove_dir_all(&dir);
        Ok::<_, std::io::Error>(finished)
    })
    .await;
    *shared.growing.lock().unwrap() = None;
    match joined {
        Ok(Ok((size, kept))) => {
            let missing: Vec<usize> = run.gone.lock().unwrap().iter().copied().collect();
            if !missing.is_empty() {
                shared.note(format!(
                    "Joined without {} of {n} pieces, gone for good or holding no media: {}",
                    missing.len(),
                    numbers(&missing)
                ));
            }
            *shared.missing.lock().unwrap() = missing;
            if kept.is_some() {
                shared.note(
                    "A program (a player Preview opened) holds the joined pieces: they were copied to the stream's file, and are removed once it lets go".into(),
                );
            }
            *shared.kept.lock().unwrap() = kept;
            Ended::Done(size)
        }
        Ok(Err(e)) => Ended::Failed(format!("Cannot join the pieces: {e}")),
        Err(_) => Ended::Failed("Cannot join the pieces".into()),
    }
}

/// The pieces whole so far joined into the stream's file in order, beside the connections
/// (#2541). One that can't be written now is joined later, at the end at the latest (the log
/// says so once).
async fn join_whole(run: &Run) {
    let Some(joiner) = run.joiner.clone() else {
        return;
    };
    let shared = run.shared.clone();
    let joined = tokio::task::spawn_blocking(move || {
        let mut j = joiner.lock().unwrap();
        let r = j.catch_up();
        *shared.growing.lock().unwrap() = Some(j.growing());
        r
    })
    .await;
    if let Ok(Err(e)) = joined
        && !run.join_failed.swap(true, Ordering::Relaxed)
    {
        run.shared.note(format!(
            "The pieces can't be joined as they come ({e}): they are joined at the end"
        ));
    }
}

/// Wait out the pause a busy server asked for (`Run::busy_until`), or until no piece is left to
/// take: the other connections took them all meanwhile, and the download isn't held up.
async fn wait_busy(run: &Run) -> Result<(), PieceError> {
    loop {
        let none_left = run.none_left.notified();
        tokio::pin!(none_left);
        // Counted from here on: a piece taken between the look and the wait isn't missed.
        none_left.as_mut().enable();
        let Some(until) = *run.busy_until.lock().unwrap() else {
            return Ok(());
        };
        if until <= Instant::now() || !run.pieces_left() {
            return Ok(());
        }
        tokio::select! {
            _ = run.cancel.cancelled() => return Err(PieceError::Stopped),
            _ = none_left => {}
            _ = tokio::time::sleep_until(until.into()) => {}
        }
    }
}

/// One connection: the next piece not taken, until none is left.
async fn connection(run: Arc<Run>, c: usize) -> Result<(), PieceError> {
    // Times in a row a busy server turned this connection away.
    let mut turned_away = 0u32;
    'pieces: loop {
        let Some(i) = run.take() else {
            set_conn(&run, c, |v| {
                v.status = ConnStatus::Finished;
                v.speed = 0;
            });
            run.none_left.notify_waiters();
            return Ok(());
        };
        if i < run.joined_before || run.file(i).exists() {
            continue;
        }
        let mut failures = 0u32;
        let mut down_since = None;
        // The list in which the piece was first gone (404, 410), or first refused (401, 403).
        let mut gone_in = None;
        let mut forbidden_in = None;
        loop {
            if run.cancel.is_cancelled() {
                return Err(PieceError::Stopped);
            }
            let generation = run.generation.load(Ordering::SeqCst);
            let piece = run.pieces.lock().unwrap()[i].clone();
            set_conn(&run, c, |v| v.status = ConnStatus::Connecting);
            let last_try = failures >= run.max_retries;
            // Asked on the browser-like connection (#3370: a refusal there isn't MDM's own).
            let on_browser = run.browser().is_some();
            let got = fetch_piece(&run, c, i, &piece, last_try).await;
            if matches!(got, Err(PieceError::Down(_))) {
                down_since.get_or_insert_with(Instant::now);
            }
            match got {
                Ok(()) => {
                    run.busy_streak.store(0, Ordering::SeqCst);
                    turned_away = 0;
                    break;
                }
                // The server is down for now: wait it out (up to 30 s between tries).
                Err(PieceError::Down(e))
                    if down_since.is_some_and(|t: Instant| t.elapsed() < DOWN_PATIENCE) =>
                {
                    failures += 1;
                    let wait = (run.retry_delay * 2u32.saturating_pow(failures - 1))
                        .min(Duration::from_secs(30));
                    run.shared.note(format!(
                        "Connection {}: {e}; the server is down, again in {} s",
                        c + 1,
                        wait.as_secs().max(1)
                    ));
                    tokio::select! {
                        _ = run.cancel.cancelled() => return Err(PieceError::Stopped),
                        _ = tokio::time::sleep(wait) => {}
                    }
                }
                Err(PieceError::Stopped) => return Err(PieceError::Stopped),
                // A gallery's file that can't be had is left for gallery-dl.
                Err(
                    PieceError::Dead(e)
                    | PieceError::Forbidden(e)
                    | PieceError::Gone(e)
                    | PieceError::Refused(e),
                ) if run.files.is_some() => {
                    run.shared
                        .note(format!("File {}: {e}; left for gallery-dl", i + 1));
                    break;
                }
                // A gallery's file (Wikimedia's 429): extra connections close and give their
                // files back, as before (#769).
                Err(PieceError::Busy(e, _))
                    if run.files.is_some()
                        && run
                            .going
                            .try_update(Ordering::SeqCst, Ordering::SeqCst, |g| {
                                (g > 1).then(|| g - 1)
                            })
                            .is_ok() =>
                {
                    run.given_back.lock().unwrap().push(i);
                    run.shared.note(format!(
                        "Connection {}: {e}; closed, the others go on",
                        c + 1
                    ));
                    set_conn(&run, c, |v| {
                        v.status = ConnStatus::Finished;
                        v.speed = 0;
                    });
                    return Ok(());
                }
                // A stream's server is busy (429, 503): too many connections at once, or too
                // many requests. The connection gives its piece back. Each time the server is
                // busy again after a pause, half of the connections may go on, and the ones it
                // turns away above that close; the others wait the pause out and go on in
                // parallel. A connection it still serves isn't held up. A pause counts once,
                // however many connections were turned away in it.
                Err(PieceError::Busy(e, wait)) if run.files.is_none() => {
                    turned_away += 1;
                    let now = Instant::now();
                    let wait = {
                        let mut until = run.busy_until.lock().unwrap();
                        let streak = if until.is_none_or(|u| u <= now) {
                            let half = run.at_most.load(Ordering::SeqCst).div_ceil(2);
                            run.at_most
                                .fetch_min(half.max(BUSY_AT_LEAST), Ordering::SeqCst);
                            run.busy_streak.fetch_add(1, Ordering::SeqCst) + 1
                        } else {
                            run.busy_streak.load(Ordering::SeqCst).max(1)
                        };
                        if streak > run.max_retries.saturating_mul(4).max(24) {
                            return Err(PieceError::Again(format!("piece {}: {e}", i + 1)));
                        }
                        let step = streak.max(turned_away) - 1;
                        let backoff = run.retry_delay * 2u32.saturating_pow(step.min(6));
                        let wait = wait
                            .unwrap_or(backoff)
                            .max(backoff)
                            .min(Duration::from_secs(60));
                        *until = Some(until.map_or(now + wait, |u| u.max(now + wait)));
                        wait
                    };
                    if run.give_back(i) {
                        run.shared.note(format!(
                            "Connection {}: {e}; the server is busy: closed, the others go on",
                            c + 1
                        ));
                        set_conn(&run, c, |v| {
                            v.status = ConnStatus::Finished;
                            v.speed = 0;
                        });
                        return Ok(());
                    }
                    run.shared.note(format!(
                        "Connection {}: {e}; the server is busy, waiting {} s",
                        c + 1,
                        wait.as_secs().max(1)
                    ));
                    wait_busy(&run).await?;
                    continue 'pieces;
                }
                Err(PieceError::Busy(e, wait)) => {
                    failures += 1;
                    if failures > run.max_retries {
                        if run.files.is_some() {
                            run.shared
                                .note(format!("File {}: {e}; left for gallery-dl", i + 1));
                            break;
                        }
                        return Err(PieceError::Again(format!("piece {}: {e}", i + 1)));
                    }
                    let backoff = run.retry_delay * 2u32.saturating_pow(failures - 1);
                    let wait = wait
                        .unwrap_or(backoff)
                        .max(backoff)
                        .min(Duration::from_secs(60));
                    run.shared.note(format!(
                        "Connection {}: {e}; again in {} s",
                        c + 1,
                        wait.as_secs().max(1)
                    ));
                    tokio::select! {
                        _ = run.cancel.cancelled() => return Err(PieceError::Stopped),
                        _ = tokio::time::sleep(wait) => {}
                    }
                }
                Err(PieceError::Again(e) | PieceError::Down(e))
                    if run.files.is_some() && failures >= run.max_retries =>
                {
                    run.shared
                        .note(format!("File {}: {e}; left for gallery-dl", i + 1));
                    break;
                }
                Err(PieceError::Refused(e)) => {
                    return Err(PieceError::Refused(format!("piece {}: {e}", i + 1)));
                }
                Err(PieceError::Dead(e)) => {
                    run.shared.note(format!("Piece {}: {e}", i + 1));
                    if !relist(&run, generation).await {
                        return Err(PieceError::Dead(e));
                    }
                }
                // Refused (401, 403): its address expired, and a new list is asked for. Before
                // any piece came, refused in the new list too, or with no new list to be had, it
                // is the site refusing MDM's own connection (#3370): the pieces go on the way a
                // browser connects.
                Err(PieceError::Forbidden(e)) => {
                    run.shared.note(format!("Piece {}: {e}", i + 1));
                    let listed_again = forbidden_in.is_some_and(|g| generation > g);
                    forbidden_in.get_or_insert(generation);
                    // Refused before any piece came, not on the browser-like connection: a bot
                    // check (#3370) rather than an address that expired, once a new list didn't
                    // help. Asked the way a browser connects; with no such connection (a build
                    // without it, Windows 7), yt-dlp's to download.
                    let first = !on_browser && !run.came.load(Ordering::SeqCst);
                    if listed_again && first {
                        if run.first_refused(on_browser, &piece.url, &e) {
                            continue;
                        }
                        return Err(PieceError::Refused(format!("piece {}: {e}", i + 1)));
                    }
                    if relist(&run, generation).await {
                        continue;
                    }
                    if first {
                        if run.first_refused(on_browser, &piece.url, &e) {
                            continue;
                        }
                        return Err(PieceError::Refused(format!("piece {}: {e}", i + 1)));
                    }
                    return Err(PieceError::Dead(e));
                }
                // Gone: its address expired, or the piece is gone for good (#3285). A new list
                // is asked for, as for an expired one; still gone in it, or none to be had, the
                // piece is skipped as yt-dlp skips it.
                Err(PieceError::Gone(e)) => {
                    let listed_again = gone_in.is_some_and(|g| generation > g);
                    if !listed_again {
                        gone_in.get_or_insert(generation);
                        run.shared.note(format!("Piece {}: {e}", i + 1));
                        if relist(&run, generation).await {
                            continue;
                        }
                    }
                    let why = match listed_again {
                        true => "in the new list too",
                        false => "and no new list came",
                    };
                    skip_gone(&run, i, &e, why)?;
                    join_whole(&run).await;
                    break;
                }
                // Still no media in it once its retries are over (#3146): skipped as a piece
                // gone for good is, within the same limits.
                Err(PieceError::Empty(e)) if failures >= run.max_retries => {
                    let why = format!("after {} tries", failures + 1);
                    skip_gone(&run, i, &e, &why)?;
                    join_whole(&run).await;
                    break;
                }
                Err(PieceError::Again(e) | PieceError::Down(e) | PieceError::Empty(e)) => {
                    failures += 1;
                    if failures > run.max_retries {
                        return Err(PieceError::Again(format!("piece {}: {e}", i + 1)));
                    }
                    run.shared
                        .note(format!("Connection {}: {e}; retrying", c + 1));
                    let wait = run.retry_delay * 2u32.saturating_pow(failures - 1);
                    tokio::select! {
                        _ = run.cancel.cancelled() => return Err(PieceError::Stopped),
                        _ = tokio::time::sleep(wait.min(Duration::from_secs(30))) => {}
                    }
                }
            }
        }
    }
}

/// Piece `i`, gone for good (`e`, and `why` it is given up: in a new list too, no new list came)
/// or still holding no media after its retries (#3146), skipped as yt-dlp's downloaders skip a
/// fragment they can't get (#3285): the stream is joined without it, and the log says so. Not
/// the first piece (yt-dlp fails the stream there: nothing to start the file with), nor one that
/// with the pieces gone beside it makes more than [`GONE_IN_A_ROW`] one after another: those
/// fail the stream (`PieceError::Gone`).
fn skip_gone(run: &Run, i: usize, e: &str, why: &str) -> Result<(), PieceError> {
    let n = run.pieces.lock().unwrap().len();
    if i == 0 {
        return Err(PieceError::Gone(format!("piece 1: {e}")));
    }
    {
        let mut gone = run.gone.lock().unwrap();
        gone.insert(i);
        let first = (0..=i).rev().take_while(|k| gone.contains(k)).last();
        let last = (i..n).take_while(|k| gone.contains(k)).last();
        if let (Some(first), Some(last)) = (first, last)
            && last - first + 1 > GONE_IN_A_ROW
        {
            gone.remove(&i);
            return Err(PieceError::Gone(format!(
                "pieces {} to {}: {e}: so many gone one after another are a list that no longer holds",
                first + 1,
                last + 1
            )));
        }
    }
    run.shared.note(format!(
        "Piece {} of {n}: {e} {why}; skipped, as yt-dlp skips a piece it can't get: the video misses it",
        i + 1
    ));
    run.shared.each.lock().unwrap()[i] = (0, Some(0));
    run.shared.whole.fetch_add(1, Ordering::Relaxed);
    Ok(())
}

/// Pieces' numbers as the log gives them (from 1): "3, 15".
fn numbers(pieces: &[usize]) -> String {
    let n: Vec<String> = pieces.iter().map(|i| (i + 1).to_string()).collect();
    n.join(", ")
}

/// The list asked of yt-dlp again after a refused piece of list `generation` (once for all
/// connections; at most 5 times, and not within 10 s of one that didn't help). True when there
/// is a newer list to try.
async fn relist(run: &Run, generation: u64) -> bool {
    let mut asked = run.relisted.lock().await;
    if run.generation.load(Ordering::SeqCst) != generation {
        return true;
    }
    if asked.0 >= 5
        || asked
            .1
            .is_some_and(|t| t.elapsed() < Duration::from_secs(10))
    {
        return false;
    }
    asked.0 += 1;
    run.shared
        .note("Asking yt-dlp for the pieces' new addresses".into());
    let relist = run.relist.clone();
    let got = tokio::task::spawn_blocking(move || relist()).await;
    let n = run.pieces.lock().unwrap().len();
    match got {
        Ok(Ok(new)) if new.len() == n => {
            *run.pieces.lock().unwrap() = new;
            run.generation.fetch_add(1, Ordering::SeqCst);
            asked.1 = None;
            true
        }
        Ok(Ok(new)) => {
            asked.1 = Some(Instant::now());
            run.shared.note(format!(
                "The new list has {} pieces instead of {n}",
                new.len()
            ));
            false
        }
        Ok(Err(e)) => {
            asked.1 = Some(Instant::now());
            run.shared.note(e);
            false
        }
        Err(_) => {
            asked.1 = Some(Instant::now());
            false
        }
    }
}

fn set_conn(run: &Run, c: usize, f: impl FnOnce(&mut ConnView)) {
    if let Some(v) = run.shared.conns.lock().unwrap().get_mut(c) {
        f(v);
    }
}

/// The key at `uri` (16 bytes), fetched once.
async fn key_of(run: &Run, uri: &Url) -> Result<[u8; 16], PieceError> {
    let mut keys = run.keys.lock().await;
    if let Some(k) = keys.get(uri) {
        return Ok(*k);
    }
    let mut resp = ask(run, uri, None, "the key").await?;
    let status = resp.status();
    if !(200..300).contains(&status) {
        // A key gone is no piece to skip (#3285): the pieces it decrypts can't be had.
        return Err(
            match dead_or_again(status, "the key", retry_after(resp.headers())) {
                PieceError::Gone(e) => PieceError::Dead(e),
                other => other,
            },
        );
    }
    // A coding MDM doesn't know leaves it as it came: the length below then says what's wrong.
    let codings = coding::codings(resp.headers()).unwrap_or_default();
    let mut body = Vec::new();
    loop {
        let chunk = tokio::select! {
            _ = run.cancel.cancelled() => return Err(PieceError::Stopped),
            c = resp.chunk() => c,
        };
        match chunk {
            Ok(Some(c)) => body.extend_from_slice(&c),
            Ok(None) => break,
            Err(e) => return Err(PieceError::Again(format!("the key: {e}"))),
        }
    }
    let body =
        uncoded(body, &codings, KEY_MOST).map_err(|e| PieceError::Again(format!("the key {e}")))?;
    let key: [u8; 16] = body
        .as_slice()
        .try_into()
        .map_err(|_| PieceError::Dead(format!("the key is {} bytes, not 16", body.len())))?;
    keys.insert(uri.clone(), key);
    Ok(key)
}

fn dead_or_again(status: u16, what: &str, retry_after: Option<Duration>) -> PieceError {
    let e = format!("{what}: the server answered {status}");
    match status {
        401 | 403 => PieceError::Forbidden(e),
        404 | 410 => PieceError::Gone(e),
        429 | 503 => PieceError::Busy(e, retry_after),
        500 | 502 | 504 | 520..=524 | 530 => PieceError::Down(e),
        _ => PieceError::Again(e),
    }
}

/// `Retry-After` in seconds (a date isn't read: the backoff stands then).
fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    headers
        .get(reqwest::header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
        .map(Duration::from_secs)
}

/// An answer on MDM's own connection or on the browser-like one (#1289).
enum Answer {
    Http(reqwest::Response),
    Browser(browserlike::Answer),
}

impl Answer {
    fn status(&self) -> u16 {
        match self {
            Answer::Http(r) => r.status().as_u16(),
            Answer::Browser(a) => a.status.as_u16(),
        }
    }

    fn headers(&self) -> &HeaderMap {
        match self {
            Answer::Http(r) => r.headers(),
            Answer::Browser(a) => &a.headers,
        }
    }

    fn content_length(&self) -> Option<u64> {
        match self {
            Answer::Http(r) => r.content_length(),
            Answer::Browser(a) => a.content_length(),
        }
    }

    async fn chunk(&mut self) -> Result<Option<bytes::Bytes>, String> {
        match self {
            Answer::Http(r) => r.chunk().await.map_err(|e| e.to_string()),
            Answer::Browser(a) => a.chunk().await.map_err(|e| e.to_string()),
        }
    }
}

impl Run {
    fn browser(&self) -> Option<Connection> {
        self.browser.lock().unwrap().clone()
    }

    /// A first piece (at `url`) refused (`e`, 401 or 403) before any piece came, on MDM's own
    /// connection (#3370): the browser-like connection from now on, when this build has one.
    /// True too when another connection made it meanwhile: the piece goes on it. False: refused
    /// on that connection (`on_browser`), a piece came already (its address expired), or none
    /// can be made: the refusal stands.
    fn first_refused(&self, on_browser: bool, url: &Url, e: &str) -> bool {
        if on_browser {
            return false;
        }
        if self.browser().is_some() {
            return true;
        }
        if self.came.load(Ordering::SeqCst) {
            return false;
        }
        let made = self.browser_for(url, "the first pieces", 403).is_some();
        if made {
            self.shared.note(format!(
                "Refused before any piece came ({e}): not an address that expired"
            ));
        }
        made
    }

    /// The browser-like connection, made the first time a piece (at `url`) needs it, when this
    /// build has one; the pieces after it go on it from the start. None: it can't be made (the
    /// reason noted), and the refusal stands.
    fn browser_for(&self, url: &Url, what: &str, status: u16) -> Option<Connection> {
        if !browserlike::AVAILABLE {
            return None;
        }
        let mut b = self.browser.lock().unwrap();
        if let Some(c) = &*b {
            return Some(c.clone());
        }
        let host = url.host_str().unwrap_or("?");
        match Connection::new(&self.opts, url, &self.headers) {
            Ok(c) => {
                self.shared.note(format!(
                    "{host} refused {what} as a program's ({status}); the pieces go on the way a browser connects"
                ));
                *b = Some(c.clone());
                Some(c)
            }
            Err(e) => {
                self.shared
                    .note(format!("{host}, asked the way a browser connects: {e}"));
                None
            }
        }
    }
}

/// The site rules' headers for a request to `url` (#3285), to go on top of the stream's own: a
/// stream's pieces often sit on another host than its page, and what yt-dlp gave the stream (the
/// add-on's page as its Referer) can be what that host refuses. As for a file's download
/// (#1778), a rule's header replaces the one of its name, a rule's User-Agent is the request's,
/// and the headers MDM sets itself (a Range) are never a rule's. Asked for each address a
/// request goes to, its redirects' too: a rule's headers are for the sites it names.
pub(crate) fn site_headers(url: &Url) -> HeaderMap {
    crate::ruleheaders::headers_of(&crate::proc::site_settings(url))
}

/// Most redirects a request follows, as the engine's do.
const REDIRECTS: usize = 20;

/// MDM's own connection for a stream's playlist, its pieces and its keys (#3285): each redirect
/// is followed here, so that every address gets the site rules' headers for it and no other's.
/// One client for each server, kept: its connections serve the pieces after.
pub(crate) struct Direct {
    opts: mdm_engine::Options,
    clients: Mutex<HashMap<url::Origin, reqwest::Client>>,
}

impl Direct {
    pub(crate) fn new(opts: &mdm_engine::Options) -> Direct {
        Direct {
            opts: opts.clone(),
            clients: Default::default(),
        }
    }

    /// The client for `url`'s server (its proxy and network adapter are that server's).
    fn client(&self, url: &Url) -> Result<reqwest::Client, String> {
        let mut clients = self.clients.lock().unwrap();
        if let Some(c) = clients.get(&url.origin()) {
            return Ok(c.clone());
        }
        let c = mdm_engine::hop_client(&self.opts, url).map_err(|e| e.to_string())?;
        clients.insert(url.origin(), c.clone());
        Ok(c)
    }

    /// `GET url` with `headers` (the stream's own; its credentials stay on their site), and at
    /// each address the site rules' for it in place of those of their names, as they go on that
    /// kind of connection (`mdm_engine::ruleheaders::for_connection`).
    pub(crate) async fn get(
        &self,
        url: &Url,
        headers: &HeaderMap,
    ) -> Result<reqwest::Response, String> {
        let (mut url, mut headers) = (url.clone(), headers.clone());
        // An address on the way was HTTPS.
        let mut secure = false;
        for _ in 0..=REDIRECTS {
            secure |= url.scheme() == "https";
            let mut sent = headers.clone();
            // Each replaces the one of its name.
            sent.extend(mdm_engine::ruleheaders::for_connection(
                site_headers(&url),
                &url,
                secure,
            ));
            let resp = self
                .client(&url)?
                .get(url.clone())
                .headers(sent)
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let next = matches!(resp.status().as_u16(), 301 | 302 | 303 | 307 | 308)
                .then(|| resp.headers().get(reqwest::header::LOCATION))
                .flatten()
                .and_then(|to| std::str::from_utf8(to.as_bytes()).ok())
                .and_then(|to| url.join(to).ok())
                .filter(|to| matches!(to.scheme(), "http" | "https"));
            // An answer that leads nowhere is the answer.
            let Some(next) = next else {
                return Ok(resp);
            };
            headers = mdm_engine::scoped_headers(&headers, &url, &next);
            url = next;
        }
        Err("too many redirects".into())
    }
}

/// `url` (its part `range`) asked on the connection the pieces go on: MDM's own, or the
/// browser-like one once a piece needed it. A refusal as a program's (`refuses_programs`) is
/// asked again the way a browser connects (#1289). The answer as it came, whatever its status;
/// a refusal of the browser-like connection too is `PieceError::Refused`.
async fn ask(
    run: &Run,
    url: &Url,
    range: Option<(u64, u64)>,
    what: &str,
) -> Result<Answer, PieceError> {
    let mut headers = run.headers.clone();
    if let Some((start, len)) = range {
        // Within a u64: every piece's part is made so ([`part`]).
        let r = format!("bytes={start}-{}", start + len.max(1) - 1);
        headers.insert(RANGE, HeaderValue::from_str(&r).expect("ascii"));
    }
    let browser = match run.browser() {
        Some(b) => b,
        None => {
            let sent = tokio::select! {
                _ = run.cancel.cancelled() => return Err(PieceError::Stopped),
                r = run.direct.get(url, &headers) => r,
            };
            let resp = sent.map_err(PieceError::Again)?;
            if !browserlike::refuses_programs(resp.status(), resp.headers()) {
                return Ok(Answer::Http(resp));
            }
            match run.browser_for(url, what, resp.status().as_u16()) {
                Some(b) => b,
                None => return Ok(Answer::Http(resp)),
            }
        }
    };
    let answer = match browser
        .get(url.clone(), headers, site_headers, &run.cancel)
        .await
    {
        Ok(a) => a,
        Err(mdm_engine::Error::Cancelled) => return Err(PieceError::Stopped),
        Err(e) => return Err(PieceError::Again(format!("{what}: {e}"))),
    };
    // Before any piece came, a 401 or 403 there too is the site refusing (#3370), not an
    // address that expired.
    let first = !run.came.load(Ordering::SeqCst) && matches!(answer.status.as_u16(), 401 | 403);
    if first || browserlike::refuses_programs(answer.status, &answer.headers) {
        return Err(PieceError::Refused(format!(
            "{what}: the site refused it ({}), the way a browser connects too",
            answer.status.as_u16()
        )));
    }
    Ok(Answer::Browser(answer))
}

/// A PNG's signature, and its end: the IEND chunk, whose CRC is a fixed constant.
const PNG: &[u8] = &[137, 80, 78, 71, 13, 10, 26, 10];
const PNG_END: &[u8] = &[0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130];

/// A piece as the media it holds (#3146), or none when it holds none: empty, or only a picture
/// (the 1x1 PNG some servers dress their pieces with, answered on its own with a 200). A picture
/// in front of media is taken off by the caller: what follows it is the piece — whole MPEG-TS
/// packets (a sync byte every 188, as the dressed pieces carry them) or another container.
/// A piece with no picture in front is itself, checked no further.
fn piece_media(data: &[u8]) -> Option<&[u8]> {
    let mut rest = data;
    while rest.starts_with(PNG) {
        let end = rest.windows(PNG_END.len()).position(|w| w == PNG_END)?;
        rest = &rest[end + PNG_END.len()..];
    }
    if rest.is_empty() {
        return None;
    }
    if std::ptr::eq(rest, data) {
        return Some(rest);
    }
    // MPEG-TS after a picture must be whole packets: a sync byte every 188 bytes (a stub of
    // one packet's start is the picture's leavings, not media; `sniff` alone would take it).
    let media = if rest.first() == Some(&0x47) {
        rest.len().is_multiple_of(188) && rest.chunks(188).all(|p| p.first() == Some(&0x47))
    } else {
        Container::sniff(rest).is_some()
    };
    media.then_some(rest)
}

/// Whether `body`, a piece that came without a length (a connection closed early ends it as if
/// whole), came short as far as it can tell: encrypted, not whole AES blocks; MPEG-TS, not whole
/// 188-byte packets.
fn short_without_length(body: &[u8], encrypted: bool) -> bool {
    if encrypted {
        !body.len().is_multiple_of(16)
    } else {
        body.first() == Some(&0x47) && !body.len().is_multiple_of(188)
    }
}

/// Piece `i` on connection `c`: downloaded under the limits, decrypted, saved whole. `last_try`:
/// a piece without a length that looks short is taken as it is ([`short_without_length`]: it
/// may be a server's odd one).
async fn fetch_piece(
    run: &Run,
    c: usize,
    i: usize,
    piece: &Piece,
    last_try: bool,
) -> Result<(), PieceError> {
    let mut resp = ask(run, &piece.url, piece.range, run.one()).await?;
    let status = resp.status();
    if !(200..300).contains(&status) {
        return Err(dead_or_again(
            status,
            run.one(),
            retry_after(resp.headers()),
        ));
    }
    // A part asked and the whole file answered (a server that ignores `Range`): only the part is
    // the piece, cut from the file as it comes; the rest isn't read.
    let cut = piece.range.filter(|_| status == 200);
    if cut.is_some() && !run.whole_for_parts.swap(true, Ordering::Relaxed) {
        run.shared.note(format!(
            "{} sends the whole file for each part asked: each piece is cut from it",
            piece.url.host_str().unwrap_or("?")
        ));
    }
    let len = match cut {
        Some((_, part)) => Some(part),
        None => resp.content_length(),
    };
    // Its coding, undone once it's all in (#3430); its length and the bytes counted are the
    // coded ones, as they come. A part asked by its range is a range of the coded bytes: left as
    // it came. A gallery's file compressed itself (a `.gz`) stays so, as the engine keeps one.
    let codings = match piece.range {
        Some(_) => Vec::new(),
        None => {
            let name = run.file(i);
            let name = name.file_name().unwrap_or_default().to_string_lossy();
            match coding::plan(resp.headers(), &name) {
                coding::Plan::Decode(list) => list,
                _ => Vec::new(),
            }
        }
    };
    // The announced length is a hint for the reservation only.
    let mut body = Vec::with_capacity(len.unwrap_or(0).min(PIECE_RESERVE) as usize);
    run.shared.each.lock().unwrap()[i] = (0, len);
    set_conn(run, c, |v| v.status = ConnStatus::Receiving);
    let started = Instant::now();
    let mut got = 0u64;
    // How far into the answer (the whole file's, when cut).
    let mut at = 0u64;
    let undo = |got: u64| {
        run.shared.downloaded.fetch_sub(got, Ordering::Relaxed);
        run.shared.each.lock().unwrap()[i] = (0, None);
    };
    loop {
        let chunk = tokio::select! {
            _ = run.cancel.cancelled() => {
                undo(got);
                return Err(PieceError::Stopped);
            }
            c = resp.chunk() => c,
        };
        let chunk = match chunk {
            Ok(Some(c)) => c,
            Ok(None) => break,
            Err(e) => {
                undo(got);
                return Err(PieceError::Again(e.to_string()));
            }
        };
        let n = chunk.len() as u64;
        let paid = async {
            run.limiter.acquire(n).await;
            if let Some(g) = &run.global {
                g.acquire(n).await;
            }
        };
        tokio::select! {
            _ = run.cancel.cancelled() => {
                undo(got);
                return Err(PieceError::Stopped);
            }
            _ = paid => {}
        }
        // The part's bytes of this chunk (all of it, unless cut). Within a u64: every piece's
        // part is made so ([`part`]).
        let kept = match cut {
            Some((start, part)) => {
                let from = start.saturating_sub(at).min(n) as usize;
                let to = (start + part).saturating_sub(at).min(n) as usize;
                &chunk[from..to]
            }
            None => &chunk[..],
        };
        at += n;
        let k = kept.len() as u64;
        body.extend_from_slice(kept);
        got += k;
        run.shared.downloaded.fetch_add(k, Ordering::Relaxed);
        run.shared.each.lock().unwrap()[i].0 = got;
        let secs = started.elapsed().as_secs_f64().max(0.001);
        set_conn(run, c, |v| {
            v.downloaded += k;
            v.speed = (got as f64 / secs) as u64;
        });
        if cut.is_some_and(|(start, part)| at >= start + part) {
            break;
        }
    }
    if len.is_some_and(|l| l != got) {
        undo(got);
        return Err(PieceError::Again(format!("{} came short", run.one())));
    }
    let body = match uncoded(body, &codings, PIECE_MOST) {
        Ok(b) => b,
        Err(e) => {
            undo(got);
            return Err(PieceError::Again(format!("{} {e}", run.one())));
        }
    };
    // No length said: a connection closed early looks like the end. A gallery's file is
    // gallery-dl's to check.
    if len.is_none()
        && run.files.is_none()
        && !last_try
        && short_without_length(&body, piece.key.is_some())
    {
        undo(got);
        return Err(PieceError::Again(format!(
            "{} came short ({} bytes, no length said)",
            run.one(),
            got
        )));
    }
    set_conn(run, c, |v| v.speed = 0);
    let mut data = match &piece.key {
        Some(k) => {
            let key = key_of(run, &k.uri).await?;
            decrypt(&body, &key, &k.iv)
                .ok_or_else(|| PieceError::Dead("the piece can't be decrypted".into()))?
        }
        None => body,
    };
    // #3146: a piece holding no media (empty, or only the picture a server dresses its pieces
    // with, answered with a 200) is asked again rather than saved as it is; when the retries
    // are over it is skipped as a piece gone for good is (in `connection`, `skip_gone`), the log
    // saying so, instead of being joined into a file silently broken. A picture in front of
    // real media is taken off. A piece a playlist asks for zero bytes holds none by design, and
    // a gallery's file is gallery-dl's to check.
    if run.files.is_none() && !piece.range.is_some_and(|(_, len)| len == 0) {
        match piece_media(&data) {
            Some(media) => {
                if media.len() != data.len() {
                    run.shared.note(format!(
                        "{} came dressed as a picture: the picture is taken off",
                        run.one()
                    ));
                    data = media.to_vec();
                }
            }
            None => {
                undo(got);
                return Err(PieceError::Empty(format!(
                    "{} holds no media: {} bytes came, and no media in them",
                    run.one(),
                    got
                )));
            }
        }
    }
    let file = run.file(i);
    let part = {
        let mut s = file.as_os_str().to_owned();
        s.push(".mdm.part");
        PathBuf::from(s)
    };
    let size = data.len() as u64;
    let written = tokio::task::spawn_blocking(move || {
        std::fs::write(&part, &data).and_then(|_| std::fs::rename(&part, &file))
    })
    .await;
    // A disk full, a read-only folder: no new list of addresses can help, so this is not a
    // piece the site refused (`Dead`, which asks yt-dlp again).
    if let Err(e) = written.map_err(std::io::Error::other).and_then(|w| w) {
        undo(got);
        return Err(PieceError::Again(format!(
            "{} can't be saved: {e}",
            run.one()
        )));
    }
    run.shared.whole_bytes.fetch_add(size, Ordering::Relaxed);
    run.shared.whole.fetch_add(1, Ordering::Relaxed);
    run.came.store(true, Ordering::SeqCst);
    join_whole(run).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Url {
        Url::parse("https://cdn.example/v/720p/index.m3u8?sig=1").unwrap()
    }

    #[test]
    fn a_server_that_is_down_is_waited_out() {
        for s in [500, 502, 504, 520, 523, 524, 530] {
            assert!(
                matches!(dead_or_again(s, "the piece", None), PieceError::Down(_)),
                "{s}"
            );
        }
        assert!(matches!(
            dead_or_again(404, "the piece", None),
            PieceError::Gone(_)
        ));
        assert!(matches!(
            dead_or_again(403, "the piece", None),
            PieceError::Forbidden(_)
        ));
        assert!(matches!(
            dead_or_again(503, "the piece", None),
            PieceError::Busy(..)
        ));
        assert!(matches!(
            dead_or_again(501, "the piece", None),
            PieceError::Again(_)
        ));
    }

    #[test]
    fn a_playlist_is_read_as_hlsnative_reads_it() {
        let text = "#EXTM3U\n#EXT-X-VERSION:6\n#EXT-X-MEDIA-SEQUENCE:7\n\
            #EXT-X-MAP:URI=\"init.mp4\"\n\
            #EXTINF:4.0,\nseg7.m4s\n\
            #EXT-X-KEY:METHOD=AES-128,URI=\"https://keys.example/k?id=2\",IV=0x0000000000000000000000000000000A\n\
            #EXTINF:4.0,\nseg8.m4s\n\
            #EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\"\n\
            #EXTINF:4.0,\n/abs/seg9.m4s\n\
            #EXT-X-KEY:METHOD=NONE\n\
            #EXTINF:4.0,\nhttps://other.example/seg10.m4s\n\
            #EXT-X-ENDLIST\n";
        let p = hls(text, &base(), Some("tok=a"), Some("kt=b")).unwrap();
        let urls: Vec<&str> = p.iter().map(|p| p.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://cdn.example/v/720p/init.mp4?tok=a",
                "https://cdn.example/v/720p/seg7.m4s?tok=a",
                "https://cdn.example/v/720p/seg8.m4s?tok=a",
                "https://cdn.example/abs/seg9.m4s?tok=a",
                "https://other.example/seg10.m4s?tok=a",
            ]
        );
        assert_eq!(p[0].key, None);
        assert_eq!(p[1].key, None);
        let k = p[2].key.as_ref().unwrap();
        assert_eq!(k.uri.as_str(), "https://keys.example/k?id=2&kt=b");
        assert_eq!(k.iv[15], 10);
        // No IV given: the piece's sequence number (the third piece is number 9).
        let k = p[3].key.as_ref().unwrap();
        assert_eq!(k.uri.as_str(), "https://cdn.example/v/720p/key.bin?kt=b");
        assert_eq!(k.iv, sequence_iv(9));
        assert_eq!(&k.iv[..8], &[0; 8]);
        assert_eq!(p[4].key, None);
    }

    #[test]
    fn byte_ranges_follow_on() {
        let text = "#EXTM3U\n#EXT-X-MAP:URI=\"all.mp4\",BYTERANGE=\"720@0\"\n\
            #EXT-X-BYTERANGE:1000@720\n#EXTINF:4,\nall.mp4\n\
            #EXT-X-BYTERANGE:500\n#EXTINF:4,\nall.mp4\n#EXTINF:4,\nother.ts\n#EXT-X-ENDLIST";
        let p = hls(text, &base(), None, None).unwrap();
        let ranges: Vec<_> = p.iter().map(|p| p.range).collect();
        assert_eq!(
            ranges,
            [Some((0, 720)), Some((720, 1000)), Some((1720, 500)), None]
        );
    }

    #[test]
    fn parts_and_numbers_past_a_u64_are_unreadable() {
        let max = u64::MAX;
        // A part whose last byte a u64 doesn't count is no part (the piece is asked whole), and
        // the next one doesn't follow on from it.
        let text = format!(
            "#EXTM3U\n#EXT-X-BYTERANGE:{max}@{max}\n#EXTINF:4,\na.ts\n\
             #EXT-X-BYTERANGE:2@{max}\n#EXTINF:4,\nb.ts\n\
             #EXT-X-BYTERANGE:1@{}\n#EXTINF:4,\nc.ts\n#EXT-X-BYTERANGE:3\n#EXTINF:4,\nd.ts\n\
             #EXT-X-ENDLIST",
            max - 1
        );
        let ranges: Vec<_> = hls(&text, &base(), None, None)
            .unwrap()
            .iter()
            .map(|p| p.range)
            .collect();
        assert_eq!(ranges, [None, None, Some((max - 1, 1)), None]);
        // The last number a sequence can have is a piece's; none comes after it.
        let at_end =
            format!("#EXTM3U\n#EXT-X-MEDIA-SEQUENCE:{max}\n#EXTINF:4,\na.ts\n#EXT-X-ENDLIST");
        assert_eq!(hls(&at_end, &base(), None, None).unwrap().len(), 1);
        let past = format!(
            "#EXTM3U\n#EXT-X-MEDIA-SEQUENCE:{max}\n#EXTINF:4,\na.ts\n#EXTINF:4,\nb.ts\n#EXT-X-ENDLIST"
        );
        assert_eq!(hls(&past, &base(), None, None), Err(Unlisted::NoPieces));
        // DASH: a range to the last byte a u64 counts, or past it.
        let frags = |f: serde_json::Value| {
            dash(&serde_json::json!({
                "fragment_base_url": "https://cdn.example/d/", "fragments": [f]
            }))
        };
        assert_eq!(
            frags(serde_json::json!({"path": "a", "range": format!("0-{max}")})),
            None
        );
        assert_eq!(
            frags(serde_json::json!({"path": "a", "byte_range": {"start": max, "end": max}})),
            None
        );
        assert_eq!(
            frags(serde_json::json!({"path": "a", "range": format!("1-{}", max - 1)})).unwrap()[0]
                .range,
            Some((1, max - 1))
        );
    }

    #[test]
    fn what_isnt_listed() {
        assert_eq!(
            hls("#EXTM3U\n#EXTINF:4,\na.ts\n", &base(), None, None),
            Err(Unlisted::Live)
        );
        assert_eq!(
            hls(
                "#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://x\"\n#EXTINF:4,\na.ts\n#EXT-X-ENDLIST",
                &base(),
                None,
                None
            ),
            Err(Unlisted::Protected("SAMPLE-AES".into()))
        );
        assert_eq!(
            hls(
                "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nv.m3u8\n#EXT-X-ENDLIST",
                &base(),
                None,
                None
            ),
            Err(Unlisted::NoPieces)
        );
        assert_eq!(
            hls("#EXTM3U\n#EXT-X-ENDLIST", &base(), None, None),
            Err(Unlisted::NoPieces)
        );
    }

    #[test]
    fn dash_pieces_from_yt_dlp() {
        let f = serde_json::json!({
            "fragment_base_url": "https://cdn.example/dash/v1/",
            "fragments": [
                {"path": "init.mp4"},
                {"url": "https://cdn.example/x/seg1.m4s", "duration": 4},
                {"path": "seg2.m4s", "byte_range": {"start": 10, "end": 20}},
                {"path": "seg3.m4s", "range": "20-29"}
            ]
        });
        let p = dash(&f).unwrap();
        assert_eq!(p[0].url.as_str(), "https://cdn.example/dash/v1/init.mp4");
        assert_eq!(p[1].url.as_str(), "https://cdn.example/x/seg1.m4s");
        assert_eq!(p[2].range, Some((10, 10)));
        assert_eq!(p[3].range, Some((20, 10)));
        assert!(dash(&serde_json::json!({"fragments": []})).is_none());
        assert!(dash(&serde_json::json!({"fragments": [{"path": "a"}]})).is_none());
    }

    #[test]
    fn aes_128_pieces_decrypt_as_yt_dlp_decrypts_them() {
        use aws_lc_rs::cipher::{
            AES_128, EncryptionContext, PaddedBlockEncryptingKey, UnboundCipherKey,
        };
        let key = *b"0123456789abcdef";
        let iv = sequence_iv(42);
        let plain: Vec<u8> = (0..1000u32).map(|i| (i * 7) as u8).collect();
        let k = PaddedBlockEncryptingKey::cbc_pkcs7(UnboundCipherKey::new(&AES_128, &key).unwrap())
            .unwrap();
        let mut sealed = plain.clone();
        k.less_safe_encrypt(&mut sealed, EncryptionContext::Iv128(iv.into()))
            .unwrap();
        assert_ne!(sealed[..16], plain[..16]);
        assert_eq!(decrypt(&sealed, &key, &iv).unwrap(), plain);
        // The wrong IV spoils the first block only (CBC); not whole blocks: none.
        let wrong = decrypt(&sealed, &key, &sequence_iv(41)).unwrap();
        assert_ne!(wrong[..16], plain[..16]);
        assert_eq!(wrong[16..], plain[16..]);
        assert_eq!(decrypt(&sealed[..15], &key, &iv), None);
        assert_eq!(iv_of("0x1"), Some(sequence_iv(1)));
        assert_eq!(iv_of("12"), None);
    }

    /// A key's IV comes from the remote playlist: anything but `0x` and up to 32 ASCII hex digits
    /// is refused (a multi-byte character among them panicked the reader), and the stream fails
    /// with it rather than decrypting with another IV.
    #[test]
    fn a_malformed_iv_fails_the_stream_without_a_panic() {
        // Not ASCII: a multi-byte character, alone, after a digit, at the end of 31.
        assert_eq!(iv_of("0x\u{20ac}"), None);
        assert_eq!(iv_of("0x1\u{e9}"), None);
        assert_eq!(iv_of(&format!("0x{}\u{e9}", "0".repeat(30))), None);
        // Too long, empty, not hex.
        assert_eq!(iv_of(&format!("0x{}", "1".repeat(33))), None);
        assert_eq!(iv_of("0x"), None);
        assert_eq!(iv_of("0xg1"), None);
        assert_eq!(iv_of("0x+1"), None);
        // An odd number of digits is padded on the left; 32 digits, either prefix, are whole.
        assert_eq!(iv_of("0x123"), Some(sequence_iv(0x123)));
        let mut full = [0u8; 16];
        full[7] = 1;
        full[15] = 0xab;
        assert_eq!(iv_of("0X000000000000000100000000000000aB"), Some(full));

        let playlist = |iv: &str| {
            format!(
                "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"k\",IV={iv}\n\
                 #EXTINF:4.0,\ns.ts\n#EXT-X-ENDLIST\n"
            )
        };
        let bad = |iv: &str| hls(&playlist(iv), &base(), None, None);
        assert_eq!(bad("0x\u{20ac}"), Err(Unlisted::BadIv));
        assert_eq!(bad(&format!("0x{}", "f".repeat(40))), Err(Unlisted::BadIv));
        assert_eq!(bad("0x12z"), Err(Unlisted::BadIv));
        let p = hls(&playlist("0x0A"), &base(), None, None).unwrap();
        assert_eq!(p[0].key.as_ref().unwrap().iv, sequence_iv(10));
    }

    /// A gallery's files (#769), each its own: a server that takes one connection at a time
    /// (503 to the others) has the extra connections close and give their files back, and every
    /// file comes whole, at its own path.
    #[test]
    fn a_busy_server_gets_fewer_connections() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let n = 6u64;
        let pieces: Vec<Piece> = (0..n)
            .map(|i| Piece {
                url: Url::parse(&lab.url(&format!(
                    "/gen/128K/g{i}.jpg?seed={}&max_conns=1&rate=1M",
                    40 + i
                )))
                .unwrap(),
                range: None,
                key: None,
            })
            .collect();
        let paths: Vec<PathBuf> = (0..n)
            .map(|i| dir.path().join(format!("{i}.jpg")))
            .collect();
        let shared = Arc::new(Shared::default());
        let opts = mdm_engine::Options {
            max_connections: 4,
            retry_delay: Duration::from_millis(50),
            ..Default::default()
        };
        let ended = rt.block_on(download(
            pieces,
            Target::Files(paths.clone()),
            HeaderMap::new(),
            opts,
            Arc::new(Limiter::new(None)),
            CancellationToken::new(),
            shared.clone(),
            Arc::new(|| Err("listed once".into())),
            None,
        ));
        assert!(matches!(ended, Ended::Done(_)), "{ended:?}");
        for (i, p) in paths.iter().enumerate() {
            let mut want = vec![0; 128 * 1024];
            mdm_labserver::content::fill(40 + i as u64, 0, &mut want);
            assert!(std::fs::read(p).unwrap() == want, "file {i}");
        }
        let notes = shared.take_notes();
        assert!(
            notes.iter().any(|n| n.contains("closed, the others go on")),
            "{notes:?}"
        );
    }

    /// A stream of `n` pieces with `faults`, downloaded over `connections`: how it ended, its
    /// notes, whether the file is whole, the requests the server turned away (503), and how
    /// long it took.
    fn busy_stream(
        n: u64,
        faults: &str,
        connections: u32,
        retry_delay: Duration,
    ) -> (Ended, Vec<String>, bool, usize, Duration) {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let (list, whole) = lab_playlist(&lab, n, faults);
        let dir = tempfile::tempdir().unwrap();
        let shared = Arc::new(Shared::default());
        let opts = mdm_engine::Options {
            max_connections: connections,
            retry_delay,
            ..Default::default()
        };
        let began = Instant::now();
        let ended = rt.block_on(download(
            list,
            Target::Join(dir.path().join("v.ts"), "test".into()),
            HeaderMap::new(),
            opts,
            Arc::new(Limiter::new(None)),
            CancellationToken::new(),
            shared.clone(),
            Arc::new(|| Err("listed once".into())),
            None,
        ));
        let took = began.elapsed();
        rt.block_on(lab.settled());
        let refused = lab.log().iter().filter(|e| e.status == 503).count();
        let same = std::fs::read(dir.path().join("v.ts")).is_ok_and(|got| got == whole);
        (ended, shared.take_notes(), same, refused, took)
    }

    /// A stream's busy moment counts as one pause, not one step per connection: more refusals
    /// at once than the pause limit (24) don't end the download.
    #[test]
    fn a_busy_moment_counts_once_for_every_connection() {
        let (ended, notes, whole, refused, _) =
            busy_stream(40, "fail_first=30", 30, Duration::from_millis(200));
        assert!(matches!(ended, Ended::Done(_)), "{ended:?} {notes:?}");
        assert!(whole);
        assert_eq!(refused, 30, "{notes:?}");
    }

    /// A server that takes two connections at a time is asked by fewer after each pause, down to
    /// the two it takes: eight that all came back after every pause were turned away again and
    /// again.
    #[test]
    fn a_busy_server_is_asked_by_half_after_each_pause() {
        let (ended, notes, whole, refused, took) = busy_stream(
            60,
            "max_conns=2&latency_ms=60&retry_after=1",
            8,
            Duration::from_millis(50),
        );
        println!("{refused} refused, {took:?}");
        assert!(matches!(ended, Ended::Done(_)), "{ended:?} {notes:?}");
        assert!(whole);
        // Six at once, then the two that waited, once more or twice.
        assert!(refused <= 12, "{refused} refused: {notes:?}");
        let closed = notes.iter().filter(|n| n.contains("busy: closed")).count();
        assert!(closed <= 6, "two go on: {notes:?}");
    }

    /// What a busy server costs a stream, for a pull request's table: `cargo test -p mdm-tools
    /// busy_servers_measured -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn busy_servers_measured() {
        for (what, faults) in [
            (
                "two at a time",
                "max_conns=2&latency_ms=100&retry_after=1&rate=1M",
            ),
            (
                "one at a time",
                "max_conns=1&latency_ms=100&retry_after=1&rate=1M",
            ),
            (
                "busy for a moment",
                "fail_first=8&latency_ms=100&retry_after=2&rate=1M",
            ),
            (
                "two at a time, no Retry-After",
                "max_conns=2&latency_ms=100&rate=1M",
            ),
        ] {
            let (ended, _, whole, refused, took) =
                busy_stream(80, faults, 8, Duration::from_secs(1));
            println!(
                "MEASURED {what}: {:.1} s, {refused} refused, {}",
                took.as_secs_f64(),
                if matches!(ended, Ended::Done(_)) && whole {
                    "whole".to_owned()
                } else {
                    format!("{ended:?}")
                }
            );
        }
    }

    /// An HLS playlist's pieces from the lab server, each 96 KiB with the seed 100 + its index
    /// and `faults` of its own, and what they join into.
    fn lab_playlist(lab: &mdm_labserver::LabServer, n: u64, faults: &str) -> (Vec<Piece>, Vec<u8>) {
        let mut text = "#EXTM3U\n#EXT-X-TARGETDURATION:4\n".to_owned();
        let mut whole = Vec::new();
        for i in 0..n {
            text.push_str(&format!(
                "#EXTINF:4.0,\n/gen/96K/s{i}.ts?seed={}&{faults}\n",
                100 + i
            ));
            let mut piece = vec![0; 96 * 1024];
            mdm_labserver::content::fill(100 + i, 0, &mut piece);
            whole.extend_from_slice(&piece);
        }
        text.push_str("#EXT-X-ENDLIST\n");
        let base = Url::parse(&lab.url("/hls/v/index.m3u8")).unwrap();
        (hls(&text, &base, None, None).unwrap(), whole)
    }

    /// #3146: a piece answered with only a picture (200, a 1x1 PNG: the picture some servers
    /// dress their pieces with) is asked again, and the real piece joins whole.
    #[test]
    fn a_piece_answered_with_only_a_picture_is_asked_again() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let (list, whole) = lab_playlist(&lab, 3, "picture_first=1");
        let dir = tempfile::tempdir().unwrap();
        let (ended, notes, _) = pieces_of(list, dir.path(), 2, None);
        assert!(matches!(ended, Ended::Done(_)), "{ended:?} {notes:?}");
        assert!(std::fs::read(dir.path().join("v.ts")).unwrap() == whole);
        assert!(
            notes.iter().any(|n| n.contains("holds no media")),
            "{notes:?}"
        );
        rt.block_on(lab.settled());
        let pictures = lab
            .log()
            .iter()
            .filter(|e| e.outcome == "fault:picture_first")
            .count();
        assert_eq!(pictures, 3, "{:?}", lab.log());
    }

    /// #3146: a piece answered with only a picture on every try is skipped once its retries are
    /// over, as a piece gone for good is (#3285): the stream is joined without it, and the log
    /// says which piece it left out, where the download used to fail. The same limits as for a
    /// piece gone: the first piece isn't skipped, it fails the stream, saying why.
    #[test]
    fn a_piece_that_stays_only_a_picture_is_skipped() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let (mut list, whole) = lab_playlist(&lab, 6, "rate=4M");
        list[2].url = Url::parse(&lab.url("/gen/96K/s2.ts?seed=102&picture=1")).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (ended, notes, relisted) = pieces_of(list, dir.path(), 2, None);
        assert!(matches!(ended, Ended::Done(_)), "{ended:?} {notes:?}");
        let got = std::fs::read(dir.path().join("v.ts")).unwrap();
        assert!(
            got == without(&whole, &[2]),
            "{} bytes {notes:?}",
            got.len()
        );
        assert_eq!(relisted, 0, "{notes:?}");
        assert!(
            notes.iter().any(|n| n.starts_with("Piece 3 of 6")
                && n.contains("holds no media")
                && n.contains("skipped")),
            "{notes:?}"
        );
        assert!(
            notes
                .iter()
                .any(|n| n.starts_with("Joined without 1 of 6 pieces") && n.ends_with(": 3")),
            "{notes:?}"
        );
        // The first piece only a picture: nothing to start the file with, as for one gone.
        let (list, _) = lab_playlist(&lab, 2, "picture=1");
        let first = tempfile::tempdir().unwrap();
        let (ended, notes, _) = pieces_of(list, first.path(), 1, None);
        match &ended {
            Ended::Failed(e) => {
                assert!(e.contains("holds no media"), "{e}");
                assert!(e.contains("piece 1"), "{e}");
            }
            other => panic!("expected a failure, got {other:?} ({notes:?})"),
        }
        assert!(!first.path().join("v.ts").exists());
    }

    /// The pieces of `list` joined into a file in `dir` with up to `connections` at once; how it
    /// ended, its notes, and how often the list was asked for again (each time `relisted`).
    fn pieces_of(
        list: Vec<Piece>,
        dir: &Path,
        connections: u32,
        relisted: Option<Vec<Piece>>,
    ) -> (Ended, Vec<String>, usize) {
        pieces_with(list, dir, connections, relisted, HeaderMap::new())
    }

    /// [`pieces_of`], each piece asked with `headers` (the stream's, as yt-dlp gave them).
    fn pieces_with(
        list: Vec<Piece>,
        dir: &Path,
        connections: u32,
        relisted: Option<Vec<Piece>>,
        headers: HeaderMap,
    ) -> (Ended, Vec<String>, usize) {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let asked = Arc::new(AtomicUsize::new(0));
        let relist: Relist = {
            let asked = asked.clone();
            Arc::new(move || {
                asked.fetch_add(1, Ordering::SeqCst);
                relisted.clone().ok_or_else(|| "listed once".to_owned())
            })
        };
        let shared = Arc::new(Shared::default());
        let opts = mdm_engine::Options {
            max_connections: connections,
            retry_delay: Duration::from_millis(50),
            ..Default::default()
        };
        let ended = rt.block_on(download(
            list,
            Target::Join(dir.join("v.ts"), "test".into()),
            headers,
            opts,
            Arc::new(Limiter::new(None)),
            CancellationToken::new(),
            shared.clone(),
            relist,
            None,
        ));
        (ended, shared.take_notes(), asked.load(Ordering::SeqCst))
    }

    /// #3285: a site rule's headers reach the pieces on the host it names, each replacing the
    /// stream's of its name. Here the pieces' host refuses the page's Referer (hotlink
    /// protection, the lab's `require_referer`), which yt-dlp gave the stream as the add-on's
    /// page; a rule for that host sets the Referer it takes. (The pieces went out with the
    /// stream's headers only, whatever the rules said, and the first one answered 403.)
    #[test]
    fn a_site_rules_headers_reach_the_pieces_of_its_host() {
        use mdm_ipc::siterules::SiteRule;
        let _rules = crate::proc::GLOBAL_PROXY
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let (list, whole) = lab_playlist(
            &lab,
            4,
            "rate=4M&require_referer=https%3A%2F%2Fallowed.test%2F",
        );
        let port = list[0].url.port().expect("the lab's port");
        // This lab's host only: the other tests' labs listen on other ports.
        crate::proc::set_site_rules(&[SiteRule {
            site: format!("127.0.0.1:{port}"),
            headers: vec![("Referer".into(), "https://allowed.test/".into())],
            ..SiteRule::default()
        }]);
        let mut page = HeaderMap::new();
        page.insert(
            reqwest::header::REFERER,
            HeaderValue::from_static("https://page.test/watch"),
        );
        let dir = tempfile::tempdir().unwrap();
        let (ended, notes, _) = pieces_with(list, dir.path(), 2, None, page);
        crate::proc::set_site_rules(&[]);
        assert!(matches!(ended, Ended::Done(_)), "{ended:?} {notes:?}");
        let got = std::fs::read(dir.path().join("v.ts")).unwrap();
        assert!(got == whole, "{} bytes {notes:?}", got.len());
    }

    /// #3285: a rule's User-Agent (its own, above a `User-Agent:` line among its headers) is
    /// the one its host's pieces are asked with, in place of the stream's; a header MDM sets
    /// itself (the piece's Range) is never a rule's; and a rule for another host changes
    /// nothing: the stream's Referer, which this host wants, still reaches it.
    #[test]
    fn a_site_rules_user_agent_reaches_its_host_and_no_other() {
        use mdm_ipc::siterules::SiteRule;
        let _rules = crate::proc::GLOBAL_PROXY
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let (list, whole) = lab_playlist(
            &lab,
            3,
            "rate=4M&require_referer=https%3A%2F%2Fpage.test%2F",
        );
        let port = list[0].url.port().expect("the lab's port");
        crate::proc::set_site_rules(&[
            SiteRule {
                site: "elsewhere.test".into(),
                headers: vec![("Referer".into(), "https://elsewhere.test/".into())],
                ..SiteRule::default()
            },
            SiteRule {
                site: format!("127.0.0.1:{port}"),
                user_agent: "Rule/1".into(),
                headers: vec![
                    ("User-Agent".into(), "Line/1".into()),
                    ("Range".into(), "bytes=0-0".into()),
                ],
                ..SiteRule::default()
            },
        ]);
        let mut stream = HeaderMap::new();
        stream.insert(
            reqwest::header::REFERER,
            HeaderValue::from_static("https://page.test/watch"),
        );
        stream.insert(
            reqwest::header::USER_AGENT,
            HeaderValue::from_static("Stream/1"),
        );
        let dir = tempfile::tempdir().unwrap();
        let (ended, notes, _) = pieces_with(list, dir.path(), 1, None, stream);
        crate::proc::set_site_rules(&[]);
        assert!(matches!(ended, Ended::Done(_)), "{ended:?} {notes:?}");
        let got = std::fs::read(dir.path().join("v.ts")).unwrap();
        assert!(got == whole, "{} bytes {notes:?}", got.len());
        let asked: Vec<_> = lab
            .log()
            .into_iter()
            .filter(|e| e.path.starts_with("/gen/"))
            .collect();
        assert_eq!(asked.len(), 3, "{asked:?}");
        for e in &asked {
            assert_eq!(e.user_agent.as_deref(), Some("Rule/1"), "{e:?}");
            assert_eq!(e.range, None, "{e:?}");
        }
    }

    /// A site rule's headers and User-Agent are for the host it names: a piece whose address
    /// redirects to another host is asked there with the stream's own, and with that host's
    /// rule's when it has one. So on MDM's own connection, and on the browser-like one where the
    /// build has it.
    #[test]
    fn a_site_rules_headers_stay_on_its_host_through_a_redirect() {
        use mdm_ipc::siterules::SiteRule;
        let _rules = crate::proc::GLOBAL_PROXY
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let ways: &[&str] = if browserlike::AVAILABLE {
            &["rate=4M", "rate=4M&browser_only=1"]
        } else {
            &["rate=4M"]
        };
        for faults in ways {
            let start = || {
                rt.block_on(mdm_labserver::LabServer::start(Default::default()))
                    .unwrap()
            };
            // The pieces are on `to`; the list names them on `from`, which redirects there.
            let (from, to) = (start(), start());
            let (mut list, whole) = lab_playlist(&to, 3, faults);
            let to_port = list[0].url.port().expect("the lab's port");
            for p in &mut list {
                p.url =
                    Url::parse_with_params(&from.url("/jump"), [("to", p.url.as_str())]).unwrap();
            }
            let from_port = list[0].url.port().expect("the lab's port");
            crate::proc::set_site_rules(&[
                SiteRule {
                    site: format!("127.0.0.1:{from_port}"),
                    user_agent: "Rule/1".into(),
                    headers: vec![
                        ("Referer".into(), "https://rule.test/".into()),
                        ("X-From".into(), "1".into()),
                    ],
                    ..SiteRule::default()
                },
                SiteRule {
                    site: format!("127.0.0.1:{to_port}"),
                    headers: vec![("X-To".into(), "1".into())],
                    ..SiteRule::default()
                },
            ]);
            let mut stream = HeaderMap::new();
            stream.insert(
                reqwest::header::REFERER,
                HeaderValue::from_static("https://page.test/watch"),
            );
            stream.insert(
                reqwest::header::USER_AGENT,
                HeaderValue::from_static("Stream/1"),
            );
            let dir = tempfile::tempdir().unwrap();
            let (ended, notes, _) = pieces_with(list, dir.path(), 1, None, stream);
            crate::proc::set_site_rules(&[]);
            assert!(
                matches!(ended, Ended::Done(_)),
                "{faults}: {ended:?} {notes:?}"
            );
            let got = std::fs::read(dir.path().join("v.ts")).unwrap();
            assert!(got == whole, "{faults}: {} bytes {notes:?}", got.len());
            rt.block_on(from.settled());
            rt.block_on(to.settled());
            // Each request's User-Agent, Referer and X- headers, at each host.
            let sent = |lab: &mdm_labserver::LabServer, path: &str| -> Vec<_> {
                lab.log()
                    .into_iter()
                    .filter(|e| e.path.starts_with(path))
                    .map(|e| {
                        let x: Vec<_> = e.x_headers.into_iter().map(|(n, _)| n).collect();
                        (
                            e.user_agent.unwrap_or_default(),
                            e.referer.unwrap_or_default(),
                            x.join(","),
                        )
                    })
                    .collect()
            };
            let as_sent = |agent: &str, referer: &str, x: &str| {
                (agent.to_owned(), referer.to_owned(), x.to_owned())
            };
            let first = sent(&from, "/jump");
            assert!(first.len() >= 3, "{faults}: {first:?}");
            for e in first {
                assert_eq!(
                    e,
                    as_sent("Rule/1", "https://rule.test/", "x-from"),
                    "{faults}"
                );
            }
            let then = sent(&to, "/gen/");
            assert!(then.len() >= 3, "{faults}: {then:?}");
            for e in then {
                assert_eq!(
                    e,
                    as_sent("Stream/1", "https://page.test/watch", "x-to"),
                    "{faults}"
                );
            }
        }
    }

    /// #1289: a stream whose pieces sit behind a bot check that lets only browsers through (the
    /// lab's `browser_only`, Cloudflare's 403 with `cf-mitigated: challenge`): the first pieces
    /// refused are asked again the way a browser connects, and every piece after them goes that
    /// way from the start, several at once; the list isn't asked for again.
    ///
    /// Run where the engine has the connection (`cargo test` of the workspace, whose app asks
    /// for it, or with `-p mdm-engine` beside `-p mdm-tools`); skipped without it.
    #[test]
    fn pieces_behind_a_bot_check_come_the_way_a_browser_connects() {
        if !browserlike::AVAILABLE {
            eprintln!("skipped: this build of the engine has no browser-like connection");
            return;
        }
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let (list, whole) = lab_playlist(&lab, 8, "browser_only=1&rate=1M");
        let dir = tempfile::tempdir().unwrap();
        let (ended, notes, relisted) = pieces_of(list, dir.path(), 3, None);
        assert!(matches!(ended, Ended::Done(_)), "{ended:?} {notes:?}");
        assert!(std::fs::read(dir.path().join("v.ts")).unwrap() == whole);
        assert_eq!(relisted, 0, "{notes:?}");
        assert!(
            notes
                .iter()
                .any(|n| n.contains("the pieces go on the way a browser connects")),
            "{notes:?}"
        );
        rt.block_on(lab.settled());
        let log = lab.log();
        let refused = log
            .iter()
            .filter(|e| e.outcome == "fault:browser_only")
            .count();
        // Only the pieces asked before the first one got through, at most one per connection.
        assert!((1..=3).contains(&refused), "{log:?}");
        let through: Vec<_> = log.iter().filter(|e| e.status == 200).collect();
        assert_eq!(through.len(), 8, "{log:?}");
        assert!(
            through.iter().all(|e| e.sec_fetch_mode.is_some()),
            "{log:?}"
        );
        // Several at once, each on a connection of its own.
        let at_once = through
            .iter()
            .map(|a| {
                through
                    .iter()
                    .filter(|b| b.t_start_ms <= a.t_start_ms && a.t_start_ms < b.t_end_ms)
                    .count()
            })
            .max()
            .unwrap();
        assert!(at_once >= 2, "{log:?}");
    }

    /// Byte-range pieces (`#EXT-X-BYTERANGE`, one file in parts) from a server that ignores
    /// `Range` and answers each with the whole file (200): each piece is only its own part, so
    /// the file joins into the stream once, not the whole file once per piece.
    #[test]
    fn byte_ranges_a_server_ignores_are_cut_from_the_whole_file() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let len = 300 * 1024u64;
        let mut whole = vec![0; len as usize];
        mdm_labserver::content::fill(7, 0, &mut whole);
        let mut text = "#EXTM3U\n#EXT-X-TARGETDURATION:4\n".to_owned();
        for (at, n) in [
            (0, 100 * 1024),
            (100 * 1024, 120 * 1024),
            (220 * 1024, 80 * 1024),
        ] {
            text.push_str(&format!(
                "#EXT-X-BYTERANGE:{n}@{at}\n#EXTINF:4.0,\n/gen/300K/all.ts?seed=7&no_range=1\n"
            ));
        }
        text.push_str("#EXT-X-ENDLIST\n");
        let base = Url::parse(&lab.url("/hls/v/index.m3u8")).unwrap();
        let list = hls(&text, &base, None, None).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (ended, notes, _) = pieces_of(list, dir.path(), 2, None);
        assert!(
            matches!(ended, Ended::Done(n) if n == len),
            "{ended:?} {notes:?}"
        );
        assert!(std::fs::read(dir.path().join("v.ts")).unwrap() == whole);
    }

    /// A piece sent without a length (the connection's close ends it, HTTP/1.0's way) that the
    /// server cuts short the first time: MPEG-TS that isn't whole packets is asked again, not
    /// joined with a hole in it (a picture that breaks up, a frame lost).
    #[test]
    fn a_piece_without_a_length_cut_short_is_asked_again() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let rt = tokio::runtime::Runtime::new().unwrap();
        // 300 MPEG-TS packets; the first answer ends half-way through packet 150.
        let mut piece = vec![0u8; 188 * 300];
        for (k, p) in piece.chunks_mut(188).enumerate() {
            p.fill(k as u8);
            p[0] = 0x47;
        }
        let served = Arc::new(AtomicUsize::new(0));
        let listener = rt
            .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
            .unwrap();
        let addr = listener.local_addr().unwrap();
        {
            let (piece, served) = (piece.clone(), served.clone());
            rt.spawn(async move {
                loop {
                    let Ok((mut s, _)) = listener.accept().await else {
                        return;
                    };
                    let mut req = [0u8; 4096];
                    let _ = s.read(&mut req).await;
                    let first = served.fetch_add(1, Ordering::SeqCst) == 0;
                    let body = if first {
                        &piece[..188 * 150 + 94]
                    } else {
                        &piece[..]
                    };
                    let head =
                        "HTTP/1.1 200 OK\r\nContent-Type: video/mp2t\r\nConnection: close\r\n\r\n";
                    let _ = s.write_all(head.as_bytes()).await;
                    let _ = s.write_all(body).await;
                    let _ = s.shutdown().await;
                }
            });
        }
        let list = vec![Piece {
            url: Url::parse(&format!("http://{addr}/s0.ts")).unwrap(),
            range: None,
            key: None,
        }];
        let dir = tempfile::tempdir().unwrap();
        let (ended, notes, _) = pieces_of(list, dir.path(), 1, None);
        assert!(matches!(ended, Ended::Done(_)), "{ended:?} {notes:?}");
        assert!(std::fs::read(dir.path().join("v.ts")).unwrap() == piece);
        assert_eq!(served.load(Ordering::SeqCst), 2, "{notes:?}");
        assert!(
            notes
                .iter()
                .any(|n| n.contains("came short (28294 bytes, no length said)")),
            "{notes:?}"
        );
        // What can be told of a body without a length.
        assert!(!short_without_length(&piece, false));
        assert!(short_without_length(&piece[..1000], false));
        assert!(!short_without_length(b"not MPEG-TS, any length", false));
        assert!(short_without_length(&[0; 17], true));
        assert!(!short_without_length(&[0; 32], true));
    }

    /// #3146: what a piece holds, told from its first bytes: nothing (empty, or only a
    /// picture), the piece itself, or the media after the picture it came dressed in.
    #[test]
    fn what_a_piece_holds() {
        // The 1x1 PNG the lab's `picture` fault sends (a valid PNG, IEND and all).
        const PICTURE: &[u8] = &[
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1,
            8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 96, 96, 96,
            0, 0, 0, 4, 0, 1, 246, 23, 56, 85, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
        ];
        let ts = vec![0x47u8; 376];
        let dressed = |media: &[u8]| {
            let mut v = PICTURE.to_vec();
            v.extend_from_slice(media);
            v
        };
        // Nothing in it: empty, only a picture, a picture that never ends, media that
        // follows a picture but isn't one (not whole TS packets, no container told).
        assert_eq!(piece_media(b""), None);
        assert_eq!(piece_media(PICTURE), None);
        assert_eq!(piece_media(&PICTURE[..20]), None);
        assert_eq!(piece_media(&dressed(b"not media at all")), None);
        assert_eq!(piece_media(&dressed(&ts[..100])), None);
        // The piece itself, untouched.
        assert_eq!(piece_media(&ts), Some(&ts[..]));
        assert_eq!(
            piece_media(b"plain bytes, no picture"),
            Some(b"plain bytes, no picture" as &[u8])
        );
        // The picture taken off: TS packets, a picture in front of a picture, an MP4.
        assert_eq!(piece_media(&dressed(&ts)), Some(&ts[..]));
        let mut twice = PICTURE.to_vec();
        twice.extend_from_slice(&dressed(&ts));
        assert_eq!(piece_media(&twice), Some(&ts[..]));
        let mut mp4 = vec![0, 0, 0, 24];
        mp4.extend_from_slice(b"ftypisom");
        assert_eq!(piece_media(&dressed(&mp4)), Some(&mp4[..]));
    }

    /// The pieces an earlier run left are kept only for the pieces they are: started again with
    /// another list (yt-dlp chose another quality, the playlist changed), a piece of the old one
    /// at the same place is downloaded again rather than joined into the new stream; with the
    /// same list under new signatures (only the query changed), every piece on disk is kept.
    #[test]
    fn pieces_on_disk_are_kept_only_for_the_same_list() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let list = |name: &str, seed: u64, faults: &[&str]| -> (Vec<Piece>, Vec<u8>) {
            let mut text = "#EXTM3U\n#EXT-X-TARGETDURATION:4\n".to_owned();
            let mut whole = Vec::new();
            for (i, f) in faults.iter().enumerate() {
                text.push_str(&format!(
                    "#EXTINF:4.0,\n/gen/96K/{name}{i}.ts?seed={}&{f}\n",
                    seed + i as u64
                ));
                let mut piece = vec![0; 96 * 1024];
                mdm_labserver::content::fill(seed + i as u64, 0, &mut piece);
                whole.extend_from_slice(&piece);
            }
            text.push_str("#EXT-X-ENDLIST\n");
            let base = Url::parse(&lab.url("/hls/v/index.m3u8")).unwrap();
            (hls(&text, &base, None, None).unwrap(), whole)
        };
        let dir = tempfile::tempdir().unwrap();
        // The first run: three pieces whole, the fourth refused (its address expired: it stops
        // there; a piece gone for good, 404, would be skipped, #3285).
        let (first, _) = list("lo", 100, &["rate=4M", "rate=4M", "rate=4M", "refuse=403"]);
        let (ended, notes, _) = pieces_of(first, dir.path(), 1, None);
        assert!(matches!(ended, Ended::Failed(_)), "{ended:?} {notes:?}");
        // Another quality's pieces: none of the old ones is joined into it.
        let (other, whole) = list("hi", 200, &["rate=5M"; 4]);
        let (ended, notes, _) = pieces_of(other, dir.path(), 2, None);
        assert!(matches!(ended, Ended::Done(_)), "{ended:?} {notes:?}");
        assert!(
            std::fs::read(dir.path().join("v.ts")).unwrap() == whole,
            "{notes:?}"
        );
        std::fs::remove_file(dir.path().join("v.ts")).unwrap();
        // The same list again, signed anew: what is on disk stays, only the rest comes.
        let (first, _) = list("lo", 100, &["rate=4M", "rate=4M", "rate=4M", "refuse=403"]);
        let _ = pieces_of(first, dir.path(), 1, None);
        rt.block_on(lab.settled());
        let before = lab.log().len();
        let (again, whole) = list("lo", 100, &["rate=6M"; 4]);
        let (ended, notes, _) = pieces_of(again, dir.path(), 2, None);
        assert!(matches!(ended, Ended::Done(_)), "{ended:?} {notes:?}");
        assert!(std::fs::read(dir.path().join("v.ts")).unwrap() == whole);
        assert!(
            notes.iter().any(|n| n == "Resuming: 3 of 4 pieces on disk"),
            "{notes:?}"
        );
        rt.block_on(lab.settled());
        assert_eq!(lab.log().len() - before, 1, "{:?}", lab.log());
    }

    /// Piece `i` of a stream for [`Joiner`]'s tests: MPEG-TS-like (a sync byte every 188 bytes),
    /// `len` bytes, its own.
    fn ts_piece(i: u8, len: usize) -> Vec<u8> {
        (0..len)
            .map(|k| {
                if k % 188 == 0 {
                    0x47
                } else {
                    i.wrapping_add(k as u8)
                }
            })
            .collect()
    }

    /// #2541: the pieces are joined in order into the stream's part file as they come: only
    /// the whole ones from the start (a later piece waits for the ones before it), each piece's
    /// own file gone once its bytes are in, and what a run joined goes on in the next: bytes
    /// past the journal (a crash between them) cut off, and a list that changed after its first
    /// pieces keeps only those.
    #[test]
    fn pieces_are_joined_in_order_as_they_come() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("v.mp4");
        let dir = folder(&path);
        std::fs::create_dir_all(&dir).unwrap();
        let pieces: Vec<Vec<u8>> = (0..4)
            .map(|i| ts_piece(i, 188 * (3 + i as usize)))
            .collect();
        let put = |i: usize| std::fs::write(piece_file(&dir, i), &pieces[i]).unwrap();
        let part = mdm_engine::naming::part_path(&path);
        let joined_so_far = |n: usize| pieces[..n].concat();

        let mut j = Joiner::open(&dir, &path, 4, 4).unwrap();
        put(1);
        put(2);
        assert_eq!(j.catch_up().unwrap(), 0, "piece 1 waits for piece 0");
        assert_eq!(j.growing().bytes, 0);
        assert_eq!(j.growing().container, None);
        put(0);
        assert_eq!(j.catch_up().unwrap(), 3);
        assert_eq!(std::fs::read(&part).unwrap(), joined_so_far(3));
        assert_eq!(
            j.growing(),
            Growing {
                part: part.clone(),
                bytes: joined_so_far(3).len() as u64,
                container: Some(Container::Ts),
            }
        );
        for i in 0..3 {
            assert!(
                !piece_file(&dir, i).exists(),
                "piece {i} is in the part only"
            );
        }
        drop(j);

        // A crash after a piece's bytes, before its journal line: they are cut off.
        {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .open(&part)
                .unwrap();
            f.write_all(&pieces[3][..100]).unwrap();
        }
        let j = Joiner::open(&dir, &path, 4, 4).unwrap();
        assert_eq!(j.joined(), 3);
        assert_eq!(std::fs::read(&part).unwrap(), joined_so_far(3));
        assert_eq!(j.growing().container, Some(Container::Ts));
        drop(j);

        // The list changed after its first piece: only that one is kept.
        let mut j = Joiner::open(&dir, &path, 4, 1).unwrap();
        assert_eq!(j.joined(), 1);
        assert_eq!(std::fs::read(&part).unwrap(), joined_so_far(1));
        for i in 1..4 {
            put(i);
        }
        assert_eq!(j.catch_up().unwrap(), 3);
        assert_eq!(
            j.finish(&path).unwrap(),
            (joined_so_far(4).len() as u64, None)
        );
        assert_eq!(std::fs::read(&path).unwrap(), joined_so_far(4));
        assert!(!part.exists());
    }

    /// #2541: a journal line that can't be written (its drive drops off after the bytes go out)
    /// is taken back with the piece: the journal never says a piece twice, so the next run
    /// doesn't count one piece more than the part holds and skip the next one.
    #[test]
    fn a_journal_line_that_fails_is_taken_back() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("v.ts");
        let dir = folder(&path);
        std::fs::create_dir_all(&dir).unwrap();
        let pieces: Vec<Vec<u8>> = (0..3)
            .map(|i| ts_piece(i, 188 * (2 + i as usize)))
            .collect();
        let put = |i: usize| std::fs::write(piece_file(&dir, i), &pieces[i]).unwrap();
        let part = mdm_engine::naming::part_path(&path);
        let mut j = Joiner::open(&dir, &path, 3, 3).unwrap();
        put(0);
        put(1);
        j.fail_journal = true;
        assert!(j.catch_up().is_err());
        j.fail_journal = false;
        let one = pieces[0].len() as u64;
        // Nothing joined: the part and the journal as before the piece.
        assert_eq!(std::fs::read(&part).unwrap(), b"");
        assert_eq!(std::fs::read_to_string(dir.join(JOINED)).unwrap(), "");
        assert!(piece_file(&dir, 0).exists());
        // Joined again later, each piece once.
        assert_eq!(j.catch_up().unwrap(), 2);
        let two = one + pieces[1].len() as u64;
        assert_eq!(
            std::fs::read_to_string(dir.join(JOINED)).unwrap(),
            format!("{one}\n{two}\n")
        );
        drop(j);
        let mut j = Joiner::open(&dir, &path, 3, 3).unwrap();
        assert_eq!(j.joined(), 2);
        put(2);
        j.catch_up().unwrap();
        assert_eq!(j.finish(&path).unwrap().0, two + pieces[2].len() as u64);
        assert_eq!(std::fs::read(&path).unwrap(), pieces.concat());
    }

    /// #2541: what the journal holds counts only as far as it holds whole lines, each past the
    /// one before: a line written twice, or cut short by a full disk, ends it there.
    #[test]
    fn a_journal_counts_whole_increasing_lines_only() {
        let ends = |t: &str| journal_ends(t).0;
        assert_eq!(ends("100\n250\n"), [100, 250]);
        assert_eq!(ends("100\n100\n250\n"), [100], "a line twice");
        assert_eq!(ends("100\n250\n3"), [100, 250], "a line cut short");
        assert_eq!(ends("100\n90\n"), [100]);
        assert_eq!(ends("100\nx\n250\n"), [100]);
        assert_eq!(ends(""), Vec::<u64>::new());
        assert!(journal_ends("100\n250\n").1.is_empty());
    }

    /// #3285: a piece joined as missing has the end before it and says so; a line that says so
    /// with another end, or a piece that adds nothing without saying so, ends the journal there.
    #[test]
    fn a_journal_says_which_pieces_are_missing() {
        let (ends, missing) = journal_ends("100\n100 missing\n250\n250 missing\n300\n");
        assert_eq!(ends, [100, 100, 250, 250, 300]);
        assert_eq!(missing.into_iter().collect::<Vec<_>>(), [1, 3]);
        assert_eq!(journal_ends("100\n90 missing\n250\n").0, [100]);
        assert_eq!(journal_ends("100\n100 missing\n100\n").0, [100, 100]);
        assert_eq!(journal_ends("100\n100 miss").0, [100]);
    }

    /// #3285: a piece gone for good is joined as no bytes when its turn comes, the journal
    /// saying so: a later run takes the pieces joined, the missing one among them, as they are.
    #[test]
    fn a_piece_gone_for_good_is_joined_as_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("v.ts");
        let dir = folder(&path);
        std::fs::create_dir_all(&dir).unwrap();
        let pieces: Vec<Vec<u8>> = (0..4).map(|i| ts_piece(i, 188 * 2)).collect();
        for i in [0, 2] {
            std::fs::write(piece_file(&dir, i), &pieces[i]).unwrap();
        }
        let mut j = Joiner::open(&dir, &path, 4, 4).unwrap();
        assert_eq!(j.catch_up().unwrap(), 1, "piece 2 isn't there yet");
        j.gone.lock().unwrap().insert(1);
        assert_eq!(j.catch_up().unwrap(), 2);
        drop(j);
        let again = Joiner::open(&dir, &path, 4, 4).unwrap();
        assert_eq!(again.joined(), 3);
        assert_eq!(*again.gone.lock().unwrap(), BTreeSet::from([1]));
        drop(again);
        std::fs::write(piece_file(&dir, 3), &pieces[3]).unwrap();
        let mut last = Joiner::open(&dir, &path, 4, 4).unwrap();
        assert_eq!(last.catch_up().unwrap(), 1);
        last.finish(&path).unwrap();
        assert_eq!(
            std::fs::read(&path).unwrap(),
            [&pieces[0][..], &pieces[2], &pieces[3]].concat()
        );
    }

    /// #2541: a stream's pieces as the version before this one left them, stopped part-way:
    /// whole pieces and their list, no journal, perhaps a part file from a join that failed.
    /// The next run takes them as they are, downloads only the rest and ends the same bytes.
    #[test]
    fn pieces_an_earlier_version_left_are_joined_as_they_are() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let (list, whole) = lab_playlist(&lab, 4, "rate=4M");
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("v.ts");
        let dir = folder(&path);
        std::fs::create_dir_all(&dir).unwrap();
        let listed: Vec<String> = std::iter::once("stream test".to_owned())
            .chain(list.iter().map(identity))
            .collect();
        std::fs::write(dir.join(LIST), listed.join("\n")).unwrap();
        let piece = 96 * 1024;
        for i in 0..3 {
            std::fs::write(piece_file(&dir, i), &whole[i * piece..(i + 1) * piece]).unwrap();
        }
        std::fs::write(mdm_engine::naming::part_path(&path), b"a join that failed").unwrap();
        let before = lab.log().len();
        let (ended, notes, _) = pieces_of(list, tmp.path(), 2, None);
        assert!(matches!(ended, Ended::Done(_)), "{ended:?} {notes:?}");
        assert!(std::fs::read(&path).unwrap() == whole, "{notes:?}");
        assert!(
            notes.iter().any(|n| n == "Resuming: 3 of 4 pieces on disk"),
            "{notes:?}"
        );
        rt.block_on(lab.settled());
        assert_eq!(lab.log().len() - before, 1, "{:?}", lab.log());
        assert!(!dir.exists());
    }

    /// #2541: a piece missing at the end fails the stream rather than joining it with a hole.
    #[test]
    fn a_stream_with_a_piece_missing_is_not_finished() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("v.ts");
        let dir = folder(&path);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(piece_file(&dir, 0), ts_piece(0, 188)).unwrap();
        std::fs::write(piece_file(&dir, 2), ts_piece(2, 188)).unwrap();
        let mut j = Joiner::open(&dir, &path, 3, 3).unwrap();
        assert_eq!(j.catch_up().unwrap(), 1);
        assert!(j.finish(&path).is_err());
        assert!(!path.exists());
    }

    /// #2541: a player Preview opened holds the joined pieces as they are all in, and Windows
    /// won't rename a file held so: they are copied to the stream's file, which yt-dlp can then
    /// remake or remove, and the part is left for the app to remove once the player lets go.
    #[cfg(windows)]
    #[test]
    fn joined_pieces_a_player_holds_are_copied_to_the_stream() {
        use std::os::windows::fs::OpenOptionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("v.mp4");
        let dir = folder(&path);
        std::fs::create_dir_all(&dir).unwrap();
        let piece = ts_piece(7, 188 * 4);
        std::fs::write(piece_file(&dir, 0), &piece).unwrap();
        let mut j = Joiner::open(&dir, &path, 1, 1).unwrap();
        j.catch_up().unwrap();
        let part = mdm_engine::naming::part_path(&path);
        // A player's open: reading, sharing reading and writing but not deleting (the C
        // runtime's, as VLC opens files).
        let player = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1 | 2)
            .open(&part)
            .unwrap();
        let (size, kept) = j.finish(&path).unwrap();
        assert_eq!(size, piece.len() as u64);
        assert_eq!(kept.as_deref(), Some(part.as_path()));
        assert_eq!(std::fs::read(&path).unwrap(), piece);
        // The stream's file is its own: yt-dlp may replace it while the player plays on.
        std::fs::write(&path, b"remade").unwrap();
        assert_eq!(std::fs::read(&part).unwrap(), piece);
        drop(player);
    }

    /// #2541: what the joined pieces hold, from their first bytes.
    #[test]
    fn the_joined_pieces_kind_is_told_from_their_first_bytes() {
        let mut ts = vec![0u8; 376];
        ts[0] = 0x47;
        ts[188] = 0x47;
        assert_eq!(Container::sniff(&ts), Some(Container::Ts));
        ts[188] = 0;
        assert_eq!(Container::sniff(&ts), None, "one sync byte is no MPEG-TS");
        assert_eq!(
            Container::sniff(b"\0\0\0\x18ftypiso6\0\0\0\0"),
            Some(Container::Mp4)
        );
        assert_eq!(
            Container::sniff(b"\0\0\0\x18stypmsdh\0\0\0\0"),
            Some(Container::Mp4)
        );
        assert_eq!(
            Container::sniff(&[0x1a, 0x45, 0xdf, 0xa3, 0x9f]),
            Some(Container::Webm)
        );
        assert_eq!(
            Container::sniff(&[0xff, 0xf1, 0x50, 0x80]),
            Some(Container::Aac)
        );
        // HLS packed audio: an ID3 tag of 3 bytes, then ADTS.
        let id3 = [
            b'I', b'D', b'3', 4, 0, 0, 0, 0, 0, 3, 1, 2, 3, 0xff, 0xf9, 0x50,
        ];
        assert_eq!(Container::sniff(&id3), Some(Container::Aac));
        assert_eq!(Container::sniff(&id3[..12]), None);
        assert_eq!(Container::sniff(b"WEBVTT\n\n"), None);
        assert_eq!(Container::ext(Container::Ts), "ts");
    }

    /// #2541: while a stream's pieces come from the lab server, out of order over three
    /// connections, its part file only ever holds its start (what Preview plays), the disk never
    /// holds it twice (pieces waiting to be joined and the part, at most), and the file it ends
    /// as is the whole stream, the part and the pieces' folder gone.
    #[test]
    fn a_stream_grows_from_its_start_while_it_downloads() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let (list, whole) = lab_playlist(&lab, 12, "rate=1M");
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("v.ts");
        let shared = Arc::new(Shared::default());
        let opts = mdm_engine::Options {
            max_connections: 3,
            retry_delay: Duration::from_millis(50),
            ..Default::default()
        };
        let relist: Relist = Arc::new(|| Err("listed once".to_owned()));
        let task = rt.spawn(download(
            list,
            Target::Join(path.clone(), "test".into()),
            HeaderMap::new(),
            opts,
            Arc::new(Limiter::new(None)),
            CancellationToken::new(),
            shared.clone(),
            relist,
            None,
        ));
        let on_disk = |dir: &Path| -> u64 {
            std::fs::read_dir(dir)
                .map(|d| {
                    d.flatten()
                        .filter_map(|e| e.metadata().ok())
                        .map(|m| m.len())
                        .sum()
                })
                .unwrap_or(0)
        };
        let (mut seen, mut most) = (Vec::new(), 0u64);
        while !task.is_finished() {
            if let Some(g) = shared.growing()
                && g.bytes > 0
                && let Ok(part) = std::fs::read(&g.part)
                && part.len() as u64 >= g.bytes
            {
                assert!(
                    part[..g.bytes as usize] == whole[..g.bytes as usize],
                    "the part holds the stream's start"
                );
                if seen.last() != Some(&g.bytes) {
                    seen.push(g.bytes);
                }
                most = most.max(part.len() as u64 + on_disk(&folder(&path)));
            }
            // sleep-ok: the interval of the look at the part file while the download runs.
            std::thread::sleep(Duration::from_millis(10));
        }
        let ended = rt.block_on(task).unwrap();
        assert!(matches!(ended, Ended::Done(_)), "{ended:?}");
        assert!(seen.len() >= 2, "it grew while it downloaded: {seen:?}");
        assert!(seen.windows(2).all(|w| w[0] < w[1]), "{seen:?}");
        assert!(most < 2 * whole.len() as u64, "{most} of {}", whole.len());
        assert!(std::fs::read(&path).unwrap() == whole);
        assert!(!mdm_engine::naming::part_path(&path).exists());
        assert!(!folder(&path).exists());
        assert_eq!(shared.growing(), None);
        assert_eq!(shared.kept(), None);
    }

    /// A piece refused without a bot check (a plain 403: its signed address expired) still has
    /// the list asked for again, and nothing goes the way a browser connects.
    #[test]
    fn an_expired_piece_is_listed_again() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let (expired, _) = lab_playlist(&lab, 4, "refuse=403");
        let (fresh, whole) = lab_playlist(&lab, 4, "rate=4M");
        let dir = tempfile::tempdir().unwrap();
        let (ended, notes, relisted) = pieces_of(expired, dir.path(), 2, Some(fresh));
        assert!(matches!(ended, Ended::Done(_)), "{ended:?} {notes:?}");
        assert!(std::fs::read(dir.path().join("v.ts")).unwrap() == whole);
        assert_eq!(relisted, 1, "{notes:?}");
        rt.block_on(lab.settled());
        assert!(lab.log().iter().all(|e| e.sec_fetch_mode.is_none()));
    }

    /// #3370: the first pieces refused to MDM's own connection with a plain 403 (no Cloudflare
    /// header to tell a bot check by: the lab's `refuse_programs=403`), in a new list too or with
    /// no new list to be had, come the way a browser connects; refused that way too (`refuse`),
    /// before any piece came, they are yt-dlp's to download (`Ended::Refused`).
    #[test]
    fn first_pieces_refused_come_the_way_a_browser_connects_or_go_to_yt_dlp() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        // Handed to yt-dlp, nothing of the stream is left in the folder: no empty part file, no
        // pieces' folder.
        let left = |dir: &Path| -> Vec<String> {
            std::fs::read_dir(dir)
                .unwrap()
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        };
        if !browserlike::AVAILABLE {
            // No browser-like connection in this build (Windows 7): yt-dlp's at once.
            let (list, _) = lab_playlist(&lab, 4, "refuse_programs=403");
            let dir = tempfile::tempdir().unwrap();
            let (ended, notes, _) = pieces_of(list.clone(), dir.path(), 2, Some(list));
            assert!(matches!(ended, Ended::Refused(_)), "{ended:?} {notes:?}");
            assert_eq!(left(dir.path()), Vec::<String>::new(), "{notes:?}");
            return;
        }
        // In a new list too.
        let (list, whole) = lab_playlist(&lab, 4, "refuse_programs=403");
        let dir = tempfile::tempdir().unwrap();
        let (ended, notes, relisted) = pieces_of(list.clone(), dir.path(), 2, Some(list));
        assert!(matches!(ended, Ended::Done(_)), "{ended:?} {notes:?}");
        assert!(std::fs::read(dir.path().join("v.ts")).unwrap() == whole);
        assert_eq!(relisted, 1, "{notes:?}");
        assert!(
            notes
                .iter()
                .any(|n| n.contains("not an address that expired")),
            "{notes:?}"
        );
        rt.block_on(lab.settled());
        let through: Vec<_> = lab.log().into_iter().filter(|e| e.status == 200).collect();
        assert_eq!(through.len(), 4, "{through:?}");
        assert!(through.iter().all(|e| e.sec_fetch_mode.is_some()));
        // No new list to be had.
        let (list, whole) = lab_playlist(&lab, 4, "refuse_programs=403&rate=8M");
        let dir = tempfile::tempdir().unwrap();
        let (ended, notes, _) = pieces_of(list, dir.path(), 2, None);
        assert!(matches!(ended, Ended::Done(_)), "{ended:?} {notes:?}");
        assert!(std::fs::read(dir.path().join("v.ts")).unwrap() == whole);
        // Refused the way a browser connects too: yt-dlp's.
        let (list, _) = lab_playlist(&lab, 4, "refuse=403");
        let dir = tempfile::tempdir().unwrap();
        let (ended, notes, _) = pieces_of(list, dir.path(), 2, None);
        match ended {
            Ended::Refused(e) => assert!(e.contains("the way a browser connects too"), "{e}"),
            other => panic!("{other:?} {notes:?}"),
        }
        assert_eq!(left(dir.path()), Vec::<String>::new(), "{notes:?}");
    }

    /// `list`'s piece `i` (of [`lab_playlist`]) gone for good: the lab answers it with `status`.
    fn gone(lab: &mdm_labserver::LabServer, list: &mut [Piece], i: usize, status: u16) {
        list[i].url = Url::parse(&lab.url(&format!(
            "/gen/96K/s{i}.ts?seed={}&refuse={status}",
            100 + i
        )))
        .unwrap();
    }

    /// `whole` (of [`lab_playlist`]) without the pieces `missing`.
    fn without(whole: &[u8], missing: &[usize]) -> Vec<u8> {
        whole
            .chunks(96 * 1024)
            .enumerate()
            .filter(|(i, _)| !missing.contains(i))
            .flat_map(|(_, p)| p.to_vec())
            .collect()
    }

    /// #3285: a piece gone for good (404) among pieces that download, and the list's token used
    /// up, so asking yt-dlp for a new list fails: yt-dlp skips such a piece (`fragment not
    /// found; Skipping fragment`, its `--skip-unavailable-fragments`), and so do the pieces
    /// here. The stream ends without it, the pieces after it still come, and the log says
    /// which one is missing.
    #[test]
    fn a_piece_gone_for_good_is_skipped_as_yt_dlp_skips_it() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let (mut list, whole) = lab_playlist(&lab, 8, "rate=4M");
        gone(&lab, &mut list, 3, 404);
        let dir = tempfile::tempdir().unwrap();
        let (ended, notes, relisted) = pieces_of(list, dir.path(), 3, None);
        assert!(matches!(ended, Ended::Done(_)), "{ended:?} {notes:?}");
        let got = std::fs::read(dir.path().join("v.ts")).unwrap();
        assert!(
            got == without(&whole, &[3]),
            "{} bytes {notes:?}",
            got.len()
        );
        assert_eq!(relisted, 1, "{notes:?}");
        assert!(
            notes
                .iter()
                .any(|n| n.starts_with("Piece 4 of 8") && n.contains("skipped")),
            "{notes:?}"
        );
        assert!(!folder(&dir.path().join("v.ts")).exists());
    }

    /// #3285: a piece still gone (410) in the new list yt-dlp gives is skipped after that one
    /// list, not after every list yt-dlp can be asked for.
    #[test]
    fn a_piece_still_gone_in_a_new_list_is_skipped() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let (mut list, whole) = lab_playlist(&lab, 6, "rate=4M");
        gone(&lab, &mut list, 2, 410);
        let dir = tempfile::tempdir().unwrap();
        let (ended, notes, relisted) = pieces_of(list.clone(), dir.path(), 2, Some(list));
        assert!(matches!(ended, Ended::Done(_)), "{ended:?} {notes:?}");
        assert!(std::fs::read(dir.path().join("v.ts")).unwrap() == without(&whole, &[2]));
        assert_eq!(relisted, 1, "{notes:?}");
    }

    /// #3285: the first piece gone fails the stream, as yt-dlp fails it ("fragment 1 not
    /// found, unable to continue"): nothing is there to start a file with.
    #[test]
    fn the_first_piece_gone_fails_the_stream() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let (mut list, _) = lab_playlist(&lab, 4, "rate=4M");
        gone(&lab, &mut list, 0, 404);
        let dir = tempfile::tempdir().unwrap();
        let (ended, notes, _) = pieces_of(list, dir.path(), 2, None);
        assert!(
            matches!(&ended, Ended::Failed(e) if e.contains("404")),
            "{ended:?} {notes:?}"
        );
        assert!(!dir.path().join("v.ts").exists());
    }

    /// #3285: pieces gone one after another are no piece missing here and there but a list
    /// that no longer holds (its addresses expired, a server that answers 404 for that): the
    /// stream fails as before, rather than ending as a file that misses all of them.
    #[test]
    fn pieces_gone_in_a_row_fail_the_stream() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let (mut list, _) = lab_playlist(&lab, 10, "rate=4M");
        for i in 4..10 {
            gone(&lab, &mut list, i, 404);
        }
        let dir = tempfile::tempdir().unwrap();
        let (ended, notes, _) = pieces_of(list, dir.path(), 3, None);
        assert!(
            matches!(&ended, Ended::Failed(e) if e.contains("404")),
            "{ended:?} {notes:?}"
        );
        assert!(!dir.path().join("v.ts").exists());
    }

    /// A piece refused (403: its signed address expired) when no new list comes still fails
    /// the stream: only a piece the server says is gone (404, 410) is skipped.
    #[test]
    fn an_expired_piece_without_a_new_list_still_fails() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let (mut list, _) = lab_playlist(&lab, 6, "rate=4M");
        gone(&lab, &mut list, 3, 403);
        let dir = tempfile::tempdir().unwrap();
        let (ended, notes, _) = pieces_of(list, dir.path(), 2, None);
        assert!(
            matches!(&ended, Ended::Failed(e) if e.contains("403")),
            "{ended:?} {notes:?}"
        );
    }
}
