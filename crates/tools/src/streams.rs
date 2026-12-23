//! A video's streams downloaded by MDM's engine (#769). yt-dlp looks the page up and chooses the
//! formats (its `-f`); MDM's engine downloads each stream as it downloads any file, over the
//! connections Options → Connection gives, under the speed limits, with pause and resume and
//! retries, into the very file yt-dlp would have written (`<stem>.f<id>.<ext>` for a stream it
//! merges, `<stem>.<ext>` for a choice of one). yt-dlp then does what it does after its own
//! download: it finds the streams there ("has already been downloaded"), merges them, saves and
//! embeds the subtitles and the metadata, converts the sound. Its post-processing stays the one
//! source of truth for the finished file; only the bytes come down through the engine.
//!
//! A stream in pieces (HLS, DASH) comes down piece by piece, several at once, and is joined into
//! that file as yt-dlp's own downloaders join it ([`crate::pieces`]).
//!
//! What the engine can't download stays yt-dlp's to download ([`Helper`]): a live stream still
//! being recorded, a protocol other than HTTP (RTMP, RTSP, MMS, FTP…), protected streams, and a
//! stream whose site refuses MDM's own connection and the browser-like one too (#3370).
//!
//! A stream's address is signed and expires (YouTube's after six hours). The engine asks for
//! today's one when it dies, or when a download continues after a restart, through
//! [`StreamLink`], an [`Unlocker`] that looks the page up again and takes the same format's
//! address.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures::future::BoxFuture;
use mdm_engine::browserlike::{self, Connection};
use mdm_engine::download::{ConnView, SegmentView, State as DlState};
use mdm_engine::{Destination, Download, Request, ServiceFault, Unlocked, Unlocker};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::Value;
use tokio_util::sync::CancellationToken;
use url::Url;

/// Why yt-dlp downloads a choice itself rather than the engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Helper {
    /// A live stream still being recorded: it has no end to download to.
    Live,
    /// Pieces of a stream the engine doesn't list (Adobe's HDS, Microsoft's Smooth Streaming, a
    /// DASH stream made as it plays), yt-dlp's name for its protocol.
    Pieces(String),
    /// A protocol the engine doesn't speak (RTMP, RTSP, MMS, FTP…), yt-dlp's name for it.
    Protocol(String),
    /// Protected (DRM): yt-dlp refuses it, as before.
    Protected,
    /// yt-dlp gave no address (or no file name) to download it from.
    NoAddress,
    /// The site refused the stream's playlist or its first pieces to MDM's own connection and to
    /// the browser-like one (#3370: a bot check that tells programs by their connection, which
    /// yt-dlp's own fetch got past before 0.6.0): what was refused, in English.
    Refused(String),
}

impl Helper {
    /// For the download's log (English, as yt-dlp's own lines).
    pub fn english(&self) -> String {
        match self {
            Helper::Live => "a live stream still being recorded".into(),
            Helper::Pieces(p) => format!("a stream in pieces ({p})"),
            Helper::Protocol(p) => format!("its protocol ({p})"),
            Helper::Protected => "a protected stream".into(),
            Helper::NoAddress => "yt-dlp gave no address for it".into(),
            Helper::Refused(what) => format!("the site refused MDM's connection ({what})"),
        }
    }
}

/// One stream of a choice as the engine downloads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stream {
    /// yt-dlp's format id (`137`, `hls-720p`).
    pub format_id: String,
    /// The file yt-dlp looks for: where the engine saves it.
    pub path: PathBuf,
    /// Its size: exact (yt-dlp's `filesize`) or yt-dlp's estimate (`exact` false).
    pub size: Option<u64>,
    pub exact: bool,
    pub url: Url,
    /// yt-dlp's headers for it (`http_headers`) and the cookies it would send (`Cookie`).
    pub headers: Vec<(String, String)>,
    pub kind: Kind,
    /// When the site serves it from (yt-dlp's `available_at`, Unix seconds): YouTube's servers
    /// refuse a stream with 403 until the ad it plays before the video would end (#1655).
    pub available_at: Option<u64>,
}

/// How a stream comes down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One file (`http`, `https`), in requests of at most `chunk` bytes (yt-dlp's
    /// `http_chunk_size`, `Options::request_cap`).
    File { chunk: Option<u64> },
    /// An HLS media playlist at the stream's address (`m3u8_native`, `m3u8`), read as yt-dlp's
    /// hlsnative reads it, with yt-dlp's extra queries for its pieces and keys.
    Hls {
        extra: Option<String>,
        extra_key: Option<String>,
    },
    /// DASH's pieces (`http_dash_segments`), as yt-dlp lists them.
    Dash(Vec<crate::pieces::Piece>),
}

/// A choice as the engine downloads it: its streams, one after another, and the file yt-dlp makes
/// of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub output: PathBuf,
    pub streams: Vec<Stream>,
}

impl Plan {
    /// Every stream's size, as far as known: the progress's total from the start. A size yt-dlp
    /// gives absurdly (near `u64::MAX`) saturates instead of overflowing the total.
    pub fn total(&self) -> Option<u64> {
        self.streams
            .iter()
            .try_fold(0u64, |sum, s| s.size.map(|n| sum.saturating_add(n)))
    }

    /// When the site serves every stream of the choice from: the latest `available_at`, as
    /// yt-dlp's downloader takes it of `requested_formats` before its first request.
    pub fn available_at(&self) -> Option<u64> {
        self.streams.iter().filter_map(|s| s.available_at).max()
    }
}

/// How long until `at` (Unix seconds), when it is still ahead: counted from the second under
/// way, as yt-dlp counts it (`available_at - int(time.time())`), so the wait ends at `at` or
/// just after it, never before.
fn until(at: Option<u64>, now: SystemTime) -> Option<Duration> {
    let now = now.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let left = at?.checked_sub(now)?;
    (left > 0).then(|| Duration::from_secs(left))
}

/// The log's line for a wait of `left` until the site serves the streams (#1655).
fn waiting_note(left: Duration) -> String {
    format!(
        "Waiting {} s before the streams, as the site requires (yt-dlp waits as long)",
        left.as_secs()
    )
}

