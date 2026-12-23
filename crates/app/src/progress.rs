//! The per-download progress dialog, painted to IDM 6.42's pixels
//! (notes/ui-spec/progress-dialog.md). Coordinates are client pixels from the spec.

use egui::{Color32, Pos2, Rect, Ui, ViewportId, pos2, vec2};
use mdm_engine::Snapshot;
use mdm_engine::download::ConnStatus;

use crate::dialogs::display_path;
use crate::model::{self, Item, Status, size3};
// Laid out in English pixels: `fill` and `px` make each one where it is on screen (bars fill
// from the right in a right-to-left interface), `text` starts at an English pen.
use crate::winui::{self, ButtonKind, fill_l as fill, px_l as px, r, text};

use crate::winui::caption::CaptionButton;

/// The drawn title bar's height (#63): Windows only, where the frame is ours
/// (win32::progress_frame); Linux and macOS keep the system's decorations, which take no buttons
/// of ours (Wayland even places them itself), so the hide button sits in the tab row there.
const TITLE_H: f32 = if cfg!(windows) {
    crate::winui::caption::CAPTION_H
} else {
    0.0
};

/// Extra height added to the top tab pane, for all the rows of Download status ([`row`]).
const RENAME_DROP: f32 = 48.0;

/// The distance between two rows of Download status. 20 points are whole pixels at every display
/// scale in steps of 5 %, so the rows stay evenly spaced on the screen too (#3646), and the
/// Rename box has room under the row above it.
const ROW: f32 = 20.0;

/// The baseline of Download status' row `n`: 0 the address, then Status, File size, Downloaded,
/// Transfer rate, Time left, Resume capability, Server and Rename.
const fn row(n: u8) -> f32 {
    44.0 + ROW * n as f32
}

/// The frame applied to a progress window (Windows): its client size, pixels per point × 1000
/// and its system menu's "Hide to the notification area" (translated, when there is one).
type Framed = ([f32; 2], u32, Option<String>);

/// Where download `id`'s progress window keeps its place (`dialogs::place`): its Download complete
/// takes that place in the stack of download windows (#3020).
pub fn place_key(id: u64) -> egui::Id {
    egui::Id::unique(("progress-pos", id))
}

/// The window's title: IDM truncates the percentage in it (44.51 % → "44%"); without a size to
/// take a share of, only the name; nor while a video starts (`starting`: its page read, its
/// streams chosen, no byte yet, #2731), where a "0%" would be one more zero. The name keeps its
/// own direction (an Arabic one doesn't pull the percentage after it).
fn window_title(frac: Option<f64>, starting: bool, name: &str) -> String {
    let name = crate::i18n::isolate(name);
    match frac {
        Some(f) if !starting => format!("{}% {name}", (f * 100.0).floor() as u32),
        _ => name,
    }
}

/// The title bar's buttons, from the window's end: Close, Maximize (greyed: a fixed size, as
/// IDM's), Minimize, and with a tray our "hide to the notification area". None where the system
/// draws the title bar.
fn caption_buttons(tray: bool) -> Vec<(CaptionButton, bool)> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let mut b = vec![
        (CaptionButton::Close, true),
        (CaptionButton::Maximize, false),
        (CaptionButton::Minimize, true),
    ];
    if tray {
        b.push((CaptionButton::ToTray, true));
    }
    b
}

/// The title bar where it's ours (Windows), `width` points wide at `o`; the button pressed. Where
/// its buttons and icon are goes to the window's hit test (win32::set_caption_hits), in client
/// pixels, each frame (`hwnd`: the window, once its frame is applied).
fn draw_caption(
    ui: &mut Ui,
    o: Pos2,
    width: f32,
    title: &str,
    buttons: &[(CaptionButton, bool)],
    hwnd: Option<isize>,
) -> Option<CaptionButton> {
    if !cfg!(windows) {
        return None;
    }
    // The one drawn title bar of every window (dialogs.rs), with its hit test.
    crate::dialogs::drawn_title(ui, o, width, title, buttons, hwnd)
}

/// A greyed label (the limits' captions while off).
fn disabled() -> Color32 {
    crate::theme::colors().progress_label_disabled
}

/// The inside of the segment bar or of a torrent's piece bar, painted in the screen's own pixels
/// (#3646: in points, each step covered two pixels at 200 %): all its runs in one mesh, each box
/// on whole pixels. Counted left to right in every language, as a file is.
struct Strip {
    left: f32,
    top: f32,
    /// How many pixels wide it is.
    cols: usize,
    /// Its first column is the right one (a right-to-left interface).
    rtl: bool,
    ppp: f32,
    /// Each row of pixels' colours: not here yet, here, a connection's start.
    rows: Vec<[Color32; 3]>,
    mesh: egui::Mesh,
}

/// What a run of a [`Strip`]'s columns shows.
#[derive(Clone, Copy)]
enum Part {
    Missing,
    Done,
    Start,
}

impl Strip {
    /// The bar's frame painted at `o`, and its inside, nothing here yet.
    fn new(p: &egui::Painter, o: Pos2) -> Strip {
        let (x0, y0) = (o.x + 17.0, o.y + 249.0);
        let border = crate::theme::colors().segment_border;
        fill(p, x0, y0, x0 + 512.0, y0, border);
        fill(p, x0, y0 + 14.0, x0 + 512.0, y0 + 14.0, border);
        fill(p, x0, y0, x0, y0 + 14.0, border);
        fill(p, x0 + 512.0, y0, x0 + 512.0, y0 + 14.0, border);
        let ppp = p.pixels_per_point();
        let px = |v: f32| (v * ppp).round();
        let inside = winui::rect(Rect::from_min_max(
            pos2(x0 + 1.0, y0 + 1.0),
            pos2(x0 + 512.0, y0 + 14.0),
        ));
        let (left, top) = (px(inside.left()), px(inside.top()));
        let cols = (px(inside.right()) - left).max(1.0) as usize;
        let rows = (px(inside.bottom()) - top).max(1.0) as usize;
        let s = &crate::theme::colors().segments;
        let mut strip = Strip {
            left,
            top,
            cols,
            rtl: winui::rtl(),
            ppp,
            rows: (0..rows)
                .map(|y| [&s.missing, &s.done, &s.start].map(|c| shade(c, y, rows)))
                .collect(),
            mesh: egui::Mesh::default(),
        };
        strip.run(0, cols - 1, Part::Missing);
        strip
    }

    /// A connection's start marker, in pixels: a point wide.
    fn marker(&self) -> usize {
        (self.ppp.round() as usize).max(1)
    }

    /// The columns `a` to `b` (inclusive) showing `part`.
    fn run(&mut self, a: usize, b: usize, part: Part) {
        let b = b.min(self.cols - 1);
        if b < a {
            return;
        }
        let (a, b) = if self.rtl {
            (self.cols - 1 - b, self.cols - 1 - a)
        } else {
            (a, b)
        };
        let at =
            |x: usize, y: usize| egui::pos2(self.left + x as f32, self.top + y as f32) / self.ppp;
        for (y, colours) in self.rows.iter().enumerate() {
            self.mesh.add_colored_rect(
                egui::Rect::from_min_max(at(a, y), at(b + 1, y + 1)),
                colours[part as usize],
            );
        }
    }

    fn paint(self, p: &egui::Painter) {
        p.add(egui::Shape::mesh(self.mesh));
    }
}

/// The colour of the row of pixels `y` of `rows` in a gradient of 13 (the theme's: IDM's in the
/// classic look), blended between the two rows it falls between; a gradient's sharp change
/// (the classic one's darker lower half) stays sharp.
fn shade(gradient: &[Color32; 13], y: usize, rows: usize) -> Color32 {
    let at = ((y as f32 + 0.5) * 13.0 / rows as f32 - 0.5).clamp(0.0, 12.0);
    let (above, below) = (gradient[at.floor() as usize], gradient[at.ceil() as usize]);
    let sharp = (0..3).any(|i| above[i].abs_diff(below[i]) > 48);
    if sharp {
        gradient[at.round() as usize]
    } else {
        above.lerp_to_gamma(below, at.fract())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Status,
    Limiter,
    Completion,
}

impl Progress {
    /// Open on a tab by its English name in lower case: a top tab ("status", "limit", "done") or
    /// a torrent's details tab ("peers"; /show progress:peers, for the docs' screenshots and the
    /// fit audit); any other name leaves it as it is. A top tab hidden with "Hide tab" comes back.
    pub fn show_tab(&mut self, name: &str) {
        let top = match name {
            "status" => Some(Tab::Status),
            "limit" => Some(Tab::Limiter),
            "done" => Some(Tab::Completion),
            _ => None,
        };
        if let Some(t) = top {
            self.hidden_tabs.retain(|h| *h != t);
            self.tab = t;
            return;
        }
        let tab = match name {
            "files" => TTab::Files,
            "peers" => TTab::Peers,
            "trackers" => TTab::Trackers,
            "pieces" => TTab::Pieces,
            "general" => TTab::General,
            _ => return,
        };
        self.ttab = tab;
        self.details = true;
    }
}

/// A torrent's details tabs (M15, D-014), in the place of the connections table.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TTab {
    Files,
    Peers,
    Trackers,
    Pieces,
    General,
}

/// Why "Hang up modem when done" is greyed off Windows.
pub const NO_DIAL_UP: &str = crate::i18n::mark("This system has no dial-up connections to hang up");

/// The window's frames while its bar glides ([`Glide`]): as often as the bar moves a pixel, 25 a
/// second at most, only while its download runs, its figures move and MDM's main window is hidden
/// in the notification area ([`glide_frame`]).
const GLIDE_FRAME: std::time::Duration = std::time::Duration::from_millis(40);
/// The app's own frames while a download runs (app.rs): a bar slower than a pixel in this long
/// needs no frames of its own.
const APP_FRAME: f64 = 0.25;
/// The bar's width (513 points less its frame) and the segment map's (511).
const BAR_WIDTH: f64 = 511.0;
/// A figure reached in about the time the last one took to come, a quarter more (seconds): the
/// next one comes before the bar has stopped, so it never halts between figures that keep
/// coming. Within these bounds (a figure after a long pause glides in half a second).
const GLIDE_SLACK: f64 = 1.25;
const GLIDE_MIN: f64 = 0.05;
const GLIDE_MAX: f64 = 0.5;
/// Figures that moved this recently (seconds) keep the frames coming, so the next one is drawn
/// as it comes, not at the app's next quarter second.
const GLIDE_HOLD: f64 = 1.0;
/// How long a finished download's window shows it whole before it gives way to Download
/// complete (app.rs): its bar, a glide behind the figures, would otherwise close short of the
/// end.
pub const SHOWN_WHOLE: std::time::Duration = std::time::Duration::from_millis(300);

/// The bar's fill and the segment map between the download's figures, which come about four
/// times a second: each part moves from where it was drawn to its new figure over about the
/// time between figures, so the bar glides where it jumped (the text keeps the figures as they
/// are). Never past a figure, never back: a figure lower than what is drawn (a download started
/// over) is drawn at once. The bar and the map move on the same clock, so they agree as their
/// figures do (a video's map is its bar; a file's map counts what is written, its bar also what
/// has come and waits to be, as before).
#[derive(Default)]
struct Glide {
    /// The figures last read: bytes done, each segment's start and bytes done.
    done: u64,
    segments: Vec<(u64, u64)>,
    /// Where the drawing set off from towards them (the same segments, in order).
    from_done: f64,
    from_segments: Vec<f64>,
    /// When they were read (egui's clock, seconds) and how long it takes to reach them.
    at: f64,
    span: f64,
    seen: bool,
    /// The bar's speed on its way to them (bytes a second).
    rate: f64,
}

/// What a frame draws ([`Glide::step`]).
struct Drawn {
    done: f64,
    segments: Vec<(u64, f64)>,
    /// How fast the bar moves (bytes a second), while it is on its way to the figures or they
    /// moved lately; else 0: no frames of its own wanted.
    rate: f64,
}

/// When the progress window wants its next frame while its bar moves at `rate` bytes a second
/// of `total`, on a screen of `ppp` pixels a point: when the bar has moved a pixel, 25 frames a
/// second at most; none when it moves less than a pixel between the app's own frames (a slow
/// download, an unknown size, a bar standing still), and none while MDM's main window isn't hidden
/// in the notification area (`main`): the bar glides on the app's own frames then, four a second.
///
/// Every window of MDM draws in one pass of the main window, so each frame of the glide drew the
/// main window again, and both were presented: 12 frames a second instead of 0.5.2's 4 while a
/// download ran with the window open, which doubled the processor time MDM used with Direct3D 12,
/// where each frame costs more than with OpenGL (#2450). With the main window hidden in the
/// notification area it isn't painted, and the glide keeps its own frames (a minimized main
/// window counts as shown, as it did).
fn glide_frame(rate: f64, total: Option<u64>, ppp: f32, main: bool) -> Option<std::time::Duration> {
    if main {
        return None;
    }
    let total = total.filter(|t| *t > 0)? as f64;
    let pixels = rate / total * BAR_WIDTH * f64::from(ppp);
    let every = 1.0 / pixels;
    (pixels > 0.0 && every < APP_FRAME)
        .then(|| std::time::Duration::from_secs_f64(every).max(GLIDE_FRAME))
}

impl Glide {
    /// How far the drawing is from `from` to the figures at `now` (0 to 1).
    fn part(&self, now: f64) -> f64 {
        if self.span <= 0.0 {
            1.0
        } else {
            ((now - self.at) / self.span).clamp(0.0, 1.0)
        }
    }

    /// The figures read at `now` (`done` bytes; the segments' starts and bytes done): what to
    /// draw. `finished`: the download is done, its figures drawn as they are at once (the
    /// window shows it whole before it gives way to Download complete, not a glide behind).
    fn step(&mut self, now: f64, done: u64, segments: &[(u64, u64)], finished: bool) -> Drawn {
        if !self.seen || finished {
            self.seen = true;
            self.at = now;
            self.span = 0.0;
            self.rate = 0.0;
            self.from_done = done as f64;
            self.from_segments = segments.iter().map(|&(_, d)| d as f64).collect();
            self.done = done;
            self.segments = segments.to_vec();
        } else if done != self.done || segments != self.segments.as_slice() {
            // Off from where it is drawn now; a part whose figure went below that, at once.
            let u = self.part(now);
            let at = |from: f64, to: u64| from + (to as f64 - from) * u;
            let drawn = at(self.from_done, self.done);
            let drawn_segments: Vec<(u64, f64)> = self
                .segments
                .iter()
                .zip(&self.from_segments)
                .map(|(&(start, d), &from)| (start, at(from, d)))
                .collect();
            // A segment that comes (a connection split one) grows from nothing, as the bar's
            // part of it does: the map's segments together stay what the bar shows.
            self.from_segments = segments
                .iter()
                .map(|&(start, d)| {
                    drawn_segments
                        .iter()
                        .find(|(s, _)| *s == start)
                        .map_or(0.0, |&(_, x)| x.min(d as f64))
                })
                .collect();
            let done_f = done as f64;
            self.from_done = drawn.min(done_f);
            self.span = ((now - self.at) * GLIDE_SLACK).clamp(GLIDE_MIN, GLIDE_MAX);
            self.rate = (done_f - self.from_done) / self.span;
            self.at = now;
            self.done = done;
            self.segments = segments.to_vec();
        }
        let u = self.part(now);
        let at = |from: f64, to: u64| from + (to as f64 - from) * u;
        let busy = u < 1.0 || now - self.at < GLIDE_HOLD;
        Drawn {
            done: at(self.from_done, self.done),
            segments: self
                .segments
                .iter()
                .zip(&self.from_segments)
                .map(|(&(start, d), &from)| (start, at(from, d)))
                .collect(),
            rate: if busy { self.rate } else { 0.0 },
        }
    }
}

/// A stopped, failed or finished transfer must not leave a green indicator behind.
#[cfg(windows)]
fn taskbar_fraction(item: &Item) -> Option<f64> {
    (item.status == Status::Downloading)
        .then(|| item.fraction())
        .flatten()
}

pub struct Progress {
    pub id: u64,
    #[cfg(windows)]
    taskbar: crate::win32::TaskbarProgress,
    details: bool,
    /// Show / Hide details pressed: what it switched to, for the next window (#2759).
    details_toggled: Option<bool>,
    tab: Tab,
    /// Tabs taken off the strip with their "Hide tab" button (#326), for this window.
    hidden_tabs: Vec<Tab>,
    ttab: TTab,
    limiter: bool,
    /// KBytes/sec typed on the Speed Limiter tab.
    limit_kb: String,
    /// The tab has been initialised from the download's current limit.
    limit_init: bool,
    /// A limit change to report to the app (`Action::Limit`), and whether to remember it.
    pending_limit: Option<(Option<u64>, bool)>,
    remember: bool,
    /// A torrent's own upload limit on the Speed Limiter tab: on, and its KBytes/sec box.
    up_on: bool,
    up_kb: String,
    /// An upload limit change to report (`Action::UploadLimit`).
    pending_upload: Option<Option<u64>>,
    /// The download's number of connections and the most it may have (Options → Connection's
    /// limit), set by the app each frame (#2687): None for a download without one to change (a
    /// torrent, a video, a finished file).
    pub conns: Option<(u32, u32)>,
    /// The Speed Limiter tab's number of connections as typed.
    conns_text: String,
    /// The number the box last took from the download (it follows the download until edited).
    conns_seen: Option<u32>,
    /// A number of connections to report (`Action::Connections`).
    pending_conns: Option<u32>,
    /// Files ticked or unticked in a torrent's Files tab, or their priorities, to report
    /// (`Action::Files`).
    pending_choose: Option<Action>,
    /// A torrent's Files tab: its tree (torrentfiles.rs, the one Torrent → Files... draws).
    files_tab: crate::torrentfiles::FilesTab,
    /// Add peers... or Ban this peer, chosen in a torrent's Peers tab, or a tracker's entry in
    /// its Trackers tab, to report.
    pending_peer: Option<Action>,
    show_complete: bool,
    /// What its sharing does, or will once it finishes (the General tab says so, #2577;
    /// `torrents::sharing_row`).
    pub sharing: String,
    /// The torrent session (the app's), for a finished torrent still shared without a `Run`:
    /// its tabs read the session directly.
    pub host: Option<crate::torrents::Host>,
    /// A torrent out of the session (finished and not shared, or stopped, #2800): what its kept
    /// files say, read off the window's thread, for its tabs.
    kept: crate::torrents::KeptDetails,
    /// Hidden in the notification area (#63): not shown, its tab and choices kept for when it
    /// comes back (the tray's "Downloads in progress", or the download double-clicked).
    pub hidden: bool,
    /// A tray shows MDM's icon, so the window can be hidden there (set by the app each frame).
    pub tray: bool,
    /// Options → Downloads → Customize "Download progress" dialog → **Show minimized**
    /// (#1966): the window waits on the taskbar, and its minimize isn't a hide to the
    /// notification area. Cleared once it is opened again.
    pub minimized: bool,
    /// The minimize asked for once the window is revealed; a platform without it never says.
    minimized_sent: bool,
    /// Options → General → "Minimize to the notification area": Minimize hides it there too.
    pub minimize_to_tray: bool,
    /// MDM's main window isn't hidden in the notification area (set by the app each frame): every
    /// frame runs its pass too, so the bar glides on the app's own frames (#2450).
    pub main_shown: bool,
    /// The speed limit holding the download back (set by the app each frame, #1191): its
    /// Transfer rate names it.
    pub limit: Option<crate::model::Limit>,
    /// A phone: its download's Properties is open over this page (it is drawn alone then:
    /// a page drawn after it would come over it).
    pub phone_covered: bool,
    /// Options on completion, used when "Show download complete dialog" is off.
    hang_up: bool,
    exit: bool,
    turn_off_on: bool,
    turn_off: usize,
    force: bool,
    /// The bar and the segment map between figures.
    glide: Glide,
    /// Deferred rename on Download status: initialised from `Item::rename_on_complete`, saved
    /// by clicking Confirm, pressing Enter, or leaving the box idle for 3 seconds.
    rename_init: bool,
    rename_text: String,
    rename_saved: Option<String>,
    rename_edited_at: Option<std::time::Instant>,
    rename_show_saved: bool,
    pending_rename: Option<Option<String>>,
    /// Translated reason key when deferred rename is unavailable for this download (shared or
    /// save folder, split archive volume, or single-file torrent).
    pub rename_disabled_reason: Option<&'static str>,
    /// In-memory state stamp for `rename_disabled_reason`, so disk checks run only when the
    /// window opens, when a download completes, or when list/folder settings change.
    pub rename_guard_stamp: Option<u64>,
    /// Those disk checks, under way off the window's thread for a newer stamp (#743): a folder
    /// on a sleeping drive or a network share can take seconds to answer. The reason shown
    /// stays the last one meanwhile (the rename is checked again when it is carried out).
    pub rename_guard: Option<(u64, crate::launch::Asked<u64, Option<&'static str>>)>,
    /// A live stream's window, once seen as one: its Pause button is laid out for "Stop and
    /// save" too, and keeps that size when the label changes back.
    live_stream: bool,
    /// The selectable lines' carets and selections (D2527), forgotten with the window.
    texts: winui::TextStates,
    /// An endless stream's window (#1780), once seen as one: its Pause button is laid out for
    /// "Stop and keep" too, as `live_stream`'s for "Stop and save".
    endless: bool,
}

pub enum Action {
    None,
    Pause,
    /// Stop and keep (#1780): an endless stream's button ends it and keeps what arrived as its
    /// finished file (`App::keep_by_hand`). The only way to keep one: every other stop keeps
    /// nothing, as for any download a server can't resume.
    Keep,
    Resume,
    /// Stop the download and close the dialog.
    Cancel,
    /// Its Properties (a phone's page: the desktop's are in its menu).
    Properties,
    /// Set this download's speed limit (bytes/s, None = off).
    /// This download's limit (None: unlimited); `true`: remember it for the file.
    Limit(Option<u64>, bool),
    /// A torrent's own upload limit (bytes/s, None: off), kept with it (`TorrentSpec`).
    UploadLimit(Option<u64>),
    /// This download's number of connections (#2687): applied at once while it runs, and kept
    /// as its own number (Properties → Connection...).
    Connections(u32),
    /// A torrent's files to download from now on (#39, its Files tab), or their priorities
    /// (#2677): what Torrent → Files... reports too (`App::apply_files_change`).
    Files(crate::torrentfiles::FilesChange),
    /// A torrent's Peers tab → Add peers... (#2738): the window that asks for their addresses.
    AddPeers,
    /// A torrent's Trackers tab → Add trackers... (#2738).
    AddTrackers,
    /// A torrent's Trackers tab → Edit tracker... (#2738): its address.
    EditTracker(String),
    /// A torrent's Trackers tab → Remove tracker (#2738): its address.
    RemoveTracker(String),
    /// A torrent's Peers tab → Ban this peer (#2738): its address (`ip:port`).
    Ban(String),
    /// Set or clear the deferred rename (`Item::rename_on_complete`).
    Rename(Option<String>),
    /// Close the dialog, keep downloading.
    Close,
    /// Hide the dialog in the notification area, keep downloading (#63).
    Hide,
}

impl Progress {
    /// `show_complete`: Options' "Show download complete dialog", this file's first state.
    /// Its details shown or hidden as it opens: as Show / Hide details last left a window's
    /// (#2759, `settings.progress_details`).
    pub fn details_from(mut self, shown: bool) -> Self {
        self.details = shown;
        self
    }

