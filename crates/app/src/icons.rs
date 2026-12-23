//! Toolbar icons: Lucide outlines (ISC licence, assets/icons/lucide/, v1.63.0) composed into
//! IDM 6.42's toolbar roles, stroked with the two-tone diagonal gradients measured from IDM's
//! "Neon" toolbar (tools/pixel/gradients.py). IDM's own images are never used (D-001).

use egui::{Image, ImageSource};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    AddUrl,
    /// Add Torrent (ours, M15): Lucide "magnet".
    AddTorrent,
    Resume,
    Stop,
    StopAll,
    Delete,
    DeleteCompleted,
    /// Delete the entries whose file is gone (#2574): Lucide "file-x", its page in dashes, the
    /// toolbar button next to Delete Completed, with its picture in every icon set
    /// (`tb-delete-missing`).
    DeleteMissing,
    Options,
    Scheduler,
    StartQueue,
    StopQueue,
    /// Download complete's drag handle: drag the file out (IDM's hand-and-arrows grip). Windows
    /// only, as the handle is (dialogs.rs).
    #[cfg_attr(not(windows), allow(dead_code))]
    DragOut,
    /// Options page headers (IDM draws its own artwork there; ours are Lucide outlines).
    PageGeneral,
    PageFileTypes,
    PageSaveTo,
    PageDownloads,
    PageConnection,
    PageProxy,
    PageLogins,
    PageSounds,
    PageRegional,
    PageArchives,
    PageRemote,
    /// The first-start helpers window (ours): yt-dlp finds a page's video,
    HelperVideo,
    /// ffmpeg joins its picture and sound,
    HelperMerge,
    /// and both are checked before they run;
    HelperChecked,
    /// Node.js runs YouTube's JavaScript (#1570).
    HelperScript,
    /// gallery-dl saves a gallery's pictures (#58): Lucide "images" (gallery-dl has no logo of
    /// its own).
    HelperGallery,
    /// The toolbar's preview pane toggle (#1368): Lucide "panel-right", the pane at the window's
    /// right; in a right-to-left interface "panel-left", where the pane is there.
    PreviewPane,
    PreviewPaneLeft,
}

