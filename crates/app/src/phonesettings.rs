//! The phone's Settings (phone.rs's Settings tab and its pages): a list of categories, each
//! opening a full-screen page of rows built from phonekit's parts, as Android's settings are:
//! a switch row for each on/off setting, a row that opens a dialog for a number or a choice, a
//! row that opens Android's folder picker; the language as a full-screen searchable list. Every
//! change applies at once through the app's own paths (`apply_options`, the torrent settings'
//! and the commands'), as the desktop's Options window applies its OK. The pages the desktop has
//! in its Options window only (Proxy / Socks, Sites Logins, the exceptions, the download limits,
//! the DNS, Archives, the dates and times) are phoneoptions.rs's: the desktop's Options window
//! never opens on a phone.

use super::*;
use crate::app::phone::Ico;
use crate::app::phoneoptions::{FormKind, MoreEdit, MoreTap};
use crate::phonekit::{self as kit, Bar, Dialog, DialogOut, Form, Nav, Row, Trailing};

/// A category of the phone's Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Section {
    General,
    Downloads,
    Connection,
    Torrents,
    Videos,
    Browser,
    Notifications,
    Appearance,
    About,
    /// Archives (extracting, testing, passwords).
    Archives,
    /// Link grabber's settings (a page of its own, not Archives').
    Grabber,
    /// Connection's pages: Proxy / Socks, Sites Logins.
    Proxy,
    Logins,
    /// Connection's Accounts (the debrid services') and its Add an account page.
    Accounts,
    AccountAdd,
    /// Connection's Site rules, and a rule's page.
    SiteRules,
    SiteRule,
    /// Sites Logins → Allowed certificates.
    Certs,
    /// Export and import (#1891): the settings to a file or as text, and back.
    Transfer,
}

impl Section {
    /// The categories Settings lists.
    const ALL: [Section; 12] = [
        Section::General,
        Section::Downloads,
        Section::Connection,
        Section::Torrents,
        Section::Videos,
        Section::Archives,
        Section::Grabber,
        Section::Browser,
        Section::Notifications,
        Section::Appearance,
        Section::Transfer,
        Section::About,
    ];

    /// Every page, those a category opens too (for `/show phone-settings:<name>`).
    const PAGES: [Section; 19] = [
        Section::General,
        Section::Downloads,
        Section::Connection,
        Section::Torrents,
        Section::Videos,
        Section::Archives,
        Section::Grabber,
        Section::Browser,
        Section::Notifications,
        Section::Appearance,
        Section::About,
        Section::Proxy,
        Section::Logins,
        Section::Accounts,
        Section::AccountAdd,
        Section::SiteRules,
        Section::SiteRule,
        Section::Certs,
        Section::Transfer,
    ];

    fn title(self) -> &'static str {
        use crate::i18n::t;
        match self {
            Section::General => t("General"),
            Section::Downloads => t("Downloads"),
            Section::Connection => t("Connection"),
            Section::Torrents => t("Torrents"),
            Section::Videos => t("Videos"),
            Section::Browser => t("Browser"),
            // i18n: the phone's Settings: the page of the notifications' settings
            Section::Notifications => t("Notifications"),
            Section::Appearance => t("Look"),
            // i18n: the phone's Settings: the page of the app's version, its policy and its links
            Section::About => t("About"),
            Section::Archives => t("Archives"),
            Section::Grabber => t("Link grabber"),
            Section::Proxy => t("Proxy / Socks"),
            Section::Logins => t("Site logins"),
            Section::Accounts => t("Accounts"),
            Section::AccountAdd => t("Add an account"),
            Section::SiteRules => t("Site rules"),
            // i18n: the phone's page of one site rule (its site, User-Agent, headers, proxy)
            Section::SiteRule => t("Site rule"),
            Section::Certs => t("Allowed certificates"),
            // i18n: the phone's Settings: the page that exports the settings to a file or as text, and imports them
            Section::Transfer => t("Export and import"),
        }
    }

    fn icon(self) -> Ico {
        match self {
            Section::General => Ico::Gear,
            Section::Downloads => Ico::Folder,
            Section::Connection => Ico::Link,
            Section::Torrents => Ico::Magnet,
            Section::Videos => Ico::Play,
            Section::Browser => Ico::Globe,
            Section::Notifications => Ico::Bell,
            Section::Appearance => Ico::Palette,
            Section::About => Ico::Info,
            Section::Archives => Ico::File,
            Section::Grabber => Ico::Search,
            Section::Proxy => Ico::Link,
            Section::Logins | Section::Accounts | Section::AccountAdd => Ico::Shield,
            Section::SiteRules | Section::SiteRule => Ico::Globe,
            Section::Certs => Ico::Shield,
            Section::Transfer => Ico::Copy,
        }
    }

    /// Its name for `/show phone-settings:<name>` (screenshots, tests).
    pub(crate) fn named(name: &str) -> Option<Section> {
        Section::PAGES
            .into_iter()
            .find(|s| format!("{s:?}").eq_ignore_ascii_case(name))
    }
}

/// What a number or choice dialog of a settings page edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Edit {
    Connections,
    SpeedKb,
    Duplicate,
    TorrentPort,
    UploadKb,
    Ratio,
    Minutes,
    /// Discussion #2746: the number of other seeds sharing stops at.
    Seeds,
    /// #2654: Torrent settings → Encryption.
    Encryption,
}

/// A settings page (one [`Section`]), with the dialog or form open over it.
pub(crate) struct SettingsPage {
    pub(crate) section: Section,
    dialog: Option<(Edit, Dialog)>,
    /// A dialog of the pages phoneoptions.rs fills.
    pub(crate) more_dialog: Option<Box<(MoreEdit, Dialog)>>,
    /// A form that makes or changes something (a login, an exception).
    pub(crate) form: Option<Box<(FormKind, Form)>>,
    /// The Add an account page's sign-in.
    account: Option<Box<crate::app::phoneoptions::AccountAdd>>,
    /// A site rule's page's fields.
    pub(crate) rule: Option<Box<crate::app::phoneoptions::RuleEditPage>>,
    /// Export and import's page (#1891): what it is doing, and an import's review.
    pub(crate) transfer: Option<Box<PhoneTransfer>>,
}

/// Export and import's page (#1891): its file picks, paste and import under way, and the review
/// of an import read, shown in the page's place until Apply or Cancel.
#[derive(Default)]
pub(crate) struct PhoneTransfer {
    pub(crate) io: crate::settingsio::Transfer,
    pub(crate) review: Option<crate::settingsio::Review>,
}

impl SettingsPage {
    pub(crate) fn new(section: Section) -> Self {
        SettingsPage {
            section,
            dialog: None,
            more_dialog: None,
            form: None,
            account: (section == Section::AccountAdd).then(Default::default),
            rule: None,
            transfer: (section == Section::Transfer).then(Default::default),
        }
    }

    /// Back: its dialog or form closes first, an import's review too.
    pub(crate) fn back(&mut self) -> bool {
        self.dialog.take().is_some()
            || self.more_dialog.take().is_some()
            || self.form.take().is_some()
            || self
                .transfer
                .as_mut()
                .is_some_and(|t| t.review.take().is_some())
    }
}

/// The language page: every language by its own name, searchable.
#[derive(Default)]
pub(crate) struct LanguagePage {
    query: String,
}

/// A page's rows: what a tap on one asks for.
enum Tap {
    None,
    Flip(fn(&mut Settings)),
    Open(Edit),
    Cmd(Cmd),
    Section(Section),
    Language,
    Folder(Category),
    More(MoreTap),
    Theme(u8),
    Notifications,
}

/// Options' "If a duplicate download link is added:" in a phone's words (no dialogs on a phone):
/// the row's title and its four answers, in `duplicate_action`'s order (app.rs `duplicate_step`).
// i18n: the phone's Settings → General: a row; what happens when a link added is one already in the downloads list
const DUPLICATE_TITLE: &str = crate::i18n::mark("When a link is already in the list");
// i18n: the phone's Settings → Torrents: a row; the number of other seeds (peers that have the whole torrent) at which sharing stops
const SEEDS_TITLE: &str = crate::i18n::mark("Other seeds");
const DUPLICATE: [&str; 4] = [
    // i18n: the phone's Settings → General → "When a link is already in the list": a sheet asks each time
    crate::i18n::mark("Ask each time"),
    // i18n: the phone's Settings → General → "When a link is already in the list": the new download gets a numbered name (file (2).zip)
    crate::i18n::mark("Add it with a numbered name"),
    // i18n: the phone's Settings → General → "When a link is already in the list": the new download replaces the file of the one in the list
    crate::i18n::mark("Add it and replace the file"),
    // i18n: the phone's Settings → General → "When a link is already in the list": nothing is added; the one in the list goes on if it isn't finished
    crate::i18n::mark("Keep the one in the list, resumed if unfinished"),
];

