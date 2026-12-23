//! The main window in a phone's layout (Android, in either orientation; `MDM_PHONE`): one
//! column, as the owner's approved phone design draws it (#2133's next part). A bar at the top
//! names the page; the Downloads page shows how the downloads go (the speed, Pause all, a meter
//! of them together), the categories as chips, then the list, its rows tall enough for a finger,
//! each with its type's tile, its name and source, its progress and its own button; MDM's green
//! "Add link" floats over it; a bar at the bottom holds the five pages (Downloads, Home,
//! Browser, Queues, Settings), the chosen one underlined in the accent. Downloads is where the app
//! opens, as the desktop opens on its list; Home is the dashboard (`phone_home`): the rate, the
//! counts, the storage, the connection and the next queue. Windows open as pages over it, or
//! as sheets rising from the bottom (Add a link). Everything a command does is the desktop's
//! ([`App::run`]): only the layout differs.
//!
//! Every colour is MDM's own palette (`phonekit::tones`, light or dark as the phone's own
//! setting picks, `theme::update`); MDM's green only for what starts a download.
//!
//! `MDM_PHONE=1` lays the main window out so on a desktop too, to look at it (a test copy's
//! window, as `MDM_ZOOM`).

use super::*;

/// The top bar's height (a page's title and its buttons): Material's small top app bar.
const BAR_H: f32 = crate::phonekit::dp::APP_BAR;
/// The bottom bar's height: the pages, each an icon in its indicator over its name.
const NAV_H: f32 = crate::phonekit::dp::NAV;
/// A button a finger presses: Android's 48 dp touch target.
const TOUCH: f32 = 48.0;
/// The space around the bars' contents.
const PAD: f32 = 16.0;
/// The margin of the cards and the list from the screen's sides.
const EDGE: f32 = 12.0;

/// The width a sheet's contents can use ([`sheet`]): the window's, in the page's own points
/// (a desktop window's layout drawn on a phone is zoomed by the font scale, [`legacy_zoom`]).
pub fn sheet_width(ctx: &egui::Context) -> f32 {
    ctx.content_rect().width() / legacy_zoom()
}

/// The height a sheet's contents can use ([`sheet`]): the window's (above the soft keyboard while
/// it is up, `android.rs`), less its top bar.
pub fn sheet_height(ctx: &egui::Context) -> f32 {
    ctx.content_rect().height() / legacy_zoom() - BAR_H
}

/// How much larger a desktop window's fixed layout drawn on the phone is drawn: the font size
/// set in Android's settings. Only that fallback needs it (a [`sheet`] not marked
/// [`sheet_native`], which [`desktop_window`] logs, and the room it gets: [`sheet_width`],
/// [`sheet_height`]); the phone's bars, pages and sheets are in dp, and their text alone
/// follows the font size (`phonekit::text_scale`).
pub(crate) fn legacy_zoom() -> f32 {
    // On Android only: the desktop's look at the phone's layout (MDM_PHONE, MDM_FONT_SCALE)
    // sizes its own window from these rooms, which would shrink it.
    if cfg!(target_os = "android") {
        crate::phonekit::text_scale()
    } else {
        1.0
    }
}

/// `body` laid out in `rect` drawn `s` times larger, from `rect`'s top left (input too), in a
/// layer of its own: it gets a room `s` times smaller than `rect`.
pub(crate) fn zoomed<R>(
    ui: &mut Ui,
    id: egui::Id,
    rect: egui::Rect,
    s: f32,
    body: impl FnOnce(&mut Ui, egui::Rect) -> R,
) -> R {
    if (s - 1.0).abs() < 0.005 {
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        inner.set_clip_rect(rect.intersect(ui.clip_rect()));
        return body(&mut inner, rect);
    }
    let layer = egui::LayerId::new(ui.layer_id().order, id.with("zoomed"));
    let parent = ui
        .ctx()
        .layer_transform_to_global(ui.layer_id())
        .unwrap_or(egui::emath::TSTransform::IDENTITY);
    let zoom = egui::emath::TSTransform::new(rect.min.to_vec2() * (1.0 - s), s);
    ui.ctx().set_transform_layer(layer, parent * zoom);
    ui.ctx().set_sublayer(ui.layer_id(), layer);
    let room = egui::Rect::from_min_size(rect.min, rect.size() / s);
    let mut inner = ui.new_child(egui::UiBuilder::new().layer_id(layer).max_rect(room));
    inner.set_clip_rect(room);
    body(&mut inner, room)
}

fn sheet_rise_key() -> egui::Id {
    egui::Id::unique("phone-sheet-rise")
}

/// The next [`sheet`] drawn rises from the bottom of the screen over the dimmed page, `height`
/// tall for its contents (Add a link, as the design has it), instead of covering the screen: a
/// handle, MDM's icon and the title over the contents; a tap above it closes it, as × does.
pub(crate) fn sheet_rise(ctx: &egui::Context, height: f32) {
    ctx.data_mut(|d| d.insert_temp(sheet_rise_key(), height));
}

fn sheet_native_key() -> egui::Id {
    egui::Id::unique("phone-sheet-native")
}

/// The next [`sheet`] drawn is built from phonekit's parts, whose text follows the font size
/// itself: it isn't drawn larger as a whole ([`legacy_zoom`]).
pub(crate) fn sheet_native(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(sheet_native_key(), true));
}

/// Whether the next [`sheet`] is built from phonekit's parts ([`sheet_native`]); a window
/// that isn't is a desktop window drawn on the phone ([`desktop_window`]).
pub(crate) fn next_sheet_native(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(sheet_native_key()))
        .unwrap_or(false)
}

/// The guard that keeps the desktop's windows off the phone: a desktop window's layout drawn
/// on a phone (`dialogs::window` without [`sheet_native`]) logs, once each time it opens,
/// "desktop window on the phone: <id>", which the Android smoke test (tools/android/smoke.sh)
/// fails on. Every phone screen is built from phonekit's parts.
pub(crate) fn desktop_window(ctx: &egui::Context, id: &str) {
    let key = egui::Id::unique(("phone-desktop-window", id.to_owned()));
    let pass = ctx.cumulative_pass_nr();
    let last = ctx.data(|d| d.get_temp::<u64>(key));
    if last.is_none_or(|l| l + 1 < pass) {
        tracing::error!("desktop window on the phone: {id}");
    }
    ctx.data_mut(|d| d.insert_temp(key, pass));
}

/// A window on a phone (a dialog, a download's progress): a page over the whole main window,
/// as Android's apps show one, with its title in a top bar whose × closes it as the desktop
/// window's × does; or a sheet rising from the bottom ([`sheet_rise`]). It isn't an egui
/// window: those are placed and framed by egui, can be dragged, and give a screen reader's root
/// to whichever was drawn last. `body` lays out the page under the bar, in its own width
/// ([`sheet_width`]); `bg` is the window's own background, which the phone's page colour takes
/// the place of. Returns its answer, and whether × was tapped (or the dimmed page above a sheet).
pub(crate) fn sheet<R>(
    ctx: &egui::Context,
    id: egui::Id,
    title: &str,
    bg: egui::Color32,
    body: impl FnOnce(&mut Ui) -> R,
) -> (R, bool) {
    let _ = bg;
    // A desktop window's fixed layout: drawn larger by the font scale (`legacy_zoom`), in a
    // room as much smaller.
    let screen_room = ctx.content_rect();
    let native = ctx
        .data_mut(|d| d.remove_temp::<bool>(sheet_native_key()))
        .is_some();
    let s = if native { 1.0 } else { legacy_zoom() };
    let room = egui::Rect::from_min_size(screen_room.min, screen_room.size() / s);
    let zoom = egui::emath::TSTransform::new(screen_room.min.to_vec2() * (1.0 - s), s);
    let rise = ctx.data_mut(|d| d.remove_temp::<f32>(sheet_rise_key()));
    if let Some(height) = rise {
        ctx.set_transform_layer(egui::LayerId::new(egui::Order::Foreground, id), zoom);
        return rising_sheet(ctx, id, title, room, height, body);
    }
    // Opening, it comes in from the trailing side and fades in, as Android's pages do.
    let shown = entrance(ctx, id, 0.25);
    let from = screen_room.width() * 0.3 * (1.0 - shown);
    ctx.set_transform_layer(
        egui::LayerId::new(egui::Order::Foreground, id),
        egui::emath::TSTransform::from_translation(egui::vec2(
            if winui::rtl() { -from } else { from },
            0.0,
        )) * zoom,
    );
    egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(room.min)
        .movable(false)
        .constrain(false)
        // Opaque from its first frame: fading in, the page under it showed through it.
        .fade_in(false)
        .show(ctx, |ui| {
            ui.set_min_size(room.size());
            ui.set_max_size(room.size());
            let full = room;
            // The page takes the taps that miss its controls (the list under it gets none), and
            // is a window for a screen reader, named by its title.
            let page = ui.interact(full, id.with("page"), egui::Sense::click());
            let name = title.to_owned();
            page.widget_info(move || egui::WidgetInfo::labeled(egui::Role::Window, true, &name));
            ui.painter()
                .rect_filled(full, 0.0, crate::phonekit::tones().surface);
            let _surface = winui::Surface::enter(full.min.x, full.max.x);
            let top = egui::Rect::from_min_size(full.min, egui::vec2(full.width(), BAR_H));
            top_bar(ui, top);
            let close_at = egui::Rect::from_min_size(
                pos2(top.min.x + 4.0, top.min.y + (BAR_H - TOUCH) / 2.0),
                egui::vec2(TOUCH, TOUCH),
            );
            // A page within the window ([`sheet_back`]): ←, which goes back (as Back does).
            let back = ctx
                .data_mut(|d| d.remove_temp::<bool>(sheet_back_key()))
                .is_some();
            let tapped = bar_button(
                ui,
                close_at,
                id.with(("close", back)),
                if back { Glyph::Back } else { Glyph::Close },
                if back {
                    crate::i18n::t("Back")
                } else {
                    crate::i18n::t("Close")
                },
            );
            if tapped && back {
                ui.ctx().input_mut(|i| {
                    i.events.push(egui::Event::Key {
                        key: egui::Key::Escape,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    });
                });
            }
            let closed = tapped && !back;
            let tx = close_at.max.x + 4.0;
            let shown = elide(ui, title, font_bold(18.0), top.max.x - PAD - tx);
            lead_text(
                ui,
                pos2(tx, top.center().y),
                &shown,
                font_bold(18.0),
                crate::phonekit::tones().on_surface,
            );
            let below = egui::Rect::from_min_max(pos2(full.min.x, top.max.y), full.max);
            let mut rest = ui.new_child(egui::UiBuilder::new().max_rect(below));
            (body(&mut rest), closed)
        })
        .inner
}

/// [`sheet`] rising from the bottom of `room` over the dimmed page, `height` tall under its
/// handle and title (as much of the screen as it has, the rest scrolled by the body).
fn rising_sheet<R>(
    ctx: &egui::Context,
    id: egui::Id,
    title: &str,
    room: egui::Rect,
    height: f32,
    body: impl FnOnce(&mut Ui) -> R,
) -> (R, bool) {
    // The handle, MDM's icon and the title; only the handle where the window is too short for
    // the whole sheet (split screen, the keyboard up): its contents have the room, and scroll
    // in it (a finger moves them, `dialogs::scroll`) so the buttons are reached.
    let fits = height + 62.0 + 20.0 <= room.height() - 24.0;
    let head = if fits { 62.0 } else { 24.0 };
    // Going on from the sheet before it ([`sheet_continues`], a few frames ago at most): shown
    // whole from its first frame.
    let pass = ctx.cumulative_pass_nr();
    let first = ctx
        .data(|d| d.get_temp::<(f64, u64)>(id.with("entrance")))
        .is_none_or(|(_, last)| last + 1 < pass);
    if first
        && ctx
            .data_mut(|d| d.remove_temp::<u64>(sheet_continues_key()))
            .is_some_and(|at| at + 10 >= pass)
    {
        let now = ctx.input(|i| i.time);
        ctx.data_mut(|d| d.insert_temp(id.with("entrance"), (now - 10.0, pass)));
    }
    let shown = entrance(ctx, id, 0.25);
    let total = (height + head + 20.0).min(room.height() - if fits { 24.0 } else { 4.0 });
    let top_y = room.max.y - total * shown;
    egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(room.min)
        .movable(false)
        .constrain(false)
        .show(ctx, |ui| {
            ui.set_min_size(room.size());
            ui.set_max_size(room.size());
            // The page behind, dimmed: a tap there closes the sheet.
            let scrim = ui.interact(room, id.with("scrim"), egui::Sense::click());
            let dim = if colors().dark { 140.0 } else { 97.0 };
            ui.painter().rect_filled(
                room,
                0.0,
                egui::Color32::from_black_alpha((dim * shown) as u8),
            );
            let panel = egui::Rect::from_min_max(pos2(room.min.x, top_y), room.max);
            let p = ui.painter();
            let shadow = egui::epaint::Shadow {
                offset: [0, -6],
                blur: 24,
                spread: 0,
                color: egui::Color32::from_black_alpha(56),
            };
            // Material's bottom sheet: 28 dp top corners, the container's face.
            let corners = egui::CornerRadius {
                nw: 28,
                ne: 28,
                sw: 0,
                se: 0,
            };
            p.add(shadow.as_shape(panel, corners));
            p.rect_filled(panel, corners, crate::phonekit::tones().container);
            // The sheet takes the taps that miss its controls; for a screen reader it is a
            // window named by its title.
            let page = ui.interact(panel, id.with("page"), egui::Sense::click());
            let name = title.to_owned();
            page.widget_info(move || egui::WidgetInfo::labeled(egui::Role::Window, true, &name));
            let _surface = winui::Surface::enter(room.min.x, room.max.x);
            // The handle, then MDM's icon and the title.
            p.rect_filled(
                egui::Rect::from_center_size(
                    pos2(panel.center().x, panel.min.y + 12.0),
                    egui::vec2(36.0, 4.0),
                ),
                2.0,
                crate::phonekit::tones()
                    .on_surface_variant
                    .gamma_multiply(0.4),
            );
            if fits {
                // The title, Material's Title Large, from the sheet's start.
                let head_y = panel.min.y + 42.0;
                let g = crate::phonekit::layout(
                    ui,
                    title,
                    crate::phonekit::Type::TitleLarge.font_capped(1.3),
                    crate::phonekit::tones().on_surface,
                    room.width() - 2.0 * 24.0,
                    1,
                );
                let gh = g.size().y;
                let x = crate::phonekit::start_x(room, 24.0);
                crate::phonekit::draw_from_start(ui, g, x, head_y - gh / 2.0);
            }
            let below = egui::Rect::from_min_max(pos2(room.min.x, panel.min.y + head), room.max);
            let mut rest = ui.new_child(egui::UiBuilder::new().max_rect(below));
            rest.set_clip_rect(below.intersect(ui.clip_rect()));
            // (The dialog scrolls its own layout when the screen is shorter: `dialogs::scroll`.)
            let out = body(&mut rest);
            let outside = scrim.clicked()
                && !scrim
                    .interact_pointer_pos()
                    .is_some_and(|p| panel.contains(p));
            (out, outside)
        })
        .inner
}

/// How far the entrance of what `id` names has come, from 0 to 1, eased out (fast, then
/// settling) over `secs`: counted from the first pass it is drawn in after one it wasn't, so it
/// plays each time it opens. Asks for the frames it needs.
fn sheet_continues_key() -> egui::Id {
    egui::Id::unique("phone-sheet-continues")
}

/// The next sheet that rises ([`sheet_rise`]) goes on from the one closing now (Add a link's
/// address, then its file): it is there at once, without rising again, so the two read as one.
pub(crate) fn sheet_continues(ctx: &egui::Context) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(sheet_continues_key(), pass));
}

fn entrance(ctx: &egui::Context, id: egui::Id, secs: f64) -> f32 {
    let now = ctx.input(|i| i.time);
    let pass = ctx.cumulative_pass_nr();
    let key = id.with("entrance");
    let since = match ctx.data(|d| d.get_temp::<(f64, u64)>(key)) {
        Some((since, last)) if last + 1 >= pass => since,
        _ => now,
    };
    ctx.data_mut(|d| d.insert_temp(key, (since, pass)));
    let t = ((now - since) / secs).clamp(0.0, 1.0) as f32;
    if t < 1.0 {
        ctx.request_repaint();
    }
    1.0 - (1.0 - t).powi(3)
}

/// A big button's height on a phone's page ([`button_rects`]): 40 points, a finger's.
pub(crate) const BUTTON_H: f32 = 40.0;

/// Where a phone's page puts its `n` buttons, from English y `top` of a page `width` wide (both
/// relative to the page's origin `o`, as `winui::r` takes them): big buttons across the page,
/// the first alone on its row when `lead` (the page's main action), the rest two by two. The
/// screen rects in the buttons' order, and the height the rows take.
pub(crate) fn button_rects(
    o: Pos2,
    top: f32,
    width: f32,
    n: usize,
    lead: bool,
) -> (Vec<egui::Rect>, f32) {
    const MARGIN: f32 = 11.0;
    const GAP: f32 = 8.0;
    let full = width - 2.0 * MARGIN;
    let half = (full - GAP) / 2.0;
    let mut rects = Vec::with_capacity(n);
    let mut y = top;
    let mut k = 0;
    if lead && n > 0 {
        rects.push(winui::r(o, MARGIN, y, full, BUTTON_H));
        y += BUTTON_H + GAP;
        k = 1;
    }
    while k < n {
        if k + 1 < n {
            rects.push(winui::r(o, MARGIN, y, half, BUTTON_H));
            rects.push(winui::r(o, MARGIN + half + GAP, y, half, BUTTON_H));
            k += 2;
        } else {
            rects.push(winui::r(o, MARGIN, y, full, BUTTON_H));
            k += 1;
        }
        y += BUTTON_H + GAP;
    }
    (rects, (y - GAP - top).max(0.0))
}

/// How much taller a window is on a phone for `rows` rows of big buttons ([`button_rects`])
/// where the desktop has one row of 21 pt buttons; nothing elsewhere.
pub(crate) fn phone_buttons_extra(ctx: &egui::Context, rows: usize) -> f32 {
    if active(ctx) {
        rows as f32 * (BUTTON_H + 8.0) - 21.0
    } else {
        0.0
    }
}

/// A window's two buttons: big across its `width` from English y `top` on a phone ([`button_rects`]),
/// the desktop's `a` and `b` elsewhere.
pub(crate) fn pair_or(
    ctx: &egui::Context,
    o: Pos2,
    top: f32,
    width: f32,
    a: egui::Rect,
    b: egui::Rect,
) -> (egui::Rect, egui::Rect) {
    if active(ctx) {
        let (r, _) = button_rects(o, top, width, 2, false);
        (r[0], r[1])
    } else {
        (a, b)
    }
}

/// The width a window lays itself out in: the phone's page's on a phone (its controls take the
/// room it has), `desktop` elsewhere.
pub(crate) fn layout_width(ctx: &egui::Context, desktop: f32) -> f32 {
    if active(ctx) {
        sheet_width(ctx)
    } else {
        desktop
    }
}

/// A page laid out wider than the phone (a desktop window's layout: Download video, the
/// Scheduler...) drawn smaller to fit its width, so every control and button is on the screen:
/// in a layer of its own, scaled (input too) from the top left of `ui`'s room. `width` is the
/// layout's; `body` gets a room that wide, and as much taller as it was made smaller.
pub(crate) fn fitted<R>(
    ui: &mut Ui,
    id: egui::Id,
    width: f32,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    let view = ui.max_rect();
    let s = (view.width() / width).min(1.0);
    if s > 0.995 {
        return body(ui);
    }
    let layer = egui::LayerId::new(ui.layer_id().order, id.with("fitted"));
    let parent = ui
        .ctx()
        .layer_transform_to_global(ui.layer_id())
        .unwrap_or(egui::emath::TSTransform::IDENTITY);
    let fit = egui::emath::TSTransform::new(view.min.to_vec2() * (1.0 - s), s);
    let to_screen = parent * fit;
    ui.ctx().set_transform_layer(layer, to_screen);
    ui.ctx().set_sublayer(ui.layer_id(), layer);
    let room = egui::Rect::from_min_size(view.min, view.size() / s);
    let mut inner = ui.new_child(egui::UiBuilder::new().layer_id(layer).max_rect(room));
    inner.set_clip_rect(room);
    ui.ctx().data_mut(|d| d.insert_temp(fit_key(), to_screen));
    let out = body(&mut inner);
    ui.ctx()
        .data_mut(|d| d.remove::<egui::emath::TSTransform>(fit_key()));
    out
}

