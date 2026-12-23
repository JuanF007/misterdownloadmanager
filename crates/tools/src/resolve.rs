//! What a page holds, by `yt-dlp -J`: the title and the formats, turned into the few choices a
//! person picks from (one per resolution, plus audio only), as IDM's video panel offers them.

use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

use crate::proc::{self, ProcError};

#[derive(Clone, Debug, PartialEq)]
pub struct Video {
    pub title: String,
    /// Seconds.
    pub duration: Option<f64>,
    pub formats: Vec<Format>,
    /// The uploader's subtitles, by name (#68).
    pub subtitles: Vec<Track>,
    /// The site's automatic captions (speech recognition, and their machine translations).
    pub automatic: Vec<Track>,
    /// The language the video is spoken in, when the site says (`en`, `pt-BR`).
    pub language: Option<String>,
    /// A plain file at this address, not a page or a stream (yt-dlp's `direct`). yt-dlp says
    /// nothing of its size then: the server is asked (`needs_size`, #320).
    pub direct: bool,
    /// yt-dlp said it had no JavaScript runtime for the site's qualities (#852,
    /// [`proc::missing_js_runtime`]): YouTube's list is short without one.
    pub needs_js_runtime: bool,
    /// yt-dlp had no reader for the site (its `extractor_key` is `Generic`, or `HTML5MediaEmbed`
    /// for a page's plain `<video>`), or the title is the one the page declares (#1076): it is
    /// the page's own, the frame's for a player embedded in another site's page (#1351), not one
    /// a site's reader knows the video by.
    pub page_titled: bool,
    /// The formats yt-dlp itself picks for the page by default (its `format_id` beside them:
    /// `401+251-7`), when it says: whose sound is the one a page that doesn't say which
    /// language is its original comes with (#1961).
    pub picked: Vec<String>,
    /// The page names a picture of the video ([`crate::cover::candidates`]), which Thumbnail only
    /// saves (#3524).
    pub thumbnail: bool,
}

impl Video {
    /// A plain file whose size nobody has said yet.
    pub fn needs_size(&self) -> bool {
        self.direct && self.formats.iter().all(|f| f.size.is_none())
    }

    /// The formats whose size nobody said, each a plain file at an address its server can be
    /// asked about (#2199): their index, address and headers.
    pub fn sizes_to_ask(&self) -> Vec<(usize, String, Headers)> {
        self.formats
            .iter()
            .enumerate()
            .filter(|(_, f)| f.size.is_none())
            .filter_map(|(i, f)| f.address.clone().map(|(a, h)| (i, a, h)))
            .collect()
    }

    /// The size the server of format `index` said: exact.
    pub fn set_format_size(&mut self, index: usize, size: u64) {
        if let Some(f) = self.formats.get_mut(index) {
            f.size = Some(size);
            f.approx = false;
        }
    }

    /// The size the file's server said.
    pub fn set_size(&mut self, size: u64) {
        for f in &mut self.formats {
            f.size = Some(size);
            f.approx = false;
        }
    }
}

/// One language of subtitles a page has (#68).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    /// yt-dlp's language code, what `--sub-langs` takes (`en`, `pt-BR`, `en-orig`).
    pub code: String,
    /// The site's name for it, else the code.
    pub name: String,
}

/// The HTTP headers yt-dlp sends for a format (name, value).
pub type Headers = Vec<(String, String)>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Format {
    pub id: String,
    pub ext: String,
    pub height: Option<u32>,
    /// The picture's width, when the site says: with the height, whether the video stands
    /// upright (a phone's reel, whose 1080 is its width).
    pub width: Option<u32>,
    pub fps: Option<f64>,
    pub video: bool,
    pub audio: bool,
    /// Bytes, exact or estimated ([`Format::approx`]).
    pub size: Option<u64>,
    /// The size is an estimate: the site's own guess (`filesize_approx`), or the bitrate times
    /// the length; not the bytes that will come (#801).
    pub approx: bool,
    /// Kbit/s, when the site says (a stream's variants differ by it alone).
    pub tbr: Option<f64>,
    /// Comes as an HLS stream (yt-dlp's `protocol` `m3u8`, `m3u8_native`): its pieces make a
    /// proper file only once ffmpeg has put them into one (#569).
    pub hls: bool,
    /// yt-dlp's codecs (`av01.0.13M.08`, `opus`; `none` for the one that isn't there), when said.
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    /// yt-dlp's `dynamic_range` when not SDR: `HDR10`, `HDR10+`, `HDR12`, `HLG`, `DV` (#755).
    pub range: Option<String>,
    /// yt-dlp's `language_preference` (YouTube's original sound is above its dubs), `quality`
    /// and `audio_channels`: the first things its sorter weighs for the sound (`ba`).
    pub language_preference: Option<f64>,
    pub quality: Option<f64>,
    pub channels: Option<f64>,
    /// yt-dlp's `preference`: the site's own ranking, weighed before anything else.
    pub preference: Option<f64>,
    /// The language its sound is in, when the site says (`en`, `de`, `pt-BR`; #1961): YouTube's
    /// dubbed tracks are each their own format. None for one a selector can't name
    /// ([`language_code`]).
    pub language: Option<String>,
    /// Where a plain file of a format whose size yt-dlp didn't say is (#2199: Instagram's), and
    /// the headers yt-dlp would send for it: its server is asked the size
    /// ([`Video::sizes_to_ask`]). None for a stream (HLS, DASH) or one whose size is known or
    /// estimated.
    pub address: Option<(String, Headers)>,
}

/// One line of the choice list: what to show and what to ask yt-dlp for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub label: String,
    /// yt-dlp's `-f` selector: for a video or the sound as the site has it, the very formats the
    /// line was sized from (`401+251`), then, should the page no longer offer them, the nearest
    /// (#801).
    pub selector: String,
    /// The container of the result (for the file name).
    pub ext: String,
    /// The bytes of every stream it downloads (a video's picture and sound), or a conversion's
    /// estimate.
    pub size: Option<u64>,
    /// [`Choice::size`] is an estimate (shown as "~532 MB").
    pub approx: bool,
    /// The picture's height in pixels; none for the sound, or a file known only by its type.
    pub height: Option<u32>,
    /// Frames a second, rounded (`60`, `30`, `24`), when the site says.
    pub fps: Option<u32>,
    /// The picture's codec as people name it (`AV1`, `VP9`, `H.264`; [`codec_name`]).
    pub codec: Option<String>,
    /// `HDR` or `Dolby Vision`; `SDR` only beside an HDR line of the same height (#755).
    pub range: Option<String>,
    /// The sound's bitrate in kbit/s (the sound as the site has it, an MP3 at a constant one).
    pub kbps: Option<u32>,
    /// The language of the sound it downloads (#1961), when the page has several
    /// ([`sound_languages`]); none for a page with one.
    pub language: Option<String>,
}

#[derive(Deserialize)]
struct RawVideo {
    title: Option<String>,
    duration: Option<f64>,
    /// None when yt-dlp lists no formats: a video of one file, which the answer itself then
    /// describes (its `url`, `format_id`, `ext`: [`parse`]).
    #[serde(default)]
    formats: Option<Vec<RawFormat>>,
    /// The file's address, in an answer that is its one format.
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    subtitles: Option<std::collections::BTreeMap<String, Vec<RawSub>>>,
    #[serde(default)]
    automatic_captions: Option<std::collections::BTreeMap<String, Vec<RawSub>>>,
    language: Option<String>,
    /// The formats yt-dlp picked by default (`401+251-7`).
    #[serde(default)]
    format_id: Option<String>,
    /// `null` from some extractors (Wikimedia Commons'): not a plain file.
    #[serde(default)]
    direct: Option<bool>,
    extractor_key: Option<String>,
    #[serde(default)]
    thumbnail: serde_json::Value,
    #[serde(default)]
    thumbnails: serde_json::Value,
}

impl RawVideo {
    /// The answer's pictures alone, as [`crate::cover::candidates`] reads them.
    fn pictures(&mut self) -> serde_json::Value {
        serde_json::json!({
            "thumbnail": self.thumbnail.take(),
            "thumbnails": self.thumbnails.take(),
        })
    }
}

/// One file of a subtitle language (its formats: srt, vtt, json3…); only the name is read.
#[derive(Deserialize)]
struct RawSub {
    name: Option<String>,
}

/// Not subtitles, though yt-dlp lists them with them: a live stream's chat replay, comments
/// laid over the picture.
const NOT_SUBTITLES: [&str; 2] = ["live_chat", "danmaku"];

/// A page's subtitle languages, by name (the code when the site gives none).
fn tracks(raw: Option<std::collections::BTreeMap<String, Vec<RawSub>>>) -> Vec<Track> {
    let mut out: Vec<Track> = raw
        .unwrap_or_default()
        .into_iter()
        .filter(|(code, files)| !files.is_empty() && !NOT_SUBTITLES.contains(&code.as_str()))
        .map(|(code, files)| Track {
            name: files
                .iter()
                .find_map(|f| f.name.clone())
                .map(|n| n.trim().to_owned())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| code.clone()),
            code,
        })
        .collect();
    out.sort_by_key(|t| t.name.to_lowercase());
    out
}

/// Subtitle languages that come without names, as yt-dlp lists an HLS stream's (`de`, `und`):
/// what [`tracks`] makes of them (`crate::manifest`).
pub(crate) fn unnamed_tracks(codes: impl IntoIterator<Item = String>) -> Vec<Track> {
    tracks(Some(
        codes
            .into_iter()
            .map(|code| (code, vec![RawSub { name: None }]))
            .collect(),
    ))
}

/// The size of `duration` seconds at `tbr` kbit/s (kbit/s × 125 = bytes/s), as yt-dlp's
/// `filesize_from_tbr` reckons it: the same operations in the same order, so a stream's variants
/// come out the same whether yt-dlp listed them or MDM read the stream itself
/// (`crate::manifest`).
pub(crate) fn estimate(duration: f64, tbr: f64) -> u64 {
    (duration * tbr * 125.0) as u64
}

#[derive(Deserialize)]
struct RawFormat {
    format_id: String,
    ext: Option<String>,
    height: Option<u32>,
    #[serde(default)]
    width: Option<u32>,
    fps: Option<f64>,
    vcodec: Option<String>,
    acodec: Option<String>,
    #[serde(default, deserialize_with = "size")]
    filesize: Option<u64>,
    #[serde(default, deserialize_with = "size")]
    filesize_approx: Option<u64>,
    tbr: Option<f64>,
    protocol: Option<String>,
    dynamic_range: Option<String>,
    language_preference: Option<f64>,
    quality: Option<f64>,
    audio_channels: Option<f64>,
    preference: Option<f64>,
    language: Option<String>,
    /// yt-dlp leaves out DRM formats when it chooses (unless asked to allow them).
    #[serde(default)]
    has_drm: Option<serde_json::Value>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    http_headers: Option<std::collections::BTreeMap<String, String>>,
}

/// A size as yt-dlp gives it: a count of bytes, or nothing known. Wikimedia Commons' transcodes
/// come with a negative estimate (`filesize_approx: -79319`, its bitrate unknown), which made
/// the whole page unreadable ("it gave no video information"): no size then, as for any other
/// that isn't a positive number.
fn size<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    let v = Option::<serde_json::Value>::deserialize(d)?;
    Ok(v.and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_f64().filter(|f| *f > 0.0).map(|f| f as u64))
    })
    .filter(|n| *n > 0))
}

/// Whether `title` is only the last part of `page`'s address, which is what yt-dlp calls a video
/// on a site it has no page reader for (#345: on some servers that part is a long hash).
pub fn named_after_address(title: &str, page: &str) -> bool {
    let Some(last) = url::Url::parse(page).ok().and_then(|u| {
        u.path_segments()
            .and_then(|mut p| p.next_back().map(str::to_owned))
    }) else {
        return false;
    };
    let last = percent_encoding::percent_decode_str(&last).decode_utf8_lossy();
    let stem = last.rsplit_once('.').map_or(last.as_ref(), |(s, _)| s);
    !stem.is_empty() && title.trim() == stem
}

/// yt-dlp's `-J` answer with the real type of a file a server's program sends (#695): yt-dlp
/// takes a plain file's extension from its address (`stream.php?file=x.mp4` → `php`), lists it
/// so ("PHP") and then refuses to save it ("The extracted extension (php) is unusual and will
/// be skipped for safety reasons"). Such a format's extension is the one MDM names the file with
/// (`mdm_engine::naming`): its address's `file=` value's, else the server's type, which yt-dlp
/// gives a plain file as its format id (`video/mp4` → `mp4`). The answer is given as it came
/// when nothing in it is such a format, or it isn't JSON.
pub fn typed_scripts(json: Vec<u8>) -> Vec<u8> {
    let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(&json) else {
        return json;
    };
    let mut changed = retype(&mut v);
    for list in ["formats", "requested_formats", "requested_downloads"] {
        if let Some(fs) = v.get_mut(list).and_then(serde_json::Value::as_array_mut) {
            for f in fs {
                changed |= retype(f);
            }
        }
    }
    match changed {
        true => serde_json::to_vec(&v).unwrap_or(json),
        false => json,
    }
}

/// [`typed_scripts`] for one format (or the chosen one's fields at the top): true when its
/// extension, a program's or a page's, became its file's type's.
fn retype(f: &mut serde_json::Value) -> bool {
    use mdm_engine::naming;
    let Some(ext) = f.get("ext").and_then(serde_json::Value::as_str) else {
        return false;
    };
    let ext = ext.to_ascii_lowercase();
    if !naming::SCRIPT_EXTENSIONS.contains(&ext.as_str())
        && !naming::PAGE_EXTENSIONS.contains(&ext.as_str())
    {
        return false;
    }
    let text = |k: &str| f.get(k).and_then(serde_json::Value::as_str).unwrap_or("");
    // The `file=` value's own extension, when the address has one.
    let from_address = url::Url::parse(text("url")).ok().and_then(|u| {
        let name = naming::address_name(&u);
        let (_, e) = name.rsplit_once('.')?;
        (!naming::is_script_name(&name) && naming::is_typed_extension(e))
            .then(|| e.to_ascii_lowercase())
    });
    // A plain file's format id is its type's subtype, as is or after an `f` (yt-dlp 2026.10:
    // `fmp4` for video/mp4; `webm`, `mpeg`): sound first when it has no picture.
    let id = text("format_id").to_ascii_lowercase();
    let vcodec = text("vcodec").to_ascii_lowercase();
    let acodec = text("acodec").to_ascii_lowercase();
    let families = match vcodec.as_str() {
        "none" => ["audio", "video"],
        _ => ["video", "audio"],
    };
    let from_type = || {
        [Some(id.as_str()), id.strip_prefix('f')]
            .into_iter()
            .flatten()
            .find_map(|subtype| {
                families
                    .iter()
                    .find_map(|k| naming::type_extension(&format!("{k}/{subtype}")))
            })
            .map(str::to_owned)
    };
    let from_declared_ext = || {
        let keys = match vcodec.as_str() {
            "none" => ["audio_ext", "video_ext"],
            _ => ["video_ext", "audio_ext"],
        };
        keys.iter().find_map(|k| {
            let e = text(k).trim();
            (!e.is_empty() && !e.eq_ignore_ascii_case("none") && naming::is_typed_extension(e))
                .then(|| e.to_ascii_lowercase())
        })
    };
    let from_protocol = || {
        text("protocol")
            .to_ascii_lowercase()
            .contains("m3u8")
            .then(|| "mp4".to_owned())
    };
    let from_codec = || codec_extension(&vcodec, &acodec).map(str::to_owned);
    let from_media_shape = || {
        let has_dim = |k: &str| {
            f.get(k)
                .and_then(serde_json::Value::as_u64)
                .is_some_and(|n| n > 0)
        };
        (has_dim("height") || has_dim("width")).then(|| "mp4".to_owned())
    };
    match from_address
        .or_else(from_type)
        .or_else(from_declared_ext)
        .or_else(from_protocol)
        .or_else(from_codec)
        .or_else(from_media_shape)
    {
        Some(e) => {
            f["ext"] = serde_json::Value::String(e);
            true
        }
        None => false,
    }
}

/// Container extension inferred from yt-dlp's `vcodec`/`acodec` when `ext` was a script name.
fn codec_extension(vcodec: &str, acodec: &str) -> Option<&'static str> {
    let known = |c: &str| !c.is_empty() && c != "none" && c != "unknown";
    if known(vcodec) {
        if vcodec.starts_with("vp8") || vcodec.starts_with("vp9") || vcodec.starts_with("vp09") {
            return Some("webm");
        }
        if vcodec.starts_with("avc")
            || vcodec.starts_with("h264")
            || vcodec.starts_with("hev")
            || vcodec.starts_with("hvc")
            || vcodec.starts_with("hevc")
            || vcodec.starts_with("mp4v")
            || vcodec.starts_with("av01")
            || vcodec.starts_with("av1")
        {
            return Some("mp4");
        }
    } else if vcodec == "none" && known(acodec) {
        if acodec.starts_with("mp4a") || acodec.starts_with("aac") {
            return Some("m4a");
        }
        if acodec.starts_with("mp3") {
            return Some("mp3");
        }
        if acodec.starts_with("opus") || acodec.starts_with("vorbis") {
            return Some("ogg");
        }
        if acodec.starts_with("flac") {
            return Some("flac");
        }
    }
    None
}

/// yt-dlp's readers that know a video only from the page it is on, so its title is the page's
/// own: the generic one, and the one for a page's plain `<video>`/`<audio>` (`HTML5MediaEmbed`,
/// #1351: a player in a frame as often as not).
fn page_reader(extractor_key: &str) -> bool {
    ["Generic", "HTML5MediaEmbed"]
        .iter()
        .any(|k| extractor_key.eq_ignore_ascii_case(k))
}