impl Icon {
    /// SVG body (24 × 24 user space, Lucide path data).
    fn body(self) -> &'static str {
        match self {
            // An outlined plus, like IDM's Add URL.
            Icon::AddUrl => r#"<path d="M9.5 2.5h5v7h7v5h-7v7h-5v-7h-7v-5h7z"/>"#,
            Icon::AddTorrent => concat!(
                r#"<path d="m6 15-4-4 6.75-6.77a7.79 7.79 0 0 1 11 11L13 22l-4-4 6.39-6.36a2.14 2.14 0 0 0-3-3L6 15"/>"#,
                r#"<path d="m5 8 4 4"/><path d="m12 15 4 4"/>"#,
            ),
            Icon::Resume => {
                r#"<circle cx="12" cy="12" r="10"/><path d="M12 7v10"/><path d="m8 13 4 4 4-4"/>"#
            }
            Icon::Stop => {
                r#"<circle cx="12" cy="12" r="10"/><rect x="8.5" y="8.5" width="7" height="7" rx="1.5"/>"#
            }
            Icon::StopAll => concat!(
                r#"<path d="M18 11V6a2 2 0 0 0-2-2a2 2 0 0 0-2 2"/>"#,
                r#"<path d="M14 10V4a2 2 0 0 0-2-2a2 2 0 0 0-2 2v2"/>"#,
                r#"<path d="M10 10.5V6a2 2 0 0 0-2-2a2 2 0 0 0-2 2v8"/>"#,
                r#"<path d="M18 8a2 2 0 1 1 4 0v6a8 8 0 0 1-8 8h-2c-2.8 0-4.5-.86-5.99-2.34l-3.6-3.6a2 2 0 0 1 2.83-2.82L7 15"/>"#,
            ),
            Icon::Delete => concat!(
                r#"<path d="M10 11v6"/><path d="M14 11v6"/>"#,
                r#"<path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/>"#,
                r#"<path d="M3 6h18"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>"#,
            ),
            Icon::DeleteCompleted => concat!(
                r#"<path d="m9 14 2 2 4-4.5"/>"#,
                r#"<path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/>"#,
                r#"<path d="M3 6h18"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>"#,
            ),
            Icon::Options => concat!(
                r#"<path d="M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915"/>"#,
                r#"<circle cx="12" cy="12" r="3"/>"#,
            ),
            Icon::Scheduler => concat!(
                r#"<circle cx="12" cy="13" r="8"/><path d="M5 3 2 6"/><path d="m22 6-3-3"/>"#,
                r#"<path d="M6.38 18.7 4 21"/><path d="M17.64 18.67 20 21"/><path d="m9 13 2 2 4-4"/>"#,
            ),
            Icon::StartQueue => concat!(
                r#"<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/>"#,
                r#"<path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>"#,
                r#"<path d="M15 11v7"/><path d="m12 15.5 3 3 3-3"/>"#,
            ),
            Icon::StopQueue => concat!(
                r#"<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/>"#,
                r#"<path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>"#,
                r#"<rect width="6" height="6" x="12" y="12" rx="1"/>"#,
            ),
            // Lucide "move": four arrows.
            Icon::DragOut => concat!(
                r#"<path d="M12 2v20"/><path d="m15 19-3 3-3-3"/><path d="m19 9 3 3-3 3"/>"#,
                r#"<path d="M2 12h20"/><path d="m5 9-3 3 3 3"/><path d="m9 5 3-3 3 3"/>"#,
            ),
            // Lucide "globe".
            Icon::PageGeneral => concat!(
                r#"<circle cx="12" cy="12" r="10"/><path d="M2 12h20"/>"#,
                r#"<path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20"/>"#,
            ),
            // Lucide "file-type".
            Icon::PageFileTypes => concat!(
                r#"<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/>"#,
                r#"<path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M9 13v-1h6v1"/><path d="M12 12v6"/><path d="M11 18h2"/>"#,
            ),
            // Lucide "folder-open".
            Icon::PageSaveTo => {
                r#"<path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"/>"#
            }
            Icon::PageDownloads => {
                r#"<circle cx="12" cy="12" r="10"/><path d="M12 7v10"/><path d="m8 13 4 4 4-4"/>"#
            }
            // Lucide "network".
            Icon::PageConnection => concat!(
                r#"<rect x="16" y="16" width="6" height="6" rx="1"/><rect x="2" y="16" width="6" height="6" rx="1"/>"#,
                r#"<rect x="9" y="2" width="6" height="6" rx="1"/>"#,
                r#"<path d="M5 16v-3a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3"/><path d="M12 12V8"/>"#,
            ),
            // Lucide "shield".
            Icon::PageProxy => {
                r#"<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/>"#
            }
            // Lucide "key-round".
            Icon::PageLogins => concat!(
                r#"<path d="M2.586 17.414A2 2 0 0 0 2 18.828V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.172a2 2 0 0 0 1.414-.586l.814-.814a6.5 6.5 0 1 0-4-4z"/>"#,
                r#"<circle cx="16.5" cy="7.5" r=".5"/>"#,
            ),
            // Lucide "volume-2".
            // Lucide "calendar-clock".
            Icon::PageRegional => concat!(
                r#"<path d="M16 14v2.2l1.6 1"/><path d="M16 2v3"/><path d="M8 2v3"/>"#,
                r#"<path d="M21 7.338V5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h2.338"/>"#,
                r#"<path d="M3 9h5.859"/><circle cx="16" cy="16" r="6"/>"#,
            ),
            // Lucide "package".
            Icon::PageArchives => concat!(
                r#"<path d="M11 21.73a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73z"/>"#,
                r#"<path d="M12 22V12"/><path d="m3.3 7 7.703 4.734a2 2 0 0 0 1.994 0L20.7 7"/><path d="m7.5 4.27 9 5.15"/>"#,
            ),
            // Lucide "smartphone" (Options → Remote, #141).
            Icon::PageRemote => {
                r#"<rect width="14" height="20" x="5" y="2" rx="2" ry="2"/><path d="M12 18h.01"/>"#
            }
            // A screen with a play mark.
            Icon::HelperVideo => {
                r#"<rect x="2" y="4" width="20" height="16" rx="3"/><path d="M10 8.5v7l6-3.5z"/>"#
            }
            // Two streams (picture, sound) joining into one file.
            Icon::HelperMerge => concat!(
                r#"<path d="M2 6h5c2.5 0 3.5 1.5 4.5 3.5L13 12h9"/>"#,
                r#"<path d="M2 18h5c2.5 0 3.5-1.5 4.5-3.5"/><path d="m18 8 4 4-4 4"/>"#,
            ),
            // Lucide "shield" with a check.
            Icon::HelperChecked => concat!(
                r#"<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/>"#,
                r#"<path d="m9 12 2 2 4-4"/>"#,
            ),
            // Lucide "braces": a piece of code to run.
            Icon::HelperScript => concat!(
                r#"<path d="M8 3H7a2 2 0 0 0-2 2v5a2 2 0 0 1-2 2 2 2 0 0 1 2 2v5c0 1.1.9 2 2 2h1"/>"#,
                r#"<path d="M16 21h1a2 2 0 0 0 2-2v-5c0-1.1.9-2 2-2a2 2 0 0 1-2-2V5a2 2 0 0 0-2-2h-1"/>"#,
            ),
            // Lucide "images": a stack of pictures.
            Icon::HelperGallery => concat!(
                r#"<path d="m22 11-1.296-1.296a2.4 2.4 0 0 0-3.408 0L11 16"/>"#,
                r#"<path d="M4 8a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2"/>"#,
                r#"<circle cx="13" cy="7" r="1"/><rect x="8" y="2" width="14" height="14" rx="2"/>"#,
            ),
            Icon::DeleteMissing => concat!(
                r#"<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h4" stroke-dasharray="2.6 2.4"/>"#,
                r#"<path d="M15 2l5 5v4"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/>"#,
                r#"<path d="m14.5 14.5 5 5"/><path d="m19.5 14.5-5 5"/>"#,
            ),
            Icon::PreviewPane => {
                r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M15 3v18"/><path d="M17.5 8h1"/><path d="M17.5 11h1"/>"#
            }
            Icon::PreviewPaneLeft => {
                r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/><path d="M5.5 8h1"/><path d="M5.5 11h1"/>"#
            }
            Icon::PageSounds => concat!(
                r#"<path d="M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z"/>"#,
                r#"<path d="M16 9a5 5 0 0 1 0 6"/><path d="M19.364 18.364a9 9 0 0 0 0-12.728"/>"#,
            ),
        }
    }

    /// The enabled gradient, top-left → bottom-right (measured from IDM 6.42).
    fn gradient(self) -> (&'static str, &'static str) {
        match self {
            Icon::AddUrl => ("#9ad9b0", "#7fb4c0"),
            // The Torrent pill's purple.
            Icon::AddTorrent => ("#b07ad9", "#7d5fd0"),
            Icon::Resume | Icon::Stop | Icon::StopAll | Icon::Delete => ("#e2e2e2", "#b4b4b4"),
            Icon::DeleteCompleted => ("#df6a9c", "#8180c0"),
            // Delete Completed's, its neighbour on the band.
            Icon::DeleteMissing => ("#df6a9c", "#8180c0"),
            Icon::Options => ("#7883c2", "#9b84d0"),
            Icon::Scheduler => ("#a986d2", "#c0957a"),
            Icon::StartQueue => ("#93b6f2", "#90c6b6"),
            Icon::StopQueue => ("#a2c2f2", "#c4688f"),
            // Ours: IDM's grip has orange arrows.
            Icon::DragOut => ("#f5a623", "#d9661c"),
            Icon::PageGeneral | Icon::PageConnection => ("#3d8ee6", "#2bb3a3"),
            Icon::PageFileTypes | Icon::PageDownloads => ("#3fa864", "#2f7fcf"),
            Icon::PageSaveTo => ("#e6a817", "#c77a12"),
            Icon::PageProxy => ("#5b6fd6", "#8a5fd0"),
            Icon::PageLogins => ("#d9a514", "#9a7b2e"),
            Icon::PageSounds => ("#8a5fd0", "#d05f9a"),
            Icon::PageRegional => ("#2f7fcf", "#3fa864"),
            Icon::PageArchives => ("#c77a12", "#8a5fd0"),
            Icon::PageRemote => ("#3d8ee6", "#5b6fd6"),
            Icon::HelperVideo => ("#df6a9c", "#b07ad9"),
            Icon::HelperMerge => ("#3d8ee6", "#2bb3a3"),
            Icon::HelperChecked => ("#3fa864", "#2f7fcf"),
            Icon::HelperScript => ("#e6a817", "#3fa864"),
            Icon::HelperGallery => ("#e6a817", "#df6a9c"),
            // The Options and Scheduler buttons' blues and violets, its neighbours on the band.
            Icon::PreviewPane | Icon::PreviewPaneLeft => ("#93b6f2", "#9b84d0"),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Icon::AddUrl => "add-url",
            Icon::AddTorrent => "add-torrent",
            Icon::Resume => "resume",
            Icon::Stop => "stop",
            Icon::StopAll => "stop-all",
            Icon::Delete => "delete",
            Icon::DeleteCompleted => "delete-completed",
            Icon::DeleteMissing => "delete-missing",
            Icon::Options => "options",
            Icon::Scheduler => "scheduler",
            Icon::StartQueue => "start-queue",
            Icon::StopQueue => "stop-queue",
            Icon::DragOut => "drag-out",
            Icon::PageGeneral => "page-general",
            Icon::PageFileTypes => "page-file-types",
            Icon::PageSaveTo => "page-save-to",
            Icon::PageDownloads => "page-downloads",
            Icon::PageConnection => "page-connection",
            Icon::PageProxy => "page-proxy",
            Icon::PageLogins => "page-logins",
            Icon::PageSounds => "page-sounds",
            Icon::PageRegional => "page-regional",
            Icon::PageArchives => "page-archives",
            Icon::PageRemote => "page-remote",
            Icon::HelperVideo => "helper-video",
            Icon::HelperMerge => "helper-merge",
            Icon::HelperChecked => "helper-checked",
            Icon::HelperScript => "helper-script",
            Icon::HelperGallery => "helper-gallery",
            Icon::PreviewPane => "preview-pane",
            Icon::PreviewPaneLeft => "preview-pane-left",
        }
    }

    /// The ink's two stops, top-left to bottom-right: enabled, its gradient, one colour or
    /// the accent as the theme's icon style says; disabled, the theme's flat grey (as IDM).
    fn stops(self, enabled: bool) -> (String, String) {
        use crate::palette::{IconStyle, to_hex};
        let c = crate::theme::colors();
        if !enabled {
            return (to_hex(c.icon_disabled), to_hex(c.icon_disabled_end));
        }
        match crate::theme::current().icons {
            IconStyle::Color => {
                let (a, b) = self.gradient();
                (a.to_owned(), b.to_owned())
            }
            IconStyle::Mono => (to_hex(c.text), to_hex(c.text)),
            IconStyle::Accent => (to_hex(c.accent), to_hex(c.accent)),
        }
    }

    /// The SVG for this icon, inked from `a` to `b`.
    fn svg(self, a: &str, b: &str) -> String {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 24 24" fill="none" stroke="url(#g)" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="2" y1="2" x2="22" y2="22"><stop offset="0" stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient></defs>{}</svg>"#,
            self.body()
        )
    }

    /// The theme icon set's name for this icon (`crate::themeicons`), for the ones a set can
    /// replace: the toolbar's.
    fn need(self) -> Option<&'static str> {
        Some(match self {
            Icon::AddUrl => "tb-add-url",
            Icon::AddTorrent => "tb-add-torrent",
            Icon::Resume => "tb-resume",
            Icon::Stop => "tb-stop",
            Icon::StopAll => "tb-stop-all",
            Icon::Delete => "tb-delete",
            Icon::DeleteCompleted => "tb-delete-completed",
            Icon::DeleteMissing => "tb-delete-missing",
            Icon::Options => "tb-options",
            Icon::Scheduler => "tb-scheduler",
            Icon::StartQueue => "tb-start-queue",
            Icon::StopQueue => "tb-stop-queue",
            // One picture for both sides: mirrored where the pane is on the left.
            Icon::PreviewPane | Icon::PreviewPaneLeft => "tb-preview",
            _ => return None,
        })
    }

    /// The icon, enabled or greyed: the theme's own where its icon set has one (a one-colour
    /// icon in the text colour; the preview pane's mirrored when the pane is on the left), else
    /// the classic outline.
    pub fn image(self, enabled: bool) -> Image<'static> {
        let ink = crate::themeicons::ink(enabled);
        if let Some((src, tint)) = self
            .need()
            .and_then(|need| crate::themeicons::source(need, 32.0, ink, enabled))
        {
            let img = Image::new(src).tint(tint);
            return if self == Icon::PreviewPaneLeft {
                img.uv(egui::Rect::from_min_max(
                    egui::pos2(1.0, 0.0),
                    egui::pos2(0.0, 1.0),
                ))
            } else {
                img
            };
        }
        Image::new(self.source(enabled))
    }

    /// The icon as an image source (fileicons.rs shows Add Torrent's magnet for a .torrent).
    /// Made once per icon and ink (a theme's change makes new ones): drawing it again each frame
    /// allocates nothing.
    pub fn source(self, enabled: bool) -> ImageSource<'static> {
        use crate::palette::IconStyle;
        use std::cell::RefCell;
        use std::collections::HashMap;
        type Key = (Icon, bool, IconStyle, [u8; 4], [u8; 4]);
        thread_local! {
            static MADE: RefCell<HashMap<Key, ImageSource<'static>>> = RefCell::default();
        }
        let c = crate::theme::colors();
        let style = crate::theme::current().icons;
        let (x, y) = match (enabled, style) {
            (false, _) => (c.icon_disabled, c.icon_disabled_end),
            (true, IconStyle::Color) => (egui::Color32::TRANSPARENT, egui::Color32::TRANSPARENT),
            (true, IconStyle::Mono) => (c.text, c.text),
            (true, IconStyle::Accent) => (c.accent, c.accent),
        };
        let key = (self, enabled, style, x.to_array(), y.to_array());
        MADE.with(|made| {
            made.borrow_mut()
                .entry(key)
                .or_insert_with(|| {
                    let (a, b) = self.stops(enabled);
                    // Keyed by its ink too: another theme's icon is another texture. Kept for
                    // the program's life, as its texture is (a few per theme).
                    let uri: &'static str = Box::leak(
                        format!(
                            "bytes://mdm/toolbar/{}-{}-{}{}.svg",
                            self.name(),
                            if enabled { "on" } else { "off" },
                            a.trim_start_matches('#'),
                            b.trim_start_matches('#'),
                        )
                        .into_boxed_str(),
                    );
                    ImageSource::Bytes {
                        uri: uri.into(),
                        bytes: egui::load::Bytes::Shared(self.svg(&a, &b).into_bytes().into()),
                    }
                })
                .clone()
        })
    }
}

