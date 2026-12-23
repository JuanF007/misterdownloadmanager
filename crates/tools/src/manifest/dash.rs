//! A DASH stream's static manifest (`.mpd`) read the way yt-dlp's generic extractor reads it,
//! for the browser's quality menu (`crates/app/src/videolookup.rs`): the qualities, codecs,
//! sizes and subtitles `yt-dlp -J` lists for the stream, without spawning Python.
//!
//! Only an optimisation: it takes only what it reads exactly as yt-dlp does (`_parse_mpd_periods`,
//! then `YoutubeDL.process_video_result`'s order and IDs): a static (`type` not `dynamic`),
//! single-`<Period>`, DRM-free MPD whose every video representation has its height and either
//! segments yt-dlp can list (`<SegmentTemplate media="…">`, `<SegmentList>` with
//! `<SegmentURL media="…">`) or an explicit `yt:contentLength` on its `<BaseURL>` (an unfragmented
//! file without one is left to yt-dlp, so `videodlg::server_sizes` can ask its size). Anything
//! else, anything yt-dlp raises an error on (a segment template it can't fill, a timeline
//! attribute Python's `int()` refuses), more fragments than yt-dlp should be asked to make, or any
//! doubt, is None: yt-dlp looks the stream up as before.
//!
//! The XML is read as strictly as expat, yt-dlp's parser, reads it: a document expat refuses is
//! no manifest to yt-dlp, so it is none here either.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use url::Url;

use super::{Doubt, MAX_ATTRIBUTE_LINE, MAX_ATTRIBUTES, codecs, py_float, title_of, unique_ids};
use crate::resolve::{Format, Video, language_code, picture_rank, sound_rank, unnamed_tracks};

const MAX_ELEMENTS: usize = 10_000;
const MAX_DEPTH: usize = 32;
const MAX_FORMATS: usize = 200;
/// The most fragments yt-dlp may be asked to make for one representation, and for all of them:
/// it makes a dict for each, and one `<S r="…">` can ask for billions. More is left to it.
const MAX_FRAGMENTS: u64 = 100_000;
const MAX_ALL_FRAGMENTS: u64 = 1_000_000;
/// The most template text (`media` and `initialization`, each with its representation's ID put
/// in) read for one manifest: a real one uses a few kilobytes.
const MAX_TEMPLATE_BYTES: usize = 4 * 1024 * 1024;
/// The longest `<BaseURL>` read: a real one is an address.
const MAX_BASE_URL: usize = 8 * 1024;

const YT_NS: &str = "http://youtube.com/yt/2012/10/10";
const SCTE214_NS: &str = "urn:scte:dash:scte214-extensions";
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
const XMLNS_NS: &str = "http://www.w3.org/2000/xmlns/";

/// The reader of static DASH manifests ([`Dash::parse`]).
#[derive(Debug)]
pub struct Dash;

impl Dash {
    /// Parse a static single-period MPD manifest `text` fetched from `url` (after any redirect).
    /// Returns `None` for dynamic manifests, multi-period manifests, DRM, or anything MDM is not
    /// proven to read identically to `yt-dlp -J`.
    pub fn parse(text: &str, url: &Url) -> Option<Video> {
        let doc = parse_xml(text)?;
        if !doc.local.eq_ignore_ascii_case("MPD") || doc.attr("type") == Some("dynamic") {
            return None;
        }
        let mpd_ns = doc.ns.as_deref();
        let title = title_of(url)?;
        let mpd_dir = mpd_dir(url);

        let periods: Vec<&Node> = doc.children_named("Period", mpd_ns).collect();
        if periods.len() != 1 {
            return None;
        }
        let period = periods[0];
        // `parse_duration(Period@duration) or parse_duration(MPD@mediaPresentationDuration)`.
        let mut period_secs = match iso_seconds(period.attr("duration")) {
            Dur::Known(s) if s > 0.0 => Dur::Known(s),
            Dur::Unknown => Dur::Unknown,
            _ => iso_seconds(doc.attr("mediaPresentationDuration")),
        };
        let period_ms = ms_info(period, mpd_ns, MsInfo::default()).ok()?;
        let doc_base = first_base(&doc, mpd_ns).ok()?;
        let period_base = first_base(period, mpd_ns).ok()?;

        let mut budget = Budget::default();
        let mut formats: Vec<DashFmt> = Vec::new();
        let mut subtitles: Vec<String> = Vec::new();
        let mut subtitles_seen: HashSet<&str> = HashSet::new();
        let mut seen_keys: HashMap<DedupKey, Vec<String>> = HashMap::new();

        for adaptation in period.children_named("AdaptationSet", mpd_ns) {
            if has_drm(adaptation, mpd_ns)
                || adaptation
                    .attr_ns(SCTE214_NS, "supplementalCodecs")
                    .is_some()
            {
                return None;
            }
            let adaptation_ms = ms_info(adaptation, mpd_ns, period_ms).ok()?;
            let adaptation_base = first_base(adaptation, mpd_ns).ok()?;

            for repr in adaptation.children_named("Representation", mpd_ns) {
                if has_drm(repr, mpd_ns) || repr.attr_ns(SCTE214_NS, "supplementalCodecs").is_some()
                {
                    return None;
                }

                let mut attrs: HashMap<&str, &str> = HashMap::new();
                for (k, v) in adaptation.attrs.iter().chain(repr.attrs.iter()) {
                    if k.ns.is_none() {
                        attrs.insert(k.local.as_str(), v.as_str());
                    }
                }

                let mime_type = *attrs.get("mimeType")?;
                let raw_content_type = attrs
                    .get("contentType")
                    .copied()
                    .unwrap_or_else(|| mime_type.split('/').next().unwrap_or(""));

                if mime_type == "application/x-rawcc" {
                    return None;
                }

                let ext = mimetype2ext(mime_type);
                // yt-dlp's sorter fills an empty one from the address (`mpd`): not mirrored.
                if ext.is_empty() {
                    return None;
                }
                let codec_str = attrs.get("codecs").copied().unwrap_or("");
                let parsed_codecs = if raw_content_type == "text" {
                    Ok(None)
                } else {
                    codecs((!codec_str.is_empty()).then_some(codec_str))
                };

                let content_type = match raw_content_type {
                    "video" | "audio" | "text" => raw_content_type,
                    _ if matches!(mime_type, "image/avif" | "image/jpeg") => return None,
                    _ => match &parsed_codecs {
                        Ok(Some((v, _))) if v != "none" => "video",
                        Ok(Some((_, a))) if a != "none" => "audio",
                        // `wvtt` / `stpp` alone are subtitles; beside a picture or a sound,
                        // yt-dlp makes a format of it, with a subtitle codec not mirrored.
                        Err(Doubt) if subtitles_only(codec_str) => "text",
                        Err(Doubt) => return None,
                        _ if matches!(ext.as_str(), "tt" | "dfxp" | "ttml" | "xml" | "json") => {
                            "text"
                        }
                        _ => return None,
                    },
                };

                let raw_id = attrs.get("id").copied();
                if raw_id == Some("") {
                    return None;
                }
                let raw_lang = attrs.get("lang").copied();
                // yt-dlp keeps a language as written, spaces too (its answer's `language`):
                // MDM's codes have none.
                if raw_lang.is_some_and(|l| l.trim() != l) {
                    return None;
                }
                let bandwidth = int_attr(attrs.get("bandwidth").copied()).ok()?;

                // yt-dlp reads every representation's segments, subtitles' too, and raises on
                // what it can't (`extract_multisegment_info`, then its fragments).
                let repr_ms = ms_info(repr, mpd_ns, adaptation_ms).ok()?;
                let made = fragments(&repr_ms, raw_id, bandwidth, period_secs, &mut budget).ok()?;
                // `if not period_duration:` the fragments' total length stands for it.
                if let Some(made) = made
                    && (period_secs == Dur::Absent || period_secs == Dur::Known(0.0))
                {
                    period_secs = made.seconds.map_or(Dur::Absent, Dur::Known);
                }

                if content_type == "text" {
                    let code = raw_lang.filter(|l| !l.is_empty()).unwrap_or("und");
                    if subtitles_seen.insert(code) {
                        subtitles.push(code.to_owned());
                    }
                    continue;
                }

                let (vcodec, acodec) = match parsed_codecs {
                    Ok(Some((v, a))) => (Some(v), Some(a)),
                    Ok(None) => (None, None),
                    Err(Doubt) => return None,
                };

                let filesize = int_attr(
                    repr.children_named("BaseURL", mpd_ns)
                        .next()
                        .and_then(|el| el.attr_ns(YT_NS, "contentLength")),
                )
                .ok()?
                .filter(|&n| n > 0);

                let repr_base = first_base(repr, mpd_ns).ok()?;
                let base = base_url([repr_base, adaptation_base, period_base, doc_base]);
                // Segmented representations get `protocol = "http_dash_segments"`.
                // Unfragmented `<BaseURL>` representations without `yt:contentLength` get `url`
                // probed by `videodlg::server_sizes`; leave those to yt-dlp for exact size parity.
                let proto = match made {
                    Some(_) => Proto::Dash,
                    None if filesize.is_none() => return None,
                    None => unfragmented_proto(url.scheme(), &mpd_dir, &base)?,
                };

                let width = u32_attr(attrs.get("width").copied()).ok()?;
                let height = u32_attr(attrs.get("height").copied()).ok()?;
                // A 0 is kept for sorting (yt-dlp sorts it above none) and shown as none, as
                // `resolve::parse` reads yt-dlp's.
                let fps = int_attr(attrs.get("frameRate").copied())
                    .ok()?
                    .map(|f| f as f64);
                // yt-dlp's sorter makes a 0 bitrate none (`_fill_sorting_fields`), in its answer
                // too.
                let tbr = bandwidth.filter(|&b| b > 0).map(|b| b as f64 / 1000.0);
                let asr = int_attr(attrs.get("audioSamplingRate").copied()).ok()?;

                let language = raw_lang
                    .filter(|l| !matches!(*l, "mul" | "und" | "zxx" | "mis"))
                    .and_then(language_code);
                if let Some(l) = raw_lang
                    && !l.is_empty()
                    && !matches!(l, "mul" | "und" | "zxx" | "mis")
                    && language.is_none()
                {
                    return None;
                }

                let raw_id = raw_id.unwrap_or(content_type).to_owned();
                let fmt = DashFmt {
                    id: sanitize_id(&raw_id),
                    raw_id,
                    ext,
                    width,
                    height,
                    fps,
                    vcodec,
                    acodec,
                    tbr,
                    filesize,
                    asr,
                    proto,
                    language,
                };

                if fmt.video() && fmt.height.is_none() {
                    return None;
                }

                // `_merge_mpd_periods` merges formats sharing all fields except format_id/fragments,
                // their BaseURL included. Reject duplicates here rather than approximating its
                // merge logic, and formats alike whose addresses yt-dlp may resolve to one
                // (`urljoin` drops `.` and `..` segments).
                let bases = seen_keys.entry(DedupKey::of(&fmt)).or_default();
                if bases.iter().any(|b| *b == base || dot_segments(b))
                    || (!bases.is_empty() && dot_segments(&base))
                {
                    return None;
                }
                bases.push(base);

                formats.push(fmt);
                if formats.len() > MAX_FORMATS {
                    return None;
                }
            }
        }

        if formats.is_empty() {
            return None;
        }

        // yt-dlp sorts by the IDs as the manifest writes them, then makes them selector-safe
        // and unique (`process_video_result`).
        let mut sorted = formats;
        sorted.sort_by(worse_first);
        let id_exts: Vec<(&str, &str)> = sorted
            .iter()
            .map(|f| (f.id.as_str(), f.ext.as_str()))
            .collect();
        let ids = unique_ids(&id_exts);

        let out_formats: Vec<Format> = sorted
            .iter()
            .zip(ids)
            .map(|(f, id)| Format {
                id,
                ext: f.ext.clone(),
                height: f.height,
                width: f.width,
                fps: f.fps.filter(|x| *x > 0.0),
                video: f.video(),
                audio: f.audio(),
                size: f.filesize,
                approx: f.filesize.is_none(),
                tbr: f.tbr,
                hls: false,
                vcodec: f.vcodec.clone(),
                acodec: f.acodec.clone(),
                language: f.language.clone(),
                ..Default::default()
            })
            .collect();

        let (picked, language) = default_pick(&out_formats)?;

        Some(Video {
            title,
            duration: None,
            formats: out_formats,
            subtitles: unnamed_tracks(subtitles),
            automatic: Vec::new(),
            language,
            direct: false,
            needs_js_runtime: false,
            page_titled: false,
            picked,
            thumbnail: false,
        })
    }
}

