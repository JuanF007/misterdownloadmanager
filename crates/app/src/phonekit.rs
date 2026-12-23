//! The phone's shared parts (Android's phone layout, `app/phone.rs`): every control a phone page
//! is built from, made once here and reused everywhere, after Material 3's measures: a point is a
//! density-independent pixel (dp) on a phone ([`crate::android`] draws at the display's own
//! density), and text sizes are scaled by the font size set in Android's settings
//! ([`text_scale`]), so a row grows with its text instead of clipping it.
//!
//! - type roles ([`Type`]) and spacing ([`dp`]);
//! - the tones of a page, worked out from the active theme's phone colours ([`tones`]);
//! - a full-width list row ([`row`]), a section header ([`section_header`]), a divider;
//! - the top app bar with its navigation button and actions ([`app_bar`]), the navigation bar
//!   ([`nav_bar`]), icon buttons and buttons ([`icon_button`], [`button`]);
//! - a bottom sheet ([`sheet`]), dialogs for a choice, a text, a number or a question
//!   ([`Dialog`]), a snackbar with an action ([`Snack`]);
//! - the loaders: an indeterminate bar ([`linear_busy`]), a spinner ([`spinner`]) for a button
//!   that works ([`button`]'s `busy`), skeleton rows with their shimmer ([`skeleton`]), a
//!   determinate bar ([`progress`]); each shown only after 300 ms of waiting and then kept at
//!   least 500 ms ([`gate`]), so a short wait flashes nothing.
//!
//! Everything is laid out from the reading's start: mirrored in a right-to-left language.
//! Desktop windows never use this.

use std::sync::atomic::{AtomicU32, Ordering};

use egui::{Color32, FontId, Id, Pos2, Rect, Response, Sense, Ui, pos2, vec2};

use crate::app::phone::{Ico, icon};

/// Material 3's measures, in dp (a point on a phone).
pub mod dp {
    /// The smallest touch target.
    pub const TOUCH: f32 = 48.0;
    /// The screen's side margin and a row's inner padding.
    pub const MARGIN: f32 = 16.0;
    /// A one-line row, a two-line row.
    pub const ROW_ONE: f32 = 56.0;
    pub const ROW_TWO: f32 = 72.0;
    /// The small top app bar.
    pub const APP_BAR: f32 = 64.0;
    /// The navigation bar.
    pub const NAV: f32 = 80.0;
    /// An icon.
    pub const ICON: f32 = 24.0;
    /// A switch's track.
    pub const SWITCH_W: f32 = 52.0;
    pub const SWITCH_H: f32 = 32.0;
    /// The corners of a sheet's top and of a dialog.
    pub const SHEET_CORNER: f32 = 28.0;
    /// A snackbar's one-line height.
    pub const SNACK: f32 = 48.0;
}

/// Android's font scale as text is drawn with it on a phone (1 elsewhere): 0.85 to 2.
static TEXT_SCALE: AtomicU32 = AtomicU32::new(0x3f80_0000);

/// The font scale the phone's text is drawn at (`android.rs` gives Android's; the desktop's
/// look at the phone's layout, `MDM_PHONE`, takes `MDM_FONT_SCALE`).
pub fn text_scale() -> f32 {
    let s = f32::from_bits(TEXT_SCALE.load(Ordering::Relaxed));
    if cfg!(target_os = "android") {
        return s;
    }
    static PREVIEW: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    PREVIEW
        .get_or_init(|| {
            std::env::var("MDM_FONT_SCALE")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|v| (0.85..=2.0).contains(v))
        })
        .unwrap_or(s)
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn set_text_scale(scale: f32) {
    let s = if scale.is_finite() {
        scale.clamp(0.85, 2.0)
    } else {
        1.0
    };
    TEXT_SCALE.store(s.to_bits(), Ordering::Relaxed);
}

/// The keyboard the text box that has the keys wants: Android's soft keyboard is asked for it
/// (`android.rs`), a number's digits, an address's slash and dot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Keyboard {
    #[default]
    Text,
    Number,
    Url,
}

static KEYBOARD: AtomicU32 = AtomicU32::new(0);

/// The box with the keys wants `k` (said each frame it has them).
pub fn want_keyboard(k: Keyboard) {
    KEYBOARD.store(k as u32 + 1, Ordering::Relaxed);
}

/// The text of the field that has the keys, as it drew this frame (`android.rs` tells the soft
/// keyboard what the box holds: a field given the keys by a tap on its box, not on its text,
/// says nothing in egui's events that frame).
static FIELD_TEXT: std::sync::Mutex<Option<(Id, String)>> = std::sync::Mutex::new(None);

pub(crate) fn report_text(id: Id, text: &str) {
    if let Ok(mut f) = FIELD_TEXT.lock() {
        match f.as_mut() {
            Some((was, t)) if *was == id && t == text => {}
            _ => *f = Some((id, text.to_owned())),
        }
    }
}

/// The text the field with the keys reported ([`report_text`]), taken.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn take_field_text() -> Option<(Id, String)> {
    FIELD_TEXT.lock().ok().and_then(|mut f| f.take())
}

/// The keyboard wanted since it was last taken (None: no box said, e.g. a plain egui text box,
/// or a frame the box wasn't drawn in), and nothing said for the next frame.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn take_keyboard() -> Option<Keyboard> {
    match KEYBOARD.swap(0, Ordering::Relaxed) {
        1 => Some(Keyboard::Text),
        2 => Some(Keyboard::Number),
        3 => Some(Keyboard::Url),
        _ => None,
    }
}

/// Whether animations are off (Android's "Remove animations": its animator scale 0): the
/// shimmer and the bars' motion stand still, transitions are instant.
static REDUCED_MOTION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn set_reduced_motion(on: bool) {
    REDUCED_MOTION.store(on, Ordering::Relaxed);
}

pub fn reduced_motion() -> bool {
    REDUCED_MOTION.load(Ordering::Relaxed)
}

/// Android's animator duration scale (1 as made; 0.5 or 5 in the developer options): the kit's
/// motions (pages, sheets, dialogs) take that much longer, as the system's own do.
static MOTION_SCALE: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn set_motion_scale(scale: f32) {
    MOTION_SCALE.store(scale.clamp(0.1, 10.0).to_bits(), Ordering::Relaxed);
}

fn motion_scale() -> f64 {
    f64::from(f32::from_bits(MOTION_SCALE.load(Ordering::Relaxed)))
}

/// Material 3's type roles: size and line height in sp, and whether the role is medium weight
/// (the bold families: on Android the system's Medium, Roboto at 500, `theme::android_medium`).
// The whole of Material's scale, though not every role is drawn yet.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    /// The screen's one large figure: the summary card's transfer rate.
    DisplaySmall,
    HeadlineMedium,
    HeadlineSmall,
    TitleLarge,
    TitleMedium,
    TitleSmall,
    BodyLarge,
    BodyMedium,
    BodySmall,
    LabelLarge,
    LabelMedium,
    LabelSmall,
}

impl Type {
    /// (size, line height, medium weight), in sp.
    pub const fn spec(self) -> (f32, f32, bool) {
        match self {
            Type::DisplaySmall => (36.0, 44.0, false),
            Type::HeadlineMedium => (28.0, 36.0, false),
            Type::HeadlineSmall => (24.0, 32.0, false),
            Type::TitleLarge => (22.0, 28.0, false),
            Type::TitleMedium => (16.0, 24.0, true),
            Type::TitleSmall => (14.0, 20.0, true),
            Type::BodyLarge => (16.0, 24.0, false),
            Type::BodyMedium => (14.0, 20.0, false),
            Type::BodySmall => (12.0, 16.0, false),
            Type::LabelLarge => (14.0, 20.0, true),
            Type::LabelMedium => (12.0, 16.0, true),
            Type::LabelSmall => (11.0, 16.0, true),
        }
    }

    /// Its font at the font scale now.
    pub fn font(self) -> FontId {
        let (size, _, medium) = self.spec();
        let family = if medium {
            crate::winui::tahoma_bold().family
        } else {
            crate::winui::tahoma().family
        };
        FontId::new(size * text_scale(), family)
    }

    /// Its font with the font scale held to at most `cap`: a label in a bar of fixed height (the
    /// navigation bar's, the top app bar's title), which would otherwise be cut to its first
    /// letter at the largest sizes.
    pub fn font_capped(self, cap: f32) -> FontId {
        let f = self.font();
        let (size, _, _) = self.spec();
        FontId::new(size * text_scale().min(cap), f.family)
    }

    /// Its line height at the font scale now.
    pub fn line(self) -> f32 {
        self.spec().1 * text_scale()
    }
}

/// A page's tones: Material 3's colour roles, MDM's own palette (#2466). Fixed, light and dark:
/// MDM's board blue (the logo's and the website's, #1F63D6) as primary, neutrals tinted toward
/// the navy in both modes, MDM's green only for what starts a download. The desktop's theme (its
/// accent, Classic's Windows blue) no longer recolours the phone. `tools/android/phone-tokens.py`
/// copies these into Android's own views (`mdm_tokens.xml`); the test below measures every pair.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tones {
    /// The page's background, the app bar's, the list's.
    pub surface: Color32,
    /// The lowest container: the navigation bar and rail.
    pub container_low: Color32,
    /// A container on the page: a sheet, a dialog, the summary card, a chip's or a field's face.
    pub container: Color32,
    /// A stronger container: a file's tile, the search bar.
    pub container_high: Color32,
    /// The strongest container: a switch's track while off, a skeleton's shape.
    pub container_highest: Color32,
    /// Titles and values.
    pub on_surface: Color32,
    /// Summaries, field names, icons.
    pub on_surface_variant: Color32,
    /// Timestamps and fine print, quieter than `on_surface_variant` (still 4.5:1).
    // Used by the list's coming refinement (#2466).
    #[allow(dead_code)]
    pub text_tertiary: Color32,
    /// Outlined buttons, chips, a text field's border (3:1 against the page).
    pub outline: Color32,
    /// Dividers, bars' edges.
    pub outline_variant: Color32,
    /// MDM's blue: state and navigation (switches, checks, a focused field, section headers,
    /// text buttons, a progress bar's fill). Text in it reads at 4.5:1 on every container.
    pub primary: Color32,
    pub on_primary: Color32,
    /// A blue container: a floating button for what isn't a download (New queue).
    pub primary_container: Color32,
    pub on_primary_container: Color32,
    /// The navigation bar's indicator, a chosen chip, a tonal button.
    pub secondary_container: Color32,
    pub on_secondary_container: Color32,
    /// MDM's green: only actions that start a download (Add link, Start download), and its ink.
    pub go: Color32,
    pub on_go: Color32,
    /// Done and good: Complete, a delivered mark, "Resume capability: Yes".
    pub success: Color32,
    /// Waiting: paused by a queue, low space.
    // Used by the list's coming refinement (#2466).
    #[allow(dead_code)]
    pub warning: Color32,
    /// Failure and deletion.
    pub error: Color32,
    pub on_error: Color32,
    /// A failed download's badge, an error banner.
    // Used by the list's coming refinement (#2466).
    #[allow(dead_code)]
    pub error_container: Color32,
    #[allow(dead_code)]
    pub on_error_container: Color32,
    /// A determinate progress bar's track (the fill is `primary`).
    pub progress_track: Color32,
    /// The snackbar's face and text (inverse surface), and its action.
    pub inverse: Color32,
    pub on_inverse: Color32,
    pub inverse_primary: Color32,
}

const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// The light palette (`values/mdm_tokens.xml`).
pub const LIGHT: Tones = Tones {
    surface: hex(0xFBFCFE),
    container_low: hex(0xF4F6FA),
    container: hex(0xEEF1F6),
    container_high: hex(0xE6EAF1),
    container_highest: hex(0xDEE3EB),
    on_surface: hex(0x111318),
    on_surface_variant: hex(0x434956),
    text_tertiary: hex(0x5F6676),
    outline: hex(0x737A89),
    outline_variant: hex(0xD5DAE3),
    primary: hex(0x1F63D6),
    on_primary: hex(0xFFFFFF),
    primary_container: hex(0xDAE5FB),
    on_primary_container: hex(0x0B2C69),
    secondary_container: hex(0xDDE5F3),
    on_secondary_container: hex(0x14294D),
    go: hex(0x57CC5A),
    on_go: hex(0x08200B),
    success: hex(0x1B7A26),
    warning: hex(0x8A5300),
    error: hex(0xB3261E),
    on_error: hex(0xFFFFFF),
    error_container: hex(0xFCDAD6),
    on_error_container: hex(0x5C0A05),
    progress_track: hex(0xD3DDF0),
    inverse: hex(0x2B303B),
    on_inverse: hex(0xEEF1F6),
    inverse_primary: hex(0xA9C6FF),
};

/// The dark palette, on MDM's navy (`values-night/mdm_tokens.xml`).
pub const DARK: Tones = Tones {
    surface: hex(0x0C1A33),
    container_low: hex(0x0F1F3C),
    container: hex(0x142646),
    container_high: hex(0x1A2E52),
    container_highest: hex(0x21375E),
    on_surface: hex(0xEEF1F6),
    on_surface_variant: hex(0xC3CAD6),
    text_tertiary: hex(0x98A1B1),
    outline: hex(0x8590A4),
    outline_variant: hex(0x2A3D63),
    primary: hex(0x8DB5FF),
    on_primary: hex(0x0A2A63),
    primary_container: hex(0x1D4590),
    on_primary_container: hex(0xDAE5FF),
    secondary_container: hex(0x253A63),
    on_secondary_container: hex(0xD9E3F8),
    go: hex(0x57CC5A),
    on_go: hex(0x08200B),
    success: hex(0x6BDB6E),
    warning: hex(0xF2C46B),
    error: hex(0xFFB4AB),
    on_error: hex(0x690005),
    error_container: hex(0x8C1D18),
    on_error_container: hex(0xFFDAD6),
    progress_track: hex(0x2A4270),
    inverse: hex(0xE3E8F1),
    on_inverse: hex(0x1A2236),
    inverse_primary: hex(0x1957C2),
};

/// The tones of the mode the app is in (Android's dark theme, or the desktop's when the phone's
/// layout is looked at there).
pub fn tones() -> Tones {
    if crate::theme::colors().dark {
        DARK
    } else {
        LIGHT
    }
}

/// A colour's relative luminance (WCAG's), 0 to 1.
#[cfg(test)]
fn luminance(c: Color32) -> f32 {
    let lin = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

/// Content greyed for a control that can't be used now: 38 % of its colour.
pub fn disabled(c: Color32) -> Color32 {
    c.gamma_multiply(0.38)
}

/// The pressed state's layer over a control: its content's colour at 10 %.
pub fn state_layer(c: Color32) -> Color32 {
    c.gamma_multiply(0.10)
}

// ---- layout from the reading's start --------------------------------------------------------

/// Whether the interface reads right to left.
fn rtl() -> bool {
    crate::i18n::rtl()
}

/// The screen x `inset` from `r`'s start (left; right in a right-to-left language).
pub fn start_x(r: Rect, inset: f32) -> f32 {
    if rtl() {
        r.max.x - inset
    } else {
        r.min.x + inset
    }
}

/// The screen x `inset` from `r`'s end.
pub fn end_x(r: Rect, inset: f32) -> f32 {
    if rtl() {
        r.min.x + inset
    } else {
        r.max.x - inset
    }
}

/// A `w`-wide rect whose start edge is at screen x `x` (it extends towards the end).
pub fn from_start(x: f32, y: f32, w: f32, h: f32) -> Rect {
    if rtl() {
        Rect::from_min_size(pos2(x - w, y), vec2(w, h))
    } else {
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    }
}

/// A `w`-wide rect whose end edge is at screen x `x` (it extends towards the start).
pub fn from_end(x: f32, y: f32, w: f32, h: f32) -> Rect {
    if rtl() {
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    } else {
        Rect::from_min_size(pos2(x - w, y), vec2(w, h))
    }
}

/// `text` laid out in `font`, wrapped at `width` (no wrap: infinity), aligned to the reading's
/// start; at most `rows` rows (0: all), the last one cut with "…".
pub fn layout(
    ui: &Ui,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
    rows: usize,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, width.max(1.0));
    job.halign = if rtl() {
        egui::Align::RIGHT
    } else {
        egui::Align::LEFT
    };
    if rows > 0 {
        job.wrap.max_rows = rows;
        job.wrap.break_anywhere = rows == 1;
        job.wrap.overflow_character = Some('…');
    }
    ui.painter().layout_job(job)
}

/// One line of `text` laid out from its left (a label centred or placed by its left edge, in
/// any reading direction), cut with "…" to `width`.
pub fn label_galley(
    ui: &Ui,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, width.max(1.0));
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    ui.painter().layout_job(job)
}

/// A laid-out text drawn with its start at screen x `x` and its top at `y`.
pub fn draw_from_start(ui: &Ui, galley: std::sync::Arc<egui::Galley>, x: f32, y: f32) {
    let c = galley
        .job
        .sections
        .first()
        .map_or(Color32::WHITE, |s| s.format.color);
    ui.painter().galley(pos2(x, y), galley, c);
}

// ---- pressed feedback -----------------------------------------------------------------------

/// A pressed control's answer at `r` (screen): its state layer while held, and a ripple
/// spreading from the finger, fading once let go, clipped to `r`, `corner` rounded.
pub fn pressed(ui: &Ui, r: Rect, resp: &Response, corner: f32, ink: Color32) {
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(r, corner, state_layer(ink));
    }
    if reduced_motion() {
        return;
    }
    let key = resp.id.with("kit-ripple");
    let now = ui.input(|i| i.time);
    let down = resp.is_pointer_button_down_on();
    let mut st = ui.data(|d| d.get_temp::<(Pos2, f64, Option<f64>)>(key));
    if down {
        if st.is_none_or(|(_, _, up)| up.is_some()) {
            let at = ui.input(|i| i.pointer.press_origin()).unwrap_or(r.center());
            st = Some((at, now, None));
        }
    } else if let Some((at, start, None)) = st {
        st = Some((at, start, Some(now)));
    }
    let Some((at, start, up)) = st else { return };
    let grow = ((now - start) / 0.30).min(1.0) as f32;
    let fade = up.map_or(1.0, |u| 1.0 - ((now - u) / 0.22).min(1.0) as f32);
    if fade <= 0.0 {
        ui.data_mut(|d| d.remove::<(Pos2, f64, Option<f64>)>(key));
        return;
    }
    ui.data_mut(|d| d.insert_temp(key, (at, start, up)));
    let reach = r.width().max(r.height());
    let eased = 1.0 - (1.0 - grow).powi(3);
    let clip = r.intersect(ui.clip_rect());
    let p = ui.painter().with_clip_rect(clip);
    // A rounded clip isn't there: a rounded control keeps the ripple inside its round part.
    if corner > 0.0 {
        let radius = (reach * eased).min(r.width().min(r.height()) / 2.0 + corner);
        p.circle_filled(at, radius, ink.gamma_multiply(0.10 * fade));
    } else {
        p.circle_filled(at, reach * eased, ink.gamma_multiply(0.10 * fade));
    }
    ui.ctx().request_repaint();
}

// ---- rows -----------------------------------------------------------------------------------

/// What a row has at its end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trailing<'a> {
    None,
    /// It opens a page.
    Chevron,
    /// An on/off setting: a tap anywhere on the row toggles it.
    Switch(bool),
    /// One choice of several in a list (a dialog's, a page's).
    Radio(bool),
    /// The row chosen in a list (the language in use).
    Check(bool),
    /// A short value (a number, a size), in the secondary colour.
    Value(&'a str),
    /// Working on it: a spinner.
    Busy,
}

/// A full-width list row: its title (Body Large, wrapped), a summary under it (Body Medium, in
/// the secondary colour), an icon or a small picture at its start, a control or value at its
/// end. The whole row is the touch target, at least 56 dp tall (72 with a summary) and taller
/// as its text grows.
pub struct Row<'a> {
    pub title: &'a str,
    pub summary: Option<&'a str>,
    pub icon: Option<Ico>,
    /// A picture in the icon's place (a language's flag): its image's address for egui's
    /// loaders and its bytes, drawn 24 dp wide at its own proportions.
    pub image: Option<(&'a str, &'static [u8])>,
    /// `image` is an icon: square, without a flag's 4:3 and frame.
    pub square: bool,
    pub trailing: Trailing<'a>,
    pub enabled: bool,
    /// A dangerous action (Reset): the title in the error colour.
    pub danger: bool,
}