/// The marks on the user's own queues' sheets, one after another: a disc, a triangle, a square's
/// outline, a plus, two bars, a cross. Told apart without their colours.
const QUEUE_SHAPES: [&str; 6] = [
    r##"<circle cx="9.5" cy="10" r="3.2" fill="#1f1f1f"/>"##,
    r##"<path d="M9.5 6.5L13.3 13.2H5.7z" fill="#1f1f1f"/>"##,
    r##"<path d="M6.75 7.25h5.5v5.5h-5.5z" fill="none" stroke="#1f1f1f" stroke-width="1.5"/>"##,
    r##"<path d="M8 6h3v3h3v3h-3v3H8v-3H5V9h3z" fill="#1f1f1f"/>"##,
    r##"<path d="M6 7h7v2H6zM6 11h7v2H6z" fill="#1f1f1f"/>"##,
    r##"<path d="M6.3 6.8L12.7 13.2M12.7 6.8L6.3 13.2" fill="none" stroke="#1f1f1f" stroke-width="2"/>"##,
];
/// Their sheets' colours; one fewer than the shapes, so a pair comes again only after 30 queues.
const QUEUE_COLOURS: [&str; 5] = ["#7cc4ff", "#ff9ec4", "#c3a6ff", "#6fe0d2", "#ff9c85"];

