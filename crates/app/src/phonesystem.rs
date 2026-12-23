//! The phone's queues and the app's own pages (agent D's part of the phone's rebuild): the Queues
//! tab (each queue a card: its name, what waits in it, when it runs, Start or Stop; New queue),
//! a queue's page (the Scheduler on a phone: start and stop times with Android's time picker,
//! the days, what it does when it is done, how many at once, its downloads, which can stop
//! waiting), the first start's Welcome, Help, Updates and the notices over the lists (the
//! downloads' notifications turned off, no network). Built from phonekit's parts only.

use egui::{Ui, pos2};

use super::phone::{self, Ico, PhonePage};
use super::*;
use crate::phonekit::{self as kit, Bar, Dialog, DialogOut, Nav, Row, Trailing};

/// The pages of this part, on the phone's page stack ([`PhonePage::System`]).
pub(crate) enum SystemPage {
    /// One queue, by its name (stored, as the app keeps it).
    Queue(QueuePage),
    /// The first start: what MDM does, its language, Get started.
    Welcome,
    /// Help: the guide's pages and quick answers.
    Help,
    /// Check for updates (the full edition) or where they come from (Google Play's).
    Updates(UpdatesPage),
    /// The app closed by a crash last time: what happened, a box for what the person was doing,
    /// Send on GitHub (the browser, the form filled in; nothing is sent by itself) or Don't send.
    Crash(CrashPage),
}

/// The crash report's page.
pub(crate) struct CrashPage {
    report: String,
    note: String,
}

impl SystemPage {
    /// Its name, for its entrance's animation.
    pub(crate) fn key(&self) -> String {
        match self {
            SystemPage::Queue(q) => format!("queue-{}", q.name),
            SystemPage::Welcome => "welcome".to_owned(),
            SystemPage::Help => "help".to_owned(),
            SystemPage::Updates(_) => "updates".to_owned(),
            SystemPage::Crash(_) => "crash".to_owned(),
        }
    }

    /// Back on it: true when something over it closed (it stays).
    pub(crate) fn back(&mut self) -> bool {
        match self {
            SystemPage::Queue(q) => q.dialog.take().is_some(),
            _ => false,
        }
    }
}

/// What a queue page's dialog changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum QEdit {
    Name,
    AtOnce,
    Retries,
    WhenDone,
    Delete,
    /// Stop download `id` waiting in this queue (it stays in Downloads).
    Remove(u64),
    /// The start time or the stop time typed (no Android picker: a desktop's look at it).
    #[cfg_attr(target_os = "android", allow(dead_code))]
    Time(bool),
    /// Android's Alarms & reminders, asked for once a start time is set (#2476).
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    Alarms,
}

/// A queue's page.
pub(crate) struct QueuePage {
    pub(crate) name: String,
    dialog: Option<(QEdit, Dialog)>,
}

impl QueuePage {
    pub(crate) fn new(name: &str) -> Self {
        QueuePage {
            name: name.to_owned(),
            dialog: None,
        }
    }
}

/// Check for updates' page: the check's answer, once it came.
pub(crate) struct UpdatesPage {
    pub(super) slot: Option<crate::help::Slot>,
    pub(super) result: Option<Result<crate::help::Found, String>>,
}

/// Retries a queue offers (None: until it works).
const RETRIES: [Option<u32>; 5] = [None, Some(1), Some(3), Some(5), Some(10)];

/// A queue's name as shown: a built-in one's in the interface's language.
fn shown_name(q: &Queue) -> String {
    crate::i18n::t(&q.name).to_owned()
}

/// "23:00", or "11:00 PM" where the phone's clock reads so (the interface's convention).
fn clock(t: (u8, u8, u8)) -> String {
    crate::i18n::ltr(&format!("{:02}:{:02}", t.0, t.1))
}

/// The days a schedule runs on, in words: Every day, Weekdays, Weekends, or the days' names.
fn days_text(days: &[bool; 7]) -> String {
    if days.iter().all(|d| *d) {
        // i18n: the phone's queue: the schedule runs on all seven days
        return crate::i18n::t("Every day").to_owned();
    }
    if days[1..6].iter().all(|d| *d) && !days[0] && !days[6] {
        // i18n: the phone's queue: the schedule runs Monday to Friday
        return crate::i18n::t("Weekdays").to_owned();
    }
    if days[0] && days[6] && days[1..6].iter().all(|d| !*d) {
        // i18n: the phone's queue: the schedule runs on Saturday and Sunday
        return crate::i18n::t("Weekends").to_owned();
    }
    if days.iter().all(|d| !*d) {
        // i18n: the phone's queue: no day is chosen, so the schedule never starts it
        return crate::i18n::t("No day chosen").to_owned();
    }
    // Monday first, as a week reads in most places.
    [1, 2, 3, 4, 5, 6, 0]
        .iter()
        .filter(|d| days[**d])
        .map(|d| crate::i18n::t(crate::scheduler::SHORT_DAYS[*d]).to_owned())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Whether a start time starts the queue while MDM is closed: Android's Alarms & reminders
/// allows MDM's exact alarms (#2476), from which Android lets it start its download service
/// (#2515). Elsewhere there is no such setting.
fn exact_alarms() -> bool {
    #[cfg(target_os = "android")]
    {
        crate::android::exact_alarms()
    }
    #[cfg(not(target_os = "android"))]
    {
        true
    }
}

/// Android's Alarms & reminders page for MDM.
fn ask_exact_alarms() {
    #[cfg(target_os = "android")]
    if !crate::android::ask_exact_alarms() {
        tracing::warn!("no Alarms & reminders page to open");
    }
}

/// The question once a start time is set without Alarms & reminders: why, and the way there.
fn alarms_dialog() -> Dialog {
    Dialog::confirm(
        // i18n: the phone's dialog after a queue's start time is set: title
        crate::i18n::t("Start the queue on time?"),
        // i18n: the phone's dialog after a queue's start time is set, when Android's "Alarms & reminders" doesn't allow MDM's alarms; "Alarms & reminders" is the name of Android's setting
        crate::i18n::t(
            "To start the queue at its start time while Mister Download Manager is closed, Android needs it allowed in Alarms & reminders. Without it, the queue starts by itself only while the app is open; otherwise a notice around the start time lets you start it.",
        ),
        // i18n: the phone's dialog's button: opens Android's "Alarms & reminders" setting for MDM
        crate::i18n::t("Open settings"),
        false,
    )
}

/// When a queue runs, in a line: "Starts at 23:00, every day · stops at 07:30", or "Not
/// scheduled".
fn schedule_line(q: &Queue) -> String {
    let s = &q.schedule;
    let mut parts = Vec::new();
    if let Some(t) = s.start_at {
        parts.push(crate::i18n::fmt(
            // i18n: the phone's queue card: when the queue starts by itself, "Starts at 23:00, Every day"
            crate::i18n::t("Starts at {time}, {days}"),
            &[("time", &clock(t)), ("days", &days_text(&s.days))],
        ));
    }
    if let Some(t) = s.stop_at {
        parts.push(crate::i18n::fmt(
            // i18n: the phone's queue card: when the queue stops by itself, "stops at 07:30"
            crate::i18n::t("stops at {time}"),
            &[("time", &clock(t))],
        ));
    }
    if s.start_on_startup {
        // i18n: the phone's queue card: the queue starts when the app starts
        parts.push(crate::i18n::t("starts with the app").to_owned());
    }
    if parts.is_empty() {
        // i18n: the phone's queue card: the queue has no start or stop time
        crate::i18n::t("Not scheduled").to_owned()
    } else {
        parts.join(" · ")
    }
}

/// A failure's words for a person, from the sentence the engine's error became: the system's own
/// wording ("failed to lookup address information…") becomes what happened and what to do.
/// Anything else stays as it was.
pub(crate) fn plain_error(text: &str) -> String {
    let low = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| low.contains(w));
    let offline = !online();
    if has(&[
        "lookup address",
        "no address associated",
        "name or service not known",
        "nodename nor servname",
        "temporary failure in name resolution",
        "dns error",
    ]) {
        return if offline {
            // i18n: why a download failed (phone): no network at all
            crate::i18n::t("No internet connection. It goes on when you're back online.").to_owned()
        } else {
            // i18n: why a download failed (phone): the site's name wasn't found
            crate::i18n::t("The site wasn't found. Check the address.").to_owned()
        };
    }
    if has(&["network is unreachable", "no route to host"]) || (offline && has(&["connect"])) {
        return crate::i18n::t("No internet connection. It goes on when you're back online.")
            .to_owned();
    }
    if has(&["connection refused"]) {
        // i18n: why a download failed (phone): the server refused the connection
        return crate::i18n::t(
            "The server refused the connection. It may be down: try again later.",
        )
        .to_owned();
    }
    if has(&[
        "connection reset",
        "broken pipe",
        "connection closed",
        "connection was lost",
        // The engine's words since #2730 name the server between them.
        "lost while receiving data",
        "was reset",
    ]) {
        // i18n: why a download failed (phone): the connection broke during the download
        return crate::i18n::t("The connection was cut. Try again.").to_owned();
    }
    if has(&["timed out", "did not answer in time"]) {
        // i18n: why a download failed (phone): the server didn't answer
        return crate::i18n::t("The server didn't answer in time. Try again later.").to_owned();
    }
    if cannot_resume(text) {
        // i18n: why a download failed (phone): the server can't resume it; Retry downloads it again from the start
        return crate::i18n::t(
            "This server can't resume a download. Tap Retry to download it again from the start.",
        )
        .to_owned();
    }
    if has(&["404 not found", "410 gone"]) {
        // i18n: why a download failed (phone): the server says the file doesn't exist (404)
        return crate::i18n::t("The file isn't on the server any more (404). Check the address.")
            .to_owned();
    }
    if has(&["403 forbidden"]) {
        // i18n: why a download failed (phone): the server refused access (403); the link may have expired
        return crate::i18n::t(
            "The server refused access. The link may have expired: get a new one.",
        )
        .to_owned();
    }
    for code in ["500 ", "502 ", "503 ", "504 "] {
        if low.contains(code) {
            // i18n: why a download failed (phone): the server has a problem of its own (500, 503…)
            return crate::i18n::t("The server has a problem. Try again later.").to_owned();
        }
    }
    text.to_owned()
}

