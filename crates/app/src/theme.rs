//! The look: light or dark (the mode), the active theme's colours and sizes (#45), the fonts,
//! and egui's own visuals built from them.

use egui::{CornerRadius, Stroke, Visuals};

use std::cell::Cell;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::palette::{CLASSIC, Metrics, Palette, Theme};

static DARK: AtomicBool = AtomicBool::new(true);

/// Is the UI in dark mode? IDM: dark when "View → Dark Mode support" is on and Windows' app
/// mode is dark (IDM 6.37); light otherwise. It picks the active theme's dark or light variant
/// ([`colors`]); whether that variant is a dark surface is [`dark_surface`].
pub fn dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

// ---- the active theme ------------------------------------------------------------------------
//
// Painters read colours and sizes hundreds of times a frame, from every window's thread: each
// thread keeps a reference to the active theme and looks again only when the generation moved
// (one atomic load per read, no lock, no allocation). A theme set from a file is leaked: it
// lives as long as the program (a few KB per change), so a reference to it never dangles.

static ACTIVE: RwLock<&'static Theme> = RwLock::new(&CLASSIC);
static GENERATION: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static SEEN: Cell<(u64, &'static Theme)> = const { Cell::new((0, &CLASSIC)) };
}

/// The active theme.
pub fn current() -> &'static Theme {
    let generation = GENERATION.load(Ordering::Acquire);
    SEEN.with(|seen| {
        let (at, theme) = seen.get();
        if at == generation {
            return theme;
        }
        let theme = *ACTIVE.read().unwrap_or_else(|e| e.into_inner());
        seen.set((generation, theme));
        theme
    })
}

/// The active theme's colours in the current mode.
pub fn colors() -> &'static Palette {
    current().palette(dark())
}

/// The active theme's sizes.
pub fn metrics() -> &'static Metrics {
    &current().metrics
}

/// Is what is drawn now a dark surface (light text on dark)? The classic look's dark variant
/// is; a theme says for each of its variants. Glyph rendering and the window captions follow it.
pub fn dark_surface() -> bool {
    colors().dark
}

/// Makes `theme` the active one.
pub fn set(theme: Theme) {
    let theme: &'static Theme = match crate::palette::builtins()
        .into_iter()
        .find(|b| **b == theme)
    {
        Some(builtin) => builtin,
        None => Box::leak(Box::new(theme)),
    };
    *ACTIVE.write().unwrap_or_else(|e| e.into_inner()) = theme;
    GENERATION.fetch_add(1, Ordering::AcqRel);
}

/// Makes the theme with this id the active one: a built-in, or a file in the themes folder
/// (`themefile`), or a theme file's path; Native is made from what the system says. A theme
/// that can't be read leaves the classic look, logged. Returns what was skipped or went wrong.
pub fn select(id: &str, ctx: &egui::Context) -> Vec<String> {
    let id = id.to_owned();
    *PICKING.lock().unwrap_or_else(|e| e.into_inner()) = None;
    // pywal's file is followed again only if this theme is made from it (`themefile::load_in`).
    crate::themefile::forget_pywal();
    *SELECTED.lock().unwrap_or_else(|e| e.into_inner()) = id.clone();
    if id.is_empty() || id == CLASSIC.id {
        set(CLASSIC.clone());
        return Vec::new();
    }
    if id == "native" {
        let system = crate::native::system(ctx);
        *NATIVE_SEEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(system);
        set(crate::native::theme(&system));
        return Vec::new();
    }
    let (loaded, followed) = crate::themefile::read(&id);
    take(&id, loaded, followed)
}

/// A theme file's theme, read (`themefile::read`), made the active one; pywal's file followed
/// from now on when the theme is made from it. One that can't be read leaves the classic look.
fn take(
    id: &str,
    loaded: Result<crate::themefile::Loaded, String>,
    followed: Option<crate::themefile::Followed>,
) -> Vec<String> {
    match loaded {
        Ok(loaded) => {
            crate::themefile::follow_pywal(followed);
            for w in &loaded.warnings {
                tracing::warn!("theme {id}: {w}");
            }
            set(loaded.theme);
            loaded.warnings
        }
        Err(e) => {
            tracing::warn!("theme {id}: {e}; the classic look instead");
            set(CLASSIC.clone());
            vec![e]
        }
    }
}

/// Whether [`select`] reads nothing from the disk for `id`: the classic look, Native, a
/// built-in.
fn built_in(id: &str) -> bool {
    id.is_empty()
        || id == CLASSIC.id
        || id == "native"
        || crate::palette::builtins().iter().any(|t| t.id == id)
}

/// A theme picked in View → Theme, read beside the window's thread (#1292): a theme file and its
/// icons (up to some hundred small files) are read on a thread of their own, and the theme in
/// use stays until [`poll_pick`] makes the new one active. A built-in is selected at once. True
/// when it was ([`select`]).
pub fn pick(id: &str, ctx: &egui::Context) -> bool {
    if built_in(id) {
        select(id, ctx);
        return true;
    }
    let id = id.to_owned();
    *PICKING.lock().unwrap_or_else(|e| e.into_inner()) = Some(id.clone());
    let ctx = ctx.clone();
    crate::launch::spawn("theme", move || {
        let (loaded, followed) = crate::themefile::read(&id);
        // Kept only while it is still the pick: a later pick's read isn't replaced by it.
        let picking = PICKING.lock().unwrap_or_else(|e| e.into_inner());
        if picking.as_deref() == Some(id.as_str()) {
            *PICKED.lock().unwrap_or_else(|e| e.into_inner()) = Some((id, loaded, followed));
        }
        drop(picking);
        ctx.request_repaint();
    });
    false
}

/// A theme file read for [`pick`]: its id, what was read, pywal's file to follow.
type Picked = (
    String,
    Result<crate::themefile::Loaded, String>,
    Option<crate::themefile::Followed>,
);

/// The theme [`pick`] reads now (the newest asked).
static PICKING: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
static PICKED: std::sync::Mutex<Option<Picked>> = std::sync::Mutex::new(None);

/// The theme [`pick`] read, made the active one, if it is still the one picked last (a later
/// pick wins): true when it was (the caller applies it: `apply_theme`, `apply_mode`).
pub fn poll_pick() -> bool {
    let Some((id, loaded, followed)) = PICKED.lock().unwrap_or_else(|e| e.into_inner()).take()
    else {
        return false;
    };
    let mut picking = PICKING.lock().unwrap_or_else(|e| e.into_inner());
    if picking.as_deref() != Some(id.as_str()) {
        return false;
    }
    *picking = None;
    drop(picking);
    crate::themefile::forget_pywal();
    *SELECTED.lock().unwrap_or_else(|e| e.into_inner()) = id.clone();
    take(&id, loaded, followed);
    true
}

/// Off-screen test runs only (MDM_OFFSCREEN): MDM_LAB_THEME names a file that gets the id of the
/// active theme (`Theme::id`: the classic look's when a theme file can't be read), once a whole
/// frame has been drawn with it, so `tools/lab/docs-shots.ps1` takes its picture when the theme
/// is on the window, not after a fixed pause (#2916). Called at every frame; it writes (on a
/// thread of its own) only when the theme in use is not the one last written.
pub fn lab_report(ctx: &egui::Context) {
    static STATE: std::sync::Mutex<(String, String)> =
        std::sync::Mutex::new((String::new(), String::new()));
    if !crate::offscreen() {
        return;
    }
    let Some(file) = std::env::var_os("MDM_LAB_THEME") else {
        return;
    };
    let id = current().id.to_string();
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let (written, seen) = &mut *state;
    if *written == id {
        *seen = id;
        return;
    }
    if *seen != id {
        // Applied in this frame: the next one is the first drawn with it.
        *seen = id;
        ctx.request_repaint();
        return;
    }
    *written = id.clone();
    drop(state);
    crate::launch::spawn("lab-theme", move || {
        let _ = std::fs::write(file, id);
    });
}

/// The id (or path) [`select`] was last given.
static SELECTED: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// The id (or path) of the theme chosen last.
pub fn selected() -> String {
    SELECTED.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// While the theme is made from pywal's colours (#45): read again when `wal` wrote them anew,
/// as it does for each new wallpaper; `lookwatch`'s thread reads it (#719), this takes what it
/// read while the theme and the file it follows are still those it was read for. A file that
/// doesn't read (half written as it was read) keeps the theme as it is, and is read again when
/// it is next written. True when the theme changed (the caller applies it: `apply_theme`,
/// `apply_mode`).
pub fn follow_pywal(files: Option<&crate::lookwatch::ThemeFiles>) -> bool {
    let Some(r) = files.and_then(|f| f.pywal.as_ref()) else {
        return false;
    };
    if selected() != r.id || crate::themefile::following_pywal().as_ref() != Some(&r.followed) {
        return false;
    }
    let id = &r.id;
    match &r.read {
        Ok((theme, _)) => {
            tracing::info!("theme {id}: pywal's colours changed, read again");
            set(theme.clone());
            crate::themefile::follow_pywal(r.follow.clone());
            true
        }
        Err(e) => {
            tracing::warn!("theme {id}: {e}; the theme kept until pywal's file is written again");
            crate::themefile::pywal_seen_as(r.written);
            false
        }
    }
}

/// The theme to start with: `MDM_THEME` (tests and screenshots: an id or a theme file's path),
/// else the setting.
pub fn startup_id(setting: &str) -> String {
    std::env::var("MDM_THEME")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| setting.to_owned())
}

/// Whether the theme `id` ([`startup_id`]) draws its own title bar (a caption look other than
/// the system's), read before the main window exists (Linux builds it without the window
/// manager's decorations then, unix::csd). The classic look and Native keep the system's; a
/// theme that can't be read leaves the classic look ([`select`]).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn draws_caption(id: &str) -> bool {
    if id.is_empty() || id == CLASSIC.id || id == "native" {
        return false;
    }
    crate::themefile::read(id)
        .0
        .is_ok_and(|l| l.theme.controls.caption != crate::palette::CaptionLook::System)
}

/// What the system said when Native was last made.
static NATIVE_SEEN: std::sync::Mutex<Option<crate::native::System>> = std::sync::Mutex::new(None);

/// While Native is the theme: made again when the system's accent or contrast changed. True
/// when it was (the caller applies it: `apply_theme`, `apply_mode`).
pub fn follow_system(ctx: &egui::Context) -> bool {
    if current().id != "native" {
        return false;
    }
    let system = crate::native::system(ctx);
    let mut seen = NATIVE_SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if *seen == Some(system) {
        return false;
    }
    *seen = Some(system);
    drop(seen);
    set(crate::native::theme(&system));
    true
}

/// Match egui's glyph rendering to the surface: a dark one thickens light-on-dark text
/// (`TwoCoverageMinusCoverageSq`), which makes black-on-white text look heavy, so a light one
/// uses plain coverage. The glyph atlas is shared, so this follows the main window's.
pub fn apply_mode(ctx: &egui::Context) {
    let dark_surface = dark_surface();
    let tf = if dark_surface {
        egui::epaint::FontColorTransferFunction::DARK_MODE_DEFAULT
    } else {
        egui::epaint::FontColorTransferFunction::LIGHT_MODE_DEFAULT
    };
    ctx.all_styles_mut(|s| s.visuals.text_options.color_transfer_function = tf);
    // egui's dark or light style is the mode's variant (`apply_theme` puts each variant into its
    // egui theme). It leaves the windows' captions alone (`apply`: `sync_window_theme`).
    ctx.set_theme(if dark() {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    // The window's own theme (caption, DWM): otherwise winit follows the system theme.
    ctx.send_viewport_cmd_to(
        egui::ViewportId::ROOT,
        egui::ViewportCommand::SetTheme(main_window_theme(dark_surface)),
    );
}

/// The main window's own theme for a dark (true) or light surface. macOS: the system's own (none
/// set) when it is the same, so that AppKit tells winit when the system's changes and the theme
/// check runs at once in the frame that wakes (#2529); set, winit hears no change of it.
fn main_window_theme(dark: bool) -> egui::SystemTheme {
    #[cfg(target_os = "macos")]
    if crate::unix::macos_system_dark() == Some(dark) {
        return egui::SystemTheme::SystemDefault;
    }
    system_theme(dark)
}

/// The winit window theme for a dark (true) or light caption.
pub fn system_theme(dark: bool) -> egui::SystemTheme {
    if dark {
        egui::SystemTheme::Dark
    } else {
        egui::SystemTheme::Light
    }
}

/// Decide the mode from the setting and the system's: Windows' app mode; on Linux the desktop's
/// preference (the freedesktop portal), else what the window system reports; on macOS the
/// application's appearance (the system's, live, #2529). True if it changed.
/// `always_dark` (View → Always dark, #60): dark whatever the system says, for desktops that
/// report no preference.
/// On Windows the registry is read by `lookwatch`'s thread, never this one (#719).
pub fn update(dark_mode_support: bool, always_dark: bool, ctx: &egui::Context) -> bool {
    #[cfg(windows)]
    let system_dark = crate::lookwatch::system(ctx).dark;
    #[cfg(target_os = "linux")]
    let system_dark = crate::unix::desktop_dark(ctx)
        .unwrap_or_else(|| ctx.system_theme() == Some(egui::Theme::Dark));
    // Android: the phone's own light or dark theme (its night mode), as the activity's
    // configuration says it.
    #[cfg(target_os = "android")]
    let system_dark = crate::android::system_dark()
        .unwrap_or_else(|| ctx.system_theme() == Some(egui::Theme::Dark));
    // macOS: the application's appearance, which follows the system's live; the window's (what
    // egui hears from winit) is the one MDM set (#2529).
    #[cfg(target_os = "macos")]
    let system_dark = crate::unix::macos_system_dark()
        .unwrap_or_else(|| ctx.system_theme() == Some(egui::Theme::Dark));
    #[cfg(not(any(
        windows,
        target_os = "linux",
        target_os = "android",
        target_os = "macos"
    )))]
    let system_dark = ctx.system_theme() == Some(egui::Theme::Dark);
    let want = wanted(dark_mode_support, always_dark, system_dark);
    let changed = DARK.swap(want, Ordering::Relaxed) != want;
    // macOS: the system's own change re-applies the mode even when MDM's stays (dark mode support
    // off, Always dark): the main window, following the system's when it was the same
    // (`main_window_theme`), is given MDM's again.
    #[cfg(target_os = "macos")]
    let changed = {
        static SYSTEM: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(u8::MAX);
        let now = u8::from(system_dark);
        (SYSTEM.swap(now, Ordering::Relaxed) != now) | changed
    };
    #[cfg(target_os = "android")]
    if changed {
        tracing::info!("dark mode: {want} (the phone's: {system_dark})");
    }
    changed
}

/// Did the desktop say its look changed since the last call, or the theme files? The watchers
/// count each change: on Linux the portal's and the theme settings' (`unix::desktop_generation`),
/// everywhere `lookwatch`'s (Windows' registry, the themes folder, pywal's file). The app's theme
/// check, otherwise every 2 s, then runs in the frame the change woke (#156, #719).
pub fn system_changed() -> bool {
    static WATCHED: AtomicU64 = AtomicU64::new(0);
    let now = crate::lookwatch::generation();
    let watched = WATCHED.swap(now, Ordering::Relaxed) != now;
    #[cfg(target_os = "linux")]
    {
        static SEEN: AtomicU64 = AtomicU64::new(0);
        let now = crate::unix::desktop_generation();
        (SEEN.swap(now, Ordering::Relaxed) != now) | watched
    }
    // Android: the activity's configuration changed (the phone's dark theme switched on or
    // off among others).
    #[cfg(target_os = "android")]
    {
        static SEEN: AtomicU64 = AtomicU64::new(0);
        let now = crate::android::config_generation();
        (SEEN.swap(now, Ordering::Relaxed) != now) | watched
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    watched
}

/// Dark or not: View → Always dark, else the system's mode while Dark Mode support is on.
fn wanted(dark_mode_support: bool, always_dark: bool, system_dark: bool) -> bool {
    always_dark || (dark_mode_support && system_dark)
}

/// A module's names for the active theme's colours: `pub NAME => role;` becomes `NAME()`, the
/// role's colour in the current mode ([`colors`]).
macro_rules! themed {
    ($($(#[$m:meta])* $vis:vis $name:ident => $role:ident;)*) => {$(
        $(#[$m])*
        #[allow(non_snake_case)]
        $vis fn $name() -> egui::Color32 {
            $crate::theme::colors().$role
        }
    )*};
}
pub(crate) use themed;

/// The system's fonts for the scripts the UI font lacks (D-019; nothing bundled): a key, the
/// files to try (in the fonts folder), the interface languages that need it. CJK fonts are large
/// (13–20 MB), so only the interface language's are loaded, and all of them while the language
/// picker shows every language by its own name ([`all_scripts`]). Windows: Segoe UI and Tahoma
/// already cover Arabic, Hebrew, Armenian and Georgian (not Windows 7's: it takes Georgian, and its
/// own font for each Indian script, on demand: [`FALLBACK_FONTS`]).
#[cfg(windows)]
const SCRIPT_FONTS: &[(&str, &[&str], &[&str])] = &[
    ("han-sc", HAN_SC, &["zh-hans"]),
    ("han-tc", HAN_TC, &["zh-hant"]),
    ("japanese", JAPANESE, &["ja"]),
    ("hangul", HANGUL, &["ko"]),
    (
        "indic",
        &["Nirmala.ttc", "Nirmala.ttf"],
        &[
            "as", "bn", "gu", "hi", "kn", "kok", "ml", "mr", "ne", "or", "pa", "ta", "te", "si",
        ],
    ),
    ("southeast-asian", &["LeelawUI.ttf"], &["km", "lo", "th"]),
    ("ethiopic", &["ebrima.ttf"], &["am"]),
    ("cherokee", &["gadugi.ttf"], &["chr"]),
];

/// Windows' Simplified Chinese fonts, best first (#1605): Microsoft YaHei (a collection since
/// Windows 8, a single font on Windows 7), DengXian (Windows 10 and later), SimSun, SimHei. A
/// Windows without the first (Windows 7's is `msyh.ttf`; a copy whose fonts were stripped) has
/// one of the others, which have every Simplified character; a Japanese font has the characters
/// Chinese shares with Japanese, in their Japanese shapes, and few of the Simplified-only ones.
#[cfg(windows)]
const HAN_SC: &[&str] = &[
    "msyh.ttc",
    "msyh.ttf",
    "Deng.ttf",
    "simsun.ttc",
    "simhei.ttf",
];
/// Traditional Chinese: Microsoft JhengHei (a single font on Windows 7), then MingLiU.
#[cfg(windows)]
const HAN_TC: &[&str] = &["msjh.ttc", "msjh.ttf", "mingliu.ttc"];
/// Japanese: Yu Gothic, Meiryo, MS Gothic.
#[cfg(windows)]
const JAPANESE: &[&str] = &["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc"];
/// Korean: Malgun Gothic.
#[cfg(windows)]
const HANGUL: &[&str] = &["malgun.ttf"];

/// Characters only Simplified Chinese writes this way (载链浏览动设选项这们时为发开关; the
/// Traditional forms are [`TRADITIONAL_ONLY`]'s): a font that has them all is a Simplified
/// Chinese font, which a Japanese or Traditional one isn't. The reporter's boxes were these
/// (#1605).
#[cfg_attr(not(windows), allow(dead_code))]
const SIMPLIFIED_ONLY: &str = "\u{8F7D}\u{94FE}\u{6D4F}\u{89C8}\u{52A8}\u{8BBE}\u{9009}\u{9879}\u{8FD9}\u{4EEC}\u{65F6}\u{4E3A}\u{53D1}\u{5F00}\u{5173}";
/// The same words' Traditional forms (載鏈瀏覽動設選項這們時為發開關).
#[cfg_attr(not(windows), allow(dead_code))]
const TRADITIONAL_ONLY: &str = "\u{8F09}\u{93C8}\u{700F}\u{89BD}\u{52D5}\u{8A2D}\u{9078}\u{9805}\u{9019}\u{5011}\u{6642}\u{70BA}\u{767C}\u{958B}\u{95DC}";

/// What a script font loaded up front must cover to be taken ([`script_fonts_in`]), and the
/// script's name in the log: the Chinese fonts must be the Chinese they are for. The other
/// scripts take the first of their files egui can draw with.
#[cfg(windows)]
fn script_probe(key: &str) -> Option<(&'static str, &'static str)> {
    match key {
        "han-sc" => Some(("Chinese (Simplified)", SIMPLIFIED_ONLY)),
        "han-tc" => Some(("Chinese (Traditional)", TRADITIONAL_ONLY)),
        _ => None,
    }
}

/// Whether face `index` of `bytes` has a glyph for every character of `text`.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn covers(bytes: &[u8], index: u32, text: &str) -> bool {
    use skrifa::MetadataProvider as _;
    skrifa::FontRef::from_index(bytes, index).is_ok_and(|font| {
        let map = font.charmap();
        text.chars().all(|c| map.map(c).is_some())
    })
}

/// The font files for Chinese and Japanese characters (Han), in the order they are tried
/// (#1605), for an interface in `code`: its own script's first, then the other Chinese, then
/// the Japanese; so a Chinese interface never draws a character Chinese shares with Japanese in
/// a Japanese face while a Chinese font is there. A Simplified Chinese interface, and any whose
/// language isn't Chinese, Japanese or Korean, starts with the Simplified fonts; a Korean one
/// with its own font (Malgun Gothic has Hanja). One list for every way MDM finds a font for a
/// Han character: the ones loaded up front start it ([`SCRIPT_FONTS`]), the fonts found on
/// demand follow it ([`ScriptFallback`]), and so does DirectWrite's classic text
/// ([`cjk_font_files_for`]).
#[cfg(windows)]
pub(crate) fn han_files(code: &str) -> Vec<&'static str> {
    let lists: &[&[&str]] = match code {
        "zh-hant" => &[HAN_TC, HAN_SC, JAPANESE],
        "ja" => &[JAPANESE, HAN_SC, HAN_TC],
        "ko" => &[HANGUL, HAN_SC, HAN_TC, JAPANESE],
        _ => &[HAN_SC, HAN_TC, JAPANESE],
    };
    let mut files = Vec::new();
    for file in lists.iter().copied().flatten() {
        if !files.contains(file) {
            files.push(*file);
        }
    }
    files
}

/// macOS's fonts, in /System/Library/Fonts: the specific ones first, then Arial Unicode for
/// every other script the system font lacks.
#[cfg(target_os = "macos")]
const SCRIPT_FONTS: &[(&str, &[&str], &[&str])] = &[
    (
        "han",
        &[
            "PingFang.ttc",
            "Hiragino Sans GB.ttc",
            "STHeiti Light.ttc",
            "Supplemental/Songti.ttc",
        ],
        &["zh-hans", "zh-hant"],
    ),
    ("japanese", &["ヒラギノ角ゴシック W3.ttc"], &["ja"]),
    ("hangul", &["AppleSDGothicNeo.ttc"], &["ko"]),
    ("khmer", &["Supplemental/Khmer Sangam MN.ttf"], &["km"]),
    ("lao", &["Supplemental/Lao Sangam MN.ttf"], &["lo"]),
    ("ethiopic", &["Supplemental/Kefa.ttc", "Kefa.ttc"], &["am"]),
    (
        "cherokee",
        &["Supplemental/Plantagenet Cherokee.ttf"],
        &["chr"],
    ),
    (
        "unicode",
        &["Supplemental/Arial Unicode.ttf"],
        &[
            "ar", "fa", "ur", "ug", "he", "hy", "ka", "as", "bn", "gu", "hi", "kn", "kok", "ml",
            "mr", "ne", "or", "pa", "ta", "te", "th", "ja", "ko", "zh-hans", "zh-hant", "si",
        ],
    ),
];

/// Linux: fontconfig names the font for each language (`fc-match :lang=…`), whatever the
/// distribution installs; these are the languages whose script needs one, as fontconfig names
/// them (one per script is enough for the picker's list of all languages).
#[cfg(any(
    not(any(windows, target_os = "macos")),
    all(test, feature = "android-core")
))]
const SCRIPT_LANGS: &[(&str, &str)] = &[
    ("ar", "ar"),
    ("fa", "fa"),
    ("ur", "ur"),
    ("ug", "ug"),
    ("he", "he"),
    ("hy", "hy"),
    ("ka", "ka"),
    ("am", "am"),
    ("chr", "chr"),
    ("km", "km"),
    ("lo", "lo"),
    ("th", "th"),
    ("ja", "ja"),
    ("ko", "ko"),
    ("zh-hans", "zh-cn"),
    ("zh-hant", "zh-tw"),
    ("hi", "hi"),
    ("mr", "mr"),
    ("ne", "ne"),
    ("kok", "kok"),
    ("as", "as"),
    ("bn", "bn"),
    ("gu", "gu"),
    ("pa", "pa"),
    ("or", "or"),
    ("ta", "ta"),
    ("te", "te"),
    ("kn", "kn"),
    ("ml", "ml"),
    ("si", "si"),
];