/// A queue's icon, 16 x 16 (#3611), drawn by MDM: stacked sheets, three for the main download
/// queue (yellow, an arrow down) and the synchronization queue (green, an arrow up and one
/// down), two for the user's own, each with a shape and a colour. Dark lines on light sheets, so
/// it reads on a light, a dark and a selected row and in high contrast. Its name for egui's
/// image loaders and its bytes, made once per icon.
pub fn queue_svg(mark: crate::queue::QueueMark) -> (&'static str, &'static [u8]) {
    use crate::queue::QueueMark;
    use std::cell::RefCell;
    use std::collections::HashMap;
    type Made = HashMap<QueueMark, (&'static str, &'static [u8])>;
    thread_local! {
        static MADE: RefCell<Made> = RefCell::default();
    }
    let mark = match mark {
        QueueMark::Own(n) => QueueMark::Own(n % (QUEUE_SHAPES.len() * QUEUE_COLOURS.len())),
        m => m,
    };
    MADE.with(|made| {
        *made.borrow_mut().entry(mark).or_insert_with(|| {
            let (name, fill, back, sign) = match mark {
                QueueMark::Main => (
                    "main".to_owned(),
                    "#ffd54a",
                    r#"<path d="M.5.5h9v11h-9z"/><path d="M2.5 2.5h9v11h-9z"/>"#,
                    r##"<path d="M8 6h3v4h2.6L9.5 14.4L5.4 10H8z" fill="#1f1f1f"/>"##,
                ),
                QueueMark::Sync => (
                    "sync".to_owned(),
                    "#7ed957",
                    r#"<path d="M.5.5h9v11h-9z"/><path d="M2.5 2.5h9v11h-9z"/>"#,
                    concat!(
                        r##"<path d="M7.5 5.8L9.6 9H8.2v5H6.8V9H5.4z" fill="#1f1f1f"/>"##,
                        r##"<path d="M11.7 14.4L9.6 11.2H11V6.2h1.4v5h1.4z" fill="#1f1f1f"/>"##,
                    ),
                ),
                QueueMark::Own(n) => (
                    format!("own-{n}"),
                    QUEUE_COLOURS[n % QUEUE_COLOURS.len()],
                    r#"<path d="M1.5 1.5h10v11h-10z"/>"#,
                    QUEUE_SHAPES[n % QUEUE_SHAPES.len()],
                ),
            };
            let svg = format!(
                concat!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">"#,
                    r##"<g fill="{fill}" stroke="#3a3a3a">{back}<path d="M4.5 4.5h10v11h-10z"/></g>{sign}</svg>"##,
                ),
                fill = fill,
                back = back,
                sign = sign
            );
            (
                &*Box::leak(format!("bytes://mdm/queue/{name}.svg").into_boxed_str()),
                &*Box::leak(svg.into_bytes().into_boxed_slice()),
            )
        })
    })
}