/// Whether a failure's words say the server can't resume (it sends no parts of the file).
pub(crate) fn cannot_resume(text: &str) -> bool {
    let low = text.to_lowercase();
    low.contains("did not send the requested part") || low.contains("can't send parts of the file")
}

/// Whether a failure's words say the network was missing (it is tried again when it is back).
fn network_failure(text: &str) -> bool {
    let low = text.to_lowercase();
    [
        "lookup address",
        "no address associated",
        "temporary failure in name resolution",
        "network is unreachable",
        "no route to host",
        "dns error",
        "cannot connect",
    ]
    .iter()
    .any(|w| low.contains(w))
}

/// Whether the phone reaches the internet (always, off Android).
fn online() -> bool {
    #[cfg(target_os = "android")]
    {
        crate::android::online()
    }
    #[cfg(not(target_os = "android"))]
    {
        true
    }
}

/// The downloads' notifications: `on`, `ask` (not asked yet) or `off` (always `on` off Android).
fn notifications() -> &'static str {
    #[cfg(target_os = "android")]
    {
        crate::android::notifications()
    }
    #[cfg(not(target_os = "android"))]
    {
        "on"
    }
}

/// Android's settings of MDM's notifications.
fn open_notification_settings() {
    #[cfg(target_os = "android")]
    if let Err(e) = crate::android::open_with_system("notifications", "") {
        tracing::warn!("the app's notification settings: {e}");
    }
}

fn notice_off_key() -> egui::Id {
    egui::Id::unique("phone-notice-notifications-dismissed")
}

fn online_key() -> egui::Id {
    egui::Id::unique("phone-was-online")
}

impl App {
    /// Each frame of the phone's layout: the browser's bottom bar asking for one of MDM's pages,
    /// Back from Download video opened from the browser going back to it, the first download
    /// asking for notifications, and downloads that failed for want of a network tried again when
    /// it is back.
    pub(crate) fn phone_system_tick(&mut self, ctx: &egui::Context) {
        #[cfg(target_os = "android")]
        {
            if let Some(name) = crate::android::take_tab()
                && let Some(tab) = phone::Tab::named(&name)
            {
                // Over the tabs: the page asked for, nothing left over it.
                self.phone_pages.clear();
                phone::set_tab(ctx, tab);
            }
            use std::sync::atomic::Ordering;
            let seen_key = egui::Id::unique("phone-video-from-browser-seen");
            let newest_key = seen_key.with("newest");
            if crate::phonebrowser::FROM_BROWSER.load(Ordering::Relaxed) {
                let now = ctx.input(|i| i.time);
                let seen: Option<f64> = ctx.data(|d| d.get_temp(seen_key));
                // What the browser handed over is still open: Download video, Download File
                // Info's sheet, Link grabber (a page's Click'n'Load), or a question after it (a
                // duplicate's, a folder's...).
                let open = self.video_dlg.is_some()
                    || !self.file_infos.is_empty()
                    || self.grabber.is_some()
                    || self.phone_modal();
                match (open, seen) {
                    (true, _) => {
                        if seen.is_none() {
                            // The newest download before it: what it adds comes after.
                            let newest = self.items.iter().map(|i| i.id).max().unwrap_or(0);
                            ctx.data_mut(|d| d.insert_temp(newest_key, newest));
                        }
                        ctx.data_mut(|d| d.insert_temp(seen_key, now));
                    }
                    // A question it raised (the address already in the list, a folder, a
                    // queue) is answered first, in front: the page waits for it.
                    (false, Some(_)) if self.phone_modal() => {
                        ctx.request_repaint_after(std::time::Duration::from_millis(200));
                    }
                    (false, Some(_)) => {
                        // Answered (started, later, cancelled, Back): to the page again, which
                        // says what was added ("Downloading Talk.mp4"), nothing after Cancel.
                        crate::phonebrowser::FROM_BROWSER.store(false, Ordering::Relaxed);
                        let before: u64 = ctx.data(|d| d.get_temp(newest_key)).unwrap_or(u64::MAX);
                        ctx.data_mut(|d| {
                            d.remove::<f64>(seen_key);
                            d.remove::<u64>(newest_key);
                        });
                        if let Some(it) = self
                            .items
                            .iter()
                            .filter(|i| i.id > before)
                            .max_by_key(|i| i.id)
                            && let Ok(mut n) = crate::phonebrowser::NOTICE.lock()
                        {
                            let name = crate::i18n::isolate(&it.file_name);
                            *n = Some(if it.live.is_some() {
                                crate::i18n::fmt(
                                    crate::i18n::t("Downloading {name}"),
                                    &[("name", &name)],
                                )
                            } else {
                                crate::i18n::fmt(
                                    crate::i18n::t("{name} is waiting in the queue"),
                                    &[("name", &name)],
                                )
                            });
                        }
                        // Back to the page it came from: the push to Download video reversed.
                        phone::open_browser(None, phone::BrowserEntry::Return);
                    }
                    (false, None) => {
                        // Not opened (refused before it showed): nothing to go back from.
                        let since: f64 = ctx.data_mut(|d| {
                            *d.get_temp_mut_or_insert_with(seen_key.with("asked"), || now)
                        });
                        if now - since > 15.0 {
                            crate::phonebrowser::FROM_BROWSER.store(false, Ordering::Relaxed);
                            ctx.data_mut(|d| d.remove::<f64>(seen_key.with("asked")));
                        }
                    }
                }
            }
            // The first download is the moment the notification means something: asked then.
            if self.items.iter().any(|i| i.live.is_some()) {
                crate::android::ask_notifications();
            }
        }
        // The last run's crash (its report, android.rs's panic hook): asked about once.
        let crash_key = egui::Id::unique("phone-crash-weighed");
        if !ctx.data(|d| d.get_temp::<bool>(crash_key)).unwrap_or(false) {
            ctx.data_mut(|d| d.insert_temp(crash_key, true));
            if let Some(report) = crash_file().and_then(|f| std::fs::read_to_string(f).ok())
                && !report.trim().is_empty()
            {
                self.phone_open(PhonePage::System(Box::new(SystemPage::Crash(CrashPage {
                    report,
                    note: String::new(),
                }))));
            }
        }
        // The network back: what failed for want of it goes on.
        let now_online = online();
        let was: bool = ctx.data(|d| d.get_temp(online_key())).unwrap_or(true);
        ctx.data_mut(|d| d.insert_temp(online_key(), now_online));
        if now_online && !was {
            let again: Vec<u64> = self
                .items
                .iter()
                .filter(|i| {
                    i.live.is_none()
                        && i.status == model::Status::Error
                        && i.error.as_deref().is_some_and(network_failure)
                })
                .map(|i| i.id)
                .collect();
            for id in again {
                self.run(Cmd::Resume, Some(id), ctx);
            }
        }
    }

