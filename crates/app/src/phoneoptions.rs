//! The phone's settings that the desktop has in its Options window only, built from phonekit's
//! parts (phonesettings.rs has the pages, this their rows, forms and dialogs): Connection's
//! exceptions, download limits and DNS; Proxy / Socks; Sites Logins; Archives and Link grabber;
//! the dates and times. Every change applies at once (`App::phone_apply`), as Android's settings
//! do; a form that makes something (a login, an exception) is a sheet with its one action.

use super::phonesettings::{Section, SettingsPage};
use super::*;
use crate::app::phone::Ico;
use crate::phonekit::{
    self as kit, Dialog, DialogOut, Form, FormField, FormOut, Keyboard, Row, Trailing,
};
use crate::settings::ProxyKind;

/// What a dialog of these pages edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum MoreEdit {
    DateOrder,
    Clock,
    WeekStart,
    LimitsMb,
    LimitsHours,
    Dns,
    ProxyKind,
    Subfolder,
    TestGb,
    FolderDepth,
    /// An account's place in the list: move it up or down, or remove it.
    Account(usize),
    /// An allowed certificate's place in the list: removed once confirmed.
    Cert(usize),
    /// A category (its place in `Category::all()`): its properties, or its deletion.
    Category(usize),
}

/// What a form of these pages makes or changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum FormKind {
    /// Connection → Exceptions: a server and its number of connections (the row's place when
    /// it edits one).
    Exception(Option<usize>),
    /// Sites Logins: a site or path, a user name and a password.
    Login(Option<usize>),
    /// Proxy / Socks → Manual: its server, port, and login.
    ProxyServer,
    /// Proxy / Socks → Automatic configuration script: its address.
    ProxyScript,
    /// Archives → Archive passwords: one password.
    ArchivePassword(Option<usize>),
    /// Link grabber → the types a folder's files are taken of.
    GrabberTypes,
    /// DNS → Another DNS...: its DNS over HTTPS address.
    DnsCustom,
    /// The User-Agent for the downloads added by hand.
    UserAgent,
}

/// A tap on one of these pages' rows.
pub(crate) enum MoreTap {
    None,
    Flip(fn(&mut Settings)),
    Edit(MoreEdit),
    Form(FormKind),
    Page(Section),
    /// A site rule's page: the rule's row (None: a new one).
    Rule(Option<usize>),
}

const DATE_ORDERS: [&str; 3] = [
    // i18n: a date's order: day first (30/10/2026)
    crate::i18n::mark("Day, month, year"),
    // i18n: a date's order: month first (10/30/2026)
    crate::i18n::mark("Month, day, year"),
    // i18n: a date's order: year first (2026-10-30)
    crate::i18n::mark("Year, month, day"),
];
const CLOCKS: [&str; 2] = [
    // i18n: a 12-hour clock, with an example
    crate::i18n::mark("12-hour (9:41 PM)"),
    // i18n: a 24-hour clock, with an example
    crate::i18n::mark("24-hour (21:41)"),
];
const WEEK_DAYS: [&str; 3] = [
    crate::i18n::mark("Sunday"),
    crate::i18n::mark("Monday"),
    crate::i18n::mark("Saturday"),
];
const PROXY_MODES: [&str; 4] = [
    crate::i18n::mark("No proxy/socks"),
    crate::i18n::mark("Use system settings"),
    crate::i18n::mark("Use automatic configuration script"),
    crate::i18n::mark("Manual proxy/socks configuration"),
];
const SUBFOLDERS: [&str; 3] = [
    crate::i18n::mark("Into a folder named after it, when it holds several things"),
    crate::i18n::mark("Always into a folder named after it"),
    crate::i18n::mark("Straight into the archive's folder"),
];

/// A label's colon taken off, for a row's title ("Date order:" → "Date order").
fn bare(s: &str) -> &str {
    s.trim_end_matches([':', '：', ' ', '.', '…'])
}

/// A switch row: a tap anywhere flips it with `f`.
fn switch(ui: &mut Ui, tap: &mut MoreTap, title: &str, on: bool, f: fn(&mut Settings)) {
    let r = Row::new(title).trailing(Trailing::Switch(on));
    if kit::row(ui, egui::Id::unique(("phone-more-switch", title)), &r).clicked() {
        *tap = MoreTap::Flip(f);
    }
}

/// A row showing a value, opening its dialog.
fn value_row(ui: &mut Ui, tap: &mut MoreTap, title: &str, value: &str, edit: MoreEdit, on: bool) {
    let r = Row::new(title).summary(value).enabled(on);
    if kit::row(ui, egui::Id::unique(("phone-more-value", edit)), &r).clicked() {
        *tap = MoreTap::Edit(edit);
    }
}

/// An "Add ..." row at a list's end.
fn add_row(ui: &mut Ui, tap: &mut MoreTap, title: &str, form: FormKind) {
    let r = Row::new(title).icon(Ico::Plus);
    if kit::row(ui, egui::Id::unique(("phone-more-add", form)), &r).clicked() {
        *tap = MoreTap::Form(form);
    }
}

/// The archive passwords, one a line, without the empty ones.
fn passwords(s: &Settings) -> Vec<String> {
    s.archive_passwords
        .lines()
        .map(str::to_owned)
        .filter(|p| !p.is_empty())
        .collect()
}

impl App {
    /// General's dates and times (the desktop's Regional page): the system's way, or the
    /// user's own date order, clock and first day of the week, with an example.
    pub(crate) fn regional_rows(&mut self, ui: &mut Ui) -> MoreTap {
        let reg = self.settings.regional;
        let mut tap = MoreTap::None;
        // i18n: Options → Regional: group box title
        kit::section_header(ui, crate::i18n::t("Write dates and times"));
        let r = Row::new(crate::i18n::t("As the system's region writes them"))
            .trailing(Trailing::Switch(!reg.custom));
        if kit::row(ui, egui::Id::unique("phone-regional-system"), &r).clicked() {
            tap = MoreTap::Flip(|s| s.regional.custom = !s.regional.custom);
        }
        let order = match reg.order {
            crate::regional::DateOrder::Dmy => 0,
            crate::regional::DateOrder::Mdy => 1,
            crate::regional::DateOrder::Ymd => 2,
        };
        let on = reg.custom;
        value_row(
            ui,
            &mut tap,
            bare(crate::i18n::t("Date order:")),
            crate::i18n::t(DATE_ORDERS[order]),
            MoreEdit::DateOrder,
            on,
        );
        value_row(
            ui,
            &mut tap,
            bare(crate::i18n::t("Clock:")),
            crate::i18n::t(CLOCKS[usize::from(reg.clock24)]),
            MoreEdit::Clock,
            on,
        );
        let day = match reg.week_start {
            1 => 1,
            6 => 2,
            _ => 0,
        };
        value_row(
            ui,
            &mut tap,
            bare(crate::i18n::t("First day of the week:")),
            crate::i18n::t(WEEK_DAYS[day]),
            MoreEdit::WeekStart,
            on,
        );
        let now = crate::clock::now().naive_local();
        let sample = crate::regional::format_with(crate::regional::effective(&reg), now);
        let sample = crate::i18n::ltr(&sample);
        let r = Row::new(bare(crate::i18n::t("Example:")))
            .summary(&sample)
            .enabled(false);
        kit::row(ui, egui::Id::unique("phone-regional-example"), &r);
        // #2674: every speed in Kbit/s, Mbit/s or Gbit/s, as on the desktop's Regional page.
        switch(
            ui,
            &mut tap,
            crate::i18n::t("Show download speeds in bits per second (Mbit/s)"),
            self.settings.speed_bits,
            |s| s.speed_bits = !s.speed_bits,
        );
        tap
    }