    /// What Show / Hide details was last switched to in this window, once (#2759): the app keeps
    /// it for the next window.
    pub fn take_details_toggled(&mut self) -> Option<bool> {
        self.details_toggled.take()
    }

    pub fn new(id: u64, show_complete: bool) -> Self {
        Progress {
            phone_covered: false,
            id,
            #[cfg(windows)]
            taskbar: crate::win32::TaskbarProgress::new(),
            details: true,
            details_toggled: None,
            tab: Tab::Status,
            hidden_tabs: Vec::new(),
            ttab: TTab::Files,
            limiter: false,
            limit_kb: "10".into(),
            limit_init: false,
            pending_limit: None,
            remember: false,
            up_on: false,
            up_kb: "50".into(),
            pending_upload: None,
            conns: None,
            conns_text: String::new(),
            conns_seen: None,
            pending_conns: None,
            pending_choose: None,
            files_tab: Default::default(),
            pending_peer: None,
            show_complete,
            sharing: String::new(),
            host: None,
            kept: Default::default(),
            hidden: false,
            tray: false,
            minimized: false,
            minimized_sent: false,
            minimize_to_tray: false,
            main_shown: true,
            limit: None,
            hang_up: false,
            exit: false,
            turn_off_on: false,
            turn_off: 0,
            force: false,
            glide: Glide::default(),
            rename_init: false,
            rename_text: String::new(),
            rename_saved: None,
            rename_edited_at: None,
            rename_show_saved: false,
            pending_rename: None,
            rename_disabled_reason: None,
            rename_guard_stamp: None,
            rename_guard: None,
            live_stream: false,
            endless: false,
            texts: winui::TextStates::default(),
        }
    }

    /// Options → Downloads → Customize "Download progress" dialog → **Show minimized**
    /// (#1966): the window waits, minimized, on the taskbar.
    pub fn start_minimized(&mut self) {
        self.minimized = true;
    }

    /// Updated by the clock too, while the main window is minimized and draws no UI.
    #[cfg(windows)]
    pub fn update_taskbar(&mut self, item: Option<&Item>) {
        self.taskbar.update(item.and_then(taskbar_fraction));
    }

    #[cfg(windows)]
    fn needs_frame(&self, ctx: &egui::Context, key: egui::Id, want: &Framed) -> bool {
        // Completion can remove a Progress without a closing UI pass. A fresh controller must
        // bind its new HWND even if egui still holds the preceding window's frame settings.
        self.taskbar.window().is_none()
            || ctx
                .data(|d| d.get_temp::<Framed>(key.with("framed")))
                .as_ref()
                != Some(want)
    }

    fn status_drop(&self) -> f32 {
        let _ = self;
        RENAME_DROP
    }

    /// Synchronise the Rename box from `item.rename_on_complete` on first display and whenever
    /// `item` changes while idle.
    pub fn sync_rename_from_item(&mut self, item: &Item) {
        let idle = self.rename_edited_at.is_none() && self.pending_rename.is_none();
        if !self.rename_init || (idle && self.rename_saved != item.rename_on_complete) {
            self.rename_init = true;
            self.rename_saved = item.rename_on_complete.clone();
            self.rename_text = item.rename_on_complete.clone().unwrap_or_default();
            self.rename_show_saved = self.rename_saved.is_some();
        }
    }

    fn commit_rename(&mut self, norm: Option<String>) {
        self.rename_saved = norm.clone();
        self.rename_edited_at = None;
        self.rename_show_saved = norm.is_some();
        self.pending_rename = Some(norm);
    }

    fn on_rename_text_changed(&mut self, now: std::time::Instant) {
        match crate::deferred_rename::validate_name(&self.rename_text) {
            Ok(norm) => {
                if norm == self.rename_saved {
                    self.rename_edited_at = None;
                    self.rename_show_saved = self.rename_saved.is_some();
                } else {
                    self.rename_show_saved = false;
                    self.rename_edited_at = Some(now);
                }
            }
            Err(_) => {
                self.rename_show_saved = false;
                self.rename_edited_at = None;
            }
        }
    }

    /// Check whether the 3-second idle auto-save timer has elapsed; returns the remaining wait if
    /// still counting down so the UI schedules a repaint.
    fn poll_rename_autosave(&mut self, now: std::time::Instant) -> Option<std::time::Duration> {
        let edited_at = self.rename_edited_at?;
        let Ok(norm) = crate::deferred_rename::validate_name(&self.rename_text) else {
            self.rename_edited_at = None;
            return None;
        };
        if norm == self.rename_saved {
            self.rename_edited_at = None;
            self.rename_show_saved = self.rename_saved.is_some();
            return None;
        }
        let elapsed = now.saturating_duration_since(edited_at);
        if elapsed >= crate::deferred_rename::AUTOSAVE_DELAY {
            self.commit_rename(norm);
            None
        } else {
            Some(crate::deferred_rename::AUTOSAVE_DELAY - elapsed)
        }
    }

    /// Flush any rename that was already confirmed (Confirm, Enter, assistive input, or the
    /// 3-second idle auto-save); half-typed unconfirmed text is never applied.
    pub fn take_confirmed_rename(&mut self) -> Option<Option<String>> {
        self.pending_rename.take()
    }

    pub fn show(&mut self, ctx: &egui::Context, item: &Item, snap: Option<&Snapshot>) -> Action {
        crate::crash::window("progress");
        let frac = item.fraction();
        let title = window_title(frac, item.video_start().is_some(), &item.file_name);
        // The bar and the segment map glide between the figures (the text shows them as they
        // are): frames come faster for that only while the download runs and its figures move.
        let segments: Vec<(u64, u64)> = match snap {
            Some(s) if !s.segments.is_empty() => s
                .segments
                .iter()
                .map(|g| (g.start, g.cursor.saturating_sub(g.start)))
                .collect(),
            _ => vec![(0, item.downloaded)],
        };
        let drawn = self.glide.step(
            ctx.input(|i| i.time),
            item.downloaded,
            &segments,
            item.status == Status::Complete,
        );
        // Never past the fraction: a video's bar holds short of the end until it is finished,
        // as its percentage does ([`Item::fraction`]); no size, no fill.
        let bar = match (frac, item.size.filter(|t| *t > 0)) {
            (Some(f), Some(t)) => (drawn.done / t as f64).clamp(0.0, 1.0).min(f),
            _ => 0.0,
        };
        let drop = self.status_drop();
        let body = if self.details {
            [548.0, 412.0 + drop + torrent_drop(item)]
        } else {
            [548.0, 241.0 + drop]
        };
        // Windows: the title bar is ours (#63), drawn in the client above IDM's layout, so the
        // hide button sits in it, left of Minimize, as in IDM. Elsewhere the system draws it.
        let client = [body[0], body[1] + TITLE_H];
        // As large as the screen allows at the interface size (#262): the rest scrolls.
        let shown = crate::dialogs::shown_size(ctx, client);
        let vid = ViewportId::from_hash_of(("progress", self.id));
        let buttons = caption_buttons(self.tray);
        let key = place_key(self.id);
        #[cfg(windows)]
        if crate::dialogs::window_was_gone(ctx, key.with("binding-pass")) {
            // The same lifecycle as keep_theme: a viewport can disappear without a close
            // action. Forget its HWND before choosing the new window's discovery title.
            self.taskbar.window_gone();
            ctx.data_mut(|d| d.remove::<Framed>(key.with("framed")));
        }
        let title_now = title.clone();
        // Hidden windows need a unique native title until their HWND is bound: two downloads
        // can have the same filename and percentage. The displayed title is set before reveal.
        #[cfg(windows)]
        let hwnd = self.taskbar.window();
        #[cfg(not(windows))]
        let hwnd = None;
        let native_title = if cfg!(windows) && hwnd.is_none() {
            format!("mdm-progress-{}", self.id)
        } else {
            title
        };
        // Hidden until dialogs::keep_theme has given it its theme.
        let mut builder = crate::quiet(crate::window_builder())
            .with_visible(false)
            // The taskbar shows it: without isolates (#919).
            .with_title(crate::i18n::os_text(&native_title))
            .with_inner_size(shown)
            // IDM's progress window has 2 px borders and a fixed size. On Windows the sizing
            // frame is asked for and win32::progress_frame trims its borders, disables resizing
            // and gives the caption to the client, which draws it; elsewhere the window is simply
            // not resizable (its contents are laid out for one size: Show/Hide details switches
            // between two).
            .with_resizable(cfg!(windows))
            .with_icon(crate::app_icon())
            .with_maximize_button(false);
        let phone = crate::app::phone::active(ctx);
        // A new window waits while the graphics card finishes MDM's earlier work: making it
        // would hold the window thread until then (#3345). It opens in a later pass.
        if !phone && !crate::renderer::window_may_open(ctx, vid) {
            return Action::None;
        }
        // In the stack of download windows (#3020), at the size it opens with, with room kept
        // below for its details (Show details never takes it past the screen's edge or over the
        // window under it).
        let grow = (412.0 + drop + torrent_drop(item) - body[1]).max(0.0);
        if let Some(p) = crate::dialogs::place(ctx, key, shown, Some(("progress", grow))) {
            builder = builder.with_position(p);
        }
        // Minimize hides it in the notification area when asked (and a tray can bring it back).
        let minimize_hides = self.tray && self.minimize_to_tray;
        // The window, once its frame is applied (Windows: its caption parts go to its hit test).
        let action = if phone {
            // A phone: its own page of phonekit's parts ([`Progress::phone_page`]); Back goes
            // back to the list (the download goes on). Its Properties over it is drawn alone.
            if self.phone_covered {
                return Action::None;
            }
            let _ = (&title_now, &drawn.segments);
            // The page's title is the file's name: its percentage is on the page, not before
            // the name as the desktop's window title has it ("0% name").
            self.phone_page(ctx, key, &item.file_name, item, snap, frac, bar)
        } else {
            ctx.show_viewport_immediate(vid, builder, |ui, _| {
                crate::dialogs::keyboard_to_click(ui.ctx());
                winui::name_window(ui, &title_now);
                // Painted in the pass that closes it too (see dialogs::close_requested).
                let close = crate::dialogs::close_requested(ui);
                if !close
                    && !self.minimized
                    && minimize_hides
                    && ui.ctx().input(|i| i.viewport().minimized == Some(true))
                {
                    return Action::Hide;
                }
                let action = egui::CentralPanel::no_frame()
                    .frame(egui::Frame::new().fill(winui::BG()))
                    .show(ui, |ui| {
                        let o = ui.max_rect().min;
                        // The window's width, laid out from the right in a right-to-left
                        // interface (the title bar; the layout under it has its own).
                        let _surface = winui::Surface::enter(o.x, o.x + shown[0]);
                        let caption = draw_caption(ui, o, shown[0], &title_now, &buttons, hwnd);
                        // The layout under the title bar, scrolled when the window is smaller.
                        let below =
                            egui::Rect::from_min_max(o + vec2(0.0, TITLE_H), ui.max_rect().max);
                        let mut rest = ui.new_child(egui::UiBuilder::new().max_rect(below));
                        let action = crate::dialogs::scroll(&mut rest, key, body, |ui, o| {
                            let _surface = winui::Surface::enter(o.x, o.x + body[0]);
                            self.body(ui, o, item, snap, frac, (bar, &drawn.segments))
                        });
                        // The system menu's "Hide to the notification area" (Alt+Space).
                        #[cfg(windows)]
                        if let Some(h) = hwnd
                            && crate::win32::take_hide_asked(h)
                        {
                            return Action::Hide;
                        }
                        match caption {
                            Some(CaptionButton::Close) => Action::Close,
                            Some(CaptionButton::ToTray) => Action::Hide,
                            Some(CaptionButton::Minimize) if minimize_hides => Action::Hide,
                            Some(CaptionButton::Minimize) => {
                                crate::dialogs::minimize(ui.ctx(), hwnd);
                                action
                            }
                            _ => action,
                        }
                    })
                    .inner;
                // Its menu opened from the keyboard, said to screen readers (#328).
                crate::chrome::tell_screen_readers(ui.ctx());
                if close {
                    return Action::Close;
                }
                // Escape hides the window (the download goes on), as the × does.
                if matches!(action, Action::None) && winui::escape_pressed(ui) {
                    Action::Close
                } else {
                    action
                }
            })
        };
        // Elsewhere the window manager is asked for its size at a new interface size (#262).
        if !phone {
            crate::dialogs::follow_scale(ctx, vid, key, shown);
        }
        // The glide's frames: while the download runs, its figures move and the window can be
        // seen (minimized, or hidden in the tray where it isn't drawn at all, it waits).
        let minimized = ctx.input_for(vid, |i| i.viewport().minimized) == Some(true);
        let ppp = ctx.input_for(vid, |i| i.pixels_per_point);
        if item.live.is_some()
            && !minimized
            && let Some(every) = glide_frame(drawn.rate, item.size, ppp, self.main_shown)
        {
            ctx.request_repaint_after(every);
        }
        // Apply the frame while the window is still hidden, and again whenever the client size
        // (details), the scale (another display, the interface size) or the system menu's item
        // changes.
        #[cfg(windows)]
        {
            let scale = ctx.input_for(vid, |i| i.pixels_per_point);
            let hide = buttons
                .iter()
                .any(|(b, _)| *b == CaptionButton::ToTray)
                .then(|| crate::i18n::t("Hide to the notification area").to_owned());
            let want: Framed = (shown, (scale * 1000.0).round() as u32, hide);
            if self.needs_frame(ctx, key, &want)
                && let Some(h) = hwnd.map_or_else(
                    || crate::win32::thin_frame(&native_title, shown, scale, want.2.as_deref()),
                    |h| crate::win32::thin_frame_on(h, shown, scale, want.2.as_deref()),
                )
            {
                ctx.data_mut(|d| {
                    d.insert_temp(key.with("framed"), want);
                });
                self.taskbar.set_window(h);
                ctx.send_viewport_cmd_to(
                    vid,
                    egui::ViewportCommand::Title(crate::i18n::os_text(&title_now)),
                );
            }
        }
        let closing = matches!(action, Action::Close | Action::Cancel | Action::Hide);
        #[cfg(windows)]
        if closing {
            self.taskbar.set_window(0);
        }
        if !phone {
            crate::dialogs::keep_theme(
                ctx,
                vid,
                key,
                &title_now,
                crate::theme::dark_surface(),
                !closing,
                !self.minimized,
            );
            if self.minimized && !self.minimized_sent {
                // Asked for after the reveal, in the same frame: showing a hidden minimized window
                // puts it back on the screen, so the minimize must have the last word.
                let shown = ctx.data(|d| d.get_temp::<bool>(key.with("shown")).unwrap_or(false));
                if shown {
                    ctx.send_viewport_cmd_to(vid, egui::ViewportCommand::Minimized(true));
                    self.minimized_sent = true;
                    ctx.request_repaint();
                }
            } else if self.minimized_sent
                && ctx.input_for(vid, |i| i.viewport().minimized) == Some(false)
            {
                // Opened again: from now on, Minimize follows "Minimize to the notification area".
                self.minimized = false;
                self.minimized_sent = false;
            }
        }
        let action = match (action, self.pending_limit.take()) {
            (Action::None, Some((limit, remember))) => Action::Limit(limit, remember),
            (a, _) => a,
        };
        // An upload change waits a frame when a download one goes first (one action a frame);
        // so does a change of files.
        let action = match action {
            Action::None => self
                .pending_upload
                .take()
                .map_or(Action::None, Action::UploadLimit),
            a => a,
        };
        let action = match action {
            Action::None => self
                .pending_conns
                .take()
                .map_or(Action::None, Action::Connections),
            a => a,
        };
        let action = match action {
            Action::None => self.pending_choose.take().unwrap_or(Action::None),
            a => a,
        };
        let action = match action {
            Action::None => self.pending_peer.take().unwrap_or(Action::None),
            a => a,
        };
        let action = match action {
            Action::None => self
                .pending_rename
                .take()
                .map_or(Action::None, Action::Rename),
            a => a,
        };
        if matches!(action, Action::Close | Action::Cancel) {
            crate::dialogs::forget_place(ctx, key);
        }
        // Gone (hidden keeps its place): the next window gets its thin frame again.
        if closing {
            #[cfg(windows)]
            if let Some(h) = hwnd {
                crate::win32::forget_caption(h);
            }
            ctx.data_mut(|d| {
                d.remove::<Framed>(key.with("framed"));
            });
        }
        action
    }

