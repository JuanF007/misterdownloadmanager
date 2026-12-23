//! The phone's Download video page (a child of videodlg.rs, whose state it draws): every option
//! the desktop's window has, built from phonekit's parts. The address with Look up; what is
//! going on or went wrong (a helper missing or installing, the look-up, an error with what to do
//! about it: a site that wants its viewers signed in is signed in to in MDM's own browser,
//! signin.rs); the video's card and its quality (the lead's quality sheet); Save to and File
//! name; the sound's language and the subtitles; only a part (from and to picked in a time
//! sheet, a quick or an exact cut); the chapters and the cover; the helpers (the Play edition:
//! a line saying which yt-dlp it has built in). Download Now and Later stay at the bottom.
//! Back closes what is over the page first, then the page (as the window's Cancel).

use super::*;
use crate::app::phone::Ico;
use crate::phonekit::{self as kit, Dialog, DialogOut, Keyboard, Row, Trailing, Type};

/// What a dialog over the page chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pick {
    SaveTo,
    Sound,
    Subtitles,
    Cut,
    PlaylistQuality,
}

/// The page's own state (the rest is the window's, `VideoDialog`).
#[derive(Default)]
pub(crate) struct PhoneUi {
    /// The dialog open over the page, and what it chooses.
    dialog: Option<(Pick, Dialog)>,
    /// The time sheet open over the page (From: false, To: true).
    time: Option<(bool, kit::TimePick)>,
    /// The last look-up's error asked for a sign-in ([`asks_sign_in`]).
    pub(super) sign_in_error: bool,
    /// The site being signed in to in MDM's browser (its page opened there): "Signed in, try
    /// again" takes its cookies.
    signing: Option<String>,
    /// Many videos of a playlist: the question before adding them, and Download Now's answer.
    many: Option<(bool, Dialog)>,
}

use crate::phonekit::shown_folder;

/// The version of the yt-dlp the APK carries (the Play edition's, `mdm_tools::android`).
#[cfg(target_os = "android")]
fn bundled_version() -> Option<String> {
    mdm_tools::android::bundled_ytdlp_version()
}

/// The desktop's helpers are never the APK's.
#[cfg(not(target_os = "android"))]
fn bundled_version() -> Option<String> {
    None
}

impl VideoDialog {
    /// The phone's page (`show` draws it in place of the window): its answer as the window's.
    pub(super) fn phone_page(
        &mut self,
        ctx: &egui::Context,
        rt: &tokio::runtime::Handle,
    ) -> Outcome<()> {
        crate::crash::window("video-page");
        if let Some(d) = winui::picked(ctx, "video-folder") {
            self.folder = d.display().to_string();
        }
        let (dir, ytdlp, ffmpeg, _) = self.tools.clone().unwrap_or_default();
        let busy = self.lookup.is_some() || self.install.is_some();
        let page_ok =
            url::Url::parse(self.page.trim()).is_ok_and(|u| matches!(u.scheme(), "http" | "https"));
        let can_look = page_ok && !busy && ytdlp.is_some();
        // Opened for a page: looked up as soon as yt-dlp is there.
        if can_look
            && std::mem::take(&mut self.auto_look)
            && let Some(tool) = &ytdlp
        {
            self.start_lookup(ctx, rt, tool.exe.clone());
        }
        let modal = self.phone_ui.dialog.is_some()
            || self.phone_ui.time.is_some()
            || self.phone_ui.many.is_some()
            || self.qualities
            || self.helpers.is_some();
        let id = egui::Id::unique("video-phone-page");
        let ready = self.phone_ready();
        let why = self.phone_why_not();
        let footer_h = kit::footer_pair_h(ctx, id.with("buttons"));
        // Opened from the browser, the app's whole screen came in over it and goes back to it
        // (phonebrowser::Entry::Return): the page itself doesn't move as well.
        #[cfg(target_os = "android")]
        if crate::phonebrowser::FROM_BROWSER.load(std::sync::atomic::Ordering::Relaxed) {
            kit::moves_with_screen(ctx, id);
        }
        let out = kit::page(
            ctx,
            id,
            crate::i18n::t("Download video from a page"),
            self.lookup.is_some() || self.install.is_some(),
            modal,
            |ui| self.phone_body(ui, rt, &dir, &ytdlp, &ffmpeg, can_look, why.as_deref()),
            footer_h,
            |ui, foot| {
                kit::footer_pair(
                    ui,
                    foot,
                    id.with("buttons"),
                    // i18n: button: add it now, start downloading later
                    crate::i18n::t("Later"),
                    ready,
                    crate::i18n::t("Download now"),
                    kit::Style::Go,
                    ready,
                )
            },
        );
        // Over the page: the qualities' sheet (the lead's), the dialogs, the time sheet.
        if let Some(done) = self.quality_sheet(ctx) {
            return done;
        }
        self.phone_dialogs(ctx);
        if let Some(now) = self.phone_many(ctx) {
            self.start_now = Some(now);
            return Outcome::Done(());
        }
        let (later, now) = out.footer;
        if ready && (now || later) {
            kit::haptic();
            // Many videos of a playlist: asked first.
            if let Some(text) = self.list.as_ref().and_then(|l| l.many_question()) {
                // i18n: title of the question asked before a playlist adds many downloads
                let title = crate::i18n::t("Add many downloads");
                // i18n: button of the question before a playlist adds many downloads: add them
                let add = crate::i18n::t("Add them");
                self.phone_ui.many = Some((now, Dialog::confirm(title, &text, add, false)));
                return Outcome::Open;
            }
            self.start_now = Some(now);
            return Outcome::Done(());
        }
        if out.back {
            return Outcome::Closed;
        }
        Outcome::Open
    }

