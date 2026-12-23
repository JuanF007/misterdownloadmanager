//! Mister Download Manager's command channel (shared by the app, its command line and the browser host).
//! Single-instance command channel. The running app listens on a localhost port and writes
//! `{port, token}` to `%APPDATA%\misterdownloadmanager\ipc.json`; a second launch (IDM-style command line)
//! or the browser's native messaging host sends one JSON line per command, carrying the token.
//! Only connections from 127.0.0.1 with the right token are accepted.

pub mod api;
pub mod aria2;
pub mod browsers;
pub mod capture;
pub mod extension;
pub mod pages;
pub mod siterules;
pub mod writable;

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// A request to the running app.
#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Command {
    /// The URL to download (`/d`).
    pub url: Option<String>,
    /// Save folder (`/p`) and file name (`/f`).
    pub dir: Option<String>,
    pub name: Option<String>,
    /// The checksum the finished file must have, as the command line takes it (`sha256:…`, a
    /// bare hex value, …): `mdm_engine::verify::Hash` reads it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checksum: Option<String>,
    /// `/a`: add to the main queue, don't start.
    pub later: bool,
    /// `/n`: silent — no Download File Info dialog.
    pub silent: bool,
    /// `/s`: start the main queue.
    pub start_queue: bool,
    /// From the browser: request context to reuse.
    pub referer: Option<String>,
    /// From the browser (#607): the web page the download was started from, whole (its tab's
    /// address; a link's opened in a tab of its own, the tab that opened it), where the Referer
    /// is often cut to the site's address by the page's referrer policy. Kept with the download:
    /// Refresh download address opens it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_url: Option<String>,
    /// From the browser (#900): the `Origin` its page's player sent with a video's stream or
    /// file (`video_page`, `video_lookup`), sent again with it, its playlists and each of its
    /// pieces, as a site's video server may serve its own pages' players only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    pub cookies: Option<String>,
    /// From the browser: its cookies, each with the domain, path and flags the browser keeps
    /// for it. For a video, yt-dlp's cookie file: yt-dlp may ask another host than the page's (a
    /// YouTube Music page is looked up on www.youtube.com), and a cookie of `.youtube.com` goes
    /// there too. For a file (#1540), those of every host its download went through in the
    /// browser (its address, its redirects, `final_url`), partitioned (CHIPS) ones of its page
    /// included: the download's cookie jar sends each to the hosts it belongs to, never to
    /// another. An older extension sends `cookies` only.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cookie_jar: Vec<BrowserCookie>,
    /// From the browser (a YouTube page): which of the browser's signed-in Google accounts the
    /// page used. The cookie jar signs every account in at once; YouTube picks one by its index
    /// (`X-Goog-AuthUser`) and a brand channel by its page id (`X-Goog-PageId`). None for the
    /// first account, which yt-dlp picks anyway, and from an older extension.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub google_account: Option<GoogleAccount>,
    pub user_agent: Option<String>,
    /// From the browser: where its redirects from `url` ended (`url` stays the address asked
    /// for, so an expired signed link can be renewed from it).
    pub final_url: Option<String>,
    /// From the browser: the size and type its own download had (no need to look them up).
    pub size: Option<u64>,
    pub mime: Option<String>,
    /// From the browser: a form's download, re-sent as a POST with this body and its
    /// Content-Type (`post_type`).
    pub post: Option<String>,
    pub post_type: Option<String>,
    /// From a private (incognito) window: the download is not written to the saved list, unless
    /// the app's Options → General → "Keep private-window downloads in the list" is on.
    pub private: bool,
    /// Set by the native messaging host alone, on the download the browser itself handed over
    /// (its own download, cancelled in the browser): not by the command line, the automation API
    /// or MCP, whatever cookies or Referer they carry. The one a waiting download's fresh
    /// address is taken from. Not in the published schema; older senders leave it off (false).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[schemars(skip)]
    pub browser_handoff: bool,
    /// From the browser (#42): the proxy it uses for this address ("http://host:port",
    /// "https://…", "socks5h://…", "socks4://…"), set by a VPN or proxy extension or its
    /// settings; or its proxy auto-config script's text. The app downloads through the same
    /// one (Options → Proxy / Socks → "Use proxy/socks from a browser's request").
    pub proxy: Option<String>,
    pub proxy_pac: Option<String>,
    /// That proxy asked the browser for a login, which the extension that set it answers with
    /// its own: no other program can have it.
    pub proxy_login: bool,
    /// Automation API (off by default, beyond IDM): `"list"` asks for every download as JSON.
    pub query: Option<String>,
    /// Automation API: turn it on or off.
    pub api: Option<bool>,
    /// Automation API: `"pause"`, `"start"`, `"remove"` (off the list, its file kept) or
    /// `"delete"` (with its file) the downloads `ids`; answered with what was done and skipped.
    /// `"start_queue"` / `"stop_queue"` start or stop the queue named `queue`.
    pub action: Option<String>,
    pub ids: Vec<u64>,
    /// A category for `url` (its `key` in the list's `categories`); none: by the file's type.
    pub category: Option<String>,
    /// A queue by name: where `url` waits (with `later`), or the one `action` starts or stops.
    pub queue: Option<String>,
    /// Sent by the remote control (#141, crates/remote) on behalf of a paired device, never read
    /// from a request line: no window opens for it, and it may only add, list and act.
    #[serde(skip)]
    pub remote: bool,
    /// The remote control: an uploaded .torrent file's bytes (never read from a request line).
    #[serde(skip)]
    pub torrent_file: Option<Vec<u8>>,
    /// The remote control (#2141): a file a paired MDM hands over (never read from a request
    /// line): where it goes, then the file placed there, for the list.
    #[serde(skip)]
    #[schemars(skip)]
    pub received: Option<Received>,
    /// Set by the Android app alone, on a download another app on the phone handed over (#2173,
    /// never read from a request line): any app can send one, so the download's window always
    /// opens and a duplicate is always asked about, whatever Options says.
    #[serde(skip)]
    #[schemars(skip)]
    pub ask_first: bool,
    /// The aria2-compatible RPC server (#2171, crates/aria2): a program speaking aria2's RPC asks
    /// (never read from a request line); answered with an [`aria2::Answer`].
    #[serde(skip)]
    #[schemars(skip)]
    pub aria2: Option<aria2::Ask>,
    /// Send to device (#2141, `misterdownloadmanager-cli devices`, `pair-with`, `send`,
    /// `unpair`; automation API): the MDMs this one sends to, pairing with one, sending
    /// downloads to one, unpairing ([`api::DevicesAnswer`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub send_to: Option<SendTo>,
    /// The remote control (#157, `misterdownloadmanager-cli pair`): show a new pairing code;
    /// answered with it, the page's addresses and a QR code to scan ([`api::PairAnswer`]).
    pub pair: bool,
    /// `/exit` (beyond IDM): the running app saves and quits (the installer, before an upgrade
    /// or an uninstall). Starts nothing when no app runs.
    pub exit: bool,
    /// `/startup` (beyond IDM): started with the session (Options → General → Launch on
    /// startup, or the installer's "Start when Windows starts", #226): MDM starts in the
    /// notification area, its window hidden. Changes nothing in a running app.
    pub startup: bool,
    /// `/fromhost` (beyond IDM, #1333): started by the browser native messaging host:
    /// starts hidden without marking an OS session login.
    pub hidden: bool,
    /// `/show <window>` (beyond IDM): the running app opens one of its windows by name, for
    /// screenshots and scripted checks (tools/lab/docs-shots.ps1): `addurl`, `batch`, `find`,
    /// `scheduler`, `about`, `language`, `shortcuts`, `speedlimit`, `properties`, `delete`,
    /// `progress`, `existing-files`, `video-page`, `video-helpers`, `video-subs`,
    /// `torrent-settings[:general|sharing|connection|peers|trackers|own-trackers|banned]`,
    /// `add-trackers`, `menu` (the first download's right-click menu),
    /// `options[:general|types|saveto|downloads|connection|proxy|logins|sounds|regional|panels]`.
    pub show: Option<String>,
    /// From the browser's download button over a video: open the Download video window for this
    /// page (its address; an embedded player's own).
    pub video_page: Option<String>,
    /// With `video_page` (the MCP server's add_download, #3163): answer whether the window
    /// opened, an [`api::AddAnswer`] or an [`api::ErrorAnswer`] (`no-window` in an app started
    /// without one), instead of `ok`. The folder (`dir`), file name (`name`) and sign-in given go
    /// to the window.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub video_page_answer: bool,
    /// The title of the page the button was clicked on (the tab's, for a player in a frame of
    /// it), without the site's name (`Film | Site` is `Film`: the extension's `withoutSiteName`):
    /// a video yt-dlp knows only by its address is named by it.
    pub video_title: Option<String>,
    /// With `video_page`, from that button's "Download a part from here..." (#1662): the window
    /// opens with Part ticked, From this many seconds into the video (where its player was).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_part_from: Option<u32>,
    /// From the browser's quality menu over a video (the button's click): look this video up
    /// with yt-dlp, off the window, and answer at once with a token to ask about it
    /// ([`api::VideoLookupAnswer`], `pending`). The browser's request context (`referer`,
    /// `cookies`, `cookie_jar`, `user_agent`, `private`) goes with it and stays the look-up's.
    pub video_lookup: Option<VideoLookup>,
    /// The quality menu: how is the look-up of this token going (`pending`, `ready` with the
    /// choices, `failed`, `list`, `gone`)?
    pub video_poll: Option<String>,
    /// The quality menu: download the choice made there, with the look-up's own selector and
    /// context (`private` must be the look-up's); answered `started` or `queued`, or
    /// `use-window` when it can't be (the Download video window then does it).
    pub video_pick: Option<VideoPick>,
    /// External subtitle tracks captured by the browser extension (`<track>` elements or
    /// subtitle network responses) for `video_page` or `video_lookup`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(skip)]
    pub external_subs: Vec<ExternalSub>,
    /// From that button's menu: never show it on this site (a host name) again.
    pub panel_hide_site: Option<String>,
    /// From that button's "Turn on" (after "Never on <site>"): show it on this site again.
    pub panel_show_site: Option<String>,
    /// With `video_page`, from that button over a video that plays a plain file (no stream, no
    /// page to read): `video_page` is that file, downloaded as any file at once, with no window.
    pub video_direct: bool,
    /// That button's "Show", once a download was added: the main window comes up with the newest
    /// download of this address (the video's page as it was looked up, or its file) selected.
    pub show_download: Option<String>,
    /// From the browser's right-click menu: the links of a page or a selection, offered in the
    /// list window to pick from (the browser's `referer` and `cookies` go with them).
    pub links: Vec<String>,
    /// With `links`: which part of a page's list they are, when the list was too long for one
    /// message from the browser ([`MAX_MESSAGE`]); the app adds the list once all its parts are
    /// in. None: the whole list (an older extension's, or a short one).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub links_part: Option<LinksPart>,
    /// With `links` (#1781): those of them that are pictures located on the page (shown in it,
    /// not links to them), which Link grabber hides while its "Hide images located on this web
    /// page" is ticked. Each is in `links` too, so an older app, which knows nothing of this,
    /// lists them as links. With `links_part`: those among this part's links.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub page_images: Vec<String>,
    /// From the browser's toolbar button: leave this site's downloads (a host name) to the
    /// browser from now on (Options → File types → excluded sites).
    pub exclude_site: Option<String>,
    /// That button's Undo (#404): the host name `exclude_site` listed is taken off the excluded
    /// sites again (a pattern of the user's own that covers it stays).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub include_site: Option<String>,
    /// From the browser's toolbar button (#1496, its native host asks): the newest downloads its
    /// popup lists, answered with an [`api::RecentAnswer`] whatever the automation API's switch,
    /// never for a paired device.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recent: Option<RecentAsk>,
    /// That list's buttons: act on one download (open it, show it in its folder, copy its file,
    /// share it, pause, resume…), answered with an [`api::RecentActAnswer`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recent_act: Option<RecentAct>,
}