/// Marks that neither the interface font nor the script fonts have (✔ ✖ ↩ ⇧ ⌘ ⌥ ⌫, and → on
/// Linux: #185): the system's symbol fonts, last in every family's chain, in every language,
/// each one that is there. macOS keeps ✔ and ✖ in Zapf Dingbats, not in Apple Symbols.
#[cfg(windows)]
const SYMBOL_FONTS: &[&str] = &["seguisym.ttf"];
#[cfg(target_os = "macos")]
const SYMBOL_FONTS: &[&str] = &["Apple Symbols.ttf", "ZapfDingbats.ttf"];
/// Linux: the font fontconfig picks for those marks (glyph_tests lists every one the windows
/// draw; a new one goes here too).
#[cfg(any(
    not(any(windows, target_os = "macos")),
    all(test, feature = "android-core")
))]
const SYMBOL_PATTERN: &str = ":charset=2024 2192 21a9 21e7 2318 2325 232b 2714 2716";

/// The symbol fonts, in fallback order ([`SYMBOL_FONTS`], [`SYMBOL_PATTERN`]).
fn symbol_fonts() -> Vec<egui::FontData> {
    #[cfg(any(windows, target_os = "macos"))]
    return SYMBOL_FONTS
        .iter()
        .filter_map(|f| fonts_folder_font(&font_dir().join(f)))
        .collect();
    #[cfg(target_os = "linux")]
    return fc_font(SYMBOL_PATTERN)
        .map(|(_, bytes)| font_data(bytes))
        .into_iter()
        .collect();
    #[cfg(target_os = "android")]
    return android_font(SYMBOL_PATTERN).into_iter().collect();
}

/// Whether egui can draw with `bytes`' face `index`: a TrueType or OpenType font, or a face of a
/// collection of them, as the parser egui reads fonts with (skrifa) reads it. A bitmap font (PCF or
/// BDF, gzipped or not), a Type 1 font, a file cut short, a face the collection doesn't have or
/// anything else is not one, and egui stops on a font it was given and can't read (#931:
/// fontconfig named a gzipped PCF font for Japanese; #1412: a BDF font for the symbols).
fn loadable_font(bytes: &[u8], index: u32) -> bool {
    use skrifa::raw::TableProvider as _;
    let Ok(font) = skrifa::FontRef::from_index(bytes, index) else {
        return false;
    };
    // A font whose list of tables is whole but whose tables are cut short (a copy that stopped)
    // passes the first look: every table it lists is in the file, and those every font has read.
    font.table_directory
        .table_records()
        .iter()
        .all(|table| font.table_data(table.tag()).is_some())
        && font.head().is_ok()
        && font.hhea().is_ok()
        && font.maxp().is_ok()
        && font.cmap().is_ok()
}

/// Whether the file View → Font chose can be drawn with: [`loadable_font`]'s checks, then the
/// cmap's glyph ids against `num_glyphs` and a sample of the glyphs' outlines (#1489). A damaged
/// file can pass the first look and still draw nothing (or stop) in every window, so the chosen
/// file alone is checked further, once, beside the window's thread ([`read_chosen_font`]).
/// System fonts keep [`loadable_font`]: they are known to draw, and a bitmap or colour font must
/// not be refused for having no outlines.
fn chosen_font_ok(bytes: &[u8], index: u32) -> bool {
    use skrifa::MetadataProvider as _;
    use skrifa::raw::TableProvider as _;
    if !loadable_font(bytes, index) {
        return false;
    }
    let Ok(font) = skrifa::FontRef::from_index(bytes, index) else {
        return false;
    };
    let (Ok(head), Ok(maxp)) = (font.head(), font.maxp()) else {
        return false;
    };
    let glyphs = u32::from(maxp.num_glyphs());
    let upem = f32::from(head.units_per_em());
    if glyphs == 0 || !upem.is_finite() || upem <= 0.0 {
        return false;
    }
    // A damaged cmap can name glyphs the font doesn't have. egui then asks for an outline that
    // isn't there and draws nothing (or stops), and the whole interface becomes unreadable.
    let mut mapped = 0usize;
    for (_, glyph) in font.charmap().mappings() {
        if glyph.to_u32() >= glyphs {
            return false;
        }
        mapped += 1;
    }
    if mapped == 0 {
        return false;
    }
    // The tables can be whole and the cmap right while the glyphs themselves are damaged: a
    // copy that stopped inside `glyf`/`CFF`, coordinates that are not numbers or that lie far
    // outside the em square. A sample across the font is enough to tell, and at least one of
    // those glyphs must actually draw something (an empty font is no font).
    outlines_loadable(&font, mapped, upem)
}

/// Whether the outlines of a sample of `font`'s mapped glyphs are whole: every coordinate a
/// number, inside four em squares, and at least one glyph drawn ([`chosen_font_ok`]).
fn outlines_loadable(font: &skrifa::FontRef<'_>, mapped: usize, upem: f32) -> bool {
    use skrifa::MetadataProvider as _;
    use skrifa::instance::{LocationRef, Size};
    use skrifa::outline::{DrawSettings, OutlinePen};

    /// Collects a glyph's bounds, refusing a coordinate that isn't a number or that lies far
    /// outside the em square, and says whether the glyph draws anything at all.
    struct Bounds {
        limit: f32,
        ok: bool,
        drawn: bool,
    }
    impl Bounds {
        fn point(&mut self, x: f32, y: f32) {
            if !x.is_finite() || !y.is_finite() || x.abs() > self.limit || y.abs() > self.limit {
                self.ok = false;
                return;
            }
            self.drawn = true;
        }
    }
    impl OutlinePen for Bounds {
        fn move_to(&mut self, x: f32, y: f32) {
            self.point(x, y);
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.point(x, y);
        }
        fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
            self.point(cx, cy);
            self.point(x, y);
        }
        fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
            self.point(cx0, cy0);
            self.point(cx1, cy1);
            self.point(x, y);
        }
        fn close(&mut self) {}
    }

    // At most 64 glyphs, spread over the cmap, always with the first and the last: damage at
    // either end of a cut-short font is the likeliest, and a sample in the middle catches a
    // table that is wrong throughout.
    const SAMPLE: usize = 64;
    let step = mapped.div_ceil(SAMPLE).max(1);
    let outlines = font.outline_glyphs();
    let limit = upem * 4.0;
    let mut drawn = false;
    for (i, (_, glyph)) in font.charmap().mappings().enumerate() {
        if i % step != 0 && i + 1 != mapped {
            continue;
        }
        let Some(outline) = outlines.get(glyph) else {
            continue;
        };
        let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
        let mut bounds = Bounds {
            limit,
            ok: true,
            drawn: false,
        };
        if outline.draw(settings, &mut bounds).is_err() || !bounds.ok {
            return false;
        }
        drawn |= bounds.drawn;
    }
    drawn
}

/// The face of `bytes` the interface draws with (#1483). A single font has one, face 0. A
/// collection (.ttc) holds a family's faces in the order its maker chose, and its first can be a
/// display weight: macOS's Songti.ttc starts with Songti SC Black, which made Chinese text heavy
/// and bold. So face 0 is kept when it reads as regular text ([`regular_face`]: upright, normal
/// width, from Light to Medium, as the files the tables name on purpose are: Yu Gothic Medium,
/// Hiragino's W3), and otherwise the collection's face closest to Regular (400) is taken, the
/// first of equals. A collection with no such face (a Bold-only file) keeps face 0.
pub(crate) fn text_face(bytes: &[u8]) -> u32 {
    use skrifa::raw::FileRef;
    let Ok(FileRef::Collection(collection)) = FileRef::new(bytes) else {
        return 0;
    };
    if regular_face(bytes, 0).is_some() {
        return 0;
    }
    let mut best: Option<(u32, f32)> = None;
    for index in 1..collection.len() {
        if let Some(off) = regular_face(bytes, index)
            && best.is_none_or(|(_, b)| off < b)
        {
            best = Some((index, off));
        }
    }
    best.map_or(0, |(index, _)| index)
}

/// How far face `index` of `bytes` is from Regular (its weight's distance from 400), when it is
/// a face egui can draw with ([`loadable_font`]) that reads as regular text: upright, normal
/// width, weight 300–500 (Light, W3, Regular, Book, Medium), and a subfamily name that doesn't
/// call it a display face (a collection whose weights all say 400 still names its Black one).
fn regular_face(bytes: &[u8], index: u32) -> Option<f32> {
    use skrifa::attribute::{Stretch, Style};
    use skrifa::{MetadataProvider as _, string::StringId};
    if !loadable_font(bytes, index) {
        return None;
    }
    let font = skrifa::FontRef::from_index(bytes, index).ok()?;
    let attributes = font.attributes();
    let weight = attributes.weight.value();
    if attributes.style != Style::Normal
        || attributes.stretch != Stretch::NORMAL
        || !(300.0..=500.0).contains(&weight)
    {
        return None;
    }
    const DISPLAY: &[&str] = &[
        "black",
        "heavy",
        "bold",
        "thin",
        "hairline",
        "ultra",
        "extra",
        "italic",
        "oblique",
        "condensed",
        "expanded",
    ];
    for id in [
        StringId::TYPOGRAPHIC_SUBFAMILY_NAME,
        StringId::SUBFAMILY_NAME,
    ] {
        if let Some(name) = font.localized_strings(id).english_or_first() {
            let name = name.to_string().to_ascii_lowercase();
            if DISPLAY.iter().any(|word| name.contains(word)) {
                return None;
            }
        }
    }
    Some((weight - 400.0).abs())
}

/// `bytes` as egui draws with them: at the face the interface uses ([`text_face`]).
pub(crate) fn font_data(bytes: Vec<u8>) -> egui::FontData {
    let index = text_face(&bytes);
    let mut data = egui::FontData::from_owned(bytes);
    data.index = index;
    data
}

/// [`font_data`] for bytes already shared: View → Font's file can be a large collection, and the
/// font definitions keep the one copy egui was given (#1489).
fn font_data_shared(bytes: std::sync::Arc<Vec<u8>>) -> egui::FontData {
    let index = text_face(&bytes);
    egui::FontData::from_blob(bytes, index)
}

/// The faces [`read_font`] chose, by file: Windows' DirectWrite draws CJK text with the same
/// face egui has ([`font_face_index`]).
static FACES: std::sync::Mutex<Option<std::collections::HashMap<std::path::PathBuf, u32>>> =
    std::sync::Mutex::new(None);

/// The face of the font file at `path` the interface draws with ([`text_face`]): the one egui
/// was given, read again only for a file egui wasn't given.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn font_face_index(path: &std::path::Path) -> u32 {
    let known = FACES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|faces| faces.get(path).copied());
    known
        .or_else(|| read_font(path).map(|bytes| text_face(&bytes)))
        .unwrap_or(0)
}

/// A font file's bytes, when egui can draw with them ([`loadable_font`], at the face
/// [`text_face`] chooses). Any other file is passed over, and the log says so (once a run: the
/// fonts are loaded again with each change of language): the next font in line is used instead.
pub(crate) fn read_font(path: &std::path::Path) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    // Given to egui by `font_data`, at the same face.
    font_ok(path, &bytes, text_face(&bytes)).then_some(bytes)
}

/// A font from the system's fonts folder as egui draws with it ([`read_font`]'s checks, at the
/// face [`text_face`] chooses). Windows maps the file from disk (#2448: `win32::map_file`), so
/// egui draws from the pages the system and every other program share instead of a private copy
/// (some 6 MB at start); where it can't be mapped it is read. A file elsewhere is read.
///
/// Linux and macOS read it: there nothing stops another program from cutting a mapped file
/// short (a font package rewritten in place), and the next glyph egui read past its new end
/// would end MDM (SIGBUS). Windows keeps the file from being written while it is mapped.
pub(crate) fn fonts_folder_font(path: &std::path::Path) -> Option<egui::FontData> {
    #[cfg(windows)]
    if path.starts_with(font_dir())
        && let Some(map) = crate::win32::map_file(path, MAX_CHOSEN_FONT_BYTES)
    {
        let face = text_face(map.as_ref());
        if !font_ok(path, map.as_ref(), face) {
            return None;
        }
        return Some(egui::FontData::from_blob(std::sync::Arc::new(map), face));
    }
    read_font(path).map(font_data)
}

/// Whether egui can draw with `bytes`, the font file at `path`, at face `face`
/// ([`loadable_font`]): the face is kept for [`font_face_index`]; any other file is passed over,
/// and the log says so (once a run: the fonts are loaded again with each change of language).
fn font_ok(path: &std::path::Path, bytes: &[u8], face: u32) -> bool {
    static SAID: std::sync::Mutex<Option<std::collections::HashSet<std::path::PathBuf>>> =
        std::sync::Mutex::new(None);
    if loadable_font(bytes, face) {
        FACES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(Default::default)
            .insert(path.to_owned(), face);
        return true;
    }
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if said
        .get_or_insert_with(Default::default)
        .insert(path.to_owned())
    {
        tracing::warn!(
            "fonts: {} is not a TrueType or OpenType font, passed over",
            path.display()
        );
    }
    false
}

/// The largest file View → Font reads, in bytes. A font of every script is some 20–40 MB; a
/// collection of CJK faces can be larger (macOS's PingFang.ttc, Songti.ttc). Past this, the file
/// isn't a font the interface should wait for (a video or an archive picked by mistake): it is
/// passed over, not read into memory.
const MAX_CHOSEN_FONT_BYTES: u64 = 128 * 1024 * 1024;

/// View → Font's chosen file's bytes, when egui can draw with them ([`chosen_font_ok`], at the
/// face [`text_face`] chooses). Read beside the window's thread ([`set_ui_font`]).
///
/// Only a regular file is read: a device or a pipe (`/dev/zero`, a FIFO) can say it is empty and
/// then read forever. The read stops at one byte past the cap, so a file that grows meanwhile is
/// refused rather than read to the end.
pub(crate) fn read_chosen_font(path: &std::path::Path) -> Option<Vec<u8>> {
    use std::io::Read as _;

    let meta = match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() => meta,
        Ok(_) => {
            tracing::warn!(
                "fonts: {} is not a regular file, passed over",
                path.display()
            );
            return None;
        }
        Err(e) => {
            tracing::warn!("fonts: {} can't be read ({e}), passed over", path.display());
            return None;
        }
    };
    if meta.len() > MAX_CHOSEN_FONT_BYTES {
        tracing::warn!(
            "fonts: {} is larger than {} MB, passed over",
            path.display(),
            MAX_CHOSEN_FONT_BYTES / (1024 * 1024)
        );
        return None;
    }
    let mut bytes = Vec::new();
    let read = std::fs::File::open(path)
        .and_then(|file| file.take(MAX_CHOSEN_FONT_BYTES + 1).read_to_end(&mut bytes));
    if let Err(e) = read {
        tracing::warn!("fonts: {} can't be read ({e}), passed over", path.display());
        return None;
    }
    if bytes.len() as u64 > MAX_CHOSEN_FONT_BYTES {
        tracing::warn!(
            "fonts: {} grew past {} MB while it was read, passed over",
            path.display(),
            MAX_CHOSEN_FONT_BYTES / (1024 * 1024)
        );
        return None;
    }
    // Given to egui by `font_data`, at the same face.
    let face = text_face(&bytes);
    if chosen_font_ok(&bytes, face) {
        FACES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(Default::default)
            .insert(path.to_owned(), face);
        return Some(bytes);
    }
    tracing::warn!(
        "fonts: {} is not a font egui can draw with, passed over",
        path.display()
    );
    None
}

/// The last look at the fonts before egui gets them: each one egui can read ([`loadable_font`], at
/// the face it names) stays, any other is left out of the fonts and of every family that names it,
/// and the log says so. Every system font MDM adds came through [`read_font`] already; this keeps
/// a font from any other path (or a face of a collection egui can't find) from stopping MDM as it
/// starts, which egui does with a font it was given and can't parse (#1412).
fn only_loadable_fonts(defs: &mut egui::FontDefinitions) {
    defs.font_data.retain(|name, data| {
        let loadable = loadable_font(data.bytes(), data.index);
        if !loadable {
            tracing::warn!(
                "fonts: {name} is not a TrueType or OpenType font egui can read, left out"
            );
        }
        loadable
    });
    for list in defs.families.values_mut() {
        list.retain(|name| defs.font_data.contains_key(name));
    }
}

/// The folder the font tables name files in.
#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn font_dir() -> std::path::PathBuf {
    #[cfg(windows)]
    return std::env::var_os("WINDIR")
        .map(|w| std::path::PathBuf::from(w).join("Fonts"))
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows\Fonts"));
    #[cfg(target_os = "macos")]
    return std::path::PathBuf::from("/System/Library/Fonts");
}

/// Resolves a font file path in `dir`. On macOS 15+ (Sequoia / Tahoe), `PingFang.ttc` moved out
/// of `/System/Library/Fonts/PingFang.ttc` into `/System/Library/AssetsV2/com_apple_MobileAsset_Font*`.
#[cfg(any(windows, target_os = "macos"))]
fn font_path(dir: &std::path::Path, rel: &str) -> std::path::PathBuf {
    let direct = dir.join(rel);
    #[cfg(target_os = "macos")]
    if rel == "PingFang.ttc" && !direct.exists() {
        for base in [
            "/System/Library/AssetsV2/com_apple_MobileAsset_Font8",
            "/System/Library/AssetsV2/com_apple_MobileAsset_Font7",
            "/System/Library/AssetsV2/com_apple_MobileAsset_Font6",
        ] {
            if let Ok(entries) = std::fs::read_dir(base) {
                for entry in entries.flatten() {
                    let p = entry.path().join("AssetData/PingFang.ttc");
                    if p.is_file() {
                        return p;
                    }
                }
            }
        }
    }
    direct
}

/// The fonts for scripts outside the interface language, loaded the first time a character
/// needs one (#405): a file or video named in Bangla, Japanese, Thai... The interface language's
/// own script fonts are loaded up front ([`SCRIPT_FONTS`], kept small for #72); anything else
/// comes from the system on demand, only when text in that script is shown.
///
/// Windows and macOS: the blocks below name the system's font for each script. Linux: fontconfig
/// is asked for a font that has the character (`:charset=`), one question per Unicode block.
/// The fonts folder and the interface language are the system's and the app's, unless a test
/// names its own.
#[derive(Default)]
struct ScriptFallback {
    dir: Option<std::path::PathBuf>,
    code: Option<String>,
    reading: Reading,
}