fn fit_key() -> egui::Id {
    egui::Id::unique("phone-fitted")
}

/// `p`, a point of the page being drawn, on the screen: scaled with it while it is drawn
/// smaller ([`fitted`]); for what is drawn in a layer of its own over it (a drop-down's list).
pub(crate) fn to_screen(ctx: &egui::Context, p: Pos2) -> Pos2 {
    ctx.data(|d| d.get_temp::<egui::emath::TSTransform>(fit_key()))
        .map_or(p, |t| t * p)
}

fn sheet_back_key() -> egui::Id {
    egui::Id::unique("phone-sheet-back")
}

/// The next [`sheet`] drawn shows ← instead of ×: a page within its window (an Options
/// section's), which goes back to where it came from (it gets Escape, as from Back).
pub(crate) fn sheet_back(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(sheet_back_key(), true));
}

/// Whether the main window takes the phone's layout now.
pub fn active(ctx: &egui::Context) -> bool {
    // On Android always, whatever the width: a phone turned on its side, a tablet, a foldable's
    // inner screen take the phone's layout too (its pages fit any width; the desktop's windows
    // take no touch).
    let _ = ctx;
    cfg!(target_os = "android") || preview()
}

/// `MDM_PHONE` is set (the phone's layout looked at on a desktop): read once, as it is asked
/// by every window on every frame.
fn preview() -> bool {
    static PREVIEW: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PREVIEW.get_or_init(|| std::env::var_os("MDM_PHONE").is_some())
}

fn colors() -> &'static crate::palette::Palette {
    crate::theme::colors()
}

/// The phone's text sizes: Android's body (16) and caption (13) sizes, in MDM's own font.
pub(crate) fn font(size: f32) -> egui::FontId {
    egui::FontId::new(size, winui::tahoma().family)
}

pub(crate) fn font_bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, winui::tahoma_bold().family)
}

/// A full-screen page over the tabs (the page stack: Back, or its top bar's back arrow, pops
/// it; what floats over it closes first).
pub(crate) enum PhonePage {
    /// The phone's parts, each drawn as the pages use it: their review page (`/show
    /// phone-parts`, screenshots and tests).
    Parts(Box<crate::phonekit::Parts>),
    /// A category of the Settings tab (phonesettings.rs).
    Settings(super::phonesettings::SettingsPage),
    /// The languages, searchable (phonesettings.rs).
    Language(super::phonesettings::LanguagePage),
    /// A torrent's tabs (phonetorrent.rs).
    Torrent(super::phonetorrent::TorrentPage),
    /// The queues' pages, Welcome, Help, Updates (phonesystem.rs).
    System(Box<super::phonesystem::SystemPage>),
}

impl PhonePage {
    /// Its name, for its entrance's animation.
    fn key(&self) -> String {
        match self {
            PhonePage::Parts(_) => "parts".to_owned(),
            PhonePage::Settings(p) => format!("settings-{:?}", p.section),
            PhonePage::Language(_) => "language".to_owned(),
            PhonePage::Torrent(p) => format!("torrent-{}", p.id),
            PhonePage::System(p) => p.key(),
        }
    }

    /// Back on it: true when something over it closed (it stays).
    fn back(&mut self) -> bool {
        match self {
            PhonePage::Parts(p) => p.back(),
            PhonePage::Settings(p) => p.back(),
            PhonePage::System(p) => p.back(),
            PhonePage::Language(_) | PhonePage::Torrent(_) => false,
        }
    }
}

/// A page of the stack coming in (its key's): the id its opening is counted by.
fn page_in_id(key: &str) -> egui::Id {
    egui::Id::unique(("phone-page", key))
}

/// The stack's page going back (one at a time): the id its going is counted by.
fn page_out_id() -> egui::Id {
    egui::Id::unique("phone-page-out")
}

/// The pass in which the top page closed itself while drawn in place (phone_page).
fn page_drawn_id() -> egui::Id {
    page_out_id().with("drawn-in-place")
}

/// How far a pushed page of the stack comes from: a quarter of the width, on the trailing side.
const PAGE_SHARE: f32 = 0.25;

impl App {
    /// `page` drawn in `full`; true when it closes (its back arrow, a choice that ends it).
    fn phone_draw_page(&mut self, ui: &mut Ui, full: egui::Rect, page: &mut PhonePage) -> bool {
        match page {
            PhonePage::Parts(p) => p.show(ui, full),
            PhonePage::Settings(p) => self.phone_settings_page(ui, full, p),
            PhonePage::Language(p) => self.phone_language_page(ui, full, p),
            PhonePage::Torrent(p) => self.phone_torrent_page(ui, full, p),
            PhonePage::System(p) => self.phone_system_page(ui, full, p),
        }
    }

    /// The top page of the stack drawn in `full`; it goes back when it closes. Pages it opens
    /// go over it.
    fn phone_page(&mut self, ui: &mut Ui, full: egui::Rect) {
        let Some(mut top) = self.phone_pages.pop() else {
            return;
        };
        let depth = self.phone_pages.len();
        let close = self.phone_draw_page(ui, full, &mut top);
        self.phone_pages.insert(depth, top);
        if close {
            // Closed by a tap on it (Get started, its back arrow): it is in place for this pass
            // already, so it goes out from the next one. Drawn again now on the going layer, its
            // widgets would be on two layers in one pass, which egui refuses (debug builds stop
            // on it; #2736).
            let ctx = ui.ctx();
            let pass = ctx.cumulative_pass_nr();
            ctx.data_mut(|d| d.insert_temp(page_drawn_id(), pass));
            self.phone_page_back(ctx);
        }
    }

    /// Back on the top page of the stack: the push reversed. It goes out to the trailing side,
    /// fading, over the page (or the tab) under it, which is shown again as it was, never
    /// pushed in a second time.
    pub(crate) fn phone_page_back(&mut self, ctx: &egui::Context) {
        let Some(page) = self.phone_pages.pop() else {
            return;
        };
        // One still going is gone at once.
        self.phone_page_gone(ctx);
        if let Some(under) = self.phone_pages.last() {
            crate::phonekit::opened(ctx, page_in_id(&under.key()));
        }
        crate::phonekit::leaving(ctx, page_out_id(), true);
        self.phone_leaving = Some(page);
        ctx.request_repaint();
    }

    /// The page that went back, gone for good. The language page kept every script's font
    /// loaded: back to the interface's.
    fn phone_page_gone(&mut self, ctx: &egui::Context) {
        crate::phonekit::left(ctx, page_out_id());
        if let Some(PhonePage::Language(_)) = self.phone_leaving.take()
            && !matches!(self.phone_pages.last(), Some(PhonePage::Language(_)))
        {
            crate::theme::interface_fonts(ctx);
        }
    }

    /// The page going back, drawn over what is now under it as it goes out (taking no
    /// touches); gone once it has.
    fn phone_leaving_page(&mut self, ui: &mut Ui, full: egui::Rect) {
        let Some(mut page) = self.phone_leaving.take() else {
            return;
        };
        let ctx = ui.ctx().clone();
        let gone = crate::phonekit::leaving(&ctx, page_out_id(), false).unwrap_or(1.0);
        if gone >= 1.0 {
            self.phone_leaving = Some(page);
            self.phone_page_gone(&ctx);
            return;
        }
        // Drawn in place in this pass (phone_page): it starts going out in the next one.
        if ctx.data(|d| d.get_temp::<u64>(page_drawn_id())) == Some(ctx.cumulative_pass_nr()) {
            self.phone_leaving = Some(page);
            ctx.request_repaint();
            return;
        }
        let (dx, opacity) = crate::phonekit::push_motion(full.width(), PAGE_SHARE, 1.0, gone);
        let layer = egui::LayerId::new(egui::Order::Middle, page_out_id());
        ctx.set_transform_layer(
            layer,
            egui::emath::TSTransform::from_translation(egui::vec2(dx, 0.0)),
        );
        ctx.move_to_top(layer);
        let mut over = ui.new_child(egui::UiBuilder::new().layer_id(layer).max_rect(full));
        over.multiply_opacity(opacity);
        let _ = self.phone_draw_page(&mut over, full, &mut page);
        // Over its rows, last: a touch meets nothing of a page that has gone back.
        let _ = over.interact(
            full,
            page_out_id().with("face"),
            egui::Sense::click_and_drag(),
        );
        self.phone_leaving = Some(page);
    }
}

/// One of the browser's own settings, as Settings → Browser lists them; the phone's browser
/// gives their state and acts on a tap through its hook ([`set_browser_settings`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BrowserSetting {
    AdBlock,
    UpdateBlockLists,
    ClearData,
    HomePage,
    SearchEngine,
}

impl BrowserSetting {
    pub(crate) const ALL: [BrowserSetting; 5] = [
        BrowserSetting::AdBlock,
        BrowserSetting::UpdateBlockLists,
        BrowserSetting::ClearData,
        BrowserSetting::HomePage,
        BrowserSetting::SearchEngine,
    ];

    pub(crate) fn title(self) -> &'static str {
        use crate::i18n::t;
        match self {
            // i18n: the phone's Settings → Browser: the browser's ad blocker, on or off
            BrowserSetting::AdBlock => t("Block ads"),
            // i18n: the phone's Settings → Browser: fetch the ad blocker's lists again now
            BrowserSetting::UpdateBlockLists => t("Update the block lists"),
            // i18n: the phone's Settings → Browser: delete the browser's cookies, history and cache
            BrowserSetting::ClearData => t("Clear browsing data"),
            // i18n: the phone's Settings → Browser: the page a new tab opens
            BrowserSetting::HomePage => t("Home page"),
            // i18n: the phone's Settings → Browser: the site that searches what is typed in the address bar
            BrowserSetting::SearchEngine => t("Search engine"),
        }
    }
}

/// A browser setting's state as its row shows it: its value under its title, its switch.
#[derive(Clone, Debug, Default)]
pub(crate) struct BrowserSettingState {
    pub summary: Option<String>,
    pub on: Option<bool>,
}

/// The phone's browser's side of Settings → Browser.
pub(crate) trait BrowserSettings: Send + Sync {
    fn state(&self, item: BrowserSetting) -> BrowserSettingState;
    /// A tap on its row (a switch flipped, an action, a dialog of the browser's own).
    fn act(&self, item: BrowserSetting);
}

static BROWSER_SETTINGS: std::sync::OnceLock<Box<dyn BrowserSettings>> = std::sync::OnceLock::new();

/// The phone's browser hands its settings' side to Settings → Browser (once).
#[allow(dead_code)]
pub(crate) fn set_browser_settings(s: Box<dyn BrowserSettings>) -> bool {
    BROWSER_SETTINGS.set(s).is_ok()
}

/// Settings → Browser's hook, once the browser gave it.
pub(crate) fn browser_settings() -> Option<&'static dyn BrowserSettings> {
    BROWSER_SETTINGS.get().map(|b| b.as_ref())
}

/// How the browser comes in front of the app's screen: the motion Android plays between them
/// (BrowserActivity.kt's `Motion`; phonebrowser.rs hands it over), and the way its Back goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) enum BrowserEntry {
    /// One of the app's sections (the bottom bar's Browser): the screens cross-fade, no push,
    /// and Back from it does the same.
    Section,
    /// Forward (a page opened in it: Help, a site to sign in to): pushed in from the trailing
    /// side; its Back reverses the push.
    Push,
    /// Back to it (Download video, opened from the browser, closed): that push reversed.
    Return,
}

impl BrowserEntry {
    /// Its name for the browser's side.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn name(self) -> &'static str {
        match self {
            BrowserEntry::Section => "section",
            BrowserEntry::Push => "push",
            BrowserEntry::Return => "return",
        }
    }
}

/// What opens the phone's browser (its own work, `set_browser`): given once, by the browser.
type BrowserOpener = Box<dyn Fn(Option<String>, BrowserEntry) + Send + Sync>;
static BROWSER: std::sync::OnceLock<BrowserOpener> = std::sync::OnceLock::new();

/// The phone's browser hands MDM how to open it (once, at its start): the bottom bar's Browser
/// then calls it instead of showing the Browser page. False when one was given already.
#[allow(dead_code)]
pub(crate) fn set_browser(open: BrowserOpener) -> bool {
    BROWSER.set(open).is_ok()
}

/// The phone's browser opened, on `url` (None: where it was, or its home page), coming in as
/// `entry` says: the bottom bar's Browser destination (a section), and whatever else opens a
/// page in it. False while there is no browser yet (the Browser page then says it is coming).
pub(crate) fn open_browser(url: Option<String>, entry: BrowserEntry) -> bool {
    match BROWSER.get() {
        Some(open) => {
            open(url, entry);
            true
        }
        None => false,
    }
}

/// The pages of the bottom bar. Downloads is where the app opens and where Back returns, as the
/// desktop opens on its list; Home is the dashboard of the downloads, the connection and the
/// storage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tab {
    #[default]
    Downloads,
    Home,
    /// A placeholder until the phone's browser comes (its own work).
    Browser,
    Queues,
    Settings,
}

impl Tab {
    const ALL: [Tab; 5] = [
        Tab::Downloads,
        Tab::Home,
        Tab::Browser,
        Tab::Queues,
        Tab::Settings,
    ];

    /// Its name in the bottom bar.
    pub(crate) fn label(self) -> &'static str {
        match self {
            // i18n: the phone's bottom bar: the dashboard page (the speed, the counts, the storage)
            Tab::Home => crate::i18n::t("Home"),
            Tab::Downloads => crate::i18n::t("Downloads"),
            // i18n: the phone's bottom bar: the page of the app's own web browser
            Tab::Browser => crate::i18n::t("Browser"),
            Tab::Queues => crate::i18n::t("Queues"),
            // i18n: the phone's bottom bar: the page of the app's settings
            Tab::Settings => crate::i18n::t("Settings"),
        }
    }

    fn icon(self) -> Ico {
        match self {
            Tab::Home => Ico::Home,
            Tab::Downloads => Ico::Download,
            Tab::Browser => Ico::Globe,
            Tab::Queues => Ico::Queues,
            Tab::Settings => Ico::Sliders,
        }
    }

    /// Its name for `/show phone-tab:<name>` (tests, screenshots).
    pub(crate) fn named(name: &str) -> Option<Tab> {
        match name {
            "home" => Some(Tab::Home),
            "downloads" => Some(Tab::Downloads),
            "browser" => Some(Tab::Browser),
            "queues" => Some(Tab::Queues),
            "settings" => Some(Tab::Settings),
            _ => None,
        }
    }
}

/// The page shown (kept with the window's memory, not in the app's settings).
fn tab_id() -> egui::Id {
    egui::Id::unique("phone-tab")
}

fn current_tab(ctx: &egui::Context) -> Tab {
    ctx.data(|d| d.get_temp::<Tab>(tab_id()))
        .unwrap_or_default()
}

/// Shows page `tab` (the bottom bar's buttons, Back, `/show phone-tab:…`).
pub(crate) fn set_tab(ctx: &egui::Context, tab: Tab) {
    ctx.data_mut(|d| d.insert_temp(tab_id(), tab));
    ctx.request_repaint();
}

impl App {
    /// The main window in the phone's layout ([`active`]): the page the bottom bar has chosen,
    /// the bar, and a menu sheet over them when one is open.
    pub(super) fn paint_phone(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        // A phone has no pointer to hover: no tooltips (a row's summary says what one would),
        // and thin scroll bars that show only while a list moves.
        if ctx.global_style().interaction.tooltip_delay < 1.0e6 {
            ctx.all_styles_mut(|s| {
                s.interaction.tooltip_delay = 1.0e9;
                s.spacing.scroll = egui::style::ScrollStyle::floating();
            });
        }
        // The content rect: the window less the system bars, the cutout and the keyboard (the
        // panel itself fills the whole window, drawn edge to edge).
        let full = ui.max_rect().intersect(ui.ctx().content_rect());
        let _surface = winui::Surface::enter(full.min.x, full.max.x);
        let mut chosen: Option<(Cmd, Option<u64>)> = None;
        let tones = crate::phonekit::tones();
        // Edge to edge: the page's colour behind the status bar and the cutout, the navigation
        // bar's behind the gesture area (the content stays out of them, android.rs).
        let screen = ctx.viewport_rect();
        let back = ctx.layer_painter(egui::LayerId::background());
        back.rect_filled(screen, 0.0, tones.surface);
        back.rect_filled(
            egui::Rect::from_min_max(pos2(screen.min.x, full.max.y), screen.max),
            0.0,
            tones.container,
        );
        ui.painter()
            .rect_filled(full, 0.0, crate::phonekit::tones().surface);
        // Landscape (a phone on its side, a tablet): the pages on a rail along the left,
        // the page beside it at the screen's whole height (a bottom bar took a quarter of it).
        // Right to left too: the rail on the right, and the page mirrors in its own rect (its
        // surface, below), so its clip rects are where it is drawn.
        let rail = full.width() > full.height() && full.width() >= 560.0;
        let rail_w = {
            let labels: Vec<&str> = Tab::ALL.iter().map(|t| t.label()).collect();
            crate::phonekit::rail_width(ui, &labels)
        };
        // Searching the list: the bottom bar steps aside, so the results get the room above the
        // keyboard (Back ends the search).
        let searching_now = current_tab(&ctx) == Tab::Downloads
            && ctx
                .data(|d| d.get_temp::<bool>(search_id()))
                .unwrap_or(false);
        let (nav, page) = if searching_now && !rail {
            (
                egui::Rect::from_min_max(pos2(full.min.x, full.max.y), full.max),
                full,
            )
        } else if rail && winui::rtl() {
            let w = rail_w;
            (
                egui::Rect::from_min_max(pos2(full.max.x - w, full.min.y), full.max),
                egui::Rect::from_min_max(full.min, pos2(full.max.x - w, full.max.y)),
            )
        } else if rail {
            let w = rail_w;
            (
                egui::Rect::from_min_max(full.min, pos2(full.min.x + w, full.max.y)),
                egui::Rect::from_min_max(pos2(full.min.x + w, full.min.y), full.max),
            )
        } else {
            let nav = egui::Rect::from_min_max(pos2(full.min.x, full.max.y - NAV_H), full.max);
            (
                nav,
                egui::Rect::from_min_max(full.min, pos2(full.max.x, nav.min.y)),
            )
        };
        // Selection mode's commands: across the page's bottom (the bottom bar's place, or over
        // the page's end beside the rail).
        let picks_at = if rail {
            egui::Rect::from_min_max(pos2(page.min.x, page.max.y - NAV_H), page.max)
        } else {
            nav
        };
        self.phone_system_tick(&ctx);
        let tab = current_tab(&ctx);
        // Back, in order: what floats over a page of the stack (its dialog, its sheet), then the
        // page itself; a desktop window's page over everything takes its own Back (Esc).
        // (A window of the app's own over the pages, drawn after them, takes Back itself: the
        // delete sheet, a question; phonedl.rs.)
        let legacy = crate::crash::other_windows() || self.phone_modal();
        if !legacy && !self.phone_pages.is_empty() && self.popup.is_none() {
            let back = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            if back {
                let closed = self.phone_pages.last_mut().is_some_and(|p| p.back());
                if !closed {
                    // The push reversed (the system's Back gesture and button come here too).
                    self.phone_page_back(&ctx);
                }
            }
        }
        // A page of the stack over the tabs: drawn alone once it has come in (the tab under
        // it only while it slides in), and under the page going back from it.
        if let Some(key) = self.phone_pages.last().map(PhonePage::key) {
            let shown = crate::phonekit::opening(&ctx, page_in_id(&key), 0.3);
            if shown >= 1.0 {
                self.phone_page(ui, full);
                self.phone_leaving_page(ui, full);
                self.phone_snackbar(ui, full);
                return;
            }
        }
        // The Queues page shows a queue; the Downloads page never does.
        match tab {
            Tab::Queues if !matches!(self.view, View::Queue(_)) => self.view = View::Queue(0),
            Tab::Downloads if matches!(self.view, View::Queue(_)) => self.view = View::All,
            _ => {}
        }
        // Right to left beside the rail: the page's English layout mirrors within the page's
        // own rect (not the whole width, which would put it under the rail).
        let page_surface =
            (rail && winui::rtl()).then(|| winui::Surface::enter(page.min.x, page.max.x));
        let picking = match tab {
            Tab::Home => {
                self.phone_home(ui, page, &mut chosen);
                false
            }
            Tab::Downloads => self.phone_downloads(ui, page, false, &mut chosen),
            // The queues as cards, each with its own page (phonesystem.rs).
            Tab::Queues => {
                self.phone_queues(ui, page);
                false
            }
            Tab::Browser => {
                browser_page(ui, page);
                false
            }
            Tab::Settings => {
                self.phone_settings_home(ui, page);
                false
            }
        };

        // The bottom bar: the pages; in selection mode, the commands for the downloads
        // picked.
        let picked = if picking {
            // What applies to the picked downloads, and only that (phonedl.rs).
            self.phone_pick_bar(ui, winui::rect(picks_at))
        } else {
            None
        };
        drop(page_surface);
        if picking {
            if let Some(cmd) = picked {
                chosen = Some((cmd, None));
            }
        } else if searching_now && !rail {
            // (No bottom bar while searching.)
        } else if let Some(t) = nav_bar(ui, nav, tab, rail) {
            // Browser: the phone's browser when there is one, else its page.
            // A section: no push (the browser's screen cross-fades in).
            if t != Tab::Browser || !open_browser(None, BrowserEntry::Section) {
                set_tab(&ctx, t);
            }
        }
        // Back on another page than Downloads goes to Downloads (a menu over it closes first,
        // and a desktop window's page over it takes Back itself).
        if tab != Tab::Downloads
            && self.popup.is_none()
            && !legacy
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            set_tab(&ctx, Tab::Downloads);
        }