/// What Settings' search finds (N7): each setting's words (the texts its row shows, in the
/// interface's language when searched) and the page it is on; the language by its own row.
const SEARCHED: &[(Option<Section>, &str)] = &[
    (
        Some(Section::General),
        "Offer to download links copied to the clipboard",
    ),
    (Some(Section::General), "Confirm before deleting downloads"),
    (Some(Section::General), "Ask before each download"),
    (
        Some(Section::General),
        "Add new downloads without starting them",
    ),
    (
        Some(Section::General),
        "Resume even if the file changed on the server",
    ),
    (Some(Section::General), DUPLICATE_TITLE),
    (Some(Section::General), "Write dates and times"),
    (Some(Section::General), "Date order:"),
    (Some(Section::General), "Clock:"),
    (Some(Section::General), "First day of the week:"),
    (Some(Section::Downloads), "Save to"),
    (Some(Section::Connection), "Connections per download"),
    (Some(Section::Connection), "Speed limiter"),
    (Some(Section::Connection), "Limit the download speed"),
    (Some(Section::Connection), "Exceptions:"),
    (Some(Section::Connection), "Download limits"),
    (Some(Section::Connection), "DNS:"),
    (
        Some(Section::Connection),
        "User-Agent for manually added downloads:",
    ),
    (Some(Section::Connection), "Scheduler"),
    (Some(Section::Proxy), "Proxy / Socks"),
    (Some(Section::Proxy), "Manual proxy/socks configuration"),
    (Some(Section::Proxy), "Use automatic configuration script"),
    (Some(Section::Logins), "Site logins"),
    (Some(Section::Certs), "Allowed certificates"),
    (Some(Section::SiteRules), "Site rules"),
    (Some(Section::Accounts), "Accounts"),
    (Some(Section::Accounts), "Debrid service accounts"),
    (
        Some(Section::Torrents),
        "Keep sharing torrents after they finish",
    ),
    (Some(Section::Torrents), "Upload limit"),
    (Some(Section::Torrents), "Share ratio"),
    (Some(Section::Torrents), SEEDS_TITLE),
    (Some(Section::Torrents), "Encryption:"),
    (Some(Section::Torrents), "Accept incoming connections"),
    (Some(Section::Torrents), "Find peers through the DHT"),
    (Some(Section::Torrents), "Map the port on the router (UPnP)"),
    (Some(Section::Torrents), "Torrent settings"),
    (Some(Section::Videos), "Embed chapters"),
    (Some(Section::Videos), "Split into chapters"),
    (
        Some(Section::Videos),
        "Put the video's thumbnail in the audio file as its cover",
    ),
    (
        Some(Section::Archives),
        "Extract archives when their download completes",
    ),
    (Some(Section::Archives), "Archive passwords..."),
    (Some(Section::Grabber), "Link grabber"),
    (Some(Section::Grabber), "Hide web pages"),
    (
        Some(Section::Grabber),
        crate::app::phoneoptions::CLICK_N_LOAD,
    ),
    (
        Some(Section::Notifications),
        "Android's notification settings",
    ),
    (Some(Section::Appearance), "Look"),
    (Some(Section::Appearance), "Dark"),
    (Some(Section::Transfer), crate::settingsio::EXPORT_FILE),
    (Some(Section::Transfer), crate::settingsio::COPY_TEXT),
    (Some(Section::Transfer), crate::settingsio::IMPORT_FILE),
    (Some(Section::Transfer), crate::settingsio::PASTE_TEXT),
    (Some(Section::About), "Check for updates"),
    (Some(Section::About), "Privacy policy"),
    (Some(Section::About), "Report a problem"),
    (Some(Section::About), "Licenses and credits"),
    (None, "Language"),
];

fn search_key() -> egui::Id {
    egui::Id::unique("phone-settings-search")
}

/// Its value, kept to one of the categories that have a folder of their own.
fn cat_dir_text(app: &App, c: Category) -> String {
    crate::i18n::ltr(&crate::dialogs::display_path(
        &app.settings.category_dir(c, &app.downloads),
    ))
}

/// "Port:" and the like: a label without its colon, as a row's title.
/// The settings page acting on a tap now (`phone_settings_page`), for what it opens.
fn drawing_key() -> egui::Id {
    egui::Id::unique("phone-settings-drawing")
}

/// Whether settings page `section` is acting on a tap now (what it opens goes over it).
pub(crate) fn acting(ctx: &egui::Context, section: Section) -> bool {
    ctx.data(|d| d.get_temp::<Option<Section>>(drawing_key()))
        .flatten()
        == Some(section)
}

fn no_colon(s: &str) -> &str {
    s.trim_end_matches([':', '：', ' '])
}