impl<'a> Row<'a> {
    pub fn new(title: &'a str) -> Self {
        Row {
            title,
            summary: None,
            icon: None,
            image: None,
            square: false,
            trailing: Trailing::None,
            enabled: true,
            danger: false,
        }
    }
    pub fn summary(mut self, s: &'a str) -> Self {
        self.summary = (!s.is_empty()).then_some(s);
        self
    }
    pub fn icon(mut self, i: Ico) -> Self {
        self.icon = Some(i);
        self
    }
    /// A picture at its start instead of an icon: `uri` names `bytes` for egui's image loaders
    /// (an SVG's or a PNG's, `bytes://...`).
    pub fn image(mut self, uri: &'a str, bytes: &'static [u8]) -> Self {
        self.image = Some((uri, bytes));
        self
    }
    /// A coloured icon at its start (a queue's own), as `image` takes it.
    pub fn picture(mut self, uri: &'a str, bytes: &'static [u8]) -> Self {
        self.square = true;
        self.image(uri, bytes)
    }
    pub fn trailing(mut self, t: Trailing<'a>) -> Self {
        self.trailing = t;
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
}

/// [`Row`] across `ui`'s width, allocated where `ui` lays out next. Its response clicks on a tap
/// anywhere on it (none while it isn't enabled).
pub fn row(ui: &mut Ui, id: Id, r: &Row) -> Response {
    let t = tones();
    let width = ui.available_width();
    // The leading icon grows with the text (up to half again), so a large font's rows keep
    // their icon in proportion.
    let lead_icon = dp::ICON * text_scale().clamp(1.0, 1.5);
    let lead = if r.icon.is_some() || r.image.is_some() {
        dp::MARGIN + lead_icon + dp::MARGIN
    } else {
        dp::MARGIN
    };
    let trail_w = match r.trailing {
        Trailing::None => 0.0,
        Trailing::Chevron | Trailing::Check(_) | Trailing::Busy => dp::ICON + dp::MARGIN,
        Trailing::Radio(_) => dp::ICON + dp::MARGIN,
        Trailing::Switch(_) => dp::SWITCH_W + dp::MARGIN,
        Trailing::Value(v) => {
            let w = ui
                .painter()
                .layout_no_wrap(v.to_owned(), Type::BodyMedium.font(), t.on_surface_variant)
                .size()
                .x;
            w.min(width * 0.4) + dp::MARGIN
        }
    };
    // A value too long for the row's end (a large font, a long unit) goes under the title, as
    // its summary, rather than being cut.
    let (trailing, moved_value) = match r.trailing {
        Trailing::Value(v) if trail_w > width * 0.3 => (Trailing::None, Some(v)),
        t => (t, None),
    };
    let trail_w = if moved_value.is_some() { 0.0 } else { trail_w };
    let summary_text = match (r.summary, moved_value) {
        (Some(s), Some(v)) => Some(format!("{s} · {v}")),
        (None, Some(v)) => Some(v.to_owned()),
        (s, None) => s.map(str::to_owned),
    };
    let text_w = (width - lead - dp::MARGIN - trail_w).max(40.0);
    let ink = |c: Color32| if r.enabled { c } else { disabled(c) };
    let title_ink = if r.danger { t.error } else { t.on_surface };
    let title = layout(
        ui,
        r.title,
        Type::BodyLarge.font(),
        ink(title_ink),
        text_w,
        0,
    );
    let summary = summary_text.as_deref().map(|s| {
        layout(
            ui,
            s,
            Type::BodyMedium.font(),
            ink(t.on_surface_variant),
            text_w,
            0,
        )
    });
    let text_h = title.size().y + summary.as_ref().map_or(0.0, |s| s.size().y);
    let min = if summary.is_some() {
        dp::ROW_TWO
    } else {
        dp::ROW_ONE
    };
    let h = (text_h + 24.0).max(min);
    let sense = if r.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    let resp = ui.interact(rect, id, sense);
    if r.enabled {
        pressed(ui, rect, &resp, 0.0, t.on_surface);
    }
    let cy = rect.center().y;
    // A row of one or two lines has its icon in the middle; a taller one (a long text, a large
    // font) on its title's first line, as Material's three-line rows.
    let two_lines = Type::BodyLarge.line() + Type::BodyMedium.line();
    let icon_y = if text_h > two_lines + 1.0 {
        cy - text_h / 2.0 + Type::BodyLarge.line() / 2.0
    } else {
        cy
    };
    if let Some((uri, bytes)) = r.image {
        // 24 dp wide, a flag's 4:3 (18 dp tall), its corners softened, and a hairline round it
        // so a white flag keeps its edge on a light page.
        let c = pos2(start_x(rect, dp::MARGIN + lead_icon / 2.0), icon_y);
        let tall = if r.square { 1.0 } else { 0.75 };
        let at = Rect::from_center_size(c, vec2(lead_icon, lead_icon * tall));
        let tint = if r.enabled {
            Color32::WHITE
        } else {
            Color32::WHITE.gamma_multiply(0.38)
        };
        egui::Image::from_bytes(uri.to_owned(), bytes)
            .corner_radius(if r.square { 0.0 } else { 2.0 })
            .tint(tint)
            .paint_at(ui, at);
        if !r.square {
            ui.painter().rect_stroke(
                at,
                2.0,
                egui::Stroke::new(1.0, t.outline_variant),
                egui::StrokeKind::Inside,
            );
        }
    } else if let Some(i) = r.icon {
        let c = pos2(start_x(rect, dp::MARGIN + lead_icon / 2.0), icon_y);
        icon(
            ui.painter(),
            c,
            lead_icon,
            i,
            ink(t.on_surface_variant),
            1.8,
        );
    }
    let mut y = cy - text_h / 2.0;
    let x = start_x(rect, lead);
    let th = title.size().y;
    draw_from_start(ui, title, x, y);
    y += th;
    if let Some(s) = summary {
        draw_from_start(ui, s, x, y);
    }
    let end = end_x(rect, dp::MARGIN);
    let mid = |w: f32| pos2(if rtl() { end + w / 2.0 } else { end - w / 2.0 }, cy);
    match trailing {
        Trailing::None => {}
        Trailing::Chevron => icon(
            ui.painter(),
            mid(dp::ICON),
            dp::ICON,
            Ico::Chevron,
            ink(t.on_surface_variant),
            1.8,
        ),
        Trailing::Check(on) => {
            if on {
                icon(
                    ui.painter(),
                    mid(dp::ICON),
                    dp::ICON,
                    Ico::Check,
                    ink(t.primary),
                    2.2,
                );
            }
        }
        Trailing::Busy => spinner(ui, mid(dp::ICON), 10.0, t.primary),
        Trailing::Radio(on) => radio(ui, resp.id, mid(dp::ICON), on, r.enabled),
        Trailing::Switch(on) => {
            let track = from_end(end, cy - dp::SWITCH_H / 2.0, dp::SWITCH_W, dp::SWITCH_H);
            switch(
                ui,
                resp.id,
                track,
                on,
                r.enabled,
                resp.is_pointer_button_down_on(),
            );
        }
        Trailing::Value(v) => {
            let w = trail_w - dp::MARGIN;
            let g = label_galley(ui, v, Type::BodyMedium.font(), ink(t.on_surface_variant), w);
            let gh = g.size().y;
            let gx = if rtl() { end } else { end - g.size().x };
            ui.painter()
                .galley(pos2(gx, cy - gh / 2.0), g, Color32::WHITE);
        }
    }
    let speech = match (r.summary, r.trailing) {
        (Some(s), Trailing::Value(v)) => format!("{}, {s}, {v}", r.title),
        (Some(s), _) => format!("{}, {s}", r.title),
        (None, Trailing::Value(v)) => format!("{}, {v}", r.title),
        (None, _) => r.title.to_owned(),
    };
    let (role, on) = match r.trailing {
        Trailing::Switch(on) => (egui::Role::Switch, Some(on)),
        Trailing::Radio(on) => (egui::Role::RadioButton, Some(on)),
        Trailing::Check(on) => (egui::Role::ListItem, Some(on)),
        _ => (egui::Role::Button, None),
    };
    crate::winui::expose(&resp, role, &speech, r.enabled, on);
    resp
}

/// A switch's track at `track` (52 × 32 dp): on, the accent with a large thumb at its end;
/// off, an outline with a small one at its start; the thumb grows while pressed and slides.
pub fn switch(ui: &Ui, id: Id, track: Rect, on: bool, enabled: bool, down: bool) {
    let t = tones();
    let k = if reduced_motion() {
        f32::from(u8::from(on))
    } else {
        ui.ctx().animate_bool_with_time(id.with("switch"), on, 0.15)
    };
    let fade = |c: Color32| if enabled { c } else { disabled(c) };
    let p = ui.painter();
    let r = track.height() / 2.0;
    let fill = crate::derive::mix(t.container_highest, t.primary, k);
    p.rect_filled(track, r, fade(fill));
    if k < 0.999 {
        p.rect_stroke(
            track,
            r,
            egui::Stroke::new(2.0, fade(t.outline.gamma_multiply(1.0 - k))),
            egui::StrokeKind::Inside,
        );
    }
    let from = track.min.x + r;
    let to = track.max.x - r;
    let (a, b) = if rtl() { (to, from) } else { (from, to) };
    let cx = a + (b - a) * k;
    let radius = if down { 14.0 } else { 8.0 + 4.0 * k };
    let thumb = crate::derive::mix(t.outline, t.on_primary, k);
    p.circle_filled(pos2(cx, track.center().y), radius, fade(thumb));
    if k > 0.5 {
        // The check on the thumb while on.
        let c = pos2(cx, track.center().y);
        let s = egui::Stroke::new(2.0, fade(t.primary));
        p.line_segment([c + vec2(-4.0, 0.0), c + vec2(-1.0, 3.0)], s);
        p.line_segment([c + vec2(-1.0, 3.0), c + vec2(4.5, -3.5)], s);
    }
}

/// A radio button centred on `c`: a 20 dp ring, filled in the accent's dot when chosen.
pub fn radio(ui: &Ui, id: Id, c: Pos2, on: bool, enabled: bool) {
    let t = tones();
    let k = ui.ctx().animate_bool_with_time(id.with("radio"), on, 0.12);
    let col = if on { t.primary } else { t.on_surface_variant };
    let col = if enabled { col } else { disabled(col) };
    let p = ui.painter();
    p.circle_stroke(c, 9.0, egui::Stroke::new(2.0, col));
    if k > 0.0 {
        p.circle_filled(c, 5.0 * k, col);
    }
}

/// A check box centred on `c` (18 dp, Material's): an outline while off; MDM's blue with a tick
/// while on; with a dash while `mixed` (some of what it stands for is chosen: a folder with
/// some of its files). Its touch target is the caller's.
pub fn check_box(ui: &Ui, c: Pos2, on: bool, mixed: bool, enabled: bool) {
    let t = tones();
    let r = Rect::from_center_size(c, vec2(18.0, 18.0));
    let p = ui.painter();
    let ink = |col: Color32| if enabled { col } else { disabled(col) };
    if on || mixed {
        p.rect_filled(r, 2.0, ink(t.primary));
        let mark = egui::Stroke::new(2.0, t.on_primary);
        if mixed {
            p.line_segment([pos2(c.x - 5.0, c.y), pos2(c.x + 5.0, c.y)], mark);
        } else {
            p.line(
                vec![
                    pos2(c.x - 5.0, c.y + 0.5),
                    pos2(c.x - 1.5, c.y + 4.0),
                    pos2(c.x + 5.0, c.y - 3.5),
                ],
                mark,
            );
        }
    } else {
        p.rect_stroke(
            r.shrink(1.0),
            2.0,
            egui::Stroke::new(2.0, ink(t.on_surface_variant)),
            egui::StrokeKind::Middle,
        );
    }
}

/// A section's header in a list (Settings' groups): Title Small in the accent, 16 dp in.
pub fn section_header(ui: &mut Ui, text: &str) {
    let t = tones();
    let w = ui.available_width();
    let g = layout(
        ui,
        text,
        Type::TitleSmall.font(),
        t.primary,
        w - 2.0 * dp::MARGIN,
        0,
    );
    let h = 16.0 + g.size().y + 8.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    draw_from_start(ui, g, start_x(rect, dp::MARGIN), rect.min.y + 16.0);
    crate::winui::expose(&resp, egui::Role::Label, text, true, None);
}

/// A thin line between groups of rows, `inset` from the start.
pub fn divider(ui: &mut Ui, inset: f32) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover());
    let r = if rtl() {
        Rect::from_min_max(rect.min, pos2(rect.max.x - inset, rect.max.y))
    } else {
        Rect::from_min_max(pos2(rect.min.x + inset, rect.min.y), rect.max)
    };
    ui.painter().rect_filled(r, 0.0, tones().outline_variant);
}

// ---- buttons --------------------------------------------------------------------------------

/// A button's look.
///
/// The phone's colour rule (#2466, the website's "green by law"): MDM's green fills only an
/// action that starts or restarts a download ([`Style::Go`]: Start download, Download now, a
/// failed look-up's Try again), at most one a screen. A screen's other main action is MDM's
/// blue ([`Style::Primary`]: Move, Save, Get started, a dialog's OK), a deletion's red
/// ([`Style::Danger`]); what changes state back and forth (Pause and Resume all, a queue's
/// Start and Stop) is tonal, so it doesn't change colour as it changes what it does. Blue also
/// marks state and links: switches, checks and radios, a chosen chip, the navigation's
/// indicator, a focused field, section headers, text buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// The screen's one filled button when it isn't a download: MDM's blue.
    Primary,
    /// MDM's green: an action that starts a download.
    Go,
    /// A main action that deletes: the error colour's face.
    Danger,
    /// A secondary action, or one that toggles: a tonal face.
    Tonal,
    /// An outlined one.
    Outlined,
    /// Text only (a dialog's Cancel and OK).
    Text,
}

/// A button at `rect` (screen; 40 dp tall, its touch target 48), fully rounded. While `busy`,
/// it keeps its size and shows a spinner before its label (which then says what it does:
/// "Connecting…"), and takes no taps.
pub fn button(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    label: &str,
    style: Style,
    enabled: bool,
    busy: bool,
) -> Response {
    let t = tones();
    let hit = rect.expand2(vec2(0.0, ((dp::TOUCH - rect.height()) / 2.0).max(0.0)));
    let live = enabled && !busy;
    let resp = ui.interact(hit, id, if live { Sense::click() } else { Sense::hover() });
    let (fill, ink, edge) = match style {
        Style::Primary => (Some(t.primary), t.on_primary, None),
        Style::Go => (Some(t.go), t.on_go, None),
        Style::Danger => (Some(t.error), t.on_error, None),
        Style::Tonal => (Some(t.secondary_container), t.on_secondary_container, None),
        Style::Outlined => (None, t.primary, Some(t.outline)),
        Style::Text => (None, t.primary, None),
    };
    let r = rect.height() / 2.0;
    let p = ui.painter();
    let (fill, ink) = if enabled {
        (fill, ink)
    } else {
        (
            fill.map(|_| t.on_surface.gamma_multiply(0.12)),
            disabled(t.on_surface),
        )
    };
    if let Some(f) = fill {
        p.rect_filled(rect, r, f);
    }
    if let Some(e) = edge {
        p.rect_stroke(
            rect,
            r,
            egui::Stroke::new(1.0, if enabled { e } else { disabled(e) }),
            egui::StrokeKind::Inside,
        );
    }
    if live {
        pressed(ui, rect, &resp, r, ink);
    }
    let font = Type::LabelLarge.font();
    let spin = if busy { 18.0 + 8.0 } else { 0.0 };
    let room = rect.width() - 24.0 - spin;
    // A label too long for one line (a long language, a large font) wraps to two, centred,
    // never cut: the caller gives the button the height [`button_h`] says.
    let wraps = button_width(ui, label) - 48.0 > room;
    let g = if wraps {
        let mut job = egui::text::LayoutJob::simple(label.to_owned(), font, ink, room.max(40.0));
        job.wrap.max_rows = 2;
        job.halign = egui::Align::Center;
        ui.painter().layout_job(job)
    } else {
        label_galley(ui, label, font, ink, room)
    };
    let total = g.size().x + spin;
    let left = rect.center().x - total / 2.0;
    let gh = g.size().y;
    if busy {
        let sx = if rtl() {
            left + total - 9.0
        } else {
            left + 9.0
        };
        spinner(ui, pos2(sx, rect.center().y), 8.0, ink);
        ui.ctx().request_repaint();
    }
    // A wrapped label's galley is laid out around its centre line (`halign`).
    let gx = match (wraps, rtl()) {
        (true, _) => rect.center().x + if rtl() { -spin / 2.0 } else { spin / 2.0 },
        (false, true) => left,
        (false, false) => left + spin,
    };
    ui.painter()
        .galley(pos2(gx, rect.center().y - gh / 2.0), g, ink);
    crate::winui::expose(&resp, egui::Role::Button, label, live, None);
    resp
}

/// A folder as a person reads it on a phone: from the phone's storage, its parts parted by ›
/// (Download › MisterDownloadManager), on the adding pages' Save to rows.
pub fn shown_folder(path: &str) -> String {
    let p = path.trim().trim_end_matches('/');
    let rest = p
        .strip_prefix("/storage/emulated/0/")
        .or_else(|| p.strip_prefix("/sdcard/"))
        .unwrap_or(p);
    crate::i18n::ltr(
        &rest
            .split('/')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" › "),
    )
}

/// The height a [`button`] `width` wide needs for `label`: 40 dp, or more where the label
/// wraps to two lines (a long language, a large font).
pub fn button_h(ui: &Ui, label: &str, width: f32) -> f32 {
    if button_width(ui, label) <= width {
        return 40.0;
    }
    let mut job = egui::text::LayoutJob::simple(
        label.to_owned(),
        Type::LabelLarge.font(),
        Color32::WHITE,
        (width - 24.0).max(40.0),
    );
    job.wrap.max_rows = 2;
    (ui.painter().layout_job(job).size().y + 16.0).max(40.0)
}

/// The width a [`button`] with `label` needs (its padding 24 dp each side).
pub fn button_width(ui: &Ui, label: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(label.to_owned(), Type::LabelLarge.font(), Color32::WHITE)
        .size()
        .x
        + 48.0
}

/// An icon button: a 48 dp target centred on `c`, its icon 24 dp, a round state layer while
/// pressed; named `label` for a screen reader.
pub fn icon_button(
    ui: &mut Ui,
    c: Pos2,
    id: Id,
    ico: Ico,
    label: &str,
    color: Color32,
) -> Response {
    let rect = Rect::from_center_size(c, vec2(dp::TOUCH, dp::TOUCH));
    let resp = ui.interact(rect, id, Sense::click());
    if resp.is_pointer_button_down_on() {
        ui.painter().circle_filled(c, 20.0, state_layer(color));
    }
    icon(ui.painter(), c, dp::ICON, ico, color, 1.8);
    crate::winui::expose(&resp, egui::Role::Button, label, true, None);
    resp
}

/// A haptic tick (a switch, a long press, a primary action) where the phone gives one.
pub fn haptic() {
    #[cfg(any(target_os = "android", feature = "android-core"))]
    crate::android::haptic();
}

// ---- bars -----------------------------------------------------------------------------------

/// The top app bar's navigation button.
// Close is for a full-screen dialog's page (an editor), which the next parts use.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
    None,
    Back,
    Close,
}

/// What the top app bar's taps asked for.
#[derive(Default)]
pub struct BarOut {
    pub nav: bool,
    pub action: Option<usize>,
}

/// What a top app bar shows ([`app_bar`]).
#[derive(Clone, Copy)]
pub struct Bar<'a> {
    pub title: &'a str,
    pub nav: Nav,
    /// Its actions' icons and names, from the end.
    pub actions: &'a [(Ico, &'a str)],
    /// The page under it is scrolled: its surface is tinted.
    pub scrolled: bool,
    /// The page's work goes on: its indeterminate bar.
    pub busy: bool,
}

/// The small top app bar at `rect` (screen, 64 dp tall): its navigation button, its title
/// (Title Large, cut to fit), up to three actions at its end, the surface tinted once the page
/// under it is `scrolled`, and while `busy` the page's indeterminate bar along its bottom
/// ([`linear_busy`], through [`gate`]).
pub fn app_bar(ui: &mut Ui, rect: Rect, id: Id, bar: &Bar) -> BarOut {
    let Bar {
        title,
        nav,
        actions,
        scrolled,
        busy,
    } = *bar;
    let t = tones();
    let mut out = BarOut::default();
    let fill = if scrolled { t.container } else { t.surface };
    ui.painter().rect_filled(rect, 0.0, fill);
    let cy = rect.center().y;
    let mut x0 = dp::MARGIN;
    if nav != Nav::None {
        let c = pos2(start_x(rect, 4.0 + dp::TOUCH / 2.0), cy);
        let (ico, label) = if nav == Nav::Back {
            (Ico::Back, crate::i18n::t("Back"))
        } else {
            (Ico::Close, crate::i18n::t("Close"))
        };
        out.nav = icon_button(ui, c, id.with("nav"), ico, label, t.on_surface).clicked();
        x0 = 4.0 + dp::TOUCH + 4.0;
    }
    for (k, (ico, label)) in actions.iter().enumerate() {
        let c = pos2(
            end_x(rect, 4.0 + dp::TOUCH / 2.0 + dp::TOUCH * k as f32),
            cy,
        );
        if icon_button(ui, c, id.with(("act", k)), *ico, label, t.on_surface).clicked() {
            out.action = Some(k);
        }
    }
    let x1 = 4.0 + dp::TOUCH * actions.len() as f32 + if actions.is_empty() { 12.0 } else { 4.0 };
    let g = layout(
        ui,
        title,
        Type::TitleLarge.font_capped(1.5),
        t.on_surface,
        rect.width() - x0 - x1,
        1,
    );
    let gh = g.size().y;
    draw_from_start(ui, g, start_x(rect, x0), cy - gh / 2.0);
    let r = ui.interact(rect, id.with("title"), Sense::hover());
    crate::winui::expose(&r, egui::Role::Label, title, true, None);
    if gate(ui.ctx(), id.with("busy"), busy) {
        let bar = Rect::from_min_max(pos2(rect.min.x, rect.max.y - 4.0), rect.max);
        linear_busy(ui, bar, t.primary, t.progress_track);
    }
    out
}

/// A destination of the [`nav_bar`]: its icon and its label.
pub struct Dest<'a> {
    pub icon: Ico,
    pub label: &'a str,
}

/// The navigation bar at `rect` (screen, 80 dp tall over the gesture area it is drawn into):
/// each destination's icon in its indicator (64 × 32 dp, in the secondary container's tone when
/// chosen) over its label (Label Medium, always shown). The destination a tap asks for.
pub fn nav_bar(ui: &mut Ui, rect: Rect, id: Id, dests: &[Dest], chosen: usize) -> Option<usize> {
    let t = tones();
    ui.painter().rect_filled(rect, 0.0, t.container_low);
    let w = rect.width() / dests.len().max(1) as f32;
    let mut picked = None;
    for (k, d) in dests.iter().enumerate() {
        // The first destination at the reading's start.
        let i = if rtl() { dests.len() - 1 - k } else { k };
        let cell = Rect::from_min_size(
            pos2(rect.min.x + w * i as f32, rect.min.y),
            vec2(w, dp::NAV),
        );
        let resp = ui.interact(cell, id.with(k), Sense::click());
        let on = k == chosen;
        let pill_c = pos2(cell.center().x, cell.min.y + 12.0 + 16.0);
        let grow = ui
            .ctx()
            .animate_bool_with_time(id.with(("pill", k)), on, 0.2);
        let p = ui.painter();
        if grow > 0.0 {
            p.rect_filled(
                Rect::from_center_size(pill_c, vec2(64.0 * (0.5 + 0.5 * grow), 32.0)),
                16.0,
                t.secondary_container.gamma_multiply(grow),
            );
        }
        if resp.is_pointer_button_down_on() {
            p.rect_filled(
                Rect::from_center_size(pill_c, vec2(64.0, 32.0)),
                16.0,
                state_layer(t.on_surface),
            );
        }
        let ink = if on {
            t.on_surface
        } else {
            t.on_surface_variant
        };
        icon(p, pill_c, dp::ICON, d.icon, ink, if on { 2.2 } else { 1.8 });
        // Its label whole (a long language at a large font: "Warteschlangen"): smaller, down
        // to the font's own size, and on two lines if it still doesn't fit; never cut.
        let room = w - 8.0;
        let mut font = Type::LabelMedium.font_capped(1.3);
        let wide = ui
            .painter()
            .layout_no_wrap(d.label.to_owned(), font.clone(), ink)
            .size()
            .x;
        if wide > room {
            let least = Type::LabelMedium.font_capped(1.0).size;
            font.size = (font.size * room / wide).max(least);
        }
        let mut job = egui::text::LayoutJob::simple(d.label.to_owned(), font, ink, room);
        job.wrap.max_rows = 2;
        job.halign = egui::Align::Center;
        let g = ui.painter().layout_job(job);
        let gy = pill_c.y + 16.0 + 4.0;
        ui.painter()
            .galley_with_override_text_color(pos2(cell.center().x, gy), g, ink);
        crate::winui::expose(&resp, egui::Role::Tab, d.label, true, Some(on));
        if resp.clicked() && !on {
            picked = Some(k);
        }
    }
    picked
}

// ---- loaders --------------------------------------------------------------------------------