/// One format parsed from a DASH representation before sorting.
#[derive(Clone, Debug)]
struct DashFmt {
    /// The ID as yt-dlp sorts by it (the manifest's), and as it lists it (selector-safe).
    raw_id: String,
    id: String,
    ext: String,
    width: Option<u32>,
    height: Option<u32>,
    fps: Option<f64>,
    vcodec: Option<String>,
    acodec: Option<String>,
    tbr: Option<f64>,
    filesize: Option<u64>,
    asr: Option<u64>,
    proto: Proto,
    language: Option<String>,
}

impl DashFmt {
    fn video(&self) -> bool {
        self.vcodec.as_deref() != Some("none")
    }

    fn audio(&self) -> bool {
        self.acodec.as_deref() != Some("none")
    }
}

/// Transport protocol rank for yt-dlp's `FormatSorter` (`https` > `http` > `http_dash_segments`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Proto {
    Dash = 5,
    Http = 7,
    Https = 8,
}

#[derive(PartialEq, Eq, Hash)]
struct DedupKey {
    ext: String,
    width: Option<u32>,
    height: Option<u32>,
    fps_bits: Option<u64>,
    vcodec: Option<String>,
    acodec: Option<String>,
    tbr_bits: Option<u64>,
    filesize: Option<u64>,
    asr: Option<u64>,
    proto: Proto,
    language: Option<String>,
}

impl DedupKey {
    fn of(f: &DashFmt) -> Self {
        Self {
            ext: f.ext.clone(),
            width: f.width,
            height: f.height,
            fps_bits: f.fps.map(f64::to_bits),
            vcodec: f.vcodec.clone(),
            acodec: f.acodec.clone(),
            tbr_bits: f.tbr.map(f64::to_bits),
            filesize: f.filesize,
            asr: f.asr,
            proto: f.proto,
            language: f.language.clone(),
        }
    }
}

/// yt-dlp's default `bv*+ba/b` pick and top-level `language` derived from the worst-first sorted
/// format list. Returns `None` if a mixed-language combination produces a multi-language string
/// (`en+de`) that we don't model directly.
fn default_pick(formats: &[Format]) -> Option<(Vec<String>, Option<String>)> {
    let best_video = formats.iter().rev().find(|f| f.video);
    let best_audio = formats.iter().rev().find(|f| f.audio && !f.video);
    let chosen: Vec<&Format> = match (best_video, best_audio) {
        (Some(v), Some(a)) if !v.audio => vec![v, a],
        (Some(v), Some(_)) => vec![v],
        (Some(v), None) => {
            let best_muxed = formats.iter().rev().find(|f| f.video && f.audio);
            vec![best_muxed.unwrap_or(v)]
        }
        (None, Some(a)) => vec![a],
        (None, None) => formats.last().into_iter().collect(),
    };
    let mut langs: Vec<&str> = Vec::new();
    for f in &chosen {
        if let Some(l) = f.language.as_deref()
            && !langs.contains(&l)
        {
            langs.push(l);
        }
    }
    if langs.len() > 1 {
        return None;
    }
    let picked = chosen.into_iter().map(|f| f.id.clone()).collect();
    let language = langs.into_iter().next().map(str::to_owned);
    Some((picked, language))
}

/// yt-dlp's `FormatSorter` order for DASH formats, worst first.
fn worse_first(a: &DashFmt, b: &DashFmt) -> Ordering {
    let maybe_f64 = |x: Option<f64>, y: Option<f64>| match (x, y) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        (x, y) => x.is_some().cmp(&y.is_some()),
    };
    let maybe_u64 = |x: Option<u64>, y: Option<u64>| match (x, y) {
        (Some(x), Some(y)) => x.cmp(&y),
        (x, y) => x.is_some().cmp(&y.is_some()),
    };
    let res = |f: &DashFmt| {
        [f.width, f.height]
            .into_iter()
            .flatten()
            .filter(|v| *v > 0)
            .min()
            .unwrap_or(0)
    };
    // `vext` and `aext`: a type the order doesn't name ranks where the empty one does.
    let vext_rank = |f: &DashFmt| -> u8 {
        if !f.video() {
            return 0;
        }
        match f.ext.as_str() {
            "mp4" => 6,
            "mov" => 5,
            "webm" => 4,
            "flv" => 3,
            _ => 2,
        }
    };
    let aext_rank = |f: &DashFmt| -> u8 {
        if f.video() || !f.audio() {
            return 0;
        }
        match f.ext.as_str() {
            "m4a" => 8,
            "aac" => 7,
            "mp3" => 6,
            "ogg" => 5,
            "opus" => 4,
            "webm" | "weba" => 3,
            _ => 2,
        }
    };

    a.video()
        .cmp(&b.video())
        .then(res(a).cmp(&res(b)))
        .then(maybe_f64(a.fps, b.fps))
        .then(picture_rank(a.vcodec.as_deref()).cmp(&picture_rank(b.vcodec.as_deref())))
        .then(sound_rank(a.acodec.as_deref()).cmp(&sound_rank(b.acodec.as_deref())))
        .then(maybe_u64(a.filesize, b.filesize))
        .then(maybe_f64(a.tbr, b.tbr))
        .then(maybe_u64(a.asr, b.asr))
        .then(a.proto.cmp(&b.proto))
        .then(vext_rank(a).cmp(&vext_rank(b)))
        .then(aext_rank(a).cmp(&aext_rank(b)))
        .then(a.audio().cmp(&b.audio()))
        .then(a.raw_id.cmp(&b.raw_id))
}

/// Sanitize `format_id` like yt-dlp's `re.sub(r'[\s,/+\[\]()]', '_', format_id)`.
fn sanitize_id(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_whitespace() || matches!(c, ',' | '/' | '+' | '[' | ']' | '(' | ')') {
                '_'
            } else {
                c
            }
        })
        .collect()
}

/// Whether `codecs` names a subtitle codec (`stpp` or `wvtt`).
fn is_subtitle_codec(s: &str) -> bool {
    s.split(',').map(str::trim).any(|c| {
        let head = c.split('.').next().unwrap_or(c).to_ascii_lowercase();
        matches!(head.as_str(), "stpp" | "wvtt")
    })
}

/// Whether `codecs_str` names subtitle codecs (`stpp`, `wvtt`) and neither a picture nor a sound,
/// as yt-dlp's `parse_codecs` reads it: a representation yt-dlp lists as subtitles.
fn subtitles_only(codecs_str: &str) -> bool {
    let mut subtitles = false;
    for c in codecs_str
        .trim()
        .trim_matches(',')
        .split(',')
        .map(str::trim)
        .filter(|c| !c.is_empty())
    {
        match codecs(Some(c)) {
            Ok(None) => {}
            Err(Doubt) if is_subtitle_codec(c) => subtitles = true,
            _ => return false,
        }
    }
    subtitles
}

/// yt-dlp's `mimetype2ext` table (`yt_dlp/utils/_utils.py`).
fn mimetype2ext(mt: &str) -> String {
    let base = mt
        .split(';')
        .next()
        .unwrap_or(mt)
        .trim()
        .to_ascii_lowercase();
    let subtype = base.rsplit_once('/').map_or(base.as_str(), |(_, s)| s);
    let suffix = subtype.rsplit('+').next().unwrap_or(subtype);

    let lookup = |key: &str| -> Option<&'static str> {
        Some(match key {
            "3gpp" => "3gp",
            "mp2t" => "ts",
            "mp4" => "mp4",
            "mpeg" => "mpeg",
            "mpegurl" => "m3u8",
            "quicktime" => "mov",
            "webm" => "webm",
            "vp9" => "vp9",
            "video/ogg" => "ogv",
            "x-flv" => "flv",
            "x-m4v" => "m4v",
            "x-matroska" => "mkv",
            "x-mng" => "mng",
            "x-mp4-fragmented" => "mp4",
            "x-ms-asf" => "asf",
            "x-ms-wmv" => "wmv",
            "x-msvideo" => "avi",
            "vnd.dlna.mpeg-tts" => "mpeg",
            "dash+xml" => "mpd",
            "f4m+xml" | "hds+xml" => "f4m",
            "vnd.apple.mpegurl" | "x-mpegurl" => "m3u8",
            "vnd.ms-sstr+xml" => "ism",
            "audio/mp4" | "x-m4a" => "m4a",
            "audio/mpeg" => "mp3",
            "audio/webm" => "webm",
            "audio/x-matroska" => "mka",
            "audio/x-mpegurl" => "m3u",
            "aacp" | "x-aac" => "aac",
            "flac" | "x-flac" => "flac",
            "midi" => "mid",
            "ogg" => "ogg",
            "wav" | "wave" | "x-wav" => "wav",
            "x-realaudio" => "ra",
            "avif" => "avif",
            "bmp" | "x-ms-bmp" => "bmp",
            "gif" => "gif",
            "jpeg" => "jpg",
            "png" => "png",
            "svg+xml" => "svg",
            "tiff" => "tif",
            "vnd.wap.wbmp" => "wbmp",
            "webp" => "webp",
            "x-icon" => "ico",
            "x-jng" => "jng",
            "filmstrip+json" => "fs",
            "smptett+xml" => "tt",
            "ttaf+xml" => "dfxp",
            "ttml+xml" => "ttml",
            "x-ms-sami" => "sami",
            "x-subrip" | "x-srt" => "srt",
            "gzip" => "gz",
            "json" => "json",
            "xml" => "xml",
            "zip" => "zip",
            _ => return None,
        })
    };

    lookup(&base)
        .or_else(|| lookup(subtype))
        .or_else(|| lookup(suffix))
        .map(str::to_owned)
        .unwrap_or_else(|| subtype.replace('+', "."))
}

fn has_drm(el: &Node, mpd_ns: Option<&str>) -> bool {
    el.children_named("ContentProtection", mpd_ns)
        .next()
        .is_some()
}