        // A row's menu, the "more" menu, a chip's: the desktop's entries, in a sheet from the
        // bottom with rows a finger can hit ([`menu_sheet`]).
        if let Some((kind, _, serial)) = self.popup {
            // Closing, it slides down for a moment (taking no touches); what was chosen runs
            // at once.
            let leave_key = egui::Id::unique(("phone-menu-leave", serial));
            let now = ctx.input(|i| i.time);
            let leaving = ctx
                .data(|d| d.get_temp::<f64>(leave_key))
                .map(|since| ((now - since) / MENU_LEAVE) as f32);
            if leaving.is_some_and(|t| t >= 1.0) {
                self.popup = None;
                ctx.data_mut(|d| d.remove::<f64>(leave_key));
                ctx.request_repaint();
            } else {
                let (entries, target) = self.popup_entries(kind);
                let leave = |ctx: &egui::Context| {
                    ctx.data_mut(|d| d.insert_temp(leave_key, now));
                    ctx.request_repaint();
                };
                match menu_sheet(ui, full, &entries, serial, leaving.unwrap_or(0.0)) {
                    PopupResult::Open | PopupResult::Neighbor(_) => {}
                    PopupResult::Chosen(c) => {
                        chosen = Some((c, target));
                        leave(&ctx);
                    }
                    PopupResult::Dismissed => leave(&ctx),
                }
            }
        }
        // Pause all: what it paused can be resumed from its snackbar (Undo).
        if let Some((Cmd::StopAll, None)) = chosen {
            self.phone_pause_all_snack();
        }
        if let Some((Cmd::AddUrl, None)) = chosen {
            crate::phonekit::haptic();
        }
        if let Some((c, target)) = chosen {
            self.run(c, target, &ctx);
        }
        // A page of the stack sliding in over the tab.
        if let Some(key) = self.phone_pages.last().map(PhonePage::key) {
            let shown = crate::phonekit::opening(&ctx, page_in_id(&key), 0.3);
            let (dx, opacity) = crate::phonekit::push_motion(full.width(), PAGE_SHARE, shown, 0.0);
            let layer = egui::LayerId::new(egui::Order::Middle, egui::Id::unique("phone-page-in"));
            ctx.set_transform_layer(
                layer,
                egui::emath::TSTransform::from_translation(egui::vec2(dx, 0.0)),
            );
            let mut over = ui.new_child(egui::UiBuilder::new().layer_id(layer).max_rect(full));
            over.multiply_opacity(opacity);
            self.phone_page(&mut over, full);
            self.phone_leaving_page(ui, full);
        } else {
            // The last page going back over the tab it came from.
            self.phone_leaving_page(ui, full);
            self.phone_snackbar(ui, page);
        }
    }

    /// The snackbar over the bottom of `above`, while there is one; its Undo resumes what Pause
    /// all paused.
    fn phone_snackbar(&mut self, ui: &mut Ui, above: egui::Rect) {
        let Some(mut snack) = self.phone_snack.take() else {
            return;
        };
        match crate::phonekit::snackbar(ui, above, &mut snack) {
            crate::phonekit::SnackOut::Shown => self.phone_snack = Some(snack),
            // A delete's time to undo is over: the downloads go for good.
            crate::phonekit::SnackOut::Gone if self.phone_snack_undo == phonedl::Undo::Restore => {
                self.phone_empty_trash();
            }
            crate::phonekit::SnackOut::Gone => {}
            crate::phonekit::SnackOut::Action
                if self.phone_snack_undo == phonedl::Undo::Restore =>
            {
                self.phone_restore();
            }
            crate::phonekit::SnackOut::Action => {
                let ctx = ui.ctx().clone();
                for id in snack.ids {
                    if self.items.iter().any(|i| i.id == id && i.can_start()) {
                        self.run(Cmd::Resume, Some(id), &ctx);
                    }
                }
            }
        }
    }

    /// The Downloads page (or the Queues page, `queues`) in `page`: its top bar, how the
    /// downloads go, the views as chips, the list and Add link. Whether the list is in
    /// selection mode (the bottom bar then holds its commands).
    fn phone_downloads(
        &mut self,
        ui: &mut Ui,
        page: egui::Rect,
        queues: bool,
        chosen: &mut Option<(Cmd, Option<u64>)>,
    ) -> bool {
        let ctx = ui.ctx().clone();
        let bar_h = main_bar_h(&ctx);
        let top = egui::Rect::from_min_size(page.min, egui::vec2(page.width(), bar_h));
        // Under the top app bar: the summary card (its fixed layout drawn larger by the font
        // scale), the chips and the list, phonekit's parts on the page's surface.
        let body = egui::Rect::from_min_max(pos2(page.min.x, top.max.y), page.max);
        let outer = ui;
        let (ids, mut picking) = zoomed(
            outer,
            egui::Id::unique(("phone-body", queues)),
            body,
            1.0,
            |ui, page| {
                ui.painter()
                    .rect_filled(page, 0.0, crate::phonekit::tones().surface);
                // While searching, only the chips and the results (the room is the keyboard's).
                let searching = !queues
                    && ctx
                        .data(|d| d.get_temp::<bool>(search_id()))
                        .unwrap_or(false);
                // The notices first (no network, notifications off).
                let notices_h = if queues || searching {
                    0.0
                } else {
                    self.phone_notices(
                        ui,
                        egui::Rect::from_min_size(
                            pos2(page.min.x + EDGE, page.min.y + 8.0),
                            egui::vec2(page.width() - 2.0 * EDGE, 0.0),
                        ),
                    )
                };
                let summary_at = egui::Rect::from_min_size(
                    pos2(page.min.x + EDGE, page.min.y + 8.0 + notices_h),
                    egui::vec2(page.width() - 2.0 * EDGE, 0.0),
                );
                let (summary_cmd, summary_h) = if searching {
                    (None, -8.0)
                } else {
                    self.summary_card(ui, summary_at, queues)
                };
                let chips = egui::Rect::from_min_size(
                    pos2(page.min.x, summary_at.min.y + summary_h + 4.0),
                    egui::vec2(page.width(), crate::phonekit::dp::TOUCH),
                );
                let card = egui::Rect::from_min_max(pos2(page.min.x, chips.max.y + 4.0), page.max);
                if let Some(c) = summary_cmd {
                    *chosen = Some((c, None));
                }
                if let Some(view) = self.chips(ui, chips, queues) {
                    self.view = view;
                }

                // The list.
                let (ids, rows) = self.list_rows();
                self.selection.retain(&ids);
                // Selection mode (a long press starts it), as Android's lists have it; out of it nothing
                // stays picked: a tap opens, and the commands act on what they name.
                let mut picking = ctx
                    .data(|d| d.get_temp::<bool>(picking_id()))
                    .unwrap_or(false);
                if picking && self.selection.ids().is_empty() {
                    picking = false;
                }
                if !picking && !self.selection.ids().is_empty() && self.popup.is_none() {
                    self.selection.apply(crate::selection::Pick::Clear, &ids);
                }
                let (selected, _) = self.selection.rows(&ids);
                if self.list_view != self.view {
                    self.list.scroll = 0.0;
                    self.list_view = self.view;
                }
                // Each row's download looked up by its id once, not through the whole list
                // for every row (#2726).
                let by_id: std::collections::HashMap<u64, &Item> =
                    self.items.iter().map(|i| (i.id, i)).collect();
                let shown: Vec<PhoneRow> = ids
                    .iter()
                    .zip(&rows)
                    .map(|(id, row)| match by_id.get(id) {
                        Some(item) => PhoneRow::of(item, row),
                        None => PhoneRow::bare(row),
                    })
                    .collect();
                // The list on the page's own surface, full width, as Material's lists are.
                let inner = winui::rect(card);
                let mut list = ui.new_child(egui::UiBuilder::new().max_rect(inner));
                list.set_clip_rect(inner.intersect(ui.clip_rect()));
                let touch = phone_list(&mut list, &shown, &selected, picking);
                if let Some((i, held)) = touch.tapped {
                    if picking {
                        // A tap (or a long press) adds the row or takes it away.
                        self.selection
                            .apply(crate::selection::Pick::Toggle(i), &ids);
                        self.recheck_chosen(None);
                    } else if held {
                        // A long press picks the row and starts selection mode.
                        self.selection.apply(crate::selection::Pick::Only(i), &ids);
                        self.recheck_chosen(None);
                        picking = true;
                    } else {
                        // A tap opens it, as Android's lists do: a torrent its page of tabs, a
                        // download that isn't done its details (its progress page), a finished
                        // one its file.
                        let torrent = self
                            .items
                            .iter()
                            .any(|it| it.id == ids[i] && it.torrent.is_some());
                        if torrent {
                            self.phone_pages.push(PhonePage::Torrent(
                                super::phonetorrent::TorrentPage::new(ids[i]),
                            ));
                        } else {
                            self.open_item(ids[i]);
                        }
                    }
                }
                if let Some((i, at)) = touch.menu {
                    // A right-click (the desktop's preview): its menu, as on the desktop.
                    if !selected.get(i).copied().unwrap_or(false) {
                        self.selection.apply(crate::selection::Pick::Only(i), &ids);
                    }
                    self.open_popup_asked(Popup::Item(Some(ids[i])), at, &ctx);
                }
                if let Some((i, act)) = touch.action {
                    let cmd = match act {
                        RowState::Running => Cmd::Stop,
                        RowState::Stopped => Cmd::Resume,
                        RowState::Done => Cmd::OpenFolder,
                        // A server that can't resume: Retry downloads it again from the start (M17).
                        RowState::Failed
                            if self.items.iter().any(|it| {
                                it.id == ids[i]
                                    && it
                                        .error
                                        .as_deref()
                                        .is_some_and(super::phonesystem::cannot_resume)
                            }) =>
                        {
                            Cmd::Redownload
                        }
                        RowState::Failed | RowState::SignIn => Cmd::Resume,
                    };
                    *chosen = Some((cmd, Some(ids[i])));
                }
                // Back ends selection mode (a menu over it closes first).
                if picking
                    && self.popup.is_none()
                    && !self.phone_modal()
                    && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
                {
                    picking = false;
                    self.selection.apply(crate::selection::Pick::Clear, &ids);
                }
                let filtered = self.list.filters.iter().any(Option::is_some);
                ctx.data_mut(|d| d.insert_temp(search_id().with("found"), ids.len()));
                let searched = match self.list.filters.first() {
                    Some(Some(list::Filter::Text(t))) if !t.trim().is_empty() => Some(t.clone()),
                    _ => None,
                };
                if ids.is_empty()
                    && let Some(query) = searched
                {
                    let title = crate::i18n::fmt(
                        // i18n: the phone's list while searching finds nothing; {query} = what was typed
                        crate::i18n::t("No downloads match “{query}”"),
                        &[("query", &crate::i18n::isolate(query.trim()))],
                    );
                    if crate::phonekit::empty_state(
                        ui,
                        inner,
                        Ico::Search,
                        &title,
                        // i18n: under "No downloads match ..." on the phone
                        crate::i18n::t("Try another word, or clear the search."),
                        // i18n: the phone's empty search result: empties the search field
                        Some(crate::i18n::t("Clear search")),
                    ) {
                        set_name_filter(&mut self.list, "");
                    }
                } else if ids.is_empty() && !filtered && !self.has_downloads() {
                    // The first start's empty list: what goes here, and the one next step.
                    if crate::phonekit::empty_state(
                        ui,
                        inner,
                        Ico::Download,
                        crate::i18n::t("No downloads yet"),
                        // i18n: the phone's empty list, under "No downloads yet"
                        crate::i18n::t(
                            "Share a link to Mister Download Manager from any app, or copy it and tap Add link.",
                        ),
                        // The FAB is Add link: the empty list offers the other way in (N1).
                        // i18n: the phone's empty list: a button that opens the app's browser
                        Some(crate::i18n::t("Open the browser")),
                    ) && !open_browser(None, BrowserEntry::Section)
                    {
                        set_tab(&ctx, Tab::Browser);
                    }
                } else if ids.is_empty()
                    && let Some(cmd) = self.empty_state(ui, inner)
                {
                    *chosen = Some((cmd, None));
                }
                // MDM's green Add link, an extended FAB over the list's end (not while picking);
                // the list leaves room for it under its last row.
                if !picking && !searching {
                    // i18n: the phone's main button: add a download by its address (opens Add a link)
                    let label = crate::i18n::t("Add link");
                    // A snackbar showing (Undo): the button rises above it, as Material's does.
                    let lift = if self.phone_snack.is_some() {
                        crate::phonekit::dp::SNACK + 16.0
                    } else {
                        0.0
                    };
                    let corner = pos2(crate::phonekit::end_x(page, 16.0), page.max.y - 16.0 - lift);
                    // Folded to its icon while the list is scrolled down, so it doesn't cover
                    // the rows' text; whole again at the list's top.
                    // A large font size (B): the icon alone always.
                    let folded = crate::phonekit::text_scale() > 1.5
                        || ui
                            .ctx()
                            .data(|d| d.get_temp::<bool>(list_scrolled_id()))
                            .unwrap_or(false);
                    let (r, _) = crate::phonekit::fab_folding(
                        ui,
                        corner,
                        egui::Id::unique("phone-add-link"),
                        Ico::Plus,
                        label,
                        folded,
                    );
                    if r.clicked() {
                        *chosen = Some((Cmd::AddUrl, None));
                    }
                }
                (ids, picking)
            },
        );
        let ui = outer;

        // The top bar: MDM's icon and the page's name, search and the rest of the commands;
        // in selection mode how many are picked, Select all and their menu.
        top_bar(ui, top);
        let side = TOUCH;
        let y0 = top.min.y + (bar_h - side) / 2.0;
        let more_at =
            egui::Rect::from_min_size(pos2(top.max.x - 6.0 - side, y0), egui::vec2(side, side));
        let second_at = more_at.translate(egui::vec2(-side, 0.0));
        let lead_at = egui::Rect::from_min_size(pos2(top.min.x + 4.0, y0), egui::vec2(side, side));
        let picked_n = self.selection.ids().len() as u64;
        // Search: the file names that have what is typed (the desktop's File Name filter).
        let mut searching = !picking
            && ctx
                .data(|d| d.get_temp::<bool>(search_id()))
                .unwrap_or(false);
        if picking || searching {
            if bar_button(
                ui,
                lead_at,
                ("phone-lead", picking, searching),
                Glyph::Close,
                crate::i18n::t("Close"),
            ) {
                if picking {
                    picking = false;
                    self.selection.apply(crate::selection::Pick::Clear, &ids);
                } else {
                    searching = false;
                }
            }
        } else {
            logo(
                ui,
                egui::Rect::from_center_size(
                    pos2(top.min.x + PAD + 15.0, top.center().y),
                    egui::vec2(30.0, 30.0),
                ),
            );
        }
        let tx = if picking || searching {
            lead_at.max.x + 4.0
        } else {
            top.min.x + PAD + 40.0
        };
        if searching {
            let mut query = match self.list.filters.first() {
                Some(Some(list::Filter::Text(t))) => t.clone(),
                _ => String::new(),
            };
            // How many the search found (the list counts them as it draws, N3), at the field's end.
            let found = (!query.trim().is_empty())
                .then(|| ctx.data(|d| d.get_temp::<usize>(search_id().with("found"))))
                .flatten()
                .map(|n| {
                    crate::i18n::tn(
                        n as u64,
                        // i18n: the phone's search field: how many downloads match what is typed
                        "{n} found",
                        "{n} found",
                    )
                });
            let found_g = found.as_deref().map(|f| {
                crate::phonekit::label_galley(
                    ui,
                    f,
                    crate::phonekit::Type::BodyMedium.font(),
                    crate::phonekit::tones().on_surface_variant,
                    160.0,
                )
            });
            let found_w = found_g.as_ref().map_or(0.0, |g| g.size().x + 8.0);
            let field = winui::rect(egui::Rect::from_min_max(
                pos2(tx, top.min.y + 12.0),
                pos2(top.max.x - PAD, top.max.y - 12.0),
            ));
            let text_field =
                egui::Rect::from_min_max(field.min, pos2(field.max.x - found_w, field.max.y));
            // Selected as every field on the phone is (#2556).
            let edit = crate::phonesel::text_edit(ui, text_field, &mut query, |e| {
                e.font(crate::phonekit::Type::BodyLarge.font())
                    .text_color(crate::phonekit::tones().on_surface)
                    .frame(egui::Frame::NONE)
                    // i18n: the hint in the phone's search field
                    .hint_text(crate::i18n::t("Search downloads"))
                    .id(egui::Id::unique("phone-search-box"))
            });
            if let Some(g) = found_g {
                let gs = g.size();
                let at = pos2(field.max.x - gs.x, field.center().y - gs.y / 2.0);
                ui.painter()
                    .galley(at, g, crate::phonekit::tones().on_surface_variant);
            }
            if ctx
                .data_mut(|d| d.remove_temp::<bool>(search_id().with("focus")))
                .is_some()
            {
                edit.request_focus();
            }
            // Given the keys by Search, not a tap: the keyboard is told what the box holds.
            if edit.has_focus() {
                crate::phonekit::report_text(edit.id, &query);
            }
            ui.painter().hline(
                field.x_range(),
                field.max.y,
                egui::Stroke::new(2.0, crate::phonekit::tones().primary),
            );
            set_name_filter(&mut self.list, &query);
        } else {
            let title = if picking {
                crate::i18n::tn(picked_n, "{n} selected", "{n} selected")
            } else if queues {
                crate::i18n::t("Queues").to_owned()
            } else {
                crate::i18n::t("Downloads").to_owned()
            };
            bar_title(ui, top, tx, &title, second_at.min.x - 4.0 - tx);
        }
        if picking
            && bar_button(
                ui,
                second_at,
                "phone-select-all",
                Glyph::SelectAll,
                crate::i18n::t("Select all"),
            )
        {
            self.selection.apply(crate::selection::Pick::All, &ids);
        }
        if !picking && !searching {
            // i18n: the phone's top bar: a button that searches the downloads by name
            if bar_button(
                ui,
                second_at,
                "phone-search",
                Glyph::Search,
                crate::i18n::t("Search downloads"),
            ) {
                searching = true;
                // Every download is searched, whatever chip was chosen (it said nothing of it).
                if !queues {
                    self.view = View::All;
                }
                ctx.data_mut(|d| d.insert_temp(search_id().with("focus"), true));
            }
            // ⋮: the rest of the commands (sorting first).
            // i18n: the phone's top bar: the button that opens the menu of the other commands
            if bar_button(
                ui,
                more_at,
                "phone-more",
                Glyph::More,
                crate::i18n::t("More options"),
            ) {
                self.phone_more = true;
            }
        }
        // ⋮ in selection mode: the picked downloads' menu.
        if picking
            && bar_button(
                ui,
                more_at,
                "phone-picked-more",
                Glyph::More,
                crate::i18n::t("More options"),
            )
        {
            // The picked downloads' other commands: a sheet of the phone's own (phonedl.rs).
            self.phone_pick_more = self.selection.ids().first().copied();
            self.recheck_chosen(None);
        }
        // Back ends the search (a menu over it closes first), and the search ends with it.
        if searching
            && self.popup.is_none()
            && !self.phone_modal()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            searching = false;
        }
        if !searching
            && ctx
                .data(|d| d.get_temp::<bool>(search_id()))
                .unwrap_or(false)
        {
            set_name_filter(&mut self.list, "");
        }
        ctx.data_mut(|d| d.insert_temp(search_id(), searching));
        ctx.data_mut(|d| d.insert_temp(picking_id(), picking));
        picking
    }

    /// The Home page (the bottom bar's second): the dashboard of the downloads — the transfer
    /// rate with Pause all, the counts of the rest, the storage left, the connection, the next
    /// scheduled queue and the torrents' upload — every figure read from what the app already
    /// holds (one ledger, no second one), and the counts open the downloads they count. What
    /// can't be acted on is drawn as a fact, not as a row that takes taps: no dead ends.
    fn phone_home(
        &mut self,
        ui: &mut Ui,
        page: egui::Rect,
        chosen: &mut Option<(Cmd, Option<u64>)>,
    ) {
        use crate::phonekit::{self as kit, Type};
        let ctx = ui.ctx().clone();
        let t = kit::tones();
        ui.painter().rect_filled(page, 0.0, t.surface);
        let bar = egui::Rect::from_min_size(page.min, egui::vec2(page.width(), kit::dp::APP_BAR));
        let below = egui::Rect::from_min_max(pos2(page.min.x, bar.max.y), page.max);
        let mut body = ui.new_child(egui::UiBuilder::new().max_rect(below));
        body.set_clip_rect(below.intersect(ui.clip_rect()));
        let id = egui::Id::unique("phone-home");
        // The cards' margin: the same as the Downloads page's ([`EDGE`]), so the pages line up
        // as they cross-fade.
        let edge = EDGE;
        // The rows of counts and facts, in English x offset from the page's start (mapped to
        // the screen with `winui::rect`, so right to left they mirror as a whole).
        let gap = 12.0;
        const TILE_H: f32 = 88.0;

        // The counts, counted the way the Downloads page's chips count them (`in_view`, so the
        // downloads deleted a moment ago with Undo offered are left out, #2481): each figure
        // opens exactly the list it names.
        let count = |v: View| self.items.iter().filter(|i| self.in_view(v, i)).count() as u64;
        let waiting = self
            .items
            .iter()
            .filter(|i| i.live.is_none() && i.status == model::Status::Queued)
            .filter(|i| !(self.phone_trash.is_some() && self.in_trash(i.id)))
            .filter(|i| !self.awaiting_queue(i.id))
            .count() as u64;
        let stats: [(u64, &str, View); 4] = [
            // i18n: the phone's Home page: the count of the downloads running now
            (
                count(View::Active),
                crate::i18n::t("Downloading"),
                View::Active,
            ),
            // i18n: the phone's Home page: the count of the downloads not finished (running,
            // waiting or paused, failed included), as the Downloads page's filter counts them
            (
                count(View::Unfinished(None)),
                crate::i18n::t("Unfinished"),
                View::Unfinished(None),
            ),
            // i18n: the phone's Home page: the count of the downloads finished
            (
                count(View::Finished(None)),
                crate::i18n::t("Finished"),
                View::Finished(None),
            ),
            // i18n: the phone's Home page: the count of the downloads that failed
            (count(View::Failed), crate::i18n::t("Failed"), View::Failed),
        ];
        // The facts of the strip: what the disk has left, the network, the next scheduled
        // queue, and the torrents' upload (a real zero when none is a torrent).
        // The space where downloads go, as the app already looks it up for the other windows
        // (General's folder, 10 s at most, off this thread).
        let free = self
            .free_space()
            .map(model::size)
            // i18n: the phone's Home page: the storage's free space could not be read
            .unwrap_or_else(|| crate::i18n::t("Unknown").to_owned());
        // The connection as MDM already watches it (10 s at most, off the window's thread on a
        // computer), not asked again here: the dashboard is drawn every frame.
        let (net, metered) = match self.metered.now().0 {
            Some(s) => (s.network.clone(), s.metered),
            None => (String::new(), false),
        };
        let connection = if !phone_online() {
            // i18n: the phone's Home page: the phone has no network that reaches the internet
            crate::i18n::t("Offline").to_owned()
        } else if metered {
            // i18n: the phone's Home page: the phone is on its carrier's data, counted by the plan
            crate::i18n::t("Mobile data").to_owned()
        } else if net.contains("wifi") || net.contains("ethernet") {
            // i18n: the phone's Home page: the phone is on a Wi-Fi network
            crate::i18n::t("Wi-Fi").to_owned()
        } else {
            // i18n: the phone's Home page: the phone has a network, of a kind it doesn't name
            crate::i18n::t("Connected").to_owned()
        };
        // The soonest a queue really starts (`wake::next_start`: its weekdays or its "Once at"
        // date, after now), with the day when it isn't today.
        let now = crate::clock::now().naive_local();
        let next = self
            .queues
            .iter()
            .filter(|q| !q.running)
            .filter_map(|q| crate::wake::next_start(&q.schedule, now))
            .min()
            .map(|at| next_run_on(at, now.date(), crate::regional::current()))
            // i18n: the phone's Home page: no queue has a start time set
            .unwrap_or_else(|| crate::i18n::t("None").to_owned());
        let upload: f64 = self
            .items
            .iter()
            .filter_map(|i| i.torrent.as_ref())
            .map(|tr| tr.up_speed)
            .fold(0.0, |a, b| a + b);
        let upload = if upload > 0.0 {
            phone_rate(upload)
        } else {
            // i18n: the phone's Home page: nothing is uploading (a speed's place)
            crate::i18n::t("None").to_owned()
        };

        let scroll = kit::scroll(
            &mut body,
            id,
            egui::ScrollArea::vertical()
                .id_salt(id)
                .auto_shrink([false, false]),
            |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                ui.add_space(8.0);
                let full = ui.available_width();
                let card_w = (full - 2.0 * edge).max(0.0);
                // ---- the hero: the rate of everything running, Pause all (or Resume all), the
                // meter of what is unfinished; or, with nothing left, the way in.
                let at = egui::Rect::from_min_size(
                    pos2(ui.cursor().min.x + edge, ui.cursor().min.y),
                    egui::vec2(card_w, 0.0),
                );
                let (cmd, h) = self.summary_card(ui, at, false);
                if let Some(c) = cmd {
                    *chosen = Some((c, None));
                }
                if h > 0.0 {
                    ui.add_space(h);
                } else {
                    // Nothing running, paused or failed: a card saying so, and Add link — the
                    // one thing left to do (MDM's green: it starts a download).
                    let idle_h = 104.0;
                    let card = winui::rect(egui::Rect::from_min_size(
                        at.min,
                        egui::vec2(card_w, idle_h),
                    ));
                    ui.painter().rect_filled(card, 16.0, t.container);
                    let x0 = kit::start_x(card, 16.0);
                    let text_w = (card_w - 32.0).max(40.0);
                    // i18n: the phone's Home page, once nothing is left to download
                    let title = crate::i18n::t("Everything is downloaded");
                    // i18n: the phone's Home page, under "Everything is downloaded"
                    let sub = crate::i18n::t("Add a link to start another download.");
                    let tg =
                        kit::layout(ui, title, Type::TitleMedium.font(), t.on_surface, text_w, 1);
                    let sg = kit::layout(
                        ui,
                        sub,
                        Type::BodySmall.font(),
                        t.on_surface_variant,
                        text_w,
                        2,
                    );
                    let tg_h = tg.size().y;
                    kit::draw_from_start(ui, tg, x0, card.min.y + 14.0);
                    kit::draw_from_start(ui, sg, x0, card.min.y + 14.0 + tg_h + 2.0);
                    // i18n: the phone's main button: add a download by its address (opens Add a link)
                    let label = crate::i18n::t("Add link");
                    let bw = kit::button_width(ui, label).min(text_w);
                    let btn = kit::from_start(x0, card.min.y + idle_h - 16.0 - 40.0, bw, 40.0);
                    if kit::button(
                        ui,
                        btn,
                        egui::Id::unique("phone-home-add"),
                        label,
                        kit::Style::Go,
                        true,
                        false,
                    )
                    .clicked()
                    {
                        *chosen = Some((Cmd::AddUrl, None));
                    }
                    ui.add_space(idle_h);
                }
                ui.add_space(12.0);
                // ---- the counts: two rows of two, each opening the downloads it counts.
                let tw = ((full - 2.0 * edge - gap) / 2.0).max(0.0);
                for pair in 0..2 {
                    // Each tile's figure large and its name under it, wrapped (never cut: a long
                    // language, a large font); the row grows to the taller of its two tiles.
                    let mut cells = Vec::new();
                    let mut row_h = TILE_H;
                    for k in 0..2 {
                        let (n, label, view) = stats[pair * 2 + k];
                        let num = crate::i18n::isolate(&n.to_string());
                        let g = kit::layout(
                            ui,
                            &num,
                            Type::HeadlineMedium.font(),
                            t.on_surface,
                            (tw - 32.0).max(20.0),
                            1,
                        );
                        let l = kit::layout(
                            ui,
                            label,
                            Type::LabelMedium.font(),
                            t.on_surface_variant,
                            (tw - 32.0).max(20.0),
                            0,
                        );
                        row_h = row_h.max(12.0 + g.size().y + 2.0 + l.size().y + 12.0);
                        cells.push((num, label, view, g, l));
                    }
                    let (row, _) =
                        ui.allocate_exact_size(egui::vec2(full, row_h), egui::Sense::hover());
                    let eng = winui::rect(row);
                    for (k, (num, label, view, g, l)) in cells.into_iter().enumerate() {
                        let cell = winui::rect(egui::Rect::from_min_size(
                            pos2(eng.min.x + edge + (tw + gap) * k as f32, eng.min.y),
                            egui::vec2(tw, row_h),
                        ));
                        let resp = ui.interact(
                            cell,
                            egui::Id::unique(("phone-home-tile", pair * 2 + k)),
                            egui::Sense::click(),
                        );
                        ui.painter().rect_filled(cell, 16.0, t.container);
                        kit::pressed(ui, cell, &resp, 16.0, t.on_surface);
                        let x0 = kit::start_x(cell, 16.0);
                        let gh = g.size().y;
                        kit::draw_from_start(ui, g, x0, cell.min.y + 12.0);
                        kit::draw_from_start(ui, l, x0, cell.min.y + 12.0 + gh + 2.0);
                        let speech = crate::i18n::fmt(
                            // i18n: a count on the phone's Home page, and what is counted: "3 downloading"
                            crate::i18n::t("{count} {label}"),
                            &[("count", &num), ("label", label)],
                        );
                        winui::expose(&resp, egui::Role::Button, &speech, true, None);
                        if resp.clicked() {
                            self.view = view;
                            self.list.scroll = 0.0;
                            set_tab(&ctx, Tab::Downloads);
                        }
                    }
                    ui.add_space(gap);
                }
                // ---- the facts: the storage left, the network, the next scheduled queue and
                // the torrents' upload, four short columns (no taps: they are answers). When a
                // label or a value doesn't fit its column in full (a large font, a long
                // language), two columns of two rows: nothing is ever cut.
                let facts: [(&str, &str); 4] = [
                    // i18n: the phone's Home page: the storage the downloads folder has left
                    (crate::i18n::t("Free space"), &free),
                    // i18n: the phone's Home page: the network the phone is on
                    (crate::i18n::t("Connection"), &connection),
                    // i18n: the phone's Home page: when the next scheduled queue starts
                    (crate::i18n::t("Next run"), &next),
                    // i18n: the phone's Home page: the speed the torrents upload at
                    (crate::i18n::t("Upload"), &upload),
                ];
                let cw4 = ((full - 2.0 * edge - 3.0 * gap) / 4.0).max(1.0);
                let natural = |text: &str, font: egui::FontId| {
                    kit::layout(ui, text, font, t.on_surface, 100_000.0, 1)
                        .size()
                        .x
                };
                let fits4 = facts.iter().all(|(label, value)| {
                    natural(label, Type::LabelSmall.font()) <= cw4
                        && natural(value, Type::TitleSmall.font()) <= cw4
                });
                let (cols, cw) = if fits4 {
                    (4, cw4)
                } else {
                    (2, ((full - 2.0 * edge - gap) / 2.0).max(1.0))
                };
                let mut all = Vec::new();
                for (label, value) in facts.iter() {
                    let lg = kit::layout(
                        ui,
                        label,
                        Type::LabelSmall.font(),
                        t.on_surface_variant,
                        cw,
                        0,
                    );
                    let vg = kit::layout(ui, value, Type::TitleSmall.font(), t.on_surface, cw, 0);
                    all.push((lg, vg));
                }
                for cells in all.chunks(cols) {
                    let h = cells
                        .iter()
                        .map(|(lg, vg)| lg.size().y + 2.0 + vg.size().y)
                        .fold(0.0_f32, f32::max);
                    let (row, _) =
                        ui.allocate_exact_size(egui::vec2(full, h + 12.0), egui::Sense::hover());
                    let eng = winui::rect(row);
                    for (k, (lg, vg)) in cells.iter().enumerate() {
                        let (lg, vg) = (lg.clone(), vg.clone());
                        let cell = winui::rect(egui::Rect::from_min_size(
                            pos2(eng.min.x + edge + (cw + gap) * k as f32, eng.min.y + 6.0),
                            egui::vec2(cw, h),
                        ));
                        let x0 = kit::start_x(cell, 0.0);
                        let lh = lg.size().y;
                        kit::draw_from_start(ui, lg, x0, cell.min.y);
                        kit::draw_from_start(ui, vg, x0, cell.min.y + lh + 2.0);
                    }
                }
                ui.add_space(12.0);
                // A waiting download isn't paused: said under the counts, where the eye looks
                // for it (#2481 counts them apart).
                if waiting > 0 {
                    let row_h = 32.0;
                    let (row, _) =
                        ui.allocate_exact_size(egui::vec2(full, row_h), egui::Sense::hover());
                    let note = crate::i18n::tn(
                        waiting,
                        // i18n: the phone's Home page: downloads that wait in a queue for their turn
                        "{n} waiting in a queue",
                        "{n} waiting in a queue",
                    );
                    let g = kit::layout(
                        ui,
                        &note,
                        Type::BodySmall.font(),
                        t.on_surface_variant,
                        (full - 2.0 * edge).max(40.0),
                        1,
                    );
                    let gh = g.size().y;
                    kit::draw_from_start(ui, g, kit::start_x(row, edge), row.center().y - gh / 2.0);
                    ui.add_space(4.0);
                }
                ui.add_space(24.0);
            },
        );
        let scrolled = scroll.state.clamped_offset().y > 1.0;
        let spec = kit::Bar {
            title: Tab::Home.label(),
            nav: kit::Nav::None,
            actions: &[],
            scrolled,
            busy: false,
        };
        kit::app_bar(ui, bar, egui::Id::unique("phone-home-bar"), &spec);
    }

    /// The card of how the downloads go, at English `at`: the speed of the running ones
    /// together, Pause all (on the Queues page: Start or Stop the queue shown), a meter of
    /// the unfinished downloads together, and a line of how many run, how many are paused, how
    /// far they are and how long is left. The command its button asks for.
    fn summary_card(&self, ui: &mut Ui, at: egui::Rect, queues: bool) -> (Option<Cmd>, f32) {
        // Nothing running, paused or failed: no card (it took a third of an idle screen, M16).
        if !queues
            && self.items.iter().all(|i| {
                (i.live.is_none() && i.status == model::Status::Complete)
                    || (self.phone_trash.is_some() && self.in_trash(i.id))
                    || self.awaiting_queue(i.id)
            })
        {
            return (None, 0.0);
        }
        use crate::phonekit::{self as kit, Type};
        let t = kit::tones();
        // On the Queues page, the queue shown's downloads only; never those deleted a moment
        // ago while Undo is offered (#2481).
        let mine = |i: &&Item| {
            !(self.phone_trash.is_some() && self.in_trash(i.id))
                && !self.awaiting_queue(i.id)
                && (!queues || self.in_view(self.view, i))
        };
        let live: Vec<&Item> = self
            .items
            .iter()
            .filter(mine)
            .filter(|i| i.live.is_some())
            .collect();
        // From +0.0: an empty f64 sum is -0.0, shown "-0.000 KB/sec" while nothing runs.
        let speed = live.iter().map(|i| i.rate()).fold(0.0, |a, b| a + b);
        let unfinished: Vec<&Item> = self
            .items
            .iter()
            .filter(mine)
            .filter(|i| i.status != model::Status::Complete)
            .collect();
        // Failed ones aren't paused: they are counted apart, as failed.
        // (A finished archive found damaged is a failure too, as the Failed chip counts it.)
        let failed = unfinished
            .iter()
            .filter(|i| i.live.is_none() && i.status == model::Status::Error)
            .count()
            + self
                .items
                .iter()
                .filter(mine)
                .filter(|i| i.status == model::Status::Complete && i.damaged)
                .count();
        // Waiting in a queue for their turn: not paused (#2481).
        let waiting = unfinished
            .iter()
            .filter(|i| i.live.is_none() && i.status == model::Status::Queued)
            .count();
        let paused = unfinished
            .iter()
            .filter(|i| {
                i.live.is_none()
                    && !matches!(i.status, model::Status::Error | model::Status::Queued)
            })
            .count();
        let (got, of) = unfinished
            .iter()
            .filter_map(|i| i.size.map(|s| (i.downloaded.min(s), s)))
            .fold((0u64, 0u64), |(a, b), (d, s)| (a + d, b + s));
        let left_bytes: u64 = live
            .iter()
            .filter_map(|i| i.size.map(|s| s.saturating_sub(i.downloaded)))
            .sum();
        // The button: Pause all, or the queue's Start / Stop; tonal in every state, so it doesn't
        // change colour family as it changes what it does (green is for what starts a download).
        let (label, enabled, cmd) = match self.view {
            View::Queue(q) if queues => {
                if self.queues.get(q).is_some_and(|q| q.running) {
                    (
                        crate::i18n::tc("toolbar", "Stop Queue"),
                        true,
                        Cmd::StopQueue(q),
                    )
                } else {
                    (
                        crate::i18n::tc("toolbar", "Start Queue"),
                        self.queues.get(q).is_some_and(|q| !q.items.is_empty()),
                        Cmd::StartQueue(q),
                    )
                }
            }
            // Pause all while something runs; else Resume all for what is paused (failed ones
            // alone have their own Retry on their rows, minor 2).
            _ if !self.can_stop_all() && paused > 0 => (
                // i18n: the phone's summary card: a button that resumes every paused or failed download
                crate::i18n::t("Resume all"),
                true,
                Cmd::ResumeAll,
            ),
            _ => (
                // i18n: the phone's summary card: a button that pauses every running download
                crate::i18n::t("Pause all"),
                self.can_stop_all(),
                Cmd::StopAll,
            ),
        };
        // The line: how many run and are paused or failed, how far, how long.
        let mut parts: Vec<String> = Vec::new();
        if !live.is_empty() {
            parts.push(crate::i18n::tn(
                live.len() as u64,
                "{n} downloading",
                "{n} downloading",
            ));
        }
        if paused > 0 {
            parts.push(crate::i18n::tn(
                paused as u64,
                // i18n: the phone's summary card: how many unfinished downloads aren't running
                "{n} paused",
                "{n} paused",
            ));
        }
        if waiting > 0 {
            parts.push(crate::i18n::tn(
                waiting as u64,
                // i18n: the phone's summary card: how many downloads wait in a queue for their turn
                "{n} waiting",
                "{n} waiting",
            ));
        }
        if failed > 0 {
            parts.push(crate::i18n::tn(
                failed as u64,
                // i18n: the phone's summary card: how many downloads failed
                "{n} failed",
                "{n} failed",
            ));
        }
        if of > 0 {
            parts.push(crate::i18n::fmt(
                // i18n: how much of a download (or of several) is in: "5.6 GB of 10.7 GB"
                crate::i18n::t("{done} of {size}"),
                &[
                    ("done", &crate::i18n::isolate(&model::size(got))),
                    ("size", &crate::i18n::isolate(&model::size(of))),
                ],
            ));
        }
        if speed > 0.0 && left_bytes > 0 {
            parts.push(crate::i18n::fmt(
                // i18n: the phone's summary card: the time the running downloads still need, "about 24 min left"
                crate::i18n::t("about {time} left"),
                &[("time", &model::phone_time(left_bytes as f64 / speed))],
            ));
        }
        if parts.is_empty() {
            parts.push(crate::i18n::tn(
                self.items.len() as u64,
                "{n} download",
                "{n} downloads",
            ));
        }
        let line_text = parts.join(" · ");
        // Laid out first, from the phone's parts: the rate's figure large with its unit, the
        // button at the end when they fit side by side, else under them; the meter; the line
        // (two lines at most). The card is as tall as that.
        let inner_w = at.width() - 32.0;
        // i18n: the phone's summary card: over the speed of every running download together
        let caption = crate::i18n::t("Transfer rate");
        let rate = phone_rate(speed);
        let (figure, unit) = rate.rsplit_once(' ').unwrap_or((rate.as_str(), ""));
        let cap_g = kit::layout(
            ui,
            caption,
            Type::LabelMedium.font(),
            t.on_surface_variant,
            inner_w,
            1,
        );
        // Display Small: the screen's one large figure. Roboto's digits are tabular (one width
        // each), so the number doesn't jitter as it changes every second. Capped at 1.5 times:
        // at Android's largest font size it would push Pause all off the card (#2225).
        let fig_g = kit::label_galley(
            ui,
            figure,
            Type::DisplaySmall.font_capped(1.5),
            t.on_surface,
            inner_w,
        );
        let unit_g = kit::label_galley(
            ui,
            unit,
            Type::BodyMedium.font(),
            t.on_surface_variant,
            inner_w,
        );
        let bw = kit::button_width(ui, label).min(inner_w);
        let figure_w = fig_g.size().x + 6.0 + unit_g.size().x;
        // The caption over the figure counts too (a long one, German at 200 %, ran under the
        // button).
        let side_by_side = figure_w.max(cap_g.size().x) + 16.0 + bw <= inner_w;
        // A short screen (a phone turned on its side): the card is one compact row, the speed,
        // its line and the button side by side, so the list keeps most of the height.
        if ui.ctx().content_rect().height() < 480.0 {
            let line_w = (inner_w - figure_w - 16.0 - bw - 16.0).max(60.0);
            let line_g = kit::layout(
                ui,
                &line_text,
                Type::BodySmall.font(),
                t.on_surface_variant,
                line_w,
                2,
            );
            let (fh, lh) = (fig_g.size().y, line_g.size().y);
            let h = fh.max(lh).max(40.0) + 16.0;
            let card_r = winui::rect(egui::Rect::from_min_size(at.min, egui::vec2(at.width(), h)));
            ui.painter().rect_filled(card_r, 16.0, t.container);
            let cy = card_r.center().y;
            let fig_w = fig_g.size().x;
            let uh = unit_g.size().y;
            // The figure and its unit from the reading's start, as the full card places them
            // (their galleys aren't laid out from the start, as `kit::layout`'s are).
            let x = kit::start_x(card_r, 16.0);
            let (fx, ux) = if crate::i18n::rtl() {
                (x - fig_w, x - fig_w - 6.0 - unit_g.size().x)
            } else {
                (x, x + fig_w + 6.0)
            };
            ui.painter()
                .galley(pos2(fx, cy - fh / 2.0), fig_g, t.on_surface);
            ui.painter().galley(
                pos2(ux, cy + fh / 2.0 - uh - 3.0),
                unit_g,
                t.on_surface_variant,
            );
            kit::draw_from_start(
                ui,
                line_g,
                kit::start_x(card_r, 16.0 + figure_w + 16.0),
                cy - lh / 2.0,
            );
            let button_r = kit::from_end(kit::end_x(card_r, 16.0), cy - 20.0, bw, 40.0);
            let pressed = kit::button(
                ui,
                button_r,
                egui::Id::unique(("phone-summary-button", queues)),
                label,
                kit::Style::Tonal,
                enabled,
                false,
            )
            .clicked();
            let speech = format!("{caption}: {rate}. {line_text}");
            let r = ui.interact(
                card_r,
                egui::Id::unique("phone-summary"),
                egui::Sense::hover(),
            );
            winui::expose(&r, egui::Role::Label, &speech, true, None);
            return ((pressed && enabled).then_some(cmd), h);
        }
        let line_g = kit::layout(
            ui,
            &line_text,
            Type::BodyMedium.font(),
            t.on_surface_variant,
            inner_w,
            // Never cut at a large font size (minor 22): more lines instead.
            if kit::text_scale() > 1.3 { 5 } else { 2 },
        );
        let head_h = cap_g.size().y + fig_g.size().y;
        let mut h = 16.0 + head_h.max(if side_by_side { 40.0 } else { 0.0 });
        if !side_by_side {
            h += 12.0 + 40.0;
        }
        h += 12.0 + 4.0 + 12.0 + line_g.size().y + 16.0;
        let card_r = winui::rect(egui::Rect::from_min_size(at.min, egui::vec2(at.width(), h)));
        ui.painter().rect_filled(card_r, 16.0, t.container);
        let x = kit::start_x(card_r, 16.0);
        let mut y = card_r.min.y + 16.0;
        let ch = cap_g.size().y;
        kit::draw_from_start(ui, cap_g, x, y);
        y += ch;
        let fh = fig_g.size().y;
        let (fx, ux) = if crate::i18n::rtl() {
            (
                x - fig_g.size().x,
                x - fig_g.size().x - 6.0 - unit_g.size().x,
            )
        } else {
            (x, x + fig_g.size().x + 6.0)
        };
        let uh = unit_g.size().y;
        ui.painter().galley(pos2(fx, y), fig_g, t.on_surface);
        ui.painter()
            .galley(pos2(ux, y + fh - uh - 3.0), unit_g, t.on_surface_variant);
        let button_r = if side_by_side {
            kit::from_end(kit::end_x(card_r, 16.0), card_r.min.y + 16.0, bw, 40.0)
        } else {
            y += fh + 12.0;
            kit::from_start(x, y, bw, 40.0)
        };
        y = if side_by_side {
            card_r.min.y + 16.0 + head_h.max(40.0)
        } else {
            y + 40.0
        };
        let pressed = kit::button(
            ui,
            button_r,
            egui::Id::unique(("phone-summary-button", queues)),
            label,
            kit::Style::Tonal,
            enabled,
            false,
        )
        .clicked();
        // The meter of the unfinished downloads together (real bytes only).
        let frac = if of > 0 {
            (got as f64 / of as f64).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let shown =
            ui.ctx()
                .animate_value_with_time(egui::Id::unique("phone-summary-meter"), frac, 0.35);
        y += 12.0;
        let bar = kit::from_start(x, y, inner_w, 4.0);
        kit::progress(ui, bar, shown, t.primary, t.progress_track);
        y += 4.0 + 12.0;
        kit::draw_from_start(ui, line_g, x, y);
        let speech = format!("{caption}: {rate}. {line_text}");
        let r = ui.interact(
            card_r,
            egui::Id::unique("phone-summary"),
            egui::Sense::hover(),
        );
        winui::expose(&r, egui::Role::Label, &speech, true, None);
        ((pressed && enabled).then_some(cmd), h)
    }

    /// The views as chips in the strip at English `at`, scrolled sideways by a finger: All, each
    /// category that has downloads, Unfinished and Finished (the Queues page: its queues), each
    /// with its count, the shown one in the accent. A long press opens its menu (the desktop's
    /// Categories right-click). The view a tap asks for.
    fn chips(&mut self, ui: &mut Ui, at: egui::Rect, queues: bool) -> Option<View> {
        let ctx = ui.ctx().clone();
        let count = |v: View| self.items.iter().filter(|i| self.in_view(v, i)).count();
        let mut chips: Vec<(String, View)> = Vec::new();
        if queues {
            for (q, queue) in self.queues.iter().enumerate() {
                chips.push((
                    format!(
                        "{} ({})",
                        crate::i18n::t(&queue.name),
                        crate::i18n::integer(queue.items.len() as u64)
                    ),
                    View::Queue(q),
                ));
            }
        } else {
            let n = count(View::All);
            chips.push((
                format!(
                    "{} ({})",
                    crate::i18n::t("All"),
                    crate::i18n::integer(n as u64)
                ),
                View::All,
            ));
            // The states first, always in this order (the strip never shifts under a finger):
            // what is downloading, what waits (paused, queued), what is finished, what failed;
            // then the categories that have downloads.
            for (label, v) in [
                // i18n: the phone's filter chip: the downloads running now
                (crate::i18n::mark("Downloading"), View::Active),
                ("Unfinished", View::Unfinished(None)),
                ("Finished", View::Finished(None)),
                // i18n: the phone's filter chip: the downloads that failed
                (crate::i18n::mark("Failed"), View::Failed),
            ] {
                let n = count(v);
                chips.push((
                    format!(
                        "{} ({})",
                        crate::i18n::t(label),
                        crate::i18n::integer(n as u64)
                    ),
                    v,
                ));
            }
            for c in Category::named() {
                let n = count(View::Cat(c));
                if n > 0 || self.view == View::Cat(c) {
                    chips.push((
                        format!("{} ({})", c.shown(), crate::i18n::integer(n as u64)),
                        View::Cat(c),
                    ));
                }
            }
        }
        // Material's filter chips (32 dp, a 48 dp target), 8 dp apart, scrolled sideways by a
        // finger; the strip fades at the edge where more chips are, so it reads as scrollable.
        let widths: Vec<f32> = chips
            .iter()
            .map(|(label, view)| crate::phonekit::chip_width(ui, label, self.view == *view))
            .collect();
        let total: f32 = widths.iter().sum::<f32>() + 8.0 * (chips.len().max(1) - 1) as f32;
        let room = at.width() - 2.0 * EDGE;
        let max_off = (total - room).max(0.0);
        // Sideways: dragged by a finger (its own offset, mirrored as the strip is).
        let key = egui::Id::unique(("phone-chips-offset", queues));
        let strip = ui.interact(
            winui::rect(at),
            egui::Id::unique(("phone-chips", queues)),
            egui::Sense::drag(),
        );
        // Kept across list changes (minor 4): when the counts change the chips' widths (a delete,
        // a download finishing), the chosen chip stays where it was on the screen; the offset
        // kept is the one asked for, clamped only to draw (a strip that shrinks and grows back
        // returns to it).
        let (mut off, sel_before): (f32, Option<f32>) = ctx
            .data(|d| d.get_temp::<(f32, Option<f32>)>(key))
            .unwrap_or((0.0, None));
        let sel_now = chips
            .iter()
            .position(|(_, v)| *v == self.view)
            .map(|k| widths[..k].iter().sum::<f32>() + 8.0 * k as f32);
        if strip.dragged() {
            off = off.clamp(0.0, max_off) - strip.drag_delta().x * winui::fwd();
        } else if let (Some(a), Some(b)) = (sel_before, sel_now) {
            off += b - a;
        }
        off = off.max(0.0);
        ctx.data_mut(|d| d.insert_temp(key, (off, sel_now)));
        let off = off.clamp(0.0, max_off);
        let clip = winui::rect(at).intersect(ui.clip_rect());
        let mut x = at.min.x + EDGE - off;
        let mut picked = None;
        let mut menu = None;
        let chip_h = 32.0;
        for ((label, view), w) in chips.iter().zip(&widths) {
            let chip = egui::Rect::from_min_size(
                pos2(x, at.center().y - chip_h / 2.0),
                egui::vec2(*w, chip_h),
            );
            x += w + 8.0;
            let cs = winui::rect(chip);
            if !cs.intersects(clip) {
                continue;
            }
            let on = self.view == *view;
            let mut clipped = ui.new_child(egui::UiBuilder::new().max_rect(clip));
            clipped.set_clip_rect(clip);
            let r = crate::phonekit::chip(
                &mut clipped,
                cs,
                egui::Id::unique(("phone-chip", label.as_str())),
                label,
                on,
            );
            // (The state filters, Downloading and Failed, have no menu of their own: a long
            // press there is a tap.)
            let menu_of = !matches!(view, View::Active | View::Failed);
            if menu_of && (held_long(ui, &r) || r.secondary_clicked()) {
                menu = Some((*view, r.interact_pointer_pos().unwrap_or(cs.center())));
            } else if r.clicked() && !on {
                picked = Some(*view);
            }
        }
        // More chips past an edge: the strip fades out there.
        let surface = crate::phonekit::tones().surface;
        let fade = |ui: &Ui, from_x: f32, dir: f32| {
            for k in 0..12 {
                let x0 = from_x + dir * 4.0 * k as f32;
                let r = egui::Rect::from_x_y_ranges(
                    egui::Rangef::new(x0.min(x0 + dir * 4.0), x0.max(x0 + dir * 4.0)),
                    clip.y_range(),
                );
                ui.painter()
                    .rect_filled(r, 0.0, surface.gamma_multiply(1.0 - k as f32 / 12.0));
            }
        };
        let (lead_edge, trail_edge) = if winui::rtl() {
            (clip.max.x, clip.min.x)
        } else {
            (clip.min.x, clip.max.x)
        };
        if off < max_off - 1.0 {
            fade(ui, trail_edge, -winui::fwd());
        }
        if off > 1.0 {
            fade(ui, lead_edge, winui::fwd());
        }
        if let Some((view, p)) = menu {
            self.open_popup_asked(Popup::Node(Some(view)), p, &ctx);
        }
        picked
    }

    /// Whether a menu sheet, selection mode, the search or another page than Downloads is
    /// over the list (Back closes it, or goes to Downloads).
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn phone_overlay(&self, ctx: &egui::Context) -> bool {
        // A kit sheet, dialog or page over the app (phonekit::floating): Back closes it; and
        // the app's own windows over the pages (phonedl.rs).
        crate::phonekit::floating(ctx)
            || self.phone_modal()
            || self.popup.is_some()
            || !self.phone_pages.is_empty()
            || current_tab(ctx) != Tab::Downloads
            || ctx
                .data(|d| d.get_temp::<bool>(picking_id()))
                .unwrap_or(false)
            || ctx
                .data(|d| d.get_temp::<bool>(search_id()))
                .unwrap_or(false)
    }
}