    /// The notices over a list at `at` (its width, its top): no network; the downloads'
    /// notifications turned off (Allow opens Android's settings of them; × puts it away until
    /// they are turned on and off again). The height they take.
    pub(crate) fn phone_notices(&mut self, ui: &mut Ui, at: egui::Rect) -> f32 {
        let ctx = ui.ctx().clone();
        let mut y = at.min.y;
        if !online() {
            let (h, _) = kit::notice(
                ui,
                egui::Rect::from_min_size(pos2(at.min.x, y), at.size()),
                egui::Id::unique("phone-notice-offline"),
                Ico::Globe,
                // i18n: the phone's notice over the downloads while the phone has no network
                crate::i18n::t(
                    "You're offline. Downloads wait, and go on by themselves when you're connected again.",
                ),
                None,
                false,
            );
            y += h;
        }
        #[cfg(self_update)]
        {
            y += self
                .self_update_notice(ui, egui::Rect::from_min_size(pos2(at.min.x, y), at.size()));
        }
        let state = notifications();
        let dismissed: bool = ctx.data(|d| d.get_temp(notice_off_key())).unwrap_or(false);
        if state == "on" && dismissed {
            // Turned on since: a later "off" shows the notice again.
            ctx.data_mut(|d| d.insert_temp(notice_off_key(), false));
        }
        if state == "off" && !dismissed {
            let (h, out) = kit::notice(
                ui,
                egui::Rect::from_min_size(pos2(at.min.x, y), at.size()),
                egui::Id::unique("phone-notice-notifications"),
                Ico::Bell,
                // i18n: the phone's notice over the downloads when Android's notifications of MDM are off
                crate::i18n::t(
                    "Notifications are off. You won't see how downloads go, and Android may stop them when you leave the app.",
                ),
                // i18n: the phone's notice's button: turn MDM's notifications on in Android's settings
                Some(crate::i18n::t("Allow")),
                true,
            );
            match out {
                kit::NoticeOut::Action => open_notification_settings(),
                kit::NoticeOut::Dismissed => {
                    ctx.data_mut(|d| d.insert_temp(notice_off_key(), true));
                }
                kit::NoticeOut::None => {}
            }
            y += h;
        }
        y - at.min.y
    }