/// Parse `yt-dlp -J` output.
pub fn parse(json: &[u8]) -> Option<Video> {
    let mut raw: RawVideo = serde_json::from_slice(json).ok()?;
    let thumbnail = !crate::cover::candidates(&raw.pictures()).is_empty();
    // A video of one file is its own format (#1458): yt-dlp lists no `formats` then and leaves
    // that one's `url`, `format_id` and `ext` in the answer itself, as for a plain file whose
    // server doesn't say it is a video (`application/octet-stream`). Read as an empty list, it
    // was "No video this can download on that page".
    let formats = match raw.formats.take() {
        Some(list) => list,
        None if raw.url.as_deref().is_some_and(|u| !u.is_empty()) => {
            serde_json::from_slice::<RawFormat>(json)
                .ok()
                .into_iter()
                .collect()
        }
        None => Vec::new(),
    };
    // yt-dlp: "none" means the stream isn't there; a missing codec is just unknown (plain
    // files on generic sites carry both).
    let has = |c: &Option<String>| c.as_deref() != Some("none");
    // An HLS stream's variants give their bitrate (BANDWIDTH) but no size, though yt-dlp knows
    // the duration: about bitrate × duration (kbit/s × 125 = bytes/s), as IDM shows it. A live
    // stream has no duration, and stays without one. Never for a plain file, whose server says
    // its exact size (`needs_size`, #320).
    let duration = raw
        .duration
        .filter(|d| d.is_finite() && *d > 0.0 && raw.direct != Some(true));
    let estimate = |tbr: Option<f64>| {
        let tbr = tbr.filter(|t| t.is_finite() && *t > 0.0)?;
        Some(estimate(duration?, tbr))
    };
    Some(Video {
        title: raw.title.unwrap_or_else(|| "video".into()),
        duration: raw.duration,
        formats: formats
            .into_iter()
            // yt-dlp never chooses a DRM format (`has_drm` true; "maybe" it still tries).
            .filter(|f| f.has_drm.as_ref().and_then(serde_json::Value::as_bool) != Some(true))
            .map(|f| {
                let size = f.filesize.or(f.filesize_approx).or_else(|| estimate(f.tbr));
                // A plain file yt-dlp gave no size for: its server can say (#2199).
                let plain = matches!(f.protocol.as_deref(), None | Some("http" | "https"));
                let address = f
                    .url
                    .filter(|u| {
                        size.is_none()
                            && plain
                            && url::Url::parse(u)
                                .is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
                    })
                    .map(|u| (u, f.http_headers.unwrap_or_default().into_iter().collect()));
                Format {
                    video: has(&f.vcodec),
                    audio: has(&f.acodec),
                    id: f.format_id,
                    ext: f.ext.unwrap_or_default(),
                    height: f.height,
                    width: f.width,
                    fps: f.fps.filter(|x| x.is_finite() && *x > 0.0),
                    approx: f.filesize.is_none(),
                    size,
                    address,
                    tbr: f.tbr,
                    hls: f.protocol.as_deref().is_some_and(|p| p.contains("m3u8")),
                    vcodec: f.vcodec,
                    acodec: f.acodec,
                    // SDR is none: what a stream's own playlist (`crate::manifest`) says too.
                    range: f.dynamic_range.filter(|r| !r.eq_ignore_ascii_case("SDR")),
                    language_preference: f.language_preference,
                    quality: f.quality,
                    channels: f.audio_channels,
                    preference: f.preference,
                    language: f.language.as_deref().and_then(language_code),
                }
            })
            .collect(),
        subtitles: tracks(raw.subtitles),
        automatic: tracks(raw.automatic_captions),
        language: raw.language,
        direct: raw.direct == Some(true),
        needs_js_runtime: false,
        page_titled: raw.extractor_key.as_deref().is_some_and(page_reader),
        picked: raw
            .format_id
            .as_deref()
            .map(|ids| ids.split('+').map(|i| i.trim().to_owned()).collect())
            .unwrap_or_default(),
        thumbnail,
    })
}

/// A subtitle language offered in the video window (#68).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubChoice {
    pub code: String,
    pub name: String,
    /// The site's automatic captions, not the uploader's.
    pub automatic: bool,
}

/// The subtitle languages to offer, the uploader's first (all of them), then the automatic
/// captions that are worth a place: the ones in the language spoken (YouTube marks them
/// `-orig`), and their translations into `wanted` (the interface language) and English. A
/// site's automatic list holds a translation into every language it knows, a hundred and more:
/// offered whole, the list would be useless.
pub fn sub_choices(v: &Video, wanted: &str) -> Vec<SubChoice> {
    let mut out: Vec<SubChoice> = v
        .subtitles
        .iter()
        .map(|t| SubChoice {
            code: t.code.clone(),
            name: t.name.clone(),
            automatic: false,
        })
        .collect();
    // `pt-BR` and `pt` are the same language here.
    let base = |c: &str| c.split(['-', '_']).next().unwrap_or(c).to_ascii_lowercase();
    let spoken = v.language.as_deref().map(base);
    let worth = |t: &Track| {
        t.code.ends_with("-orig")
            || spoken.as_deref() == Some(base(&t.code).as_str())
            || base(&t.code) == base(wanted)
            || base(&t.code) == "en"
    };
    for t in v.automatic.iter().filter(|t| worth(t)) {
        // The uploader's own in that language is the better one.
        if v.subtitles.iter().any(|u| u.code == t.code) {
            continue;
        }
        out.push(SubChoice {
            code: t.code.clone(),
            name: t.name.clone(),
            automatic: true,
        });
    }
    out
}

/// The subtitles "Subtitles only" saves when none are chosen yet (#2731), of those offered
/// (`subs`, in [`sub_choices`]' order): the interface's language `wanted` when the video has it
/// (the uploader's own before the automatic captions; the exact code before a variant of it,
/// `pt-PT` for `pt`), else the video's own language (`spoken`, yt-dlp's `language`), else the
/// first one listed. None when none are offered. The Download video window and the browser's
/// video button both pick with it.
pub fn subs_only_pick<'a>(
    subs: &'a [SubChoice],
    wanted: &str,
    spoken: Option<&str>,
) -> Option<&'a SubChoice> {
    let base = |c: &str| c.split(['-', '_']).next().unwrap_or(c).to_ascii_lowercase();
    let find = |lang: &str| {
        let exact = |automatic: bool| {
            subs.iter()
                .find(|s| s.automatic == automatic && s.code.eq_ignore_ascii_case(lang))
        };
        let near = |automatic: bool| {
            subs.iter()
                .find(|s| s.automatic == automatic && base(&s.code) == base(lang))
        };
        exact(false)
            .or_else(|| near(false))
            .or_else(|| exact(true))
            .or_else(|| near(true))
    };
    let named = |lang: &&str| !lang.trim().is_empty();
    Some(wanted)
        .filter(named)
        .and_then(find)
        .or_else(|| spoken.filter(named).and_then(find))
        .or_else(|| subs.first())
}

/// A page that lists videos (#69): a playlist, a channel, an album; what one look-up says of
/// it. Its videos are listed afterwards, streamed (`crate::playlist`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListPage {
    pub title: String,
    /// How many videos, when the site says (a playlist does, a channel doesn't).
    pub total: Option<u64>,
}

/// What a page is: one video, or a list of them.
#[derive(Clone, Debug, PartialEq)]
pub enum Looked {
    Video(Video),
    List(ListPage),
}

#[derive(Deserialize)]
struct RawKind {
    #[serde(rename = "_type")]
    kind: Option<String>,
    title: Option<String>,
    playlist_count: Option<u64>,
}

/// Parse `yt-dlp -J` output: a video, or a list's first page (`_type: playlist`).
pub fn parse_looked(json: &[u8]) -> Option<Looked> {
    let kind: RawKind = serde_json::from_slice(json).ok()?;
    if kind.kind.as_deref() == Some("playlist") {
        return Some(Looked::List(ListPage {
            title: kind
                .title
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "playlist".into()),
            total: kind.playlist_count,
        }));
    }
    parse(json).map(Looked::Video)
}

/// How long one yt-dlp look-up may take. `proc::look_up` may run it twice (the second time
/// without the cookies, #352).
pub const LOOK_UP_TIMEOUT: Duration = Duration::from_secs(90);

/// Look `url` up with yt-dlp: one video (`--no-playlist`: a video in a playlist is that video),
/// or, for a page that is a list, only what it is and its first entry, flat (#69: never every
/// video of a 6,000-long playlist at once; `--flat-playlist -I 1:1` doesn't change a video's
/// look-up). yt-dlp's warnings stay on: the one saying it has no JavaScript runtime is how a
/// short YouTube list explains itself (#852, `Video::needs_js_runtime`).
pub fn look_up(exe: &Path, url: &str, browser: &proc::FromBrowser) -> Result<Looked, ProcError> {
    look_up_kept(exe, url, browser).map(|(looked, _)| looked)
}

/// [`look_up`], with yt-dlp's answer as it gave it: the browser's quality menu keeps it for the
/// download chosen there, which then doesn't read the page again (`video::Preloaded`).
///
/// A look-up that fails in a way another browser identity may fix is tried again as each of
/// the current browsers' User-Agents, then as yt-dlp's own, within [`LOOK_UP_TIMEOUT`]; the one
/// that worked is remembered for the site (`crate::agents`, #2559).
pub fn look_up_kept(
    exe: &Path,
    url: &str,
    browser: &proc::FromBrowser,
) -> Result<(Looked, proc::LookedUp), ProcError> {
    crate::agents::refresh_soon();
    let deadline = std::time::Instant::now() + LOOK_UP_TIMEOUT;
    let site = crate::agents::site_of(url);
    let first = browser.agent_for(url);
    let remembered = site.as_deref().and_then(crate::agents::remembered);
    let (list, source) = crate::agents::current();
    let (found, learned) = crate::agents::try_agents(
        first.as_deref(),
        remembered.as_deref(),
        &list.agents(),
        deadline,
        |pick, time| {
            let browser = proc::FromBrowser {
                agent: pick,
                ..browser.clone()
            };
            let said = match (&browser.agent, browser.agent_for(url)) {
                (_, None) => "yt-dlp's own".to_owned(),
                (proc::AgentPick::Given(_), Some(ua)) => format!("{source}: {ua}"),
                (_, Some(ua)) if browser.desktop_agent() == Some(ua.as_str()) => {
                    format!("the browser's: {ua}")
                }
                (_, Some(ua)) => format!("remembered for the site: {ua}"),
            };
            tracing::info!("video look-up's User-Agent, {said}");
            look_up_as(exe, url, &browser, time)
        },
    );
    if let Some(site) = &site {
        match &learned {
            crate::agents::Learned::Remember(ua) => crate::agents::remember(site, ua),
            crate::agents::Learned::Forget => crate::agents::forget(site),
            crate::agents::Learned::Nothing => {}
        }
    }
    found
}

/// One look-up of `url` as `browser` asks, within `time`.
fn look_up_as(
    exe: &Path,
    url: &str,
    browser: &proc::FromBrowser,
    time: Duration,
) -> Result<(Looked, proc::LookedUp), ProcError> {
    let mut args: Vec<String> = [
        "-J",
        "--no-playlist",
        "--flat-playlist",
        "--playlist-items",
        "1:1",
    ]
    .map(String::from)
    .to_vec();
    // Kept until yt-dlp has answered.
    let (theirs, _cookies) = browser.args(url)?;
    args.extend(theirs);
    let out = match proc::look_up(exe, &args, url, time) {
        Ok(out) => out,
        Err(ProcError::Failed { message, .. })
            if is_forbidden_lookup(&message) && browser.referer.is_some() =>
        {
            let mut with_fetch = args;
            if let Some(extra) = sec_fetch_args(url, browser.referer.as_deref()) {
                with_fetch.extend(extra);
                proc::look_up(exe, &with_fetch, url, time)?
            } else {
                return Err(ProcError::Failed {
                    tool: "yt-dlp".into(),
                    message,
                });
            }
        }
        Err(e) => return Err(e),
    };
    let mut looked = parse_looked(&out.json).ok_or_else(|| ProcError::Failed {
        tool: "yt-dlp".into(),
        message: "it gave no video information".into(),
    })?;
    if let Looked::Video(v) = &mut looked {
        v.needs_js_runtime = proc::missing_js_runtime(&out.warnings, proc::js_runtime_here(exe));
    }
    Ok((looked, out))
}

/// yt-dlp's own words for a refusal ("HTTP Error 403: Forbidden"), not any "403" in a message
/// (a video's id or title can hold one).
fn is_forbidden_lookup(message: &str) -> bool {
    message.contains("HTTP Error 403")
}

fn sec_fetch_args(url: &str, referer: Option<&str>) -> Option<Vec<String>> {
    let target = url::Url::parse(url).ok()?;
    let ref_url = referer.and_then(|r| url::Url::parse(r).ok());
    let site = mdm_engine::download::sec_fetch_site(ref_url.as_ref(), &target);
    Some(vec![
        "--add-header".to_owned(),
        format!("Sec-Fetch-Site:{site}"),
        "--add-header".to_owned(),
        "Sec-Fetch-Mode:no-cors".to_owned(),
        "--add-header".to_owned(),
        "Sec-Fetch-Dest:video".to_owned(),
    ])
}

/// Look `url` up as one video (a list is an error here).
pub fn resolve(exe: &Path, url: &str, browser: &proc::FromBrowser) -> Result<Video, ProcError> {
    match look_up(exe, url, browser)? {
        Looked::Video(v) => Ok(v),
        Looked::List(l) => Err(ProcError::Failed {
            tool: "yt-dlp".into(),
            message: format!("the address is a list of videos ({})", l.title),
        }),
    }
}

/// The audio choice's label starts with this (the app translates it).
pub const AUDIO_ONLY: &str = "Audio only";

/// The selector of Download video's "Subtitles only" choice (#2542): the subtitles chosen are
/// saved as files (`<name>.<language>.srt`, as beside a video), and no video or sound is
/// downloaded.
pub const SUBS_ONLY: &str = "subs:";
/// That choice's label (the app translates it).
pub const SUBS_ONLY_LABEL: &str = "Subtitles only";

/// A selector that saves only the subtitles ([`SUBS_ONLY`]).
pub fn subtitles_only(selector: &str) -> bool {
    selector == SUBS_ONLY
}

/// The selector of Download video's "Thumbnail only" choice (#3524): the video's picture is saved
/// as a file (`<name>.jpg`, [`crate::cover`]), and no video or sound is downloaded.
pub const THUMB_ONLY: &str = "thumb:";
/// That choice's label (the app translates it).
pub const THUMB_ONLY_LABEL: &str = "Thumbnail only";

/// A selector that saves only the video's picture ([`THUMB_ONLY`]).
pub fn thumbnail_only(selector: &str) -> bool {
    selector == THUMB_ONLY
}

/// The "Thumbnail only" choice (#3524). A JPEG in its name: what nearly every picture is saved as.
pub fn thumbnail_choice() -> Choice {
    Choice {
        label: THUMB_ONLY_LABEL.into(),
        selector: THUMB_ONLY.into(),
        ext: "jpg".into(),
        ..Default::default()
    }
}

/// Download video's lines that save no video or sound, after `choices` (when there is something
/// to download at all): "Thumbnail only" (#3524; the window says so when the page names no
/// picture), then "Subtitles only" (#2542) when the page has subtitles or automatic captions.
/// The browser's quality menu lists them apart, as lines of their own (`VideoPick::thumb_only`,
/// `VideoPick::subs_only`), not among the qualities.
pub fn with_lines_alone(mut choices: Vec<Choice>, v: &Video) -> Vec<Choice> {
    if !choices.is_empty() {
        choices.push(thumbnail_choice());
    }
    if !choices.is_empty() && (!v.subtitles.is_empty() || !v.automatic.is_empty()) {
        choices.push(Choice {
            label: SUBS_ONLY_LABEL.into(),
            selector: SUBS_ONLY.into(),
            ext: "srt".into(),
            ..Default::default()
        });
    }
    choices
}
/// The sound as the site has it, not converted (#70): its label starts with this.
pub const AUDIO_ORIGINAL: &str = "Audio only original";

/// Opus and FLAC choices' selectors (#70): the best sound converted by ffmpeg (Opus as is when
/// it already is Opus: yt-dlp then only moves it into an `.opus` file).
pub const OPUS: &str = "opus:";
pub const FLAC: &str = "flac:";

/// What an audio choice converts to: the file type, yt-dlp's `--audio-quality` if any, and the
/// sound it is made from (yt-dlp's `-f`: the best, or the best in a language, #1961).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioOut {
    pub format: &'static str,
    pub quality: Option<String>,
    /// `ba/b`, or `ba[language=de]/ba/b`: that language's best sound, else the best (the
    /// original's).
    pub sound: String,
}

/// The conversion an audio choice's selector asks for (MP3 #32, Opus and FLAC #70), its sound's
/// language after it when the page has several (`mp3:320[language=de]`, #1961); none for a video
/// or the original sound.
pub fn audio_conversion(selector: &str) -> Option<AudioOut> {
    let (base, language) = conversion_parts(selector)?;
    let sound = match language {
        Some(filter) => format!("ba{filter}/ba/b"),
        None => "ba/b".to_owned(),
    };
    if let Some(q) = mp3_quality(base) {
        return Some(AudioOut {
            format: "mp3",
            quality: Some(q),
            sound,
        });
    }
    let format = match base {
        OPUS => "opus",
        FLAC => "flac",
        _ => return None,
    };
    Some(AudioOut {
        format,
        quality: None,
        sound,
    })
}

/// A conversion's selector cut into its own (`mp3:320`, `opus:`) and its language's filter
/// (`[language=de]`, `[language^=de]`), when that is the only thing after it. None for a selector
/// that is neither.
fn conversion_parts(selector: &str) -> Option<(&str, Option<&str>)> {
    let (base, filter) = match selector.find('[') {
        Some(i) => (&selector[..i], Some(&selector[i..])),
        None => (selector, None),
    };
    if !(base.starts_with(MP3) || base == OPUS || base == FLAC) {
        return None;
    }
    match filter {
        None => Some((base, None)),
        Some(f) if filter_language(f).is_some() => Some((base, Some(f))),
        Some(_) => None,
    }
}

/// The language a filter names: `[language=de]` (that very track) or `[language^=de]` (any of
/// that language, `de-DE` too); none for anything else.
fn filter_language(filter: &str) -> Option<&str> {
    let code = filter
        .strip_prefix("[language^=")
        .or_else(|| filter.strip_prefix("[language="))?
        .strip_suffix(']')?;
    language_code(code).map(|_| code)
}