    /// Download Now's conditions on the phone: a video's (`ready`), or a playlist's (some videos
    /// ticked, the listing done, the address the one looked up).
    fn phone_ready(&self) -> bool {
        match &self.list {
            Some(l) => {
                l.chosen() > 0
                    && !l.listing()
                    && self.page.trim() == self.looked_up
                    && self.install.is_none()
            }
            None => self.ready(),
        }
    }

    /// Why Download Now waits, when a word helps (the window's tooltips): the address edited
    /// since its look-up, a playlist still listing, a part's times.
    fn phone_why_not(&self) -> Option<String> {
        let looked = self.video.is_some() || self.list.is_some();
        if looked && self.page.trim() != self.looked_up && self.lookup.is_none() {
            // i18n: why Download Now is greyed: the page address was changed after the look-up
            return Some(crate::i18n::t("Look up the new address first").to_owned());
        }
        if self.list.as_ref().is_some_and(|l| l.listing()) {
            // i18n: why Download Now is greyed: a playlist's videos are still being listed
            return Some(crate::i18n::t("Wait for the list, or stop listing").to_owned());
        }
        if self.video.is_some()
            && let Err(problem) = self.part()
        {
            return Some(crate::i18n::t(part_problem_text(problem)).to_owned());
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn phone_body(
        &mut self,
        ui: &mut Ui,
        rt: &tokio::runtime::Handle,
        dir: &Option<PathBuf>,
        ytdlp: &Option<mdm_tools::Installed>,
        ffmpeg: &Option<mdm_tools::Installed>,
        can_look: bool,
        why: Option<&str>,
    ) {
        let t = kit::tones();
        let id = egui::Id::unique("video-phone-body");
        ui.add_space(8.0);
        // The page's address, then Look up (the keyboard's Go too).
        let out = kit::field(
            ui,
            id.with("page"),
            crate::i18n::t("Page address"),
            &mut self.page,
            Keyboard::Url,
            false,
            "https://",
            None,
        );
        let look = kit::wide_button(
            ui,
            id.with("look"),
            if self.lookup.is_some() {
                crate::i18n::t("Looking the page up...")
            } else {
                crate::i18n::t("Look up")
            },
            kit::Style::Tonal,
            can_look,
            self.lookup.is_some(),
        )
        .clicked()
            || (out.submitted && can_look);
        if look && let Some(tool) = ytdlp {
            kit::haptic();
            self.phone_ui.signing = None;
            self.start_lookup(ui.ctx(), rt, tool.exe.clone());
        }
        self.phone_status(ui, rt, dir, ytdlp, ffmpeg);

        // The playlist's videos, or the video's card and its quality.
        if self.list.is_some() {
            self.phone_playlist(ui, ffmpeg.is_some());
        } else if let Some((v, choices)) = self.video.clone() {
            self.phone_card(ui, &v);
            let chosen = choices.get(self.chosen);
            let quality = chosen.map(|c| {
                let mut line = crate::i18n::ltr(&phone_quality(c));
                if c.size.is_some() {
                    line = format!("{line} · {}", choice_size(c).0);
                }
                line
            });
            let row = Row::new(crate::i18n::t("Quality"))
                .summary(quality.as_deref().unwrap_or_default())
                .icon(Ico::Sliders)
                .trailing(Trailing::Chevron)
                .enabled(!choices.is_empty() && self.lookup.is_none());
            if kit::row(ui, id.with("quality"), &row).clicked() {
                self.qualities = true;
                self.sheet_scrolled = false;
            }
        }

        // Where it goes and its name.
        kit::section_header(ui, crate::i18n::t("Save to"));
        let folder = shown_folder(&self.folder);
        let row = Row::new(crate::i18n::t("Folder"))
            .summary(&folder)
            .icon(Ico::Folder)
            .trailing(Trailing::Chevron);
        if kit::row(ui, id.with("folder"), &row).clicked() {
            self.open_save_to();
        }
        if self.list.is_none() {
            kit::field(
                ui,
                id.with("name"),
                crate::i18n::t("File name"),
                &mut self.name,
                Keyboard::Text,
                false,
                "",
                None,
            );
        }

        // The options, each as the window has it, greyed with the window's reason.
        kit::section_header(ui, crate::i18n::t("Options"));
        let ff = ffmpeg.is_some();
        if self.list.is_none() {
            self.phone_sound_and_subs(ui, id, ff);
            self.phone_part(ui, id, ff);
        }
        self.phone_chapters_and_cover(ui, id, ff);

        // The helpers: where yt-dlp and ffmpeg come from (full edition), or which yt-dlp the
        // app has built in (the Play edition updates them with the app only).
        kit::section_header(ui, crate::i18n::t("Video tools"));
        if mdm_tools::helpers_frozen() {
            // The APK's own yt-dlp says "system" (it isn't run to ask): its version.py says.
            let version = match ytdlp.as_ref().map(|y| y.version.as_str()) {
                Some("system") | None => bundled_version().unwrap_or_else(|| "?".into()),
                Some(v) => v.to_owned(),
            };
            let version = version.as_str();
            let line = crate::i18n::fmt(
                // i18n: the phone's Download video page (Google Play edition): which yt-dlp it uses; {version} its version
                crate::i18n::t("yt-dlp {version}, built into the app"),
                &[("version", &crate::i18n::ltr(version))],
            );
            // i18n: the phone's Download video page (Google Play edition): the row's title over which yt-dlp the app has built in
            let row = Row::new(crate::i18n::t("Video tools"))
                .summary(&line)
                .icon(Ico::Info);
            let _ = kit::row(ui, id.with("tools-info"), &row);
        } else {
            let names: Vec<String> = [ytdlp.as_ref().map(|y| format!("yt-dlp {}", y.version))]
                .into_iter()
                .flatten()
                .chain(ffmpeg.as_ref().map(|_| "ffmpeg".to_owned()))
                .collect();
            let summary = crate::i18n::ltr(&names.join(" · "));
            // i18n: the phone's Download video page: the row that opens where MDM takes yt-dlp and ffmpeg from
            let row = Row::new(crate::i18n::t("Helpers"))
                .summary(&summary)
                .icon(Ico::Gear)
                .trailing(Trailing::Chevron);
            if kit::row(ui, id.with("helpers"), &row).clicked() {
                self.open_helpers();
            }
        }
        if let Some(why) = why {
            kit::paragraph(
                ui,
                why,
                Type::BodyMedium.font(),
                t.on_surface_variant,
                12.0,
                0.0,
            );
        }
    }

    /// The status under Look up: a helper installing or missing (with its Install button), the
    /// look-up's error (wrapped whole, with what to do), YouTube's runtime note, ffmpeg's note
    /// for the better qualities, FLAC's honest word.
    fn phone_status(
        &mut self,
        ui: &mut Ui,
        rt: &tokio::runtime::Handle,
        dir: &Option<PathBuf>,
        ytdlp: &Option<mdm_tools::Installed>,
        ffmpeg: &Option<mdm_tools::Installed>,
    ) {
        let t = kit::tones();
        let id = egui::Id::unique("video-phone-status");
        let installing = self.install.as_ref().map(|(t, _)| *t);
        let offer = self.offer(dir, ytdlp, ffmpeg);
        if let Some(tool) = installing {
            let msg = match tool {
                Tool::YtDlp => crate::i18n::t("Downloading and verifying yt-dlp..."),
                Tool::Ffmpeg => crate::i18n::t("Downloading and verifying ffmpeg (about 7 MB)..."),
                Tool::JsRuntime => {
                    crate::i18n::t("Downloading and verifying Node.js (40 to 60 MB)...")
                }
                // Windows 7's only, never on a phone.
                Tool::WindowsUpdate => "",
            };
            // How far it has come: "4.2 MB of 23.1 MB", and a bar, once the size is known.
            let got = self
                .install_progress
                .got
                .load(std::sync::atomic::Ordering::Relaxed);
            let total = self
                .install_progress
                .total
                .load(std::sync::atomic::Ordering::Relaxed);
            let summary = (total > 0).then(|| {
                crate::i18n::ltr(&crate::i18n::fmt(
                    // i18n: the phone's Download video page while a helper downloads: how much of it came; {got} and {total} are sizes ("4.2 MB")
                    crate::i18n::t("{got} of {total}"),
                    &[
                        ("got", &crate::dialogs::dialog_size(got)),
                        ("total", &crate::dialogs::dialog_size(total)),
                    ],
                ))
            });
            let mut row = Row::new(msg).trailing(Trailing::Busy);
            if let Some(s) = &summary {
                row = row.summary(s);
            }
            let r = kit::row(ui, id.with("installing"), &row);
            if let Some(f) = self.install_progress.fraction() {
                let (bar, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 12.0),
                    egui::Sense::hover(),
                );
                let b = egui::Rect::from_min_size(
                    egui::pos2(bar.min.x + kit::dp::MARGIN, bar.min.y + 4.0),
                    egui::vec2(bar.width() - 2.0 * kit::dp::MARGIN, 4.0),
                );
                kit::progress(ui, b, f.clamp(0.0, 1.0), t.primary, t.progress_track);
            }
            let _ = r;
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
            return;
        }
        if let Some(e) = self.error.clone() {
            kit::paragraph(ui, &e, Type::BodyMedium.font(), t.error, 8.0, 4.0);
            // A helper's install that failed: Try again, here.
            if let Some(tool) = self.install_failed
                && kit::wide_button(
                    ui,
                    id.with("install-again"),
                    crate::i18n::t("Try again"),
                    kit::Style::Tonal,
                    true,
                    false,
                )
                .clicked()
                && let Some(dir) = dir.clone()
            {
                self.install(tool, dir, rt, ui.ctx());
                return;
            }
            #[cfg(target_os = "android")]
            self.phone_sign_in(ui, id);
            return;
        }
        if self.runtime_note() {
            kit::paragraph(
                ui,
                js_runtime_note(),
                Type::BodyMedium.font(),
                t.error,
                8.0,
                0.0,
            );
            if kit::wide_button(
                ui,
                id.with("runtime-help"),
                // i18n: link after the note that YouTube needs a JavaScript runtime: opens the help page that says how to install Node.js or Deno
                crate::i18n::t("How to install one"),
                kit::Style::Text,
                true,
                false,
            )
            .clicked()
            {
                crate::help::open_page(JS_RUNTIME_HELP);
            }
        }
        let merge_note = self
            .video
            .as_ref()
            .is_some_and(|(v, _)| ffmpeg.is_none() && mdm_tools::resolve::needs_merging(v));
        let flac = self
            .video
            .as_ref()
            .and_then(|(_, c)| c.get(self.chosen))
            .is_some_and(|c| c.selector == mdm_tools::resolve::FLAC);
        if let Some((tool, label, msg)) = offer
            && (self.video.is_none() || merge_note || tool == Tool::JsRuntime)
            && self.lookup.is_none()
        {
            kit::paragraph(
                ui,
                msg,
                Type::BodyMedium.font(),
                t.on_surface_variant,
                8.0,
                0.0,
            );
            if !label.is_empty()
                && kit::wide_button(
                    ui,
                    id.with(("install", label)),
                    crate::i18n::t(label),
                    kit::Style::Tonal,
                    true,
                    false,
                )
                .clicked()
                && let Some(dir) = dir.clone()
            {
                self.install(tool, dir, rt, ui.ctx());
            }
        } else if flac && !self.runtime_note() {
            kit::paragraph(
                ui,
                // i18n: a note in Download video while FLAC is chosen: FLAC keeps the site's (already lossy) sound exactly, it can't make it better, the file is only bigger
                crate::i18n::t(
                    "FLAC keeps the sound exactly, but it can't add quality the site's sound doesn't have: the file is only bigger.",
                ),
                Type::BodyMedium.font(),
                t.on_surface_variant,
                8.0,
                0.0,
            );
        }
    }

    /// The video's card: its still (its length on it), its name (two lines) and its site.
    fn phone_card(&self, ui: &mut Ui, v: &Video) {
        let t = kit::tones();
        let w = ui.available_width();
        let text_x = kit::dp::MARGIN + THUMB_W + 16.0;
        let text_w = (w - text_x - kit::dp::MARGIN).max(40.0);
        let name = crate::i18n::isolate(&v.title);
        let name_g = kit::layout(ui, &name, Type::TitleMedium.font(), t.on_surface, text_w, 0);
        let site = url::Url::parse(self.looked_up.trim())
            .ok()
            .and_then(|u| {
                u.host_str()
                    .map(|h| h.trim_start_matches("www.").to_owned())
            })
            .unwrap_or_default();
        let line_g = kit::layout(
            ui,
            &crate::i18n::ltr(&site),
            Type::BodyMedium.font(),
            t.on_surface_variant,
            text_w,
            1,
        );
        let text_h = name_g.size().y + 4.0 + line_g.size().y;
        let h = THUMB_H.max(text_h) + 24.0;
        let (card, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
        crate::winui::expose(&resp, egui::Role::Label, &v.title, true, None);
        let tile = kit::from_start(
            kit::start_x(card, kit::dp::MARGIN),
            card.min.y + 12.0,
            THUMB_W,
            THUMB_H,
        );
        match &self.thumb {
            Some(tex) => {
                let [iw, ih] = tex.size().map(|v| v.max(1) as f32);
                let (a, b) = (iw / ih, THUMB_W / THUMB_H);
                let uv = if a > b {
                    let k = b / a;
                    egui::Rect::from_min_max(
                        egui::pos2((1.0 - k) / 2.0, 0.0),
                        egui::pos2((1.0 + k) / 2.0, 1.0),
                    )
                } else {
                    let k = a / b;
                    egui::Rect::from_min_max(
                        egui::pos2(0.0, (1.0 - k) / 2.0),
                        egui::pos2(1.0, (1.0 + k) / 2.0),
                    )
                };
                egui::Image::new(egui::load::SizedTexture::from_handle(tex))
                    .uv(uv)
                    .corner_radius(8.0)
                    .paint_at(ui, tile);
            }
            None => {
                ui.painter().rect_filled(tile, 8.0, t.container_high);
                crate::app::phone::icon(
                    ui.painter(),
                    tile.center(),
                    28.0,
                    Ico::Play,
                    t.on_surface_variant,
                    1.8,
                );
            }
        }
        if let Some(secs) = whole_seconds(v.duration) {
            let g = kit::label_galley(
                ui,
                &kit::time_text(secs),
                Type::LabelSmall.font_capped(1.3),
                egui::Color32::WHITE,
                THUMB_W,
            );
            let gs = g.size();
            let chip = egui::Rect::from_min_size(
                tile.max - egui::vec2(gs.x + 8.0 + 4.0, gs.y + 2.0 + 4.0),
                egui::vec2(gs.x + 8.0, gs.y + 2.0),
            );
            ui.painter()
                .rect_filled(chip, 4.0, egui::Color32::from_black_alpha(190));
            ui.painter()
                .galley(chip.min + egui::vec2(4.0, 1.0), g, egui::Color32::WHITE);
        }
        let tx = kit::start_x(card, text_x);
        let nh = name_g.size().y;
        kit::draw_from_start(ui, name_g, tx, card.min.y + 12.0);
        kit::draw_from_start(ui, line_g, tx, card.min.y + 12.0 + nh + 4.0);
    }

    /// Save to: the Video folder, the Music one (a sound alone goes there), or another typed.
    fn open_save_to(&mut self) {
        let mut options = vec![crate::i18n::fmt(
            // i18n: the phone's Download video page, Save to: the Video category's folder; {folder} where it is
            crate::i18n::t("Video: {folder}"),
            &[("folder", &shown_folder(&self.video_dir))],
        )];
        if let Some(m) = &self.music_dir {
            options.push(crate::i18n::fmt(
                // i18n: the phone's Download video page, Save to: the Music category's folder; {folder} where it is
                crate::i18n::t("Music: {folder}"),
                &[("folder", &shown_folder(m))],
            ));
        }
        // i18n: the phone's Download video page, Save to: another folder, chosen in Android's folder picker
        options.push(crate::i18n::t("Another folder...").to_owned());
        let chosen = if self.folder == self.video_dir {
            Some(0)
        } else if self.music_dir.as_deref() == Some(self.folder.as_str()) {
            Some(1)
        } else {
            None
        };
        self.phone_ui.dialog = Some((
            Pick::SaveTo,
            Dialog::choice(crate::i18n::t("Save to"), options, chosen),
        ));
    }

    /// Sound (a video whose sound comes in several languages), Subtitles and "Put them into the
    /// video".
    fn phone_sound_and_subs(&mut self, ui: &mut Ui, id: egui::Id, ffmpeg: bool) {
        if self.sound_row() > 0.0 {
            let items: Vec<String> = self
                .sound_langs
                .iter()
                .map(|l| sound_language_name(&l.code, l.original))
                .collect();
            let pick = self.sound_pick.min(items.len().saturating_sub(1));
            let row = Row::new(crate::i18n::t("Sound"))
                .summary(items.get(pick).map_or("", String::as_str))
                .icon(Ico::Language)
                .trailing(Trailing::Chevron);
            if kit::row(ui, id.with("sound"), &row).clicked() {
                self.phone_ui.dialog = Some((
                    Pick::Sound,
                    Dialog::choice(crate::i18n::t("Sound"), items, Some(pick)),
                ));
            }
        }
        let choice = self
            .video
            .as_ref()
            .and_then(|(_, c)| c.get(self.chosen))
            .cloned();
        let audio = choice.as_ref().is_some_and(mdm_tools::resolve::is_audio);
        let picture = self.thumbnail_only();
        let on = !self.subs.is_empty() && !audio && !picture && !self.part_on;
        let items = sub_items(&self.subs, self.video.is_some(), self.offers_all());
        let pick = if on { self.sub_pick } else { 0 };
        let shown = items
            .get(pick.min(items.len().saturating_sub(1)))
            .cloned()
            .unwrap_or_default();
        let why = if self.video.is_none() || on {
            None
        } else if picture {
            Some(crate::i18n::t(THUMBNAIL_ALONE))
        } else if self.part_on {
            Some(crate::i18n::t(
                "A part is saved without the video's chapters and subtitles",
            ))
        } else if audio {
            // i18n: the phone's Download video page: why Subtitles can't be chosen: the quality chosen is the sound alone
            Some(crate::i18n::t("A sound alone has no subtitles"))
        } else {
            // i18n: the phone's Download video page: why Subtitles can't be chosen: the video has none
            Some(crate::i18n::t("This video has no subtitles"))
        };
        let row = Row::new(crate::i18n::t("Subtitles"))
            .summary(why.unwrap_or(&shown))
            .trailing(Trailing::Chevron)
            .enabled(on);
        if kit::row(ui, id.with("subs"), &row).clicked() {
            self.phone_ui.dialog = Some((
                Pick::Subtitles,
                Dialog::choice(crate::i18n::t("Subtitles"), items, Some(pick)),
            ));
        }
        let chosen = on && self.sub_pick > 0;
        if chosen {
            let holds = choice
                .as_ref()
                .is_some_and(mdm_tools::resolve::holds_subtitles);
            let can = ffmpeg && holds;
            let why = if !ffmpeg {
                Some(crate::i18n::t("This needs ffmpeg"))
            } else if !holds {
                Some(crate::i18n::t("Only MP4 and MKV videos can hold subtitles"))
            } else {
                None
            };
            let row = Row::new(crate::i18n::t("Put them into the video"))
                .summary(why.unwrap_or_default())
                .trailing(Trailing::Switch(self.embed && can))
                .enabled(can);
            if kit::row(ui, id.with("embed"), &row).clicked() && can {
                kit::haptic();
                self.embed = !self.embed;
            }
        }
    }

    /// Only a part: its switch, From and To (each picked in the time sheet), Quick or Exact cut,
    /// and the part's size, about; greyed with the window's reasons.
    fn phone_part(&mut self, ui: &mut Ui, id: egui::Id, ffmpeg: bool) {
        let duration = self.video.as_ref().and_then(|(v, _)| v.duration);
        let length = mdm_tools::part::length(duration);
        let looked = self.video.as_ref().is_some_and(|(_, c)| !c.is_empty());
        let picture = self.thumbnail_only();
        let can = ffmpeg && looked && length.is_some() && !picture;
        let why = if !looked {
            None
        } else if picture {
            Some(crate::i18n::t(THUMBNAIL_ALONE))
        } else if !ffmpeg {
            Some(crate::i18n::t("This needs ffmpeg"))
        } else if length.is_none() {
            Some(crate::i18n::t(
                "The site doesn't say how long this video is",
            ))
        } else {
            None
        };
        let active = can && self.part_on;
        let size = match (active, self.part()) {
            (true, Ok(Some(part))) => self
                .video
                .as_ref()
                .and_then(|(_, c)| c.get(self.chosen))
                .and_then(|c| part.estimate(c.size, duration))
                .map(|bytes| {
                    crate::i18n::fmt(
                        crate::i18n::t("about {size}"),
                        &[("size", &crate::dialogs::dialog_size(bytes))],
                    )
                }),
            _ => None,
        };
        let summary = why.map(str::to_owned).or(size).unwrap_or_default();
        let row = Row::new(crate::i18n::t("Only a part"))
            .summary(&summary)
            .icon(Ico::Clock)
            .trailing(Trailing::Switch(active))
            .enabled(can);
        if kit::row(ui, id.with("part"), &row).clicked() && can {
            kit::haptic();
            self.part_on = !self.part_on;
            // The whole video at first.
            if self.part_on
                && self.part_from.trim().is_empty()
                && self.part_to.trim().is_empty()
                && let Some(l) = length
            {
                self.part_from = kit::time_text(0);
                self.part_to = kit::time_text(l);
            }
            self.name_for_part();
        }
        if !active {
            return;
        }
        let total = length.unwrap_or(0) as u32;
        let from = mdm_tools::part::parse_time(&self.part_from);
        let to = mdm_tools::part::parse_time(&self.part_to);
        // i18n: the phone's Download video page, Only a part: where the part starts
        let from_t = crate::i18n::t("From");
        // i18n: the phone's Download video page, Only a part: where the part ends
        let to_t = crate::i18n::t("To");
        for (k, (title, at)) in [(from_t, from), (to_t, to)].into_iter().enumerate() {
            let shown = crate::i18n::ltr(&kit::time_text(at.unwrap_or(0)));
            let row = Row::new(title).trailing(Trailing::Value(&shown));
            if kit::row(ui, id.with(("part-time", k)), &row).clicked() {
                let secs = at.unwrap_or(if k == 0 { 0 } else { total });
                self.phone_ui.time = Some((
                    k == 1,
                    kit::TimePick {
                        title: title.to_owned(),
                        secs,
                        length: total,
                    },
                ));
            }
        }
        let quick = crate::i18n::t("Quick cut, at keyframes");
        let exact = crate::i18n::t("Exact cut, encoded again");
        // i18n: the phone's Download video page, Only a part: how the part is cut (quick or exact)
        let row = Row::new(crate::i18n::t("Cut"))
            .summary(if self.part_exact { exact } else { quick })
            .trailing(Trailing::Chevron);
        if kit::row(ui, id.with("cut"), &row).clicked() {
            self.phone_ui.dialog = Some((
                Pick::Cut,
                Dialog::choice(
                    crate::i18n::t("Cut"),
                    vec![quick.to_owned(), exact.to_owned()],
                    Some(usize::from(self.part_exact)),
                ),
            ));
        }
        self.name_for_part();
    }

    /// Embed chapters, Split into chapters and the thumbnail as a sound's cover.
    fn phone_chapters_and_cover(&mut self, ui: &mut Ui, id: egui::Id, ffmpeg: bool) {
        let converts = match &self.list {
            Some(list) => list.converts(),
            None => self
                .video
                .as_ref()
                .and_then(|(_, c)| c.get(self.chosen))
                .is_some_and(|c| mdm_tools::resolve::audio_conversion(&c.selector).is_some()),
        };
        // A part only while there is a video to cut (a failed look-up leaves the switch on).
        let part = self.part_on && self.list.is_none() && self.video.is_some();
        let can = ffmpeg && !converts && !part;
        let why = if !ffmpeg {
            Some(crate::i18n::t("This needs ffmpeg"))
        } else if converts {
            Some(crate::i18n::t(
                "MP3, Opus and FLAC files are saved without chapters",
            ))
        } else if part {
            Some(crate::i18n::t(
                "A part is saved without the video's chapters and subtitles",
            ))
        } else {
            None
        };
        let row = Row::new(crate::i18n::t("Embed chapters"))
            .summary(why.unwrap_or_default())
            .trailing(Trailing::Switch(self.chapters && can))
            .enabled(can);
        if kit::row(ui, id.with("chapters"), &row).clicked() && can {
            kit::haptic();
            self.chapters = !self.chapters;
        }
        let can_split = ffmpeg && !part;
        let why = if !ffmpeg {
            Some(crate::i18n::t("This needs ffmpeg"))
        } else if part {
            Some(crate::i18n::t(
                "A part is saved without the video's chapters and subtitles",
            ))
        } else {
            None
        };
        let row = Row::new(crate::i18n::t("Split into chapters"))
            .summary(why.unwrap_or_default())
            .trailing(Trailing::Switch(self.split_chapters && can_split))
            .enabled(can_split);
        if kit::row(ui, id.with("split"), &row).clicked() && can_split {
            kit::haptic();
            self.split_chapters = !self.split_chapters;
        }
        let (sound, holds) = match &self.list {
            Some(list) => (
                list.sound_only(),
                mdm_tools::cover::holds_cover(list.sound_ext()),
            ),
            None => self
                .video
                .as_ref()
                .and_then(|(_, c)| c.get(self.chosen))
                .map_or((false, false), |c| {
                    (
                        mdm_tools::resolve::is_audio(c),
                        mdm_tools::cover::holds_cover(&c.ext),
                    )
                }),
        };
        let can = ffmpeg && sound && holds;
        let why = if !ffmpeg {
            Some(crate::i18n::t("This needs ffmpeg"))
        } else if !sound {
            Some(crate::i18n::t(
                "Only an audio file gets a cover: a video is saved as it is",
            ))
        } else if !holds {
            Some(crate::i18n::t(
                "A WebM file can't hold a cover: choose M4A, MP3, Opus or FLAC",
            ))
        } else {
            None
        };
        let row = Row::new(crate::i18n::t(
            "Put the video's thumbnail in the audio file as its cover",
        ))
        .summary(why.unwrap_or_default())
        .trailing(Trailing::Switch(self.cover && can))
        .enabled(can);
        if kit::row(ui, id.with("cover"), &row).clicked() && can {
            kit::haptic();
            self.cover = !self.cover;
        }
    }

    /// A playlist's or a channel's videos: what is listed (and still listing), the quality for
    /// all of them, and a switch row for each video.
    fn phone_playlist(&mut self, ui: &mut Ui, merge: bool) {
        let Some(list) = &mut self.list else {
            return;
        };
        let id = egui::Id::unique("video-phone-playlist");
        let (labels, pick) = list.phone_take(ui.ctx(), merge);
        let row = Row::new(crate::i18n::t("Quality"))
            .summary(labels.get(pick).map_or("", String::as_str))
            .icon(Ico::Sliders)
            .trailing(Trailing::Chevron);
        if kit::row(ui, id.with("quality"), &row).clicked() {
            self.phone_ui.dialog = Some((
                Pick::PlaylistQuality,
                Dialog::choice(crate::i18n::t("Quality"), labels, Some(pick)),
            ));
        }
        if let Some(list) = &mut self.list {
            list.phone_rows(ui, id);
        }
    }

    /// The dialogs and the time sheet over the page, and what they chose.
    fn phone_dialogs(&mut self, ctx: &egui::Context) {
        let id = egui::Id::unique("video-phone-dialog");
        if let Some((to, pick)) = &mut self.phone_ui.time {
            let to = *to;
            match kit::time_sheet(ctx, id.with("time"), pick) {
                kit::TimeOut::Open => {}
                kit::TimeOut::Cancelled => self.phone_ui.time = None,
                kit::TimeOut::Set(secs) => {
                    let text = kit::time_text(secs);
                    if to {
                        self.part_to = text;
                    } else {
                        self.part_from = text;
                    }
                    self.phone_ui.time = None;
                    self.name_for_part();
                }
            }
        }
        let Some((what, d)) = &mut self.phone_ui.dialog else {
            return;
        };
        let what = *what;
        let out = kit::dialog(ctx, id.with(("d", what as u8)), d);
        // Back cancels the dialog, not the page.
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.phone_ui.dialog = None;
            return;
        }
        match out {
            DialogOut::Open => {}
            DialogOut::Cancelled | DialogOut::Confirmed => self.phone_ui.dialog = None,
            DialogOut::Chose(i) => {
                self.phone_ui.dialog = None;
                match what {
                    Pick::SaveTo => {
                        let music = self.music_dir.clone();
                        match (i, music) {
                            (0, _) => self.folder = self.video_dir.clone(),
                            (1, Some(m)) => self.folder = m,
                            _ => {
                                // Android's folder picker.
                                let from = self.folder.clone();
                                winui::start_pick(ctx, "video-folder", move || {
                                    rfd::FileDialog::new().set_directory(from).pick_folder()
                                });
                            }
                        }
                    }
                    Pick::Sound => self.choose_sound(i),
                    Pick::Subtitles => self.sub_pick = i,
                    Pick::Cut => self.part_exact = i == 1,
                    Pick::PlaylistQuality => {
                        let merge = self.tools.as_ref().is_some_and(|t| t.2.is_some());
                        if let Some(l) = &mut self.list {
                            l.phone_pick(i, merge);
                        }
                    }
                }
                if what == Pick::Subtitles || what == Pick::Sound {
                    self.name_from_choice();
                }
            }
            DialogOut::Text(_) => self.phone_ui.dialog = None,
        }
    }

    /// The question before a playlist adds many downloads: `Some(start_now)` once answered Yes.
    fn phone_many(&mut self, ctx: &egui::Context) -> Option<bool> {
        let (now, d) = self.phone_ui.many.as_mut()?;
        let now = *now;
        let id = egui::Id::unique("video-phone-many");
        let out = kit::dialog(ctx, id, d);
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.phone_ui.many = None;
            return None;
        }
        match out {
            DialogOut::Confirmed => {
                self.phone_ui.many = None;
                Some(now)
            }
            DialogOut::Open => None,
            _ => {
                self.phone_ui.many = None;
                None
            }
        }
    }
}