/// Wait until the site serves the streams (`at`, yt-dlp's `available_at`; #1655), while
/// `stopped` says no. True when Stop ended the wait.
fn wait_until(at: Option<u64>, note: &dyn Fn(String), stopped: &dyn Fn() -> bool) -> bool {
    let Some(left) = until(at, SystemTime::now()) else {
        return false;
    };
    note(waiting_note(left));
    let end = Instant::now() + left;
    while let Some(rest) = end
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
    {
        if stopped() {
            return true;
        }
        std::thread::sleep(rest.min(Duration::from_millis(200)));
    }
    stopped()
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// A page's length in seconds, when yt-dlp says (none for a live stream).
fn seconds(v: &Value) -> Option<f64> {
    v.get("duration")
        .and_then(Value::as_f64)
        .filter(|d| d.is_finite() && *d > 0.0)
}

/// A stream's size from its bitrate (yt-dlp's `tbr`; `abr` only for a stream that is sound
/// alone, whose `vcodec` is `none`: a picture's stream saying only its sound's rate would be
/// reckoned a tenth of its size) and the page's length, when yt-dlp gives no size: an HLS
/// stream's BANDWIDTH is often all a site says (#2980). As the Download video window's estimate
/// (`resolve::estimate`), so the progress has a total from the start instead of only once every
/// stream has begun.
fn by_bitrate(f: &Value, duration: Option<f64>) -> Option<u64> {
    let sound_only = text(f, "vcodec") == Some("none");
    let rate = f
        .get("tbr")
        .and_then(Value::as_f64)
        .or_else(|| f.get("abr").and_then(Value::as_f64).filter(|_| sound_only))
        .filter(|r| r.is_finite() && *r > 0.0)?;
    Some(crate::resolve::estimate(duration?, rate)).filter(|n| *n > 0)
}

fn number(v: &Value, key: &str) -> Option<u64> {
    let n = v.get(key)?;
    n.as_u64()
        .or_else(|| n.as_f64().filter(|f| *f >= 0.0).map(|f| f as u64))
        .filter(|n| *n > 0)
}

/// Python's `os.path.splitext` on a file name: (`a.b`, `.mp4`) of `a.b.mp4`; a name made of a
/// leading dot alone (`.mp4`) has no extension.
fn splitext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if name[..i].chars().any(|c| c != '.') => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

/// Where yt-dlp saves format `id` (extension `ext`) of a merged choice whose file is `output`
/// (its extension `merged`): `prepend_extension(correct_ext(output, ext), f<id>, ext)`, as its
/// `process_info` names each of `requested_formats` (`<stem>.f137.mp4`, `<stem>.f251.webm`).
pub fn stream_path(output: &Path, merged: &str, id: &str, ext: &str) -> PathBuf {
    let name = output
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // correct_ext: the output's extension, when it is the merge's or the stream's, gives way.
    let (stem, real) = splitext(&name);
    let real = real.trim_start_matches('.');
    let base = if real == merged || real == ext {
        stem
    } else {
        &name
    };
    let corrected = format!("{base}.{ext}");
    // prepend_extension: `f<id>` before the extension it now has.
    let (stem, real) = splitext(&corrected);
    let named = if real.trim_start_matches('.') == ext {
        format!("{stem}.f{id}{real}")
    } else {
        format!("{corrected}.f{id}")
    };
    output.with_file_name(named)
}

/// The `Cookie` header of yt-dlp's `cookies` for a format (`a=1; Domain=.x.com; Path=/; b=2;
/// Secure`): the pairs, without their attributes, each value as the site set it. yt-dlp writes
/// that string with Python's `http.cookies`, which puts a value with characters such as `/`,
/// `+` or `=` in double quotes (and escapes some inside them); its own requests send the value
/// itself, and so must MDM's: TikTok's video servers refuse `tt_chain_token="…"` with 403
/// (#2204).
pub fn cookie_header(cookies: &str) -> Option<String> {
    const ATTRIBUTES: [&str; 9] = [
        "domain", "path", "expires", "max-age", "secure", "httponly", "version", "samesite",
        "comment",
    ];
    let pairs: Vec<&str> = cookies
        .split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .filter(|p| {
            let name = p.split_once('=').map_or(*p, |(n, _)| n).trim();
            p.contains('=') && !ATTRIBUTES.contains(&name.to_ascii_lowercase().as_str())
        })
        .collect();
    let pairs: Vec<String> = pairs
        .into_iter()
        .map(|p| match p.split_once('=') {
            Some((name, value)) => format!("{}={}", name.trim(), python_unquoted(value.trim())),
            None => p.to_owned(),
        })
        .collect();
    (!pairs.is_empty()).then(|| pairs.join("; "))
}

/// A cookie value as Python's `http.cookies` quoted it (`"a/b\054c"`), back to the value itself
/// (`a/b,c`), as its `_unquote` does: the quotes gone, `\` and three octal digits the byte they
/// name, `\` and another character that character. A value not in quotes is left as it is.
fn python_unquoted(value: &str) -> String {
    let Some(inner) = value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .filter(|_| value.len() >= 2)
    else {
        return value.to_owned();
    };
    let bytes = inner.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            let octal = bytes
                .get(i + 1..i + 4)
                .filter(|d| d.iter().all(|c| (b'0'..=b'7').contains(c)));
            if let Some(d) = octal {
                out.push((d[0] - b'0') * 64 + (d[1] - b'0') * 8 + (d[2] - b'0'));
                i += 4;
            } else {
                out.push(bytes[i + 1]);
                i += 2;
            }
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// yt-dlp's headers for format `f` (`http_headers`), with its cookies as a `Cookie` header.
fn headers_of(f: &Value) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = f
        .get("http_headers")
        .and_then(Value::as_object)
        .map(|h| {
            h.iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                .filter(|(k, _)| !k.eq_ignore_ascii_case("cookie"))
                .collect()
        })
        .unwrap_or_default();
    if let Some(c) = text(f, "cookies").and_then(cookie_header) {
        out.push(("Cookie".into(), c));
    }
    out
}

/// yt-dlp's protocol for format `f`: its `protocol`, else the address's (`determine_protocol`).
fn protocol_of(f: &Value) -> String {
    if let Some(p) = text(f, "protocol") {
        return p.to_owned();
    }
    let url = text(f, "url").unwrap_or("");
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("rtmp") {
        "rtmp".into()
    } else if lower.contains(".m3u8") {
        "m3u8".into()
    } else if lower.contains(".f4m") {
        "f4m".into()
    } else {
        url.split_once(':')
            .map_or_else(String::new, |(s, _)| s.to_ascii_lowercase())
    }
}

/// Format `f` as the engine downloads it into `path`, or why yt-dlp downloads it.
fn stream(f: &Value, path: PathBuf, duration: Option<f64>) -> Result<Stream, Helper> {
    if f.get("has_drm").and_then(Value::as_bool) == Some(true) {
        return Err(Helper::Protected);
    }
    let protocol = protocol_of(f);
    let fragments = f
        .get("fragments")
        .is_some_and(|v| !v.is_null() && v.as_array().is_none_or(|a| !a.is_empty()));
    let kind = match protocol.as_str() {
        "http" | "https" if !fragments => Kind::File {
            chunk: f
                .get("downloader_options")
                .and_then(|o| number(o, "http_chunk_size")),
        },
        // A key of the site's own (`hls_aes`) stays yt-dlp's.
        "m3u8" | "m3u8_native" if f.get("hls_aes").is_none_or(Value::is_null) => Kind::Hls {
            extra: text(f, "extra_param_to_segment_url").map(str::to_owned),
            extra_key: text(f, "extra_param_to_key_url").map(str::to_owned),
        },
        "http_dash_segments" => {
            Kind::Dash(crate::pieces::dash(f).ok_or_else(|| Helper::Pieces(protocol.clone()))?)
        }
        "m3u8"
        | "m3u8_native"
        | "http_dash_segments_generator"
        | "f4m"
        | "ism"
        | "https"
        | "http" => return Err(Helper::Pieces(protocol)),
        _ => return Err(Helper::Protocol(protocol)),
    };
    // DASH's address is its manifest's (or none): its first piece's stands for it.
    let url = text(f, "url")
        .and_then(|u| Url::parse(u).ok())
        .or_else(|| match &kind {
            Kind::Dash(p) => p.first().map(|p| p.url.clone()),
            _ => None,
        })
        .filter(|u| matches!(u.scheme(), "http" | "https"))
        .ok_or(Helper::NoAddress)?;
    let exact = number(f, "filesize");
    Ok(Stream {
        format_id: text(f, "format_id").unwrap_or("0").to_owned(),
        path,
        size: exact
            .or_else(|| number(f, "filesize_approx"))
            .or_else(|| by_bitrate(f, duration)),
        exact: exact.is_some(),
        url,
        headers: headers_of(f),
        kind,
        available_at: number(f, "available_at"),
    })
}

/// Whether yt-dlp's page is a live stream still being recorded.
pub fn is_live(info: &Value) -> bool {
    info.get("is_live").and_then(Value::as_bool) == Some(true)
        || text(info, "live_status").is_some_and(|s| s == "is_live" || s == "is_upcoming")
}

/// The engine's plan for yt-dlp's choice (`-O "%()j"` after its format selection: the formats in
/// `requested_formats`, or the one format's own fields, and `filename`), or why yt-dlp downloads
/// it. One stream that can't be the engine's leaves the whole choice to yt-dlp.
pub fn plan(selected: &Value) -> Result<Plan, Helper> {
    if is_live(selected) {
        return Err(Helper::Live);
    }
    let output = text(selected, "filename")
        .map(PathBuf::from)
        .ok_or(Helper::NoAddress)?;
    let merged = text(selected, "ext").unwrap_or("");
    let duration = seconds(selected);
    let streams = match selected.get("requested_formats").and_then(Value::as_array) {
        Some(formats) if !formats.is_empty() => formats
            .iter()
            .map(|f| {
                let id = text(f, "format_id").unwrap_or("0");
                let ext = text(f, "ext").unwrap_or(merged);
                stream(f, stream_path(&output, merged, id, ext), duration)
            })
            .collect::<Result<Vec<_>, _>>()?,
        _ => vec![stream(selected, output.clone(), duration)?],
    };
    Ok(Plan { output, streams })
}

/// The chosen format `id` in yt-dlp's choice `selected` (a look-up chosen again with `-f <id>`).
pub fn format_of<'a>(selected: &'a Value, id: &str) -> Option<&'a Value> {
    let formats = selected
        .get("requested_formats")
        .and_then(Value::as_array)
        .map(|a| a.iter().collect::<Vec<_>>())
        .unwrap_or_else(|| vec![selected]);
    formats
        .into_iter()
        .find(|f| text(f, "format_id") == Some(id))
}

/// A format as yt-dlp gives it (a look-up's, again): its stream (no file of its own).
pub fn stream_of(format: &Value) -> Option<Stream> {
    // Its callers take its address and headers; a size estimated here would only change the
    // part server's read-ahead hint (#2980's review), so none.
    stream(format, PathBuf::new(), None).ok()
}

fn header_map(headers: &[(String, String)]) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (k, v) in headers {
        if let (Ok(k), Ok(v)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            map.insert(k, v);
        }
    }
    map
}

/// Looks the page up again for a format as yt-dlp gives it today (blocking: yt-dlp runs).
pub type Relink = Arc<dyn Fn(&str) -> Result<Value, String> + Send + Sync>;

/// A stream's address, from yt-dlp (#769): the engine's [`Unlocker`] for a stream. The first ask
/// takes the address this run's look-up gave; every later one (the address died, the download
/// continues after a stop) looks the page up again for the same format's.
pub struct StreamLink {
    format_id: String,
    size: Option<u64>,
    first: Mutex<Option<Unlocked>>,
    relink: Relink,
}