/// [`queue_svg`] as an image.
pub fn queue(mark: crate::queue::QueueMark) -> ImageSource<'static> {
    let (uri, bytes) = queue_svg(mark);
    ImageSource::Bytes {
        uri: uri.into(),
        bytes: egui::load::Bytes::Static(bytes),
    }
}

/// The download list's mark for a private (incognito) window's download (#1581): Lucide
/// "venetian-mask", 16 × 16, inked in `ink` (the row's text colour, so it reads on a selected
/// row and in every theme). Made once per ink.
pub fn private_mark(ink: egui::Color32) -> ImageSource<'static> {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static MADE: RefCell<HashMap<[u8; 4], ImageSource<'static>>> = RefCell::default();
    }
    MADE.with(|made| {
        made.borrow_mut()
            .entry(ink.to_array())
            .or_insert_with(|| {
                let hex = crate::palette::to_hex(ink);
                let uri: &'static str = Box::leak(
                    format!("bytes://mdm/list/private-{}.svg", hex.trim_start_matches('#'))
                        .into_boxed_str(),
                );
                let svg = format!(
                    concat!(
                        r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="{}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#,
                        r#"<path d="M18 11c-1.5 0-2.5.5-3 2"/>"#,
                        r#"<path d="M4 6a2 2 0 0 0-2 2v4a5 5 0 0 0 5 5 8 8 0 0 1 5 2 8 8 0 0 1 5-2 5 5 0 0 0 5-5V8a2 2 0 0 0-2-2h-3a8 8 0 0 0-5 2 8 8 0 0 0-5-2z"/>"#,
                        r#"<path d="M6 11c1.5 0 2.5.5 3 2"/></svg>"#,
                    ),
                    hex
                );
                ImageSource::Bytes {
                    uri: uri.into(),
                    bytes: egui::load::Bytes::Shared(svg.into_bytes().into()),
                }
            })
            .clone()
    })
}

/// Lucide's "circle-check", "circle-x" and "circle-ellipsis" (v1.63.0, ISC,
/// assets/icons/lucide/): the state marks and a download's status icons share them.
const CIRCLE_CHECK: &str = r#"<circle cx="12" cy="12" r="10"/><path d="m16 9-5.5 5.5L8 12"/>"#;
const CIRCLE_X: &str =
    r#"<circle cx="12" cy="12" r="10"/><path d="m15 9-6 6"/><path d="m9 9 6 6"/>"#;
const CIRCLE_ELLIPSIS: &str = r#"<circle cx="12" cy="12" r="10"/><path d="M17 12h.01"/><path d="M12 12h.01"/><path d="M7 12h.01"/>"#;

/// A result's mark before its line or word (`winui::state_mark`): it holds, it failed, a
/// warning, or still under way. Drawn from Lucide's outlines (circle-check, circle-x,
/// triangle-alert, circle-ellipsis) in the theme's colour for it, so it looks the same with every
/// font and on every system, as a font's check and cross symbols don't (#2008).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    Ok,
    Fail,
    Warn,
    Busy,
}

impl Mark {
    /// Its colour in the active theme: the success, error and warning texts' colours, or the
    /// accent while under way.
    pub fn ink(self) -> egui::Color32 {
        let c = crate::theme::colors();
        match self {
            Mark::Ok => c.success,
            Mark::Fail => c.error,
            Mark::Warn => c.warning,
            Mark::Busy => c.accent,
        }
    }

    /// The mark a message line in `ink` takes (`winui::note_mark`): the error colour's, the
    /// warning colour's or the success colour's; none for any other (a plain or greyed line).
    pub fn of_ink(ink: egui::Color32) -> Option<Mark> {
        let c = crate::theme::colors();
        [Mark::Fail, Mark::Warn, Mark::Ok]
            .into_iter()
            .find(|m| match m {
                Mark::Fail => ink == c.error,
                Mark::Warn => ink == c.warning,
                _ => ink == c.success,
            })
    }