    /// `frac`: the download's fraction as it is (the text); `drawn`: the bar's fill and the
    /// segments as they glide ([`Glide`]).
    fn body(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        item: &Item,
        snap: Option<&Snapshot>,
        frac: Option<f64>,
        drawn: (f64, &[(u64, f64)]),
    ) -> Action {
        let p = ui.painter().clone();
        self.sync_rename_from_item(item);
        if let Some(wait) = self.poll_rename_autosave(std::time::Instant::now()) {
            ui.ctx()
                .request_repaint_after(wait + std::time::Duration::from_millis(15));
        }
        let hide = self.tabs(ui, o);
        let hide_tab = match self.tab {
            Tab::Status => {
                self.status_page(ui, o, item, snap, frac);
                false
            }
            Tab::Limiter => self.limiter_page(ui, o, item),
            Tab::Completion => self.completion_page(ui, o, item),
        };
        if hide_tab {
            self.hide(self.tab);
            // The strip above was drawn with the tab still on it: draw the window again at once,
            // without showing this pass, so the tab goes in one step. A download's window
            // otherwise waits for its next timed repaint (250 ms while it downloads) on the old page.
            ui.ctx().request_discard("Hide tab");
            ui.ctx().request_repaint();
        }

        let lower = o + vec2(0.0, self.status_drop());

        // The progress bar: IDM's green on the shared, themed track. After the last byte, while
        // the file is checked or a video joined (#736), it starts again in the accent colour and
        // shows how far that is.
        let bar = r(lower, 17.0, 180.0, 513.0, 16.0);
        let finishing = finishing_fraction(snap);
        match finishing {
            Some(f) => winui::meter_in(&p, bar, f as f32, crate::theme::colors().accent),
            None => winui::meter(&p, bar, drawn.0 as f32),
        }
        // The same bar for a screen reader (#1406): the value it fills towards, which is what the
        // page's own text says (the download's fraction; while the last bytes are checked or a
        // video's streams joined, how far that is). Unnamed, as the list's rows are: a name is
        // read in place of the value. A download whose size isn't known has no percentage to tell
        // and gets no node, and neither has one that is finished (the bar is full, the text says
        // Complete).
        if let Some(f) = finishing.or(frac) {
            winui::expose_progress(ui, bar, egui::Id::unique(("progress", item.id, "bar")), f);
        }

        let mut action = if hide { Action::Hide } else { Action::None };
        let details_label = if self.details {
            crate::i18n::mark("<< Hide details")
        } else {
            crate::i18n::mark("Show details >>")
        };
        let other_tab = self.tab != Tab::Status;
        let kind = if other_tab {
            ButtonKind::Default
        } else {
            ButtonKind::Normal
        };
        // The site sent its page instead of the file (#701): a button opens the link in the
        // browser, which gets past the page (its download then comes back to MDM).
        let web_page = item.got_web_page();
        // i18n: button in a download's progress window when the site sent a web page (a waiting page, a captcha) instead of the file: opens the download's link in the web browser
        let open_label = crate::i18n::mark("Open in browser");
        // The row as wide as its labels in this language need (#192), each laid out for the
        // longer of its two labels so it keeps its size when they change; Cancel stays at the
        // window's edge.
        let live = item.live_state();
        self.live_stream |=
            live.is_some() || matches!(item.video_helper(), Some(mdm_tools::streams::Helper::Live));
        let endless = item.endless();
        self.endless |= endless;
        let mut row = vec![
            (
                winui::widest_label(&p, &["<< Hide details", "Show details >>"]),
                30.0,
                138.0,
            ),
            (
                winui::widest_label(&p, pause_labels(self.live_stream, self.endless)),
                311.0,
                82.0,
            ),
            // A torrent's window stays open once it has finished (#2800): Close then, laid out
            // for the longer of the two from the start.
            (
                if item.torrent.is_some() {
                    winui::widest_label(&p, &["Cancel", "Close"])
                } else {
                    "Cancel"
                },
                422.0,
                73.0,
            ),
        ];
        if web_page {
            row.insert(1, (open_label, 176.0, 127.0));
        }
        let placed = winui::button_row(&p, &row, 8.0, 30.0, 200.0);
        let (details_at, open_at, pause_at, cancel_at) = match placed[..] {
            [details, open, pause, cancel] => (details, Some(open), pause, cancel),
            [details, pause, cancel] => (details, None, pause, cancel),
            _ => unreachable!("three or four buttons"),
        };
        if let Some(open_at) = open_at
            && winui::button(
                ui,
                r(lower, open_at.0, 206.0, open_at.1, 22.0),
                open_label,
                // The way on: the default, unless another tab's Show details is.
                if other_tab {
                    ButtonKind::Normal
                } else {
                    ButtonKind::Default
                },
                false,
                None,
            )
            .clicked()
        {
            crate::launch::open_page(item.url.as_str());
        }
        if winui::button(
            ui,
            r(lower, details_at.0, 206.0, details_at.1, 22.0),
            details_label,
            kind,
            false,
            None,
        )
        .clicked()
        {
            self.details = !self.details;
            self.details_toggled = Some(self.details);
        }
        let running = item.status == Status::Downloading;
        let (label, pkind) = pause_button(item.status, live, endless);
        if winui::button(
            ui,
            r(lower, pause_at.0, 206.0, pause_at.1, 22.0),
            label,
            pkind,
            false,
            None,
        )
        .clicked()
        {
            action = pause_action(running, live, endless);
        }
        // A finished torrent's window has nothing to cancel: Close.
        let finished_torrent = item.torrent.is_some() && item.status == Status::Complete;
        if winui::button(
            ui,
            r(lower, cancel_at.0, 206.0, cancel_at.1, 22.0),
            if finished_torrent { "Close" } else { "Cancel" },
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked()
        {
            action = if finished_torrent {
                Action::Close
            } else {
                Action::Cancel
            };
        }

        if self.details && item.torrent.is_some() {
            self.torrent_details(ui, &p, lower + vec2(0.0, torrent_drop(item)), item);
        } else if self.details {
            winui::text_in_window(
                ui,
                &p,
                lower.x + 137.0,
                lower.y + 242.0,
                crate::i18n::t("Start positions and download progress by connections"),
                winui::TEXT(),
            );
            segment_bar(&p, lower, item, drawn.1);
            connections(ui, &p, lower, snap);
        }
        action
    }

    /// A download's page on a phone, built from phonekit's parts: its progress bar, its
    /// figures as rows (label, value; long values wrap), the reason when it failed, where it
    /// comes from (a tap copies it) and where it goes, Properties and its folder as rows; Pause
    /// (or Resume) and Cancel stay at the bottom, always in reach. Back goes back to the list.
    #[allow(clippy::too_many_arguments)]
    fn phone_page(
        &mut self,
        ctx: &egui::Context,
        key: egui::Id,
        title: &str,
        item: &Item,
        snap: Option<&Snapshot>,
        frac: Option<f64>,
        bar: f64,
    ) -> Action {
        use crate::app::phone::Ico;
        use crate::phonekit::{self as kit, Row, Trailing};
        let (rows, explained) = self.figures(item, snap, frac, true);
        let error = explained
            .then(|| crate::i18n::sentence_start(item.error.as_deref().unwrap_or_default()));
        let address = crate::i18n::ltr(item.file_address().as_str());
        let dest = crate::i18n::ltr(&crate::dialogs::display_path(&item.dest));
        let running = item.status == Status::Downloading;
        let live = item.live_state();
        self.live_stream |=
            live.is_some() || matches!(item.video_helper(), Some(mdm_tools::streams::Helper::Live));
        self.endless |= item.endless();
        let (pause_label, kind) = pause_button(item.status, live, item.endless());
        let resumes = pause_label == "Resume";
        let page_id = key.with("phone-page");
        let out = kit::page(
            ctx,
            page_id,
            title,
            false,
            false,
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let t = kit::tones();
                let w = ui.available_width();
                let mut action = Action::None;
                // The bar: measured progress, or moving without a measure while nothing is.
                let (r, _) = ui.allocate_exact_size(egui::vec2(w, 24.0), egui::Sense::hover());
                let b = egui::Rect::from_min_size(
                    egui::pos2(r.min.x + kit::dp::MARGIN, r.min.y + 10.0),
                    egui::vec2(w - 2.0 * kit::dp::MARGIN, 4.0),
                );
                if frac.is_none() && running {
                    kit::linear_busy(ui, b, t.primary, t.progress_track);
                } else {
                    kit::progress(ui, b, bar as f32, t.primary, t.progress_track);
                }
                if let Some(e) = &error {
                    let g = kit::layout(ui, e, kit::Type::BodyMedium.font(), t.error, w - 32.0, 0);
                    let (r, _) = ui.allocate_exact_size(
                        egui::vec2(w, g.size().y + 16.0),
                        egui::Sense::hover(),
                    );
                    kit::draw_from_start(ui, g, kit::start_x(r, kit::dp::MARGIN), r.min.y + 8.0);
                }
                // i18n: tab title: how the download is going
                kit::section_header(ui, crate::i18n::t("Download status"));
                // (A figure not known now, such as the speed of a paused download, isn't listed.)
                for (label, value) in rows
                    .iter()
                    .filter(|(l, v)| (!explained || *l == "Status") && !v.trim().is_empty())
                {
                    let label = crate::i18n::t(label);
                    kit::row(
                        ui,
                        egui::Id::unique(("progress-phone-row", item.id, label)),
                        &Row::new(label).summary(value),
                    );
                }
                kit::section_header(ui, crate::i18n::t("Address"));
                // A tap copies the address (it is long: wrapped whole).
                if kit::row(
                    ui,
                    egui::Id::unique(("progress-phone-address", item.id)),
                    &Row::new(&address)
                        // i18n: a button on the phone's download page: copies its address
                        .summary(crate::i18n::t("Copy the address"))
                        .icon(Ico::Copy),
                )
                .clicked()
                {
                    kit::haptic();
                    crate::copy_text(ui.ctx(), item.file_address().to_string());
                }
                // i18n: label on the phone's download page: where the file is saved
                kit::section_header(ui, crate::i18n::t("Save as"));
                if kit::row(
                    ui,
                    egui::Id::unique(("progress-phone-folder", item.id)),
                    &Row::new(&dest)
                        .summary(crate::i18n::t("Open folder"))
                        .icon(Ico::Folder),
                )
                .clicked()
                {
                    crate::dialogs::show_in_folder(&item.dest);
                }
                if item.got_web_page()
                    && kit::row(
                        ui,
                        egui::Id::unique(("progress-phone-web", item.id)),
                        &Row::new(crate::i18n::t("Open in browser"))
                            .icon(Ico::Globe)
                            .trailing(Trailing::Chevron),
                    )
                    .clicked()
                {
                    crate::launch::open_page(item.url.as_str());
                }
                if kit::row(
                    ui,
                    egui::Id::unique(("progress-phone-props", item.id)),
                    &Row::new(crate::i18n::tc("menu", "Properties"))
                        .icon(Ico::Info)
                        .trailing(Trailing::Chevron),
                )
                .clicked()
                {
                    action = Action::Properties;
                }
                action
            },
            16.0 + 48.0 + 16.0,
            |ui, foot| {
                let bw = (foot.width() - 32.0 - 8.0) / 2.0;
                let x0 = kit::start_x(foot, 16.0);
                let dir = if winui::rtl() { -1.0 } else { 1.0 };
                let cancel = kit::button(
                    ui,
                    kit::from_start(x0, foot.min.y + 16.0, bw, 48.0),
                    egui::Id::unique(("progress-phone-cancel", item.id)),
                    crate::i18n::t("Cancel"),
                    kit::Style::Outlined,
                    true,
                    false,
                )
                .clicked();
                let pause = kit::button(
                    ui,
                    kit::from_start(x0 + dir * (bw + 8.0), foot.min.y + 16.0, bw, 48.0),
                    egui::Id::unique(("progress-phone-pause", item.id)),
                    crate::i18n::t(pause_label),
                    // Resume starts the download again: green; Pause tonal.
                    if resumes {
                        kit::Style::Go
                    } else {
                        kit::Style::Tonal
                    },
                    kind != ButtonKind::Disabled,
                    false,
                )
                .clicked();
                (cancel, pause)
            },
        );
        let (cancel, pause) = out.footer;
        if out.back {
            Action::Close
        } else if cancel {
            Action::Cancel
        } else if pause {
            kit::haptic();
            pause_action(running, live, item.endless())
        } else {
            out.body
        }
    }

    /// Classic 3-D tabs over a raised page frame (spec "Tab strip"); with a tray, the "hide to
    /// the notification area" button at the row's end. True when that button is pressed.
    fn tabs(&mut self, ui: &mut Ui, o: Pos2) -> bool {
        // The shared tab strip (the torrent tabs' too): one look in both themes, one Tab stop with
        // the arrows, sized to the translated labels. It had two of its own (classic 3-D in dark).
        let tabs: Vec<(Tab, &str)> = [
            // i18n: tab title: how the download is going
            (Tab::Status, crate::i18n::mark("Download status")),
            // i18n: tab title: the tool that limits the download speed
            (Tab::Limiter, crate::i18n::mark("Speed Limiter")),
            // i18n: tab title: what happens when the download finishes
            (Tab::Completion, crate::i18n::mark("Options on completion")),
        ]
        .into_iter()
        .filter(|t| !self.hidden_tabs.contains(&t.0))
        .collect();
        let p = ui.painter().clone();
        let english: Vec<&str> = tabs.iter().map(|t| t.1).collect();
        // The hide button sits here where the system draws the title bar (Linux, macOS; on
        // Windows it's in ours); the tabs end before it (long translations shorten first).
        let tab_button = self.tray && !cfg!(windows);
        let right = if tab_button { 500.0 } else { 525.0 };
        let light: Vec<winui::LightTab> = winui::tab_row(&p, &english, 20.0, right, 2.0, 8.0)
            .into_iter()
            .zip(tabs.iter())
            .map(|((x0, x1, _), (_, label))| winui::LightTab {
                label,
                sel: (x0 - 2.0, x1 + 2.0),
                unsel: (x0, x1),
            })
            .collect();
        let current = tabs.iter().position(|t| t.0 == self.tab).unwrap_or(0);
        let drop = self.status_drop();
        // The page: x 18..529, y 28..(171 + drop) (tabs_light's pane starts 20 px under its top).
        if let Some(i) =
            winui::tabs_light(ui, o, r(o, 18.0, 8.0, 514.0, 165.0 + drop), &light, current)
            && tabs[i].0 != self.tab
        {
            self.tab = tabs[i].0;
        }
        self.tab_row_menu(ui, r(o, 18.0, 6.0, 514.0, 22.0));
        // MDM's (#63): IDM puts this in its title bar, which here is the system's own (it takes
        // no buttons of ours), so it sits at the tab row's end, over the page's corner.
        tab_button
            && winui::to_tray_button(
                ui,
                r(o, 507.0, 6.0, 22.0, 20.0),
                "progress-hide",
                // i18n: tooltip of a button in a download's progress window: hides the window to the notification area (system tray); the download goes on
                crate::i18n::mark("Hide to the notification area"),
            )
            .clicked()
    }