/// Where a font found on demand is read (#1292).
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum Reading {
    /// Where egui asks for it, in a text's layout: the tests', which have no window.
    #[default]
    Here,
    /// Beside the window's thread, once its first frame is drawn ([`beside`]): egui gets what
    /// is in memory already, the rest is read on the `fonts` thread, and egui asks again once it
    /// is in; the letter is drawn as a box meanwhile. Before the first frame, as [`Reading::Here`]:
    /// the start's text has its fonts from its first frame on.
    Beside,
}

impl Reading {
    /// Whether a file not read yet waits for the `fonts` thread ([`beside`]).
    fn later(self) -> bool {
        self == Reading::Beside && beside::started()
    }
}

/// A font file isn't in memory yet: it is read beside the window's thread ([`beside`]).
struct Later;

/// One script's fonts on demand: a key, its code points, the files to try (in order).
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
struct FallbackFont {
    /// Read on Windows (the Han list, [`fallback_files`]) and by the tests.
    #[cfg_attr(not(windows), allow(dead_code))]
    key: &'static str,
    ranges: &'static [(u32, u32)],
    files: &'static [&'static str],
}

/// Windows' fonts for the scripts egui's fonts and Segoe UI don't cover. Windows 8 and later
/// have one font for several scripts (Nirmala UI for India's and Sri Lanka's, Leelawadee UI for
/// Thai, Lao and Khmer); Windows 7, a font for each, which come after them (#2660): each
/// character takes the first file whose face has it ([`fallback_font`]). Windows 7 has no system
/// font fallback for MDM to ask (DirectWrite's came with Windows 8.1: [`SystemFallback`] finds
/// nothing there), so a script these lists don't name is boxes there.
#[cfg(windows)]
const FALLBACK_FONTS: &[FallbackFont] = &[
    FallbackFont {
        key: "indic",
        ranges: &[(0x0900, 0x0DFF), (0x1C50, 0x1C7F)],
        files: &[
            "Nirmala.ttc",
            "Nirmala.ttf",
            // Windows 7: Devanagari, Bengali, Gurmukhi, Gujarati, Odia, Tamil, Telugu, Kannada,
            // Malayalam, Sinhala.
            "mangal.ttf",
            "vrinda.ttf",
            "raavi.ttf",
            "shruti.ttf",
            "kalinga.ttf",
            "latha.ttf",
            "gautami.ttf",
            "tunga.ttf",
            "kartika.ttf",
            "iskpota.ttf",
        ],
    },
    FallbackFont {
        key: "thai-lao-khmer",
        ranges: &[(0x0E00, 0x0EFF), (0x1780, 0x17FF), (0x19E0, 0x19FF)],
        // Windows 7: Tahoma has Thai; Lao UI and Khmer UI.
        files: &[
            "LeelawUI.ttf",
            "leelawdb.ttf",
            "tahoma.ttf",
            "LaoUI.ttf",
            "KhmerUI.ttf",
        ],
    },
    // Later Windows' Segoe UI has Georgian; Windows 7's doesn't: Sylfaen, which has Armenian too
    // (Windows 7 draws that with its own fonts already).
    FallbackFont {
        key: "armenian-georgian",
        ranges: &[
            (0x0530, 0x058F),
            (0xFB13, 0xFB17),
            (0x10A0, 0x10FF),
            (0x1C90, 0x1CBF),
            (0x2D00, 0x2D2F),
        ],
        files: &["sylfaen.ttf"],
    },
    FallbackFont {
        key: "myanmar",
        ranges: &[(0x1000, 0x109F), (0xA9E0, 0xA9FF), (0xAA70, 0xAA7F)],
        files: &["mmrtext.ttf"],
    },
    FallbackFont {
        key: "tibetan",
        ranges: &[(0x0F00, 0x0FFF)],
        files: &["himalaya.ttf"],
    },
    FallbackFont {
        key: "ethiopic",
        ranges: &[(0x1200, 0x139F), (0x2D80, 0x2DDF), (0xAB00, 0xAB2F)],
        // Windows 7's Ebrima has no Ethiopic: Nyala.
        files: &["ebrima.ttf", "nyala.ttf"],
    },
    FallbackFont {
        key: "cherokee",
        ranges: &[(0x13A0, 0x13FF), (0xAB70, 0xABBF)],
        // Windows 7: Plantagenet Cherokee (Gadugi came with Windows 8).
        files: &["gadugi.ttf", "plantc.ttf"],
    },
    FallbackFont {
        key: "hangul",
        ranges: &[
            (0x1100, 0x11FF),
            (0x3130, 0x318F),
            (0xA960, 0xA97F),
            (0xAC00, 0xD7FF),
        ],
        files: &["malgun.ttf"],
    },
    FallbackFont {
        key: "japanese",
        ranges: &[(0x3040, 0x30FF), (0x31F0, 0x31FF), (0xFF66, 0xFF9F)],
        files: &["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc"],
    },
    FallbackFont {
        key: "han",
        ranges: &[
            (0x2E80, 0x2FFF),
            (0x3000, 0x303F),
            (0x3100, 0x312F),
            (0x31A0, 0x31BF),
            (0x3200, 0x33FF),
            (0x3400, 0x4DBF),
            (0x4E00, 0x9FFF),
            (0xF900, 0xFAFF),
            (0xFE30, 0xFE4F),
            (0xFF00, 0xFF65),
            (0xFFE0, 0xFFEF),
            (0x20000, 0x3FFFF),
        ],
        // In the interface language's order ([`fallback_files`], [`han_files`]).
        files: &[],
    },
];

/// The files to try for a character of `font`'s, in order, for an interface in `code`: the
/// table's, and on Windows the Han list in the interface language's order ([`han_files`]).
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn fallback_files(font: &FallbackFont, code: &str) -> Vec<&'static str> {
    #[cfg(windows)]
    if font.key == "han" {
        return han_files(code);
    }
    let _ = code;
    font.files.to_vec()
}

/// macOS's fonts for the same scripts; Arial Unicode for what isn't listed. Compiled everywhere,
/// so the tests check it on every system.
#[cfg(target_os = "macos")]
const FALLBACK_FONTS: &[FallbackFont] = MACOS_FALLBACK_FONTS;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const MACOS_FALLBACK_FONTS: &[FallbackFont] = &[
    FallbackFont {
        key: "japanese",
        ranges: &[(0x3040, 0x30FF), (0x31F0, 0x31FF), (0xFF66, 0xFF9F)],
        files: &["ヒラギノ角ゴシック W3.ttc", "Hiragino Sans GB.ttc"],
    },
    FallbackFont {
        key: "hangul",
        ranges: &[
            (0x1100, 0x11FF),
            (0x3130, 0x318F),
            (0xA960, 0xA97F),
            (0xAC00, 0xD7FF),
        ],
        files: &["AppleSDGothicNeo.ttc"],
    },
    FallbackFont {
        key: "han",
        ranges: &[
            (0x2E80, 0x303F),
            (0x3100, 0x312F),
            (0x3200, 0x4DBF),
            (0x4E00, 0x9FFF),
            (0xF900, 0xFAFF),
            (0xFE30, 0xFE4F),
            (0xFF00, 0xFFEF),
            (0x20000, 0x3FFFF),
        ],
        files: &[
            "PingFang.ttc",
            "Hiragino Sans GB.ttc",
            "STHeiti Light.ttc",
            "Supplemental/Songti.ttc",
        ],
    },
    FallbackFont {
        key: "khmer",
        ranges: &[(0x1780, 0x17FF), (0x19E0, 0x19FF)],
        files: &["Supplemental/Khmer Sangam MN.ttf"],
    },
    FallbackFont {
        key: "lao",
        ranges: &[(0x0E80, 0x0EFF)],
        files: &["Supplemental/Lao Sangam MN.ttf"],
    },
    FallbackFont {
        key: "ethiopic",
        ranges: &[(0x1200, 0x139F), (0x2D80, 0x2DDF), (0xAB00, 0xAB2F)],
        files: &["Supplemental/Kefa.ttc", "Kefa.ttc"],
    },
    // Sinhala by name, not left to the system's cascade ([`SystemFallback`]): that is asked with
    // a sample of the script, whose first letter (U+0D81) macOS's Sinhala fonts lack. On a Mac
    // that has a font with it (November India, one macOS downloads on demand) the cascade names
    // that font, which isn't among the installed ones it is then looked up in, and Sinhala names
    // were boxes (#1592).
    FallbackFont {
        key: "sinhala",
        ranges: &[(0x0D80, 0x0DFF)],
        files: &[
            "Supplemental/Sinhala Sangam MN.ttc",
            "Supplemental/Sinhala MN.ttc",
        ],
    },
    // Armenian, Hebrew and the Arabic script (Persian, Urdu: #533) too: the system font (SF)
    // has none of them, and Windows' Segoe UI, which has them, isn't there. The same font an
    // Arabic or Persian interface loads ([`SCRIPT_FONTS`]).
    FallbackFont {
        key: "unicode",
        ranges: &[
            (0x0530, 0x13FF),
            (0x1800, 0x1FFF),
            (0xFB1D, 0xFDFF),
            (0xFE70, 0xFEFF),
        ],
        files: &["Supplemental/Arial Unicode.ttf"],
    },
];

/// The font in `fonts` for `c`: the first that lists its code point.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
fn fallback_entry(fonts: &'static [FallbackFont], c: char) -> Option<&'static FallbackFont> {
    let cp = c as u32;
    fonts
        .iter()
        .find(|f| f.ranges.iter().any(|&(a, b)| (a..=b).contains(&cp)))
}

/// The CJK script `c` belongs to, or `None`: Chinese and Japanese characters (`"han"`), kana
/// (`"japanese"`) and Hangul (`"hangul"`). The combining tone marks Japanese and Chinese put on
/// kana and letters (U+302A–302F, U+3099–309A) are `None`: a shaper must place them with their
/// base, so egui keeps them (as it keeps every multi-codepoint cluster).
#[cfg(windows)]
pub(crate) fn cjk_script(c: char) -> Option<&'static str> {
    let cp = c as u32;
    if matches!(cp, 0x302A..=0x302F | 0x3099..=0x309A) {
        return None;
    }
    if matches!(
        cp,
        0x3040..=0x30FF // hiragana, katakana
        | 0x31F0..=0x31FF // katakana phonetic extensions
        | 0xFF66..=0xFF9D // halfwidth katakana
    ) {
        return Some("japanese");
    }
    if matches!(cp, 0x3130..=0x318F | 0xAC00..=0xD7A3) {
        return Some("hangul");
    }
    if matches!(
        cp,
        0x2E80..=0x2FFF // radicals
        | 0x3000..=0x303F // CJK punctuation
        | 0x3100..=0x312F // bopomofo
        | 0x31A0..=0x31BF // bopomofo extended
        | 0x3200..=0x33FF // enclosed and compatibility characters
        | 0x3400..=0x4DBF // Han extension A
        | 0x4E00..=0x9FFF // Han
        | 0xF900..=0xFAFF // compatibility ideographs
        | 0xFE30..=0xFE4F // compatibility forms
        | 0xFF00..=0xFF65 // fullwidth forms and punctuation
        | 0xFFE0..=0xFFE6 // fullwidth signs
        | 0x20000..=0x3FFFF // Han extensions B and later, and the compatibility supplement
    ) {
        return Some("han");
    }
    None
}

/// The system font files to try for a CJK character, in order (Windows): the interface language's
/// own face first, then the fallback table's. It is the same one source the loaded script fonts
/// use ([`SCRIPT_FONTS`]), so a Chinese, Japanese or Korean interface keeps its language's glyph
/// variants. Empty for a character [`cjk_script`] leaves to egui.
#[cfg(windows)]
pub(crate) fn cjk_font_files(c: char) -> Vec<&'static str> {
    cjk_font_files_for(c, crate::i18n::code())
}

/// [`cjk_font_files`] for an interface language `code` (the production path and its tests).
#[cfg(windows)]
pub(crate) fn cjk_font_files_for(c: char, code: &str) -> Vec<&'static str> {
    let Some(script) = cjk_script(c) else {
        return Vec::new();
    };
    // Chinese and Japanese characters: the one Han list, in the language's order (#1605).
    if script == "han" {
        return han_files(code);
    }
    let own = script;
    let mut files = Vec::new();
    let mut add = |list: &'static [&'static str]| {
        for file in list {
            if !files.contains(file) {
                files.push(*file);
            }
        }
    };
    if let Some((_, own_files, _)) = SCRIPT_FONTS.iter().find(|(key, ..)| *key == own) {
        add(own_files);
    }
    if let Some(entry) = fallback_entry(FALLBACK_FONTS, c) {
        add(entry.files);
    }
    files
}

/// Identifies a fallback face. On Android, regional faces can share a single file.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct FallbackFile {
    path: std::path::PathBuf,
    #[cfg(target_os = "android")]
    index: u32,
}

/// Windows and macOS: the first file of the character's list (in the fonts folder `dir`, in the
/// interface language `code`'s order: [`fallback_files`]) whose face has it, named
/// `fallback:<file>`; so a character one file lacks comes from the next (#1605: MS Gothic, the
/// last of the Han list, was the one font of the Han characters on a Windows without the first
/// ones, and lacks the Simplified-only ones). None when no file of the list has it: the system's
/// own choice is asked next ([`SystemFallback`]). With `read`, a file not read yet is read now;
/// without, [`Later`] says the first one needed (#1292: the window's thread never reads one).
fn fallback_font(
    c: char,
    dir: &std::path::Path,
    code: &str,
    read: bool,
) -> Result<Option<(String, egui::FontData)>, Later> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static LOADED: Mutex<Option<HashMap<FallbackFile, Option<egui::FontData>>>> = Mutex::new(None);
    // The lock is never held while a file is read: the window's thread takes it to look.
    let load = |file: &FallbackFile| -> Result<Option<egui::FontData>, Later> {
        let known = LOADED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .and_then(|loaded| loaded.get(file).cloned());
        if let Some(known) = known {
            return Ok(known);
        }
        if !read {
            return Err(Later);
        }
        #[cfg(not(target_os = "android"))]
        let data = fonts_folder_font(&file.path);
        #[cfg(target_os = "android")]
        let data = android_font_data(&file.path, file.index);
        let data = data.map(|data| {
            let data = data.tweak(on_demand_tweak());
            tracing::info!(
                "fonts: {} face {} loaded on demand (U+{:04X})",
                file.path.display(),
                data.index,
                c as u32
            );
            data
        });
        Ok(LOADED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(HashMap::new)
            .entry(file.clone())
            .or_insert(data)
            .clone())
    };

    #[cfg(any(windows, target_os = "macos"))]
    {
        let Some(font) = fallback_entry(FALLBACK_FONTS, c) else {
            return Ok(None);
        };
        let text = c.to_string();
        for file in fallback_files(font, code) {
            if let Some(data) = load(&FallbackFile {
                path: font_path(dir, file),
            })? && covers(data.bytes(), data.index, &text)
            {
                return Ok(Some((format!("fallback:{file}"), data)));
            }
        }
        Ok(None)
    }
    // Linux: one font per Unicode block, the first file fontconfig names for its first
    // character asked (a script's letters don't each need a font of their own), kept under the
    // block's name.
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        static BLOCKS: Mutex<Option<HashMap<u32, Option<FallbackFile>>>> = Mutex::new(None);
        let _ = (dir, code);
        let block = (c as u32) >> 8;
        let known = BLOCKS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .and_then(|blocks| blocks.get(&block).cloned());
        let file = match known {
            Some(file) => file,
            None if !read => return Err(Later),
            None => {
                let found = fc_lookup(&format!(":charset={:x}", c as u32))
                    .into_iter()
                    .find(|f| matches!(load(f), Ok(Some(_))));
                BLOCKS
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_or_insert_with(HashMap::new)
                    .entry(block)
                    .or_insert(found)
                    .clone()
            }
        };
        let Some(file) = file else {
            return Ok(None);
        };
        Ok(load(&file)?.map(|data| (format!("fallback:{block:x}"), data)))
    }
}

/// How a font found on demand draws: on the baseline of the family's first font (as the script
/// fonts loaded up front, [`font_definitions`]), and on Windows hinted as [`sharp_text`] hints those.
fn on_demand_tweak() -> egui::FontTweak {
    let mut tweak = egui::FontTweak::default();
    tweak.set_baseline_fallback(true);
    #[cfg(windows)]
    {
        tweak.hinting_target =
            egui::epaint::text::HintingTarget::Smooth(egui::epaint::text::SmoothHinting {
                light: false,
                symmetric_rendering: false,
                preserve_linear_metrics: false,
            });
        tweak.subpixel_binning = Some(false);
    }
    tweak
}

/// `fc-match` for one pattern, asked right now (Linux, a character no loaded font has): the font
/// files in fontconfig's order ([`fc_match`]).
#[cfg(target_os = "linux")]
fn fc_lookup(pattern: &str) -> Vec<FallbackFile> {
    match fc_match(pattern).output() {
        Ok(out) if out.status.success() => fc_candidates(&String::from_utf8_lossy(&out.stdout))
            .into_iter()
            .map(|path| FallbackFile { path })
            .collect(),
        _ => Vec::new(),
    }
}

/// `fc-match` for `pattern`: every font that matches it, best first (`-s`), one file a line. Its
/// best answer alone can be a font egui can't draw with, a bitmap font fontconfig prefers for a
/// language (#931: a gzipped PCF font for Japanese). So the fonts that scale come first
/// (`scalable=true` outranks the family and the language in fontconfig's order: Noto Sans CJK
/// before a preferred bitmap font), and MDM takes the first it can read ([`pick_font`]: a
/// scalable Type 1 font is no more readable than a bitmap one).
#[cfg(target_os = "linux")]
fn fc_match(pattern: &str) -> std::process::Command {
    let mut command = std::process::Command::new("fc-match");
    command
        .args(["-s", "-f", "%{file}\\n"])
        .arg(format!("{pattern}:scalable=true"));
    command
}

/// Android's answer to [`fc_lookup`]'s `:charset=` pattern: the faces that have the character
/// in the system's own fallback order
/// (fonts.xml, `android::font_families`).
#[cfg(target_os = "android")]
fn fc_lookup(pattern: &str) -> Vec<FallbackFile> {
    let Some(c) = pattern
        .strip_prefix(":charset=")
        .and_then(|hex| u32::from_str_radix(hex, 16).ok())
        .and_then(char::from_u32)
    else {
        return Vec::new();
    };
    let text = c.to_string();
    crate::android::font_families()
        .iter()
        .filter(|f| {
            android_font_data(&f.file, f.index)
                .is_some_and(|data| covers(data.bytes(), data.index, &text))
        })
        .map(|f| FallbackFile {
            path: f.file.clone(),
            index: f.index,
        })
        .collect()
}

#[cfg(any(target_os = "android", all(test, feature = "android-core")))]
fn android_font_data(path: &std::path::Path, index: u32) -> Option<egui::FontData> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, Weak};
    // Language families can point to different faces of the same large TTC.
    static FILES: Mutex<Option<HashMap<std::path::PathBuf, Weak<Vec<u8>>>>> = Mutex::new(None);
    let known = FILES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|files| files.get(path))
        .and_then(Weak::upgrade);
    let bytes = match known {
        Some(bytes) => bytes,
        None => {
            let read = Arc::new(std::fs::read(path).ok()?);
            let mut files = FILES.lock().unwrap_or_else(|e| e.into_inner());
            let cached = files
                .get_or_insert_with(HashMap::new)
                .entry(path.to_owned())
                .or_default();
            if let Some(bytes) = cached.upgrade() {
                bytes
            } else {
                *cached = Arc::downgrade(&read);
                read
            }
        }
    };
    loadable_font(&bytes, index).then(|| egui::FontData::from_blob(bytes, index))
}

#[cfg(any(target_os = "android", all(test, feature = "android-core")))]
fn android_candidates<'a>(
    families: &'a [crate::android::FontFamily],
    pattern: &str,
) -> Vec<&'a crate::android::FontFamily> {
    let tags = pattern
        .strip_prefix(":lang=")
        .map(android_langs)
        .unwrap_or_default();
    families
        .iter()
        .filter(|family| match pattern {
            "sans-serif" => family.name.as_deref() == Some("sans-serif"),
            SYMBOL_PATTERN => family.langs.iter().any(|lang| lang == "und-Zsym"),
            _ => family
                .langs
                .iter()
                .any(|lang| tags.contains(&lang.as_str())),
        })
        .collect()
}

/// The system's Medium face ([`crate::android::medium_font`]) leading the bold families
/// (`tahoma-bold`, `arial-bold`): the variable Roboto at `wght` 500, or Roboto-Medium.ttf. Their
/// other fonts (the regular ones, the scripts') stay behind it for what it lacks.
#[cfg(target_os = "android")]
fn android_medium(defs: &mut egui::FontDefinitions) {
    let Some(medium) = crate::android::medium_font() else {
        return;
    };
    let Some(data) = android_font_data(&medium.file, medium.index) else {
        return;
    };
    let mut tweak = egui::FontTweak::default();
    tweak.coords = egui::epaint::text::VariationCoords::new(
        medium.axes.iter().map(|(tag, v)| (tag.as_str(), *v)),
    );
    defs.font_data
        .insert("ui-medium".into(), std::sync::Arc::new(data.tweak(tweak)));
    for family in ["tahoma-bold", "arial-bold"] {
        if let Some(list) = defs
            .families
            .get_mut(&egui::FontFamily::Name(family.into()))
        {
            list.retain(|f| f != "ui-medium");
            list.insert(0, "ui-medium".into());
        }
    }
    tracing::info!("medium font: {} {:?}", medium.file.display(), medium.axes);
}