    /// Connection's rows the desktop's Connection page has: more than 32 connections, the
    /// exceptions by server, the download limits, the DNS, and the Proxy / Socks and Sites
    /// Logins pages.
    pub(crate) fn connection_more_rows(&mut self, ui: &mut Ui) -> MoreTap {
        let s = self.settings.clone();
        let mut tap = MoreTap::None;
        let locked = mdm_engine::download::MAX_CONNECTIONS;
        let line = crate::i18n::fmt(
            crate::i18n::t("Allow more than {n} connections"),
            &[("n", &crate::i18n::integer(locked as u64))],
        );
        switch(ui, &mut tap, &line, s.many_connections, |s| {
            s.many_connections = !s.many_connections;
            // Locked again: what went beyond comes back to the ceiling.
            if !s.many_connections {
                let cap = mdm_engine::download::MAX_CONNECTIONS;
                s.max_connections = s.max_connections.min(cap);
                for (_, n) in &mut s.conn_exceptions {
                    *n = (*n).min(cap);
                }
            }
        });
        kit::section_header(ui, bare(crate::i18n::t("Exceptions:")));
        for (i, (server, n)) in s.conn_exceptions.iter().enumerate() {
            let shown = crate::i18n::ltr(server);
            let count = crate::i18n::integer(u64::from(*n));
            let r = Row::new(&shown).trailing(Trailing::Value(&count));
            if kit::row(ui, egui::Id::unique(("phone-exception", i)), &r).clicked() {
                tap = MoreTap::Form(FormKind::Exception(Some(i)));
            }
        }
        // The caps the engine learned by itself: read only, they fade on their own.
        for (host, n) in self.host_limits.learned() {
            if s.conn_exceptions
                .iter()
                .any(|(h, _)| h.eq_ignore_ascii_case(&host))
            {
                continue;
            }
            let auto = crate::i18n::fmt(
                crate::i18n::t("{n} (auto)"),
                &[("n", &crate::i18n::integer(u64::from(n)))],
            );
            let shown = crate::i18n::ltr(&host);
            let r = Row::new(&shown).trailing(Trailing::Value(&auto));
            kit::row(ui, egui::Id::unique(("phone-learned", host.as_str())), &r);
        }
        // i18n: the phone's Settings → Connection: a row that adds a server with its own number of connections
        add_row(
            ui,
            &mut tap,
            crate::i18n::t("Add an exception"),
            FormKind::Exception(None),
        );
        kit::section_header(ui, crate::i18n::t("Download limits"));
        switch(
            ui,
            &mut tap,
            // i18n: the phone's Settings → Connection → Download limits: the switch that turns the limits below on
            crate::i18n::t("Limit how much is downloaded"),
            s.limits_on,
            |s| s.limits_on = !s.limits_on,
        );
        // i18n: the phone's Settings → Connection → Download limits: the most that may be downloaded in the time below
        let mb = format!("{} MB", crate::i18n::integer(u64::from(s.limits_mb)));
        value_row(
            ui,
            &mut tap,
            crate::i18n::t("Download at most"),
            &mb,
            MoreEdit::LimitsMb,
            s.limits_on,
        );
        let hours = crate::i18n::tn(u64::from(s.limits_hours), "{n} hour", "{n} hours");
        // i18n: the phone's Settings → Connection → Download limits: the time the most above counts over
        value_row(
            ui,
            &mut tap,
            crate::i18n::t("In every"),
            &hours,
            MoreEdit::LimitsHours,
            s.limits_on,
        );
        let r = Row::new(crate::i18n::t("Show warning before stopping downloads"))
            .trailing(Trailing::Switch(s.limits_warn))
            .enabled(s.limits_on);
        if kit::row(ui, egui::Id::unique("phone-limits-warn"), &r).clicked() {
            tap = MoreTap::Flip(|s| s.limits_warn = !s.limits_warn);
        }
        // i18n: the phone's Settings → Connection: the section of the User-Agent, the DNS, the proxy, the sites' logins and rules, the accounts
        kit::section_header(ui, crate::i18n::t("Network"));
        let ua = if s.user_agent.trim().is_empty() {
            // i18n: the phone's Settings → Connection: no User-Agent of the user's own is set (MDM's own is sent)
            crate::i18n::t("MDM's own").to_owned()
        } else {
            s.user_agent.trim().to_owned()
        };
        let r = Row::new(bare(crate::i18n::t(
            "User-Agent for manually added downloads:",
        )))
        .summary(&ua);
        if kit::row(ui, egui::Id::unique("phone-user-agent"), &r).clicked() {
            tap = MoreTap::Form(FormKind::UserAgent);
        }
        let names = crate::options::dns_names();
        let at = crate::options::dns_index(&s);
        // Another DNS: its address, rather than the choice's own name.
        let dns = if at > mdm_engine::dns::PRESETS.len() && !s.dns_doh_url.trim().is_empty() {
            crate::i18n::ltr(s.dns_doh_url.trim())
        } else {
            names.get(at).cloned().unwrap_or_default()
        };
        value_row(
            ui,
            &mut tap,
            bare(crate::i18n::t("DNS:")),
            &dns,
            MoreEdit::Dns,
            true,
        );
        let mode = crate::i18n::t(PROXY_MODES[usize::from(s.proxy_mode.min(3))]);
        let r = Row::new(crate::i18n::t("Proxy / Socks"))
            .summary(mode)
            .trailing(Trailing::Chevron);
        if kit::row(ui, egui::Id::unique("phone-proxy-page"), &r).clicked() {
            tap = MoreTap::Page(Section::Proxy);
        }
        let logins = crate::i18n::tn(
            s.site_logins.len() as u64,
            // i18n: the phone's Settings → Connection: how many sites have a saved login
            "{n} site",
            "{n} sites",
        );
        // i18n: the phone's Settings → Connection: a row opening the logins saved for sites
        let r = Row::new(crate::i18n::t("Site logins"))
            .summary(&logins)
            .trailing(Trailing::Chevron);
        if kit::row(ui, egui::Id::unique("phone-logins-page"), &r).clicked() {
            tap = MoreTap::Page(Section::Logins);
        }
        let rules = crate::i18n::tn(
            s.site_rules.len() as u64,
            // i18n: the phone's Settings → Connection: how many site rules there are
            "{n} rule",
            "{n} rules",
        );
        let r = Row::new(bare(crate::i18n::t("Site rules...")))
            .summary(&rules)
            .trailing(Trailing::Chevron);
        if kit::row(ui, egui::Id::unique("phone-site-rules-page"), &r).clicked() {
            tap = MoreTap::Page(Section::SiteRules);
        }
        let accounts = crate::i18n::tn(
            s.debrid_accounts.len() as u64,
            // i18n: the phone's Settings → Connection: how many debrid service accounts are saved
            "{n} account",
            "{n} accounts",
        );
        let r = Row::new(crate::i18n::t("Accounts"))
            .summary(&accounts)
            .trailing(Trailing::Chevron);
        if kit::row(ui, egui::Id::unique("phone-accounts-page"), &r).clicked() {
            tap = MoreTap::Page(Section::Accounts);
        }
        tap
    }

    /// Proxy / Socks: the four ways, and the manual proxy's server, type, protocols and the
    /// browser's proxy for intercepted downloads.
    pub(crate) fn proxy_rows(&mut self, ui: &mut Ui) -> MoreTap {
        let s = self.settings.clone();
        let mut tap = MoreTap::None;
        for (i, label) in PROXY_MODES.iter().enumerate() {
            let r = Row::new(crate::i18n::t(label))
                .trailing(Trailing::Radio(usize::from(s.proxy_mode) == i));
            if kit::row(ui, egui::Id::unique(("phone-proxy-mode", i)), &r).clicked()
                && usize::from(s.proxy_mode) != i
            {
                tap = match i {
                    0 => MoreTap::Flip(|s| set_proxy_mode(s, 0)),
                    1 => MoreTap::Flip(|s| set_proxy_mode(s, 1)),
                    // A script or a server first asked for, when none is set.
                    2 if s.proxy_script.trim().is_empty() => MoreTap::Form(FormKind::ProxyScript),
                    2 => MoreTap::Flip(|s| set_proxy_mode(s, 2)),
                    _ if s.proxy_host.trim().is_empty() => MoreTap::Form(FormKind::ProxyServer),
                    _ => MoreTap::Flip(|s| set_proxy_mode(s, 3)),
                };
            }
        }
        if s.proxy_mode == 2 {
            kit::section_header(ui, crate::i18n::t("Use automatic configuration script"));
            let script = crate::i18n::ltr(s.proxy_script.trim());
            // i18n: the phone's Settings → Proxy / Socks: the automatic configuration script's address
            let r = Row::new(crate::i18n::t("Script address")).summary(&script);
            if kit::row(ui, egui::Id::unique("phone-proxy-script"), &r).clicked() {
                tap = MoreTap::Form(FormKind::ProxyScript);
            }
        }
        if s.proxy_mode == 3 {
            kit::section_header(ui, crate::i18n::t("Manual proxy/socks configuration"));
            let server = if s.proxy_port.trim().is_empty() {
                s.proxy_host.trim().to_owned()
            } else {
                format!("{}:{}", s.proxy_host.trim(), s.proxy_port.trim())
            };
            let server = crate::i18n::ltr(&server);
            // i18n: the phone's Settings → Proxy / Socks: the manual proxy's address and port (and its login)
            let r = Row::new(crate::i18n::t("Proxy server")).summary(&server);
            if kit::row(ui, egui::Id::unique("phone-proxy-server"), &r).clicked() {
                tap = MoreTap::Form(FormKind::ProxyServer);
            }
            let kind = s.manual_proxy().map_or(s.proxy_kind, |(k, _, _)| k);
            value_row(
                ui,
                &mut tap,
                crate::i18n::t("Type"),
                kind.label(),
                MoreEdit::ProxyKind,
                true,
            );
            if !kind.is_socks() {
                switch(ui, &mut tap, "http", s.proxy_http, |s| {
                    s.proxy_http = !s.proxy_http
                });
                switch(ui, &mut tap, "https", s.proxy_https, |s| {
                    s.proxy_https = !s.proxy_https
                });
            }
        }
        kit::divider(ui, kit::dp::MARGIN);
        // i18n: the phone's Settings → Proxy / Socks: the in-app browser's own proxy for the downloads it hands to MDM, when they fail without it
        let r = Row::new(crate::i18n::t(
            "Use the browser's proxy for the downloads it catches",
        ))
        .trailing(Trailing::Switch(s.proxy_from_browser));
        if kit::row(ui, egui::Id::unique("phone-proxy-browser"), &r).clicked() {
            tap = MoreTap::Flip(|s| {
                let (mode, was) = (s.proxy_mode, s.proxy_from_browser);
                s.proxy_from_browser = !s.proxy_from_browser;
                crate::options::note_proxy_choice(s, mode, was, false);
            });
        }
        tap
    }