    /// The tab row's right-click menu (#326): "Show hidden tabs" puts back the tabs hidden in
    /// this window, greyed while none is. From the keyboard too, on the focused tab: Shift+F10
    /// or the Menu key.
    fn tab_row_menu(&mut self, ui: &Ui, row: egui::Rect) {
        use crate::chrome::{MenuEntry, MenuKind, PopupResult};
        let ctx = ui.ctx();
        let key = egui::Id::unique(("progress-tab-menu", self.id));
        let by_pointer = ui.input(|i| {
            i.pointer
                .secondary_clicked()
                .then(|| i.pointer.interact_pos())
                .flatten()
                .filter(|p| row.contains(*p))
        });
        let by_keys = || {
            let tab = ctx
                .memory(|m| m.focused())
                .and_then(|f| ctx.read_response(f))
                .map(|r| r.rect)
                .filter(|r| row.contains(r.center()))?;
            ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::SHIFT, egui::Key::F10)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::Menu)
            })
            // Under the tab, from its leading edge (a menu's top-right in right to left).
            .then(|| {
                if winui::rtl() {
                    tab.right_bottom()
                } else {
                    tab.left_bottom()
                }
            })
        };
        if let Some(at) = by_pointer.or_else(by_keys) {
            ctx.data_mut(|d| d.insert_temp(key, at));
        }
        let Some(at) = ctx.data(|d| d.get_temp::<Pos2>(key)) else {
            return;
        };
        let entries = [MenuEntry::Item(
            // i18n: right-click menu of a download window's tab row: bring back the tabs taken off with "Hide tab"
            "&Show hidden tabs",
            (),
            !self.hidden_tabs.is_empty(),
            false,
        )];
        let id = format!("progress-tab-menu-{}", self.id);
        match crate::chrome::popup(ctx, MenuKind::Context, &id, at, &entries, &|_| None) {
            PopupResult::Open | PopupResult::Neighbor(_) => return,
            PopupResult::Chosen(()) => {
                self.show_hidden_tabs();
                ctx.request_repaint();
            }
            PopupResult::Dismissed => {}
        }
        ctx.data_mut(|d| d.remove::<Pos2>(key));
    }

    /// Puts every tab hidden with "Hide tab" back on the strip, in its own place.
    fn show_hidden_tabs(&mut self) {
        self.hidden_tabs.clear();
    }

    /// Takes `tab` off the strip (its "Hide tab" button, #326) and shows Download status, which
    /// has no such button and so always stays.
    fn hide(&mut self, tab: Tab) {
        if tab != Tab::Status && !self.hidden_tabs.contains(&tab) {
            self.hidden_tabs.push(tab);
        }
        self.tab = Tab::Status;
    }

    /// The Speed Limiter tab, live for this download. Returns true when "Hide tab" is pressed.
    fn limiter_page(&mut self, ui: &mut Ui, o: Pos2, item: &Item) -> bool {
        let p = ui.painter().clone();
        if !self.limit_init {
            if let Some(rate) = item.torrent.as_ref().and_then(|t| t.upload_limit) {
                self.up_on = true;
                self.up_kb = (rate / 1024).max(1).to_string();
            }
            if let Some(rate) = item.live.as_ref().and_then(|l| l.dl.speed_limit()) {
                self.limiter = true;
                self.limit_kb = (rate / 1024).max(1).to_string();
            }
            // A remembered limit: the box is ticked (and the limit shows even while stopped).
            if let Some(rate) = item.own_limit {
                self.limiter = true;
                self.limit_kb = (rate / 1024).max(1).to_string();
                self.remember = true;
            }
            self.limit_init = true;
        }
        text(
            &p,
            o.x + 33.0,
            o.y + 51.0,
            crate::i18n::t("Transfer rate"),
            winui::TEXT(),
        );
        let rate = if item.status == Status::Downloading && !item.past_last_byte() {
            model::rate(item.rate())
        } else {
            String::new()
        };
        text(&p, o.x + 136.0, o.y + 51.0, &rate, winui::TEXT());
        let was_on = self.limiter;
        // A torrent's upload limit takes the right half (x 290): the download side's captions
        // stop before it.
        let torrent = item.torrent.is_some();
        winui::checkbox_until(
            ui,
            o + vec2(33.0, 64.0),
            &mut self.limiter,
            "Use Speed Limiter",
            true,
            torrent.then_some(286.0),
        );
        let label = if self.limiter {
            winui::TEXT()
        } else {
            disabled()
        };
        winui::fit(
            ui,
            &p,
            o.x + 33.0,
            o.y + 92.0,
            crate::i18n::t("Maximum download speed:"),
            label,
            // The right half holds a torrent's upload limit, or a file's connections (#2687).
            o.x + if torrent || self.conns.is_some() {
                284.0
            } else {
                525.0
            },
            ("limit-label", self.id),
        );
        let rate_box = winui::edit_right(
            ui,
            r(o, 33.0, 100.0, 77.0, 23.0),
            &mut self.limit_kb,
            self.limiter,
        );
        self.limit_kb.retain(|c| c.is_ascii_digit());
        // A typed rate applies once typed (focus leaves, Enter), not at each digit (typing 100
        // would throttle to 1, then 10 KB/s on the way). A rate a screen reader or UI Automation
        // sets (Set value) applies at once: there is no typing to wait for, and often no focus
        // to leave, so it never applied.
        let typed = rate_box.lost_focus()
            || (rate_box.has_focus() && winui::enter_pressed(ui))
            || winui::value_set_by_assistive(&rate_box);
        // i18n: unit after an input box: kilobytes per second
        text(
            &p,
            o.x + 118.0,
            o.y + 114.0,
            crate::i18n::t("KBytes/sec"),
            label,
        );
        let remembered = self.remember;
        let remember_box = winui::checkbox(ui, o + vec2(33.0, 134.0), &mut self.remember, "", true);
        // Its caption is drawn apart (two lines, below): screen readers get it as its name.
        let name = format!(
            "{} {}",
            crate::i18n::t("Remember Speed Limiter settings for this file"),
            crate::i18n::t("on download stop/resume")
        );
        winui::expose(
            &remember_box,
            egui::Role::CheckBox,
            &name,
            true,
            Some(self.remember),
        );
        // Its caption is two lines drawn below; a click on them ticks it too.
        winui::caption_click(
            ui,
            r(o, 51.0, 127.0, 450.0, 27.0),
            "remember-limit",
            &mut self.remember,
            true,
        );
        // An empty or zero rate isn't "unlimited" while the box is ticked: the limit stays
        // as it was until a rate is typed.
        let kb: u64 = self.limit_kb.parse().unwrap_or(0);
        if (was_on != self.limiter || (self.limiter && typed) || remembered != self.remember)
            && !(self.limiter && kb == 0)
        {
            let limit = self.limiter.then_some(kb * 1024);
            self.pending_limit = Some((limit, self.remember));
        }
        text(
            &p,
            o.x + 51.0,
            o.y + 137.0,
            crate::i18n::t("Remember Speed Limiter settings for this file"),
            winui::TEXT(),
        );
        text(
            &p,
            o.x + 51.0,
            o.y + 150.0,
            crate::i18n::t("on download stop/resume"),
            winui::TEXT(),
        );
        if item.torrent.is_some() {
            self.upload_limit(ui, &p, o);
        } else {
            self.connections_box(ui, &p, o);
        }
        hide_tab(ui, o)
    }

    /// A file's number of connections, right of its speed limit (#2687): changed, it applies at
    /// once while the download runs (fewer close as soon as they have written what they
    /// received, more open within what its server allows), and is kept for this file.
    fn connections_box(&mut self, ui: &mut Ui, p: &egui::Painter, o: Pos2) {
        let Some((now, limit)) = self.conns else {
            return;
        };
        // Follows the download's number (set here, or elsewhere) until the user edits it.
        let focus_id = egui::Id::unique(("progress-conns-focus", self.id));
        let editing = ui.ctx().data(|d| d.get_temp::<bool>(focus_id)) == Some(true);
        if self.conns_seen != Some(now) && !editing {
            self.conns_text = now.to_string();
            self.conns_seen = Some(now);
        }
        // i18n: a download's progress window, Speed Limiter tab: label above the number box of the download's connections, which applies at once while it downloads
        let caption = crate::i18n::t("Number of connections:");
        winui::fit(
            ui,
            p,
            o.x + 290.0,
            o.y + 92.0,
            caption,
            winui::TEXT(),
            o.x + 525.0,
            ("conns-label", self.id),
        );
        let before = self.conns_text.clone();
        let spin = winui::spin_box(
            ui,
            r(o, 290.0, 100.0, 64.0, 23.0),
            &mut self.conns_text,
            1,
            u64::from(limit),
            true,
            &format!("progress-conns-{}", self.id),
        );
        winui::name(&spin, caption);
        // Asked before the context's data is written: asking inside its closure would wait for
        // the lock the closure holds.
        let focused = spin.has_focus();
        ui.ctx().data_mut(|d| d.insert_temp(focus_id, focused));
        // Typed: once typed (focus leaves, Enter), as the speed limit; the arrows (and a value a
        // screen reader sets) at once.
        let typed = spin.lost_focus()
            || (focused && winui::enter_pressed(ui))
            || winui::value_set_by_assistive(&spin)
            || (!focused && self.conns_text != before);
        if typed
            && let Some(n) = wanted_connections(&self.conns_text, limit)
            && n != now
        {
            self.pending_conns = Some(n);
        }
    }

    /// A torrent's own upload limit, right of the download one (#39): kept with the torrent,
    /// so it applies again whenever it runs or shares.
    fn upload_limit(&mut self, ui: &mut Ui, p: &egui::Painter, o: Pos2) {
        let was_on = self.up_on;
        winui::checkbox_until(
            ui,
            o + vec2(290.0, 64.0),
            &mut self.up_on,
            // i18n: a torrent's progress window, Speed Limiter tab: a limit for what this torrent sends to others
            "Limit uploading",
            true,
            Some(525.0),
        );
        let label = if self.up_on {
            winui::TEXT()
        } else {
            disabled()
        };
        winui::fit(
            ui,
            p,
            o.x + 290.0,
            o.y + 92.0,
            // i18n: a torrent's progress window, Speed Limiter tab: label above the upload speed box
            crate::i18n::t("Maximum upload speed:"),
            label,
            o.x + 525.0,
            ("upload-label", self.id),
        );
        let rate_box = winui::edit_right(
            ui,
            r(o, 290.0, 100.0, 77.0, 23.0),
            &mut self.up_kb,
            self.up_on,
        );
        self.up_kb.retain(|c| c.is_ascii_digit());
        let typed = rate_box.lost_focus()
            || (rate_box.has_focus() && winui::enter_pressed(ui))
            || winui::value_set_by_assistive(&rate_box);
        text(
            p,
            o.x + 375.0,
            o.y + 114.0,
            crate::i18n::t("KBytes/sec"),
            label,
        );
        let kb: u64 = self.up_kb.parse().unwrap_or(0);
        if (was_on != self.up_on || (self.up_on && typed)) && !(self.up_on && kb == 0) {
            self.pending_upload = Some(self.up_on.then_some(kb * 1024));
        }
    }

    /// Options on completion → "Show download complete dialog" for this file.
    pub fn shows_complete(&self) -> bool {
        self.show_complete
    }

    /// Options on completion's other settings, when they apply (the complete dialog is off).
    pub fn when_done(&self) -> Option<crate::queue::WhenDone> {
        (!self.show_complete).then(|| crate::queue::WhenDone {
            hang_up: self.hang_up,
            exit: self.exit,
            turn_off: self
                .turn_off_on
                .then(|| crate::queue::TurnOff::ALL[self.turn_off]),
            force: self.turn_off_on && self.force,
        })
    }

    /// Returns true when "Hide tab" is pressed.
    fn completion_page(&mut self, ui: &mut Ui, o: Pos2, item: &Item) -> bool {
        let p = ui.painter().clone();
        // The label as wide as its language makes it (half the row at most), then the path to
        // the row's end, shortened in the middle so the file's name stays in sight (#62).
        let (left, right) = (o.x + 33.0, o.x + 33.0 + 474.0);
        let label = winui::fit(
            ui,
            &p,
            left,
            o.y + 45.0,
            crate::i18n::t("Save To:"),
            winui::TEXT(),
            left + 237.0,
            "save-to-label",
        );
        // From the label's width: its rect is mirrored in a right-to-left interface.
        let at = (left + label.width() + 6.0).max(o.x + 90.0);
        crate::fileicons::paint_at(
            ui,
            &p,
            crate::fileicons::Kind::File(&item.file_name),
            egui::pos2(at, o.y + 33.0),
            16.0,
        );
        // Selected and copied (D2527).
        winui::select_fit_middle(
            ui,
            at + crate::fileicons::INDENT,
            o.y + 45.0,
            &display_path(&item.dest),
            winui::TEXT(),
            right,
            "save-to-path",
        );
        self.texts.keep(ui, "save-to-path");
        winui::checkbox(
            ui,
            o + vec2(33.0, 55.0),
            &mut self.show_complete,
            "Show download complete dialog",
            true,
        );
        winui::etched_h(&p, o.x + 33.0, o.y + 74.0, 474.0);
        text(
            &p,
            o.x + 33.0,
            o.y + 89.0,
            crate::i18n::t(
                "These settings are unavailable when \"Show download complete dialog\" is turned on",
            ),
            winui::TEXT(),
        );
        // Used when the complete dialog is off (it asks what to do itself).
        let on = !self.show_complete;
        // Dial-up is hung up through Windows' rasdial; macOS and Linux have no such command.
        let hang_up = winui::checkbox(
            ui,
            o + vec2(33.0, 96.0),
            &mut self.hang_up,
            "Hang up modem when done",
            on && cfg!(windows),
        );
        winui::why_disabled(hang_up, on && !cfg!(windows), NO_DIAL_UP);
        winui::checkbox(
            ui,
            o + vec2(33.0, 114.0),
            &mut self.exit,
            "Exit Mister Download Manager when done",
            on,
        );
        winui::checkbox_until(
            ui,
            o + vec2(33.0, 132.0),
            &mut self.turn_off_on,
            "Turn off computer when done",
            on,
            Some(o.x + 267.0),
        );
        winui::checkbox(
            ui,
            o + vec2(52.0, 148.0),
            &mut self.force,
            "Force processes to terminate",
            on && self.turn_off_on,
        );
        if let Some(i) = winui::combo_light(
            ui,
            r(o, 267.0, 134.0, 119.0, 21.0),
            &crate::queue::TurnOff::LABELS,
            self.turn_off,
            on && self.turn_off_on,
            "progress-turn-off",
        ) {
            self.turn_off = i;
        }
        hide_tab(ui, o)
    }
}

/// "Hide tab" anchored at the bottom-right corner of the tab pane (`135 + RENAME_DROP`).
fn hide_tab(ui: &mut Ui, o: Pos2) -> bool {
    // A longer translation ("Registerkarte ausblenden") widens it to the left, into the free
    // room right of the Remember caption (which ends before x 300).
    let rc = winui::button_rect_for(
        ui.painter(),
        r(o, 401.0, 135.0 + RENAME_DROP, 96.0, 21.0),
        "Hide tab",
        190.0,
    );
    winui::button(ui, rc, "Hide tab", ButtonKind::Normal, false, None).clicked()
}

/// Right end for text on the tab page (its frame is x 18..529).
const PAGE_TEXT_RIGHT: f32 = 520.0;

impl Progress {
    // The rows sit 7 px inside the page's frame at the top and at the bottom, one distance apart
    // ([`ROW`]).
    fn status_page(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        item: &Item,
        snap: Option<&Snapshot>,
        frac: Option<f64>,
    ) {
        let p = &ui.painter().clone();
        // Long values are cut with "..." at the page edge and shown whole on hover.
        let fit = |ui: &Ui, key: &str, x: f32, base: f32, s: &str, color| {
            let (rect, cut) =
                winui::text_fit(p, o.x + x, o.y + base, s, color, o.x + PAGE_TEXT_RIGHT);
            winui::copyable(ui, rect, key, s, cut);
        };

        // Each row as a node of its own, named by its caption and carrying its value (#1406):
        // the page paints them, and painted text is invisible to a reader on its own. The whole
        // value is said, even where the row itself shows it cut with "..." ([fit] draws the cut
        // one). A focusable label, as the help windows' blocks are (#1407): read with Tab, or
        // from the reader's own review keys, without touching the copy menu the value keeps
        // (Sense::focusable_noninteractive senses no clicks).
        let spoken = |ui: &Ui, label: &str, base: f32, value: &str| {
            let name = spoken_name(crate::i18n::t(label), value);
            let rc = winui::rect(egui::Rect::from_min_max(
                egui::pos2(o.x + 33.0, o.y + base - 12.0),
                egui::pos2(o.x + PAGE_TEXT_RIGHT, o.y + base + 4.0),
            ));
            let resp = ui.interact(
                rc,
                egui::Id::unique(("status-row", item.id, label)),
                egui::Sense::focusable_noninteractive(),
            );
            winui::expose(&resp, egui::Role::Label, &name, true, None);
        };
        // The address, the status and why a helper downloads it can be selected and copied
        // (D2527); the figures that change as it runs keep their whole-value Copy. Each a
        // read-only text box to a screen reader, named (`name`) and saying its value: no
        // `spoken` row of its own, which Tab would reach a second time.
        let select = |ui: &mut Ui, key: &str, x: f32, base: f32, s: &str, color, ltr: bool| {
            let name = match key {
                "url" => Some(crate::i18n::t("Address")),
                "helper" => None,
                label => Some(crate::i18n::t(label)),
            };
            winui::select_fit_named(
                ui,
                o.x + x,
                o.y + base,
                s,
                color,
                o.x + PAGE_TEXT_RIGHT,
                ltr,
                name,
                (key, item.id),
            );
        };
        // Their carets and selections, forgotten with the window.
        self.texts.keep(ui, ("url", item.id));
        select(
            ui,
            "url",
            33.0,
            row(0),
            // A video's stream, not its page (#795).
            item.file_address().as_str(),
            winui::TEXT(),
            true,
        );
        let (figures, explained) = self.figures(item, snap, frac, false);
        // Where each row sits on the page: its baseline and its value's column.
        const AT: [(f32, f32); 6] = [
            (row(1), 102.0),
            (row(2), 135.0),
            (row(3), 135.0),
            (row(4), 135.0),
            (row(5), 135.0),
            (row(6), 135.0),
        ];
        let rows: Vec<(&str, f32, f32, String)> = figures
            .into_iter()
            .zip(AT)
            .map(|((label, value), (base, vx))| (label, base, vx, value))
            .collect();
        // A value starts 6 px after its label at the least (a long translation); the rows that share
        // the column at 135 (all but Status) keep sharing one.
        let after = |label: &str| 33.0 + winui::text_width(p, crate::i18n::t(label)).ceil() + 6.0;
        let column = rows
            .iter()
            .filter(|r| r.2 == 135.0)
            .map(|r| after(r.0))
            .fold(135.0, f32::max);
        for (label, base, vx, value) in rows {
            // A site's page instead of the file (#701): its sizes and times say nothing, the
            // reason takes their rows.
            if explained && label != "Status" {
                continue;
            }
            let vx = if vx == 135.0 {
                column
            } else {
                vx.max(after(label))
            };
            text(
                p,
                o.x + 33.0,
                o.y + base,
                crate::i18n::t(label),
                winui::TEXT(),
            );
            // Light mode shows the status value in pure blue (light-dialogs.md).
            let vc = if label == "Status" {
                crate::theme::colors().status_value
            } else {
                winui::TEXT()
            };
            if label == "Status" {
                self.texts.keep(ui, (label, item.id));
                select(ui, label, vx, base, &value, vc, false);
                // A video before its first byte: turning beside what it does, so a wait reads
                // as work under way.
                if item.video_start().is_some() {
                    let after = vx + winui::text_width(p, &value).ceil() + 12.0;
                    let at = egui::Rect::from_center_size(
                        egui::pos2(o.x + after.min(PAGE_TEXT_RIGHT - 6.0), o.y + base - 4.0),
                        egui::vec2(10.0, 10.0),
                    );
                    crate::torrentdlg::spinner(ui, winui::rect(at).center(), 5.0);
                }
            } else {
                fit(ui, label, vx, base, &value, vc);
                spoken(ui, label, base, &value);
            }
        }
        if explained {
            // Above the Server row: a longer reason is cut there, whole on hover.
            winui::paragraph_until(
                ui,
                p,
                o.x + 33.0,
                o.y + row(2),
                &crate::i18n::sentence_start(item.error.as_deref().unwrap_or_default()),
                winui::TEXT(),
                o.x + PAGE_TEXT_RIGHT,
                o.y + row(7) - 12.0,
                16.0,
            );
        }
        // Where its server is (#140): a file download's, and a video's whose streams MDM's engine
        // downloads (#769; a torrent or a gallery has no single server of MDM's own). As the
        // running download sees it, else as its last run did.
        let seen = snap
            .and_then(|s| s.server.as_ref())
            .map(crate::whereis::Seen::from)
            .or_else(|| item.server.clone());
        // A video yt-dlp downloads itself (#769): why, in that row.
        if let Some(why) = item.video_helper() {
            // It says what it is ("yt-dlp downloads it itself: ..."): no name of its own.
            self.texts.keep(ui, ("helper", item.id));
            select(
                ui,
                "helper",
                33.0,
                row(7),
                &helper_line(&why),
                winui::TEXT(),
                false,
            );
        } else if item.torrent.is_none()
            && item.gallery.is_none()
            && (item.video.is_none() || seen.is_some())
        {
            // i18n: label before where a download's server is (its country and round trip)
            let label = crate::i18n::t("Server");
            text(p, o.x + 33.0, o.y + row(7), label, winui::TEXT());
            crate::whereis::line(
                ui,
                o.x + column.max(33.0 + winui::text_width(p, label).ceil() + 6.0),
                o.y + row(7),
                o.x + PAGE_TEXT_RIGHT,
                seen.as_ref(),
                &format!("progress-{}", item.id),
            );
        }
        self.rename_row(ui, p, o, column, item);
    }