/// The browser popup's list of downloads ([`Command::recent`], #1496): which ones, and the file
/// type icons it lacks.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct RecentAsk {
    /// One of [`RECENT_FILTERS`]: every download, those running, complete, or failed.
    pub filter: String,
    /// Words to find in the file's name or its address (case doesn't matter); empty: all.
    pub search: String,
    /// The most downloads answered, newest first (at most [`RECENT_MAX`]); 0: none, only the
    /// counts (the toolbar button's count of running downloads).
    pub limit: usize,
    /// The file type icons the popup has already (their keys): not sent again.
    pub have: Vec<String>,
    /// The icons' side in pixels (the popup's size for them at the screen's scale), 16 to 64.
    pub px: u32,
}

/// [`RecentAsk::filter`]'s values.
pub const RECENT_FILTERS: [&str; 4] = ["all", "running", "done", "failed"];

/// The most downloads one [`RecentAsk`] is answered with.
pub const RECENT_MAX: usize = 200;

/// One of the browser popup's buttons on a download ([`Command::recent_act`], #1496).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct RecentAct {
    /// One of [`RECENT_ACTS`].
    pub act: String,
    /// The download (its `id` in the list); none for `clear-done`.
    pub id: u64,
}

/// [`RecentAct::act`]'s values: open the file; show it selected in its folder; put the file on
/// the clipboard (to paste in a folder, a chat, an upload box); the system's share sheet
/// (Windows, macOS); stop it (resumable); resume it; download it again from the start; take it
/// off the list (its file kept); take it off the list and delete its file; take every complete
/// download off the list (their files kept).
pub const RECENT_ACTS: [&str; 10] = [
    "open",
    "folder",
    "copy-file",
    "share",
    "pause",
    "resume",
    "redownload",
    "remove",
    "delete",
    "clear-done",
];

/// The most parts a page's links come in ([`LinksPart`]): 256 messages of up to 1 MB each.
pub const MAX_LINK_PARTS: u32 = 256;

/// One part of a page's links ([`Command::links_part`]): the browser's extension sends a list
/// longer than the native host takes at once ([`MAX_MESSAGE`]) in parts, each with the page's
/// referrer and cookies, and the app puts them back together into one list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct LinksPart {
    /// The same in every part of one list, and in no other list's (random, made by the
    /// extension): letters, digits and `-`, at most 64.
    pub batch: String,
    /// This part's place in the list, from 0.
    pub index: u32,
    /// How many parts the list came in (at most [`MAX_LINK_PARTS`]).
    pub count: u32,
}

impl LinksPart {
    /// A part the app can place: a batch name it takes, and a place among at most
    /// [`MAX_LINK_PARTS`] parts.
    pub fn valid(&self) -> bool {
        (1..=64).contains(&self.batch.len())
            && self
                .batch
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && (1..=MAX_LINK_PARTS).contains(&self.count)
            && self.index < self.count
    }
}

/// One cookie as the browser keeps it (`cookies.getAll`'s fields, under the extension's names
/// too: `hostOnly`, `expirationDate`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct BrowserCookie {
    pub name: String,
    pub value: String,
    /// `.youtube.com` (sent to its subdomains too) or a host name.
    pub domain: String,
    /// Sent to `domain` itself only, never its subdomains.
    #[serde(alias = "hostOnly")]
    pub host_only: bool,
    pub path: String,
    /// Sent over HTTPS only.
    pub secure: bool,
    /// When it expires, in seconds since 1970; none: when the browser closes.
    #[serde(alias = "expirationDate")]
    pub expires: Option<f64>,
}

/// The Google account a YouTube page was signed in as ([`Command::google_account`]): the
/// account's place among the browser's signed-in ones (`authuser`, 0 for the first) and, for a
/// brand channel, its page id (the extension's `authUser` and `pageId`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct GoogleAccount {
    #[serde(alias = "authUser")]
    pub auth_user: u32,
    #[serde(alias = "pageId", skip_serializing_if = "Option::is_none")]
    pub page_id: Option<String>,
}

impl GoogleAccount {
    /// Not the first account's own channel: one yt-dlp wouldn't pick by itself.
    pub fn chosen(&self) -> bool {
        self.auth_user > 0
            || self
                .page_id
                .as_deref()
                .is_some_and(|p| !p.trim().is_empty())
    }
}

/// The video the browser's quality menu asks about ([`Command::video_lookup`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct VideoLookup {
    /// What yt-dlp looks up: the video's own file or its stream's manifest when the page plays
    /// one, else the page.
    pub address: String,
    /// The title of the page the button was clicked on, as [`Command::video_title`] has it: a
    /// video yt-dlp knows only by its address is named by it.
    pub title: Option<String>,
    /// The browser's cookie store the page is in (Firefox's containers): a choice is only taken
    /// from the same one.
    pub store_id: Option<String>,
    /// The asking menu lists the picture without its sound (#1735, "Video only, no sound"): its
    /// lines follow the others in the answer's `choices` ([`api::VideoChoice::silent`]). An older
    /// extension doesn't ask, and gets the list it always had.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub silent: bool,
}

/// An external subtitle track captured from the browser (network request or DOM `<track>`),
/// carried with a video page lookup or download.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct ExternalSub {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ext: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub referer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
}

/// A choice made in the browser's quality menu ([`Command::video_pick`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct VideoPick {
    /// The look-up's token.
    pub token: String,
    /// The choice's place in the look-up's `choices`.
    pub choice: usize,
    /// The cookie store the choice was made in: the look-up's, or it isn't taken.
    pub store_id: Option<String>,
    /// Selected subtitle code from [`api::VideoLookupAnswer::subtitles`] (`""` or None for default/none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_lang: Option<String>,
    /// Whether the selected subtitle is an automatic caption track.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_auto: Option<bool>,
    /// The menu's "Subtitles only" (#2731): the video's subtitles alone, as the Download video
    /// window's choice saves them, instead of a quality; in `sub_lang` when one was picked, else
    /// the language the window would pick. Sent only when the look-up's answer offered it
    /// ([`api::VideoLookupAnswer::subs_only`]), with `choice` [`SUBS_ONLY_CHOICE`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub subs_only: bool,
    /// The menu's "Thumbnail only" (#3524): the video's picture alone, saved as the Download video
    /// window's choice saves it, instead of a quality. Sent only when the look-up's answer offered
    /// it ([`api::VideoLookupAnswer::thumb_only`]), with `choice` [`THUMB_ONLY_CHOICE`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub thumb_only: bool,
}