#[cfg(target_os = "android")]
fn android_font(pattern: &str) -> Option<egui::FontData> {
    android_candidates(crate::android::font_families(), pattern)
        .into_iter()
        .find_map(|family| android_font_data(&family.file, family.index))
}

/// The languages Android's fonts.xml names a script's families by, for fontconfig's language
/// `fc` ([`SCRIPT_LANGS`]).
#[cfg(any(target_os = "android", all(test, feature = "android-core")))]
fn android_langs(fc: &str) -> &'static [&'static str] {
    match fc {
        "ar" | "fa" | "ur" | "ug" => &["und-Arab"],
        "he" => &["und-Hebr"],
        "hy" => &["und-Armn"],
        "ka" => &["und-Geor", "und-Geok"],
        "am" => &["und-Ethi"],
        "chr" => &["und-Cher"],
        "km" => &["und-Khmr"],
        "lo" => &["und-Laoo"],
        "th" => &["und-Thai"],
        "ja" => &["ja", "ja-Jpan"],
        "ko" => &["ko", "ko-Kore"],
        "zh-cn" => &["zh-Hans"],
        "zh-tw" => &["zh-Hant", "zh-Bopo"],
        "hi" | "mr" | "ne" | "kok" => &["und-Deva"],
        "as" | "bn" => &["und-Beng"],
        "gu" => &["und-Gujr"],
        "pa" => &["und-Guru"],
        "or" => &["und-Orya"],
        "ta" => &["und-Taml"],
        "te" => &["und-Telu"],
        "kn" => &["und-Knda"],
        "ml" => &["und-Mlym"],
        "si" => &["und-Sinh"],
        _ => &[],
    }
}

/// The font files in `fc-match`'s answer ([`fc_match`]), in its order, each once.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn fc_candidates(out: &str) -> Vec<std::path::PathBuf> {
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    for line in out.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let file = std::path::PathBuf::from(line);
        if !files.contains(&file) {
            files.push(file);
        }
    }
    files
}

/// The first of `candidates` (fontconfig's files, best first) egui can draw with: its file and
/// bytes. `looked` holds the files looked at already and whether each was one: a file loaded
/// already (several languages share a font: Devanagari, the CJK collection) gives nothing new,
/// and one that wasn't a font egui can draw with is not read again.
#[cfg(any(target_os = "linux", test))]
fn pick_font(
    candidates: &[std::path::PathBuf],
    looked: &mut std::collections::HashMap<std::path::PathBuf, bool>,
) -> Option<(std::path::PathBuf, Vec<u8>)> {
    for file in candidates {
        match looked.get(file) {
            Some(true) => return None,
            Some(false) => continue,
            None => {}
        }
        let bytes = read_font(file);
        looked.insert(file.clone(), bytes.is_some());
        if let Some(bytes) = bytes {
            return Some((file.clone(), bytes));
        }
    }
    None
}

impl egui::FontProvider for ScriptFallback {
    fn font_for(&self, request: &egui::FallbackRequest<'_>) -> Option<egui::FontInsert> {
        let c = request.cluster.chars().next()?;
        #[cfg(any(windows, target_os = "macos"))]
        let system = font_dir();
        #[cfg(not(any(windows, target_os = "macos")))]
        let system = std::path::PathBuf::new();
        let dir = self.dir.as_deref().unwrap_or(&system);
        let code = self.code.as_deref().unwrap_or_else(|| crate::i18n::code());
        match fallback_font(c, dir, code, !self.reading.later()) {
            Ok(found) => {
                let (key, data) = found?;
                Some(egui::FontInsert::new(&key, data, Vec::new()))
            }
            // Read beside the window's thread; egui asks again once it is in.
            Err(Later) => {
                let (dir, code) = (dir.to_owned(), code.to_owned());
                beside::run(format!("list U+{:04X} {code}", c as u32), move || {
                    let _ = fallback_font(c, &dir, &code, true);
                });
                None
            }
        }
    }
}

/// Windows and macOS: the system's own font for a letter neither the interface's fonts nor
/// [`ScriptFallback`]'s lists have (#1125): a script the lists don't name (Syriac, Thaana,
/// Mongolian, N'Ko, Tifinagh...), or a letter the font they name lacks (Myanmar isn't in
/// macOS's Arial Unicode). The system chooses as it does for its own apps
/// (DirectWrite's font fallback, CoreText's cascade), among every font installed, through
/// fontique; the font's file is mapped, not read into memory. Asked last, so the lists keep
/// their faces (a Chinese interface's Chinese glyphs). Made the first time a letter needs it:
/// listing the system's fonts takes a moment, which a start whose text the lists cover never
/// spends. Linux has no need: fontconfig is asked for any letter ([`fallback_font`]).
#[cfg(any(windows, target_os = "macos"))]
#[derive(Default)]
struct SystemFallback {
    reading: Reading,
}

/// The system's fonts, listed the first time a letter needs them ([`SystemFallback`]).
#[cfg(any(windows, target_os = "macos"))]
static SYSTEM_FONTS: std::sync::OnceLock<egui_system_font_provider::SystemFontProvider> =
    std::sync::OnceLock::new();

/// What the system answered for a letter in the regular families or the monospace one
/// ([`SystemFallback`] beside the window's thread), kept: egui asks again after each font found.
#[cfg(any(windows, target_os = "macos"))]
type SystemAnswers = std::collections::HashMap<(char, bool), Option<egui::FontInsert>>;

#[cfg(any(windows, target_os = "macos"))]
static SYSTEM_FOUND: std::sync::Mutex<Option<SystemAnswers>> = std::sync::Mutex::new(None);

/// The system's font for `request`'s letter, asked now (it lists the system's fonts the first
/// time, and maps the font's file).
#[cfg(any(windows, target_os = "macos"))]
fn system_font(request: &egui::FallbackRequest<'_>) -> Option<egui::FontInsert> {
    let c = request.cluster.chars().next()?;
    let started = std::time::Instant::now();
    let system = SYSTEM_FONTS.get_or_init(|| {
        // The interface language picks among a script's fonts (Chinese or Japanese faces).
        egui_system_font_provider::SystemFontProvider::new().with_locale(Some(crate::i18n::code()))
    });
    let found = egui::FontProvider::font_for(system, request);
    let ms = started.elapsed().as_millis();
    match &found {
        Some(font) => tracing::info!(
            "fonts: U+{:04X} from the system's {} ({ms} ms)",
            c as u32,
            font.name
        ),
        None => tracing::info!("fonts: no font on this system has U+{:04X}", c as u32),
    }
    let mut font = found?;
    font.data.tweak = on_demand_tweak();
    Some(font)
}

#[cfg(any(windows, target_os = "macos"))]
impl egui::FontProvider for SystemFallback {
    fn font_for(&self, request: &egui::FallbackRequest<'_>) -> Option<egui::FontInsert> {
        if !self.reading.later() {
            return system_font(request);
        }
        let c = request.cluster.chars().next()?;
        let mono = *request.family == egui::FontFamily::Monospace;
        let answered = SYSTEM_FOUND
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .and_then(|found| found.get(&(c, mono)).cloned());
        if let Some(answer) = answered {
            return answer;
        }
        // Asked only once MDM's lists are known to have no font for it: while a list's file is
        // still being read, egui asks again after it, and the lists come first.
        if fallback_font(c, &font_dir(), crate::i18n::code(), false).is_err() {
            return None;
        }
        beside::run(format!("system U+{:04X} {mono}", c as u32), move || {
            let cluster = c.to_string();
            let family = if mono {
                egui::FontFamily::Monospace
            } else {
                egui::FontFamily::Proportional
            };
            let found = system_font(&egui::FallbackRequest {
                cluster: &cluster,
                family: &family,
            });
            SYSTEM_FOUND
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get_or_insert_with(Default::default)
                .insert((c, mono), found);
        });
        None
    }
}

/// Colour emoji (#2240): a cluster shown as an emoji (😀, 🎵, a flag, 👍🏽, ❤️) that the fonts
/// loaded up front don't have gets the system's colour emoji font, asked before the scripts'
/// lists and the system's cascade, so it is neither a box nor another font's black-and-white
/// shape picked for its block (Linux's fontconfig answers by block, [`fallback_font`]). egui
/// draws colour glyphs of every kind: Segoe UI Emoji's layers (`COLR`) on Windows, Apple Color
/// Emoji's bitmaps (`sbix`) on macOS, Noto Color Emoji's (`CBDT`) on Linux and Android. An emoji
/// the symbol fonts loaded up front have keeps their shape (Segoe UI Symbol has most on
/// Windows): egui picks a font by the character, not by how it is presented, and those fonts
/// draw MDM's own marks (✔, ↩), which are colour pictures in the emoji fonts.
#[derive(Default)]
struct EmojiFallback {
    reading: Reading,
}

impl egui::FontProvider for EmojiFallback {
    fn font_for(&self, request: &egui::FallbackRequest<'_>) -> Option<egui::FontInsert> {
        if !egui::epaint::text::has_emoji_presentation(request.cluster) {
            return None;
        }
        // macOS: Apple Color Emoji, as the system's cascade names it for an emoji; its file
        // (some 180 MB) is mapped there, not read.
        #[cfg(target_os = "macos")]
        return SystemFallback {
            reading: self.reading,
        }
        .font_for(request);
        #[cfg(not(target_os = "macos"))]
        {
            let c = request.cluster.chars().next()?;
            match emoji_font(c, !self.reading.later()) {
                Ok(found) => {
                    let (key, data) = found?;
                    Some(egui::FontInsert::new(&key, data, Vec::new()))
                }
                // Read beside the window's thread; egui asks again once it is in.
                Err(Later) => {
                    beside::run("emoji".to_owned(), || {
                        let _ = emoji_font('\u{1F600}', true);
                    });
                    None
                }
            }
        }
    }
}

/// Whether `bytes`' face `index` has colour glyphs egui draws as they are (`COLR`, `sbix`,
/// `CBDT`): an emoji font, not a black-and-white one with emoji shapes.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn colour_font(bytes: &[u8], index: u32) -> bool {
    use skrifa::raw::TableProvider as _;
    skrifa::FontRef::from_index(bytes, index)
        .is_ok_and(|font| font.colr().is_ok() || font.sbix().is_ok() || font.cbdt().is_ok())
}

/// The system's colour emoji font when it has `c` ([`EmojiFallback`]): found and read once, the
/// first time an emoji needs it (`read`; else [`Later`] until it is in).
#[cfg(not(target_os = "macos"))]
fn emoji_font(c: char, read: bool) -> Result<Option<(String, egui::FontData)>, Later> {
    type Found = Option<(String, egui::FontData)>;
    static FOUND: std::sync::Mutex<Option<Found>> = std::sync::Mutex::new(None);
    // The lock is never held while the file is read: the window's thread takes it to look.
    let known = FOUND.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let found = match known {
        Some(found) => found,
        None if !read => return Err(Later),
        None => {
            let found = colour_emoji_file().and_then(|(file, data)| {
                tracing::info!("fonts: {} loaded for colour emoji", file.display());
                let name = file.file_name()?.to_string_lossy().into_owned();
                Some((format!("emoji:{name}"), data.tweak(on_demand_tweak())))
            });
            if found.is_none() {
                tracing::info!("fonts: no colour emoji font on this system");
            }
            FOUND
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get_or_insert(found)
                .clone()
        }
    };
    let text = c.to_string();
    Ok(found.filter(|(_, data)| covers(data.bytes(), data.index, &text)))
}

/// The colour emoji font's file and font: [`colour_emoji_files`]' first that is one.
#[cfg(not(target_os = "macos"))]
fn colour_emoji_file() -> Option<(std::path::PathBuf, egui::FontData)> {
    colour_emoji_files().into_iter().find_map(|file| {
        let data = fonts_folder_font(&file)?;
        colour_font(data.bytes(), data.index).then_some((file, data))
    })
}

/// Windows' colour emoji font: Segoe UI Emoji, in the system's fonts folder.
#[cfg(windows)]
fn colour_emoji_files() -> Vec<std::path::PathBuf> {
    vec![font_path(&font_dir(), "seguiemj.ttf")]
}

/// Linux and Android: the fonts fontconfig (Android's fonts.xml) names for an emoji, a colour
/// one first where it ranks them (Noto Color Emoji where it is installed).
#[cfg(not(any(windows, target_os = "macos")))]
fn colour_emoji_files() -> Vec<std::path::PathBuf> {
    // Android's look-up reads a character alone.
    let pattern = if cfg!(target_os = "android") {
        ":charset=1f600"
    } else {
        ":charset=1f600:color=true"
    };
    // The emoji fonts are single-face files: the path alone names them.
    fc_lookup(pattern).into_iter().map(|f| f.path).collect()
}

/// The fonts for text outside the interface language, in the order they are asked: the colour
/// emoji font for an emoji ([`EmojiFallback`]), MDM's lists ([`ScriptFallback`]), then the
/// system's choice ([`SystemFallback`]).
fn on_demand_fonts(reading: Reading) -> Vec<std::sync::Arc<dyn egui::FontProvider>> {
    vec![
        std::sync::Arc::new(EmojiFallback { reading }),
        std::sync::Arc::new(ScriptFallback {
            reading,
            ..Default::default()
        }),
        #[cfg(any(windows, target_os = "macos"))]
        std::sync::Arc::new(SystemFallback { reading }),
    ]
}

/// Tell the text system where the scripts outside the interface language come from, once: read
/// beside the window's thread once its first frame is drawn ([`beside`]).
fn add_script_fallback(ctx: &egui::Context) {
    static ADDED: std::sync::Once = std::sync::Once::new();
    ADDED.call_once(|| {
        let providers = on_demand_fonts(Reading::Beside);
        beside::providers(providers.clone());
        for provider in providers {
            ctx.add_font_provider(provider);
        }
    });
}

/// The fonts' files read beside the window's thread once its first frame is drawn (#1292): the
/// fonts found on demand for text in other scripts (their files, fontconfig's answers, the
/// system's list of fonts), DirectWrite's faces (win32.rs), and every font file when the
/// language, View → Font or the language list asks for other fonts. An antivirus that checks
/// each file opened (Bitdefender's) held such an open for 8 s on the window's thread, and the
/// window froze meanwhile. Here the window draws with what it has (a box for a letter whose
/// font isn't in yet, the fonts it had for a change), and is told to look again once the files
/// are in. Before the first frame the start reads them where they are needed, as it always did.
pub(crate) mod beside {
    use std::collections::HashSet;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, OnceLock, mpsc};
    use std::time::Duration;

    type Job = Box<dyn FnOnce() + Send>;

    static STARTED: AtomicBool = AtomicBool::new(false);
    static CTX: OnceLock<egui::Context> = OnceLock::new();
    static PROVIDERS: OnceLock<Vec<Arc<dyn egui::FontProvider>>> = OnceLock::new();
    static QUEUE: Mutex<Option<mpsc::Sender<(String, Job)>>> = Mutex::new(None);
    /// The jobs on their way, by what they read: one asked again meanwhile isn't queued twice.
    static PENDING: Mutex<Option<HashSet<String>>> = Mutex::new(None);

    /// How long the thread waits for more after a job, to tell the window once for them all.
    const GATHER: Duration = Duration::from_millis(40);

    /// The window drew its first frame (app.rs): from now on its fonts are read here.
    pub fn start(ctx: &egui::Context) {
        let _ = CTX.set(ctx.clone());
        STARTED.store(true, Ordering::Release);
    }

    /// Whether the window's fonts are read here ([`start`]).
    pub fn started() -> bool {
        STARTED.load(Ordering::Acquire)
    }

    /// The window's font providers ([`super::add_script_fallback`]): set again once a font is
    /// in, so egui asks them again for the letters they had no font for yet.
    pub(super) fn providers(p: Vec<Arc<dyn egui::FontProvider>>) {
        let _ = PROVIDERS.set(p);
    }

    /// Run `job` on the `fonts` thread, once for `key` while it is on its way; the window is told
    /// to look again afterwards.
    pub fn run(key: String, job: impl FnOnce() + Send + 'static) {
        let new = PENDING
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(HashSet::new)
            .insert(key.clone());
        if !new {
            return;
        }
        let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        if queue.is_none() {
            let (tx, rx) = mpsc::channel::<(String, Job)>();
            let started = std::thread::Builder::new()
                .name("fonts".into())
                .spawn(move || work(rx));
            if let Err(e) = started {
                tracing::warn!("fonts: no thread to read them on: {e}");
                return;
            }
            *queue = Some(tx);
        }
        if let Some(tx) = queue.as_ref() {
            let _ = tx.send((key, Box::new(job)));
        }
    }

    fn work(rx: mpsc::Receiver<(String, Job)>) {
        while let Ok(first) = rx.recv() {
            let mut batch = vec![first];
            while let Ok(more) = rx.recv_timeout(GATHER) {
                batch.push(more);
            }
            for (key, job) in batch {
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).is_err() {
                    tracing::warn!("fonts: reading {key} failed");
                }
                if let Some(pending) = PENDING.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                    pending.remove(&key);
                }
            }
            // egui asks the providers again (it forgets which letters they had nothing for)
            // and draws the text again, with the fonts now in.
            if let (Some(ctx), Some(providers)) = (CTX.get(), PROVIDERS.get()) {
                ctx.set_font_providers(providers.clone());
                ctx.request_repaint();
            }
        }
    }
}

/// View → Font (#1489): the sizes the menu offers, in percent of the theme's own sizes. The list
/// stops at 150 %: above it the letters outgrow the fixed-height rows (the menu bar's titles and
/// the tree's lines), which the issue accepts as tight but not as cut.
pub const TEXT_SIZES: &[u16] = &[75, 80, 90, 100, 110, 120, 125, 150];

/// View → Font (#1489), percent: the interface's text drawn that much larger or smaller
/// than the theme's sizes. Unlike View → Interface size (which zooms every window), the layout
/// keeps its measurements: only the letters change.
static TEXT_SIZE: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(100);

/// View → Font (#1489): the font file the interface's text is drawn in, or none for the
/// computer's own font. It is read beside the window's thread ([`set_ui_font`]); [`UI_FONT_READY`]
/// holds what was read.
static UI_FONT: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);

/// The chosen file's bytes, once read: the path and the bytes egui draws with, shared with the
/// font definitions (an `Arc`, so a large collection is held once). A font that is loading (or
/// that failed) leaves the previous one in place.
static UI_FONT_READY: std::sync::Mutex<Option<(std::path::PathBuf, std::sync::Arc<Vec<u8>>)>> =
    std::sync::Mutex::new(None);

/// What the thread reading the chosen font read: its path, whether a failure should be shown (a
/// pick; a start is quiet), and its bytes, or `None` when egui can't draw with it.
type UiFontRead = (std::path::PathBuf, bool, Option<Vec<u8>>);

/// The last [`UiFontRead`], taken by [`poll_ui_font`].
static UI_FONT_RESULT: std::sync::Mutex<Option<UiFontRead>> = std::sync::Mutex::new(None);

/// View → Font (#1489): moved with each change of the interface's font, so the text is
/// rasterized again ([`classic_text`]).
static FONT_GENERATION: AtomicU64 = AtomicU64::new(0);

/// What [`poll_ui_font`] found: the chosen font is in use, or it can't be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UiFontLoad {
    /// The chosen file is read and egui can draw with it: load the fonts again.
    Loaded,
    /// The chosen file can't be used; the font in use stays.
    Failed,
}

/// View → Font (#1489): draw the interface's text in `path` (`None`: the computer's own font)
/// from now on. A file is read beside the window's thread; [`poll_ui_font`] says when it is in
/// use, and [`reload_fonts`] loads the fonts again then. `announce` says whether a file that
/// can't be used is shown to the person: it is when they picked it, and not at start, where a
/// saved file that has since gone missing is logged and the system font is used quietly.
/// `again` says whether a file is read again when it is the one already drawn with: a pick and
/// the checked line in View → Font ask for it, so one that has since changed or gone says so; a
/// start reads the saved file once anyway.
pub fn set_ui_font(path: Option<std::path::PathBuf>, announce: bool, again: bool) {
    let previous = {
        let mut current = UI_FONT.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::replace(&mut *current, path.clone())
    };
    if previous == path && path.is_none() {
        return;
    }
    *UI_FONT_RESULT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    match path {
        None => {
            *UI_FONT_READY.lock().unwrap_or_else(|e| e.into_inner()) = None;
            FONT_GENERATION.fetch_add(1, Ordering::Relaxed);
        }
        Some(path) => {
            if !again
                && UI_FONT_READY
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                    .is_some_and(|(ready, _)| *ready == path)
            {
                return;
            }
            let _ = std::thread::Builder::new()
                .name("ui-font".into())
                .spawn(move || {
                    let bytes = read_chosen_font(&path);
                    // Chosen again while this read ran: the newer choice's own thread answers
                    // for it; this one must not overwrite what that thread leaves.
                    if UI_FONT.lock().unwrap_or_else(|e| e.into_inner()).as_deref()
                        == Some(path.as_path())
                    {
                        *UI_FONT_RESULT.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some((path, announce, bytes));
                    }
                });
        }
    }
}

/// Take what the thread reading the chosen font read, if anything: the font is in use now
/// (`Loaded`: load the fonts again), or it can't be (`Failed`: keep the one in use and say so).
/// A failure at start is not `Failed`: it is logged, and the system font is used quietly.
/// Called every frame, never waiting.
pub fn poll_ui_font() -> Option<UiFontLoad> {
    let chosen = UI_FONT.lock().unwrap_or_else(|e| e.into_inner()).clone()?;
    let result = UI_FONT_RESULT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    let (path, announce, bytes) = result?;
    // Chosen again while it was read: what came back is for an older choice.
    if path != chosen {
        return None;
    }
    match bytes {
        Some(bytes) => {
            *UI_FONT_READY.lock().unwrap_or_else(|e| e.into_inner()) =
                Some((path, std::sync::Arc::new(bytes)));
            FONT_GENERATION.fetch_add(1, Ordering::Relaxed);
            Some(UiFontLoad::Loaded)
        }
        None if announce => Some(UiFontLoad::Failed),
        None => None,
    }
}