/// Python's `int()` of a string: `Ok(None)` where it raises `ValueError`; Doubt for what it reads
/// and Rust doesn't (`_` between digits, other scripts' digits and spaces, past 64 bits).
fn py_int(s: &str) -> Result<Option<i64>, Doubt> {
    if !s.is_ascii() || s.contains('_') {
        return Err(Doubt);
    }
    let t = s.trim_matches(|c: char| {
        matches!(
            c,
            ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c' | '\x1c'..='\x1f'
        )
    });
    let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(None);
    }
    t.parse::<i64>().map(Some).map_err(|_| Doubt)
}

/// An attribute as yt-dlp's `int_or_none` reads it: None when Python's `int()` can't read it
/// either. Doubt for a negative number (no size, rate or count here is one) and for what Python
/// reads and Rust doesn't.
fn int_attr(v: Option<&str>) -> Result<Option<u64>, Doubt> {
    match v.map(py_int).transpose()?.flatten() {
        Some(n) if n < 0 => Err(Doubt),
        n => Ok(n.map(|n| n as u64)),
    }
}

fn u32_attr(v: Option<&str>) -> Result<Option<u32>, Doubt> {
    int_attr(v)?
        .map(|n| u32::try_from(n).map_err(|_| Doubt))
        .transpose()
}

/// yt-dlp's `mpd_base_url` in the generic extractor: the manifest's address without its query
/// and fragment, up to its last `/`.
fn mpd_dir(url: &Url) -> String {
    let mut u = url.clone();
    u.set_query(None);
    u.set_fragment(None);
    let s = u.as_str();
    s.rsplit_once('/').map_or(s, |(dir, _)| dir).to_owned()
}

/// The text of `el`'s first `<BaseURL>`, the one yt-dlp reads (none for an empty one, which it
/// skips). Doubt for one too long to be an address.
fn first_base<'a>(el: &'a Node, ns: Option<&'a str>) -> Result<Option<&'a str>, Doubt> {
    match el.children_named("BaseURL", ns).next() {
        Some(b) if b.text.len() > MAX_BASE_URL => Err(Doubt),
        Some(b) if !b.text.is_empty() => Ok(Some(b.text.as_str())),
        _ => Ok(None),
    }
}

/// yt-dlp's `base_url` of a representation: the `<BaseURL>` texts of the representation, its
/// adaptation set, period and manifest (`levels`, as written: spaces count), each put before the
/// last, until they make an absolute `http(s)://` address.
fn base_url(levels: [Option<&str>; 4]) -> String {
    let mut base = String::new();
    for text in levels.into_iter().flatten() {
        base.insert_str(0, text);
        if base.starts_with("http://") || base.starts_with("https://") {
            break;
        }
    }
    base
}

/// Whether yt-dlp joins `base` to the manifest's address with `urljoin` (it starts with `/`),
/// which resolves `.` and `..` segments: two such bases may then be one address.
fn dot_segments(base: &str) -> bool {
    base.starts_with('/')
        && base
            .split(['?', '#'])
            .next()
            .unwrap_or_default()
            .split('/')
            .any(|s| s == "." || s == "..")
}

/// yt-dlp's `determine_protocol` of an unfragmented representation at `base` (its BaseURLs
/// joined), the manifest's `scheme` and folder `mpd_dir`: the scheme of the address yt-dlp makes
/// of them. None when yt-dlp would take that address for a playlist (`.m3u8`, `.f4m`).
fn unfragmented_proto(scheme: &str, mpd_dir: &str, base: &str) -> Option<Proto> {
    let (scheme, full) = if base.starts_with("https://") {
        ("https", Cow::Borrowed(base))
    } else if base.starts_with("http://") {
        ("http", Cow::Borrowed(base))
    } else if base.starts_with('/') {
        // `urljoin(mpd_base_url, base)`: on the manifest's scheme.
        (scheme, Cow::Borrowed(base))
    } else {
        (scheme, Cow::Owned(format!("{mpd_dir}/{base}")))
    };
    // `determine_ext`: what follows the last dot before any `?`.
    if full.contains('.') {
        let guess = full
            .split('?')
            .next()
            .unwrap_or_default()
            .rsplit('.')
            .next()
            .unwrap_or_default();
        if matches!(guess.trim_end_matches('/'), "m3u8" | "f4m") {
            return None;
        }
    }
    match scheme {
        "https" => Some(Proto::Https),
        "http" => Some(Proto::Http),
        _ => None,
    }
}

/// A duration as yt-dlp's `parse_duration` reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Dur {
    Absent,
    Known(f64),
    /// In a form MDM doesn't mirror (yt-dlp reads many).
    Unknown,
}

/// `PnDTnHnMn.nS`, each part optional but `T`, the form DASH writes durations in; anything else
/// is [`Dur::Unknown`].
fn iso_seconds(v: Option<&str>) -> Dur {
    let Some(v) = v else { return Dur::Absent };
    let s = v.trim();
    if s.is_empty() {
        return Dur::Absent;
    }
    let digits = |n: &str| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit());
    let Some((days, time)) = s.strip_prefix('P').and_then(|r| r.split_once('T')) else {
        return Dur::Unknown;
    };
    let mut total = 0.0;
    if !days.is_empty() {
        match days.strip_suffix('D') {
            Some(d) if digits(d) => total += d.parse::<f64>().unwrap_or(f64::INFINITY) * 86_400.0,
            _ => return Dur::Unknown,
        }
    }
    let mut rest = time;
    for (unit, scale) in [('H', 3600.0), ('M', 60.0), ('S', 1.0)] {
        let Some(at) = rest.find(unit) else { continue };
        let n = &rest[..at];
        let ok = match n.split_once('.') {
            Some((whole, frac)) => unit == 'S' && digits(whole) && digits(frac),
            None => digits(n),
        };
        if !ok {
            return Dur::Unknown;
        }
        total += n.parse::<f64>().unwrap_or(f64::INFINITY) * scale;
        rest = &rest[at + 1..];
    }
    if !rest.is_empty() || !total.is_finite() {
        return Dur::Unknown;
    }
    Dur::Known(total)
}

/// yt-dlp's `ms_info` of an element (`extract_multisegment_info`), as far as it decides whether
/// yt-dlp lists fragments, how many, and whether it raises: inherited from the elements around.
#[derive(Clone, Copy)]
struct MsInfo<'a> {
    media: Option<&'a str>,
    initialization: Option<&'a str>,
    segment_urls: Option<u64>,
    timeline: Option<Timeline>,
    segment_duration: Option<f64>,
    timescale: i64,
}

impl Default for MsInfo<'_> {
    fn default() -> Self {
        MsInfo {
            media: None,
            initialization: None,
            segment_urls: None,
            timeline: None,
            segment_duration: None,
            timescale: 1,
        }
    }
}

/// A `<SegmentTimeline>`, counted.
#[derive(Clone, Copy)]
struct Timeline {
    /// The fragments a template makes of it (each `<S>`, then `r` more).
    fragments: u64,
    /// Their length, in the timescale's units.
    units: f64,
    /// The `<SegmentURL>`s yt-dlp takes for it (`r + 1` for each `<S>`), and their length.
    listed: u64,
    listed_units: f64,
}

/// `extract_multisegment_info(el, parent)`: Doubt wherever it raises (Python's `int()` and
/// `float()` of the attributes, a `<SegmentURL>` without `media`, an `<Initialization>` without
/// `sourceURL`).
fn ms_info<'a>(el: &'a Node, ns: Option<&'a str>, parent: MsInfo<'a>) -> Result<MsInfo<'a>, Doubt> {
    let mut ms = parent;
    if let Some(list) = el.children_named("SegmentList", ns).next() {
        common(list, ns, &mut ms)?;
        initialization(list, ns)?;
        let mut urls = 0u64;
        for u in list.children_named("SegmentURL", ns) {
            u.attr("media").ok_or(Doubt)?;
            urls += 1;
        }
        if urls > 0 {
            ms.segment_urls = Some(urls);
        }
    } else if let Some(template) = el.children_named("SegmentTemplate", ns).next() {
        common(template, ns, &mut ms)?;
        if let Some(media) = template.attr("media").filter(|m| !m.is_empty()) {
            ms.media = Some(media);
        }
        match template.attr("initialization").filter(|i| !i.is_empty()) {
            Some(init) => ms.initialization = Some(init),
            None => initialization(template, ns)?,
        }
    }
    Ok(ms)
}

/// `extract_common`: the timeline, `startNumber`, `timescale` and `duration`.
fn common<'a>(source: &'a Node, ns: Option<&'a str>, ms: &mut MsInfo<'a>) -> Result<(), Doubt> {
    let int = |v: &str| -> Result<i64, Doubt> { py_int(v)?.ok_or(Doubt) };
    if let Some(timeline) = source.children_named("SegmentTimeline", ns).next() {
        let mut t = Timeline {
            fragments: 0,
            units: 0.0,
            listed: 0,
            listed_units: 0.0,
        };
        let mut any = false;
        for s in timeline.children_named("S", ns) {
            any = true;
            let r = s.attr("r").map(int).transpose()?.unwrap_or(0);
            let d = int(s.attr("d").ok_or(Doubt)?)?;
            s.attr("t").map(int).transpose()?;
            // `r="-1"` (until the next) is one fragment of a template, none of a list.
            if !(-1..=MAX_FRAGMENTS as i64).contains(&r) {
                return Err(Doubt);
            }
            let made = 1 + r.max(0) as u64;
            let listed = (r + 1) as u64;
            t.fragments += made;
            t.units += made as f64 * d as f64;
            t.listed += listed;
            t.listed_units += listed as f64 * d as f64;
            if t.fragments > MAX_FRAGMENTS {
                return Err(Doubt);
            }
        }
        if any {
            ms.timeline = Some(t);
        }
    }
    if let Some(v) = source.attr("startNumber").filter(|v| !v.is_empty()) {
        int(v)?;
    }
    if let Some(v) = source.attr("timescale").filter(|v| !v.is_empty()) {
        ms.timescale = int(v)?;
    }
    if let Some(v) = source.attr("duration").filter(|v| !v.is_empty()) {
        ms.segment_duration = Some(py_float(v)?.ok_or(Doubt)?);
    }
    Ok(())
}

/// `extract_Initialization`: an `<Initialization>` without `sourceURL` raises.
fn initialization(source: &Node, ns: Option<&str>) -> Result<(), Doubt> {
    match source.children_named("Initialization", ns).next() {
        Some(i) if i.attr("sourceURL").is_none() => Err(Doubt),
        _ => Ok(()),
    }
}

/// What one manifest may cost to read.
#[derive(Default)]
struct Budget {
    template_bytes: usize,
    fragments: u64,
}

/// A representation's fragments, as yt-dlp makes them.
#[derive(Clone, Copy)]
struct Made {
    /// How many (the initialization's aside).
    count: u64,
    /// Their total length, in seconds, when yt-dlp can add them up (`try_get(…, float)`).
    seconds: Option<f64>,
}