/// [`VideoPick::choice`] with [`VideoPick::thumb_only`] (#3524): beyond every list, as
/// [`SUBS_ONLY_CHOICE`], for an app that doesn't know the field.
pub const THUMB_ONLY_CHOICE: usize = SUBS_ONLY_CHOICE + 1;

/// [`VideoPick::choice`] with [`VideoPick::subs_only`] (#2731): a place no menu has (0.6.0's
/// app takes at most 96 and refuses any other, answering `use-window`), so an app that doesn't
/// know `subs_only` never takes the pick as a quality and downloads a video instead.
pub const SUBS_ONLY_CHOICE: usize = 1 << 20;

impl Command {
    /// Asks for an answer (a JSON line) rather than "ok".
    pub fn wants_reply(&self) -> bool {
        self.query.is_some()
            || self.api.is_some()
            || self.action.is_some()
            || self.pair
            || self.send_to.is_some()
            || self.video_lookup.is_some()
            || self.video_poll.is_some()
            || self.video_pick.is_some()
            || self.recent.is_some()
            || self.recent_act.is_some()
            || (self.video_page.is_some() && self.video_page_answer)
            // An add's expected checksum is read before it is added: a bad one is answered,
            // not dropped while the add goes on.
            || (self.url.is_some() && self.checksum.is_some())
    }
}

/// Send to device's commands (#2141), each answered with [`api::DevicesAnswer`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum SendTo {
    /// The paired MDMs, those found on the network, and the last pairing's outcome.
    Devices,
    /// Pair with the MDM at `address` (`192.168.1.20`, `https://…:8463/`) with the code it
    /// shows; done in the background: `Devices` says how it went.
    Pair { address: String, code: String },
    /// Send the downloads `ids`, or the address `url`, to the paired MDM `device` (its id or
    /// name): in the background, as the list's Send to does.
    Send {
        device: String,
        #[serde(default)]
        ids: Vec<u64>,
        #[serde(default)]
        url: Option<String>,
    },
    /// Unpair from `device`, on both sides.
    Forget { device: String },
}

/// A file a paired MDM hands over (#2141, crates/remote's files.rs), as the app is asked about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Received {
    /// Which folder a file of this name goes in (its category's): answered `{"dir": …}`.
    Where { name: String },
    /// The file was checked and placed at `path`: a finished download of the list, from
    /// `from` (the device's name). Answered as an add ([`api::AddAnswer`]).
    Placed {
        path: PathBuf,
        size: u64,
        from: String,
    },
}

/// A command as the app receives it: requests that want an answer carry where to send it.
pub struct Incoming {
    pub cmd: Command,
    pub reply: Option<std::sync::mpsc::SyncSender<String>>,
}

/// The app's command channel from inside its own process (the remote control, #141): where
/// commands go, and what wakes the app to read them.
#[derive(Clone)]
pub struct Sink {
    tx: Sender<Incoming>,
    wake: std::sync::Arc<dyn Fn() + Send + Sync>,
}

impl Sink {
    pub fn new(tx: Sender<Incoming>, wake: std::sync::Arc<dyn Fn() + Send + Sync>) -> Sink {
        Sink { tx, wake }
    }

    /// Hand `cmd` to the app and wait up to `wait` for its one-line answer (blocking). None:
    /// the app is quitting or didn't answer in time.
    pub fn ask(&self, cmd: Command, wait: Duration) -> Option<String> {
        let (rtx, rrx) = std::sync::mpsc::sync_channel(1);
        self.tx
            .send(Incoming {
                cmd,
                reply: Some(rtx),
            })
            .ok()?;
        (self.wake)();
        rrx.recv_timeout(wait).ok()
    }

    /// Wake the app (to show something that changed: a device paired).
    pub fn wake(&self) {
        (self.wake)();
    }
}

#[derive(Serialize, Deserialize)]
struct Endpoint {
    port: u16,
    token: String,
    /// The app's process id (0: written by an older app), so a client that may bring windows to
    /// the front can let the app do it (the native host on Windows: `AllowSetForegroundWindow`).
    #[serde(default)]
    pid: u32,
}

/// The running app's process id, as its ipc.json says (None: not running, or an older app).
pub fn app_pid() -> Option<u32> {
    let ep: Endpoint = serde_json::from_slice(&std::fs::read(endpoint_path()?).ok()?).ok()?;
    (ep.pid != 0).then_some(ep.pid)
}

/// One request line: the token from ipc.json and the command's fields.
#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[schemars(rename = "Request")]
struct Envelope {
    /// The `token` from ipc.json (it changes at every start of the app).
    token: String,
    /// The hand-over's own id (#1651), random, made by the one sending it: a command sent again
    /// with the same id, because its answer never came (lost on the way, or later than the
    /// sender waited), is answered `ok` and not given to the app twice. Letters, digits and `-`,
    /// at most 64; none (an older sender's): taken as it comes. Questions (those answered with
    /// more than `ok`) aren't sent again, and carry none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(flatten)]
    cmd: Command,
}

/// A command for the running app, sent until it is known to have it (a second launch's, #1651):
/// every attempt carries the same id ([`Envelope::id`]), so the app takes it once however many
/// attempts reach it, and an attempt whose answer was lost can be made again safely.
pub struct Handover {
    cmd: Command,
    id: String,
}

impl Handover {
    pub fn new(cmd: Command) -> Handover {
        Handover {
            cmd,
            id: random_token(),
        }
    }

    /// One attempt (see [`send`]).
    pub fn send(&self) -> Result<(), SendError> {
        ack(exchange(&self.cmd, Some(&self.id), ANSWER_WAIT))
    }

    /// Attempts until the app has it or `wait` passes: an app that is starting opens its
    /// channel within it, and one whose answer didn't come is asked again (it takes the
    /// command once: the same id).
    pub fn send_waiting(&self, wait: Duration) -> Result<(), String> {
        self.send_while(wait, || true)
    }