/// The font file View → Font chose and that is in use, if one is (Windows' DirectWrite draws
/// with it too).
pub(crate) fn chosen_ui_font() -> Option<std::path::PathBuf> {
    UI_FONT_READY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|(path, _)| path.clone())
}

/// The chosen font's bytes, when one is in use ([`chosen_ui_font`]), shared rather than copied.
fn ui_font_bytes() -> Option<std::sync::Arc<Vec<u8>>> {
    UI_FONT_READY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|(_, bytes)| bytes.clone())
}

/// The setting's value, before the first frame (it is read at start). A saved size that isn't
/// one the menu offers (an older value, a hand-edited file) snaps to the nearest one, so the
/// menu always shows a checked size.
pub fn init_text_size(percent: u16) {
    TEXT_SIZE.store(snap_text_size(percent), Ordering::Relaxed);
}

/// The size of [`TEXT_SIZES`] closest to `percent` (the smaller of two equally close ones).
fn snap_text_size(percent: u16) -> u16 {
    TEXT_SIZES
        .iter()
        .copied()
        .min_by_key(|p| p.abs_diff(percent))
        .unwrap_or(100)
}

/// View → Font: draw the interface's text at `percent` of the theme's sizes from now on,
/// in every window, and keep the choice (the caller saves it).
pub fn set_text_size(ctx: &egui::Context, percent: u16) {
    init_text_size(percent);
    text_styles(ctx);
    ctx.request_repaint();
}

/// The interface's text size now, in percent of the theme's own ([`TEXT_SIZES`]).
pub fn text_size() -> u16 {
    TEXT_SIZE.load(Ordering::Relaxed)
}

/// Load the fonts again after the interface's font changed (View → Font): the same script fonts
/// as before, on top of the new one.
pub fn reload_fonts(ctx: &egui::Context) {
    let all = LOADED.lock().unwrap().as_ref().is_some_and(|l| l.1);
    *LOADED.lock().unwrap() = None;
    load_fonts(ctx, all);
    ctx.request_repaint();
}

/// The computer's own interface font, whatever View → Font chose: Segoe UI as IDM has it on
/// Windows, the system's own elsewhere.
fn system_ui_font() -> Option<egui::FontData> {
    #[cfg(windows)]
    return fonts_folder_font(&font_dir().join("segoeui.ttf"));
    #[cfg(target_os = "macos")]
    return ["SFNS.ttf", "Helvetica.ttc"]
        .iter()
        .find_map(|f| fonts_folder_font(&font_dir().join(f)));
    #[cfg(target_os = "linux")]
    return fc_font("sans-serif").map(|(_, bytes)| font_data(bytes));
    #[cfg(target_os = "android")]
    return android_font("sans-serif");
}

/// The script fonts for `code` (every language's with `all`), in fallback order.
fn script_fonts(code: &str, all: bool) -> Vec<(String, egui::FontData)> {
    #[cfg(any(windows, target_os = "macos"))]
    let fonts = script_fonts_in(&font_dir(), code, all);
    #[cfg(target_os = "linux")]
    let fonts = script_fonts_in(std::path::Path::new(""), code, all);
    #[cfg(not(target_os = "android"))]
    return fonts;
    #[cfg(target_os = "android")]
    return android_script_fonts(crate::android::font_families(), code, all);
}

#[cfg(any(target_os = "android", all(test, feature = "android-core")))]
fn android_script_fonts(
    families: &[crate::android::FontFamily],
    code: &str,
    all: bool,
) -> Vec<(String, egui::FontData)> {
    let mut loaded = std::collections::HashSet::new();
    SCRIPT_LANGS
        .iter()
        .filter(|(ours, _)| *ours == code)
        .chain(SCRIPT_LANGS.iter().filter(|(ours, _)| all && *ours != code))
        .filter_map(|(_, fc)| {
            let (family, data) = android_candidates(families, &format!(":lang={fc}"))
                .into_iter()
                .find_map(|family| {
                    android_font_data(&family.file, family.index).map(|data| (family, data))
                })?;
            loaded.insert((&family.file, family.index)).then(|| {
                (
                    format!("android:{}#{}", family.file.display(), family.index),
                    data,
                )
            })
        })
        .collect()
}

/// [`script_fonts`] from the fonts folder `dir` (Windows and macOS; Linux asks fontconfig).
#[cfg(not(target_os = "android"))]
fn script_fonts_in(dir: &std::path::Path, code: &str, all: bool) -> Vec<(String, egui::FontData)> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        SCRIPT_FONTS
            .iter()
            .filter(|(_, _, langs)| all || langs.contains(&code))
            // The first file there is used (older systems name some differently); a .ttc's
            // regular face is the one drawn with ([`text_face`], #1483). A Chinese one must have
            // its script's own characters (#1605: [`script_probe`]), and the log says which.
            .filter_map(|(key, files, _)| {
                #[cfg(windows)]
                if let Some((script, probe)) = script_probe(key) {
                    let found = files.iter().find_map(|f| {
                        let data = fonts_folder_font(&font_path(dir, f))?;
                        covers(data.bytes(), data.index, probe).then_some((*f, data))
                    });
                    return match found {
                        Some((file, data)) => {
                            tracing::info!("fonts: {script} from {file} face {}", data.index);
                            Some(((*key).to_owned(), data))
                        }
                        None => {
                            tracing::warn!(
                                "fonts: no {script} font with its characters in {} (looked for {}): its text comes from other fonts, or shows as boxes",
                                dir.display(),
                                files.join(", ")
                            );
                            None
                        }
                    };
                }
                let data = files.iter().find_map(|f| fonts_folder_font(&font_path(dir, f)))?;
                Some(((*key).to_owned(), data))
            })
            .collect()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = dir;
        // Several languages share a font (Devanagari, the CJK collection): loaded once.
        let mut looked = std::collections::HashMap::new();
        SCRIPT_LANGS
            .iter()
            .filter(|(ours, _)| all || *ours == code)
            .filter_map(|(_, fc)| pick_font(fc_files().get(&format!(":lang={fc}"))?, &mut looked))
            .map(|(f, bytes)| (format!("fc:{}", f.display()), font_data(bytes)))
            .collect()
    }
}

/// The font fontconfig picks for `pattern` (one of [`fc_files`]'s): the first of its answers egui
/// can draw with, its file and bytes.
#[cfg(target_os = "linux")]
fn fc_font(pattern: &str) -> Option<(std::path::PathBuf, Vec<u8>)> {
    pick_font(fc_files().get(pattern)?, &mut Default::default())
}

/// Every font file the windows may need, as fontconfig picks it: the interface font
/// (`sans-serif`) and each script's (`:lang=…`). Each answer is an `fc-match` program; asked one
/// after the other on the window's thread, the thirty of them held up MDM's first frame for 2 s
/// on an idle computer and past the freeze report's 8 s on a busy one (#164). So they are asked
/// once, all together (a third of the time), and [`prepare_fonts`] starts that while the window
/// opens; the fonts only wait for what is still running. A font installed while MDM runs is
/// used from its next start.
#[cfg(target_os = "linux")]
fn fc_files() -> &'static std::collections::HashMap<String, Vec<std::path::PathBuf>> {
    use std::process::Stdio;
    static FILES: std::sync::OnceLock<std::collections::HashMap<String, Vec<std::path::PathBuf>>> =
        std::sync::OnceLock::new();
    FILES.get_or_init(|| {
        let running: Vec<_> = ["sans-serif", SYMBOL_PATTERN]
            .into_iter()
            .map(str::to_owned)
            .chain(SCRIPT_LANGS.iter().map(|(_, fc)| format!(":lang={fc}")))
            .filter_map(|pattern| {
                let child = fc_match(&pattern)
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                    .ok()?;
                Some((pattern, child))
            })
            .collect();
        running
            .into_iter()
            .filter_map(|(pattern, child)| {
                let out = child.wait_with_output().ok()?;
                let files = fc_candidates(&String::from_utf8_lossy(&out.stdout));
                (out.status.success() && !files.is_empty()).then_some((pattern, files))
            })
            .collect()
    })
}

/// Start looking up the system's fonts while the window opens (Linux: [`fc_files`]); Windows and
/// macOS read theirs from known files, quickly, when the fonts load.
pub fn prepare_fonts() {
    #[cfg(target_os = "linux")]
    let _ = std::thread::Builder::new().name("fonts".into()).spawn(|| {
        fc_files();
    });
    #[cfg(target_os = "android")]
    let _ = std::thread::Builder::new().name("fonts".into()).spawn(|| {
        crate::android::font_families();
    });
}

/// The script fonts loaded now: the interface language's, or all of them.
static LOADED: std::sync::Mutex<Option<(String, bool)>> = std::sync::Mutex::new(None);

/// Load the fonts the interface language needs (after it changed).
pub fn language_fonts(ctx: &egui::Context) {
    let all = LOADED.lock().unwrap().as_ref().is_some_and(|l| l.1);
    load_fonts(ctx, all);
}

/// Load every script font, for a list of all languages by their own names, until
/// [`interface_fonts`] lets them go.
pub fn all_scripts(ctx: &egui::Context) {
    load_fonts(ctx, true);
}

/// Every script's font is in the window's fonts now ([`all_scripts`] reads them beside the
/// window's thread): a list of every language by its own name waits for it, or its first frames
/// draw empty boxes for the scripts not in yet (#2481).
static ALL_IN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether [`all_scripts`]' fonts are in.
pub fn all_scripts_ready() -> bool {
    ALL_IN.load(Ordering::Acquire)
}

/// Back to the interface language's script fonts only, once no list of every language shows
/// (#72: CJK fonts alone are 13–20 MB each; the language picker had kept them all loaded).
pub fn interface_fonts(ctx: &egui::Context) {
    load_fonts(ctx, false);
}

fn load_fonts(ctx: &egui::Context, all: bool) {
    #[cfg(windows)]
    classic_text(ctx);
    let code = crate::i18n::code().to_owned();
    let mut loaded = LOADED.lock().unwrap();
    // Only the script fonts depend on the language: rebuild when that set changes.
    let needs = |code: &str| -> Vec<&str> {
        #[cfg(any(windows, target_os = "macos"))]
        return SCRIPT_FONTS
            .iter()
            .filter(|(_, _, langs)| all || langs.contains(&code))
            .map(|(key, ..)| *key)
            .collect();
        #[cfg(not(any(windows, target_os = "macos")))]
        return SCRIPT_LANGS
            .iter()
            .filter(|(ours, _)| all || *ours == code)
            .map(|(ours, _)| *ours)
            .collect();
    };
    if let Some((old, old_all)) = loaded.as_ref()
        && *old_all == all
        && needs(old) == needs(&code)
    {
        *loaded = Some((code, all));
        return;
    }
    // Every font file is read again (a CJK font alone is 13-20 MB): beside the window's thread
    // once it draws (#1292), with the fonts it has until they are in; the newest asked wins.
    ALL_IN.store(false, Ordering::Release);
    if beside::started() {
        static ASKED: AtomicU64 = AtomicU64::new(0);
        let asked = ASKED.fetch_add(1, Ordering::AcqRel) + 1;
        let (ctx, code_now) = (ctx.clone(), code.clone());
        beside::run(format!("fonts {asked}"), move || {
            let defs = font_definitions(&code_now, all);
            if ASKED.load(Ordering::Acquire) == asked {
                ctx.set_fonts(defs);
                text_styles(&ctx);
                ALL_IN.store(all, Ordering::Release);
                ctx.request_repaint();
            }
        });
    } else {
        ctx.set_fonts(font_definitions(&code, all));
        ALL_IN.store(all, Ordering::Release);
    }
    text_styles(ctx);
    *loaded = Some((code, all));
}

/// IDM draws with Segoe UI 9 pt (12 px at 100 %): the system's own copy, nothing bundled
/// (elsewhere the system's interface font, [`system_ui_font`]; else egui's default font). View →
/// Font's file, when one is chosen, leads every family in its place. Every family falls back to
/// the system's font (Tahoma has no Armenian or Georgian), then to the script fonts for `code`
/// (all with `all`).
fn font_definitions(code: &str, all: bool) -> egui::FontDefinitions {
    let mut defs = egui::FontDefinitions::default();
    // View → Font (#1489): the chosen file leads the regular families (a theme's own font,
    // Tahoma's, stays behind it); the computer's own font follows as a fallback, then the
    // scripts'. The bold families keep their own files: a chosen regular font has no bold face,
    // and Windows draws its bold text with Tahoma Bold and Arial Bold.
    let chosen = ui_font_bytes();
    let custom = chosen.is_some();
    let system_data = system_ui_font().map(std::sync::Arc::new);
    let chosen_data = chosen.map(|bytes| std::sync::Arc::new(font_data_shared(bytes)));
    let ui = chosen_data.clone().or_else(|| system_data.clone());
    if let Some(data) = &ui {
        defs.font_data.insert("segoe-ui".into(), data.clone());
        for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            defs.families
                .entry(fam)
                .or_default()
                .insert(0, "segoe-ui".into());
        }
    }
    // The computer's own font as a family of its own, whatever View → Font chose: the "System
    // font" menu item is drawn in it, so it stays readable when a chosen file isn't (#1489).
    if let Some(data) = &system_data {
        defs.font_data.insert("system-ui".into(), data.clone());
    }
    #[cfg(windows)]
    crate::winui::install_fonts(&mut defs, Some(&font_dir()));
    #[cfg(not(windows))]
    crate::winui::install_fonts(&mut defs, None);
    // Android: the bold families are the system's Medium (Roboto at weight 500), Material's
    // weight for titles, labels and buttons; else they would be the regular font (#2466).
    #[cfg(target_os = "android")]
    android_medium(&mut defs);
    let system_ui = if system_data.is_some() {
        let mut list = vec!["system-ui".to_owned()];
        if let Some(ui) = defs.families.get(&egui::FontFamily::Proportional) {
            list.extend(ui.iter().filter(|f| *f != "system-ui").cloned());
        }
        list
    } else {
        defs.families
            .get(&egui::FontFamily::Proportional)
            .cloned()
            .unwrap_or_default()
    };
    defs.families
        .insert(egui::FontFamily::Name("system-ui".into()), system_ui);
    if custom {
        for (family, list) in defs.families.iter_mut() {
            if replaced_by_chosen(family) {
                list.retain(|f| f != "segoe-ui");
                list.insert(0, "segoe-ui".into());
            }
        }
    }
    // A fallback's glyphs sit on the baseline of the family's first font (Japanese next to
    // Latin digits, Georgian in a Tahoma line), not centred in its row.
    let on_baseline = |data: egui::FontData| {
        let mut tweak = egui::FontTweak::default();
        tweak.set_baseline_fallback(true);
        std::sync::Arc::new(data.tweak(tweak))
    };
    let mut fallbacks: Vec<String> = Vec::new();
    if let Some(data) = system_data {
        defs.font_data.insert(
            "segoe-ui-fallback".into(),
            on_baseline(data.as_ref().clone()),
        );
        fallbacks.push("segoe-ui-fallback".into());
    }
    for (key, data) in script_fonts(code, all) {
        defs.font_data.insert(key.clone(), on_baseline(data));
        fallbacks.push(key);
    }
    for (k, data) in symbol_fonts().into_iter().enumerate() {
        let key = format!("symbols-{k}");
        defs.font_data.insert(key.clone(), on_baseline(data));
        fallbacks.push(key);
    }
    for list in defs.families.values_mut() {
        for f in &fallbacks {
            // The computer's font already leads the two built-in families when it is the
            // interface's own (as itself, not a fallback); when a file was chosen, it follows it.
            if !custom && f == "segoe-ui-fallback" && list.first().is_some_and(|l| l == "segoe-ui")
            {
                continue;
            }
            if !list.contains(f) {
                list.push(f.clone());
            }
        }
    }
    #[cfg(windows)]
    sharp_text(&mut defs);
    only_loadable_fonts(&mut defs);
    defs
}

/// Whether View → Font's chosen file takes `family`'s place ([`font_definitions`]): the regular families
/// (the interface's, the theme's, Tahoma's), not the bold ones, which have faces of their own,
/// or `system-ui`, which stays the computer's own font.
fn replaced_by_chosen(family: &egui::FontFamily) -> bool {
    match family {
        egui::FontFamily::Proportional | egui::FontFamily::Monospace => true,
        egui::FontFamily::Name(name) => {
            !matches!(&**name, "tahoma-bold" | "arial-bold" | "system-ui")
        }
    }
}

/// Latin, Greek and Cyrillic text drawn the way Windows' classic controls draw it (#262, #323,
/// #334), by DirectWrite ([`crate::win32::text_rasterizer`]): the fonts' shapes and, with them,
/// whole-pixel widths, so a letter's width and the place it is drawn for finally agree. That
/// disagreement is what glued some letters together and pushed others apart. Set again when the
/// interface's direction changes: a right-to-left line needs its brackets mirrored by the shaper.
#[cfg(windows)]
fn classic_text(ctx: &egui::Context) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static DRAWN: AtomicU64 = AtomicU64::new(u64::MAX);
    let rtl = crate::i18n::rtl();
    let smooth = SMOOTH_TEXT.load(Ordering::Relaxed);
    // A CJK face depends on the interface language (its glyph variants), and the glyph atlas
    // keeps what was rasterized: a change of CJK language installs the rasterizer again.
    let lang = match crate::i18n::code() {
        "zh-hans" => 1,
        "zh-hant" => 2,
        "ja" => 3,
        "ko" => 4,
        _ => 0,
    };
    let now = (FONT_GENERATION.load(Ordering::Relaxed) << 8)
        | u64::from(rtl)
        | (u64::from(smooth) << 1)
        | (lang << 2);
    if DRAWN.swap(now, Ordering::Relaxed) != now {
        ctx.set_glyph_rasterizers(
            crate::win32::text_rasterizer(font_dir(), rtl, smooth)
                .into_iter()
                .collect(),
        );
    }
}