    /// Sites Logins: each site with its user (the password never shown), tap to change or
    /// delete, and Add.
    pub(crate) fn logins_rows(&mut self, ui: &mut Ui) -> MoreTap {
        let mut tap = MoreTap::None;
        let t = kit::tones();
        let w = ui.available_width();
        let note = kit::layout(
            ui,
            crate::i18n::t("User names and passwords for servers/sites"),
            kit::Type::BodyMedium.font(),
            t.on_surface_variant,
            w - 2.0 * kit::dp::MARGIN,
            0,
        );
        let (r, _) =
            ui.allocate_exact_size(egui::vec2(w, note.size().y + 16.0), egui::Sense::hover());
        kit::draw_from_start(ui, note, kit::start_x(r, kit::dp::MARGIN), r.min.y + 8.0);
        for (i, (site, user, _)) in self.settings.site_logins.clone().iter().enumerate() {
            let shown = crate::i18n::ltr(site);
            let r = Row::new(&shown).summary(user).icon(Ico::Shield);
            if kit::row(ui, egui::Id::unique(("phone-login", i)), &r).clicked() {
                tap = MoreTap::Form(FormKind::Login(Some(i)));
            }
        }
        // i18n: the phone's Settings → Sites Logins: a row that adds a site's user name and password
        add_row(
            ui,
            &mut tap,
            crate::i18n::t("Add a login"),
            FormKind::Login(None),
        );
        kit::divider(ui, kit::dp::MARGIN);
        let certs = crate::i18n::tn(
            self.settings.allowed_certs.len() as u64,
            // i18n: the phone's Settings → Sites Logins: how many sites' own certificates were allowed
            "{n} certificate",
            "{n} certificates",
        );
        let r = Row::new(crate::i18n::t("Allowed certificates"))
            .summary(&certs)
            .trailing(Trailing::Chevron);
        if kit::row(ui, egui::Id::unique("phone-certs-page"), &r).clicked() {
            tap = MoreTap::Page(Section::Certs);
        }

        tap
    }

    /// Archives and Link grabber: extracting, testing, the passwords tried, and Link grabber's
    /// look-ups and folders.
    pub(crate) fn archives_rows(&mut self, ui: &mut Ui) -> MoreTap {
        let s = self.settings.clone();
        let mut tap = MoreTap::None;
        switch(
            ui,
            &mut tap,
            crate::i18n::t("Extract archives when their download completes"),
            s.extract_auto,
            |s| s.extract_auto = !s.extract_auto,
        );
        // Not on Android: "Then move the archives to the Trash" has no Trash there to move them
        // to (trash.rs has no bin on Android), so the archives would stay.
        value_row(
            ui,
            &mut tap,
            bare(crate::i18n::t("What an archive holds goes:")),
            crate::i18n::t(SUBFOLDERS[usize::from(s.extract_subfolder.min(2))]),
            MoreEdit::Subfolder,
            true,
        );
        // The archive test's switch, then its limit's row.
        let gb = format!("{} GB", crate::i18n::integer(u64::from(s.test_archives_gb)));
        // i18n: the phone's Settings → Archives: a switch: each ZIP, 7z or RAR is read back whole and checked when its download completes (the largest tested is the row under it)
        let test = crate::i18n::t("Test archives when their download completes");
        let r = Row::new(test).trailing(Trailing::Switch(s.test_archives));
        if kit::row(ui, egui::Id::unique("phone-test-archives"), &r).clicked() {
            tap = MoreTap::Flip(|s| s.test_archives = !s.test_archives);
        }
        // i18n: the phone's Settings → Archives: the largest archive tested when its download completes
        value_row(
            ui,
            &mut tap,
            crate::i18n::t("Test archives up to"),
            &gb,
            MoreEdit::TestGb,
            s.test_archives,
        );
        // Not on Android: which program extracts 7z and RAR (the app's own 7-Zip does; its
        // path inside the app means nothing to a person, and no other program can be chosen).
        kit::section_header(ui, bare(crate::i18n::t("Archive passwords...")));
        for (i, _) in passwords(&s).iter().enumerate() {
            // The password itself is never shown.
            let shown = "••••••••".to_owned();
            let r = Row::new(&shown).icon(Ico::Shield);
            if kit::row(ui, egui::Id::unique(("phone-archive-pw", i)), &r).clicked() {
                tap = MoreTap::Form(FormKind::ArchivePassword(Some(i)));
            }
        }
        // i18n: the phone's Settings → Archives: a row that adds a password tried on encrypted archives
        add_row(
            ui,
            &mut tap,
            crate::i18n::t("Add a password"),
            FormKind::ArchivePassword(None),
        );
        tap
    }

    /// Settings → Link grabber: looking links up, hiding web pages, how deep a folder is read
    /// and which file types it keeps.
    pub(crate) fn grabber_rows(&mut self, ui: &mut Ui) -> MoreTap {
        let s = self.settings.clone();
        let mut tap = MoreTap::None;
        switch(
            ui,
            &mut tap,
            crate::i18n::t("Look links up when they arrive (name, size, online)"),
            s.grabber_check,
            |s| s.grabber_check = !s.grabber_check,
        );
        switch(
            ui,
            &mut tap,
            crate::i18n::t("Hide web pages"),
            s.grabber_hide_pages,
            |s| s.grabber_hide_pages = !s.grabber_hide_pages,
        );
        // From MDM's own browser only: Android stops an app soon after another is in front, so
        // another browser's pages would find nothing listening (cnl.rs).
        if crate::edition::CLICK_N_LOAD {
            let r = Row::new(crate::i18n::t(CLICK_N_LOAD))
                .summary(crate::i18n::t(
                    // i18n: the phone's Settings → Link grabber: under "Accept Click'n'Load in MDM's browser"; Click'n'Load is a button on link sites that sends their links to a download manager
                    "A link site's Click'n'Load button opens its links in Link grabber. MDM asks once for each site.",
                ))
                .trailing(Trailing::Switch(s.cnl_on));
            if kit::row(ui, egui::Id::unique("phone-grabber-cnl"), &r).clicked() {
                tap = MoreTap::Flip(|s| s.cnl_on = !s.cnl_on);
            }
        }
        let (depth_label, types_label) = folder_labels();
        value_row(
            ui,
            &mut tap,
            &depth_label,
            &crate::i18n::integer(u64::from(s.grabber_depth)),
            MoreEdit::FolderDepth,
            true,
        );
        let types = if matches!(s.grabber_types.trim(), "" | "*" | "*.*") {
            // i18n: the phone's Settings → Link grabber → "Only these file types": none chosen, every type is kept
            crate::i18n::t("All file types").to_owned()
        } else {
            s.grabber_types.trim().to_owned()
        };
        let r = Row::new(&types_label).summary(&types);
        if kit::row(ui, egui::Id::unique("phone-grabber-types"), &r).clicked() {
            tap = MoreTap::Form(FormKind::GrabberTypes);
        }
        tap
    }

    /// Acts on a tap on one of these pages' rows.
    pub(crate) fn more_tap(&mut self, tap: MoreTap, p: &mut SettingsPage) {
        let s = self.settings.clone();
        match tap {
            MoreTap::None => {}
            MoreTap::Flip(f) => {
                kit::haptic();
                let mut new = s;
                f(&mut new);
                self.phone_apply(new);
            }
            MoreTap::Rule(row) => {
                let mut page = SettingsPage::new(Section::SiteRule);
                page.rule = Some(Box::new(RuleEditPage::new(&self.settings, row)));
                self.phone_open(crate::app::phone::PhonePage::Settings(page));
            }
            MoreTap::Page(sec) => {
                self.phone_open(crate::app::phone::PhonePage::Settings(SettingsPage::new(
                    sec,
                )));
            }
            MoreTap::Edit(edit) => {
                let choice = |title: &str, items: &[&str], at: usize| {
                    Dialog::choice(
                        title,
                        items.iter().map(|i| crate::i18n::t(i).to_owned()).collect(),
                        Some(at),
                    )
                };
                // The field's label says what it takes (its range), not the title again.
                let number = |title: &str, v: u64, unit: Option<&str>, lo: u64, hi: u64| {
                    Dialog::text(
                        title,
                        &crate::app::phonesettings::range_text(lo, hi),
                        &v.to_string(),
                        true,
                        unit,
                    )
                };
                let d = match edit {
                    MoreEdit::DateOrder => choice(
                        bare(crate::i18n::t("Date order:")),
                        &DATE_ORDERS,
                        match s.regional.order {
                            crate::regional::DateOrder::Dmy => 0,
                            crate::regional::DateOrder::Mdy => 1,
                            crate::regional::DateOrder::Ymd => 2,
                        },
                    ),
                    MoreEdit::Clock => choice(
                        bare(crate::i18n::t("Clock:")),
                        &CLOCKS,
                        usize::from(s.regional.clock24),
                    ),
                    MoreEdit::WeekStart => choice(
                        bare(crate::i18n::t("First day of the week:")),
                        &WEEK_DAYS,
                        match s.regional.week_start {
                            1 => 1,
                            6 => 2,
                            _ => 0,
                        },
                    ),
                    MoreEdit::LimitsMb => number(
                        crate::i18n::t("Download at most"),
                        u64::from(s.limits_mb),
                        Some("MB"),
                        1,
                        999_999,
                    ),
                    MoreEdit::LimitsHours => number(
                        crate::i18n::t("In every"),
                        u64::from(s.limits_hours),
                        // i18n: a unit after a number of hours
                        Some(crate::i18n::t("hours")),
                        1,
                        999,
                    ),
                    MoreEdit::Dns => {
                        let names = crate::options::dns_names();
                        Dialog::choice(
                            bare(crate::i18n::t("DNS:")),
                            names,
                            Some(crate::options::dns_index(&s)),
                        )
                    }
                    MoreEdit::ProxyKind => {
                        let kind = s.manual_proxy().map_or(s.proxy_kind, |(k, _, _)| k);
                        Dialog::choice(
                            crate::i18n::t("Type"),
                            ProxyKind::ALL
                                .iter()
                                .map(|k| k.label().to_owned())
                                .collect(),
                            ProxyKind::ALL.iter().position(|k| *k == kind),
                        )
                    }
                    MoreEdit::Subfolder => choice(
                        bare(crate::i18n::t("What an archive holds goes:")),
                        &SUBFOLDERS,
                        usize::from(s.extract_subfolder.min(2)),
                    ),
                    MoreEdit::TestGb => number(
                        crate::i18n::t("Test archives up to"),
                        u64::from(s.test_archives_gb),
                        Some("GB"),
                        1,
                        u64::from(crate::options::TEST_GB_MAX),
                    ),
                    MoreEdit::FolderDepth => number(
                        &folder_labels().0,
                        u64::from(s.grabber_depth),
                        None,
                        0,
                        u64::from(mdm_engine::folder::MAX_DEPTH),
                    ),
                    MoreEdit::Category(k) => {
                        let cat = Category::all().get(k).copied();
                        let mut items = vec![crate::i18n::t("Properties").to_owned()];
                        if cat.is_some_and(|c| c.editable()) {
                            items.push(crate::i18n::t("Delete").to_owned());
                        }
                        Dialog::choice(&cat.map(|c| c.shown()).unwrap_or_default(), items, None)
                    }
                    MoreEdit::Cert(i) => Dialog::confirm(
                        &s.allowed_certs
                            .get(i)
                            .map(|c| crate::dialogs::site_label(&c.host, c.port))
                            .unwrap_or_default(),
                        &s.allowed_certs
                            .get(i)
                            .map(|c| crate::dialogs::format_fingerprint(&c.sha256))
                            .unwrap_or_default(),
                        crate::i18n::t("Remove"),
                        true,
                    ),
                    MoreEdit::Account(i) => Dialog::choice(
                        s.debrid_accounts.get(i).map_or("", |a| a.service.name()),
                        vec![
                            crate::i18n::t("Up").to_owned(),
                            crate::i18n::t("Down").to_owned(),
                            crate::i18n::t("Remove").to_owned(),
                        ],
                        None,
                    ),
                };
                p.more_dialog = Some(Box::new((edit, d)));
            }
            MoreTap::Form(kind) => {
                let f = self.form_for(kind);
                p.form = Some(Box::new((kind, f)));
            }
        }
    }

