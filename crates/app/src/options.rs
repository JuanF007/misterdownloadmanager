//! Options (Downloads → Options, the toolbar's Options): IDM's configuration dialog, nine pages
//! in a two-row tab control (notes/ui-spec/options-dialog.md). Light in both modes, as IDM's.
//! It edits a copy of the settings: OK applies it, the close box and Escape discard it.

use egui::{Pos2, Rect, Sense, Ui, pos2, vec2};

use crate::dialogs::{Outcome, window};
use crate::icons::Icon;
use crate::model::Category;
use crate::regional::DateOrder;
use crate::settings::{self, ProxyKind, Settings};
// Pages are laid out in English pixels: `fill` makes each one where it is on screen, `text`
// starts at an English pen, and a widget given a screen rect (from `r`) turns it back into its
// English rect (`winui::rect` both ways) before laying out its inside.
use crate::winui::{
    self, ButtonKind, LIGHT_BG, LIGHT_DISABLED, LIGHT_PAGE, LIGHT_TEXT, fill_l as fill, r, text,
};

pub const DUPLICATE: [&str; 4] = [
    crate::i18n::mark("Show a dialog and ask what to do."),
    crate::i18n::mark("Add the duplicate with a numbered file name"),
    crate::i18n::mark("Add the duplicate and overwrite the existing file"),
    crate::i18n::mark(
        "If existing file is complete, show download complete dialog; otherwise resume it.",
    ),
];
/// Options → Archives → "What an archive holds goes:", by `Settings::extract_subfolder`.
pub const EXTRACT_INTO: [&str; 3] = [
    // i18n: Options → Archives: where extracted files go
    crate::i18n::mark("Into a folder named after it, when it holds several things"),
    // i18n: Options → Archives: where extracted files go
    crate::i18n::mark("Always into a folder named after it"),
    // i18n: Options → Archives: where extracted files go
    crate::i18n::mark("Straight into the archive's folder"),
];
pub(crate) const SOUND_EVENTS: [&str; 4] = [
    crate::i18n::mark("Download complete"),
    crate::i18n::mark("Download failed"),
    crate::i18n::mark("Queue processing started"),
    crate::i18n::mark("Queue processing stopped/finished"),
];

/// General → Download panels → Button size (#1278), as Options shows it: Automatic (neither of
/// the settings: the round button in a feed and over a small player, the words over a big one),
/// Full (`video_panel_full`) or Compact (`video_panel_compact`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PanelSize {
    Auto,
    Full,
    Compact,
}

impl PanelSize {
    /// In the order Options lists them.
    const ALL: [PanelSize; 3] = [PanelSize::Auto, PanelSize::Full, PanelSize::Compact];

    fn of(s: &Settings) -> Self {
        if s.video_panel_compact {
            PanelSize::Compact
        } else if s.video_panel_full {
            PanelSize::Full
        } else {
            PanelSize::Auto
        }
    }

    fn set(self, s: &mut Settings) {
        s.video_panel_compact = self == PanelSize::Compact;
        s.video_panel_full = self == PanelSize::Full;
    }
}

/// A small entry dialog opened from a page.
enum Sub {
    /// Sites Logins → New / Edit: (row being edited, site/path, user, password).
    Login(Option<usize>, String, String, String),
    /// Connection → New / Edit exception: (row, server, number).
    Exception(Option<usize>, String, String),
    /// General → Download panels → Edit...: (the button over videos on, its size (#1278), its
    /// scale in percent (#1923), the sites it stays off, what Export / Import said).
    Panels(bool, PanelSize, u16, String, String),
    /// General → Keys...: (also take the files the browser would open, the bypass key).
    Keys(bool, String),
    /// Downloads → Customize "Download progress" dialog → Edit... (#1041, #1966, #3020): (show
    /// it when a download starts, starts it minimized, several open side by side).
    Progress {
        show: bool,
        minimized: bool,
        side_by_side: bool,
    },
    /// General → Test browser integration...: the checks, read beside the window (#1218) when it
    /// opened, and again once a Set it up finished.
    Test(crate::extension::Tester),
    /// File types → "Don't start downloading automatically from the following addresses" →
    /// Edit list...: one address pattern per line.
    Addresses(String),
    /// Connection → DNS → Settings...: how the DNS is asked, its servers, a test.
    Dns(DnsEdit),
    /// Accounts → Add...: the service, a pasted token, and the sign-in running (#44).
    Account(AccountEdit),
    /// Remote → Pair a device...: the code shown, until a device pairs or it is closed.
    Pair,
    /// Remote → Send to devices... (#2141): the MDMs this one sends to, those on the network,
    /// and a pairing with one.
    SendTo(Box<SendToEdit>),
    /// Remote → aria2 RPC... (#2171): the server aria2's programs hand downloads to.
    Aria2,
    /// Archives → Archive passwords...: one password per line (#37).
    Passwords(String),
    /// Connection → Site rules... (#1778): the rules, and the one being edited.
    Rules(Box<RulesEdit>),
    /// Sites Logins → Certificates... (#1964): the allowed HTTPS site certificates.
    Certs(winui::RowList),
    /// Export / Import... (#1891): the settings to a file or the clipboard, and back.
    Transfer,
    /// Import settings: what an import changes, before it is applied, each ticked or not
    /// (#2600). The changes that decide most, and the others: each list's own state; and
    /// which changes show their list's entries.
    Review(
        Box<(
            crate::settingsio::Review,
            winui::RowList,
            winui::RowList,
            Vec<bool>,
        )>,
    ),
}

/// One row of Site rules: a rule and its number of connections (the exception under its
/// pattern, Options → Connection → Exceptions).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RuleRow {
    pub(crate) rule: mdm_ipc::siterules::SiteRule,
    pub(crate) connections: Option<u32>,
}

/// Site rules' window (#1778): its rows, their order the order they are tried in.
struct RulesEdit {
    rows: Vec<RuleRow>,
    list: winui::RowList,
    /// The rule being edited: its row (None: a new one), its site as typed, its fields.
    editing: Option<(Option<usize>, String, crate::requestedit::RequestEdit)>,
}

/// The settings' site rules and exceptions as Site rules' rows: each rule with the exception
/// under its pattern, then the exceptions no rule has, each list in its order.
pub(crate) fn rule_rows(s: &Settings) -> Vec<RuleRow> {
    use mdm_ipc::siterules::same_pattern;
    let mut rows: Vec<RuleRow> = s
        .site_rules
        .iter()
        .map(|rule| RuleRow {
            rule: rule.clone(),
            connections: s
                .conn_exceptions
                .iter()
                .find(|(site, _)| same_pattern(site, &rule.site))
                .map(|(_, n)| *n),
        })
        .collect();
    for (site, n) in &s.conn_exceptions {
        if !rows.iter().any(|r| same_pattern(&r.rule.site, site)) {
            rows.push(RuleRow {
                rule: mdm_ipc::siterules::SiteRule {
                    site: site.clone(),
                    ..Default::default()
                },
                connections: Some(*n),
            });
        }
    }
    rows
}

/// Site rules' rows back into the settings, in their order: the rules that set more than a
/// number of connections, and the numbers as exceptions (which older versions read too).
pub(crate) fn set_rule_rows(s: &mut Settings, rows: &[RuleRow]) {
    s.site_rules = rows
        .iter()
        .filter(|r| r.rule.sets_anything())
        .map(|r| r.rule.clone())
        .collect();
    s.conn_exceptions = rows
        .iter()
        .filter_map(|r| Some((r.rule.site.clone(), r.connections?)))
        .collect();
}

// i18n: button at the bottom of Options, beside OK: opens the window that exports the settings to a file or as text, and imports them
const TRANSFER: &str = crate::i18n::mark("Export / Import...");

/// Options → Remote's page number (the tabs' numbers).
const REMOTE_PAGE: usize = 11;

/// The most tries Options → Connection's "Retries when a download fails" allows (#2694).
const RETRIES_MAX: u32 = 20;

/// Where General's checkboxes start, and how far apart they are (14, were 15; macOS has a row
/// more): Send crash reports automatically, the last, still ends before the shortcut's row.
const GENERAL_TOP: f32 = if cfg!(target_os = "macos") {
    78.0
} else {
    91.0
};
const GENERAL_STEP: f32 = 14.0;
/// How far down General goes from the shortcut's row on (for "Delete files for good", #2661).
const GENERAL_REST: f32 = 15.0;
/// Test browser integration: from a check's line to the path under it (#818).
const DETAIL_H: f32 = 18.0;
/// What the Sites Logins list shows in place of a password: the same for every one; nothing
/// for a login without one.
const PASSWORD_MASK: &str = "********";

/// The Sites Logins list's Password column for `pass`.
fn password_shown(pass: &str) -> String {
    if pass.is_empty() {
        String::new()
    } else {
        PASSWORD_MASK.to_owned()
    }
}

/// Connection → DNS's sub-dialog: a copy of the DNS fields, kept on OK.
struct DnsEdit {
    mode: u8,
    provider: String,
    servers: String,
    tls_name: String,
    doh_url: String,
    nextdns_id: String,
    fallback: bool,
    /// The Test button's answer (shared with its thread): None while it runs.
    test: Option<TestSlot>,
}

/// A test's answer line and whether it worked, filled in by its thread.
type TestSlot = std::sync::Arc<std::sync::Mutex<Option<(String, bool)>>>;

/// Archives → the archive test (#1661): the check box, its number box and the unit, one line.
const TEST_SENTENCE: &str =
    // i18n: Options → Archives check box with a number box in it: {gb} is the box (a size in gigabytes, 4 at first); the words before it are the check box's caption, those after it follow the box, on one line. A test reads the archive back whole and checks it before its download counts as done
    crate::i18n::mark("Test archives when their download completes, up to {gb} GB");

/// The largest limit for the archive test that can be typed, in GB.
pub(crate) const TEST_GB_MAX: u32 = 1024;

/// Archives → Link grabber (#1774): how deep a folder given to Link grabber is read, and its
/// files of which types, one line.
const FOLDER_SENTENCE: &str =
    // i18n: Options → Archives → Link grabber, one line with two boxes: an FTP folder or a web server's folder listing ("Index of") given to Link grabber is read with its subfolders: {depth} is a number box (how many levels of subfolders, 3 at first; 0 is the folder's own files only), {types} a text box (file types such as ISO ZIP; empty for every type)
    crate::i18n::mark("Folders: {depth} levels deep, types: {types}");

/// Archives → Use another program... (#1525): the program picked, and whether it answered as
/// 7-Zip's command line, once it has.
type Checked7zip = std::sync::Arc<std::sync::Mutex<Option<(std::path::PathBuf, bool)>>>;

impl DnsEdit {
    fn from(s: &Settings) -> Self {
        DnsEdit {
            mode: if s.dns_mode == 0 { 3 } else { s.dns_mode },
            provider: s.dns_provider.clone(),
            servers: s.dns_servers.clone(),
            tls_name: s.dns_tls_name.clone(),
            doh_url: s.dns_doh_url.clone(),
            nextdns_id: s.dns_nextdns_id.clone(),
            fallback: s.dns_fallback,
            test: None,
        }
    }

    fn choice(&self) -> Result<mdm_engine::DnsChoice, String> {
        settings::dns_choice(
            self.mode,
            &self.provider,
            &self.servers,
            &self.tls_name,
            &self.doh_url,
            &self.nextdns_id,
            self.fallback,
        )
    }

    fn save(self, s: &mut Settings) {
        s.dns_mode = self.mode;
        s.dns_provider = self.provider;
        s.dns_servers = self.servers.trim().to_owned();
        s.dns_tls_name = self.tls_name.trim().to_owned();
        s.dns_doh_url = self.doh_url.trim().to_owned();
        s.dns_nextdns_id = self.nextdns_id.trim().to_lowercase();
        s.dns_fallback = self.fallback;
    }
}

/// What Options looks for on the disk as it opens (#1292: beside the window's thread).
struct Found {
    seven_zip: Option<std::path::PathBuf>,
    hatch_zip: Option<std::path::PathBuf>,
    cookie_browser: usize,
}

/// Look for what Options names on the disk ([`Found`]) on a thread of its own.
fn look_for_tools(s: &Settings) -> std::sync::mpsc::Receiver<Found> {
    let (tx, rx) = std::sync::mpsc::channel();
    let (chosen, s) = (s.seven_zip_path.clone(), s.clone());
    crate::launch::spawn("options: tools", move || {
        let _ = tx.send(Found {
            seven_zip: crate::extractq::seven_zip_for(&chosen),
            hatch_zip: crate::extractq::hatch_zip(),
            cookie_browser: cookie_browser_at(&s),
        });
    });
    rx
}

/// [`cookie_browser_at`] without the disk: the browser chosen, else the first.
fn cookie_browser_chosen(s: &Settings) -> usize {
    mdm_tools::proc::cookie_browsers()
        .iter()
        .position(|b| *b == s.video_cookies)
        .unwrap_or(0)
}

/// Sites Logins → Cookies for video sites' browser at first (#229): the one chosen, else the
/// first browser whose extension reached MDM when yt-dlp reads it (MDM doesn't know the
/// system's default browser), else Firefox, which yt-dlp reads on every system.
fn cookie_browser_at(s: &Settings) -> usize {
    let browsers = mdm_tools::proc::cookie_browsers();
    let seen = mdm_ipc::extension::seen_browsers();
    let by_extension = seen.iter().find_map(|(name, _)| {
        let ytdlp = match name.as_str() {
            "Mozilla Firefox" => "firefox",
            "Google Chrome" => "chrome",
            "Microsoft Edge" => "edge",
            "Brave Browser" => "brave",
            "Opera" => "opera",
            "Apple Safari" => "safari",
            _ => return None,
        };
        browsers.iter().position(|b| *b == ytdlp)
    });
    browsers
        .iter()
        .position(|b| *b == s.video_cookies)
        .or(by_extension)
        .unwrap_or(0)
}

/// Connection → DNS's list: the system's, the services by name, the user's own.
/// A label's colon taken off, for a phone's field or row title ("Name:" gives "Name").
pub(crate) fn no_colon_text(s: &str) -> &str {
    s.trim_end_matches([':', '\u{ff1a}', ' '])
}

pub(crate) fn dns_names() -> Vec<String> {
    let mut out = vec![
        // i18n: Options → Connection → DNS: the operating system's own DNS (the default)
        crate::i18n::t("The system's DNS").to_owned(),
    ];
    out.extend(mdm_engine::dns::PRESETS.iter().map(|p| p.name.to_owned()));
    // i18n: Options → Connection → DNS: a DNS server the user types in
    out.push(crate::i18n::t("Another DNS...").to_owned());
    out
}

pub(crate) fn dns_index(s: &Settings) -> usize {
    if s.dns_mode == 0 {
        return 0;
    }
    let presets = mdm_engine::dns::PRESETS;
    presets
        .iter()
        .position(|p| p.id == s.dns_provider)
        .map_or(presets.len() + 1, |i| i + 1)
}

pub(crate) fn set_dns_index(s: &mut Settings, i: usize) {
    let presets = mdm_engine::dns::PRESETS;
    if i == 0 {
        s.dns_mode = 0;
        return;
    }
    s.dns_provider = presets
        .get(i - 1)
        .map_or("custom".to_owned(), |p| p.id.to_owned());
    if s.dns_mode == 0 {
        s.dns_mode = 3;
    }
    // A service that isn't offered this way (NextDNS plain) moves to DNS over HTTPS.
    if let (Some(p), Some(m)) = (presets.get(i - 1), settings::dns_mode(s.dns_mode))
        && !p.offers(m)
    {
        s.dns_mode = 3;
    }
}

pub struct OptionsDialog {
    s: Settings,
    /// The settings it opened with: OK applies only what changed from them.
    pub from: Settings,
    page: usize,
    /// A phone (phone.rs): a section's page is open, else the list of sections is shown.
    phone_section: bool,
    /// A phone's list of sections asked for the Helpers window (yt-dlp, ffmpeg, gallery-dl): the
    /// app opens it ([`Self::take_programs_asked`]).
    programs_asked: bool,
    /// The browsers check list's scroll and selection.
    browser_rows: winui::RowList,
    category: usize,
    cat_dir: String,
    /// Connection → "Default max. conn. number", as typed.
    conns: String,
    /// Connection → "Retries when a download fails" (#2694), as typed.
    retries: String,
    mb: String,
    /// File types → "Don't take files smaller than", as typed (KB).
    min_kb: String,
    hours: String,
    /// The exceptions' and site logins' lists: scroll and selection.
    exc_rows: winui::RowList,
    login_rows: winui::RowList,
    /// Accounts' list (#44).
    account_rows: winui::RowList,
    /// The Sounds list's scroll and selection.
    sound_rows: winui::RowList,
    sub: Option<Sub>,
    /// Save to → New / Edit...: the category editor (D-021).
    cat_edit: Option<crate::categories::CategoryDialog>,
    /// Save to → Restore the built-in categories: its question (#93).
    restore_ask: Option<crate::dialogs::Confirm>,
    /// General → Keep download statistics unticked: whether to delete what is kept (#2434).
    stats_ask: Option<crate::dialogs::Confirm>,
    /// Its answer was Yes: the record is deleted when OK closes Options with it off.
    delete_stats: bool,
    /// Connection caps the engine learned, shown as "(auto)" rows under Exceptions.
    learned: Vec<(String, u32)>,
    /// 7-Zip's program (Archives: RAR goes through it): the one chosen there, else the one
    /// looked for when the window opens.
    seven_zip: Option<std::path::PathBuf>,
    /// Archives → Use another program... (#1525): the program picked, being asked beside the
    /// window whether it is 7-Zip's command line (`extractq::is_7zip`), and its answer.
    checking_7zip: Option<Checked7zip>,
    /// The program last picked there didn't answer as 7-Zip: said in place of the line that
    /// names the program, until another is picked.
    not_7zip: bool,
    /// HatchZip's command line program (Archives: extract in place), looked for with 7-Zip.
    hatch_zip: Option<std::path::PathBuf>,
    /// What the window looks for on the disk as it opens (7-Zip and HatchZip along the PATH,
    /// the browsers whose extension reached MDM), beside the window's thread (#1292): until it
    /// is in, 7-Zip and HatchZip aren't named and the cookies' browser is the one chosen.
    found: Option<std::sync::mpsc::Receiver<Found>>,
    /// Archives → Use MDM's own 7-Zip again: the one looked for beside the window's thread.
    own_7zip: Option<std::sync::mpsc::Receiver<Option<std::path::PathBuf>>>,
    /// 7-Zip was chosen in the window since it opened: what was found then doesn't replace it.
    seven_zip_chosen: bool,
    /// The cookies' browser was chosen in the window since it opened.
    cookie_browser_chosen: bool,
    /// Proxy / Socks → Network adapter (#35): the computer's adapters, read again every 2 s.
    adapters: Option<(std::time::Instant, Vec<mdm_engine::net::Adapter>)>,
    /// Proxy / Socks → Test (#1558): the answer, shared with its thread (None while it runs).
    proxy_test: Option<TestSlot>,
    /// Remote (#141): the running remote control (its state, paired devices, pairing), the
    /// port as typed, and the paired devices list's scroll and selection.
    remote: Option<mdm_remote::Remote>,
    port: String,
    /// Remote → aria2 RPC... (#2171): the running server (its state) and its port as typed.
    aria2: Option<mdm_aria2::Server>,
    aria2_port: String,
    /// Archives → Test archives ... up to {gb} GB (#1661): the number as typed.
    test_gb: String,
    /// Archives → Link grabber → Folders: {depth} levels deep (#1774): the number as typed.
    folder_depth: String,
    device_rows: winui::RowList,
    /// Sites Logins → Cookies for video sites (#229): the browser in the list (an index into
    /// `mdm_tools::proc::cookie_browsers`), kept while Off is chosen.
    cookie_browser: usize,
    /// General → Shortcut to show or hide window (#558): waiting for a key combination.
    recording_hotkey: bool,
    /// General → Shortcut to show or hide window (#558): true when the chosen shortcut could not
    /// be registered because another program holds it.
    hotkey_taken: bool,
    /// Downloads → User-Agent → Automatic (#668): the default browser's, the box then shows it;
    /// unticked, the box's own text (empty is automatic again when the window opens next).
    ua_auto: bool,
    /// Download complete snoozed (#741), as the app has it now (set before each frame): the
    /// Downloads page says until when, with Resume now.
    pub snoozed_until: Option<crate::finish::Until>,
    /// Resume now was clicked: the app ends the snooze (at once, not on OK).
    pub resume_snooze: bool,
    /// Export / Import settings (#1891): a pick, a paste or an import under way, what was said.
    transfer: crate::settingsio::Transfer,
    /// Import settings → Apply: the window closes as with OK.
    imported: bool,
    /// General → Send crash reports automatically (#2707): kept in its own file
    /// (crash-reports.json, crashsend.rs), read beside the window as it opens. Asked for yet,
    /// read yet, the answer as read (None: never answered), and the box.
    crash_asked: bool,
    crash_read: bool,
    crash_was: Option<bool>,
    crash_send: bool,
}

impl OptionsDialog {
    /// True while the user is recording a new global shortcut in General (#558).
    pub fn is_recording_hotkey(&self) -> bool {
        self.recording_hotkey
    }

    /// The shortcut currently shown in General (#558), for live registration while Options is open.
    pub fn draft_hotkey(&self) -> &str {
        &self.s.show_hide_hotkey
    }

    /// Updates whether the current shortcut failed to register because another program holds it.
    pub fn set_hotkey_taken(&mut self, taken: bool) {
        self.hotkey_taken = taken;
    }
    /// Open on tab `page` (the numbers in `tabs`: 0 General … 4 Connection, 5 Proxy / Socks,
    /// 6 Sites Logins, 7 Accounts, 8 Sounds, 9 Regional, 10 Archives); for `/show options:<tab>`.
    pub fn on_page(mut self, page: usize) -> Self {
        self.page = page;
        self
    }

    /// With Save to's category `key` chosen (its settings name, `Programs`; a user's by its
    /// name), for `/show options:saveto:<category>`: screenshots of a category's file types.
    pub fn with_category(mut self, key: &str, downloads: &std::path::Path) -> Self {
        let cats = Category::all();
        if let Some(i) = cats.iter().position(|c| c.key().eq_ignore_ascii_case(key)) {
            self.category = i;
            self.cat_dir = display_dir(&self.s.category_dir(cats[i], downloads));
        }
        self
    }

    /// With the app's remote control (Remote: its state, devices and pairing).
    pub fn with_remote(mut self, remote: Option<mdm_remote::Remote>) -> Self {
        self.remote = remote;
        self
    }

    /// With the app's aria2 RPC server (Remote → aria2 RPC...: its state).
    pub fn with_aria2(mut self, server: Option<mdm_aria2::Server>) -> Self {
        self.aria2 = server;
        self
    }

    /// With Remote → aria2 RPC... open (`/show options:aria2`).
    pub fn with_aria2_window(mut self) -> Self {
        self.page = REMOTE_PAGE;
        self.sub = Some(Sub::Aria2);
        self
    }

    /// With Remote → Pair a device... open (`/show options:pair`).
    pub fn with_pairing(mut self) -> Self {
        self.page = REMOTE_PAGE;
        self.pair();
        self
    }

    /// With Remote → Send to devices... open (`/show options:sendto`, the list's Send to →
    /// Pair a device..., #2141).
    pub fn with_send_to(mut self) -> Self {
        self.page = REMOTE_PAGE;
        if !matches!(self.sub, Some(Sub::SendTo(_))) {
            self.sub = Some(Sub::SendTo(Box::default()));
        }
        self
    }

    /// With General → Download panels → Edit... open (`/show options:panels`).
    pub fn with_panels(mut self) -> Self {
        self.sub = Some(Sub::Panels(
            self.s.video_panel,
            PanelSize::of(&self.s),
            mdm_ipc::capture::clean_video_panel_scale(self.s.video_panel_scale),
            self.s.video_panel_sites.clone(),
            String::new(),
        ));
        self
    }

    /// With General → Test browser integration's window over it, Accounts → Add's, or
    /// Downloads → Customize "Download progress" dialog's (`/show options:test`,
    /// `options:account`, `options:progress`: screenshots, #192, #1041), or General → Keys...
    /// (`options:keys`, #1495).
    pub fn with_window(mut self, name: &str) -> Self {
        match name {
            "test" => {
                self.sub = Some(Sub::Test(crate::extension::Tester::new(
                    self.s.advanced_integration,
                )))
            }
            "account" => self.sub = Some(Sub::Account(AccountEdit::default())),
            "progress" => {
                self.sub = Some(Sub::Progress {
                    show: self.s.show_progress,
                    minimized: self.s.show_progress_minimized,
                    side_by_side: self.s.download_windows_side_by_side,
                })
            }
            "keys" => {
                self.sub = Some(Sub::Keys(
                    self.s.capture_opened,
                    self.s.capture_bypass_key.clone(),
                ))
            }
            // Export / Import... (#1891).
            "settings" => self.sub = Some(Sub::Transfer),
            "certs" => {
                self.page = 6;
                self.sub = Some(Sub::Certs(Default::default()));
            }
            // Connection → Site rules... (#1778), and with its first rule (else a new one) open.
            "siterules" | "siterule" => {
                let rows = rule_rows(&self.s);
                let editing = (name == "siterule").then(|| {
                    let default = self.s.max_connections;
                    match rows.first() {
                        Some(row) => (
                            Some(0),
                            row.rule.site.clone(),
                            crate::requestedit::RequestEdit::rule(
                                &row.rule,
                                row.connections,
                                default,
                            ),
                        ),
                        None => (
                            None,
                            String::new(),
                            crate::requestedit::RequestEdit::rule(
                                &Default::default(),
                                None,
                                default,
                            ),
                        ),
                    }
                });
                self.sub = Some(Sub::Rules(Box::new(RulesEdit {
                    rows,
                    list: Default::default(),
                    editing,
                })));
            }
            _ => {}
        }
        self
    }

    pub fn new(
        settings: &Settings,
        downloads: &std::path::Path,
        learned: Vec<(String, u32)>,
    ) -> Self {
        let mut s = settings.clone();
        let from = s.clone();
        strip_proxy_scheme(&mut s);
        tick_manual_protocols(&mut s);
        OptionsDialog {
            from,
            crash_asked: false,
            crash_read: false,
            crash_was: None,
            crash_send: false,
            browser_rows: Default::default(),
            cat_dir: display_dir(&s.category_dir(Category::General, downloads)),
            conns: s.max_connections.clamp(1, s.connection_limit()).to_string(),
            retries: s.retry_failed.min(RETRIES_MAX).to_string(),
            mb: s.limits_mb.to_string(),
            min_kb: s.capture_min_kb.to_string(),
            hours: s.limits_hours.to_string(),
            s,
            page: 0,
            phone_section: false,
            programs_asked: false,
            category: 0,
            exc_rows: Default::default(),
            login_rows: Default::default(),
            account_rows: Default::default(),
            sound_rows: Default::default(),
            sub: None,
            cat_edit: None,
            restore_ask: None,
            stats_ask: None,
            delete_stats: false,
            learned,
            seven_zip: None,
            checking_7zip: None,
            not_7zip: false,
            hatch_zip: None,
            found: Some(look_for_tools(settings)),
            own_7zip: None,
            seven_zip_chosen: false,
            cookie_browser_chosen: false,
            adapters: None,
            proxy_test: None,
            remote: None,
            port: settings.remote_port.to_string(),
            aria2: None,
            aria2_port: settings.aria2_port.to_string(),
            test_gb: settings.test_archives_gb.to_string(),
            folder_depth: settings.grabber_depth.to_string(),
            device_rows: Default::default(),
            cookie_browser: cookie_browser_chosen(settings),
            recording_hotkey: false,
            hotkey_taken: false,
            ua_auto: settings.own_user_agent().is_none(),
            snoozed_until: None,
            resume_snooze: false,
            transfer: Default::default(),
            imported: false,
        }
    }

    /// What was looked for beside the window's thread, once it is in ([`Found`]); until then the
    /// window looks again shortly.
    fn take_found(&mut self, ctx: &egui::Context) {
        use std::sync::mpsc::TryRecvError;
        match self.found.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(found)) => {
                self.found = None;
                if !self.seven_zip_chosen {
                    self.seven_zip = found.seven_zip;
                }
                self.hatch_zip = found.hatch_zip;
                if !self.cookie_browser_chosen {
                    self.cookie_browser = found.cookie_browser;
                }
            }
            Some(Err(TryRecvError::Disconnected)) => self.found = None,
            Some(Err(TryRecvError::Empty)) | None => {}
        }
        match self.own_7zip.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(exe)) => {
                self.own_7zip = None;
                self.seven_zip = exe;
            }
            Some(Err(TryRecvError::Disconnected)) => self.own_7zip = None,
            Some(Err(TryRecvError::Empty)) | None => {}
        }
        if self.found.is_some() || self.own_7zip.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    /// `Done(settings)` on OK.
    pub fn show(&mut self, ctx: &egui::Context, downloads: &std::path::Path) -> Outcome<Settings> {
        self.take_found(ctx);
        // The answer to "Send crash reports automatically?", read beside the window.
        if !std::mem::replace(&mut self.crash_asked, true) {
            crate::crashsend::read_for_options(ctx);
        }
        if !self.crash_read
            && let Some(was) = crate::crashsend::consent_read()
        {
            self.crash_read = true;
            self.crash_was = was;
            self.crash_send = was.unwrap_or(false);
        }
        let modal = self.sub.is_some()
            || self.cat_edit.is_some()
            || self.restore_ask.is_some()
            || self.stats_ask.is_some();
        if modal || self.page != 0 {
            self.recording_hotkey = false;
        }
        // A phone (phone.rs): the sections as a list of rows, each opening its page.
        let phone = crate::app::phone::active(ctx);
        let listing = phone && !self.phone_section;
        let client = if listing {
            // The sections, and Helpers after them.
            let rows =
                PHONE_SECTIONS.len() as f32 + f32::from(u8::from(crate::edition::SELF_UPDATE));
            [
                crate::app::phone::sheet_width(ctx),
                rows * PHONE_ROW + 16.0 + 60.0,
            ]
        } else if phone {
            // A section's page on a phone: no tabs, so its content (16 to 414 points) is laid
            // out 412 wide, moved left by `PHONE_PAGE_SHIFT`: full size on most phones.
            [430.0 - 2.0 * PHONE_PAGE_SHIFT, 506.0]
        } else {
            [430.0, 506.0]
        };
        // A section's page on a phone: its name in the top bar, with ← back to the list.
        let title = if phone && !listing {
            crate::app::phone::sheet_back(ctx);
            PHONE_SECTIONS
                .iter()
                .find(|(p, _)| *p == self.page)
                .map_or("General", |(_, l)| *l)
        } else {
            // i18n: window title: the Options window
            "Mister Download Manager Configuration"
        };
        let outcome = window(ctx, "options", title, client, false, LIGHT_BG(), |ui, o| {
            if listing {
                return self.phone_list(ui, o, client[0]);
            }
            let o = if phone {
                o - vec2(PHONE_PAGE_SHIFT, 0.0)
            } else {
                o
            };
            // A phone: ← in the top bar, or Back, goes back to the list.
            if phone && winui::take_key(ui, egui::Key::Escape) {
                self.phone_section = false;
                return Outcome::Open;
            }
            // Ctrl+Tab through the pages in the tabs' order (Archives, 10, came last).
            const ORDER: [usize; 12] = [0, 1, 2, 3, 4, 11, 5, 6, 7, 8, 9, 10];
            let at = ORDER.iter().position(|p| *p == self.page).unwrap_or(0);
            let by_key = winui::tab_keys(ui, ORDER.len(), at).map(|i| ORDER[i]);
            let tabbed = if phone { None } else { tabs(ui, o, self.page) };
            if let Some(p) = tabbed.or(by_key) {
                self.page = p;
            }
            match self.page {
                0 => self.general(ui, o),
                1 => self.file_types(ui, o),
                2 => self.save_to(ui, o, downloads),
                3 => self.downloads(ui, o),
                4 => self.connection(ui, o),
                5 => self.proxy(ui, o),
                6 => self.logins(ui, o),
                7 => self.accounts(ui, o),
                9 => self.regional(ui, o),
                10 => self.archives(ui, o),
                REMOTE_PAGE => self.remote_page(ui, o),
                8 => self.sounds(ui, o),
                _ => self.regional(ui, o),
            }
            // A phone's OK is under its list of sections (`phone_list`).
            let ok = !phone
                && winui::button_light(
                    ui,
                    r(o, 269.0, 477.0, 73.0, 21.0),
                    "OK",
                    ButtonKind::Default,
                    false,
                )
                .clicked();
            if !phone
                && winui::button_light(
                    ui,
                    r(o, 350.0, 477.0, 73.0, 21.0),
                    // i18n: noun: button that opens the help
                    "Help",
                    ButtonKind::Normal,
                    false,
                )
                .clicked()
            {
                crate::help::open_page("options.md");
            }
            // Export / Import... (#1891), beside OK on every page but Save to, whose Restore the
            // built-in categories has that place (a phone: Settings → Export and import).
            if !phone && self.page != 2 {
                let p = ui.painter().clone();
                let at =
                    winui::button_row_from_left(&p, &[(TRANSFER, 21.0, 120.0)], 8.0, 261.0, 240.0);
                if winui::button_light(
                    ui,
                    r(o, at[0].0, 477.0, at[0].1, 21.0),
                    TRANSFER,
                    ButtonKind::Normal,
                    false,
                )
                .clicked()
                {
                    self.sub = Some(Sub::Transfer);
                }
            }
            if modal {
                Outcome::Open
            } else if winui::escape_pressed(ui) {
                Outcome::Closed
            } else if ok || winui::enter_pressed(ui) {
                Outcome::Done(())
            } else {
                Outcome::Open
            }
        });
        if self.sub.is_some() {
            self.sub_dialog(ctx);
        }
        if let Some(d) = &mut self.cat_edit {
            match d.show(ctx, &crate::categories::names()) {
                Outcome::Open => {}
                Outcome::Closed => self.cat_edit = None,
                Outcome::Done(e) => {
                    self.cat_edit = None;
                    let cat = crate::categories::apply(&mut self.s, e, downloads);
                    // Show the category just made or changed.
                    if let Some(i) = Category::all().iter().position(|c| *c == cat) {
                        self.category = i;
                    }
                    self.cat_dir = display_dir(&self.s.category_dir(cat, downloads));
                }
            }
        }
        // Keep download statistics unticked: Yes deletes the record on OK, No keeps it.
        if let Some(d) = &mut self.stats_ask {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => {
                    self.stats_ask = None;
                    self.delete_stats = false;
                }
                Outcome::Done(()) => {
                    self.stats_ask = None;
                    self.delete_stats = true;
                }
            }
        }
        if let Some(d) = &mut self.restore_ask {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.restore_ask = None,
                Outcome::Done(()) => {
                    self.restore_ask = None;
                    // In this draft: Cancel undoes it, as it undoes the dialog's other edits.
                    crate::categories::restore(&mut self.s);
                    let cats = Category::all();
                    self.category = self.category.min(cats.len() - 1);
                    self.cat_dir =
                        display_dir(&self.s.category_dir(cats[self.category], downloads));
                }
            }
        }
        // Import settings → Apply (#1891): OK with the imported settings in.
        let outcome = if std::mem::take(&mut self.imported) {
            Outcome::Done(())
        } else {
            outcome
        };
        match outcome {
            Outcome::Done(()) => {
                // Only a change is written: an unanswered question stays one (crashsend.rs).
                if self.crash_read
                    && let Some(send) =
                        crate::crashsend::options_answer(self.crash_was, self.crash_send)
                {
                    crate::crashsend::save_from_options(send);
                }
                Outcome::Done(self.resolved())
            }
            Outcome::Closed => Outcome::Closed,
            Outcome::Open => Outcome::Open,
        }
    }

    /// The settings as OK keeps them: the copy, with the numbers as typed in their boxes.
    fn resolved(&self) -> Settings {
        let mut s = self.s.clone();
        s.max_connections = self
            .conns
            .parse()
            .unwrap_or(8)
            .clamp(1, s.connection_limit());
        s.retry_failed = self
            .retries
            .parse()
            .unwrap_or(s.retry_failed)
            .min(RETRIES_MAX);
        s.limits_mb = self.mb.parse().unwrap_or(s.limits_mb).max(1);
        s.capture_min_kb = self.min_kb.parse().unwrap_or(0);
        s.limits_hours = self.hours.parse().unwrap_or(s.limits_hours).max(1);
        s.remote_port = self.remote_port();
        s.aria2_port = self.aria2_port();
        s.aria2_token = self.aria2_secret();
        s.test_archives_gb = self
            .test_gb
            .trim()
            .parse()
            .unwrap_or(s.test_archives_gb)
            .clamp(1, TEST_GB_MAX);
        s.grabber_depth = self
            .folder_depth
            .trim()
            .parse()
            .unwrap_or(s.grabber_depth)
            .min(mdm_engine::folder::MAX_DEPTH);
        s.grabber_types = s.grabber_types.trim().to_owned();
        s
    }

    /// Import settings → Apply (#1891): `s` becomes the copy, its numbers in their boxes again
    /// (OK reads them from there), and the window closes as with OK.
    fn take_imported(&mut self, s: Settings) {
        self.s = s;
        strip_proxy_scheme(&mut self.s);
        tick_manual_protocols(&mut self.s);
        let s = &self.s;
        self.conns = s.max_connections.clamp(1, s.connection_limit()).to_string();
        self.retries = s.retry_failed.min(RETRIES_MAX).to_string();
        self.mb = s.limits_mb.to_string();
        self.min_kb = s.capture_min_kb.to_string();
        self.hours = s.limits_hours.to_string();
        self.port = s.remote_port.to_string();
        self.aria2_port = s.aria2_port.to_string();
        self.test_gb = s.test_archives_gb.to_string();
        self.folder_depth = s.grabber_depth.to_string();
        self.ua_auto = s.own_user_agent().is_none();
        self.cookie_browser = cookie_browser_chosen(s);
        self.imported = true;
    }

    /// With Export / Import settings open (`/show options:settings`), and an import of the
    /// file at `path` (`options:import:<path>`) or of the clipboard's text (`options:paste`)
    /// started in it: its review comes up as it would after a pick or a paste. Or the settings
    /// exported to the file at `path` (`options:export:<path>`), as after a pick.
    pub fn with_transfer(mut self, ctx: &egui::Context, what: &str, path: &str) -> Self {
        self.sub = Some(Sub::Transfer);
        match what {
            "import" if !path.is_empty() => {
                self.transfer.pending = Some(crate::settingsio::start_review(
                    ctx,
                    &self.resolved(),
                    None,
                    Some(path.into()),
                ));
            }
            "paste" => self.transfer.paste(),
            // options:export:<file>: Export to a file... with that file chosen.
            "export" if !path.is_empty() => {
                let s = self.resolved();
                self.transfer.export_to(std::path::Path::new(path), &s);
            }
            _ => {}
        }
        self
    }

    /// Export / Import settings with `text` (settings as Export writes them) being read, as an
    /// import of its file would be: a download list backup's settings, "Also import the
    /// settings" ticked in Import download list (#2723). Its review comes up when it is read.
    pub fn with_import_text(mut self, ctx: &egui::Context, text: String) -> Self {
        self.sub = Some(Sub::Transfer);
        self.transfer.pending = Some(crate::settingsio::start_review(
            ctx,
            &self.resolved(),
            Some(text),
            None,
        ));
        self
    }

    /// Export / Import settings (#1891): save them to a file or copy them as text, and bring
    /// them in from either, each import reviewed before it is applied.
    fn transfer_window(&mut self, ctx: &egui::Context) -> bool {
        let current = self.resolved();
        if let Some(review) = self.transfer.poll(ctx, &current) {
            let mut first = winui::RowList::default();
            // i18n: Import settings: what a screen reader calls the list of the changes to check first (programs, folders, connections)
            first.name = crate::i18n::t("Changes to check first");
            let mut list = winui::RowList::default();
            // i18n: Import settings: what a screen reader calls the list of changes
            list.name = crate::i18n::t("Changes");
            // A list's entries show under it.
            let open = vec![true; review.changes.len()];
            self.sub = Some(Sub::Review(Box::new((review, first, list, open))));
            return false;
        }
        let busy = self.transfer.busy();
        // Grown by the lines its texts take beyond two each (German wraps to three).
        let extra = crate::dialogs::grow_extra(ctx, "opt-settings-transfer");
        let out = window(
            ctx,
            "opt-settings-transfer",
            // i18n: window title: Options → Export / Import...: the settings saved to a file or copied as text, and brought back
            "Export / Import settings",
            [
                430.0,
                262.0 + extra + crate::app::phone::phone_buttons_extra(ctx, 1),
            ],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let beyond =
                    |lines: usize, planned: usize| lines.saturating_sub(planned) as f32 * 14.0;
                let mut grown = beyond(
                    winui::paragraph(
                        &p,
                        o.x + 14.0,
                        o.y + 22.0,
                        // i18n: Options → Export / Import settings: above Export to a file... and Copy as text
                        crate::i18n::t(
                            "Take these settings to another computer or phone: save them in a file, or copy them as text to paste in a message or a note.",
                        ),
                        LIGHT_TEXT(),
                        o.x + 416.0,
                        14.0,
                    ),
                    2,
                );
                let two_buttons = |first: &str, second: &str, y: f32, ui: &mut Ui| {
                    let row = winui::button_row_from_left(
                        &p,
                        &[(first, 14.0, 160.0), (second, 182.0, 160.0)],
                        8.0,
                        416.0,
                        260.0,
                    );
                    let a = winui::button_light(
                        ui,
                        r(o, row[0].0, y, row[0].1, 23.0),
                        first,
                        if busy {
                            ButtonKind::Disabled
                        } else {
                            ButtonKind::Normal
                        },
                        false,
                    )
                    .clicked();
                    let b = winui::button_light(
                        ui,
                        r(o, row[1].0, y, row[1].1, 23.0),
                        second,
                        if busy {
                            ButtonKind::Disabled
                        } else {
                            ButtonKind::Normal
                        },
                        false,
                    )
                    .clicked();
                    (a, b)
                };
                use crate::settingsio::{COPY_TEXT, EXPORT_FILE, IMPORT_FILE, PASTE_TEXT};
                let (export, copy) = two_buttons(EXPORT_FILE, COPY_TEXT, 54.0 + grown, ui);
                grown += beyond(
                    winui::paragraph(
                        &p,
                        o.x + 14.0,
                        o.y + 100.0 + grown,
                        // i18n: Options → Export / Import settings: above Import from a file... and Paste text
                        crate::i18n::t(
                            "Bring settings from another Mister Download Manager: choose its file, or copy its text there and paste it here. You see every change before it is made.",
                        ),
                        LIGHT_TEXT(),
                        o.x + 416.0,
                        14.0,
                    ),
                    2,
                );
                let (import, paste) = two_buttons(IMPORT_FILE, PASTE_TEXT, 132.0 + grown, ui);
                grown += beyond(
                    winui::paragraph(
                        &p,
                        o.x + 14.0,
                        o.y + 178.0 + grown,
                        crate::i18n::t(crate::settingsio::NEVER_INCLUDED),
                        LIGHT_DISABLED(),
                        o.x + 416.0,
                        14.0,
                    ),
                    2,
                );
                if export {
                    crate::settingsio::Transfer::pick_export(ui.ctx());
                }
                if copy {
                    self.transfer.copy(ui.ctx(), &current);
                }
                if import {
                    crate::settingsio::Transfer::pick_import(ui.ctx());
                }
                if paste {
                    self.transfer.paste();
                }
                // What the last one did, or that an import is being read.
                let said = if busy {
                    // i18n: Options → Export / Import settings: an import is being read
                    crate::i18n::t("Reading...").to_owned()
                } else {
                    self.transfer.said.clone()
                };
                let mut status = 0.0;
                if !said.is_empty() {
                    let ink = if self.transfer.failed && !busy {
                        winui::ERROR()
                    } else {
                        LIGHT_TEXT()
                    };
                    let lines = winui::paragraph(
                        &p,
                        o.x + 14.0,
                        o.y + 230.0 + grown,
                        &said,
                        ink,
                        o.x + 330.0,
                        13.0,
                    );
                    status = lines.saturating_sub(1) as f32 * 13.0;
                }
                crate::dialogs::grow_px(ui.ctx(), "opt-settings-transfer", grown + status);
                let close = winui::button_light(
                    ui,
                    r(o, 338.0, 228.0 + grown, 78.0, 21.0),
                    "Close",
                    ButtonKind::Default,
                    false,
                )
                .clicked();
                if close || winui::escape_pressed(ui) {
                    Outcome::<()>::Closed
                } else {
                    Outcome::Open
                }
            },
        );
        matches!(out, Outcome::Open)
    }

    /// Import settings' review (#1891): each setting the import changes, its value now and the
    /// new one, with what to know about it, and its check box (#2600): a list's entries each
    /// with their own, a group's heading ticking its changes, Select all and Select none all of
    /// them. Apply makes those ticked (and closes Options as OK does), Cancel none.
    fn review_window(
        &mut self,
        ctx: &egui::Context,
        review: &mut crate::settingsio::Review,
        first: &mut winui::RowList,
        list: &mut winui::RowList,
        open: &mut Vec<bool>,
    ) -> Outcome<()> {
        use crate::settingsio::{FIRST_GROUP, OTHER_GROUP, Risk, Tick};
        let [top, rest] = review.groups();
        let applied = review.applied();
        // A setting that runs a program waits for its person's tick: said above the list.
        let runs = review
            .changes
            .iter()
            .any(|c| c.risk == Some(Risk::Runs) && c.applies());
        open.resize(review.changes.len(), true);
        window(
            ctx,
            "opt-settings-review",
            // i18n: window title: the settings an import would change, shown before they are applied
            "Import settings",
            [
                620.0,
                400.0 + crate::app::phone::phone_buttons_extra(ctx, 1),
            ],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let head = crate::i18n::tn(
                    applied as u64,
                    // i18n: Import settings: above the list of changes; {n} is how many settings Apply changes
                    "This import changes {n} setting. Check it, then choose Apply.",
                    "This import changes {n} settings. Check them, then choose Apply.",
                );
                let mut lines = winui::paragraph(
                    &p,
                    o.x + 14.0,
                    o.y + 22.0,
                    &head,
                    LIGHT_TEXT(),
                    o.x + 606.0,
                    14.0,
                );
                if runs {
                    lines += winui::paragraph(
                        &p,
                        o.x + 14.0,
                        o.y + 22.0 + 14.0 * lines as f32,
                        // i18n: Import settings: why the settings that run a program (the 7-Zip program, yt-dlp's own config) are not ticked when the review opens
                        crate::i18n::t(
                            "A setting that runs a program is not ticked: tick it only if you trust where the file comes from.",
                        ),
                        LIGHT_TEXT(),
                        o.x + 606.0,
                        14.0,
                    );
                }
                if review.newer {
                    lines += winui::paragraph(
                        &p,
                        o.x + 14.0,
                        o.y + 22.0 + 14.0 * lines as f32,
                        // i18n: Import settings: the settings were exported by a newer version of MDM
                        crate::i18n::t(
                            "They come from a newer Mister Download Manager: what this version doesn't know is kept for when it is updated.",
                        ),
                        LIGHT_TEXT(),
                        o.x + 606.0,
                        14.0,
                    );
                }
                let cols: &[(&str, f32)] = &[
                    // i18n: column title: Import settings: the setting's name
                    (crate::i18n::mark("Setting"), 190.0),
                    // i18n: column title: Import settings: the setting's value now
                    (crate::i18n::mark("Now"), 310.0),
                    // i18n: column title: Import settings: the value the import gives it
                    (crate::i18n::mark("New"), 430.0),
                    // i18n: column title: Import settings: what to know about a change (a folder not found here)
                    (crate::i18n::mark("Note"), 606.0),
                ];
                // A group's heading: its check box ticks all its changes, or none (partly
                // ticked, it shows so).
                let heading = |ui: &mut Ui,
                               review: &mut crate::settingsio::Review,
                               group: std::ops::Range<usize>,
                               caption: &str,
                               y: f32| {
                    let glyph = o + vec2(14.0, y);
                    let tick = review.tick(group.clone());
                    let mut on = tick == Tick::On;
                    if winui::checkbox_light_until(
                        ui,
                        glyph,
                        &mut on,
                        caption,
                        true,
                        Some(o.x + 606.0),
                    )
                    .clicked()
                    {
                        review.set(group, on);
                    }
                    if tick == Tick::Part {
                        winui::row_check_mixed(ui.painter(), glyph);
                    }
                };
                // The lists under the lines above them, to the buttons: the changes that decide
                // what runs, where files go and whom MDM connects to first, under their heading,
                // then the others under theirs.
                let bottom = 350.0;
                let mut y = 22.0 + 14.0 * lines.max(1) as f32;
                // A group's rows: each change, and a list's entries while it is open.
                let shown = |review: &crate::settingsio::Review,
                             open: &[bool],
                             group: &std::ops::Range<usize>| {
                    group
                        .clone()
                        .map(|c| {
                            1 + if open[c] {
                                review.changes[c].items.len()
                            } else {
                                0
                            }
                        })
                        .sum::<usize>()
                };
                if !top.is_empty() {
                    heading(ui, review, top.clone(), FIRST_GROUP, y);
                    y += 16.0;
                    // All its rows when both lists fit; else room for the other list's heading
                    // and three of its rows, when it has any.
                    // The header, the frame and its rows (the row list keeps a margin).
                    let need = 31.0 + 17.0 * shown(review, open, &top) as f32;
                    let rest_rows = shown(review, open, &rest);
                    let room = if rest.is_empty() {
                        0.0
                    } else if need + 24.0 + 27.0 + 17.0 * rest_rows as f32 <= bottom - y {
                        24.0 + 27.0 + 17.0 * rest_rows as f32
                    } else {
                        24.0 + 27.0 + 17.0 * rest_rows.min(3) as f32
                    };
                    let h = need.min(bottom - y - room);
                    review_list(
                        ui,
                        o,
                        r(o, 14.0, y, 592.0, h),
                        cols,
                        review,
                        top.clone(),
                        open,
                        first,
                        "opt-settings-review-first",
                    );
                    y += h;
                    if !rest.is_empty() {
                        heading(ui, review, rest.clone(), OTHER_GROUP, y + 8.0);
                        y += 24.0;
                    }
                }
                if !rest.is_empty() {
                    review_list(
                        ui,
                        o,
                        r(o, 14.0, y, 592.0, bottom - y),
                        cols,
                        review,
                        rest.clone(),
                        open,
                        list,
                        "opt-settings-review-list",
                    );
                }
                // Select all, Select none at the start of the buttons' row; Apply, which says
                // how many of the changes it makes, and Cancel at its end.
                let ticked = review.ticked();
                let apply_label = crate::i18n::fmt(
                    // i18n: button: Import settings: makes the changes ticked; {n} is how many are ticked, {total} how many the import has
                    crate::i18n::t("Apply {n} of {total}"),
                    &[
                        ("n", &crate::i18n::integer(ticked as u64)),
                        ("total", &crate::i18n::integer(applied as u64)),
                    ],
                );
                let [all_at, none_at] = winui::button_row_from_left(
                    &p,
                    &[("Select all", 14.0, 90.0), ("Select none", 112.0, 90.0)],
                    8.0,
                    300.0,
                    150.0,
                )[..] else {
                    unreachable!("two buttons")
                };
                let from = none_at.0 + none_at.1 + 16.0;
                let [apply_at, cancel_at] = winui::button_row(
                    &p,
                    &[
                        (apply_label.as_str(), 420.0, 102.0),
                        ("Cancel", 528.0, 78.0),
                    ],
                    8.0,
                    from,
                    200.0,
                )[..] else {
                    unreachable!("two buttons")
                };
                let everything = 0..review.changes.len();
                let all = winui::button_light(
                    ui,
                    r(o, all_at.0, 362.0, all_at.1, 23.0),
                    "Select all",
                    if review.tick(everything.clone()) == Tick::On {
                        ButtonKind::Disabled
                    } else {
                        ButtonKind::Normal
                    },
                    false,
                )
                .clicked();
                let none = winui::button_light(
                    ui,
                    r(o, none_at.0, 362.0, none_at.1, 23.0),
                    "Select none",
                    if ticked == 0 {
                        ButtonKind::Disabled
                    } else {
                        ButtonKind::Normal
                    },
                    false,
                )
                .clicked();
                if all || none {
                    review.set(everything, all);
                }
                let ticked = review.ticked();
                let apply = winui::button_light(
                    ui,
                    r(o, apply_at.0, 362.0, apply_at.1, 23.0),
                    &apply_label,
                    if ticked > 0 {
                        ButtonKind::Default
                    } else {
                        ButtonKind::Disabled
                    },
                    false,
                )
                .clicked();
                let cancel = winui::button_light(
                    ui,
                    r(o, cancel_at.0, 362.0, cancel_at.1, 23.0),
                    "Cancel",
                    ButtonKind::Normal,
                    false,
                )
                .clicked();
                if apply && ticked > 0 {
                    Outcome::Done(())
                } else if cancel || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        )
    }

    // ---- pages --------------------------------------------------------------------------

    fn general(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        header(
            ui,
            o,
            Icon::PageGeneral,
            "Browser/System Integration",
            false,
            260.0,
            63.0,
            405.0,
        );
        // A phone (phone.rs): only what means something there. No start with the system, no
        // browser add-on to integrate with or keys for it, no notification-area icon, no global
        // shortcut (Android has none of them for an app).
        if crate::app::phone::active(ui.ctx()) {
            let s = &mut self.s;
            for (y, v, label) in [
                (
                    94.0,
                    &mut s.clipboard_autostart,
                    "Offer to download links copied to the clipboard",
                ),
                (
                    122.0,
                    &mut s.confirm_delete,
                    "Confirm before deleting downloads",
                ),
            ] {
                winui::checkbox_light(ui, o + vec2(30.0, y), v, label, true);
            }
            return;
        }
        let portable = mdm_ipc::portable_dir().is_some();
        let was_on = self.s.stats_record;
        let s = &mut self.s;
        if portable {
            s.launch_on_startup = false;
        }
        let wanted = s.tray_icon;
        #[cfg(target_os = "macos")]
        let can_hide_dock = s.close_to_tray && wanted;
        let checks = [
            (
                &mut s.launch_on_startup,
                crate::i18n::mark("Launch Mister Download Manager on startup"),
            ),
            (
                &mut s.clipboard_autostart,
                crate::i18n::mark("Offer to download links copied to the clipboard"),
            ),
            (
                &mut s.mv2_extensions,
                crate::i18n::mark("Extend the availability of Manifest 2 Chrome extensions"),
            ),
            (
                &mut s.advanced_integration,
                crate::i18n::mark("Use advanced browser integration"),
            ),
            // MDM's: turns back on the delete confirmation that "Don't show this dialog again"
            // turned off. The browsers' group below starts a row lower for it.
            (
                &mut s.confirm_delete,
                crate::i18n::mark("Confirm before deleting downloads"),
            ),
            // MDM's (#2661): a finished file deleted with its download goes for good instead of
            // to the system's bin. Under the confirmation, which says where the files go; every
            // row after it, and the rest of the page, a row lower.
            (
                &mut s.delete_for_good,
                if cfg!(windows) {
                    // i18n: checkbox, Options → General (Windows): a finished file deleted with its download is deleted for good, not moved to the Recycle Bin (unticked: it goes to the Recycle Bin where its drive has one)
                    crate::i18n::mark("Delete files for good, without the Recycle Bin")
                } else {
                    // i18n: checkbox, Options → General (macOS, Linux): a finished file deleted with its download is deleted for good, not moved to the Trash (unticked: it goes to the Trash where its drive has one)
                    crate::i18n::mark("Delete files for good, without the Trash")
                },
            ),
            // MDM's: a private window's downloads saved in the list like any other (off: memory
            // only, gone when MDM closes). The rows below, and the browsers' group, a row lower,
            // its list a row shorter again (it scrolls).
            (
                &mut s.keep_private_downloads,
                // i18n: checkbox: downloads started from a browser's private (incognito) window are saved in MDM's download list like any other, so they are still there after MDM restarts
                crate::i18n::mark("Keep private-window downloads in the list"),
            ),
            // MDM's (#2434): the statistics record (stats.rs) kept, or not: beside the private
            // window's, the other setting about what MDM keeps of past downloads. Turning it
            // off asks whether to delete what is kept (`stats_ask`). The rows 15 apart since
            // (were 16; 14 on macOS, were 15) and on macOS from y 90, to end where they did.
            (
                &mut s.stats_record,
                // i18n: checkbox, Options → General: MDM keeps its statistics record (one line for each download that finishes, fails or is removed before finishing, read by Downloads → Statistics...); unticked, nothing is recorded
                crate::i18n::mark("Keep download statistics"),
            ),
            // MDM's (#63): Minimize hides the main window and progress windows in the tray too.
            // The browsers' group starts a row lower again, its list a row shorter (it scrolls).
            (
                &mut s.minimize_to_tray,
                // i18n: checkbox: the Minimize button hides MDM's windows to the notification area (system tray) instead of the taskbar
                crate::i18n::mark("Minimize to the notification area"),
            ),
            // MDM's: the × hides the window in the notification area, or quits.
            (
                &mut s.close_to_tray,
                // i18n: checkbox: closing keeps MDM running, in the notification area when available or else the taskbar, instead of quitting
                crate::i18n::mark("Keep running when closing the window"),
            ),
            // MDM's (#2741): no icon at all. Minimize and the icon's click, above and below, are
            // greyed with it off.
            (
                &mut s.tray_icon,
                // i18n: checkbox, Options → General: MDM has its icon in the notification area (system tray; the menu bar on macOS); unticked, MDM shows no icon there and goes on running without it
                crate::i18n::mark("Show the icon in the notification area"),
            ),
            // MDM's (#1365): a click on the tray icon shows the downloads panel (traypanel.rs);
            // unticked, it shows or hides the window as before.
            (
                &mut s.tray_panel,
                // i18n: checkbox: a click on MDM's icon in the notification area (system tray) shows a small panel over it with the downloads now running, their progress, Pause and Cancel; unticked, the click shows or hides the main window
                crate::i18n::mark("Show downloads when the notification area icon is clicked"),
            ),
            #[cfg(target_os = "macos")]
            (
                &mut s.hide_dock_on_close,
                // i18n: General checkbox on macOS: closing the main window also hides its Dock icon; downloads continue in the menu bar
                crate::i18n::mark("Hide the Dock icon when closing the main window"),
            ),
        ];
        // Greyed where no tray shows MDM's icon (some Linux desktops): nothing could bring the
        // window back from there.
        let tray = crate::tray::available();
        // The icon's own box is never greyed: with no icon wanted, closing keeps MDM running on
        // those desktops too.
        //
        // One row each, GENERAL_STEP apart from GENERAL_TOP: the last is Send crash reports
        // automatically (#2707), whose answer has a file of its own.
        let row_step = GENERAL_STEP;
        let rows = checks.len();
        for (i, (v, label)) in checks.into_iter().enumerate() {
            let y = GENERAL_TOP + row_step * i as f32;
            // Portable: nothing is written to the registry, so no start with Windows. Manifest 2
            // extensions: an IDM-era Chrome policy with no meaning for MDM's extension (MV3):
            // shown as IDM has it, greyed (D-021).
            let enabled = match i {
                0 => !portable,
                2 => false,
                // Keep running when closing the window: with no icon wanted, it runs without.
                9 => tray || !wanted,
                // Minimize to the notification area, and what a click on the icon does.
                8 | 11 => tray && wanted,
                #[cfg(target_os = "macos")]
                12 => tray && can_hide_dock,
                _ => true,
            };
            let check = winui::checkbox_light(ui, o + vec2(30.0, y), v, label, enabled);
            // Where a start with the session leaves the window (#226).
            if i == 0 && enabled && check.hovered() {
                check.on_hover_text(if !wanted {
                    // i18n: tooltip of "Launch Mister Download Manager on startup" while "Show the icon in the notification area" is unticked: started with the computer, MDM's window stays hidden and there is no icon
                    crate::i18n::t(
                        "Started with the computer, its window stays hidden. Start MDM again to show it",
                    )
                } else if crate::can_start_in_tray() {
                    // i18n: tooltip of "Launch Mister Download Manager on startup": started with the computer, MDM's window stays hidden, its icon in the notification area (system tray)
                    crate::i18n::t("Started with the computer, it waits in the notification area")
                } else {
                    // i18n: the same tooltip where no notification area (system tray) shows MDM's icon (some Linux desktops): its window starts minimized instead
                    crate::i18n::t(
                        "Started with the computer, it starts minimized: no notification area shows its icon here",
                    )
                });
            } else if i == 5 && check.hovered() {
                check.on_hover_text(if cfg!(windows) {
                    // i18n: tooltip of "Delete files for good, without the Recycle Bin" (Windows)
                    crate::i18n::t(
                        "Checked, a finished file deleted with its download is deleted for good and can't be restored; unchecked, it goes to the Recycle Bin where its drive has one. The question before deleting says which",
                    )
                } else {
                    // i18n: tooltip of "Delete files for good, without the Trash" (macOS, Linux)
                    crate::i18n::t(
                        "Checked, a finished file deleted with its download is deleted for good and can't be restored; unchecked, it goes to the Trash where its drive has one. The question before deleting says which",
                    )
                });
            } else if i == 6 && check.hovered() {
                // i18n: tooltip of "Keep private-window downloads in the list": checked, downloads from a browser's private (incognito) window are saved in the list and survive MDM closing or restarting; unchecked, they are kept in memory only and are gone when MDM closes. Their cookies are never saved.
                check.on_hover_text(crate::i18n::t(
                    "Checked, downloads from a browser's private window are saved in the list and are still there when MDM restarts; unchecked, they are kept in memory only and are gone when MDM closes. Their cookies are never saved",
                ));
            } else if i == 7 && check.hovered() {
                // i18n: tooltip of "Keep download statistics": what the statistics record keeps and what happens when it is unticked
                check.on_hover_text(crate::i18n::t(
                    "Checked, each download that finishes, fails or is removed before finishing is counted in Downloads → Statistics: its size, time, site name and outcome, kept on this computer only. Unchecked, nothing is counted",
                ));
            } else if i == 10 && check.hovered() {
                // i18n: tooltip of "Show the icon in the notification area", unticked: MDM runs with no icon; how its window comes back
                check.on_hover_text(crate::i18n::t(
                    "Unchecked, MDM runs without an icon: start MDM again to bring back a closed window",
                ));
            } else if i == 11 && check.hovered() {
                // i18n: tooltip of "Show downloads when the notification area icon is clicked": what the click on MDM's tray icon does when it is ticked and when not
                check.on_hover_text(crate::i18n::t(
                    "Checked, a click on MDM's icon shows what is downloading, with Pause and Cancel, and a double click opens the window; unchecked, a click shows or hides the window",
                ));
            } else if i == 9 && check.hovered() {
                // i18n: tooltip of the close-setting: checked keeps MDM running when the window closes, in the notification area when available or else the taskbar; downloads continue; unchecked closing quits
                check.on_hover_text(crate::i18n::t(
                    "Checked, closing the window keeps MDM running: it hides in the notification area when available, or minimizes to the taskbar otherwise, and downloads continue; unchecked, closing quits MDM",
                ));
            }
        }
        // Unticked: whether the statistics kept so far go too (they do on OK, if so).
        if was_on && !s.stats_record {
            self.stats_ask = Some(crate::dialogs::Confirm::new(
                // i18n: the title of the question that comes when "Keep download statistics" is unticked in Options → General
                crate::i18n::mark("Download statistics"),
                // i18n: the question when "Keep download statistics" is unticked: Yes deletes the statistics record now kept (when OK closes Options), No keeps it
                crate::i18n::t(
                    "New downloads won't be counted any more. Delete the statistics kept so far as well? Yes deletes them when you press OK; No keeps them.",
                )
                .to_owned(),
            ));
        } else if s.stats_record {
            self.delete_stats = false;
        }
        // MDM's (#2707): the answer to the crash report window's "Send crash reports
        // automatically?", changed here; the last report filed, to follow on GitHub.
        let y = GENERAL_TOP + row_step * rows as f32;
        let last = crate::crashsend::last_issue()
            .filter(|_| self.crash_read)
            .map(|n| {
                crate::i18n::fmt(
                    // i18n: Options → General, after "Send crash reports automatically": a link to the GitHub issue the last automatic crash report was filed as; {number} is the issue's number
                    crate::i18n::t("Last report: #{number}"),
                    &[("number", &n.to_string())],
                )
            });
        let link_x = last.as_ref().map(|l| 392.0 - winui::text_width(&p, l));
        let crash = winui::checkbox_light_until(
            ui,
            o + vec2(30.0, y),
            &mut self.crash_send,
            // i18n: checkbox: MDM sends its crash, freeze and internal error reports to its developers by itself (the user agreed); unticked, the crash report window offers to send each one from the browser
            crate::i18n::mark("Send crash reports automatically"),
            self.crash_read,
            link_x.map(|x| x - 8.0),
        );
        if crash.hovered() {
            // i18n: tooltip of "Send crash reports automatically": what is sent and what isn't, and what happens when unticked
            crash.on_hover_text(crate::i18n::t(
                "Checked, a crash, freeze or internal error is reported to MDM's developers by itself: where in MDM's code it happened, and which MDM and system it ran on. Nothing personal. Unchecked, the crash report window offers to send each report from your browser",
            ));
        }
        if let (Some(label), Some(x), Some(n)) = (&last, link_x, crate::crashsend::last_issue())
            && winui::link(ui, &p, o.x + x, o.y + y + 10.0, label, "crash-last-issue")
        {
            crate::launch::open(mdm_crash::auto::issue_url(n));
        }
        // The rest of the page a row lower, for "Delete files for good" (#2661).
        let o = o + vec2(0.0, GENERAL_REST);
        // MDM's (#558): global keyboard shortcut (2-key or 3-key combination) to show or hide
        // the main window (Windows and macOS).
        let hk_supported = cfg!(any(windows, target_os = "macos"));
        let hk_taken = hk_supported
            && self.hotkey_taken
            && !self.recording_hotkey
            && !s.show_hide_hotkey.is_empty();
        let (clear_x, clear_w) =
            winui::buttons_to_right(&p, 392.0, 0.0, &[("Clear", 56.0)], 110.0)[0];
        let box_w = 126.0;
        let box_x = clear_x - 6.0 - box_w;
        // i18n: Options → General: label for the global keyboard shortcut that shows or hides MDM's main window (#558)
        let base_hk_label = crate::i18n::t("Shortcut to show or hide window:");
        // i18n: Options → General: shown when the chosen global shortcut is already registered by another program (#558)
        let taken_msg = crate::i18n::t("This shortcut is already in use");
        let (hk_label, lbl_ink) = if hk_taken {
            (taken_msg, winui::ERROR())
        } else if hk_supported {
            (base_hk_label, LIGHT_TEXT())
        } else {
            (base_hk_label, LIGHT_DISABLED())
        };
        let (lbl_rc, lbl_cut) = winui::text_fit(
            &p,
            o.x + 30.0,
            o.y + 271.0,
            hk_label,
            lbl_ink,
            o.x + box_x - 6.0,
        );
        if lbl_cut {
            winui::full_on_hover(ui, lbl_rc, ("general-hotkey", 271), hk_label);
        }
        let box_rc = r(o, box_x, 257.0, box_w, 21.0);
        let box_resp = ui.interact(
            box_rc,
            egui::Id::unique("hotkey-recorder"),
            if hk_supported {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        box_resp.ctx.accesskit_node_builder(box_resp.id, |node| {
            node.set_role(egui::accesskit::Role::Button);
            node.set_label(base_hk_label.trim_end_matches(':').trim().to_owned());
            if !hk_supported {
                node.set_disabled();
            }
        });
        let box_resp = if hk_taken && box_resp.hovered() {
            box_resp.on_hover_text(taken_msg)
        } else {
            box_resp
        };
        if hk_supported && box_resp.clicked() {
            self.recording_hotkey = !self.recording_hotkey;
        }
        if hk_supported && self.recording_hotkey {
            match ui.input(crate::hotkey::capture_from_egui) {
                crate::hotkey::CaptureEvent::Recorded(sc) => {
                    s.show_hide_hotkey = sc.canonical();
                    self.recording_hotkey = false;
                    winui::take_key(ui, egui::Key::Escape);
                    winui::take_key(ui, egui::Key::Enter);
                }
                crate::hotkey::CaptureEvent::Clear => {
                    s.show_hide_hotkey.clear();
                    self.recording_hotkey = false;
                    winui::take_key(ui, egui::Key::Escape);
                }
                crate::hotkey::CaptureEvent::Cancel => {
                    self.recording_hotkey = false;
                    winui::take_key(ui, egui::Key::Escape);
                }
                crate::hotkey::CaptureEvent::None => {
                    if ui.input(|i| i.pointer.any_pressed()) && !box_resp.hovered() {
                        self.recording_hotkey = false;
                    }
                }
            }
        }
        p.rect_filled(
            box_rc,
            0.0,
            if hk_supported {
                winui::FIELD()
            } else {
                LIGHT_BG()
            },
        );
        let border = if self.recording_hotkey {
            winui::SELECTION()
        } else if hk_taken {
            winui::ERROR()
        } else {
            winui::FIELD_EDGE()
        };
        p.rect_stroke(
            box_rc,
            0.0,
            egui::Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
        let (hk_text, hk_ink) = if !hk_supported {
            (
                // i18n: Options → General → Shortcut to show or hide window: shown in the disabled shortcut box on Linux (#558)
                crate::i18n::t("Windows and macOS").to_owned(),
                LIGHT_DISABLED(),
            )
        } else if self.recording_hotkey {
            match ui.input(|i| crate::hotkey::pending_modifiers_preview(i.modifiers)) {
                Some(mods) => (crate::i18n::ltr(&mods), LIGHT_TEXT()),
                // i18n: Options → General: shown inside the shortcut recorder box while waiting for the user to press a 2-key or 3-key shortcut (#558)
                None => (crate::i18n::t("Press keys...").to_owned(), winui::MUTED()),
            }
        } else if s.show_hide_hotkey.is_empty() {
            (crate::i18n::t("None").to_owned(), winui::MUTED())
        } else {
            let shown = crate::hotkey::Shortcut::parse(&s.show_hide_hotkey).map_or_else(
                || s.show_hide_hotkey.clone(),
                crate::hotkey::Shortcut::display,
            );
            let ink = if hk_taken {
                winui::ERROR()
            } else {
                LIGHT_TEXT()
            };
            (crate::i18n::ltr(&shown), ink)
        };
        winui::fit(
            ui,
            &p,
            o.x + box_x + 6.0,
            o.y + 271.0,
            &hk_text,
            hk_ink,
            o.x + box_x + box_w - 6.0,
            "hotkey-value",
        );
        let clear_kind =
            if hk_supported && (!s.show_hide_hotkey.is_empty() || self.recording_hotkey) {
                ButtonKind::Normal
            } else {
                ButtonKind::Disabled
            };
        if winui::button_light(
            ui,
            r(o, clear_x, 257.0, clear_w, 21.0),
            "Clear",
            clear_kind,
            false,
        )
        .clicked()
        {
            s.show_hide_hotkey.clear();
            self.recording_hotkey = false;
        }
        group(
            ui,
            o,
            16.0,
            284.0,
            392.0,
            119.0,
            "Capture downloads from the following browsers:",
        );
        // Check list: one row per browser in the shared row list (Space ticks the selected
        // one; the box and its name tick it too).
        let browsers = &mut s.browsers;
        // Named by its group's caption, which says what the list is (#102).
        self.browser_rows.name = crate::i18n::t("Capture downloads from the following browsers:");
        let ev = winui::row_list(
            ui,
            "browsers",
            r(o, 30.0, 294.0, 362.0, 37.0),
            browsers.len(),
            17.0,
            &mut self.browser_rows,
            |ui, clip, i, row, look| {
                let (name, on) = &mut browsers[i];
                look.name = name.clone();
                winui::row_check(
                    ui,
                    clip,
                    pos2(row.left() + 5.0, row.top() + 2.0),
                    on,
                    name,
                    ("browser", i),
                );
                // Its logo between the box and the name (a globe in the row's ink for a name
                // MDM has no logo for), then its name in the row's ink (white on the selection).
                winui::browser_icon(
                    ui,
                    clip,
                    name,
                    None,
                    Rect::from_min_size(
                        pos2(row.left() + 22.0, row.top() + 0.5),
                        egui::vec2(16.0, 16.0),
                    ),
                    look.ink,
                );
                text(clip, row.left() + 42.0, row.top() + 12.0, name, look.ink);
            },
        );
        if let Some(i) = ev.space {
            browsers[i].1 = !browsers[i].1;
        }
        if ev.focused {
            self.browser_rows
                .type_to(ui, "browsers", browsers.len(), |i| browsers[i].0.clone());
        }
        // Adding browsers and the browser menu editor are the extension's settings (M8): shown as
        // IDM has them, not yet available.
        let off = |ui: &mut Ui, rc: Rect, label: &str| {
            winui::button_light(ui, rc, label, ButtonKind::Disabled, false)
        };
        // Both as wide as their labels in this language (#192), within the group box.
        let [test_at, add_at] = winui::button_row(
            &p,
            &[
                ("Test browser integration...", 30.0, 180.0),
                ("Add browser...", 286.0, 106.0),
            ],
            8.0,
            30.0,
            260.0,
        )[..] else {
            unreachable!("two buttons")
        };
        off(
            ui,
            r(o, add_at.0, 337.0, add_at.1, 21.0),
            crate::i18n::mark("Add browser..."),
        );
        // MDM's: what stands between a browser and MDM, checked in order.
        if winui::button_light(
            ui,
            r(o, test_at.0, 337.0, test_at.1, 21.0),
            "Test browser integration...",
            ButtonKind::Normal,
            false,
        )
        .clicked()
        {
            self.sub = Some(Sub::Test(crate::extension::Tester::new(
                self.s.advanced_integration,
            )));
        }
        winui::etched_h(&p, o.x + 34.0, o.y + 365.0, 357.0);
        // The buttons at the right as wide as their labels in this language (#192), their
        // captions ending 6 px before them.
        let fit_right =
            |label: &str| winui::buttons_to_right(&p, 392.0, 0.0, &[(label, 73.0)], 160.0)[0];
        let keys_at = fit_right("Keys...");
        let label = crate::i18n::t("Customize keys to prevent or force downloading with MDM");
        // Inside the browsers' group box: it starts no further out than the group's frame.
        let (rect, cut) = winui::text_right_within(
            &p,
            o.x + keys_at.0 - 6.0,
            o.y + 388.0,
            label,
            LIGHT_TEXT(),
            o.x + 22.0,
        );
        if cut {
            winui::full_on_hover(ui, rect, ("general-right", 379), label);
        }
        if winui::button_light(
            ui,
            r(o, keys_at.0, 374.0, keys_at.1, 21.0),
            "Keys...",
            ButtonKind::Normal,
            false,
        )
        .clicked()
        {
            self.sub = Some(Sub::Keys(
                self.s.capture_opened,
                self.s.capture_bypass_key.clone(),
            ));
        }
        // The last two rows only 7 px lower, not a whole row: the gap under Keys gives the rest,
        // so the panels row keeps its space above OK (#2661).
        let o = o - vec2(0.0, 8.0);
        // Its button as the panels' below it: as wide as its label, the caption ending 6 px before
        // it (a fixed 103 px button at 289 ran 24 px over the end of the caption).
        let menu_at = fit_right("Edit...");
        let label = crate::i18n::t("Customize MDM menu items in context menu of browsers");
        let (rect, cut) = winui::text_right(
            &p,
            o.x + menu_at.0 - 6.0,
            o.y + 428.0,
            label,
            LIGHT_DISABLED(),
        );
        if cut {
            winui::full_on_hover(ui, rect, ("general-right", 419), label);
        }
        // i18n: verb: edit the item
        let menu_edit = off(ui, r(o, menu_at.0, 415.0, menu_at.1, 21.0), "Edit...");
        winui::name(&menu_edit, label);
        // The download button over videos in the browsers (our own panel, Sub::Panels).
        let label = crate::i18n::t("Customize MDM Download panels in browsers");
        let panels_at = fit_right("Edit...");
        let (rect, cut) = winui::text_right(
            &p,
            o.x + panels_at.0 - 6.0,
            o.y + 457.0,
            label,
            LIGHT_TEXT(),
        );
        if cut {
            winui::full_on_hover(ui, rect, ("general-right", 452), label);
        }
        let panels_edit = winui::button_light(
            ui,
            r(o, panels_at.0, 443.0, panels_at.1, 21.0),
            // i18n: verb: edit the item
            "Edit...",
            ButtonKind::Normal,
            false,
        );
        winui::name(&panels_edit, label);
        if panels_edit.clicked() {
            self.sub = Some(Sub::Panels(
                self.s.video_panel,
                PanelSize::of(&self.s),
                mdm_ipc::capture::clean_video_panel_scale(self.s.video_panel_scale),
                self.s.video_panel_sites.clone(),
                String::new(),
            ));
        }
    }

    fn file_types(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        header(
            ui,
            o,
            Icon::PageFileTypes,
            "Downloaded file types",
            true,
            254.0,
            63.0,
            405.0,
        );
        text(
            &p,
            o.x + 21.0,
            o.y + 103.0,
            crate::i18n::t("Automatically start downloading the following file types:"),
            LIGHT_TEXT(),
        );
        multiline(
            ui,
            r(o, 22.0, 110.0, 380.0, 59.0),
            &mut self.s.auto_types,
            "auto-types",
            true,
        );
        // Default as wide as its label in this language (#192), growing to the left.
        let default_at = winui::buttons_to_right(&p, 389.0, 0.0, &[("Default", 73.0)], 200.0)[0];
        if winui::button_light(
            ui,
            r(o, default_at.0, 175.0, default_at.1, 21.0),
            // i18n: button: put back the default list
            "Default",
            ButtonKind::Normal,
            false,
        )
        .clicked()
        {
            self.s.auto_types = settings::DEFAULT_AUTO_TYPES.into();
        }
        text(
            &p,
            o.x + 21.0,
            o.y + 222.0,
            crate::i18n::t("Don't start downloading automatically from the following sites:"),
            LIGHT_TEXT(),
        );
        multiline(
            ui,
            r(o, 22.0, 229.0, 380.0, 49.0),
            &mut self.s.excluded_sites,
            "excluded-sites",
            true,
        );
        let spaces = text(
            &p,
            o.x + 21.0,
            o.y + 297.0,
            crate::i18n::t("(separate names by spaces)"),
            LIGHT_TEXT(),
        );
        // Short of the note before it.
        let default_at = winui::button_row(
            &p,
            &[("Default", 316.0, 73.0)],
            0.0,
            winui::rect(spaces).right() - o.x + 8.0,
            200.0,
        )[0];
        if winui::button_light(
            ui,
            r(o, default_at.0, 284.0, default_at.1, 21.0),
            // i18n: button: put back the default list
            "Default",
            ButtonKind::Normal,
            false,
        )
        .clicked()
        {
            self.s.excluded_sites = settings::DEFAULT_EXCLUDED_SITES.into();
        }
        text(
            &p,
            o.x + 21.0,
            o.y + 327.0,
            crate::i18n::t("Don't start downloading automatically from the following addresses:"),
            LIGHT_TEXT(),
        );
        let (list_x, list_w) =
            winui::button_row_from_left(&p, &[("Edit list ...", 22.0, 135.0)], 0.0, 389.0, 260.0)
                [0];
        if winui::button_light(
            ui,
            r(o, list_x, 334.0, list_w, 21.0),
            "Edit list ...",
            ButtonKind::Normal,
            false,
        )
        .clicked()
        {
            self.sub = Some(Sub::Addresses(self.s.excluded_addresses.join("\n")));
        }
        // MDM's: a receipt or an icon isn't worth a download window.
        let label = crate::i18n::t("Don't take files smaller than (KB, 0 = any size):");
        // Before its box: a longer translation is cut with "..." and shown whole on hover.
        let (rect, cut) = winui::label_into(
            &p,
            o.x + 21.0,
            o.y + 383.0,
            label,
            LIGHT_TEXT(),
            o.x + 316.0,
            o.x + 21.0,
        );
        if cut {
            winui::full_on_hover(ui, rect, ("types-min", 383), label);
        }
        winui::number_field(
            ui,
            r(o, 316.0, 370.0, 73.0, 21.0),
            &mut self.min_kb,
            0,
            10_000_000,
            true,
            LIGHT_PAGE(),
        );
    }

    fn save_to(&mut self, ui: &mut Ui, o: Pos2, downloads: &std::path::Path) {
        let p = ui.painter().clone();
        header(
            ui,
            o,
            Icon::PageSaveTo,
            "Categories, file types, folders",
            true,
            201.0,
            58.0,
            398.0,
        );
        // Taller by the row of "Save every download in General's folder" (#1973).
        group(ui, o, 21.0, 94.0, 380.0, 224.0, "Save To...");
        // i18n: noun: label before the list of categories
        text(
            &p,
            o.x + 30.0,
            o.y + 127.0,
            crate::i18n::t("Category"),
            LIGHT_TEXT(),
        );
        // IDM's, Torrents and the user's (the registry follows this dialog's edits).
        let cats = Category::all();
        self.category = self.category.min(cats.len() - 1);
        let names: Vec<String> = cats.iter().map(|c| c.label().into_owned()).collect();
        let labels: Vec<&str> = names.iter().map(String::as_str).collect();
        // Each with its icon, the Categories tree's (#2008).
        let icons: Vec<winui::ItemIcon> = cats
            .iter()
            .map(|c| winui::ItemIcon::Shell(c.icon()))
            .collect();
        if let Some(i) = winui::combo_light_icons(
            ui,
            r(o, 30.0, 136.0, 212.0, 21.0),
            &labels,
            &icons,
            self.category,
            true,
            "opt-category",
        ) {
            // Keep the folder typed for the category being left.
            self.commit_cat_dir(downloads);
            self.category = i;
            self.cat_dir = display_dir(&self.s.category_dir(cats[i], downloads));
        }
        // New / Edit... (D-021): a category of the user's; a built-in one's folder. One width for
        // both, as wide as the longer label in this language (#192), into the room after the
        // list (it ends at 242).
        let (col_x, col_w) = winui::buttons_to_right(
            &p,
            392.0,
            0.0,
            &[(winui::widest_label(&p, &["New", "Edit..."]), 73.0)],
            142.0,
        )[0];
        if winui::button_light(
            ui,
            r(o, col_x, 105.0, col_w, 21.0),
            // i18n: button: create a new item
            "New",
            ButtonKind::Normal,
            false,
        )
        .clicked()
        {
            self.commit_cat_dir(downloads);
            self.cat_edit = Some(crate::categories::CategoryDialog::new());
        }
        if winui::button_light(
            ui,
            r(o, col_x, 137.0, col_w, 21.0),
            // i18n: verb: edit the item
            "Edit...",
            ButtonKind::Normal,
            false,
        )
        .clicked()
        {
            self.commit_cat_dir(downloads);
            let cat = cats[self.category];
            let folder = self.s.category_dir(cat, downloads);
            self.cat_edit = Some(crate::categories::CategoryDialog::edit(cat, &folder));
        }
        let cat = cats[self.category];
        let label = cat.shown();
        let with_category = |template: &str| crate::i18n::fmt(template, &[("category", &label)]);
        // One folder for every download (#1973): the downloads of every category go to
        // General's folder, which only General's row changes; another category's own folder
        // is kept for when it is off, shown greyed meanwhile as General's.
        let general = Category::General.shown();
        let with_general = |template: &str| crate::i18n::fmt(template, &[("category", &general)]);
        let locked = self.s.one_folder && cat != Category::General;
        let line = with_category(crate::i18n::t(
            "Automatically put in \"{category}\" category the following file types:",
        ));
        winui::text_in_window(ui, &p, o.x + 31.0, o.y + 178.0, &line, LIGHT_TEXT());
        let types = cat.types_text();
        // A list of file types (`EXE MSI APK...`) reads left to right in every language, cut
        // with its "..." at its end; General's and Torrents' sentence follows the interface.
        if matches!(cat, Category::General | Category::Torrents) {
            readonly(ui, r(o, 31.0, 185.0, 362.0, 23.0), &types);
        } else {
            readonly_ltr(ui, r(o, 31.0, 185.0, 362.0, 23.0), &types);
        }
        let dir_line = with_category(crate::i18n::t(
            "Default download directory for \"{category}\" category",
        ));
        winui::text_in_window(ui, &p, o.x + 30.0, o.y + 230.0, &dir_line, LIGHT_TEXT());
        // Browse as wide as its label in this language (#192); the box ends 7 px before it.
        let (browse_x, browse_w) =
            winui::buttons_to_right(&p, 392.0, 0.0, &[("Browse", 73.0)], 160.0)[0];
        let dir_rc = r(o, 31.0, 239.0, browse_x - 7.0 - 31.0, 23.0);
        if locked {
            let mut one = display_dir(&self.s.category_dir(Category::General, downloads));
            winui::edit_light_on(ui, dir_rc, &mut one, false, false, LIGHT_PAGE());
        } else {
            winui::edit_light_on(ui, dir_rc, &mut self.cat_dir, true, false, LIGHT_PAGE());
        }
        if winui::button_light(
            ui,
            r(o, browse_x, 240.0, browse_w, 21.0),
            // i18n: verb: choose a folder
            "Browse",
            if locked {
                ButtonKind::Disabled
            } else {
                ButtonKind::Normal
            },
            false,
        )
        .clicked()
            && !locked
        {
            let (title, from) = (dir_line.clone(), self.cat_dir.clone());
            winui::start_pick(ui.ctx(), "options-category-folder", move || {
                crate::winui::file_dialog(&title)
                    .set_directory(from)
                    .pick_folder()
            });
        }
        if let Some(dir) = winui::picked(ui.ctx(), "options-category-folder")
            && !locked
        {
            self.cat_dir = display_dir(&dir);
        }
        if !locked {
            self.commit_cat_dir(downloads);
        }
        // With one folder, the folder a last selection changes is General's (#1973).
        let template = crate::i18n::t("Change folder for \"{category}\" category on last selected");
        let line = if self.s.one_folder {
            with_general(template)
        } else {
            with_category(template)
        };
        winui::checkbox_light(
            ui,
            o + vec2(33.0, 271.0),
            &mut self.s.change_folder_on_last,
            &line,
            true,
        );
        let one_line = with_general(crate::i18n::t(
            // i18n: Options → Save to, a check box: new downloads of every category go to General's folder; {category} is General's name
            "Save every download in \"{category}\" category's folder",
        ));
        winui::checkbox_light(
            ui,
            o + vec2(33.0, 294.0),
            &mut self.s.one_folder,
            &one_line,
            true,
        )
        .on_hover_text(crate::i18n::t(
            // i18n: tooltip of Options → Save to → "Save every download in "General" category's folder"
            "New downloads of every category go to this one folder; their categories still sort the list. A download's folder can still be changed in the window that starts it, and the downloads already in the list stay where they are.",
        ));
        winui::checkbox_light(
            ui,
            o + vec2(33.0, 329.0),
            &mut self.s.set_creation_date,
            "Set file creation date as provided by the server",
            true,
        );
        // #813: the Mark of the Web (macOS' quarantine): like the date, what the file carries.
        #[cfg(windows)]
        let tip = crate::i18n::t(
            // i18n: tooltip of "Mark downloaded files as coming from the internet" on Windows
            "Windows checks the files marked this way: SmartScreen before a program first runs, Office's Protected View before a document opens. Unticked, or under Windows' policy \"Do not preserve zone information in file attachments\", no download is marked.",
        );
        #[cfg(target_os = "macos")]
        let tip = crate::i18n::t(
            // i18n: tooltip of "Mark downloaded files as coming from the internet" on macOS
            "macOS checks the files marked this way: Gatekeeper before a program first opens. Unticked, no download is marked.",
        );
        #[cfg(all(unix, not(target_os = "macos")))]
        let tip = crate::i18n::t(
            // i18n: tooltip of "Mark downloaded files as coming from the internet" on Linux
            "File managers show where the files marked this way came from. Unticked, no download is marked.",
        );
        winui::checkbox_light(
            ui,
            o + vec2(33.0, 352.0),
            &mut self.s.mark_downloads,
            "Mark downloaded files as coming from the internet",
            true,
        )
        .on_hover_text(tip);
        // Down by the rows above it; its empty bottom shortened by as much.
        group(ui, o, 21.0, 379.0, 380.0, 90.0, "Temporary directory");
        // D-004: no temporary directory — parts are written next to the file, so there is
        // nothing to assemble at the end.
        let none = crate::i18n::t("Not used: file parts are written next to the file");
        let (browse_x, browse_w) =
            winui::buttons_to_right(&p, 390.0, 0.0, &[("Browse", 73.0)], 160.0)[0];
        readonly(ui, r(o, 30.0, 394.0, browse_x - 6.0 - 30.0, 23.0), none);
        winui::button_light(
            ui,
            r(o, browse_x, 395.0, browse_w, 21.0),
            // i18n: verb: choose a folder
            "Browse",
            ButtonKind::Disabled,
            false,
        );
        // Inside its group box (right border at 401): the note's room ends 9 px before it, as
        // its text starts 9 px after the left one. The window's far edge (426) let a longer
        // translation wrap past the group box and the page frame's border.
        winui::paragraph_until(
            ui,
            &p,
            o.x + 30.0,
            o.y + 432.0,
            crate::i18n::t(
                "Mister Download Manager writes every connection straight into the final\nfile (a sparse part file next to it), so no temporary directory and no\nassembling step are needed.",
            ),
            LIGHT_TEXT(),
            o.x + 392.0,
            o.y + 452.0,
            13.0,
        );
        // #93: the built-in categories by file type as shipped again (beside OK, on this page).
        if winui::button_light(
            ui,
            r(o, 21.0, 477.0, 232.0, 21.0),
            "Restore the built-in categories",
            ButtonKind::Normal,
            false,
        )
        .clicked()
        {
            self.commit_cat_dir(downloads);
            let text = crate::i18n::fmt(
                crate::i18n::t(
                    "Bring back {names} as they were shipped: their names, file types and folders? Your own categories, General and Torrents stay as they are. Downloads already moved to General stay there.",
                ),
                &[("names", &crate::categories::restored_names())],
            );
            self.restore_ask = Some(crate::dialogs::Confirm::new(
                crate::i18n::mark("Restore the built-in categories"),
                text,
            ));
        }
    }

    /// The typed folder for the selected category becomes its own (or the default again).
    fn commit_cat_dir(&mut self, downloads: &std::path::Path) {
        let cats = Category::all();
        let Some(&cat) = cats.get(self.category) else {
            return;
        };
        let base = if cat == Category::General {
            std::borrow::Cow::Borrowed(downloads)
        } else {
            crate::model::default_downloads(downloads, &self.s.category_dirs)
        };
        let default = display_dir(&cat.default_folder(&base));
        let typed = self.cat_dir.trim();
        let own = (!typed.is_empty()
            && typed.trim_end_matches(['\\', '/']) != default.trim_end_matches(['\\', '/']))
        .then(|| typed.to_owned());
        self.s.set_category_dir(cat, own);
    }

    fn downloads(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        header(
            ui,
            o,
            Icon::PageDownloads,
            "Default download settings",
            true,
            222.0,
            58.0,
            398.0,
        );
        // Edit... as wide as its label in this language (#192), its caption before it.
        let (edit_x, edit_w) =
            winui::buttons_to_right(&p, 392.0, 0.0, &[("Edit...", 73.0)], 160.0)[0];
        winui::text_right(
            &p,
            o.x + edit_x - 13.0,
            o.y + 104.0,
            crate::i18n::t("Customize \"Download progress\" dialog"),
            LIGHT_TEXT(),
        );
        // Whether a download's progress window opens when it starts (#1041).
        if winui::button_light(
            ui,
            r(o, edit_x, 89.0, edit_w, 21.0),
            // i18n: verb: edit the item
            "Edit...",
            ButtonKind::Normal,
            false,
        )
        .clicked()
        {
            self.sub = Some(Sub::Progress {
                show: self.s.show_progress,
                minimized: self.s.show_progress_minimized,
                side_by_side: self.s.download_windows_side_by_side,
            });
        }
        let s = &mut self.s;
        winui::checkbox_light(
            ui,
            o + vec2(24.0, 120.0),
            &mut s.show_start_dialog,
            "Show start download dialog",
            true,
        );
        let on = s.show_start_dialog;
        winui::checkbox_light(
            ui,
            o + vec2(50.0, 141.0),
            &mut s.only_add_to_queue,
            "Do not start downloading, only add files to the queue",
            !on,
        );
        winui::checkbox_light(
            ui,
            o + vec2(24.0, 160.0),
            &mut s.show_complete,
            "Show download complete dialog",
            true,
        );
        // MDM's (#1773): pop-ups wait while a full-screen app, a presentation or the locked
        // screen is on (hold.rs). A row under Download complete; the note and the separator 19
        // lower, the four rows after them 20 apart (were 29, 25, 24) to end where they did.
        let hold = winui::checkbox_light(
            ui,
            o + vec2(24.0, 179.0),
            &mut s.hold_popups,
            // i18n: checkbox, Options → Downloads: Download complete and MDM's other windows that open by themselves wait while a full-screen game, app or video, a presentation or the locked screen is on, and show when the user is back
            "Don't show pop-ups while a full-screen app or presentation is running",
            true,
        );
        if hold.hovered() {
            // i18n: tooltip of "Don't show pop-ups while a full-screen app or presentation is running"
            hold.on_hover_text(crate::i18n::t(
                "\"Download complete\" and the other windows MDM opens by itself wait while a full-screen game, app or video, a presentation or the locked screen is on, and show when you're back. The windows you open yourself, and links from your browser, always show",
            ));
        }
        // Download complete snoozed (#741): until when, and Resume now, in the note's place
        // while it lasts (the note comes back after).
        if let Some(until) = self.snoozed_until {
            if snooze_line(ui, &p, o + vec2(0.0, 19.0), until) {
                self.resume_snooze = true;
                ui.ctx().request_repaint();
            }
        } else {
            text(
                &p,
                o.x + 31.0,
                o.y + 210.0,
                crate::i18n::t("Note: These settings don't relate to queue processing"),
                LIGHT_TEXT(),
            );
        }
        winui::etched_h(&p, o.x + 21.0, o.y + 217.0, 381.0);
        // Android starts nothing behind the dialog (app.rs `EARLY_START`): shown off and greyed.
        let mut never = false;
        winui::checkbox_light(
            ui,
            o + vec2(24.0, 231.0),
            if crate::app::EARLY_START {
                &mut s.start_immediately
            } else {
                &mut never
            },
            "Start downloading immediately while displaying \"Download File Info\" dialog",
            crate::app::EARLY_START,
        );
        // Five rows 16 apart (#2487: were four 20 apart), ending where they ended.
        winui::checkbox_light(
            ui,
            o + vec2(24.0, 247.0),
            &mut s.queue_panel_later,
            "Show queue selection panel on pressing \"Download Later\" button",
            true,
        );
        winui::checkbox_light(
            ui,
            o + vec2(24.0, 263.0),
            &mut s.queue_panel_batch,
            "Show queue selection panel on closing batch download dialogs",
            true,
        );
        winui::checkbox_light(
            ui,
            o + vec2(24.0, 279.0),
            &mut s.ignore_mtime,
            "Ignore file modification time changes when resuming a download",
            true,
        );
        let exit = winui::checkbox_light(
            ui,
            o + vec2(24.0, 295.0),
            &mut s.exit_when_all_done,
            // i18n: checkbox, Options → Downloads (#2487): MDM exits once every download is finished
            "Exit MDM when all downloads finish",
            true,
        );
        if exit.hovered() {
            // i18n: tooltip of "Exit MDM when all downloads finish"
            exit.on_hover_text(crate::i18n::t(
                "When a download finishes and nothing else is downloading, waiting in a running queue or waiting for a queue's start time, MDM exits. Torrents that are only sharing don't keep it open, and exiting stops their sharing",
            ));
        }
        winui::etched_h(&p, o.x + 21.0, o.y + 314.0, 381.0);
        text(
            &p,
            o.x + 21.0,
            o.y + 334.0,
            crate::i18n::t("If a duplicate download link is added:"),
            LIGHT_TEXT(),
        );
        if let Some(i) = winui::combo_light(
            ui,
            r(o, 21.0, 340.0, 380.0, 21.0),
            &DUPLICATE,
            s.duplicate_action as usize,
            true,
            "opt-duplicate",
        ) {
            s.duplicate_action = i as u8;
        }
        winui::etched_h(&p, o.x + 21.0, o.y + 367.0, 381.0);
        self.user_agent(ui, o);
        winui::etched_h(&p, o.x + 21.0, o.y + 426.0, 381.0);
        winui::text_right(
            &p,
            o.x + edit_x - 17.0,
            o.y + 451.0,
            crate::i18n::t("Virus checking settings"),
            LIGHT_DISABLED(),
        );
        winui::button_light(
            ui,
            r(o, edit_x, 436.0, edit_w, 21.0),
            // i18n: verb: edit the item
            "Edit...",
            ButtonKind::Disabled,
            false,
        );
    }

    /// "User-Agent for manually added downloads" (#668): Automatic, the default browser's (the
    /// box shows it, read-only), or the one typed in the box.
    fn user_agent(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        let s = &mut self.s;
        // The checkbox ends where the box does; the label before it gives way ("...") if need be.
        let auto_x = 402.0 - (winui::checkbox_caption_end(&p, 0.0, "Automatic") + 2.0);
        let label = crate::i18n::t("User-Agent for manually added downloads:");
        let (rect, cut) = winui::label_into(
            &p,
            o.x + 21.0,
            o.y + 388.0,
            label,
            LIGHT_TEXT(),
            o.x + auto_x - 6.0,
            o.x + 21.0,
        );
        if cut {
            winui::full_on_hover(ui, rect, "opt-user-agent", label);
        }
        let agent = mdm_engine::agent::automatic();
        let tip = match mdm_engine::agent::automatic_browser() {
            Some(browser) => crate::i18n::fmt(
                // i18n: tooltip; {browser} is a browser and its version, e.g. "Brave 157"
                crate::i18n::t("Your default browser's User-Agent: {browser}"),
                &[("browser", &browser)],
            ),
            None if mdm_engine::agent::looked_for() => crate::i18n::t(
                "Your default browser isn't one MDM knows: a current Chrome's User-Agent",
            )
            .to_owned(),
            None => crate::i18n::t("Looking for your default browser...").to_owned(),
        };
        let tip = format!("{tip}\n{agent}");
        let was = self.ua_auto;
        winui::checkbox_light(
            ui,
            o + vec2(auto_x, 378.0),
            &mut self.ua_auto,
            // i18n: checkbox: the User-Agent is the default browser's, which MDM finds itself
            "Automatic",
            true,
        )
        .on_hover_text(&tip);
        if self.ua_auto != was {
            // Ticked: the automatic one. Unticked: the box starts from it, to be changed.
            s.user_agent = if self.ua_auto {
                String::new()
            } else {
                agent.clone()
            };
        }
        let rc = r(o, 21.0, 398.0, 381.0, 23.0);
        if self.ua_auto {
            let mut shown = agent;
            winui::edit_light(ui, rc, &mut shown, false, false).on_hover_text(&tip);
        } else {
            winui::edit_light(ui, rc, &mut s.user_agent, true, false);
        }
    }

    fn connection(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        header(
            ui,
            o,
            Icon::PageConnection,
            "Connections and Limits",
            true,
            245.0,
            63.0,
            399.0,
        );
        // 27 px shorter than it was (its list 28 px shorter), for Retries under it (#2694).
        group(ui, o, 21.0, 102.0, 380.0, 168.0, "Max. connections number");
        let label = crate::i18n::t("Default max. conn. number");
        let (rect, cut) = winui::label_into(
            &p,
            o.x + 130.0,
            o.y + 125.0,
            label,
            LIGHT_TEXT(),
            o.x + 268.0,
            o.x + 30.0,
        );
        if cut {
            winui::full_on_hover(ui, rect, "max-conns", label);
        }
        // Typed, or stepped with the arrows (IDM's drop-down offered 1 to 32; issue #12).
        winui::spin_box(
            ui,
            r(o, 268.0, 112.0, 101.0, 21.0),
            &mut self.conns,
            1,
            u64::from(self.s.connection_limit()),
            true,
            "opt-conns",
        );
        let locked = mdm_engine::download::MAX_CONNECTIONS;
        let line = crate::i18n::fmt(
            // i18n: checkbox under the number of connections per download; {n} is 32
            crate::i18n::t("Allow more than {n} connections"),
            &[("n", &crate::i18n::integer(locked as u64))],
        );
        let was = self.s.many_connections;
        winui::checkbox_light(
            ui,
            o + vec2(33.0, 142.0),
            &mut self.s.many_connections,
            &line,
            true,
        );
        // Locked again: what went beyond comes back to the ceiling.
        if was && !self.s.many_connections {
            if self.conns.parse::<u32>().is_ok_and(|n| n > locked) {
                self.conns = locked.to_string();
            }
            for (_, n) in &mut self.s.conn_exceptions {
                *n = (*n).min(locked);
            }
        }
        winui::etched_h(&p, o.x + 30.0, o.y + 163.0, 359.0);
        // i18n: plural noun: label before a list of exceptions
        text(
            &p,
            o.x + 33.0,
            o.y + 180.0,
            crate::i18n::t("Exceptions:"),
            LIGHT_TEXT(),
        );
        // The user's exceptions, then the caps the engine learned (read-only "(auto)" rows).
        let rows: Vec<Vec<String>> = self
            .s
            .conn_exceptions
            .iter()
            // A server's name reads left to right in every language (`*.example.com`).
            .map(|(server, n)| vec![crate::i18n::ltr(server), n.to_string()])
            .chain(
                self.learned
                    .iter()
                    .filter(|(h, _)| {
                        !self
                            .s
                            .conn_exceptions
                            .iter()
                            .any(|(s, _)| s.eq_ignore_ascii_case(h))
                    })
                    .map(|(h, n)| {
                        // i18n: a number of connections the app learned by itself for a server
                        let auto = crate::i18n::t("{n} (auto)");
                        vec![
                            crate::i18n::ltr(h),
                            crate::i18n::fmt(auto, &[("n", &crate::i18n::integer(u64::from(*n)))]),
                        ]
                    }),
            )
            .collect();
        // New, Delete and Edit: one width, as wide as the longest label in this language (#192),
        // the list ending 8 px before them (its Number column ends at 291).
        let (col_x, col_w) = winui::buttons_to_right(
            &p,
            392.0,
            0.0,
            &[(winui::widest_label(&p, &["New", "Delete", "Edit"]), 73.0)],
            92.0,
        )[0];
        // Named by its caption, as the other lists are (#1407).
        self.exc_rows.name = crate::i18n::t("Exceptions:");
        let (dbl, del_key) = report(
            ui,
            o,
            r(o, 30.0, 184.0, col_x - 8.0 - 30.0, 72.0),
            // i18n: column titles: the server, and the number of connections allowed to it
            &[
                (crate::i18n::mark("Server"), 241.0),
                (crate::i18n::mark("Number"), 291.0),
            ],
            &rows,
            &mut self.exc_rows,
            true,
            "opt-exceptions",
        );
        // Learned rows can't be edited or deleted (they fade by themselves).
        let sel = self
            .exc_rows
            .selected
            .filter(|i| *i < self.s.conn_exceptions.len());
        let new = winui::button_light(
            ui,
            r(o, col_x, 186.0, col_w, 21.0),
            // i18n: button: create a new item
            "New",
            ButtonKind::Normal,
            false,
        )
        .clicked();
        let kind = if sel.is_some() {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        };
        // i18n: verb: delete the item
        let del = winui::button_light(ui, r(o, col_x, 212.0, col_w, 21.0), "Delete", kind, false)
            .clicked()
            || del_key;
        let edit =
            // i18n: verb: edit the item
            winui::button_light(ui, r(o, col_x, 238.0, col_w, 21.0), "Edit", kind, false)
                .clicked();
        if new {
            self.sub = Some(Sub::Exception(None, String::new(), "1".into()));
        }
        if let Some(i) = sel {
            if del {
                self.s.conn_exceptions.remove(i);
                self.exc_rows.selected = None;
            } else if edit || dbl {
                let (server, n) = self.s.conn_exceptions[i].clone();
                self.sub = Some(Sub::Exception(Some(i), server, n.to_string()));
            }
        }
        self.retries_row(ui, o);
        // Download limits (shared with the Scheduler's page).
        let gp = r(o, 21.0, 315.0, 380.0, 82.0);
        let gap = winui::caption_gap(&p, o.x + 37.0, o.x + 132.0, "Download limits", true);
        winui::group_box(&p, gp, Some(gap));
        winui::checkbox_light(
            ui,
            o + vec2(37.0, 310.0),
            &mut self.s.limits_on,
            "Download limits",
            true,
        );
        let on = self.s.limits_on;
        let line =
            |lead: f32, lead_baseline: f32, y: f32, gap: f32, baseline: f32| winui::SentenceLine {
                lead: winui::Lead::Right(o.x + lead),
                lead_baseline: o.y + lead_baseline,
                boxes: o + vec2(178.0, y),
                gap,
                baseline: o.y + baseline,
            };
        let boxes = winui::sentence(
            ui,
            &p,
            crate::i18n::t(crate::quota::LIMITS_SENTENCE),
            // Each line's words on its box's text baseline (the 20 px boxes at 330 and 351:
            // winui::baseline_in gives 343 and 364; they sat 2–3 px below the numbers).
            &[
                line(170.0, 343.0, 330.0, 8.0, 343.0),
                line(170.0, 364.0, 351.0, 11.0, 364.0),
            ],
            &[("mb", vec2(36.0, 20.0)), ("hours", vec2(36.0, 20.0))],
            |p, x, baseline, s| {
                winui::label(p, x, baseline, s, on);
            },
        );
        // The sentence's words are painted, not exposed: each box is named as its part of it
        // reads, or a screen reader says only "edit, 200" (#1407).
        let names = winui::sentence_names(
            crate::i18n::t(crate::quota::LIMITS_SENTENCE),
            &["mb", "hours"],
        );
        let mb_box = winui::number_field(ui, boxes[0], &mut self.mb, 1, 999_999, on, LIGHT_PAGE());
        winui::name(&mb_box, &names[0]);
        let hours_box =
            winui::number_field(ui, boxes[1], &mut self.hours, 1, 999, on, LIGHT_PAGE());
        winui::name(&hours_box, &names[1]);
        winui::checkbox_light(
            ui,
            o + vec2(37.0, 376.0),
            &mut self.s.limits_warn,
            "Show warning before stopping downloads",
            on,
        );
        // DNS (#36): who answers the names; the details in Settings....
        // i18n: label before the choice of DNS (the service that turns names into addresses)
        text(
            &p,
            o.x + 21.0,
            o.y + 419.0,
            crate::i18n::t("DNS:"),
            LIGHT_TEXT(),
        );
        let names = dns_names();
        let labels: Vec<&str> = names.iter().map(String::as_str).collect();
        if let Some(i) = winui::combo_light(
            ui,
            r(o, 70.0, 406.0, 211.0, 21.0),
            &labels,
            dns_index(&self.s),
            true,
            "opt-dns",
        ) {
            set_dns_index(&mut self.s, i);
            if i > 0 {
                self.sub = Some(Sub::Dns(DnsEdit::from(&self.s)));
            }
        }
        let kind = if self.s.dns_mode == 0 {
            ButtonKind::Disabled
        } else {
            ButtonKind::Normal
        };
        // i18n: button: opens the DNS's details (how it's asked, its servers, a test)
        if winui::button_light(
            ui,
            r(o, 289.0, 406.0, 103.0, 21.0),
            "Settings...",
            kind,
            false,
        )
        .clicked()
        {
            self.sub = Some(Sub::Dns(DnsEdit::from(&self.s)));
        }
        // Site rules (#1778): a User-Agent, headers, connections and the browser-like
        // connection by site, in their own window; the exceptions above are their numbers.
        // i18n: Options → Connection: button: opens the per-site settings (User-Agent, headers, connections)
        let label = crate::i18n::mark("Site rules...");
        let w = winui::button_width(&p, label, 103.0).min(250.0);
        let rules = winui::button_light(
            ui,
            r(o, 21.0, 437.0, w, 21.0),
            label,
            ButtonKind::Normal,
            false,
        );
        let about = crate::i18n::t(
            // i18n: Options → Connection: beside the Site rules... button: what it sets (a User-Agent, request headers, a number of connections, a proxy, each for the sites a rule names)
            "Connection settings by site",
        );
        let (rect, cut) = winui::label_into(
            &p,
            o.x + 21.0 + w + 8.0,
            o.y + 452.0,
            about,
            LIGHT_TEXT(),
            o.x + 404.0,
            o.x + 21.0 + w + 8.0,
        );
        if cut {
            winui::full_on_hover(ui, rect, "site-rules-about", about);
        }
        if rules.clicked() {
            self.sub = Some(Sub::Rules(Box::new(RulesEdit {
                rows: rule_rows(&self.s),
                list: Default::default(),
                editing: None,
            })));
        }
    }

    /// Connection → "Retries when a download fails" (#2694): how many times a download that
    /// failed for a reason that may pass starts again by itself (0: never), its box where the
    /// default number of connections has its own.
    fn retries_row(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        // i18n: Options → Connection (#2694): label before a number box: how many times a download that failed for a reason that may pass (the network, a busy server) starts again by itself; 0 = never
        let label = crate::i18n::t("Retries when a download fails:");
        let (rect, cut) = winui::label_into(
            &p,
            o.x + 21.0,
            o.y + 291.0,
            label,
            LIGHT_TEXT(),
            o.x + 260.0,
            o.x + 21.0,
        );
        if cut {
            winui::full_on_hover(ui, rect, "opt-retries-label", label);
        }
        let spin = winui::spin_box(
            ui,
            r(o, 268.0, 278.0, 101.0, 21.0),
            &mut self.retries,
            0,
            u64::from(RETRIES_MAX),
            true,
            "opt-retries",
        );
        winui::name(&spin, label);
        spin.on_hover_text(crate::i18n::t(
            // i18n: tooltip of Options → Connection's "Retries when a download fails:" (#2694)
            "A download that fails because of the network, a busy or unreachable server or a timeout starts again by itself this many times, a short wait apart, and goes on from where it stopped. It keeps its place in its queue meanwhile. Never for a missing file, a refused password or a full disk. 0: off",
        ));
    }

    fn proxy(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        Icon::PageProxy
            .image(true)
            .paint_at(ui, r(o, 21.0, 50.0, 32.0, 32.0));
        // Get System as wide as its label in this language (#192), its right end kept. A
        // translated title ends where the English one does, unless the button needs that room or
        // it would start less than 8 px after the icon: then it ends 8 px before the button, in
        // two lines where one doesn't fit there.
        let font = winui::tahoma_bold();
        let english_end =
            112.0 + winui::text_width_font(&p, font.clone(), "Proxy / socks configuration");
        // The icon ends at 53; the button never moves right of its English place.
        let (start, max_w) = (53.0 + 8.0, 160.0);
        let get_whole = winui::button_fit_width(&p, "Get System", 93.0, max_w);
        let room = (400.0 - get_whole).min(307.0) - 8.0 - start;
        let (lines, title_w) =
            page_title_lines(&p, font.clone(), "Proxy / socks configuration", room);
        let from = (start + title_w + 8.0).min(307.0);
        let (get_x, get_w) =
            winui::button_row(&p, &[("Get System", 307.0, 93.0)], 0.0, from, max_w)[0];
        if lines.len() == 1 && get_x - 8.0 >= english_end && english_end - title_w >= start {
            page_title(
                &p,
                font,
                o.x + 112.0,
                o.y + 69.0,
                "Proxy / socks configuration",
            );
        } else {
            page_title_ending(&p, font, o.x + get_x - 8.0, o.y + 69.0, &lines);
        }
        let s = &mut self.s;
        let (mode_was, box_was) = (s.proxy_mode, s.proxy_from_browser);
        let mut clicked = false;
        if winui::button_light(
            ui,
            r(o, get_x, 61.0, get_w, 21.0),
            "Get System",
            ButtonKind::Normal,
            false,
        )
        .clicked()
            && let Some(found) = system_proxy()
        {
            s.proxy_mode = 3;
            s.proxy_kind = found.kind;
            s.proxy_host = found.host;
            s.proxy_port = found.port;
            s.proxy_http = found.http;
            s.proxy_https = found.https;
        }
        winui::checkbox_light(
            ui,
            o + vec2(30.0, 100.0),
            &mut s.proxy_from_browser,
            "",
            true,
        );
        // The checkbox's caption, in two lines as IDM has it (clicking it ticks the box).
        let lines = winui::paragraph(
            &p,
            o.x + 46.0,
            o.y + 104.0,
            crate::i18n::t(
                "Use proxy/socks from a browser's request if there are download errors /\nfor the downloads intercepted from the browser",
            ),
            LIGHT_TEXT(),
            o.x + 426.0,
            13.0,
        );
        winui::caption_click(
            ui,
            r(o, 46.0, 99.0, 380.0, 13.0 * lines as f32 + 2.0),
            "proxy-from-browser",
            &mut s.proxy_from_browser,
            true,
        );
        winui::etched_h(&p, o.x + 22.0, o.y + 128.0, 380.0);
        let modes = [
            (21.0, 137.0, crate::i18n::mark("No proxy/socks")),
            (21.0, 167.0, crate::i18n::mark("Use system settings")),
            (
                21.0,
                194.0,
                crate::i18n::mark("Use automatic configuration script"),
            ),
            (
                22.0,
                250.0,
                crate::i18n::mark("Manual proxy/socks configuration"),
            ),
        ];
        let was = s.proxy_mode;
        let mut group = Vec::new();
        for (i, (x, y, label)) in modes.iter().enumerate() {
            let resp = winui::radio_light(
                ui,
                o + vec2(*x, *y),
                s.proxy_mode as usize == i,
                label,
                true,
            );
            if resp.clicked() {
                s.proxy_mode = i as u8;
                clicked = true;
            }
            group.push(resp);
        }
        if let Some(i) = winui::radio_keys(ui, &group) {
            s.proxy_mode = i as u8;
            clicked = true;
        }
        if s.proxy_mode != was {
            tick_manual_protocols(s);
        }
        note_proxy_choice(s, mode_was, box_was, clicked);
        winui::etched_h(&p, o.x + 22.0, o.y + 159.0, 380.0);
        winui::etched_h(&p, o.x + 21.0, o.y + 187.0, 380.0);
        winui::etched_h(&p, o.x + 21.0, o.y + 242.0, 380.0);
        // The script's address (http, https or file): MDM fetches and runs it (pacfetch.rs,
        // mdm_engine::pac).
        let script = s.proxy_mode == 2;
        // i18n: noun: the web address (URL)
        disabled_label(&p, o.x + 30.0, o.y + 228.0, "Address", script, false);
        winui::edit_light_on(
            ui,
            r(o, 90.0, 213.0, 305.0, 23.0),
            &mut s.proxy_script,
            script,
            false,
            LIGHT_PAGE(),
        );
        let manual = s.proxy_mode == 3;
        // Manual → Type (#1558): what the proxy speaks. An address typed with its scheme says
        // it instead, as the engine reads it (`Settings::manual_proxy`).
        let kind = s.manual_proxy().map_or(s.proxy_kind, |(kind, _, _)| kind);
        let login = manual && kind.has_login();
        disabled_label(
            &p,
            o.x + 30.0,
            o.y + 280.0,
            "Proxy server address",
            manual,
            false,
        );
        disabled_label(&p, o.x + 172.0, o.y + 278.0, "Port", manual, false);
        disabled_label(&p, o.x + 229.0, o.y + 278.0, "UserName", login, false);
        disabled_label(&p, o.x + 313.0, o.y + 278.0, "Password", login, false);
        winui::edit_light_on(
            ui,
            r(o, 30.0, 286.0, 137.0, 24.0),
            &mut s.proxy_host,
            manual,
            false,
            LIGHT_PAGE(),
        );
        winui::number_field(
            ui,
            r(o, 172.0, 286.0, 51.0, 24.0),
            &mut s.proxy_port,
            1,
            65535,
            manual,
            LIGHT_PAGE(),
        );
        // SOCKS4 has no login: the boxes keep what was typed, greyed.
        winui::edit_light_on(
            ui,
            r(o, 229.0, 286.0, 78.0, 24.0),
            &mut s.proxy_user,
            login,
            false,
            LIGHT_PAGE(),
        );
        password(ui, r(o, 312.0, 286.0, 83.0, 24.0), &mut s.proxy_pass, login);
        // i18n: Options → Proxy / Socks → Manual: label before the kind of proxy (HTTP, HTTPS, SOCKS5, SOCKS4)
        disabled_label(&p, o.x + 30.0, o.y + 333.0, "Type", manual, false);
        let type_x = (30.0 + winui::text_width(&p, crate::i18n::t("Type")) + 6.0).max(64.0);
        let labels: Vec<&str> = ProxyKind::ALL.iter().map(|k| k.label()).collect();
        let at = ProxyKind::ALL.iter().position(|k| *k == kind).unwrap_or(0);
        if let Some(i) = winui::combo_light(
            ui,
            r(o, type_x, 318.0, 82.0, 21.0),
            &labels,
            at,
            manual,
            "opt-proxy-type",
        ) {
            choose_proxy_kind(s, ProxyKind::ALL[i]);
        }
        let after = type_x + 82.0 + 12.0;
        if kind.is_socks() {
            // socks5h / socks4a: the proxy looks the site's name up, so this computer's DNS
            // never sees it (on by default).
            let mut remote = s
                .manual_proxy()
                .map_or(s.proxy_remote_dns, |(_, remote, _)| remote);
            let was = remote;
            winui::checkbox_light_until(
                ui,
                o + vec2(after, 322.0),
                &mut remote,
                // i18n: Options → Proxy / Socks → Manual, SOCKS: the proxy turns the sites' names into addresses (socks5h), so this computer's DNS never sees them
                "Look up site names through the proxy",
                manual,
                Some(o.x + 395.0),
            );
            if remote != was {
                // A scheme typed in the address goes into Type first, then the box says.
                strip_proxy_scheme(s);
                s.proxy_remote_dns = remote;
            }
        } else {
            winui::checkbox_light(
                ui,
                o + vec2(after, 322.0),
                &mut s.proxy_http,
                "http",
                manual,
            );
            let https_x = winui::checkbox_caption_end(&p, after, "http") + 12.0;
            winui::checkbox_light(
                ui,
                o + vec2(https_x, 322.0),
                &mut s.proxy_https,
                "https",
                manual,
            );
            // FTP never goes through an HTTP proxy (its servers aren't web servers); a SOCKS
            // one carries it (#1558). The box stays greyed and says so.
            let ftp_x = winui::checkbox_caption_end(&p, https_x, "https") + 12.0;
            let mut ftp = false;
            let ftp_box = winui::checkbox_light(ui, o + vec2(ftp_x, 322.0), &mut ftp, "ftp", false);
            winui::why_disabled(
                ftp_box,
                true,
                // i18n: Options → Proxy / Socks: why the "ftp" box of an HTTP proxy is greyed
                "FTP downloads don't go through an HTTP proxy. Choose SOCKS5 or SOCKS4 to send them through the proxy.",
            );
        }
        self.proxy_test_row(ui, o);
        let s = &mut self.s;
        winui::etched_h(&p, o.x + 21.0, o.y + 447.0, 381.0);
        // FTP through a SOCKS proxy is always passive: the proxy can't take the server's
        // connection back to this computer (#1558). The box shows it, greyed; the setting stays.
        let socks_ftp = manual && kind.is_socks();
        let mut passive = s.ftp_passive || socks_ftp;
        winui::checkbox_light(
            ui,
            o + vec2(27.0, 453.0),
            &mut passive,
            "Use FTP in PASV mode",
            !socks_ftp,
        );
        if !socks_ftp {
            s.ftp_passive = passive;
        }
        self.adapter_row(ui, o);
    }

    /// Proxy / Socks → Test (#1558): one request through what the page says now (its proxy, the
    /// DNS and network adapter Options have), on a thread of its own; the line after it says
    /// whether it answered and the address the internet sees.
    fn proxy_test_row(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        let running = self
            .proxy_test
            .as_ref()
            .is_some_and(|t| t.lock().unwrap().is_none());
        let kind = if running {
            ButtonKind::Disabled
        } else {
            ButtonKind::Normal
        };
        let w = winui::button_fit_width(&p, "Test", 73.0, 150.0);
        if winui::button_light(ui, r(o, 30.0, 345.0, w, 21.0), "Test", kind, false).clicked() {
            let slot = std::sync::Arc::new(std::sync::Mutex::new(None));
            self.proxy_test = Some(slot.clone());
            let adapters = self
                .adapters
                .as_ref()
                .map(|(_, a)| a.clone())
                .unwrap_or_else(crate::netwatch::adapters);
            let opts = mdm_engine::Options {
                dns: self.s.dns(),
                route: mdm_engine::net::route_for(&self.s.net_adapter, &adapters),
                ..mdm_tools::net(self.s.proxy())
            };
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let line = match proxy_probe(&opts) {
                    Ok((took, ip)) => (
                        crate::i18n::fmt(
                            // i18n: Options → Proxy / Socks: Test's answer; {ms} milliseconds; {ip} the internet address the site saw (the proxy's, or this computer's without one)
                            crate::i18n::t("Answered in {ms} ms. The internet sees {ip}."),
                            &[
                                ("ms", &crate::i18n::integer(took.as_millis() as u64)),
                                ("ip", &ip),
                            ],
                        ),
                        true,
                    ),
                    Err(why) => (why, false),
                };
                *slot.lock().unwrap() = Some(line);
                ctx.request_repaint();
            });
        }
        let status = self.proxy_test.as_ref().map(|t| {
            t.lock().unwrap().clone().unwrap_or_else(|| {
                // i18n: Options → Proxy / Socks: Test is running
                (crate::i18n::t("Asking...").to_owned(), true)
            })
        });
        if let Some((line, ok)) = status {
            let color = if ok {
                LIGHT_TEXT()
            } else {
                crate::theme::colors().error_strong
            };
            let x = o.x + 30.0 + w + 8.0;
            let (rect, cut) = winui::label_into(&p, x, o.y + 360.0, &line, color, o.x + 400.0, x);
            if cut {
                winui::full_on_hover(ui, rect, "proxy-test", &line);
            }
        }
    }

    /// Proxy / Socks → Network adapter (#35): the adapter every connection goes through (a VPN's),
    /// and what it is doing now. The list is the computer's adapters, read every 2 s; the one
    /// chosen stays in it while it's gone, "(not connected)".
    fn adapter_row(&mut self, ui: &mut Ui, o: Pos2) {
        use mdm_engine::Route;
        let stale = self
            .adapters
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() >= std::time::Duration::from_secs(2));
        if stale {
            self.adapters = Some((std::time::Instant::now(), crate::netwatch::adapters()));
        }
        let adapters = self
            .adapters
            .as_ref()
            .map(|(_, a)| a.clone())
            .unwrap_or_default();
        let p = ui.painter().clone();
        winui::etched_h(&p, o.x + 21.0, o.y + 372.0, 381.0);
        // i18n: label before the choice of network adapter (Ethernet, Wi-Fi, a VPN's) every connection must go through
        text(
            &p,
            o.x + 27.0,
            o.y + 395.0,
            crate::i18n::t("Network adapter:"),
            LIGHT_TEXT(),
        );
        // The choices: any, then each adapter with its address (the ones with none too: a VPN
        // switched off), the chosen one kept when it's gone.
        let chosen = self.s.net_adapter.trim().to_owned();
        let mut values: Vec<String> = vec![String::new()];
        let mut labels: Vec<String> =
            // i18n: Options → Network adapter: the first choice: no adapter is chosen, the system picks one for each connection
            vec![crate::i18n::t("Any (the system chooses)").to_owned()];
        for a in &adapters {
            let ip =
                a.v4.first()
                    .map(|v| v.to_string())
                    .or(a.v6.first().map(|v| v.to_string()));
            values.push(a.name.clone());
            labels.push(match ip {
                Some(ip) => format!("{} \u{2014} {ip}", a.name),
                None => crate::i18n::fmt(
                    // i18n: Options → Network adapter: an adapter with no address now (a VPN switched off, a cable out); {adapter} its name
                    crate::i18n::t("{adapter} (not connected)"),
                    &[("adapter", &a.name)],
                ),
            });
        }
        if !chosen.is_empty() && !values.iter().any(|v| v.eq_ignore_ascii_case(&chosen)) {
            values.push(chosen.clone());
            labels.push(crate::i18n::fmt(
                crate::i18n::t("{adapter} (not connected)"),
                &[("adapter", &chosen)],
            ));
        }
        let at = values
            .iter()
            .position(|v| v.eq_ignore_ascii_case(&chosen))
            .unwrap_or(0);
        let shown: Vec<&str> = labels.iter().map(String::as_str).collect();
        if let Some(i) = winui::combo_light(
            ui,
            r(o, 130.0, 380.0, 265.0, 21.0),
            &shown,
            at,
            true,
            "opt-adapter",
        ) {
            self.s.net_adapter = values[i].clone();
        }
        // What it does now.
        let (line, ok) = match mdm_engine::net::route_for(&self.s.net_adapter, &adapters) {
            Route::Any => (
                // i18n: Options → Network adapter: what "Any" means
                crate::i18n::t("Each connection takes the system's route.").to_owned(),
                true,
            ),
            Route::Down { label } => (
                crate::i18n::fmt(
                    // i18n: Options → Network adapter: the chosen adapter has no address now; nothing is sent until it's back; {adapter} its name
                    crate::i18n::t(
                        "{adapter} is not connected: nothing is downloaded until it is back.",
                    ),
                    &[("adapter", &label)],
                ),
                false,
            ),
            Route::Bound(b) => {
                let ip = b.v4.map(|v| v.to_string()).or(b.v6.map(|v| v.to_string()));
                let line = crate::i18n::fmt(
                    // i18n: Options → Network adapter: every connection goes out through the chosen adapter, from this address (none goes another way); {ip} its address
                    crate::i18n::t("Every connection goes through it, from {ip}."),
                    &[("ip", &crate::i18n::ltr(&ip.unwrap_or_default()))],
                );
                // Downloads, torrents (#143), video pages and galleries (through the helpers'
                // relay, #35) all go through it on every system: nothing more to say.
                (line, true)
            }
        };
        let color = if ok {
            LIGHT_TEXT()
        } else {
            crate::theme::colors().error_strong
        };
        // Up to two lines, each cut with "..." (whole on hover) when a translation is longer.
        for (row, part) in line.lines().take(2).enumerate() {
            let (rect, cut) = winui::label_into(
                &p,
                o.x + 27.0,
                o.y + 422.0 + 15.0 * row as f32,
                part,
                color,
                o.x + 400.0,
                o.x + 27.0,
            );
            if cut {
                winui::full_on_hover(ui, rect, ("opt-adapter-state", row), part);
            }
        }
    }

    /// Accounts (#44, ours): debrid service accounts that download file-host links. The list is
    /// asked in its order; a link goes through the first account whose service takes its host.
    fn accounts(&mut self, ui: &mut Ui, o: Pos2) {
        header(
            ui,
            o,
            Icon::PageLogins,
            "Debrid service accounts",
            true,
            117.0,
            63.0,
            399.0,
        );
        let vault = crate::secrets::vault();
        let rows: Vec<Vec<String>> = self
            .s
            .debrid_accounts
            .iter()
            .map(|a| {
                vec![
                    a.service.name().to_owned(),
                    a.user.clone(),
                    if a.account().is_none() {
                        if vault.unread(&format!("debrid/{}", a.id))
                            && vault.kept() == crate::secrets::Kept::Locked
                        {
                            // i18n: Options → Accounts: the account's sign-in is in the system's keyring (Linux), which is locked now; MDM never unlocks it
                            crate::i18n::t("in the locked keyring").to_owned()
                        } else {
                            // i18n: Options → Accounts: the account's sign-in can't be read (signed out, or the settings came from another computer)
                            crate::i18n::t("signed out: sign in again").to_owned()
                        }
                    } else {
                        a.state.clone()
                    },
                ]
            })
            .collect();
        // Named for screen readers by the page's title (#1407).
        self.account_rows.name = crate::i18n::t("Debrid service accounts");
        let (_, del_key) = report(
            ui,
            o,
            r(o, 21.0, 93.0, 383.0, 124.0),
            &[
                // i18n: column title: the debrid service (Real-Debrid…)
                (crate::i18n::mark("Service"), 110.0),
                // i18n: column title: the account's name at the service
                (crate::i18n::mark("Account"), 205.0),
                // i18n: column title: the account's state (premium, days left)
                (crate::i18n::mark("State"), 387.0),
            ],
            &rows,
            &mut self.account_rows,
            false,
            "opt-accounts",
        );
        if rows.is_empty() {
            let p = ui.painter().clone();
            winui::empty_state(
                ui,
                &p,
                report_body(r(o, 21.0, 93.0, 383.0, 124.0)),
                crate::icons::EmptyIcon::Accounts,
                // i18n: Options → Accounts: the title in the empty list of debrid service accounts
                crate::i18n::mark("No accounts yet"),
                // i18n: Options → Accounts: in the empty list of accounts, under its title
                crate::i18n::mark("Add one to download file-host links through it."),
                None,
                "opt-accounts-empty",
            );
        }
        let sel = self.account_rows.selected.filter(|i| *i < rows.len());
        // i18n: button: add a debrid service account (opens the sign-in)
        let add = winui::button_light(
            ui,
            r(o, 21.0, 225.0, 90.0, 21.0),
            "Add...",
            ButtonKind::Normal,
            false,
        )
        .clicked();
        let kind = |on: bool| {
            if on {
                ButtonKind::Normal
            } else {
                ButtonKind::Disabled
            }
        };
        let remove = winui::button_light(
            ui,
            r(o, 117.0, 225.0, 90.0, 21.0),
            "Remove",
            kind(sel.is_some()),
            false,
        )
        .clicked()
            || del_key;
        // i18n: button (short): move the account up the list (accounts are asked in the list's order)
        let up = winui::button_light(
            ui,
            r(o, 213.0, 225.0, 90.0, 21.0),
            "Up",
            kind(sel.is_some_and(|i| i > 0)),
            false,
        )
        .clicked();
        // i18n: button (short): move the account down the list
        let down = winui::button_light(
            ui,
            r(o, 309.0, 225.0, 95.0, 21.0),
            "Down",
            kind(sel.is_some_and(|i| i + 1 < rows.len())),
            false,
        )
        .clicked();
        if add {
            self.sub = Some(Sub::Account(AccountEdit::default()));
        }
        if let Some(i) = sel {
            let list = &mut self.s.debrid_accounts;
            if remove {
                list.remove(i);
                self.account_rows.selected = None;
            } else if up && i > 0 {
                list.swap(i, i - 1);
                self.account_rows.selected = Some(i - 1);
            } else if down && i + 1 < list.len() {
                list.swap(i, i + 1);
                self.account_rows.selected = Some(i + 1);
            }
        }
        // Experimental until each service is confirmed with a real account (#44).
        let p = ui.painter().clone();
        let note = crate::i18n::t(
            // i18n: Options → Accounts: a note that the debrid services' support (Real-Debrid, AllDebrid, Premiumize) is new and not yet tried with real paid accounts
            "Experimental: built from the services' public API documentation, not yet confirmed with real accounts.",
        );
        let x = winui::note_mark(
            ui,
            &p,
            o.x + 21.0,
            o.y + 256.0,
            Some(crate::icons::Mark::Warn),
        );
        winui::paragraph(
            &p,
            x,
            o.y + 256.0,
            note,
            crate::theme::colors().warning,
            o.x + 404.0,
            14.0,
        );
        winui::checkbox_light(
            ui,
            o + vec2(21.0, 302.0),
            &mut self.s.debrid_on,
            // i18n: Options → Accounts: checkbox: links of the file hosts these services support are downloaded through the accounts
            "Download supported file-host links through these accounts",
            true,
        );
        winui::checkbox_light(
            ui,
            o + vec2(21.0, 324.0),
            &mut self.s.debrid_torrents,
            // i18n: Options → Accounts: checkbox: magnet links and .torrent files go to the first account's service, which downloads them; MDM then downloads the files from it (no connections to peers)
            "Send torrents and magnet links to the first account instead of to peers",
            self.s.debrid_on,
        );
        let p = ui.painter().clone();
        let lines = winui::paragraph(
            &p,
            o.x + 21.0,
            o.y + 358.0,
            // i18n: Options → Accounts: what these accounts are, and the services' rule against sharing
            crate::i18n::t(
                "A debrid service downloads a file host's link with your own paid account and gives MDM a direct link. Use only your own account: sharing an account or its links breaks the services' terms and can get it suspended. Downloads the browser already started stay as they are.",
            ),
            LIGHT_TEXT(),
            o.x + 404.0,
            14.0,
        );
        // Where the sign-ins are kept (#44, secrets.rs); the list is two rows shorter for it.
        let kept = vault.kept();
        if kept == crate::secrets::Kept::Looking {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(200));
        }
        if let Some(text) = kept_text(kept) {
            winui::paragraph(
                &p,
                o.x + 21.0,
                o.y + 358.0 + lines as f32 * 14.0 + 6.0,
                crate::i18n::t(text),
                LIGHT_TEXT(),
                o.x + 404.0,
                14.0,
            );
        }
    }

    fn logins(&mut self, ui: &mut Ui, o: Pos2) {
        header(
            ui,
            o,
            Icon::PageLogins,
            "User names and passwords for servers/sites",
            true,
            117.0,
            63.0,
            399.0,
        );
        let rows: Vec<Vec<String>> = self
            .s
            .site_logins
            .iter()
            .map(|(site, user, pass)| vec![site.clone(), user.clone(), password_shown(pass)])
            .collect();
        // The list leaves the page's foot to Cookies for video sites (#229).
        // Named for screen readers by the page's title (#1407).
        self.login_rows.name = crate::i18n::t("User names and passwords for servers/sites");
        let (dbl, del_key) = report(
            ui,
            o,
            r(o, 21.0, 93.0, 383.0, 120.0),
            &[
                // i18n: column title: the site (and path) a login is for
                (crate::i18n::mark("Site/path"), 262.0),
                // i18n: column title: the user name
                (crate::i18n::mark("User"), 332.0),
                (crate::i18n::mark("Password"), 387.0),
            ],
            &rows,
            &mut self.login_rows,
            false,
            "opt-logins",
        );
        let sel = self.login_rows.selected.filter(|i| *i < rows.len());
        // As wide as their labels in this language (#192), under the list (it ends at 404).
        let [new_at, edit_at, remove_at] = winui::button_row_from_left(
            &ui.painter().clone(),
            &[
                ("New", 31.0, 73.0),
                ("Edit", 125.0, 73.0),
                ("Remove", 220.0, 73.0),
            ],
            21.0,
            404.0,
            140.0,
        )[..] else {
            unreachable!("three buttons")
        };
        let new = winui::button_light(
            ui,
            r(o, new_at.0, 221.0, new_at.1, 21.0),
            // i18n: button: create a new item
            "New",
            ButtonKind::Normal,
            false,
        )
        .clicked();
        let kind = if sel.is_some() {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        };
        let edit =
            // i18n: verb: edit the item
            winui::button_light(ui, r(o, edit_at.0, 221.0, edit_at.1, 21.0), "Edit", kind, false).clicked();
        // i18n: verb: remove the item
        let remove = winui::button_light(
            ui,
            r(o, remove_at.0, 221.0, remove_at.1, 21.0),
            "Remove",
            kind,
            false,
        )
        .clicked()
            || del_key;
        if new {
            self.sub = Some(Sub::Login(
                None,
                String::new(),
                String::new(),
                String::new(),
            ));
        }
        if let Some(i) = sel {
            if remove {
                self.s.site_logins.remove(i);
                self.login_rows.selected = None;
            } else if edit || dbl {
                let (site, user, pass) = self.s.site_logins[i].clone();
                self.sub = Some(Sub::Login(Some(i), site, user, pass));
            }
        }
        // Not on Android: a browser's cookies are in its own app's storage, which no other app
        // can read.
        if !cfg!(target_os = "android") {
            self.video_cookies(ui, o);
        }
    }

    /// Sites Logins → Cookies for video sites (#229): Off, the browser whose cookies yt-dlp
    /// reads on this computer (`--cookies-from-browser`) when the extension passed none, and its
    /// profile (a name, or a folder: a Chromium fork's), or a cookie file of the person's own
    /// (#2691, [`mdm_tools::cookiefile`]).
    fn video_cookies(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        // i18n: Options → Sites Logins: group box title: yt-dlp signs in to video sites with a browser's cookies
        group(ui, o, 16.0, 250.0, 392.0, 150.0, "Cookies for video sites");
        let browsers = mdm_tools::proc::cookie_browsers();
        let at = self.cookie_browser.min(browsers.len() - 1);
        let from_file = self.s.video_cookies == crate::settings::VIDEO_COOKIES_FILE;
        let on = !self.s.video_cookies.is_empty() && !from_file;
        // i18n: Options → Sites Logins → Cookies for video sites: the tooltip of its choices
        let tip = crate::i18n::t(
            "yt-dlp signs in to video sites with this browser's cookies, read from its files on this computer only. Used when the browser's extension didn't pass the page's own: a pasted address, a playlist.",
        );
        // i18n: Options → Sites Logins → Cookies for video sites → From a file: the tooltip of the choice and of its box
        let file_tip = crate::i18n::t(
            "A cookie file you exported from your browser (cookies.txt, or a JSON export). MDM only reads it, again each time, and gives each video's site only that site's cookies. Used when the browser's extension didn't pass the page's own.",
        );
        // i18n: Options → Sites Logins → Cookies for video sites: don't read any browser's cookies (the default)
        let off = winui::radio_light(ui, o + vec2(30.0, 268.0), !on && !from_file, "Off", true)
            .on_hover_text(tip);
        let from = winui::radio_light_until(
            ui,
            o + vec2(30.0, 294.0),
            on,
            // i18n: Options → Sites Logins → Cookies for video sites: read the cookies of the browser chosen in the list after it
            "From browser:",
            true,
            Some(194.0),
        )
        .on_hover_text(tip);
        let file = winui::radio_light_until(
            ui,
            o + vec2(30.0, 346.0),
            from_file,
            // i18n: Options → Sites Logins → Cookies for video sites: read the cookies of the file named in the box after it
            "From a file:",
            true,
            Some(194.0),
        )
        .on_hover_text(file_tip);
        let choose = |s: &mut Settings, i: usize| s.video_cookies = browsers[i].to_owned();
        let choose_file =
            |s: &mut Settings| s.video_cookies = crate::settings::VIDEO_COOKIES_FILE.to_owned();
        match winui::radio_keys(ui, &[off.clone(), from.clone(), file.clone()]) {
            Some(0) => self.s.video_cookies.clear(),
            Some(1) => choose(&mut self.s, at),
            Some(_) => choose_file(&mut self.s),
            None if off.clicked() => self.s.video_cookies.clear(),
            None if from.clicked() => choose(&mut self.s, at),
            None if file.clicked() => choose_file(&mut self.s),
            None => {}
        }
        let from_file = self.s.video_cookies == crate::settings::VIDEO_COOKIES_FILE;
        let on = !self.s.video_cookies.is_empty() && !from_file;
        let names: Vec<&str> = browsers
            .iter()
            .map(|b| crate::videodlg::browser_label(b))
            .collect();
        // Each browser's logo, as in General's list and the extension's window (#2008).
        let logos: Vec<winui::ItemIcon> = browsers
            .iter()
            .map(|b| winui::ItemIcon::Browser(crate::browsericons::Browser::of_cookie_id(b)))
            .collect();
        if let Some(i) = winui::combo_light_icons(
            ui,
            r(o, 200.0, 291.0, 192.0, 21.0),
            &names,
            &logos,
            at,
            on,
            "opt-cookie-browser",
        ) {
            self.cookie_browser = i;
            self.cookie_browser_chosen = true;
            choose(&mut self.s, i);
        }
        // The profile: a name (Firefox's, "Profile 1") or a folder; empty, the last one used.
        let ink = if on { LIGHT_TEXT() } else { LIGHT_DISABLED() };
        // i18n: Options → Sites Logins → Cookies for video sites: label before the browser profile's name or folder (may stay empty)
        let label = crate::i18n::t("Profile (optional):");
        let (rect, cut) =
            winui::text_right_within(&p, o.x + 194.0, o.y + 334.0, label, ink, o.x + 30.0);
        if cut {
            winui::full_on_hover(ui, rect, "cookie-profile", label);
        }
        winui::edit_light_on(
            ui,
            r(o, 200.0, 318.0, 160.0, 23.0),
            &mut self.s.video_cookies_profile,
            on,
            false,
            LIGHT_PAGE(),
        )
        .on_hover_text(crate::i18n::t(
            // i18n: Options → Sites Logins → Cookies for video sites: the tooltip of the profile box
            "A profile's name or its folder. Empty: the profile used last. For a browser built on Chromium that isn't listed (Helium, Thorium...), choose Chromium and its profile's folder.",
        ));
        // i18n: Options → Sites Logins → Cookies for video sites: the title of the window, and the tooltip of the button, that pick a browser profile's folder
        let pick_title = crate::i18n::t("Choose the profile's folder");
        let kind = if on {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        };
        if winui::button_light(ui, r(o, 365.0, 319.0, 27.0, 21.0), "...", kind, false)
            .on_hover_text(pick_title)
            .clicked()
        {
            let title = pick_title.to_owned();
            winui::start_pick(ui.ctx(), "options-cookie-profile", move || {
                crate::winui::file_dialog(&title).pick_folder()
            });
        }
        if let Some(dir) = winui::picked(ui.ctx(), "options-cookie-profile") {
            self.s.video_cookies_profile = dir.display().to_string();
        }
        // The cookie file: typed, or chosen with "...".
        winui::edit_light_on(
            ui,
            r(o, 200.0, 343.0, 160.0, 23.0),
            &mut self.s.video_cookies_file,
            from_file,
            false,
            LIGHT_PAGE(),
        )
        .on_hover_text(file_tip);
        // i18n: Options → Sites Logins → Cookies for video sites → From a file: the title of the window, and the tooltip of the button, that pick the cookie file
        let file_title = crate::i18n::t("Choose the cookie file");
        let file_kind = if from_file {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        };
        if winui::button_light(ui, r(o, 365.0, 344.0, 27.0, 21.0), "...", file_kind, false)
            .on_hover_text(file_title)
            .clicked()
        {
            let title = file_title.to_owned();
            // i18n: Options → Sites Logins → Cookies for video sites → From a file: the file type in its window
            let kinds = crate::i18n::t("Cookie files").to_owned();
            let all = crate::i18n::t("All files").to_owned();
            winui::start_pick(ui.ctx(), "options-cookie-file", move || {
                crate::winui::file_dialog(&title)
                    .add_filter(kinds, &["txt", "json"])
                    .add_filter(all, &["*"])
                    .pick_file()
            });
        }
        if let Some(path) = winui::picked(ui.ctx(), "options-cookie-file") {
            self.s.video_cookies_file = path.display().to_string();
        }
        // What to expect: Chrome-family browsers on Windows lock their cookies (Chrome 127 and
        // later's app-bound encryption); yt-dlp says so when it meets it, Options says so first.
        let chromium = on && !matches!(self.s.video_cookies.as_str(), "firefox" | "safari");
        // Whether the file is there isn't looked at here: the window never waits on the disk.
        let no_file = from_file && self.s.video_cookies_file.trim().is_empty();
        let (note, ink) = if no_file {
            (
                // i18n: Options → Sites Logins → Cookies for video sites: From a file chosen, no file named yet
                crate::i18n::t("Choose the cookie file: until then, no cookies are used."),
                winui::ERROR(),
            )
        } else if cfg!(windows) && chromium {
            (
                // i18n: Options → Sites Logins → Cookies for video sites, a Chrome-like browser chosen on Windows
                crate::i18n::t(
                    "On Windows, Chrome, Edge and Brave may lock their cookies. Firefox works.",
                ),
                winui::ERROR(),
            )
        } else {
            (
                // i18n: Options → Sites Logins → Cookies for video sites: a note under the choices
                crate::i18n::t("Read on this computer only, and sent only to the video's site."),
                LIGHT_DISABLED(),
            )
        };
        // Three lines at most: the room above the check box below (a longer language's note is
        // cut with "..." and shown whole on hover, never drawn over it). The warning starts with
        // its mark (#2008).
        let x = winui::note_mark(
            ui,
            &p,
            o.x + 30.0,
            o.y + 372.0,
            crate::icons::Mark::of_ink(ink),
        );
        winui::paragraph_until(
            ui,
            &p,
            x,
            o.y + 372.0,
            note,
            ink,
            o.x + 400.0,
            o.y + 410.0,
            13.0,
        );
        winui::checkbox_light(
            ui,
            o + vec2(22.0, 414.0),
            &mut self.s.ytdlp_config,
            // i18n: Options → Sites Logins: checkbox under Cookies for video sites: yt-dlp also reads the person's own yt-dlp config file
            "Use my yt-dlp config file",
            true,
        )
        .on_hover_text(crate::i18n::t(
            // i18n: Options → Sites Logins → Use my yt-dlp config file: its tooltip
            "yt-dlp also reads its own config files (on Windows %APPDATA%\\yt-dlp\\config.txt, on Linux and macOS ~/.config/yt-dlp/config). Most of what MDM chooses, the folder, the name and the quality, still wins, but options there that skip or filter videos apply too.",
        ));
        // Allowed HTTPS certificates (#1964): sites whose certificate the user chose to trust.
        // i18n: Options → Sites Logins: button: opens the list of allowed HTTPS site certificates
        let certs_label = crate::i18n::mark("Certificates...");
        let cw = winui::button_width(&p, certs_label, 103.0).min(200.0);
        let certs_btn = winui::button_light(
            ui,
            r(o, 21.0, 442.0, cw, 21.0),
            certs_label,
            ButtonKind::Normal,
            false,
        );
        let certs_about = crate::i18n::t(
            // i18n: Options → Sites Logins: beside the Certificates... button
            "Sites whose certificate you chose to trust",
        );
        let (rect, cut) = winui::label_into(
            &p,
            o.x + 21.0 + cw + 8.0,
            o.y + 457.0,
            certs_about,
            LIGHT_TEXT(),
            o.x + 404.0,
            o.x + 21.0 + cw + 8.0,
        );
        if cut {
            winui::full_on_hover(ui, rect, "allowed-certs-about", certs_about);
        }
        if certs_btn.clicked() {
            self.sub = Some(Sub::Certs(Default::default()));
        }
    }

    /// Archives (ours, #37): extracting archives when their download completes, what becomes
    /// of them, and Link grabber's ways.
    fn archives(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        // i18n: Options page title: extracting downloaded archives, and Link grabber
        let title = crate::i18n::mark("Archives and Link grabber");
        let w = winui::text_width_font(&p, winui::tahoma_bold(), title);
        header(
            ui,
            o,
            Icon::PageArchives,
            title,
            true,
            406.0 - w,
            61.0,
            406.0,
        );
        let s = &mut self.s;
        // i18n: Options → Archives: group box title
        group(ui, o, 16.0, 92.0, 392.0, 259.0, "Archives");
        winui::checkbox_light(
            ui,
            o + vec2(30.0, 110.0),
            &mut s.extract_auto,
            // i18n: Options → Archives check box (a Link grabber package has its own "Extract when done")
            "Extract archives when their download completes",
            true,
        );
        winui::checkbox_light(
            ui,
            o + vec2(30.0, 134.0),
            &mut s.extract_delete,
            if cfg!(windows) {
                // i18n: Options → Archives check box
                "Then move the archives to the Recycle Bin"
            } else {
                // i18n: Options → Archives check box (Linux and macOS)
                "Then move the archives to the Trash"
            },
            true,
        );
        self.test_row(ui, o, 158.0);
        let s = &mut self.s;
        text(
            &p,
            o.x + 30.0,
            o.y + 188.0,
            // i18n: Options → Archives: a label before the list of where extracted files go
            crate::i18n::t("What an archive holds goes:"),
            LIGHT_TEXT(),
        );
        if let Some(i) = winui::combo_light(
            ui,
            r(o, 30.0, 195.0, 364.0, 21.0),
            &EXTRACT_INTO,
            s.extract_subfolder.min(2) as usize,
            true,
            "opt-extract-into",
        ) {
            s.extract_subfolder = i as u8;
        }
        winui::paragraph(
            &p,
            o.x + 30.0,
            o.y + 236.0,
            crate::i18n::t(
                "ZIP, 7Z, RAR, TAR, GZ and XZ; a split archive (.part1.rar, .7z.001) once\nevery volume is in. A file there already is kept: the new one is numbered.",
            ),
            LIGHT_TEXT(),
            o.x + 400.0,
            13.0,
        );
        // HatchZip only when asked for (in place); without it, 7z and RAR need 7-Zip.
        let hatch = self.hatch_zip.as_ref().filter(|_| s.extract_in_place);
        // The program picked with Use another program..., once it has answered (#1525).
        let checked = self
            .checking_7zip
            .as_ref()
            .and_then(|slot| slot.lock().unwrap().take());
        if let Some((exe, is_7zip)) = checked {
            self.checking_7zip = None;
            self.not_7zip = !is_7zip;
            if is_7zip {
                s.seven_zip_path = exe.display().to_string();
                self.seven_zip = Some(exe);
                self.seven_zip_chosen = true;
                self.own_7zip = None;
            }
        }
        let (rar, ink) = match (hatch, &self.seven_zip) {
            _ if self.not_7zip => (
                // i18n: Options → Archives, in red: the program chosen with "Use another program..." isn't 7-Zip's command line program (an archiver's window was picked instead); 7z.exe is that program's file name
                crate::i18n::t("That isn't 7-Zip's command line program (7z.exe).").to_owned(),
                winui::ERROR(),
            ),
            (Some(path), _) => (
                crate::i18n::fmt(
                    // i18n: Options → Archives, when Extract in place with HatchZip (a program's name) is on: {path} is where its program is
                    crate::i18n::t("7z and RAR archives are extracted by HatchZip ({path})."),
                    &[("path", &crate::i18n::ltr(&path.display().to_string()))],
                ),
                LIGHT_TEXT(),
            ),
            (None, Some(path)) => (
                crate::i18n::fmt(
                    // i18n: Options → Archives: {path} is where 7-Zip's program is
                    crate::i18n::t("7z and RAR archives are extracted by 7-Zip ({path})."),
                    &[("path", &crate::i18n::ltr(&path.display().to_string()))],
                ),
                LIGHT_TEXT(),
            ),
            (None, None) => (
                // i18n: Options → Archives, when 7-Zip isn't installed
                crate::i18n::t(
                    "7z and RAR archives need 7-Zip (7-zip.org), which isn't installed.",
                )
                .to_owned(),
                winui::ERROR(),
            ),
        };
        winui::fit(
            ui,
            &p,
            o.x + 30.0,
            o.y + 282.0,
            &rar,
            ink,
            o.x + 400.0,
            "opt-rar-tool",
        );
        let has_hatchzip = self.hatch_zip.is_some();
        // Not on Android, where the APK's own 7-Zip extracts them: no other program an app may run.
        // Its caption is long in some languages: it ends inside the group box, whole on hover.
        if !cfg!(target_os = "android") {
            winui::checkbox_light_until(
                ui,
                o + vec2(30.0, 300.0),
                &mut s.extract_in_place,
                if has_hatchzip {
                    // i18n: Options → Archives check box: HatchZip (a program's name) removes the archive while extracting it, so only the extracted files need disk space
                    "Extract in place with HatchZip: only the files need room"
                } else {
                    // i18n: Options → Archives check box, greyed: HatchZip (a program's name, hatchzip.dev its site) isn't installed
                    "Extract in place with HatchZip (hatchzip.dev, not installed)"
                },
                has_hatchzip,
                Some(o.x + 402.0),
            );
        }
        // The passwords tried on an encrypted archive before it is asked (#37).
        let (pw_x, pw_w) = winui::button_row_from_left(
            &p,
            &[("Archive passwords...", 30.0, 150.0)],
            0.0,
            389.0,
            300.0,
        )[0];
        // i18n: Options → Archives: button: edit the list of passwords tried on encrypted archives
        if winui::button_light(
            ui,
            r(o, pw_x, 320.0, pw_w, 21.0),
            "Archive passwords...",
            ButtonKind::Normal,
            false,
        )
        .clicked()
        {
            self.sub = Some(Sub::Passwords(s.archive_passwords.clone()));
        }
        // Another 7-Zip than the one found (PeaZip's own, a portable copy), or back to the one
        // found (#1525), at the row's end.
        let own = !s.seven_zip_path.is_empty();
        let tool_label = if own {
            // i18n: Options → Archives: button, shown once a 7-Zip program was chosen with "Use another program...": go back to the 7-Zip MDM finds on the computer by itself
            crate::i18n::mark("Find 7-Zip automatically")
        } else {
            // i18n: Options → Archives: button: pick the 7-Zip command line program to extract 7z and RAR archives with (PeaZip's own 7z.exe, a portable copy), instead of the one MDM finds
            crate::i18n::mark("Use another program...")
        };
        let (tool_x, tool_w) =
            winui::buttons_to_right(&p, 394.0, 0.0, &[(tool_label, 150.0)], 200.0)[0];
        // Not on Android either: Android runs no program an app saved itself.
        if !cfg!(target_os = "android")
            && winui::button_light(
                ui,
                r(o, tool_x, 320.0, tool_w, 21.0),
                tool_label,
                if self.checking_7zip.is_some() {
                    ButtonKind::Disabled
                } else {
                    ButtonKind::Normal
                },
                false,
            )
            .clicked()
        {
            self.not_7zip = false;
            if own {
                s.seven_zip_path.clear();
                self.seven_zip_chosen = true;
                // Looked for along the PATH beside the window's thread (#1292).
                let (tx, rx) = std::sync::mpsc::channel();
                crate::launch::spawn("options: 7-Zip", move || {
                    let _ = tx.send(crate::extractq::seven_zip_for(""));
                });
                self.own_7zip = Some(rx);
            } else {
                // i18n: file picker title; {name} = the program to choose (yt-dlp, ffmpeg, 7-Zip)
                let title = crate::i18n::fmt(crate::i18n::t("Choose {name}"), &[("name", "7-Zip")]);
                winui::start_pick(ui.ctx(), "options-7zip", move || {
                    crate::winui::file_dialog(&title).pick_file()
                });
            }
        }
        if let Some(exe) = winui::picked(ui.ctx(), "options-7zip") {
            let slot: Checked7zip = Default::default();
            let (out, wake) = (slot.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let is_7zip = crate::extractq::is_7zip(&exe);
                *out.lock().unwrap() = Some((exe, is_7zip));
                wake.request_repaint();
            });
            self.checking_7zip = Some(slot);
        }
        let saved = s.archive_password_list().len() as u64;
        if saved > 0 {
            winui::fit(
                ui,
                &p,
                o.x + pw_x + pw_w + 10.0,
                o.y + 336.0,
                // i18n: Options → Archives: beside the Archive passwords button: how many are saved
                &crate::i18n::tn(saved, "{n} saved", "{n} saved"),
                LIGHT_DISABLED(),
                o.x + tool_x - 8.0,
                "opt-passwords-saved",
            );
        }
        // i18n: Options → Archives: group box title
        group(ui, o, 16.0, 351.0, 392.0, 116.0, "Link grabber");
        winui::checkbox_light(
            ui,
            o + vec2(30.0, 367.0),
            &mut s.grabber_check,
            // i18n: Options → Archives → Link grabber check box (IDM's Download all links looks every link up)
            "Look links up when they arrive (name, size, online)",
            true,
        );
        winui::checkbox_light(
            ui,
            o + vec2(30.0, 389.0),
            &mut s.grabber_hide_pages,
            "Hide web pages",
            true,
        );
        winui::checkbox_light(
            ui,
            o + vec2(30.0, 411.0),
            &mut s.cnl_on,
            // i18n: Options → Archives → Link grabber check box: Click'n'Load, a link site's button that sends its links to a program on this computer (port 9666, as JDownloader)
            "Accept Click'n'Load from web pages (port 9666)",
            true,
        );
        self.folder_row(ui, o, 434.0);
    }

    /// Archives → Link grabber → "Folders: {depth} levels deep, types: {types}" (#1774): the
    /// number box and the types box in the translation's order, the types box as wide as the
    /// line leaves room for; the boxes' tops at `y`.
    fn folder_row(&mut self, ui: &mut Ui, o: Pos2, y: f32) {
        let p = ui.painter().clone();
        let sentence = crate::i18n::t(FOLDER_SENTENCE);
        let line = winui::SentenceLine {
            lead: winui::Lead::Left(o.x + 30.0),
            lead_baseline: o.y + y + 14.0,
            boxes: o + vec2(30.0, y),
            gap: 6.0,
            baseline: o.y + y + 14.0,
        };
        // The line laid out with an empty types box first: the box takes the room left before
        // the group's edge, at least enough for a few types.
        let width = |s: &str| winui::text_width(&p, s);
        let (texts, rects) = winui::sentence_layout(
            sentence,
            &[line],
            &[("depth", vec2(54.0, 21.0)), ("types", vec2(0.0, 21.0))],
            width,
            o.x + 6.0,
        );
        let end = texts
            .iter()
            .map(|(x, _, s)| x + width(s))
            .chain(rects.iter().map(|r| r.right()))
            .fold(o.x + 30.0, f32::max);
        let types_w = (o.x + 394.0 - end).clamp(70.0, 220.0);
        let boxes = winui::sentence(
            ui,
            &p,
            sentence,
            &[line],
            &[("depth", vec2(54.0, 21.0)), ("types", vec2(types_w, 21.0))],
            |p, x, baseline, s| {
                winui::label(p, x, baseline, s, true);
            },
        );
        let names = winui::sentence_names(sentence, &["depth", "types"]);
        let depth = winui::spin_box(
            ui,
            boxes[0],
            &mut self.folder_depth,
            0,
            u64::from(mdm_engine::folder::MAX_DEPTH),
            true,
            "opt-folder-depth",
        );
        winui::name(&depth, &names[0]);
        let types = winui::edit_light(ui, boxes[1], &mut self.s.grabber_types, true, false)
            .on_hover_text(crate::i18n::t(
                // i18n: Options → Archives → Link grabber: the hover tip of the types box in "Folders: {depth} levels deep, types: {types}": only a folder's files of these types go into Link grabber; written as the File types page writes them
                "Only a folder's files of these types, written as on the File types page (ISO ZIP R0*). Empty: every type.",
            ));
        winui::name(&types, &names[1]);
    }

    /// Archives → "Test archives when their download completes, up to {gb} GB" (#1661): the check
    /// box's caption is the sentence's words before its number box, the unit after it, as the
    /// translation places them; at `y` (the glyph's top).
    fn test_row(&mut self, ui: &mut Ui, o: Pos2, y: f32) {
        let p = ui.painter().clone();
        let sentence = crate::i18n::t(TEST_SENTENCE);
        let pieces = winui::sentence_pieces(sentence, &["gb"]);
        let row = pieces.first().cloned().unwrap_or_default();
        let at = row.iter().position(|p| *p == winui::Piece::Slot("gb"));
        let text_of = |pieces: &[winui::Piece]| {
            pieces
                .iter()
                .filter_map(|p| match p {
                    winui::Piece::Text(t) => Some(*t),
                    winui::Piece::Slot(_) => None,
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        let (lead, tail) = match at {
            Some(i) => (text_of(&row[..i]), text_of(&row[i + 1..])),
            None => (text_of(&row), String::new()),
        };
        const BOX_W: f32 = 54.0;
        let tail_w = winui::text_width(&p, &tail).ceil();
        // The caption ends before the box, the box and its unit before the group's edge.
        let room_end = 394.0 - tail_w - 6.0 - BOX_W - 6.0;
        let box_x = (winui::checkbox_caption_end(&p, 30.0, &lead).ceil() + 6.0).min(room_end + 6.0);
        winui::checkbox_light_until(
            ui,
            o + vec2(30.0, y),
            &mut self.s.test_archives,
            &lead,
            true,
            Some(o.x + room_end),
        );
        let on = self.s.test_archives;
        let gb = winui::spin_box(
            ui,
            r(o, box_x, y - 4.0, BOX_W, 21.0),
            &mut self.test_gb,
            1,
            u64::from(TEST_GB_MAX),
            on,
            "opt-test-gb",
        );
        winui::name(&gb, &winui::sentence_names(sentence, &["gb"])[0]);
        if !tail.is_empty() {
            text(
                &p,
                o.x + box_x + BOX_W + 6.0,
                o.y + y + 10.0,
                &tail,
                if on { LIGHT_TEXT() } else { LIGHT_DISABLED() },
            );
        }
    }

    /// Regional (ours): how dates and times are written in the list and the Scheduler, as the
    /// system's region writes them or the user's own way.
    fn regional(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        header(
            ui,
            o,
            Icon::PageRegional,
            "Dates and times",
            true,
            302.0,
            61.0,
            406.0,
        );
        let reg = &mut self.s.regional;
        group(ui, o, 16.0, 92.0, 392.0, 222.0, "Write dates and times");
        let system = winui::radio_light(
            ui,
            o + vec2(30.0, 112.0),
            !reg.custom,
            "As the system's region writes them",
            true,
        );
        let own = winui::radio_light(ui, o + vec2(30.0, 140.0), reg.custom, "My own way:", true);
        match winui::radio_keys(ui, &[system.clone(), own.clone()]) {
            Some(i) => reg.custom = i == 1,
            None if system.clicked() => reg.custom = false,
            None if own.clicked() => reg.custom = true,
            None => {}
        }
        let on = reg.custom;
        // Each choice: its label right-aligned before its box.
        let row = |ui: &mut Ui, y: f32, label: &str, items: &[&str], at: usize, id: &str| {
            let label = crate::i18n::t(label);
            let color = if on { LIGHT_TEXT() } else { LIGHT_DISABLED() };
            let (rect, cut) =
                winui::text_right_within(&p, o.x + 186.0, o.y + y + 15.0, label, color, o.x + 48.0);
            if cut {
                winui::full_on_hover(ui, rect, ("regional-label", y as i32), label);
            }
            winui::combo_light(ui, r(o, 192.0, y, 200.0, 21.0), items, at, on, id)
        };
        let orders = [
            // i18n: a date's order: day first (30/10/2026)
            crate::i18n::mark("Day, month, year"),
            // i18n: a date's order: month first (10/30/2026)
            crate::i18n::mark("Month, day, year"),
            // i18n: a date's order: year first (2026-10-30)
            crate::i18n::mark("Year, month, day"),
        ];
        let order_at = match reg.order {
            DateOrder::Dmy => 0,
            DateOrder::Mdy => 1,
            DateOrder::Ymd => 2,
        };
        // i18n: label before the choice of a date's order
        if let Some(i) = row(
            ui,
            168.0,
            crate::i18n::mark("Date order:"),
            &orders,
            order_at,
            "regional-order",
        ) {
            reg.order = [DateOrder::Dmy, DateOrder::Mdy, DateOrder::Ymd][i];
        }
        let clocks = [
            // i18n: a 12-hour clock, with an example
            crate::i18n::mark("12-hour (9:41 PM)"),
            // i18n: a 24-hour clock, with an example
            crate::i18n::mark("24-hour (21:41)"),
        ];
        // i18n: label before the choice of a 12- or 24-hour clock
        if let Some(i) = row(
            ui,
            198.0,
            crate::i18n::mark("Clock:"),
            &clocks,
            reg.clock24 as usize,
            "regional-clock",
        ) {
            reg.clock24 = i == 1;
        }
        let days = [
            crate::i18n::mark("Sunday"),
            crate::i18n::mark("Monday"),
            crate::i18n::mark("Saturday"),
        ];
        let day_at = match reg.week_start {
            1 => 1,
            6 => 2,
            _ => 0,
        };
        // i18n: label before the choice of the week's first day (in the Scheduler's calendar)
        if let Some(i) = row(
            ui,
            228.0,
            crate::i18n::mark("First day of the week:"),
            &days,
            day_at,
            "regional-week",
        ) {
            reg.week_start = [0, 1, 6][i];
        }
        // What it looks like, now.
        let now = crate::clock::now().naive_local();
        let sample = crate::regional::format_with(crate::regional::effective(reg), now);
        // i18n: label before an example date and time written the chosen way
        let label = crate::i18n::t("Example:");
        text(&p, o.x + 48.0, o.y + 268.0, label, LIGHT_TEXT());
        let lw = winui::text_width(&p, label);
        winui::text_in_window(
            ui,
            &p,
            o.x + 48.0 + lw + 8.0,
            o.y + 268.0,
            &crate::i18n::ltr(&sample),
            LIGHT_TEXT(),
        );
        // i18n: a note under the date and time choices
        winui::text_in_window(
            ui,
            &p,
            o.x + 30.0,
            o.y + 294.0,
            crate::i18n::t("Used by the list of downloads and the Scheduler."),
            LIGHT_DISABLED(),
        );
        // #2674: speeds as internet lines are sold (Mbit/s), everywhere a speed shows.
        winui::checkbox_light(
            ui,
            o + vec2(24.0, 326.0),
            &mut self.s.speed_bits,
            // i18n: checkbox, Options → Regional: every download speed shown (the list, the progress window, the tray) in Kbit/s, Mbit/s or Gbit/s instead of KB/sec and MB/sec; sizes and speed limits stay in bytes
            "Show download speeds in bits per second (Mbit/s)",
            true,
        );
        self.sound_language(ui, o);
    }

    /// Regional → the language videos' sound comes in when they have several (#1961: YouTube's
    /// dubbed tracks): each video's original (the default) or a language, for every video
    /// looked up and every playlist; a video without that language comes with its original.
    fn sound_language(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        // i18n: Options → Regional: group box title: the language of a video's sound, for videos that come with several (dubbed ones)
        group(ui, o, 16.0, 354.0, 392.0, 110.0, "Videos' sound");
        let codes = crate::videodlg::sound_language_choices(&self.s.video_sound_language);
        let names: Vec<String> = std::iter::once(
            // i18n: Options → Regional → Videos' sound: the first choice, each video's own sound (the language it was made in), the default
            crate::i18n::t("Each video's original").to_owned(),
        )
        .chain(
            codes
                .iter()
                .map(|c| crate::videodlg::sound_language_name(c, false)),
        )
        .collect();
        let items: Vec<&str> = names.iter().map(String::as_str).collect();
        let at = codes
            .iter()
            .position(|c| c.eq_ignore_ascii_case(self.s.video_sound_language.trim()))
            .map_or(0, |i| i + 1);
        // i18n: Options → Regional → Videos' sound: label before the list of languages
        let label = crate::i18n::t("Sound language:");
        let (rect, cut) = winui::text_right_within(
            &p,
            o.x + 186.0,
            o.y + 389.0,
            label,
            LIGHT_TEXT(),
            o.x + 30.0,
        );
        if cut {
            winui::full_on_hover(ui, rect, "sound-language-label", label);
        }
        if let Some(i) = winui::combo_light(
            ui,
            r(o, 192.0, 374.0, 200.0, 21.0),
            &items,
            at,
            true,
            "opt-sound-language",
        ) {
            self.s.video_sound_language = match i {
                0 => String::new(),
                i => codes[i - 1].clone(),
            };
        }
        winui::paragraph_until(
            ui,
            &p,
            o.x + 30.0,
            o.y + 418.0,
            // i18n: Options → Regional → Videos' sound: a note under the language list
            crate::i18n::t(
                "For videos whose sound comes in several languages (dubbed ones), and playlists. A video without it keeps its original sound.",
            ),
            LIGHT_DISABLED(),
            o.x + 400.0,
            o.y + 458.0,
            13.0,
        );
    }

    fn sounds(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        header(
            ui,
            o,
            Icon::PageSounds,
            "Sound settings",
            true,
            304.0,
            61.0,
            406.0,
        );
        group(
            ui,
            o,
            25.0,
            102.0,
            383.0,
            299.0,
            "Select sounds for Mister Download Manager events",
        );
        let list_on_screen = r(o, 33.0, 112.0, 366.0, 250.0);
        list_frame(&p, list_on_screen);
        let list = winui::rect(list_on_screen);
        let head_y = list.top() + 1.0;
        let file_name = |file: &str| {
            std::path::Path::new(file)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        // The shared table's header (columns.rs, #3000): Event, then Sound file.
        let titles = [
            // The column titles: the event a sound plays for, and its file.
            crate::i18n::t("Event"),
            crate::i18n::t("Sound file"),
        ];
        let head = Rect::from_min_max(
            pos2(list.left() + 1.0, head_y),
            pos2(list.right() - 1.0, head_y + 24.0),
        );
        let event_w = o.x + 225.0 - head.left();
        let cols = crate::columns::Table {
            key: "opt-sounds",
            head,
            titles: &titles,
            defaults: &[event_w, head.right() - head.left() - event_w],
        }
        .show(ui, |c| {
            if c == 0 {
                let events: Vec<&str> = SOUND_EVENTS.iter().map(|e| crate::i18n::t(e)).collect();
                // After its box.
                crate::columns::fit_texts(&p, titles[0], 23.0, events)
            } else {
                let names: Vec<String> = self.s.sounds.iter().map(|(_, f)| file_name(f)).collect();
                crate::columns::fit_texts(&p, titles[1], 7.0, names.iter().map(String::as_str))
            }
        });
        let ((x0, x1), (y0, y1)) = (cols[0], cols[1]);
        // The events: the shared row list under the header (its frame on the list's). Space
        // ticks one, a double-click or Enter chooses its file, Delete clears it.
        let body = Rect::from_min_max(
            pos2(list.left() + 1.0, head_y + 25.0),
            pos2(list.right() - 1.0, list.bottom() - 1.0),
        );
        let grid = winui::GRID();
        let sounds = &mut self.s.sounds;
        self.sound_rows.name = crate::i18n::t("Sounds");
        let ev = winui::row_list(
            ui,
            "sounds",
            winui::rect(body.expand(1.0)),
            SOUND_EVENTS.len(),
            17.0,
            &mut self.sound_rows,
            |ui, clip, i, row, look| {
                let top = row.top();
                fill(clip, row.left(), top + 16.0, row.right(), top + 16.0, grid);
                fill(clip, x1 + 1.0, top, x1 + 1.0, top + 16.0, grid);
                let (on, file) = &mut sounds[i];
                let event = crate::i18n::t(SOUND_EVENTS[i]);
                look.name = event.to_owned();
                winui::row_check(ui, clip, pos2(x0 + 5.0, top + 2.0), on, event, ("sound", i));
                // Each cut to its own column.
                let cell = |a: f32, b: f32| {
                    clip.with_clip_rect(
                        winui::rect(Rect::from_min_max(pos2(a, top), pos2(b, top + 16.0)))
                            .intersect(clip.clip_rect()),
                    )
                };
                winui::fit(
                    ui,
                    &cell(x0, x1),
                    x0 + 23.0,
                    top + 12.0,
                    event,
                    look.ink,
                    x1 - 3.0,
                    ("sound-event", i),
                );
                let name = file_name(file);
                let drawn = winui::fit(
                    ui,
                    &cell(y0, y1),
                    y0 + 6.0,
                    top + 12.0,
                    &name,
                    look.ink,
                    y1.min(row.right()) - 3.0,
                    ("sound-file", i),
                );
                // The whole path on hover (the name alone says little).
                if !file.is_empty() {
                    winui::copyable(ui, drawn, ("sound-path", i), file, true);
                }
            },
        );
        if let Some(i) = ev.space {
            sounds[i].0 = !sounds[i].0;
        }
        if ev.focused {
            self.sound_rows
                .type_to(ui, "sounds", SOUND_EVENTS.len(), |i| {
                    crate::i18n::t(SOUND_EVENTS[i]).to_owned()
                });
        }
        if let Some(i) = ev.delete {
            sounds[i] = (false, String::new());
        }
        let pick_file = ev.double_clicked.or(ev.entered);
        if pick_file.is_some() {
            winui::take_key(ui, egui::Key::Enter);
        }
        let sel = self.sound_rows.selected;
        let kind = if sel.is_some() {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        };
        // Both as wide as their labels in this language (#192), each around its English centre.
        let browse_at = winui::button_around(&p, "Browse...", 106.0, 73.0, 21.0, 233.0);
        let play_at = winui::button_around(
            &p,
            "Play",
            241.0,
            73.0,
            browse_at.0 + browse_at.1 + 8.0,
            404.0,
        );
        let browse = winui::button_light(
            ui,
            r(o, browse_at.0, 371.0, browse_at.1, 21.0),
            "Browse...",
            kind,
            false,
        )
        .clicked();
        let has_file = sel.is_some_and(|i| !self.s.sounds[i].1.is_empty());
        let play_kind = if has_file {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        };
        let play =
            // i18n: verb: plays the sound
            winui::button_light(ui, r(o, play_at.0, 371.0, play_at.1, 21.0), "Play", play_kind, false)
                .clicked();
        if let Some(i) = sel {
            if browse || pick_file == Some(i) {
                let title = crate::i18n::t(SOUND_EVENTS[i]).to_owned();
                // i18n: the kind of file the Open dialog lists (sound files)
                let kind = crate::i18n::t("Sounds").to_owned();
                winui::start_pick(ui.ctx(), &format!("sound-{i}"), move || {
                    crate::winui::file_dialog(&title)
                        .add_filter(kind, &["wav"])
                        .pick_file()
                });
            }
            if let Some(f) = winui::picked(ui.ctx(), &format!("sound-{i}")) {
                self.s.sounds[i] = (true, f.display().to_string());
            }
            if play && has_file {
                play_sound(&self.s.sounds[i].1);
            }
        }
    }

    // ---- entry dialogs --------------------------------------------------------------------

    /// The computer's adapters, read again every 2 s (Proxy / Socks' adapter, Remote's address).
    fn adapters_now(&mut self) -> Vec<mdm_engine::net::Adapter> {
        let stale = self
            .adapters
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() >= std::time::Duration::from_secs(2));
        if stale {
            self.adapters = Some((std::time::Instant::now(), crate::netwatch::adapters()));
        }
        self.adapters
            .as_ref()
            .map(|(_, a)| a.clone())
            .unwrap_or_default()
    }

    /// Remote's port as typed, or the one saved when it isn't a port MDM takes.
    fn remote_port(&self) -> u16 {
        self.port
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|p| *p >= 1024)
            .unwrap_or(self.from.remote_port)
    }

    /// aria2 RPC's port as typed, or the one saved when it isn't a port MDM takes.
    fn aria2_port(&self) -> u16 {
        self.aria2_port
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|p| *p >= 1024)
            .unwrap_or(self.from.aria2_port)
    }

    /// aria2 RPC's secret as typed; one too short to be safe keeps the saved one (a new one
    /// when none was: the app makes it as the server starts).
    fn aria2_secret(&self) -> String {
        let typed = self.s.aria2_token.trim();
        if typed.chars().count() >= crate::app::aria2::MIN_SECRET
            && !typed.contains(char::is_whitespace)
        {
            typed.to_owned()
        } else {
            self.from.aria2_token.clone()
        }
    }

    /// Whether this draft changes the aria2 RPC (what OK would restart it with): its own
    /// settings, and Remote's Listen on while it takes the local network.
    fn aria2_changed(&self) -> bool {
        let (d, f) = (&self.s, &self.from);
        (d.aria2_on, d.aria2_network, d.aria2_pages) != (f.aria2_on, f.aria2_network, f.aria2_pages)
            || self.aria2_port() != f.aria2_port
            || self.aria2_secret() != f.aria2_token
            || (d.aria2_network && d.remote_listen != f.remote_listen)
    }

    /// The remote control as this draft says (on, address, port).
    fn remote_config(&self) -> mdm_remote::Config {
        let mut s = self.s.clone();
        s.remote_port = self.remote_port();
        crate::remote::config(&s)
    }

    /// Remote → Pair a device...: the remote control starts as the page says (Cancel puts it
    /// back as it was), a new code is shown.
    fn pair(&mut self) {
        let config = self.remote_config();
        if let Some(r) = &self.remote {
            r.apply(config);
            r.start_pairing();
        }
        self.sub = Some(Sub::Pair);
    }

    /// Remote (#141, ours): phones and computers on the local network add and control
    /// downloads from a page MDM serves, once paired with a code shown here.
    fn remote_page(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        // i18n: Options page title: control MDM from a phone or another computer on the local network
        let title = crate::i18n::mark("Remote control");
        let w = winui::text_width_font(&p, winui::tahoma_bold(), title);
        header(ui, o, Icon::PageRemote, title, true, 406.0 - w, 61.0, 406.0);
        let adapters = self.adapters_now();
        winui::checkbox_light(
            ui,
            o + vec2(21.0, 92.0),
            &mut self.s.remote_on,
            // i18n: Options → Remote check box (off by default)
            "Let phones and computers on the local network control MDM",
            true,
        );
        let on = self.s.remote_on;
        let color = if on { LIGHT_TEXT() } else { LIGHT_DISABLED() };
        text(
            &p,
            o.x + 21.0,
            o.y + 131.0,
            // i18n: Options → Remote: label before the choice of the address MDM listens on
            crate::i18n::t("Listen on:"),
            color,
        );
        let chosen = self.s.remote_listen.trim().to_owned();
        let mut values = vec![String::new(), mdm_remote::addrs::THIS_COMPUTER.to_owned()];
        let mut labels = vec![
            // i18n: Options → Remote → Listen on: the default: each of the computer's private local network addresses (never one the internet reaches)
            crate::i18n::t("Every local network address").to_owned(),
            // i18n: Options → Remote → Listen on: only programs on this computer can connect (127.0.0.1)
            crate::i18n::t("This computer only (127.0.0.1)").to_owned(),
        ];
        for a in &adapters {
            for ip in
                a.v4.iter()
                    .map(|v| v.to_string())
                    .chain(a.v6.iter().map(|v| v.to_string()))
            {
                labels.push(format!("{} \u{2014} {ip}", a.name));
                values.push(ip);
            }
        }
        if !values.contains(&chosen) {
            labels.push(crate::i18n::fmt(
                crate::i18n::t("{adapter} (not connected)"),
                &[("adapter", &chosen)],
            ));
            values.push(chosen.clone());
        }
        let at = values.iter().position(|v| *v == chosen).unwrap_or(0);
        let shown: Vec<&str> = labels.iter().map(String::as_str).collect();
        if let Some(i) = winui::combo_light(
            ui,
            r(o, 130.0, 118.0, 278.0, 21.0),
            &shown,
            at,
            on,
            "opt-remote-at",
        ) {
            self.s.remote_listen = values[i].clone();
        }
        // i18n: Options → Remote: label before the port number box
        text(&p, o.x + 21.0, o.y + 159.0, crate::i18n::t("Port:"), color);
        winui::spin_box(
            ui,
            r(o, 130.0, 146.0, 80.0, 21.0),
            &mut self.port,
            1024,
            65535,
            on,
            "opt-remote-port",
        );
        // What it does now: as saved, or what OK changes.
        group(ui, o, 16.0, 178.0, 392.0, 96.0, "Status");
        let running = self.remote.as_ref().map(|r| r.status());
        let urls = self.remote.as_ref().map(|r| r.urls()).unwrap_or_default();
        let changed = self.remote_config() != crate::remote::config(&self.from);
        use mdm_remote::Status;
        let (line, ok) = match &running {
            _ if changed => (
                // i18n: Options → Remote → Status: the settings were changed; they apply on OK
                crate::i18n::t("The changes apply when you click OK.").to_owned(),
                true,
            ),
            None | Some(Status::Off) => (
                // i18n: Options → Remote → Status: the remote control is off
                crate::i18n::t("Off: nothing on the network can reach MDM.").to_owned(),
                true,
            ),
            Some(Status::Listening(_)) => (
                // i18n: Options → Remote → Status: on; the address follows in a box below
                crate::i18n::t("On. On the phone, open this address:").to_owned(),
                true,
            ),
            Some(Status::NoAddress) => (
                // i18n: Options → Remote → Status: on, but the computer has no local network address now
                crate::i18n::t("No local network now: it starts when the computer joins one.")
                    .to_owned(),
                false,
            ),
            Some(Status::PortInUse(port)) => (
                crate::i18n::fmt(
                    // i18n: Options → Remote → Status: another program uses the port; {port} = its number
                    crate::i18n::t("Port {port} is used by another program: choose another."),
                    &[("port", &port.to_string())],
                ),
                false,
            ),
            Some(Status::Failed(e)) => (
                crate::i18n::fmt(
                    // i18n: Options → Remote → Status: it could not start; {error} = the system's reason
                    crate::i18n::t("It could not start: {error}"),
                    &[("error", e)],
                ),
                false,
            ),
        };
        let ink = if ok {
            LIGHT_TEXT()
        } else {
            crate::theme::colors().error_strong
        };
        let (rect, cut) = winui::label_into(
            &p,
            o.x + 30.0,
            o.y + 207.0,
            &line,
            ink,
            o.x + 400.0,
            o.x + 30.0,
        );
        if cut {
            winui::full_on_hover(ui, rect, "opt-remote-state", &line);
        }
        if !changed && let Some(first) = urls.first() {
            readonly_ltr(ui, r(o, 30.0, 215.0, 364.0, 21.0), first);
        }
        if let Some(fp) = self.remote.as_ref().and_then(|r| r.fingerprint()) {
            let label = crate::i18n::fmt(
                // i18n: Options → Remote → Status: the certificate's fingerprint, which the phone's browser shows when it warns about it; {fingerprint} = hex digits
                crate::i18n::t("Certificate (SHA-256): {fingerprint}"),
                &[("fingerprint", &crate::i18n::ltr(&fp))],
            );
            let (rect, cut) = winui::label_into(
                &p,
                o.x + 30.0,
                o.y + 260.0,
                &label,
                LIGHT_TEXT(),
                o.x + 400.0,
                o.x + 30.0,
            );
            if cut {
                winui::full_on_hover(ui, rect, "opt-remote-cert", &label);
            }
        }
        // The paired devices.
        text(
            &p,
            o.x + 21.0,
            o.y + 296.0,
            // i18n: Options → Remote: label above the list of paired phones and computers
            crate::i18n::t("Paired devices:"),
            LIGHT_TEXT(),
        );
        let devices = self
            .remote
            .as_ref()
            .map(|r| r.devices())
            .unwrap_or_default();
        let when = |secs: i64| {
            crate::clock::local_at(secs)
                .map(|t| crate::regional::short_date_time(t.naive_local()))
                .unwrap_or_default()
        };
        let rows: Vec<Vec<String>> = devices
            .iter()
            .map(|d| vec![d.name.clone(), when(d.added), when(d.seen)])
            .collect();
        // Named for screen readers by its caption above (#1407).
        self.device_rows.name = crate::i18n::t("Paired devices:");
        let (_, del_key) = report(
            ui,
            o,
            r(o, 16.0, 302.0, 392.0, 64.0),
            &[
                // i18n: column title: a paired phone's or computer's name
                (crate::i18n::mark("Device"), 120.0),
                // i18n: column title: when the device was paired
                (crate::i18n::mark("Paired"), 256.0),
                // i18n: column title: when the device last reached MDM
                (crate::i18n::mark("Last seen"), 392.0),
            ],
            &rows,
            &mut self.device_rows,
            false,
            "opt-remote-devices",
        );
        let sel = self.device_rows.selected.filter(|i| *i < rows.len());
        let pair_kind = if on {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        };
        let pair = winui::why_disabled(
            winui::button_light(
                ui,
                r(o, 16.0, 374.0, 130.0, 21.0),
                // i18n: Options → Remote button: shows a code (and a QR code) that pairs a phone
                "Pair a device...",
                pair_kind,
                false,
            ),
            !on,
            // i18n: why Options → Remote → Pair a device... is greyed
            "Turn on the remote control first.",
        )
        .clicked();
        let remove_kind = if sel.is_some() {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        };
        let remove = winui::button_light(
            ui,
            r(o, 154.0, 374.0, 90.0, 21.0),
            "Remove",
            remove_kind,
            false,
        )
        .clicked()
            || del_key;
        // Send to devices (#2141): the MDMs this one sends downloads to, which needs no
        // remote control of its own.
        let send_to = winui::button_light(
            ui,
            r(o, 252.0, 374.0, 156.0, 21.0),
            // i18n: Options → Remote button: opens the window that pairs MDM with a phone or another computer it sends downloads to
            "Send to devices...",
            ButtonKind::Normal,
            false,
        )
        .clicked();
        if send_to {
            self.sub = Some(Sub::SendTo(Box::default()));
        }
        // aria2 RPC (#2171): programs made for aria2 hand their downloads to MDM.
        let aria2 = winui::button_light(
            ui,
            r(o, 16.0, 402.0, 130.0, 21.0),
            // i18n: Options → Remote button: opens the settings of the aria2-compatible RPC server (AriaNg, browser add-ons made for aria2)
            "aria2 RPC...",
            ButtonKind::Normal,
            false,
        )
        .clicked();
        if aria2 {
            self.sub = Some(Sub::Aria2);
        }
        let state = self.aria2_state_line();
        let (rect, cut) = winui::label_into(
            &p,
            o.x + 154.0,
            o.y + 415.0,
            &state.0,
            if state.1 {
                LIGHT_TEXT()
            } else {
                crate::theme::colors().error_strong
            },
            o.x + 408.0,
            o.x + 154.0,
        );
        if cut {
            winui::full_on_hover(ui, rect, "opt-aria2-state", &state.0);
        }
        if pair && on {
            self.pair();
        }
        // Unpaired at once (not on OK): a lost phone is refused from its next request on.
        if remove
            && let (Some(i), Some(r)) = (sel, &self.remote)
            && let Some(d) = devices.get(i)
        {
            r.remove(&d.id);
            self.device_rows.selected = None;
        }
        winui::paragraph_until(
            ui,
            &p,
            o.x + 21.0,
            o.y + 438.0,
            // i18n: Options → Remote, at the bottom of the page
            crate::i18n::t(
                "Only paired devices see or change anything. The first time, the phone's browser warns about MDM's own certificate: its fingerprint is the one above.",
            ),
            LIGHT_TEXT(),
            o.x + 406.0,
            o.y + 474.0,
            13.0,
        );
    }

    /// What the aria2 RPC does now, and whether that is well (else it is drawn as an error): as
    /// saved, or that OK changes it.
    fn aria2_state_line(&self) -> (String, bool) {
        use mdm_aria2::Status;
        let changed = self.aria2_changed();
        match self.aria2.as_ref().map(|a| a.status()) {
            _ if changed => (
                crate::i18n::t("The changes apply when you click OK.").to_owned(),
                true,
            ),
            None | Some(Status::Off) => (
                // i18n: Options → Remote → aria2 RPC: it is off (the default)
                crate::i18n::t("Off: no program can send downloads this way.").to_owned(),
                true,
            ),
            Some(Status::Listening(addrs)) => (
                crate::i18n::fmt(
                    // i18n: Options → Remote → aria2 RPC: on; {address} = the address programs are given (http://127.0.0.1:6800/jsonrpc)
                    crate::i18n::t("On at {address}"),
                    &[(
                        "address",
                        &crate::i18n::ltr(&format!(
                            "http://127.0.0.1:{}/jsonrpc",
                            addrs.first().map_or(0, |a| a.port())
                        )),
                    )],
                ),
                true,
            ),
            Some(Status::PortInUse(port)) => (
                crate::i18n::fmt(
                    crate::i18n::t("Port {port} is used by another program: choose another."),
                    &[("port", &port.to_string())],
                ),
                false,
            ),
            Some(Status::NoSecret) => (
                // i18n: Options → Remote → aria2 RPC: on, but it has no secret yet
                crate::i18n::t("It needs a secret first.").to_owned(),
                false,
            ),
            Some(Status::Failed(e)) => (
                crate::i18n::fmt(
                    crate::i18n::t("It could not start: {error}"),
                    &[("error", &e)],
                ),
                false,
            ),
        }
    }

    /// Remote → aria2 RPC... (#2171): on or off, its port, the local network and web pages, and
    /// the secret (shown, copied, made anew or typed). Changes apply with Options' OK. False
    /// when it closes.
    fn aria2_window(&mut self, ctx: &egui::Context) -> bool {
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let out: Outcome<()> = window(
            ctx,
            "opt-aria2",
            // i18n: window title: Options → Remote → aria2 RPC... (aria2 is a program's name: keep it)
            "aria2 RPC",
            [420.0, 412.0],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                winui::paragraph(
                    &p,
                    o.x + 14.0,
                    o.y + 20.0,
                    // i18n: Options → Remote → aria2 RPC: what it does; AriaNg and aria2 are programs' names
                    crate::i18n::t(
                        "Programs made for aria2 (AriaNg, browser add-ons that send downloads to aria2, scripts) can send their downloads to MDM. Give them the address and the secret below.",
                    ),
                    LIGHT_TEXT(),
                    o.x + 406.0,
                    14.0,
                );
                winui::checkbox_light(
                    ui,
                    o + vec2(14.0, 84.0),
                    &mut self.s.aria2_on,
                    // i18n: Options → Remote → aria2 RPC check box (off by default)
                    "Answer aria2 RPC calls",
                    true,
                );
                let on = self.s.aria2_on;
                // Turned on without a secret yet: one is made at once, to copy before OK.
                if on && self.s.aria2_token.trim().is_empty() {
                    self.s.aria2_token = crate::app::aria2::new_secret();
                }
                let color = if on { LIGHT_TEXT() } else { LIGHT_DISABLED() };
                text(&p, o.x + 14.0, o.y + 121.0, crate::i18n::t("Port:"), color);
                winui::spin_box(
                    ui,
                    r(o, 130.0, 108.0, 80.0, 21.0),
                    &mut self.aria2_port,
                    1024,
                    65535,
                    on,
                    "opt-aria2-port",
                );
                winui::checkbox_light(
                    ui,
                    o + vec2(14.0, 142.0),
                    &mut self.s.aria2_network,
                    // i18n: Options → Remote → aria2 RPC check box: also take calls from other devices, on the addresses chosen in Remote's "Listen on"
                    "Also from the local network (Remote's Listen on)",
                    on,
                );
                winui::checkbox_light(
                    ui,
                    o + vec2(14.0, 166.0),
                    &mut self.s.aria2_pages,
                    // i18n: Options → Remote → aria2 RPC check box: web pages of other sites may call it (AriaNg opened in a browser tab); they still need the secret
                    "Let web pages use it (AriaNg in a browser tab)",
                    on,
                );
                text(
                    &p,
                    o.x + 14.0,
                    o.y + 203.0,
                    // i18n: Options → Remote → aria2 RPC: label before the secret box (aria2's "RPC secret token")
                    crate::i18n::t("Secret:"),
                    color,
                );
                winui::edit_light(
                    ui,
                    r(o, 130.0, 190.0, 276.0, 21.0),
                    &mut self.s.aria2_token,
                    on,
                    false,
                );
                let secret = self.aria2_secret();
                let typed = self.s.aria2_token.trim().to_owned();
                // i18n: Options → Remote → aria2 RPC button: copy the secret
                if winui::button_light(
                    ui,
                    r(o, 130.0, 218.0, 134.0, 21.0),
                    "Copy secret",
                    if on && !secret.is_empty() {
                        ButtonKind::Normal
                    } else {
                        ButtonKind::Disabled
                    },
                    false,
                )
                .clicked()
                    && !secret.is_empty()
                {
                    crate::copy_text(ui.ctx(), secret.clone());
                }
                // i18n: Options → Remote → aria2 RPC button: make a new random secret (programs need the new one)
                if winui::button_light(
                    ui,
                    r(o, 272.0, 218.0, 134.0, 21.0),
                    "New secret",
                    if on {
                        ButtonKind::Normal
                    } else {
                        ButtonKind::Disabled
                    },
                    false,
                )
                .clicked()
                {
                    self.s.aria2_token = crate::app::aria2::new_secret();
                }
                text(
                    &p,
                    o.x + 14.0,
                    o.y + 263.0,
                    // i18n: Options → Remote → aria2 RPC: label before the address programs are given
                    crate::i18n::t("Address:"),
                    color,
                );
                let address = format!("http://127.0.0.1:{}/jsonrpc", self.aria2_port());
                readonly_ltr(ui, r(o, 130.0, 250.0, 276.0, 21.0), &address);
                let short = on && !typed.is_empty() && typed != secret;
                let (line, ok) = if short {
                    (
                        crate::i18n::fmt(
                            // i18n: Options → Remote → aria2 RPC: the secret typed is too short or has spaces; {n} = the least number of characters
                            crate::i18n::t(
                                "A secret needs at least {n} characters and no spaces: the one before stays.",
                            ),
                            &[("n", &crate::app::aria2::MIN_SECRET.to_string())],
                        ),
                        false,
                    )
                } else {
                    self.aria2_state_line()
                };
                winui::paragraph(
                    &p,
                    o.x + 14.0,
                    o.y + 290.0,
                    &line,
                    if ok {
                        LIGHT_TEXT()
                    } else {
                        crate::theme::colors().error_strong
                    },
                    o.x + 406.0,
                    14.0,
                );
                winui::paragraph(
                    &p,
                    o.x + 14.0,
                    o.y + 322.0,
                    // i18n: Options → Remote → aria2 RPC, at the bottom: what programs can and can't do
                    crate::i18n::t(
                        "Every call needs the secret. Programs can add, pause and remove downloads and see the list; they never run anything on this computer.",
                    ),
                    LIGHT_TEXT(),
                    o.x + 406.0,
                    14.0,
                );
                let close = winui::button_light(
                    ui,
                    r(o, 333.0, 379.0, 73.0, 21.0),
                    "Close",
                    ButtonKind::Normal,
                    false,
                )
                .clicked();
                if close || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        );
        matches!(out, Outcome::Open)
    }

    /// Remote → Send to devices... (#2141): the paired MDMs this one sends to (Remove unpairs
    /// on both sides), the MDMs found on the network (discovery only lists: a click fills the
    /// address), and the address and code that pair one. False when it closes.
    fn send_to_window(&mut self, ctx: &egui::Context, edit: &mut SendToEdit) -> bool {
        let Some(remote) = self.remote.clone() else {
            return false;
        };
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let got = edit
            .pairing
            .as_ref()
            .and_then(|slot| slot.lock().unwrap().take());
        if let Some(got) = got {
            edit.pairing = None;
            edit.said = Some(match got {
                Ok(peer) => {
                    edit.code.clear();
                    edit.address.clear();
                    (
                        crate::i18n::fmt(
                            // i18n: Options → Remote → Send to devices: paired; {device} = its name
                            crate::i18n::t(
                                "{device} is paired. Right-click a download, then Send to.",
                            ),
                            &[("device", &crate::i18n::isolate(&peer.name))],
                        ),
                        false,
                    )
                }
                Err(e) => (pair_error(&e), true),
            });
        }
        let out: Outcome<()> = window(
            ctx,
            "opt-send-to",
            // i18n: window title: Options → Remote → Send to devices...
            "Send to devices",
            [420.0, 446.0],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                winui::paragraph(
                    &p,
                    o.x + 14.0,
                    o.y + 24.0,
                    // i18n: Options → Remote → Send to devices: what the window does; "Remote" and "Pair a device" are MDM's page and button on the other device
                    crate::i18n::t(
                        "Send downloads to a phone or another computer with MDM on this network. On it, turn on Remote and click Pair a device, then type its code here.",
                    ),
                    LIGHT_TEXT(),
                    o.x + 406.0,
                    14.0,
                );
                let peers = remote.peers();
                let rows: Vec<Vec<String>> = peers
                    .iter()
                    .map(|d| {
                        let host = d
                            .url
                            .trim_start_matches("https://")
                            .trim_end_matches('/')
                            .to_owned();
                        vec![d.name.clone(), crate::i18n::ltr(&host)]
                    })
                    .collect();
                text(
                    &p,
                    o.x + 14.0,
                    o.y + 82.0,
                    // i18n: Options → Remote → Send to devices: label above the list of devices this MDM sends to
                    crate::i18n::t("Devices this MDM sends to:"),
                    LIGHT_TEXT(),
                );
                edit.peers.name = crate::i18n::t("Devices this MDM sends to:");
                let (_, del_key) = report(
                    ui,
                    o,
                    r(o, 14.0, 88.0, 392.0, 92.0),
                    &[
                        (crate::i18n::mark("Device"), 200.0),
                        // i18n: column title: a paired device's network address
                        (crate::i18n::mark("Address"), 392.0),
                    ],
                    &rows,
                    &mut edit.peers,
                    false,
                    "opt-send-to-peers",
                );
                let sel = edit.peers.selected.filter(|i| *i < rows.len());
                let remove = winui::button_light(
                    ui,
                    r(o, 14.0, 186.0, 90.0, 21.0),
                    "Remove",
                    if sel.is_some() {
                        ButtonKind::Normal
                    } else {
                        ButtonKind::Disabled
                    },
                    false,
                )
                .clicked()
                    || del_key;
                // Unpaired at once on both sides (when the other answers).
                if remove
                    && let Some(i) = sel
                    && let Some(d) = peers.get(i)
                {
                    remote.forget_peer(&d.id);
                    edit.peers.selected = None;
                }
                // The network's MDMs: found, never trusted for it (a click fills the address).
                let found = remote.found();
                text(
                    &p,
                    o.x + 14.0,
                    o.y + 232.0,
                    // i18n: Options → Remote → Send to devices: label above the list of MDMs found on the local network (not paired yet)
                    crate::i18n::t("Found on this network:"),
                    LIGHT_TEXT(),
                );
                let rows: Vec<Vec<String>> = found
                    .iter()
                    .map(|f| {
                        let host = f
                            .urls
                            .first()
                            .map(|u| u.trim_start_matches("https://").trim_end_matches('/'))
                            .unwrap_or_default();
                        vec![f.name.clone(), crate::i18n::ltr(host)]
                    })
                    .collect();
                edit.found.name = crate::i18n::t("Found on this network:");
                let before = edit.found.selected;
                report(
                    ui,
                    o,
                    r(o, 14.0, 238.0, 392.0, 76.0),
                    &[
                        (crate::i18n::mark("Device"), 200.0),
                        (crate::i18n::mark("Address"), 392.0),
                    ],
                    &rows,
                    &mut edit.found,
                    false,
                    "opt-send-to-found",
                );
                if edit.found.selected != before
                    && let Some(f) = edit.found.selected.and_then(|i| found.get(i))
                    && let Some(url) = f.urls.first()
                {
                    edit.address = url
                        .trim_start_matches("https://")
                        .trim_end_matches('/')
                        .to_owned();
                }
                let busy = edit.pairing.is_some();
                // i18n: Options → Remote → Send to devices: label before the other device's address box
                winui::text_right(
                    &p,
                    o.x + 84.0,
                    o.y + 341.0,
                    crate::i18n::t("Address:"),
                    LIGHT_TEXT(),
                );
                winui::edit_light(
                    ui,
                    r(o, 92.0, 327.0, 210.0, 23.0),
                    &mut edit.address,
                    !busy,
                    false,
                );
                // i18n: Options → Remote → Send to devices: label before the pairing code box (8 digits the other device shows)
                winui::text_right(
                    &p,
                    o.x + 84.0,
                    o.y + 372.0,
                    crate::i18n::t("Code:"),
                    LIGHT_TEXT(),
                );
                winui::edit_light(
                    ui,
                    r(o, 92.0, 358.0, 110.0, 23.0),
                    &mut edit.code,
                    !busy,
                    false,
                );
                let digits = edit.code.chars().filter(char::is_ascii_digit).count();
                let ready = !busy && digits == 8 && !edit.address.trim().is_empty();
                let pair = winui::button_light(
                    ui,
                    r(o, 210.0, 358.0, 92.0, 21.0),
                    // i18n: button: pair with the device whose address and code are typed
                    "Pair",
                    if ready {
                        ButtonKind::Default
                    } else {
                        ButtonKind::Disabled
                    },
                    false,
                )
                .clicked()
                    || (ready && winui::enter_pressed(ui));
                if pair {
                    edit.said = None;
                    edit.pairing = Some(remote.pair_with(&edit.address, &edit.code, None));
                }
                let line = match (&edit.said, busy) {
                    // i18n: Options → Remote → Send to devices: pairing is going on
                    (_, true) => Some((crate::i18n::t("Pairing...").to_owned(), false)),
                    (Some(said), _) => Some(said.clone()),
                    _ => None,
                };
                if let Some((line, bad)) = line {
                    let ink = if bad {
                        crate::theme::colors().error_strong
                    } else {
                        LIGHT_TEXT()
                    };
                    winui::paragraph(&p, o.x + 14.0, o.y + 400.0, &line, ink, o.x + 300.0, 14.0);
                }
                let close = winui::button_light(
                    ui,
                    r(o, 333.0, 413.0, 73.0, 21.0),
                    "Close",
                    ButtonKind::Normal,
                    false,
                )
                .clicked();
                if close || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        );
        matches!(out, Outcome::Open)
    }

    /// Remote → Pair a device...: the address (and a QR code of it), the code, and the device
    /// once it paired. False when it closes.
    fn pair_window(&mut self, ctx: &egui::Context) -> bool {
        let Some(remote) = self.remote.clone() else {
            return false;
        };
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let out = window(
            ctx,
            "opt-pair",
            // i18n: window title: Options → Remote → Pair a device...
            "Pair a device",
            [360.0, 420.0],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let urls = remote.urls();
                let (shown, paired) = remote.pairing();
                let close_label = if paired.is_some() {
                    // i18n: button: close the window (the device is paired)
                    "Done"
                } else {
                    "Close"
                };
                let close = winui::button_light(
                    ui,
                    r(o, 274.0, 387.0, 73.0, 21.0),
                    close_label,
                    ButtonKind::Default,
                    false,
                )
                .clicked();
                let Some(url) = urls.first() else {
                    winui::paragraph(
                        &p,
                        o.x + 14.0,
                        o.y + 30.0,
                        // i18n: Options → Remote → Pair a device: the remote control isn't listening (no network, port taken): the Remote page says why
                        crate::i18n::t(
                            "MDM can't be reached on the network now: Options → Remote says why.",
                        ),
                        crate::theme::colors().error_strong,
                        o.x + 346.0,
                        14.0,
                    );
                    return if close || winui::escape_pressed(ui) {
                        Outcome::Closed
                    } else {
                        Outcome::Open
                    };
                };
                if let Some(name) = &paired {
                    let line = crate::i18n::fmt(
                        // i18n: Options → Remote → Pair a device: done; {device} = the name it was given
                        crate::i18n::t("{device} is paired. It can control MDM now."),
                        &[("device", &crate::i18n::isolate(name))],
                    );
                    winui::paragraph(
                        &p,
                        o.x + 14.0,
                        o.y + 30.0,
                        &line,
                        LIGHT_TEXT(),
                        o.x + 346.0,
                        14.0,
                    );
                    return if close || winui::escape_pressed(ui) || winui::enter_pressed(ui) {
                        Outcome::Done(())
                    } else {
                        Outcome::Open
                    };
                }
                winui::paragraph(
                    &p,
                    o.x + 14.0,
                    o.y + 24.0,
                    // i18n: Options → Remote → Pair a device: how to pair
                    crate::i18n::t(
                        "On the phone, scan this code with the camera, or open the address and enter the code.",
                    ),
                    LIGHT_TEXT(),
                    o.x + 346.0,
                    14.0,
                );
                let link = match &shown {
                    Some((code, _)) => remote.pair_link(url, code),
                    None => url.clone(),
                };
                crate::remote::paint_qr(&p, r(o, 90.0, 56.0, 180.0, 180.0), &link);
                readonly_ltr(ui, r(o, 14.0, 246.0, 332.0, 21.0), url);
                match &shown {
                    Some((code, left)) => {
                        text(
                            &p,
                            o.x + 14.0,
                            o.y + 300.0,
                            // i18n: Options → Remote → Pair a device: label before the 8-digit code
                            crate::i18n::t("Code:"),
                            LIGHT_TEXT(),
                        );
                        let big = egui::FontId::new(26.0, winui::tahoma_bold().family);
                        winui::text_font(
                            &p,
                            big,
                            o.x + 80.0,
                            o.y + 304.0,
                            &crate::i18n::ltr(&format!("{} {}", &code[..4], &code[4..])),
                            LIGHT_TEXT(),
                        );
                        let secs = left.as_secs();
                        let line = crate::i18n::fmt(
                            // i18n: Options → Remote → Pair a device: how long the code stays valid; {time} = minutes:seconds ("9:58")
                            crate::i18n::t("Waiting for the device. The code works for {time}."),
                            &[("time", &format!("{}:{:02}", secs / 60, secs % 60))],
                        );
                        winui::paragraph(
                            &p,
                            o.x + 14.0,
                            o.y + 336.0,
                            &line,
                            LIGHT_TEXT(),
                            o.x + 346.0,
                            14.0,
                        );
                    }
                    None => {
                        winui::paragraph(
                            &p,
                            o.x + 14.0,
                            o.y + 300.0,
                            // i18n: Options → Remote → Pair a device: the code ran out (10 minutes, or 5 wrong tries)
                            crate::i18n::t("This code can't be used any more."),
                            crate::theme::colors().error_strong,
                            o.x + 346.0,
                            14.0,
                        );
                        if winui::button_light(
                            ui,
                            r(o, 14.0, 318.0, 100.0, 21.0),
                            // i18n: Options → Remote → Pair a device: button: show a new code
                            "New code",
                            ButtonKind::Normal,
                            false,
                        )
                        .clicked()
                        {
                            remote.start_pairing();
                        }
                    }
                }
                if close || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        );
        matches!(out, Outcome::Open)
    }

    /// Connection → Site rules... (#1778): the list (New, Edit, Delete, Up, Down; OK keeps it),
    /// and over it the rule being edited. Returns the window's state while it stays open.
    fn rules_window(
        &mut self,
        ctx: &egui::Context,
        mut edit: Box<RulesEdit>,
    ) -> Option<Box<RulesEdit>> {
        let limit = self.s.connection_limit();
        let default = self.conns.parse().unwrap_or(self.s.max_connections);
        let editing = edit.editing.is_some();
        let out = window(
            ctx,
            "opt-site-rules",
            // i18n: window title: per-site settings (User-Agent, headers, connections, the browser-like connection) by site pattern
            "Site rules",
            [640.0, 316.0],
            false,
            LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                winui::paragraph(
                    &p,
                    o.x + 14.0,
                    o.y + 20.0,
                    crate::i18n::t(
                        // i18n: Site rules window: how the rules apply; *.example.com stays as it is
                        "Downloads from these sites get these settings. Each one comes from the first rule in the list that names the site and sets it; * stands for any text: *.example.com",
                    ),
                    LIGHT_TEXT(),
                    o.x + 626.0,
                    14.0,
                );
                let yes = crate::i18n::t("Yes");
                let direct = crate::i18n::t(crate::requestedit::PROXY_CHOICES[1]);
                let rows: Vec<Vec<String>> = edit
                    .rows
                    .iter()
                    .map(|r| {
                        // A site and a User-Agent read left to right in every language.
                        vec![
                            crate::i18n::ltr(&r.rule.site),
                            r.connections
                                .map(|n| crate::i18n::integer(u64::from(n)))
                                .unwrap_or_default(),
                            if r.rule.user_agent.is_empty() {
                                String::new()
                            } else {
                                crate::i18n::ltr(&r.rule.user_agent)
                            },
                            if r.rule.headers.is_empty() {
                                String::new()
                            } else {
                                crate::i18n::integer(r.rule.headers.len() as u64)
                            },
                            if r.rule.browser_like {
                                yes.to_owned()
                            } else {
                                String::new()
                            },
                            // Its proxy (#1960): empty as in Options, "No proxy", or its address.
                            match r.rule.proxy.as_deref() {
                                None => String::new(),
                                Some("") => direct.to_owned(),
                                Some(addr) => crate::i18n::ltr(addr),
                            },
                        ]
                    })
                    .collect();
                // The buttons as wide as their longest label in this language (#192), the list
                // ending 8 px before them, its columns sharing its width as in English.
                let labels = ["New", "Edit", "Delete", "Move up", "Move down"];
                let bw = winui::button_width(&p, winui::widest_label(&p, &labels), 92.0).min(160.0);
                let bx = 626.0 - bw;
                let k = (bx - 8.0 - 14.0) / 512.0;
                let col = |right: f32| 14.0 + (right - 14.0) * k;
                // i18n: Site rules window: the list's name for screen readers
                edit.list.name = crate::i18n::t("Site rules");
                let (dbl, del_key) = report(
                    ui,
                    o,
                    r(o, 14.0, 62.0, bx - 8.0 - 14.0, 196.0),
                    &[
                        // i18n: Site rules: column title: the site pattern
                        (crate::i18n::mark("Site"), col(170.0)),
                        // i18n: Site rules: column title: the number of connections (empty: the default)
                        (crate::i18n::mark("Connections"), col(246.0)),
                        // i18n: Site rules: column title: the User-Agent the rule sends (the name a browser or program gives itself to sites)
                        (crate::i18n::mark("User-Agent"), col(346.0)),
                        // i18n: Site rules: column title: how many request headers the rule adds
                        (crate::i18n::mark("Headers"), col(392.0)),
                        // i18n: Site rules: column title: "Yes" when the rule asks the way a browser connects from the first request
                        (crate::i18n::mark("Browser"), col(440.0)),
                        // i18n: Site rules: column title: the rule's proxy (empty: the one in Options → Proxy / Socks; "No proxy"; or its address)
                        (crate::i18n::mark("Proxy"), col(526.0)),
                    ],
                    &rows,
                    &mut edit.list,
                    true,
                    "opt-site-rules",
                );
                if rows.is_empty() {
                    let p = ui.painter().clone();
                    winui::empty_state(
                        ui,
                        &p,
                        report_body(r(o, 14.0, 62.0, bx - 8.0 - 14.0, 196.0)),
                        crate::icons::EmptyIcon::Sites,
                        // i18n: Site rules window: the title in the empty list of rules
                        crate::i18n::mark("No site rules yet"),
                        // i18n: Site rules window: in the empty list of rules, under its title
                        crate::i18n::mark(
                            "A rule sets the connections, User-Agent, headers or proxy for one site.",
                        ),
                        None,
                        "site-rules-empty",
                    );
                }
                let sel = edit.list.selected.filter(|i| *i < edit.rows.len());
                let free = !editing;
                let on = |b: bool| {
                    if b && free {
                        ButtonKind::Normal
                    } else {
                        ButtonKind::Disabled
                    }
                };
                let new =
                    winui::button_light(ui, r(o, bx, 62.0, bw, 21.0), labels[0], on(true), false)
                        .clicked();
                let change = winui::button_light(
                    ui,
                    r(o, bx, 91.0, bw, 21.0),
                    labels[1],
                    on(sel.is_some()),
                    false,
                )
                .clicked()
                    || dbl;
                let delete = winui::button_light(
                    ui,
                    r(o, bx, 120.0, bw, 21.0),
                    labels[2],
                    on(sel.is_some()),
                    false,
                )
                .clicked()
                    || del_key;
                // i18n: Site rules: button: the selected rule is tried one place earlier
                let up = winui::button_light(
                    ui,
                    r(o, bx, 158.0, bw, 21.0),
                    labels[3],
                    on(sel.is_some_and(|i| i > 0)),
                    false,
                )
                .clicked();
                // i18n: Site rules: button: the selected rule is tried one place later
                let down = winui::button_light(
                    ui,
                    r(o, bx, 187.0, bw, 21.0),
                    labels[4],
                    on(sel.is_some_and(|i| i + 1 < edit.rows.len())),
                    false,
                )
                .clicked();
                if free {
                    if new {
                        let blank = mdm_ipc::siterules::SiteRule::default();
                        let fields = crate::requestedit::RequestEdit::rule(&blank, None, default);
                        edit.editing = Some((None, String::new(), fields));
                    }
                    if let Some(i) = sel {
                        if change {
                            let row = &edit.rows[i];
                            let fields = crate::requestedit::RequestEdit::rule(
                                &row.rule,
                                row.connections,
                                default,
                            );
                            edit.editing = Some((Some(i), row.rule.site.clone(), fields));
                        } else if delete {
                            edit.rows.remove(i);
                            edit.list.selected = None;
                        } else if up && i > 0 {
                            edit.rows.swap(i, i - 1);
                            edit.list.selected = Some(i - 1);
                        } else if down && i + 1 < edit.rows.len() {
                            edit.rows.swap(i, i + 1);
                            edit.list.selected = Some(i + 1);
                        }
                    }
                }
                if editing {
                    // The rule's own window answers first; this one waits.
                    let _ = ok_cancel(ui, o, 626.0 - 154.0, 274.0, false);
                    Outcome::Open
                } else {
                    ok_cancel(ui, o, 626.0 - 154.0, 274.0, true)
                }
            },
        );
        if let Some((row, mut site, mut fields)) = edit.editing.take() {
            let title = if row.is_some() {
                // i18n: window title: changing one site rule
                crate::i18n::mark("Edit site rule")
            } else {
                // i18n: window title: adding a site rule
                crate::i18n::mark("New site rule")
            };
            // Above the list it was opened from, with the keyboard (a question's window): opened
            // with it at once (`/show options:siterule`), the list could cover it.
            let rule_out = crate::dialogs::question(
                ctx,
                "opt-site-rule",
                title,
                [460.0, 390.0],
                false,
                LIGHT_BG(),
                |ui, o| {
                    let p = ui.painter().clone();
                    // i18n: Site rule: label before the site pattern box (example.com, *.example.com)
                    let label = crate::i18n::t("Site:");
                    let col = (14.0 + winui::text_width(&p, label).ceil() + 8.0).max(100.0);
                    winui::text_right(&p, o.x + col - 8.0, o.y + 29.0, label, LIGHT_TEXT());
                    let typed = winui::edit_light(
                        ui,
                        r(o, col, 14.0, 446.0 - col, 23.0),
                        &mut site,
                        true,
                        false,
                    );
                    winui::name(&typed, label);
                    if typed.changed() {
                        fields.error = None;
                    }
                    winui::fit(
                        ui,
                        &p,
                        o.x + col,
                        o.y + 51.0,
                        crate::i18n::t(
                            // i18n: Site rule: the hint under the site box; the examples stay as they are
                            "example.com, or *.example.com for its subdomains",
                        ),
                        LIGHT_DISABLED(),
                        o.x + 446.0,
                        "site-rule-hint",
                    );
                    let bottom = fields.fields(ui, o, 66.0, 460.0, true, limit);
                    ok_cancel(ui, o, 460.0 - 14.0 - 154.0, bottom + 6.0, true)
                },
            );
            match rule_out {
                Outcome::Open => edit.editing = Some((row, site, fields)),
                Outcome::Closed => {}
                Outcome::Done(()) => {
                    let site = site.trim().to_owned();
                    let taken = edit.rows.iter().enumerate().any(|(i, r)| {
                        Some(i) != row && mdm_ipc::siterules::same_pattern(&r.rule.site, &site)
                    });
                    let read = if site.is_empty() || site.contains(char::is_whitespace) {
                        Err(crate::i18n::t(
                            // i18n: Site rule: OK with no site, or one with a space in it
                            "Type a site, such as example.com or *.example.com",
                        )
                        .to_owned())
                    } else if taken {
                        Err(crate::i18n::t(
                            // i18n: Site rule: OK with a site another rule already has
                            "Another rule is for this site already: change that one",
                        )
                        .to_owned())
                    } else {
                        fields.read(limit)
                    };
                    match read {
                        Ok(e) => {
                            let rule = RuleRow {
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
                            match row {
                                Some(i) if i < edit.rows.len() => edit.rows[i] = rule,
                                _ => {
                                    edit.rows.push(rule);
                                    edit.list.selected = Some(edit.rows.len() - 1);
                                }
                            }
                        }
                        Err(why) => {
                            fields.error = Some(why);
                            edit.editing = Some((row, site, fields));
                        }
                    }
                }
            }
            return Some(edit);
        }
        match out {
            Outcome::Open => Some(edit),
            Outcome::Closed => None,
            Outcome::Done(()) => {
                set_rule_rows(&mut self.s, &edit.rows);
                None
            }
        }
    }

    fn sub_dialog(&mut self, ctx: &egui::Context) {
        let Some(sub) = self.sub.take() else { return };
        match sub {
            Sub::Transfer => {
                // Its review takes its place when an import has been read.
                if self.transfer_window(ctx) && self.sub.is_none() {
                    self.sub = Some(Sub::Transfer);
                }
            }
            Sub::Review(mut review) => {
                let (r, first, list, open) = &mut *review;
                match self.review_window(ctx, r, first, list, open) {
                    Outcome::Open => self.sub = Some(Sub::Review(review)),
                    // Cancel: back to Export / Import, nothing changed.
                    Outcome::Closed => self.sub = Some(Sub::Transfer),
                    Outcome::Done(()) => {
                        // Only what is ticked: a setting not ticked stays as Options has it.
                        let (r, _, _, _) = *review;
                        let s = Settings::merge_changes(&self.resolved(), &r.base, &r.picked());
                        self.take_imported(s);
                    }
                }
            }
            Sub::SendTo(mut edit) => {
                if self.send_to_window(ctx, &mut edit) {
                    self.sub = Some(Sub::SendTo(edit));
                }
            }
            Sub::Aria2 => {
                if self.aria2_window(ctx) {
                    self.sub = Some(Sub::Aria2);
                }
            }
            Sub::Pair => {
                if self.pair_window(ctx) {
                    self.sub = Some(Sub::Pair);
                } else if let Some(r) = &self.remote {
                    r.stop_pairing();
                }
            }
            Sub::Login(row, mut site, mut user, mut pass) => {
                let title = if row.is_some() {
                    crate::i18n::mark("Edit login")
                } else {
                    crate::i18n::mark("New login")
                };
                let out = window(
                    ctx,
                    "opt-login",
                    title,
                    [
                        300.0,
                        150.0 + crate::app::phone::phone_buttons_extra(ctx, 1),
                    ],
                    false,
                    LIGHT_BG(),
                    |ui, o| {
                        let p = ui.painter().clone();
                        // i18n: label before a web address (site and folder)
                        winui::text_right(
                            &p,
                            o.x + 70.0,
                            o.y + 26.0,
                            crate::i18n::t("Site/path:"),
                            LIGHT_TEXT(),
                        );
                        winui::edit_light(
                            ui,
                            r(o, 78.0, 12.0, 210.0, 23.0),
                            &mut site,
                            true,
                            false,
                        );
                        // i18n: noun: label before the user name
                        winui::text_right(
                            &p,
                            o.x + 70.0,
                            o.y + 57.0,
                            crate::i18n::t("User:"),
                            LIGHT_TEXT(),
                        );
                        winui::edit_light(
                            ui,
                            r(o, 78.0, 43.0, 210.0, 23.0),
                            &mut user,
                            true,
                            false,
                        );
                        winui::text_right(
                            &p,
                            o.x + 70.0,
                            o.y + 88.0,
                            crate::i18n::t("Password:"),
                            LIGHT_TEXT(),
                        );
                        password(ui, r(o, 78.0, 74.0, 210.0, 23.0), &mut pass, true);
                        ok_cancel(ui, o, 136.0, 117.0, !site.trim().is_empty())
                    },
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Login(row, site, user, pass)),
                    Outcome::Done(()) => {
                        let entry = (site.trim().to_owned(), user, pass);
                        match row {
                            Some(i) => self.s.site_logins[i] = entry,
                            None => self.s.site_logins.push(entry),
                        }
                    }
                    Outcome::Closed => {}
                }
            }
            Sub::Exception(row, mut server, mut number) => {
                let limit = self.s.connection_limit();
                let title = if row.is_some() {
                    crate::i18n::mark("Edit exception")
                } else {
                    crate::i18n::mark("New exception")
                };
                let out = window(
                    ctx,
                    "opt-exception",
                    title,
                    [
                        300.0,
                        118.0 + crate::app::phone::phone_buttons_extra(ctx, 1),
                    ],
                    false,
                    LIGHT_BG(),
                    |ui, o| {
                        let p = ui.painter().clone();
                        // i18n: noun: label before a server name
                        winui::text_right(
                            &p,
                            o.x + 70.0,
                            o.y + 26.0,
                            crate::i18n::t("Server:"),
                            LIGHT_TEXT(),
                        );
                        winui::edit_light(
                            ui,
                            r(o, 78.0, 12.0, 210.0, 23.0),
                            &mut server,
                            true,
                            false,
                        );
                        // i18n: label before the number of connections allowed
                        winui::text_right(
                            &p,
                            o.x + 70.0,
                            o.y + 57.0,
                            crate::i18n::t("Connections:"),
                            LIGHT_TEXT(),
                        );
                        winui::spin_box(
                            ui,
                            r(o, 78.0, 43.0, 60.0, 23.0),
                            &mut number,
                            1,
                            u64::from(limit),
                            true,
                            "opt-exception-number",
                        );
                        let in_range = number
                            .parse::<u32>()
                            .is_ok_and(|n| (1..=limit).contains(&n));
                        ok_cancel(ui, o, 136.0, 85.0, !server.trim().is_empty() && in_range)
                    },
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Exception(row, server, number)),
                    Outcome::Done(()) => {
                        let entry = (
                            server.trim().to_owned(),
                            number.parse().unwrap_or(1).clamp(1, limit),
                        );
                        match row {
                            Some(i) => self.s.conn_exceptions[i] = entry,
                            None => self.s.conn_exceptions.push(entry),
                        }
                    }
                    Outcome::Closed => {}
                }
            }
            Sub::Panels(mut on, mut size, mut scale, mut sites, mut said) => {
                // The rows under the size's choices, moved down by their row (#1735's feedback).
                const DY: f32 = 24.0;
                let out = window(
                    ctx,
                    "opt-panels",
                    // i18n: window title: the download button the extension shows over videos
                    "Download panels",
                    [
                        380.0,
                        241.0 + DY + crate::app::phone::phone_buttons_extra(ctx, 1),
                    ],
                    false,
                    LIGHT_BG(),
                    |ui, o| {
                        let p = ui.painter().clone();
                        winui::checkbox_light(
                            ui,
                            o + vec2(14.0, 16.0),
                            &mut on,
                            "Show a download button over videos in browsers",
                            true,
                        );
                        // Its size (#1278) and scale (#1923): Automatic, the round button in a feed
                        // and over a small player, its words over a big one (the default); Full, its
                        // words wherever they fit; Compact, the round button over every video; and
                        // 80%, 100% or 120% beside the label.
                        let shade = if on { LIGHT_TEXT() } else { LIGHT_DISABLED() };
                        // i18n: Options → Download panels: the size of the download button over videos, chosen under it (Automatic / Full / Compact)
                        let size_label = crate::i18n::t("Button size:");
                        let scale_items = mdm_ipc::capture::VIDEO_PANEL_SCALES
                            .map(|s| crate::i18n::percent(f64::from(s) / 100.0, 0));
                        let scale_refs: [&str; 3] = [
                            scale_items[0].as_str(),
                            scale_items[1].as_str(),
                            scale_items[2].as_str(),
                        ];
                        let scale_w = winui::combo_fit_width(&p, &scale_refs, 68.0, 96.0);
                        let scale_x = (30.0 + winui::text_width(&p, size_label) + 10.0)
                            .clamp(110.0, 366.0 - scale_w);
                        let (size_rc, size_cut) = winui::label_into(
                            &p,
                            o.x + 30.0,
                            o.y + 52.0,
                            size_label,
                            shade,
                            o.x + scale_x,
                            o.x + 14.0,
                        );
                        if size_cut {
                            winui::full_on_hover(ui, size_rc, "opt-panels-size", size_label);
                        }
                        let scale_at = mdm_ipc::capture::VIDEO_PANEL_SCALES
                            .iter()
                            .position(|&s| s == scale)
                            .unwrap_or(1);
                        if let Some(i) = winui::combo_light(
                            ui,
                            r(o, scale_x, 39.0, scale_w, 21.0),
                            &scale_refs,
                            scale_at,
                            on,
                            "opt-panel-scale",
                        ) {
                            scale = mdm_ipc::capture::VIDEO_PANEL_SCALES[i];
                        }
                        let captions = [
                            // i18n: Options → Download panels → Button size: the round button in a feed and over a small video, the button with its words over a big one (the default)
                            crate::i18n::mark("Automatic"),
                            // i18n: Options → Download panels → Button size: the button with its words ("Download video", the quality) wherever they fit
                            crate::i18n::mark("Full"),
                            // i18n: Options → Download panels → Button size: only the round button (the logo, the arrow, the close mark) over every video
                            crate::i18n::mark("Compact"),
                        ];
                        let mut x = 30.0;
                        let radios: Vec<_> = PanelSize::ALL
                            .iter()
                            .zip(captions)
                            .map(|(choice, caption)| {
                                let radio = winui::radio_light(
                                    ui,
                                    o + vec2(x, 42.0 + DY),
                                    size == *choice,
                                    caption,
                                    on,
                                );
                                x += 16.0 + winui::text_width(&p, crate::i18n::t(caption)) + 20.0;
                                radio
                            })
                            .collect();
                        if let Some(i) = winui::radio_keys(ui, &radios)
                            .or_else(|| radios.iter().position(|r| r.clicked()))
                        {
                            size = PanelSize::ALL[i];
                        }
                        winui::text_in_window(
                            ui,
                            &p,
                            o.x + 14.0,
                            o.y + 83.0 + DY,
                            crate::i18n::t("Never show it on these sites:"),
                            shade,
                        );
                        multiline(
                            ui,
                            r(o, 14.0, 90.0 + DY, 352.0, 55.0),
                            &mut sites,
                            "panel-sites",
                            on,
                        );
                        // On a row of its own, the list's width: beside Export... and Import... it
                        // ran under them (English already, German further).
                        let hint = crate::i18n::t(
                            // i18n: under Download panels site exclusions list
                            "(separate by spaces; * matches anything)",
                        );
                        let (rect, cut) = winui::text_fit(
                            &p,
                            o.x + 14.0,
                            o.y + 161.0 + DY,
                            hint,
                            LIGHT_TEXT(),
                            o.x + 366.0,
                        );
                        if cut {
                            winui::full_on_hover(ui, rect, "opt-panels-hint", hint);
                        }
                        // The list as a file, to keep or carry to a new installation (#424).
                        let [export_at, import_at] = winui::button_row(
                            &p,
                            &[("Export...", 212.0, 73.0), ("Import...", 293.0, 73.0)],
                            8.0,
                            160.0,
                            140.0,
                        )[..] else {
                            unreachable!("two buttons")
                        };
                        if winui::button_light(
                            ui,
                            r(o, export_at.0, 172.0 + DY, export_at.1, 21.0),
                            "Export...",
                            ButtonKind::Normal,
                            false,
                        )
                        .clicked()
                        {
                            let title = crate::i18n::t("Export").to_owned();
                            winui::start_pick(ui.ctx(), "opt-panels-export", move || {
                                crate::winui::file_dialog(&title)
                                    .add_filter("TXT", &["txt"])
                                    .set_file_name("sites.txt")
                                    .save_file()
                            });
                        }
                        if winui::button_light(
                            ui,
                            r(o, import_at.0, 172.0 + DY, import_at.1, 21.0),
                            "Import...",
                            ButtonKind::Normal,
                            false,
                        )
                        .clicked()
                        {
                            let title = crate::i18n::t("Import").to_owned();
                            winui::start_pick(ui.ctx(), "opt-panels-import", move || {
                                crate::winui::file_dialog(&title)
                                    .add_filter("TXT", &["txt"])
                                    .pick_file()
                            });
                        }
                        if let Some(path) = winui::picked(ui.ctx(), "opt-panels-export") {
                            said = match std::fs::write(
                                &path,
                                mdm_ipc::capture::sites_to_text(&sites),
                            ) {
                                Ok(()) => crate::i18n::tn(
                                    sites.split_whitespace().count() as u64,
                                    "{n} site saved to the file.",
                                    "{n} sites saved to the file.",
                                ),
                                Err(e) => crate::i18n::fmt(
                                    crate::i18n::t("The list could not be saved: {error}"),
                                    &[("error", &e.to_string())],
                                ),
                            };
                        }
                        if let Some(path) = winui::picked(ui.ctx(), "opt-panels-import") {
                            said = match read_sites_file(&path) {
                                Ok(text) => {
                                    let (merged, added) =
                                        mdm_ipc::capture::merge_sites(&sites, &text);
                                    sites = merged;
                                    crate::i18n::tn(
                                        added as u64,
                                        "{n} site added from the file.",
                                        "{n} sites added from the file.",
                                    )
                                }
                                Err(e) => crate::i18n::fmt(
                                    crate::i18n::t("The file could not be read: {error}"),
                                    &[("error", &e.to_string())],
                                ),
                            };
                        }
                        if !said.is_empty() {
                            let (rect, cut) = winui::text_fit(
                                &p,
                                o.x + 14.0,
                                o.y + 187.0 + DY,
                                &said,
                                LIGHT_TEXT(),
                                o.x + 205.0,
                            );
                            if cut {
                                winui::full_on_hover(ui, rect, "opt-panels-said", &said);
                            }
                        }
                        ok_cancel(ui, o, 212.0, 208.0 + DY, true)
                    },
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Panels(on, size, scale, sites, said)),
                    Outcome::Done(()) => {
                        self.s.video_panel = on;
                        size.set(&mut self.s);
                        self.s.video_panel_scale = scale;
                        self.s.video_panel_sites =
                            sites.split_whitespace().collect::<Vec<_>>().join(" ");
                    }
                    Outcome::Closed => {}
                }
            }
            Sub::Dns(mut e) => {
                let out = window(
                    ctx,
                    "opt-dns",
                    // i18n: window title: the settings of the DNS chosen in Options → Connection
                    "DNS settings",
                    [
                        400.0,
                        312.0 + crate::app::phone::phone_buttons_extra(ctx, 1),
                    ],
                    false,
                    LIGHT_BG(),
                    |ui, o| dns_dialog(ui, o, &mut e),
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Dns(e)),
                    Outcome::Done(()) => e.save(&mut self.s),
                    Outcome::Closed => {}
                }
            }
            Sub::Account(mut e) => {
                let out = window(
                    ctx,
                    "opt-account",
                    // i18n: window title: adding a debrid service account (Real-Debrid…)
                    "Add an account",
                    [
                        420.0,
                        300.0 + crate::dialogs::grow_extra(ctx, "opt-account"),
                    ],
                    false,
                    LIGHT_BG(),
                    |ui, o| account_dialog(ui, o, &mut e),
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Account(e)),
                    Outcome::Done(account) => {
                        let mut account = account;
                        account.id = self
                            .s
                            .debrid_accounts
                            .iter()
                            .map(|a| a.id)
                            .max()
                            .unwrap_or(0)
                            + 1;
                        self.s.debrid_accounts.push(account);
                    }
                    Outcome::Closed => e
                        .signin
                        .stop
                        .store(true, std::sync::atomic::Ordering::Relaxed),
                }
            }
            Sub::Rules(edit) => {
                if let Some(edit) = self.rules_window(ctx, edit) {
                    self.sub = Some(Sub::Rules(edit));
                }
            }
            Sub::Certs(mut list) => {
                let mut rows: Vec<Vec<String>> = self
                    .s
                    .allowed_certs
                    .iter()
                    .map(|c| {
                        let reason = match c.problem {
                            // i18n: Allowed certificates table: short reason label
                            mdm_engine::CertProblem::Expired => crate::i18n::t("Expired"),
                            // i18n: Allowed certificates table: short reason label
                            mdm_engine::CertProblem::NotYetValid => crate::i18n::t("Not yet valid"),
                            // i18n: Allowed certificates table: short reason label
                            mdm_engine::CertProblem::Untrusted => crate::i18n::t("Not trusted"),
                            // i18n: Allowed certificates table: short reason label
                            mdm_engine::CertProblem::WrongName => crate::i18n::t("Wrong name"),
                            _ => crate::i18n::t("Other"),
                        };
                        vec![
                            crate::dialogs::site_label(&c.host, c.port),
                            reason.to_owned(),
                            crate::dialogs::format_fingerprint(&c.sha256),
                        ]
                    })
                    .collect();
                list.name = crate::i18n::t("Allowed certificates");
                let out = window(
                    ctx,
                    "opt-allowed-certs",
                    // i18n: window title: HTTPS sites whose certificate the user chose to trust
                    "Allowed certificates",
                    [460.0, 260.0],
                    false,
                    LIGHT_BG(),
                    |ui, o| {
                        let p = ui.painter().clone();
                        winui::paragraph(
                            &p,
                            o.x + 14.0,
                            o.y + 20.0,
                            // i18n: Allowed certificates window: explanation
                            crate::i18n::t(
                                "Sites whose security certificate you chose to trust. Each entry is pinned to that certificate's SHA-256 fingerprint.",
                            ),
                            LIGHT_TEXT(),
                            o.x + 446.0,
                            14.0,
                        );
                        let (_, del_key) = report(
                            ui,
                            o,
                            r(o, 14.0, 56.0, 432.0, 154.0),
                            &[
                                // i18n: column title: site name and port
                                (crate::i18n::mark("Site"), 135.0),
                                // i18n: column title: certificate refusal reason allowed
                                (crate::i18n::mark("Reason"), 225.0),
                                // i18n: column title: SHA-256 certificate fingerprint
                                (crate::i18n::mark("Certificate (SHA-256)"), 432.0),
                            ],
                            &rows,
                            &mut list,
                            false,
                            "opt-certs-list",
                        );
                        let sel = list.selected.filter(|i| *i < rows.len());
                        let rem_kind = if sel.is_some() {
                            ButtonKind::Normal
                        } else {
                            ButtonKind::Disabled
                        };
                        let rem = winui::button_light(
                            ui,
                            r(o, 14.0, 222.0, 86.0, 21.0),
                            "Remove",
                            rem_kind,
                            false,
                        )
                        .clicked()
                            || del_key;
                        if rem && let Some(i) = sel {
                            self.s.allowed_certs.remove(i);
                            rows.remove(i);
                            list.selected = None;
                        }
                        let close = winui::button_light(
                            ui,
                            r(o, 368.0, 222.0, 78.0, 21.0),
                            "Close",
                            ButtonKind::Default,
                            false,
                        )
                        .clicked();
                        if close || winui::escape_pressed(ui) {
                            Outcome::<()>::Closed
                        } else {
                            Outcome::Open
                        }
                    },
                );
                if matches!(out, Outcome::Open) {
                    self.sub = Some(Sub::Certs(list));
                }
            }
            Sub::Passwords(mut list) => {
                let out = window(
                    ctx,
                    "opt-archive-passwords",
                    // i18n: window title: the passwords tried on encrypted archives
                    "Archive passwords",
                    [
                        420.0,
                        230.0 + crate::app::phone::phone_buttons_extra(ctx, 1),
                    ],
                    false,
                    LIGHT_BG(),
                    |ui, o| {
                        let p = ui.painter().clone();
                        winui::paragraph(
                            &p,
                            o.x + 14.0,
                            o.y + 20.0,
                            // i18n: Archive passwords window: how the list is used
                            crate::i18n::t(
                                "One password per line, tried in this order on an encrypted archive before MDM asks. The one that fits moves to the top.",
                            ),
                            LIGHT_TEXT(),
                            o.x + 406.0,
                            14.0,
                        );
                        multiline(
                            ui,
                            r(o, 14.0, 52.0, 392.0, 122.0),
                            &mut list,
                            "archive-passwords",
                            true,
                        );
                        ok_cancel(ui, o, 252.0, 192.0, true)
                    },
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Passwords(list)),
                    Outcome::Done(()) => {
                        self.s.archive_passwords = settings::password_lines(&list).join("\n");
                    }
                    Outcome::Closed => {}
                }
            }
            Sub::Addresses(mut list) => {
                let out = window(
                    ctx,
                    "opt-addresses",
                    // i18n: window title: the addresses whose downloads stay with the browser
                    "Addresses left to the browser",
                    [
                        420.0,
                        230.0 + crate::app::phone::phone_buttons_extra(ctx, 1),
                    ],
                    false,
                    LIGHT_BG(),
                    |ui, o| {
                        let p = ui.painter().clone();
                        winui::paragraph(
                            &p,
                            o.x + 14.0,
                            o.y + 20.0,
                            crate::i18n::t(
                                "One address per line; * stands for any text: example.com/private/*",
                            ),
                            LIGHT_TEXT(),
                            o.x + 406.0,
                            14.0,
                        );
                        multiline(
                            ui,
                            r(o, 14.0, 44.0, 392.0, 130.0),
                            &mut list,
                            "addresses",
                            true,
                        );
                        ok_cancel(ui, o, 252.0, 192.0, true)
                    },
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Addresses(list)),
                    Outcome::Done(()) => {
                        self.s.excluded_addresses = list
                            .lines()
                            .map(str::trim)
                            .filter(|l| !l.is_empty())
                            .map(str::to_owned)
                            .collect();
                    }
                    Outcome::Closed => {}
                }
            }
            Sub::Keys(mut opened, mut bypass) => {
                let extra = crate::dialogs::grow_extra(ctx, "opt-keys");
                let out = window(
                    ctx,
                    "opt-keys",
                    // i18n: window title: the keys that force or prevent downloading with MDM
                    "Keys",
                    [
                        400.0,
                        176.0 + extra + crate::app::phone::phone_buttons_extra(ctx, 1),
                    ],
                    false,
                    LIGHT_BG(),
                    |ui, o| {
                        let p = ui.painter().clone();
                        let key = crate::settings::bypass_key_label(&bypass);
                        // On a Mac Ctrl isn't in the list (Ctrl+click is the context menu), so the
                        // note under the list speaks of Shift only there.
                        let hint = if cfg!(target_os = "macos") {
                            // i18n: Options → General → Keys, under the key list (Mac): Shift+click still opens a new window; with Shift chosen here, a download that starts stays with the browser
                            crate::i18n::t(
                                "Shift+click still opens a new window; with Shift chosen, the download stays with the browser.",
                            )
                        } else {
                            // i18n: Options → General → Keys, under the key list: Ctrl+click and Shift+click still open a new tab or window; with Ctrl or Shift chosen here, a download that starts stays with the browser
                            crate::i18n::t(
                                "Ctrl+click and Shift+click still open a new tab or window; with Ctrl or Shift chosen, the download stays with the browser.",
                            )
                        };
                        let text = format!(
                            "{}\n\n{}",
                            crate::i18n::fmt(
                                // i18n: Options → General → Keys: the key named by {key} (Alt, Ctrl, Shift or Delete) is held while clicking a link to leave its download to the browser
                                crate::i18n::t(
                                    "Hold {key} while clicking a link to let the browser download it instead of Mister Download Manager.",
                                ),
                                &[("key", &crate::i18n::ltr(key))],
                            ),
                            hint,
                        );
                        let lines = winui::paragraph(
                            &p,
                            o.x + 14.0,
                            o.y + 22.0,
                            &text,
                            LIGHT_TEXT(),
                            o.x + 386.0,
                            14.0,
                        );
                        // What the sentence took beyond its two lines: the controls move down and
                        // the window grows.
                        let dy = lines.saturating_sub(2) as f32 * 14.0;
                        crate::dialogs::grow_px(ui.ctx(), "opt-keys", dy);
                        let label = crate::i18n::t("Key to hold:");
                        let keys = mdm_ipc::capture::OFFERED_BYPASS_KEYS;
                        let labels = crate::settings::offered_bypass_key_labels();
                        let combo_w = winui::combo_fit_width(&p, &labels, 80.0, 140.0);
                        let combo_x = (14.0 + winui::text_width(&p, label) + 10.0)
                            .clamp(110.0, 386.0 - combo_w);
                        let (rc, cut) = winui::label_into(
                            &p,
                            o.x + 14.0,
                            o.y + 68.0 + dy,
                            label,
                            LIGHT_TEXT(),
                            o.x + combo_x - 6.0,
                            o.x + 14.0,
                        );
                        if cut {
                            winui::full_on_hover(ui, rc, "opt-keys-label", label);
                        }
                        let at = keys
                            .iter()
                            .position(|k| *k == mdm_ipc::capture::clean_bypass_key(&bypass))
                            .unwrap_or(0);
                        if let Some(i) = winui::combo_light(
                            ui,
                            r(o, combo_x, 54.0 + dy, combo_w, 21.0),
                            &labels,
                            at,
                            true,
                            "opt-keys-bypass",
                        ) {
                            bypass = keys[i].to_owned();
                        }
                        winui::checkbox_light(
                            ui,
                            o + vec2(14.0, 88.0 + dy),
                            &mut opened,
                            "Also take files the browser would open (PDF, music, video)",
                            true,
                        );
                        ok_cancel(ui, o, 232.0, 144.0 + dy, true)
                    },
                );
                match out {
                    Outcome::Open => self.sub = Some(Sub::Keys(opened, bypass)),
                    Outcome::Done(()) => {
                        self.s.capture_opened = opened;
                        self.s.capture_bypass_key = bypass;
                    }
                    Outcome::Closed => {}
                }
            }
            Sub::Progress {
                mut show,
                mut minimized,
                mut side_by_side,
            } => {
                let out = window(
                    ctx,
                    "opt-progress",
                    // i18n: window title: Options → Downloads → Edit... (the progress window's settings)
                    "Download progress dialog",
                    [400.0, PROGRESS_DIALOG_H],
                    false,
                    LIGHT_BG(),
                    |ui, o| progress_dialog(ui, o, &mut show, &mut minimized, &mut side_by_side),
                );
                match out {
                    Outcome::Open => {
                        self.sub = Some(Sub::Progress {
                            show,
                            minimized,
                            side_by_side,
                        })
                    }
                    Outcome::Done(()) => {
                        self.s.show_progress = show;
                        self.s.show_progress_minimized = minimized;
                        self.s.download_windows_side_by_side = side_by_side;
                    }
                    Outcome::Closed => {}
                }
            }
            Sub::Test(tester) => {
                // Read beside the window (#1218): the last checks while new ones are read (Set it
                // up finished), "Checking..." before the first.
                let found = tester.checks(Some(ctx));
                let checking = found.is_none();
                let checks = found.unwrap_or_default();
                // A check's path takes a line of its own (#818), what to do about it a paragraph
                // (#1218), as tall as it was last drawn.
                let details = checks.iter().filter(|c| c.detail.is_some()).count();
                let rows = checks.len().max(usize::from(checking));
                let h = 120.0
                    + rows as f32 * 22.0
                    + details as f32 * DETAIL_H
                    + crate::dialogs::grow_extra(ctx, "opt-test-how");
                let mut set_up = false;
                let out = window(
                    ctx,
                    "opt-test",
                    // i18n: window title: Options → General → Test browser integration
                    "Test browser integration",
                    [440.0, h],
                    false,
                    LIGHT_BG(),
                    |ui, o| {
                        let p = ui.painter().clone();
                        let mut y = o.y + 22.0;
                        let mut how_h = 0.0;
                        // Each line's mark (#2008): drawn, the same on every system, as the
                        // text's start is.
                        let mark_at = |y: f32| egui::pos2(o.x + 14.0, y - 12.0);
                        if checking {
                            winui::state_mark(ui, &p, mark_at(y), crate::icons::Mark::Busy);
                            winui::text_in_window(
                                ui,
                                &p,
                                o.x + 34.0,
                                y,
                                // i18n: Test browser integration, while it reads where browser integration stands (a moment, usually)
                                crate::i18n::t("Checking..."),
                                LIGHT_TEXT(),
                            );
                        }
                        for (k, c) in checks.iter().enumerate() {
                            let mark = if c.ok {
                                crate::icons::Mark::Ok
                            } else {
                                crate::icons::Mark::Fail
                            };
                            winui::state_mark(ui, &p, mark_at(y), mark);
                            // A browser's line: its logo after the mark, then the text.
                            let mut text_x = o.x + 34.0;
                            if let Some(browser) = &c.browser {
                                winui::browser_icon(
                                    ui,
                                    &p,
                                    browser,
                                    None,
                                    egui::Rect::from_min_size(
                                        egui::pos2(text_x, y - 12.0),
                                        egui::vec2(winui::MARK, winui::MARK),
                                    ),
                                    LIGHT_TEXT(),
                                );
                                text_x += winui::MARK + 4.0;
                            }
                            winui::text_in_window(ui, &p, text_x, y, &c.text, LIGHT_TEXT());
                            if let Some(path) = &c.detail {
                                y += DETAIL_H;
                                // A path reads left to right in a right-to-left language too.
                                winui::select_fit_middle(
                                    ui,
                                    o.x + 34.0,
                                    y,
                                    path,
                                    LIGHT_TEXT(),
                                    o.x + 440.0 - 14.0,
                                    ("test-detail", k),
                                );
                            }
                            if let Some(how) = &c.how {
                                let lines = winui::paragraph(
                                    &p,
                                    o.x + 34.0,
                                    y + DETAIL_H,
                                    how,
                                    LIGHT_TEXT(),
                                    o.x + 440.0 - 14.0,
                                    14.0,
                                );
                                let more = DETAIL_H + 14.0 * lines.saturating_sub(1) as f32;
                                y += more;
                                how_h += more;
                            }
                            y += 22.0;
                        }
                        crate::dialogs::grow_px(ui.ctx(), "opt-test-how", how_h);
                        let first = checks.iter().find(|c| !c.ok);
                        let y = h - 46.0;
                        // As wide as their labels in this language (#192), short of Close.
                        let [fix_at, set_up_at] = winui::button_row_from_left(
                            &p,
                            &[("How to fix it", 14.0, 110.0), ("Set it up", 132.0, 110.0)],
                            8.0,
                            440.0 - 14.0 - 73.0 - 8.0,
                            200.0,
                        )[..] else {
                            unreachable!("two buttons")
                        };
                        if let Some(c) = first {
                            if let Some(why) = c.why
                                && winui::button_light(
                                    ui,
                                    r(o, fix_at.0, y, fix_at.1, 25.0),
                                    // i18n: button in Test browser integration: open the help page's section for the problem
                                    "How to fix it",
                                    ButtonKind::Normal,
                                    false,
                                )
                                .clicked()
                            {
                                crate::help::open_page(&mdm_ipc::extension::help_doc(why));
                            }
                            // Not from a portable copy, nor one in a temporary folder: neither
                            // registers (#818).
                            if c.why == Some("not-installed")
                                && mdm_ipc::portable_dir().is_none()
                                && !crate::extension::temporary_copy()
                                && winui::button_light(
                                    ui,
                                    r(o, set_up_at.0, y, set_up_at.1, 25.0),
                                    // i18n: button in Test browser integration: register MDM's helper with the browsers
                                    "Set it up",
                                    ButtonKind::Normal,
                                    false,
                                )
                                .clicked()
                            {
                                set_up = true;
                            }
                        }
                        let close = winui::button_light(
                            ui,
                            r(o, 440.0 - 14.0 - 73.0, y, 73.0, 25.0),
                            "Close",
                            ButtonKind::Default,
                            false,
                        );
                        if close.clicked() || winui::enter_pressed(ui) || winui::escape_pressed(ui)
                        {
                            Outcome::<()>::Closed
                        } else {
                            Outcome::Open
                        }
                    },
                );
                // Set it up runs on a thread of its own; the checks are read again once it's done.
                if set_up {
                    crate::extension::set_up(ctx);
                }
                if matches!(out, Outcome::Open) {
                    self.sub = Some(Sub::Test(tester));
                }
            }
        }
    }
}

// ---- pieces -----------------------------------------------------------------------------

/// Proxy / Socks this frame (#1616): "No proxy/socks" is chosen when it was clicked (or picked
/// with the keys), even while already on, or when the browser box changed while it is on; any
/// other mode, chosen or brought by Get System, ends the choice. A page only looked at changes
/// nothing, so the untouched default stays the default.
pub(crate) fn note_proxy_choice(s: &mut Settings, mode_was: u8, box_was: bool, clicked: bool) {
    if clicked || s.proxy_mode != mode_was || s.proxy_from_browser != box_was {
        s.proxy_none_chosen = s.proxy_mode == 0;
    }
}

/// Proxy / Socks → Manual proxy/socks configuration with no protocol ticked uses the proxy for
/// nothing, and the boxes start unticked (#1448: yt-dlp went straight to YouTube): chosen, or
/// found so when Options opens, it is ticked for http and https, as Get System ticks it.
pub(crate) fn tick_manual_protocols(s: &mut Settings) {
    if s.proxy_mode == 3 && !s.proxy_http && !s.proxy_https {
        s.proxy_http = true;
        s.proxy_https = true;
    }
}

/// Proxy / Socks → Get System: Windows' own proxy, if one is set (its HTTP one, else its SOCKS
/// one, #1558).
fn system_proxy() -> Option<crate::settings::SystemProxy> {
    #[cfg(windows)]
    return crate::win32::system_proxy().and_then(|v| crate::settings::parse_system_proxy(&v));
    // Linux and macOS: their desktops' proxy settings aren't read yet; Use system settings
    // reads the environment's (and macOS' settings) instead.
    #[cfg(not(windows))]
    None
}

/// Where Proxy / Socks → Test asks: Cloudflare's trace page answers with the address it saw
/// (`ip=…`), and nothing more is sent than that request.
const PROXY_PROBE: &str = "https://one.one.one.one/cdn-cgi/trace";

/// One request through `opts`' proxy, DNS and adapter (#1558): how long it took and the address
/// the server saw, or why it failed (with the proxy's own words: refused, a login it wants).
fn proxy_probe(opts: &mdm_engine::Options) -> Result<(std::time::Duration, String), String> {
    let url = url::Url::parse(PROXY_PROBE).map_err(|e| e.to_string())?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(async {
        let client = mdm_engine::http_client(opts, &url).map_err(|e| e.to_string())?;
        let start = std::time::Instant::now();
        let answer = tokio::time::timeout(std::time::Duration::from_secs(20), async {
            client
                .get(url.clone())
                .send()
                .await?
                .error_for_status()?
                .text()
                .await
        })
        .await
        // i18n: Options → Proxy / Socks: Test got no answer in time
        .map_err(|_| crate::i18n::t("No answer within 20 seconds.").to_owned())?
        .map_err(|e| error_chain(&e))?;
        let took = start.elapsed();
        let ip = answer
            .lines()
            .find_map(|l| l.strip_prefix("ip="))
            .map(str::trim)
            .filter(|ip| !ip.is_empty())
            .ok_or_else(|| {
                // i18n: Options → Proxy / Socks: Test's server answered without saying the address it saw
                crate::i18n::t("The test page didn't say the address it saw.").to_owned()
            })?;
        Ok((took, ip.to_owned()))
    })
}

/// What went wrong, as specifically as the error says: its innermost cause ("SOCKS error:
/// credentials not accepted"); reqwest's own line names only the request.
fn error_chain(e: &dyn std::error::Error) -> String {
    let mut last = e.to_string();
    let mut cause = e.source();
    while let Some(c) = cause {
        last = c.to_string();
        cause = c.source();
    }
    last
}

/// Proxy / Socks → Manual → Type chosen (#1558). An address typed with its scheme
/// (`socks5://host`) loses it, so the address and Type never say two things.
pub(crate) fn choose_proxy_kind(s: &mut Settings, kind: ProxyKind) {
    strip_proxy_scheme(s);
    s.proxy_kind = kind;
    tick_manual_protocols(s);
}

/// An address typed with a proxy's scheme (`socks5://host`, as the docs said before Type): the
/// scheme moves into Type and "Look up site names through the proxy", the address keeps the
/// host. Done when Options opens, so the page shows what the address says.
fn strip_proxy_scheme(s: &mut Settings) {
    let host = s.proxy_host.trim();
    if let Some((kind, remote)) = host
        .split_once("://")
        .and_then(|(scheme, _)| ProxyKind::from_scheme(scheme))
    {
        let rest = host.split_once("://").map(|(_, r)| r).unwrap_or_default();
        s.proxy_host = rest.trim_end_matches('/').to_owned();
        s.proxy_kind = kind;
        if kind.is_socks() {
            s.proxy_remote_dns = remote;
        }
    }
}

pub fn play_sound(file: &str) {
    if crate::offscreen() {
        return;
    }
    // Windows opens and reads the sound's file as it starts playing it (#1292: never on the
    // window's thread). Linux and macOS hand it to a program of their own (unix.rs).
    #[cfg(windows)]
    {
        let file = file.to_owned();
        crate::launch::spawn("sound", move || crate::win32::play_sound(&file));
    }
    #[cfg(unix)]
    crate::unix::play_sound(file);
}

/// A folder as the dialogs show it: the full path, as IDM's Options shows it, ending in the
/// system's separator (a backslash on Windows).
fn display_dir(dir: &std::path::Path) -> String {
    let s = dir.display().to_string();
    if s.ends_with(std::path::MAIN_SEPARATOR) {
        s
    } else {
        format!("{s}{}", std::path::MAIN_SEPARATOR)
    }
}

/// OK / Cancel at (x, y), OK only when `valid`.
/// Connection → DNS → Settings...: how it's asked, its servers, the fallback, a test.
fn dns_dialog(ui: &mut Ui, o: Pos2, e: &mut DnsEdit) -> Outcome<()> {
    use mdm_engine::dns::{Mode, Preset};
    let p = ui.painter().clone();
    let preset = Preset::by_id(&e.provider);
    // i18n: Options → DNS settings: heading over the ways of asking the DNS
    text(
        &p,
        o.x + 14.0,
        o.y + 22.0,
        crate::i18n::t("Ask it with:"),
        LIGHT_TEXT(),
    );
    let modes = [
        (1u8, Mode::Plain, "plain DNS"),
        (2, Mode::Tls, "DNS over TLS"),
        (3, Mode::Https, "DNS over HTTPS"),
    ];
    let mut clicked = Vec::new();
    for (row, (n, m, caption)) in modes.iter().enumerate() {
        let offered = preset.is_none_or(|p| p.offers(*m));
        let r = winui::radio_light(
            ui,
            o + vec2(24.0, 32.0 + 20.0 * row as f32),
            e.mode == *n,
            caption,
            offered,
        );
        if r.clicked() && offered {
            e.mode = *n;
        }
        clicked.push(r);
    }
    if let Some(i) = winui::radio_keys(ui, &clicked) {
        let (n, m, _) = modes[i];
        if preset.is_none_or(|p| p.offers(m)) {
            e.mode = n;
        }
    }
    let field = |ui: &mut Ui, y: f32, label: &str, value: &mut String, enabled: bool| {
        winui::text_right(
            &p,
            o.x + 130.0,
            o.y + y + 14.0,
            crate::i18n::t(label),
            LIGHT_TEXT(),
        );
        winui::edit_light(ui, r(o, 138.0, y, 248.0, 21.0), value, enabled, false);
    };
    let mode = settings::dns_mode(e.mode).unwrap_or(Mode::Https);
    match preset {
        // A service: its servers as they are, NextDNS's configuration ID to type.
        Some(pr) => {
            let shown = match mode {
                Mode::Plain => pr.plain.join(", "),
                Mode::Tls => pr.tls_name.to_owned(),
                Mode::Https => pr.doh.to_owned(),
            };
            // i18n: Options → DNS settings: label before the chosen service's server (an address)
            winui::text_right(
                &p,
                o.x + 130.0,
                o.y + 112.0,
                crate::i18n::t("Server:"),
                LIGHT_TEXT(),
            );
            let (rect, cut) = winui::label_into(
                &p,
                o.x + 138.0,
                o.y + 112.0,
                &shown,
                LIGHT_DISABLED(),
                o.x + 386.0,
                o.x + 138.0,
            );
            if cut {
                winui::full_on_hover(ui, rect, "dns-server", &shown);
            }
            if pr.id == "nextdns" {
                // i18n: Options → DNS settings: NextDNS's own configuration ID (optional)
                field(
                    ui,
                    122.0,
                    "Configuration ID:",
                    &mut e.nextdns_id,
                    mode != Mode::Plain,
                );
            }
        }
        // The user's own DNS.
        None => match mode {
            // i18n: Options → DNS settings: label before the DNS servers' addresses, as IP addresses
            Mode::Plain => field(ui, 98.0, "Servers:", &mut e.servers, true),
            Mode::Tls => {
                field(ui, 98.0, "Servers:", &mut e.servers, true);
                // i18n: Options → DNS over TLS: label before the name the server's certificate shows
                field(ui, 124.0, "Certificate name:", &mut e.tls_name, true);
            }
            Mode::Https => {
                // i18n: Options → DNS over HTTPS: label before the server's https:// address
                field(ui, 98.0, "Address:", &mut e.doh_url, true);
                // i18n: Options → DNS over HTTPS: label before the server's IP addresses, which may be left empty
                field(ui, 124.0, "IP addresses (optional):", &mut e.servers, true);
            }
        },
    }
    winui::checkbox_light(
        ui,
        o + vec2(14.0, 158.0),
        &mut e.fallback,
        // i18n: Options → DNS settings: checkbox: when the chosen DNS can't be reached, use the system's instead
        "If it can't be reached, use the system's DNS",
        true,
    );
    winui::paragraph(
        &p,
        o.x + 14.0,
        o.y + 192.0,
        // i18n: Options → DNS settings: what the DNS choice covers and what it doesn't
        crate::i18n::t(
            "Names in your hosts file and local names (single words, .local, .lan) stay with the system's DNS. Video pages and torrent trackers use the system's DNS for now.",
        ),
        LIGHT_TEXT(),
        o.x + 386.0,
        14.0,
    );
    let choice = e.choice();
    // Test: asks github.com through the choice, without falling back, on a thread of its own.
    let running = e.test.as_ref().is_some_and(|t| t.lock().unwrap().is_none());
    let kind = if choice.is_ok() && !running {
        ButtonKind::Normal
    } else {
        ButtonKind::Disabled
    };
    // i18n: button: asks the chosen DNS for an address, to see it works
    if winui::button_light(ui, r(o, 14.0, 232.0, 73.0, 21.0), "Test", kind, false).clicked()
        && let Ok(c) = &choice
    {
        let slot = std::sync::Arc::new(std::sync::Mutex::new(None));
        e.test = Some(slot.clone());
        let (c, ctx) = (c.clone(), ui.ctx().clone());
        // Through the network adapter downloads use (#35).
        let route = crate::settings::own_route();
        std::thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())
                .and_then(|rt| {
                    rt.block_on(mdm_engine::dns::test(&c, "github.com", &[], &route))
                        .map_err(|e| e.to_string())
                });
            let line = match result {
                Ok((took, ips)) => (
                    crate::i18n::fmt(
                        // i18n: Options → DNS settings: the test's answer; {ms} milliseconds, {ip} the address found
                        crate::i18n::t("Answered in {ms} ms: {ip}"),
                        &[
                            ("ms", &crate::i18n::integer(took.as_millis() as u64)),
                            (
                                "ip",
                                &ips.first().map(|i| i.to_string()).unwrap_or_default(),
                            ),
                        ],
                    ),
                    true,
                ),
                Err(why) => (why, false),
            };
            *slot.lock().unwrap() = Some(line);
            ctx.request_repaint();
        });
    }
    let status = match (&choice, &e.test) {
        (Err(why), _) => Some((why.clone(), false)),
        (Ok(_), Some(t)) => Some(t.lock().unwrap().clone().unwrap_or_else(|| {
            // i18n: Options → DNS settings: the test is running
            (crate::i18n::t("Asking...").to_owned(), true)
        })),
        _ => None,
    };
    if let Some((line, ok)) = status {
        let color = if ok {
            LIGHT_TEXT()
        } else {
            crate::theme::colors().error_strong
        };
        let (rect, cut) = winui::label_into(
            &p,
            o.x + 95.0,
            o.y + 247.0,
            &line,
            color,
            o.x + 386.0,
            o.x + 95.0,
        );
        if cut {
            winui::full_on_hover(ui, rect, "dns-test", &line);
        }
    }
    ok_cancel(ui, o, 238.0, 278.0, choice.is_ok())
}

/// Accounts → Add...: the service, a token (or user name and password) typed in, and the sign-in
/// on its thread (#44).
struct AccountEdit {
    service: mdm_debrid::ServiceKind,
    token: String,
    user: String,
    password: String,
    signin: crate::debrid::SignIn,
}

/// It starts on the first service Options lists (not `ServiceKind`'s default, Real-Debrid,
/// which saved accounts fall back to).
impl Default for AccountEdit {
    fn default() -> Self {
        AccountEdit {
            service: mdm_debrid::ServiceKind::ALL[0],
            token: String::new(),
            user: String::new(),
            password: String::new(),
            signin: Default::default(),
        }
    }
}

/// Accounts → Add...: sign in by code in the browser (Real-Debrid's device flow, AllDebrid's PIN),
/// with the user name and password (Mega-Debrid), or paste the API token (Premiumize: its API key
/// only); the account is checked before it is kept.
fn account_dialog(ui: &mut Ui, o: Pos2, e: &mut AccountEdit) -> Outcome<settings::DebridAccount> {
    use crate::debrid::SignInState as S;
    let p = ui.painter().clone();
    let ctx = ui.ctx().clone();
    let state = e.signin.get();
    let busy = matches!(state, S::Starting | S::Waiting { .. } | S::Checking);
    // What the sign-in text took beyond its three lines: everything under it moves down.
    let extra = crate::dialogs::grow_extra(&ctx, "opt-account");
    // i18n: Options → Add an account: label before the choice of debrid service
    text(
        &p,
        o.x + 14.0,
        o.y + 25.0,
        crate::i18n::t("Service:"),
        LIGHT_TEXT(),
    );
    let all = mdm_debrid::ServiceKind::ALL;
    let names: Vec<&str> = all.iter().map(|k| k.name()).collect();
    let at = all.iter().position(|k| *k == e.service).unwrap_or(0);
    if let Some(i) = winui::combo_light(
        ui,
        r(o, 90.0, 12.0, 200.0, 21.0),
        &names,
        at,
        !busy,
        "opt-account-service",
    ) && all[i] != e.service
    {
        // Another service: what was signed in to (or typed) belongs to the one before.
        e.service = all[i];
        e.token.clear();
        e.user.clear();
        e.password.clear();
        *e.signin.state.lock().unwrap() = S::Idle;
    }
    let by_code = e.service.signs_in_by_code();
    let kind = |on: bool| {
        if on {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        }
    };
    if e.service.signs_in_with_password() {
        password_signin(ui, o, e, busy);
    }
    // i18n: button: sign in to the debrid service in the browser, by typing a code there
    else if winui::button_light(
        ui,
        r(o, 14.0, 44.0, 220.0, 23.0),
        "Sign in in the browser",
        kind(!busy && by_code),
        false,
    )
    .clicked()
    {
        e.signin
            .stop
            .store(false, std::sync::atomic::Ordering::Relaxed);
        e.signin.by_code(e.service, &ctx);
    }
    if let S::Waiting { code, page, until } = &state {
        // The code, large, to type at the service's page.
        let code_font = egui::FontId::monospace(crate::theme::metrics().font_code);
        let code_w = winui::text_width_font(&p, code_font.clone(), code);
        // At the leading edge: mirrored in a right-to-left interface, as the buttons are.
        p.text(
            winui::at(o + vec2(14.0, 78.0), code_w),
            egui::Align2::LEFT_TOP,
            code,
            code_font,
            LIGHT_TEXT(),
        );
        // The buttons as wide as their labels in this language (#192), short of the code.
        let code_end = 14.0 + code_w;
        let [copy_at, open_at] = winui::button_row(
            &p,
            &[("Copy code", 200.0, 90.0), ("Open the page", 296.0, 110.0)],
            6.0,
            (code_end + 12.0).min(200.0),
            200.0,
        )[..] else {
            unreachable!("two buttons")
        };
        // i18n: button: copy the sign-in code
        if winui::button_light(
            ui,
            r(o, copy_at.0, 80.0, copy_at.1, 21.0),
            "Copy code",
            ButtonKind::Normal,
            false,
        )
        .clicked()
        {
            crate::copy_text(&ctx, code.clone());
        }
        // i18n: button: open the service's page where the code is typed
        if winui::button_light(
            ui,
            r(o, open_at.0, 80.0, open_at.1, 21.0),
            "Open the page",
            ButtonKind::Normal,
            false,
        )
        .clicked()
        {
            open_page(page);
        }
        let left = until
            .saturating_duration_since(std::time::Instant::now())
            .as_secs();
        let lines = winui::paragraph(
            &p,
            o.x + 14.0,
            o.y + 120.0,
            &crate::i18n::fmt(
                // i18n: Options → Add an account: waiting while the user types the code at the service's page; {page} its address, {time} minutes:seconds left
                crate::i18n::t(
                    "Type this code at {page} and allow MDM; waiting for you (the code expires in {time}).",
                ),
                &[
                    ("page", &crate::i18n::ltr(page)),
                    ("time", &format!("{}:{:02}", left / 60, left % 60)),
                ],
            ),
            LIGHT_TEXT(),
            o.x + 406.0,
            14.0,
        );
        // Three lines fit above the token's label; a longer page or language grows the dialog.
        crate::dialogs::grow_px(&ctx, "opt-account", lines.saturating_sub(3) as f32 * 14.0);
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
    } else {
        crate::dialogs::grow_px(&ctx, "opt-account", 0.0);
    }
    let label = if e.service.signs_in_with_password() {
        // i18n: Options → Add an account: label before the field for an API key the user made at the service (Mega-Debrid: My Account → API Key; the other way to sign in)
        crate::i18n::t("Or paste an application's API key:")
    } else if by_code {
        // i18n: Options → Add an account: label before the field for the service's API token (the other way to sign in)
        crate::i18n::t("Or paste your API token:")
    } else {
        // i18n: Options → Add an account: label before the field for the service's API key (Premiumize: the only way to sign in; the key is on the service's Account page)
        crate::i18n::t("Paste your API key (from the service's Account page):")
    };
    text(&p, o.x + 14.0, o.y + 178.0 + extra, label, LIGHT_TEXT());
    // As wide as its label in this language (#192); the box ends 6 px before it.
    let (use_x, use_w) =
        winui::buttons_to_right(&p, 406.0, 0.0, &[("Use the token", 106.0)], 200.0)[0];
    winui::password_light(
        ui,
        r(o, 14.0, 186.0 + extra, use_x - 6.0 - 14.0, 21.0),
        &mut e.token,
        !busy,
    );
    // i18n: button: sign in with the token typed in
    if winui::button_light(
        ui,
        r(o, use_x, 186.0 + extra, use_w, 21.0),
        "Use the token",
        kind(!busy && !e.token.trim().is_empty()),
        false,
    )
    .clicked()
    {
        e.signin.by_token(e.service, e.token.clone(), &ctx);
    }
    // i18n: button: open the service's page that shows the user's API token
    if winui::button_light(
        ui,
        r(
            o,
            14.0,
            212.0 + extra,
            winui::button_fit_width(&p, "Find my token", 160.0, 392.0),
            21.0,
        ),
        "Find my token",
        ButtonKind::Normal,
        false,
    )
    .clicked()
    {
        open_page(e.service.token_page());
    }
    let (line, ok) = match &state {
        // i18n: Options → Add an account: the sign-in is starting or being checked
        S::Starting | S::Checking => (crate::i18n::t("Asking the service...").to_owned(), true),
        // Signed in by a key that names no account (Mega-Debrid's application keys).
        S::Done { user, state, .. } if user.is_empty() => (
            crate::i18n::fmt(
                // i18n: Options → Add an account: signed in, the service gives no account name; {state} premium or not
                crate::i18n::t("Signed in ({state})"),
                &[("state", state)],
            ),
            true,
        ),
        S::Done { user, state, .. } => (
            crate::i18n::fmt(
                // i18n: Options → Add an account: signed in; {user} the account's name, {state} premium or not
                crate::i18n::t("Signed in as {user} ({state})"),
                &[("user", &crate::i18n::ltr(user)), ("state", state)],
            ),
            true,
        ),
        S::Failed(why) => (why.clone(), false),
        _ => (String::new(), true),
    };
    let color = if ok {
        LIGHT_TEXT()
    } else {
        crate::theme::colors().error_strong
    };
    let (rect, cut) = winui::label_into(
        &p,
        o.x + 14.0,
        o.y + 252.0 + extra,
        &line,
        color,
        o.x + 406.0,
        o.x + 14.0,
    );
    if cut {
        winui::full_on_hover(ui, rect, "opt-account-state", &line);
    }
    let done = matches!(state, S::Done { .. });
    match ok_cancel(ui, o, 252.0, 266.0 + extra, done) {
        Outcome::Done(()) => match state {
            S::Done {
                user,
                state,
                credential,
            } => Outcome::Done(settings::DebridAccount {
                id: 0,
                service: e.service,
                enabled: true,
                user,
                state,
                secret: credential,
            }),
            _ => Outcome::Open,
        },
        Outcome::Closed => Outcome::Closed,
        Outcome::Open => Outcome::Open,
    }
}

/// Accounts → Add...: the user name and password a service signs in with (Mega-Debrid), where
/// the others have "Sign in in the browser". Kept sealed, as the tokens are.
fn password_signin(ui: &mut Ui, o: Pos2, e: &mut AccountEdit, busy: bool) {
    let p = ui.painter().clone();
    // The fields start after the longer label in this language (#192).
    // i18n: Options → Add an account: label before the field for the user name at the debrid service
    let user_label = crate::i18n::t("User name:");
    // i18n: Options → Add an account: label before the field for the password at the debrid service
    let password_label = crate::i18n::t("Password:");
    let x =
        (14.0 + winui::text_width(&p, user_label).max(winui::text_width(&p, password_label)) + 8.0)
            .min(200.0);
    text(&p, o.x + 14.0, o.y + 57.0, user_label, LIGHT_TEXT());
    winui::edit_light(
        ui,
        r(o, x, 44.0, 300.0 - x + 14.0, 21.0),
        &mut e.user,
        !busy,
        false,
    );
    text(&p, o.x + 14.0, o.y + 85.0, password_label, LIGHT_TEXT());
    winui::password_light(
        ui,
        r(o, x, 72.0, 300.0 - x + 14.0, 21.0),
        &mut e.password,
        !busy,
    );
    let ready = !busy && !e.user.trim().is_empty() && !e.password.is_empty();
    // i18n: button: sign in to the debrid service with the user name and password typed in
    if winui::button_light(
        ui,
        r(
            o,
            x,
            100.0,
            winui::button_fit_width(&p, "Sign in", 90.0, 300.0),
            21.0,
        ),
        "Sign in",
        if ready {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        },
        false,
    )
    .clicked()
    {
        let ctx = ui.ctx().clone();
        e.signin.by_password(
            e.service,
            e.user.trim().to_owned(),
            e.password.clone(),
            &ctx,
        );
    }
    winui::paragraph(
        &p,
        o.x + 14.0,
        o.y + 130.0,
        // i18n: Options → Add an account: a note under the user name and password fields (Mega-Debrid bans the address for some minutes after a few wrong passwords)
        crate::i18n::t(
            "After a few wrong passwords the service blocks this connection for some minutes.",
        ),
        LIGHT_TEXT(),
        o.x + 406.0,
        14.0,
    );
}

/// Open a service's web page in the browser (never in an off-screen test run).
fn open_page(url: &str) {
    crate::launch::open_page(url);
}

/// A list of sites from a file (Download panels' Import, #424): text, and no more than a list
/// could be.
fn read_sites_file(path: &std::path::Path) -> std::io::Result<String> {
    use std::io::Read as _;
    let mut text = Vec::new();
    std::fs::File::open(path)?
        .take(1 << 20)
        .read_to_end(&mut text)?;
    String::from_utf8(text).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

/// Downloads → Customize "Download progress" dialog → Edit... (#1041): whether a download's
/// progress window opens when it starts, minimized or not (#1966), and where to find it when it
/// doesn't; and whether several download windows (progress, Download complete) open over each other
/// or side by side in a corner of the screen (#3020).
fn progress_dialog(
    ui: &mut Ui,
    o: Pos2,
    show: &mut bool,
    minimized: &mut bool,
    side_by_side: &mut bool,
) -> Outcome<()> {
    let p = ui.painter().clone();
    let mut choice = match (*show, *minimized) {
        (false, _) => 2,
        (true, true) => 1,
        (true, false) => 0,
    };
    winui::paragraph(
        &p,
        o.x + 14.0,
        o.y + 16.0,
        crate::i18n::t("Show download progress dialog when a download starts"),
        LIGHT_TEXT(),
        o.x + 386.0,
        14.0,
    );
    let normal = winui::radio_light(ui, o + vec2(28.0, 44.0), choice == 0, "Show normally", true);
    let min = winui::radio_light(
        ui,
        o + vec2(28.0, 66.0),
        choice == 1,
        "Show minimized",
        true,
    );
    let off = winui::radio_light(ui, o + vec2(28.0, 88.0), choice == 2, "Don't show", true);
    if normal.clicked() {
        choice = 0;
    } else if min.clicked() {
        choice = 1;
    } else if off.clicked() {
        choice = 2;
    }
    if let Some(i) = winui::radio_keys(ui, &[normal, min, off]) {
        choice = i;
    }
    (*show, *minimized) = match choice {
        0 => (true, false),
        1 => (true, true),
        _ => (false, false),
    };
    if choice == 1 {
        // i18n: the progress window's setting: it starts minimized
        winui::paragraph(
            &p,
            o.x + 14.0,
            o.y + 120.0,
            crate::i18n::t(
                "Minimized, the window waits on the taskbar and doesn't take the focus.",
            ),
            LIGHT_TEXT(),
            o.x + 386.0,
            14.0,
        );
    } else if choice == 2 {
        winui::paragraph(
            &p,
            o.x + 14.0,
            o.y + 120.0,
            crate::i18n::t(
                "When it is off, downloads go on in the main window's list. Double-click one there to see its progress.",
            ),
            LIGHT_TEXT(),
            o.x + 386.0,
            14.0,
        );
    }
    winui::paragraph(
        &p,
        o.x + 14.0,
        o.y + 168.0,
        // i18n: Options → Downloads → Edit...: over two choices, how the progress and Download complete windows open when there are several: "Over each other" or "Side by side in a corner of the screen"
        crate::i18n::t("When several download windows are open"),
        LIGHT_TEXT(),
        o.x + 386.0,
        14.0,
    );
    let fixed = windows_place_note();
    let over = winui::radio_light(
        ui,
        o + vec2(28.0, 196.0),
        !*side_by_side || fixed.is_some(),
        // i18n: Options → Downloads → Edit...: several download windows open over each other, each a small step further down and to the side, like a fan of cards, so that every title bar can be seen
        "Over each other, a step apart",
        fixed.is_none(),
    );
    let beside = winui::radio_light(
        ui,
        o + vec2(28.0, 218.0),
        *side_by_side && fixed.is_none(),
        // i18n: Options → Downloads → Edit...: several download windows open one beside the other in the bottom corner of the screen, none over another
        "Side by side in a corner of the screen",
        fixed.is_none(),
    );
    if over.clicked() {
        *side_by_side = false;
    } else if beside.clicked() {
        *side_by_side = true;
    }
    if let Some(i) = winui::radio_keys(ui, &[over, beside]) {
        *side_by_side = i == 1;
    }
    if let Some(note) = fixed {
        winui::paragraph(
            &p,
            o.x + 14.0,
            o.y + 242.0,
            note,
            LIGHT_TEXT(),
            o.x + 386.0,
            14.0,
        );
    }
    ok_cancel(ui, o, 232.0, PROGRESS_DIALOG_H - 32.0, true)
}

/// The Download progress dialog's height: with room for [`windows_place_note`] where there is one.
const PROGRESS_DIALOG_H: f32 = if cfg!(any(target_os = "linux", target_os = "macos")) {
    312.0
} else {
    276.0
};

/// Why the choice of how several download windows open does nothing here, if it doesn't: Wayland
/// lets no program place its windows, and on macOS MDM doesn't read the screen's free area (the
/// corner to put them in).
fn windows_place_note() -> Option<&'static str> {
    #[cfg(target_os = "linux")]
    if crate::unix::on_wayland() {
        // i18n: Options → Downloads → Edit..., Linux: under two greyed choices of how several download windows open (Wayland is a display system's name)
        return Some(crate::i18n::t(
            "On Wayland, your desktop decides where windows open.",
        ));
    }
    if cfg!(target_os = "macos") {
        // i18n: Options → Downloads → Edit..., macOS: under two greyed choices of how several download windows open
        return Some(crate::i18n::t(
            "On macOS, they always open over each other.",
        ));
    }
    None
}

pub(crate) fn ok_cancel(ui: &mut Ui, o: Pos2, x: f32, y: f32, valid: bool) -> Outcome<()> {
    let kind = if valid {
        ButtonKind::Default
    } else {
        ButtonKind::Disabled
    };
    // A phone: the two big across the window (its right edge is the buttons' and its margin).
    let (ok_at, cancel_at) = crate::app::phone::pair_or(
        ui.ctx(),
        o,
        y,
        x + 81.0 + 73.0 + 11.0,
        r(o, x, y, 73.0, 21.0),
        r(o, x + 81.0, y, 73.0, 21.0),
    );
    let ok = winui::button_light(ui, ok_at, "OK", kind, false).clicked();
    let cancel = winui::button_light(ui, cancel_at, "Cancel", ButtonKind::Normal, false).clicked();
    if cancel || winui::escape_pressed(ui) {
        Outcome::Closed
    } else if valid && (ok || winui::enter_pressed(ui)) {
        Outcome::Done(())
    } else {
        Outcome::Open
    }
}

/// A row of tabs as shown: IDM's measured tabs in English; a translation's sized by its labels
/// (each label centred, the room left over shared out), so the row keeps its span (x 8..419)
/// and no label is cut.
fn tab_row(
    p: &egui::Painter,
    row: &[(usize, &'static str, f32, f32, f32)],
    measured: bool,
) -> Vec<(usize, &'static str, f32, f32, f32)> {
    // `measured`: the row's English positions are IDM's (a row of ours is sized as a translation).
    if measured && row.iter().all(|t| crate::i18n::t(t.1) == t.1) {
        return row.to_vec();
    }
    let (left, right) = (row[0].2, row[row.len() - 1].3);
    let widths: Vec<f32> = row
        .iter()
        .map(|t| winui::text_width(p, crate::i18n::t(t.1)).ceil())
        .collect();
    let total: f32 = widths.iter().map(|w| w + 16.0).sum();
    let spare = ((right - left - total) / row.len() as f32).floor();
    let padded: Vec<f32> = widths.iter().map(|w| w + 16.0).collect();
    let cap = winui::width_cap(&padded, right - left);
    let mut x0 = left;
    row.iter()
        .zip(&widths)
        .enumerate()
        .map(|(k, (t, w))| {
            let x1 = if k + 1 == row.len() {
                right
            } else if spare < 0.0 {
                // Too wide for the strip: the narrow tabs keep their width, the wide ones share
                // the rest (their labels cut where drawn).
                x0 + (w + 16.0).min(cap)
            } else {
                x0 + w + 16.0 + spare
            };
            let tab = (t.0, t.1, x0, x1, x0 + ((x1 - x0 - w) / 2.0).floor());
            x0 = x1;
            tab
        })
        .collect()
}

/// The sections a phone lists (page, tab title), in the tabs' order. Not on Android: Sounds (no
/// sound player there yet) and Remote (no desktop browser add-on to pair with a phone's MDM).
const PHONE_SECTIONS: [(usize, &str); 10] = [
    (0, "General"),
    (1, "File types"),
    (2, "Save to"),
    (3, "Downloads"),
    (4, "Connection"),
    (5, "Proxy / Socks"),
    (6, "Sites Logins"),
    (7, "Accounts"),
    (9, "Regional"),
    (10, "Archives"),
];

/// A row of the phone's list of sections.
const PHONE_ROW: f32 = 52.0;

/// How far a section's page moves left on a phone (its tabs' frame isn't drawn there).
const PHONE_PAGE_SHIFT: f32 = 9.0;

impl OptionsDialog {
    /// Whether Keep download statistics was unticked and its question answered Yes: the
    /// record is to be deleted, as Options closes with OK (#2434).
    pub fn take_delete_stats(&mut self) -> bool {
        std::mem::take(&mut self.delete_stats)
    }

    /// Whether the phone's list asked for the Helpers window since the last call.
    pub fn take_programs_asked(&mut self) -> bool {
        std::mem::take(&mut self.programs_asked)
    }

    /// A phone's Options (phone.rs): its sections as rows a finger can hit, each opening its page
    /// ([`PHONE_SECTIONS`]); OK and Cancel under them.
    fn phone_list(&mut self, ui: &mut Ui, o: Pos2, width: f32) -> Outcome<()> {
        let p = ui.painter().clone();
        let mut y = 8.0;
        // The sections, then Helpers (yt-dlp, ffmpeg, gallery-dl: a window of its own, as on
        // the desktop, where Download video's Helpers... opens it).
        let rows = PHONE_SECTIONS
            .iter()
            .map(|(p, l)| (Some(*p), *l))
            // Helpers (installing and updating them) only where they may update (edition.rs).
            .chain(crate::edition::SELF_UPDATE.then_some((None, "Helpers")));
        for (page, label) in rows {
            let row = r(o, 0.0, y, width, PHONE_ROW);
            let resp = ui.interact(
                row,
                egui::Id::unique(("options-section", label)),
                egui::Sense::click(),
            );
            if resp.is_pointer_button_down_on() {
                p.rect_filled(row, 0.0, crate::theme::colors().toolbar_pressed);
            }
            let text = crate::i18n::t(label);
            winui::expose(&resp, egui::Role::Button, text, true, None);
            winui::text_font(
                &p,
                egui::FontId::new(16.0, winui::tahoma().family),
                o.x + 16.0,
                o.y + y + PHONE_ROW / 2.0 + 6.0,
                text,
                winui::TEXT(),
            );
            winui::text_font(
                &p,
                egui::FontId::new(16.0, winui::tahoma().family),
                o.x + width - 28.0,
                o.y + y + PHONE_ROW / 2.0 + 6.0,
                if crate::i18n::rtl() { "‹" } else { "›" },
                winui::MUTED(),
            );
            p.hline(
                r(o, 16.0, y + PHONE_ROW - 1.0, width - 16.0, 1.0).x_range(),
                o.y + y + PHONE_ROW - 0.5,
                egui::Stroke::new(1.0, winui::HEADER_LINE()),
            );
            if resp.clicked() {
                match page {
                    Some(page) => {
                        self.page = page;
                        self.phone_section = true;
                    }
                    None => self.programs_asked = true,
                }
            }
            y += PHONE_ROW;
        }
        y += 16.0;
        let half = (width - 32.0 - 8.0) / 2.0;
        let ok = winui::button_light(
            ui,
            r(o, 16.0, y, half, 44.0),
            "OK",
            ButtonKind::Default,
            false,
        )
        .clicked();
        let cancel = winui::button_light(
            ui,
            r(o, 16.0 + half + 8.0, y, half, 44.0),
            "Cancel",
            ButtonKind::Normal,
            false,
        )
        .clicked();
        if cancel || winui::escape_pressed(ui) {
            Outcome::Closed
        } else if ok {
            Outcome::Done(())
        } else {
            Outcome::Open
        }
    }
}

/// The two-row tab strip and the page frame; returns the page clicked.
fn tabs(ui: &mut Ui, o: Pos2, page: usize) -> Option<usize> {
    // (page, label, x0, x1, label x): the rows never move sideways, only swap front and back.
    // Remote (#141, ours) joins the first row, which is sized by its labels since.
    const G: [(usize, &str, f32, f32, f32); 6] = [
        // i18n: tab title: general settings
        (0, crate::i18n::mark("General"), 8.0, 82.0, 26.0),
        // i18n: tab title
        (1, crate::i18n::mark("File types"), 82.0, 166.0, 101.0),
        // i18n: tab title: where downloads are saved
        (2, crate::i18n::mark("Save to"), 166.0, 241.0, 185.0),
        // i18n: tab title: download settings
        (3, crate::i18n::mark("Downloads"), 241.0, 330.0, 260.0),
        // i18n: tab title: connection settings
        (4, crate::i18n::mark("Connection"), 330.0, 419.0, 349.0),
        (
            REMOTE_PAGE,
            // i18n: tab title: control MDM from a phone or another computer on the local network
            crate::i18n::mark("Remote"),
            380.0,
            419.0,
            390.0,
        ),
    ];
    // IDM's Dial Up / VPN tab is gone (D-021: no modem support; it did nothing); ours, Regional
    // (how dates and times are written), Accounts (#44, debrid services) and Archives (#37) share
    // the row, sized by their labels.
    const P: [(usize, &str, f32, f32, f32); 6] = [
        // i18n: tab title
        (5, crate::i18n::mark("Proxy / Socks"), 8.0, 104.0, 20.0),
        // i18n: tab title: user names and passwords for sites
        (6, crate::i18n::mark("Sites Logins"), 104.0, 192.0, 116.0),
        // i18n: tab title: the user's debrid service accounts (Real-Debrid…)
        (7, crate::i18n::mark("Accounts"), 192.0, 265.0, 204.0),
        // i18n: tab title: sound settings
        (8, crate::i18n::mark("Sounds"), 265.0, 336.0, 279.0),
        // i18n: tab title: how dates and times are written (date order, 12- or 24-hour clock)
        (9, crate::i18n::mark("Regional"), 336.0, 380.0, 350.0),
        // i18n: tab title: extracting downloaded archives, and Link grabber
        (10, crate::i18n::mark("Archives"), 380.0, 419.0, 390.0),
    ];
    let p = ui.painter().clone();
    let border = winui::HEADER_LINE();
    let (g, pr) = (tab_row(&p, &G, false), tab_row(&p, &P, false));
    let first_row = page < 5 || page == REMOTE_PAGE;
    let (front, back): (&[_], &[_]) = if first_row { (&g, &pr) } else { (&pr, &g) };
    let mut clicked = None;
    // The pages' order on the strip (Remote closes the first row), for the arrows and for a
    // screen reader's "tab n of 12" (#1407).
    const ORDER: [usize; 12] = [0, 1, 2, 3, 4, 11, 5, 6, 7, 8, 9, 10];
    // The strip as one tab list in the accessibility tree, the tabs its children: UI Automation
    // and AT-SPI read a tab's "of n" from its container, never from the tab itself — so the
    // count is the strip's, as the download list carries its rows' (list.rs, #1407).
    let mut strip_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(winui::rect(Rect::from_min_max(
                o + vec2(6.0, 8.0),
                o + vec2(423.0, 46.0),
            )))
            .accessibility_role(egui::accesskit::Role::TabList),
    );
    ui.ctx().accesskit_node_builder(strip_ui.unique_id(), |n| {
        n.set_size_of_set(ORDER.len());
    });
    let mut tab = |ui: &mut Ui,
                   (i, label, x0, x1, lx): (usize, &str, f32, f32, f32),
                   top: f32,
                   base: f32,
                   sel: bool| {
        let (x0, x1) = if sel {
            (x0 - if x0 <= 8.0 { 2.0 } else { 1.0 }, x1 + 2.0)
        } else {
            (x0, x1)
        };
        let bottom = if sel { 45.0 } else { top + 17.0 };
        // From the leading edge: the first tab at the right in RTL.
        let rc = winui::rect(Rect::from_min_max(
            o + vec2(x0, top),
            o + vec2(x1 + 1.0, bottom + 1.0),
        ));
        // The strip is one Tab stop, the chosen tab (Windows' tab control); the arrows move.
        let sense = if sel {
            Sense::click()
        } else {
            winui::pointer_only()
        };
        let resp = ui.interact(rc, egui::Id::unique(("opt-tab", i)), sense);
        winui::expose(
            &resp,
            egui::Role::Tab,
            crate::i18n::t(label),
            true,
            Some(sel),
        );
        winui::position_in_set(
            &resp,
            ORDER.iter().position(|p| *p == i).unwrap_or(i),
            ORDER.len(),
        );
        let resp = winui::enter_is_not_a_click(ui, resp);
        if resp.clicked() && !sel {
            clicked = Some(i);
        }
        if sel {
            winui::keep_keys(ui, &resp, true, false, false);
            if resp.has_focus() {
                // Left / Right (mirrored in RTL), Home / End through the pages in order.
                let at = ORDER.iter().position(|p| *p == i).unwrap_or(0) as isize;
                let fwd = if winui::rtl() { -1 } else { 1 };
                let to = if winui::take_key(ui, egui::Key::ArrowRight) {
                    Some(at + fwd)
                } else if winui::take_key(ui, egui::Key::ArrowLeft) {
                    Some(at - fwd)
                } else if winui::take_key(ui, egui::Key::Home) {
                    Some(0)
                } else if winui::take_key(ui, egui::Key::End) {
                    Some(ORDER.len() as isize - 1)
                } else {
                    None
                };
                if let Some(to) = to {
                    let next = ORDER[to.clamp(0, ORDER.len() as isize - 1) as usize];
                    clicked = Some(next);
                    // The keys stay on the strip: the new tab takes the focus.
                    ui.memory_mut(|m| m.request_focus(egui::Id::unique(("opt-tab", next))));
                }
            }
        }
        let face = if sel {
            LIGHT_PAGE()
        } else if resp.hovered() {
            winui::TAB_HOT()
        } else {
            winui::TAB_UNSELECTED()
        };
        fill(&p, o.x + x0, o.y + top, o.x + x1, o.y + bottom, face);
        fill(
            &p,
            o.x + x0 + 1.0,
            o.y + top,
            o.x + x1 - 1.0,
            o.y + top,
            border,
        );
        fill(
            &p,
            o.x + x0,
            o.y + top + 1.0,
            o.x + x0,
            o.y + bottom,
            border,
        );
        fill(
            &p,
            o.x + x1,
            o.y + top + 1.0,
            o.x + x1,
            o.y + bottom,
            border,
        );
        // A translated row too wide for the strip has narrower tabs (`tab_row`): their labels are
        // cut with "..." and shown whole on hover.
        let full = crate::i18n::t(label);
        let shown = winui::ellipsize(&p, &winui::tahoma(), full, x1 - x0 - 6.0);
        if shown == full {
            text(&p, o.x + lx, o.y + base, full, LIGHT_TEXT());
        } else {
            let w = winui::text_width(&p, &shown);
            let lx = x0 + ((x1 - x0 - w) / 2.0).floor();
            let rc = text(&p, o.x + lx, o.y + base, &shown, LIGHT_TEXT());
            winui::full_on_hover(ui, rc, ("opt-tab-label", i), full);
        }
        winui::show_focus(ui, &resp, rc.shrink(2.0));
    };
    for t in back {
        tab(&mut strip_ui, *t, 9.0, 22.0, false);
    }
    for t in front.iter().filter(|t| t.0 != page) {
        tab(&mut strip_ui, *t, 27.0, 40.0, false);
    }
    // Page frame (x 6..421, y 45..468) with its shadow, then the selected tab over its top.
    fill(
        &p,
        o.x + 6.0,
        o.y + 45.0,
        o.x + 421.0,
        o.y + 468.0,
        LIGHT_PAGE(),
    );
    fill(&p, o.x + 6.0, o.y + 45.0, o.x + 421.0, o.y + 45.0, border);
    fill(&p, o.x + 6.0, o.y + 468.0, o.x + 421.0, o.y + 468.0, border);
    fill(&p, o.x + 6.0, o.y + 45.0, o.x + 6.0, o.y + 468.0, border);
    fill(
        &p,
        o.x + 421.0,
        o.y + 45.0,
        o.x + 421.0,
        o.y + 468.0,
        border,
    );
    let shadow = winui::TAB_UNSELECTED();
    fill(
        &p,
        o.x + 422.0,
        o.y + 45.0,
        o.x + 423.0,
        o.y + 469.0,
        shadow,
    );
    fill(&p, o.x + 6.0, o.y + 469.0, o.x + 423.0, o.y + 469.0, shadow);
    if let Some(t) = front.iter().find(|t| t.0 == page) {
        tab(&mut strip_ui, *t, 25.0, 38.0, true);
    }
    clicked
}

/// Page header: the icon, the title (bold, right-aligned as IDM's) and the etched rule.
#[allow(clippy::too_many_arguments)]
fn header(
    ui: &mut Ui,
    o: Pos2,
    icon: Icon,
    title: &str,
    bold: bool,
    ink_x: f32,
    rule_x0: f32,
    rule_x1: f32,
) {
    let p = ui.painter().clone();
    icon.image(true).paint_at(ui, r(o, 21.0, 54.0, 32.0, 32.0));
    let font = if bold {
        winui::tahoma_bold()
    } else {
        winui::tahoma()
    };
    // A translation ends where the English ends ([`page_title`]); one that would reach the icon
    // there (Russian's Sites Logins, #2250) takes two lines beside it, above the rule.
    let end = ink_x + winui::text_width_font(&p, font.clone(), title);
    let room = end - TITLE_FROM;
    let (lines, w) = page_title_lines(&p, font.clone(), title, room);
    if lines.len() == 1 && w <= room {
        page_title(&p, font, o.x + ink_x, o.y + 69.0, title);
    } else {
        // A line still wider than the room (no place to break it) ends in "...".
        let lines: Vec<String> = lines
            .iter()
            .map(|l| winui::ellipsize(&p, &font, l, room))
            .collect();
        let w = lines
            .iter()
            .map(|l| winui::text_width_font(&p, font.clone(), l))
            .fold(0.0, f32::max);
        for (i, line) in lines.iter().enumerate() {
            let y = TITLE_LAST_LINE - TITLE_ROW * (lines.len() - 1 - i) as f32;
            winui::text_font(&p, font.clone(), o.x + end - w, o.y + y, line, LIGHT_TEXT());
        }
    }
    winui::etched_h(&p, o.x + rule_x0, o.y + 78.0, rule_x1 - rule_x0 + 2.0);
}

/// Where a page's title may start: 8 px after its icon (x 21..53).
const TITLE_FROM: f32 = 53.0 + 8.0;
/// A title in two lines: the second's baseline, its descenders clear of the rule (y 78), and
/// the rows' distance (bold Tahoma's 15 px less a pixel, to stay off the page's top).
const TITLE_LAST_LINE: f32 = 74.0;
const TITLE_ROW: f32 = 14.0;

/// A page title, right-aligned as IDM's: English at its measured pen `x`, a translation ending
/// where the English ends (in RTL: starting there, at the mirrored edge).
fn page_title(p: &egui::Painter, font: egui::FontId, x: f32, baseline: f32, english: &str) {
    let shown = crate::i18n::t(english);
    let x = if shown == english {
        x
    } else {
        let end = x + winui::text_width_font(p, font.clone(), english);
        end - winui::text_width_font(p, font.clone(), shown)
    };
    winui::text_font(p, font, x, baseline, shown, LIGHT_TEXT());
}

/// `english` translated, as [`page_title_ending`] draws it in `room` px: one line where it fits,
/// else two ([`winui::fit_lines`]); and how wide it is drawn.
fn page_title_lines(
    p: &egui::Painter,
    font: egui::FontId,
    english: &str,
    room: f32,
) -> (Vec<String>, f32) {
    let lines = winui::fit_lines(p, font.clone(), crate::i18n::t(english), room);
    let w = lines
        .iter()
        .map(|l| winui::text_width_font(p, font.clone(), l))
        .fold(0.0, f32::max);
    (lines, w)
}

/// A page title's `lines` ([`page_title_lines`]) ending at English x `end` (a control after it
/// needs the room up to there): one line on `baseline`, two around it (beside the page's icon),
/// each starting where the wider one does.
fn page_title_ending(
    p: &egui::Painter,
    font: egui::FontId,
    end: f32,
    baseline: f32,
    lines: &[String],
) {
    let w = lines
        .iter()
        .map(|l| winui::text_width_font(p, font.clone(), l))
        .fold(0.0, f32::max);
    // Bold Tahoma's rows are 15 px apart; two lines share the one line's middle.
    let first = baseline - 7.5 * (lines.len() as f32 - 1.0);
    for (i, line) in lines.iter().enumerate() {
        let y = (first + 15.0 * i as f32).round();
        winui::text_font(p, font.clone(), end - w, y, line, LIGHT_TEXT());
    }
}

/// Group box (`#dcdcdc` frame) with its caption (translated here) at x + 9.
fn group(ui: &Ui, o: Pos2, x: f32, y: f32, w: f32, h: f32, caption: &str) {
    let p = ui.painter();
    let full = crate::i18n::t(caption);
    // A caption longer than the box is cut with "..." before its right edge (whole on hover).
    let caption = winui::ellipsize(p, &winui::tahoma(), full, w - 18.0);
    let cw = winui::text_width(p, &caption);
    winui::group_box(
        p,
        r(o, x, y, w, h),
        Some((o.x + x + 7.0, o.x + x + 9.0 + cw + 2.0)),
    );
    let rc = text(p, o.x + x + 9.0, o.y + y + 4.0, &caption, LIGHT_TEXT());
    if caption != full {
        winui::full_on_hover(ui, rc, ("group", caption.as_str()), full);
    }
}

/// A label (translated here) that IDM greys out with the classic embossed look when its
/// controls are off.
fn disabled_label(p: &egui::Painter, x: f32, base: f32, s: &str, enabled: bool, right: bool) {
    let s = crate::i18n::t(s);
    let x = if right {
        x - winui::text_width(p, s)
    } else {
        x
    };
    winui::label(p, x, base, s, enabled);
}

pub(crate) fn list_frame(p: &egui::Painter, rc: Rect) {
    p.rect_filled(rc, 0.0, winui::FIELD());
    p.rect_stroke(
        rc,
        0.0,
        egui::Stroke::new(1.0, winui::FIELD_EDGE()),
        egui::StrokeKind::Inside,
    );
}

/// Where a [`report`] in the screen rect `rc` has its rows: under its header, inside its
/// frame (on screen; an empty list's block goes there).
/// Remote → Send to devices... (#2141): what is typed, the pairing going on and what it said.
#[derive(Default)]
pub struct SendToEdit {
    address: String,
    code: String,
    pairing: Option<mdm_remote::Pending<Result<mdm_remote::Peer, mdm_remote::client::Error>>>,
    /// The last pairing's outcome: (what it said, whether it failed).
    said: Option<(String, bool)>,
    peers: winui::RowList,
    found: winui::RowList,
}

/// Why a pairing didn't work, in the interface's language.
fn pair_error(e: &mdm_remote::client::Error) -> String {
    use mdm_remote::client::Error;
    match e {
        Error::WrongCode { left } => crate::i18n::fmt(
            // i18n: Options → Remote → Send to devices: the code typed is wrong; {n} = how many more codes may be tried
            crate::i18n::t("Wrong code. Tries left: {n}"),
            &[("n", &left.to_string())],
        ),
        // i18n: Options → Remote → Send to devices: the other device shows no pairing code now
        Error::NoCode => {
            crate::i18n::t("It shows no code now. Click Pair a device there first.").to_owned()
        }
        // i18n: Options → Remote → Send to devices: codes were tried too fast
        Error::TooSoon => crate::i18n::t("Wait a moment, then try again.").to_owned(),
        // i18n: Options → Remote → Send to devices: the address typed is not on the local network (or this computer)
        Error::NotLocal => {
            crate::i18n::t("Type an address of the local network, such as 192.168.1.20.").to_owned()
        }
        // i18n: Options → Remote → Send to devices: nothing answered at the address
        Error::Unreachable => crate::i18n::t(
            "Nothing answers there. Check that its remote control is on, on the same network.",
        )
        .to_owned(),
        // i18n: Options → Remote → Send to devices: the device's certificate is not the one expected
        Error::CertChanged => crate::i18n::t(
            "Its certificate is not the one expected. Pair it again from its own code.",
        )
        .to_owned(),
        _ => crate::i18n::t("It could not be paired.").to_owned(),
    }
}

fn report_body(rc: Rect) -> Rect {
    let rc = winui::rect(rc);
    winui::rect(Rect::from_min_max(
        pos2(rc.left() + 1.0, rc.top() + 1.0 + 25.0),
        pos2(rc.right() - 1.0, rc.bottom() - 1.0),
    ))
}

/// A report list's frame and its header (25 px, `cols` are (title, right edge in client x) as
/// they first are): the shared table's (columns.rs), so its borders resize, a double-click fits
/// a column to `cells` (row and column: where its text starts in the cell, and the text), and
/// the widths are kept under `id`. Returns the
/// list's English left edge, the rect its rows take (for [`winui::row_list`]) and each column's
/// right edge now (English: its divider's pixel column).
fn report_head(
    ui: &mut Ui,
    o: Pos2,
    rc: Rect,
    cols: &[(&str, f32)],
    id: &str,
    cells: &dyn Fn(usize, usize) -> Option<(f32, String)>,
    rows: usize,
) -> (f32, Rect, Vec<f32>) {
    let p = ui.painter().clone();
    list_frame(&p, rc);
    // Laid out in English, as `cols` are; each part made on screen.
    let rc = winui::rect(rc);
    let left = rc.left();
    let head = rc.top() + 1.0;
    let titles: Vec<&str> = cols.iter().map(|(t, _)| crate::i18n::t(t)).collect();
    let mut x = left;
    let defaults: Vec<f32> = cols
        .iter()
        .map(|(_, right)| {
            let w = o.x + right - x;
            x = o.x + right;
            w
        })
        .collect();
    let spans = crate::columns::Table {
        key: id,
        head: Rect::from_min_max(pos2(left + 1.0, head), pos2(rc.right() - 1.0, head + 24.0)),
        titles: &titles,
        defaults: &defaults,
    }
    .show(ui, |c| {
        (0..rows)
            .filter_map(|k| cells(k, c))
            .map(|(lead, text)| crate::columns::fit_texts(&p, "", lead, [text.as_str()]))
            .fold(
                crate::columns::fit_texts(&p, titles[c], 0.0, std::iter::empty()),
                f32::max,
            )
    });
    let rights = spans.iter().map(|&(_, x1)| x1).collect();
    // The rows: the shared row list under the header (its frame on the list's).
    (left, winui::rect(report_body(winui::rect(rc))), rights)
}

/// A report list (header 25 px, rows 17 px): `cols` are (title, right edge in client x).
/// Returns true on a double click of a row.
#[allow(clippy::too_many_arguments)]
fn report(
    ui: &mut Ui,
    o: Pos2,
    rc: Rect,
    cols: &[(&str, f32)],
    rows: &[Vec<String>],
    st: &mut winui::RowList,
    grid: bool,
    id: &str,
) -> (bool, bool) {
    let (left, body, rights) = report_head(
        ui,
        o,
        rc,
        cols,
        id,
        &|k, c| rows[k].get(c).map(|t| (6.0, t.clone())),
        rows.len(),
    );
    let gridc = winui::GRID();
    let ev = winui::row_list(
        ui,
        (id, "rows"),
        winui::rect(body.expand(1.0)),
        rows.len(),
        17.0,
        st,
        |ui, clip, k, line, look| {
            let top = line.top();
            // Read as its cells, joined.
            look.name = rows[k]
                .iter()
                .filter(|c| !c.is_empty())
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            if grid {
                fill(
                    clip,
                    line.left(),
                    top + 16.0,
                    line.right(),
                    top + 16.0,
                    gridc,
                );
            }
            let mut cx = left;
            for (i, &right) in rights.iter().enumerate() {
                if grid {
                    fill(clip, right + 1.0, top, right + 1.0, top + 16.0, gridc);
                }
                if let Some(cell) = rows[k].get(i) {
                    winui::fit(
                        ui,
                        clip,
                        cx + 6.0,
                        top + 12.0,
                        cell,
                        look.ink,
                        right - 3.0,
                        (id, "cell", k, i),
                    );
                }
                cx = right;
            }
        },
    );
    if ev.focused {
        st.type_to(ui, id, rows.len(), |i| {
            rows[i].first().cloned().unwrap_or_default()
        });
    }
    // A double-click or Enter edits (Enter taken: not the dialog's OK too); Delete removes.
    if ev.entered.is_some() {
        winui::take_key(ui, egui::Key::Enter);
    }
    (
        ev.double_clicked.or(ev.entered).is_some(),
        ev.delete.is_some(),
    )
}

/// One group of Import settings' review (#2600) as a report list: each change with its check
/// box, a list's entries under it (its arrow shows or hides them), each with its own; a value
/// this version can't read has its box greyed. Space or a double-click ticks the selected row
/// (a double-click opens or closes a list), Right and Left open and close a list.
#[allow(clippy::too_many_arguments)]
fn review_list(
    ui: &mut Ui,
    o: Pos2,
    rc: Rect,
    cols: &[(&str, f32)],
    review: &mut crate::settingsio::Review,
    group: std::ops::Range<usize>,
    open: &mut [bool],
    st: &mut winui::RowList,
    id: &str,
) {
    use crate::settingsio::Tick;
    #[derive(Clone, Copy)]
    enum Line {
        Change(usize),
        Item(usize, usize),
    }
    let mut lines = Vec::new();
    for c in group {
        lines.push(Line::Change(c));
        if open[c] {
            lines.extend((0..review.changes[c].items.len()).map(|i| Line::Item(c, i)));
        }
    }
    // Each row's cells, its depth, its tick (None: it can't be applied), and whether it is a
    // list that opens (and is open).
    type Row = ([String; 4], f32, Option<Tick>, Option<bool>);
    let rows: Vec<Row> = lines
        .iter()
        .map(|line| match *line {
            Line::Change(c) => {
                let c_ = &review.changes[c];
                (
                    [c_.label(), c_.now.clone(), c_.new.clone(), c_.note()],
                    0.0,
                    c_.applies().then(|| c_.tick()),
                    (!c_.items.is_empty()).then_some(open[c]),
                )
            }
            Line::Item(c, i) => {
                let it = &review.changes[c].items[i];
                let tick = if it.on { Tick::On } else { Tick::Off };
                // Each in its own direction (a site's `*.example.org` in a right-to-left
                // language).
                let iso = crate::i18n::isolate;
                (
                    [
                        iso(&it.name),
                        iso(&it.now_text()),
                        iso(&it.new_text()),
                        String::new(),
                    ],
                    1.0,
                    Some(tick),
                    None,
                )
            }
        })
        .collect();
    // A row's first text starts after its indent, its arrow and its box.
    let lead = |k: usize, c: usize| {
        if c == 0 {
            4.0 + 16.0 * rows[k].1 + 16.0 + 13.0 + 6.0
        } else {
            6.0
        }
    };
    let (left, body, rights) = report_head(
        ui,
        o,
        rc,
        cols,
        id,
        &|k, c| rows[k].0.get(c).map(|t| (lead(k, c), t.clone())),
        rows.len(),
    );
    let gridc = winui::GRID();
    let (mut toggle, mut flip) = (None, None);
    let ev = winui::row_list(
        ui,
        (id, "rows"),
        winui::rect(body.expand(1.0)),
        rows.len(),
        17.0,
        st,
        |ui, clip, k, line, look| {
            let top = line.top();
            let (cells, depth, tick, list) = &rows[k];
            // Read as its cells, joined, its box saying whether it is ticked.
            look.name = cells
                .iter()
                .filter(|c| !c.is_empty())
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            fill(
                clip,
                line.left(),
                top + 16.0,
                line.right(),
                top + 16.0,
                gridc,
            );
            let x = left + 4.0 + 16.0 * depth;
            let which = match lines[k] {
                Line::Change(c) => (c, usize::MAX),
                Line::Item(c, i) => (c, i),
            };
            if let Some(open) = list {
                let arrow = Rect::from_min_size(pos2(x, top), vec2(14.0, 17.0));
                if ui
                    .interact(
                        winui::rect(arrow),
                        egui::Id::unique((id, "review-arrow", which)),
                        winui::pointer_only(),
                    )
                    .clicked()
                {
                    flip = Some(k);
                }
                winui::tree_expander(clip, pos2(x + 3.0, top + 5.0), *open);
            }
            let glyph = pos2(x + 16.0, top + 2.0);
            match tick {
                Some(t) => {
                    let mut on = *t == Tick::On;
                    if winui::row_check(ui, clip, glyph, &mut on, &cells[0], (id, which)) {
                        toggle = Some(k);
                    }
                    if *t == Tick::Part {
                        winui::row_check_mixed(clip, glyph);
                    }
                }
                None => winui::check_box_glyph(
                    clip,
                    winui::rect(Rect::from_min_size(glyph, vec2(13.0, 13.0))),
                    false,
                    winui::State::Disabled,
                ),
            }
            let mut cx = left;
            for (i, &right) in rights.iter().enumerate() {
                fill(clip, right + 1.0, top, right + 1.0, top + 16.0, gridc);
                let from = if i == 0 { glyph.x + 13.0 } else { cx };
                winui::fit(
                    ui,
                    clip,
                    from + 6.0,
                    top + 12.0,
                    &cells[i],
                    look.ink,
                    right - 3.0,
                    (id, "cell", which, i),
                );
                cx = right;
            }
        },
    );
    if let Some(k) = ev.space {
        toggle = Some(k);
    }
    if let Some(k) = ev.double_clicked {
        if rows[k].3.is_some() {
            flip = Some(k);
        } else {
            toggle = Some(k);
        }
    }
    if ev.focused {
        st.type_to(ui, id, rows.len(), |i| rows[i].0[0].clone());
        // Right opens the selected list, Left closes it.
        if let Some(k) = st.selected.filter(|k| *k < rows.len())
            && let Some(open) = rows[k].3
            && ((winui::take_key(ui, egui::Key::ArrowRight) && !open)
                || (winui::take_key(ui, egui::Key::ArrowLeft) && open))
        {
            flip = Some(k);
        }
    }
    if let Some(k) = flip
        && let Line::Change(c) = lines[k]
    {
        open[c] = !open[c];
    }
    match toggle.map(|k| lines[k]) {
        Some(Line::Change(c)) => {
            let on = review.changes[c].tick() != Tick::On;
            review.changes[c].set(on);
        }
        Some(Line::Item(c, i)) => {
            let item = &mut review.changes[c].items[i];
            item.on = !item.on;
        }
        None => {}
    }
}

/// A multi-line edit that wraps its text (the shared one).
fn multiline(ui: &mut Ui, rc: Rect, value: &mut String, id: &str, enabled: bool) {
    winui::multiline_light(ui, rc, value, id, enabled);
}

/// A read-only field (the page colour, as IDM's): the shared one, so it can be copied.
fn readonly(ui: &mut Ui, rc: Rect, value: &str) {
    winui::readonly_field(
        ui,
        rc,
        value,
        LIGHT_PAGE(),
        false,
        ("options", rc.left() as i32, rc.top() as i32),
    );
}

/// [`readonly`] for an address: left to right in every language.
fn readonly_ltr(ui: &mut Ui, rc: Rect, value: &str) {
    winui::readonly_field(
        ui,
        rc,
        value,
        LIGHT_PAGE(),
        true,
        ("options", rc.left() as i32, rc.top() as i32),
    );
}

/// A password edit (characters shown as bullets): the shared one, on the tab page.
fn password(ui: &mut Ui, rc: Rect, value: &mut String, enabled: bool) {
    winui::password_light_on(ui, rc, value, enabled, LIGHT_PAGE());
}

/// Options → Accounts: where the sign-ins (and Sites Logins' passwords, the proxy's) are kept,
/// as `secrets::Vault::kept` found it. None while it is still looking.
fn kept_text(kept: crate::secrets::Kept) -> Option<&'static str> {
    use crate::secrets::Kept;
    Some(match kept {
        Kept::Looking => return None,
        #[cfg(windows)]
        Kept::Keychain => {
            // i18n: Options → Accounts: where the debrid accounts' sign-ins and the other passwords are kept (Windows' own Credential Manager, in Control Panel)
            crate::i18n::mark("Sign-ins and passwords are kept in Windows Credential Manager.")
        }
        #[cfg(target_os = "macos")]
        Kept::Keychain => {
            // i18n: Options → Accounts: where the debrid accounts' sign-ins and the other passwords are kept (the macOS login keychain)
            crate::i18n::mark("Sign-ins and passwords are kept in the macOS keychain.")
        }
        #[cfg(target_os = "android")]
        // i18n: Options → Accounts (Android): where the debrid accounts' sign-ins and the other passwords are kept (encrypted with a key held by Android's keystore)
        Kept::Keychain => crate::i18n::mark(
            "Sign-ins and passwords are kept encrypted with a key in Android's keystore.",
        ),
        #[cfg(target_os = "linux")]
        // i18n: Options → Accounts: where the debrid accounts' sign-ins and the other passwords are kept (Linux: GNOME Keyring, KeePassXC... through the Secret Service)
        Kept::Keychain => crate::i18n::mark(
            "Sign-ins and passwords are kept in the system keyring (Secret Service).",
        ),
        #[cfg(windows)]
        // i18n: Options → Accounts: a portable copy (it writes nothing outside its folder) keeps the sign-ins in its own settings, encrypted so that only this Windows account can read them
        Kept::Portable => crate::i18n::mark(
            "This portable copy keeps sign-ins and passwords in its own settings, encrypted for your Windows account.",
        ),
        #[cfg(not(windows))]
        // i18n: Options → Accounts: a portable copy (it writes nothing outside its folder) keeps the sign-ins in its own settings folder, which only the user's account may read
        Kept::Portable => crate::i18n::mark(
            "This portable copy keeps sign-ins and passwords in its own settings, which only you can read.",
        ),
        // i18n: Options → Accounts (Linux): the system keyring is locked (MDM never unlocks it: that would ask for its password), so the sign-ins stay in MDM's settings folder, which only the user's account may read
        Kept::Locked => crate::i18n::mark(
            "The system keyring is locked and MDM doesn't unlock it, so sign-ins and passwords are kept in MDM's settings, which only you can read.",
        ),
        #[cfg(windows)]
        // i18n: Options → Accounts: Windows Credential Manager didn't answer, so the sign-ins stay in MDM's settings, encrypted so that only this Windows account can read them
        Kept::Missing => crate::i18n::mark(
            "Windows Credential Manager didn't answer, so sign-ins and passwords are kept in MDM's settings, encrypted for your Windows account.",
        ),
        #[cfg(not(windows))]
        // i18n: Options → Accounts: no system keyring/keychain answered (none runs, e.g. a desktop without one), so the sign-ins stay in MDM's settings folder, which only the user's account may read
        Kept::Missing => crate::i18n::mark(
            "No system keyring answered, so sign-ins and passwords are kept in MDM's settings, which only you can read.",
        ),
    })
}

/// "Download complete is snoozed until 14:30 · Resume now" (Options, Downloads, #741), on the
/// note's row under "Show download complete dialog". True when Resume now is clicked.
fn snooze_line(ui: &mut Ui, p: &egui::Painter, o: Pos2, until: crate::finish::Until) -> bool {
    let line = match until {
        crate::finish::Until::At(t) => {
            use chrono::Timelike;
            let at = crate::clock::local_at(t)
                .map(|t| crate::regional::clock_time(t.hour(), t.minute()))
                .unwrap_or_default();
            crate::i18n::fmt(
                // i18n: Options, Downloads, under "Show download complete dialog": {time} when the snooze ends, like "14:30"
                crate::i18n::t("Download complete is snoozed until {time}"),
                &[("time", &crate::i18n::ltr(&at))],
            )
        }
        crate::finish::Until::Restart => {
            // i18n: Options, Downloads, under "Show download complete dialog": snoozed with "Until MDM restarts"
            crate::i18n::t("Download complete is snoozed until MDM restarts").to_owned()
        }
    };
    // i18n: link after "Download complete is snoozed until 14:30": ends the snooze now
    let resume = crate::i18n::mark("Resume now");
    let link_w = winui::text_width(p, crate::i18n::t(resume));
    // The link keeps its room; the sentence gives way ("...", whole on hover).
    let right = 402.0 - link_w - 14.0;
    let (rc, cut) = winui::text_fit(p, o.x + 31.0, o.y + 191.0, &line, LIGHT_TEXT(), o.x + right);
    if cut {
        winui::full_on_hover(ui, rc, "snooze-line", &line);
    }
    let after = 31.0 + rc.width() + 6.0;
    let dot = winui::separator_dot(p, o.x + after, o.y + 191.0, winui::MUTED());
    winui::link(
        ui,
        p,
        o.x + after + dot.width() + 5.0,
        o.y + 191.0,
        resume,
        "snooze-resume",
    )
}

#[cfg(test)]
mod tests {

    /// #1778: Site rules shows each rule with its exception's number, then the exceptions no
    /// rule has; written back, a rule that only sets a number is an exception alone, and the
    /// order is the list's.
    #[test]
    fn site_rules_rows_keep_rules_and_exceptions_in_step() {
        use mdm_ipc::siterules::SiteRule;
        let mut s = Settings {
            conn_exceptions: vec![("slow.example.org".into(), 1), ("*.example.test".into(), 4)],
            site_rules: vec![SiteRule {
                site: "*.EXAMPLE.test".into(),
                user_agent: "Rule/1".into(),
                ..SiteRule::default()
            }],
            ..Settings::default()
        };
        let mut rows = rule_rows(&s);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].connections, Some(4), "the same pattern, any case");
        assert_eq!(rows[1].rule.site, "slow.example.org");
        assert!(!rows[1].rule.sets_anything());
        set_rule_rows(&mut s, &rows);
        assert_eq!(
            s.conn_exceptions,
            vec![
                ("*.EXAMPLE.test".to_owned(), 4),
                ("slow.example.org".to_owned(), 1)
            ]
        );
        assert_eq!(s.site_rules.len(), 1);
        // The rule's User-Agent emptied, its number kept: an exception alone.
        rows[0].rule.user_agent.clear();
        rows.swap(0, 1);
        set_rule_rows(&mut s, &rows);
        assert!(s.site_rules.is_empty());
        assert_eq!(s.conn_exceptions[0].0, "slow.example.org");
        assert_eq!(rule_rows(&s).len(), 2);
    }
    use super::*;

    /// Sites Logins' Password column: the same mask for every saved password, nothing without
    /// one.
    #[test]
    fn the_logins_list_shows_one_mask_for_every_password() {
        assert_eq!(password_shown("a"), PASSWORD_MASK);
        assert_eq!(password_shown("a longer one"), PASSWORD_MASK);
        assert_eq!(password_shown(""), "");
    }

    /// #1448: Manual proxy/socks configuration with no protocol ticked gets http and https
    /// ticked, when Options opens on it as when it is chosen; a choice of one is kept, and the
    /// change is the dialog's (OK saves it, Cancel doesn't).
    #[test]
    fn a_manual_proxy_for_nothing_is_ticked_for_http_and_https() {
        let mut s = Settings {
            proxy_mode: 3,
            proxy_host: "127.0.0.1".into(),
            proxy_port: "7890".into(),
            ..Settings::default()
        };
        let dialog = OptionsDialog::new(&s, std::path::Path::new("."), Vec::new());
        assert!(dialog.s.proxy_http && dialog.s.proxy_https);
        assert!(!dialog.from.proxy_http && !dialog.from.proxy_https);
        s.proxy_http = true;
        let dialog = OptionsDialog::new(&s, std::path::Path::new("."), Vec::new());
        assert!(
            dialog.s.proxy_http && !dialog.s.proxy_https,
            "http only, as chosen"
        );
        let mut other = Settings::default();
        tick_manual_protocols(&mut other);
        assert!(
            !other.proxy_http && !other.proxy_https,
            "not Manual: as it is"
        );
    }

    /// #1616: "No proxy/socks" counts as chosen only from the page: a click on it (also when it
    /// was already on) or a change of the browser box while it's on; looking changes nothing,
    /// and another mode ends the choice.
    #[test]
    fn no_proxy_is_chosen_by_a_click_not_by_looking() {
        // "No proxy/socks" on (the default is Use system settings since #2730).
        let mut s = Settings {
            proxy_mode: 0,
            ..Settings::default()
        };
        note_proxy_choice(&mut s, 0, true, false);
        assert!(!s.proxy_none_chosen, "only looked at");
        note_proxy_choice(&mut s, 0, true, true);
        assert!(s.proxy_none_chosen, "clicked while on");
        s.proxy_mode = 1;
        note_proxy_choice(&mut s, 0, true, true);
        assert!(!s.proxy_none_chosen, "another mode");
        s.proxy_mode = 0;
        s.proxy_from_browser = false;
        note_proxy_choice(&mut s, 0, true, false);
        assert!(
            s.proxy_none_chosen,
            "the browser box unticked while it's on"
        );
        assert_eq!(s.proxy(), mdm_engine::Proxy::Direct);
        s.proxy_mode = 3;
        note_proxy_choice(&mut s, 0, false, false);
        assert!(!s.proxy_none_chosen, "Get System's Manual");
    }

    /// #1558: an address typed the old way (`socks5://host`) opens as Type SOCKS5 with the host
    /// alone (names looked up here, as it worked); socks5h with them through the proxy. The
    /// change is the dialog's: OK saves it. Choosing a type drops a scheme left in the address.
    /// #1891: Export and Copy as text take Options' copy of the settings, where a proxy typed as
    /// `socks5://user:password@host` is already `user:password@host` (its scheme moved into
    /// Type), as is one typed without its scheme: neither password reaches the text.
    #[test]
    fn an_export_from_options_carries_no_proxy_password() {
        for typed in [
            "socks5://ann:S3CRET@proxy.example.test:1080",
            "ann:S3CRET@proxy.example.test:1080",
        ] {
            let mut s = Settings {
                proxy_mode: 3,
                proxy_host: typed.into(),
                ..Settings::default()
            };
            s.site_rules.push(mdm_ipc::siterules::SiteRule {
                site: "a.test".into(),
                proxy: Some("bob:S3CRET-rule@rule.example.test:3128".into()),
                ..Default::default()
            });
            let dialog = OptionsDialog::new(&s, std::path::Path::new("."), Vec::new());
            let draft = dialog.resolved();
            assert_eq!(draft.proxy_host, "ann:S3CRET@proxy.example.test:1080");
            let text = crate::settingsio::export(&draft);
            assert!(!text.contains("S3CRET"), "{text}");
            assert!(
                text.contains("\"proxy_host\": \"proxy.example.test:1080\""),
                "{text}"
            );
        }
    }

    #[test]
    fn an_old_socks_address_opens_as_its_type() {
        let s = Settings {
            proxy_mode: 3,
            proxy_host: "socks5://127.0.0.1".into(),
            proxy_port: "1080".into(),
            ..Settings::default()
        };
        let dialog = OptionsDialog::new(&s, std::path::Path::new("."), Vec::new());
        assert_eq!(
            (
                dialog.s.proxy_kind,
                dialog.s.proxy_remote_dns,
                dialog.s.proxy_host.as_str()
            ),
            (ProxyKind::Socks5, false, "127.0.0.1")
        );
        assert_eq!(dialog.s.proxy(), s.proxy(), "the same proxy as before");
        assert_eq!(dialog.from.proxy_host, "socks5://127.0.0.1");
        let mut t = Settings {
            proxy_host: "socks5h://tor.local/".into(),
            ..s.clone()
        };
        strip_proxy_scheme(&mut t);
        assert_eq!(
            (t.proxy_remote_dns, t.proxy_host.as_str()),
            (true, "tor.local")
        );
        t.proxy_host = "socks4://10.0.0.1".into();
        choose_proxy_kind(&mut t, ProxyKind::Http);
        assert_eq!(
            (t.proxy_kind, t.proxy_host.as_str()),
            (ProxyKind::Http, "10.0.0.1")
        );
        // A host with no scheme is left as typed.
        t.proxy_host = "proxy.corp".into();
        strip_proxy_scheme(&mut t);
        assert_eq!(
            (t.proxy_kind, t.proxy_host.as_str()),
            (ProxyKind::Http, "proxy.corp")
        );
    }

    /// #424: the list written and read back through a real file: nothing lost, nothing doubled.
    #[test]
    fn sites_round_trip_through_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sites.txt");
        let sites = "a.test *.b.test";
        std::fs::write(&file, mdm_ipc::capture::sites_to_text(sites)).unwrap();
        let text = read_sites_file(&file).unwrap();
        assert_eq!(text, "a.test\n*.b.test\n");
        let (back, added) = mdm_ipc::capture::merge_sites("", &text);
        assert_eq!((back.as_str(), added), (sites, 2));
        assert_eq!(mdm_ipc::capture::merge_sites(sites, &text).1, 0);
    }

    /// One frame of `draw` at the origin, with `events` as its input.
    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, draw: impl FnMut(&mut Ui)) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(430.0, 506.0))),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, draw);
        out.textures_delta.clear();
    }

    /// A click at `at`, a frame each: there, pressed, released.
    fn click(ctx: &egui::Context, at: Pos2, mut draw: impl FnMut(&mut Ui)) {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(ctx, vec![egui::Event::PointerMoved(at)], &mut draw);
        frame(ctx, vec![button(true)], &mut draw);
        frame(ctx, vec![button(false)], &mut draw);
    }

    fn context() -> egui::Context {
        let ctx = egui::Context::default();
        let mut defs = egui::FontDefinitions::default();
        winui::install_fonts(&mut defs, None);
        ctx.set_fonts(defs);
        ctx
    }

    /// #1407: the strip is one tab list holding the twelve tabs: the count is the strip's (UI
    /// Automation and AT-SPI read a tab's "of n" from its container, never from the tab), each
    /// tab's place the pages' order on the strip (Remote closes the first row).
    #[test]
    fn the_strip_is_a_tab_list_of_twelve() {
        use egui::accesskit::Role;
        let ctx = context();
        ctx.enable_accesskit();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(430.0, 506.0))),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            tabs(ui, Pos2::ZERO, 0);
        });
        out.textures_delta.clear();
        let u = out
            .platform_output
            .accesskit_update
            .expect("AccessKit is on");
        let strip = u
            .nodes
            .iter()
            .find(|(_, n)| n.role() == Role::TabList)
            .map(|(_, n)| n)
            .expect("the strip is a tab list");
        assert_eq!(strip.size_of_set(), Some(12));
        let tabs: Vec<&egui::accesskit::Node> = u
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == Role::Tab)
            .map(|(_, n)| n)
            .collect();
        assert_eq!(tabs.len(), 12);
        for (id, _) in u.nodes.iter().filter(|(_, n)| n.role() == Role::Tab) {
            assert!(
                strip.children().contains(id),
                "every tab is the tab list's child"
            );
        }
        // The pages' order on the strip, Remote closing the first row.
        let expected = [
            ("General", 0),
            ("File types", 1),
            ("Save to", 2),
            ("Downloads", 3),
            ("Connection", 4),
            ("Remote", 5),
            ("Proxy / Socks", 6),
            ("Sites Logins", 7),
            ("Accounts", 8),
            ("Sounds", 9),
            ("Regional", 10),
            ("Archives", 11),
        ];
        for (label, place) in expected {
            let tab = tabs
                .iter()
                .find(|n| n.label() == Some(label))
                .unwrap_or_else(|| panic!("{label} is a tab"));
            assert_eq!(tab.position_in_set(), Some(place), "{label}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn general_keeps_panel_and_dock_settings_separate() {
        let ctx = context();
        let settings = Settings::default();
        let mut dlg = OptionsDialog::new(&settings, std::path::Path::new("."), Vec::new());
        // The tray panel's row is the 12th, the Dock's the 13th (then Send crash reports
        // automatically, #2707), after Show the icon in the notification area (#2741).
        let row = |k: f32| GENERAL_TOP + GENERAL_STEP * k + 6.0;
        let (panel, dock) = (row(11.0), row(12.0));
        frame(&ctx, Vec::new(), |ui| dlg.general(ui, Pos2::ZERO));
        click(&ctx, pos2(36.0, dock), |ui| dlg.general(ui, Pos2::ZERO));
        assert!(dlg.s.hide_dock_on_close);
        assert!(dlg.s.tray_panel);
        click(&ctx, pos2(36.0, panel), |ui| dlg.general(ui, Pos2::ZERO));
        assert!(!dlg.s.tray_panel);
        assert!(dlg.s.hide_dock_on_close);
        dlg.s.close_to_tray = false;
        click(&ctx, pos2(36.0, dock), |ui| dlg.general(ui, Pos2::ZERO));
        assert!(dlg.s.hide_dock_on_close, "disabled while closing quits");
    }

    /// #2741: Show the icon in the notification area, unticked: Minimize to the notification area
    /// and the icon's click are greyed and keep their choice; Keep running when closing the window
    /// still changes.
    #[test]
    fn general_without_the_icon_greys_what_needs_it() {
        let ctx = context();
        let settings = Settings::default();
        let mut dlg = OptionsDialog::new(&settings, std::path::Path::new("."), Vec::new());
        let row = |k: f32| pos2(36.0, GENERAL_TOP + GENERAL_STEP * k + 6.0);
        let (minimize, close, icon, panel) = (row(8.0), row(9.0), row(10.0), row(11.0));
        frame(&ctx, Vec::new(), |ui| dlg.general(ui, Pos2::ZERO));
        assert!(dlg.s.tray_icon);
        click(&ctx, icon, |ui| dlg.general(ui, Pos2::ZERO));
        assert!(!dlg.s.tray_icon);
        for at in [minimize, panel] {
            click(&ctx, at, |ui| dlg.general(ui, Pos2::ZERO));
        }
        assert!(dlg.s.minimize_to_tray && dlg.s.tray_panel, "greyed");
        click(&ctx, close, |ui| dlg.general(ui, Pos2::ZERO));
        assert!(!dlg.s.close_to_tray);
        click(&ctx, icon, |ui| dlg.general(ui, Pos2::ZERO));
        assert!(dlg.s.tray_icon);
        assert!(!dlg.s.close_to_tray, "the other choices stay");
    }

    /// #1041: Downloads → Customize "Download progress" dialog → Edit... opens its dialog, with
    /// the setting as it is (it did nothing: drawn disabled).
    #[test]
    fn edit_opens_the_download_progress_dialog() {
        let ctx = context();
        let settings = Settings {
            show_progress: false,
            ..Settings::default()
        };
        let mut dlg = OptionsDialog::new(&settings, std::path::Path::new("."), Vec::new());
        let mut edit = Rect::NOTHING;
        frame(&ctx, Vec::new(), |ui| {
            let (x, w) =
                winui::buttons_to_right(ui.painter(), 392.0, 0.0, &[("Edit...", 73.0)], 160.0)[0];
            edit = Rect::from_min_size(pos2(x, 89.0), vec2(w, 21.0));
            dlg.downloads(ui, Pos2::ZERO);
        });
        assert!(dlg.sub.is_none());
        click(&ctx, edit.center(), |ui| dlg.downloads(ui, Pos2::ZERO));
        assert!(matches!(
            dlg.sub,
            Some(Sub::Progress {
                show: false,
                minimized: false,
                side_by_side: false
            })
        ));
    }

    /// #1041: its radios turn the progress window off or start it minimized, and OK keeps it.
    #[test]
    fn the_download_progress_dialog_turns_the_window_off() {
        let ctx = context();
        let mut show = true;
        let mut minimized = false;
        let mut side_by_side = false;
        let mut out = Outcome::Open;
        frame(&ctx, Vec::new(), |ui| {
            out = progress_dialog(ui, Pos2::ZERO, &mut show, &mut minimized, &mut side_by_side)
        });
        click(&ctx, pos2(34.0, 94.0), |ui| {
            out = progress_dialog(ui, Pos2::ZERO, &mut show, &mut minimized, &mut side_by_side);
        });
        assert!(!show);
        assert!(matches!(out, Outcome::Open));
        click(&ctx, pos2(268.0, PROGRESS_DIALOG_H - 22.0), |ui| {
            out = progress_dialog(ui, Pos2::ZERO, &mut show, &mut minimized, &mut side_by_side);
        });
        assert!(matches!(out, Outcome::Done(())));
        assert!(!show);
    }

    /// #1966: "Show minimized" keeps the window opened, minimized.
    #[test]
    fn the_download_progress_dialog_starts_it_minimized() {
        let ctx = context();
        let mut show = true;
        let mut minimized = false;
        let mut side_by_side = false;
        let mut out = Outcome::Open;
        frame(&ctx, Vec::new(), |ui| {
            out = progress_dialog(ui, Pos2::ZERO, &mut show, &mut minimized, &mut side_by_side)
        });
        click(&ctx, pos2(34.0, 72.0), |ui| {
            out = progress_dialog(ui, Pos2::ZERO, &mut show, &mut minimized, &mut side_by_side);
        });
        assert!(show && minimized);
        click(&ctx, pos2(268.0, PROGRESS_DIALOG_H - 22.0), |ui| {
            out = progress_dialog(ui, Pos2::ZERO, &mut show, &mut minimized, &mut side_by_side);
        });
        assert!(matches!(out, Outcome::Done(())));
        assert!(show && minimized);
        assert!(!side_by_side);
    }

    /// Several download windows open over each other until side by side is chosen, and OK keeps
    /// the choice; over each other again, too. (Where the choice does nothing it is greyed.)
    #[test]
    fn the_download_progress_dialog_chooses_how_several_windows_open() {
        if windows_place_note().is_some() {
            return;
        }
        let ctx = context();
        let mut show = true;
        let mut minimized = false;
        let mut side_by_side = Settings::default().download_windows_side_by_side;
        assert!(!side_by_side);
        let mut out = Outcome::Open;
        frame(&ctx, Vec::new(), |ui| {
            out = progress_dialog(ui, Pos2::ZERO, &mut show, &mut minimized, &mut side_by_side)
        });
        click(&ctx, pos2(34.0, 224.0), |ui| {
            out = progress_dialog(ui, Pos2::ZERO, &mut show, &mut minimized, &mut side_by_side);
        });
        assert!(side_by_side);
        assert!(matches!(out, Outcome::Open));
        click(&ctx, pos2(268.0, PROGRESS_DIALOG_H - 22.0), |ui| {
            out = progress_dialog(ui, Pos2::ZERO, &mut show, &mut minimized, &mut side_by_side);
        });
        assert!(matches!(out, Outcome::Done(())));
        assert!(side_by_side && show && !minimized);
        click(&ctx, pos2(34.0, 202.0), |ui| {
            out = progress_dialog(ui, Pos2::ZERO, &mut show, &mut minimized, &mut side_by_side);
        });
        assert!(!side_by_side);
    }
}
