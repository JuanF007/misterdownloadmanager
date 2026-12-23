//! Windows dark-dialog controls, painted to IDM 6.42's measured pixels
//! (notes/ui-spec/dialogs.md "Dark dialog control styles"). Coordinates are client pixels;
//! "baseline" is the last pixel row of cap glyphs, as in the spec.

use egui::{
    Color32, FontFamily, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    pos2, vec2,
};
use unicode_segmentation::UnicodeSegmentation;

// Every colour comes from the active theme (crate::palette, #45): these names are its roles.
crate::theme::themed! {
    /// Dialog background (light: light-dialogs.md).
    pub BG => window;
    pub TEXT => text;
    /// A group box's frame (it was #dcdcdc in dark too: brighter than the separators in it).
    pub GROUP_LINE => group_line;
    /// A list's column headers (the main list's): every list and table has the same (they had
    /// four: none, #f3f3f3, white).
    pub LIST_HEADER => header;
    /// Disabled text, the one grey of every control and label (there were five).
    pub TEXT_DISABLED => text_disabled;
    /// A greyed text box's text.
    pub EDIT_TEXT_DISABLED => text_disabled;
    /// A selection's fill (rows, a chosen day, selected text): Windows' accent by default.
    pub SELECTION => selection;
    /// Text on the selection.
    pub SELECTION_TEXT => selection_text;
}

/// Tahoma −11 ("MS Shell Dlg 2", 8 pt): every dialog body text.
pub fn tahoma() -> FontId {
    FontId::new(
        crate::theme::font_size(crate::theme::metrics().font_dialog),
        FontFamily::Name("tahoma".into()),
    )
}

/// Tahoma Bold −13: the Options pages' header titles.
pub fn tahoma_bold() -> FontId {
    FontId::new(
        crate::theme::font_size(crate::theme::metrics().font_dialog_bold),
        FontFamily::Name("tahoma-bold".into()),
    )
}

/// Tahoma Bold −16: a window's headline (the browser extension's, the helpers').
pub fn tahoma_title() -> FontId {
    FontId::new(
        crate::theme::font_size(crate::theme::metrics().font_title),
        FontFamily::Name("tahoma-bold".into()),
    )
}

/// Tahoma (IDM's dialogs), Tahoma Bold and Arial Bold from Windows' fonts folder. A family
/// whose file isn't there (macOS, Linux) is the interface font's, so drawing with it never fails.
pub fn install_fonts(defs: &mut egui::FontDefinitions, font_dir: Option<&std::path::Path>) {
    let ui = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (family, file) in [
        ("tahoma", "tahoma.ttf"),
        ("tahoma-bold", "tahomabd.ttf"),
        ("arial-bold", "arialbd.ttf"),
    ] {
        let fonts = match font_dir.and_then(|d| crate::theme::fonts_folder_font(&d.join(file))) {
            Some(data) => {
                defs.font_data
                    .insert(family.into(), std::sync::Arc::new(data));
                vec![family.to_owned()]
            }
            _ => ui.clone(),
        };
        defs.families.insert(FontFamily::Name(family.into()), fonts);
    }
}

// ---- right to left (D-019) -----------------------------------------------------------------
//
// Every window is laid out to IDM's English pixels. In a right-to-left interface (Arabic,
// Persian, Hebrew, Urdu, Uyghur) each window's client area is a mirrored *surface*: what is made
// for it is made at its mirrored place, so it is drawn and hit-tested there.
//
// - `r` and the rect helpers (`rect`) give a rect where it is on screen: `x → L + R − x − w`.
//   Everything that takes a `Rect` takes such a rect, and puts its insides by their leading
//   (start) and trailing (end) edges (`lead`, `trail`, `fwd`).
// - Text helpers take an English pen x: the *start* of the text. In RTL the text box is placed
//   with its start at the mirrored edge — right-aligned there; a right-aligned text
//   (`text_right`) ends left-aligned; a centred one stays centred. Text itself is never
//   mirrored, and is laid out in the interface's direction (`direction_of`), so a mixed line reads
//   in order; data goes in as isolates (`i18n::ltr`, `i18n::isolate`). Text with only
//   left-to-right letters (a site's English error, an address shown alone) is laid out left to
//   right, still placed at the start (#2731); a wrapped paragraph's lines keep its direction
//   and its isolates (`i18n::lines_of_paragraph`).
// - Points given to widgets (a check box's glyph) are English points.
// - The pixel painters (`fill`, `px`, `solid`) paint where they are told; `fill_l` takes English
//   pixels.

thread_local! {
    /// The surfaces being laid out (left and right edge of each), innermost last; only in a
    /// right-to-left interface.
    static SURFACES: std::cell::RefCell<Vec<(f32, f32)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A surface laid out while this lives: a window's client area from `left` to `right`, mirrored
/// in a right-to-left interface (see above). A left-to-right one needs nothing.
#[must_use]
pub struct Surface(());

impl Surface {
    pub fn enter(left: f32, right: f32) -> Self {
        Self::enter_if(crate::i18n::rtl(), left, right)
    }

    /// [`Surface::enter`] with the direction given (tests; a surface that is never mirrored).
    pub fn enter_if(rtl: bool, left: f32, right: f32) -> Self {
        SURFACES.with(|s| {
            s.borrow_mut().push(if rtl {
                (left, right)
            } else {
                (f32::NAN, f32::NAN)
            })
        });
        Self(())
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        SURFACES.with(|s| s.borrow_mut().pop());
    }
}

/// The mirrored surface being laid out: its left + right edge.
fn axis() -> Option<f32> {
    SURFACES.with(|s| {
        s.borrow()
            .last()
            .filter(|(l, _)| !l.is_nan())
            .map(|(l, r)| l + r)
    })
}

/// Is the surface being laid out mirrored (a right-to-left interface)?
pub fn rtl() -> bool {
    axis().is_some()
}

/// The screen x of an English edge x (a rect's side, a text's pen).
pub fn mx(x: f32) -> f32 {
    axis().map_or(x, |a| a - x)
}

/// The screen column of an English pixel column (inclusive pixel coordinates).
pub fn mcol(x: f32) -> f32 {
    axis().map_or(x, |a| a - 1.0 - x)
}

/// The screen rect of an English rect.
pub fn rect(rc: Rect) -> Rect {
    match axis() {
        Some(a) => Rect::from_min_max(pos2(a - rc.max.x, rc.min.y), pos2(a - rc.min.x, rc.max.y)),
        None => rc,
    }
}

/// The screen point of an English point that starts something `w` wide (its top-left in English
/// is its top-right in RTL): the top-left of the screen rect.
pub fn at(p: Pos2, w: f32) -> Pos2 {
    rect(Rect::from_min_size(p, vec2(w, 0.0))).min
}

/// Where a popup anchored to a control opens: under its leading edge (its bottom-left, the
/// bottom-right in RTL, where a popup's top-right is its anchor).
pub fn lead_bottom(rc: Rect) -> Pos2 {
    if rtl() {
        rc.right_bottom()
    } else {
        rc.left_bottom()
    }
}

/// A screen rect's leading (start) edge: left, or right in RTL.
pub fn lead(rc: Rect) -> f32 {
    if rtl() { rc.right() } else { rc.left() }
}

/// The reading direction along x: +1, or −1 in RTL.
pub fn fwd() -> f32 {
    if rtl() { -1.0 } else { 1.0 }
}

/// `caption` as it fits from its English pen `x` to the far edge of what the painter may draw on
/// (the window, or the box it sits in), keeping a 6 px margin, and ending 5 px before English x
/// `until` (a control after the caption): whole, or cut with "..." (true).
fn fit_caption_until(p: &Painter, x: f32, caption: &str, until: Option<f32>) -> (String, bool) {
    let clip = p.clip_rect();
    // The far edge in English coordinates: the screen's left edge when mirrored.
    let edge = if rtl() { mx(clip.left()) } else { clip.right() };
    let end = until.map_or(edge - 6.0, |u| (u - 5.0).min(edge - 6.0));
    let room = end - x;
    if text_width(p, caption) <= room {
        (caption.to_owned(), false)
    } else {
        (ellipsize(p, &tahoma(), caption, room.max(0.0)), true)
    }
}

/// A widget's id: `key` within its window. Ids are made from a widget's label and place, so the
/// viewport is part of them: two windows with the same widget in the same place (two progress
/// windows' Pause buttons) must not share one.
fn widget_id(ui: &Ui, key: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
    egui::Id::unique((ui.ctx().viewport_id(), key))
}

/// Pixel rect from spec numbers (x, y, w, h) relative to `origin`, where it is on screen.
pub fn r(origin: Pos2, x: f32, y: f32, w: f32, h: f32) -> Rect {
    rect(Rect::from_min_size(origin + vec2(x, y), vec2(w, h)))
}

/// The paragraph direction `s` is laid out in ([`crate::i18n::reads_rtl`]).
pub fn direction_of(s: &str) -> egui::epaint::text::TextDirection {
    use egui::epaint::text::TextDirection;
    if crate::i18n::reads_rtl(s) {
        TextDirection::RightToLeft
    } else {
        TextDirection::LeftToRight
    }
}

/// `s` laid out on one line in its direction ([`direction_of`]).
pub fn galley(p: &Painter, font: FontId, s: &str, color: Color32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(s.to_owned(), font, color, f32::INFINITY);
    job.direction = direction_of(s);
    p.layout_job(job)
}

/// The banner atop a first-start window (the browser extension's offer, the video helpers):
/// MDM's logo at the start side, a bold headline, and a muted subline that wraps. 84 px tall, and
/// taller by what a long translation's extra lines need: that extra is returned, for the window
/// to add to its height and to move what is below the banner down by (it is known from the frame
/// before: [`crate::dialogs::grow_extra`] under `key`).
#[allow(clippy::too_many_arguments)]
pub fn banner(
    ui: &Ui,
    p: &Painter,
    o: Pos2,
    w: f32,
    key: &str,
    headline: &str,
    subline: &str,
) -> f32 {
    const PLANNED: f32 = 84.0;
    let extra = crate::dialogs::grow_extra(ui.ctx(), key);
    let h = PLANNED + extra;
    // `r` gives the rect where it is on screen (mirrored in RTL): the logo at the start side.
    p.rect_filled(r(o, 0.0, 0.0, w, h), 0.0, FIELD());
    fill_l(p, o.x, o.y + h, o.x + w - 1.0, o.y + h, FIELD_EDGE());
    crate::logo::paint(ui, r(o, 18.0, 18.0, 48.0, 48.0));
    // The headline on one line: cut with "..." at the far edge (a long translation), whole on
    // hover.
    let bold = tahoma_title();
    let shown = ellipsize(p, &bold, headline, w - 18.0 - 80.0);
    let drawn = text_font(p, bold, o.x + 80.0, o.y + 36.0, &shown, TEXT());
    // The banner's words reach a screen reader too: they were only painted before (#1407).
    readable(ui, drawn, (key, "headline"), headline);
    if shown != headline {
        full_on_hover(ui, drawn, (key, "headline"), headline);
    }
    let lines = readable_paragraph(
        ui,
        p,
        o.x + 80.0,
        o.y + 57.0,
        subline,
        MUTED(),
        o.x + w - 18.0,
        14.0,
        (key, "subline"),
    );
    // As planned, two lines: the second one's baseline at 71, then 13 px of descent and margin.
    let need = 57.0 + 14.0 * (lines.max(2) as f32 - 1.0) + 13.0;
    crate::dialogs::grow_px(ui.ctx(), key, need - PLANNED);
    extra
}

/// How tall [`steps`] is.
pub const STEPS_H: f32 = 36.0;

/// The steps of a window that goes through them one after the other (the first start's setup,
/// setup.rs), on one line from English `y` under origin `o`, `w` wide: each step's number in a
/// circle and its name, joined by lines. The steps done are the accent's circle with a tick, the
/// current one the accent's circle with its number and its name in bold, the ones to come an
/// outline in the muted colour: the accent button's colours (one blue, Windows 11's stepper, in
/// both modes; a theme's own accent button where it has one, its text readable on it). A screen reader
/// reads "Step 2 of 3: …" (`step_of`: that sentence, translated by the caller).
#[allow(clippy::too_many_arguments)]
pub fn steps(
    ui: &Ui,
    p: &Painter,
    o: Pos2,
    w: f32,
    y: f32,
    names: &[&str],
    current: usize,
    step_of: &str,
) {
    const D: f32 = 20.0;
    const GAP: f32 = 6.0;
    const MARGIN: f32 = 18.0;
    let c = crate::theme::colors();
    let n = names.len();
    if n == 0 {
        return;
    }
    let font = |k: usize| {
        if k == current {
            tahoma_bold()
        } else {
            tahoma()
        }
    };
    // The names whole when they fit with a line of at least 16 px between steps; else each cut to
    // its share.
    let links = (n - 1) as f32;
    let room = w - 2.0 * MARGIN - n as f32 * (D + GAP) - links * 16.0;
    let widths: Vec<f32> = (0..n)
        .map(|k| text_width_font(p, font(k), names[k]))
        .collect();
    let total: f32 = widths.iter().sum();
    let shown: Vec<String> = (0..n)
        .map(|k| {
            if total <= room {
                names[k].to_owned()
            } else {
                ellipsize(p, &font(k), names[k], (room / n as f32).max(24.0))
            }
        })
        .collect();
    let shown_w: Vec<f32> = (0..n)
        .map(|k| text_width_font(p, font(k), &shown[k]))
        .collect();
    let used: f32 = shown_w.iter().map(|t| D + GAP + t).sum();
    let link = if n > 1 {
        ((w - 2.0 * MARGIN - used) / links).max(16.0)
    } else {
        0.0
    };
    let cy = y + STEPS_H / 2.0;
    let mut x = MARGIN;
    for k in 0..n {
        let circle = rect(Rect::from_min_size(
            pos2(o.x + x, o.y + cy - D / 2.0),
            vec2(D, D),
        ));
        if k <= current {
            p.circle_filled(circle.center(), D / 2.0, c.button_accent);
        } else {
            p.circle_stroke(
                circle.center(),
                D / 2.0 - 0.5,
                egui::Stroke::new(1.0, c.muted),
            );
        }
        if k < current {
            // A tick, drawn: the same in every font.
            let m = circle.center();
            let tick = [
                pos2(m.x - 4.5, m.y + 0.5),
                pos2(m.x - 1.5, m.y + 3.5),
                pos2(m.x + 4.5, m.y - 3.0),
            ];
            p.line(tick.to_vec(), egui::Stroke::new(1.6, c.button_accent_text));
        } else {
            let number = crate::i18n::integer(k as u64 + 1);
            let color = if k == current {
                c.button_accent_text
            } else {
                c.muted
            };
            let g = galley(p, tahoma_bold(), &number, color);
            let at = circle.center() - g.size() / 2.0;
            p.galley(pos2(at.x.round(), at.y.round()), g, color);
        }
        x += D + GAP;
        let color = if k <= current { TEXT() } else { MUTED() };
        let drawn = text_font(p, font(k), o.x + x, o.y + cy + 4.0, &shown[k], color);
        if shown[k] != names[k] {
            full_on_hover(ui, drawn, ("steps", k), names[k]);
        }
        x += shown_w[k];
        if k + 1 < n {
            let line = if k < current {
                c.button_accent
            } else {
                c.list_frame
            };
            let (x0, x1) = (o.x + x + 8.0, o.x + x + link - 8.0);
            if x1 > x0 {
                let rc = rect(Rect::from_min_max(
                    pos2(x0, o.y + cy),
                    pos2(x1, o.y + cy + 1.0),
                ));
                p.rect_filled(rc, 0.0, line);
            }
            x += link;
        }
    }
    readable(ui, r(o, 0.0, y, w, STEPS_H), "steps", step_of);
}

/// A separator dot between two parts of a line ("Germany · about 35 ms"), at English `x`: a
/// round 3 px dot on the middle of the lowercase letters. The font's "·" is a thin tick sitting
/// high at small sizes, which reads as an apostrophe. Its rect on screen.
pub fn separator_dot(p: &Painter, x: f32, baseline: f32, color: Color32) -> Rect {
    let rc = rect(Rect::from_center_size(
        pos2(x + 1.5, baseline - 2.5),
        vec2(3.0, 3.0),
    ));
    p.circle_filled(rc.center(), 1.5, color);
    rc
}

/// Draw `s` with its pen (its start) at English `x` and its baseline (last cap row) at
/// `baseline`. Returns the text's advance rect on screen.
pub fn text(p: &Painter, x: f32, baseline: f32, s: &str, color: Color32) -> Rect {
    let drawn = text_font(p, tahoma(), x, baseline, s, color);
    note_caption(p, s, drawn);
    drawn
}

/// The caption painted last in this window (text, where, which pass): the next text box or
/// drop-down beside or under it takes it as its name for screen readers ([`caption_for`]).
fn caption_key(ctx: &egui::Context) -> egui::Id {
    egui::Id::unique(("last-caption", ctx.viewport_id()))
}

fn note_caption(p: &Painter, s: &str, drawn: Rect) {
    let s = s.trim();
    if s.is_empty() || s.chars().count() > 140 {
        return;
    }
    let ctx = p.ctx();
    // The key first: asking the context inside its lock deadlocks.
    let (key, pass) = (caption_key(ctx), ctx.cumulative_pass_nr());
    ctx.data_mut(|d| d.insert_temp(key, (s.to_owned(), drawn, pass)));
}

/// The caption that names `control` (screen rect): painted this pass just before it, at its
/// leading side on the same row or right above it. Taken once.
fn caption_for(ctx: &egui::Context, control: Rect) -> Option<String> {
    caption_at(ctx, control, true)
}

/// [`caption_for`], from the same row only when not `above`: a value's caption ("Type:" before
/// it), never the line of text that happens to be over it.
fn caption_at(ctx: &egui::Context, control: Rect, above: bool) -> Option<String> {
    let key = caption_key(ctx);
    let (s, at, pass) = ctx.data(|d| d.get_temp::<(String, Rect, u64)>(key))?;
    if pass != ctx.cumulative_pass_nr() {
        return None;
    }
    // In English (a right-to-left window has its captions at the right).
    let (c, b) = (rect(control), rect(at));
    let same_row = b.right() <= c.left() + 4.0 && b.bottom() > c.top() && b.top() < c.bottom();
    let over = above
        && b.bottom() <= c.top() + 3.0
        && b.bottom() >= c.top() - 24.0
        && b.left() < c.right();
    if !(same_row || over) {
        return None;
    }
    ctx.data_mut(|d| d.remove::<(String, Rect, u64)>(key));
    Some(s.trim_end_matches(':').trim().replace('&', ""))
}

/// A control's name for screen readers, when its visible text isn't one ("+", "...", a label
/// another control shares like "Edit..."): a reader says `name` instead.
pub fn name(resp: &Response, name: &str) {
    resp.ctx
        .accesskit_node_builder(resp.id, |node| node.set_label(name.to_owned()));
}

/// A control's place among its siblings ("tab 3 of 12"): AccessKit counts from 0.
pub fn position_in_set(resp: &Response, i: usize, n: usize) {
    resp.ctx.accesskit_node_builder(resp.id, |node| {
        node.set_position_in_set(i);
        node.set_size_of_set(n);
    });
}

/// A text box's or drop-down's name for screen readers, from its caption ([`caption_for`]).
fn name_from_caption(resp: &Response) {
    if let Some(name) = caption_for(&resp.ctx, resp.rect) {
        resp.ctx
            .accesskit_node_builder(resp.id, |node| node.set_label(name));
    }
}

/// Segoe UI −12: menu bar, toolbar labels; Tahoma where the theme's menus take it (Luna:
/// `[controls] ui-font = "tahoma"`).
pub fn segoe() -> FontId {
    let size = crate::theme::font_size(crate::theme::metrics().font_ui);
    match crate::theme::current().controls.ui_font {
        crate::palette::UiFont::System => FontId::proportional(size),
        crate::palette::UiFont::Tahoma => FontId::new(size, FontFamily::Name("tahoma".into())),
    }
}

/// The computer's own interface font (Segoe UI on Windows), whatever View → Font chose: the
/// "System font" menu item is drawn in it, so it stays readable when a chosen file isn't
/// (#1489).
pub fn system_font() -> FontId {
    FontId::new(
        crate::theme::font_size(crate::theme::metrics().font_ui),
        FontFamily::Name("system-ui".into()),
    )
}

/// Arial Bold −13: the Categories close "x".
pub fn arial_bold() -> FontId {
    FontId::new(
        crate::theme::font_size(crate::theme::metrics().font_ui_bold),
        FontFamily::Name("arial-bold".into()),
    )
}

/// Like [`text`] in any font.
pub fn text_font(
    p: &Painter,
    font: FontId,
    x: f32,
    baseline: f32,
    s: &str,
    color: Color32,
) -> Rect {
    let g = galley(p, font, s, color);
    // The text's box in English, then on screen (its start at the mirrored edge in RTL).
    let left = rect(Rect::from_min_size(
        pos2(x.round(), 0.0),
        vec2(g.size().x, 0.0),
    ))
    .left();
    paint_galley(p, left, baseline, g, color)
}

/// Like [`text_font`] with its start at screen x `start` (a widget's inside, measured from its
/// leading edge): the text runs right from it, or left in RTL.
pub fn text_start(
    p: &Painter,
    font: FontId,
    start: f32,
    baseline: f32,
    s: &str,
    color: Color32,
) -> Rect {
    let g = galley(p, font, s, color);
    let left = if rtl() { start - g.size().x } else { start };
    paint_galley(p, left.round(), baseline, g, color)
}

/// Like [`text_font`] with its left at screen x `left` (text centred in a screen rect).
pub fn text_at(
    p: &Painter,
    font: FontId,
    left: f32,
    baseline: f32,
    s: &str,
    color: Color32,
) -> Rect {
    paint_galley(p, left, baseline, galley(p, font, s, color), color)
}

/// Paint `g` with its left at screen x `left` and its baseline (last cap row) at `baseline`.
fn paint_galley(
    p: &Painter,
    left: f32,
    baseline: f32,
    g: std::sync::Arc<egui::Galley>,
    color: Color32,
) -> Rect {
    let asc = g
        .rows
        .first()
        .map(|r| r.pos.y + r.row.glyphs.first().map_or(0.0, |g| g.pos.y))
        .unwrap_or(0.0);
    // The baseline line sits under the last cap row.
    let top = (baseline + 1.0 - asc).round();
    let size = g.size();
    let left = left.round();
    let drawn = Rect::from_min_size(pos2(left, top), size);
    fit_audit(p, drawn, g.text());
    p.galley(pos2(left, top), g, color);
    drawn
}

/// `MDM_FIT_AUDIT=<file>` (a check for translations, beyond IDM): every distinct text drawn past
/// the edge of what its painter may show (the window, a box), and every two texts drawn over each
/// other in one window, are appended to the file, so a run through the windows in each language
/// lists what doesn't fit. Off otherwise (one env lookup).
fn fit_audit(p: &Painter, drawn: Rect, text: &str) {
    use std::collections::{HashMap, HashSet};
    use std::io::Write;
    use std::sync::{Mutex, OnceLock};
    /// What one window (viewport) has drawn in its current pass: (layer, visible rect, text).
    type Pass = (u64, Vec<(egui::LayerId, Rect, String)>);
    /// The audit file, the lines already in it, and each window's texts this pass.
    type Audit = Mutex<(
        std::fs::File,
        HashSet<String>,
        HashMap<egui::ViewportId, Pass>,
    )>;
    static AUDIT: OnceLock<Option<Audit>> = OnceLock::new();
    let Some(audit) = AUDIT.get_or_init(|| {
        let path = std::env::var_os("MDM_FIT_AUDIT")?;
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .ok()?;
        Some(Mutex::new((file, Default::default(), Default::default())))
    }) else {
        return;
    };
    let mut audit = audit.lock().unwrap();
    let (file, seen, passes) = &mut *audit;
    let lang = crate::i18n::code();
    let clip = p.clip_rect();
    if (drawn.left() < clip.left() - 1.0 || drawn.right() > clip.right() + 1.0)
        && seen.insert(text.to_owned())
    {
        let _ = writeln!(
            file,
            "{}\t{:.0}..{:.0} in {:.0}..{:.0}\t{}", // not translated: a check's log line
            lang,
            drawn.left(),
            drawn.right(),
            clip.left(),
            clip.right(),
            text.replace('\n', " / ")
        );
    }
    // Over another text: what shows of each (inside its clip) crosses by more than 2 px across
    // and half a row down (rows a line apart may cross by their padding). The same text twice
    // (an embossed disabled label) is one text.
    let ctx = p.ctx();
    let viewport = ctx.viewport_id();
    let pass_nr = ctx.cumulative_pass_nr_for(viewport);
    let pass = passes.entry(viewport).or_insert((pass_nr, Vec::new()));
    if pass.0 != pass_nr {
        *pass = (pass_nr, Vec::new());
    }
    let shown = drawn.intersect(clip);
    if shown.width() <= 0.0 || shown.height() <= 0.0 {
        return;
    }
    for (layer, other, other_text) in &pass.1 {
        let both = shown.intersect(*other);
        if *layer == p.layer_id()
            && other_text != text
            && both.width() > 2.0
            && both.height() > 0.5 * shown.height().min(other.height())
        {
            let line = format!(
                "{lang}\toverlap\t{} | {}", // not translated: a check's log line
                other_text.replace('\n', " / "),
                text.replace('\n', " / ")
            );
            if seen.insert(line.clone()) {
                let _ = writeln!(file, "{line}");
            }
        }
    }
    pass.1.push((p.layer_id(), shown, text.to_owned()));
}

/// The screen x range of the `n`-th character of `s` drawn in `drawn` (a mnemonic's underline):
/// by the width of what comes before it in a left-to-right interface (as Windows does), by the
/// glyph itself in RTL, where the letters before it are to its right.
pub fn char_span(p: &Painter, font: &FontId, s: &str, n: usize, drawn: Rect) -> (f32, f32) {
    let before: String = s.chars().take(n).collect();
    let ch: String = s.chars().skip(n).take(1).collect();
    let cw = text_width_font(p, font.clone(), &ch);
    if !crate::i18n::rtl() {
        let x0 = drawn.left() + text_width_font(p, font.clone(), &before);
        return (x0, x0 + cw - 1.0);
    }
    // The glyph itself, in the form it takes in the word (a joined Arabic letter is narrower
    // than alone); the row keeps its glyphs in reading order.
    let g = galley(p, font.clone(), s, TEXT());
    let c = ch.chars().next();
    let glyph = g.rows.first().and_then(|r| {
        let k = before.chars().filter(|b| Some(*b) == c).count();
        r.row.glyphs.iter().filter(|gl| Some(gl.chr) == c).nth(k)
    });
    match glyph {
        Some(gl) => {
            let x0 = drawn.left() + gl.pos.x;
            (x0, x0 + gl.advance_width.round().max(1.0) - 1.0)
        }
        None => (drawn.left(), drawn.left() + cw - 1.0),
    }
}

pub fn text_width(p: &Painter, s: &str) -> f32 {
    text_width_font(p, tahoma(), s)
}

pub fn text_width_font(p: &Painter, font: FontId, s: &str) -> f32 {
    p.layout_no_wrap(s.to_owned(), font, TEXT()).size().x
}

/// Where the fields of a column of labelled rows start (offset from the dialog's left), for
/// labels drawn at `label_x`: `field_x` as laid out for English, or further right when a
/// translated label is longer, so no label runs under its field. Every row shares it.
pub fn label_column(p: &Painter, label_x: f32, labels: &[&str], field_x: f32) -> f32 {
    let widest = labels
        .iter()
        .map(|l| text_width(p, l))
        .fold(0.0_f32, f32::max);
    field_x.max((label_x + widest + 6.0).ceil())
}

/// `s` cut with "..." (three periods, as Windows' DT_END_ELLIPSIS) to fit `max` px.
pub fn ellipsize(p: &Painter, font: &FontId, s: &str, max: f32) -> String {
    if text_width_font(p, font.clone(), s) <= max {
        return s.to_owned();
    }
    let chars: Vec<char> = s.chars().collect();
    let cut = |n: usize| chars[..n].iter().collect::<String>() + "...";
    // The longest prefix that fits, by binary search (widths grow with the prefix).
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if text_width_font(p, font.clone(), &cut(mid)) <= max {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    cut(lo)
}

/// `s` cut with "..." in the middle to fit `max` px (Windows' DT_PATH_ELLIPSIS): for a path or
/// an address, whose start (the folder) and end (the file's name) both matter. The end keeps
/// three parts in five of what fits.
pub fn ellipsize_middle(p: &Painter, font: &FontId, s: &str, max: f32) -> String {
    if text_width_font(p, font.clone(), s) <= max {
        return s.to_owned();
    }
    let chars: Vec<char> = s.chars().collect();
    let cut = |n: usize| {
        let head = n * 2 / 5;
        let tail = n - head;
        chars[..head].iter().collect::<String>()
            + "..."
            + &chars[chars.len() - tail..].iter().collect::<String>()
    };
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if text_width_font(p, font.clone(), &cut(mid)) <= max {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    cut(lo)
}

/// [`text`] on one line that never runs past `right`: cut with "..." when too long, line breaks
/// shown as spaces. Returns the drawn rect and whether the text was cut (then show it whole with
/// [`full_on_hover`]).
pub fn text_fit(
    p: &Painter,
    x: f32,
    baseline: f32,
    s: &str,
    color: Color32,
    right: f32,
) -> (Rect, bool) {
    // A one-line label, though the text may come from elsewhere (a site's title, an error): a
    // line break is a space here, not another row drawn down over the window. Cut means the
    // whole original, line breaks and all, is shown on hover.
    let flat;
    let line = if s.contains(['\n', '\r']) {
        flat = s.replace("\r\n", " ").replace(['\n', '\r'], " ");
        flat.as_str()
    } else {
        s
    };
    let shown = ellipsize(p, &tahoma(), line, (right - x).max(0.0));
    let cut = shown != s;
    (text(p, x, baseline, &shown, color), cut)
}

/// [`text`] that never runs past the window's far edge: cut with "..." and shown whole on hover.
pub fn text_in_window(
    ui: &Ui,
    p: &Painter,
    x: f32,
    baseline: f32,
    s: &str,
    color: Color32,
) -> Rect {
    let (rc, cut) = text_fit(p, x, baseline, s, color, window_edges(p).1);
    if cut {
        full_on_hover(ui, rc, ("in-window", s), s);
    }
    rc
}

/// A label that leads into a control whose box starts at English `before`: at its pen `x` (IDM's
/// place) when it fits, else ending 5 px before the box and starting earlier, down to `min_x`;
/// cut with "..." only past that. Returns the drawn rect and whether it was cut.
pub fn label_into(
    p: &Painter,
    x: f32,
    baseline: f32,
    s: &str,
    color: Color32,
    before: f32,
    min_x: f32,
) -> (Rect, bool) {
    let end = before - 5.0;
    let w = text_width(p, s);
    if x + w <= end {
        return (text(p, x, baseline, s, color), false);
    }
    let start = (end - w).max(min_x);
    text_fit(p, start, baseline, s, color, end)
}

/// `s` with its single line breaks joined (a space, or nothing between letters of scripts
/// written without spaces: Chinese, Japanese, Thai…), blank lines kept as paragraph breaks.
fn reflow(s: &str) -> String {
    let spaceless = |c: char| {
        matches!(c as u32,
            0x0E00..=0x0EFF   // Thai, Lao
            | 0x1780..=0x17FF // Khmer
            | 0x3040..=0x30FF // Hiragana, Katakana
            | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF // Han
            | 0x3000..=0x303F | 0xFF00..=0xFFEF) // CJK punctuation, full-width forms
    };
    s.split("\n\n")
        .map(|para| {
            let mut out = String::new();
            for (k, line) in para.split('\n').enumerate() {
                let line = line.trim();
                if k > 0 && !out.is_empty() && !line.is_empty() {
                    let before = out.chars().last().is_some_and(spaceless);
                    let after = line.chars().next().is_some_and(spaceless);
                    if !(before && after) {
                        out.push(' ');
                    }
                }
                out.push_str(line);
            }
            out
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[cfg(test)]
mod reflow_tests {
    #[test]
    fn hard_breaks_flow_again() {
        assert_eq!(
            super::reflow("one two\nthree\n\nnew"),
            "one two three\n\nnew"
        );
        assert_eq!(super::reflow("日本語の\n文章"), "日本語の文章");
    }
}

/// Chinese and Japanese (Han, kana, their punctuation and full-width forms): broken between any
/// two characters.
fn cjk(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30FF
        | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF
        | 0x3000..=0x303F | 0xFF00..=0xFFEF)
}

/// Closing punctuation that a line broken between characters must not start with.
fn no_line_start(c: char) -> bool {
    "、。，．・：；？！ー）」』】〕｝〉》々ゝゞぁぃぅぇぉっゃゅょァィゥェォッャュョ,.:;?!)]}%"
        .contains(c)
}

/// A Windows 11 progress bar in `rc` (a few pixels tall): a thin track and the accent filled to
/// `fraction`; while the total is unknown (`None`) a segment runs along it (`time`: seconds,
/// for its place).
pub fn progress_bar(p: &Painter, rc: Rect, fraction: Option<f32>, time: f64) {
    let c = crate::theme::colors();
    // The era themes: XP's blocks, the glossy bars of Windows 7 and Mac OS X.
    let (from, to) = match fraction {
        Some(f) => (0.0, f.clamp(0.0, 1.0)),
        None => {
            let t = (time * 0.6).fract() as f32;
            ((t * 1.4 - 0.4).max(0.0), (t * 1.4).min(1.0))
        }
    };
    if era_bar(p, rect(rc), from, to, c.progress_bar, rtl()) {
        return;
    }
    // Windows 8: a bordered bar, filled.
    if crate::theme::current().controls.progress == crate::palette::ProgressLook::Bar {
        let border = crate::theme::metrics().border;
        p.rect_filled(rect(rc), 0.0, c.meter_track);
        let inner = rc.shrink(border);
        if to > from {
            let w = inner.width();
            p.rect_filled(
                rect(Rect::from_min_max(
                    pos2(inner.left() + from * w, inner.top()),
                    pos2(inner.left() + to * w, inner.bottom()),
                )),
                0.0,
                c.progress_bar,
            );
        }
        p.rect_stroke(
            rect(rc),
            0.0,
            Stroke::new(border, c.meter_edge),
            StrokeKind::Inside,
        );
        return;
    }
    let (track, accent) = (c.progress_track, c.progress_bar);
    let r = rc.height() / 2.0;
    // The track is a 1 px line through the middle, as Windows 11 draws it.
    let mid = rc.center().y;
    p.rect_filled(
        rect(Rect::from_min_max(
            pos2(rc.left(), mid - 0.5),
            pos2(rc.right(), mid + 0.5),
        )),
        0.5,
        track,
    );
    if to > from {
        let w = rc.width();
        p.rect_filled(
            rect(Rect::from_min_max(
                pos2(rc.left() + from * w, rc.top()),
                pos2(rc.left() + to * w, rc.bottom()),
            )),
            r,
            accent,
        );
    }
}

/// Read-only data that scrolls inside `area` (English coordinates, the box's own frame drawn by
/// the caller): the wheel or a trackpad over it, its scroll bar when the text is longer than the
/// box, and with `keys` the window's Up, Down, Page Up, Page Down, Home and End. Where it is
/// scrolled to is kept under `id`. The text is data (a crash report, release notes): its line
/// breaks are kept and it reads left to right in every language ([`data_paragraph`]).
#[allow(clippy::too_many_arguments)]
pub fn scroll_text(
    ui: &mut Ui,
    id: egui::Id,
    area: Rect,
    s: &str,
    color: Color32,
    line_h: f32,
    keys: bool,
) {
    scroll_lines(ui, id, area, s, line_h, keys, |p, x, baseline, right| {
        data_paragraph(p, x, baseline, s, color, right, line_h)
    });
}

/// [`scroll_text`] for words in the interface's language (an error that names what went wrong):
/// drawn as [`paragraph`] draws them, so they read right to left in a right-to-left language.
/// Without keys: the box is not the window's only one.
pub fn scroll_paragraph(
    ui: &mut Ui,
    id: egui::Id,
    area: Rect,
    s: &str,
    color: Color32,
    line_h: f32,
) {
    scroll_lines(ui, id, area, s, line_h, false, |p, x, baseline, right| {
        paragraph(p, x, baseline, s, color, right, line_h)
    });
}

/// What [`scroll_text`] and [`scroll_paragraph`] share: `lay` draws `s`'s lines from `x` to
/// `right` with the first baseline at `baseline` and says how many there were.
fn scroll_lines(
    ui: &mut Ui,
    id: egui::Id,
    area: Rect,
    s: &str,
    line_h: f32,
    keys: bool,
    lay: impl Fn(&Painter, f32, f32, f32) -> usize,
) {
    use crate::scrollbar;
    const PAD: f32 = 6.0;
    let p = ui.painter().clone();
    let visible = ((area.height() - 6.0) / line_h).floor().max(1.0);
    // Laid out first where nothing shows: the bar takes room only when the text needs it.
    let measure = p.with_clip_rect(Rect::NOTHING);
    let lines = |right: f32| lay(&measure, area.left() + PAD, 0.0, right);
    let mut total = lines(area.right() - PAD) as f32;
    let bar = total > visible;
    let text_right = if bar {
        let right = area.right() - 1.0 - scrollbar::THICK - 3.0;
        total = lines(right) as f32;
        right
    } else {
        area.right() - PAD
    };
    let max_top = (total - visible).max(0.0);
    let mut top: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
    // The wheel scrolls the system's lines a notch (three unless changed), as text boxes do.
    let area_resp = ui.interact(rect(area), id.with("area"), pointer_only());
    if area_resp.hovered() {
        top += wheel_rows(ui, line_h, visible);
    }
    // The whole text to the clipboard from its right-click menu.
    copy_menu(&area_resp, s);
    if keys {
        let page = (visible - 1.0).max(1.0);
        ui.input(|i| {
            for (key, by) in [
                (egui::Key::ArrowUp, -1.0),
                (egui::Key::ArrowDown, 1.0),
                (egui::Key::PageUp, -page),
                (egui::Key::PageDown, page),
                (egui::Key::Home, -total),
                (egui::Key::End, total),
            ] {
                if i.key_pressed(key) {
                    top += by;
                }
            }
        });
    }
    top = top.clamp(0.0, max_top);
    // Moved by the wheel or a key: draw the new place now, not at the next event.
    if ui
        .data(|d| d.get_temp::<f32>(id))
        .is_some_and(|was| was != top)
    {
        ui.ctx().request_repaint();
    }
    let clip = p.with_clip_rect(rect(area.shrink(2.0)));
    lay(
        &clip,
        area.left() + PAD,
        area.top() + 16.0 - top * line_h,
        text_right,
    );
    if bar {
        let track = rect(Rect::from_min_max(
            pos2(area.right() - 1.0 - scrollbar::THICK, area.top() + 1.0),
            pos2(area.right() - 1.0, area.bottom() - 1.0),
        ));
        if scrollbar::bar(
            ui,
            id.with("bar"),
            track,
            true,
            total,
            visible,
            1.0,
            &mut top,
        ) {
            ui.ctx().request_repaint();
        }
    }
    ui.data_mut(|d| d.insert_temp(id, top));
}

/// A paragraph from `x` to `right`, first baseline at `baseline`, `line_h` apart; returns the
/// lines drawn. English keeps its line breaks (broken where IDM breaks it); a translation's
/// copy of them is flowed again (`reflow`). A line too long for the room wraps at spaces, or
/// between any two characters in scripts written without spaces (Chinese, Japanese, Thai…).
/// (Data, whose line breaks are its own: [`data_paragraph`].)
pub fn paragraph(
    p: &Painter,
    x: f32,
    baseline: f32,
    s: &str,
    color: Color32,
    right: f32,
    line_h: f32,
) -> usize {
    // IDM's English is hard-wrapped; a translation's copy of those breaks is flowed again (a
    // blank line still starts a new paragraph). English keeps its own lines.
    let flowed;
    let s = if crate::i18n::code() == "en" {
        s
    } else {
        flowed = reflow(s);
        flowed.as_str()
    };
    let lines = wrap_lines(p, s, (right - x).max(1.0));
    for (i, l) in lines.iter().enumerate() {
        text(p, x, baseline + line_h * i as f32, l, color);
    }
    lines.len()
}

/// [`paragraph`] that stays above `bottom`, the last row of the room its page gives it: the lines
/// that fit are drawn, the last one cut with "..." when more were coming, and the whole text on
/// hover. For a note at the bottom of a page that a longer translation outgrows.
#[allow(clippy::too_many_arguments)]
pub fn paragraph_until(
    ui: &Ui,
    p: &Painter,
    x: f32,
    baseline: f32,
    s: &str,
    color: Color32,
    right: f32,
    bottom: f32,
    line_h: f32,
) -> usize {
    let flowed;
    let s = if crate::i18n::code() == "en" {
        s
    } else {
        flowed = reflow(s);
        flowed.as_str()
    };
    let room = (right - x).max(1.0);
    let lines = wrap_lines(p, s, room);
    let shown = lines_until(p, &lines, lines_that_fit(baseline, bottom, line_h), room);
    for (i, l) in shown.iter().enumerate() {
        text(p, x, baseline + line_h * i as f32, l, color);
    }
    if shown.len() < lines.len() {
        // The whole note, over any of its lines.
        let whole = rect(Rect::from_min_max(
            pos2(x, baseline - line_h),
            pos2(
                right,
                baseline + line_h * (shown.len().saturating_sub(1)) as f32 + 4.0,
            ),
        ));
        full_on_hover(ui, whole, ("note-until", x as i32, baseline as i32), s);
    }
    shown.len()
}

/// How many lines `line_h` apart, the first at `baseline`, end above `bottom`: a line's
/// descender keeps clear of the edge below it. Always one, for a room of no height.
fn lines_that_fit(baseline: f32, bottom: f32, line_h: f32) -> usize {
    let rows = (bottom - baseline - 4.0) / line_h.max(1.0);
    rows.floor().max(0.0) as usize + 1
}

/// The first `fits` of `lines`, the last cut with "..." when some were left out.
fn lines_until(p: &Painter, lines: &[String], fits: usize, room: f32) -> Vec<String> {
    let mut shown: Vec<String> = lines.iter().take(fits.max(1)).cloned().collect();
    if lines.len() > shown.len()
        && let Some(last) = shown.last_mut()
    {
        *last = ellipsize(p, &tahoma(), &format!("{last} ..."), room);
    }
    shown
}

/// Data shown as it is (a crash report, release notes), from English `x` to `right`, first
/// baseline at `baseline`, `line_h` apart; returns the lines drawn. Its line breaks are its own
/// in every language (a line longer than the room wraps, as in [`paragraph`]), and it reads left
/// to right from the left edge of its room, inside a right-to-left window too: data keeps its
/// direction there (the RTL notes above).
pub fn data_paragraph(
    p: &Painter,
    x: f32,
    baseline: f32,
    s: &str,
    color: Color32,
    right: f32,
    line_h: f32,
) -> usize {
    let lines = wrap_lines(p, s, (right - x).max(1.0));
    let left = data_left(x, right);
    for (i, l) in lines.iter().enumerate() {
        let mut job = egui::text::LayoutJob::simple(l.clone(), tahoma(), color, f32::INFINITY);
        job.direction = egui::epaint::text::TextDirection::LeftToRight;
        paint_galley(
            p,
            left,
            baseline + line_h * i as f32,
            p.layout_job(job),
            color,
        );
    }
    lines.len()
}

/// Where data from English `x` to `right` starts on screen: its room's left edge (the mirror of
/// its English right edge in RTL).
fn data_left(x: f32, right: f32) -> f32 {
    rect(Rect::from_min_max(pos2(x, 0.0), pos2(right, 0.0)))
        .left()
        .round()
}

/// `s` broken into the lines it shows in `room` px: at its own line breaks, and where a line is
/// too long, at spaces, or between any two characters in scripts written without spaces.
fn wrap_lines(p: &Painter, s: &str, room: f32) -> Vec<String> {
    wrap_lines_font(p, tahoma(), s, room)
}

/// [`wrap_lines`] in any font (a bold name on several lines: the preview pane's).
pub fn wrap_lines_font(p: &Painter, font: FontId, s: &str, room: f32) -> Vec<String> {
    let text_width = |p: &Painter, t: &str| text_width_font(p, font.clone(), t);
    let mut all: Vec<String> = Vec::new();
    for given in s.split('\n') {
        // A Windows line end (a report written there) breaks the line too.
        let given = given.strip_suffix('\r').unwrap_or(given);
        // Each line drawn alone keeps its paragraph's direction and the values isolated in it
        // (#2731).
        let mut lines: Vec<String> = Vec::new();
        let mut line = String::new();
        for word in given.split_inclusive(' ') {
            let candidate = format!("{line}{word}");
            if line.is_empty()
                || text_width(p, candidate.trim_end()) <= room
                // Chinese and Japanese fill the line: broken between characters below.
                || word.chars().any(cjk)
            {
                line = candidate;
            } else {
                lines.push(std::mem::take(&mut line).trim_end().to_owned());
                line = word.to_owned();
            }
            // Wider than the room (a script without spaces), wherever it stands in the line:
            // break between characters, a letter and its marks kept together.
            while text_width(p, line.trim_end()) > room {
                let g: Vec<&str> = line.graphemes(true).collect();
                let mut n = 0;
                let mut w = String::new();
                for (k, gr) in g.iter().enumerate() {
                    w.push_str(gr);
                    if text_width(p, &w) > room {
                        break;
                    }
                    n = k + 1;
                }
                // A closing mark never starts a line (Japanese kinsoku): the character before
                // it goes down with it.
                if n > 1 && g.get(n).is_some_and(|gr| gr.chars().all(no_line_start)) {
                    n -= 1;
                }
                // Not inside a word that runs to a space or a Chinese or Japanese character
                // ("Mister Download Manager" in Japanese, ".7z.001" in Chinese): before it.
                let in_word = |gr: &str| gr != " " && !gr.chars().any(cjk);
                if g.get(n).is_some_and(|gr| in_word(gr))
                    && let Some(before) = g[..n].iter().rposition(|gr| !in_word(gr))
                {
                    n = before + 1;
                }
                if n == 0 {
                    break;
                }
                lines.push(g[..n].concat().trim_end().to_owned());
                line = g[n..].concat().trim_start().to_owned();
            }
        }
        lines.push(line.trim_end().to_owned());
        all.extend(crate::i18n::lines_of_paragraph(lines));
    }
    all
}

/// A file's name on up to `max` lines of `room` px (`width` measures a text): broken at its own
/// separators (after a space, `_`, `-`, `.`, `,`, `+`, `~`; before an opening bracket), its
/// extension never split and kept on the last line with the piece before it; a part with no
/// separator wider than the room broken between its characters (a letter and its marks together).
/// Longer than `max` lines: the last one is the name's end, cut at its start with "..." (so the
/// extension still shows).
pub fn name_lines(name: &str, room: f32, max: usize, width: impl Fn(&str) -> f32) -> Vec<String> {
    let max = max.max(1);
    if width(name) <= room {
        return vec![name.to_owned()];
    }
    // The extension: after the last dot, short, after a stem of its own.
    let (stem, ext) = match name.rfind('.') {
        Some(at) if at > 0 && name.len() - at <= 17 && !name[at + 1..].contains(' ') => {
            name.split_at(at)
        }
        _ => (name, ""),
    };
    // The stem in pieces, each ending at a separator.
    let mut pieces: Vec<String> = Vec::new();
    let mut cur = String::new();
    for g in stem.graphemes(true) {
        if matches!(g, "(" | "[" | "{") && !cur.is_empty() {
            pieces.push(std::mem::take(&mut cur));
        }
        cur.push_str(g);
        if matches!(g, " " | "_" | "-" | "." | "," | "+" | "~" | ")" | "]" | "}") {
            pieces.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        pieces.push(cur);
    }
    // A piece wider than the room: cut between its characters.
    let mut parts: Vec<String> = Vec::new();
    for piece in pieces {
        if width(&piece) <= room {
            parts.push(piece);
            continue;
        }
        let mut chunk = String::new();
        for g in piece.graphemes(true) {
            if !chunk.is_empty() && width(&format!("{chunk}{g}")) > room {
                parts.push(std::mem::take(&mut chunk));
            }
            chunk.push_str(g);
        }
        if !chunk.is_empty() {
            parts.push(chunk);
        }
    }
    // The extension goes with the piece before it where they fit together, so it never ends up
    // alone on a line of its own ("...10s_1MB" / ".mp4").
    if !ext.is_empty() {
        match parts.last_mut() {
            Some(last) if width(&format!("{last}{ext}")) <= room => last.push_str(ext),
            _ => parts.push(ext.to_owned()),
        }
    }
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for part in parts {
        if line.is_empty() || width(&format!("{line}{part}")) <= room {
            line.push_str(&part);
        } else {
            lines.push(std::mem::take(&mut line));
            line = part;
        }
    }
    lines.push(line);
    for l in &mut lines {
        // A space a line ends on isn't seen.
        let trimmed = l.trim_end_matches(' ').len();
        l.truncate(trimmed.max(1).min(l.len()));
    }
    if lines.len() > max {
        let rest: String = lines.split_off(max - 1).concat();
        // The rest's end that fits after "...": the extension stays in sight.
        let gs: Vec<&str> = rest.graphemes(true).collect();
        let mut k = gs.len();
        while k > 0 && width(&format!("...{}", gs[k - 1..].concat())) <= room {
            k -= 1;
        }
        lines.push(format!("...{}", gs[k..].concat()));
    }
    lines
}

/// [`name_lines`] measured in `font`.
pub fn name_lines_in(p: &Painter, font: FontId, name: &str, room: f32, max: usize) -> Vec<String> {
    name_lines(name, room, max, |s| text_width_font(p, font.clone(), s))
}

#[cfg(test)]
mod name_lines_tests {
    use super::name_lines;

    /// One unit per character: a room of 10 holds ten.
    fn lines(name: &str, room: f32, max: usize) -> Vec<String> {
        name_lines(name, room, max, |s| s.chars().count() as f32)
    }

    #[test]
    fn a_name_breaks_at_its_separators_and_keeps_its_extension_whole() {
        // #1368's: "Big_Buck_Bunny_360_10s_1MB.m" / "p4" before.
        assert_eq!(
            lines("Big_Buck_Bunny_360_10s_1MB.mp4", 20.0, 3),
            ["Big_Buck_Bunny_360_", "10s_1MB.mp4"]
        );
        assert_eq!(lines("short.mp4", 20.0, 3), ["short.mp4"]);
        // Not the extension alone on the last line: the piece before it goes down with it.
        assert_eq!(
            lines("Big_Buck_Bunny_360_10s_1MB.mp4", 26.0, 3),
            ["Big_Buck_Bunny_360_10s_", "1MB.mp4"]
        );
        assert_eq!(
            lines("with-a-rather-long-name.iso.torrent", 26.0, 3),
            ["with-a-rather-long-name.", "iso.torrent"]
        );
        // The extension goes down whole rather than split.
        assert_eq!(
            lines("abcdefghij.torrent", 12.0, 3),
            ["abcdefghij", ".torrent"]
        );
        // Spaces and dashes; the space a line ends on dropped.
        assert_eq!(
            lines("My holiday photos - final.zip", 12.0, 3),
            ["My holiday", "photos -", "final.zip"]
        );
        // A bracket starts its line.
        assert_eq!(
            lines("Report(2026).pdf", 8.0, 3),
            ["Report", "(2026)", ".pdf"]
        );
    }

    #[test]
    fn a_name_without_separators_breaks_between_letters_not_in_its_extension() {
        let l = lines("abcdefghijklmnopqrstuvwxyz.torrent", 10.0, 5);
        assert_eq!(l, ["abcdefghij", "klmnopqrst", "uvwxyz", ".torrent"]);
        assert!(l.iter().all(|x| x.chars().count() <= 10));
    }

    #[test]
    fn too_many_lines_end_with_the_names_end() {
        let l = lines("a_b_c_d_e_f_g_h_i_j_k_l_m_n_o_p.mp4", 9.0, 3);
        assert_eq!(l.len(), 3);
        assert_eq!(l[2], "..._p.mp4");
        assert_eq!(l[0], "a_b_c_d_");
    }

    #[test]
    fn a_name_in_another_script_keeps_its_letters_and_marks() {
        // Arabic letters with their marks, no separator: broken between whole characters.
        let name = "مِلَفٌّطَوِيلٌجِدًّا.pdf";
        let l = name_lines(name, 6.0, 4, |s| {
            use unicode_segmentation::UnicodeSegmentation;
            s.graphemes(true).count() as f32
        });
        assert_eq!(l.concat(), name);
        assert_eq!(l.last().map(String::as_str), Some(".pdf"));
    }
}

/// Where the text before a line's first input box goes in a [`sentence`].
#[derive(Clone, Copy, Debug)]
pub enum Lead {
    /// Starts at this x; the box moves right when the text is too long for the room.
    Left(f32),
    /// Ends at this x (a column of labels right-aligned to their boxes); longer text grows left.
    Right(f32),
}

/// One line of a [`sentence`], placed as the English has it.
#[derive(Clone, Copy, Debug)]
pub struct SentenceLine {
    pub lead: Lead,
    pub lead_baseline: f32,
    /// The top-left of the line's first box.
    pub boxes: Pos2,
    /// From a box to the text after it.
    pub gap: f32,
    /// The baseline of the text after the first box.
    pub baseline: f32,
}

/// A piece of a [`sentence`] template.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece<'a> {
    Text(&'a str),
    /// A `{name}` that is one of the sentence's input boxes.
    Slot(&'a str),
}

/// `template`'s lines (`\n`), each split at the `{name}` placeholders that are in `slots`;
/// text pieces trimmed (the layout spaces them), empty ones dropped.
pub fn sentence_pieces<'a>(template: &'a str, slots: &[&str]) -> Vec<Vec<Piece<'a>>> {
    template
        .split('\n')
        .map(|line| {
            let mut out = Vec::new();
            let (mut from, mut at) = (0, 0);
            while let Some(open) = line[at..].find('{').map(|i| at + i) {
                let Some(close) = line[open..].find('}').map(|i| open + i) else {
                    break;
                };
                let name = &line[open + 1..close];
                if slots.contains(&name) {
                    out.push(Piece::Text(line[from..open].trim()));
                    out.push(Piece::Slot(name));
                    from = close + 1;
                }
                at = close + 1;
            }
            out.push(Piece::Text(line[from..].trim()));
            out.retain(|p| *p != Piece::Text(""));
            out
        })
        .collect()
}

/// Each input box's name for screen readers (#1407): the words around it in the translated
/// sentence, in the sentence's own order — "Download {files} files at the same time" names
/// its box "Download files at the same time", so a reader says what a box's number is,
/// whatever language the sentence is translated into (a box first on its line is named by the
/// words after it, as the Japanese catalog runs it). Where a line holds two boxes ("from
/// {from} to {to}", #1662), the words between them name the box after them: the first is
/// "from", the second "to" (a first box with no words before it keeps the ones after it). A box
/// with no words around it takes the sentence's own words, its placeholders dropped: a
/// slot's id is code, not a language. Any leftover `{...}` (a placeholder the caller didn't
/// name a slot) and the `&` of a keyboard letter drop out of a name, as they do out of a
/// caption ([`caption_for`]).
pub fn sentence_names(template: &str, slots: &[&str]) -> Vec<String> {
    let rows = sentence_pieces(template, slots);
    // The sentence's own words, placeholders dropped: a box alone in a translation still
    // reads in its language.
    let sentence = rows
        .iter()
        .flatten()
        .filter_map(|p| match *p {
            Piece::Text(s) => {
                let words = name_words(s);
                (!words.is_empty()).then_some(words)
            }
            Piece::Slot(_) => None,
        })
        .collect::<Vec<_>>()
        .join(" ");
    slots
        .iter()
        .map(|slot| {
            for row in &rows {
                // The words before the box, then the ones after it, up to another box.
                let mut before: Vec<String> = Vec::new();
                let mut after: Vec<String> = Vec::new();
                let (mut seen, mut past) = (false, false);
                for piece in row.iter().copied() {
                    match piece {
                        Piece::Text(s) if !past => {
                            let words = name_words(s);
                            if !words.is_empty() {
                                if seen {
                                    after.push(words);
                                } else {
                                    before.push(words);
                                }
                            }
                        }
                        Piece::Slot(s) if s == *slot => seen = true,
                        Piece::Slot(_) if seen && !past => {
                            past = true;
                            // The words up to the next box are that box's own.
                            if !before.is_empty() {
                                after.clear();
                            }
                        }
                        Piece::Slot(_) => before.clear(),
                        _ => {}
                    }
                }
                if seen {
                    before.extend(after);
                    if !before.is_empty() {
                        return before.join(" ");
                    }
                    break;
                }
            }
            sentence.clone()
        })
        .collect()
}

/// A text piece as part of a name: any leftover `{...}` (a placeholder the caller didn't
/// name a slot) and the `&` of a keyboard letter drop out, and with them the spaces they
/// leave behind.
fn name_words(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut brace = false;
    for c in s.chars() {
        match c {
            '{' => brace = true,
            '}' => brace = false,
            '&' => {}
            _ if !brace => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Where [`sentence`] puts things: (x, baseline, text) for each text piece, and each slot's
/// rect in `slots` order. `width` measures a text. A right-aligned lead starts no further out
/// than `near` (the window's edge); the box after it moves on instead.
pub fn sentence_layout(
    template: &str,
    lines: &[SentenceLine],
    slots: &[(&str, egui::Vec2)],
    width: impl Fn(&str) -> f32,
    near: f32,
) -> (Vec<(f32, f32, String)>, Vec<Rect>) {
    let names: Vec<&str> = slots.iter().map(|(n, _)| *n).collect();
    let mut rows = sentence_pieces(template, &names);
    // More lines than the English has: the rest joins the last one.
    if rows.len() > lines.len() && !lines.is_empty() {
        let extra: Vec<Piece> = rows.drain(lines.len()..).flatten().collect();
        rows[lines.len() - 1].extend(extra);
    }
    let mut texts = Vec::new();
    let mut rects: Vec<Option<Rect>> = vec![None; slots.len()];
    // Where the last line ends: (x, box top, gap).
    let mut end = (0.0, 0.0, 8.0);
    for (row, spec) in rows.iter().zip(lines) {
        let mut x = None; // the next x after a box (or text after one)
        let mut first_box = true;
        let mut lead_end = None;
        for piece in row {
            match *piece {
                Piece::Text(s) => {
                    let w = width(s);
                    let (tx, base) = match x {
                        Some(x) => (x, spec.baseline),
                        None => match spec.lead {
                            Lead::Left(l) => (l, spec.lead_baseline),
                            Lead::Right(r) => ((r - w).max(near), spec.lead_baseline),
                        },
                    };
                    if x.is_none() {
                        lead_end = Some(tx + w);
                    }
                    texts.push((tx, base, s.to_owned()));
                    x = Some(tx + w + spec.gap);
                }
                Piece::Slot(name) => {
                    let i = names.iter().position(|n| *n == name).unwrap_or(0);
                    let size = slots[i].1;
                    let left = if first_box {
                        // Room for the lead text, at least 3 px before the box (a right-aligned
                        // one only needs it when it reached `near`).
                        lead_end.map_or(spec.boxes.x, |e| spec.boxes.x.max(e + 3.0))
                    } else {
                        x.unwrap_or(spec.boxes.x)
                    };
                    first_box = false;
                    let rc = Rect::from_min_size(pos2(left, spec.boxes.y), size);
                    if rects[i].is_none() {
                        rects[i] = Some(rc);
                    }
                    x = Some(rc.right() + spec.gap);
                }
            }
        }
        end = (x.unwrap_or(spec.boxes.x), spec.boxes.y, spec.gap);
    }
    // A box the translation left out still gets a place: after the last line.
    let rects = rects
        .into_iter()
        .zip(slots)
        .map(|(rc, (_, size))| {
            rc.unwrap_or_else(|| {
                let rc = Rect::from_min_size(pos2(end.0, end.1), *size);
                end.0 = rc.right() + end.2;
                rc
            })
        })
        .collect();
    (texts, rects)
}

/// A translated sentence with input boxes in it ("Download {files} files at the same time"):
/// the text pieces drawn with `draw(painter, x, baseline, text)` around the boxes, in the
/// translation's order, so a translator can move a box. `lines` place each line as the
/// English has it (one entry per `\n`-separated line); `slots` name the boxes and their sizes.
/// Returns each box's rect on screen, in `slots` order, for the caller to draw its edit there.
/// `draw` gets English pens (draw with [`text`]); `lines` are English too: in RTL the sentence
/// runs from the right, its first piece at the mirrored lead. Nothing starts or ends outside the
/// window: a text that would run past its far edge is cut with "..." and shown whole on hover.
pub fn sentence(
    ui: &Ui,
    p: &Painter,
    template: &str,
    lines: &[SentenceLine],
    slots: &[(&str, egui::Vec2)],
    mut draw: impl FnMut(&Painter, f32, f32, &str),
) -> Vec<Rect> {
    let (near, far) = window_edges(p);
    let (texts, rects) = sentence_layout(template, lines, slots, |s| text_width(p, s), near);
    for (i, (x, baseline, s)) in texts.iter().enumerate() {
        let shown = ellipsize(p, &tahoma(), s, (far - x).max(0.0));
        draw(p, *x, *baseline, &shown);
        if shown != *s {
            let w = text_width(p, &shown);
            let at = rect(Rect::from_min_max(
                pos2(*x, baseline - 11.0),
                pos2(x + w, baseline + 3.0),
            ));
            full_on_hover(ui, at, ("sentence", template, i), s);
        }
    }
    rects.into_iter().map(rect).collect()
}

/// The English x of the window's near and far edges, 6 px in: where a text may start and end.
fn window_edges(p: &Painter) -> (f32, f32) {
    let clip = p.clip_rect();
    if rtl() {
        (mx(clip.right()) + 6.0, mx(clip.left()) - 6.0)
    } else {
        (clip.left() + 6.0, clip.right() - 6.0)
    }
}

/// A tooltip with the whole of a cut text while the pointer is over it (as Windows shows
/// for truncated list items).
pub fn full_on_hover(ui: &Ui, rect: Rect, id: impl std::hash::Hash + std::fmt::Debug, full: &str) {
    ui.interact(
        rect,
        ui.scope_id().with(("full-text", id)),
        egui::Sense::hover(),
    )
    .on_hover_text(full);
}

// ---- row list -------------------------------------------------------------------------------

/// Where a [`row_list`] is: its first row shown and its selected row (kept by the caller).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RowList {
    /// Allow the owner to reorder its rows by dragging. Ordinary lists keep their click behavior.
    pub reorderable: bool,
    /// While dragging, the next time holding the pointer at an edge may scroll one row.
    drag_scroll_at: Option<f64>,
    pub first: usize,
    pub selected: Option<usize>,
    /// What a screen reader calls the list ("Quality", "Files"), translated: set by the window
    /// that owns it. Empty: unnamed (a caption near the list is often a column title).
    pub name: &'static str,
    /// The selection was set from outside (typing, the caller): scrolled into view next draw.
    pending: bool,
    /// Wheel travel not yet a whole row.
    wheel: f32,
    /// `Some(right)`: rows can also be picked with a box ([`RowEvents::boxed`]), dragged from
    /// where no row's grip is ([`RowLook::grips`]): below the rows, right of them or the empty
    /// part of a row, as in Explorer's details view. `right` is where the rows' columns end
    /// (English): a box wholly right of it touches no row. A drag on a grip still moves the
    /// row ([`Self::reorderable`]).
    pub box_select: Option<f32>,
    /// Where the primary button went down in the list (screen), whether on a row's grip, and
    /// whether Ctrl was held (kept while it is down, with [`Self::box_select`] only).
    press: Option<(Pos2, bool, bool)>,
    /// The selection box being dragged.
    boxing: Option<RowBox>,
}

/// A selection box in a [`row_list`]: where it started (screen x; y in the list's own rows, 0
/// at the first row's top, so it stays put as the list scrolls), whether it adds to the rows
/// picked before (Ctrl), and when holding it past an edge may next scroll a row.
#[derive(Clone, Copy, Debug, PartialEq)]
struct RowBox {
    x: f32,
    y: f32,
    add: bool,
    scroll_at: f64,
}

/// A selection box's rows this frame ([`RowList::box_select`]).
#[derive(Clone, Debug, PartialEq)]
pub struct BoxPick {
    /// The rows the box touches.
    pub rows: std::ops::Range<usize>,
    /// Ctrl was held as it started: the rows add to those picked before it.
    pub add: bool,
    /// It started this frame (the owner keeps what was picked before it).
    pub started: bool,
}

/// The rows a box from `y0` to `y1` touches, in a list's own y (0 at its first row's top) of
/// `n` rows `row_h` high.
fn rows_in_box(y0: f32, y1: f32, n: usize, row_h: f32) -> std::ops::Range<usize> {
    let (y0, y1) = (y0.min(y1).max(0.0), y0.max(y1));
    if n == 0 || y1 < 0.0 {
        return 0..0;
    }
    let first = (y0 / row_h).floor() as usize;
    let last = ((y1 / row_h).floor() as usize).min(n - 1);
    first.min(last + 1)..last + 1
}

impl RowList {
    /// Typing selects the row whose `label` starts with what was typed ([`typed_match`]);
    /// call after [`row_list`] while it has the keys (`RowEvents::focused`).
    pub fn type_to(
        &mut self,
        ui: &Ui,
        list: &str,
        n: usize,
        label: impl Fn(usize) -> String,
    ) -> bool {
        let key = widget_id(ui, ("row-list-typed", list));
        match typed_match(ui, key, n, self.selected, label) {
            Some(i) => {
                self.selected = Some(i);
                self.pending = true;
                true
            }
            None => false,
        }
    }

    /// Scroll so row `i` shows (whole), `page` rows being visible.
    pub fn show_row(&mut self, i: usize, page: usize) {
        if i < self.first {
            self.first = i;
        } else if i >= self.first + page {
            self.first = i + 1 - page;
        }
    }
}

/// What happened in a [`row_list`] this frame (row indexes).
#[derive(Default, Debug)]
pub struct RowEvents {
    /// The row the primary pointer started dragging, and the insertion boundary on release.
    pub drag_started: Option<usize>,
    pub dropped_before: Option<usize>,
    /// The selection moved to this row (a click, the keys).
    pub picked: Option<usize>,
    /// A left click on this row (even the one already selected).
    pub clicked: Option<usize>,
    pub double_clicked: Option<usize>,
    /// Enter on the selected row (not taken: [`take_key`] it to keep it from the dialog).
    pub entered: Option<usize>,
    /// Space on the selected row (a list of check boxes ticks it).
    pub space: Option<usize>,
    /// Delete on the selected row.
    pub delete: Option<usize>,
    /// Right-click on a row (selected first), at this screen point.
    pub context: Option<(usize, Pos2)>,
    /// The list has the keys (a tree adds Left / Right).
    pub focused: bool,
    /// A selection box is being dragged ([`RowList::box_select`]).
    pub boxed: Option<BoxPick>,
}

/// How [`row_list`] drew a row's background: the row's text goes in `ink`.
pub struct RowLook {
    pub selected: bool,
    pub ink: Color32,
    /// What a screen reader says for the row: the row's painter sets it (its text, e.g. a
    /// file's name and size). Left empty, the row is read without a name.
    pub name: String,
    /// In a list with [`RowList::box_select`], the parts of the row (English rects) a drag
    /// takes the row by (a file's name); a drag from elsewhere in it draws a selection box.
    /// None given: the whole row.
    pub grips: Vec<Rect>,
}

/// Rows of a virtual list a screen reader reaches (#111): every row of a list up to
/// `A11Y_ROWS`, else that many around the view (`first`, `page` rows), so a list of thousands
/// costs no more than a short one. Further rows come within reach as the list scrolls (the keys
/// scroll it, as a list view's own).
pub fn reachable_rows(n: usize, first: usize, page: usize) -> std::ops::Range<usize> {
    if n <= A11Y_ROWS {
        return 0..n;
    }
    let before = A11Y_ROWS.saturating_sub(page) / 2;
    let start = first.saturating_sub(before).min(n - A11Y_ROWS);
    start..start + A11Y_ROWS
}

/// How many rows of a list a screen reader reaches at most ([`reachable_rows`]).
pub const A11Y_ROWS: usize = 300;

/// The row of `rows` (widget ids `id_of(i)`) a screen reader asked to scroll into view, to
/// select (AccessKit's click) or to move the focus to, this frame.
pub fn row_asked_for(
    ui: &Ui,
    rows: std::ops::Range<usize>,
    id_of: impl Fn(usize) -> egui::Id,
) -> Option<usize> {
    use egui::accesskit::Action;
    row_asked(
        ui,
        rows,
        id_of,
        &[Action::ScrollIntoView, Action::Click, Action::Focus],
    )
}

/// The row of `rows` (widget ids `id_of(i)`) a screen reader asked for one of `actions` this
/// frame.
pub fn row_asked(
    ui: &Ui,
    rows: std::ops::Range<usize>,
    id_of: impl Fn(usize) -> egui::Id,
    actions: &[egui::accesskit::Action],
) -> Option<usize> {
    let targets: Vec<egui::accesskit::NodeId> = ui.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::AccessKitActionRequest(r) if actions.contains(&r.action) => {
                    Some(r.target_node)
                }
                _ => None,
            })
            .collect()
    });
    if targets.is_empty() {
        return None;
    }
    rows.into_iter()
        .find(|i| targets.contains(&id_of(*i).accesskit_id()))
}

/// Makes `id`'s node one a screen reader can move the focus to (UI Automation's
/// IsKeyboardFocusable, AT-SPI's focusable) in a part of a window that keeps its keys itself
/// rather than through egui's focus (the main window's toolbar, Categories tree and download
/// list: egui's focus would take Tab and the arrows from them), and says whether one asked to
/// move it there this pass (UI Automation's SetFocus): the caller then gives that part the
/// keys (#1190).
pub fn focus_target(ctx: &egui::Context, id: egui::Id) -> bool {
    use egui::accesskit::Action;
    ctx.accesskit_node_builder(id, |n| n.add_action(Action::Focus));
    ctx.input(|i| i.has_accesskit_action_request(id, Action::Focus))
}

fn keys_with_key(ctx: &egui::Context) -> egui::Id {
    egui::Id::unique(("keys-with", ctx.viewport_id()))
}

/// In such a part, the item that has the keys this pass (the download list's focused row, the
/// tree's selected node, the toolbar's button): what a screen reader is to say has the focus,
/// and follow as the keys move it. At the end of the pass,
/// [`crate::chrome::tell_screen_readers`] makes it the active descendant of what has the
/// accessibility focus (the window's own node: egui's focus is elsewhere), unless a menu opened
/// from the keyboard is shown (#1190).
pub fn keys_with(ctx: &egui::Context, item: egui::Id) {
    // The key first: asking the context inside its data lock deadlocks.
    let (key, pass) = (keys_with_key(ctx), ctx.cumulative_pass_nr());
    ctx.data_mut(|d| d.insert_temp(key, (item, pass)));
}

/// The item [`keys_with`] named this pass, taken.
pub fn take_keys_with(ctx: &egui::Context) -> Option<egui::Id> {
    let (key, pass) = (keys_with_key(ctx), ctx.cumulative_pass_nr());
    ctx.data_mut(|d| {
        let item = d.get_temp::<(egui::Id, u64)>(key);
        d.remove::<(egui::Id, u64)>(key);
        item
    })
    .filter(|(_, at)| *at == pass)
    .map(|(item, _)| item)
}

/// The one list of whole rows in a box (a dialog's list, a tree drawn as rows): its frame,
/// rows scrolled whole by the wheel (travel kept until it makes a row) and by a scroll bar
/// when they don't all fit, the row under the pointer tinted, the selected row in the
/// selection colour (grey while the list hasn't the keys), and the keys while it has them:
/// Up, Down, Home, End, Page Up, Page Down move the selection; Enter, Space and Delete are
/// reported. `rc` is where the box is on screen ([`r`]); `paint` draws row `i`'s contents in
/// its English rect, after its background, and may put controls in it (they take their own
/// clicks). With [`RowList::box_select`], a drag from where no row's grip is draws a selection
/// box: the rows it touches are reported, the list takes the keys, and held past the top or
/// bottom it scrolls.
pub fn row_list(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    rc: Rect,
    n: usize,
    row_h: f32,
    st: &mut RowList,
    mut paint: impl FnMut(&mut Ui, &Painter, usize, Rect, &mut RowLook),
) -> RowEvents {
    let mut ev = RowEvents::default();
    let id = widget_id(ui, ("row-list", id));
    let p = ui.painter().clone();
    solid(&p, rc, FIELD_EDGE());
    p.rect_filled(rc.shrink(1.0), 0.0, FIELD());
    // Laid out in English, made where it is on screen.
    let inner = rect(rc).shrink(1.0);
    // The rows start a pixel into the inside and may end at its bottom edge: a list that holds
    // all its rows shows no scroll bar.
    let page = (((inner.height() - 1.0) / row_h).floor() as usize).max(1);
    let max_first = n.saturating_sub(page);
    let bar = n > page;
    let right = inner.right() - if bar { crate::scrollbar::THICK } else { 0.0 };
    let area = Rect::from_min_max(inner.min, pos2(right, inner.bottom()));
    let resp = ui.interact(rect(inner), id, Sense::click());
    // Named by its owner (#95), not by a caption found near it: that is often a column title
    // ("Size"), and a wrong name is worse than none.
    expose(&resp, egui::Role::ListBox, st.name, true, None);
    // Its arrows (a tree's Left / Right too) stay with it.
    keep_keys(ui, &resp, true, true, false);
    let focused = resp.has_focus();
    // The wheel: whole rows, the rest kept for the next turn of it.
    if ui.rect_contains_pointer(rect(inner)) {
        st.wheel += wheel_rows(ui, row_h, page as f32);
        let whole = st.wheel.trunc();
        st.wheel -= whole;
        st.first = (st.first as f32 + whole).max(0.0) as usize;
    }
    // A selection box held past the top or bottom scrolls a row at a time.
    if let Some(b) = &mut st.boxing
        && let Some(pp) = ui.input(|i| i.pointer.interact_pos())
    {
        let step = if pp.y < inner.top() {
            -1
        } else if pp.y > inner.bottom() {
            1
        } else {
            0
        };
        if step != 0 {
            let now = ui.input(|i| i.time);
            if now >= b.scroll_at {
                st.first = st.first.saturating_add_signed(step).min(max_first);
                b.scroll_at = now + 0.05;
            }
            ui.ctx().request_repaint();
        }
    }
    // A press in the list, for a box: where, and with Ctrl or not (the press's own, as a quick
    // Ctrl-click's key may be up by the next frame).
    let pressed = if st.box_select.is_some() {
        ui.input(|i| {
            let at = i
                .pointer
                .press_origin()
                .filter(|_| i.pointer.primary_pressed())?;
            let ctrl = i
                .events
                .iter()
                .find_map(|e| match e {
                    egui::Event::PointerButton {
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers,
                        ..
                    } => Some(modifiers.command),
                    _ => None,
                })
                .unwrap_or(i.modifiers.command);
            Some((at, ctrl))
        })
    } else {
        None
    };
    let mut pressed_here = None;
    let mut row_dragged = None;
    if focused && n > 0 {
        let at = st.selected.map_or(-1, |s| s as isize);
        let last = n as isize - 1;
        let step = page as isize;
        let keys = [
            (egui::Key::ArrowDown, at + 1),
            (egui::Key::ArrowUp, (at - 1).max(0)),
            (egui::Key::Home, 0),
            (egui::Key::End, last),
            // As Explorer: first to the last (first) row in view, then a page on.
            (
                egui::Key::PageDown,
                if at < (st.first + page) as isize - 1 {
                    (st.first + page) as isize - 1
                } else {
                    at + step
                },
            ),
            (
                egui::Key::PageUp,
                if at > st.first as isize {
                    st.first as isize
                } else {
                    at - step
                },
            ),
        ];
        for (key, to) in keys {
            if take_key(ui, key) {
                let to = to.clamp(0, last) as usize;
                st.selected = Some(to);
                st.show_row(to, page);
                ev.picked = Some(to);
            }
        }
        if let Some(s) = st.selected {
            // Reported, not taken: a list that ignores it leaves Enter to the dialog's
            // default button (a caller that acts on it takes it).
            if ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.is_none()) {
                ev.entered = Some(s);
            }
            if take_key(ui, egui::Key::Space) {
                ev.space = Some(s);
            }
            if take_delete(ui, cfg!(target_os = "macos")) {
                ev.delete = Some(s);
            }
        }
    }
    if std::mem::take(&mut st.pending)
        && let Some(s) = st.selected
    {
        st.show_row(s, page);
    }
    // Rows out of view are there for screen readers too (#111): those `reachable_rows` gives
    // (every row of a list up to a few hundred, else that many around the view) while a
    // screen reader is on. A row brought into view by one (Scroll into view, or Select, which
    // AccessKit sends as a click) shows from this frame on.
    // The number of rows is the list's (UI Automation reads a row's "of M" from its list).
    let a11y = ui
        .ctx()
        .accesskit_node_builder(resp.id, |node| node.set_size_of_set(n))
        .is_some();
    let reach = if a11y {
        reachable_rows(n, st.first, page)
    } else {
        st.first..n.min(st.first + page)
    };
    if a11y && let Some(i) = row_asked_for(ui, reach.clone(), |i| id.with(i)) {
        st.show_row(i, page);
    }
    st.first = st.first.min(max_first);
    ev.focused = focused;
    let clip = p.with_clip_rect(rect(area));
    // The rows (and what their painters put in them: a tree's check boxes) are the list's
    // children in the accessibility tree, not its siblings (#102): a screen reader then says
    // "4 of 12", and UI Automation's Selection finds them under the list.
    let mut rows_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect(inner))
            .accessibility_parent(resp.id),
    );
    // Rows out of view lie above or below it, clipped: nothing of them shows or takes a click.
    rows_ui.set_clip_rect(rect(area).intersect(ui.clip_rect()));
    let shown = st.first..n.min(st.first + page);
    // While the list has the keys, its selected row is what a screen reader says has the focus,
    // and follows as the keys move it (#1190: it said only "list").
    if focused
        && let Some(s) = st.selected
        && reach.contains(&s)
    {
        let row = id.with(s).accesskit_id();
        ui.ctx()
            .accesskit_node_builder(resp.id, |node| node.set_active_descendant(row));
    }
    for i in reach {
        let in_view = shown.contains(&i);
        let top = inner.top() + 1.0 + row_h * (i as f32 - st.first as f32);
        let row = Rect::from_min_max(pos2(inner.left(), top), pos2(right, top + row_h));
        let sense = if st.reorderable {
            pointer_drag()
        } else {
            pointer_only()
        };
        let r = rows_ui.interact(rect(row), id.with(i), sense);
        let selected = st.selected == Some(i);
        let fill = if !in_view {
            None
        } else if selected && focused {
            Some(ROW_SELECTED())
        } else if selected {
            Some(SELECTED_INACTIVE())
        } else if st.boxing.is_some() {
            // No row is hot or pressed under a box.
            None
        } else {
            // Hot, and pressed lighter still on a dark field (subtle_fill's pressed grey was the
            // dark field's own).
            let c = crate::theme::colors();
            match State::of(&r, true) {
                State::Pressed => Some(c.row_pressed),
                state => subtle_fill(state, c),
            }
        };
        if let Some(f) = fill {
            clip.rect_filled(rect(row), 0.0, f);
        }
        // A screen reader moving the focus to a row (#1190) selects it, as a click does, and
        // gives the list the keys.
        let focus_asked = focus_target(ui.ctx(), r.id);
        if r.clicked() || r.secondary_clicked() || r.double_clicked() || focus_asked {
            resp.request_focus();
            if st.selected != Some(i) {
                st.selected = Some(i);
                ev.picked = Some(i);
                // Selected out of view (a screen reader's Select): brought into view.
                st.pending |= !in_view;
                // This frame drew the old selection; draw (and expose) the new one now, not on
                // the next mouse move: a screen reader's click moves no mouse.
                ui.ctx().request_repaint();
            }
        }
        if r.clicked() {
            ev.clicked = Some(i);
        }
        if r.double_clicked() {
            ev.double_clicked = Some(i);
        }
        if r.secondary_clicked()
            && let Some(at) = r.interact_pointer_pos()
        {
            ev.context = Some((i, at));
        }
        let mut look = RowLook {
            selected,
            ink: if selected && focused {
                SELECTION_TEXT()
            } else {
                TEXT()
            },
            name: String::new(),
            grips: Vec::new(),
        };
        // What the painter puts in the row (a tree's check box) belongs to the row: the row's
        // node made first (named below, once its painter has said what it shows), so those
        // controls find it as their parent.
        ui.ctx().accesskit_node_builder(r.id, |_| {});
        let mut row_ui = rows_ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect(row))
                .accessibility_parent(r.id),
        );
        paint(&mut row_ui, &clip, i, row, &mut look);
        // Pressed on this row: on a grip (the whole row when its painter named none), or where
        // a drag draws a box.
        if let Some((at, ctrl)) = pressed
            && r.is_pointer_button_down_on()
        {
            let grip = look.grips.is_empty() || look.grips.iter().any(|g| rect(*g).contains(at));
            pressed_here = Some((at, grip, ctrl));
        }
        if r.drag_started_by(egui::PointerButton::Primary) {
            row_dragged = Some(i);
        }
        // Named by what its painter drew (#95: rows were read as blank items, and alike rows
        // couldn't be told apart by UI Automation).
        expose(&r, egui::Role::ListBoxOption, &look.name, true, None);
        // Selected as a list's item (UI Automation's SelectionItem), as the download list does;
        // expose's `on` would make it "toggled".
        // Its place among all the rows, not only those drawn (only the rows in view exist).
        ui.ctx().accesskit_node_builder(r.id, |node| {
            node.set_selected(selected);
            // AccessKit counts from 0 (UI Automation and AT-SPI say i + 1).
            node.set_position_in_set(i);
            node.set_size_of_set(n);
            node.add_action(egui::accesskit::Action::ScrollIntoView);
        });
        if selected && focused && in_view {
            focus_ring(&clip, rect(row));
        }
    }
    if let Some((at, ctrl)) = pressed {
        // Below or beside the rows is no grip.
        st.press = pressed_here.or_else(|| {
            (resp.is_pointer_button_down_on() && rect(area).contains(at))
                .then_some((at, false, ctrl))
        });
    }
    let (down, decided, now) = ui.input(|i| {
        (
            i.pointer.primary_down(),
            i.pointer.is_decidedly_dragging(),
            i.time,
        )
    });
    let on_grip = st.press.is_none_or(|(_, grip, _)| grip);
    if let Some(i) = row_dragged
        && (st.box_select.is_none() || on_grip)
    {
        ev.drag_started = Some(i);
        st.drag_scroll_at = Some(now + 0.2);
        resp.request_focus();
    }
    // A drag from where no grip is: a selection box, and the list takes the keys (Shift and
    // the arrows go on from it).
    let mut box_started = false;
    if let Some((at, false, ctrl)) = st.press
        && st.boxing.is_none()
        && st.drag_scroll_at.is_none()
        && down
        && (decided || row_dragged.is_some())
    {
        st.boxing = Some(RowBox {
            x: at.x,
            y: at.y - (inner.top() + 1.0) + st.first as f32 * row_h,
            add: ctrl,
            scroll_at: now,
        });
        box_started = true;
        resp.request_focus();
    }
    if let Some(b) = st.boxing {
        if let Some(pp) = ui.input(|i| i.pointer.interact_pos()) {
            let top = inner.top() + 1.0;
            let scroll = st.first as f32 * row_h;
            let end = pp.y - top + scroll;
            let (x0, x1) = (b.x.min(pp.x), b.x.max(pp.x));
            // Its English span (the screen's, mirrored back in RTL) against the columns'.
            let span = rect(Rect::from_x_y_ranges(x0..=x1, 0.0..=0.0));
            let columns_right = st.box_select.unwrap_or(f32::INFINITY);
            let rows = if span.left() <= columns_right && span.right() >= inner.left() {
                rows_in_box(b.y, end, n, row_h)
            } else {
                0..0
            };
            if !rows.is_empty() {
                st.selected = Some(rows.start);
            } else if !b.add {
                st.selected = None;
            }
            ev.boxed = Some(BoxPick {
                rows,
                add: b.add,
                started: box_started,
            });
            let shown = Rect::from_min_max(
                pos2(x0, b.y.min(end) + top - scroll),
                pos2(x1, b.y.max(end) + top - scroll),
            );
            let colors = crate::theme::colors();
            clip.rect_filled(shown, 0.0, colors.marquee);
            clip.rect_stroke(
                shown,
                0.0,
                Stroke::new(1.0, colors.marquee_border),
                egui::StrokeKind::Inside,
            );
        }
        if !down {
            st.boxing = None;
        }
    }
    if !down {
        st.press = None;
    }
    if let Some(next_scroll) = st.drag_scroll_at {
        let (down, released, pos, now) = ui.input(|i| {
            (
                i.pointer.primary_down(),
                i.pointer.primary_released(),
                i.pointer.interact_pos(),
                i.time,
            )
        });
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            st.drag_scroll_at = None;
        } else if let Some(pos) =
            pos.filter(|p| rect(area).contains(*p) && ui.rect_contains_pointer(rect(area)))
        {
            let top = area.top() + 1.0;
            let slot = (st.first + ((pos.y - top) / row_h).round().max(0.0) as usize).min(n);
            if released {
                ev.dropped_before = Some(slot);
            } else if down {
                let y = (top + (slot.saturating_sub(st.first)) as f32 * row_h)
                    .clamp(area.top(), area.bottom());
                let rc = rect(area);
                clip.line_segment(
                    [pos2(rc.left(), y), pos2(rc.right(), y)],
                    Stroke::new(2.0, accent()),
                );
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                // Keep the drop position that was drawn on this frame. Scroll the next frame.
                let step = if pos.y < top + row_h && st.first > 0 {
                    -1
                } else if pos.y > area.bottom() - row_h && st.first < max_first {
                    1
                } else {
                    0
                };
                if step != 0 {
                    if now >= next_scroll {
                        st.first = st.first.saturating_add_signed(step);
                        st.drag_scroll_at = Some(now + 0.1);
                        ui.ctx().request_repaint();
                    } else {
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_secs_f64(
                                next_scroll - now,
                            ));
                    }
                }
            }
        }
        if !down {
            st.drag_scroll_at = None;
        }
    }
    if focused
        && st
            .selected
            .is_none_or(|s| s < st.first || s >= st.first + page)
    {
        focus_ring(&p, rect(area));
    }
    if bar {
        let track = Rect::from_min_max(pos2(right, inner.top()), inner.max);
        let mut pos = st.first as f32;
        if crate::scrollbar::bar(
            ui,
            id.with("bar"),
            rect(track),
            true,
            n as f32,
            page as f32,
            1.0,
            &mut pos,
        ) {
            st.first = (pos.round().max(0.0) as usize).min(max_first);
        }
    }
    ev
}

/// Text that opens or does something when clicked: link colour, underlined under the pointer.
/// `label` is English (translated here).
pub fn link(ui: &Ui, p: &Painter, x: f32, baseline: f32, label: &str, id: &str) -> bool {
    let rect = text(p, x, baseline, crate::i18n::t(label), LINK());
    let resp = ui
        .interact(rect, ui.scope_id().with(("link", id)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    expose(&resp, egui::Role::Link, crate::i18n::t(label), true, None);
    // A Tab stop shows that it has the keys.
    show_focus(ui, &resp, rect.expand(2.0));
    if resp.hovered() {
        let y = rect.bottom() + 0.5;
        p.line_segment(
            [pos2(rect.left(), y), pos2(rect.right(), y)],
            egui::Stroke::new(1.0, LINK()),
        );
    }
    resp.clicked()
}

/// A note (`s`, translated already) from `x` to `right` on at most two lines `line_h` apart,
/// first baseline `baseline`, with a [`link`] after it (`label`, English, translated here): on
/// the note's line when they fit together, else the note wraps and the link ends its second
/// line. A note longer than that is cut, and shown whole on hover. True when the link is
/// clicked; `id` tells notes apart.
#[allow(clippy::too_many_arguments)]
pub fn note_with_link(
    ui: &Ui,
    p: &Painter,
    x: f32,
    baseline: f32,
    line_h: f32,
    s: &str,
    color: Color32,
    right: f32,
    label: &str,
    id: &str,
) -> bool {
    const GAP: f32 = 8.0;
    let link_w = text_width(p, crate::i18n::t(label));
    if text_width(p, s) + GAP + link_w <= right - x {
        text(p, x, baseline, s, color);
        return link(ui, p, x + text_width(p, s) + GAP, baseline, label, id);
    }
    let lines = wrap_lines(p, s, (right - x).max(1.0));
    let first = lines.first().map_or("", String::as_str);
    let first_rect = text(p, x, baseline, first, color);
    let rest = lines.get(1..).unwrap_or_default().join(" ");
    let second = baseline + line_h;
    let (rest_rect, cut) = text_fit(p, x, second, &rest, color, right - GAP - link_w);
    if cut {
        full_on_hover(ui, first_rect.union(rest_rect), (id, "note"), s);
    }
    let link_x = if rest.is_empty() {
        x
    } else {
        x + text_width(p, &rest).min(right - GAP - link_w - x) + GAP
    };
    link(ui, p, link_x, second, label, id)
}

/// A disabled control says why on hover: `reason` (English, translated here) while `disabled`.
pub fn why_disabled(resp: Response, disabled: bool, reason: &str) -> Response {
    if disabled {
        resp.on_hover_text(crate::i18n::t(reason))
    } else {
        resp
    }
}

/// [`text_fit`] that shows the whole text on hover whenever it cut it: the one way to draw a
/// line that may not fit (no caller can forget the hover). `id` tells the lines apart.
#[allow(clippy::too_many_arguments)]
pub fn fit(
    ui: &Ui,
    p: &Painter,
    x: f32,
    baseline: f32,
    s: &str,
    color: Color32,
    right: f32,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> Rect {
    fit_whole(ui, p, x, baseline, s, s, color, right, id)
}

/// [`fit`] for a cell that shows one text and tips another: the Link grabber's Status says a
/// failure in words that fit, while the whole sentence (with the remedy) waits on hover.
#[allow(clippy::too_many_arguments)]
pub fn fit_whole(
    ui: &Ui,
    p: &Painter,
    x: f32,
    baseline: f32,
    shown: &str,
    full: &str,
    color: Color32,
    right: f32,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> Rect {
    let (rect, cut) = text_fit(p, x, baseline, shown, color, right);
    if cut || shown != full {
        full_on_hover(ui, rect, id, full);
    }
    rect
}

/// Text already drawn in `rect` that the user may want to copy (an address, a hash, a path, a
/// version): its right-click menu copies it whole ([`copy_menu`]), and it shows whole on hover
/// when `cut`. Taken by the pointer only (labels are no Tab stops).
pub fn copyable(
    ui: &Ui,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    text: &str,
    cut: bool,
) -> Response {
    copyable_with(ui, rect, id, text, cut, &[]).0
}

/// [`copyable`] whose right-click menu has `more` after Copy (a label with its mnemonic marked,
/// and whether it can be chosen; a Peers tab's Add peers and Ban): the one chosen, by its place
/// in `more`.
pub fn copyable_with(
    ui: &Ui,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    text: &str,
    cut: bool,
    more: &[(&'static str, bool)],
) -> (Response, Option<usize>) {
    let resp = ui.interact(rect, ui.scope_id().with(("copyable", id)), pointer_only());
    let chosen = copy_menu_with(&resp, text, more);
    (if cut { resp.on_hover_text(text) } else { resp }, chosen)
}

/// Right-aligned label whose ink ends at `right`.
pub fn text_right(p: &Painter, right: f32, baseline: f32, s: &str, color: Color32) -> (Rect, bool) {
    // A text longer than the room to the window's near edge (6 px margin) is cut with "...":
    // it never starts outside the window. The caller shows it whole on hover when cut.
    text_right_within(p, right, baseline, s, color, window_edges(p).0)
}

/// [`text_right`] that starts no further out than English x `near` (inside a group box).
pub fn text_right_within(
    p: &Painter,
    right: f32,
    baseline: f32,
    s: &str,
    color: Color32,
    near: f32,
) -> (Rect, bool) {
    let room = right + 1.0 - near;
    let (shown, cut) = if text_width(p, s) <= room {
        (s.to_owned(), false)
    } else {
        (ellipsize(p, &tahoma(), s, room.max(0.0)), true)
    };
    let w = text_width(p, &shown);
    (text(p, right + 1.0 - w, baseline, &shown, color), cut)
}

/// Fill an exact pixel rect with no anti-aliasing (egui feathers `rect_filled` by half a pixel,
/// which erases 1 × 1 rects and softens 1 px lines).
pub fn solid(p: &Painter, rc: Rect, c: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.add_colored_rect(snap(p.pixels_per_point(), rc), c);
    p.add(egui::Shape::mesh(mesh));
}

/// Fills `rc`, its corners rounded by `radius`, shading from top to bottom through `stops`
/// (each a place in the height, 0 at the top and 1 at the bottom, and its colour, in order).
/// Two stops at one place make a sharp change (Windows 7's glossy halves). The era themes'
/// buttons, boxes, bars and title bars are drawn with it (#45).
pub fn fill_shaded(p: &Painter, rc: Rect, radius: f32, stops: &[(f32, Color32)]) {
    fill_shaded_corners(p, rc, radius, radius, stops);
}

/// [`fill_shaded`] with the top corners rounded by `top` and the bottom ones by `bottom` (a
/// button hung from a title bar's edge).
pub fn fill_shaded_corners(p: &Painter, rc: Rect, top: f32, bottom: f32, stops: &[(f32, Color32)]) {
    fill_shaded_sides(p, rc, (top, bottom), (true, true), stops);
}

/// [`fill_shaded_corners`] with the corners rounded only on the sides asked (`west`, `east`):
/// a button joined to its neighbours (Windows 7's caption strip).
pub fn fill_shaded_sides(
    p: &Painter,
    rc: Rect,
    (top, bottom): (f32, f32),
    (west, east): (bool, bool),
    stops: &[(f32, Color32)],
) {
    let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
        return;
    };
    if rc.width() <= 0.0 || rc.height() <= 0.0 {
        return;
    }
    let most = rc.width().min(rc.height()) / 2.0;
    let (rt, rb) = (top.clamp(0.0, most), bottom.clamp(0.0, most));
    // How far in from the sides the shape is at `y`: its corners' curve.
    let inset = |y: f32| {
        let (r, d) = if y < rc.top() + rt {
            (rt, rc.top() + rt - y)
        } else if y > rc.bottom() - rb {
            (rb, y - (rc.bottom() - rb))
        } else {
            return 0.0;
        };
        r - (r * r - d * d).max(0.0).sqrt()
    };
    let lerp = |a: Color32, b: Color32, t: f32| {
        let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        Color32::from_rgba_premultiplied(
            m(a.r(), b.r()),
            m(a.g(), b.g()),
            m(a.b(), b.b()),
            m(a.a(), b.a()),
        )
    };
    let mut all = Vec::with_capacity(stops.len() + 2);
    all.push((0.0, first.1));
    all.extend(stops.iter().map(|&(t, c)| (t.clamp(0.0, 1.0), c)));
    all.push((1.0, last.1));
    let h = rc.height();
    let mut mesh = egui::Mesh::default();
    for w in all.windows(2) {
        let ((t0, c0), (t1, c1)) = (w[0], w[1]);
        if t1 <= t0 {
            continue;
        }
        let (y0, y1) = (rc.top() + t0 * h, rc.top() + t1 * h);
        // A row a pixel high where a corner curves, else the band whole.
        let mut ys = vec![y0];
        let mut y = y0.floor() + 1.0;
        while y < y1 {
            if y < rc.top() + rt || y > rc.bottom() - rb {
                ys.push(y);
            }
            y += 1.0;
        }
        for edge in [rc.top() + rt, rc.bottom() - rb] {
            if edge > y0 && edge < y1 {
                ys.push(edge);
            }
        }
        ys.push(y1);
        ys.sort_by(f32::total_cmp);
        ys.dedup();
        for pair in ys.windows(2) {
            let (ya, yb) = (pair[0], pair[1]);
            let ca = lerp(c0, c1, (ya - y0) / (y1 - y0));
            let cb = lerp(c0, c1, (yb - y0) / (y1 - y0));
            let (ia, ib) = (inset(ya), inset(yb));
            let side = |round: bool, i: f32| if round { i } else { 0.0 };
            let i = mesh.vertices.len() as u32;
            mesh.colored_vertex(pos2(rc.left() + side(west, ia), ya), ca);
            mesh.colored_vertex(pos2(rc.right() - side(east, ia), ya), ca);
            mesh.colored_vertex(pos2(rc.left() + side(west, ib), yb), cb);
            mesh.colored_vertex(pos2(rc.right() - side(east, ib), yb), cb);
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i + 1, i + 3, i + 2);
        }
    }
    p.add(egui::Shape::mesh(mesh));
}

/// The colour [`fill_shaded`] gives at `t` of the height (0 at the top, 1 at the bottom) through
/// `stops`, as a renderer interpolates its bands' corners there: for a canvas row
/// (`crate::pixels::Canvas::rows`), worked out on the processor. Where two stops share a
/// place (a sharp change), a row past it takes the lower band's colour.
pub fn shaded_at(stops: &[(f32, Color32)], t: f32) -> Color32 {
    let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
        return Color32::TRANSPARENT;
    };
    let lerp = |a: Color32, b: Color32, t: f32| {
        let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        Color32::from_rgba_premultiplied(
            m(a.r(), b.r()),
            m(a.g(), b.g()),
            m(a.b(), b.b()),
            m(a.a(), b.a()),
        )
    };
    let mut all = Vec::with_capacity(stops.len() + 2);
    all.push((0.0, first.1));
    all.extend(stops.iter().map(|&(t, c)| (t.clamp(0.0, 1.0), c)));
    all.push((1.0, last.1));
    for w in all.windows(2) {
        let ((t0, c0), (t1, c1)) = (w[0], w[1]);
        if t1 > t0 && t >= t0 && t < t1 {
            return lerp(c0, c1, (t - t0) / (t1 - t0));
        }
    }
    last.1
}

/// How an era theme's glossy parts shade (#45): Windows XP's soft fall from white, Windows 7's
/// two halves, Mac OS X's gel (a bright top, a dark middle, light coming back at the bottom).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shine {
    Luna,
    Aero,
    Aqua,
}

impl Shine {
    /// The theme's shine, from its button style; None for the flat looks.
    pub fn of_theme() -> Option<Self> {
        Self::of_button(crate::theme::current().controls.button)
    }

    fn of_button(look: crate::palette::ButtonLook) -> Option<Self> {
        use crate::palette::ButtonLook as B;
        match look {
            B::Fluent | B::Breeze => None,
            B::Luna => Some(Shine::Luna),
            B::Aero => Some(Shine::Aero),
            B::Aqua => Some(Shine::Aqua),
        }
    }

    /// A face of colour `f` shaded toward the theme's shine `g` (`gloss`), top to bottom, for
    /// [`fill_shaded`].
    pub fn stops(self, f: Color32, g: Color32) -> [(f32, Color32); 4] {
        use crate::derive::mix;
        match self {
            // White over its top half, falling to the face along its bottom.
            Shine::Luna => [
                (0.0, g),
                (0.45, mix(f, g, 0.92)),
                (0.86, mix(f, g, 0.55)),
                (1.0, f),
            ],
            Shine::Aero => [
                (0.0, mix(f, g, 0.75)),
                (0.5, mix(f, g, 0.5)),
                (0.5, mix(f, g, 0.25)),
                (1.0, f),
            ],
            Shine::Aqua => [
                (0.0, mix(f, g, 0.85)),
                (0.5, mix(f, g, 0.4)),
                (0.5, f),
                (1.0, mix(f, g, 0.45)),
            ],
        }
    }
}

/// `rc` on whole screen pixels at `ppp` pixels a point (125 %, 150 % scaling put a 1 pt line
/// across two pixels, blurred or uneven), never thinner than one pixel. At 100 % it is `rc`.
fn snap(ppp: f32, rc: Rect) -> Rect {
    let round = |v: f32| (v * ppp).round() / ppp;
    let (x0, y0) = (round(rc.min.x), round(rc.min.y));
    let one = 1.0 / ppp;
    let x1 = round(rc.max.x).max(x0 + if rc.width() > 0.0 { one } else { 0.0 });
    let y1 = round(rc.max.y).max(y0 + if rc.height() > 0.0 { one } else { 0.0 });
    Rect::from_min_max(pos2(x0, y0), pos2(x1, y1))
}

/// Fill inclusive pixel coordinates `x0..=x1, y0..=y1`.
pub fn fill(p: &Painter, x0: f32, y0: f32, x1: f32, y1: f32, c: Color32) {
    solid(
        p,
        Rect::from_min_max(pos2(x0, y0), pos2(x1 + 1.0, y1 + 1.0)),
        c,
    );
}

pub fn px(p: &Painter, x: f32, y: f32, c: Color32) {
    fill(p, x, y, x, y, c);
}
fn hline(p: &Painter, x0: f32, x1: f32, y: f32, c: Color32) {
    fill(p, x0, y, x1, y, c);
}
fn vline(p: &Painter, x: f32, y0: f32, y1: f32, c: Color32) {
    fill(p, x, y0, x, y1, c);
}

/// The rounding of a control's corners (buttons, text boxes, drop-downs), in both modes.
pub fn control_radius() -> f32 {
    crate::theme::metrics().control_radius
}

/// What a text box allows: typing, nothing (greyed), or reading and copying.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FieldLook {
    Editable,
    Disabled,
    ReadOnly,
}

/// A text box's frame, in both themes Windows 11's: rounded as the buttons are, a quiet 1 px
/// border and, while it can be typed in, a stronger bottom line (the focus turns it into the
/// accent: [`focus_bottom`]). Disabled and read-only boxes are flat: a disabled one dims its
/// text, a read-only one keeps it (it can be read and copied) on a light grey. The frame paints
/// the box's inside too, so every kind of text box agrees (they had three insides between them,
/// and dark mode drew IDM's bright 2 px border round every box, disabled ones included).
pub fn field_frame(p: &Painter, rc: Rect, look: FieldLook) {
    let radius = control_radius();
    let c = crate::theme::colors();
    // Disabled and read-only boxes are flat: their bottom line is their border.
    let (inside, border, bottom) = match look {
        FieldLook::Editable => (c.field, c.field_border, c.field_bottom),
        FieldLook::Disabled => (
            c.field_disabled,
            c.field_disabled_border,
            c.field_disabled_border,
        ),
        FieldLook::ReadOnly => (
            c.field_readonly,
            c.field_readonly_border,
            c.field_readonly_border,
        ),
    };
    p.rect_filled(rc, radius, inside);
    p.rect_stroke(
        rc,
        radius,
        Stroke::new(crate::theme::metrics().border, border),
        StrokeKind::Inside,
    );
    hline(
        p,
        rc.left() + radius,
        rc.right() - radius - 1.0,
        rc.bottom() - 1.0,
        bottom,
    );
}

/// How far along something is, as IDM shows a download: its green fill on a track (themed: the
/// track was light in dark mode too), the controls' rounded corners. `fraction` in 0..=1.
pub fn meter(p: &Painter, rc: Rect, fraction: f32) {
    meter_in(p, rc, fraction, crate::theme::colors().meter_fill);
}

/// [`meter`] filled in `fill` (the progress window's check or merge after the last byte, #736).
pub fn meter_in(p: &Painter, rc: Rect, fraction: f32, fill: Color32) {
    let radius = control_radius().min(rc.height() / 4.0).floor();
    let c = crate::theme::colors();
    if era_bar(p, rc, 0.0, fraction.clamp(0.0, 1.0), fill, false) {
        return;
    }
    let border = crate::theme::metrics().border;
    p.rect_filled(rc, radius, c.meter_track);
    let inner = rc.shrink(border);
    let w = (fraction.clamp(0.0, 1.0) * inner.width()).floor();
    if w > 0.0 {
        let done = Rect::from_min_size(inner.min, vec2(w, inner.height()));
        p.rect_filled(done, (radius - border).max(0.0), fill);
    }
    p.rect_stroke(
        rc,
        radius,
        Stroke::new(border, c.meter_edge),
        StrokeKind::Inside,
    );
}

/// An era theme's bar (`palette::ProgressLook::Blocks` or `Gloss`) in `rc` (on screen): a
/// shaded track inside its edge, filled from `from` to `to` (fractions of its inside, from its
/// left, or from its right when `mirrored`) in `fill`: in blocks (Windows XP), or glossy as
/// the theme's buttons (Windows 7, Mac OS X). False, drawing nothing, for the other looks.
fn era_bar(p: &Painter, rc: Rect, from: f32, to: f32, fill: Color32, mirrored: bool) -> bool {
    use crate::derive::mix;
    use crate::palette::ProgressLook;
    let look = crate::theme::current().controls.progress;
    if !matches!(look, ProgressLook::Blocks | ProgressLook::Gloss) {
        return false;
    }
    let c = crate::theme::colors();
    let m = crate::theme::metrics();
    let blocks = look == ProgressLook::Blocks;
    let radius = if blocks {
        m.button_radius
    } else {
        control_radius()
    }
    .min((rc.height() / 2.0).floor());
    fill_shaded(
        p,
        rc,
        radius,
        &[
            (0.0, mix(c.meter_track, c.meter_edge, 0.3)),
            (0.35, c.meter_track),
            (1.0, c.meter_track),
        ],
    );
    let inner = rc.shrink(if blocks { 1.0 + m.border } else { m.border });
    let w = inner.width();
    // A part of the inside, `a` to `b` of it from the bar's start.
    let span = |a: f32, b: f32| {
        if mirrored {
            Rect::from_min_max(
                pos2(inner.right() - b, inner.top()),
                pos2(inner.right() - a, inner.bottom()),
            )
        } else {
            Rect::from_min_max(
                pos2(inner.left() + a, inner.top()),
                pos2(inner.left() + b, inner.bottom()),
            )
        }
    };
    let (a, b) = ((from * w).round(), (to * w).round());
    if b > a && w > 0.0 {
        if blocks {
            // Windows XP: blocks 2 points apart, light along their top and bottom, deep across
            // their middle; whole ones, the last cut at the bar's end.
            let stops = [
                (0.0, mix(fill, c.gloss, 0.7)),
                (0.3, mix(fill, c.gloss, 0.3)),
                (0.55, fill),
                (0.8, mix(fill, c.gloss, 0.35)),
                (1.0, mix(fill, c.gloss, 0.75)),
            ];
            let bw = (inner.height() * 0.5).round().max(4.0);
            let mut x = (a / (bw + 2.0)).floor() * (bw + 2.0);
            while x < b {
                let block = span(x.max(a), (x + bw).min(w));
                if block.width() > 0.0 {
                    fill_shaded(p, block, 0.0, &stops);
                }
                x += bw + 2.0;
            }
        } else {
            let shine = Shine::of_theme().unwrap_or(Shine::Aero);
            fill_shaded(
                p,
                span(a, b),
                (radius - m.border).max(0.0),
                &shine.stops(fill, c.gloss),
            );
        }
    }
    p.rect_stroke(
        rc,
        radius,
        Stroke::new(m.border, c.meter_edge),
        StrokeKind::Inside,
    );
    true
}

/// A box whose value is wrong (a number out of range, an address that isn't one, a schedule
/// that can't start): the error colour round it, on the control's own corners (it was drawn
/// three ways).
pub fn error_frame(p: &Painter, rc: Rect) {
    p.rect_stroke(
        rc,
        control_radius(),
        Stroke::new(crate::theme::metrics().border, ERROR()),
        StrokeKind::Inside,
    );
}

/// A control's caption or a label beside it: the text colour, or the one disabled grey (no
/// classic embossed shadow: Windows 11 has none).
pub fn label(p: &Painter, x: f32, baseline: f32, s: &str, enabled: bool) -> Rect {
    text(
        p,
        x,
        baseline,
        s,
        if enabled {
            LIGHT_TEXT()
        } else {
            TEXT_DISABLED()
        },
    )
}

/// [`field_frame`] of a box that can be typed in, or not.
pub fn edit_frame(p: &Painter, rc: Rect, enabled: bool) {
    field_frame(
        p,
        rc,
        if enabled {
            FieldLook::Editable
        } else {
            FieldLook::Disabled
        },
    );
}

/// A single-line edit: frame + egui text editing positioned so text starts at x+5 with its
/// baseline at top+13.
pub fn edit(ui: &mut Ui, rc: Rect, value: &mut String, enabled: bool, masked: bool) -> Response {
    edit_frame(ui.painter(), rc, enabled);
    let resp = edit_text(ui, rc, value, enabled, masked, 5.0);
    edit_focus_line(ui, &resp, rc);
    resp
}

/// [`edit`] for a file name (Download video's File name, #2685): its line is laid out in the
/// direction MDM draws text in ([`name_direction`]), not egui's, which takes the direction of the
/// first letter. An Arabic name in a left-to-right window was laid out right to left, its
/// extension ahead of it at the box's left (`mp4.` before the name); now the name reads right to
/// left inside a left-to-right line and its extension follows it on the right, as in the
/// system's own boxes. In a right-to-left window an Arabic name reads right to left as before,
/// and a Latin one left to right.
pub fn name_edit(ui: &mut Ui, rc: Rect, value: &mut String, enabled: bool) -> Response {
    edit_frame(ui.painter(), rc, enabled);
    let color = if enabled {
        TEXT()
    } else {
        EDIT_TEXT_DISABLED()
    };
    let resp = edit_text_laid(
        ui,
        rc,
        value,
        enabled,
        false,
        5.0,
        color,
        start_align(),
        true,
    );
    edit_focus_line(ui, &resp, rc);
    resp
}

/// The direction a file name's line is laid out in ([`name_edit`]): [`direction_of`]'s, on the
/// surface being drawn (left to right unless it is mirrored; there, right to left when the name
/// has a right-to-left letter or no letter at all).
pub fn name_direction(name: &str) -> egui::epaint::text::TextDirection {
    use egui::epaint::text::TextDirection;
    if crate::i18n::reads_rtl_in(name, rtl()) {
        TextDirection::RightToLeft
    } else {
        TextDirection::LeftToRight
    }
}

/// A text box's focus, as Windows 11 shows it: an accent line along its bottom edge.
pub fn edit_focus_line(ui: &Ui, resp: &Response, rc: Rect) {
    if resp.has_focus() {
        focus_bottom(ui.painter(), rc);
    }
}

/// The 2 px accent along a focused box's bottom edge. Light: the bottom of its rounded
/// frame, curving into the corners as Windows 11 draws it; dark: IDM's straight line.
pub fn focus_bottom(p: &Painter, rc: Rect) {
    let h = crate::theme::metrics().focus_line;
    // GNOME: a ring inside the box, the accent half seen through.
    if crate::theme::current().controls.field_focus == crate::palette::FieldFocus::Ring {
        p.rect_stroke(
            rc,
            control_radius(),
            Stroke::new(2.0, accent().gamma_multiply(0.5)),
            StrokeKind::Inside,
        );
        return;
    }
    // Windows 8 and XP: the whole border in the accent, not a line along the bottom.
    if crate::theme::current().controls.field_focus == crate::palette::FieldFocus::Border {
        p.rect_stroke(
            rc,
            control_radius(),
            Stroke::new(crate::theme::metrics().border, accent()),
            StrokeKind::Inside,
        );
        return;
    }
    if crate::theme::colors().focus_line_straight {
        fill(
            p,
            rc.left() + 1.0,
            rc.bottom() - h,
            rc.right() - 2.0,
            rc.bottom() - 1.0,
            accent(),
        );
    } else {
        let strip = Rect::from_min_max(pos2(rc.left(), rc.bottom() - h), rc.max);
        p.with_clip_rect(strip)
            .rect_filled(rc, control_radius(), accent());
    }
}

fn edit_text(
    ui: &mut Ui,
    rc: Rect,
    value: &mut String,
    enabled: bool,
    masked: bool,
    inset: f32,
) -> Response {
    let color = if enabled {
        TEXT()
    } else {
        EDIT_TEXT_DISABLED()
    };
    edit_text_with(ui, rc, value, enabled, masked, inset, color, start_align())
}

/// Text aligned to its start: left, right in RTL.
pub fn start_align() -> egui::Align {
    if rtl() {
        egui::Align::RIGHT
    } else {
        egui::Align::LEFT
    }
}

/// Text aligned to its end (numbers in a box): right, left in RTL.
pub fn end_align() -> egui::Align {
    if rtl() {
        egui::Align::LEFT
    } else {
        egui::Align::RIGHT
    }
}

#[allow(clippy::too_many_arguments)]
fn edit_text_with(
    ui: &mut Ui,
    rc: Rect,
    value: &mut String,
    enabled: bool,
    masked: bool,
    inset: f32,
    color: Color32,
    align: egui::Align,
) -> Response {
    edit_text_laid(ui, rc, value, enabled, masked, inset, color, align, false)
}

/// [`edit_text_with`]; `name`: a file name's line, laid out in [`name_direction`] (egui's own
/// layout otherwise, its direction from the first letter).
#[allow(clippy::too_many_arguments)]
fn edit_text_laid(
    ui: &mut Ui,
    rc: Rect,
    value: &mut String,
    enabled: bool,
    masked: bool,
    inset: f32,
    color: Color32,
    align: egui::Align,
    name: bool,
) -> Response {
    // Tahoma −11: ascent 11, so the text cell top is baseline − 10 (top + 3 in a 21 px box),
    // the line centred in the box at any height (baseline_in).
    let base = baseline_in(rc.top(), rc.height());
    let inner = Rect::from_min_max(
        pos2(rc.left() + inset, base - 10.0),
        pos2(rc.right() - inset, base + 3.0),
    );
    // The whole drawn box takes clicks (the text itself fills only a strip inside it): first,
    // so the text on top still gets its own; a click elsewhere in the box focuses it.
    // Keyed by its window's opening too: a box shown again for another record (New login after
    // Edit login) starts without the last one's text in its undo.
    // (The key first: asking the context inside its own lock deadlocks.)
    let opening = crate::dialogs::opening_key(ui.ctx());
    let opened = ui.data(|d| d.get_temp::<u64>(opening)).unwrap_or(0);
    let edit_id = widget_id(ui, ("edit-box", rc.min.x as i32, rc.min.y as i32, opened));
    let mut frame_right = false;
    if enabled {
        let frame = ui.interact(rc, edit_id.with("frame"), pointer_only());
        frame_right = frame.interact_pointer_pos().is_some();
        if frame.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }
        if frame.clicked() {
            ui.memory_mut(|m| m.request_focus(edit_id));
        }
        // A right-click on the box around the text opens its menu too, the selection kept
        // (Windows' boxes: anywhere in the box, #1084).
        if frame.secondary_clicked()
            && let Some(p) = frame.interact_pointer_pos()
        {
            open_edit_menu(ui.ctx(), edit_id, p);
        }
    }
    // A box that was empty and is then filled by its window, not typed in (a link from the
    // clipboard, read off the window's thread, comes a frame or two after the window opens:
    // #661), has its caret where it would be had it opened with the text (at its end), not left
    // at its start.
    let was_empty = edit_id.with("was-empty");
    if !value.is_empty() && ui.data(|d| d.get_temp::<bool>(was_empty)).is_some() {
        ui.data_mut(|d| d.remove::<bool>(was_empty));
        if let Some(mut state) = egui::text_edit::TextEditState::load(ui.ctx(), edit_id) {
            state.cursor.set_char_range(None);
            state.store(ui.ctx(), edit_id);
        }
    }
    // A line longer than its box is laid out from its left, whatever the box's alignment (#1403).
    // egui keeps a one-line box's caret in sight by scrolling its text, measured from the text's
    // left edge at 0; a line aligned right (a right-to-left interface's boxes, a number) is laid
    // out left of 0, so it never scrolled: its end stayed out of sight, and End, the arrows, a
    // click or typing there went on out of view. A line that fits keeps its alignment: there is
    // nothing to scroll.
    let align = if align != egui::Align::LEFT && overflows(ui, value, masked, inner.width()) {
        egui::Align::LEFT
    } else {
        align
    };
    // A file name's line in the direction MDM draws text in (#2685), as egui would lay it out
    // otherwise: aligned in the box, its spaces kept while typing, a line's height.
    let mut name_layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, _wrap: f32| {
        let text = buf.as_str().to_owned();
        let direction = name_direction(&text);
        let mut job = egui::text::LayoutJob::simple_singleline(text, tahoma(), color);
        job.direction = direction;
        job.halign = align;
        job.language = ui.language();
        job.keep_trailing_whitespace = true;
        let line_height =
            ui.fonts_mut(|f| f.row_height(&tahoma())) + ui.spacing().extra_text_line_spacing;
        for section in &mut job.sections {
            section.format.line_height = Some(line_height);
        }
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let mut te = egui::TextEdit::singleline(value)
        .id(edit_id)
        .align(egui::Align2([align, egui::Align::TOP]))
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .font(tahoma())
        .text_color(color)
        .password(masked)
        // Enter keeps the focus in the box (the dialog's default button answers it; a box that
        // lost the keys on Enter took the next typing nowhere).
        .return_key(None)
        .desired_width(inner.width());
    if name && !masked {
        te = te.layouter(&mut name_layouter);
    }
    if ui.memory(|m| m.has_focus(edit_id)) {
        ui.input_mut(|i| {
            let mut events = Vec::with_capacity(i.events.len());
            for e in i.events.drain(..) {
                match e {
                    // Ctrl+V: one clean line (see single_line).
                    egui::Event::Paste(t) => events.push(egui::Event::Paste(single_line(&t))),
                    // A password's word moves would show where its words end: whole-box
                    // moves instead (Ctrl+Left / Right to its ends, Ctrl+Backspace / Delete
                    // to them).
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        physical_key,
                        repeat,
                    } if masked
                        && modifiers.command
                        && matches!(
                            key,
                            egui::Key::ArrowLeft
                                | egui::Key::ArrowRight
                                | egui::Key::Backspace
                                | egui::Key::Delete
                        ) =>
                    {
                        let plain = egui::Modifiers {
                            shift: modifiers.shift,
                            ..Default::default()
                        };
                        let select = egui::Modifiers::SHIFT;
                        let press = |key, modifiers| egui::Event::Key {
                            key,
                            physical_key,
                            pressed: true,
                            repeat,
                            modifiers,
                        };
                        match key {
                            egui::Key::ArrowLeft => events.push(press(egui::Key::Home, plain)),
                            egui::Key::ArrowRight => events.push(press(egui::Key::End, plain)),
                            egui::Key::Backspace => {
                                events.push(press(egui::Key::Home, select));
                                events.push(press(egui::Key::Backspace, Default::default()));
                            }
                            _ => {
                                events.push(press(egui::Key::End, select));
                                events.push(press(egui::Key::Delete, Default::default()));
                            }
                        }
                    }
                    other => events.push(other),
                }
            }
            i.events = events;
        });
    }
    let before = selection_now(ui.ctx(), edit_id);
    let resp = ui.put(inner, |ui: &mut Ui| {
        // The caret in the box's own ink: egui's default (a pale blue in its dark style) was
        // all but invisible on a light box.
        ui.visuals_mut().text_cursor.stroke.color = color;
        without_alt_text(ui, |ui| ui.add_enabled_ui(enabled, |ui| ui.add(te)).inner)
    });
    keep_selection_on_right_click(&resp, frame_right, before);
    pass_focus_on(ui, &resp, enabled);
    // Named for screen readers by its caption.
    name_from_caption(&resp);
    // Tab into a box selects its text, as in Windows (a click places the caret instead).
    if resp.gained_focus() && !ui.input(|i| i.pointer.any_down()) {
        select_all_text(ui.ctx(), edit_id, value);
    }
    if value.is_empty() && ui.data(|d| d.get_temp::<bool>(was_empty)).is_none() {
        ui.data_mut(|d| d.insert_temp(was_empty, true));
    }
    if enabled {
        edit_menu(&resp, value, masked, false);
    }
    resp
}

/// Is a one-line box's text (`masked`: its dots, as egui shows them) wider than `width`?
fn overflows(ui: &Ui, value: &str, masked: bool, width: f32) -> bool {
    let shown = if masked {
        "\u{2022}".repeat(value.graphemes(true).count())
    } else {
        value.to_owned()
    };
    text_width_font(ui.painter(), tahoma(), &shown) > width
}

/// Draws a text box with `add`, without the text typed with Alt held: Alt+letter is an access
/// key (a dialog's button, the menu bar), never typing, as in Windows' and Linux's boxes.
/// egui-winit sends Alt+S as the key and the text "s": the button took the key, the focused box
/// typed the "s". The text stays in the input for the access keys read after the box
/// ([`mnemonic_pressed`] takes a letter of another script by it).
fn without_alt_text<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    // Not on macOS: Option (its Alt) is how its keyboards type letters (Option+S is "ß",
    // Option+E an accent), which a box there takes as Mac boxes do.
    let held: Vec<egui::Event> = if cfg!(target_os = "macos") {
        Vec::new()
    } else {
        ui.input_mut(|i| {
            // A text comes right after the key that typed it, which says what was held.
            let mut with_alt = false;
            let mut held = Vec::new();
            for e in std::mem::take(&mut i.events) {
                match e {
                    egui::Event::Key {
                        pressed: true,
                        modifiers,
                        ..
                    } => {
                        // Ctrl+Alt is AltGr on Windows, which types (@, €...).
                        with_alt = modifiers.alt && !modifiers.ctrl && !modifiers.command;
                        i.events.push(e);
                    }
                    egui::Event::Text(_) if with_alt => held.push(e),
                    e => i.events.push(e),
                }
            }
            held
        })
    };
    let out = add(ui);
    if !held.is_empty() {
        ui.input_mut(|i| i.events.extend(held));
    }
    out
}

/// A text box's right-click menu, each item enabled or not.
fn edit_entries(
    undo: bool,
    copy: bool,
    paste: bool,
    delete: bool,
    select_all: bool,
) -> Vec<crate::chrome::MenuEntry<EditCmd>> {
    use crate::chrome::MenuEntry;
    vec![
        MenuEntry::Item("&Undo", EditCmd::Undo, undo, false),
        MenuEntry::Sep,
        MenuEntry::Item("Cu&t", EditCmd::Cut, copy, false),
        MenuEntry::Item("&Copy", EditCmd::Copy, copy, false),
        MenuEntry::Item("&Paste", EditCmd::Paste, paste, false),
        MenuEntry::Item("&Delete", EditCmd::Delete, delete, false),
        MenuEntry::Sep,
        MenuEntry::Item("Select &all", EditCmd::SelectAll, select_all, false),
    ]
}

/// A text box's right-click menu, for the access keys' test (app.rs).
#[cfg(test)]
pub fn text_box_menu() -> Vec<crate::chrome::MenuEntry<()>> {
    use crate::chrome::MenuEntry;
    edit_entries(true, true, true, true, true)
        .into_iter()
        .map(|e| match e {
            MenuEntry::Item(l, _, en, on) => MenuEntry::Item(l, (), en, on),
            _ => MenuEntry::Sep,
        })
        .collect()
}

#[derive(Clone, Copy)]
enum EditCmd {
    Undo,
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
}

/// A text box's right-click menu: Cut, Copy, Paste, Delete and Select all, on the box's own
/// selection, as every Windows, macOS and Linux text box has (Cut and Copy not for passwords). A
/// menu window of its own (`chrome::popup`), so short dialogs never cut it off.
/// A right-click (or Shift+F10) menu with Copy for read-only text `text` shown by `resp` (a
/// value, a version, an address): the whole text goes to the clipboard. Ctrl+C does the same
/// while `resp` has the focus.
pub fn copy_menu(resp: &Response, text: &str) {
    copy_menu_with(resp, text, &[]);
}

/// [`copy_menu`] with `more` after Copy, past a separator ([`copyable_with`]): the one chosen,
/// by its place in `more`.
pub fn copy_menu_with(resp: &Response, text: &str, more: &[(&'static str, bool)]) -> Option<usize> {
    use crate::chrome::{MenuEntry, PopupResult};
    let ctx = resp.ctx.clone();
    let key = resp.id.with("copy-menu");
    if resp.has_focus() && ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
        crate::copy_text(&ctx, text.to_owned());
    }
    if resp.secondary_clicked()
        && let Some(p) = resp.interact_pointer_pos()
    {
        ctx.data_mut(|d| d.insert_temp(key, p));
    }
    if resp.has_focus() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::F10))
    {
        ctx.data_mut(|d| d.insert_temp(key, lead_bottom(resp.rect)));
    }
    let at = ctx.data(|d| d.get_temp::<Pos2>(key))?;
    // None: Copy; Some(k): `more`'s k-th.
    let mut entries = vec![MenuEntry::Item("&Copy", None, !text.is_empty(), false)];
    if !more.is_empty() {
        entries.push(MenuEntry::Sep);
    }
    for (k, (label, on)) in more.iter().enumerate() {
        entries.push(MenuEntry::Item(label, Some(k), *on, false));
    }
    match crate::chrome::popup(
        &ctx,
        crate::chrome::MenuKind::Context,
        &format!("copy-{:?}", resp.id),
        at,
        &entries,
        &|_| None,
    ) {
        PopupResult::Open | PopupResult::Neighbor(_) => None,
        PopupResult::Chosen(chosen) => {
            if chosen.is_none() {
                crate::copy_text(&ctx, text.to_owned());
            }
            ctx.data_mut(|d| d.remove::<Pos2>(key));
            chosen
        }
        PopupResult::Dismissed => {
            ctx.data_mut(|d| d.remove::<Pos2>(key));
            None
        }
    }
}

/// A read-only value in a box (a path, an address): cut to fit with "..." and whole on hover,
/// on `fill`; it takes the focus (Tab), and Ctrl+C or its right-click menu copies the whole
/// value ([`copy_menu`]). `ltr`: the value reads left to right in every language (paths,
/// addresses keep their "..." at their end in a right-to-left interface).
pub fn readonly_field(
    ui: &mut Ui,
    rc: Rect,
    value: &str,
    fill: Color32,
    ltr: bool,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> Response {
    // `fill`: the surface it sits on (kept for its callers; the read-only look has its own).
    let _ = fill;
    readonly_with_icon(ui, rc, value, ltr, id, None)
}

/// [`readonly_field`] holding a file name, after its type's icon (the shared file icons).
pub fn readonly_file(
    ui: &mut Ui,
    rc: Rect,
    name: &str,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> Response {
    let icon = (!name.is_empty()).then_some(crate::fileicons::Kind::File(name));
    readonly_with_icon(ui, rc, name, true, id, icon)
}

/// [`readonly_field`] greyed, as a box that can't be used now looks (Download File Info's
/// folder while "Remember this path" holds it), its value still selected and copied.
pub fn readonly_greyed(
    ui: &mut Ui,
    rc: Rect,
    value: &str,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> Response {
    readonly_box(ui, rc, value, true, id, None, FieldLook::Disabled)
}

fn readonly_with_icon(
    ui: &mut Ui,
    rc: Rect,
    value: &str,
    ltr: bool,
    id: impl std::hash::Hash + std::fmt::Debug,
    icon: Option<crate::fileicons::Kind>,
) -> Response {
    readonly_box(ui, rc, value, ltr, id, icon, FieldLook::ReadOnly)
}

/// The read-only box (D2527): its value can be selected but never changed, as Windows' read-only
/// text boxes (and GTK's, and macOS's) can. A click places a caret, a drag or Shift+arrows
/// select, a double-click selects the whole value, Tab into it selects it all; Ctrl+C and its
/// right-click menu (Copy, Select all) copy what is selected, or the whole value when nothing
/// is. A value cut with "..." shows whole once the box has the focus, so all of it can be
/// selected and copied.
fn readonly_box(
    ui: &mut Ui,
    rc: Rect,
    value: &str,
    ltr: bool,
    id: impl std::hash::Hash + std::fmt::Debug,
    icon: Option<crate::fileicons::Kind>,
    look: FieldLook,
) -> Response {
    field_frame(ui.painter(), rc, look);
    let p = ui.painter().clone();
    // From the field's leading edge (an English pen in its English rect).
    let mut e = rect(rc);
    if let Some(kind) = icon {
        let top = e.top() + ((e.height() - 16.0) / 2.0).floor();
        crate::fileicons::paint_at(ui, &p, kind, pos2(e.left() + 3.0, top), 16.0);
        e.min.x += crate::fileicons::INDENT - 2.0;
    }
    let text_id = widget_id(ui, ("readonly", id));
    // The whole box takes the pointer (the text fills only a strip inside it): a press there
    // gives the text the focus, a right-click opens its menu; first, so the text gets its own.
    let frame = ui.interact(rc, text_id.with("frame"), pointer_only());
    if frame.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
    }
    if frame.is_pointer_button_down_on() && !ui.memory(|m| m.has_focus(text_id)) {
        ui.memory_mut(|m| m.request_focus(text_id));
    }
    if frame.secondary_clicked()
        && let Some(at) = frame.interact_pointer_pos()
    {
        ui.data_mut(|d| d.insert_temp(text_id.with("readonly-menu"), at));
    }
    let area = rect(Rect::from_min_max(
        pos2(e.left() + 5.0, e.top()),
        pos2(e.right() - 4.0, e.bottom()),
    ));
    let color = if look == FieldLook::Disabled {
        EDIT_TEXT_DISABLED()
    } else {
        LIGHT_TEXT()
    };
    let line = SelectLine {
        area,
        baseline: baseline_in(e.top(), e.height()),
        value,
        shown: None,
        color,
        ltr,
        id: text_id,
    };
    let (resp, _, cut) = select_line(ui, &line);
    // Named for screen readers by its caption.
    name_from_caption(&resp);
    // Focused as every text box shows it: the accent along its bottom.
    if resp.has_focus() {
        focus_bottom(&p, rc);
    }
    if cut && !resp.has_focus() {
        resp.on_hover_text(value)
    } else {
        resp
    }
}

/// `s` without the isolates MDM wraps a value in to keep its direction apart from the text
/// around it ([`crate::i18n::ltr`], [`crate::i18n::isolate`]: LRI, RLI, FSI, PDI): the value
/// itself, for the clipboard. Only those: the older marks and overrides (U+200E/F, U+202A–202E)
/// can be part of the value (a file name holding a right-to-left override) and are copied as
/// they are.
pub fn without_isolates(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '\u{2066}'..='\u{2069}'))
        .collect()
}

/// The read-only value an off-screen test copy selects on its next draw (`/show
/// select-text:<part>[@<from>-<to>]`, for screenshots of a selection: nothing is clicked).
static SELECT_FOR_SHOT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Selects the read-only value holding `spec`'s part when it is next drawn (off-screen test
/// copies only): all of it, or the characters `<from>-<to>` after an `@`.
pub fn select_text_for_shot(spec: &str) {
    if crate::offscreen() {
        *SELECT_FOR_SHOT.lock().unwrap_or_else(|e| e.into_inner()) = Some(spec.to_owned());
    }
}

/// The selection [`select_text_for_shot`] asked for in `value` (once), in characters.
pub(crate) fn take_select_for_shot(value: &str) -> Option<(usize, usize)> {
    // Off-screen test copies only: no lock per line per frame anywhere else.
    if !crate::offscreen() {
        return None;
    }
    let mut want = SELECT_FOR_SHOT.lock().unwrap_or_else(|e| e.into_inner());
    let spec = want.as_deref()?;
    let (part, range) = spec.split_once('@').unwrap_or((spec, ""));
    if part.is_empty() || !value.to_lowercase().contains(part) {
        return None;
    }
    let n = value.chars().count();
    let range = range
        .split_once('-')
        .and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)))
        .map_or((0, n), |(a, b)| (a.min(n), b.min(n)));
    *want = None;
    Some(range)
}

/// One line of read-only text that can be selected and copied ([`select_line`]).
struct SelectLine<'a> {
    /// Where the line may show, on screen (it is clipped there).
    area: Rect,
    /// Its baseline (the last cap row), as [`text`] takes it.
    baseline: f32,
    /// The whole value: what is selected and copied.
    value: &'a str,
    /// What shows while it hasn't the focus, when not the value cut to fit with "..." at its
    /// end (a path cut in its middle).
    shown: Option<String>,
    color: Color32,
    /// Data that reads left to right in every language (an address, a path).
    ltr: bool,
    id: egui::Id,
}

/// The events a read-only text never takes: what would type, paste, cut, delete or undo (and
/// the input method's). Copy is answered by [`select_line`] itself.
fn edits_readonly_text(e: &egui::Event) -> bool {
    use egui::{Event, Key};
    match e {
        Event::Text(_)
        | Event::Paste(_)
        | Event::Cut
        | Event::Copy
        | Event::Ime(_)
        | Event::MiddleClickPaste { .. } => true,
        Event::Key { key, modifiers, .. } => {
            matches!(key, Key::Backspace | Key::Delete)
                || modifiers.command && matches!(key, Key::Z | Key::Y)
        }
        _ => false,
    }
}

/// The selection of the text `id` in `value`, as byte offsets (lo, hi); `None` when nothing is
/// selected.
fn selected_bytes(ctx: &egui::Context, id: egui::Id, value: &str) -> Option<(usize, usize)> {
    let r = selection_now(ctx, id)?;
    let n = value.chars().count();
    let (a, b) = (r.primary.index.0.min(n), r.secondary.index.0.min(n));
    let (lo, hi) = (a.min(b), a.max(b));
    let byte = |c: usize| value.char_indices().nth(c).map_or(value.len(), |(i, _)| i);
    (lo < hi).then(|| (byte(lo), byte(hi)))
}

/// What Copy copies from the read-only text `id`: its selection, or the whole value when
/// nothing is selected (a click on a value, then Ctrl+C).
fn readonly_copy(ctx: &egui::Context, id: egui::Id, value: &str) -> String {
    // Without the invisible marks that keep a size or a name's direction in a sentence.
    without_isolates(match selected_bytes(ctx, id, value) {
        Some((lo, hi)) => &value[lo..hi],
        None => value,
    })
}

/// A read-only text's right-click menu, for the access keys' test (app.rs).
#[cfg(test)]
pub fn readonly_text_menu() -> Vec<crate::chrome::MenuEntry<()>> {
    use crate::chrome::MenuEntry;
    readonly_entries(true)
        .into_iter()
        .map(|e| match e {
            MenuEntry::Item(l, _, en, on) => MenuEntry::Item(l, (), en, on),
            _ => MenuEntry::Sep,
        })
        .collect()
}

/// A read-only text's right-click menu (and Shift+F10's): Copy and Select all.
fn readonly_entries(any: bool) -> [crate::chrome::MenuEntry<bool>; 3] {
    use crate::chrome::MenuEntry;
    [
        MenuEntry::Item("&Copy", false, any, false),
        MenuEntry::Sep,
        MenuEntry::Item("Select &all", true, any, false),
    ]
}

/// The read-only text `resp`'s right-click menu ([`readonly_entries`]): opened at a
/// right-click or by Shift+F10, from the shared menu window (`chrome::popup`).
fn readonly_menu(resp: &Response, value: &str) {
    use crate::chrome::PopupResult;
    let ctx = resp.ctx.clone();
    let id = resp.id;
    let key = id.with("readonly-menu");
    if resp.secondary_clicked()
        && let Some(p) = resp.interact_pointer_pos()
    {
        ctx.data_mut(|d| d.insert_temp(key, p));
    }
    if resp.has_focus() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::F10))
    {
        ctx.data_mut(|d| d.insert_temp(key, resp.rect.left_bottom()));
    }
    let Some(at) = ctx.data(|d| d.get_temp::<Pos2>(key)) else {
        return;
    };
    let entries = readonly_entries(!value.is_empty());
    match crate::chrome::popup(
        &ctx,
        crate::chrome::MenuKind::Context,
        &format!("readonly-{id:?}"),
        at,
        &entries,
        &|_| None,
    ) {
        PopupResult::Open | PopupResult::Neighbor(_) => {}
        PopupResult::Chosen(select_all) => {
            ctx.data_mut(|d| d.remove::<Pos2>(key));
            if select_all {
                select_all_text(&ctx, id, value);
                ctx.memory_mut(|m| m.request_focus(id));
            } else {
                crate::copy_text(&ctx, readonly_copy(&ctx, id, value));
            }
        }
        PopupResult::Dismissed => ctx.data_mut(|d| d.remove::<Pos2>(key)),
    }
}

/// One line of read-only text that can be selected (D2527): egui's text box on the value
/// itself (a `&str`, which it never changes), with what a read-only box adds. Unfocused, a value
/// too long for `area` shows cut with "..." (the box's text is drawn clear under it, for the
/// pointer); focused, the whole value, scrolled to the caret. The response, the text's rect on
/// screen, and whether it shows cut.
fn select_line(ui: &mut Ui, line: &SelectLine<'_>) -> (Response, Rect, bool) {
    use egui::epaint::text::TextDirection;
    let ctx = ui.ctx().clone();
    let id = line.id;
    let value = line.value;
    let focused = ui.memory(|m| m.has_focus(id));
    let dir = if line.ltr {
        TextDirection::LeftToRight
    } else {
        direction_of(value)
    };
    let p = ui.painter().clone();
    // A line break shows as a space (as in [`text_fit`]); the value keeps it.
    let shown = line.shown.clone().unwrap_or_else(|| {
        let flat = value.replace("\r\n", " ").replace(['\n', '\r'], " ");
        ellipsize(&p, &tahoma(), &flat, line.area.width())
    });
    let cut = shown != value;
    // The galley's top where [`text`] puts it for this baseline.
    let lay = |s: &str, color: Color32| {
        let mut job = egui::text::LayoutJob::simple(s.to_owned(), tahoma(), color, f32::INFINITY);
        job.direction = dir;
        job.break_on_newline = false;
        p.layout_job(job)
    };
    let whole = lay(value, line.color);
    let asc = whole
        .rows
        .first()
        .map(|r| r.pos.y + r.row.glyphs.first().map_or(0.0, |g| g.pos.y))
        .unwrap_or(0.0);
    let top = (line.baseline + 1.0 - asc).round();
    let inner = Rect::from_min_max(
        pos2(line.area.left().round(), top),
        pos2(line.area.right().round(), top + whole.size().y.max(13.0)),
    );
    // Laid out from its left when longer than its room (as the text boxes, #1403); else at its
    // start (the right in a right-to-left interface).
    let overflows = whole.size().x > inner.width();
    let align = if overflows {
        egui::Align::LEFT
    } else {
        start_align()
    };
    // Its own drawing while it shows cut: the box's text goes clear.
    let veiled = cut && !focused;
    let ink = if veiled {
        Color32::TRANSPARENT
    } else {
        line.color
    };
    // Ctrl+C: what is selected, or all of it ([`readonly_copy`]), through MDM's own clipboard
    // (an off-screen run never touches it).
    let copy = focused && ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)));
    if copy {
        crate::copy_text(&ctx, readonly_copy(&ctx, id, value));
    }
    // What would change it never reaches it; kept for the rest of the window (access keys).
    let held: Vec<egui::Event> = if focused {
        ui.input_mut(|i| {
            let (held, rest): (Vec<egui::Event>, Vec<egui::Event>) = std::mem::take(&mut i.events)
                .into_iter()
                .partition(edits_readonly_text);
            i.events = rest;
            held
        })
    } else {
        Vec::new()
    };
    let before = selection_now(&ctx, id);
    let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, _wrap: f32| {
        let mut job =
            egui::text::LayoutJob::simple(buf.as_str().to_owned(), tahoma(), ink, f32::INFINITY);
        job.direction = dir;
        job.break_on_newline = false;
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let mut buf: &str = value;
    let te = egui::TextEdit::singleline(&mut buf)
        .id(id)
        .align(egui::Align2([align, egui::Align::TOP]))
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .font(tahoma())
        .text_color(ink)
        .layouter(&mut layouter)
        .return_key(None)
        .desired_width(inner.width());
    let shot_range = take_select_for_shot(value);
    if let Some((a, b)) = shot_range {
        let mut state = egui::text_edit::TextEditState::load(&ctx, id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(a),
                egui::text::CCursor::new(b),
            )));
        state.store(&ctx, id);
        ctx.memory_mut(|m| m.request_focus(id));
        ctx.data_mut(|d| d.insert_temp(id.with("shot-selection"), true));
        ctx.request_repaint();
    }
    let mut drawn = None;
    let resp = ui.put(inner, |ui: &mut Ui| {
        let out = te.show(ui);
        drawn = Some((out.galley.clone(), out.galley_pos));
        out.response.response
    });
    if !held.is_empty() {
        ui.input_mut(|i| i.events.extend(held));
    }
    keep_selection_on_right_click(&resp, false, before);
    // A double-click selects the whole value (egui's selects a word: a part of an address).
    if resp.double_clicked() {
        select_all_text(&ctx, id, value);
    }
    // A press on a value shown cut in its middle: the box under it holds the whole value, whose
    // characters there aren't the ones in sight, so it selects all of it (a caret would land
    // somewhere hidden). A value cut at its end shows its own start, where the caret lands.
    // (Shown cut at this pass's start, focused by the pointer during it.)
    if veiled && line.shown.is_some() && shot_range.is_none() && resp.has_focus() {
        select_all_text(&ctx, id, value);
    }
    // Tab into it selects it all, as into a text box (a click places the caret instead).
    if resp.gained_focus() && !ui.input(|i| i.pointer.any_down()) {
        let shot = ctx.data_mut(|d| d.remove_temp::<bool>(id.with("shot-selection")));
        if shot.is_none() {
            select_all_text(&ctx, id, value);
        }
    }
    let galley_rect = drawn
        .as_ref()
        .map(|(g, at)| Rect::from_min_size(*at, g.size()).intersect(inner))
        .unwrap_or(inner);
    // Its caret (egui draws one only in a text that can change): where the selection's moving
    // end is, steady, while the window has the keys.
    if resp.has_focus()
        && ui.input(|i| i.focused)
        && let Some((g, at)) = &drawn
        && let Some(r) = selection_now(&ctx, id)
    {
        let caret = egui::text_selection::text_cursor_state::cursor_rect(
            g,
            &r.primary,
            g.size().y.max(13.0),
        )
        .translate(at.to_vec2() - vec2(g.rect.left(), 0.0));
        let x = caret.center().x.round() + 0.5;
        if inner.expand(1.0).x_range().contains(x) {
            ui.painter().with_clip_rect(inner.expand(1.0)).line_segment(
                [pos2(x, inner.top()), pos2(x, inner.bottom())],
                Stroke::new(1.0, line.color),
            );
        }
    }
    let rect = if veiled {
        let g = lay(&shown, line.color);
        let left = if align == egui::Align::LEFT {
            inner.left()
        } else {
            inner.right() - g.size().x
        };
        paint_galley(&p, left, line.baseline, g, line.color)
    } else {
        galley_rect
    };
    readonly_menu(&resp, value);
    (resp, rect, cut)
}

/// A line of read-only text from English pen `x` to `right` (a value: an address, a size, a
/// status, an error) that can be selected and copied ([`select_line`]): cut with "..." to fit
/// and whole on hover while it hasn't the focus. `ltr`: data that reads left to right in every
/// language. Its rect on screen, and whether it shows cut.
#[allow(clippy::too_many_arguments)]
pub fn select_fit(
    ui: &mut Ui,
    x: f32,
    baseline: f32,
    s: &str,
    color: Color32,
    right: f32,
    ltr: bool,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> (Rect, bool) {
    select_fit_shown(
        ui,
        x,
        baseline,
        s,
        None,
        color,
        right,
        ltr,
        Named::Caption,
        id,
    )
}

/// [`select_fit`] with its name for screen readers given (`Some`: "Address", a helper's name),
/// or none (`None`: a line that says what it is, which no caption names).
#[allow(clippy::too_many_arguments)]
pub fn select_fit_named(
    ui: &mut Ui,
    x: f32,
    baseline: f32,
    s: &str,
    color: Color32,
    right: f32,
    ltr: bool,
    name: Option<&str>,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> (Rect, bool) {
    let named = name.map_or(Named::Nothing, Named::Given);
    select_fit_shown(ui, x, baseline, s, None, color, right, ltr, named, id)
}

/// The id of the [`select_fit`] line drawn with `id` in `ui`'s window (to forget its state,
/// [`TextStates`]).
pub fn select_fit_id(ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
    widget_id(ui, ("select-line", id))
}

/// The text boxes' states (caret, selection, scroll) a window that comes and goes keeps for its
/// lines, forgotten when it goes: egui keeps a text box's state for as long as the program
/// runs, and a window per download (progress) would leave one per line per download.
#[derive(Default)]
pub struct TextStates {
    ctx: Option<egui::Context>,
    ids: Vec<egui::Id>,
}

impl TextStates {
    /// Note the [`select_fit`] line drawn with `id` in `ui`'s window.
    pub fn keep(&mut self, ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug) {
        let id = select_fit_id(ui, id);
        if !self.ids.contains(&id) {
            self.ids.push(id);
        }
        if self.ctx.is_none() {
            self.ctx = Some(ui.ctx().clone());
        }
    }

    fn forget(&mut self) {
        if let Some(ctx) = self.ctx.take() {
            let ids = std::mem::take(&mut self.ids);
            ctx.data_mut(|d| {
                for id in ids {
                    d.remove::<egui::text_edit::TextEditState>(id);
                }
            });
        }
    }
}

impl Drop for TextStates {
    fn drop(&mut self) {
        self.forget();
    }
}

/// What a [`select_fit`] line is named for screen readers.
enum Named<'a> {
    /// The caption on its row ("Type:" before the value), if one was drawn there.
    Caption,
    Given(&'a str),
    Nothing,
}

/// [`select_fit`] for a path or an address: shortened in its middle while it hasn't the focus
/// ([`ellipsize_middle`]), so the file's name stays in sight.
#[allow(clippy::too_many_arguments)]
pub fn select_fit_middle(
    ui: &mut Ui,
    x: f32,
    baseline: f32,
    s: &str,
    color: Color32,
    right: f32,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> Rect {
    let shown = ellipsize_middle(ui.painter(), &tahoma(), s, (right - x).max(0.0));
    let named = Named::Caption;
    select_fit_shown(
        ui,
        x,
        baseline,
        s,
        Some(shown),
        color,
        right,
        true,
        named,
        id,
    )
    .0
}

#[allow(clippy::too_many_arguments)]
fn select_fit_shown(
    ui: &mut Ui,
    x: f32,
    baseline: f32,
    s: &str,
    shown: Option<String>,
    color: Color32,
    right: f32,
    ltr: bool,
    named: Named<'_>,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> (Rect, bool) {
    let area = rect(Rect::from_min_max(
        pos2(x, baseline - 12.0),
        pos2(right.max(x), baseline + 4.0),
    ));
    let line = SelectLine {
        area,
        baseline,
        value: s,
        shown,
        color,
        ltr,
        id: select_fit_id(ui, id),
    };
    let (resp, rect, cut) = select_line(ui, &line);
    // A read-only text box to a screen reader, which says its value: named by its caption on
    // the same row, or as asked.
    match named {
        Named::Caption => {
            if let Some(name) = caption_at(&resp.ctx, resp.rect, false) {
                self::name(&resp, &name);
            }
        }
        Named::Given(n) => self::name(&resp, n),
        Named::Nothing => {}
    }
    if cut && !resp.has_focus() {
        let _ = resp.on_hover_text(s);
    }
    (rect, cut)
}

pub fn edit_menu(resp: &Response, value: &mut String, masked: bool, multiline: bool) {
    use crate::chrome::PopupResult;
    use egui::text::{CCursor, CCursorRange};
    use egui::text_edit::TextEditState;
    let ctx = resp.ctx.clone();
    let id = resp.id;
    let key = id.with("edit-menu");
    // Paste is offered when the clipboard has text: asked as the menu opens, read off the
    // window's thread (clipboard.rs; read here at every frame, a clipboard owner that hung froze
    // the window, #661).
    let clip_key = key.with("clipboard");
    if resp.secondary_clicked()
        && let Some(p) = resp.interact_pointer_pos()
    {
        open_edit_menu(&ctx, id, p);
    }
    // Shift+F10 (the keyboard's way to a right-click menu) opens it under the box.
    if resp.has_focus() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::F10))
    {
        open_edit_menu(&ctx, id, lead_bottom(resp.rect));
    }
    let Some(at) = ctx.data(|d| d.get_temp::<Pos2>(key)) else {
        return;
    };
    let mut state = TextEditState::load(&ctx, id).unwrap_or_default();
    let n = value.chars().count();
    let (a, b) = state
        .cursor
        .char_range()
        .map(|r| {
            let (x, y) = (r.primary.index.0.min(n), r.secondary.index.0.min(n));
            (x.min(y), x.max(y))
        })
        .unwrap_or((n, n));
    let has = a < b;
    // Until the answer comes (a frame or two; never, from an owner that hung), what the
    // clipboard last held.
    let clip = ctx
        .data(|d| d.get_temp::<crate::clipboard::Ask>(clip_key))
        .and_then(crate::clipboard::answer)
        .unwrap_or_else(crate::clipboard::latest)
        .filter(|t| !t.is_empty());
    // egui's own undo history (Ctrl+Z uses it too).
    let mut undoer = state.undoer();
    let now = (state.cursor.char_range().unwrap_or_default(), value.clone());
    let entries = edit_entries(
        undoer.has_undo(&now),
        has && !masked,
        clip.is_some(),
        has,
        n > 0,
    );
    let cmd = match crate::chrome::popup(
        &ctx,
        crate::chrome::MenuKind::Context,
        &format!("edit-{id:?}"),
        at,
        &entries,
        &|_| None,
    ) {
        PopupResult::Open | PopupResult::Neighbor(_) => return,
        PopupResult::Dismissed => None,
        PopupResult::Chosen(c) => Some(c),
    };
    ctx.data_mut(|d| {
        d.remove::<Pos2>(key);
        d.remove::<crate::clipboard::Ask>(clip_key);
    });
    let Some(cmd) = cmd else { return };
    let byte = |c: usize| value.char_indices().nth(c).map_or(value.len(), |(i, _)| i);
    let (ba, bb) = (byte(a), byte(b));
    let caret = match cmd {
        EditCmd::Undo => {
            let Some((range, text)) = undoer.undo(&now).cloned() else {
                return;
            };
            *value = text;
            state.set_undoer(undoer);
            state.cursor.set_char_range(Some(range));
            state.store(&ctx, id);
            ctx.memory_mut(|m| m.request_focus(id));
            return;
        }
        // Each change an undo step of its own (Undo after the menu's Paste did nothing).
        EditCmd::Cut => {
            crate::copy_text(&ctx, value[ba..bb].to_owned());
            undoer.add_undo(&now);
            value.replace_range(ba..bb, "");
            (a, a)
        }
        EditCmd::Copy => {
            crate::copy_text(&ctx, value[ba..bb].to_owned());
            (a, b)
        }
        EditCmd::Paste => {
            // A single-line box takes one line; a list box keeps the lines.
            let text = clip.unwrap_or_default();
            let text = if multiline {
                text.replace("\r\n", "\n")
            } else {
                single_line(&text)
            };
            undoer.add_undo(&now);
            value.replace_range(ba..bb, &text);
            let end = a + text.chars().count();
            (end, end)
        }
        EditCmd::Delete => {
            undoer.add_undo(&now);
            value.replace_range(ba..bb, "");
            (a, a)
        }
        EditCmd::SelectAll => (0, value.chars().count()),
    };
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(caret.0),
        CCursor::new(caret.1),
    )));
    state.set_undoer(undoer);
    state.store(&ctx, id);
    ctx.memory_mut(|m| m.request_focus(id));
}

/// Opens the right-click menu of the text box `id` ([`edit_menu`]) at `p`.
fn open_edit_menu(ctx: &egui::Context, id: egui::Id, p: Pos2) {
    let key = id.with("edit-menu");
    // Paste is offered when the clipboard has text: asked as the menu opens (edit_menu).
    let ask = crate::clipboard::ask();
    ctx.data_mut(|d| {
        d.insert_temp(key, p);
        d.insert_temp(key.with("clipboard"), ask);
    });
}

/// The text box `id`'s selection (or caret), as egui keeps it.
fn selection_now(ctx: &egui::Context, id: egui::Id) -> Option<egui::text::CCursorRange> {
    egui::text_edit::TextEditState::load(ctx, id).and_then(|s| s.cursor.char_range())
}

/// A right-click in a text box keeps its selection when it lands on it, so the menu's Copy and
/// Cut act on it; elsewhere in the box it only moves the caret there, without selecting; and a
/// drag with the right button selects nothing. So Windows' boxes do, and GTK's and macOS's
/// (#1084). egui's TextEdit placed the caret at a press of any button: the right-click that
/// opened the menu dropped the selection it was for (Select all, then Copy, copied nothing).
/// `before`: the box's selection before its TextEdit saw this pass's pointer
/// ([`selection_now`]); `resp`: that TextEdit's; `around`: the pointer is on the box around the
/// text (its frame), whose press took the focus from the text, and egui drops the selection of
/// a box without the focus: the focus stays, and the selection.
fn keep_selection_on_right_click(
    resp: &Response,
    around: bool,
    before: Option<egui::text::CCursorRange>,
) {
    use egui::PointerButton::{Primary, Secondary};
    use egui::text::CCursorRange;
    let ctx = &resp.ctx;
    let (pressed, right) = ctx.input(|i| {
        let p = &i.pointer;
        let right = p.button_down(Secondary) || p.button_released(Secondary);
        (
            p.button_pressed(Secondary),
            right && !p.button_down(Primary),
        )
    });
    let on_text = resp.interact_pointer_pos().is_some();
    if !right || !(on_text || around) {
        return;
    }
    let refocus = !on_text && !resp.has_focus();
    if refocus {
        ctx.memory_mut(|m| m.request_focus(resp.id));
    }
    let Some(mut state) = egui::text_edit::TextEditState::load(ctx, resp.id) else {
        return;
    };
    let now = state.cursor.char_range();
    let kept = match (before, now) {
        _ if !on_text => before,
        // The press: on the selection (its ends included, so the box's empty part past the
        // text when the selection runs to its end) it stays; elsewhere, the caret where egui
        // put it, one place (not a word: a right press soon after a left click counts as a
        // double one).
        (Some(b), Some(n)) if pressed => {
            let (lo, hi) = (
                b.primary.index.min(b.secondary.index),
                b.primary.index.max(b.secondary.index),
            );
            if lo < hi && (lo..=hi).contains(&n.primary.index) {
                Some(b)
            } else {
                Some(CCursorRange::one(n.primary))
            }
        }
        _ if pressed => now,
        // Held or let go: as it was (egui dragged a selection with the right button too).
        _ => before,
    };
    if kept != now {
        state.cursor.set_char_range(kept);
        state.store(ctx, resp.id);
    }
    // Drawn again with the selection kept: this pass showed egui's caret (or the box without
    // its focus).
    if kept != now || refocus {
        ctx.request_discard("a right-click keeps a text box's selection");
    }
}

/// The whole text of the box `id` (`value`) selected, so what is typed next replaces it (a box
/// given the keys by its window as it opens, as Tab into a box does).
pub fn select_all_text(ctx: &egui::Context, id: egui::Id, value: &str) {
    let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(value.chars().count()),
        )));
    state.store(ctx, id);
}

/// A dark edit with right-aligned text (numbers, e.g. the Speed Limiter value).
pub fn edit_right(ui: &mut Ui, rc: Rect, value: &mut String, enabled: bool) -> Response {
    edit_frame(ui.painter(), rc, enabled);
    let color = if enabled {
        TEXT()
    } else {
        EDIT_TEXT_DISABLED()
    };
    let resp = edit_text_with(ui, rc, value, enabled, false, 5.0, color, end_align());
    // Its focus shows as every text box's does.
    edit_focus_line(ui, &resp, rc);
    resp
}

// ---- control states -------------------------------------------------------------------------

/// What a control shows this frame: at rest, under the pointer (hot), with the mouse button held
/// on it (pressed), with its list or menu open, or disabled. Every control takes its look from
/// one of these, so they all answer the pointer the same way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Normal,
    Hot,
    Pressed,
    Open,
    Disabled,
}

impl State {
    /// From the control's response this frame.
    pub fn of(resp: &Response, enabled: bool) -> Self {
        if !enabled {
            State::Disabled
        } else if resp.is_pointer_button_down_on() && resp.contains_pointer() {
            // Held, it looks pressed only while the pointer is on it (as in Windows: moved
            // off, it lets go without a click).
            State::Pressed
        } else if resp.hovered() {
            State::Hot
        } else {
            State::Normal
        }
    }

    /// Shown open while `open` (a combo's list, a drop-down's menu); a press still shows.
    pub fn open_if(self, open: bool) -> Self {
        if open && matches!(self, State::Normal | State::Hot) {
            State::Open
        } else {
            self
        }
    }
}

/// The fill of a part with no face of its own (a combo's arrow, a glyph button, a column
/// header) in `state`: none at rest, a tint under the pointer, a deeper one pressed or open.
/// Colours from `c`, a theme's variant (the active one: `crate::theme::colors()`).
pub fn subtle_fill(state: State, c: &crate::palette::Palette) -> Option<Color32> {
    match state {
        State::Hot => Some(c.subtle_hot),
        State::Pressed | State::Open => Some(c.subtle_pressed),
        _ => None,
    }
}

/// The blue highlight of a calendar's days and arrows (Win32's month calendar) in `state`:
/// a light accent tint under the pointer, a deeper one pressed (from `c`).
pub fn highlight_fill(state: State, c: &crate::palette::Palette) -> Option<Color32> {
    match state {
        State::Hot => Some(c.highlight_hot),
        State::Pressed | State::Open => Some(c.highlight_pressed),
        _ => None,
    }
}

/// Tints `zone` (a part already drawn at rest) with `tint` (none at rest: [`subtle_fill`]) and
/// draws its glyph again on top.
pub fn tint_part(p: &Painter, zone: Rect, tint: Option<Color32>, glyph: impl FnOnce(&Painter)) {
    if let Some(c) = tint {
        p.rect_filled(zone, crate::theme::metrics().part_radius, c);
        glyph(p);
    }
}

/// An editable or drop-list combo's arrow zone (inside its border, at the trailing edge).
fn combo_zone(rc: Rect) -> Rect {
    if rtl() {
        Rect::from_min_max(
            rc.min + vec2(1.0, 1.0),
            pos2(rc.left() + 20.0, rc.bottom() - 1.0),
        )
    } else {
        Rect::from_min_max(
            pos2(rc.right() - 20.0, rc.top() + 1.0),
            rc.max - vec2(1.0, 1.0),
        )
    }
}

/// A combo's chevron: 8 × 6 "v" at the arrow zone's left + 6, top + 8.
fn combo_chevron(p: &Painter, rc: Rect) {
    let arrow_left = if rtl() {
        rc.left() + 1.0
    } else {
        rc.right() - 1.0 - 19.0
    };
    let (cx, cy) = (arrow_left + 6.0, rc.top() + 8.0);
    p.line(
        vec![
            pos2(cx, cy + 0.5),
            pos2(cx + 4.0, cy + 4.5),
            pos2(cx + 8.0, cy + 0.5),
        ],
        Stroke::new(
            crate::theme::metrics().chevron_width,
            crate::theme::colors().combo_chevron,
        ),
    );
}

/// Combo frame. Dark: 1 px border (#8d8d8d, or #0078d4 when focused), 2 px white ring, dark
/// text area, white 19 px arrow zone with a grey chevron. Height 21.
pub fn combo_frame(p: &Painter, rc: Rect, focused: bool) {
    // A text box with the drop-down's chevron (an editable drop-down is one), in both themes.
    edit_frame(p, rc, true);
    if focused {
        focus_bottom(p, rc);
    }
    combo_chevron(p, rc);
}

/// Drop-list combo showing `value` (its list a [`drop_list`] of the caller's), with `icon` before
/// it when given (#2008: Download File Info's category, the one its [`drop_list_icons`] has for
/// it); returns the click response.
pub fn combo_icon(
    ui: &mut Ui,
    rc: Rect,
    value: &str,
    icon: Option<&ItemIcon>,
    id: &str,
) -> Response {
    let resp = ui.interact(rc, widget_id(ui, ("combo", id)), Sense::click());
    let resp = opener_click(ui, resp);
    expose_value(&resp, egui::Role::ComboBox, value, true);
    // A drop-down list is drawn as Windows 11 draws them (and as combo_light does): a button's
    // face, its state across the whole of it, focus shown as a button's.
    dropdown_frame_light(ui.painter(), rc, State::of(&resp, true));
    combo_chevron(ui.painter(), rc);
    show_focus(ui, &resp, rc.shrink(2.0));
    let room = if let Some(icon) = icon {
        item_icon(ui, ui.painter(), icon, face_icon_rect(rc), TEXT(), true);
        ITEM_ICON_ROOM
    } else {
        0.0
    };
    // Short of the arrow zone: a longer value ends in "..." and shows whole on hover.
    let shown = ellipsize(
        ui.painter(),
        &tahoma(),
        value,
        rc.width() - 5.0 - 22.0 - room,
    );
    text_start(
        ui.painter(),
        tahoma(),
        lead(rc) + (FACE_LEAD + room) * fwd(),
        rc.top() + 13.0,
        &shown,
        TEXT(),
    );
    if shown != value {
        resp.on_hover_text(value)
    } else {
        resp
    }
}

/// Editable combo (Add URL "Address", Save As): frame + edit child at +3,+3 .. right−20 (the
/// arrow zone at the trailing edge).
/// Its blue focus border while its box has the keyboard focus.
pub fn combo_edit(ui: &mut Ui, rc: Rect, value: &mut String) -> Response {
    // The frame goes under the box, so it is drawn first, with the box's focus as last frame
    // left it (a change repaints at once).
    let key = widget_id(ui, ("combo-edit-focus", rc.min.x as i32, rc.min.y as i32));
    let was = ui.data(|d| d.get_temp::<bool>(key).unwrap_or(false));
    combo_frame(ui.painter(), rc, was);
    let child = if rtl() {
        Rect::from_min_max(pos2(rc.left() + 20.0, rc.top()), rc.max - vec2(3.0, 0.0))
    } else {
        Rect::from_min_max(
            rc.min + vec2(3.0, 0.0),
            pos2(rc.right() - 20.0, rc.bottom()),
        )
    };
    let resp = edit_text(ui, child, value, true, false, 2.0);
    // Read before the data lock: has_focus asks the context too, and inside it hung the app
    // the moment the box took the focus (0.2.2: Add URL froze as it opened).
    let focused = resp.has_focus();
    if focused != was {
        ui.data_mut(|d| d.insert_temp(key, focused));
        ui.ctx().request_repaint();
    }
    resp
}

/// The arrow zone of an editable combo (`combo_edit`, at the trailing edge): a click on it
/// opens the combo's drop list (`drop_list`); it shows hot, pressed, and pressed while `open`.
pub fn combo_arrow(ui: &mut Ui, rc: Rect, id: &str, open: bool) -> Response {
    let zone = combo_zone(rc);
    let resp = ui.interact(zone, widget_id(ui, ("combo-arrow", id)), pointer_only());
    let resp = opener_click(ui, resp);
    let state = State::of(&resp, true).open_if(open);
    let c = crate::theme::colors();
    let tint = match state {
        State::Hot => Some(c.combo_arrow_hot),
        State::Pressed | State::Open => Some(c.combo_arrow_pressed),
        _ => None,
    };
    tint_part(ui.painter(), zone, tint, |p| combo_chevron(p, rc));
    resp
}

/// [`keep_keys`] for a box that is typed in (an editable combo's, as Save As and Address): Left
/// and Right are its caret's and Up / Down its history's, `escape` closes its drop list. A box
/// is drawn first and `keep_keys` called after it, which *replaces* the keys the box asked
/// egui to leave it: with `horizontal` false, Left / Right in Save As moved the focus to the
/// control beside it ("..." and the like) instead of the caret to the next character.
pub fn keep_edit_keys(ui: &Ui, resp: &Response, escape: bool) {
    keep_keys(ui, resp, true, true, escape);
}

/// The keys that open an editable combo's drop list while its box has the focus: Alt+Down or
/// F4, as Windows' combo boxes.
/// Up / Down in an editable drop-down's box (the list closed): the next / previous of its
/// `n` items, as Windows' editable combos step through theirs. `current`: the one the box
/// shows, if any. Returns the item to put in the box.
pub fn history_keys(ui: &Ui, edit: &Response, n: usize, current: Option<usize>) -> Option<usize> {
    if !edit.has_focus() || n == 0 {
        return None;
    }
    keep_keys(ui, edit, false, true, false);
    if take_key(ui, egui::Key::ArrowDown) {
        Some(current.map_or(0, |c| (c + 1).min(n - 1)))
    } else if take_key(ui, egui::Key::ArrowUp) {
        Some(current.map_or(0, |c| c.saturating_sub(1)))
    } else {
        None
    }
}

/// Text pasted into a one-line box: a trailing line break dropped, line breaks and tabs inside
/// it one space each, other control characters out ("url\r\n" was "url" and two spaces).
pub fn single_line(text: &str) -> String {
    let t = text.trim_end_matches(['\r', '\n']);
    let t = t.replace("\r\n", " ").replace(['\r', '\n', '\t'], " ");
    t.chars().filter(|c| !c.is_control()).collect()
}

pub fn combo_keys(ui: &mut Ui, edit: &Response) -> bool {
    edit.has_focus()
        && ui.input_mut(|i| {
            i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowDown)
                || i.consume_key(egui::Modifiers::NONE, egui::Key::F4)
        })
}

/// An editable combo's drop list under `anchor`: `items` newest first, or `empty` greyed when
/// there are none. A window of its own, as the menus are (`chrome::popup`), so a list longer
/// than the dialog is never cut off, and the arrow keys, Enter and Escape work in it. Returns the
/// index picked; `open` turns false on a pick, on Escape or on a click anywhere else.
pub fn drop_list(
    ui: &mut Ui,
    id: &str,
    anchor: Rect,
    items: &[String],
    empty: &str,
    open: &mut bool,
) -> Option<usize> {
    drop_list_icons(ui, id, anchor, items, &[], empty, open)
}

/// [`drop_list`] whose items start with `icons` (one per item, by index; none past its end):
/// Download File Info's categories (#2008).
pub fn drop_list_icons(
    ui: &mut Ui,
    id: &str,
    anchor: Rect,
    items: &[String],
    icons: &[ItemIcon],
    empty: &str,
    open: &mut bool,
) -> Option<usize> {
    use crate::chrome::{MenuEntry, PopupResult, label};
    // A menu label: long addresses shortened in the middle, "&" kept as text (not an access key).
    let shown = |t: &str| {
        let n = t.chars().count();
        let short: String = if n > 72 {
            t.chars()
                .take(36)
                .chain(std::iter::once('\u{2026}'))
                .chain(t.chars().skip(n - 35))
                .collect()
        } else {
            t.to_owned()
        };
        label(&short.replace('&', "&&"))
    };
    let entries: Vec<MenuEntry<usize>> = if items.is_empty() {
        vec![MenuEntry::Item(label(empty), usize::MAX, false, false)]
    } else {
        items
            .iter()
            .take(crate::settings::HISTORY)
            .enumerate()
            .map(|(i, t)| MenuEntry::Item(shown(t), i, true, false))
            .collect()
    };
    // Under the box, its leading edge on the box's, its rows lined up with the box's text.
    let menu = crate::chrome::popup_list(ui.ctx(), &format!("drop-{id}"), anchor, &entries, &|i| {
        icons.get(*i).cloned()
    });
    match menu {
        PopupResult::Chosen(i) => {
            *open = false;
            Some(i)
        }
        PopupResult::Dismissed => {
            *open = false;
            None
        }
        PopupResult::Open | PopupResult::Neighbor(_) => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Normal,
    Default,
    Disabled,
    /// The one answer a window recommends (the default too), filled with the accent as Windows
    /// 11's accent buttons: the first start's "Yes, download them".
    Accent,
}

/// Push button: #333333 fill, 1 px rounded (r 4) border by state, text centred with its
/// baseline at top+14 (h 21) or top+13 (h 19). `mnemonic` underlines that char index.
pub fn button(
    ui: &mut Ui,
    rc: Rect,
    label: &str,
    kind: ButtonKind,
    focus_rect: bool,
    mnemonic: Option<usize>,
) -> Response {
    // The label is translated here (M16); a mnemonic index points into the English text only,
    // and becomes the "&" form every button uses.
    let translated = crate::i18n::t(label);
    let label = match mnemonic.filter(|_| translated == label) {
        Some(i) => {
            let at = label.char_indices().nth(i).map_or(label.len(), |(b, _)| b);
            format!("{}&{}", &label[..at], &label[at..])
        }
        None => translated.to_owned(),
    };
    button_face(ui, rc, &label, kind, focus_rect)
}

/// A [`button`] whose label is translated and laid out already ([`fit_button_row`]'s, which may
/// hold a line break).
pub fn button_shown(ui: &mut Ui, rc: Rect, shown: &str, kind: ButtonKind) -> Response {
    button_face(ui, rc, shown, kind, false)
}

/// A row of buttons laid out from their translated labels alone, from English x `from` to `to`
/// (left to right in English, mirrored on screen in a right-to-left language), `gap` apart.
#[derive(Clone, Debug, PartialEq)]
pub struct FitRow {
    /// Each button's English (x, width), in the order given.
    pub places: Vec<(f32, f32)>,
    /// Each label as shown, translated: on two lines (a `\n`) where the row needed it.
    pub labels: Vec<String>,
    /// The buttons' height: 25, or 34 when a label takes two lines.
    pub height: f32,
}

/// [`FitRow`] for the English `labels`: every label whole. Each button is as wide as its label
/// and the usual room (73 px at least, Windows' button), the room left over shared out evenly.
/// When the labels don't fit side by side, the ones that save the most go on two lines, broken
/// where the wider line is narrowest ([`fit_lines`]), and the row is taller; only a row that
/// still doesn't fit has its labels cut with "..." (whole on hover).
pub fn fit_button_row(p: &Painter, labels: &[&str], from: f32, to: f32, gap: f32) -> FitRow {
    const PAD: f32 = 16.0;
    const LEAST: f32 = 73.0;
    let n = labels.len();
    let shown: Vec<String> = labels
        .iter()
        .map(|l| crate::i18n::t(l).replace('&', ""))
        .collect();
    let room = to - from - gap * n.saturating_sub(1) as f32;
    let need = |t: &str| (text_width(p, t) + PAD).ceil().max(LEAST);
    let mut widths: Vec<f32> = shown.iter().map(|t| need(t)).collect();
    let mut lines: Vec<String> = shown.clone();
    // Two lines where they save the most, until the row fits.
    let mut two: Vec<(usize, f32, String)> = shown
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let split = fit_lines(p, tahoma(), t, text_width(p, t) - 1.0);
            let [a, b] = &split[..] else { return None };
            let w = need(a).max(need(b));
            (w < widths[i]).then(|| (i, w, format!("{a}\n{b}")))
        })
        .collect();
    two.sort_by(|a, b| (widths[b.0] - b.1).total_cmp(&(widths[a.0] - a.1)));
    for (i, w, l) in two {
        if widths.iter().sum::<f32>() <= room {
            break;
        }
        widths[i] = w;
        lines[i] = l;
    }
    let total: f32 = widths.iter().sum();
    if total > room {
        // Still too long: each narrowed alike, its label cut ("..." on the button).
        let k = room / total;
        widths.iter_mut().for_each(|w| *w = (*w * k).floor());
    } else {
        let extra = ((room - total) / n.max(1) as f32).floor();
        widths.iter_mut().for_each(|w| *w += extra);
        // What the whole pixels leave over goes to the first: the row spans `from` to `to`.
        if let Some(first) = widths.first_mut() {
            *first += room - total - extra * n as f32;
        }
    }
    // The last one ends at `to`.
    let mut places = Vec::with_capacity(n);
    let mut x = to - widths.iter().sum::<f32>() - gap * n.saturating_sub(1) as f32;
    for w in &widths {
        places.push((x, *w));
        x += w + gap;
    }
    let height = if lines.iter().any(|l| l.contains('\n')) {
        34.0
    } else {
        25.0
    };
    FitRow {
        places,
        labels: lines,
        height,
    }
}

/// A button's rect `rc` widened to the left (its right edge stays: a button against the right
/// side, with room before it) to fit its translated `label` whole, with the room [`button`]
/// keeps inside the border, at most to `max_width`. English labels fit IDM's buttons, so
/// English never changes; a label that would still not fit ends in "..." and shows whole on
/// hover, as on every button. (A row of buttons: [`buttons_from_left`], [`buttons_to_right`].)
pub fn button_rect_for(p: &Painter, rc: Rect, label: &str, max_width: f32) -> Rect {
    let w = button_fit_width(p, label, rc.width(), max_width);
    // Widened in English, where its right edge stays; on screen in RTL its left edge stays and
    // it widens to the right, into the room before it (`rect` is its own inverse).
    let english = rect(rc);
    rect(Rect::from_min_max(
        pos2(english.right() - w, english.top()),
        english.max,
    ))
}

/// How wide a [`button`] must be for its translated `label` to show whole, with the room it
/// keeps inside its border: at least `min` (its English width: English labels fit it, so English
/// never changes), at most `max` (past it the label ends in "..." and shows whole on hover, as on
/// every button).
pub fn button_fit_width(p: &Painter, label: &str, min: f32, max: f32) -> f32 {
    label_width(p, label, min).clamp(min, max.max(min))
}

/// The English x where the translated `caption` of a checkbox whose glyph is at English x `x`
/// ends ([`checkbox_light_until`]'s caption starts 16 px after its glyph): what a control after
/// it may come up to.
pub fn checkbox_caption_end(p: &Painter, x: f32, caption: &str) -> f32 {
    x + 16.0 + text_width(p, crate::i18n::t(caption))
}

/// `s` in one line where it is no wider than `room` px in `font`, else in two, broken where the
/// wider of the two is narrowest: at a space, after a slash or a hyphen, or between two
/// characters of Chinese or Japanese (a title given a second line where a control beside it
/// needs the room). Still one line where it has no such place.
pub fn fit_lines(p: &Painter, font: FontId, s: &str, room: f32) -> Vec<String> {
    let width = |t: &str| text_width_font(p, font.clone(), t);
    if width(s) <= room {
        return vec![s.to_owned()];
    }
    let g: Vec<(usize, &str)> = s.grapheme_indices(true).collect();
    let mut best: Option<(f32, String, String)> = None;
    for k in 1..g.len() {
        let (at, here) = g[k];
        let before = g[k - 1].1;
        let first = |gr: &str| gr.chars().next().unwrap_or(' ');
        let (a, b) = if before == " " {
            (&s[..g[k - 1].0], &s[at..])
        } else if here != " "
            && (before == "/"
                || before == "-"
                || ((cjk(first(before)) || cjk(first(here))) && !here.chars().all(no_line_start)))
        {
            (&s[..at], &s[at..])
        } else {
            continue;
        };
        let (a, b) = (a.trim_end(), b.trim_start());
        if a.is_empty() || b.is_empty() {
            continue;
        }
        let w = width(a).max(width(b));
        if best.as_ref().is_none_or(|(bw, ..)| w < *bw) {
            best = Some((w, a.to_owned(), b.to_owned()));
        }
    }
    match best {
        Some((_, a, b)) => vec![a, b],
        None => vec![s.to_owned()],
    }
}

/// How wide a [`combo_light`] must be for each of its translated `items` to show whole before
/// its chevron (the widest decides, so the box keeps its size as the choice changes): at least
/// `min` (its English width: English items fit it, so English never changes), at most `max`
/// (past it the choice ends in "..." and shows whole on hover, as before).
pub fn combo_fit_width(p: &Painter, items: &[&str], min: f32, max: f32) -> f32 {
    let widest = items
        .iter()
        .map(|item| text_width_font(p, tahoma(), crate::i18n::t(item)))
        .fold(0.0, f32::max);
    // combo_light's room for its label: 5 px before it, 19 px for the chevron after it.
    (widest + 5.0 + 19.0).ceil().clamp(min, max.max(min))
}

/// The width a [`button`] `english` px wide wants for its translated `label`: the label and the
/// room inside the border; no wider than `english` where the label shows whole in it (a label
/// that fits as tightly as some English ones do keeps the button as it is), and narrower where the
/// label needs less.
fn label_width(p: &Painter, label: &str, english: f32) -> f32 {
    let shown = crate::i18n::t(label).replace('&', "");
    let text = text_width(p, &shown);
    let want = (text + 4.0 + 12.0).ceil();
    // Whole on the button as it is ([`fit_label`]): it stays.
    if text <= english - 4.0 {
        want.min(english)
    } else {
        want
    }
}

/// A row of [`button`]s laid out for their translated labels, `gap` apart, the first starting
/// at English x `left`: each `(label, English width)` as wide as [`button_fit_width`] says (at
/// most `max`). Their English (x, width) in the order given, for [`r`]; in English every button
/// keeps its place.
pub fn buttons_from_left(
    p: &Painter,
    left: f32,
    gap: f32,
    buttons: &[(&str, f32)],
    max: f32,
) -> Vec<(f32, f32)> {
    let mut x = left;
    buttons
        .iter()
        .map(|(label, min)| {
            let w = button_fit_width(p, label, *min, max);
            let at = (x, w);
            x += w + gap;
            at
        })
        .collect()
}

/// [`buttons_from_left`] for a row that ends at English x `right` (the last button's right
/// edge): it grows to the left.
pub fn buttons_to_right(
    p: &Painter,
    right: f32,
    gap: f32,
    buttons: &[(&str, f32)],
    max: f32,
) -> Vec<(f32, f32)> {
    let mut x = right + gap;
    let mut out: Vec<(f32, f32)> = buttons
        .iter()
        .rev()
        .map(|(label, min)| {
            let w = button_fit_width(p, label, *min, max);
            x -= gap + w;
            (x, w)
        })
        .collect();
    out.reverse();
    out
}

/// A row of [`button`]s at their English places, `(label, English x, English width)` from left
/// to right (IDM's rows, their gaps not all alike), laid out for their translated labels: the row
/// keeps its right end, and starts no further left than English x `from` (what is beside it).
/// Each button is as wide as [`button_fit_width`] says (at most `max`), widening to the left; one
/// that comes closer than `gap` to the one before it (its English gap, if smaller) pushes it left,
/// and one pushed past `from` pushes those after it back right, each moved no further than it
/// must. When the row would not fit, the buttons wider than their label needs give back that room
/// first (to their label, at least 73 px, Windows' button), then the widest are narrowed, their
/// labels cut with "..." (whole on hover). Their English (x, width) in the order given, for
/// [`r`]; in English every button keeps its place. ([`button_row_from_left`]: a row that keeps
/// its left end.)
pub fn button_row(
    p: &Painter,
    buttons: &[(&str, f32, f32)],
    gap: f32,
    from: f32,
    max: f32,
) -> Vec<(f32, f32)> {
    let row: Vec<(f32, f32, f32)> = buttons
        .iter()
        .map(|(label, x, w)| (*x, *w, label_width(p, label, *w)))
        .collect();
    place_row(&row, gap, from, max)
}

/// [`button_row`] for a row that keeps its left end and ends no further right than English x
/// `to`: its buttons widen to the right.
pub fn button_row_from_left(
    p: &Painter,
    buttons: &[(&str, f32, f32)],
    gap: f32,
    to: f32,
    max: f32,
) -> Vec<(f32, f32)> {
    // The same row seen in a mirror (x → −x): its left end becomes the right one.
    let mirrored: Vec<(f32, f32, f32)> = buttons
        .iter()
        .rev()
        .map(|(label, x, w)| (-(x + w), *w, label_width(p, label, *w)))
        .collect();
    place_row(&mirrored, gap, -to, max)
        .into_iter()
        .rev()
        .map(|(x, w)| (-(x + w), w))
        .collect()
}

/// [`button_row`]'s arithmetic: each button's English (x, width) and the width its label needs.
fn place_row(row: &[(f32, f32, f32)], gap: f32, from: f32, max: f32) -> Vec<(f32, f32)> {
    let n = row.len();
    if n == 0 {
        return Vec::new();
    }
    // Each at least `gap` (or its English gap) from the next.
    let gaps: Vec<f32> = (1..n)
        .map(|i| (row[i].0 - (row[i - 1].0 + row[i - 1].1)).min(gap))
        .collect();
    // As wide as the label needs, never narrower than in English.
    let mut widths: Vec<f32> = row
        .iter()
        .map(|&(_, w, fit)| fit.clamp(w, max.max(w)))
        .collect();
    // Too long for its room even side by side: the overflow taken back one pixel at a time,
    // first from the room labels don't need (down to their label, or 73 px), then from the widest
    // of the widened buttons (down to their English width).
    let right = row[n - 1].0 + row[n - 1].1;
    let room = right - from - gaps.iter().sum::<f32>();
    // Never narrower than this: its English width, or less where its label needs less (73 px
    // at least, Windows' button).
    let least: Vec<f32> = row
        .iter()
        .map(|&(_, w, fit)| w.min(fit.max(73.0)))
        .collect();
    // What its label needs (at least `least`).
    let needs: Vec<f32> = row
        .iter()
        .zip(&least)
        .map(|(&(_, _, fit), &l)| fit.max(l))
        .collect();
    let mut over = (widths.iter().sum::<f32>() - room).ceil();
    // The button with the most room above `low` (or the widest with some), if any; the last
    // first when alike.
    let most = |widths: &[f32], low: &[f32], by_width: bool| -> Option<usize> {
        (0..n)
            .filter(|&i| widths[i] - low[i] >= 1.0)
            .max_by(|&a, &b| {
                let key = |i: usize| {
                    if by_width {
                        widths[i]
                    } else {
                        widths[i] - low[i]
                    }
                };
                key(a).total_cmp(&key(b)).then(a.cmp(&b))
            })
    };
    while over > 0.0 {
        let Some(i) = most(&widths, &needs, false).or_else(|| most(&widths, &least, true)) else {
            break;
        };
        widths[i] -= 1.0;
        over -= 1.0;
    }
    // From the right end: each keeps its English right edge while it can, else stands its gap
    // before the next.
    let mut xs = vec![0.0; n];
    let mut limit = f32::INFINITY;
    for i in (0..n).rev() {
        xs[i] = (row[i].0 + row[i].1).min(limit) - widths[i];
        if i > 0 {
            limit = xs[i] - gaps[i - 1];
        }
    }
    // Then from `from`: those pushed past it come back right, as little as they must.
    let mut least_x = from;
    for i in 0..n {
        xs[i] = xs[i].max(least_x);
        least_x = xs[i] + widths[i] + gaps.get(i).copied().unwrap_or(0.0);
    }
    xs.into_iter().zip(widths).collect()
}

/// A lone [`button`] at English `x`, `w` wide, widened for its translated `label` around its
/// centre, between English x `from` and `to` (what is beside it), moved inwards where it would
/// reach either. Its English (x, width); in English, its place.
pub fn button_around(p: &Painter, label: &str, x: f32, w: f32, from: f32, to: f32) -> (f32, f32) {
    let width = button_fit_width(p, label, w, (to - from).max(w));
    let left = (x + (w - width) / 2.0).floor();
    (left.min(to - width).max(from), width)
}

/// Of a button's labels in turn (Pause and Resume), the one whose translation is the widest: the
/// one to lay the button out for, so it keeps its size as its label changes.
pub fn widest_label<'a>(p: &Painter, labels: &[&'a str]) -> &'a str {
    labels
        .iter()
        .copied()
        .max_by(|a, b| {
            let shown_width = |l: &str| text_width(p, &crate::i18n::t(l).replace('&', ""));
            shown_width(a).total_cmp(&shown_width(b))
        })
        .unwrap_or("")
}

/// `label` as it fits on a button `rc`: whole, or cut with "..." (true) when it would reach the
/// border (English labels fit IDM's buttons, so English never changes).
fn fit_label(p: &Painter, label: &str, rc: Rect) -> (String, bool) {
    let room = rc.width() - 4.0;
    if text_width(p, label) <= room {
        (label.to_owned(), false)
    } else {
        (ellipsize(p, &tahoma(), label, room), true)
    }
}

/// Classic sunken 13 × 13 checkbox with its caption 5 px to the right (baseline box top + 10).
pub fn checkbox(
    ui: &mut Ui,
    box_min: Pos2,
    checked: &mut bool,
    caption: &str,
    enabled: bool,
) -> Response {
    checkbox_until(ui, box_min, checked, caption, enabled, None)
}

/// A checkbox's caption drawn apart from it (two lines, a paragraph) in English `caption`: a
/// click on it ticks the box too, as on a caption the box draws itself.
pub fn caption_click(
    ui: &mut Ui,
    caption: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    checked: &mut bool,
    enabled: bool,
) -> Response {
    let sense = if enabled {
        pointer_only()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(rect(caption), widget_id(ui, ("caption", id)), sense);
    pass_focus_on(ui, &resp, enabled);
    if resp.clicked() {
        *checked = !*checked;
    }
    resp
}

/// [`checkbox`] whose caption also stops before English x `until` (a control after it).
pub fn checkbox_until(
    ui: &mut Ui,
    box_min: Pos2,
    checked: &mut bool,
    caption: &str,
    enabled: bool,
    until: Option<f32>,
) -> Response {
    // Windows 11's check box in both themes (dark mode drew a classic white 3-D box beside the
    // Windows 11 ones of the same window).
    checkbox_light_until(
        ui,
        box_min,
        checked,
        crate::i18n::t(caption),
        enabled,
        until,
    )
}

/// The gap a check box at English `x` leaves in a group box's top line for its caption (English
/// pixels): IDM's measured end (`english_end`) in English, else 2 px past the translated caption
/// (`light`: a [`checkbox_light`], caption at +16; else a [`checkbox`], at +18).
pub fn caption_gap(
    p: &Painter,
    x: f32,
    english_end: f32,
    caption: &str,
    light: bool,
) -> (f32, f32) {
    let shown = crate::i18n::t(caption);
    if shown == caption {
        return (x, english_end);
    }
    // Every check box's caption starts 16 px after it (`light`: kept for its callers).
    let _ = light;
    let lead = 16.0;
    (x, x + lead + text_width(p, shown) + 2.0)
}

/// Group box frame (`rc` on screen) with a gap in its top line for a checkbox caption (`gap` =
/// English x range, inclusive pixels).
pub fn group_box(p: &Painter, rc: Rect, gap: Option<(f32, f32)>) {
    let (l, t, rr, b) = (rc.left(), rc.top(), rc.right() - 1.0, rc.bottom() - 1.0);
    let gap = gap.map(|(g0, g1)| {
        let (a, b) = (mcol(g0), mcol(g1));
        (a.min(b), a.max(b))
    });
    match gap {
        Some((g0, g1)) => {
            hline(p, l, g0 - 1.0, t, GROUP_LINE());
            hline(p, g1 + 1.0, rr, t, GROUP_LINE());
        }
        None => hline(p, l, rr, t, GROUP_LINE()),
    }
    vline(p, l, t, b, GROUP_LINE());
    vline(p, rr, t, b, GROUP_LINE());
    hline(p, l, rr, b, GROUP_LINE());
}

/// The 22 × 21 "+" / "..." buttons.
pub fn small_button(ui: &mut Ui, rc: Rect, glyph: &str) -> Response {
    button(ui, rc, glyph, ButtonKind::Normal, false, None)
}

// ---- light dialogs (Speed Limiter, Scheduler, Options) ------------------------------------
// notes/ui-spec/scheduler-and-misc.md "Light dialog control styles".

crate::theme::themed! {
    /// The "light dialogs" (Options, Scheduler, File Properties…): IDM draws them light in both
    /// modes; here they follow the mode, dark the dark dialogs' colours.
    pub LIGHT_BG => window;
    pub LIGHT_TEXT => text;
    pub LIGHT_DISABLED => text_disabled;
    /// A text box's or a list's inside.
    pub FIELD => field;
    /// A list's or a box's outline.
    pub FIELD_EDGE => list_frame;
    /// Grid lines between a list's rows, and header dividers.
    pub GRID => grid;
    pub HEADER_LINE => header_line;
    /// Etched separators: the shadow line and the highlight beside it.
    pub ETCH_SHADOW => etch_shadow;
    pub ETCH_LIGHT => etch_light;
    /// A selected row in a focused list ([`row_list`]; the download list's colours), white
    /// text on it.
    pub ROW_SELECTED => selection;
    /// Text that opens something ([`link`]).
    pub LINK => link;
    /// A selected row in a list without the focus.
    pub SELECTED_INACTIVE => selection_inactive;
    /// Error text.
    pub ERROR => error;
    /// Secondary text (notes, sizes, versions).
    pub MUTED => muted;
    /// Success text (a matching checksum).
    pub SUCCESS => success;
}

/// Light edit: the same Win11 border, white fill, black text.
pub fn edit_light(
    ui: &mut Ui,
    rc: Rect,
    value: &mut String,
    enabled: bool,
    align_right: bool,
) -> Response {
    edit_light_on(ui, rc, value, enabled, align_right, LIGHT_BG())
}

/// A whole number in `min..=max` typed in a box (the one number box of the dialogs): digits
/// only, no longer than `max` has; Up / Down step it by 1, Page Up / Down by 10; out of range,
/// its frame is red while typed and it comes back into range, visibly, when the box is left.
/// [`number_in`] reads it.
#[allow(clippy::too_many_arguments)]
pub fn number_field(
    ui: &mut Ui,
    rc: Rect,
    value: &mut String,
    min: u64,
    max: u64,
    enabled: bool,
    parent: Color32,
) -> Response {
    let _ = parent;
    edit_frame(ui.painter(), rc, enabled);
    let resp = number_text(ui, rc, value, min, max, enabled);
    let ok = value.parse::<u64>().is_ok_and(|n| (min..=max).contains(&n));
    if enabled && !ok {
        error_frame(ui.painter(), rc);
    }
    edit_focus_line(ui, &resp, rc);
    resp
}

/// A spin box (Windows 11's number box): a whole number in `min..=max` with its up and down
/// arrows inside the box's trailing end, one control (they were two buttons beside a box).
/// Typing, the keys and the range as [`number_field`]; the arrows step by 1, held they repeat.
#[allow(clippy::too_many_arguments)]
pub fn spin_box(
    ui: &mut Ui,
    rc: Rect,
    value: &mut String,
    min: u64,
    max: u64,
    enabled: bool,
    id: &str,
) -> Response {
    let (resp, step) = spin_frame(ui, rc, enabled, id, |ui, text| {
        number_text(ui, text, value, min, max, enabled)
    });
    if step != 0 {
        let n = value.parse::<i64>().unwrap_or(min as i64) + step as i64;
        *value = n.clamp(min as i64, max as i64).to_string();
    }
    let ok = value.parse::<u64>().is_ok_and(|n| (min..=max).contains(&n));
    if enabled && !ok {
        error_frame(ui.painter(), rc);
    }
    resp
}

/// A spin box's frame and arrows round `content` (its text, drawn in the room left of the
/// arrows: given that rect): the one look of every box with arrows (numbers, a letter, a
/// time). Returns the content's response and the arrows' step (+1, −1, 0).
pub fn spin_frame(
    ui: &mut Ui,
    rc: Rect,
    enabled: bool,
    id: &str,
    content: impl FnOnce(&mut Ui, Rect) -> Response,
) -> (Response, i32) {
    edit_frame(ui.painter(), rc, enabled);
    let zone = spin_zone(rc);
    let text = if rtl() {
        Rect::from_min_max(pos2(zone.right(), rc.top()), rc.max)
    } else {
        Rect::from_min_max(rc.min, pos2(zone.left(), rc.bottom()))
    };
    let resp = content(ui, text);
    let step = spin_arrows(ui, zone, enabled, id);
    edit_focus_line(ui, &resp, rc);
    (resp, step)
}

/// The arrows' place inside a spin box (on screen): its trailing 18 px within the border (the
/// leading ones in a right-to-left interface).
pub fn spin_zone(rc: Rect) -> Rect {
    if rtl() {
        Rect::from_min_max(
            pos2(rc.left() + 1.0, rc.top() + 1.0),
            pos2(rc.left() + 19.0, rc.bottom() - 1.0),
        )
    } else {
        Rect::from_min_max(
            pos2(rc.right() - 19.0, rc.top() + 1.0),
            pos2(rc.right() - 1.0, rc.bottom() - 1.0),
        )
    }
}

/// A plain line of text in a box drawn by its caller (a spin box's letter): the text boxes'
/// typing, caret and menu without a frame of its own.
pub fn field_text(ui: &mut Ui, rc: Rect, value: &mut String, enabled: bool) -> Response {
    let color = if enabled {
        LIGHT_TEXT()
    } else {
        LIGHT_DISABLED()
    };
    edit_text_with(ui, rc, value, enabled, false, 5.0, color, start_align())
}

/// A number box's text and keys: digits only, no longer than `max` has; Up / Down step it by 1,
/// Page Up / Down by 10; left, it comes back into `min..=max`.
fn number_text(
    ui: &mut Ui,
    rc: Rect,
    value: &mut String,
    min: u64,
    max: u64,
    enabled: bool,
) -> Response {
    let resp = field_text(ui, rc, value, enabled);
    value.retain(|c| c.is_ascii_digit());
    value.truncate(max.to_string().len());
    if resp.has_focus() {
        keep_keys(ui, &resp, false, true, false);
        let n = value.parse::<u64>().unwrap_or(min) as i64;
        let step = if take_key(ui, egui::Key::ArrowUp) {
            1
        } else if take_key(ui, egui::Key::ArrowDown) {
            -1
        } else if take_key(ui, egui::Key::PageUp) {
            10
        } else if take_key(ui, egui::Key::PageDown) {
            -10
        } else {
            0
        };
        if step != 0 {
            *value = (n + step).clamp(min as i64, max as i64).to_string();
        }
    }
    if resp.lost_focus() {
        *value = number_in(value, min, max).to_string();
    }
    resp
}

/// The number in a [`number_field`], brought into `min..=max` (empty: `min`).
pub fn number_in(value: &str, min: u64, max: u64) -> u64 {
    value.parse::<u64>().unwrap_or(min).clamp(min, max)
}

/// A time typed in a box (a video's part, #1662): `h:mm:ss`, `m:ss` or seconds
/// ([`mdm_tools::part::parse_time`]), digits and colons only; Up / Down step it by a second,
/// Page Up / Down by ten, within `0..=max` (the video's length, when known). Left, a time it can
/// read is written as the window shows times (`hours`: `0:01:30` beside a video of an hour or
/// more) and brought within `max`. `ok`: the caller's word on it (it may be fine alone and wrong
/// beside another box, an end before the start): its frame is red while it isn't, as a number
/// box's out of range.
pub fn time_field(
    ui: &mut Ui,
    rc: Rect,
    value: &mut String,
    max: Option<u32>,
    hours: bool,
    enabled: bool,
    ok: bool,
) -> Response {
    edit_frame(ui.painter(), rc, enabled);
    let resp = field_text(ui, rc, value, enabled);
    value.retain(|c| c.is_ascii_digit() || c == ':');
    value.truncate(10);
    let max = max.unwrap_or(u32::MAX);
    if resp.has_focus() {
        keep_keys(ui, &resp, false, true, false);
        let step: i64 = if take_key(ui, egui::Key::ArrowUp) {
            1
        } else if take_key(ui, egui::Key::ArrowDown) {
            -1
        } else if take_key(ui, egui::Key::PageUp) {
            10
        } else if take_key(ui, egui::Key::PageDown) {
            -10
        } else {
            0
        };
        if step != 0 {
            let now = i64::from(mdm_tools::part::parse_time(value).unwrap_or(0));
            let next = (now + step).clamp(0, i64::from(max)) as u32;
            *value = mdm_tools::part::clock(next, hours);
        }
    }
    if resp.lost_focus()
        && let Some(t) = mdm_tools::part::parse_time(value)
    {
        *value = mdm_tools::part::clock(t.min(max), hours);
    }
    if enabled && !ok {
        error_frame(ui.painter(), rc);
    }
    edit_focus_line(ui, &resp, rc);
    resp
}

/// [`edit_light`] on a surface `parent` (a disabled edit shows it: `#f9f9f9` on a tab page).
pub fn edit_light_on(
    ui: &mut Ui,
    rc: Rect,
    value: &mut String,
    enabled: bool,
    align_right: bool,
    parent: Color32,
) -> Response {
    edit_light_with(ui, rc, value, enabled, align_right, false, parent)
}

fn edit_light_with(
    ui: &mut Ui,
    rc: Rect,
    value: &mut String,
    enabled: bool,
    align_right: bool,
    masked: bool,
    parent: Color32,
) -> Response {
    // `parent`: the surface a box sits on (kept for its callers; the frame paints the inside).
    let _ = parent;
    edit_frame(ui.painter(), rc, enabled);
    let color = if enabled {
        LIGHT_TEXT()
    } else {
        LIGHT_DISABLED()
    };
    // A number keeps to the end (the left in RTL), text to the start.
    let align = if align_right {
        end_align()
    } else {
        start_align()
    };
    let resp = edit_text_with(ui, rc, value, enabled, masked, 5.0, color, align);
    edit_focus_line(ui, &resp, rc);
    resp
}

/// A light password box: dots, and no Cut or Copy in its menu.
pub fn password_light(ui: &mut Ui, rc: Rect, value: &mut String, enabled: bool) -> Response {
    password_light_on(ui, rc, value, enabled, LIGHT_BG())
}

/// [`password_light`] on a surface `parent` (shown inside it while disabled).
pub fn password_light_on(
    ui: &mut Ui,
    rc: Rect,
    value: &mut String,
    enabled: bool,
    parent: Color32,
) -> Response {
    edit_light_with(ui, rc, value, enabled, false, true, parent)
}

/// A multi-line text box (lists of sites, notes) that wraps its text and scrolls, with the
/// shared frame, caret, focus line and edit menu. `id` keeps its scroll place.
/// `enabled`: off, it is greyed and can't be typed in (its switch is off).
pub fn multiline_light(
    ui: &mut Ui,
    rc: Rect,
    value: &mut String,
    id: &str,
    enabled: bool,
) -> Response {
    edit_frame(ui.painter(), rc, enabled);
    let ink = if enabled {
        LIGHT_TEXT()
    } else {
        LIGHT_DISABLED()
    };
    multiline_in(ui, rc, id, enabled, |ui, width| {
        // Its own id, known before it draws (keep_selection_on_right_click).
        let text_id = ui.unique_id().with("text");
        let te = egui::TextEdit::multiline(value)
            .id(text_id)
            .font(tahoma())
            .text_color(ink)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .desired_width(width)
            .desired_rows(3);
        let before = selection_now(ui.ctx(), text_id);
        let resp = without_alt_text(ui, |ui| ui.add(te));
        keep_selection_on_right_click(&resp, false, before);
        edit_menu(&resp, value, false, true);
        // Enter here is a new line, not the dialog's OK.
        if resp.has_focus() {
            take_key(ui, egui::Key::Enter);
        }
        resp
    })
}

/// Read-only data on several lines (what an automatic crash report sends): a read-only box
/// whose text can be selected and copied, never changed, scrolled as [`multiline_light`]'s, and
/// read left to right in every language (it is data). `id` keeps its scroll place.
pub fn multiline_readonly(ui: &mut Ui, rc: Rect, value: &str, id: &str) -> Response {
    field_frame(ui.painter(), rc, FieldLook::ReadOnly);
    multiline_in(ui, rc, id, true, |ui, width| {
        let ctx = ui.ctx().clone();
        let text_id = ui.unique_id().with("text");
        let focused = ui.memory(|m| m.has_focus(text_id));
        // Ctrl+C: what is selected, or all of it, through MDM's own clipboard.
        if focused && ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            crate::copy_text(&ctx, readonly_copy(&ctx, text_id, value));
        }
        // What would change it never reaches it; kept for the rest of the window.
        let held: Vec<egui::Event> = if focused {
            ui.input_mut(|i| {
                let (held, rest): (Vec<egui::Event>, Vec<egui::Event>) =
                    std::mem::take(&mut i.events)
                        .into_iter()
                        .partition(edits_readonly_text);
                i.events = rest;
                held
            })
        } else {
            Vec::new()
        };
        let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, wrap: f32| {
            let mut job =
                egui::text::LayoutJob::simple(buf.as_str().to_owned(), tahoma(), TEXT(), wrap);
            job.direction = egui::epaint::text::TextDirection::LeftToRight;
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let mut buf: &str = value;
        let te = egui::TextEdit::multiline(&mut buf)
            .id(text_id)
            .font(tahoma())
            .text_color(TEXT())
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .layouter(&mut layouter)
            .desired_width(width)
            .desired_rows(3);
        let before = selection_now(&ctx, text_id);
        let resp = ui.add(te);
        if !held.is_empty() {
            ui.input_mut(|i| i.events.extend(held));
        }
        keep_selection_on_right_click(&resp, false, before);
        readonly_menu(&resp, value);
        resp
    })
}

/// What [`multiline_light`] and [`multiline_readonly`] share: the text (`add`, given its width)
/// inside `rc`'s frame, scrolled by the wheel, the caret and the shared scroll bar.
fn multiline_in(
    ui: &mut Ui,
    rc: Rect,
    id: &str,
    enabled: bool,
    add: impl FnOnce(&mut Ui, f32) -> Response,
) -> Response {
    // The text left of the shared scroll bar (egui's own was a thin overlay unlike every other
    // list's), which sits inside the frame when the text is taller than the box.
    let track = Rect::from_min_max(
        pos2(rc.right() - 1.0 - crate::scrollbar::THICK, rc.top() + 1.0),
        pos2(rc.right() - 1.0, rc.bottom() - 1.0),
    );
    let inner = Rect::from_min_max(
        rc.min + vec2(4.0, 2.0),
        pos2(track.left() - 2.0, rc.bottom() - 3.0),
    );
    let off_key = egui::Id::unique(("multiline-scroll", id));
    let mut off: f32 = ui.data(|d| d.get_temp(off_key)).unwrap_or(0.0);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).id_salt(id));
    // Inside the frame only (the last line showed under the box, over the control below).
    child.set_clip_rect(rc.shrink(2.0));
    child.visuals_mut().text_cursor.stroke.color = LIGHT_TEXT();
    if !enabled {
        child.disable();
    }
    let out = egui::ScrollArea::vertical()
        .id_salt((id, "scroll"))
        .max_height(inner.height())
        // egui's least height (64) is taller than most boxes.
        .min_scrolled_height(inner.height())
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .scroll_source(egui::scroll_area::ScrollSource {
            scroll_bar: false,
            mouse_wheel: false,
            ..Default::default()
        })
        // Scroll to the caret in the same pass: `.vertical_scroll_offset(off)` below cancels
        // egui's animated `offset_target` on the next pass, so an animated scroll never moves
        // `out.state.clamped_offset()`.
        .animated(false)
        .vertical_scroll_offset(off)
        .show(&mut child, |ui| add(ui, inner.width()));
    let resp = out.inner;
    // Named by its caption above it, for screen readers.
    name_from_caption(&resp);
    // Where the caret took it (typing past the bottom), then the wheel and the bar.
    off = out.state.clamped_offset().y;
    let (total, page) = (out.content_size.y, inner.height());
    let line = ui.fonts_mut(|f| f.row_height(&tahoma()));
    if ui.rect_contains_pointer(rect(rc)) {
        off += wheel_rows(ui, line, (page / line).floor().max(1.0)) * line;
    }
    if total > page && enabled {
        crate::scrollbar::bar(
            ui,
            off_key.with("bar"),
            track,
            true,
            total,
            page,
            line,
            &mut off,
        );
    }
    let off_now = off.clamp(0.0, (total - page).max(0.0));
    if off_now != out.state.clamped_offset().y {
        ui.ctx().request_repaint();
    }
    ui.data_mut(|d| d.insert_temp(off_key, off_now));
    edit_focus_line(ui, &resp, rc);
    resp
}

/// The baseline (last row of the capitals) of Tahoma −11 text centred in a control `height` tall
/// at `top`: its 8-row capitals start at `top + floor((height − 8) / 2)`. At 21 px that is the
/// measured `top + 13` of Windows' controls; every painter that centres a line of text in its box
/// (buttons, text boxes, read-only fields) uses it, so they agree at any height (a fixed `+ 13`
/// put text 1–3 px high in the 22–26 px ones).
pub fn baseline_in(top: f32, height: f32) -> f32 {
    top + ((height - 8.0) / 2.0).floor() + 7.0
}

/// The baseline of a label beside the box `rc` (a text box, a drop-down, a read-only field):
/// the box's own text's ([`baseline_in`]), so the two read as one line.
pub fn label_beside(rc: Rect) -> f32 {
    baseline_in(rc.top(), rc.height())
}

/// A button label's baseline below the button's top: as measured on Windows' buttons at their
/// usual heights (13), centred ([`baseline_in`]) in taller ones; both modes alike.
fn button_baseline(height: f32) -> f32 {
    match height {
        h if h <= 21.0 => 13.0,
        h => baseline_in(0.0, h),
    }
}

/// Light push button: #fdfdfd fill, radius 3; border #d0d0d0 (bottom #bababa), default
/// #0078d4 (bottom #006bbe), disabled #e9e9e9 with #838383 text; dotted focus rect.
pub fn button_light(
    ui: &mut Ui,
    rc: Rect,
    label: &str,
    kind: ButtonKind,
    focus_rect: bool,
) -> Response {
    button_face(ui, rc, crate::i18n::t(label), kind, focus_rect)
}

/// How wide a light button must be for its (translated) `label`: at least `min` (Windows'
/// 73 px), else the label and its margins, so a longer translation is never cut.
pub fn button_width(p: &Painter, label: &str, min: f32) -> f32 {
    (text_width(p, crate::i18n::t(label)) + 24.0)
        .ceil()
        .max(min)
}

/// Light buttons side by side, the row ending at English x `right` (window-relative to `o`),
/// each as wide as [`button_width`] says, 8 px apart, in the order given. Their responses, in
/// that order.
pub fn buttons_light_right(
    ui: &mut Ui,
    o: Pos2,
    right: f32,
    top: f32,
    buttons: &[(&str, ButtonKind)],
) -> Vec<Response> {
    let p = ui.painter().clone();
    let widths: Vec<f32> = buttons
        .iter()
        .map(|(l, _)| button_width(&p, l, 73.0))
        .collect();
    let mut x = right - widths.iter().sum::<f32>() - 8.0 * (buttons.len().saturating_sub(1)) as f32;
    let mut out = Vec::new();
    for ((label, kind), w) in buttons.iter().zip(widths) {
        out.push(button_light(ui, r(o, x, top, w, 21.0), label, *kind, false));
        x += w + 8.0;
    }
    out
}

/// A push button in the current theme (dark: IDM's dark buttons; light: Windows 11's), its
/// (translated) `label` with "&" before the access letter: the letter is underlined and
/// Alt+letter presses it. Hot and pressed as Windows 11 draws them: a pressed button's label
/// dims and its darker bottom edge flattens. `default_focus`: the dialog's default button, whose
/// focus rectangle shows while no other control has the keyboard focus; any control with the
/// focus shows it.
fn button_face(
    ui: &mut Ui,
    rc: Rect,
    label: &str,
    kind: ButtonKind,
    default_focus: bool,
) -> Response {
    let enabled = kind != ButtonKind::Disabled;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    // Keyed by its place, not its label: Pause becoming Resume keeps the focus.
    let resp = ui.interact(
        rc,
        widget_id(ui, ("button", rc.min.x as i32, rc.min.y as i32)),
        sense,
    );
    pass_focus_on(ui, &resp, enabled);
    expose(
        &resp,
        egui::Role::Button,
        &crate::i18n::t(label).replace('\n', " "),
        enabled,
        None,
    );
    focus_on_press(&resp);
    // A focused button answers Enter itself (egui clicks it): the dialog's default button,
    // read after it, doesn't run as well.
    if resp.has_focus() {
        take_key(ui, egui::Key::Enter);
    }
    let state = State::of(&resp, enabled);
    let p = ui.painter();
    let face = button_colors(kind, state, crate::theme::colors());
    let radius = paint_button(p, rc, kind, state, &face, Shape::Push);
    // "&Start now": the letter after '&' is underlined and Alt+letter presses it.
    let (shown, mnemonic) = match label.split_once('&') {
        Some((before, after)) if !after.is_empty() => (format!("{before}{after}"), Some(before)),
        _ => (label.to_owned(), None),
    };
    // A label broken on two lines ([`fit_button_row`]): each line centred, the pair in the
    // middle of the button; it was laid out to fit.
    if shown.contains('\n') {
        let lines: Vec<&str> = shown.split('\n').collect();
        let line_h = p
            .layout_no_wrap("Ag".to_owned(), tahoma(), TEXT())
            .size()
            .y
            .round();
        let first = rc.top() + button_baseline(rc.height())
            - ((lines.len() - 1) as f32 * line_h / 2.0).round();
        for (k, l) in lines.iter().enumerate() {
            let x = (rc.center().x - text_width(p, l) / 2.0).round();
            text_at(p, tahoma(), x, first + k as f32 * line_h, l, face.text);
        }
    }
    let one_line = !shown.contains('\n');
    // A translation wider than the button ends in "..." and shows whole on hover (UI rule).
    let (shown, cut) = if one_line {
        fit_label(p, &shown, rc)
    } else {
        (shown, false)
    };
    let mnemonic = mnemonic.filter(|_| !cut && one_line);
    let w = text_width(p, &shown);
    let x = (rc.center().x - w / 2.0).round();
    // "..." sits on the baseline (no capitals above it): the dots themselves centred.
    let baseline = if shown.trim() == "..." {
        rc.top() + (rc.height() / 2.0).round() + 1.0
    } else {
        rc.top() + button_baseline(rc.height())
    };
    // Centred in a rect on screen: placed by its left, not by an English pen.
    let drawn = if one_line {
        text_at(p, tahoma(), x, baseline, &shown, face.text)
    } else {
        // Drawn above; no mnemonic on two lines.
        Rect::NOTHING
    };
    let mut pressed_by_key = false;
    if let Some(before) = mnemonic
        && let Some(letter) = shown[before.len()..].chars().next()
    {
        // Underlined as the menus are (always in a dark classic look; elsewhere once the
        // keyboard is in use: Alt pressed in this window, as in the main one), while Alt+letter
        // always works.
        cues_on_alt(ui);
        if crate::chrome::cues(ui.ctx()) {
            let (x0, x1) = char_span(p, &tahoma(), &shown, before.chars().count(), drawn);
            hline(p, x0, x1, baseline + 3.0, face.text);
        }
        pressed_by_key = enabled && mnemonic_pressed(ui, letter);
    }
    let resp = if pressed_by_key {
        let mut r = resp;
        // A click as egui's own keyboard clicks are (Space or Enter on the focused button):
        // `clicked()` reads the plain CLICKED flag only with a pointer click in the same pass,
        // so Alt+letter pressed nothing anywhere.
        r.flags.insert(egui::response::Flags::FAKE_PRIMARY_CLICKED);
        r
    } else {
        resp
    };
    if resp.has_focus() || (default_focus && ui.ctx().memory(|m| m.focused().is_none())) {
        focus_ring_round(ui.painter(), rc.shrink(2.0), (radius - 2.0).max(0.0));
    }
    if cut {
        resp.on_hover_text(label.replace('&', ""))
    } else {
        resp
    }
}

/// A push button's face, edge and bottom line in the theme's button style (`palette::ButtonLook`):
/// flat (Windows 11, KDE), or shaded toward the theme's `gloss` (Luna, Aero, Aqua), as `shape`
/// says it is used. Every button and every part drawn as one comes here. Its corners' radius.
fn paint_button(
    p: &Painter,
    rc: Rect,
    kind: ButtonKind,
    state: State,
    face: &Face,
    shape: Shape,
) -> f32 {
    use crate::palette::ButtonLook;
    let c = crate::theme::colors();
    let m = crate::theme::metrics();
    let look = crate::theme::current().controls.button;
    let part = shape != Shape::Push;
    let radius = match look {
        _ if shape == Shape::DropDown => control_radius(),
        _ if part => control_radius().min((rc.height() / 3.0).floor()),
        ButtonLook::Fluent | ButtonLook::Breeze => control_radius(),
        ButtonLook::Luna | ButtonLook::Aero => m.button_radius,
        // Mac OS X's push buttons are round at the ends.
        ButtonLook::Aqua => (rc.height() / 2.0).floor(),
    };
    let Some(shine) = Shine::of_button(look) else {
        p.rect_filled(rc, radius, face.fill);
        p.rect_stroke(
            rc,
            radius,
            Stroke::new(m.border, face.border),
            StrokeKind::Inside,
        );
        // The bottom edge: a push button's and a drop-down's 3 points in from its ends, a small
        // part's from its corners (none on one too low for it).
        if shape != Shape::Small || rc.height() >= 14.0 {
            let inset = if shape == Shape::Small { radius } else { 3.0 };
            hline(
                p,
                rc.left() + inset,
                rc.right() - inset - 1.0,
                rc.bottom() - 1.0,
                face.bottom,
            );
        }
        return radius;
    };
    fill_shaded(p, rc, radius, &shine.stops(face.fill, c.gloss));
    // Windows XP: a glow inside the edge, orange under the pointer, blue on the default button
    // (its own border's colour; the edge itself stays dark).
    let mut border = face.border;
    if look == ButtonLook::Luna && state != State::Disabled {
        let glow = match (state, kind) {
            (State::Hot, _) => Some(c.button_glow),
            (State::Pressed, _) => None,
            (_, ButtonKind::Default) => {
                border = c.button_border;
                Some(face.border)
            }
            _ => None,
        };
        if let Some(glow) = glow.filter(|g| g.a() > 0) {
            p.rect_stroke(
                rc.shrink(m.border),
                (radius - m.border).max(0.0),
                Stroke::new(2.0, glow),
                StrokeKind::Inside,
            );
        }
    }
    p.rect_stroke(
        rc,
        radius,
        Stroke::new(m.border, border),
        StrokeKind::Inside,
    );
    radius
}

/// What a face drawn by [`paint_button`] is: a push button, a small button-like part (a spin
/// box's halves, an icon button: its corners no rounder than a third of its height) or a
/// drop-down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Push,
    Small,
    DropDown,
}

/// A button's colours.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Face {
    fill: Color32,
    border: Color32,
    /// The bottom edge (a darker line at rest; flat, the border's own, while pressed).
    bottom: Color32,
    text: Color32,
}

/// A button's colours for `kind` in `state`, from `c` (a theme's variant). The states are
/// decided here, once for every button: the pressed one flattens its bottom edge.
fn button_colors(kind: ButtonKind, state: State, c: &crate::palette::Palette) -> Face {
    button_colors_in(kind, state, c, crate::theme::current().controls.button)
}

/// [`button_colors`] in the button style `look`.
fn button_colors_in(
    kind: ButtonKind,
    state: State,
    c: &crate::palette::Palette,
    look: crate::palette::ButtonLook,
) -> Face {
    let pressed = state == State::Pressed;
    // Mac OS X: the default button is the accent's gel, its edge a shade darker.
    if look == crate::palette::ButtonLook::Aqua && kind == ButtonKind::Default {
        let face = button_colors_in(ButtonKind::Accent, state, c, look);
        return Face {
            border: crate::derive::shade(face.fill, -0.12),
            ..face
        };
    }
    if kind == ButtonKind::Accent {
        // The accent filled, a shade lighter under the pointer and darker pressed.
        let (fill, text) = match state {
            State::Pressed => (c.button_accent_pressed, c.button_accent_text_pressed),
            State::Hot => (c.button_accent_hot, c.button_accent_text),
            _ => (c.button_accent, c.button_accent_text),
        };
        return Face {
            fill,
            border: fill,
            bottom: if pressed {
                fill
            } else {
                c.button_accent_bottom
            },
            text,
        };
    }
    // Windows 11's buttons: a face a little lighter than the window in dark, a quiet border,
    // the default button outlined in the accent.
    let (border, bottom) = match kind {
        ButtonKind::Normal => (c.button_border, c.button_bottom),
        ButtonKind::Default | ButtonKind::Accent => {
            (c.button_default_border, c.button_default_bottom)
        }
        ButtonKind::Disabled => (c.button_disabled_border, c.button_disabled_border),
    };
    // KDE and Windows 7: the edge in the accent under the pointer and pressed (its face tinted,
    // by the theme's colours).
    let breeze = matches!(
        look,
        crate::palette::ButtonLook::Breeze | crate::palette::ButtonLook::Aero
    );
    let (border, bottom) = if breeze && matches!(state, State::Hot | State::Pressed) {
        (c.accent, c.accent)
    } else {
        (border, bottom)
    };
    let face = Face {
        fill: match state {
            State::Disabled => c.button_disabled,
            State::Pressed => c.button_pressed,
            State::Hot => c.button_hot,
            _ => c.button,
        },
        border,
        bottom,
        text: match state {
            State::Disabled => c.text_disabled,
            State::Pressed => c.button_text_pressed,
            _ => c.button_text,
        },
    };
    if pressed {
        Face {
            bottom: face.border,
            ..face
        }
    } else {
        face
    }
}

/// Alt as an access key's modifier: without Ctrl (Ctrl+Alt is AltGr on Windows, which types).
fn access_alt(m: &egui::Modifiers) -> bool {
    m.alt && !m.ctrl && !m.command
}

/// Whether this pass's input holds Alt, alone or with a key. Read from the events too, not only
/// from the pass's modifiers: Alt pressed and let go within one pass (X11 often sends a key and
/// Alt's release together; a screen reader passes a key on with its release, #328) never shows
/// in those.
fn alt_in(i: &egui::InputState) -> bool {
    access_alt(&i.modifiers)
        || i.events.iter().any(|e| match e {
            egui::Event::ModifiersChanged(m) => access_alt(m),
            egui::Event::Key {
                pressed: true,
                modifiers,
                ..
            } => access_alt(modifiers),
            _ => false,
        })
}

/// Alt in a window with access letters (a dialog's buttons): the keyboard is in use, so the
/// letters are underlined from now on in every look (Windows' rule; the main window's menu bar
/// does the same for its Alt). Not on macOS, whose apps have no access keys.
fn cues_on_alt(ui: &Ui) {
    if !cfg!(target_os = "macos") && ui.input(alt_in) {
        crate::chrome::show_cues(ui.ctx());
    }
}

/// Alt+`letter` was pressed (and is taken): Latin letters as egui keys, other scripts (Cyrillic,
/// Greek, Arabic…) as the text typed with Alt held.
///
/// Never on macOS: its apps have no access keys (the menu bar there takes no Alt+letter either,
/// app.rs), and Option, its Alt, types letters (Option+C is "ç"), which the focused box takes
/// (`without_alt_text`): the same keys must not also press a button.
pub fn mnemonic_pressed(ui: &Ui, letter: char) -> bool {
    if cfg!(target_os = "macos") {
        return false;
    }
    let upper: String = letter.to_uppercase().collect();
    if let Some(key) = egui::Key::from_name(&upper)
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::ALT, key))
    {
        return true;
    }
    let lower: String = letter.to_lowercase().collect();
    ui.input_mut(|i| {
        // A text comes after the key that typed it, which says whether Alt was held: on X11 Alt
        // is often let go in the same pass, and the pass's own modifiers no longer have it.
        let pass_alt = access_alt(&i.modifiers);
        let mut with_alt = false;
        let mut at = None;
        for (k, e) in i.events.iter().enumerate() {
            match e {
                egui::Event::Key {
                    pressed: true,
                    modifiers,
                    ..
                } => with_alt = access_alt(modifiers),
                egui::Event::Text(t) if (with_alt || pass_alt) && t.to_lowercase() == lower => {
                    at = Some(k);
                    break;
                }
                _ => {}
            }
        }
        at.map(|k| i.events.remove(k)).is_some()
    })
}

/// Enter, without a modifier, that no control took first: a dialog's default button. A control
/// that answers Enter itself (an open list, a multi-line box) takes it with [`take_key`] before
/// the dialog asks.
pub fn enter_pressed(ui: &Ui) -> bool {
    ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.is_none())
}

/// Escape that no control took first (an open list or picker closes itself): a dialog's Cancel.
pub fn escape_pressed(ui: &Ui) -> bool {
    ui.input(|i| i.key_pressed(egui::Key::Escape))
}

/// Take `key` (without modifiers) for a control that answers it, so the dialog under it doesn't
/// too: Escape closes an open list, not the window; Enter in a multi-line box is a new line.
pub fn take_key(ui: &Ui, key: egui::Key) -> bool {
    ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key))
}

/// Whether the key labelled Delete was pressed, Shift or not. `mac`: this system's is a Mac's,
/// which arrives as Backspace (#3562; only alone or with Shift: ⌘⌫ and ⌥⌫ are other keys), while
/// its forward delete (Fn+Delete) arrives as Delete.
pub fn delete_pressed(i: &egui::InputState, mac: bool) -> bool {
    let m = i.modifiers;
    // Not `shift_only`, which lets Ctrl through.
    let alone = !(m.alt || m.ctrl || m.command || m.mac_cmd);
    i.key_pressed(egui::Key::Delete) || mac && alone && i.key_pressed(egui::Key::Backspace)
}

/// [`take_key`] for Delete, as [`delete_pressed`] has it.
fn take_delete(ui: &Ui, mac: bool) -> bool {
    let pressed = ui.input(|i| delete_pressed(i, mac));
    // Both taken, so neither goes on to what is behind the list.
    let delete = take_key(ui, egui::Key::Delete);
    delete || pressed && take_key(ui, egui::Key::Backspace)
}

#[cfg(test)]
#[test]
fn a_dialogs_list_takes_a_macs_delete_key() {
    let taken = |key, mac| {
        let raw = egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut taken = false;
        let mut out = egui::Context::default().run_ui(raw, |ui| taken = take_delete(ui, mac));
        out.textures_delta.clear();
        taken
    };
    assert!(
        taken(egui::Key::Backspace, true),
        "a Mac's Delete key (#3562)"
    );
    assert!(taken(egui::Key::Delete, true) && taken(egui::Key::Delete, false));
    assert!(!taken(egui::Key::Backspace, false), "Backspace elsewhere");
}

/// A part clicked by the pointer that never takes the keyboard focus (egui's `click()` is also
/// a Tab stop): spinner arrows, a combo's arrow, scroll bars, toolbar and menu-bar items, rows
/// of a list that handles its own keys. Tab then only reaches real controls.
pub fn pointer_only() -> Sense {
    Sense::CLICK
}

/// [`pointer_only`] that can also be dragged (a scroll bar's thumb).
pub fn pointer_drag() -> Sense {
    Sense::CLICK | Sense::DRAG
}

/// The ring of `resp`'s control around `rc` while it has the keyboard focus.
pub fn show_focus(ui: &Ui, resp: &Response, rc: Rect) {
    if resp.has_focus() {
        focus_ring(ui.painter(), rc);
    }
}

/// Is the keyboard in use in the current window? A navigation key (Tab, the arrows, Space,
/// Enter, Home / End, Page Up / Down) turns it on, a mouse press off: focus rings show only
/// for a user moving with the keys, as Windows shows them.
pub fn keyboard_in_use(ctx: &egui::Context) -> bool {
    use egui::Key as K;
    let key = egui::Id::unique(("keyboard-in-use", ctx.viewport_id()));
    let (keys, press) = ctx.input(|i| {
        let nav = i.events.iter().any(|e| {
            matches!(
                e,
                egui::Event::Key {
                    key: K::Tab
                        | K::ArrowUp
                        | K::ArrowDown
                        | K::ArrowLeft
                        | K::ArrowRight
                        | K::Space
                        | K::Enter
                        | K::Home
                        | K::End
                        | K::PageUp
                        | K::PageDown
                        | K::F6,
                    pressed: true,
                    ..
                }
            )
        });
        (nav, i.pointer.any_pressed())
    });
    let mut on = ctx.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
    if keys {
        on = true;
    } else if press {
        on = false;
    }
    ctx.data_mut(|d| d.insert_temp(key, on));
    on
}

/// The keyboard focus around `rc`: a dotted rectangle, every other pixel, in the theme's ink.
pub fn focus_ring(p: &Painter, rc: Rect) {
    focus_ring_round(p, rc, control_radius());
}

/// [`focus_ring`] whose ring or frame (where the theme draws one) has corners of `radius`: a
/// control rounded otherwise than the others (Mac OS X's push buttons, round at the ends).
pub fn focus_ring_round(p: &Painter, rc: Rect, radius: f32) {
    // Only once the keyboard is in use in this window, as Windows shows focus rectangles. Never
    // on a phone (phone.rs): its on-screen keyboard's Enter and Space turned them on, a desktop
    // mark on a touch screen.
    if !keyboard_in_use(p.ctx()) || crate::app::phone::active(p.ctx()) {
        return;
    }
    let ink = crate::theme::colors().focus_ring;
    // GNOME: a rounded ring, as wide as two points, the controls' corners.
    match crate::theme::current().controls.focus {
        crate::palette::FocusLook::Ring => {
            p.rect_stroke(rc, radius, Stroke::new(2.0, ink), StrokeKind::Inside);
            return;
        }
        // KDE: a frame one point wide.
        crate::palette::FocusLook::Frame => {
            p.rect_stroke(rc, radius, Stroke::new(1.0, ink), StrokeKind::Inside);
            return;
        }
        crate::palette::FocusLook::Dotted => {}
    }
    let (l, t, r, b) = (rc.left(), rc.top(), rc.right() - 1.0, rc.bottom() - 1.0);
    let mut x = l;
    while x <= r {
        px(p, x, t, ink);
        px(p, x, b, ink);
        x += 2.0;
    }
    let mut y = t;
    while y <= b {
        px(p, l, y, ink);
        px(p, r, y, ink);
        y += 2.0;
    }
}

/// Win11 light checkbox glyph (13 × 13) with its label at glyph.x + 16 (baseline glyph top + 10).
pub fn checkbox_light(
    ui: &mut Ui,
    glyph: Pos2,
    checked: &mut bool,
    caption: &str,
    enabled: bool,
) -> Response {
    checkbox_light_until(ui, glyph, checked, caption, enabled, None)
}

/// [`checkbox_light`] whose caption must end before English x `until` (a box after it on the
/// same row).
pub fn checkbox_light_until(
    ui: &mut Ui,
    glyph: Pos2,
    checked: &mut bool,
    caption: &str,
    enabled: bool,
    until: Option<f32>,
) -> Response {
    let caption = crate::i18n::t(caption);
    let p = ui.painter().clone();
    // A caption longer than its room ends in "..." at the edge, whole on hover (UI rule).
    let (shown, cut) = fit_caption_until(&p, glyph.x + 16.0, caption, until);
    let w = text_width(&p, &shown);
    // `glyph` is English; the glyph and its caption (after it) are placed on screen.
    let english = glyph;
    let hit = rect(Rect::from_min_size(english, vec2(16.0 + w + 2.0, 13.0)));
    let glyph = at(english, 13.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(
        hit,
        widget_id(ui, ("check-light", glyph.x as i32, glyph.y as i32)),
        sense,
    );
    pass_focus_on(ui, &resp, enabled);
    let resp = enter_is_not_a_click(ui, resp);
    focus_on_press(&resp);
    show_focus(ui, &resp, hit.expand(1.0));
    if resp.clicked() {
        *checked = !*checked;
    }
    expose(
        &resp,
        egui::Role::CheckBox,
        caption,
        enabled,
        Some(*checked),
    );
    let rc = Rect::from_min_size(glyph, vec2(13.0, 13.0));
    check_box_glyph(&p, rc, *checked, State::of(&resp, enabled));
    let color = if enabled {
        LIGHT_TEXT()
    } else {
        LIGHT_DISABLED()
    };
    let drawn = text(&p, english.x + 16.0, glyph.y + 10.0, &shown, color);
    if cut {
        note_caption(&p, caption, drawn);
        resp.on_hover_text(caption)
    } else {
        resp
    }
}

crate::theme::themed! {
    /// Tab page body.
    pub LIGHT_PAGE => tab_page;
    /// An unselected tab, and the page's shadow.
    pub TAB_UNSELECTED => tab;
    pub TAB_HOT => tab_hot;
    CHEVRON => chevron;
    CHEVRON_DISABLED => chevron_disabled;
}

/// A Windows 11 check box's 13 × 13 box in `rc`, ticked or not, in `state`: the one look of
/// check boxes and of the check lists (Options → Browsers, Sounds).
/// A check box in a list's row ([`row_list`]): its 13 × 13 box at English `at`, ticked by a
/// click (hot and pressed as any check box), not a Tab stop of its own (the list is: Space
/// ticks the selected row). `id` names the item, so the box stays its own while the list
/// scrolls. True when clicked.
pub fn row_check(
    ui: &Ui,
    p: &Painter,
    at: Pos2,
    on: &mut bool,
    label: &str,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> bool {
    let rc = rect(Rect::from_min_size(at, vec2(13.0, 13.0)));
    let resp = ui.interact(
        rc.expand(2.0),
        widget_id(ui, ("row-check", id)),
        pointer_only(),
    );
    if resp.clicked() {
        *on = !*on;
    }
    // Named by its row's item, ticked or not (#95).
    expose(&resp, egui::Role::CheckBox, label, true, Some(*on));
    check_box_glyph(p, rc, *on, State::of(&resp, true));
    resp.clicked()
}

/// An era theme's check box (or, `round`, radio button) in `rc` (13 × 13), `on` when checked:
/// Windows XP's, Windows 7's or Mac OS X's (`palette::CheckLook`). False, drawing nothing, for
/// the other looks.
fn era_check(p: &Painter, rc: Rect, on: bool, state: State, round: bool) -> bool {
    use crate::derive::mix;
    use crate::palette::CheckLook;
    let look = crate::theme::current().controls.check;
    if !matches!(look, CheckLook::Luna | CheckLook::Aero | CheckLook::Aqua) {
        return false;
    }
    let c = crate::theme::colors();
    let m = crate::theme::metrics();
    let radius = if round { 6.5 } else { m.check_radius };
    let disabled = state == State::Disabled;
    let (fill_c, edge) = fluent_box(state);
    let fill_c = fill_c.unwrap_or(c.field_disabled);
    let stroke = |rc: Rect, r: f32, ink: Color32| {
        p.rect_stroke(rc, r, Stroke::new(m.border, ink), StrokeKind::Inside);
    };
    // The mark: a tick, or a radio's dot (shaded as the theme's gloss shades).
    let mark = |ink: Color32, width: f32| {
        if round {
            let dot = Rect::from_center_size(rc.center(), vec2(5.0, 5.0));
            fill_shaded(p, dot, 2.5, &[(0.0, mix(ink, c.gloss, 0.45)), (1.0, ink)]);
        } else {
            p.line(
                vec![
                    pos2(rc.left() + 3.0, rc.top() + 6.0),
                    pos2(rc.left() + 5.5, rc.top() + 8.5),
                    pos2(rc.left() + 10.0, rc.top() + 3.5),
                ],
                Stroke::new(width, ink),
            );
        }
    };
    match look {
        // Windows XP: a dark edge, the inside shaded from its top, an orange glow inside under
        // the pointer; a thick tick (a dot) in the checked colour.
        CheckLook::Luna => {
            let inner = rc.shrink(m.border);
            fill_shaded(
                p,
                inner,
                (radius - m.border).max(0.0),
                &[(0.0, mix(fill_c, edge, 0.18)), (1.0, fill_c)],
            );
            if state == State::Hot && c.button_glow.a() > 0 {
                stroke(inner, (radius - 1.0).max(0.0), c.button_glow);
                stroke(inner.shrink(1.0), (radius - 2.0).max(0.0), c.button_glow);
            }
            stroke(rc, radius, edge);
            if on {
                let ink = if disabled {
                    c.check_on_disabled
                } else {
                    fluent_accent(state)
                };
                mark(ink, 2.5);
            }
        }
        // Windows 7: a quiet edge (the accent's under the pointer), a white margin and a
        // shaded square inside; the tick in the mark's colour.
        CheckLook::Aero => {
            p.rect_filled(rc, radius, c.field);
            stroke(rc, radius, edge);
            if !round || !on {
                let inner = rc.shrink(3.0);
                fill_shaded(
                    p,
                    inner,
                    if round { 3.5 } else { 0.0 },
                    &[(0.0, mix(fill_c, edge, 0.35)), (1.0, fill_c)],
                );
            }
            if on {
                let ink = if disabled {
                    c.check_on_disabled
                } else if round {
                    fluent_accent(state)
                } else {
                    c.check_mark
                };
                mark(ink, 2.0);
            }
        }
        // Mac OS X: a glossy box, round corners; checked, the accent's gel and a dark mark.
        CheckLook::Aqua => {
            let face = if on && !disabled {
                fluent_accent(state)
            } else {
                fill_c
            };
            fill_shaded(p, rc, radius, &Shine::Aqua.stops(face, c.gloss));
            let edge = if on && !disabled {
                crate::derive::shade(face, -0.15)
            } else {
                edge
            };
            stroke(rc, radius, edge);
            if on {
                let ink = if disabled {
                    c.check_on_disabled
                } else {
                    c.check_mark
                };
                if round {
                    p.circle_filled(rc.center(), 2.5, ink);
                } else {
                    mark(ink, 2.0);
                }
            }
        }
        _ => {}
    }
    true
}

pub fn check_box_glyph(p: &Painter, rc: Rect, checked: bool, state: State) {
    if era_check(p, rc, checked, state, false) {
        return;
    }
    // KDE: the box's edge in the accent under the pointer; checked, the accent's edge around
    // its inside tinted with it, a tick in the text's colour.
    if crate::theme::current().controls.check == crate::palette::CheckLook::Breeze {
        let m = crate::theme::metrics();
        let (fill_c, border) = breeze_box(state, checked);
        if let Some(f) = fill_c {
            p.rect_filled(rc, m.check_radius, f);
        }
        p.rect_stroke(
            rc,
            m.check_radius,
            Stroke::new(m.border, border),
            StrokeKind::Inside,
        );
        if checked {
            p.line(
                vec![
                    pos2(rc.left() + 3.0, rc.top() + 6.5),
                    pos2(rc.left() + 5.5, rc.top() + 9.0),
                    pos2(rc.left() + 10.0, rc.top() + 4.0),
                ],
                Stroke::new(2.0, breeze_mark(state)),
            );
        }
        return;
    }
    // GNOME: a 2-point border at rest (its inside tinted under the pointer), the accent filled
    // with a light tick, 2 points wide, when checked.
    if crate::theme::current().controls.check == crate::palette::CheckLook::Adwaita {
        let m = crate::theme::metrics();
        if checked {
            p.rect_filled(rc, m.check_radius, fluent_accent(state));
            p.line(
                vec![
                    pos2(rc.left() + 3.0, rc.top() + 6.5),
                    pos2(rc.left() + 5.5, rc.top() + 9.0),
                    pos2(rc.left() + 10.0, rc.top() + 4.0),
                ],
                Stroke::new(2.0, fluent_mark()),
            );
        } else {
            let (fill_c, border) = fluent_box(state);
            if let Some(f) = fill_c {
                p.rect_filled(rc, m.check_radius, f);
            }
            p.rect_stroke(
                rc,
                m.check_radius,
                Stroke::new(2.0, border),
                StrokeKind::Inside,
            );
        }
        return;
    }
    // Windows 8: the box keeps its inside and border (the border in the accent under the
    // pointer), a tick in the accent.
    if crate::theme::current().controls.check == crate::palette::CheckLook::Square {
        let (fill_c, border) = fluent_box(state);
        let m = crate::theme::metrics();
        if let Some(f) = fill_c {
            p.rect_filled(rc, m.check_radius, f);
        }
        let border = if matches!(state, State::Hot | State::Pressed) {
            accent()
        } else {
            border
        };
        p.rect_stroke(
            rc,
            m.check_radius,
            Stroke::new(m.border, border),
            StrokeKind::Inside,
        );
        if checked {
            let ink = if state == State::Disabled {
                crate::theme::colors().check_on_disabled
            } else {
                fluent_accent(state)
            };
            p.line(
                vec![
                    pos2(rc.left() + 2.5, rc.top() + 6.5),
                    pos2(rc.left() + 5.5, rc.top() + 9.5),
                    pos2(rc.left() + 10.5, rc.top() + 3.0),
                ],
                Stroke::new(2.0, ink),
            );
        }
        return;
    }
    if checked {
        p.rect_filled(
            rc,
            crate::theme::metrics().check_radius,
            fluent_accent(state),
        );
        p.line(
            vec![
                pos2(rc.left() + 3.0, rc.top() + 6.5),
                pos2(rc.left() + 5.5, rc.top() + 9.0),
                pos2(rc.left() + 10.0, rc.top() + 3.5),
            ],
            Stroke::new(1.4, fluent_mark()),
        );
    } else {
        let (fill_c, border) = fluent_box(state);
        let m = crate::theme::metrics();
        if let Some(f) = fill_c {
            p.rect_filled(rc, m.check_radius, f);
        }
        p.rect_stroke(
            rc,
            m.check_radius,
            Stroke::new(m.border, border),
            StrokeKind::Inside,
        );
    }
}

/// A Windows 11 check box that is partly ticked (a folder with some of its files chosen): the
/// accent box with a dash, as Windows draws it (a square sat on the unticked box before).
pub fn check_box_mixed(p: &Painter, rc: Rect, state: State) {
    p.rect_filled(
        rc,
        crate::theme::metrics().check_radius,
        fluent_accent(state),
    );
    let y = rc.center().y.floor() + 0.5;
    p.line_segment(
        [pos2(rc.left() + 3.0, y), pos2(rc.right() - 3.0, y)],
        Stroke::new(1.4, fluent_mark()),
    );
}

/// A row's check box ([`row_check`] at English `glyph`) shown partly ticked: a folder or a
/// package with only some of its files chosen.
pub fn row_check_mixed(p: &Painter, glyph: Pos2) {
    check_box_mixed(
        p,
        rect(Rect::from_min_size(glyph, vec2(13.0, 13.0))),
        State::Normal,
    );
}

/// A tree row's expander at English point `at`: ▸ when closed (pointing into the row: ◂ in
/// RTL), ▾ when open (Add torrent's folders, Link grabber's packages).
pub fn tree_expander(p: &Painter, at: Pos2, open: bool) {
    let c = MUTED();
    let pts = if open {
        vec![at, pos2(at.x + 8.0, at.y), pos2(at.x + 4.0, at.y + 5.0)]
    } else {
        vec![
            pos2(at.x + 2.0, at.y - 1.0),
            pos2(at.x + 7.0, at.y + 3.5),
            pos2(at.x + 2.0, at.y + 8.0),
        ]
    };
    let pts = pts.into_iter().map(|q| pos2(mx(q.x), q.y)).collect();
    p.add(egui::Shape::convex_polygon(pts, c, Stroke::NONE));
}

/// A checked Windows 11 check box's or radio's accent in `state`: lighter under the pointer,
/// lighter still while pressed, grey when disabled.
fn fluent_accent(state: State) -> Color32 {
    let c = crate::theme::colors();
    match state {
        State::Disabled => c.check_on_disabled,
        State::Hot => c.check_on_hot,
        State::Pressed => c.check_on_pressed,
        _ => c.check_on,
    }
}

/// The mark on a checked box or radio (white on the light accent's blue, dark on the dark's).
fn fluent_mark() -> Color32 {
    crate::theme::colors().check_mark
}

/// A KDE check box's or radio's inside (none when disabled) and edge: the accent's edge under
/// the pointer or pressed, and when checked, around an inside tinted with the accent.
fn breeze_box(state: State, checked: bool) -> (Option<Color32>, Color32) {
    let c = crate::theme::colors();
    let (fill_c, border) = fluent_box(state);
    let edge = match state {
        State::Disabled if checked => c.check_on_disabled,
        State::Disabled => border,
        _ if checked => fluent_accent(state),
        State::Hot | State::Pressed => c.check_on_hot,
        _ => border,
    };
    let inside = match (checked, fill_c) {
        (true, Some(f)) => Some(crate::derive::mix(f, fluent_accent(state), 0.3)),
        (_, f) => f,
    };
    (inside, edge)
}

/// The tick or dot on a checked KDE box or radio: the text's colour, greyed when disabled.
fn breeze_mark(state: State) -> Color32 {
    let c = crate::theme::colors();
    if state == State::Disabled {
        c.check_on_disabled
    } else {
        c.check_mark
    }
}

/// An unchecked Windows 11 check box's or radio's fill (none when disabled) and border in
/// `state`: darker fill under the pointer, darker still and a fainter border while pressed.
fn fluent_box(state: State) -> (Option<Color32>, Color32) {
    fluent_box_in(state, crate::theme::colors())
}

fn fluent_box_in(state: State, c: &crate::palette::Palette) -> (Option<Color32>, Color32) {
    match state {
        State::Disabled => (None, c.check_border_disabled),
        State::Hot => (Some(c.check_hot), c.check_border_hot),
        State::Pressed => (Some(c.check_pressed), c.check_border_pressed),
        _ => (Some(c.check), c.check_border),
    }
}

/// Win11 light radio glyph (13 × 13) with its label at glyph.x + 16. The caller sets the
/// choice when the response is clicked.
pub fn radio_light(
    ui: &mut Ui,
    glyph: Pos2,
    selected: bool,
    caption: &str,
    enabled: bool,
) -> Response {
    radio_light_until(ui, glyph, selected, caption, enabled, None)
}

/// [`radio_light`] whose caption also stops before English x `until` (a control after it).
pub fn radio_light_until(
    ui: &mut Ui,
    glyph: Pos2,
    selected: bool,
    caption: &str,
    enabled: bool,
    until: Option<f32>,
) -> Response {
    let caption = crate::i18n::t(caption);
    let p = ui.painter().clone();
    // A caption longer than its room ends in "..." at the edge, whole on hover (UI rule).
    let (shown, cut) = fit_caption_until(&p, glyph.x + 16.0, caption, until);
    let w = text_width(&p, &shown);
    // `glyph` is English; the glyph and its caption (after it) are placed on screen.
    let english = glyph;
    let hit = rect(Rect::from_min_size(english, vec2(16.0 + w + 2.0, 13.0)));
    let glyph = at(english, 13.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(
        hit,
        widget_id(ui, ("radio-light", glyph.x as i32, glyph.y as i32)),
        sense,
    );
    pass_focus_on(ui, &resp, enabled);
    let resp = enter_is_not_a_click(ui, resp);
    focus_on_press(&resp);
    if resp.clicked() && !resp.has_focus() {
        resp.request_focus();
    }
    // The caller updates its choice after `radio_light_until` returns, once earlier controls and
    // the group's other buttons have already been drawn and exposed with the old one (#1692):
    // discard this pass so the same frame lays out, paints and publishes the tree with the new
    // choice at once (as UI Automation's SelectionItem.Select and AT-SPI's click expect).
    if !selected && resp.clicked() && ui.ctx().current_pass_index() == 0 {
        ui.ctx().request_discard("radio button chosen");
    }
    show_focus(ui, &resp, hit.expand(1.0));
    expose(
        &resp,
        egui::Role::RadioButton,
        caption,
        enabled,
        Some(selected || resp.clicked()),
    );
    let c = glyph + vec2(6.5, 6.5);
    let state = State::of(&resp, enabled);
    // The era themes: their own round radios.
    if era_check(
        &p,
        Rect::from_center_size(c, vec2(13.0, 13.0)),
        selected,
        state,
        true,
    ) {
        // Drawn.
    } else if crate::theme::current().controls.check == crate::palette::CheckLook::Breeze {
        // KDE: as its check box, round; the dot in the text's colour.
        let (fill_c, edge) = breeze_box(state, selected);
        if let Some(f) = fill_c {
            p.circle_filled(c, 6.0, f);
        }
        p.circle_stroke(c, 6.0, Stroke::new(1.0, edge));
        if selected {
            p.circle_filled(c, 2.5, breeze_mark(state));
        }
    } else if selected {
        p.circle_filled(c, 6.5, fluent_accent(state));
        // Windows 11's dot grows under the pointer and shrinks while pressed.
        let dot = match state {
            State::Hot => 3.1,
            State::Pressed => 2.1,
            _ => 2.6,
        };
        p.circle_filled(c, dot, fluent_mark());
    } else {
        let (fill_c, ring) = fluent_box(state);
        if let Some(f) = fill_c {
            p.circle_filled(c, 6.0, f);
        }
        // GNOME's ring is two points wide, as its check boxes' edge.
        let adwaita = crate::theme::current().controls.check == crate::palette::CheckLook::Adwaita;
        if adwaita {
            p.circle_stroke(c, 5.5, Stroke::new(2.0, ring));
        } else {
            p.circle_stroke(c, 6.0, Stroke::new(1.0, ring));
        }
        // Pressed, Windows 11 shows the dot to come.
        if state == State::Pressed && !adwaita {
            p.circle_filled(c, 2.1, ring);
        }
    }
    let color = if enabled {
        LIGHT_TEXT()
    } else {
        LIGHT_DISABLED()
    };
    let drawn = text(&p, english.x + 16.0, glyph.y + 10.0, &shown, color);
    if cut {
        note_caption(&p, caption, drawn);
        resp.on_hover_text(caption)
    } else {
        resp
    }
}

/// A held button that repeats, as Windows' spinners and scroll-bar arrows do: true when it is
/// pressed, then after 0.4 s every 50 ms while it stays held (redraws are asked for to keep
/// time). A click whose press and release both came since the last frame counts too: the button
/// is never seen held then.
pub fn auto_repeat(ui: &Ui, resp: &Response) -> bool {
    let key = resp.id.with("repeat-at");
    // A press that came since the last frame. The frame that ends a longer click has none, so
    // that click, counted at its press, isn't counted again.
    let pressed = ui.input(|i| i.pointer.primary_pressed());
    if !resp.is_pointer_button_down_on() {
        ui.data_mut(|d| d.remove::<f64>(key));
        return pressed && resp.clicked();
    }
    // Paused while the pointer is off it (Windows' arrows wait for it to come back).
    if !resp.contains_pointer() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(50));
        return false;
    }
    let now = ui.input(|i| i.time);
    // A new press starts over, also in the frame of the last one's release.
    let due = ui.data(|d| d.get_temp::<f64>(key)).filter(|_| !pressed);
    let (fire, next) = match due {
        None => (true, now + 0.4),
        Some(t) if now >= t => (true, t + 0.05),
        Some(t) => (false, t),
    };
    ui.data_mut(|d| d.insert_temp(key, next));
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs_f64((next - now).max(0.01)));
    fire
}

/// A browser's logo before its name (the extension's window, the first start's setup, Options'
/// browser list), in English rect `rc` (mirrored in a right-to-left interface): the browser
/// `name` (as MDM lists it) and, when known, its `program` tell which (browsericons.rs). One MDM
/// has none for gets a neutral globe in `ink`, never another browser's logo.
pub fn browser_icon(
    ui: &Ui,
    p: &Painter,
    name: &str,
    program: Option<&std::path::Path>,
    rc: Rect,
    ink: Color32,
) {
    let browser = crate::browsericons::Browser::of(name, program);
    crate::browsericons::paint(ui, p, browser, rect(rc), ink);
}

/// The side of a [`state_mark`] and a [`status_icon`], in points: a 16-point icon, as a list's
/// file-type icons.
pub const MARK: f32 = 16.0;

/// The icon before a drop-down list's item (#2008: [`combo_light_icons`], [`combo_icon`],
/// [`drop_list_icons`]): the same icon the thing has elsewhere in MDM.
#[derive(Clone, PartialEq)]
pub enum ItemIcon {
    /// A small icon by key: a category's or a queue's, as the Categories tree and the
    /// Scheduler draw them (Silk, or the theme set's own).
    Shell(crate::chrome::IconKey),
    /// A browser's own logo (browsericons.rs).
    Browser(crate::browsericons::Browser),
}

/// Draws `icon` in the screen rect `rc` ([`MARK`] points square) on whole pixels; `ink` colours a
/// one-colour icon (a browser MDM has no logo for). Greyed when not `enabled`, as its label is.
pub fn item_icon(ui: &Ui, p: &Painter, icon: &ItemIcon, rc: Rect, ink: Color32, enabled: bool) {
    use egui::emath::GuiRounding as _;
    let rc = rc.round_to_pixels(ui.ctx().pixels_per_point());
    let mut p = p.clone();
    if !enabled {
        p.multiply_opacity(0.4);
    }
    match icon {
        ItemIcon::Shell(key) => crate::chrome::ShellIcons::paint_rect(ui, &p, key, rc),
        ItemIcon::Browser(b) => crate::browsericons::paint(ui, &p, *b, rc, ink),
    }
}

/// The drop-down an off-screen test copy opens on its next draw (`/show combo-open:<id>`, for
/// screenshots of a list: nothing is clicked).
static OPEN_FOR_SHOT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Opens the drop-down whose id is `id` when it is next drawn (off-screen test copies only).
pub fn open_combo_for_shot(id: &str) {
    if crate::offscreen() {
        *OPEN_FOR_SHOT.lock().unwrap_or_else(|e| e.into_inner()) = Some(id.to_owned());
    }
}

/// Whether the drop-down `id` is the one [`open_combo_for_shot`] asked for (once).
pub fn take_open_for_shot(id: &str) -> bool {
    let mut want = OPEN_FOR_SHOT.lock().unwrap_or_else(|e| e.into_inner());
    if want.as_deref() == Some(id) {
        *want = None;
        true
    } else {
        false
    }
}

/// How far in from a drop-down's leading edge its face draws its item's icon, or its text when
/// it has none: its list's rows start there too (`chrome::popup_list`).
pub const FACE_LEAD: f32 = 5.0;

/// Where a drop-down's face draws its item's icon: [`MARK`] points square, 5 points in from the
/// leading edge, centred in the box's height on a whole point. Its label starts
/// [`ITEM_ICON_ROOM`] further in.
fn face_icon_rect(rc: Rect) -> Rect {
    let top = rc.top() + ((rc.height() - MARK) / 2.0).floor();
    let start = lead(rc) + FACE_LEAD * fwd();
    let left = if rtl() { start - MARK } else { start };
    Rect::from_min_size(pos2(left, top), vec2(MARK, MARK))
}

/// The room an item's icon takes on a drop-down's face before its label: the icon and a gap of
/// 5 (the list's own icon column: chrome.rs).
pub const ITEM_ICON_ROOM: f32 = MARK + 5.0;

/// A result's mark before its line or word (#2008): it holds, it failed, a warning, or under way
/// (`crate::icons::Mark`), [`MARK`] points square at English `min` (mirrored in a right-to-left
/// interface), in the theme's colour for it. Drawn, never a font's check or cross, so it looks
/// the same with every font and on every system. Its top sits 12 points above the baseline of
/// the text it leads.
pub fn state_mark(ui: &Ui, p: &Painter, min: Pos2, mark: crate::icons::Mark) {
    let rc = rect(Rect::from_min_size(min, vec2(MARK, MARK)));
    paint_icon(ui, p, mark.source(mark.ink()), rc);
}

/// The room a message line's mark takes before its text ([`note_mark`]): the mark and a gap of 4.
pub const NOTE_INDENT: f32 = MARK + 4.0;

/// A message line's mark (#2008): an error's, a warning's or a result's [`state_mark`] before a
/// red, orange or green line, so its meaning doesn't rest on colour alone (a Windows 11 InfoBar's
/// icon, without the bar). Drawn at English `x` with its top 12 points above `baseline`, the
/// line's (or a paragraph's first line's); returns the English x its text starts at, so a wrapped
/// paragraph hangs after the mark. With no `mark`, nothing is drawn and the text keeps `x`.
pub fn note_mark(
    ui: &Ui,
    p: &Painter,
    x: f32,
    baseline: f32,
    mark: Option<crate::icons::Mark>,
) -> f32 {
    match mark {
        Some(mark) => {
            state_mark(ui, p, pos2(x, baseline - 12.0), mark);
            x + NOTE_INDENT
        }
        None => x,
    }
}

/// An empty list's block (#2008), in the screen rect `body` (the list's inside): its role
/// `icon` in the muted ink, a bold `title`, `why` under it (wrapped to the list's width) and,
/// when given, an `action` link (the main list's Add new download). The texts are English,
/// translated here. In the middle of the list, or near its top when it is short; a list too short
/// for the large icon gets a smaller one. True when the link is clicked.
#[allow(clippy::too_many_arguments)]
pub fn empty_state(
    ui: &Ui,
    p: &Painter,
    body: Rect,
    icon: crate::icons::EmptyIcon,
    title: &str,
    why: &str,
    action: Option<&str>,
    id: &str,
) -> bool {
    let p = p.with_clip_rect(p.clip_rect().intersect(body));
    let (title, why) = (crate::i18n::t(title), crate::i18n::t(why));
    let why = &*crate::chrome::keys_in_text(why);
    let title_font = tahoma_bold();
    // The reason wrapped to the list, 12 points in from each side.
    let lines = wrap_lines_font(&p, tahoma(), why, (body.width() - 24.0).max(40.0));
    let extra = 16.0 * lines.len().saturating_sub(1) as f32;
    let link_h = if action.is_some() { 14.0 + 13.0 } else { 0.0 };
    // The main list's block: icon 40, 26 to the title's baseline, 21 to the reason's, 27 to the
    // link's; a short list's: icon 24, a little closer.
    let large = 40.0 + 26.0 + 21.0 + extra + link_h + 3.0 + 32.0;
    let (side, gap) = if body.height() >= large {
        (40.0, 26.0)
    } else {
        (24.0, 22.0)
    };
    let block_h = side + gap + 21.0 + extra + link_h + 3.0;
    let top =
        (body.center().y - block_h / 2.0).max(body.top() + if side > 30.0 { 16.0 } else { 8.0 });
    let cx = body.center().x;
    // Drawn at the screen's pixel size (paint_icon), its lines 1.5 points wide.
    let src = icon.source(side as u32, MUTED());
    paint_icon(
        ui,
        &p,
        src,
        Rect::from_center_size(pos2(cx, top + side / 2.0), vec2(side, side)),
    );
    let tw = text_width_font(&p, title_font.clone(), title);
    let mut y = top + side + gap;
    text_at(&p, title_font, (cx - tw / 2.0).round(), y, title, TEXT());
    y += 21.0;
    for line in &lines {
        let w = text_width(&p, line);
        text_at(&p, tahoma(), (cx - w / 2.0).round(), y, line, MUTED());
        y += 16.0;
    }
    match action {
        Some(action) => {
            let aw = text_width(&p, crate::i18n::t(action));
            // On screen already: the link is placed in English (mirrored back in RTL).
            let x = if rtl() {
                mx(cx + aw / 2.0)
            } else {
                cx - aw / 2.0
            };
            link(ui, &p, x, y - 16.0 + 27.0, action, id)
        }
        None => false,
    }
}

/// `s` in `color`, ending at English `right` on `baseline`, with its `mark` before it (a helper's
/// "Installed", a browser's "Connected"); cut with "..." past the window's near edge, as
/// [`text_right`]. The text's rect on screen.
pub fn marked_text_right(
    ui: &Ui,
    p: &Painter,
    right: f32,
    baseline: f32,
    mark: crate::icons::Mark,
    s: &str,
    color: Color32,
) -> Rect {
    let near = window_edges(p).0 + MARK + 4.0;
    let (rc, _) = text_right_within(p, right, baseline, s, color, near);
    // The text's start in English: its screen rect's leading edge, mirrored back.
    let start = if rtl() { mx(rc.right()) } else { rc.left() };
    state_mark(ui, p, pos2(start - 4.0 - MARK, baseline - 12.0), mark);
    rc
}

/// A download's status icon before its status (#2008: the download list's Status column, the
/// notification area's panel, the Scheduler's files), [`MARK`] points square at English `min`:
/// the active theme's own `st-*` icon where its set has one, else MDM's
/// (`crate::icons::StatusIcon`, in the state's colour). `on_selection`: drawn on a selected
/// row's accent fill, where a one-colour icon takes the selection's text colour.
pub fn status_icon(
    ui: &Ui,
    p: &Painter,
    kind: crate::icons::StatusIcon,
    min: Pos2,
    on_selection: bool,
) {
    let rc = rect(Rect::from_min_size(min, vec2(MARK, MARK)));
    let theme_ink = if on_selection {
        SELECTION_TEXT()
    } else {
        crate::themeicons::ink(true)
    };
    if crate::themeicons::paint_inked(ui, p, kind.need(), rc, theme_ink, true) {
        return;
    }
    let ink = if on_selection {
        SELECTION_TEXT()
    } else {
        kind.ink()
    };
    paint_icon(ui, p, kind.source(ink), rc);
}

/// A result's `mark` in a download's status icon's place (#2064: a download complete with a
/// warning), [`MARK`] points square at English `min`, in the mark's colour; on a selected row's
/// accent fill (`on_selection`) in the selection's text colour, as a one-colour status icon is.
pub fn status_mark(ui: &Ui, p: &Painter, mark: crate::icons::Mark, min: Pos2, on_selection: bool) {
    let rc = rect(Rect::from_min_size(min, vec2(MARK, MARK)));
    let ink = if on_selection {
        SELECTION_TEXT()
    } else {
        mark.ink()
    };
    paint_icon(ui, p, mark.source(ink), rc);
}

/// An SVG icon in `rc` (on screen) through `p` (so it keeps to a list's clip), rasterized at the
/// screen's pixel size on whole pixels, so it stays sharp at every scale.
pub(crate) fn paint_icon(ui: &Ui, p: &Painter, src: egui::ImageSource<'static>, rc: Rect) {
    use egui::emath::GuiRounding as _;
    let rc = rc.round_to_pixels(ui.ctx().pixels_per_point());
    let img = egui::Image::new(src)
        .fit_to_exact_size(rc.size())
        .texture_options(egui::TextureOptions::LINEAR);
    if let Ok(egui::load::TexturePoll::Ready { texture }) = img.load_for_size(ui.ctx(), rc.size()) {
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        p.image(texture.id, rc, uv, Color32::WHITE);
    }
}

/// What a control is for screen readers (Narrator, NVDA through AccessKit): its role, its name
/// (the full translated label, "&" taken out), whether it can be used, and for a check box,
/// radio button, tab or list row whether it is on. Our controls are painted by hand, so egui
/// can't tell otherwise. Call right after the control's `interact`, before any tooltip.
/// A line of text a window paints (a status, an error) made readable too: a screen reader and UI
/// Automation find it as static text at `rc`, by `id`, with `text` as it reads (no mnemonic).
pub fn readable(ui: &Ui, rc: Rect, id: impl std::hash::Hash + std::fmt::Debug, text: &str) {
    let resp = ui.interact(rc, widget_id(ui, ("readable", id)), Sense::hover());
    let text = text.to_owned();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &text));
}

/// A [`readable`] Label that is also a polite live region: a screen reader speaks its text as
/// it changes, without waiting for the focus to reach it. For rare news such as a failure —
/// never for progress or percentages, which would interrupt endlessly (#1407).
pub fn readable_live(ui: &Ui, rc: Rect, id: impl std::hash::Hash + std::fmt::Debug, text: &str) {
    let resp = ui.interact(rc, widget_id(ui, ("readable", id)), Sense::hover());
    let text = text.to_owned();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &text));
    resp.ctx.accesskit_node_builder(resp.id, |n| {
        n.set_live(egui::accesskit::Live::Polite);
    });
}

/// The window's own node in the accessibility tree carries the window's title: egui leaves the
/// root Window node unnamed, so a screen reader met `[frame] ''` where it looks for the window's
/// name (#1407). The title is passed in, not read back from the OS window — on X11 winit's
/// `Window::title()` is a stub that returns `""`. Call once a frame on each window's root ui.
pub fn name_window(ui: &Ui, title: &str) {
    if title.is_empty() {
        return;
    }
    let resp = ui.interact(ui.max_rect(), egui::accesskit_root_id(), Sense::hover());
    let title = title.to_owned();
    resp.widget_info(move || egui::WidgetInfo::labeled(egui::Role::Window, true, &title));
}

/// A [`paragraph`] a screen reader can read too: its lines painted, then a [`readable`] Label
/// node over them, for text that was only painted (#1407). Returns the line count, like
/// [`paragraph`].
#[allow(clippy::too_many_arguments)]
pub fn readable_paragraph(
    ui: &Ui,
    p: &Painter,
    x: f32,
    baseline: f32,
    s: &str,
    color: Color32,
    right: f32,
    line_h: f32,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> usize {
    readable_paragraph_impl(ui, p, x, baseline, s, color, right, line_h, id, false)
}

/// A [`readable_paragraph`] that is a polite live region, like [`readable_live`]: its text is
/// spoken as it changes, without the focus. For rare news such as a failure only (#1407).
#[allow(clippy::too_many_arguments)]
pub fn readable_paragraph_live(
    ui: &Ui,
    p: &Painter,
    x: f32,
    baseline: f32,
    s: &str,
    color: Color32,
    right: f32,
    line_h: f32,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> usize {
    readable_paragraph_impl(ui, p, x, baseline, s, color, right, line_h, id, true)
}

#[allow(clippy::too_many_arguments)]
fn readable_paragraph_impl(
    ui: &Ui,
    p: &Painter,
    x: f32,
    baseline: f32,
    s: &str,
    color: Color32,
    right: f32,
    line_h: f32,
    id: impl std::hash::Hash + std::fmt::Debug,
    live: bool,
) -> usize {
    let lines = paragraph(p, x, baseline, s, color, right, line_h);
    let rc = rect(Rect::from_min_max(
        pos2(x, baseline - 12.0),
        pos2(right, baseline + line_h * (lines as f32 - 1.0) + 4.0),
    ));
    if live {
        readable_live(ui, rc, id, s);
    } else {
        readable(ui, rc, id, s);
    }
    lines
}

pub fn expose(resp: &Response, role: egui::Role, label: &str, enabled: bool, on: Option<bool>) {
    let name = label
        .replace("&&", "\u{1}")
        .replace('&', "")
        .replace('\u{1}', "&");
    resp.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(role, enabled, &name);
        info.selected = on;
        info
    });
}

/// A drop-down list for screen readers and UI Automation, whose list (the shared popup) they
/// can't reach: Set value picks the item of that text (as shown, or as written), Expand and
/// Collapse open and close the list. Returns the item picked this frame.
pub fn assistive_choice(resp: &Response, items: &[&str], open: &mut bool) -> Option<usize> {
    use egui::accesskit::{Action, ActionData};
    let (value, expand, collapse) = resp.ctx.input(|i| {
        let value = i
            .accesskit_action_requests(resp.id, Action::SetValue)
            .find_map(|r| match &r.data {
                Some(ActionData::Value(v)) => Some(v.to_string()),
                _ => None,
            });
        (
            value,
            i.has_accesskit_action_request(resp.id, Action::Expand),
            i.has_accesskit_action_request(resp.id, Action::Collapse),
        )
    });
    if expand {
        *open = true;
    }
    if collapse {
        *open = false;
    }
    let expanded = *open;
    resp.ctx.accesskit_node_builder(resp.id, |n| {
        n.add_action(Action::SetValue);
        n.add_action(if expanded {
            Action::Collapse
        } else {
            Action::Expand
        });
        n.set_expanded(expanded);
    });
    let value = value?;
    let value = value.trim();
    items
        .iter()
        .position(|s| crate::i18n::t(s) == value || *s == value)
}

/// Whether a screen reader or UI Automation set this control's value this frame (AccessKit's
/// Set value), focused or not: such a value is meant at once, where a typed one waits for Enter
/// or the focus to leave.
pub fn value_set_by_assistive(resp: &Response) -> bool {
    resp.ctx
        .input(|i| i.has_accesskit_action_request(resp.id, egui::accesskit::Action::SetValue))
}

/// [`expose`] for a control showing a value (a drop-down): named by its caption, the value read
/// after it.
pub fn expose_value(resp: &Response, role: egui::Role, value: &str, enabled: bool) {
    let name = caption_for(&resp.ctx, resp.rect).unwrap_or_default();
    let value = value.to_owned();
    resp.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(role, enabled, &name);
        info.current_text_value = Some(value.clone());
        info
    });
}

/// A download's progress as a progress bar of its own (#1190, #1406): UI Automation reads it
/// through the RangeValue pattern, so a reader's own progress reporting — its beeps and
/// percentages — follows it without anyone moving the focus.
///
/// An AccessKit node of its own rather than [`expose`]: egui's `WidgetInfo` carries a value but no
/// range (`Response::widget_info` sets the numeric value alone), and what a reader follows is a
/// value inside a range, 0–100 here. Unnamed on purpose: a name is read in place of the value.
/// `frac` is the download's own fraction, 0..=1.
pub fn expose_progress(ui: &Ui, rc: Rect, id: egui::Id, frac: f64) {
    ui.interact(rc, id, Sense::hover());
    ui.ctx().accesskit_node_builder(id, |n| {
        n.set_role(egui::Role::ProgressIndicator);
        // Its rectangle, as egui gives one to every control it makes a node of (response.rs,
        // fill_accesskit_node_common): without it UI Automation reports the node without any
        // bounds, so a reader's review keys have nowhere on the bar to land — only its value,
        // through the RangeValue pattern, would reach them.
        n.set_bounds(egui::accesskit::Rect {
            x0: f64::from(rc.min.x),
            y0: f64::from(rc.min.y),
            x1: f64::from(rc.max.x),
            y1: f64::from(rc.max.y),
        });
        n.set_min_numeric_value(0.0);
        n.set_max_numeric_value(100.0);
        n.set_numeric_value(progress_value(frac));
    });
}

/// [`expose_progress`]'s value as UI Automation reads it, 0–100: a figure that outran its own
/// size (a rounded-up byte count, a file that grew under it) stays inside the range, since one
/// outside it is dropped by the reader rather than clamped by it.
fn progress_value(frac: f64) -> f64 {
    frac.clamp(0.0, 1.0) * 100.0
}

#[cfg(test)]
mod progress_value_tests {
    use super::progress_value;

    #[test]
    fn a_fraction_becomes_a_percentage() {
        assert_eq!(progress_value(0.0), 0.0);
        assert_eq!(progress_value(0.25), 25.0);
        assert_eq!(progress_value(1.0), 100.0);
        // 41.3 % through, as the "Downloaded" row says it.
        assert!((progress_value(0.413) - 41.3).abs() < 1e-9);
    }

    #[test]
    fn a_figure_outside_the_fraction_stays_in_the_range() {
        assert_eq!(progress_value(-0.03), 0.0);
        assert_eq!(progress_value(1.04), 100.0);
    }
}

/// The click of a control that opens a popup, except the one ending the press that just closed
/// that popup (it went down on the control): a click on an open list's arrow closes it, not
/// closes and opens it again.
pub fn opener_click(ui: &Ui, mut resp: Response) -> Response {
    let key = crate::chrome::dismissed_at_key(ui.ctx());
    let Some(at) = ui.data(|d| d.get_temp::<Pos2>(key)) else {
        return resp;
    };
    if resp.clicked() && resp.rect.contains(at) {
        resp.flags.remove(egui::response::Flags::CLICKED);
        ui.data_mut(|d| d.remove::<Pos2>(key));
    } else if !ui.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
        // Between presses: that press is over.
        ui.data_mut(|d| d.remove::<Pos2>(key));
    }
    resp
}

/// The wheel's travel this frame in rows of `row_h` points, down positive (the caller checks
/// the pointer is over it): a notch moves the system's "lines per notch" rows, a page setting
/// `page` rows, a trackpad its own travel. A Ctrl wheel (zoom) or a Shift wheel (sideways)
/// isn't counted.
pub fn wheel_rows(ui: &Ui, row_h: f32, page: f32) -> f32 {
    #[cfg(windows)]
    let lines = crate::win32::wheel_lines();
    #[cfg(unix)]
    let lines = crate::unix::wheel_lines();
    let notch = lines.unwrap_or(page);
    let rows = ui.input(|i| {
        i.events
            .iter()
            .map(|e| match e {
                egui::Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    ..
                } if !(modifiers.ctrl || modifiers.command || modifiers.shift) => match unit {
                    egui::MouseWheelUnit::Line => -delta.y * notch,
                    egui::MouseWheelUnit::Page => -delta.y * page,
                    egui::MouseWheelUnit::Point => -delta.y / row_h,
                },
                _ => 0.0,
            })
            .sum()
    });
    // Taken: a window scrolled as a whole (scale::pane) leaves this turn to the list under the
    // pointer.
    if rows != 0.0 {
        let pass = ui.ctx().cumulative_pass_nr();
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::unique("wheel-taken"), pass));
    }
    rows
}

/// Whether a list or a box under the pointer took this frame's wheel ([`wheel_rows`]).
pub fn wheel_taken(ui: &Ui) -> bool {
    let pass = ui.ctx().cumulative_pass_nr();
    ui.ctx()
        .data(|d| d.get_temp::<u64>(egui::Id::unique("wheel-taken")))
        == Some(pass)
}

/// [`wheel_rows`] in whole rows, the rest kept under `id` for the next turn of the wheel (a
/// trackpad's small moves add up).
pub fn wheel_steps(ui: &Ui, id: egui::Id, row_h: f32, page: f32) -> isize {
    let key = id.with("wheel-rest");
    let rest: f32 = ui.ctx().data(|d| d.get_temp(key)).unwrap_or(0.0);
    let total = rest + wheel_rows(ui, row_h, page);
    let whole = total.trunc();
    ui.ctx().data_mut(|d| d.insert_temp(key, total - whole));
    whole as isize
}

/// A control greyed while it has the keys hands them to the next one, as in Windows: egui let
/// them go to nowhere, and Tab then started over from the window's first control (a button
/// that greys itself when pressed, a box greyed by a choice made from the keyboard). Called
/// where the control is laid out, so "next" is the one after it.
pub fn pass_focus_on(ui: &Ui, resp: &Response, enabled: bool) {
    let id = resp.id;
    if !enabled
        && ui
            .ctx()
            .memory(|m| m.focused().is_none() && m.had_focus_last_frame(id))
    {
        ui.ctx()
            .memory_mut(|m| m.move_focus(egui::FocusDirection::Next));
    }
}

/// A system file or folder dialog titled `title`, for [`start_pick`]: the system draws the title,
/// so it goes without isolates (#919).
pub fn file_dialog(title: &str) -> rfd::FileDialog {
    rfd::FileDialog::new().set_title(crate::i18n::os_text(title))
}

/// The system Save dialog for a download's file (Download File Info's Save As, #1088): `name`
/// filled in, in `dir` when it is there, and the download's own file type. Built on
/// [`start_pick`]'s thread (it looks at the disk); its answer goes through [`saved_name`].
pub fn save_dialog(title: &str, dir: &std::path::Path, name: &str) -> rfd::FileDialog {
    let mut dialog = file_dialog(title).set_file_name(name);
    if dir.is_dir() {
        dialog = dialog.set_directory(dir);
    }
    // The type list: the download's type first (Windows adds its extension to a name typed
    // without one), then All files. Not on macOS: there the types are the only extensions a
    // name may end with (another one typed gets the download's added after it), and its Save
    // panel shows no type list; `saved_name` adds a missing extension there the same way.
    #[cfg(not(target_os = "macos"))]
    {
        if let Some(ext) = std::path::Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| !e.is_empty())
        {
            dialog = dialog.add_filter(ext.to_uppercase(), &[ext]);
        }
        dialog = dialog.add_filter(crate::i18n::t("All files"), &["*"]);
    }
    dialog
}

/// The file [`save_dialog`] answered for a download named `was`: the name typed there made a
/// valid file name (`naming::sanitize`; GTK's and macOS's dialogs take `a:b`), and given `was`'s
/// extension when typed without one, as Windows' dialog does itself. So on every system
/// `testName` saves as `testName.7z`, and `testName.zip` as typed.
pub fn saved_name(was: &str, picked: &std::path::Path) -> std::path::PathBuf {
    let ext = |n: &str| {
        std::path::Path::new(n)
            .extension()
            .map(|e| e.to_string_lossy().into_owned())
            .filter(|e| !e.is_empty())
    };
    let typed = picked
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut name = mdm_engine::naming::sanitize(&typed);
    if ext(&name).is_none()
        && let Some(e) = ext(was)
    {
        name = format!("{name}.{e}");
    }
    picked.with_file_name(name)
}

/// Whether the system Save dialog's answer `picked`, made `saved` by [`saved_name`], replaces a
/// file (#1088): a file is there, so the dialog asked "Replace?" about it and was answered Yes
/// (Windows', the portal's and GTK's dialogs, zenity and macOS' panel all ask before they answer
/// with a file that is there). Not when `saved_name` changed the name: the dialog asked nothing
/// about that one, and a file there is kept (the download is numbered). Never a folder. On the
/// dialog's thread: it looks at the disk.
pub fn replaces_picked(picked: &std::path::Path, saved: &std::path::Path) -> bool {
    picked == saved && picked.is_file()
}

/// A system file or folder dialog's answer, from its thread: the paths chosen (none: it was
/// cancelled).
type PickSlot = std::sync::Arc<std::sync::Mutex<Option<Vec<std::path::PathBuf>>>>;

/// System dialogs asked for and not shown yet ([`start_pick`]), each its thread's work.
type PendingPicks = std::sync::Arc<std::sync::Mutex<Vec<Box<dyn FnOnce() + Send>>>>;

fn pending_picks_key() -> egui::Id {
    egui::Id::unique("pending-system-dialogs")
}

fn menu_frame_key() -> egui::Id {
    egui::Id::unique("menu-drawn-in-frame")
}

/// The main window's frame being drawn: every window of ours is drawn in it (they are all
/// immediate viewports), so it is the app's one clock.
fn root_frame(ctx: &egui::Context) -> u64 {
    ctx.cumulative_frame_nr_for(egui::ViewportId::ROOT)
}

/// A menu's window is drawn in this frame (`chrome::popup_level`): no system dialog starts
/// before it is gone ([`start_pick`]).
pub fn menu_drawn(ctx: &egui::Context) {
    let frame = root_frame(ctx);
    ctx.data_mut(|d| d.insert_temp(menu_frame_key(), frame));
}

/// Whether a system dialog may start as the main window's frame `frame` begins, a menu last
/// drawn in `menu_frame`: none was drawn in the frame before, so the end of that frame closed
/// every menu's window (eframe closes a viewport's window at the end of the first frame that
/// doesn't draw it).
fn menus_gone(menu_frame: Option<u64>, frame: u64) -> bool {
    menu_frame.is_none_or(|m| m + 1 < frame)
}

/// Starts the system dialogs [`start_pick`] asked for, as a frame of the main window begins,
/// once no menu's window is left.
struct PickStarter;

impl egui::Plugin for PickStarter {
    fn debug_name(&self) -> &'static str {
        "mdm-system-dialogs"
    }

    fn on_begin_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        if ctx.viewport_id() != egui::ViewportId::ROOT {
            return;
        }
        let Some(pending) = ctx.data(|d| d.get_temp::<PendingPicks>(pending_picks_key())) else {
            return;
        };
        let mut jobs = pending.lock().unwrap();
        if jobs.is_empty() {
            return;
        }
        let menu = ctx.data(|d| d.get_temp::<u64>(menu_frame_key()));
        if !menus_gone(menu, root_frame(ctx)) {
            // The frame that closes the menu, then this one again.
            ctx.request_repaint();
            return;
        }
        for job in jobs.drain(..) {
            std::thread::spawn(job);
        }
    }
}

/// Show a system Open / Save / folder dialog (`ask` builds and runs it) on a thread of its
/// own: it blocked the app's windows while open (progress windows stood still). One per
/// `key` at a time; [`picked`] gives its answer on a later frame.
///
/// It starts once every menu is closed (#615): a menu item is chosen in a frame that still
/// draws its menu, whose window closes only at the end of the next frame. On macOS the dialog
/// runs in a modal loop on the app's main thread (rfd hands it there), which began before that
/// frame: the menu's window stayed on top of every window until MDM quit. Every system dialog
/// starts here, so every menu item that opens one closes its menus first, on every system. And
/// each is counted open while it runs (`crash::system_dialog`): the freeze watchdog doesn't take
/// the time macOS's window thread spends in it for a frozen window (#1192).
pub fn start_pick(
    ctx: &egui::Context,
    key: &str,
    ask: impl FnOnce() -> Option<std::path::PathBuf> + Send + 'static,
) {
    start_pick_many(ctx, key, move || ask().map(|p| vec![p]));
}

/// [`start_pick`] for a dialog that takes several files (Open torrent file, #2679): its answer
/// through [`picked_many`].
pub fn start_pick_many(
    ctx: &egui::Context,
    key: &str,
    ask: impl FnOnce() -> Option<Vec<std::path::PathBuf>> + Send + 'static,
) {
    let id = egui::Id::unique(("pick", key));
    if ctx.data(|d| d.get_temp::<PickSlot>(id)).is_some() {
        return;
    }
    let slot: PickSlot = Default::default();
    ctx.data_mut(|d| d.insert_temp(id, slot.clone()));
    let wake = ctx.clone();
    let job = move || {
        // On macOS the window thread runs the dialog: its time there isn't a freeze (#1192).
        let answer = crate::crash::system_dialog(ask);
        *slot.lock().unwrap() = Some(answer.unwrap_or_default());
        wake.request_repaint();
    };
    let pending = ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<PendingPicks>(pending_picks_key())
            .clone()
    });
    pending.lock().unwrap().push(Box::new(job));
    // Added once: a second plugin of a type is ignored.
    ctx.add_plugin(PickStarter);
    // Started as the main window's next frame begins (PickStarter).
    ctx.request_repaint_of(egui::ViewportId::ROOT);
}

/// The path chosen in [`start_pick`]'s dialog `key`, once (None while it is open, or when it
/// was cancelled).
pub fn picked(ctx: &egui::Context, key: &str) -> Option<std::path::PathBuf> {
    picked_many(ctx, key).into_iter().next()
}

/// The paths chosen in [`start_pick_many`]'s dialog `key`, once (none while it is open, or when
/// it was cancelled).
pub fn picked_many(ctx: &egui::Context, key: &str) -> Vec<std::path::PathBuf> {
    let id = egui::Id::unique(("pick", key));
    let Some(slot) = ctx.data(|d| d.get_temp::<PickSlot>(id)) else {
        return Vec::new();
    };
    let Some(answer) = slot.lock().unwrap().take() else {
        return Vec::new();
    };
    ctx.data_mut(|d| d.remove::<PickSlot>(id));
    answer
}

/// A folder's box and its "..." (the system's folder dialog, [`start_pick`] by `key`) at the
/// box's trailing end: a window's Save to row. `rc`: the box and the button together, on screen.
/// `empty`: what an empty box means (Batch download's "Each file's category folder"), shown
/// muted in it while it isn't typed in. The box's response, and whether a folder was chosen with
/// "..." this frame (it is then in `value`).
pub fn folder_box(
    ui: &mut Ui,
    rc: Rect,
    value: &mut String,
    key: &str,
    empty: Option<&str>,
) -> (Response, bool) {
    const BUTTON: f32 = 22.0;
    const GAP: f32 = 6.0;
    // English places: the box first, "..." after it (on its left in a right-to-left interface).
    let e = rect(rc);
    let field = rect(Rect::from_min_max(
        e.min,
        pos2(e.right() - BUTTON - GAP, e.bottom()),
    ));
    let dots = rect(Rect::from_min_max(pos2(e.right() - BUTTON, e.top()), e.max));
    let typed = edit_light(ui, field, value, true, false);
    if let Some(hint) = empty
        && value.is_empty()
        && !typed.has_focus()
    {
        let p = ui.painter().clone();
        let ef = rect(field);
        fit(
            ui,
            &p,
            ef.left() + 5.0,
            baseline_in(field.top(), field.height()),
            hint,
            MUTED(),
            ef.right() - 4.0,
            ("folder-box-empty", key),
        );
    }
    if button_light(ui, dots, "...", ButtonKind::Normal, false).clicked() {
        let from = value.trim().to_owned();
        start_pick(ui.ctx(), key, move || {
            rfd::FileDialog::new().set_directory(from).pick_folder()
        });
    }
    let chose = match picked(ui.ctx(), key) {
        Some(dir) => {
            *value = dir.display().to_string();
            true
        }
        None => false,
    };
    (typed, chose)
}

/// A press gives a control the keys, as in Windows (egui focuses only text boxes on a click):
/// the arrows work in a radio group clicked, Ctrl+C in a field clicked. Its ring shows only
/// once the keyboard is used ([`keyboard_in_use`]).
pub fn focus_on_press(resp: &Response) {
    if resp.is_pointer_button_down_on() && !resp.has_focus() && resp.sense.senses_click() {
        resp.request_focus();
    }
}

/// egui clicks a focused control on Enter as on Space. A check box, radio button or tab answers
/// Space only, as in Windows: Enter is the dialog's default button (it ticked the box and
/// pressed OK). Links do open on Enter.
pub fn enter_is_not_a_click(ui: &Ui, mut resp: Response) -> Response {
    // egui marks a key's click FAKE_PRIMARY_CLICKED, not CLICKED (that one is the pointer's,
    // kept). Space in the same pass, or a screen reader's Click, still clicks.
    let enter_only = ui.input(|i| {
        i.key_pressed(egui::Key::Enter)
            && !i.key_pressed(egui::Key::Space)
            && !i.has_accesskit_action_request(resp.id, egui::accesskit::Action::Click)
    });
    // The focus egui's key click reads: `Response::has_focus` also wants the window focused,
    // which a window that takes keys without being activated is not (an off-screen copy).
    if enter_only && ui.memory(|m| m.has_focus(resp.id)) {
        resp.flags
            .remove(egui::response::Flags::FAKE_PRIMARY_CLICKED);
    }
    resp
}

/// A focused control that answers arrow keys (or Escape) itself keeps them: egui otherwise also
/// moves the focus to the next control on an arrow and drops it on Escape. Call each frame
/// with the control's response.
pub fn keep_keys(ui: &Ui, resp: &Response, horizontal: bool, vertical: bool, escape: bool) {
    if resp.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                resp.id,
                egui::EventFilter {
                    horizontal_arrows: horizontal,
                    vertical_arrows: vertical,
                    escape,
                    ..Default::default()
                },
            )
        });
    }
}

/// Type-ahead, as Windows lists and drop-downs have it: letters typed while it has the keys
/// pick the next of its `n` items whose `label` starts with them (typed within a second of
/// each other; one letter again and again goes through the items starting with it). `key`
/// keeps what was typed. Returns the item to choose.
pub fn typed_match(
    ui: &Ui,
    key: egui::Id,
    n: usize,
    current: Option<usize>,
    label: impl Fn(usize) -> String,
) -> Option<usize> {
    let typed: String = ui.input(|i| {
        if i.modifiers.ctrl || i.modifiers.alt || i.modifiers.command {
            return String::new();
        }
        i.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect::<String>()
    });
    let typed: String = typed.chars().filter(|c| !c.is_control()).collect();
    // Space alone is a key of its own (it ticks a row), not a name's first letter.
    if typed.trim().is_empty() || n == 0 {
        return None;
    }
    let now = ui.input(|i| i.time);
    let (mut buf, at) = ui
        .data(|d| d.get_temp::<(String, f64)>(key))
        .unwrap_or_default();
    if now - at > 1.0 {
        buf.clear();
    }
    buf.push_str(&typed.to_lowercase());
    ui.data_mut(|d| d.insert_temp(key, (buf.clone(), now)));
    let first = buf.chars().next().unwrap_or_default();
    let repeated = buf.chars().all(|c| c == first);
    // The same letter again: the next item with it; else the first from here with the prefix.
    let (needle, start) = if repeated {
        (first.to_string(), current.map_or(0, |c| c + 1))
    } else {
        (buf, current.unwrap_or(0))
    };
    (0..n)
        .map(|k| (start + k) % n)
        .find(|&i| label(i).to_lowercase().starts_with(&needle))
}

/// A tab control's keys, as Windows has them: Ctrl+Tab / Ctrl+Page Down the next of its `n`
/// tabs, Ctrl+Shift+Tab / Ctrl+Page Up the previous one, wrapping. For a window's main tabs
/// (one tab control a window answers them).
pub fn tab_keys(ui: &Ui, n: usize, current: usize) -> Option<usize> {
    if n == 0 {
        return None;
    }
    let (next, prev) = ui.input_mut(|i| {
        let ctrl = egui::Modifiers::COMMAND;
        let ctrl_shift = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        (
            i.consume_key(ctrl, egui::Key::Tab) || i.consume_key(ctrl, egui::Key::PageDown),
            i.consume_key(ctrl_shift, egui::Key::Tab) || i.consume_key(ctrl, egui::Key::PageUp),
        )
    });
    match (next, prev) {
        (true, _) => Some((current + 1) % n),
        (_, true) => Some((current + n - 1) % n),
        _ => None,
    }
}

/// A radio group's keys, as Windows has them: while one of the group's buttons (`group`, in
/// order) has the focus, Up / Left and Down / Right move the focus to the previous / next
/// enabled one, wrapping, and choose it. Returns the one chosen.
pub fn radio_keys(ui: &Ui, group: &[Response]) -> Option<usize> {
    let at = group.iter().position(Response::has_focus)?;
    keep_keys(ui, &group[at], true, true, false);
    let step: isize = if take_key(ui, egui::Key::ArrowDown) || take_key(ui, egui::Key::ArrowRight) {
        1
    } else if take_key(ui, egui::Key::ArrowUp) || take_key(ui, egui::Key::ArrowLeft) {
        -1
    } else {
        return None;
    };
    let n = group.len() as isize;
    let next = (1..n)
        .map(|k| (at as isize + step * k).rem_euclid(n) as usize)
        .find(|&j| group[j].sense.senses_click())?;
    group[next].request_focus();
    if ui.ctx().current_pass_index() == 0 {
        ui.ctx().request_discard("radio group arrow");
    }
    Some(next)
}

/// Etched horizontal separator in English rect `x, y, w × 2`: `#a0a0a0` over `#ffffff`, the
/// white line 1 px longer so it covers the far end.
pub fn etched_h(p: &Painter, x: f32, y: f32, w: f32) {
    let x = rect(Rect::from_min_size(pos2(x, y), vec2(w, 2.0))).left();
    hline(p, x, x + w - 2.0, y, ETCH_SHADOW());
    px(p, x + w - 1.0, y, ETCH_LIGHT());
    hline(p, x, x + w - 1.0, y + 1.0, ETCH_LIGHT());
}

/// Etched vertical separator in English rect `x, y, 2 × h`.
pub fn etched_v(p: &Painter, x: f32, y: f32, h: f32) {
    let x = rect(Rect::from_min_size(pos2(x, y), vec2(2.0, h))).left();
    vline(p, x, y, y + h - 2.0, ETCH_SHADOW());
    px(p, x, y + h - 1.0, ETCH_LIGHT());
    vline(p, x + 1.0, y, y + h - 1.0, ETCH_LIGHT());
}

/// [`fill`] in English pixels (inclusive): on screen in a mirrored surface.
pub fn fill_l(p: &Painter, x0: f32, y0: f32, x1: f32, y1: f32, c: Color32) {
    let (a, b) = (mcol(x0), mcol(x1));
    fill(p, a.min(b), y0, a.max(b), y1, c);
}

/// [`px`] at an English pixel.
pub fn px_l(p: &Painter, x: f32, y: f32, c: Color32) {
    px(p, mcol(x), y, c);
}

/// Windows XP's column headers (`[controls] header = "luna"`, `palette::HeaderLook`): the
/// header's last three rows, English pixels `x0..=x1` ending at row `bottom`, shading toward
/// the dividers' colour; under the pointer the theme's button glow (XP's orange). Nothing for
/// flat headers.
pub fn header_shade(p: &Painter, x0: f32, x1: f32, bottom: f32, hot: bool) {
    use crate::derive::mix;
    if crate::theme::current().controls.header != crate::palette::HeaderLook::Luna {
        return;
    }
    let c = crate::theme::colors();
    let rows = if hot && c.button_glow.a() > 0 {
        let g = c.button_glow;
        [mix(c.header, g, 0.55), g, crate::derive::shade(g, -0.06)]
    } else {
        [
            mix(c.header, c.header_line, 0.5),
            c.header_line,
            c.header_sep,
        ]
    };
    for (i, row) in rows.into_iter().enumerate() {
        let y = bottom - 2.0 + i as f32;
        fill_l(p, x0, y, x1, y, row);
    }
}

/// A divider between two column headers at English pixel column `x`, header rows `top..=bottom`,
/// in `line`: the header's whole height (flat headers), or Windows XP's, inset from both ends
/// with a light line after it.
pub fn header_divider(p: &Painter, x: f32, top: f32, bottom: f32, line: Color32) {
    if crate::theme::current().controls.header == crate::palette::HeaderLook::Luna {
        let (top, bottom) = (top + 3.0, bottom - 4.0);
        fill_l(p, x, top, x, bottom, line);
        fill_l(
            p,
            x + 1.0,
            top,
            x + 1.0,
            bottom,
            crate::theme::colors().gloss,
        );
    } else {
        fill_l(p, x, top, x, bottom, line);
    }
}

/// One tab of a light tab control: its x range (inclusive, from the client origin) when
/// selected and when not (Windows draws the selected tab wider).
pub struct LightTab {
    pub label: &'static str,
    pub sel: (f32, f32),
    pub unsel: (f32, f32),
}

/// A translated row of tabs, sized to their labels as Windows sizes them: each `pad` px either
/// side of its (translated) label, from English x `start`, `gap` px apart. A row longer than
/// `right` caps the widest tabs to share the room and cuts their labels with "...".
/// (x0, x1, label shown) per tab, English x.
pub fn tab_row(
    p: &Painter,
    labels: &[&str],
    start: f32,
    right: f32,
    gap: f32,
    pad: f32,
) -> Vec<(f32, f32, String)> {
    let widths: Vec<f32> = labels
        .iter()
        .map(|s| text_width(p, s).ceil() + 2.0 * pad)
        .collect();
    let room = right - start - gap * labels.len().saturating_sub(1) as f32;
    let cap = width_cap(&widths, room);
    let mut x0 = start;
    labels
        .iter()
        .zip(widths)
        .map(|(s, w)| {
            let w = w.min(cap);
            let shown = ellipsize(p, &tahoma(), s, w - 2.0 * pad);
            let tab = (x0, x0 + w, shown);
            x0 += w + gap;
            tab
        })
        .collect()
}

/// The largest whole width `c` with Σ min(wᵢ, c) ≤ `room` (infinite when everything fits): the
/// narrow ones keep their width, the wide ones share what is left.
pub fn width_cap(widths: &[f32], room: f32) -> f32 {
    let mut sorted = widths.to_vec();
    sorted.sort_by(f32::total_cmp);
    let mut used = 0.0;
    for (k, w) in sorted.iter().enumerate() {
        let rest = (sorted.len() - k) as f32;
        if used + w * rest > room {
            return ((room - used) / rest).floor();
        }
        used += w;
    }
    f32::INFINITY
}

#[cfg(test)]
mod tab_row_tests {
    #[test]
    fn the_widest_share_what_is_left() {
        assert_eq!(super::width_cap(&[50.0, 60.0], 200.0), f32::INFINITY);
        // 40 keeps its width; 100 and 120 share the remaining 120.
        assert_eq!(super::width_cap(&[100.0, 40.0, 120.0], 160.0), 60.0);
    }
}

/// Light tab control in `rc` (client rect of the whole control): the pane and the tabs.
/// Returns the tab clicked this frame.
pub fn tabs_light(
    ui: &mut Ui,
    o: Pos2,
    rc: Rect,
    tabs: &[LightTab],
    selected: usize,
) -> Option<usize> {
    let p = ui.painter().clone();
    let border = HEADER_LINE();
    let shadow = TAB_UNSELECTED();
    // Pane: x rc.left ..= right − 3, y top + 20 ..= bottom − 2, then a 2 px / 1 px shadow.
    let (l, t, rr, b) = (
        rc.left(),
        rc.top() + 20.0,
        rc.right() - 3.0,
        rc.bottom() - 2.0,
    );
    fill(&p, l, t, rr, b, LIGHT_PAGE());
    hline(&p, l, rr, t, border);
    hline(&p, l, rr, b, border);
    vline(&p, l, t, b, border);
    vline(&p, rr, t, b, border);
    fill(&p, rr + 1.0, t, rr + 2.0, b + 1.0, shadow);
    hline(&p, l, rr + 2.0, b + 1.0, shadow);
    // (selected range, unselected range, label x, label shown), from the client origin.
    type Placed = ((f32, f32), (f32, f32), f32, String);
    let placed: Vec<Placed> = if tabs.iter().all(|t| crate::i18n::t(t.label) == t.label) {
        tabs.iter()
            .map(|t| (t.sel, t.unsel, t.sel.0 + 8.0, t.label.to_owned()))
            .collect()
    } else {
        // A translation: tabs sized to their labels from the first tab's place, within the pane
        // (the selected one 2 px wider each side).
        let labels: Vec<&str> = tabs.iter().map(|t| crate::i18n::t(t.label)).collect();
        let (start, left) = tabs.first().map_or((0.0, 0.0), |t| (t.unsel.0, t.sel.0));
        tab_row(&p, &labels, start, left + rc.width() - 3.0 - 2.0, 2.0, 8.0)
            .into_iter()
            .map(|(x0, x1, shown)| {
                let lx = x0 + ((x1 - x0 - text_width(&p, &shown)) / 2.0).floor();
                ((x0 - 2.0, x1 + 2.0), (x0, x1), lx, shown)
            })
            .collect()
    };
    let mut clicked = None;
    // The strip as a tab list in the accessibility tree, the tabs its children: UI Automation
    // and AT-SPI read a tab's "of n" from its container, never from the tab itself — so the
    // count is the strip's, as the download list carries its rows' (list.rs, #1407).
    let mut strip_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_min_max(rc.min, pos2(rc.right(), t)))
            .accessibility_role(egui::accesskit::Role::TabList),
    );
    ui.ctx().accesskit_node_builder(strip_ui.unique_id(), |n| {
        n.set_size_of_set(tabs.len());
    });
    let ui = &mut strip_ui;
    let mut draw = |i: usize, tab: &LightTab, sel: bool| {
        let (sel_x, unsel_x, label_x, shown) = &placed[i];
        let (x0, x1) = if sel { *sel_x } else { *unsel_x };
        // English pixel columns; the tabs run from the leading edge.
        let (a, b) = (mcol(o.x + x0), mcol(o.x + x1));
        let (x0, x1) = (a.min(b), a.max(b));
        let y0 = if sel { rc.top() } else { rc.top() + 2.0 };
        let hit = Rect::from_min_max(pos2(x0, y0), pos2(x1 + 1.0, t));
        // Keyed by the control's place and the tab's index: its x changes when it is chosen,
        // and the focus must stay on it.
        // One Tab stop, the chosen tab (Windows' tab control); the arrows choose.
        let sense = if sel { Sense::click() } else { pointer_only() };
        let id_of =
            |ui: &Ui, k: usize| widget_id(ui, ("tab-light", rc.min.x as i32, rc.min.y as i32, k));
        let resp = ui.interact(hit, id_of(ui, i), sense);
        focus_on_press(&resp);
        expose(
            &resp,
            egui::Role::Tab,
            crate::i18n::t(tab.label),
            true,
            Some(sel),
        );
        // "tab i of n", as a Windows tab control says it (#1407).
        position_in_set(&resp, i, tabs.len());
        let resp = enter_is_not_a_click(ui, resp);
        if resp.clicked() && !sel {
            clicked = Some(i);
        }
        if sel {
            keep_keys(ui, &resp, true, false, false);
            if resp.has_focus() {
                let last = tabs.len().saturating_sub(1) as isize;
                let fwd = if rtl() { -1 } else { 1 };
                let to = if take_key(ui, egui::Key::ArrowRight) {
                    Some(i as isize + fwd)
                } else if take_key(ui, egui::Key::ArrowLeft) {
                    Some(i as isize - fwd)
                } else if take_key(ui, egui::Key::Home) {
                    Some(0)
                } else if take_key(ui, egui::Key::End) {
                    Some(last)
                } else {
                    None
                };
                if let Some(to) = to.map(|t| t.clamp(0, last) as usize).filter(|t| *t != i) {
                    clicked = Some(to);
                    let next = id_of(ui, to);
                    ui.memory_mut(|m| m.request_focus(next));
                }
            }
        }
        let face = if sel {
            LIGHT_PAGE()
        } else if resp.hovered() {
            TAB_HOT()
        } else {
            shadow
        };
        fill(&p, x0, y0, x1, t, face);
        hline(&p, x0 + 1.0, x1 - 1.0, y0, border);
        vline(&p, x0, y0 + 1.0, t, border);
        vline(&p, x1, y0 + 1.0, t, border);
        if sel {
            // Open at the bottom: the pane's top line stops at the tab.
            hline(&p, x0 + 1.0, x1 - 1.0, t, LIGHT_PAGE());
        } else {
            hline(&p, x0, x1, t, border);
        }
        let base = if sel {
            rc.top() + 13.0
        } else {
            rc.top() + 15.0
        };
        let full = crate::i18n::t(tab.label);
        let drawn = text(&p, o.x + label_x, base, shown, LIGHT_TEXT());
        // Over the tab's face (drawn before it, the face hid it).
        show_focus(ui, &resp, hit.shrink(2.0));
        if shown != full {
            full_on_hover(ui, drawn, ("tab-light-label", i), full);
        }
    };
    for (i, tab) in tabs.iter().enumerate().filter(|(i, _)| *i != selected) {
        draw(i, tab, false);
    }
    if let Some(tab) = tabs.get(selected) {
        draw(selected, tab, true);
    }
    clicked
}

#[cfg(test)]
mod tab_list_tests {
    use super::*;
    use egui::accesskit::{Role, TreeUpdate};

    fn pass(count: usize, selected: usize) -> TreeUpdate {
        let ctx = egui::Context::default();
        let mut defs = egui::FontDefinitions::default();
        install_fonts(&mut defs, None);
        ctx.set_fonts(defs);
        ctx.enable_accesskit();
        let labels = ["One", "Two", "Three", "Four"];
        let tabs: Vec<LightTab> = (0..count)
            .map(|i| LightTab {
                label: labels[i],
                sel: (i as f32 * 60.0, i as f32 * 60.0 + 62.0),
                unsel: (i as f32 * 60.0 + 2.0, i as f32 * 60.0 + 60.0),
            })
            .collect();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(500.0, 400.0))),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let rc = Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(400.0, 300.0));
            tabs_light(ui, pos2(10.0, 10.0), rc, &tabs, selected);
        });
        out.textures_delta.clear();
        out.platform_output
            .accesskit_update
            .expect("AccessKit is on")
    }

    #[test]
    fn the_strip_is_a_tab_list_holding_its_tabs() {
        // UI Automation and AT-SPI read a tab's "of n" from its container (#1407): the strip
        // says the count, the tabs are its children, each with its place.
        let u = pass(3, 1);
        let strip = u
            .nodes
            .iter()
            .find(|(_, n)| n.role() == Role::TabList)
            .map(|(_, n)| n)
            .expect("the strip is a tab list");
        assert_eq!(strip.size_of_set(), Some(3));
        let mut tabs: Vec<&egui::accesskit::Node> = u
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == Role::Tab)
            .map(|(_, n)| n)
            .collect();
        assert_eq!(tabs.len(), 3);
        tabs.sort_by_key(|n| n.position_in_set());
        for (i, tab) in tabs.iter().enumerate() {
            assert_eq!(tab.position_in_set(), Some(i));
        }
        for (id, _) in u.nodes.iter().filter(|(_, n)| n.role() == Role::Tab) {
            assert!(
                strip.children().contains(id),
                "every tab is the tab list's child"
            );
        }
    }
}

/// The 8 × 5 "v" of drop-downs, its top-left at `at`.
pub fn chevron_light(p: &Painter, at: Pos2, enabled: bool) {
    let c = if enabled {
        CHEVRON()
    } else {
        CHEVRON_DISABLED()
    };
    p.line(
        vec![
            at + vec2(0.5, 0.5),
            at + vec2(4.0, 4.0),
            at + vec2(7.5, 0.5),
        ],
        Stroke::new(1.2, c),
    );
}

/// The frame of a light drop-down (combo or date picker): rounded `#c8c8c8` border, `#fefefe`
/// fill; enabled ones darken on hover and take the accent border while open.
/// A small button's face (a spin box's halves, the icon buttons): a push button's colours in
/// every state ([`button_colors`]): they had their own, and a disabled one looked hovered.
pub fn button_like(p: &Painter, rc: Rect, state: State) {
    let kind = if state == State::Disabled {
        ButtonKind::Disabled
    } else {
        ButtonKind::Normal
    };
    let face = button_colors(kind, state, crate::theme::colors());
    paint_button(p, rc, kind, state, &face, Shape::Small);
}

pub fn dropdown_frame_light(p: &Painter, rc: Rect, state: State) {
    // Drawn as a button (Windows 11 draws its drop-downs so): the same faces and states, in
    // the current theme; open, the accent border and no bottom edge (its list is out).
    let open = state == State::Open;
    let kind = if state == State::Disabled {
        ButtonKind::Disabled
    } else {
        ButtonKind::Normal
    };
    let face = button_colors(
        kind,
        if open { State::Hot } else { state },
        crate::theme::colors(),
    );
    // Open: the accent all round (its bottom too: the list is out).
    let face = if open {
        Face {
            border: accent(),
            bottom: accent(),
            ..face
        }
    } else {
        face
    };
    paint_button(p, rc, kind, state, &face, Shape::DropDown);
}

/// The accent (Windows' blue): borders of open and focused controls.
pub fn accent() -> Color32 {
    crate::theme::colors().accent
}

/// Light drop-down list (CBS_DROPDOWNLIST): the chosen item and a chevron; a click opens the
/// list under it. Returns the item chosen this frame.
pub fn combo_light(
    ui: &mut Ui,
    rc: Rect,
    items: &[&str],
    selected: usize,
    enabled: bool,
    id: &str,
) -> Option<usize> {
    combo_light_icons(ui, rc, items, &[], selected, enabled, id)
}

/// [`combo_light`] named `name` (English, translated here) for screen readers: one with no
/// caption of its own before it, beside another control on that control's row (Download video's
/// file type, after File name).
pub fn combo_light_named(
    ui: &mut Ui,
    rc: Rect,
    items: &[&str],
    selected: usize,
    enabled: bool,
    id: &str,
    name: &str,
) -> Option<usize> {
    let chosen = combo_light(ui, rc, items, selected, enabled, id);
    let button = widget_id(ui, ("combo-light", id)).with("button");
    let name = crate::i18n::t(name).to_owned();
    ui.ctx()
        .accesskit_node_builder(button, |node| node.set_label(name));
    chosen
}

/// [`combo_light`] whose items start with `icons` (one per item, by index; none past its end),
/// on its face and in its list (#2008): Options' category, Download Later's queue, Sites Logins'
/// browser. The same icon each thing has elsewhere in MDM.
pub fn combo_light_icons(
    ui: &mut Ui,
    rc: Rect,
    items: &[&str],
    icons: &[ItemIcon],
    selected: usize,
    enabled: bool,
    id: &str,
) -> Option<usize> {
    let key = widget_id(ui, ("combo-light", id));
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(rc, key.with("button"), sense);
    pass_focus_on(ui, &resp, enabled);
    let resp = opener_click(ui, resp);
    focus_on_press(&resp);
    keep_keys(ui, &resp, false, true, false);
    let mut open = ui.data(|d| d.get_temp::<bool>(key).unwrap_or(false)) && enabled;
    if enabled && take_open_for_shot(id) {
        open = true;
    }
    let popup_id = format!("combo-light-{}", key.short_debug_format());
    let mut chosen = None;
    let last = items.len().saturating_sub(1);
    // egui clicks a focused control on Enter too: on a closed one Enter is the dialog's default
    // button, not an opener.
    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
    if resp.clicked() && !enter {
        open = !open;
    }
    // The keys, as a Windows drop-down list has them (an open list's are the popup's).
    if resp.has_focus() && enabled && !items.is_empty() && !open {
        let opener = ui.input_mut(|i| {
            i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowDown)
                || i.consume_key(egui::Modifiers::NONE, egui::Key::F4)
        });
        if opener {
            open = true;
            crate::chrome::start_at(ui.ctx(), &popup_id, selected.min(last));
        }
        let to = if take_key(ui, egui::Key::ArrowDown) {
            Some((selected + 1).min(last))
        } else if take_key(ui, egui::Key::ArrowUp) {
            Some(selected.saturating_sub(1))
        } else if take_key(ui, egui::Key::Home) {
            Some(0)
        } else if take_key(ui, egui::Key::End) {
            Some(last)
        } else {
            None
        };
        // Typing picks the item starting with it (the arrows change the choice too).
        let typed = typed_match(ui, key.with("typed"), items.len(), Some(selected), |i| {
            crate::i18n::t(items[i]).to_owned()
        });
        // Closed: the arrows change the choice itself.
        if let Some(i) = to.or(typed).filter(|i| *i != selected) {
            chosen = Some(i);
        }
    }
    let p = ui.painter().clone();
    dropdown_frame_light(&p, rc, State::of(&resp, enabled).open_if(open));
    let color = if enabled {
        LIGHT_TEXT()
    } else {
        LIGHT_DISABLED()
    };
    // Items are shown in the interface language (data such as numbers passes through as is).
    let full = crate::i18n::t(items.get(selected).copied().unwrap_or(""));
    expose_value(&resp, egui::Role::ComboBox, full, enabled);
    if enabled && let Some(i) = assistive_choice(&resp, items, &mut open) {
        chosen = Some(i).filter(|i| *i != selected);
    }
    // The chosen item's icon before its label.
    let room = if let Some(icon) = icons.get(selected) {
        item_icon(ui, &p, icon, face_icon_rect(rc), color, enabled);
        ITEM_ICON_ROOM
    } else {
        0.0
    };
    // Cut with "..." before the chevron when too long (a translation), whole on hover.
    let label = ellipsize(&p, &tahoma(), full, rc.width() - 5.0 - 19.0 - room);
    let drawn = text_start(
        &p,
        tahoma(),
        lead(rc) + (FACE_LEAD + room) * fwd(),
        rc.top() + 13.0,
        &label,
        color,
    );
    if label != full && !open {
        full_on_hover(ui, drawn, ("combo-light-label", id), full);
    }
    // The chevron at the trailing edge.
    let chevron_x = if rtl() {
        rc.left() + 5.0
    } else {
        rc.right() - 13.0
    };
    chevron_light(&p, pos2(chevron_x, rc.top() + 8.0), enabled);
    // Over the face (drawn before it, the face hid it).
    show_focus(ui, &resp, rc.shrink(3.0));
    // A phone: the choices in a modal dialog of radio rows, as Android's own choices are, never
    // a list dropping from the box.
    if open && crate::app::phone::active(ui.ctx()) {
        let options: Vec<String> = items
            .iter()
            .map(|s| crate::chrome::plain(crate::i18n::t(s)).0)
            .collect();
        let mut d = crate::phonekit::Dialog::choice("", options, Some(selected));
        match crate::phonekit::dialog(ui.ctx(), key.with("phone-choice"), &mut d) {
            crate::phonekit::DialogOut::Chose(i) => {
                open = false;
                chosen = Some(i).filter(|i| *i != selected);
            }
            crate::phonekit::DialogOut::Open => {}
            _ => open = false,
        }
        ui.data_mut(|d| d.insert_temp(key, open));
        return chosen;
    }
    if open {
        // The list: the shared popup (a window of its own, never clipped by the dialog, kept on
        // the screen; the keys, the pointer), the choice marked.
        use crate::chrome::{MenuEntry, PopupResult, label as menu_label};
        let entries: Vec<MenuEntry<usize>> = items
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let shown = crate::i18n::t(s).replace('&', "&&");
                MenuEntry::Radio(menu_label(&shown), i, true, i == selected)
            })
            .collect();
        match crate::chrome::popup_list(ui.ctx(), &popup_id, rc, &entries, &|i| {
            icons.get(*i).cloned()
        }) {
            PopupResult::Chosen(i) => {
                open = false;
                chosen = Some(i).filter(|i| *i != selected);
                resp.request_focus();
            }
            PopupResult::Dismissed => {
                open = false;
                resp.request_focus();
            }
            PopupResult::Open | PopupResult::Neighbor(_) => {}
        }
        // The keys went to the list: the dialog's default button doesn't take Enter too.
        take_key(ui, egui::Key::Enter);
    }
    ui.data_mut(|d| d.insert_temp(key, open));
    chosen
}

/// A button that opens a menu (Download complete's Snooze, #741): its label and a chevron on a
/// drop-down's face, in the current theme. A click, Space, Alt+Down or F4 opens `items` (English,
/// translated here) under it, in the shared popup; Enter stays the window's default button's.
/// Returns the item picked this frame.
pub fn menu_button(ui: &mut Ui, rc: Rect, label: &str, items: &[&str], id: &str) -> Option<usize> {
    let key = widget_id(ui, ("menu-button", id));
    let resp = ui.interact(rc, key.with("button"), Sense::click());
    pass_focus_on(ui, &resp, true);
    let resp = opener_click(ui, resp);
    focus_on_press(&resp);
    let mut open = ui.data(|d| d.get_temp::<bool>(key).unwrap_or(false));
    let popup_id = format!("menu-button-{}", key.short_debug_format());
    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
    if resp.clicked() && !enter {
        open = !open;
    }
    if resp.has_focus() && !open {
        let opener = ui.input_mut(|i| {
            i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowDown)
                || i.consume_key(egui::Modifiers::NONE, egui::Key::F4)
        });
        if opener {
            open = true;
            crate::chrome::start_at(ui.ctx(), &popup_id, 0);
        }
    }
    let p = ui.painter().clone();
    dropdown_frame_light(&p, rc, State::of(&resp, true).open_if(open));
    let shown = crate::i18n::t(label);
    expose(&resp, egui::Role::Button, shown, true, None);
    let text = ellipsize(&p, &tahoma(), shown, rc.width() - 8.0 - 19.0);
    text_start(
        &p,
        tahoma(),
        lead(rc) + 8.0 * fwd(),
        rc.top() + 14.0,
        &text,
        TEXT(),
    );
    let chevron_x = if rtl() {
        rc.left() + 6.0
    } else {
        rc.right() - 14.0
    };
    chevron_light(&p, pos2(chevron_x, rc.top() + 8.0), true);
    show_focus(ui, &resp, rc.shrink(3.0));
    let mut chosen = None;
    // A phone: the menu's items as rows of a bottom sheet, as Android's menus are.
    if open && crate::app::phone::active(ui.ctx()) {
        let ctx = ui.ctx().clone();
        let (picked, closed) = crate::phonekit::sheet(&ctx, key.with("phone-sheet"), None, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut picked = None;
            for (i, s) in items.iter().enumerate() {
                let text = crate::chrome::plain(crate::i18n::t(s)).0;
                let row = crate::phonekit::Row::new(&text);
                if crate::phonekit::row(ui, key.with(("phone-item", i)), &row).clicked() {
                    picked = Some(i);
                }
            }
            picked
        });
        if picked.is_some() || closed {
            open = false;
            chosen = picked;
        }
        ui.data_mut(|d| d.insert_temp(key, open));
        return chosen;
    }
    if open {
        use crate::chrome::{MenuEntry, PopupResult, label as menu_label};
        let entries: Vec<MenuEntry<usize>> = items
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let shown = crate::i18n::t(s).replace('&', "&&");
                MenuEntry::Item(menu_label(&shown), i, true, false)
            })
            .collect();
        // Under the button from its leading edge (a menu's top-right in right to left).
        let at = lead_bottom(rc);
        match crate::chrome::popup(
            ui.ctx(),
            crate::chrome::MenuKind::Context,
            &popup_id,
            at,
            &entries,
            &|_| None,
        ) {
            PopupResult::Chosen(i) => {
                open = false;
                chosen = Some(i);
            }
            PopupResult::Dismissed => {
                open = false;
                resp.request_focus();
            }
            PopupResult::Open | PopupResult::Neighbor(_) => {}
        }
        // The keys went to the menu: the window's default button doesn't take Enter too.
        take_key(ui, egui::Key::Enter);
    }
    ui.data_mut(|d| d.insert_temp(key, open));
    chosen
}

/// A [`menu_button`]'s width for `label` in this language: its text, its chevron and their
/// margins, between `min` and `max`.
pub fn menu_button_width(p: &Painter, label: &str, min: f32, max: f32) -> f32 {
    (text_width(p, crate::i18n::t(label)) + 8.0 + 22.0)
        .round()
        .clamp(min, max)
}

/// A spin box's arrows in `zone` ([`spin_zone`]): up and down halves inside the box, without
/// borders of their own, tinted under the pointer and pressed as the box's other parts are.
/// Returns +1 / −1 for a click (held: repeats), 0 otherwise.
pub fn spin_arrows(ui: &mut Ui, rc: Rect, enabled: bool, id: &str) -> i32 {
    let p = ui.painter().clone();
    let half = (rc.height() / 2.0).floor();
    let up = Rect::from_min_size(rc.min, vec2(rc.width(), half));
    let down = Rect::from_min_max(pos2(rc.left(), rc.top() + half), rc.max);
    let mut step = 0;
    for (i, part, dir) in [(0, up, 1), (1, down, -1)] {
        let sense = if enabled {
            pointer_only()
        } else {
            Sense::hover()
        };
        let r = ui.interact(part, widget_id(ui, ("updown-light", id, i)), sense);
        pass_focus_on(ui, &r, enabled);
        let name = if dir > 0 {
            // i18n: a spin box's arrow, for screen readers: one more
            crate::i18n::t("Increase")
        } else {
            // i18n: a spin box's arrow, for screen readers: one less
            crate::i18n::t("Decrease")
        };
        expose(&r, egui::Role::Button, name, enabled, None);
        let state = if !enabled {
            State::Disabled
        } else if r.is_pointer_button_down_on() {
            State::Pressed
        } else if r.hovered() {
            State::Hot
        } else {
            State::Normal
        };
        if let Some(tint) = subtle_fill(state, crate::theme::colors()) {
            p.rect_filled(part.shrink(1.0), crate::theme::metrics().part_radius, tint);
        }
        let c = part.center();
        let arrow = if enabled {
            LIGHT_TEXT()
        } else {
            CHEVRON_DISABLED()
        };
        let pts = if dir > 0 {
            vec![c + vec2(-3.0, 1.5), c + vec2(3.0, 1.5), c + vec2(0.0, -1.5)]
        } else {
            vec![
                c + vec2(-3.0, -1.5),
                c + vec2(3.0, -1.5),
                c + vec2(0.0, 1.5),
            ]
        };
        p.add(egui::Shape::convex_polygon(pts, arrow, Stroke::NONE));
        // Held, it keeps counting.
        if auto_repeat(ui, &r) {
            step = dir;
        }
    }
    step
}

/// A flat 19 × 21 button with a 16 × 16 icon (the Scheduler's move up / down / remove), its
/// `tip` (English, translated here) on hover.
pub fn icon_button_light(ui: &mut Ui, rc: Rect, id: &str, enabled: bool, tip: &str) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(rc, widget_id(ui, ("icon-button-light", id)), sense);
    pass_focus_on(ui, &resp, enabled);
    expose(
        &resp,
        egui::Role::Button,
        crate::i18n::t(tip),
        enabled,
        None,
    );
    let p = ui.painter();
    button_like(p, rc, State::of(&resp, enabled));
    show_focus(ui, &resp, rc.shrink(2.0));
    // No label of its own: its tooltip says what it does (translated).
    resp.on_hover_text(crate::i18n::t(tip))
}

/// The flat icon button with our "to the notification area" glyph, drawn in the text ink: hides
/// a window to the tray (#63) where the system draws the title bar (Linux, macOS). `tip` is
/// English, translated here.
#[cfg_attr(windows, allow(dead_code))]
pub fn to_tray_button(ui: &mut Ui, rc: Rect, id: &str, tip: &str) -> Response {
    let resp = icon_button_light(ui, rc, id, true, tip);
    to_tray_glyph(
        ui.painter(),
        rc.center().round(),
        Stroke::new(1.0, LIGHT_TEXT()),
        rtl(),
    );
    resp
}

/// The flat icon button with a × drawn in the text ink: closes a borderless window of ours that
/// has no title bar (the tray icon's panel, #1365). `tip` is English, translated here.
pub fn close_button(ui: &mut Ui, rc: Rect, id: &str, tip: &str) -> Response {
    let resp = icon_button_light(ui, rc, id, true, tip);
    let c = rc.center().round();
    let ink = Stroke::new(1.0, LIGHT_TEXT());
    // Close's cross, 8 px across, its strokes through pixel centres.
    let (a, b) = (
        c + vec2(-4.0, -4.0) + vec2(0.5, 0.5),
        c + vec2(4.0, 4.0) + vec2(0.5, 0.5),
    );
    ui.painter().line_segment([a, b], ink);
    ui.painter()
        .line_segment([pos2(a.x, b.y), pos2(b.x, a.y)], ink);
    resp
}

/// The flat icon button with three dots drawn in the text ink: opens a borderless window's own
/// menu (mini mode's, #2689), as its right-click does. `tip` is English, translated here.
pub fn menu_dots_button(ui: &mut Ui, rc: Rect, id: &str, tip: &str) -> Response {
    let resp = icon_button_light(ui, rc, id, true, tip);
    let c = rc.center().round();
    for dx in [-4.0, 0.0, 4.0] {
        ui.painter().rect_filled(
            Rect::from_min_size(c + vec2(dx - 1.0, -1.0), vec2(2.0, 2.0)),
            0.0,
            LIGHT_TEXT(),
        );
    }
    resp
}

/// Our "minimize it away to the notification area" glyph (#63; our own drawing): Minimize's dash
/// at its height, shortened to 6 of its 10 px on the start side, and from its end a 45° arrow
/// (shaft about 5.7 px, open head) down towards the screen's corner where the tray is. No
/// vertical arrow and no tray box, so it reads neither as "download" nor as "restore". Right to
/// left it is mirrored, pointing down to the left: Windows in a right-to-left language mirrors its
/// taskbar, the notification area at the bottom left, and our caption mirrors with it. Centred on
/// `c` in `ink`. The title bar's hide button, and the tab-row button where the system draws the
/// title bar.
fn to_tray_glyph(p: &Painter, c: Pos2, ink: Stroke, rtl: bool) {
    to_tray_glyph_sized(p, c, ink, rtl, 1.0);
}

/// [`to_tray_glyph`] `size` times as large.
fn to_tray_glyph_sized(p: &Painter, c: Pos2, ink: Stroke, rtl: bool, size: f32) {
    let s = if rtl { -size } else { size };
    let at = |x: f32, y: f32| c + vec2(s * x, size * y);
    // The dash, where Minimize's is (y + 0.5 keeps a 1 px line on the pixel grid).
    p.line_segment([at(-5.0, 0.5), at(1.0, 0.5)], ink);
    // The arrow from the dash's end, down to the end side at 45°, and its open head; the head's
    // strokes on half pixels, so they stay one pixel wide at 100 %.
    p.line_segment([at(1.0, 0.5), at(4.5, 4.0)], ink);
    p.add(egui::Shape::line(
        vec![at(4.5, 1.5), at(4.5, 4.5), at(1.5, 4.5)],
        ink,
    ));
}

/// A title bar we draw ourselves, with Windows 11's caption buttons (#63). Used on Windows,
/// where the progress window's frame is ours (win32::progress_frame); Linux and macOS keep the
/// system's decorations, whose title bars take no buttons of ours (and Wayland places them
/// itself), so the hide button sits in the tab row there.
pub mod caption {
    #![cfg_attr(not(windows), allow(dead_code))]
    use super::*;

    crate::theme::themed! {
        /// A title bar we draw ourselves (Windows 11's caption, both themes).
        pub CAPTION_BG => caption;
        pub CAPTION_INK => caption_text;
        /// A caption button's hover and pressed tints over the bar: WinUI's caption tokens, as
        /// Windows Terminal ships them (#0FFFFFFF / #09000000, #0AFFFFFF / #06000000).
        pub CAPTION_HOVER => caption_hot;
        pub CAPTION_PRESSED => caption_pressed;
        /// A button at rest, where the style shows one (GNOME's round buttons).
        CAPTION_BUTTON => caption_button;
        /// Close's hover red, and its glyph on it.
        CLOSE_HOVER => caption_close;
        CLOSE_INK => caption_close_text;
    }
    /// The title and glyphs while the window isn't the active one, and a greyed button's: the
    /// one disabled ink of every control.
    fn caption_ink_inactive() -> Color32 {
        crate::theme::colors().caption_text_inactive
    }
    /// A drawn title bar's height, in points (Windows 11's); its buttons' widths are the
    /// theme's chrome (`crate::chromespec`).
    pub const CAPTION_H: f32 = 32.0;
    /// Where the window's icon ends: the system menu's place in the title bar.
    pub const CAPTION_ICON_W: f32 = 32.0;

    /// How the theme's title bar is laid out (`palette::CaptionLook`).
    #[derive(Clone, Copy)]
    struct Style {
        /// One button's width (Close's its own: Windows 7's is wider), and the room after the
        /// last one at the window's end.
        button_w: f32,
        close_w: f32,
        end: f32,
        /// GNOME's and KDE's round buttons (a circle this wide), else Windows' tiles the bar's
        /// height.
        circle: Option<f32>,
        /// The window's icon at the start (the system menu's place).
        icon: bool,
        /// The title centred in the bar (else after the icon), and in bold.
        centred: bool,
        bold: bool,
        /// The era themes (#45): the bar and its buttons shaded in the era's way, each button
        /// a tile of this size (a zero width: its place's) with a face of its own at rest, hung
        /// from the bar's top (`hang`, Windows 7) or centred in it.
        era: Option<Shine>,
        tile: egui::Vec2,
        hang: bool,
        /// Windows 8: the buttons are flat tiles this high hung from the bar's top, their
        /// colours the theme's (`crate::chromespec`: Close red at rest on the active window).
        metro: Option<f32>,
        /// Keep the faces inside a system border over the window's edge ([`border_room`]).
        clear_border: bool,
    }

    /// The active theme's layout, from its chrome (`crate::chromespec`).
    fn style() -> Style {
        style_from(crate::chromespec::current())
    }

    /// How a title bar of `look`'s preset is laid out.
    #[cfg(test)]
    fn style_of(look: crate::palette::CaptionLook) -> Style {
        style_from(crate::chromespec::Chrome::preset(look))
    }

    /// How a title bar of chrome `c` is laid out: its sizes and places are data; the looks whose
    /// colours are still code take their painter from `c.base`.
    fn style_from(c: &crate::chromespec::Chrome) -> Style {
        use crate::chromespec::{Align, Place, Shape};
        use crate::palette::CaptionLook;
        let b = &c.buttons;
        let era = match c.base {
            CaptionLook::Luna => Some(Shine::Luna),
            CaptionLook::Aero => Some(Shine::Aero),
            CaptionLook::Aqua => Some(Shine::Aqua),
            _ => None,
        };
        Style {
            button_w: b.width,
            close_w: b.close_width,
            end: b.end,
            // GNOME's and KDE's round buttons (Mac OS X's are the era painter's).
            circle: (b.shape == Shape::Circle && era.is_none()).then_some(b.face_width),
            icon: c.caption.icon,
            centred: c.caption.align == Align::Centre,
            bold: c.caption.bold,
            era,
            tile: vec2(b.face_width, b.face_height),
            hang: b.place == Place::Hung && era.is_some(),
            metro: (b.place == Place::Hung && b.shape == Shape::Flat).then_some(b.face_height),
            clear_border: c.frame.clear_system_border,
        }
    }

    /// The bar's colour: the active one, or the theme's inactive one while the window isn't
    /// the active one (where it has one).
    fn bar_colour(active: bool) -> Color32 {
        let inactive = crate::theme::colors().caption_inactive;
        if !active && inactive.a() > 0 {
            inactive
        } else {
            CAPTION_BG()
        }
    }

    /// An era's bar, shaded from its top, where its chrome has no `[bar]` of its own: Windows
    /// 7's glassy halves (Windows XP's and Mac OS X's are their chrome's: one colour here).
    fn bar_stops(era: Shine, bar: Color32, g: Color32) -> Vec<(f32, Color32)> {
        use crate::derive::{mix, shade};
        match era {
            // Windows XP's rows are its chrome's (`[bar]`, assets/chrome/luna.toml), which every
            // theme on it inherits.
            Shine::Luna => vec![(0.0, bar)],
            // Windows 7's glass caption: one smooth fall from a lighter top to the bar's colour,
            // darkening a little faster toward the bottom (as measured on Windows 7's own caption
            // over a plain backdrop), then the glass frame's inner edge: a light row over a dark
            // one where the window's content starts. No split: only its buttons are two-halved
            // (the bar had a hard step at its middle).
            Shine::Aero => {
                let row = |n: f32| 1.0 - n / CAPTION_H;
                let (light, dark) = (mix(bar, g, 0.55), shade(bar, -0.45));
                vec![
                    (0.0, mix(bar, g, 0.42)),
                    (0.4, mix(bar, g, 0.275)),
                    (0.72, mix(bar, g, 0.16)),
                    (row(2.0), bar),
                    (row(2.0), light),
                    (row(1.0), light),
                    (row(1.0), dark),
                    (1.0, dark),
                ]
            }
            // Mac OS X's light grey falling to the bar's colour is its chrome's (`[bar]`,
            // assets/chrome/aqua.toml), which every theme on it inherits.
            Shine::Aqua => vec![(0.0, bar)],
        }
    }

    /// A caption button of a title bar we draw ourselves, from the window's end inwards: Close,
    /// Maximize, Minimize, then ours.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum CaptionButton {
        Close,
        Maximize,
        Minimize,
        /// Hide the window in the notification area (#63).
        ToTray,
    }

    impl CaptionButton {
        /// Its accessible name, English (translated where shown).
        fn name(self) -> &'static str {
            match self {
                // i18n: a window's title-bar button: closes the window
                CaptionButton::Close => crate::i18n::mark("Close"),
                // i18n: a window's title-bar button: makes the window fill the screen
                CaptionButton::Maximize => crate::i18n::mark("Maximize"),
                // i18n: a window's title-bar button: minimizes the window
                CaptionButton::Minimize => crate::i18n::mark("Minimize"),
                // i18n: tooltip of a button in a download's progress window: hides the window to the notification area (system tray); the download goes on
                CaptionButton::ToTray => crate::i18n::mark("Hide to the notification area"),
            }
        }

        /// Its own colour tables in the theme's chrome (`minimize`, `maximize`, `tray`); Close
        /// has Close's.
        fn own(self) -> Option<crate::chromespec::Own> {
            use crate::chromespec::Own;
            match self {
                CaptionButton::Minimize => Some(Own::Minimize),
                CaptionButton::Maximize => Some(Own::Maximize),
                CaptionButton::ToTray => Some(Own::Tray),
                CaptionButton::Close => None,
            }
        }

        /// The theme icon set's name for its glyph (`crate::themeicons`).
        fn need(self, maximized: bool) -> &'static str {
            match self {
                CaptionButton::Close => "ui-close",
                CaptionButton::Maximize if maximized => "ui-restore",
                CaptionButton::Maximize => "ui-maximize",
                CaptionButton::Minimize => "ui-minimize",
                CaptionButton::ToTray => "ui-to-tray",
            }
        }

        /// Its glyph: the theme's icon set's where it has one, else Segoe Fluent's shapes drawn
        /// as our own vectors, 10 px across and 1 px wide at `size` 1 and `width` 1 (Restore's
        /// two squares while maximized).
        #[allow(clippy::too_many_arguments)]
        fn glyph(
            self,
            ui: &Ui,
            p: &Painter,
            c: Pos2,
            ink: Color32,
            maximized: bool,
            size: f32,
            width: f32,
        ) {
            let px = 16.0 * size * ui.ctx().pixels_per_point();
            if let Some((src, tint)) =
                crate::themeicons::source(self.need(maximized), px, ink, true)
            {
                // On whole pixels: the picture drawn pixel for pixel, not resampled half a
                // pixel off (soft at 125 %).
                let rc = super::snap(
                    ui.ctx().pixels_per_point(),
                    Rect::from_center_size(c, vec2(16.0, 16.0) * size),
                );
                let img = egui::Image::new(src);
                if let Ok(egui::load::TexturePoll::Ready { texture }) =
                    img.load_for_size(ui.ctx(), rc.size())
                {
                    p.image(
                        texture.id,
                        rc,
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        tint,
                    );
                    return;
                }
            }
            let s = Stroke::new(width, ink);
            let v = |x: f32, y: f32| c + vec2(x, y) * size;
            if self == CaptionButton::Maximize && maximized {
                p.rect_stroke(
                    Rect::from_center_size(v(-1.0, 1.0), vec2(8.0, 8.0) * size),
                    1.0,
                    s,
                    egui::StrokeKind::Inside,
                );
                p.line(
                    vec![
                        v(-1.5, -3.5),
                        v(-1.5, -4.5),
                        v(4.5, -4.5),
                        v(4.5, 1.5),
                        v(3.5, 1.5),
                    ],
                    s,
                );
                return;
            }
            match self {
                CaptionButton::Minimize => {
                    p.line_segment([v(-5.0, 0.5), v(5.0, 0.5)], s);
                }
                CaptionButton::Maximize => {
                    p.rect_stroke(
                        Rect::from_center_size(c, vec2(9.0, 9.0) * size),
                        1.0,
                        s,
                        egui::StrokeKind::Inside,
                    );
                }
                CaptionButton::Close => {
                    p.line_segment([v(-5.0, -5.0), v(5.0, 5.0)], s);
                    p.line_segment([v(-5.0, 5.0), v(5.0, -5.0)], s);
                }
                CaptionButton::ToTray => to_tray_glyph_sized(p, c, s, rtl(), size),
            }
        }

        /// [`Self::glyph`] composed into a canvas (`crate::pixels`): the theme's icon as its
        /// texture would hold it (a picture of the box's pixel size), else our own shapes as a
        /// small SVG drawn white and tinted with the ink, laid over the face or the bar there.
        /// Centred on `c` (on a whole pixel: [`glyph_centre`]).
        #[allow(clippy::too_many_arguments)]
        fn glyph_px(
            self,
            ui: &Ui,
            cv: &mut crate::pixels::Canvas,
            c: Pos2,
            ink: Color32,
            maximized: bool,
            size: f32,
            width: f32,
        ) {
            let ppp = cv.ppp();
            let rc = super::snap(ppp, Rect::from_center_size(c, vec2(16.0, 16.0) * size));
            let at = cv.to_px(rc);
            let px = [at.width().max(0) as u32, at.height().max(0) as u32];
            if let Some((src, tint)) =
                crate::themeicons::source(self.need(maximized), 16.0 * size * ppp, ink, true)
                && let Some(img) = crate::pixels::load(ui.ctx(), &src, px, true)
            {
                cv.picture(at, &img, tint);
                return;
            }
            let src = self.shapes_svg(maximized, size, width, rtl());
            if let Some(img) = crate::pixels::load(ui.ctx(), &src, px, true) {
                cv.picture(at, &img, ink);
            }
        }

        /// Our own glyph's shapes ([`Self::glyph`]'s) as an SVG, white on nothing, 16 units
        /// across times `size` around its centre, the strokes `width` points wide: drawn by the
        /// same SVG renderer as the theme's icons, so on the processor.
        fn shapes_svg(
            self,
            maximized: bool,
            size: f32,
            width: f32,
            rtl: bool,
        ) -> egui::ImageSource<'static> {
            use std::cell::RefCell;
            use std::collections::HashMap;
            type Key = (&'static str, bool, u32, u32);
            thread_local! {
                static MADE: RefCell<HashMap<Key, egui::ImageSource<'static>>> = RefCell::default();
            }
            // Only Hide is mirrored right to left.
            let rtl = rtl && self == CaptionButton::ToTray;
            let key = (
                self.need(maximized),
                rtl,
                (size * 1000.0).round() as u32,
                (width * 1000.0).round() as u32,
            );
            MADE.with(|made| {
                made.borrow_mut()
                    .entry(key)
                    .or_insert_with(|| {
                        // In the glyph's own units (a stroke `width` points is width / size).
                        let sw = width / size.max(0.01);
                        let h = sw / 2.0;
                        let s = if rtl { -1.0 } else { 1.0 };
                        let d = match self {
                            CaptionButton::Maximize if maximized => format!(
                                "M{} {}H{}V{}H{}Z M-1.5 -3.5V-4.5H4.5V1.5H3.5",
                                -5.0 + h,
                                -3.0 + h,
                                3.0 - h,
                                5.0 - h,
                                -5.0 + h
                            ),
                            CaptionButton::Maximize => {
                                let e = 4.5 - h;
                                format!("M{} {}H{}V{}H{}Z", -e, -e, e, e, -e)
                            }
                            CaptionButton::Minimize => "M-5 0.5H5".to_owned(),
                            CaptionButton::Close => "M-5 -5L5 5M-5 5L5 -5".to_owned(),
                            CaptionButton::ToTray => format!(
                                "M{} 0.5H{}L{} 4M{} 1.5V4.5H{}",
                                -5.0 * s,
                                s,
                                4.5 * s,
                                4.5 * s,
                                1.5 * s
                            ),
                        };
                        let svg = format!(
                            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"16\" height=\"16\" \
                             viewBox=\"-8 -8 16 16\"><path d=\"{d}\" fill=\"none\" \
                             stroke=\"#ffffff\" stroke-width=\"{sw}\"/></svg>"
                        );
                        let uri: &'static str = Box::leak(
                            format!(
                                "bytes://mdm/caption-glyph/{}-{}-{}-{}.svg",
                                key.0, key.1, key.2, key.3
                            )
                            .into_boxed_str(),
                        );
                        egui::ImageSource::Bytes {
                            uri: uri.into(),
                            bytes: egui::load::Bytes::Shared(svg.into_bytes().into()),
                        }
                    })
                    .clone()
            })
        }

        /// Windows XP's own glyph (Luna, #1612) on a 21-pixel tile, as XP's pixels sit on it:
        /// Minimize a short thick bar low and to the left, Maximize a box with a thick top,
        /// Restore two of them, Close a thick X. Boxes (left, top, right, bottom; right and bottom
        /// excluded) in points from the tile's top-left corner, each drawn on whole pixels, so
        /// crisp (rounded to the screen's at other scales). None for our own button, which keeps
        /// [`Self::glyph`].
        fn xp_spans(self, maximized: bool) -> Option<&'static [(u8, u8, u8, u8)]> {
            type Spans = &'static [(u8, u8, u8, u8)];
            const MINIMIZE: Spans = &[(5, 13, 12, 16)];
            const MAXIMIZE: Spans = &[
                (5, 5, 16, 8),
                (5, 8, 6, 15),
                (15, 8, 16, 15),
                (5, 15, 16, 16),
            ];
            // The window behind (its thick top, its right side) and the one in front.
            const RESTORE: Spans = &[
                (8, 5, 15, 7),
                (14, 7, 15, 12),
                (13, 11, 14, 12),
                (5, 8, 12, 10),
                (5, 10, 6, 14),
                (11, 10, 12, 14),
                (5, 14, 12, 15),
            ];
            const CLOSE: Spans = &[
                (6, 5, 7, 6),
                (14, 5, 15, 6),
                (5, 6, 8, 7),
                (13, 6, 16, 7),
                (6, 7, 9, 8),
                (12, 7, 15, 8),
                (7, 8, 10, 9),
                (11, 8, 14, 9),
                (8, 9, 13, 10),
                (9, 10, 12, 11),
                (8, 11, 13, 12),
                (7, 12, 10, 13),
                (11, 12, 14, 13),
                (6, 13, 9, 14),
                (12, 13, 15, 14),
                (5, 14, 8, 15),
                (13, 14, 16, 15),
                (6, 15, 7, 16),
                (14, 15, 15, 16),
            ];
            Some(match self {
                CaptionButton::Minimize => MINIMIZE,
                CaptionButton::Maximize if maximized => RESTORE,
                CaptionButton::Maximize => MAXIMIZE,
                CaptionButton::Close => CLOSE,
                CaptionButton::ToTray => return None,
            })
        }

        /// [`Self::xp_spans`] painted by egui on the tile whose edge's top-left pixel is `at`.
        /// False for our own button.
        fn xp_glyph(self, ui: &Ui, p: &Painter, at: Pos2, ink: Color32, maximized: bool) -> bool {
            use egui::emath::GuiRounding;
            let Some(spans) = self.xp_spans(maximized) else {
                return false;
            };
            // One mesh of whole-pixel quads: no feathering, so no soft or doubled edges, and a
            // single pixel (the X's tips) is drawn too.
            let ppp = ui.ctx().pixels_per_point();
            let mut mesh = egui::Mesh::default();
            for &(l, t, r, b) in spans {
                let rc = Rect::from_min_max(
                    at + vec2(l.into(), t.into()),
                    at + vec2(r.into(), b.into()),
                );
                mesh.add_colored_rect(rc.round_to_pixels(ppp), ink);
            }
            p.add(egui::Shape::mesh(mesh));
            true
        }
    }

    /// Windows keeps the window's own title bar in UI Automation (its "TitleBar", built from the
    /// window's styles, whatever is drawn): its Minimize, Maximize and Close are spoken, and work,
    /// through the system. Ours would say them a second time, so they stay out of the
    /// accessibility tree there; only our own button (Hide) is exposed. Brave and VS Code have no
    /// such TitleBar only because Chromium's own provider replaces the window's; AccessKit's
    /// doesn't, and the system menu, Alt+Space and taskbar minimize need the styles kept.
    const SYSTEM_SPEAKS: bool = cfg!(windows);

    thread_local! {
        /// The next title bar's Maximize as the window's frame sees it (hot, pressed): where the
        /// frame answers for it (Snap Layouts, win32::drawn_frame), egui never sees the pointer
        /// there.
        static FRAME_MAX: std::cell::Cell<(bool, bool)> = const { std::cell::Cell::new((false, false)) };
    }

    /// Whether a picture (MDM_TEST_CAPTION_STATE, [`crate::test_caption_state`]) wants `b` drawn
    /// under the pointer, pressed.
    fn test_state(b: CaptionButton) -> (bool, bool) {
        let name = match b {
            CaptionButton::Close => "close",
            CaptionButton::Maximize => "maximize",
            CaptionButton::Minimize => "minimize",
            CaptionButton::ToTray => "tray",
        };
        let set = crate::test_caption_state();
        let has = |state: &str| set.iter().any(|(s, n)| s == state && n == name);
        (has("hover"), has("pressed"))
    }

    /// Tell the next [`title_bar`] how its window's frame sees Maximize: under the pointer,
    /// pressed.
    pub fn frame_maximize(hot: bool, pressed: bool) {
        FRAME_MAX.with(|c| c.set((hot, pressed)));
    }

    thread_local! {
        /// The next title bar's window edges (left, top, right, bottom) that the system's
        /// one-pixel border lies over (win32::border_over_client).
        static FRAME_BORDER: std::cell::Cell<[bool; 4]> = const { std::cell::Cell::new([false; 4]) };
    }

    /// Tell the next [`title_bar`] which of its window's edges the system's border lies over
    /// (left, top, right, bottom): Windows 11 draws it over a dialog's four edges and a resizable
    /// window's top. Flat tiles whose face shows at rest (Windows 8's, hung from the bar's top,
    /// Close at the window's end; the theme's `frame.clear-system-border`) keep that pixel clear,
    /// as Windows' own caption buttons sit inside the window's border: under it, Metro's Close lost
    /// its top row and its last column to the border and looked a pixel higher and farther out
    /// than Minimize and Maximize.
    pub fn frame_border(edges: [bool; 4]) {
        FRAME_BORDER.with(|c| c.set(edges));
    }

    /// The room (top, end) in points a bar of `st` keeps clear for a border over `edges` at
    /// `ppp` pixels per point: one pixel where the border lies, where the theme's chrome says so
    /// (`frame.clear-system-border`: Windows 8's flat tiles, whose face shows at rest); none for
    /// the others: a hover tint reaches the window's edge, as Windows 11's, and an outlined, hung
    /// tile (Windows 7's) keeps the bar's top edge, its own top edge under the border (moved below
    /// it, the edge showed as a second line, #2787).
    fn border_room(st: &Style, edges: [bool; 4], rtl: bool, ppp: f32) -> (f32, f32) {
        if !st.clear_border {
            return (0.0, 0.0);
        }
        let px = 1.0 / ppp.max(0.1);
        let end = if rtl { edges[0] } else { edges[2] };
        (if edges[1] { px } else { 0.0 }, if end { px } else { 0.0 })
    }

    /// Keep `resp`'s node out of the accessibility tree (screen readers hear the system's).
    fn unspoken(ui: &Ui, resp: &Response) {
        ui.ctx().accesskit_node_builder(resp.id, |n| n.set_hidden());
    }

    /// One caption button in its place `rc`: its face (a tile or, for GNOME and KDE, a circle)
    /// and glyph in the theme's colours for its state (`crate::chromespec`: hover and pressed,
    /// greyed when `enabled` is false, the window inactive), or the era looks' own
    /// ([`era_button`]). Exposed as a button with its name; a tooltip only for ours (the
    /// system's have none).
    #[allow(clippy::too_many_arguments)]
    fn caption_button(
        ui: &mut Ui,
        rc: Rect,
        b: CaptionButton,
        enabled: bool,
        active: bool,
        top: f32,
        canvas: Option<&mut crate::pixels::Canvas>,
    ) -> bool {
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let resp = ui.interact(rc, widget_id(ui, ("caption-button", b.name())), sense);
        let name = crate::i18n::t(b.name());
        if b == CaptionButton::ToTray || !SYSTEM_SPEAKS {
            expose(&resp, egui::Role::Button, name, enabled, None);
        } else {
            unspoken(ui, &resp);
        }
        let (frame_hot, frame_pressed) = if b == CaptionButton::Maximize {
            FRAME_MAX.with(|c| c.get())
        } else {
            (false, false)
        };
        let (test_hover, test_pressed) = test_state(b);
        let hover = enabled && (resp.hovered() || frame_hot || test_hover);
        let pressed =
            enabled && (resp.is_pointer_button_down_on() || frame_pressed || test_pressed);
        let close = b == CaptionButton::Close;
        let st = style();
        let maximized = ui.ctx().input(|i| i.viewport().maximized) == Some(true);
        if let Some(era) = st.era {
            match canvas {
                // Windows 7's strip: its colours are the theme's chrome, composed on the
                // processor (`crate::pixels`).
                Some(cv) if era == Shine::Aero => strip_button(
                    ui,
                    &resp,
                    cv,
                    rc,
                    b,
                    (hover, pressed, enabled, active),
                    (maximized, top),
                ),
                // Windows XP's tiles: their colours are the theme's chrome, composed on the
                // processor (`crate::pixels`).
                Some(cv) if era == Shine::Luna => rounded_button(
                    ui,
                    &resp,
                    cv,
                    rc,
                    b,
                    (hover, pressed, enabled, active),
                    (maximized, top),
                ),
                // Mac OS X's gels: their colours are the theme's chrome, composed on the
                // processor (`crate::pixels`).
                Some(cv) if era == Shine::Aqua => gel_button(
                    ui,
                    &resp,
                    cv,
                    rc,
                    b,
                    (hover, pressed, enabled, active),
                    (maximized, top),
                ),
                _ => era_button(
                    ui,
                    &resp,
                    rc,
                    b,
                    era,
                    (hover, pressed, enabled, active),
                    (maximized, top),
                ),
            }
            let clicked = resp.clicked();
            if b == CaptionButton::ToTray {
                resp.on_hover_text(name);
            }
            return clicked;
        }
        let circle = st.circle;
        // Windows 8's buttons are tiles hung from the bar's top, not its whole height; where the
        // window's border lies over the bar's top, the tile starts under it (`top`), its bottom
        // where it was, as a system button's face is inside the window's border.
        let ppp = ui.ctx().pixels_per_point();
        let face = match st.metro {
            Some(h) => super::snap(
                ppp,
                Rect::from_min_max(
                    rc.min + vec2(0.0, top),
                    pos2(rc.max.x, rc.top() + h.min(rc.height())),
                ),
            ),
            None => rc,
        };
        // Every look but the era ones (Windows 8 to 11's flat buttons, GNOME's and KDE's round
        // ones): each state's colours are the theme's chrome (`crate::chromespec`).
        let (fill, ink, width) = {
            use crate::chromespec::{Part, State};
            let state = if !enabled {
                State::Disabled
            } else if pressed {
                State::Pressed
            } else if hover {
                State::Hover
            } else {
                State::Rest
            };
            let (ch, pal) = (crate::chromespec::current(), crate::theme::colors());
            let ink = ch.colour_of(pal, b.own(), close, !active, state, Part::Glyph);
            (
                ch.colour_of(pal, b.own(), close, !active, state, Part::Face),
                ink.unwrap_or(Color32::TRANSPARENT),
                ch.buttons.glyph_width,
            )
        };
        let centre = glyph_centre(face, ppp);
        // A round face is centred on the glyph's whole pixel, an even number of pixels across,
        // so it is as wide on each side of the glyph at every scale.
        let disc = circle.map(|d| {
            let px = 2.0 * (d * ppp / 2.0).round().max(1.0);
            Rect::from_center_size(centre, vec2(px, px) / ppp)
        });
        // The faces and glyphs are composed on the processor, into the bar's canvas
        // (`crate::pixels`): the same pixels from every renderer.
        match canvas {
            Some(cv) => {
                if let Some(f) = fill {
                    match disc {
                        Some(d) => cv.disc(cv.to_px(d), f),
                        None => cv.fill(face, f),
                    }
                }
                b.glyph_px(ui, cv, centre, ink, maximized, 1.0, width);
            }
            None => {
                let p = ui.painter();
                if let Some(f) = fill {
                    match disc {
                        Some(d) => {
                            p.circle_filled(d.center(), d.width() / 2.0, f);
                        }
                        None => {
                            p.rect_filled(face, 0.0, f);
                        }
                    }
                }
                b.glyph(ui, p, centre, ink, maximized, 1.0, width);
            }
        }
        show_focus(ui, &resp, disc.unwrap_or(face.shrink(3.0)));
        let clicked = resp.clicked();
        if b == CaptionButton::ToTray {
            resp.on_hover_text(name);
        }
        clicked
    }

    /// An era theme's button tile in its place `rc` (`top`: the room above a hung tile for the
    /// window's border): the tile on whole pixels, which of its sides (west, east) are rounded,
    /// and its glyph's centre.
    fn era_tile(
        st: &Style,
        rc: Rect,
        b: CaptionButton,
        era: Shine,
        top: f32,
        ppp: f32,
    ) -> (Rect, (bool, bool), Pos2) {
        let size = vec2(
            if st.tile.x > 0.0 {
                st.tile.x
            } else {
                rc.width()
            },
            st.tile.y,
        );
        let tile = tile_in(rc, size, st.hang, top);
        // Windows 7's Minimize, Maximize and Close are one strip: each shares its edge with the
        // next (one line between them, not two side by side), only the strip's outer bottom
        // corners rounded. Ours (to the tray) stays a button of its own.
        let joined = era == Shine::Aero && b != CaptionButton::ToTray;
        // The strip's outer ends: Close's at the window's end, Minimize's toward the title.
        let (lead_round, end_round) = match b {
            _ if !joined => (true, true),
            CaptionButton::Close => (false, true),
            CaptionButton::Minimize => (true, false),
            _ => (false, false),
        };
        let sides = if rtl() {
            (end_round, lead_round)
        } else {
            (lead_round, end_round)
        };
        let tile = if joined && b != CaptionButton::Close {
            if rtl() {
                Rect::from_min_max(pos2(tile.min.x - 1.0, tile.min.y), tile.max)
            } else {
                Rect::from_min_max(tile.min, pos2(tile.max.x + 1.0, tile.max.y))
            }
        } else {
            tile
        };
        // The glyph's place, from the tile as laid out (unchanged by the snap below).
        let glyph_at = glyph_centre(tile, ppp);
        // The tile on whole pixels, once, and both its face and its edge drawn from it: an odd
        // size centred on a whole point (Luna's 21, Windows 7's 27) has half-pixel sides, where
        // the face (a mesh, filling every pixel whose centre it covers) began a pixel before
        // the edge (rounded to whole pixels when drawn), a sliver of the face outside the
        // button's top and left edge (#1612).
        (super::snap(ppp, tile), sides, glyph_at)
    }

    /// Windows XP's caption button (the theme's `shape = "rounded"`, its colours the theme's
    /// chrome: `crate::chromespec`) composed into the bar's canvas `cv`: the tile shaded from
    /// its face toward the theme's gloss ([`xp_tile_stops`]), its four corners rounded by 3
    /// points, under its one-pixel edge; XP's own glyph in whole pixels ([`CaptionButton::
    /// xp_spans`]; ours, Hide, the shared glyph). Every edge on whole pixels and every corner a
    /// fixed coverage, so every renderer draws the same pixels.
    fn rounded_button(
        ui: &Ui,
        resp: &Response,
        cv: &mut crate::pixels::Canvas,
        rc: Rect,
        b: CaptionButton,
        (hover, pressed, enabled, active): (bool, bool, bool, bool),
        (maximized, top): (bool, f32),
    ) {
        use crate::chromespec::{Part, State};
        let st = style();
        let ppp = cv.ppp();
        let (tile, _, glyph_at) = era_tile(&st, rc, b, Shine::Luna, top, ppp);
        let state = if !enabled {
            State::Disabled
        } else if pressed {
            State::Pressed
        } else if hover {
            State::Hover
        } else {
            State::Rest
        };
        let (ch, pal) = (crate::chromespec::current(), crate::theme::colors());
        let close = b == CaptionButton::Close;
        let colour = |part| ch.colour_of(pal, b.own(), close, !active, state, part);
        let at = cv.to_px(tile);
        let r = (3.0 * ppp).round();
        let radii = [r; 4];
        if let Some(face) = colour(Part::Face) {
            // The bar shows through a translucent face, worked out here: the shading starts
            // from the colour seen.
            let face = crate::pixels::over(bar_colour(active), face);
            let stops = xp_tile_stops(face, pal.gloss);
            cv.rounded_rows(at, radii, |t| super::shaded_at(&stops, t));
        }
        if let Some(edge) = colour(Part::Edge) {
            cv.ring(at, radii, ppp.round().max(1.0) as i32, edge);
        }
        if let Some(ink) = colour(Part::Glyph) {
            match b.xp_spans(maximized) {
                Some(spans) => {
                    for &(l, t, r, bt) in spans {
                        let span = Rect::from_min_max(
                            tile.min + vec2(l.into(), t.into()),
                            tile.min + vec2(r.into(), bt.into()),
                        );
                        cv.fill(span, ink);
                    }
                }
                None => {
                    let width = ch.buttons.glyph_width;
                    b.glyph_px(ui, cv, glyph_at, ink, maximized, 0.8, width);
                }
            }
        }
        show_focus(ui, resp, tile);
    }

    /// Windows XP's caption tile, top to bottom, from its face `f` toward the gloss `g`: a light
    /// corner at the top, the face deep below it.
    fn xp_tile_stops(f: Color32, g: Color32) -> Vec<(f32, Color32)> {
        use crate::derive::{mix, shade};
        vec![
            (0.0, mix(f, g, 0.4)),
            (0.3, mix(f, g, 0.1)),
            (0.8, f),
            (1.0, shade(f, -0.04)),
        ]
    }

    /// Windows 7's caption button (the theme's `shape = "strip"`, its colours the theme's
    /// chrome: `crate::chromespec`) composed into the bar's canvas `cv`: the tile, shaded toward
    /// the theme's gloss in two halves, its outer bottom corners rounded, under its one-pixel
    /// edge (shared with the next button's); the glyph outlined, then drawn. Every edge on whole
    /// pixels and every corner a fixed coverage, so every renderer draws the same pixels.
    fn strip_button(
        ui: &Ui,
        resp: &Response,
        cv: &mut crate::pixels::Canvas,
        rc: Rect,
        b: CaptionButton,
        (hover, pressed, enabled, active): (bool, bool, bool, bool),
        (maximized, top): (bool, f32),
    ) {
        use crate::chromespec::{Part, State};
        let st = style();
        let ppp = cv.ppp();
        let (tile, (west, east), glyph_at) = era_tile(&st, rc, b, Shine::Aero, top, ppp);
        let state = if !enabled {
            State::Disabled
        } else if pressed {
            State::Pressed
        } else if hover {
            State::Hover
        } else {
            State::Rest
        };
        let (ch, pal) = (crate::chromespec::current(), crate::theme::colors());
        let close = b == CaptionButton::Close;
        let colour = |part| ch.colour_of(pal, b.own(), close, !active, state, part);
        // The bar shows through a translucent face, worked out here: the shading starts from
        // the colour seen.
        let bar = bar_colour(active);
        let at = cv.to_px(tile);
        // Windows 7's tile: square at the top (hung from the bar's edge), its outer bottom
        // corners rounded by 4 points.
        let r = (4.0 * ppp).round();
        let radii = [
            0.0,
            0.0,
            if west { r } else { 0.0 },
            if east { r } else { 0.0 },
        ];
        if let Some(face) = colour(Part::Face) {
            let stops = Shine::Aero.stops(crate::pixels::over(bar, face), pal.gloss);
            cv.rounded_rows(at, radii, |t| super::shaded_at(&stops, t));
        }
        if let Some(edge) = colour(Part::Edge) {
            cv.ring(at, radii, ppp.round().max(1.0) as i32, edge);
        }
        // Windows 7's glyphs: white, outlined all round (not a shadow below).
        let (size, width) = (0.9, 2.0);
        // Minimize's dash and Maximize's box, where the theme has no picture for them: whole
        // pixels around the glyph's centre, as a 2-point line is drawn crisp there (a picture
        // drawn at 0.9 of its size lands between pixels: soft, and thinner at 125 %).
        let spans =
            (crate::themeicons::source(b.need(maximized), 16.0 * size * ppp, Color32::WHITE, true)
                .is_none())
            .then(|| {
                let c = cv.to_px(Rect::from_min_size(glyph_at, egui::Vec2::ZERO));
                let (cx, cy) = (c.x0, c.y0);
                let thick = (width * ppp).round().max(1.0) as i32;
                let px = |x0, y0, x1, y1| crate::pixels::Px { x0, y0, x1, y1 };
                match b {
                    CaptionButton::Minimize => {
                        let half = (4.5 * ppp).round() as i32;
                        let y0 = cy - thick / 2;
                        Some(vec![px(cx - half, y0, cx + half, y0 + thick)])
                    }
                    CaptionButton::Maximize if !maximized => {
                        // A frame `thick` wide round a box 8 points across, its sides apart (each
                        // pixel in one of them, so an outline's copy lays over it once).
                        let side = (8.0 * ppp).round() as i32;
                        let (x0, y0) = (cx - side / 2, cy - side / 2);
                        let (x1, y1) = (x0 + side, y0 + side);
                        Some(vec![
                            px(x0, y0, x1, y0 + thick),
                            px(x0, y1 - thick, x1, y1),
                            px(x0, y0 + thick, x0 + thick, y1 - thick),
                            px(x1 - thick, y0 + thick, x1, y1 - thick),
                        ])
                    }
                    _ => None,
                }
            })
            .flatten();
        let step = ppp.round().max(1.0) as i32;
        if let Some(outline) = colour(Part::Outline) {
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                match &spans {
                    Some(spans) => {
                        for d in spans {
                            let moved = crate::pixels::Px {
                                x0: d.x0 + dx * step,
                                y0: d.y0 + dy * step,
                                x1: d.x1 + dx * step,
                                y1: d.y1 + dy * step,
                            };
                            cv.fill_px(moved, outline);
                        }
                    }
                    None => {
                        let d = vec2(dx as f32, dy as f32);
                        b.glyph_px(ui, cv, glyph_at + d, outline, maximized, size, width);
                    }
                }
            }
        }
        if let Some(ink) = colour(Part::Glyph) {
            match &spans {
                Some(spans) => {
                    for d in spans {
                        cv.fill_px(*d, ink);
                    }
                }
                None => b.glyph_px(ui, cv, glyph_at, ink, maximized, size, width),
            }
        }
        show_focus(ui, resp, tile);
    }

    /// Mac OS X's caption button (the `aqua` look's `shape = "circle"`, its colours the theme's
    /// chrome: `crate::chromespec`) composed into the bar's canvas `cv`: a gel, its face shaded
    /// toward the theme's gloss (a bright top, a darker middle, light coming back at the bottom),
    /// round, under its one-pixel edge; its glyph where the theme gives one (under the pointer).
    /// Minimize, Maximize and our Hide button read their own colours first (`minimize`,
    /// `maximize`, `tray`); Hide is a toolbar's picture there, a rounded tint under the pointer
    /// with no edge. Every edge on whole pixels and every curve a fixed coverage, so every
    /// renderer draws the same pixels.
    fn gel_button(
        ui: &Ui,
        resp: &Response,
        cv: &mut crate::pixels::Canvas,
        rc: Rect,
        b: CaptionButton,
        (hover, pressed, enabled, active): (bool, bool, bool, bool),
        (maximized, top): (bool, f32),
    ) {
        use crate::chromespec::{Part, State};
        let st = style();
        let ppp = cv.ppp();
        let state = if !enabled {
            State::Disabled
        } else if pressed {
            State::Pressed
        } else if hover {
            State::Hover
        } else {
            State::Rest
        };
        let (ch, pal) = (crate::chromespec::current(), crate::theme::colors());
        let close = b == CaptionButton::Close;
        let colour = |part| ch.colour_of(pal, b.own(), close, !active, state, part);
        if b == CaptionButton::ToTray {
            // A 22-point tint, its corners rounded by 4, and the glyph at its full size.
            let face = super::snap(
                ppp,
                Rect::from_center_size(rc.center().round(), vec2(22.0, 22.0)),
            );
            if let Some(tint) = colour(Part::Face) {
                let r = (4.0 * ppp).round();
                cv.rounded_rows(cv.to_px(face), [r; 4], |_| tint);
            }
            if let Some(ink) = colour(Part::Glyph) {
                b.glyph_px(ui, cv, glyph_centre(face, ppp), ink, maximized, 1.0, 1.0);
            }
            show_focus(ui, resp, face);
            return;
        }
        let (tile, _, glyph_at) = era_tile(&st, rc, b, Shine::Aqua, top, ppp);
        let at = cv.to_px(tile);
        // Round: every corner's radius half the tile's shorter side.
        let r = at.width().min(at.height()).max(0) as f32 / 2.0;
        let radii = [r; 4];
        if let Some(face) = colour(Part::Face) {
            // The bar shows through a translucent face, worked out here: the shading starts
            // from the colour seen.
            let face = crate::pixels::over(bar_colour(active), face);
            let stops = Shine::Aqua.stops(face, pal.gloss);
            cv.rounded_rows(at, radii, |t| super::shaded_at(&stops, t));
        }
        if let Some(edge) = colour(Part::Edge) {
            cv.ring(at, radii, ppp.round().max(1.0) as i32, edge);
        }
        if let Some(ink) = colour(Part::Glyph) {
            let size = ch.buttons.glyph_size_of(close, b.own());
            b.glyph_px(
                ui,
                cv,
                glyph_at,
                ink,
                maximized,
                size,
                ch.buttons.glyph_width,
            );
        }
        show_focus(ui, resp, tile);
    }

    /// An era theme's caption button (#45) in its place `rc`: a shaded tile with an edge, its
    /// own face at rest (Close red; Mac OS X's red, amber and green on the active window), lighter
    /// under the pointer and darker pressed, faded while greyed or the window inactive (or the
    /// theme's own inactive face, edge and glyph: `caption.button.inactive` and the others); the
    /// glyph light on it (Windows 7's outlined), or Mac OS X's dark one shown only under
    /// the pointer. There, our Hide button is a plain picture in the bar, as a toolbar's. While
    /// `maximized`, Maximize shows Restore; `top`: the room above a hung tile for the window's
    /// border ([`border_room`]).
    fn era_button(
        ui: &Ui,
        resp: &Response,
        rc: Rect,
        b: CaptionButton,
        era: Shine,
        (hover, pressed, enabled, active): (bool, bool, bool, bool),
        (maximized, top): (bool, f32),
    ) {
        use crate::derive::{mix, shade};
        let p = ui.painter();
        let c = crate::theme::colors();
        let st = style();
        let close = b == CaptionButton::Close;
        let bar = bar_colour(active);
        let at = rc.center().round();
        if era == Shine::Aqua && b == CaptionButton::ToTray {
            if hover || pressed {
                let tint = if pressed {
                    CAPTION_PRESSED()
                } else {
                    CAPTION_HOVER()
                };
                p.rect_filled(Rect::from_center_size(at, vec2(22.0, 22.0)), 4.0, tint);
            }
            let ink = if enabled && active {
                CAPTION_INK()
            } else {
                caption_ink_inactive()
            };
            b.glyph(ui, p, at, ink, maximized, 1.0, 1.0);
            show_focus(ui, resp, Rect::from_center_size(at, vec2(22.0, 22.0)));
            return;
        }
        let (tile, sides, glyph_at) = era_tile(&st, rc, b, era, top, ui.ctx().pixels_per_point());
        // The tile's height as laid out (Mac OS X's corners are half of it).
        let tile_h = st.tile.y;
        // While the window isn't the active one, the theme's own faces for it where it has them
        // (Windows XP: the buttons and Close half-faded into the bar, their edge and glyph
        // still crisp), else the button's own faded into the bar, as a greyed one's.
        let inactive = enabled && !active;
        let own = if close {
            c.caption_close_inactive
        } else {
            c.caption_button_inactive
        };
        let own = (inactive && own.a() > 0).then_some(own);
        let base = if let Some(own) = own {
            own
        } else if era == Shine::Aqua && enabled && active && b != CaptionButton::ToTray {
            // Mac OS X 10.5's buttons on the active window, at rest too: red, amber, green (as
            // measured on its own windows); graphite only while the window isn't the active one.
            match b {
                CaptionButton::Minimize => Color32::from_rgb(0xf0, 0xa8, 0x30),
                CaptionButton::Maximize => Color32::from_rgb(0x74, 0xc0, 0x48),
                _ => CLOSE_HOVER(),
            }
        } else if close && (era != Shine::Aqua || hover || pressed) {
            CLOSE_HOVER()
        } else {
            CAPTION_BUTTON()
        };
        let base = if pressed {
            shade(base, -0.1)
        } else if hover {
            mix(base, c.gloss, 0.3)
        } else {
            base
        };
        let base = if (enabled && active) || own.is_some() {
            base
        } else {
            mix(base, bar, 0.55)
        };
        let (top, bottom) = match era {
            Shine::Luna => (3.0, 3.0),
            Shine::Aero => (0.0, 4.0),
            Shine::Aqua => (tile_h / 2.0, tile_h / 2.0),
        };
        let stops = match era {
            Shine::Luna => xp_tile_stops(base, c.gloss),
            _ => era.stops(base, c.gloss).to_vec(),
        };
        fill_shaded_sides(p, tile, (top, bottom), sides, &stops);
        let edge = match era {
            _ if !active && c.caption_edge_inactive.a() > 0 => c.caption_edge_inactive,
            // Windows XP's edge is the gloss itself (white), not a softened one (#1612).
            Shine::Luna => c.gloss,
            Shine::Aero => shade(bar, -0.35),
            Shine::Aqua => shade(base, -0.2),
        };
        let (west, east) = sides;
        let corners = egui::CornerRadius {
            nw: top as u8,
            ne: top as u8,
            sw: if west { bottom as u8 } else { 0 },
            se: if east { bottom as u8 } else { 0 },
        };
        p.rect_stroke(tile, corners, Stroke::new(1.0, edge), StrokeKind::Inside);
        let (size, width) = match era {
            Shine::Luna => (0.8, 2.0),
            // Windows 7: bold white glyphs.
            Shine::Aero => (0.9, 2.0),
            Shine::Aqua => (0.55, 1.4),
        };
        let at = glyph_at;
        if era == Shine::Aqua {
            // Mac OS X shows its buttons' glyphs only under the pointer.
            if hover || pressed {
                b.glyph(ui, p, at, CAPTION_INK(), maximized, size, width);
            }
        } else {
            let glyph = c.caption_glyph_inactive;
            let ink = if enabled && active {
                CLOSE_INK()
            } else if inactive && glyph.a() > 0 {
                glyph
            } else {
                CLOSE_INK().gamma_multiply(0.7)
            };
            if era == Shine::Aero {
                // Windows 7's glyphs: white, outlined in dark all round (not a shadow below).
                let outline = Color32::from_black_alpha(120);
                for d in [
                    vec2(-1.0, 0.0),
                    vec2(1.0, 0.0),
                    vec2(0.0, -1.0),
                    vec2(0.0, 1.0),
                ] {
                    b.glyph(ui, p, at + d, outline, maximized, size, width);
                }
            }
            // Windows XP's own glyphs, placed from the tile's edge (on whole pixels).
            if era != Shine::Luna || !b.xp_glyph(ui, p, tile.min, ink, maximized) {
                b.glyph(ui, p, at, ink, maximized, size, width);
            }
        }
        show_focus(ui, resp, tile);
    }

    /// The places of a title bar's `buttons` in the bar `rect`, from the window's end inwards
    /// (its start, right to left), each as wide as its kind is in `st` and as tall as the bar,
    /// from its top edge; and the width they take with the room after the last one (`end`
    /// points more: a border over the window's end, [`border_room`]). On whole pixels at `ppp`,
    /// each button of a kind as many pixels wide as the others: at 125 % Windows 11's 46 points
    /// are 57.5 pixels, and Close and Minimize took 58 where Maximize took 57, their glyphs half
    /// a pixel apart.
    fn button_places(
        rect: Rect,
        st: &Style,
        buttons: &[CaptionButton],
        rtl: bool,
        ppp: f32,
        end: f32,
    ) -> (Vec<Rect>, f32) {
        let ppp = ppp.max(0.1);
        let px = |pt: f32| (pt * ppp).round();
        // In pixels from the bar's end, which is on a whole pixel.
        let mut from_end = px(st.end) + px(end);
        let edge = if rtl {
            px(rect.left())
        } else {
            px(rect.right())
        };
        let places = buttons
            .iter()
            .map(|b| {
                let bw = px(if *b == CaptionButton::Close {
                    st.close_w
                } else {
                    st.button_w
                });
                let x0 = if rtl {
                    edge + from_end
                } else {
                    edge - from_end - bw
                };
                from_end += bw;
                Rect::from_min_size(pos2(x0 / ppp, rect.top()), vec2(bw / ppp, rect.height()))
            })
            .collect();
        (places, from_end / ppp)
    }

    /// An era theme's button tile of `size` in its place `rc` (a zero width: the place's), on
    /// whole points across: hung from the bar's top edge (`hang`, Windows 7; starting `top`
    /// points below it, under a border there, its bottom where it was), else centred in the bar.
    fn tile_in(rc: Rect, size: egui::Vec2, hang: bool, top: f32) -> Rect {
        let at = rc.center().round();
        if hang {
            Rect::from_min_max(
                pos2(at.x - size.x / 2.0, rc.top() + top),
                pos2(at.x + size.x / 2.0, rc.top() + size.y),
            )
        } else {
            Rect::from_center_size(at, size)
        }
    }

    /// Where a caption glyph is centred in its face `face`: its centre on whole points as the
    /// glyphs are drawn (a 1-pixel line through pixel centres at 100 %), then on a whole pixel at
    /// `ppp`, so a glyph's picture lands on the screen's pixels at 125 % and 175 % too (it was
    /// drawn up to three quarters of a pixel off them, soft, and the 46-point buttons' glyphs
    /// were not all equally off).
    fn glyph_centre(face: Rect, ppp: f32) -> Pos2 {
        let c = face.center().round();
        let ppp = ppp.max(0.1);
        pos2((c.x * ppp).round() / ppp, (c.y * ppp).round() / ppp)
    }

    /// The window's 16-point icon in the bar `rect`: centred on the system menu's place at its
    /// start (its end right to left), and in the bar's height.
    fn icon_rect(rect: Rect, rtl: bool) -> Rect {
        let x = if rtl {
            rect.right() - CAPTION_ICON_W / 2.0
        } else {
            rect.left() + CAPTION_ICON_W / 2.0
        };
        Rect::from_center_size(pos2(x, rect.center().y).round(), vec2(16.0, 16.0))
    }

    /// The bar `rect`'s shading `stops` in the canvas `cv`, one colour per row of pixels; with
    /// `corners` (their radius in points, and the colour outside them), its top corners rounded,
    /// each pixel there its share of the bar over that colour.
    fn paint_bar(
        cv: &mut crate::pixels::Canvas,
        rect: Rect,
        stops: &[(f32, Color32)],
        corners: Option<(f32, Color32)>,
    ) {
        let at = cv.to_px(rect);
        let shade = |t| super::shaded_at(stops, t);
        let Some((radius, outside)) = corners else {
            cv.rows(at, shade);
            return;
        };
        let r = (radius * cv.ppp())
            .round()
            .min(at.width() as f32 / 2.0)
            .max(0.0);
        let n = r as i32;
        // Opaque: nothing behind the window shows there. A transparent outside stays so (a
        // transparent window, chromeapply's Shape::Alpha: what is behind the window shows).
        if outside != Color32::TRANSPARENT {
            let outside = crate::pixels::over(shade(0.0), outside);
            for x0 in [at.x0, at.x1 - n] {
                let corner = crate::pixels::Px {
                    x0,
                    y0: at.y0,
                    x1: x0 + n,
                    y1: at.y0 + n,
                };
                cv.fill_px(corner, outside);
            }
        }
        cv.rounded_rows(at, [r, r, 0.0, 0.0], shade);
    }

    /// The window's top corners as its bar paints them ([`crate::chromeapply::bar_paints_corners`]
    /// over the window's capabilities, [`frame_capabilities`]): None (square, nothing painted
    /// outside the window) where the system shapes them itself (Windows 11's preference, Windows
    /// 7's region), where the theme's are square, or where its `corners.fallback` says `square`;
    /// with `paint`, their radius and the frame's outer ring, painted outside them (none without
    /// a ring).
    fn bar_corners(
        ch: &crate::chromespec::Chrome,
        pal: &crate::palette::Palette,
        active: bool,
    ) -> Option<(f32, Color32)> {
        let caps = FRAME_CAPS.with(|c| c.get());
        if !crate::chromeapply::bar_paints_corners(&caps, ch) {
            return None;
        }
        ch.rings(pal, active)
            .first()
            .map(|ring| (ch.corners.top, *ring))
    }

    thread_local! {
        /// The next title bar's window's capabilities ([`frame_capabilities`]).
        static FRAME_CAPS: std::cell::Cell<crate::chromeapply::Capabilities> =
            const { std::cell::Cell::new(DEFAULT_CAPS) };
    }

    /// Until a window says otherwise: the system rounds the corners where it can (Windows 11),
    /// else they follow the theme's `corners.fallback`.
    const DEFAULT_CAPS: crate::chromeapply::Capabilities = crate::chromeapply::Capabilities {
        shape: if cfg!(windows) {
            crate::chromeapply::Shape::Preference
        } else {
            crate::chromeapply::Shape::None
        },
        ..crate::chromeapply::Capabilities::NATIVE
    };

    /// Tell the next [`title_bar`] what its window's system can do with its frame
    /// (`crate::chromeapply::capabilities`): which of its corners the bar paints. Each system's
    /// window calls it from its own step of the theme API (7 Windows, 8 Linux, 9 macOS).
    #[allow(dead_code)]
    pub fn frame_capabilities(caps: crate::chromeapply::Capabilities) {
        FRAME_CAPS.with(|c| c.set(caps));
    }

    /// What a drawn title bar did: the button pressed, and where its buttons and its icon are (in
    /// points), for the window's hit test (win32::set_caption_hits).
    pub struct TitleBar {
        pub pressed: Option<CaptionButton>,
        pub buttons: Vec<Rect>,
        pub icon: Rect,
        /// The colour along the bar's top edge (the sizing frame above the main window's bar
        /// takes it: win32::caption_colour). Only Windows draws title bars (elsewhere unread).
        #[cfg_attr(not(windows), allow(dead_code))]
        pub top: Color32,
    }

    /// A title bar we draw ourselves (where the window's frame is ours: win32::thin_frame): the
    /// window's icon and `title`, then `buttons` (each with its enabled state) from the window's end
    /// inwards, mirrored right to left. The title is exposed as the bar's label. The rest of the bar
    /// is the caption the system drags, snaps and opens the system menu from (win32's hit test):
    /// egui only gets the buttons.
    pub fn title_bar(
        ui: &mut Ui,
        rect: Rect,
        title: &str,
        buttons: &[(CaptionButton, bool)],
    ) -> TitleBar {
        // MDM_TEST_ACTIVE: every bar drawn as the active window's (pictures of windows off the
        // screens, which never have the focus).
        let active =
            crate::test_active() || ui.ctx().input(|i| i.viewport().focused) != Some(false);
        let rtl = rtl();
        let p = ui.painter().clone();
        let st = style();
        let bar = bar_colour(active);
        let ppp = ui.ctx().pixels_per_point();
        // The flat looks (Windows 8 to 11), the round ones (GNOME, KDE), Windows 7's, Windows
        // XP's and Mac OS X's: the bar, its buttons and the icon composed on the processor
        // (`crate::pixels`), handed to egui as opaque whole-pixel quads in the bar's place below
        // the title.
        let mut canvas = (st.era.is_none()
            || matches!(st.era, Some(Shine::Aero | Shine::Luna | Shine::Aqua)))
        .then(|| crate::pixels::Canvas::new(rect, ppp));
        let slot = p.add(egui::Shape::Noop);
        let (ch, pal) = (crate::chromespec::current(), crate::theme::colors());
        // The bar's shading: its chrome's where it has one (Windows XP's rows, Mac OS X's), else
        // its era's, still code (Windows 7's glass); else the bar's one colour.
        let stops = ch
            .bar(pal, active)
            .or_else(|| st.era.map(|era| bar_stops(era, bar, pal.gloss)));
        let top = match (stops, canvas.as_mut()) {
            (stops, Some(cv)) => {
                let stops = stops.unwrap_or_else(|| vec![(0.0, bar)]);
                paint_bar(cv, rect, &stops, bar_corners(ch, pal, active));
                stops.first().map_or(bar, |s| s.1)
            }
            (Some(stops), None) => {
                fill_shaded(&p, rect, 0.0, &stops);
                stops.first().map_or(bar, |s| s.1)
            }
            (None, None) => {
                p.rect_filled(rect, 0.0, bar);
                bar
            }
        };
        let mut pressed = None;
        let mut rects = Vec::with_capacity(buttons.len());
        let kinds: Vec<CaptionButton> = buttons.iter().map(|(b, _)| *b).collect();
        let (top_room, end_room) = border_room(&st, FRAME_BORDER.with(|c| c.get()), rtl, ppp);
        let (places, buttons_w) = button_places(rect, &st, &kinds, rtl, ppp, end_room);
        for ((b, enabled), rc) in buttons.iter().zip(places) {
            if caption_button(ui, rc, *b, *enabled, active, top_room, canvas.as_mut()) {
                pressed = Some(*b);
            }
            rects.push(rc);
        }
        // The frame's word on Maximize and its border hold for this bar only.
        FRAME_MAX.with(|c| c.set((false, false)));
        FRAME_BORDER.with(|c| c.set([false; 4]));
        // Without an icon, the title keeps a little room from the bar's start.
        let icon_w = if st.icon { CAPTION_ICON_W } else { 12.0 };
        if st.icon {
            match canvas.as_mut() {
                // The picture made for the pixels the icon's box covers (#3294, #3521), put in
                // pixel for pixel.
                Some(cv) => {
                    use egui::emath::GuiRounding;
                    let mut at = cv.to_px(icon_rect(rect, rtl).round_to_pixels(ppp));
                    // A square, its size the same wherever the box falls on the pixels.
                    let side = (16.0 * ppp).round().max(1.0) as i32;
                    (at.x1, at.y1) = (at.x0 + side, at.y0 + side);
                    if let Some(img) = crate::logo::pixels(ui.ctx(), side as u32) {
                        cv.picture(at, &img, Color32::WHITE);
                    }
                }
                None => crate::logo::paint(ui, icon_rect(rect, rtl)),
            }
        }
        let font = if st.era == Some(Shine::Luna) {
            // Windows XP's title: bold and larger than its menus.
            FontId::new(
                crate::theme::font_size(crate::theme::metrics().font_ui_bold),
                egui::FontFamily::Name("tahoma-bold".into()),
            )
        } else if st.bold {
            FontId::new(segoe().size, egui::FontFamily::Name("tahoma-bold".into()))
        } else {
            segoe()
        };
        let room = rect.width() - icon_w - buttons_w - 12.0;
        let shown = ellipsize(&p, &font, title, room.max(0.0));
        let ink = if active {
            CAPTION_INK()
        } else {
            caption_ink_inactive()
        };
        let (anchor, x) = if rtl {
            (egui::Align2::RIGHT_CENTER, rect.right() - icon_w)
        } else {
            (egui::Align2::LEFT_CENTER, rect.left() + icon_w)
        };
        // Windows 8 and GNOME centre the title in the bar (kept clear of the icon and the
        // buttons).
        let (anchor, x) = if st.centred {
            let half = text_width_font(&p, font.clone(), &shown) / 2.0;
            let (lo, hi) = if rtl {
                (rect.left() + buttons_w + half, rect.right() - icon_w - half)
            } else {
                (rect.left() + icon_w + half, rect.right() - buttons_w - half)
            };
            (
                egui::Align2::CENTER_CENTER,
                rect.center().x.clamp(lo.min(hi), hi.max(lo)),
            )
        } else {
            (anchor, x)
        };
        let galley = p.layout_no_wrap(shown.clone(), font.clone(), ink);
        let drawn = anchor.anchor_size(pos2(x, rect.center().y), galley.size());
        let c = crate::theme::colors();
        match st.era {
            // Windows XP: a dark shadow under the title.
            Some(Shine::Luna) => {
                let shadow = crate::derive::shade(bar, -0.25);
                let g = p.layout_no_wrap(shown.clone(), font.clone(), shadow);
                // Windows XP's bar is always composed.
                if let Some(cv) = canvas.as_mut() {
                    cv.text(ui.ctx(), &g, drawn.min + vec2(1.0, 1.0), shadow);
                }
            }
            // Windows 7: the title on a soft glow (the light variant's dark title), as egui's
            // shadow drew it: 1 point wider all round, its corners 8 points round, fading to
            // nothing across 14 points.
            Some(Shine::Aero) if !c.dark => {
                let (spread, radius, blur) = (1.0, 8.0, 14.0);
                let glow = c.gloss.gamma_multiply(0.75);
                let around = drawn.expand2(vec2(6.0, 0.0)).expand(spread);
                // Windows 7's bar is always composed.
                if let Some(cv) = canvas.as_mut() {
                    cv.glow(around, radius + spread, blur, glow);
                }
            }
            // Mac OS X: a light line under the title, as if pressed into the bar.
            Some(Shine::Aqua) if !c.dark => {
                let light = c.gloss.gamma_multiply(0.7);
                let g = p.layout_no_wrap(shown.clone(), font.clone(), light);
                // Mac OS X's bar is always composed.
                if let Some(cv) = canvas.as_mut() {
                    cv.text(ui.ctx(), &g, drawn.min + vec2(0.0, 1.0), light);
                }
            }
            _ => {}
        }
        // The flat and round looks' title too is composed into the bar's canvas, from egui's own font
        // atlas and placed as egui places it; then the canvas goes in the bar's place, worked
        // out into pixels only when it differs from this window's bar on the last frame.
        match canvas.as_mut() {
            Some(cv) => cv.text(ui.ctx(), &galley, drawn.min, ink),
            None => p.galley(drawn.min, galley, ink),
        }
        if let Some(mut cv) = canvas {
            // A transparent window's rounded corners cut the bar too ([`frame_clip`]).
            if let Some((window, radii)) = FRAME_CLIP.with(|c| c.take()) {
                cv.clip(cv.to_px(window), radii.map(|r| r * ppp));
            }
            let id = widget_id(ui, "caption-canvas");
            p.set(slot, cv.shape(ui.ctx(), id));
        }
        FRAME_CLIP.with(|c| c.set(None));
        let label = ui.interact(drawn, widget_id(ui, "caption-title"), Sense::hover());
        // The window's own name says the title to screen readers (where the system speaks for
        // the title bar); elsewhere the label does.
        if SYSTEM_SPEAKS {
            unspoken(ui, &label);
        } else {
            expose(&label, egui::Role::Label, title, true, None);
        }
        if shown != title {
            label.on_hover_text(title);
        }
        // Without an icon, no system-menu place (Alt+Space and a right-click on the bar still
        // open the system menu).
        let icon = if !st.icon {
            Rect::from_min_size(rect.min, egui::Vec2::ZERO)
        } else if rtl {
            Rect::from_min_max(pos2(rect.right() - CAPTION_ICON_W, rect.top()), rect.max)
        } else {
            Rect::from_min_size(rect.min, vec2(CAPTION_ICON_W, rect.height()))
        };
        TitleBar {
            pressed,
            buttons: rects,
            icon,
            top,
        }
    }

    thread_local! {
        /// The next title bar's window outline on a transparent window: the window's box (points)
        /// and its corners' radii (nw, ne, sw, se, points), outside which nothing is painted.
        static FRAME_CLIP: std::cell::Cell<Option<(Rect, [f32; 4])>> = const { std::cell::Cell::new(None) };
    }

    /// Tell the next [`title_bar`] that its window is transparent with its corners rounded
    /// (client-side decorations where a compositor runs, `chromeapply::Shape::Alpha`): `window`
    /// the window's box inside its shadow's margin, `radii` its corners (top, bottom) in points.
    /// The bar is cut along the window's outline, as [`window_frame`] cuts the frame, the way a
    /// window region cuts both on Windows 7.
    #[cfg_attr(windows, allow(dead_code))]
    pub fn frame_clip(window: Rect, radii: [f32; 2]) {
        let [t, b] = radii;
        FRAME_CLIP.with(|c| c.set(Some((window, [t, t, b, b]))));
    }

    /// The frame MDM draws round a window where no system frame is (client-side decorations,
    /// theme API step 8; docs/themes.md): `f`'s rings round `window` (points, the window inside
    /// its shadow's margin) from the frame's own boxes (`FrameApply::strips`, as every system
    /// paints them), and its painted shadow in the margin between `window` and `outer` (the whole
    /// window). With `alpha` (a transparent window) the frame is cut along the window's rounded
    /// corners. Composed on the processor in four bands, so a window's size changes only the
    /// bands' pixels.
    #[cfg_attr(windows, allow(dead_code))]
    pub fn window_frame(
        ui: &Ui,
        outer: Rect,
        window: Rect,
        f: &crate::chromeapply::FrameApply,
        active: bool,
        alpha: bool,
    ) {
        use egui::emath::GuiRounding;
        let p = ui.painter();
        let ppp = ui.ctx().pixels_per_point();
        let window = window.round_to_pixels(ppp);
        let [l, t, r, b] = f.widths.map(|w| f32::from(w) / ppp);
        let [rt, rb] = if alpha { f.corners } else { [0.0; 2] };
        // The shadow: a soft dark glow under the window, a little lower than it, in the margin
        // only (the window covers the rest; its margin takes no input: unix::csd).
        if f.shadow_margin > 0 && window != outer {
            let shade = Color32::from_black_alpha(if active { 70 } else { 40 });
            let blur = f32::from(f.shadow_margin) / ppp * 1.5;
            let under = window.translate(vec2(0.0, 2.0));
            let bands = [
                Rect::from_min_max(outer.min, pos2(outer.max.x, window.min.y)),
                Rect::from_min_max(pos2(outer.min.x, window.max.y), outer.max),
                Rect::from_min_max(
                    pos2(outer.min.x, window.min.y),
                    pos2(window.min.x, window.max.y),
                ),
                Rect::from_min_max(
                    pos2(window.max.x, window.min.y),
                    pos2(outer.max.x, window.max.y),
                ),
            ];
            for (i, band) in bands.into_iter().enumerate() {
                if band.width() <= 0.0 || band.height() <= 0.0 {
                    continue;
                }
                let mut cv = crate::pixels::Canvas::new(band, ppp);
                cv.glow(under, rt, blur, shade);
                p.add(cv.shape(ui.ctx(), widget_id(ui, ("frame-shadow", i))));
            }
        }
        if l + t + r + b <= 0.0 {
            return;
        }
        let whole = crate::pixels::Canvas::new(window, ppp);
        let at = whole.to_px(window);
        let strips = f.strips(at.width(), at.height(), active);
        // The bands as tall as the corners reach, so their cut is in them.
        let (top, bottom) = (t.max(rt), b.max(rb));
        let bands = [
            Rect::from_min_max(window.min, pos2(window.max.x, window.min.y + top)),
            Rect::from_min_max(pos2(window.min.x, window.max.y - bottom), window.max),
            Rect::from_min_max(
                pos2(window.min.x, window.min.y + top),
                pos2(window.min.x + l, window.max.y - bottom),
            ),
            Rect::from_min_max(
                pos2(window.max.x - r, window.min.y + top),
                pos2(window.max.x, window.max.y - bottom),
            ),
        ];
        for (i, band) in bands.into_iter().enumerate() {
            if band.width() <= 0.0 || band.height() <= 0.0 {
                continue;
            }
            let mut cv = crate::pixels::Canvas::new(band, ppp);
            let o = cv.to_px(window);
            for ([x0, y0, x1, y1], colour) in &strips {
                cv.fill_px(
                    crate::pixels::Px {
                        x0: o.x0 + x0,
                        y0: o.y0 + y0,
                        x1: o.x0 + x1,
                        y1: o.y0 + y1,
                    },
                    *colour,
                );
            }
            if alpha && (rt > 0.0 || rb > 0.0) {
                cv.clip(o, [rt, rt, rb, rb].map(|v| v * ppp));
            }
            p.add(cv.shape(ui.ctx(), widget_id(ui, ("frame-band", i))));
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// #3294, #3521: a drawn title bar's logo is the picture made for the pixels it covers at
        /// each display scale, pixel for pixel: never a larger one shrunk where a hand-made one
        /// exists, nor a smaller one enlarged.
        #[test]
        fn the_logo_is_the_picture_made_for_its_scale() {
            for (scale, want) in [
                (1.0f32, crate::logo::png(16)),
                (1.25, crate::logo::png(20)),
                (1.5, crate::logo::png(24)),
                (2.0, crate::logo::png(32)),
                (3.0, crate::logo::png(48)),
            ] {
                let ctx = egui::Context::default();
                egui_extras::install_image_loaders(&ctx);
                let mut defs = egui::FontDefinitions::default();
                crate::winui::install_fonts(&mut defs, None);
                ctx.set_fonts(defs);
                let bar = Rect::from_min_size(Pos2::ZERO, vec2(300.0, CAPTION_H));
                let shapes = crate::pixels::shapes_at(&ctx, scale, |ui| {
                    title_bar(ui, bar, "", &[(CaptionButton::Close, true)]);
                });
                let drawn = crate::pixels::drawn(&shapes, scale);
                let want = image::load_from_memory(want).unwrap().into_rgba8();
                let at = icon_rect(bar, false);
                let (x0, y0) = (
                    (at.left() * scale).round() as i32,
                    (at.top() * scale).round() as i32,
                );
                let mut off = 0;
                for (x, y, p) in want.enumerate_pixels() {
                    let (x, y) = (x0 + x as i32, y0 + y as i32);
                    // The bar's own colour on this row, clear of the logo.
                    let under = drawn[&(x0 - 1, y)];
                    let [r, g, b, a] = p.0;
                    let over = under.blend(Color32::from_rgba_unmultiplied(r, g, b, a));
                    let got = drawn[&(x, y)];
                    let far = (0..3).any(|i| got[i].abs_diff(over[i]) > 2);
                    off += usize::from(far);
                }
                assert_eq!(
                    off,
                    0,
                    "{scale}: pixels of {} that differ from the {} px picture",
                    want.width() * want.height(),
                    want.width()
                );
            }
        }

        /// #2555: every drawn title bar's buttons start at the bar's top edge and are as tall as
        /// it (the bar the window's top: win32::sizable_client); Windows 7's tiles hang from that
        /// edge, the others' are centred in it, and the icon is centred in its height. Both
        /// directions, every style, at 100 % and 150 % (in points: the same layout).
        #[test]
        fn caption_buttons_hang_from_the_bar_s_top_edge() {
            use crate::palette::CaptionLook;
            let kinds = [
                CaptionButton::Close,
                CaptionButton::Maximize,
                CaptionButton::Minimize,
            ];
            let bar = Rect::from_min_size(pos2(0.0, 0.0), vec2(930.0, CAPTION_H));
            for look in [
                CaptionLook::System,
                CaptionLook::Metro,
                CaptionLook::Adwaita,
                CaptionLook::Breeze,
                CaptionLook::Luna,
                CaptionLook::Aero,
                CaptionLook::Aqua,
            ] {
                let st = style_of(look);
                for (rtl, ppp) in [(false, 1.0), (true, 1.0), (false, 1.5), (true, 1.5)] {
                    let (places, w) = button_places(bar, &st, &kinds, rtl, ppp, 0.0);
                    for rc in &places {
                        assert_eq!(rc.top(), bar.top(), "{look:?}");
                        assert_eq!(rc.height(), CAPTION_H, "{look:?}");
                    }
                    // Close at the window's end, the room the style leaves after it (to the
                    // nearest pixel at 150 %).
                    let close = places[0];
                    let near = |a: f32, b: f32, n: f32| (a - b).abs() * ppp <= 0.5 * n + 1e-3;
                    if rtl {
                        assert!(near(close.left(), bar.left() + st.end, 1.0), "{look:?}");
                    } else {
                        assert!(near(close.right(), bar.right() - st.end, 1.0), "{look:?}");
                    }
                    let want = st.end + st.close_w + 2.0 * st.button_w;
                    assert!(near(w, want, 4.0), "{look:?} {ppp}");
                    let icon = icon_rect(bar, rtl);
                    assert_eq!(icon.center().y, bar.center().y, "{look:?}");
                    if st.era.is_some() {
                        for rc in &places {
                            let size = vec2(
                                if st.tile.x > 0.0 {
                                    st.tile.x
                                } else {
                                    rc.width()
                                },
                                st.tile.y,
                            );
                            let tile = tile_in(*rc, size, st.hang, 0.0);
                            if st.hang {
                                assert_eq!(tile.top(), bar.top(), "{look:?}");
                            } else {
                                assert!(
                                    (tile.center().y - bar.center().y).abs() <= 0.5,
                                    "{look:?}"
                                );
                            }
                        }
                    }
                }
            }
            // Windows 7's: hung, 20 points high, Close 46 wide and the others 27, 6 from the end.
            let aero = style_of(CaptionLook::Aero);
            let (places, _) = button_places(bar, &aero, &kinds, false, 1.0, 0.0);
            let tile = tile_in(
                places[0],
                vec2(places[0].width(), aero.tile.y),
                aero.hang,
                0.0,
            );
            assert_eq!(
                tile,
                Rect::from_min_size(pos2(930.0 - 6.0 - 46.0, 0.0), vec2(46.0, 20.0))
            );
            assert_eq!(places[1].width(), 27.0);
        }

        /// Every button of a kind is as many pixels wide as the others, on whole pixels, at
        /// every scale (125 %: Windows 11's 46 points are 57.5 pixels; Close took 58, Maximize
        /// 57). Both directions.
        #[test]
        fn caption_buttons_are_whole_and_equal_pixels() {
            use crate::palette::CaptionLook;
            let kinds = [
                CaptionButton::Close,
                CaptionButton::Maximize,
                CaptionButton::Minimize,
                CaptionButton::ToTray,
            ];
            for look in [CaptionLook::System, CaptionLook::Metro, CaptionLook::Aero] {
                let st = style_of(look);
                for ppp in [1.0, 1.25, 1.5, 1.75, 2.0] {
                    let bar = Rect::from_min_size(pos2(0.0, 0.0), vec2(746.0 / ppp, CAPTION_H));
                    for rtl in [false, true] {
                        let (places, _) = button_places(bar, &st, &kinds, rtl, ppp, 0.0);
                        let px: Vec<(f32, f32)> = places
                            .iter()
                            .map(|r| (r.left() * ppp, r.width() * ppp))
                            .collect();
                        for (x, w) in &px {
                            assert!((x - x.round()).abs() < 1e-3, "{look:?} {ppp} {x}");
                            assert!((w - w.round()).abs() < 1e-3, "{look:?} {ppp} {w}");
                        }
                        // Maximize, Minimize and ours: one width.
                        assert!(
                            (px[1].1 - px[2].1).abs() < 1e-3 && (px[2].1 - px[3].1).abs() < 1e-3
                        );
                        if look != CaptionLook::Aero {
                            assert!((px[0].1 - px[1].1).abs() < 1e-3, "{look:?} {ppp}");
                        }
                    }
                }
            }
        }

        /// A border over the window's top and end (Windows 11's dialogs) moves the faces that show
        /// at rest one pixel clear of it, at every scale: Windows 8's tiles (Close off the window's
        /// end too); the others' places, Windows 7's outlined tiles too, keep the bar's edges.
        #[test]
        fn faced_buttons_keep_clear_of_the_window_border() {
            use crate::palette::CaptionLook;
            let metro = Style {
                metro: Some(21.0),
                ..style_of(CaptionLook::Metro)
            };
            let all = [true; 4];
            for ppp in [1.0, 1.25, 1.5, 2.0] {
                let (top, end) = border_room(&metro, all, false, ppp);
                assert_eq!((top * ppp, end * ppp), (1.0, 1.0));
                let bar = Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, CAPTION_H));
                let (places, _) =
                    button_places(bar, &metro, &[CaptionButton::Close], false, ppp, end);
                assert!(((bar.right() - places[0].right()) * ppp - 1.0).abs() < 1e-3);
                // Right to left, Close at the window's start: its left edge's border counts.
                assert_eq!(
                    border_room(&metro, [true, false, false, false], true, ppp).1,
                    end
                );
                assert_eq!(
                    border_room(&metro, [false, false, true, false], true, ppp).1,
                    0.0
                );
            }
            // Windows 7's outlined tiles keep the bar's top edge (#2787: moved under the border,
            // their own top edge showed as a second line below it).
            let aero = style_of(CaptionLook::Aero);
            let (top, _) = border_room(&aero, all, false, 1.0);
            let tile = tile_in(
                Rect::from_min_size(pos2(0.0, 0.0), vec2(46.0, CAPTION_H)),
                vec2(46.0, 20.0),
                true,
                top,
            );
            assert_eq!((tile.top(), tile.bottom()), (0.0, 20.0));
            // No border, no room; and none for every look but Windows 8's flat tiles.
            assert_eq!(border_room(&metro, [false; 4], false, 1.0), (0.0, 0.0));
            for look in [
                CaptionLook::System,
                CaptionLook::Luna,
                CaptionLook::Aero,
                CaptionLook::Adwaita,
                CaptionLook::Breeze,
                CaptionLook::Aqua,
            ] {
                assert_eq!(border_room(&style_of(look), all, false, 1.0), (0.0, 0.0));
            }
        }

        /// #2787: the presets (data) lay every look out as its code did: button sizes, the room at
        /// the end, the faces' sizes and places, the title's place and weight, the icon.
        #[test]
        fn presets_keep_every_looks_layout() {
            use crate::palette::CaptionLook::*;
            // (look, button, close, end, circle, icon, centred, bold, tile, hang, metro)
            #[allow(clippy::type_complexity)]
            let want: [(
                _,
                f32,
                f32,
                f32,
                Option<f32>,
                bool,
                bool,
                bool,
                (f32, f32),
                bool,
                Option<f32>,
            ); 7] = [
                (
                    System,
                    46.0,
                    46.0,
                    0.0,
                    None,
                    true,
                    false,
                    false,
                    (0.0, 0.0),
                    false,
                    None,
                ),
                (
                    Metro,
                    46.0,
                    46.0,
                    0.0,
                    None,
                    true,
                    true,
                    false,
                    (0.0, 21.0),
                    false,
                    Some(21.0),
                ),
                (
                    Adwaita,
                    30.0,
                    30.0,
                    4.0,
                    Some(24.0),
                    false,
                    true,
                    true,
                    (24.0, 24.0),
                    false,
                    None,
                ),
                (
                    Breeze,
                    26.0,
                    26.0,
                    4.0,
                    Some(18.0),
                    true,
                    true,
                    false,
                    (18.0, 18.0),
                    false,
                    None,
                ),
                (
                    Luna,
                    23.0,
                    23.0,
                    5.0,
                    None,
                    true,
                    false,
                    true,
                    (21.0, 21.0),
                    false,
                    None,
                ),
                (
                    Aero,
                    27.0,
                    46.0,
                    6.0,
                    None,
                    true,
                    false,
                    false,
                    (0.0, 20.0),
                    true,
                    None,
                ),
                (
                    Aqua,
                    23.0,
                    23.0,
                    8.0,
                    None,
                    false,
                    true,
                    false,
                    (15.0, 15.0),
                    false,
                    None,
                ),
            ];
            for (look, bw, cw, end, circle, icon, centred, bold, tile, hang, metro) in want {
                let st = style_of(look);
                assert_eq!(
                    (
                        st.button_w,
                        st.close_w,
                        st.end,
                        st.circle,
                        st.icon,
                        st.centred,
                        st.bold
                    ),
                    (bw, cw, end, circle, icon, centred, bold),
                    "{look:?}"
                );
                assert_eq!((st.hang, st.metro), (hang, metro), "{look:?}");
                // Only the era looks read the tile's size.
                if st.era.is_some() {
                    assert_eq!((st.tile.x, st.tile.y), tile, "{look:?}");
                }
            }
            // Emerald: Windows 11's buttons (no red Close, the bar's height), the title centred.
            let emerald = crate::palette::builtins()
                .into_iter()
                .find(|t| t.id == "emerald")
                .unwrap();
            let st = style_from(emerald.chrome.as_deref().unwrap());
            assert!(st.centred && st.metro.is_none() && st.circle.is_none() && st.era.is_none());
            assert_eq!(st.button_w, 46.0);
        }

        /// A glyph's centre lands on a whole pixel at every scale.
        #[test]
        fn caption_glyphs_centre_on_whole_pixels() {
            for ppp in [1.0f32, 1.25, 1.5, 1.75, 2.0] {
                for x0 in [0.0f32, 46.0, 57.6, 115.2] {
                    let face = Rect::from_min_size(pos2(x0, 0.8), vec2(46.0, 21.0));
                    let c = glyph_centre(face, ppp);
                    for v in [c.x * ppp, c.y * ppp] {
                        assert!((v - v.round()).abs() < 1e-3, "{ppp} {v}");
                    }
                }
            }
        }

        /// Mac OS X's gels draw their glyphs crisp (`glyph_px`) on the earlier painter's
        /// footprint (#3002): the cross and the bar as large as its feathered ones, Maximize's
        /// box smaller than both (its own `maximize-glyph-size`). Each glyph's box at 100 % and
        /// 125 %, in pixels across and down: the pixels it covers by two fifths or more (on the
        /// screenshots, the ones more than 80 levels from the gel without its glyph).
        #[test]
        fn aqua_glyphs_keep_their_earlier_footprint() {
            let ctx = egui::Context::default();
            egui_extras::install_image_loaders(&ctx);
            let buttons =
                &crate::chromespec::Chrome::preset(crate::palette::CaptionLook::Aqua).buttons;
            let want = [
                (CaptionButton::Close, 1.0, [8, 8]),
                (CaptionButton::Minimize, 1.0, [6, 2]),
                (CaptionButton::Maximize, 1.0, [4, 4]),
                (CaptionButton::Close, 1.25, [8, 8]),
                (CaptionButton::Minimize, 1.25, [8, 3]),
                (CaptionButton::Maximize, 1.25, [6, 6]),
            ];
            for (b, ppp, size) in want {
                let close = b == CaptionButton::Close;
                let s = buttons.glyph_size_of(close, b.own());
                // As `glyph_px` places it, around a whole pixel (`glyph_centre`).
                let c = pos2(96.0, 12.0);
                let at = super::super::snap(ppp, Rect::from_center_size(c, vec2(16.0, 16.0) * s));
                let px = [
                    (at.width() * ppp).round() as u32,
                    (at.height() * ppp).round() as u32,
                ];
                let src = b.shapes_svg(false, s, buttons.glyph_width, false);
                let egui::ImageSource::Bytes { uri, bytes } = src else {
                    panic!("not bytes")
                };
                ctx.include_bytes(uri.clone(), bytes);
                let hint = egui::load::SizeHint::Size {
                    width: px[0],
                    height: px[1],
                    maintain_aspect_ratio: true,
                };
                let Ok(egui::load::ImagePoll::Ready { image }) = ctx.try_load_image(&uri, hint)
                else {
                    panic!("{b:?} at {ppp}: not drawn");
                };
                let [w, _] = image.size;
                let inked: Vec<(usize, usize)> = image
                    .pixels
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.a() >= 102)
                    .map(|(i, _)| (i % w, i / w))
                    .collect();
                let span = |f: fn(&(usize, usize)) -> usize| {
                    let v = inked.iter().map(f);
                    v.clone().max().unwrap() - v.min().unwrap() + 1
                };
                assert_eq!(
                    [span(|p| p.0), span(|p| p.1)],
                    size,
                    "{b:?} at {ppp}: size {s}, drawn {px:?}"
                );
            }
        }

        /// #1612: Luna's active bar has Windows XP's rows on Luna's own colour (each stop sits on
        /// a row's centre at 100 %, so it is that row's colour), its light band first, and the
        /// inactive bar keeps its stops. Its chrome's data (`[bar]`).
        #[test]
        fn luna_active_bar_has_xp_rows() {
            let near = |c: Color32, xp: u32| {
                let [_, r, g, b] = xp.to_be_bytes();
                let d = |x: u8, y: u8| x.abs_diff(y);
                assert!(
                    d(c.r(), r) <= 3 && d(c.g(), g) <= 3 && d(c.b(), b) <= 3,
                    "{c:?} vs #{xp:06x}"
                );
            };
            let theme =
                crate::themefile::builtin("luna", include_str!("../assets/themes/luna.toml"));
            let pal = &theme.light;
            assert_eq!(pal.caption, Color32::from_rgb(0x00, 0x54, 0xe3));
            let chrome = crate::chromespec::Chrome::preset(crate::palette::CaptionLook::Luna);
            let stops = chrome.bar(pal, true).unwrap();
            let at = |row: f32| {
                let t = (row + 0.5) / CAPTION_H;
                stops.iter().find(|s| (s.0 - t).abs() < 1e-4).unwrap().1
            };
            near(at(1.0), 0x3d95ff); // the light band
            near(stops[0].1, 0x3d95ff); // first: the window's frame takes it
            near(at(2.0), 0x2b90ff);
            near(at(7.0), 0x0054e3); // the bar's own colour
            near(at(CAPTION_H - 7.0), 0x0069ff); // lighter toward the bottom
            near(at(CAPTION_H - 1.0), 0x0041ce); // the dark bottom edge
            let inactive = pal.caption_inactive;
            assert_eq!(inactive, Color32::from_rgb(0x7a, 0x96, 0xdf));
            let old = chrome.bar(pal, false).unwrap();
            assert_eq!(old[0], (0.0, crate::derive::shade(inactive, 0.1)));
            assert_eq!(old.len(), 8);
        }

        /// The fallback `paint`: the bar's top corners rounded, the frame's outer ring outside
        /// them (the corner pixel itself), each pixel on the curve part of each, the same at
        /// both corners; nothing below the radius. Without corners, square.
        #[test]
        fn painted_corners_round_the_bar_s_top() {
            let (bar, ring) = (Color32::from_rgb(0, 84, 227), Color32::from_rgb(0, 30, 120));
            for ppp in [1.0, 1.25] {
                let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, CAPTION_H));
                let mut cv = crate::pixels::Canvas::new(rect, ppp);
                paint_bar(&mut cv, rect, &[(0.0, bar)], Some((8.0, ring)));
                let (w, _) = cv.size();
                assert_eq!(cv.get(0, 0), ring, "{ppp}");
                assert_eq!(cv.get(w - 1, 0), ring, "{ppp}");
                let r = (8.0 * ppp).round() as i32;
                assert_eq!(cv.get(r, 0), bar, "{ppp}");
                assert_eq!(cv.get(0, r), bar, "{ppp}");
                let curve = cv.get(2, 2);
                assert!(curve != bar && curve != ring && curve.a() == 255, "{ppp}");
                assert_eq!(curve, cv.get(w - 3, 2), "{ppp}");
                let mut square = crate::pixels::Canvas::new(rect, ppp);
                paint_bar(&mut square, rect, &[(0.0, bar)], None);
                assert_eq!(square.get(0, 0), bar, "{ppp}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2008: a drop-down's item icon sits 5 points in from its leading edge, centred in its
    /// height on a whole point, the label after it; at the right in a right-to-left interface.
    #[test]
    fn a_drop_downs_icon_leads_its_label() {
        let rc = Rect::from_min_size(pos2(100.0, 40.0), vec2(200.0, 21.0));
        let ltr = face_icon_rect(rc);
        assert_eq!(
            ltr,
            Rect::from_min_size(pos2(105.0, 42.0), vec2(MARK, MARK))
        );
        let _rtl = Surface::enter_if(true, 0.0, 400.0);
        let rtl = face_icon_rect(rc);
        assert_eq!(
            rtl,
            Rect::from_min_size(pos2(279.0, 42.0), vec2(MARK, MARK))
        );
        assert_eq!(ITEM_ICON_ROOM, MARK + 5.0);
    }

    /// #2008: a message line's mark goes at its x, its text after it; no mark, no room taken.
    #[test]
    fn a_message_lines_text_hangs_after_its_mark() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let p = ui.painter().clone();
            assert_eq!(note_mark(ui, &p, 11.0, 30.0, None), 11.0);
            assert_eq!(
                note_mark(ui, &p, 11.0, 30.0, Some(crate::icons::Mark::Fail)),
                11.0 + NOTE_INDENT
            );
        });
        out.textures_delta.clear();
    }

    /// #1192: every system dialog `start_pick` shows is counted open while it runs (the freeze
    /// watchdog doesn't take macOS's window thread in it for a frozen window), and closed once
    /// answered, or when the code that shows it panics.
    #[test]
    fn a_picker_is_counted_open_while_it_runs() {
        let _turn = crate::crash::DIALOG_TESTS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let ctx = egui::Context::default();
        let frame = |ctx: &egui::Context| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
            out.textures_delta.clear();
        };
        let waited = |what: &str, done: &mut dyn FnMut() -> bool| {
            let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while !done() {
                assert!(std::time::Instant::now() < until, "{what}");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        // Answered: open while its dialog runs, closed with the answer.
        let (tx, rx) = std::sync::mpsc::channel();
        start_pick(&ctx, "test-1192", move || {
            tx.send(crate::crash::dialogs_open()).unwrap();
            Some(std::path::PathBuf::from("answer"))
        });
        assert_eq!(
            crate::crash::dialogs_open(),
            0,
            "not before a frame starts it"
        );
        frame(&ctx);
        let open = rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        assert_eq!(open, 1);
        let mut answer = None;
        waited("the answer", &mut || {
            frame(&ctx);
            answer = answer.take().or_else(|| picked(&ctx, "test-1192"));
            answer.is_some()
        });
        assert_eq!(answer, Some(std::path::PathBuf::from("answer")));
        assert_eq!(crate::crash::dialogs_open(), 0);
        // Its code panics (its thread ends without an answer): closed all the same.
        let (tx, rx) = std::sync::mpsc::channel();
        start_pick(&ctx, "test-1192-panic", move || {
            tx.send(()).unwrap();
            panic!("a dialog's code panics");
        });
        frame(&ctx);
        rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        waited("closed after the panic", &mut || {
            crate::crash::dialogs_open() == 0
        });
    }

    /// #1088: the name typed in Download File Info's Save dialog is the download's, its
    /// extension kept or replaced as typed, the same on every system.
    #[test]
    fn a_name_typed_in_the_save_dialog_is_the_one_saved() {
        let dir = std::env::temp_dir().join("mdm-1088");
        let was = "MPC-BE.1.9.3.x86.7z";
        // As a dialog answers, the name whole after the folder (`join` would read `a:` as a
        // drive on Windows).
        let saved = |typed: &str| {
            let picked = format!("{}{}{typed}", dir.display(), std::path::MAIN_SEPARATOR);
            saved_name(was, std::path::Path::new(&picked))
        };
        // Typed without an extension (GTK's and macOS's dialogs keep it so): the download's.
        assert_eq!(saved("testName"), dir.join("testName.7z"));
        // With Windows' own (it added the type's extension): as it is.
        assert_eq!(saved("testName.7z"), dir.join("testName.7z"));
        // Another extension typed: replaced, as typed.
        assert_eq!(saved("testName.zip"), dir.join("testName.zip"));
        assert_eq!(saved("my.file.v2.zip"), dir.join("my.file.v2.zip"));
        // The name unchanged: the same file.
        assert_eq!(saved(was), dir.join(was));
        // A name Windows can't hold (a Linux or macOS dialog lets these through): made valid.
        assert_eq!(saved("a:b?.7z"), dir.join("a_b_.7z"));
        assert_eq!(saved("con"), dir.join("_con.7z"));
        assert_eq!(saved("name. . "), dir.join("name.7z"));
        // A download without an extension adds none.
        assert_eq!(saved_name("README", &dir.join("notes")), dir.join("notes"));
    }

    /// #1088: the Save dialog's answer replaces a file only when it is the file the dialog asked
    /// "Replace?" about: one that is there, under the name the dialog answered with.
    #[test]
    fn the_save_dialog_replaces_only_the_file_it_asked_about() {
        let d = tempfile::tempdir().unwrap();
        let was = "MPC-BE.1.9.3.x86.7z";
        let answer = |name: &str| {
            let picked = d.path().join(name);
            replaces_picked(&picked, &saved_name(was, &picked))
        };
        std::fs::write(d.path().join("taken.7z"), b"old").unwrap();
        std::fs::write(d.path().join("taken"), b"old").unwrap();
        std::fs::create_dir(d.path().join("box.7z")).unwrap();
        // There, the name as answered: asked about, and answered Yes.
        assert!(answer("taken.7z"));
        // Not there: nothing to replace.
        assert!(!answer("new.7z"));
        // `taken` (no extension) is there, but the download is saved as `taken.7z`: the dialog
        // asked about `taken`, not about that one.
        assert!(!answer("taken"));
        // A folder is never replaced.
        assert!(!answer("box.7z"));
    }

    /// `r` already gives the screen rect (mirrored in RTL); `rect` around it mirrors it back,
    /// so the thing stays at its English place in Arabic (#170: the browser offer window's logo
    /// over its subline). No window does that.
    #[test]
    fn no_rect_is_mirrored_twice() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let twice = ["rect(r(", "rect(winui::r("];
        let mut found = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let Ok(src) = std::fs::read_to_string(&path) else {
                continue;
            };
            for (n, line) in src.lines().enumerate() {
                let code = line.split("//").next().unwrap_or_default();
                if twice.iter().any(|t| code.contains(t)) && !code.contains("\"rect(") {
                    found.push(format!("{}:{}", path.display(), n + 1));
                }
            }
        }
        assert!(found.is_empty(), "rect(r(...)) mirrors twice: {found:?}");
    }

    /// `f` with a painter whose Tahoma is the interface font (as on macOS and Linux).
    fn with_painter(f: impl FnOnce(&Painter)) {
        let ctx = egui::Context::default();
        let mut defs = egui::FontDefinitions::default();
        install_fonts(&mut defs, None);
        ctx.set_fonts(defs);
        let mut f = Some(f);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            if let Some(f) = f.take() {
                f(ui.painter());
            }
        });
        out.textures_delta.clear();
    }

    /// #2731: a paragraph broken inside a value it holds (a path, an address in an error) keeps
    /// the value apart on each line: every line closes what it opens, and the next one opens it
    /// again, so the value's rest can't take the sentence's direction on its own line.
    #[test]
    fn a_value_broken_across_lines_stays_isolated_on_each() {
        const LRI: char = '\u{2066}';
        const PDI: char = '\u{2069}';
        with_painter(|p| {
            let path = r"C:\Users\someone\Downloads\Video\A long video name.mp4";
            let s = format!("تعذر حفظ الملف في {LRI}{path}{PDI} لأن القرص ممتلئ.");
            let room = text_width(p, "تعذر حفظ الملف في C:\\Users\\someone");
            let lines = wrap_lines(p, &s, room);
            assert!(lines.len() > 2, "{lines:?}");
            for line in &lines {
                let opened = line
                    .chars()
                    .filter(|c| ('\u{2066}'..='\u{2068}').contains(c))
                    .count();
                let closed = line.chars().filter(|c| *c == PDI).count();
                assert_eq!(opened, closed, "{line:?} in {lines:?}");
            }
            // The path's continuation lines open it again, left to right.
            let start = format!("{LRI}C:");
            for line in lines
                .iter()
                .filter(|l| l.contains('\\') && !l.contains(&start))
            {
                assert!(line.starts_with(LRI), "{line:?} in {lines:?}");
            }
            // Nothing is lost or added but the marks.
            let plain: String = lines
                .concat()
                .chars()
                .filter(|c| !('\u{2066}'..='\u{2069}').contains(c) && *c != ' ')
                .collect();
            assert_eq!(
                plain,
                s.chars()
                    .filter(|c| !('\u{2066}'..='\u{2069}').contains(c) && *c != ' ')
                    .collect::<String>()
            );
        });
    }

    #[test]
    fn a_note_stops_at_the_bottom_of_its_page() {
        with_painter(|p| {
            // Room for three lines of 13 px from 438: 438, 451, 464; 474 is the page's edge, so
            // the fourth (477) is left out.
            assert_eq!(lines_that_fit(438.0, 474.0, 13.0), 3);
            assert_eq!(lines_that_fit(438.0, 481.0, 13.0), 4);
            // A page with no room at all keeps one line, and no zero-line paragraph.
            assert_eq!(lines_that_fit(438.0, 430.0, 13.0), 1);
            let lines: Vec<String> = ["one", "two", "three", "four"].map(String::from).to_vec();
            let shown = lines_until(p, &lines, 3, 300.0);
            assert_eq!(shown.len(), 3);
            // The left-out lines are said by the last one's "...", inside its room.
            assert!(shown[2].ends_with("..."), "{shown:?}");
            assert!(text_width(p, &shown[2]) <= 300.0);
            // Every line fits: drawn as they are.
            assert_eq!(lines_until(p, &lines, 4, 300.0), lines);
        });
    }

    #[test]
    fn a_single_line_label_never_grows_another_row() {
        with_painter(|p| {
            // A title that fits is drawn as it is, with nothing to hover.
            let (rc, cut) = text_fit(p, 11.0, 70.0, "A short title", TEXT(), 489.0);
            assert!(!cut);
            assert!(rc.right() <= 489.0);
            // An empty one draws nothing and is not a cut.
            let (rc, cut) = text_fit(p, 11.0, 70.0, "", TEXT(), 489.0);
            assert!(!cut);
            assert_eq!(rc.width(), 0.0);
            // A column with room for the "..." alone stays in its column.
            let right = 11.0 + text_width(p, "...") + 1.0;
            let (rc, cut) = text_fit(p, 11.0, 70.0, "A title", TEXT(), right);
            assert!(cut);
            assert!(rc.right() <= right);
            // A long title stays one row, whatever it has in it: unbroken, wide Unicode, and
            // line breaks (a site's title). A cut says the whole original is shown on hover.
            let cases = [
                "W".repeat(2000),
                "日本語".repeat(500),
                "مرحبا بالعالم ".repeat(100),
                "🎬".repeat(500),
                "Short\ntitle".to_owned(),
                "Short\rtitle".to_owned(),
                "Long title\r\nwith more than one line\nand a third".to_owned(),
                "\n".to_owned(),
                "a\n".repeat(100),
            ];
            for s in cases {
                let (rc, cut) = text_fit(p, 11.0, 70.0, &s, TEXT(), 489.0);
                assert!(cut, "not cut, so no whole text on hover: {s:?}");
                assert!(rc.right() <= 489.0, "past its right edge: {s:?}");
                assert!(rc.height() <= 20.0, "more than one row: {s:?}");
            }
        });
    }

    #[test]
    fn a_row_of_buttons_widens_for_long_labels_only() {
        with_painter(|p| {
            // Short labels keep their English places (Download video's bottom row).
            let row = [("Later", 73.0), ("Cancel", 73.0)];
            assert_eq!(
                buttons_to_right(p, 489.0, 8.0, &row, 160.0),
                vec![(335.0, 73.0), (416.0, 73.0)]
            );
            assert_eq!(
                buttons_from_left(p, 11.0, 8.0, &row, 160.0),
                vec![(11.0, 73.0), (92.0, 73.0)]
            );
            // A long one is as wide as its text and the room inside the border, up to the most
            // allowed; the row keeps its end and its gaps.
            let long = "A label much longer than its English button";
            let want = (text_width(p, long) + 16.0).ceil();
            let row = [(long, 90.0), ("Cancel", 73.0)];
            let placed = buttons_to_right(p, 489.0, 8.0, &row, 400.0);
            assert_eq!(placed[0], (489.0 - 73.0 - 8.0 - want, want));
            assert_eq!(placed[1], (416.0, 73.0));
            let placed = buttons_from_left(p, 11.0, 8.0, &row, 400.0);
            assert_eq!(placed[1].0, 11.0 + want + 8.0);
            assert_eq!(buttons_to_right(p, 489.0, 8.0, &row, 120.0)[0].1, 120.0);
            // Its label then fits whole (no "...").
            let rc = Rect::from_min_size(pos2(0.0, 0.0), vec2(want, 21.0));
            assert!(!fit_label(p, long, rc).1);
        });
    }

    #[test]
    fn a_row_keeps_its_english_places_and_uneven_gaps() {
        // Download File Info's row: gaps of 19 and 18 px, ending at 461.
        let row = [
            (97.0, 109.0, 90.0),
            (225.0, 109.0, 95.0),
            (352.0, 109.0, 50.0),
        ];
        assert_eq!(
            place_row(&row, 19.0, 11.0, 200.0),
            vec![(97.0, 109.0), (225.0, 109.0), (352.0, 109.0)]
        );
        // The middle one grows: it widens to the left and pushes the first, the gaps kept.
        let row = [
            (97.0, 109.0, 90.0),
            (225.0, 109.0, 150.0),
            (352.0, 109.0, 50.0),
        ];
        assert_eq!(
            place_row(&row, 19.0, 11.0, 200.0),
            vec![(56.0, 109.0), (184.0, 150.0), (352.0, 109.0)]
        );
        // A button with room before it grows into it without moving the others.
        let row = [
            (30.0, 138.0, 100.0),
            (311.0, 82.0, 120.0),
            (422.0, 73.0, 60.0),
        ];
        assert_eq!(
            place_row(&row, 8.0, 30.0, 200.0),
            vec![(30.0, 138.0), (273.0, 120.0), (422.0, 73.0)]
        );
        // The last one grows into the room before it, then pushes, `gap` apart.
        let row = [(311.0, 82.0, 60.0), (422.0, 73.0, 120.0)];
        assert_eq!(
            place_row(&row, 8.0, 0.0, 200.0),
            vec![(285.0, 82.0), (375.0, 120.0)]
        );
        // At most `max`.
        let row = [(311.0, 82.0, 60.0), (422.0, 73.0, 300.0)];
        assert_eq!(place_row(&row, 8.0, 0.0, 150.0)[1], (345.0, 150.0));
        // The Scheduler's row: the first, at the row's start, grows; those it reaches move right
        // as little as they must, the rest keep their places.
        let english = [21.0, 102.0, 216.0, 297.0, 390.0, 484.0, 565.0];
        let row: Vec<(f32, f32, f32)> = english
            .iter()
            .enumerate()
            .map(|(i, &x)| (x, 73.0, if i == 0 { 116.0 } else { 60.0 }))
            .collect();
        let xs: Vec<f32> = place_row(&row, 8.0, 21.0, 200.0)
            .iter()
            .map(|p| p.0)
            .collect();
        assert_eq!(xs, [21.0, 145.0, 226.0, 307.0, 390.0, 484.0, 565.0]);
    }

    #[test]
    fn a_full_row_takes_room_from_buttons_wider_than_their_label() {
        // The crash report window's row: 588 px from 16 to 604, gaps of 6, no room to spare.
        let english = [
            (16.0, 170.0),
            (192.0, 110.0),
            (308.0, 110.0),
            (424.0, 112.0),
            (542.0, 62.0),
        ];
        let with = |fits: [f32; 5]| -> Vec<(f32, f32, f32)> {
            english
                .iter()
                .zip(fits)
                .map(|(&(x, w), f)| (x, w, f))
                .collect()
        };
        // English: as it is.
        let row = with([100.0, 80.0, 75.0, 110.0, 50.0]);
        assert_eq!(place_row(&row, 6.0, 16.0, 260.0), english.to_vec());
        // The fourth needs 166: the room is taken from those with the most to spare (the first,
        // then the third); the row keeps both its ends and its gaps.
        let row = with([110.0, 100.0, 95.0, 166.0, 50.0]);
        let placed = place_row(&row, 6.0, 16.0, 260.0);
        assert_eq!(placed[0], (16.0, 121.0));
        assert_eq!(placed[1].1, 110.0);
        assert_eq!(placed[2].1, 105.0);
        assert_eq!(placed[3].1, 166.0);
        assert_eq!(placed[4], (542.0, 62.0));
        for w in placed.windows(2) {
            assert_eq!(w[1].0 - (w[0].0 + w[0].1), 6.0);
        }
        // Not even then: no button goes under 73 px or its label, and the widest widened ones
        // are narrowed (back to their English width at most).
        let row = with([200.0, 150.0, 150.0, 250.0, 50.0]);
        let placed = place_row(&row, 6.0, 16.0, 260.0);
        let total: f32 = placed.iter().map(|p| p.1).sum::<f32>() + 4.0 * 6.0;
        assert_eq!(placed[0].0, 16.0);
        assert_eq!(total, 588.0);
        assert!(placed.iter().zip(&english).all(|(p, e)| p.1 >= e.1));
        assert!(
            placed
                .iter()
                .zip(&row)
                .all(|(p, r)| p.1 < r.2.max(r.1 + 1.0))
        );
    }

    /// A row laid out from its labels: one line each where they fit, the room left shared out,
    /// the last ending at its edge; too long, the labels that save the most go on two lines
    /// (never cut) and the row is taller.
    #[test]
    fn a_row_of_buttons_keeps_every_label_whole() {
        with_painter(|p| {
            let short = [
                "Send automatically",
                "Send manually",
                "Copy report",
                "Close",
            ];
            let row = fit_button_row(p, &short, 16.0, 604.0, 6.0);
            assert_eq!(row.height, 25.0);
            assert_eq!(row.labels, short.map(str::to_owned));
            let (x, w) = *row.places.last().unwrap();
            assert!((x + w - 604.0).abs() < 1.0, "{:?}", row.places);
            // From edge to edge.
            assert!((row.places[0].0 - 16.0).abs() < 1.0, "{:?}", row.places);
            for (i, (x, w)) in row.places.iter().enumerate() {
                assert!(*w >= text_width(p, short[i]) + 16.0 - 1.0, "{i}");
                if i > 0 {
                    let (px, pw) = row.places[i - 1];
                    assert!(x - (px + pw) >= 6.0 - 0.01, "{i}");
                }
            }
            // As long as a long language's: two lines where they help, every word kept.
            let long = [
                "Send these reports automatically",
                "Send this one by hand",
                "Copy the report",
                "Open its folder",
                "End and restart the program",
                "Close",
            ];
            let row = fit_button_row(p, &long, 16.0, 604.0, 6.0);
            assert_eq!(row.height, 34.0);
            assert!(row.labels.iter().any(|l| l.contains('\n')));
            let (x, w) = *row.places.last().unwrap();
            assert!((x + w - 604.0).abs() < 1.0);
            assert!(row.places[0].0 >= 16.0 - 0.01, "{:?}", row.places);
            for (i, (l, (_, w))) in row.labels.iter().zip(&row.places).enumerate() {
                assert_eq!(l.replace('\n', " "), long[i]);
                for line in l.split('\n') {
                    assert!(text_width(p, line) + 16.0 <= w + 1.0, "{line:?} in {w}");
                }
            }
            assert_eq!(row.labels[5], "Close");
        });
    }

    #[test]
    fn a_label_that_fits_keeps_its_button_as_it_is() {
        with_painter(|p| {
            // Whole with less than the usual room around it (Download a gallery's English
            // Install button): not widened, alone or in a row.
            let label = "Install gallery-dl";
            let text = text_width(p, label);
            let tight = (text + 6.0).ceil();
            assert_eq!(button_fit_width(p, label, tight, 300.0), tight);
            assert_eq!(
                button_row(p, &[(label, 100.0, tight)], 8.0, 0.0, 300.0),
                vec![(100.0, tight)]
            );
            // Cut: as wide as the label and the usual room.
            let cut = (text + 2.0).floor();
            assert_eq!(button_fit_width(p, label, cut, 300.0), (text + 16.0).ceil());
        });
    }

    #[test]
    fn a_title_takes_a_second_line_only_where_one_is_too_long() {
        with_painter(|p| {
            let font = tahoma_bold();
            let s = "Proxy socks configuration page";
            let whole = text_width_font(p, font.clone(), s);
            // Room for it: one line, as it is.
            assert_eq!(fit_lines(p, font.clone(), s, whole), vec![s]);
            // Short of room: two lines, broken where the wider is narrowest.
            let two = fit_lines(p, font.clone(), s, whole - 1.0);
            assert_eq!(two, vec!["Proxy socks", "configuration page"]);
            // After a slash or a hyphen, the mark kept on the first line.
            let two = fit_lines(p, font.clone(), "Proxyserver/SOCKS-konfiguration", 10.0);
            assert_eq!(two.concat(), "Proxyserver/SOCKS-konfiguration");
            assert!(two[0].ends_with('/') || two[0].ends_with('-'), "{two:?}");
            // A word with no place to break stays whole.
            assert_eq!(
                fit_lines(p, font.clone(), "Konfiguration", 10.0),
                vec!["Konfiguration"]
            );
            // Chinese breaks between its characters.
            assert_eq!(fit_lines(p, font, "代理服务器配置", 10.0).len(), 2);
        });
    }

    #[test]
    fn a_drop_down_is_as_wide_as_its_widest_choice() {
        with_painter(|p| {
            // Short choices: its English width.
            assert_eq!(
                combo_fit_width(p, &["Sleep", "Hibernate"], 119.0, 300.0),
                119.0
            );
            // A long one: it and the chevron's room, whichever is chosen.
            let long = "A choice much longer than its English box";
            let want = (text_width(p, long) + 24.0).ceil();
            assert_eq!(combo_fit_width(p, &["Sleep", long], 119.0, 300.0), want);
            // No room for it: as wide as there is (it ends in "..."), never below English.
            assert_eq!(combo_fit_width(p, &[long], 119.0, 150.0), 150.0);
            assert_eq!(combo_fit_width(p, &[long], 119.0, 80.0), 119.0);
        });
    }

    #[test]
    fn a_row_from_the_left_widens_to_the_right() {
        with_painter(|p| {
            let long = "A label much longer than its English button";
            let want = (text_width(p, long) + 16.0).ceil();
            // Short labels: their English places.
            let row = [("OK", 11.0, 90.0), ("Cancel", 107.0, 90.0)];
            assert_eq!(
                button_row_from_left(p, &row, 6.0, 400.0, 300.0),
                vec![(11.0, 90.0), (107.0, 90.0)]
            );
            assert_eq!(
                button_row(p, &row, 6.0, 0.0, 300.0),
                vec![(11.0, 90.0), (107.0, 90.0)]
            );
            // A long first one pushes the second right, the gap kept.
            let row = [(long, 11.0, 90.0), ("Cancel", 107.0, 90.0)];
            let placed = button_row_from_left(p, &row, 6.0, 600.0, 400.0);
            assert_eq!(placed, vec![(11.0, want), (11.0 + want + 6.0, 90.0)]);
            // The same as a row ending at the right: the first grows to the left.
            let placed = button_row(p, &row, 6.0, -400.0, 400.0);
            assert_eq!(placed, vec![(101.0 - want, want), (107.0, 90.0)]);
            // Toggling labels: laid out for the widest translation.
            assert_eq!(widest_label(p, &["OK", long]), long);
            // A lone button widens around its centre, inside its room. (Labels from variables:
            // the catalog's extractor takes literal ones as texts to translate.)
            let short = "OK";
            assert_eq!(
                button_around(p, short, 480.0, 73.0, 460.0, 562.0),
                (480.0, 73.0)
            );
            assert_eq!(
                button_around(p, long, 480.0, 73.0, 460.0, 562.0),
                (460.0, 102.0)
            );
            let label = "Preview the part downloaded";
            let w = (text_width(p, label) + 16.0).ceil();
            let (x, got) = button_around(p, label, 480.0, 73.0, 400.0, 600.0);
            assert_eq!(got, w);
            assert!((x + w / 2.0 - 516.5).abs() <= 1.0);
        });
    }

    #[test]
    fn data_keeps_its_own_lines_and_reads_left_to_right() {
        with_painter(|p| {
            // A report's lines (Windows' line ends too) stay lines; only a long one wraps.
            let report = "Kind: freeze\r\nTime: 2026-11-06 10:00:01\n\n  at mdm::app::update\nend";
            assert_eq!(
                wrap_lines(p, report, 1000.0),
                vec![
                    "Kind: freeze",
                    "Time: 2026-11-06 10:00:01",
                    "",
                    "  at mdm::app::update",
                    "end"
                ]
            );
            let long = "one two three four five six seven eight nine ten";
            let lines = wrap_lines(p, long, text_width(p, "one two three") + 1.0);
            assert_eq!(lines[0], "one two three");
            assert!(
                lines
                    .iter()
                    .all(|l| text_width(p, l) <= text_width(p, "one two three") + 1.0)
            );
            // Drawn: as many lines (a translation's paragraph is flowed again, data never).
            assert_eq!(
                data_paragraph(p, 24.0, 100.0, report, TEXT(), 400.0, 14.0),
                5
            );
        });
    }

    /// #3485 (in #2729): Chinese after a word that starts in Latin letters ("XZ；拆分…") fills the
    /// line; a cut inside a file type goes before it, not back to the line's last space, which
    /// left half the line empty; a cut right after a Latin word, or at the space after it, stays
    /// there. Without Chinese or Japanese, a word wider than the line is still cut where the room
    /// ends.
    #[test]
    fn chinese_after_a_latin_word_fills_the_line() {
        with_painter(|p| {
            // Options → Archives' first two paragraphs.
            let zip = "ZIP、7Z、RAR、TAR、GZ 和 XZ；拆分压缩包（.part1.rar、.7z.001）仅在";
            let seven = "7z 和 RAR 压缩包由 7-Zip（/usr/bin/7z）解压。";
            let lines = |s, upto| wrap_lines(p, s, text_width(p, upto) + 1.0);
            assert_eq!(
                lines(
                    zip,
                    "ZIP、7Z、RAR、TAR、GZ 和 XZ；拆分压缩包（.part1.rar、.7z.0"
                )[0],
                "ZIP、7Z、RAR、TAR、GZ 和 XZ；拆分压缩包（.part1.rar、"
            );
            // After "XZ", "；" (never a line's start) would take the "Z" down with it: both go.
            assert_eq!(
                lines(zip, "ZIP、7Z、RAR、TAR、GZ 和 XZ")[0],
                "ZIP、7Z、RAR、TAR、GZ 和"
            );
            assert_eq!(
                lines(seven, "7z 和 RAR 压缩包由 7-Zip")[0],
                "7z 和 RAR 压缩包由 7-Zip"
            );
            // Cut at the space after it, Japanese's "Mister Download Manager" stays on the line.
            let ja = "どのブラウザーもまだ Mister Download Manager に到達できません。";
            let mdm = "どのブラウザーもまだ Mister Download Manager";
            assert_eq!(lines(ja, mdm)[0], mdm);
            // A delete question's name: not cut after its opening „.
            let de = "Möchten Sie „Ubuntu_Server_Installationsabbild_2024.iso“ wirklich löschen?";
            assert_eq!(
                lines(de, "„Ubuntu_Server_Installations")[1],
                "„Ubuntu_Server_Installations"
            );
        });
    }

    #[test]
    fn data_starts_at_the_left_of_its_room_in_rtl_too() {
        assert_eq!(data_left(24.0, 400.0), 24.0);
        // English 24..400 in a 600 px window, mirrored: on screen 200..576, read from 200.
        let _s = Surface::enter_if(true, 0.0, 600.0);
        assert_eq!(data_left(24.0, 400.0), 200.0);
    }

    #[test]
    fn a_widened_button_grows_into_the_room_before_it_in_rtl_too() {
        with_painter(|p| {
            let long = "A label much longer than its English button";
            let english = Rect::from_min_size(pos2(401.0, 135.0), vec2(96.0, 21.0));
            let ltr = button_rect_for(p, english, long, 300.0);
            assert_eq!(ltr.right(), 497.0);
            assert!(ltr.left() < 401.0);
            // Mirrored: the button is at the window's left, and grows to the right (inwards).
            let _s = Surface::enter_if(true, 0.0, 600.0);
            let shown = button_rect_for(p, rect(english), long, 300.0);
            assert_eq!(shown.left(), 600.0 - 497.0);
            assert_eq!(shown.width(), ltr.width());
            assert_eq!(rect(shown), ltr);
        });
    }

    #[test]
    fn a_path_is_shortened_in_the_middle_and_keeps_its_file_name() {
        let ctx = egui::Context::default();
        let font = FontId::proportional(11.0);
        let path = r"C:\Users\Someone\Downloads\Video\Ştirile PRO TV - 4 Noiembrie 2026 _ Cutremur politic după alegerile din Statele Unite.mp4";
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let p = ui.painter();
            let width = |s: &str| text_width_font(p, font.clone(), s);
            // Fits: as it is.
            assert_eq!(ellipsize_middle(p, &font, "C:\\a.mp4", 400.0), "C:\\a.mp4");
            for max in [120.0, 200.0, 300.0] {
                let s = ellipsize_middle(p, &font, path, max);
                assert!(width(&s) <= max, "{s} is wider than {max}");
                assert!(s.starts_with("C:\\") && s.ends_with(".mp4"), "{s}");
                assert!(s.contains("..."), "{s}");
            }
            // Nothing fits but the dots: no panic, the dots alone.
            assert_eq!(ellipsize_middle(p, &font, path, 1.0), "...");
        });
        out.textures_delta.clear();
    }

    /// A row list drawn headless with AccessKit on: its rows' nodes (role, name, place in the
    /// list) and the list's state after the frame.
    struct Drawn {
        rows: Vec<(egui::accesskit::NodeId, String, usize, usize)>,
        list_children: usize,
        /// Rows a screen reader can move its focus to (#1190).
        focusable_rows: usize,
        /// The list's active descendant: the row a screen reader says has the focus.
        active: Option<egui::accesskit::NodeId>,
        st: RowList,
        events: RowEvents,
        took: std::time::Duration,
    }

    #[test]
    fn a_reorderable_list_drops_at_an_insertion_line_only_inside_its_rows() {
        use egui::{Event, PointerButton};
        let start = pos2(50.0, 22.0);
        for (end, expected) in [(pos2(50.0, 66.0), Some(3)), (pos2(240.0, 66.0), None)] {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let btn = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let st = RowList {
                reorderable: true,
                ..Default::default()
            };
            let idle = draw_list(&ctx, 8, st, vec![]);
            let press = draw_list(
                &ctx,
                8,
                idle.st,
                vec![Event::PointerMoved(start), btn(start, true)],
            );
            let drag = draw_list(
                &ctx,
                8,
                press.st,
                vec![Event::PointerMoved(pos2(50.0, 42.0))],
            );
            assert_eq!(drag.events.drag_started, Some(0));
            let moved = draw_list(&ctx, 8, drag.st, vec![Event::PointerMoved(end)]);
            let drop = draw_list(&ctx, 8, moved.st, vec![btn(end, false)]);
            assert_eq!(drop.events.dropped_before, expected);
            assert!(drop.st.drag_scroll_at.is_none());
        }
    }

    /// A selection box picks the rows it touches, either way it is dragged; one from below the
    /// last row up picks from the last row up.
    #[test]
    fn a_selection_box_picks_the_rows_it_touches() {
        assert_eq!(rows_in_box(5.0, 40.0, 10, 17.0), 0..3);
        assert_eq!(rows_in_box(40.0, 5.0, 10, 17.0), 0..3);
        assert_eq!(rows_in_box(300.0, 40.0, 5, 17.0), 2..5);
        assert_eq!(rows_in_box(-20.0, 10.0, 5, 17.0), 0..1);
        assert!(
            rows_in_box(100.0, 300.0, 5, 17.0).is_empty(),
            "below the rows"
        );
        assert!(rows_in_box(-30.0, -5.0, 5, 17.0).is_empty(), "above them");
        assert!(rows_in_box(0.0, 50.0, 0, 17.0).is_empty(), "no rows");
    }

    /// A list with a box (columns ending at x 150), whose rows are taken by their left part only
    /// (a file's name, x up to 60), drawn headless: each frame's events and state, after an idle
    /// first frame.
    fn box_frames(boxes: bool, frames: Vec<Vec<egui::Event>>) -> Vec<(RowEvents, RowList)> {
        let ctx = egui::Context::default();
        let mut st = RowList {
            reorderable: true,
            box_select: boxes.then_some(150.0),
            ..Default::default()
        };
        let mut out = Vec::new();
        for events in std::iter::once(vec![]).chain(frames) {
            let mut ev = RowEvents::default();
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0))),
                events,
                ..Default::default()
            };
            let mut drawn = ctx.run_ui(input, |ui| {
                let rc = Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(200.0, 102.0));
                ev = row_list(
                    ui,
                    "box-rows",
                    rc,
                    8,
                    20.0,
                    &mut st,
                    |_, _, _, row, look| {
                        look.grips
                            .push(Rect::from_x_y_ranges(row.left()..=60.0, row.y_range()));
                    },
                );
            });
            drawn.textures_delta.clear();
            out.push((ev, st));
        }
        out.remove(0);
        out
    }

    /// A press and a drag to `to` (in two steps), then the release, with `mods` held.
    fn box_drag(from: Pos2, to: Pos2, mods: egui::Modifiers) -> Vec<Vec<egui::Event>> {
        let btn = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: mods,
        };
        vec![
            vec![egui::Event::PointerMoved(from), btn(from, true)],
            vec![egui::Event::PointerMoved(from.lerp(to, 0.5))],
            vec![egui::Event::PointerMoved(to)],
            vec![btn(to, false)],
        ]
    }

    /// As in Explorer's details view: a drag on a row's grip moves the row; one from the rest of
    /// a row, or from beside the rows, draws a box that picks the rows it touches (with Ctrl, as
    /// an addition) and gives the list the keys; a list without boxes moves the row from anywhere.
    #[test]
    fn a_box_starts_where_no_row_is_gripped_and_picks_the_rows_it_touches() {
        let none = egui::Modifiers::NONE;
        // Rows are 20 high from y 12: row 0 is 12..32, row 2 is 52..72.
        let on_grip = box_frames(true, box_drag(pos2(40.0, 22.0), pos2(40.0, 62.0), none));
        assert_eq!(on_grip[1].0.drag_started, Some(0), "the grip moves the row");
        assert!(on_grip.iter().all(|(e, _)| e.boxed.is_none()));

        let in_row = box_frames(true, box_drag(pos2(100.0, 22.0), pos2(100.0, 62.0), none));
        assert!(in_row.iter().all(|(e, _)| e.drag_started.is_none()));
        let (started, st) = &in_row[1];
        let b = started
            .boxed
            .as_ref()
            .expect("a box from the row's empty part");
        assert!(b.started && !b.add);
        assert_eq!(b.rows, 0..2);
        assert_eq!(st.selected, Some(0));
        let (moved, _) = &in_row[2];
        assert_eq!(
            moved.boxed.as_ref().map(|b| (b.rows.clone(), b.started)),
            Some((0..3, false))
        );
        assert!(moved.focused, "a box gives the list the keys");
        assert!(in_row[3].1.boxing.is_none() && in_row[3].1.press.is_none());

        // From right of the columns, with Ctrl: it picks rows once it reaches the columns.
        let ctrl = egui::Modifiers::COMMAND;
        let beside = box_frames(true, box_drag(pos2(170.0, 62.0), pos2(100.0, 22.0), ctrl));
        let b = beside[2]
            .0
            .boxed
            .as_ref()
            .expect("a box from beside the rows");
        assert!(b.add);
        assert_eq!(b.rows, 0..3);
        let right_only = box_frames(true, box_drag(pos2(170.0, 22.0), pos2(180.0, 62.0), none));
        let b = right_only[2]
            .0
            .boxed
            .as_ref()
            .expect("a box right of the columns");
        assert!(b.rows.is_empty());
        assert_eq!(right_only[2].1.selected, None);

        // Without boxes, the same drag moves the row.
        let plain = box_frames(false, box_drag(pos2(100.0, 22.0), pos2(100.0, 62.0), none));
        assert_eq!(plain[1].0.drag_started, Some(0));
        assert!(plain.iter().all(|(e, _)| e.boxed.is_none()));
    }

    fn draw_list(ctx: &egui::Context, n: usize, st: RowList, events: Vec<egui::Event>) -> Drawn {
        let mut st = st;
        let mut ev = RowEvents::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0))),
            events,
            ..Default::default()
        };
        let started = std::time::Instant::now();
        let mut out = ctx.run_ui(input, |ui| {
            let rc = Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(200.0, 102.0));
            ev = row_list(ui, "test-rows", rc, n, 20.0, &mut st, |_, _, i, _, look| {
                look.name = format!("Row {i}");
            });
        });
        let took = started.elapsed();
        out.textures_delta.clear();
        let update = out
            .platform_output
            .accesskit_update
            .expect("AccessKit is on");
        let mut rows = Vec::new();
        let by_id: std::collections::HashMap<_, _> =
            update.nodes.iter().map(|(id, n)| (*id, n)).collect();
        // The list's rows as a screen reader sees them: its children, through the containers
        // that AccessKit leaves out.
        fn options(
            by_id: &std::collections::HashMap<egui::accesskit::NodeId, &egui::accesskit::Node>,
            node: &egui::accesskit::Node,
        ) -> usize {
            node.children()
                .iter()
                .filter_map(|c| by_id.get(c))
                .map(|c| match c.role() {
                    egui::accesskit::Role::ListBoxOption => 1,
                    egui::accesskit::Role::GenericContainer => options(by_id, c),
                    _ => 0,
                })
                .sum()
        }
        let mut list_children = 0;
        let mut active = None;
        let mut focusable_rows = 0;
        for (id, node) in &update.nodes {
            match node.role() {
                egui::accesskit::Role::ListBoxOption => {
                    focusable_rows +=
                        usize::from(node.supports_action(egui::accesskit::Action::Focus));
                    rows.push((
                        *id,
                        node.label().unwrap_or_default().to_owned(),
                        node.position_in_set().unwrap_or(0),
                        node.size_of_set().unwrap_or(0),
                    ))
                }
                egui::accesskit::Role::ListBox => {
                    list_children = options(&by_id, node);
                    active = node.active_descendant();
                }
                _ => {}
            }
        }
        rows.sort_by_key(|r| r.2);
        Drawn {
            rows,
            list_children,
            focusable_rows,
            active,
            st,
            events: ev,
            took,
        }
    }

    fn ask(target: egui::accesskit::NodeId, action: egui::accesskit::Action) -> egui::Event {
        egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
            action,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: target,
            data: None,
        })
    }

    /// #111: every row of a short list is in the accessibility tree, in view or not, inside the
    /// list, named, with its place; a screen reader can scroll one into view or select it.
    #[test]
    fn every_row_of_a_short_list_is_reachable() {
        use egui::accesskit::Action;
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let st = RowList::default();
        let d = draw_list(&ctx, 40, st, vec![]);
        let d = draw_list(&ctx, 40, d.st, vec![]);
        assert_eq!(d.rows.len(), 40, "every row has a node");
        assert_eq!(d.list_children, 40, "inside the list");
        for (i, (_, name, pos, size)) in d.rows.iter().enumerate() {
            assert_eq!(
                (name.as_str(), *pos, *size),
                (format!("Row {i}").as_str(), i, 40)
            );
        }
        assert_eq!(d.st.first, 0);
        // Scroll into view: row 35 shows (the view is 5 rows).
        let row35 = d.rows[35].0;
        let d = draw_list(&ctx, 40, d.st, vec![ask(row35, Action::ScrollIntoView)]);
        assert!((d.st.first..d.st.first + 5).contains(&35), "{:?}", d.st);
        // Select (AccessKit's click) a row out of view: selected and brought into view.
        let row2 = d.rows[2].0;
        let d = draw_list(&ctx, 40, d.st, vec![ask(row2, Action::Click)]);
        assert_eq!((d.st.selected, d.events.picked), (Some(2), Some(2)));
        let d = draw_list(&ctx, 40, d.st, vec![]);
        assert!((d.st.first..d.st.first + 5).contains(&2), "{:?}", d.st);
    }

    /// #1190: a list's rows take a screen reader's focus (the row selected, the list given the
    /// keys), and while the list has them its selected row is its active descendant: what the
    /// reader says has the focus, followed as the keys move it.
    #[test]
    fn a_row_takes_the_focus_and_the_reader_follows_the_selection() {
        use egui::accesskit::Action;
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let d = draw_list(&ctx, 10, RowList::default(), vec![]);
        let d = draw_list(&ctx, 10, d.st, vec![]);
        assert_eq!(d.focusable_rows, 10);
        assert_eq!(d.active, None, "not focused: nothing followed");
        let row3 = d.rows[3].0;
        let d = draw_list(&ctx, 10, d.st, vec![ask(row3, Action::Focus)]);
        assert_eq!((d.st.selected, d.events.picked), (Some(3), Some(3)));
        let d = draw_list(&ctx, 10, d.st, vec![]);
        assert!(d.events.focused, "the list has the keys");
        assert_eq!(d.active, Some(row3));
        let down = egui::Event::Key {
            key: egui::Key::ArrowDown,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let d = draw_list(&ctx, 10, d.st, vec![down]);
        assert_eq!(d.st.selected, Some(4));
        let d = draw_list(&ctx, 10, d.st, vec![]);
        assert_eq!(d.active, Some(d.rows[4].0));
    }

    /// #111: a list of thousands (a playlist, #69) exposes a bounded window of rows around the
    /// view, each with its place among all of them, so a frame costs what a short list's does.
    #[test]
    fn a_long_list_exposes_a_window_of_rows_around_the_view() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let st = RowList {
            first: 5_000,
            ..RowList::default()
        };
        let d = draw_list(&ctx, 10_000, st, vec![]);
        let d = draw_list(&ctx, 10_000, d.st, vec![]);
        assert_eq!(d.rows.len(), A11Y_ROWS);
        let (lo, hi) = (d.rows[0].2, d.rows[A11Y_ROWS - 1].2);
        assert!(lo < 5_000 && hi >= 5_004, "{lo}..={hi}");
        assert!(d.rows.iter().all(|r| r.3 == 10_000));
        // Timing, for the record (cargo test --release -- --nocapture): AccessKit on vs off.
        let mut on = std::time::Duration::ZERO;
        let mut st = d.st;
        for _ in 0..20 {
            let d = draw_list(&ctx, 10_000, st, vec![]);
            on += d.took;
            st = d.st;
        }
        let off_ctx = egui::Context::default();
        let mut off = std::time::Duration::ZERO;
        for _ in 0..20 {
            let started = std::time::Instant::now();
            let mut out = off_ctx.run_ui(egui::RawInput::default(), |ui| {
                let rc = Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(200.0, 102.0));
                row_list(
                    ui,
                    "test-rows",
                    rc,
                    10_000,
                    20.0,
                    &mut st,
                    |_, _, i, _, look| {
                        look.name = format!("Row {i}");
                    },
                );
            });
            off += started.elapsed();
            out.textures_delta.clear();
        }
        println!(
            "10,000 rows, a frame: {:?} with a screen reader on, {:?} off",
            on / 20,
            off / 20
        );
    }

    #[test]
    fn a_control_greyed_with_the_keys_hands_them_on() {
        let ctx = egui::Context::default();
        let a = Rect::from_min_size(pos2(10.0, 10.0), egui::vec2(75.0, 23.0));
        let b = a.translate(egui::vec2(0.0, 30.0));
        let mut first_id = None;
        // Labels from variables: the catalog's extractor takes literal ones as texts to translate.
        let (one, two) = ("OK", "Cancel");
        let frame = |enabled: bool, first_id: &mut Option<egui::Id>| {
            let mut second = None;
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let kind = if enabled {
                    ButtonKind::Normal
                } else {
                    ButtonKind::Disabled
                };
                let r = button(ui, a, one, kind, false, None);
                if first_id.is_none() {
                    r.request_focus();
                }
                *first_id = Some(r.id);
                second = Some(button(ui, b, two, ButtonKind::Normal, false, None).id);
            });
            out.textures_delta.clear();
            second.unwrap()
        };
        frame(true, &mut first_id);
        frame(true, &mut first_id);
        assert!(ctx.memory(|m| m.has_focus(first_id.unwrap())));
        // Greyed: the next button has the keys (egui had kept them on the greyed one).
        let second = frame(false, &mut first_id);
        frame(false, &mut first_id);
        assert!(
            ctx.memory(|m| m.has_focus(second)),
            "{:?}",
            ctx.memory(|m| m.focused())
        );
    }

    #[test]
    /// egui's context locks itself for `data`, `memory`, `input` and their `_mut`s: asking it
    /// again inside one (`ctx.viewport_id()` to build a key) deadlocks the app at once. The
    /// key is worked out first; this keeps it so in every file of the app.
    fn no_context_call_inside_a_context_lock() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let opens = [
            ".data(|",
            ".data_mut(|",
            ".memory(|",
            ".memory_mut(|",
            ".input(|",
            ".input_mut(|",
            ".options(|",
            ".options_mut(|",
            ".fonts(|",
            ".fonts_mut(|",
        ];
        // What asks the context again: its own methods, and a Response's that read its memory
        // (`d.insert_temp(key, resp.has_focus())` froze every editable drop-down as it took the
        // focus: 0.2.2's Add URL).
        let inner = [
            "ctx()",
            ".viewport_id()",
            ".cumulative_pass_nr()",
            "_key(ctx",
            "_key(ui",
            "_key(&",
            ".has_focus()",
            ".gained_focus()",
            ".lost_focus()",
            ".request_focus()",
            ".surrender_focus()",
            "ui.data(",
            "ui.data_mut(",
            "ui.memory(",
            "ui.memory_mut(",
            "ui.input(",
            "ui.input_mut(",
            "keyboard_in_use(",
            "widget_id(",
        ];
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let mut src = std::fs::read_to_string(&path).unwrap();
            // Not this test's own patterns.
            if let Some(me) = src.find("fn no_context_call_inside_a_context_lock") {
                src.truncate(me);
            }
            for open in opens {
                let mut from = 0;
                while let Some(at) = src[from..].find(open) {
                    let start = from + at + open.len() - 2; // the "(" of the call
                    let mut depth = 0;
                    let mut end = start;
                    for (k, c) in src[start..].char_indices() {
                        match c {
                            '(' => depth += 1,
                            ')' => depth -= 1,
                            _ => {}
                        }
                        if depth == 0 {
                            end = start + k;
                            break;
                        }
                    }
                    let body = &src[start..end];
                    if inner.iter().any(|i| body.contains(i)) {
                        let line = src[..start].lines().count();
                        found.push(format!("{}:{line}", path.display()));
                    }
                    from = end.max(start + 1);
                }
            }
        }
        assert!(
            found.is_empty(),
            "context asked inside its own lock: {found:?}"
        );
    }

    #[test]
    fn no_let_in_an_if_binds_a_condition() {
        // `if a && let x = b && c` binds `b` alone and makes `c` a condition of the `if`: 0.2.3's
        // toolbar bound `on_arrow = dropdown && <pointer past the button>`, and only its arrows
        // ever clicked. Such a value is computed before the `if`.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            for (n, line) in src.lines().enumerate() {
                let code = line.trim_start();
                if code.starts_with("//") || code.contains("fn no_let_in_an_if") {
                    continue;
                }
                // `let <name> = <expr> &&…` / `||…` after an `if` or `&&` on the same line.
                for lead in ["if let ", "&& let "] {
                    if let Some(at) = code.find(lead) {
                        let rest = &code[at + lead.len()..];
                        if let Some(eq) = rest.find(" = ")
                            && rest[..eq].chars().all(|c| c.is_alphanumeric() || c == '_')
                            && (rest[eq..].contains(" && ") || rest[eq..].contains(" || "))
                        {
                            found.push(format!("{}:{}", path.display(), n + 1));
                        }
                    }
                }
            }
        }
        assert!(
            found.is_empty(),
            "a let in an if binds only up to its &&: {found:?}"
        );
    }

    #[test]
    fn button_labels_stay_centred_in_taller_buttons() {
        // The measured heights keep their measured baselines.
        assert_eq!(button_baseline(21.0), 13.0);
        assert_eq!(button_baseline(19.0), 13.0);
        assert_eq!(button_baseline(23.0), 14.0);
        // Taller: the label moves down by half the extra height.
        assert_eq!(button_baseline(25.0), 15.0);
        assert_eq!(button_baseline(27.0), 16.0);
        // Text boxes and read-only fields centre the same way.
        assert_eq!(baseline_in(100.0, 21.0), 113.0);
        assert_eq!(baseline_in(100.0, 23.0), 114.0);
        assert_eq!(baseline_in(100.0, 26.0), 116.0);
    }

    /// A label drawn beside a box on its row (a text box, a drop-down, a button: `r(o, x, y, w,
    /// h)` within a few lines of the label, the label's baseline inside the box's height) sits on
    /// the box's own text line ([`label_beside`]): Options' Add an account had its labels 9 px
    /// above their boxes' text, DNS: 2 px below, Download File Info's Category 3 px above.
    #[test]
    fn labels_beside_a_box_sit_on_its_text_line() {
        let num = r"(-?\d+(?:\.\d+)?)";
        let label = regex::Regex::new(&format!(
            r"\b(?:text|text_right|label_into|label|text_start|fit)\(\s*&?\w+,\s*(?:[\w.]+\s*\+\s*)?{num},\s*o\.y\s*\+\s*{num}"
        ))
        .unwrap();
        let boxed = regex::Regex::new(&format!(
            r"\br\(\s*o,\s*[^,()]+,\s*{num},\s*[^,()]+?(?:\([^()]*\))?[^,()]*?,\s*{num}\s*\)"
        ))
        .unwrap();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            let line_of = |at: usize| src[..at].matches('\n').count();
            // Boxes a screen reader reads a line of text from (spoken_line) are not drawn.
            let boxes: Vec<(usize, f32, f32)> = boxed
                .captures_iter(&src)
                .filter(|c| {
                    let before = &src[..c.get(0).unwrap().start()];
                    !before
                        .rsplit('\n')
                        .take(3)
                        .any(|l| l.contains("spoken_line("))
                })
                .map(|c| {
                    let at = line_of(c.get(0).unwrap().start());
                    (at, c[1].parse().unwrap(), c[2].parse().unwrap())
                })
                .filter(|&(_, _, h)| (14.0..=26.0).contains(&h))
                .collect();
            for c in label.captures_iter(&src) {
                let at = line_of(c.get(0).unwrap().start());
                let y: f32 = c[2].parse().unwrap();
                let near = boxes
                    .iter()
                    .filter(|b| b.0.abs_diff(at) <= 30 && b.1 <= y && y <= b.1 + b.2)
                    .min_by_key(|b| b.0.abs_diff(at));
                if let Some(&(_, top, h)) = near
                    && baseline_in(top, h) != y
                {
                    found.push(format!(
                        "{}:{} at {y}, its box's text at {}",
                        path.file_name().unwrap().to_string_lossy(),
                        at + 1,
                        baseline_in(top, h)
                    ));
                }
            }
        }
        assert!(found.is_empty(), "labels off their box's line: {found:?}");
    }

    #[test]
    fn lines_land_on_whole_pixels_at_any_scaling() {
        let r = Rect::from_min_max(pos2(10.0, 3.0), pos2(11.0, 4.0));
        assert_eq!(snap(1.0, r), r);
        // 125 %: a 1 pt line at x 10 → pixels 12.5..13.75: one whole pixel, on the grid.
        let s = snap(1.25, r);
        assert_eq!(
            ((s.min.x * 1.25).fract(), (s.max.x * 1.25).fract()),
            (0.0, 0.0)
        );
        assert!(s.width() * 1.25 >= 1.0);
    }

    #[test]
    fn a_paste_into_one_line_is_one_clean_line() {
        assert_eq!(single_line("https://x/a.zip\r\n"), "https://x/a.zip");
        assert_eq!(single_line("a\r\nb\tc\u{7}"), "a b c");
    }

    /// A text box ([`edit`]) driven by the pointer and the keys, pass after pass: what each pass
    /// copied (egui's output: the system clipboard is never touched).
    struct TextBoxRun {
        ctx: egui::Context,
        rc: Rect,
        value: String,
        id: Option<egui::Id>,
        t: f64,
        /// A multi-line box ([`multiline_light`]) instead.
        lines: bool,
        /// A dialog's access letter after the box (a button's "&Start"): Alt+it presses it; how
        /// many times it has.
        access: Option<(char, u32)>,
        /// Drawn on a right-to-left surface (the box's text starts at its right).
        rtl: bool,
        /// Where the last pass drew the box's text on screen (its left and right ends).
        text_span: Option<(f32, f32)>,
        /// Top y of the galley drawn by the last pass.
        text_y: Option<f32>,
    }

    impl TextBoxRun {
        fn new(value: &str) -> Self {
            Self::with(value, false)
        }

        fn with(value: &str, lines: bool) -> Self {
            let ctx = egui::Context::default();
            let mut defs = egui::FontDefinitions::default();
            install_fonts(&mut defs, None);
            ctx.set_fonts(defs);
            let mut run = Self {
                ctx,
                rc: Rect::from_min_size(
                    pos2(20.0, 20.0),
                    egui::vec2(400.0, if lines { 80.0 } else { 21.0 }),
                ),
                value: value.to_owned(),
                id: None,
                t: 0.0,
                lines,
                access: None,
                rtl: false,
                text_span: None,
                text_y: None,
            };
            run.pass(Vec::new());
            run
        }

        fn pass(&mut self, events: Vec<egui::Event>) -> Vec<String> {
            self.t += 0.05;
            let raw = egui::RawInput {
                time: Some(self.t),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(600.0, 400.0))),
                events,
                ..Default::default()
            };
            let (rc, value, id, lines) = (self.rc, &mut self.value, &mut self.id, self.lines);
            let access = &mut self.access;
            let rtl = self.rtl;
            let mut out = self.ctx.run_ui(raw, |ui| {
                let _s = Surface::enter_if(rtl, 0.0, 600.0);
                *id = Some(if lines {
                    multiline_light(ui, rc, value, "t1084", true).id
                } else {
                    edit(ui, rc, value, true, false).id
                });
                if let Some((letter, presses)) = access
                    && mnemonic_pressed(ui, *letter)
                {
                    *presses += 1;
                }
            });
            out.textures_delta.clear();
            let text_box = out.shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == self.value && !self.value.is_empty() => {
                    Some((
                        t.pos.x + t.galley.rect.left(),
                        t.pos.x + t.galley.rect.right(),
                        t.pos.y,
                    ))
                }
                _ => None,
            });
            self.text_span = text_box.map(|(l, r, _)| (l, r));
            self.text_y = text_box.map(|(_, _, y)| y);
            out.platform_output
                .commands
                .into_iter()
                .filter_map(|c| match c {
                    egui::OutputCommand::CopyText(t) => Some(t),
                    _ => None,
                })
                .collect()
        }

        /// Long enough after the last click that the next is not a double one.
        fn wait(&mut self) {
            self.t += 2.0;
            self.pass(Vec::new());
        }

        fn button(p: Pos2, button: egui::PointerButton, pressed: bool) -> egui::Event {
            egui::Event::PointerButton {
                pos: p,
                button,
                pressed,
                modifiers: Default::default(),
            }
        }

        /// A click of `button` at `p`: down in one pass, up in the next.
        fn click(&mut self, p: Pos2, button: egui::PointerButton) {
            self.wait();
            self.pass(vec![
                egui::Event::PointerMoved(p),
                Self::button(p, button, true),
            ]);
            self.pass(vec![Self::button(p, button, false)]);
            self.pass(Vec::new());
        }

        /// A drag with the left button from `a` to `b`.
        fn drag(&mut self, a: Pos2, b: Pos2) {
            use egui::PointerButton::Primary;
            self.wait();
            self.pass(vec![
                egui::Event::PointerMoved(a),
                Self::button(a, Primary, true),
            ]);
            for k in 1..=4 {
                self.pass(vec![egui::Event::PointerMoved(a.lerp(b, k as f32 / 4.0))]);
            }
            self.pass(vec![Self::button(b, Primary, false)]);
            self.pass(Vec::new());
        }

        /// The menu's item with the access key `key` (its underlined letter), as Windows' menus
        /// take it; what that copied.
        fn choose(&mut self, key: egui::Key) -> Vec<String> {
            let copied = self.pass(vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }]);
            self.pass(Vec::new());
            copied
        }

        /// A key as the system sends a typed one: the key, then the text it types (egui-winit
        /// sends both for a letter), with `modifiers` held.
        fn typed(&mut self, key: egui::Key, text: &str, modifiers: egui::Modifiers) {
            let mut events = vec![egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers,
            }];
            if !text.is_empty() {
                events.push(egui::Event::Text(text.to_owned()));
            }
            self.pass(events);
            self.pass(Vec::new());
        }

        /// The selection, in characters (lo, hi).
        fn selection(&self) -> (usize, usize) {
            let r = egui::TextEdit::load_state(&self.ctx, self.id.expect("drawn"))
                .and_then(|s| s.cursor.char_range())
                .expect("a caret");
            let (a, b) = (r.primary.index.0, r.secondary.index.0);
            (a.min(b), a.max(b))
        }
    }

    /// #1403: a one-line box whose text is longer than the box follows its caret, in a
    /// left-to-right interface and in a right-to-left one alike (there, its text aligned right,
    /// it never scrolled: End, typing at the end and a drag past the edge went on out of sight).
    /// A text that fits keeps to the box's start (the right, in a right-to-left interface).
    #[test]
    fn a_long_line_scrolls_to_its_caret_in_both_directions() {
        use egui::PointerButton::Primary;
        // A value typed in, not a text to translate.
        let text = "https://downloads.example.com/archive/2026/november/collections/a-very-long-folder-name/img*.jpg";
        let n = text.chars().count();
        for rtl in [false, true] {
            let mut b = TextBoxRun::new(text);
            b.rtl = rtl;
            b.pass(Vec::new());
            let rc = b.rc;
            let (left, right) = (rc.left() + 5.0, rc.right() - 5.0);
            let mid = baseline_in(rc.top(), rc.height()) - 4.0;
            // Unfocused, it shows its start; it runs past the box's end.
            let (l, r) = b.text_span.expect("drawn");
            assert_eq!(l, left, "rtl {rtl}");
            assert!(r > rc.right(), "rtl {rtl}");
            b.click(pos2(rc.center().x, mid), Primary);
            let clicked = b.selection();
            assert!(clicked.0 > 0 && clicked.0 < n, "rtl {rtl}: {clicked:?}");
            // End: the caret at the end, the text's end in sight at the box's end.
            b.typed(egui::Key::End, "", Default::default());
            assert_eq!(b.selection(), (n, n), "rtl {rtl}");
            let (l, r) = b.text_span.unwrap();
            assert!(
                l < rc.left() && (r - right).abs() < 1.0,
                "rtl {rtl}: {l} {r}"
            );
            // Typed at the end: added there, still in sight.
            b.typed(egui::Key::X, "X", Default::default());
            assert!(b.value.ends_with("jpgX"), "rtl {rtl}");
            assert!((b.text_span.unwrap().1 - right).abs() < 1.0, "rtl {rtl}");
            // A click at the box's end puts the caret where the text there is: the end.
            b.click(pos2(right - 1.0, mid), Primary);
            assert_eq!(b.selection(), (n + 1, n + 1), "rtl {rtl}");
            // Home: back to the start.
            b.typed(egui::Key::Home, "", Default::default());
            assert_eq!(b.selection(), (0, 0), "rtl {rtl}");
            assert_eq!(b.text_span.unwrap().0, left, "rtl {rtl}");
            // A drag past the box's end selects on, the text scrolling under it.
            b.drag(pos2(rc.center().x, mid), pos2(rc.right() + 60.0, mid));
            let (lo, hi) = b.selection();
            assert!(lo > 0 && hi > clicked.1, "rtl {rtl}: {lo} {hi}");
            assert!(b.text_span.unwrap().0 < left, "rtl {rtl}: scrolled");
        }
        // A short text keeps to the box's start: the left, or the right in a right-to-left one.
        for rtl in [false, true] {
            let mut b = TextBoxRun::new("https://example.com/a*.zip");
            b.rtl = rtl;
            b.pass(Vec::new());
            let (l, r) = b.text_span.unwrap();
            if rtl {
                assert!((r - (b.rc.right() - 5.0)).abs() < 1.0, "{l} {r}");
            } else {
                assert_eq!(l, b.rc.left() + 5.0);
            }
        }
    }

    /// #1084: a right-click on a text box's selection keeps it, and its menu's Copy copies it, as
    /// in Windows' boxes. Select all from the menu, a right-click anywhere in the box, Copy: the
    /// whole text (it copied nothing: the right-click had put the caret where it was).
    #[test]
    fn select_all_then_a_right_click_then_copy_copies_everything() {
        use egui::PointerButton::Secondary;
        let text = "https://example.com/files/archive.zip"; // a value typed in, not a text to translate
        let mut b = TextBoxRun::new(text);
        let rc = b.rc;
        let mid = baseline_in(rc.top(), rc.height()) - 4.0;
        // The menu, Select all.
        b.click(pos2(rc.left() + 60.0, mid), Secondary);
        assert!(b.choose(egui::Key::A).is_empty());
        assert_eq!(b.selection(), (0, text.chars().count()));
        // A right-click on the text, past its end, and on the box's edge around it.
        for at in [
            pos2(rc.left() + 60.0, mid),
            pos2(rc.right() - 20.0, mid),
            pos2(rc.left() + 120.0, rc.top() + 2.0),
        ] {
            b.click(at, Secondary);
            assert_eq!(b.selection(), (0, text.chars().count()), "at {at:?}");
            assert_eq!(b.choose(egui::Key::C), [text], "at {at:?}");
        }
        // Cut takes it all.
        b.click(pos2(rc.left() + 60.0, mid), Secondary);
        assert_eq!(b.choose(egui::Key::T), [text]);
        assert_eq!(b.value, "");
    }

    /// #1084: the same in a multi-line box (a list of sites).
    #[test]
    fn a_multi_line_box_keeps_its_selection_under_a_right_click() {
        use egui::PointerButton::Secondary;
        let text = "example.com
example.org"; // values typed in, not texts to translate
        let mut b = TextBoxRun::with(text, true);
        let at = b.rc.left_top() + egui::vec2(30.0, 8.0);
        b.click(at, Secondary);
        assert!(b.choose(egui::Key::A).is_empty());
        assert_eq!(b.selection(), (0, text.chars().count()));
        b.click(at, Secondary);
        assert_eq!(b.selection(), (0, text.chars().count()));
        assert_eq!(b.choose(egui::Key::C), [text]);
    }

    /// A read-only value (D2527) drawn in passes, as [`TextBoxRun`] draws a text box: a box
    /// ([`readonly_field`]) or a line of text ([`select_fit`]).
    struct ReadonlyRun {
        ctx: egui::Context,
        rc: Rect,
        value: String,
        /// A line of text instead of a box.
        label: bool,
        rtl: bool,
        ltr: bool,
        id: Option<egui::Id>,
        t: f64,
        /// The texts drawn by the last pass.
        texts: Vec<String>,
        /// A line shortened in its middle ([`select_fit_middle`]) instead of at its end.
        middle: bool,
        /// What the window under it still saw after it, in the last pass: Alt+O (an access
        /// key), Enter (the default button) and Escape (Cancel).
        left: [bool; 3],
    }

    impl ReadonlyRun {
        fn new(value: &str, width: f32, label: bool) -> Self {
            let ctx = egui::Context::default();
            let mut defs = egui::FontDefinitions::default();
            install_fonts(&mut defs, None);
            ctx.set_fonts(defs);
            let mut run = Self {
                ctx,
                rc: Rect::from_min_size(pos2(20.0, 20.0), egui::vec2(width, 23.0)),
                value: value.to_owned(),
                label,
                rtl: false,
                ltr: true,
                id: None,
                t: 0.0,
                texts: Vec::new(),
                middle: false,
                left: [false; 3],
            };
            run.pass(Vec::new());
            run
        }

        /// A line shortened in its middle (a path).
        fn middle(value: &str, width: f32) -> Self {
            let mut run = Self::new(value, width, true);
            run.middle = true;
            run.pass(Vec::new());
            run
        }

        /// One pass; what it copied.
        fn pass(&mut self, events: Vec<egui::Event>) -> Vec<String> {
            self.t += 0.05;
            let raw = egui::RawInput {
                time: Some(self.t),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(600.0, 400.0))),
                events,
                ..Default::default()
            };
            let (rc, value, label, rtl, ltr, middle) = (
                self.rc,
                self.value.clone(),
                self.label,
                self.rtl,
                self.ltr,
                self.middle,
            );
            let mut left = [false; 3];
            let mut out = self.ctx.run_ui(raw, |ui| {
                let _s = Surface::enter_if(rtl, 0.0, 600.0);
                if middle {
                    let base = baseline_in(rc.top(), rc.height());
                    select_fit_middle(ui, rc.left(), base, &value, TEXT(), rc.right(), "t2527");
                } else if label {
                    let base = baseline_in(rc.top(), rc.height());
                    select_fit(
                        ui,
                        rc.left(),
                        base,
                        &value,
                        TEXT(),
                        rc.right(),
                        ltr,
                        "t2527",
                    );
                } else {
                    readonly_field(ui, rc, &value, BG(), ltr, "t2527");
                }
                // The dialog's own keys, asked after its controls drew.
                left = [
                    mnemonic_pressed(ui, 'o'),
                    enter_pressed(ui),
                    escape_pressed(ui),
                ];
            });
            self.left = left;
            out.textures_delta.clear();
            self.texts = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                    _ => None,
                })
                .collect();
            let id = if label {
                widget_id_in(&self.ctx, ("select-line", "t2527"))
            } else {
                widget_id_in(&self.ctx, ("readonly", "t2527"))
            };
            self.id = Some(id);
            out.platform_output
                .commands
                .into_iter()
                .filter_map(|c| match c {
                    egui::OutputCommand::CopyText(t) => Some(t),
                    _ => None,
                })
                .collect()
        }

        fn wait(&mut self) {
            self.t += 2.0;
            self.pass(Vec::new());
        }

        fn mid(&self) -> f32 {
            baseline_in(self.rc.top(), self.rc.height()) - 4.0
        }

        fn click(&mut self, p: Pos2, button: egui::PointerButton) {
            self.wait();
            self.pass(vec![
                egui::Event::PointerMoved(p),
                TextBoxRun::button(p, button, true),
            ]);
            self.pass(vec![TextBoxRun::button(p, button, false)]);
            self.pass(Vec::new());
        }

        fn double_click(&mut self, p: Pos2) {
            use egui::PointerButton::Primary;
            self.wait();
            self.pass(vec![
                egui::Event::PointerMoved(p),
                TextBoxRun::button(p, Primary, true),
            ]);
            self.pass(vec![TextBoxRun::button(p, Primary, false)]);
            self.pass(vec![TextBoxRun::button(p, Primary, true)]);
            self.pass(vec![TextBoxRun::button(p, Primary, false)]);
            self.pass(Vec::new());
        }

        fn drag(&mut self, a: Pos2, b: Pos2) {
            use egui::PointerButton::Primary;
            self.wait();
            self.pass(vec![
                egui::Event::PointerMoved(a),
                TextBoxRun::button(a, Primary, true),
            ]);
            for k in 1..=4 {
                self.pass(vec![egui::Event::PointerMoved(a.lerp(b, k as f32 / 4.0))]);
            }
            self.pass(vec![TextBoxRun::button(b, Primary, false)]);
            self.pass(Vec::new());
        }

        fn key(&mut self, key: egui::Key, modifiers: egui::Modifiers) -> Vec<String> {
            let copied = self.pass(vec![egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers,
            }]);
            self.pass(Vec::new());
            copied
        }

        /// Ctrl+C, as egui-winit sends it; what it copied.
        fn copy(&mut self) -> Vec<String> {
            let copied = self.pass(vec![egui::Event::Copy]);
            self.pass(Vec::new());
            copied
        }

        fn selection(&self) -> (usize, usize) {
            let r = egui::TextEdit::load_state(&self.ctx, self.id.expect("drawn"))
                .and_then(|s| s.cursor.char_range())
                .expect("a caret");
            let (a, b) = (r.primary.index.0, r.secondary.index.0);
            (a.min(b), a.max(b))
        }

        fn focused(&self) -> bool {
            self.ctx.memory(|m| m.has_focus(self.id.expect("drawn")))
        }
    }

    /// The id [`widget_id`] gives `key` in the root viewport (the tests' only one).
    fn widget_id_in(ctx: &egui::Context, key: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
        let _ = ctx;
        egui::Id::unique((egui::ViewportId::ROOT, key))
    }

    /// D2527: a read-only box takes a caret and a selection, but nothing changes it: typing,
    /// Backspace, Delete, paste, cut and undo do nothing, and cut copies nothing.
    #[test]
    fn a_readonly_box_selects_but_takes_no_edits() {
        let text = "https://example.com/files/archive.zip"; // data, not a text to translate
        let n = text.chars().count();
        let mut b = ReadonlyRun::new(text, 400.0, false);
        let mid = b.mid();
        b.click(pos2(b.rc.left() + 40.0, mid), egui::PointerButton::Primary);
        assert!(b.focused());
        let (lo, hi) = b.selection();
        assert!(lo == hi && lo > 0 && lo < n, "a caret where clicked: {lo}");
        // Shift+arrows select from the caret.
        b.key(egui::Key::Home, Default::default());
        for _ in 0..8 {
            b.key(egui::Key::ArrowRight, egui::Modifiers::SHIFT);
        }
        assert_eq!(b.selection(), (0, 8));
        let before = b.selection();
        b.pass(vec![
            egui::Event::Key {
                key: egui::Key::X,
                physical_key: Some(egui::Key::X),
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            },
            egui::Event::Text("X".into()),
        ]);
        b.key(egui::Key::Backspace, Default::default());
        b.key(egui::Key::Delete, Default::default());
        b.key(egui::Key::Z, egui::Modifiers::COMMAND);
        assert!(b.pass(vec![egui::Event::Paste("typed".into())]).is_empty());
        assert!(
            b.pass(vec![egui::Event::Cut]).is_empty(),
            "cut copies nothing"
        );
        b.pass(Vec::new());
        assert_eq!(b.selection(), before, "nothing moved the selection");
        assert!(b.texts.iter().any(|t| t == text), "{:?}", b.texts);
        assert!(
            !b.texts
                .iter()
                .any(|t| t.contains("typed") || t.contains('X'))
        );
        // Ctrl+C copies the selection.
        assert_eq!(b.copy(), ["https://"]);
    }

    /// D2527: a value cut with "..." to fit copies whole: Ctrl+C with only a caret copies the
    /// whole value, and focused, the box shows all of it to select.
    #[test]
    fn a_cut_value_copies_whole() {
        let text =
            "https://downloads.example.com/archive/2026/november/a-very-long-folder-name/file.zip"; // data
        for label in [false, true] {
            let mut b = ReadonlyRun::new(text, 200.0, label);
            assert!(
                b.texts.iter().any(|t| t.ends_with("...")),
                "label {label}: shown cut: {:?}",
                b.texts
            );
            b.click(
                pos2(b.rc.left() + 30.0, b.mid()),
                egui::PointerButton::Primary,
            );
            assert!(b.focused(), "label {label}");
            assert_eq!(b.copy(), [text], "label {label}: a caret copies all");
            // Focused: the whole value is drawn (scrolled to the caret), not the cut one.
            assert!(
                b.texts.iter().any(|t| t == text),
                "label {label}: {:?}",
                b.texts
            );
            // End, then Shift+Home: all of it, past what showed.
            b.key(egui::Key::End, Default::default());
            b.key(egui::Key::Home, egui::Modifiers::SHIFT);
            assert_eq!(b.selection(), (0, text.chars().count()), "label {label}");
            assert_eq!(b.copy(), [text], "label {label}");
        }
    }

    /// D2527: a double-click selects the whole value (egui's selected one word: "example").
    #[test]
    fn a_double_click_selects_the_whole_value() {
        let text = "https://example.com/files/archive.zip"; // data
        for label in [false, true] {
            let mut b = ReadonlyRun::new(text, 400.0, label);
            b.double_click(pos2(b.rc.left() + 70.0, b.mid()));
            assert_eq!(b.selection(), (0, text.chars().count()), "label {label}");
            assert_eq!(b.copy(), [text], "label {label}");
            // A drag selects part of it.
            // From before its first letter (the box's text starts 5 px in).
            let from = b.rc.left() + if label { 1.0 } else { 6.0 };
            b.drag(pos2(from, b.mid()), pos2(b.rc.left() + 60.0, b.mid()));
            let (lo, hi) = b.selection();
            assert!(lo == 0 && hi > 3 && hi < 20, "label {label}: {lo} {hi}");
            let part: String = text.chars().take(hi).collect();
            assert_eq!(b.copy(), [part], "label {label}");
        }
    }

    /// D2527: the right-click menu has Copy and Select all; Copy copies the selection, or the
    /// whole value; Select all selects it.
    #[test]
    fn the_readonly_menu_copies_and_selects_all() {
        use egui::PointerButton::Secondary;
        let labels: Vec<&str> = readonly_entries(true)
            .iter()
            .filter_map(|e| match e {
                crate::chrome::MenuEntry::Item(l, ..) => Some(*l),
                _ => None,
            })
            .collect();
        assert_eq!(labels, ["&Copy", "Select &all"]);
        let text = "https://example.com/files/archive.zip"; // data
        for label in [false, true] {
            let mut b = ReadonlyRun::new(text, 400.0, label);
            let at = pos2(b.rc.left() + 60.0, b.mid());
            // Unfocused: Copy copies all of it.
            b.click(at, Secondary);
            assert_eq!(
                b.key(egui::Key::C, Default::default()),
                [text],
                "label {label}"
            );
            b.click(at, Secondary);
            assert!(b.key(egui::Key::A, Default::default()).is_empty());
            assert_eq!(b.selection(), (0, text.chars().count()), "label {label}");
            // A part selected keeps under the right-click; Copy copies it.
            b.key(egui::Key::Home, Default::default());
            for _ in 0..5 {
                b.key(egui::Key::ArrowRight, egui::Modifiers::SHIFT);
            }
            b.click(pos2(b.rc.left() + 12.0, b.mid()), Secondary);
            assert_eq!(b.selection(), (0, 5), "label {label}");
            assert_eq!(
                b.key(egui::Key::C, Default::default()),
                ["https"],
                "label {label}"
            );
        }
    }

    /// Where a box drew `value`'s extension dot and its Arabic letters, on screen: the dot's x,
    /// and the leftmost and rightmost x of the letters. `name`: [`name_edit`], else [`edit`].
    fn dot_and_letters(value: &str, rtl: bool, name: bool) -> (f32, f32, f32) {
        let ctx = egui::Context::default();
        let mut defs = egui::FontDefinitions::default();
        install_fonts(&mut defs, None);
        ctx.set_fonts(defs);
        let rc = Rect::from_min_size(pos2(20.0, 20.0), egui::vec2(400.0, 21.0));
        let mut value = value.to_owned();
        let mut out = None;
        for _ in 0..2 {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(600.0, 400.0))),
                ..Default::default()
            };
            let mut pass = ctx.run_ui(raw, |ui| {
                let _s = Surface::enter_if(rtl, 0.0, 600.0);
                if name {
                    name_edit(ui, rc, &mut value, true);
                } else {
                    edit(ui, rc, &mut value, true, false);
                }
            });
            pass.textures_delta.clear();
            out = Some(pass);
        }
        let out = out.unwrap();
        let galley = out
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == value => Some((t.pos, t.galley.clone())),
                _ => None,
            })
            .expect("the box drew its text");
        let (pos, galley) = galley;
        let glyphs: Vec<_> = galley.rows.iter().flat_map(|r| r.glyphs.iter()).collect();
        let x = |g: &&egui::epaint::text::Glyph| pos.x + g.pos.x;
        let dot = glyphs
            .iter()
            .find(|g| g.chr == '.')
            .map(x)
            .unwrap_or_else(|| {
                panic!(
                    "no dot among {:?}",
                    glyphs.iter().map(|g| g.chr).collect::<String>()
                )
            });
        let letters: Vec<f32> = glyphs
            .iter()
            .filter(|g| ('\u{600}'..='\u{6FF}').contains(&g.chr))
            .map(x)
            .collect();
        let (lo, hi) = letters
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(*v), hi.max(*v))
            });
        (dot, lo, hi)
    }

    /// #2685: an Arabic file name in Download video's File name box. In a left-to-right window
    /// its extension comes after it, on its right (egui's own layout, right to left from its
    /// first letter, put `mp4.` ahead of it at the box's left); in a right-to-left window it
    /// reads right to left as before, its extension after it on its left.
    #[test]
    fn a_file_names_extension_follows_it_as_the_window_reads() {
        let name = "\u{633}\u{648}\u{631}\u{629} \u{627}\u{644}\u{646}\u{645}\u{644} (1).mp4"; // data
        // What egui's own layout did (main): the dot left of every letter.
        let (dot, lo, hi) = dot_and_letters(name, false, false);
        assert!(dot < lo, "egui's layout: dot at {dot}, letters {lo}..{hi}");
        // A left-to-right window: the dot right of every letter.
        let (dot, lo, hi) = dot_and_letters(name, false, true);
        assert!(dot > hi, "left to right: dot at {dot}, letters {lo}..{hi}");
        // A right-to-left window: the dot left of every letter, the name reading from the right.
        let (dot, lo, hi) = dot_and_letters(name, true, true);
        assert!(dot < lo, "right to left: dot at {dot}, letters {lo}..{hi}");
        // A Latin name reads left to right in both.
        use egui::epaint::text::TextDirection::{LeftToRight, RightToLeft};
        for rtl in [false, true] {
            let _s = Surface::enter_if(rtl, 0.0, 600.0);
            assert_eq!(name_direction("video (1).mp4"), LeftToRight, "rtl {rtl}");
            let arabic = if rtl { RightToLeft } else { LeftToRight };
            assert_eq!(name_direction(name), arabic, "rtl {rtl}");
        }
    }

    /// D2527: in a right-to-left interface, a value mixing Latin and Arabic selects and copies
    /// by its own characters: the whole of it, and the part the arrows select.
    #[test]
    fn a_mixed_value_selects_in_a_right_to_left_interface() {
        let text = "https://example.com/\u{645}\u{644}\u{641}.zip"; // data
        for (label, ltr) in [(false, true), (true, false), (true, true)] {
            let mut b = ReadonlyRun::new(text, 400.0, label);
            b.rtl = true;
            b.ltr = ltr;
            b.pass(Vec::new());
            b.double_click(pos2(b.rc.center().x + 100.0, b.mid()));
            assert_eq!(b.selection(), (0, text.chars().count()), "{label} {ltr}");
            assert_eq!(b.copy(), [text]);
            // Shift and the arrow that reads on from its start (which, by the paragraph's
            // direction): a part selected, and copied as selected.
            b.key(egui::Key::Home, Default::default());
            for _ in 0..22 {
                b.key(egui::Key::ArrowRight, egui::Modifiers::SHIFT);
            }
            if b.selection().0 == b.selection().1 {
                for _ in 0..22 {
                    b.key(egui::Key::ArrowLeft, egui::Modifiers::SHIFT);
                }
            }
            let (lo, hi) = b.selection();
            assert!(hi > lo, "{label} {ltr}: {lo} {hi}");
            let chars: Vec<char> = text.chars().collect();
            let part: String = chars[lo..hi].iter().collect();
            assert_eq!(b.copy(), [part], "{label} {ltr}");
        }
    }

    /// D2527 review: Copy takes off only the isolates MDM wraps a value in; a value that holds a
    /// right-to-left override (or a mark of its own) is copied byte for byte. (One the value
    /// leaves open gets its closing PDF from the isolate around it, [`crate::i18n::ltr`], so it
    /// can't spill over the text after it: a value shown as it is keeps even that.)
    #[test]
    fn copy_keeps_a_values_own_direction_marks() {
        let balanced = "invoice\u{202E}fdp\u{202C}.exe \u{200E}x\u{200F}"; // data
        assert_eq!(without_isolates(&crate::i18n::ltr(balanced)), balanced);
        assert_eq!(without_isolates(&crate::i18n::isolate(balanced)), balanced);
        assert_eq!(without_isolates("\u{2067}a\u{2069}"), "a");
        let open = "invoice\u{202E}fdp.exe"; // data
        for label in [false, true] {
            for (shown, copied) in [(crate::i18n::ltr(balanced), balanced), (open.into(), open)] {
                let mut b = ReadonlyRun::new(&shown, 400.0, label);
                b.double_click(pos2(b.rc.left() + 30.0, b.mid()));
                assert_eq!(b.copy(), [copied], "label {label}");
            }
        }
    }

    /// D2527 review: a focused read-only value takes no key the window answers: Alt+letter (an
    /// access key, with the text X11 types along with it), Enter and Escape reach the dialog.
    #[test]
    fn a_focused_value_leaves_the_dialogs_keys() {
        let text = "https://example.com/files/archive.zip"; // data
        for label in [false, true] {
            let mut b = ReadonlyRun::new(text, 400.0, label);
            b.click(
                pos2(b.rc.left() + 40.0, b.mid()),
                egui::PointerButton::Primary,
            );
            assert!(b.focused(), "label {label}");
            let key = |key, modifiers| egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers,
            };
            b.pass(vec![
                key(egui::Key::O, egui::Modifiers::ALT),
                egui::Event::Text("o".into()),
            ]);
            assert_eq!(
                b.left[0],
                !cfg!(target_os = "macos"),
                "label {label}: Alt+O is the dialog's"
            );
            assert!(b.focused(), "label {label}");
            b.pass(vec![key(egui::Key::Enter, egui::Modifiers::NONE)]);
            assert!(b.left[1], "label {label}: Enter is the default button's");
            assert!(b.focused(), "label {label}");
            b.pass(vec![key(egui::Key::Escape, egui::Modifiers::NONE)]);
            assert!(b.left[2], "label {label}: Escape is Cancel's");
            // Nothing changed it, or moved its caret off the value.
            assert!(b.texts.iter().any(|t| t == text), "label {label}");
        }
    }

    /// D2527 review: a press on a path shown cut in its middle selects all of it (the box under
    /// it holds the whole path, whose characters there aren't the ones in sight).
    #[test]
    fn a_press_on_a_path_cut_in_its_middle_selects_it_all() {
        let path = "C:\\Test\\a-very-long-folder-name\\another-long-folder\\video-file.mp4"; // data
        let mut b = ReadonlyRun::middle(path, 200.0);
        assert!(
            b.texts
                .iter()
                .any(|t| t.contains("...") && t.ends_with(".mp4")),
            "cut in its middle: {:?}",
            b.texts
        );
        b.click(
            pos2(b.rc.right() - 20.0, b.mid()),
            egui::PointerButton::Primary,
        );
        assert!(b.focused());
        assert_eq!(b.selection(), (0, path.chars().count()));
        assert_eq!(b.copy(), [path]);
        // Focused, it shows whole: a press places the caret again.
        b.click(
            pos2(b.rc.left() + 30.0, b.mid()),
            egui::PointerButton::Primary,
        );
        let (lo, hi) = b.selection();
        assert!(lo == hi && lo > 0, "a caret: {lo} {hi}");
    }

    /// D2527 review: a selectable line is a read-only text box named by the caption on its row
    /// ("Type:"), never by the line over it; a name given is said; no second node says it again.
    #[test]
    fn a_selectable_line_is_named_by_its_row() {
        use egui::accesskit::Role;
        let ctx = egui::Context::default();
        let mut defs = egui::FontDefinitions::default();
        install_fonts(&mut defs, None);
        ctx.set_fonts(defs);
        ctx.enable_accesskit();
        let mut nodes = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(500.0, 400.0))),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let p = ui.painter().clone();
                text(&p, 10.0, 30.0, "Type:", TEXT());
                select_fit(ui, 80.0, 30.0, "ZIP archive", TEXT(), 400.0, false, "a");
                // A sentence over a line, no caption on its row.
                text(&p, 10.0, 60.0, "The download ended.", TEXT());
                select_fit(
                    ui,
                    10.0,
                    76.0,
                    "Result: complete",
                    TEXT(),
                    400.0,
                    false,
                    "b",
                );
                select_fit_named(
                    ui,
                    10.0,
                    100.0,
                    "https://example.com/a.zip",
                    TEXT(),
                    400.0,
                    true,
                    Some("Address"),
                    "c",
                );
            });
            out.textures_delta.clear();
            let u = out
                .platform_output
                .accesskit_update
                .expect("AccessKit is on");
            nodes = u
                .nodes
                .into_iter()
                .filter(|(_, n)| n.role() == Role::TextInput)
                .map(|(_, n)| (n.label().map(str::to_owned), n.value().map(str::to_owned)))
                .collect();
            // The update's node order isn't the drawing order (it differs between 32 and 64-bit
            // builds): compare the lines, not their order.
            nodes.sort();
        }
        assert_eq!(
            nodes,
            [
                (None, Some("Result: complete".into())),
                (
                    Some("Address".into()),
                    Some("https://example.com/a.zip".into())
                ),
                (Some("Type".into()), Some("ZIP archive".into())),
            ]
        );
    }

    /// #2423: navigating down and back up with the Up/Down Arrow keys scrolls the multi-line
    /// box to keep the caret in view instead of leaving the scroll offset pinned.
    #[test]
    fn a_multi_line_box_follows_arrow_keys_up_and_down() {
        use egui::PointerButton::Primary;
        let text = (0..12)
            .map(|i| format!("EXT{i:02}"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut b = TextBoxRun::with(&text, true);
        b.rc = Rect::from_min_size(pos2(20.0, 20.0), egui::vec2(380.0, 59.0));
        b.pass(Vec::new());
        let top_y = b.text_y.expect("drawn text top");
        let at = b.rc.left_top() + egui::vec2(10.0, 8.0);
        b.click(at, Primary);
        for _ in 0..11 {
            b.typed(egui::Key::ArrowDown, "", Default::default());
        }
        let scrolled_y = b.text_y.expect("drawn text after ArrowDown");
        assert!(
            scrolled_y < top_y - 20.0,
            "ArrowDown did not scroll down: top_y={top_y}, scrolled_y={scrolled_y}"
        );
        for _ in 0..11 {
            b.typed(egui::Key::ArrowUp, "", Default::default());
        }
        let back_y = b.text_y.expect("drawn text after ArrowUp");
        assert!(
            (back_y - top_y).abs() < 1.0,
            "ArrowUp did not scroll back up: top_y={top_y}, scrolled_y={scrolled_y}, back_y={back_y}"
        );
        // Also the exact report sequence: scroll to the bottom, click the last line, press Up
        // Arrow repeatedly back to the first line.
        b.pass(vec![
            egui::Event::PointerMoved(b.rc.center()),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, -20.0),
                modifiers: Default::default(),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            },
        ]);
        b.pass(Vec::new());
        let wheel_bottom_y = b.text_y.expect("drawn text after wheel");
        assert!(
            wheel_bottom_y < top_y - 20.0,
            "wheel did not scroll down: top_y={top_y}, wheel_bottom_y={wheel_bottom_y}"
        );
        b.click(pos2(b.rc.left() + 60.0, b.rc.bottom() - 8.0), Primary);
        assert!(
            b.selection().0 > 50,
            "click at bottom did not place caret near end: {:?}",
            b.selection()
        );
        for _ in 0..11 {
            b.typed(egui::Key::ArrowUp, "", Default::default());
        }
        assert_eq!(
            b.selection(),
            (5, 5),
            "11 ArrowUps from bottom line end should reach end of first line"
        );
        b.typed(egui::Key::ArrowUp, "", Default::default());
        assert_eq!(
            b.selection(),
            (0, 0),
            "caret did not reach start after ArrowUp"
        );
        let wheel_back_y = b
            .text_y
            .expect("drawn text after ArrowUp from bottom click");
        assert!(
            (wheel_back_y - top_y).abs() < 1.0,
            "ArrowUp from bottom did not scroll back up: top_y={top_y}, wheel_bottom_y={wheel_bottom_y}, wheel_back_y={wheel_back_y}"
        );
    }

    /// An open menu takes the keys whole: its item's letter, pressed as the system sends it (the
    /// key, then the text it types), runs the item and types nothing in the box under the menu,
    /// as in Windows' boxes (the "p" of Paste was typed in the box too). The arrows move in the
    /// menu, not the box's caret.
    #[test]
    fn a_menu_letter_runs_its_item_and_types_nothing() {
        use egui::PointerButton::{Primary, Secondary};
        let text = "https://example.com/files/archive.zip"; // a value typed in, not a text to translate
        let n = text.chars().count();
        let mut b = TextBoxRun::new(text);
        let rc = b.rc;
        let at = pos2(rc.left() + 60.0, baseline_in(rc.top(), rc.height()) - 4.0);
        b.click(at, Primary);
        // The menu, the arrows, Escape: the box as it was, its caret where it was.
        b.click(at, Secondary);
        let caret = b.selection();
        assert!(caret.0 > 0 && caret.0 < n, "{caret:?}");
        for key in [
            egui::Key::ArrowDown,
            egui::Key::ArrowLeft,
            egui::Key::Escape,
        ] {
            b.typed(key, "", Default::default());
        }
        assert_eq!(b.value, text);
        assert_eq!(b.selection(), caret, "the arrows were the menu's");
        // The menu, "a" for Select all: all of it selected, no "a" typed.
        b.click(at, Secondary);
        b.typed(egui::Key::A, "a", Default::default());
        assert_eq!(b.value, text, "nothing typed");
        assert_eq!(b.selection(), (0, n));
        // Once it is closed, typing types again.
        b.typed(egui::Key::X, "x", Default::default());
        assert_eq!(b.value, "x");
    }

    /// An item's letter in another script (Arabic's "&لصق", Russian's "&Вставить") is the text
    /// its key types; egui names the key by the Latin letter in its place (egui-winit's
    /// fallback), which no item has.
    #[test]
    fn a_menu_letter_of_another_script_runs_its_item() {
        use crate::chrome::{MenuEntry, PopupResult};
        // Labels through names, so tools/i18n/extract.py doesn't take them for texts to translate.
        let [first, second] = ["\u{644}\u{635}&\u{642}", "&\u{644}\u{635}\u{642}"];
        let entries: Vec<MenuEntry<u8>> = vec![
            MenuEntry::Item(first, 0, true, false),
            MenuEntry::Item(second, 1, true, false),
        ];
        let ctx = egui::Context::default();
        let mut t = 0.0;
        let mut pass = |events: Vec<egui::Event>| {
            t += 0.05;
            let raw = egui::RawInput {
                time: Some(t),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(600.0, 400.0))),
                events,
                ..Default::default()
            };
            let mut chosen = None;
            let mut out = ctx.run_ui(raw, |ui| {
                if let PopupResult::Chosen(c) = crate::chrome::popup(
                    ui.ctx(),
                    crate::chrome::MenuKind::Context,
                    "t-script",
                    pos2(100.0, 100.0),
                    &entries,
                    &|_| None,
                ) {
                    chosen = Some(c);
                }
            });
            out.textures_delta.clear();
            chosen
        };
        assert_eq!(pass(Vec::new()), None);
        assert_eq!(pass(Vec::new()), None);
        // On an Arabic keyboard "ل" (U+0644) is on G's key.
        let chosen = pass(vec![
            egui::Event::Key {
                key: egui::Key::G,
                physical_key: Some(egui::Key::G),
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            },
            egui::Event::Text("\u{644}".into()),
        ]);
        assert_eq!(chosen, Some(1));
    }

    /// Alt+letter is a dialog's access key, never typing (Windows' and Linux's boxes type nothing
    /// with Alt held): the focused box keeps its text, the button is pressed once.
    #[test]
    fn alt_and_a_letter_presses_the_button_and_types_nothing() {
        use egui::PointerButton::Primary;
        let text = "archive.zip"; // a value typed in, not a text to translate
        let mut b = TextBoxRun::new(text);
        b.access = Some(('s', 0));
        let rc = b.rc;
        b.click(
            pos2(rc.left() + 30.0, baseline_in(rc.top(), rc.height()) - 4.0),
            Primary,
        );
        b.typed(egui::Key::S, "s", egui::Modifiers::ALT);
        // macOS: Option+letter types a letter (Option+S is "ß"), which its boxes take, and
        // presses nothing (no access keys there).
        #[cfg(not(target_os = "macos"))]
        {
            assert_eq!(b.access, Some(('s', 1)));
            assert_eq!(b.value, text, "nothing typed");
        }
        #[cfg(target_os = "macos")]
        assert_eq!(b.access, Some(('s', 0)));
    }

    /// A dialog's "&Close" button ([`button_light`]) drawn pass after pass, one pass per entry
    /// of `passes` after a first empty one: whether it was clicked in any of them, and whether
    /// the keyboard cues (the underlined letters) were turned on.
    fn close_by_keys(kind: ButtonKind, passes: Vec<Vec<egui::Event>>) -> (bool, bool) {
        button_by_keys("&Close", kind, passes)
    }

    /// [`close_by_keys`] for a button labelled `label`.
    fn button_by_keys(
        label: &str,
        kind: ButtonKind,
        passes: Vec<Vec<egui::Event>>,
    ) -> (bool, bool) {
        let ctx = egui::Context::default();
        let mut defs = egui::FontDefinitions::default();
        install_fonts(&mut defs, None);
        ctx.set_fonts(defs);
        let rc = Rect::from_min_size(pos2(20.0, 20.0), egui::vec2(73.0, 21.0));
        let mut clicked = false;
        let mut t = 0.0;
        for events in std::iter::once(Vec::new()).chain(passes) {
            t += 0.05;
            let raw = egui::RawInput {
                time: Some(t),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(200.0, 100.0))),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                clicked |= button_light(ui, rc, label, kind, false).clicked();
            });
            out.textures_delta.clear();
        }
        (clicked, crate::chrome::cues_shown(&ctx))
    }

    fn key(key: egui::Key, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers,
        }
    }

    /// Alt+C presses "&Close" and underlines the access letters; C alone, Ctrl+Alt+C (AltGr,
    /// which types) and Alt+C on a disabled button press nothing. Alt+C presses nothing on macOS,
    /// where Option types letters. Main pressed nothing anywhere: the button's response was
    /// flagged as a pointer's click, which egui reads only with a pointer click in that pass.
    #[test]
    fn alt_and_an_access_letter_press_the_button() {
        use egui::{Key, Modifiers};
        let (alt, none) = (Modifiers::ALT, Modifiers::NONE);
        let ctrl_alt = Modifiers {
            ctrl: true,
            command: !cfg!(target_os = "macos"),
            ..Modifiers::ALT
        };
        // As X11 sends them (GNOME on Xorg, logged): Alt's key and the modifiers in one pass,
        // C with Alt held, its text and every release in the next.
        let x11 = vec![
            vec![
                key(Key::AltLeft, true, none),
                egui::Event::ModifiersChanged(alt),
            ],
            vec![
                key(Key::C, true, alt),
                egui::Event::Text("c".into()),
                key(Key::AltLeft, false, alt),
                egui::Event::ModifiersChanged(none),
                key(Key::C, false, none),
            ],
        ];
        // All in one pass (a screen reader passes keys on with their release, #328).
        let one_pass = vec![vec![
            egui::Event::ModifiersChanged(alt),
            key(Key::C, true, alt),
            egui::Event::Text("c".into()),
            key(Key::C, false, alt),
            egui::Event::ModifiersChanged(none),
        ]];
        let plain = vec![vec![
            key(Key::C, true, none),
            egui::Event::Text("c".into()),
            key(Key::C, false, none),
        ]];
        let altgr = vec![vec![
            egui::Event::ModifiersChanged(ctrl_alt),
            key(Key::C, true, ctrl_alt),
            egui::Event::Text("c".into()),
        ]];
        let alt_alone = vec![vec![
            key(Key::AltLeft, true, none),
            egui::Event::ModifiersChanged(alt),
            key(Key::AltLeft, false, alt),
            egui::Event::ModifiersChanged(none),
        ]];
        let mac = cfg!(target_os = "macos");
        assert_eq!(close_by_keys(ButtonKind::Normal, x11), (!mac, !mac), "X11");
        assert_eq!(
            close_by_keys(ButtonKind::Normal, one_pass.clone()),
            (!mac, !mac),
            "one pass"
        );
        assert_eq!(
            close_by_keys(ButtonKind::Normal, plain),
            (false, false),
            "C"
        );
        assert_eq!(
            close_by_keys(ButtonKind::Normal, altgr),
            (false, false),
            "AltGr"
        );
        assert_eq!(
            close_by_keys(ButtonKind::Disabled, one_pass),
            (false, !mac),
            "disabled"
        );
        assert_eq!(
            close_by_keys(ButtonKind::Normal, alt_alone),
            (false, !mac),
            "Alt alone"
        );
    }

    /// An access letter of another script, typed with Alt held as X11 sends it (on an Arabic
    /// layout "ل" is on G's key): Alt is let go in the same pass, so the pass's own modifiers no
    /// longer hold it and only the key that typed the letter says it was held. Main pressed
    /// nothing.
    #[test]
    fn alt_and_an_access_letter_of_another_script_press_the_button() {
        use egui::{Key, Modifiers};
        let (alt, none) = (Modifiers::ALT, Modifiers::NONE);
        let x11 = vec![
            vec![
                key(Key::AltLeft, true, none),
                egui::Event::ModifiersChanged(alt),
            ],
            vec![
                key(Key::G, true, alt),
                egui::Event::Text("\u{644}".into()),
                key(Key::AltLeft, false, alt),
                egui::Event::ModifiersChanged(none),
                key(Key::G, false, none),
            ],
        ];
        let typed = vec![vec![
            key(Key::G, true, none),
            egui::Event::Text("\u{644}".into()),
        ]];
        // "&لصق" (Paste): ل is its access letter.
        let label = "&\u{644}\u{635}\u{642}";
        let mac = cfg!(target_os = "macos");
        assert_eq!(button_by_keys(label, ButtonKind::Normal, x11).0, !mac);
        assert!(
            !button_by_keys(label, ButtonKind::Normal, typed).0,
            "no Alt"
        );
    }

    /// #1084: text selected by dragging stays selected under a right-click on it, and Copy copies
    /// it; a right-click away from it only moves the caret there (Copy greyed); a drag with the
    /// right button selects nothing.
    #[test]
    fn a_dragged_selection_then_a_right_click_then_copy_copies_it() {
        use egui::PointerButton::Secondary;
        let text = "https://example.com/files/archive.zip"; // a value typed in, not a text to translate
        let n = text.chars().count();
        let mut b = TextBoxRun::new(text);
        let rc = b.rc;
        let mid = baseline_in(rc.top(), rc.height()) - 4.0;
        b.drag(pos2(rc.left() + 30.0, mid), pos2(rc.left() + 120.0, mid));
        let (lo, hi) = b.selection();
        assert!(0 < lo && lo < hi && hi < n, "{lo}..{hi} of {n}");
        let chosen: String = text.chars().skip(lo).take(hi - lo).collect();
        b.click(pos2(rc.left() + 75.0, mid), Secondary);
        assert_eq!(b.selection(), (lo, hi));
        assert_eq!(b.choose(egui::Key::C), [chosen.as_str()]);
        assert_eq!(b.selection(), (lo, hi));
        // Away from it, past the text's end: the caret there, nothing selected, Copy greyed.
        b.click(pos2(rc.right() - 20.0, mid), Secondary);
        assert_eq!(b.selection(), (n, n));
        assert!(b.choose(egui::Key::C).is_empty());
        b.choose(egui::Key::Escape);
        // A drag with the right button selects nothing.
        b.wait();
        b.pass(vec![
            egui::Event::PointerMoved(pos2(rc.left() + 8.0, mid)),
            TextBoxRun::button(pos2(rc.left() + 8.0, mid), Secondary, true),
        ]);
        let (from, to) = b.selection();
        assert_eq!(from, to, "a right press off the selection: a caret");
        for x in [40.0, 90.0, 150.0] {
            b.pass(vec![egui::Event::PointerMoved(pos2(rc.left() + x, mid))]);
            assert_eq!(b.selection(), (from, to), "right-dragged to {x}");
        }
        b.pass(vec![TextBoxRun::button(
            pos2(rc.left() + 150.0, mid),
            Secondary,
            false,
        )]);
        assert_eq!(b.selection(), (from, to));
    }

    #[test]
    fn a_pressed_button_looks_pressed_in_both_themes() {
        // Issue #7: pressed was #f5f5f5 against hot #f6f6f6, the same to the eye.
        for theme in crate::palette::builtins() {
            for c in [&theme.light, &theme.dark] {
                button_states_differ(c, theme.controls.button);
            }
        }
    }

    fn button_states_differ(c: &crate::palette::Palette, look: crate::palette::ButtonLook) {
        let button_colors = |kind, state, c| button_colors_in(kind, state, c, look);
        {
            for kind in [ButtonKind::Normal, ButtonKind::Default] {
                let rest = button_colors(kind, State::Normal, c);
                let hot = button_colors(kind, State::Hot, c);
                let pressed = button_colors(kind, State::Pressed, c);
                // KDE: the edge takes the accent under the pointer, the face pressed; the label
                // stays.
                if look == crate::palette::ButtonLook::Breeze {
                    assert_ne!(hot.border, rest.border, "hot takes the accent's edge");
                    assert_ne!(pressed.fill, rest.fill, "pressed tints the face");
                    assert_eq!(pressed.bottom, pressed.border, "one edge all round");
                    continue;
                }
                // The era themes: pressed deepens the face; under the pointer the face lightens
                // (Windows 7, Mac OS X) or Windows XP's glow shows inside the edge.
                use crate::palette::ButtonLook as B;
                if matches!(look, B::Luna | B::Aero | B::Aqua) {
                    assert_ne!(pressed.fill, rest.fill, "pressed deepens the face");
                    if look == B::Luna {
                        assert!(c.button_glow.a() > 0, "XP glows under the pointer");
                    } else {
                        assert_ne!(hot.fill, rest.fill, "hot differs from rest");
                    }
                    continue;
                }
                assert_ne!(pressed.text, rest.text, "pressed dims the label");
                assert_eq!(
                    pressed.bottom, pressed.border,
                    "pressed flattens the bottom edge"
                );
                // A flat style (Windows 8) has no darker bottom edge; pressed is then told by
                // its face.
                if c.button_bottom != c.button_border {
                    assert_ne!(
                        rest.bottom, rest.border,
                        "at rest the bottom edge is darker"
                    );
                } else {
                    assert_ne!(
                        pressed.fill, rest.fill,
                        "a flat button's pressed face differs"
                    );
                }
                assert_ne!(hot.fill, rest.fill, "hot differs from rest");
            }
            let disabled = button_colors(ButtonKind::Disabled, State::Disabled, c);
            let enabled = button_colors(ButtonKind::Normal, State::Normal, c);
            let gap = |a: Color32, b: Color32| (a.r() as i32 - b.r() as i32).abs();
            assert!(
                gap(disabled.text, enabled.text) >= 0x50,
                "disabled text is clearly dimmer"
            );
        }
    }

    #[test]
    fn control_states_open_and_tint() {
        assert_eq!(State::Hot.open_if(true), State::Open);
        assert_eq!(State::Normal.open_if(true), State::Open);
        assert_eq!(State::Pressed.open_if(true), State::Pressed);
        assert_eq!(State::Disabled.open_if(true), State::Disabled);
        assert_eq!(State::Hot.open_if(false), State::Hot);
        let (light, dark) = (
            &crate::palette::CLASSIC.light,
            &crate::palette::CLASSIC.dark,
        );
        for c in [light, dark] {
            assert_eq!(subtle_fill(State::Normal, c), None);
            assert_eq!(subtle_fill(State::Disabled, c), None);
            let grey = |s| subtle_fill(s, c).unwrap().r();
            // Pressed (and open) is deeper than hot, on either surface.
            assert!(grey(State::Pressed) < grey(State::Hot));
            assert_eq!(subtle_fill(State::Open, c), subtle_fill(State::Pressed, c));
        }
        assert!(
            highlight_fill(State::Pressed, light).unwrap().r()
                < highlight_fill(State::Hot, light).unwrap().r()
        );
        // Windows 11 boxes: deeper under the pointer, deeper still pressed.
        // Light: darker under the pointer, darker still pressed. Dark: lighter under the
        // pointer, lighter still pressed (Windows 11). The three differ; disabled is empty.
        let fill = |s, c| fluent_box_in(s, c).0.unwrap().r();
        assert!(
            fill(State::Pressed, light) < fill(State::Hot, light)
                && fill(State::Hot, light) < fill(State::Normal, light)
        );
        assert!(
            fill(State::Normal, dark) < fill(State::Hot, dark)
                && fill(State::Hot, dark) < fill(State::Pressed, dark)
        );
        for c in [light, dark] {
            assert_eq!(fluent_box_in(State::Disabled, c).0, None);
        }
    }

    /// 6 px per character: a stand-in for the font.
    fn w(s: &str) -> f32 {
        6.0 * s.chars().count() as f32
    }

    fn limits_lines() -> [SentenceLine; 2] {
        // Options → Connection's Download limits, as IDM places them.
        let line = |lead_baseline: f32, y: f32, gap: f32, baseline: f32| SentenceLine {
            lead: Lead::Right(170.0),
            lead_baseline,
            boxes: pos2(178.0, y),
            gap,
            baseline,
        };
        [
            line(345.0, 330.0, 8.0, 346.0),
            line(366.0, 351.0, 11.0, 364.0),
        ]
    }

    const BOXES: [(&str, egui::Vec2); 2] = [
        ("mb", egui::Vec2::new(36.0, 20.0)),
        ("hours", egui::Vec2::new(36.0, 20.0)),
    ];

    #[test]
    fn pieces_split_at_the_boxes_only() {
        let rows = sentence_pieces("Get {n} of {mb} MB\n{hours} h", &["mb", "hours"]);
        assert_eq!(
            rows,
            vec![
                vec![
                    Piece::Text("Get {n} of"),
                    Piece::Slot("mb"),
                    Piece::Text("MB")
                ],
                vec![Piece::Slot("hours"), Piece::Text("h")],
            ]
        );
    }

    #[test]
    fn a_long_right_aligned_lead_stays_in_the_window() {
        let w = |s: &str| 6.0 * s.chars().count() as f32;
        // 240 px ending at 170 would start at -70: it starts at the window's edge instead and the
        // box moves right to make room.
        let template = format!("{} {{mb}} MB\nevery {{hours}} hours", "x".repeat(40));
        let (texts, rects) = sentence_layout(&template, &limits_lines(), &BOXES, w, 6.0);
        assert_eq!(texts[0].0, 6.0);
        assert_eq!(rects[0].min.x, 6.0 + 240.0 + 3.0);
        // The second line, short, keeps its English place.
        assert_eq!(rects[1].min.x, 178.0);
    }

    #[test]
    fn english_lands_where_the_pieces_were() {
        let (texts, rects) = sentence_layout(
            "Download no more than {mb} MBytes\nevery {hours} hours",
            &limits_lines(),
            &BOXES,
            w,
            f32::MIN,
        );
        let lead = w("Download no more than");
        assert_eq!(
            texts,
            vec![
                (170.0 - lead, 345.0, "Download no more than".to_owned()),
                (222.0, 346.0, "MBytes".to_owned()),
                (170.0 - w("every"), 366.0, "every".to_owned()),
                (225.0, 364.0, "hours".to_owned()),
            ]
        );
        assert_eq!(
            rects[0],
            Rect::from_min_size(pos2(178.0, 330.0), vec2(36.0, 20.0))
        );
        assert_eq!(
            rects[1],
            Rect::from_min_size(pos2(178.0, 351.0), vec2(36.0, 20.0))
        );
    }

    #[test]
    fn a_translation_moves_the_boxes() {
        // Boxes first on each line, the hours on the first line.
        let (texts, rects) =
            sentence_layout("{hours} h: {mb} MB", &limits_lines(), &BOXES, w, f32::MIN);
        assert_eq!(rects[1].min, pos2(178.0, 330.0));
        assert_eq!(texts[0], (222.0, 346.0, "h:".to_owned()));
        assert_eq!(rects[0].min, pos2(222.0 + w("h:") + 8.0, 330.0));
        assert_eq!(texts[1].0, rects[0].right() + 8.0);
    }

    #[test]
    fn the_words_around_a_box_name_it() {
        // The same sentence `english_lands_where_the_pieces_were` lays out.
        assert_eq!(
            sentence_names(
                "Download no more than {mb} MBytes\nevery {hours} hours",
                &["mb", "hours"]
            ),
            vec![
                "Download no more than MBytes".to_owned(),
                "every hours".to_owned()
            ]
        );
    }

    #[test]
    fn a_translation_names_a_box_in_its_own_words() {
        // Boxes first on each line, as `a_translation_moves_the_boxes` places them: the words
        // between two boxes join both their names.
        assert_eq!(
            sentence_names("{hours} h: {mb} MB", &["mb", "hours"]),
            vec!["h: MB".to_owned(), "h:".to_owned()]
        );
        // #1662: two boxes, each after its own words: the words between them are the second's.
        assert_eq!(
            sentence_names("from {from} to {to}", &["from", "to"]),
            vec!["from".to_owned(), "to".to_owned()]
        );
        // A box alone on its line takes the sentence's own words, placeholders dropped; a
        // sentence of nothing but the box names it with nothing.
        assert_eq!(
            sentence_names("{mb}\nevery {hours} hours", &["mb"]),
            vec!["every hours".to_owned()]
        );
        assert_eq!(sentence_names("{mb}", &["mb"]), vec![String::new()]);
    }

    #[test]
    fn real_translations_name_their_boxes_in_their_own_words() {
        // Box first, as the Japanese catalog runs it.
        assert_eq!(
            sentence_names("{files}個のファイルを同時にダウンロード", &["files"]),
            vec!["個のファイルを同時にダウンロード".to_owned()]
        );
        // Right to left, the words in the sentence's own logical order.
        assert_eq!(
            sentence_names("تنزيل {files} ملفا في الوقت نفسه", &["files"]),
            vec!["تنزيل ملفا في الوقت نفسه".to_owned()]
        );
    }

    #[test]
    fn a_leftover_placeholder_and_an_accelerator_letter_drop_out_of_a_name() {
        assert_eq!(
            sentence_names("Download {files} {n} files", &["files"]),
            vec!["Download files".to_owned()]
        );
        assert_eq!(
            sentence_names("D&ownload {files} files", &["files"]),
            vec!["Download files".to_owned()]
        );
    }

    #[test]
    fn a_long_lead_pushes_a_left_aligned_box() {
        let line = [SentenceLine {
            lead: Lead::Left(242.0),
            lead_baseline: 66.0,
            boxes: pos2(297.0, 53.0),
            gap: 5.0,
            baseline: 66.0,
        }];
        let files = [("files", vec2(39.0, 23.0))];
        let (_, rects) = sentence_layout("Download {files} files", &line, &files, w, f32::MIN);
        assert_eq!(rects[0].min.x, 297.0);
        let (_, rects) =
            sentence_layout("Herunterladen {files} Dateien", &line, &files, w, f32::MIN);
        assert_eq!(rects[0].min.x, 242.0 + w("Herunterladen") + 3.0);
    }

    /// A 400 px client area at x 100..500.
    fn mirrored() -> Surface {
        Surface::enter_if(true, 100.0, 500.0)
    }

    #[test]
    fn a_left_to_right_surface_changes_nothing() {
        let _s = Surface::enter_if(false, 100.0, 500.0);
        assert!(!rtl());
        let o = pos2(100.0, 50.0);
        assert_eq!(
            r(o, 10.0, 5.0, 30.0, 8.0),
            Rect::from_min_size(pos2(110.0, 55.0), vec2(30.0, 8.0))
        );
        assert_eq!((mx(110.0), mcol(110.0), fwd()), (110.0, 110.0, 1.0));
        assert_eq!(at(pos2(110.0, 7.0), 13.0), pos2(110.0, 7.0));
    }

    #[test]
    fn rects_are_made_at_their_mirrored_place() {
        let _s = mirrored();
        assert!(rtl());
        let o = pos2(100.0, 50.0);
        // x → L + R − x − w: 10 px from the left edge, 30 wide → ends 10 px from the right.
        let rc = r(o, 10.0, 5.0, 30.0, 8.0);
        assert_eq!(rc, Rect::from_min_size(pos2(460.0, 55.0), vec2(30.0, 8.0)));
        // Made twice is where it was: `rect` turns a screen rect back into its English one.
        assert_eq!(
            rect(rc),
            Rect::from_min_size(pos2(110.0, 55.0), vec2(30.0, 8.0))
        );
        // An edge, a pixel column, a point that starts something 13 wide.
        assert_eq!(mx(110.0), 490.0);
        assert_eq!(mcol(110.0), 489.0);
        assert_eq!(at(pos2(110.0, 7.0), 13.0), pos2(477.0, 7.0));
        // Leading edge and reading direction.
        assert_eq!(lead(rc), rc.right());
        assert_eq!(fwd(), -1.0);
        assert_eq!(start_align(), egui::Align::RIGHT);
        assert_eq!(end_align(), egui::Align::LEFT);
    }

    #[test]
    fn surfaces_nest_and_end() {
        {
            let _outer = mirrored();
            {
                // A popup's own surface, then a time picker's left-to-right inside.
                let _popup = Surface::enter_if(true, 0.0, 200.0);
                assert_eq!(mx(20.0), 180.0);
                let _ltr = Surface::enter_if(false, 0.0, 0.0);
                assert!(!rtl());
                assert_eq!(mx(20.0), 20.0);
            }
            assert_eq!(mx(110.0), 490.0);
        }
        assert!(!rtl());
        assert_eq!(mx(110.0), 110.0);
    }

    #[test]
    fn a_sentence_runs_from_the_right() {
        // Download limits as English places them, then mirrored: the lead text starts at the
        // right (its pen is mirrored by `text`), the boxes follow to its left.
        let (texts, rects) = sentence_layout(
            "Download no more than {mb} MBytes\nevery {hours} hours",
            &limits_lines(),
            &BOXES,
            w,
            f32::MIN,
        );
        let _s = Surface::enter_if(true, 0.0, 400.0);
        let shown: Vec<Rect> = rects.into_iter().map(rect).collect();
        assert_eq!(
            shown[0],
            Rect::from_min_size(pos2(400.0 - 178.0 - 36.0, 330.0), vec2(36.0, 20.0))
        );
        // The lead's English box ends at 170: on screen it starts there from the right, right of
        // the box.
        let lead = &texts[0];
        let lead_box = rect(Rect::from_min_size(
            pos2(lead.0, 0.0),
            vec2(w(&lead.2), 1.0),
        ));
        assert_eq!(lead_box.left(), 400.0 - 170.0);
        assert!(lead_box.left() > shown[0].right());
    }

    #[test]
    fn extra_lines_join_the_last_and_a_missing_box_still_shows() {
        let (texts, rects) = sentence_layout("a {mb}\nb\nc", &limits_lines(), &BOXES, w, f32::MIN);
        assert_eq!(texts.last().unwrap().2, "c");
        assert_eq!(texts.last().unwrap().1, 364.0);
        assert!(rects[1].min.x > 170.0);
    }

    #[test]
    fn caption_for_keeps_whole_long_caption() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let p = ui.painter();
            let long_caption =
                "Anzahl der Wiederholungsversuche für jede Datei, wenn der Download fehlgeschlagen ist:";
            let drawn = Rect::from_min_size(pos2(10.0, 10.0), vec2(100.0, 20.0));
            note_caption(p, long_caption, drawn);
            let control_rect = Rect::from_min_size(pos2(120.0, 10.0), vec2(50.0, 20.0));
            let name = caption_for(ui.ctx(), control_rect);
            assert_eq!(
                name,
                Some("Anzahl der Wiederholungsversuche für jede Datei, wenn der Download fehlgeschlagen ist".to_owned())
            );
        });
        out.textures_delta.clear();
    }

    /// #1692: each round radio button is a RadioButton with Click, Focus and its checked state
    /// (Toggled, which AccessKit maps to UI Automation's SelectionItem and AT-SPI's Checked), and
    /// pressing an unselected one through AccessKit (or moving with the arrows) updates both
    /// buttons' states in that same frame's tree, without waiting for a later repaint.
    #[test]
    fn a_radio_group_answers_assistive_select_in_the_same_frame() {
        use egui::accesskit::{Action, Role, Toggled};
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        // Labels from variables: the catalog's extractor takes literal ones as texts to translate.
        let (first, second) = ("Quick cut", "Exact cut");
        let run = |choice: &mut usize, events: Vec<egui::Event>| {
            let mut ids = [egui::Id::NULL; 2];
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ui| {
                    let a = radio_light(ui, pos2(20.0, 20.0), *choice == 0, first, true);
                    if a.clicked() {
                        *choice = 0;
                    }
                    let b = radio_light(ui, pos2(140.0, 20.0), *choice == 1, second, true);
                    if b.clicked() {
                        *choice = 1;
                    }
                    if let Some(i) = radio_keys(ui, &[a.clone(), b.clone()]) {
                        *choice = i;
                    }
                    ids = [a.id, b.id];
                },
            );
            out.textures_delta.clear();
            let tree = out
                .platform_output
                .accesskit_update
                .expect("AccessKit tree");
            let state_of = |id: egui::Id| {
                let (_, n) = tree
                    .nodes
                    .iter()
                    .find(|(nid, _)| *nid == id.accesskit_id())
                    .expect("radio node");
                assert_eq!(n.role(), Role::RadioButton);
                assert!(n.supports_action(Action::Click));
                assert!(n.supports_action(Action::Focus));
                (n.label().unwrap_or("").to_owned(), n.toggled())
            };
            (
                ids,
                state_of(ids[0]),
                state_of(ids[1]),
                tree.focus,
                out.platform_output.events,
            )
        };

        let mut choice = 0;
        let (ids, a, b, _, _) = run(&mut choice, vec![]);
        assert_eq!(a, (first.to_owned(), Some(Toggled::True)));
        assert_eq!(b, (second.to_owned(), Some(Toggled::False)));

        // UI Automation's SelectionItem.Select() (and AT-SPI's "click") sends Action::Click: in
        // this single frame, the chosen radio turns True, the previous one False, and focus moves.
        let (ids, a, b, focus, events) =
            run(&mut choice, vec![ask(ids[1].accesskit_id(), Action::Click)]);
        assert_eq!(choice, 1);
        assert_eq!(a, (first.to_owned(), Some(Toggled::False)));
        assert_eq!(b, (second.to_owned(), Some(Toggled::True)));
        assert_eq!(focus, ids[1].accesskit_id());
        assert!(events.iter().any(|e| {
            matches!(e, egui::output::OutputEvent::Clicked(info) if info.selected == Some(true))
        }));

        // An arrow key in the group switches back in the same frame too.
        let left = egui::Event::Key {
            key: egui::Key::ArrowLeft,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let (ids, a, b, focus, _) = run(&mut choice, vec![left]);
        assert_eq!(choice, 0);
        assert_eq!(a, (first.to_owned(), Some(Toggled::True)));
        assert_eq!(b, (second.to_owned(), Some(Toggled::False)));
        assert_eq!(focus, ids[0].accesskit_id());
    }

    /// #2728: Enter on a focused check box or radio button is the dialog's (its default button),
    /// as in Windows: it ticked the box and pressed OK, so Options closed and lost the tick. Space
    /// ticks it; a pointer click and a screen reader's Click still do too.
    #[test]
    fn enter_on_a_focused_box_or_radio_is_the_dialogs() {
        use egui::accesskit::Action;
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        // Labels from variables: the catalog's extractor takes literal ones as texts to translate.
        let (box_label, first, second) = ("Box", "One", "Two");
        // One pass: the box, a radio group, then the dialog's Enter check after them. Returns the
        // controls' ids and whether the dialog saw Enter.
        let run = |ticked: &mut bool, choice: &mut usize, events: Vec<egui::Event>| {
            let mut ids = [egui::Id::NULL; 3];
            let mut dialog_enter = false;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ui| {
                    let c = checkbox_light(ui, pos2(20.0, 20.0), ticked, box_label, true);
                    let a = radio_light(ui, pos2(20.0, 60.0), *choice == 0, first, true);
                    if a.clicked() {
                        *choice = 0;
                    }
                    let b = radio_light(ui, pos2(140.0, 60.0), *choice == 1, second, true);
                    if b.clicked() {
                        *choice = 1;
                    }
                    ids = [c.id, a.id, b.id];
                    dialog_enter = enter_pressed(ui);
                },
            );
            out.textures_delta.clear();
            (ids, dialog_enter)
        };
        let key = |key| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let focus = |id: egui::Id| ctx.memory_mut(|m| m.request_focus(id));
        let (mut ticked, mut choice) = (false, 0);
        let (ids, _) = run(&mut ticked, &mut choice, vec![]);

        // The check box.
        focus(ids[0]);
        run(&mut ticked, &mut choice, vec![]);
        let (_, dialog_enter) = run(&mut ticked, &mut choice, vec![key(egui::Key::Enter)]);
        assert!(!ticked, "Enter ticked the focused box");
        assert!(dialog_enter, "the dialog didn't see Enter");
        run(&mut ticked, &mut choice, vec![key(egui::Key::Space)]);
        assert!(ticked, "Space didn't tick the focused box");
        // A screen reader's Click ticks it, even with an Enter in the same pass.
        run(
            &mut ticked,
            &mut choice,
            vec![ask(ids[0].accesskit_id(), Action::Click)],
        );
        assert!(!ticked, "a screen reader's Click didn't untick the box");
        run(
            &mut ticked,
            &mut choice,
            vec![
                key(egui::Key::Enter),
                ask(ids[0].accesskit_id(), Action::Click),
            ],
        );
        assert!(
            ticked,
            "a screen reader's Click with Enter didn't tick the box"
        );

        // The radio button not chosen.
        focus(ids[2]);
        run(&mut ticked, &mut choice, vec![]);
        let (_, dialog_enter) = run(&mut ticked, &mut choice, vec![key(egui::Key::Enter)]);
        assert_eq!(choice, 0, "Enter chose the focused radio button");
        assert!(dialog_enter, "the dialog didn't see Enter");
        run(&mut ticked, &mut choice, vec![key(egui::Key::Space)]);
        assert_eq!(choice, 1, "Space didn't choose the focused radio button");
    }

    /// #2728: the guard drops only a key's click on Enter: a pointer's click in the same pass
    /// stays, and a focused control without Enter keeps its Space click (tabs use the guard too).
    /// It holds in a window that gets keys without being the active one (egui clicks on Enter
    /// there too; an off-screen test copy is such a window).
    #[test]
    fn enter_is_not_a_click_keeps_the_pointers_click() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("enter-guard");
        let at = Rect::from_min_size(pos2(10.0, 10.0), vec2(40.0, 20.0));
        let mut t = 0.0;
        let mut window_focused = true;
        let mut run = |events: Vec<egui::Event>, window_focused: bool| {
            // Well within a click's longest press (0.8 s).
            t += 0.05;
            let mut clicked = false;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    time: Some(t),
                    events,
                    focused: window_focused,
                    ..Default::default()
                },
                |ui| {
                    let resp = ui.interact(at, id, Sense::click());
                    clicked = enter_is_not_a_click(ui, resp).clicked();
                },
            );
            out.textures_delta.clear();
            clicked
        };
        let key = |key| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let press = |pressed| egui::Event::PointerButton {
            pos: at.center(),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        run(vec![egui::Event::PointerMoved(at.center())], window_focused);
        ctx.memory_mut(|m| m.request_focus(id));
        run(vec![], window_focused);
        assert!(
            !run(vec![key(egui::Key::Enter)], window_focused),
            "Enter clicked"
        );
        assert!(
            run(vec![key(egui::Key::Space)], window_focused),
            "Space didn't click"
        );
        assert!(
            !run(vec![press(true)], window_focused),
            "a press clicked before its release"
        );
        assert!(
            run(vec![press(false), key(egui::Key::Enter)], window_focused),
            "Enter dropped the pointer's click"
        );
        // The window not the active one: egui still clicks the focused control on a key.
        window_focused = false;
        assert!(
            run(vec![key(egui::Key::Space)], window_focused),
            "Space didn't click in a window not active"
        );
        assert!(
            !run(vec![key(egui::Key::Enter)], window_focused),
            "Enter clicked in a window not active"
        );
    }
}

/// A bar chart of `values` in `rc` (the Statistics window's data per day, #2434): one bar each,
/// as tall as its share of the largest, in the meters' fill, on a baseline; each bar's `tips`
/// shows on hover, and the whole chart reads as its tips to a screen reader.
pub fn bar_chart(ui: &Ui, rc: Rect, values: &[u64], tips: &[String], id: &str) {
    let p = ui.painter();
    let c = crate::theme::colors();
    let most = values.iter().copied().max().unwrap_or(0).max(1) as f32;
    let n = values.len().max(1) as f32;
    let step = rc.width() / n;
    let gap = if step >= 6.0 {
        (step / 4.0).floor().max(1.0)
    } else {
        0.0
    };
    for (k, v) in values.iter().enumerate() {
        let x0 = mx(rc.left() + step * k as f32 + gap / 2.0);
        let x1 = mx(rc.left() + step * (k + 1) as f32 - gap / 2.0).max(x0 + 1.0);
        let h = (rc.height() - 1.0) * (*v as f32 / most);
        let top = (rc.bottom() - 1.0 - h).round();
        if *v > 0 {
            p.rect_filled(
                Rect::from_min_max(
                    pos2(x0, top.min(rc.bottom() - 2.0)),
                    pos2(x1, rc.bottom() - 1.0),
                ),
                0.0,
                c.meter_fill,
            );
        }
        if let Some(tip) = tips.get(k) {
            let column = Rect::from_min_max(pos2(x0, rc.top()), pos2(x1, rc.bottom()));
            ui.interact(column, widget_id(ui, (id, k)), Sense::hover())
                .on_hover_text(tip);
        }
    }
    hline(
        p,
        rc.left(),
        rc.right() - 1.0,
        rc.bottom() - 1.0,
        GROUP_LINE(),
    );
    readable(ui, rc, (id, "all"), &tips.join(", "));
}