#[cfg(target_os = "android")]
impl VideoDialog {
    /// Under a look-up's error that asked for a sign-in: Sign in with MDM's browser (the page
    /// opened there, in a normal tab); once it is, "Signed in, try again" takes that site's
    /// cookies (signin.rs) and looks the page up again with them. MDM never asks for a password.
    fn phone_sign_in(&mut self, ui: &mut Ui, id: egui::Id) {
        let t = kit::tones();
        if !self.phone_ui.sign_in_error {
            return;
        }
        let page = self.page.trim().to_owned();
        let Some(site) = crate::signin::site(&page) else {
            return;
        };
        match self.phone_ui.signing.clone() {
            None => {
                if kit::wide_button(
                    ui,
                    id.with("sign-in"),
                    // i18n: the phone's Download video page, under "this site lets only signed-in viewers have this video": opens the site in MDM's own browser to sign in there
                    crate::i18n::t("Sign in with MDM's browser"),
                    kit::Style::Primary,
                    true,
                    false,
                )
                .clicked()
                {
                    kit::haptic();
                    crate::phonebrowser::open(Some(&page), crate::phonebrowser::Entry::Push);
                    self.phone_ui.signing = Some(site);
                }
            }
            Some(site) => {
                let words = crate::i18n::fmt(
                    // i18n: the phone's Download video page while the user signs in to a site in MDM's browser; {site} the site (instagram.com). MDM never sees the password
                    crate::i18n::t(
                        "Sign in to {site} in MDM's browser, then come back and tap Signed in, try again. MDM takes only that site's cookies, never your password.",
                    ),
                    &[("site", &crate::i18n::ltr(&site))],
                );
                kit::paragraph(
                    ui,
                    &words,
                    Type::BodyMedium.font(),
                    t.on_surface_variant,
                    8.0,
                    0.0,
                );
                if kit::wide_button(
                    ui,
                    id.with("signed-in"),
                    // i18n: the phone's Download video page: the user signed in to the site in MDM's browser; the page is looked up again with that sign-in
                    crate::i18n::t("Signed in, try again"),
                    kit::Style::Primary,
                    true,
                    false,
                )
                .clicked()
                {
                    kit::haptic();
                    self.take_sign_in(&page, &site);
                }
                if kit::wide_button(
                    ui,
                    id.with("browser-again"),
                    // i18n: the phone's Download video page: opens the site in MDM's browser again, to sign in
                    crate::i18n::t("Open the browser again"),
                    kit::Style::Text,
                    true,
                    false,
                )
                .clicked()
                {
                    crate::phonebrowser::open(Some(&page), crate::phonebrowser::Entry::Push);
                }
            }
        }
    }