    /// The status page's figures (its Status, File size, Downloaded, Transfer rate, Time left and
    /// Resume capability rows: label and value), for the desktop's page and the phone's sheet;
    /// and whether a failure's explanation takes the place of all but Status.
    fn figures(
        &self,
        item: &Item,
        snap: Option<&Snapshot>,
        frac: Option<f64>,
        phone: bool,
    ) -> (Vec<(&'static str, String)>, bool) {
        // The desktop's window writes sizes and speeds with three decimals and IDM's
        // "( 75.66 % )"; a phone writes them as its list does ("40.00 MB", "30.27 MB · 75.7 %",
        // "487 KB/s", "1 h 6 min"; #2481, #2466).
        let size3 = if phone { model::size } else { size3 };
        let web_page = item.got_web_page();
        // A failure that takes a paragraph to explain: the reason under "Error", in the rows of
        // the sizes and times, which say nothing then (a site's page, #701; an answer far smaller
        // than the browser's file, #1460; a video's failed merge, what stays for Resume).
        let explained = web_page || item.got_other_answer() || item.merge_failed();
        // A video before its first byte: nothing measured yet, so no 0 to show for it.
        let starting = item.video_start().is_some();
        let status = match item.status {
            // A live stream being recorded or saved shows no progress of its own: said first.
            _ if let Some(live) = live_status(item.live_state()) => live.to_owned(),
            // A torrent reading and checking its files says so, not "Receiving data" (#39).
            _ if let Some(checking) = item.torrent_checking() => checking,
            // After the last byte: the file checked, a video's streams joined (#736), as the
            // list says, not "Connecting...".
            _ if let Some(finishing) = item.finishing(false) => finishing,
            // A torrent its debrid service is downloading (#44).
            Status::Downloading if item.at_service().is_some() => {
                item.at_service().unwrap_or_default()
            }
            // A video before its first byte: what it does (its page read, its streams chosen),
            // not "Connecting..." over figures that all say 0 (`Item::video_start`).
            Status::Downloading if let Some(starting) = item.video_start() => starting.to_owned(),
            Status::Downloading => {
                // A video (yt-dlp) has no engine connections: data arriving is the sign.
                let receiving = snap.is_some_and(|s| {
                    s.connections
                        .iter()
                        .any(|c| matches!(c.status, ConnStatus::Receiving))
                }) || ((item.video.is_some() || item.torrent.is_some())
                    && item.rate() > 0.0);
                // Every byte in and none on its way (#736): the last of it written out, the
                // file named; nothing is connecting.
                let completing = item.torrent.is_none()
                    && snap.is_some_and(|s| {
                        s.state == mdm_engine::download::State::Completing
                            || (s.size.is_some_and(|t| t > 0 && s.downloaded >= t)
                                && !s
                                    .connections
                                    .iter()
                                    .any(|c| matches!(c.status, ConnStatus::Connecting)))
                    });
                // Nothing arriving and the first connection failed and tries again (#2546,
                // #2730): why, rather than "Connecting..." until the download ends.
                let retrying = snap
                    .filter(|_| !receiving && !completing)
                    .and_then(|s| s.connections.first())
                    .filter(|c| matches!(c.status, ConnStatus::Retrying(_)))
                    .map(|c| conn_status(&c.status));
                if let Some(retrying) = retrying {
                    retrying
                } else if completing {
                    // i18n: a download's status: every byte is in, the file is being written out and given its name
                    crate::i18n::t("Finishing...").to_owned()
                } else if receiving {
                    crate::i18n::t("Receiving data...").to_owned()
                } else {
                    crate::i18n::t("Connecting...").to_owned()
                }
            }
            // A finished torrent being shared says so, as its row in the list does (#2800).
            Status::Complete if let Some(sharing) = item.sharing.text() => sharing,
            // i18n: a download's status (state it is in, not a command): finished
            Status::Complete => crate::i18n::t("Complete").to_owned(),
            // i18n: a download's status (state it is in, not a command): stopped for now
            Status::Stopped => crate::i18n::t("Paused").to_owned(),
            // i18n: a download's status (state it is in, not a command): waiting in a queue
            Status::Queued => crate::i18n::t("Waiting").to_owned(),
            // Failed for a reason that may pass, and about to start again by itself (#2694).
            Status::Error if let Some(retrying) = item.retry_text(std::time::Instant::now()) => {
                retrying
            }
            // The site's page instead of the file (#701): why, and what to do, under it.
            Status::Error if explained => crate::i18n::t("Error").to_owned(),
            Status::Error => crate::i18n::fmt(
                // i18n: a download's status: it failed, with the reason
                crate::i18n::t("Error: {error}"),
                &[(
                    "error",
                    // i18n: the reason a download failed is not known
                    item.error.as_deref().unwrap_or(crate::i18n::t("unknown")),
                )],
            ),
        };
        let rows = vec![
            // i18n: noun: label before the download's state
            (crate::i18n::mark("Status"), status),
            (
                crate::i18n::mark("File size"),
                item.size.map_or(String::new(), size3),
            ),
            (
                // i18n: label before the amount received so far
                crate::i18n::mark("Downloaded"),
                match frac {
                    _ if starting && item.downloaded == 0 => String::new(),
                    // No size: only how much has come, no 0 % that never moves.
                    None => size3(item.downloaded),
                    // A phone: its share without IDM's parentheses, two decimals under 10 %
                    // ("14.70 MB · 0.98 %", #2466).
                    Some(frac) if phone => format!(
                        "{} · {}",
                        crate::i18n::isolate(&size3(item.downloaded)),
                        crate::i18n::percent(frac, if frac < 0.1 { 2 } else { 1 })
                    ),
                    Some(frac) if crate::i18n::code() == "en" => {
                        format!("{} ( {:.2} % )", size3(item.downloaded), frac * 100.0) // not translated: English path (IDM's spacing)
                    }
                    Some(frac) => {
                        share_in_brackets(&size3(item.downloaded), &crate::i18n::percent(frac, 2))
                    }
                },
            ),
            (
                crate::i18n::mark("Transfer rate"),
                // Every byte in (#736): nothing comes in while the file is checked or joined.
                if item.status == Status::Downloading && !item.past_last_byte() && !starting {
                    // The limit holding it back beside the speed (#1191). A phone writes the
                    // speed as its list and notifications do ("487 KB/s").
                    let rate = if phone {
                        model::phone_speed(item.rate())
                    } else {
                        model::rate(item.rate())
                    };
                    match self.limit {
                        Some(limit) => limit.after(&rate),
                        None => rate,
                    }
                } else {
                    String::new()
                },
            ),
            (
                crate::i18n::mark("Time left"),
                // A phone writes it short ("1 h 6 min", #2466).
                if phone {
                    item.seconds_left().map_or(String::new(), model::phone_time)
                } else {
                    item.time_left()
                },
            ),
            (
                // i18n: label: whether the server lets a stopped download continue (Yes / No)
                crate::i18n::mark("Resume capability"),
                match item.resumable {
                    Some(true) => crate::i18n::t("Yes"),
                    Some(false) => crate::i18n::t("No"),
                    None => "",
                }
                .to_owned(),
            ),
        ];
        (rows, explained)
    }

    fn rename_row(&mut self, ui: &mut Ui, p: &egui::Painter, o: Pos2, column: f32, item: &Item) {
        // Right below the last row there is: a torrent and a gallery have no Server row.
        let no_server =
            (item.torrent.is_some() || item.gallery.is_some()) && item.video_helper().is_none();
        let base = row(if no_server { 7 } else { 8 });
        let top = base - 13.0;
        // i18n: noun: label before the deferred new file or folder name in the progress window
        let rename_label = crate::i18n::t("Rename");
        // i18n: verb: button that saves the deferred rename in the progress window
        let confirm_key = crate::i18n::mark("Confirm");
        // i18n: status shown in green beside the Rename box once the new name is saved
        let saved_text = crate::i18n::t("Saved");

        text(p, o.x + 33.0, o.y + base, rename_label, winui::TEXT());

        let saved_w = winui::text_width(p, saved_text).ceil().max(38.0);
        let btn_w = (winui::text_width(p, crate::i18n::t(confirm_key)) + 20.0)
            .ceil()
            .max(52.0);
        let saved_x = PAGE_TEXT_RIGHT - saved_w;
        let btn_x = saved_x - 8.0 - btn_w;
        let edit_x = column.max(33.0 + winui::text_width(p, rename_label).ceil() + 6.0);
        let edit_w = (btn_x - 6.0 - edit_x).max(100.0);

        let disabled_reason = (item.status != Status::Complete)
            .then_some(self.rename_disabled_reason)
            .flatten();
        let enabled = item.status != Status::Complete && disabled_reason.is_none();
        let edit_rc = r(o, edit_x, top, edit_w, 21.0);
        let edit_resp = winui::edit(ui, edit_rc, &mut self.rename_text, enabled, false);
        if edit_resp.changed() {
            self.on_rename_text_changed(std::time::Instant::now());
            if let Some(wait) = self.poll_rename_autosave(std::time::Instant::now()) {
                ui.ctx()
                    .request_repaint_after(wait + std::time::Duration::from_millis(15));
            }
        }

        let validated =
            crate::deferred_rename::validate_name(&self.rename_text).and_then(|n| match &n {
                Some(name) if crate::deferred_rename::too_long_for(item, name) => {
                    Err(crate::deferred_rename::RenameError::TooLongForFolder)
                }
                _ => Ok(n),
            });
        let error_reason = if enabled {
            validated.as_ref().err().copied().map(rename_error_message)
        } else {
            None
        };
        if error_reason.is_some() {
            winui::error_frame(p, edit_rc);
        }
        // A name too long for the folder is never saved by the idle auto-save either.
        if validated.is_err() {
            self.rename_edited_at = None;
        }

        let dirty = match &validated {
            Ok(norm) => *norm != self.rename_saved,
            Err(_) => false,
        };
        let can_confirm = enabled
            && validated.is_ok()
            && (dirty || (!self.rename_text.trim().is_empty() && !self.rename_show_saved));
        let btn_kind = if can_confirm {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        };
        let btn_resp = winui::button(
            ui,
            r(o, btn_x, top, btn_w, 21.0),
            confirm_key,
            btn_kind,
            false,
            None,
        );
        let clicked = btn_resp.clicked();
        let enter = edit_resp.has_focus() && winui::take_key(ui, egui::Key::Enter);
        let assistive = winui::value_set_by_assistive(&edit_resp);

        if let Some(reason_key) = error_reason.or(disabled_reason) {
            let why = crate::i18n::t(reason_key);
            ui.interact(
                edit_rc,
                egui::Id::unique(("progress-rename-reason", self.id)),
                egui::Sense::hover(),
            )
            .on_hover_text(why);
            edit_resp
                .clone()
                .on_hover_text(why)
                .on_disabled_hover_text(why);
            btn_resp.on_hover_text(why);
            if error_reason.is_some() && edit_resp.has_focus() {
                egui::Tooltip::for_widget(&edit_resp).show(|ui| {
                    ui.label(why);
                });
            }
        }

        if enabled
            && (clicked || enter || assistive)
            && let Ok(norm) = validated
            && (dirty || norm.is_some())
        {
            self.commit_rename(norm);
        }

        if enabled && self.rename_show_saved {
            text(p, o.x + saved_x, o.y + base, saved_text, winui::SUCCESS());
        }
    }
}

fn rename_error_message(err: crate::deferred_rename::RenameError) -> &'static str {
    use crate::deferred_rename::RenameError;
    match err {
        // i18n: reason shown on the Rename box when the entered name ends with a period
        RenameError::TrailingDot => crate::i18n::mark("A file name cannot end with a dot"),
        // i18n: reason shown on the Rename box when the entered name exceeds the length limit
        RenameError::TooLong => crate::i18n::mark("The name is too long"),
        // i18n: reason shown on the Rename box when the entered name is too long for the download's folder (the system's limit, counting the temporary files saved beside the file while it downloads)
        RenameError::TooLongForFolder => crate::i18n::mark("The name is too long for this folder"),
        // i18n: reason shown on the Rename box when the entered name has a forbidden character
        RenameError::InvalidChar => {
            crate::i18n::mark("This character is not allowed in a file name")
        }
        // i18n: reason shown on the Rename box when the entered name is a reserved device name on Windows (CON, NUL, COM1…)
        RenameError::ReservedDevice => crate::i18n::mark("This name is reserved by Windows"),
    }
}

/// How much lower a torrent's details sit than a download's (and how much taller its window
/// is): its tab strip, where the connections caption is, would touch the buttons above.
fn torrent_drop(item: &Item) -> f32 {
    if item.torrent.is_some() { 6.0 } else { 0.0 }
}

impl Progress {
    /// A torrent's details: a tab strip where the connections caption is, the piece map in
    /// the segment bar, and the tab's table below.
    fn torrent_details(&mut self, ui: &mut Ui, p: &egui::Painter, o: Pos2, item: &Item) {
        // Its run's; finished and still shared (no Run), the session's, the General tab's share
        // ratio included; out of the session (finished and not shared, or stopped), what its
        // kept files say (#2800): its files can be ticked there too.
        let d = crate::torrents::window_details(item, self.host.as_ref(), &self.kept, ui.ctx());
        let tabs = [
            // i18n: tab title: the torrent's files
            (TTab::Files, crate::i18n::mark("Files")),
            // i18n: tab title: the other computers sharing the torrent
            (TTab::Peers, crate::i18n::mark("Peers")),
            // i18n: tab title: the servers that list the peers
            (TTab::Trackers, crate::i18n::mark("Trackers")),
            // i18n: tab title: the parts the torrent is made of
            (TTab::Pieces, crate::i18n::mark("Pieces")),
            // i18n: tab title: general information
            (TTab::General, crate::i18n::mark("General")),
        ];
        // The usual tab control (the Scheduler's and Options' look): tabs sized to their
        // labels from the leading edge, the page under them holding the piece map and the
        // table.
        let english: Vec<&str> = tabs.iter().map(|t| t.1).collect();
        let light: Vec<winui::LightTab> = winui::tab_row(p, &english, 16.0, 530.0, 2.0, 8.0)
            .into_iter()
            .zip(tabs.iter())
            .map(|((x0, x1, _), (_, label))| winui::LightTab {
                label,
                sel: (x0 - 2.0, x1 + 2.0),
                unsel: (x0, x1),
            })
            .collect();
        let current = tabs.iter().position(|t| t.0 == self.ttab).unwrap_or(0);
        if let Some(i) = winui::tabs_light(ui, o, r(o, 14.0, 226.0, 521.0, 180.0), &light, current)
        {
            self.ttab = tabs[i].0;
        }
        let pieces = d.as_ref().map(|d| d.pieces.as_slice()).unwrap_or(&[]);
        piece_bar(p, o, pieces);
        let Some(d) = &d else {
            table(ui, p, o, "t-none", &[(25.0, "")], &[], &[], false, None);
            text(
                p,
                o.x + 25.0,
                o.y + 312.0,
                crate::i18n::t("Shown while the torrent is downloading."),
                winui::TEXT(),
            );
            return;
        };
        match self.ttab {
            TTab::Files => {
                // The tree Torrent → Files... and Add torrent draw (#2677): Ctrl / Shift picks
                // rows, Space ticks or unticks them all, the right-click menu gives them a
                // priority; the last file chosen stays chosen (a torrent of nothing).
                if let Some(spec) = item.torrent.as_ref() {
                    let list = r(o, 17.0, 273.0, 513.0, table_body_height(6) + 28.0);
                    if let Some(change) = self.files_tab.show(ui, list, self.id, &d.files, spec) {
                        self.pending_choose = Some(Action::Files(change));
                    }
                }
            }
            TTab::Peers => {
                // Its web seeds (#2155) after the peers: a row's index stays its peer's.
                let rows: Vec<Vec<String>> = d
                    .peers
                    .iter()
                    .map(|q| {
                        vec![
                            q.addr.clone(),
                            q.client.clone().unwrap_or_default(),
                            crate::torrents::encrypted_text(q.encrypted).to_owned(),
                            model::size(q.fetched),
                            model::size(q.uploaded),
                        ]
                    })
                    .chain(d.web_seeds.iter().map(|w| {
                        vec![
                            w.url.clone(),
                            crate::torrents::web_seed_text(w).to_owned(),
                            String::new(),
                            model::size(w.fetched),
                            String::new(),
                        ]
                    }))
                    .collect();
                let (_, chosen) = table_menu(
                    ui,
                    p,
                    o,
                    "t-peers",
                    &[
                        // i18n: column title: the web address (URL)
                        (25.0, crate::i18n::mark("Address")),
                        // i18n: column title: the peer's torrent program
                        (170.0, crate::i18n::mark("Client")),
                        // i18n: column title (narrow): whether the connection to the peer is encrypted (#2654); its cells say Yes or nothing
                        (300.0, crate::i18n::mark("Encrypted")),
                        // i18n: column title: how much came from the peer
                        (375.0, crate::i18n::mark("Received")),
                        // i18n: column title: how much went to the peer
                        (450.0, crate::i18n::mark("Sent")),
                    ],
                    &[165.0, 295.0, 370.0, 445.0],
                    &rows,
                    false,
                    None,
                    6,
                    &[
                        // i18n: a torrent's Peers tab, right-click menu: opens a window to type peers' addresses to connect to
                        (crate::i18n::mark("Add &peers..."), false),
                        // i18n: a torrent's Peers tab, right-click menu: never connect to this peer's address again (any torrent)
                        (crate::i18n::mark("&Ban this peer"), true),
                    ],
                );
                self.pending_peer = match chosen {
                    Some((_, 0)) => Some(Action::AddPeers),
                    Some((Some(row), 1)) => d.peers.get(row).map(|q| Action::Ban(q.addr.clone())),
                    _ => self.pending_peer.take(),
                };
            }
            TTab::Trackers => {
                let rows: Vec<Vec<String>> = if d.trackers.is_empty() {
                    vec![vec![
                        crate::i18n::t("None: peers come from the DHT and other peers").into(),
                    ]]
                } else {
                    d.trackers.iter().map(|t| vec![t.clone()]).collect()
                };
                // i18n: column title: a server that lists the peers
                let head = [(25.0, crate::i18n::mark("Tracker"))];
                let (_, chosen) = table_menu(
                    ui,
                    p,
                    o,
                    "t-trackers",
                    &head,
                    &[],
                    &rows,
                    false,
                    None,
                    6,
                    &[
                        // i18n: a torrent's Trackers tab, right-click menu: opens the Add trackers window
                        (crate::i18n::mark("&Add trackers..."), false),
                        // i18n: a torrent's Trackers tab, right-click menu: change this tracker's address
                        (crate::i18n::mark("&Edit tracker..."), true),
                        // i18n: a torrent's Trackers tab, right-click menu: take this tracker away from the torrent
                        (crate::i18n::mark("&Remove tracker"), true),
                    ],
                );
                // The row "None: ..." (no tracker) is no tracker to edit.
                let tracker = |row: Option<usize>| row.and_then(|r| d.trackers.get(r)).cloned();
                self.pending_peer = match chosen {
                    Some((_, 0)) => Some(Action::AddTrackers),
                    Some((row, 1)) => tracker(row).map(Action::EditTracker),
                    Some((row, 2)) => tracker(row).map(Action::RemoveTracker),
                    _ => self.pending_peer.take(),
                };
            }
            TTab::Pieces => {
                let have = pieces.iter().filter(|b| **b).count();
                let head = crate::i18n::fmt(
                    // i18n: {have} and {total} = numbers of pieces; {size} = one piece's size
                    crate::i18n::t("{have} of {total} pieces ({size} each)"),
                    &[
                        ("have", &crate::i18n::integer(have as u64)),
                        ("total", &crate::i18n::integer(pieces.len() as u64)),
                        ("size", &model::size(u64::from(d.piece_length))),
                    ],
                );
                table(
                    ui,
                    p,
                    o,
                    "t-pieces",
                    &[(25.0, head.as_str())],
                    &[],
                    &[],
                    false,
                    None,
                );
                piece_legend(p, o);
                piece_grid(p, o, pieces);
            }
            TTab::General => {
                let st = d.stats.as_ref();
                let have = pieces.iter().filter(|b| **b).count();
                // What it sent in all its runs (#39; librqbit counts only this one), against what
                // it has: the same after a pause or a restart.
                let spec = item.torrent.as_ref();
                let sent = spec.map_or(0, |t| t.uploaded);
                let done = st.map_or(item.downloaded, |s| s.done);
                let ratio = crate::torrents::share_ratio_text(sent, done);
                let shared = spec.map_or(0, |t| t.seeded_secs);
                let hash = item
                    .torrent
                    .as_ref()
                    .map_or(String::new(), |t| t.hash.clone());
                let folder = item
                    .torrent
                    .as_ref()
                    .map_or(String::new(), |t| t.folder.display().to_string());
                let t = |s: &str| crate::i18n::t(s).to_owned();
                let rows = vec![
                    // i18n: the torrent's identifier
                    vec![t("Info hash"), hash],
                    vec![
                        t("Pieces"),
                        crate::i18n::fmt(
                            // i18n: {have} and {total} = numbers of pieces; {size} = one piece's size
                            crate::i18n::t("{have} of {total} ({size} each)"),
                            &[
                                ("have", &crate::i18n::integer(have as u64)),
                                ("total", &crate::i18n::integer(pieces.len() as u64)),
                                ("size", &model::size(u64::from(d.piece_length))),
                            ],
                        ),
                    ],
                    // The seeds sharing stops at (discussion #2746) are these.
                    vec![
                        // i18n: a torrent's General tab: how many others have the whole torrent and share it (seeds), as the trackers and peers report
                        t("Other seeds"),
                        st.map_or(String::new(), |s| {
                            crate::i18n::integer(u64::from(s.other_seeds))
                        }),
                    ],
                    vec![
                        t("Peers"),
                        st.map_or(String::new(), |s| {
                            crate::i18n::fmt(
                                // i18n: {live} = peers connected now; {known} = peers heard of
                                crate::i18n::t("{live} connected, {known} known"),
                                &[
                                    ("live", &crate::i18n::integer(s.peers_live as u64)),
                                    ("known", &crate::i18n::integer(s.peers_seen as u64)),
                                ],
                            )
                        }),
                    ],
                    // What it sends now: a finished torrent's sharing shows here (#2800).
                    vec![
                        t("Upload speed"),
                        st.map_or(String::new(), |s| model::rate(s.up_speed)),
                    ],
                    vec![
                        // i18n: how much was sent to other peers
                        t("Sent"),
                        model::size(sent),
                    ],
                    // i18n: sent divided by received
                    vec![t("Share ratio"), ratio],
                    vec![
                        // i18n: a torrent's General tab: how long it has been shared once finished, in all
                        t("Shared for"),
                        model::time(shared as f64),
                    ],
                    // i18n: label before the folder the torrent is saved in
                    vec![t("Saved in"), folder],
                    vec![
                        // i18n: noun: sharing the torrent with others after it is downloaded
                        t("Sharing"),
                        self.sharing.clone(),
                    ],
                ];
                table(
                    ui,
                    p,
                    o,
                    "t-general",
                    &[
                        (25.0, crate::i18n::mark("Property")),
                        (130.0, crate::i18n::mark("Value")),
                    ],
                    &[125.0],
                    &rows,
                    false,
                    None,
                );
            }
        }
    }
}