    /// [`Handover::send_waiting`], given up as soon as `running` says no app is there any more
    /// (asked after each failed attempt): `/exit`'s, whose app may quit before its answer comes.
    pub fn send_while(&self, wait: Duration, running: impl Fn() -> bool) -> Result<(), String> {
        let start = std::time::Instant::now();
        loop {
            match self.send() {
                Ok(()) => return Ok(()),
                Err(e) if start.elapsed() >= wait || !running() => return Err(e.to_string()),
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    }
}

/// The data folder a headless run was given (`--data`, #157), before anything reads it.
static DATA_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Use `dir` as the data folder from now on (over `MDM_DATA_DIR`): `--headless --data <dir>`.
pub fn set_data_dir(dir: PathBuf) {
    let _ = DATA_DIR.set(full(dir));
}

/// `dir` as a full path (#834): the helpers run in a folder of their own, and are given paths in
/// the data folder (their programs, ffmpeg's place, the files MDM writes for them).
fn full(dir: PathBuf) -> PathBuf {
    std::path::absolute(&dir).unwrap_or(dir)
}

/// The app's data folder, `%APPDATA%\misterdownloadmanager` (list, settings, channel, crash
/// log). The folder of the app's former codename, `idmnext`, is moved here once.
///
/// `MDM_DATA_DIR` overrides it (a separate instance with its own list and channel: tests,
/// screenshots). Portable mode: a writable `data` folder next to the program holds it all.
///
/// Worked out once per run and kept (#565): the window asks for it on every tick (torrents'
/// state, the list), and the portable check below reads and writes the disk, so a slow disk
/// held the window up. A folder given on the command line is still taken first.
pub fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = DATA_DIR.get() {
        return Some(dir.clone());
    }
    static RESOLVED: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    once(&RESOLVED, || {
        if let Some(dir) = std::env::var_os("MDM_DATA_DIR") {
            return Some(full(PathBuf::from(dir)));
        }
        if let Some(dir) = portable_dir() {
            return Some(dir);
        }
        let base = dirs::data_dir()?;
        let dir = base.join("misterdownloadmanager");
        let legacy = base.join("idmnext");
        if !dir.exists() && legacy.is_dir() {
            let _ = std::fs::rename(&legacy, &dir);
        }
        Some(dir)
    })
}

/// `cell`'s value, worked out by `make` the first time only.
fn once<T: Clone>(cell: &std::sync::OnceLock<T>, make: impl FnOnce() -> T) -> T {
    cell.get_or_init(make).clone()
}

/// Create the data folder `dir`, readable by its owner only on Linux and macOS (it holds the
/// command channel's token and the saved logins; a home folder is often open to other users).
pub fn private_dir(dir: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Write `bytes` to `path` atomically, readable by its owner only (Linux and macOS: mode 0600;
/// Windows: the profile's own access rules).
pub fn private_write(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    craft_atomic::WriteOptions::default()
        .with_new_file_permissions(craft_atomic::NewFilePermissions::Private)
        .atomic_write(path, bytes)
}

/// Portable mode: the `data` folder next to the program, when it exists and can be written
/// (else the profile folder is used). Nothing is written to the registry in this mode.
/// Asked once per run and kept, like [`data_dir`] (#565).
pub fn portable_dir() -> Option<PathBuf> {
    static PORTABLE: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    once(&PORTABLE, portable_dir_now)
}

fn portable_dir_now() -> Option<PathBuf> {
    let dir = portable_folder()?;
    match writable::probe(&dir) {
        Ok(()) => Some(dir),
        Err(why) => {
            tracing::warn!("portable copy: {why}: its data goes to the profile's folder");
            None
        }
    }
}

/// The `data` folder next to the program, when it is there (written or not).
fn portable_folder() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.join("data");
    dir.is_dir().then_some(dir)
}

/// A portable copy whose `data` folder can't be written (a write-protected USB stick, a folder
/// such as Program Files): that folder, while the profile's is used instead ([`data_dir`]), so the
/// app can say so. `None` for an installed copy, a working portable one, or `MDM_DATA_DIR`.
pub fn portable_read_only() -> Option<PathBuf> {
    if std::env::var_os("MDM_DATA_DIR").is_some() || portable_dir().is_some() {
        return None;
    }
    portable_folder()
}

/// Become the one running instance: an OS lock on `instance.lock` in the data folder, held for
/// as long as the returned file lives. `None` when another instance holds it (or is starting).
pub fn instance_lock() -> Option<std::fs::File> {
    let dir = data_dir()?;
    private_dir(&dir).ok()?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("instance.lock"))
        .ok()?;
    file.try_lock().ok()?;
    Some(file)
}

pub fn endpoint_path() -> Option<PathBuf> {
    data_dir().map(|d| d.join("ipc.json"))
}

/// Ask the running app something (automation API) and return its one-line answer. A busy app
/// is heard saying `timeout` rather than taken for a closed line: the read outlasts the
/// channel's own wait.
pub fn request(cmd: &Command) -> Result<String, String> {
    exchange(cmd, None, REPLY_WAIT + Duration::from_secs(1)).map_err(|e| e.to_string())
}

/// Ask the running app something and return its one-line answer, whatever it is (an older app
/// answers `ok` to a question it doesn't know); or why it didn't reach an app: none listens
/// (`NotRunning`), or it took the line but gave no answer (`Refused`). Never starts one.
///
/// It waits a second longer than the app's channel gives the app (2 s), so an app
/// too busy to answer in time is heard saying `timeout` rather than taken for a closed line.
pub fn request_checked(cmd: &Command) -> Result<String, SendError> {
    exchange(cmd, None, REPLY_WAIT + Duration::from_secs(1))
}

/// How long a client reads for its answer (`send`, `request`).
const ANSWER_WAIT: Duration = Duration::from_secs(2);
/// How long the channel waits for the app's answer to a question before saying `timeout`.
const REPLY_WAIT: Duration = Duration::from_secs(2);

/// Why a command didn't reach the app.
#[derive(Debug)]
pub enum SendError {
    /// No app listens (no channel file, or nothing at its port): starting one may help.
    NotRunning(String),
    /// An app answered but didn't take it (`too-large`, `gone` while it quits, …), or stopped
    /// answering: starting another can't help.
    Refused(String),
}

impl std::fmt::Display for SendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SendError::NotRunning(e) => write!(f, "not running: {e}"),
            SendError::Refused(e) => write!(f, "refused: {e}"),
        }
    }
}

/// Send `cmd` to a running Mister Download Manager, once (its own id: a [`Handover`] sent once).
pub fn send(cmd: &Command) -> Result<(), SendError> {
    Handover::new(cmd.clone()).send()
}

/// A command's answer: `ok`, or why it wasn't taken.
fn ack(answer: Result<String, SendError>) -> Result<(), SendError> {
    let ack = answer?;
    if ack.trim() == "ok" {
        Ok(())
    } else {
        Err(SendError::Refused(if ack.is_empty() {
            "no answer".into()
        } else {
            ack
        }))
    }
}

/// One request line out, one answer line back (read for up to `wait`), to the app ipc.json names.
fn exchange(cmd: &Command, id: Option<&str>, wait: Duration) -> Result<String, SendError> {
    let not_running = |e: String| SendError::NotRunning(e);
    let path = endpoint_path().ok_or_else(|| not_running("no data dir".into()))?;
    let ep: Endpoint =
        serde_json::from_slice(&std::fs::read(&path).map_err(|e| not_running(e.to_string()))?)
            .map_err(|e| not_running(e.to_string()))?;
    exchange_at(ep.port, ep.token, cmd, id, wait)
}

/// [`exchange`] with the app listening on `port`.
fn exchange_at(
    port: u16,
    token: String,
    cmd: &Command,
    id: Option<&str>,
    wait: Duration,
) -> Result<String, SendError> {
    let not_running = |e: String| SendError::NotRunning(e);
    let refused = |e: std::io::Error| SendError::Refused(e.to_string());
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(500))
        .map_err(|e| not_running(e.to_string()))?;
    s.set_read_timeout(Some(wait)).ok();
    let line = serde_json::to_string(&Envelope {
        token,
        // A question is answered by the app itself, and never sent again blindly.
        id: id.filter(|_| !cmd.wants_reply()).map(str::to_owned),
        cmd: cmd.clone(),
    })
    .map_err(|e| SendError::Refused(e.to_string()))?;
    s.write_all(format!("{line}\n").as_bytes())
        .map_err(refused)?;
    let mut ack = String::new();
    BufReader::new(s).read_line(&mut ack).map_err(refused)?;
    Ok(ack.trim_end().to_owned())
}

/// Start listening; commands arrive on `tx` and `wake` is called for each (repaint the UI).
pub fn serve(tx: Sender<Incoming>, wake: impl Fn() + Send + Sync + 'static) -> std::io::Result<()> {
    serve_answering(tx, wake, |_| None)
}

/// The questions an app answers where they arrive, on the channel's own thread for each
/// connection ([`serve_answering`]): the answer line, or None for the app's frame to answer.
pub type AnswerHere = dyn Fn(&Command) -> Option<String> + Send + Sync;

/// [`serve`], with the questions `here` answers answered on the connection's own thread, at
/// once, never waiting for the app to take them from `tx`: the app takes its commands on its
/// window's frames, and before its first frame (seconds, as a slow computer starts it) a
/// question waited past the channel's own wait and was answered `timeout`. The browser's quality
/// menu's look-ups need no window (the app's videolookup.rs). Every other question, and every
/// command, goes to `tx` as with [`serve`].
pub fn serve_answering(
    tx: Sender<Incoming>,
    wake: impl Fn() + Send + Sync + 'static,
    here: impl Fn(&Command) -> Option<String> + Send + Sync + 'static,
) -> std::io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = listener.local_addr()?.port();
    let token = random_token();
    if let Some(path) = endpoint_path() {
        if let Some(dir) = path.parent() {
            private_dir(dir)?;
        }
        let json = serde_json::to_vec(&Endpoint {
            port,
            token: token.clone(),
            pid: std::process::id(),
        })
        .map_err(std::io::Error::other)?;
        private_write(&path, &json)?;
    }
    std::thread::Builder::new()
        .name("mdm-ipc".into())
        .spawn(move || accept_loop(listener, token, tx, wake, std::sync::Arc::new(here)))?;
    Ok(())
}

/// Connections handled at once; more are answered `busy` (nothing taken: sent again, it goes
/// through once one is done).
const MAX_IN_FLIGHT: usize = 8;

/// The ids of the hand-overs the app was given lately ([`Envelope::id`]), the oldest forgotten
/// first: one sent again (its `ok` lost, or later than its sender waited) isn't given twice.
#[derive(Default)]
struct Delivered {
    order: std::collections::VecDeque<String>,
    ids: std::collections::HashSet<String>,
}

/// Hand-over ids remembered: far more than are sent again within a sender's wait (10 s).
const REMEMBERED: usize = 4096;

impl Delivered {
    fn has(&self, id: &str) -> bool {
        self.ids.contains(id)
    }

    fn add(&mut self, id: String) {
        if self.ids.insert(id.clone()) {
            self.order.push_back(id);
        }
        while self.order.len() > REMEMBERED {
            if let Some(old) = self.order.pop_front() {
                self.ids.remove(&old);
            }
        }
    }
}