    /// "Signed in, try again": the browser's cookies for the page's site kept (signin.rs), then
    /// the page looked up again with them; without any, the error says to sign in first.
    fn take_sign_in(&mut self, page: &str, site: &str) {
        let header = crate::android::browser_call("cookies", Some(page), None)
            .ok()
            .flatten()
            .unwrap_or_default();
        match crate::signin::save(page, &header) {
            Ok(n) if n > 0 => {
                tracing::info!("signed in to {site} in MDM's browser: {n} cookies kept for it");
                self.phone_ui.signing = None;
                self.phone_ui.sign_in_error = false;
                self.error = None;
                // Looked up again at once (the page's frame starts it), with the cookies.
                self.looked_up.clear();
                self.auto_look = true;
            }
            Ok(_) => {
                self.error = Some(crate::i18n::fmt(
                    // i18n: the phone's Download video page: "Signed in, try again" found no sign-in for the site in MDM's browser; {site} the site
                    crate::i18n::t(
                        "MDM's browser isn't signed in to {site} yet. Sign in there, then tap Signed in, try again.",
                    ),
                    &[("site", &crate::i18n::ltr(site))],
                ));
            }
            Err(e) => {
                tracing::warn!("the sign-in's cookies weren't kept: {e}");
                self.error = Some(e.to_string());
            }
        }
    }

    /// Before a look-up on a phone: the cookies kept for the page's site (signed in to in MDM's
    /// browser) go with it and its download, as the desktop's add-on passes a page's on, unless
    /// the page came with cookies of its own or from a private tab.
    pub(super) fn use_sign_in(&mut self) {
        let mut c = self.context();
        if c.private
            || !c.cookie_jar.is_empty()
            || c.cookies.as_deref().is_some_and(|s| !s.is_empty())
        {
            return;
        }
        let jar = crate::signin::load(self.page.trim());
        if jar.is_empty() {
            return;
        }
        c.cookie_jar = jar;
        self.context = c;
        self.from_browser = self.page.trim().to_owned();
    }
}