/// When a loader for `id` is shown, given whether its work is `busy` now: not before it has been
/// waited for 300 ms (a quicker answer flashes nothing), and, once shown, for at least 500 ms
/// (no blink when the answer comes just after). Asks for the frames it needs.
pub fn gate(ctx: &egui::Context, id: Id, busy: bool) -> bool {
    const DELAY: f64 = 0.3;
    const AT_LEAST: f64 = 0.5;
    let now = ctx.input(|i| i.time);
    let key = id.with("kit-gate");
    // (busy since, shown since)
    let (since, shown) = ctx
        .data(|d| d.get_temp::<(Option<f64>, Option<f64>)>(key))
        .unwrap_or((None, None));
    let since = if busy { since.or(Some(now)) } else { None };
    let shown = match (since, shown) {
        (_, Some(s)) if !busy && now - s >= AT_LEAST => None,
        (_, Some(s)) => Some(s),
        (Some(b), None) if now - b >= DELAY => Some(now),
        _ => None,
    };
    if since.is_some() && shown.is_none() {
        let wait = (DELAY - (now - since.unwrap_or(now))).max(0.0);
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait + 0.01));
    }
    if let (Some(s), false) = (shown, busy) {
        let wait = (AT_LEAST - (now - s)).max(0.0);
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait + 0.01));
    }
    if since.is_none() && shown.is_none() {
        ctx.data_mut(|d| d.remove::<(Option<f64>, Option<f64>)>(key));
    } else {
        ctx.data_mut(|d| d.insert_temp(key, (since, shown)));
    }
    shown.is_some()
}

/// The time the loaders move with: the context's (they stand still with animations off).
fn clock(ui: &Ui) -> f64 {
    if reduced_motion() {
        0.0
    } else {
        ui.ctx().request_repaint();
        ui.input(|i| i.time)
    }
}

/// An indeterminate linear bar at `rect` (4 dp tall): work going on with nothing measured, two
/// segments running along the track, from the reading's start.
pub fn linear_busy(ui: &Ui, rect: Rect, color: Color32, track: Color32) {
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, rect.height() / 2.0, track);
    let t = (clock(ui) / 1.8).fract() as f32;
    let w = rect.width();
    // Two segments, as Material's: a long one, then a short one chasing it.
    let seg = |head: f32, tail: f32| {
        let (a, b) = (tail.clamp(0.0, 1.0) * w, head.clamp(0.0, 1.0) * w);
        if b - a < 1.0 {
            return;
        }
        let r = if rtl() {
            Rect::from_min_max(
                pos2(rect.max.x - b, rect.min.y),
                pos2(rect.max.x - a, rect.max.y),
            )
        } else {
            Rect::from_min_max(
                pos2(rect.min.x + a, rect.min.y),
                pos2(rect.min.x + b, rect.max.y),
            )
        };
        p.rect_filled(r, rect.height() / 2.0, color);
    };
    let ease = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    if reduced_motion() {
        seg(0.4, 0.0);
        return;
    }
    seg(ease(t / 0.75) * 1.3, ease((t - 0.25) / 0.75) * 1.3 - 0.1);
    let t2 = (t + 0.5).fract();
    seg(ease(t2 / 0.6) * 1.2, ease((t2 - 0.35) / 0.65) * 1.2);
}

/// A determinate bar at `rect` (4 dp tall): `frac` of real, measured progress, from the
/// reading's start, with a gap before the track's rest and a stop mark at its end.
pub fn progress(ui: &Ui, rect: Rect, frac: f32, color: Color32, track: Color32) {
    let p = ui.painter();
    let f = frac.clamp(0.0, 1.0);
    let w = rect.width() * f;
    let h = rect.height();
    let r = h / 2.0;
    let gap = if f > 0.0 && f < 1.0 { 4.0 } else { 0.0 };
    let span = |a: f32, b: f32| {
        if rtl() {
            Rect::from_min_max(
                pos2(rect.max.x - b, rect.min.y),
                pos2(rect.max.x - a, rect.max.y),
            )
        } else {
            Rect::from_min_max(
                pos2(rect.min.x + a, rect.min.y),
                pos2(rect.min.x + b, rect.max.y),
            )
        }
    };
    if w + gap < rect.width() {
        p.rect_filled(span(w + gap, rect.width()), r, track);
        // The stop mark: where the bar ends.
        let c = if rtl() {
            pos2(rect.min.x + r, rect.center().y)
        } else {
            pos2(rect.max.x - r, rect.center().y)
        };
        p.circle_filled(c, r * 0.8, color);
    }
    if w > 0.5 {
        p.rect_filled(span(0.0, w), r, color);
    }
}

/// A circular indeterminate spinner centred on `c`, `radius` dp: an arc that turns, growing and
/// shrinking.
pub fn spinner(ui: &Ui, c: Pos2, radius: f32, color: Color32) {
    let t = clock(ui) as f32;
    let turn = t * std::f32::consts::TAU / 1.4;
    let sweep = if reduced_motion() {
        4.2
    } else {
        1.0 + 3.6 * (0.5 - 0.5 * (t * std::f32::consts::TAU / 1.4).cos())
    };
    let n = 28;
    let pts: Vec<Pos2> = (0..=n)
        .map(|k| {
            let a = turn + sweep * k as f32 / n as f32 - std::f32::consts::FRAC_PI_2;
            c + vec2(a.cos(), a.sin()) * radius
        })
        .collect();
    ui.painter().add(egui::Shape::line(
        pts,
        egui::Stroke::new((radius / 4.0).max(2.0), color),
    ));
}

/// A skeleton's shape at `rect`: the shape of what is loading, in a neutral tone, with a slow
/// shimmer passing over it (1.2 s; none with animations off). `corner` rounds it.
pub fn skeleton(ui: &Ui, rect: Rect, corner: f32) {
    let t = tones();
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, corner, t.container_highest);
    if reduced_motion() {
        return;
    }
    // The shimmer: a soft band crossing the whole screen's width, the same for every shape so
    // a list's rows shimmer together.
    let screen = ui.ctx().content_rect();
    let k = (clock(ui) / 1.2).fract() as f32;
    let band = screen.width() * 0.45;
    let x = screen.min.x - band + (screen.width() + 2.0 * band) * k;
    let x = if rtl() {
        screen.max.x - (x - screen.min.x)
    } else {
        x
    };
    let hi = crate::derive::mix(t.container_highest, t.surface, 0.6);
    let steps = 12;
    for s in 0..steps {
        let f = s as f32 / steps as f32;
        let a = (std::f32::consts::PI * f).sin();
        let seg = Rect::from_min_max(
            pos2(x - band / 2.0 + band * f, rect.min.y),
            pos2(
                x - band / 2.0 + band * (f + 1.0 / steps as f32) + 0.5,
                rect.max.y,
            ),
        );
        let seg = seg.intersect(rect);
        if seg.is_positive() {
            p.rect_filled(seg, 0.0, hi.gamma_multiply(a * 0.9));
        }
    }
}

/// A skeleton row as tall as a two-line [`row`] (with an icon's tile at its start when `tile`),
/// allocated where `ui` lays out next: a list being loaded draws a few of them.
pub fn skeleton_row(ui: &mut Ui, tile: bool) {
    let w = ui.available_width();
    let h = Type::BodyLarge.line() + Type::BodyMedium.line() + 24.0;
    let h = h.max(dp::ROW_TWO);
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let mut x = dp::MARGIN;
    if tile {
        let r = from_start(
            start_x(rect, dp::MARGIN),
            rect.center().y - 20.0,
            40.0,
            40.0,
        );
        skeleton(ui, r, 8.0);
        x += 40.0 + dp::MARGIN;
    }
    let text_w = w - x - dp::MARGIN;
    let l1 = Type::BodyLarge.line();
    let y = rect.center().y - (l1 + Type::BodyMedium.line()) / 2.0;
    skeleton(
        ui,
        from_start(start_x(rect, x), y + l1 * 0.2, text_w * 0.7, l1 * 0.6),
        4.0,
    );
    skeleton(
        ui,
        from_start(
            start_x(rect, x),
            y + l1 + 3.0,
            text_w * 0.45,
            Type::BodyMedium.line() * 0.6,
        ),
        4.0,
    );
}

/// What a download is doing before it has anything to measure: the words its row, its page and
/// its button say while it waits, in place of a size or a percentage it doesn't have yet. The
/// engine and the helpers name their stage with this (the row's status reads it); nothing says
/// Downloading, a size or Complete before it is true.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Its address being reached (the first answer not in yet).
    Connecting,
    /// A video page being read (yt-dlp looking the video up).
    GettingVideo,
    /// A video whose page is read: its streams chosen, its first connection made.
    StartingVideo,
    /// A magnet link's torrent being asked of its peers.
    GettingTorrentInfo,
    /// Waiting for its queue to give it a place.
    WaitingForQueue,
    /// The video tools being installed for its first video.
    InstallingTools,
    /// Its parts being joined (a video's sound and picture).
    Merging,
    /// Its last steps after the last byte (checks, moving, extracting).
    Finishing,
}

impl Stage {
    pub const ALL: [Stage; 8] = [
        Stage::Connecting,
        Stage::GettingVideo,
        Stage::StartingVideo,
        Stage::GettingTorrentInfo,
        Stage::WaitingForQueue,
        Stage::InstallingTools,
        Stage::Merging,
        Stage::Finishing,
    ];

    /// Its words, in the interface's language.
    pub fn label(self) -> &'static str {
        use crate::i18n::t;
        match self {
            Stage::Connecting => t("Connecting..."),
            // i18n: a download's stage on the phone while a video page is read
            Stage::GettingVideo => t("Getting the video..."),
            // i18n: a video download's status once its page is read, while the video tool chooses its streams and the first connection is made, before any byte comes
            Stage::StartingVideo => t("Starting the video's download…"),
            // i18n: a download's stage on the phone while a magnet link's torrent is asked of its peers
            Stage::GettingTorrentInfo => t("Getting torrent info..."),
            // i18n: a download's stage on the phone while it waits for its queue
            Stage::WaitingForQueue => t("Waiting for the queue..."),
            // i18n: a download's stage on the phone while the video tools are installed for its first video
            Stage::InstallingTools => t("Installing the video tools..."),
            // i18n: a download's stage on the phone while a video's sound and picture are joined
            Stage::Merging => t("Merging..."),
            // i18n: a download's stage on the phone after its last byte (checks, moving the file)
            Stage::Finishing => t("Finishing..."),
        }
    }
}

// ---- sheets and dialogs ---------------------------------------------------------------------

/// How far an opening (`id`'s, counted from the first frame it is drawn in after one it wasn't)
/// has come, 0 to 1, eased out over `secs`; 1 at once with animations off.
pub fn opening(ctx: &egui::Context, id: Id, secs: f64) -> f32 {
    if reduced_motion() {
        return 1.0;
    }
    let pass = ctx.cumulative_pass_nr();
    let key = id.with("kit-opening");
    let secs = secs * motion_scale();
    let t = motion_clock(ctx, key, pass).map_or(0.0, |dt| (dt / secs).clamp(0.0, 1.0) as f32);
    if t < 1.0 {
        ctx.request_repaint();
    }
    // Material's emphasized deceleration, close enough: fast, then settling.
    1.0 - (1.0 - t).powi(4)
}

/// The time a motion (kept at `key`) has run, None in its first frame. It starts counting at its
/// second frame, not its first: the first frame of a page can take long to draw (the language
/// page loads every script's font), and counted from before it, the motion was over before
/// anything of it showed. A motion not drawn in the frame before starts again.
fn motion_clock(ctx: &egui::Context, key: Id, pass: u64) -> Option<f64> {
    let now = ctx.input(|i| i.time);
    let since = match ctx.data(|d| d.get_temp::<(f64, u64)>(key)) {
        // Its first frame marked it NaN: the clock starts now.
        Some((since, last)) if last + 1 >= pass && since.is_nan() => now,
        Some((since, last)) if last + 1 >= pass => since,
        _ => f64::NAN,
    };
    ctx.data_mut(|d| d.insert_temp(key, (since, pass)));
    (!since.is_nan()).then_some(now - since)
}

/// `id`'s opening counted as done: a page shown again under one that went back (it was there all
/// along; only what was over it moves), never pushed in a second time.
pub fn opened(ctx: &egui::Context, id: Id) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(id.with("kit-opening"), (f64::NEG_INFINITY, pass)));
}

/// How long a page takes to go back out (seconds): its push reversed, a little quicker, as
/// Android's pages do.
pub const PAGE_BACK: f64 = 0.2;

/// A page going back (`id`'s): how far it has gone, 0 to 1, eased in over [`PAGE_BACK`]; None
/// while it isn't going. `start` starts it (once; a page already going keeps its time). It goes
/// on only while it is drawn every frame: a page no longer drawn forgets it. 1 at once with
/// animations off.
pub fn leaving(ctx: &egui::Context, id: Id, start: bool) -> Option<f32> {
    let key = id.with("kit-leaving");
    let pass = ctx.cumulative_pass_nr();
    let going = ctx
        .data(|d| d.get_temp::<(f64, u64)>(key))
        .is_some_and(|(_, last)| last + 1 >= pass);
    if !going && !start {
        ctx.data_mut(|d| d.remove::<(f64, u64)>(key));
        return None;
    }
    let dt = motion_clock(ctx, key, pass);
    if reduced_motion() {
        return Some(1.0);
    }
    let secs = PAGE_BACK * motion_scale();
    let t = dt.map_or(0.0, |dt| (dt / secs).clamp(0.0, 1.0) as f32);
    if t < 1.0 {
        ctx.request_repaint();
    }
    // Material's emphasized acceleration, close enough: slow, then away.
    Some(t * t * t)
}

/// `id`'s going back forgotten (it has gone).
pub fn left(ctx: &egui::Context, id: Id) {
    ctx.data_mut(|d| d.remove::<(f64, u64)>(id.with("kit-leaving")));
}

/// Where a pushed page is drawn and how opaque (Material's shared axis along the reading): it
/// comes in from `share` of `width` on the trailing side (the right; the left in right to
/// left), fading in, as `shown` goes 0 to 1; going back, as `gone` goes 0 to 1, it does the
/// same in reverse, out to the trailing side. The x offset and the opacity.
pub fn push_motion(width: f32, share: f32, shown: f32, gone: f32) -> (f32, f32) {
    let away = (1.0 - shown).max(gone).clamp(0.0, 1.0);
    let dx = width * share * away;
    (if rtl() { -dx } else { dx }, 1.0 - away)
}

/// The screen's room for what floats over a page (sheets, dialogs, the snackbar), and the
/// insets of the system's bars and the keyboard around it.
pub fn room(ctx: &egui::Context) -> Rect {
    ctx.content_rect()
}

/// A modal bottom sheet over the whole screen: the page dimmed behind it (a tap there closes
/// it, as Back does), its top corners 28 dp round, a drag handle, an optional title, then
/// `body`, scrolled when it is taller than the room. Returns the body's answer and whether it was
/// dismissed (the scrim tapped, the sheet dragged down, Back).
pub fn sheet<R>(
    ctx: &egui::Context,
    id: Id,
    title: Option<&str>,
    body: impl FnOnce(&mut Ui) -> R,
) -> (R, bool) {
    let (r, (), closed) = sheet_with_footer(ctx, id, title, body, 0.0, |_, _| ());
    (r, closed)
}

/// What floats over the app's pages this frame (a kit sheet, dialog or page): Back closes it
/// instead of sending the app to the background (`android.rs`'s Back, `phone_overlay`).
pub fn floating(ctx: &egui::Context) -> bool {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<u64>(floating_key()))
        .is_some_and(|at| at + 1 >= pass)
}

fn floating_key() -> Id {
    Id::unique("phonekit-floating")
}

/// A sheet, dialog or page of the kit is drawn this frame ([`floating`]).
fn float(ctx: &egui::Context) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(floating_key(), pass));
}

/// A [`sheet`] with a footer `footer_h` dp tall that stays at its bottom, above the system's
/// bars, while the body scrolls under it (its main action: a full-width button always in
/// reach). `footer` draws in its rect (screen); a hairline parts it from the body. Returns the
/// body's answer, the footer's, and whether it was dismissed (the scrim tapped, the sheet
/// dragged down, Back).
pub fn sheet_with_footer<R, F>(
    ctx: &egui::Context,
    id: Id,
    title: Option<&str>,
    body: impl FnOnce(&mut Ui) -> R,
    footer_h: f32,
    footer: impl FnOnce(&mut Ui, Rect) -> F,
) -> (R, F, bool) {
    float(ctx);
    let t = tones();
    let room = room(ctx);
    let screen = ctx.viewport_rect();
    let shown = opening(ctx, id, 0.3);
    // Back (Escape, `android.rs`) closes the sheet, not the page or the window under it.
    let back = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    // Its height from the last frame (its contents'), at most 90 % of the room.
    let hkey = id.with("kit-sheet-h");
    let want: f32 = ctx
        .data(|d| d.get_temp(hkey))
        .unwrap_or(room.height() * 0.5);
    let height = want.min(room.height() * 0.9);
    // Dragged down by its handle: followed, and let go far enough it closes.
    let dkey = id.with("kit-sheet-drag");
    let drag: f32 = ctx.data(|d| d.get_temp(dkey)).unwrap_or(0.0);
    let top = room.max.y - height * shown + drag.max(0.0);
    // Over the page it opened from, whatever was tapped on that page last (egui raises the
    // area a tap lands in, which put the page over a sheet opened from one of its buttons).
    ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, id));
    egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .movable(false)
        .constrain(false)
        .show(ctx, |ui| {
            ui.set_min_size(screen.size());
            let scrim = ui.interact(screen, id.with("scrim"), Sense::click());
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_black_alpha((82.0 * shown) as u8));
            // Under the gesture bar too: the sheet's face reaches the screen's bottom.
            let panel = Rect::from_min_max(pos2(room.min.x, top), pos2(room.max.x, screen.max.y));
            let corners = egui::CornerRadius {
                nw: dp::SHEET_CORNER as u8,
                ne: dp::SHEET_CORNER as u8,
                sw: 0,
                se: 0,
            };
            ui.painter().rect_filled(panel, corners, t.container);
            let face = ui.interact(panel, id.with("face"), Sense::click());
            let name = title.unwrap_or_default().to_owned();
            face.widget_info(move || egui::WidgetInfo::labeled(egui::Role::Dialog, true, &name));
            // The handle (32 × 4 in a 48 dp area that drags the sheet).
            let handle_area = Rect::from_min_size(panel.min, vec2(panel.width(), dp::TOUCH));
            let h = ui.interact(handle_area, id.with("handle"), Sense::drag());
            let mut drag = drag;
            if h.dragged() {
                drag = (drag + h.drag_delta().y).max(0.0);
            }
            let mut dismissed = back;
            if h.drag_stopped() {
                if drag > height * 0.3 {
                    dismissed = true;
                }
                drag = 0.0;
            }
            ctx.data_mut(|d| d.insert_temp(dkey, drag));
            ui.painter().rect_filled(
                Rect::from_center_size(pos2(panel.center().x, panel.min.y + 22.0), vec2(32.0, 4.0)),
                2.0,
                t.on_surface_variant.gamma_multiply(0.4),
            );
            let mut y = panel.min.y + 36.0;
            if let Some(title) = title {
                let g = layout(
                    ui,
                    title,
                    Type::TitleLarge.font(),
                    t.on_surface,
                    panel.width() - 2.0 * 24.0,
                    0,
                );
                let gh = g.size().y;
                draw_from_start(ui, g, start_x(panel, 24.0), y);
                y += gh + 16.0;
            }
            let head = y - panel.min.y;
            // The footer's room is kept even when the sheet is low (dragged, opening).
            let bottom = room.max.y.min(panel.min.y + height.max(head + footer_h));
            let inner = Rect::from_min_max(
                pos2(panel.min.x, y),
                pos2(panel.max.x, (bottom - footer_h).max(y)),
            );
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
            child.set_clip_rect(inner.intersect(ui.clip_rect()));
            let mut content_h = 0.0;
            let out = crate::phonekit::scroll(
                &mut child,
                egui::Id::unique(id.with("scroll")),
                egui::ScrollArea::vertical()
                    .id_salt(id.with("scroll"))
                    .auto_shrink([false, true]),
                |ui| {
                    let r = body(ui);
                    ui.add_space(16.0);
                    content_h = ui.min_rect().height();
                    r
                },
            )
            .inner;
            ctx.data_mut(|d| d.insert_temp(hkey, head + content_h + footer_h));
            // The footer: on the sheet's face, under a hairline the body scrolls beneath.
            let foot =
                Rect::from_min_max(pos2(panel.min.x, inner.max.y), pos2(panel.max.x, bottom));
            if footer_h > 0.0 {
                ui.painter().rect_filled(foot, 0.0, t.container);
                ui.painter().hline(
                    foot.x_range(),
                    foot.min.y,
                    egui::Stroke::new(1.0, t.outline_variant),
                );
            }
            let mut foot_ui = ui.new_child(egui::UiBuilder::new().max_rect(foot));
            foot_ui.set_clip_rect(foot.intersect(ui.clip_rect()));
            let foot_out = footer(&mut foot_ui, foot);
            let outside = scrim.clicked()
                && !scrim
                    .interact_pointer_pos()
                    .is_some_and(|p| panel.contains(p));
            (out, foot_out, dismissed || outside)
        })
        .inner
}

// ---- fields and forms -----------------------------------------------------------------------

/// What a [`field`] did this frame.
pub struct FieldOut {
    pub changed: bool,
    /// The keyboard's action key (Enter, Go, Done) while it had the keys.
    pub submitted: bool,
    pub response: Response,
}

/// What an [`outlined`] field is beside its text.
#[derive(Clone, Copy, Debug, Default)]
pub struct FieldLook<'a> {
    /// The soft keyboard it asks for.
    pub keyboard: Keyboard,
    /// Hides what is typed.
    pub secret: bool,
    /// Shown in the empty box.
    pub hint: &'a str,
    /// The outline and the label in the error colour (the message itself is the caller's,
    /// under the box).
    pub error: bool,
    /// Lines of text (1: one line; more: Enter starts a new line, the box grows with its text).
    pub rows: usize,
    /// A text button inside the box at its end (Add a link's Paste).
    pub action: Option<&'a str>,
    /// A unit after the text, inside the box (KB/s).
    pub suffix: Option<&'a str>,
}

/// What an [`outlined`] field did this frame.
pub struct OutlinedOut {
    pub response: Response,
    /// Its [`FieldLook::action`] was tapped.
    pub action: bool,
}