impl std::fmt::Debug for StreamLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "StreamLink({})", self.format_id)
    }
}

fn unlocked(url: Url, headers: &[(String, String)], size: Option<u64>) -> Unlocked {
    Unlocked {
        url,
        file_name: None,
        size,
        max_connections: None,
        headers: header_map(headers),
    }
}

impl StreamLink {
    pub fn new(s: &Stream, relink: Relink) -> StreamLink {
        let size = s.exact.then_some(s.size).flatten();
        StreamLink {
            format_id: s.format_id.clone(),
            size,
            first: Mutex::new(Some(unlocked(s.url.clone(), &s.headers, size))),
            relink,
        }
    }
}

impl Unlocker for StreamLink {
    fn name(&self) -> &str {
        "yt-dlp"
    }

    fn unlock<'a>(
        &'a self,
        _url: &'a Url,
        note: &'a (dyn Fn(String, Option<f32>) + Send + Sync),
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<Option<Unlocked>, ServiceFault>> {
        Box::pin(async move {
            if let Some(u) = self.first.lock().unwrap().take() {
                return Ok(Some(u));
            }
            note(
                format!(
                    "Asking yt-dlp for a new address for format {}",
                    self.format_id
                ),
                None,
            );
            let (relink, id) = (self.relink.clone(), self.format_id.clone());
            let got = tokio::task::spawn_blocking(move || relink(&id))
                .await
                .map_err(|_| ServiceFault::Other("yt-dlp stopped".into()))?;
            match got.map(|f| stream_of(&f)) {
                Ok(Some(s)) => {
                    // A new look-up's address is served from its own `available_at` (#1655).
                    if let Some(left) = until(s.available_at, SystemTime::now()) {
                        note(waiting_note(left), None);
                        tokio::select! {
                            _ = tokio::time::sleep(left) => {}
                            _ = cancel.cancelled() => {
                                return Err(ServiceFault::Other("stopped".into()));
                            }
                        }
                    }
                    Ok(Some(unlocked(s.url, &s.headers, self.size)))
                }
                Ok(None) => Err(ServiceFault::Other(format!(
                    "yt-dlp gave no address for format {}",
                    self.format_id
                ))),
                Err(e) => Err(ServiceFault::Other(e)),
            }
        })
    }

    fn noted(&self, u: &Unlocked) -> String {
        format!(
            "yt-dlp's address for format {}: from {}",
            self.format_id,
            u.url.host_str().unwrap_or("?")
        )
    }
}

/// MDM's engine for a video's streams: the app's runtime, and the options a file from the page
/// would get (connections, proxy, network adapter, DNS, the limit for all downloads, the hosts'
/// learned limits, this download's own speed limit).
#[derive(Clone)]
pub struct Engine {
    pub handle: tokio::runtime::Handle,
    pub opts: mdm_engine::Options,
}

/// The engine's download under way and its speed limit, shared with [`crate::video::VideoJob`]:
/// a new limit applies to it at once, and Stop cancels it.
pub struct Current {
    dl: Mutex<Option<Download>>,
    /// A stream in pieces under way: Stop cancels it.
    pieces: Mutex<Option<CancellationToken>>,
    limit: Mutex<Option<u64>>,
    /// The pieces' own speed limit (the download's), shared by their connections.
    limiter: Arc<mdm_engine::limiter::Limiter>,
    /// An engine download is under way or ending: its resume state isn't saved yet.
    busy: AtomicBool,
    /// Part files a program (a player Preview opened) held as their stream's pieces were all
    /// in: copied to the stream's file instead, each left to remove once the program lets go.
    kept: Mutex<Vec<PathBuf>>,
}

impl Current {
    pub fn new(limit: Option<u64>) -> Current {
        Current {
            dl: Mutex::new(None),
            pieces: Mutex::new(None),
            limit: Mutex::new(limit),
            limiter: Arc::new(mdm_engine::limiter::Limiter::new(limit)),
            busy: AtomicBool::new(false),
            kept: Mutex::new(Vec::new()),
        }
    }

    pub fn set_limit(&self, rate: Option<u64>) {
        *self.limit.lock().unwrap() = rate;
        self.limiter.set(rate);
        if let Some(dl) = self.dl.lock().unwrap().as_ref() {
            dl.set_speed_limit(rate);
        }
    }

    pub fn limit(&self) -> Option<u64> {
        *self.limit.lock().unwrap()
    }

    pub fn cancel(&self) {
        if let Some(dl) = self.dl.lock().unwrap().as_ref() {
            dl.cancel();
        }
        if let Some(t) = self.pieces.lock().unwrap().as_ref() {
            t.cancel();
        }
    }

    /// An engine download is still ending (Stop was asked, its state isn't saved yet).
    pub fn busy(&self) -> bool {
        self.busy.load(Ordering::Acquire)
    }

    /// Pieces under way (a gallery's files, #769), stopped by [`Current::cancel`].
    pub fn set_pieces(&self, token: Option<CancellationToken>) {
        self.busy.store(token.is_some(), Ordering::Release);
        *self.pieces.lock().unwrap() = token;
    }

    /// The download's own speed limit, shared by its pieces' connections.
    pub fn limiter(&self) -> Arc<mdm_engine::limiter::Limiter> {
        self.limiter.clone()
    }

    /// The part files a player held as their stream ended ([`Current::kept`]), every one since
    /// the download started: Preview's leftovers, to remove once it lets go.
    pub fn kept(&self) -> Vec<PathBuf> {
        self.kept.lock().unwrap().clone()
    }
}

/// What the engine's part showed last: the streams' segments one after another, the
/// connections of the stream under way, its server and its address.
#[derive(Clone, Debug, Default)]
pub struct View {
    pub segments: Vec<SegmentView>,
    pub connections: Vec<ConnView>,
    pub server: Option<mdm_engine::Server>,
    /// The address the stream under way comes from, as yt-dlp gave it (#795): the windows'
    /// "Address", the page being the web page it was obtained from.
    pub address: Option<Url>,
    /// The stream under way in pieces, joined so far from its start (#2541): what Preview
    /// plays. None for a stream that comes as one file, and once its pieces are all joined.
    pub growing: Option<crate::pieces::Growing>,
}

/// How the engine's part of a run ended.
#[derive(Debug)]
pub enum Fetched {
    /// Every stream is in place.
    Done,
    Stopped,
    Failed(String),
    /// A stream turned out to be yt-dlp's to download (a playlist without an end yet: live).
    Helper(Helper),
}

/// What [`fetch`] reports as it goes: bytes in, the total, the speed (bytes/s), the view, and the
/// engine's own log lines.
pub trait Report {
    fn progress(&self, downloaded: u64, total: Option<u64>, speed: f64, view: View);
    fn note(&self, text: String);
    fn stopped(&self) -> bool;
}

/// Each stream's size for the total: the engine's own once it knows it, else the plan's.
fn sizes(plan: &Plan, known: &[Option<u64>]) -> Vec<Option<u64>> {
    plan.streams
        .iter()
        .zip(known)
        .map(|(s, k)| k.or(s.size))
        .collect()
}

/// The streams' segments one after another: those before `at` whole, `at`'s from the engine
/// (`now`), those after it waiting.
fn segments(sizes: &[Option<u64>], at: usize, now: &[SegmentView]) -> Vec<SegmentView> {
    let mut out = Vec::new();
    let mut offset = 0u64;
    for (i, size) in sizes.iter().enumerate() {
        let len = size.unwrap_or(0);
        let end = offset.saturating_add(len);
        if i < at {
            out.push(SegmentView {
                start: offset,
                cursor: end,
                end,
            });
        } else if i == at {
            out.extend(now.iter().map(|s| SegmentView {
                start: offset.saturating_add(s.start),
                cursor: offset.saturating_add(s.cursor),
                end: offset.saturating_add(s.end),
            }));
        } else if len > 0 {
            out.push(SegmentView {
                start: offset,
                cursor: offset,
                end,
            });
        }
        offset = end;
    }
    out
}

/// The sizes of the streams before stream `i` (unknown ones as 0) and of them all (none while
/// one is unknown), saturating like `Plan::total`: an estimate from an absurd length or a
/// site's absurd size can't overflow the progress.
fn sums(sizes: &[Option<u64>], i: usize) -> (u64, Option<u64>) {
    let before = sizes[..i]
        .iter()
        .fold(0u64, |sum, s| sum.saturating_add(s.unwrap_or(0)));
    let total = sizes
        .iter()
        .try_fold(0u64, |sum, s| s.map(|n| sum.saturating_add(n)));
    (before, total)
}