impl App {
    /// The Settings tab's page (in `page`, over the navigation bar): its top bar and the
    /// categories, each with its live summary, then Language.
    pub(super) fn phone_settings_home(&mut self, ui: &mut Ui, page: egui::Rect) {
        let t = kit::tones();
        let bar = egui::Rect::from_min_size(page.min, egui::vec2(page.width(), kit::dp::APP_BAR));
        let below = egui::Rect::from_min_max(pos2(page.min.x, bar.max.y), page.max);
        ui.painter().rect_filled(page, 0.0, t.surface);
        let mut body = ui.new_child(egui::UiBuilder::new().max_rect(below));
        body.set_clip_rect(below.intersect(ui.clip_rect()));
        let mut tap = Tap::None;
        let s = &self.settings;
        let lang = crate::i18n::info(crate::i18n::code())
            .map(|i| crate::i18n::isolate(i.native))
            .unwrap_or_default();
        let conns = crate::i18n::fmt(
            // i18n: the phone's Settings, under Connection: how many connections a download opens, "8 connections"
            crate::i18n::t("{n} connections per download"),
            &[("n", &crate::i18n::integer(u64::from(s.max_connections)))],
        );
        let look = if s.always_dark {
            crate::i18n::t("Dark")
        } else if s.dark_mode_support {
            crate::i18n::t("Follow the phone")
        } else {
            crate::i18n::t("Light")
        };
        let general = cat_dir_text(self, Category::General);
        let version = crate::i18n::fmt(
            crate::i18n::t("Version {version}"),
            &[("version", &crate::i18n::ltr(crate::help::shown_version()))],
        );
        let summary = |sec: Section| -> String {
            match sec {
                Section::Downloads => general.clone(),
                Section::Connection => conns.clone(),
                Section::Appearance => look.to_owned(),
                Section::About => version.clone(),
                _ => String::new(),
            }
        };
        // Search (N7): a field under the bar, and the settings whose words hold what is typed.
        let mut query: Option<String> = ui.ctx().data(|d| d.get_temp(search_key()));
        if let Some(q) = query.as_mut() {
            let field_h = kit::dp::ROW_ONE + 8.0;
            let field = egui::Rect::from_min_size(below.min, egui::vec2(below.width(), field_h));
            ui.painter().rect_filled(field, 0.0, t.surface);
            let r = kit::search_bar(
                ui,
                field.shrink2(egui::vec2(kit::dp::MARGIN, 4.0)),
                egui::Id::unique("phone-settings-search-field"),
                q,
                crate::i18n::t("Find"),
            );
            if !ui.ctx().data(|d| {
                d.get_temp::<bool>(search_key().with("focused"))
                    .unwrap_or(false)
            }) {
                r.request_focus();
                ui.ctx()
                    .data_mut(|d| d.insert_temp(search_key().with("focused"), true));
            }
            body = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_max(
                pos2(below.min.x, field.max.y),
                below.max,
            )));
            body.set_clip_rect(
                egui::Rect::from_min_max(pos2(below.min.x, field.max.y), below.max)
                    .intersect(ui.clip_rect()),
            );
        }
        let needle = query.as_deref().map(|q| q.trim().to_lowercase());
        let scroll = crate::phonekit::scroll(
            &mut body,
            egui::Id::unique("phone-settings-home"),
            egui::ScrollArea::vertical()
                .id_salt("phone-settings-home")
                .auto_shrink([false, false]),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add_space(8.0);
                if let Some(n) = needle.as_deref().filter(|n| !n.is_empty()) {
                    let mut any = false;
                    for (k, (sec, words)) in SEARCHED.iter().enumerate() {
                        if *words == crate::app::phoneoptions::CLICK_N_LOAD
                            && !crate::edition::CLICK_N_LOAD
                        {
                            continue;
                        }
                        let shown = no_colon(crate::i18n::t(words)).trim_end_matches(['.', '…']);
                        if !shown.to_lowercase().contains(n) && !words.to_lowercase().contains(n) {
                            continue;
                        }
                        any = true;
                        let page = sec.map_or(crate::i18n::t("Language"), Section::title);
                        let icon = sec.map_or(Ico::Language, Section::icon);
                        let row = Row::new(shown).summary(page).icon(icon);
                        if kit::row(ui, egui::Id::unique(("phone-settings-found", k)), &row)
                            .clicked()
                        {
                            tap = match sec {
                                Some(s) => Tap::Section(*s),
                                None => Tap::Language,
                            };
                        }
                    }
                    if !any {
                        // i18n: the phone's Settings search: nothing matches what was typed
                        let row =
                            Row::new(crate::i18n::t("No setting has these words")).enabled(false);
                        kit::row(ui, egui::Id::unique("phone-settings-found-none"), &row);
                    }
                    return;
                }
                for sec in Section::ALL {
                    let sum = summary(sec);
                    let row = Row::new(sec.title()).summary(&sum).icon(sec.icon());
                    if kit::row(ui, egui::Id::unique(("phone-settings", sec)), &row).clicked() {
                        tap = Tap::Section(sec);
                    }
                    if sec == Section::Appearance {
                        let row = Row::new(crate::i18n::t("Language"))
                            .summary(&lang)
                            .icon(Ico::Language);
                        if kit::row(ui, egui::Id::unique("phone-settings-lang"), &row).clicked() {
                            tap = Tap::Language;
                        }
                    }
                }
                ui.add_space(16.0);
            },
        );
        let scrolled = scroll.state.clamped_offset().y > 1.0;
        let searching = query.is_some();
        let actions: &[(Ico, &str)] = if searching {
            &[]
        } else {
            &[(Ico::Search, crate::i18n::t("Find"))]
        };
        let spec = Bar {
            title: crate::app::phone::Tab::Settings.label(),
            nav: if searching { Nav::Back } else { Nav::None },
            actions,
            scrolled,
            busy: false,
        };
        let out = kit::app_bar(ui, bar, egui::Id::unique("phone-settings-bar"), &spec);
        // Back leaves the search first (the app's Back reaches this page as Escape).
        let back = searching
            && (out.nav
                || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)));
        if out.action == Some(0) && !searching {
            query = Some(String::new());
        }
        if back || !matches!(tap, Tap::None) {
            query = None;
            ui.ctx()
                .data_mut(|d| d.remove::<bool>(search_key().with("focused")));
        }
        ui.ctx().data_mut(|d| match query {
            Some(q) => {
                d.insert_temp(search_key(), q);
            }
            None => d.remove::<String>(search_key()),
        });
        match tap {
            Tap::Section(sec) => {
                self.phone_open(phone::PhonePage::Settings(SettingsPage::new(sec)))
            }
            Tap::Language => self.phone_open(phone::PhonePage::Language(LanguagePage::default())),
            _ => {}
        }
    }

    /// A page pushed on the phone's page stack.
    pub(crate) fn phone_open(&mut self, page: phone::PhonePage) {
        self.phone_pages.push(page);
    }

    /// A settings page in `full`; true when its back arrow was tapped.
    pub(crate) fn phone_settings_page(
        &mut self,
        ui: &mut Ui,
        full: egui::Rect,
        p: &mut SettingsPage,
    ) -> bool {
        let t = kit::tones();
        ui.painter().rect_filled(full, 0.0, t.surface);
        let bar = egui::Rect::from_min_size(full.min, egui::vec2(full.width(), kit::dp::APP_BAR));
        let below = egui::Rect::from_min_max(pos2(full.min.x, bar.max.y), full.max);
        let mut body = ui.new_child(egui::UiBuilder::new().max_rect(below));
        body.set_clip_rect(below.intersect(ui.clip_rect()));
        let mut tap = Tap::None;
        let mut added = false;
        let scroll = crate::phonekit::scroll(
            &mut body,
            egui::Id::unique(("phone-settings-page", p.section)),
            egui::ScrollArea::vertical()
                .id_salt(("phone-settings-page", p.section))
                .auto_shrink([false, false]),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if let Some(a) = p.account.as_deref_mut() {
                    added = self.account_add_rows(ui, a);
                } else if let Some(r) = p.rule.as_deref_mut() {
                    added = self.rule_edit_rows(ui, r);
                } else if let Some(t) = p.transfer.as_deref_mut() {
                    self.transfer_rows(ui, t);
                } else {
                    tap = self.section_rows(ui, p.section);
                }
                ui.add_space(24.0);
            },
        );
        let scrolled = scroll.state.clamped_offset().y > 1.0;
        let spec = Bar {
            title: p.section.title(),
            nav: Nav::Back,
            actions: &[],
            scrolled,
            busy: false,
        };
        let back = kit::app_bar(ui, bar, egui::Id::unique("phone-settings-page-bar"), &spec).nav;
        // The page acting on its tap is off the stack while it is drawn: what it opens can tell
        // it is under it (Torrent settings, under Torrents).
        ui.ctx()
            .data_mut(|d| d.insert_temp(drawing_key(), Some(p.section)));
        self.settings_tap(tap, p, ui.ctx());
        ui.ctx()
            .data_mut(|d| d.insert_temp(drawing_key(), None::<Section>));
        self.settings_dialog(p, ui.ctx());
        self.more_dialogs(p, ui.ctx());
        back || added
    }

    /// Acts on a tap on a settings row.
    fn settings_tap(&mut self, tap: Tap, p: &mut SettingsPage, ctx: &egui::Context) {
        match tap {
            Tap::None => {}
            Tap::Section(sec) => {
                self.phone_open(phone::PhonePage::Settings(SettingsPage::new(sec)))
            }
            Tap::More(m) => self.more_tap(m, p),
            Tap::Flip(f) => {
                kit::haptic();
                let mut new = self.settings.clone();
                f(&mut new);
                self.phone_apply(new);
            }
            Tap::Open(edit) => {
                let s = &self.settings;
                let number = |title: &str, v: String, unit: Option<&str>, takes: String| {
                    Dialog::text(title, &takes, &v, true, unit)
                };
                let d = match edit {
                    Edit::Connections => number(
                        crate::i18n::t("Connections per download"),
                        s.max_connections.to_string(),
                        None,
                        range_text(1, u64::from(s.connection_limit())),
                    ),
                    Edit::SpeedKb => number(
                        crate::i18n::t("Top speed for each download"),
                        s.speed_limit_kb.to_string(),
                        Some(
                            // i18n: the phone's unit of a speed, kilobytes a second (the app writes speeds so everywhere)
                            crate::i18n::t("KB/s"),
                        ),
                        range_text(1, 10_000_000),
                    ),
                    Edit::TorrentPort => number(
                        no_colon(crate::i18n::t("Port:")),
                        if s.torrent_port == 0 {
                            String::new()
                        } else {
                            s.torrent_port.to_string()
                        },
                        None,
                        // i18n: the phone's Settings → Torrents → Port's dialog: the ports it takes, and empty for none fixed
                        crate::i18n::t("From 1 to 65535; empty for any free port").to_owned(),
                    ),
                    Edit::UploadKb => number(
                        crate::i18n::t("Upload limit"),
                        s.torrent_upload_kb.max(1).to_string(),
                        Some(
                            // i18n: the phone's unit of a speed, kilobytes a second (the app writes speeds so everywhere)
                            crate::i18n::t("KB/s"),
                        ),
                        range_text(1, 10_000_000),
                    ),
                    Edit::Ratio => number(
                        crate::i18n::t("Share ratio"),
                        format!("{:.2}", f64::from(s.torrent_stop_ratio.max(1)) / 100.0),
                        None,
                        // i18n: the phone's Settings → Torrents → Share ratio's dialog: what it takes (uploaded / downloaded, 2 = twice the torrent's size)
                        crate::i18n::t("Uploaded ÷ downloaded, more than 0 (2: twice its size)")
                            .to_owned(),
                    ),
                    Edit::Minutes => number(
                        crate::i18n::t("Sharing time"),
                        s.torrent_stop_minutes.max(1).to_string(),
                        Some(crate::i18n::t("minutes")),
                        range_text(1, 1_000_000),
                    ),
                    Edit::Seeds => number(
                        crate::i18n::t(SEEDS_TITLE),
                        s.torrent_stop_seeds.max(1).to_string(),
                        None,
                        range_text(1, 10_000),
                    ),
                    Edit::Encryption => Dialog::choice(
                        no_colon(crate::i18n::t("Encryption:")),
                        crate::torrentdlg::ENCRYPTION
                            .iter()
                            .map(|o| crate::i18n::t(o).to_owned())
                            .collect(),
                        Some(crate::torrentdlg::encryption_index(s.torrent_encryption)),
                    ),
                    Edit::Duplicate => Dialog::choice(
                        crate::i18n::t(DUPLICATE_TITLE),
                        DUPLICATE
                            .iter()
                            .map(|o| crate::i18n::t(o).to_owned())
                            .collect(),
                        Some(usize::from(s.duplicate_action)),
                    ),
                };
                p.dialog = Some((edit, d));
            }
            Tap::Cmd(c) => self.run(c, None, ctx),
            Tap::Language => self.phone_open(phone::PhonePage::Language(LanguagePage::default())),
            Tap::Folder(cat) => {
                let from = self.settings.category_dir(cat, &self.downloads);
                crate::winui::start_pick(ctx, &format!("phone-folder-{}", cat.key()), move || {
                    crate::winui::file_dialog("")
                        .set_directory(from)
                        .pick_folder()
                });
            }
            Tap::Theme(k) => {
                kit::haptic();
                let mut new = self.settings.clone();
                (new.dark_mode_support, new.always_dark) = match k {
                    0 => (true, false),
                    1 => (false, false),
                    _ => (new.dark_mode_support, true),
                };
                self.theme_checked = None;
                self.phone_apply(new);
            }
            Tap::Notifications => {
                open_notification_settings();
            }
        }
        // A folder picked in Android's picker (a frame or more later).
        for cat in Category::all() {
            if let Some(dir) = crate::winui::picked(ctx, &format!("phone-folder-{}", cat.key())) {
                let mut new = self.settings.clone();
                new.set_category_dir(cat, Some(dir.display().to_string()));
                self.phone_apply(new);
            }
        }
    }

    /// The open dialog over a settings page, and its answer applied.
    fn settings_dialog(&mut self, p: &mut SettingsPage, ctx: &egui::Context) {
        let Some((edit, d)) = &mut p.dialog else {
            return;
        };
        let edit = *edit;
        let out = kit::dialog(ctx, egui::Id::unique(("phone-settings-dialog", edit)), d);
        let mut new = self.settings.clone();
        let range = range_text;
        let done = match out {
            DialogOut::Open => false,
            DialogOut::Cancelled | DialogOut::Confirmed => true,
            DialogOut::Chose(k) => {
                if edit == Edit::Duplicate {
                    new.duplicate_action = k as u8;
                    self.phone_apply(new);
                } else if edit == Edit::Encryption {
                    new.torrent_encryption = crate::torrentdlg::encryption_of(k);
                    self.phone_apply(new);
                }
                true
            }
            DialogOut::Text(text) => {
                let int = text.parse::<u64>().ok();
                let ok = match edit {
                    Edit::Connections => {
                        let max = u64::from(new.connection_limit());
                        match int.filter(|n| (1..=max).contains(n)) {
                            Some(n) => {
                                new.max_connections = n as u32;
                                Ok(())
                            }
                            None => Err(range(1, max)),
                        }
                    }
                    Edit::SpeedKb | Edit::UploadKb => match int.filter(|n| *n >= 1) {
                        Some(n) => {
                            if edit == Edit::SpeedKb {
                                new.speed_limit_kb = n;
                            } else {
                                new.torrent_upload_kb = n;
                            }
                            Ok(())
                        }
                        None => Err(range(1, 10_000_000)),
                    },
                    Edit::TorrentPort => {
                        if text.is_empty() {
                            new.torrent_port = 0;
                            Ok(())
                        } else {
                            match int.filter(|n| (1..=65535).contains(n)) {
                                Some(n) => {
                                    new.torrent_port = n as u16;
                                    Ok(())
                                }
                                None => Err(range(1, 65535)),
                            }
                        }
                    }
                    Edit::Ratio => match text
                        .replace(',', ".")
                        .parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite() && *v > 0.0)
                    {
                        Some(v) => {
                            new.torrent_stop_ratio =
                                ((v * 100.0).round() as u32).clamp(1, 1_000_000);
                            Ok(())
                        }
                        None => Err(range(0, 10_000)),
                    },
                    Edit::Minutes => match int.filter(|n| *n >= 1) {
                        Some(n) => {
                            new.torrent_stop_minutes = n.min(u64::from(u32::MAX)) as u32;
                            Ok(())
                        }
                        None => Err(range(1, 1_000_000)),
                    },
                    Edit::Seeds => match int.filter(|n| (1..=10_000).contains(n)) {
                        Some(n) => {
                            new.torrent_stop_seeds = n as u32;
                            Ok(())
                        }
                        None => Err(range(1, 10_000)),
                    },
                    Edit::Duplicate | Edit::Encryption => Ok(()),
                };
                match ok {
                    Ok(()) => {
                        self.phone_apply(new);
                        true
                    }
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
    }

    /// New settings from a phone page, applied as Options' OK applies them, and what changed in
    /// the torrents' and the speed limiter's applied too.
    pub(crate) fn phone_apply(&mut self, new: Settings) {
        let before = self.settings.clone();
        self.apply_options(new);
        self.follow_running(&before);
    }

    /// What runs beside the settings follows a change of them made elsewhere than its own
    /// dialog (a phone's page, an import, #1891): the speed limiter, and the finished torrents'
    /// sharing with its limits (as Torrent settings' OK does).
    pub(crate) fn follow_running(&mut self, before: &Settings) {
        if (before.speed_limit_on, before.speed_limit_kb)
            != (self.settings.speed_limit_on, self.settings.speed_limit_kb)
        {
            self.apply_speed_limit();
        }
        let share = self.settings.torrent_keep_sharing;
        // Switched here or by an import: the person chose, and is never asked (#2577).
        if share != before.torrent_keep_sharing {
            self.settings.torrent_share_asked = true;
        }
        if (share, self.settings.sharing_limits())
            != (before.torrent_keep_sharing, before.sharing_limits())
            && (self.settings.shares_finished() || share != before.torrent_keep_sharing)
        {
            self.torrent_host.set_sharing(
                &self.rt,
                self.session_hashes(),
                self.complete_torrents(),
                share,
            );
        }
    }

    /// The rows of `section`'s page; what a tap asked for.
    fn section_rows(&mut self, ui: &mut Ui, section: Section) -> Tap {
        let s = self.settings.clone();
        let mut tap = Tap::None;
        let id = |k: &str| egui::Id::unique(("phone-setting-row", k));
        match section {
            Section::General => {
                switch(
                    ui,
                    &mut tap,
                    crate::i18n::t("Offer to download links copied to the clipboard"),
                    s.clipboard_autostart,
                    |s| s.clipboard_autostart = !s.clipboard_autostart,
                );
                switch(
                    ui,
                    &mut tap,
                    crate::i18n::t("Confirm before deleting downloads"),
                    s.confirm_delete,
                    |s| s.confirm_delete = !s.confirm_delete,
                );
                // The desktop's "Show start download dialog" and its two choices, in a phone's
                // words: the Add sheet (name, size, folder) before each download, or not. Starting
                // while it asks isn't offered: Android starts nothing behind it (app.rs
                // `EARLY_START`).
                switch_with(
                    ui,
                    &mut tap,
                    // i18n: the phone's Settings → General: a switch; on, each new download (shared, caught in the browser, from a link) opens a sheet with its name, size and folder before it starts
                    crate::i18n::t("Ask before each download"),
                    // i18n: the phone's Settings → General: what "Ask before each download" does
                    crate::i18n::t("Show its name, size and folder first"),
                    s.show_start_dialog,
                    |s| s.show_start_dialog = !s.show_start_dialog,
                );
                let quiet = Row::new(
                    // i18n: the phone's Settings → General: a switch, usable when "Ask before each download" is off; on, new downloads are only added to the list, not started
                    crate::i18n::t("Add new downloads without starting them"),
                )
                .summary(if s.show_start_dialog {
                    // i18n: the phone's Settings → General: why "Add new downloads without starting them" can't be changed now
                    crate::i18n::t("When \"Ask before each download\" is off")
                } else {
                    // i18n: the phone's Settings → General: what "Add new downloads without starting them" does
                    crate::i18n::t("Start them from the list when you want")
                })
                .trailing(Trailing::Switch(s.only_add_to_queue))
                .enabled(!s.show_start_dialog);
                if kit::row(ui, id("only-add"), &quiet).clicked() {
                    tap = Tap::Flip(|s| s.only_add_to_queue = !s.only_add_to_queue);
                }
                switch_with(
                    ui,
                    &mut tap,
                    // i18n: the phone's Settings → General: a switch; on, a paused download goes on even if the server says its file changed since it started (off: it starts over)
                    crate::i18n::t("Resume even if the file changed on the server"),
                    // i18n: the phone's Settings → General: what happens when "Resume even if the file changed on the server" is off
                    crate::i18n::t("Off: a changed file downloads again from the start"),
                    s.ignore_mtime,
                    |s| s.ignore_mtime = !s.ignore_mtime,
                );
                let dup = crate::i18n::t(
                    DUPLICATE
                        .get(usize::from(s.duplicate_action))
                        .copied()
                        .unwrap_or(DUPLICATE[0]),
                );
                let r = Row::new(crate::i18n::t(DUPLICATE_TITLE)).summary(dup);
                if kit::row(ui, id("duplicate"), &r).clicked() {
                    tap = Tap::Open(Edit::Duplicate);
                }
                // Not on a phone: starting with the computer, the notification area, the
                // browsers' capture, the global shortcut (Android has none of them).
                let more = self.regional_rows(ui);
                if !matches!(more, MoreTap::None) {
                    tap = Tap::More(more);
                }
            }
            Section::Downloads => {
                kit::section_header(ui, crate::i18n::t("Save to"));
                for cat in Category::all() {
                    // Torrents keep their own folder in Torrent settings' way; every category
                    // with a folder is listed.
                    let dir = cat_dir_text(self, cat);
                    let name = cat.shown();
                    let r = Row::new(&name).summary(&dir).icon(Ico::Folder);
                    if kit::row(ui, egui::Id::unique(("phone-cat-dir", cat.key())), &r).clicked() {
                        tap = Tap::Folder(cat);
                    }
                }
                kit::divider(ui, kit::dp::MARGIN);
                let general = Category::General.shown();
                let one = crate::i18n::fmt(
                    crate::i18n::t("Save every download in \"{category}\" category's folder"),
                    &[("category", general.as_str())],
                );
                switch(ui, &mut tap, &one, s.one_folder, |s| {
                    s.one_folder = !s.one_folder
                });
                // Not on a phone: "Show download complete dialog" (Android's notification says a
                // download finished, with Open; app.rs `complete_window`), the file's creation date and the "from the internet" mark
                // (Windows' and macOS' file systems keep them; Android's shared storage doesn't).
                // The categories, a tap away (a long press on a chip is a shortcut no one sees):
                // each opens its properties or its deletion, and Add category.
                kit::section_header(ui, crate::i18n::t("Categories"));
                for (k, cat) in Category::all().into_iter().enumerate() {
                    let name = cat.shown();
                    let types = cat.types_text();
                    let r = Row::new(&name).summary(&types).trailing(Trailing::Chevron);
                    if kit::row(ui, egui::Id::unique(("phone-category", cat.key())), &r).clicked() {
                        // One that can't be deleted (General, Torrents) has nothing to choose
                        // between: straight to its properties.
                        tap = if cat.editable() {
                            Tap::More(MoreTap::Edit(MoreEdit::Category(k)))
                        } else {
                            Tap::Cmd(Cmd::CategoryProps(cat))
                        };
                    }
                }
                let r = Row::new(crate::i18n::t("Add category")).icon(Ico::Plus);
                if kit::row(ui, egui::Id::unique("phone-category-add"), &r).clicked() {
                    tap = Tap::Cmd(Cmd::AddCategory);
                }
            }
            Section::Connection => {
                let n = crate::i18n::integer(u64::from(s.max_connections));
                let r = Row::new(crate::i18n::t("Connections per download"))
                    .trailing(Trailing::Value(&n));
                if kit::row(ui, id("conns"), &r).clicked() {
                    tap = Tap::Open(Edit::Connections);
                }
                kit::section_header(ui, crate::i18n::t("Speed limiter"));
                switch(
                    ui,
                    &mut tap,
                    // i18n: the phone's Settings → Connection → Speed limiter: the switch that turns the limit below on
                    crate::i18n::t("Limit the download speed"),
                    s.speed_limit_on,
                    |s| s.speed_limit_on = !s.speed_limit_on,
                );
                // The limit by its name, its value under it (not in one desktop sentence).
                let kb = format!(
                    "{} {}",
                    crate::i18n::integer(s.speed_limit_kb),
                    crate::i18n::t("KB/s")
                );
                let r = Row::new(
                    // i18n: the phone's Settings → Connection → Speed limiter: the most each download may take (its value in KB/s under it)
                    crate::i18n::t("Top speed for each download"),
                )
                .summary(&kb)
                .enabled(s.speed_limit_on);
                if kit::row(ui, id("speed-kb"), &r).clicked() {
                    tap = Tap::Open(Edit::SpeedKb);
                }
                let more = self.connection_more_rows(ui);
                if !matches!(more, MoreTap::None) {
                    tap = Tap::More(more);
                }
                kit::divider(ui, kit::dp::MARGIN);
                let r = Row::new(crate::i18n::t("Scheduler"))
                    .icon(Ico::Clock)
                    .trailing(Trailing::Chevron);
                if kit::row(ui, id("scheduler"), &r).clicked() {
                    tap = Tap::Cmd(Cmd::Scheduler);
                }
            }
            Section::Torrents => {
                switch(
                    ui,
                    &mut tap,
                    crate::i18n::t("Keep sharing torrents after they finish"),
                    s.torrent_keep_sharing,
                    |s| s.torrent_keep_sharing = !s.torrent_keep_sharing,
                );
                // Each sharing limit is one setting: its switch (the limit in its summary), then
                // the limit itself, by its noun, opening its number dialog while it's on.
                let ratio = format!("{:.2}", f64::from(s.torrent_stop_ratio.max(1)) / 100.0);
                switch(
                    ui,
                    &mut tap,
                    // i18n: the phone's Settings → Torrents: a switch; the share ratio is under it
                    crate::i18n::t("Stop at a share ratio"),
                    s.torrent_stop_ratio_on,
                    |s| s.torrent_stop_ratio_on = !s.torrent_stop_ratio_on,
                );
                // i18n: the phone's Settings → Torrents: the share ratio sharing stops at (uploaded / downloaded)
                let r = Row::new(crate::i18n::t("Share ratio"))
                    .trailing(Trailing::Value(&ratio))
                    .enabled(s.torrent_stop_ratio_on);
                if kit::row(ui, id("ratio"), &r).clicked() {
                    tap = Tap::Open(Edit::Ratio);
                }
                let mins = sharing_time(s.torrent_stop_minutes.max(1));
                switch(
                    ui,
                    &mut tap,
                    // i18n: the phone's Settings → Torrents: a switch; the sharing time is under it
                    crate::i18n::t("Stop after a sharing time"),
                    s.torrent_stop_minutes_on,
                    |s| s.torrent_stop_minutes_on = !s.torrent_stop_minutes_on,
                );
                // i18n: the phone's Settings → Torrents: how long a finished torrent is shared
                let r = Row::new(crate::i18n::t("Sharing time"))
                    .trailing(Trailing::Value(&mins))
                    .enabled(s.torrent_stop_minutes_on);
                if kit::row(ui, id("minutes"), &r).clicked() {
                    tap = Tap::Open(Edit::Minutes);
                }
                // Discussion #2746: enough other seeds have the whole torrent.
                let seeds = s.torrent_stop_seeds.max(1).to_string();
                switch(
                    ui,
                    &mut tap,
                    // i18n: the phone's Settings → Torrents: a switch; the number of other seeds (peers with the whole torrent) is under it
                    crate::i18n::t("Stop once enough other seeds share it"),
                    s.torrent_stop_seeds_on,
                    |s| s.torrent_stop_seeds_on = !s.torrent_stop_seeds_on,
                );
                let r = Row::new(crate::i18n::t(SEEDS_TITLE))
                    .trailing(Trailing::Value(&seeds))
                    .enabled(s.torrent_stop_seeds_on);
                if kit::row(ui, id("seeds"), &r).clicked() {
                    tap = Tap::Open(Edit::Seeds);
                }
                // #2577: a phone shares over Wi-Fi only, and at most half its upload speed.
                switch(
                    ui,
                    &mut tap,
                    // i18n: the phone's Settings → Torrents: a switch: finished torrents are shared over Wi-Fi only, never over mobile data or a hotspot
                    crate::i18n::t("Share over Wi-Fi only"),
                    s.torrent_metered_pause,
                    |s| s.torrent_metered_pause = !s.torrent_metered_pause,
                );
                switch(
                    ui,
                    &mut tap,
                    // i18n: the phone's Settings → Torrents: a switch: all torrents together upload at most half of the connection's upload speed, which MDM measures
                    crate::i18n::t("Use at most half of my upload speed"),
                    s.torrent_upload_auto,
                    |s| s.torrent_upload_auto = !s.torrent_upload_auto,
                );
                kit::section_header(ui, crate::i18n::t("Connection"));
                switch(
                    ui,
                    &mut tap,
                    crate::i18n::t("Accept incoming connections"),
                    s.torrent_incoming,
                    |s| s.torrent_incoming = !s.torrent_incoming,
                );
                let port = if s.torrent_port == 0 {
                    // i18n: the phone's Settings → Torrents → Port: no fixed port; a free one is picked at each start
                    crate::i18n::t("Any free port").to_owned()
                } else {
                    s.torrent_port.to_string()
                };
                let r = Row::new(no_colon(crate::i18n::t("Port:")))
                    .trailing(Trailing::Value(&port))
                    .enabled(s.torrent_incoming);
                if kit::row(ui, id("port"), &r).clicked() {
                    tap = Tap::Open(Edit::TorrentPort);
                }
                switch(
                    ui,
                    &mut tap,
                    crate::i18n::t("Map the port on the router (UPnP)"),
                    s.torrent_upnp,
                    |s| s.torrent_upnp = !s.torrent_upnp,
                );
                switch(
                    ui,
                    &mut tap,
                    crate::i18n::t("Connect over uTP too"),
                    s.torrent_utp,
                    |s| s.torrent_utp = !s.torrent_utp,
                );
                switch(
                    ui,
                    &mut tap,
                    crate::i18n::t("Find peers through the DHT"),
                    s.torrent_dht,
                    |s| s.torrent_dht = !s.torrent_dht,
                );
                switch(
                    ui,
                    &mut tap,
                    crate::i18n::t("Find peers on the local network"),
                    s.torrent_lsd,
                    |s| s.torrent_lsd = !s.torrent_lsd,
                );
                // #2654: protocol encryption, a choice of three.
                let enc = crate::i18n::t(
                    crate::torrentdlg::ENCRYPTION
                        [crate::torrentdlg::encryption_index(s.torrent_encryption)],
                );
                let r = Row::new(no_colon(crate::i18n::t("Encryption:"))).summary(enc);
                if kit::row(ui, id("encryption"), &r).clicked() {
                    tap = Tap::Open(Edit::Encryption);
                }
                switch(
                    ui,
                    &mut tap,
                    crate::i18n::t("Use the proxy"),
                    s.torrent_proxy,
                    |s| s.torrent_proxy = !s.torrent_proxy,
                );
                kit::section_header(ui, crate::i18n::t("Speed limiter"));
                let kb = format!(
                    "{} {}",
                    crate::i18n::integer(s.torrent_upload_kb.max(1)),
                    crate::i18n::t("KB/s")
                );
                // One setting, as the sharing limits: its switch, then the limit by its noun
                // with its value.
                switch(
                    ui,
                    &mut tap,
                    // i18n: the phone's Settings → Torrents: a switch; the upload limit is under it
                    crate::i18n::t("Limit uploading"),
                    s.torrent_upload_on,
                    |s| s.torrent_upload_on = !s.torrent_upload_on,
                );
                // i18n: the phone's Settings → Torrents: the speed all torrents upload at, at most
                let r = Row::new(crate::i18n::t("Upload limit"))
                    .trailing(Trailing::Value(&kb))
                    .enabled(s.torrent_upload_on);
                if kit::row(ui, id("upload"), &r).clicked() {
                    tap = Tap::Open(Edit::UploadKb);
                }
                switch(
                    ui,
                    &mut tap,
                    crate::i18n::t("Stop the torrent engine when no torrent is running"),
                    s.torrent_stop_idle,
                    |s| s.torrent_stop_idle = !s.torrent_stop_idle,
                );
                // The block list's and the public tracker list's addresses, and own trackers:
                // in the full Torrent settings.
                let r = Row::new(crate::i18n::t("Torrent settings")).trailing(Trailing::Chevron);
                if kit::row(ui, id("torrent-all"), &r).clicked() {
                    tap = Tap::Cmd(Cmd::TorrentSettings);
                }
            }
            Section::Videos => {
                switch(
                    ui,
                    &mut tap,
                    crate::i18n::t("Embed chapters"),
                    s.video_chapters,
                    |s| s.video_chapters = !s.video_chapters,
                );
                switch(
                    ui,
                    &mut tap,
                    crate::i18n::t("Split into chapters"),
                    s.video_split_chapters,
                    |s| s.video_split_chapters = !s.video_split_chapters,
                );
                switch(
                    ui,
                    &mut tap,
                    crate::i18n::t("Put the video's thumbnail in the audio file as its cover"),
                    s.video_cover,
                    |s| s.video_cover = !s.video_cover,
                );
                // The subtitles and the sound's language are chosen for each video in its
                // Download video page; the browsers' cookies don't apply (no desktop browser).
            }
            Section::Browser => {
                tap = self.browser_rows(ui);
            }
            Section::Notifications => {
                // i18n: the phone's Settings → Notifications: a row that opens Android's own settings of MDM's notifications
                // Whether they show now, and what it means when they don't (N9).
                #[cfg(target_os = "android")]
                let state = crate::android::notifications();
                #[cfg(not(target_os = "android"))]
                let state = "on";
                let summary = if state == "on" {
                    // i18n: the phone's Settings → Notifications: the downloads' notifications show
                    crate::i18n::t("On: how downloads go, and when they finish or fail")
                } else {
                    // i18n: the phone's Settings → Notifications: they are off, and what that means
                    crate::i18n::t(
                        "Off: you won't see how downloads go, and Android may stop them when you leave the app",
                    )
                };
                let r = Row::new(crate::i18n::t("Android's notification settings"))
                    .summary(summary)
                    .icon(Ico::Bell)
                    .trailing(Trailing::Chevron);
                if kit::row(ui, id("notifications"), &r).clicked() {
                    tap = Tap::Notifications;
                }
                // Not here: the desktop's "Download complete" window; the notification says it.
            }
            Section::Appearance => {
                tap = theme_cards(ui, &s).map_or(Tap::None, Tap::Theme);
            }
            // MDM itself: the desktop's About window and Help menu's links, as one page.
            Section::About => self.about_rows(ui),
            // Its own rows (`transfer_rows`), drawn with the page's state.
            Section::Transfer => {}
            Section::Archives
            | Section::Grabber
            | Section::Proxy
            | Section::Logins
            | Section::Accounts
            | Section::AccountAdd
            | Section::SiteRules
            | Section::SiteRule
            | Section::Certs => {
                let more = match section {
                    Section::Archives => self.archives_rows(ui),
                    Section::Grabber => self.grabber_rows(ui),
                    Section::Proxy => self.proxy_rows(ui),
                    Section::Accounts => self.accounts_rows(ui),
                    Section::SiteRules => self.site_rules_rows(ui),
                    Section::Certs => self.certs_rows(ui),
                    _ => self.logins_rows(ui),
                };
                if !matches!(more, MoreTap::None) {
                    tap = Tap::More(more);
                }
            }
        }
        tap
    }

    /// Settings → Browser: the browser's own settings, through its hook (`phone::set_browser_
    /// settings`); disabled, with what says why, while there is no browser.
    fn browser_rows(&mut self, ui: &mut Ui) -> Tap {
        let hook = phone::browser_settings();
        let coming = crate::i18n::t("The browser is coming soon");
        for (k, item) in phone::BrowserSetting::ALL.into_iter().enumerate() {
            let state = hook.map(|h| h.state(item));
            let summary = state.as_ref().and_then(|s| s.summary.clone());
            let mut r = Row::new(item.title())
                .summary(
                    summary
                        .as_deref()
                        .unwrap_or(if hook.is_some() { "" } else { coming }),
                )
                .enabled(hook.is_some());
            if let Some(on) = state.as_ref().and_then(|s| s.on) {
                r = r.trailing(Trailing::Switch(on));
            }
            if kit::row(ui, egui::Id::unique(("phone-browser-setting", k)), &r).clicked()
                && let Some(h) = hook
            {
                h.act(item);
            }
        }
        Tap::None
    }

    /// The language page in `full`; true when it closes (back, or a language chosen).
    pub(crate) fn phone_language_page(
        &mut self,
        ui: &mut Ui,
        full: egui::Rect,
        p: &mut LanguagePage,
    ) -> bool {
        let t = kit::tones();
        let ctx = ui.ctx().clone();
        // Every language by its own name: every script's font loaded while the page shows (the
        // desktop's language window does the same; back to the interface's own when it goes).
        crate::theme::all_scripts(&ctx);
        // The names wait for their scripts' fonts (read beside the window's thread): drawn
        // before, they were empty boxes for a moment (#2481).
        let fonts_in = crate::theme::all_scripts_ready();
        ui.painter().rect_filled(full, 0.0, t.surface);
        let bar = egui::Rect::from_min_size(full.min, egui::vec2(full.width(), kit::dp::APP_BAR));
        // The search field under the bar: as tall as a row, filled.
        let field_h = (kit::Type::BodyLarge.line() + 24.0).max(kit::dp::ROW_ONE);
        let field_row = egui::Rect::from_min_size(
            pos2(full.min.x, bar.max.y),
            egui::vec2(full.width(), field_h + 8.0),
        );
        let field = field_row.shrink2(egui::vec2(kit::dp::MARGIN, 4.0));
        ui.painter()
            .rect_filled(field, field.height() / 2.0, t.container_high);
        crate::app::phone::icon(
            ui.painter(),
            pos2(kit::start_x(field, 28.0), field.center().y),
            kit::dp::ICON,
            Ico::Search,
            t.on_surface_variant,
            1.8,
        );
        let text_rect = if crate::i18n::rtl() {
            egui::Rect::from_min_max(
                field.min + egui::vec2(16.0, 0.0),
                pos2(field.max.x - 52.0, field.max.y),
            )
        } else {
            egui::Rect::from_min_max(
                pos2(field.min.x + 52.0, field.min.y),
                field.max - egui::vec2(16.0, 0.0),
            )
        };
        // Selected as every field on the phone is (#2556).
        let _ = crate::phonesel::text_edit(ui, text_rect, &mut p.query, |e| {
            e.font(kit::Type::BodyLarge.font())
                .text_color(t.on_surface)
                .frame(egui::Frame::NONE)
                .hint_text(
                    egui::RichText::new(crate::i18n::t("Find"))
                        .font(kit::Type::BodyLarge.font())
                        .color(t.on_surface_variant),
                )
                .align(egui::Align2([
                    if crate::i18n::rtl() {
                        egui::Align::RIGHT
                    } else {
                        egui::Align::LEFT
                    },
                    egui::Align::Center,
                ]))
                .id(egui::Id::unique("phone-language-search"))
        });
        let below = egui::Rect::from_min_max(pos2(full.min.x, field_row.max.y), full.max);
        let mut body = ui.new_child(egui::UiBuilder::new().max_rect(below));
        body.set_clip_rect(below.intersect(ui.clip_rect()));
        let needle = p.query.trim().to_lowercase();
        let current = self.settings.language.clone();
        let mut langs: Vec<crate::i18n::Info> = crate::i18n::languages()
            .into_iter()
            .filter_map(|(_, code, _)| crate::i18n::info(code))
            .filter(|i| {
                needle.is_empty()
                    || i.native.to_lowercase().contains(&needle)
                    || i.english.to_lowercase().contains(&needle)
                    || i.code.to_lowercase().contains(&needle)
            })
            .collect();
        langs.sort_by_key(|i| i.english);
        let mut chosen: Option<Option<&'static str>> = None;
        crate::phonekit::scroll(
            &mut body,
            egui::Id::unique("phone-language-list"),
            egui::ScrollArea::vertical()
                .id_salt("phone-language-list")
                .auto_shrink([false, false]),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if !fonts_in {
                    return;
                }
                if needle.is_empty() {
                    let system = crate::i18n::info(crate::i18n::system_code())
                        .map(|i| crate::i18n::isolate(i.native))
                        .unwrap_or_default();
                    // The phone's own language: the globe, not a flag.
                    let r = Row::new(crate::i18n::t("System default"))
                        .summary(&system)
                        .icon(Ico::Globe)
                        .trailing(Trailing::Check(current.is_none()));
                    if kit::row(ui, egui::Id::unique("phone-lang-system"), &r).clicked() {
                        chosen = Some(None);
                    }
                    kit::divider(ui, 0.0);
                }
                // Each language by its own name; under it its English name, only while the
                // interface is in English (in another, an English name would be a foreign word:
                // the catalogs have no names of languages).
                let english_ui = crate::i18n::code().starts_with("en");
                for i in &langs {
                    let native = crate::i18n::isolate(i.native);
                    let on = current
                        .as_deref()
                        .is_some_and(|c| c.eq_ignore_ascii_case(i.code));
                    // Its flag, the desktop's language window's own picture (langpick.rs); a
                    // language no country's flag stands for (Cherokee, Uyghur) has the
                    // language icon instead.
                    let flag = format!("bytes://flag-{}.svg", i.code);
                    let mut r = Row::new(&native).trailing(Trailing::Check(on));
                    if english_ui {
                        r = r.summary(i.english);
                    }
                    r = if NO_FLAG.contains(&i.code) {
                        r.icon(Ico::Language)
                    } else {
                        r.image(&flag, i.flag)
                    };
                    if kit::row(ui, egui::Id::unique(("phone-lang", i.code)), &r).clicked() {
                        chosen = Some(Some(i.code));
                    }
                }
                ui.add_space(24.0);
            },
        );
        let spec = Bar {
            title: crate::i18n::t("Language"),
            nav: Nav::Back,
            actions: &[],
            scrolled: false,
            busy: !fonts_in,
        };
        let back = kit::app_bar(ui, bar, egui::Id::unique("phone-language-bar"), &spec).nav;
        // Closing, it goes back over the page under it, its names still drawn: the phone's
        // stack lets every script's font go once it has gone (phone.rs).
        if let Some(code) = chosen {
            kit::haptic();
            self.run(Cmd::Language(code), None, &ctx);
            return true;
        }
        back
    }
}