/// Material 3's outlined text field at `fbox` (screen), the one text field of the phone (#2466):
/// the outline 1 dp in the outline colour, 2 dp in the accent while it has the keys, in the
/// error colour with an error; `label` on its top edge, the outline cut round it (no fill, so
/// it sits on a page or a sheet alike), in the accent while focused; the text in Body Large;
/// a unit and a text button at its end when asked. `edit_id` is egui's text box's id (focus is
/// asked by it). The whole box gives it the keys.
pub fn outlined(
    ui: &mut Ui,
    fbox: Rect,
    id: Id,
    edit_id: Id,
    label: Option<&str>,
    text: &mut String,
    look: &FieldLook,
) -> OutlinedOut {
    let t = tones();
    let focused = ui.ctx().memory(|m| m.has_focus(edit_id));
    let accent = if look.error {
        t.error
    } else if focused {
        t.primary
    } else {
        t.outline
    };
    let stroke = egui::Stroke::new(if focused || look.error { 2.0 } else { 1.0 }, accent);
    // The label on the top edge, from the reading's start 12 dp in, with 4 dp of room each side.
    let gap = label.map(|label| {
        let lg = label_galley(
            ui,
            label,
            Type::BodySmall.font(),
            if look.error {
                t.error
            } else if focused {
                t.primary
            } else {
                t.on_surface_variant
            },
            fbox.width() - 32.0,
        );
        let (lw, lh) = (lg.size().x, lg.size().y);
        let lx = if rtl() {
            fbox.max.x - 12.0 - 4.0 - lw
        } else {
            fbox.min.x + 12.0 + 4.0
        };
        ui.painter()
            .galley(pos2(lx, fbox.min.y - lh / 2.0), lg, t.on_surface_variant);
        (lx - 4.0, lx + lw + 4.0)
    });
    notched_outline(ui.painter(), fbox, 4.0, stroke, gap);
    // The end's parts: the action (a text button), else a unit.
    let action_w = look.action.map_or(0.0, |a| button_width(ui, a) - 16.0);
    let suffix_g = look
        .suffix
        .map(|u| label_galley(ui, u, Type::BodyLarge.font(), t.on_surface_variant, 120.0));
    let end_w = if look.action.is_some() {
        4.0 + action_w + 4.0
    } else {
        suffix_g.as_ref().map_or(16.0, |g| 16.0 + g.size().x + 12.0)
    };
    let lines = if look.rows > 1 {
        text.lines().count().max(look.rows)
    } else {
        1
    };
    let (x0, x1) = if rtl() {
        (fbox.min.x + end_w, fbox.max.x - 16.0)
    } else {
        (fbox.min.x + 16.0, fbox.max.x - end_w)
    };
    let text_at = if look.rows > 1 {
        Rect::from_min_max(pos2(x0, fbox.min.y + 12.0), pos2(x1, fbox.max.y - 12.0))
    } else {
        Rect::from_min_max(pos2(x0, fbox.min.y), pos2(x1, fbox.max.y))
    };
    let edit = if look.rows > 1 {
        egui::TextEdit::multiline(text).desired_rows(lines)
    } else {
        egui::TextEdit::singleline(text)
    };
    let edit = edit
        .font(Type::BodyLarge.font())
        .text_color(t.on_surface)
        .frame(egui::Frame::NONE)
        .password(look.secret)
        .hint_text(
            egui::RichText::new(look.hint)
                .font(Type::BodyLarge.font())
                .color(t.on_surface_variant),
        )
        // An address, a number or a password reads left to right in every language.
        .align(egui::Align2([
            if rtl() && look.keyboard == Keyboard::Text && !look.secret {
                egui::Align::RIGHT
            } else {
                egui::Align::LEFT
            },
            egui::Align::Center,
        ]))
        .id(edit_id);
    let mut drawn = None;
    let mut response = ui.put(text_at, |ui: &mut Ui| {
        let out = edit.show(ui);
        drawn = Some((out.galley, out.galley_pos));
        out.response.response
    });
    // The whole box gives it the keys, not only its text's line. Over the text too: a tap on
    // an egui text box ends the keyboard's composition (egui's IME interrupt), which on Android
    // hides and shows the soft keyboard again (it jumped, and a held Delete stopped). The
    // cursor moves with the keyboard's own gestures instead (android.rs, `typed_events`).
    let box_r = if rtl() {
        Rect::from_min_max(pos2(fbox.min.x + end_w, fbox.min.y), fbox.max)
    } else {
        Rect::from_min_max(fbox.min, pos2(fbox.max.x - end_w, fbox.max.y))
    };
    let box_resp = ui.interact(box_r, id.with("kit-field-box"), Sense::click());
    if box_resp.clicked() {
        response.request_focus();
    }
    // A long press or a double tap selects, as Android's fields do (#2556); not a password's.
    if !look.secret
        && let Some((mut galley, origin)) = drawn
        && crate::phonesel::selectable(
            ui,
            crate::phonesel::Selectable {
                id: edit_id,
                galley: &mut galley,
                origin,
                touch: &box_resp,
            },
            crate::phonesel::Text::Field {
                text,
                edit: edit_id,
                lines: look.rows > 1,
            },
        )
    {
        response.mark_changed();
    }
    if let Some(g) = suffix_g {
        let gw = g.size().x;
        let gx = if rtl() {
            fbox.min.x + 16.0
        } else {
            fbox.max.x - 16.0 - gw
        };
        let gh = g.size().y;
        ui.painter().galley(
            pos2(gx, fbox.center().y - gh / 2.0),
            g,
            t.on_surface_variant,
        );
    }
    let mut action = false;
    if let Some(a) = look.action {
        let h = 40.0;
        let at = from_end(end_x(fbox, 4.0), fbox.center().y - h / 2.0, action_w, h);
        action = button(
            ui,
            at,
            id.with("kit-field-action"),
            a,
            Style::Text,
            true,
            false,
        )
        .clicked();
    }
    if response.has_focus() {
        want_keyboard(look.keyboard);
        if !look.secret {
            report_text(edit_id, text);
        }
    }
    if let Some(label) = label {
        crate::winui::name(&response, label);
    }
    OutlinedOut { response, action }
}

/// `r`'s rounded outline with the stretch of its top edge between screen x `gap.0` and `gap.1`
/// left open (an outlined field's label sits there): the same outline drawn three times, each
/// clipped to the part around the gap, so whatever is under the field shows through it.
fn notched_outline(
    p: &egui::Painter,
    r: Rect,
    corner: f32,
    stroke: egui::Stroke,
    gap: Option<(f32, f32)>,
) {
    let Some((a, b)) = gap else {
        p.rect_stroke(r, corner, stroke, egui::StrokeKind::Inside);
        return;
    };
    let wide = r.expand(4.0);
    let parts = [
        Rect::from_min_max(wide.min, pos2(a, wide.max.y)),
        Rect::from_min_max(pos2(b, wide.min.y), wide.max),
        Rect::from_min_max(pos2(a, r.min.y + stroke.width + 1.0), pos2(b, wide.max.y)),
    ];
    for clip in parts {
        p.with_clip_rect(clip.intersect(p.clip_rect())).rect_stroke(
            r,
            corner,
            stroke,
            egui::StrokeKind::Inside,
        );
    }
}

/// A full-width [`outlined`] field, allocated where `ui` lays out next, its label on its top
/// edge, its error under it (Body Small). A label too long for the edge (a long language's
/// question) is written above the box instead, wrapped, never cut. `keyboard` is the soft
/// keyboard it asks for; `secret` hides what is typed. `hint` shows in the empty box.
#[allow(clippy::too_many_arguments)]
pub fn field(
    ui: &mut Ui,
    id: Id,
    label: &str,
    text: &mut String,
    keyboard: Keyboard,
    secret: bool,
    hint: &str,
    error: Option<&str>,
) -> FieldOut {
    field_rows(ui, id, label, text, keyboard, secret, hint, error, 1)
}

/// A [`field`] of `rows` lines (request headers, one a line): Enter starts a new line, the box
/// grows with its text from `rows` lines up.
#[allow(clippy::too_many_arguments)]
pub fn field_lines(
    ui: &mut Ui,
    id: Id,
    label: &str,
    text: &mut String,
    hint: &str,
    error: Option<&str>,
    rows: usize,
) -> FieldOut {
    field_rows(
        ui,
        id,
        label,
        text,
        Keyboard::Text,
        false,
        hint,
        error,
        rows.max(2),
    )
}

#[allow(clippy::too_many_arguments)]
fn field_rows(
    ui: &mut Ui,
    id: Id,
    label: &str,
    text: &mut String,
    keyboard: Keyboard,
    secret: bool,
    hint: &str,
    error: Option<&str>,
    rows: usize,
) -> FieldOut {
    let t = tones();
    let w = ui.available_width();
    let inner = (w - 2.0 * dp::MARGIN).max(40.0);
    let edit_id = id.with("kit-field");
    // On the edge when it fits there whole; else above the box, wrapped.
    let on_edge = ui
        .painter()
        .layout_no_wrap(label.to_owned(), Type::BodySmall.font(), t.on_surface)
        .size()
        .x
        <= inner - 32.0;
    let above = (!on_edge).then(|| {
        let focused = ui.ctx().memory(|m| m.has_focus(edit_id));
        layout(
            ui,
            label,
            Type::BodyMedium.font(),
            if error.is_some() {
                t.error
            } else if focused {
                t.primary
            } else {
                t.on_surface_variant
            },
            inner,
            0,
        )
    });
    let eg = error.map(|e| layout(ui, e, Type::BodySmall.font(), t.error, inner - 32.0, 0));
    let lines = if rows > 1 {
        text.lines().count().max(rows)
    } else {
        1
    };
    let box_h = (Type::BodyLarge.line() * lines as f32 + 24.0).max(56.0);
    // Room over the box: half the edge label's height, or the label above it.
    let head = above
        .as_ref()
        .map_or(Type::BodySmall.line() / 2.0, |g| g.size().y + 6.0);
    let h = 8.0 + head + box_h + eg.as_ref().map_or(0.0, |g| g.size().y + 4.0) + 8.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let x = start_x(rect, dp::MARGIN);
    if let Some(g) = above {
        draw_from_start(ui, g, x, rect.min.y + 8.0);
    }
    let fbox = Rect::from_min_size(
        pos2(rect.min.x + dp::MARGIN, rect.min.y + 8.0 + head),
        vec2(inner, box_h),
    );
    let out = outlined(
        ui,
        fbox,
        id,
        edit_id,
        on_edge.then_some(label),
        text,
        &FieldLook {
            keyboard,
            secret,
            hint,
            error: error.is_some(),
            rows,
            ..Default::default()
        },
    );
    let response = out.response;
    if !on_edge {
        crate::winui::name(&response, label);
    }
    let submitted =
        rows == 1 && response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    // Supporting text: 16 dp in, as the field's text.
    if let Some(g) = eg {
        draw_from_start(ui, g, start_x(rect, dp::MARGIN + 16.0), fbox.max.y + 4.0);
    }
    FieldOut {
        changed: response.changed(),
        submitted,
        response,
    }
}

/// One field of a [`Form`].
#[derive(Clone, Debug)]
pub struct FormField {
    pub label: String,
    pub text: String,
    pub keyboard: Keyboard,
    pub secret: bool,
    pub hint: String,
}

impl FormField {
    pub fn new(label: &str, text: &str, keyboard: Keyboard) -> Self {
        FormField {
            label: label.to_owned(),
            text: text.to_owned(),
            keyboard,
            secret: false,
            hint: String::new(),
        }
    }
    pub fn secret(mut self) -> Self {
        self.secret = true;
        self
    }
    pub fn hint(mut self, h: &str) -> Self {
        self.hint = h.to_owned();
        self
    }
}

/// A form that makes or changes one thing (a login, an exception), kept by its owner while it
/// is open: its fields, its main action (Add, Save), Delete when it edits one that exists, and
/// the error that keeps it open.
#[derive(Clone, Debug)]
pub struct Form {
    pub title: String,
    pub fields: Vec<FormField>,
    pub action: String,
    pub delete: bool,
    pub error: Option<(usize, String)>,
    /// A note under the fields (what it does), when it needs one.
    pub note: String,
    focused: bool,
    /// The field the action key moved the keys to, and the pass it did: the same key, seen
    /// again by that field (a key and the keyboard's own line break), doesn't move them on.
    moved: Option<(usize, u64)>,
}

/// What a form's taps asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormOut {
    Open,
    /// Back, a tap above it, dragged down.
    Cancelled,
    /// The main action, with the fields' texts (the owner checks them: an error set on the
    /// form keeps it open).
    Done(Vec<String>),
    Delete,
}

impl Form {
    pub fn new(title: &str, fields: Vec<FormField>, action: &str) -> Self {
        Form {
            title: title.to_owned(),
            fields,
            action: action.to_owned(),
            delete: false,
            error: None,
            note: String::new(),
            focused: false,
            moved: None,
        }
    }
    /// Editing one that exists: Delete beside the main action.
    pub fn deletable(mut self) -> Self {
        self.delete = true;
        self
    }
    pub fn note(mut self, n: &str) -> Self {
        self.note = n.to_owned();
        self
    }
    /// Field `i`'s error (it stays open, the field in the error colour).
    pub fn set_error(&mut self, i: usize, e: String) {
        self.error = Some((i, e));
    }
}

/// `f` as a bottom sheet over the page: its title, its fields full width with their labels
/// above them (the first given the keys as it opens), the note, then its main action at the
/// sheet's bottom, always in reach above the keyboard, and Delete before it when it edits one.
/// The keyboard's action key moves to the next field, and on the last one does the action.
pub fn form_sheet(ctx: &egui::Context, id: Id, f: &mut Form) -> FormOut {
    let first = !f.focused;
    f.focused = true;
    let n = f.fields.len();
    let mut submit = false;
    let mut focus_next: Option<usize> = None;
    let pass = ctx.cumulative_pass_nr();
    let moved = f.moved;
    let has_delete = f.delete;
    let action = f.action.clone();
    let (body_out, foot, closed) = sheet_with_footer(
        ctx,
        id,
        Some(&f.title.clone()),
        |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut changed = false;
            for (i, fld) in f.fields.iter_mut().enumerate() {
                let err = f
                    .error
                    .as_ref()
                    .filter(|(k, _)| *k == i)
                    .map(|(_, e)| e.as_str());
                let out = field(
                    ui,
                    id.with(("form-field", i)),
                    &fld.label,
                    &mut fld.text,
                    fld.keyboard,
                    fld.secret,
                    &fld.hint,
                    err,
                );
                if first && i == 0 {
                    out.response.request_focus();
                }
                if focus_next == Some(i) {
                    out.response.request_focus();
                }
                changed |= out.changed;
                let echo = moved.is_some_and(|(k, at)| k == i && pass <= at + 3);
                if out.submitted && echo {
                    out.response.request_focus();
                } else if out.submitted {
                    if i + 1 < n {
                        focus_next = Some(i + 1);
                    } else {
                        submit = true;
                    }
                }
            }
            if !f.note.is_empty() {
                let t = tones();
                let w = ui.available_width();
                let g = layout(
                    ui,
                    &f.note,
                    Type::BodyMedium.font(),
                    t.on_surface_variant,
                    w - 2.0 * dp::MARGIN,
                    0,
                );
                let (r, _) = ui.allocate_exact_size(vec2(w, g.size().y + 16.0), Sense::hover());
                draw_from_start(ui, g, start_x(r, dp::MARGIN), r.min.y + 8.0);
            }
            changed
        },
        16.0 + 48.0 + 16.0,
        |ui, foot| {
            let t = tones();
            let _ = t;
            let y = foot.min.y + 16.0;
            let full = foot.width() - 2.0 * dp::MARGIN;
            let (del_r, go_r) = if has_delete {
                let half = (full - 8.0) / 2.0;
                (
                    Some(from_start(start_x(foot, dp::MARGIN), y, half, 48.0)),
                    from_end(end_x(foot, dp::MARGIN), y, half, 48.0),
                )
            } else {
                (
                    None,
                    Rect::from_min_size(pos2(foot.min.x + dp::MARGIN, y), vec2(full, 48.0)),
                )
            };
            let del = del_r.is_some_and(|r| {
                button(
                    ui,
                    r,
                    id.with("form-delete"),
                    crate::i18n::t("Delete"),
                    Style::Outlined,
                    true,
                    false,
                )
                .clicked()
            });
            let go = button(
                ui,
                go_r,
                id.with("form-go"),
                &action,
                Style::Primary,
                true,
                false,
            )
            .clicked();
            (go, del)
        },
    );
    if body_out {
        f.error = None;
    }
    if let Some(k) = focus_next {
        f.moved = Some((k, pass));
    }
    let (go, del) = foot;
    // The keyboard's action key is the fields' own (next field, then the action, above): a
    // button egui gave the keys to as a field let them go doesn't take it as its tap too.
    let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
    let (go, del) = (go && !enter, del && !enter);
    if closed {
        return FormOut::Cancelled;
    }
    if del {
        haptic();
        return FormOut::Delete;
    }
    if go || submit {
        haptic();
        return FormOut::Done(f.fields.iter().map(|x| x.text.clone()).collect());
    }
    FormOut::Open
}

/// A dialog's content, kept by its owner while it is open.
#[derive(Clone, Debug)]
pub enum Dialog {
    /// One choice of several: radio rows; a tap chooses and closes it.
    Choice {
        title: String,
        options: Vec<String>,
        chosen: Option<usize>,
    },
    /// A text or a number typed: a field with its label, a unit after it, an error under it,
    /// Cancel and OK.
    Text {
        title: String,
        label: String,
        text: String,
        number: bool,
        unit: Option<String>,
        error: Option<String>,
        /// The field was given the keys.
        focused: bool,
    },
    /// A question: its text, Cancel and the action (in the error colour when `danger`).
    Confirm {
        title: String,
        body: String,
        action: String,
        danger: bool,
    },
}

/// What a dialog's taps asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogOut {
    Open,
    /// Cancel, a tap outside it, Back.
    Cancelled,
    Chose(usize),
    /// OK on a text dialog (the owner checks it: an error set on it keeps it open).
    Text(String),
    Confirmed,
}

impl Dialog {
    pub fn choice(title: &str, options: Vec<String>, chosen: Option<usize>) -> Self {
        Dialog::Choice {
            title: title.to_owned(),
            options,
            chosen,
        }
    }
    pub fn text(title: &str, label: &str, text: &str, number: bool, unit: Option<&str>) -> Self {
        Dialog::Text {
            title: title.to_owned(),
            label: label.to_owned(),
            text: text.to_owned(),
            number,
            unit: unit.map(str::to_owned),
            error: None,
            focused: false,
        }
    }
    pub fn confirm(title: &str, body: &str, action: &str, danger: bool) -> Self {
        Dialog::Confirm {
            title: title.to_owned(),
            body: body.to_owned(),
            action: action.to_owned(),
            danger,
        }
    }
    /// A text dialog's error (none: valid); kept open with it.
    pub fn set_error(&mut self, e: Option<String>) {
        if let Dialog::Text { error, .. } = self {
            *error = e;
        }
    }
}