/// What yt-dlp's fragment builder makes of a representation: `ms`, its segment information with
/// what it inherits; `id` and `bandwidth`, what its templates are filled with; `period`, the
/// period's length so far. None: an unfragmented file at its BaseURL. Doubt wherever Python
/// raises there (a key it lacks, a division by zero, a template `%` can't fill), or for more
/// fragments than [`MAX_FRAGMENTS`].
fn fragments(
    ms: &MsInfo,
    id: Option<&str>,
    bandwidth: Option<u64>,
    period: Dur,
    budget: &mut Budget,
) -> Result<Option<Made>, Doubt> {
    if let Some(init) = ms.initialization {
        // Only `$Bandwidth$` is filled in an initialization's template.
        let t = prepare_template(init, id, &["Bandwidth"], budget)?;
        fill(&t, &["Bandwidth"], bandwidth.is_some())?;
    }
    let scale = ms.timescale as f64;
    let made = match (ms.segment_urls, ms.media) {
        (None, None) => return Ok(None),
        (None, Some(media)) => {
            let t = prepare_template(media, id, &["Number", "Bandwidth", "Time"], budget)?;
            if ms.timescale <= 0 {
                return Err(Doubt);
            }
            match ms.timeline {
                None if t.contains("%(Number") => {
                    fill(&t, &["Number", "Bandwidth"], bandwidth.is_some())?;
                    Made {
                        count: numbered(ms, period)?,
                        // Their sum is only ever read for a period without a length, which
                        // makes none: an `int` 0, not a `float`.
                        seconds: None,
                    }
                }
                // `$Time$`, or nothing to number, without a timeline: `ms_info['s']` raises.
                None => return Err(Doubt),
                Some(timeline) => {
                    fill(&t, &["Time", "Bandwidth", "Number"], bandwidth.is_some())?;
                    Made {
                        count: timeline.fragments,
                        seconds: Some(timeline.units / scale),
                    }
                }
            }
        }
        (Some(urls), _) => match ms.timeline {
            Some(timeline) => {
                // One `<SegmentURL>` for each fragment of the timeline: too few raise.
                if ms.timescale <= 0 || timeline.listed > urls {
                    return Err(Doubt);
                }
                Made {
                    count: timeline.listed,
                    seconds: (timeline.listed > 0).then(|| timeline.listed_units / scale),
                }
            }
            None => {
                let each = match ms.segment_duration {
                    Some(_) if ms.timescale <= 0 => return Err(Doubt),
                    Some(d) => Some(d / scale).filter(|s| *s != 0.0),
                    None => None,
                };
                Made {
                    count: urls,
                    seconds: each.map(|s| s * urls as f64),
                }
            }
        },
    };
    budget.fragments = budget.fragments.saturating_add(made.count);
    if made.count > MAX_FRAGMENTS || budget.fragments > MAX_ALL_FRAGMENTS {
        return Err(Doubt);
    }
    Ok(Some(made))
}

/// The fragments of a `$Number$` template without a timeline: `ceil(period / (duration /
/// timescale))`, as yt-dlp's `float_or_none` works it out (a scale under 1 is its inverse,
/// truncated). Doubt without a segment duration (yt-dlp raises) or for a period's length MDM may
/// read otherwise; none for a period without one.
fn numbered(ms: &MsInfo, period: Dur) -> Result<u64, Doubt> {
    let duration = ms.segment_duration.ok_or(Doubt)?;
    let segment = duration / ms.timescale as f64;
    if !(segment > 0.0 && segment.is_finite()) {
        return Err(Doubt);
    }
    let period = match period {
        Dur::Absent => return Ok(0),
        Dur::Unknown => return Err(Doubt),
        Dur::Known(p) => p,
    };
    let count = if segment < 1.0 {
        let inverse = (1.0 / segment).trunc();
        if inverse >= 1e12 {
            return Err(Doubt);
        }
        period * inverse
    } else {
        period / segment
    };
    let count = count.ceil();
    if !(0.0..=MAX_FRAGMENTS as f64).contains(&count) {
        return Err(Doubt);
    }
    Ok(count as u64)
}

/// yt-dlp's `prepare_template`: the representation's ID put in, `%` outside `$…$` doubled, then
/// `$Name$` and `$Name%…$` of `names` made Python's `%(Name)d` and `%(Name)…`, and `$$` a `$`.
fn prepare_template(
    tmpl: &str,
    id: Option<&str>,
    names: &[&str],
    budget: &mut Budget,
) -> Result<String, Doubt> {
    let ids = id.map_or(0, |_| tmpl.matches("$RepresentationID$").count());
    let size = tmpl
        .len()
        .saturating_add(ids.saturating_mul(id.map_or(0, str::len)));
    budget.template_bytes = budget.template_bytes.saturating_add(size);
    if budget.template_bytes > MAX_TEMPLATE_BYTES {
        return Err(Doubt);
    }
    let tmpl = match id {
        Some(id) => tmpl.replace("$RepresentationID$", id),
        None => tmpl.to_owned(),
    };
    let mut escaped = String::with_capacity(tmpl.len() + 8);
    let mut inside = false;
    for c in tmpl.chars() {
        escaped.push(c);
        if c == '$' {
            inside = !inside;
        } else if c == '%' && !inside {
            escaped.push('%');
        }
    }
    let named = substitute(&escaped, names, false);
    Ok(substitute(&named, names, true).replace("$$", "$"))
}

/// Python's `re.sub(r'\$(names)\$', r'%(\1)d', t)` (`width` false) or
/// `re.sub(r'\$(names)%([^$]+)\$', r'%(\1)\2', t)` (`width` true): left to right, no overlaps.
fn substitute(t: &str, names: &[&str], width: bool) -> String {
    let mut out = String::with_capacity(t.len() + 8);
    let mut i = 0;
    while i < t.len() {
        if t.as_bytes()[i] == b'$' {
            let after = &t[i + 1..];
            if let Some(name) = names.iter().find(|n| after.starts_with(**n)) {
                let rest = &after[name.len()..];
                if !width && rest.starts_with('$') {
                    out.push_str("%(");
                    out.push_str(name);
                    out.push_str(")d");
                    i += name.len() + 2;
                    continue;
                }
                if width
                    && let Some(spec) = rest.strip_prefix('%')
                    && let Some(end) = spec.find('$')
                    && end > 0
                {
                    out.push_str("%(");
                    out.push_str(name);
                    out.push(')');
                    out.push_str(&spec[..end]);
                    i += name.len() + end + 3;
                    continue;
                }
            }
        }
        let c = t[i..].chars().next().unwrap_or_default();
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// Whether Python's `t % values` works, `values` holding `names` as integers (`Bandwidth` only
/// when the representation says it): every `%` is `%%`, or `%(name)` with flags, a width and a
/// precision of two digits at most, and an integer conversion. Anything else raises there (a
/// key it lacks, `None` for `%d`, a bad conversion) or isn't mirrored.
fn fill(t: &str, names: &[&str], bandwidth: bool) -> Result<(), Doubt> {
    let b = t.as_bytes();
    let digits = |k: &mut usize| {
        let start = *k;
        while *k < b.len() && b[*k].is_ascii_digit() {
            *k += 1;
        }
        *k - start
    };
    let mut i = 0;
    while let Some(p) = t[i..].find('%') {
        let j = i + p + 1;
        match b.get(j) {
            Some(b'%') => i = j + 1,
            Some(b'(') => {
                let close = j + 1 + t[j + 1..].find(')').ok_or(Doubt)?;
                let name = &t[j + 1..close];
                if !names.contains(&name) || (name == "Bandwidth" && !bandwidth) {
                    return Err(Doubt);
                }
                let mut k = close + 1;
                while k < b.len() && b"#0- +".contains(&b[k]) {
                    k += 1;
                }
                if digits(&mut k) > 2 {
                    return Err(Doubt);
                }
                if b.get(k) == Some(&b'.') {
                    k += 1;
                    if digits(&mut k) > 2 {
                        return Err(Doubt);
                    }
                }
                if !matches!(b.get(k), Some(b'd' | b'i' | b'u' | b'o' | b'x' | b'X')) {
                    return Err(Doubt);
                }
                i = k + 1;
            }
            _ => return Err(Doubt),
        }
    }
    Ok(())
}

// ---- Minimal, bounded, linear-time XML parser, as strict as expat -----------------------------

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct QName {
    ns: Option<String>,
    local: String,
}

#[derive(Debug)]
struct Node {
    ns: Option<String>,
    local: String,
    attrs: Vec<(QName, String)>,
    children: Vec<Node>,
    /// The text before its first child, as ElementTree's `text`.
    text: String,
}

impl Node {
    fn attr(&self, local: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.ns.is_none() && k.local == local)
            .map(|(_, v)| v.as_str())
    }

    fn attr_ns(&self, ns: &str, local: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.ns.as_deref() == Some(ns) && k.local == local)
            .map(|(_, v)| v.as_str())
    }

    fn children_named<'a>(
        &'a self,
        local: &'a str,
        ns: Option<&'a str>,
    ) -> impl Iterator<Item = &'a Node> {
        self.children
            .iter()
            .filter(move |c| c.local == local && c.ns.as_deref() == ns)
    }
}

struct XmlFrame {
    raw_name: String,
    ns: Option<String>,
    local: String,
    attrs: Vec<(QName, String)>,
    children: Vec<Node>,
    text: String,
    has_child: bool,
    ns_bindings: HashMap<Option<String>, String>,
}

/// XML's white space (`S`).
fn xml_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}

/// XML 1.0's `Char`: what a document, or a character reference, may hold.
fn xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}')
}

/// A name as MDM reads one: ASCII letters, digits, `_`, `-` and `.`, starting with a letter or
/// `_`. XML allows more, which no manifest needs and whose rules aren't mirrored.
fn plain_name(s: &str) -> bool {
    s.bytes()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
}

fn parse_xml(input: &str) -> Option<Node> {
    read_xml(input, &mut 0)
}