/// The Browser page in `page` while the phone's browser is being made: its top bar, and a word
/// of what comes, and what works meanwhile (Share).
fn browser_page(ui: &mut Ui, page: egui::Rect) {
    let top = egui::Rect::from_min_size(page.min, egui::vec2(page.width(), BAR_H));
    top_bar(ui, top);
    logo(
        ui,
        egui::Rect::from_center_size(
            pos2(top.min.x + PAD + 15.0, top.center().y),
            egui::vec2(30.0, 30.0),
        ),
    );
    bar_title(
        ui,
        top,
        top.min.x + PAD + 40.0,
        Tab::Browser.label(),
        page.width() - PAD * 2.0 - 40.0,
    );
    let c = pos2(page.center().x, top.max.y + (page.max.y - top.max.y) * 0.4);
    let p = ui.painter();
    icon(
        p,
        c + egui::vec2(0.0, -44.0),
        56.0,
        Ico::Globe,
        crate::phonekit::tones().on_surface_variant,
        2.0,
    );
    // i18n: the phone's Browser page, until the app's own browser comes
    let title = crate::i18n::t("The browser is coming soon");
    let width = page.width() - 2.0 * 32.0;
    let galley = |text: &str, f: egui::FontId, color| {
        let mut job = egui::text::LayoutJob::simple(text.to_owned(), f, color, width);
        job.halign = egui::Align::Center;
        p.layout_job(job)
    };
    let g = galley(title, font_bold(18.0), crate::phonekit::tones().on_surface);
    let gh = g.size().y;
    p.galley(pos2(c.x, c.y), g, crate::phonekit::tones().on_surface);
    let sub = galley(
        // i18n: the phone's Browser page, under "The browser is coming soon"
        crate::i18n::t(
            "Until then, share a link from any browser to Mister Download Manager, or copy it and tap Add link.",
        ),
        font(14.0),
        crate::phonekit::tones().on_surface_variant,
    );
    p.galley(
        pos2(c.x, c.y + gh + 10.0),
        sub,
        crate::phonekit::tones().on_surface_variant,
    );
}

