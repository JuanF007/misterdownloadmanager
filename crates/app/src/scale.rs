//! View → Interface size (#262): every window of MDM drawn larger, 100 % to 200 %, as a browser
//! zooms a page (Ctrl + / Ctrl − / Ctrl 0 too). It is egui's zoom factor, which multiplies the
//! display's own scale: the windows are laid out in points, so a dialog, a menu or the drop
//! target opens that much larger, and an open one is made larger with it.
//!
//! A window larger than the screen stays usable: it opens no larger than the screen's work area
//! and scrolls what doesn't fit ([`pane`]), with its title bar on the screen ([`keep_inside`]).

use egui::{Pos2, Rect, Ui, Vec2, pos2, vec2};

/// The sizes offered, in percent. 110 to 120 sit between 100 and 125, for a dense screen (1440p
/// at 100 % is small, 125 % large): the text is drawn at its own fractional size.
pub const STEPS: [u16; 8] = [100, 110, 115, 120, 125, 150, 175, 200];

/// A size as one of [`STEPS`]: the nearest (a value edited into the settings file).
pub fn step(percent: u16) -> u16 {
    STEPS
        .into_iter()
        .min_by_key(|s| (i32::from(*s) - i32::from(percent)).abs())
        .unwrap_or(100)
}

/// egui's zoom factor for a size.
pub fn factor(percent: u16) -> f32 {
    f32::from(step(percent)) / 100.0
}

/// The size a zoom factor shows: the nearest step.
pub fn of_zoom(zoom: f32) -> u16 {
    step((zoom * 100.0).round().clamp(0.0, 1000.0) as u16)
}

/// Ctrl + (`up`) or Ctrl −: the next size from `percent`, kept at either end.
pub fn next(percent: u16, up: bool) -> u16 {
    let at = STEPS.iter().position(|s| *s == step(percent)).unwrap_or(0);
    let to = if up {
        (at + 1).min(STEPS.len() - 1)
    } else {
        at.saturating_sub(1)
    };
    STEPS[to]
}

/// MDM_ZOOM=2: a test run drawn at that zoom (sharp 2× screenshots), whatever the setting,
/// which it neither shows nor changes.
pub fn test_zoom() -> Option<f32> {
    static Z: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    *Z.get_or_init(|| {
        std::env::var("MDM_ZOOM")
            .ok()
            .and_then(|z| z.parse::<f32>().ok())
            .filter(|z| (0.5..=4.0).contains(z))
    })
}

/// The zoom a start draws at: MDM_ZOOM's, else the setting's.
pub fn startup(setting: u16) -> f32 {
    test_zoom().unwrap_or_else(|| factor(setting))
}

/// Draw at `zoom` from the first frame, measured at it too: set before that frame's input is
/// taken ([`set`] applies at the next frame, whose window rects are still measured at the old
/// zoom).
pub fn start(ctx: &egui::Context, zoom: f32) {
    ctx.options_mut(|o| o.zoom_factor = zoom * device());
}

/// Draw every window at `percent` from the next frame on.
pub fn set(ctx: &egui::Context, percent: u16) {
    ctx.set_zoom_factor(factor(percent) * device());
}

/// What the display puts in the window's zoom under the interface size: on Android its own
/// density where winit's scale differs, and the user's font scale (android.rs
/// `follow_display`); 1 elsewhere. The interface size is the zoom divided by it.
pub fn device() -> f32 {
    #[cfg(target_os = "android")]
    {
        crate::android::applied_device_zoom()
    }
    #[cfg(not(target_os = "android"))]
    {
        1.0
    }
}

/// The interface size's zoom in `ctx`: its zoom without the display's part ([`device`]).
pub fn interface_zoom(ctx: &egui::Context) -> f32 {
    ctx.zoom_factor() / device()
}

/// The interface size keys, as a browser takes them, pressed in the window being drawn: Ctrl +
/// (or Ctrl =, without Shift), Ctrl − and Ctrl 0, the numeric keypad's too (Command on a Mac).
/// The size changes at once, in every window.
pub fn keys(ctx: &egui::Context) {
    use egui::gui_zoom::kb_shortcuts as k;
    let now = of_zoom(interface_zoom(ctx));
    let want = ctx.input_mut(|i| {
        if i.consume_shortcut(&k::ZOOM_RESET) {
            Some(100)
        } else if i.consume_shortcut(&k::ZOOM_IN) || i.consume_shortcut(&k::ZOOM_IN_SECONDARY) {
            Some(next(now, true))
        } else if i.consume_shortcut(&k::ZOOM_OUT) {
            Some(next(now, false))
        } else {
            None
        }
    });
    if let Some(p) = want
        && p != now
    {
        set(ctx, p);
    }
}

/// What a window's frame adds around its client, in screen pixels at 100 % display scale: the
/// title bar and borders (Windows draws them at the display's scale, never the interface's).
const FRAME: Vec2 = vec2(16.0, 40.0);
/// Linux and macOS, where the work area isn't known here: the frame and the desktop's panels
/// (a top bar, a dock or a taskbar) together, an estimate.
#[cfg(not(windows))]
const FRAME_AND_PANELS: Vec2 = vec2(32.0, 120.0);

/// MDM_TEST_SCREEN=1366x768, for off-screen test runs: windows are sized for a screen that size
/// (at 100 %, with a 40 px taskbar) instead of this computer's, to check them on a small one.
fn test_screen() -> Option<Vec2> {
    static S: std::sync::OnceLock<Option<Vec2>> = std::sync::OnceLock::new();
    *S.get_or_init(|| {
        let v = std::env::var("MDM_TEST_SCREEN").ok()?;
        let (w, h) = v.split_once('x')?;
        Some(vec2(w.trim().parse().ok()?, h.trim().parse().ok()?))
    })
}