/// The document `input` as expat reads it, or None for one expat refuses (and for some it reads
/// that no manifest needs: a DOCTYPE, names outside ASCII, a document past the limits). `work`
/// counts the bytes looked at, for the test that it stays a few times the document's size.
fn read_xml(input: &str, work: &mut u64) -> Option<Node> {
    *work += input.len() as u64;
    if input.starts_with('\u{feff}') || !input.chars().all(xml_char) {
        return None;
    }
    let b = input.as_bytes();
    let mut i = 0;

    // The declaration, at the very start only.
    if input.starts_with("<?xml") && b.get(5).is_some_and(|&c| xml_ws(c as char)) {
        let end = 5 + find_bytes(&b[5..], b"?>", work)?;
        if !valid_xml_decl(&input[5..end]) {
            return None;
        }
        i = end + 2;
    }

    let mut stack: Vec<XmlFrame> = Vec::new();
    let mut root: Option<Node> = None;
    let mut elements = 0usize;

    while i < b.len() {
        if b[i] != b'<' {
            let next = b[i..]
                .iter()
                .position(|&c| c == b'<')
                .map_or(b.len(), |p| i + p);
            let raw = &input[i..next];
            *work += 2 * raw.len() as u64;
            match stack.last_mut() {
                Some(top) => {
                    if raw.contains("]]>") {
                        return None;
                    }
                    let text = unescape_xml(&line_ends(raw), work)?;
                    if !top.has_child {
                        top.text.push_str(&text);
                    }
                }
                // Outside the root: white space alone.
                None => {
                    if !raw.chars().all(xml_ws) {
                        return None;
                    }
                }
            }
            i = next;
            continue;
        }

        if b[i..].starts_with(b"<!--") {
            let end = find_bytes(&b[i + 4..], b"-->", work)?;
            let body = &b[i + 4..i + 4 + end];
            *work += end as u64;
            // XML forbids `--` in a comment, and a `-` at its end.
            if body.windows(2).any(|w| w == b"--") || body.ends_with(b"-") {
                return None;
            }
            i = i + 4 + end + 3;
            continue;
        }

        if b[i..].starts_with(b"<![CDATA[") {
            let end = find_bytes(&b[i + 9..], b"]]>", work)?;
            let top = stack.last_mut()?;
            if !top.has_child {
                top.text.push_str(&line_ends(&input[i + 9..i + 9 + end]));
            }
            i = i + 9 + end + 3;
            continue;
        }

        if b[i..].starts_with(b"<!") {
            // `<!DOCTYPE`, `<!ENTITY`, etc. are refused.
            return None;
        }

        if b[i..].starts_with(b"<?") {
            let end = find_bytes(&b[i + 2..], b"?>", work)?;
            let body = &input[i + 2..i + 2 + end];
            let target = body.split(xml_ws).next().unwrap_or_default();
            // A declaration anywhere but at the very start is an error to expat.
            if !plain_name(target) || target.eq_ignore_ascii_case("xml") {
                return None;
            }
            i = i + 2 + end + 2;
            continue;
        }

        if b[i..].starts_with(b"</") {
            let tag_end = find_tag_end(b, i + 2, work)?;
            let name = input[i + 2..tag_end].trim_end_matches(xml_ws);
            let frame = stack.pop()?;
            if name != frame.raw_name {
                return None;
            }
            let node = Node {
                ns: frame.ns,
                local: frame.local,
                attrs: frame.attrs,
                children: frame.children,
                text: frame.text,
            };
            match stack.last_mut() {
                Some(parent) => parent.children.push(node),
                None => root = Some(node),
            }
            i = tag_end + 1;
            continue;
        }

        // Opening or self-closing tag.
        if root.is_some() {
            return None;
        }
        elements += 1;
        if elements > MAX_ELEMENTS || stack.len() >= MAX_DEPTH {
            return None;
        }
        let tag_end = find_tag_end(b, i + 1, work)?;
        let mut inside = &input[i + 1..tag_end];
        let self_closing = inside.ends_with('/');
        if self_closing {
            inside = &inside[..inside.len() - 1];
        }
        let (raw_name, raw_attrs) = parse_open_tag(inside, work)?;
        let mut ns_bindings: HashMap<Option<String>, String> = HashMap::new();
        let mut plain: Vec<(&str, String)> = Vec::new();
        for (k, v) in raw_attrs {
            let prefix = if k == "xmlns" {
                None
            } else if let Some(p) = k.strip_prefix("xmlns:") {
                // A prefix bound to nothing, `xmlns` bound, `xml` bound elsewhere or another
                // prefix bound to `xml`'s namespace: errors to expat.
                if !plain_name(p) || v.is_empty() || p == "xmlns" || (p == "xml") != (v == XML_NS) {
                    return None;
                }
                Some(p.to_owned())
            } else {
                plain.push((k, v));
                continue;
            };
            if v == XMLNS_NS || (prefix.is_none() && v == XML_NS) {
                return None;
            }
            if ns_bindings.insert(prefix, v).is_some() {
                return None;
            }
        }

        let (el_prefix, el_local) = split_qname(raw_name)?;
        let el_ns = resolve_ns(el_prefix, &ns_bindings, &stack, work)?;

        let mut attrs: Vec<(QName, String)> = Vec::with_capacity(plain.len());
        let mut seen_qnames: HashSet<QName> = HashSet::with_capacity(plain.len());
        for (k, v) in plain {
            let (ap, al) = split_qname(k)?;
            // An attribute without a prefix is in no namespace, whatever the default one.
            let ans = match ap {
                Some(p) => resolve_ns(Some(p), &ns_bindings, &stack, work)?,
                None => None,
            };
            let qn = QName {
                ns: ans,
                local: al.to_owned(),
            };
            if !seen_qnames.insert(qn.clone()) {
                return None;
            }
            attrs.push((qn, v));
        }

        if let Some(parent) = stack.last_mut() {
            parent.has_child = true;
        }
        if self_closing {
            let node = Node {
                ns: el_ns,
                local: el_local.to_owned(),
                attrs,
                children: Vec::new(),
                text: String::new(),
            };
            match stack.last_mut() {
                Some(parent) => parent.children.push(node),
                None => root = Some(node),
            }
        } else {
            stack.push(XmlFrame {
                raw_name: raw_name.to_owned(),
                ns: el_ns,
                local: el_local.to_owned(),
                attrs,
                children: Vec::new(),
                text: String::new(),
                has_child: false,
                ns_bindings,
            });
        }
        i = tag_end + 1;
    }

    if !stack.is_empty() {
        return None;
    }
    root
}

/// The namespace `prefix` names in an element binding `own` inside `stack`: `Some(None)` for no
/// prefix and no default namespace, None for a prefix bound nowhere (an error to expat).
fn resolve_ns(
    prefix: Option<&str>,
    own: &HashMap<Option<String>, String>,
    stack: &[XmlFrame],
    work: &mut u64,
) -> Option<Option<String>> {
    if prefix == Some("xml") {
        return Some(Some(XML_NS.to_owned()));
    }
    let key = prefix.map(str::to_owned);
    for bindings in std::iter::once(own).chain(stack.iter().rev().map(|f| &f.ns_bindings)) {
        *work += 1;
        if let Some(uri) = bindings.get(&key) {
            return Some((!uri.is_empty()).then(|| uri.clone()));
        }
    }
    match prefix {
        Some(_) => None,
        None => Some(None),
    }
}

/// The declaration's pseudo-attributes, in XML's order: ` version="1.0"`, then optionally
/// ` encoding="UTF-8"` and ` standalone="yes|no"`, each after white space.
fn valid_xml_decl(decl: &str) -> bool {
    let mut rest = decl;
    let mut seen = 0;
    loop {
        let t = rest.trim_start_matches(xml_ws);
        if t.is_empty() {
            return seen >= 1;
        }
        if t.len() == rest.len() {
            return false;
        }
        let Some(eq) = t.find('=') else { return false };
        let key = t[..eq].trim_end_matches(xml_ws);
        let after = t[eq + 1..].trim_start_matches(xml_ws);
        let quote = match after.chars().next() {
            Some(q @ ('"' | '\'')) => q,
            _ => return false,
        };
        let Some(close) = after[1..].find(quote) else {
            return false;
        };
        let val = &after[1..1 + close];
        let ok = match (seen, key) {
            (0, "version") => {
                seen = 1;
                val == "1.0"
            }
            (1, "encoding") => {
                seen = 2;
                val.eq_ignore_ascii_case("utf-8") || val.eq_ignore_ascii_case("utf8")
            }
            (1 | 2, "standalone") => {
                seen = 3;
                matches!(val, "yes" | "no")
            }
            _ => false,
        };
        if !ok {
            return false;
        }
        rest = &after[1 + close + 1..];
    }
}

fn find_bytes(haystack: &[u8], needle: &[u8], work: &mut u64) -> Option<usize> {
    let at = haystack.windows(needle.len()).position(|w| w == needle);
    *work += at.map_or(haystack.len(), |p| p + needle.len()) as u64;
    at
}

/// Where the tag from `start` ends (its `>`, quoted values skipped). None for a `<` in it,
/// which expat refuses even in a quoted value, and for one too long.
fn find_tag_end(b: &[u8], start: usize, work: &mut u64) -> Option<usize> {
    let mut quote: Option<u8> = None;
    let mut i = start;
    let end = loop {
        if i >= b.len() || i - start > MAX_ATTRIBUTE_LINE {
            break None;
        }
        match (quote, b[i]) {
            (_, b'<') => break None,
            (None, q @ (b'"' | b'\'')) => quote = Some(q),
            (Some(q), c) if c == q => quote = None,
            (None, b'>') => break Some(i),
            _ => {}
        }
        i += 1;
    };
    *work += (i - start) as u64;
    end
}

/// An opening tag's name, right after `<`, and its attributes, each after white space.
fn parse_open_tag<'a>(s: &'a str, work: &mut u64) -> Option<(&'a str, Vec<(&'a str, String)>)> {
    *work += s.len() as u64;
    let name_end = s.find(xml_ws).unwrap_or(s.len());
    let name = &s[..name_end];
    if name.is_empty() {
        return None;
    }
    let mut rest = &s[name_end..];
    let mut attrs = Vec::new();
    loop {
        let t = rest.trim_start_matches(xml_ws);
        if t.is_empty() {
            break;
        }
        if t.len() == rest.len() || attrs.len() >= MAX_ATTRIBUTES {
            return None;
        }
        let eq = t.find('=')?;
        let key = t[..eq].trim_end_matches(xml_ws);
        if key.is_empty() || key.contains(xml_ws) {
            return None;
        }
        let after_eq = t[eq + 1..].trim_start_matches(xml_ws);
        let quote = match after_eq.chars().next() {
            Some(q @ ('"' | '\'')) => q,
            _ => return None,
        };
        let val_start = &after_eq[1..];
        let close = val_start.find(quote)?;
        attrs.push((key, attribute_value(&val_start[..close], work)?));
        rest = &val_start[close + 1..];
    }
    Some((name, attrs))
}

fn split_qname(s: &str) -> Option<(Option<&str>, &str)> {
    match s.split_once(':') {
        Some((p, l)) if plain_name(p) && plain_name(l) => Some((Some(p), l)),
        Some(_) => None,
        None if plain_name(s) => Some((None, s)),
        None => None,
    }
}

/// XML's line ends, each made one `\n`.
fn line_ends(s: &str) -> Cow<'_, str> {
    if s.contains('\r') {
        Cow::Owned(s.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(s)
    }
}

/// An attribute's value as expat gives it: its line ends and white space characters made
/// spaces, then its references read.
fn attribute_value(raw: &str, work: &mut u64) -> Option<String> {
    unescape_xml(&line_ends(raw).replace(['\t', '\n'], " "), work)
}