    /// The Queues tab in `page` (over the navigation bar): its top bar, the notices, each queue
    /// as a card (a tap opens it, its button starts or stops it), what queues are for, and New
    /// queue.
    pub(crate) fn phone_queues(&mut self, ui: &mut Ui, page: egui::Rect) {
        let t = kit::tones();
        let ctx = ui.ctx().clone();
        let bar = egui::Rect::from_min_size(page.min, egui::vec2(page.width(), kit::dp::APP_BAR));
        ui.painter().rect_filled(page, 0.0, t.surface);
        let below = capped(egui::Rect::from_min_max(
            pos2(page.min.x, bar.max.y),
            page.max,
        ));
        let mut body = ui.new_child(egui::UiBuilder::new().max_rect(below));
        body.set_clip_rect(below.intersect(ui.clip_rect()));
        let mut open: Option<String> = None;
        let mut toggle: Option<usize> = None;
        let scroll = crate::phonekit::scroll(
            &mut body,
            egui::Id::unique("phone-queues"),
            egui::ScrollArea::vertical()
                .id_salt("phone-queues")
                .auto_shrink([false, false]),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add_space(8.0);
                let w = ui.available_width();
                let at = egui::Rect::from_min_size(
                    pos2(ui.cursor().min.x + 12.0, ui.cursor().min.y),
                    egui::vec2(w - 24.0, 0.0),
                );
                let h = self.phone_notices(ui, at);
                ui.add_space(h);
                for (q, queue) in self.queues.iter().enumerate() {
                    let waiting = queue
                        .items
                        .iter()
                        .filter_map(|id| self.items.iter().find(|i| i.id == *id))
                        .filter(|i| i.status != model::Status::Complete)
                        .count();
                    let running = queue
                        .items
                        .iter()
                        .filter_map(|id| self.items.iter().find(|i| i.id == *id))
                        .filter(|i| i.live.is_some())
                        .count();
                    let mut first = crate::i18n::tn(
                        queue.items.len() as u64,
                        // i18n: the phone's queue card: how many downloads the queue holds
                        "{n} download",
                        "{n} downloads",
                    );
                    if running > 0 {
                        first = format!(
                            "{first} · {}",
                            crate::i18n::tn(running as u64, "{n} downloading", "{n} downloading")
                        );
                    } else if waiting > 0 {
                        first = format!(
                            "{first} · {}",
                            crate::i18n::tn(
                                waiting as u64,
                                // i18n: the phone's queue card: how many of its downloads wait for their turn
                                "{n} waiting",
                                "{n} waiting"
                            )
                        );
                    }
                    let lines = vec![first, schedule_line(queue)];
                    let (label, style) = if queue.running {
                        (crate::i18n::t("Stop"), kit::Style::Tonal)
                    } else {
                        // i18n: the phone's queue card: start the queue now
                        (crate::i18n::t("Start"), kit::Style::Tonal)
                    };
                    let (card, tapped) = kit::queue_card(
                        ui,
                        egui::Id::unique(("phone-queue-card", q)),
                        &shown_name(queue),
                        &lines,
                        label,
                        style,
                        queue.running,
                        queue.running || !queue.items.is_empty(),
                    );
                    if tapped {
                        toggle = Some(q);
                    } else if card.clicked() {
                        open = Some(queue.name.clone());
                    }
                }
                // What queues are for, under them.
                ui.add_space(8.0);
                let help = crate::i18n::t(
                    // i18n: the phone's Queues tab, under the queues: what a queue is and how a download gets into one
                    "A queue downloads its files a few at a time, now or on a schedule. Add a download to one with Download later.",
                );
                let g = kit::layout(
                    ui,
                    help,
                    kit::Type::BodyMedium.font(),
                    t.on_surface_variant,
                    // In landscape the page is short: the line ends before New queue's column,
                    // which would cover its end (the button floats over the list's bottom end).
                    if page.width() > page.height() {
                        (w - 2.0 * kit::dp::MARGIN - 8.0 - 200.0).max(160.0)
                    } else {
                        w - 2.0 * kit::dp::MARGIN - 8.0
                    },
                    0,
                );
                let (r, _) =
                    ui.allocate_exact_size(egui::vec2(w, g.size().y + 16.0), egui::Sense::hover());
                kit::draw_from_start(ui, g, kit::start_x(r, kit::dp::MARGIN + 4.0), r.min.y + 8.0);
                // Room for the button over the list's end.
                ui.add_space(96.0);
            },
        );
        let scrolled = scroll.state.clamped_offset().y > 1.0;
        let spec = Bar {
            title: phone::Tab::Queues.label(),
            nav: Nav::None,
            actions: &[],
            scrolled,
            busy: false,
        };
        let _ = kit::app_bar(ui, bar, egui::Id::unique("phone-queues-bar"), &spec);
        // New queue, where a thumb reaches; above a snackbar while one shows (as Add link).
        let lift = if self.phone_snack.is_some() {
            kit::dp::SNACK + 16.0
        } else {
            0.0
        };
        let corner = pos2(kit::end_x(page, 16.0), page.max.y - 16.0 - lift);
        // i18n: the phone's Queues tab: the button that makes a new queue
        let (r, _) = kit::fab_blue(
            ui,
            corner,
            egui::Id::unique("phone-new-queue"),
            Ico::Plus,
            crate::i18n::t("New queue"),
        );
        // Its name asked over the Queues tab (a page of its own opened under the dialog showed
        // nothing yet, #2481); once given, the new queue's page opens.
        if r.clicked() {
            let name = self.free_queue_name();
            self.phone_new_queue = Some((
                Dialog::text(
                    crate::i18n::t("New queue"),
                    // i18n: the phone's dialog: a queue's name
                    crate::i18n::t("Name"),
                    &name,
                    false,
                    None,
                ),
                Vec::new(),
            ));
        }
        if let Some(q) = toggle {
            kit::haptic();
            let cmd = if self.queues[q].running {
                Cmd::StopQueue(q)
            } else {
                Cmd::StartQueue(q)
            };
            self.run(cmd, None, &ctx);
        }
        if let Some(name) = open {
            self.phone_open(PhonePage::System(Box::new(SystemPage::Queue(
                QueuePage::new(&name),
            ))));
        }
    }

    /// A name no queue has, for a new one ("Queue # 3").
    pub(crate) fn free_queue_name(&self) -> String {
        (self.queues.len() + 1..)
            .map(|n| {
                crate::i18n::fmt(
                    crate::i18n::t("Queue # {n}"),
                    &[("n", &crate::i18n::integer(n as u64))],
                )
            })
            .find(|n| !self.queue_name_taken(n))
            .unwrap_or_default()
    }

    pub(crate) fn queue_name_taken(&self, name: &str) -> bool {
        let name = name.trim().to_lowercase();
        self.queues.iter().any(|q| {
            q.name.to_lowercase() == name || crate::i18n::t(&q.name).to_lowercase() == name
        })
    }

    /// The queues changed as `edit` says, applied as the Scheduler's Apply does.
    pub(crate) fn edit_queues(&mut self, edit: impl FnOnce(&mut Vec<Queue>)) {
        let mut queues = self.queues.clone();
        edit(&mut queues);
        // On a phone the start time wakes the app (an exact alarm), as "Wake the computer" does.
        if cfg!(target_os = "android") {
            for q in &mut queues {
                q.schedule.wake = q.schedule.start_at.is_some();
            }
        }
        let limits = crate::scheduler::Limits::from_settings(&self.settings);
        self.scheduler_action(crate::scheduler::Action::Apply { queues, limits });
        self.dirty = true;
    }

    /// One of this part's pages in `full`; true when it closes.
    pub(crate) fn phone_system_page(
        &mut self,
        ui: &mut Ui,
        full: egui::Rect,
        p: &mut SystemPage,
    ) -> bool {
        match p {
            SystemPage::Queue(q) => self.phone_queue_page(ui, full, q),
            SystemPage::Welcome => self.phone_welcome(ui, full),
            SystemPage::Help => self.phone_help(ui, full),
            #[cfg(self_update)]
            SystemPage::Updates(u) => self.phone_self_update(ui, full, u),
            #[cfg(not(self_update))]
            SystemPage::Updates(u) => self.phone_updates(ui, full, u),
            SystemPage::Crash(c) => self.phone_crash(ui, full, c),
        }
    }

    /// A page's frame: its surface, its top bar (Back, `title`, `actions`), `body` scrolled under
    /// it. The body's answer, the bar's.
    pub(super) fn system_frame<R>(
        ui: &mut Ui,
        full: egui::Rect,
        id: &str,
        title: &str,
        actions: &[(Ico, &str)],
        body: impl FnOnce(&mut Ui) -> R,
    ) -> (R, kit::BarOut) {
        let t = kit::tones();
        ui.painter().rect_filled(full, 0.0, t.surface);
        let bar = egui::Rect::from_min_size(full.min, egui::vec2(full.width(), kit::dp::APP_BAR));
        let below = capped(egui::Rect::from_min_max(
            pos2(full.min.x, bar.max.y),
            full.max,
        ));
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(below));
        inner.set_clip_rect(below.intersect(ui.clip_rect()));
        let scroll = crate::phonekit::scroll(
            &mut inner,
            egui::Id::unique(("phone-system-page", id)),
            egui::ScrollArea::vertical()
                .id_salt(("phone-system-page", id))
                .auto_shrink([false, false]),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let r = body(ui);
                ui.add_space(24.0);
                r
            },
        );
        let spec = Bar {
            title,
            nav: Nav::Back,
            actions,
            scrolled: scroll.state.clamped_offset().y > 1.0,
            busy: false,
        };
        let out = kit::app_bar(ui, bar, egui::Id::unique(("phone-system-bar", id)), &spec);
        (scroll.inner, out)
    }

    /// A queue's page: Start or Stop, its schedule, how it downloads, what it does when done,
    /// its downloads (a tap stops one waiting), Delete. True when it closes.
    fn phone_queue_page(&mut self, ui: &mut Ui, full: egui::Rect, p: &mut QueuePage) -> bool {
        let ctx = ui.ctx().clone();
        let Some(qi) = self.queues.iter().position(|q| q.name == p.name) else {
            // A new queue being named: only its name's dialog, over an empty page.
            if p.name.is_empty() {
                let t = kit::tones();
                ui.painter().rect_filled(full, 0.0, t.surface);
                return self.queue_dialog(p, &ctx, None);
            }
            return true;
        };
        let queue = self.queues[qi].clone();
        let builtin = qi < 2;
        let title = shown_name(&queue);
        let actions: Vec<(Ico, &str)> = if builtin {
            Vec::new()
        } else {
            // i18n: the phone's queue page: the top bar's button that renames the queue
            vec![(Ico::Pencil, crate::i18n::t("Rename"))]
        };
        #[derive(Clone, Copy)]
        enum Tap {
            None,
            Toggle,
            StartAt,
            StartTime,
            Day(usize),
            StopAt,
            StopTime,
            OnStartup,
            Alarms,
            Open(QEdit),
        }
        let mut tap = Tap::None;
        let members: Vec<(u64, String, String)> = queue
            .items
            .iter()
            .filter_map(|id| self.items.iter().find(|i| i.id == *id))
            .map(|i| {
                let state = if i.live.is_some() {
                    let pct = i
                        .list_fraction()
                        .map(|f| crate::i18n::percent(f, 0))
                        .unwrap_or_default();
                    crate::i18n::fmt(
                        // i18n: the phone's queue page: a download of the queue that runs now, "Downloading · 40%"
                        crate::i18n::t("Downloading {percent}"),
                        &[("percent", &pct)],
                    )
                } else if i.status == model::Status::Complete {
                    // i18n: the phone's queue page: a download of the queue that is done
                    crate::i18n::t("Done").to_owned()
                } else if i.status == model::Status::Error {
                    plain_error(i.error.as_deref().unwrap_or(""))
                } else if queue.running {
                    // i18n: the phone's queue page: a download that waits for its turn in the queue
                    crate::i18n::t("Waiting for its turn").to_owned()
                } else {
                    // i18n: the phone's queue page: a download in a queue that isn't running
                    crate::i18n::t("Waiting for the queue to start").to_owned()
                };
                (i.id, crate::i18n::isolate(&i.file_name), state)
            })
            .collect();
        let (_, bar) = Self::system_frame(ui, full, "queue", &title, &actions, |ui| {
            let t = kit::tones();
            let w = ui.available_width();
            // How it goes, and Start now or Stop, where a thumb reaches first.
            let running = queue
                .items
                .iter()
                .filter(|id| self.items.iter().any(|i| i.id == **id && i.live.is_some()));
            let line = if queue.running {
                crate::i18n::fmt(
                    // i18n: the phone's queue page: the queue runs, "Running · 2 downloading"
                    crate::i18n::t("Running · {n}"),
                    &[(
                        "n",
                        &crate::i18n::tn(
                            running.count() as u64,
                            "{n} downloading",
                            "{n} downloading",
                        ),
                    )],
                )
            } else {
                // i18n: the phone's queue page: the queue isn't running
                crate::i18n::t("Not running").to_owned()
            };
            ui.add_space(8.0);
            let g = kit::layout(
                ui,
                &line,
                kit::Type::TitleMedium.font(),
                t.on_surface,
                w - 2.0 * kit::dp::MARGIN,
                0,
            );
            let (r, _) = ui.allocate_exact_size(
                egui::vec2(w, g.size().y + 8.0 + 40.0 + 16.0),
                egui::Sense::hover(),
            );
            kit::draw_from_start(ui, g, kit::start_x(r, kit::dp::MARGIN), r.min.y);
            let (label, style) = if queue.running {
                (crate::i18n::t("Stop"), kit::Style::Tonal)
            } else {
                // i18n: the phone's queue page: start the queue at once
                (crate::i18n::t("Start now"), kit::Style::Go)
            };
            let b = egui::Rect::from_min_max(
                pos2(r.min.x + kit::dp::MARGIN, r.max.y - 16.0 - 40.0),
                pos2(r.max.x - kit::dp::MARGIN, r.max.y - 16.0),
            );
            if kit::button(
                ui,
                b,
                egui::Id::unique("phone-queue-go"),
                label,
                style,
                !queue.items.is_empty() || queue.running,
                false,
            )
            .clicked()
            {
                tap = Tap::Toggle;
            }
            let id = |k: &str| egui::Id::unique(("phone-queue-row", k));
            // i18n: the phone's queue page: the section of when the queue runs by itself
            kit::section_header(ui, crate::i18n::t("Schedule"));
            let s = &queue.schedule;
            // i18n: the phone's queue page: a switch: the queue starts by itself at a time
            let r = Row::new(crate::i18n::t("Start at a set time"))
                .icon(Ico::Clock)
                .trailing(Trailing::Switch(s.start_at.is_some()));
            if kit::row(ui, id("start-at"), &r).clicked() {
                tap = Tap::StartAt;
            }
            if let Some(at) = s.start_at {
                let v = clock(at);
                // i18n: the phone's queue page: the time the queue starts
                let r = Row::new(crate::i18n::t("Start time")).trailing(Trailing::Value(&v));
                if kit::row(ui, id("start-time"), &r).clicked() {
                    tap = Tap::StartTime;
                }
                let order = [1usize, 2, 3, 4, 5, 6, 0];
                let labels: Vec<String> = order
                    .iter()
                    .map(|d| crate::i18n::t(crate::scheduler::SHORT_DAYS[*d]).to_owned())
                    .collect();
                let on: Vec<bool> = order.iter().map(|d| s.days[*d]).collect();
                if let Some(k) = kit::day_toggles(ui, id("days"), &labels, &on) {
                    tap = Tap::Day(order[k]);
                }
                // Without Alarms & reminders, Android doesn't let a closed MDM start the queue:
                // at the start time a notice offers it (#2476, #2515). Said, and a tap to allow
                // it.
                if !exact_alarms() {
                    // i18n: the phone's queue page: a row under the start time when Android's "Alarms & reminders" doesn't allow MDM's alarms; a tap opens that setting
                    let r = Row::new(crate::i18n::t("Allow alarms to start while closed"))
                        // i18n: the phone's queue page: under "Allow alarms to start while closed"
                        .summary(crate::i18n::t(
                            "Without Alarms & reminders, the queue starts by itself only while the app is open; otherwise a notice around the start time lets you start it.",
                        ))
                        .icon(Ico::Info)
                        .trailing(Trailing::Chevron);
                    if kit::row(ui, id("alarms"), &r).clicked() {
                        tap = Tap::Alarms;
                    }
                }
            }
            // i18n: the phone's queue page: a switch: the queue stops by itself at a time
            let r = Row::new(crate::i18n::t("Stop at a set time"))
                .icon(Ico::Pause)
                .trailing(Trailing::Switch(s.stop_at.is_some()));
            if kit::row(ui, id("stop-at"), &r).clicked() {
                tap = Tap::StopAt;
            }
            if let Some(at) = s.stop_at {
                let v = clock(at);
                // i18n: the phone's queue page: the time the queue stops
                let r = Row::new(crate::i18n::t("Stop time")).trailing(Trailing::Value(&v));
                if kit::row(ui, id("stop-time"), &r).clicked() {
                    tap = Tap::StopTime;
                }
            }
            // i18n: the phone's queue page: a switch: the queue starts when the app starts
            let r = Row::new(crate::i18n::t("Start when the app starts"))
                .icon(Ico::Play)
                .trailing(Trailing::Switch(s.start_on_startup));
            if kit::row(ui, id("on-startup"), &r).clicked() {
                tap = Tap::OnStartup;
            }
            // i18n: the phone's queue page: the section of how the queue downloads
            kit::section_header(ui, crate::i18n::t("Downloading"));
            let at_once = crate::i18n::integer(u64::from(queue.files_at_once));
            // i18n: the phone's queue page: how many of its downloads run at the same time
            let r = Row::new(crate::i18n::t("Downloads at the same time"))
                .icon(Ico::Speed)
                .trailing(Trailing::Value(&at_once));
            if kit::row(ui, id("at-once"), &r).clicked() {
                tap = Tap::Open(QEdit::AtOnce);
            }
            let retries = match s.retries {
                // i18n: the phone's queue page: a failed download is tried again with no limit
                None => crate::i18n::t("Until it works").to_owned(),
                Some(n) => crate::i18n::integer(u64::from(n)),
            };
            // i18n: the phone's queue page: how many times a failed download is tried again
            let r = Row::new(crate::i18n::t("Tries for a failed download"))
                .icon(Ico::Retry)
                .trailing(Trailing::Value(&retries));
            if kit::row(ui, id("retries"), &r).clicked() {
                tap = Tap::Open(QEdit::Retries);
            }
            let done = if s.exit_when_done {
                // i18n: the phone's queue page: when the queue is done, the app closes
                crate::i18n::t("Close the app")
            } else {
                // i18n: the phone's queue page: when the queue is done, nothing more happens
                crate::i18n::t("Nothing")
            };
            // i18n: the phone's queue page: what happens when every download of the queue is done
            let r = Row::new(crate::i18n::t("When the queue is done"))
                .icon(Ico::Check)
                .summary(done)
                .trailing(Trailing::Chevron);
            if kit::row(ui, id("when-done"), &r).clicked() {
                tap = Tap::Open(QEdit::WhenDone);
            }
            // Hang up, shut down, sleep, hibernate: a computer's, not a phone's (cfg: they stay
            // the desktop Scheduler's own; a phone keeps them off).
            let heading = crate::i18n::fmt(
                // i18n: the phone's queue page: the section of the queue's downloads, "In this queue (3)"
                crate::i18n::t("In this queue ({n})"),
                &[("n", &crate::i18n::integer(members.len() as u64))],
            );
            kit::section_header(ui, &heading);
            if members.is_empty() {
                let g = kit::layout(
                    ui,
                    // i18n: the phone's queue page: the queue holds no download
                    crate::i18n::t(
                        "No downloads in this queue. In Add link, tap Download later and choose this queue.",
                    ),
                    kit::Type::BodyMedium.font(),
                    t.on_surface_variant,
                    w - 2.0 * kit::dp::MARGIN,
                    0,
                );
                let (r, _) =
                    ui.allocate_exact_size(egui::vec2(w, g.size().y + 16.0), egui::Sense::hover());
                kit::draw_from_start(ui, g, kit::start_x(r, kit::dp::MARGIN), r.min.y + 8.0);
            }
            for (k, (iid, name, state)) in members.iter().enumerate() {
                let r = Row::new(name).summary(state).icon(Ico::File);
                if kit::row(ui, egui::Id::unique(("phone-queue-member", k)), &r).clicked() {
                    tap = Tap::Open(QEdit::Remove(*iid));
                }
            }
            if !builtin {
                ui.add_space(8.0);
                kit::divider(ui, 0.0);
                // i18n: the phone's queue page: delete this queue (its downloads stay)
                let r = Row::new(crate::i18n::t("Delete queue")).danger();
                if kit::row(ui, id("delete"), &r).clicked() {
                    tap = Tap::Open(QEdit::Delete);
                }
            }
        });
        if bar.action == Some(0) && !builtin {
            p.dialog = Some((
                QEdit::Name,
                Dialog::text(
                    crate::i18n::t("Rename"),
                    crate::i18n::t("Name"),
                    &title,
                    false,
                    None,
                ),
            ));
        }
        let name = p.name.clone();
        let set = |app: &mut App, f: &dyn Fn(&mut Queue)| {
            app.edit_queues(|qs| {
                if let Some(q) = qs.iter_mut().find(|q| q.name == name) {
                    f(q);
                }
            });
        };
        match tap {
            Tap::None => {}
            Tap::Toggle => {
                kit::haptic();
                let cmd = if queue.running {
                    Cmd::StopQueue(qi)
                } else {
                    Cmd::StartQueue(qi)
                };
                self.run(cmd, None, &ctx);
            }
            Tap::StartAt => {
                kit::haptic();
                // On: only once a time is chosen (Back or Cancel in the picker leaves it off,
                // recheck M11). Off: at once.
                if queue.schedule.start_at.is_none() {
                    Self::pick_queue_time(p, &ctx, true, next_round_time(2));
                } else {
                    set(self, &|q: &mut Queue| q.schedule.start_at = None);
                }
            }
            Tap::StopAt => {
                kit::haptic();
                if queue.schedule.stop_at.is_none() {
                    Self::pick_queue_time(p, &ctx, false, (7, 30, 0));
                } else {
                    set(self, &|q: &mut Queue| q.schedule.stop_at = None);
                }
            }
            Tap::StartTime => {
                let at = queue.schedule.start_at.unwrap_or((23, 0, 0));
                Self::pick_queue_time(p, &ctx, true, at);
            }
            Tap::StopTime => {
                let at = queue.schedule.stop_at.unwrap_or((7, 30, 0));
                Self::pick_queue_time(p, &ctx, false, at);
            }
            Tap::Day(d) => set(self, &|q: &mut Queue| {
                q.schedule.days[d] = !q.schedule.days[d]
            }),
            Tap::Alarms => {
                kit::haptic();
                ask_exact_alarms();
            }
            Tap::OnStartup => {
                kit::haptic();
                set(self, &|q: &mut Queue| {
                    q.schedule.start_on_startup = !q.schedule.start_on_startup;
                });
            }
            Tap::Open(edit) => {
                let d = match edit {
                    QEdit::AtOnce => Dialog::text(
                        crate::i18n::t("Downloads at the same time"),
                        crate::i18n::t("Downloads at the same time"),
                        &queue.files_at_once.to_string(),
                        true,
                        None,
                    ),
                    QEdit::Retries => Dialog::choice(
                        crate::i18n::t("Tries for a failed download"),
                        RETRIES
                            .iter()
                            .map(|r| match r {
                                None => crate::i18n::t("Until it works").to_owned(),
                                Some(n) => crate::i18n::integer(u64::from(*n)),
                            })
                            .collect(),
                        RETRIES.iter().position(|r| *r == queue.schedule.retries),
                    ),
                    QEdit::WhenDone => Dialog::choice(
                        crate::i18n::t("When the queue is done"),
                        vec![
                            crate::i18n::t("Nothing").to_owned(),
                            crate::i18n::t("Close the app").to_owned(),
                        ],
                        Some(usize::from(queue.schedule.exit_when_done)),
                    ),
                    QEdit::Delete => Dialog::confirm(
                        crate::i18n::t("Delete queue"),
                        &crate::i18n::fmt(
                            crate::i18n::t(
                                "Delete the queue \"{queue}\"? Its downloads stay in the list.",
                            ),
                            &[("queue", &crate::i18n::isolate(&title))],
                        ),
                        // i18n: the phone's dialog's button: delete (the queue)
                        crate::i18n::t("Delete"),
                        true,
                    ),
                    QEdit::Remove(iid) => {
                        let file = self
                            .items
                            .iter()
                            .find(|i| i.id == iid)
                            .map(|i| crate::i18n::isolate(&i.file_name))
                            .unwrap_or_default();
                        Dialog::confirm(
                            // i18n: the phone's dialog: take a download out of the queue it waits in
                            crate::i18n::t("Stop waiting in this queue?"),
                            &crate::i18n::fmt(
                                // i18n: the phone's dialog: {file} leaves the queue but stays in the downloads
                                crate::i18n::t(
                                    "{file} leaves this queue. It stays in Downloads, where you can start it yourself.",
                                ),
                                &[("file", &file)],
                            ),
                            // i18n: the phone's dialog's button: take the download out of the queue
                            crate::i18n::t("Remove from queue"),
                            false,
                        )
                    }
                    QEdit::Name | QEdit::Time(_) | QEdit::Alarms => return false,
                };
                p.dialog = Some((edit, d));
            }
        }
        // A time chosen in Android's picker (a frame or more later).
        for start in [true, false] {
            if let Some(v) = crate::winui::picked(&ctx, &time_key(&name, start))
                && let Some(t) = parse_time(&v.to_string_lossy())
            {
                set(self, &|q: &mut Queue| {
                    if start {
                        q.schedule.start_at = Some(t);
                        q.schedule.once = None;
                    } else {
                        q.schedule.stop_at = Some(t);
                    }
                });
                // A start time opens the app by an exact alarm, which Android 12 and later let
                // the person allow (#2476): asked now, when it is clear why.
                if start && !exact_alarms() && p.dialog.is_none() {
                    p.dialog = Some((QEdit::Alarms, alarms_dialog()));
                }
            }
        }
        let closed = self.queue_dialog(p, &ctx, Some(qi));
        bar.nav || closed
    }

    /// Android's time picker for queue `name`'s start (or stop) time, from `at`; off Android, a
    /// dialog to type it in.
    fn pick_queue_time(p: &mut QueuePage, ctx: &egui::Context, start: bool, at: (u8, u8, u8)) {
        #[cfg(target_os = "android")]
        {
            let _ = &p;
            crate::winui::start_pick(ctx, &time_key(&p.name, start), move || {
                crate::android::pick_time(at.0, at.1)
                    .map(|(h, m)| std::path::PathBuf::from(format!("{h:02}:{m:02}")))
            });
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = ctx;
            let title = if start {
                crate::i18n::t("Start time")
            } else {
                crate::i18n::t("Stop time")
            };
            p.dialog = Some((
                QEdit::Time(start),
                Dialog::text(
                    title,
                    title,
                    &format!("{:02}:{:02}", at.0, at.1),
                    false,
                    None,
                ),
            ));
        }
    }

    /// The open dialog over a queue's page (`qi`: the queue; None: one being made), its answer
    /// applied. True when the page should close (its queue deleted, a new one not made).
    fn queue_dialog(&mut self, p: &mut QueuePage, ctx: &egui::Context, qi: Option<usize>) -> bool {
        let Some((edit, d)) = &mut p.dialog else {
            return qi.is_none();
        };
        let edit = *edit;
        let out = kit::dialog(ctx, egui::Id::unique(("phone-queue-dialog", edit)), d);
        let name = p.name.clone();
        let mut close_page = false;
        let done = match out {
            DialogOut::Open => false,
            DialogOut::Cancelled => {
                close_page = qi.is_none();
                true
            }
            DialogOut::Chose(k) => {
                match edit {
                    QEdit::Retries => self.edit_queues(|qs| {
                        if let Some(q) = qs.iter_mut().find(|q| q.name == name) {
                            q.schedule.retries = RETRIES.get(k).copied().flatten();
                        }
                    }),
                    QEdit::WhenDone => self.edit_queues(|qs| {
                        if let Some(q) = qs.iter_mut().find(|q| q.name == name) {
                            q.schedule.exit_when_done = k == 1;
                        }
                    }),
                    _ => {}
                }
                true
            }
            DialogOut::Confirmed => {
                match edit {
                    QEdit::Alarms => {
                        ask_exact_alarms();
                    }
                    QEdit::Delete => {
                        self.edit_queues(|qs| qs.retain(|q| q.name != name));
                        close_page = true;
                    }
                    QEdit::Remove(iid) => {
                        if let Some(q) = self.queues.iter().position(|q| q.name == name) {
                            self.queues[q].items.retain(|i| *i != iid);
                            self.dirty = true;
                            self.phone_snack = Some(kit::Snack::new(
                                // i18n: the phone's message after a download left a queue
                                crate::i18n::t("Removed from the queue").to_owned(),
                                None,
                                Vec::new(),
                            ));
                        }
                    }
                    _ => {}
                }
                true
            }
            DialogOut::Text(text) => {
                let text = text.trim().to_owned();
                let ok: Result<(), String> = match edit {
                    QEdit::Name => {
                        if text.is_empty() {
                            // i18n: the phone's dialog: a queue's name left empty
                            Err(crate::i18n::t("Type a name").to_owned())
                        } else if self.queue_name_taken(&text)
                            && !qi.is_some_and(|q| crate::i18n::t(&self.queues[q].name) == text)
                        {
                            // i18n: the phone's dialog: another queue has this name
                            Err(crate::i18n::t("Another queue has this name").to_owned())
                        } else {
                            match qi {
                                Some(_) => {
                                    self.edit_queues(|qs| {
                                        if let Some(q) = qs.iter_mut().find(|q| q.name == name) {
                                            q.name = text.clone();
                                        }
                                    });
                                    // Still the queue chosen last, under its new name.
                                    if self.settings.last_queue.as_deref() == Some(name.as_str()) {
                                        self.settings.last_queue = Some(text.clone());
                                    }
                                }
                                None => self.edit_queues(|qs| qs.push(Queue::new(&text, false))),
                            }
                            p.name = text.clone();
                            Ok(())
                        }
                    }
                    QEdit::AtOnce => {
                        match text.parse::<u32>().ok().filter(|n| (1..=99).contains(n)) {
                            Some(n) => {
                                self.edit_queues(|qs| {
                                    if let Some(q) = qs.iter_mut().find(|q| q.name == name) {
                                        q.files_at_once = n;
                                    }
                                });
                                Ok(())
                            }
                            None => Err(crate::i18n::fmt(
                                crate::i18n::t("From {low} to {high}"),
                                &[
                                    ("low", &crate::i18n::integer(1)),
                                    ("high", &crate::i18n::integer(99)),
                                ],
                            )),
                        }
                    }
                    QEdit::Time(start) => match parse_time(&text) {
                        Some(t) => {
                            self.edit_queues(|qs| {
                                if let Some(q) = qs.iter_mut().find(|q| q.name == name) {
                                    if start {
                                        q.schedule.start_at = Some(t);
                                    } else {
                                        q.schedule.stop_at = Some(t);
                                    }
                                }
                            });
                            Ok(())
                        }
                        // i18n: the phone's dialog: a time typed wrong; HH:MM is how to type it
                        None => Err(crate::i18n::t("A time as HH:MM").to_owned()),
                    },
                    _ => Ok(()),
                };
                match ok {
                    Ok(()) => true,
                    Err(why) => {
                        d.set_error(Some(why));
                        false
                    }
                }
            }
        };
        if done {
            p.dialog = None;
        }
        close_page
    }

    /// The first start's page: what MDM does, its language, Get started. True when it closes.
    fn phone_welcome(&mut self, ui: &mut Ui, full: egui::Rect) -> bool {
        let t = kit::tones();
        ui.painter().rect_filled(full, 0.0, t.surface);
        let foot_h = 16.0 + 48.0 + 16.0;
        let body_r = egui::Rect::from_min_max(full.min, pos2(full.max.x, full.max.y - foot_h));
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(body_r));
        inner.set_clip_rect(body_r.intersect(ui.clip_rect()));
        let mut language = false;
        crate::phonekit::scroll(
            &mut inner,
            egui::Id::unique("phone-welcome"),
            egui::ScrollArea::vertical()
                .id_salt("phone-welcome")
                .auto_shrink([false, false]),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let w = ui.available_width();
                ui.add_space(40.0);
                let (r, _) = ui.allocate_exact_size(egui::vec2(w, 72.0), egui::Sense::hover());
                phone::logo(
                    ui,
                    egui::Rect::from_center_size(r.center(), egui::vec2(72.0, 72.0)),
                );
                ui.add_space(24.0);
                let g = kit::layout(
                    ui,
                    crate::i18n::t("Welcome to Mister Download Manager"),
                    kit::Type::HeadlineSmall.font(),
                    t.on_surface,
                    w - 48.0,
                    0,
                );
                let (r, _) =
                    ui.allocate_exact_size(egui::vec2(w, g.size().y + 8.0), egui::Sense::hover());
                kit::draw_from_start(ui, g, kit::start_x(r, 24.0), r.min.y);
                let g = kit::layout(
                    ui,
                    // i18n: the phone's first start, under its title
                    crate::i18n::t("Fast downloads that keep going, from any app or the web."),
                    kit::Type::BodyLarge.font(),
                    t.on_surface_variant,
                    w - 48.0,
                    0,
                );
                let (r, _) =
                    ui.allocate_exact_size(egui::vec2(w, g.size().y + 24.0), egui::Sense::hover());
                kit::draw_from_start(ui, g, kit::start_x(r, 24.0), r.min.y);
                for (k, (ico, title, body)) in [
                    (
                        Ico::Link,
                        // i18n: the phone's first start: a way to download
                        crate::i18n::t("Share a link to it"),
                        // i18n: the phone's first start: under "Share a link to it"
                        crate::i18n::t(
                            "From any app, Share a link and choose Mister Download Manager.",
                        ),
                    ),
                    (
                        Ico::Plus,
                        // i18n: the phone's first start: a way to download
                        crate::i18n::t("Copy a link, tap Add link"),
                        // i18n: the phone's first start: under "Copy a link, tap Add link"
                        crate::i18n::t("The address you copied is filled in for you."),
                    ),
                    (
                        Ico::Globe,
                        // i18n: the phone's first start: a way to download
                        crate::i18n::t("Browse with the built-in browser"),
                        // i18n: the phone's first start: under "Browse with the built-in browser"
                        crate::i18n::t(
                            "Its downloads and videos come straight here, with ads blocked.",
                        ),
                    ),
                    (
                        Ico::Queues,
                        // i18n: the phone's first start: queues and their schedule
                        crate::i18n::t("Plan with queues"),
                        // i18n: the phone's first start: under "Plan with queues"
                        crate::i18n::t("Download later, a few at a time, on a schedule."),
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    let r = Row::new(title).summary(body).icon(ico);
                    let _ = kit::row(ui, egui::Id::unique(("phone-welcome-row", k)), &r);
                }
                ui.add_space(8.0);
                kit::divider(ui, 0.0);
                let lang = crate::i18n::info(crate::i18n::code())
                    .map(|i| crate::i18n::isolate(i.native))
                    .unwrap_or_default();
                let r = Row::new(crate::i18n::t("Language"))
                    .summary(&lang)
                    .icon(Ico::Language)
                    .trailing(Trailing::Chevron);
                if kit::row(ui, egui::Id::unique("phone-welcome-lang"), &r).clicked() {
                    language = true;
                }
                // Links other apps open go to MDM's browser when it opens them by default (M13).
                let r = Row::new(
                    // i18n: the phone's first start: a row that opens Android's "Open by default" settings of MDM
                    crate::i18n::t("Open links with Mister Download Manager"),
                )
                // i18n: the phone's first start: under "Open links with Mister Download Manager"
                .summary(crate::i18n::t("In Android's settings: Open by default"))
                .icon(Ico::Link)
                .trailing(Trailing::Chevron);
                if kit::row(ui, egui::Id::unique("phone-welcome-links"), &r).clicked() {
                    #[cfg(target_os = "android")]
                    if let Err(e) = crate::android::open_with_system("open-by-default", "") {
                        tracing::warn!("Open by default: {e}");
                    }
                }
            },
        );
        // Get started, at the bottom where a thumb reaches.
        let b = egui::Rect::from_min_max(
            pos2(full.min.x + 24.0, full.max.y - 16.0 - 48.0),
            pos2(full.max.x - 24.0, full.max.y - 16.0 - 8.0),
        );
        // i18n: the phone's first start: the button that closes it and shows the downloads
        let go = kit::button(
            ui,
            b,
            egui::Id::unique("phone-welcome-go"),
            crate::i18n::t("Get started"),
            // The app's one accent, as the empty list's button (minor 28).
            kit::Style::Primary,
            true,
            false,
        )
        .clicked();
        if language {
            self.phone_open(PhonePage::Language(Default::default()));
        }
        go
    }

    /// Help: quick answers, then the guide's pages (in MDM's browser), Report a problem. True
    /// when it closes.
    fn phone_help(&mut self, ui: &mut Ui, full: egui::Rect) -> bool {
        let mut open: Option<&'static str> = None;
        let mut report = false;
        let (_, bar) = Self::system_frame(ui, full, "help", crate::i18n::t("Help"), &[], |ui| {
            // i18n: the phone's Help page: the section of short answers
            kit::section_header(ui, crate::i18n::t("Quick answers"));
            for (k, (q, a)) in [
                (
                    // i18n: the phone's Help page: a question
                    crate::i18n::t("How do I download from another app?"),
                    // i18n: the phone's Help page: the answer to "How do I download from another app?"
                    crate::i18n::t("Share the link (or the page) and choose Mister Download Manager. Or copy it, open the app and tap Add link."),
                ),
                (
                    // i18n: the phone's Help page: a question
                    crate::i18n::t("How do I download a video?"),
                    // i18n: the phone's Help page: the answer to "How do I download a video?"
                    crate::i18n::t("Open its page in the Browser tab. When a video is found, tap Video found and choose its quality."),
                ),
                (
                    // i18n: the phone's Help page: a question
                    crate::i18n::t("Why did a download stop?"),
                    // i18n: the phone's Help page: the answer to "Why did a download stop?"
                    crate::i18n::t("Its row says why. Tap Resume to go on from where it stopped. Keep notifications on, so Android lets downloads run when you leave the app."),
                ),
                (
                    // i18n: the phone's Help page: a question
                    crate::i18n::t("How do I download at night?"),
                    // i18n: the phone's Help page: the answer to "How do I download at night?"
                    crate::i18n::t("Add downloads with Download later, then in Queues open the queue and set its start time."),
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let r = Row::new(q).summary(a).icon(Ico::Info);
                let _ = kit::row(ui, egui::Id::unique(("phone-help-answer", k)), &r);
            }
            // i18n: the phone's Help page: the section of the user guide's pages
            kit::section_header(ui, crate::i18n::t("User guide"));
            for (k, (title, doc)) in [
                // i18n: the phone's Help page: the user guide's contents (its first page)
                (crate::i18n::t("The whole guide"), "README.md"),
                (crate::i18n::t("&Tutorials"), "README.md#tutorials"),
                (
                    crate::i18n::t("&Scheduler and queues"),
                    "queues-and-scheduler.md",
                ),
                (crate::i18n::t("&Video downloads"), "video.md"),
            ]
            .into_iter()
            .enumerate()
            {
                let label = no_amp(title);
                let r = Row::new(&label).icon(Ico::File).trailing(Trailing::Chevron);
                if kit::row(ui, egui::Id::unique(("phone-help-page", k)), &r).clicked() {
                    open = Some(doc);
                }
            }
            kit::section_header(ui, crate::i18n::t("Report a problem"));
            // i18n: the phone's Help page: under Report a problem
            let r = Row::new(crate::i18n::t("Report a problem"))
                .summary(crate::i18n::t(
                    "On GitHub, with the app's version filled in.",
                ))
                .icon(Ico::Error)
                .trailing(Trailing::Chevron);
            if kit::row(ui, egui::Id::unique("phone-help-report"), &r).clicked() {
                report = true;
            }
        });
        if let Some(doc) = open {
            let url = crate::help::page_url(doc, crate::i18n::code());
            if !phone::open_browser(Some(url), phone::BrowserEntry::Push) {
                crate::help::open_page(doc);
            }
        }
        if report {
            crate::help::report_problem();
        }
        bar.nav
    }

    /// Check for updates: the full edition asks GitHub (and offers the new version's page); the
    /// Google Play edition's come from Play. True when it closes. (Android's full edition updates
    /// itself: phoneupdate.rs.)
    #[cfg(not(self_update))]
    fn phone_updates(&mut self, ui: &mut Ui, full: egui::Rect, p: &mut UpdatesPage) -> bool {
        let ctx = ui.ctx().clone();
        if let Some(r) = p.slot.as_ref().and_then(|s| s.lock().ok()?.take()) {
            p.result = Some(r);
            p.slot = None;
        }
        let version = crate::i18n::ltr(crate::help::shown_version());
        let mut again = false;
        let mut page: Option<String> = None;
        let checking = p.slot.is_some();
        let (_, bar) = Self::system_frame(
            ui,
            full,
            "updates",
            no_amp(crate::i18n::t("Check for updates...")).trim_end_matches(['.', '…']),
            &[],
            |ui| {
                let have = crate::i18n::fmt(
                    crate::i18n::t("You have version {version}."),
                    &[("version", &version)],
                );
                if !crate::edition::SELF_UPDATE {
                    // i18n: the phone's Updates page (Google Play's edition): where updates come from
                    let r = Row::new(crate::i18n::t("Updates come from Google Play"))
                        .summary(&have)
                        .icon(Ico::Download);
                    let _ = kit::row(ui, egui::Id::unique("phone-updates-play"), &r);
                    return;
                }
                let (line, trailing) = match &p.result {
                    None => (
                        crate::i18n::t("Checking for updates...").to_owned(),
                        Trailing::Busy,
                    ),
                    Some(Ok(crate::help::Found::Latest)) => (
                        crate::i18n::fmt(
                            crate::i18n::t(
                                "You have the latest version of Mister Download Manager ({version}).",
                            ),
                            &[("version", &version)],
                        ),
                        Trailing::None,
                    ),
                    Some(Ok(crate::help::Found::Newer(rel))) => {
                        page = Some(rel.page.clone());
                        (
                            crate::i18n::fmt(
                                crate::i18n::t(
                                    "Mister Download Manager {version} is available (released {date}).",
                                ),
                                &[("version", &rel.version), ("date", &rel.date)],
                            ),
                            Trailing::None,
                        )
                    }
                    Some(Err(e)) => (
                        crate::i18n::fmt(
                            crate::i18n::t("Updates could not be checked: {error}"),
                            &[("error", &plain_error(e))],
                        ),
                        Trailing::None,
                    ),
                };
                // The version once: the latest's line names it already (recheck minor 13).
                let latest = matches!(p.result, Some(Ok(crate::help::Found::Latest)));
                let r = Row::new(&line)
                    .summary(if latest { "" } else { &have })
                    .icon(Ico::Download)
                    .trailing(trailing);
                let _ = kit::row(ui, egui::Id::unique("phone-updates-line"), &r);
                if matches!(p.result, Some(Err(_))) {
                    let r = Row::new(crate::i18n::t("Retry")).icon(Ico::Retry);
                    if kit::row(ui, egui::Id::unique("phone-updates-retry"), &r).clicked() {
                        again = true;
                    }
                }
                if page.is_some() {
                    // i18n: the phone's Updates page: open the new version's page to download it
                    let r = Row::new(crate::i18n::t("Download"))
                        .icon(Ico::Download)
                        .trailing(Trailing::Chevron);
                    if !kit::row(ui, egui::Id::unique("phone-updates-get"), &r).clicked() {
                        page = None;
                    }
                } else {
                    page = None;
                }
            },
        );
        if (again || (p.result.is_none() && !checking)) && crate::edition::SELF_UPDATE {
            p.result = None;
            p.slot = Some(crate::help::check(&self.rt, &ctx));
        }
        if let Some(url) = page {
            crate::launch::open(url);
        }
        bar.nav
    }
}