/// The segment bar as a piece map: a column is filled when the pieces under it are there.
fn piece_bar(p: &egui::Painter, o: Pos2, pieces: &[bool]) {
    let mut strip = Strip::new(p, o);
    let cols = strip.cols;
    let have = |c: usize| {
        if pieces.is_empty() {
            return false;
        }
        let a = c * pieces.len() / cols;
        let b = ((c + 1) * pieces.len() / cols).max(a + 1).min(pieces.len());
        pieces[a..b].iter().all(|x| *x)
    };
    // Runs of columns whose pieces are there, each one box a row.
    let mut c = 0usize;
    while c < cols {
        let from = c;
        while c < cols && have(c) {
            c += 1;
        }
        if c > from {
            strip.run(from, c - 1, Part::Done);
        }
        c += 1;
    }
    strip.paint(p);
}

/// The Pieces tab's key, at the header's right: have / some / missing.
fn piece_legend(p: &egui::Painter, o: Pos2) {
    let (done, partial, missing) = piece_colors();
    let mut x = o.x + 505.0;
    for (c, label) in [
        // i18n: legend: pieces not downloaded yet
        (missing, crate::i18n::mark("Missing")),
        // i18n: legend: pieces partly downloaded
        (partial, crate::i18n::mark("Some")),
        // i18n: legend: pieces downloaded
        (done, crate::i18n::mark("Have")),
    ] {
        let label = crate::i18n::t(label);
        x -= winui::text_width(p, label);
        text(p, x, o.y + 290.0, label, winui::TEXT());
        x -= 10.0;
        p.rect_filled(
            winui::rect(egui::Rect::from_min_size(
                egui::pos2(x, o.y + 282.0),
                egui::vec2(7.0, 7.0),
            )),
            1.0,
            c,
        );
        x -= 14.0;
    }
}

/// Pieces there, partly there (a square standing for several), missing.
fn piece_colors() -> (Color32, Color32, Color32) {
    let c = crate::theme::colors();
    (c.piece, c.piece_partial, c.piece_missing)
}

/// The Pieces tab: one square per piece (or per group of pieces when there are many).
fn piece_grid(p: &egui::Painter, o: Pos2, pieces: &[bool]) {
    if pieces.is_empty() {
        return;
    }
    let (left, top, w, h) = (o.x + 22.0, o.y + 302.0, 498.0, 94.0);
    let cols = (w / 7.0) as usize;
    let rows = (h / 7.0) as usize;
    let cells = (cols * rows).min(pieces.len());
    let (done, partial, missing) = piece_colors();
    for k in 0..cells {
        let a = k * pieces.len() / cells;
        let b = ((k + 1) * pieces.len() / cells)
            .max(a + 1)
            .min(pieces.len());
        let got = pieces[a..b].iter().filter(|x| **x).count();
        let c = if got == b - a {
            done
        } else if got > 0 {
            partial
        } else {
            missing
        };
        let (x, y) = (
            left + (k % cols) as f32 * 7.0,
            top + (k / cols) as f32 * 7.0,
        );
        p.rect_filled(
            winui::rect(egui::Rect::from_min_size(
                egui::pos2(x, y),
                egui::vec2(6.0, 6.0),
            )),
            1.0,
            c,
        );
    }
}

/// The Files tab's table of a torrent's files, ticked or not: the progress window's (`shown`: 6
/// rows) and the Files window's (torrentfiles.rs, taller). The row whose box was clicked.
/// Zip preview's table of a ZIP's files (#1775, zippreview.rs), ticked or not: each one's name
/// (its path in the archive), its packed size, its size and when it was last changed. The row
/// whose box was clicked.
pub(crate) fn zip_table(
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    id: &str,
    rows: &[Vec<String>],
    checks: &[bool],
    shown: usize,
) -> Option<usize> {
    table_sized(
        ui,
        p,
        o,
        id,
        &[
            // i18n: Zip preview's column: the file's name (its path inside the ZIP)
            (25.0, crate::i18n::mark("File Name")),
            // i18n: Zip preview's column: the file's size as packed (compressed) inside the ZIP
            (225.0, crate::i18n::mark("Packed")),
            (295.0, crate::i18n::mark("Size")),
            // i18n: Zip preview's column: when the file was last changed, as the ZIP says
            (365.0, crate::i18n::mark("Modified")),
        ],
        &[220.0, 290.0, 360.0],
        rows,
        true,
        Some(checks),
        shown,
    )
}

/// The height of a [`table_sized`] of `shown` rows' body (the progress window's 6: 100 px).
pub(crate) fn table_body_height(shown: usize) -> f32 {
    17.0 * shown as f32 - 2.0
}

/// A table in the connections table's frame: headers at x, column lines at `seps`, rows of
/// text cut to their column (whole on hover), scrolled by the wheel. `checks`: a check box
/// before each row's icon, ticked or not (the Files tab); the row whose box was clicked.
#[allow(clippy::too_many_arguments)]
fn table(
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    id: &str,
    heads: &[(f32, &str)],
    seps: &[f32],
    rows: &[Vec<String>],
    icons: bool,
    checks: Option<&[bool]>,
) -> Option<usize> {
    table_sized(ui, p, o, id, heads, seps, rows, icons, checks, 6)
}

/// A table cell's display text: file names and paths in column 0 are isolated as left-to-right
/// runs so leading or trailing punctuation such as `_CON.txt` isn't reordered in right-to-left
/// layouts (#2197).
fn table_cell_text(icons: bool, col: usize, cell: &str) -> std::borrow::Cow<'_, str> {
    if icons && col == 0 {
        std::borrow::Cow::Owned(crate::i18n::ltr(cell))
    } else {
        std::borrow::Cow::Borrowed(cell)
    }
}

/// [`table`] showing `shown` rows: it grows down from the same top.
#[allow(clippy::too_many_arguments)]
fn table_sized(
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    id: &str,
    heads: &[(f32, &str)],
    seps: &[f32],
    rows: &[Vec<String>],
    icons: bool,
    checks: Option<&[bool]>,
    shown: usize,
) -> Option<usize> {
    table_menu(ui, p, o, id, heads, seps, rows, icons, checks, shown, &[]).0
}