/// The bottom bar in `at`, `tab` chosen: each page's icon over its name, the chosen one in the
/// accent with a short line under it. The page a tap asks for.
fn nav_bar(ui: &mut Ui, at: egui::Rect, tab: Tab, rail: bool) -> Option<Tab> {
    let dests: Vec<crate::phonekit::Dest> = Tab::ALL
        .iter()
        .map(|t| crate::phonekit::Dest {
            icon: t.icon(),
            label: t.label(),
        })
        .collect();
    let chosen = Tab::ALL.iter().position(|t| *t == tab).unwrap_or(0);
    let id = egui::Id::unique("phone-nav");
    if rail {
        crate::phonekit::nav_rail(ui, at, id, &dests, chosen)
    } else {
        crate::phonekit::nav_bar(ui, at, id, &dests, chosen)
    }
    .map(|k| Tab::ALL[k])
}

/// A page's top bar in `at` (English): Material's small top app bar's surface (no line: the
/// page's own colour runs on behind the status bar above it).
fn top_bar(ui: &Ui, at: egui::Rect) {
    ui.painter()
        .rect_filled(winui::rect(at), 0.0, crate::phonekit::tones().surface);
}

/// The Downloads (and Queues) page's top bar's height: Material's 64 dp, or a compact 48 on a
/// short screen (a phone on its side), where the list needs the height.
fn main_bar_h(ctx: &egui::Context) -> f32 {
    if ctx.content_rect().height() < 480.0 {
        TOUCH
    } else {
        BAR_H
    }
}

/// A top-level page's title in its top bar, from English x `x`: Title Large, cut to `width`.
fn bar_title(ui: &Ui, top: egui::Rect, x: f32, title: &str, width: f32) {
    let s = winui::rect(egui::Rect::from_min_size(
        pos2(x, top.min.y),
        egui::vec2(width, 0.0),
    ));
    let start = if winui::rtl() { s.max.x } else { s.min.x };
    let g = crate::phonekit::layout(
        ui,
        title,
        crate::phonekit::Type::TitleLarge.font_capped(1.5),
        crate::phonekit::tones().on_surface,
        width,
        1,
    );
    let gh = g.size().y;
    crate::phonekit::draw_from_start(ui, g, start, top.center().y - gh / 2.0);
}

/// MDM's icon at English `at` (mirrored in a right-to-left interface), from the picture made for
/// the pixels it covers: 72 dp is 189 pixels at 420 dpi (#2481).
pub(crate) fn logo(ui: &Ui, at: egui::Rect) {
    crate::logo::paint(ui, winui::rect(at));
}

/// A button's look ([`phone_button`]).
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Face {
    /// Windows 11's button: its light face, its border and darker bottom edge.
    Standard,
    /// MDM's green with its darker bottom edge: the page's go action.
    Go,
}