    fn body(self) -> &'static str {
        match self {
            Mark::Ok => CIRCLE_CHECK,
            Mark::Fail => CIRCLE_X,
            Mark::Warn => concat!(
                r#"<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/>"#,
                r#"<path d="M12 9v4"/><path d="M12 17h.01"/>"#,
            ),
            Mark::Busy => CIRCLE_ELLIPSIS,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Mark::Ok => "mark-ok",
            Mark::Fail => "mark-fail",
            Mark::Warn => "mark-warn",
            Mark::Busy => "mark-busy",
        }
    }

    /// The mark inked in `ink` (made once per mark and ink).
    pub fn source(self, ink: egui::Color32) -> ImageSource<'static> {
        outline(self.name(), self.body(), ink)
    }
}

/// A download's state, for the small icon before its Status text (the download list, the
/// notification area's panel, the Scheduler's files): a theme's own `st-*` icon where its set
/// has one, else MDM's own, a Lucide outline in the state's colour (`winui::status_icon`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StatusIcon {
    Complete,
    Downloading,
    /// Stopped part way (the list's "Stopped").
    Paused,
    /// Waiting in a queue, or added for later.
    Queued,
    /// Failed, or an archive its test found damaged.
    Error,
    /// A finished torrent shared with peers.
    Seeding,
    /// Every byte in, and being checked, joined, extracted or moved.
    Checking,
}

impl StatusIcon {
    #[cfg(test)]
    pub const ALL: [StatusIcon; 7] = [
        StatusIcon::Complete,
        StatusIcon::Downloading,
        StatusIcon::Paused,
        StatusIcon::Queued,
        StatusIcon::Error,
        StatusIcon::Seeding,
        StatusIcon::Checking,
    ];

    /// The theme icon set's name for it (`crate::themeicons::NEEDS`).
    pub fn need(self) -> &'static str {
        match self {
            StatusIcon::Complete => "st-complete",
            StatusIcon::Downloading => "st-downloading",
            StatusIcon::Paused => "st-paused",
            StatusIcon::Queued => "st-queued",
            StatusIcon::Error => "st-error",
            StatusIcon::Seeding => "st-seeding",
            StatusIcon::Checking => "st-checking",
        }
    }

    /// MDM's own icon's colour in the active theme: done in the success colour, failed in the
    /// error colour (as the failed row's text), under way in the accent, stopped and waiting in
    /// the secondary text's grey.
    pub fn ink(self) -> egui::Color32 {
        let c = crate::theme::colors();
        match self {
            StatusIcon::Complete | StatusIcon::Seeding => c.success,
            StatusIcon::Error => c.error,
            StatusIcon::Downloading | StatusIcon::Checking => c.accent,
            StatusIcon::Paused | StatusIcon::Queued => c.muted,
        }
    }

    /// Lucide's circle-check, circle-arrow-down, circle-pause, clock, circle-x, circle-arrow-up
    /// and circle-ellipsis: one family, a circle with what happens inside.
    fn body(self) -> &'static str {
        match self {
            StatusIcon::Complete => CIRCLE_CHECK,
            StatusIcon::Downloading => {
                r#"<circle cx="12" cy="12" r="10"/><path d="M12 8v8"/><path d="m8 12 4 4 4-4"/>"#
            }
            StatusIcon::Paused => {
                r#"<circle cx="12" cy="12" r="10"/><path d="M10 15V9"/><path d="M14 15V9"/>"#
            }
            StatusIcon::Queued => r#"<circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/>"#,
            StatusIcon::Error => CIRCLE_X,
            StatusIcon::Seeding => {
                r#"<circle cx="12" cy="12" r="10"/><path d="m16 12-4-4-4 4"/><path d="M12 16V8"/>"#
            }
            StatusIcon::Checking => CIRCLE_ELLIPSIS,
        }
    }

    /// MDM's own icon inked in `ink` (made once per state and ink).
    pub fn source(self, ink: egui::Color32) -> ImageSource<'static> {
        outline(self.need(), self.body(), ink)
    }
}

/// An empty list's role icon (`winui::empty_state`, #2008): what the list holds, as a large
/// Lucide outline in the muted ink. The main list's download, a feed, an account's key, a site,
/// a queue's files, a torrent's magnet, a link.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EmptyIcon {
    Downloads,
    Feeds,
    Accounts,
    Sites,
    Files,
    Torrent,
    Links,
}

impl EmptyIcon {
    #[cfg(test)]
    pub const ALL: [EmptyIcon; 7] = [
        EmptyIcon::Downloads,
        EmptyIcon::Feeds,
        EmptyIcon::Accounts,
        EmptyIcon::Sites,
        EmptyIcon::Files,
        EmptyIcon::Torrent,
        EmptyIcon::Links,
    ];