/// Download `plan`'s streams with the engine, one after another, each over every connection it
/// may open, into the files yt-dlp looks for. A stream already whole is kept; one with a resume
/// state continues (its address asked for again through `relink`). `page` stands for every
/// stream's address in the list and the resume state (its own address expires).
pub fn fetch(
    plan: &Plan,
    engine: &Engine,
    page: &Url,
    relink: &Relink,
    current: &Current,
    report: &dyn Report,
) -> Fetched {
    let mut known: Vec<Option<u64>> = vec![None; plan.streams.len()];
    let mut waited = false;
    for (i, s) in plan.streams.iter().enumerate() {
        if report.stopped() {
            return Fetched::Stopped;
        }
        let state = mdm_engine::state::state_path(&s.path);
        // Whole already (an earlier run's, its merge not done): yt-dlp takes it as it is.
        if !state.exists() && s.path.is_file() {
            known[i] = std::fs::metadata(&s.path).ok().map(|m| m.len());
            continue;
        }
        // Before the first request: the site refuses its streams until then (#1655). A run that
        // continues takes its addresses afresh, each waiting for its own (`StreamLink`).
        if !waited {
            waited = true;
            if wait_until(plan.available_at(), &|n| report.note(n), &|| {
                report.stopped()
            }) {
                return Fetched::Stopped;
            }
        }
        if let Some(dir) = s.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let chunk = match &s.kind {
            Kind::File { chunk } => *chunk,
            Kind::Hls { .. } | Kind::Dash(_) => {
                match fetch_pieces(plan, i, &mut known, engine, relink, current, report) {
                    Fetched::Done => continue,
                    other => return other,
                }
            }
        };
        let mut opts = engine.opts.clone();
        opts.unlocker = Some(Arc::new(StreamLink::new(s, relink.clone())));
        opts.request_cap = chunk;
        opts.speed_limit = current.limit();
        // yt-dlp's headers are the stream's: no other User-Agent, address, type or form.
        if let Some((_, ua)) = s
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
        {
            opts.speak_as(ua.clone());
        }
        opts.agent_fallback = None;
        opts.own_agent = None;
        opts.browser_final = None;
        opts.expected_type = None;
        opts.expected_size = None;
        opts.post = None;
        opts.checksum = None;
        opts.on_file_created = None;
        let dl = {
            let _rt = engine.handle.enter();
            if state.exists() {
                match Download::resume(state.clone(), HeaderMap::new(), opts.clone()) {
                    Ok(dl) => dl,
                    Err(e) => {
                        // A state that can't be read (another release's, damaged): the stream
                        // starts again rather than the video failing.
                        report.note(format!(
                            "Format {}: its saved progress can't be continued ({e}); starting it again",
                            s.format_id
                        ));
                        let _ = std::fs::remove_file(&state);
                        let _ = std::fs::remove_file(mdm_engine::naming::part_path(&s.path));
                        fresh(page, s, opts)
                    }
                }
            } else {
                fresh(page, s, opts)
            }
        };
        current.busy.store(true, Ordering::Release);
        *current.dl.lock().unwrap() = Some(dl);
        let ended = follow(plan, i, &mut known, current, report);
        let dl = current.dl.lock().unwrap().take();
        let out = dl.map(|dl| engine.handle.block_on(dl.wait()));
        current.busy.store(false, Ordering::Release);
        match (ended, out) {
            (DlState::Done, Some(Ok(o))) if o.path == s.path => known[i] = Some(o.size),
            (DlState::Done, Some(Ok(o))) => {
                return Fetched::Failed(format!(
                    "the stream was saved as {} instead of {}",
                    o.path.display(),
                    s.path.display()
                ));
            }
            (DlState::Cancelled, _) | (_, Some(Err(mdm_engine::Error::Cancelled))) => {
                return Fetched::Stopped;
            }
            (_, Some(Err(e))) => return Fetched::Failed(e.to_string()),
            (_, _) => return Fetched::Failed("the engine stopped".into()),
        }
    }
    Fetched::Done
}

/// Why a stream's pieces couldn't be listed.
enum Unlisted {
    /// It is yt-dlp's to download.
    Helper(Helper),
    Failed(String),
}

/// The most a playlist sent compressed may uncompress to: hours of pieces' addresses are a few
/// megabytes.
const PLAYLIST_MOST: usize = 64 << 20;

/// The pieces of stream `s` (an HLS playlist fetched and read, DASH's as yt-dlp listed them),
/// and the browser-like connection when the playlist only came on it (#1289: its site's bot
/// check refused MDM's own connection; its pieces then start on it).
async fn list_pieces(
    s: &Stream,
    opts: &mdm_engine::Options,
) -> Result<(Vec<crate::pieces::Piece>, Option<Connection>), Unlisted> {
    use crate::pieces::Unlisted as U;
    let (extra, extra_key) = match &s.kind {
        Kind::Dash(p) => return Ok((p.clone(), None)),
        Kind::Hls { extra, extra_key } => (extra.as_deref(), extra_key.as_deref()),
        Kind::File { .. } => return Err(Unlisted::Failed("not a stream in pieces".into())),
    };
    let failed = |e: String| Unlisted::Failed(format!("the playlist: {e}"));
    let headers = header_map(&s.headers);
    // The playlist's host can have a site rule of its own, as its pieces' can (#3285).
    let resp = crate::pieces::Direct::new(opts)
        .get(&s.url, &headers)
        .await
        .map_err(failed)?;
    let status = resp.status();
    // Ok: the playlist; Err: refused the way a site's bot check refuses a program's connection.
    let own = if status.is_success() {
        // Its pieces' addresses are taken from where it ended up, as hlsnative takes them.
        let base = resp.url().clone();
        let page = web_page(resp.headers());
        // Sent compressed though MDM's connection asks for no coding (#3430): uncompressed.
        let codings = mdm_engine::coding::codings(resp.headers()).unwrap_or_default();
        let body = resp.bytes().await.map_err(|e| failed(e.to_string()))?;
        let body = crate::pieces::uncoded(body.to_vec(), &codings, PLAYLIST_MOST)
            .map_err(|e| failed(format!("it {e}")))?;
        let text = String::from_utf8_lossy(&body).into_owned();
        match page && !is_playlist(&text) {
            true => Err(format!("the server answered {status} with a web page")),
            false => Ok((base, text)),
        }
    } else if refused_as_program(status, resp.headers()) {
        Err(format!("the server answered {status}"))
    } else {
        return Err(failed(format!("the server answered {status}")));
    };
    let (base, text, browser) = match own {
        Ok((base, text)) => (base, text, None),
        Err(why) => {
            let (base, text, b) = browser_playlist(s, opts, headers, &why).await?;
            (base, text, Some(b))
        }
    };
    let pieces = crate::pieces::hls(&text, &base, extra, extra_key).map_err(|e| match e {
        U::Live => Unlisted::Helper(Helper::Live),
        U::Protected(_) => Unlisted::Helper(Helper::Protected),
        U::NoPieces => Unlisted::Failed("the playlist lists no pieces".into()),
        U::BadIv => Unlisted::Failed("the playlist gives a key a malformed IV".into()),
    })?;
    Ok((pieces, browser))
}

/// Whether `status` is how a site's bot check may refuse a program's connection to a stream
/// (#3370): Cloudflare's challenge, Akamai's page, a 412 (`refuses_programs`), or a plain 403
/// that says nothing of itself. Anything else (404, 500) is no bot check.
fn refused_as_program(status: reqwest::StatusCode, headers: &HeaderMap) -> bool {
    status == reqwest::StatusCode::FORBIDDEN || browserlike::refuses_programs(status, headers)
}

/// An answer that is a web page (a bot check's challenge served as 200), by its type.
fn web_page(headers: &HeaderMap) -> bool {
    headers
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|t| t.trim_start().to_ascii_lowercase().starts_with("text/html"))
}

/// Whether `text` is an HLS playlist (its first line `#EXTM3U`, as hlsnative checks it).
fn is_playlist(text: &str) -> bool {
    text.trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with("#EXTM3U")
}

/// The playlist MDM's own connection was refused (`why`), asked once more the way a browser
/// connects, as a download's file is (#668, #3370): where it ended up, its text, and that
/// connection, which its pieces then go on. Refused that way too, or no such connection in this
/// build (Windows 7's): the stream is yt-dlp's to download, as every stream was before MDM's
/// engine took them ([`Helper::Refused`]).
async fn browser_playlist(
    s: &Stream,
    opts: &mdm_engine::Options,
    headers: HeaderMap,
    why: &str,
) -> Result<(Url, String, Connection), Unlisted> {
    let refused =
        |more: &str| Unlisted::Helper(Helper::Refused(format!("the playlist: {why}{more}")));
    if !browserlike::AVAILABLE {
        return Err(refused(""));
    }
    let as_browser = |e: mdm_engine::Error| refused(&format!("; the way a browser connects: {e}"));
    let b = Connection::new(opts, &s.url, &headers).map_err(as_browser)?;
    let cancel = CancellationToken::new();
    let mut answer = b
        .get(s.url.clone(), headers, crate::pieces::site_headers, &cancel)
        .await
        .map_err(as_browser)?;
    if !answer.status.is_success() {
        return Err(refused(&format!(
            "; the way a browser connects too ({})",
            answer.status
        )));
    }
    let page = web_page(&answer.headers);
    let mut body = Vec::new();
    while let Some(chunk) = answer
        .chunk()
        .await
        .map_err(|e| Unlisted::Failed(format!("the playlist: {e}")))?
    {
        body.extend_from_slice(&chunk);
        if body.len() > PLAYLIST_MOST {
            return Err(Unlisted::Failed("the playlist is too large".into()));
        }
    }
    let text = String::from_utf8_lossy(&body).into_owned();
    if page && !is_playlist(&text) {
        return Err(refused("; a web page the way a browser connects too"));
    }
    Ok((answer.url.clone(), text, b))
}