/// A button at English `at`, `label` centred in `size` pt: its face ([`Face`]), pressed darker,
/// greyed when not `enabled`.
pub(crate) fn phone_button(
    ui: &mut Ui,
    at: egui::Rect,
    id: egui::Id,
    label: &str,
    face: Face,
    enabled: bool,
    size: f32,
) -> egui::Response {
    let screen = winui::rect(at);
    let r = ui.interact(
        screen,
        id,
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    let p = ui.painter();
    let down = enabled && r.is_pointer_button_down_on();
    let radius = if at.height() >= 48.0 { 6.0 } else { 5.0 };
    let c = colors();
    let (edge, border, fill, ink, text) = match face {
        Face::Go => (
            c.go_edge,
            c.go,
            if down {
                crate::derive::mix(c.go, c.go_edge, 0.35)
            } else {
                c.go
            },
            c.go_ink,
            font_bold(size),
        ),
        Face::Standard => (
            c.phone_button_bottom,
            c.phone_button_border,
            if down {
                crate::derive::mix(c.phone_button, c.phone_button_border, 0.45)
            } else {
                c.phone_button
            },
            crate::phonekit::tones().on_surface,
            font(size),
        ),
    };
    let fade = |col: egui::Color32| {
        if enabled {
            col
        } else {
            col.gamma_multiply(0.45)
        }
    };
    // The bottom edge (2 pt on a go action), the border round it, then the face.
    let bottom = if face == Face::Go { 2.0 } else { 1.0 };
    p.rect_filled(screen, radius, fade(edge));
    p.rect_filled(
        egui::Rect::from_min_max(screen.min, pos2(screen.max.x, screen.max.y - bottom)),
        radius,
        fade(border),
    );
    let inner = if face == Face::Go {
        egui::Rect::from_min_max(screen.min, pos2(screen.max.x, screen.max.y - bottom))
    } else {
        egui::Rect::from_min_max(
            screen.min + egui::vec2(1.0, 1.0),
            pos2(screen.max.x - 1.0, screen.max.y - bottom),
        )
    };
    p.rect_filled(inner, radius - 1.0, fade(fill));
    let shown = elide(ui, label, text.clone(), at.width() - 12.0);
    ui.painter().text(
        screen.center() - egui::vec2(0.0, bottom / 2.0),
        egui::Align2::CENTER_CENTER,
        shown,
        text,
        if enabled {
            ink
        } else {
            ink.gamma_multiply(0.5)
        },
    );
    winui::expose(&r, egui::Role::Button, label, enabled, None);
    r
}

/// The phone's drawn icons, after the design's 24-unit outlines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ico {
    Search,
    More,
    Pause,
    Play,
    Folder,
    Download,
    Globe,
    Queues,
    Sliders,
    Plus,
    Close,
    Back,
    Chevron,
    SelectAll,
    Copy,
    File,
    Pencil,
    Check,
    Link,
    Clock,
    Speed,
    Magnet,
    Palette,
    Language,
    Info,
    Shield,
    Gear,
    Bell,
    Minus,
    Retry,
    Error,
    // --- B: a download's actions.
    /// Android's share: three dots joined.
    Share,
    /// Delete: a bin.
    Trash,
    /// Sort: lines growing shorter.
    Sort,
    // --- C: the dashboard.
    /// Home: a house, the bottom bar's dashboard page.
    Home,
}

impl Ico {
    /// Every icon, for their review page (the phone's parts, `/show phone-parts`).
    pub(crate) const ALL: [Ico; 35] = [
        Ico::Search,
        Ico::More,
        Ico::Pause,
        Ico::Play,
        Ico::Folder,
        Ico::Download,
        Ico::Globe,
        Ico::Queues,
        Ico::Sliders,
        Ico::Plus,
        Ico::Close,
        Ico::Back,
        Ico::Chevron,
        Ico::SelectAll,
        Ico::Copy,
        Ico::File,
        Ico::Pencil,
        Ico::Check,
        Ico::Link,
        Ico::Clock,
        Ico::Speed,
        Ico::Magnet,
        Ico::Palette,
        Ico::Language,
        Ico::Info,
        Ico::Shield,
        Ico::Gear,
        Ico::Bell,
        Ico::Minus,
        Ico::Retry,
        Ico::Error,
        Ico::Share,
        Ico::Trash,
        Ico::Sort,
        Ico::Home,
    ];
}

/// `ico` centred on `c` (screen), `size` pt square, in `color`, its lines `width` (in the
/// design's 24 units). Pointing ones (Back, the chevron) point the reading's way.
pub(crate) fn icon(
    p: &egui::Painter,
    c: Pos2,
    size: f32,
    ico: Ico,
    color: egui::Color32,
    width: f32,
) {
    let s = size / 24.0;
    let dir = if winui::rtl() { -1.0 } else { 1.0 };
    let mirrored = matches!(ico, Ico::Back | Ico::Chevron);
    let at = |x: f32, y: f32| {
        let dx = (x - 12.0) * s;
        c + egui::vec2(if mirrored { dx * dir } else { dx }, (y - 12.0) * s)
    };
    let stroke = egui::Stroke::new(width * s, color);
    let line = |pts: &[(f32, f32)]| {
        p.add(egui::Shape::line(
            pts.iter().map(|(x, y)| at(*x, *y)).collect(),
            stroke,
        ));
    };
    let closed = |pts: &[(f32, f32)]| {
        p.add(egui::Shape::closed_line(
            pts.iter().map(|(x, y)| at(*x, *y)).collect(),
            stroke,
        ));
    };
    match ico {
        Ico::Search => {
            p.circle_stroke(at(11.0, 11.0), 7.0 * s, stroke);
            line(&[(16.0, 16.0), (20.0, 20.0)]);
        }
        Ico::More => {
            for y in [5.0, 12.0, 19.0] {
                p.circle_filled(at(12.0, y), 1.8 * s, color);
            }
        }
        Ico::Pause => {
            for x in [6.0, 14.0] {
                p.rect_filled(
                    egui::Rect::from_min_max(at(x, 5.0), at(x + 4.0, 19.0)),
                    1.0 * s,
                    color,
                );
            }
        }
        Ico::Play => {
            p.add(egui::Shape::convex_polygon(
                vec![at(8.0, 5.0), at(19.5, 12.0), at(8.0, 19.0)],
                color,
                egui::Stroke::NONE,
            ));
        }
        Ico::Folder => closed(&[
            (3.0, 7.0),
            (5.0, 5.0),
            (9.0, 5.0),
            (11.0, 7.0),
            (19.0, 7.0),
            (21.0, 9.0),
            (21.0, 17.0),
            (19.0, 19.0),
            (5.0, 19.0),
            (3.0, 17.0),
        ]),
        Ico::Download => {
            line(&[(12.0, 4.0), (12.0, 15.0)]);
            line(&[(7.0, 10.0), (12.0, 15.0), (17.0, 10.0)]);
            line(&[(5.0, 20.0), (19.0, 20.0)]);
        }
        Ico::Globe => {
            p.circle_stroke(at(12.0, 12.0), 9.0 * s, stroke);
            line(&[(3.0, 12.0), (21.0, 12.0)]);
            for side in [1.0, -1.0] {
                let pts: Vec<(f32, f32)> = (0..=16)
                    .map(|k| {
                        let a = std::f32::consts::PI * k as f32 / 16.0;
                        (12.0 + side * 2.6 * a.sin(), 12.0 - 9.0 * a.cos())
                    })
                    .collect();
                line(&pts);
            }
        }
        Ico::Queues => {
            line(&[(4.0, 6.0), (20.0, 6.0)]);
            line(&[(4.0, 12.0), (20.0, 12.0)]);
            line(&[(4.0, 18.0), (14.0, 18.0)]);
        }
        Ico::Sliders => {
            line(&[(4.0, 7.0), (14.0, 7.0)]);
            line(&[(18.0, 7.0), (20.0, 7.0)]);
            p.circle_stroke(at(16.0, 7.0), 2.0 * s, stroke);
            line(&[(4.0, 17.0), (8.0, 17.0)]);
            line(&[(12.0, 17.0), (20.0, 17.0)]);
            p.circle_stroke(at(10.0, 17.0), 2.0 * s, stroke);
        }
        Ico::Plus => {
            line(&[(12.0, 5.0), (12.0, 19.0)]);
            line(&[(5.0, 12.0), (19.0, 12.0)]);
        }
        Ico::Close => {
            line(&[(6.0, 6.0), (18.0, 18.0)]);
            line(&[(18.0, 6.0), (6.0, 18.0)]);
        }
        Ico::Back => {
            line(&[(19.0, 12.0), (5.0, 12.0)]);
            line(&[(11.0, 6.0), (5.0, 12.0), (11.0, 18.0)]);
        }
        Ico::Chevron => line(&[(9.0, 6.0), (15.0, 12.0), (9.0, 18.0)]),
        Ico::SelectAll => {
            closed(&[(4.0, 4.0), (20.0, 4.0), (20.0, 20.0), (4.0, 20.0)]);
            line(&[(8.0, 12.0), (11.0, 15.5), (16.5, 8.5)]);
        }
        Ico::Copy => {
            closed(&[(9.0, 9.0), (20.0, 9.0), (20.0, 20.0), (9.0, 20.0)]);
            line(&[(5.0, 15.0), (5.0, 5.0), (6.0, 4.0), (16.0, 4.0)]);
        }
        Ico::Pencil => {
            closed(&[
                (4.0, 20.0),
                (8.0, 20.0),
                (19.0, 9.0),
                (15.0, 5.0),
                (4.0, 16.0),
            ]);
            line(&[(13.5, 6.5), (17.5, 10.5)]);
        }
        Ico::File => {
            closed(&[
                (6.0, 3.0),
                (14.0, 3.0),
                (19.0, 8.0),
                (19.0, 21.0),
                (6.0, 21.0),
            ]);
            line(&[(14.0, 3.0), (14.0, 8.0), (19.0, 8.0)]);
        }
        Ico::Minus => line(&[(5.0, 12.0), (19.0, 12.0)]),
        Ico::Retry => {
            // A circle's arrow turning back.
            let pts: Vec<(f32, f32)> = (0..=20)
                .map(|k| {
                    let a = std::f32::consts::PI * (0.15 + 1.6 * k as f32 / 20.0);
                    (12.0 + 7.5 * a.cos(), 12.0 - 7.5 * a.sin())
                })
                .collect();
            line(&pts);
            line(&[(19.5, 5.0), (19.0, 9.5), (14.8, 8.8)]);
        }
        Ico::Share => {
            for (x, y) in [(17.0, 5.5), (6.5, 12.0), (17.0, 18.5)] {
                p.circle_stroke(at(x, y), 2.5 * s, stroke);
            }
            line(&[(14.8, 6.9), (8.7, 10.6)]);
            line(&[(8.7, 13.4), (14.8, 17.1)]);
        }
        Ico::Trash => {
            line(&[(4.0, 6.5), (20.0, 6.5)]);
            line(&[(9.5, 6.5), (9.5, 4.0), (14.5, 4.0), (14.5, 6.5)]);
            closed(&[(6.0, 6.5), (7.0, 20.0), (17.0, 20.0), (18.0, 6.5)]);
            line(&[(10.0, 10.0), (10.0, 16.5)]);
            line(&[(14.0, 10.0), (14.0, 16.5)]);
        }
        Ico::Sort => {
            line(&[(4.0, 7.0), (20.0, 7.0)]);
            line(&[(4.0, 12.0), (15.0, 12.0)]);
            line(&[(4.0, 17.0), (10.0, 17.0)]);
        }
        Ico::Home => {
            line(&[(3.0, 11.0), (12.0, 3.5), (21.0, 11.0)]);
            line(&[(5.5, 9.5), (5.5, 20.0), (18.5, 20.0), (18.5, 9.5)]);
            // The way in: an opening in the front, a step above the floor.
            line(&[(10.0, 20.0), (10.0, 14.5), (14.0, 14.5), (14.0, 20.0)]);
        }
        Ico::Error => {
            p.circle_stroke(at(12.0, 12.0), 9.0 * s, stroke);
            line(&[(12.0, 7.0), (12.0, 13.0)]);
            p.circle_filled(at(12.0, 16.5), 1.3 * s, color);
        }
        Ico::Bell => {
            line(&[
                (6.0, 17.0),
                (6.0, 11.0),
                (7.0, 7.5),
                (9.5, 5.0),
                (12.0, 4.5),
                (14.5, 5.0),
                (17.0, 7.5),
                (18.0, 11.0),
                (18.0, 17.0),
            ]);
            line(&[(4.5, 17.0), (19.5, 17.0)]);
            line(&[(10.0, 20.0), (14.0, 20.0)]);
        }
        Ico::Check => line(&[(5.0, 12.5), (10.0, 17.5), (19.5, 7.0)]),
        Ico::Link => {
            // Two links of a chain, slanted.
            line(&[(10.0, 14.0), (14.0, 10.0)]);
            line(&[
                (11.0, 7.0),
                (13.0, 5.0),
                (16.0, 4.0),
                (19.0, 5.0),
                (20.0, 8.0),
                (19.0, 11.0),
                (17.0, 13.0),
            ]);
            line(&[
                (13.0, 17.0),
                (11.0, 19.0),
                (8.0, 20.0),
                (5.0, 19.0),
                (4.0, 16.0),
                (5.0, 13.0),
                (7.0, 11.0),
            ]);
        }
        Ico::Clock => {
            p.circle_stroke(at(12.0, 12.0), 9.0 * s, stroke);
            line(&[(12.0, 7.0), (12.0, 12.0), (15.5, 14.0)]);
        }
        Ico::Speed => {
            // A gauge: its arc and its needle.
            let pts: Vec<(f32, f32)> = (0..=16)
                .map(|k| {
                    let a = std::f32::consts::PI * (1.0 + k as f32 / 16.0);
                    (12.0 + 9.0 * a.cos(), 15.0 + 9.0 * a.sin())
                })
                .collect();
            line(&pts);
            line(&[(12.0, 15.0), (16.5, 9.5)]);
            p.circle_filled(at(12.0, 15.0), 1.6 * s, color);
        }
        Ico::Magnet => {
            line(&[
                (6.0, 4.0),
                (6.0, 12.0),
                (7.0, 16.0),
                (9.5, 18.5),
                (12.0, 19.0),
                (14.5, 18.5),
                (17.0, 16.0),
                (18.0, 12.0),
                (18.0, 4.0),
            ]);
            line(&[
                (10.0, 4.0),
                (10.0, 12.0),
                (12.0, 14.5),
                (14.0, 12.0),
                (14.0, 4.0),
            ]);
            line(&[(6.0, 8.0), (10.0, 8.0)]);
            line(&[(14.0, 8.0), (18.0, 8.0)]);
        }
        Ico::Palette => {
            p.circle_stroke(at(12.0, 12.0), 9.0 * s, stroke);
            for (x, y) in [(8.0, 10.0), (12.0, 7.5), (16.0, 10.0)] {
                p.circle_filled(at(x, y), 1.4 * s, color);
            }
            p.circle_stroke(at(13.5, 15.5), 2.0 * s, stroke);
        }
        Ico::Language => {
            // A letter A beside a character's strokes, the usual sign for languages.
            line(&[(3.0, 6.0), (13.0, 6.0)]);
            line(&[(8.0, 4.0), (8.0, 6.0)]);
            line(&[(11.0, 6.0), (9.5, 10.5), (6.5, 13.5), (4.0, 15.0)]);
            line(&[(6.5, 9.0), (9.0, 12.5), (11.5, 14.0)]);
            line(&[(11.0, 21.0), (15.5, 11.0), (20.0, 21.0)]);
            line(&[(12.8, 17.5), (18.2, 17.5)]);
        }
        Ico::Info => {
            p.circle_stroke(at(12.0, 12.0), 9.0 * s, stroke);
            line(&[(12.0, 11.0), (12.0, 17.0)]);
            p.circle_filled(at(12.0, 7.8), 1.3 * s, color);
        }
        Ico::Shield => closed(&[
            (12.0, 3.0),
            (19.0, 6.0),
            (19.0, 11.0),
            (17.5, 16.0),
            (12.0, 21.0),
            (6.5, 16.0),
            (5.0, 11.0),
            (5.0, 6.0),
        ]),
        Ico::Gear => {
            p.circle_stroke(at(12.0, 12.0), 3.0 * s, stroke);
            let pts: Vec<(f32, f32)> = (0..=48)
                .map(|k| {
                    let a = std::f32::consts::TAU * k as f32 / 48.0;
                    // Eight teeth: the radius steps between 6.5 and 9.
                    let tooth = ((a * 8.0 / std::f32::consts::TAU + 0.25).fract() < 0.5) as u8;
                    let r = if tooth == 1 { 9.0 } else { 6.8 };
                    (12.0 + r * a.cos(), 12.0 + r * a.sin())
                })
                .collect();
            line(&pts);
        }
    }
}

/// What a touch on the list asked for.
#[derive(Default)]
struct ListTouch {
    /// A row tapped: its index, and whether it was held (a long press).
    tapped: Option<(usize, bool)>,
    /// A row's menu asked for (a right-click in the desktop's preview), where.
    menu: Option<(usize, Pos2)>,
    /// A row's own button tapped, for a row in this state: Pause, Resume, or its folder.
    action: Option<(usize, RowState)>,
}

/// What a row's own button does ([`phone_list`]).
#[derive(Clone, Copy, PartialEq)]
enum RowState {
    /// Downloading: Pause.
    Running,
    /// Stopped, failed or waiting: Resume.
    Stopped,
    /// Complete (or can't start): its folder.
    Done,
    /// Failed: Retry, with the reason in its line.
    Failed,
    /// An HTTP file needs credentials before its next attempt.
    SignIn,
}

/// One row of the phone's list, worked out from its download and its desktop row.
/// A finished download's time on its row (N4), as a phone says it: "Today 10:42",
/// "Yesterday 18:05", "30 November" (day and month in the order Options → Regional or the
/// system gives), with the year when it isn't this one. The clock is the regional one too.
pub(crate) fn row_when(stored: &str) -> String {
    let Some(t) = crate::model::stamp_time(stored) else {
        return String::new();
    };
    when_on(
        t,
        crate::clock::now().date_naive(),
        crate::regional::current(),
    )
}

/// A time as the phone says it ([`row_when`]'s words: "Today 10:42", "30 November"), no seconds.
/// (The browser's block lists use it: built for Android and its tests.)
#[cfg_attr(
    not(any(target_os = "android", feature = "android-core")),
    allow(dead_code)
)]
pub(crate) fn phone_when(t: chrono::NaiveDateTime) -> String {
    when_on(
        t,
        crate::clock::now().date_naive(),
        crate::regional::current(),
    )
}

/// [`row_when`] for time `t`, on day `today`, in formats `f`.
fn when_on(
    t: chrono::NaiveDateTime,
    today: chrono::NaiveDate,
    f: crate::regional::Formats,
) -> String {
    use chrono::{Datelike, Timelike};
    let day = t.date();
    let time = crate::i18n::ltr(&crate::regional::clock_time_in(
        f.clock24,
        t.hour(),
        t.minute(),
    ));
    if day == today {
        return crate::i18n::fmt(
            // i18n: the phone's download row: when it finished, today; {time} = 10:42 or 10:42 AM
            crate::i18n::t("Today {time}"),
            &[("time", &time)],
        );
    }
    if today.pred_opt() == Some(day) {
        return crate::i18n::fmt(
            // i18n: the phone's download row: when it finished, yesterday; {time} = 10:42 or 10:42 AM
            crate::i18n::t("Yesterday {time}"),
            &[("time", &time)],
        );
    }
    let month = crate::i18n::t(crate::scheduler::MONTHS[day.month0() as usize]);
    let date = match f.order {
        crate::regional::DateOrder::Dmy => format!("{} {month}", day.day()),
        _ => format!("{month} {}", day.day()),
    };
    if day.year() == today.year() {
        date
    } else {
        format!("{date} {}", day.year())
    }
}

/// When the next scheduled queue starts, as the phone's Home page says it (`App::phone_home`):
/// the time alone today, "Tomorrow" and the time, else the day as a finished row says it
/// ([`when_on`]: "2 March", the year when it isn't this one) and the time.
fn next_run_on(
    start: chrono::NaiveDateTime,
    today: chrono::NaiveDate,
    f: crate::regional::Formats,
) -> String {
    use chrono::Timelike;
    let time = crate::i18n::ltr(&crate::regional::clock_time_in(
        f.clock24,
        start.hour(),
        start.minute(),
    ));
    if start.date() == today {
        return time;
    }
    if today.succ_opt() == Some(start.date()) {
        return crate::i18n::fmt(
            // i18n: the phone's Home page: when the next scheduled queue starts, tomorrow; {time} = 08:00 or 8:00 AM
            crate::i18n::t("Tomorrow {time}"),
            &[("time", &time)],
        );
    }
    format!("{} {time}", when_on(start, today, f))
}