/// `d` drawn over the dimmed screen, centred (280 to 560 dp wide, 28 dp corners, 24 dp
/// padding, its title in Headline Small, its buttons at its end), above the keyboard while one
/// is up. Back cancels it (the caller's [`crate::app`] back order asks it first).
pub fn dialog(ctx: &egui::Context, id: Id, d: &mut Dialog) -> DialogOut {
    float(ctx);
    let t = tones();
    let room = room(ctx);
    let screen = ctx.viewport_rect();
    let shown = opening(ctx, id, 0.25);
    let w = (room.width() - 48.0).clamp(280.0f32.min(room.width() - 16.0), 560.0);
    let hkey = id.with("kit-dialog-h");
    let h_last: f32 = ctx.data(|d| d.get_temp(hkey)).unwrap_or(200.0);
    let h = h_last.min(room.height() - 48.0);
    let rect = Rect::from_center_size(room.center(), vec2(w, h));
    let mut out = DialogOut::Open;
    // Over the page or sheet it opened from (see `sheet_with_footer`).
    ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, id));
    egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .movable(false)
        .constrain(false)
        .show(ctx, |ui| {
            ui.set_min_size(screen.size());
            let scrim = ui.interact(screen, id.with("scrim"), Sense::click());
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_black_alpha((82.0 * shown) as u8));
            ui.painter().rect_filled(
                rect,
                dp::SHEET_CORNER,
                t.container.gamma_multiply(shown.max(0.2)),
            );
            let face = ui.interact(rect, id.with("face"), Sense::click());
            let title_text = match d {
                Dialog::Choice { title, .. }
                | Dialog::Text { title, .. }
                | Dialog::Confirm { title, .. } => title.clone(),
            };
            face.widget_info({
                let n = title_text.clone();
                move || egui::WidgetInfo::labeled(egui::Role::Dialog, true, &n)
            });
            let inner = rect.shrink2(vec2(0.0, 24.0));
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner));
            ui.set_clip_rect(inner.intersect(ui.clip_rect()));
            // A choice without a title (a box's choices): its options from the top.
            let gh = if title_text.is_empty() {
                -16.0
            } else {
                let g = layout(
                    &ui,
                    &title_text,
                    Type::HeadlineSmall.font(),
                    t.on_surface,
                    w - 48.0,
                    0,
                );
                let gh = g.size().y;
                draw_from_start(&ui, g, start_x(rect, 24.0), inner.min.y);
                gh
            };
            ui.add_space(gh + 16.0);
            let mut total = gh + 16.0;
            match d {
                Dialog::Choice {
                    options, chosen, ..
                } => {
                    let list_h = (room.height() - 48.0 - 48.0 - gh - 16.0 - 64.0).max(120.0);
                    let r = crate::phonekit::scroll(
                        &mut ui,
                        egui::Id::unique(id.with("list")),
                        egui::ScrollArea::vertical()
                            .id_salt(id.with("list"))
                            .max_height(list_h)
                            .auto_shrink([false, true]),
                        |ui| {
                            let mut picked = None;
                            for (k, o) in options.iter().enumerate() {
                                let resp =
                                    choice_row(ui, id.with(("opt", k)), o, *chosen == Some(k));
                                if resp.clicked() {
                                    picked = Some(k);
                                }
                            }
                            picked
                        },
                    );
                    total += r.content_size.y.min(list_h);
                    if let Some(k) = r.inner {
                        *chosen = Some(k);
                        out = DialogOut::Chose(k);
                    }
                    total += 8.0;
                    ui.add_space(8.0);
                    let (bar, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
                    total += 40.0;
                    let cancel = crate::i18n::t("Cancel");
                    let bw = button_width(&ui, cancel);
                    let b = from_end(end_x(rect, 24.0 - 12.0), bar.min.y, bw, 40.0);
                    if button(
                        &mut ui,
                        b,
                        id.with("cancel"),
                        cancel,
                        Style::Text,
                        true,
                        false,
                    )
                    .clicked()
                    {
                        out = DialogOut::Cancelled;
                    }
                }
                Dialog::Text {
                    label,
                    text,
                    number,
                    unit,
                    error,
                    focused,
                    ..
                } => {
                    // The one outlined field (#2466): its label on its top edge when it fits
                    // there, else above it; its unit inside its end.
                    let edit_id = id.with("field");
                    let on_edge = ui
                        .painter()
                        .layout_no_wrap(label.clone(), Type::BodySmall.font(), t.on_surface)
                        .size()
                        .x
                        <= w - 48.0 - 32.0;
                    let head = if on_edge {
                        Type::BodySmall.line() / 2.0 + 4.0
                    } else {
                        let lg = layout(
                            &ui,
                            label,
                            Type::BodySmall.font(),
                            if error.is_some() { t.error } else { t.primary },
                            w - 48.0,
                            0,
                        );
                        let lh = lg.size().y;
                        let at = ui.cursor().min.y;
                        draw_from_start(&ui, lg, start_x(rect, 24.0), at);
                        lh + 4.0
                    };
                    let _ = ui.allocate_exact_size(vec2(w, head), Sense::hover());
                    total += head;
                    let field_h = (Type::BodyLarge.line() + 32.0).max(56.0);
                    let (frow, _) = ui.allocate_exact_size(vec2(w, field_h), Sense::hover());
                    total += field_h;
                    let field = Rect::from_min_size(
                        pos2(rect.min.x + 24.0, frow.min.y),
                        vec2(w - 48.0, field_h),
                    );
                    let edit = outlined(
                        &mut ui,
                        field,
                        id,
                        edit_id,
                        on_edge.then_some(label.as_str()),
                        text,
                        &FieldLook {
                            keyboard: if *number {
                                Keyboard::Number
                            } else {
                                Keyboard::Text
                            },
                            error: error.is_some(),
                            rows: 1,
                            suffix: unit.as_deref(),
                            ..Default::default()
                        },
                    )
                    .response;
                    if !*focused {
                        edit.request_focus();
                        *focused = true;
                        // Its text chosen whole ("Queue # 3", a number): typing replaces it.
                        if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), edit.id) {
                            let all = egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(text.chars().count()),
                            );
                            st.cursor.set_char_range(Some(all));
                            st.store(ui.ctx(), edit.id);
                        }
                    }
                    if *number && edit.has_focus() {
                        want_keyboard(Keyboard::Number);
                    }
                    // Given the keys by the dialog, not a tap: its text is told to the
                    // keyboard from here (`report_text`), so Delete has something to delete.
                    if edit.has_focus() {
                        report_text(edit.id, text);
                    }
                    if *number {
                        text.retain(|c| c.is_ascii_digit() || c == '.' || c == ',');
                    }
                    if let Some(e) = error {
                        let eg =
                            layout(&ui, e, Type::BodySmall.font(), t.error, w - 48.0 - 32.0, 0);
                        let eh = eg.size().y;
                        let (er, _) = ui.allocate_exact_size(vec2(w, eh + 4.0), Sense::hover());
                        draw_from_start(&ui, eg, start_x(rect, 24.0 + 16.0), er.min.y + 4.0);
                        total += eh + 4.0;
                    }
                    ui.add_space(24.0);
                    total += 24.0;
                    let (bar, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
                    total += 40.0;
                    let ok = crate::i18n::t("OK");
                    let cancel = crate::i18n::t("Cancel");
                    let okw = button_width(&ui, ok);
                    let cw = button_width(&ui, cancel);
                    let end = end_x(rect, 12.0);
                    let ok_r = from_end(end, bar.min.y, okw, 40.0);
                    let c_end = if rtl() {
                        end + okw + 8.0
                    } else {
                        end - okw - 8.0
                    };
                    let c_r = from_end(c_end, bar.min.y, cw, 40.0);
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if button(&mut ui, ok_r, id.with("ok"), ok, Style::Text, true, false).clicked()
                        || enter
                    {
                        out = DialogOut::Text(text.trim().to_owned());
                    }
                    if button(
                        &mut ui,
                        c_r,
                        id.with("cancel"),
                        cancel,
                        Style::Text,
                        true,
                        false,
                    )
                    .clicked()
                    {
                        out = DialogOut::Cancelled;
                    }
                }
                Dialog::Confirm {
                    body,
                    action,
                    danger,
                    ..
                } => {
                    let bg = layout(
                        &ui,
                        body,
                        Type::BodyMedium.font(),
                        t.on_surface_variant,
                        w - 48.0,
                        0,
                    );
                    let bh = bg.size().y;
                    let (br, _) = ui.allocate_exact_size(vec2(w, bh), Sense::hover());
                    draw_from_start(&ui, bg, start_x(rect, 24.0), br.min.y);
                    total += bh + 24.0;
                    ui.add_space(24.0);
                    let (bar, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
                    total += 40.0;
                    let cancel = crate::i18n::t("Cancel");
                    let aw = button_width(&ui, action);
                    let cw = button_width(&ui, cancel);
                    let end = end_x(rect, 12.0);
                    let a_r = from_end(end, bar.min.y, aw, 40.0);
                    let c_end = if rtl() {
                        end + aw + 8.0
                    } else {
                        end - aw - 8.0
                    };
                    let c_r = from_end(c_end, bar.min.y, cw, 40.0);
                    let a = button(
                        &mut ui,
                        a_r,
                        id.with("ok"),
                        action,
                        Style::Text,
                        true,
                        false,
                    );
                    if *danger {
                        // Its label in the error colour: drawn again over the text button's.
                        let g = label_galley(&ui, action, Type::LabelLarge.font(), t.error, aw);
                        let gh = g.size().y;
                        ui.painter().rect_filled(a_r.shrink(2.0), 20.0, t.container);
                        ui.painter().galley(
                            pos2(a_r.center().x - g.size().x / 2.0, a_r.center().y - gh / 2.0),
                            g,
                            t.error,
                        );
                    }
                    if a.clicked() {
                        out = DialogOut::Confirmed;
                    }
                    if button(
                        &mut ui,
                        c_r,
                        id.with("cancel"),
                        cancel,
                        Style::Text,
                        true,
                        false,
                    )
                    .clicked()
                    {
                        out = DialogOut::Cancelled;
                    }
                }
            }
            ctx.data_mut(|dd| dd.insert_temp(hkey, total + 48.0));
            let outside = scrim.clicked()
                && !scrim
                    .interact_pointer_pos()
                    .is_some_and(|p| rect.contains(p));
            if outside {
                out = DialogOut::Cancelled;
            }
        });
    out
}

/// A dialog's option: a 56 dp row with its radio at the start.
fn choice_row(ui: &mut Ui, id: Id, label: &str, on: bool) -> Response {
    let t = tones();
    let w = ui.available_width();
    let lead = 24.0 + dp::ICON + dp::MARGIN;
    let g = layout(
        ui,
        label,
        Type::BodyLarge.font(),
        t.on_surface,
        w - lead - 24.0,
        0,
    );
    let h = (g.size().y + 16.0).max(dp::ROW_ONE);
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let resp = ui.interact(rect, id, Sense::click());
    pressed(ui, rect, &resp, 0.0, t.on_surface);
    radio(
        ui,
        id,
        pos2(start_x(rect, 24.0 + dp::ICON / 2.0), rect.center().y),
        on,
        true,
    );
    let gh = g.size().y;
    draw_from_start(ui, g, start_x(rect, lead), rect.center().y - gh / 2.0);
    crate::winui::expose(&resp, egui::Role::RadioButton, label, true, Some(on));
    resp
}

/// A snackbar's message: what was done, with an action that undoes it, shown for `secs`.
#[derive(Clone, Debug)]
pub struct Snack {
    pub text: String,
    pub action: Option<String>,
    /// When it was first shown (the context's time), set on its first frame.
    pub since: Option<f64>,
    pub secs: f64,
    /// Whatever its owner needs to act on the action (the downloads it paused).
    pub ids: Vec<u64>,
}

impl Snack {
    pub fn new(text: String, action: Option<String>, ids: Vec<u64>) -> Self {
        Snack {
            text,
            action,
            since: None,
            secs: 6.0,
            ids,
        }
    }
}

/// What became of a snackbar this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnackOut {
    Shown,
    /// Its action was tapped (it goes).
    Action,
    /// Its time is up (it goes).
    Gone,
}

/// `s` over the bottom of `above` (screen: the room over the navigation bar or the FAB), 8 dp
/// from its sides: the inverse surface's face, its text (Body Medium, two lines at most), its
/// action in the inverse accent. It rises in and goes when its time is up.
pub fn snackbar(ui: &mut Ui, above: Rect, s: &mut Snack) -> SnackOut {
    let t = tones();
    let now = ui.input(|i| i.time);
    let since = *s.since.get_or_insert(now);
    let age = now - since;
    if age >= s.secs {
        return SnackOut::Gone;
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(100));
    let k = if reduced_motion() {
        1.0
    } else {
        let rise = (age / 0.2).min(1.0) as f32;
        let fall = ((s.secs - age) / 0.2).min(1.0) as f32;
        rise.min(fall)
    };
    let w = above.width() - 16.0;
    let action_w = s
        .action
        .as_deref()
        .map_or(0.0, |a| button_width(ui, a) - 16.0);
    let g = layout(
        ui,
        &s.text,
        Type::BodyMedium.font(),
        t.on_inverse,
        w - 32.0 - action_w,
        if text_scale() > 1.3 { 4 } else { 2 },
    );
    let h = (g.size().y + 28.0).max(dp::SNACK);
    let rect = Rect::from_min_size(
        pos2(above.min.x + 8.0, above.max.y - 8.0 - h + (1.0 - k) * 16.0),
        vec2(w, h),
    );
    let p = ui.painter();
    p.rect_filled(rect, 4.0, t.inverse.gamma_multiply(k));
    let gh = g.size().y;
    draw_from_start(ui, g, start_x(rect, 16.0), rect.center().y - gh / 2.0);
    let r = ui.interact(rect, Id::unique("kit-snack"), Sense::hover());
    crate::winui::expose(&r, egui::Role::Alert, &s.text, true, None);
    if let Some(a) = s.action.clone() {
        let aw = action_w + 16.0;
        let b = from_end(end_x(rect, 4.0), rect.center().y - 20.0, aw, 40.0);
        let resp = ui.interact(
            b.expand(4.0),
            Id::unique("kit-snack-action"),
            Sense::click(),
        );
        pressed(ui, b, &resp, 20.0, t.on_inverse);
        let ag = label_galley(ui, &a, Type::LabelLarge.font(), t.inverse_primary, aw);
        let ah = ag.size().y;
        ui.painter().galley(
            pos2(b.center().x - ag.size().x / 2.0, b.center().y - ah / 2.0),
            ag,
            t.inverse_primary,
        );
        crate::winui::expose(&resp, egui::Role::Button, &a, true, None);
        if resp.clicked() {
            return SnackOut::Action;
        }
    }
    SnackOut::Shown
}

// ---- chips, FAB, tabs, slider, stepper, search bar, empty state -------------------------------

/// A filter chip at `rect` (32 dp tall; its touch target 48): outlined while off, the tonal
/// container with a check while chosen.
pub fn chip(ui: &mut Ui, rect: Rect, id: Id, label: &str, on: bool) -> Response {
    let t = tones();
    let hit = rect.expand2(vec2(0.0, (dp::TOUCH - rect.height()).max(0.0) / 2.0));
    let resp = ui.interact(hit, id, Sense::click());
    let p = ui.painter();
    if on {
        p.rect_filled(rect, 8.0, t.secondary_container);
    } else {
        p.rect_stroke(
            rect,
            8.0,
            egui::Stroke::new(1.0, t.outline),
            egui::StrokeKind::Inside,
        );
    }
    pressed(ui, rect, &resp, 8.0, t.on_surface);
    let check = if on { 18.0 + 8.0 } else { 0.0 };
    let g = label_galley(
        ui,
        label,
        Type::LabelLarge.font(),
        t.on_surface,
        rect.width() - 24.0 - check,
    );
    let gh = g.size().y;
    let (gx, cx) = if rtl() {
        (
            rect.max.x - 12.0 - check - g.size().x,
            rect.max.x - 12.0 - 9.0,
        )
    } else {
        (rect.min.x + 12.0 + check, rect.min.x + 12.0 + 9.0)
    };
    if on {
        icon(
            ui.painter(),
            pos2(cx, rect.center().y),
            18.0,
            Ico::Check,
            t.on_surface,
            2.2,
        );
    }
    ui.painter()
        .galley(pos2(gx, rect.center().y - gh / 2.0), g, t.on_surface);
    crate::winui::expose(&resp, egui::Role::Button, label, true, Some(on));
    resp
}

/// The width a [`chip`] with `label` takes.
pub fn chip_width(ui: &Ui, label: &str, on: bool) -> f32 {
    ui.painter()
        .layout_no_wrap(label.to_owned(), Type::LabelLarge.font(), Color32::WHITE)
        .size()
        .x
        + 24.0
        + if on { 26.0 } else { 0.0 }
        // A little room, so rounding never cuts the label's end (minor 22).
        + 4.0
}

/// An extended floating action button whose end and bottom are at `corner` (screen): 56 dp
/// tall, 16 dp corners, MDM's green go face with its icon and label, and its shadow: the
/// screen's download action (Add link). Returns its response and its rect.
pub fn fab(ui: &mut Ui, corner: Pos2, id: Id, ico: Ico, label: &str) -> (Response, Rect) {
    fab_with(ui, corner, id, ico, label, false, true)
}

/// [`fab`] for an action that isn't a download (New queue): MDM's blue container, so green
/// stays for what starts a download.
pub fn fab_blue(ui: &mut Ui, corner: Pos2, id: Id, ico: Ico, label: &str) -> (Response, Rect) {
    fab_with(ui, corner, id, ico, label, false, false)
}

/// [`fab`] that folds to its icon alone (56 × 56 dp, its label read out still) while `folded`:
/// a list scrolled down keeps its rows' text clear of it, as Material's extended FAB does.
pub fn fab_folding(
    ui: &mut Ui,
    corner: Pos2,
    id: Id,
    ico: Ico,
    label: &str,
    folded: bool,
) -> (Response, Rect) {
    fab_with(ui, corner, id, ico, label, folded, true)
}

fn fab_with(
    ui: &mut Ui,
    corner: Pos2,
    id: Id,
    ico: Ico,
    label: &str,
    folded: bool,
    go: bool,
) -> (Response, Rect) {
    let t = tones();
    let (face, ink) = if go {
        (t.go, t.on_go)
    } else {
        (t.primary_container, t.on_primary_container)
    };
    let font = Type::LabelLarge.font_capped(1.5);
    let full = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), ink)
        .size()
        .x
        + 16.0
        + 24.0
        + 12.0
        + 20.0;
    let open = ui
        .ctx()
        .animate_bool_with_time(id.with("open"), !folded, 0.15);
    let w = 56.0 + (full - 56.0) * open;
    let h = 56.0;
    let rect = if rtl() {
        Rect::from_min_size(pos2(corner.x, corner.y - h), vec2(w, h))
    } else {
        Rect::from_min_size(pos2(corner.x - w, corner.y - h), vec2(w, h))
    };
    let resp = ui.interact(rect, id, Sense::click());
    let shadow = egui::epaint::Shadow {
        offset: [0, 3],
        blur: 10,
        spread: 0,
        color: Color32::from_black_alpha(60),
    };
    ui.painter().add(shadow.as_shape(rect, 16.0));
    ui.painter().rect_filled(rect, 16.0, face);
    pressed(ui, rect, &resp, 16.0, ink);
    // The icon 28 dp in: before the label, or in the middle when folded.
    let ix = start_x(rect, 28.0);
    icon(
        ui.painter(),
        pos2(ix, rect.center().y),
        dp::ICON,
        ico,
        ink,
        2.4,
    );
    if open > 0.0 {
        let g = label_galley(ui, label, font, ink.gamma_multiply(open), full);
        let gh = g.size().y;
        let gx = if rtl() {
            rect.max.x - 16.0 - 24.0 - 12.0 - g.size().x
        } else {
            rect.min.x + 16.0 + 24.0 + 12.0
        };
        let clip = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        clip.galley(pos2(gx, rect.center().y - gh / 2.0), g, ink);
    }
    crate::winui::expose(&resp, egui::Role::Button, label, true, None);
    (resp, rect)
}

/// Primary tabs across `rect` (48 dp tall): each label in Title Small, the chosen one in the
/// accent with its indicator under it. The tab a tap asks for. (A page under it moves to the
/// next tab with a swipe sideways, [`swipe_tab`].)
pub fn tabs(ui: &mut Ui, rect: Rect, id: Id, labels: &[&str], chosen: usize) -> Option<usize> {
    let t = tones();
    ui.painter().rect_filled(rect, 0.0, t.surface);
    ui.painter().hline(
        rect.x_range(),
        rect.max.y - 0.5,
        egui::Stroke::new(1.0, t.outline_variant),
    );
    let n = labels.len().max(1);
    let w = rect.width() / n as f32;
    let mut picked = None;
    for (k, label) in labels.iter().enumerate() {
        let i = if rtl() { n - 1 - k } else { k };
        let cell = Rect::from_min_size(
            pos2(rect.min.x + w * i as f32, rect.min.y),
            vec2(w, rect.height()),
        );
        let resp = ui.interact(cell, id.with(k), Sense::click());
        pressed(ui, cell, &resp, 0.0, t.on_surface);
        let on = k == chosen;
        let ink = if on { t.primary } else { t.on_surface_variant };
        let g = label_galley(ui, label, Type::TitleSmall.font_capped(1.5), ink, w - 16.0);
        let (gw, gh) = (g.size().x, g.size().y);
        ui.painter().galley(
            pos2(cell.center().x - gw / 2.0, cell.center().y - gh / 2.0),
            g,
            ink,
        );
        if on {
            let bar = Rect::from_center_size(
                pos2(cell.center().x, cell.max.y - 1.5),
                vec2(gw.max(24.0), 3.0),
            );
            ui.painter().rect_filled(bar, 1.5, t.primary);
        }
        crate::winui::expose(&resp, egui::Role::Tab, label, true, Some(on));
        if resp.clicked() && !on {
            picked = Some(k);
        }
    }
    picked
}

/// A sideways swipe over `resp` (a tabbed page's body): the next tab (+1) or the previous
/// (-1), in the reading's direction, once the finger has moved a third of the width.
pub fn swipe_tab(ui: &Ui, resp: &Response) -> i32 {
    if !resp.drag_stopped() {
        return 0;
    }
    let d = ui.input(|i| {
        i.pointer
            .press_origin()
            .zip(i.pointer.interact_pos())
            .map_or(0.0, |(a, b)| b.x - a.x)
    });
    let d = if rtl() { -d } else { d };
    if d < -resp.rect.width() / 3.0 {
        1
    } else if d > resp.rect.width() / 3.0 {
        -1
    } else {
        0
    }
}

/// A slider across `rect` (its touch target its whole height, at least 48 dp): Material's
/// track (16 dp, the active part in the accent), its handle (4 × 44 dp) and the value's label
/// over the handle while it is dragged. `value` moves in `range` by `step`.
pub fn slider(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    shown: &dyn Fn(f32) -> String,
) -> Response {
    let t = tones();
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    let (lo, hi) = (*range.start(), *range.end());
    let track = rect.shrink2(vec2(10.0, 0.0));
    if let Some(p) = resp.interact_pointer_pos()
        && (resp.dragged() || resp.clicked() || resp.is_pointer_button_down_on())
    {
        let mut f = ((p.x - track.min.x) / track.width()).clamp(0.0, 1.0);
        if rtl() {
            f = 1.0 - f;
        }
        let v = lo + (hi - lo) * f;
        *value = ((v / step).round() * step).clamp(lo, hi);
    }
    let f = ((*value - lo) / (hi - lo).max(f32::EPSILON)).clamp(0.0, 1.0);
    let x = if rtl() {
        track.max.x - track.width() * f
    } else {
        track.min.x + track.width() * f
    };
    let cy = rect.center().y;
    let p = ui.painter();
    let full = Rect::from_min_max(pos2(track.min.x, cy - 8.0), pos2(track.max.x, cy + 8.0));
    let (active, rest) = if rtl() {
        (
            Rect::from_min_max(pos2(x + 6.0, full.min.y), full.max),
            Rect::from_min_max(full.min, pos2(x - 6.0, full.max.y)),
        )
    } else {
        (
            Rect::from_min_max(full.min, pos2(x - 6.0, full.max.y)),
            Rect::from_min_max(pos2(x + 6.0, full.min.y), full.max),
        )
    };
    if active.width() > 0.0 {
        p.rect_filled(active, 8.0, t.primary);
    }
    if rest.width() > 0.0 {
        p.rect_filled(rest, 8.0, t.secondary_container);
    }
    let w = if resp.is_pointer_button_down_on() {
        2.0
    } else {
        4.0
    };
    p.rect_filled(
        Rect::from_center_size(pos2(x, cy), vec2(w, 44.0)),
        2.0,
        t.primary,
    );
    if resp.is_pointer_button_down_on() {
        let text = shown(*value);
        let g = label_galley(ui, &text, Type::LabelLarge.font(), t.on_inverse, 200.0);
        let b = Rect::from_center_size(
            pos2(x, cy - 44.0),
            vec2(g.size().x + 24.0, g.size().y + 16.0),
        );
        ui.painter().rect_filled(b, b.height() / 2.0, t.inverse);
        let gs = g.size();
        ui.painter().galley(b.center() - gs / 2.0, g, t.on_inverse);
    }
    crate::winui::expose(&resp, egui::Role::Slider, &shown(*value), true, None);
    resp
}

/// A stepper at `rect` (48 dp tall): − and + buttons around the number, which a tap on
/// opens for typing (the caller's number dialog: true when the number was tapped).
pub fn stepper(ui: &mut Ui, rect: Rect, id: Id, value: &mut u32, min: u32, max: u32) -> bool {
    let t = tones();
    ui.painter().rect_stroke(
        rect,
        rect.height() / 2.0,
        egui::Stroke::new(1.0, t.outline),
        egui::StrokeKind::Inside,
    );
    let b = dp::TOUCH;
    let (minus_c, plus_c) = (
        pos2(start_x(rect, b / 2.0), rect.center().y),
        pos2(end_x(rect, b / 2.0), rect.center().y),
    );
    let less = icon_button(ui, minus_c, id.with("minus"), Ico::Minus, "−", t.on_surface);
    let more = icon_button(ui, plus_c, id.with("plus"), Ico::Plus, "+", t.on_surface);
    if less.clicked() && *value > min {
        *value -= 1;
        haptic();
    }
    if more.clicked() && *value < max {
        *value += 1;
        haptic();
    }
    let mid = Rect::from_min_max(
        pos2(rect.min.x + b, rect.min.y),
        pos2(rect.max.x - b, rect.max.y),
    );
    let num = ui.interact(mid, id.with("number"), Sense::click());
    pressed(ui, mid, &num, 0.0, t.on_surface);
    let text = crate::i18n::integer(u64::from(*value));
    let g = label_galley(
        ui,
        &text,
        Type::TitleMedium.font(),
        t.on_surface,
        mid.width(),
    );
    let gs = g.size();
    ui.painter()
        .galley(mid.center() - gs / 2.0, g, t.on_surface);
    crate::winui::expose(&num, egui::Role::SpinButton, &text, true, None);
    num.clicked()
}

/// Material's search bar at `rect` (56 dp tall, fully rounded, filled): the search icon, the
/// field with its hint, a clear button once something is typed. The field's response.
pub fn search_bar(ui: &mut Ui, rect: Rect, id: Id, query: &mut String, hint: &str) -> Response {
    let t = tones();
    ui.painter()
        .rect_filled(rect, rect.height() / 2.0, t.container_high);
    icon(
        ui.painter(),
        pos2(start_x(rect, 28.0), rect.center().y),
        dp::ICON,
        Ico::Search,
        t.on_surface_variant,
        1.8,
    );
    let clear = !query.is_empty();
    let end_room = if clear { 52.0 } else { 16.0 };
    let field = if rtl() {
        Rect::from_min_max(
            pos2(rect.min.x + end_room, rect.min.y),
            pos2(rect.max.x - 52.0, rect.max.y),
        )
    } else {
        Rect::from_min_max(
            pos2(rect.min.x + 52.0, rect.min.y),
            pos2(rect.max.x - end_room, rect.max.y),
        )
    };
    // Selected as every field on the phone is (#2556).
    let resp = crate::phonesel::text_edit(ui, field, query, |e| {
        e.font(Type::BodyLarge.font())
            .text_color(t.on_surface)
            .frame(egui::Frame::NONE)
            .hint_text(hint)
            .align(egui::Align2([
                if rtl() {
                    egui::Align::RIGHT
                } else {
                    egui::Align::LEFT
                },
                egui::Align::Center,
            ]))
            .id(id.with("field"))
    });
    if clear
        && icon_button(
            ui,
            pos2(end_x(rect, 28.0), rect.center().y),
            id.with("clear"),
            Ico::Close,
            crate::i18n::t("Clear"),
            t.on_surface_variant,
        )
        .clicked()
    {
        query.clear();
    }
    resp
}