    /// The form for `kind`, filled with what it changes.
    fn form_for(&self, kind: FormKind) -> Form {
        let s = &self.settings;
        let save = crate::i18n::t("Save");
        // i18n: verb: a form's button that adds what it was filled with
        let add = crate::i18n::t("Add");
        match kind {
            FormKind::Exception(row) => {
                let (server, n) = row
                    .and_then(|i| s.conn_exceptions.get(i).cloned())
                    .unwrap_or_else(|| (String::new(), s.max_connections.min(8)));
                let f = Form::new(
                    // i18n: the phone's form for a server's own number of connections
                    crate::i18n::t("Connections to a server"),
                    vec![
                        FormField::new(crate::i18n::t("Server"), &server, Keyboard::Url)
                            .hint("*.example.com"),
                        FormField::new(crate::i18n::t("Number"), &n.to_string(), Keyboard::Number),
                    ],
                    if row.is_some() { save } else { add },
                );
                if row.is_some() { f.deletable() } else { f }
            }
            FormKind::Login(row) => {
                let (site, user, pass) = row
                    .and_then(|i| s.site_logins.get(i).cloned())
                    .unwrap_or_default();
                let f = Form::new(
                    if row.is_some() {
                        crate::i18n::t("Edit login")
                    } else {
                        crate::i18n::t("New login")
                    },
                    vec![
                        FormField::new(crate::i18n::t("Site/path"), &site, Keyboard::Url)
                            .hint("example.com/files"),
                        FormField::new(crate::i18n::t("User"), &user, Keyboard::Text),
                        FormField::new(crate::i18n::t("Password"), &pass, Keyboard::Text).secret(),
                    ],
                    if row.is_some() { save } else { add },
                );
                if row.is_some() { f.deletable() } else { f }
            }
            FormKind::ProxyServer => Form::new(
                crate::i18n::t("Proxy server"),
                vec![
                    // i18n: the phone's proxy form: the proxy's host name or address
                    FormField::new(
                        crate::i18n::t("Address"),
                        s.proxy_host.trim(),
                        Keyboard::Url,
                    )
                    .hint("proxy.example.com"),
                    FormField::new(
                        bare(crate::i18n::t("Port:")),
                        s.proxy_port.trim(),
                        Keyboard::Number,
                    ),
                    FormField::new(crate::i18n::t("User"), &s.proxy_user, Keyboard::Text),
                    FormField::new(crate::i18n::t("Password"), &s.proxy_pass, Keyboard::Text)
                        .secret(),
                ],
                save,
            ),
            FormKind::ProxyScript => Form::new(
                crate::i18n::t("Use automatic configuration script"),
                vec![
                    FormField::new(
                        crate::i18n::t("Script address"),
                        s.proxy_script.trim(),
                        Keyboard::Url,
                    )
                    .hint("http://example.com/proxy.pac"),
                ],
                save,
            ),
            FormKind::ArchivePassword(row) => {
                let pw = row
                    .and_then(|i| passwords(s).get(i).cloned())
                    .unwrap_or_default();
                let f = Form::new(
                    crate::i18n::t("Archive passwords..."),
                    vec![FormField::new(crate::i18n::t("Password"), &pw, Keyboard::Text).secret()],
                    if row.is_some() { save } else { add },
                );
                if row.is_some() { f.deletable() } else { f }
            }
            FormKind::UserAgent => Form::new(
                bare(crate::i18n::t("User-Agent for manually added downloads:")),
                vec![FormField::new(
                    "User-Agent",
                    s.user_agent.trim(),
                    Keyboard::Text,
                )],
                save,
            ),
            FormKind::DnsCustom => Form::new(
                crate::i18n::t("Another DNS..."),
                vec![
                    // i18n: the phone's Another DNS form: the DNS over HTTPS service's address
                    FormField::new(
                        crate::i18n::t("DNS over HTTPS address"),
                        s.dns_doh_url.trim(),
                        Keyboard::Url,
                    )
                    .hint("https://dns.example/dns-query"),
                ],
                save,
            ),
            FormKind::GrabberTypes => {
                let (_, label) = folder_labels();
                Form::new(
                    &label,
                    vec![
                        FormField::new(&label, s.grabber_types.trim(), Keyboard::Text)
                            .hint("ISO ZIP"),
                    ],
                    save,
                )
                .note(crate::i18n::t("(separate names by spaces)"))
            }
        }
    }