#[cfg(test)]
thread_local! {
    /// The work areas (screen pixels) of the screens a test has, instead of this computer's.
    pub(crate) static TEST_WORK_AREAS: std::cell::RefCell<Vec<Rect>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// The one of [`TEST_WORK_AREAS`] nearest to `at`, in points as [`work_area`] gives it.
#[cfg(test)]
fn test_work_area(ctx: &egui::Context, at: Pos2) -> Option<Rect> {
    let ppp = ctx.pixels_per_point();
    let far = |r: &Rect| r.distance_sq_to_pos(at * ppp);
    TEST_WORK_AREAS.with_borrow(|areas| {
        areas
            .iter()
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .map(|a| Rect::from_min_max(a.min / ppp, a.max / ppp))
    })
}

/// The monitor's work area around `at` (the screen without the taskbar), in points of the
/// window being drawn; none where the window manager doesn't say (native Wayland, macOS),
/// or in an off-screen test run (its windows are far off the screens and must stay there) without
/// a test screen.
pub fn work_area(ctx: &egui::Context, at: Pos2) -> Option<Rect> {
    #[cfg(test)]
    if let Some(area) = test_work_area(ctx, at) {
        return Some(area);
    }
    if crate::offscreen() {
        // With a test screen (`MDM_TEST_SCREEN`), its work area, the main window near its corner.
        let ppp = ctx.pixels_per_point();
        let from = Pos2::from(crate::offscreen_at()) - vec2(120.0, 60.0);
        return test_screen().map(|s| Rect::from_min_size(from / ppp, vec2(s.x, s.y - 40.0) / ppp));
    }
    #[cfg(windows)]
    {
        let ppp = ctx.pixels_per_point();
        let [l, t, r, b] =
            crate::win32::work_area((at.x * ppp).round() as i32, (at.y * ppp).round() as i32)?;
        Some(Rect::from_min_max(
            pos2(l as f32, t as f32) / ppp,
            pos2(r as f32, b as f32) / ppp,
        ))
    }
    #[cfg(target_os = "linux")]
    {
        let ppp = ctx.pixels_per_point();
        crate::unix::work_area(at * ppp)
            .map(|area| Rect::from_min_max(area.min / ppp, area.max / ppp))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (ctx, at);
        None
    }
}

/// The largest client a window can have on the screen around `at`, in points: the work area
/// less a frame (Windows), else the monitor less a frame and the desktop's panels. None when
/// unknown.
pub fn room(ctx: &egui::Context, at: Pos2) -> Option<Vec2> {
    // A phone's layout (Android): its one window is the room, every window a page in it
    // under its top bar (phone.rs `sheet`).
    if crate::app::phone::active(ctx) {
        return Some(egui::vec2(
            crate::app::phone::sheet_width(ctx),
            crate::app::phone::sheet_height(ctx),
        ));
    }
    let zoom = ctx.zoom_factor();
    if let Some(screen) = test_screen() {
        let ppp = ctx.pixels_per_point();
        return Some(vec2(screen.x, screen.y - 40.0) / ppp - FRAME / zoom);
    }
    #[cfg(windows)]
    {
        let ppp = ctx.pixels_per_point();
        let [l, t, r, b] =
            crate::win32::work_area((at.x * ppp).round() as i32, (at.y * ppp).round() as i32)?;
        Some(vec2((r - l) as f32, (b - t) as f32) / ppp - FRAME / zoom)
    }
    #[cfg(not(windows))]
    {
        let _ = at;
        let monitor = ctx
            .input_for(egui::ViewportId::ROOT, |i| i.viewport().monitor_size)
            .filter(|m| m.x > 0.0 && m.y > 0.0)?;
        Some(monitor - FRAME_AND_PANELS / zoom)
    }
}

/// `size` made no larger than `room` (each side at least 120 points, a usable window).
pub fn fit(size: Vec2, room: Option<Vec2>) -> Vec2 {
    match room {
        Some(r) => size.min(r.max(vec2(120.0, 120.0))),
        None => size,
    }
}

/// A fixed layout of `size` as its window can show it in `room`: [`fit`], and wider (or
/// taller) by a scroll bar when the other side is cut, so the bar that side scrolls with doesn't
/// cut this one too.
pub fn shown(size: Vec2, room: Option<Vec2>) -> Vec2 {
    let fitted = fit(size, room);
    let bar = crate::scrollbar::THICK;
    let grown = vec2(
        if fitted.y < size.y {
            size.x + bar
        } else {
            size.x
        },
        if fitted.x < size.x {
            size.y + bar
        } else {
            size.y
        },
    );
    fit(grown, room)
}

/// Where a window of `outer` size at `p` goes to have it all inside `area`, its top-left corner
/// (the title bar) first when it is larger.
pub fn keep_inside(p: Pos2, outer: Vec2, area: Rect) -> Pos2 {
    pos2(
        p.x.min(area.max.x - outer.x).max(area.min.x),
        p.y.min(area.max.y - outer.y).max(area.min.y),
    )
}

/// A monitor in screen pixels: the whole screen and its work area (without the taskbar). Used by
/// Windows' dialogs::keep_placed only: elsewhere a new window's place is the window manager's or
/// in points that mean the same on every screen (see there).
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub rect: Rect,
    pub work: Rect,
}

/// The screen a window at `r` (screen pixels) is on, as Windows picks one: the one with most of
/// it, else the nearest (the first of equals: the primary comes first). None without screens.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn screen_of(r: Rect, screens: &[Screen]) -> Option<&Screen> {
    let overlap = |s: &Screen| {
        let i = s.rect.intersect(r);
        if i.is_positive() { i.area() } else { 0.0 }
    };
    let mut most: Option<(&Screen, f32)> = None;
    for s in screens {
        let a = overlap(s);
        if a > most.map_or(0.0, |(_, m)| m) {
            most = Some((s, a));
        }
    }
    if let Some((s, _)) = most {
        return Some(s);
    }
    let far = |s: &Screen| s.rect.distance_sq_to_pos(r.center());
    let mut nearest: Option<&Screen> = None;
    for s in screens {
        if nearest.is_none_or(|n| far(s) < far(n)) {
            nearest = Some(s);
        }
    }
    nearest
}

/// Whether enough of a window at `r` (screen pixels) is on one screen to be seen and taken by
/// its title bar: 50 pixels each way (all of a smaller one).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn seen(r: Rect, screens: &[Screen]) -> bool {
    const SEEN: f32 = 50.0;
    let need = r.size().min(vec2(SEEN, SEEN));
    screens.iter().any(|s| {
        let i = s.rect.intersect(r);
        i.width() >= need.x && i.height() >= need.y
    })
}

/// Where a window of `size` screen pixels opens centred on the main window at `main` (screen
/// pixels): on the main window's screen, inside its work area (the title bar first, for one
/// larger). In pixels, whatever each screen's scale: a place in points is a place on one screen
/// only, at its own scale (#1311).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn centred_on(main: Rect, size: Vec2, screens: &[Screen]) -> Pos2 {
    let p = (main.center() - size / 2.0).round();
    match screen_of(main, screens) {
        Some(s) => keep_inside(p, size, s.work).round(),
        None => p,
    }
}

/// The safety net: a window at `r` (screen pixels) that isn't [`seen`] on any screen, its top
/// left corner to have it inside the work area of the screen `home` is on (the main window's),
/// else of the first screen (the primary); None when it is seen (#1311).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn onto_screens(r: Rect, home: Option<Rect>, screens: &[Screen]) -> Option<Pos2> {
    if seen(r, screens) {
        return None;
    }
    let s = home
        .and_then(|h| screen_of(h, screens))
        .or(screens.first())?;
    Some(keep_inside(s.work.center() - r.size() / 2.0, r.size(), s.work).round())
}

/// Whether a window at `r` keeps at least `gap` from every window of `taken`.
pub fn apart(r: Rect, taken: &[Rect], gap: f32) -> bool {
    taken.iter().all(|t| {
        let i = r.expand(gap - 0.5).intersect(*t);
        i.width() <= 0.0 || i.height() <= 0.0
    })
}