/// An empty list's state in `rect`: its icon (72 dp), a title (Title Medium), a line of help
/// (Body Medium), and one filled button for the next step. True when the button was tapped.
pub fn empty_state(
    ui: &mut Ui,
    rect: Rect,
    ico: Ico,
    title: &str,
    body: &str,
    action: Option<&str>,
) -> bool {
    let t = tones();
    let w = (rect.width() - 64.0).max(120.0);
    let tg = layout_centered(ui, title, Type::TitleMedium.font(), t.on_surface, w);
    let bg = layout_centered(ui, body, Type::BodyMedium.font(), t.on_surface_variant, w);
    let bw = action.map_or(0.0, |a| button_width(ui, a));
    let total = 72.0
        + 16.0
        + tg.size().y
        + 8.0
        + bg.size().y
        + if action.is_some() { 24.0 + 40.0 } else { 0.0 };
    let mut y = rect.center().y - total / 2.0;
    icon(
        ui.painter(),
        pos2(rect.center().x, y + 36.0),
        72.0,
        ico,
        t.on_surface_variant,
        1.4,
    );
    y += 72.0 + 16.0;
    let th = tg.size().y;
    ui.painter()
        .galley(pos2(rect.center().x, y), tg, t.on_surface);
    y += th + 8.0;
    let bh = bg.size().y;
    ui.painter()
        .galley(pos2(rect.center().x, y), bg, t.on_surface_variant);
    y += bh + 24.0;
    match action {
        Some(a) => {
            let b = Rect::from_min_size(pos2(rect.center().x - bw / 2.0, y), vec2(bw, 40.0));
            button(
                ui,
                b,
                Id::unique(("kit-empty", title)),
                a,
                Style::Primary,
                true,
                false,
            )
            .clicked()
        }
        None => false,
    }
}

/// `text` wrapped at `width` and centred on the x it is drawn at.
fn layout_centered(
    ui: &Ui,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, width);
    job.halign = egui::Align::Center;
    ui.painter().layout_job(job)
}

// ---- the parts' review page -----------------------------------------------------------------

/// Every part above on one page, as the phone's pages use them: their review page (`/show
/// phone-parts`; the emulator's screenshots, light and dark, German and Arabic, at large font
/// sizes). A developer's page users never reach: its own headings are English, its rows use the
/// app's translated words so a language's length and direction show.
#[derive(Default)]
pub struct Parts {
    switch_on: bool,
    busy: bool,
    dialog: Option<Dialog>,
    sheet: bool,
    snack: Option<Snack>,
    chosen: Option<usize>,
    slider: f32,
    stepper: u32,
    tab: usize,
    query: String,
    chip: usize,
}

impl Parts {
    pub fn new() -> Self {
        Parts {
            switch_on: true,
            slider: 512.0,
            stepper: 8,
            ..Default::default()
        }
    }

    /// With one of its floating parts open (`/show phone-parts:<sheet|choice|number|confirm|
    /// snackbar|busy>`), for the screenshots.
    pub fn with(mut self, what: &str) -> Self {
        let t = crate::i18n::t;
        match what {
            "sheet" => self.sheet = true,
            "choice" => self.dialog = Some(self.choice_dialog()),
            "number" => self.dialog = Some(number_dialog()),
            "confirm" => {
                self.dialog = Some(Dialog::confirm(
                    t("Delete"),
                    &crate::i18n::fmt(
                        t(
                            "Are you sure you want to delete \"{name}\" from Mister Download Manager list of downloads?",
                        ),
                        &[("name", "big-buck-bunny.mkv")],
                    ),
                    t("Delete"),
                    true,
                ))
            }
            "snackbar" => self.snack = Some(snack_now()),
            "busy" => self.busy = true,
            _ => {}
        }
        self
    }

    fn choice_dialog(&self) -> Dialog {
        Dialog::choice(
            crate::i18n::t("Language"),
            ["en", "de", "ar", "ja"]
                .iter()
                .filter_map(|c| crate::i18n::info(c))
                .map(|i| crate::i18n::isolate(i.native))
                .collect(),
            self.chosen.or(Some(0)),
        )
    }

    /// Back: its dialog, its sheet, else nothing (the page goes).
    pub fn back(&mut self) -> bool {
        if self.dialog.take().is_some() {
            return true;
        }
        std::mem::take(&mut self.sheet)
    }

    /// The page in `full`; true when its back arrow was tapped.
    pub fn show(&mut self, ui: &mut Ui, full: Rect) -> bool {
        let t = tones();
        let ctx = ui.ctx().clone();
        let tr = crate::i18n::t;
        ui.painter().rect_filled(full, 0.0, t.surface);
        let bar = Rect::from_min_size(full.min, vec2(full.width(), dp::APP_BAR));
        let below = Rect::from_min_max(pos2(full.min.x, bar.max.y), full.max);
        let mut body = ui.new_child(egui::UiBuilder::new().max_rect(below));
        body.set_clip_rect(below.intersect(ui.clip_rect()));
        let scroll = crate::phonekit::scroll(
            &mut body,
            egui::Id::unique("phone-parts"),
            egui::ScrollArea::vertical()
                .id_salt("phone-parts")
                .auto_shrink([false, false]),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                self.rows(ui);
                self.buttons(ui);
                self.more(ui);
                section_header(ui, "Loaders");
                let w = ui.available_width();
                let (r, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
                let bar_at = |r: Rect| {
                    Rect::from_min_size(
                        pos2(r.min.x + dp::MARGIN, r.center().y - 2.0),
                        vec2(w - 2.0 * dp::MARGIN, 4.0),
                    )
                };
                progress(ui, bar_at(r), 0.42, t.primary, t.progress_track);
                let (r, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
                linear_busy(ui, bar_at(r), t.primary, t.progress_track);
                let (r, _) = ui.allocate_exact_size(vec2(w, 56.0), Sense::hover());
                spinner(
                    ui,
                    pos2(start_x(r, dp::MARGIN + 20.0), r.center().y),
                    18.0,
                    t.primary,
                );
                for _ in 0..3 {
                    skeleton_row(ui, true);
                }
                ui.add_space(96.0);
            },
        );
        let scrolled = scroll.state.clamped_offset().y > 1.0;
        let actions = [(Ico::More, tr("More options")), (Ico::Search, tr("Find"))];
        let spec = Bar {
            title: "Phone parts",
            nav: Nav::Back,
            actions: &actions,
            scrolled,
            busy: self.busy,
        };
        let out = app_bar(ui, bar, Id::unique("parts-bar"), &spec);
        if out.action.is_some() {
            self.busy = !self.busy;
        }
        self.floating(ui, &ctx, full);
        out.nav
    }

    /// The rows' section.
    fn rows(&mut self, ui: &mut Ui) {
        let tr = crate::i18n::t;
        section_header(ui, "Rows");
        let _ = row(
            ui,
            Id::unique("parts-r1"),
            &Row::new(tr("Save to"))
                .summary("/storage/emulated/0/Download/MisterDownloadManager")
                .icon(Ico::Folder)
                .trailing(Trailing::Chevron),
        );
        let _ = row(
            ui,
            Id::unique("parts-r2"),
            &Row::new(tr("Connections per download"))
                .icon(Ico::Link)
                .trailing(Trailing::Value("8")),
        );
        if row(
            ui,
            Id::unique("parts-r3"),
            &Row::new(tr("Speed limiter"))
                .summary(tr("Torrent settings"))
                .icon(Ico::Speed)
                .trailing(Trailing::Switch(self.switch_on)),
        )
        .clicked()
        {
            self.switch_on = !self.switch_on;
            haptic();
        }
        let lang = crate::i18n::info(crate::i18n::code())
            .map(|i| crate::i18n::isolate(i.native))
            .unwrap_or_default();
        if row(
            ui,
            Id::unique("parts-r4"),
            &Row::new(tr("Language"))
                .summary(&lang)
                .icon(Ico::Language)
                .trailing(Trailing::Check(true)),
        )
        .clicked()
        {
            self.dialog = Some(self.choice_dialog());
        }
        let _ = row(
            ui,
            Id::unique("parts-r5"),
            &Row::new(tr("Torrent settings"))
                .icon(Ico::Magnet)
                .trailing(Trailing::Chevron)
                .enabled(false),
        );
        for (k, on) in [true, false].into_iter().enumerate() {
            let name = if on { tr("Downloads") } else { tr("Settings") };
            let r = Row::new(name).trailing(Trailing::Radio(on));
            let _ = row(ui, Id::unique(("parts-radio", k)), &r);
        }
        let _ = row(ui, Id::unique("parts-r6"), &Row::new(tr("Delete")).danger());
        divider(ui, dp::MARGIN);
        section_header(ui, "Stages");
        for (k, s) in Stage::ALL.into_iter().enumerate() {
            let _ = row(
                ui,
                Id::unique(("parts-stage", k)),
                &Row::new("big-buck-bunny.mkv")
                    .summary(s.label())
                    .icon(Ico::File)
                    .trailing(Trailing::Busy),
            );
        }
        divider(ui, dp::MARGIN);
    }

    /// The buttons' section, and the buttons that open the floating parts.
    fn buttons(&mut self, ui: &mut Ui) {
        let tr = crate::i18n::t;
        section_header(ui, "Buttons");
        let w = ui.available_width();
        let half = (w - 3.0 * dp::MARGIN) / 2.0;
        let pair = |ui: &mut Ui| {
            let (r, _) = ui.allocate_exact_size(vec2(w, 64.0), Sense::hover());
            (
                from_start(start_x(r, dp::MARGIN), r.min.y + 12.0, half, 40.0),
                from_start(
                    start_x(r, 2.0 * dp::MARGIN + half),
                    r.min.y + 12.0,
                    half,
                    40.0,
                ),
            )
        };
        let (a, b) = pair(ui);
        let id = Id::unique("parts-b");
        let _ = button(
            ui,
            a,
            id.with(1),
            tr("Start download"),
            Style::Go,
            true,
            false,
        );
        let busy = self.busy;
        if button(
            ui,
            b,
            id.with(2),
            tr("Connecting..."),
            Style::Primary,
            true,
            busy,
        )
        .clicked()
        {
            self.busy = true;
        }
        let (a, b) = pair(ui);
        if button(
            ui,
            a,
            id.with(3),
            tr("Pause all"),
            Style::Tonal,
            true,
            false,
        )
        .clicked()
        {
            self.snack = Some(snack_now());
        }
        if button(
            ui,
            b,
            id.with(4),
            tr("Cancel"),
            Style::Outlined,
            true,
            false,
        )
        .clicked()
        {
            self.busy = false;
        }
        let (r, _) = ui.allocate_exact_size(vec2(w, 64.0), Sense::hover());
        let third = (w - 4.0 * dp::MARGIN) / 3.0;
        for (k, label) in ["Sheet", "Dialog", "Number"].into_iter().enumerate() {
            let x = dp::MARGIN + (third + dp::MARGIN) * k as f32;
            let rr = from_start(start_x(r, x), r.min.y + 12.0, third, 40.0);
            if button(
                ui,
                rr,
                id.with(("open", k)),
                label,
                Style::Outlined,
                true,
                false,
            )
            .clicked()
            {
                match k {
                    0 => self.sheet = true,
                    1 => self.dialog = Some(self.choice_dialog()),
                    _ => self.dialog = Some(number_dialog()),
                }
            }
        }
        divider(ui, dp::MARGIN);
    }

    /// Tabs, chips, the search bar, a slider, a stepper and an empty state.
    fn more(&mut self, ui: &mut Ui) {
        let tr = crate::i18n::t;
        let w = ui.available_width();
        section_header(ui, "Tabs, chips, search");
        let (r, _) = ui.allocate_exact_size(vec2(w, 48.0), Sense::hover());
        let labels = [tr("General"), tr("Torrents"), tr("Videos")];
        if let Some(k) = tabs(ui, r, Id::unique("parts-tabs"), &labels, self.tab) {
            self.tab = k;
        }
        let (r, _) = ui.allocate_exact_size(vec2(w, 56.0), Sense::hover());
        let mut x = dp::MARGIN;
        for (k, label) in [tr("All"), tr("Video"), tr("Torrents")]
            .into_iter()
            .enumerate()
        {
            let cw = chip_width(ui, label, self.chip == k);
            let cr = from_start(start_x(r, x), r.center().y - 16.0, cw, 32.0);
            if chip(ui, cr, Id::unique(("parts-chip", k)), label, self.chip == k).clicked() {
                self.chip = k;
            }
            x += cw + 8.0;
        }
        let (r, _) = ui.allocate_exact_size(vec2(w, 72.0), Sense::hover());
        let bar = r.shrink2(vec2(dp::MARGIN, 8.0));
        let _ = search_bar(
            ui,
            bar,
            Id::unique("parts-search"),
            &mut self.query,
            tr("Find"),
        );
        section_header(ui, "Slider, stepper");
        let (r, _) = ui.allocate_exact_size(vec2(w, 56.0), Sense::hover());
        let unit = tr("KBytes/sec");
        let _ = slider(
            ui,
            r.shrink2(vec2(dp::MARGIN, 0.0)),
            Id::unique("parts-slider"),
            &mut self.slider,
            0.0..=2048.0,
            64.0,
            &|v| format!("{} {unit}", v as u32),
        );
        let (r, _) = ui.allocate_exact_size(vec2(w, 64.0), Sense::hover());
        let sr = from_start(start_x(r, dp::MARGIN), r.min.y + 8.0, 160.0, 48.0);
        let _ = stepper(
            ui,
            sr,
            Id::unique("parts-stepper"),
            &mut self.stepper,
            1,
            32,
        );
        section_header(ui, "Empty state, FAB");
        let (r, _) = ui.allocate_exact_size(vec2(w, 300.0), Sense::hover());
        let _ = empty_state(
            ui,
            r,
            Ico::Download,
            tr("No downloads yet"),
            tr(
                "Share a link to Mister Download Manager from any app, or copy it and tap Add link.",
            ),
            Some(tr("Add link")),
        );
        let (r, _) = ui.allocate_exact_size(vec2(w, 88.0), Sense::hover());
        let _ = fab(
            ui,
            pos2(end_x(r, dp::MARGIN), r.max.y - 16.0),
            Id::unique("parts-fab"),
            Ico::Plus,
            tr("Add link"),
        );
        // Every icon at the size the pages draw it, each named, for the review of their shapes.
        section_header(ui, "Icons");
        let t = tones();
        let cols = 4;
        let cell = vec2((w - 2.0 * dp::MARGIN) / cols as f32, 72.0);
        for row in Ico::ALL.chunks(cols) {
            let (r, _) = ui.allocate_exact_size(vec2(w, cell.y), Sense::hover());
            for (i, ico) in row.iter().enumerate() {
                let x = start_x(r, dp::MARGIN + cell.x * (i as f32 + 0.5));
                icon(
                    ui.painter(),
                    pos2(x, r.min.y + 20.0),
                    dp::ICON,
                    *ico,
                    t.on_surface,
                    2.0,
                );
                ui.painter().text(
                    pos2(x, r.min.y + 48.0),
                    egui::Align2::CENTER_CENTER,
                    format!("{ico:?}"),
                    Type::LabelSmall.font(),
                    t.on_surface_variant,
                );
            }
        }
        divider(ui, dp::MARGIN);
    }

    /// Its sheet, its dialog, its snackbar.
    fn floating(&mut self, ui: &mut Ui, ctx: &egui::Context, full: Rect) {
        let tr = crate::i18n::t;
        if self.sheet {
            let (picked, closed) =
                sheet(ctx, Id::unique("parts-sheet"), Some(tr("Settings")), |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let mut picked = false;
                    for (k, (label, ico)) in [
                        (tr("Save to"), Ico::Folder),
                        (tr("Speed limiter"), Ico::Speed),
                        (tr("Torrent settings"), Ico::Magnet),
                        (tr("Language"), Ico::Language),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let r = Row::new(label).icon(ico);
                        picked |= row(ui, Id::unique(("parts-sheet-row", k)), &r).clicked();
                    }
                    picked
                });
            if picked || closed {
                self.sheet = false;
            }
        }
        if let Some(d) = &mut self.dialog {
            match dialog(ctx, Id::unique("parts-dialog"), d) {
                DialogOut::Open => {}
                DialogOut::Chose(k) => {
                    self.chosen = Some(k);
                    self.dialog = None;
                }
                DialogOut::Text(text) => {
                    if text.parse::<u32>().is_ok_and(|n| (1..=32).contains(&n)) {
                        self.dialog = None;
                    } else {
                        d.set_error(Some("1 - 32".to_owned()));
                    }
                }
                DialogOut::Cancelled | DialogOut::Confirmed => self.dialog = None,
            }
        }
        if let Some(sn) = &mut self.snack
            && snackbar(ui, full, sn) != SnackOut::Shown
        {
            self.snack = None;
        }
    }
}

fn number_dialog() -> Dialog {
    let t = crate::i18n::t;
    Dialog::text(
        t("Connections per download"),
        t("Connections per download"),
        "8",
        true,
        None,
    )
}

fn snack_now() -> Snack {
    Snack::new(
        crate::i18n::tn(3, "{n} download paused", "{n} downloads paused"),
        Some(crate::i18n::t("Undo").to_owned()),
        Vec::new(),
    )
}

/// A phone list's finger scrolling, between frames: where its viewport was, how far it scrolls,
/// the finger's last place and recent path, and the fling's speed (points per second).
#[derive(Clone, Default)]
struct TouchScroll {
    rect: Option<Rect>,
    max: f32,
    offset: f32,
    vel: f32,
    last_y: Option<f32>,
    path: Vec<(f64, f32)>,
}

/// How far back the finger's path counts for a fling's speed (s): long enough for two frames
/// on a slow phone, short enough that a finger which stopped before lifting doesn't fling.
const FLING_WINDOW: f64 = 0.2;

/// The speed of a fling from the finger's path (time, y): from the oldest point in the last
/// [`FLING_WINDOW`] to the last one; none when the finger stayed still that long.
fn fling_speed(path: &[(f64, f32)]) -> f32 {
    let Some(&(t1, y1)) = path.last() else {
        return 0.0;
    };
    let Some(&(t0, y0)) = path.iter().find(|(t, _)| t1 - t <= FLING_WINDOW) else {
        return 0.0;
    };
    let dt = (t1 - t0) as f32;
    if dt < 0.008 { 0.0 } else { (y1 - y0) / dt }
}