/// An on/off setting's row: a tap anywhere on it flips it with `f`.
fn switch(ui: &mut Ui, tap: &mut Tap, title: &str, on: bool, f: fn(&mut Settings)) {
    let r = Row::new(title).trailing(Trailing::Switch(on));
    if kit::row(ui, egui::Id::unique(("phone-setting-switch", title)), &r).clicked() {
        *tap = Tap::Flip(f);
    }
}

/// Languages whose flag (a country's) doesn't stand for them: the language icon instead.
const NO_FLAG: [&str; 2] = ["chr", "ug"];

/// The numbers a number dialog takes ("From 1 to 32"): its field's label, and its error.
pub(crate) fn range_text(lo: u64, hi: u64) -> String {
    crate::i18n::fmt(
        // i18n: the phone's number dialogs: the numbers it takes, "1 to 32"
        crate::i18n::t("From {low} to {high}"),
        &[
            ("low", &crate::i18n::integer(lo)),
            ("high", &crate::i18n::integer(hi)),
        ],
    )
}

/// A sharing time as a person says it: 1440 minutes is "24 hours", 90 is "1 h 30 min".
pub(crate) fn sharing_time(minutes: u32) -> String {
    let (h, m) = (u64::from(minutes / 60), u64::from(minutes % 60));
    let hours = crate::i18n::tn(h, "{n} hour", "{n} hours");
    let mins = crate::i18n::tn(m, "{n} minute", "{n} minutes");
    match (h, m) {
        (0, _) => mins,
        (_, 0) => hours,
        _ => format!("{hours} {mins}"),
    }
}