    /// Lucide's circle-arrow-down, rss, key-round, globe, files and link (v1.63.0); the toolbar's
    /// magnet (Add torrent's).
    fn body(self) -> &'static str {
        match self {
            EmptyIcon::Downloads => {
                r#"<circle cx="12" cy="12" r="10"/><path d="M12 8v8"/><path d="m8 12 4 4 4-4"/>"#
            }
            EmptyIcon::Feeds => concat!(
                r#"<path d="M4 11a9 9 0 0 1 9 9"/><path d="M4 4a16 16 0 0 1 16 16"/>"#,
                r#"<circle cx="5" cy="19" r="1"/>"#,
            ),
            EmptyIcon::Accounts => concat!(
                r#"<path d="M2.586 17.414A2 2 0 0 0 2 18.828V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.172a2 2 0 0 0 1.414-.586l.814-.814a6.5 6.5 0 1 0-4-4z"/>"#,
                r#"<circle cx="16.5" cy="7.5" r=".5"/>"#,
            ),
            EmptyIcon::Sites => concat!(
                r#"<circle cx="12" cy="12" r="10"/><path d="M2 12h20"/>"#,
                r#"<path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20"/>"#,
            ),
            EmptyIcon::Files => concat!(
                r#"<path d="M15 2h-4a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2V8"/>"#,
                r#"<path d="M16.706 2.706A2.4 2.4 0 0 0 15 2v5a1 1 0 0 0 1 1h5a2.4 2.4 0 0 0-.706-1.706z"/>"#,
                r#"<path d="M5 7a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h8a2 2 0 0 0 1.732-1"/>"#,
            ),
            EmptyIcon::Torrent => Icon::AddTorrent.body(),
            EmptyIcon::Links => concat!(
                r#"<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/>"#,
                r#"<path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>"#,
            ),
        }
    }

    fn name(self) -> &'static str {
        match self {
            EmptyIcon::Downloads => "empty-downloads",
            EmptyIcon::Feeds => "empty-feeds",
            EmptyIcon::Accounts => "empty-accounts",
            EmptyIcon::Sites => "empty-sites",
            EmptyIcon::Files => "empty-files",
            EmptyIcon::Torrent => "empty-torrent",
            EmptyIcon::Links => "empty-links",
        }
    }

    /// The icon for `side` points square, in `ink`, its lines 1.5 points wide (as the main list's
    /// hand-drawn glyph was) at any scale, made once per icon, side and ink.
    pub fn source(self, side: u32, ink: egui::Color32) -> ImageSource<'static> {
        use std::cell::RefCell;
        use std::collections::HashMap;
        type Made = HashMap<(EmptyIcon, u32, [u8; 4]), ImageSource<'static>>;
        thread_local! {
            static MADE: RefCell<Made> = RefCell::default();
        }
        MADE.with(|made| {
            made.borrow_mut()
                .entry((self, side, ink.to_array()))
                .or_insert_with(|| {
                    let hex = crate::palette::to_hex(ink);
                    let uri: &'static str = Box::leak(
                        format!(
                            "bytes://mdm/empty/{}-{side}-{}.svg",
                            self.name(),
                            hex.trim_start_matches('#')
                        )
                        .into_boxed_str(),
                    );
                    // 1.5 points in the 24-unit box drawn `side` points wide.
                    let stroke = 1.5 * 24.0 / side.max(1) as f32;
                    let svg = format!(
                        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{side}" height="{side}" viewBox="0 0 24 24" fill="none" stroke="{hex}" stroke-width="{stroke:.3}" stroke-linecap="round" stroke-linejoin="round">{}</svg>"#,
                        self.body()
                    );
                    ImageSource::Bytes {
                        uri: uri.into(),
                        bytes: egui::load::Bytes::Shared(svg.into_bytes().into()),
                    }
                })
                .clone()
        })
    }
}