/// A vertical list on the phone that follows the finger one to one and flings on.
///
/// egui's own drag-to-scroll loses ground on a phone: the movement in the frame the finger lifts
/// is dropped (the pointer is gone by then), a fling's speed needs three frames in 0.1 s (a busy
/// or slow phone has fewer, and the list stops dead), and until a first touch has been seen the
/// list has no drag area at all, so the first swipe after a start does nothing. Here the area
/// is there from the first frame, each frame moves the list by the finger's whole way since the
/// last one (the lift's frame too), and the speed comes from the finger's last 0.2 s. Mouse
/// wheels and scroll bars stay egui's. `key` must be stable across frames.
pub fn scroll<R>(
    ui: &mut Ui,
    key: Id,
    area: egui::ScrollArea,
    body: impl FnOnce(&mut Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let ctx = ui.ctx().clone();
    let mut st: TouchScroll = ctx.data(|d| d.get_temp(key)).unwrap_or_default();
    let (now, dt, decay) = ctx.input(|i| {
        (
            i.time,
            i.stable_dt.min(0.1),
            ui.spacing().scroll.kinetic.decay_time,
        )
    });
    // A phone has a touch screen before its first touch (egui knows of it only after one).
    let touch = cfg!(any(target_os = "android", test)) || ctx.input(|i| i.has_touch_screen());
    let mut moved = false;
    if touch
        && let Some(rect) = st.rect
        && st.max > 0.0
    {
        // Before the content: its buttons stay on top for taps, a drag anywhere is ours.
        let r = ui.interact(rect, key.with("drag"), Sense::drag());
        let y = ctx.input(|i| i.pointer.interact_pos()).map(|p| p.y);
        if r.drag_started() {
            st.vel = 0.0;
            st.path.clear();
            st.last_y = y;
        }
        if r.dragged() || r.drag_stopped() {
            if let (Some(y), Some(last)) = (y, st.last_y) {
                st.offset = (st.offset - (y - last)).clamp(0.0, st.max);
                st.last_y = Some(y);
                st.path.push((now, y));
                st.path.retain(|(t, _)| now - t <= FLING_WINDOW * 2.0);
            }
            moved = true;
        }
        if r.drag_stopped() {
            // The list goes on the way the finger went (the offset the other way).
            st.vel = -fling_speed(&st.path);
            st.path.clear();
            st.last_y = None;
        }
    }
    if !moved && st.vel != 0.0 {
        // Coasting, slowing as egui's own does (`decay_time`), stopped by an edge.
        let new_vel = st.vel * (-dt / decay.max(0.01)).exp();
        let next = st.offset + decay * (st.vel - new_vel);
        st.offset = next.clamp(0.0, st.max);
        st.vel = if next != st.offset || new_vel.abs() * decay < 0.5 {
            0.0
        } else {
            new_vel
        };
        moved = true;
        ctx.request_repaint();
    }
    let mut area = area.scroll_source(egui::scroll_area::ScrollSource {
        drag: egui::scroll_area::DragScroll::Never,
        ..Default::default()
    });
    if moved {
        area = area.vertical_scroll_offset(st.offset);
    }
    let out = area.show(ui, body);
    let max = (out.content_size.y - out.inner_rect.height()).max(0.0);
    // The first frame (or the first one with more than fits) has no drag area yet: one more
    // frame puts it there before a finger comes.
    if st.rect.is_none() || (st.max <= 0.0) != (max <= 0.0) {
        ctx.request_repaint();
    }
    st.rect = Some(out.inner_rect);
    st.max = max;
    st.offset = out.state.clamped_offset().y;
    ctx.data_mut(|d| d.insert_temp(key, st));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &egui::Context, t: f64, mut f: impl FnMut(&egui::Context)) {
        let input = egui::RawInput {
            time: Some(t),
            ..Default::default()
        };
        let mut out = ctx.run_pass(input, |ctx| f(ctx));
        out.textures_delta.clear();
    }

    /// WCAG's contrast ratio of two colours.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// MDM's palette, light and dark (#2466): every text pair reads at 4.5:1 or more, every
    /// control's edge and a progress bar's fill at 3:1 (WCAG 1.4.3 and 1.4.11), on each surface
    /// it is drawn on.
    #[test]
    fn the_palette_reads() {
        for (mode, t) in [("light", LIGHT), ("dark", DARK)] {
            let pages = [t.surface, t.container_low, t.container, t.container_high];
            let text: [(&str, Color32, &[Color32]); 13] = [
                ("on_surface", t.on_surface, &pages),
                ("on_surface_variant", t.on_surface_variant, &pages),
                ("text_tertiary", t.text_tertiary, &[t.surface, t.container]),
                ("primary", t.primary, &pages),
                ("success", t.success, &[t.surface, t.container]),
                ("warning", t.warning, &[t.surface, t.container]),
                ("error", t.error, &[t.surface, t.container]),
                ("on_primary", t.on_primary, &[t.primary]),
                (
                    "on_primary_container",
                    t.on_primary_container,
                    &[t.primary_container],
                ),
                (
                    "on_secondary_container",
                    t.on_secondary_container,
                    &[t.secondary_container],
                ),
                ("on_go", t.on_go, &[t.go]),
                ("on_error", t.on_error, &[t.error]),
                (
                    "on_error_container",
                    t.on_error_container,
                    &[t.error_container],
                ),
            ];
            for (name, ink, under) in text {
                for &face in under {
                    let r = contrast(ink, face);
                    assert!(r >= 4.5, "{mode} {name} on {face:?}: {r:.2}");
                }
            }
            for (name, ink, face, need) in [
                ("on_inverse", t.on_inverse, t.inverse, 4.5),
                ("inverse_primary", t.inverse_primary, t.inverse, 4.5),
                ("outline", t.outline, t.surface, 3.0),
                ("outline", t.outline, t.container, 3.0),
                ("progress fill", t.primary, t.progress_track, 3.0),
            ] {
                let r = contrast(ink, face);
                assert!(r >= need, "{mode} {name}: {r:.2}");
            }
        }
    }

    /// Green by law (#2466): MDM's green fills only what starts or restarts a download, at
    /// most one a screen. Each `Style::Go` in the app's code is one of those (Start download,
    /// Download now, a look-up's Try again, Redownload, a queue page's Start now, a grabber's
    /// Start, a download's or a torrent's Resume, a batch's Add, the video sheet's Download, the
    /// Home page's Add link);
    /// a new one means checking the rule, then this list.
    #[test]
    fn green_only_starts_downloads() {
        let allowed: &[(&str, usize)] = &[
            ("archtest.rs", 1),
            ("batchphone.rs", 1),
            ("dialogs.rs", 2),
            ("galleryphone.rs", 1),
            ("grabberphone.rs", 1),
            // The button's own match arm, and the parts page's Start download.
            ("phonekit.rs", 2),
            // The Home page's Add link, drawn once nothing is left to download.
            ("phone.rs", 1),
            ("phonesystem.rs", 1),
            ("phonetorrent.rs", 1),
            ("progress.rs", 1),
            ("torrentphone.rs", 1),
            ("videodlg.rs", 1),
            ("videophone.rs", 1),
        ];
        // Split, so this test's own text isn't counted.
        let go = concat!("Style::", "Go");
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            // Every `Style::Go` outside comments (not `Style::Golden`, were there one).
            let n: usize = text
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .map(|l| {
                    l.match_indices(go)
                        .filter(|(at, m)| {
                            l[at + m.len()..]
                                .chars()
                                .next()
                                .is_none_or(|c| !c.is_alphanumeric() && c != '_')
                        })
                        .count()
                })
                .sum();
            if n > 0 {
                found.push((path.file_name().unwrap().to_string_lossy().into_owned(), n));
            }
        }
        found.sort();
        let mut want: Vec<(String, usize)> =
            allowed.iter().map(|(f, n)| ((*f).to_owned(), *n)).collect();
        want.sort();
        assert_eq!(
            found, want,
            "a green button was added or removed: see Style"
        );
    }

    /// One text field (#2466): the phone's screens draw text boxes only through
    /// [`outlined`] (its one line and its several), besides the search bars (the top app bar's,
    /// Settings', phonekit's own). A new `TextEdit` in a phone file is a second design.
    #[test]
    fn one_text_field() {
        let allowed: &[(&str, usize)] = &[
            // outlined's one line and several lines.
            ("phonekit.rs", 2),
            // The one-line box every search box uses (the search bar, the top app bar's,
            // Settings'), which selects as the fields do (#2556).
            ("phonesel.rs", 1),
        ];
        // Split, so this test's own text isn't counted.
        let (one, several) = (
            concat!("TextEdit::", "singleline("),
            concat!("TextEdit::", "multiline("),
        );
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let phone = name.starts_with("phone") || name.ends_with("phone.rs");
            if !phone || path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let n = text
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .map(|l| l.matches(one).count() + l.matches(several).count())
                .sum::<usize>();
            if n > 0 {
                found.push((name, n));
            }
        }
        found.sort();
        let mut want: Vec<(String, usize)> =
            allowed.iter().map(|(f, n)| ((*f).to_owned(), *n)).collect();
        want.sort();
        assert_eq!(
            found, want,
            "a phone file draws its own text box: use outlined"
        );
    }

    /// The phone's colours are MDM's own: the desktop's theme (Classic's Windows blue, Emerald's
    /// green...) doesn't reach them.
    #[test]
    fn the_palette_is_mdms_blue() {
        assert_eq!(LIGHT.primary, Color32::from_rgb(0x1F, 0x63, 0xD6));
        assert_eq!(DARK.primary, Color32::from_rgb(0x8D, 0xB5, 0xFF));
        assert_ne!(LIGHT.primary, crate::palette::CLASSIC.light.accent);
    }

    /// A sheet shut and opened again over its page comes over the page again (#2454: the page
    /// rose above it each frame, and the sheet came back under it, unseen).
    #[test]
    fn a_sheet_opened_again_is_over_its_page() {
        let ctx = egui::Context::default();
        let page = Id::unique("test-page");
        let sheet = Id::unique("test-sheet");
        let mut t = 0.0;
        let run = |with_sheet: bool, t: &mut f64| {
            for _ in 0..4 {
                *t += 0.1;
                frame(&ctx, *t, |ctx| {
                    let _ = super::page(ctx, page, "", false, with_sheet, |_| {}, 0.0, |_, _| {});
                    if with_sheet {
                        let _ = sheet_with_footer(ctx, sheet, None, |_| {}, 0.0, |_, _| {});
                    }
                });
            }
        };
        run(true, &mut t);
        run(false, &mut t);
        run(true, &mut t);
        // The sheet's face, at the screen's bottom.
        let r = ctx.content_rect();
        let bottom = pos2(r.center().x, r.max.y - 10.0);
        assert_eq!(
            ctx.layer_id_at(bottom),
            Some(egui::LayerId::new(egui::Order::Foreground, sheet))
        );
    }

    /// A short wait shows no loader; a longer one shows it after 300 ms and keeps it 500 ms at
    /// least, even when the work ends just after.
    #[test]
    fn the_gate_waits_then_holds() {
        let ctx = egui::Context::default();
        let id = Id::unique("g");
        let mut seen = Vec::new();
        for (t, busy) in [
            (0.0, true),
            (0.2, true),
            (0.25, false),
            (0.5, false),
            (1.0, true),
            (1.29, true),
            (1.31, true),
            (1.4, false),
            (1.7, false),
            (1.82, false),
        ] {
            frame(&ctx, t, |ctx| seen.push(gate(ctx, id, busy)));
        }
        assert_eq!(
            seen,
            [
                false, false, false, false, false, false, true, true, true, false
            ]
        );
    }

    /// A list follows the finger one to one on a slow phone (a frame every 0.1 s), the lift's
    /// frame included, and flings on after it; the first swipe works without an earlier touch.
    #[test]
    fn a_list_follows_the_finger_and_flings() {
        use egui::{Event, PointerButton, TouchDeviceId, TouchId, TouchPhase};
        let ctx = egui::Context::default();
        let touch = |phase, y: f32| Event::Touch {
            device_id: TouchDeviceId(1),
            id: TouchId(0),
            phase,
            pos: pos2(200.0, y),
            force: None,
        };
        let press = |pressed, y: f32| Event::PointerButton {
            pos: pos2(200.0, y),
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let moved = |y: f32| {
            vec![
                touch(TouchPhase::Move, y),
                Event::PointerMoved(pos2(200.0, y)),
            ]
        };
        let mut lift = moved(100.0);
        lift.extend([
            touch(TouchPhase::End, 100.0),
            press(false, 100.0),
            Event::PointerGone,
        ]);
        let frames: Vec<(f64, Vec<Event>)> = vec![
            (0.0, vec![]),
            (0.1, vec![]),
            (
                0.2,
                vec![
                    touch(TouchPhase::Start, 700.0),
                    Event::PointerMoved(pos2(200.0, 700.0)),
                    press(true, 700.0),
                ],
            ),
            (0.3, moved(500.0)),
            (0.4, moved(300.0)),
            (0.5, lift),
            (0.6, vec![]),
        ];
        let mut offsets = Vec::new();
        for (t, events) in frames {
            let input = egui::RawInput {
                time: Some(t),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 800.0))),
                events,
                ..Default::default()
            };
            let mut now = 0.0;
            let mut out = ctx.run_ui(input, |ui| {
                let out = scroll(
                    ui,
                    Id::unique("t-scroll"),
                    egui::ScrollArea::vertical().auto_shrink([false, false]),
                    |ui| {
                        for _ in 0..100 {
                            ui.allocate_exact_size(vec2(300.0, 50.0), Sense::click());
                        }
                    },
                );
                now = out.state.clamped_offset().y;
            });
            offsets.push(now);
            out.textures_delta.clear();
        }
        // Frames: two quiet, the press, 200 and 200 more, the last 200 with the lift, a coast.
        assert_eq!(&offsets[..6], &[0.0, 0.0, 0.0, 200.0, 400.0, 600.0]);
        assert!(offsets[6] > 700.0, "{offsets:?}");
    }

    /// The type roles grow with the font scale; line heights with them.
    #[test]
    fn text_scales_with_the_font_size() {
        set_text_scale(1.0);
        let base = Type::BodyLarge.line();
        set_text_scale(2.0);
        let big = Type::BodyLarge.line();
        set_text_scale(5.0);
        let capped = Type::BodyLarge.line();
        set_text_scale(1.0);
        if cfg!(target_os = "android") || std::env::var_os("MDM_FONT_SCALE").is_none() {
            assert_eq!(base, 24.0);
            assert_eq!(big, 48.0);
            assert_eq!(capped, 48.0);
        }
    }
}

// --- B ---------------------------------------------------------------------------------------
// Agent B's parts (a download's screens): the lead reconciles them with the kit above.

/// [`dialog`] that Back cancels (a dialog leaves Back to its caller).
pub fn dialog_back(ctx: &egui::Context, id: Id, d: &mut Dialog) -> DialogOut {
    let back = back_pressed(ctx);
    let out = dialog(ctx, id, d);
    if back { DialogOut::Cancelled } else { out }
}

/// What an [`ask_sheet`]'s taps asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskOut {
    Open,
    /// Back, a tap above it, dragged down.
    Closed,
    /// One of its rows tapped.
    Row(usize),
    /// One of its footer's buttons tapped.
    Button(usize),
}

/// A question or a piece of news as a bottom sheet: its `lines` (Body Medium, each in its own
/// colour, wrapped, never cut), then `rows` (full-width [`Row`]s: a tap answers with the row's
/// index), and up to two buttons across its footer, always in reach (the last one is the main
/// action, as Android puts it at the end). Back, a tap above it or dragging it down closes it.
pub fn ask_sheet(
    ctx: &egui::Context,
    id: Id,
    title: &str,
    lines: &[(&str, Color32)],
    rows: &[Row],
    buttons: &[(&str, Style, bool)],
) -> AskOut {
    let foot_h = if buttons.is_empty() {
        0.0
    } else {
        16.0 + dp::TOUCH + 16.0
    };
    let (row, button, closed) = sheet_with_footer(
        ctx,
        id,
        Some(title),
        |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let w = ui.available_width();
            for (text, color) in lines {
                if text.is_empty() {
                    continue;
                }
                let g = layout(ui, text, Type::BodyMedium.font(), *color, w - 2.0 * 24.0, 0);
                let (r, _) = ui.allocate_exact_size(vec2(w, g.size().y + 8.0), Sense::hover());
                draw_from_start(ui, g, start_x(r, 24.0), r.min.y);
            }
            if !lines.is_empty() && !rows.is_empty() {
                ui.add_space(8.0);
            }
            let mut hit = None;
            for (k, r) in rows.iter().enumerate() {
                if self::row(ui, id.with(("ask-row", k)), r).clicked() {
                    hit = Some(k);
                }
            }
            hit
        },
        foot_h,
        |ui, foot| {
            if buttons.is_empty() {
                return None;
            }
            let n = buttons.len() as f32;
            let gap = 8.0;
            let bw = (foot.width() - 2.0 * dp::MARGIN - gap * (n - 1.0)) / n;
            let mut hit = None;
            for (k, (label, style, enabled)) in buttons.iter().enumerate() {
                // From the reading's start: the main action (the last) at its end.
                let x = start_x(foot, dp::MARGIN)
                    + if rtl() { -1.0 } else { 1.0 } * k as f32 * (bw + gap);
                let b = from_start(x, foot.min.y + 16.0, bw, dp::TOUCH);
                if button(
                    ui,
                    b,
                    id.with(("ask-button", k)),
                    label,
                    *style,
                    *enabled,
                    false,
                )
                .clicked()
                {
                    hit = Some(k);
                }
            }
            hit
        },
    );
    if let Some(k) = button {
        haptic();
        AskOut::Button(k)
    } else if let Some(k) = row {
        AskOut::Row(k)
    } else if closed {
        AskOut::Closed
    } else {
        AskOut::Open
    }
}

// --- C --- (agent C's parts: the adding screens; the lead reconciles them with the kit above)

/// What a [`page`] did this frame.
pub struct PageOut<R, F> {
    /// The body's answer (a page whose rows answer something reads it).
    #[allow(dead_code)]
    pub body: R,
    pub footer: F,
    /// The back arrow was tapped, or Back pressed while nothing over the page took it.
    pub back: bool,
}

/// A full-screen page over everything (a window the app opens from anywhere: Download video,
/// Add torrent...): the small top app bar with its back arrow and `title`, `body` scrolled under
/// it, and a footer `footer_h` dp tall that stays at the bottom, above the keyboard and the
/// system's bars (the page's main actions always in reach), parted from the body by a hairline.
/// Back (Escape) is taken only while `modal` is false: a dialog or a sheet over the page takes it
/// first (they are drawn after the page). `busy` runs the bar's indeterminate line.
#[allow(clippy::too_many_arguments)]
pub fn page<R, F>(
    ctx: &egui::Context,
    id: Id,
    title: &str,
    busy: bool,
    modal: bool,
    body: impl FnOnce(&mut Ui) -> R,
    footer_h: f32,
    footer: impl FnOnce(&mut Ui, Rect) -> F,
) -> PageOut<R, F> {
    float(ctx);
    let t = tones();
    let room = room(ctx);
    let screen = ctx.viewport_rect();
    let shown = opening(ctx, id, 0.25);
    let going = leaving(ctx, id, false);
    let key_back =
        !modal && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    // Opening, it comes in from the trailing side, as Android's pages do; going back, it goes
    // out the same way (the caller hears Back once it has gone).
    let (dx, opacity) = push_motion(room.width(), 0.15, shown, going.unwrap_or(0.0));
    ctx.set_transform_layer(
        egui::LayerId::new(egui::Order::Foreground, id),
        egui::emath::TSTransform::from_translation(vec2(dx, 0.0)),
    );
    // Each opening starts at the page's top: a new opening (the page not drawn in the pass
    // before) scrolls a list of its own.
    let gkey = id.with("kit-page-opening");
    let pass = ctx.cumulative_pass_nr();
    let (round, last) = ctx
        .data(|d| d.get_temp::<(u64, u64)>(gkey))
        .unwrap_or((0, 0));
    let new = !(last > 0 && last + 1 >= pass);
    let round = if new { round + 1 } else { round };
    // Over what was drawn before it (a page opened from another, Helpers from Download video),
    // as it opens only: the sheets and dialogs drawn after it come over it in turn. Raised every
    // frame, it went over a sheet of its own that was shut for a while (Quality's, #2454): egui
    // keeps the order of the layers that all ask for the top in one frame, so the sheet,
    // opened again, stayed under the page, unseen, and its page looked dead to the touch.
    if new {
        ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, id));
    }
    ctx.data_mut(|d| d.insert_temp(gkey, (round, pass)));
    let out = egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .movable(false)
        .constrain(false)
        .fade_in(false)
        .interactable(going.is_none())
        .show(ctx, |ui| {
            ui.multiply_opacity(opacity);
            ui.set_min_size(screen.size());
            ui.set_max_size(screen.size());
            // The page takes the taps that miss its controls; behind the bars too.
            let face = ui.interact(screen, id.with("face"), Sense::click());
            let name = title.to_owned();
            face.widget_info(move || egui::WidgetInfo::labeled(egui::Role::Window, true, &name));
            ui.painter().rect_filled(screen, 0.0, t.surface);
            let bar = Rect::from_min_size(room.min, vec2(room.width(), dp::APP_BAR));
            let foot = Rect::from_min_max(pos2(room.min.x, room.max.y - footer_h), room.max);
            let inner =
                Rect::from_min_max(pos2(room.min.x, bar.max.y), pos2(room.max.x, foot.min.y));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
            child.set_clip_rect(inner.intersect(ui.clip_rect()));
            let scroll = crate::phonekit::scroll(
                &mut child,
                egui::Id::unique(id.with(("scroll", round))),
                egui::ScrollArea::vertical()
                    .id_salt(id.with(("scroll", round)))
                    .auto_shrink([false, false]),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let r = body(ui);
                    ui.add_space(24.0);
                    r
                },
            );
            let scrolled = scroll.state.clamped_offset().y > 1.0;
            let body_out = scroll.inner;
            if footer_h > 0.0 {
                ui.painter().rect_filled(
                    Rect::from_min_max(foot.min, pos2(foot.max.x, screen.max.y)),
                    0.0,
                    t.surface,
                );
                ui.painter().hline(
                    foot.x_range(),
                    foot.min.y,
                    egui::Stroke::new(1.0, t.outline_variant),
                );
            }
            let mut foot_ui = ui.new_child(egui::UiBuilder::new().max_rect(foot));
            foot_ui.set_clip_rect(foot.intersect(ui.clip_rect()));
            let foot_out = footer(&mut foot_ui, foot);
            // The status bar's strip above the bar is the bar's colour.
            ui.painter().rect_filled(
                Rect::from_min_max(screen.min, pos2(screen.max.x, room.min.y)),
                0.0,
                if scrolled { t.container } else { t.surface },
            );
            let spec = Bar {
                title,
                nav: Nav::Back,
                actions: &[],
                scrolled,
                busy,
            };
            let tapped = app_bar(ui, bar, id.with("bar"), &spec).nav;
            PageOut {
                body: body_out,
                footer: foot_out,
                back: tapped || key_back,
            }
        })
        .inner;
    PageOut {
        back: went_back(ctx, id, going, out.back),
        ..out
    }
}

/// `id`'s page moves with the whole screen this frame (Android's own motion between the app's
/// screen and the browser's carries it: Download video opened from the browser): it neither
/// comes in nor goes out by itself, which would move it twice.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn moves_with_screen(ctx: &egui::Context, id: Id) {
    opened(ctx, id);
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(id.with("kit-with-screen"), pass));
}

/// Back on a page that slides in ([`page`], [`page_plain`]): asked (`asked`) it starts the page
/// going out ([`leaving`]); true once it has gone (`going` reached 1), when its owner lets it go.
fn went_back(ctx: &egui::Context, id: Id, going: Option<f32>, asked: bool) -> bool {
    let pass = ctx.cumulative_pass_nr();
    let with_screen = ctx
        .data(|d| d.get_temp::<u64>(id.with("kit-with-screen")))
        .is_some_and(|at| at == pass);
    let gone = match going {
        Some(g) => g >= 1.0,
        None if asked && with_screen => true,
        None if asked => leaving(ctx, id, true).is_some_and(|g| g >= 1.0),
        None => false,
    };
    if gone {
        left(ctx, id);
    }
    gone
}

/// The height [`footer_pair`] `id` needs (as it found when last drawn): one row of two buttons,
/// or two rows where a label doesn't fit half the width (a long language, a large font).
pub fn footer_pair_h(ctx: &egui::Context, id: Id) -> f32 {
    ctx.data(|d| d.get_temp(id.with("kit-footer-h")))
        .unwrap_or(16.0 + 40.0 + 16.0)
}

/// Two buttons across a footer `foot` (screen): a secondary one at the start and the page's
/// main action at the end, each half the room (16 dp margins, 8 dp apart); where either label
/// doesn't fit its half, one above the other, the main action on top, never cut. The page's
/// footer is [`footer_pair_h`] tall. Returns their taps (secondary, main).
#[allow(clippy::too_many_arguments)]
pub fn footer_pair(
    ui: &mut Ui,
    foot: Rect,
    id: Id,
    second: &str,
    second_on: bool,
    main: &str,
    main_style: Style,
    main_on: bool,
) -> (bool, bool) {
    let half = (foot.width() - 2.0 * dp::MARGIN - 8.0) / 2.0;
    let full = foot.width() - 2.0 * dp::MARGIN;
    let stacked = button_width(ui, second) > half || button_width(ui, main) > half;
    // Stacked, each as tall as its label needs across the width (two lines at most).
    let (ha, hb) = if stacked {
        (button_h(ui, second, full), button_h(ui, main, full))
    } else {
        (40.0, 40.0)
    };
    let need = if stacked {
        16.0 + hb + 8.0 + ha + 16.0
    } else {
        16.0 + 40.0 + 16.0
    };
    let hkey = id.with("kit-footer-h");
    if ui.ctx().data(|d| d.get_temp::<f32>(hkey)) != Some(need) {
        ui.ctx().data_mut(|d| d.insert_temp(hkey, need));
        ui.ctx().request_repaint();
    }
    let (a, b) = if stacked {
        let y = foot.max.y - 16.0 - ha;
        (
            from_start(start_x(foot, dp::MARGIN), y, full, ha),
            from_start(start_x(foot, dp::MARGIN), y - 8.0 - hb, full, hb),
        )
    } else {
        let y = foot.max.y - 16.0 - 40.0;
        (
            from_start(start_x(foot, dp::MARGIN), y, half, 40.0),
            from_start(start_x(foot, dp::MARGIN + half + 8.0), y, half, 40.0),
        )
    };
    let s = button(
        ui,
        a,
        id.with("second"),
        second,
        Style::Outlined,
        second_on,
        false,
    )
    .clicked();
    let m = button(ui, b, id.with("main"), main, main_style, main_on, false).clicked();
    (s, m)
}