/// [`switch`] with a summary under its title (its value, what it does).
fn switch_with(
    ui: &mut Ui,
    tap: &mut Tap,
    title: &str,
    summary: &str,
    on: bool,
    f: fn(&mut Settings),
) {
    let r = Row::new(title)
        .summary(summary)
        .trailing(Trailing::Switch(on));
    if kit::row(ui, egui::Id::unique(("phone-setting-switch", title)), &r).clicked() {
        *tap = Tap::Flip(f);
    }
}

/// Android's settings of MDM's notifications (a phone only).
fn open_notification_settings() {
    #[cfg(target_os = "android")]
    if let Err(e) = crate::android::open_with_system("notifications", "") {
        tracing::warn!("the app's notification settings: {e}");
    }
}

#[cfg(target_os = "android")]
impl App {
    /// What Settings → Look chose, for the browser's bars (#2478).
    pub(crate) fn phone_look(&self) -> crate::phonebrowser::Look {
        use crate::phonebrowser::Look;
        if self.settings.always_dark {
            Look::Dark
        } else if self.settings.dark_mode_support {
            Look::Phone
        } else {
            Look::Light
        }
    }
}

/// Settings → Look's theme cards: Follow the phone, Light, Dark, each a small picture of a page
/// in its colours; the one chosen outlined in the accent. The card a tap asks for.
fn theme_cards(ui: &mut Ui, s: &Settings) -> Option<u8> {
    let t = kit::tones();
    let chosen = if s.always_dark {
        2
    } else if s.dark_mode_support {
        0
    } else {
        1
    };
    let w = ui.available_width();
    let gap = 12.0;
    let card_w = (w - 2.0 * kit::dp::MARGIN - 2.0 * gap) / 3.0;
    let label_h = kit::Type::LabelLarge.line() + 12.0;
    let h = card_w * 1.5 + label_h;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, h + 24.0), egui::Sense::hover());
    let names = [
        // i18n: the phone's Settings → Look: the theme that is light or dark as the phone is
        crate::i18n::t("Follow the phone"),
        // i18n: the phone's Settings → Look: the light theme
        crate::i18n::t("Light"),
        // i18n: the phone's Settings → Look: the dark theme
        crate::i18n::t("Dark"),
    ];
    // Each picture in its own mode's palette, whatever mode the app is in now.
    let light = (
        kit::LIGHT.surface,
        kit::LIGHT.container_highest,
        kit::LIGHT.primary,
    );
    let dark = (
        kit::DARK.surface,
        kit::DARK.container_highest,
        kit::DARK.primary,
    );
    let mut picked = None;
    for k in 0..3u8 {
        let x = kit::dp::MARGIN + (card_w + gap) * f32::from(k);
        let card = kit::from_start(kit::start_x(rect, x), rect.min.y + 12.0, card_w, h);
        let resp = ui.interact(
            card,
            egui::Id::unique(("phone-theme-card", k)),
            egui::Sense::click(),
        );
        let pic = egui::Rect::from_min_size(card.min, egui::vec2(card_w, card_w * 1.5));
        let p = ui.painter();
        // The picture: a page with a bar, two rows and a button.
        let draw =
            |p: &egui::Painter,
             r: egui::Rect,
             (bg, line, accent): (egui::Color32, egui::Color32, egui::Color32)| {
                p.rect_filled(r, 12.0, bg);
                let x0 = r.min.x + 8.0;
                let wl = r.width() - 16.0;
                p.rect_filled(
                    egui::Rect::from_min_size(pos2(x0, r.min.y + 10.0), egui::vec2(wl * 0.6, 6.0)),
                    3.0,
                    line,
                );
                for j in 0..3 {
                    let y = r.min.y + 26.0 + 14.0 * j as f32;
                    p.rect_filled(
                        egui::Rect::from_min_size(pos2(x0, y), egui::vec2(wl, 6.0)),
                        3.0,
                        line,
                    );
                }
                p.rect_filled(
                    egui::Rect::from_min_size(
                        pos2(r.max.x - 8.0 - wl * 0.45, r.max.y - 22.0),
                        egui::vec2(wl * 0.45, 12.0),
                    ),
                    6.0,
                    accent,
                );
            };
        if k == 0 {
            // Half light, half dark.
            draw(p, pic, light);
            let half = egui::Rect::from_min_max(pos2(pic.center().x, pic.min.y), pic.max);
            draw(&p.with_clip_rect(half), pic, dark);
        } else if k == 1 {
            draw(p, pic, light);
        } else {
            draw(p, pic, dark);
        }
        p.rect_stroke(
            pic,
            12.0,
            egui::Stroke::new(
                if k == chosen { 3.0 } else { 1.0 },
                if k == chosen {
                    t.primary
                } else {
                    t.outline_variant
                },
            ),
            egui::StrokeKind::Inside,
        );
        kit::pressed(ui, pic, &resp, 12.0, t.on_surface);
        let g = kit::label_galley(
            ui,
            names[usize::from(k)],
            kit::Type::LabelLarge.font(),
            t.on_surface,
            card_w,
        );
        let gh = g.size().y;
        ui.painter().galley(
            pos2(
                card.center().x - g.size().x / 2.0,
                pic.max.y + 6.0 + (label_h - 6.0 - gh) / 2.0,
            ),
            g,
            t.on_surface,
        );
        crate::winui::expose(
            &resp,
            egui::Role::RadioButton,
            names[usize::from(k)],
            true,
            Some(k == chosen),
        );
        if resp.clicked() && k != chosen {
            picked = Some(k);
        }
    }
    picked
}

