//! The full edition's updater on Android, where the app meets it (android/selfupdate.rs has what it
//! does): the Updates page, the notice over the downloads, and what the app does for an install.
//! Not in the Google Play edition (build.rs `self_update`).

use super::*;
use crate::android::selfupdate::{Act, Paused, Stage};
use crate::app::phone::Ico;
use crate::phonekit::{self as kit, Row, Trailing};
use egui::{Ui, pos2, vec2};

impl App {
    /// The updater's tick, in the app's own.
    pub(crate) fn self_update_tick(&mut self, ctx: &egui::Context) {
        let running = self.background_busy();
        let away = matches!(self.self_update.stage(), Stage::Allowing(_));
        let act = self.self_update.tick(&self.rt, ctx, running);
        if away && !matches!(self.self_update.stage(), Stage::Allowing(_)) {
            // Back in the same process: nothing to go on with at the next start.
            let _ = crate::interrupted::take();
            let _ = crate::interrupted::take_queues();
        }
        match act {
            None => {}
            Some(Act::Pause) => {
                let paused = Paused {
                    ids: self
                        .items
                        .iter()
                        .filter(|i| i.live.is_some())
                        .map(|i| i.id)
                        .collect(),
                    queues: self
                        .queues
                        .iter()
                        .filter(|q| q.running)
                        .map(|q| q.name.clone())
                        .collect(),
                };
                tracing::info!(
                    "the update: {} download(s) and {} queue(s) paused for it",
                    paused.ids.len(),
                    paused.queues.len()
                );
                // Kept before they stop: whatever ends the app next, they go on.
                self.self_update.paused(paused);
                self.stop_all();
                ctx.request_repaint();
            }
            Some(Act::Install) => {
                self.dirty = true;
                #[cfg(target_os = "android")]
                self.flush_background();
                self.self_update.install();
                ctx.request_repaint();
            }
            Some(Act::Resume(p)) => {
                tracing::info!("the update is over: {} download(s) go on", p.ids.len());
                self.resume_queues(&p.queues);
                self.resume_interrupted(&p.ids);
                ctx.request_repaint();
            }
            Some(Act::Show) => self.show_self_update(),
            Some(Act::Updated(version)) => {
                self.phone_snack = Some(kit::Snack::new(
                    crate::android::selfupdate::updated_text(&version),
                    None,
                    Vec::new(),
                ));
                ctx.request_repaint();
            }
        }
    }

    /// One of the page's two buttons.
    fn self_update_press(&mut self, main: bool) {
        if main {
            self.self_update.main();
        } else {
            self.self_update.second();
        }
        if matches!(self.self_update.stage(), Stage::Allowing(_)) {
            // Android may end the app as the person allows it: what runs goes on after that.
            crate::interrupted::note_running();
            let queues: Vec<String> = self
                .queues
                .iter()
                .filter(|q| q.running)
                .map(|q| q.name.clone())
                .collect();
            crate::interrupted::note_queues(&queues);
        }
    }

    /// The Updates page, over what is open.
    fn show_self_update(&mut self) {
        let open = self.phone_pages.iter().any(|p| {
            matches!(p, phone::PhonePage::System(s)
                if matches!(**s, phonesystem::SystemPage::Updates(_)))
        });
        if !open {
            self.phone_open(phone::PhonePage::System(Box::new(
                phonesystem::SystemPage::Updates(phonesystem::UpdatesPage::new()),
            )));
        }
    }

    /// The notice over the downloads: a newer version is out. The height it takes at `at`.
    pub(crate) fn self_update_notice(&mut self, ui: &mut Ui, at: egui::Rect) -> f32 {
        let Some(version) = self.self_update.notice().map(crate::i18n::ltr) else {
            return 0.0;
        };
        let (h, out) = kit::notice(
            ui,
            at,
            egui::Id::unique("phone-notice-update"),
            Ico::Download,
            &crate::i18n::fmt(
                crate::i18n::tc("updater", "Version {version} is available"),
                &[("version", &version)],
            ),
            // i18n: Android's updater: the notice's button, which opens the page of the new version
            Some(crate::i18n::tc("updater", "See the update")),
            true,
        );
        match out {
            kit::NoticeOut::Action => self.show_self_update(),
            kit::NoticeOut::Dismissed => self.self_update.later(),
            kit::NoticeOut::None => {}
        }
        h
    }

    /// A test's words for the updater (the debug build's `show:update-…`): its feed's address,
    /// or a press of one of the page's two buttons, whose places change with the language. Only
    /// a debuggable build on a feed of its own takes them.
    pub(crate) fn self_update_test(&mut self, what: &str, arg: &str) {
        match what {
            "update-feed" => {
                let taken = self.self_update.set_test_feed(arg);
                tracing::info!(
                    "a test's update feed: {}",
                    if taken { "taken" } else { "refused" }
                );
            }
            _ if self.self_update.test_feed().is_none() => {}
            "update-main" => self.self_update_press(true),
            "update-second" => self.self_update_press(false),
            // The automatic check, now: its notice over the downloads.
            "update-auto" => self.update_checked_this_run = None,
            _ => {}
        }
    }