/// Where a download window of `size` opens in the stack of those open (#3020): `taken`, each
/// where it was put (with the room it may grow into). The stack stands in the bottom corner of
/// the work area `area` on the trailing side (bottom right; bottom left in a right-to-left
/// interface, `rtl`), `gap` from its edges and between windows: one column up from that corner,
/// then the next column inwards, each window in the lowest place free in the first column that
/// has one. The columns are as wide as the widest window, so they line up; a window that closed
/// leaves its place to the next one to open, and the others stay where they are. When every
/// column is full, a window opens over the stack, `step` further in and up for each one already
/// there, so none opens exactly over another. All in one unit (screen pixels); a window larger
/// than the area has its title bar kept on it ([`keep_inside`]).
pub fn stacked(area: Rect, size: Vec2, taken: &[Rect], gap: f32, step: f32, rtl: bool) -> Pos2 {
    let column = taken.iter().fold(size.x, |w, t| w.max(t.width()));
    let columns = (((area.width() - gap) / (column + gap)).floor() as usize).max(1);
    let left_of = |c: usize| {
        let from_edge = gap + c as f32 * (column + gap);
        if rtl {
            area.min.x + from_edge
        } else {
            area.max.x - from_edge - size.x
        }
    };
    for c in 0..columns {
        let x = left_of(c);
        // Its bottom edge: on the work area's bottom, or a gap above a window in its way.
        let mut bottoms: Vec<f32> = std::iter::once(area.max.y - gap)
            .chain(
                taken
                    .iter()
                    .filter(|t| t.max.x > x && t.min.x < x + size.x)
                    .map(|t| t.min.y - gap),
            )
            .collect();
        bottoms.sort_by(|a, b| b.total_cmp(a));
        for bottom in bottoms {
            let r = Rect::from_min_size(pos2(x, bottom - size.y), size);
            if r.min.y < area.min.y + gap - 0.5 {
                // Higher ones don't fit either: the next column.
                break;
            }
            if apart(r, taken, gap) {
                return r.min.round();
            }
        }
    }
    // Full: over the stack, from its first place.
    let first = pos2(left_of(0), area.max.y - gap - size.y);
    let inwards = if rtl { step } else { -step };
    let over = (1..=64)
        .map(|k| keep_inside(first + vec2(inwards, -step) * k as f32, size, area).round())
        .find(|p| taken.iter().all(|t| (t.min - *p).length() >= 1.0));
    keep_inside(over.unwrap_or(first), size, area).round()
}

/// Where a window of `size` opens in the place `r` of the one it follows (a download's Download
/// complete in its progress window's, #3020): its bottom edge and its trailing edge on that one's,
/// so the corner of the stack stays where it was. None when it doesn't fit inside (it is then
/// placed as any other, [`stacked`]).
pub fn in_place_of(r: Rect, size: Vec2, rtl: bool) -> Option<Pos2> {
    if size.x > r.width() + 0.5 || size.y > r.height() + 0.5 {
        return None;
    }
    let x = if rtl { r.min.x } else { r.max.x - size.x };
    Some(pos2(x, r.max.y - size.y).round())
}

/// How many windows of a cascade go down before it begins again beside its first place, where the
/// screen's edge isn't known.
const CASCADE_UNKNOWN: i32 = 10;

/// Where a download window of `size` opens in the cascade of those open (`taken`): at `first`, or
/// `step` further down and towards the trailing side (left in a right-to-left interface, `rtl`)
/// for each place already in use. At the edge of the work area `area` the cascade begins again
/// from `first`, a step to the leading side: each window then still shows the trailing end of its
/// title bar beside the ones in front of it. Then on `first`'s other side, then upwards (a `first`
/// at the bottom of the screen), and with half the step where the screen has no such place left
/// (a small screen at a large scale). A place whose window would hide another's whole title bar
/// (a wider one over a narrower one) is taken only when no other is left. All in one unit
/// (screen pixels); without an `area` (macOS, Wayland, an off-screen test run) the cascade begins
/// again after [`CASCADE_UNKNOWN`] windows.
pub fn cascaded(
    first: Pos2,
    size: Vec2,
    taken: &[Rect],
    step: f32,
    rtl: bool,
    area: Option<Rect>,
) -> Pos2 {
    let along = if rtl { -1.0 } else { 1.0 };
    let inside = |p: Pos2| area.map_or(p, |a| keep_inside(p, size, a)).round();
    let first = inside(first);
    let rows = if area.is_some() { 64 } else { CASCADE_UNKNOWN };
    // The places of the cascade begun `lane` steps to `first`'s trailing side, downwards or
    // upwards; none when it can't begin there.
    let run = |step: f32, lane: i32, rows: std::ops::Range<i32>, way: f32| {
        let start = first + vec2(along * step * lane as f32, 0.0);
        rows.map(move |k| start + vec2(along * step, step) * (k as f32 * way))
            .take_while(move |p| inside(start) == start && inside(*p) == *p)
    };
    let free = |p: Pos2, step: f32| {
        taken.iter().all(|t| {
            let d = (t.min - p).abs();
            d.x.max(d.y) >= step / 2.0
        })
    };
    // Whether every title bar the window would open over keeps an end in sight.
    let titles_show = |p: Pos2, step: f32| {
        let r = Rect::from_min_size(p, size);
        taken.iter().all(|t| {
            r.min.y >= t.min.y + step
                || r.max.y <= t.min.y
                || r.min.x - t.min.x >= step / 2.0
                || t.max.x - r.max.x >= step / 2.0
        })
    };
    let lanes = || (0..=64).map(|l| -l).chain(1..=64);
    let mut step = step.round();
    while step >= 2.0 {
        let places: Vec<Pos2> = lanes()
            .flat_map(|l| run(step, l, 0..rows, 1.0))
            .chain(lanes().flat_map(|l| run(step, l, 1..rows, -1.0)))
            .filter(|p| free(*p, step))
            .collect();
        if let Some(p) = places
            .iter()
            .find(|p| titles_show(**p, step))
            .or(places.first())
        {
            return *p;
        }
        step = (step / 2.0).floor();
    }
    first
}

/// A window's frame in points (`outer` = client + this), for [`keep_inside`].
pub fn frame(ctx: &egui::Context) -> Vec2 {
    FRAME / ctx.zoom_factor()
}

/// The root window being drawn (the main window, the crash report window) brought inside the
/// screen once: made no larger than its work area, and moved onto it (Windows). After a start
/// at a large interface size, its window was laid out for a larger screen. `layout`: the size
/// of a fixed layout the window shows ([`pane`]), given room for a scroll bar when cut.
pub fn fit_window(ctx: &egui::Context, min: Vec2, layout: Option<Vec2>) {
    let (inner, outer, maximized) = ctx.input(|i| {
        let v = i.viewport();
        (v.inner_rect, v.outer_rect, v.maximized == Some(true))
    });
    let (Some(inner), Some(outer)) = (inner, outer) else {
        return;
    };
    if maximized {
        return;
    }
    let Some(room) = room(ctx, outer.center()) else {
        return;
    };
    let size = match layout {
        Some(l) => shown(l, Some(room)),
        None => fit(inner.size(), Some(room)),
    }
    .max(min.min(room));
    if (size - inner.size()).length() > 0.5 {
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
    }
    if let Some(area) = work_area(ctx, outer.center()) {
        let whole = size + (outer.size() - inner.size());
        let p = keep_inside(outer.min, whole, area);
        if (p - outer.min).length() > 0.5 {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(p));
        }
    }
}