/// The text `s` with its references read: the five XML names and character references to
/// characters a document may hold (`&#65;`, `&#x41;`); None for anything else.
fn unescape_xml(s: &str, work: &mut u64) -> Option<String> {
    *work += s.len() as u64;
    if !s.contains('&') {
        return Some(s.to_owned());
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let semi = after.find(';')?;
        let ent = &after[..semi];
        let c = match ent {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let code = if let Some(hex) = ent.strip_prefix("#x") {
                    (!hex.is_empty()
                        && hex.len() <= 8
                        && hex.bytes().all(|c| c.is_ascii_hexdigit()))
                    .then(|| u32::from_str_radix(hex, 16).ok())
                    .flatten()?
                } else {
                    let dec = ent.strip_prefix('#')?;
                    (!dec.is_empty() && dec.len() <= 10 && dec.bytes().all(|c| c.is_ascii_digit()))
                        .then(|| dec.parse::<u32>().ok())
                        .flatten()?
                };
                char::from_u32(code).filter(|&c| xml_char(c))?
            }
        };
        out.push(c);
        rest = &after[semi + 1..];
    }
    out.push_str(rest);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resolve::{choices, choices_by_language, sub_choices};
    use std::path::PathBuf;

    fn fixture(case: &str, file: &str) -> String {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/dash")
            .join(case)
            .join(file);
        std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    }

    const CORPUS: [(&str, &str); 9] = [
        ("basic", "http://127.0.0.1:8095/basic.mpd"),
        ("webm", "http://127.0.0.1:8095/webm.mpd"),
        ("timeline", "http://127.0.0.1:8095/timeline.mpd"),
        ("content_length", "http://127.0.0.1:8095/content_length.mpd"),
        ("muxed", "http://127.0.0.1:8095/muxed.mpd"),
        ("dup_ids", "http://127.0.0.1:8095/dup_ids.mpd"),
        ("portrait", "http://127.0.0.1:8095/my%20clip.mpd"),
        ("multilang", "http://127.0.0.1:8095/multilang.mpd"),
        // Redirected from /redirect/basic.mpd to /basic.mpd: title comes from final URL.
        ("redirect", "http://127.0.0.1:8095/basic.mpd"),
    ];

    /// What MDM reads of each static MPD manifest matches `yt-dlp -J` (2026.10.26) exactly:
    /// title, formats in the same order (IDs, widths, heights, frame rates, extensions, codecs,
    /// sizes, approx flags, bitrates, languages), top-level `language`, default `picked` formats,
    /// subtitles, and therefore identical `choices`, `choices_by_language`, and `sub_choices`.
    #[test]
    fn streams_are_read_as_yt_dlp_lists_them() {
        for (case, address) in CORPUS {
            let url = Url::parse(address).unwrap();
            let ours = Dash::parse(&fixture(case, "manifest.mpd"), &url)
                .unwrap_or_else(|| panic!("{case}: not read"));
            let theirs = crate::resolve::parse(fixture(case, "ytdlp.json").as_bytes()).unwrap();
            let ids = |v: &Video| v.formats.iter().map(|f| f.id.clone()).collect::<Vec<_>>();
            assert_eq!(ids(&ours), ids(&theirs), "{case}: order");
            assert_eq!(
                ours,
                Video {
                    page_titled: false,
                    ..theirs.clone()
                },
                "{case}"
            );
            for merge in [false, true] {
                assert_eq!(
                    choices(&ours, merge),
                    choices(&theirs, merge),
                    "{case}, merge {merge}"
                );
                for pref in [None, Some("en"), Some("de"), Some("fr")] {
                    assert_eq!(
                        choices_by_language(&ours, merge, pref),
                        choices_by_language(&theirs, merge, pref),
                        "{case}, merge {merge}, pref {pref:?}"
                    );
                }
            }
            assert_eq!(
                sub_choices(&ours, "de"),
                sub_choices(&theirs, "de"),
                "{case}"
            );
        }
    }

    const PLAIN_MPD: &str = concat!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n",
        "<MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\" type=\"static\">\n",
        "  <Period>\n",
        "    <AdaptationSet mimeType=\"video/mp4\">\n",
        "      <Representation id=\"v720\" bandwidth=\"2000000\" width=\"1280\" height=\"720\" codecs=\"avc1.4d401f\">\n",
        "        <SegmentTemplate media=\"v-$Number$.m4s\" duration=\"4\" timescale=\"1\"/>\n",
        "      </Representation>\n",
        "    </AdaptationSet>\n",
        "    <AdaptationSet mimeType=\"audio/mp4\">\n",
        "      <Representation id=\"a128\" bandwidth=\"128000\" codecs=\"mp4a.40.2\">\n",
        "        <SegmentTemplate media=\"a-$Number$.m4s\" duration=\"4\" timescale=\"1\"/>\n",
        "      </Representation>\n",
        "    </AdaptationSet>\n",
        "  </Period>\n",
        "</MPD>\n",
    );

    fn read_mpd(xml: &str) -> Option<Video> {
        let url = Url::parse("https://cdn.test/v/stream.mpd").unwrap();
        Dash::parse(xml, &url)
    }

    /// A 20 s manifest: a video representation with the attributes `attrs` and the content
    /// `inner`, then a 128k audio one (`a128`), then `extra` in the period.
    fn video_mpd(attrs: &str, inner: &str, extra: &str) -> String {
        format!(
            concat!(
                "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n",
                "<MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\" type=\"static\" mediaPresentationDuration=\"PT20S\"><Period>",
                "<AdaptationSet mimeType=\"video/mp4\"><Representation {}>{}</Representation></AdaptationSet>",
                "<AdaptationSet mimeType=\"audio/mp4\"><Representation id=\"a128\" bandwidth=\"128000\" codecs=\"mp4a.40.2\">",
                "<SegmentTemplate media=\"a-$Number$.m4s\" duration=\"4\" timescale=\"1\"/></Representation></AdaptationSet>",
                "{}</Period></MPD>"
            ),
            attrs, inner, extra
        )
    }

    const V720: &str =
        "id=\"v720\" bandwidth=\"2500000\" width=\"1280\" height=\"720\" codecs=\"avc1.4d401f\"";
    const NUMBERED: &str =
        "<SegmentTemplate media=\"v-$Number$.m4s\" duration=\"4\" timescale=\"1\"/>";

    fn ids(v: &Video) -> Vec<&str> {
        v.formats.iter().map(|f| f.id.as_str()).collect()
    }

    #[test]
    fn a_plain_dash_stream_is_read() {
        let v = read_mpd(PLAIN_MPD).unwrap();
        assert_eq!(v.title, "stream");
        assert_eq!(v.duration, None);
        assert_eq!(v.picked, ["v720", "a128"]);
        assert_eq!(v.formats[0].ext, "m4a");
        assert!(!v.formats[0].hls);
        let labels: Vec<String> = choices(&v, true).into_iter().map(|c| c.label).collect();
        assert_eq!(
            labels,
            [
                "720p MP4 · H.264",
                "Audio only original M4A",
                "Audio only MP3 VBR",
                "Audio only MP3 320 kbps",
                "Audio only MP3 256 kbps",
                "Audio only MP3 192 kbps",
                "Audio only MP3 128 kbps",
                "Audio only OPUS",
                "Audio only FLAC",
            ]
        );
        assert!(read_mpd(&video_mpd(V720, NUMBERED, "")).is_some());
    }

    #[test]
    fn what_is_left_to_yt_dlp() {
        // Dynamic (live) manifest.
        assert!(read_mpd(&PLAIN_MPD.replace("type=\"static\"", "type=\"dynamic\"")).is_none());

        // DRM ContentProtection on AdaptationSet or Representation.
        let drm_as = PLAIN_MPD.replace(
            "<AdaptationSet mimeType=\"video/mp4\">",
            "<AdaptationSet mimeType=\"video/mp4\"><ContentProtection schemeIdUri=\"urn:mpeg:dash:mp4protection:2011\"/>",
        );
        assert!(read_mpd(&drm_as).is_none());
        let drm_repr = PLAIN_MPD.replace(
            "<SegmentTemplate media=\"v-$Number$.m4s\"",
            "<ContentProtection schemeIdUri=\"urn:uuid:edef8ba9\"/><SegmentTemplate media=\"v-$Number$.m4s\"",
        );
        assert!(read_mpd(&drm_repr).is_none());

        // Zero or multiple Periods.
        assert!(
            read_mpd("<MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\" type=\"static\"/>").is_none()
        );
        let two_periods = PLAIN_MPD.replace(
            "</MPD>",
            "  <Period><AdaptationSet mimeType=\"video/mp4\"><Representation id=\"v2\" bandwidth=\"1000000\" width=\"640\" height=\"360\" codecs=\"avc1.42e01e\"><SegmentTemplate media=\"x-$Number$.m4s\" duration=\"4\"/></Representation></AdaptationSet></Period>\n</MPD>",
        );
        assert!(read_mpd(&two_periods).is_none());

        // HDR codecs and scte214:supplementalCodecs.
        for hdr in ["dvh1.05.06", "av01.0.09M.10", "vp09.02.10.10"] {
            assert!(
                read_mpd(&PLAIN_MPD.replace("avc1.4d401f", hdr)).is_none(),
                "{hdr}"
            );
        }
        let scte = PLAIN_MPD.replace(
            "<MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\"",
            "<MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\" xmlns:scte214=\"urn:scte:dash:scte214-extensions\"",
        ).replace(
            "codecs=\"avc1.4d401f\"",
            "codecs=\"avc1.4d401f\" scte214:supplementalCodecs=\"dvh1.08.06\"",
        );
        assert!(read_mpd(&scte).is_none());

        // Missing height on a video representation, or missing codecs on audio (which yt-dlp
        // leaves with vcodec=None).
        assert!(read_mpd(&PLAIN_MPD.replace("height=\"720\"", "")).is_none());
        assert!(read_mpd(&PLAIN_MPD.replace("codecs=\"mp4a.40.2\"", "")).is_none());

        // Missing mimeType, or one yt-dlp makes no type of (its sorter then takes `mpd` from
        // the address).
        assert!(read_mpd(&PLAIN_MPD.replace("mimeType=\"video/mp4\"", "")).is_none());
        assert!(
            read_mpd(&PLAIN_MPD.replace("mimeType=\"video/mp4\"", "mimeType=\"video/\"")).is_none()
        );

        // A language written with spaces: yt-dlp keeps them.
        assert!(read_mpd(&video_mpd(&format!("{V720} lang=\" en\""), NUMBERED, "")).is_none());

        // Unfragmented <BaseURL> without yt:contentLength (and SegmentBase without segments):
        // left to yt-dlp so `videodlg::server_sizes` can probe the file size.
        let unfragmented = concat!(
            "<MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\" type=\"static\">",
            "<Period><AdaptationSet mimeType=\"video/mp4\">",
            "<Representation id=\"v720\" bandwidth=\"2000000\" width=\"1280\" height=\"720\" codecs=\"avc1.4d401f\">",
            "<BaseURL>v720.mp4</BaseURL>",
            "<SegmentBase indexRange=\"0-999\"><Initialization range=\"0-500\"/></SegmentBase>",
            "</Representation></AdaptationSet></Period></MPD>",
        );
        assert!(read_mpd(unfragmented).is_none());

        // Storyboards (image/jpeg).
        let storyboard = PLAIN_MPD.replace(
            "</Period>",
            "  <AdaptationSet mimeType=\"image/jpeg\"><Representation id=\"sb\" bandwidth=\"1000\"><SegmentTemplate media=\"sb-$Number$.jpg\" duration=\"4\"/></Representation></AdaptationSet></Period>",
        );
        assert!(read_mpd(&storyboard).is_none());

        // Security / XML restrictions: DOCTYPE, ENTITY, non-UTF-8 encoding, unknown entity,
        // UTF-8 BOM, malformed XML.
        assert!(read_mpd(&format!("<!DOCTYPE MPD>{PLAIN_MPD}")).is_none());
        assert!(read_mpd(&format!("<!ENTITY x \"y\">{PLAIN_MPD}")).is_none());
        assert!(
            read_mpd(&PLAIN_MPD.replace("encoding=\"utf-8\"", "encoding=\"ISO-8859-1\"")).is_none()
        );
        assert!(read_mpd(&PLAIN_MPD.replace("id=\"v720\"", "id=\"v&unknown;\"")).is_none());
        assert!(read_mpd(&format!("\u{feff}{PLAIN_MPD}")).is_none());
        assert!(read_mpd("<MPD><Period></MPD>").is_none());
        assert!(read_mpd("<html><title>x</title></html>").is_none());
    }

    /// Every shape yt-dlp 2026.10.26 raises an error on (each one checked against its own
    /// `_parse_mpd_formats_and_subtitles`): the look-up fails there, so MDM lists nothing.
    #[test]
    fn what_yt_dlp_raises_on_is_left_to_it() {
        let video = [
            // KeyError: 'media' (a byte-range list).
            "<BaseURL>v.mp4</BaseURL><SegmentList><SegmentURL mediaRange=\"0-999\"/></SegmentList>",
            // KeyError: 'sourceURL'.
            "<BaseURL>v.mp4</BaseURL><SegmentList><Initialization range=\"0-99\"/><SegmentURL media=\"s1.m4s\"/></SegmentList>",
            "<SegmentTemplate media=\"v-$Number$.m4s\" duration=\"4\"><Initialization range=\"0-99\"/></SegmentTemplate>",
            // KeyError: 'total_number'.
            "<SegmentTemplate media=\"v-$Number$.m4s\"/>",
            // KeyError: 's'.
            "<SegmentTemplate media=\"v-$Time$.m4s\" duration=\"4\"/>",
            "<SegmentTemplate media=\"v.m4s\" duration=\"4\"/>",
            // KeyError: 'Time'.
            "<SegmentTemplate media=\"v-$Number$-$Time$.m4s\" duration=\"4\"/>",
            // ZeroDivisionError.
            "<SegmentTemplate media=\"v-$Number$.m4s\" duration=\"4\" timescale=\"0\"/>",
            // ValueError: unsupported format character.
            "<SegmentTemplate media=\"v-$Number%q$.m4s\" duration=\"4\"/>",
            // TypeError: a `%d` left inside an unknown `$…$`, and in an initialization.
            "<SegmentTemplate media=\"v-$Foo%d$-$Number$.m4s\" duration=\"4\"/>",
            "<SegmentTemplate initialization=\"i-$Number%05d$.m4s\" media=\"v-$Number$.m4s\" duration=\"4\"/>",
            // KeyError: 'd'; ValueError from int() and float().
            "<SegmentTemplate media=\"v-$Time$.m4s\"><SegmentTimeline><S t=\"0\"/></SegmentTimeline></SegmentTemplate>",
            "<SegmentTemplate media=\"v-$Time$.m4s\"><SegmentTimeline><S d=\"4\" r=\"x\"/></SegmentTimeline></SegmentTemplate>",
            "<SegmentTemplate media=\"v-$Number$.m4s\" duration=\"PT4S\"/>",
            "<SegmentTemplate media=\"v-$Number$.m4s\" duration=\"4\" startNumber=\"one\"/>",
            // IndexError: a timeline longer than the list.
            "<SegmentList><SegmentTimeline><S d=\"4\" r=\"2\"/></SegmentTimeline><SegmentURL media=\"a\"/><SegmentURL media=\"b\"/></SegmentList>",
        ];
        for inner in video {
            assert!(read_mpd(&video_mpd(V720, inner, "")).is_none(), "{inner}");
        }
        // TypeError: `$Bandwidth$` without a bandwidth.
        let no_bandwidth = "id=\"v720\" width=\"1280\" height=\"720\" codecs=\"avc1.4d401f\"";
        let by_bandwidth = "<SegmentTemplate media=\"v-$Bandwidth$-$Number$.m4s\" duration=\"4\"/>";
        assert!(read_mpd(&video_mpd(no_bandwidth, by_bandwidth, "")).is_none());
        assert!(read_mpd(&video_mpd(V720, by_bandwidth, "")).is_some());
        // A subtitle's segments are read too.
        let text = "<AdaptationSet mimeType=\"text/vtt\" lang=\"de\"><Representation id=\"t\" bandwidth=\"1000\"><SegmentTemplate media=\"t-$Time$.vtt\"/></Representation></AdaptationSet>";
        assert!(read_mpd(&video_mpd(V720, NUMBERED, text)).is_none());
        // And the period's.
        let period = video_mpd(V720, NUMBERED, "")
            .replace("<Period>", "<Period><SegmentTemplate startNumber=\"x\"/>");
        assert!(read_mpd(&period).is_none());

        // What yt-dlp fills without trouble.
        for inner in [
            "<SegmentTemplate media=\"v-%d-$Number%05d$.m4s\" duration=\"4\"/>",
            "<SegmentTemplate initialization=\"i-$RepresentationID$-$Bandwidth$.m4s\" media=\"$RepresentationID$/$Number$.m4s\" duration=\"4\"/>",
            "<SegmentTemplate media=\"v-$Time$.m4s\"><SegmentTimeline><S t=\"0\" d=\"4\" r=\"-1\"/></SegmentTimeline></SegmentTemplate>",
            "<SegmentList duration=\"4\"><Initialization sourceURL=\"i.m4s\"/><SegmentURL media=\"a\"/><SegmentURL media=\"b\"/></SegmentList>",
            "<SegmentList><SegmentTimeline><S d=\"4\" r=\"1\"/></SegmentTimeline><SegmentURL media=\"a\"/><SegmentURL media=\"b\"/></SegmentList>",
        ] {
            assert!(read_mpd(&video_mpd(V720, inner, "")).is_some(), "{inner}");
        }
    }

    /// yt-dlp makes a dict for each fragment: past 100,000 for one representation, the stream
    /// is left to it.
    #[test]
    fn fragments_past_the_limit_are_left_to_yt_dlp() {
        let timeline = |r: u64| {
            format!(
                "<SegmentTemplate media=\"v-$Time$.m4s\"><SegmentTimeline><S d=\"1\" r=\"{r}\"/></SegmentTimeline></SegmentTemplate>"
            )
        };
        assert!(read_mpd(&video_mpd(V720, &timeline(99_999), "")).is_some());
        assert!(read_mpd(&video_mpd(V720, &timeline(100_000), "")).is_none());
        assert!(read_mpd(&video_mpd(V720, &timeline(u64::MAX), "")).is_none());
        let numbered = |secs: u64| {
            video_mpd(
                V720,
                "<SegmentTemplate media=\"v-$Number$.m4s\" duration=\"1\" timescale=\"1\"/>",
                "",
            )
            .replace("PT20S", &format!("PT{secs}S"))
        };
        assert!(read_mpd(&numbered(100_000)).is_some());
        assert!(read_mpd(&numbered(100_001)).is_none());
        // A period length in another form: its count isn't known.
        assert!(read_mpd(&numbered(20).replace("PT20S", "P0Y0M0DT20S")).is_none());
        // None at all: yt-dlp makes no fragments of a numbered template.
        assert!(
            read_mpd(&numbered(20).replace(" mediaPresentationDuration=\"PT20S\"", "")).is_some()
        );
    }

    /// Numbers as Python's `int()` reads them: signs and spaces around.
    #[test]
    fn numbers_are_read_as_python_reads_them() {
        let v = read_mpd(&video_mpd(
            "id=\"v720\" bandwidth=\"+2500000\" width=\"+1280\" height=\" 720 \" codecs=\"avc1.4d401f\"",
            NUMBERED,
            "",
        ))
        .unwrap();
        let f = v.formats.iter().find(|f| f.id == "v720").unwrap();
        assert_eq!(
            (f.tbr, f.width, f.height),
            (Some(2500.0), Some(1280), Some(720))
        );
        // A negative size, digits apart (`2_500_000`, which Python reads), past 64 bits.
        for attrs in [
            "id=\"v720\" bandwidth=\"2500000\" width=\"-1280\" height=\"720\" codecs=\"avc1.4d401f\"",
            "id=\"v720\" bandwidth=\"2_500_000\" width=\"1280\" height=\"720\" codecs=\"avc1.4d401f\"",
            "id=\"v720\" bandwidth=\"99999999999999999999\" width=\"1280\" height=\"720\" codecs=\"avc1.4d401f\"",
        ] {
            assert!(
                read_mpd(&video_mpd(attrs, NUMBERED, "")).is_none(),
                "{attrs}"
            );
        }
    }

    /// A 0 bitrate is none in yt-dlp's answer; a 0 frame rate is none in it, but sorts above a
    /// format without one (yt-dlp 2026.10.26: `n`, then `z`, `z` picked).
    #[test]
    fn zero_bandwidth_and_frame_rate_as_yt_dlp_reads_them() {
        let v = read_mpd(&video_mpd(
            "id=\"v720\" bandwidth=\"0\" width=\"1280\" height=\"720\" codecs=\"avc1.4d401f\"",
            NUMBERED,
            "",
        ))
        .unwrap();
        assert_eq!(v.formats.iter().find(|f| f.id == "v720").unwrap().tbr, None);

        let two = |a: &str, b: &str| {
            format!(
                concat!(
                    "<MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\" type=\"static\" mediaPresentationDuration=\"PT20S\"><Period>",
                    "<AdaptationSet mimeType=\"video/mp4\">",
                    "<Representation {}><BaseURL>b/</BaseURL><SegmentTemplate media=\"a-$Number$.m4s\" duration=\"4\"/></Representation>",
                    "<Representation {}><BaseURL>c/</BaseURL><SegmentTemplate media=\"b-$Number$.m4s\" duration=\"4\"/></Representation>",
                    "</AdaptationSet></Period></MPD>"
                ),
                a, b
            )
        };
        let v = read_mpd(&two(
            "id=\"z\" frameRate=\"0\" bandwidth=\"1000\" width=\"640\" height=\"360\" codecs=\"avc1.4d401f\"",
            "id=\"n\" bandwidth=\"1000\" width=\"640\" height=\"360\" codecs=\"avc1.4d401f\"",
        ))
        .unwrap();
        assert_eq!(ids(&v), ["n", "z"]);
        assert_eq!(v.picked, ["z"]);
        assert!(v.formats.iter().all(|f| f.fps.is_none()));

        // Formats alike but for their IDs go by the IDs as written: `x+1` (listed `x_1`)
        // before `x-1`, as yt-dlp sorts them (2026.10.26: `x_1`, `x-1`, `x-1` picked).
        let v = read_mpd(&two(
            "id=\"x-1\" bandwidth=\"1000\" width=\"640\" height=\"360\" codecs=\"avc1.4d401f\"",
            "id=\"x+1\" bandwidth=\"1000\" width=\"640\" height=\"360\" codecs=\"avc1.4d401f\"",
        ))
        .unwrap();
        assert_eq!(ids(&v), ["x_1", "x-1"]);
        assert_eq!(v.picked, ["x-1"]);
    }

    /// `stpp` alone is a subtitle; beside a picture, yt-dlp lists a video format with a
    /// subtitle codec, which isn't mirrored.
    #[test]
    fn subtitle_codecs_beside_a_picture_are_left_to_yt_dlp() {
        let text = |codecs: &str| {
            format!(
                "<AdaptationSet mimeType=\"application/mp4\" lang=\"de\"><Representation id=\"t1\" bandwidth=\"1000\" codecs=\"{codecs}\"><SegmentTemplate media=\"t-$Number$.m4s\" duration=\"4\"/></Representation></AdaptationSet>"
            )
        };
        let v = read_mpd(&video_mpd(V720, NUMBERED, &text("stpp"))).unwrap();
        assert_eq!(ids(&v), ["a128", "v720"]);
        assert_eq!(v.subtitles, unnamed_tracks(["de".to_owned()]));
        assert!(read_mpd(&video_mpd(V720, NUMBERED, &text("avc1.4d401f,stpp"))).is_none());
    }

    /// Sounds in several languages with IDs alike (`audio-en`, `audio-de`) are read: yt-dlp
    /// 2026.10.26 lists `audio-de`, `audio-en`, `v720` and picks `v720+audio-en`.
    #[test]
    fn sounds_in_languages_named_alike_are_read() {
        let de = "<AdaptationSet mimeType=\"audio/mp4\" lang=\"de\"><Representation id=\"audio-de\" bandwidth=\"128000\" codecs=\"mp4a.40.2\"><SegmentTemplate media=\"d-$Number$.m4s\" duration=\"4\"/></Representation></AdaptationSet>";
        let doc = video_mpd(V720, NUMBERED, de)
            .replace("id=\"a128\"", "id=\"audio-en\"")
            .replacen(
                "<AdaptationSet mimeType=\"audio/mp4\">",
                "<AdaptationSet mimeType=\"audio/mp4\" lang=\"en\">",
                1,
            );
        let v = read_mpd(&doc).unwrap();
        assert_eq!(ids(&v), ["audio-de", "audio-en", "v720"]);
        assert_eq!(v.picked, ["v720", "audio-en"]);
        assert_eq!(v.language.as_deref(), Some("en"));
    }

    #[test]
    fn subtitle_languages_are_listed_once_each() {
        let text = |id: &str, lang: &str| {
            format!(
                "<AdaptationSet mimeType=\"text/vtt\" lang=\"{lang}\"><Representation id=\"{id}\" bandwidth=\"1000\"><BaseURL>{id}.vtt</BaseURL></Representation></AdaptationSet>"
            )
        };
        let extra = [text("s1", "de"), text("s2", "fr"), text("s3", "de")].concat();
        let v = read_mpd(&video_mpd(V720, NUMBERED, &extra)).unwrap();
        assert_eq!(
            v.subtitles,
            unnamed_tracks(["de".to_owned(), "fr".to_owned()])
        );
    }

    /// An unfragmented file yt-dlp would take for a playlist (by its address's ending) is left
    /// to it; one on its own server keeps that server's scheme.
    #[test]
    fn unfragmented_files_by_their_address() {
        let doc = |base: &str| {
            format!(
                concat!(
                    "<MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\" xmlns:yt=\"http://youtube.com/yt/2012/10/10\" type=\"static\"><Period>",
                    "<AdaptationSet mimeType=\"video/mp4\"><Representation id=\"137\" bandwidth=\"3000000\" width=\"1920\" height=\"1080\" codecs=\"avc1.640028\">",
                    "<BaseURL yt:contentLength=\"22500000\">{}</BaseURL></Representation></AdaptationSet></Period></MPD>"
                ),
                base
            )
        };
        assert!(read_mpd(&doc("v1080.mp4")).is_some());
        assert!(read_mpd(&doc("v1080.m3u8")).is_none());
        assert!(read_mpd(&doc("http://other.test/v.f4m?x=1")).is_none());
        assert!(read_mpd(&doc("http://other.test/v1080.mp4")).is_some());
    }

    /// What expat (yt-dlp's XML parser) refuses is no manifest to yt-dlp.
    #[test]
    fn what_expat_refuses_is_left_to_yt_dlp() {
        let id = |with: &str| PLAIN_MPD.replace("id=\"v720\"", &format!("id=\"{with}\""));
        let refused = [
            id("v&#1;720"),
            id("v&#+65;"),
            id("v&#X41;"),
            id("v&#xD800;"),
            id("v&#xFFFE;"),
            id("v<720"),
            PLAIN_MPD.replace("id=\"v720\" bandwidth", "id=\"v720\"bandwidth"),
            format!("\n{PLAIN_MPD}"),
            PLAIN_MPD.replace("<Period>", "<Period>\u{1}"),
            PLAIN_MPD.replace("<Period>", "<Period>\u{ffff}"),
            PLAIN_MPD.replace("<Period>", "<Period>]]>"),
            PLAIN_MPD.replace("<Period>", "<?xml version=\"1.0\"?><Period>"),
            PLAIN_MPD.replace("version=\"1.0\" ", ""),
            PLAIN_MPD.replace("version=\"1.0\"", "version=\"1.1\""),
            PLAIN_MPD.replace("<Period>", "< Period>"),
            PLAIN_MPD.replace("<Period>", "<Period><!-- x --->"),
            PLAIN_MPD
                .replace("<Period>", "<Période>")
                .replace("</Period>", "</Période>"),
            PLAIN_MPD.replace("<Period>", "<Period><x:Foo/>"),
            PLAIN_MPD.replace("<MPD ", "<MPD xmlns:p=\"\" "),
            PLAIN_MPD.replace("<MPD ", "<MPD xmlns:xml=\"urn:x\" "),
            PLAIN_MPD.replace("</MPD>", "</MPD><MPD/>"),
            PLAIN_MPD.replace("</MPD>", "</MPD>x"),
        ];
        for doc in &refused {
            assert!(read_mpd(doc).is_none(), "{doc}");
        }
    }

    /// What expat reads is read: quotes of either kind, prefixes, comments, CDATA, references,
    /// `xml:` attributes, CRLF line ends.
    #[test]
    fn what_expat_reads_is_read() {
        let prefixed = PLAIN_MPD
            .replace("<MPD xmlns=", "<m:MPD xmlns:m=")
            .replace("</", "</m:")
            .replace("<Period", "<m:Period")
            .replace("<AdaptationSet", "<m:AdaptationSet")
            .replace("<Representation", "<m:Representation")
            .replace("<SegmentTemplate", "<m:SegmentTemplate");
        let read = [
            PLAIN_MPD.replace('"', "'"),
            PLAIN_MPD.replace('\n', "\r\n"),
            prefixed,
            PLAIN_MPD.replace("<Period>", "<!-- a - b --><?pi data?><Period >"),
            PLAIN_MPD.replace("</Period>", "</Period >"),
            PLAIN_MPD.replace("<MPD ", "<MPD xml:lang=\"en\" "),
            format!("{PLAIN_MPD}<!-- after -->\n"),
        ];
        for doc in &read {
            assert!(read_mpd(doc).is_some(), "{doc}");
        }
        let v = read_mpd(&PLAIN_MPD.replace("id=\"v720\"", "id=\"v&amp;&#x41;&#66;\"")).unwrap();
        assert_eq!(v.picked, ["v&AB", "a128"]);
        let cdata = parse_xml("<a><b><![CDATA[x<y]]>&amp;z<!-- c -->w<c/>tail</b></a>").unwrap();
        assert_eq!(cdata.children[0].text, "x<y&zw");
        let spaced = parse_xml("<a b=\"1\r\n2\t3\"/>").unwrap();
        assert_eq!(spaced.attr("b"), Some("1 2 3"));
    }

    /// The XML reader looks at each byte a few times at most, whatever the document: its work is
    /// counted, not timed, so no slow machine can fail it or a fast one hide a square.
    #[test]
    fn xml_reading_costs_no_square() {
        let n = 20_000;
        let prefixed_attrs: String = (0..MAX_ATTRIBUTES)
            .map(|k| format!(" p:a{k}=\"1\""))
            .collect();
        let deep = format!(
            "<MPD xmlns:p=\"urn:p\">{}{}</MPD>",
            format!("<x{prefixed_attrs}>").repeat(MAX_DEPTH - 1),
            "</x>".repeat(MAX_DEPTH - 1)
        );
        let docs = [
            format!("<MPD><!-- {} --></MPD>", "- ".repeat(n)),
            format!("<MPD a=\"{}\"/>", "a".repeat(MAX_ATTRIBUTE_LINE - 16)),
            format!("<MPD>{}</MPD>", " ".repeat(n)),
            format!("<MPD>{}</MPD>", "&amp;".repeat(n)),
            format!("<MPD>{}</MPD>", "&#x41;".repeat(n)),
            format!("<MPD>{}</MPD>", "<a/>".repeat(MAX_ELEMENTS - 1)),
            format!("<MPD>{}</MPD>", "<!-- x -->".repeat(n)),
            format!("<MPD>{}</MPD>", "<![CDATA[x]]>".repeat(n)),
            format!("<MPD>{}</MPD>", "<?pi x?>".repeat(n)),
            format!("<MPD>{}", "&".repeat(n)),
            format!("<MPD>{}", "&a".repeat(n)),
            format!("<MPD><!-- {}", "-".repeat(n)),
            format!("<MPD a=\"{}", "x".repeat(n)),
            format!("<MPD {}/>", "a ".repeat(n)),
            deep,
            fixture("basic", "manifest.mpd"),
        ];
        for d in &docs {
            let mut work = 0;
            let _ = read_xml(d, &mut work);
            assert!(
                work <= 8 * d.len() as u64 + 64,
                "{} bytes looked at {work} times",
                d.len()
            );
        }
    }

    #[test]
    fn nothing_makes_dash_panic() {
        let bits = [
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>",
            "<!DOCTYPE",
            "<!--",
            "-->",
            "<![CDATA[",
            "]]>",
            "<MPD",
            "</MPD>",
            "<Period",
            "</Period>",
            "<AdaptationSet",
            "</AdaptationSet>",
            "<Representation",
            "</Representation>",
            "<SegmentTemplate",
            "<SegmentList",
            "<SegmentURL",
            "<SegmentTimeline",
            "<S",
            "<BaseURL",
            "</BaseURL>",
            "<ContentProtection",
            "/>",
            ">",
            "xmlns=\"urn:mpeg:dash:schema:mpd:2011\"",
            "xmlns:yt=\"http://youtube.com/yt/2012/10/10\"",
            "type=\"static\"",
            "type=\"dynamic\"",
            "mimeType=\"video/mp4\"",
            "mimeType=\"audio/mp4\"",
            "mimeType=\"text/vtt\"",
            "codecs=\"avc1.4d401f\"",
            "codecs=\"mp4a.40.2\"",
            "width=\"1280\"",
            "height=\"720\"",
            "frameRate=\"30\"",
            "bandwidth=\"1000000\"",
            "id=\"v1\"",
            "lang=\"en\"",
            "media=\"s-$Number$.m4s\"",
            "media=\"s-$Time%05d$-$Bandwidth$-$RepresentationID$.m4s\"",
            "initialization=\"i-$Number%$.m4s\"",
            "duration=\"4\"",
            "timescale=\"0\"",
            "d=\"4\"",
            "r=\"-1\"",
            "r=\"9223372036854775807\"",
            "mediaPresentationDuration=\"PT1H2M3.5S\"",
            "yt:contentLength=\"123\"",
            "&amp;",
            "&bad;",
            "&#x41;",
            "\"",
            "'",
            "=",
            " ",
            "\n",
            ":",
            "$",
            "%",
        ];
        let url = Url::parse("https://cdn.test/v/stream.mpd").unwrap();
        let mut seed: u64 = 0x517C_C1B7_2722_0A95;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..20_000 {
            let n = (next() % 45) as usize;
            let mut text = String::new();
            for _ in 0..n {
                text.push_str(bits[(next() % bits.len() as u64) as usize]);
            }
            let bytes: Vec<u8> = (0..(next() % 80)).map(|_| next() as u8).collect();
            for t in [text, String::from_utf8_lossy(&bytes).into_owned()] {
                let _ = Dash::parse(&t, &url);
                let _ = parse_xml(&t);
                let _ = unescape_xml(&t, &mut 0);
                let _ = iso_seconds(Some(&t));
                let mut budget = Budget::default();
                let _ = prepare_template(&t, Some("v$1"), &["Number", "Time"], &mut budget)
                    .map(|p| fill(&p, &["Number", "Time"], false));
            }
        }
    }
}