/// An id [`Envelope::id`] may be.
fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Each loopback connection on its own thread (a slow or hostile client can't hold up a real
/// command), at most `MAX_IN_FLIGHT` at a time.
fn accept_loop(
    listener: TcpListener,
    token: String,
    tx: Sender<Incoming>,
    wake: impl Fn() + Send + Sync + 'static,
    here: std::sync::Arc<AnswerHere>,
) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    let (token, wake) = (Arc::new(token), Arc::new(wake));
    let delivered = Arc::new(Mutex::new(Delivered::default()));
    let in_flight = Arc::new(AtomicUsize::new(0));
    for conn in listener.incoming().flatten() {
        if !conn.peer_addr().is_ok_and(|a| a.ip().is_loopback()) {
            continue;
        }
        if in_flight.fetch_add(1, Ordering::SeqCst) >= MAX_IN_FLIGHT {
            in_flight.fetch_sub(1, Ordering::SeqCst);
            // Said, not just closed (#1651): a closed line looked like an app that took the
            // command and gave no answer, and a second launch's `/exit` was dropped then.
            let _ = (&conn).write_all(b"busy\n");
            let _ = conn.shutdown(std::net::Shutdown::Write);
            continue;
        }
        let (token, wake, tx, slot) = (token.clone(), wake.clone(), tx.clone(), in_flight.clone());
        let (delivered, here) = (delivered.clone(), here.clone());
        let spawned = std::thread::Builder::new()
            .name("mdm-ipc-conn".into())
            .spawn(move || {
                handle(&conn, &token, &tx, &delivered, &*wake, &*here);
                slot.fetch_sub(1, Ordering::SeqCst);
            });
        if spawned.is_err() {
            in_flight.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

fn handle(
    conn: &TcpStream,
    token: &str,
    tx: &Sender<Incoming>,
    delivered: &std::sync::Mutex<Delivered>,
    wake: &dyn Fn(),
    here: &AnswerHere,
) {
    let line = match read_request(conn) {
        Ok(line) => line,
        // Said so, so the browser's host doesn't take silence for an app that isn't there.
        Err(Some(TooLarge)) => {
            let _ = (&*conn).write_all(b"too-large\n");
            linger_close(conn);
            return;
        }
        Err(None) => return,
    };
    // A web page reaching the port (fetch / form post): no answer at all.
    if looks_like_http(&line) {
        return;
    }
    let reply = match serde_json::from_str::<Envelope>(&line) {
        Ok(env) if same_secret(&env.token, token) => {
            if env.cmd.wants_reply() {
                // One the app answers where it arrives (`serve_answering`): at once, whatever
                // its window does (it may not have drawn its first frame yet).
                if let Some(answer) = here(&env.cmd) {
                    let _ = (&*conn).write_all(format!("{answer}\n").as_bytes());
                    return;
                }
                // The app answers on its next frame (woken now); a stuck app means no answer.
                // `timeout` therefore always means the app has the command and will act on it
                // (the browser's host counts on that: a quality menu's choice is then `sent`);
                // an app that is quitting never gets it, and says `gone`, as for a command.
                let (rtx, rrx) = std::sync::mpsc::sync_channel(1);
                if tx
                    .send(Incoming {
                        cmd: env.cmd,
                        reply: Some(rtx),
                    })
                    .is_err()
                {
                    let _ = (&*conn).write_all(b"gone\n");
                    return;
                }
                wake();
                let answer = rrx
                    .recv_timeout(REPLY_WAIT)
                    .unwrap_or_else(|_| "timeout".into());
                let _ = (&*conn).write_all(format!("{answer}\n").as_bytes());
                return;
            }
            let id = env.id.filter(|id| valid_id(id));
            // Taken or not, under the lock: two attempts of one hand-over arriving together
            // (the first slow to answer) give it to the app once.
            let given = {
                let mut delivered = delivered
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if id.as_deref().is_some_and(|id| delivered.has(id)) {
                    Given::Before
                } else if tx
                    .send(Incoming {
                        cmd: env.cmd,
                        reply: None,
                    })
                    .is_err()
                {
                    // The app is quitting (its receiver gone): the command would be lost.
                    Given::Gone
                } else {
                    if let Some(id) = id {
                        delivered.add(id);
                    }
                    Given::Now
                }
            };
            // Answered first, then the app woken: the answer doesn't wait on the window.
            let answer: &[u8] = if given == Given::Gone {
                b"gone\n"
            } else {
                b"ok\n"
            };
            let _ = (&*conn).write_all(answer);
            if given == Given::Now {
                wake();
            }
            return;
        }
        _ => "denied\n",
    };
    let _ = (&*conn).write_all(reply.as_bytes());
}

/// What became of a command.
#[derive(PartialEq)]
enum Given {
    /// Given to the app now.
    Now,
    /// An attempt of the same hand-over had given it already.
    Before,
    /// The app is quitting.
    Gone,
}

/// Close after an answer given before the request was read to its end: no more writing, then
/// what the client still sends is read and dropped (up to a limit, for a second at most).
/// Closing with it unread makes the system reset the connection (macOS at once), and a reset can
/// lose the answer before the client reads it.
fn linger_close(conn: &TcpStream) {
    use std::io::Read;
    let _ = conn.shutdown(std::net::Shutdown::Write);
    let _ = conn.set_read_timeout(Some(Duration::from_millis(250)));
    let start = std::time::Instant::now();
    let mut drained = 0;
    let mut chunk = vec![0u8; 64 << 10];
    while drained < 4 * MAX_REQUEST && start.elapsed() < Duration::from_secs(1) {
        match (&*conn).read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => drained += n,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => break,
        }
    }
}

/// An HTTP request line (`POST / HTTP/1.1`) instead of our JSON.
fn looks_like_http(line: &str) -> bool {
    let line = line.trim_end_matches('\r');
    line.rsplit(' ')
        .next()
        .is_some_and(|v| v.starts_with("HTTP/"))
}

/// Token comparison in time independent of where the first difference is.
fn same_secret(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// The largest message the browser's native host takes from the extension (a download with
/// its cookies and a form's body; a page's links longer than this come in parts under it,
/// [`LinksPart`], as `MESSAGE_MAX` in extension/background.js); a request line carrying one,
/// escaped, fits `MAX_REQUEST`.
pub const MAX_MESSAGE: usize = 1 << 20;
/// Largest request line accepted, and the time a client gets to send it.
const MAX_REQUEST: usize = 2 * MAX_MESSAGE + 4096;
const REQUEST_DEADLINE: Duration = Duration::from_secs(3);

/// A request line over `MAX_REQUEST`.
struct TooLarge;

/// One request line, read with a size cap checked as bytes arrive and an overall deadline, so a
/// client trickling bytes (or a web page probing the port) can't hold the listener. `Err(None)`:
/// nothing usable (closed, too slow, not UTF-8).
fn read_request(conn: &std::net::TcpStream) -> Result<String, Option<TooLarge>> {
    use std::io::Read;
    let start = std::time::Instant::now();
    conn.set_read_timeout(Some(Duration::from_millis(250)))
        .map_err(|_| None)?;
    let mut buf = Vec::new();
    // Large reads: a request up to the limit (2 MB) comes in well within the deadline even on a
    // busy machine (4 KB reads ran past it on a CI Mac).
    let mut chunk = vec![0u8; 64 << 10];
    loop {
        if buf.len() > MAX_REQUEST {
            return Err(Some(TooLarge));
        }
        if start.elapsed() > REQUEST_DEADLINE {
            return Err(None);
        }
        match (&*conn).read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if let Some(i) = buf.iter().position(|&b| b == b'\n') {
                    buf.truncate(i);
                    break;
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => return Err(None),
        }
    }
    if buf.len() > MAX_REQUEST {
        return Err(Some(TooLarge));
    }
    String::from_utf8(buf).map_err(|_| None)
}

/// 128 random bits from the OS, as hex (no extra crate: the std hasher's per-process keys).
/// The channel's token, and each look-up's of the browser's quality menu
/// (crates/app/src/videolookup.rs).
pub fn random_token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    (0..4)
        .map(|i| {
            let mut h = RandomState::new().build_hasher();
            h.write_u64(i ^ std::process::id() as u64);
            format!("{:016x}", h.finish())
        })
        .collect()
}

/// The argument every startup entry passes (the Run key, the XDG autostart entry, the
/// LaunchAgent, the installer's): MDM starts in the notification area ([`Command::startup`]).
pub const STARTUP: &str = "/startup";

/// The argument passed when the browser native messaging host starts MDM (#1333): MDM starts
/// in the notification area with its main window hidden, without marking an OS session login.
pub const FROM_HOST: &str = "/fromhost";

/// `/show`'s window name, lowercased (names are case-insensitive), except a file's path after
/// `import:` or `export:` (Export / Import settings, #1891), kept as typed: a Linux or macOS
/// file system tells `Settings.json` from `settings.json`; nor a page's address after
/// `video-page:` or `video-link:`.
fn show_name(w: &str) -> String {
    let lower = w.to_ascii_lowercase();
    // A page's address (`video-page:<address>`, `video-link:<address>`): a YouTube video's or
    // list's id is case-sensitive (#2731, #2737).
    for page in ["video-page:", "video-link:"] {
        if lower.starts_with(page) {
            return format!("{page}{}", &w[page.len()..]);
        }
    }
    // A path, or a new name (`torrent-files:rename:<name>`), keeps its case.
    for mark in [":import:", ":export:", ":rename:"] {
        if let Some(at) = lower.find(mark).map(|i| i + mark.len()) {
            // ASCII lowercasing keeps every byte where it was: `at` is in both.
            return format!("{}{}", &lower[..at], &w[at..]);
        }
    }
    lower
}

/// Parse IDM's command line: `/d URL [/p dir] [/f name] [/a] [/n] [/q] [/s]` (case-insensitive;
/// `-d` also accepted). Returns None when there is nothing to do.
pub fn parse_args(args: &[String]) -> Option<Command> {
    let mut cmd = Command::default();
    let mut it = args.iter();
    let mut any = false;
    while let Some(a) = it.next() {
        let flag = a.trim_start_matches(['/', '-']).to_ascii_lowercase();
        match flag.as_str() {
            "d" => cmd.url = it.next().cloned(),
            "p" => cmd.dir = it.next().cloned(),
            "f" => cmd.name = it.next().cloned(),
            "a" => cmd.later = true,
            "n" => cmd.silent = true,
            "s" => cmd.start_queue = true,
            "q" | "h" => {}
            "exit" => cmd.exit = true,
            "startup" => cmd.startup = true,
            "fromhost" => cmd.hidden = true,
            "show" => cmd.show = it.next().map(|w| show_name(w)),
            // A bare magnet link or .torrent file (what Windows passes for an association).
            _ if a
                .get(..7)
                .is_some_and(|s| s.eq_ignore_ascii_case("magnet:"))
                || a.to_ascii_lowercase().ends_with(".torrent") =>
            {
                cmd.url = Some(a.clone());
            }
            _ => continue,
        }
        any = true;
    }
    any.then_some(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #565: the data folder is worked out once; later calls (every tick of the window) don't
    /// look at the disk again.
    #[test]
    fn a_kept_value_is_worked_out_once() {
        let cell = std::sync::OnceLock::new();
        let calls = std::cell::Cell::new(0);
        let make = || {
            calls.set(calls.get() + 1);
            Some(PathBuf::from("data"))
        };
        assert_eq!(once(&cell, make), Some(PathBuf::from("data")));
        assert_eq!(once(&cell, make), Some(PathBuf::from("data")));
        assert_eq!(once(&cell, make), Some(PathBuf::from("data")));
        assert_eq!(calls.get(), 1);
        assert_eq!(data_dir(), data_dir());
    }

    #[test]
    fn bare_magnets_and_torrent_files() {
        let c = parse_args(&["magnet:?xt=urn:btih:abc".into()]).unwrap();
        assert_eq!(c.url.as_deref(), Some("magnet:?xt=urn:btih:abc"));
        let c = parse_args(&[r"C:\dl\x.TORRENT".into()]).unwrap();
        assert_eq!(c.url.as_deref(), Some(r"C:\dl\x.TORRENT"));
        assert!(parse_args(&["stray".into()]).is_none());
        let c = parse_args(&["/show".into(), "Options:Connection".into()]).unwrap();
        assert_eq!(c.show.as_deref(), Some("options:connection"));
        // #1891: a settings file's path keeps its case; the window's name doesn't.
        let c = parse_args(&[
            "/show".into(),
            "Options:Import:/home/Ann/MDM Settings.json".into(),
        ])
        .unwrap();
        assert_eq!(
            c.show.as_deref(),
            Some("options:import:/home/Ann/MDM Settings.json")
        );
        let c = parse_args(&[
            "/show".into(),
            r"phone-settings:Transfer:IMPORT:C:\A\B.json".into(),
        ])
        .unwrap();
        assert_eq!(
            c.show.as_deref(),
            Some(r"phone-settings:transfer:import:C:\A\B.json")
        );
        // #2738: a new name given to Rename keeps its case.
        let c =
            parse_args(&["/show".into(), "Torrent-Files:Rename:Bonus Material".into()]).unwrap();
        assert_eq!(
            c.show.as_deref(),
            Some("torrent-files:rename:Bonus Material")
        );
        // #2731: a page's address keeps its case (a YouTube list's id is case-sensitive).
        let c = parse_args(&[
            "/show".into(),
            "Video-Page:https://www.youtube.com/playlist?list=PLaBc-9".into(),
        ])
        .unwrap();
        assert_eq!(
            c.show.as_deref(),
            Some("video-page:https://www.youtube.com/playlist?list=PLaBc-9")
        );
        // #2737: so does an address Add URL's way takes.
        let c = parse_args(&[
            "/show".into(),
            "Video-Link:https://youtu.be/Tg6byXUo8RU?list=PLaBc-9".into(),
        ])
        .unwrap();
        assert_eq!(
            c.show.as_deref(),
            Some("video-link:https://youtu.be/Tg6byXUo8RU?list=PLaBc-9")
        );
    }

    #[test]
    fn idm_command_line() {
        let a = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        let c = parse_args(&a("/d http://x/a.zip /p C:\\dl /f b.zip /a /n")).unwrap();
        assert_eq!(c.url.as_deref(), Some("http://x/a.zip"));
        assert_eq!(c.dir.as_deref(), Some("C:\\dl"));
        assert_eq!(c.name.as_deref(), Some("b.zip"));
        assert!(c.later && c.silent && !c.start_queue);
        assert!(parse_args(&a("/s")).unwrap().start_queue);
        assert!(parse_args(&a("/exit")).unwrap().exit);
        // The startup entries' argument (#226), as written and as a Linux user might.
        assert!(parse_args(&[STARTUP.into()]).unwrap().startup);
        assert!(parse_args(&a("--startup")).unwrap().startup);
        assert!(!parse_args(&[STARTUP.into()]).unwrap().hidden);
        assert!(!parse_args(&a("/s")).unwrap().startup);
        // The browser host's argument (#1333): hidden start without startup session markers.
        assert!(parse_args(&[FROM_HOST.into()]).unwrap().hidden);
        assert!(parse_args(&a("--fromhost")).unwrap().hidden);
        assert!(!parse_args(&[FROM_HOST.into()]).unwrap().startup);
        assert!(parse_args(&[]).is_none());
    }

    /// Send `data` to a fresh local socket and return what `read_request` makes of it.
    fn request_from(data: Vec<u8>) -> Result<String, Option<TooLarge>> {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let addr = l.local_addr().unwrap();
        let client = std::thread::spawn(move || {
            let mut s = std::net::TcpStream::connect(addr).unwrap();
            let _ = s.write_all(&data);
            std::thread::sleep(Duration::from_millis(300));
        });
        let (conn, _) = l.accept().unwrap();
        let got = read_request(&conn);
        client.join().unwrap();
        got
    }

    #[test]
    fn request_lines_are_bounded() {
        assert_eq!(
            request_from(b"{\"a\":1}\nrest".to_vec()).ok().as_deref(),
            Some("{\"a\":1}")
        );
        assert!(
            matches!(
                request_from(vec![b'x'; MAX_REQUEST + 10]),
                Err(Some(TooLarge))
            ),
            "oversized"
        );
    }

    /// A running accept loop on a fresh port: (port, received commands).
    fn test_server(token: &str) -> (u16, std::sync::mpsc::Receiver<Incoming>) {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        let token = token.to_owned();
        let none = std::sync::Arc::new(|_: &Command| -> Option<String> { None });
        std::thread::spawn(move || accept_loop(l, token, tx, || {}, none));
        (port, rx)
    }

    fn exchange(port: u16, data: &[u8]) -> String {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s.write_all(data).unwrap();
        let mut reply = String::new();
        let _ = BufReader::new(s).read_line(&mut reply);
        reply
    }

    #[test]
    fn a_slow_client_does_not_hold_up_a_real_command() {
        let (port, rx) = test_server("secret");
        // Connects and says nothing (it would hold a one-at-a-time server for 3 s).
        let _slow = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        let started = std::time::Instant::now();
        let line = r#"{"token":"secret","url":"http://x/a.zip"}"#.to_owned() + "\n";
        assert_eq!(exchange(port, line.as_bytes()), "ok\n");
        assert!(started.elapsed() < Duration::from_secs(1));
        assert_eq!(
            rx.recv().unwrap().cmd.url.as_deref(),
            Some("http://x/a.zip")
        );
    }

    #[test]
    fn too_large_and_quitting_are_said() {
        let (port, rx) = test_server("secret");
        let big = format!(
            "{{\"token\":\"secret\",\"cookies\":\"{}\"}}\n",
            "x".repeat(MAX_REQUEST + 10)
        );
        assert_eq!(exchange(port, big.as_bytes()), "too-large\n");
        // A command as large as the browser's host takes still goes through.
        let fits = format!(
            "{{\"token\":\"secret\",\"url\":\"http://x/a.zip\",\"cookies\":\"{}\"}}\n",
            "x".repeat(MAX_MESSAGE)
        );
        assert_eq!(exchange(port, fits.as_bytes()), "ok\n");
        drop(rx);
        let line = b"{\"token\":\"secret\",\"url\":\"http://x/a.zip\"}\n";
        assert_eq!(exchange(port, line), "gone\n", "the app is quitting");
    }

    #[test]
    fn web_pages_and_wrong_tokens_get_nothing() {
        let (port, rx) = test_server("secret");
        let post = b"POST / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n{\"token\":\"secret\"}";
        assert_eq!(exchange(port, post), "", "no answer to a web page");
        let wrong = b"{\"token\":\"guess\",\"url\":\"http://x/\"}\n";
        assert_eq!(exchange(port, wrong), "denied\n");
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn queries_get_the_apps_answer() {
        let (port, rx) = test_server("secret");
        // The app's side: answer the query from its frame.
        std::thread::spawn(move || {
            let inc = rx.recv().unwrap();
            assert_eq!(inc.cmd.query.as_deref(), Some("list"));
            inc.reply
                .unwrap()
                .send("{\"downloads\":[]}".into())
                .unwrap();
        });
        let line = b"{\"token\":\"secret\",\"query\":\"list\"}\n";
        assert_eq!(exchange(port, line), "{\"downloads\":[]}\n");
    }

    /// The browser's quality menu asks questions: each of its three wants the app's answer, and
    /// each comes through a request line whole.
    #[test]
    fn the_quality_menus_requests_want_answers() {
        let lookup = Command {
            video_lookup: Some(VideoLookup {
                address: "https://cdn.test/v/master.m3u8".into(),
                title: Some("A talk".into()),
                store_id: Some("firefox-container-1".into()),
                silent: true,
            }),
            referer: Some("https://videos.test/watch".into()),
            private: true,
            startup: true,
            ..Default::default()
        };
        let poll = Command {
            video_poll: Some("abc".into()),
            startup: true,
            ..Default::default()
        };
        let pick = Command {
            video_pick: Some(VideoPick {
                token: "abc".into(),
                choice: 2,
                store_id: None,
                ..Default::default()
            }),
            startup: true,
            ..Default::default()
        };
        for cmd in [&lookup, &poll, &pick] {
            assert!(cmd.wants_reply(), "{cmd:?}");
        }
        assert!(!Command::default().wants_reply());
        assert!(
            !Command {
                video_page: Some("https://videos.test/watch".into()),
                ..Default::default()
            }
            .wants_reply(),
            "the window's click is a command, not a question"
        );
        // To the app and back, as the channel carries them.
        let back = |cmd: &Command| {
            let line = serde_json::to_string(&Envelope {
                token: "t".into(),
                id: None,
                cmd: cmd.clone(),
            })
            .unwrap();
            serde_json::from_str::<Envelope>(&line).unwrap().cmd
        };
        let got = back(&lookup);
        assert_eq!(got.video_lookup, lookup.video_lookup);
        assert_eq!(got.referer, lookup.referer);
        assert!(got.private && got.startup);
        assert_eq!(back(&poll).video_poll.as_deref(), Some("abc"));
        assert_eq!(back(&pick).video_pick, pick.video_pick);
        // As the browser's host writes them (snake_case), missing parts defaulted.
        let raw: Command = serde_json::from_str(
            r#"{"video_pick":{"token":"abc","choice":3,"store_id":"firefox-private"},"private":true}"#,
        )
        .unwrap();
        assert_eq!(
            raw.video_pick,
            Some(VideoPick {
                token: "abc".into(),
                choice: 3,
                store_id: Some("firefox-private".into()),
                ..Default::default()
            })
        );
        let raw: Command =
            serde_json::from_str(r#"{"video_lookup":{"address":"https://x.test/w"}}"#).unwrap();
        let ask = raw.video_lookup.unwrap();
        assert_eq!((ask.title, ask.store_id), (None, None));
    }

    /// An app that doesn't answer a question in time says so (`timeout`), and the one asking
    /// hears it (it waits longer than the app is given).
    #[test]
    fn a_question_the_app_does_not_answer_is_timeout() {
        let (port, rx) = test_server("secret");
        let line = b"{\"token\":\"secret\",\"video_poll\":\"abc\"}\n";
        let started = std::time::Instant::now();
        assert_eq!(exchange(port, line), "timeout\n");
        assert!(started.elapsed() >= REPLY_WAIT);
        // It reached the app, which was too slow.
        assert_eq!(rx.recv().unwrap().cmd.video_poll.as_deref(), Some("abc"));
        // An app that is quitting never gets it: not `timeout` (which says it has it), `gone`.
        drop(rx);
        let pick = b"{\"token\":\"secret\",\"video_pick\":{\"token\":\"abc\",\"choice\":0}}\n";
        assert_eq!(exchange(port, pick), "gone\n");
    }

    /// A page's links in parts: what a part may say, and that it travels the channel whole.
    #[test]
    fn link_parts_are_checked() {
        let part = |batch: &str, index, count| LinksPart {
            batch: batch.into(),
            index,
            count,
        };
        assert!(part("6f1c2a9e-5b7d-4c3e-8a1f-0d2b4e6c8a9b", 0, 1).valid());
        assert!(part("b", MAX_LINK_PARTS - 1, MAX_LINK_PARTS).valid());
        for bad in [
            part("", 0, 1),
            part(&"x".repeat(65), 0, 1),
            part("a b", 0, 1),
            part("a/b", 0, 1),
            part("b", 0, 0),
            part("b", 2, 2),
            part("b", 0, MAX_LINK_PARTS + 1),
        ] {
            assert!(!bad.valid(), "{bad:?}");
        }
        let cmd = Command {
            links: vec!["https://x.test/a.zip".into()],
            links_part: Some(part("b", 1, 3)),
            ..Default::default()
        };
        let line = serde_json::to_string(&Envelope {
            token: "t".into(),
            id: None,
            cmd,
        })
        .unwrap();
        let back = serde_json::from_str::<Envelope>(&line).unwrap().cmd;
        assert_eq!(back.links_part, Some(part("b", 1, 3)));
        // A whole list (an older host's) says nothing of parts, nor of pictures on the page.
        let whole = serde_json::to_string(&Command {
            links: vec!["https://x.test/a.zip".into()],
            ..Default::default()
        })
        .unwrap();
        assert!(!whole.contains("links_part"), "{whole}");
        assert!(!whole.contains("page_images"), "{whole}");
    }

    /// #1781: the pictures located on a page travel with its links, and a line without them (an
    /// older host's) reads as none; one with them, read by an app that knows nothing of them,
    /// is still a list of links (an unknown field is passed over).
    #[test]
    fn a_pages_pictures_travel_with_its_links() {
        let cmd = Command {
            links: vec!["https://x.test/a.zip".into(), "https://x.test/p.jpg".into()],
            page_images: vec!["https://x.test/p.jpg".into()],
            ..Default::default()
        };
        let line = serde_json::to_string(&cmd).unwrap();
        let back: Command = serde_json::from_str(&line).unwrap();
        assert_eq!(back.page_images, ["https://x.test/p.jpg"]);
        assert_eq!(back.links.len(), 2);
        let old: Command = serde_json::from_str(r#"{"links":["https://x.test/a.zip"]}"#).unwrap();
        assert!(old.page_images.is_empty());
        #[derive(serde::Deserialize)]
        struct OlderApp {
            links: Vec<String>,
        }
        let older: OlderApp = serde_json::from_str(&line).unwrap();
        assert_eq!(older.links.len(), 2, "an older app lists them as links");
    }

    /// An add may carry the checksum its finished file must have (the command line's
    /// `--checksum`): read from a request line, left out of one that has none, and answered so
    /// a bad one can be refused rather than dropped.
    #[test]
    fn an_adds_checksum_travels_and_is_left_out_when_unset() {
        let sha256 = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
        let raw: Command = serde_json::from_str(&format!(
            r#"{{"url":"https://x.test/a.zip","checksum":"{sha256}"}}"#
        ))
        .unwrap();
        assert_eq!(raw.checksum.as_deref(), Some(sha256));
        assert!(raw.wants_reply(), "the add's answer can say no");
        // An older app's line has no checksum at all.
        let old: Command = serde_json::from_str(r#"{"url":"https://x.test/a.zip"}"#).unwrap();
        assert_eq!(old.checksum, None);
        // Without one, the key is not written (the line stays as it was).
        let whole = serde_json::to_string(&Command {
            url: Some("https://x.test/a.zip".into()),
            ..Default::default()
        })
        .unwrap();
        assert!(!whole.contains("checksum"), "{whole}");
    }

    /// A running accept loop whose app is woken through `wake`: (port, received commands).
    fn test_server_waking(
        token: &str,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> (u16, std::sync::mpsc::Receiver<Incoming>) {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        let token = token.to_owned();
        let none = std::sync::Arc::new(|_: &Command| -> Option<String> { None });
        std::thread::spawn(move || accept_loop(l, token, tx, wake, none));
        (port, rx)
    }

    /// A question the app answers where it arrives (the browser's quality menu's look-up,
    /// [`serve_answering`]) is answered at once while nothing takes commands from the app's queue
    /// (an app starting, before its window's first frame): it waited for that frame before, and
    /// was answered `timeout` (the browser's host then said `busy`). Any other question still
    /// goes to the app's queue.
    #[test]
    fn a_question_answered_here_needs_no_frame() {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        let here = std::sync::Arc::new(|cmd: &Command| {
            cmd.video_lookup
                .as_ref()
                .map(|l| format!(r#"{{"state":"pending","token":"for {}"}}"#, l.address))
        });
        std::thread::spawn(move || accept_loop(l, "t".into(), tx, || {}, here));
        let look = Command {
            video_lookup: Some(VideoLookup {
                address: "http://127.0.0.1:9/a.mp4".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        // Nothing reads `rx` meanwhile. (A deadline for a failure only.)
        let answer = exchange_at(port, "t".into(), &look, None, Duration::from_secs(60));
        assert_eq!(
            answer.ok().as_deref(),
            Some(r#"{"state":"pending","token":"for http://127.0.0.1:9/a.mp4"}"#)
        );
        assert!(rx.try_recv().is_err(), "not handed to the app");
        // A wrong token is refused before anything is answered.
        let denied = exchange_at(port, "x".into(), &look, None, Duration::from_secs(60));
        assert_eq!(denied.ok().as_deref(), Some("denied"));
        // Another question goes to the app's queue as before.
        let ask = Command {
            query: Some("list".into()),
            ..Default::default()
        };
        let asking = std::thread::spawn(move || {
            exchange_at(port, "t".into(), &ask, None, Duration::from_secs(60))
        });
        let inc = rx
            .recv_timeout(Duration::from_secs(60))
            .expect("handed over");
        assert_eq!(inc.cmd.query.as_deref(), Some("list"));
        let _ = inc.reply.expect("a question").send("answered".into());
        // Its answer, or `timeout` on a machine too busy to hand it back within the channel's
        // wait: either way the app had it.
        let _ = asking.join().unwrap();
    }

    /// Every command the app was given so far (waiting a moment for the last ones).
    fn given(rx: &std::sync::mpsc::Receiver<Incoming>) -> Vec<Command> {
        let mut all = Vec::new();
        while let Ok(inc) = rx.recv_timeout(Duration::from_millis(500)) {
            all.push(inc.cmd);
        }
        all
    }

    fn download(url: &str) -> Command {
        Command {
            url: Some(url.into()),
            ..Default::default()
        }
    }

    /// #1651: one hand-over sent again with its id (its `ok` lost) reaches the app once; another
    /// hand-over of the same command (a second `/d` of the same link) is a new one.
    #[test]
    fn a_hand_over_sent_again_is_given_once() {
        let (port, rx) = test_server("secret");
        let cmd = download("http://x/a.zip");
        let wait = Duration::from_secs(5);
        for _ in 0..3 {
            let answer = exchange_at(port, "secret".into(), &cmd, Some("hand-over-1"), wait);
            assert_eq!(answer.ok().as_deref(), Some("ok"));
        }
        let other = exchange_at(port, "secret".into(), &cmd, Some("hand-over-2"), wait);
        assert_eq!(other.ok().as_deref(), Some("ok"));
        // No id (an older sender): taken as it comes, as before.
        for _ in 0..2 {
            assert_eq!(
                exchange_at(port, "secret".into(), &cmd, None, wait)
                    .ok()
                    .as_deref(),
                Some("ok")
            );
        }
        assert_eq!(given(&rx).len(), 4);
        // An id that isn't one is ignored, not trusted.
        let bad = "x".repeat(65);
        for _ in 0..2 {
            let answer = exchange_at(port, "secret".into(), &cmd, Some(&bad), wait);
            assert_eq!(answer.ok().as_deref(), Some("ok"));
        }
        assert_eq!(given(&rx).len(), 2);
    }

    /// #1651, the phantom "Duplicate download link": an app slow to answer (its waking held up)
    /// made a second launch give up on its `ok` and send the command again, and the app got it
    /// twice. Now the answer doesn't wait for the waking, and an attempt sent again is given
    /// once, whatever the timing.
    #[test]
    fn an_answer_too_late_does_not_give_a_command_twice() {
        let (port, rx) = test_server_waking("secret", || {
            std::thread::sleep(Duration::from_secs(2));
        });
        let cmd = download("http://x/once.zip");
        let started = std::time::Instant::now();
        let answer = exchange_at(
            port,
            "secret".into(),
            &cmd,
            Some("slow-1"),
            Duration::from_secs(5),
        );
        assert_eq!(answer.ok().as_deref(), Some("ok"));
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "answered before the app was woken: {:?}",
            started.elapsed()
        );
        // A sender that gives up sooner than the app answers (a busy computer) and sends again:
        // every attempt with the one id, at once.
        let attempts: Vec<_> = (0..8)
            .map(|_| {
                let cmd = cmd.clone();
                std::thread::spawn(move || {
                    exchange_at(
                        port,
                        "secret".into(),
                        &cmd,
                        Some("slow-2"),
                        Duration::from_secs(5),
                    )
                })
            })
            .collect();
        for a in attempts {
            let _ = a.join().unwrap();
        }
        assert_eq!(given(&rx).len(), 2, "slow-1 and slow-2, once each");
    }

    /// #1651: more connections than the channel handles at once are told `busy` (nothing was
    /// taken), not closed unanswered, which looked like an app that took the command; a
    /// [`Handover`]'s attempts go on until one is taken.
    #[test]
    fn over_the_limit_is_busy_and_nothing_is_lost() {
        let (port, rx) = test_server("secret");
        // Connections that say nothing hold every place for up to 3 s.
        let silent: Vec<_> = (0..MAX_IN_FLIGHT)
            .map(|_| TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap())
            .collect();
        std::thread::sleep(Duration::from_millis(300));
        let cmd = download("http://x/busy.zip");
        let answer = exchange_at(
            port,
            "secret".into(),
            &cmd,
            Some("busy-1"),
            Duration::from_secs(5),
        );
        // `busy`, or the line reset as it closed (the request unread): not `ok`.
        assert_ne!(answer.ok().as_deref(), Some("ok"), "nothing was taken");
        assert!(rx.try_recv().is_err());
        // Sent again with the same id until the places free up: taken once.
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while exchange_at(
            port,
            "secret".into(),
            &cmd,
            Some("busy-1"),
            Duration::from_secs(5),
        )
        .ok()
        .as_deref()
            != Some("ok")
        {
            assert!(std::time::Instant::now() < until, "never taken");
            std::thread::sleep(Duration::from_millis(100));
        }
        drop(silent);
        assert_eq!(given(&rx).len(), 1);
    }

    /// #1651, under load: many hand-overs at once, each attempted several times over (as a second
    /// launch does when its answers come late), and every one reaches the app exactly once.
    #[test]
    fn many_hand_overs_at_once_each_given_exactly_once() {
        let (port, rx) = test_server("secret");
        let senders: Vec<_> = (0..64)
            .map(|i| {
                std::thread::spawn(move || {
                    let cmd = download(&format!("http://x/{i}.zip"));
                    let id = format!("load-{i}");
                    let mut oks = 0;
                    let until = std::time::Instant::now() + Duration::from_secs(20);
                    // Three attempts that each must be taken, or seen as taken before.
                    while oks < 3 && std::time::Instant::now() < until {
                        let a = exchange_at(
                            port,
                            "secret".into(),
                            &cmd,
                            Some(&id),
                            Duration::from_secs(5),
                        );
                        if a.ok().as_deref() == Some("ok") {
                            oks += 1;
                        } else {
                            std::thread::sleep(Duration::from_millis(20));
                        }
                    }
                    oks
                })
            })
            .collect();
        for s in senders {
            assert_eq!(s.join().unwrap(), 3);
        }
        let mut urls: Vec<_> = given(&rx).into_iter().filter_map(|c| c.url).collect();
        urls.sort();
        let mut want: Vec<_> = (0..64).map(|i| format!("http://x/{i}.zip")).collect();
        want.sort();
        assert_eq!(urls, want);
    }

    /// Questions carry no hand-over id: an answer is the app's own, never assumed.
    #[test]
    fn questions_carry_no_hand_over_id() {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let mut lines = Vec::new();
            for _ in 0..2 {
                let (conn, _) = l.accept().unwrap();
                lines.push(read_request(&conn).ok().unwrap());
                let _ = (&conn).write_all(b"ok\n");
            }
            lines
        });
        let ask = Command {
            query: Some("list".into()),
            ..Default::default()
        };
        let wait = Duration::from_secs(5);
        let _ = exchange_at(port, "t".into(), &ask, Some("q-1"), wait);
        let _ = exchange_at(port, "t".into(), &download("http://x/"), Some("d-1"), wait);
        let lines = server.join().unwrap();
        assert!(!lines[0].contains("q-1"), "{}", lines[0]);
        assert!(lines[1].contains("\"id\":\"d-1\""), "{}", lines[1]);
    }

    #[test]
    fn secrets_compare_whole() {
        assert!(same_secret("abc", "abc"));
        assert!(!same_secret("abc", "abd") && !same_secret("abc", "ab"));
    }

    #[test]
    fn tokens_are_random() {
        assert_ne!(random_token(), random_token());
        assert_eq!(random_token().len(), 64);
    }
}

#[cfg(test)]
mod handoff_tests {
    use super::*;

    /// The browser hand-off mark is off by default (older senders, the command line, MCP), only
    /// written when set, and a command carrying cookies is not marked by them.
    #[test]
    fn the_browser_hand_off_is_explicit() {
        let old: Command =
            serde_json::from_str(r#"{"url":"https://x/a","cookies":"a=1"}"#).unwrap();
        assert!(!old.browser_handoff);
        let json = serde_json::to_string(&old).unwrap();
        assert!(!json.contains("browser_handoff"), "{json}");
        let marked = Command {
            browser_handoff: true,
            ..Default::default()
        };
        let back: Command = serde_json::from_str(&serde_json::to_string(&marked).unwrap()).unwrap();
        assert!(back.browser_handoff);
    }
}