/// Where a window of `outer` (in points) goes when the work area it is on changes size
/// (`now` against the `old` one it was last seen on: a resolution or display-scale change):
/// the same place in `now` that it had in `old`, its centre's share of the old area taken
/// of the new one, kept inside `now` (the title bar first, for one larger). Windows move
/// no window on such a change, so without this a window centred on a 1440p screen opens
/// its dialogs in the top-left area of the 4K screen it is now on, and a window saved
/// there stays there. None when the size did not change (the same screen, or another
/// monitor of the same size the user moved it to), and when the window's centre has left
/// the old area: the user moved it to another monitor, of any size, and it stays where it
/// was put (a screen that changes size leaves a window where it was).
pub fn remapped(old: Rect, now: Rect, outer: Rect) -> Option<Pos2> {
    if (old.width() - now.width()).abs() <= 1.0 && (old.height() - now.height()).abs() <= 1.0 {
        return None;
    }
    if old.width() <= 0.0 || old.height() <= 0.0 || !old.contains(outer.center()) {
        return None;
    }
    let share = |v: f32| v.clamp(0.0, 1.0);
    let centre = pos2(
        now.min.x + share((outer.center().x - old.min.x) / old.width()) * now.width(),
        now.min.y + share((outer.center().y - old.min.y) / old.height()) * now.height(),
    );
    Some(keep_inside(centre - outer.size() / 2.0, outer.size(), now).round())
}

/// A layout of `content` points drawn in the space `ui` has, scrolled when that is smaller (a
/// fixed-size window larger than the screen, at a large interface size): scroll bars at the
/// trailing and bottom edges (MDM's own, `scrollbar::bar`), the wheel where nothing inside takes
/// it, and the control the keyboard focuses brought into view. `body` gets the layout's origin
/// (moved by the scrolling), as a window's client origin. Fits: `body` as is, nothing added.
pub fn pane<R>(
    ui: &mut Ui,
    id: egui::Id,
    content: Vec2,
    body: impl FnOnce(&mut Ui, Pos2) -> R,
) -> R {
    use crate::scrollbar::THICK;
    let view = ui.max_rect();
    let (need_v, need_h) = bars(content, view.size(), ui.ctx().pixels_per_point());
    if !need_v && !need_h {
        return body(ui, view.min);
    }
    let rtl = crate::i18n::rtl();
    let lead_bar = if need_v && rtl { THICK } else { 0.0 };
    let trail_bar = if need_v && !rtl { THICK } else { 0.0 };
    let port = Rect::from_min_max(
        pos2(view.min.x + lead_bar, view.min.y),
        pos2(
            view.max.x - trail_bar,
            view.max.y - if need_h { THICK } else { 0.0 },
        ),
    );
    let key = id.with("pane");
    let max = (content - port.size()).max(Vec2::ZERO);
    let mut off = ui
        .ctx()
        .data(|d| d.get_temp::<Vec2>(key))
        .unwrap_or_default()
        .clamp(Vec2::ZERO, max);
    let origin = |off: Vec2| {
        let x = if rtl {
            port.max.x - content.x + off.x
        } else {
            port.min.x - off.x
        };
        pos2(x.round(), (port.min.y - off.y).round())
    };
    // A phone (phone.rs): a finger moves the page, both ways, from wherever it lands off a
    // control (the controls, drawn after, take their own touches). Sensed before the body, so
    // under it.
    let drag = crate::app::phone::active(ui.ctx())
        .then(|| ui.interact(port, id.with("pane-drag"), egui::Sense::drag()));
    let at = origin(off);
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(at, content)));
    inner.set_clip_rect(port.intersect(ui.clip_rect()));
    let out = body(&mut inner, at);

    // The control the keyboard just focused (Tab), into view.
    let focus_key = id.with("pane-focus");
    let focused = ui.ctx().memory(|m| m.focused());
    if focused
        != ui
            .ctx()
            .data(|d| d.get_temp::<Option<egui::Id>>(focus_key))
            .flatten()
    {
        ui.ctx().data_mut(|d| d.insert_temp(focus_key, focused));
        if let Some(r) = focused
            .and_then(|f| ui.ctx().read_response(f))
            .map(|r| r.rect)
        {
            off += into_view(r, port, rtl);
        }
    }
    // The wheel, unless a list inside took it.
    let hovered = ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|p| port.contains(p));
    if hovered && need_v && !crate::winui::wheel_taken(ui) {
        off.y += crate::winui::wheel_rows(ui, 16.0, (port.height() / 16.0).floor().max(1.0)) * 16.0;
    }
    if let Some(d) = drag.filter(|d| d.dragged()) {
        let moved = d.drag_delta();
        off.y -= moved.y;
        off.x += if rtl { moved.x } else { -moved.x };
    }
    // The bars, in the window's direction.
    let _surface = crate::winui::Surface::enter(view.min.x, view.max.x);
    if need_v {
        let x = if rtl { view.min.x } else { port.max.x };
        let track = Rect::from_min_max(pos2(x, view.min.y), pos2(x + THICK, port.max.y));
        crate::scrollbar::bar(
            ui,
            id.with("pane-v"),
            track,
            true,
            content.y,
            port.height(),
            16.0,
            &mut off.y,
        );
    }
    if need_h {
        let track = Rect::from_min_max(pos2(port.min.x, port.max.y), pos2(port.max.x, view.max.y));
        crate::scrollbar::bar(
            ui,
            id.with("pane-h"),
            track,
            false,
            content.x,
            port.width(),
            16.0,
            &mut off.x,
        );
    }
    if need_v && need_h {
        let x = if rtl { view.min.x } else { port.max.x };
        crate::winui::fill(
            ui.painter(),
            x,
            port.max.y,
            x + THICK - 1.0,
            view.max.y - 1.0,
            crate::scrollbar::CORNER(),
        );
    }
    let off = off.clamp(Vec2::ZERO, max);
    if origin(off) != at {
        ui.ctx().request_repaint();
    }
    ui.ctx().data_mut(|d| d.insert_temp(key, off));
    out
}

/// The layout of a window the user resizes (#2848) whose layout is `least` points at the least,
/// drawn in the `has` points its client has now (a [`pane`]): what it has, never under `least`.
/// Where it has less than `least` (a screen smaller than the window's least size, #2888), that
/// side scrolls and the other loses the scroll bar's room, as a fixed window's [`shown`] adds it:
/// laid out wider by the bar, it would scroll that way too.
pub fn laid_out(least: Vec2, has: Vec2, ppp: f32) -> Vec2 {
    use crate::scrollbar::THICK;
    let (v, h) = bars(least, has, ppp);
    vec2(
        (has.x - if v { THICK } else { 0.0 }).max(least.x),
        (has.y - if h { THICK } else { 0.0 }).max(least.y),
    )
}

/// Which scroll bars a `content` needs in `view`: (vertical, horizontal), both in points, with
/// `ppp` device pixels to a point. A bar takes room from the other direction, which can make
/// that one needed too.
fn bars(content: Vec2, view: Vec2, ppp: f32) -> (bool, bool) {
    use crate::scrollbar::THICK;
    // One device pixel over is the window's client rounded down at the interface size (520
    // points at 125 % is 650 px, and the client came back 649), not content left out: both bars
    // showed over a window whose content was wholly visible (#672). Counted in whole device
    // pixels, so the conversion's float noise can't tip it either way.
    let over = |content: f32, view: f32| ((content - view) * ppp).round() > 1.0;
    let mut v = over(content.y, view.y);
    let h = over(content.x, view.x - if v { THICK } else { 0.0 });
    v = v || (h && over(content.y, view.y - THICK));
    (v, h)
}