/// View → Text: smooth (DirectWrite's natural look) or classic (hinted whole-pixel text, as
/// Windows' old controls, the default). Only Windows has the choice: elsewhere egui draws the text.
static SMOOTH_TEXT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The setting's value, before the first frame (it is read at start).
pub fn init_smooth_text(on: bool) {
    SMOOTH_TEXT.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Draw the text smooth (`true`) or classic from now on, in every window. Windows only: View →
/// Text exists only there, where DirectWrite draws the text; elsewhere egui draws it.
#[cfg(windows)]
pub fn set_smooth_text(ctx: &egui::Context, on: bool) {
    init_smooth_text(on);
    classic_text(ctx);
}

/// The text [`classic_text`] leaves to egui (Arabic, Hebrew, Indic, Thai, CJK; marks clustered
/// with their letter), fitted to whole pixels (#262) with hinting for egui's anti-aliased output.
/// Mono hinting targets black-and-white bitmaps: at small sizes it can distort curves and make
/// diagonals jagged. Smooth hinting keeps those outlines suited to coverage rendering, while
/// allowing horizontal grid-fitting so upright strokes stay sharp. Keep whole-pixel glyph origins
/// and the shaper's advances, so this changes neither layout nor the interface size. Linux and
/// macOS keep egui's defaults.
#[cfg(windows)]
fn sharp_text(defs: &mut egui::FontDefinitions) {
    for data in defs.font_data.values_mut() {
        let data = std::sync::Arc::make_mut(data);
        data.tweak.hinting_target =
            egui::epaint::text::HintingTarget::Smooth(egui::epaint::text::SmoothHinting {
                light: false,
                symmetric_rendering: false,
                preserve_linear_metrics: false,
            });
        data.tweak.subpixel_binning = Some(false);
    }
}

/// Windows' "Animation effects" followed (#2188): with them off, MDM's own motion stands still
/// too ([`set_motion`]), as Android's "Remove animations" already makes it. Asked of Windows at
/// the first frame and every 2 s after, so a change applies without a restart.
#[cfg(windows)]
pub fn follow_motion(ctx: &egui::Context) {
    use std::time::{Duration, Instant};
    static LAST: std::sync::Mutex<Option<(Instant, bool)>> = std::sync::Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_some_and(|(at, _)| at.elapsed() < Duration::from_secs(2)) {
        return;
    }
    let off = !crate::win32::client_animations();
    let changed = last.is_none_or(|(_, was)| was != off);
    *last = Some((Instant::now(), off));
    if changed {
        crate::phonekit::set_reduced_motion(off);
        set_motion(ctx, off);
    }
}

/// egui's own motion off (`off`: a section folding open, a smooth scroll, both at once) or as
/// egui has it.
#[cfg(any(windows, test))]
fn set_motion(ctx: &egui::Context, off: bool) {
    let plain = egui::Style::default();
    ctx.all_styles_mut(|s| {
        s.animation_time = if off { 0.0 } else { plain.animation_time };
        s.scroll_animation = if off {
            egui::style::ScrollAnimation::none()
        } else {
            plain.scroll_animation
        };
    });
}

/// egui's text sizes from the theme (tooltips, multi-line boxes).
fn text_styles(ctx: &egui::Context) {
    let m = metrics();
    ctx.all_styles_mut(|s| {
        use egui::{FontId, TextStyle};
        s.text_styles = [
            (
                TextStyle::Small,
                FontId::proportional(font_size(m.font_small)),
            ),
            (
                TextStyle::Body,
                FontId::proportional(font_size(m.font_body)),
            ),
            (
                TextStyle::Button,
                FontId::proportional(font_size(m.font_body)),
            ),
            (
                TextStyle::Monospace,
                FontId::monospace(font_size(m.font_body)),
            ),
            (
                TextStyle::Heading,
                FontId::proportional(font_size(m.font_heading)),
            ),
        ]
        .into();
    });
}

/// The size a role is drawn at: View → Font draws it at that percent of the role's size
/// (#1489), and in a Chinese, Japanese or Korean interface the result is no smaller than the
/// theme's `font.cjk` (their glyphs are denser than Latin's at the same size, #837). Other
/// languages keep the scaled size exactly. The text changes; the layout's measurements don't.
pub fn font_size(size: f32) -> f32 {
    font_size_at(crate::i18n::code(), size, metrics().font_cjk, text_size())
}

/// [`font_size`] in full, apart so tests can check it whatever the settings say.
fn font_size_at(code: &str, size: f32, cjk: f32, percent: u16) -> f32 {
    font_size_for(code, scaled(size, percent), cjk)
}

/// [`font_size`]'s last step, apart so tests can check it whatever the settings say.
fn scaled(size: f32, percent: u16) -> f32 {
    size * f32::from(percent) / 100.0
}

/// [`font_size`] for an interface language `code` and a theme's CJK floor (also the production
/// path, so the test covers what the UI calls).
fn font_size_for(code: &str, size: f32, cjk: f32) -> f32 {
    if crate::i18n::cjk_code(code) {
        size.max(cjk)
    } else {
        size
    }
}

pub fn apply(ctx: &egui::Context) {
    add_script_fallback(ctx);
    load_fonts(ctx, false);
    // A press held for a while is still a click when let go over the control, as in Windows
    // (egui gives it up after 0.8 s).
    ctx.options_mut(|o| {
        o.input_options.max_click_duration = f64::INFINITY;
        // Ctrl + / Ctrl − / Ctrl 0 step through View → Interface size and are saved (scale.rs),
        // not egui's own 10 % steps.
        o.zoom_with_keyboard = false;
        // Every window's theme (its caption) is MDM's to give: the main window's in
        // `apply_mode`, each dialog's in `dialogs::keep_theme`, the caption the theme's surface.
        // egui's own would set the mode's instead, behind them, and the caption would have to
        // be checked with DWM again and again (#633).
        o.sync_window_theme = false;
    });
    egui_extras::install_image_loaders(ctx);
    apply_theme(ctx);
}

/// egui's own visuals from the active theme: each variant into its egui theme (the mode
/// switches between them), so tooltips and a multi-line box's scroll bar follow the theme too.
pub fn apply_theme(ctx: &egui::Context) {
    let theme = current();
    let m = &theme.metrics;
    let radius = |r: f32| CornerRadius::same(r.round().clamp(0.0, 255.0) as u8);
    let visuals = |base: Visuals, c: &Palette| {
        let mut v = base;
        v.panel_fill = c.egui_panel;
        v.window_fill = c.egui_window;
        v.extreme_bg_color = c.egui_extreme;
        v.faint_bg_color = c.egui_faint;
        v.override_text_color = Some(c.egui_text);
        v.selection.bg_fill = c.selection;
        v.selection.stroke = Stroke::new(1.0, c.egui_selection_text);
        // Square-ish Windows controls rather than egui's rounded ones.
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = radius(m.widget_radius);
        }
        v.widgets.inactive.bg_fill = c.egui_widget;
        v.widgets.inactive.weak_bg_fill = c.egui_widget;
        // Transparent: egui's own (light widgets have none).
        if c.egui_widget_border != egui::Color32::TRANSPARENT {
            v.widgets.inactive.bg_stroke = Stroke::new(1.0, c.egui_widget_border);
        }
        v.window_corner_radius = CornerRadius::same(0);
        // Tooltips as Windows 11's: rounded corners, a hairline border, roomy padding.
        v.menu_corner_radius = radius(m.popup_radius);
        v.window_stroke = Stroke::new(1.0, c.egui_window_border);
        v
    };
    ctx.set_visuals_of(egui::Theme::Dark, visuals(Visuals::dark(), &theme.dark));
    ctx.set_visuals_of(egui::Theme::Light, visuals(Visuals::light(), &theme.light));
    let margin = |v: f32| v.round().clamp(0.0, 127.0) as i8;
    ctx.all_styles_mut(|s| {
        // A finger is wider than a pointer: on Android a touch near a control (a desktop
        // window's small button, check box or field, on a phone's page) still reaches it.
        if cfg!(target_os = "android") {
            s.interaction.interact_radius = 12.0;
        }
        s.spacing.tooltip_width = m.tooltip_width;
        s.spacing.menu_margin = egui::Margin {
            left: margin(m.tooltip_margin_x),
            right: margin(m.tooltip_margin_x),
            top: margin(m.tooltip_margin_top),
            bottom: margin(m.tooltip_margin_bottom),
        };
    });
    text_styles(ctx);
}

#[cfg(test)]
mod motion_tests {
    /// #2188: with Windows' animation effects off, egui's own motion is instant; back on, as
    /// egui has it.
    #[test]
    fn motion_off_makes_egui_instant_and_back() {
        let ctx = egui::Context::default();
        let plain = egui::Style::default();
        super::set_motion(&ctx, true);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let s = ctx.style_of(theme);
            assert_eq!(s.animation_time, 0.0);
            assert_eq!(s.scroll_animation, egui::style::ScrollAnimation::none());
        }
        super::set_motion(&ctx, false);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let s = ctx.style_of(theme);
            assert_eq!(s.animation_time, plain.animation_time);
            assert_eq!(s.scroll_animation, plain.scroll_animation);
        }
    }
}

#[cfg(test)]
mod mode_tests {
    use super::{font_size_at, font_size_for, scaled, snap_text_size, wanted};

    /// #60: Always dark wins whatever the system says; otherwise Dark Mode support follows it.
    /// #1292: a theme file picked in View → Theme is read beside the window's thread, and the
    /// last one picked is the one made active; one that can't be read leaves the classic look.
    /// (Files that aren't there: the classic look stays, as the other tests expect it.)
    #[test]
    fn a_theme_file_picked_is_read_beside_the_window_thread() {
        // Taking the pick clears the pywal file followed: not while its own test checks it.
        let _one_at_a_time = crate::themefile::PYWAL_TEST
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let ctx = egui::Context::default();
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first.toml").display().to_string();
        let last = dir.path().join("last.toml").display().to_string();
        assert!(
            !super::pick(&first, &ctx),
            "a file is read beside the window's thread"
        );
        assert!(!super::pick(&last, &ctx));
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !super::poll_pick() {
            assert!(std::time::Instant::now() < until, "the pick never came in");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(super::selected(), last, "the last pick wins");
        assert_eq!(super::current().id, super::CLASSIC.id);
        assert!(!super::poll_pick(), "taken once");
        assert!(super::built_in("metro") && super::built_in("") && !super::built_in(&first));
    }

    #[test]
    fn always_dark_wins_else_the_system_decides() {
        for system in [false, true] {
            for support in [false, true] {
                assert!(wanted(support, true, system), "always dark");
            }
            assert_eq!(wanted(true, false, system), system, "following the system");
            assert!(!wanted(false, false, system), "support off: light");
        }
    }

    /// #837: Chinese, Japanese and Korean text keeps the theme's floor; English and the other
    /// languages keep their measured size. A role already larger keeps it.
    #[test]
    fn cjk_text_keeps_the_themes_floor() {
        assert_eq!(crate::palette::Metrics::CLASSIC.font_cjk, 12.0);
        for code in ["zh-hans", "zh-hant", "ja", "ko"] {
            assert_eq!(font_size_for(code, 11.0, 12.0), 12.0, "{code}");
            assert_eq!(font_size_for(code, 13.0, 12.0), 13.0, "{code}");
        }
        for code in ["en", "de", "ar", "ru", "th"] {
            assert_eq!(font_size_for(code, 11.0, 12.0), 11.0, "{code}");
        }
        // A theme that asks for a larger floor gets it; one that asks for less than the role
        // doesn't shrink the role.
        assert_eq!(font_size_for("zh-hans", 11.0, 14.0), 14.0);
        assert_eq!(font_size_for("zh-hans", 16.0, 14.0), 16.0);
    }

    /// #1489: View → Font draws the interface's text at that percent of the role's size;
    /// 100 keeps the theme's sizes exactly.
    #[test]
    fn the_text_size_is_a_percent_of_the_themes_sizes() {
        assert_eq!(scaled(12.0, 100), 12.0);
        assert_eq!(scaled(12.0, 150), 18.0);
        assert_eq!(scaled(10.0, 75), 7.5);
    }

    /// #837, #1489: a smaller text size doesn't take Chinese, Japanese or Korean text under the
    /// theme's floor: the floor applies after the percentage, not before it.
    #[test]
    fn a_smaller_text_size_keeps_the_cjk_floor() {
        assert_eq!(font_size_at("zh-hans", 12.0, 12.0, 75), 12.0);
        assert_eq!(font_size_at("ja", 11.0, 12.0, 75), 12.0);
        assert_eq!(font_size_at("en", 12.0, 12.0, 75), 9.0);
        assert_eq!(font_size_at("zh-hans", 12.0, 12.0, 150), 18.0);
    }

    /// #1489: a saved size the menu doesn't offer snaps to the nearest one, so a size is always
    /// checked (a hand-edited 130 % shows 125 %).
    #[test]
    fn a_saved_text_size_snaps_to_one_the_menu_offers() {
        assert_eq!(snap_text_size(100), 100);
        assert_eq!(snap_text_size(130), 125);
        assert_eq!(snap_text_size(140), 150);
        assert_eq!(snap_text_size(0), 75);
        assert_eq!(snap_text_size(255), 150);
        assert_eq!(snap_text_size(175), 150);
        assert_eq!(snap_text_size(115), 110);
    }

    /// #1489: the chosen file replaces the regular families only; the bold ones keep their own
    /// faces, and system-ui stays the computer's own font (the way back from a damaged file).
    #[test]
    fn the_chosen_font_replaces_the_regular_families_only() {
        use super::replaced_by_chosen;
        use egui::FontFamily;
        assert!(replaced_by_chosen(&FontFamily::Proportional));
        assert!(replaced_by_chosen(&FontFamily::Monospace));
        assert!(replaced_by_chosen(&FontFamily::Name("tahoma".into())));
        assert!(!replaced_by_chosen(&FontFamily::Name("tahoma-bold".into())));
        assert!(!replaced_by_chosen(&FontFamily::Name("arial-bold".into())));
        assert!(!replaced_by_chosen(&FontFamily::Name("system-ui".into())));
    }
}

/// #931: a font the system names that egui can't read (fontconfig answered a gzipped PCF bitmap
/// font for Japanese) is passed over for the next one, never given to egui, which stops on it.
#[cfg(test)]
mod font_file_tests {
    use super::{fc_candidates, loadable_font, pick_font, read_font};
    use std::collections::HashMap;

    /// A real TrueType font, and another: egui's own (Ubuntu Light, Hack).
    fn real_ttf(name: &str) -> Vec<u8> {
        egui::FontDefinitions::default().font_data[name]
            .bytes()
            .to_vec()
    }

    /// #2448: a font is mapped from disk, not copied, with the same bytes; the file can't be
    /// written while it is, and one replaced meanwhile (renamed away, a new file in its place)
    /// leaves the mapping on the old bytes.
    #[cfg(windows)]
    #[test]
    fn a_mapped_font_keeps_its_bytes_while_its_file_is_replaced() {
        let ttf = real_ttf("Ubuntu-Light");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.ttf");
        std::fs::write(&path, &ttf).unwrap();
        let map = crate::win32::map_file(&path, u64::MAX).expect("mapped");
        assert!(map.as_ref() == ttf.as_slice());
        assert!(
            crate::win32::map_file(&path, 1000).is_none(),
            "larger than asked"
        );
        let written = std::fs::OpenOptions::new().write(true).open(&path);
        assert!(written.is_err(), "written while mapped");
        std::fs::rename(&path, dir.path().join("old.ttf")).unwrap();
        std::fs::write(&path, b"a new file").unwrap();
        assert!(map.as_ref() == ttf.as_slice());
        let data = egui::FontData::from_blob(std::sync::Arc::new(map), 0);
        assert!(loadable_font(data.bytes(), 0));
        drop(data);
        std::fs::remove_file(dir.path().join("old.ttf")).expect("unmapped, closed");
        let empty = dir.path().join("empty.ttf");
        std::fs::write(&empty, b"").unwrap();
        assert!(crate::win32::map_file(&empty, u64::MAX).is_none());
        assert!(crate::win32::map_file(&dir.path().join("none.ttf"), u64::MAX).is_none());
    }

    /// #2448: the system's fonts come mapped where Windows allows, the same font as read.
    #[cfg(windows)]
    #[test]
    fn system_fonts_are_the_same_mapped() {
        let path = super::font_dir().join("segoeui.ttf");
        let Some(read) = read_font(&path) else {
            eprintln!("no Segoe UI here: nothing to check");
            return;
        };
        let data = super::fonts_folder_font(&path).expect("Segoe UI");
        assert!(data.bytes() == read.as_slice());
        assert_eq!(data.index, super::text_face(&read));
    }

    #[test]
    fn only_fonts_egui_can_read_are_taken() {
        let ttf = real_ttf("Ubuntu-Light");
        assert!(loadable_font(&ttf, 0), "a real TrueType font");
        assert!(loadable_font(&real_ttf("Hack"), 0), "another");

        // The start of 12x13ja.pcf.gz: gzip's magic, read as the sfnt version 0x1F8B0800.
        let mut pcf_gz = vec![0x1f, 0x8b, 0x08, 0x00, 0, 0, 0, 0, 0x02, 0x03];
        pcf_gz.extend((0..4000u32).map(|i| (i * 31 % 251) as u8));
        // An uncompressed PCF ("\x01fcp"), a BDF, a Type 1 (.pfb) font.
        let mut pcf = b"\x01fcp".to_vec();
        pcf.extend([8, 0, 0, 0].iter().chain(&[0u8; 200]));
        let bdf =
            b"STARTFONT 2.1\nFONT -misc-fixed-medium-r-normal--13-120-75-75-c-120-iso10646-1\n";
        let mut pfb = vec![0x80, 0x01, 0x10, 0x00, 0x00, 0x00];
        pfb.extend(b"%!PS-AdobeFont-1.0: Test 001.000\n");
        let random = random_bytes();
        for (what, bytes) in [
            ("a gzipped PCF font", pcf_gz.as_slice()),
            ("a PCF font", &pcf),
            ("a BDF font", bdf),
            ("a Type 1 font", &pfb),
            ("random bytes", &random),
            ("an empty file", &[]),
            ("a TrueType font cut in half", &ttf[..ttf.len() / 2]),
            (
                "a TrueType font cut after its table list",
                &ttf[..ttf.len().min(400)],
            ),
        ] {
            assert!(!loadable_font(bytes, 0), "{what} was taken");
        }
    }

    /// #1489: a font whose tables are whole and whose cmap is right can still have damaged
    /// glyphs (a copy that stopped inside them). Its outlines are checked too, and a font with
    /// nothing that draws is refused.
    #[test]
    fn a_font_whose_glyphs_are_damaged_is_refused() {
        let mut ttf = real_ttf("Hack");
        let font = skrifa::FontRef::new(&ttf).unwrap();
        let glyf = font
            .table_directory
            .table_records()
            .iter()
            .find(|table| table.tag() == skrifa::Tag::new(b"glyf"))
            .expect("Hack has a glyf table");
        let (offset, length) = (glyf.offset() as usize, glyf.length() as usize);
        ttf[offset..offset + length].fill(0xff);
        assert!(!super::chosen_font_ok(&ttf, 0), "damaged glyphs were taken");
    }

    /// #1489: a file larger than any font (a video picked by mistake) is refused from its
    /// metadata alone, never read into memory.
    #[test]
    fn a_chosen_file_too_large_to_be_a_font_is_refused_unread() {
        let path = std::env::temp_dir().join(format!("mdm-font-cap-{}.ttf", std::process::id()));
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(super::MAX_CHOSEN_FONT_BYTES + 1).unwrap();
        drop(file);
        assert!(
            super::read_chosen_font(&path).is_none(),
            "an oversized file was read"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// #1489: only a regular file is read: a directory (or a device, or a pipe) can say it is
    /// empty and then read forever, so it is refused from its metadata.
    #[test]
    fn a_chosen_path_that_is_not_a_regular_file_is_refused() {
        let path = std::env::temp_dir().join(format!("mdm-font-dir-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        assert!(
            super::read_chosen_font(&path).is_none(),
            "a directory was read as a font"
        );
        let _ = std::fs::remove_dir(&path);
    }

    /// fontconfig's answer, best first: its first font egui can read is the one taken. A font
    /// loaded already for another language gives nothing new; a file refused once isn't read again.
    #[test]
    fn the_first_font_egui_can_read_in_fontconfigs_answer_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let pcf = file("12x13ja.pcf.gz", &[0x1f, 0x8b, 0x08, 0x00, 1, 2, 3, 4]);
        let bdf = file("fixed.bdf", b"STARTFONT 2.1\n");
        let ubuntu = file("Ubuntu-Light.ttf", &real_ttf("Ubuntu-Light"));
        let hack = file("Hack-Regular.ttf", &real_ttf("Hack"));
        let gone = dir.path().join("gone.ttf");
        let answer = [&pcf, &bdf, &pcf, &ubuntu, &hack]
            .iter()
            .map(|p| format!("{}\n", p.display()))
            .collect::<String>();

        // As fc-match -s prints it: one file a line (blank lines and repeats ignored).
        let candidates = fc_candidates(&format!("\n{answer}\n"));
        assert_eq!(
            candidates,
            [pcf.clone(), bdf.clone(), ubuntu.clone(), hack.clone()]
        );

        let mut looked = HashMap::new();
        let (picked, bytes) = pick_font(&candidates, &mut looked).expect("a font");
        assert_eq!(picked, ubuntu);
        assert_eq!(bytes, real_ttf("Ubuntu-Light"));
        assert_eq!(looked.get(&pcf), Some(&false));
        assert_eq!(looked.get(&bdf), Some(&false));
        assert!(
            !looked.contains_key(&hack),
            "read no further than the first"
        );

        // Another language whose best answer is the same font: loaded already, nothing new.
        assert!(pick_font(&[pcf.clone(), ubuntu.clone()], &mut looked).is_none());
        // A refused file and a missing one are passed over, and the next font is taken.
        let (picked, _) = pick_font(&[pcf.clone(), gone, hack.clone()], &mut looked).unwrap();
        assert_eq!(picked, hack);
        // Nothing egui can read: nothing.
        assert!(pick_font(std::slice::from_ref(&bdf), &mut HashMap::new()).is_none());
        assert!(read_font(&bdf).is_none());
        assert!(read_font(&ubuntu).is_some());
    }

    /// Random bytes (a fixed xorshift, so the tests are the same every run).
    fn random_bytes() -> Vec<u8> {
        let mut x = 0x9e37_79b9u32;
        (0..8192)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x as u8
            })
            .collect()
    }

    /// The start of a BDF bitmap font: read as an sfnt version, "STAR" (0x53544152), #1412's.
    const BDF: &[u8] = b"STARTFONT 2.1\nFONT -misc-fixed-medium-r-normal--13-120-75-75-c-120-iso10646-1\nSIZE 13 75 75\n";

    /// #1412: fontconfig's answer for the symbols, a BDF font first (as on CachyOS), then an
    /// empty file and random bytes named as fonts: only the TrueType font after them is taken.
    #[test]
    fn a_bdf_an_empty_and_a_random_file_are_passed_over_for_the_truetype_font() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let candidates = [
            file("symbols.bdf", BDF),
            file("empty.ttf", &[]),
            file("random.otf", &random_bytes()),
            file("Ubuntu-Light.ttf", &real_ttf("Ubuntu-Light")),
        ];
        let mut looked = HashMap::new();
        let (picked, bytes) = pick_font(&candidates, &mut looked).expect("a font");
        assert_eq!(picked, candidates[3]);
        assert_eq!(bytes, real_ttf("Ubuntu-Light"));
        for refused in &candidates[..3] {
            assert_eq!(looked.get(refused), Some(&false), "{}", refused.display());
            assert!(read_font(refused).is_none(), "{}", refused.display());
        }
    }

    /// #1412: the fonts egui gets are each one it can read, whatever path added them: a BDF font,
    /// an empty file, random bytes and a TrueType font named at a face it doesn't have are left
    /// out (of the fonts and of the families), the TrueType font stays, and egui lays text out.
    /// Without that last look egui stops on the first of them, as MDM 0.5.2 did as it started.
    #[test]
    fn a_font_egui_cant_read_never_reaches_it() {
        use egui::epaint::text::{Fonts, TextOptions};
        use egui::{FontData, FontFamily, FontId};
        use std::sync::Arc;

        let mut defs = egui::FontDefinitions::default();
        let mut missing_face = FontData::from_owned(real_ttf("Ubuntu-Light"));
        missing_face.index = 3;
        let added = [
            ("symbols-0", FontData::from_owned(BDF.to_vec())),
            ("empty", FontData::from_owned(Vec::new())),
            ("random", FontData::from_owned(random_bytes())),
            ("missing-face", missing_face),
            ("valid", FontData::from_owned(real_ttf("Ubuntu-Light"))),
        ];
        for (name, data) in added {
            defs.font_data.insert(name.into(), Arc::new(data));
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                defs.families
                    .entry(family)
                    .or_default()
                    .insert(0, name.into());
            }
        }