    /// The open dialog or form over one of these pages, and its answer applied.
    pub(crate) fn more_dialogs(&mut self, p: &mut SettingsPage, ctx: &egui::Context) {
        let mut custom_dns = false;
        let mut category_cmd: Option<Cmd> = None;
        if let Some(open) = &mut p.more_dialog {
            let (edit, d) = &mut **open;
            let edit = *edit;
            let out = kit::dialog(ctx, egui::Id::unique(("phone-more-dialog", edit)), d);
            let mut new = self.settings.clone();
            let range = |lo: u64, hi: u64| {
                crate::i18n::fmt(
                    crate::i18n::t("From {low} to {high}"),
                    &[
                        ("low", &crate::i18n::integer(lo)),
                        ("high", &crate::i18n::integer(hi)),
                    ],
                )
            };
            let done = match out {
                DialogOut::Open => false,
                DialogOut::Confirmed => {
                    if let MoreEdit::Cert(i) = edit
                        && i < new.allowed_certs.len()
                    {
                        new.allowed_certs.remove(i);
                        self.phone_apply(new);
                    }
                    true
                }
                DialogOut::Cancelled => true,
                DialogOut::Chose(k) => {
                    match edit {
                        MoreEdit::DateOrder => {
                            new.regional.order = [
                                crate::regional::DateOrder::Dmy,
                                crate::regional::DateOrder::Mdy,
                                crate::regional::DateOrder::Ymd,
                            ][k.min(2)];
                        }
                        MoreEdit::Clock => new.regional.clock24 = k == 1,
                        MoreEdit::WeekStart => new.regional.week_start = [0, 1, 6][k.min(2)],
                        // Another DNS...: its address asked first (nothing changes until it is
                        // given).
                        MoreEdit::Dns if k > mdm_engine::dns::PRESETS.len() => custom_dns = true,
                        MoreEdit::Dns => crate::options::set_dns_index(&mut new, k),
                        MoreEdit::ProxyKind => {
                            if let Some(kind) = ProxyKind::ALL.get(k) {
                                crate::options::choose_proxy_kind(&mut new, *kind);
                            }
                        }
                        MoreEdit::Subfolder => new.extract_subfolder = k.min(2) as u8,
                        MoreEdit::Category(c) => {
                            if let Some(cat) = Category::all().get(c).copied() {
                                category_cmd = Some(if k == 0 {
                                    Cmd::CategoryProps(cat)
                                } else {
                                    Cmd::DeleteCategory(cat)
                                });
                            }
                        }
                        MoreEdit::Account(i) if i < new.debrid_accounts.len() => {
                            let list = &mut new.debrid_accounts;
                            match k {
                                0 if i > 0 => list.swap(i, i - 1),
                                1 if i + 1 < list.len() => list.swap(i, i + 1),
                                2 => {
                                    list.remove(i);
                                }
                                _ => {}
                            }
                        }
                        _ => {}
                    }
                    self.phone_apply(new);
                    true
                }
                DialogOut::Text(text) => {
                    let int = text.trim().parse::<u64>().ok();
                    let ok = match edit {
                        MoreEdit::LimitsMb => int
                            .filter(|n| (1..=999_999).contains(n))
                            .map(|n| new.limits_mb = n as u32)
                            .ok_or_else(|| range(1, 999_999)),
                        MoreEdit::LimitsHours => int
                            .filter(|n| (1..=999).contains(n))
                            .map(|n| new.limits_hours = n as u32)
                            .ok_or_else(|| range(1, 999)),
                        MoreEdit::TestGb => int
                            .filter(|n| (1..=u64::from(crate::options::TEST_GB_MAX)).contains(n))
                            .map(|n| new.test_archives_gb = n as u32)
                            .ok_or_else(|| range(1, u64::from(crate::options::TEST_GB_MAX))),
                        MoreEdit::FolderDepth => {
                            let max = u64::from(mdm_engine::folder::MAX_DEPTH);
                            int.filter(|n| *n <= max)
                                .map(|n| new.grabber_depth = n as u8)
                                .ok_or_else(|| range(0, max))
                        }
                        _ => Ok(()),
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
                p.more_dialog = None;
            }
        }
        if let Some(cmd) = category_cmd {
            self.run(cmd, None, ctx);
        }
        if custom_dns {
            let f = self.form_for(FormKind::DnsCustom);
            p.form = Some(Box::new((FormKind::DnsCustom, f)));
        }
        if let Some(open) = &mut p.form {
            let (kind, f) = &mut **open;
            let kind = *kind;
            let out = kit::form_sheet(ctx, egui::Id::unique(("phone-more-form", kind)), f);
            let mut new = self.settings.clone();
            let done = match out {
                FormOut::Open => false,
                FormOut::Cancelled => true,
                FormOut::Delete => {
                    match kind {
                        FormKind::Exception(Some(i)) if i < new.conn_exceptions.len() => {
                            new.conn_exceptions.remove(i);
                        }
                        FormKind::Login(Some(i)) if i < new.site_logins.len() => {
                            new.site_logins.remove(i);
                        }
                        FormKind::ArchivePassword(Some(i)) => {
                            let mut list = passwords(&new);
                            if i < list.len() {
                                list.remove(i);
                            }
                            new.archive_passwords = list.join("\n");
                        }
                        _ => {}
                    }
                    self.phone_apply(new);
                    true
                }
                FormOut::Done(v) => match self.form_done(kind, &v, &mut new) {
                    Ok(()) => {
                        self.phone_apply(new);
                        true
                    }
                    Err((i, why)) => {
                        f.set_error(i, why);
                        false
                    }
                },
            };
            if done {
                p.form = None;
            }
        }
    }

    /// A form's texts checked and put into `new`; the field that is wrong and why, else.
    fn form_done(
        &self,
        kind: FormKind,
        v: &[String],
        new: &mut Settings,
    ) -> Result<(), (usize, String)> {
        let get = |i: usize| v.get(i).map(|s| s.trim().to_owned()).unwrap_or_default();
        // i18n: the phone's forms: a field that must be filled in
        let needed = || crate::i18n::t("Needed").to_owned();
        match kind {
            FormKind::Exception(row) => {
                let server = get(0);
                if server.is_empty() {
                    return Err((0, needed()));
                }
                let max = u64::from(new.connection_limit());
                let n = get(1)
                    .parse::<u64>()
                    .ok()
                    .filter(|n| (1..=max).contains(n))
                    .ok_or_else(|| {
                        (
                            1,
                            crate::i18n::fmt(
                                crate::i18n::t("From {low} to {high}"),
                                &[("low", "1"), ("high", &crate::i18n::integer(max))],
                            ),
                        )
                    })? as u32;
                match row.filter(|i| *i < new.conn_exceptions.len()) {
                    Some(i) => new.conn_exceptions[i] = (server, n),
                    None => {
                        // The same server again: its number changes.
                        match new
                            .conn_exceptions
                            .iter_mut()
                            .find(|(s, _)| s.eq_ignore_ascii_case(&server))
                        {
                            Some(e) => e.1 = n,
                            None => new.conn_exceptions.push((server, n)),
                        }
                    }
                }
            }
            FormKind::Login(row) => {
                let site = get(0);
                if site.is_empty() {
                    return Err((0, needed()));
                }
                let entry = (site, get(1), v.get(2).cloned().unwrap_or_default());
                match row.filter(|i| *i < new.site_logins.len()) {
                    Some(i) => new.site_logins[i] = entry,
                    None => new.site_logins.push(entry),
                }
            }
            FormKind::ProxyServer => {
                let host = get(0);
                if host.is_empty() {
                    return Err((0, needed()));
                }
                let port = get(1);
                if !port.is_empty() && port.parse::<u16>().ok().filter(|p| *p > 0).is_none() {
                    return Err((
                        1,
                        crate::i18n::fmt(
                            crate::i18n::t("From {low} to {high}"),
                            &[("low", "1"), ("high", "65535")],
                        ),
                    ));
                }
                new.proxy_host = host;
                new.proxy_port = port;
                new.proxy_user = get(2);
                new.proxy_pass = v.get(3).cloned().unwrap_or_default();
                crate::options::choose_proxy_kind(new, new.proxy_kind);
                set_proxy_mode(new, 3);
            }
            FormKind::ProxyScript => {
                let url = get(0);
                if url.is_empty() {
                    return Err((0, needed()));
                }
                new.proxy_script = url;
                set_proxy_mode(new, 2);
            }
            FormKind::ArchivePassword(row) => {
                let pw = v.first().cloned().unwrap_or_default();
                if pw.is_empty() {
                    return Err((0, needed()));
                }
                let mut list = passwords(new);
                match row.filter(|i| *i < list.len()) {
                    Some(i) => list[i] = pw,
                    None => list.push(pw),
                }
                new.archive_passwords = list.join("\n");
            }
            FormKind::GrabberTypes => new.grabber_types = get(0),
            FormKind::UserAgent => {
                let ua = get(0);
                if ua.chars().any(char::is_control) {
                    return Err((0, crate::i18n::t("Needed").to_owned()));
                }
                new.user_agent = ua;
            }
            FormKind::DnsCustom => {
                let url = get(0);
                if url.is_empty() {
                    return Err((0, needed()));
                }
                crate::options::set_dns_index(new, mdm_engine::dns::PRESETS.len() + 1);
                new.dns_mode = 3;
                new.dns_doh_url = url;
                if let Err(why) = crate::settings::dns_choice(
                    new.dns_mode,
                    &new.dns_provider,
                    &new.dns_servers,
                    &new.dns_tls_name,
                    &new.dns_doh_url,
                    &new.dns_nextdns_id,
                    new.dns_fallback,
                ) {
                    return Err((0, why));
                }
            }
        }
        Ok(())
    }
}

/// Proxy / Socks set to `mode` (0 none, 1 system, 2 script, 3 manual) as a click on its radio
/// sets it: "No proxy/socks" chosen on purpose noted, a manual one ticked for http and https.
fn set_proxy_mode(s: &mut Settings, mode: u8) {
    let (was, from_browser) = (s.proxy_mode, s.proxy_from_browser);
    s.proxy_mode = mode.min(3);
    if s.proxy_mode == 3 {
        crate::options::tick_manual_protocols(s);
    }
    crate::options::note_proxy_choice(s, was, from_browser, true);
}

// i18n: the phone's Settings → Link grabber: a switch: a link site's Click'n'Load button, in the phone's own browser, hands its links to Link grabber
pub(crate) const CLICK_N_LOAD: &str = crate::i18n::mark("Accept Click'n'Load in MDM's browser");

/// Link grabber's folder settings as two rows' titles: how deep a folder is read, and the file
/// types taken from it.
fn folder_labels() -> (String, String) {
    (
        // i18n: the phone's Settings → Link grabber: how many levels of subfolders are read from an FTP folder or a web server's folder listing given to Link grabber (0: the folder's own files only)
        crate::i18n::t("Folder levels read").to_owned(),
        // i18n: the phone's Settings → Link grabber: only a folder's files of these types are taken (ISO ZIP); every type when empty
        crate::i18n::t("Only these file types").to_owned(),
    )
}

/// Accounts → Add an account, on a phone: the service, then its way of signing in (a code typed
/// at the service's page, a user name and password, or an API token), the state, and Add.
pub(crate) struct AccountAdd {
    service: mdm_debrid::ServiceKind,
    token: String,
    user: String,
    password: String,
    signin: crate::debrid::SignIn,
    choosing: Option<Dialog>,
}

impl Default for AccountAdd {
    fn default() -> Self {
        AccountAdd {
            service: mdm_debrid::ServiceKind::ALL[0],
            token: String::new(),
            user: String::new(),
            password: String::new(),
            signin: Default::default(),
            choosing: None,
        }
    }
}

impl Drop for AccountAdd {
    /// The page closed: a sign-in waiting for its code stops asking.
    fn drop(&mut self) {
        self.signin
            .stop
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// A full-width button row (a page's action among its rows), 48 dp tall.
fn button_row(ui: &mut Ui, id: egui::Id, label: &str, style: kit::Style, on: bool) -> bool {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(egui::vec2(w, 64.0), egui::Sense::hover());
    let b = egui::Rect::from_min_size(
        egui::pos2(r.min.x + kit::dp::MARGIN, r.min.y + 8.0),
        egui::vec2(w - 2.0 * kit::dp::MARGIN, 48.0),
    );
    kit::button(ui, b, id, label, style, on, false).clicked()
}

/// A paragraph among a page's rows, in the secondary colour (the error's when `bad`).
pub(crate) fn note(ui: &mut Ui, text: &str, bad: bool) {
    let t = kit::tones();
    let w = ui.available_width();
    let g = kit::layout(
        ui,
        text,
        kit::Type::BodyMedium.font(),
        if bad { t.error } else { t.on_surface_variant },
        w - 2.0 * kit::dp::MARGIN,
        0,
    );
    let (r, resp) = ui.allocate_exact_size(egui::vec2(w, g.size().y + 16.0), egui::Sense::hover());
    kit::draw_from_start(ui, g, kit::start_x(r, kit::dp::MARGIN), r.min.y + 8.0);
    crate::winui::expose(&resp, egui::Role::Label, text, true, None);
}

impl App {
    /// Accounts: the debrid services' accounts, asked in the list's order; a tap on one moves it
    /// or removes it; Add an account opens its page.
    pub(crate) fn accounts_rows(&mut self, ui: &mut Ui) -> MoreTap {
        let s = self.settings.clone();
        let mut tap = MoreTap::None;
        switch(
            ui,
            &mut tap,
            crate::i18n::t("Download supported file-host links through these accounts"),
            s.debrid_on,
            |s| s.debrid_on = !s.debrid_on,
        );
        let r = Row::new(crate::i18n::t(
            "Send torrents and magnet links to the first account instead of to peers",
        ))
        .trailing(Trailing::Switch(s.debrid_torrents))
        .enabled(s.debrid_on);
        if kit::row(ui, egui::Id::unique("phone-debrid-torrents"), &r).clicked() {
            tap = MoreTap::Flip(|s| s.debrid_torrents = !s.debrid_torrents);
        }
        kit::section_header(ui, crate::i18n::t("Debrid service accounts"));
        if s.debrid_accounts.is_empty() {
            let r = Row::new(crate::i18n::t("No accounts yet"))
                .summary(crate::i18n::t(
                    "Add one to download file-host links through it.",
                ))
                .enabled(false);
            kit::row(ui, egui::Id::unique("phone-accounts-none"), &r);
        }
        for (i, a) in s.debrid_accounts.iter().enumerate() {
            let state = if a.secret.is_empty() {
                crate::i18n::t("signed out: sign in again").to_owned()
            } else {
                a.state.clone()
            };
            let summary = if a.user.is_empty() {
                state
            } else {
                format!("{} · {state}", crate::i18n::ltr(&a.user))
            };
            let r = Row::new(a.service.name())
                .summary(&summary)
                .icon(Ico::Shield);
            if kit::row(ui, egui::Id::unique(("phone-account", a.id)), &r).clicked() {
                tap = MoreTap::Edit(MoreEdit::Account(i));
            }
        }
        // i18n: window title: adding a debrid service account (Real-Debrid…)
        let r = Row::new(crate::i18n::t("Add an account")).icon(Ico::Plus);
        if kit::row(ui, egui::Id::unique("phone-account-add"), &r).clicked() {
            tap = MoreTap::Page(Section::AccountAdd);
        }
        note(
            ui,
            crate::i18n::t(
                "Experimental: built from the services' public API documentation, not yet confirmed with real accounts.",
            ),
            false,
        );
        tap
    }

    /// The Add an account page's rows: true once the account was added (the page goes back).
    pub(crate) fn account_add_rows(&mut self, ui: &mut Ui, a: &mut AccountAdd) -> bool {
        use crate::debrid::SignInState as S;
        let ctx = ui.ctx().clone();
        let state = a.signin.get();
        let busy = matches!(state, S::Starting | S::Waiting { .. } | S::Checking);
        let r = Row::new(bare(crate::i18n::t("Service:")))
            .summary(a.service.name())
            .enabled(!busy);
        if kit::row(ui, egui::Id::unique("phone-account-service"), &r).clicked() {
            let all = mdm_debrid::ServiceKind::ALL;
            a.choosing = Some(Dialog::choice(
                bare(crate::i18n::t("Service:")),
                all.iter().map(|k| k.name().to_owned()).collect(),
                all.iter().position(|k| *k == a.service),
            ));
        }
        if let Some(d) = &mut a.choosing {
            match kit::dialog(&ctx, egui::Id::unique("phone-account-service-dialog"), d) {
                DialogOut::Open => {}
                DialogOut::Chose(k) => {
                    a.choosing = None;
                    let all = mdm_debrid::ServiceKind::ALL;
                    if let Some(kind) = all.get(k)
                        && *kind != a.service
                    {
                        // Another service: what was signed in to (or typed) was the other's.
                        a.service = *kind;
                        a.token.clear();
                        a.user.clear();
                        a.password.clear();
                        *a.signin.state.lock().unwrap() = S::Idle;
                    }
                }
                _ => a.choosing = None,
            }
        }
        let by_code = a.service.signs_in_by_code();
        if a.service.signs_in_with_password() {
            kit::field(
                ui,
                egui::Id::unique("phone-account-user"),
                bare(crate::i18n::t("User name:")),
                &mut a.user,
                Keyboard::Text,
                false,
                "",
                None,
            );
            kit::field(
                ui,
                egui::Id::unique("phone-account-password"),
                bare(crate::i18n::t("Password:")),
                &mut a.password,
                Keyboard::Text,
                true,
                "",
                None,
            );
            let can = !busy && !a.user.trim().is_empty() && !a.password.is_empty();
            if button_row(
                ui,
                egui::Id::unique("phone-account-signin"),
                crate::i18n::t("Sign in"),
                kit::Style::Primary,
                can,
            ) {
                a.signin.by_password(
                    a.service,
                    a.user.trim().to_owned(),
                    a.password.clone(),
                    &ctx,
                );
            }
            note(
                ui,
                crate::i18n::t(
                    "After a few wrong passwords the service blocks this connection for some minutes.",
                ),
                false,
            );
        } else if by_code
            && button_row(
                ui,
                egui::Id::unique("phone-account-code"),
                crate::i18n::t("Sign in in the browser"),
                kit::Style::Primary,
                !busy,
            )
        {
            a.signin
                .stop
                .store(false, std::sync::atomic::Ordering::Relaxed);
            a.signin.by_code(a.service, &ctx);
        }
        if let S::Waiting { code, page, until } = &state {
            // The code, large, to type at the service's page.
            let t = kit::tones();
            let w = ui.available_width();
            let g = kit::layout(
                ui,
                code,
                egui::FontId::monospace(28.0 * kit::text_scale()),
                t.on_surface,
                w - 2.0 * kit::dp::MARGIN,
                0,
            );
            let (r, resp) =
                ui.allocate_exact_size(egui::vec2(w, g.size().y + 16.0), egui::Sense::hover());
            kit::draw_from_start(ui, g, kit::start_x(r, kit::dp::MARGIN), r.min.y + 8.0);
            crate::winui::expose(&resp, egui::Role::Label, code, true, None);
            let left = until
                .saturating_duration_since(std::time::Instant::now())
                .as_secs();
            note(
                ui,
                &crate::i18n::fmt(
                    crate::i18n::t(
                        "Type this code at {page} and allow MDM; waiting for you (the code expires in {time}).",
                    ),
                    &[
                        ("page", &crate::i18n::ltr(page)),
                        ("time", &format!("{}:{:02}", left / 60, left % 60)),
                    ],
                ),
                false,
            );
            if button_row(
                ui,
                egui::Id::unique("phone-account-copy"),
                crate::i18n::t("Copy code"),
                kit::Style::Tonal,
                true,
            ) {
                crate::copy_text(&ctx, code.clone());
            }
            if button_row(
                ui,
                egui::Id::unique("phone-account-open"),
                crate::i18n::t("Open the page"),
                kit::Style::Outlined,
                true,
            ) {
                crate::launch::open(page);
            }
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        let label = if a.service.signs_in_with_password() {
            crate::i18n::t("Or paste an application's API key:")
        } else if by_code {
            crate::i18n::t("Or paste your API token:")
        } else {
            crate::i18n::t("Paste your API key (from the service's Account page):")
        };
        kit::field(
            ui,
            egui::Id::unique("phone-account-token"),
            bare(label),
            &mut a.token,
            Keyboard::Text,
            true,
            "",
            None,
        );
        if button_row(
            ui,
            egui::Id::unique("phone-account-use-token"),
            crate::i18n::t("Use the token"),
            kit::Style::Tonal,
            !busy && !a.token.trim().is_empty(),
        ) {
            a.signin.by_token(a.service, a.token.clone(), &ctx);
        }
        if button_row(
            ui,
            egui::Id::unique("phone-account-find-token"),
            crate::i18n::t("Find my token"),
            kit::Style::Text,
            true,
        ) {
            crate::launch::open(a.service.token_page());
        }
        let (line, ok) = match &state {
            S::Starting | S::Checking => (crate::i18n::t("Asking the service...").to_owned(), true),
            S::Done { user, state, .. } if user.is_empty() => (
                crate::i18n::fmt(crate::i18n::t("Signed in ({state})"), &[("state", state)]),
                true,
            ),
            S::Done { user, state, .. } => (
                crate::i18n::fmt(
                    crate::i18n::t("Signed in as {user} ({state})"),
                    &[("user", &crate::i18n::ltr(user)), ("state", state)],
                ),
                true,
            ),
            S::Failed(why) => (why.clone(), false),
            _ => (String::new(), true),
        };
        if !line.is_empty() {
            note(ui, &line, !ok);
        }
        let done = matches!(state, S::Done { .. });
        // i18n: verb: a form's button that adds what it was filled with
        if button_row(
            ui,
            egui::Id::unique("phone-account-add-go"),
            crate::i18n::t("Add"),
            kit::Style::Primary,
            done,
        ) && let S::Done {
            user,
            state,
            credential,
        } = state
        {
            kit::haptic();
            let mut new = self.settings.clone();
            let id = new.debrid_accounts.iter().map(|a| a.id).max().unwrap_or(0) + 1;
            new.debrid_accounts.push(crate::settings::DebridAccount {
                id,
                service: a.service,
                enabled: true,
                user,
                state,
                secret: credential,
            });
            self.phone_apply(new);
            return true;
        }
        false
    }
}

/// A line of text with links in it (About's "{author} and {contributors}"), wrapped to the
/// page, from the reading's start: each piece laid out in turn, the links in the accent and
/// underlined, each its own touch target. The link tapped, by its place in `parts`.
fn linked_line(ui: &mut Ui, id: egui::Id, parts: &[(&str, bool)]) -> Option<usize> {
    let t = kit::tones();
    let w = ui.available_width();
    let font = kit::Type::BodyLarge.font();
    let room = w - 2.0 * kit::dp::MARGIN;
    // One line when it fits (it does in every language at the usual size); else each piece on
    // its own line.
    let galleys: Vec<_> = parts
        .iter()
        .map(|(s, link)| {
            kit::label_galley(
                ui,
                s,
                font.clone(),
                if *link { t.primary } else { t.on_surface },
                room,
            )
        })
        .collect();
    let total: f32 = galleys.iter().map(|g| g.size().x).sum();
    let line_h = kit::Type::BodyLarge.line();
    let one = total <= room;
    let rows = if one { 1 } else { galleys.len() };
    let h = (line_h * rows as f32 + 16.0).max(kit::dp::TOUCH);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
    let mut x = kit::start_x(rect, kit::dp::MARGIN);
    let mut y = rect.min.y + (h - line_h * rows as f32) / 2.0;
    let mut tapped = None;
    for (k, (g, (text, link))) in galleys.into_iter().zip(parts).enumerate() {
        let gw = g.size().x;
        let at = kit::from_start(x, y, gw, line_h);
        if *link {
            let hit = at.expand2(egui::vec2(4.0, ((kit::dp::TOUCH - line_h) / 2.0).max(0.0)));
            let r = ui.interact(hit, id.with(("link", k)), egui::Sense::click());
            kit::pressed(ui, hit, &r, 4.0, t.primary);
            ui.painter().hline(
                at.x_range(),
                at.max.y - 2.0,
                egui::Stroke::new(1.0, t.primary),
            );
            crate::winui::expose(&r, egui::Role::Link, text, true, None);
            if r.clicked() {
                tapped = Some(k);
            }
        }
        ui.painter().galley(at.min, g, t.on_surface);
        if one {
            x = if crate::i18n::rtl() { x - gw } else { x + gw };
        } else {
            y += line_h;
        }
    }
    tapped
}

impl App {
    /// Settings → About, on a phone: MDM's icon, name and version (a tap copies it, as bug
    /// reports ask for it), what it is, who makes it (its maintainer and its contributors,
    /// each a link), then its links as rows: updates, help, the website, the source, the
    /// licenses, the privacy policy and a problem to report.
    pub(crate) fn about_rows(&mut self, ui: &mut Ui) {
        let t = kit::tones();
        let w = ui.available_width();
        // The head: the icon, the name, the version.
        let name = kit::layout(
            ui,
            crate::i18n::t("Mister Download Manager"),
            kit::Type::TitleLarge.font(),
            t.on_surface,
            w - 2.0 * kit::dp::MARGIN - 64.0,
            0,
        );
        // On Android, the package's own build number with the commit, as the store lists it.
        #[cfg(target_os = "android")]
        let build = match crate::android::version_code() {
            Some(code) => format!("{code}, {}", crate::help::COMMIT),
            None => crate::help::COMMIT.to_owned(),
        };
        #[cfg(not(target_os = "android"))]
        let build = crate::help::COMMIT.to_owned();
        let version = crate::i18n::fmt(
            crate::i18n::t("Version {version} ({commit})"),
            &[
                ("version", crate::help::shown_version()),
                ("commit", &build),
            ],
        );
        let ver = kit::layout(
            ui,
            &crate::i18n::ltr(&version),
            kit::Type::BodyMedium.font(),
            t.on_surface_variant,
            w - 2.0 * kit::dp::MARGIN - 64.0,
            0,
        );
        let head_h = (name.size().y + ver.size().y).max(48.0) + 32.0;
        let (head, _) = ui.allocate_exact_size(egui::vec2(w, head_h), egui::Sense::hover());
        let icon = kit::from_start(
            kit::start_x(head, kit::dp::MARGIN),
            head.center().y - 24.0,
            48.0,
            48.0,
        );
        crate::logo::paint(ui, icon);
        let tx = kit::start_x(head, kit::dp::MARGIN + 64.0);
        let ty = head.center().y - (name.size().y + ver.size().y) / 2.0;
        let nh = name.size().y;
        let ver_rect = kit::from_start(tx, ty + nh, ver.size().x, ver.size().y);
        kit::draw_from_start(ui, name, tx, ty);
        kit::draw_from_start(ui, ver, tx, ty + nh);
        let copy = ui.interact(
            ver_rect.expand(8.0),
            egui::Id::unique("phone-about-version"),
            egui::Sense::click(),
        );
        crate::winui::expose(&copy, egui::Role::Button, &version, true, None);
        if copy.clicked() {
            kit::haptic();
            crate::copy_text(ui.ctx(), version.clone());
        }
        note(
            ui,
            crate::i18n::t(
                "The download manager you already know, rebuilt to be faster. Free and open source under the GNU GPL, version 3 or later. Videos are found by yt-dlp; torrents run on librqbit.",
            ),
            false,
        );
        // Who makes it: "{author} and {contributors}", both links.
        let template = crate::i18n::t("{author} and {contributors}");
        let contributors = crate::i18n::t(crate::i18n::mark("contributors"));
        let parts: Vec<(&str, bool)> =
            crate::help::template_parts(template, &["author", "contributors"])
                .into_iter()
                .map(|(s, tag)| match (tag, s) {
                    (true, "author") => (crate::help::AUTHOR.0, true),
                    (true, _) => (contributors, true),
                    (false, s) => (s, false),
                })
                .collect();
        if let Some(k) = linked_line(ui, egui::Id::unique("phone-about-credit"), &parts) {
            if parts[k].0 == crate::help::AUTHOR.0 {
                crate::launch::open(crate::help::AUTHOR.1);
            } else {
                crate::launch::open(crate::help::contributors_page(crate::i18n::code()));
            }
        }
        kit::divider(ui, 0.0);
        let id = |k: &str| egui::Id::unique(("phone-about-row", k));
        // Updates: checked here (the full edition); Google Play's edition says where they come
        // from (its page, phonesystem.rs).
        let r = Row::new(if crate::edition::SELF_UPDATE {
            crate::i18n::t("Check for updates")
        } else {
            // i18n: the phone's About: the Google Play edition is updated by Google Play
            crate::i18n::t("Updates come from Google Play")
        })
        .icon(Ico::Download);
        if kit::row(ui, id("updates"), &r).clicked() {
            self.run(Cmd::CheckUpdates, None, &ui.ctx().clone());
        }
        // Help: its own page (quick answers, then the guide in MDM's browser).
        let r = Row::new(crate::i18n::t("Help")).icon(Ico::Info);
        if kit::row(ui, id("help"), &r).clicked() {
            self.run(Cmd::HelpPage("README.md"), None, &ui.ctx().clone());
        }
        // Tell a friend: Android's share sheet with the message.
        let friend = crate::i18n::t("Tell a &friend").replace('&', "");
        let r = Row::new(&friend).icon(Ico::Share);
        if kit::row(ui, id("friend"), &r).clicked() {
            self.run(Cmd::TellFriend, None, &ui.ctx().clone());
        }
        let r = Row::new(crate::i18n::t("Home page")).icon(Ico::Globe);
        if kit::row(ui, id("home"), &r).clicked() {
            crate::help::open_page("");
        }
        let r = Row::new(crate::i18n::t("Source code")).icon(Ico::Link);
        if kit::row(ui, id("source"), &r).clicked() {
            crate::launch::open(crate::help::REPO);
        }
        let r = Row::new(crate::i18n::t("Licenses and credits")).icon(Ico::File);
        if kit::row(ui, id("credits"), &r).clicked() {
            crate::launch::open(format!("{}/blob/main/ATTRIBUTION.md", crate::help::REPO));
        }
        let r = Row::new(crate::i18n::t("Privacy policy")).icon(Ico::Shield);
        if kit::row(ui, id("privacy"), &r).clicked() {
            crate::help::open_privacy();
        }
        let r = Row::new(crate::i18n::t("Report a problem")).icon(Ico::Error);
        if kit::row(ui, id("report"), &r).clicked() {
            self.run(Cmd::ReportProblem, None, &ui.ctx().clone());
        }
    }
}

/// A site rule being made or changed on a phone (Connection → Site rules → a rule): its row in
/// the rules' list (None: a new one), its site as typed, and its fields (the desktop's
/// `requestedit` model, checked the same way).
pub(crate) struct RuleEditPage {
    row: Option<usize>,
    site: String,
    edit: crate::requestedit::RequestEdit,
    choosing: Option<Dialog>,
}

impl RuleEditPage {
    pub(crate) fn new(s: &Settings, row: Option<usize>) -> Self {
        let rows = crate::options::rule_rows(s);
        let (site, edit) = match row.and_then(|i| rows.get(i)) {
            Some(r) => (
                r.rule.site.clone(),
                crate::requestedit::RequestEdit::rule(&r.rule, r.connections, s.max_connections),
            ),
            None => (
                String::new(),
                crate::requestedit::RequestEdit::rule(
                    &mdm_ipc::siterules::SiteRule::default(),
                    None,
                    s.max_connections,
                ),
            ),
        };
        RuleEditPage {
            row,
            site,
            edit,
            choosing: None,
        }
    }
}

impl App {
    /// Connection → Site rules: each rule (its site, what it sets), tap to change it, and Add.
    pub(crate) fn site_rules_rows(&mut self, ui: &mut Ui) -> MoreTap {
        let mut tap = MoreTap::None;
        note(ui, crate::i18n::t("Connection settings by site"), false);
        for (i, r) in crate::options::rule_rows(&self.settings).iter().enumerate() {
            let mut what: Vec<String> = Vec::new();
            if !r.rule.user_agent.is_empty() {
                what.push("User-Agent".into());
            }
            if !r.rule.headers.is_empty() {
                what.push(crate::i18n::tn(
                    r.rule.headers.len() as u64,
                    // i18n: the phone's Site rules: how many request headers a rule adds
                    "{n} header",
                    "{n} headers",
                ));
            }
            if let Some(n) = r.connections {
                what.push(crate::i18n::tn(
                    u64::from(n),
                    // i18n: the phone's Site rules: the number of connections a rule allows
                    "{n} connection",
                    "{n} connections",
                ));
            }
            if r.rule.browser_like {
                what.push(crate::i18n::t("Connect as a browser does").to_owned());
            }
            if r.rule.proxy.is_some() {
                what.push(crate::i18n::t("Proxy / Socks").to_owned());
            }
            let site = crate::i18n::ltr(&r.rule.site);
            let summary = what.join(" · ");
            let row = Row::new(&site).summary(&summary).icon(Ico::Globe);
            if kit::row(ui, egui::Id::unique(("phone-site-rule", i)), &row).clicked() {
                tap = MoreTap::Rule(Some(i));
            }
        }
        // i18n: the phone's Settings → Site rules: a row that adds a rule for a site
        let r = Row::new(crate::i18n::t("Add a rule")).icon(Ico::Plus);
        if kit::row(ui, egui::Id::unique("phone-site-rule-add"), &r).clicked() {
            tap = MoreTap::Rule(None);
        }
        tap
    }

    /// A site rule's page: its site, User-Agent, headers, connections, the browser-like
    /// connection and the proxy, then Save (and Delete for one that exists). True once saved
    /// or deleted (the page goes back).
    pub(crate) fn rule_edit_rows(&mut self, ui: &mut Ui, p: &mut RuleEditPage) -> bool {
        use crate::requestedit::PROXY_CHOICES;
        let ctx = ui.ctx().clone();
        kit::field(
            ui,
            egui::Id::unique("phone-rule-site"),
            crate::i18n::t("Site"),
            &mut p.site,
            Keyboard::Url,
            false,
            "*.example.com",
            None,
        );
        kit::field(
            ui,
            egui::Id::unique("phone-rule-agent"),
            "User-Agent",
            &mut p.edit.agent,
            Keyboard::Text,
            false,
            "",
            None,
        );
        kit::field_lines(
            ui,
            egui::Id::unique("phone-rule-headers"),
            // i18n: the phone's Site rule: the request headers it adds, one "Name: value" a line
            crate::i18n::t("Headers (one \"Name: value\" a line)"),
            &mut p.edit.headers,
            "Accept-Language: de",
            None,
            3,
        );
        let limit = self.settings.connection_limit();
        let r = Row::new(crate::i18n::t("Connections per download"))
            .trailing(Trailing::Switch(p.edit.own_conns));
        if kit::row(ui, egui::Id::unique("phone-rule-own-conns"), &r).clicked() {
            p.edit.own_conns = !p.edit.own_conns;
        }
        if p.edit.own_conns {
            kit::field(
                ui,
                egui::Id::unique("phone-rule-conns"),
                crate::i18n::t("Number"),
                &mut p.edit.conns,
                Keyboard::Number,
                false,
                "",
                None,
            );
        }
        // i18n: the phone's Site rule: a switch: these sites are asked the way a browser connects, from the first request
        let r = Row::new(crate::i18n::t("Connect as a browser does"))
            .trailing(Trailing::Switch(p.edit.browser_like));
        if kit::row(ui, egui::Id::unique("phone-rule-browser"), &r).clicked() {
            p.edit.browser_like = !p.edit.browser_like;
        }
        let r = Row::new(crate::i18n::t("Proxy / Socks"))
            .summary(crate::i18n::t(PROXY_CHOICES[p.edit.proxy.min(2)]));
        if kit::row(ui, egui::Id::unique("phone-rule-proxy"), &r).clicked() {
            p.choosing = Some(Dialog::choice(
                crate::i18n::t("Proxy / Socks"),
                PROXY_CHOICES
                    .iter()
                    .map(|c| crate::i18n::t(c).to_owned())
                    .collect(),
                Some(p.edit.proxy.min(2)),
            ));
        }
        if let Some(d) = &mut p.choosing {
            match kit::dialog(&ctx, egui::Id::unique("phone-rule-proxy-dialog"), d) {
                DialogOut::Open => {}
                DialogOut::Chose(k) => {
                    p.edit.proxy = k.min(2);
                    p.choosing = None;
                }
                _ => p.choosing = None,
            }
        }
        if p.edit.proxy == 2 {
            kit::field(
                ui,
                egui::Id::unique("phone-rule-proxy-addr"),
                crate::i18n::t("Address"),
                &mut p.edit.proxy_addr,
                Keyboard::Url,
                false,
                "socks5://host:1080",
                None,
            );
            kit::field(
                ui,
                egui::Id::unique("phone-rule-proxy-user"),
                crate::i18n::t("User"),
                &mut p.edit.proxy_user,
                Keyboard::Text,
                false,
                "",
                None,
            );
            kit::field(
                ui,
                egui::Id::unique("phone-rule-proxy-pass"),
                crate::i18n::t("Password"),
                &mut p.edit.proxy_pass,
                Keyboard::Text,
                true,
                "",
                None,
            );
        }
        if let Some(e) = &p.edit.error {
            note(ui, e, true);
        }
        let save = button_row(
            ui,
            egui::Id::unique("phone-rule-save"),
            crate::i18n::t("Save"),
            kit::Style::Primary,
            true,
        );
        let delete = p.row.is_some()
            && button_row(
                ui,
                egui::Id::unique("phone-rule-delete"),
                crate::i18n::t("Delete"),
                kit::Style::Outlined,
                true,
            );
        let mut rows = crate::options::rule_rows(&self.settings);
        if delete {
            if let Some(i) = p.row.filter(|i| *i < rows.len()) {
                rows.remove(i);
            }
            let mut new = self.settings.clone();
            crate::options::set_rule_rows(&mut new, &rows);
            self.phone_apply(new);
            return true;
        }
        if !save {
            return false;
        }
        let site = p.site.trim().to_owned();
        let taken = rows.iter().enumerate().any(|(i, r)| {
            Some(i) != p.row && mdm_ipc::siterules::same_pattern(&r.rule.site, &site)
        });
        let read = if site.is_empty() || site.contains(char::is_whitespace) {
            Err(crate::i18n::t("Type a site, such as example.com or *.example.com").to_owned())
        } else if taken {
            Err(crate::i18n::t("Another rule is for this site already: change that one").to_owned())
        } else {
            p.edit.read(limit)
        };
        match read {
            Ok(e) => {
                let rule = crate::options::RuleRow {
                    rule: mdm_ipc::siterules::SiteRule {
                        site,
                        user_agent: e.user_agent.unwrap_or_default(),
                        browser_like: e.browser_like,
                        headers: e.headers,
                        proxy: e.proxy,
                        proxy_user: e.proxy_login.0,
                        proxy_pass: e.proxy_login.1,
                    },
                    connections: e.connections,
                };
                match p.row {
                    Some(i) if i < rows.len() => rows[i] = rule,
                    _ => rows.push(rule),
                }
                let mut new = self.settings.clone();
                crate::options::set_rule_rows(&mut new, &rows);
                kit::haptic();
                self.phone_apply(new);
                true
            }
            Err(why) => {
                p.edit.error = Some(why);
                false
            }
        }
    }
}

impl App {
    /// Sites Logins → Allowed certificates: each site's own certificate allowed in a Security
    /// Alert (the site and why it was refused); a tap removes it, once confirmed.
    pub(crate) fn certs_rows(&mut self, ui: &mut Ui) -> MoreTap {
        let mut tap = MoreTap::None;
        if self.settings.allowed_certs.is_empty() {
            // i18n: the phone's Settings → Allowed certificates: the list is empty
            note(ui, crate::i18n::t("No certificates allowed"), false);
        }
        for (i, c) in self.settings.allowed_certs.iter().enumerate() {
            let reason = match c.problem {
                mdm_engine::CertProblem::Expired => crate::i18n::t("Expired"),
                mdm_engine::CertProblem::NotYetValid => crate::i18n::t("Not yet valid"),
                mdm_engine::CertProblem::Untrusted => crate::i18n::t("Not trusted"),
                mdm_engine::CertProblem::WrongName => crate::i18n::t("Wrong name"),
                _ => crate::i18n::t("Other"),
            };
            let site = crate::i18n::ltr(&crate::dialogs::site_label(&c.host, c.port));
            let r = Row::new(&site).summary(reason).icon(Ico::Shield);
            if kit::row(ui, egui::Id::unique(("phone-cert", i)), &r).clicked() {
                tap = MoreTap::Edit(MoreEdit::Cert(i));
            }
        }
        tap
    }
}