    /// The Updates page in `full`; true when it closes. The update goes on without it.
    pub(crate) fn phone_self_update(
        &mut self,
        ui: &mut Ui,
        full: egui::Rect,
        p: &mut phonesystem::UpdatesPage,
    ) -> bool {
        let ctx = ui.ctx().clone();
        let t = kit::tones();
        if let Some(r) = p.slot.as_ref().and_then(|s| s.lock().ok()?.take()) {
            match &r {
                Ok(crate::help::Found::Newer(rel)) => {
                    self.self_update.found(rel, false);
                }
                Ok(crate::help::Found::Latest) => self.self_update.nothing_newer(),
                Err(_) => {}
            }
            p.result = Some(r);
            p.slot = None;
        }
        let version = crate::i18n::ltr(crate::help::shown_version());
        let from_play = self.self_update.from_play();
        let face = self.self_update.face().filter(|_| !from_play);
        // Each opening asks, unless an update is under way; what was offered shows meanwhile.
        if *self.self_update.stage() == Stage::Idle
            && !from_play
            && p.result.is_none()
            && p.slot.is_none()
        {
            p.slot = Some(crate::help::check_from(
                &self.rt,
                &ctx,
                self.self_update.test_feed(),
            ));
        }
        let ids = egui::Id::unique("phone-self-update");
        let foot_h = face
            .as_ref()
            .filter(|f| f.second.is_some() || f.main.is_some())
            .map_or(0.0, |_| kit::footer_pair_h(&ctx, ids));
        let foot = egui::Rect::from_min_max(pos2(full.min.x, full.max.y - foot_h), full.max);
        let page = egui::Rect::from_min_max(full.min, pos2(full.max.x, foot.min.y));
        let mut again = false;
        let mut skip = false;
        let mut stop = false;
        let mut open: Option<String> = None;
        let mut auto = self.settings.update_check;
        let (_, bar) = Self::system_frame(
            ui,
            page,
            "updates",
            crate::i18n::t("Check for updates"),
            &[],
            |ui| {
                let Some(f) = &face else {
                    let have = crate::i18n::fmt(
                        crate::i18n::t("You have version {version}."),
                        &[("version", &version)],
                    );
                    if from_play {
                        let r = Row::new(crate::i18n::t("Updates come from Google Play"))
                            .summary(&have)
                            .icon(Ico::Download);
                        let _ = kit::row(ui, ids.with("play"), &r);
                        return;
                    }
                    let (line, summary, trailing) = match &p.result {
                        None => (
                            crate::i18n::t("Checking for updates...").to_owned(),
                            have,
                            Trailing::Busy,
                        ),
                        Some(Ok(crate::help::Found::Latest)) => (
                            crate::i18n::fmt(
                                crate::i18n::t(
                                    "You have the latest version of Mister Download Manager ({version}).",
                                ),
                                &[("version", &version)],
                            ),
                            String::new(),
                            Trailing::None,
                        ),
                        Some(Ok(crate::help::Found::Newer(rel))) => {
                            open = Some(rel.page.clone());
                            (
                                crate::i18n::fmt(
                                    // i18n: Android's updater: the new version was published, its Android file comes a little later; {version} its number
                                    crate::i18n::tc(
                                        "updater",
                                        "Version {version} is out, but its file for Android isn't on GitHub yet. Try again later.",
                                    ),
                                    &[("version", &crate::i18n::ltr(&rel.version))],
                                ),
                                have,
                                Trailing::None,
                            )
                        }
                        Some(Err(e)) => (
                            crate::i18n::fmt(
                                crate::i18n::t("Updates could not be checked: {error}"),
                                &[("error", &phonesystem::plain_error(e))],
                            ),
                            have,
                            Trailing::None,
                        ),
                    };
                    let r = Row::new(&line)
                        .summary(&summary)
                        .icon(Ico::Download)
                        .trailing(trailing);
                    let _ = kit::row(ui, ids.with("line"), &r);
                    if matches!(p.result, Some(Err(_) | Ok(crate::help::Found::Newer(_)))) {
                        let r = Row::new(crate::i18n::t("Retry")).icon(Ico::Retry);
                        again = kit::row(ui, ids.with("retry"), &r).clicked();
                    }
                    if open.is_some() {
                        let r = Row::new(page_text())
                            .icon(Ico::Globe)
                            .trailing(Trailing::Chevron);
                        if !kit::row(ui, ids.with("page"), &r).clicked() {
                            open = None;
                        }
                    }
                    kit::divider(ui, 0.0);
                    let r = Row::new(crate::i18n::t("Check for updates at every start"))
                        .trailing(Trailing::Switch(auto));
                    if kit::row(ui, ids.with("auto"), &r).clicked() {
                        auto = !auto;
                    }
                    return;
                };
                kit::paragraph(
                    ui,
                    &f.title,
                    kit::Type::HeadlineSmall.font(),
                    t.on_surface,
                    16.0,
                    8.0,
                );
                for line in &f.lines {
                    kit::paragraph(
                        ui,
                        line,
                        kit::Type::BodyLarge.font(),
                        t.on_surface_variant,
                        8.0,
                        8.0,
                    );
                }
                if let Some(how) = f.bar {
                    let w = ui.available_width();
                    let (r, _) = ui.allocate_exact_size(vec2(w, 36.0), egui::Sense::hover());
                    let line = egui::Rect::from_center_size(
                        r.center(),
                        vec2(w - 2.0 * kit::dp::MARGIN, 4.0),
                    );
                    match how {
                        Some(far) => {
                            kit::progress(ui, line, far, t.primary, t.secondary_container);
                        }
                        None => kit::linear_busy(ui, line, t.primary, t.secondary_container),
                    }
                }
                let offer = self.self_update.offer();
                let page = offer.map(|o| o.page.clone()).filter(|p| !p.is_empty());
                match self.self_update.stage() {
                    Stage::Idle => {
                        ui.add_space(8.0);
                        if let Some(url) = page {
                            // i18n: Android's updater: opens the new version's page, with the list of changes
                            let r = Row::new(crate::i18n::tc("updater", "What's new"))
                                .icon(Ico::Info)
                                .trailing(Trailing::Chevron);
                            if kit::row(ui, ids.with("new"), &r).clicked() {
                                open = Some(url);
                            }
                        }
                        if !self.self_update.skipped() {
                            // i18n: Android's updater: this version isn't offered again; the next one is
                            let r = Row::new(crate::i18n::tc("updater", "Skip this version"))
                                .icon(Ico::Close);
                            skip = kit::row(ui, ids.with("skip"), &r).clicked();
                        }
                    }
                    Stage::Failed(_) => {
                        if let Some(url) = page {
                            let r = Row::new(page_text())
                                .icon(Ico::Globe)
                                .trailing(Trailing::Chevron);
                            if kit::row(ui, ids.with("page"), &r).clicked() {
                                open = Some(url);
                            }
                        }
                    }
                    Stage::Running => {
                        let r = Row::new(crate::i18n::t("Cancel")).icon(Ico::Close);
                        stop = kit::row(ui, ids.with("stop"), &r).clicked();
                    }
                    _ => {}
                }
            },
        );
        let mut done = bar.nav;
        if let Some(f) = &face
            && foot_h > 0.0
        {
            ui.painter().rect_filled(foot, 0.0, t.surface);
            let (second, main) = match (f.second, f.main) {
                (Some(second), Some(main)) => {
                    let style = if f.equal {
                        kit::Style::Outlined
                    } else {
                        kit::Style::Primary
                    };
                    kit::footer_pair(ui, foot, ids, second, true, main, style, true)
                }
                (Some(one), None) | (None, Some(one)) => {
                    let across = egui::Rect::from_min_max(
                        pos2(foot.min.x + kit::dp::MARGIN, foot.max.y - 56.0),
                        pos2(foot.max.x - kit::dp::MARGIN, foot.max.y - 16.0),
                    );
                    let tapped = kit::button(
                        ui,
                        across,
                        ids.with("one"),
                        one,
                        kit::Style::Outlined,
                        true,
                        false,
                    )
                    .clicked();
                    (tapped && f.second.is_some(), tapped && f.main.is_some())
                }
                (None, None) => (false, false),
            };
            if main {
                self.self_update_press(true);
                ctx.request_repaint();
            }
            if second {
                // Later leaves the page; the other stages' go back to the offer.
                done |= *self.self_update.stage() == Stage::Idle;
                self.self_update_press(false);
                ctx.request_repaint();
            }
        }
        if stop {
            self.self_update.cancel();
        }
        if skip {
            self.self_update.skip();
            done = true;
        }
        if again {
            p.result = None;
        }
        if auto != self.settings.update_check {
            self.settings.update_check = auto;
            self.dirty = true;
        }
        if let Some(url) = open {
            crate::launch::open(url);
        }
        done
    }
}

/// The row that opens a version's page.
fn page_text() -> &'static str {
    // i18n: Android's updater: opens the version's page on GitHub, where its files are
    crate::i18n::tc("updater", "Open its page on GitHub")
}