        // What egui does with them as given: it stops (the panic MDM 0.5.2 started with).
        let unchecked = defs.clone();
        let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let mut fonts = Fonts::new(TextOptions::default(), unchecked);
            fonts.has_glyphs(&FontId::proportional(13.0), "a")
        }));
        let why = stopped.expect_err("egui took a font it can't read");
        let why = why
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| why.downcast_ref::<&str>().copied())
            .unwrap_or_default();
        assert!(why.contains("TTF/OTF font file"), "{why}");

        super::only_loadable_fonts(&mut defs);
        for name in ["symbols-0", "empty", "random", "missing-face"] {
            assert!(!defs.font_data.contains_key(name), "{name} reached egui");
            for list in defs.families.values() {
                assert!(!list.iter().any(|n| n == name), "a family names {name}");
            }
        }
        assert!(defs.font_data.contains_key("valid"));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            assert_eq!(
                defs.families[&family].first().map(String::as_str),
                Some("valid")
            );
        }
        // egui's own fonts are all still there.
        for name in egui::FontDefinitions::default().font_data.keys() {
            assert!(defs.font_data.contains_key(name), "{name} was left out");
        }

        let mut fonts = Fonts::new(TextOptions::default(), defs);
        assert!(fonts.has_glyphs(&FontId::proportional(13.0), "Mister Download Manager"));
        assert!(fonts.has_glyphs(&FontId::monospace(13.0), "0123456789"));
    }

    /// A font file's tables (sfnt): tag and bytes, as its table list names them.
    fn sfnt_tables(font: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
        let be32 = |at: usize| u32::from_be_bytes(font[at..at + 4].try_into().unwrap()) as usize;
        let count = u16::from_be_bytes([font[4], font[5]]) as usize;
        (0..count)
            .map(|i| {
                let record = 12 + 16 * i;
                let (at, len) = (be32(record + 8), be32(record + 12));
                (
                    font[record..record + 4].try_into().unwrap(),
                    font[at..at + len].to_vec(),
                )
            })
            .collect()
    }

    /// A font collection (.ttc) of `faces`, in order, laid out as font tools write one: the
    /// header, each face's table list, then the tables.
    fn collection(faces: &[Vec<u8>]) -> Vec<u8> {
        let faces: Vec<_> = faces.iter().map(|f| (&f[..4], sfnt_tables(f))).collect();
        let header = 12 + 4 * faces.len();
        let lists: usize = faces.iter().map(|(_, t)| 12 + 16 * t.len()).sum();
        let mut out = b"ttcf".to_vec();
        out.extend(0x0001_0000u32.to_be_bytes());
        out.extend((faces.len() as u32).to_be_bytes());
        let mut list_at = header;
        for (_, tables) in &faces {
            out.extend((list_at as u32).to_be_bytes());
            list_at += 12 + 16 * tables.len();
        }
        let mut data = Vec::new();
        for (version, tables) in &faces {
            out.extend(*version);
            out.extend((tables.len() as u16).to_be_bytes());
            out.extend([0u8; 6]);
            for (tag, bytes) in tables {
                out.extend(tag);
                out.extend(0u32.to_be_bytes());
                out.extend(((header + lists + data.len()) as u32).to_be_bytes());
                out.extend((bytes.len() as u32).to_be_bytes());
                data.extend(bytes);
                data.resize(data.len().next_multiple_of(4), 0);
            }
        }
        assert_eq!(out.len(), header + lists);
        out.extend(data);
        out
    }

    #[cfg(feature = "android-core")]
    mod android {
        use super::{collection, real_ttf};
        use crate::theme::{android_font_data, android_script_fonts};

        #[test]
        fn script_fonts_keep_regional_faces_from_one_collection() {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("NotoSansCJK.ttc");
            let hack = real_ttf("Hack");
            std::fs::write(
                &path,
                collection(&[hack.clone(), real_ttf("Ubuntu-Light"), hack]),
            )
            .unwrap();
            let families = crate::android::parse_fonts_xml(
                r#"<familyset>
                <family lang="ja"><font>NotoSansCJK.ttc</font></family>
                <family lang="ko"><font index="1">NotoSansCJK.ttc</font></family>
                <family lang="zh-Hans"><font index="2">NotoSansCJK.ttc</font></family>
            </familyset>"#,
                dir.path(),
            );

            let selected = android_script_fonts(&families, "zh-hans", false);
            assert_eq!(selected.len(), 1);
            assert_eq!(selected[0].1.index, 2);

            let all = android_script_fonts(&families, "zh-hans", true);
            let indices: Vec<_> = all.iter().map(|(_, data)| data.index).collect();
            assert_eq!(indices, [2, 0, 1]);
            assert!(
                all.iter()
                    .all(|(_, data)| std::ptr::eq(data.bytes(), selected[0].1.bytes()))
            );
            assert!(android_font_data(&path, 3).is_none());
        }
    }

    /// `font` made into another face of its family: its weight (OS/2 usWeightClass), italic or
    /// upright (fsSelection), and, given one, the subfamily its name table says.
    fn face(font: &[u8], weight: u16, italic: bool, subfamily: Option<&str>) -> Vec<u8> {
        let mut font = font.to_vec();
        let be16 = |f: &[u8], at: usize| u16::from_be_bytes([f[at], f[at + 1]]) as usize;
        let table = |f: &[u8], tag: &[u8; 4]| {
            (0..be16(f, 4))
                .map(|i| 12 + 16 * i)
                .find(|&r| &f[r..r + 4] == tag)
                .map(|r| u32::from_be_bytes(f[r + 8..r + 12].try_into().unwrap()) as usize)
                .expect("the table")
        };
        let os2 = table(&font, b"OS/2");
        font[os2 + 4..os2 + 6].copy_from_slice(&weight.to_be_bytes());
        // fsSelection: italic (bit 0), oblique (bit 9), regular (bit 6).
        let mut selection = be16(&font, os2 + 62) as u16 & !0x0241;
        selection |= if italic { 0x0001 } else { 0x0040 };
        font[os2 + 62..os2 + 64].copy_from_slice(&selection.to_be_bytes());
        if let Some(subfamily) = subfamily {
            let name = table(&font, b"name");
            let strings = name + be16(&font, name + 4);
            for i in 0..be16(&font, name + 2) {
                let record = name + 6 + 12 * i;
                if ![2, 17].contains(&be16(&font, record + 6)) {
                    continue;
                }
                let text: Vec<u8> = if be16(&font, record) == 1 {
                    subfamily.bytes().collect()
                } else {
                    subfamily
                        .encode_utf16()
                        .flat_map(u16::to_be_bytes)
                        .collect()
                };
                assert!(text.len() <= be16(&font, record + 8), "fits in place");
                let at = strings + be16(&font, record + 10);
                font[at..at + text.len()].copy_from_slice(&text);
                font[record + 8..record + 10].copy_from_slice(&(text.len() as u16).to_be_bytes());
            }
        }
        font
    }

    /// #1483: a collection whose first face isn't its regular one (macOS's Songti.ttc starts with
    /// Songti SC Black) is drawn with its face closest to Regular: upright, normal weight, not
    /// named as a display face. A first face that reads as regular text (Yu Gothic Medium,
    /// Hiragino W3) stays, and a collection with no such face keeps its first.
    #[test]
    fn a_collection_is_drawn_with_its_regular_face() {
        use super::{font_data, font_face_index, text_face};
        let hack = real_ttf("Hack");
        let ubuntu = real_ttf("Ubuntu-Light");
        let w = |weight| face(&hack, weight, false, None);

        // As Songti.ttc: Black, Bold, Light, Regular (twice: SC and TC).
        let songti = collection(&[
            w(900),
            w(700),
            face(&ubuntu, 300, false, None),
            w(400),
            w(400),
        ]);
        assert_eq!(text_face(&songti), 3);
        // Italic, and a face whose name says Bold though its weight says 400, are passed over.
        let named = collection(&[
            w(900),
            face(&hack, 400, true, None),
            face(&hack, 400, false, Some("Bold")),
            face(&hack, 400, false, Some("Black")),
            w(400),
        ]);
        assert_eq!(text_face(&named), 4);
        // The closest to Regular; of two as close (Light 300, Medium 500), the first.
        assert_eq!(text_face(&collection(&[w(900), w(300), w(400)])), 2);
        assert_eq!(text_face(&collection(&[w(900), w(300), w(500)])), 1);
        // As YuGothM.ttc (Yu Gothic Medium, then Yu Gothic UI Regular) and Hiragino's W3, W6.
        assert_eq!(text_face(&collection(&[w(500), w(400)])), 0);
        assert_eq!(text_face(&collection(&[w(300), w(600)])), 0);
        // Bold faces only (msyhbd.ttc): the first.
        assert_eq!(text_face(&collection(&[w(700), w(900)])), 0);
        // One font, not a collection, and anything else: face 0.
        assert_eq!(text_face(&w(900)), 0);
        assert_eq!(text_face(&hack), 0);
        assert_eq!(text_face(BDF), 0);
        assert_eq!(text_face(&[]), 0);

        // Read from its file: the face egui is given, the face DirectWrite is told, and egui draws
        // with it.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Songti.ttc");
        std::fs::write(&path, &songti).unwrap();
        let bytes = read_font(&path).expect("a collection egui can read");
        assert_eq!(font_face_index(&path), 3);
        let data = font_data(bytes);
        assert_eq!(data.index, 3);
        let mut defs = egui::FontDefinitions::default();
        defs.font_data
            .insert("songti".into(), std::sync::Arc::new(data));
        defs.families
            .get_mut(&egui::FontFamily::Proportional)
            .unwrap()
            .insert(0, "songti".into());
        super::only_loadable_fonts(&mut defs);
        assert!(defs.font_data.contains_key("songti"));
        let mut fonts = egui::epaint::text::Fonts::new(Default::default(), defs);
        assert!(fonts.has_glyphs(&egui::FontId::proportional(13.0), "Regular"));
    }

    /// The system's collections MDM names on Windows keep the face they had: each one's first
    /// face is its regular one already (Yu Gothic Medium is YuGothM.ttc's), or the file has no
    /// regular face (the Bold and Light ones). The faces are printed: the PR's proof (#1483).
    #[cfg(windows)]
    #[test]
    fn windows_collections_keep_their_first_face() {
        let dir = super::font_dir();
        for file in [
            "msyh.ttc",
            "msjh.ttc",
            "YuGothM.ttc",
            "meiryo.ttc",
            "msgothic.ttc",
            "Nirmala.ttc",
            "simsun.ttc",
            "YuGothR.ttc",
            "YuGothB.ttc",
            "msyhbd.ttc",
            "msyhl.ttc",
        ] {
            let Some(bytes) = read_font(&dir.join(file)) else {
                continue;
            };
            let face = super::text_face(&bytes);
            println!("{file}: face {face}");
            assert_eq!(face, 0, "{file}");
        }
    }
}

/// Every mark a window draws (punctuation, arrows, ✔, quotation marks…: what isn't a letter or a
/// digit) has a glyph in every language's font chain, so none comes out as an empty box (#185:
/// "✔ Connected" in the browser offer window; "→" on Linux).
#[cfg(test)]
mod glyph_tests {