/// [`table_sized`] whose right-click menu has `more` after Copy: a label with its mnemonic
/// marked, and whether it acts on a row (greyed under the rows, where the menu opens too). The
/// row clicked (None: under the rows) and the one chosen, by its place in `more`.
#[allow(clippy::too_many_arguments)]
fn table_menu(
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    id: &str,
    heads: &[(f32, &str)],
    seps: &[f32],
    rows: &[Vec<String>],
    icons: bool,
    checks: Option<&[bool]>,
    shown: usize,
    more: &[(&'static str, bool)],
) -> (Option<usize>, Option<(Option<usize>, usize)>) {
    let mut clicked = None;
    let mut chosen = None;
    let body_h = table_body_height(shown);
    let outer = r(o, 17.0, 273.0, 513.0, body_h + 28.0);
    winui::solid(p, outer, winui::FIELD_EDGE());
    fill(
        p,
        o.x + 18.0,
        o.y + 274.0,
        o.x + 528.0,
        o.y + 299.0 + body_h,
        winui::FIELD(),
    );
    // The shared table's header (columns.rs, #3000): its borders resize, a double-click fits a
    // column, the widths are kept under the table's id. `seps` are the dividers as they first
    // are; the last column ends at the scroll bar.
    let titles: Vec<&str> = heads.iter().map(|(_, h)| crate::i18n::t(h)).collect();
    let mut left = 19.0;
    let defaults: Vec<f32> = (0..titles.len())
        .map(|c| {
            let border = seps.get(c).copied().unwrap_or(510.0);
            let w = border + 1.0 - left;
            left = border + 1.0;
            w
        })
        .collect();
    // Where column 0's text starts: after its box and its icon in a table of files.
    let lead0 = if icons {
        6.0 + if checks.is_some() { 17.0 } else { 0.0 } + crate::fileicons::INDENT - 4.0
    } else {
        6.0
    };
    let cols = crate::columns::Table {
        key: id,
        head: Rect::from_min_max(o + vec2(19.0, 275.0), o + vec2(511.0, 299.0)),
        titles: &titles,
        defaults: &defaults,
    }
    .show(ui, |c| {
        let cells: Vec<String> = rows
            .iter()
            .filter_map(|r| r.get(c).map(|t| table_cell_text(icons, c, t).into_owned()))
            .collect();
        let lead = if c == 0 { lead0 } else { 6.0 };
        crate::columns::fit_texts(p, titles[c], lead, cells.iter().map(String::as_str))
    });
    let visible = shown;
    // Per window: each progress window scrolls its own tables.
    let key = egui::Id::unique(("torrent-table", id, ui.ctx().viewport_id()));
    let body = r(o, 19.0, 299.0, 508.0, body_h);
    let first = first_row(ui, key, body, rows.len(), visible);
    let clip = p.with_clip_rect(body);
    // Under the rows (or none): the menu's entries that need no row (Add peers).
    if !more.is_empty() {
        let under: Vec<(&'static str, bool)> = more.iter().map(|(l, row)| (*l, !row)).collect();
        let empty = ui.interact(
            body,
            ui.scope_id().with(("table-under", id)),
            egui::Sense::click(),
        );
        if let Some(k) = winui::copy_menu_with(&empty, "", &under) {
            chosen = Some((None, k));
        }
    }
    for (k, row) in rows.iter().skip(first).take(visible + 1).enumerate() {
        let top = o.y + 299.0 + 17.0 * k as f32;
        for (c, cell) in row.iter().enumerate() {
            let Some(&(x0, x1)) = cols.get(c) else {
                continue;
            };
            let mut x = x0 + 6.0;
            // A table of files (the Files tab): each name after its type's icon, and its
            // check box first when files can be chosen (#39). Only rows wholly shown take a
            // click (the one cut off under the frame doesn't).
            if icons
                && c == 0
                && let Some(&ticked) = checks.and_then(|t| t.get(first + k))
            {
                let mut on = ticked;
                let at = egui::pos2(x - 4.0, top + 2.0);
                if k < visible && winui::row_check(ui, &clip, at, &mut on, cell, (id, first + k)) {
                    clicked = Some(first + k);
                }
                x += 17.0;
            }
            if icons && c == 0 {
                crate::fileicons::paint_at(
                    ui,
                    &clip,
                    crate::fileicons::Kind::File(cell),
                    egui::pos2(x - 4.0, top),
                    16.0,
                );
                x += crate::fileicons::INDENT - 4.0;
            }
            let shown = table_cell_text(icons, c, cell);
            // Cut to its own column.
            let cell_clip = clip.with_clip_rect(
                winui::rect(Rect::from_min_max(pos2(x0, top), pos2(x1, top + 17.0)))
                    .intersect(clip.clip_rect()),
            );
            let (rect, cut) =
                winui::text_fit(&cell_clip, x, top + 12.0, &shown, winui::TEXT(), x1 - 4.0);
            // Cells hold info hashes, folders, trackers, peers: copyable (whole on hover).
            let on: Vec<(&'static str, bool)> = more.iter().map(|(l, _)| (*l, true)).collect();
            let (_, picked) =
                winui::copyable_with(ui, rect.intersect(body), (id, first + k, c), cell, cut, &on);
            if let Some(m) = picked {
                chosen = Some((Some(first + k), m));
            }
        }
    }
    let track = r(o, 511.0, 275.0, 17.0, body_h + 24.0);
    rows_bar(ui, key, track, rows.len(), visible, first);
    (clicked, chosen)
}

/// The first row a table of `rows` rows showing `visible` at once can start at: the last ones
/// fill its body (#1101: 16 connections in 6 rows scroll to the 11th, 32 to the 27th).
fn last_first_row(rows: usize, visible: usize) -> usize {
    rows.saturating_sub(visible)
}

/// The first row a table (`key`, the window's own) shows: where it was left, moved by the wheel
/// over its `body`, never past the last rows. The header stays where it is: only the rows below
/// it scroll.
fn first_row(ui: &Ui, key: egui::Id, body: egui::Rect, rows: usize, visible: usize) -> usize {
    let last = last_first_row(rows, visible);
    let mut first = ui
        .ctx()
        .data(|d| d.get_temp::<usize>(key))
        .unwrap_or(0)
        .min(last);
    if ui.rect_contains_pointer(body) {
        let step = winui::wheel_steps(ui, key, body.height() / visible as f32, visible as f32);
        first = first.saturating_add_signed(step).min(last);
        ui.ctx().data_mut(|d| d.insert_temp(key, first));
    }
    first
}

/// A table's scroll bar over `track` (the main list's, `scrollbar::bar`) when its rows don't
/// all fit: dragged, clicked or its arrows pressed, it moves the table's first row
/// ([`first_row`]).
fn rows_bar(
    ui: &mut Ui,
    key: egui::Id,
    track: egui::Rect,
    rows: usize,
    visible: usize,
    first: usize,
) {
    if rows <= visible {
        return;
    }
    let mut pos = first as f32;
    if crate::scrollbar::bar(
        ui,
        key.with("bar"),
        track,
        true,
        rows as f32,
        visible as f32,
        1.0,
        &mut pos,
    ) {
        let first = (pos.round().max(0.0) as usize).min(last_first_row(rows, visible));
        ui.ctx().data_mut(|d| d.insert_temp(key, first));
    }
}

/// How much wider than IDM's the connections table's number column is drawn (#1101): its
/// numbers (`widest`, the widest one's width) have 13 px before the column's line, its title
/// (`title`'s width) 20 px: the shared header (columns.rs) starts a title 6 px into its column
/// and cuts it 4 px before the column's line, so a long one ("ลำดับที่" in Thai) widens the column
/// instead of ending in "..." (#3005 started it at the list's edge to the same end). The columns
/// after it move over by the rest. 0 when both fit (one and two digits in the classic look).
fn number_column_extra(widest: f32, title: f32) -> f32 {
    (widest - 13.0).max(title - 20.0).max(0.0).ceil().min(60.0)
}

/// How far the check or the merge after the last byte has come (#736), when it is under way
/// and that is known.
fn finishing_fraction(snap: Option<&Snapshot>) -> Option<f64> {
    use mdm_engine::download::State;
    let s = snap.filter(|s| matches!(s.state, State::Verifying | State::Merging))?;
    s.finishing.map(|f| f.clamp(0.0, 1.0))
}

/// The columns a segment fills in the segment bar, from its start marker's right (`marker`
/// columns wide) to its end's left, `total` bytes across `width` columns: a finished segment
/// reaches the next one's marker, so a finished download leaves no gap (#736). None when it fills
/// none.
fn segment_columns(
    start: u64,
    done: f64,
    total: u64,
    width: usize,
    marker: usize,
) -> Option<(usize, usize)> {
    let col = |v: f64| (v / total as f64 * width as f64).floor() as usize;
    let first = col(start as f64) + marker;
    let end = col((start as f64 + done).min(total as f64)).min(width);
    (end > first).then(|| (first, end - 1))
}

/// The custom-drawn segment bar (spec "Segment bar"): a gradient, each connection's start marked
/// in red; `segments`: each one's start and bytes done, as drawn ([`Glide`]).
fn segment_bar(p: &egui::Painter, o: Pos2, item: &Item, segments: &[(u64, f64)]) {
    let mut strip = Strip::new(p, o);
    let (x0, y0) = (o.x + 17.0, o.y + 249.0);
    for (x, y) in [
        (x0, y0),
        (x0 + 512.0, y0),
        (x0, y0 + 14.0),
        (x0 + 512.0, y0 + 14.0),
    ] {
        px(p, x, y, crate::theme::colors().segment_corner);
    }
    if let Some(total) = item.size.filter(|t| *t > 0) {
        let (cols, marker) = (strip.cols, strip.marker());
        for &(start, done) in segments {
            if let Some((a, b)) = segment_columns(start, done, total, cols, marker) {
                strip.run(a, b, Part::Done);
            }
            let at = (start as f64 / total as f64 * cols as f64).floor() as usize;
            strip.run(at, at + marker - 1, Part::Start);
        }
    }
    strip.paint(p);
}

/// What the Pause button does (`pause_button` says it): resume a stopped download, keep an
/// endless stream (#1780, its only way to be kept), else pause (a live recording is saved by
/// the app's `halt`).
fn pause_action(running: bool, live: Option<mdm_tools::video::LiveState>, endless: bool) -> Action {
    if !running {
        Action::Resume
    } else if endless && live.is_none() {
        Action::Keep
    } else {
        Action::Pause
    }
}

/// The Pause button's label and kind: a live stream being recorded is stopped and saved (still
/// `Action::Pause`, the app's `halt` saves it), and while it is saved the button waits. An
/// endless stream (`Item::endless`, #1780) is stopped and kept (`Action::Keep`): only by this
/// button, its other stops keep nothing.
pub(crate) fn pause_button(
    status: Status,
    live: Option<mdm_tools::video::LiveState>,
    endless: bool,
) -> (&'static str, ButtonKind) {
    use mdm_tools::video::LiveState;
    match live {
        // i18n: button in a live stream's progress window: stop recording it and keep what was recorded as a video file
        Some(LiveState::Recording) => (crate::i18n::mark("Stop and save"), ButtonKind::Normal),
        Some(LiveState::Saving) => (crate::i18n::mark("Stop and save"), ButtonKind::Disabled),
        None if endless && status == Status::Downloading => {
            // i18n: button in the progress window of a download that never ends by itself (an internet radio, a camera feed: no size, can't be resumed): stop it and keep what has arrived as the finished file
            (crate::i18n::mark("Stop and keep"), ButtonKind::Normal)
        }
        None => match status {
            // i18n: verb: pause the download
            Status::Downloading => (crate::i18n::mark("Pause"), ButtonKind::Normal),
            // i18n: verb: continue the download
            Status::Stopped | Status::Error => (crate::i18n::mark("Resume"), ButtonKind::Normal),
            _ => (crate::i18n::mark("Pause"), ButtonKind::Disabled),
        },
    }
}

/// The labels the Pause button can show for one download, its width the widest's: "Stop and
/// save" only in a live stream's window, "Stop and keep" only in an endless stream's (#1780), so
/// no other's buttons move.
pub(crate) fn pause_labels(live_stream: bool, endless: bool) -> &'static [&'static str] {
    match (live_stream, endless) {
        (true, false) => &["Pause", "Resume", "Stop and save"],
        (false, true) => &["Pause", "Resume", "Stop and keep"],
        (true, true) => &["Pause", "Resume", "Stop and save", "Stop and keep"],
        (false, false) => &["Pause", "Resume"],
    }
}

/// A live stream's status (yt-dlp says no progress as it records): being saved, or recording;
/// before what any other download's says ("Receiving data...", "Connecting...").
fn live_status(live: Option<mdm_tools::video::LiveState>) -> Option<&'static str> {
    use mdm_tools::video::LiveState;
    match live? {
        // i18n: a live stream's status: stopped, and what was recorded being made into the video file kept
        LiveState::Saving => Some(crate::i18n::t("Saving...")),
        // i18n: a live stream's status: yt-dlp records it (it shows no progress, only the size so far)
        LiveState::Recording => Some(crate::i18n::t("Recording...")),
    }
}

/// Why yt-dlp downloads a video itself rather than MDM's engine (#769), as one short line.
fn helper_line(why: &mdm_tools::streams::Helper) -> String {
    use mdm_tools::streams::Helper;
    match why {
        // i18n: progress window, a video's line: MDM's own downloader can't take a live broadcast, so the helper program yt-dlp records it
        Helper::Live => crate::i18n::t("yt-dlp downloads it itself: a live stream").to_owned(),
        Helper::Pieces(_) => {
            // i18n: progress window, a video's line: a stream sent in many small pieces of a rare kind (Adobe HDS, Smooth Streaming), which the helper program yt-dlp downloads itself
            crate::i18n::t("yt-dlp downloads it itself: a stream in pieces").to_owned()
        }
        Helper::Protocol(protocol) => crate::i18n::fmt(
            // i18n: progress window, a video's line: {protocol} = a streaming protocol's short name (rtmp, rtsp, mms); MDM's own downloader doesn't speak it, so the helper program yt-dlp downloads it
            crate::i18n::t("yt-dlp downloads it itself: {protocol}"),
            &[("protocol", &protocol.to_ascii_uppercase())],
        ),
        Helper::Protected => {
            // i18n: progress window, a video's line: the stream is copy-protected (DRM), left to the helper program yt-dlp, which refuses it
            crate::i18n::t("yt-dlp downloads it itself: protected (DRM)").to_owned()
        }
        // i18n: progress window, a video's line: the helper program yt-dlp gave no address MDM's own downloader could use
        Helper::NoAddress => crate::i18n::t("yt-dlp downloads it itself").to_owned(),
        Helper::Refused(_) => {
            // i18n: progress window, a video's line: the video site's bot check refused MDM's own downloader (and its browser-like connection), so the helper program yt-dlp downloads the video itself
            crate::i18n::t("yt-dlp downloads it itself: the site refused MDM's connection")
                .to_owned()
        }
    }
}

/// The connections table's background: the theme's `progress.connections`, or a list's.
fn connections_bg() -> Color32 {
    let own = crate::theme::colors().connections;
    if own.a() > 0 { own } else { winui::FIELD() }
}

/// What a connection is doing, in words: the connections table's Info. `mirror`: the host of
/// the mirror it fetches from (#1693), None for the download's own address.
fn conn_info(status: &ConnStatus, mirror: Option<&str>) -> String {
    match (status, mirror) {
        (ConnStatus::Connecting, Some(host)) => crate::i18n::fmt(
            // i18n: a connection's state: connecting to one of the download's mirrors (another server with the same file); {host} is its name
            crate::i18n::t("Connecting to mirror {host}..."),
            &[("host", &crate::i18n::ltr(host))],
        ),
        (ConnStatus::Receiving, Some(host)) => crate::i18n::fmt(
            // i18n: a connection's state: receiving data from one of the download's mirrors (another server with the same file); {host} is its name
            crate::i18n::t("Receiving data from mirror {host}..."),
            &[("host", &crate::i18n::ltr(host))],
        ),
        _ => conn_status(status),
    }
}

/// The number of connections typed in the Speed Limiter tab (#2687), if it is one from 1 to
/// `limit`.
fn wanted_connections(typed: &str, limit: u32) -> Option<u32> {
    typed
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|n| (1..=limit).contains(n))
}

/// What a connection is doing, in words, wherever it fetches from.
fn conn_status(status: &ConnStatus) -> String {
    match status {
        ConnStatus::Connecting => crate::i18n::t("Connecting...").to_owned(),
        ConnStatus::Receiving => crate::i18n::t("Receiving data...").to_owned(),
        ConnStatus::Retrying(e) => crate::i18n::fmt(
            // i18n: a connection's state: it failed and tries again, with the reason
            crate::i18n::t("Retrying: {error}"),
            &[("error", &crate::errors::describe(e))],
        ),
        ConnStatus::Finished => String::new(),
        ConnStatus::Failed(e) => crate::i18n::fmt(
            crate::i18n::t("Error: {error}"),
            &[("error", &crate::errors::describe(e))],
        ),
        ConnStatus::Retired { host, cap } => crate::i18n::fmt(
            // i18n: a connection closed because the server allows only that many
            &crate::i18n::tn(
                u64::from(*cap),
                "{host} allows {n} connection",
                "{host} allows {n} connections",
            ),
            &[("host", &crate::i18n::ltr(host))],
        ),
        // i18n: a connection closed because the user lowered the download's number of connections while it ran (what it received is kept)
        ConnStatus::Closed { wanted } => crate::i18n::tn(
            u64::from(*wanted),
            "Closed: {n} connection wanted",
            "Closed: {n} connections wanted",
        ),
    }
}

/// The connections table (spec "Connections table"): N. · Downloaded · Info.
fn connections(ui: &mut Ui, p: &egui::Painter, o: Pos2, snap: Option<&Snapshot>) {
    let outer = r(o, 17.0, 273.0, 513.0, 128.0);
    winui::solid(p, outer, winui::FIELD_EDGE());
    fill(
        p,
        o.x + 18.0,
        o.y + 274.0,
        o.x + 528.0,
        o.y + 399.0,
        // A list's background, or the theme's own for this table (Luna's greyish mauve).
        connections_bg(),
    );
    // Listed by connection number, like IDM (the engine reports them in arrival order).
    let mut conns: Vec<_> = snap
        .map(|s| s.connections.iter().collect())
        .unwrap_or_default();
    conns.sort_by_key(|c| c.id);
    // i18n: column title: connection number (abbreviation of Number)
    let number = crate::i18n::t("N.");
    // The number column is as wide as its widest number and its title (#1101: with 16
    // connections, 10 to 16 were cut to "..."); the other columns move over.
    let widest = conns
        .iter()
        .map(|c| winui::text_width(p, &(c.id + 1).to_string()))
        .fold(0.0, f32::max);
    let dx = number_column_extra(widest, winui::text_width(p, number));
    let titles = [
        number,
        // i18n: column title: bytes this connection received
        crate::i18n::t("Downloaded"),
        // i18n: column title: what the connection is doing
        crate::i18n::t("Info"),
    ];
    let infos: Vec<String> = conns
        .iter()
        .map(|c| {
            // A connection to one of its mirrors (#1693) says which.
            let mirror = c
                .mirror
                .and_then(|i| snap.and_then(|s| s.mirrors.get(i)))
                .map(mdm_engine::MirrorView::place);
            conn_info(&c.status, mirror.as_deref())
        })
        .collect();
    // The shared table's header (columns.rs, #3000), the scroll bar after it.
    let cols = crate::columns::Table {
        key: "progress-connections",
        head: Rect::from_min_max(o + vec2(19.0, 275.0), o + vec2(511.0, 299.0)),
        titles: &titles,
        defaults: &[30.0 + dx, 100.0, 362.0 - dx],
    }
    .show(ui, |c| {
        let cells: Vec<String> = match c {
            0 => conns.iter().map(|c| (c.id + 1).to_string()).collect(),
            1 => conns.iter().map(|c| size3(c.downloaded)).collect(),
            _ => infos.clone(),
        };
        // The number ends 15 px short of its border.
        let lead = if c == 0 { 15.0 } else { 6.0 };
        crate::columns::fit_texts(p, titles[c], lead, cells.iter().map(String::as_str))
    });
    let [(n0, n1), (d0, _), (i0, i1)] = [cols[0], cols[1], cols[2]];
    let key = egui::Id::unique(("conn-scroll", ui.ctx().viewport_id()));
    let visible = 6usize;
    let body = r(o, 19.0, 299.0, 492.0, 100.0);
    let first = first_row(ui, key, body, conns.len(), visible);
    let clip = p.with_clip_rect(body);
    for (k, c) in conns.iter().skip(first).take(visible + 1).enumerate() {
        let top = o.y + 299.0 + 17.0 * k as f32;
        // Each cut to its own column.
        let cell = |a: f32, b: f32| {
            clip.with_clip_rect(
                winui::rect(Rect::from_min_max(pos2(a, top), pos2(b, top + 17.0)))
                    .intersect(clip.clip_rect()),
            )
        };
        // Its room starts at the list's edge, not 6 px into it as a window's text does.
        winui::text_right_within(
            &cell(n0, n1),
            n1 - 15.0,
            top + 12.0,
            &(c.id + 1).to_string(),
            winui::TEXT(),
            n0 + 2.0,
        );
        text(
            &cell(d0, cols[1].1),
            d0 + 7.0,
            top + 12.0,
            &size3(c.downloaded),
            winui::TEXT(),
        );
        let info = &infos[first + k];
        // The Info column ends at the scrollbar.
        let (rect, cut) = winui::text_fit(
            &cell(i0, i1),
            i0 + 6.0,
            top + 12.0,
            info,
            winui::TEXT(),
            i1.min(o.x + 510.0) - 3.0,
        );
        if cut {
            winui::full_on_hover(ui, rect.intersect(body), ("conn", c.id), info);
        }
    }
    // The shared scroll bar, the main list's.
    rows_bar(
        ui,
        key,
        r(o, 511.0, 275.0, 17.0, 124.0),
        conns.len(),
        visible,
        first,
    );
}

/// A status row's name for a screen reader: its caption, then its whole value, with every `&`
/// doubled. [`winui::expose`] reads a single `&` as a keyboard mnemonic and drops it — right for a
/// button's own label, and wrong here, where the row draws its caption and its value as they are:
/// an address with a query string (`?seed=1406&rate=24K`) has to be read whole, and a file name
/// with one too (#1406, the review's fix: `expose` turns `&&` back into one `&`).
fn spoken_name(caption: &str, value: &str) -> String {
    let name = if value.is_empty() {
        caption.to_owned()
    } else {
        format!("{caption}: {value}")
    };
    name.replace('&', "&&")
}

/// The amount received with its share, in a language other than English: plain brackets around
/// the share as the language writes it, "10,808 MB (%4,66)" (#2594). English keeps IDM's
/// "( 4.66 % )": the spaces inside were IDM's English layout, not a rule of the other languages.
fn share_in_brackets(size: &str, share: &str) -> String {
    format!("{size} ({share})")
}

#[cfg(test)]
mod tests {
    /// #2759: a window opens with its details as they were last left; pressing Show / Hide
    /// details says what it switched to, once.
    #[test]
    fn details_open_as_they_were_last_left() {
        let mut p = super::Progress::new(1, true);
        assert!(p.details, "shown when nothing was kept");
        assert_eq!(p.take_details_toggled(), None);
        let mut p = super::Progress::new(1, true).details_from(false);
        assert!(!p.details);
        p.details = !p.details;
        p.details_toggled = Some(p.details);
        assert_eq!(p.take_details_toggled(), Some(true));
        assert_eq!(p.take_details_toggled(), None);
    }

    use super::*;

    /// #1693: a connection to a mirror says which, while it connects and receives; any other
    /// state reads as it always did.
    #[test]
    fn a_connection_to_a_mirror_says_which() {
        let on = |s: &ConnStatus| conn_info(s, Some("mirror.test:8080"));
        assert!(on(&ConnStatus::Receiving).contains("mirror.test:8080"));
        assert!(on(&ConnStatus::Connecting).contains("mirror.test:8080"));
        assert_eq!(on(&ConnStatus::Finished), "");
        assert_eq!(
            conn_info(&ConnStatus::Receiving, None),
            crate::i18n::t("Receiving data...")
        );
    }

    /// #2687: a connection closed because the number was lowered says so, with the number; the
    /// Speed Limiter tab's box takes a number from 1 to the limit and nothing else.
    #[test]
    fn a_lowered_number_of_connections_reads_and_applies() {
        assert_eq!(
            conn_info(&ConnStatus::Closed { wanted: 2 }, None),
            "Closed: 2 connections wanted"
        );
        assert_eq!(
            conn_info(&ConnStatus::Closed { wanted: 1 }, Some("mirror.test")),
            "Closed: 1 connection wanted"
        );
        assert_eq!(wanted_connections("2", 32), Some(2));
        assert_eq!(wanted_connections(" 32 ", 32), Some(32));
        assert_eq!(wanted_connections("33", 32), None);
        assert_eq!(wanted_connections("0", 32), None);
        assert_eq!(wanted_connections("", 32), None);
        assert_eq!(wanted_connections("100", 128), Some(100));
    }

    /// The name a row is said with: caption, then value, and the value's own `&` doubled so that
    /// `winui::expose` (which reads `&&` as one `&`) says the address whole.
    #[test]
    fn a_row_with_a_query_string_is_said_whole() {
        assert_eq!(
            spoken_name(
                "Address",
                "http://127.0.0.1:8099/gen/2G/a.bin?seed=1406&rate=24K&Expires=7"
            ),
            "Address: http://127.0.0.1:8099/gen/2G/a.bin?seed=1406&&rate=24K&&Expires=7"
        );
        // A file name with one, in any row's value (and the caption as it is drawn: no `&` there).
        assert_eq!(
            spoken_name("File size", "2.000 GB & more"),
            "File size: 2.000 GB && more"
        );
    }

    #[test]
    fn a_row_without_a_value_is_its_caption_alone() {
        assert_eq!(spoken_name("Time left", ""), "Time left");
    }

    /// A live stream being recorded: its Pause button stops and saves it; while it is saved
    /// the button waits; every other download's is Pause or Resume as before. Only a live
    /// stream's window lays the button out for "Stop and save".
    #[test]
    fn a_recording_live_streams_pause_button_stops_and_saves_it() {
        use mdm_tools::video::LiveState;
        let label = |status, live| pause_button(status, live, false).0;
        let enabled = |status, live| pause_button(status, live, false).1 != ButtonKind::Disabled;
        let recording = Some(LiveState::Recording);
        let saving = Some(LiveState::Saving);
        assert_eq!(label(Status::Downloading, recording), "Stop and save");
        assert!(enabled(Status::Downloading, recording));
        assert_eq!(label(Status::Downloading, saving), "Stop and save");
        assert!(!enabled(Status::Downloading, saving));
        assert_eq!(label(Status::Downloading, None), "Pause");
        assert!(enabled(Status::Downloading, None));
        for status in [Status::Stopped, Status::Error] {
            assert_eq!(label(status, None), "Resume");
            assert!(enabled(status, None));
        }
        for status in [Status::Queued, Status::Complete] {
            assert_eq!(label(status, None), "Pause");
            assert!(!enabled(status, None));
        }
        for status in [
            Status::Downloading,
            Status::Stopped,
            Status::Error,
            Status::Queued,
        ] {
            for live in [None, recording, saving] {
                assert!(pause_labels(true, false).contains(&label(status, live)));
            }
            assert!(pause_labels(false, false).contains(&label(status, None)));
        }
        assert!(!pause_labels(false, false).contains(&"Stop and save"));
    }

    /// An endless stream (#1780) running: its Pause button stops and keeps it; stopped (by
    /// Cancel) it resumes as any other; only its window lays the button out for "Stop and keep".
    #[test]
    fn an_endless_streams_pause_button_stops_and_keeps_it() {
        let label = |status| pause_button(status, None, true).0;
        assert_eq!(label(Status::Downloading), "Stop and keep");
        assert!(pause_button(Status::Downloading, None, true).1 == ButtonKind::Normal);
        for status in [Status::Stopped, Status::Error] {
            assert_eq!(label(status), "Resume");
        }
        for status in [Status::Queued, Status::Complete] {
            assert_eq!(label(status), "Pause");
            assert!(pause_button(status, None, true).1 == ButtonKind::Disabled);
        }
        for status in [
            Status::Downloading,
            Status::Stopped,
            Status::Error,
            Status::Queued,
            Status::Complete,
        ] {
            assert!(pause_labels(false, true).contains(&label(status)));
            assert!(pause_labels(true, true).contains(&label(status)));
        }
        assert!(!pause_labels(false, false).contains(&"Stop and keep"));
        assert!(!pause_labels(true, false).contains(&"Stop and keep"));
    }

    /// The button keeps only an endless stream it shows "Stop and keep" for (the app's
    /// `keep_by_hand`); every other running download pauses (a recording saves), a stopped one
    /// resumes.
    #[test]
    fn only_an_endless_streams_button_keeps_it() {
        use mdm_tools::video::LiveState;
        assert!(matches!(pause_action(true, None, true), Action::Keep));
        assert!(matches!(pause_action(true, None, false), Action::Pause));
        let recording = Some(LiveState::Recording);
        assert!(matches!(
            pause_action(true, recording, false),
            Action::Pause
        ));
        for endless in [false, true] {
            assert!(matches!(pause_action(false, None, endless), Action::Resume));
        }
    }

    /// A live stream's status says it is saved, else that it records, before anything else
    /// would ("Receiving data...", "Connecting..."); any other download has none of its own.
    #[test]
    fn a_live_stream_says_it_is_saved_or_recorded_first() {
        use mdm_tools::video::LiveState;
        assert_eq!(live_status(Some(LiveState::Saving)), Some("Saving..."));
        assert_eq!(
            live_status(Some(LiveState::Recording)),
            Some("Recording...")
        );
        assert_eq!(live_status(None), None);
    }

    #[cfg(windows)]
    #[test]
    fn reopening_after_completion_ignores_the_previous_windows_frame_cache() {
        let ctx = egui::Context::default();
        let key = egui::Id::unique(("progress-pos", 7_u64));
        let want: Framed = ([548.0, 472.0], 1000, None);
        ctx.data_mut(|d| d.insert_temp(key.with("framed"), want.clone()));
        let reopened = Progress::new(7, false);
        assert!(
            reopened.needs_frame(&ctx, key, &want),
            "an equal cached size is not evidence that this new window has a frame or HWND"
        );
    }

    #[cfg(windows)]
    #[test]
    fn taskbar_follows_only_a_running_download_with_a_known_size() {
        let mut item = Item::new(
            7,
            "https://example.com/a".parse().unwrap(),
            std::path::PathBuf::from("a"),
            crate::model::Category::General,
        );
        item.size = Some(100);
        item.downloaded = 25;
        item.status = Status::Downloading;
        assert_eq!(taskbar_fraction(&item), Some(0.25));
        for status in [
            Status::Queued,
            Status::Stopped,
            Status::Error,
            Status::Complete,
        ] {
            item.status = status;
            assert_eq!(taskbar_fraction(&item), None, "{status:?}");
        }
        item.status = Status::Downloading;
        item.size = None;
        assert_eq!(taskbar_fraction(&item), None);
        item.size = Some(0);
        assert_eq!(taskbar_fraction(&item), None);
        item.size = Some(100);
        assert_eq!(taskbar_fraction(&item), Some(0.25), "resumed");
    }

    /// #1101: 16 or 32 connections in the table's 6 rows scroll as far as their last; fewer
    /// than fit don't scroll.
    #[test]
    fn a_table_scrolls_to_its_last_rows() {
        assert_eq!(last_first_row(1, 6), 0);
        assert_eq!(last_first_row(6, 6), 0);
        assert_eq!(last_first_row(8, 6), 2);
        assert_eq!(last_first_row(16, 6), 10);
        assert_eq!(last_first_row(32, 6), 26);
        assert_eq!(last_first_row(0, 6), 0);
    }

    /// #1101: the number column keeps IDM's width while its numbers and title fit (one or two
    /// digits, 6 px each in the classic look), and widens by what a wider one needs.
    #[test]
    fn the_number_column_fits_its_widest_number() {
        assert_eq!(number_column_extra(6.0, 11.0), 0.0, "1 to 9, \"N.\"");
        assert_eq!(number_column_extra(12.0, 11.0), 0.0, "10 to 99");
        assert_eq!(number_column_extra(18.0, 11.0), 5.0, "100 to 128");
        assert_eq!(number_column_extra(14.5, 11.0), 2.0, "wider digits");
        assert_eq!(number_column_extra(6.0, 31.0), 11.0, "a longer title");
        assert_eq!(
            number_column_extra(500.0, 11.0),
            60.0,
            "never past the Info column"
        );
    }

    /// The number column's title is whole in the shared header, however long it is in the
    /// language ("N." is "ลำดับที่" in Thai): the column is widened for it (#1101), as it was
    /// before the tables shared one header, which starts each title 6 px into its column
    /// (#3005, which kept that title at the list's edge instead, showed it was cut).
    #[test]
    fn the_number_columns_title_is_whole() {
        // Up to the 60 px the column grows by at most (it never pushes Info away).
        for title in ["N.", "Nr.", "Rhif", "Uimh.", "Number"] {
            let ctx = egui::Context::default();
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 400.0))),
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                let dx = number_column_extra(6.0, winui::text_width(ui.painter(), title));
                crate::columns::Table {
                    key: "t-number-title",
                    head: Rect::from_min_max(pos2(19.0, 275.0), pos2(511.0, 299.0)),
                    titles: &[title, "Downloaded", "Info"],
                    defaults: &[30.0 + dx, 100.0, 362.0 - dx],
                }
                .show(ui, |_| 0.0);
            });
            let shown: Vec<String> = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                    _ => None,
                })
                .collect();
            // Nothing is painted here.
            out.textures_delta.clear();
            assert!(
                shown.iter().any(|t| t == title),
                "{title:?} is cut: {shown:?}"
            );
        }
    }

    /// Other languages put their share in plain brackets, without English's inner spaces
    /// (#2594: Turkish showed "( %4,66 )").
    #[test]
    fn a_translated_share_sits_in_plain_brackets() {
        assert_eq!(share_in_brackets("10,808 MB", "%4,66"), "10,808 MB (%4,66)");
        assert_eq!(share_in_brackets("1,5 MB", "4,66 %"), "1,5 MB (4,66 %)");
    }

    /// A download of unknown size has no percentage in its title (from #384).
    #[test]
    fn the_title_has_a_percentage_only_with_a_size() {
        assert!(!window_title(None, false, "clip.mp4").contains('%'));
        assert!(window_title(Some(0.445), false, "clip.mp4").starts_with("44% "));
    }

    /// A video starting (#2731: its page read, its streams chosen, no byte yet) has no "0%" in
    /// its title, though its size is known from the look-up; once its bytes come, it has.
    #[test]
    fn a_starting_videos_title_has_no_percentage() {
        let title = window_title(Some(0.0), true, "clip.mp4");
        assert!(!title.contains('%'), "{title}");
        assert!(title.contains("clip.mp4"), "{title}");
        assert!(window_title(Some(0.0), false, "clip.mp4").starts_with("0% "));
    }

    #[test]
    fn hide_tab_takes_the_tab_off_the_strip() {
        let mut p = Progress::new(1, true);
        p.tab = Tab::Limiter;
        p.hide(Tab::Limiter);
        assert_eq!(p.tab, Tab::Status, "back on Download status");
        assert_eq!(p.hidden_tabs, [Tab::Limiter], "Speed Limiter off the strip");
        p.hide(Tab::Limiter);
        p.hide(Tab::Status);
        assert_eq!(
            p.hidden_tabs,
            [Tab::Limiter],
            "once each, never Download status"
        );
        p.hide(Tab::Completion);
        assert_eq!(p.hidden_tabs, [Tab::Limiter, Tab::Completion]);
        p.show_tab("limit");
        assert_eq!(p.tab, Tab::Limiter, "asked for, it comes back");
        assert_eq!(p.hidden_tabs, [Tab::Completion], "the other stays hidden");
    }

    #[test]
    fn show_hidden_tabs_brings_them_all_back() {
        let mut p = Progress::new(1, true);
        p.hide(Tab::Limiter);
        p.hide(Tab::Completion);
        p.show_hidden_tabs();
        assert!(p.hidden_tabs.is_empty(), "every tab back on the strip");
        assert_eq!(p.tab, Tab::Status, "the page shown stays as it was");
    }

    #[test]
    fn syncs_saved_rename_autosaves_and_ignores_unconfirmed_typing() {
        let mut item = Item::new(
            7,
            "https://example.com/unknown".parse().unwrap(),
            std::path::PathBuf::from("/tmp/unknown"),
            crate::model::Category::General,
        );
        item.rename_on_complete = Some("ArchivePack".into());

        let mut p = Progress::new(7, true);
        p.sync_rename_from_item(&item);
        assert_eq!(p.rename_text, "ArchivePack");
        assert!(p.rename_show_saved, "saved rename shows Saved");

        let t0 = std::time::Instant::now();
        p.rename_text = "Episode 02".into();
        p.on_rename_text_changed(t0);
        assert!(!p.rename_show_saved, "editing hides Saved until confirmed");
        assert_eq!(
            p.take_confirmed_rename(),
            None,
            "half-typed unconfirmed text before 3s is never promoted"
        );
        assert!(
            p.poll_rename_autosave(t0 + std::time::Duration::from_secs(2))
                .is_some(),
            "still waiting before 3 seconds"
        );
        assert!(
            p.poll_rename_autosave(t0 + std::time::Duration::from_secs(3))
                .is_none(),
            "3 seconds elapsed: auto-saves"
        );
        assert!(p.rename_show_saved, "Saved turns green after 3s idle");
        assert_eq!(p.take_confirmed_rename(), Some(Some("Episode 02".into())));

        p.rename_text = "bad/name".into();
        p.on_rename_text_changed(t0);
        assert_eq!(
            p.poll_rename_autosave(t0 + std::time::Duration::from_secs(5)),
            None
        );
        assert_eq!(p.take_confirmed_rename(), None);
    }

    #[test]
    fn switching_tabs_keeps_window_height_constant() {
        let mut p = Progress::new(1, true);
        assert_eq!(p.status_drop(), RENAME_DROP);
        p.tab = Tab::Limiter;
        assert_eq!(p.status_drop(), RENAME_DROP);
        p.tab = Tab::Completion;
        assert_eq!(p.status_drop(), RENAME_DROP);
    }

    #[test]
    fn file_table_cells_keep_left_to_right_order_in_rtl() {
        fn shown_rtl(text: &str) -> String {
            use unicode_bidi::{BidiInfo, Level};
            let info = BidiInfo::new(text, Some(Level::rtl()));
            let para = &info.paragraphs[0];
            info.reorder_line(para, para.range.clone())
                .chars()
                .filter(|c| !matches!(*c, '\u{2066}'..='\u{2069}'))
                .collect()
        }

        assert_eq!(shown_rtl("_CON.txt"), "CON.txt_");

        let isolated = table_cell_text(true, 0, "_CON.txt");
        assert_eq!(isolated.as_ref(), "\u{2066}_CON.txt\u{2069}");
        assert_eq!(shown_rtl(&isolated), "_CON.txt");

        for case in [
            "_file_.bin",
            "What_ Why_.txt",
            r"Season 1\x_y\f.bin",
            "123_456.txt",
            "(1) name.mkv",
        ] {
            let shown = table_cell_text(true, 0, case);
            assert_eq!(shown_rtl(&shown), case, "{case:?}");
        }

        let arabic = shown_rtl(&table_cell_text(true, 0, "_ملف.txt"));
        assert!(
            arabic.starts_with('_') && arabic.ends_with(".txt"),
            "{arabic:?}"
        );

        let cut = table_cell_text(true, 0, "_CON_long.txt")
            .chars()
            .take(5)
            .collect::<String>()
            + "...";
        assert_eq!(shown_rtl(&cut), "_CON...");

        let size_cell = table_cell_text(true, 1, "1.2 MB");
        assert!(matches!(size_cell, std::borrow::Cow::Borrowed("1.2 MB")));
        let plain_cell = table_cell_text(false, 0, "_CON.txt");
        assert!(matches!(plain_cell, std::borrow::Cow::Borrowed("_CON.txt")));
    }
}