/// How far to scroll (offset change) to bring `r` inside `port`, with a little margin; along x
/// from the trailing side in a right-to-left window (its offset runs leftwards).
fn into_view(r: Rect, port: Rect, rtl: bool) -> Vec2 {
    const MARGIN: f32 = 4.0;
    let along = |lo: f32, hi: f32, plo: f32, phi: f32| {
        if lo < plo {
            lo - plo - MARGIN
        } else if hi > phi {
            (hi - phi + MARGIN).min(lo - plo)
        } else {
            0.0
        }
    };
    let dx = along(r.min.x, r.max.x, port.min.x, port.max.x);
    let dy = along(r.min.y, r.max.y, port.min.y, port.max.y);
    vec2(if rtl { -dx } else { dx }, dy)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sizes offered, Ctrl + and Ctrl − through them, and a hand-edited value as the nearest.
    #[test]
    fn sizes_step_like_a_browsers_zoom() {
        assert_eq!(step(100), 100);
        assert_eq!(step(130), 125);
        assert_eq!(step(112), 110);
        assert_eq!(step(118), 120);
        assert_eq!(step(0), 100);
        assert_eq!(step(500), 200);
        assert_eq!(factor(175), 1.75);
        assert_eq!(of_zoom(1.5), 150);
        assert_eq!(of_zoom(1.3), 125);
        assert_eq!(of_zoom(1.1), 110);
        assert_eq!(next(100, true), 110);
        assert_eq!(next(120, true), 125);
        assert_eq!(next(175, true), 200);
        assert_eq!(next(200, true), 200);
        assert_eq!(next(125, false), 120);
        assert_eq!(next(110, false), 100);
        assert_eq!(next(100, false), 100);
    }

    /// #1311's screens, in pixels: a laptop at 125 % (the primary, 2560 × 1600) and a monitor at
    /// 100 % on its right (1920 × 1080), each with a 48 px taskbar.
    fn mixed_screens() -> [Screen; 2] {
        let screen = |l: f32, r: f32, b: f32| Screen {
            rect: Rect::from_min_max(pos2(l, 0.0), pos2(r, b)),
            work: Rect::from_min_max(pos2(l, 0.0), pos2(r, b - 48.0)),
        };
        [screen(0.0, 2560.0, 1600.0), screen(2560.0, 4480.0, 1080.0)]
    }

    fn inside(r: Rect, area: Rect) -> bool {
        area.contains_rect(r)
    }

    /// The main window on the 100 % monitor (#1311). Before: the dialog was placed in the main
    /// window's points (pixels there, at 100 %), and winit read that place at the scale of the
    /// screen the new window opens on, the primary's 125 %: the dialog went past the monitor's
    /// right edge, on no screen. Now: centred on the main window in pixels, on its monitor.
    #[test]
    fn a_dialog_opens_on_the_main_windows_screen_whatever_its_scale() {
        let screens = mixed_screens();
        let main = Rect::from_min_max(pos2(3400.0, 100.0), pos2(4400.0, 800.0));
        // A dialog of 600 × 450 points and its frame, at 100 %.
        let client = vec2(600.0, 450.0);
        let size = client + FRAME;

        // Before: the place in the main window's points (1 px each), read at 125 %.
        let main_ppp = 1.0;
        let main_pt = Rect::from_min_max(main.min / main_ppp, main.max / main_ppp);
        let outer = client + vec2(6.0, 29.0);
        let work_pt = Rect::from_min_max(
            screens[1].work.min / main_ppp,
            screens[1].work.max / main_ppp,
        );
        let p = keep_inside((main_pt.center() - outer / 2.0).round(), size, work_pt).round();
        let primary_scale = 1.25;
        let before = Rect::from_min_size(
            (p.to_vec2() * primary_scale).to_pos2(),
            size * primary_scale,
        );
        assert_eq!(before.min, pos2(4496.25, 263.75), "{before:?}");
        assert!(!seen(before, &screens), "before: on no screen: {before:?}");
        // The safety net alone brings such a window onto the main window's screen.
        let net = onto_screens(before, Some(main), &screens).expect("on no screen");
        assert!(inside(
            Rect::from_min_size(net, before.size()),
            screens[1].work
        ));

        // Now: centred on the main window, in pixels, wholly on its screen.
        let now = Rect::from_min_size(centred_on(main, size, &screens), size);
        assert_eq!(now.min, pos2(3592.0, 205.0), "{now:?}");
        assert!(inside(now, screens[1].work), "now: {now:?}");
        assert_eq!(onto_screens(now, Some(main), &screens), None);

        // The main window on the 125 % laptop: there too (it was right there already).
        let main = Rect::from_min_max(pos2(300.0, 200.0), pos2(1550.0, 1075.0));
        let size = (client + FRAME) * 1.25;
        let now = Rect::from_min_size(centred_on(main, size, &screens), size);
        assert!(inside(now, screens[0].work), "now: {now:?}");
    }

    /// A dialog larger than the main window's screen, or a main window half on each screen: the
    /// screen with most of the main window, the dialog's title bar inside its work area.
    #[test]
    fn a_dialog_stays_on_one_screen() {
        let screens = mixed_screens();
        // Mostly on the monitor, partly on the laptop.
        let main = Rect::from_min_max(pos2(2400.0, 100.0), pos2(3600.0, 900.0));
        assert_eq!(screen_of(main, &screens), Some(&screens[1]));
        let size = vec2(700.0, 500.0);
        let now = Rect::from_min_size(centred_on(main, size, &screens), size);
        assert!(inside(now, screens[1].work), "{now:?}");
        // Taller than the monitor's work area: its top on the screen.
        let tall = vec2(700.0, 1400.0);
        let p = centred_on(main, tall, &screens);
        assert_eq!(p.y, 0.0);
        assert!(p.x >= 2560.0 && p.x + 700.0 <= 4480.0, "{p:?}");
    }

    /// The safety net: a window on no screen (or showing a sliver) comes onto the main window's
    /// screen, else the primary; a minimized main window (at -32000) counts as the nearest one's.
    #[test]
    fn a_window_on_no_screen_is_brought_onto_one() {
        let screens = mixed_screens();
        let size = vec2(600.0, 400.0);
        let lost = Rect::from_min_size(pos2(5000.0, 300.0), size);
        let main = Rect::from_min_max(pos2(3000.0, 100.0), pos2(4000.0, 800.0));
        let p = onto_screens(lost, Some(main), &screens).expect("lost");
        assert!(
            inside(Rect::from_min_size(p, size), screens[1].work),
            "{p:?}"
        );
        let p = onto_screens(lost, None, &screens).expect("lost");
        assert!(
            inside(Rect::from_min_size(p, size), screens[0].work),
            "{p:?}"
        );
        // 20 pixels of it on the monitor: not enough to take it.
        let sliver = Rect::from_min_size(pos2(4460.0, 300.0), size);
        assert!(!seen(sliver, &screens));
        assert!(onto_screens(sliver, Some(main), &screens).is_some());
        // 100 pixels: the user's place, kept.
        let edge = Rect::from_min_size(pos2(4380.0, 300.0), size);
        assert_eq!(onto_screens(edge, Some(main), &screens), None);
        let minimized = Rect::from_min_size(pos2(-32000.0, -32000.0), vec2(160.0, 28.0));
        assert_eq!(screen_of(minimized, &screens), Some(&screens[0]));
        // No screens known: nothing to go by.
        assert_eq!(onto_screens(lost, Some(main), &[]), None);
    }

    /// Ctrl + / Ctrl = / Ctrl − / Ctrl 0 through egui as a window gets them: a step each, the
    /// zoom applied from the next frame; Shift (Ctrl + on a US keyboard) doesn't matter, and a
    /// plain + is typing, not a size.
    #[test]
    fn the_keys_step_the_size_like_a_browser() {
        let ctx = egui::Context::default();
        let press = |key: egui::Key, modifiers: egui::Modifiers| {
            let input = egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..Default::default()
            };
            // The new zoom applies at the next frame's start. (No renderer takes the font
            // atlas here.)
            ctx.run_ui(input, |ui| keys(ui.ctx()))
                .textures_delta
                .clear();
            ctx.run_ui(Default::default(), |_| {})
                .textures_delta
                .clear();
            of_zoom(ctx.zoom_factor())
        };
        let ctrl = egui::Modifiers::COMMAND;
        assert_eq!(press(egui::Key::Plus, ctrl), 110);
        assert_eq!(press(egui::Key::Plus, ctrl), 115);
        assert_eq!(press(egui::Key::Plus, ctrl), 120);
        assert_eq!(press(egui::Key::Plus, ctrl), 125);
        assert_eq!(press(egui::Key::Equals, ctrl), 150);
        assert_eq!(press(egui::Key::Plus, ctrl | egui::Modifiers::SHIFT), 175);
        assert_eq!(press(egui::Key::Plus, ctrl), 200);
        assert_eq!(press(egui::Key::Plus, ctrl), 200, "kept at the largest");
        assert_eq!(press(egui::Key::Minus, ctrl), 175);
        assert_eq!(press(egui::Key::Plus, egui::Modifiers::NONE), 175);
        assert_eq!(press(egui::Key::Num0, ctrl), 100);
        assert_eq!(press(egui::Key::Minus, ctrl), 100, "kept at the smallest");
    }

    /// Cut in height, a fixed layout's window is a scroll bar wider (if the room allows).
    #[test]
    fn a_cut_side_makes_room_for_its_scroll_bar() {
        use crate::scrollbar::THICK;
        let room = Some(vec2(667.0, 324.0));
        assert_eq!(shown(vec2(430.0, 506.0), room), vec2(430.0 + THICK, 324.0));
        assert_eq!(shown(vec2(430.0, 300.0), room), vec2(430.0, 300.0));
        assert_eq!(shown(vec2(660.0, 506.0), room), vec2(667.0, 324.0));
        assert_eq!(shown(vec2(760.0, 300.0), room), vec2(667.0, 300.0 + THICK));
    }

    /// A window larger than the room is made the room's size; never below a usable minimum.
    #[test]
    fn a_window_is_no_larger_than_the_screen() {
        let room = Some(vec2(667.0, 324.0));
        assert_eq!(fit(vec2(430.0, 506.0), room), vec2(430.0, 324.0));
        assert_eq!(fit(vec2(430.0, 506.0), None), vec2(430.0, 506.0));
        assert_eq!(
            fit(vec2(430.0, 506.0), Some(vec2(50.0, 50.0))),
            vec2(120.0, 120.0)
        );
    }

    /// Off the bottom-right: moved back in; larger than the area: its top-left (the title bar) in.
    #[test]
    fn a_window_is_kept_inside_the_work_area() {
        let area = Rect::from_min_max(pos2(0.0, 0.0), pos2(1366.0, 728.0));
        assert_eq!(
            keep_inside(pos2(1200.0, 600.0), vec2(400.0, 300.0), area),
            pos2(966.0, 428.0)
        );
        assert_eq!(
            keep_inside(pos2(-50.0, -80.0), vec2(1400.0, 900.0), area),
            pos2(0.0, 0.0)
        );
        assert_eq!(
            keep_inside(pos2(100.0, 100.0), vec2(400.0, 300.0), area),
            pos2(100.0, 100.0)
        );
    }

    /// The screen grows (1440p to 4K): a window centred on the smaller one stays centred
    /// on the bigger one, instead of keeping its pixels in the top-left area; a window in
    /// the bottom-right corner keeps its centre's share of the screen; a window larger
    /// than the new area keeps its title bar on it. The same size on another monitor
    /// (moved by the user) is not a new screen: no remapping.
    #[test]
    fn a_window_follows_a_screen_that_changed_size() {
        let small = work(0.0, 0.0, 2560.0, 1440.0);
        let big = work(0.0, 0.0, 3840.0, 2160.0);
        let centred = Rect::from_center_size(pos2(1280.0, 720.0), vec2(1000.0, 600.0));
        assert_eq!(
            remapped(small, big, centred),
            Some(pos2(1420.0, 780.0)),
            "centred stays centred: {centred:?}"
        );
        let corner = Rect::from_min_size(pos2(1560.0, 840.0), vec2(1000.0, 600.0));
        assert_eq!(remapped(small, big, corner), Some(pos2(2590.0, 1410.0)));
        let tall = Rect::from_center_size(pos2(1280.0, 720.0), vec2(1000.0, 2400.0));
        assert_eq!(remapped(small, big, tall), Some(pos2(1420.0, 0.0)));
        let other = work(2560.0, 0.0, 5120.0, 1440.0);
        assert_eq!(remapped(small, other, centred), None);
        // Dragged onto a bigger monitor beside it: left where the user put it, never thrown
        // to an edge of the new one.
        let beside = work(2560.0, 0.0, 6400.0, 2160.0);
        let moved = Rect::from_center_size(pos2(4480.0, 1080.0), vec2(1000.0, 600.0));
        assert_eq!(remapped(small, beside, moved), None);
    }

    /// A bar only where the content is larger; one bar's room can make the other needed.
    #[test]
    fn scroll_bars_only_where_needed() {
        assert_eq!(
            bars(vec2(430.0, 506.0), vec2(430.0, 506.0), 1.0),
            (false, false)
        );
        assert_eq!(
            bars(vec2(430.0, 506.0), vec2(600.0, 400.0), 1.0),
            (true, false)
        );
        assert_eq!(
            bars(vec2(760.0, 300.0), vec2(700.0, 400.0), 1.0),
            (false, true)
        );
        // Only taller, but the vertical bar leaves too little width.
        assert_eq!(
            bars(vec2(440.0, 506.0), vec2(450.0, 400.0), 1.0),
            (true, true)
        );
    }

    /// The focused control brought into view: below the port scrolls down, above scrolls up,
    /// inside nothing; right-to-left runs the other way along x.
    #[test]
    fn the_focused_control_is_scrolled_into_view() {
        let port = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 300.0));
        let below = Rect::from_min_max(pos2(10.0, 320.0), pos2(80.0, 341.0));
        assert_eq!(into_view(below, port, false), vec2(0.0, 45.0));
        let above = Rect::from_min_max(pos2(10.0, -30.0), pos2(80.0, -9.0));
        assert_eq!(into_view(above, port, false), vec2(0.0, -34.0));
        let inside = Rect::from_min_max(pos2(10.0, 10.0), pos2(80.0, 31.0));
        assert_eq!(into_view(inside, port, false), Vec2::ZERO);
        let right = Rect::from_min_max(pos2(420.0, 10.0), pos2(480.0, 31.0));
        assert_eq!(into_view(right, port, false), vec2(84.0, 0.0));
        assert_eq!(into_view(right, port, true), vec2(-84.0, 0.0));
    }

    /// #672: a client one device pixel short of the content is the window's size rounded down
    /// at the interface size, not a line of the content left out; the old half-point allowance
    /// put both bars up here.
    #[test]
    fn a_pixel_rounded_off_needs_no_bar() {
        assert_eq!(
            bars(vec2(650.0, 500.0), vec2(649.0, 500.0), 1.0),
            (false, false)
        );
        assert_eq!(
            bars(vec2(650.0, 500.0), vec2(650.0, 499.0), 1.0),
            (false, false)
        );
    }

    /// #672 at 125 %, where a device pixel is 0.8 points: the 649 px client of a 650 px
    /// (520-point) window needs no bar, one two pixels short does.
    #[test]
    fn a_device_pixel_at_125_percent() {
        let view = |px: f32| vec2(px / 1.25, 400.0);
        assert_eq!(bars(vec2(520.0, 300.0), view(649.0), 1.25), (false, false));
        assert_eq!(bars(vec2(520.0, 300.0), view(648.0), 1.25), (false, true));
        // At 200 % a point is two pixels: a point short is content left out.
        assert_eq!(
            bars(vec2(520.0, 300.0), vec2(519.0, 400.0), 2.0),
            (false, true)
        );
    }

    /// Content two pixels over is content to scroll to, and the bar it puts up takes room from the
    /// other direction, as Win32's do.
    #[test]
    fn content_left_out_needs_its_bar() {
        // Two pixels wider, well short of the height: the horizontal bar only.
        assert_eq!(
            bars(vec2(651.0, 480.0), vec2(649.0, 500.0), 1.0),
            (false, true)
        );
        // Two pixels taller, 20 narrower than the view: the vertical bar only.
        assert_eq!(
            bars(vec2(630.0, 502.0), vec2(650.0, 500.0), 1.0),
            (true, false)
        );
        // Filling the width and two pixels wider: the horizontal bar's 17 px also leave it too
        // tall, so both, as Win32 decides them.
        assert_eq!(
            bars(vec2(651.0, 500.0), vec2(649.0, 500.0), 1.0),
            (true, true)
        );
    }

    /// A progress window (details shown) and a Download complete window as Windows frames them,
    /// at the scale `k`, in screen pixels.
    fn progress_px(k: f32) -> Vec2 {
        (vec2(550.0, 444.0) * k).round()
    }
    fn complete_px(k: f32) -> Vec2 {
        (vec2(461.0, 244.0) * k).round()
    }

    /// Windows of `sizes` opened one after the other into the stack, each where [`stacked`] puts
    /// it, at the scale `k` (gap 8 and step 28 points).
    fn open_stack(area: Rect, sizes: &[Vec2], k: f32, rtl: bool) -> Vec<Rect> {
        let mut taken = Vec::new();
        for &s in sizes {
            let p = stacked(area, s, &taken, 8.0 * k, 28.0 * k, rtl);
            taken.push(Rect::from_min_size(p, s));
        }
        taken
    }

    fn work(l: f32, t: f32, r: f32, b: f32) -> Rect {
        Rect::from_min_max(pos2(l, t), pos2(r, b))
    }

    /// #3020 on 1920 × 1080 at 100 % (a 48 px taskbar): the first in the bottom right corner, 8 px
    /// from both edges; the second straight above it, 8 px apart; the third starts the second
    /// column, 8 px further left, on the bottom again; six fill three columns, each whole on the
    /// screen and apart from every other; the seventh to the tenth open over the stack, each a
    /// step further in and up, none exactly over another.
    #[test]
    fn download_windows_stack_up_from_the_bottom_right_corner() {
        let area = work(0.0, 0.0, 1920.0, 1032.0);
        let s = progress_px(1.0);
        let w = open_stack(area, &[s; 10], 1.0, false);
        assert_eq!(w[0].max, pos2(1912.0, 1024.0), "the corner");
        assert_eq!(w[1].min.x, w[0].min.x, "the same column");
        assert_eq!(w[0].min.y - w[1].max.y, 8.0, "8 px apart");
        assert_eq!(w[2].max, pos2(w[0].min.x - 8.0, 1024.0), "the next column");
        assert_eq!(w[3].min.x, w[2].min.x);
        assert_eq!(w[4].max.x, w[2].min.x - 8.0, "the third column");
        for (i, a) in w[..6].iter().enumerate() {
            assert!(area.contains_rect(*a), "{i} on the screen: {a:?}");
            for b in &w[i + 1..6] {
                assert!(apart(*a, &[*b], 8.0), "{a:?} and {b:?} overlap");
            }
        }
        for (i, r) in w[6..].iter().enumerate() {
            let k = (i + 1) as f32;
            assert_eq!(
                r.min,
                w[0].min + vec2(-28.0, -28.0) * k,
                "over the stack, step {k}"
            );
            assert!(area.contains_rect(*r));
        }
    }

    /// Right to left (#3020): the same stack mirrored, from the bottom left corner, the next
    /// column to its right.
    #[test]
    fn download_windows_stack_from_the_bottom_left_in_right_to_left() {
        let area = work(0.0, 0.0, 1920.0, 1032.0);
        let w = open_stack(area, &[progress_px(1.0); 3], 1.0, true);
        assert_eq!(w[0].min.x, 8.0);
        assert_eq!(w[0].max.y, 1024.0);
        assert_eq!(w[1].min.x, 8.0);
        assert_eq!(w[0].min.y - w[1].max.y, 8.0);
        assert_eq!(w[2].min.x, w[0].max.x + 8.0);
        assert_eq!(w[2].max.y, 1024.0);
    }

    /// A window that closes leaves its place to the next one to open; the others stay where they
    /// are (they never move under the pointer).
    #[test]
    fn a_closed_download_windows_place_goes_to_the_next_one() {
        let area = work(0.0, 0.0, 1920.0, 1032.0);
        let s = progress_px(1.0);
        let mut w = open_stack(area, &[s; 4], 1.0, false);
        let gone = w.remove(1);
        let next = stacked(area, s, &w, 8.0, 28.0, false);
        assert_eq!(next, gone.min, "the place it left");
        // With the first two gone, the next takes the corner.
        let rest = vec![w[1], w[2]];
        assert_eq!(stacked(area, s, &rest, 8.0, 28.0, false), w[0].min);
    }

    /// A Download complete window (narrower, shorter) in the same stack: its right edge lines up
    /// with the progress window's below it, 8 px above it; the columns stay as wide as the widest.
    #[test]
    fn download_windows_of_two_sizes_line_up() {
        let area = work(0.0, 0.0, 1920.0, 1032.0);
        let w = open_stack(
            area,
            &[
                progress_px(1.0),
                complete_px(1.0),
                complete_px(1.0),
                complete_px(1.0),
            ],
            1.0,
            false,
        );
        assert_eq!(w[1].max.x, w[0].max.x, "the trailing edges line up");
        assert_eq!(w[0].min.y - w[1].max.y, 8.0);
        // 1032 - 8 - 444 - 8 - 244 - 8 = 320 px left above them: room for one more of 244.
        assert_eq!(w[2].max.x, w[0].max.x);
        assert_eq!(w[1].min.y - w[2].max.y, 8.0);
        assert!(w[2].min.y >= 8.0);
        // The fourth: the next column, as far from the first as the widest window and a gap.
        assert_eq!(w[3].max.x, w[0].min.x - 8.0);
    }

    /// Screens of other sizes and scales: everything in screen pixels, the gap and the step at
    /// the scale. A small screen holds two (each whole), then they open over the stack; a
    /// 1440p screen at 150 % and a 4K one at 200 % hold six; a second screen left of and above
    /// the primary (negative coordinates) has the stack in its own corner.
    #[test]
    fn download_windows_stack_on_screens_of_every_size_and_scale() {
        // 1366 × 768 at 100 %, a 40 px taskbar: one row (444 + 2 gaps of 8 in 728), two columns.
        let small = work(0.0, 0.0, 1366.0, 728.0);
        let w = open_stack(small, &[progress_px(1.0); 5], 1.0, false);
        assert_eq!(w[0].max, pos2(1358.0, 720.0));
        assert_eq!(w[1].max, pos2(w[0].min.x - 8.0, 720.0));
        assert!(w[..2].iter().all(|r| small.contains_rect(*r)));
        assert_eq!(w[2].min, w[0].min + vec2(-28.0, -28.0));
        assert_eq!(w[4].min, w[0].min + vec2(-84.0, -84.0));
        // 1366 × 768 at 125 %: the window is 688 px wide, so one column; still whole.
        let w = open_stack(small, &[progress_px(1.25); 2], 1.25, false);
        assert_eq!(w[0].max, pos2(1356.0, 718.0));
        assert!(small.contains_rect(w[0]));
        assert_eq!(w[1].min, w[0].min + vec2(-35.0, -35.0));
        // 2560 × 1440 at 150 % (a 72 px taskbar): 825 × 666, two rows of three columns.
        let qhd = work(0.0, 0.0, 2560.0, 1368.0);
        let w = open_stack(qhd, &[progress_px(1.5); 7], 1.5, false);
        assert_eq!(w[0].max, pos2(2548.0, 1356.0));
        assert_eq!(w[0].min.y - w[1].max.y, 12.0, "the gap at 150 %");
        assert_eq!(w[2].max.x, w[0].min.x - 12.0);
        assert!(w[..6].iter().all(|r| qhd.contains_rect(*r)));
        assert_eq!(w[6].min, w[0].min + vec2(-42.0, -42.0));
        // 3840 × 2160 at 200 % (a 96 px taskbar): the same six.
        let uhd = work(0.0, 0.0, 3840.0, 2064.0);
        let w = open_stack(uhd, &[progress_px(2.0); 6], 2.0, false);
        assert_eq!(w[0].max, pos2(3824.0, 2048.0));
        assert!(w.iter().all(|r| uhd.contains_rect(*r)));
        assert_eq!(w[4].max.x, 3824.0 - 2.0 * (1100.0 + 16.0));
        // A screen left of and above the primary.
        let left = work(-1920.0, -1080.0, 0.0, -48.0);
        let w = open_stack(left, &[progress_px(1.0); 2], 1.0, false);
        assert_eq!(w[0].max, pos2(-8.0, -56.0));
        assert!(w.iter().all(|r| left.contains_rect(*r)));
    }

    /// A window the user moved (or resized) stays where they put it: the stack goes around it
    /// (one moved into the corner pushes the next one up), and one moved away leaves room.
    #[test]
    fn download_windows_stack_around_one_the_user_moved() {
        let area = work(0.0, 0.0, 1920.0, 1032.0);
        let s = progress_px(1.0);
        // Moved by the user over the corner, a little off the stack's place.
        let moved = Rect::from_min_size(pos2(1300.0, 600.0), s);
        let p = stacked(area, s, &[moved], 8.0, 28.0, false);
        let r = Rect::from_min_size(p, s);
        assert!(apart(r, &[moved], 8.0), "{r:?}");
        assert!(area.contains_rect(r));
        assert_eq!(r.max.y, moved.min.y - 8.0, "above the moved one");
        // Moved to the top left of the screen: the corner is free.
        let away = Rect::from_min_size(pos2(20.0, 20.0), s);
        assert_eq!(
            stacked(area, s, &[away], 8.0, 28.0, false),
            pos2(1362.0, 580.0)
        );
    }

    /// A finished download's Download complete opens in its progress window's place: the same
    /// bottom and trailing edges (the stack's corner stays put); one larger doesn't (None).
    #[test]
    fn download_complete_takes_its_progress_windows_place() {
        let area = work(0.0, 0.0, 1920.0, 1032.0);
        let w = open_stack(area, &[progress_px(1.0); 3], 1.0, false);
        let done = complete_px(1.0);
        let p = in_place_of(w[1], done, false).expect("fits");
        assert_eq!(p + done, w[1].max, "bottom right on the progress window's");
        let p = in_place_of(w[1], done, true).expect("fits");
        assert_eq!(
            pos2(p.x, p.y + done.y),
            pos2(w[1].min.x, w[1].max.y),
            "right to left"
        );
        let small = Rect::from_min_size(w[0].min, done);
        assert_eq!(in_place_of(small, progress_px(1.0), false), None);
    }

    /// A window taller than the screen keeps its title bar on it.
    #[test]
    fn a_download_window_larger_than_the_screen_keeps_its_title_bar_on_it() {
        let area = work(0.0, 0.0, 800.0, 560.0);
        let p = stacked(area, vec2(900.0, 700.0), &[], 8.0, 28.0, false);
        assert_eq!(p, pos2(0.0, 0.0));
    }

    /// No work area known (macOS, Wayland, off-screen): a step down and to the trailing side for
    /// each window in the way, the first step free.
    #[test]
    fn download_windows_cascade_where_the_screen_is_unknown() {
        let first = pos2(400.0, 300.0);
        let s = progress_px(1.0);
        assert_eq!(cascaded(first, s, &[], 28.0, false, None), first);
        let one = Rect::from_min_size(first, s);
        assert_eq!(
            cascaded(first, s, &[one], 28.0, false, None),
            pos2(428.0, 328.0)
        );
        assert_eq!(
            cascaded(first, s, &[one], 28.0, true, None),
            pos2(372.0, 328.0)
        );
        let two = Rect::from_min_size(pos2(428.0, 328.0), s);
        assert_eq!(
            cascaded(first, s, &[two], 28.0, false, None),
            first,
            "the first closed: its place again"
        );
        assert_eq!(
            cascaded(first, s, &[one, two], 28.0, false, None),
            pos2(456.0, 356.0)
        );
        // It doesn't go down for ever: the eleventh begins again beside the first.
        let ten: Vec<Rect> = (0..10)
            .map(|k| Rect::from_min_size(first + vec2(28.0, 28.0) * k as f32, s))
            .collect();
        assert_eq!(
            cascaded(first, s, &ten, 28.0, false, None),
            pos2(372.0, 300.0)
        );
    }
}