/// A paragraph across `ui`'s width with the page's margins: `text` wrapped (never cut) in
/// `font` and `color`, `top` and `bottom` dp around it; read by a screen reader as a label.
pub fn paragraph(ui: &mut Ui, text: &str, font: FontId, color: Color32, top: f32, bottom: f32) {
    let w = ui.available_width();
    let g = layout(ui, text, font, color, (w - 2.0 * dp::MARGIN).max(40.0), 0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, top + g.size().y + bottom), Sense::hover());
    draw_from_start(ui, g, start_x(rect, dp::MARGIN), rect.min.y + top);
    crate::winui::expose(&resp, egui::Role::Label, text, true, None);
}

/// A full-width button allocated where `ui` lays out next, with the page's margins (40 dp, its
/// touch target 48).
pub fn wide_button(
    ui: &mut Ui,
    id: Id,
    label: &str,
    style: Style,
    enabled: bool,
    busy: bool,
) -> Response {
    let w = ui.available_width();
    let h = button_h(ui, label, w - 2.0 * dp::MARGIN);
    let (rect, _) = ui.allocate_exact_size(vec2(w, h + 16.0), Sense::hover());
    let b = Rect::from_min_size(
        pos2(rect.min.x + dp::MARGIN, rect.min.y + 8.0),
        vec2(w - 2.0 * dp::MARGIN, h),
    );
    button(ui, b, id, label, style, enabled, busy)
}

/// A time of a video or sound as people read it: `m:ss`, or `h:mm:ss` from an hour.
pub fn time_text(secs: u32) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// A time picked in a sheet ([`time_sheet`]): its title, the time (seconds) and the length it
/// can't pass.
#[derive(Clone, Debug, PartialEq)]
pub struct TimePick {
    pub title: String,
    pub secs: u32,
    pub length: u32,
}

/// What the time sheet's taps asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeOut {
    Open,
    Cancelled,
    Set(u32),
}

/// A time of a video picked in a bottom sheet: the time large, a slider across the video's
/// length for the rough place, then steps of a minute, ten seconds and a second each way for
/// the exact one; Set in its footer. Back, a tap above it or dragging it down cancels.
pub fn time_sheet(ctx: &egui::Context, id: Id, p: &mut TimePick) -> TimeOut {
    let length = p.length.max(1);
    let title = p.title.clone();
    let mut secs = p.secs.min(length);
    let (_, set, closed) = sheet_with_footer(
        ctx,
        id,
        Some(&title),
        |ui| {
            let t = tones();
            let w = ui.available_width();
            let big = time_text(secs);
            let g = layout(
                ui,
                &crate::i18n::ltr(&big),
                Type::HeadlineSmall.font(),
                t.on_surface,
                w,
                1,
            );
            let (r, resp) = ui.allocate_exact_size(vec2(w, g.size().y + 16.0), Sense::hover());
            let gw = g.size().x;
            ui.painter().galley(
                pos2(r.center().x - gw / 2.0, r.min.y + 4.0),
                g,
                t.on_surface,
            );
            crate::winui::expose(&resp, egui::Role::Label, &big, true, None);
            let (sr, _) = ui.allocate_exact_size(vec2(w, 56.0), Sense::hover());
            let track = sr.shrink2(vec2(dp::MARGIN, 4.0));
            let mut v = secs as f32;
            slider(
                ui,
                track,
                id.with("slider"),
                &mut v,
                0.0..=length as f32,
                1.0,
                &|x| time_text(x as u32),
            );
            secs = (v.round() as u32).min(length);
            // The steps, a row of six: a minute, ten seconds and a second back, then forward.
            let steps: [(i64, &str); 6] = [
                (-60, "\u{2212}60"),
                (-10, "\u{2212}10"),
                (-1, "\u{2212}1"),
                (1, "+1"),
                (10, "+10"),
                (60, "+60"),
            ];
            let (row, _) = ui.allocate_exact_size(vec2(w, 56.0), Sense::hover());
            let bw = (w - 2.0 * dp::MARGIN - 5.0 * 6.0) / 6.0;
            for (k, (d, label)) in steps.iter().enumerate() {
                let b = from_start(
                    start_x(row, dp::MARGIN + k as f32 * (bw + 6.0)),
                    row.min.y + 8.0,
                    bw,
                    40.0,
                );
                let next = (i64::from(secs) + d).clamp(0, i64::from(length)) as u32;
                if button(
                    ui,
                    b,
                    id.with(("step", k)),
                    &crate::i18n::ltr(label),
                    Style::Tonal,
                    next != secs,
                    false,
                )
                .clicked()
                {
                    secs = next;
                }
            }
        },
        16.0 + 40.0 + 16.0,
        |ui, foot| {
            let b = Rect::from_min_size(
                foot.min + vec2(dp::MARGIN, 16.0),
                vec2(foot.width() - 2.0 * dp::MARGIN, 40.0),
            );
            button(
                ui,
                b,
                id.with("set"),
                // i18n: the phone's time picker (a part of a video): its button that sets the time picked
                crate::i18n::t("Set"),
                Style::Primary,
                true,
                false,
            )
            .clicked()
        },
    );
    p.secs = secs;
    if closed {
        TimeOut::Cancelled
    } else if set {
        TimeOut::Set(secs)
    } else {
        TimeOut::Open
    }
}

// --- B (forms) ---
// A download's pages (Properties, Connection settings, Torrent settings, Torrent files): a
// full-screen page with Back, and a row that only shows a value. The lead reconciles them with
// the parts above.

/// A full-screen page over the app (a download's Properties, its Connection settings): the small
/// top app bar with Back and `title`, then `body` scrolled under it on the page's surface. It
/// comes in from the trailing side. Back (Escape) goes back unless `modal`: what floats over it
/// (a dialog, a sheet, a page over it) takes Back first. Returns the body's answer and whether
/// it went back (Back, or the bar's arrow).
pub fn page_plain<R>(
    ctx: &egui::Context,
    id: Id,
    title: &str,
    modal: bool,
    body: impl FnOnce(&mut Ui) -> R,
) -> (R, bool) {
    let (r, (), back) = page_plain_footer(ctx, id, title, modal, body, 0.0, |_, _| ());
    (r, back)
}

/// A [`page_plain`] with a footer `footer_h` dp tall that stays at its bottom, above the
/// system's bars, parted from the body by a hairline (a list's summary of what is chosen, as
/// [`page`]'s main actions). `footer` draws in its rect (screen). Returns the body's answer, the
/// footer's and whether it went back.
pub fn page_plain_footer<R, F>(
    ctx: &egui::Context,
    id: Id,
    title: &str,
    modal: bool,
    body: impl FnOnce(&mut Ui) -> R,
    footer_h: f32,
    footer: impl FnOnce(&mut Ui, Rect) -> F,
) -> (R, F, bool) {
    float(ctx);
    let t = tones();
    let room = room(ctx);
    let screen = ctx.viewport_rect();
    let shown = opening(ctx, id, 0.25);
    // Pages over pages (Torrent files over Properties): Back is the one drawn last's, as it is
    // drawn over the others. Each frame's pages, in order, and the last frame's.
    let pass = ctx.cumulative_pass_nr();
    let stack_key = Id::unique("kit-page-stack");
    let top = ctx.data_mut(|d| {
        let (at, now, last) = d.get_temp_mut_or_default::<(u64, Vec<Id>, Vec<Id>)>(stack_key);
        if *at != pass {
            *last = std::mem::take(now);
            *at = pass;
        }
        now.push(id);
        (
            last.last() == Some(&id) || !last.contains(&id),
            !last.contains(&id),
        )
    });
    let (top, new) = top;
    // Opened over another page: drawn over it (egui keeps an area's place from its last time).
    if new {
        ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, id));
    }
    let going = leaving(ctx, id, false);
    let back_key =
        top && !modal && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    // In from the trailing side; going back, out the same way (see `page`).
    let (dx, opacity) = push_motion(room.width(), 0.25, shown, going.unwrap_or(0.0));
    ctx.set_transform_layer(
        egui::LayerId::new(egui::Order::Foreground, id),
        egui::emath::TSTransform::from_translation(vec2(dx, 0.0)),
    );
    let (answer, foot_out, asked) = egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .movable(false)
        .constrain(false)
        .fade_in(false)
        .interactable(going.is_none())
        .show(ctx, |ui| {
            ui.multiply_opacity(opacity);
            ui.set_min_size(screen.size());
            // The page takes the taps its rows don't (nothing under it gets them), and is a
            // window for a screen reader, named by its title.
            let face = ui.interact(screen, id.with("face"), Sense::click());
            let name = title.to_owned();
            face.widget_info(move || egui::WidgetInfo::labeled(egui::Role::Window, true, &name));
            ui.painter().rect_filled(screen, 0.0, t.surface);
            let _surface = crate::winui::Surface::enter(room.min.x, room.max.x);
            let bar = Rect::from_min_size(room.min, vec2(room.width(), dp::APP_BAR));
            let foot = Rect::from_min_max(pos2(room.min.x, room.max.y - footer_h), room.max);
            let below =
                Rect::from_min_max(pos2(room.min.x, bar.max.y), pos2(room.max.x, foot.min.y));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(below));
            child.set_clip_rect(below.intersect(ui.clip_rect()));
            let scroll = crate::phonekit::scroll(
                &mut child,
                egui::Id::unique(id.with("scroll")),
                egui::ScrollArea::vertical()
                    .id_salt(id.with("scroll"))
                    .auto_shrink([false, false]),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let r = body(ui);
                    ui.add_space(24.0);
                    r
                },
            );
            let scrolled = scroll.state.clamped_offset().y > 1.0;
            if footer_h > 0.0 {
                ui.painter().rect_filled(
                    Rect::from_min_max(foot.min, pos2(foot.max.x, screen.max.y)),
                    0.0,
                    t.surface,
                );
                ui.painter().hline(
                    foot.x_range(),
                    foot.min.y,
                    egui::Stroke::new(1.0, t.outline_variant),
                );
            }
            let mut foot_ui = ui.new_child(egui::UiBuilder::new().max_rect(foot));
            foot_ui.set_clip_rect(foot.intersect(ui.clip_rect()));
            let foot_out = footer(&mut foot_ui, foot);
            let spec = Bar {
                title,
                nav: Nav::Back,
                actions: &[],
                scrolled,
                busy: false,
            };
            let nav = app_bar(ui, bar, id.with("bar"), &spec).nav;
            (scroll.inner, foot_out, nav || back_key)
        })
        .inner;
    (answer, foot_out, went_back(ctx, id, going, asked))
}

/// A row that only shows a value: its label (Body Medium, the secondary colour) over the value
/// (Body Large, or `ink`), both wrapped whole (a path, an address), 16 dp from the sides. Its
/// value can be selected and copied ([`crate::phonesel`]).
pub fn info_row(ui: &mut Ui, label: &str, value: &str, ink: Option<Color32>) {
    let t = tones();
    let w = ui.available_width();
    let inner = (w - 2.0 * dp::MARGIN).max(40.0);
    let lg = layout(
        ui,
        label,
        Type::BodyMedium.font(),
        t.on_surface_variant,
        inner,
        0,
    );
    let vg = layout(
        ui,
        value,
        Type::BodyLarge.font(),
        ink.unwrap_or(t.on_surface),
        inner,
        0,
    );
    let (lh, vh) = (lg.size().y, vg.size().y);
    let h = (12.0 + lh + 2.0 + vh + 12.0).max(dp::ROW_TWO);
    // Its value is selected as Android's selectable text is (#2556): held, or tapped twice, the
    // word under the finger, then its handles and Copy, Select all over it.
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), crate::winui::pointer_only());
    let x = start_x(rect, dp::MARGIN);
    let y = rect.center().y - (lh + 2.0 + vh) / 2.0;
    draw_from_start(ui, lg, x, y);
    let mut vg = vg;
    let at = pos2(x, y + lh + 2.0);
    if !value.is_empty() {
        crate::phonesel::selectable(
            ui,
            crate::phonesel::Selectable {
                id: resp.id,
                galley: &mut vg,
                origin: at,
                touch: &resp,
            },
            crate::phonesel::Text::Value(value),
        );
    }
    draw_from_start(ui, vg, at.x, at.y);
    let speech = format!("{label}: {value}");
    crate::winui::expose(&resp, egui::Role::Label, &speech, true, None);
}

/// `id`'s area (a dialog's, a sheet's over a [`page`]) put over everything shown before it, as
/// egui keeps an area's place from the last time it was shown: `id`, to draw it with.
pub fn on_top(ctx: &egui::Context, id: Id) -> Id {
    ctx.move_to_top(egui::LayerId::new(egui::Order::Foreground, id));
    id
}

/// A label without its colon ("Status:" as a row's title: "Status").
pub fn no_colon(s: &str) -> &str {
    s.trim_end_matches([':', '：', ' '])
}

/// Back (Escape) taken for what floats over a page (a [`dialog`], which leaves it to its
/// owner): true when it was pressed this frame.
pub fn back_pressed(ctx: &egui::Context) -> bool {
    ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
}

// --- D ---
// Agent D's parts (queues, the system's notices, the browser's ways back); the lead reconciles.

/// What a tap on a [`notice`] asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeOut {
    None,
    /// Its action (Allow, Retry).
    Action,
    /// Its × (it goes until something changes).
    Dismissed,
}

/// A notice over a page (Material's banner, in a card): its icon, what is wrong in a line or
/// two, its action under the text at the end, and a × when it can be put away. `at`: its place
/// (screen; its width, its top). Its height (with 8 dp under it), and what a tap asked for.
#[allow(clippy::too_many_arguments)]
pub fn notice(
    ui: &mut Ui,
    at: Rect,
    id: Id,
    ico: Ico,
    text: &str,
    action: Option<&str>,
    dismissible: bool,
) -> (f32, NoticeOut) {
    let t = tones();
    let lead = dp::MARGIN + dp::ICON + dp::MARGIN;
    let trail = if dismissible { dp::TOUCH } else { dp::MARGIN };
    let g = layout(
        ui,
        text,
        Type::BodyMedium.font(),
        t.on_surface,
        at.width() - lead - trail,
        0,
    );
    let gh = g.size().y;
    let h = 16.0 + gh.max(dp::ICON) + if action.is_some() { 8.0 + 40.0 } else { 0.0 } + 12.0;
    let card = Rect::from_min_size(at.min, vec2(at.width(), h));
    ui.painter().rect_filled(card, 12.0, t.secondary_container);
    icon(
        ui.painter(),
        pos2(
            start_x(card, dp::MARGIN + dp::ICON / 2.0),
            card.min.y + 16.0 + dp::ICON / 2.0,
        ),
        dp::ICON,
        ico,
        t.primary,
        1.8,
    );
    draw_from_start(ui, g, start_x(card, lead), card.min.y + 16.0);
    let r = ui.interact(card, id.with("face"), Sense::hover());
    crate::winui::expose(&r, egui::Role::Alert, text, true, None);
    let mut out = NoticeOut::None;
    if dismissible
        && icon_button(
            ui,
            pos2(
                end_x(card, dp::TOUCH / 2.0),
                card.min.y + 4.0 + dp::TOUCH / 2.0,
            ),
            id.with("dismiss"),
            Ico::Close,
            crate::i18n::t("Dismiss"),
            t.on_surface_variant,
        )
        .clicked()
    {
        out = NoticeOut::Dismissed;
    }
    if let Some(a) = action {
        let bw = button_width(ui, a).min(card.width() - 2.0 * dp::MARGIN);
        let b = from_end(end_x(card, 8.0), card.max.y - 12.0 - 40.0, bw, 40.0);
        if button(ui, b, id.with("action"), a, Style::Text, true, false).clicked() {
            out = NoticeOut::Action;
        }
    }
    (h + 8.0, out)
}

/// A queue's card, full width where `ui` lays out next: its name (Title Medium), its lines (how
/// many wait, when it runs) in the secondary colour, a dot in the accent while it runs, and its
/// button (Start / Stop) at the end. The card's response (a tap opens the queue) and whether
/// the button was tapped.
#[allow(clippy::too_many_arguments)]
pub fn queue_card(
    ui: &mut Ui,
    id: Id,
    title: &str,
    lines: &[String],
    button_label: &str,
    style: Style,
    running: bool,
    enabled: bool,
) -> (Response, bool) {
    let t = tones();
    let width = ui.available_width();
    let inner_x = 12.0;
    let bw = button_width(ui, button_label).min(width * 0.45);
    let text_w = width - 2.0 * inner_x - 2.0 * dp::MARGIN - bw - 8.0;
    let tg = layout(ui, title, Type::TitleMedium.font(), t.on_surface, text_w, 2);
    let body = lines.join("\n");
    let bg = layout(
        ui,
        &body,
        Type::BodyMedium.font(),
        t.on_surface_variant,
        text_w,
        0,
    );
    let h = (16.0 + tg.size().y + 4.0 + bg.size().y + 16.0).max(dp::ROW_TWO);
    let (rect, _) = ui.allocate_exact_size(vec2(width, h + 8.0), Sense::hover());
    let card = Rect::from_min_max(
        pos2(rect.min.x + inner_x, rect.min.y),
        pos2(rect.max.x - inner_x, rect.min.y + h),
    );
    let resp = ui.interact(card, id, Sense::click());
    ui.painter().rect_filled(card, 16.0, t.container);
    pressed(ui, card, &resp, 16.0, t.on_surface);
    let x = start_x(card, dp::MARGIN);
    let th = tg.size().y;
    if running {
        let dot = if rtl() { x - 4.0 } else { x + 4.0 };
        ui.painter()
            .circle_filled(pos2(dot, card.min.y + 16.0 + th / 2.0), 4.0, t.go);
    }
    let tx = if running {
        if rtl() { x - 14.0 } else { x + 14.0 }
    } else {
        x
    };
    draw_from_start(ui, tg, tx, card.min.y + 16.0);
    draw_from_start(ui, bg, x, card.min.y + 16.0 + th + 4.0);
    let b = from_end(end_x(card, dp::MARGIN), card.center().y - 20.0, bw, 40.0);
    let tapped = button(
        ui,
        b,
        id.with("button"),
        button_label,
        style,
        enabled,
        false,
    )
    .clicked();
    let speech = format!("{title}. {body}");
    crate::winui::expose(&resp, egui::Role::Button, &speech, true, None);
    (resp, tapped)
}

/// The days of the week as round toggles across `ui`'s width (an alarm clock's): `labels` in
/// the order shown, each on or off. The one a tap turned over.
pub fn day_toggles(ui: &mut Ui, id: Id, labels: &[String], on: &[bool]) -> Option<usize> {
    let t = tones();
    let width = ui.available_width();
    let n = labels.len().max(1) as f32;
    let size = ((width - 2.0 * dp::MARGIN) / n - 4.0).clamp(32.0, 48.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, size + 16.0), Sense::hover());
    let step = (rect.width() - 2.0 * dp::MARGIN) / n;
    let mut out = None;
    for (k, (label, &is_on)) in labels.iter().zip(on).enumerate() {
        let i = if rtl() { labels.len() - 1 - k } else { k };
        let c = pos2(
            rect.min.x + dp::MARGIN + step * (i as f32 + 0.5),
            rect.center().y,
        );
        let hit = Rect::from_center_size(c, vec2(step.max(dp::TOUCH.min(step)), dp::TOUCH));
        let resp = ui.interact(hit, id.with(k), Sense::click());
        let (fill, ink) = if is_on {
            (t.primary, t.on_primary)
        } else {
            (t.container_high, t.on_surface)
        };
        ui.painter().circle_filled(c, size / 2.0, fill);
        if resp.is_pointer_button_down_on() {
            ui.painter().circle_filled(c, size / 2.0, state_layer(ink));
        }
        let g = label_galley(ui, label, Type::LabelLarge.font_capped(1.3), ink, size);
        let gs = g.size();
        ui.painter().galley(c - gs / 2.0, g, ink);
        crate::winui::expose(&resp, egui::Role::CheckBox, label, true, Some(is_on));
        if resp.clicked() {
            haptic();
            out = Some(k);
        }
    }
    out
}

/// How wide the navigation rail is for these labels: Material's 80 dp, wider (up to 128) when
/// a large font's or a long language's label needs it; a longer one wraps ([`nav_rail`]).
pub fn rail_width(ui: &Ui, labels: &[&str]) -> f32 {
    let font = Type::LabelMedium.font_capped(1.3);
    let widest = labels
        .iter()
        .map(|l| {
            ui.painter()
                .layout_no_wrap((*l).to_owned(), font.clone(), Color32::WHITE)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    (widest + 16.0).clamp(dp::NAV, 128.0)
}

/// The navigation rail at `rect` (screen, 80 dp wide, along the reading's start): a landscape
/// phone's or a tablet's [`nav_bar`], the same destinations stacked from the top, each icon in
/// its indicator over its label. The destination a tap asks for.
pub fn nav_rail(ui: &mut Ui, rect: Rect, id: Id, dests: &[Dest], chosen: usize) -> Option<usize> {
    let t = tones();
    ui.painter().rect_filled(rect, 0.0, t.container_low);
    let mut picked = None;
    // Each label on up to two lines, centred (a large font, a long language), never cut; the
    // cells grow with them.
    let font = Type::LabelMedium.font_capped(1.3);
    let wrap_w = rect.width() - 8.0;
    let galleys: Vec<_> = dests
        .iter()
        .map(|d| {
            let mut job = egui::text::LayoutJob::simple(
                d.label.to_owned(),
                font.clone(),
                t.on_surface,
                wrap_w,
            );
            job.wrap.max_rows = 2;
            job.halign = egui::Align::Center;
            ui.painter().layout_job(job)
        })
        .collect();
    let cell_h = galleys
        .iter()
        .map(|g| 4.0 + 32.0 + 4.0 + g.size().y + 8.0)
        .fold(72.0, f32::max);
    let top = rect.min.y + 12.0;
    for (k, d) in dests.iter().enumerate() {
        let cell = Rect::from_min_size(
            pos2(rect.min.x, top + cell_h * k as f32),
            vec2(rect.width(), cell_h),
        );
        let resp = ui.interact(cell, id.with(k), Sense::click());
        let on = k == chosen;
        let pill_c = pos2(cell.center().x, cell.min.y + 4.0 + 16.0);
        let p = ui.painter();
        if on {
            p.rect_filled(
                Rect::from_center_size(pill_c, vec2(56.0, 32.0)),
                16.0,
                t.secondary_container,
            );
        }
        if resp.is_pointer_button_down_on() {
            p.rect_filled(
                Rect::from_center_size(pill_c, vec2(56.0, 32.0)),
                16.0,
                state_layer(t.on_surface),
            );
        }
        let ink = if on {
            t.on_surface
        } else {
            t.on_surface_variant
        };
        icon(p, pill_c, dp::ICON, d.icon, ink, if on { 2.2 } else { 1.8 });
        // Centred on the cell (a centred job's galley is laid out round its middle).
        let g = galleys[k].clone();
        ui.painter().galley_with_override_text_color(
            pos2(cell.center().x, pill_c.y + 16.0 + 4.0),
            g,
            ink,
        );
        crate::winui::expose(&resp, egui::Role::Tab, d.label, true, Some(on));
        if resp.clicked() && !on {
            picked = Some(k);
        }
    }
    picked
}