impl App {
    /// Settings → Export and import (#1891): the settings to a file (in a folder picked) or as
    /// text, and back from either; an import read shows its review here, each change with its
    /// value now and the new one and its switch (#2600: a list's entries each with theirs, a
    /// group's row ticking its changes), until Apply (the changes ticked) or Cancel.
    fn transfer_rows(&mut self, ui: &mut Ui, x: &mut PhoneTransfer) {
        use crate::app::phoneoptions::note;
        use crate::settingsio as io;
        let ctx = ui.ctx().clone();
        if let Some(review) = x.io.poll(&ctx, &self.settings) {
            x.review = Some(review);
        }
        if let Some(review) = &mut x.review {
            let applied = review.applied();
            note(
                ui,
                &crate::i18n::tn(
                    applied as u64,
                    "This import changes {n} setting. Check it, then choose Apply.",
                    "This import changes {n} settings. Check them, then choose Apply.",
                ),
                false,
            );
            if review
                .changes
                .iter()
                .any(|c| c.risk == Some(io::Risk::Runs) && c.applies())
            {
                note(
                    ui,
                    crate::i18n::t(
                        "A setting that runs a program is not ticked: tick it only if you trust where the file comes from.",
                    ),
                    false,
                );
            }
            if review.newer {
                note(
                    ui,
                    crate::i18n::t(
                        "They come from a newer Mister Download Manager: what this version doesn't know is kept for when it is updated.",
                    ),
                    false,
                );
            }
            // "3 of 5 selected": the changes ticked of those a row stands for.
            let of = |n: usize, total: usize| {
                crate::i18n::fmt(
                    crate::i18n::t("{n} of {total} selected"),
                    &[
                        ("n", &crate::i18n::integer(n as u64)),
                        ("total", &crate::i18n::integer(total as u64)),
                    ],
                )
            };
            // What a tap asks for, done once the rows are drawn.
            enum Pick {
                All(bool),
                Group(std::ops::Range<usize>, bool),
                Change(usize),
                Item(usize, usize),
            }
            let mut pick = None;
            let everything = 0..review.changes.len();
            let all = review.tick(everything.clone()) == io::Tick::On;
            let count = of(review.ticked(), applied);
            let row = Row::new(crate::i18n::t("Select all"))
                .summary(&count)
                .trailing(Trailing::Switch(all));
            if kit::row(ui, egui::Id::unique("phone-settings-import-all"), &row).clicked() {
                pick = Some(Pick::All(!all));
            }
            let groups = review.groups();
            let risky = groups[0].len();
            for (g, group) in groups.into_iter().enumerate() {
                if group.is_empty() {
                    continue;
                }
                // What decides what runs, where files go and whom MDM connects to first, under
                // its heading; the rest under theirs (as on the desktop), each heading with a
                // row that ticks its group.
                if risky > 0 {
                    kit::section_header(
                        ui,
                        crate::i18n::t(if g == 0 {
                            io::FIRST_GROUP
                        } else {
                            io::OTHER_GROUP
                        }),
                    );
                    let on = review.tick(group.clone()) == io::Tick::On;
                    let ticked = review.changes[group.clone()]
                        .iter()
                        .filter(|c| c.tick() != io::Tick::Off)
                        .count();
                    let total = review.changes[group.clone()]
                        .iter()
                        .filter(|c| c.applies())
                        .count();
                    let count = of(ticked, total);
                    // i18n: the phone's Import settings: a group's row (under its heading) that ticks all its changes
                    let row = Row::new(crate::i18n::t("All of this group"))
                        .summary(&count)
                        .trailing(Trailing::Switch(on));
                    if kit::row(
                        ui,
                        egui::Id::unique(("phone-settings-import-group", g)),
                        &row,
                    )
                    .clicked()
                    {
                        pick = Some(Pick::Group(group.clone(), !on));
                    }
                }
                for i in group {
                    let c = &review.changes[i];
                    // The value the import gives, then the one it replaces: no arrow, which
                    // would point the wrong way in a right-to-left language. A list says how
                    // many of its entries are ticked; each entry follows on its own row.
                    let label = c.label();
                    let summary = if c.items.is_empty() {
                        crate::i18n::isolate(&c.new)
                    } else {
                        of(c.items.iter().filter(|it| it.on).count(), c.items.len())
                    };
                    let row = Row::new(&label)
                        .summary(&summary)
                        .trailing(Trailing::Switch(c.tick() == io::Tick::On))
                        .enabled(c.applies());
                    if kit::row(ui, egui::Id::unique(("phone-settings-import", i)), &row).clicked()
                    {
                        pick = Some(Pick::Change(i));
                    }
                    if c.items.is_empty() {
                        note(
                            ui,
                            &crate::i18n::fmt(
                                // i18n: the phone's Import settings, under the value a setting gets: its value before
                                crate::i18n::t("Now: {value}"),
                                &[("value", &crate::i18n::isolate(&c.now))],
                            ),
                            false,
                        );
                    }
                    let said = c.note();
                    if !said.is_empty() {
                        note(ui, &said, c.warns());
                    }
                    for (k, it) in c.items.iter().enumerate() {
                        let name = crate::i18n::isolate(&it.name);
                        let new = crate::i18n::isolate(&it.new_text());
                        let row = Row::new(&name)
                            .summary(&new)
                            .trailing(Trailing::Switch(it.on));
                        if kit::row(
                            ui,
                            egui::Id::unique(("phone-settings-import-item", i, k)),
                            &row,
                        )
                        .clicked()
                        {
                            pick = Some(Pick::Item(i, k));
                        }
                        note(
                            ui,
                            &crate::i18n::fmt(
                                crate::i18n::t("Now: {value}"),
                                &[("value", &crate::i18n::isolate(&it.now_text()))],
                            ),
                            false,
                        );
                    }
                }
            }
            if pick.is_some() {
                kit::haptic();
            }
            match pick {
                Some(Pick::All(on)) => review.set(everything, on),
                Some(Pick::Group(group, on)) => review.set(group, on),
                Some(Pick::Change(i)) => {
                    let on = review.changes[i].tick() != io::Tick::On;
                    review.changes[i].set(on);
                }
                Some(Pick::Item(i, k)) => {
                    let it = &mut review.changes[i].items[k];
                    it.on = !it.on;
                }
                None => {}
            }
            let ticked = review.ticked();
            ui.add_space(8.0);
            let apply = kit::wide_button(
                ui,
                egui::Id::unique("phone-settings-import-apply"),
                &crate::i18n::fmt(
                    crate::i18n::t("Apply {n} of {total}"),
                    &[
                        ("n", &crate::i18n::integer(ticked as u64)),
                        ("total", &crate::i18n::integer(applied as u64)),
                    ],
                ),
                kit::Style::Primary,
                ticked > 0,
                false,
            )
            .clicked();
            let cancel = kit::wide_button(
                ui,
                egui::Id::unique("phone-settings-import-cancel"),
                crate::i18n::t("Cancel"),
                kit::Style::Text,
                true,
                false,
            )
            .clicked();
            if apply && ticked > 0 {
                kit::haptic();
                if let Some(review) = x.review.take() {
                    // Only what is ticked; what changed here since the review began stays (as
                    // Options' OK keeps it).
                    let new =
                        Settings::merge_changes(&self.settings, &review.base, &review.picked());
                    let before = self.settings.clone();
                    self.phone_apply(new);
                    self.follow_look(&before, &ctx);
                    x.io.said = crate::i18n::tn(
                        ticked as u64,
                        // i18n: Import settings → Apply: done; {n} is how many settings changed
                        "{n} setting changed.",
                        "{n} settings changed.",
                    );
                    x.io.failed = false;
                }
            } else if cancel {
                x.review = None;
            }
            return;
        }
        note(
            ui,
            crate::i18n::t(
                "Take these settings to another computer or phone: save them in a file, or copy them as text to paste in a message or a note.",
            ),
            false,
        );
        let busy = x.io.busy();
        let rows = [
            (io::EXPORT_FILE, Ico::File),
            (io::COPY_TEXT, Ico::Copy),
            (io::IMPORT_FILE, Ico::Folder),
            (io::PASTE_TEXT, Ico::Copy),
        ];
        let mut tapped = None;
        for (k, (label, icon)) in rows.into_iter().enumerate() {
            let r = Row::new(no_ellipsis(crate::i18n::t(label)))
                .icon(icon)
                .enabled(!busy);
            if kit::row(ui, egui::Id::unique(("phone-settings-transfer", k)), &r).clicked() {
                tapped = Some(k);
            }
        }
        match tapped {
            Some(0) => io::Transfer::pick_export(&ctx),
            Some(1) => {
                kit::haptic();
                x.io.copy(&ctx, &self.settings);
            }
            Some(2) => io::Transfer::pick_import(&ctx),
            Some(3) => x.io.paste(),
            _ => {}
        }
        if busy {
            note(ui, crate::i18n::t("Reading..."), false);
        } else if !x.io.said.is_empty() {
            note(ui, &x.io.said.clone(), x.io.failed);
        }
        note(ui, crate::i18n::t(io::NEVER_INCLUDED), false);
    }
}

/// A row's title without the "..." a desktop button has (a phone's row opens what it opens).
fn no_ellipsis(s: &str) -> &str {
    s.trim_end_matches(['.', '…'])
}