/// Stream `i` of `plan`, in pieces: listed, downloaded several at once into its pieces' folder
/// (a stop keeps the pieces whole), joined into its file. A piece refused has the stream asked of
/// yt-dlp again (`relink`) for today's list.
fn fetch_pieces(
    plan: &Plan,
    i: usize,
    known: &mut [Option<u64>],
    engine: &Engine,
    relink: &Relink,
    current: &Current,
    report: &dyn Report,
) -> Fetched {
    let s = &plan.streams[i];
    let (list, browser) = match engine.handle.block_on(list_pieces(s, &engine.opts)) {
        Ok(l) => l,
        Err(Unlisted::Helper(why)) => return Fetched::Helper(why),
        Err(Unlisted::Failed(e)) => return Fetched::Failed(e),
    };
    let n = list.len();
    let token = CancellationToken::new();
    let relist: crate::pieces::Relist = {
        let (relink, id, opts) = (relink.clone(), s.format_id.clone(), engine.opts.clone());
        let (handle, stop) = (engine.handle.clone(), token.clone());
        Arc::new(move || {
            let f = relink(&id)?;
            let s =
                stream_of(&f).ok_or_else(|| format!("yt-dlp gave no address for format {id}"))?;
            // The new list is served from its own look-up's `available_at` (#1655).
            if wait_until(s.available_at, &|_| {}, &|| stop.is_cancelled()) {
                return Err("stopped".into());
            }
            handle
                .block_on(list_pieces(&s, &opts))
                .map(|(pieces, _)| pieces)
                .map_err(|e| match e {
                    Unlisted::Failed(e) => e,
                    Unlisted::Helper(h) => h.english(),
                })
        })
    };
    *current.pieces.lock().unwrap() = Some(token.clone());
    current.busy.store(true, Ordering::Release);
    let shared = Arc::new(crate::pieces::Shared::default());
    let task = engine.handle.spawn(crate::pieces::download(
        list,
        crate::pieces::Target::Join(s.path.clone(), s.format_id.clone()),
        header_map(&s.headers),
        engine.opts.clone(),
        current.limiter.clone(),
        token.clone(),
        shared.clone(),
        relist,
        browser,
    ));
    let mut cancelled = false;
    while !task.is_finished() {
        for note in shared.take_notes() {
            report.note(format!("Format {}: {note}", s.format_id));
        }
        known[i] = shared.total(n, s.size);
        let sizes = sizes(plan, known);
        let (before, total) = sums(&sizes, i);
        let connections = shared.connections();
        let speed: u64 = connections.iter().map(|c| c.speed).sum();
        let here = shared.segments(known[i].unwrap_or(0));
        report.progress(
            before.saturating_add(shared.downloaded()),
            total,
            speed as f64,
            View {
                segments: segments(&sizes, i, &here),
                connections,
                server: None,
                address: Some(s.url.clone()),
                growing: shared.growing(),
            },
        );
        if report.stopped() && !cancelled {
            cancelled = true;
            token.cancel();
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let ended = engine.handle.block_on(task);
    for note in shared.take_notes() {
        report.note(format!("Format {}: {note}", s.format_id));
    }
    if let Some(part) = shared.kept() {
        current.kept.lock().unwrap().push(part);
    }
    // The stream's pieces no longer grow (joined, stopped or failed): nothing to Preview of it.
    {
        let sizes = sizes(plan, known);
        let (before, total) = sums(&sizes, i);
        report.progress(
            before.saturating_add(shared.downloaded()),
            total,
            0.0,
            View {
                segments: segments(&sizes, i, &shared.segments(known[i].unwrap_or(0))),
                connections: Vec::new(),
                server: None,
                address: Some(s.url.clone()),
                growing: None,
            },
        );
    }
    *current.pieces.lock().unwrap() = None;
    current.busy.store(false, Ordering::Release);
    match ended {
        Ok(crate::pieces::Ended::Done(size)) => {
            known[i] = Some(size);
            // Pieces gone for good (#3285) or holding no media (#3146) were skipped, as yt-dlp
            // skips a piece it can't get: never silently.
            let missing = shared.missing().len();
            let joined = match missing {
                0 => format!("{n} pieces"),
                m => format!(
                    "{} of {n} pieces ({m} gone for good or holding no media, skipped)",
                    n - m
                ),
            };
            report.note(format!(
                "Format {}: {joined} joined into {}",
                s.format_id,
                s.path.display()
            ));
            Fetched::Done
        }
        Ok(crate::pieces::Ended::Stopped) => Fetched::Stopped,
        Ok(crate::pieces::Ended::Failed(e)) => Fetched::Failed(e),
        // Its first pieces refused both ways (#3370): yt-dlp's, as before 0.6.0.
        Ok(crate::pieces::Ended::Refused(e)) => Fetched::Helper(Helper::Refused(e)),
        Err(_) => Fetched::Failed("the pieces stopped on an internal error".into()),
    }
}

fn fresh(page: &Url, s: &Stream, opts: mdm_engine::Options) -> Download {
    Download::start(
        Request {
            url: page.clone(),
            headers: HeaderMap::new(),
            dest: Destination::File(s.path.clone()),
        },
        opts,
    )
}

/// Follow stream `i`'s engine download until it ends, reporting the whole choice's progress;
/// Stop cancels it. Its state at the end.
fn follow(
    plan: &Plan,
    i: usize,
    known: &mut [Option<u64>],
    current: &Current,
    report: &dyn Report,
) -> DlState {
    let mut seen = 0u64;
    let mut cancelled = false;
    loop {
        let Some(s) = current.dl.lock().unwrap().as_ref().map(Download::snapshot) else {
            return DlState::Failed;
        };
        let from = seen;
        for e in s.events.iter().filter(|e| e.seq > from) {
            seen = e.seq;
            report.note(e.text.clone());
        }
        if s.size.is_some() {
            known[i] = s.size;
        }
        let sizes = sizes(plan, known);
        let (before, total) = sums(&sizes, i);
        let speed: u64 = s.connections.iter().map(|c| c.speed).sum();
        report.progress(
            before.saturating_add(s.downloaded),
            total,
            speed as f64,
            View {
                segments: segments(&sizes, i, &s.segments),
                connections: s.connections.clone(),
                server: s.server.clone(),
                address: Some(plan.streams[i].url.clone()),
                growing: None,
            },
        );
        if matches!(
            s.state,
            DlState::Done | DlState::Failed | DlState::Cancelled
        ) {
            return s.state;
        }
        if report.stopped() && !cancelled {
            cancelled = true;
            current.cancel();
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn yt_dlp_names_each_stream_of_a_merge() {
        let out = Path::new("/v/Big Buck.mp4");
        assert_eq!(
            stream_path(out, "mp4", "399", "mp4"),
            Path::new("/v/Big Buck.f399.mp4")
        );
        assert_eq!(
            stream_path(out, "mp4", "251", "webm"),
            Path::new("/v/Big Buck.f251.webm")
        );
        // A stem with dots of its own keeps them.
        assert_eq!(
            stream_path(Path::new("/v/a.b.c.mkv"), "mkv", "hls-720p", "mp4"),
            Path::new("/v/a.b.c.fhls-720p.mp4")
        );
    }

    #[test]
    fn cookies_lose_their_attributes() {
        assert_eq!(
            cookie_header("a=1; Domain=.example.com; Path=/; Secure; Expires=1794448205; b=x=y")
                .as_deref(),
            Some("a=1; b=x=y")
        );
        assert_eq!(cookie_header("Domain=.x; Path=/"), None);
        assert_eq!(cookie_header(""), None);
    }

    /// #2204: the values Python's `http.cookies` quoted (TikTok's `tt_chain_token`) go as the
    /// site set them; its server answered the quoted one 403.
    #[test]
    fn cookies_quoted_by_python_go_as_they_were_set() {
        assert_eq!(
            cookie_header(
                r#"ttwid=1%7Cabc; Domain=.tiktok.com; Path=/; Secure; tt_chain_token="tUg/x+y=="; Domain=.tiktok.com; Path=/"#
            )
            .as_deref(),
            Some("ttwid=1%7Cabc; tt_chain_token=tUg/x+y==")
        );
        // Python's escapes inside the quotes: `\054` a comma, `\"` a quote.
        assert_eq!(python_unquoted(r#""a\054b\"c""#), r#"a,b"c"#);
        assert_eq!(python_unquoted(r#""""#), "");
        assert_eq!(python_unquoted("plain"), "plain");
        assert_eq!(python_unquoted("\""), "\"");
    }

    fn youtube() -> Value {
        json!({
            "id": "aqz-KE-bpKQ", "ext": "mp4", "format_id": "399+258",
            "filename": "/v/Big Buck.mp4", "is_live": false,
            "requested_formats": [
                {"format_id": "399", "ext": "mp4", "protocol": "https", "filesize": 124386876,
                 "url": "https://rr2---sn-a.googlevideo.com/videoplayback?itag=399",
                 "http_headers": {"User-Agent": "UA/1", "Accept": "*/*"},
                 "downloader_options": {"http_chunk_size": 10485760}},
                {"format_id": "258", "ext": "m4a", "protocol": "https", "filesize_approx": 30767602,
                 "url": "https://rr2---sn-a.googlevideo.com/videoplayback?itag=258",
                 "http_headers": {"User-Agent": "UA/1"},
                 "cookies": "SID=s; Domain=.googlevideo.com; Path=/"}
            ]
        })
    }

    #[test]
    fn huge_announced_sizes_saturate_the_total() {
        // A page can announce anything; two absurd formats must not overflow the sum.
        let v = json!({
            "id": "x", "ext": "mp4", "format_id": "1+2", "filename": "/v/x.mp4",
            "requested_formats": [
                {"format_id": "1", "ext": "mp4", "protocol": "https", "filesize": 1e30,
                 "url": "https://x.test/1"},
                {"format_id": "2", "ext": "m4a", "protocol": "https", "filesize": 1e30,
                 "url": "https://x.test/2"}
            ]
        });
        let p = plan(&v).unwrap();
        assert_eq!(p.total(), Some(u64::MAX));
    }

    /// #2980: streams whose site says no size, only a bitrate, have one from the start (the
    /// bitrate times the page's length, as the Download video window shows it), so the progress
    /// has a total before the second stream begins; without a bitrate or a length, none.
    #[test]
    fn a_stream_known_by_its_bitrate_has_a_size_from_the_start() {
        let v = json!({
            "id": "x", "ext": "mp4", "format_id": "1+2", "filename": "/v/x.mp4",
            "duration": 100.0,
            "requested_formats": [
                {"format_id": "1", "ext": "mp4", "protocol": "https", "tbr": 800.0,
                 "url": "https://x.test/1"},
                {"format_id": "2", "ext": "m4a", "protocol": "https", "abr": 128.0,
                 "vcodec": "none", "url": "https://x.test/2"}
            ]
        });
        let p = plan(&v).unwrap();
        assert_eq!(p.streams[0].size, Some(10_000_000));
        assert_eq!(p.streams[1].size, Some(1_600_000));
        assert!(!p.streams[0].exact);
        assert_eq!(p.total(), Some(11_600_000));
        // A stream with a picture that says only its sound's rate: no size from that.
        let mut muxed = v.clone();
        muxed["requested_formats"][1]["vcodec"] = json!("avc1");
        assert_eq!(
            plan(&muxed).unwrap().streams[1].size,
            None,
            "abr of a picture's stream"
        );
        let mut none = v.clone();
        none["duration"] = Value::Null;
        assert_eq!(plan(&none).unwrap().total(), None, "no length");
        let mut said = v;
        said["requested_formats"][0]["filesize"] = json!(123);
        assert_eq!(
            plan(&said).unwrap().streams[0].size,
            Some(123),
            "the site's size first"
        );
    }

    /// #2992 review: `abr` is the sound's rate alone, so only a format that is sound alone
    /// (`vcodec` "none") takes its size from it; one with picture and only `abr` gets none (it
    /// would be about a tenth of the real size), and `tbr` still counts for any format.
    #[test]
    fn only_sound_alone_takes_its_size_from_abr() {
        let one = |f: Value| {
            let mut v = json!({
                "id": "x", "ext": "mp4", "format_id": "1", "filename": "/v/x.mp4",
                "duration": 100.0, "protocol": "https", "url": "https://x.test/1"
            });
            v.as_object_mut()
                .unwrap()
                .extend(f.as_object().unwrap().clone());
            plan(&v).unwrap().streams[0].size
        };
        assert_eq!(
            one(json!({"abr": 128.0, "vcodec": "none"})),
            Some(1_600_000),
            "sound alone"
        );
        assert_eq!(
            one(json!({"abr": 128.0, "vcodec": "avc1.4d401f"})),
            None,
            "picture and sound, only abr"
        );
        assert_eq!(one(json!({"abr": 128.0})), None, "no vcodec, only abr");
        assert_eq!(
            one(json!({"tbr": 800.0, "abr": 128.0, "vcodec": "avc1.4d401f"})),
            Some(10_000_000),
            "tbr for a muxed format"
        );
    }

    /// #2992 review: a format taken again by its id (`stream_of`, the part server's way) gets no
    /// estimate, so its read-ahead hint rests only on a size the site gave.
    #[test]
    fn a_format_taken_again_has_no_estimate() {
        let v = json!({
            "id": "x", "ext": "mp4", "format_id": "1", "filename": "/v/x.mp4",
            "duration": 100.0, "protocol": "https", "tbr": 800.0, "url": "https://x.test/1"
        });
        assert_eq!(plan(&v).unwrap().streams[0].size, Some(10_000_000));
        let f = format_of(&v, "1").unwrap();
        assert_eq!(stream_of(f).unwrap().size, None);
    }

    /// #2992 review: the progress's sums saturate like `Plan::total` (an absurd length or size
    /// can't overflow them), and the segments' offsets with them.
    #[test]
    fn the_progress_sums_saturate() {
        let sizes = [Some(u64::MAX - 1), Some(5), None];
        assert_eq!(sums(&sizes, 2), (u64::MAX, None));
        assert_eq!(sums(&sizes[..2], 1), (u64::MAX - 1, Some(u64::MAX)));
        let now = [SegmentView {
            start: 0,
            cursor: 3,
            end: 10,
        }];
        let seg = segments(&[Some(u64::MAX - 1), Some(20)], 1, &now);
        assert_eq!(seg[1].start, u64::MAX - 1);
        assert_eq!(seg[1].end, u64::MAX);
    }

    #[test]
    fn a_merged_choice_is_its_streams_one_after_another() {
        let p = plan(&youtube()).unwrap();
        assert_eq!(p.output, Path::new("/v/Big Buck.mp4"));
        assert_eq!(p.streams.len(), 2);
        let (v, a) = (&p.streams[0], &p.streams[1]);
        assert_eq!(v.format_id, "399");
        assert_eq!(v.path, Path::new("/v/Big Buck.f399.mp4"));
        assert_eq!((v.size, v.exact), (Some(124386876), true));
        assert_eq!(
            v.kind,
            Kind::File {
                chunk: Some(10485760)
            }
        );
        assert!(v.headers.contains(&("User-Agent".into(), "UA/1".into())));
        assert_eq!(a.path, Path::new("/v/Big Buck.f258.m4a"));
        assert_eq!((a.size, a.exact), (Some(30767602), false));
        assert_eq!(a.kind, Kind::File { chunk: None });
        assert!(a.headers.contains(&("Cookie".into(), "SID=s".into())));
        assert_eq!(p.total(), Some(124386876 + 30767602));
        let again = stream_of(format_of(&youtube(), "258").unwrap()).unwrap();
        assert!(again.url.as_str().ends_with("itag=258"));
        assert!(again.headers.iter().any(|(k, _)| k == "Cookie"));
        assert!(format_of(&youtube(), "137").is_none());
    }

    #[test]
    fn a_choice_of_one_format_is_one_stream_at_the_file() {
        let one = json!({
            "format_id": "18", "ext": "mp4", "protocol": "https", "filename": "/v/Talk.mp4",
            "url": "https://upload.example/talk.mp4", "filesize": 1000
        });
        let p = plan(&one).unwrap();
        assert_eq!(p.streams.len(), 1);
        assert_eq!(p.streams[0].path, Path::new("/v/Talk.mp4"));
        assert_eq!(p.streams[0].kind, Kind::File { chunk: None });
        // No protocol said: the address's.
        let mut bare = one.clone();
        bare.as_object_mut().unwrap().remove("protocol");
        assert!(plan(&bare).is_ok());
    }

    /// #1655: each format's `available_at` (yt-dlp's, from the ad YouTube plays ahead of the
    /// video); the choice is served from the latest of its streams', as yt-dlp waits for it.
    #[test]
    fn a_choice_is_served_from_its_latest_streams_time() {
        let mut f = youtube();
        assert_eq!(
            plan(&f).unwrap().available_at(),
            None,
            "none given: no wait"
        );
        f["requested_formats"][0]["available_at"] = json!(1795296791);
        f["requested_formats"][1]["available_at"] = json!(1795296795.0);
        let p = plan(&f).unwrap();
        assert_eq!(p.streams[0].available_at, Some(1795296791));
        assert_eq!(p.streams[1].available_at, Some(1795296795));
        assert_eq!(p.available_at(), Some(1795296795));
        // A choice of one format: its own fields.
        let one = json!({"format_id": "18", "ext": "mp4", "protocol": "https",
            "filename": "/v/a.mp4", "url": "https://rr1---sn-a.googlevideo.com/videoplayback",
            "available_at": 1795296791});
        assert_eq!(plan(&one).unwrap().available_at(), Some(1795296791));
    }

    /// Counted from the second under way, as yt-dlp counts it: the wait never ends before `at`.
    #[test]
    fn the_wait_until_a_stream_is_served() {
        let at = |s: u64, ms: u64| UNIX_EPOCH + Duration::from_secs(s) + Duration::from_millis(ms);
        assert_eq!(until(None, at(100, 0)), None);
        assert_eq!(until(Some(100), at(100, 500)), None, "its time has come");
        assert_eq!(until(Some(90), at(100, 0)), None, "long past");
        assert_eq!(until(Some(105), at(100, 0)), Some(Duration::from_secs(5)));
        assert_eq!(until(Some(105), at(100, 999)), Some(Duration::from_secs(5)));
        // Stop ends a wait at once; no time given, nothing is waited for or said.
        let said = std::cell::RefCell::new(Vec::new());
        let far = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 3600;
        let begun = Instant::now();
        assert!(wait_until(
            Some(far),
            &|n| said.borrow_mut().push(n),
            &|| true
        ));
        assert!(begun.elapsed() < Duration::from_secs(5));
        assert!(
            said.borrow()[0].starts_with("Waiting 3"),
            "{:?}",
            said.borrow()
        );
        assert!(!wait_until(None, &|n| said.borrow_mut().push(n), &|| false));
        assert_eq!(said.borrow().len(), 1);
    }

    /// #3285: a site rule's headers reach a stream's playlist on the host it names, as they
    /// reach its pieces: the rule's Referer is sent in place of the page's the stream came
    /// with, which is still what goes out when no rule names the host.
    #[test]
    fn a_site_rules_headers_reach_the_playlist_of_its_host() {
        use mdm_ipc::siterules::SiteRule;
        let _rules = crate::proc::GLOBAL_PROXY
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let url = Url::parse(&lab.url("/hls/720p/index.m3u8")).unwrap();
        let rule = SiteRule {
            site: format!("127.0.0.1:{}", url.port().expect("the lab's port")),
            headers: vec![("Referer".into(), "https://allowed.test/".into())],
            ..SiteRule::default()
        };
        let s = Stream {
            format_id: "hls-720p".into(),
            path: PathBuf::from("v.mp4"),
            size: None,
            exact: false,
            url,
            headers: vec![("Referer".into(), "https://page.test/watch".into())],
            kind: Kind::Hls {
                extra: None,
                extra_key: None,
            },
            available_at: None,
        };
        let opts = mdm_engine::Options::default();
        for rules in [vec![], vec![rule]] {
            crate::proc::set_site_rules(&rules);
            let got = rt.block_on(list_pieces(&s, &opts)).map(|(p, _)| p.len());
            crate::proc::set_site_rules(&[]);
            assert!(matches!(got, Ok(3)));
        }
        let sent: Vec<_> = lab
            .log()
            .into_iter()
            .filter(|e| e.path == "/hls/720p/index.m3u8")
            .map(|e| e.referer)
            .collect();
        assert_eq!(
            sent,
            [
                Some("https://page.test/watch".to_owned()),
                Some("https://allowed.test/".to_owned())
            ]
        );
    }

    /// A site rule's headers and User-Agent are for the host it names: a playlist whose address
    /// redirects to another host is asked there with the stream's own, on MDM's own connection
    /// and on the browser-like one.
    #[test]
    fn a_site_rules_headers_stay_on_the_playlists_host_through_a_redirect() {
        use mdm_ipc::siterules::SiteRule;
        let _rules = crate::proc::GLOBAL_PROXY
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let ways: &[&str] = if browserlike::AVAILABLE {
            &["", "?refuse_programs=403"]
        } else {
            &[""]
        };
        for check in ways {
            let start = || {
                rt.block_on(mdm_labserver::LabServer::start(Default::default()))
                    .unwrap()
            };
            let (from, to) = (start(), start());
            let there = to.url(&format!("/hls/720p/index.m3u8{check}"));
            let url = Url::parse_with_params(&from.url("/jump"), [("to", there)]).unwrap();
            crate::proc::set_site_rules(&[SiteRule {
                site: format!("127.0.0.1:{}", url.port().expect("the lab's port")),
                user_agent: "Rule/1".into(),
                headers: vec![("X-From".into(), "1".into())],
                ..SiteRule::default()
            }]);
            let s = Stream {
                format_id: "hls-720p".into(),
                path: PathBuf::from("v.mp4"),
                size: None,
                exact: false,
                url,
                headers: vec![("User-Agent".into(), "Stream/1".into())],
                kind: Kind::Hls {
                    extra: None,
                    extra_key: None,
                },
                available_at: None,
            };
            let got = rt
                .block_on(list_pieces(&s, &mdm_engine::Options::default()))
                .map(|(p, browser)| (p.len(), browser.is_some()));
            crate::proc::set_site_rules(&[]);
            assert!(
                matches!(got, Ok((3, browser)) if browser != check.is_empty()),
                "{check:?}"
            );
            rt.block_on(from.settled());
            rt.block_on(to.settled());
            let sent = |lab: &mdm_labserver::LabServer, path: &str| -> Vec<_> {
                lab.log()
                    .into_iter()
                    .filter(|e| e.path == path)
                    .map(|e| (e.user_agent.unwrap_or_default(), e.x_headers))
                    .collect()
            };
            // Once on each connection it was asked on.
            let times = if check.is_empty() { 1 } else { 2 };
            let ruled = (
                "Rule/1".to_owned(),
                vec![("x-from".to_owned(), "1".to_owned())],
            );
            assert_eq!(sent(&from, "/jump"), vec![ruled; times], "{check:?}");
            let plain = ("Stream/1".to_owned(), Vec::<(String, String)>::new());
            assert_eq!(
                sent(&to, "/hls/720p/index.m3u8"),
                vec![plain; times],
                "{check:?}"
            );
        }
    }

    /// A site rule's headers for a playlist, its key and its pieces through redirects, on both
    /// connections: its Cookie and Authorization follow the rule the engine has for a download's
    /// (`mdm_engine::ruleheaders::for_connection`), its other headers go to every address.
    #[test]
    fn a_site_rules_headers_by_the_kind_of_connection() {
        use mdm_ipc::siterules::SiteRule;
        use mdm_labserver::{Config, LabServer};
        let _rules = crate::proc::GLOBAL_PROXY
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let ways: &[bool] = if browserlike::AVAILABLE {
            &[false, true]
        } else {
            &[false]
        };
        // The servers on the way (true: HTTPS), and whether each is sent the Cookie and the
        // Authorization.
        let cases: [(&[bool], &[bool]); 4] = [
            (&[false, false], &[true, true]),
            (&[true, true], &[true, true]),
            (&[true, false], &[true, false]),
            (&[false, true, false], &[true, true, false]),
        ];
        for as_browser in ways {
            for (servers, credentials) in cases {
                let what = format!("https {servers:?}, as a browser {as_browser}");
                let labs: Vec<LabServer> = servers
                    .iter()
                    .map(|tls| {
                        let config = Config {
                            tls: *tls,
                            ..Config::default()
                        };
                        rt.block_on(LabServer::start(config)).unwrap()
                    })
                    .collect();
                // `path` on the last server, through all those before it.
                let through = |path: &str| {
                    let (last, before) = labs.split_last().unwrap();
                    let mut url = Url::parse(&last.url(path)).unwrap();
                    for lab in before.iter().rev() {
                        url = Url::parse_with_params(&lab.url("/jump"), [("to", url.as_str())])
                            .unwrap();
                    }
                    url
                };
                let opts = mdm_engine::Options {
                    extra_roots: labs.iter().filter_map(LabServer::ca_der).collect(),
                    ..Default::default()
                };
                // The test servers' names, over HTTP and HTTPS.
                let rule = |site: &str| SiteRule {
                    site: site.into(),
                    user_agent: "Rule/1".into(),
                    headers: vec![
                        ("Cookie".into(), "rule=1".into()),
                        ("Authorization".into(), "Bearer rule".into()),
                        ("Referer".into(), "https://rule.test/".into()),
                        ("X-Rule".into(), "1".into()),
                    ],
                    ..SiteRule::default()
                };
                crate::proc::set_site_rules(&[rule("127.0.0.1"), rule("localhost")]);
                let refuse = if *as_browser {
                    "?refuse_programs=403"
                } else {
                    ""
                };
                let s = Stream {
                    format_id: "hls-720p".into(),
                    path: PathBuf::from("v.mp4"),
                    size: None,
                    exact: false,
                    url: through(&format!("/hls/720p/enc.m3u8{refuse}")),
                    headers: Vec::new(),
                    kind: Kind::Hls {
                        extra: None,
                        extra_key: None,
                    },
                    available_at: None,
                };
                let dir = tempfile::tempdir().unwrap();
                let shared = Arc::new(crate::pieces::Shared::default());
                let ended = rt.block_on(async {
                    let Ok((mut pieces, browser)) = list_pieces(&s, &opts).await else {
                        return None;
                    };
                    assert_eq!(browser.is_some(), *as_browser, "{what}");
                    for p in &mut pieces {
                        p.url = through(p.url.path());
                        let key = p.key.as_mut().expect("an encrypted piece");
                        key.uri = through(key.uri.path());
                    }
                    let ended = crate::pieces::download(
                        pieces,
                        crate::pieces::Target::Join(dir.path().join("v.ts"), "test".into()),
                        HeaderMap::new(),
                        opts.clone(),
                        Arc::new(mdm_engine::limiter::Limiter::new(None)),
                        CancellationToken::new(),
                        shared.clone(),
                        Arc::new(|| Err("listed once".to_owned())),
                        browser,
                    )
                    .await;
                    Some(ended)
                });
                crate::proc::set_site_rules(&[]);
                assert!(
                    matches!(ended, Some(crate::pieces::Ended::Done(_))),
                    "{what}: {ended:?} {:?}",
                    shared.take_notes()
                );
                // The playlist (on each connection), the key and the three pieces.
                let asked = if *as_browser { 6 } else { 5 };
                for (i, (lab, credentials)) in labs.iter().zip(credentials).enumerate() {
                    rt.block_on(lab.settled());
                    let log = lab.log();
                    assert_eq!(log.len(), asked, "{what}, server {i}: {log:?}");
                    for e in log {
                        let sent = (
                            e.cookie.as_deref(),
                            e.authorization.is_some(),
                            e.user_agent.as_deref(),
                            e.referer.as_deref(),
                            e.x_headers.len(),
                        );
                        let want = (
                            credentials.then_some("rule=1"),
                            *credentials,
                            Some("Rule/1"),
                            Some("https://rule.test/"),
                            1,
                        );
                        assert_eq!(sent, want, "{what}, server {i}: {}", e.path);
                    }
                }
            }
        }
    }

    /// #3370: a playlist refused to MDM's own connection with a plain 403 (no Cloudflare header
    /// to tell a bot check by) is asked the way a browser connects, and its pieces go on that
    /// connection; refused that way too, the stream is yt-dlp's. A playlist that isn't there
    /// (404) is no bot check: it fails as before.
    #[test]
    fn a_playlist_a_bot_check_refuses_is_asked_as_a_browser_then_left_to_yt_dlp() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let lab = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let opts = mdm_engine::Options::default();
        let list = |path: &str| {
            let s = Stream {
                format_id: "hls-720p".into(),
                path: PathBuf::from("v.mp4"),
                size: None,
                exact: false,
                url: Url::parse(&lab.url(path)).unwrap(),
                headers: Vec::new(),
                kind: Kind::Hls {
                    extra: None,
                    extra_key: None,
                },
                available_at: None,
            };
            match rt.block_on(list_pieces(&s, &opts)) {
                Ok((pieces, browser)) => {
                    format!(
                        "{} pieces, browser-like {}",
                        pieces.len(),
                        browser.is_some()
                    )
                }
                Err(Unlisted::Helper(h)) => format!("yt-dlp's: {h:?}"),
                Err(Unlisted::Failed(e)) => format!("failed: {e}"),
            }
        };
        let got = list("/hls/720p/index.m3u8?refuse_programs=403");
        if browserlike::AVAILABLE {
            assert_eq!(got, "3 pieces, browser-like true");
        } else {
            assert!(got.starts_with("yt-dlp's: Refused("), "{got}");
        }
        let got = list("/hls/720p/index.m3u8?refuse=403");
        assert!(
            got.starts_with("yt-dlp's: Refused(\"the playlist: the server answered 403 Forbidden"),
            "{got}"
        );
        // The lab's refusal kept to one client's address (the Linux test machine's yt-dlp is let
        // through): MDM's, here 127.0.0.1, is refused only when it is that address.
        let got = list("/hls/720p/index.m3u8?refuse=403&refuse_from=127.0.0.1");
        assert!(got.starts_with("yt-dlp's: Refused("), "{got}");
        assert_eq!(
            list("/hls/720p/index.m3u8?refuse=403&refuse_from=127.0.0.2"),
            "3 pieces, browser-like false"
        );
        assert_eq!(
            list("/hls/720p/gone.m3u8"),
            "failed: the playlist: the server answered 404 Not Found"
        );
        assert_eq!(list("/hls/720p/index.m3u8"), "3 pieces, browser-like false");
    }

    #[test]
    fn what_stays_with_yt_dlp() {
        let with = |key: &str, v: Value| {
            let mut f = youtube();
            f["requested_formats"][1][key] = v;
            plan(&f)
        };
        assert_eq!(
            with("protocol", json!("http_dash_segments")),
            Err(Helper::Pieces("http_dash_segments".into())),
            "DASH without its pieces listed"
        );
        assert_eq!(
            with("fragments", json!([{"url": "a"}])),
            Err(Helper::Pieces("https".into()))
        );
        assert_eq!(
            with("protocol", json!("f4m")),
            Err(Helper::Pieces("f4m".into()))
        );
        let mut aes = youtube();
        aes["requested_formats"][1]["protocol"] = json!("m3u8_native");
        aes["requested_formats"][1]["hls_aes"] = json!({"key": "00"});
        assert_eq!(plan(&aes), Err(Helper::Pieces("m3u8_native".into())));
        assert_eq!(
            with("protocol", json!("rtmp")),
            Err(Helper::Protocol("rtmp".into()))
        );
        assert_eq!(with("has_drm", json!(true)), Err(Helper::Protected));
        assert_eq!(with("url", json!("ftp://x/y")), Err(Helper::NoAddress));
        let mut live = youtube();
        live["is_live"] = json!(true);
        assert_eq!(plan(&live), Err(Helper::Live));
        let mut live = youtube();
        live["live_status"] = json!("is_live");
        assert_eq!(plan(&live), Err(Helper::Live));
        let mut unnamed = youtube();
        unnamed.as_object_mut().unwrap().remove("filename");
        assert_eq!(plan(&unnamed), Err(Helper::NoAddress));
    }

    /// #769: HLS and DASH streams are the engine's, in pieces.
    #[test]
    fn streams_in_pieces_are_the_engines() {
        let mut f = youtube();
        f["requested_formats"][0]["protocol"] = json!("m3u8_native");
        f["requested_formats"][0]["url"] = json!("https://cdn.example/v/index.m3u8");
        f["requested_formats"][0]["extra_param_to_segment_url"] = json!("tok=1");
        f["requested_formats"][1]["protocol"] = json!("http_dash_segments");
        f["requested_formats"][1]["fragment_base_url"] = json!("https://cdn.example/a/");
        f["requested_formats"][1]["fragments"] = json!([{"path": "init.mp4"}, {"path": "s1.m4s"}]);
        f["requested_formats"][1]
            .as_object_mut()
            .unwrap()
            .remove("url");
        let p = plan(&f).unwrap();
        assert_eq!(
            p.streams[0].kind,
            Kind::Hls {
                extra: Some("tok=1".into()),
                extra_key: None
            }
        );
        let Kind::Dash(pieces) = &p.streams[1].kind else {
            panic!("{:?}", p.streams[1].kind)
        };
        assert_eq!(pieces.len(), 2);
        assert_eq!(p.streams[1].url.as_str(), "https://cdn.example/a/init.mp4");
    }

    #[test]
    fn the_segment_map_runs_through_every_stream() {
        let sizes = [Some(100), Some(50)];
        // The video under way, half of its first half in.
        let now = [
            SegmentView {
                start: 0,
                cursor: 25,
                end: 50,
            },
            SegmentView {
                start: 50,
                cursor: 60,
                end: 100,
            },
        ];
        let map = segments(&sizes, 0, &now);
        assert_eq!(map.len(), 3);
        assert_eq!(
            map[2],
            SegmentView {
                start: 100,
                cursor: 100,
                end: 150
            }
        );
        // The sound under way: the video whole before it.
        let map = segments(&sizes, 1, &now[..1]);
        assert_eq!(
            map[0],
            SegmentView {
                start: 0,
                cursor: 100,
                end: 100
            }
        );
        assert_eq!(
            map[1],
            SegmentView {
                start: 100,
                cursor: 125,
                end: 150
            }
        );
    }
}