impl UpdatesPage {
    pub(crate) fn new() -> Self {
        UpdatesPage {
            slot: None,
            result: None,
        }
    }
}

/// A menu's label without its access key's `&`.
fn no_amp(s: &str) -> String {
    s.replace('&', "")
}

/// The key of a queue's time picked in Android's picker.
fn time_key(queue: &str, start: bool) -> String {
    format!("phone-queue-time-{start}-{queue}")
}

/// "23:05" as (23, 5, 0).
fn parse_time(s: &str) -> Option<(u8, u8, u8)> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u8, u8) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h < 24 && m < 60).then_some((h, m, 0))
}

/// The time `ahead` minutes from now, on the minute: a new start time's first value.
fn next_round_time(ahead: i64) -> (u8, u8, u8) {
    use chrono::Timelike;
    let t = crate::clock::now() + chrono::Duration::minutes(ahead);
    (t.hour() as u8, t.minute() as u8, 0)
}

/// The report the last crash left (android.rs's panic hook), on a phone.
fn crash_file() -> Option<std::path::PathBuf> {
    if !cfg!(target_os = "android") {
        return None;
    }
    Some(mdm_ipc::data_dir()?.join("crash.log"))
}

impl App {
    /// The crash report's page: what happened, what the person was doing, Send on GitHub or
    /// Don't send (either way it isn't asked again). True when it closes.
    fn phone_crash(&mut self, ui: &mut Ui, full: egui::Rect, c: &mut CrashPage) -> bool {
        let t = kit::tones();
        let mut send = false;
        let mut skip = false;
        let (_, bar) = Self::system_frame(
            ui,
            full,
            "crash",
            // i18n: the phone's crash report page's title
            crate::i18n::t("Crash report"),
            &[],
            |ui| {
                let w = ui.available_width();
                let g = kit::layout(
                    ui,
                    // i18n: the phone's crash report: what happened last time
                    crate::i18n::t(
                        "Mister Download Manager closed unexpectedly last time. Sending the report helps fix it: it opens GitHub's form, filled in, and you send it there.",
                    ),
                    kit::Type::BodyLarge.font(),
                    t.on_surface,
                    w - 2.0 * kit::dp::MARGIN,
                    0,
                );
                let (r, _) =
                    ui.allocate_exact_size(egui::vec2(w, g.size().y + 24.0), egui::Sense::hover());
                kit::draw_from_start(ui, g, kit::start_x(r, kit::dp::MARGIN), r.min.y + 12.0);
                // The field keeps its own margins (phonekit's field).
                let _ = kit::field(
                    ui,
                    egui::Id::unique("phone-crash-note"),
                    // i18n: the phone's crash report: a box for what the person was doing when it closed
                    crate::i18n::t("What were you doing? (optional)"),
                    &mut c.note,
                    kit::Keyboard::Text,
                    false,
                    "",
                    None,
                );
                // i18n: the phone's crash report: the section of the report itself
                kit::section_header(ui, crate::i18n::t("The report"));
                let shown: String = c.report.lines().take(14).collect::<Vec<_>>().join("\n");
                let g = kit::layout(
                    ui,
                    &shown,
                    kit::Type::BodySmall.font(),
                    t.on_surface_variant,
                    w - 2.0 * kit::dp::MARGIN,
                    0,
                );
                let (r, _) =
                    ui.allocate_exact_size(egui::vec2(w, g.size().y + 16.0), egui::Sense::hover());
                kit::draw_from_start(ui, g, kit::start_x(r, kit::dp::MARGIN), r.min.y + 8.0);
                ui.add_space(16.0);
                let (r, _) = ui.allocate_exact_size(egui::vec2(w, 48.0), egui::Sense::hover());
                let half = (r.width() - 2.0 * kit::dp::MARGIN - 8.0) / 2.0;
                let first =
                    kit::from_start(kit::start_x(r, kit::dp::MARGIN), r.min.y + 4.0, half, 40.0);
                let second =
                    kit::from_end(kit::end_x(r, kit::dp::MARGIN), r.min.y + 4.0, half, 40.0);
                // i18n: the phone's crash report: don't send it (it isn't asked again)
                skip = kit::button(
                    ui,
                    first,
                    egui::Id::unique("phone-crash-skip"),
                    crate::i18n::t("Don't send"),
                    kit::Style::Tonal,
                    true,
                    false,
                )
                .clicked();
                // i18n: the phone's crash report: open GitHub's crash form, filled in
                send = kit::button(
                    ui,
                    second,
                    egui::Id::unique("phone-crash-send"),
                    crate::i18n::t("Send on GitHub"),
                    kit::Style::Primary,
                    true,
                    false,
                )
                .clicked();
            },
        );
        if send {
            let enc =
                |s: &str| url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
            let report: String = c.report.chars().take(4000).collect();
            let fields = [
                ("kind", "Panic".to_owned()),
                ("version", crate::help::shown_version().to_owned()),
                ("os", "Android".to_owned()),
                ("what", c.note.clone()),
                ("report", format!("```\n{report}\n```")),
            ];
            let url = fields.iter().fold(
                format!("{}/issues/new?template=crash.yml", crate::help::REPO),
                |url, (k, v)| format!("{url}&{k}={}", enc(v)),
            );
            crate::launch::open(url);
        }
        // Back closes it for now (asked again at the next start); only a choice puts it away.
        let done = send || skip || bar.nav;
        if (send || skip)
            && let Some(f) = crash_file()
        {
            // Kept beside the logs under another name, never asked about again.
            let _ = std::fs::rename(&f, f.with_file_name("crash-seen.log"));
        }
        done
    }
}

/// A page's content on a wide screen (a tablet, a phone on its side): at most 840 dp wide,
/// centred, rather than rows stretched across it.
fn capped(r: egui::Rect) -> egui::Rect {
    let w = r.width().min(840.0);
    egui::Rect::from_center_size(r.center(), egui::vec2(w, r.height()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_parse_and_days_read() {
        assert_eq!(parse_time("7:05"), Some((7, 5, 0)));
        assert_eq!(parse_time("24:00"), None);
        assert_eq!(days_text(&[true; 7]), "Every day");
        assert_eq!(
            days_text(&[false, true, true, true, true, true, false]),
            "Weekdays"
        );
    }

    #[test]
    fn raw_network_errors_become_plain() {
        let raw = "cannot connect to the server (failed to lookup address information: No address associated with hostname)";
        assert_eq!(
            plain_error(raw),
            "The site wasn't found. Check the address."
        );
        assert!(plain_error("the server answered 404 Not Found").contains("404"));
        assert_eq!(plain_error("disk full"), "disk full");
    }
}