struct PhoneRow {
    name: String,
    /// Its type on its tile: the extension, "TOR" for a torrent.
    tile: String,
    tile_ink: egui::Color32,
    /// How far it is while it isn't complete (the size known).
    progress: Option<f32>,
    /// Its line: what it is doing and its figures; the reason when it failed.
    meta: String,
    state: RowState,
    /// Finished, but its archive's test found it damaged: said in the error colour, as a
    /// failure is (it isn't shown as a success).
    damaged: bool,
    /// What it is doing while nothing is measured yet ([`stage_of`]): its bar then moves without
    /// a measure, and no size or percentage is shown.
    stage: Option<crate::phonekit::Stage>,
}

/// What a download is doing while it has nothing to measure yet, as the engine and the helpers
/// say it: the stage its row names ([`crate::phonekit::Stage`]). None once bytes or a size come
/// in, and for a download that isn't running.
pub(crate) fn stage_of(it: &Item) -> Option<crate::phonekit::Stage> {
    use crate::phonekit::Stage;
    use mdm_engine::download::State;
    if it.testing {
        return Some(Stage::Finishing);
    }
    // A video: the stage its job names (yt-dlp's progress, `Item::stage`).
    match it.stage()? {
        model::Stage::InstallingTool => return Some(Stage::InstallingTools),
        model::Stage::GettingVideo => return Some(Stage::GettingVideo),
        model::Stage::Starting => return Some(Stage::StartingVideo),
        model::Stage::Merging => return Some(Stage::Merging),
        model::Stage::Finishing => return Some(Stage::Finishing),
        model::Stage::Downloading => {}
    }
    match it.snap.as_ref().map(|s| &s.state) {
        Some(State::Merging) => return Some(Stage::Merging),
        Some(State::Verifying | State::Completing) => return Some(Stage::Finishing),
        Some(State::Probing) => return Some(Stage::Connecting),
        _ => {}
    }
    if it.downloaded > 0 || it.size.is_some() {
        return None;
    }
    Some(if it.video.is_some() {
        Stage::GettingVideo
    } else if it.torrent.is_some() || it.remote.is_some() {
        Stage::GettingTorrentInfo
    } else {
        Stage::Connecting
    })
}

impl PhoneRow {
    fn of(it: &Item, row: &list::Row) -> Self {
        let torrent = it.torrent.is_some() || it.remote.is_some();
        let state = if it.live.is_some() {
            RowState::Running
        } else if it.needs_http_login() {
            RowState::SignIn
        } else if it.status == model::Status::Error {
            RowState::Failed
        } else if it.can_start() {
            RowState::Stopped
        } else {
            RowState::Done
        };
        let c = colors();
        let tile_ink = if torrent {
            c.phone_kind_torrent
        } else {
            kind_ink(&it.file_name)
        };
        let tile = if torrent {
            "TOR".to_owned()
        } else {
            std::path::Path::new(&it.file_name)
                .extension()
                .map(|e| e.to_string_lossy().to_uppercase())
                .filter(|e| !e.is_empty() && e.chars().count() <= 4)
                .unwrap_or_default()
        };
        let size = it.size.map(model::size);
        let done = model::size(it.size.map_or(it.downloaded, |s| it.downloaded.min(s)));
        let of_size = |size: &str| {
            crate::i18n::fmt(
                crate::i18n::t("{done} of {size}"),
                &[
                    ("done", &crate::i18n::isolate(&done)),
                    ("size", &crate::i18n::isolate(size)),
                ],
            )
        };
        let stage = stage_of(it);
        let mut parts: Vec<String> = Vec::new();
        match state {
            RowState::Running if stage.is_some() => {
                parts.push(stage.map(|s| s.label().to_owned()).unwrap_or_default());
            }
            RowState::Failed | RowState::SignIn => {
                if state == RowState::SignIn {
                    parts.push(crate::i18n::t("Sign in").to_owned());
                }
                // The reason, in the download's own words (its last error), else the list's.
                parts.push(
                    it.error
                        .as_deref()
                        .filter(|e| !e.trim().is_empty())
                        .map(super::phonesystem::plain_error)
                        .unwrap_or_else(|| row.cells[list::STATUS].clone()),
                );
            }
            RowState::Running => {
                parts.push(
                    size.as_deref()
                        .map_or_else(|| crate::i18n::isolate(&done), of_size),
                );
                // Short (no decimals): with the time left it fits a phone's line (M4).
                if !row.cells[list::RATE].is_empty() {
                    parts.push(crate::i18n::isolate(&phone_rate(it.rate())));
                }
                // Its time left, short ("1 h 6 min"), as the card and its page say it.
                if !row.cells[4].is_empty()
                    && let Some(left) = it.seconds_left()
                {
                    parts.push(model::phone_time(left));
                }
                // Its server can't resume (no ranges): an interruption starts it over (M17).
                if it.resumable == Some(false) {
                    // i18n: the phone's row: the server can't resume this download, so a stop or a restart of the app starts it from the beginning
                    parts.push(crate::i18n::t("can't resume: a stop starts it over").to_owned());
                }
            }
            RowState::Stopped => {
                // The phone says Paused for what the user paused (its Resume goes on), as its
                // notification and its Pause button do.
                parts.push(if it.status == model::Status::Stopped {
                    // i18n: the phone's row and notification: a download the user paused
                    crate::i18n::t("Paused").to_owned()
                } else {
                    crate::i18n::t(row.status_group).to_owned()
                });
                if let Some(f) = it.list_fraction() {
                    parts.push(crate::i18n::percent(f, 0));
                }
                parts.push(
                    size.as_deref()
                        .map_or_else(|| crate::i18n::isolate(&done), of_size),
                );
                if it.resumable == Some(false) {
                    // i18n: the phone's row: a paused download whose server can't resume: Resume starts it from the beginning
                    parts.push(crate::i18n::t("Resume starts it over").to_owned());
                }
            }
            RowState::Done => {
                parts.push(row.cells[list::STATUS].clone());
                if let Some(s) = &size {
                    parts.push(crate::i18n::isolate(s));
                }
                // When, as a phone says it (N4): Today 10:42, Yesterday, 30 November.
                let when = it.last_try.as_deref().or(it.added.as_deref()).map(row_when);
                if let Some(when) = when.filter(|w| !w.is_empty()) {
                    parts.push(when);
                } else if !row.cells[6].is_empty() {
                    parts.push(row.cells[6].clone());
                }
            }
        }
        PhoneRow {
            name: crate::i18n::isolate(&it.file_name),
            tile,
            tile_ink,
            progress: (state != RowState::Done)
                .then(|| row.progress.map(|f| f.clamp(0.0, 1.0) as f32))
                .flatten(),
            meta: parts
                .into_iter()
                .filter(|s| !s.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
            state,
            damaged: it.damaged && it.status == model::Status::Complete && !it.testing,
            stage,
        }
    }

    /// A row whose download is gone from the list this frame: its desktop row's words.
    fn bare(row: &list::Row) -> Self {
        PhoneRow {
            name: row.cells[0].clone(),
            tile: String::new(),
            tile_ink: crate::phonekit::tones().on_surface_variant,
            progress: None,
            meta: row.cells[list::STATUS].clone(),
            state: RowState::Done,
            damaged: false,
            stage: None,
        }
    }
}

/// Whether the top bar is a search box (kept with the window's memory).
fn search_id() -> egui::Id {
    egui::Id::unique("phone-search")
}

/// The list's File Name filter (the desktop's, `list::Filter::Text`): `query`, or none when
/// empty.
fn set_name_filter(list: &mut list::ListState, query: &str) {
    if list.filters.is_empty() {
        list.filters.resize(list::COLS, None);
    }
    list.filters[0] = (!query.is_empty()).then(|| list::Filter::Text(query.to_owned()));
}

/// Whether the download list is scrolled down (Add link folds to its icon then).
fn list_scrolled_id() -> egui::Id {
    egui::Id::unique("phone-list-scrolled")
}

/// Whether the list is in selection mode (kept with the window's memory).
fn picking_id() -> egui::Id {
    egui::Id::unique("phone-picking")
}

/// The download list in `ui`'s room (the list's card), one row per download: its type's tile,
/// its name and its source's chip, then (not done) its progress bar, and its line ([`PhoneRow`]);
/// at its end its own button (Pause, Resume, or its folder; [`RowState`]). In selection mode
/// (`picking`) a check circle takes the tile's place and the picked rows are tinted. Room is
/// left under the last row for Add link.
fn phone_list(ui: &mut Ui, rows: &[PhoneRow], selected: &[bool], picking: bool) -> ListTouch {
    use crate::phonekit::{self as kit, Type};
    let t = kit::tones();
    let mut touch = ListTouch::default();
    let width = ui.max_rect().width();
    let out = crate::phonekit::scroll(
        ui,
        egui::Id::unique("phone-list"),
        egui::ScrollArea::vertical()
            .id_salt("phone-list")
            .auto_shrink([false, false]),
        |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, row) in rows.iter().enumerate() {
                // Laid out first: the row is as tall as its name (two lines at most), its bar and
                // its line need, at least Material's two-line row.
                let text_x = 16.0 + 40.0 + 16.0;
                let text_w = (width - text_x - 4.0 - TOUCH - 4.0).max(60.0);
                let name = kit::layout(
                    ui,
                    &row.name,
                    Type::BodyLarge.font(),
                    t.on_surface,
                    text_w,
                    2,
                );
                let failed =
                    matches!(row.state, RowState::Failed | RowState::SignIn) || row.damaged;
                let meta_ink = if failed {
                    t.error
                } else {
                    t.on_surface_variant
                };
                let meta = kit::layout(
                    ui,
                    &row.meta,
                    Type::BodyMedium.font(),
                    meta_ink,
                    text_w,
                    // Its figures wrap rather than being cut (the speed, the time left), more
                    // lines at a large font size.
                    if kit::text_scale() > 1.3 { 4 } else { 2 },
                );
                let bar = row.stage.is_some()
                    || (row.progress.is_some()
                        && matches!(row.state, RowState::Running | RowState::Stopped));
                let (nh, mh) = (name.size().y, meta.size().y);
                let h =
                    (12.0 + nh + if bar { 12.0 } else { 4.0 } + mh + 12.0).max(kit::dp::ROW_TWO);
                let (screen, r) =
                    ui.allocate_exact_size(egui::vec2(width, h), egui::Sense::click());
                let picked = picking && selected.get(i).copied().unwrap_or(false);
                if picked {
                    ui.painter().rect_filled(screen, 0.0, t.secondary_container);
                }
                kit::pressed(ui, screen, &r, 0.0, t.on_surface);
                // The type's tile (or, while picking, the check circle) at the start.
                let tile_c = pos2(
                    kit::start_x(screen, 16.0 + 20.0),
                    screen.min.y + 12.0 + 20.0,
                );
                if picking {
                    check_circle(
                        ui,
                        r.id,
                        egui::Rect::from_center_size(tile_c, egui::vec2(24.0, 24.0)),
                        picked,
                    );
                } else {
                    let tr = egui::Rect::from_center_size(tile_c, egui::vec2(40.0, 40.0));
                    ui.painter().rect_filled(tr, 10.0, t.container_high);
                    if failed {
                        icon(ui.painter(), tr.center(), 22.0, Ico::Error, t.error, 1.8);
                    } else if row.tile.is_empty() {
                        icon(
                            ui.painter(),
                            tr.center(),
                            22.0,
                            Ico::File,
                            row.tile_ink,
                            1.8,
                        );
                    } else {
                        let g = kit::label_galley(
                            ui,
                            &row.tile,
                            Type::LabelSmall.font_capped(1.3),
                            row.tile_ink,
                            38.0,
                        );
                        let gs = g.size();
                        ui.painter().galley(tr.center() - gs / 2.0, g, row.tile_ink);
                    }
                }
                let x = kit::start_x(screen, text_x);
                let mut y = screen.min.y + 12.0;
                kit::draw_from_start(ui, name, x, y);
                y += nh;
                if bar {
                    let b = kit::from_start(x, y + 6.0, text_w, 4.0);
                    match (row.stage, row.progress) {
                        // Nothing measured yet: the bar moves without a measure.
                        (Some(_), _) | (None, None) => {
                            kit::linear_busy(ui, b, t.primary, t.progress_track);
                        }
                        (None, Some(f)) => {
                            let shown = ui.ctx().animate_value_with_time(r.id.with("bar"), f, 0.35);
                            let fill = if row.state == RowState::Running {
                                t.primary
                            } else {
                                t.outline
                            };
                            kit::progress(ui, b, shown, fill, t.progress_track);
                        }
                    }
                    y += 12.0;
                } else {
                    y += 4.0;
                }
                kit::draw_from_start(ui, meta, x, y);
                // Its own button at its end (not while picking), a 48 dp target.
                let mut on_button = false;
                if !picking {
                    let c = pos2(kit::end_x(screen, 4.0 + TOUCH / 2.0), tile_c.y);
                    let bs = egui::Rect::from_center_size(c, egui::vec2(TOUCH, TOUCH));
                    let br = ui.interact(bs, r.id.with("own"), egui::Sense::click());
                    on_button |= br.hovered() || br.is_pointer_button_down_on();
                    row_button(ui, bs, row.state, &row.name, &br);
                    if br.clicked() {
                        kit::haptic();
                        touch.action = Some((i, row.state));
                    }
                }
                let speech = format!("{}, {}", row.name, row.meta);
                winui::expose(&r, egui::Role::ListItem, &speech, true, Some(picked));
                let held = !on_button && held_long(ui, &r);
                let after_hold = r.clicked()
                    && ui.data_mut(|d| d.remove_temp::<bool>(r.id.with("held-done")).is_some());
                if r.secondary_clicked() {
                    let p = r.interact_pointer_pos().unwrap_or(screen.center());
                    touch.menu = Some((i, p));
                } else if held {
                    kit::haptic();
                    touch.tapped = Some((i, true));
                    ui.data_mut(|d| d.insert_temp(r.id.with("held-done"), true));
                } else if r.clicked() && !after_hold && !on_button {
                    touch.tapped = Some((i, false));
                }
            }
            // Room under the last row for Add link, which floats over the list's end.
            if !picking {
                ui.add_space(56.0 + 16.0 + 16.0);
            }
        },
    );
    let scrolled = out.state.clamped_offset().y > 8.0;
    ui.ctx()
        .data_mut(|d| d.insert_temp(list_scrolled_id(), scrolled));
    touch
}

/// The colour a file's type is written in on its tile, by its kind (its category).
pub(crate) fn kind_ink(name: &str) -> egui::Color32 {
    let c = colors();
    match Category::of(name) {
        Category::Video => c.phone_kind_video,
        Category::Programs => c.phone_kind_program,
        Category::Compressed => c.phone_kind_compressed,
        Category::Music => c.phone_kind_music,
        Category::Documents => c.phone_kind_document,
        Category::Torrents => c.phone_kind_torrent,
        _ => crate::phonekit::tones().on_surface_variant,
    }
}

/// A row's own button at `screen`: Pause while it runs, Resume when it can go on, its folder
/// when it is done, Retry when it failed; all in the icons' neutral ink, as Material's list
/// items have (the row's bar and text say its state; red stays for the failure's own words).
fn row_button(ui: &Ui, screen: egui::Rect, state: RowState, name: &str, r: &egui::Response) {
    let c = screen.center();
    if r.is_pointer_button_down_on() {
        ui.painter().circle_filled(
            c,
            20.0,
            crate::phonekit::state_layer(crate::phonekit::tones().on_surface),
        );
    }
    let (ico, ink, label) = match state {
        RowState::Running => (
            Ico::Pause,
            crate::phonekit::tones().on_surface_variant,
            // i18n: a download's own button in the phone's list; {name} its file's name
            crate::i18n::t("Pause {name}"),
        ),
        RowState::Stopped => (
            Ico::Play,
            crate::phonekit::tones().on_surface_variant,
            // i18n: a download's own button in the phone's list; {name} its file's name
            crate::i18n::t("Resume {name}"),
        ),
        RowState::Done => (
            Ico::Folder,
            crate::phonekit::tones().on_surface_variant,
            // i18n: a finished download's own button in the phone's list; {name} its file's name
            crate::i18n::t("Open the folder of {name}"),
        ),
        RowState::SignIn => (
            Ico::Shield,
            crate::phonekit::tones().error,
            crate::i18n::t("Sign in"),
        ),
        RowState::Failed => (
            Ico::Retry,
            crate::phonekit::tones().on_surface_variant,
            // i18n: a failed download's own button in the phone's list; {name} its file's name
            crate::i18n::t("Retry {name}"),
        ),
    };
    icon(ui.painter(), c, 22.0, ico, ink, 1.8);
    winui::expose(
        r,
        egui::Role::Button,
        &crate::i18n::fmt(label, &[("name", name)]),
        true,
        None,
    );
}

/// Selection mode's check circle at `screen`: filled with a tick when `on` (growing in), a ring
/// when not.
fn check_circle(ui: &Ui, id: egui::Id, screen: egui::Rect, on: bool) {
    let grow = ui.ctx().animate_bool_with_time(id.with("check"), on, 0.15);
    let p = ui.painter();
    let c = screen.center();
    p.circle_stroke(c, 10.0, egui::Stroke::new(1.5, colors().muted));
    if grow > 0.0 {
        p.circle_filled(c, 11.0 * grow, colors().selection);
        if grow > 0.6 {
            let ink = colors().selection_text;
            let tick = [
                c + egui::vec2(-4.5, 0.0),
                c + egui::vec2(-1.5, 3.5),
                c + egui::vec2(5.0, -3.5),
            ];
            p.line_segment([tick[0], tick[1]], egui::Stroke::new(2.0, ink));
            p.line_segment([tick[1], tick[2]], egui::Stroke::new(2.0, ink));
        }
    }
}

/// How long a row is held still before its menu opens: Android's long press.
const LONG_PRESS: f64 = 0.5;

/// Whether `r` has just been held still for [`LONG_PRESS`] (true once per press). MDM's own,
/// not egui's `long_touched`: that needs the press reported as a touch and a frame drawn between
/// 0.8 s and the release, and neither held on the emulator; this one counts any press (a mouse's
/// too, in the desktop's preview) and asks for the frames it needs.
pub(crate) fn held_long(ui: &Ui, r: &egui::Response) -> bool {
    let key = r.id.with("held");
    if !r.is_pointer_button_down_on() {
        ui.data_mut(|d| d.remove::<(f64, bool)>(key));
        return false;
    }
    let now = ui.input(|i| i.time);
    let (start, fired) = ui
        .data(|d| d.get_temp::<(f64, bool)>(key))
        .unwrap_or((now, false));
    // Moved away from where it pressed: a scroll, not a long press.
    let moved = ui.input(|i| {
        i.pointer
            .press_origin()
            .zip(i.pointer.latest_pos())
            .is_some_and(|(a, b)| a.distance(b) > 8.0)
    });
    let fire = !fired && !moved && now - start >= LONG_PRESS;
    ui.data_mut(|d| d.insert_temp(key, (start, fired || fire || moved)));
    if !fired && !moved {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(50));
    }
    fire
}

/// `text` from English point `at` (its left middle; mirrored, and its right middle, right to
/// left).
pub(crate) fn lead_text(ui: &Ui, at: Pos2, text: &str, font: egui::FontId, color: egui::Color32) {
    ui.painter().text(
        winui::rect(egui::Rect::from_min_size(at, egui::Vec2::ZERO)).min,
        if winui::rtl() {
            egui::Align2::RIGHT_CENTER
        } else {
            egui::Align2::LEFT_CENTER
        },
        text,
        font,
        color,
    );
}

/// `text` cut with "…" to fit `width` in `font`.
pub(crate) fn elide(ui: &Ui, text: &str, font: egui::FontId, width: f32) -> String {
    let fits = |s: &str| {
        ui.painter()
            .layout_no_wrap(s.to_owned(), font.clone(), egui::Color32::WHITE)
            .size()
            .x
            <= width
    };
    if fits(text) {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let s: String = chars[..mid].iter().collect::<String>() + "…";
        if fits(&s) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo].iter().collect::<String>() + "…"
}

/// The top bar's buttons' glyphs ([`Ico`]).
#[derive(Clone, Copy)]
enum Glyph {
    /// Three dots: the rest of the commands.
    More,
    /// A cross: closes the page ([`sheet`]), selection mode or the search.
    Close,
    /// An arrow pointing back: a page within a window goes back ([`sheet_back`]).
    Back,
    /// A box with a tick in it: Select all (selection mode).
    SelectAll,
    /// A magnifying glass: search the list.
    Search,
}