    /// The signs of a Mac's keys (`chrome::mac_keys`) are in its symbol fonts.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_macs_key_symbols_have_a_font() {
        let fonts = super::symbol_fonts();
        for c in "⌘⇧⌥⌃⌫↩⎋⇥↑↓←→⇞⇟↖↘".chars() {
            let c = c.to_string();
            assert!(
                fonts.iter().any(|f| super::covers(f.bytes(), f.index, &c)),
                "{c} is in none of {:?}",
                super::SYMBOL_FONTS
            );
        }
    }

    /// A fonts folder holding only these files of Windows' own (copied from C:\Windows\Fonts),
    /// or None where one of them isn't installed.
    #[cfg(windows)]
    fn fonts_folder_with(files: &[&str]) -> Option<tempfile::TempDir> {
        let dir = tempfile::tempdir().unwrap();
        for file in files {
            let from = super::font_dir().join(file);
            if !from.is_file() {
                eprintln!("{} isn't installed here: not checked", from.display());
                return None;
            }
            std::fs::copy(&from, dir.path().join(file)).unwrap();
        }
        Some(dir)
    }

    /// #1605: a Windows whose Chinese fonts are SimSun alone (no Microsoft YaHei: Windows 7 has
    /// it as msyh.ttf, a stripped copy has none), beside MS Gothic. A Simplified Chinese
    /// interface draws its words with SimSun, the characters Chinese shares with Japanese (下)
    /// too: before, MS Gothic was the one font found for Han characters, which lacks the
    /// Simplified-only ones (载, 链, 浏, 览), and they were boxes where the system's own fallback
    /// had nothing better (Windows 7 has none). The system's fallback isn't asked here.
    #[cfg(windows)]
    #[test]
    fn simplified_chinese_without_yahei_is_drawn_with_simsun() {
        use egui::epaint::text::{Fonts, TextOptions};
        use egui::{FontFamily, FontId};
        let Some(dir) = fonts_folder_with(&["msgothic.ttc", "simsun.ttc"]) else {
            return;
        };
        let words = "\u{4E0B}\u{8F7D}\u{94FE}\u{63A5}\u{6D4F}\u{89C8}\u{5668}"; // 下载链接浏览器
        let provider = super::ScriptFallback {
            dir: Some(dir.path().to_owned()),
            code: Some("zh-hans".into()),
            reading: super::Reading::Here,
        };
        let mut fonts = Fonts::new(TextOptions::default(), egui::FontDefinitions::default())
            .with_font_providers(vec![std::sync::Arc::new(provider)]);
        let id = FontId::new(13.0, FontFamily::Proportional);
        assert!(fonts.has_glyphs(&id, "\u{4E0B}"), "下");
        let found = |fonts: &Fonts| -> Vec<String> {
            fonts
                .discovered_fonts()
                .iter()
                .map(|f| f.name.clone())
                .collect()
        };
        assert_eq!(found(&fonts), ["fallback:simsun.ttc"], "下 from SimSun");
        assert!(fonts.has_glyphs(&id, words), "{words}");
        assert!(fonts.has_glyphs(&id, super::SIMPLIFIED_ONLY));
        assert_eq!(
            found(&fonts),
            ["fallback:simsun.ttc"],
            "all of it from SimSun"
        );
        // Loaded up front for the interface too: SimSun, which has the Simplified-only ones.
        let up_front = super::script_fonts_in(dir.path(), "zh-hans", false);
        let keys: Vec<&str> = up_front.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["han-sc"]);
        let data = &up_front[0].1;
        assert!(super::covers(data.bytes(), data.index, words));
        // Traditional Chinese has no font of its own here: none is loaded for it up front (MS
        // Gothic lacks its own characters), and its words come on demand from SimSun.
        assert!(super::script_fonts_in(dir.path(), "zh-hant", false).is_empty());
        // MS Gothic alone: still nothing Japanese passes for Chinese up front.
        let japanese_only = fonts_folder_with(&["msgothic.ttc"]).unwrap();
        assert!(super::script_fonts_in(japanese_only.path(), "zh-hans", false).is_empty());
    }

    /// #2660: Windows 7 has a font of its own for each of these scripts, and no Nirmala UI,
    /// Leelawadee UI or Gadugi, nor Georgian in Segoe UI, nor a system fallback to
    /// find them: each one's file is on its script's list, after the later Windows' font.
    #[cfg(windows)]
    #[test]
    fn windows_7s_script_fonts_are_listed() {
        for (c, file) in [
            ('\u{0915}', "mangal.ttf"),  // Devanagari (Hindi, Marathi, Nepali)
            ('\u{0995}', "vrinda.ttf"),  // Bengali, Assamese
            ('\u{0A15}', "raavi.ttf"),   // Gurmukhi (Punjabi)
            ('\u{0A97}', "shruti.ttf"),  // Gujarati
            ('\u{0B15}', "kalinga.ttf"), // Odia
            ('\u{0B95}', "latha.ttf"),   // Tamil
            ('\u{0C15}', "gautami.ttf"), // Telugu
            ('\u{0C95}', "tunga.ttf"),   // Kannada
            ('\u{0D15}', "kartika.ttf"), // Malayalam
            ('\u{0D9A}', "iskpota.ttf"), // Sinhala
            ('\u{0E81}', "LaoUI.ttf"),   // Lao
            ('\u{1780}', "KhmerUI.ttf"), // Khmer
            ('\u{10E5}', "sylfaen.ttf"), // Georgian
            ('\u{0540}', "sylfaen.ttf"), // Armenian
            ('\u{1200}', "nyala.ttf"),   // Ethiopic (Amharic)
            ('\u{13A0}', "plantc.ttf"),  // Cherokee
        ] {
            let entry = super::fallback_entry(super::FALLBACK_FONTS, c)
                .unwrap_or_else(|| panic!("U+{:04X} has no list", c as u32));
            let files = super::fallback_files(entry, "en");
            assert!(files.contains(&file), "U+{:04X}: {files:?}", c as u32);
        }
    }

    /// #2660: the Georgian language's own name, drawn with Sylfaen where it is the one font
    /// that has Georgian (Windows 7's fonts folder; here a copy of this Windows' Sylfaen alone).
    /// Before, it was boxes there. The system's fallback isn't asked here.
    #[cfg(windows)]
    #[test]
    fn georgian_is_drawn_with_sylfaen_where_segoe_ui_lacks_it() {
        use egui::epaint::text::{Fonts, TextOptions};
        use egui::{FontFamily, FontId};
        let Some(dir) = fonts_folder_with(&["sylfaen.ttf"]) else {
            return;
        };
        let provider = super::ScriptFallback {
            dir: Some(dir.path().to_owned()),
            code: Some("fr".into()),
            reading: super::Reading::Here,
        };
        let mut fonts = Fonts::new(TextOptions::default(), egui::FontDefinitions::default())
            .with_font_providers(vec![std::sync::Arc::new(provider)]);
        let id = FontId::new(13.0, FontFamily::Proportional);
        let georgian = "\u{10E5}\u{10D0}\u{10E0}\u{10D7}\u{10E3}\u{10DA}\u{10D8}"; // ქართული
        let armenian = "\u{0540}\u{0561}\u{0575}\u{0565}\u{0580}\u{0565}\u{0576}"; // Հայերեն
        assert!(fonts.has_glyphs(&id, georgian), "{georgian}");
        assert!(fonts.has_glyphs(&id, armenian), "{armenian}");
        let found: Vec<String> = fonts
            .discovered_fonts()
            .iter()
            .map(|f| f.name.clone())
            .collect();
        assert_eq!(found, ["fallback:sylfaen.ttf"]);
    }

    /// #1605: for a Simplified Chinese interface, no Traditional Chinese or Japanese font comes
    /// before a Simplified one, wherever a Han character's font is looked for (on demand, and
    /// DirectWrite's classic text); a Traditional interface starts with its own, a Japanese one
    /// with its own, a Korean one with Malgun Gothic (which has Hanja).
    #[cfg(windows)]
    #[test]
    fn a_chinese_interface_tries_its_own_chinese_fonts_first() {
        let han = [
            '\u{4E0B}',  // 下, Chinese and Japanese alike
            '\u{8F7D}',  // 载, Simplified only
            '\u{3001}',  // 、 CJK punctuation
            '\u{3400}',  // extension A
            '\u{FF01}',  // fullwidth !
            '\u{20000}', // extension B
        ];
        for (code, own, first) in [
            ("zh-hans", super::HAN_SC, "msyh.ttc"),
            ("zh-hant", super::HAN_TC, "msjh.ttc"),
            ("ja", super::JAPANESE, "YuGothM.ttc"),
            ("ko", super::HANGUL, "malgun.ttf"),
        ] {
            for c in han {
                let entry = super::fallback_entry(super::FALLBACK_FONTS, c).unwrap();
                let lists = [
                    super::fallback_files(entry, code),
                    super::cjk_font_files_for(c, code),
                ];
                for files in lists {
                    assert_eq!(files[0], first, "{code} U+{:04X}: {files:?}", c as u32);
                    let others = files.iter().position(|f| !own.contains(f)).unwrap();
                    assert!(
                        files[others..].iter().all(|f| !own.contains(f)),
                        "{code} U+{:04X}: {files:?}",
                        c as u32
                    );
                    assert_eq!(others, own.len(), "{code}: {files:?}");
                }
            }
        }
        // Simplified Chinese, and every language that isn't Chinese, Japanese or Korean: every
        // Simplified file, then the Traditional ones, then the Japanese ones.
        for code in ["zh-hans", "en", "de", "ar"] {
            let files = super::han_files(code);
            let rank = |f: &&str| {
                if super::HAN_SC.contains(f) {
                    0
                } else if super::HAN_TC.contains(f) {
                    1
                } else {
                    2
                }
            };
            assert!(files.is_sorted_by_key(rank), "{code}: {files:?}");
            assert_eq!(files.len(), 11, "{code}: {files:?}");
        }
    }

    /// #405: a script the interface language doesn't use: Bangla in a file name, Japanese in a
    /// playlist, under an English interface. Before: nothing loaded it, so boxes.
    #[cfg(windows)]
    #[test]
    fn text_in_other_scripts_gets_its_font_on_demand() {
        use egui::epaint::text::{Fonts, TextOptions};
        use egui::{FontFamily, FontId};
        let mut fonts = Fonts::new(TextOptions::default(), egui::FontDefinitions::default())
            .with_font_providers(super::on_demand_fonts(super::Reading::Here));
        let id = FontId::new(13.0, FontFamily::Proportional);
        for text in [
            "\u{09AC}\u{09BE}\u{0982}\u{09B2}\u{09BE}", // Bangla
            "\u{65E5}\u{672C}\u{8A9E}\u{306E}\u{30BF}\u{30A4}\u{30C8}\u{30EB}", // Japanese
            "\u{D55C}\u{AD6D}\u{C5B4}",                 // Korean
            "\u{0E44}\u{0E17}\u{0E22}",                 // Thai
            "\u{4E2D}\u{6587}",                         // Chinese
        ] {
            assert!(fonts.has_glyphs(&id, text), "no font for {text}");
        }
    }

    /// #1125: file names in the scripts the report and the lists name, under an English
    /// interface, and in scripts MDM's lists don't name, which only the system's own fallback
    /// finds: before, those stayed boxes. egui's fonts alone have none of them (no Segoe UI here,
    /// so even Arabic and Hebrew must come from a fallback).
    /// (Linux asks fontconfig, whose answer depends on the fonts a distribution installs.)
    #[cfg(any(windows, target_os = "macos"))]
    const NAMES: [(&str, &str); 10] = [
        (
            "Arabic",
            "\u{062A}\u{0642}\u{0631}\u{064A}\u{0631} \u{0627}\u{0644}\u{0645}\u{0628}\u{064A}\u{0639}\u{0627}\u{062A}",
        ),
        (
            "Hebrew",
            "\u{05E1}\u{05D9}\u{05DB}\u{05D5}\u{05DD} \u{05D4}\u{05E4}\u{05D2}\u{05D9}\u{05E9}\u{05D4}",
        ),
        ("Chinese", "\u{5E74}\u{5EA6}\u{62A5}\u{544A}"),
        (
            "Hindi",
            "\u{0939}\u{093F}\u{0902}\u{0926}\u{0940} \u{0917}\u{093E}\u{0928}\u{0947}",
        ),
        ("Thaana", "\u{078B}\u{07A8}\u{0788}\u{07AC}\u{0780}\u{07A8}"),
        (
            "Mongolian",
            "\u{182E}\u{1823}\u{1829}\u{182D}\u{1823}\u{182F}",
        ),
        ("N'Ko", "\u{07D2}\u{07DE}\u{07CF}"),
        (
            "Tifinagh",
            "\u{2D5C}\u{2D49}\u{2D3C}\u{2D49}\u{2D4F}\u{2D30}\u{2D56}",
        ),
        (
            "Canadian syllabics",
            "\u{14C0}\u{1426}\u{1403}\u{152D}\u{140D}\u{140F}\u{1423}",
        ),
        ("Yi", "\u{A188}\u{A320}\u{A071}\u{A0B7}"),
    ];

    #[cfg(windows)]
    #[test]
    fn every_script_the_system_has_a_font_for_shows_its_letters() {
        use egui::epaint::text::{Fonts, TextOptions};
        use egui::{FontFamily, FontId};
        let mut fonts = Fonts::new(TextOptions::default(), egui::FontDefinitions::default())
            .with_font_providers(super::on_demand_fonts(super::Reading::Here));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let id = FontId::new(13.0, family);
            for (script, text) in NAMES {
                assert!(fonts.has_glyphs(&id, text), "no font for {script}: {text}");
            }
        }
    }

    /// The fallback's choice (#1125): MDM's lists first (Nirmala UI for Hindi, the face the
    /// classic text and the interface languages that use the script have), the system only for
    /// what the lists don't name (Thaana), and the system's font never replaces a list's.
    #[cfg(windows)]
    #[test]
    fn the_lists_choose_first_and_the_system_after() {
        use egui::epaint::text::{Fonts, TextOptions};
        use egui::{FontFamily, FontId};
        let mut fonts = Fonts::new(TextOptions::default(), egui::FontDefinitions::default())
            .with_font_providers(super::on_demand_fonts(super::Reading::Here));
        let id = FontId::new(13.0, FontFamily::Proportional);
        let found = |fonts: &Fonts| -> Vec<String> {
            fonts
                .discovered_fonts()
                .iter()
                .map(|f| f.name.clone())
                .collect()
        };
        assert!(fonts.has_glyphs(&id, NAMES[3].1), "Hindi");
        // Named by its file (Nirmala UI, a collection since Windows 10 1709).
        let names = found(&fonts);
        assert!(
            names.len() == 1 && names[0].starts_with("fallback:Nirmala."),
            "{names:?}"
        );
        assert!(fonts.has_glyphs(&id, NAMES[4].1), "Thaana");
        let names = found(&fonts);
        assert_eq!(names.len(), 2, "{names:?}");
        assert!(names[1].starts_with("system:"), "{names:?}");
        // Hindi again, and Bangla (the same list's font): nothing new is looked for.
        assert!(fonts.has_glyphs(&id, "\u{0915}\u{09AC}"));
        assert_eq!(found(&fonts).len(), 2);
    }

    /// #2240: emoji in a name (a video's title) are drawn with the system's colour emoji font,
    /// one for them all, never boxes: Segoe UI Emoji on Windows, Apple Color Emoji on macOS,
    /// fontconfig's colour font on Linux (where one is installed). egui's own fonts have none.
    #[test]
    fn emoji_are_drawn_with_the_systems_colour_emoji_font() {
        use egui::epaint::text::{Fonts, TextOptions};
        use egui::{FontFamily, FontId};
        #[cfg(not(any(windows, target_os = "macos")))]
        if super::colour_emoji_file().is_none() {
            eprintln!("no colour emoji font on this system: nothing to check");
            return;
        }
        let mut fonts = Fonts::new(TextOptions::default(), egui::FontDefinitions::default())
            .with_font_providers(super::on_demand_fonts(super::Reading::Here));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let id = FontId::new(13.0, family);
            // A face, a note, fire, a rocket, a thumb with its skin tone.
            let text = "\u{1F600}\u{1F3B5}\u{1F525}\u{1F680}\u{1F44D}\u{1F3FD}";
            assert!(fonts.has_glyphs(&id, text), "no font for {text}");
        }
        // Each family found it (the same font).
        let found = fonts.discovered_fonts();
        let names: Vec<&str> = found.iter().map(|f| f.name.as_str()).collect();
        assert!(names.iter().all(|n| *n == names[0]), "{names:?}");
        let font = &found[0];
        assert!(
            super::colour_font(font.data.bytes(), font.data.index),
            "not a colour font: {names:?}"
        );
        #[cfg(windows)]
        assert_eq!(font.name, "emoji:seguiemj.ttf");
        #[cfg(target_os = "macos")]
        assert!(font.name.contains("Apple Color Emoji"), "{names:?}");
    }

    /// The emoji font answers emoji only: a mark in its text form (MDM's own check mark, an
    /// arrow) is left to the other fonts, which draw it in the text's colour; the same mark
    /// asked for as an emoji (U+FE0F) is one.
    #[test]
    fn the_emoji_font_answers_emoji_only() {
        use egui::FontProvider as _;
        let emoji = super::EmojiFallback::default();
        for mark in ["\u{2714}", "\u{21A9}", "\u{2192}", "a", "\u{0915}"] {
            let request = egui::FallbackRequest {
                cluster: mark,
                family: &egui::FontFamily::Proportional,
            };
            assert!(emoji.font_for(&request).is_none(), "{mark}");
        }
        assert!(egui::epaint::text::has_emoji_presentation(
            "\u{2714}\u{FE0F}"
        ));
    }

    /// macOS (#1125): what Arial Unicode, the list's font for its blocks, lacks comes from the
    /// system's cascade (Myanmar), as does a script no list names (Mongolian, Yi). Sinhala has a
    /// font for every letter too: from the list ([`sinhala_names_get_a_font_on_macos`]).
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_finds_what_arial_unicode_lacks() {
        use egui::epaint::text::{Fonts, TextOptions};
        use egui::{FontFamily, FontId};
        let mut fonts = Fonts::new(TextOptions::default(), egui::FontDefinitions::default())
            .with_font_providers(super::on_demand_fonts(super::Reading::Here));
        let id = FontId::new(13.0, FontFamily::Proportional);
        for (script, text) in [
            (
                "Myanmar",
                "\u{1019}\u{103C}\u{1014}\u{103A}\u{1019}\u{102C}",
            ),
            ("Sinhala", "\u{0DC3}\u{0DD2}\u{0D82}\u{0DC4}\u{0DBD}"),
            NAMES[0],
            NAMES[1],
            NAMES[2],
            NAMES[3],
        ] {
            // Which fonts were found says where a failure comes from: the list's
            // (`fallback:…`) or the system's (`system:<family>…`).
            assert!(
                fonts.has_glyphs(&id, text),
                "no font for {script}: {text}; found {:?}",
                font_names(&fonts)
            );
        }
    }

    /// The fonts found on demand so far, by name, in the order they were found.
    #[cfg(target_os = "macos")]
    fn font_names(fonts: &egui::epaint::text::Fonts) -> Vec<String> {
        fonts
            .discovered_fonts()
            .iter()
            .map(|f| f.name.clone())
            .collect()
    }

    /// Names in the Arabic script (a Persian file name, #533), Hebrew and Armenian, under an
    /// English interface on macOS: its system font has none of them, so the fallback must name a
    /// font for every letter. Before, macOS's list started at Devanagari, and they were boxes.
    /// Checked on every system (the table is data); the font itself in the macOS test below.
    const OTHER_SCRIPTS: [&str; 5] = [
        "\u{0641}\u{0627}\u{06CC}\u{0644} \u{067E}\u{0698}\u{0648}\u{0647}\u{0634}\u{06CC} \u{06F1}\u{06F4}\u{06F0}\u{06F3}", // Persian, with Persian digits
        "\u{06AF}\u{0632}\u{0627}\u{0631}\u{0634} \u{0686}\u{06A9}", // Persian
        "\u{0645}\u{0644}\u{0641}",                                  // Arabic
        "\u{05E7}\u{05D5}\u{05D1}\u{05E5}",                          // Hebrew
        "\u{0586}\u{0561}\u{0575}\u{056C}",                          // Armenian
    ];

    #[test]
    fn macos_names_a_font_for_the_arabic_script() {
        for text in OTHER_SCRIPTS {
            for c in text.chars().filter(|c| !c.is_whitespace()) {
                let font = super::fallback_entry(super::MACOS_FALLBACK_FONTS, c)
                    .unwrap_or_else(|| panic!("no macOS font for U+{:04X} in {text}", c as u32));
                // The file macOS ships (/System/Library/Fonts/Supplemental), which an Arabic or
                // Persian interface already loads.
                assert!(
                    font.files.contains(&"Supplemental/Arial Unicode.ttf"),
                    "U+{:04X}: {:?}",
                    c as u32,
                    font.files
                );
            }
        }
    }

    /// A Sinhala file name on macOS: the list names macOS's Sinhala font for every letter of the
    /// block, before Arial Unicode (which has none of them). Left to the system's cascade, they
    /// were boxes on a Mac with a downloaded font that has U+0D81 (`MACOS_FALLBACK_FONTS` says
    /// why). Checked on every system (the table is data); the font itself in the macOS test below.
    const SINHALA: &str = "\u{0DC3}\u{0DD2}\u{0D82}\u{0DC4}\u{0DBD}";

    #[test]
    fn macos_names_its_sinhala_font() {
        for c in ('\u{0D80}'..='\u{0DFF}').chain(SINHALA.chars()) {
            let font = super::fallback_entry(super::MACOS_FALLBACK_FONTS, c)
                .unwrap_or_else(|| panic!("no macOS font for U+{:04X}", c as u32));
            assert_eq!(font.key, "sinhala", "U+{:04X}", c as u32);
        }
        // Its neighbours keep theirs: Malayalam before it, Thai after.
        for c in ['\u{0D7F}', '\u{0E01}'] {
            let key = super::fallback_entry(super::MACOS_FALLBACK_FONTS, c).map(|f| f.key);
            assert_ne!(key, Some("sinhala"), "U+{:04X}", c as u32);
        }
    }

    /// Drawn with the list's font alone, the system's cascade not asked.
    #[cfg(target_os = "macos")]
    #[test]
    fn sinhala_names_get_a_font_on_macos() {
        use egui::epaint::text::{Fonts, TextOptions};
        use egui::{FontFamily, FontId};
        let mut fonts = Fonts::new(TextOptions::default(), egui::FontDefinitions::default())
            .with_font_providers(vec![std::sync::Arc::new(super::ScriptFallback::default())]);
        let id = FontId::new(13.0, FontFamily::Proportional);
        assert!(
            fonts.has_glyphs(&id, SINHALA),
            "no font for {SINHALA}; found {:?}",
            font_names(&fonts)
        );
        let names = font_names(&fonts);
        assert!(
            names.len() == 1 && names[0].starts_with("fallback:Supplemental/Sinhala"),
            "{names:?}"
        );
    }

    /// The same names drawn with macOS's own fonts: the fallback finds a file that is there and
    /// has the letters.
    #[cfg(target_os = "macos")]
    #[test]
    fn persian_names_get_a_font_on_macos() {
        use egui::epaint::text::{Fonts, TextOptions};
        use egui::{FontFamily, FontId};
        let mut fonts = Fonts::new(TextOptions::default(), egui::FontDefinitions::default())
            .with_font_providers(vec![std::sync::Arc::new(super::ScriptFallback::default())]);
        let id = FontId::new(13.0, FontFamily::Proportional);
        for text in OTHER_SCRIPTS {
            assert!(fonts.has_glyphs(&id, text), "no font for {text}");
        }
    }
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::Path;
    use unicode_segmentation::UnicodeSegmentation;

    const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

    /// Drawn as nothing on purpose: bidi controls and isolates, joiners, the soft hyphen, the
    /// BOM (craft-i18n's isolates around data, the translations' own marks).
    fn invisible(c: char) -> bool {
        matches!(c, '\u{00ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{fe00}'..='\u{fe0f}')
    }

    /// The marks in `text`: each grapheme's first character that is neither a letter, a digit,
    /// a space nor invisible (a grapheme's other characters are its accents and joiners).
    fn marks(text: &str, out: &mut BTreeSet<char>) {
        for g in text.graphemes(true) {
            if let Some(c) = g.chars().next()
                && !c.is_alphanumeric()
                && !c.is_whitespace()
                && !c.is_control()
                && !invisible(c)
            {
                out.insert(c);
            }
        }
    }

    /// A catalog's texts: the translations (and the English sources, which a missing row shows).
    fn catalog(code: &str) -> String {
        let file = Path::new(ROOT).join("i18n").join(format!("{code}.tsv"));
        let text = std::fs::read_to_string(&file).unwrap();
        text.lines()
            .filter(|l| !l.starts_with('#') && !l.starts_with('@'))
            .flat_map(|l| l.split('\t').skip(1))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The marks the code draws itself, beside the catalogs' ("\u{2714} {}", "→"): every
    /// string literal in the app's sources, escapes read.
    fn literals() -> BTreeSet<char> {
        let mut out = BTreeSet::new();
        let dir = Path::new(ROOT).join("crates/app/src");
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            // The tests' own data (other scripts, emoji in file names) is not drawn.
            let src = src.split("#[cfg(test)]").next().unwrap_or_default();
            for lit in src.split('"').skip(1).step_by(2) {
                let mut s = String::new();
                let mut rest = lit;
                while let Some(at) = rest.find("\\u{") {
                    s.push_str(&rest[..at]);
                    let end = rest[at..].find('}').map_or(rest.len(), |e| at + e);
                    if let Some(c) = u32::from_str_radix(&rest[at + 3..end], 16)
                        .ok()
                        .and_then(char::from_u32)
                    {
                        s.push(c);
                    }
                    rest = &rest[(end + 1).min(rest.len())..];
                }
                s.push_str(rest);
                // Only what isn't plain ASCII: every font has that.
                let mut found = BTreeSet::new();
                marks(&s, &mut found);
                out.extend(found.into_iter().filter(|c| !c.is_ascii()));
            }
        }
        out
    }

    fn languages() -> Vec<String> {
        let file = Path::new(ROOT).join("i18n/languages.tsv");
        std::fs::read_to_string(file)
            .unwrap()
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .filter_map(|l| l.split('\t').next().map(str::to_owned))
            .collect()
    }

    #[test]
    fn every_language_draws_its_marks() {
        let code_marks = literals();
        let families = [
            egui::FontFamily::Name("tahoma".into()),
            egui::FontFamily::Name("tahoma-bold".into()),
            egui::FontFamily::Proportional,
        ];
        let mut missing: BTreeMap<String, BTreeSet<char>> = BTreeMap::new();
        let mut skipped = Vec::new();
        for code in languages() {
            let text = catalog(&code);
            let mut needed = code_marks.clone();
            marks(&text, &mut needed);
            let ctx = egui::Context::default();
            ctx.set_fonts(super::font_definitions(&code, false));
            super::text_styles(&ctx);
            let mut out = ctx.run_ui(Default::default(), |_| {});
            out.textures_delta.clear();
            // A computer without the language's script font draws none of it (a CI image without
            // CJK fonts): nothing to check there.
            let letters: Vec<char> = text
                .chars()
                .filter(|c| c.is_alphabetic() && !c.is_ascii())
                .take(200)
                .collect();
            let has_script = ctx.fonts_mut(|f| {
                let id = egui::FontId::new(11.0, families[0].clone());
                letters.is_empty()
                    || letters.iter().filter(|c| f.has_glyph(&id, **c)).count() * 10
                        >= letters.len() * 9
            });
            // A Chinese interface whose own script has a file here must draw its own characters
            // (#1605: Simplified Chinese drawn as boxes, with a Japanese font standing in): not
            // skipped, and the characters only its script writes so are checked too.
            #[cfg(windows)]
            let own = match code.as_str() {
                "zh-hans" => Some((super::HAN_SC, super::SIMPLIFIED_ONLY)),
                "zh-hant" => Some((super::HAN_TC, super::TRADITIONAL_ONLY)),
                _ => None,
            }
            .filter(|(files, _)| files.iter().any(|f| super::font_dir().join(f).is_file()));
            #[cfg(not(windows))]
            let own: Option<(&[&str], &str)> = None;
            if let Some((_, probe)) = own {
                needed.extend(probe.chars());
            } else if !has_script {
                skipped.push(code);
                continue;
            }
            for family in &families {
                let id = egui::FontId::new(11.0, family.clone());
                let lacks: Vec<char> = ctx.fonts_mut(|f| {
                    needed
                        .iter()
                        .copied()
                        .filter(|c| !f.has_glyph(&id, *c))
                        .collect()
                });
                if !lacks.is_empty() {
                    missing
                        .entry(format!("{code} ({family:?})"))
                        .or_default()
                        .extend(lacks);
                }
            }
        }
        if !skipped.is_empty() {
            eprintln!(
                "no font for these languages' script on this computer, not checked: {skipped:?}"
            );
        }
        let report: Vec<String> = missing
            .iter()
            .map(|(k, v)| {
                format!(
                    "{k}: {}",
                    v.iter()
                        .map(|c| format!("{c} U+{:04X}", *c as u32))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
            .collect();
        assert!(
            report.is_empty(),
            "marks without a glyph:\n{}",
            report.join("\n")
        );
    }
}

#[cfg(test)]
mod status_width_tests {
    /// #736: the list's Status cell while a torrent's files or a finished file are checked or a
    /// video joined, a short word and how far ("Checking 45%", "Merging 63%"), fits its column
    /// at the default width in English, German, French, Russian and Arabic, at 100 % and at
    /// 150 % (View → Interface size), the widest percentage ("100 %") and "..." before it is
    /// known included. "63% merged" was cut to "63% me..." at 65 px, and a torrent's "Wird
    /// überprüft 45 %" in German.
    ///
    /// In the list's font as this system draws it: Segoe UI on Windows, the system font on
    /// macOS, fontconfig's interface font on Linux (DejaVu Sans on a bare Ubuntu, where German
    /// needs 147 px). The default grows with the font there ([`crate::list::status_width`]); on
    /// Windows it stays 148 px (132 and the status icon, #2008), so the list's other columns keep
    /// their room.
    #[test]
    fn finishing_fits_the_status_column() {
        let i18n = crate::i18n::i18n();
        #[cfg(not(any(windows, target_os = "macos")))]
        println!(
            "interface font: {:?}",
            super::fc_font("sans-serif").map(|(f, _)| f)
        );
        let mut widest = (0.0f32, String::new());
        for code in ["en", "de", "fr", "ru", "ar"] {
            let lang = i18n.from_code(code).expect("a catalog");
            let i18n = crate::i18n::i18n_with(lang);
            let full = craft_i18n::Format::from_tag(code).percent(1.0, 0);
            for zoom in [1.0, 1.5] {
                let ctx = egui::Context::default();
                ctx.set_pixels_per_point(zoom);
                ctx.set_fonts(super::font_definitions(code, false));
                super::text_styles(&ctx);
                let mut out = ctx.run_ui(Default::default(), |_| {});
                out.textures_delta.clear();
                let font = crate::winui::tahoma();
                let measure = |text: &str| {
                    ctx.fonts_mut(|f| {
                        f.layout_no_wrap(text.to_owned(), font.clone(), egui::Color32::WHITE)
                            .size()
                            .x
                    })
                };
                let column = crate::list::status_width(code, &full, measure);
                // After the status icon (#2008).
                let room = column - crate::list::CELL_PAD - crate::list::STATUS_ICON;
                println!("{code} at {zoom}: Status {column} px");
                #[cfg(windows)]
                assert_eq!(
                    column,
                    crate::list::DEFAULT_WIDTHS[crate::list::STATUS],
                    "{code} at {zoom}: Segoe UI fits in the default"
                );
                for source in ["Checking {percent}", "Merging {percent}"] {
                    for percent in [full.as_str(), "100%", "..."] {
                        let text = i18n.t(lang, source).replace("{percent}", percent);
                        let width = measure(&text);
                        if width > widest.0 {
                            widest = (width, format!("{code} at {zoom}: {text}"));
                        }
                        assert!(
                            width <= room,
                            "{code} at {zoom}: {text}: {width} px, {room} px of room"
                        );
                    }
                }
            }
        }
        println!("widest: {} px, {}", widest.0, widest.1);
    }
}