#[cfg(test)]
mod segment_tests {
    use super::*;

    /// A context with the window's own fonts.
    fn lettered() -> egui::Context {
        let ctx = egui::Context::default();
        let mut defs = egui::FontDefinitions::default();
        crate::winui::install_fonts(&mut defs, None);
        ctx.set_fonts(defs);
        ctx
    }

    fn receiving() -> Item {
        let mut item = Item::new(
            7,
            "https://example.com/a.zip".parse().unwrap(),
            std::path::PathBuf::from("a.zip"),
            crate::model::Category::General,
        );
        item.size = Some(5110);
        item.downloaded = 1000;
        item.status = Status::Downloading;
        item.resumable = Some(true);
        item
    }

    /// #3646: the page's rows (the address to Rename) are one distance apart, in the screen's own
    /// pixels, at every display scale.
    #[test]
    fn the_rows_are_evenly_spaced_at_every_scale() {
        for scale in [1.0f32, 1.25, 1.5, 1.75, 2.0, 2.25] {
            let ctx = lettered();
            let item = receiving();
            let mut p = Progress::new(7, true);
            let shapes = crate::pixels::shapes_at(&ctx, scale, |ui| {
                p.status_page(ui, Pos2::ZERO, &item, None, Some(0.2));
            });
            let labels = [
                "Status",
                "File size",
                "Downloaded",
                "Transfer rate",
                "Time left",
                "Resume capability",
                "Server",
                "Rename",
            ];
            let tops: Vec<i32> = labels
                .iter()
                .map(|label| {
                    let at = shapes.iter().find_map(|s| match s {
                        egui::Shape::Text(t) if t.galley.text() == *label => Some(t.pos.y),
                        _ => None,
                    });
                    (at.unwrap_or_else(|| panic!("no {label}")) * scale).round() as i32
                })
                .collect();
            let gaps: Vec<i32> = tops.windows(2).map(|w| w[1] - w[0]).collect();
            assert!(gaps.iter().all(|g| *g == gaps[0]), "{scale}: {gaps:?}");
        }
    }

    /// #3646: the connections bar is drawn in the screen's own pixels: a connection's fill ends
    /// at the pixel its bytes reach, and the shading has a colour for each row of pixels. It runs
    /// from the right in a right-to-left language.
    #[test]
    fn the_connections_bar_uses_every_pixel_of_the_screen() {
        for (scale, rtl) in [1.0f32, 1.25, 1.5, 2.0]
            .into_iter()
            .flat_map(|s| [(s, false), (s, true)])
        {
            let _surface = winui::Surface::enter_if(rtl, 0.0, 548.0);
            let ctx = lettered();
            let item = receiving();
            // One connection from the start, a little past a fifth of the file.
            let done = 1013.0;
            let shapes = crate::pixels::shapes_at(&ctx, scale, |ui| {
                segment_bar(ui.painter(), Pos2::ZERO, &item, &[(0, done)]);
            });
            let drawn = crate::pixels::drawn(&shapes, scale);
            let px = |v: f32| (v * scale).round() as i32;
            let inside = winui::rect(Rect::from_min_max(pos2(18.0, 250.0), pos2(529.0, 263.0)));
            let (top, bottom) = (px(inside.top()), px(inside.bottom()));
            let row = top + (bottom - top) / 2;
            // Its columns from the file's first byte to its last.
            let mut along: Vec<i32> = (px(inside.left())..px(inside.right())).collect();
            if rtl {
                along.reverse();
            }
            let empty = drawn.get(&(along[along.len() - 1], row));
            let end = along.iter().position(|x| drawn.get(&(*x, row)) == empty);
            let reach = (done / 5110.0 * along.len() as f64).floor() as usize;
            assert_eq!(end, Some(reach), "{scale}, rtl {rtl}: where the fill ends");
            // The shading down a filled column: as many steps as rows of pixels.
            let filled = along[reach - 1];
            let column: Vec<Color32> = (top..bottom).map(|y| drawn[&(filled, y)]).collect();
            let doubled = column.windows(2).filter(|w| w[0] == w[1]).count();
            assert_eq!(doubled, 0, "{scale}: rows drawn twice in {column:?}");
        }
    }

    /// #736: two finished halves fill every column up to the next one's start, and the last one
    /// to the bar's end: no gap at 100 %.
    #[test]
    fn finished_segments_leave_no_gap() {
        let (total, width) = (1000, 511);
        assert_eq!(segment_columns(0, 500.0, total, width, 1), Some((1, 254)));
        // The second one's start column is 255 (drawn red), its fill runs to the end.
        assert_eq!(
            segment_columns(500, 500.0, total, width, 1),
            Some((256, 510))
        );
        // Under way: up to where it has come.
        assert_eq!(segment_columns(0, 100.0, total, width, 1), Some((1, 50)));
        // Nothing yet, or less than a column: no fill.
        assert_eq!(segment_columns(0, 0.0, total, width, 1), None);
        assert_eq!(segment_columns(500, 1.0, total, width, 1), None);
        // At 200 %: twice the columns, markers two wide, still no gap.
        assert_eq!(segment_columns(0, 500.0, total, 1022, 2), Some((2, 510)));
        assert_eq!(
            segment_columns(500, 500.0, total, 1022, 2),
            Some((513, 1021))
        );
    }
}

#[cfg(test)]
mod glide_tests {
    use super::{GLIDE_HOLD, GLIDE_MAX, Glide, glide_frame};

    /// Figures every quarter second (`delta` bytes more each), read by frames every 40 ms that
    /// don't fall on them, as the app reads them: (time, the figure, what is drawn) a frame.
    fn run(frames: usize, delta: u64) -> Vec<(f64, u64, f64)> {
        let mut g = Glide::default();
        (0..frames)
            .map(|k| {
                let now = k as f64 * 0.04;
                let real = (now / 0.25).floor() as u64 * delta;
                (now, real, g.step(now, real, &[(0, real)], false).done)
            })
            .collect()
    }

    /// The first figures are drawn as they are.
    #[test]
    fn the_first_figures_are_drawn_as_they_are() {
        let mut g = Glide::default();
        let d = g.step(3.0, 700, &[(0, 300), (1000, 400)], false);
        assert_eq!(d.done, 700.0);
        assert_eq!(d.segments, [(0, 300.0), (1000, 400.0)]);
    }

    /// Between figures that keep coming the bar never stops, never goes back and never passes
    /// the figure read; it stays less than two figures behind.
    #[test]
    fn steady_figures_glide_without_a_stop() {
        let frames = run(200, 500_000);
        let mut last = 0.0;
        for (k, &(now, real, drawn)) in frames.iter().enumerate() {
            assert!(drawn <= real as f64 + 1e-6, "past the figure at {now}");
            assert!(drawn >= last - 1e-6, "back at {now}");
            if now > 0.3 {
                assert!(drawn > last, "stopped at frame {k} ({now:.2} s)");
                assert!(drawn >= real as f64 - 2.0 * 500_000.0, "behind at {now}");
            }
            last = drawn;
        }
    }

    /// A figure below what is drawn (the download started over) is drawn at once.
    #[test]
    fn a_figure_that_goes_back_is_drawn_at_once() {
        let mut g = Glide::default();
        g.step(0.0, 0, &[(0, 0)], false);
        g.step(0.25, 1000, &[(0, 1000)], false);
        let d = g.step(0.40, 1000, &[(0, 1000)], false);
        assert!(d.done > 0.0 && d.done < 1000.0);
        let d = g.step(0.41, 10, &[(0, 10)], false);
        assert_eq!(d.done, 10.0);
        assert_eq!(d.segments, [(0, 10.0)]);
    }

    /// A finished download is drawn whole at once, not a glide behind its last figures: its
    /// window shows it whole before it gives way to Download complete; no frames of its own.
    #[test]
    fn a_finished_download_is_drawn_whole_at_once() {
        let mut g = Glide::default();
        g.step(0.0, 0, &[(0, 0)], false);
        g.step(0.25, 999, &[(0, 999)], false);
        let d = g.step(0.30, 999, &[(0, 999)], false);
        assert!(d.done < 999.0, "{}", d.done);
        let d = g.step(0.31, 1000, &[(0, 1000)], true);
        assert_eq!(d.done, 1000.0);
        assert_eq!(d.segments, [(0, 1000.0)]);
        assert_eq!(d.rate, 0.0);
        let d = g.step(0.35, 1000, &[(0, 1000)], true);
        assert_eq!(d.done, 1000.0);
    }

    /// A file's bar counts what has come before it is written (the engine's map moves later):
    /// it glides on its own figure all the same.
    #[test]
    fn the_bar_glides_on_its_own_figure() {
        let mut g = Glide::default();
        g.step(0.0, 0, &[(0, 0)], false);
        let d = g.step(0.25, 1000, &[(0, 0)], false);
        assert!(d.rate > 0.0);
        let d = g.step(0.40, 1000, &[(0, 0)], false);
        assert!(d.done > 0.0 && d.done < 1000.0, "{}", d.done);
        assert_eq!(d.segments, [(0, 0.0)]);
    }

    /// The segment map moves with the bar: together its segments are always what the bar shows,
    /// and a segment that comes (a connection split one) grows from nothing.
    #[test]
    fn the_segment_map_moves_with_the_bar() {
        let mut g = Glide::default();
        let mut now = 0.0;
        let mut segs = vec![(0u64, 0u64), (5_000, 0)];
        for k in 0..60 {
            if k % 6 == 0 {
                segs[0].1 += 300;
                segs[1].1 += 100;
                if k == 30 {
                    segs.push((8_000, 50));
                }
            }
            let done: u64 = segs.iter().map(|s| s.1).sum();
            let d = g.step(now, done, &segs, false);
            let sum: f64 = d.segments.iter().map(|s| s.1).sum();
            assert!(
                (sum - d.done).abs() < 1e-6,
                "map {sum} vs bar {} at {now}",
                d.done
            );
            for ((_, shown), (_, real)) in d.segments.iter().zip(&segs) {
                assert!(*shown <= *real as f64 + 1e-6);
            }
            now += 0.04;
        }
    }

    /// Once the figures stop moving the bar reaches them and the frames stop being asked for.
    #[test]
    fn frames_are_asked_for_only_while_the_figures_move() {
        let mut g = Glide::default();
        assert_eq!(g.step(0.0, 0, &[(0, 0)], false).rate, 0.0);
        let d = g.step(0.25, 100, &[(0, 100)], false);
        assert!((d.rate - 100.0 / (0.25 * 1.25)).abs() < 1e-9, "{}", d.rate);
        let d = g.step(0.25 + GLIDE_MAX, 100, &[(0, 100)], false);
        assert_eq!(d.done, 100.0);
        assert!(d.rate > 0.0, "moved lately");
        let d = g.step(0.25 + GLIDE_HOLD + 0.01, 100, &[(0, 100)], false);
        assert_eq!(d.done, 100.0);
        assert_eq!(d.rate, 0.0, "still: the app's own pace");
    }

    /// The window is drawn as often as its bar moves a pixel, 25 times a second at most, while
    /// the main window is hidden in the notification area; a bar that moves less than a pixel
    /// between the app's own frames asks for none, and none is asked while the main window isn't
    /// hidden (#2450: each one drew the main window too).
    #[test]
    fn frames_come_as_often_as_the_bar_moves_a_pixel() {
        use std::time::Duration;
        let mb = 1024.0 * 1024.0;
        let total = Some(100 * 1024 * 1024);
        // 100 MB at 10 MB/s: 51 pixels a second, at the cap.
        assert_eq!(
            glide_frame(10.0 * mb, total, 1.0, false),
            Some(Duration::from_millis(40))
        );
        // The main window shown: the app's own frames, whatever the pace.
        assert_eq!(glide_frame(10.0 * mb, total, 1.0, true), None);
        assert_eq!(glide_frame(2.0 * mb, total, 1.0, true), None);
        // At 2 MB/s: 10 pixels a second (15 at 150 %).
        let every = glide_frame(2.0 * mb, total, 1.0, false).unwrap();
        assert!((every.as_secs_f64() - 1.0 / (0.02 * 511.0)).abs() < 1e-3);
        let every = glide_frame(2.0 * mb, total, 1.5, false).unwrap();
        assert!((every.as_secs_f64() - 1.0 / (0.03 * 511.0)).abs() < 1e-3);
        // At 0.5 MB/s: 2.6 pixels a second, the app's 4 frames do.
        for main in [false, true] {
            assert_eq!(glide_frame(0.5 * mb, total, 1.0, main), None);
            assert_eq!(glide_frame(0.0, total, 1.0, main), None);
            assert_eq!(glide_frame(10.0 * mb, None, 1.0, main), None);
            assert_eq!(glide_frame(10.0 * mb, Some(0), 1.0, main), None);
        }
    }
}