/// A square button of a top bar at English `at`, named `label` for a screen reader; true when
/// tapped.
fn bar_button(
    ui: &mut Ui,
    at: egui::Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    glyph: Glyph,
    label: &str,
) -> bool {
    let screen = winui::rect(at);
    let ico = match glyph {
        Glyph::More => Ico::More,
        Glyph::Close => Ico::Close,
        Glyph::Back => Ico::Back,
        Glyph::SelectAll => Ico::SelectAll,
        Glyph::Search => Ico::Search,
    };
    crate::phonekit::icon_button(
        ui,
        screen.center(),
        egui::Id::unique(id),
        ico,
        label,
        crate::phonekit::tones().on_surface,
    )
    .clicked()
}

/// How long the menu sheet takes to slide away as it closes (seconds).
const MENU_LEAVE: f64 = 0.18;

/// A menu row's height in the sheet: Android's list item.
const MENU_ROW_H: f32 = 48.0;

/// `entries` (a popup menu of the desktop's) as a sheet over the bottom of `full`, one row a
/// finger can hit for each, under a dimmed window: a tap runs an item, opens a submenu in the
/// sheet's place (a first row goes back), or outside the sheet closes it, as Back does. Which
/// submenu is open is kept for menu `serial`.
fn menu_sheet<C: Clone>(
    ui: &mut Ui,
    full: egui::Rect,
    entries: &[MenuEntry<C>],
    serial: u64,
    leaving: f32,
) -> PopupResult<C> {
    let ctx = ui.ctx().clone();
    let path_id = egui::Id::unique(("phone-menu-path", serial));
    // Opened on a submenu (the sort button, a submenu from the drawer): this many levels in,
    // where going back closes it.
    let base_id = egui::Id::unique(("phone-menu-base", serial));
    let base: usize = ctx.data(|d| d.get_temp(base_id)).unwrap_or(0);
    let mut path: Vec<usize> = ctx.data(|d| d.get_temp(path_id)).unwrap_or_default();
    // The entries of the open submenu, and its title.
    let mut here = entries;
    let mut title: Option<&str> = None;
    for &k in &path {
        match here.get(k) {
            Some(MenuEntry::Sub(label, _, children)) => {
                title = Some(label);
                here = children;
            }
            _ => break,
        }
    }
    let rows = here.len() + usize::from(title.is_some());
    let height = (rows as f32 * MENU_ROW_H + 16.0).min(full.height() * 0.85);
    // Opening, it rises from the bottom as the window behind it dims.
    // Closing (`leaving` from 0 to 1): it slides back down as the window behind brightens,
    // and takes no touches.
    let shown = entrance(&ctx, egui::Id::unique(("phone-menu", serial)), 0.22)
        * (1.0 - (leaving.clamp(0.0, 1.0)).powi(2));
    let live = leaving <= 0.0;
    let sheet = egui::Rect::from_min_max(pos2(full.min.x, full.max.y - height), full.max)
        .translate(egui::vec2(0.0, height * (1.0 - shown)));
    let scrim = ui.interact(
        full,
        egui::Id::unique(("phone-menu-scrim", serial)),
        if live {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    ui.painter().rect_filled(
        full,
        0.0,
        egui::Color32::from_black_alpha((110.0 * shown) as u8),
    );
    ui.painter().rect_filled(
        sheet,
        egui::CornerRadius {
            nw: 16,
            ne: 16,
            sw: 0,
            se: 0,
        },
        crate::phonekit::tones().surface,
    );
    let mut result = PopupResult::Open;
    let mut inside =
        ui.new_child(egui::UiBuilder::new().max_rect(sheet.shrink2(egui::vec2(0.0, 8.0))));
    crate::phonekit::scroll(
        &mut inside,
        egui::Id::unique(("phone-menu", serial, path.len())),
        egui::ScrollArea::vertical()
            .id_salt(("phone-menu", serial, path.len()))
            .auto_shrink([false, false]),
        |ui| {
            let width = ui.max_rect().width();
            if let Some(title) = title {
                let (at, r) = ui.allocate_exact_size(
                    egui::vec2(width, MENU_ROW_H),
                    if live {
                        egui::Sense::click()
                    } else {
                        egui::Sense::hover()
                    },
                );
                menu_row(
                    ui,
                    at,
                    &format!("‹  {}", menu_label(title)),
                    true,
                    false,
                    false,
                    &r,
                );
                if r.clicked() {
                    if path.len() > base {
                        path.pop();
                    } else {
                        result = PopupResult::Dismissed;
                    }
                }
            }
            for (k, e) in here.iter().enumerate() {
                if let MenuEntry::Sep = e {
                    let (at, _) =
                        ui.allocate_exact_size(egui::vec2(width, 9.0), egui::Sense::hover());
                    ui.painter().hline(
                        at.shrink2(egui::vec2(PAD, 0.0)).x_range(),
                        at.center().y,
                        egui::Stroke::new(1.0, crate::phonekit::tones().outline_variant),
                    );
                    continue;
                }
                let (label, enabled, checked, sub) = match e {
                    MenuEntry::Item(l, _, en, ch) | MenuEntry::Radio(l, _, en, ch) => {
                        (*l, *en, *ch, false)
                    }
                    MenuEntry::Sub(l, en, _) => (*l, *en, false, true),
                    MenuEntry::Sep => unreachable!(),
                };
                let sense = if enabled && live {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                };
                let (at, r) = ui.allocate_exact_size(egui::vec2(width, MENU_ROW_H), sense);
                menu_row(ui, at, &menu_label(label), enabled, checked, sub, &r);
                if enabled && r.clicked() {
                    match e {
                        MenuEntry::Item(_, c, ..) | MenuEntry::Radio(_, c, ..) => {
                            result = PopupResult::Chosen(c.clone());
                        }
                        MenuEntry::Sub(..) => path.push(k),
                        MenuEntry::Sep => {}
                    }
                }
            }
        },
    );
    let outside = scrim.clicked()
        && !scrim
            .interact_pointer_pos()
            .is_some_and(|p| sheet.contains(p));
    // Back: out of the submenu, else the menu closes.
    let back = live && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if back && path.len() > base {
        path.pop();
    } else if back || outside {
        result = PopupResult::Dismissed;
    }
    if matches!(result, PopupResult::Open) {
        ctx.data_mut(|d| d.insert_temp(path_id, path));
    } else {
        ctx.data_mut(|d| {
            d.remove::<Vec<usize>>(path_id);
            d.remove::<usize>(base_id);
        });
        // A frame without the sheet now: a touch is matched to the last frame's widgets, and
        // the sheet's backdrop would take the next one.
        ctx.request_repaint();
    }
    result
}

/// A menu's label in the interface language, without its access letter's `&` or the keyboard
/// shortcut some labels carry ("Move/Rename (Ctrl-M)"): a phone has no keyboard for it.
fn menu_label(label: &str) -> String {
    chrome::without_shortcut(&chrome::plain(crate::i18n::tc("menu", label)).0).to_owned()
}

/// One row of [`menu_sheet`] at `at` (screen): its label, a check mark when checked, an arrow
/// when it opens a submenu.
fn menu_row(
    ui: &Ui,
    at: egui::Rect,
    label: &str,
    enabled: bool,
    checked: bool,
    sub: bool,
    r: &egui::Response,
) {
    let p = ui.painter();
    if enabled && r.is_pointer_button_down_on() {
        p.rect_filled(at, 0.0, crate::phonekit::tones().outline_variant);
    }
    let ink = if enabled {
        crate::phonekit::tones().on_surface
    } else {
        colors().text_disabled
    };
    let rtl = winui::rtl();
    let lead = if rtl { at.max.x - PAD } else { at.min.x + PAD };
    let trail = if rtl { at.min.x + PAD } else { at.max.x - PAD };
    let dir = if rtl { -1.0 } else { 1.0 };
    let text_x = lead + dir * 28.0;
    p.text(
        pos2(text_x, at.center().y),
        if rtl {
            egui::Align2::RIGHT_CENTER
        } else {
            egui::Align2::LEFT_CENTER
        },
        label,
        font(16.0),
        ink,
    );
    let stroke = egui::Stroke::new(2.0, ink);
    if checked {
        let c = pos2(lead + dir * 9.0, at.center().y);
        p.line_segment(
            [
                c + egui::vec2(-6.0 * dir, 0.0),
                c + egui::vec2(-2.0 * dir, 4.0),
            ],
            stroke,
        );
        p.line_segment(
            [
                c + egui::vec2(-2.0 * dir, 4.0),
                c + egui::vec2(6.0 * dir, -5.0),
            ],
            stroke,
        );
    }
    if sub {
        let c = pos2(trail - dir * 4.0, at.center().y);
        p.line_segment([c + egui::vec2(-4.0 * dir, -6.0), c], stroke);
        p.line_segment([c, c + egui::vec2(-4.0 * dir, 6.0)], stroke);
    }
}

impl App {
    /// The downloads running now, each by its id and its job: what the notifications watch
    /// changes when this does (android.rs).
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn running_jobs(&self) -> Vec<(u64, usize)> {
        self.items
            .iter()
            .filter_map(|i| {
                let l = i.live.as_ref()?;
                Some((i.id, std::sync::Arc::as_ptr(&l.dl) as usize))
            })
            .collect()
    }

    /// The downloads running now, for the notifications' thread (android.rs `notices`), which
    /// reads their jobs while the window draws nothing.
    #[cfg(any(target_os = "android", feature = "android-core"))]
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn watch_list(&self) -> Vec<crate::android::notices::Watch> {
        self.items
            .iter()
            .filter_map(|i| {
                let l = i.live.as_ref()?;
                Some(crate::android::notices::Watch {
                    id: i.id,
                    name: i.file_name.clone(),
                    dest: i.dest.clone(),
                    job: l.dl.clone(),
                })
            })
            .collect()
    }
}

impl App {
    /// Whether there is work for the background runner (android.rs `background`): a download
    /// running, or a queue running with downloads still to start.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn background_busy(&self) -> bool {
        self.items.iter().any(|i| i.live.is_some()) || self.queues.iter().any(|q| q.running)
    }

    /// The Scheduler's clock as of `since` (local time), when it hasn't ticked yet: an app
    /// started for a queue's alarm (android.rs `run_headless`, #2515) sees the start come even
    /// when it came while the app was starting. An app that has ticked keeps its own clock.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn scheduler_since(&mut self, since: chrono::NaiveDateTime) {
        use chrono::Timelike;
        if self.clock.is_none() {
            self.clock = Some(since.time().num_seconds_from_midnight());
            self.clock_day = Some(since.date());
        }
    }

    /// The queue named `name` started by the user (the alarm's notice tapped, #2515), as its
    /// Start does; false when there is no such queue.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn start_queue_named(&mut self, name: &str) -> bool {
        match self.queues.iter().position(|q| q.name == name) {
            Some(q) => {
                self.start_queue(q);
                true
            }
            None => false,
        }
    }

    /// Queues that ran when Android last ended the app run on (`interrupted::take_queues`):
    /// those still in the list.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn resume_queues(&mut self, names: &[String]) {
        for q in self.queues.iter_mut().filter(|q| names.contains(&q.name)) {
            tracing::info!("a queue that ran when the app last ended runs on");
            q.running = true;
        }
    }

    /// The tick the background runner gives the app with no window (android.rs): the
    /// downloads, the queues and the Scheduler, as [`App::tick`]; the commands (a shared link,
    /// a window to open) wait for the window.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) fn background_tick(&mut self, ctx: &egui::Context) {
        self.commands_wait = true;
        self.tick(ctx);
        self.commands_wait = false;
    }
}

/// A transfer rate as a phone shows it: whole kilobytes, or megabytes with one decimal, in the
/// interface's number format and its short unit ("0 KB/s", "1.2 MB/s"; M16, not "0.000 KB/sec").
pub(crate) fn phone_rate(speed: f64) -> String {
    // Worked out from the number, not from the desktop's text: a language with its own digits
    // (Arabic) can't be parsed back, and showed the desktop's "0.000" (re-check 3).
    model::phone_speed(speed)
}

/// Whether the phone reaches the internet: Android's answer, and always off it (the dashboard's
/// connection, [`App::phone_home`], is also drawn where the phone's layout is looked at on a
/// computer).
fn phone_online() -> bool {
    #[cfg(target_os = "android")]
    {
        crate::android::online()
    }
    #[cfg(not(target_os = "android"))]
    {
        true
    }
}

#[cfg(test)]
mod when_tests {
    use crate::regional::{DateOrder, Formats};

    /// What `super::when_on` says, without its direction marks.
    fn when_on(t: chrono::NaiveDateTime, d: chrono::NaiveDate, f: Formats) -> String {
        super::when_on(t, d, f)
            .chars()
            .filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{2066}'..='\u{2069}'))
            .collect()
    }

    fn at(s: &str) -> chrono::NaiveDateTime {
        chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    /// What `super::next_run_on` says, without its direction marks.
    fn next_run_on(t: chrono::NaiveDateTime, d: chrono::NaiveDate, f: Formats) -> String {
        super::next_run_on(t, d, f)
            .chars()
            .filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{2066}'..='\u{2069}'))
            .collect()
    }

    /// The Home page's next run: the time alone today, Tomorrow, else the day and the time.
    #[test]
    fn the_next_run_says_its_day() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let f = Formats {
            custom: true,
            order: DateOrder::Dmy,
            clock24: true,
            week_start: 1,
        };
        assert_eq!(next_run_on(at("2026-11-30 21:00"), today, f), "21:00");
        assert_eq!(
            next_run_on(at("2026-12-01 08:00"), today, f),
            "Tomorrow 08:00"
        );
        assert_eq!(
            next_run_on(at("2026-12-06 08:00"), today, f),
            "6 December 08:00"
        );
        assert_eq!(
            next_run_on(at("2027-01-02 08:00"), today, f),
            "2 January 2027 08:00"
        );
    }

    /// The soonest start is the one that comes first from now, not the earliest time of day:
    /// at 20:00, a daily 21:00 comes before a daily 08:00, and a Sunday-only queue waits for
    /// its Sunday.
    #[test]
    fn the_next_run_is_the_soonest_from_now() {
        let now = at("2026-11-30 20:00"); // a Monday
        let daily = |h: u8| crate::queue::Schedule {
            start_at: Some((h, 0, 0)),
            days: [true; 7],
            ..Default::default()
        };
        let sunday = crate::queue::Schedule {
            start_at: Some((7, 0, 0)),
            days: [true, false, false, false, false, false, false],
            ..Default::default()
        };
        let soonest = [daily(8), daily(21), sunday]
            .iter()
            .filter_map(|s| crate::wake::next_start(s, now))
            .min();
        assert_eq!(soonest, Some(at("2026-11-30 21:00")));
    }

    /// N4: a finished row says Today, Yesterday or the day and month (the year when it isn't
    /// this one), in the regional order and clock.
    #[test]
    fn a_rows_time_as_a_phone_says_it() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let f = Formats {
            custom: true,
            order: DateOrder::Dmy,
            clock24: true,
            week_start: 1,
        };
        assert_eq!(when_on(at("2026-11-30 10:42"), today, f), "Today 10:42");
        assert_eq!(when_on(at("2026-11-29 18:05"), today, f), "Yesterday 18:05");
        assert_eq!(when_on(at("2026-03-02 09:00"), today, f), "2 March");
        assert_eq!(when_on(at("2025-03-02 09:00"), today, f), "2 March 2025");
        let us = Formats {
            order: DateOrder::Mdy,
            clock24: false,
            ..f
        };
        assert_eq!(when_on(at("2026-03-02 09:00"), today, us), "March 2");
        assert!(when_on(at("2026-11-30 21:41"), today, us).starts_with("Today 9:41"));
    }
}

#[cfg(test)]
mod tab_tests {
    use super::Tab;

    /// The bottom bar's pages: Downloads first, where the app opens (as the desktop opens on its
    /// list), Home beside it, and every page named the way `/show phone-tab:…` (tests,
    /// screenshots) names it.
    #[test]
    fn the_bottom_bars_pages() {
        assert_eq!(Tab::ALL[0], Tab::Downloads);
        assert_eq!(Tab::ALL[1], Tab::Home);
        assert_eq!(Tab::default(), Tab::Downloads);
        assert_eq!(Tab::ALL.len(), 5);
        for (tab, name) in [
            (Tab::Home, "home"),
            (Tab::Downloads, "downloads"),
            (Tab::Browser, "browser"),
            (Tab::Queues, "queues"),
            (Tab::Settings, "settings"),
        ] {
            assert_eq!(Tab::named(name), Some(tab));
        }
        assert_eq!(Tab::named("nope"), None);
    }
}

#[cfg(test)]
mod icon_tests {
    use super::Ico;

    /// Each icon's place: the match names every icon, so a new one doesn't build until it has
    /// one, and then the test fails until `Ico::ALL` (their review page) lists it.
    fn place(i: Ico) -> usize {
        match i {
            Ico::Search => 0,
            Ico::More => 1,
            Ico::Pause => 2,
            Ico::Play => 3,
            Ico::Folder => 4,
            Ico::Download => 5,
            Ico::Globe => 6,
            Ico::Queues => 7,
            Ico::Sliders => 8,
            Ico::Plus => 9,
            Ico::Close => 10,
            Ico::Back => 11,
            Ico::Chevron => 12,
            Ico::SelectAll => 13,
            Ico::Copy => 14,
            Ico::File => 15,
            Ico::Pencil => 16,
            Ico::Check => 17,
            Ico::Link => 18,
            Ico::Clock => 19,
            Ico::Speed => 20,
            Ico::Magnet => 21,
            Ico::Palette => 22,
            Ico::Language => 23,
            Ico::Info => 24,
            Ico::Shield => 25,
            Ico::Gear => 26,
            Ico::Bell => 27,
            Ico::Minus => 28,
            Ico::Retry => 29,
            Ico::Error => 30,
            Ico::Share => 31,
            Ico::Trash => 32,
            Ico::Sort => 33,
            Ico::Home => 34,
        }
    }

    #[test]
    fn the_review_page_has_every_icon_once() {
        let mut seen: Vec<usize> = Ico::ALL.iter().map(|i| place(*i)).collect();
        seen.sort_unstable();
        assert_eq!(seen, (0..35).collect::<Vec<_>>());
    }
}

#[cfg(test)]
mod page_stack_tests {
    use super::*;

    fn app() -> TestApp {
        let loaded = store::Loaded {
            next_id: 1,
            items: Vec::new(),
            columns: None,
            settings: Settings::default(),
            queues: Vec::new(),
        };
        TestApp::new(TestRuntime::idle(), loaded, crate::Start::Shown)
    }

    const FULL: egui::Rect = egui::Rect {
        min: egui::Pos2::ZERO,
        max: egui::pos2(400.0, 800.0),
    };

    /// One pass of the stack as the phone's window draws it once its top page has come in: the
    /// top page, then the one going back over it.
    fn pass(ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(FULL),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            app.phone_page(ui, FULL);
            app.phone_leaving_page(ui, FULL);
        });
        out.textures_delta.clear();
    }

    fn press(at: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Get started closes the Welcome page from inside its own drawing. The page is in place for
    /// that pass, so it goes out from the next one: drawn again on its going layer in the same
    /// pass, its rows were on two layers at once, which egui refuses (debug builds stopped on
    /// "Widget Id phone-welcome-row changed layer_id during the frame", #2736). Tests are debug
    /// builds: this one stopped there before the fix.
    #[test]
    fn a_page_closed_by_its_own_tap_goes_out_from_the_next_pass() {
        let ctx = egui::Context::default();
        let mut app = app();
        app.phone_open(PhonePage::System(Box::new(
            super::super::phonesystem::SystemPage::Welcome,
        )));
        // Get started: 24 from the sides, its bottom 24 above the window's.
        let at = egui::pos2(200.0, FULL.max.y - 16.0 - 28.0);
        pass(&ctx, &mut app, vec![]);
        pass(
            &ctx,
            &mut app,
            vec![egui::Event::PointerMoved(at), press(at, true)],
        );
        pass(&ctx, &mut app, vec![press(at, false)]);
        assert!(
            app.phone_pages.is_empty(),
            "Get started didn't close the Welcome page"
        );
        assert!(app.phone_leaving.is_some(), "the page doesn't go out");
        // It goes out in the passes after, over what is under it.
        for _ in 0..3 {
            pass(&ctx, &mut app, vec![]);
        }
    }
}
