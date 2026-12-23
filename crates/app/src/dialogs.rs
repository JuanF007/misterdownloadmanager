//! IDM's small dialogs as separate OS windows, laid out to the pixel from
//! notes/ui-spec/dialogs.md: "Enter new address to download", "Download File Info",
//! "Download complete". All coordinates below are client pixels from the spec.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use egui::{Pos2, Ui, ViewportId, vec2};
use mdm_engine::ProbeInfo;
use url::Url;

use crate::model::{self, Category};
use crate::winui::{self, ButtonKind, r};

pub enum Outcome<T> {
    Open,
    Done(T),
    Closed,
}

const MAIN_RECT: &str = "mdm-main-rect";
const MAIN_RECT_PX: &str = "mdm-main-rect-px";

/// The main window publishes its outer rect each frame so dialogs can centre on it, with the
/// zoom it is measured at (not in the frame the interface size changes: its rect is still
/// measured at the old one then, scale::settled); and in screen pixels, which mean the same on
/// every screen whatever its scale (#1311).
pub fn publish_main_rect(ctx: &egui::Context) {
    let outer = ctx.input(|i| i.viewport().outer_rect);
    // Linux, X11: the outline the window shows, as MDM knows it (winit's frame around the
    // window can lag a change of decorations, and a drawn frame's shadow isn't the window).
    #[cfg(target_os = "linux")]
    let outer = crate::unix::csd::main_outline(ctx).or(outer);
    if let Some(rc) = outer {
        let zoom = ctx.zoom_factor();
        let px = rc * ctx.pixels_per_point();
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::unique(MAIN_RECT), (rc, zoom));
            d.insert_temp(egui::Id::unique(MAIN_RECT_PX), px);
        });
    }
}

const STACKING: &str = "mdm-stack-download-windows";

/// Options → Downloads → Customize "Download progress" dialog → "Side by side in a corner of the
/// screen" (#3020), said each frame by the main window: off, download windows open over each
/// other, a step apart. Turned on or off, the places the user moved them to are forgotten
/// (#2728): the choice they just made decides where the next ones open.
pub fn publish_stacking(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| {
        let id = egui::Id::unique(STACKING);
        if d.get_temp::<bool>(id).is_some_and(|was| was != on) {
            d.insert_temp(egui::Id::unique(DOWNLOAD_PLACES), Places::new());
            d.insert_temp(egui::Id::unique(DOWNLOAD_PLACES_MOVED), true);
        }
        d.insert_temp(id, on);
    });
}

fn stacking(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::unique(STACKING)))
        .unwrap_or(false)
}

/// Where the user last moved each kind of download window (#2728): its kind and its top left
/// corner in screen pixels, as the settings keep them (`download_window_places`).
type Places = Vec<(String, [i32; 2])>;

const DOWNLOAD_PLACES: &str = "mdm-download-window-places";
const DOWNLOAD_PLACES_MOVED: &str = "mdm-download-window-places-moved";

/// The places the settings remember for the download windows (#2728), given by the main window
/// each frame: taken once, then kept here as the user moves windows ([`moved_download_places`]).
pub fn seed_download_places(ctx: &egui::Context, places: &[(String, [i32; 2])]) {
    let id = egui::Id::unique(DOWNLOAD_PLACES);
    if ctx.data(|d| d.get_temp::<Places>(id)).is_none() {
        ctx.data_mut(|d| d.insert_temp(id, places.to_vec()));
    }
}

/// The download windows' places, when the user moved one since the last call: for the settings.
pub fn moved_download_places(ctx: &egui::Context) -> Option<Vec<(String, [i32; 2])>> {
    let moved = egui::Id::unique(DOWNLOAD_PLACES_MOVED);
    if !ctx
        .data_mut(|d| d.remove_temp::<bool>(moved))
        .unwrap_or(false)
    {
        return None;
    }
    ctx.data(|d| d.get_temp::<Places>(egui::Id::unique(DOWNLOAD_PLACES)))
}

/// Where a download window of `kind` was last moved to (screen pixels), if it ever was.
fn remembered_place(ctx: &egui::Context, kind: &str) -> Option<Pos2> {
    ctx.data(|d| d.get_temp::<Places>(egui::Id::unique(DOWNLOAD_PLACES)))?
        .into_iter()
        .find(|(k, _)| k == kind)
        .map(|(_, [x, y])| egui::pos2(x as f32, y as f32))
}

fn remember_place(ctx: &egui::Context, kind: &str, at: Pos2) {
    let at = [at.x.round() as i32, at.y.round() as i32];
    ctx.data_mut(|d| {
        let places = d.get_temp_mut_or_default::<Places>(egui::Id::unique(DOWNLOAD_PLACES));
        match places.iter_mut().find(|(k, _)| k == kind) {
            Some((_, kept)) => *kept = at,
            None => places.push((kind.to_owned(), at)),
        }
        d.insert_temp(egui::Id::unique(DOWNLOAD_PLACES_MOVED), true);
    });
}

/// Whether a window at `r` can be on the main window's screen, when the screens' work areas
/// aren't known (macOS): `r` and the main window `main` fit in one screen of the `monitor` size
/// the main window is on (all in points). A place on a screen unplugged since doesn't.
fn on_main_screen(r: egui::Rect, main: egui::Rect, monitor: egui::Vec2) -> bool {
    let both = r.union(main);
    both.width() <= monitor.x + 0.5 && both.height() <= monitor.y + 0.5
}

/// The kind of download window `id` is, for [`remembered_place`]: its id without the download's
/// number (`complete-12` → `complete`, `group-done-3` → `group-done`).
fn download_kind(id: &str) -> &str {
    id.trim_end_matches(|c: char| c.is_ascii_digit())
        .trim_end_matches('-')
}

/// How far (screen pixels) a download window must be from where it was to count as moved by the
/// user: not a rounding of its place between scales.
const MOVED_PX: f32 = 2.0;

/// Download window `key` is at `at` (its top left corner, screen pixels) once placed: the first
/// place seen is where MDM put it; a later one is where the user moved it (#2728), remembered for
/// the next window of its kind, and its place in the stack follows it (the corner it left is
/// free for the next one).
fn note_download_window_at(ctx: &egui::Context, key: egui::Id, at: Pos2) {
    let Some(kind) = ctx.data(|d| d.get_temp::<String>(key.with("download-kind"))) else {
        return;
    };
    let from = key.with("moved-from");
    match ctx.data(|d| d.get_temp::<Pos2>(from)) {
        None => {
            ctx.data_mut(|d| d.insert_temp(from, at));
        }
        Some(was) if (at - was).length() >= MOVED_PX => {
            ctx.data_mut(|d| d.insert_temp(from, at));
            remember_place(ctx, &kind, at);
            Stack::moved(ctx, key, at);
        }
        Some(_) => {}
    }
}

/// How many passes, and how long, a download window is left to settle after MDM placed it before
/// a change of its place counts as the user's move (#2728): MDM's own placing (Windows'
/// `keep_placed`, a new place after the interface size changed) and the window manager's (an X11
/// frame put around it, macOS) arrive in the passes after the place was given, and none of them
/// is the user's. Counted from the last place MDM gave it, in passes and in time both.
const FOLLOW_SETTLE_PASSES: u32 = 8;
const FOLLOW_SETTLE_SECS: f64 = 1.0;

/// [`note_download_window_at`] for the window of viewport `vid`, where the system says it is.
fn follow_download_window(ctx: &egui::Context, vid: ViewportId, key: egui::Id) {
    if ctx
        .data(|d| d.get_temp::<String>(key.with("download-kind")))
        .is_none()
    {
        return;
    }
    // Windows: while `keep_placed` still places it (its own moves aren't the user's).
    #[cfg(windows)]
    let placing = !crate::offscreen()
        && ctx.data(|d| d.get_temp::<u32>(key.with("placed-after")).unwrap_or(0))
            < PLACED_AFTER_SHOWN;
    #[cfg(not(windows))]
    let placing = false;
    // Minimized, Windows puts a window at -32000: not a place.
    let at = ctx.input_for(vid, |i| {
        let v = i.viewport();
        if v.minimized == Some(true) {
            return None;
        }
        v.outer_rect
            .map(|r| (r.min.to_vec2() * i.pixels_per_point).to_pos2().round())
    });
    // Where the system doesn't say where windows are (Wayland), nothing is remembered.
    if let Some(at) = at.filter(|at| at.x > -30000.0 && at.y > -30000.0) {
        let now = ctx.input(|i| i.time);
        follow_at(ctx, key, at, now, placing);
    }
}

/// Download window `key` seen at `at` (screen pixels) at `now` (seconds): while MDM still places
/// it (`placing`) and until it has settled after the last place MDM gave it
/// ([`FOLLOW_SETTLE_PASSES`], [`FOLLOW_SETTLE_SECS`]), where it is now is only the start a move
/// is measured from; after that a change is the user's move ([`note_download_window_at`]).
fn follow_at(ctx: &egui::Context, key: egui::Id, at: Pos2, now: f64, placing: bool) {
    let passes_key = key.with("follow-passes");
    let since_key = key.with("follow-since");
    if placing {
        ctx.data_mut(|d| {
            d.remove::<u32>(passes_key);
            d.remove::<f64>(since_key);
            d.insert_temp(key.with("moved-from"), at);
        });
        return;
    }
    let (passes, since) = ctx.data_mut(|d| {
        let since = *d.get_temp_mut_or_insert_with(since_key, || now);
        let passes = d.get_temp::<u32>(passes_key).unwrap_or(0) + 1;
        d.insert_temp(passes_key, passes);
        (passes, since)
    });
    let left = FOLLOW_SETTLE_SECS - (now - since);
    if passes <= FOLLOW_SETTLE_PASSES || left > 0.0 {
        ctx.data_mut(|d| d.insert_temp(key.with("moved-from"), at));
        // Passes keep coming while it settles, so that it ends.
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left.clamp(0.05, 1.0)));
        return;
    }
    note_download_window_at(ctx, key, at);
}

/// MDM gives download window `key` a new place ([`place`]: as it opens, or again after the
/// interface size changed): where it goes next is MDM's doing, so [`follow_at`] waits for it
/// to settle again before a move counts as the user's.
fn restart_follow(ctx: &egui::Context, key: egui::Id) {
    ctx.data_mut(|d| {
        d.remove::<Pos2>(key.with("moved-from"));
        d.remove::<u32>(key.with("follow-passes"));
        d.remove::<f64>(key.with("follow-since"));
    });
}

/// The main window's outer rect as last published, in screen pixels.
fn main_rect_px(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(MAIN_RECT_PX)))
}

/// The main window's outer rect as last published, in points at the zoom drawn now (#262: the
/// same place on the screen is fewer points at a larger interface size).
fn main_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    let (rc, zoom) = ctx.data(|d| d.get_temp::<(egui::Rect, f32)>(egui::Id::unique(MAIN_RECT)))?;
    let k = zoom / ctx.zoom_factor();
    Some(egui::Rect::from_min_max(
        (rc.min.to_vec2() * k).to_pos2(),
        (rc.max.to_vec2() * k).to_pos2(),
    ))
}

/// Where a dialog opens: centred over the main window (as IDM's are), inside the screen's work
/// area (its title bar first, for one larger than the screen), decided once when the dialog
/// first shows and kept until `forget_place` — so the user can still move it. Placed again when
/// the interface size changes (#262): the place is in points, which that changes.
///
/// The place in points goes to the new window's builder. On Windows the window is then put
/// where it belongs in screen pixels (`keep_placed`): winit reads the points at the scale of the
/// screen a new window opens on (the primary), not the main window's, which put a dialog of a
/// main window on a screen of another scale out of sight (#1311).
///
/// A download window (`download`: its kind, a progress window's or Download complete's, and how
/// much taller it may grow while open, a progress window's details) opens there too when it is the
/// only one, else a step further than those open, or beside them in a corner of the screen, as
/// chosen in Options ([`Stack`], [`publish_stacking`]). Either way, a kind of window the user
/// moved opens where they last moved one (#2728).
pub fn place(
    ctx: &egui::Context,
    key: egui::Id,
    client: [f32; 2],
    download: Option<(&str, f32)>,
) -> Option<Pos2> {
    if let Some((kind, _)) = download {
        ctx.data_mut(|d| d.insert_temp(key.with("download-kind"), kind.to_owned()));
    }
    let remembered = download.and_then(|(kind, _)| remembered_place(ctx, kind));
    let stack = download.map(|(_, grow)| grow);
    let zoom = ctx.zoom_factor();
    if let Some((p, z)) = ctx.data(|d| d.get_temp::<(Pos2, f32)>(key))
        && z == zoom
    {
        if stack.is_some() {
            Stack::seen(ctx, key);
        }
        return Some(p);
    }
    // A new place from MDM: the window's next moves are MDM's until it settles (#2728).
    if download.is_some() {
        restart_follow(ctx, key);
    }
    // Where the main window is as the dialog opens, for keep_placed.
    if let Some(px) = main_rect_px(ctx) {
        ctx.data_mut(|d| d.insert_temp(key.with("main-px"), px));
    }
    let main = main_rect(ctx)?;
    // A fixed-frame dialog's outer size is client + (6, 29) (spec "Conventions").
    let outer = vec2(client[0] + 6.0, client[1] + 29.0);
    // The second of a kind and the ones after it a step further each (#1741).
    let mut p = (main.center() + cascade_offset(ctx, key) - outer / 2.0).round();
    let area = crate::scale::work_area(ctx, main.center());
    let whole = vec2(client[0], client[1]) + crate::scale::frame(ctx);
    let stacked = stack.map(|grow| {
        ctx.data_mut(|d| d.insert_temp(key.with("stack-grow"), grow));
        Stack::open(ctx, key, p, whole + vec2(0.0, grow), area, remembered)
    });
    if let Some(at) = stacked {
        p = at;
    } else if let Some(area) = area {
        p = crate::scale::keep_inside(p, whole, area).round();
    }
    ctx.data_mut(|d| d.insert_temp(key, (p, zoom)));
    Some(p)
}

pub fn forget_place(ctx: &egui::Context, key: egui::Id) {
    ctx.data_mut(|d| {
        d.remove::<(Pos2, f32)>(key);
        d.remove::<egui::Rect>(key.with("main-px"));
        d.remove::<f32>(key.with("stack-grow"));
        d.remove::<egui::Vec2>(key.with("stack-estimate"));
        d.remove::<String>(key.with("download-kind"));
        d.remove::<bool>(key.with("keeps-corner"));
    });
    restart_follow(ctx, key);
    Stack::close(ctx, key);
}

/// Download window `id` (a dialog's id, as `notice` is given it) follows the window placed at
/// `before` (a progress window's `place` key): it opens in that one's place in the stack when it
/// is still held there (#3020). Said in every pass the window is drawn, before it (what a dialog
/// keeps is forgotten as it opens); read only as it opens.
pub(crate) fn stack_after(ctx: &egui::Context, id: &str, before: egui::Id) {
    let key = egui::Id::unique(("dialog-pos", id));
    ctx.data_mut(|d| d.insert_temp(key.with("stack-after"), before));
}

/// The download windows open (#3020): several downloads started together each open their progress
/// window (and later their Download complete), and these opened all at the same place over the
/// main window, the last one hiding the others. They open over each other, each a step further
/// down and to the trailing side than the last, every title bar in sight
/// ([`crate::scale::cascaded`]), from the first one's place over the main window; or, chosen in
/// Options ([`stacking`]), side by side in the bottom corner of the main window's screen on the
/// trailing side, above the taskbar, a gap from the others, one column up from the corner, then
/// the next ([`crate::scale::stacked`]; over each other as well where the screen's work area isn't
/// known: macOS, Wayland, an off-screen test run). A window the user moves stays where they put
/// it; one that closes leaves its place to the next one to open, and the others don't move (a
/// window sliding under the pointer gets the click meant for the one that was there). Each
/// window's place is kept here in screen pixels, with the pass it was last drawn in: a window no
/// longer drawn (gone without its closing pass) doesn't hold its place.
#[derive(Clone, Default)]
struct Stack(Vec<(egui::Id, egui::Rect, u64)>);

/// Whether the interface is right to left, for the download windows' places.
fn stack_rtl() -> bool {
    #[cfg(test)]
    if let Some(rtl) = TEST_RTL.get() {
        return rtl;
    }
    crate::i18n::rtl()
}

#[cfg(test)]
thread_local! {
    /// A test's own direction: the interface language is shared by every test.
    static TEST_RTL: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// The space between download windows in the stack, and from the work area's edges, in points.
const STACK_GAP: f32 = 8.0;

impl Stack {
    fn id() -> egui::Id {
        egui::Id::unique("mdm-download-stack")
    }

    /// How much smaller (screen pixels) download windows were found than the room their size
    /// estimate gave them (its frame's estimate less the real frame, `settle`: Windows 10's is
    /// smaller), by the estimate's width: each kind of window (progress, Download complete) has
    /// its own frame.
    fn excess_id() -> egui::Id {
        egui::Id::unique("mdm-download-stack-excess")
    }

    fn excess(ctx: &egui::Context, estimate: egui::Vec2) -> egui::Vec2 {
        ctx.data(|d| d.get_temp::<Vec<(i32, egui::Vec2)>>(Self::excess_id()))
            .and_then(|found| {
                found
                    .into_iter()
                    .find(|(w, _)| *w == estimate.x.round() as i32)
            })
            .map_or(egui::Vec2::ZERO, |(_, e)| e)
    }

    fn get(ctx: &egui::Context) -> Stack {
        ctx.data(|d| d.get_temp::<Stack>(Self::id()).unwrap_or_default())
    }

    fn put(ctx: &egui::Context, stack: Stack) {
        ctx.data_mut(|d| d.insert_temp(Self::id(), stack));
    }

    /// Where the other download windows are that are still drawn (screen pixels).
    fn others(ctx: &egui::Context, key: egui::Id) -> Vec<egui::Rect> {
        let pass = ctx.cumulative_pass_nr();
        Self::get(ctx)
            .0
            .into_iter()
            .filter(|(k, _, seen)| *k != key && pass.saturating_sub(*seen) <= 2)
            .map(|(_, r, _)| r)
            .collect()
    }

    /// Window `key` is at `r` (screen pixels), drawn in this pass.
    fn hold(ctx: &egui::Context, key: egui::Id, r: egui::Rect) {
        let pass = ctx.cumulative_pass_nr();
        let mut stack = Self::get(ctx);
        stack.0.retain(|(k, _, _)| *k != key);
        stack.0.push((key, r, pass));
        Self::put(ctx, stack);
    }

    /// Window `key` is drawn in this pass, where it was.
    fn seen(ctx: &egui::Context, key: egui::Id) {
        let pass = ctx.cumulative_pass_nr();
        let mut stack = Self::get(ctx);
        if let Some(e) = stack.0.iter_mut().find(|(k, _, _)| *k == key) {
            e.2 = pass;
            Self::put(ctx, stack);
        }
    }

    /// Window `key` was moved by the user to `at` (screen pixels): its place follows it, its size
    /// (and the room it may grow into) kept, so the place it left is free for the next one.
    fn moved(ctx: &egui::Context, key: egui::Id, at: Pos2) {
        if let Some((_, r, _)) = Self::get(ctx).0.into_iter().find(|(k, _, _)| *k == key) {
            Self::hold(ctx, key, egui::Rect::from_min_size(at, r.size()));
        }
    }

    fn close(ctx: &egui::Context, key: egui::Id) {
        let mut stack = Self::get(ctx);
        let before = stack.0.len();
        stack.0.retain(|(k, _, _)| *k != key);
        if stack.0.len() != before {
            Self::put(ctx, stack);
        }
    }

    /// Where window `key` was put (screen pixels), for [`Stack::settle`].
    #[cfg(windows)]
    fn held(ctx: &egui::Context, key: egui::Id) -> Option<egui::Rect> {
        Self::get(ctx)
            .0
            .into_iter()
            .find(|(k, _, _)| *k == key)
            .map(|(_, r, _)| r)
    }

    /// Where the cascade of the windows open begins (screen pixels): where its first one opened,
    /// for as long as any is open. It began at that one's own centred place (`centred`), which
    /// differs by the window's size.
    fn cascade_from(ctx: &egui::Context, centred: Pos2, alone: bool, area: egui::Rect) -> Pos2 {
        let id = egui::Id::unique("mdm-download-cascade");
        ctx.data(|d| d.get_temp::<Pos2>(id))
            // The main window went to another screen since: the next ones open with it.
            .filter(|p| !alone && area.contains(*p))
            .unwrap_or_else(|| {
                ctx.data_mut(|d| d.insert_temp(id, centred));
                centred
            })
    }

    /// Where download window `key`, of `whole` points with its frame (and the room it may grow
    /// into), opens, in points: where the user last moved a window of its kind (`remembered`,
    /// screen pixels, #2728), else over the others or beside them in the work `area` (points), as
    /// chosen in Options; `centred` is its place without the others.
    fn open(
        ctx: &egui::Context,
        key: egui::Id,
        centred: Pos2,
        whole: egui::Vec2,
        area: Option<egui::Rect>,
        remembered: Option<Pos2>,
    ) -> Pos2 {
        let ppp = ctx.pixels_per_point();
        let rtl = stack_rtl();
        let taken = Self::others(ctx, key);
        let in_px = |a: egui::Rect| egui::Rect::from_min_max(a.min * ppp, a.max * ppp);
        // Less what a window of its kind was found smaller than its estimate (Windows,
        // `settle`): the columns and rows then line up with the windows already settled, the
        // gaps as meant.
        let estimate = whole * ppp;
        ctx.data_mut(|d| d.insert_temp(key.with("stack-estimate"), estimate));
        let size = (estimate - Self::excess(ctx, estimate)).max(estimate / 2.0);
        // The window as it opens, without the room kept for its details.
        let grow = ctx
            .data(|d| d.get_temp::<f32>(key.with("stack-grow")))
            .unwrap_or(0.0)
            * ppp;
        let own = vec2(size.x, (size.y - grow).max(size.y / 2.0));
        let step = (CASCADE_STEP * ppp).round();
        // `settle` leaves its top left corner where it is put here, or finds it a place in the
        // stack.
        let put = |at: Pos2, keeps_corner: bool| {
            ctx.data_mut(|d| d.insert_temp(key.with("keeps-corner"), keeps_corner));
            Self::hold(ctx, key, egui::Rect::from_min_size(at, size));
            at / ppp
        };
        // Where the user moved the last one: there, a step further for each one there already
        // (several downloads at once), inside the work area of the screen it is on.
        if let Some(at) = remembered {
            let area = crate::scale::work_area(ctx, at / ppp).map(in_px);
            // No work area known (macOS): the place only when it is on the main window's screen
            // (not one unplugged since), else as one never moved. An off-screen test run
            // keeps its windows where it puts them.
            let usable = area.is_some()
                || crate::offscreen()
                || main_rect(ctx)
                    .zip(
                        ctx.input_for(ViewportId::ROOT, |i| i.viewport().monitor_size)
                            .filter(|m| m.x > 0.0 && m.y > 0.0),
                    )
                    .is_some_and(|(main, monitor)| {
                        on_main_screen(
                            egui::Rect::from_min_size(at / ppp, own / ppp),
                            main,
                            monitor,
                        )
                    });
            if usable {
                let at = crate::scale::cascaded(at, own, &taken, step, rtl, area);
                return put(at, true);
            }
        }
        // A download's Download complete in the place of its progress window, which closes as it
        // opens ([`stack_after`]): not in a place of its own beside it, left empty a moment later.
        let before = ctx
            .data(|d| d.get_temp::<egui::Id>(key.with("stack-after")))
            .and_then(|before| {
                let r = Self::get(ctx)
                    .0
                    .into_iter()
                    .find(|(k, _, _)| *k == before)?
                    .1;
                Some((before, r))
            });
        let side_by_side = area.filter(|_| stacking(ctx)).map(in_px);
        if let Some((before, r)) = before {
            let at = if side_by_side.is_some() {
                crate::scale::in_place_of(r, size, rtl)
            } else {
                // Its title bar where the progress window's was.
                let area = crate::scale::work_area(ctx, r.min / ppp).map(in_px);
                Some(area.map_or(r.min, |a| crate::scale::keep_inside(r.min, own, a).round()))
            };
            if let Some(at) = at {
                Self::close(ctx, before);
                return put(at, side_by_side.is_none());
            }
        }
        if let Some(area) = side_by_side {
            let gap = (STACK_GAP * ppp).round();
            let at = crate::scale::stacked(area, size, &taken, gap, step, rtl);
            return put(at, false);
        }
        let area = area.map(in_px);
        let first = Self::cascade_from(
            ctx,
            centred * ppp,
            taken.is_empty(),
            area.unwrap_or(egui::Rect::EVERYTHING),
        );
        put(
            crate::scale::cascaded(first, own, &taken, step, rtl, area),
            true,
        )
    }

    /// Windows: download window `key` measured at `at` (screen pixels) once the system framed it
    /// at its real size, on the screen with the work area `work`: where it belongs. In the
    /// cascade, and where the user last moved one of its kind, that is where it was put, on its
    /// own screen of `screens`; side by side, the corner of the place `place` gave it when it
    /// still fits there at that size (with the room it may grow into), else its place in the stack
    /// again at that size. None when it isn't a download window.
    #[cfg(windows)]
    fn settle(
        ctx: &egui::Context,
        key: egui::Id,
        at: egui::Rect,
        work: egui::Rect,
        screens: &[crate::scale::Screen],
    ) -> Option<Pos2> {
        let held = Self::held(ctx, key)?;
        let grow = ctx
            .data(|d| d.get_temp::<f32>(key.with("stack-grow")))
            .unwrap_or(0.0)
            * ctx.pixels_per_point();
        let size = at.size() + vec2(0.0, grow);
        let taken = Self::others(ctx, key);
        let rtl = stack_rtl();
        // In the bottom trailing corner of the place it was given: `place` gave it room for the
        // size it would have with a frame as large as any, and Windows 10's is smaller. Kept at
        // that place's top leading corner, it left larger gaps than meant to the windows beside
        // and below it (22 px across instead of 8, measured), and a column of two didn't fit a
        // 1080 px screen.
        let corner = crate::scale::in_place_of(held, size, rtl).unwrap_or(held.min);
        // How much smaller than its estimate it is, for the next ones of its kind.
        if let Some(estimate) = ctx.data(|d| d.get_temp::<egui::Vec2>(key.with("stack-estimate"))) {
            let excess = (estimate - size).max(egui::Vec2::ZERO);
            if excess.x < 64.0 && excess.y < 64.0 {
                ctx.data_mut(|d| {
                    let found =
                        d.get_temp_mut_or_default::<Vec<(i32, egui::Vec2)>>(Self::excess_id());
                    found.retain(|(w, _)| *w != estimate.x.round() as i32);
                    found.push((estimate.x.round() as i32, excess));
                });
            }
        }
        // In the cascade, or where the user last moved one of its kind (#2728): kept there at its
        // real size, inside the work area of the screen it is on (the window itself; not the room
        // for its details).
        if ctx
            .data(|d| d.get_temp::<bool>(key.with("keeps-corner")))
            .unwrap_or(false)
        {
            let own = egui::Rect::from_min_size(held.min, at.size());
            let p = crate::scale::screen_of(own, screens)
                .map_or(held.min, |s| {
                    crate::scale::keep_inside(held.min, at.size(), s.work)
                })
                .round();
            Self::hold(ctx, key, egui::Rect::from_min_size(p, size));
            return Some(p);
        }
        let there = egui::Rect::from_min_size(corner, size);
        let ppp = ctx.pixels_per_point();
        let gap = (STACK_GAP * ppp).round();
        let p = if work.contains_rect(there) && crate::scale::apart(there, &taken, gap) {
            corner
        } else {
            crate::scale::stacked(work, size, &taken, gap, (CASCADE_STEP * ppp).round(), rtl)
        };
        Self::hold(ctx, key, egui::Rect::from_min_size(p, size));
        Some(p)
    }
}

/// How far each window of a kind opens from the one numbered before it ([`Nth`]), in points: a
/// title bar and its frame, down and towards the window's far side (left in a right-to-left
/// interface), as the system cascades windows. Never fully over the one before.
const CASCADE_STEP: f32 = 28.0;

/// Where window `key` opens from the centre of the main window: its cascade step ([`Nth`],
/// given by `dialog_window` before it is placed) times [`CASCADE_STEP`]; nothing for the first.
fn cascade_offset(ctx: &egui::Context, key: egui::Id) -> egui::Vec2 {
    let k = ctx.data(|d| d.get_temp::<usize>(key.with("cascade")).unwrap_or(0)) as f32;
    let along = if crate::i18n::rtl() { -1.0 } else { 1.0 };
    vec2(along * CASCADE_STEP * k, CASCADE_STEP * k)
}

/// One of several windows of a kind open at once (#1741: a Download File Info for each link),
/// numbered from 1. The first is the window as it always was, its id and title its own; each
/// other one's id and title carry its number ("Download File Info (2)"), so that Windows finds
/// each by its title (`win32::find_own_window`) and a screen reader names them apart. Each opens
/// [`CASCADE_STEP`] further than the one numbered before it, so that none opens fully over
/// another. The questions a window asks (Create folder...) carry its number too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nth(pub usize);

impl Nth {
    pub const FIRST: Nth = Nth(1);

    /// The lowest number none of `taken` has: a window closed leaves its number (and its place
    /// in the cascade) to the next one.
    pub fn free(taken: impl IntoIterator<Item = Nth>) -> Nth {
        let taken: std::collections::BTreeSet<usize> = taken.into_iter().map(|n| n.0).collect();
        Nth((1..).find(|n| !taken.contains(n)).unwrap_or(1))
    }

    /// The window's id: `base` for the first, `base-n` for the others.
    pub fn id(self, base: &str) -> String {
        if self.0 <= 1 {
            base.to_owned()
        } else {
            format!("{base}-{}", self.0)
        }
    }

    /// `title` in the interface language, with the number for all but the first.
    pub fn title(self, title: &str) -> String {
        let title = crate::i18n::t(title);
        if self.0 <= 1 {
            return title.to_owned();
        }
        crate::i18n::fmt(
            // i18n: the title of another window of a kind while the first is open (several Download File Info windows, one per link): {title} the window's own title, {n} its number, "Download File Info (2)"
            crate::i18n::t("{title} ({n})"),
            &[
                ("title", title),
                ("n", &crate::i18n::integer(self.0 as u64)),
            ],
        )
    }

    /// Its steps from the first one's place ([`cascade_offset`]).
    fn cascade(self) -> usize {
        self.0.saturating_sub(1)
    }
}

/// How many passes after it is shown a window is still kept where [`place`] put it: its new
/// screen's scale, given as it is shown, resizes it (follow_scale), and it is centred again.
#[cfg(windows)]
const PLACED_AFTER_SHOWN: u32 = 4;

/// Windows: the window `title` (opened at `key`'s [`place`]) put there in screen pixels, centred
/// on the main window at its actual size, on the main window's screen, whatever the scales of
/// the screens (#1311): before it is shown, and in its first passes when a new scale resized it.
/// The safety net under it: a window on no screen is brought onto the main window's.
///
/// Elsewhere the builder's place is kept: macOS has one coordinate space in points for every
/// screen; a Wayland compositor places windows itself; X11 has mostly one scale for every screen
/// (Xft.dpi).
#[cfg(windows)]
fn keep_placed(ctx: &egui::Context, key: egui::Id, title: &str, shown: bool) {
    // Off-screen test runs keep their windows off the screens.
    if crate::offscreen() {
        return;
    }
    let after_key = key.with("placed-after");
    let size_key = key.with("placed-size");
    let after = ctx.data(|d| d.get_temp::<u32>(after_key).unwrap_or(0));
    if after >= PLACED_AFTER_SHOWN {
        return;
    }
    if shown {
        ctx.data_mut(|d| d.insert_temp(after_key, after + 1));
        ctx.request_repaint();
    }
    let Some(([l, t, r, b], visible)) = crate::win32::window_rect(title) else {
        return;
    };
    let at = egui::Rect::from_min_max(
        egui::pos2(l as f32, t as f32),
        egui::pos2(r as f32, b as f32),
    );
    let placed = ctx.data(|d| d.get_temp::<egui::Vec2>(size_key));
    // Not shown yet, the window found by the title is ours only while hidden (a progress window
    // may share its title with one on the screen). Shown, it is moved again only when a new
    // scale resized it; not when the user moved it.
    if (!shown && visible) || (shown && placed.is_some_and(|s| s == at.size())) {
        return;
    }
    let screens: Vec<crate::scale::Screen> = crate::win32::screens()
        .into_iter()
        .map(|(s, w)| crate::scale::Screen {
            rect: egui::Rect::from_min_max(
                egui::pos2(s[0] as f32, s[1] as f32),
                egui::pos2(s[2] as f32, s[3] as f32),
            ),
            work: egui::Rect::from_min_max(
                egui::pos2(w[0] as f32, w[1] as f32),
                egui::pos2(w[2] as f32, w[3] as f32),
            ),
        })
        .collect();
    let main = ctx.data(|d| d.get_temp::<egui::Rect>(key.with("main-px")));
    // Its cascade step (#1741), in pixels at the main window's scale.
    let step = cascade_offset(ctx, key) * ctx.pixels_per_point();
    // A download window: its place among those open, on the main window's screen (#3020).
    let stacked = main
        .and_then(|m| crate::scale::screen_of(m, &screens))
        .and_then(|s| Stack::settle(ctx, key, at, s.work, &screens));
    let want = stacked.unwrap_or_else(|| {
        main.map_or(at.min, |m| {
            crate::scale::centred_on(m.translate(step), at.size(), &screens)
        })
    });
    let want =
        crate::scale::onto_screens(egui::Rect::from_min_size(want, at.size()), main, &screens)
            .unwrap_or(want);
    ctx.data_mut(|d| d.insert_temp(size_key, at.size()));
    if (want - at.min).length() < 1.0 {
        return;
    }
    // Far from where the builder's place put it: what the screens were, for a report.
    if (want - at.min).length() > 64.0 {
        tracing::info!(
            "window {title:?} at {:?} put at {want:?} (main window {main:?}, screens {:?})",
            at.min,
            screens.iter().map(|s| s.rect).collect::<Vec<_>>()
        );
    }
    crate::win32::move_window(title, want.x as i32, want.y as i32);
}

/// A fixed-size window's client of `size` points as it can be shown on the screen around the
/// main window: no larger than the work area at the interface size (#262), [`scroll`]ed where
/// it is smaller.
pub fn shown_size(ctx: &egui::Context, size: [f32; 2]) -> [f32; 2] {
    let fit = crate::scale::shown(vec2(size[0], size[1]), screen_room(ctx));
    [fit.x, fit.y]
}

/// The largest client a window can have on the screen around the main window, in points
/// (scale::room); None when unknown.
fn screen_room(ctx: &egui::Context) -> Option<egui::Vec2> {
    let at = main_rect(ctx).map_or(Pos2::ZERO, |m| m.center());
    crate::scale::room(ctx, at)
}

/// A window's whole client, `size` points laid out from the origin `body` gets, drawn in what
/// the window has: scrolled when that is smaller ([`shown_size`]; scale::pane). Interface size
/// keys (Ctrl + / Ctrl − / Ctrl 0) pressed in the window are taken here too.
pub fn scroll<R>(
    ui: &mut Ui,
    id: egui::Id,
    size: [f32; 2],
    body: impl FnOnce(&mut Ui, Pos2) -> R,
) -> R {
    crate::scale::keys(ui.ctx());
    crate::scale::pane(ui, id, vec2(size[0], size[1]), body)
}

/// The interface size changed while window `vid` is open (#262): its size, `shown` points, at
/// the new scale. Windows' fixed frames are sized again by their owner from the new scale
/// (`dialog_frame`, `thin_frame`); elsewhere the window manager is asked. True when it changed
/// since the last call (the caller frames it again).
pub fn follow_scale(ctx: &egui::Context, vid: ViewportId, key: egui::Id, shown: [f32; 2]) -> bool {
    let scale = ctx.input_for(vid, |i| i.pixels_per_point);
    let k = key.with("scale-seen");
    let seen = ctx.data(|d| d.get_temp::<f32>(k));
    ctx.data_mut(|d| d.insert_temp(k, scale));
    let changed = seen.is_some_and(|s| s != scale);
    if changed && !cfg!(windows) {
        ctx.send_viewport_cmd_to(
            vid,
            egui::ViewportCommand::InnerSize(vec2(shown[0], shown[1])),
        );
    }
    changed
}

/// Window chrome shared by every dialog and the progress window: the caption's theme, and when
/// the window may be seen. winit gives a new window the *system* theme, so windows are created
/// hidden (`hidden_builder`), get their theme on the first frame and are shown on the next,
/// already right — no dark flash. The theme is re-sent whenever the wish changes. Call every
/// frame with `open` = false once the window is gone.
pub fn keep_theme(
    ctx: &egui::Context,
    vid: ViewportId,
    key: egui::Id,
    title: &str,
    dark: bool,
    open: bool,
    activate: bool,
) {
    let theme_key = key.with("theme");
    let shown_key = key.with("shown");
    let front_key = key.with("front");
    let caption_key = key.with("caption");
    // Not drawn in the last pass, the window is gone and this is a new one, hidden until it is
    // told otherwise, whatever the last one was told (#440).
    if !open || window_was_gone(ctx, key.with("theme-pass")) {
        ctx.data_mut(|d| {
            d.remove::<bool>(theme_key);
            d.remove::<bool>(shown_key);
            d.remove::<u32>(front_key);
            d.remove::<bool>(caption_key);
            d.remove::<u32>(key.with("placed-after"));
            d.remove::<egui::Vec2>(key.with("placed-size"));
        });
    }
    if !open {
        return;
    }
    let sent = ctx.data(|d| d.get_temp::<bool>(theme_key));
    if sent != Some(dark) {
        ctx.send_viewport_cmd_to(
            vid,
            egui::ViewportCommand::SetTheme(crate::theme::system_theme(dark)),
        );
        ctx.data_mut(|d| d.insert_temp(theme_key, dark));
        // Immediate child windows are revealed in a second root pass. A hidden root on
        // macOS skips its UI on a repaint alone.
        #[cfg(target_os = "macos")]
        if sent.is_none() && !activate {
            ctx.request_ui_pass(egui::ViewportId::ROOT);
        }
        // The window is revealed on the next frame: make sure there is one.
        ctx.request_repaint();
    }
    // The theme went out in an earlier frame: show the window now.
    let shown = ctx.data(|d| d.get_temp::<bool>(shown_key).unwrap_or(false));
    // A download window moved by the user: its kind opens there next time (#2728). Before
    // `keep_placed`, so that a pass in which it still places the window counts as MDM's.
    if shown {
        follow_download_window(ctx, vid, key);
    }
    // Where it belongs on the screens before it is seen (#1311).
    #[cfg(windows)]
    keep_placed(ctx, key, title, shown);
    if sent.is_some() && !shown {
        ctx.send_viewport_cmd_to(vid, egui::ViewportCommand::Visible(true));
        ctx.data_mut(|d| d.insert_temp(shown_key, true));
        // The next frame sees where it went (below).
        ctx.request_repaint();
    }
    // Shown (in an earlier frame), once: in front of the other programs' windows, where Windows
    // didn't give it the foreground (#208: Download File Info behind the browser that asked for
    // it), or on macOS where `makeKeyAndOrderFront:` alone never activates the app behind the
    // browser or another program. Not in off-screen test runs, whose windows stay out of the way,
    // and never for passive notices (Download complete). Elsewhere the window manager places a
    // new window and decides on its focus; an app has no say there.
    // Looked for in a few frames at most (its title may change meanwhile: a progress window's).
    #[cfg(windows)]
    {
        const TRIES: u32 = 30;
        let tries = ctx.data(|d| d.get_temp::<u32>(front_key).unwrap_or(0));
        if shown && !crate::offscreen() && tries < TRIES {
            let tries = match crate::win32::come_forward(title) {
                Some(lifted) => {
                    if lifted {
                        tracing::info!("window {title:?} shown behind another program's: lifted");
                    }
                    TRIES
                }
                None => {
                    ctx.request_repaint();
                    tries + 1
                }
            };
            ctx.data_mut(|d| d.insert_temp(front_key, tries));
        }
    }
    #[cfg(target_os = "macos")]
    {
        const TRIES: u32 = 30;
        let tries = ctx.data(|d| d.get_temp::<u32>(front_key).unwrap_or(0));
        if activate && shown && !crate::offscreen() && tries < TRIES {
            let tries = match crate::unix::macos_bring_window_forward(title) {
                Some(lifted) => {
                    if lifted {
                        tracing::info!("window {title:?} shown behind another program's: lifted");
                    }
                    // Lifted, it is the key window of an active MDM already. No `focus` on top:
                    // winit's activates the whole app again, which brought the main window up.
                    TRIES
                }
                None => {
                    ctx.request_repaint();
                    tries + 1
                }
            };
            ctx.data_mut(|d| d.insert_temp(front_key, tries));
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = activate;
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = front_key;
    // Belt and braces, once per window and theme (until the window is found): asked every frame,
    // the window's thread waited on DWM, or on a busy window of this process while looking for
    // its own, in a stalled system (#633, #583).
    #[cfg(windows)]
    if ctx.data(|d| d.get_temp::<bool>(caption_key)) != Some(dark)
        && crate::win32::caption_dark(title, dark)
    {
        ctx.data_mut(|d| d.insert_temp(caption_key, dark));
    }
    #[cfg(not(windows))]
    let _ = caption_key;
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = title;
}

/// Whether the window `key` is drawn again after a pass that didn't draw it: egui destroys a
/// viewport a pass doesn't draw, so what was kept about its window went with it (a dialog that
/// ended without a closing pass, as Download File Info behind the Create folder question, #440).
/// False while it is drawn pass after pass, whatever the time between them (a minimized main
/// window runs its passes seconds apart). `key` is this caller's alone.
pub(crate) fn window_was_gone(ctx: &egui::Context, key: egui::Id) -> bool {
    let pass = ctx.cumulative_pass_nr();
    let last = ctx.data(|d| d.get_temp::<u64>(key));
    ctx.data_mut(|d| d.insert_temp(key, pass));
    last.is_none_or(|l| pass.saturating_sub(l) > 1)
}

/// The dialogs later downloads wait behind (`Download File Info`, the duplicate question): they
/// must be on the screen, even while the main window is minimized (Windows hides a window's owned
/// windows with it, leaving the downloads waiting behind one nobody can see, #440).
#[cfg(windows)]
const QUEUE_GATES: [&str; 1] = ["duplicate"];

/// Whether window `id` is a Download File Info: the first ("file-info") or another one open at
/// the same time ("file-info-2", #1741).
fn is_file_info(id: &str) -> bool {
    id == FILE_INFO
        || id
            .strip_prefix(FILE_INFO)
            .and_then(|n| n.strip_prefix('-'))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Download File Info's window id (the first one's; [`Nth::id`] numbers the others).
pub const FILE_INFO: &str = "file-info";

/// A window that must be on the screen and isn't (hidden, not minimized): shown again after a
/// moment, however it got that way, directly: winit believes it is still visible and ignores
/// `Visible(true)`. The other platforms have nothing to ask: MDM's windows have no owner there,
/// and the window manager doesn't say whether it shows a window.
#[cfg(windows)]
fn keep_on_screen(ctx: &egui::Context, key: egui::Id, title: &str) {
    const AFTER_SECONDS: f64 = 1.5;
    let since_key = key.with("hidden-since");
    let shown = ctx.data(|d| d.get_temp::<bool>(key.with("shown")).unwrap_or(false));
    if !shown || !crate::win32::window_hidden(title) {
        ctx.data_mut(|d| d.remove::<f64>(since_key));
        return;
    }
    let now = ctx.input(|i| i.time);
    let since = ctx.data(|d| d.get_temp::<f64>(since_key));
    if since.is_some_and(|s| now - s >= AFTER_SECONDS) {
        tracing::warn!("window {title:?} was hidden: shown again");
        crate::win32::show_hidden(title);
        ctx.data_mut(|d| d.remove::<f64>(since_key));
    } else if since.is_none() {
        ctx.data_mut(|d| d.insert_temp(since_key, now));
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(500));
}

/// A fixed-size dialog window whose client area is exactly `client` pixels; `body` gets the
/// client origin and paints at absolute spec coordinates.
pub(crate) fn window<T>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    client: [f32; 2],
    minimize: bool,
    bg: egui::Color32,
    mut body: impl FnMut(&mut Ui, Pos2) -> Outcome<T>,
) -> Outcome<T> {
    dialog_window(
        ctx,
        id,
        title,
        client,
        None,
        minimize,
        bg,
        Kind::Plain,
        Nth::FIRST,
        |ui, o, _| body(ui, o),
    )
}

/// A dialog window the user resizes (Link grabber, #714): it opens with a client of `start`
/// points (as large as the screen allows), and is never made smaller than `least`. `body` gets
/// the client origin and the client's size now (never under `least`), and lays itself out in it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sizable_window<T>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    least: [f32; 2],
    start: [f32; 2],
    minimize: bool,
    bg: egui::Color32,
    body: impl FnMut(&mut Ui, Pos2, [f32; 2]) -> Outcome<T>,
) -> Outcome<T> {
    let start = [start[0].max(least[0]), start[1].max(least[1])];
    dialog_window(
        ctx,
        id,
        title,
        start,
        Some(least),
        minimize,
        bg,
        Kind::Plain,
        Nth::FIRST,
        body,
    )
}

/// [`sizable_window`] that isn't the first of its kind (#1741): Download File Info (#2488).
#[allow(clippy::too_many_arguments)]
pub(crate) fn sizable_window_nth<T>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    least: [f32; 2],
    start: [f32; 2],
    minimize: bool,
    bg: egui::Color32,
    nth: Nth,
    body: impl FnMut(&mut Ui, Pos2, [f32; 2]) -> Outcome<T>,
) -> Outcome<T> {
    let start = [start[0].max(least[0]), start[1].max(least[1])];
    dialog_window(
        ctx,
        id,
        title,
        start,
        Some(least),
        minimize,
        bg,
        Kind::Plain,
        nth,
        body,
    )
}

/// A [`window`] that belongs to the main window, as a dialog to its program (the first start's
/// setup, #1839): on Linux under X11 (XWayland too) it is the main window's transient
/// (WM_TRANSIENT_FOR, a dialog's type), so the window manager keeps it over the main window,
/// centred on it, out of the taskbar and the window switcher, as Windows does with the dialogs
/// the main window owns (`owned_by_main`). KDE Plasma had shown the first start's windows as
/// programs of their own, each with its taskbar button. Wayland gives a program no say (winit
/// has no parent for a window there); macOS and Windows: [`window`].
pub(crate) fn window_of_main<T>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    client: [f32; 2],
    minimize: bool,
    bg: egui::Color32,
    mut body: impl FnMut(&mut Ui, Pos2) -> Outcome<T>,
) -> Outcome<T> {
    dialog_window(
        ctx,
        id,
        title,
        client,
        None,
        minimize,
        bg,
        Kind::OfMain,
        Nth::FIRST,
        |ui, o, _| body(ui, o),
    )
}

/// [`window`] number `nth` of its kind (#1741): its id and title numbered, a cascade step
/// further than the one before ([`Nth`]).
#[allow(clippy::too_many_arguments)]
pub(crate) fn window_nth<T>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    client: [f32; 2],
    minimize: bool,
    bg: egui::Color32,
    nth: Nth,
    mut body: impl FnMut(&mut Ui, Pos2) -> Outcome<T>,
) -> Outcome<T> {
    dialog_window(
        ctx,
        id,
        title,
        client,
        None,
        minimize,
        bg,
        Kind::Plain,
        nth,
        |ui, o, _| body(ui, o),
    )
}

/// A question that must be answered (Yes / No, a countdown): a `window` that stays above the
/// app's other windows and takes the focus when it opens, so a click on the dialog that asked
/// it, or on the main window, never hides it behind them (on Windows it is also owned by the
/// main window; macOS and Linux have no owner to keep it in front).
pub(crate) fn question<T>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    client: [f32; 2],
    minimize: bool,
    bg: egui::Color32,
    mut body: impl FnMut(&mut Ui, Pos2) -> Outcome<T>,
) -> Outcome<T> {
    dialog_window(
        ctx,
        id,
        title,
        client,
        None,
        minimize,
        bg,
        Kind::Question,
        Nth::FIRST,
        |ui, o, _| body(ui, o),
    )
}

/// [`question`] asked by window number `nth` of its kind (#1741): numbered as it is.
#[allow(clippy::too_many_arguments)]
pub(crate) fn question_nth<T>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    client: [f32; 2],
    minimize: bool,
    bg: egui::Color32,
    nth: Nth,
    mut body: impl FnMut(&mut Ui, Pos2) -> Outcome<T>,
) -> Outcome<T> {
    dialog_window(
        ctx,
        id,
        title,
        client,
        None,
        minimize,
        bg,
        Kind::Question,
        nth,
        |ui, o, _| body(ui, o),
    )
}

/// News that must not go unseen (Download complete, as IDM shows it): a `window` shown above
/// every other program's while `on_top`, without taking the keyboard focus from the one being
/// typed in. The caller drops `on_top` once it has been clicked (`notice_seen`). `stacked`: a
/// download's (Download complete, a batch's summary), in the stack of download windows (#3020).
#[allow(clippy::too_many_arguments)]
pub(crate) fn notice<T>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    client: [f32; 2],
    minimize: bool,
    bg: egui::Color32,
    on_top: bool,
    stacked: bool,
    mut body: impl FnMut(&mut Ui, Pos2) -> Outcome<T>,
) -> Outcome<T> {
    dialog_window(
        ctx,
        id,
        title,
        client,
        None,
        minimize,
        bg,
        Kind::Notice { on_top, stacked },
        Nth::FIRST,
        |ui, o, _| body(ui, o),
    )
}

/// Whether notice `id` has the keyboard focus (it was clicked, or activated): seen.
pub(crate) fn notice_seen(ctx: &egui::Context, id: &str) -> bool {
    ctx.input_for(ViewportId::from_hash_of(id), |i| i.viewport().focused) == Some(true)
}

/// How a dialog's window behaves towards the others.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Plain,
    /// A plain window that belongs to the main window ([`window_of_main`]).
    OfMain,
    /// Above the app's windows, taking the focus when it opens (`question`).
    Question,
    /// Never takes the focus by itself; above every program's windows while `on_top` (`notice`).
    Notice {
        on_top: bool,
        /// A download's (Download complete): in the stack of download windows (#3020).
        stacked: bool,
    },
}

/// Interactive dialogs (`Plain` and `Question`) activate MDM and come forward when shown on
/// macOS; passive `Notice` windows (`Download complete`) stay non-activating so typing in another
/// program is never interrupted.
fn dialog_activates_on_open(kind: Kind) -> bool {
    !matches!(kind, Kind::Notice { .. })
}

#[allow(clippy::too_many_arguments)]
fn dialog_window<T>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    client: [f32; 2],
    // The least client of a dialog the user resizes ([`sizable_window`]); `client` is then the
    // one it opens with.
    least: Option<[f32; 2]>,
    minimize: bool,
    bg: egui::Color32,
    kind: Kind,
    nth: Nth,
    mut body: impl FnMut(&mut Ui, Pos2, [f32; 2]) -> Outcome<T>,
) -> Outcome<T> {
    let sizable = least.is_some();
    let modal = kind == Kind::Question;
    // The window's own id, numbered when it isn't the first of its kind (#1741).
    let id = nth.id(id);
    let id = id.as_str();
    let key = egui::Id::unique(("dialog-pos", id));
    // The title in the interface language, numbered as the id (Win32 finds the window by it, so
    // it is used as is from here on).
    let title = nth.title(title);
    let title = title.as_str();
    // A style theme's title bar is ours (Windows, #45): drawn above the layout, which keeps its
    // size; the frame (win32::thin_frame) gives the caption to the client.
    let drawn = drawn_captions();
    let caption_h = if drawn {
        crate::winui::caption::CAPTION_H
    } else {
        0.0
    };
    let outer = [client[0], client[1] + caption_h];
    let vid = ViewportId::from_hash_of(id);
    // A new window: nothing kept about the last one applies to it (#440).
    if window_was_gone(ctx, key.with("window-pass")) {
        forget_window(ctx, vid, key);
    }
    if crate::app::phone::active(ctx) {
        // A phone: a page over the main window (phone.rs), its layout scrolled in it.
        crate::crash::window(id);
        if !crate::app::phone::next_sheet_native(ctx) {
            crate::app::phone::desktop_window(ctx, id);
        }
        let (out, closed) = crate::app::phone::sheet(ctx, key.with("sheet"), title, bg, |ui| {
            keyboard_to_click(ui.ctx());
            // Laid out wider than the phone: drawn smaller to fit (phone.rs).
            let out = crate::app::phone::fitted(ui, key, client[0], |ui| {
                scroll(ui, key, client, |ui, o| {
                    let _surface = winui::Surface::enter(o.x, o.x + client[0]);
                    body(ui, o, client)
                })
            });
            crate::chrome::tell_screen_readers(ui.ctx());
            out
        });
        let out = if closed { Outcome::Closed } else { out };
        if !matches!(out, Outcome::Open) {
            forget_window(ctx, vid, key);
        }
        return out;
    }
    // A new window waits while the graphics card finishes MDM's earlier work: making it would
    // hold the window thread until then (#3345). It opens in a later pass, as it is.
    if !crate::renderer::window_may_open(ctx, vid) {
        return Outcome::Open;
    }
    // As large as the screen allows at the interface size (#262): the rest scrolls. A window the
    // user resizes keeps asking for the size it opened with: the builder asking for another one
    // would size it again.
    let shown = if sizable {
        let start = key.with("start-size");
        ctx.data(|d| d.get_temp::<[f32; 2]>(start))
            .unwrap_or_else(|| {
                let s = shown_size(ctx, outer);
                ctx.data_mut(|d| d.insert_temp(start, s));
                s
            })
    } else {
        shown_size(ctx, outer)
    };
    // Its size now (resized by the user), as the last pass drew it.
    let now_key = key.with("size-now");
    let mut now = if sizable {
        ctx.data(|d| d.get_temp::<[f32; 2]>(now_key))
            .unwrap_or(shown)
    } else {
        shown
    };
    // Its least size changed while it is open (Download video's Sound row, which comes with a
    // video dubbed in several languages and goes with the next, #2848; Split into chapters' row,
    // which comes as the window is made narrower): its size changes by as much, as a fixed
    // window's does, and what the user added to it stays. Not while maximized. Followed in the
    // pass, from the size the window has there: the size the last pass drew is a step behind a
    // window being resized (the pass that sees the new least is the one its next size starts),
    // and framing it at that size pulled its edge back from under the pointer (#2888). Not while
    // the user drags its frame either: the window's least stays as it was when the drag began,
    // the layout scrolls meanwhile, and the window follows once the drag ends (a size changed
    // under the drag was put back at the pointer's next move, the window jumping both ways).
    let mut follow = None;
    let mut held = least;
    if let Some(least) = least {
        // Windows' move and size loop; elsewhere the window manager sizes the window on its own
        // and says nothing while it does, so the least is followed at once.
        #[cfg(windows)]
        let sizing = crate::win32::being_sized(title);
        #[cfg(not(windows))]
        let sizing = false;
        let was_key = key.with("least-was");
        let was = ctx.data(|d| d.get_temp::<[f32; 2]>(was_key));
        let maximized = ctx.input_for(vid, |i| i.viewport().maximized) == Some(true);
        if sizing {
            held = was.or(held);
            // A pass once the drag has ended, to follow then.
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        } else {
            ctx.data_mut(|d| d.insert_temp(was_key, least));
            if let Some(was) = was
                && was != least
                && !maximized
            {
                follow = Some(was);
            }
        }
    }
    // The least size a window the user resizes can be made, as the screen allows it (#2888): a
    // screen smaller than its layout's least (1366 x 768 at 150 %) scrolls the rest, as it does
    // a fixed window's, instead of holding the window larger than the screen.
    let room = least.and_then(|_| screen_room(ctx));
    let least_win = held.map(|l| least_window(l, caption_h, room));
    // Hidden until `keep_theme` has given it its theme (see there).
    let mut builder = crate::window_builder()
        .with_visible(false)
        .with_title(crate::i18n::os_text(title))
        .with_inner_size(shown)
        // The thin frame trims the sizing borders and keeps the size fixed; one the user
        // resizes keeps them.
        .with_resizable(drawn || sizable)
        .with_minimize_button(minimize)
        // One the user resizes can fill the screen too.
        .with_maximize_button(sizable);
    if let Some(least_win) = least_win {
        let mapped = ctx.data(|d| d.get_temp::<bool>(key.with("mapped")).unwrap_or(false));
        builder = floating(
            builder.with_min_inner_size(least_win),
            window_protocol(),
            mapped,
        );
    }
    // Every dialog carries the app icon: without one Windows draws its generic placeholder.
    builder = crate::quiet(builder.with_icon(crate::app_icon()));
    if modal {
        builder = builder.with_always_on_top();
    }
    if let Kind::Notice { on_top, .. } = kind {
        // Shown without activating it (winit: SW_SHOWNOACTIVATE), and the level always given,
        // so that dropping `on_top` turns topmost off (a missing level changes nothing).
        builder = builder.with_active(false).with_window_level(if on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        });
    }
    // Its place in the cascade (#1741), for `place` and `keep_placed`.
    ctx.data_mut(|d| d.insert_temp(key.with("cascade"), nth.cascade()));
    // A download's notice opens among the download windows (#3020).
    let stack =
        matches!(kind, Kind::Notice { stacked: true, .. }).then(|| (download_kind(id), 0.0));
    if let Some(p) = place(ctx, key, shown, stack) {
        builder = builder.with_position(p);
    }
    crate::crash::window(id);
    let out = ctx.show_viewport_immediate(vid, builder, |ui, _| {
        keyboard_to_click(ui.ctx());
        crate::winui::name_window(ui, title);
        // Painted in the pass that closes it too (see close_requested).
        let close = close_requested(ui);
        let out = egui::CentralPanel::no_frame()
            .frame(egui::Frame::new().fill(bg))
            .show(ui, |ui| {
                let origin = ui.max_rect().min;
                // A window the user resizes is laid out at the size it has, never under its least
                // (scrolled where the screen keeps it smaller, #2888). Its size is kept as it is,
                // for its frame and for `follow_least`.
                let (shown, client) = match least {
                    Some(least) => {
                        let has = ui.max_rect().size();
                        let mut size = [has.x, has.y];
                        if let (Some(was), Some(floor)) = (follow, least_win) {
                            size = follow_least(size, was, least, floor, room);
                            // Windows: framed again below at that size, the frame measured as
                            // when it opened (a title bar we draw has a frame of our own, which
                            // the system's sizing would miss).
                            #[cfg(windows)]
                            ui.ctx()
                                .data_mut(|d| d.remove::<[f32; 2]>(key.with("framed")));
                            #[cfg(not(windows))]
                            ui.ctx().send_viewport_cmd_to(
                                vid,
                                egui::ViewportCommand::InnerSize(vec2(size[0], size[1])),
                            );
                        }
                        ui.ctx().data_mut(|d| d.insert_temp(now_key, size));
                        let client = crate::scale::laid_out(
                            vec2(least[0], least[1]),
                            vec2(size[0], size[1] - caption_h),
                            ui.ctx().pixels_per_point(),
                        );
                        (size, [client.x, client.y])
                    }
                    None => (shown, client),
                };
                // The window's width, laid out from the right in a right-to-left interface (the
                // title bar; the layout under it has its own, scrolled with it).
                let _surface = winui::Surface::enter(origin.x, origin.x + shown[0]);
                // Our title bar's ×: like the window manager's, the window is painted in its
                // closing pass too (#207), then closes.
                let mut caption_close = false;
                if drawn {
                    use crate::winui::caption::CaptionButton;
                    let mut buttons = vec![(CaptionButton::Close, true)];
                    // Maximize (Restore while maximized), as the main window's.
                    if sizable {
                        buttons.push((CaptionButton::Maximize, true));
                    }
                    if minimize {
                        buttons.push((CaptionButton::Minimize, true));
                    }
                    let hwnd = ui.ctx().data(|d| d.get_temp::<isize>(key.with("hwnd")));
                    match drawn_title(ui, origin, shown[0], title, &buttons, hwnd) {
                        Some(CaptionButton::Close) => caption_close = true,
                        Some(CaptionButton::Minimize) => crate::dialogs::minimize(ui.ctx(), hwnd),
                        Some(CaptionButton::Maximize) => toggle_maximized(ui.ctx(), hwnd),
                        _ => {}
                    }
                }
                // The layout under the title bar, scrolled when the window is smaller.
                let below = egui::Rect::from_min_max(
                    origin + egui::vec2(0.0, caption_h),
                    ui.max_rect().max,
                );
                let mut rest = ui.new_child(egui::UiBuilder::new().max_rect(below));
                let out = scroll(&mut rest, key, client, |ui, o| {
                    let _surface = winui::Surface::enter(o.x, o.x + client[0]);
                    body(ui, o, client)
                });
                if caption_close { Outcome::Closed } else { out }
            })
            .inner;
        // A drop-down list opened from the keyboard, said to screen readers (#328).
        crate::chrome::tell_screen_readers(ui.ctx());
        if close { Outcome::Closed } else { out }
    });
    // The size it has now, as this pass drew it (followed its least, above).
    if sizable {
        now = ctx.data(|d| d.get_temp::<[f32; 2]>(now_key)).unwrap_or(now);
    }
    // A new scale keeps the size the user gave it.
    let rescaled = follow_scale(ctx, vid, key, now);
    // Elsewhere follow_scale asked the window manager itself.
    #[cfg(not(windows))]
    let _ = rescaled;
    // Give the window IDM's modal-dialog frame (3 px borders, 26 px caption) once it exists,
    // and again at a new size (a dialog that grows: the frame is sized from the client).
    #[cfg(windows)]
    {
        let framed = key.with("framed");
        let scale = ctx.input_for(vid, |i| i.pixels_per_point);
        // The size and whose title bar it is: either changing frames it again, as does a new
        // scale (the interface size, #262; another monitor's). A window the user resizes: the
        // size it opened with (`shown` stays that), framed again at the size it has now.
        let want = [shown[0], shown[1] + if drawn { 1e6 } else { 0.0 }];
        if rescaled || ctx.data(|d| d.get_temp::<[f32; 2]>(framed)) != Some(want) {
            let framed_h = if !drawn {
                None
            } else if sizable {
                crate::win32::sizable_thin_frame(title, now, scale)
            } else {
                crate::win32::thin_frame(title, shown, scale, None)
            };
            if drawn {
                if let Some(h) = framed_h {
                    ctx.data_mut(|d| {
                        d.insert_temp(framed, want);
                        d.insert_temp(key.with("hwnd"), h);
                    });
                }
            } else if crate::win32::dialog_frame(
                title,
                now,
                !crate::theme::dark_surface(),
                scale,
                owned_by_main(ctx, key, crate::win32::main_in_front),
                sizable,
            ) {
                ctx.data_mut(|d| d.insert_temp(framed, want));
            }
        }
    }
    // The main window's own (Linux, X11): said while the window is still hidden for its theme
    // (keep_theme shows it on a later pass) when the main window is already shown, else as soon
    // as it is (the first start's first passes come before it is mapped). Asked again on later
    // passes until done, for a few seconds' worth of them at most (a main window in the
    // notification area stays hidden).
    #[cfg(target_os = "linux")]
    if kind == Kind::OfMain && matches!(out, Outcome::Open) && !crate::offscreen() {
        const TRIES: u32 = 120;
        let told = key.with("of-main");
        let tries = key.with("of-main-tries");
        if ctx.data(|d| d.get_temp::<bool>(told)).is_none() {
            let n = ctx.data(|d| d.get_temp::<u32>(tries).unwrap_or(0));
            match crate::unix::belong_to_main(title) {
                Some(done) => {
                    ctx.data_mut(|d| d.insert_temp(told, done));
                }
                None if n + 1 >= TRIES => {
                    tracing::info!(
                        "window {title:?}: the main window isn't shown, left on its own"
                    );
                    ctx.data_mut(|d| d.insert_temp(told, false));
                }
                None => {
                    ctx.data_mut(|d| d.insert_temp(tries, n + 1));
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                }
            }
        }
    }
    let activate = dialog_activates_on_open(kind);
    keep_theme(
        ctx,
        ViewportId::from_hash_of(id),
        key,
        title,
        // Every dialog follows the mode (the light dialogs too), its caption the theme's surface.
        crate::theme::dark_surface(),
        matches!(out, Outcome::Open),
        activate,
    );
    // On the screen since an earlier pass: a window the user resizes may be resized from the next
    // one on ([`floating`]).
    if sizable && ctx.data(|d| d.get_temp::<bool>(key.with("shown")).unwrap_or(false)) {
        ctx.data_mut(|d| d.insert_temp(key.with("mapped"), true));
    }
    // A question takes the focus once it is shown (not while hidden for its theme), and so does
    // Download File Info on Linux (#484): asked for from the browser, it opened behind it.
    // Windows and macOS lift and focus in `keep_theme` once visible.
    let focused = key.with("focus-sent");
    let takes_focus = modal
        || (cfg!(all(not(windows), not(target_os = "macos")))
            && (is_file_info(id) || matches!(id, "video-page" | "torrent" | "grabber")));
    if takes_focus && matches!(out, Outcome::Open) && !crate::offscreen() {
        let shown = ctx.data(|d| d.get_temp::<bool>(key.with("shown")).unwrap_or(false));
        if shown && !ctx.data(|d| d.get_temp::<bool>(focused).unwrap_or(false)) {
            focus(ctx, ViewportId::from_hash_of(id));
            ctx.data_mut(|d| d.insert_temp(focused, true));
        }
    }
    #[cfg(windows)]
    if matches!(out, Outcome::Open) && (is_file_info(id) || QUEUE_GATES.contains(&id)) {
        keep_on_screen(ctx, key, title);
    }
    if !matches!(out, Outcome::Open) {
        // #1852: a dialog of the main window's, brought back from the taskbar's button, closes
        // leaving the focus on the taskbar: Windows doesn't hand it to the owner there, and the
        // main window behind it stays without the keyboard. Brought forward while the dialog
        // still has the focus (Windows allows it then), the main window is where the person's
        // click leaves them. Not while another program is in front, and never for a dialog
        // opened over one (its own window, not the main window's).
        #[cfg(windows)]
        if !crate::offscreen()
            && crate::win32::owned_by_main_window(title)
            && crate::win32::main_should_come_back()
        {
            let _ = crate::win32::bring_own_forward(crate::MAIN_TITLE);
        }
        forget_window(ctx, vid, key);
    }
    out
}

/// The protocol MDM's windows speak on Linux.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
enum Protocol {
    /// X11's, XWayland's too.
    X11,
    Wayland,
}

/// [`Protocol`] of this start; None elsewhere than on Linux, and on a desktop, which floats every
/// window: GNOME takes minimize and maximize away from one that says it is a dialog (X11, where
/// the window manager tells: `unix::csd::tiling_window_manager`), and KDE Plasma cuts off the close
/// button of one that can be resized only once it is on the screen (Wayland).
fn window_protocol() -> Option<Protocol> {
    #[cfg(test)]
    if let Some(p) = TEST_PROTOCOL.get() {
        return Some(p);
    }
    #[cfg(all(target_os = "linux", not(test)))]
    return if crate::unix::on_wayland() {
        (!crate::unix::desktop_has_taskbar()).then_some(Protocol::Wayland)
    } else {
        crate::unix::csd::tiling_window_manager().then_some(Protocol::X11)
    };
    #[cfg(not(all(target_os = "linux", not(test))))]
    None
}

#[cfg(test)]
thread_local! {
    /// The protocol a test's dialogs are opened with.
    static TEST_PROTOCOL: std::cell::Cell<Option<Protocol>> = const { std::cell::Cell::new(None) };
}

/// The builder of a dialog the user resizes, so that a tiling window manager floats it as it does
/// the fixed ones (#3615, #3341). Hyprland, sway, i3 and their kind float a window whose size is
/// fixed by themselves, and tile any other that doesn't say what it is; they decide once, when
/// the window first comes on the screen.
///
/// - X11: the window says it is a dialog (EWMH's type). Not the main window's transient: a
///   desktop brings the parent forward with its dialog, and a browser's download would bring the
///   main window up.
/// - Wayland, where a dialog can only be told by its parent (the same objection, and winit has
///   none): it opens at a fixed size, and can be resized once it is on the screen (`mapped`).
fn floating(
    builder: egui::ViewportBuilder,
    protocol: Option<Protocol>,
    mapped: bool,
) -> egui::ViewportBuilder {
    match protocol {
        None => builder,
        Some(Protocol::X11) => builder.with_window_type(egui::X11WindowType::Dialog),
        // winit kept the fixed size as the least and the largest: both are given again.
        Some(Protocol::Wayland) if mapped => builder.with_max_inner_size(egui::Vec2::INFINITY),
        Some(Protocol::Wayland) => egui::ViewportBuilder {
            min_inner_size: None,
            ..builder.with_resizable(false)
        },
    }
}

/// The least size of a window the user resizes (title bar included, `caption_h`) whose layout's
/// least is `least`, on a screen with `room` (scale::room): as large as the screen allows, as a
/// fixed window's ([`shown_size`]), the rest of its layout scrolled (#2888).
fn least_window(least: [f32; 2], caption_h: f32, room: Option<egui::Vec2>) -> [f32; 2] {
    let s = crate::scale::shown(vec2(least[0], least[1] + caption_h), room);
    [s.x, s.y]
}

/// The size `now` (title bar included) of a window the user resizes whose least layout went from
/// `was` to `least`: larger or smaller by as much, never under `floor` (its [`least_window`]),
/// nor larger than the screen's `room`.
fn follow_least(
    now: [f32; 2],
    was: [f32; 2],
    least: [f32; 2],
    floor: [f32; 2],
    room: Option<egui::Vec2>,
) -> [f32; 2] {
    let s = vec2(
        (now[0] + least[0] - was[0]).max(floor[0]),
        (now[1] + least[1] - was[1]).max(floor[1]),
    );
    let s = crate::scale::fit(s, room).max(vec2(floor[0], floor[1]));
    [s.x, s.y]
}

/// What a dialog's window keeps while it is open, forgotten: the next opening is a new one (its
/// text boxes start afresh).
fn forget_window(ctx: &egui::Context, vid: ViewportId, key: egui::Id) {
    let opened = opening_key_of(vid);
    ctx.data_mut(|d| {
        let n = d.get_temp::<u64>(opened).unwrap_or(0);
        d.insert_temp(opened, n + 1);
        d.remove::<bool>(key.with("focus-sent"));
        d.remove::<[f32; 2]>(key.with("start-size"));
        d.remove::<[f32; 2]>(key.with("size-now"));
        d.remove::<[f32; 2]>(key.with("least-was"));
        d.remove::<bool>(key.with("mapped"));
        d.remove::<bool>(key.with("of-main"));
        d.remove::<u32>(key.with("of-main-tries"));
    });
    forget_place(ctx, key);
    #[cfg(windows)]
    ctx.data_mut(|d| {
        d.remove::<[f32; 2]>(key.with("framed"));
        d.remove::<isize>(key.with("hwnd"));
        d.remove::<bool>(key.with("owned"));
    });
}

/// Whether this opening of a dialog is owned by the main window (Windows, `win32::dialog_frame`):
/// when it opens while the user works in the main window (`main_in_front`: it, or a dialog it
/// owns, in front), as IDM's dialogs are. One that opens over another program (Download File
/// Info or the duplicate question the browser asked for, a notice) or over a window of ours that
/// stands on its own (a progress window's question) stands on its own too: activating an owned
/// window brings its owner forward with it, so the main window came up behind it. Asked once per
/// opening, while the window is still hidden (before it takes the focus itself); a frame applied
/// again (a new size, another monitor's scale) keeps the answer.
#[cfg(windows)]
fn owned_by_main(ctx: &egui::Context, key: egui::Id, main_in_front: impl FnOnce() -> bool) -> bool {
    let owned = key.with("owned");
    if let Some(known) = ctx.data(|d| d.get_temp::<bool>(owned)) {
        return known;
    }
    let answer = main_in_front();
    ctx.data_mut(|d| d.insert_temp(owned, answer));
    answer
}

/// Whether the windows' title bars are ours: a style theme's on Windows (#45). Elsewhere the
/// window manager draws them, which takes no style of ours (Wayland places its own buttons).
pub fn drawn_captions() -> bool {
    cfg!(windows) && crate::theme::current().controls.caption != crate::palette::CaptionLook::System
}

/// A title bar we draw (where the window's frame is ours: win32::thin_frame), `width` points
/// wide at `o`, with `buttons` from the window's end; the button pressed. Where its buttons and
/// icon are goes to the window's hit test (win32::set_caption_hits), in client pixels, each
/// frame (`hwnd`: the window, once its frame is applied).
pub fn drawn_title(
    ui: &mut Ui,
    o: Pos2,
    width: f32,
    title: &str,
    buttons: &[(crate::winui::caption::CaptionButton, bool)],
    hwnd: Option<isize>,
) -> Option<crate::winui::caption::CaptionButton> {
    use crate::winui::caption::{CAPTION_H, CaptionButton};
    let rect = egui::Rect::from_min_size(o, egui::vec2(width, CAPTION_H));
    // A Maximize button is the frame's (Windows 11's Snap Layouts open over it): the system
    // hovers and presses it, and the bar draws what it says (as the main window's).
    let max_at = buttons
        .iter()
        .position(|(b, _)| *b == CaptionButton::Maximize);
    #[cfg(windows)]
    if let (Some(_), Some(h)) = (max_at, hwnd) {
        let m = crate::win32::max_button_state(h);
        crate::winui::caption::frame_maximize(m.hot, m.pressed);
    }
    // The faces its buttons show at rest stay clear of the window's border.
    #[cfg(windows)]
    if let Some(h) = hwnd {
        crate::winui::caption::frame_border(crate::win32::border_over_client(h));
        // The theme's frame and corners, as far as the system can (crate::chromeapply): a
        // dialog with Maximize is one the user sizes.
        let window = crate::chromeapply::Window {
            handle: h,
            ctx: ui.ctx(),
        };
        let caps = crate::chromeapply::capabilities(window);
        let frame = crate::chromeapply::FrameApply::new(
            crate::chromespec::current(),
            crate::theme::colors(),
            &caps,
            ui.ctx().pixels_per_point(),
            true,
            max_at.is_some(),
        );
        crate::chromeapply::apply(window, &frame);
        crate::winui::caption::frame_capabilities(caps);
    }
    let bar = crate::winui::caption::title_bar(ui, rect, title, buttons);
    #[cfg(windows)]
    if let Some(hwnd) = hwnd {
        let ppp = ui.ctx().pixels_per_point();
        let px = |r: egui::Rect| {
            let (a, b) = ((r.min - o) * ppp, (r.max - o) * ppp);
            [
                a.x.round() as i32,
                a.y.round() as i32,
                b.x.round() as i32,
                b.y.round() as i32,
            ]
        };
        crate::win32::set_caption_hits(
            hwnd,
            crate::win32::CaptionHits {
                strip_h: (CAPTION_H * ppp).round() as i32,
                icon: px(bar.icon),
                buttons: bar.buttons.iter().map(|r| px(*r)).collect(),
                max_button: max_at,
            },
        );
    }
    #[cfg(not(windows))]
    let _ = (hwnd, max_at);
    bar.pressed
}

/// Maximize the window (`hwnd` once its frame is applied), or restore it while it is: the
/// system's command, as the frame's own Maximize sends it (#874).
fn toggle_maximized(ctx: &egui::Context, hwnd: Option<isize>) {
    #[cfg(windows)]
    if let Some(h) = hwnd {
        crate::win32::toggle_maximized(h);
        return;
    }
    let _ = hwnd;
    let max = ctx.input(|i| i.viewport().maximized) == Some(true);
    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
}

/// What a press on a drawn window's frame (client-side decorations) leaves to its window:
/// [`csd_input`]'s answer.
#[cfg_attr(windows, allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FrameInput {
    /// A right-click on the title bar: the window menu, at the pointer (`unix::csd` asks the
    /// window manager for its own; else MDM shows one).
    Menu(Pos2),
}

/// Whether the window is maximized or full screen: no frame, corners or shadow then.
#[cfg_attr(windows, allow(dead_code))]
pub fn window_filled(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().maximized == Some(true) || i.viewport().fullscreen == Some(true))
}

/// A window whose title bar and frame MDM draws where the window manager doesn't frame it
/// (client-side decorations: Linux; theme API step 8). On Windows the frame's hit test does all
/// of this (win32::set_caption_hits). Through egui's portable viewport commands, so the window
/// manager moves and sizes the window (its snapping and tiling keep working):
/// - a drag on the bar `bar` moves the window (`StartDrag`: `_NET_WM_MOVERESIZE` on X11,
///   `xdg_toplevel.move` on Wayland);
/// - a double-click does what the platform says (`double_click`, `chromeapply::Capabilities`:
///   maximize or restore it on Linux, as GTK does; Wayland's setting for it can't be read);
/// - a press on an edge or a corner of `window` (the window inside its shadow's margin, which
///   the edges reach into) resizes it (`BeginResize`), each edge `edge` points wide but at least
///   6 pixels, the corners along twice that, the pointer's shape saying which ([`edge_at`]);
///   none while it is maximized, or when it isn't `resizable`;
/// - a right-click on the bar asks for the window menu.
///
/// Call it before the bar's buttons are made: they lie over the bar and keep their clicks.
#[cfg_attr(windows, allow(dead_code))]
pub fn csd_input(
    ui: &mut Ui,
    window: egui::Rect,
    bar: egui::Rect,
    edge: f32,
    resizable: bool,
    double_click: crate::chromeapply::DoubleClick,
) -> Option<FrameInput> {
    use egui::{PointerButton, Sense, ViewportCommand};
    let ctx = ui.ctx().clone();
    let filled = window_filled(&ctx);
    let mut out = None;
    let moved = ui.interact(bar, ui.scope_id().with("csd-bar"), Sense::click_and_drag());
    if moved.drag_started_by(PointerButton::Primary) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if moved.double_clicked() {
        use crate::chromeapply::DoubleClick;
        match double_click {
            DoubleClick::Maximize => ctx.send_viewport_cmd(ViewportCommand::Maximized(!filled)),
            DoubleClick::Minimize => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
            DoubleClick::Nothing => {}
        }
    }
    if moved.secondary_clicked() {
        let at = moved.interact_pointer_pos().unwrap_or(bar.left_center());
        out = Some(FrameInput::Menu(at));
    }
    if !resizable || filled {
        return out;
    }
    let ppp = ctx.pixels_per_point().max(0.1);
    let e = edge.max(6.0 / ppp);
    let c = 2.0 * e;
    // Where a shadow's margin is round the window (the area beyond `window`), the band in it
    // sizes the window and inside only the frame does, as GTK's windows have it: the list,
    // the panels and the status bar keep their presses up to the frame. Without one, the band
    // lies inside the window.
    let margin = (window.left() - ui.max_rect().left()).max(0.0);
    let inside = if margin > 0.0 { edge.max(1.0 / ppp) } else { e };
    let full = ui.max_rect().intersect(window.expand(e.min(margin)));
    // Read from the pointer itself, before any widget: the window's panels, lists and the status
    // bar's grip reach its edges, and egui's hit test gave them the press at some edges and not
    // at others (a widget under the pointer that takes clicks wins over a thin drag area). A
    // press on an edge sizes the window at once, as GTK's frames do; a menu or a popup open
    // over the edge keeps its clicks.
    let (hover, pressed) = ctx.input(|i| {
        (
            i.pointer.hover_pos(),
            i.pointer.button_pressed(PointerButton::Primary),
        )
    });
    let Some(at) = hover.filter(|p| full.contains(*p)) else {
        return out;
    };
    if ctx
        .layer_id_at(at)
        .is_some_and(|l| l.order > egui::Order::Middle)
    {
        return out;
    }
    if let Some((dir, cursor)) = edge_at(window, at, inside, c) {
        ctx.set_cursor_icon(cursor);
        if pressed {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }
    out
}

/// Which edge or corner of `window` sizes it from `at` ([`csd_input`]): within `e` of an edge
/// (inside or out), a corner where that is within `c` of the next edge too, as GTK's frames
/// and Windows' sizing borders do.
#[cfg_attr(windows, allow(dead_code))]
fn edge_at(
    window: egui::Rect,
    at: egui::Pos2,
    e: f32,
    c: f32,
) -> Option<(egui::ResizeDirection, egui::CursorIcon)> {
    use egui::{CursorIcon as C, ResizeDirection as D};
    let (l, t, r, b) = (window.left(), window.top(), window.right(), window.bottom());
    let (near_l, near_r) = (at.x < l + e, at.x > r - e);
    let (near_t, near_b) = (at.y < t + e, at.y > b - e);
    let (by_l, by_r) = (at.x < l + c, at.x > r - c);
    let (by_t, by_b) = (at.y < t + c, at.y > b - c);
    Some(match () {
        _ if (near_t && by_l) || (near_l && by_t) => (D::NorthWest, C::ResizeNorthWest),
        _ if (near_t && by_r) || (near_r && by_t) => (D::NorthEast, C::ResizeNorthEast),
        _ if (near_b && by_l) || (near_l && by_b) => (D::SouthWest, C::ResizeSouthWest),
        _ if (near_b && by_r) || (near_r && by_b) => (D::SouthEast, C::ResizeSouthEast),
        _ if near_t => (D::North, C::ResizeNorth),
        _ if near_b => (D::South, C::ResizeSouth),
        _ if near_l => (D::West, C::ResizeWest),
        _ if near_r => (D::East, C::ResizeEast),
        _ => return None,
    })
}

/// Whether the window manager asked this window to close (its title bar's ×, Alt+F4, a
/// `WM_DELETE_WINDOW`). The window must still be painted in that pass, and the request honoured
/// after it: egui clears a dialog's window to transparent black before each pass, so a pass that
/// paints nothing leaves a black window on screen until the window is destroyed (#207: one to
/// several seconds on Linux).
pub(crate) fn close_requested(ui: &Ui) -> bool {
    // macOS: Cmd+W closes it too (taken only when nothing else asked).
    ui.ctx().input(|i| i.viewport().close_requested())
        || (cfg!(target_os = "macos")
            && ui
                .ctx()
                .input_mut(|i| crate::app::consume_command_key(i, egui::Key::W)))
}

/// Bring dialog `id` to the front with the keyboard focus once it shows (a window that opens by
/// itself with news, such as a new version found at start, as apps announce theirs). Call every
/// frame while it should; true once done. Off-screen test runs never take the focus.
pub fn focus_when_shown(ctx: &egui::Context, id: &str) -> bool {
    let key = egui::Id::unique(("dialog-pos", id));
    let shown = ctx.data(|d| d.get_temp::<bool>(key.with("shown")).unwrap_or(false));
    if !shown {
        return false;
    }
    if !crate::offscreen() {
        raise(ctx, ViewportId::from_hash_of(id));
    }
    true
}

/// How many times the current window has closed (its text boxes' ids include it).
pub fn opening_key(ctx: &egui::Context) -> egui::Id {
    opening_key_of(ctx.viewport_id())
}

fn opening_key_of(viewport: ViewportId) -> egui::Id {
    egui::Id::unique(("dialog-opening", viewport))
}

/// IDM shows paths under the user profile relative to it: `Downloads\Compressed\a.zip`.
pub fn display_path(p: &Path) -> String {
    match dirs::home_dir().and_then(|h| p.strip_prefix(h).ok().map(Path::to_owned)) {
        Some(rel) => rel.display().to_string(),
        None => p.display().to_string(),
    }
}

/// Formats `p` via `display_path` with a trailing platform separator (`/` on Unix, `\` on Windows)
/// without doubling an existing separator on root paths.
fn format_remembered_folder(p: &Path, sep: char) -> String {
    let s = display_path(p);
    if s.ends_with(sep) {
        s
    } else {
        format!("{s}{sep}")
    }
}

/// The inverse of `display_path`: relative paths are under the user profile.
pub fn resolve_path(s: &str) -> PathBuf {
    let p = PathBuf::from(s.trim());
    if p.is_absolute() {
        p
    } else {
        dirs::home_dir().map_or(p.clone(), |h| h.join(p))
    }
}

/// IDM's dialog size text, e.g. `60.00  MB` (two spaces, as measured). A phone's screens,
/// which share it, write it as everywhere else on the phone: one space (`60.00 MB`).
pub fn dialog_size(b: u64) -> String {
    if cfg!(target_os = "android") {
        return model::size(b);
    }
    model::size(b).replacen(' ', "  ", 1)
}

// ---- Enter new address to download (client 560 × 115) --------------------------------------

#[derive(Default)]
pub struct AddUrl {
    pub address: String,
    pub auth: bool,
    pub login: String,
    pub password: String,
    error: Option<String>,
    /// The addresses entered before, newest first (the Address drop list).
    history: Vec<String>,
    list_open: bool,
    /// The address Options → Sites Logins was last looked up for, and the login it gave
    /// (#511): "Use authorization" shows it while the box is left as it was filled.
    looked_up: String,
    filled: Option<(String, String)>,
    /// The clipboard's link, read off the window's thread (#661).
    clip: crate::clipboard::Prefill,
    /// A phone: the address box was given the keys once, as the sheet opened (the keyboard
    /// comes up for it); a tap elsewhere afterwards keeps it down.
    focused: bool,
    /// "Add the page's files instead of the page" (`crate::pagefiles`): OK reads a web page's
    /// address for its files, to pick from in Link grabber. As it was last left.
    pub page_files: bool,
    /// The web page OK gave is being read for its files (`crate::pagefiles`): the window
    /// stays, says so, and OK waits for the answer.
    pub reading: bool,
}

pub struct NewUrl {
    pub url: Url,
    pub login: Option<(String, String)>,
}

impl AddUrl {
    /// The web page OK gave was read and had no files (or wasn't a page): why, in the window,
    /// which stays open to change the address or untick the box.
    pub fn not_read(&mut self, why: String) {
        self.reading = false;
        self.error = Some(why);
    }

    /// Opens like IDM's: pre-filled with the clipboard's text when it is an http(s) URL (or a
    /// magnet link: OK then opens Add torrent). The clipboard is read off the window's thread,
    /// and the address put in the box on the frame it comes ([`AddUrl::fill_from_clipboard`]).
    /// `page_files`: "Add the page's files instead of the page" as it was last left.
    pub fn from_clipboard(history: &[String], page_files: bool) -> Self {
        AddUrl {
            history: history.to_vec(),
            clip: crate::clipboard::Prefill::ask(),
            page_files,
            ..AddUrl::default()
        }
    }

    /// The clipboard's text in the box, when it is an address MDM downloads and the box is
    /// still empty (nothing typed or picked meanwhile).
    fn fill_from_clipboard(&mut self, clip: &str) {
        let clip = clip.trim();
        if !self.address.is_empty() {
            return;
        }
        // A wrapped link (#1782) is shown as the address inside it, the one that will be
        // downloaded.
        let inner;
        let clip = match crate::transfer::unwrapped(clip) {
            crate::transfer::Wrapped::Address(address) => {
                inner = address;
                inner.as_str()
            }
            _ => clip,
        };
        if let Ok(u) = Url::parse(clip)
            && (mdm_engine::supported(&u) || u.scheme() == "magnet")
        {
            self.address = clip.to_owned();
        }
    }

    /// "Use authorization" shows the Sites Logins entry the download will use for the address
    /// (#511): `site_login` is that same match (`Settings::site_login`). A login typed or
    /// changed in the box is left alone; one filled from Options follows the address.
    fn follow_site_login(&mut self, site_login: impl Fn(&Url) -> Option<(String, String)>) {
        if self.looked_up == self.address {
            return;
        }
        self.looked_up.clone_from(&self.address);
        let found = crate::model::parse_address(&self.address)
            .ok()
            .and_then(|u| site_login(&u));
        if found == self.filled {
            return;
        }
        let as_filled = match &self.filled {
            Some((user, pass)) => self.auth && self.login == *user && self.password == *pass,
            None => !self.auth && self.login.is_empty() && self.password.is_empty(),
        };
        if as_filled {
            self.auth = found.is_some();
            (self.login, self.password) = found.clone().unwrap_or_default();
        }
        self.filled = found;
    }

    /// The login OK hands on: none while the box shows the Sites Logins entry as it was filled,
    /// so the download keeps following Options, as it does without one.
    fn typed_login(&self) -> Option<(String, String)> {
        let own = (self.login.clone(), self.password.clone());
        (self.auth && self.filled.as_ref() != Some(&own)).then_some(own)
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        site_login: impl Fn(&Url) -> Option<(String, String)>,
    ) -> Outcome<NewUrl> {
        let phone = crate::app::phone::active(ctx);
        if let Some(clip) = self.clip.take() {
            self.fill_from_clipboard(&clip);
            // A phone: a link copied goes straight on to its sheet (Download File Info), where
            // the address can still be changed or pasted.
            if phone
                && let Ok(url) = crate::model::parse_address(&self.address)
                && crate::edition::refused(url.as_str()).is_none()
                && (mdm_engine::supported(&url) || url.scheme() == "magnet")
            {
                return Outcome::Done(NewUrl { url, login: None });
            }
        }
        self.follow_site_login(site_login);
        if phone {
            return self.phone(ctx);
        }
        let at = AddUrlLayout::for_window();
        window(
            ctx,
            "add-url",
            "Enter new address to download",
            at.client,
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                // i18n: noun: the web address (URL)
                winui::text(
                    &p,
                    o.x + at.address_label.x,
                    o.y + at.address_label.y,
                    crate::i18n::t("Address"),
                    winui::TEXT(),
                );
                let addr_rc = at.address.translate(o.to_vec2());
                let addr = winui::combo_edit(ui, addr_rc, &mut self.address);
                // An error about the address goes once it is edited.
                if addr.changed() {
                    self.error = None;
                }
                if ui.memory(|m| m.focused().is_none()) {
                    addr.request_focus();
                }
                // The arrow: the addresses entered before.
                if winui::combo_arrow(ui, addr_rc, "add-url", self.list_open).clicked()
                    || winui::combo_keys(ui, &addr)
                {
                    self.list_open = !self.list_open;
                }
                // Up / Down step through the addresses entered before.
                let at_history = self.history.iter().position(|h| *h == self.address.trim());
                if !self.list_open
                    && let Some(i) = winui::history_keys(ui, &addr, self.history.len(), at_history)
                {
                    self.address = self.history[i].clone();
                    self.error = None;
                }
                // Left / Right move its caret (#812); while its list is open, Escape closes
                // the list and the box keeps the keys.
                winui::keep_edit_keys(ui, &addr, self.list_open);
                let list_was_open = self.list_open;
                if self.list_open
                    && let Some(i) = winui::drop_list(
                        ui,
                        "add-url-history",
                        addr_rc,
                        &self.history,
                        crate::i18n::t("No addresses yet"),
                        &mut self.list_open,
                    )
                {
                    self.address = self.history[i].clone();
                    addr.request_focus();
                }
                // Enter presses the default button (OK), as in IDM, wherever the focus is.
                let _ = &addr;
                let enter = winui::enter_pressed(ui);

                if let Some(group) = at.group {
                    winui::group_box(
                        &p,
                        group.translate(o.to_vec2()),
                        Some(winui::caption_gap(
                            &p,
                            o.x + 20.0,
                            o.x + 124.0,
                            "Use authorization",
                            false,
                        )),
                    );
                }
                winui::checkbox(ui, o + at.check, &mut self.auth, "Use authorization", true);
                let label = if self.auth {
                    winui::TEXT()
                } else {
                    winui::TEXT_DISABLED()
                };
                winui::text(
                    &p,
                    o.x + at.login_label.x,
                    o.y + at.login_label.y,
                    // i18n: noun: the user name and password section
                    crate::i18n::t("Login"),
                    label,
                );
                winui::edit(
                    ui,
                    at.login.translate(o.to_vec2()),
                    &mut self.login,
                    self.auth,
                    false,
                );
                winui::text(
                    &p,
                    o.x + at.password_label.x,
                    o.y + at.password_label.y,
                    crate::i18n::t("Password"),
                    label,
                );
                winui::edit(
                    ui,
                    at.password.translate(o.to_vec2()),
                    &mut self.password,
                    self.auth,
                    true,
                );
                // A web page's files to pick from, instead of the page (`crate::pagefiles`).
                winui::checkbox(
                    ui,
                    o + at.page_files,
                    &mut self.page_files,
                    crate::pagefiles::TICK_LABEL,
                    true,
                );

                let (ok, cancel) = {
                    (
                        winui::button(
                            ui,
                            at.ok.translate(o.to_vec2()),
                            "OK",
                            ButtonKind::Default,
                            false,
                            None,
                        )
                        .clicked(),
                        winui::button(
                            ui,
                            at.cancel.translate(o.to_vec2()),
                            "Cancel",
                            ButtonKind::Normal,
                            false,
                            None,
                        )
                        .clicked(),
                    )
                };
                // i18n: Add URL window: shown while the web page at the address is read for its files ("Add the page's files instead of the page" ticked)
                let reading = self.reading.then(|| crate::i18n::t("Reading the page..."));
                if let Some(e) = reading.or(self.error.as_deref()) {
                    let color = if self.reading {
                        winui::TEXT()
                    } else {
                        winui::ERROR()
                    };
                    let (x, y, right) = at.error;
                    // Ends before the OK / Cancel buttons; whole on hover when cut.
                    // On the group box's top line, over a strip of the dialog's colour (as a
                    // caption sits on its line), not struck through by it.
                    let w = winui::text_width(&p, e).min(right - x) + 6.0;
                    winui::fill_l(
                        &p,
                        o.x + x - 3.0,
                        o.y + y - 10.0,
                        o.x + x - 3.0 + w,
                        o.y + y + 3.0,
                        winui::BG(),
                    );
                    winui::select_fit(
                        ui,
                        o.x + x,
                        o.y + y,
                        e,
                        color,
                        o.x + right,
                        false,
                        "add-url-error",
                    );
                }
                // Escape closes an open drop list first, then the dialog.
                if cancel || (!list_was_open && winui::escape_pressed(ui)) {
                    return Outcome::Closed;
                }
                // While the page is read, OK waits: pressed again, it would read it twice.
                if !self.reading && (ok || (enter && !list_was_open)) {
                    match crate::model::parse_address(&self.address) {
                        // A site this edition doesn't download from (edition.rs): why, here.
                        Ok(url) if crate::edition::refused(url.as_str()).is_some() => {
                            self.error = crate::edition::refused(url.as_str());
                        }
                        Ok(url) if mdm_engine::supported(&url) || url.scheme() == "magnet" => {
                            return Outcome::Done(NewUrl {
                                url,
                                login: self.typed_login(),
                            });
                        }
                        _ => self.error = Some(crate::i18n::t("Invalid address").into()),
                    }
                }
                Outcome::Open
            },
        )
    }

    /// The address typed or pasted, as OK hands it on: Done with it, or why not (`error`).
    fn go_on(&mut self) -> Outcome<NewUrl> {
        match crate::model::parse_address(&self.address) {
            // A site this edition doesn't download from (edition.rs): why, here.
            Ok(url) if crate::edition::refused(url.as_str()).is_some() => {
                self.error = crate::edition::refused(url.as_str());
            }
            Ok(url) if mdm_engine::supported(&url) || url.scheme() == "magnet" => {
                return Outcome::Done(NewUrl {
                    url,
                    login: self.typed_login(),
                });
            }
            _ => self.error = Some(crate::i18n::t("Invalid address").into()),
        }
        Outcome::Open
    }

    /// On a phone, the in-app Add link: the phone's "Add a link" sheet rising from the bottom,
    /// its address box with Paste first (the keys in it, so the keyboard comes up, and the
    /// sheet over it), "Use authorization" with Login and Password under it once ticked, then
    /// where the file will show. No OK or Cancel: a link pasted goes straight on, as one copied
    /// before does; a typed one when the keyboard's Go is pressed or typing stops on a whole
    /// address: a file's to the same sheet, going on without rising again, with its name, size
    /// and Save to (Download File Info), a torrent's, a video page's... to theirs. A tap above
    /// the sheet or Back cancels.
    fn phone(&mut self, ctx: &egui::Context) -> Outcome<NewUrl> {
        use crate::phonekit::{self as kit, Type};
        // The screen's own width: these sheets are built from the phone's parts (not zoomed).
        let width = ctx.content_rect().width();
        let (pad, w) = (16.0, width - 32.0);
        // The error under the address, as tall as its lines were last frame: a long one (the
        // Play edition's refusal of a YouTube address) is read whole, not cut (#2481).
        let error_key = egui::Id::unique(("add-url", "phone-error-h"));
        let error_h = if self.error.is_some() {
            ctx.data(|d| d.get_temp::<f32>(error_key)).unwrap_or(26.0)
        } else {
            0.0
        };
        let check_y = 88.0 + error_h;
        let row_h = (Type::BodyLarge.line() + 24.0).max(kit::dp::ROW_ONE);
        let file_y = check_y + row_h + if self.auth { 140.0 } else { 8.0 };
        let file_h = kit::dp::ROW_TWO.max(Type::BodyLarge.line() + Type::BodyMedium.line() + 24.0);
        let height = file_y + file_h + 16.0;
        crate::app::phone::sheet_rise(ctx, height);
        // Built from the phone's parts, whose text follows the font size itself.
        crate::app::phone::sheet_native(ctx);
        let t = kit::tones();
        window(
            ctx,
            "add-url",
            "Add a link",
            [width, height],
            false,
            winui::BG(),
            |ui, o| {
                let at = |x: f32, y: f32, w: f32, h: f32| {
                    egui::Rect::from_min_size(o + vec2(x, y), vec2(w, h))
                };
                let edited = phone_address_box(
                    ui,
                    at(pad, 22.0, w, 56.0),
                    &mut self.address,
                    "add-url",
                    self.error.is_some(),
                );
                if !self.focused {
                    edited.edit.request_focus();
                    self.focused = true;
                }
                if edited.changed {
                    self.error = None;
                }
                // A link pasted goes on at once, as a copied one does when the sheet opens.
                if edited.pasted
                    && let Ok(url) = crate::model::parse_address(&self.address)
                    && crate::edition::refused(url.as_str()).is_none()
                    && (mdm_engine::supported(&url) || url.scheme() == "magnet")
                {
                    crate::app::phone::sheet_continues(ui.ctx());
                    return self.go_on();
                }
                if let Some(e) = &self.error {
                    let g = kit::layout(ui, e, Type::BodySmall.font(), t.error, w - 16.0, 4);
                    let need = (g.size().y + 10.0).max(26.0);
                    if (need - error_h).abs() > 0.5 {
                        ui.ctx().data_mut(|d| d.insert_temp(error_key, need));
                        ui.ctx().request_repaint();
                    }
                    let x = kit::start_x(winui::rect(at(0.0, 0.0, width, 0.0)), pad + 16.0);
                    kit::draw_from_start(ui, g, x, o.y + 88.0 + 2.0);
                }
                // Use authorization: a switch row.
                let mut row_ui =
                    ui.new_child(egui::UiBuilder::new().max_rect(at(0.0, check_y, width, row_h)));
                let auth = crate::chrome::plain(crate::i18n::t("Use authorization")).0;
                if kit::row(
                    &mut row_ui,
                    egui::Id::unique(("add-url", "phone-auth")),
                    &kit::Row::new(&auth).trailing(kit::Trailing::Switch(self.auth)),
                )
                .clicked()
                {
                    self.auth = !self.auth;
                }
                if self.auth {
                    let mut y = check_y + row_h + 8.0;
                    for (label, password) in [
                        // i18n: noun: the user name and password section
                        (crate::i18n::t("Login"), false),
                        (crate::i18n::t("Password"), true),
                    ] {
                        let text = if password {
                            &mut self.password
                        } else {
                            &mut self.login
                        };
                        // The phone's one outlined field, its label on its top edge.
                        let id = egui::Id::unique(("add-url-auth", password));
                        kit::outlined(
                            ui,
                            winui::rect(at(pad, y + 8.0, w, 50.0)),
                            id,
                            id.with("edit"),
                            Some(label),
                            text,
                            &kit::FieldLook {
                                secret: password,
                                rows: 1,
                                ..Default::default()
                            },
                        );
                        y += 62.0;
                    }
                }
                // Where the file will show: a link's outline in its icon's place (Lucide
                // "link", in the hint's colour: a grey square there read as a broken icon), and
                // what to do, until the address is in; the file's own icon takes its place then.
                // No OK or Cancel: a link pasted goes on at once, a typed one when the
                // keyboard's Go is pressed or typing stops on a whole address; the sheet then
                // goes on as the file's (its name, size, Save to, Start / Later). Back, or a tap
                // above the sheet, closes it.
                let file_r = winui::rect(at(0.0, file_y, width, file_h));
                let tile_c = egui::pos2(kit::start_x(file_r, pad + 20.0), file_r.center().y);
                winui::paint_icon(
                    ui,
                    ui.painter(),
                    crate::icons::EmptyIcon::Links
                        .source(kit::dp::ICON as u32, t.on_surface_variant),
                    egui::Rect::from_center_size(tile_c, vec2(kit::dp::ICON, kit::dp::ICON)),
                );
                let text_x = pad + 40.0 + 16.0;
                let text_w = width - text_x - pad;
                // i18n: the phone's Add a link sheet, under the address until a link is in it
                let hint = crate::i18n::t("Paste or type a link: its file shows here");
                let g = kit::layout(
                    ui,
                    hint,
                    Type::BodyMedium.font(),
                    t.on_surface_variant,
                    text_w,
                    2,
                );
                let gh = g.size().y;
                kit::draw_from_start(
                    ui,
                    g,
                    kit::start_x(file_r, text_x),
                    file_r.center().y - gh / 2.0,
                );
                if winui::escape_pressed(ui) {
                    return Outcome::Closed;
                }
                if winui::enter_pressed(ui) {
                    let out = self.go_on();
                    if matches!(out, Outcome::Done(_)) {
                        crate::app::phone::sheet_continues(ui.ctx());
                    }
                    return out;
                }
                // Typing stopped a second ago on a whole address (a host with a dot, or this
                // computer's): it goes on.
                let typed_key = egui::Id::unique(("add-url", "phone-typed-at"));
                let now = ui.ctx().input(|i| i.time);
                if edited.changed && !edited.pasted {
                    ui.ctx().data_mut(|d| d.insert_temp(typed_key, now));
                }
                if let Some(at_t) = ui.ctx().data(|d| d.get_temp::<f64>(typed_key)) {
                    let whole = crate::model::parse_address(&self.address).is_ok_and(|u| {
                        u.scheme() == "magnet"
                            || u.host_str().is_some_and(|h| {
                                h.contains('.')
                                    || h == "localhost"
                                    || h.parse::<std::net::IpAddr>().is_ok()
                            })
                    });
                    if !whole || self.error.is_some() {
                        ui.ctx().data_mut(|d| d.remove_temp::<f64>(typed_key));
                    } else if now - at_t >= 1.0 {
                        ui.ctx().data_mut(|d| d.remove_temp::<f64>(typed_key));
                        let out = self.go_on();
                        if matches!(out, Outcome::Done(_)) {
                            crate::app::phone::sheet_continues(ui.ctx());
                        }
                        return out;
                    } else {
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_secs_f64(
                                1.0 - (now - at_t),
                            ));
                    }
                }
                Outcome::Open
            },
        )
    }
}

/// What the phone's address box ([`phone_address_box`]) gave in a pass.
struct AddressEdit {
    /// The text changed: typed, or put there by Paste.
    changed: bool,
    /// Paste put it there.
    pasted: bool,
    /// The text box itself (to give it the keys).
    edit: egui::Response,
}

/// The phone's address box (Add a link, in the in-app Add link's sheet and Download File Info's):
/// the outlined field at English `field` (from the page's origin), "Address" on its top edge (in
/// the error's red when `bad`), the address in it, and Paste in it, which puts in the
/// clipboard's first web, FTP or magnet address, else its whole text (Android lets an app read
/// the clipboard only when the person asks, so it is read on the tap). `key` names its parts.
fn phone_address_box(
    ui: &mut Ui,
    field: egui::Rect,
    text: &mut String,
    key: &str,
    bad: bool,
) -> AddressEdit {
    use crate::phonekit as kit;
    // The phone's one outlined text field (`kit::outlined`): "Address" on its top edge, the
    // outline in the accent (2 dp) while it has the keys, in the error colour when the address
    // isn't one; Paste inside its end.
    let edit_id = egui::Id::unique((format!("{key}-url"), "phone"));
    // i18n: noun: the web address (URL)
    let label = crate::i18n::t("Address");
    // i18n: verb: a button that puts the clipboard's text in the box beside it
    let paste_label = crate::i18n::t("Paste");
    let out = kit::outlined(
        ui,
        winui::rect(field),
        egui::Id::unique((format!("{key}-paste"), "field")),
        edit_id,
        Some(label),
        text,
        &kit::FieldLook {
            keyboard: kit::Keyboard::Url,
            error: bad,
            rows: 1,
            action: Some(paste_label),
            ..Default::default()
        },
    );
    let edit = out.response;
    let mut changed = edit.changed();
    let mut pasted = false;
    let paste_key = egui::Id::unique((format!("{key}-paste"), "ask"));
    if out.action {
        let ask = crate::clipboard::ask();
        ui.ctx().data_mut(|d| d.insert_temp(paste_key, ask));
    }
    // The clipboard's answer (a frame or two later): its first link, else its text.
    if let Some(ask) = ui
        .ctx()
        .data(|d| d.get_temp::<crate::clipboard::Ask>(paste_key))
        && let Some(clip) = crate::clipboard::answer(ask)
    {
        ui.ctx()
            .data_mut(|d| d.remove::<crate::clipboard::Ask>(paste_key));
        if let Some(clip) = clip.filter(|t| !t.trim().is_empty()) {
            // Its first web, FTP or magnet address, else the whole text.
            let link = clip
                .split_whitespace()
                .find(|w| {
                    let w = w.to_ascii_lowercase();
                    ["http://", "https://", "ftp://", "magnet:?"]
                        .iter()
                        .any(|s| w.starts_with(s))
                })
                .unwrap_or(clip.trim())
                .to_owned();
            *text = link;
            changed = true;
            pasted = true;
        }
    }
    AddressEdit {
        changed,
        pasted,
        edit,
    }
}

/// Where Add URL's parts are, from its client's top left: the desktop's window (IDM's, client
/// 560 × 93). A phone has its own sheet ([`AddUrl::phone`]).
struct AddUrlLayout {
    client: [f32; 2],
    /// Labels: where their text's baseline starts.
    address_label: Pos2,
    address: egui::Rect,
    /// The "Use authorization" box around the sign-in (none on a phone).
    group: Option<egui::Rect>,
    check: egui::Vec2,
    login_label: Pos2,
    login: egui::Rect,
    password_label: Pos2,
    password: egui::Rect,
    /// "Add the page's files instead of the page", under the sign-in.
    page_files: egui::Vec2,
    ok: egui::Rect,
    cancel: egui::Rect,
    /// The error's baseline start and where it must end.
    error: (f32, f32, f32),
}

impl AddUrlLayout {
    fn for_window() -> Self {
        let o = Pos2::ZERO;
        AddUrlLayout {
            client: [560.0, 115.0],
            address_label: egui::pos2(12.0, 25.0),
            address: r(o, 68.0, 11.0, 396.0, 21.0),
            group: Some(r(o, 11.0, 45.0, 453.0, 40.0)),
            check: vec2(20.0, 39.0),
            login_label: egui::pos2(84.0, 69.0),
            login: r(o, 116.0, 55.0, 117.0, 23.0),
            password_label: egui::pos2(289.0, 69.0),
            password: r(o, 342.0, 55.0, 113.0, 23.0),
            page_files: vec2(20.0, 94.0),
            ok: r(o, 475.0, 12.0, 79.0, 19.0),
            cancel: r(o, 475.0, 40.0, 79.0, 21.0),
            error: (140.0, 49.0, 465.0),
        }
    }
}

// ---- Download File Info (client 570 × 208) -------------------------------------------------

/// What Download File Info asks the disk about Save As (#743).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlaceAsk {
    pub dir: PathBuf,
    pub name: String,
    /// The place the early download already has, when there is one (#597): its own part and
    /// state files beside exactly this path are its own, not other data.
    pub own: Option<PathBuf>,
    /// A name MDM gave: numbered on when it is taken there (`naming::destination`). A typed one
    /// only has its folder looked at (its download is numbered as it starts if it is taken).
    pub number: bool,
}

/// The disk's answer: where the download goes, and whether its folder is there.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Found {
    pub dest: PathBuf,
    pub folder: bool,
}

/// How the disk is looked at: [`look`], or a test's slow one.
pub(crate) type Look = Arc<dyn Fn(&PlaceAsk) -> Found + Send + Sync>;

/// The engine's naming rules on the disk as it is now; on a thread of its own (it may wait).
/// Once the old files being deleted in that folder for a new start are gone (a duplicate
/// overwritten: its new copy takes its name, `naming::clear`).
fn look(ask: &PlaceAsk) -> Found {
    mdm_engine::naming::wait_cleared(&ask.dir);
    Found {
        dest: if ask.number {
            match &ask.own {
                // The download that started early is already writing here: its own part and
                // state files must not number it (#597).
                Some(own) if mdm_engine::naming::guess(&ask.dir, &ask.name) == *own => own.clone(),
                _ => mdm_engine::naming::destination(&ask.dir, &ask.name),
            }
        } else {
            ask.dir.join(&ask.name)
        },
        folder: ask.dir.is_dir(),
    }
}

/// Save As's place, looked at off the window's thread (#743, #751): a sleeping hard disk, a USB
/// drive or a network folder can take seconds to answer whether a name is taken, and the window
/// waited for it (the freeze report caught 8 s). Save As shows the name as given meanwhile
/// (fitted, without " (1)"), and takes the numbered one when the answer comes, unless it was
/// typed over. A download started before the answer is numbered as it starts
/// (`Destination::Free`, `Item::number_at_start`): nothing is overwritten either way.
pub(crate) struct SaveAsPlace {
    look: Look,
    repaint: Option<egui::Context>,
    /// The early download's own place (#597), if the dialog started one: Save As keeps that
    /// name even though its `.mdm.part` and `.mdm.json` sit beside it.
    own: Option<PathBuf>,
    /// The last question, Save As's text it is for (as the answer set it, once taken), and its
    /// answer to come. A new question asks on a thread of its own: one that hangs on a dead
    /// share holds up nothing else.
    asking: Option<(PlaceAsk, String, crate::launch::Asked<PlaceAsk, Found>)>,
}

impl SaveAsPlace {
    /// Looked at on the disk; `repaint` shows the answer when it comes.
    pub fn new(repaint: Option<&egui::Context>) -> Self {
        Self::with(Arc::new(look), repaint)
    }

    /// Looked at with `look` (a test's).
    pub fn with(look: Look, repaint: Option<&egui::Context>) -> Self {
        SaveAsPlace {
            look,
            repaint: repaint.cloned(),
            own: None,
            asking: None,
        }
    }

    /// The place the download this dialog started early has (#597); None when there is none.
    pub fn own(&mut self, own: Option<PathBuf>) {
        self.own = own;
    }

    /// `name` in `dir` as MDM names it: Save As's text for now (fitted, not numbered: no wait
    /// for the disk), its free numbered name asked for.
    pub fn name_in(&mut self, dir: &Path, name: &str) -> String {
        let shown = display_path(&mdm_engine::naming::guess(dir, name));
        let ask = PlaceAsk {
            dir: dir.to_owned(),
            name: name.to_owned(),
            own: self.own.clone(),
            number: true,
        };
        self.ask(ask, &shown);
        shown
    }

    fn ask(&mut self, ask: PlaceAsk, shown: &str) {
        if self
            .asking
            .as_ref()
            .is_some_and(|(a, s, _)| *a == ask && s == shown)
        {
            return;
        }
        let asked = crate::launch::Asked::default();
        let look = self.look.clone();
        // Never waits: the answer is taken on a later frame (`follow`).
        let _ = asked.get(
            &ask,
            std::time::Duration::MAX,
            std::time::Duration::ZERO,
            self.repaint.as_ref(),
            move |a| look(a),
        );
        self.asking = Some((ask, shown.to_owned(), asked));
    }

    /// Each frame, never waiting: once the answer has come for what Save As (`save_as`) still
    /// shows, a name MDM gave takes its free numbered name; whether its folder is there. None
    /// while it hasn't come, or when Save As was typed over since.
    pub fn follow(&mut self, save_as: &mut String) -> Option<bool> {
        let (ask, shown, asked) = self.asking.as_mut()?;
        if shown != save_as {
            return None;
        }
        let found = asked.answer(ask)?;
        if ask.number {
            *save_as = display_path(&found.dest);
            shown.clone_from(save_as);
        }
        Some(found.folder)
    }

    /// The last question's answer isn't taken any more (a name chosen in the Save dialog stays
    /// as chosen): the next [`Self::folder`] asks afresh about Save As as it is then.
    pub fn forget(&mut self) {
        self.asking = None;
    }

    /// Whether Save As's folder is there, as looked at for the text it shows (None: not known
    /// yet). A path typed in Save As is asked about here, as it is (its folder only).
    pub fn folder(&mut self, save_as: &mut String) -> Option<bool> {
        if let Some(there) = self.follow(save_as) {
            return Some(there);
        }
        if self.asking.as_ref().is_some_and(|(_, s, _)| s == save_as) {
            return None; // asked: the answer is on its way
        }
        let dest = resolve_path(save_as);
        let (Some(dir), Some(name)) = (dest.parent(), dest.file_name()) else {
            return None;
        };
        let ask = PlaceAsk {
            dir: dir.to_owned(),
            name: name.to_string_lossy().into_owned(),
            own: self.own.clone(),
            number: false,
        };
        self.ask(ask, &save_as.clone());
        self.follow(save_as)
    }
}

pub struct FileInfo {
    pub url: Url,
    pub login: Option<(String, String)>,
    /// Shown relative to the user profile, like IDM (`Downloads\Video\a.mp4`).
    pub save_as: String,
    pub category: Category,
    pub description: String,
    /// "Remember this path for … category"; starts as Options → Save to → "Change folder for
    /// … category on last selected" says.
    pub remember: bool,
    url_text: String,
    /// The URL box holds no address MDM downloads: Start and Later wait.
    url_bad: bool,
    /// Save As has been given the focus (once, when the dialog opens).
    focused: bool,
    /// To look an edited address up again, with the headers and options the download's own
    /// requests carry (app::RequestParts).
    rt: tokio::runtime::Handle,
    request: crate::app::RequestParts,
    probe: Probe,
    /// The phone's edited address waits briefly for typing to stop before a new look.
    phone_url_edited_at: Option<f64>,
    info: Option<Result<ProbeInfo, ProbeError>>,
    /// The look's open answer, for the download to read instead of asking again (#28).
    kept: Option<mdm_engine::KeptAnswer>,
    edited: bool,
    downloads: PathBuf,
    /// Options → Save to folders per category (label, folder).
    dirs: Vec<(String, String)>,
    /// The folder the command line's `/p` gave (#2633): Save
    /// As starts there, and keeps it when the look-up names the file, instead of the
    /// category's folder. A category picked in the window takes Save As to its own folder.
    given_dir: Option<PathBuf>,
    /// Options → Save to → one folder for every download (#1973): General's folder whatever
    /// the category, and "Remember this path" is General's.
    one_folder: bool,
    category_open: bool,
    /// The phone's pencil: the file's new name typed in a dialog (Android's pickers give a
    /// folder, never a name, #2474), over this window while open.
    renaming: Option<crate::phonekit::Dialog>,
    /// Browser request context for the download this dialog adds.
    pub context: mdm_ipc::Command,
    /// Start or Later held while the folder is looked at, and asked to be created when missing.
    asking: FolderGate<Start>,
    /// Save As's name was typed by the user (its keys), not given by MDM or the Save dialog
    /// since (#1447): a file already there under it is asked about as Start or Later is
    /// pressed (`replacing`), not numbered without a word.
    typed: bool,
    /// Start or Later held while the typed name is looked at on the disk, and asked about when a
    /// file is there (the duplicate question: replace it or number the name).
    replacing: ReplaceGate<Start>,
    /// The download already running while the dialog shows (Options → Downloads → "Start
    /// downloading immediately while displaying Download File Info dialog").
    pub early: Option<u64>,
    /// The folders downloads were saved to before, newest first (the Save As drop list).
    pub folders: Vec<String>,
    folders_open: bool,
    /// "+" was clicked: the app opens the new-category window.
    pub new_category: bool,
    /// The downloads waiting their turn behind this one (a browser selection's arrive one by
    /// one): Cancel asks whether they are cancelled too (#394). The app sets it each frame.
    pub waiting: usize,
    /// Cancel was pressed while some waited: the question is up, this dialog waits for it.
    cancel_ask: bool,
    /// The question's answer was Yes: the waiting ones are cancelled with this one (`Closed`
    /// comes with it; the app clears the waiting ones).
    pub cancel_all: bool,
    /// The debrid accounts (#44): which one this address goes through, if any.
    route: crate::debrid::Route,
    /// The account that takes the address ("Real-Debrid (labuser)"), as last looked at: the
    /// "Download through" line shows while there is one.
    through: Option<String>,
    /// "Download through …" unticked: downloaded directly instead (`Item::direct`). Unticked
    /// from the start when the browser had already started the download.
    pub direct: bool,
    /// Whether Save As names a folder, looked at off the window's thread: it is asked every
    /// frame, and a folder on a network share that doesn't answer would freeze the window.
    dest_dir: crate::launch::Asked<PathBuf, bool>,
    /// Save As's name numbered in its folder, and whether the folder is there, looked at off the
    /// window's thread (#743).
    place: SaveAsPlace,
    /// The file the system Save dialog asked "Replace?" about, answered Yes (#1088): the
    /// download replaces it as it completes, while Save As still names it ([`Self::replaces`]).
    replace: Option<PathBuf>,
    /// Set on the Save dialog's thread with its answer: whether it replaces a file
    /// (`winui::replaces_picked`).
    picked_replaces: Arc<std::sync::atomic::AtomicBool>,
    /// Its number among the Download File Info windows open at once (#1741): its window's id,
    /// title and place in the cascade, and those of the questions it asks. The app gives it.
    pub nth: Nth,
    /// A `.zip` address's one look at its end (#1775), once it was looked up: the address it
    /// was for and its answer, which Preview follows (its table when that came with it).
    zip_look: Option<(Url, ZipLook)>,
    /// Zip preview, open over this window.
    zip_preview: Option<crate::zippreview::ZipPreview>,
    /// The files ticked in Zip preview: Start (or Later) adds only them, as one download.
    pub zip_pick: Option<crate::zippreview::Chosen>,
    /// Send to (#2141): the paired MDMs, each with whether it takes this download only as a
    /// file (its edition doesn't download the address: it is downloaded here first). The app
    /// sets it each frame; none: no Send to button (and never in a phone's layout).
    pub peers: Vec<(String, bool)>,
    /// The MDM picked in Send to (by its place in `peers`): the app sends the address there
    /// (`Closed`), or adds the download here and hands its file over once done (`Done`).
    pub send_to: Option<usize>,
    /// Certificates allowed for this download only ("Continue once", #1964).
    pub once_certs: Vec<mdm_engine::AllowedCert>,
    /// Certificates the user chose "Always for this site" for while this dialog was open (#1964).
    pub new_allowed_certs: Vec<mdm_engine::AllowedCert>,
    /// Certificate warning prompt open over this Download File Info window (#1964).
    cert_ask: Option<(String, mdm_engine::CertInfo)>,
    /// The free space in Save As's folder (its volume's, through the nearest folder above it
    /// that is there), looked up off the window's thread: a network share can be slow to answer.
    free: crate::launch::Asked<PathBuf, Option<u64>>,
    /// The "not enough free space" notice's text while it is up (Start Download pressed for a
    /// download that won't fit where it goes).
    space_ask: Option<String>,
    /// Its client's size (#2488): the app gives the one the last window was left at (for this
    /// display scale), and reads back the one the user gives this one (`resized`). None: its
    /// least size.
    pub size: Option<[f32; 2]>,
    /// The size it opened with, as first laid out: until the user changes it, nothing is kept.
    opened_size: Option<[f32; 2]>,
    /// The display scale its window has (pixels per point), for the size kept.
    pub scale: f32,
    /// Save As as two boxes, the folder and the file name (#2488).
    split: SplitSaveAs,
}

/// Save As shown in two boxes (#2488), its folder and its file name, kept in step with the
/// whole path (`FileInfo::save_as`), which everything else in the dialog reads and sets as
/// before: the look-up's name, a category's folder, the folders saved to before, the Save
/// dialog and a name numbered in its folder show in the boxes as they come.
#[derive(Default)]
struct SplitSaveAs {
    folder: String,
    name: String,
    /// The whole path the boxes were last in step with. None: shown again from it.
    of: Option<String>,
}

impl SplitSaveAs {
    /// The boxes show `whole` when something other than them changed it.
    fn follow(&mut self, whole: &str) {
        if self.of.as_deref() == Some(whole) {
            return;
        }
        let (folder, name) = split_save_as(whole);
        self.folder = folder;
        self.name = name;
        self.of = Some(whole.to_owned());
    }

    /// A box was typed in: the whole path they make now. The boxes keep what was typed (a
    /// folder's last separator, a whole path typed in the name's box) until one is left.
    fn joined(&mut self) -> String {
        let whole = join_save_as(&self.folder, &self.name);
        self.of = Some(whole.clone());
        whole
    }

    /// A box was left: both show the whole path again, split where it splits (a whole path
    /// typed in the name's box goes to the two boxes).
    fn settle(&mut self) {
        self.of = None;
    }
}

/// The separators a path typed in Save As is split at: either slash on Windows, `/` elsewhere
/// (where `\` is a file name's own character).
fn save_as_separators() -> &'static [char] {
    if cfg!(windows) { &['\\', '/'] } else { &['/'] }
}

/// A Save As path (`Downloads\Video\a.mp4`, `C:\a.zip`, `/home/me/a.zip`) as its folder and its
/// file name, at its last separator; a root keeps its own (`C:\`, `/`). No separator: a name
/// alone, no folder.
fn split_save_as(whole: &str) -> (String, String) {
    match whole.rfind(save_as_separators()) {
        Some(i) => {
            let folder = &whole[..i];
            let folder = if folder.is_empty() || folder.ends_with(':') {
                &whole[..=i]
            } else {
                folder
            };
            (folder.to_owned(), whole[i + 1..].to_owned())
        }
        None => (String::new(), whole.to_owned()),
    }
}

/// The Save As path the two boxes make: the name in the folder. A whole path typed in the
/// name's box (`C:\Films\a.mp4`, `/tmp/a.mp4`, or with no folder given) is taken as it is, as
/// Save As takes it; a relative one (`Extras\a.mp4`) goes under the folder.
fn join_save_as(folder: &str, name: &str) -> String {
    let seps = save_as_separators();
    let whole = std::path::Path::new(name).is_absolute()
        || name.starts_with(seps)
        || (cfg!(windows) && name.as_bytes().get(1) == Some(&b':'));
    if whole || folder.is_empty() {
        name.to_owned()
    } else if folder.ends_with(seps) {
        format!("{folder}{name}")
    } else {
        format!("{folder}{}{name}", std::path::MAIN_SEPARATOR)
    }
}

/// How `FileInfo`'s background probe failed (#1964).
#[derive(Clone, Debug)]
enum ProbeError {
    Text(String),
    Cert(String, mdm_engine::CertInfo),
}

impl ProbeError {
    fn text(&self) -> &str {
        match self {
            ProbeError::Text(s) | ProbeError::Cert(s, _) => s,
        }
    }
}

/// [`FileInfo::zip_look`]'s answer, once it came.
type ZipLook =
    Arc<Mutex<Option<Result<Option<mdm_engine::remotezip::Listing>, mdm_engine::Error>>>>;

pub enum Start {
    Now,
    Later,
}

impl FileInfo {
    /// Opens the dialog and looks the URL up in the background (name, size), like IDM, with
    /// `request`'s headers (the download's own). A download from the browser needs no look-up:
    /// the browser has had the answer, and its name (a link's `download` name, a Unicode
    /// `filename*`) is the one it checked; asking again could get another.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        new: NewUrl,
        context: mdm_ipc::Command,
        request: crate::app::RequestParts,
        route: crate::debrid::Route,
        downloads: PathBuf,
        dirs: Vec<(String, String)>,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
    ) -> Self {
        let direct = crate::debrid::browser_started(&context);
        let through = route.through(&new.url);
        let from_browser = context
            .name
            .as_deref()
            .map(mdm_engine::naming::sanitize)
            .filter(|n| !n.is_empty());
        let name = from_browser
            .clone()
            .unwrap_or_else(|| crate::model::browser_guess(&new.url, &context));
        let category = Category::of_download(&name, new.url.as_str(), &context);
        // `/p` (#2633): the folder given, as the silent `/n` path saves to.
        let given_dir = context
            .dir
            .as_deref()
            .filter(|d| !d.trim().is_empty())
            .map(PathBuf::from);
        let folder = given_dir
            .clone()
            .unwrap_or_else(|| crate::model::category_folder(category, &downloads, &dirs));
        let mut place = SaveAsPlace::new(Some(ctx));
        let save_as = place.name_in(&folder, &name);
        let (probe, info) = match from_browser {
            Some(file_name) => (
                Probe::default(),
                Some(Ok(ProbeInfo {
                    final_url: context
                        .final_url
                        .as_deref()
                        .and_then(|u| Url::parse(u).ok())
                        .unwrap_or_else(|| new.url.clone()),
                    size: context.size,
                    file_name,
                    // The browser had the answer: nothing was asked of the server here.
                    server: None,
                    web_page: false,
                })),
            ),
            None => (start_probe(rt, ctx, &new.url, &request), None),
        };
        FileInfo {
            dest_dir: Default::default(),
            place,
            url_text: new.url.to_string(),
            url_bad: false,
            focused: false,
            rt: rt.clone(),
            request,
            url: new.url,
            login: new.login,
            save_as,
            category,
            description: String::new(),
            remember: false,
            probe,
            phone_url_edited_at: None,
            info,
            kept: None,
            edited: false,
            downloads,
            dirs,
            given_dir,
            one_folder: false,
            category_open: false,
            renaming: None,
            context,
            asking: FolderGate::default(),
            typed: false,
            replacing: ReplaceGate::default(),
            early: None,
            folders: Vec::new(),
            folders_open: false,
            new_category: false,
            waiting: 0,
            peers: Vec::new(),
            send_to: None,
            cancel_ask: false,
            cancel_all: false,
            route,
            through,
            direct,
            replace: None,
            picked_replaces: Default::default(),
            nth: Nth::FIRST,
            size: None,
            opened_size: None,
            scale: 0.0,
            split: SplitSaveAs::default(),
            zip_look: None,
            zip_preview: None,
            zip_pick: None,
            once_certs: Vec::new(),
            new_allowed_certs: Vec::new(),
            cert_ask: None,
            free: Default::default(),
            space_ask: None,
        }
    }

    /// Its window, to bring it to the front (the same address handed over again, #1741).
    pub fn viewport(&self) -> ViewportId {
        dialog_viewport(&self.nth.id(FILE_INFO))
    }

    /// Look the address up again as it will now be downloaded: through the debrid account
    /// or directly (#44), its name and size can differ.
    fn look_again(&mut self, ctx: &egui::Context) {
        self.request.opts.unlocker = self.route.unlocker(&self.url, self.direct);
        self.through = self.route.through(&self.url);
        self.probe = start_probe(&self.rt, ctx, &self.url, &self.request);
        self.info = None;
        // The old way's answer is closed.
        self.kept = None;
    }

    /// The account that takes the address appeared or changed (the services' host lists are
    /// read when MDM starts, and Options may change them while the dialog is open): looked up
    /// again its way. A download the browser had started keeps the browser's answer, and goes
    /// directly unless the line is ticked.
    fn follow_route(&mut self, ctx: &egui::Context) {
        let through = self.route.through(&self.url);
        if through == self.through {
            return;
        }
        if self.direct {
            self.through = through;
        } else {
            self.look_again(ctx);
        }
    }

    /// The URL box changed: a new address MDM downloads is the one to download (looked up
    /// again; its file name too, unless Save As was edited); anything else holds Start and
    /// Later back.
    fn url_edited(&mut self, ctx: &egui::Context) {
        match crate::model::parse_address(&self.url_text) {
            Ok(url) if mdm_engine::supported(&url) => {
                self.url_bad = false;
                if url == self.url {
                    return;
                }
                let from_browser = crate::debrid::browser_started(&self.context);
                if !self.edited {
                    let name = mdm_engine::naming::file_name(None, &url);
                    self.category = Category::of_download(&name, url.as_str(), &self.context);
                    let dir = self.start_folder(self.category);
                    self.save_as = self.place.name_in(&dir, &name);
                }
                // Another address: the browser's name, size and form are not its own, and on
                // another site neither are its cookies and page (never sent there).
                if url.origin() != self.url.origin() {
                    self.context.cookies = None;
                    self.context.cookie_jar.clear();
                    self.context.referer = None;
                    self.context.page_url = None;
                    self.request.headers.remove(reqwest::header::COOKIE);
                    self.request.opts.cookie_jar = None;
                    self.request.headers.remove(reqwest::header::REFERER);
                }
                self.context.name = None;
                self.context.size = None;
                self.context.mime = None;
                self.context.final_url = None;
                self.context.post = None;
                self.context.post_type = None;
                self.request.opts.post = None;
                self.request.opts.browser_final = None;
                self.request.headers.remove(reqwest::header::CONTENT_TYPE);
                // Another address isn't the download the browser had started: it goes through
                // the debrid account that takes its host (#44), unless the user unticked it.
                if from_browser {
                    self.direct = false;
                }
                self.url = url;
                self.look_again(ctx);
            }
            _ => self.url_bad = true,
        }
    }

    /// Cancel the old look immediately, but leave the address unjudged while typing.
    fn phone_url_changed(&mut self, now: f64) {
        self.phone_url_edited_at = Some(now);
        self.probe = Probe::default();
        self.kept = None;
        self.url_bad = false;
    }

    /// Look up only the address that remains after typing stops.
    fn phone_url_settled(&mut self, ctx: &egui::Context, now: f64) {
        let Some(at) = self.phone_url_edited_at else {
            return;
        };
        let remaining = 1.0 - (now - at);
        if remaining > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(remaining));
            return;
        }
        self.phone_url_edited_at = None;
        let previous = self.url.clone();
        self.url_edited(ctx);
        if self.url_bad {
            self.info = None;
        } else if self.url == previous && self.info.is_none() && self.request.opts.post.is_none() {
            self.look_again(ctx);
        }
    }

    /// Save As keeps its file name in `folder`.
    fn set_folder(&mut self, folder: &Path) {
        let name = Path::new(&self.save_as)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Fitted to the new folder too (#28): a deeper one leaves a long name less room.
        self.save_as = self.place.name_in(folder, &name);
        self.edited = true;
        // MDM's name in that folder now: numbered there when taken.
        self.typed = false;
    }

    /// The phone's Rename (#2474): Save As takes `name` in its own folder, as a name typed in
    /// Save As is taken (#1447): a file already there under it is asked about at Start or Later.
    /// The folder, and so the category's folder, stays as it is.
    fn rename_to(&mut self, name: &str) {
        let dir = self
            .dest()
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        self.save_as = display_path(&dir.join(name));
        self.place.forget();
        self.replace = None;
        self.typed();
    }

    /// Save As was typed in (#1447): the name is the user's, and a file already there under it
    /// is asked about as the download is started.
    fn typed(&mut self) {
        self.edited = true;
        self.typed = true;
    }

    /// The system Save dialog's answer (`winui::saved_name`): Save As takes its folder and the
    /// name typed there as a name typed in Save As is taken (#1088): not numbered. With
    /// `replace` (the dialog asked "Replace?" about that file and was answered Yes) the download
    /// replaces it as it completes, never before. Otherwise a name taken by the time the
    /// download starts is numbered then (`Item::number_at_start`), so nothing is overwritten.
    fn set_saved(&mut self, path: &Path, replace: bool) {
        self.save_as = display_path(path);
        self.edited = true;
        // A look at the disk still under way for the name shown before would number this one
        // if it is the same name (the user just chose it as it is).
        self.place.forget();
        self.replace = replace.then(|| self.dest());
        // The Save dialog asked its own question about a file there.
        self.typed = false;
    }

    /// The file the download replaces as it completes (`Item::replace_file`): the one the Save
    /// dialog was told to replace, while Save As still names it.
    pub fn replaces(&self) -> Option<PathBuf> {
        self.replace.clone().filter(|p| *p == self.dest())
    }

    /// The size the user gave its window (#2488), once it differs from the one it opened with,
    /// with its display scale in percent: kept for the next one at that scale.
    pub fn resized(&self) -> Option<(u32, [u32; 2])> {
        let size = self.size?;
        (self.opened_size.is_some_and(|o| o != size) && self.scale > 0.0).then(|| {
            (
                (self.scale * 100.0).round() as u32,
                size.map(|v| v.round() as u32),
            )
        })
    }

    /// "Remember this path for … category": the category and the folder to keep for it.
    pub fn remembered(&self) -> Option<(Category, String)> {
        self.remember.then(|| {
            let dir = Path::new(&self.save_as)
                .parent()
                .map(|d| d.display().to_string())
                .unwrap_or_default();
            (self.folder_category(), dir)
        })
    }

    /// The look's open answer, for the download of this address to start from (#28); taken
    /// once.
    pub fn take_kept(&mut self) -> Option<mdm_engine::KeptAnswer> {
        self.kept.take()
    }

    /// The address was looked up and answered (name and size known): the moment IDM starts an
    /// early download.
    pub fn probed(&self) -> bool {
        matches!(self.info, Some(Ok(_)))
    }

    /// The name in Save As is only the address's guess: not edited, and no answer (the
    /// browser's, the look-up's) gave one. The server names the file when it starts (#28).
    pub fn name_guessed(&self) -> bool {
        !self.edited && !self.probed()
    }

    /// A `.zip` (by Save As's name) on a web server: Preview looks inside it (#1775).
    fn is_zip(&self) -> bool {
        Path::new(&self.save_as)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
            && matches!(self.url.scheme(), "http" | "https")
    }

    /// Once a `.zip` address is looked up, one look at its end (one request): whether its
    /// server sends parts, so its files can be picked (Preview), and its table when it came
    /// with it. Again for another address; nothing for another type.
    fn follow_zip(&mut self) {
        if !self.is_zip() {
            self.zip_look = None;
            self.zip_pick = None;
            return;
        }
        if !self.probed() || self.zip_look.as_ref().is_some_and(|(u, _)| *u == self.url) {
            return;
        }
        self.zip_pick = None;
        let look: ZipLook = Default::default();
        let (out, url) = (look.clone(), self.url.clone());
        let (headers, opts, size) = (
            self.request.headers.clone(),
            self.request.opts.clone(),
            self.size(),
        );
        self.rt.spawn(async move {
            let got = mdm_engine::remotezip::look(&url, &headers, &opts, size).await;
            if let Err(e) = &got {
                tracing::info!("zip preview: no look inside: {e}");
            }
            *out.lock().unwrap() = Some(got);
        });
        self.zip_look = Some((self.url.clone(), look));
    }

    /// Preview's state for a `.zip`: enabled once its look found a server that sends parts;
    /// else greyed, with why (still looking, the server's refusal). None for another type.
    fn zip_preview_state(&self) -> Option<Result<(), String>> {
        if !self.is_zip() {
            return None;
        }
        let answer = self.zip_look.as_ref().map(|(_, l)| {
            l.lock()
                .unwrap()
                .as_ref()
                .map(|r| r.as_ref().map(|_| ()).map_err(crate::errors::describe))
        });
        Some(match answer.flatten() {
            Some(r) => r,
            // i18n: tooltip of Download File Info's greyed Preview button while MDM asks the server whether it can look inside the ZIP (#1775)
            None => Err(crate::i18n::t("Looking inside the ZIP...").to_owned()),
        })
    }

    /// Open Zip preview: with the look's table when it brought it, else it reads the table.
    fn open_zip_preview(&mut self, ctx: &egui::Context) {
        let listing = self
            .zip_look
            .as_ref()
            .and_then(|(_, l)| {
                l.lock()
                    .unwrap()
                    .as_ref()
                    .and_then(|r| r.as_ref().ok())
                    .cloned()
            })
            .flatten();
        let archive = Path::new(&self.save_as)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let ticked = self
            .zip_pick
            .as_ref()
            .map(|c| c.files.clone())
            .unwrap_or_default();
        self.zip_preview = Some(crate::zippreview::ZipPreview::new(
            self.nth.id("zip-preview"),
            archive,
            self.url.clone(),
            &self.request,
            self.size(),
            listing,
            ticked,
            &self.rt,
            ctx,
        ));
    }

    /// `/show zip-preview:N` (#1775's shots and checks): Zip preview opened as Preview opens
    /// it, its first `n` files ticked, once the look has answered. Whether it opened.
    pub fn open_zip_preview_when_ready(&mut self, n: usize, ctx: &egui::Context) -> bool {
        if self.zip_preview.is_some() || !matches!(self.zip_preview_state(), Some(Ok(()))) {
            return false;
        }
        self.open_zip_preview(ctx);
        if let Some(z) = &mut self.zip_preview {
            z.tick_first(n);
        }
        true
    }

    /// Where the files picked in Zip preview go: a folder named after the archive in Save As's
    /// folder (each file keeps its path in the archive there).
    pub fn zip_folder(&self) -> PathBuf {
        let dest = self.dest();
        let name = mdm_engine::naming::sanitize(&mdm_extract::base_name(&dest));
        let name = if name.is_empty() {
            "zip".to_owned()
        } else {
            name
        };
        dest.parent()
            .map_or_else(|| PathBuf::from(&name), |d| d.join(&name))
    }

    pub fn size(&self) -> Option<u64> {
        self.info
            .as_ref()
            .and_then(|i| i.as_ref().ok())
            .and_then(|i| i.size)
    }

    /// The chosen destination as an absolute path.
    pub fn dest(&self) -> PathBuf {
        resolve_path(&self.save_as)
    }

    /// The free space in Save As's folder as last looked up (off the window's thread, again
    /// every few seconds and for another folder): None until it has answered, or when the
    /// system can't tell.
    fn free_space(&self, ctx: &egui::Context) -> Option<u64> {
        let folder = self
            .dest()
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        self.free
            .get(
                &folder,
                std::time::Duration::from_secs(5),
                std::time::Duration::ZERO,
                Some(ctx),
                |d| free_space_at(d),
            )
            .flatten()
    }

    /// What Start would download: the files picked in Zip preview, else the whole file.
    fn start_size(&self) -> Option<u64> {
        match &self.zip_pick {
            Some(c) => Some(c.size),
            None => self.size(),
        }
    }

    /// The download won't fit in Save As's folder: (the bytes the download's own check needs
    /// there, the file and the room kept free beyond it; the free space there). None when it
    /// fits, or either isn't known. A download already running behind the dialog (#597) was
    /// checked as it started, and its file already takes some of the space; one sent to another
    /// device (Send to) isn't saved here: neither is warned about.
    fn wont_fit(&self, ctx: &egui::Context) -> Option<(u64, u64)> {
        if self.early.is_some() || self.send_to.is_some() {
            return None;
        }
        let (size, free) = (self.start_size()?, self.free_space(ctx)?);
        wont_fit(size, free).then_some((needed_space(size), free))
    }

    /// Start Download (`out`) for a download that won't fit in Save As's folder: the download's
    /// own check would refuse it as it starts, so it isn't started; a notice says why, and OK
    /// goes back to the dialog, to pick another folder (or Download Later, to start it once
    /// there is room). Download Later isn't held: the space is checked when it starts.
    fn ask_space(&mut self, ctx: &egui::Context, out: Outcome<Start>) -> Outcome<Start> {
        if matches!(out, Outcome::Closed) {
            self.space_ask = None;
            return out;
        }
        if let Outcome::Done(Start::Now) = out
            && self.space_ask.is_none()
        {
            let Some((needed, free)) = self.wont_fit(ctx) else {
                return out;
            };
            self.space_ask = Some(not_enough_space_text(needed, free));
        } else if self.space_ask.is_none() {
            return out;
        }
        let Some(text) = self.space_ask.take() else {
            return Outcome::Open;
        };
        if let Outcome::Open = not_enough_space(ctx, &text, self.nth) {
            self.space_ask = Some(text);
        }
        Outcome::Open
    }

    /// The place the download this dialog started early already has (#597): Save As's look
    /// keeps its own part and state files from counting its name as taken.
    pub fn set_early_place(&mut self, dest: Option<PathBuf>) {
        self.place.own(dest);
    }

    pub(crate) fn set_category(&mut self, c: Category) {
        self.category = c;
        // Picked in the window: its folder, not the one the command line gave (#2633).
        self.given_dir = None;
        let name = Path::new(&self.save_as)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let folder = self.folder_of(c);
        self.save_as = self.place.name_in(&folder, &name);
        self.typed = false;
    }

    /// Options → Save to → one folder for every download (#1973): Save As starts in General's
    /// folder, whatever the category.
    pub fn with_one_folder(mut self, on: bool) -> Self {
        if self.one_folder != on {
            self.one_folder = on;
            // A folder the command line gave stays (#2633).
            if !self.edited && self.given_dir.is_none() {
                self.set_category(self.category);
            }
        }
        self
    }

    /// The folder a download of `c` goes to (its category's, or General's with one folder).
    fn folder_of(&self, c: Category) -> PathBuf {
        crate::model::save_folder(c, self.one_folder, &self.downloads, &self.dirs)
    }

    /// The command line gave Save As's folder (`/p`, #2633), and no category was picked since:
    /// "Remember this path" starts unticked, as a script's folder isn't the user's choice of the
    /// category's folder (the silent `/n` never changes it either).
    pub fn folder_given(&self) -> bool {
        self.given_dir.is_some()
    }

    /// The folder Save As puts a name MDM gives in: the command line's `/p` folder (#2633),
    /// else `c`'s ([`Self::folder_of`]).
    fn start_folder(&self, c: Category) -> PathBuf {
        self.given_dir.clone().unwrap_or_else(|| self.folder_of(c))
    }

    /// The category whose folder Save As starts in and "Remember this path" changes.
    fn folder_category(&self) -> Category {
        crate::model::folder_category(self.category, self.one_folder)
    }

    /// Whether Save As's folder is there, as looked at off the window's thread for the name it
    /// shows now (None: not known yet). A name MDM gave has its free numbered name by then.
    pub fn folder_found(&mut self) -> Option<bool> {
        self.place.folder(&mut self.save_as)
    }

    /// Start or Later (`out`) with a name typed in Save As that is a file already there (#1447):
    /// held while the disk is looked at (`exists`, off the window's thread), then the duplicate
    /// question about it (`show`). Overwrite: the download replaces that file as it completes
    /// ([`Self::replaces`], as the Save dialog's Replace? does); numbered name: as before, the
    /// download is numbered as it starts; Cancel: back to the dialog. A name MDM gave, and the
    /// early download's own place (its file finished behind the dialog), ask nothing.
    fn ask_replace(
        &mut self,
        ctx: &egui::Context,
        out: Outcome<Start>,
        exists: impl FnOnce(&Path) -> bool + Send + 'static,
        show: impl FnOnce(&mut Duplicate, &egui::Context) -> Outcome<usize>,
    ) -> Outcome<Start> {
        let dest = self.dest();
        let typed = self.typed && self.place.own.as_ref() != Some(&dest);
        let nth = self.nth;
        let show = move |d: &mut Duplicate, ctx: &egui::Context| {
            d.nth = nth;
            show(d, ctx)
        };
        match ensure_replace_asked(ctx, &mut self.replacing, out, &dest, typed, exists, show) {
            Outcome::Done((start, replace)) => {
                // A typed name's answer is the one that counts (a Replace? answered in the Save
                // dialog before it was typed over is not).
                if typed {
                    self.replace = replace.then_some(dest);
                }
                Outcome::Done(start)
            }
            Outcome::Open => Outcome::Open,
            Outcome::Closed => Outcome::Closed,
        }
    }

    /// The dialog; Start (or Download Later) waits for a missing folder to be created, for
    /// the question about a file already there under a typed name (#1447), and for the one
    /// about a download that won't fit in the free space there.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        icons: &mut crate::chrome::ShellIcons,
    ) -> Outcome<Start> {
        let folder = self
            .dest()
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let out = self.dialog(ctx, icons);
        let out = ensure_folder_for(ctx, &mut self.asking, out, &folder, self.nth);
        let out = self.ask_replace(ctx, out, |d| d.is_file(), Duplicate::show);
        let out = self.ask_space(ctx, out);
        // #394: more downloads wait their turn behind this one (the browser's selected links):
        // Cancel (the button, Escape, the window's ×) asks whether they are cancelled too.
        if matches!(out, Outcome::Closed) && self.waiting > 0 && !self.cancel_ask {
            self.cancel_ask = true;
        }
        if self.cancel_ask {
            // The question answers for the dialog: a Start pressed meanwhile waits for it, as
            // with the Create folder question.
            return match cancel_waiting(ctx, self.waiting, self.nth) {
                Outcome::Done(all) => {
                    self.cancel_ask = false;
                    self.cancel_all = all;
                    Outcome::Closed
                }
                // The question's own ×: as No, this one alone is skipped.
                Outcome::Closed => {
                    self.cancel_ask = false;
                    Outcome::Closed
                }
                Outcome::Open => Outcome::Open,
            };
        }
        out
    }

    /// The look-up's answer, once it came: Save As takes the name it gives, in the folder it
    /// starts in (`/p`'s or the category's, [`Self::start_folder`]), unless Save As was edited.
    fn take_probe(&mut self) {
        if self.info.is_some() {
            return;
        }
        let Some(res) = self.probe.slot.lock().unwrap().take() else {
            return;
        };
        let res = res.map(|(pi, kept)| {
            self.kept = kept;
            pi
        });
        if let (Ok(pi), false) = (&res, self.edited) {
            // The site is still the page it came from; without one, where the file is.
            self.category =
                Category::of_download(&pi.file_name, pi.final_url.as_str(), &self.context);
            let dir = self.start_folder(self.category);
            self.save_as = self.place.name_in(&dir, &pi.file_name);
        }
        if let Err(ProbeError::Cert(reason, info)) = &res {
            self.cert_ask = Some((reason.clone(), info.clone()));
        }
        self.info = Some(res);
    }

    fn dialog(
        &mut self,
        ctx: &egui::Context,
        icons: &mut crate::chrome::ShellIcons,
    ) -> Outcome<Start> {
        self.take_probe();
        // The name numbered in its folder, once the disk has answered (#743).
        self.place.follow(&mut self.save_as);
        if self.phone_url_edited_at.is_none() {
            self.follow_route(ctx);
            self.follow_zip();
        }
        if let Some(z) = &mut self.zip_preview {
            match z.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.zip_preview = None,
                Outcome::Done(chosen) => {
                    self.zip_pick = (!chosen.files.is_empty()).then_some(chosen);
                    self.zip_preview = None;
                }
            }
        }
        let zip_state = self.zip_preview_state();
        let mut open_zip = false;
        // The "Download through" line (#44) takes a row of its own while an account takes the
        // address: the window grows by it.
        let dy = if self.through.is_some() { 26.0 } else { 0.0 };
        // Preview has 92 px for its label in this language (#192), from 8 px after the group box
        // (it ends at 462) to the window's edge (562): where it needs more, the window grows by it
        // and the right column (icon, size, Preview) widens, its centre moving by half of it.
        let measure = ctx.layer_painter(egui::LayerId::background());
        let preview_w = winui::button_fit_width(&measure, "Preview", 73.0, f32::INFINITY);
        // The free space line under the size needs its whole width too (#2734: Arabic's was cut
        // at the window's edge), measured with a free space of thousands of gigabytes so the
        // window doesn't change as the disk answers, or with the real one when it is longer.
        let free_w = [Some(9_999u64 << 30), self.free_space(ctx)]
            .into_iter()
            .flatten()
            .map(|free| winui::text_width(&measure, &free_line(free)).ceil())
            .fold(0.0, f32::max);
        let wide = (preview_w.max(free_w) - 92.0).max(0.0);
        let cx = (wide / 2.0).floor();
        // Its own names for what opens from it (drop lists, the Save dialog): several may be
        // open at once (#1741), each with its own.
        let nth = self.nth;
        let own = |base: &str| nth.id(base);
        let lay = FileInfoLayout::desktop(wide, cx, dy, 0.0, 0.0);
        // As large as the user last left it (#2488), never under its least (nor larger than
        // the screen: `sizable_window_nth`).
        let kept = self.size.unwrap_or([0.0; 2]);
        let start = [kept[0].max(lay.client[0]), kept[1].max(lay.client[1])];
        // The boxes show Save As as it is now (#2488).
        self.split.follow(&self.save_as);
        let out = if crate::app::phone::active(ctx) {
            self.phone_window(ctx, nth, &mut open_zip)
        } else {
            sizable_window_nth(
                ctx,
                FILE_INFO,
                "Download File Info",
                lay.client,
                start,
                true,
                winui::BG(),
                nth,
                |ui, o, size| {
                    // Widened by the user (#2488): the boxes widen by what it gained, and the
                    // right column (icon, size, Preview) moves with the edge, as wide as before.
                    let g = (size[0] - lay.client[0]).max(0.0);
                    // Made taller: the last rows stay at its bottom.
                    let h = (size[1] - lay.client[1]).max(0.0);
                    // Its size kept for the next one, at this display scale; not while
                    // maximized (the size it is restored to is the one kept).
                    let maximized = ui.ctx().input(|i| i.viewport().maximized) == Some(true);
                    if !maximized {
                        self.opened_size.get_or_insert(size);
                        self.size = Some(size);
                        self.scale = ui.ctx().pixels_per_point();
                    }
                    let col_w = 92.0 + wide;
                    let (wide, cx) = (wide + g, cx + g);
                    let lay = FileInfoLayout::desktop(wide, cx, dy, g, h);
                    let p = ui.painter().clone();
                    let v = o.to_vec2();
                    lay.url_label.draw(&p, o, crate::i18n::t("URL"));
                    let url_rc = lay.url.translate(v);
                    let url_box = winui::edit(ui, url_rc, &mut self.url_text, true, false);
                    // An edited address is the one downloaded (it was ignored before).
                    if url_box.changed() {
                        self.url_edited(ui.ctx());
                    }
                    if self.url_bad {
                        winui::error_frame(&p, url_rc);
                    }

                    // i18n: noun: label before the list of categories
                    lay.category_label.draw(&p, o, crate::i18n::t("Category"));
                    let cat_rect = lay.category.translate(v);
                    let shown = self.category.shown();
                    // Its icon, the Categories tree's (#2008).
                    let icon = winui::ItemIcon::Shell(self.category.icon());
                    let cat = winui::combo_icon(ui, cat_rect, &shown, Some(&icon), "category");
                    if cat.clicked()
                        || winui::combo_keys(ui, &cat)
                        || winui::take_open_for_shot("category")
                    {
                        self.category_open = !self.category_open;
                    }
                    let category_was_open = self.category_open;
                    // "+": a new category (the app's category window).
                    let new_category = winui::small_button(ui, lay.new_category.translate(v), "+");
                    winui::name(&new_category, crate::i18n::t("Add category"));
                    if new_category.clicked() {
                        self.new_category = true;
                    }

                    // Save As in two boxes (#2488): Save to, its folder (the folders saved to
                    // before, "..."), and File name under it. Each typed in makes Save As anew.
                    let whole = self.dest().display().to_string();
                    // i18n: Download File Info: label before the folder the file is saved in (its name has a box of its own under it)
                    lay.save_label.draw(&p, o, crate::i18n::t("Save to"));
                    let save_rc = lay.save.translate(v);
                    let save = winui::combo_edit(ui, save_rc, &mut self.split.folder);
                    // The whole path, the folder and the name, on hover (#2488).
                    let save = save.on_hover_text(whole.as_str());
                    // i18n: Download File Info: label before the file's name (its folder is in Save to, above)
                    lay.name_label.draw(&p, o, crate::i18n::t("File name"));
                    let name_rc = lay.name.translate(v);
                    let name_box = winui::edit(ui, name_rc, &mut self.split.name, true, false);
                    let name_box = name_box.on_hover_text(whole.as_str());
                    // Opened, the keys are in File name (the name is what one changes here).
                    if !self.focused {
                        name_box.request_focus();
                        self.focused = true;
                    }
                    if save.changed() || name_box.changed() {
                        self.save_as = self.split.joined();
                        self.typed();
                    }
                    if save.lost_focus() || name_box.lost_focus() {
                        self.split.settle();
                    }
                    if self.name_too_long() {
                        winui::error_frame(&p, name_rc);
                    }
                    // The arrow: the folders saved to before.
                    if winui::combo_arrow(ui, save_rc, "save-as", self.folders_open).clicked()
                        || winui::combo_keys(ui, &save)
                    {
                        self.folders_open = !self.folders_open;
                    }
                    // Up / Down step through the folders saved to before (the file name stays).
                    let dir = Path::new(&self.save_as).parent().map(|d| d.to_path_buf());
                    let at = self
                        .folders
                        .iter()
                        .position(|f| dir.as_deref() == Some(resolve_path(f).as_path()));
                    if !self.folders_open
                        && let Some(i) = winui::history_keys(ui, &save, self.folders.len(), at)
                    {
                        let folder = resolve_path(&self.folders[i]);
                        self.set_folder(&folder);
                        self.edited = true;
                    }
                    // Left / Right move its caret, not the focus to "..." beside it (#812).
                    winui::keep_edit_keys(ui, &save, self.folders_open);
                    let folders_were_open = self.folders_open;
                    if self.folders_open {
                        let shown: Vec<String> = self
                            .folders
                            .iter()
                            .map(|f| display_path(Path::new(f)))
                            .collect();
                        if let Some(i) = winui::drop_list(
                            ui,
                            &own("save-as-history"),
                            save_rc,
                            &shown,
                            crate::i18n::t("No folders yet"),
                            &mut self.folders_open,
                        ) {
                            let folder = PathBuf::from(&self.folders[i]);
                            self.set_folder(&folder);
                        }
                    }
                    // "...": the system's Save dialog, its folder and file name (#1088).
                    let browse = winui::small_button(ui, lay.browse.translate(v), "...");
                    winui::name(&browse, crate::i18n::t("Browse"));
                    if browse.clicked() {
                        let dest = self.dest();
                        let dir = dest.parent().map(Path::to_path_buf).unwrap_or_default();
                        let name = dest
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let title = crate::i18n::t("Save As").to_owned();
                        let replaces = self.picked_replaces.clone();
                        winui::start_pick(ui.ctx(), &own("file-info-save-as"), move || {
                            let picked = winui::save_dialog(&title, &dir, &name).save_file()?;
                            let saved = winui::saved_name(&name, &picked);
                            // On the dialog's thread: it looks at the disk.
                            replaces.store(
                                winui::replaces_picked(&picked, &saved),
                                std::sync::atomic::Ordering::Relaxed,
                            );
                            Some(saved)
                        });
                    }
                    if let Some(path) = winui::picked(ui.ctx(), &own("file-info-save-as")) {
                        let replace = self
                            .picked_replaces
                            .load(std::sync::atomic::Ordering::Relaxed);
                        self.set_saved(&path, replace);
                    }

                    let caption = crate::i18n::fmt(
                        crate::i18n::t("Remember this path for \"{category}\" category"),
                        &[("category", &self.folder_category().shown())],
                    );
                    if let Some(group) = lay.group {
                        let gap_end = o.x + 122.0 + winui::text_width(&p, &caption) + 5.0;
                        winui::group_box(&p, group.translate(v), Some((o.x + 104.0, gap_end)));
                    }
                    winui::checkbox(ui, o + lay.remember, &mut self.remember, &caption, true);
                    let folder = format_remembered_folder(
                        &self.folder_of(self.category),
                        std::path::MAIN_SEPARATOR,
                    );
                    let folder_rc = lay.folder.translate(v);
                    // Greyed as IDM shows it, and still selected and copied (D2527).
                    let folder_resp =
                        winui::readonly_greyed(ui, folder_rc, &folder, "remembered-folder");
                    winui::name(&folder_resp, crate::i18n::t("Category folder"));

                    // i18n: noun: label before a free-text box describing the file
                    lay.description_label
                        .draw(&p, o, crate::i18n::t("Description"));
                    winui::edit(
                        ui,
                        lay.description.translate(v),
                        &mut self.description,
                        true,
                        false,
                    );

                    // Through a debrid account (#44): ticked, the service unlocks the link; unticked,
                    // the address is downloaded directly. Either way it is looked up again.
                    if let Some(through) = &self.through {
                        let mut on = !self.direct;
                        let caption = crate::i18n::fmt(
                            // i18n: Download File Info: a check box, ticked when the download goes through the user's debrid account; {service} the service and the account, "Real-Debrid (labuser)". Unticked: downloaded directly
                            crate::i18n::t("Download through {service}"),
                            &[("service", through)],
                        );
                        winui::checkbox_until(
                            ui,
                            o + lay.through,
                            &mut on,
                            &caption,
                            true,
                            Some(o.x + lay.right),
                        );
                        if on == self.direct {
                            self.direct = !on;
                            self.look_again(ui.ctx());
                        }
                    }

                    // Where the server is (#140), as the look saw it: "..." while it looks; blank when
                    // nothing was asked (the browser had the answer). When the look failed, why, in
                    // words (#762: a refused certificate said so), where the size says "Error".
                    // i18n: label before where a download's server is (its country and round trip)
                    lay.server_label.draw(&p, o, crate::i18n::t("Server"));
                    let (sx, sy) = (o.x + lay.server.x, o.y + lay.server.y);
                    match &self.info {
                        None => {
                            crate::whereis::line(ui, sx, sy, o.x + lay.right, None, &own(FILE_INFO))
                        }
                        Some(Ok(pi)) => {
                            if let Some(server) = &pi.server {
                                let seen = crate::whereis::Seen::from(server);
                                crate::whereis::line(
                                    ui,
                                    sx,
                                    sy,
                                    o.x + lay.right,
                                    Some(&seen),
                                    &own(FILE_INFO),
                                );
                            }
                        }
                        Some(Err(reason)) => {
                            let text = reason.text();
                            winui::select_fit(
                                ui,
                                sx,
                                sy,
                                text,
                                winui::ERROR(),
                                o.x + lay.right,
                                false,
                                own("file-info-failed"),
                            );
                        }
                    }

                    // Held back while the address or the file's name can't be downloaded to (an
                    // empty Save As, or a folder, made it the profile folder).
                    let blocked = self.start_blocked(ui.ctx());
                    let (later_kind, start_kind) = if blocked.is_some() {
                        (ButtonKind::Disabled, ButtonKind::Disabled)
                    } else {
                        (ButtonKind::Normal, ButtonKind::Default)
                    };
                    // The row as wide as its labels in this language need (#192), ending where it
                    // ends in English (a phone's: the screen's width in thirds).
                    let [later_rc, start_rc, cancel_rc] = match lay.buttons {
                        Some(b) => b.map(|b| b.translate(v)),
                        None => {
                            let [later_at, start_at, cancel_at] = winui::button_row(
                                &p,
                                &[
                                    ("Download Later", 97.0, 109.0),
                                    ("Start Download", 225.0, 109.0),
                                    ("Cancel", 352.0, 109.0),
                                ],
                                19.0,
                                11.0,
                                200.0,
                            )[..] else {
                                unreachable!("three buttons")
                            };
                            [later_at, start_at, cancel_at]
                                .map(|(x, w)| r(o, x, 206.0 + NAME_ROW + dy + h, w, 21.0))
                        }
                    };
                    let later =
                        winui::button(ui, later_rc, "Download Later", later_kind, false, Some(9));
                    let later =
                        winui::why_disabled(later, blocked.is_some(), blocked.unwrap_or(""));
                    let start =
                        winui::button(ui, start_rc, "Start Download", start_kind, true, Some(0));
                    let start =
                        winui::why_disabled(start, blocked.is_some(), blocked.unwrap_or(""));
                    let cancel =
                        winui::button(ui, cancel_rc, "Cancel", ButtonKind::Normal, false, Some(0));

                    // Right column, centred on x ≈ 516 (+ cx): file icon, size, Preview.
                    // The shell's own 32 px icon for this file type, as IDM shows.
                    let ext = Path::new(&self.save_as)
                        .extension()
                        .map(|e| e.to_string_lossy().to_ascii_lowercase())
                        .unwrap_or_default();
                    icons.paint(ui, crate::chrome::IconKey::ExtLarge(ext), o + lay.icon);
                    let (size, reason) = match &self.info {
                        None => ("...".to_owned(), None),
                        Some(Ok(pi)) => (
                            // i18n: a download's size is not known (the server didn't say)
                            pi.size
                                .map_or(crate::i18n::t("unknown").to_owned(), dialog_size),
                            None,
                        ),
                        // i18n: in Download File Info, where the size goes: the address didn't answer
                        Some(Err(e)) => (
                            crate::i18n::t("Error").to_owned(),
                            Some(e.text().to_owned()),
                        ),
                    };
                    let w = winui::text_width(&p, &size);
                    let size_x = if lay.size_centred {
                        lay.size.x - w / 2.0
                    } else {
                        lay.size.x
                    };
                    let size_at =
                        winui::text(&p, o.x + size_x, o.y + lay.size.y, &size, winui::TEXT());
                    // Why the address didn't answer (not found, sign-in needed…): on hover, copyable.
                    if let Some(reason) = reason {
                        winui::copyable(ui, size_at, own("file-info-error"), &reason, true);
                    }
                    // The free space in Save As's folder, under the size, once the disk has
                    // answered: red when the download won't fit there.
                    // The column is as wide as the line (above): it shows whole.
                    if let Some(free) = self.free_space(ui.ctx()) {
                        let line = free_line(free);
                        let color = if self.wont_fit(ui.ctx()).is_some() {
                            winui::ERROR()
                        } else {
                            winui::TEXT()
                        };
                        let w = winui::text_width(&p, &line).min(col_w);
                        winui::select_fit(
                            ui,
                            o.x + lay.size.x - w / 2.0,
                            o.y + lay.size.y + 15.0,
                            &line,
                            color,
                            o.x + 562.0 + wide,
                            false,
                            own("file-info-free"),
                        );
                    }
                    // As wide as its label in this language (#192), around the column's centre, from
                    // 8 px after the group box (it ends at 462) to the window's edge.
                    let preview_rc = lay.preview.map_or_else(
                        || {
                            let (px, pw) = winui::button_around(
                                &p,
                                "Preview",
                                480.0 + cx,
                                73.0,
                                470.0 + g,
                                562.0 + wide,
                            );
                            r(o, px, 128.0, pw, 21.0)
                        },
                        |b| b.translate(v),
                    );
                    // A ZIP on a server that sends parts: its files to pick (#1775, Zip preview).
                    // Greyed, with why, while that is being asked and where it can't be; greyed for
                    // every other type.
                    let kind = match &zip_state {
                        Some(Ok(())) => ButtonKind::Normal,
                        _ => ButtonKind::Disabled,
                    };
                    let preview = winui::button(
                        ui, preview_rc,
                        // i18n: verb: Download File Info's button; for a ZIP, it lists the files inside it to pick those to download (#1775)
                        "Preview", kind, false, None,
                    );
                    let tip = match &zip_state {
                        Some(Ok(())) => crate::i18n::t(
                            // i18n: tooltip of Download File Info's Preview button for a ZIP (#1775): it lists the files inside, to download only some of them
                            "List the files inside the ZIP and pick those to download",
                        )
                        .to_owned(),
                        Some(Err(why)) => why.clone(),
                        // i18n: tooltip of the greyed Preview button in Download File Info
                        None => crate::i18n::t("Preview isn't available yet").to_owned(),
                    };
                    if preview.on_hover_text(tip).clicked() && kind == ButtonKind::Normal {
                        open_zip = true;
                    }
                    // Send to (#2141): to a paired phone or computer instead of this one, under
                    // Preview (this desktop layout only).
                    let mut send_pick = None;
                    if !self.peers.is_empty() {
                        let names: Vec<&str> = self.peers.iter().map(|(n, _)| n.as_str()).collect();
                        // i18n: Download File Info's button: a menu of the paired phones and computers to send this download to
                        let label = crate::i18n::mark("Send to");
                        // As wide as its label in this language, around the column's centre,
                        // as Preview is.
                        let w = winui::menu_button_width(&p, label, preview_rc.width(), col_w);
                        let x = (515.0 + cx - w / 2.0).clamp(470.0 + g, 562.0 + wide - w);
                        send_pick = winui::menu_button(
                            ui,
                            r(o, x, 178.0, w, 21.0),
                            label,
                            &names,
                            &own("file-info-send-to"),
                        );
                    }
                    // The files picked in Zip preview: their number under Preview, where they go on
                    // hover.
                    if let Some(c) = &self.zip_pick {
                        let n = crate::i18n::tn(c.files.len() as u64, "{n} file", "{n} files");
                        let w = winui::text_width(&p, &n).min(col_w);
                        let (at, _) = winui::text_fit(
                            &p,
                            o.x + 515.0 + cx - w / 2.0,
                            o.y + 168.0,
                            &n,
                            winui::TEXT(),
                            o.x + 562.0 + wide,
                        );
                        let whole = crate::i18n::fmt(
                            // i18n: Download File Info, on hover over the number of files picked in Zip preview (#1775): {files} how many ("3 files"), {size} their size together, {folder} the folder they go into (named after the archive)
                            crate::i18n::t(
                                "Start downloads only the {files} picked in the ZIP ({size}), into {folder}",
                            ),
                            &[
                                ("files", &n),
                                ("size", &crate::model::size(c.size)),
                                (
                                    "folder",
                                    &crate::i18n::isolate(&display_path(&self.zip_folder())),
                                ),
                            ],
                        );
                        winui::copyable(ui, at, own("file-info-zip-pick"), &whole, true);
                    }

                    // The categories in a list window of their own (the shared drop list: keys,
                    // Escape, never cut off by this short window).
                    if self.category_open {
                        let all = Category::all();
                        let labels: Vec<String> = all.iter().map(|c| c.shown()).collect();
                        let icons: Vec<winui::ItemIcon> = all
                            .iter()
                            .map(|c| winui::ItemIcon::Shell(c.icon()))
                            .collect();
                        if let Some(i) = winui::drop_list_icons(
                            ui,
                            &own("file-info-category"),
                            cat_rect,
                            &labels,
                            &icons,
                            "",
                            &mut self.category_open,
                        ) && let Some(c) = all.get(i)
                        {
                            self.set_category(*c);
                        }
                    }

                    // Escape closes an open drop list first, then the dialog.
                    let key = |k| {
                        !folders_were_open && !category_was_open && ui.input(|i| i.key_pressed(k))
                    };
                    if cancel.clicked() || key(egui::Key::Escape) {
                        Outcome::Closed
                    } else if blocked.is_some() {
                        Outcome::Open
                    } else if let Some(i) = send_pick {
                        self.send_to = Some(i);
                        if self.peers.get(i).is_some_and(|(_, file)| *file) {
                            Outcome::Done(Start::Now)
                        } else {
                            Outcome::Closed
                        }
                    } else if start.clicked() || key(egui::Key::Enter) {
                        Outcome::Done(Start::Now)
                    } else if later.clicked() {
                        Outcome::Done(Start::Later)
                    } else {
                        Outcome::Open
                    }
                },
            )
        };
        if open_zip {
            self.open_zip_preview(ctx);
        }
        if let Some((reason, info)) = self.cert_ask.clone() {
            match cert_warning(ctx, &info, &reason, Some(self.nth)) {
                Outcome::Open => {}
                Outcome::Done(CertChoice::Once) => {
                    let cert = mdm_engine::AllowedCert {
                        host: info.host.to_ascii_lowercase(),
                        port: info.port,
                        sha256: info.sha256,
                        problem: info.problem,
                    };
                    self.once_certs.push(cert.clone());
                    self.request.opts.allowed_certs.push(cert);
                    self.cert_ask = None;
                    self.look_again(ctx);
                }
                Outcome::Done(CertChoice::Always) => {
                    let cert = mdm_engine::AllowedCert {
                        host: info.host.to_ascii_lowercase(),
                        port: info.port,
                        sha256: info.sha256,
                        problem: info.problem,
                    };
                    self.new_allowed_certs.push(cert.clone());
                    self.request.opts.allowed_certs.push(cert);
                    self.cert_ask = None;
                    self.look_again(ctx);
                }
                Outcome::Done(CertChoice::Cancel) | Outcome::Closed => {
                    self.cert_ask = None;
                }
            }
        }
        out
    }

    /// Why Start Download and Download Later are held back now: an address MDM doesn't download,
    /// or a Save As that names no file (empty, a folder, or the profile folder it made).
    pub(crate) fn start_blocked(&self, ctx: &egui::Context) -> Option<&'static str> {
        let name_bad = {
            let typed = self.save_as.trim();
            let dest = self.dest();
            // A local disk answers within the wait; a share that doesn't reads as no
            // folder meanwhile (the download says so if it can't write there).
            let folder = || {
                self.dest_dir
                    .get(
                        &dest,
                        std::time::Duration::from_secs(1),
                        std::time::Duration::from_millis(50),
                        Some(ctx),
                        |d| d.is_dir(),
                    )
                    .unwrap_or(false)
            };
            typed.is_empty()
                || typed.ends_with(['\\', '/'])
                || dest.file_name().is_none()
                || folder()
        };
        if self.url_bad {
            Some("Invalid address")
        } else if name_bad {
            // i18n: why Start Download is greyed in Download File Info: the File name box is empty, or names a folder
            Some(crate::i18n::mark("Type the file's name"))
        } else if self.name_too_long() {
            // i18n: why Start Download is greyed in Download File Info (and Save As is red): the name typed, with the temporary files saved beside it while it downloads, is longer than the system allows in that folder
            Some(crate::i18n::mark(
                "The file name is too long for this folder: shorten it",
            ))
        } else {
            None
        }
    }

    /// Save As names a file whose path, with the part and state files saved beside it while it
    /// downloads, is past the system's limits (#1102): checked as it is typed, since its
    /// download would fail at 0%. A name MDM gives is already fitted (`naming::guess`).
    fn name_too_long(&self) -> bool {
        let dest = self.dest();
        dest.file_name().is_some() && !mdm_engine::naming::path_fits(&dest)
    }

    /// Download File Info on a phone: the phone design's "Add a link" sheet, rising from the
    /// bottom. The address with Paste; the file's card (its type, name and size; the pencil
    /// renames it in a dialog, in its folder); Save to (its category's folder, a tap picks
    /// another category); ZIP preview when it can be had; then Download later and MDM's green
    /// Start download. A tap above the sheet or Back cancels, as Cancel does.
    fn phone_window(
        &mut self,
        ctx: &egui::Context,
        nth: Nth,
        open_zip: &mut bool,
    ) -> Outcome<Start> {
        use crate::app::phone::Ico;
        let width = ctx.content_rect().width();
        let zip_state = self.zip_preview_state();
        let zip = matches!(zip_state, Some(Ok(())));
        // As tall as its contents were last frame (they grow with the font size).
        let height: f32 = ctx
            .data(|d| d.get_temp(egui::Id::unique((nth.id("file-info-phone-h"), "h"))))
            .unwrap_or(360.0 + if zip { 56.0 } else { 0.0 });
        crate::app::phone::sheet_rise(ctx, height);
        // Built from the phone's parts, whose text follows the font size itself.
        crate::app::phone::sheet_native(ctx);
        let own = |base: &str| nth.id(base);
        window_nth(
            ctx,
            FILE_INFO,
            "Add a link",
            [width, height],
            true,
            winui::BG(),
            nth,
            |ui, o| {
                let pad = 16.0;
                let w = width - 2.0 * pad;
                let v = o.to_vec2();
                let at = |x: f32, y: f32, w: f32, h: f32| {
                    egui::Rect::from_min_size(o + vec2(x, y), vec2(w, h))
                };
                // The address, with Paste in its box.
                let edited = phone_address_box(
                    ui,
                    at(pad, 22.0, w, 56.0),
                    &mut self.url_text,
                    &own("file-info"),
                    self.url_bad,
                );
                let now = ui.ctx().input(|i| i.time);
                if edited.changed {
                    self.phone_url_changed(if edited.pasted { now - 1.0 } else { now });
                }
                if self.phone_url_edited_at.is_some() && winui::enter_pressed(ui) {
                    self.phone_url_edited_at = Some(now - 1.0);
                }
                self.phone_url_settled(ui.ctx(), now);

                // The file: its type's tile, its name (two lines at most) and its size; a
                // skeleton of that row while the address is being looked at (nothing made up).
                use crate::phonekit::{self as kit, Type};
                let t = kit::tones();
                let name = Path::new(&self.save_as)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let ext = Path::new(&name)
                    .extension()
                    .map(|e| e.to_string_lossy().to_uppercase())
                    .filter(|e| e.chars().count() <= 4)
                    .unwrap_or_default();
                let full = winui::rect(at(0.0, 0.0, width, 0.0));
                let mut y = 22.0 + 56.0 + 16.0;
                let text_x = pad + 40.0 + 16.0;
                let text_w = width - text_x - 4.0 - 48.0 - 4.0;
                let shown_info = self
                    .info
                    .as_ref()
                    .filter(|_| self.phone_url_edited_at.is_none());
                let probing = shown_info.is_none();
                let name_g = kit::layout(
                    ui,
                    &crate::i18n::isolate(&name),
                    Type::BodyLarge.font(),
                    t.on_surface,
                    text_w,
                    2,
                );
                let (size, failed) = match shown_info {
                    None => (String::new(), None),
                    Some(Ok(pi)) => (
                        // i18n: a download's size is not known (the server didn't say)
                        pi.size
                            .map_or(crate::i18n::t("unknown").to_owned(), dialog_size),
                        None,
                    ),
                    Some(Err(e)) => (
                        // i18n: in Download File Info, where the size goes: the address didn't answer
                        crate::i18n::t("Error").to_owned(),
                        Some(e.text().to_owned()),
                    ),
                };
                // A failed look-up in the rows' own plain words ("The file isn't on the server any
                // more (404). Check the address."), not the engine's.
                let line = match &failed {
                    Some(why) => crate::app::phonesystem::plain_error(why),
                    None => format!("{} · {}", size, self.category.shown()),
                };
                let line_g = kit::layout(
                    ui,
                    &line,
                    Type::BodyMedium.font(),
                    if failed.is_some() {
                        t.error
                    } else {
                        t.on_surface_variant
                    },
                    text_w,
                    2,
                );
                let row_h = (name_g.size().y + line_g.size().y + 24.0).max(kit::dp::ROW_TWO);
                let file_r = winui::rect(at(0.0, y, width, row_h));
                let tile_c = egui::pos2(kit::start_x(file_r, pad + 20.0), file_r.center().y);
                if probing {
                    kit::skeleton(
                        ui,
                        egui::Rect::from_center_size(tile_c, vec2(40.0, 40.0)),
                        10.0,
                    );
                    let l1 = Type::BodyLarge.line();
                    let x = kit::start_x(file_r, text_x);
                    kit::skeleton(
                        ui,
                        kit::from_start(x, file_r.center().y - l1 * 0.8, text_w * 0.75, l1 * 0.6),
                        4.0,
                    );
                    kit::skeleton(
                        ui,
                        kit::from_start(x, file_r.center().y + l1 * 0.2, text_w * 0.4, l1 * 0.5),
                        4.0,
                    );
                } else {
                    let tr = egui::Rect::from_center_size(tile_c, vec2(40.0, 40.0));
                    ui.painter().rect_filled(tr, 10.0, t.container_high);
                    let ink = crate::app::phone::kind_ink(&name);
                    if ext.is_empty() {
                        crate::app::phone::icon(
                            ui.painter(),
                            tr.center(),
                            22.0,
                            Ico::File,
                            ink,
                            1.8,
                        );
                    } else {
                        let g = kit::label_galley(
                            ui,
                            &ext,
                            Type::LabelSmall.font_capped(1.3),
                            ink,
                            38.0,
                        );
                        let gs = g.size();
                        ui.painter().galley(tr.center() - gs / 2.0, g, ink);
                    }
                    let nh = name_g.size().y;
                    let top = file_r.center().y - (nh + line_g.size().y) / 2.0;
                    kit::draw_from_start(ui, name_g, kit::start_x(file_r, text_x), top);
                    kit::draw_from_start(ui, line_g, kit::start_x(file_r, text_x), top + nh);
                }
                // Rename: the file's name typed in a dialog, in the same folder (#2474).
                // Android's pickers give a folder, never a name, and the folder is Save to's.
                let pencil_c = egui::pos2(kit::end_x(file_r, 4.0 + 24.0), file_r.center().y);
                // i18n: a button on the phone's Add a link sheet: renames the file to download
                let rename_label = crate::i18n::t("Rename the file");
                let pr = kit::icon_button(
                    ui,
                    pencil_c,
                    egui::Id::unique((own("file-info-rename"), "phone")),
                    Ico::Pencil,
                    rename_label,
                    t.on_surface_variant,
                );
                if pr.clicked() && !probing && self.renaming.is_none() {
                    self.renaming = Some(kit::Dialog::text(
                        rename_label,
                        // i18n: Move/Rename on a phone: the label over the file's new name
                        crate::i18n::t("File name"),
                        &name,
                        false,
                        None,
                    ));
                }
                if let Some(d) = &mut self.renaming {
                    match kit::dialog(
                        ui.ctx(),
                        egui::Id::unique((own("file-info-rename-dialog"), "phone")),
                        d,
                    ) {
                        kit::DialogOut::Open => {}
                        kit::DialogOut::Text(typed) => {
                            match crate::app::phoneforms::name_ok(&typed) {
                                Ok(new) => {
                                    self.renaming = None;
                                    if new != name {
                                        self.rename_to(&new);
                                    }
                                }
                                Err(why) => d.set_error(Some(why)),
                            }
                        }
                        _ => self.renaming = None,
                    }
                }
                y += row_h;

                // Save to: a row; a tap opens the categories as a dialog of radio rows.
                let folder = self.dest().parent().map(display_path).unwrap_or_default();
                let folder = crate::phonekit::shown_folder(&folder);
                // i18n: the phone's Add a link sheet: where the file is saved
                let save_to = crate::i18n::t("Save to");
                let summary = format!("{} · {}", self.category.shown(), folder);
                let mut save_ui =
                    ui.new_child(egui::UiBuilder::new().max_rect(at(0.0, y, width, 400.0)));
                let row = kit::row(
                    &mut save_ui,
                    egui::Id::unique((own("file-info-save-to"), "phone")),
                    &kit::Row::new(save_to)
                        .summary(&summary)
                        .icon(Ico::Folder)
                        .trailing(kit::Trailing::Chevron),
                );
                y += row.rect.height();
                if row.clicked() {
                    self.category_open = true;
                }
                if self.category_open {
                    let all = Category::all();
                    let labels: Vec<String> = all.iter().map(|c| c.shown()).collect();
                    let chosen = all.iter().position(|c| *c == self.category);
                    let mut d = kit::Dialog::choice(save_to, labels, chosen);
                    match kit::dialog(
                        ui.ctx(),
                        egui::Id::unique((own("file-info-category"), "phone")),
                        &mut d,
                    ) {
                        kit::DialogOut::Open => {}
                        kit::DialogOut::Chose(i) => {
                            self.category_open = false;
                            if let Some(c) = all.get(i) {
                                self.set_category(*c);
                            }
                        }
                        _ => self.category_open = false,
                    }
                }
                let _ = full;

                // A ZIP on a server that sends parts: its files to pick (#1775, Zip preview).
                y += 8.0;
                if zip && self.phone_url_edited_at.is_none() {
                    let b = winui::rect(at(pad, y, w, 40.0));
                    // i18n: verb: Download File Info's button; for a ZIP, it lists the files inside it to pick those to download (#1775)
                    if kit::button(
                        ui,
                        b,
                        egui::Id::unique((own("file-info-preview"), "phone")),
                        crate::i18n::t("Preview"),
                        kit::Style::Outlined,
                        true,
                        false,
                    )
                    .clicked()
                    {
                        *open_zip = true;
                    }
                    y += 56.0;
                }

                let blocked = self.start_blocked(ui.ctx());
                let ready = blocked.is_none() && self.phone_url_edited_at.is_none();
                // Why Start is held back, over the buttons.
                if let Some(why) = blocked {
                    let g = kit::layout(
                        ui,
                        crate::i18n::t(why),
                        Type::BodyMedium.font(),
                        t.error,
                        w,
                        2,
                    );
                    let gh = g.size().y;
                    kit::draw_from_start(
                        ui,
                        g,
                        kit::start_x(winui::rect(at(0.0, y, width, 0.0)), pad),
                        o.y + y,
                    );
                    y += gh + 8.0;
                }
                // A look-up that failed (a 404, no such server): Try again is the primary, and
                // Start download, still there for a server that only refuses the look-up, is
                // outlined under it.
                let retry = if self.phone_url_edited_at.is_none()
                    && self.info.as_ref().is_some_and(|i| i.is_err())
                {
                    let r = winui::rect(at(pad, y, w, 48.0));
                    let tapped = kit::button(
                        ui,
                        r,
                        egui::Id::unique((own("file-info-retry"), "phone")),
                        // i18n: the phone's Add a link sheet: looks at the address again after it failed
                        crate::i18n::t("Try again"),
                        kit::Style::Go,
                        self.phone_url_edited_at.is_none() && !self.url_bad,
                        false,
                    )
                    .clicked();
                    y += 48.0 + 12.0;
                    Some(tapped)
                } else {
                    None
                };
                // Start download, then Download later: full width, a thumb's reach.
                let start_r = winui::rect(at(pad, y, w, 48.0));
                let start = kit::button(
                    ui,
                    start_r,
                    egui::Id::unique((own("file-info-start"), "phone")),
                    // i18n: the phone's Add a link sheet: its go button
                    crate::i18n::t("Start download"),
                    if retry.is_some() {
                        kit::Style::Outlined
                    } else {
                        kit::Style::Go
                    },
                    ready,
                    false,
                );
                if retry == Some(true) {
                    self.look_again(ui.ctx());
                }
                let later_r = winui::rect(at(pad, y + 48.0 + 12.0, w, 48.0));
                let later = kit::button(
                    ui,
                    later_r,
                    egui::Id::unique((own("file-info-later"), "phone")),
                    // i18n: the phone's Add a link sheet: adds the download to the main queue without starting it
                    crate::i18n::t("Download later"),
                    // The sheet's second action under the green one: tonal (#2466).
                    kit::Style::Tonal,
                    ready,
                    false,
                );
                if start.clicked() {
                    kit::haptic();
                }
                ui.ctx().data_mut(|d| {
                    d.insert_temp(
                        egui::Id::unique((own("file-info-phone-h"), "h")),
                        y + 48.0 + 12.0 + 48.0 + 16.0,
                    )
                });
                let _ = v;
                let category_was_open = self.category_open;
                if !category_was_open && winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if !ready {
                    Outcome::Open
                } else if start.clicked() {
                    Outcome::Done(Start::Now)
                } else if later.clicked() {
                    Outcome::Done(Start::Later)
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// A label's place: its baseline at `y`, ending at `x` (the desktop's, right-aligned before
/// its box) or starting there (a phone's, over its box).
#[derive(Clone, Copy)]
struct LabelAt {
    x: f32,
    y: f32,
    right: bool,
}

impl LabelAt {
    fn draw(self, p: &egui::Painter, o: Pos2, text: &str) {
        if self.right {
            winui::text_right(p, o.x + self.x, o.y + self.y, text, winui::TEXT());
        } else {
            winui::text(p, o.x + self.x, o.y + self.y, text, winui::TEXT());
        }
    }
}

/// Where Download File Info's parts are, from its client's top left: the desktop's window
/// (IDM's, client 570 × 234 and wider for a long Preview), or on a phone one column as wide as
/// the screen (phone.rs). `dy`: the "Download through" row's height, when it shows.
struct FileInfoLayout {
    client: [f32; 2],
    url_label: LabelAt,
    url: egui::Rect,
    category_label: LabelAt,
    category: egui::Rect,
    new_category: egui::Rect,
    /// Save to: Save As's folder, with the folders saved to before and "..." (#2488).
    save_label: LabelAt,
    save: egui::Rect,
    browse: egui::Rect,
    /// File name: Save As's name, in a row of its own under its folder (#2488).
    name_label: LabelAt,
    name: egui::Rect,
    /// The "Remember this path" box (none on a phone).
    group: Option<egui::Rect>,
    remember: egui::Vec2,
    folder: egui::Rect,
    description_label: LabelAt,
    description: egui::Rect,
    through: egui::Vec2,
    server_label: LabelAt,
    server: egui::Pos2,
    /// Where the server's line and the "Download through" caption end.
    right: f32,
    /// Download Later, Start Download, Cancel (none: the desktop's row, fitted to the labels).
    buttons: Option<[egui::Rect; 3]>,
    icon: egui::Vec2,
    /// The size's baseline: its centre (the desktop's right column) or its start.
    size: egui::Pos2,
    size_centred: bool,
    /// Preview (none: the desktop's, fitted to its label).
    preview: Option<egui::Rect>,
}

/// The File name row's height in Download File Info (#2488): what is under Save to moves down
/// by it, and the window is as much taller than IDM's.
const NAME_ROW: f32 = 27.0;

impl FileInfoLayout {
    /// `g`: what the user widened the window by (#2488): the boxes widen by it (`cx` and `wide`
    /// already move the right column with the edge). `h`: what the user made it taller by: the
    /// last rows (Download through, Server, the buttons) stay at its bottom.
    fn desktop(wide: f32, cx: f32, dy: f32, g: f32, h: f32) -> Self {
        let o = Pos2::ZERO;
        // A label beside its box shares the box's text baseline (winui::label_beside).
        let label = |x, beside: egui::Rect| LabelAt {
            x,
            y: winui::label_beside(beside),
            right: true,
        };
        // Everything under Save to is a File name row lower than IDM has it.
        let n = NAME_ROW;
        let url = r(o, 96.0, 5.0, 366.0 + g, 23.0);
        let category = r(o, 96.0, 36.0, 174.0, 21.0);
        let save = r(o, 96.0, 63.0, 335.0 + g, 21.0);
        let name = r(o, 96.0, 63.0 + n, 366.0 + g, 21.0);
        let description = r(o, 96.0, 148.0 + n, 366.0 + g, 23.0);
        FileInfoLayout {
            client: [570.0 + wide, 234.0 + n + dy],
            url_label: label(88.0, url),
            url,
            category_label: label(88.0, category),
            category,
            new_category: r(o, 276.0, 35.0, 22.0, 21.0),
            save_label: label(88.0, save),
            save,
            browse: r(o, 439.0 + g, 64.0, 22.0, 21.0),
            name_label: label(88.0, name),
            name,
            group: Some(r(o, 96.0, 97.0 + n, 366.0 + g, 45.0)),
            remember: vec2(104.0, 90.0 + n),
            folder: r(o, 104.0, 112.0 + n, 348.0 + g, 23.0),
            description_label: label(88.0, description),
            description,
            through: vec2(96.0, 186.0 + n + h),
            // Beside a line of text (whereis::line), on its baseline.
            server_label: LabelAt {
                x: 88.0,
                y: 193.0 + n + dy + h,
                right: true,
            },
            server: egui::pos2(96.0, 193.0 + n + dy + h),
            right: 462.0 + g,
            buttons: None,
            icon: vec2(500.0 + cx, 45.0),
            size: egui::pos2(515.0 + cx, 103.0),
            size_centred: true,
            preview: None,
        }
    }
}

/// Cancel in Download File Info while more downloads wait their turn behind it (#394): are
/// those cancelled too? `Done(true)`: yes; `Done(false)`: this one alone is skipped.
fn cancel_waiting(ctx: &egui::Context, n: usize, nth: Nth) -> Outcome<bool> {
    // Its growth kept for its own window (#1741: each Download File Info may ask).
    let grow = nth.id("cancel-waiting");
    let extra = grow_extra(ctx, &grow);
    question_nth(
        ctx,
        "cancel-waiting",
        "Mister Download Manager",
        [374.0, 100.0 + extra],
        false,
        winui::BG(),
        nth,
        |ui, o| {
            let p = ui.painter().clone();
            let text = crate::i18n::fmt(
                // i18n: Cancel in Download File Info with downloads waiting behind it
                &crate::i18n::tn(
                    n as u64,
                    "There is {n} more download waiting. Cancel it too?",
                    "There are {n} more downloads waiting. Cancel them too?",
                ),
                &[("n", &crate::i18n::integer(n as u64))],
            );
            let lines = winui::paragraph(
                &p,
                o.x + 11.0,
                o.y + 21.0,
                &text,
                winui::TEXT(),
                o.x + 362.0,
                13.0,
            );
            grow_to(ui.ctx(), &grow, lines, 2);
            let o = o + vec2(0.0, extra);
            let yes = winui::button(
                ui,
                r(o, 94.0, 63.0, 73.0, 21.0),
                "Yes",
                ButtonKind::Default,
                false,
                None,
            )
            .clicked();
            let no = winui::button(
                ui,
                r(o, 207.0, 63.0, 73.0, 21.0),
                "No",
                ButtonKind::Normal,
                false,
                None,
            )
            .clicked();
            if no || winui::escape_pressed(ui) {
                Outcome::Done(false)
            } else if yes || winui::enter_pressed(ui) {
                Outcome::Done(true)
            } else {
                Outcome::Open
            }
        },
    )
}

/// Download File Info's line under the file's size: the free space where it is saved.
fn free_line(free: u64) -> String {
    crate::i18n::fmt(
        // i18n: Download File Info, under the file's size: the free space in the folder it is saved to; {size} a size ("12.3 GB")
        crate::i18n::t("Free: {size}"),
        &[("size", &crate::i18n::ltr(&dialog_size(free)))],
    )
}

/// The bytes a new file may take in `folder`, or in the nearest folder above it that is there
/// (as the download's own check counts them, [`mdm_engine::disk::volume_of`]); None when the
/// system can't tell. It may wait on a slow drive: never on the window's thread.
fn free_space_at(folder: &Path) -> Option<u64> {
    mdm_engine::disk::volume_of(folder).map(|v| v.free)
}

/// The bytes a download of `size` bytes needs where it goes, as the download's own check counts
/// them as it starts ([`mdm_engine::disk::check`]): the file and [`mdm_engine::disk::MARGIN`]
/// kept free beyond it.
fn needed_space(size: u64) -> u64 {
    size.saturating_add(mdm_engine::disk::MARGIN)
}

/// A download of `size` bytes won't fit in `free`: the download's own check would refuse it.
fn wont_fit(size: u64, free: u64) -> bool {
    needed_space(size) > free
}

/// The notice's text where `needed` bytes are needed ([`needed_space`]) and `free` are free.
fn not_enough_space_text(needed: u64, free: u64) -> String {
    crate::i18n::fmt(
        // i18n: Download File Info's notice as Start Download is pressed, when the file won't fit in the folder it is saved to; {needed} the space the download needs there (the file and some room kept free) and {free} the free space there, sizes ("1.2 GB"). OK goes back to the dialog
        crate::i18n::t(
            "There isn't enough free space there: {needed} needed, {free} free. Choose another folder, or use Download Later and start it once there is room.",
        ),
        &[
            ("needed", &crate::i18n::ltr(&dialog_size(needed))),
            ("free", &crate::i18n::ltr(&dialog_size(free))),
        ],
    )
}

/// Download File Info's notice for a download that won't fit where it goes: `Done` (OK, Enter,
/// Escape or ×) goes back to the dialog.
fn not_enough_space(ctx: &egui::Context, text: &str, nth: Nth) -> Outcome<()> {
    // Its growth kept for its own window (#1741: each Download File Info may ask).
    let grow = nth.id("not-enough-space");
    let extra = grow_extra(ctx, &grow);
    question_nth(
        ctx,
        "not-enough-space",
        "Mister Download Manager",
        [374.0, 100.0 + extra],
        false,
        winui::BG(),
        nth,
        |ui, o| {
            let p = ui.painter().clone();
            let lines = winui::paragraph(
                &p,
                o.x + 11.0,
                o.y + 21.0,
                text,
                winui::TEXT(),
                o.x + 362.0,
                13.0,
            );
            grow_to(ui.ctx(), &grow, lines, 2);
            let o = o + vec2(0.0, extra);
            let ok = winui::button(
                ui,
                r(o, 150.0, 63.0, 73.0, 21.0),
                "OK",
                ButtonKind::Default,
                false,
                None,
            )
            .clicked();
            if ok || winui::escape_pressed(ui) || winui::enter_pressed(ui) {
                Outcome::Done(())
            } else {
                Outcome::Open
            }
        },
    )
}

/// Look `url` up in the background (name, size) as the download will ask it (`request`), the
/// answer landing in the slot returned.
/// A look's result: what it learned, and its open answer when the download can read it.
type Probed = Result<(ProbeInfo, Option<mdm_engine::KeptAnswer>), ProbeError>;

/// Dropping a superseded look also cancels its network request.
#[derive(Default)]
struct Probe {
    slot: Arc<Mutex<Option<Probed>>>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl Drop for Probe {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.abort();
        }
    }
}

fn start_probe(
    rt: &tokio::runtime::Handle,
    ctx: &egui::Context,
    url: &Url,
    request: &crate::app::RequestParts,
) -> Probe {
    let probe = Arc::new(Mutex::new(None));
    let (slot, url, ctx) = (probe.clone(), url.clone(), ctx.clone());
    let (headers, opts) = (request.headers.clone(), request.opts.clone());
    let task = rt.spawn(async move {
        // In the interface language (the engine's own words are English).
        let res = mdm_engine::probe_kept(url, headers, &opts)
            .await
            .map_err(|e| {
                let text = crate::errors::describe(&e);
                match e {
                    mdm_engine::Error::Certificate(refusal)
                        if refusal.problem.can_allow() && refusal.info.is_some() =>
                    {
                        ProbeError::Cert(text, *refusal.info.unwrap())
                    }
                    _ => ProbeError::Text(text),
                }
            });
        *slot.lock().unwrap() = Some(res);
        ctx.request_repaint();
    });
    Probe {
        slot: probe,
        task: Some(task),
    }
}

/// User's decision when a server's certificate is refused (#1964).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CertChoice {
    Once,
    Always,
    Cancel,
}

/// Format a 64-char hex SHA-256 fingerprint into uppercase colon-separated pairs.
pub fn format_fingerprint(hex: &str) -> String {
    let upper = hex.to_ascii_uppercase();
    let mut out = String::with_capacity(upper.len() + upper.len() / 2);
    for (i, b) in upper.as_bytes().iter().enumerate() {
        if i > 0 && i % 2 == 0 {
            out.push(':');
        }
        out.push(*b as char);
    }
    out
}

/// Format `host` and `port` as a site label (omitting `:443`).
pub fn site_label(host: &str, port: u16) -> String {
    if port == 443 {
        host.to_owned()
    } else {
        format!("{host}:{port}")
    }
}

/// Lines of certificate details (Issuer, CN, SAN, Validity) and their text colors
/// for the Security Alert dialog, highlighting the problem field in red.
/// Untrusted server inputs (issuer, CN, SAN) are sanitized against control and
/// bidirectional formatting characters and capped in length before display.
pub(crate) fn cert_detail_lines(info: &mdm_engine::CertInfo) -> Vec<(String, egui::Color32)> {
    let mut lines = Vec::new();
    let issuer_color = if info.problem == mdm_engine::CertProblem::Untrusted {
        winui::ERROR()
    } else {
        winui::TEXT()
    };
    let name_color = if info.problem == mdm_engine::CertProblem::WrongName {
        winui::ERROR()
    } else {
        winui::TEXT()
    };
    let validity_color = if matches!(
        info.problem,
        mdm_engine::CertProblem::Expired | mdm_engine::CertProblem::NotYetValid
    ) {
        winui::ERROR()
    } else {
        winui::TEXT()
    };

    if let Some(issuer) = info.issuer.as_deref() {
        let cleaned = mdm_engine::naming::clean_display_text(issuer.trim(), 100);
        if !cleaned.is_empty() {
            let issuer_line = crate::i18n::fmt(
                // i18n: Certificate warning: the certificate's issuer (CA or signer)
                crate::i18n::t("Issuer: {issuer}"),
                &[("issuer", &crate::i18n::ltr(&cleaned))],
            );
            lines.push((issuer_line, issuer_color));
        }
    }
    if let Some(cn) = info.subject_cn.as_deref() {
        let cleaned = mdm_engine::naming::clean_display_text(cn.trim(), 100);
        if !cleaned.is_empty() {
            let cn_line = crate::i18n::fmt(
                // i18n: Certificate warning: the certificate's subject Common Name (CN)
                crate::i18n::t("CN: {cn}"),
                &[("cn", &crate::i18n::ltr(&cleaned))],
            );
            lines.push((cn_line, name_color));
        }
    }
    let clean_sans: Vec<String> = info
        .san
        .iter()
        .map(|s| mdm_engine::naming::clean_display_text(s.trim(), 100))
        .filter(|s| !s.is_empty())
        .collect();
    if !clean_sans.is_empty() {
        const MAX_SANS: usize = 6;
        let san_list = if clean_sans.len() > MAX_SANS {
            let shown = clean_sans[..MAX_SANS].join(", ");
            let more = crate::i18n::fmt(
                // i18n: Certificate warning: appended to truncated SAN list; {n} = remaining names count
                crate::i18n::t("(+{n} more)"),
                &[(
                    "n",
                    &crate::i18n::integer((clean_sans.len() - MAX_SANS) as u64),
                )],
            );
            format!("{shown} {more}")
        } else {
            clean_sans.join(", ")
        };
        let san_line = crate::i18n::fmt(
            // i18n: Certificate warning: Subject Alternative Names (SAN) on the certificate
            crate::i18n::t("SAN: {san}"),
            &[("san", &crate::i18n::ltr(&san_list))],
        );
        lines.push((san_line, name_color));
    }
    if let Some(validity) = match (info.not_before.as_deref(), info.not_after.as_deref()) {
        (Some(from), Some(to)) => Some(crate::i18n::fmt(
            // i18n: Certificate warning: certificate validity date range; {from} and {to} are YYYY-MM-DD
            crate::i18n::t("Validity: {from} – {to}"),
            &[("from", from), ("to", to)],
        )),
        (None, Some(to)) => Some(crate::i18n::fmt(
            // i18n: Certificate warning: certificate expiry date when start date is unavailable; {to} is YYYY-MM-DD
            crate::i18n::t("Validity: until {to}"),
            &[("to", to)],
        )),
        (Some(from), None) => Some(crate::i18n::fmt(
            // i18n: Certificate warning: certificate start date when end date is unavailable; {from} is YYYY-MM-DD
            crate::i18n::t("Validity: from {from}"),
            &[("from", from)],
        )),
        (None, None) => None,
    } {
        lines.push((validity, validity_color));
    }

    lines
}

/// Modal prompt when an HTTPS server's certificate is refused (#1964): explains why and offers
/// **Continue once**, **Always for this site**, or **Cancel**.
pub fn cert_warning(
    ctx: &egui::Context,
    info: &mdm_engine::CertInfo,
    reason: &str,
    nth: Option<Nth>,
) -> Outcome<CertChoice> {
    let base_id = "cert-warning";
    let grow = nth.map_or_else(|| base_id.to_owned(), |n| n.id(base_id));
    let extra = grow_extra(ctx, &grow);
    let site = site_label(&info.host, info.port);
    let fp = format_fingerprint(&info.sha256);
    // i18n: window title when a server's HTTPS certificate is refused
    let title = crate::i18n::t("Security Alert");
    let body = |ui: &mut Ui, o: Pos2| {
        let p = ui.painter().clone();
        let mut y = o.y + 18.0;
        let site_line = crate::i18n::fmt(
            // i18n: Certificate warning: the site whose certificate was refused; {site} = host or host:port
            crate::i18n::t("Site: {site}"),
            &[("site", &crate::i18n::ltr(&site))],
        );
        let site_lines = winui::paragraph(
            &p,
            o.x + 14.0,
            y,
            &site_line,
            winui::TEXT(),
            o.x + 446.0,
            14.0,
        );
        y += site_lines as f32 * 15.0 + 6.0;
        let reason_lines =
            winui::paragraph(&p, o.x + 14.0, y, reason, winui::TEXT(), o.x + 446.0, 14.0);
        y += reason_lines as f32 * 15.0 + 8.0;
        let detail_lines = cert_detail_lines(info);
        let has_details = !detail_lines.is_empty();
        for (line, color) in detail_lines {
            let lines = winui::paragraph(&p, o.x + 14.0, y, &line, color, o.x + 446.0, 13.0);
            y += lines as f32 * 14.0 + 3.0;
        }
        if has_details {
            y += 2.0;
        }
        let fp_line = crate::i18n::fmt(
            // i18n: Certificate warning: the certificate's SHA-256 fingerprint
            crate::i18n::t("Certificate (SHA-256): {fingerprint}"),
            &[("fingerprint", &fp)],
        );
        let fp_lines = winui::paragraph(
            &p,
            o.x + 14.0,
            y,
            &fp_line,
            winui::TEXT(),
            o.x + 446.0,
            13.0,
        );
        let fp_rect = egui::Rect::from_min_max(
            egui::pos2(o.x + 14.0, y - 12.0),
            egui::pos2(o.x + 446.0, y + fp_lines as f32 * 14.0),
        );
        winui::copyable(ui, fp_rect, egui::Id::unique((&grow, "fp")), &fp, true);
        y += fp_lines as f32 * 14.0 + 10.0;
        let ask = crate::i18n::t(
            // i18n: Certificate warning: question before Continue once / Always for this site / Cancel
            "Continue anyway?",
        );
        winui::paragraph(&p, o.x + 14.0, y, ask, winui::TEXT(), o.x + 446.0, 14.0);
        let needed_extra = (y + 20.0 - (o.y + 130.0)).max(0.0);
        grow_px(ctx, &grow, needed_extra);

        let buttons = winui::button_row_from_left(
            &p,
            &[
                // i18n: Certificate warning button: allow this certificate for this download only
                ("Continue once", 14.0, 118.0),
                // i18n: Certificate warning button: remember this certificate's fingerprint for this site
                ("Always for this site", 140.0, 150.0),
                // i18n: Cancel button
                ("Cancel", 368.0, 78.0),
            ],
            14.0,
            446.0,
            190.0,
        );
        let once = winui::button(
            ui,
            r(o, buttons[0].0, 138.0 + extra, buttons[0].1, 22.0),
            "Continue once",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked();
        let always = winui::button(
            ui,
            r(o, buttons[1].0, 138.0 + extra, buttons[1].1, 22.0),
            "Always for this site",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked();
        let cancel = winui::button(
            ui,
            r(o, buttons[2].0, 138.0 + extra, buttons[2].1, 22.0),
            "Cancel",
            ButtonKind::Default,
            false,
            None,
        )
        .clicked();

        if cancel || winui::escape_pressed(ui) {
            Outcome::Done(CertChoice::Cancel)
        } else if once {
            Outcome::Done(CertChoice::Once)
        } else if always {
            Outcome::Done(CertChoice::Always)
        } else {
            Outcome::Open
        }
    };
    if let Some(n) = nth {
        question_nth(
            ctx,
            base_id,
            title,
            [460.0, 174.0 + extra],
            false,
            winui::BG(),
            n,
            body,
        )
    } else {
        question(
            ctx,
            base_id,
            title,
            [460.0, 174.0 + extra],
            false,
            winui::BG(),
            body,
        )
    }
}

// ---- Download complete (client 455 × 215) --------------------------------------------------

pub struct Complete {
    pub id: u64,
    pub url: String,
    pub path: PathBuf,
    pub size: u64,
    pub dont_show: bool,
    /// What went wrong besides, in the interface language (a video's subtitles, #68): one line
    /// under the size.
    pub notices: Vec<String>,
    /// Kept though its server's checksum didn't match (#2064), whole: one line under the size,
    /// in the warning colour with its mark.
    pub warning: Option<String>,
    /// Clicked (or activated) once: from then on a window like any other, no longer above every
    /// program's (it shows above them until then, as IDM's does: #77).
    pub seen: bool,
    /// Open was pressed: the file is looked for and handed to its program off the window's
    /// thread (#743); the box closes when it opened, and stays (for Open folder) when it didn't.
    pub opening: Option<crate::launch::Asked<PathBuf, bool>>,
    /// Snooze picked a time (#741): the window closes, and no other opens until then.
    pub snooze: Option<crate::finish::SnoozeFor>,
    /// The file was dragged out of the box to a place MDM couldn't learn (#869): Open and Open
    /// folder say so.
    pub moved_away: bool,
    /// How long it downloaded (#2433), milliseconds of active time; None for a download from
    /// before the time was kept (no line then).
    pub active_ms: Option<u64>,
    /// Its average speed over that time, bytes/s.
    pub average: Option<f64>,
}

/// Download complete's and Properties' line of how long a download took and how fast it went
/// on average (#2433): None when its time isn't known. Written as it's shown, so the speed
/// follows the bits-or-bytes setting.
pub fn taken_line(active_ms: Option<u64>, average: Option<f64>) -> Option<String> {
    let time = model::time(active_ms? as f64 / 1000.0);
    Some(match average {
        Some(bps) => crate::i18n::fmt(
            // i18n: Download complete, under the size: how long the download took (only the time it was receiving data: pauses, queues and waits to retry don't count) and its average speed over that time. {duration} like "6 min 12 sec", {rate} like "11.300 MB/sec"
            crate::i18n::t("Time taken: {duration}, average speed: {rate}"),
            &[("duration", &time), ("rate", &model::rate(bps))],
        ),
        None => crate::i18n::fmt(
            // i18n: Download complete, under the size: how long the download took (only the time it was receiving data), when no average speed can be given. {duration} like "6 min 12 sec"
            crate::i18n::t("Time taken: {duration}"),
            &[("duration", &time)],
        ),
    })
}

impl Complete {
    /// Download complete for this finished download.
    pub fn of(i: &model::Item) -> Self {
        Complete {
            id: i.id,
            // A video's file address, not its page (#795).
            url: i.file_address().to_string(),
            path: i.dest.clone(),
            size: i.size.unwrap_or(i.downloaded),
            dont_show: false,
            notices: i.notices.clone(),
            warning: i.checksum_warning_text(false),
            seen: false,
            opening: None,
            snooze: None,
            moved_away: i.moved_away,
            active_ms: i.active_ms(),
            average: i.average_rate(),
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        if crate::app::phone::active(ctx) {
            return self.phone(ctx);
        }
        let id = format!("complete-{}", self.id);
        self.seen |= notice_seen(ctx, &id);
        // In its progress window's place in the stack, when that one is still there (#3020).
        stack_after(ctx, &id, crate::progress::place_key(self.id));
        // A phone (phone.rs): the page's width, the buttons two by two and finger-sized.
        let phone = crate::app::phone::active(ctx);
        let wide = if phone {
            crate::app::phone::sheet_width(ctx)
        } else {
            455.0
        };
        let client = if phone { [wide, 330.0] } else { [455.0, 215.0] };
        notice(
            ctx,
            &id,
            "Download complete",
            client,
            true,
            winui::BG(),
            !self.seen,
            true,
            |ui, o| {
                let p = ui.painter().clone();
                // The system's open folder (IDM shows one here): the shared file icons'.
                crate::fileicons::paint_at(
                    ui,
                    &p,
                    crate::fileicons::Kind::FolderOpen,
                    o + vec2(10.0, 11.0),
                    32.0,
                );
                winui::text(
                    &p,
                    o.x + 51.0,
                    o.y + 21.0,
                    crate::i18n::t("Download complete"),
                    winui::TEXT(),
                );
                let line = crate::i18n::fmt(
                    crate::i18n::t("Downloaded {size} ({bytes} Bytes)"),
                    &[
                        ("size", &dialog_size(self.size)),
                        ("bytes", &crate::i18n::integer(self.size)),
                    ],
                );
                winui::text(&p, o.x + 51.0, o.y + 34.0, &line, winui::TEXT());
                // How long it took and how fast (#2433), under the size; what follows moves down a
                // line for it.
                let taken = taken_line(self.active_ms, self.average);
                if let Some(taken) = &taken {
                    winui::select_fit(
                        ui,
                        o.x + 51.0,
                        o.y + 47.0,
                        taken,
                        winui::TEXT(),
                        o.x + 444.0,
                        false,
                        ("complete-taken", self.id),
                    );
                }
                let note_y = if taken.is_some() { 60.0 } else { 52.0 };
                // What didn't come with it (a video's subtitles the site refused), shortened to
                // the window and whole on hover.
                if let Some(warning) = &self.warning {
                    let mark = crate::icons::Mark::Warn;
                    let x = winui::note_mark(ui, &p, o.x + 51.0, o.y + note_y, Some(mark));
                    winui::select_fit(
                        ui,
                        x,
                        o.y + note_y,
                        warning,
                        mark.ink(),
                        o.x + 444.0,
                        false,
                        ("complete-warning", self.id),
                    );
                } else if !self.notices.is_empty() {
                    winui::select_fit(
                        ui,
                        o.x + 51.0,
                        o.y + note_y,
                        &self.notices.join(" "),
                        winui::ERROR(),
                        o.x + wide - 11.0,
                        false,
                        ("complete-notice", self.id),
                    );
                }
                // i18n: noun: the web address (URL)
                winui::text(
                    &p,
                    o.x + 11.0,
                    o.y + 72.0,
                    crate::i18n::t("Address"),
                    winui::TEXT(),
                );
                // Read-only and copyable (an editable copy let typing seem to work, then reverted).
                winui::readonly_field(
                    ui,
                    r(o, 11.0, 78.0, wide - 21.0, 23.0),
                    &self.url,
                    winui::BG(),
                    true,
                    "complete-url",
                );
                winui::text(
                    &p,
                    o.x + 11.0,
                    o.y + 117.0,
                    crate::i18n::t("The file saved as"),
                    winui::TEXT(),
                );
                winui::readonly_field(
                    ui,
                    r(o, 11.0, 124.0, wide - 21.0, 23.0),
                    &display_path(&self.path),
                    winui::BG(),
                    true,
                    "complete-saved",
                );

                let btn = |ui: &mut Ui, at: egui::Rect, label: &str, kind| {
                    winui::button(ui, at, label, kind, false, None)
                };
                let [open_at, with_at, folder_at, close_at] = if phone {
                    // Two by two, each half the page.
                    let half = (wide - 24.0 - 8.0) / 2.0;
                    let at = |col: f32, row: f32| {
                        r(o, 12.0 + col * (half + 8.0), 157.0 + row * 52.0, half, 44.0)
                    };
                    [at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0), at(1.0, 1.0)]
                } else {
                    // As wide as their labels in this language (#192): a longer one pushes
                    // those after it right, Close last at the window's edge.
                    let [a, b, c, d] = winui::button_row_from_left(
                        &p,
                        &[
                            ("Open", 12.0, 90.0),
                            ("Open with...", 115.0, 90.0),
                            ("Open folder", 219.0, 90.0),
                            ("Close", 354.0, 90.0),
                        ],
                        13.0,
                        444.0,
                        200.0,
                    )[..] else {
                        unreachable!("four buttons")
                    };
                    let at = |(x, w): (f32, f32)| r(o, x, 157.0, w, 21.0);
                    [at(a), at(b), at(c), at(d)]
                };
                // i18n: verb: opens the downloaded file
                let open = btn(ui, open_at, "Open", ButtonKind::Default);
                let with = btn(ui, with_at, "Open with...", ButtonKind::Normal);
                let folder = btn(ui, folder_at, "Open folder", ButtonKind::Normal);
                // i18n: verb: closes this window
                let close = btn(ui, close_at, "Close", ButtonKind::Normal);
                // Windows: the drag handle at the trailing edge, after the snooze.
                let (footer_y, room) = if phone {
                    (157.0 + 52.0 + 44.0 + 30.0, wide - 11.0)
                } else if cfg!(windows) {
                    (191.0, 406.0)
                } else {
                    (191.0, 444.0)
                };
                if let Some(s) = complete_footer(ui, o, footer_y, &mut self.dont_show, room) {
                    self.snooze = Some(s);
                }

                // Drag handle: white box with a 1 px #828790 border; drag it to drop the file into
                // Explorer, a mail or a chat (IDM 5.05). The drop target decides, as for a file
                // dragged in Explorer: moved on the same drive (or with Shift), copied to another
                // (or with Ctrl), and MDM's download follows a move (#869). Windows only: dragging
                // a file out to another app goes through OLE there; Linux and macOS have no such
                // drag built yet (no drag source in their window library), so the handle isn't
                // shown there and nothing is moved: Open folder is the way to the file.
                #[cfg(windows)]
                if !phone {
                    let handle = r(o, 414.0, 187.0, 27.0, 20.0);
                    let grip = ui
                        .interact(
                            handle,
                            egui::Id::unique(("drag-out", self.id)),
                            winui::pointer_drag(),
                        )
                        // i18n: tooltip of the handle in Download complete: drag it to drop the downloaded file somewhere
                        .on_hover_text(crate::i18n::t("Drag the file into a folder or an app"));
                    if grip.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                    }
                    if grip.drag_started() {
                        drag_downloads_out(
                            ui.ctx(),
                            crate::i18n::t("Download complete"),
                            vec![(self.id, self.path.clone())],
                            DraggedFrom::Complete,
                        );
                    }
                    p.rect_filled(handle, 0.0, winui::FIELD());
                    p.rect_stroke(
                        handle,
                        0.0,
                        egui::Stroke::new(1.0, winui::FIELD_EDGE()),
                        egui::StrokeKind::Inside,
                    );
                    crate::icons::Icon::DragOut.image(true).paint_at(
                        ui,
                        egui::Rect::from_center_size(handle.center(), vec2(16.0, 16.0)),
                    );
                }

                // Enter: Open, the default button (as in the other dialogs).
                // The keys of a drag out of the grip are the drag's (Escape cancels it), not
                // this window's (#561: the drag runs beside the window, which sees them too).
                #[cfg(windows)]
                let dragging = crate::win32::dragging_out();
                #[cfg(not(windows))]
                let dragging = false; // the grip is Windows-only
                // A file that can't open says why (the box stays for Open folder). Looked for and
                // handed over off the window's thread (#743): the box closes once it opened.
                let opened = self.opening.as_ref().and_then(|a| a.answer(&self.path));
                if opened.is_some() {
                    self.opening = None;
                }
                if (open.clicked() || (!dragging && winui::enter_pressed(ui)))
                    && self.opening.is_none()
                {
                    let opening = crate::launch::Asked::default();
                    let moved_away = self.moved_away;
                    let _ = opening.get(
                        &self.path,
                        std::time::Duration::MAX,
                        std::time::Duration::ZERO,
                        Some(ui.ctx()),
                        move |p| open_download_now(p, moved_away),
                    );
                    self.opening = Some(opening);
                }
                if opened == Some(true) || self.snooze.is_some() {
                    Outcome::Done(())
                } else if with.clicked() {
                    open_download_with(&self.path, self.moved_away);
                    Outcome::Done(())
                } else if folder.clicked() {
                    show_download_in_folder(&self.path, self.moved_away);
                    Outcome::Done(())
                } else if close.clicked() || (!dragging && winui::escape_pressed(ui)) {
                    Outcome::Done(())
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// The last row of Download complete and of a group's summary (#766, #741): "Don't show this
/// dialog again" (the setting), and Snooze after it, a menu of how long no such window shows.
/// `y`: the checkbox's top; `room`: where the row ends (English x). Returns the time picked.
fn complete_footer(
    ui: &mut Ui,
    o: Pos2,
    y: f32,
    dont_show: &mut bool,
    room: f32,
) -> Option<crate::finish::SnoozeFor> {
    let caption = "Don't show this dialog again";
    winui::checkbox(ui, o + vec2(24.0, y), dont_show, caption, true);
    let p = ui.painter().clone();
    // i18n: button in the Download complete window: opens a menu of how long no Download complete window shows (30 minutes, 1 hour...)
    let label = crate::i18n::mark("Snooze");
    let w = winui::menu_button_width(&p, label, 80.0, 160.0);
    // After the checkbox's caption; at the row's end when that is short of room.
    let x = (winui::checkbox_caption_end(&p, 24.0, caption) + 12.0).min(room - w);
    let picked = winui::menu_button(
        ui,
        r(o, x, y - 4.0, w, 21.0),
        label,
        &crate::finish::SnoozeFor::LABELS,
        "complete-snooze",
    );
    picked.map(|i| crate::finish::SnoozeFor::ALL[i])
}

// ---- Downloads complete: a group's summary (client 455 × 169 and up, #766) -----------------

/// One failed download of a group, as its summary lists it.
pub struct FailedOne {
    pub name: String,
    pub error: String,
}

/// What a group's summary asks of the app.
pub enum GroupAction {
    /// Its downloads selected in the list, the main window shown.
    ShowInList,
    Close,
}

/// Downloads added together (a playlist, a batch, Link grabber's links) once all are done: how
/// many finished, how many failed (listed), with Open folder and Show in list, in place of a
/// Download complete window each (#766).
pub struct GroupDone {
    pub group: u64,
    /// Every download it sums up (Show in list selects them).
    pub ids: Vec<u64>,
    pub finished: usize,
    pub failed: Vec<FailedOne>,
    /// Where the finished files are (the first one's folder), and a file there to select in it.
    pub folder: PathBuf,
    pub file: PathBuf,
    /// The finished files' size together.
    pub size: u64,
    pub dont_show: bool,
    pub seen: bool,
    pub snooze: Option<crate::finish::SnoozeFor>,
}

/// How many failed downloads a summary names; "and N more" says the rest.
const FAILED_SHOWN: usize = 3;

impl GroupDone {
    /// The summary of `finished` and `failed` (downloads of `items`).
    pub fn new(group: u64, finished: &[u64], failed: &[u64], items: &[model::Item]) -> Self {
        let find = |id: &u64| items.iter().find(|i| i.id == *id);
        let done: Vec<&model::Item> = finished.iter().filter_map(find).collect();
        let bad: Vec<&model::Item> = failed.iter().filter_map(find).collect();
        let file = done
            .first()
            .or(bad.first())
            .map(|i| i.dest.clone())
            .unwrap_or_default();
        let folder = file.parent().map(Path::to_owned).unwrap_or_default();
        GroupDone {
            group,
            ids: done.iter().chain(bad.iter()).map(|i| i.id).collect(),
            finished: done.len(),
            failed: bad
                .iter()
                .map(|i| FailedOne {
                    name: i.file_name.clone(),
                    error: i.error.clone().unwrap_or_default(),
                })
                .collect(),
            folder,
            file,
            size: done.iter().map(|i| i.size.unwrap_or(i.downloaded)).sum(),
            dont_show: false,
            seen: false,
            snooze: None,
        }
    }

    /// The headline's two halves: "12 downloads finished", and "1 failed" when some did.
    pub fn counts(&self) -> (String, Option<String>) {
        (
            finished_count(self.finished as u64),
            (!self.failed.is_empty()).then(|| {
                // i18n: the summary of downloads added together; after "12 downloads finished": {n} of them failed
                crate::i18n::tn(self.failed.len() as u64, "{n} failed", "{n} failed")
            }),
        )
    }

    /// The failed list's rows: the downloads named, and "and N more" when there are others.
    fn failed_rows(&self) -> usize {
        match self.failed.len() {
            0 => 0,
            n if n <= FAILED_SHOWN => n,
            _ => FAILED_SHOWN + 1,
        }
    }

    /// Its client size: taller by the failed list.
    pub fn client(&self) -> [f32; 2] {
        let rows = self.failed_rows();
        let extra = if rows == 0 {
            0.0
        } else {
            22.0 + 17.0 * rows as f32
        };
        [455.0, 169.0 + extra]
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<GroupAction> {
        if crate::app::phone::active(ctx) {
            return self.phone(ctx);
        }
        let id = format!("group-done-{}", self.group);
        self.seen |= notice_seen(ctx, &id);
        let client = self.client();
        // The buttons' row: under the folder, or under the failed list.
        let buttons_y = client[1] - 58.0;
        notice(
            ctx,
            &id,
            // i18n: title of the window that sums up downloads added together (a playlist, a batch) once all are done
            "Downloads complete",
            client,
            true,
            winui::BG(),
            !self.seen,
            true,
            |ui, o| {
                let p = ui.painter().clone();
                crate::fileicons::paint_at(
                    ui,
                    &p,
                    crate::fileicons::Kind::FolderOpen,
                    o + vec2(10.0, 11.0),
                    32.0,
                );
                // "12 downloads finished · 1 failed", the failures in the error colour.
                let (finished, failed) = self.counts();
                let drawn = winui::text(&p, o.x + 51.0, o.y + 21.0, &finished, winui::TEXT());
                if let Some(failed) = failed {
                    let after = 51.0 + drawn.width() + 6.0;
                    let dot = winui::separator_dot(&p, o.x + after, o.y + 21.0, winui::MUTED());
                    winui::text(
                        &p,
                        o.x + after + dot.width() + 5.0,
                        o.y + 21.0,
                        &failed,
                        winui::ERROR(),
                    );
                }
                if self.finished > 0 {
                    let line = crate::i18n::fmt(
                        // i18n: under "12 downloads finished": {size} the finished files' size together, like "1.25 GB"
                        crate::i18n::t("{size} in all"),
                        &[("size", &crate::i18n::ltr(&dialog_size(self.size)))],
                    );
                    winui::text(&p, o.x + 51.0, o.y + 34.0, &line, winui::TEXT());
                }
                winui::text(
                    &p,
                    o.x + 11.0,
                    o.y + 72.0,
                    // i18n: label over the folder the downloads were saved in
                    crate::i18n::t("Saved in"),
                    winui::TEXT(),
                );
                winui::readonly_field(
                    ui,
                    r(o, 11.0, 78.0, 434.0, 23.0),
                    &display_path(&self.folder),
                    winui::BG(),
                    true,
                    "group-done-folder",
                );
                if !self.failed.is_empty() {
                    winui::text(
                        &p,
                        o.x + 11.0,
                        o.y + 120.0,
                        // i18n: label over the list of the downloads of the group that failed
                        crate::i18n::t("Failed:"),
                        winui::TEXT(),
                    );
                    for (k, f) in self.failed.iter().take(FAILED_SHOWN).enumerate() {
                        let line = if f.error.is_empty() {
                            crate::i18n::isolate(&f.name)
                        } else {
                            crate::i18n::fmt(
                                // i18n: one failed download in the summary of a group of downloads: {name} its file name, {error} why it failed
                                crate::i18n::t("{name}: {error}"),
                                &[
                                    ("name", &crate::i18n::isolate(&f.name)),
                                    ("error", &f.error),
                                ],
                            )
                        };
                        let baseline = o.y + 137.0 + 17.0 * k as f32;
                        let x = winui::note_mark(
                            ui,
                            &p,
                            o.x + 24.0,
                            baseline,
                            Some(crate::icons::Mark::Fail),
                        );
                        winui::select_fit(
                            ui,
                            x,
                            baseline,
                            &line,
                            winui::ERROR(),
                            o.x + 444.0,
                            false,
                            ("group-failed", k),
                        );
                    }
                    if self.failed.len() > FAILED_SHOWN {
                        // i18n: under the first failed downloads in the summary of a group of downloads: {n} more failed (Show in list shows them all)
                        let more = crate::i18n::tn(
                            (self.failed.len() - FAILED_SHOWN) as u64,
                            "and {n} more",
                            "and {n} more",
                        );
                        winui::text(
                            &p,
                            o.x + 24.0,
                            o.y + 137.0 + 17.0 * FAILED_SHOWN as f32,
                            &more,
                            winui::MUTED(),
                        );
                    }
                }
                let btn = |ui: &mut Ui, (x, w): (f32, f32), label: &str, kind| {
                    winui::button(ui, r(o, x, buttons_y, w, 21.0), label, kind, false, None)
                };
                // As wide as their labels in this language, Close last at the window's edge.
                let [folder_at, list_at, close_at] = winui::button_row_from_left(
                    &p,
                    &[
                        ("Open folder", 12.0, 90.0),
                        ("Show in list", 115.0, 90.0),
                        ("Close", 354.0, 90.0),
                    ],
                    13.0,
                    444.0,
                    200.0,
                )[..] else {
                    unreachable!("three buttons")
                };
                let folder = btn(ui, folder_at, "Open folder", ButtonKind::Default);
                // i18n: button: shows these downloads in MDM's list, selected
                let list = btn(ui, list_at, "Show in list", ButtonKind::Normal);
                // i18n: verb: closes this window
                let close = btn(ui, close_at, "Close", ButtonKind::Normal);
                let footer = complete_footer(ui, o, buttons_y + 34.0, &mut self.dont_show, 444.0);
                if footer.is_some() {
                    self.snooze = footer;
                }
                if folder.clicked() || winui::enter_pressed(ui) {
                    show_in_folder(&self.file);
                    Outcome::Done(GroupAction::Close)
                } else if list.clicked() {
                    Outcome::Done(GroupAction::ShowInList)
                } else if close.clicked() || self.snooze.is_some() || winui::escape_pressed(ui) {
                    Outcome::Done(GroupAction::Close)
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// "12 downloads finished": a group's summary's headline, and the tray icon's tip while
/// Download complete is snoozed (#766, #741).
pub fn finished_count(n: u64) -> String {
    // i18n: the summary of downloads added together (the Downloads complete window; the tip of the tray icon): {n} of them finished
    crate::i18n::tn(n, "{n} download finished", "{n} downloads finished")
}

// ---- Speed Limiter settings (client 453 × 145, light) --------------------------------------

/// Downloads → Speed Limiter → Settings... (notes/ui-spec/scheduler-and-misc.md §2).
pub struct SpeedSettings {
    pub kb: String,
    pub on_startup: bool,
    /// Beyond IDM (D-012): one limit for all downloads together.
    pub global_on: bool,
    pub global_kb: String,
    pub only_active: bool,
    /// How much taller the note is than IDM's three lines (a longer translation): the rows
    /// below it and the window move down by this much (from the frame before).
    note_extra: f32,
}

/// What Speed Limiter settings → OK sets.
pub struct SpeedChoice {
    pub kb: u64,
    pub on_startup: bool,
    pub global_on: bool,
    pub global_kb: u64,
    pub only_active: bool,
}

impl SpeedSettings {
    pub fn new(s: &crate::settings::Settings) -> Self {
        SpeedSettings {
            kb: s.speed_limit_kb.to_string(),
            on_startup: s.limiter_on_startup,
            global_on: s.global_limit_on,
            global_kb: s.global_limit_kb.to_string(),
            only_active: s.global_only_active,
            note_extra: 0.0,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<SpeedChoice> {
        let extra = self.note_extra;
        window(
            ctx,
            "speed-settings",
            "Speed Limiter settings",
            [453.0, 197.0 + extra],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let black = winui::LIGHT_TEXT();
                // The label ends where `text_right(265)` ended it: at 266.
                let kb_box = winui::sentence(
                    ui,
                    &p,
                    // i18n: {kb} is an input box (kilobytes per second), drawn where it stands in the translation
                    crate::i18n::t("Maximum download speed for one file {kb} KBytes/sec"),
                    &[winui::SentenceLine {
                        lead: winui::Lead::Right(o.x + 266.0),
                        lead_baseline: o.y + 21.0,
                        boxes: o + vec2(275.0, 7.0),
                        gap: 11.0,
                        baseline: o.y + 21.0,
                    }],
                    &[("kb", vec2(50.0, 23.0))],
                    |p, x, baseline, s| {
                        winui::text(p, x, baseline, s, black);
                    },
                );
                // The sentence's words are painted, not exposed: the box is named as its part
                // of it reads (#1407).
                let names = winui::sentence_names(
                    crate::i18n::t("Maximum download speed for one file {kb} KBytes/sec"),
                    &["kb"],
                );
                let kb = winui::number_field(
                    ui,
                    kb_box[0],
                    &mut self.kb,
                    1,
                    9_999_999,
                    true,
                    winui::LIGHT_BG(),
                );
                winui::name(&kb, &names[0]);
                let note = crate::i18n::t(
                    "Note: Internet servers may break connection when the speed is too limited! Thus it's not\nrecommended to use Speed Limiter to download from servers that do not support\n\"resume\" feature.",
                );
                // Wrapped inside the window (IDM's English runs to x 440); a translation longer than three
                // lines pushes the rest down and the window grows.
                let lines =
                    winui::paragraph(&p, o.x + 11.0, o.y + 47.0, note, black, o.x + 449.0, 13.0);
                self.note_extra = lines.saturating_sub(3) as f32 * 13.0;
                let o = o + vec2(0.0, self.note_extra);
                winui::checkbox_light(
                    ui,
                    o + vec2(11.0, 86.0),
                    &mut self.on_startup,
                    "Always turn on Speed Limiter on Mister Download Manager startup",
                    true,
                );
                // Beyond IDM: a limit for all downloads together.
                winui::etched_h(&p, o.x + 11.0, o.y + 108.0, 431.0);
                winui::checkbox_light_until(
                    ui,
                    o + vec2(11.0, 121.0),
                    &mut self.global_on,
                    "Limit all downloads together to",
                    true,
                    Some(o.x + 196.0),
                );
                let on = self.global_on;
                winui::number_field(
                    ui,
                    r(o, 196.0, 116.0, 60.0, 23.0),
                    &mut self.global_kb,
                    1,
                    9_999_999,
                    on,
                    winui::LIGHT_BG(),
                );
                let c = if on { black } else { winui::LIGHT_DISABLED() };
                // i18n: unit after an input box: kilobytes per second
                winui::text(
                    &p,
                    o.x + 264.0,
                    o.y + 130.0,
                    crate::i18n::t("KBytes/sec"),
                    c,
                );
                winui::checkbox_light(
                    ui,
                    o + vec2(29.0, 143.0),
                    &mut self.only_active,
                    "Only while I'm using the computer",
                    on,
                );
                let ok = winui::button_light(
                    ui,
                    r(o, 285.0, 164.0, 73.0, 21.0),
                    "OK",
                    ButtonKind::Default,
                    true,
                )
                .clicked();
                let cancel = winui::button_light(
                    ui,
                    r(o, 369.0, 164.0, 73.0, 21.0),
                    "Cancel",
                    ButtonKind::Normal,
                    false,
                )
                .clicked();
                if cancel || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if ok || winui::enter_pressed(ui) {
                    Outcome::Done(SpeedChoice {
                        kb: winui::number_in(&self.kb, 1, 9_999_999),
                        on_startup: self.on_startup,
                        global_on: self.global_on,
                        global_kb: winui::number_in(&self.global_kb, 1, 9_999_999),
                        only_active: self.only_active,
                    })
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

// ---- Paragraphs that grow their dialog -------------------------------------------------------

/// The height a dialog adds for its paragraph `key` (13 px a line beyond the lines its layout
/// planned), as the paragraph measured it last frame ([`grow_to`]): a long translation or name
/// moves what is under it down and the window grows, instead of running over the controls.
pub fn grow_extra(ctx: &egui::Context, key: &str) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(egui::Id::unique(("grow", key))))
        .unwrap_or(0.0)
}

/// Records that dialog `key` needs `extra` px more than its layout planned ([`grow_extra`]):
/// for what grows by other steps than whole lines (a row of links that wraps).
pub fn grow_px(ctx: &egui::Context, key: &str, extra: f32) {
    let extra = extra.max(0.0).ceil();
    if extra != grow_extra(ctx, key) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("grow", key)), extra));
        ctx.request_repaint();
    }
}

/// Records that paragraph `key` took `lines` lines where `planned` fit (see [`grow_extra`]); a
/// change draws again at once, at the new size.
pub fn grow_to(ctx: &egui::Context, key: &str, lines: usize, planned: usize) {
    let extra = lines.saturating_sub(planned) as f32 * 13.0;
    if extra != grow_extra(ctx, key) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("grow", key)), extra));
        ctx.request_repaint();
    }
}

// ---- Message (light) --------------------------------------------------------------------------

/// A notice with OK, sized to its text (crate::i18n::t("Cannot find …")): one line when it
/// fits, wrapped and taller when it doesn't (a long path or reason is never cut off).
pub fn message(ctx: &egui::Context, id: &str, title: &str, text: &str) -> Outcome<()> {
    // A phone: a sheet with the text whole and OK; Back closes it too. A file no app opens:
    // Share and Open folder are offered instead (minor 24).
    if crate::app::phone::active(ctx) {
        use crate::app::phone::Ico;
        use crate::phonekit::{self as kit, AskOut, Row};
        let t = kit::tones();
        let failed = (title == "Open")
            .then(|| {
                OPEN_FAILED
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
            })
            .flatten();
        let rows: Vec<Row> = if failed.is_some() {
            vec![
                // i18n: the phone's message when no app opens a file: send it to another app instead
                Row::new(crate::i18n::t("Share")).icon(Ico::Share),
                Row::new(crate::i18n::t("Open folder")).icon(Ico::Folder),
            ]
        } else {
            Vec::new()
        };
        let out = kit::ask_sheet(
            ctx,
            egui::Id::unique(("message-phone", id)),
            crate::i18n::t(title),
            &[(text, t.on_surface)],
            &rows,
            &[(crate::i18n::t("OK"), kit::Style::Primary, true)],
        );
        if let (AskOut::Row(k), Some(p)) = (out, &failed) {
            if k == 0 {
                share_download(p, false);
            } else {
                show_download_in_folder(p, false);
            }
        }
        return match out {
            AskOut::Open => Outcome::Open,
            _ => {
                *OPEN_FAILED.lock().unwrap_or_else(|e| e.into_inner()) = None;
                Outcome::Closed
            }
        };
    }
    // Tahoma −11 averages about 5.5 px a character; the box is kept between 260 and 480 px.
    let width = (text.chars().count() as f32 * 5.6 + 40.0).clamp(260.0, 480.0);
    let extra = grow_extra(ctx, id);
    window(
        ctx,
        id,
        title,
        [width, 80.0 + extra],
        false,
        winui::LIGHT_BG(),
        |ui, o| {
            let p = ui.painter().clone();
            let lines = winui::paragraph(
                &p,
                o.x + 16.0,
                o.y + 24.0,
                text,
                winui::LIGHT_TEXT(),
                o.x + width - 16.0,
                13.0,
            );
            grow_to(ui.ctx(), id, lines, 1);
            let ok = winui::button_light(
                ui,
                r(o, (width - 73.0) / 2.0, 47.0 + extra, 73.0, 21.0),
                "OK",
                ButtonKind::Default,
                false,
            )
            .clicked();
            let keys =
                ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape));
            if ok || keys {
                Outcome::Closed
            } else {
                Outcome::Open
            }
        },
    )
}

// ---- An offer: a text, its own buttons, "Don't show this again" -----------------------------

/// A notice that offers what can be done about it (the start's check, #2544): its text wrapped
/// (the window grows with it), a row of buttons of its own to the right, the first the default
/// (Enter), and "Don't show this again" under the text when [`Offer::dont_show`] offers it.
/// The title and the buttons' labels are English, marked for the catalog where they are written
/// (`i18n::mark`) and translated here; the text is in the interface's language already. A phone:
/// a sheet, the first button its footer's main action, the last its other one, those between as
/// rows, and the checkbox a switch.
pub struct Offer {
    pub id: String,
    pub title: &'static str,
    pub text: String,
    pub buttons: Vec<&'static str>,
    /// "Don't show this again", ticked or not; `None`: not offered.
    pub dont_show: Option<bool>,
}

impl Offer {
    /// Its width (client, English px).
    const W: f32 = 460.0;

    /// `Done(k)`: button `k` pressed (it stays open: the caller closes it, or keeps it for a
    /// button that acts and waits); `Closed`: Escape, Back or its title bar's close.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<usize> {
        if crate::app::phone::active(ctx) {
            return self.phone(ctx);
        }
        let w = Self::W;
        let id = self.id.as_str();
        let extra = grow_extra(ctx, id);
        let check = if self.dont_show.is_some() { 24.0 } else { 0.0 };
        let (text, buttons) = (self.text.as_str(), &self.buttons);
        let dont_show = &mut self.dont_show;
        let mut pressed = None;
        let out: Outcome<()> = question(
            ctx,
            id,
            self.title,
            [w, 96.0 + check + extra],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let lines = winui::paragraph(
                    &p,
                    o.x + 12.0,
                    o.y + 22.0,
                    text,
                    winui::TEXT(),
                    o.x + w - 12.0,
                    13.0,
                );
                grow_to(ui.ctx(), id, lines, 3);
                let o = o + vec2(0.0, extra);
                if let Some(ticked) = dont_show.as_mut() {
                    winui::checkbox(
                        ui,
                        o + vec2(12.0, 64.0),
                        ticked,
                        "Don't show this again",
                        true,
                    );
                }
                let y = 64.0 + check;
                let row: Vec<(&str, f32)> = buttons.iter().map(|b| (*b, 80.0)).collect();
                let at = winui::buttons_to_right(&p, w - 12.0, 8.0, &row, 200.0);
                for (k, (label, (x, bw))) in buttons.iter().zip(at).enumerate() {
                    let kind = if k == 0 {
                        ButtonKind::Default
                    } else {
                        ButtonKind::Normal
                    };
                    if winui::button(ui, r(o, x, y, bw, 23.0), label, kind, false, None).clicked() {
                        pressed = Some(k);
                    }
                }
                if pressed.is_none() && !buttons.is_empty() && winui::enter_pressed(ui) {
                    pressed = Some(0);
                }
                if winui::escape_pressed(ui) {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        );
        match (out, pressed) {
            (Outcome::Open, Some(k)) => Outcome::Done(k),
            (Outcome::Open, None) => Outcome::Open,
            _ => Outcome::Closed,
        }
    }

    fn phone(&mut self, ctx: &egui::Context) -> Outcome<usize> {
        use crate::phonekit::{self as kit, AskOut, Row, Trailing};
        let t = kit::tones();
        let n = self.buttons.len();
        // The footer: the last button, then the first (Android's main action at the end).
        let footer: Vec<(&str, kit::Style, bool)> = match n {
            0 => Vec::new(),
            1 => vec![(crate::i18n::t(self.buttons[0]), kit::Style::Primary, true)],
            _ => vec![
                (crate::i18n::t(self.buttons[n - 1]), kit::Style::Tonal, true),
                (crate::i18n::t(self.buttons[0]), kit::Style::Primary, true),
            ],
        };
        let between = if n > 2 {
            &self.buttons[1..n - 1]
        } else {
            &[][..]
        };
        let mut rows: Vec<Row> = between
            .iter()
            .map(|b| Row::new(crate::i18n::t(b)))
            .collect();
        if let Some(ticked) = self.dont_show {
            rows.push(
                Row::new(crate::i18n::t("Don't show this again"))
                    .trailing(Trailing::Switch(ticked)),
            );
        }
        match kit::ask_sheet(
            ctx,
            egui::Id::unique(("offer-phone", self.id.as_str())),
            crate::i18n::t(self.title),
            &[(self.text.as_str(), t.on_surface)],
            &rows,
            &footer,
        ) {
            AskOut::Open => Outcome::Open,
            AskOut::Closed => Outcome::Closed,
            AskOut::Row(k) if k < between.len() => Outcome::Done(k + 1),
            AskOut::Row(_) => {
                if let Some(ticked) = &mut self.dont_show {
                    *ticked = !*ticked;
                }
                Outcome::Open
            }
            AskOut::Button(0) if n > 1 => Outcome::Done(n - 1),
            AskOut::Button(_) => Outcome::Done(0),
        }
    }
}

// ---- Download limit reached (light) ---------------------------------------------------------

/// "Show warning before stopping downloads" (Scheduler → Download limits): says the limit was
/// reached and when downloads go on. IDM's own wording is [unknown] (lab).
pub struct LimitNotice {
    lines: [String; 2],
}

impl LimitNotice {
    pub fn new(mb: u32, hours: u32, wait: std::time::Duration) -> Self {
        let at = crate::clock::now()
            + chrono::Duration::from_std(wait).unwrap_or_else(|_| chrono::Duration::zero());
        LimitNotice {
            lines: [
                crate::i18n::fmt(
                    crate::i18n::t(
                        "The download limit ({mb} MBytes every {hours} hours) has been reached.",
                    ),
                    &[
                        ("mb", &crate::i18n::integer(u64::from(mb))),
                        ("hours", &crate::i18n::integer(u64::from(hours))),
                    ],
                ),
                crate::i18n::fmt(
                    crate::i18n::t("Downloads stopped and will resume automatically at {time}."),
                    &[(
                        "time",
                        &at.format(if crate::i18n::code() == "en" {
                            "%-I:%M %p"
                        } else {
                            "%H:%M"
                        })
                        .to_string(),
                    )],
                ),
            ],
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        if crate::app::phone::active(ctx) {
            return self.phone(ctx);
        }
        window(
            ctx,
            "limit-notice",
            "Download limits",
            [420.0, 90.0],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                for (i, line) in self.lines.iter().enumerate() {
                    winui::fit(
                        ui,
                        &p,
                        o.x + 11.0,
                        o.y + 21.0 + 13.0 * i as f32,
                        line,
                        winui::LIGHT_TEXT(),
                        o.x + 409.0,
                        ("notice-line", i),
                    );
                }
                let ok = winui::button_light(
                    ui,
                    r(o, 173.0, 57.0, 73.0, 21.0),
                    "OK",
                    ButtonKind::Default,
                    false,
                )
                .clicked();
                let keys = ui
                    .input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape));
                if ok || keys {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

// ---- When done: the wait for the downloads, then the countdown (light) ---------------------

/// A queue's or a download's "when done" (hang up, exit, turn the computer off), from the moment
/// it is asked for until it acts. It waits while any download still runs or finishes (#2535: a
/// download's own "Turn off computer when done" turned the computer off 30 s after that one
/// finished, and the others still running were cut off), saying how many; then, for Turn off, a
/// 30 s countdown that can be cancelled (or skipped) before the computer shuts down, sleeps or
/// hibernates, and a 10 s one before MDM exits (#2487: Options → Downloads' "Exit MDM when all
/// downloads finish" would otherwise end MDM the moment the last download finished, with no
/// way out). Hang up acts once the wait is over, without a countdown, as before. IDM's own
/// prompt is [unknown] (lab); turning a computer off unannounced is not acceptable.
pub struct WhenDoneCountdown {
    w: crate::queue::WhenDone,
    /// When the countdown ends: none while downloads run or finish (it hasn't started).
    deadline: Option<std::time::Instant>,
}

/// Where a "when done" is ([`WhenDoneCountdown::step`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhenDoneStep {
    /// Waiting for this many downloads, still running or finishing.
    Waiting(usize),
    /// Counting down to Turn off: this long left.
    Counting(std::time::Duration),
    /// To be done now.
    Act,
}

impl WhenDoneCountdown {
    pub const SECONDS: u64 = 30;
    /// The countdown before MDM exits (#2487): long enough to see it and press Cancel.
    pub const EXIT_SECONDS: u64 = 10;

    pub fn new(w: crate::queue::WhenDone) -> Self {
        WhenDoneCountdown { w, deadline: None }
    }

    /// What it does once its wait (and countdown) is over.
    pub fn when_done(&self) -> crate::queue::WhenDone {
        self.w
    }

    /// Another "when done" while this one waits or counts down (a queue's and a download's):
    /// one wait for both, each action once. A Turn off already chosen keeps its mode.
    pub fn join(&mut self, w: crate::queue::WhenDone) {
        self.w.hang_up |= w.hang_up;
        self.w.exit |= w.exit;
        if self.w.turn_off.is_none() {
            self.w.turn_off = w.turn_off;
            self.w.force = w.force;
        }
    }

    /// Where it is now, with `busy` downloads still running or finishing
    /// (`App::busy_downloads`). The countdown starts once none is; one starting meanwhile (a
    /// queue's next file) holds it again, and it starts over after that one.
    pub fn step(&mut self, busy: usize, now: std::time::Instant) -> WhenDoneStep {
        if busy > 0 {
            self.deadline = None;
            return WhenDoneStep::Waiting(busy);
        }
        let seconds = match (self.w.turn_off, self.w.exit) {
            (Some(_), _) => Self::SECONDS,
            (None, true) => Self::EXIT_SECONDS,
            (None, false) => return WhenDoneStep::Act,
        };
        if self.deadline.is_none() {
            tracing::info!(
                "when done: nothing is running any more; {seconds} s to Cancel before it acts"
            );
        }
        let end = *self
            .deadline
            .get_or_insert(now + std::time::Duration::from_secs(seconds));
        let left = end.saturating_duration_since(now);
        if left.is_zero() {
            WhenDoneStep::Act
        } else {
            WhenDoneStep::Counting(left)
        }
    }

    /// The window's two lines at `step`: whole sentences, as the verb's form and place differ
    /// between languages.
    pub fn lines(&self, step: WhenDoneStep) -> [String; 2] {
        use crate::queue::TurnOff;
        let seconds = |left: std::time::Duration| {
            crate::i18n::integer(left.as_secs() + u64::from(left.subsec_millis() > 0))
        };
        let shuts = |template: &str, n: &str| crate::i18n::fmt(template, &[("n", n)]);
        match step {
            WhenDoneStep::Waiting(n) => {
                let first = crate::i18n::tn(
                    n as u64,
                    // i18n: the Turn off computer / Exit when done window: it waits until no download is still running or finishing (writing its file, being extracted…); {n} = how many are left
                    "Waiting for {n} download to finish.",
                    "Waiting for {n} downloads to finish.",
                );
                let all = crate::i18n::integer(Self::SECONDS);
                let then = match (self.w.turn_off, self.w.exit) {
                    (Some(TurnOff::ShutDown), _) => shuts(
                        // i18n: the Turn off computer window, under "Waiting for 2 downloads to finish.": after they finish, a countdown of {n} seconds, then shut down
                        crate::i18n::t("After that, the computer will shut down in {n} seconds."),
                        &all,
                    ),
                    (Some(TurnOff::Sleep), _) => shuts(
                        // i18n: the Turn off computer window, under "Waiting for 2 downloads to finish.": after they finish, a countdown of {n} seconds, then sleep
                        crate::i18n::t("After that, the computer will go to sleep in {n} seconds."),
                        &all,
                    ),
                    (Some(TurnOff::Hibernate), _) => shuts(
                        // i18n: the Turn off computer window, under "Waiting for 2 downloads to finish.": after they finish, a countdown of {n} seconds, then hibernate
                        crate::i18n::t("After that, the computer will hibernate in {n} seconds."),
                        &all,
                    ),
                    (None, true) => {
                        // i18n: the Exit when done window, under "Waiting for 2 downloads to finish.": after they finish, MDM closes
                        crate::i18n::t("After that, Mister Download Manager will exit.").to_owned()
                    }
                    (None, false) => {
                        // i18n: the Hang up modem when done window, under "Waiting for 2 downloads to finish.": after they finish, the dial-up connection is ended
                        crate::i18n::t("After that, the dial-up connection will be ended.")
                            .to_owned()
                    }
                };
                [first, then]
            }
            WhenDoneStep::Counting(_) | WhenDoneStep::Act => {
                let n = seconds(left_of(step));
                let sentence = match self.w.turn_off {
                    None => {
                        // i18n: the Exit when done window (#2487), once every download has finished: a countdown, Cancel keeps MDM open
                        crate::i18n::t("Mister Download Manager will exit in {n} seconds.")
                    }
                    Some(TurnOff::Sleep) => {
                        crate::i18n::t("The computer will go to sleep in {n} seconds.")
                    }
                    Some(TurnOff::Hibernate) => {
                        crate::i18n::t("The computer will hibernate in {n} seconds.")
                    }
                    _ => crate::i18n::t("The computer will shut down in {n} seconds."),
                };
                [
                    // i18n: the Turn off computer window, once every download running has finished (or failed, or was stopped): the countdown follows
                    crate::i18n::t("No download is running any more.").to_owned(),
                    shuts(sentence, &n),
                ]
            }
        }
    }

    /// `Done` once its wait and countdown are over, or "Turn off now" was pressed; `Closed` on
    /// Cancel (while it waits too). `busy`: the downloads still running or finishing.
    pub fn show(&mut self, ctx: &egui::Context, busy: usize) -> Outcome<()> {
        let step = self.step(busy, std::time::Instant::now());
        if step == WhenDoneStep::Act {
            return Outcome::Done(());
        }
        // A phone's "Close the app" (only a queue's) closes it once its downloads are done, as
        // before: a desktop window isn't drawn there.
        if crate::app::phone::active(ctx)
            && self.w.turn_off.is_none()
            && matches!(step, WhenDoneStep::Counting(_))
        {
            return Outcome::Done(());
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        // A phone keeps its queue's "Close the app" (its only one) waiting without a window:
        // a desktop window isn't drawn there.
        if crate::app::phone::active(ctx) && matches!(step, WhenDoneStep::Waiting(_)) {
            return Outcome::Open;
        }
        let waiting = matches!(step, WhenDoneStep::Waiting(_));
        let [first, second] = self.lines(step);
        // Tahoma −11 averages about 5.5 px a character: as wide as the longer line needs, a
        // longer one still wraps (and the window grows).
        let longest = first.chars().count().max(second.chars().count());
        let width = (longest as f32 * 5.6 + 30.0).clamp(374.0, 520.0);
        let extra = grow_extra(ctx, "turn-off");
        // The buttons' English places (in 374), centred in a wider window.
        let shift = (width - 374.0) / 2.0;
        question(
            ctx,
            "turn-off",
            "Mister Download Manager",
            [width, 100.0 + extra],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let black = winui::LIGHT_TEXT();
                let right = o.x + width - 11.0;
                let a = winui::paragraph(&p, o.x + 11.0, o.y + 21.0, &first, black, right, 13.0);
                let b = winui::paragraph(
                    &p,
                    o.x + 11.0,
                    o.y + 21.0 + 13.0 * a as f32,
                    &second,
                    black,
                    right,
                    13.0,
                );
                grow_to(ui.ctx(), "turn-off", a + b, 2);
                let y = 63.0 + grow_extra(ui.ctx(), "turn-off");
                // While it waits, Cancel alone: nothing turns the computer off before the
                // downloads are done. As wide as their labels in this language (#192): a longer
                // one pushes Cancel right.
                // Exit's countdown acts with "Exit now", Turn off's with "Turn off now".
                let now_label = if self.w.turn_off.is_none() {
                    // i18n: button, the Exit when done window's countdown (#2487): MDM exits at once
                    crate::i18n::mark("Exit now")
                } else {
                    crate::i18n::mark("Turn off now")
                };
                let row = if waiting {
                    winui::button_row_from_left(
                        &p,
                        &[("Cancel", (width - 73.0) / 2.0, 73.0)],
                        10.0,
                        width - 11.0,
                        200.0,
                    )
                } else {
                    winui::button_row_from_left(
                        &p,
                        &[
                            (now_label, 94.0 + shift, 90.0),
                            ("Cancel", 194.0 + shift, 73.0),
                        ],
                        10.0,
                        width - 11.0,
                        200.0,
                    )
                };
                let now = !waiting
                    && winui::button_light(
                        ui,
                        r(o, row[0].0, y, row[0].1, 21.0),
                        now_label,
                        ButtonKind::Normal,
                        false,
                    )
                    .clicked();
                let cancel_at = row[row.len() - 1];
                let cancel = winui::button_light(
                    ui,
                    r(o, cancel_at.0, y, cancel_at.1, 21.0),
                    "Cancel",
                    ButtonKind::Default,
                    false,
                )
                .clicked();
                // Enter: Cancel, the default button.
                let cancel = cancel || winui::escape_pressed(ui) || winui::enter_pressed(ui);
                Self::answer(cancel, now)
            },
        )
    }

    /// The window's answer to its buttons: Cancel closes it (nothing is done), "Turn off now"
    /// acts at once; the time running out comes from [`Self::step`].
    pub fn answer(cancel: bool, now: bool) -> Outcome<()> {
        if cancel {
            Outcome::Closed
        } else if now {
            Outcome::Done(())
        } else {
            Outcome::Open
        }
    }
}

/// [`WhenDoneStep::Counting`]'s time left (none once it acts).
fn left_of(step: WhenDoneStep) -> std::time::Duration {
    match step {
        WhenDoneStep::Counting(left) => left,
        _ => std::time::Duration::ZERO,
    }
}

/// Tests only: MDM_TEST_TURN_OFF=<file>. Nothing is turned off, put to sleep, hibernated or
/// hung up: what would have been done goes to the log and is added to that file, a line each.
/// An off-screen copy (MDM_OFFSCREEN) and this crate's tests never do it either (they only log).
/// Never set for users.
const TEST_TURN_OFF: &str = "MDM_TEST_TURN_OFF";

/// Whether a "when done" power action (`what`) stays undone, logged only: a test's copy of MDM
/// ([`TEST_TURN_OFF`], [`crate::hands_off`]).
pub fn power_held_for_test(what: &str) -> bool {
    let file = std::env::var_os(TEST_TURN_OFF).filter(|v| !v.is_empty());
    if file.is_none() && !crate::hands_off() {
        return false;
    }
    tracing::warn!("when done (a test's copy: nothing done): {what}");
    if let Some(file) = file {
        use std::io::Write;
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)
        {
            let _ = writeln!(f, "{at} {what}");
        }
    }
    true
}

/// Shut down, sleep or hibernate now (`force`: don't let other programs hold it up).
pub fn turn_off(mode: crate::queue::TurnOff, force: bool) {
    #[cfg(not(target_os = "android"))]
    use crate::queue::TurnOff;
    if power_held_for_test(&format!("turn off: {mode:?}, force {force}")) {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("shutdown");
        match mode {
            TurnOff::ShutDown => cmd.args(["/s", "/t", "0"]),
            TurnOff::Hibernate => cmd.arg("/h"),
            TurnOff::Sleep => {
                if !crate::win32::sleep(force) {
                    // i18n: why the computer could not be put to sleep (fills {error})
                    tell_turn_off_failed(crate::i18n::t("Windows refused").to_owned());
                }
                return;
            }
        };
        // "Force processes to terminate": don't wait for programs that hold it up.
        if force {
            cmd.arg("/f");
        }
        // No console window flashing up (CREATE_NO_WINDOW).
        cmd.creation_flags(0x0800_0000);
        run_or_tell(cmd);
    }
    // Linux: systemd, as the desktop's own menu does; forcing ignores the programs that ask
    // to delay it (inhibitors).
    #[cfg(target_os = "linux")]
    {
        let verb = match mode {
            TurnOff::ShutDown => "poweroff",
            TurnOff::Hibernate => "hibernate",
            TurnOff::Sleep => "suspend",
        };
        let mut cmd = std::process::Command::new("systemctl");
        cmd.arg(verb);
        if force {
            cmd.arg("--ignore-inhibitors");
        }
        run_or_tell(cmd);
    }
    // macOS: through System Events, as the Apple menu does (macOS has no separate
    // hibernate: its sleep writes memory to disk as set up); apps can still object.
    #[cfg(target_os = "macos")]
    {
        let script = match mode {
            TurnOff::ShutDown => "tell application \"System Events\" to shut down",
            TurnOff::Hibernate | TurnOff::Sleep => "tell application \"System Events\" to sleep",
        };
        let mut cmd = std::process::Command::new("osascript");
        cmd.args(["-e", script]);
        run_or_tell(cmd);
        let _ = force;
    }
    // Android: no app may shut the phone down or put it to sleep.
    #[cfg(target_os = "android")]
    {
        let _ = (mode, force);
        tell_turn_off_failed(
            // i18n: why the phone could not be turned off after the queue (fills {error}, Android)
            crate::i18n::t("Android doesn't let apps turn the phone off").to_owned(),
        );
    }
}

// ---- Confirm deletion of downloads (client 374 × 120, light) ----------------------------------

/// "Confirm deletion of downloads": Delete / Remove / Delete All Completed. Asks whether the
/// files go too (user, 2026-10-29: IDM's checkbox; for an unfinished download its data so far),
/// for one download or several. `Done((files, dont_show_again))` on Yes. A selection containing
/// finished downloads starts unticked unless opened with Shift+Delete (#1563).
pub struct ConfirmDelete {
    pub ids: Vec<u64>,
    /// The file name when there is one download.
    name: String,
    /// All selected downloads were unfinished when the question opened.
    unfinished: bool,
    /// An ordinary Delete of only unfinished downloads can remember the answer.
    pub remember_unfinished: bool,
    /// "Also delete the files from disk".
    pub files: bool,
    /// How many of the downloads are finished: their files go too when `files` is ticked.
    pub finished: u64,
    /// Of those, how many go to the system's bin (#2661, `crate::trash`); the rest for good.
    pub binned: u64,
    /// The downloads whose finished files the question promises to the bin: the delete sends
    /// exactly these there, and deletes no other for good instead (#2946).
    pub to_bin: std::collections::HashSet<u64>,
    /// The finished downloads it weighed for that (one that finishes while it is open isn't).
    pub weighed: std::collections::HashSet<u64>,
    /// Options → General → "Delete files for good" is ticked (#2661): the files that don't go
    /// to the bin go by the user's choice, not because the bin can't take them.
    pub for_good: bool,
    dont_show: bool,
}

impl ConfirmDelete {
    pub fn new(
        ids: Vec<u64>,
        name: String,
        unfinished_choice: Option<bool>,
        with_files: bool,
        finished: u64,
    ) -> Self {
        ConfirmDelete {
            ids,
            name,
            unfinished: unfinished_choice.is_some(),
            remember_unfinished: unfinished_choice.is_some() && !with_files,
            files: with_files || unfinished_choice.unwrap_or(false),
            finished,
            binned: 0,
            to_bin: Default::default(),
            weighed: Default::default(),
            for_good: false,
            dont_show: false,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<(bool, bool)> {
        if crate::app::phone::active(ctx) {
            return self.phone(ctx);
        }
        let n = self.ids.len() as u64;
        let extra = grow_extra(ctx, "confirm-delete");
        // The finished files' line under the box, while it is ticked (#1563).
        let warned = grow_extra(ctx, "confirm-delete-finished");
        // A phone (phone.rs): the page's width, Yes and No side by side and finger-sized under
        // "Don't show this dialog again".
        let phone = crate::app::phone::active(ctx);
        let wide = if phone {
            crate::app::phone::sheet_width(ctx)
        } else {
            374.0
        };
        let tall = if phone { 180.0 } else { 146.0 };
        question(
            ctx,
            "confirm-delete",
            "Confirm deletion of downloads",
            [wide, tall + extra + warned],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let black = winui::LIGHT_TEXT();
                let text = if n == 1 && self.unfinished {
                    crate::i18n::t(
                        "The selected download is not complete. Are you sure you want to delete
it from Mister Download Manager list of downloads?",
                    )
                    .to_owned()
                } else if n == 1 {
                    // The whole name (two similar names must stay apart): the box grows.
                    let name = self.name.clone();
                    crate::i18n::fmt(
                        crate::i18n::t(
                            "Are you sure you want to delete \"{name}\" from Mister Download Manager list of downloads?",
                        ),
                        // A file name keeps its own direction (an Arabic one reads right to left).
                        &[("name", &crate::i18n::isolate(&name))],
                    )
                } else {
                    // Two or more (one download has its own sentences above); the singular form
                    // is for languages whose "one" form also counts 21, 31…
                    crate::i18n::fmt(
                        // i18n: never shown for a single download
                        &crate::i18n::tn(
                            n,
                            "Are you sure you want to delete {n} download from Mister Download Manager list of downloads?",
                            "Are you sure you want to delete these {n} downloads from Mister Download Manager list of downloads?",
                        ),
                        &[("n", &crate::i18n::integer(n))],
                    )
                };
                let right = o.x + wide - 12.0;
                let lines = winui::paragraph(&p, o.x + 11.0, o.y + 21.0, &text, black, right, 13.0);
                grow_to(ui.ctx(), "confirm-delete", lines, 3);
                let o = o + vec2(0.0, extra);
                let files = if n == 1 {
                    crate::i18n::t("Also delete the file from disk").to_owned()
                } else {
                    crate::i18n::fmt(
                        // i18n: never shown for a single file
                        &crate::i18n::tn(
                            n,
                            "Also delete the {n} file from disk",
                            "Also delete the {n} files from disk",
                        ),
                        &[("n", &crate::i18n::integer(n))],
                    )
                };
                winui::checkbox_light(ui, o + vec2(24.0, 60.0), &mut self.files, &files, true);
                // Ticked, the finished downloads' files go too: said, so none is lost by
                // surprise (#1563); under the box, beside its caption.
                let warn = if self.files && self.finished > 0 {
                    let text = delete_warning(self.finished, self.binned, self.for_good);
                    let lines = winui::paragraph(
                        &p,
                        o.x + 40.0,
                        o.y + 88.0,
                        &text,
                        winui::ERROR(),
                        right,
                        13.0,
                    );
                    lines as f32 * 13.0 + 6.0
                } else {
                    0.0
                };
                grow_px(ui.ctx(), "confirm-delete-finished", warn);
                let o = o + vec2(0.0, warn);
                // Where Yes and No are, and the "Don't show" box's top.
                let (yes_at, no_at, dont_y) = if phone {
                    let half = (wide - 24.0 - 8.0) / 2.0;
                    (
                        r(o, 12.0, 122.0, half, 44.0),
                        r(o, 12.0 + half + 8.0, 122.0, half, 44.0),
                        88.0,
                    )
                } else {
                    (
                        r(o, 94.0, 86.0, 73.0, 21.0),
                        r(o, 207.0, 86.0, 73.0, 21.0),
                        120.0,
                    )
                };
                let yes =
                    winui::button_light(ui, yes_at, "Yes", ButtonKind::Default, false).clicked();
                let no = winui::button_light(ui, no_at, "No", ButtonKind::Normal, false).clicked();
                winui::checkbox_light(
                    ui,
                    o + vec2(24.0, dont_y),
                    &mut self.dont_show,
                    "Don't show this dialog again",
                    true,
                );
                if no || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if yes || winui::enter_pressed(ui) {
                    Outcome::Done((self.files, self.dont_show))
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// What the delete question says of the finished files going with their downloads (#1563): how
/// many go to the system's bin (#2661: the Recycle Bin, the Trash), and how many for good (a
/// drive with no bin, a Recycle Bin turned off or too small for the file), and why: the bin
/// can't take them, or `for_good`, the user chose it in Options.
fn delete_warning(finished: u64, binned: u64, for_good: bool) -> String {
    let binned = binned.min(finished);
    let good = finished - binned;
    let mut lines = Vec::new();
    if binned > 0 {
        let text = if cfg!(windows) {
            // i18n: under "Also delete the files from disk", while it is ticked (Windows): how many finished files go to the Recycle Bin, where they can be restored from
            crate::i18n::tn(
                binned,
                "This also moves {n} finished file to the Recycle Bin.",
                "This also moves {n} finished files to the Recycle Bin.",
            )
        } else {
            // i18n: under "Also delete the files from disk", while it is ticked (macOS, Linux): how many finished files go to the Trash, where they can be restored from
            crate::i18n::tn(
                binned,
                "This also moves {n} finished file to the Trash.",
                "This also moves {n} finished files to the Trash.",
            )
        };
        lines.push(crate::i18n::fmt(
            &text,
            &[("n", &crate::i18n::integer(binned))],
        ));
    }
    if good > 0 {
        // These can't be restored: said, with why, before anything is deleted (#2661).
        let text = if for_good {
            // i18n: under "Also delete the files from disk", while it is ticked: how many finished files are deleted for good, with no way to restore them (Options → General → "Delete files for good" is ticked)
            crate::i18n::tn(
                good,
                "This also deletes {n} finished file for good.",
                "This also deletes {n} finished files for good.",
            )
        } else if cfg!(target_os = "android") {
            // A phone has no bin at all.
            // i18n: under "Also delete the files from disk", while it is ticked: how many of the downloads being deleted are finished, whose complete files are deleted from the disk too (for good: their drive has no Recycle Bin or Trash)
            crate::i18n::tn(
                good,
                "This also deletes {n} finished file.",
                "This also deletes {n} finished files.",
            )
        } else if cfg!(windows) {
            // i18n: under "Also delete the files from disk", while it is ticked (Windows): how many finished files are deleted for good, with no way to restore them, because the Recycle Bin can't take them (their drive has none, such as a network share or a USB stick, or the bin is turned off or too small for them)
            crate::i18n::tn(
                good,
                "This also deletes {n} finished file for good: the Recycle Bin can't take it.",
                "This also deletes {n} finished files for good: the Recycle Bin can't take them.",
            )
        } else {
            // i18n: under "Also delete the files from disk", while it is ticked (macOS, Linux): how many finished files are deleted for good, with no way to restore them, because the Trash can't take them (their drive has none, such as a network drive or one other than the home folder's)
            crate::i18n::tn(
                good,
                "This also deletes {n} finished file for good: the Trash can't take it.",
                "This also deletes {n} finished files for good: the Trash can't take them.",
            )
        };
        lines.push(crate::i18n::fmt(
            &text,
            &[("n", &crate::i18n::integer(good))],
        ));
    }
    lines.join(" ")
}

// ---- Confirm deletion of missing downloads (light) ---------------------------------------------

/// "Confirm deletion of missing downloads": Delete Missing (#2574). Always asks before removing
/// missing completed entries from the list (never bypassed by `confirm_delete`), with no disk
/// deletion option and no "Don't show again". **No** is the default (Enter, Esc): nothing goes
/// on one key. `Done(())` on Yes.
pub struct ConfirmDeleteMissing {
    pub ids: Vec<u64>,
}

impl ConfirmDeleteMissing {
    pub fn new(ids: Vec<u64>) -> Self {
        Self { ids }
    }

    pub fn prompt(&self) -> String {
        let n = self.ids.len() as u64;
        crate::i18n::fmt(
            // i18n: confirmation dialog for Delete Missing; {n} = number of missing completed list entries
            &crate::i18n::tn(
                n,
                "Remove {n} missing download from the list? Only the list entry will be removed; no files on disk will be deleted.",
                "Remove {n} missing downloads from the list? Only the list entries will be removed; no files on disk will be deleted.",
            ),
            &[("n", &crate::i18n::integer(n))],
        )
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        if crate::app::phone::active(ctx) {
            let mut d = crate::phonekit::Dialog::confirm(
                crate::i18n::t("Confirm deletion of missing downloads"),
                &self.prompt(),
                crate::i18n::t("Remove"),
                true,
            );
            return match crate::phonekit::dialog(
                ctx,
                egui::Id::unique("confirm-delete-missing-phone"),
                &mut d,
            ) {
                crate::phonekit::DialogOut::Confirmed => Outcome::Done(()),
                crate::phonekit::DialogOut::Cancelled => Outcome::Closed,
                _ => Outcome::Open,
            };
        }
        let text = self.prompt();
        let extra = grow_extra(ctx, "confirm-delete-missing");
        let wide = 390.0;
        let tall = 112.0;
        question(
            ctx,
            "confirm-delete-missing",
            "Confirm deletion of missing downloads",
            [wide, tall + extra],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let lines = winui::paragraph(
                    &p,
                    o.x + 11.0,
                    o.y + 21.0,
                    &text,
                    winui::LIGHT_TEXT(),
                    o.x + wide - 12.0,
                    13.0,
                );
                grow_to(ui.ctx(), "confirm-delete-missing", lines, 3);
                let o = o + vec2(0.0, extra);
                let yes = winui::button_light(
                    ui,
                    r(o, 102.0, 74.0, 73.0, 21.0),
                    "Yes",
                    ButtonKind::Normal,
                    false,
                )
                .clicked();
                // No is the default: Enter keeps every entry; only Yes removes.
                let no = winui::button_light(
                    ui,
                    r(o, 215.0, 74.0, 73.0, 21.0),
                    "No",
                    ButtonKind::Default,
                    false,
                )
                .clicked();
                if yes {
                    Outcome::Done(())
                } else if no || winui::escape_pressed(ui) || winui::enter_pressed(ui) {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

// ---- Columns ------------------------------------------------------------------------------------

/// The Columns dialog's rows: as tall as any list's, every column in view (no scroll bar).
const COLUMNS_ROW: f32 = 17.0;
/// Its list's box: every row, its frame and a pixel each side.
const COLUMNS_LIST_H: f32 = COLUMNS_ROW * crate::list::COLS as f32 + 4.0;
/// Where the list starts, under the line that says what to do.
const COLUMNS_LIST_Y: f32 = 30.0;
/// OK and Cancel, under the list.
const COLUMNS_BUTTONS_Y: f32 = COLUMNS_LIST_Y + COLUMNS_LIST_H + 12.0;

/// What the Columns dialog hands back on OK: the order, which columns show, and whether Reset
/// was pressed (the caller then puts the widths back too).
pub type ColumnsChoice = (Vec<usize>, [bool; crate::list::COLS], bool);

/// "Columns" (the header's right-click → Columns..., View → Customize URL List...): which columns
/// the download list shows, and in what order. Its list is the shared row list: Up, Down, Home,
/// End and typing pick a column, Space or its box shows or hides it, Alt+Up and Alt+Down (or
/// Move up, Move down) move it. File Name always shows. Works on a copy until OK.
pub struct Columns {
    order: Vec<usize>,
    visible: [bool; crate::list::COLS],
    rows: winui::RowList,
    /// The list had the keys last pass: Alt+Up and Alt+Down are its, not the window's.
    list_focused: bool,
    reset: bool,
    focus_requested: bool,
    /// The buttons' column, as wide as its longest label in this language (95 at least): the
    /// window grows by what it takes beyond that, the list keeps its width. Measured as the
    /// window is drawn (a new window is hidden until its second frame, so it opens at its size).
    side_w: f32,
}

impl Columns {
    pub fn new(list: &crate::list::ListState) -> Self {
        let mut rows = winui::RowList::default();
        rows.selected = Some(0);
        Columns {
            order: list.order.clone(),
            visible: list.visible,
            rows,
            list_focused: false,
            reset: false,
            focus_requested: false,
            side_w: 95.0,
        }
    }

    /// A column's name as the header says it (the narrow Q by its whole name).
    pub fn name(slot: usize) -> String {
        let t = crate::list::TITLES[slot];
        if t == "Q" {
            crate::i18n::tc("column", "Queue").to_owned()
        } else {
            crate::i18n::tc("column", t).to_owned()
        }
    }

    /// The selected column one place up (`-1`) or down (`1`), when it can go.
    fn shift(&mut self, by: isize) {
        let Some(i) = self.rows.selected else { return };
        let to = i as isize + by;
        if to < 0 || to as usize >= self.order.len() {
            return;
        }
        self.order.swap(i, to as usize);
        self.rows.selected = Some(to as usize);
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<ColumnsChoice> {
        let out = window(
            ctx,
            "columns",
            "Columns",
            [265.0 + self.side_w, COLUMNS_BUTTONS_Y + 32.0],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                // i18n: button in the Columns dialog: move the selected column one place towards the start of the list
                const UP: &str = crate::i18n::mark("Move up");
                // i18n: button in the Columns dialog: move the selected column one place towards the end of the list
                const DOWN: &str = crate::i18n::mark("Move down");
                // i18n: button in the Columns dialog: put the columns back as they first were (order, widths, all shown)
                const RESET: &str = crate::i18n::mark("Reset");
                let side_w = [UP, DOWN, RESET]
                    .iter()
                    .map(|l| winui::button_width(&p, l, 95.0))
                    .fold(95.0, f32::max);
                if side_w != self.side_w {
                    self.side_w = side_w;
                    ui.ctx().request_repaint();
                }
                let right = 265.0 + self.side_w;
                winui::text(
                    &p,
                    o.x + 11.0,
                    o.y + 20.0,
                    // i18n: the Columns dialog: what it is for, above its list of the download list's columns
                    crate::i18n::t("Choose columns to show"),
                    winui::TEXT(),
                );
                let n = self.order.len();
                // Taken before the list sees them: plain Up and Down are its own.
                let (lift, lower) = if self.list_focused {
                    ui.input_mut(|i| {
                        (
                            i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowUp),
                            i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowDown),
                        )
                    })
                } else {
                    (false, false)
                };
                if lift {
                    self.shift(-1);
                }
                if lower {
                    self.shift(1);
                }
                // i18n: what a screen reader calls the Columns dialog's list of the download list's columns
                self.rows.name = crate::i18n::t("Columns");
                let (order, visible) = (&self.order, &mut self.visible);
                let mut toggle = None;
                let ev = winui::row_list(
                    ui,
                    "columns-rows",
                    r(o, 11.0, COLUMNS_LIST_Y, 232.0, COLUMNS_LIST_H),
                    n,
                    COLUMNS_ROW,
                    &mut self.rows,
                    |ui, clip, i, row, look| {
                        let slot = order[i];
                        let name = Self::name(slot);
                        let glyph = egui::pos2(row.left() + 5.0, row.top() + 2.0);
                        if slot == 0 {
                            // File Name always shows: its box ticked and greyed.
                            winui::check_box_glyph(
                                clip,
                                winui::rect(egui::Rect::from_min_size(glyph, vec2(13.0, 13.0))),
                                true,
                                winui::State::Disabled,
                            );
                        } else {
                            let mut on = visible[slot];
                            if winui::row_check(
                                ui,
                                clip,
                                glyph,
                                &mut on,
                                &name,
                                ("columns-row", slot),
                            ) {
                                toggle = Some(i);
                            }
                        }
                        look.name = name.clone();
                        winui::fit(
                            ui,
                            clip,
                            glyph.x + 19.0,
                            row.top() + 12.0,
                            &name,
                            look.ink,
                            row.right() - 4.0,
                            ("columns-name", slot),
                        );
                    },
                );
                self.list_focused = ev.focused;
                if ev.focused {
                    self.rows
                        .type_to(ui, "columns-rows", n, |i| Self::name(self.order[i]));
                }
                if let Some(i) = toggle.or(ev.space).or(ev.double_clicked) {
                    let slot = self.order[i];
                    if slot != 0 {
                        self.visible[slot] = !self.visible[slot];
                    }
                }
                let at = self.rows.selected;
                let can_up = at.is_some_and(|i| i > 0);
                let can_down = at.is_some_and(|i| i + 1 < n);
                let state = |on: bool| {
                    if on {
                        ButtonKind::Normal
                    } else {
                        ButtonKind::Disabled
                    }
                };
                if winui::button(
                    ui,
                    r(o, 254.0, COLUMNS_LIST_Y, self.side_w, 21.0),
                    UP,
                    state(can_up),
                    false,
                    None,
                )
                .clicked()
                {
                    self.shift(-1);
                }
                if winui::button(
                    ui,
                    r(o, 254.0, COLUMNS_LIST_Y + 27.0, self.side_w, 21.0),
                    DOWN,
                    state(can_down),
                    false,
                    None,
                )
                .clicked()
                {
                    self.shift(1);
                }
                if winui::button(
                    ui,
                    r(o, 254.0, COLUMNS_LIST_Y + 62.0, self.side_w, 21.0),
                    RESET,
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked()
                {
                    let fresh = crate::list::ListState::default();
                    self.order = fresh.order;
                    self.visible = fresh.visible;
                    self.reset = true;
                    self.rows.selected = Some(0);
                }
                self.visible[0] = true;
                let ok = winui::button(
                    ui,
                    r(o, right - 172.0, COLUMNS_BUTTONS_Y, 73.0, 21.0),
                    "OK",
                    ButtonKind::Default,
                    false,
                    None,
                )
                .clicked();
                let cancel = winui::button(
                    ui,
                    r(o, right - 88.0, COLUMNS_BUTTONS_Y, 73.0, 21.0),
                    "Cancel",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                if cancel || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if ok || winui::enter_pressed(ui) {
                    Outcome::Done((self.order.clone(), self.visible, self.reset))
                } else {
                    Outcome::Open
                }
            },
        );
        if matches!(out, Outcome::Open) && !self.focus_requested && focus_when_shown(ctx, "columns")
        {
            focus(ctx, dialog_viewport("columns"));
            self.focus_requested = true;
        }
        out
    }
}

/// Minimize a window as its title bar's Minimize asks (`hwnd`: the window, once known). On
/// Windows by the system's own command, as the system's title bar sends it, so a window whose
/// title bar is ours animates down to the taskbar like any other (#874).
pub fn minimize(ctx: &egui::Context, hwnd: Option<isize>) {
    #[cfg(windows)]
    if let Some(h) = hwnd {
        crate::win32::minimize(h);
        return;
    }
    let _ = hwnd;
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
}

/// Select the file in Explorer (Finder, the Linux file manager). A file that is gone: its
/// folder, if that is still there.
/// Bring an open window to the front (and back from the taskbar): asked for again, it came
/// to nothing while it sat behind the main window.
pub fn raise(ctx: &egui::Context, viewport: ViewportId) {
    ctx.send_viewport_cmd_to(viewport, egui::ViewportCommand::Minimized(false));
    // Off-screen test runs never take the focus (lib.rs `offscreen`), as the other paths here.
    if !crate::offscreen() {
        #[cfg(target_os = "macos")]
        {
            // macOS: the window alone, as when it opened (`unix::macos_bring_window_forward`).
            // Activating MDM and winit's focus brought every window of MDM forward with it: the
            // browser's same address again put the main window in front of the browser, behind
            // its Download File Info (#1825). A window not on screen as it is (minimized, its
            // title not known yet) comes back as before.
            let title = (viewport != ViewportId::ROOT)
                .then(|| ctx.input(|i| i.raw.viewports.get(&viewport)?.title.clone()))
                .flatten();
            if title.is_some_and(|t| crate::unix::macos_bring_window_forward(&t).is_some()) {
                return;
            }
            crate::unix::macos_activate_app();
        }
        focus(ctx, viewport);
    }
}

/// Bring `viewport`'s window to the front with the keyboard: every window of MDM comes forward
/// through here (a test holds the line), never by egui's `Focus` command. On Windows winit
/// carries that command out with a made-up Left Alt press and release (`SendInput`, to get past
/// Windows' foreground lock), and every program listening for Alt across the system heard it:
/// a push-to-talk key went off when the browser asked MDM for a window (#1645). There the
/// window comes forward MDM's own way once it shows ([`focus_pending`], each frame), with the
/// right to the foreground the browser's native host or a second launch passed on, else joined
/// to the input of the window in front; a refusal even then flashes its taskbar button, as
/// Windows means a program in the background to ask. Linux and macOS: winit's focus, which sends
/// no input (X11 `_NET_ACTIVE_WINDOW`, macOS `activateIgnoringOtherApps`, nothing on Wayland).
/// Off-screen test runs never take the focus (lib.rs `offscreen`).
pub fn focus(ctx: &egui::Context, viewport: ViewportId) {
    if crate::offscreen() {
        return;
    }
    #[cfg(windows)]
    {
        let until = std::time::Instant::now() + FOCUS_WAIT;
        ctx.data_mut(|d| {
            let asked = d.get_temp_mut_or_default::<Vec<(ViewportId, std::time::Instant)>>(
                egui::Id::unique(FOCUS_ASKED),
            );
            if !asked.iter().any(|(v, _)| *v == viewport) {
                asked.push((viewport, until));
            }
        });
        // The window is looked for in the next frame, once the commands of this one (shown,
        // restored) are carried out.
        ctx.request_repaint();
    }
    #[cfg(not(windows))]
    ctx.send_viewport_cmd_to(viewport, egui::ViewportCommand::Focus);
}

/// Where [`focus`] keeps the windows it was asked to bring forward (Windows), each with when to
/// give up on it.
#[cfg(windows)]
const FOCUS_ASKED: &str = "dialogs-focus-asked";

/// How long [`focus`] waits for a window to show (a dialog is shown a frame or two after it is
/// made, once it has its theme; the main window once it is back from the tray).
#[cfg(windows)]
const FOCUS_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// The windows [`focus`] was asked for that show now, brought forward; the others asked again
/// in the next frame until their time is up. Called at every frame (`App::logic`).
#[cfg(windows)]
pub fn focus_pending(ctx: &egui::Context) {
    let key = egui::Id::unique(FOCUS_ASKED);
    let asked = ctx.data(|d| d.get_temp::<Vec<(ViewportId, std::time::Instant)>>(key));
    let Some(asked) = asked.filter(|a| !a.is_empty()) else {
        return;
    };
    let now = std::time::Instant::now();
    let mut left = Vec::new();
    for (viewport, until) in asked {
        // The main window by its handle, the others by the title they have now (a progress
        // window's changes as it goes).
        let title = if viewport == ViewportId::ROOT {
            Some(crate::MAIN_TITLE.to_owned())
        } else {
            ctx.input(|i| i.raw.viewports.get(&viewport).and_then(|v| v.title.clone()))
        };
        let front = title.and_then(|t| crate::win32::bring_own_forward(&t));
        match front {
            Some(true) => {}
            Some(false) => tracing::info!(
                "a window asked to the front stays behind (Windows refused it): its button flashes"
            ),
            None if now < until => left.push((viewport, until)),
            None => tracing::info!("a window asked to the front didn't show in time"),
        }
    }
    if !left.is_empty() {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(key, left));
}

/// A click in the window this pass draws (the main window, a dialog, a progress window; never a
/// menu's, which leaves the keyboard with the window it opened from) while it hasn't the keyboard
/// gives it the keyboard: on X11 the window manager may have left the X input focus elsewhere
/// (unix::take_keyboard_on_click). Windows and macOS: the system gives a clicked window the
/// keyboard itself.
pub fn keyboard_to_click(ctx: &egui::Context) {
    #[cfg(target_os = "linux")]
    if ctx.input(|i| i.pointer.any_pressed() && !i.focused) {
        crate::unix::take_keyboard_on_click();
    }
    #[cfg(not(target_os = "linux"))]
    let _ = ctx;
}

/// A dialog's window ([`window`], [`question`]) by its id.
pub fn dialog_viewport(id: &str) -> ViewportId {
    ViewportId::from_hash_of(id)
}

/// Run a shut down / sleep command and say when it fails (hibernation off, a program
/// holding it up): it did nothing, silently.
#[cfg(not(target_os = "android"))]
fn run_or_tell(mut cmd: std::process::Command) {
    std::thread::spawn(move || match cmd.output() {
        Ok(out) if out.status.success() => {}
        Ok(out) => {
            let why = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            tell_turn_off_failed(if why.is_empty() {
                out.status.to_string()
            } else {
                why
            });
        }
        Err(e) => tell_turn_off_failed(e.to_string()),
    });
}

fn tell_turn_off_failed(why: String) {
    tell(
        // i18n: title of the message when shutting down / sleep / hibernate failed
        crate::i18n::mark("Turn off computer"),
        crate::i18n::fmt(
            crate::i18n::t("The computer could not be turned off: {error}"),
            &[("error", &why)],
        ),
    );
}

/// What became of a file dragged out of Download complete (#869) or the list (#1210), when the
/// drop target moved it (a copy or a link leaves it where it was: nothing to say).
#[derive(Clone, Debug, PartialEq, Eq)]
// Made by Windows' drag only (see drag_downloads_out).
#[cfg_attr(not(windows), allow(dead_code))]
pub enum DraggedOut {
    /// Moved there (the shell said where).
    Moved(PathBuf),
    /// Gone from its place, to somewhere MDM couldn't learn (a program that took it, the
    /// Recycle Bin).
    MovedAway,
}

/// Where downloads' files were dragged out from: the download's note says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum DraggedFrom {
    /// Download complete's grip (#869).
    Complete,
    /// The main window's list (#1210).
    List,
}

/// A download's file dragged out and moved.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Followed {
    pub id: u64,
    /// The path it was dragged from (the download follows only while it still points there).
    pub from: PathBuf,
    pub out: DraggedOut,
    pub dragged_from: DraggedFrom,
}

/// Files dragged out and moved, for the app to update their downloads.
static DRAGGED_OUT: Mutex<Vec<Followed>> = Mutex::new(Vec::new());

/// What [`DRAGGED_OUT`] was given since the last call (the app updates its downloads).
pub fn dragged_out() -> Vec<Followed> {
    std::mem::take(&mut *DRAGGED_OUT.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Drag downloads' files (download, its file) out of our window titled `title` (in the
/// interface language), as Explorer drags files: Download complete's grip and the list's rows
/// share it. The files are looked for beside the window, with the drag (#743): those not there
/// are left out. Where a move took each one comes back to the app (`dragged_out`), however late.
///
/// Windows: OLE's drag, which offers a move too ([`crate::win32::drag_files_out`]). Linux (X11
/// and XWayland: XDND) and macOS (AppKit's dragging session): the files' addresses
/// ([`file_urls`]) as a copy, so the download keeps its file and nothing is followed
/// ([`crate::unix::drag_files_out`]); MDM's own Wayland windows have none (winit gives no drag
/// source there, the function says why). Android has no drag of files between apps from a list:
/// Share is the way there.
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
pub fn drag_downloads_out(
    ctx: &egui::Context,
    title: &str,
    files: Vec<(u64, PathBuf)>,
    dragged_from: DraggedFrom,
) {
    // One file for downloads that share it, in the order given.
    let mut paths: Vec<PathBuf> = Vec::new();
    for (_, f) in &files {
        if !paths.contains(f) {
            paths.push(f.clone());
        }
    }
    #[cfg(not(windows))]
    {
        // A copy only: the window isn't looked for by its title, and nothing comes back.
        let _ = (title, dragged_from);
        crate::unix::drag_files_out(ctx, paths);
    }
    #[cfg(windows)]
    drag_downloads_out_ole(ctx, title, files, paths, dragged_from);
}

/// Windows' side of [`drag_downloads_out`]: OLE's drag, and the moves it tells followed.
#[cfg(windows)]
fn drag_downloads_out_ole(
    ctx: &egui::Context,
    title: &str,
    files: Vec<(u64, PathBuf)>,
    paths: Vec<PathBuf>,
    dragged_from: DraggedFrom,
) {
    let wake = ctx.clone();
    let followed = move |from: PathBuf, out: DraggedOut| {
        let mut told = DRAGGED_OUT.lock().unwrap_or_else(|e| e.into_inner());
        for (id, _) in files.iter().filter(|(_, f)| *f == from) {
            told.push(Followed {
                id: *id,
                from: from.clone(),
                out: out.clone(),
                dragged_from,
            });
        }
        wake.request_repaint();
    };
    if let Err(e) = crate::win32::drag_files_out(title, paths, followed) {
        tracing::warn!("drag out: {e}");
    }
}

/// The files of a drag out of MDM as file addresses (`file:///home/me/Downloads/a%20b.zip`), one
/// for each file, in the order given: what XDND's `text/uri-list` and AppKit's pasteboard carry
/// (Windows' drag carries the paths themselves). A path that can't be one (not absolute) is left
/// out.
#[cfg_attr(windows, allow(dead_code))]
pub fn file_urls(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .filter_map(|p| url::Url::from_file_path(p).ok())
        .map(String::from)
        .collect()
}

/// `text/uri-list` (RFC 2483) for [`file_urls`]: each address on its own line, ended by CR LF.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn uri_list(urls: &[String]) -> String {
    urls.iter().map(|u| format!("{u}\r\n")).collect()
}

/// Something that failed, to tell the user (the app shows it in its notice): from any window,
/// without a handle on the app.
static TOLD: std::sync::Mutex<Vec<(&'static str, String)>> = std::sync::Mutex::new(Vec::new());

pub struct Confirmation {
    title: &'static str,
    text: String,
    answer: tokio::sync::oneshot::Sender<bool>,
}
impl Confirmation {
    pub fn answer(self, yes: bool) {
        let _ = self.answer.send(yes);
    }
}
static QUESTIONS: Mutex<std::collections::VecDeque<Confirmation>> =
    Mutex::new(std::collections::VecDeque::new());

/// Ask from a worker without blocking the UI or treating a closed question as consent.
pub async fn confirm(title: &'static str, text: String) -> bool {
    let (answer, reply) = tokio::sync::oneshot::channel();
    QUESTIONS.lock().unwrap().push_back(Confirmation {
        title,
        text,
        answer,
    });
    reply.await.unwrap_or(false)
}
pub fn next_confirmation() -> Option<Confirmation> {
    QUESTIONS.lock().unwrap().pop_front()
}
pub fn show_confirmation(ctx: &egui::Context, ask: &Confirmation) -> Outcome<bool> {
    let id = "torrent-file-permission";
    let extra = grow_extra(ctx, id);
    question(
        ctx,
        id,
        ask.title,
        [540.0, 112.0 + extra],
        false,
        winui::BG(),
        |ui, o| {
            let lines = winui::paragraph(
                &ui.painter().clone(),
                o.x + 16.0,
                o.y + 20.0,
                &ask.text,
                winui::TEXT(),
                o.x + 524.0,
                13.0,
            );
            grow_to(ui.ctx(), id, lines, 4);
            let yes = winui::button(
                ui,
                r(o, 176.0, 77.0 + extra, 73.0, 21.0),
                "Yes",
                ButtonKind::Normal,
                false,
                None,
            )
            .clicked();
            let no = winui::button(
                ui,
                r(o, 268.0, 77.0 + extra, 73.0, 21.0),
                "No",
                ButtonKind::Default,
                false,
                None,
            )
            .clicked();
            if yes {
                Outcome::Done(true)
            } else if no || winui::escape_pressed(ui) || winui::enter_pressed(ui) {
                Outcome::Done(false)
            } else {
                Outcome::Open
            }
        },
    )
}

/// Tell the user `text` under the window title `title` (English, marked; the text translated).
pub fn tell(title: &'static str, text: String) {
    TOLD.lock().unwrap().push((title, text));
}

/// What [`tell`] was given since the last call (the app shows it).
pub fn told() -> Vec<(&'static str, String)> {
    std::mem::take(&mut *TOLD.lock().unwrap())
}

/// Open a downloaded file with its program, or say why not (moved or deleted since, no
/// program for it): on a thread of its own, as the file may be on a drive slow to answer
/// (#743). Returns at once.
pub fn open_file(path: &Path) {
    open_download(path, false);
}

/// [`open_file`] for a download: `moved_away`, its file was dragged out of Download complete to
/// a place MDM couldn't learn (#869), which is said when it isn't there.
pub fn open_download(path: &Path, moved_away: bool) {
    let path = path.to_owned();
    crate::launch::spawn("open file", move || {
        open_download_now(&path, moved_away);
    });
}

/// Open a file with the system default application. On Windows, uses Win32 ShellExecuteW
/// to respect user associations (such as 7-Zip for .zip archives) without explorer.exe failures (#811).
fn open_file_platform(path: &Path) -> Result<(), std::io::Error> {
    #[cfg(windows)]
    {
        crate::win32::open_file_shell(path)
    }
    // Linux and macOS: no folder to give. Their file managers start a file's program in no
    // folder of the file's either (macOS's LaunchServices starts every app in `/`; a Linux
    // desktop's in the launcher's own), and programs there don't write beside themselves.
    #[cfg(all(not(windows), not(target_os = "android")))]
    {
        open::that_detached(path)
    }
    // Android: the app set for the file's type, through an intent (the Android app's Platform).
    #[cfg(target_os = "android")]
    {
        crate::android::open_with_system("view", &path.to_string_lossy())
            .map_err(std::io::Error::other)
    }
}

/// [`open_download`] for the browser popup's list (#1496): on Windows, the window showing the
/// file is brought in front of the browser (`win32::open_file_in_front`); elsewhere as
/// [`open_download`].
pub fn open_download_in_front(path: &Path, moved_away: bool) {
    let path = path.to_owned();
    crate::launch::spawn("open file", move || {
        hand_over(&opens_as(&path), moved_away, |p| {
            #[cfg(windows)]
            let opened = crate::win32::open_file_in_front(p);
            #[cfg(not(windows))]
            let opened = open_file_platform(p);
            opened.map_err(|e| e.to_string())
        });
    });
}

/// [`open_download`], waited for: true when the file was handed to the system. For a thread
/// other than the window's (Download complete asks it through `launch::Asked`: whether it
/// failed decides whether the box stays open).
pub fn open_download_now(path: &Path, moved_away: bool) -> bool {
    hand_over(&opens_as(path), moved_away, |p| {
        open_file_platform(p).map_err(|e| e.to_string())
    })
}

/// What Open opens for the download saved at `path`: its file; or, for an archive MDM extracted
/// and then removed this session (#3391), the folder its files went to, while that folder is
/// still there (moved or deleted since, the download is told missing, as any other). Open in the
/// list, in Download complete and in the browser popup's list all ask it. Looks at the disk:
/// never on the window's thread.
fn opens_as(path: &Path) -> PathBuf {
    (!path.exists())
        .then(|| crate::extractq::extracted_to(path))
        .flatten()
        .filter(|folder| folder.is_dir())
        .unwrap_or_else(|| path.to_owned())
}

/// Why a download's file isn't where MDM saved it, when it was dragged out of Download complete
/// (#869) or the list (#1210) to a place MDM couldn't learn.
fn moved_away_text(path: &Path) -> String {
    let name = crate::i18n::isolate(&path.file_name().unwrap_or_default().to_string_lossy());
    crate::i18n::fmt(
        crate::i18n::t(
            "{file} was moved elsewhere by dragging it out of MDM, and MDM couldn't learn where. Look for it where you dropped it.",
        ),
        &[("file", &name)],
    )
}

/// That a download's file isn't where MDM saved it any more.
pub fn gone_text(path: &Path) -> String {
    let name = crate::i18n::isolate(&path.file_name().unwrap_or_default().to_string_lossy());
    crate::i18n::fmt(
        crate::i18n::t(
            "{file} is no longer where it was saved (moved or deleted). Redownload, in its right-click menu, gets it again.",
        ),
        &[("file", &name)],
    )
}

/// Hand the downloaded file `path` to `hand` (which opens it, or shows a chooser for it), or say
/// why not: moved or deleted since (`moved_away`: dragged out to a place MDM couldn't learn,
/// #869), or `hand`'s error. True when it was handed over. Waits for `hand`, so it runs on a
/// thread other than the window's.
/// The file no app could open, last (the phone's "Open" message offers Share and Open folder).
static OPEN_FAILED: Mutex<Option<PathBuf>> = Mutex::new(None);

fn hand_over(
    path: &Path,
    moved_away: bool,
    hand: impl FnOnce(&Path) -> Result<(), String>,
) -> bool {
    let name = crate::i18n::isolate(&path.file_name().unwrap_or_default().to_string_lossy());
    let failed = if !path.exists() && moved_away {
        moved_away_text(path)
    } else if !path.exists() {
        gone_text(path)
    } else if let Err(e) = hand(path) {
        // The phone's message offers Share and Open folder for it instead (minor 24).
        *OPEN_FAILED.lock().unwrap_or_else(|e| e.into_inner()) = Some(path.to_owned());
        crate::i18n::fmt(
            crate::i18n::t("{file} could not be opened: {error}"),
            &[("file", &name), ("error", &e)],
        )
    } else {
        return true;
    };
    // i18n: title of the message when a downloaded file can't be opened
    tell(crate::i18n::mark("Open"), failed);
    false
}

/// Show the file selected in the file manager (its folder, when the file is gone). Returns at
/// once: whether the file and its folder are there is looked at on a thread of its own, as a
/// sleeping hard disk, a USB drive or a network folder can take seconds to answer (#751: 8 s,
/// on the window's thread, froze it).
pub fn show_in_folder(path: &Path) {
    show_download_in_folder(path, false);
}

/// [`show_in_folder`] for a download: `moved_away`, its file was dragged out of Download
/// complete to a place MDM couldn't learn (#869): when it isn't there, that is said instead of
/// opening the folder it left.
pub fn show_download_in_folder(path: &Path, moved_away: bool) {
    let path = path.to_owned();
    crate::launch::spawn("show in folder", move || {
        if moved_away && !path.exists() {
            // i18n: title of the message when the folder of a downloaded file can't be shown
            tell(crate::i18n::mark("Open folder"), moved_away_text(&path));
            return;
        }
        show_in_folder_now(&path)
    });
}

/// [`show_in_folder`], on the thread it runs on.
fn show_in_folder_now(path: &Path) {
    // An off-screen copy (screenshots, tests) opens no file manager on the screens: Explorer's
    // `/select` below didn't go through `launch::open`, which keeps its hands off.
    if crate::hands_off() {
        tracing::info!(
            "show in folder (off-screen or a test, not opened): {}",
            path.display()
        );
        return;
    }
    #[cfg(windows)]
    crate::launch::folders::show_file(path, &crate::launch::folders::Windows);
    #[cfg(unix)]
    crate::unix::show_in_folder(path);
}

/// "Open with": the system's chooser of programs for the downloaded file `path`, or a message
/// saying why not (moved or deleted since). Returns at once: the chooser is shown, and waited
/// for, on a thread of its own, as is the look at the file (#743, #751).
/// `moved_away`: see [`open_download`].
pub fn open_download_with(path: &Path, moved_away: bool) {
    let path = path.to_owned();
    crate::launch::spawn("open with", move || {
        hand_over(&path, moved_away, |p| {
            // Windows' own "How do you want to open this file?", as Explorer shows it (#720).
            #[cfg(windows)]
            {
                crate::win32::open_with_dialog(p).map_err(|hr| {
                    tracing::warn!("open with: SHOpenWithDialog failed, {hr:#010x}");
                    std::io::Error::from_raw_os_error(hr).to_string()
                })
            }
            // Linux and macOS have no chooser MDM can call for a file: the desktop's opener
            // (xdg-open, which goes through the desktop portal in a sandbox, or macOS's `open`)
            // opens it with the program set for its type, which the user changes there.
            #[cfg(all(not(windows), not(target_os = "android")))]
            {
                open::that_detached(p).map_err(|e| e.to_string())
            }
            // Android's own chooser of apps for the file.
            #[cfg(target_os = "android")]
            {
                crate::android::open_with_system("chooser", &p.to_string_lossy())
            }
        });
    });
}

/// A finished download's file to Android's share sheet (another app, a message, nearby
/// devices). Android only: the desktop's systems have no share sheet MDM calls this way, and the
/// menu offers it only there.
pub fn share_download(path: &Path, moved_away: bool) {
    let path = path.to_owned();
    crate::launch::spawn("share", move || {
        hand_over(&path, moved_away, |p| {
            #[cfg(target_os = "android")]
            {
                crate::android::open_with_system("share", &p.to_string_lossy())
            }
            #[cfg(not(target_os = "android"))]
            {
                let _ = p;
                Ok(())
            }
        });
    });
}

/// [`Duplicate`]'s answer "Add the duplicate with a numbered file name" (as Options numbers it).
pub const DUPLICATE_NUMBERED: usize = 1;
/// [`Duplicate`]'s answer "Add the duplicate and overwrite the existing file".
pub const DUPLICATE_OVERWRITE: usize = 2;

/// "Preview": open the unfinished download of `file` — its part file — with the program that
/// opens `file`'s type (a video player for an .mkv), as qBittorrent's Preview does. Returns at once.
/// `link`: the preview link's name is Preview's to use for this download (free, or made by it
/// before: `Item::preview_made`); else the part file opens as it is.
pub fn preview_download(file: &Path, link: bool) {
    preview_part(mdm_engine::naming::part_path(file), file, link);
}

/// "Preview" of a video whose stream comes in pieces (#2541): `part`, its pieces joined so far
/// from the start, opened as [`preview_download`] opens a part file, as `file` (the video's
/// name with the extension of what the pieces hold: `.ts` for MPEG-TS).
pub fn preview_stream(part: &Path, file: &Path, link: bool) {
    preview_part(part.to_owned(), file, link);
}

/// Why Preview has nothing to play of running video `file` (#2541), said in a message.
pub fn cannot_preview_video(file: &str, why: &mdm_tools::video::NoPreview) {
    use mdm_tools::streams::Helper;
    use mdm_tools::video::NoPreview;
    let name = crate::i18n::isolate(file);
    let reason = match why {
        NoPreview::NotYet => crate::i18n::fmt(
            crate::i18n::t("{file} isn't there: nothing of it is on the disk yet."),
            &[("file", &name)],
        ),
        NoPreview::Helper(Helper::Live) => crate::i18n::fmt(
            // i18n: Preview of a live stream being recorded: the video tool records it, and its file can't be opened before the recording ends
            crate::i18n::t(
                "{file} is a live stream being recorded: it can be played once the recording ends.",
            ),
            &[("file", &name)],
        ),
        NoPreview::Helper(_) => crate::i18n::fmt(
            // i18n: Preview of a video the video tool (yt-dlp) downloads by itself (a protected stream, another protocol): its file can't be opened before it ends
            crate::i18n::t(
                "{file} is downloaded by the video tool itself: it can be played once it is done.",
            ),
            &[("file", &name)],
        ),
        NoPreview::OneFile => crate::i18n::fmt(
            // i18n: Preview of a video that comes as one file rather than in pieces (HLS, DASH): only a stream in pieces is put together from its start as it downloads
            crate::i18n::t(
                "{file} can't be played while it downloads: only a video that comes in pieces (HLS or DASH) is put together from its start as it comes.",
            ),
            &[("file", &name)],
        ),
        NoPreview::Unknown => crate::i18n::fmt(
            // i18n: Preview of a video whose pieces are of a kind no player opens before they are made into a file
            crate::i18n::t(
                "{file} can't be played while it downloads: its pieces are of a kind players don't open before they are made into a file.",
            ),
            &[("file", &name)],
        ),
        NoPreview::Finishing => crate::i18n::fmt(
            // i18n: Preview of a video whose every byte is in, while its file is being made (joined, remade)
            crate::i18n::t("{file} is being finished: it can be played once it is done."),
            &[("file", &name)],
        ),
    };
    crate::launch::spawn("preview", move || {
        tell(crate::i18n::mark("Preview"), reason);
    });
}

/// [`preview_download`] of `part`, opened as `file`.
fn preview_part(part: PathBuf, file: &Path, link: bool) {
    // Only a video or a sound file is ever opened unfinished (#1682), whatever asked.
    if !previewable_name(file) {
        return;
    }
    let ext = file
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let file = file.to_owned();
    crate::launch::spawn("preview", move || {
        let name = crate::i18n::isolate(&part.file_name().unwrap_or_default().to_string_lossy());
        let failed = if !part.exists() {
            crate::i18n::fmt(
                // i18n: Preview of a download with no data on the disk yet (or already finished)
                crate::i18n::t("{file} isn't there: nothing of it is on the disk yet."),
                &[("file", &name)],
            )
        } else if let Some(link) = link.then(|| preview_link(&part, &file)).flatten() {
            // An off-screen test run makes the link but starts no player (one would show, and
            // play, on the screens of whoever runs it): its log says what would have opened.
            if crate::offscreen() {
                tracing::info!("preview: off-screen, not opening {}", link.display());
                return;
            }
            // The player shows the file's own name, and finds the program by its extension.
            match open_file_platform(&link) {
                Ok(()) => return,
                Err(e) => crate::i18n::fmt(
                    crate::i18n::t("{file} could not be opened: {error}"),
                    &[("file", &name), ("error", &e.to_string())],
                ),
            }
        } else {
            // Windows asks for the program of the file's own type (a video player), never one
            // chosen by what is in the file.
            #[cfg(windows)]
            match crate::win32::open_file_as(&part, &ext) {
                Ok(()) => return,
                Err(e) => crate::i18n::fmt(
                    crate::i18n::t("{file} could not be opened: {error}"),
                    &[("file", &name), ("error", &e.to_string())],
                ),
            }
            // Linux and macOS: no program can be asked for by type, and the desktop's opener
            // would choose one by what is in the unfinished file, so without the link (a drive
            // with no hard links: FAT32, exFAT) there is no Preview.
            #[cfg(not(windows))]
            {
                let _ = &ext;
                crate::i18n::fmt(
                    // i18n: Preview of an unfinished download on a drive (FAT32, exFAT) where it can't be opened under its own name
                    crate::i18n::t("{file} can't be previewed on this drive."),
                    &[("file", &name)],
                )
            }
        };
        // i18n: title of the message when an unfinished download can't be previewed
        tell(crate::i18n::mark("Preview"), failed);
    });
}

/// "Preview" of a torrent: its video or sound file (`torrents::preview_file`, from the
/// torrent's own list) opens with its program. Returns at once.
pub fn preview_torrent(file: PathBuf) {
    if !previewable_name(&file) {
        return;
    }
    crate::launch::spawn("preview", move || {
        open_download_now(&file, false);
    });
}

/// Whether `file`'s own name is a video's or a sound file's (#1682).
fn previewable_name(file: &Path) -> bool {
    file.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(crate::model::Category::playable)
}

/// A second name for the part file, the finished file's own (`<folder>\.mdm-preview\<name>`): the
/// same data, growing with it, that a player shows by its real name. None where the drive has no
/// hard links (FAT32, exFAT) or the name is taken by a link a player still holds. Only made at
/// a name Preview may use ([`preview_download`]); the app removes it, by its name, as the
/// download ends or goes ([`clear_preview_leftover`]), and at start-up.
fn preview_link(part: &Path, file: &Path) -> Option<PathBuf> {
    let link = preview_link_of(file)?;
    std::fs::create_dir_all(link.parent()?).ok()?;
    // This download's own link from an earlier Preview.
    let _ = std::fs::remove_file(&link);
    std::fs::hard_link(part, &link).ok()?;
    Some(link)
}

/// The hidden folder of Preview's links, beside the downloads.
const PREVIEW_DIR: &str = ".mdm-preview";

/// The preview link made for `file`: `<folder>\.mdm-preview\<name>`.
pub fn preview_link_of(file: &Path) -> Option<PathBuf> {
    Some(file.parent()?.join(PREVIEW_DIR).join(file.file_name()?))
}

/// Remove `file`, a preview's leftover (its link, or a part file a player kept from being
/// renamed), and the preview folder once it is empty (only an empty one goes). True while it
/// is still there: a program holds it open (Windows), and it is tried again later. Only a name
/// Preview makes is ever removed (a file in a `.mdm-preview` folder, or a `.mdm.part`), whatever
/// the list says.
pub fn clear_preview_leftover(file: &Path) -> bool {
    let preview_dir = file
        .parent()
        .filter(|d| d.file_name().is_some_and(|n| n == PREVIEW_DIR));
    let part = file
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(".mdm.part"));
    if preview_dir.is_none() && !part {
        return false;
    }
    let held = std::fs::remove_file(file).is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound);
    if let Some(dir) = preview_dir {
        let _ = std::fs::remove_dir(dir);
    }
    held
}

/// "Duplicate download link": the address is already in the list (Options → Downloads → "If a
/// duplicate download link is added: Show a dialog and ask what to do"). `Done` with the
/// choice, numbered as Options lists them (1 numbered name, 2 overwrite, 3 open or resume).
///
/// The same question about a file (#1447, [`Self::file`]): the name typed in Download File
/// Info's Save As is a file already there. Numbered name or overwrite (the file is replaced as
/// the download completes, never before); Cancel goes back to the dialog.
pub struct Duplicate {
    name: String,
    choice: usize,
    /// About a file on the disk (its path in `name`), not an address in the list.
    file: bool,
    /// The Download File Info that asks about its file, when several are open (#1741).
    nth: Nth,
}

impl Duplicate {
    pub fn new(name: String) -> Self {
        Duplicate {
            name,
            choice: DUPLICATE_NUMBERED,
            file: false,
            nth: Nth::FIRST,
        }
    }

    /// The question about the file at `path`, which the name typed in Save As names.
    pub fn file(path: &Path) -> Self {
        Duplicate {
            name: display_path(path),
            choice: DUPLICATE_NUMBERED,
            file: true,
            nth: Nth::FIRST,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<usize> {
        if crate::app::phone::active(ctx) {
            return self.phone(ctx);
        }
        // A file has two answers (an address's third, open or resume the one in the list, has
        // no download to open): the window is a row shorter.
        let (id, title, said, answers) = if self.file {
            (
                "duplicate-file",
                // i18n: window title: the question asked when the name typed in Download File Info's Save As is a file already there
                crate::i18n::mark("File already exists"),
                // i18n: the question about a name typed in Save As, above the file's path; the choices are the duplicate question's (numbered name, overwrite)
                crate::i18n::mark("A file with this name is already there:"),
                2,
            )
        } else {
            (
                "duplicate",
                // i18n: window title: the question asked when an address added is already in the list of downloads
                crate::i18n::mark("Duplicate download link"),
                crate::i18n::mark("This address is already in the list of downloads:"),
                3,
            )
        };
        let short = 20.0 * (3 - answers) as f32;
        question_nth(
            ctx,
            id,
            title,
            [460.0, 156.0 - short],
            false,
            winui::LIGHT_BG(),
            self.nth,
            |ui, o| {
                let p = ui.painter().clone();
                let ink = winui::LIGHT_TEXT();
                winui::text(&p, o.x + 11.0, o.y + 21.0, crate::i18n::t(said), ink);
                let name = if self.file {
                    crate::i18n::ltr(&self.name)
                } else {
                    crate::i18n::isolate(&self.name)
                };
                let (rect, cut) =
                    winui::text_fit(&p, o.x + 11.0, o.y + 39.0, &name, ink, o.x + 449.0);
                if cut {
                    winui::full_on_hover(ui, rect, "duplicate-name", &self.name);
                }
                let mut group = Vec::new();
                for (k, label) in crate::options::DUPLICATE
                    .iter()
                    .enumerate()
                    .skip(1)
                    .take(answers)
                {
                    let y = 52.0 + 20.0 * (k - 1) as f32;
                    let resp =
                        winui::radio_light(ui, o + vec2(14.0, y), self.choice == k, label, true);
                    if resp.clicked() {
                        self.choice = k;
                    }
                    group.push(resp);
                }
                if let Some(j) = winui::radio_keys(ui, &group) {
                    self.choice = j + 1;
                }
                let ok = winui::button_light(
                    ui,
                    r(o, 295.0, 124.0 - short, 73.0, 21.0),
                    "OK",
                    ButtonKind::Default,
                    false,
                )
                .clicked();
                let cancel = winui::button_light(
                    ui,
                    r(o, 376.0, 124.0 - short, 73.0, 21.0),
                    "Cancel",
                    ButtonKind::Normal,
                    false,
                )
                .clicked();
                if cancel || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if ok || winui::enter_pressed(ui) {
                    Outcome::Done(self.choice)
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// The queue selection panel (Options → Downloads → "Show queue selection panel on pressing
/// Download Later" / "on closing batch download dialogs"): which queue the downloads join, and
/// whether it starts now. `Done((queue, start))`; Cancel leaves them in the list, in no queue.
pub struct QueuePick {
    queues: QueueChoices,
    chosen: usize,
    start: bool,
}

/// The queues a download can go to, as every queue picker lists them (#2678: the queue
/// selection panel and Link grabber's Queue row share it): each one's name and the Scheduler's
/// icon for it (#2008).
#[derive(Clone, Default)]
pub struct QueueChoices {
    names: Vec<String>,
    marks: Vec<crate::queue::QueueMark>,
    icons: Vec<winui::ItemIcon>,
}

impl QueueChoices {
    /// The queues: each one's name, and whether it is a synchronization queue.
    pub fn new(queues: Vec<(String, bool)>) -> Self {
        let marks = crate::queue::marks(queues.iter().map(|(_, sync)| *sync));
        let icons = marks
            .iter()
            .map(|m| winui::ItemIcon::Shell(crate::chrome::IconKey::Queue(*m)))
            .collect();
        QueueChoices {
            marks,
            names: queues.into_iter().map(|(name, _)| name).collect(),
            icons,
        }
    }

    /// How many queues there are.
    pub fn count(&self) -> usize {
        self.names.len()
    }

    pub fn name(&self, k: usize) -> Option<&str> {
        self.names.get(k).map(String::as_str)
    }

    /// The drop-down of the queues in `rc`, `chosen` on its face: the one picked this frame.
    pub fn combo(
        &self,
        ui: &mut egui::Ui,
        rc: egui::Rect,
        chosen: usize,
        id: &str,
    ) -> Option<usize> {
        let names: Vec<&str> = self.names.iter().map(String::as_str).collect();
        let chosen = chosen.min(names.len().saturating_sub(1));
        winui::combo_light_icons(ui, rc, &names, &self.icons, chosen, true, id)
    }
}

impl QueuePick {
    /// `queues` to choose from, `chosen` offered first.
    pub fn new(queues: QueueChoices, chosen: usize) -> Self {
        QueuePick {
            queues,
            chosen,
            start: false,
        }
    }

    /// The queue on offer now (the tests read it).
    #[cfg(test)]
    pub fn chosen(&self) -> usize {
        self.chosen
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<(usize, bool)> {
        // A phone: a sheet of the queues as choices, Start the queue now, Add to queue.
        if crate::app::phone::active(ctx) {
            return self.phone(ctx);
        }
        window(
            ctx,
            "queue-pick",
            "Download later",
            [
                340.0,
                110.0 + crate::app::phone::phone_buttons_extra(ctx, 1),
            ],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                winui::text_right(
                    &p,
                    o.x + 92.0,
                    o.y + 25.0,
                    crate::i18n::t("Add to queue:"),
                    winui::LIGHT_TEXT(),
                );
                if let Some(i) = self.queues.combo(
                    ui,
                    r(o, 100.0, 12.0, 228.0, 21.0),
                    self.chosen,
                    "queue-pick",
                ) {
                    self.chosen = i;
                }
                winui::checkbox_light(
                    ui,
                    o + vec2(100.0, 44.0),
                    &mut self.start,
                    "Start the queue now",
                    true,
                );
                // A phone: the two big across the page.
                let (ok_at, cancel_at) = crate::app::phone::pair_or(
                    ui.ctx(),
                    o,
                    78.0,
                    340.0,
                    r(o, 174.0, 78.0, 73.0, 21.0),
                    r(o, 255.0, 78.0, 73.0, 21.0),
                );
                let ok = winui::button_light(ui, ok_at, "OK", ButtonKind::Default, false).clicked();
                let cancel =
                    winui::button_light(ui, cancel_at, "Cancel", ButtonKind::Normal, false)
                        .clicked();
                if cancel || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if ok || winui::enter_pressed(ui) {
                    Outcome::Done((self.chosen, self.start))
                } else {
                    Outcome::Open
                }
            },
        )
    }

    /// [`QueuePick::show`] on a phone: phonekit's sheet.
    fn phone(&mut self, ctx: &egui::Context) -> Outcome<(usize, bool)> {
        use crate::phonekit::{self as kit, Row, Trailing};
        let names = self.queues.names.clone();
        let marks = self.queues.marks.clone();
        let (chosen, start) = (self.chosen, self.start);
        let mut pick = None;
        let mut flip = false;
        let (_, go, dismissed) = kit::sheet_with_footer(
            ctx,
            egui::Id::unique("phone-queue-pick"),
            Some(crate::i18n::t("Download later")),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                kit::section_header(
                    ui,
                    crate::i18n::t("Add to queue:").trim_end_matches([':', '：', ' ']),
                );
                for (k, name) in names.iter().enumerate() {
                    let shown = crate::i18n::t(name);
                    let (uri, bytes) = crate::icons::queue_svg(marks[k]);
                    let r = Row::new(shown)
                        .picture(uri, bytes)
                        .trailing(Trailing::Radio(k == chosen));
                    if kit::row(ui, egui::Id::unique(("phone-queue-pick-row", k)), &r).clicked() {
                        pick = Some(k);
                    }
                }
                let r = Row::new(crate::i18n::t("Start the queue now"))
                    .trailing(Trailing::Switch(start));
                if kit::row(ui, egui::Id::unique("phone-queue-pick-start"), &r).clicked() {
                    flip = true;
                }
            },
            16.0 + 48.0 + 8.0,
            |ui, r| {
                let b = egui::Rect::from_min_max(
                    egui::pos2(r.min.x + 24.0, r.min.y + 12.0),
                    egui::pos2(r.max.x - 24.0, r.min.y + 12.0 + 48.0),
                );
                kit::button(
                    ui,
                    b,
                    egui::Id::unique("phone-queue-pick-go"),
                    // i18n: the phone's Download later sheet: add the downloads to the queue chosen
                    crate::i18n::t("Add to queue"),
                    kit::Style::Primary,
                    true,
                    false,
                )
                .clicked()
            },
        );
        if let Some(k) = pick {
            kit::haptic();
            self.chosen = k;
        }
        if flip {
            kit::haptic();
            self.start = !self.start;
        }
        if go {
            Outcome::Done((self.chosen, self.start))
        } else if dismissed {
            Outcome::Closed
        } else {
            Outcome::Open
        }
    }
}

/// A question with Yes / No (deleting a queue…). `Done` on Yes.
pub struct Confirm {
    title: &'static str,
    text: String,
}

impl Confirm {
    pub fn new(title: &'static str, text: String) -> Self {
        Confirm { title, text }
    }

    /// The question asked (the tests read it).
    #[cfg(test)]
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        // A phone: phonekit's question (Back cancels it), not a desktop window.
        if crate::app::phone::active(ctx) {
            let mut d = crate::phonekit::Dialog::confirm(
                &crate::i18n::t(self.title).replace('&', ""),
                &self.text,
                crate::i18n::t("Yes"),
                false,
            );
            return match crate::phonekit::dialog(
                ctx,
                egui::Id::unique(("phone-confirm", self.title)),
                &mut d,
            ) {
                crate::phonekit::DialogOut::Confirmed => Outcome::Done(()),
                crate::phonekit::DialogOut::Cancelled => Outcome::Closed,
                _ => Outcome::Open,
            };
        }
        let text = self.text.clone();
        let key = format!("confirm-{}", self.title);
        let extra = grow_extra(ctx, &key);
        question(
            ctx,
            &key,
            self.title,
            [
                400.0,
                96.0 + extra + crate::app::phone::phone_buttons_extra(ctx, 1),
            ],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let lines = winui::paragraph(
                    &p,
                    o.x + 11.0,
                    o.y + 22.0,
                    &text,
                    winui::TEXT(),
                    o.x + 389.0,
                    13.0,
                );
                grow_to(ui.ctx(), &key, lines, 3);
                let o = o + vec2(0.0, extra);
                // A phone: the two big across the page.
                let (yes_at, no_at) = crate::app::phone::pair_or(
                    ui.ctx(),
                    o,
                    64.0,
                    400.0,
                    r(o, 234.0, 64.0, 73.0, 21.0),
                    r(o, 316.0, 64.0, 73.0, 21.0),
                );
                let yes =
                    winui::button(ui, yes_at, "Yes", ButtonKind::Default, false, None).clicked();
                let no = winui::button(ui, no_at, "No", ButtonKind::Normal, false, None).clicked();
                if no || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if yes || winui::enter_pressed(ui) {
                    Outcome::Done(())
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// A YouTube link that names a video and the playlist it was opened from (#2737,
/// `pages::video_in_playlist`), asked before anything is looked up: this video, or the whole
/// playlist. `Done(false)` for the video (Enter), `Done(true)` for the playlist; `Closed`
/// (Escape, the window's X, Back on a phone) adds nothing. The caller keeps what it asks about.
pub struct VideoOrPlaylist {
    /// The link as it was given: "This video" looks it up as it is, as before the question.
    pub page: String,
    /// The playlist's own page, looked up for "The whole playlist".
    pub playlist: String,
    /// The link came with these (a phone's Share).
    pub context: mdm_ipc::Command,
}

/// [`VideoOrPlaylist`]'s client width.
const VIDEO_OR_LIST_W: f32 = 400.0;

impl VideoOrPlaylist {
    pub fn new(
        page: &str,
        found: mdm_tools::pages::VideoInPlaylist,
        context: mdm_ipc::Command,
    ) -> Self {
        VideoOrPlaylist {
            page: page.to_owned(),
            playlist: found.playlist,
            context,
        }
    }

    /// The question, translated.
    pub fn text(&self) -> &'static str {
        crate::i18n::t(
            // i18n: asked when a pasted YouTube link names a video and the playlist it was opened from: download the one video or every video of the playlist
            "This link opens a video in a playlist. Download only this video, or every video of the playlist?",
        )
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<bool> {
        // i18n: title of the question asked when a pasted YouTube link names a video and its playlist
        let title = crate::i18n::mark("Video in a playlist");
        // i18n: button: download only the video the pasted link opens, not its playlist
        let one = crate::i18n::mark("This video");
        // i18n: button: download every video of the playlist the pasted link names
        let whole = crate::i18n::mark("The whole playlist");
        // A phone: phonekit's choice (a tap chooses, Back cancels), not a desktop window.
        if crate::app::phone::active(ctx) {
            let mut d = crate::phonekit::Dialog::choice(
                self.text(),
                vec![
                    crate::i18n::t(one).to_owned(),
                    crate::i18n::t(whole).to_owned(),
                ],
                None,
            );
            return match crate::phonekit::dialog(
                ctx,
                egui::Id::unique("phone-video-or-playlist"),
                &mut d,
            ) {
                crate::phonekit::DialogOut::Chose(k) => Outcome::Done(k == 1),
                crate::phonekit::DialogOut::Cancelled => Outcome::Closed,
                _ => Outcome::Open,
            };
        }
        let text = self.text();
        let key = "video-or-playlist";
        let extra = grow_extra(ctx, key);
        question(
            ctx,
            key,
            title,
            [VIDEO_OR_LIST_W, 96.0 + extra],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let right = VIDEO_OR_LIST_W - 11.0;
                let lines = winui::readable_paragraph(
                    ui,
                    &p,
                    o.x + 11.0,
                    o.y + 22.0,
                    text,
                    winui::TEXT(),
                    o.x + right,
                    13.0,
                    (key, "text"),
                );
                grow_to(ui.ctx(), key, lines, 3);
                // Right-aligned, each as wide as its label; on two lines only where a language
                // needs more room than the window has.
                let need =
                    winui::button_width(&p, one, 73.0) + winui::button_width(&p, whole, 73.0) + 8.0;
                let row =
                    winui::fit_button_row(&p, &[one, whole], (right - need).max(11.0), right, 8.0);
                let top = 85.0 + extra - row.height;
                let at = |i: usize| r(o, row.places[i].0, top, row.places[i].1, row.height);
                let video =
                    winui::button_shown(ui, at(0), &row.labels[0], ButtonKind::Default).clicked();
                let list =
                    winui::button_shown(ui, at(1), &row.labels[1], ButtonKind::Normal).clicked();
                if winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if list {
                    Outcome::Done(true)
                } else if video || winui::enter_pressed(ui) {
                    Outcome::Done(false)
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// A question a novice answers once, knowing what each answer does (#2577's "Keep sharing?"):
/// a headline, what it means in a short paragraph and a few plain points, and two big buttons
/// that say what they do, the recommended one first. `Done(true)` on Yes, `Done(false)` on No,
/// `Closed` when it is closed unanswered (Escape, the window's X, Back on a phone): the caller
/// takes that as no for now and asks again another time. On a phone: a sheet, its two buttons
/// across its foot.
pub struct Choice {
    /// The window's id and title (English, marked: translated where shown).
    pub id: &'static str,
    pub title: &'static str,
    /// The headline, the paragraph under it and its points, translated.
    pub heading: String,
    pub body: String,
    pub points: Vec<String>,
    /// The buttons' labels (English, marked: `winui::button` translates them).
    pub yes: &'static str,
    pub no: &'static str,
    /// Clicked or activated once: it no longer stays above other programs' windows. It comes
    /// up as a notice (above them, never taking the keyboard from the one being typed in), as
    /// Download complete: nothing waits on the answer but the torrent.
    pub seen: bool,
}

/// [`Choice`]'s client width.
const CHOICE_W: f32 = 470.0;
/// [`Choice`]'s client height before its texts are measured (the window grows to them).
const CHOICE_H: f32 = 236.0;

impl Choice {
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<bool> {
        if crate::app::phone::active(ctx) {
            return self.phone(ctx);
        }
        let key = format!("choice-{}", self.id);
        let extra = grow_extra(ctx, &key);
        self.seen |= notice_seen(ctx, self.id);
        notice(
            ctx,
            self.id,
            self.title,
            [CHOICE_W, CHOICE_H + extra],
            false,
            winui::BG(),
            !self.seen,
            false,
            |ui, o| {
                let p = ui.painter().clone();
                let right = o.x + CHOICE_W - 20.0;
                // The headline, bold and larger, wrapped.
                let mut y = 34.0;
                let heads = winui::wrap_lines_font(
                    &p,
                    winui::tahoma_title(),
                    &self.heading,
                    right - (o.x + 20.0),
                );
                for line in &heads {
                    winui::text_font(
                        &p,
                        winui::tahoma_title(),
                        o.x + 20.0,
                        o.y + y,
                        line,
                        winui::TEXT(),
                    );
                    y += 22.0;
                }
                winui::readable(
                    ui,
                    r(o, 20.0, 14.0, CHOICE_W - 40.0, y - 14.0),
                    (self.id, "heading"),
                    &self.heading,
                );
                y += 4.0;
                let n = winui::readable_paragraph(
                    ui,
                    &p,
                    o.x + 20.0,
                    o.y + y,
                    &self.body,
                    winui::TEXT(),
                    right,
                    16.0,
                    (self.id, "body"),
                );
                y += 16.0 * n as f32 + 8.0;
                for (k, point) in self.points.iter().enumerate() {
                    winui::separator_dot(&p, o.x + 25.0, o.y + y, winui::TEXT());
                    let n = winui::readable_paragraph(
                        ui,
                        &p,
                        o.x + 36.0,
                        o.y + y,
                        point,
                        winui::TEXT(),
                        right,
                        16.0,
                        (self.id, "point", k),
                    );
                    y += 16.0 * n as f32 + 4.0;
                }
                // The buttons under the texts, two big ones across the window.
                let top = (y + 10.0).max(CHOICE_H - 52.0 + extra.min(0.0));
                grow_px(ui.ctx(), &key, top - (CHOICE_H - 52.0));
                let bw = (CHOICE_W - 40.0 - 12.0) / 2.0;
                let yes = winui::button(
                    ui,
                    r(o, 20.0, top, bw, 32.0),
                    self.yes,
                    ButtonKind::Accent,
                    false,
                    None,
                )
                .clicked();
                let no = winui::button(
                    ui,
                    r(o, 20.0 + bw + 12.0, top, bw, 32.0),
                    self.no,
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                if yes {
                    Outcome::Done(true)
                } else if no {
                    Outcome::Done(false)
                } else if winui::escape_pressed(ui) {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        )
    }

    /// On a phone: a sheet with the headline, the paragraph and its points, and the two
    /// answers as full-width buttons at its foot; Back or a tap above it closes it unanswered.
    fn phone(&mut self, ctx: &egui::Context) -> Outcome<bool> {
        use crate::phonekit as kit;
        let id = egui::Id::unique(("choice-phone", self.id));
        let (yes_label, no_label) = (crate::i18n::t(self.yes), crate::i18n::t(self.no));
        let ((), (yes, no), closed) = kit::sheet_with_footer(
            ctx,
            id,
            Some(&self.heading),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let t = kit::tones();
                let w = ui.available_width();
                let room = w - 2.0 * kit::dp::MARGIN;
                let mut texts = vec![(self.body.clone(), 8.0)];
                texts.extend(self.points.iter().map(|p| (format!("\u{2022}  {p}"), 4.0)));
                for (text, gap) in texts {
                    let g = kit::layout(
                        ui,
                        &text,
                        kit::Type::BodyMedium.font(),
                        t.on_surface_variant,
                        room,
                        0,
                    );
                    let (r, _) = ui.allocate_exact_size(
                        egui::vec2(w, g.size().y + 2.0 * gap),
                        egui::Sense::hover(),
                    );
                    kit::draw_from_start(ui, g, kit::start_x(r, kit::dp::MARGIN), r.min.y + gap);
                }
            },
            16.0 + 48.0 + 12.0 + 48.0 + 16.0,
            |ui, foot| {
                let b = |k: f32| {
                    egui::Rect::from_min_size(
                        foot.min + egui::vec2(kit::dp::MARGIN, 16.0 + k * 60.0),
                        egui::vec2(foot.width() - 2.0 * kit::dp::MARGIN, 48.0),
                    )
                };
                let yes = kit::button(
                    ui,
                    b(0.0),
                    id.with("yes"),
                    yes_label,
                    kit::Style::Primary,
                    true,
                    false,
                )
                .clicked();
                let no = kit::button(
                    ui,
                    b(1.0),
                    id.with("no"),
                    no_label,
                    kit::Style::Outlined,
                    true,
                    false,
                )
                .clicked();
                (yes, no)
            },
        );
        if yes || no {
            kit::haptic();
            return Outcome::Done(yes);
        }
        if closed {
            return Outcome::Closed;
        }
        Outcome::Open
    }
}

impl DeleteCategory {
    /// On a phone: a sheet with the question, its two choices as radio rows (moving the
    /// downloads to General chosen to begin with) and Delete in the error colour's place at its
    /// bottom; Back or a tap above it cancels.
    fn phone(&mut self, ctx: &egui::Context, text: &str) -> Outcome<bool> {
        use crate::phonekit::{self as kit, Row, Trailing};
        let to_general = crate::i18n::t("Move its downloads to General");
        let off_list =
            crate::i18n::t("Remove its downloads from the list (running ones move to General)");
        let remove = self.remove;
        let (picked, delete, closed) = kit::sheet_with_footer(
            ctx,
            egui::Id::unique("delete-category-phone"),
            Some(crate::i18n::t("Delete category")),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let t = kit::tones();
                let w = ui.available_width();
                let g = kit::layout(
                    ui,
                    text,
                    kit::Type::BodyMedium.font(),
                    t.on_surface_variant,
                    w - 2.0 * kit::dp::MARGIN,
                    0,
                );
                let (r, _) =
                    ui.allocate_exact_size(egui::vec2(w, g.size().y + 16.0), egui::Sense::hover());
                kit::draw_from_start(ui, g, kit::start_x(r, kit::dp::MARGIN), r.min.y + 8.0);
                let mut picked = None;
                for (k, label) in [to_general, off_list].into_iter().enumerate() {
                    let row = Row::new(label).trailing(Trailing::Radio(remove == (k == 1)));
                    if kit::row(ui, egui::Id::unique(("delete-category-choice", k)), &row).clicked()
                    {
                        picked = Some(k == 1);
                    }
                }
                picked
            },
            16.0 + 48.0 + 16.0,
            |ui, foot| {
                let b = egui::Rect::from_min_size(
                    foot.min + egui::vec2(kit::dp::MARGIN, 16.0),
                    egui::vec2(foot.width() - 2.0 * kit::dp::MARGIN, 48.0),
                );
                kit::button(
                    ui,
                    b,
                    egui::Id::unique("delete-category-go"),
                    crate::i18n::t("Delete"),
                    kit::Style::Danger,
                    true,
                    false,
                )
                .clicked()
            },
        );
        if let Some(r) = picked {
            self.remove = r;
        }
        if closed {
            return Outcome::Closed;
        }
        if delete {
            kit::haptic();
            return Outcome::Done(self.remove);
        }
        Outcome::Open
    }
}

/// Delete category (#93): what happens to its downloads is asked each time. Moving them to
/// General is the default; or they leave the list (a running one can't, so it moves). Files on
/// disk stay either way.
pub struct DeleteCategory {
    pub category: crate::model::Category,
    /// Remove its downloads from the list (else: move them to General).
    remove: bool,
}

impl DeleteCategory {
    pub fn new(category: crate::model::Category) -> Self {
        DeleteCategory {
            category,
            remove: false,
        }
    }

    /// Opened with the second choice made (`/show category-remove:<name>`, the checks').
    pub fn removing(mut self) -> Self {
        self.remove = true;
        self
    }

    /// Done(remove): Delete was pressed; `remove` is the second choice.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<bool> {
        let key = "delete-category";
        let extra = grow_extra(ctx, key);
        let text = crate::i18n::fmt(
            crate::i18n::t("Delete the category \"{category}\"? Its files stay where they are."),
            &[("category", &crate::i18n::isolate(&self.category.shown()))],
        );
        if crate::app::phone::active(ctx) {
            return self.phone(ctx, &text);
        }
        question(
            ctx,
            key,
            "Delete category",
            [
                500.0,
                150.0 + extra + crate::app::phone::phone_buttons_extra(ctx, 1),
            ],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let lines = winui::paragraph(
                    &p,
                    o.x + 11.0,
                    o.y + 22.0,
                    &text,
                    winui::LIGHT_TEXT(),
                    o.x + 489.0,
                    13.0,
                );
                grow_to(ui.ctx(), key, lines, 2);
                let o = o + vec2(0.0, extra);
                // i18n: choice in Delete category: what happens to the category's downloads
                let to_general = crate::i18n::mark("Move its downloads to General");
                let off_list = crate::i18n::mark(
                    // i18n: choice in Delete category: its downloads leave the list (not their files; running ones move to General)
                    "Remove its downloads from the list (running ones move to General)",
                );
                let keep =
                    winui::radio_light(ui, o + vec2(14.0, 52.0), !self.remove, to_general, true);
                if keep.clicked() {
                    self.remove = false;
                }
                let remove =
                    winui::radio_light(ui, o + vec2(14.0, 75.0), self.remove, off_list, true);
                if remove.clicked() {
                    self.remove = true;
                }
                if let Some(i) = winui::radio_keys(ui, &[keep, remove]) {
                    self.remove = i == 1;
                }
                // As wide as their labels in this language (#192).
                let [delete_at, cancel_at] = winui::buttons_to_right(
                    &p,
                    488.0,
                    8.0,
                    &[("Delete", 73.0), ("Cancel", 73.0)],
                    140.0,
                )[..] else {
                    unreachable!("two buttons")
                };
                // A phone: the two big across the page.
                let (delete_r, cancel_r) = crate::app::phone::pair_or(
                    ui.ctx(),
                    o,
                    118.0,
                    500.0,
                    r(o, delete_at.0, 118.0, delete_at.1, 21.0),
                    r(o, cancel_at.0, 118.0, cancel_at.1, 21.0),
                );
                let delete = winui::button_light(
                    ui,
                    delete_r,
                    // i18n: button: deletes the category
                    "Delete",
                    ButtonKind::Default,
                    false,
                )
                .clicked();
                let cancel = winui::button_light(ui, cancel_r, "Cancel", ButtonKind::Normal, false)
                    .clicked();
                if cancel || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if delete || winui::enter_pressed(ui) {
                    Outcome::Done(self.remove)
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// "This folder does not exist … Do you want to create it?" — asked when a download is about to
/// be added to a folder that isn't there (Windows' question, Yes / No). Yes creates it.
pub struct CreateFolder {
    folder: PathBuf,
    error: Option<String>,
    /// Yes was pressed: the folder is made off the window's thread (#743), its answer to come.
    making: Option<crate::launch::Asked<PathBuf, Result<(), String>>>,
    /// The window that asks, when several of its kind are open (#1741): numbered as it is.
    nth: Nth,
}

impl CreateFolder {
    pub fn new(folder: PathBuf) -> Self {
        CreateFolder {
            folder,
            error: None,
            making: None,
            nth: Nth::FIRST,
        }
    }

    /// `Done` once the folder exists (created on Yes); `Closed` on No, Escape or the close box.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        if crate::app::phone::active(ctx) {
            return self.phone(ctx);
        }
        let folder = self.folder.display().to_string();
        question_nth(
            ctx,
            "create-folder",
            "Create folder",
            [420.0, 128.0],
            false,
            winui::BG(),
            self.nth,
            |ui, o| {
                let p = ui.painter().clone();
                let ink = winui::TEXT();
                winui::text(
                    &p,
                    o.x + 11.0,
                    o.y + 21.0,
                    crate::i18n::t("This folder does not exist:"),
                    ink,
                );
                let (rect, cut) =
                    winui::text_fit(&p, o.x + 11.0, o.y + 39.0, &folder, ink, o.x + 409.0);
                if cut {
                    winui::full_on_hover(ui, rect, "create-folder-path", &folder);
                }
                winui::text(
                    &p,
                    o.x + 11.0,
                    o.y + 57.0,
                    crate::i18n::t("Do you want to create it?"),
                    ink,
                );
                if let Some(e) = &self.error {
                    let (rect, cut) =
                        winui::text_fit(&p, o.x + 11.0, o.y + 75.0, e, winui::ERROR(), o.x + 409.0);
                    if cut {
                        winui::full_on_hover(ui, rect, "create-folder-error", e);
                    }
                }
                let yes = winui::button(
                    ui,
                    r(o, 254.0, 94.0, 73.0, 21.0),
                    "Yes",
                    ButtonKind::Default,
                    false,
                    None,
                )
                .clicked();
                let no = winui::button(
                    ui,
                    r(o, 336.0, 94.0, 73.0, 21.0),
                    "No",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                self.answer(ui, yes || winui::enter_pressed(ui), no)
            },
        )
    }

    /// Yes (`yes`) makes the folder beside the window (#743: a drive slow to answer doesn't
    /// hold it); `Done` once it is made, its error shown if it can't be; `Closed` on No (`no`)
    /// or Escape.
    fn answer(&mut self, ui: &Ui, yes: bool, no: bool) -> Outcome<()> {
        let made = self.making.as_ref().and_then(|m| m.answer(&self.folder));
        if made.is_some() {
            self.making = None;
        }
        if let Some(Err(e)) = &made {
            self.error = Some(crate::i18n::fmt(
                crate::i18n::t("The folder could not be created: {error}"),
                &[("error", e)],
            ));
        }
        if no || winui::escape_pressed(ui) {
            Outcome::Closed
        } else if made == Some(Ok(())) {
            Outcome::Done(())
        } else {
            if yes && self.making.is_none() {
                let making = crate::launch::Asked::default();
                let _ = making.get(
                    &self.folder,
                    std::time::Duration::MAX,
                    std::time::Duration::ZERO,
                    Some(ui.ctx()),
                    |f| mdm_engine::docs::create_dir_all(f).map_err(|e| e.to_string()),
                );
                self.making = Some(making);
            }
            Outcome::Open
        }
    }
}

/// "Some of the torrent's files are already in this folder … Use them?" — asked before a torrent
/// is added where files of its names exist (#40: librqbit writes into a file that is there, so
/// an unrelated file of the same name would be overwritten). Yes keeps them for the torrent:
/// what matches it is kept, the rest replaced (how data from elsewhere is resumed or shared).
pub struct ExistingFiles {
    /// The first file found (its full path), and how many in all.
    first: String,
    count: usize,
}

impl ExistingFiles {
    pub fn new(found: &[PathBuf]) -> Self {
        ExistingFiles {
            first: found
                .first()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            count: found.len(),
        }
    }

    /// `Done` on Yes; `Closed` on No, Escape or the close box.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        if crate::app::phone::active(ctx) {
            return self.phone(ctx);
        }
        let first = crate::i18n::ltr(&self.first);
        // On its own line under the path, so a long path never cuts it off.
        let more = (self.count > 1).then(|| {
            // i18n: "files already there" question, under the first path: {n} = how many more
            crate::i18n::tn(
                (self.count - 1) as u64,
                "and {n} other file",
                "and {n} other files",
            )
        });
        question(
            ctx,
            "existing-files",
            "Files already there",
            [
                460.0,
                206.0 + crate::app::phone::phone_buttons_extra(ctx, 1),
            ],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let ink = winui::TEXT();
                let (left, right) = (o.x + 11.0, o.x + 449.0);
                let lines = winui::paragraph(
                    &p,
                    left,
                    o.y + 21.0,
                    crate::i18n::t("Some of the torrent's files are already in this folder:"),
                    ink,
                    right,
                    18.0,
                );
                let path_y = o.y + 21.0 + lines as f32 * 18.0;
                crate::fileicons::paint_at(
                    ui,
                    &p,
                    crate::fileicons::Kind::File(&self.first),
                    egui::pos2(left, path_y - 12.0),
                    16.0,
                );
                let (rect, cut) = winui::text_fit(
                    &p,
                    left + crate::fileicons::INDENT,
                    path_y,
                    &first,
                    ink,
                    right,
                );
                if cut {
                    winui::full_on_hover(ui, rect, "existing-files-path", &first);
                }
                let mut ask_y = path_y + 24.0;
                if let Some(more) = &more {
                    winui::text(&p, left, path_y + 18.0, more, winui::MUTED());
                    ask_y += 18.0;
                }
                // The two sentences wrap (translations run longer), above the buttons.
                let asked = winui::paragraph(
                    &p,
                    left,
                    ask_y,
                    crate::i18n::t(
                        "Use them for this torrent? What matches it is kept, the rest replaced.",
                    ),
                    ink,
                    right,
                    18.0,
                );
                winui::paragraph(
                    &p,
                    left,
                    ask_y + asked as f32 * 18.0,
                    crate::i18n::t("No goes back, to choose another folder."),
                    winui::MUTED(),
                    right,
                    18.0,
                );
                // A phone: the two big across the page.
                let (yes_at, no_at) = crate::app::phone::pair_or(
                    ui.ctx(),
                    o,
                    172.0,
                    460.0,
                    r(o, 294.0, 172.0, 73.0, 21.0),
                    r(o, 376.0, 172.0, 73.0, 21.0),
                );
                let yes =
                    winui::button(ui, yes_at, "Yes", ButtonKind::Normal, false, None).clicked();
                // No is the default: a file the user didn't mean to give up stays as it is.
                let no = winui::button(ui, no_at, "No", ButtonKind::Default, false, None).clicked();
                if yes {
                    Outcome::Done(())
                } else if no || winui::escape_pressed(ui) || winui::enter_pressed(ui) {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// A dialog's "start" (`T`) held while what it would start into is looked at on the disk, off
/// the window's thread (#743: a sleeping hard disk, a USB drive or a network folder can take
/// seconds to answer, and the window waited for it; the dialog stays as it is meanwhile), then
/// while a question about it (`Q`) is up. Lives in the dialog, across frames.
pub struct Gate<T, A, Q> {
    held: Option<T>,
    /// Where it was looked at, and the answer (`A`) to come.
    look: Option<(PathBuf, crate::launch::Asked<PathBuf, A>)>,
    question: Option<Q>,
}

/// [`ensure_folder`]'s: whether the folder is there; Create folder.
pub type FolderGate<T> = Gate<T, FolderLook, CreateFolder>;

/// What [`ensure_folder`] found of a folder: whether it is there (or was made without asking),
/// and why it couldn't be made when that was tried.
#[derive(Clone, Debug, PartialEq)]
pub struct FolderLook {
    there: bool,
    error: Option<String>,
}

/// [`ensure_files_free`]'s: the torrent's files found there; Existing files.
pub type FilesGate<T> = Gate<T, Vec<PathBuf>, ExistingFiles>;

impl<T, A, Q> Default for Gate<T, A, Q> {
    fn default() -> Self {
        Gate {
            held: None,
            look: None,
            question: None,
        }
    }
}

impl<T, A: Clone + PartialEq + Send + 'static, Q> Gate<T, A, Q> {
    /// Nothing is held: no "start" is waiting for a look or a question.
    fn idle(&self) -> bool {
        self.held.is_none()
    }

    /// The dialog's "start", let go with the question's answer (None: nothing was asked): the
    /// gate starts over.
    fn release<R>(&mut self, answer: Option<R>) -> Outcome<(T, Option<R>)> {
        let held = self.held.take();
        *self = Gate::default();
        held.map_or(Outcome::Open, |v| Outcome::Done((v, answer)))
    }

    /// `out` held until `at` has been looked at with `look` (made only when asked; it runs on
    /// a thread of its own) and the question `ask` makes of the answer (None: nothing to ask)
    /// was answered by `show` (its `Done`, given back with the "start"). No (the question's
    /// `Closed`) goes back to the dialog.
    fn pass<R, L: FnOnce(&PathBuf) -> A + Send + 'static>(
        &mut self,
        ctx: &egui::Context,
        out: Outcome<T>,
        at: &Path,
        look: impl FnOnce() -> L,
        ask: impl FnOnce(A) -> Option<Q>,
        show: impl FnOnce(&mut Q, &egui::Context) -> Outcome<R>,
    ) -> Outcome<(T, Option<R>)> {
        match out {
            Outcome::Closed => {
                *self = Gate::default();
                return Outcome::Closed;
            }
            Outcome::Done(v) if self.held.is_none() => self.held = Some(v),
            // While it is looked at, or the question is up, the dialog's own "start" waits.
            _ => {}
        }
        if self.held.is_none() {
            return Outcome::Open;
        }
        if self.question.is_none() {
            // Asked once for each place (the dialog's folder may change meanwhile); never waited.
            if self.look.as_ref().is_none_or(|(p, _)| p != at) {
                let asked = crate::launch::Asked::default();
                let _ = asked.get(
                    &at.to_owned(),
                    std::time::Duration::MAX,
                    std::time::Duration::ZERO,
                    Some(ctx),
                    look(),
                );
                self.look = Some((at.to_owned(), asked));
            }
            let found = self.look.as_ref().and_then(|(p, a)| a.answer(p));
            match found.map(ask) {
                None => return Outcome::Open,
                Some(None) => return self.release(None),
                Some(question) => self.question = question,
            }
        }
        let Some(question) = self.question.as_mut() else {
            return Outcome::Open;
        };
        match show(question, ctx) {
            Outcome::Open => Outcome::Open,
            Outcome::Closed => {
                *self = Gate::default();
                Outcome::Open
            }
            Outcome::Done(answer) => self.release(Some(answer)),
        }
    }
}

impl<T> Outcome<T> {
    /// The dialog's answer made into another (`Open` and `Closed` stay as they are).
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Outcome<U> {
        match self {
            Outcome::Open => Outcome::Open,
            Outcome::Done(v) => Outcome::Done(f(v)),
            Outcome::Closed => Outcome::Closed,
        }
    }
}

/// Holds a dialog's "start" (`out`) while files the torrent would write into already exist in
/// `folder` (looked for when the dialog says start, off the window's thread, by what `found`
/// makes): asks [`ExistingFiles`] and keeps the result meanwhile; No goes back to the dialog.
/// `gate` lives in the dialog, across frames.
pub fn ensure_files_free<T, F: FnOnce() -> Vec<PathBuf> + Send + 'static>(
    ctx: &egui::Context,
    gate: &mut FilesGate<T>,
    out: Outcome<T>,
    folder: &Path,
    found: impl FnOnce() -> F,
) -> Outcome<T> {
    gate.pass(
        ctx,
        out,
        folder,
        || {
            let found = found();
            move |_: &PathBuf| found()
        },
        |found| (!found.is_empty()).then(|| ExistingFiles::new(&found)),
        ExistingFiles::show,
    )
    .map(|(v, _)| v)
}

/// Holds a dialog's "start" (`out`) until `folder` exists: looked at off the window's thread,
/// and when it is missing, asks to create it ([`CreateFolder`]); No goes back to the dialog.
/// `gate` lives in the dialog, across frames.
pub fn ensure_folder<T>(
    ctx: &egui::Context,
    gate: &mut FolderGate<T>,
    out: Outcome<T>,
    folder: &Path,
) -> Outcome<T> {
    // A folder picked on a removable drive is looked at through its grant (#3243).
    ensure_folder_with(ctx, gate, out, folder, Nth::FIRST, mdm_engine::docs::is_dir)
}

/// [`ensure_folder`] for window `nth` of its kind (#1741): its question numbered as it is.
pub fn ensure_folder_for<T>(
    ctx: &egui::Context,
    gate: &mut FolderGate<T>,
    out: Outcome<T>,
    folder: &Path,
    nth: Nth,
) -> Outcome<T> {
    ensure_folder_with(ctx, gate, out, folder, nth, mdm_engine::docs::is_dir)
}

/// [`ensure_folder`], the folder looked at with `is_dir` (a test's).
fn ensure_folder_with<T>(
    ctx: &egui::Context,
    gate: &mut FolderGate<T>,
    out: Outcome<T>,
    folder: &Path,
    nth: Nth,
    is_dir: impl FnOnce(&Path) -> bool + Send + 'static,
) -> Outcome<T> {
    gate.pass(
        ctx,
        out,
        folder,
        || {
            move |f: &PathBuf| {
                if f.as_os_str().is_empty() || is_dir(f.as_path()) {
                    return FolderLook {
                        there: true,
                        error: None,
                    };
                }
                match made_without_asking(f) {
                    Some(Ok(())) => FolderLook {
                        there: true,
                        error: None,
                    },
                    Some(Err(e)) => FolderLook {
                        there: false,
                        error: Some(e),
                    },
                    None => FolderLook {
                        there: false,
                        error: None,
                    },
                }
            }
        },
        |look| {
            (!look.there).then(|| CreateFolder {
                nth,
                // Making it was tried: the question says why it failed from the start.
                error: look.error.map(|e| {
                    crate::i18n::fmt(
                        crate::i18n::t("The folder could not be created: {error}"),
                        &[("error", &e)],
                    )
                }),
                ..CreateFolder::new(folder.to_owned())
            })
        },
        CreateFolder::show,
    )
    .map(|(v, _)| v)
}

/// A missing download folder made at once, without the Create folder question, when it is MDM's
/// own: on Android, a folder in MDM's own `Download/MisterDownloadManager` (its category folders,
/// made the first time one is used). Any other (a path typed in the desktop's layout on a tablet,
/// a picked folder gone since) is asked about. None: not tried; Some(Err): tried, and why it
/// failed (the question shows it).
fn made_without_asking(folder: &Path) -> Option<Result<(), String>> {
    if !mdm_own_folder(folder) {
        return None;
    }
    Some(match std::fs::create_dir_all(folder) {
        Ok(()) => {
            tracing::info!("made the download folder {}", folder.display());
            Ok(())
        }
        Err(e) => {
            tracing::warn!("the download folder {} not made: {e}", folder.display());
            Err(e.to_string())
        }
    })
}

/// Whether `folder` is MDM's own download folder or one in it (Android's).
#[cfg(target_os = "android")]
fn mdm_own_folder(folder: &Path) -> bool {
    crate::android::downloads_dir().is_some_and(|own| folder.starts_with(own))
}

/// The desktop's: every missing folder is asked about.
#[cfg(not(target_os = "android"))]
fn mdm_own_folder(_: &Path) -> bool {
    false
}

/// [`ensure_replace_asked`]'s: whether a file is at the typed name; the duplicate question,
/// about that file.
pub type ReplaceGate<T> = Gate<T, bool, Duplicate>;

/// Holds a dialog's "start" (`out`) while the file name the user typed (`dest`; `typed`) names
/// a file that is already there (#1447): looked at off the window's thread (with `exists`, once
/// the old files being deleted in its folder for a new start are gone), then asked with the
/// duplicate question about that file ([`Duplicate::file`], shown by `show`). Its overwrite
/// answer gives `true` (the download replaces the file as it completes, `Item::replace_file`),
/// its numbered name `false` (numbered as the download starts, as before); Cancel goes back to
/// the dialog. A name MDM gave (not `typed`) passes as it is, numbered as it starts if taken.
/// `gate` lives in the dialog, across frames.
pub fn ensure_replace_asked<T>(
    ctx: &egui::Context,
    gate: &mut ReplaceGate<T>,
    out: Outcome<T>,
    dest: &Path,
    typed: bool,
    exists: impl FnOnce(&Path) -> bool + Send + 'static,
    show: impl FnOnce(&mut Duplicate, &egui::Context) -> Outcome<usize>,
) -> Outcome<(T, bool)> {
    if !typed && gate.idle() {
        // Nothing to ask about a name MDM gave: no look at the disk either.
        return out.map(|v| (v, false));
    }
    gate.pass(
        ctx,
        out,
        dest,
        || {
            move |d: &PathBuf| {
                if let Some(dir) = d.parent().filter(|p| !p.as_os_str().is_empty()) {
                    mdm_engine::naming::wait_cleared(dir);
                }
                exists(d)
            }
        },
        |there| (there && typed).then(|| Duplicate::file(dest)),
        show,
    )
    .map(|(v, answer)| (v, answer == Some(DUPLICATE_OVERWRITE)))
}

// ---- the phone's own questions (agent B) ---------------------------------------------------------
//
// Each window above, on a phone: a bottom sheet of phonekit's parts (its lines wrapped, never
// cut; its answers as rows or full-width buttons a finger hits), the same answer handed back.
// Back, a tap above it or dragging it down is the window's Cancel / No / Close.

/// The duplicate sheet's line under the name, in the phone's words.
fn said_plain(file: bool) -> &'static str {
    if file {
        // i18n: the phone's "file already exists" sheet, under the file's path
        crate::i18n::t("A file with this name is already in this folder.")
    } else {
        // i18n: the phone's duplicate-link sheet, under the file's name
        crate::i18n::t("This address is already in your downloads. What should happen?")
    }
}

/// The lines' colours: the text, the secondary text, an error.
fn phone_inks() -> (egui::Color32, egui::Color32, egui::Color32) {
    let t = crate::phonekit::tones();
    (t.on_surface, t.on_surface_variant, t.error)
}

impl ConfirmDelete {
    /// The phone's delete question (the phone's list asks its own, phonedl.rs; this one is for
    /// what still asks this window): Remove from the list only / Delete the files too, Delete.
    fn phone(&mut self, ctx: &egui::Context) -> Outcome<(bool, bool)> {
        use crate::phonekit::{self as kit, AskOut, Row, Trailing};
        let n = self.ids.len() as u64;
        let (ink, _, _) = phone_inks();
        let name = crate::i18n::isolate(&self.name);
        let lines: Vec<(&str, egui::Color32)> = if n == 1 {
            vec![(name.as_str(), ink)]
        } else {
            Vec::new()
        };
        let title = if n == 1 {
            crate::i18n::t("Delete this download?").to_owned()
        } else {
            crate::i18n::fmt(
                &crate::i18n::tn(n, "Delete {n} download?", "Delete {n} downloads?"),
                &[("n", &crate::i18n::integer(n))],
            )
        };
        let rows = [
            Row::new(crate::i18n::t("Remove from the list only"))
                .summary(crate::i18n::t("The file stays in its folder"))
                .trailing(Trailing::Radio(!self.files)),
            Row::new(crate::i18n::t("Delete the file too"))
                .summary(crate::i18n::t("It is deleted from this phone"))
                .trailing(Trailing::Radio(self.files)),
        ];
        match kit::ask_sheet(
            ctx,
            egui::Id::unique("confirm-delete-phone"),
            &title,
            &lines,
            &rows,
            &[
                (crate::i18n::t("Cancel"), kit::Style::Outlined, true),
                (crate::i18n::t("Delete"), kit::Style::Danger, true),
            ],
        ) {
            AskOut::Row(k) => {
                self.files = k == 1;
                Outcome::Open
            }
            AskOut::Button(1) => Outcome::Done((self.files, false)),
            AskOut::Button(_) | AskOut::Closed => Outcome::Closed,
            AskOut::Open => Outcome::Open,
        }
    }
}

impl Duplicate {
    /// The phone's "already in your list": the address (or the file), then each answer as a
    /// row; a tap answers.
    fn phone(&mut self, ctx: &egui::Context) -> Outcome<usize> {
        use crate::phonekit::{self as kit, AskOut, Row};
        let (ink, muted, _) = phone_inks();
        let (title, said, answers) = if self.file {
            (
                crate::i18n::t("File already exists"),
                crate::i18n::t("A file with this name is already there:"),
                2,
            )
        } else {
            (
                crate::i18n::t("Duplicate download link"),
                crate::i18n::t("This address is already in the list of downloads:"),
                3,
            )
        };
        let name = if self.file {
            crate::i18n::ltr(&self.name)
        } else {
            crate::i18n::isolate(&self.name)
        };
        use crate::app::phone::Ico;
        use crate::phonekit::Trailing;
        // The desktop's three answers (options.rs DUPLICATE 1 to 3), in the phone's plain words.
        let answers_shown = [
            (
                Ico::Plus,
                // i18n: the phone's duplicate-link sheet: add it again, its file named "name (1).ext"
                crate::i18n::t("Download it again with a new name"),
                // i18n: the phone's duplicate-link sheet: under "Download it again with a new name"
                crate::i18n::t("The new file gets a number: name (1)"),
            ),
            (
                Ico::Retry,
                // i18n: the phone's duplicate-link sheet: add it again over the file already there
                crate::i18n::t("Download it again over the file"),
                // i18n: the phone's duplicate-link sheet: under "Download it again over the file"
                crate::i18n::t("The file that's there is replaced"),
            ),
            (
                Ico::File,
                // i18n: the phone's duplicate-link sheet: use the download already in the list
                crate::i18n::t("Use the one in the list"),
                // i18n: the phone's duplicate-link sheet: under "Use the one in the list"
                crate::i18n::t("Opens it if it's finished, resumes it if not"),
            ),
        ];
        let rows: Vec<Row> = answers_shown
            .iter()
            .take(answers)
            .map(|(ico, title, summary)| {
                Row::new(title)
                    .summary(summary)
                    .icon(*ico)
                    .trailing(Trailing::Chevron)
            })
            .collect();
        let title = if self.file {
            title
        } else {
            // i18n: the phone's duplicate-link sheet's title: an address added is in the list already
            crate::i18n::t("Already in your list")
        };
        let _ = said;
        match kit::ask_sheet(
            ctx,
            egui::Id::unique(("duplicate-phone", self.nth.0)),
            title,
            &[(name.as_str(), ink), (said_plain(self.file), muted)],
            &rows,
            &[(crate::i18n::t("Cancel"), kit::Style::Outlined, true)],
        ) {
            AskOut::Row(k) => {
                self.choice = k + 1;
                kit::haptic();
                Outcome::Done(self.choice)
            }
            AskOut::Button(_) | AskOut::Closed => Outcome::Closed,
            _ => Outcome::Open,
        }
    }
}

impl ExistingFiles {
    /// The phone's "files already there": the first path whole, how many others, No and Yes.
    fn phone(&mut self, ctx: &egui::Context) -> Outcome<()> {
        use crate::phonekit::{self as kit, AskOut};
        let (ink, muted, _) = phone_inks();
        let first = crate::i18n::ltr(&self.first);
        let more = (self.count > 1).then(|| {
            crate::i18n::tn(
                (self.count - 1) as u64,
                "and {n} other file",
                "and {n} other files",
            )
        });
        let mut lines = vec![
            (
                crate::i18n::t("Some of the torrent's files are already in this folder:"),
                ink,
            ),
            (first.as_str(), muted),
        ];
        if let Some(m) = &more {
            lines.push((m.as_str(), muted));
        }
        lines.push((
            crate::i18n::t(
                "Use them for this torrent? What matches it is kept, the rest replaced.",
            ),
            ink,
        ));
        lines.push((
            crate::i18n::t("No goes back, to choose another folder."),
            muted,
        ));
        match kit::ask_sheet(
            ctx,
            egui::Id::unique("existing-files-phone"),
            crate::i18n::t("Files already there"),
            &lines,
            &[],
            &[
                (crate::i18n::t("No"), kit::Style::Outlined, true),
                (crate::i18n::t("Yes"), kit::Style::Primary, true),
            ],
        ) {
            AskOut::Button(1) => Outcome::Done(()),
            AskOut::Button(_) | AskOut::Closed => Outcome::Closed,
            _ => Outcome::Open,
        }
    }
}

impl CreateFolder {
    /// The phone's "create folder": the folder's path whole, No and Create (busy while it is
    /// being made); an error stays under the path.
    fn phone(&mut self, ctx: &egui::Context) -> Outcome<()> {
        use crate::phonekit::{self as kit, AskOut};
        let (ink, muted, error) = phone_inks();
        let folder = crate::i18n::ltr(&self.folder.display().to_string());
        let mut lines = vec![
            (crate::i18n::t("This folder does not exist:"), ink),
            (folder.as_str(), muted),
            (crate::i18n::t("Do you want to create it?"), ink),
        ];
        let err = self.error.clone().unwrap_or_default();
        if !err.is_empty() {
            lines.push((err.as_str(), error));
        }
        let out = kit::ask_sheet(
            ctx,
            egui::Id::unique(("create-folder-phone", self.nth.0)),
            crate::i18n::t("Create folder"),
            &lines,
            &[],
            &[
                (crate::i18n::t("No"), kit::Style::Outlined, true),
                // i18n: the phone's Create folder question: the button that makes the folder
                (
                    crate::i18n::t("Create"),
                    kit::Style::Primary,
                    self.making.is_none(),
                ),
            ],
        );
        let (yes, no) = match out {
            AskOut::Button(1) => (true, false),
            AskOut::Button(_) | AskOut::Closed => (false, true),
            _ => (false, false),
        };
        let made = self.making.as_ref().and_then(|m| m.answer(&self.folder));
        if made.is_some() {
            self.making = None;
        }
        if let Some(Err(e)) = &made {
            self.error = Some(crate::i18n::fmt(
                crate::i18n::t("The folder could not be created: {error}"),
                &[("error", e)],
            ));
        }
        if no {
            Outcome::Closed
        } else if made == Some(Ok(())) {
            Outcome::Done(())
        } else {
            if yes && self.making.is_none() {
                let making = crate::launch::Asked::default();
                let _ = making.get(
                    &self.folder,
                    std::time::Duration::MAX,
                    std::time::Duration::ZERO,
                    Some(ctx),
                    |f| mdm_engine::docs::create_dir_all(f).map_err(|e| e.to_string()),
                );
                self.making = Some(making);
            }
            Outcome::Open
        }
    }
}

impl LimitNotice {
    /// The phone's download-limit notice: its two lines and OK.
    fn phone(&mut self, ctx: &egui::Context) -> Outcome<()> {
        use crate::phonekit::{self as kit, AskOut};
        let (ink, muted, _) = phone_inks();
        match kit::ask_sheet(
            ctx,
            egui::Id::unique("limit-notice-phone"),
            crate::i18n::t("Download limits"),
            &[
                (self.lines[0].as_str(), ink),
                (self.lines[1].as_str(), muted),
            ],
            &[],
            &[(crate::i18n::t("OK"), kit::Style::Primary, true)],
        ) {
            AskOut::Button(_) | AskOut::Closed => Outcome::Closed,
            _ => Outcome::Open,
        }
    }
}

impl Complete {
    /// The phone's "Download complete": the file's name, size and folder (a warning or a note
    /// when it has one), then Open, Share and Open folder as rows, and Close.
    fn phone(&mut self, ctx: &egui::Context) -> Outcome<()> {
        use crate::app::phone::Ico;
        use crate::phonekit::{self as kit, AskOut, Row, Trailing};
        let (ink, muted, error) = phone_inks();
        let name = self
            .path
            .file_name()
            .map(|n| crate::i18n::isolate(&n.to_string_lossy()))
            .unwrap_or_default();
        let folder = self
            .path
            .parent()
            .map(|d| crate::i18n::ltr(&display_path(d)))
            .unwrap_or_default();
        let size = crate::i18n::ltr(&model::size(self.size));
        let taken = taken_line(self.active_ms, self.average).unwrap_or_default();
        let warning = self.warning.clone().unwrap_or_default();
        let notes = self.notices.join(" ");
        let mut lines = vec![(name.as_str(), ink), (size.as_str(), muted)];
        if !taken.is_empty() {
            lines.push((taken.as_str(), muted));
        }
        lines.push((folder.as_str(), muted));
        if !warning.is_empty() {
            lines.push((warning.as_str(), error));
        } else if !notes.is_empty() {
            lines.push((notes.as_str(), muted));
        }
        let rows = [
            Row::new(crate::i18n::t("Open")).icon(Ico::File),
            // i18n: the phone's Download complete: send the file to another app
            Row::new(crate::i18n::t("Share")).icon(Ico::Share),
            Row::new(crate::i18n::t("Open folder")).icon(Ico::Folder),
            Row::new(crate::i18n::t("Don't show this again"))
                .trailing(Trailing::Switch(self.dont_show)),
        ];
        match kit::ask_sheet(
            ctx,
            egui::Id::unique(("complete-phone", self.id)),
            crate::i18n::t("Download complete"),
            &lines,
            &rows,
            &[(crate::i18n::t("Close"), kit::Style::Tonal, true)],
        ) {
            AskOut::Row(0) => {
                open_download(&self.path, self.moved_away);
                Outcome::Done(())
            }
            AskOut::Row(1) => {
                share_download(&self.path, self.moved_away);
                Outcome::Done(())
            }
            AskOut::Row(2) => {
                show_download_in_folder(&self.path, self.moved_away);
                Outcome::Done(())
            }
            AskOut::Row(_) => {
                self.dont_show = !self.dont_show;
                Outcome::Open
            }
            AskOut::Button(_) | AskOut::Closed => Outcome::Done(()),
            AskOut::Open => Outcome::Open,
        }
    }
}

impl GroupDone {
    /// The phone's "Downloads complete": how many finished and failed (the failed ones named),
    /// then Open folder and Show in list as rows, and Close.
    fn phone(&mut self, ctx: &egui::Context) -> Outcome<GroupAction> {
        use crate::app::phone::Ico;
        use crate::phonekit::{self as kit, AskOut, Row};
        let (ink, _, error) = phone_inks();
        let (done, failed) = self.counts();
        let failed = failed.unwrap_or_default();
        let named: Vec<String> = self
            .failed
            .iter()
            .take(FAILED_SHOWN)
            .map(|f| format!("{}: {}", crate::i18n::isolate(&f.name), f.error))
            .collect();
        let mut lines = vec![(done.as_str(), ink), (failed.as_str(), error)];
        for n in &named {
            lines.push((n.as_str(), error));
        }
        let rows = [
            Row::new(crate::i18n::t("Open folder")).icon(Ico::Folder),
            Row::new(crate::i18n::t("Show in list")).icon(Ico::Download),
        ];
        match kit::ask_sheet(
            ctx,
            egui::Id::unique(("group-done-phone", self.group)),
            crate::i18n::t("Downloads complete"),
            &lines,
            &rows,
            &[(crate::i18n::t("Close"), kit::Style::Tonal, true)],
        ) {
            AskOut::Row(0) => {
                show_in_folder(&self.file);
                Outcome::Done(GroupAction::Close)
            }
            AskOut::Row(_) => Outcome::Done(GroupAction::ShowInList),
            AskOut::Button(_) | AskOut::Closed => Outcome::Done(GroupAction::Close),
            AskOut::Open => Outcome::Open,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #3391: Open on an extracted and removed archive answers with the folder its files went
    /// to only while that is a folder on the disk; else with the archive's own path, which is
    /// then told missing.
    #[test]
    fn an_extracted_and_removed_archive_opens_only_a_folder_that_is_there() {
        let d = tempfile::tempdir().unwrap();
        // Never on the disk: as after its extraction removed it.
        let archive = d.path().join("opens-as-3391.zip");
        let folder = d.path().join("opens-as-3391");
        assert_eq!(opens_as(&archive), archive, "nothing extracted");
        crate::extractq::remember_gone(std::slice::from_ref(&archive), &folder);
        assert_eq!(opens_as(&archive), archive, "the folder is missing");
        std::fs::write(&folder, b"a file").unwrap();
        assert_eq!(opens_as(&archive), archive, "a file has the folder's name");
        std::fs::remove_file(&folder).unwrap();
        std::fs::create_dir(&folder).unwrap();
        assert_eq!(opens_as(&archive), folder, "the folder is there");
        // The archive back at its place (downloaded again): itself, not the folder.
        std::fs::write(&archive, b"an archive").unwrap();
        assert_eq!(opens_as(&archive), archive, "the archive is there");
    }

    /// Download complete's time line (#2433): none for a download whose time isn't known, the
    /// time alone without a speed, both when both are known, in the dialogs' own formats.
    #[test]
    fn the_time_taken_line_shows_only_what_is_known() {
        assert_eq!(taken_line(None, Some(2_097_152.0)), None);
        let alone = taken_line(Some(372_000), None).unwrap();
        assert!(alone.contains(&model::time(372.0)), "{alone}");
        let both = taken_line(Some(372_000), Some(2_097_152.0)).unwrap();
        assert!(both.contains(&model::time(372.0)), "{both}");
        assert!(both.contains(&model::rate(2_097_152.0)), "{both}");
    }

    /// A drawn frame's edges and corners (csd_input): within 6 points of an edge, inside or
    /// out, a corner along twice that; the window's inside and the far outside size nothing.
    #[test]
    fn a_drawn_frame_sizes_from_its_edges_and_corners() {
        use egui::{ResizeDirection as D, pos2};
        let w = egui::Rect::from_min_max(pos2(100.0, 100.0), pos2(500.0, 400.0));
        let at = |x: f32, y: f32| edge_at(w, pos2(x, y), 6.0, 12.0).map(|(d, _)| d);
        assert_eq!(at(300.0, 98.0), Some(D::North));
        assert_eq!(at(300.0, 103.0), Some(D::North));
        assert_eq!(at(300.0, 397.0), Some(D::South));
        assert_eq!(at(102.0, 250.0), Some(D::West));
        assert_eq!(at(497.0, 250.0), Some(D::East));
        assert_eq!(at(503.0, 250.0), Some(D::East));
        assert_eq!(at(98.0, 98.0), Some(D::NorthWest));
        assert_eq!(at(110.0, 102.0), Some(D::NorthWest));
        assert_eq!(at(498.0, 108.0), Some(D::NorthEast));
        assert_eq!(at(497.0, 397.0), Some(D::SouthEast));
        assert_eq!(at(102.0, 390.0), Some(D::SouthWest));
        // Inside the window, and an edge's corner beyond twice its width along it.
        assert_eq!(at(300.0, 250.0), None);
        assert_eq!(at(120.0, 120.0), None);
        assert_eq!(at(300.0, 110.0), None);
        // With a shadow's margin round the window, inside only its frame (1 px here) sizes it.
        let framed = |x: f32, y: f32| edge_at(w, pos2(x, y), 1.0, 12.0).map(|(d, _)| d);
        assert_eq!(framed(300.0, 100.5), Some(D::North));
        assert_eq!(framed(300.0, 98.0), Some(D::North));
        assert_eq!(framed(300.0, 103.0), None);
        assert_eq!(framed(497.0, 250.0), None);
    }

    /// A test's desktop for the download windows: the screens' work areas (`areas`, the main
    /// window's first) and the main window, in screen pixels, at the display scale `ppp`.
    struct Desk {
        ctx: egui::Context,
        areas: Vec<egui::Rect>,
        ppp: f32,
        rtl: bool,
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            crate::scale::TEST_WORK_AREAS.set(Vec::new());
            TEST_RTL.set(None);
        }
    }

    /// A progress window's client with its details hidden, and Download complete's, in points.
    const PROGRESS: [f32; 2] = [548.0, 412.0];
    const COMPLETE: [f32; 2] = [455.0, 215.0];

    impl Desk {
        fn new(areas: &[egui::Rect], main: egui::Rect, ppp: f32, rtl: bool) -> Desk {
            let ctx = egui::Context::default();
            let mut input = egui::RawInput::default();
            input
                .viewports
                .entry(ViewportId::ROOT)
                .or_default()
                .native_pixels_per_point = Some(ppp);
            ctx.run_ui(input, |_| {}).textures_delta.clear();
            assert_eq!(ctx.pixels_per_point(), ppp);
            let points = egui::Rect::from_min_max(main.min / ppp, main.max / ppp);
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique(MAIN_RECT), (points, 1.0_f32)));
            let desk = Desk {
                ctx,
                areas: areas.to_vec(),
                ppp,
                rtl,
            };
            desk.sit_at();
            desk
        }

        /// One screen, 48 points of it the taskbar's, the main window in its middle.
        fn one(w: f32, h: f32, ppp: f32, rtl: bool) -> Desk {
            let area = egui::Rect::from_min_size(Pos2::ZERO, vec2(w, h - 48.0 * ppp));
            let main = egui::Rect::from_center_size(area.center(), area.size() * 0.6);
            Desk::new(&[area], main, ppp, rtl)
        }

        /// This desktop's screens and direction are the ones the code under test sees.
        fn sit_at(&self) {
            crate::scale::TEST_WORK_AREAS.set(self.areas.clone());
            TEST_RTL.set(Some(self.rtl));
        }

        /// A window's client in points, made no larger than the screen as its owner does, and its
        /// whole size with its frame, in screen pixels.
        fn size(&self, client: [f32; 2]) -> ([f32; 2], egui::Vec2) {
            let frame = crate::scale::frame(&self.ctx);
            let room = self.areas[0].size() / self.ppp - frame;
            let c = crate::scale::fit(vec2(client[0], client[1]), Some(room));
            ([c.x, c.y], (c + frame) * self.ppp)
        }

        /// Opens a window: where it is, in screen pixels.
        fn open(&self, key: egui::Id, kind: &str, client: [f32; 2]) -> egui::Rect {
            let (client, whole) = self.size(client);
            let p = place(&self.ctx, key, client, Some((kind, 0.0))).unwrap();
            egui::Rect::from_min_size(p * self.ppp, whole)
        }

        fn open_many(&self, n: usize, kind: &str, client: [f32; 2]) -> Vec<egui::Rect> {
            (0..n)
                .map(|k| self.open(egui::Id::unique(("desk", kind, k)), kind, client))
                .collect()
        }

        /// Where a dialog of `client` opens on its own: centred over the main window.
        fn centred(&self, client: [f32; 2]) -> Pos2 {
            let (client, _) = self.size(client);
            place(
                &self.ctx,
                egui::Id::unique(("desk-dialog", client[0] as i32)),
                client,
                None,
            )
            .unwrap()
                * self.ppp
        }

        fn step(&self) -> f32 {
            (CASCADE_STEP * self.ppp).round()
        }

        /// How many windows as large as `first`, the first of a cascade, can each keep an end of
        /// their title bar in sight: those that go down from it a step apart, once for each step
        /// there is to its leading side.
        fn title_room(&self, first: egui::Rect) -> usize {
            let area = self.areas[0];
            let (left, right) = (first.min.x - area.min.x, area.max.x - first.max.x);
            let (leading, trailing) = if self.rtl {
                (right, left)
            } else {
                (left, right)
            };
            let steps = |room: f32| (room.max(0.0) / self.step()) as usize + 1;
            steps((area.max.y - first.max.y).min(trailing)) * steps(leading)
        }

        /// Every window inside one of the screens, and none exactly over another.
        fn assert_apart(&self, w: &[egui::Rect], what: &str) {
            for (i, r) in w.iter().enumerate() {
                assert!(
                    self.areas.iter().any(|a| a.expand(1.0).contains_rect(*r)),
                    "{what}: window {i} at {r:?} leaves the screen"
                );
                for (j, o) in w[..i].iter().enumerate() {
                    assert!(
                        (r.min - o.min).length() > 1.0,
                        "{what}: window {i} exactly over window {j} at {r:?}"
                    );
                }
            }
        }

        /// Each window of `w` (in the order they opened, the newest in front) shows enough of its
        /// title bar to see and click it: 12 points of it at least.
        fn assert_titles_show(&self, w: &[egui::Rect], what: &str) {
            for (i, r) in w.iter().enumerate() {
                let y = r.min.y + 8.0 * self.ppp;
                let seen = (0..r.width() as i32)
                    .map(|x| egui::pos2(r.min.x + x as f32 + 0.5, y))
                    .filter(|p| w[i + 1..].iter().all(|over| !over.contains(*p)))
                    .count();
                assert!(
                    seen as f32 >= 12.0 * self.ppp,
                    "{what}: {seen} px of window {i}'s title bar can be seen"
                );
            }
        }
    }

    /// The desktops a cascade is tried on: a small screen, a common one, and the main window on
    /// one to the left of the primary and higher (negative coordinates).
    fn desks(ppp: f32, rtl: bool) -> Vec<(&'static str, Desk)> {
        let left = egui::Rect::from_min_max(
            egui::pos2(-1920.0, -300.0),
            egui::pos2(0.0, 780.0 - 48.0 * ppp),
        );
        let primary = egui::Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0 - 48.0 * ppp));
        let on_left = egui::Rect::from_center_size(left.center(), vec2(1000.0, 600.0));
        vec![
            ("1366 x 768", Desk::one(1366.0, 768.0, ppp, rtl)),
            ("1920 x 1080", Desk::one(1920.0, 1080.0, ppp, rtl)),
            (
                "the left screen",
                Desk::new(&[left, primary], on_left, ppp, rtl),
            ),
        ]
    }

    /// `n` windows of `kind` opened one after the other on each of [`desks`].
    fn cascade_of(n: usize) {
        for rtl in [false, true] {
            for ppp in [1.0, 1.25, 2.0] {
                for (kind, client) in [("progress", PROGRESS), ("complete", COMPLETE)] {
                    for (screen, desk) in desks(ppp, rtl) {
                        desk.sit_at();
                        let what = format!("{n} {kind} at {ppp} on {screen}, rtl {rtl}");
                        let first = desk.centred(client);
                        let w = desk.open_many(n, kind, client);
                        assert!(
                            (w[0].min - first).length() <= 1.5,
                            "{what}: the first at {:?}, not centred at {first:?}",
                            w[0].min
                        );
                        desk.assert_apart(&w, &what);
                        let step = desk.step();
                        let along = vec2(if rtl { -step } else { step }, step);
                        let next = egui::Rect::from_min_size(w[0].min + along, w[0].size());
                        let room = desk.areas[0].contains_rect(next);
                        if n > 1 && room {
                            assert!(
                                (w[1].min - next.min).length() <= 1.0,
                                "{what}: the second at {:?}, not {:?}",
                                w[1].min,
                                next.min
                            );
                        }
                        // As many title bars in sight as the screen has room for.
                        let titles = desk.title_room(w[0]);
                        assert!(ppp == 2.0 || titles >= 8, "{what}: room for {titles}");
                        if n <= titles {
                            desk.assert_titles_show(&w, &what);
                        }
                    }
                }
            }
        }
    }

    /// Download windows cascade unless told otherwise: the first centred over the main window,
    /// each next one a step further down and to the trailing side, every title bar in sight; at
    /// the screen's edge the cascade begins again beside its first place. None leaves the screen
    /// or lies exactly over another.
    #[test]
    fn one_download_window_opens_over_the_main_window() {
        cascade_of(1);
    }

    #[test]
    fn two_download_windows_open_a_step_apart() {
        cascade_of(2);
    }

    #[test]
    fn eight_download_windows_cascade() {
        cascade_of(8);
    }

    #[test]
    fn thirty_download_windows_cascade() {
        cascade_of(30);
    }

    /// A window closed in the middle of the cascade: the next one to open takes its place, and
    /// the others stay where they are. All closed, the next begins at the first place again.
    #[test]
    fn a_freed_place_in_the_cascade_is_used_again() {
        let desk = Desk::one(1920.0, 1080.0, 1.25, false);
        let first = desk.centred(PROGRESS);
        let w = desk.open_many(5, "progress", PROGRESS);
        assert!((w[0].min - first).length() <= 1.5, "{:?}", w[0].min);
        desk.assert_titles_show(&w, "five");
        let key = |k: usize| egui::Id::unique(("desk", "progress", k));
        forget_place(&desk.ctx, key(2));
        let again = egui::Id::unique("desk-again");
        assert_eq!(desk.open(again, "progress", PROGRESS), w[2]);
        for k in [0, 1, 3, 4] {
            assert_eq!(desk.open(key(k), "progress", PROGRESS), w[k], "window {k}");
        }
        // The first place, freed while the others are open.
        forget_place(&desk.ctx, key(0));
        assert_eq!(desk.open(key(0), "progress", PROGRESS), w[0]);
        for k in [key(0), key(1), again, key(3), key(4)] {
            forget_place(&desk.ctx, k);
        }
        assert_eq!(desk.open_many(2, "progress", PROGRESS), w[..2]);
    }

    /// Windows of both kinds in one cascade: none hides another's title bar, whichever opens
    /// first (a progress window is wider and taller than Download complete).
    #[test]
    fn both_kinds_of_download_window_share_the_cascade() {
        for rtl in [false, true] {
            let desk = Desk::one(1366.0, 768.0, 1.0, rtl);
            let first = desk.centred(COMPLETE);
            let w: Vec<_> = (0..8)
                .map(|k| {
                    let key = egui::Id::unique(("mixed", k));
                    if k % 3 == 2 {
                        desk.open(key, "progress", PROGRESS)
                    } else {
                        desk.open(key, "complete", COMPLETE)
                    }
                })
                .collect();
            let what = format!("both kinds, rtl {rtl}");
            assert!((w[0].min - first).length() <= 1.5, "{what}: {:?}", w[0].min);
            desk.assert_apart(&w, &what);
            desk.assert_titles_show(&w, &what);
        }
    }

    /// In the cascade, Download complete opens where its own progress window was: the title bar
    /// stays where the user saw it.
    #[test]
    fn download_complete_takes_its_progress_windows_place_in_the_cascade() {
        for rtl in [false, true] {
            let desk = Desk::one(1920.0, 1080.0, 1.0, rtl);
            let w = desk.open_many(3, "progress", PROGRESS);
            stack_after(
                &desk.ctx,
                "complete-7",
                egui::Id::unique(("desk", "progress", 1_usize)),
            );
            let done = egui::Id::unique(("dialog-pos", "complete-7"));
            let r = desk.open(done, "complete", COMPLETE);
            assert_eq!(r.min, w[1].min, "rtl {rtl}");
        }
    }

    /// A kind of window the user moved near the screen's edge: the next ones begin there, inside
    /// the screen and apart; the kind they never moved still begins over the main window.
    #[test]
    fn the_cascade_begins_where_the_user_left_a_window_near_an_edge() {
        for rtl in [false, true] {
            let desk = Desk::one(1366.0, 768.0, 1.0, rtl);
            let (_, whole) = desk.size(PROGRESS);
            let corner = desk.areas[0].max - whole - vec2(5.0, 5.0);
            let at = egui::pos2(if rtl { 5.0 } else { corner.x }, corner.y);
            seed_download_places(
                &desk.ctx,
                &[("progress".to_owned(), [at.x as i32, at.y as i32])],
            );
            let first = desk.centred(COMPLETE);
            let done = desk.open_many(1, "complete", COMPLETE);
            assert!(
                (done[0].min - first).length() <= 1.5,
                "never moved: over the main window, not {:?}",
                done[0].min
            );
            let w = desk.open_many(8, "progress", PROGRESS);
            assert_eq!(w[0].min, at, "rtl {rtl}");
            desk.assert_apart(&w, "near the corner");
            desk.assert_titles_show(&w, "near the corner");
        }
    }

    /// Windows frames a window smaller than MDM reckoned: in the cascade it stays where it was put,
    /// its title bar in line with the others', and the next one is a step from it.
    #[cfg(windows)]
    #[test]
    fn a_cascaded_window_keeps_its_corner_once_framed() {
        for rtl in [false, true] {
            let desk = Desk::one(1920.0, 1080.0, 1.25, rtl);
            let screens = [crate::scale::Screen {
                rect: egui::Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0)),
                work: desk.areas[0],
            }];
            let framed = |k: usize| {
                let key = egui::Id::unique(("desk", "progress", k));
                let r = desk.open(key, "progress", PROGRESS);
                let real = egui::Rect::from_min_size(r.min, r.size() - vec2(12.0, 9.0));
                let at = Stack::settle(&desk.ctx, key, real, desk.areas[0], &screens).unwrap();
                assert!((at - r.min).length() <= 1.0, "{k}: {at:?}, not {:?}", r.min);
                at
            };
            let (a, b, c) = (framed(0), framed(1), framed(2));
            let step = vec2(if rtl { -desk.step() } else { desk.step() }, desk.step());
            assert_eq!((b - a, c - b), (step, step), "rtl {rtl}");
        }
    }

    /// Side by side, chosen in Options: from the bottom corner, none over another.
    #[test]
    fn side_by_side_keeps_download_windows_whole_in_the_corner() {
        for (rtl, corner_x) in [(false, 1912.0), (true, 8.0)] {
            let desk = Desk::one(1920.0, 1080.0, 1.0, rtl);
            publish_stacking(&desk.ctx, true);
            let w = desk.open_many(8, "complete", COMPLETE);
            desk.assert_apart(&w, "side by side");
            let edge = if rtl { w[0].min.x } else { w[0].max.x };
            assert_eq!((edge, w[0].max.y), (corner_x, 1024.0));
            for (i, r) in w.iter().enumerate() {
                assert!(crate::scale::apart(*r, &w[..i], 8.0), "{i}: {r:?}");
            }
        }
    }

    /// #2728: a download window the user moved: the next window of its kind opens where they
    /// moved it (a step further for each one there already), side by side or not, after a restart
    /// too; a kind never moved still opens where it did.
    #[test]
    fn a_download_window_opens_where_the_user_last_moved_one() {
        let main = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), vec2(800.0, 600.0));
        let fresh = |stack: bool| {
            let ctx = egui::Context::default();
            // The main window's screen, as the system says it: where no work area is known
            // (macOS, a test without a desktop), a remembered place is used only on that screen.
            let mut input = egui::RawInput::default();
            input
                .viewports
                .entry(ViewportId::ROOT)
                .or_default()
                .monitor_size = Some(vec2(1920.0, 1080.0));
            ctx.run_ui(input, |_| {}).textures_delta.clear();
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique(MAIN_RECT), (main, 1.0_f32)));
            publish_stacking(&ctx, stack);
            ctx
        };
        let progress = |ctx: &egui::Context, name: &str| {
            place(
                ctx,
                egui::Id::unique(name),
                [548.0, 412.0],
                Some(("progress", 0.0)),
            )
            .unwrap()
        };
        let ctx = fresh(true);
        let a = egui::Id::unique("moved-test-a");
        let first = progress(&ctx, "moved-test-a");
        // Shown where MDM put it, then moved by the user (screen pixels; the scale is 1 here).
        note_download_window_at(&ctx, a, first);
        let moved = egui::pos2(180.0, 120.0);
        note_download_window_at(&ctx, a, moved);
        forget_place(&ctx, a);
        let next = progress(&ctx, "moved-test-b");
        assert_eq!(
            next, moved,
            "the next progress window opens where the last was moved to"
        );
        let along = progress(&ctx, "moved-test-c");
        assert_eq!(
            along,
            moved + vec2(CASCADE_STEP, CASCADE_STEP),
            "one opened beside it a step further, not over it"
        );
        let done = place(
            &ctx,
            egui::Id::unique("moved-test-d"),
            [455.0, 215.0],
            Some(("complete", 0.0)),
        )
        .unwrap();
        assert_ne!(
            done, moved,
            "Download complete was never moved: its own place"
        );
        assert_eq!(
            moved_download_places(&ctx),
            Some(vec![("progress".to_owned(), [180, 120])]),
            "for the settings"
        );
        assert_eq!(moved_download_places(&ctx), None, "once per move");
        // The stack turned off, and after a restart (the settings' places given again).
        let ctx = fresh(false);
        seed_download_places(&ctx, &[("progress".to_owned(), [180, 120])]);
        assert_eq!(progress(&ctx, "moved-test-e"), moved);
        // Its kind from its id: a download's number isn't part of it.
        assert_eq!(download_kind("complete-12"), "complete");
        assert_eq!(download_kind("group-done-3"), "group-done");
    }

    /// #2728 review: where MDM (or the window manager: an X11 frame, macOS) still moves a new
    /// download window after placing it, that is no move of the user's; only one after it settled
    /// is remembered. A new place from MDM (the interface size changed) starts the wait again.
    #[test]
    fn a_download_window_settling_is_not_the_users_move() {
        let main = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), vec2(800.0, 600.0));
        let ctx = egui::Context::default();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(MAIN_RECT), (main, 1.0_f32)));
        publish_stacking(&ctx, true);
        let key = egui::Id::unique("settle-test-a");
        let given = place(&ctx, key, [548.0, 412.0], Some(("progress", 0.0))).unwrap();
        // Shown where MDM put it, then framed by the window manager and put again, within the
        // first passes and the first second: none of it remembered.
        let mut t = 0.0;
        for at in [given, given + vec2(-4.0, -27.0), given + vec2(12.0, 30.0)] {
            follow_at(&ctx, key, at, t, false);
            t += 0.05;
        }
        let settled = given + vec2(12.0, 30.0);
        for _ in 0..FOLLOW_SETTLE_PASSES {
            follow_at(&ctx, key, settled, t, false);
            t += 0.05;
        }
        follow_at(&ctx, key, settled, t + FOLLOW_SETTLE_SECS, false);
        assert_eq!(
            moved_download_places(&ctx),
            None,
            "MDM's and the window manager's own placing saved as the user's move"
        );
        assert_eq!(remembered_place(&ctx, "progress"), None);
        // Then the user moves it: remembered.
        t += FOLLOW_SETTLE_SECS + 0.1;
        let moved = egui::pos2(180.0, 120.0);
        follow_at(&ctx, key, moved, t, false);
        assert_eq!(
            moved_download_places(&ctx),
            Some(vec![("progress".to_owned(), [180, 120])]),
            "the user's move once it settled"
        );
        // The interface size changes: MDM places it again, and the wait starts again.
        // (set_zoom_factor waits for the next pass; this test has none.)
        ctx.options_mut(|o| o.zoom_factor = 1.25);
        place(&ctx, key, [548.0, 412.0], Some(("progress", 0.0))).unwrap();
        follow_at(&ctx, key, egui::pos2(300.0, 200.0), t + 0.1, false);
        follow_at(&ctx, key, egui::pos2(310.0, 230.0), t + 0.2, false);
        assert_eq!(
            moved_download_places(&ctx),
            None,
            "a new place from MDM saved as the user's move"
        );
        // Windows: nothing counts while keep_placed still places it, however long.
        let ctx = egui::Context::default();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(MAIN_RECT), (main, 1.0_f32)));
        let key = egui::Id::unique("settle-test-b");
        let given = place(&ctx, key, [548.0, 412.0], Some(("progress", 0.0))).unwrap();
        for k in 0..20 {
            follow_at(&ctx, key, given + vec2(k as f32 * 5.0, 0.0), k as f64, true);
        }
        assert_eq!(moved_download_places(&ctx), None);
    }

    /// #2728 review: a remembered place flush in a corner of the screen, and three windows of its
    /// kind open at once: each inside the screen, none exactly over another (the cascade steps
    /// back up once the corner stops it).
    #[test]
    fn remembered_windows_in_a_corner_never_open_on_one_another() {
        let area = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1024.0, 728.0));
        let own = vec2(550.0, 474.0);
        let corner = area.max - own;
        for rtl in [false, true] {
            let at = if rtl {
                egui::pos2(0.0, corner.y)
            } else {
                corner
            };
            let mut taken: Vec<egui::Rect> = Vec::new();
            for _ in 0..3 {
                let p = crate::scale::cascaded(at, own, &taken, 28.0, rtl, Some(area));
                assert!(
                    area.contains_rect(egui::Rect::from_min_size(p, own)),
                    "{p:?} leaves the screen (rtl {rtl})"
                );
                assert!(
                    taken.iter().all(|t| t.min != p),
                    "{p:?} over another window: {taken:?} (rtl {rtl})"
                );
                taken.push(egui::Rect::from_min_size(p, own));
            }
            assert_eq!(taken[0].min, at, "the first where it was put");
        }
        // Anywhere else, a step further down for each one there, as before.
        let at = egui::pos2(100.0, 100.0);
        let first = crate::scale::cascaded(at, own, &[], 28.0, false, Some(area));
        let next = crate::scale::cascaded(
            at,
            own,
            &[egui::Rect::from_min_size(first, own)],
            28.0,
            false,
            Some(area),
        );
        assert_eq!((first, next), (at, at + vec2(28.0, 28.0)));
    }

    /// #2728 review: with no work area known (macOS), a remembered place is used only on the main
    /// window's screen: one on a screen unplugged since, or far off, takes the stack's way.
    #[test]
    fn a_remembered_place_off_the_main_screen_is_not_used_without_a_work_area() {
        let main = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), vec2(800.0, 600.0));
        let monitor = vec2(1440.0, 900.0);
        let window =
            |x: f32, y: f32| egui::Rect::from_min_size(egui::pos2(x, y), vec2(550.0, 474.0));
        assert!(on_main_screen(window(600.0, 300.0), main, monitor));
        assert!(!on_main_screen(window(-3000.0, 200.0), main, monitor));
        assert!(!on_main_screen(window(5000.0, 3000.0), main, monitor));
        assert!(
            !on_main_screen(window(1500.0, 100.0), main, monitor),
            "the next screen"
        );
        // Used, it is not moved (nothing to keep it inside).
        let at = egui::pos2(600.0, 300.0);
        assert_eq!(
            crate::scale::cascaded(at, vec2(550.0, 474.0), &[], 28.0, false, None),
            at
        );
    }

    /// #2728 decision: choosing side by side, or over each other again, forgets where download
    /// windows were last moved, for the settings too; saying the same again forgets nothing.
    #[test]
    fn turning_the_stack_on_or_off_forgets_the_moved_places() {
        for start in [true, false] {
            let ctx = egui::Context::default();
            publish_stacking(&ctx, start);
            seed_download_places(&ctx, &[("progress".to_owned(), [180, 120])]);
            publish_stacking(&ctx, start);
            assert_eq!(moved_download_places(&ctx), None);
            assert!(remembered_place(&ctx, "progress").is_some());
            publish_stacking(&ctx, !start);
            assert_eq!(
                moved_download_places(&ctx),
                Some(Vec::new()),
                "for the settings"
            );
            assert_eq!(remembered_place(&ctx, "progress"), None);
            publish_stacking(&ctx, !start);
            assert_eq!(moved_download_places(&ctx), None);
        }
    }

    /// #2848: a window the user resized follows its least size both ways, what the user added
    /// kept, and is never made smaller than it.
    #[test]
    fn a_resized_window_follows_its_least_size() {
        // Made 100 px taller by the user; a row of 31 px comes, then goes.
        let grown = follow_least(
            [500.0, 622.0],
            [500.0, 522.0],
            [500.0, 553.0],
            [500.0, 553.0],
            None,
        );
        assert_eq!(grown, [500.0, 653.0]);
        assert_eq!(
            follow_least(grown, [500.0, 553.0], [500.0, 522.0], [500.0, 522.0], None),
            [500.0, 622.0]
        );
        // At its least: it grows with it, the title bar drawn above the layout counted.
        assert_eq!(
            follow_least(
                [500.0, 552.0],
                [500.0, 522.0],
                [500.0, 553.0],
                least_window([500.0, 553.0], 30.0, None),
                None
            ),
            [500.0, 583.0]
        );
        // Smaller than its least (a size from before): never under it.
        assert_eq!(
            follow_least(
                [400.0, 300.0],
                [500.0, 553.0],
                [500.0, 522.0],
                [500.0, 522.0],
                None
            ),
            [500.0, 522.0]
        );
    }

    /// #2888: on a screen smaller than a resizable window's least size (1366 x 768 at 150 %),
    /// the window can still be made as small as the screen, as a fixed window is (#262): its
    /// least size is the screen's, its least layout scrolls in it, and a row that comes (the
    /// Sound row) doesn't make it larger than the screen. It had a least size larger than the
    /// screen, its bottom rows out of reach.
    #[test]
    fn a_resizable_window_fits_a_small_screen() {
        use crate::scrollbar::THICK;
        // The room scale::room gives on 1366 x 768 at 150 % (the taskbar and the frame off).
        let room = vec2(1366.0, 728.0) / 1.5 - vec2(16.0, 40.0) / 1.5;
        // Download video's least layout with its Sound row, under Metro's drawn title bar.
        let least = [500.0, 545.0];
        let win = least_window(least, 30.0, Some(room));
        assert!(
            win[1] <= room.y,
            "the least window {win:?} is taller than the screen's room {room:?}"
        );
        // Its width keeps the vertical scroll bar's room, as a fixed window's does.
        assert_eq!(win[0], least[0] + THICK);
        // Laid out there: the least layout as it is, scrolled up and down only.
        let laid =
            crate::scale::laid_out(vec2(least[0], least[1]), vec2(win[0], win[1] - 30.0), 1.5);
        assert_eq!(laid, vec2(least[0], least[1]));
        // A row of 31 points comes while it is at that size: it stays inside the screen.
        let grown = follow_least(win, least, [least[0], least[1] + 31.0], win, Some(room));
        assert!(
            grown[1] <= room.y,
            "{grown:?} is taller than the screen's room {room:?}"
        );
        // A screen with room for it: its least as it was, laid out at the size it has.
        assert_eq!(
            least_window(least, 30.0, Some(vec2(1904.0, 1000.0))),
            [500.0, 575.0]
        );
        assert_eq!(
            crate::scale::laid_out(vec2(500.0, 545.0), vec2(700.0, 800.0), 1.0),
            vec2(700.0, 800.0)
        );
    }

    /// #2488: widened by the user, Download File Info's boxes widen by as much and what sits on
    /// their right moves with them; Category keeps its width.
    #[test]
    fn file_info_boxes_widen_with_its_window() {
        let at = FileInfoLayout::desktop(0.0, 0.0, 0.0, 0.0, 0.0);
        let wider = FileInfoLayout::desktop(0.0, 0.0, 0.0, 120.0, 0.0);
        for (a, b) in [
            (at.url, wider.url),
            (at.save, wider.save),
            (at.name, wider.name),
            (at.description, wider.description),
            (at.folder, wider.folder),
        ] {
            assert_eq!(b.width(), a.width() + 120.0);
            assert_eq!(b.left(), a.left());
        }
        assert_eq!(wider.browse.left(), at.browse.left() + 120.0);
        assert_eq!(wider.right, at.right + 120.0);
        assert_eq!(wider.category, at.category);
        assert_eq!(wider.client, at.client, "its least size stays");
    }

    /// #2488: File name has a row of its own under Save to, the same width as URL, and the
    /// window is as much taller; made taller by the user, only the last rows move, to its bottom.
    #[test]
    fn file_info_has_a_file_name_row_and_its_last_rows_follow_its_height() {
        let at = FileInfoLayout::desktop(0.0, 0.0, 0.0, 0.0, 0.0);
        assert_eq!(at.client, [570.0, 234.0 + NAME_ROW]);
        assert_eq!(at.name.top() - at.save.top(), NAME_ROW);
        assert_eq!(at.name.left(), at.save.left());
        assert_eq!(at.name.right(), at.url.right());
        assert!(at.name.bottom() < at.group.unwrap().top());
        let taller = FileInfoLayout::desktop(0.0, 0.0, 0.0, 0.0, 80.0);
        assert_eq!(taller.server.y, at.server.y + 80.0);
        assert_eq!(taller.through.y, at.through.y + 80.0);
        for (a, b) in [
            (at.url, taller.url),
            (at.save, taller.save),
            (at.name, taller.name),
            (at.description, taller.description),
            (at.folder, taller.folder),
        ] {
            assert_eq!(a, b);
        }
        assert_eq!(taller.client, at.client, "its least size stays");
    }

    /// #2488: Save As in two boxes and back: split at the last separator (a root keeps its
    /// own), a name alone has no folder, and a whole path typed in the name's box is taken
    /// as it is.
    #[test]
    fn save_as_splits_into_folder_and_name_and_joins_back() {
        let sep = std::path::MAIN_SEPARATOR;
        let path = format!("Downloads{sep}Video{sep}a b.mp4");
        assert_eq!(
            split_save_as(&path),
            (format!("Downloads{sep}Video"), "a b.mp4".to_owned())
        );
        assert_eq!(
            join_save_as(&format!("Downloads{sep}Video"), "a b.mp4"),
            path
        );
        assert_eq!(split_save_as("a.zip"), (String::new(), "a.zip".to_owned()));
        assert_eq!(join_save_as("", "a.zip"), "a.zip");
        assert_eq!(
            split_save_as("/a.zip"),
            ("/".to_owned(), "a.zip".to_owned())
        );
        assert_eq!(join_save_as("/", "a.zip"), "/a.zip");
        // A folder typed with its last separator: not doubled.
        assert_eq!(
            join_save_as(&format!("x{sep}"), "a.zip"),
            format!("x{sep}a.zip")
        );
        // An empty name: the folder alone, which Start refuses ("Type the file's name").
        assert_eq!(
            split_save_as(&format!("x{sep}")),
            ("x".to_owned(), String::new())
        );
        // A whole path typed in File name.
        assert_eq!(join_save_as("x", "/tmp/b.zip"), "/tmp/b.zip");
        // A relative one goes under the folder.
        assert_eq!(
            join_save_as("x", &format!("Extras{sep}b.zip")),
            format!("x{sep}Extras{sep}b.zip")
        );
        if cfg!(windows) {
            assert_eq!(
                split_save_as(r"C:\a.zip"),
                (r"C:\".to_owned(), "a.zip".to_owned())
            );
            assert_eq!(join_save_as(r"C:\", "a.zip"), r"C:\a.zip");
            assert_eq!(join_save_as("x", r"D:\Films\b.mkv"), r"D:\Films\b.mkv");
            assert_eq!(
                split_save_as("Downloads/Video/a.mp4"),
                ("Downloads/Video".to_owned(), "a.mp4".to_owned())
            );
        } else {
            // A backslash is a name's own character there.
            assert_eq!(
                split_save_as(r"a\b.zip"),
                (String::new(), r"a\b.zip".to_owned())
            );
        }
    }

    /// #2488: in Download File Info, the two boxes show what the Save dialog ("..."), a category
    /// and the folders saved to before give Save As, and what is typed in them is the file the
    /// download is saved as: a name, a folder, and a whole path typed in File name.
    #[test]
    fn download_file_infos_two_boxes_follow_and_make_save_as() {
        let d = tempfile::tempdir().unwrap();
        let (mut fi, _rt) = file_info(d.path(), "report.pdf");
        fi.split.follow(&fi.save_as);
        let shown = |fi: &FileInfo| (resolve_path(&fi.split.folder), fi.split.name.clone());
        assert_eq!(
            shown(&fi),
            (d.path().join("Documents"), "report.pdf".to_owned())
        );
        // The Save dialog's answer.
        let picked = d.path().join("Picked").join("final.pdf");
        fi.set_saved(&picked, false);
        fi.split.follow(&fi.save_as);
        assert_eq!(
            shown(&fi),
            (d.path().join("Picked"), "final.pdf".to_owned())
        );
        // A category's folder.
        fi.set_category(Category::Music);
        fi.split.follow(&fi.save_as);
        assert_eq!(shown(&fi).0, d.path().join("Music"));
        assert_eq!(fi.split.name, "final.pdf");
        // A folder saved to before.
        fi.set_folder(&d.path().join("Old"));
        fi.split.follow(&fi.save_as);
        assert_eq!(shown(&fi).0, d.path().join("Old"));
        // Typed: a name, then a folder.
        fi.split.name = "typed.pdf".into();
        fi.save_as = fi.split.joined();
        assert_eq!(fi.dest(), d.path().join("Old").join("typed.pdf"));
        fi.split.folder = d.path().join("New").display().to_string();
        fi.save_as = fi.split.joined();
        assert_eq!(fi.dest(), d.path().join("New").join("typed.pdf"));
        // A whole path typed in File name, then the box left: both boxes show it.
        let whole = d.path().join("Elsewhere").join("whole.pdf");
        fi.split.name = whole.display().to_string();
        fi.save_as = fi.split.joined();
        assert_eq!(fi.dest(), whole);
        fi.split.settle();
        fi.split.follow(&fi.save_as);
        assert_eq!(
            shown(&fi),
            (d.path().join("Elsewhere"), "whole.pdf".to_owned())
        );
    }

    /// #2488: the boxes follow Save As when something else changes it, keep what is typed in
    /// them while it is, and split again once a box is left.
    #[test]
    fn the_save_as_boxes_follow_and_settle() {
        let sep = std::path::MAIN_SEPARATOR;
        let mut split = SplitSaveAs::default();
        split.follow(&format!("d{sep}a.zip"));
        assert_eq!((split.folder.as_str(), split.name.as_str()), ("d", "a.zip"));
        // A whole path typed in the name: Save As is it, the boxes stay as typed.
        split.name = format!("e{sep}f{sep}b.zip");
        let whole = split.joined();
        assert_eq!(whole, format!("d{sep}e{sep}f{sep}b.zip"));
        split.follow(&whole);
        assert_eq!(split.name, format!("e{sep}f{sep}b.zip"));
        // Left: split where it splits.
        split.settle();
        split.follow(&whole);
        assert_eq!(split.folder, format!("d{sep}e{sep}f"));
        assert_eq!(split.name, "b.zip");
        // Another folder from elsewhere (a category, the folders list): shown at once.
        split.follow(&format!("g{sep}b (1).zip"));
        assert_eq!(
            (split.folder.as_str(), split.name.as_str()),
            ("g", "b (1).zip")
        );
    }

    /// #2661: the delete question says how many finished files go to the system's bin and how many
    /// go for good, and why: the bin can't take them (a drive with none), or the user chose it in
    /// Options.
    #[test]
    fn the_delete_question_says_where_finished_files_go() {
        let bin = if cfg!(windows) {
            "Recycle Bin"
        } else {
            "Trash"
        };
        assert_eq!(
            delete_warning(2, 2, false),
            format!("This also moves 2 finished files to the {bin}.")
        );
        assert_eq!(
            delete_warning(1, 0, false),
            format!("This also deletes 1 finished file for good: the {bin} can't take it.")
        );
        assert_eq!(
            delete_warning(3, 1, false),
            format!(
                "This also moves 1 finished file to the {bin}. This also deletes 2 finished files for good: the {bin} can't take them."
            )
        );
        assert_eq!(
            delete_warning(2, 0, true),
            "This also deletes 2 finished files for good."
        );
    }

    /// Download File Info's labels sit on their boxes' text baselines (the owner saw Category
    /// 3 px above its drop-down's text), and end at one x, a gap before their boxes.
    #[test]
    fn file_info_labels_line_up_with_their_boxes() {
        for (wide, cx, dy) in [(0.0, 0.0, 0.0), (120.0, 60.0, 24.0)] {
            let lay = FileInfoLayout::desktop(wide, cx, dy, 0.0, 0.0);
            for (label, rc) in [
                (lay.url_label, lay.url),
                (lay.category_label, lay.category),
                (lay.save_label, lay.save),
                (lay.name_label, lay.name),
                (lay.description_label, lay.description),
            ] {
                assert_eq!(label.y, winui::baseline_in(rc.top(), rc.height()));
                assert!(label.right);
                assert_eq!(label.x, lay.url_label.x);
                assert_eq!(rc.left() - label.x, 8.0);
            }
            assert_eq!(lay.server_label.y, lay.server.y);
        }
    }

    /// Download File Info's free space: the temporary folder's volume answers, and a folder not
    /// made yet is read through the nearest one above it.
    #[test]
    fn free_space_is_read_for_a_folder_and_one_not_made_yet() {
        let tmp = std::env::temp_dir();
        let free = free_space_at(&tmp).expect("the temporary folder's free space");
        assert!(free > 0);
        let missing = tmp.join("mdm-free-space-not-made").join("deeper");
        assert!(!missing.exists());
        assert!(free_space_at(&missing).is_some());
    }

    /// Download File Info warns as the download's own check would refuse: the file and the
    /// margin kept free beyond it must fit.
    #[test]
    fn a_download_wont_fit_when_it_and_the_margin_are_more_than_the_free_space() {
        let margin = mdm_engine::disk::MARGIN;
        let gb = 1 << 30;
        assert!(!wont_fit(gb, 10 * gb));
        assert!(!wont_fit(gb, gb + margin));
        assert!(wont_fit(gb, gb + margin - 1));
        assert!(wont_fit(4 * gb, gb));
        assert!(wont_fit(u64::MAX, u64::MAX - 1));
        // The engine's check agrees, both ways.
        for (size, free) in [(gb, gb + margin), (gb, gb + margin - 1), (4 * gb, gb)] {
            let volume = mdm_engine::disk::Volume {
                free,
                file_system: String::new(),
            };
            assert_eq!(
                wont_fit(size, free),
                mdm_engine::disk::check(&volume, size).is_err(),
                "{size} in {free}"
            );
        }
    }

    /// The notice says the space the download's own check needs (the file and the margin), not
    /// the file's size alone, and the free space, as the dialog shows sizes.
    #[test]
    fn the_not_enough_space_notice_says_what_the_check_needs() {
        let size = 4u64 << 30;
        let needed = needed_space(size);
        assert_eq!(needed, size + mdm_engine::disk::MARGIN);
        let text = not_enough_space_text(needed, 1 << 30);
        assert!(text.contains(&dialog_size(needed)), "{text}");
        assert!(text.contains(&dialog_size(1 << 30)), "{text}");
        // Just over the file but under the margin: refused, and the notice's number is more
        // than what's free.
        let free = size + mdm_engine::disk::MARGIN / 2;
        assert!(wont_fit(size, free) && needed_space(size) > free);
    }

    /// #1682: Preview makes its link and removes it by its name; a file of the user's in a
    /// `.mdm-preview` folder is never touched, and the folder goes only once empty.
    #[test]
    fn preview_removes_only_what_it_made() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("Film.mkv");
        let part = mdm_engine::naming::part_path(&file);
        std::fs::write(&part, b"part").unwrap();
        let theirs = d.path().join(PREVIEW_DIR).join("Mine.txt");
        std::fs::create_dir_all(theirs.parent().unwrap()).unwrap();
        std::fs::write(&theirs, b"keep").unwrap();
        let link = preview_link(&part, &file).unwrap();
        assert_eq!(Some(link.clone()), preview_link_of(&file));
        assert_eq!(std::fs::read(&link).unwrap(), b"part");
        // Again (a second Preview): its own link made anew, the other file still there.
        assert!(preview_link(&part, &file).is_some());
        assert!(!clear_preview_leftover(&link));
        assert!(!link.exists() && part.exists());
        assert_eq!(std::fs::read(&theirs).unwrap(), b"keep");
        std::fs::remove_file(&theirs).unwrap();
        assert!(!clear_preview_leftover(&link));
        assert!(
            !d.path().join(PREVIEW_DIR).exists(),
            "the empty folder goes"
        );
        // A name Preview never makes is never removed, whatever the list says.
        let other = d.path().join("Notes.txt");
        std::fs::write(&other, b"keep").unwrap();
        assert!(!clear_preview_leftover(&other));
        assert!(other.exists());
    }

    /// #1964: certificate detail lines sanitize bidi override characters, C0/C1 controls,
    /// and cap long fields before showing them in the Security Alert dialog.
    #[test]
    fn cert_detail_lines_sanitizes_bidi_and_caps_long_values() {
        let mut ca_params = rcgen::CertificateParams::new(Vec::new()).unwrap();
        ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        ca_params
            .distinguished_name
            .push(rcgen::DnType::CommonName, "Evil\u{202A}CA\0");
        let ca_key = rcgen::KeyPair::generate().unwrap();
        let issuer = rcgen::Issuer::new(ca_params, &ca_key);

        let long_san = format!("{}.example.com", "a".repeat(120));
        let mut leaf_params = rcgen::CertificateParams::new(vec![long_san.clone()]).unwrap();
        leaf_params
            .distinguished_name
            .push(rcgen::DnType::CommonName, "bad\u{202E}domain.com");
        leaf_params.not_before = rcgen::date_time_ymd(2025, 1, 1);
        leaf_params.not_after = rcgen::date_time_ymd(2026, 1, 1);
        let leaf_key = rcgen::KeyPair::generate().unwrap();
        let leaf = leaf_params.signed_by(&leaf_key, &issuer).unwrap();

        let details = mdm_engine::tls::inspect_cert(leaf.der().as_ref());
        let info = mdm_engine::CertInfo {
            host: "bad.example.com".into(),
            port: 443,
            sha256: "00".repeat(32),
            problem: mdm_engine::CertProblem::WrongName,
            expired_since: None,
            self_signed: details.self_signed,
            issuer: details.issuer,
            subject_cn: details.subject_cn,
            san: details.san,
            not_before: details.not_before,
            not_after: details.not_after,
        };

        let lines = cert_detail_lines(&info);
        // Issuer: "EvilCA" without bidi chars or NULs, wrapped in ltr
        assert!(lines.iter().any(|(l, c)| l.contains("EvilCA")
            && !l.contains('\u{202A}')
            && !l.contains('\0')
            && *c == winui::TEXT()));
        // CN: "baddomain.com" without \u{202E}, highlighted red for WrongName
        assert!(lines.iter().any(|(l, c)| l.contains("baddomain.com")
            && !l.contains('\u{202E}')
            && *c == winui::ERROR()));
        // SAN: capped at 100 characters with ellipsis, highlighted red for WrongName
        assert!(
            lines
                .iter()
                .any(|(l, c)| l.contains('…') && !l.contains(&long_san) && *c == winui::ERROR())
        );
        // Validity: present with normal text color
        assert!(
            lines
                .iter()
                .any(|(l, c)| l.contains("2025-01-01 – 2026-01-01") && *c == winui::TEXT())
        );

        // Also test Untrusted problem highlights Issuer
        let mut untrusted_info = info.clone();
        untrusted_info.problem = mdm_engine::CertProblem::Untrusted;
        let untrusted_lines = cert_detail_lines(&untrusted_info);
        assert!(
            untrusted_lines
                .iter()
                .any(|(l, c)| l.contains("EvilCA") && *c == winui::ERROR())
        );

        // Also test Expired problem highlights Validity
        let mut expired_info = info;
        expired_info.problem = mdm_engine::CertProblem::Expired;
        let expired_lines = cert_detail_lines(&expired_info);
        assert!(
            expired_lines
                .iter()
                .any(|(l, c)| l.contains("Validity:") && *c == winui::ERROR())
        );
    }

    /// #2008, #3611: Download later's queue list shows each queue's own icon, the one it has in
    /// the list, the Categories pane and the Scheduler.
    #[test]
    fn each_queue_in_the_pick_has_its_own_icon() {
        use crate::queue::QueueMark::{Main, Own, Sync};
        let q = QueueChoices::new(vec![
            ("Main".into(), false),
            ("Sync".into(), true),
            ("Tonight".into(), false),
        ]);
        assert_eq!(q.names, ["Main", "Sync", "Tonight"]);
        let icon = |m| winui::ItemIcon::Shell(crate::chrome::IconKey::Queue(m));
        assert!(q.icons == [icon(Main), icon(Sync), icon(Own(0))]);
    }

    /// #1741: the first Download File Info is the window it always was; the others are
    /// numbered (their ids and titles, which Windows finds them by), each a cascade step
    /// further, and a closed one's number goes to the next.
    #[test]
    fn several_windows_of_a_kind_are_numbered() {
        assert_eq!(Nth::FIRST.id(FILE_INFO), "file-info");
        assert_eq!(Nth(3).id(FILE_INFO), "file-info-3");
        // (Not a literal in the call: the catalog's extractor would take it for a text.)
        let title = ["Download File", " Info"].concat();
        assert_eq!(Nth::FIRST.title(&title), "Download File Info");
        assert_eq!(Nth(2).title(&title), "Download File Info (2)");
        assert!(is_file_info("file-info") && is_file_info("file-info-12"));
        // Its pickers and drop lists are no Download File Info windows.
        assert!(!is_file_info("file-info-save-as") && !is_file_info("file-info-"));
        assert_eq!(Nth::free([]), Nth(1));
        assert_eq!(Nth::free([Nth(1), Nth(2), Nth(3)]), Nth(4));
        assert_eq!(Nth::free([Nth(1), Nth(3)]), Nth(2));
        assert_eq!(Nth::free([Nth(2)]), Nth(1));
        let ctx = egui::Context::default();
        let key = egui::Id::unique("cascade-test");
        assert_eq!(cascade_offset(&ctx, key), egui::Vec2::ZERO, "the first");
        ctx.data_mut(|d| d.insert_temp(key.with("cascade"), Nth(3).cascade()));
        let step = cascade_offset(&ctx, key);
        assert_eq!(step.y, 2.0 * CASCADE_STEP);
        assert_eq!(step.x.abs(), 2.0 * CASCADE_STEP);
    }

    /// Every window comes to the front through `focus` (#1645): egui's `Focus` command, which
    /// winit carries out on Windows with a made-up Alt key press heard by the whole system, is
    /// sent from nowhere else in the app's sources.
    #[test]
    fn windows_come_forward_only_through_focus() {
        // Split, so this test's own line isn't one.
        let command = ["ViewportCommand", "::Focus"].concat();
        let mut found = Vec::new();
        let mut dirs = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                let Ok(src) = std::fs::read_to_string(&path) else {
                    continue;
                };
                for (n, line) in src.lines().enumerate() {
                    let code = line.split("//").next().unwrap_or_default();
                    if code.contains(&command) {
                        found.push(format!("{}:{}", path.display(), n + 1));
                    }
                }
            }
        }
        // The one in `focus` itself, for Linux and macOS.
        assert_eq!(
            found.len(),
            1,
            "Focus sent outside dialogs::focus: {found:?}"
        );
        assert!(found[0].contains("dialogs.rs"), "{found:?}");
    }

    /// Asked to bring a window forward (Windows), `focus` keeps it once, however often it is
    /// asked before the window shows, and lets it go once its time is up.
    #[cfg(windows)]
    #[test]
    fn focus_keeps_each_window_once_until_its_time_is_up() {
        let ctx = egui::Context::default();
        let vid = ViewportId::from_hash_of("focus-test");
        let asked = |ctx: &egui::Context| {
            ctx.data(|d| {
                d.get_temp::<Vec<(ViewportId, std::time::Instant)>>(egui::Id::unique(FOCUS_ASKED))
            })
            .unwrap_or_default()
        };
        focus(&ctx, vid);
        focus(&ctx, vid);
        assert_eq!(asked(&ctx).len(), 1);
        // No such window: still asked while there is time.
        focus_pending(&ctx);
        assert_eq!(asked(&ctx).len(), 1);
        ctx.data_mut(|d| {
            d.insert_temp(
                egui::Id::unique(FOCUS_ASKED),
                vec![(vid, std::time::Instant::now())],
            )
        });
        focus_pending(&ctx);
        assert!(asked(&ctx).is_empty());
    }

    /// A dialog that opened over the browser stays on its own for as long as it is open, even
    /// once it is the window in front (its frame applied again at a new size); the next opening
    /// asks again.
    #[cfg(windows)]
    #[test]
    fn a_dialog_is_owned_or_not_once_per_opening() {
        let ctx = egui::Context::default();
        let key = egui::Id::unique("owned-test");
        assert!(
            !owned_by_main(&ctx, key, || false),
            "over the browser: on its own"
        );
        assert!(
            !owned_by_main(&ctx, key, || true),
            "in front now, still on its own"
        );
        forget_window(&ctx, ViewportId::from_hash_of("owned-test"), key);
        assert!(owned_by_main(&ctx, key, || true), "opened from MDM: owned");
        assert!(owned_by_main(&ctx, key, || panic!("asked again")));
    }

    /// #440: Download File Info behind the Create folder question ended without a closing pass,
    /// and the next one opened as a new, hidden window that was never told to show: later
    /// downloads waited behind it for good.
    #[test]
    fn a_dialog_gone_without_a_closing_pass_shows_when_it_opens_again() {
        egui::Context::set_immediate_viewport_renderer(move |ctx, viewport| {
            let input = egui::RawInput {
                viewport_id: viewport.ids.this,
                viewports: std::iter::once((viewport.ids.this, egui::ViewportInfo::default()))
                    .collect(),
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(300.0, 200.0))),
                ..Default::default()
            };
            let mut ui_cb = viewport.viewport_ui_cb;
            let mut out = ctx.run_ui(input, |ui| ui_cb(ui));
            out.textures_delta.clear();
        });
        // A test-only title, kept out of the catalog (extract.py reads literal titles).
        let title = String::from("test window 440");
        let title = title.as_str();
        let id = "test-440";
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(false);
        // A pass of the main window with the dialog (or not); whether it was told to show.
        let pass = |open: bool| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                if open {
                    let _ = window(
                        ui.ctx(),
                        id,
                        title,
                        [300.0, 200.0],
                        false,
                        egui::Color32::LIGHT_GRAY,
                        |_, _| Outcome::<()>::Open,
                    );
                }
            });
            out.textures_delta.clear();
            out.viewport_output
                .get(&ViewportId::from_hash_of(id))
                .is_some_and(|o| {
                    o.commands
                        .iter()
                        .any(|c| matches!(c, egui::ViewportCommand::Visible(true)))
                })
        };
        assert!(
            !pass(true),
            "the first frame only gives the window its theme"
        );
        assert!(pass(true), "the second frame shows it");
        assert!(!pass(true));
        // The dialog ended while its window was open (no pass with the Outcome that closes it),
        // and a pass without it: egui destroys that window.
        assert!(!pass(false));
        // Opened again: a new window.
        assert!(!pass(true), "again, first its theme");
        assert!(pass(true), "and then it is shown");
        assert!(!pass(true));
    }

    /// #3615, #3341: a dialog the user resizes says it is one (X11), or opens at a fixed size and
    /// is resized once it is on the screen (Wayland), so that tiling window managers float it. The
    /// next opening starts over, also when the last one ended without a closing pass.
    #[test]
    fn a_dialog_the_user_resizes_floats_on_tiling_window_managers() {
        egui::Context::set_immediate_viewport_renderer(move |ctx, viewport| {
            let input = egui::RawInput {
                viewport_id: viewport.ids.this,
                viewports: std::iter::once((viewport.ids.this, egui::ViewportInfo::default()))
                    .collect(),
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(300.0, 200.0))),
                ..Default::default()
            };
            let mut ui_cb = viewport.viewport_ui_cb;
            let mut out = ctx.run_ui(input, |ui| ui_cb(ui));
            out.textures_delta.clear();
        });
        // A test-only title, kept out of the catalog (extract.py reads literal titles).
        let title = String::from("test window 3615");
        let title = title.as_str();
        let id = "test-3615";
        // A pass with the dialog (or not): its window as built then.
        let pass = |ctx: &egui::Context, open: bool| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                if open {
                    let _ = sizable_window(
                        ui.ctx(),
                        id,
                        title,
                        [200.0, 100.0],
                        [300.0, 200.0],
                        false,
                        egui::Color32::LIGHT_GRAY,
                        |_, _, _| Outcome::<()>::Open,
                    );
                }
            });
            out.textures_delta.clear();
            out.viewport_output
                .remove(&ViewportId::from_hash_of(id))
                .map(|o| o.builder)
        };
        let new_context = || {
            let ctx = egui::Context::default();
            ctx.set_embed_viewports(false);
            ctx
        };

        TEST_PROTOCOL.set(Some(Protocol::X11));
        let ctx = new_context();
        for n in 1..=4 {
            let b = pass(&ctx, true).unwrap();
            assert_eq!(b.window_type, Some(egui::X11WindowType::Dialog), "pass {n}");
            assert_eq!(b.resizable, Some(true), "pass {n}");
            assert_eq!(b.min_inner_size, Some(vec2(200.0, 100.0)), "pass {n}");
        }

        TEST_PROTOCOL.set(Some(Protocol::Wayland));
        let ctx = new_context();
        for opening in 1..=2 {
            for n in 1..=5 {
                let b = pass(&ctx, true).unwrap();
                // Painted in the first pass, told to show in the second.
                let mapped = n > 2;
                let what = format!("opening {opening}, pass {n}");
                assert_eq!(b.resizable, Some(mapped), "{what}");
                assert_eq!(
                    b.min_inner_size,
                    mapped.then_some(vec2(200.0, 100.0)),
                    "{what}"
                );
                assert_eq!(
                    b.max_inner_size,
                    mapped.then_some(egui::Vec2::INFINITY),
                    "{what}"
                );
            }
            // Gone without a closing pass.
            assert!(pass(&ctx, false).is_none());
        }

        // Windows and macOS: as it was.
        TEST_PROTOCOL.set(None);
        let b = pass(&new_context(), true).unwrap();
        assert_eq!((b.window_type, b.resizable), (None, Some(true)));
    }

    /// #394: the question's answers: Enter ("Yes", the default) cancels the waiting ones too,
    /// Escape ("No") skips this one alone, and with no answer nothing is decided.
    #[test]
    fn cancel_waiting_answers_enter_escape_and_nothing() {
        // The key a pass presses, delivered to the window that renders the question (a
        // thread-local: the renderer is global, and another test's window must see no key).
        thread_local! {
            static KEY: std::cell::Cell<Option<egui::Key>> = const { std::cell::Cell::new(None) };
        }
        egui::Context::set_immediate_viewport_renderer(move |ctx, viewport| {
            let events = KEY.with(|k| {
                k.take().map(|key| {
                    vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::default(),
                    }]
                })
            });
            let input = egui::RawInput {
                viewport_id: viewport.ids.this,
                events: events.unwrap_or_default(),
                viewports: std::iter::once((viewport.ids.this, egui::ViewportInfo::default()))
                    .collect(),
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(400.0, 120.0))),
                ..Default::default()
            };
            let mut ui_cb = viewport.viewport_ui_cb;
            let mut out = ctx.run_ui(input, |ui| ui_cb(ui));
            out.textures_delta.clear();
        });
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(false);
        // A pass of the question, with a key pressed in it (or not); the answer it gave.
        let pass = |key: Option<egui::Key>, answer: &std::cell::Cell<Option<Outcome<bool>>>| {
            KEY.with(|k| k.set(key));
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                answer.set(Some(cancel_waiting(ui.ctx(), 2, Nth::FIRST)));
            });
            out.textures_delta.clear();
            answer.take()
        };
        let answer = std::cell::Cell::new(None);
        assert!(matches!(pass(None, &answer), Some(Outcome::Open)));
        assert!(matches!(
            pass(Some(egui::Key::Enter), &answer),
            Some(Outcome::Done(true))
        ));
        // Opened again: a new question.
        assert!(matches!(pass(None, &answer), Some(Outcome::Open)));
        assert!(matches!(
            pass(Some(egui::Key::Escape), &answer),
            Some(Outcome::Done(false))
        ));
    }

    /// Add URL opens and its address box takes the focus, frame after frame, without the app
    /// hanging (0.2.2 froze here: an editable drop-down asked egui's context inside its lock).
    #[test]
    fn add_url_opens_and_takes_the_focus() {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for (address, history) in [
                ("", vec![]),
                ("https://example.com/file.zip", vec![]),
                (
                    "https://example.com/file.zip",
                    vec!["https://a.example/x.zip".to_owned()],
                ),
            ] {
                let ctx = egui::Context::default();
                let mut dlg = AddUrl {
                    address: address.to_owned(),
                    history,
                    ..AddUrl::default()
                };
                for _ in 0..6 {
                    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                        let _ = dlg.show(ui.ctx(), |_| None);
                    });
                    out.textures_delta.clear();
                }
            }
            tx.send(()).unwrap();
        });
        rx.recv_timeout(std::time::Duration::from_secs(20))
            .expect("Add URL hung");
    }

    /// #812: Left / Right in Add URL's Address box move its caret, and the focus stays in the
    /// box, not on OK beside it (Save As in Download File Info keeps them the same way,
    /// `winui::keep_edit_keys`). With addresses entered before, as Up / Down step through them.
    #[test]
    fn add_url_left_and_right_stay_in_the_address_box() {
        let ctx = egui::Context::default();
        let mut dlg = AddUrl {
            address: "https://example.com/file.zip".to_owned(),
            history: vec!["https://a.example/x.zip".to_owned()],
            ..AddUrl::default()
        };
        let mut frame = |key: Option<egui::Key>| {
            let events = key
                .map(|key| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::default(),
                })
                .into_iter()
                .collect();
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let _ = dlg.show(ui.ctx(), |_| None);
            });
            out.textures_delta.clear();
        };
        for _ in 0..4 {
            frame(None);
        }
        let in_box = ctx.memory(|m| m.focused());
        assert!(in_box.is_some(), "the Address box has the focus");
        for key in [
            egui::Key::ArrowRight,
            egui::Key::ArrowLeft,
            egui::Key::ArrowRight,
        ] {
            frame(Some(key));
            frame(None);
            assert_eq!(
                ctx.memory(|m| m.focused()),
                in_box,
                "{key:?} keeps the focus in the box"
            );
        }
    }

    /// #661: Add URL asks for the clipboard as it opens and draws its frames without waiting for
    /// the answer, even from a clipboard owner that never answers; the link fills the box on the
    /// frame it comes, the caret after it as when it opens with it, and never a box typed in.
    #[test]
    fn add_url_never_waits_for_the_clipboard() {
        use std::time::{Duration, Instant};
        let (release, stuck) = std::sync::mpsc::channel::<()>();
        let stuck = std::sync::Mutex::new(stuck);
        let reader: &'static crate::clipboard::Reader =
            Box::leak(Box::new(crate::clipboard::Reader::new(
                move || {
                    let _ = stuck.lock().unwrap().recv();
                    crate::clipboard::Read::Text(
                        " https://late.example/a.zip
"
                        .to_owned(),
                    )
                },
                || {},
            )));
        let ctx = egui::Context::default();
        let frame = |dlg: &mut AddUrl, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let _ = dlg.show(ui.ctx(), |_| None);
            });
            out.textures_delta.clear();
        };
        let mut dlg = AddUrl {
            clip: crate::clipboard::Prefill::ask_of(reader),
            ..AddUrl::default()
        };
        let mut typed = AddUrl {
            clip: crate::clipboard::Prefill::ask_of(reader),
            ..AddUrl::default()
        };
        let started = Instant::now();
        for _ in 0..10 {
            frame(&mut dlg, vec![]);
        }
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "10 frames took {:?}",
            started.elapsed()
        );
        assert!(dlg.address.is_empty(), "nothing yet");
        typed.address = "https://typed.example/b.zip".into();
        drop(release);
        let until = Instant::now() + Duration::from_secs(5);
        while dlg.address.is_empty() && Instant::now() < until {
            frame(&mut dlg, vec![]);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(dlg.address, "https://late.example/a.zip");
        // The caret is at its end, as in a box that opened with it: typing goes after it.
        frame(&mut dlg, vec![]);
        frame(&mut dlg, vec![egui::Event::Text("x".into())]);
        assert_eq!(dlg.address, "https://late.example/a.zipx");
        while typed.clip.pending() && Instant::now() < until {
            frame(&mut typed, vec![]);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(!typed.clip.pending(), "answered");
        assert_eq!(typed.address, "https://typed.example/b.zip", "typed: kept");
    }

    #[test]
    fn add_url_takes_only_an_address_it_downloads_from_the_clipboard() {
        let fill = |clip: &str| {
            let mut d = AddUrl::default();
            d.fill_from_clipboard(clip);
            d.address
        };
        assert_eq!(
            fill(
                " https://a.example/f.zip 
"
            ),
            "https://a.example/f.zip"
        );
        assert_eq!(fill("magnet:?xt=urn:btih:ab"), "magnet:?xt=urn:btih:ab");
        assert_eq!(fill("some words"), "");
        assert_eq!(fill("mailto:a@b.example"), "");
        // #1782: a wrapped link is shown as the address inside it; one with nothing MDM
        // downloads inside is not taken.
        assert_eq!(
            fill("thunder://QUFodHRwOi8vZGwuZXhhbXBsZS5jb20vZmlsZXMvc2V0dXAuZXhlWlo="),
            "http://dl.example.com/files/setup.exe"
        );
        assert_eq!(
            fill("QQDL://ZnRwOi8vZnRwLmV4YW1wbGUuY29tL3B1Yi9kaXNrMS5pc28="),
            "ftp://ftp.example.com/pub/disk1.iso"
        );
        assert_eq!(
            fill("thunder://ZnRwOi8vZnRwLmV4YW1wbGUuY29tL3B1Yi9kaXNrMS5pc28="),
            ""
        );
        assert_eq!(fill("flashget://not*base64"), "");
    }

    /// #511: an address with an Options → Sites Logins entry shows that login in "Use
    /// authorization" (the match the download uses), follows the address while left as filled,
    /// and keeps a login typed in the box. OK hands on only a login of the user's own.
    #[test]
    fn add_url_shows_the_sites_logins_entry_for_its_address() {
        // A made-up login; asserts don't print it.
        const PASS: &str = "dummy-pass";
        let settings = crate::settings::Settings {
            site_logins: vec![(
                "files.example.com/private".into(),
                "demo".into(),
                PASS.into(),
            )],
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let mut dlg = AddUrl {
            address: "https://files.example.com/private/x.zip".into(),
            ..AddUrl::default()
        };
        let pass = |dlg: &mut AddUrl| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let _ = dlg.show(ui.ctx(), |u| settings.site_login(u));
            });
            out.textures_delta.clear();
        };
        pass(&mut dlg);
        assert!(dlg.auth, "Use authorization is ticked");
        assert_eq!(dlg.login, "demo");
        assert!(dlg.password == PASS, "the password is the saved one");
        assert!(dlg.typed_login().is_none(), "the download follows Options");

        // Another address: the box filled from Options empties again.
        dlg.address = "https://files.example.com/public/x.zip".into();
        pass(&mut dlg);
        assert!(!dlg.auth);
        assert!(dlg.login.is_empty() && dlg.password.is_empty());

        // Back to the address, then a login typed over it: kept, and handed on.
        dlg.address = "https://files.example.com/private/y.zip".into();
        pass(&mut dlg);
        assert!(dlg.auth && dlg.login == "demo");
        dlg.login = "someone".into();
        dlg.address = "https://files.example.com/public/y.zip".into();
        pass(&mut dlg);
        assert!(dlg.auth && dlg.login == "someone", "a typed login stays");
        assert_eq!(dlg.typed_login().map(|l| l.0).as_deref(), Some("someone"));
    }

    /// #207: a dialog closed by the window manager (its title bar's ×) is painted in the pass
    /// that closes it. The dialog's window is rendered as eframe renders it: its own pass, after
    /// the window was cleared to transparent black. A pass that painted nothing left the window
    /// black on screen until it was destroyed (seconds, on Linux).
    #[test]
    fn a_dialog_closed_by_the_window_manager_is_painted_in_its_last_pass() {
        use std::cell::{Cell, RefCell};
        use std::rc::Rc;

        let close = Rc::new(Cell::new(false));
        // How many shapes each pass of the dialog's window painted.
        let painted = Rc::new(RefCell::new(Vec::new()));
        {
            let (close, painted) = (close.clone(), painted.clone());
            egui::Context::set_immediate_viewport_renderer(move |ctx, viewport| {
                let mut info = egui::ViewportInfo::default();
                if close.get() {
                    info.events.push(egui::ViewportEvent::Close);
                }
                let input = egui::RawInput {
                    viewport_id: viewport.ids.this,
                    viewports: std::iter::once((viewport.ids.this, info)).collect(),
                    screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(300.0, 200.0))),
                    ..Default::default()
                };
                let mut ui_cb = viewport.viewport_ui_cb;
                let mut out = ctx.run_ui(input, |ui| ui_cb(ui));
                out.textures_delta.clear();
                painted.borrow_mut().push(out.shapes.len());
            });
        }
        // A test-only title, kept out of the catalog (extract.py reads literal titles).
        let title = String::from("test window");
        let title = title.as_str();
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(false);
        let pass = |closing: bool| {
            close.set(closing);
            let mut outcome = None;
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                outcome = Some(window(
                    ui.ctx(),
                    "test-207",
                    title,
                    [300.0, 200.0],
                    false,
                    egui::Color32::LIGHT_GRAY,
                    |ui, origin| {
                        ui.painter().text(
                            origin + vec2(10.0, 10.0),
                            egui::Align2::LEFT_TOP,
                            "Mister Download Manager",
                            egui::FontId::proportional(12.0),
                            egui::Color32::BLACK,
                        );
                        Outcome::<()>::Open
                    },
                ));
            });
            out.textures_delta.clear();
            outcome.unwrap()
        };
        assert!(matches!(pass(false), Outcome::Open));
        assert!(matches!(pass(true), Outcome::Closed));
        let painted = painted.borrow();
        assert_eq!(
            painted.len(),
            2,
            "the dialog's window rendered once per pass"
        );
        assert!(painted[0] > 0, "the open dialog painted nothing");
        assert_eq!(
            painted[1], painted[0],
            "the pass that closes the dialog paints it as the one before"
        );
    }

    /// A look at the disk that waits until the test lets it go (a sleeping drive, a network
    /// folder that answers late); then answers as the engine would on `taken` names.
    fn slow_look(taken: &'static [&'static str]) -> (Look, std::sync::mpsc::Sender<()>) {
        let (release, stuck) = std::sync::mpsc::channel::<()>();
        let stuck = Mutex::new(stuck);
        let look: Look = Arc::new(move |ask: &PlaceAsk| {
            // Released once: every look after it answers at once.
            let _ = stuck.lock().unwrap().recv();
            let mut name = ask.name.clone();
            if ask.number {
                let (stem, ext) = ask.name.rsplit_once('.').unwrap_or((ask.name.as_str(), ""));
                let ext = if ext.is_empty() {
                    String::new()
                } else {
                    format!(".{ext}")
                };
                let mut n = 0;
                while taken.contains(&name.as_str()) {
                    n += 1;
                    name = format!("{stem} ({n}){ext}");
                }
            }
            Found {
                dest: ask.dir.join(name),
                folder: true,
            }
        });
        (look, release)
    }

    /// Wait (at most 5 s) until `place` answers for `save_as`.
    fn answered(place: &mut SaveAsPlace, save_as: &mut String) -> Option<bool> {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < until {
            if let Some(there) = place.follow(save_as) {
                return Some(there);
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        None
    }

    /// #743: a disk that doesn't answer holds up no frame of Download File Info. Save As shows
    /// the name as given (no " (1)": not known yet), and takes the free numbered one when the
    /// answer comes at last.
    #[test]
    fn a_disk_that_never_answers_holds_up_no_frame() {
        let dir = std::env::temp_dir().join("mdm-743-slow");
        let (look, release) = slow_look(&["a.zip"]);
        let mut place = SaveAsPlace::with(look, None);
        let started = std::time::Instant::now();
        let mut save_as = place.name_in(&dir, "a.zip");
        assert_eq!(save_as, display_path(&dir.join("a.zip")), "the guess");
        for _ in 0..1000 {
            assert_eq!(place.follow(&mut save_as), None);
            assert_eq!(place.folder(&mut save_as), None, "not known yet");
        }
        assert!(
            started.elapsed() < std::time::Duration::from_millis(500),
            "{:?} for 1000 frames",
            started.elapsed()
        );
        assert_eq!(save_as, display_path(&dir.join("a.zip")), "still the guess");
        // The disk answers: the name is taken there.
        drop(release);
        assert_eq!(answered(&mut place, &mut save_as), Some(true));
        assert_eq!(save_as, display_path(&dir.join("a (1).zip")));
        // Asked once: the next frames keep it.
        assert_eq!(place.folder(&mut save_as), Some(true));
        assert_eq!(save_as, display_path(&dir.join("a (1).zip")));
    }

    /// An answer comes for the text it was asked for only: Save As typed over meanwhile keeps
    /// what was typed, and a new name asked for (another folder) drops the old question's.
    #[test]
    fn a_late_answer_never_replaces_what_was_typed_or_picked_since() {
        let dir = std::env::temp_dir().join("mdm-743-typed");
        let (look, release) = slow_look(&["a.zip", "b.zip"]);
        let mut place = SaveAsPlace::with(look, None);
        let _guess = place.name_in(&dir, "a.zip");
        // Typed over before the disk answered.
        let mut save_as = display_path(&dir.join("mine.zip"));
        drop(release);
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert_eq!(place.follow(&mut save_as), None);
        assert_eq!(save_as, display_path(&dir.join("mine.zip")), "typed: kept");
        // Typed text has its folder looked at, as typed (never numbered here).
        let mut there = None;
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while there.is_none() && std::time::Instant::now() < until {
            there = place.folder(&mut save_as);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(there, Some(true));
        assert_eq!(save_as, display_path(&dir.join("mine.zip")));
        // Another name: its own answer, not the last one's.
        let other = dir.join("elsewhere");
        save_as = place.name_in(&other, "b.zip");
        assert_eq!(answered(&mut place, &mut save_as), Some(true));
        assert_eq!(save_as, display_path(&other.join("b (1).zip")));
    }

    /// The real look follows the engine's rules: a name taken on the disk (a file, another
    /// download's part file) is numbered on, the folder said there or not.
    #[test]
    fn the_look_numbers_as_the_engine_does() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.zip"), b"x").unwrap();
        std::fs::write(
            mdm_engine::naming::part_path(&d.path().join("a (1).zip")),
            b"x",
        )
        .unwrap();
        let mut place = SaveAsPlace::new(None);
        let mut save_as = place.name_in(d.path(), "a.zip");
        assert_eq!(answered(&mut place, &mut save_as), Some(true));
        assert_eq!(save_as, display_path(&d.path().join("a (2).zip")));
        assert_eq!(
            resolve_path(&save_as),
            mdm_engine::naming::destination(d.path(), "a.zip")
        );
        let gone = d.path().join("not-there");
        let mut save_as = place.name_in(&gone, "a.zip");
        assert_eq!(answered(&mut place, &mut save_as), Some(false));
        assert_eq!(save_as, display_path(&gone.join("a.zip")));
    }

    /// #597: with Start immediately on, the early download's own `.mdm.part` and `.mdm.json`
    /// sit beside its name. Picking the same folder in Save As keeps that name, so `adopt_early`
    /// sees no move and the download is not restarted.
    #[test]
    fn the_early_downloads_own_part_and_state_keep_its_name() {
        let d = tempfile::tempdir().unwrap();
        let own = d.path().join("song.mp3");
        std::fs::write(mdm_engine::naming::part_path(&own), b"x").unwrap();
        std::fs::write(mdm_engine::state::state_path(&own), b"{}").unwrap();
        let mut place = SaveAsPlace::new(None);
        place.own(Some(own.clone()));
        let mut save_as = place.name_in(d.path(), "song.mp3");
        assert_eq!(answered(&mut place, &mut save_as), Some(true));
        assert_eq!(save_as, display_path(&own));
        // What `adopt_early` compares: the dialog's place is the item's own, so no restart.
        assert_eq!(resolve_path(&save_as), own);
        // Another download's part beside another name still counts.
        std::fs::write(
            mdm_engine::naming::part_path(&d.path().join("other.mp3")),
            b"x",
        )
        .unwrap();
        let mut other = place.name_in(d.path(), "other.mp3");
        assert_eq!(answered(&mut place, &mut other), Some(true));
        assert_eq!(other, display_path(&d.path().join("other (1).mp3")));
    }

    /// #1088: a name chosen in the Save dialog that a file there already has is taken as a typed
    /// one: Save As keeps it as chosen (not renumbered under the user), its folder looked at; the
    /// download numbers it as it starts (`Item::number_at_start`), so nothing is overwritten.
    #[test]
    fn a_name_chosen_in_the_save_dialog_is_kept_as_typed() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("testName.7z"), b"x").unwrap();
        let mut place = SaveAsPlace::new(None);
        let _guess = place.name_in(d.path(), "MPC-BE.1.9.3.x86.7z");
        let chosen = crate::winui::saved_name("MPC-BE.1.9.3.x86.7z", &d.path().join("testName"));
        let mut save_as = display_path(&chosen);
        let mut there = None;
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while there.is_none() && std::time::Instant::now() < until {
            there = place.folder(&mut save_as);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(there, Some(true));
        assert_eq!(resolve_path(&save_as), d.path().join("testName.7z"));
        // Where the download goes as it starts: the next free name.
        assert_eq!(
            mdm_engine::naming::destination(d.path(), "testName.7z"),
            d.path().join("testName (1).7z")
        );
    }

    /// Download File Info for a file `name` the browser named (no look-up), downloads in
    /// `downloads`; the runtime it was given, kept alive with it.
    fn file_info(downloads: &Path, name: &str) -> (FileInfo, tokio::runtime::Runtime) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let fi = FileInfo::new(
            NewUrl {
                url: Url::parse(&format!("http://127.0.0.1:9/{name}")).unwrap(),
                login: None,
            },
            mdm_ipc::Command {
                name: Some(name.to_owned()),
                ..Default::default()
            },
            crate::app::RequestParts {
                headers: Default::default(),
                opts: Default::default(),
            },
            Default::default(),
            downloads.to_owned(),
            Vec::new(),
            rt.handle(),
            &egui::Context::default(),
        );
        (fi, rt)
    }

    #[test]
    fn phone_address_waits_until_typing_stops_before_probing() {
        let d = tempfile::tempdir().unwrap();
        let (mut fi, _rt) = file_info(d.path(), "old.zip");
        let ctx = egui::Context::default();
        fi.url_text = "http://127.0.0.1:9/new".into();
        fi.phone_url_changed(1.0);
        assert!(fi.phone_url_edited_at.is_some());
        assert!(
            fi.info.is_some(),
            "the previous answer is kept while actions are blocked"
        );
        assert!(fi.probe.task.is_none());
        fi.phone_url_settled(&ctx, 1.8);
        assert!(fi.probe.task.is_none());
        fi.url_text.push_str(".zip");
        fi.phone_url_changed(1.8);
        fi.phone_url_settled(&ctx, 2.1);
        assert!(fi.probe.task.is_none());
        fi.phone_url_settled(&ctx, 2.9);
        assert_eq!(fi.url.path(), "/new.zip");
        assert!(fi.probe.task.is_some());
        assert!(fi.phone_url_edited_at.is_none());
    }

    #[test]
    fn phone_address_can_return_to_the_original_without_reposting_a_form() {
        let d = tempfile::tempdir().unwrap();
        let (mut fi, _rt) = file_info(d.path(), "old.zip");
        let ctx = egui::Context::default();
        fi.request.opts.post = Some(b"form".to_vec().into());
        fi.phone_url_changed(1.0);
        fi.phone_url_settled(&ctx, 2.0);
        assert!(!fi.url_bad);
        assert!(fi.probe.task.is_none());
        assert!(fi.info.is_some());
        assert_eq!(fi.url.path(), "/old.zip");
        fi.info = None;
        fi.phone_url_changed(3.0);
        fi.phone_url_settled(&ctx, 4.0);
        assert!(
            fi.probe.task.is_none(),
            "an interrupted form is not posted a second time"
        );
    }

    #[test]
    fn phone_address_does_not_mark_partial_input_invalid_until_it_settles() {
        let d = tempfile::tempdir().unwrap();
        let (mut fi, _rt) = file_info(d.path(), "old.zip");
        let ctx = egui::Context::default();
        fi.url_text = "http://".into();
        fi.phone_url_changed(1.0);
        fi.phone_url_settled(&ctx, 1.5);
        assert!(!fi.url_bad);
        assert!(fi.phone_url_edited_at.is_some());
        fi.phone_url_settled(&ctx, 2.0);
        assert!(fi.url_bad);
        assert!(fi.probe.task.is_none());
    }

    async fn read_request_headers(stream: &mut tokio::net::TcpStream) -> Vec<u8> {
        use tokio::io::AsyncReadExt;
        let mut bytes = Vec::new();
        let mut buf = [0; 1024];
        while !bytes.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = stream.read(&mut buf).await.unwrap();
            assert!(n > 0, "connection closed before the request headers");
            bytes.extend_from_slice(&buf[..n]);
        }
        bytes
    }

    #[test]
    fn phone_address_looks_up_only_the_settled_edit() {
        use std::time::Duration;
        use tokio::io::AsyncWriteExt;

        // The file's answer: one byte.
        const ANSWER: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\n\
            Content-Length: 1\r\nConnection: close\r\n\r\nx";
        let d = tempfile::tempdir().unwrap();
        let (mut fi, rt) = file_info(d.path(), "old.zip");
        let ctx = egui::Context::default();
        rt.block_on(async {
            let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", server.local_addr().unwrap());
            fi.url_text = format!("{base}/draft");
            fi.phone_url_changed(1.0);
            fi.phone_url_settled(&ctx, 1.5);
            fi.url_text = format!("{base}/final.zip");
            fi.phone_url_changed(1.5);
            fi.phone_url_settled(&ctx, 2.0);
            let early = tokio::time::timeout(Duration::from_millis(100), server.accept()).await;
            assert!(early.is_err(), "nothing is asked while typing");
            fi.phone_url_settled(&ctx, 2.6);
            let (mut client, _) = tokio::time::timeout(Duration::from_secs(5), server.accept())
                .await
                .unwrap()
                .unwrap();
            let request = read_request_headers(&mut client).await;
            assert!(String::from_utf8_lossy(&request).starts_with("GET /final.zip "));
            client.write_all(ANSWER).await.unwrap();
        });
    }

    #[test]
    fn editing_the_phone_address_cancels_an_in_flight_probe() {
        use tokio::io::AsyncReadExt;

        let d = tempfile::tempdir().unwrap();
        let (mut fi, rt) = file_info(d.path(), "old.zip");
        let ctx = egui::Context::default();
        rt.block_on(async {
            let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            fi.url_text = format!("http://{}/first.zip", server.local_addr().unwrap());
            fi.phone_url_changed(1.0);
            fi.phone_url_settled(&ctx, 2.1);
            let (mut client, _) =
                tokio::time::timeout(std::time::Duration::from_secs(5), server.accept())
                    .await
                    .unwrap()
                    .unwrap();
            let mut buf = [0; 4096];
            read_request_headers(&mut client).await;
            fi.url_text.push('x');
            fi.phone_url_changed(2.2);
            let read =
                tokio::time::timeout(std::time::Duration::from_secs(5), client.read(&mut buf))
                    .await
                    .unwrap()
                    .unwrap();
            assert_eq!(read, 0, "the old connection closed");
            assert!(fi.probe.task.is_none());
        });
    }

    /// #1973: with one folder for every download, Download File Info starts Save As in
    /// General's folder whatever the category, keeps it there when the category is changed,
    /// names General in "Remember this path" and remembers the folder as General's. A folder
    /// typed for this one download stays as typed.
    #[test]
    fn one_folder_starts_save_as_in_generals_folder() {
        let d = tempfile::tempdir().unwrap();
        let (fi, _rt) = file_info(d.path(), "clip.mp4");
        assert_eq!(fi.category, Category::Video);
        assert_eq!(fi.dest().parent(), Some(d.path().join("Video").as_path()));

        let (fi, _rt) = file_info(d.path(), "clip.mp4");
        let mut fi = fi.with_one_folder(true);
        assert_eq!(
            fi.category,
            Category::Video,
            "its category still sorts the list"
        );
        assert_eq!(fi.dest(), d.path().join("clip.mp4"));
        fi.set_category(Category::Music);
        assert_eq!(fi.dest(), d.path().join("clip.mp4"));
        fi.remember = true;
        let kept = |fi: &FileInfo| fi.remembered().map(|(c, dir)| (c, resolve_path(&dir)));
        assert_eq!(kept(&fi), Some((Category::General, d.path().to_owned())));
        // Changed for this download only: Save As as typed.
        let own = d.path().join("Talks").join("clip.mp4");
        fi.save_as = own.display().to_string();
        assert_eq!(fi.dest(), own);
        assert_eq!(kept(&fi), Some((Category::General, d.path().join("Talks"))));
    }

    /// #2633: the command line's `/p` folder is Save As's folder in Download File Info, as it
    /// is where `/n` saves: from the start, after the look-up names the file, and with one
    /// folder for every download. A category picked in the window takes its own folder.
    #[test]
    fn the_command_lines_folder_is_save_as_folder() {
        let d = tempfile::tempdir().unwrap();
        let given = d.path().join("Given");
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let open = |name: Option<&str>| {
            FileInfo::new(
                NewUrl {
                    url: Url::parse("http://127.0.0.1:9/get?id=7").unwrap(),
                    login: None,
                },
                mdm_ipc::Command {
                    name: name.map(str::to_owned),
                    dir: Some(given.display().to_string()),
                    ..Default::default()
                },
                crate::app::RequestParts {
                    headers: Default::default(),
                    opts: Default::default(),
                },
                Default::default(),
                d.path().to_owned(),
                Vec::new(),
                rt.handle(),
                &egui::Context::default(),
            )
        };
        // A name given with it (`/f`, the browser's): in the folder given.
        let fi = open(Some("200MB.zip")).with_one_folder(true);
        assert_eq!(fi.dest(), given.join("200MB.zip"));
        assert!(fi.folder_given(), "Remember this path starts unticked");

        // The look-up names the file: still in the folder given, not Compressed's.
        let mut fi = open(None);
        assert_eq!(fi.dest().parent(), Some(given.as_path()));
        *fi.probe.slot.lock().unwrap() = Some(Ok((
            ProbeInfo {
                final_url: fi.url.clone(),
                size: Some(200),
                file_name: "200MB.zip".into(),
                server: None,
                web_page: false,
            },
            None,
        )));
        fi.take_probe();
        assert_eq!(fi.category, Category::Compressed);
        assert_eq!(fi.dest(), given.join("200MB.zip"));

        // A category picked in the window: its folder.
        fi.set_category(Category::Music);
        assert_eq!(fi.dest(), d.path().join("Music").join("200MB.zip"));
        assert!(!fi.folder_given());

        // Without `/p`, the category's folder as before.
        let (fi, _rt) = file_info(d.path(), "200MB.zip");
        assert_eq!(fi.dest(), d.path().join("Compressed").join("200MB.zip"));
    }

    /// #2474: the phone's Rename changes the name only. The folder stays the category's, so
    /// "Remember this path" keeps the category's folder as it was, and the name counts as typed
    /// (a file there under it is asked about at Start).
    #[test]
    fn the_phones_rename_keeps_the_folder_and_the_categorys() {
        let d = tempfile::tempdir().unwrap();
        let (mut fi, _rt) = file_info(d.path(), "report.pdf");
        let folder = fi.dest().parent().unwrap().to_owned();
        let category = fi.category;
        fi.remember = true;
        let before = fi.remembered();
        fi.rename_to("My report.pdf");
        assert_eq!(fi.dest(), folder.join("My report.pdf"));
        assert_eq!(fi.category, category);
        assert_eq!(
            fi.remembered(),
            before,
            "the category's folder is unchanged"
        );
        assert!(fi.typed && fi.edited);
        assert_eq!(fi.replaces(), None);
    }

    /// #1088: a file the Save dialog asked "Replace?" about, answered Yes, is the one the
    /// download replaces (`Item::replace_file`), under that exact name, while Save As names it.
    /// A name the dialog asked nothing about (a file there or not) replaces nothing.
    #[test]
    fn a_file_the_save_dialog_was_told_to_replace_is_replaced() {
        let d = tempfile::tempdir().unwrap();
        let taken = d.path().join("taken.7z");
        std::fs::write(&taken, b"the old file").unwrap();
        let (mut fi, _rt) = file_info(d.path(), "MPC-BE.1.9.3.x86.7z");
        assert_eq!(fi.replaces(), None);
        fi.set_saved(&taken, true);
        assert_eq!(fi.dest(), taken);
        assert_eq!(fi.replaces(), Some(taken.clone()));
        // Save As changed since: the new name replaces nothing; the chosen one again does.
        fi.save_as = display_path(&d.path().join("other.7z"));
        assert_eq!(fi.replaces(), None);
        fi.save_as = display_path(&taken);
        assert_eq!(fi.replaces(), Some(taken.clone()));
        // Another answer of the dialog that asked nothing.
        fi.set_saved(&taken, false);
        assert_eq!(fi.replaces(), None);
    }

    /// #1088: the name chosen in the Save dialog is the one Download File Info had guessed, and
    /// the disk's numbered answer for that guess comes after: Save As keeps the name as chosen
    /// (it used to become `taken (1).7z`, and the download with it).
    #[test]
    fn a_late_answer_never_numbers_the_name_chosen_in_the_save_dialog() {
        let d = tempfile::tempdir().unwrap();
        let (mut fi, _rt) = file_info(d.path(), "taken.7z");
        let (look, release) = slow_look(&["taken.7z"]);
        fi.place = SaveAsPlace::with(look, None);
        fi.save_as = fi.place.name_in(d.path(), "taken.7z");
        let taken = d.path().join("taken.7z");
        assert_eq!(fi.dest(), taken, "the guess, not numbered yet");
        fi.set_saved(&taken, true);
        drop(release);
        let mut there = None;
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while there.is_none() && std::time::Instant::now() < until {
            there = fi.folder_found();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(there, Some(true));
        assert_eq!(fi.dest(), taken);
        assert_eq!(fi.replaces(), Some(taken));
    }

    /// Frames of Download File Info's replace gate after Start (`first`) until it lets the
    /// start go, the question answered by `answer` (None: never asked). Whether it was asked,
    /// what about, and how the dialog ended (None: still open after 5 s).
    fn start_with_answer(
        fi: &mut FileInfo,
        first: Start,
        answer: Outcome<usize>,
    ) -> (Option<String>, Option<Outcome<Start>>) {
        let ctx = egui::Context::default();
        let mut asked = None;
        let mut answer = Some(answer);
        let mut out = Outcome::Done(first);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let got = fi.ask_replace(
                &ctx,
                std::mem::replace(&mut out, Outcome::Open),
                |d| d.is_file(),
                |q, _| {
                    assert!(q.file, "the question about a file");
                    asked = Some(q.name.clone());
                    // Once answered, the gate starts over: a second question is a second Start.
                    answer.take().expect("asked once")
                },
            );
            match got {
                Outcome::Open if asked.is_some() && answer.is_none() => {
                    // Cancel: back to the dialog, nothing held.
                    return (asked, Some(Outcome::Open));
                }
                Outcome::Open if std::time::Instant::now() < until => {
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
                Outcome::Open => return (asked, None),
                got => return (asked, Some(got)),
            }
        }
    }

    /// #1447: a name typed in Save As that is a file already there is asked about as Start (or
    /// Later) is pressed: overwrite makes the download replace that file as it completes
    /// (`Item::replace_file`, as the Save dialog's Replace? does); the numbered name replaces
    /// nothing (the download is numbered as it starts, as before); Cancel goes back to the
    /// dialog, and the next Start asks again.
    #[test]
    fn a_typed_name_of_a_file_already_there_is_asked_about() {
        let d = tempfile::tempdir().unwrap();
        let taken = d.path().join("pssh-ui-x64.exe");
        std::fs::write(&taken, b"the old file").unwrap();
        let (mut fi, _rt) = file_info(d.path(), "pssh-ui-x64.exe");
        fi.save_as = display_path(&taken);
        fi.typed();

        let (asked, out) =
            start_with_answer(&mut fi, Start::Now, Outcome::Done(DUPLICATE_OVERWRITE));
        assert_eq!(asked.as_deref(), Some(display_path(&taken).as_str()));
        assert!(matches!(out, Some(Outcome::Done(Start::Now))));
        assert_eq!(
            fi.replaces(),
            Some(taken.clone()),
            "replaced as it completes"
        );
        assert_eq!(
            std::fs::read(&taken).unwrap(),
            b"the old file",
            "never before"
        );

        let (asked, out) =
            start_with_answer(&mut fi, Start::Later, Outcome::Done(DUPLICATE_NUMBERED));
        assert!(asked.is_some());
        assert!(matches!(out, Some(Outcome::Done(Start::Later))));
        assert_eq!(fi.replaces(), None, "numbered as it starts");

        let (asked, out) = start_with_answer(&mut fi, Start::Now, Outcome::Closed);
        assert!(asked.is_some());
        assert!(
            matches!(out, Some(Outcome::Open)),
            "Cancel: back to the dialog"
        );
        assert_eq!(fi.replaces(), None);
        let (asked, out) =
            start_with_answer(&mut fi, Start::Now, Outcome::Done(DUPLICATE_OVERWRITE));
        assert!(asked.is_some(), "asked again");
        assert!(matches!(out, Some(Outcome::Done(Start::Now))));
        assert_eq!(fi.replaces(), Some(taken));
    }

    /// #1447: what asks nothing. A typed name no file has; a name MDM gave, even one a file has
    /// by now (numbered as it starts, as before, and let go in the same frame: no look at the
    /// disk); the name of the download started early behind the dialog (#597: its own file).
    #[test]
    fn a_name_mdm_gave_or_a_free_one_is_not_asked_about() {
        let d = tempfile::tempdir().unwrap();
        let taken = d.path().join("taken.7z");
        std::fs::write(&taken, b"the old file").unwrap();
        let (mut fi, _rt) = file_info(d.path(), "taken.7z");

        fi.save_as = display_path(&d.path().join("free.7z"));
        fi.typed();
        let (asked, out) = start_with_answer(&mut fi, Start::Now, Outcome::Closed);
        assert_eq!(asked, None);
        assert!(matches!(out, Some(Outcome::Done(Start::Now))));
        assert_eq!(fi.replaces(), None);

        // MDM's name (a category or folder chosen gives it again), the file there meanwhile.
        fi.set_category(Category::General);
        fi.save_as = display_path(&taken);
        let ctx = egui::Context::default();
        let out = fi.ask_replace(
            &ctx,
            Outcome::Done(Start::Now),
            |_| unreachable!("no look at the disk"),
            |_, _| unreachable!("nothing asked"),
        );
        assert!(matches!(out, Outcome::Done(Start::Now)), "at once");
        assert_eq!(fi.replaces(), None);

        // The early download's own place.
        fi.typed();
        fi.set_early_place(Some(taken.clone()));
        let out = fi.ask_replace(
            &ctx,
            Outcome::Done(Start::Now),
            |_| unreachable!("no look at the disk"),
            |_, _| unreachable!("nothing asked"),
        );
        assert!(matches!(out, Outcome::Done(Start::Now)));
    }

    /// #1447: a name chosen in the Save dialog was asked about there (Windows' Replace?): not
    /// again. Typed over afterwards, it is the typed name's question that counts.
    #[test]
    fn a_name_from_the_save_dialog_is_not_asked_again() {
        let d = tempfile::tempdir().unwrap();
        let taken = d.path().join("taken.7z");
        std::fs::write(&taken, b"the old file").unwrap();
        let (mut fi, _rt) = file_info(d.path(), "taken.7z");
        fi.typed();
        fi.set_saved(&taken, true);
        let (asked, out) = start_with_answer(&mut fi, Start::Now, Outcome::Closed);
        assert_eq!(asked, None);
        assert!(matches!(out, Some(Outcome::Done(Start::Now))));
        assert_eq!(fi.replaces(), Some(taken.clone()));

        fi.typed();
        let (asked, out) =
            start_with_answer(&mut fi, Start::Now, Outcome::Done(DUPLICATE_NUMBERED));
        assert!(asked.is_some());
        assert!(matches!(out, Some(Outcome::Done(Start::Now))));
        assert_eq!(fi.replaces(), None);
    }

    /// #743: Start in a dialog whose folder is on a disk slow to answer holds up no frame: the
    /// dialog stays as it is until the answer comes, then goes on with what Start said.
    #[test]
    fn start_waits_for_the_folder_without_holding_up_a_frame() {
        let ctx = egui::Context::default();
        let (release, stuck) = std::sync::mpsc::channel::<()>();
        let mut gate = FolderGate::<u32>::default();
        let folder = std::env::temp_dir().join("mdm-743-gate");
        let started = std::time::Instant::now();
        let is_dir = move |_: &Path| {
            let _ = stuck.recv();
            true
        };
        let first = ensure_folder_with(
            &ctx,
            &mut gate,
            Outcome::Done(7),
            &folder,
            Nth::FIRST,
            is_dir,
        );
        assert!(matches!(first, Outcome::Open));
        for _ in 0..1000 {
            // A second Start meanwhile changes nothing; nor does a frame without one.
            let again = ensure_folder_with(
                &ctx,
                &mut gate,
                Outcome::Done(8),
                &folder,
                Nth::FIRST,
                |_| unreachable!("looked at once"),
            );
            assert!(matches!(again, Outcome::Open));
        }
        assert!(
            started.elapsed() < std::time::Duration::from_millis(500),
            "{:?}",
            started.elapsed()
        );
        drop(release);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let done = loop {
            match ensure_folder_with(&ctx, &mut gate, Outcome::Open, &folder, Nth::FIRST, |_| {
                unreachable!("looked at once")
            }) {
                Outcome::Done(v) => break Some(v),
                _ if std::time::Instant::now() > until => break None,
                _ => std::thread::sleep(std::time::Duration::from_millis(2)),
            }
        };
        assert_eq!(done, Some(7), "the first Start's");
        // Let go: the next Start is looked at afresh.
        let next = ensure_folder_with(
            &ctx,
            &mut gate,
            Outcome::Done(9),
            &folder,
            Nth::FIRST,
            |_| true,
        );
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut next = next;
        while !matches!(next, Outcome::Done(_)) && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(2));
            next = ensure_folder_with(&ctx, &mut gate, Outcome::Open, &folder, Nth::FIRST, |_| {
                true
            });
        }
        assert!(matches!(next, Outcome::Done(9)));
    }

    #[test]
    fn passive_notices_never_activate_on_open() {
        assert!(dialog_activates_on_open(Kind::Plain));
        assert!(dialog_activates_on_open(Kind::Question));
        assert!(!dialog_activates_on_open(Kind::Notice {
            on_top: true,
            stacked: true
        }));
        assert!(!dialog_activates_on_open(Kind::Notice {
            on_top: false,
            stacked: false
        }));
    }

    #[test]
    fn remembered_folder_uses_given_separator_without_doubling_trailing() {
        assert_eq!(
            format_remembered_folder(Path::new("/Users/alice/Downloads"), '/'),
            "/Users/alice/Downloads/"
        );
        assert_eq!(format_remembered_folder(Path::new("/"), '/'), "/");
        assert_eq!(
            format_remembered_folder(Path::new("Downloads/"), '/'),
            "Downloads/"
        );
        assert_eq!(
            format_remembered_folder(Path::new("Downloads"), '\\'),
            "Downloads\\"
        );
        assert_eq!(
            format_remembered_folder(Path::new("C:\\Downloads\\"), '\\'),
            "C:\\Downloads\\"
        );
        let d = tempfile::tempdir().unwrap();
        let shown = format_remembered_folder(d.path(), std::path::MAIN_SEPARATOR);
        assert!(shown.ends_with(std::path::MAIN_SEPARATOR));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn cmd_w_triggers_dialog_close_on_macos() {
        let ctx = egui::Context::default();
        let modifiers = egui::Modifiers {
            mac_cmd: true,
            command: true,
            ..egui::Modifiers::NONE
        };
        let raw = egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::W,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        let mut closed = false;
        let mut out = ctx.run_ui(raw, |ui| {
            closed = close_requested(ui);
        });
        out.textures_delta.clear();
        assert!(closed, "Cmd+W should close a dialog on macOS");
    }
}