/// A sound's language as a format selector can name it (#1961): letters, digits and `-`, as
/// yt-dlp's codes are (`en`, `pt-BR`, `en-desc`); none for anything else (`und`, an empty one,
/// one with selector syntax in it).
pub fn language_code(code: &str) -> Option<String> {
    let code = code.trim();
    (!code.is_empty()
        && code.len() <= 24
        && !code.eq_ignore_ascii_case("und")
        && !code.eq_ignore_ascii_case("none")
        && code.starts_with(|c: char| c.is_ascii_alphabetic())
        && code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
    .then(|| code.to_owned())
}

/// The filter that picks a sound in `code` (#1961): that very track (`[language=pt-BR]`), or,
/// `loose`, any of its language (`[language^=pt]`: a preference in Options, `pt-BR` and `pt-PT`
/// alike). None when `code` is no language ([`language_code`]).
pub fn language_filter(code: &str, loose: bool) -> Option<String> {
    let code = language_code(code)?;
    Some(match loose {
        true => format!("[language^={}]", base_language(&code)),
        false => format!("[language={code}]"),
    })
}

/// A language's code without its region or script (`pt` of `pt-BR`), lower case.
pub fn base_language(code: &str) -> String {
    code.split(['-', '_'])
        .next()
        .unwrap_or(code)
        .to_ascii_lowercase()
}

/// `selector` taking its sound in the language `filter` names first (#1961), as it was
/// otherwise: each alternative that takes the best sound (`bv*+ba`, `ba`) is tried with the
/// filter first (`bv*+ba[language=de]/bv*+ba`), and a conversion gets it after it
/// (`mp3:320[language=de]`). A page without that language comes with the sound it had before,
/// the original's. Formats named by their ID, and the best files of both, are left as they are.
pub fn with_language(selector: &str, filter: &str) -> String {
    if filter_language(filter).is_none() {
        return selector.to_owned();
    }
    if let Some((base, _)) = conversion_parts(selector) {
        return format!("{base}{filter}");
    }
    let mut out: Vec<String> = Vec::new();
    for alt in selector.split('/') {
        let filtered = alt
            .split('+')
            .map(|part| {
                let (base, rest) = part.find('[').map_or((part, ""), |i| part.split_at(i));
                let best_sound = matches!(base.trim(), "ba" | "ba*" | "bestaudio" | "bestaudio*");
                if best_sound && !rest.contains("[language") {
                    format!("{base}{filter}{rest}")
                } else {
                    part.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("+");
        for a in [filtered, alt.to_owned()] {
            if !out.contains(&a) {
                out.push(a);
            }
        }
    }
    out.join("/")
}

/// An MP3 choice's selector: `mp3:<kbps>`, the best sound converted to MP3 by ffmpeg at that
/// constant bitrate, or `mp3:0` at its best variable one (`VideoJob::start`; #32).
pub const MP3: &str = "mp3:";

/// The MP3 bitrates offered, best first.
pub const MP3_RATES: [u32; 4] = [320, 256, 192, 128];

/// yt-dlp's `--audio-quality` for an MP3 choice's `<kbps>` (`MP3`): `0` (the best variable
/// bitrate) or a bitrate MDM offers, written exactly (`192`, not `+192` or `0192`); none for
/// anything else.
pub fn mp3_quality(selector: &str) -> Option<String> {
    let kbps = selector.strip_prefix(MP3)?;
    if kbps == "0" {
        return Some("0".into());
    }
    MP3_RATES
        .iter()
        .find(|k| k.to_string() == kbps)
        .map(|k| format!("{k}K"))
}

/// Containers that only ever hold sound.
fn audio_container(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "m4a" | "mp3" | "opus" | "aac" | "flac" | "wav" | "weba" | "oga" | "mka"
    )
}

/// The sound as the site has it: `ba`, or a choice's very format before it (`251/ba`, #801).
pub fn original_sound(selector: &str) -> bool {
    selector == "ba" || selector.ends_with("/ba")
}

/// A choice that saves only the sound (no picture to show subtitles on, #68).
pub fn is_audio(c: &Choice) -> bool {
    sound_only(&c.selector, &c.ext)
}

/// A selector and file type that save only the sound: a choice ([`is_audio`]) or a playlist's
/// quality (saved in the Music category's folder, #611).
pub fn sound_only(selector: &str, ext: &str) -> bool {
    original_sound(selector) || audio_conversion(selector).is_some() || audio_container(ext)
}

/// A choice whose file can hold subtitles put into it (yt-dlp's `--embed-subs` with SRT).
pub fn holds_subtitles(c: &Choice) -> bool {
    matches!(
        c.ext.to_ascii_lowercase().as_str(),
        "mp4" | "mkv" | "mov" | "m4v"
    )
}

/// Would merging (ffmpeg) bring a better video than the ones already carrying their sound (#351)?
/// YouTube's only such format is 360p, and without a JavaScript runtime yt-dlp often has none:
/// the list then holds the sound alone, so the window must say why.
pub fn needs_merging(v: &Video) -> bool {
    let best = |merging: bool| {
        v.formats
            .iter()
            .filter(|f| f.video && (merging || f.audio))
            .filter_map(|f| f.height)
            .max()
    };
    best(true) > best(false)
}

/// A format selector for yt-dlp without ffmpeg (#569): each of its "best" picks (`ba`,
/// `b[height=720]`) tried first among the formats that come as a file, then as it was. An HLS
/// stream's pieces are joined as they come: without ffmpeg to put them into the container they
/// were named for, YouTube's HLS sound is raw AAC under an `.mp4` name, which no player opens
/// as one. A merge (`bv*+ba`, which needs ffmpeg anyway) and a format named by its ID (the one
/// asked for) are left as they are.
pub fn without_remuxing(selector: &str) -> String {
    const BEST: [&str; 10] = [
        "b",
        "ba",
        "bv",
        "b*",
        "ba*",
        "bv*",
        "best",
        "bestaudio",
        "bestvideo",
        "best*",
    ];
    selector
        .split('/')
        .map(|alt| {
            let base = alt.split('[').next().unwrap_or(alt).trim();
            if BEST.contains(&base) && !alt.contains('+') && !alt.contains("protocol") {
                format!("{alt}[protocol!*=m3u8]/{alt}")
            } else {
                alt.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// yt-dlp's preference among picture codecs (its format sorter's `vcodec`, best highest): AV1,
/// VP9 profile 2, VP9, H.265, H.264, VP8, MPEG-4 and H.263, Theora; 1 for one it doesn't know,
/// 0 for none.
pub(crate) fn picture_rank(c: Option<&str>) -> u8 {
    let Some(c) = c else { return 1 };
    let c = c.to_ascii_lowercase();
    let any = |p: &[&str]| p.iter().any(|x| c.starts_with(x));
    match c.as_str() {
        "none" => 0,
        _ if any(&["av01", "av1"]) => 10,
        _ if any(&["vp9.2", "vp09.02", "vp9.02", "vp09.2"]) => 9,
        _ if any(&["vp9", "vp09"]) => 8,
        _ if any(&["h265", "x265", "hv", "hev"]) => 7,
        _ if any(&["h264", "x264", "avc"]) => 6,
        _ if any(&["vp8", "vp08"]) => 5,
        _ if any(&["mp4v", "h263"]) => 4,
        _ if any(&["theora"]) => 3,
        _ => 2,
    }
}

/// yt-dlp's preference among sound codecs (its sorter's `acodec`, best highest).
pub(crate) fn sound_rank(c: Option<&str>) -> u8 {
    let Some(c) = c else { return 1 };
    let c = c.to_ascii_lowercase();
    let any = |p: &[&str]| p.iter().any(|x| c.starts_with(x));
    match c.as_str() {
        "none" => 0,
        _ if any(&["flac", "alac"]) => 13,
        _ if any(&["wav", "aiff"]) => 12,
        _ if any(&["opus"]) => 11,
        _ if any(&["vorbis", "ogg"]) => 10,
        _ if any(&["aac"]) => 9,
        _ if any(&["m4", "mp4"]) => 8,
        _ if any(&["mp3"]) => 7,
        _ if any(&["ac4", "ac-4"]) => 6,
        _ if any(&["ec3", "eac3", "ec-3", "eac-3", "e-ac-3", "e-ac3"]) => 5,
        _ if any(&["ac3", "ac-3"]) => 4,
        _ if any(&["dts"]) => 3,
        _ => 2,
    }
}

/// A picture codec as people name it (#755): `AV1`, `VP9`, `H.265` (Dolby Vision's too),
/// `H.264`, `VP8`, `MPEG-4`, `H.263`, `Theora`; none when yt-dlp doesn't say, or names one
/// of its own.
pub fn codec_name(vcodec: Option<&str>) -> Option<&'static str> {
    let c = vcodec?.trim().to_ascii_lowercase();
    // Dolby Vision's names say the codec under it.
    if c.starts_with("dvh") {
        return Some("H.265");
    }
    if c.starts_with("dav1") {
        return Some("AV1");
    }
    if c.starts_with("dva") {
        return Some("H.264");
    }
    match picture_rank(Some(&c)) {
        10 => Some("AV1"),
        8 | 9 => Some("VP9"),
        7 => Some("H.265"),
        6 => Some("H.264"),
        5 => Some("VP8"),
        4 if c.starts_with("mp4v") => Some("MPEG-4"),
        4 => Some("H.263"),
        3 => Some("Theora"),
        _ => None,
    }
}

/// What a `[vcodec^=…]` filter takes for a picture codec as yt-dlp spells it (#1465): the codec's
/// own name before its profile (`av01` of `av01.0.13M.08`, `vp09` of `vp09.02.51.10`, `vp9`,
/// `avc1`, `hev1`), the way that site spells it again in a new look-up. None for none, or a name
/// a filter can't take unquoted.
fn vcodec_family(vcodec: Option<&str>) -> Option<&str> {
    let c = vcodec?.trim();
    let family = c.split('.').next().unwrap_or(c);
    (!family.is_empty()
        && !family.eq_ignore_ascii_case("none")
        && family
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'))
    .then_some(family)
}

/// yt-dlp's preference among dynamic ranges (its sorter's `hdr:12`, best highest).
fn range_rank(r: Option<&str>) -> u8 {
    match r.map(str::to_ascii_uppercase).as_deref() {
        Some("HDR12") => 6,
        Some("HDR10+") => 5,
        Some("HDR10") => 4,
        Some("HLG") => 3,
        Some("DV") => 2,
        _ => 1,
    }
}

/// A dynamic range as a line says it (#755): `HDR`, `Dolby Vision`; none for SDR (or unknown).
fn range_name(r: Option<&str>) -> Option<&'static str> {
    match r.map(str::to_ascii_uppercase).as_deref() {
        None | Some("SDR" | "") => None,
        Some("DV") => Some("Dolby Vision"),
        Some(_) => Some("HDR"),
    }
}

/// Whether yt-dlp's `-f` takes `id` as that format's ID: plain characters only (no selector
/// syntax), and none of the words it reads otherwise (`best`, `mp4`: the best of that type).
fn plain_id(id: &str) -> bool {
    const WORDS: [&str; 30] = [
        "b",
        "w",
        "best",
        "worst",
        "b*",
        "w*",
        "bv",
        "ba",
        "wv",
        "wa",
        "bestvideo",
        "bestaudio",
        "worstvideo",
        "worstaudio",
        "all",
        "mergeall",
        "3gp",
        "aac",
        "flv",
        "m4a",
        "mp3",
        "mp4",
        "ogg",
        "wav",
        "webm",
        "mov",
        "mkv",
        "opus",
        "flac",
        "m4v",
    ];
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !WORDS.contains(&id.to_ascii_lowercase().as_str())
}

/// `a` against `b` where a bigger value is better and the unknown is `default`.
fn more(a: Option<f64>, b: Option<f64>, default: f64) -> std::cmp::Ordering {
    a.unwrap_or(default).total_cmp(&b.unwrap_or(default))
}

/// The page's sounds alone, best first, as yt-dlp's `ba` takes them: the spoken language's
/// (YouTube's original before its dubs), the site's quality, channels, codec (Opus before AAC),
/// size, bitrate. Without ffmpeg one that comes as a file goes first (#569: an HLS one stays its
/// raw pieces).
fn sounds(v: &Video, can_merge: bool) -> Vec<&Format> {
    let mut out: Vec<&Format> = v.formats.iter().filter(|f| f.audio && !f.video).collect();
    out.sort_by(|a, b| {
        (can_merge || !b.hls)
            .cmp(&(can_merge || !a.hls))
            .then(more(b.preference, a.preference, 0.0))
            .then(more(b.language_preference, a.language_preference, -1.0))
            .then(more(b.quality, a.quality, -1.0))
            .then(more(b.channels, a.channels, 0.0))
            .then(sound_rank(b.acodec.as_deref()).cmp(&sound_rank(a.acodec.as_deref())))
            .then(b.size.unwrap_or(0).cmp(&a.size.unwrap_or(0)))
            .then(more(b.tbr, a.tbr, 0.0))
            .then(a.hls.cmp(&b.hls))
            .then(b.id.cmp(&a.id))
    });
    out
}

/// One video line before it is labelled: the format it downloads and what it shows.
struct Line<'a> {
    format: &'a Format,
    height: u32,
    fps: Option<u32>,
    codec: Option<&'static str>,
    range: Option<&'static str>,
}

/// A video line's words (#755, #1465): its height and the file it makes, then the picture's
/// codec, the frame rate and the range: `2160p MP4 · VP9 · 60 fps · HDR`. The file type alone
/// doesn't say the codec (every merged video is an MP4, whatever its picture), so both are said;
/// the codec only when yt-dlp names one MDM knows ([`codec_name`]).
fn video_label(
    height: u32,
    ext: &str,
    codec: Option<&str>,
    fps: Option<u32>,
    range: Option<&str>,
) -> String {
    let mut parts = vec![match ext.trim() {
        "" => format!("{height}p"),
        ext => format!("{height}p {}", ext.to_uppercase()),
    }];
    parts.extend(codec.map(str::to_owned));
    parts.extend(fps.map(|f| format!("{f} fps")));
    parts.extend(range.map(str::to_owned));
    parts.retain(|p| !p.is_empty());
    parts.join(" · ")
}

/// The video lines, best first: one for each height, frame rate, codec and range the page
/// offers (#755: AV1 and VP9 of one height, its HDR and SDR, are each their own), each the very
/// format it was sized from, merged with the best sound (`audio`) when ffmpeg is there (#801:
/// the size shown is the size that comes). Without ffmpeg only formats that carry both.
fn videos(v: &Video, can_merge: bool, audio: Option<&Format>) -> Vec<Choice> {
    lines_of(v, can_merge, audio, false)
}

/// The picture without its sound (#1735, the browser's "Video only, no sound"): one line for each
/// height, frame rate, codec and range the page offers as a picture alone (YouTube's DASH
/// formats, a stream's variants whose sound is a rendition of its own), best first, each that
/// very format and nothing merged with it: in its own file (`webm`, `mp4`), no sound in it.
/// Without ffmpeg (`can_merge` false) only those that come as a file: an HLS one's pieces need it.
/// None for a page whose pictures all carry their sound (taking it out would need a conversion).
pub fn silent_choices(v: &Video, can_merge: bool) -> Vec<Choice> {
    lines_of(v, can_merge, None, true)
}

/// [`videos`], or with `silent` [`silent_choices`]: the pictures alone, each its own format.
fn lines_of(v: &Video, can_merge: bool, audio: Option<&Format>, silent: bool) -> Vec<Choice> {
    let candidates = v.formats.iter().filter(|f| {
        f.video
            && f.height.is_some()
            && if silent {
                !f.audio && (can_merge || !f.hls)
            } else {
                can_merge || f.audio
            }
    });
    // The format that stands for a line: one that comes as a file (an HLS variant's size is
    // its peak bitrate's guess), with an exact size, the bigger; with ffmpeg, a picture alone
    // (merged with the best sound, not with its own).
    let better = |a: &Format, b: &Format| {
        (can_merge && !a.audio)
            .cmp(&(can_merge && !b.audio))
            .then(more(a.preference, b.preference, 0.0))
            .then((!a.hls).cmp(&!b.hls))
            .then((a.size.is_some() && !a.approx).cmp(&(b.size.is_some() && !b.approx)))
            .then(range_rank(a.range.as_deref()).cmp(&range_rank(b.range.as_deref())))
            .then(picture_rank(a.vcodec.as_deref()).cmp(&picture_rank(b.vcodec.as_deref())))
            .then(a.size.unwrap_or(0).cmp(&b.size.unwrap_or(0)))
            .then(more(a.tbr, b.tbr, 0.0))
            .then(a.id.cmp(&b.id))
    };
    let mut lines: Vec<Line> = Vec::new();
    for f in candidates {
        let line = Line {
            format: f,
            height: f.height.unwrap_or(0),
            fps: f.fps.map(|x| x.round() as u32).filter(|x| *x > 0),
            codec: codec_name(f.vcodec.as_deref()),
            range: range_name(f.range.as_deref()),
        };
        let same = |l: &Line| {
            l.height == line.height
                && l.fps == line.fps
                && l.codec == line.codec
                && l.range == line.range
                && ((can_merge && !silent) || l.format.ext == line.format.ext)
        };
        match lines.iter_mut().find(|l| same(l)) {
            Some(l) if better(f, l.format).is_gt() => *l = line,
            Some(_) => {}
            None => lines.push(line),
        }
    }
    // Best first, as yt-dlp sorts them: height, frame rate, HDR, codec, size.
    lines.sort_by(|a, b| {
        b.height
            .cmp(&a.height)
            .then(b.fps.cmp(&a.fps))
            .then(range_rank(b.format.range.as_deref()).cmp(&range_rank(a.format.range.as_deref())))
            .then(
                picture_rank(b.format.vcodec.as_deref())
                    .cmp(&picture_rank(a.format.vcodec.as_deref())),
            )
            .then(b.format.size.unwrap_or(0).cmp(&a.format.size.unwrap_or(0)))
            .then(a.format.id.cmp(&b.format.id))
    });
    // SDR said only where the same height has HDR too.
    let hdr: std::collections::HashSet<u32> = lines
        .iter()
        .filter(|l| l.range.is_some())
        .map(|l| l.height)
        .collect();
    lines
        .iter()
        .map(|l| {
            let f = l.format;
            let h = l.height;
            let range = l.range.or_else(|| hdr.contains(&h).then_some("SDR"));
            // With its sound: merged with the best one, unless it carries its own (none for the
            // picture alone).
            let sound = audio.filter(|_| can_merge && !f.audio && !silent);
            let exact = match sound {
                Some(a) => {
                    (plain_id(&f.id) && plain_id(&a.id)).then(|| format!("{}+{}", f.id, a.id))
                }
                None => plain_id(&f.id).then(|| f.id.clone()),
            };
            // Should the page no longer offer that very format (servers left out, #94; a new
            // look-up's other IDs), the nearest of that height in the codec the line names
            // (#1465: yt-dlp's best of a height is often another codec), then of any codec
            // rather than none.
            let same = l.codec.and(vcodec_family(f.vcodec.as_deref()));
            let near = match (can_merge, same) {
                // The picture alone: the nearest picture alone (`bv`), never one with sound.
                _ if silent => match same {
                    Some(v) => format!("bv[height={h}][vcodec^={v}]/bv[height={h}]"),
                    None => format!("bv[height={h}]"),
                },
                (true, Some(v)) => {
                    format!("bv*[height={h}][vcodec^={v}]+ba/bv*[height={h}]+ba/b[height={h}]")
                }
                (true, None) => format!("bv*[height={h}]+ba/b[height={h}]"),
                (false, Some(v)) => format!("b[height={h}][vcodec^={v}]/b[height={h}]"),
                (false, None) => format!("b[height={h}]"),
            };
            // Merged into an MP4; the picture alone (and any file without ffmpeg) in its own.
            let ext = if can_merge && !silent {
                "mp4".to_owned()
            } else {
                f.ext.clone()
            };
            // A site's sizes are its own to say: the most a u64 holds, never past it.
            let size = f
                .size
                .map(|s| s.saturating_add(sound.and_then(|a| a.size).unwrap_or(0)));
            let approx =
                f.approx || exact.is_none() || sound.is_some_and(|a| a.approx || a.size.is_none());
            Choice {
                label: video_label(h, &ext, l.codec, l.fps, range),
                selector: exact.map_or_else(|| near.clone(), |e| format!("{e}/{near}")),
                ext,
                size,
                approx,
                height: Some(h),
                fps: l.fps,
                codec: l.codec.map(str::to_owned),
                range: range.map(str::to_owned),
                kbps: None,
                language: None,
            }
        })
        .collect()
}

/// The most compatible choice's label starts with this (the app translates it, #1439).
pub const COMPATIBLE: &str = "Most compatible (H.264 + AAC)";

/// The most compatible choice (#1439): an H.264 picture with AAC sound, in an MP4.
pub fn is_compatible(c: &Choice) -> bool {
    c.label.starts_with(COMPATIBLE)
}

/// An H.264 picture (`avc1.64002A`, `avc3`, `h264`), not Dolby Vision's (`dva1`).
fn h264(vcodec: Option<&str>) -> bool {
    picture_rank(vcodec) == 6
}

/// AAC sound (`mp4a.40.2`, `aac`).
fn aac(acodec: Option<&str>) -> bool {
    acodec.is_some_and(|c| {
        let c = c.trim().to_ascii_lowercase();
        c.starts_with("mp4a") || c.starts_with("aac")
    })
}

/// yt-dlp's `-f` for the most compatible quality (#1439): the best H.264 picture joined to the
/// best AAC sound when ffmpeg is there (`can_merge`), else the best file carrying both; at most
/// `height` when given. A playlist's quality for every video, and a video's choice should the
/// page no longer offer the very formats it was sized from. Never a conversion: a page without
/// them has no such quality.
pub fn compatible_selector(can_merge: bool, height: Option<u32>) -> String {
    let at_most = height.map_or(String::new(), |h| format!("[height<={h}]"));
    let file = format!("b[vcodec^=avc][acodec^=mp4a]{at_most}");
    if can_merge {
        format!("bv[vcodec^=avc]{at_most}+ba[acodec^=mp4a]/{file}")
    } else {
        file
    }
}

/// Two choices that download the very same formats (`299+140/…`).
fn same_download(a: &Choice, b: &Choice) -> bool {
    a.selector.split('/').next() == b.selector.split('/').next()
}

/// The most compatible quality of video `v` ([`compatible`], #1439), whether its list has a line
/// of its own or the best line is that very download (`video-get -q compatible`).
pub fn compatible_choice(v: &Video, can_merge: bool) -> Option<Choice> {
    compatible(v, can_merge, &sounds(v, can_merge))
}

/// The most compatible choice (#1439): YouTube's best qualities are AV1 or VP9 with Opus sound,
/// which Premiere Pro, older TVs and some phones can't read even in an MP4. This is the tallest
/// H.264 picture the page has (SDR) with its best AAC sound (`sounds`, best first, as yt-dlp's
/// `ba` takes them; in stereo before surround), merged into an MP4; without ffmpeg, a file of
/// both that is an MP4 already. Labelled `Most compatible (H.264 + AAC) · 1080p`. None when the
/// page has no such pair: the streams are picked as they are, never converted.
fn compatible(v: &Video, can_merge: bool, sounds: &[&Format]) -> Option<Choice> {
    // The best AAC sound in stereo (or mono), what every player takes; surround (YouTube's 5.1
    // AAC beside its stereo one) only when there is no other.
    let aac_sounds = || sounds.iter().copied().filter(|a| aac(a.acodec.as_deref()));
    let sound = aac_sounds()
        .find(|a| a.channels.is_none_or(|c| c <= 2.0))
        .or_else(|| aac_sounds().next());
    let fits = |f: &&Format| {
        f.video
            && f.height.is_some()
            && f.range.is_none()
            && h264(f.vcodec.as_deref())
            && match f.audio {
                // A file of both: its own sound must be AAC, and without ffmpeg it is saved as
                // it comes.
                true => {
                    aac(f.acodec.as_deref()) && (can_merge || f.ext.eq_ignore_ascii_case("mp4"))
                }
                false => can_merge && sound.is_some(),
            }
    };
    // The tallest, then as a video line chooses among its formats: the frame rate, a picture
    // alone (merged with the AAC sound), one that comes as a file, of an exact size, the bigger.
    let f = v.formats.iter().filter(fits).max_by(|a, b| {
        a.height
            .cmp(&b.height)
            .then(more(a.fps, b.fps, 0.0))
            .then(more(a.preference, b.preference, 0.0))
            .then((!a.audio).cmp(&!b.audio))
            .then((!a.hls).cmp(&!b.hls))
            .then((a.size.is_some() && !a.approx).cmp(&(b.size.is_some() && !b.approx)))
            .then(a.size.unwrap_or(0).cmp(&b.size.unwrap_or(0)))
            .then(more(a.tbr, b.tbr, 0.0))
            .then(b.id.cmp(&a.id))
    })?;
    let h = f.height?;
    let sound = sound.filter(|_| !f.audio);
    let exact = match sound {
        Some(a) => (plain_id(&f.id) && plain_id(&a.id)).then(|| format!("{}+{}", f.id, a.id)),
        None => plain_id(&f.id).then(|| f.id.clone()),
    };
    let near = compatible_selector(can_merge, Some(h));
    Some(Choice {
        label: format!("{COMPATIBLE} · {h}p"),
        selector: exact
            .as_ref()
            .map_or_else(|| near.clone(), |e| format!("{e}/{near}")),
        ext: "mp4".into(),
        // As for the other lines: the most a u64 holds, never past it.
        size: f
            .size
            .map(|s| s.saturating_add(sound.and_then(|a| a.size).unwrap_or(0))),
        approx: f.approx || exact.is_none() || sound.is_some_and(|a| a.approx || a.size.is_none()),
        height: Some(h),
        fps: f.fps.map(|x| x.round() as u32).filter(|x| *x > 0),
        codec: Some("H.264".into()),
        range: None,
        kbps: None,
        language: None,
    })
}

/// The choices, best first: the video lines ([`videos`]), the most compatible one second
/// ([`compatible`], #1439), files known only by their type, then the sound: as the site has it
/// (each type it comes in), and converted to MP3, Opus or FLAC.
pub fn choices(v: &Video, can_merge: bool) -> Vec<Choice> {
    let sounds = sounds(v, can_merge);
    let best_audio = sounds.first().copied();
    let mut out = videos(v, can_merge, best_audio);
    // The one that plays everywhere (#1439), right after the best; not twice when the best is
    // that very download (a site whose every video is H.264 with AAC).
    if let Some(c) = compatible(v, can_merge, &sounds)
        && !out.first().is_some_and(|best| same_download(best, &c))
    {
        out.insert(1.min(out.len()), c);
    }
    // Files whose resolution isn't known (generic sites, a stream's variants with a bitrate
    // only): offered by type, and by bitrate when there are several, best first. Audio
    // containers, and streams with no video codec named, aren't videos.
    let mut plain: Vec<&Format> = v
        .formats
        .iter()
        .filter(|f| f.video && f.audio && f.height.is_none() && !audio_container(&f.ext))
        .collect();
    plain.sort_by(|a, b| b.tbr.unwrap_or(0.0).total_cmp(&a.tbr.unwrap_or(0.0)));
    let several = plain.len() > 1;
    let mut labels = std::collections::HashSet::new();
    for f in plain {
        let label = match f.tbr.filter(|_| several) {
            Some(kbps) => format!("{} {} kbps", f.ext.to_uppercase(), kbps.round()),
            None => f.ext.to_uppercase(),
        };
        // Twins (the same type and rate under two IDs) once.
        if !labels.insert(label.clone()) {
            continue;
        }
        out.push(Choice {
            label,
            selector: f.id.clone(),
            ext: f.ext.clone(),
            size: f.size,
            approx: f.approx,
            ..Default::default()
        });
    }
    // The sound as the site has it (#70), each type it comes in once (YouTube's Opus in WEBM,
    // AAC in M4A), the best first: that very format, else the best sound (`ba`).
    // Without ffmpeg an HLS sound only when no other comes; one of no known size only when
    // none has one (YouTube's HLS sounds beside its files).
    let files = !can_merge && sounds.iter().any(|a| !a.hls);
    let sized = sounds.iter().any(|a| a.size.is_some());
    let mut types = std::collections::HashSet::new();
    for a in sounds
        .iter()
        .filter(|a| !(files && a.hls) && !(sized && a.size.is_none()))
    {
        if !types.insert(a.ext.to_ascii_lowercase()) {
            continue;
        }
        out.push(Choice {
            // The app shows it in its language (videodlg::choice_label): the site's own file,
            // not converted (#70).
            label: format!("{AUDIO_ORIGINAL} {}", a.ext.to_uppercase()),
            selector: if plain_id(&a.id) {
                format!("{}/ba", a.id)
            } else {
                "ba".into()
            },
            ext: a.ext.clone(),
            size: a.size,
            approx: a.approx || !plain_id(&a.id),
            kbps: a
                .tbr
                .filter(|t| t.is_finite() && *t > 0.0)
                .map(|t| t.round() as u32),
            ..Default::default()
        });
    }
    // MP3, converted by ffmpeg from the best sound (#32): its best variable bitrate, then each
    // constant one. Sizes from the duration (a variable one's is about 245 kbit/s).
    let has_audio = v.formats.iter().any(|f| f.audio);
    if can_merge && has_audio {
        let size = |kbps: u32| v.duration.map(|s| (s * f64::from(kbps) * 125.0) as u64);
        out.push(Choice {
            label: format!("{AUDIO_ONLY} MP3 VBR"),
            selector: format!("{MP3}0"),
            ext: "mp3".into(),
            size: size(245),
            approx: true,
            ..Default::default()
        });
        for kbps in MP3_RATES {
            out.push(Choice {
                label: format!("{AUDIO_ONLY} MP3 {kbps} kbps"),
                selector: format!("{MP3}{kbps}"),
                ext: "mp3".into(),
                size: size(kbps),
                approx: true,
                kbps: Some(kbps),
                ..Default::default()
            });
        }
        // Opus (#70): about the size of the best sound when that is Opus already (it is only
        // moved into an .opus file), else of a 160 kbit/s encoding.
        let opus_size = best_audio
            .filter(|a| a.ext.eq_ignore_ascii_case("webm") || a.ext.eq_ignore_ascii_case("opus"))
            .and_then(|a| a.size)
            .or_else(|| size(160));
        out.push(Choice {
            label: format!("{AUDIO_ONLY} OPUS"),
            selector: OPUS.into(),
            ext: "opus".into(),
            size: opus_size,
            approx: true,
            ..Default::default()
        });
        // FLAC (#70): lossless from a lossy source, about 900 kbit/s for 48 kHz stereo.
        out.push(Choice {
            label: format!("{AUDIO_ONLY} FLAC"),
            selector: FLAC.into(),
            ext: "flac".into(),
            size: size(900),
            approx: true,
            ..Default::default()
        });
    }
    out
}

/// One of the languages a video's sound comes in (#1961).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundLanguage {
    /// yt-dlp's code (`en`, `de`, `pt-BR`, `en-desc` for an audio description).
    pub code: String,
    /// The video's own sound, the one it was made with; the others are dubbed.
    pub original: bool,
}

/// The languages video `v`'s sound comes in, the original first, then the others by code; none
/// when the page names fewer than two (a video in one language looks as before). The original is
/// the one a site ranks above the others (`language_preference`: YouTube's original above its
/// dubs); else the language the page says the video is in, when one of its sounds is (YouTube's
/// can be a dub's: it is the language of the file yt-dlp picked); else the sound yt-dlp picks by
/// default (an HLS stream's `DEFAULT=YES`). A page that tells none of these has no original
/// marked, and comes with its first.
pub fn sound_languages(v: &Video) -> Vec<SoundLanguage> {
    let mut codes: Vec<&str> = Vec::new();
    let ranked = sounds(v, true);
    for f in &ranked {
        if let Some(code) = f.language.as_deref()
            && !codes.contains(&code)
        {
            codes.push(code);
        }
    }
    // A file with picture and sound names its language less exactly (YouTube's `en` beside the
    // original's `en-US`): no language of its own when a sound alone already speaks it.
    for f in v.formats.iter().filter(|f| f.audio && f.video) {
        if let Some(code) = f.language.as_deref()
            && !codes
                .iter()
                .any(|c| base_language(c) == base_language(code))
        {
            codes.push(code);
        }
    }
    if codes.len() < 2 {
        return Vec::new();
    }
    let spoken = v.language.as_deref();
    let with_sound = |f: &&Format| f.audio && f.language.is_some();
    // The one sound a site ranks above every other language's.
    let ranked_first = || {
        let top = v
            .formats
            .iter()
            .filter(with_sound)
            .filter_map(|f| f.language_preference)
            .fold(None, |m: Option<f64>, p| Some(m.map_or(p, |m| m.max(p))))?;
        let mut langs = v
            .formats
            .iter()
            .filter(with_sound)
            .filter(|f| f.language_preference == Some(top))
            .filter_map(|f| f.language.as_deref());
        let first = langs.next()?;
        let others =
            v.formats.iter().filter(with_sound).any(|f| {
                f.language.as_deref() != Some(first) && f.language_preference != Some(top)
            });
        (langs.all(|l| l == first) && others).then_some(first)
    };
    // The sound of yt-dlp's own pick.
    let picked = || {
        v.formats
            .iter()
            .filter(with_sound)
            .find(|f| v.picked.contains(&f.id))
            .and_then(|f| f.language.as_deref())
    };
    let original = ranked_first()
        .or_else(|| spoken.and_then(|s| codes.iter().copied().find(|c| c.eq_ignore_ascii_case(s))))
        .or_else(|| {
            let s = base_language(spoken?);
            codes.iter().copied().find(|c| base_language(c) == s)
        })
        .or_else(picked)
        .map(str::to_owned);
    let mut out: Vec<SoundLanguage> = codes
        .into_iter()
        .map(|code| SoundLanguage {
            original: original.as_deref() == Some(code),
            code: code.to_owned(),
        })
        .collect();
    out.sort_by(|a, b| b.original.cmp(&a.original).then(a.code.cmp(&b.code)));
    out
}

/// The language among `languages` that `wanted` asks for (#1961: Options' preferred one): that
/// very code, else one of its language (`pt` for `pt-BR`, `pt-BR` for `pt`), the first listed.
pub fn pick_language<'a>(
    languages: &'a [SoundLanguage],
    wanted: &str,
) -> Option<&'a SoundLanguage> {
    let wanted = wanted.trim();
    if wanted.is_empty() {
        return None;
    }
    languages
        .iter()
        .find(|l| l.code.eq_ignore_ascii_case(wanted))
        .or_else(|| {
            let base = base_language(wanted);
            languages.iter().find(|l| base_language(&l.code) == base)
        })
}

/// [`choices`] with the sound in `language` (#1961), one of [`sound_languages`] (the original
/// when none, or one the page doesn't have): each line sized with that language's sound and
/// downloading it, merged with the picture; a video carrying a sound of another language is left
/// out. Each says its language ([`Choice::language`]). A page with one language: its [`choices`].
pub fn choices_in(v: &Video, can_merge: bool, language: Option<&str>) -> Vec<Choice> {
    let languages = sound_languages(v);
    let Some(lang) = language
        .and_then(|l| languages.iter().find(|s| s.code == l))
        .or_else(|| languages.first())
        .map(|l| l.code.clone())
    else {
        return choices(v, can_merge);
    };
    let Some(filter) = language_filter(&lang, false) else {
        return choices(v, can_merge);
    };
    let mut only = v.clone();
    only.formats
        .retain(|f| !f.audio || f.language.as_deref() == Some(lang.as_str()));
    choices(&only, can_merge)
        .into_iter()
        .map(|mut c| {
            c.selector = with_language(&c.selector, &filter);
            c.language = Some(lang.clone());
            c
        })
        .collect()
}

/// The choices of one list for every language (#1961: the browser's quality menu): those in
/// `preferred` when the page has it (Options' sound language, [`pick_language`]), else the
/// original's; then, after that language's sounds as the site has them, each other language's
/// best such sound. A page with one language: its [`choices`].
pub fn choices_by_language(v: &Video, can_merge: bool, preferred: Option<&str>) -> Vec<Choice> {
    let languages = sound_languages(v);
    let Some(first) = preferred
        .and_then(|p| pick_language(&languages, p))
        .or_else(|| languages.first())
    else {
        return choices(v, can_merge);
    };
    let mut out = choices_in(v, can_merge, Some(&first.code));
    let after = out
        .iter()
        .rposition(|c| original_sound(&c.selector))
        .map_or(out.len(), |i| i + 1);
    let others: Vec<Choice> = languages
        .iter()
        .filter(|l| l.code != first.code)
        .filter_map(|l| {
            choices_in(v, can_merge, Some(&l.code))
                .into_iter()
                .find(|c| original_sound(&c.selector))
        })
        .collect();
    out.splice(after..after, others);
    out
}

/// The choice [`pick`] made among a video's [`choices`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picked<'a> {
    /// Its place in the list, and the choice.
    pub index: usize,
    pub choice: &'a Choice,
    /// The height asked for, when the page doesn't offer it and this is the nearest (#1240).
    pub instead_of: Option<u32>,
}

/// The choice to download among `choices` (best first, as [`choices`] makes them): without a
/// height, the first, the one Download video starts on; with one, the best line of that height,
/// else of the nearest height below it, else of the nearest above (a page whose every video is
/// bigger), as the download falls back to the nearest quality below once it runs (#94). The
/// window and the command line choose with it (#1240). None when nothing is listed, or a height is
/// asked of a page with no video of a known height.
pub fn pick(choices: &[Choice], height: Option<u32>) -> Option<Picked<'_>> {
    let Some(want) = height else {
        return choices.first().map(|choice| Picked {
            index: 0,
            choice,
            instead_of: None,
        });
    };
    // The most compatible line (#1439) is a codec's choice, not a height's.
    let videos = || {
        choices
            .iter()
            .enumerate()
            .filter(|(_, c)| !is_compatible(c))
            .filter_map(|(i, c)| Some((i, c, c.height?)))
    };
    // The videos come highest first: the first at or below the height is the nearest below,
    // the last above it the nearest above.
    let (index, choice, got) = videos().find(|(_, _, h)| *h <= want).or_else(|| {
        let lowest = videos().map(|(_, _, h)| h).min()?;
        videos().find(|(_, _, h)| *h == lowest)
    })?;
    Some(Picked {
        index,
        choice,
        instead_of: (got != want).then_some(want),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_title_that_is_only_the_address() {
        let hash = "SFp1NUcrZFRkRUVrUWlqM3paMitkakJIUW9JSFhOeEZkd0ZMNEc5UHpnZm5hRkY4Vis5MjlJU00xdDVqTk1vaw";
        let page = format!("https://cdn.example/v/{hash}.mp4?sig=1");
        assert!(named_after_address(hash, &page));
        assert!(!named_after_address("A real title", &page));
        assert!(!named_after_address("watch", "not an address"));
        assert!(named_after_address(
            "my clip",
            "https://x.example/my%20clip.mp4"
        ));
    }

    use super::*;

    const PORTRAIT: &str = include_str!("../tests/fixtures/youtube-4k60-portrait.json");
    const HDR: &str = include_str!("../tests/fixtures/youtube-4k60-hdr.json");

    /// The choices but the most compatible one (#1439).
    fn without_compatible(c: Vec<Choice>) -> Vec<Choice> {
        c.into_iter().filter(|c| !is_compatible(c)).collect()
    }

    /// The page's own pick (`format_id` beside the formats: yt-dlp's `bv*+ba` with ffmpeg).
    fn ytdlp_pick(page: &str) -> String {
        let v: serde_json::Value = serde_json::from_str(page).unwrap();
        v["format_id"].as_str().unwrap().to_owned()
    }

    /// #801: YouTube's portrait 4K60 video (yt-dlp 2026.08.19): its 3840 lines were one, sized
    /// from the HLS VP9 variant's peak bitrate (3.79 GB), while yt-dlp downloaded AV1 + Opus
    /// (532 MB). Each line is now the very formats it downloads, sized from their bytes.
    #[test]
    fn the_size_shown_is_the_size_that_comes() {
        let v = parse(PORTRAIT.as_bytes()).unwrap();
        // The most compatible line (#1439) has its own test.
        let c = without_compatible(choices(&v, true));
        assert_eq!(c[0].label, "3840p MP4 · AV1 · 60 fps");
        assert!(
            c[0].selector
                .starts_with(&format!("{}/", ytdlp_pick(PORTRAIT)))
        );
        assert_eq!(
            c[0].selector,
            "401+251/bv*[height=3840][vcodec^=av01]+ba/bv*[height=3840]+ba/b[height=3840]"
        );
        assert_eq!(c[0].size, Some(555_978_141 + 2_113_634));
        assert!(!c[0].approx);
        // The VP9 one of that height is its own line, from the file (315), not the HLS
        // variant's estimate (628).
        assert_eq!(c[1].label, "3840p MP4 · VP9 · 60 fps");
        assert_eq!(
            c[1].selector,
            "315+251/bv*[height=3840][vcodec^=vp9]+ba/bv*[height=3840]+ba/b[height=3840]"
        );
        assert_eq!(c[1].size, Some(1_144_096_984 + 2_113_634));
        assert!(c.iter().all(|c| !c.selector.starts_with("628")));
        // One line for each height, frame rate and codec; every one exact but a variant that
        // only comes as HLS (602, VP9 at 15 fps), said to be about.
        let videos: Vec<&Choice> = c.iter().filter(|c| c.height.is_some()).collect();
        assert_eq!(videos.len(), 23);
        let about: Vec<&str> = videos
            .iter()
            .filter(|c| c.approx)
            .map(|c| c.label.as_str())
            .collect();
        assert_eq!(about, ["256p MP4 · VP9 · 15 fps"]);
        let mut seen = std::collections::HashSet::new();
        assert!(
            videos.iter().all(|c| seen.insert(&c.label)),
            "no twin lines"
        );
        // The sound as the site has it: YouTube's Opus (what `ba` takes), then its AAC.
        let sound: Vec<(&str, &str, Option<u32>)> = c
            .iter()
            .filter(|c| original_sound(&c.selector))
            .map(|c| (c.label.as_str(), c.selector.as_str(), c.kbps))
            .collect();
        assert_eq!(
            sound,
            [
                ("Audio only original WEBM", "251/ba", Some(93)),
                ("Audio only original M4A", "140/ba", Some(130))
            ]
        );
        // Conversions are estimates.
        assert!(
            c.iter()
                .filter(|c| audio_conversion(&c.selector).is_some())
                .all(|c| c.approx)
        );
    }

    /// #755: a 4K60 HDR video: AV1 and VP9 in HDR, VP9 in SDR, each its own line, the one
    /// yt-dlp picks by itself first; SDR said where the height has HDR too. DRC sounds (YouTube's
    /// quieter copies) are never the one merged.
    #[test]
    fn codec_frame_rate_and_hdr_lines() {
        let v = parse(HDR.as_bytes()).unwrap();
        let c = without_compatible(choices(&v, true));
        let top: Vec<(&str, &str)> = c
            .iter()
            .take(3)
            .map(|c| (c.label.as_str(), c.selector.as_str()))
            .collect();
        assert_eq!(
            top,
            [
                (
                    "2160p MP4 · AV1 · 60 fps · HDR",
                    "701+251/bv*[height=2160][vcodec^=av01]+ba/bv*[height=2160]+ba/b[height=2160]"
                ),
                (
                    "2160p MP4 · VP9 · 60 fps · HDR",
                    "337+251/bv*[height=2160][vcodec^=vp9]+ba/bv*[height=2160]+ba/b[height=2160]"
                ),
                (
                    "2160p MP4 · VP9 · 60 fps · SDR",
                    "315+251/bv*[height=2160][vcodec^=vp9]+ba/bv*[height=2160]+ba/b[height=2160]"
                ),
            ]
        );
        assert!(c[0].selector.starts_with(&format!("{}/", ytdlp_pick(HDR))));
        assert_eq!(
            (c[0].codec.as_deref(), c[0].fps, c[0].range.as_deref()),
            (Some("AV1"), Some(60), Some("HDR"))
        );
        assert_eq!(c[2].range.as_deref(), Some("SDR"));
        assert_eq!(c[0].size, Some(303_941_999 + 1_612_962));
        assert!(c.iter().all(|c| !c.selector.contains("-drc")));
        let h264: Vec<&str> = c
            .iter()
            .filter(|c| c.codec.as_deref() == Some("H.264"))
            .map(|c| c.label.as_str())
            .collect();
        assert_eq!(h264[0], "1080p MP4 · H.264 · 60 fps · SDR");
        // Without ffmpeg YouTube has no format with both: only the sound.
        assert!(choices(&v, false).iter().all(|c| c.height.is_none()));
    }

    #[test]
    fn codecs_as_people_name_them() {
        let n = |c: &str| codec_name(Some(c));
        assert_eq!(n("av01.0.13M.10.0.110.09.16.09.0"), Some("AV1"));
        assert_eq!(n("vp09.02.51.10.01.09.16.09.00"), Some("VP9"));
        assert_eq!(n("vp9"), Some("VP9"));
        assert_eq!(n("avc1.64002A"), Some("H.264"));
        assert_eq!(n("hvc1.2.4.L153"), Some("H.265"));
        assert_eq!(n("dvh1.08.06"), Some("H.265"));
        assert_eq!(n("vp8"), Some("VP8"));
        assert_eq!(n("none"), None);
        assert_eq!(n("something"), None);
        assert_eq!(codec_name(None), None);
        assert_eq!(range_name(Some("HDR10")), Some("HDR"));
        assert_eq!(range_name(Some("HLG")), Some("HDR"));
        assert_eq!(range_name(Some("DV")), Some("Dolby Vision"));
        assert_eq!(range_name(Some("SDR")), None);
        // What a codec-bound selector takes (#1465).
        let f = |c: &'static str| vcodec_family(Some(c));
        assert_eq!(f("av01.0.13M.10.0.110.09.16.09.0"), Some("av01"));
        assert_eq!(f("vp09.02.51.10.01.09.16.09.00"), Some("vp09"));
        assert_eq!(f("vp9"), Some("vp9"));
        assert_eq!(f("avc1.64002A"), Some("avc1"));
        assert_eq!(f("hev1.1.6.L150.90"), Some("hev1"));
        assert_eq!(f("none"), None);
        assert_eq!(f("a b"), None);
        assert_eq!(f(""), None);
        assert_eq!(vcodec_family(None), None);
    }

    /// #1465: every video line says the codec of the picture it downloads, after the file it
    /// makes (`1080p MP4 · AV1`): the codec of the very format its selector names first and,
    /// should the page no longer offer that one, of every format yt-dlp's nearest of that height
    /// (`bv*[height=1080][vcodec^=av01]`) could take. From real yt-dlp look-ups (YouTube's 4K60
    /// portrait and HDR videos) and a Bilibili one with AV1, H.265 and H.264 of one height.
    #[test]
    fn each_line_says_the_codec_it_downloads() {
        for page in [PORTRAIT, HDR, BILIBILI] {
            let v = parse(page.as_bytes()).unwrap();
            let lines = choices(&v, true);
            let videos: Vec<&Choice> = lines
                .iter()
                .filter(|c| c.height.is_some() && !is_compatible(c))
                .collect();
            assert!(videos.len() > 3);
            for c in videos {
                let h = c.height.unwrap();
                let codec = c.codec.as_deref().expect("the page names every codec");
                assert!(
                    c.label.starts_with(&format!("{h}p MP4 · {codec}")),
                    "{}",
                    c.label
                );
                let alts: Vec<&str> = c.selector.split('/').collect();
                let id = alts[0].split('+').next().unwrap();
                let exact = v.formats.iter().find(|f| f.id == id).unwrap();
                assert_eq!(
                    codec_name(exact.vcodec.as_deref()),
                    Some(codec),
                    "{}",
                    c.label
                );
                let family = alts[1]
                    .strip_prefix(&format!("bv*[height={h}][vcodec^="))
                    .and_then(|r| r.strip_suffix("]+ba"))
                    .unwrap_or_else(|| panic!("{}", c.selector));
                let could: Vec<&Format> = v
                    .formats
                    .iter()
                    .filter(|f| f.video && f.height == Some(h))
                    .filter(|f| f.vcodec.as_deref().is_some_and(|v| v.starts_with(family)))
                    .collect();
                assert!(could.iter().any(|f| f.id == id), "{}", c.label);
                assert!(
                    could
                        .iter()
                        .all(|f| codec_name(f.vcodec.as_deref()) == Some(codec)),
                    "{}",
                    c.label
                );
            }
        }
        // As the issue found it (#1465): YouTube's 1080p comes in AV1, VP9 and H.264, each its
        // own line saying so.
        let v = parse(HDR.as_bytes()).unwrap();
        let labels: Vec<String> = choices(&v, true).into_iter().map(|c| c.label).collect();
        let at = |p: &str| -> Vec<String> {
            labels
                .iter()
                .filter(|l| l.starts_with(p))
                .cloned()
                .collect()
        };
        assert_eq!(
            at("1080p "),
            [
                "1080p MP4 · AV1 · 60 fps · HDR",
                "1080p MP4 · VP9 · 60 fps · HDR",
                "1080p MP4 · VP9 · 60 fps · SDR",
                "1080p MP4 · H.264 · 60 fps · SDR"
            ]
        );
    }

    /// Only an ID yt-dlp's `-f` reads as that ID is named; else the line keeps the selector by
    /// height, and its size is about.
    #[test]
    fn ids_named_only_when_plain() {
        for id in ["401", "251-drc", "hls-1080p", "dash_v.1"] {
            assert!(plain_id(id), "{id}");
        }
        for id in [
            "",
            "mp4",
            "best",
            "b",
            "a+b",
            "a/b",
            "x[height=1]",
            "v,a",
            "a b",
        ] {
            assert!(!plain_id(id), "{id}");
        }
        let page = r#"{"title": "T", "formats": [
            {"format_id": "a/b", "ext": "mp4", "height": 720, "vcodec": "avc1", "acodec": "none", "filesize": 10},
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "filesize": 1}]}"#;
        let c = choices(&parse(page.as_bytes()).unwrap(), true);
        assert_eq!(
            c[0].selector,
            "bv*[height=720][vcodec^=avc1]+ba/bv*[height=720]+ba/b[height=720]"
        );
        assert!(c[0].approx);
    }

    /// The size is about when the site only guesses it (`filesize_approx`), or it comes from
    /// the bitrate; exact from `filesize`, or the server's word for a plain file.
    #[test]
    fn about_sizes_are_marked() {
        let page = r#"{"title": "T", "duration": 10, "formats": [
            {"format_id": "1", "ext": "mp4", "height": 720, "vcodec": "avc1", "acodec": "none", "filesize_approx": 1000},
            {"format_id": "2", "ext": "mp4", "height": 480, "vcodec": "avc1", "acodec": "none", "filesize": 500},
            {"format_id": "3", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "none", "tbr": 100},
            {"format_id": "4", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "filesize": 50}]}"#;
        let v = parse(page.as_bytes()).unwrap();
        let c = choices(&v, true);
        let sized: Vec<(Option<u64>, bool)> =
            c.iter().take(3).map(|c| (c.size, c.approx)).collect();
        assert_eq!(
            sized,
            [
                (Some(1050), true),
                (Some(550), false),
                (Some(125_050), true)
            ]
        );
        let mut direct = parse(
            br#"{"title": "f", "direct": true, "formats": [{"format_id": "mp4", "ext": "mp4"}]}"#,
        )
        .unwrap();
        direct.set_size(9);
        assert!(!direct.formats[0].approx);
    }

    /// Wikimedia Commons' transcodes say a negative size (#769's Commons check): read as none,
    /// not as a page with no video.
    #[test]
    fn a_negative_size_is_no_size() {
        let page = br#"{"title": "Clip", "duration": 10.0, "formats": [
            {"format_id": "2", "ext": "webm", "height": 480, "vcodec": "vp9", "acodec": "opus",
             "filesize_approx": -79319, "tbr": 1218},
            {"format_id": "source", "ext": "webm", "filesize": 2964839055}]}"#;
        let v = parse(page).expect("a video");
        assert_eq!(v.formats.len(), 2);
        assert_ne!(v.formats[0].size, Some(0));
        assert_eq!(v.formats[1].size, Some(2964839055));
    }

    #[test]
    fn a_streams_variants_by_bitrate() {
        let fmt = |id: &str, tbr: f64| Format {
            id: id.into(),
            ext: "mp4".into(),
            height: None,
            fps: None,
            video: true,
            audio: true,
            size: None,
            tbr: Some(tbr),
            ..Default::default()
        };
        let v = Video {
            title: "t".into(),
            duration: None,
            formats: vec![
                fmt("hls-640", 640.0),
                fmt("hls-1280", 1280.0),
                fmt("hls-1280b", 1280.0),
            ],
            subtitles: Vec::new(),
            automatic: Vec::new(),
            language: None,
            direct: false,
            needs_js_runtime: false,
            page_titled: false,
            picked: Vec::new(),
            thumbnail: false,
        };
        let labels: Vec<String> = choices(&v, true)
            .into_iter()
            .map(|c| c.label)
            .filter(|l| !l.starts_with("Audio only"))
            .collect();
        assert_eq!(
            labels,
            ["MP4 1280 kbps", "MP4 640 kbps"],
            "best first, twins once"
        );
    }

    const SAMPLE: &str = r#"{
        "title": "A talk", "duration": 61.5,
        "formats": [
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "filesize": 1000000},
            {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a", "filesize": 5000000},
            {"format_id": "136", "ext": "mp4", "height": 720, "fps": 30, "vcodec": "avc1", "acodec": "none", "filesize": 20000000},
            {"format_id": "299", "ext": "mp4", "height": 1080, "fps": 60, "vcodec": "avc1", "acodec": "none", "filesize_approx": 60000000}
        ]}"#;

    /// An HLS master playlist as yt-dlp reads it (checked with yt-dlp 2026.10.26): each variant's
    /// bitrate and the duration, no size; sized as bitrate × duration. A live one stays unsized.
    #[test]
    fn hls_variants_are_sized_from_their_bitrate() {
        const HLS: &str = r#"{"title": "master", "duration": 600, "formats": [
            {"format_id": "800", "ext": "mp4", "height": 360, "tbr": 800.0, "protocol": "m3u8_native"},
            {"format_id": "2500", "ext": "mp4", "height": 720, "tbr": 2500.0, "protocol": "m3u8_native"}]}"#;
        let v = parse(HLS.as_bytes()).unwrap();
        let sizes: Vec<_> = choices(&v, true)
            .into_iter()
            .filter(|c| !c.label.starts_with("Audio only"))
            .map(|c| (c.label, c.size))
            .collect();
        assert_eq!(
            sizes,
            [
                ("720p MP4".to_owned(), Some(187_500_000)),
                ("360p MP4".to_owned(), Some(60_000_000))
            ]
        );
        let live = HLS.replace(r#""duration": 600, "#, "");
        let v = parse(live.as_bytes()).unwrap();
        assert!(v.formats.iter().all(|f| f.size.is_none()), "live: no size");
        // A size yt-dlp gives wins over the estimate.
        let given = HLS.replace(r#""tbr": 800.0"#, r#""tbr": 800.0, "filesize": 123"#);
        let v = parse(given.as_bytes()).unwrap();
        assert_eq!(v.formats[0].size, Some(123));
        // A plain file's size is its server's to say (#320), never estimated.
        let direct = HLS.replace(
            r#""duration": 600, "#,
            r#""duration": 600, "direct": true, "#,
        );
        assert!(parse(direct.as_bytes()).unwrap().needs_size());
        // Wikimedia Commons' extractor says `"direct": null`: a page like any other, not "no
        // video information".
        let commons = HLS.replacen(
            r#""duration": 600, "#,
            r#""duration": 600, "direct": null, "#,
            1,
        );
        let v = parse(commons.as_bytes()).expect("a direct of null");
        assert!(!v.direct);
        // …and an estimate below zero for a size: none.
        let odd = HLS.replacen(
            r#""tbr": 800.0"#,
            r#""tbr": 800.0, "filesize_approx": -79319"#,
            1,
        );
        let v = parse(odd.as_bytes()).expect("a size below zero");
        assert!(v.formats.iter().all(|f| f.size != Some(0)));
    }

    #[test]
    fn sizes_past_a_u64_stay_the_most_one_holds() {
        let json = format!(
            r#"{{"title": "t", "duration": 10, "formats": [
                {{"format_id": "137", "ext": "mp4", "height": 1080, "vcodec": "avc1.640028",
                  "acodec": "none", "filesize": {max}}},
                {{"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2",
                  "filesize": 10}}]}}"#,
            max = u64::MAX
        );
        let v = parse(json.as_bytes()).unwrap();
        let merged = choices(&v, true);
        assert_eq!(merged[0].height, Some(1080));
        assert_eq!(merged[0].size, Some(u64::MAX));
    }

    #[test]
    fn choices_with_and_without_merging() {
        let v = parse(SAMPLE.as_bytes()).unwrap();
        assert_eq!(v.title, "A talk");
        let merged = choices(&v, true);
        let labels: Vec<&str> = merged.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "1080p MP4 · H.264 · 60 fps",
                "720p MP4 · H.264 · 30 fps",
                "360p MP4 · H.264",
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
        // Opus from M4A is encoded (160 kbit/s); FLAC about 900 kbit/s (61.5 s).
        let opus = &merged[merged.len() - 2];
        assert_eq!((opus.selector.as_str(), opus.size), (OPUS, Some(1_230_000)));
        let flac = &merged[merged.len() - 1];
        assert_eq!((flac.selector.as_str(), flac.size), (FLAC, Some(6_918_750)));
        assert_eq!(merged[0].size, Some(61_000_000), "video + best audio");
        // MP3 (#32): converted from the best sound, sized from the duration (61.5 s).
        let mp3 = &merged[5];
        assert_eq!(
            (mp3.selector.as_str(), mp3.ext.as_str()),
            ("mp3:320", "mp3")
        );
        assert_eq!(mp3.size, Some(2_460_000));
        // Without ffmpeg only the format that has both survives, and no MP3 (it converts).
        let plain = choices(&v, false);
        let labels: Vec<&str> = plain.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["360p MP4 · H.264", "Audio only original M4A"]);
        assert_eq!(
            plain[0].selector,
            "18/b[height=360][vcodec^=avc1]/b[height=360]"
        );
    }

    /// #1735: the picture without its sound. Only the pictures that come alone (360p carries its
    /// sound: taking it out would be a conversion), each that very format, in its own file, sized
    /// without any sound, and never a selector that could bring one (`bv`, never `+ba` or `b`).
    #[test]
    fn the_picture_alone() {
        let v = parse(SAMPLE.as_bytes()).unwrap();
        let silent = silent_choices(&v, true);
        let lines: Vec<(&str, &str, &str, Option<u64>)> = silent
            .iter()
            .map(|c| {
                (
                    c.label.as_str(),
                    c.selector.as_str(),
                    c.ext.as_str(),
                    c.size,
                )
            })
            .collect();
        assert_eq!(
            lines,
            [
                (
                    "1080p MP4 · H.264 · 60 fps",
                    "299/bv[height=1080][vcodec^=avc1]/bv[height=1080]",
                    "mp4",
                    Some(60_000_000)
                ),
                (
                    "720p MP4 · H.264 · 30 fps",
                    "136/bv[height=720][vcodec^=avc1]/bv[height=720]",
                    "mp4",
                    Some(20_000_000)
                ),
            ]
        );
        assert!(silent.iter().all(|c| !is_audio(c) && c.height.is_some()));
        assert!(
            silent[0].approx && !silent[1].approx,
            "sizes as the site says them"
        );
        // Without ffmpeg: the same (they come as files; nothing is merged).
        assert_eq!(silent_choices(&v, false), silent);
        // An HLS picture alone needs ffmpeg for its pieces; a page whose pictures all carry their
        // sound has none.
        let hls = SAMPLE.replace(
            r#""acodec": "none", "filesize": 20000000"#,
            r#""acodec": "none", "filesize": 20000000, "protocol": "m3u8_native""#,
        );
        let v = parse(hls.as_bytes()).unwrap();
        assert_eq!(silent_choices(&v, true).len(), 2);
        assert_eq!(silent_choices(&v, false).len(), 1);
        let muxed = r#"{"title": "t", "formats": [
            {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a"}]}"#;
        assert!(silent_choices(&parse(muxed.as_bytes()).unwrap(), true).is_empty());
    }

    /// Live (#352): `MDM_LIVE_YTDLP=<yt-dlp> MDM_LIVE_PAGE=<video page> cargo test -p mdm-tools
    /// live_look_up -- --ignored --nocapture`. A look-up given cookies; with a yt-dlp that fails
    /// the way a signed-in session does (a wrapper forcing `web_embedded,tv_samsung,web` when it
    /// sees `--cookies`), the second look-up, without them, lists the page's videos.
    #[test]
    #[ignore]
    fn live_look_up_with_cookies() {
        let exe =
            std::path::PathBuf::from(std::env::var("MDM_LIVE_YTDLP").expect("MDM_LIVE_YTDLP"));
        let page = std::env::var("MDM_LIVE_PAGE").expect("MDM_LIVE_PAGE");
        let browser = proc::FromBrowser {
            cookies: Some("YSC=test".into()),
            ..Default::default()
        };
        let (mut args, _file) = browser.args(&page).unwrap();
        args.insert(0, "-J".to_owned());
        args.push("--no-playlist".to_owned());
        let out = proc::look_up(&exe, &args, &page, Duration::from_secs(120)).unwrap();
        let v = parse(&out.json).unwrap();
        let heights: std::collections::BTreeSet<u32> = v
            .formats
            .iter()
            .filter(|f| f.video)
            .filter_map(|f| f.height)
            .collect();
        println!(
            "without_cookies: {}, {} formats, video heights {heights:?}",
            out.without_cookies,
            v.formats.len()
        );
        assert!(!heights.is_empty(), "no video in {:?}", v.title);
    }

    /// Live (#2559): `MDM_LIVE_YTDLP=<yt-dlp> MDM_LIVE_PAGE=<TikTok video page> cargo test -p
    /// mdm-tools live_tries_another_identity -- --ignored --nocapture`. A first identity the
    /// site refuses (here the phone's, which TikTok answers with "status code 0") is followed by
    /// the list's, through yt-dlp itself, and the one that worked is what a look-up learns; the
    /// video's formats then carry it, for the engine's download.
    #[test]
    #[ignore]
    fn live_tries_another_identity() {
        let exe =
            std::path::PathBuf::from(std::env::var("MDM_LIVE_YTDLP").expect("MDM_LIVE_YTDLP"));
        let page = std::env::var("MDM_LIVE_PAGE").expect("MDM_LIVE_PAGE");
        let refused = "Mozilla/5.0 (Linux; Android 14; K; wv) AppleWebKit/537.36 \
                       (KHTML, like Gecko) Version/4.0 Chrome/150.0.0.0 Mobile Safari/537.36";
        let browser = proc::FromBrowser {
            referer: Some(page.clone()),
            ..Default::default()
        };
        let list = crate::agents::built_in().agents();
        let mut asked = Vec::new();
        let deadline = std::time::Instant::now() + LOOK_UP_TIMEOUT;
        let (found, learned) =
            crate::agents::try_agents(Some(refused), None, &list, deadline, |pick, time| {
                let agent = match pick {
                    proc::AgentPick::Auto => proc::AgentPick::Given(refused.into()),
                    other => other,
                };
                let browser = proc::FromBrowser {
                    agent,
                    ..browser.clone()
                };
                let ua = browser.agent_for(&page);
                let result = look_up_as(&exe, &page, &browser, time);
                println!(
                    "asked as {}: {}",
                    ua.as_deref().unwrap_or("yt-dlp's own"),
                    result
                        .as_ref()
                        .map_or_else(|e| e.to_string(), |_| "found".into())
                );
                asked.push(ua);
                result
            });
        let (looked, out) = found.unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(looked, Looked::Video(_)), "a list, not the video");
        assert_eq!(asked.len(), 2, "the refused one, then the list's first");
        assert_eq!(learned, crate::agents::Learned::Remember(list[0].clone()));
        // Each format's headers, which MDM's engine sends for the stream (`streams`).
        let answer: serde_json::Value = serde_json::from_slice(&out.json).unwrap();
        let sent: Vec<String> = answer["formats"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|f| f["http_headers"]["User-Agent"].as_str().map(str::to_owned))
            .collect();
        println!("{} formats; their User-Agent: {sent:?}", sent.len());
        assert!(
            !sent.is_empty() && sent.iter().all(|ua| *ua == list[0]),
            "{sent:?}"
        );
    }

    /// Live (#2557): `MDM_LIVE_YTDLP=<yt-dlp> MDM_LIVE_PAGE=<TikTok video page> cargo test -p
    /// mdm-tools live_look_up_from_a_phones_browser -- --ignored --nocapture`. The Download
    /// video window's look-up for a page open in MDM's phone browser, with the context it hands
    /// over: the page as the Referer and Android's WebView's User-Agent. TikTok answered yt-dlp
    /// asking as the phone with "Video not available, status code 0".
    #[test]
    #[ignore]
    fn live_look_up_from_a_phones_browser() {
        let exe =
            std::path::PathBuf::from(std::env::var("MDM_LIVE_YTDLP").expect("MDM_LIVE_YTDLP"));
        let page = std::env::var("MDM_LIVE_PAGE").expect("MDM_LIVE_PAGE");
        let browser = proc::FromBrowser {
            referer: Some(page.clone()),
            user_agent: Some(
                "Mozilla/5.0 (Linux; Android 14; K; wv) AppleWebKit/537.36 (KHTML, like Gecko) \
                 Version/4.0 Chrome/150.0.0.0 Mobile Safari/537.36"
                    .into(),
            ),
            ..Default::default()
        };
        let (looked, _) = look_up_kept(&exe, &page, &browser).unwrap_or_else(|e| panic!("{e}"));
        let Looked::Video(v) = looked else {
            panic!("a list, not the video");
        };
        let heights: std::collections::BTreeSet<u32> = v
            .formats
            .iter()
            .filter(|f| f.video)
            .filter_map(|f| f.height)
            .collect();
        println!(
            "{:?}: {} formats, video heights {heights:?}",
            v.title,
            v.formats.len()
        );
        assert!(!heights.is_empty(), "no video in {:?}", v.title);
    }

    /// #695: a plain file a server's program sends (`stream.php`), as yt-dlp's generic reader
    /// answers for it: the format id is the type's subtype, the extension the address's. It gets
    /// its file's type: the `file=` value's, else the type's; a real one stays.
    #[test]
    fn a_scripts_file_gets_its_real_type() {
        let answer = |url: &str, id: &str, vcodec: &str| {
            format!(
                r#"{{"title": "stream", "direct": true, "ext": "php", "url": "{url}",
                "format_id": "{id}", "vcodec": {vcodec}, "formats": [{{"format_id": "{id}",
                "ext": "php", "url": "{url}", "vcodec": {vcodec}, "protocol": "https"}}]}}"#
            )
        };
        let ext = |json: &[u8]| {
            let v: serde_json::Value = serde_json::from_slice(json).unwrap();
            (
                v["ext"].as_str().unwrap().to_owned(),
                v["formats"][0]["ext"].as_str().unwrap().to_owned(),
            )
        };
        let fixed = typed_scripts(
            answer(
                "https://u.test/stream.php?file=FL262-1E01-4.mp4&t=1",
                "mp4",
                "null",
            )
            .into_bytes(),
        );
        assert_eq!(ext(&fixed), ("mp4".into(), "mp4".into()));
        assert_eq!(parse(&fixed).unwrap().formats[0].ext, "mp4");
        // No file name in the address: the server's type, read as a sound's when it has no
        // picture (audio/mpeg is an MP3, video/mpeg an MPG).
        let fixed = typed_scripts(
            answer("https://u.test/remote_control.php?id=3", "webm", "null").into_bytes(),
        );
        assert_eq!(ext(&fixed), ("webm".into(), "webm".into()));
        let fixed = typed_scripts(answer("https://u.test/a.php", "mpeg", r#""none""#).into_bytes());
        assert_eq!(ext(&fixed).1, "mp3");
        // yt-dlp 2026.10 names it `f` and the subtype (its answer for the lab's /stream.php).
        let fixed =
            typed_scripts(answer("https://u.test/stream.php?id=1", "fmp4", "null").into_bytes());
        assert_eq!(ext(&fixed), ("mp4".into(), "mp4".into()));
        let fixed = typed_scripts(answer("https://u.test/a.php", "flac", r#""none""#).into_bytes());
        assert_eq!(ext(&fixed).1, "flac");
        // Nothing says what it is: as it came. A real extension is never touched.
        let unknown = answer("https://u.test/a.php", "x-unknown", "null").into_bytes();
        assert_eq!(typed_scripts(unknown.clone()), unknown);
        let real = br#"{"title": "t", "ext": "mp4", "formats": [{"format_id": "18", "ext": "mp4", "url": "https://u.test/v.php"}]}"#.to_vec();
        assert_eq!(typed_scripts(real.clone()), real);
        assert_eq!(typed_scripts(b"not json".to_vec()), b"not json".to_vec());
        // A program's type is never one: application/x-msdownload stays as it came.
        let program = answer(
            "https://u.test/a.php?file=setup.exe",
            "x-msdownload",
            "null",
        )
        .into_bytes();
        assert_eq!(typed_scripts(program.clone()), program);
    }

    #[test]
    fn a_scripts_video_with_non_mime_format_id_gets_its_real_type() {
        let with_video_ext = br#"{
            "title": "clip",
            "ext": "php",
            "format_id": "720p",
            "video_ext": "mp4",
            "url": "https://u.test/remote_control.php?id=3",
            "formats": [{"format_id": "720p", "ext": "php", "video_ext": "mp4", "url": "https://u.test/remote_control.php?id=3"}],
            "requested_downloads": [{"format_id": "720p", "ext": "php", "video_ext": "mp4", "url": "https://u.test/remote_control.php?id=3"}]
        }"#;
        let fixed: serde_json::Value =
            serde_json::from_slice(&typed_scripts(with_video_ext.to_vec())).unwrap();
        assert_eq!(fixed["ext"], "mp4");
        assert_eq!(fixed["formats"][0]["ext"], "mp4");
        assert_eq!(fixed["requested_downloads"][0]["ext"], "mp4");

        let with_hls = br#"{"title": "live", "ext": "php", "format_id": "0", "protocol": "m3u8_native", "url": "https://u.test/play.php?id=1"}"#;
        let fixed: serde_json::Value =
            serde_json::from_slice(&typed_scripts(with_hls.to_vec())).unwrap();
        assert_eq!(fixed["ext"], "mp4");

        let with_vp9 = br#"{"title": "v", "ext": "php", "format_id": "hd", "vcodec": "vp9", "url": "https://u.test/play.php"}"#;
        let fixed: serde_json::Value =
            serde_json::from_slice(&typed_scripts(with_vp9.to_vec())).unwrap();
        assert_eq!(fixed["ext"], "webm");

        let audio_only = br#"{"title": "a", "ext": "php", "format_id": "0", "vcodec": "none", "acodec": "mp4a.40.2", "url": "https://u.test/play.php"}"#;
        let fixed: serde_json::Value =
            serde_json::from_slice(&typed_scripts(audio_only.to_vec())).unwrap();
        assert_eq!(fixed["ext"], "m4a");

        let with_height = br#"{"title": "v", "ext": "php", "format_id": "720p", "height": 720, "url": "https://u.test/play.php"}"#;
        let fixed: serde_json::Value =
            serde_json::from_slice(&typed_scripts(with_height.to_vec())).unwrap();
        assert_eq!(fixed["ext"], "mp4");
    }

    /// #320: yt-dlp's answer for a plain file (real output, 2026.10.26) says `direct` and no size.
    #[test]
    fn a_direct_file_takes_the_size_the_server_said() {
        let json = r#"{"title": "clip", "direct": true, "ext": "mp4", "formats": [
            {"format_id": "mp4", "ext": "mp4", "vcodec": null, "acodec": null}]}"#;
        let mut v = parse(json.as_bytes()).unwrap();
        assert!(v.needs_size());
        assert_eq!(choices(&v, true)[0].size, None);
        v.set_size(430_019_588);
        assert!(!v.needs_size());
        assert_eq!(choices(&v, true)[0].size, Some(430_019_588));
        // A page's video: no such look (its sizes are the site's to say, or estimated).
        let page = r#"{"title": "t", "formats": [{"format_id": "18", "ext": "mp4"}]}"#;
        assert!(!parse(page.as_bytes()).unwrap().needs_size());
        // A file whose size yt-dlp said keeps it.
        let sized =
            r#"{"title": "t", "direct": true, "formats": [{"format_id": "mp4", "filesize": 9}]}"#;
        assert!(!parse(sized.as_bytes()).unwrap().needs_size());
    }

    /// #2199: an Instagram reel's formats (yt-dlp's shape, addresses made up): plain files with
    /// no size, whose servers are asked, with the headers yt-dlp sends; a stream's and a sized
    /// one's are not.
    #[test]
    fn plain_files_without_a_size_are_asked_of_their_servers() {
        let json = r#"{"title": "reel", "duration": 12.5, "formats": [
            {"format_id": "8", "ext": "mp4", "height": 1280, "width": 720, "vcodec": "avc1",
             "acodec": "mp4a", "protocol": "https", "url": "https://cdn.test/v/8.mp4?sig=1",
             "http_headers": {"User-Agent": "Mozilla/5.0", "Referer": "https://site.test/"}},
            {"format_id": "hls-1", "ext": "mp4", "height": 720, "vcodec": "avc1",
             "acodec": "mp4a", "protocol": "m3u8_native", "url": "https://cdn.test/v.m3u8"},
            {"format_id": "9", "ext": "mp4", "height": 640, "vcodec": "avc1", "acodec": "mp4a",
             "protocol": "https", "url": "https://cdn.test/v/9.mp4", "filesize": 1000},
            {"format_id": "10", "ext": "mp4", "height": 480, "vcodec": "avc1",
             "acodec": "mp4a", "url": "ftp://cdn.test/v/10.mp4"}]}"#;
        let mut v = parse(json.as_bytes()).unwrap();
        let asks = v.sizes_to_ask();
        assert_eq!(asks.len(), 1, "{asks:?}");
        let (index, address, headers) = &asks[0];
        assert_eq!(v.formats[*index].id, "8");
        assert_eq!(address, "https://cdn.test/v/8.mp4?sig=1");
        assert!(headers.contains(&("Referer".into(), "https://site.test/".into())));
        assert_eq!(v.formats[*index].size, None);
        v.set_format_size(*index, 2_345_678);
        assert!(v.sizes_to_ask().is_empty());
        let f = &v.formats[*index];
        assert_eq!((f.size, f.approx), (Some(2_345_678), false));
    }

    /// #1458: yt-dlp's answer for a plain file whose server sends it as
    /// `application/octet-stream` (real output, 2026.08.19, trimmed: a short video site's
    /// address): no `formats` list, the one file described by the answer itself. That file is
    /// offered (its MP4, the size its server says, MP3 from it with ffmpeg), downloaded by its
    /// own format id.
    #[test]
    fn a_file_yt_dlp_lists_as_the_answer_itself_is_offered() {
        let json = r#"{"id": "BMjAy_b_B5b72", "title": "BMjAy_b_B5b72", "timestamp": null,
            "direct": true, "url": "https://cdn.test/upic/v/BMjAy_b_B5b72.mp4?tag=1-1795051555-s-0",
            "ext": "mp4", "webpage_url": "https://cdn.test/upic/v/BMjAy_b_B5b72.mp4?tag=1-1795051555-s-0",
            "extractor": "generic", "extractor_key": "Generic", "playlist": null,
            "protocol": "https", "video_ext": "mp4", "audio_ext": "none", "vbr": null, "abr": null,
            "tbr": null, "resolution": null, "dynamic_range": "SDR", "aspect_ratio": null,
            "filesize_approx": null, "format_id": "0", "format": "0 - unknown", "_type": "video"}"#;
        let mut v = parse(json.as_bytes()).unwrap();
        assert_eq!(v.formats.len(), 1);
        let f = &v.formats[0];
        assert_eq!((f.id.as_str(), f.ext.as_str()), ("0", "mp4"));
        assert!(f.video && f.audio, "codecs unknown: a video with its sound");
        assert!(v.needs_size());
        v.set_size(4_870_897);
        for merge in [false, true] {
            let c = choices(&v, merge);
            assert_eq!(
                (c[0].label.as_str(), c[0].selector.as_str(), c[0].size),
                ("MP4", "0", Some(4_870_897))
            );
        }
        // A listed format still comes from the list, never from the answer's own fields (the
        // chosen format's, which yt-dlp copies there).
        let listed = r#"{"title": "t", "url": "https://cdn.test/a.mp4", "format_id": "x",
            "formats": [{"format_id": "18", "ext": "mp4"}]}"#;
        let v = parse(listed.as_bytes()).unwrap();
        assert_eq!(
            v.formats.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(),
            ["18"]
        );
        // An answer with neither (a list's, an extractor's empty one): no format, as before.
        let none = parse(br#"{"title": "t", "formats": []}"#).unwrap();
        assert!(none.formats.is_empty());
        assert!(parse(br#"{"title": "t"}"#).unwrap().formats.is_empty());
    }

    /// #351: what yt-dlp lists on YouTube with no JavaScript runtime (real output, 2026.10.26):
    /// video-only streams and sound, nothing carrying both. Without ffmpeg only the sound is
    /// offered, and the window has to say that ffmpeg brings the qualities.
    #[test]
    fn only_the_sound_without_ffmpeg_and_a_muxed_format() {
        let json = r#"{"title": "T", "formats": [
            {"format_id": "sb0", "ext": "mhtml", "vcodec": "none", "acodec": "none"},
            {"format_id": "140-0", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "filesize": 900},
            {"format_id": "312", "ext": "mp4", "height": 1080, "vcodec": "avc1.64002A", "acodec": "none", "filesize": 9000},
            {"format_id": "230", "ext": "mp4", "height": 360, "vcodec": "avc1.4D401E", "acodec": "none", "filesize": 1000}]}"#;
        let v = parse(json.as_bytes()).unwrap();
        let without: Vec<String> = choices(&v, false).into_iter().map(|c| c.label).collect();
        assert_eq!(without, ["Audio only original M4A"]);
        assert!(needs_merging(&v));
        let with: Vec<String> = choices(&v, true).into_iter().map(|c| c.label).collect();
        assert_eq!(&with[..2], ["1080p MP4 · H.264", "360p MP4 · H.264"]);
        // A format carrying both, as good as any video: nothing more to get from merging.
        let muxed = r#"{"title": "T", "formats": [
            {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a"},
            {"format_id": "230", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "none"}]}"#;
        assert!(!needs_merging(&parse(muxed.as_bytes()).unwrap()));
        // Sound alone: nothing to merge.
        let sound = r#"{"title": "T", "formats": [
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a"}]}"#;
        assert!(!needs_merging(&parse(sound.as_bytes()).unwrap()));
    }

    /// #569: YouTube on a Mac with neither ffmpeg nor a JavaScript runtime: its sound as HLS
    /// streams (the larger) and as a file. Without ffmpeg the file is the choice, and yt-dlp is
    /// asked for a file first; with ffmpeg the best, HLS or not (ffmpeg makes it a proper file).
    #[test]
    fn without_ffmpeg_a_sound_that_comes_as_a_file() {
        let json = r#"{"title": "T", "formats": [
            {"format_id": "233", "ext": "mp4", "vcodec": "none", "acodec": "mp4a.40.2", "protocol": "m3u8_native", "filesize_approx": 2000},
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "protocol": "https", "filesize": 900}]}"#;
        let v = parse(json.as_bytes()).unwrap();
        assert!(v.formats[0].hls && !v.formats[1].hls);
        let without = choices(&v, false);
        assert_eq!(without[0].label, "Audio only original M4A");
        assert_eq!(without[0].size, Some(900));
        assert_eq!(choices(&v, true)[0].size, Some(2000));
        assert_eq!(without_remuxing("ba"), "ba[protocol!*=m3u8]/ba");
        assert_eq!(
            without_remuxing("b[height=360]"),
            "b[height=360][protocol!*=m3u8]/b[height=360]"
        );
        assert_eq!(
            without_remuxing("bv*[height=720]+ba/b[height=720]"),
            "bv*[height=720]+ba/b[height=720][protocol!*=m3u8]/b[height=720]"
        );
        // A format by its ID, and one already choosing its way, as they are.
        assert_eq!(without_remuxing("hls-1280"), "hls-1280");
        assert_eq!(without_remuxing("18"), "18");
        assert_eq!(without_remuxing("ba[protocol=https]"), "ba[protocol=https]");
        // Only HLS sound: still offered (it is saved for what it is, video.rs).
        let hls_only = r#"{"title": "T", "formats": [
            {"format_id": "233", "ext": "mp4", "vcodec": "none", "acodec": "mp4a.40.2", "protocol": "m3u8_native"}]}"#;
        let only = choices(&parse(hls_only.as_bytes()).unwrap(), false);
        assert_eq!(only[0].selector, "233/ba");
    }

    /// #70: what each audio choice converts to; the original and videos convert nothing.
    #[test]
    fn audio_conversions() {
        let c = |s: &str| audio_conversion(s).map(|a| (a.format, a.quality));
        assert_eq!(c("mp3:320"), Some(("mp3", Some("320K".into()))));
        assert_eq!(c(OPUS), Some(("opus", None)));
        assert_eq!(c(FLAC), Some(("flac", None)));
        assert_eq!(c("ba"), None);
        assert_eq!(c("bv*[height=720]+ba/b[height=720]"), None);
        assert_eq!(c("opus:x"), None);
        let flac = Choice {
            label: "x".into(),
            selector: FLAC.into(),
            ext: "flac".into(),
            ..Default::default()
        };
        assert!(is_audio(&flac));
    }

    #[test]
    fn mp3_selectors_are_the_offered_ones_only() {
        assert_eq!(mp3_quality("mp3:0").as_deref(), Some("0"));
        assert_eq!(mp3_quality("mp3:192").as_deref(), Some("192K"));
        for other in [
            "mp3:64",
            "mp3:",
            "mp3:-1",
            "mp3:320; rm",
            "mp3:+192",
            "mp3:0320",
            "mp3:000",
            "mp3: 192",
            "MP3:192",
            "ba",
            "b[height=360]",
        ] {
            assert_eq!(mp3_quality(other), None, "{other}");
        }
    }

    #[test]
    fn plain_files_without_codec_or_resolution() {
        let json = r#"{"title": "Bunny", "formats": [
            {"format_id": "ogv", "ext": "ogv", "filesize": 100},
            {"format_id": "mp4", "ext": "mp4", "filesize": 200}]}"#;
        let v = parse(json.as_bytes()).unwrap();
        let c = choices(&v, false);
        let labels: Vec<&str> = c.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["OGV", "MP4"]);
        assert_eq!(c[1].selector, "mp4");
    }

    #[test]
    fn audio_without_codec_info_is_not_a_video_choice() {
        let json = r#"{"title": "T", "formats": [
            {"format_id": "773", "ext": "m4a", "filesize": 100},
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "filesize": 90},
            {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a", "filesize": 500}]}"#;
        let v = parse(json.as_bytes()).unwrap();
        let labels: Vec<String> = choices(&v, false).into_iter().map(|c| c.label).collect();
        assert_eq!(labels, ["360p MP4 · H.264", "Audio only original M4A"]);
    }

    /// A page's subtitles (#68), as yt-dlp -J lists them: the uploader's by name, the chat
    /// replay left out; of the automatic ones only the spoken language's and the translations
    /// into the interface language and English, and none the uploader already has.
    #[test]
    fn subtitle_languages_worth_offering() {
        let json = r#"{"title": "T", "language": "en", "formats": [],
            "subtitles": {
                "live_chat": [{"ext": "json"}],
                "fr": [{"ext": "vtt", "name": "French"}, {"ext": "srt", "name": "French"}],
                "de": [{"ext": "vtt"}],
                "empty": []
            },
            "automatic_captions": {
                "en-orig": [{"ext": "vtt", "name": "English (Original)"}],
                "en": [{"ext": "vtt", "name": "English"}],
                "fr": [{"ext": "vtt", "name": "French"}],
                "ar": [{"ext": "vtt", "name": "Arabic"}],
                "ja": [{"ext": "vtt", "name": "Japanese"}],
                "zu": [{"ext": "vtt", "name": "Zulu"}]
            }}"#;
        let v = parse(json.as_bytes()).unwrap();
        let names: Vec<&str> = v.subtitles.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["de", "French"], "by name; no name: the code");
        assert_eq!(v.language.as_deref(), Some("en"));
        let offered: Vec<(String, bool)> = sub_choices(&v, "ar")
            .into_iter()
            .map(|c| (c.code, c.automatic))
            .collect();
        let want: Vec<(String, bool)> = [
            ("de", false),
            ("fr", false),
            ("ar", true),
            ("en", true),
            ("en-orig", true),
        ]
        .iter()
        .map(|(c, a)| (c.to_string(), *a))
        .collect();
        assert_eq!(offered, want);
        // A page without any: nothing to offer.
        let none = parse(br#"{"title": "T", "formats": []}"#).unwrap();
        assert!(sub_choices(&none, "en").is_empty());
    }

    /// #2731: Subtitles only picks the interface's language when the video has it, the
    /// uploader's before the automatic captions; else the video's own language; else the first.
    #[test]
    fn subtitles_only_picks_a_language_at_once() {
        let json = r#"{"title": "T", "language": "en", "formats": [],
            "subtitles": {"fr": [{"name": "French"}], "pt-BR": [{"name": "Portuguese"}]},
            "automatic_captions": {"en-orig": [{"name": "English (Original)"}],
                "en": [{"name": "English"}], "fr": [{"name": "French"}],
                "de": [{"name": "German"}]}}"#;
        let v = parse(json.as_bytes()).unwrap();
        let picked = |wanted: &str, spoken: Option<&str>| {
            let subs = sub_choices(&v, wanted);
            subs_only_pick(&subs, wanted, spoken).map(|s| (s.code.clone(), s.automatic))
        };
        let lang = |c: &str, a: bool| Some((c.to_owned(), a));
        assert_eq!(
            picked("fr", Some("en")),
            lang("fr", false),
            "the uploader's first"
        );
        assert_eq!(
            picked("pt", Some("en")),
            lang("pt-BR", false),
            "a variant of it"
        );
        assert_eq!(
            picked("de", Some("en")),
            lang("de", true),
            "else the automatic one"
        );
        assert_eq!(
            picked("en", Some("en")),
            lang("en", true),
            "the exact code first"
        );
        assert_eq!(
            picked("ja", Some("en")),
            lang("en", true),
            "else the video's own"
        );
        assert_eq!(
            picked("ja", None),
            lang("fr", false),
            "else the first listed"
        );
        assert_eq!(picked("", Some("")), lang("fr", false), "nothing named");
        assert_eq!(subs_only_pick(&[], "en", Some("en")), None, "none offered");
    }

    #[test]
    fn junk_is_not_a_video() {
        assert!(parse(b"not json").is_none());
    }

    /// A page like Bilibili's: every picture and every sound its own format, none with both,
    /// each height in several codecs (#1240: `video-get` asked for `b`, a file with both, and
    /// yt-dlp said "Requested format is not available").
    const BILIBILI: &str = r#"{"title": "A video", "duration": 300, "formats": [
        {"format_id": "30280", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "tbr": 320, "filesize": 12000000},
        {"format_id": "30232", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "tbr": 128, "filesize": 4800000},
        {"format_id": "30216", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "tbr": 64, "filesize": 2400000},
        {"format_id": "100026", "ext": "mp4", "height": 1080, "fps": 30, "vcodec": "av01.0.08M.08", "acodec": "none", "filesize": 60000000},
        {"format_id": "30077", "ext": "mp4", "height": 1080, "fps": 30, "vcodec": "hev1.1.6.L150.90", "acodec": "none", "filesize": 70000000},
        {"format_id": "30080", "ext": "mp4", "height": 1080, "fps": 30, "vcodec": "avc1.640032", "acodec": "none", "filesize": 90000000},
        {"format_id": "30064", "ext": "mp4", "height": 720, "fps": 30, "vcodec": "avc1.640028", "acodec": "none", "filesize": 50000000},
        {"format_id": "30032", "ext": "mp4", "height": 480, "fps": 30, "vcodec": "avc1.64001F", "acodec": "none", "filesize": 25000000},
        {"format_id": "30016", "ext": "mp4", "height": 360, "fps": 30, "vcodec": "avc1.64001E", "acodec": "none", "filesize": 15000000}]}"#;

    /// #1240: with nothing asked, the window's first choice: the best picture merged with the
    /// best sound, never a file with both that the page doesn't have.
    #[test]
    fn the_best_of_separate_pictures_and_sounds() {
        let v = parse(BILIBILI.as_bytes()).unwrap();
        let c = choices(&v, true);
        let p = pick(&c, None).unwrap();
        assert_eq!((p.index, p.instead_of), (0, None));
        assert_eq!(p.choice.height, Some(1080));
        assert_eq!(p.choice.codec.as_deref(), Some("AV1"));
        assert_eq!(
            p.choice.selector,
            "100026+30280/bv*[height=1080][vcodec^=av01]+ba/bv*[height=1080]+ba/b[height=1080]"
        );
        assert_eq!(p.choice.ext, "mp4");
        assert_eq!(p.choice.size, Some(60_000_000 + 12_000_000));
        // A height it has: its best line.
        let p = pick(&c, Some(720)).unwrap();
        assert_eq!(p.instead_of, None);
        assert_eq!(
            p.choice.selector,
            "30064+30280/bv*[height=720][vcodec^=avc1]+ba/bv*[height=720]+ba/b[height=720]"
        );
    }

    /// #1240: a height the page doesn't offer: the nearest below it, said; below every one, the
    /// nearest above.
    #[test]
    fn a_height_not_offered_takes_the_nearest_below() {
        let v = parse(BILIBILI.as_bytes()).unwrap();
        let c = choices(&v, true);
        let p = pick(&c, Some(4320)).unwrap();
        assert_eq!(p.instead_of, Some(4320));
        assert_eq!((p.index, p.choice.height), (0, Some(1080)));
        assert_eq!(p.choice.codec.as_deref(), Some("AV1"));
        let p = pick(&c, Some(600)).unwrap();
        assert_eq!((p.choice.height, p.instead_of), (Some(480), Some(600)));
        assert!(p.choice.selector.starts_with("30032+30280/"));
        let p = pick(&c, Some(144)).unwrap();
        assert_eq!((p.choice.height, p.instead_of), (Some(360), Some(144)));
        // Nothing listed: nothing picked.
        assert_eq!(pick(&[], None), None);
        assert_eq!(pick(&[], Some(720)), None);
    }

    /// #1240: without ffmpeg such a page has no video to give with its sound: only the sound
    /// is listed, and a height finds nothing.
    #[test]
    fn separate_pictures_need_ffmpeg() {
        let v = parse(BILIBILI.as_bytes()).unwrap();
        assert!(needs_merging(&v));
        let c = choices(&v, false);
        assert!(is_audio(pick(&c, None).unwrap().choice));
        assert_eq!(pick(&c, Some(1080)), None);
    }

    /// `page`'s yt-dlp answer with only the formats `keep` keeps.
    fn only(page: &str, keep: impl Fn(&serde_json::Value) -> bool) -> Video {
        let mut v: serde_json::Value = serde_json::from_str(page).unwrap();
        let formats: Vec<serde_json::Value> = v["formats"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| keep(f))
            .cloned()
            .collect();
        v["formats"] = serde_json::Value::Array(formats);
        parse(&serde_json::to_vec(&v).unwrap()).unwrap()
    }

    /// The codec yt-dlp names for a format's picture or sound (`""` when it says none).
    fn codec<'a>(f: &'a serde_json::Value, key: &str) -> &'a str {
        f[key].as_str().unwrap_or("")
    }

    /// #1439: YouTube's answers (yt-dlp 2026.08.19): after the best (AV1), the tallest H.264
    /// picture with the AAC sound, the very formats yt-dlp is asked for, sized from their bytes,
    /// then, should the page no longer offer them, the nearest H.264 and AAC at or below that
    /// height. The same in the HDR video: its H.264 is SDR, and its AAC is the sound, not the
    /// quieter DRC copy.
    #[test]
    fn the_most_compatible_is_h264_with_aac() {
        let v = parse(PORTRAIT.as_bytes()).unwrap();
        let c = choices(&v, true);
        assert_eq!(c[0].label, "3840p MP4 · AV1 · 60 fps");
        let m = &c[1];
        assert!(is_compatible(m));
        assert_eq!(m.label, "Most compatible (H.264 + AAC) · 1920p");
        assert_eq!(
            m.selector,
            "299+140/bv[vcodec^=avc][height<=1920]+ba[acodec^=mp4a]\
             /b[vcodec^=avc][acodec^=mp4a][height<=1920]"
        );
        assert_eq!(m.size, Some(117_587_291 + 2_934_637));
        assert!(!m.approx);
        assert_eq!(
            (m.height, m.fps, m.codec.as_deref(), m.range.as_deref()),
            (Some(1920), Some(60), Some("H.264"), None)
        );
        assert_eq!(m.ext, "mp4");
        assert!(!is_audio(m) && holds_subtitles(m));
        assert_eq!(c.iter().filter(|c| is_compatible(c)).count(), 1);
        // Its formats are an H.264 picture and AAC sound, as yt-dlp lists them.
        let raw: serde_json::Value = serde_json::from_str(PORTRAIT).unwrap();
        let format = |id: &str| {
            raw["formats"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["format_id"] == id)
                .unwrap()
                .clone()
        };
        assert!(codec(&format("299"), "vcodec").starts_with("avc1."));
        assert_eq!(codec(&format("299"), "acodec"), "none");
        assert!(codec(&format("140"), "acodec").starts_with("mp4a."));

        let v = parse(HDR.as_bytes()).unwrap();
        let c = choices(&v, true);
        assert_eq!(c[0].codec.as_deref(), Some("AV1"));
        assert_eq!(c[1].label, "Most compatible (H.264 + AAC) · 1080p");
        assert!(c[1].selector.starts_with("299+140/"), "{}", c[1].selector);
        assert_eq!(c[1].size, Some(57_607_872 + 1_640_706));

        // Without ffmpeg YouTube has no file of both: no such line.
        assert!(!choices(&v, false).iter().any(is_compatible));
    }

    /// #1439: a page without an H.264 picture, or without AAC sound, has no most compatible line:
    /// nothing is converted.
    #[test]
    fn no_h264_with_aac_no_most_compatible() {
        let h264 = |f: &serde_json::Value| codec(f, "vcodec").starts_with("avc");
        let aac = |f: &serde_json::Value| codec(f, "acodec").starts_with("mp4a");
        for page in [PORTRAIT, HDR] {
            // AV1 and VP9 with Opus only.
            let v = only(page, |f| !h264(f) && !aac(f));
            let c = choices(&v, true);
            assert!(c.iter().any(|c| c.height.is_some()), "videos are listed");
            assert!(!c.iter().any(is_compatible));
            // H.264 with Opus only; AAC with AV1 and VP9 only.
            assert!(
                !choices(&only(page, |f| !aac(f)), true)
                    .iter()
                    .any(is_compatible)
            );
            assert!(
                !choices(&only(page, |f| !h264(f)), true)
                    .iter()
                    .any(is_compatible)
            );
        }
        // An HDR H.264 picture isn't one, nor Dolby Vision's on H.264.
        let json = r#"{"title": "T", "formats": [
            {"format_id": "a", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "filesize": 10},
            {"format_id": "h", "ext": "mp4", "height": 1080, "vcodec": "avc1.640028", "acodec": "none", "dynamic_range": "HDR10", "filesize": 100},
            {"format_id": "d", "ext": "mp4", "height": 1080, "vcodec": "dva1.10.09", "acodec": "none", "filesize": 100}]}"#;
        assert!(
            !choices(&parse(json.as_bytes()).unwrap(), true)
                .iter()
                .any(is_compatible)
        );
    }

    /// #1439: a file of both, H.264 and AAC in an MP4 (a stream's variants, YouTube's 360p), is
    /// one with or without ffmpeg; one in another container only once ffmpeg makes it an MP4.
    #[test]
    fn the_most_compatible_file_of_both() {
        let json = r#"{"title": "T", "formats": [
            {"format_id": "hls-720", "ext": "mp4", "height": 720, "vcodec": "avc1.4D401F", "acodec": "mp4a.40.2", "protocol": "m3u8_native", "tbr": 2500},
            {"format_id": "flv-1080", "ext": "flv", "height": 1080, "vcodec": "avc1.640028", "acodec": "mp4a.40.2", "filesize": 900},
            {"format_id": "av1-1080", "ext": "mp4", "height": 1080, "vcodec": "av01.0.08M.08", "acodec": "opus", "filesize": 800}]}"#;
        let v = parse(json.as_bytes()).unwrap();
        let with = choices(&v, true);
        let m = with.iter().find(|c| is_compatible(c)).unwrap();
        assert_eq!(m.label, "Most compatible (H.264 + AAC) · 1080p");
        assert!(m.selector.starts_with("flv-1080/"), "{}", m.selector);
        let without = choices(&v, false);
        let m = without.iter().find(|c| is_compatible(c)).unwrap();
        assert_eq!(m.label, "Most compatible (H.264 + AAC) · 720p");
        assert_eq!(
            m.selector,
            "hls-720/b[vcodec^=avc][acodec^=mp4a][height<=720]"
        );
        assert_eq!(m.ext, "mp4");
    }

    /// #1439: YouTube's surround AAC (258, 5.1) is the best sound of some videos (Big Buck
    /// Bunny's, live 2026-11-18); the most compatible takes the stereo one (140), which every
    /// player takes.
    #[test]
    fn the_most_compatible_sound_is_stereo() {
        let page = r#"{"title": "T", "formats": [
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "audio_channels": 2, "quality": 3, "filesize": 10},
            {"format_id": "258", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "audio_channels": 6, "quality": 3, "filesize": 30},
            {"format_id": "401", "ext": "mp4", "height": 2160, "vcodec": "av01.0.13M.08", "acodec": "none", "filesize": 300},
            {"format_id": "299", "ext": "mp4", "height": 1080, "vcodec": "avc1.64002a", "acodec": "none", "filesize": 100}]}"#;
        let c = choices(&parse(page.as_bytes()).unwrap(), true);
        assert!(c[0].selector.starts_with("401+258/"), "{}", c[0].selector);
        assert!(c[1].selector.starts_with("299+140/"), "{}", c[1].selector);
        assert_eq!(c[1].size, Some(110));
        // Only surround: that one.
        let surround = page.replace(r#""audio_channels": 2"#, r#""audio_channels": 6"#);
        let c = choices(&parse(surround.as_bytes()).unwrap(), true);
        assert!(is_compatible(&c[1]) && c[1].selector.starts_with("299+258/"));
    }

    /// #1439: a page whose best is H.264 with AAC already has no second line for it; the command
    /// line's `-q compatible` takes the best then.
    #[test]
    fn the_most_compatible_is_not_listed_twice() {
        let page = r#"{"title": "T", "formats": [
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "filesize": 10},
            {"format_id": "137", "ext": "mp4", "height": 1080, "vcodec": "avc1.640028", "acodec": "none", "filesize": 100},
            {"format_id": "136", "ext": "mp4", "height": 720, "vcodec": "avc1.4d401f", "acodec": "none", "filesize": 50}]}"#;
        let v = parse(page.as_bytes()).unwrap();
        let c = choices(&v, true);
        assert!(!c.iter().any(is_compatible));
        assert!(c[0].selector.starts_with("137+140/"));
        let m = compatible_choice(&v, true).unwrap();
        assert!(m.selector.starts_with("137+140/"));
        assert!(same_download(&c[0], &m));
        assert_eq!(m.label, "Most compatible (H.264 + AAC) · 1080p");
    }

    /// #1439: the most compatible line is never a height's pick: `-q 1080` and the window's
    /// default take the video lines as before.
    #[test]
    fn a_height_never_picks_the_most_compatible() {
        let v = parse(HDR.as_bytes()).unwrap();
        let c = choices(&v, true);
        assert_eq!(pick(&c, None).unwrap().index, 0);
        let p = pick(&c, Some(1080)).unwrap();
        assert!(!is_compatible(p.choice));
        assert_eq!(p.choice.height, Some(1080));
        assert_eq!(p.instead_of, None);
    }

    /// #1439: the selector for every video of a playlist, and a choice's nearest.
    #[test]
    fn the_most_compatible_selector() {
        assert_eq!(
            compatible_selector(true, None),
            "bv[vcodec^=avc]+ba[acodec^=mp4a]/b[vcodec^=avc][acodec^=mp4a]"
        );
        assert_eq!(
            compatible_selector(false, Some(720)),
            "b[vcodec^=avc][acodec^=mp4a][height<=720]"
        );
        // A choice that names no exact height isn't moved to another one (video.rs, #94).
        assert!(!compatible_selector(true, Some(1080)).contains("[height="));
    }
    /// #1961: a YouTube video with dubbed tracks (yt-dlp 2026.08: each sound format once per
    /// language, `251-0`…, the original's `language_preference` 10), cut down.
    const DUBBED: &str = r#"{"title": "T", "duration": 272, "language": "en", "formats": [
        {"format_id": "251-0", "ext": "webm", "vcodec": "none", "acodec": "opus", "language": "fr", "language_preference": -1, "filesize": 4537616, "tbr": 133},
        {"format_id": "251-1", "ext": "webm", "vcodec": "none", "acodec": "opus", "language": "de", "language_preference": -1, "filesize": 4674698, "tbr": 137},
        {"format_id": "251-7", "ext": "webm", "vcodec": "none", "acodec": "opus", "language": "en", "language_preference": 10, "filesize": 4235275, "tbr": 124},
        {"format_id": "140-0", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "language": "de", "language_preference": -1, "filesize": 4406590},
        {"format_id": "140-2", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "language": "fr", "language_preference": -1, "filesize": 4406590},
        {"format_id": "140-7", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "language": "en", "language_preference": 10, "filesize": 4406215},
        {"format_id": "233-1", "ext": "mp4", "vcodec": "none", "acodec": null, "language": "de\"]/b", "protocol": "m3u8_native"},
        {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1.42001E", "acodec": "mp4a.40.2", "language": "en", "filesize": 9000000},
        {"format_id": "399", "ext": "mp4", "height": 1080, "fps": 30, "vcodec": "av01.0.08M.08", "acodec": "none", "filesize": 40000000},
        {"format_id": "137", "ext": "mp4", "height": 1080, "fps": 30, "vcodec": "avc1.640028", "acodec": "none", "filesize": 60000000}]}"#;

    #[test]
    fn a_videos_sound_languages_the_original_first() {
        let v = parse(DUBBED.as_bytes()).unwrap();
        let langs = sound_languages(&v);
        let codes: Vec<(&str, bool)> = langs
            .iter()
            .map(|l| (l.code.as_str(), l.original))
            .collect();
        // A language a selector can't name is none (the HLS one's here).
        assert_eq!(codes, [("en", true), ("de", false), ("fr", false)]);
        assert_eq!(pick_language(&langs, "DE").map(|l| &*l.code), Some("de"));
        assert_eq!(pick_language(&langs, "fr-CA").map(|l| &*l.code), Some("fr"));
        assert_eq!(pick_language(&langs, "ja"), None);
        // One language: nothing to choose, the choices as before.
        let one = parse(PORTRAIT.as_bytes()).unwrap();
        assert!(sound_languages(&one).is_empty());
        assert_eq!(choices_in(&one, true, Some("de")), choices(&one, true));
        assert!(choices(&one, true).iter().all(|c| c.language.is_none()));
    }

    /// #1961: a page that doesn't say its language (an HLS stream's sounds, as yt-dlp's generic
    /// reader lists them): the original is the one yt-dlp picks by default (`DEFAULT=YES`).
    #[test]
    fn the_original_of_a_stream_is_yt_dlps_pick() {
        let page = |picked: &str| {
            format!(
                r#"{{"title": "T", "duration": 20, "format_id": "{picked}", "formats": [
                {{"format_id": "hls-group_aud-audio_2", "ext": "mp4", "vcodec": "none", "language": "de", "protocol": "m3u8_native"}},
                {{"format_id": "hls-group_aud-audio_1", "ext": "mp4", "vcodec": "none", "language": "en", "protocol": "m3u8_native"}},
                {{"format_id": "hls-764", "ext": "mp4", "height": 360, "vcodec": "avc1.64001e", "acodec": "none", "protocol": "m3u8_native"}}]}}"#
            )
        };
        let langs = |picked: &str| -> Vec<(String, bool)> {
            sound_languages(&parse(page(picked).as_bytes()).unwrap())
                .into_iter()
                .map(|l| (l.code, l.original))
                .collect()
        };
        assert_eq!(
            langs("hls-764+hls-group_aud-audio_1"),
            [("en".to_owned(), true), ("de".to_owned(), false)]
        );
        assert_eq!(
            langs("hls-764+hls-group_aud-audio_2"),
            [("de".to_owned(), true), ("en".to_owned(), false)]
        );
        // Nothing says which: none marked, by code.
        assert_eq!(
            langs("hls-764"),
            [("de".to_owned(), false), ("en".to_owned(), false)]
        );
    }

    #[test]
    fn the_choices_in_a_dubbed_language_take_its_sound() {
        let v = parse(DUBBED.as_bytes()).unwrap();
        let de = choices_in(&v, true, Some("de"));
        assert!(de.iter().all(|c| c.language.as_deref() == Some("de")));
        let by = |label: &str| {
            de.iter()
                .find(|c| c.label == label)
                .unwrap_or_else(|| panic!("{label}"))
        };
        // The picture with that language's best sound, sized with it; should the page no longer
        // offer them, the nearest in that language, else the original's.
        let av1 = by("1080p MP4 · AV1 · 30 fps");
        assert_eq!(
            av1.selector,
            "399+251-1/bv*[height=1080][vcodec^=av01]+ba[language=de]/bv*[height=1080][vcodec^=av01]+ba/bv*[height=1080]+ba[language=de]/bv*[height=1080]+ba/b[height=1080]"
        );
        assert_eq!(av1.size, Some(40000000 + 4674698));
        // The 360p that carries the English sound isn't a German line.
        assert!(!de.iter().any(|c| c.height == Some(360)));
        let compatible = de.iter().find(|c| is_compatible(c)).unwrap();
        assert!(
            compatible.selector.starts_with(
                "137+140-0/bv[vcodec^=avc][height<=1080]+ba[language=de][acodec^=mp4a]/"
            ),
            "{}",
            compatible.selector
        );
        assert_eq!(
            by("Audio only original WEBM").selector,
            "251-1/ba[language=de]/ba"
        );
        assert_eq!(
            by("Audio only original M4A").selector,
            "140-0/ba[language=de]/ba"
        );
        let mp3 = by("Audio only MP3 320 kbps");
        assert_eq!(mp3.selector, "mp3:320[language=de]");
        assert!(original_sound(&by("Audio only original M4A").selector));
        // Converted from that language's sound, else the original's.
        assert_eq!(
            audio_conversion(&mp3.selector),
            Some(AudioOut {
                format: "mp3",
                quality: Some("320K".into()),
                sound: "ba[language=de]/ba/b".into(),
            })
        );
        assert_eq!(
            audio_conversion("opus:[language^=pt]").map(|a| a.sound),
            Some("ba[language^=pt]/ba/b".into())
        );
        // Without a language, as before; anything else after it isn't a conversion.
        assert_eq!(
            audio_conversion("flac:").map(|a| a.sound),
            Some("ba/b".into())
        );
        assert_eq!(audio_conversion("mp3:320[height=1]"), None);
        assert_eq!(audio_conversion("mp3:320[language=de]/b"), None);
        // The original is the default, and a language the page doesn't have is it too.
        assert_eq!(choices_in(&v, true, None), choices_in(&v, true, Some("en")));
        assert_eq!(
            choices_in(&v, true, Some("ja")),
            choices_in(&v, true, Some("en"))
        );
        let en = choices_in(&v, true, None);
        assert!(en.iter().any(|c| c.height == Some(360)));
    }

    #[test]
    fn one_list_for_every_language() {
        let v = parse(DUBBED.as_bytes()).unwrap();
        let all = choices_by_language(&v, true, Some("de"));
        let sounds: Vec<(&str, &str)> = all
            .iter()
            .filter(|c| original_sound(&c.selector))
            .map(|c| (c.selector.as_str(), c.language.as_deref().unwrap()))
            .collect();
        // Options' language's first, then each other's best sound as the site has it.
        assert_eq!(
            sounds,
            [
                ("251-1/ba[language=de]/ba", "de"),
                ("140-0/ba[language=de]/ba", "de"),
                ("251-7/ba[language=en]/ba", "en"),
                ("251-0/ba[language=fr]/ba", "fr"),
            ]
        );
        assert!(all[0].selector.starts_with("399+251-1/"));
        // The conversions after them, in Options' language.
        assert_eq!(all.last().unwrap().selector, "flac:[language=de]");
        // No language in Options (or one the video doesn't have): the original's first.
        assert!(
            choices_by_language(&v, true, None)[0]
                .selector
                .starts_with("399+251-7/")
        );
        assert!(
            choices_by_language(&v, true, Some("ja"))[0]
                .selector
                .starts_with("399+251-7/")
        );
    }

    #[test]
    fn a_selector_prefers_a_language_its_sound_falls_back_from() {
        let de = language_filter("de", true).unwrap();
        assert_eq!(de, "[language^=de]");
        assert_eq!(language_filter("pt-BR", false).unwrap(), "[language=pt-BR]");
        assert_eq!(language_filter("pt-BR", true).unwrap(), "[language^=pt]");
        for bad in ["", "und", "de]/b", "de\"", "-x", "a b"] {
            assert_eq!(language_filter(bad, true), None, "{bad}");
        }
        // A playlist's qualities (#69): each takes the best sound in that language, else the
        // one it took before.
        assert_eq!(
            with_language("bv*+ba/b", &de),
            "bv*+ba[language^=de]/bv*+ba/b"
        );
        assert_eq!(
            with_language("bv*[height<=1080]+ba/b[height<=1080]", &de),
            "bv*[height<=1080]+ba[language^=de]/bv*[height<=1080]+ba/b[height<=1080]"
        );
        assert_eq!(
            with_language(&compatible_selector(true, None), &de),
            "bv[vcodec^=avc]+ba[language^=de][acodec^=mp4a]/bv[vcodec^=avc]+ba[acodec^=mp4a]/b[vcodec^=avc][acodec^=mp4a]"
        );
        assert_eq!(with_language("ba", &de), "ba[language^=de]/ba");
        assert_eq!(with_language("b", &de), "b");
        assert_eq!(with_language("mp3:320", &de), "mp3:320[language^=de]");
        assert_eq!(with_language("opus:", &de), "opus:[language^=de]");
        // Once only, and never with a filter that isn't a language's.
        assert_eq!(
            with_language("ba[language^=de]/ba", &de),
            "ba[language^=de]/ba"
        );
        assert_eq!(with_language("bv*+ba", "[height=1]"), "bv*+ba");
        assert!(sound_only(&with_language("ba", &de), ""));
        assert!(sound_only(&with_language("flac:", &de), ""));
    }

    #[test]
    fn sec_fetch_args_computes_site_from_referer() {
        let args = sec_fetch_args(
            "https://video.cizgivedizi.net/abc",
            Some("https://cizgivedizi.net/dizi/bluey"),
        )
        .unwrap();
        assert_eq!(
            args,
            vec![
                "--add-header",
                "Sec-Fetch-Site:same-site",
                "--add-header",
                "Sec-Fetch-Mode:no-cors",
                "--add-header",
                "Sec-Fetch-Dest:video",
            ]
        );
        assert!(is_forbidden_lookup("HTTP Error 403: Forbidden"));
        assert!(!is_forbidden_lookup("HTTP Error 404: Not Found"));
        assert!(!is_forbidden_lookup("[youtube] a403b: Video unavailable"));
    }

    /// YouTube as it answers: the page's `language` is the picked file's, which can be a dub's, and
    /// its one file with picture and sound says `en` where the original sound says `en-US`.
    #[test]
    fn the_sites_original_beats_the_page_language() {
        let page = |language: &str, rank: &str| {
            parse(
                format!(
                    r#"{{"title": "t", "language": "{language}", "formats": [
                    {{"format_id": "1", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "language": "ar", "language_preference": -1}},
                    {{"format_id": "2", "ext": "m4a", "vcodec": "none", "acodec": "mp4a.40.2", "language": "en-US", "language_preference": {rank}}},
                    {{"format_id": "18", "ext": "mp4", "vcodec": "avc1", "acodec": "mp4a.40.2", "height": 360, "language": "en", "language_preference": -1}}
                    ]}}"#
                )
                .as_bytes(),
            )
            .unwrap()
        };
        let codes = |v: &Video| {
            sound_languages(v)
                .into_iter()
                .map(|l| (l.code, l.original))
                .collect::<Vec<_>>()
        };
        let english_first = vec![("en-US".to_owned(), true), ("ar".to_owned(), false)];
        assert_eq!(codes(&page("ar", "10")), english_first);
        assert_eq!(codes(&page("en", "10")), english_first);
    }
}