/// A Lucide outline `body` (24 × 24 user space) as a 16 × 16 SVG stroked in `ink` at Lucide's
/// own weight, made once per name and ink (a theme's change makes new ones) and kept, as its
/// texture is.
fn outline(name: &'static str, body: &'static str, ink: egui::Color32) -> ImageSource<'static> {
    use std::cell::RefCell;
    use std::collections::HashMap;
    type Made = HashMap<(&'static str, [u8; 4]), ImageSource<'static>>;
    thread_local! {
        static MADE: RefCell<Made> = RefCell::default();
    }
    MADE.with(|made| {
        made.borrow_mut()
            .entry((name, ink.to_array()))
            .or_insert_with(|| {
                let hex = crate::palette::to_hex(ink);
                let uri: &'static str = Box::leak(
                    format!("bytes://mdm/mark/{name}-{}.svg", hex.trim_start_matches('#'))
                        .into_boxed_str(),
                );
                let svg = format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="{hex}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
                );
                ImageSource::Bytes {
                    uri: uri.into(),
                    bytes: egui::load::Bytes::Shared(svg.into_bytes().into()),
                }
            })
            .clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every mark and status icon is drawn by the loaders the app installs, at each size a
    /// 16-point icon takes (100 % to 300 %), square, with its ink to see.
    #[test]
    fn every_mark_and_status_icon_draws_at_every_scale() {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let ink = egui::Color32::from_rgb(0x0f, 0x7b, 0x0f);
        let sources = [Mark::Ok, Mark::Fail, Mark::Warn, Mark::Busy]
            .map(|m| m.source(ink))
            .into_iter()
            .chain(StatusIcon::ALL.map(|s| s.source(ink)));
        for src in sources {
            let ImageSource::Bytes { uri, bytes } = src else {
                panic!("not bytes")
            };
            ctx.include_bytes(uri.clone(), bytes);
            for px in [16u32, 20, 24, 32, 48] {
                let hint = egui::load::SizeHint::Size {
                    width: px,
                    height: px,
                    maintain_aspect_ratio: true,
                };
                let Ok(egui::load::ImagePoll::Ready { image }) = ctx.try_load_image(&uri, hint)
                else {
                    panic!("{uri} at {px}: not drawn");
                };
                assert_eq!(image.size, [px as usize; 2], "{uri}");
                // Its ink, green here: enough of it to see.
                let inked = image
                    .pixels
                    .iter()
                    .filter(|c| c.a() > 128 && c.g() > c.r())
                    .count();
                assert!(inked >= 2 * px as usize, "{uri} at {px}: {inked} pixels");
            }
        }
    }

    /// #3611: the queues' icons differ from one another in grey too (colour-blind users, high
    /// contrast), at every size a 16-point icon takes.
    #[test]
    fn the_queues_icons_differ_without_their_colours() {
        use crate::queue::QueueMark;
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let marks = [QueueMark::Main, QueueMark::Sync]
            .into_iter()
            .chain((0..QUEUE_SHAPES.len()).map(QueueMark::Own));
        let marks: Vec<QueueMark> = marks.collect();
        for px in [16u32, 20, 24, 32] {
            // The signs' dark pixels only: which are dark, whatever the sheet's colour.
            let dark: Vec<Vec<bool>> = marks
                .iter()
                .map(|m| {
                    let ImageSource::Bytes { uri, bytes } = queue(*m) else {
                        panic!("not bytes")
                    };
                    ctx.include_bytes(uri.clone(), bytes);
                    let hint = egui::load::SizeHint::Size {
                        width: px,
                        height: px,
                        maintain_aspect_ratio: true,
                    };
                    let Ok(egui::load::ImagePoll::Ready { image }) = ctx.try_load_image(&uri, hint)
                    else {
                        panic!("{uri} at {px}: not drawn");
                    };
                    assert_eq!(image.size, [px as usize; 2], "{uri}");
                    image
                        .pixels
                        .iter()
                        .map(|c| c.a() > 128 && c.r().max(c.g()).max(c.b()) < 110)
                        .collect()
                })
                .collect();
            for (i, a) in dark.iter().enumerate() {
                for (j, b) in dark.iter().enumerate().skip(i + 1) {
                    let differ = a.iter().zip(b).filter(|(a, b)| a != b).count();
                    assert!(
                        differ * 40 >= a.len(),
                        "{:?} and {:?} at {px}: {differ} pixels differ",
                        marks[i],
                        marks[j]
                    );
                }
            }
        }
    }

    /// A message line's mark follows its colour: the error, warning and success colours', none
    /// for a plain or greyed line.
    #[test]
    fn a_message_lines_mark_follows_its_colour() {
        let c = crate::theme::colors();
        assert_eq!(Mark::of_ink(c.error), Some(Mark::Fail));
        assert_eq!(Mark::of_ink(c.warning), Some(Mark::Warn));
        assert_eq!(Mark::of_ink(c.success), Some(Mark::Ok));
        assert_eq!(Mark::of_ink(c.text), None);
        assert_eq!(Mark::of_ink(c.muted), None);
    }

    /// Every empty list's icon draws at the sides it takes (24 and 40 points, 100 % to 200 %).
    #[test]
    fn every_empty_icon_draws() {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let ink = egui::Color32::from_rgb(0x0f, 0x7b, 0x0f);
        for icon in EmptyIcon::ALL {
            for side in [24u32, 40] {
                let ImageSource::Bytes { uri, bytes } = icon.source(side, ink) else {
                    panic!("not bytes")
                };
                ctx.include_bytes(uri.clone(), bytes);
                for px in [side, side * 3 / 2, side * 2] {
                    let hint = egui::load::SizeHint::Size {
                        width: px,
                        height: px,
                        maintain_aspect_ratio: true,
                    };
                    let Ok(egui::load::ImagePoll::Ready { image }) = ctx.try_load_image(&uri, hint)
                    else {
                        panic!("{uri} at {px}: not drawn");
                    };
                    assert_eq!(image.size, [px as usize; 2], "{uri}");
                    let inked = image
                        .pixels
                        .iter()
                        .filter(|c| c.a() > 100 && c.g() > c.r())
                        .count();
                    assert!(inked >= px as usize, "{uri} at {px}: {inked} pixels");
                }
            }
        }
    }

    /// The preview pane's toggle and Delete the entries whose file is gone (#2574) are toolbar
    /// needs a theme's set can draw, the toggle one picture for both sides; the classic outline
    /// of the latter draws.
    #[test]
    fn the_new_toolbar_icons_are_theme_needs() {
        assert_eq!(Icon::PreviewPane.need(), Some("tb-preview"));
        assert_eq!(Icon::PreviewPaneLeft.need(), Some("tb-preview"));
        assert_eq!(Icon::DeleteMissing.need(), Some("tb-delete-missing"));
        for need in ["tb-preview", "tb-delete-missing"] {
            assert!(crate::themeicons::NEEDS.iter().any(|(n, _)| *n == need));
        }
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let ImageSource::Bytes { uri, bytes } = Icon::DeleteMissing.source(true) else {
            panic!("not bytes")
        };
        ctx.include_bytes(uri.clone(), bytes);
        let hint = egui::load::SizeHint::Size {
            width: 32,
            height: 32,
            maintain_aspect_ratio: true,
        };
        let Ok(egui::load::ImagePoll::Ready { image }) = ctx.try_load_image(&uri, hint) else {
            panic!("{uri}: not drawn");
        };
        let inked = image.pixels.iter().filter(|c| c.a() > 100).count();
        assert!(inked > 60, "{uri}: {inked} pixels");
    }

    /// Each status names a need theme authors can draw (themeicons::NEEDS lists it).
    #[test]
    fn every_status_icon_is_a_theme_need() {
        for s in StatusIcon::ALL {
            assert!(
                crate::themeicons::NEEDS.iter().any(|(n, _)| *n == s.need()),
                "{}",
                s.need()
            );
        }
    }
}
