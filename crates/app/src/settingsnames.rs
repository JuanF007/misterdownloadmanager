//! Each setting's name and its value in words, for the import review (#1891, settingsio.rs):
//! Options' own wording where the setting is in Options, else a plain one, and every value as
//! the person who chose it would say it ("Manual proxy/socks configuration", "Off", "10
//! KB/sec", a folder's path), never a key or a bare number. A new setting gets its row here:
//! `every_setting_is_named_and_worded` fails until it has one.

use serde_json::Value;

/// What a number counts.
#[derive(Clone, Copy, Debug)]
pub enum Unit {
    KbPerSec,
    Kb,
    Mb,
    Gb,
    Hours,
    Minutes,
    /// A percentage, written 125 for 125 %.
    Percent,
    /// A share ratio in hundredths: 200 is 2.00.
    Ratio,
    /// How many (connections, levels): the number is the value.
    Count,
    /// A network port: the number as it is, no thousands separator.
    Port,
}

/// How a setting's value reads. (Words' second field is read by the guard test only.)
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug)]
pub enum How {
    /// On / Off, a text, a list of texts.
    Plain,
    /// A text, or these words when it is empty or not set.
    Text(&'static str),
    /// One of these values (as the file writes it: `3`, `true`, `dmy`), in words; with `true`,
    /// another text is shown as it is (an address typed rather than chosen).
    Words(&'static [(&'static str, &'static str)], bool),
    /// A number in its unit, with these words for 0 when given.
    Unit(Unit, Option<&'static str>),
    /// A name MDM ships in English, shown translated (a built-in category).
    Translated,
    /// Two values written `[a, b]`, shown "a: b".
    Pair(&'static How, &'static How),
    /// A record, each field by its name; a field named "" isn't shown (an id).
    Fields(&'static [(&'static str, &'static str, How)]),
    /// Worked out by a function (a name looked up): None when it can't be.
    With(fn(&Value) -> Option<String>),
}

/// Cookies for video sites: off, a cookie file, else a browser's name, shown as it is.
const VIDEO_COOKIES: &[(&str, &str)] = &[
    ("", crate::i18n::mark("Off")),
    // i18n: Import settings: Cookies for video sites: the cookies come from a file the person chose
    ("file", crate::i18n::mark("From a file")),
];

const ON_OFF_ALLOWED: &[(&str, &str)] = &[
    // i18n: Import settings: a site Click'n'Load may send links from
    ("true", crate::i18n::mark("Allowed")),
    // i18n: Import settings: a site Click'n'Load may not send links from
    ("false", crate::i18n::mark("Blocked")),
];

const PROXY_MODES: &[(&str, &str)] = &[
    ("0", crate::i18n::mark("No proxy/socks")),
    ("1", crate::i18n::mark("Use system settings")),
    ("2", crate::i18n::mark("Use automatic configuration script")),
    ("3", crate::i18n::mark("Manual proxy/socks configuration")),
];

const DNS_MODES: &[(&str, &str)] = &[
    // i18n: Options → Connection → DNS: the operating system's own DNS (the default)
    ("0", crate::i18n::mark("The system's DNS")),
    // i18n: Import settings: DNS settings: ordinary DNS, neither over TLS nor over HTTPS
    ("1", crate::i18n::mark("Plain DNS")),
    ("2", crate::i18n::mark("DNS over TLS")),
    ("3", crate::i18n::mark("DNS over HTTPS")),
];

const DUPLICATE: &[(&str, &str)] = &[
    ("0", crate::options::DUPLICATE[0]),
    ("1", crate::options::DUPLICATE[1]),
    ("2", crate::options::DUPLICATE[2]),
    ("3", crate::options::DUPLICATE[3]),
];

const EXTRACT_INTO: &[(&str, &str)] = &[
    ("0", crate::options::EXTRACT_INTO[0]),
    ("1", crate::options::EXTRACT_INTO[1]),
    ("2", crate::options::EXTRACT_INTO[2]),
];

const DOUBLE_CLICK: &[(&str, &str)] = &[
    ("true", crate::i18n::mark("Open")),
    ("false", crate::i18n::mark("Properties")),
];

const DATE_ORDERS: &[(&str, &str)] = &[
    ("dmy", crate::i18n::mark("Day, month, year")),
    ("mdy", crate::i18n::mark("Month, day, year")),
    ("ymd", crate::i18n::mark("Year, month, day")),
];

/// Torrent settings → Encryption (#2654), as the file writes it.
const ENCRYPTION: &[(&str, &str)] = &[
    ("prefer", crate::torrentdlg::ENCRYPTION[0]),
    ("require", crate::torrentdlg::ENCRYPTION[1]),
    ("disabled", crate::torrentdlg::ENCRYPTION[2]),
];

const CLOCKS: &[(&str, &str)] = &[
    ("false", crate::i18n::mark("12-hour (9:41 PM)")),
    ("true", crate::i18n::mark("24-hour (21:41)")),
];

const WEEK_STARTS: &[(&str, &str)] = &[
    ("0", crate::i18n::mark("Sunday")),
    ("1", crate::i18n::mark("Monday")),
    ("6", crate::i18n::mark("Saturday")),
];

const DATES_WHOSE: &[(&str, &str)] = &[
    // i18n: Import settings: Options → Regional: dates and times written as the system writes them
    ("false", crate::i18n::mark("The system's way")),
    // i18n: Import settings: Options → Regional: dates and times written the way chosen below
    ("true", crate::i18n::mark("My own way")),
];

const LISTEN_ON: &[(&str, &str)] = &[
    ("", crate::i18n::mark("Every local network address")),
    (
        mdm_remote::addrs::THIS_COMPUTER,
        crate::i18n::mark("This computer only (127.0.0.1)"),
    ),
];

const RULE_PROXY: &[(&str, &str)] = &[
    // i18n: Import settings: a site rule's proxy: none, straight to the server
    ("", crate::i18n::mark("No proxy")),
];

const SITE_RULE: &[(&str, &str, How)] = &[
    ("site", crate::i18n::mark("Site"), How::Plain),
    ("user_agent", crate::i18n::mark("User-Agent"), How::Plain),
    (
        "browser_like",
        // i18n: Import settings: a site rule asks the way a browser connects from the first request
        crate::i18n::mark("Browser-like connection"),
        How::Plain,
    ),
    (
        "headers",
        crate::i18n::mark("Headers"),
        How::Pair(&How::Plain, &How::Plain),
    ),
    (
        "proxy",
        crate::i18n::mark("Proxy"),
        How::Words(RULE_PROXY, true),
    ),
    (
        "proxy_user",
        // i18n: Import settings: Options → Proxy / Socks: the user name the proxy is signed in to with (never its password)
        crate::i18n::mark("Proxy user name"),
        How::Plain,
    ),
];

const CUSTOM_CATEGORY: &[(&str, &str, How)] = &[
    ("id", "", How::Plain),
    ("name", crate::i18n::mark("Name"), How::Plain),
    ("types", crate::i18n::mark("File types"), How::Plain),
    // i18n: Import settings: a category's sites (it takes files only from them)
    ("sites", crate::i18n::mark("Sites"), How::Plain),
    ("folder", crate::i18n::mark("Folder"), How::Plain),
];

const BUILTIN_CATEGORY: &[(&str, &str, How)] = &[
    // i18n: Import settings: which built-in category the user changed
    ("category", crate::i18n::mark("Category"), How::Translated),
    ("name", crate::i18n::mark("Name"), How::Plain),
    ("types", crate::i18n::mark("File types"), How::Plain),
    ("sites", crate::i18n::mark("Sites"), How::Plain),
    // i18n: Import settings: a built-in category the user deleted (On: deleted)
    ("deleted", crate::i18n::mark("Deleted"), How::Plain),
];

const REGIONAL: &[(&str, &str, How)] = &[
    (
        "custom",
        crate::i18n::mark("Dates and times"),
        How::Words(DATES_WHOSE, false),
    ),
    (
        "order",
        crate::i18n::mark("Date order:"),
        How::Words(DATE_ORDERS, false),
    ),
    (
        "clock24",
        crate::i18n::mark("Clock:"),
        How::Words(CLOCKS, false),
    ),
    (
        "week_start",
        crate::i18n::mark("First day of the week:"),
        How::Words(WEEK_STARTS, false),
    ),
];

const SUBTITLES: &[(&str, &str, How)] = &[
    // i18n: Import settings: the subtitles' languages last chosen (codes such as en, de; "all" for every one)
    ("langs", crate::i18n::mark("Languages"), How::Plain),
    (
        "automatic",
        // i18n: Import settings: the site's automatic captions rather than the uploader's subtitles
        crate::i18n::mark("Automatic captions"),
        How::Plain,
    ),
    (
        "embed",
        // i18n: Import settings: subtitles put into the video file instead of beside it
        crate::i18n::mark("Put into the video file"),
        How::Plain,
    ),
];

/// A language's code (`de`, `pt-br`) by its own name, or the system's.
fn language(v: &Value) -> Option<String> {
    match v {
        // i18n: Import settings: View → Language follows the system's language
        Value::Null => Some(crate::i18n::t("The system's language").to_owned()),
        Value::String(code) => crate::i18n::info(code).map(|i| i.native.to_owned()),
        _ => None,
    }
}

/// Options → General → Keys: the key held while clicking a link to leave it to the browser, by
/// its name as the keyboard shows it.
fn bypass_key(v: &Value) -> Option<String> {
    Some(crate::settings::bypass_key_label(v.as_str()?).to_owned())
}

/// A video's sound language by its name; empty: each video's original.
fn sound_language(v: &Value) -> Option<String> {
    match v.as_str()? {
        "" => Some(crate::i18n::t("Each video's original").to_owned()),
        code => Some(
            crate::i18n::info_of_language(code.split('-').next().unwrap_or(code))
                .map_or_else(|| code.to_owned(), |i| i.native.to_owned()),
        ),
    }
}

/// Proxy type as Options' Type names it (a protocol's name).
fn proxy_kind(v: &Value) -> Option<String> {
    serde_json::from_value::<crate::settings::ProxyKind>(v.clone())
        .ok()
        .map(|k| k.label().to_owned())
}

/// A DNS service by its name, or the user's own.
fn dns_provider(v: &Value) -> Option<String> {
    match v.as_str()? {
        "" => Some(crate::i18n::t("The system's DNS").to_owned()),
        "custom" => Some(
            crate::options::no_colon_text(crate::i18n::t("Another DNS..."))
                .trim_end_matches(['.', '…'])
                .to_owned(),
        ),
        id => mdm_engine::dns::PRESETS
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.to_owned()),
    }
}

/// The four sounds: each event, on or off, and its file.
fn sounds(v: &Value) -> Option<String> {
    let all = v.as_array()?;
    let mut out = Vec::new();
    for (event, pair) in crate::options::SOUND_EVENTS.iter().zip(all) {
        out.push(format!("{}: {}", crate::i18n::t(event), sound(pair)?));
    }
    Some(out.join("; "))
}

/// One sound: on or off, and its file.
fn sound(pair: &Value) -> Option<String> {
    let on = pair.get(0)?.as_bool()?;
    let file = pair.get(1)?.as_str()?;
    let state = if on {
        crate::i18n::t("On")
    } else {
        crate::i18n::t("Off")
    };
    Some(if file.is_empty() {
        state.to_owned()
    } else {
        format!("{state}, {file}")
    })
}

/// Every setting an export carries, in Settings' order: its name and how its value reads.
pub const NAMES: &[(&str, &str, How)] = &[
    (
        "speed_limit_on",
        crate::i18n::mark("Speed Limiter"),
        How::Plain,
    ),
    (
        "speed_limit_kb",
        crate::i18n::mark("Top speed for each download"),
        How::Unit(Unit::KbPerSec, None),
    ),
    (
        "limiter_on_startup",
        crate::i18n::mark("Always turn on Speed Limiter on Mister Download Manager startup"),
        How::Plain,
    ),
    (
        "global_limit_on",
        // i18n: Import settings: Speed Limiter: one limit for all downloads together, on or off
        crate::i18n::mark("Limit for all downloads together"),
        How::Plain,
    ),
    (
        "global_limit_kb",
        // i18n: Import settings: Speed Limiter: the top speed of all downloads together
        crate::i18n::mark("Top speed for all downloads together"),
        How::Unit(Unit::KbPerSec, None),
    ),
    (
        "global_only_active",
        crate::i18n::mark("Only while I'm using the computer"),
        How::Plain,
    ),
    (
        "max_connections",
        crate::i18n::mark("Connections per download"),
        How::Unit(Unit::Count, None),
    ),
    (
        "retry_failed",
        crate::i18n::mark("Retries when a download fails:"),
        How::Unit(Unit::Count, Some(crate::i18n::mark("Off"))),
    ),
    (
        "many_connections",
        // i18n: Import settings: Options → Connection: the number of connections may go above 32
        crate::i18n::mark("Allow more than 32 connections"),
        How::Plain,
    ),
    (
        "show_complete",
        crate::i18n::mark("Show download complete dialog"),
        How::Plain,
    ),
    (
        "hold_popups",
        crate::i18n::mark("Don't show pop-ups while a full-screen app or presentation is running"),
        How::Plain,
    ),
    (
        "double_click_open",
        crate::i18n::mark("On Double click"),
        How::Words(DOUBLE_CLICK, false),
    ),
    (
        "confirm_delete",
        crate::i18n::mark("Confirm before deleting downloads"),
        How::Plain,
    ),
    (
        "delete_unfinished_files",
        // i18n: Import settings: Delete's last answer: an unfinished download's parts are deleted from the disk too
        crate::i18n::mark("Delete unfinished parts from the disk too"),
        How::Plain,
    ),
    (
        "delete_for_good",
        crate::i18n::mark("Delete files for good, without the Recycle Bin"),
        How::Plain,
    ),
    (
        "phone_delete_files",
        // i18n: Import settings: the phone's delete sheet's last answer: the finished files are deleted too
        crate::i18n::mark("Phone: delete the finished files too"),
        How::Plain,
    ),
    (
        "preview_pane",
        // i18n: Import settings: View → Preview pane, shown or not
        crate::i18n::mark("Preview pane"),
        How::Plain,
    ),
    (
        "dark_mode_support",
        crate::i18n::mark("Dark Mode support"),
        How::Plain,
    ),
    ("always_dark", crate::i18n::mark("Always dark"), How::Plain),
    ("theme", crate::i18n::mark("Theme"), How::Plain),
    (
        "interface_size",
        // i18n: Import settings: View → Interface size, a percentage
        crate::i18n::mark("Interface size"),
        How::Unit(Unit::Percent, None),
    ),
    (
        "interface_font",
        // i18n: Import settings: View → Font: the font file the interface is drawn in
        crate::i18n::mark("Font"),
        How::Text(crate::i18n::mark("System font")),
    ),
    (
        "interface_text_size",
        // i18n: Import settings: View → Font: the interface's text size, a percentage
        crate::i18n::mark("Text size"),
        How::Unit(Unit::Percent, None),
    ),
    // i18n: Import settings: View → Text: smooth text (On) or the classic sharp look (Off)
    ("smooth_text", crate::i18n::mark("Smooth text"), How::Plain),
    (
        "limits_on",
        crate::i18n::mark("Download limits"),
        How::Plain,
    ),
    (
        "limits_mb",
        crate::i18n::mark("Download at most"),
        How::Unit(Unit::Mb, None),
    ),
    (
        "limits_hours",
        // i18n: Import settings: Scheduler → Download limits: how many hours the limit counts over
        crate::i18n::mark("Download limits: every"),
        How::Unit(Unit::Hours, None),
    ),
    (
        "limits_warn",
        crate::i18n::mark("Show warning before stopping downloads"),
        How::Plain,
    ),
    (
        "launch_on_startup",
        crate::i18n::mark("Launch Mister Download Manager on startup"),
        How::Plain,
    ),
    (
        "language",
        crate::i18n::mark("Language"),
        How::With(language),
    ),
    (
        "clipboard_autostart",
        crate::i18n::mark("Offer to download links copied to the clipboard"),
        How::Plain,
    ),
    (
        "minimize_to_tray",
        crate::i18n::mark("Minimize to the notification area"),
        How::Plain,
    ),
    (
        "close_to_tray",
        crate::i18n::mark("Keep running when closing the window"),
        How::Plain,
    ),
    (
        "tray_icon",
        crate::i18n::mark("Show the icon in the notification area"),
        How::Plain,
    ),
    (
        "hide_dock_on_close",
        crate::i18n::mark("Hide the Dock icon when closing the main window"),
        How::Plain,
    ),
    (
        "tray_panel",
        crate::i18n::mark("Show downloads when the notification area icon is clicked"),
        How::Plain,
    ),
    (
        "keep_private_list",
        crate::i18n::mark("Keep private-window downloads in the list"),
        How::Plain,
    ),
    (
        "stats_record",
        crate::i18n::mark("Keep download statistics"),
        How::Plain,
    ),
    (
        "show_hide_hotkey",
        crate::i18n::mark("Shortcut to show or hide window:"),
        How::Text(crate::i18n::mark("(none)")),
    ),
    (
        "mv2_extensions",
        crate::i18n::mark("Extend the availability of Manifest 2 Chrome extensions"),
        How::Plain,
    ),
    (
        "advanced_integration",
        crate::i18n::mark("Use advanced browser integration"),
        How::Plain,
    ),
    (
        "browsers",
        crate::i18n::mark("Capture downloads from the following browsers:"),
        How::Pair(&How::Plain, &How::Plain),
    ),
    (
        "auto_types",
        crate::i18n::mark("Automatically start downloading the following file types:"),
        How::Plain,
    ),
    (
        "excluded_sites",
        crate::i18n::mark("Don't start downloading automatically from the following sites:"),
        How::Plain,
    ),
    (
        "excluded_addresses",
        // i18n: Import settings: Options → File types: the addresses never taken over from the browser
        crate::i18n::mark("Addresses never taken over"),
        How::Plain,
    ),
    (
        "video_panel",
        crate::i18n::mark("Show a download button over videos in browsers"),
        How::Plain,
    ),
    (
        "video_panel_sites",
        // i18n: Import settings: the sites where the download button over videos stays off
        crate::i18n::mark("Sites without the download button"),
        How::Plain,
    ),
    (
        "video_panel_compact",
        // i18n: Import settings: Download panels → Button size: always the small round button
        crate::i18n::mark("Download button: always compact"),
        How::Plain,
    ),
    (
        "video_panel_full",
        // i18n: Import settings: Download panels → Button size: always the button with its words
        crate::i18n::mark("Download button: always full"),
        How::Plain,
    ),
    (
        "video_panel_scale",
        crate::i18n::mark("Button size:"),
        How::Unit(Unit::Percent, None),
    ),
    (
        "capture_opened",
        crate::i18n::mark("Also take files the browser would open (PDF, music, video)"),
        How::Plain,
    ),
    (
        "capture_bypass_key",
        // i18n: Import settings: Options → General → Keys: the key held while clicking a link to leave its download to the browser
        crate::i18n::mark("Key held while clicking a link to leave it to the browser"),
        How::With(bypass_key),
    ),
    (
        "capture_min_kb",
        // i18n: Import settings: Options → File types: files smaller than this stay with the browser
        crate::i18n::mark("Smallest file taken over"),
        // i18n: Import settings: no smallest size: files of any size are taken over
        How::Unit(Unit::Kb, Some(crate::i18n::mark("Any size"))),
    ),
    (
        "regional",
        crate::i18n::mark("Dates and times"),
        How::Fields(REGIONAL),
    ),
    (
        "speed_bits",
        crate::i18n::mark("Show download speeds in bits per second (Mbit/s)"),
        How::Plain,
    ),
    (
        "category_dirs",
        // i18n: Import settings: a category's folder (Options → Save to)
        crate::i18n::mark("Category folder"),
        How::Pair(&How::Translated, &How::Plain),
    ),
    (
        "change_folder_on_last",
        crate::i18n::mark("Change folder for this category on last selected"),
        How::Plain,
    ),
    (
        "one_folder",
        // i18n: Import settings: Options → Save to's choice to save every download in General's folder
        crate::i18n::mark("One folder for every download"),
        How::Plain,
    ),
    (
        "set_creation_date",
        crate::i18n::mark("Set file creation date as provided by the server"),
        How::Plain,
    ),
    (
        "mark_downloads",
        crate::i18n::mark("Mark downloaded files as coming from the internet"),
        How::Plain,
    ),
    (
        "show_start_dialog",
        crate::i18n::mark("Show start download dialog"),
        How::Plain,
    ),
    (
        "show_progress",
        crate::i18n::mark("Download progress"),
        How::Plain,
    ),
    (
        "show_progress_minimized",
        // i18n: Import settings: a download's progress window opens minimized, on the taskbar
        crate::i18n::mark("Download progress: start minimized"),
        How::Plain,
    ),
    (
        "download_windows_side_by_side",
        // i18n: Import settings: download windows (progress, Download complete) open side by side in a corner of the screen, not over each other
        crate::i18n::mark("Download windows: side by side in a corner"),
        How::Plain,
    ),
    (
        "progress_details",
        // i18n: Import settings: a download's progress window opens with its details (connections, segments) shown, as Show details / Hide details last left it
        crate::i18n::mark("Download progress: show details"),
        How::Plain,
    ),
    (
        "only_add_to_queue",
        crate::i18n::mark("Do not start downloading, only add files to the queue"),
        How::Plain,
    ),
    (
        "start_immediately",
        crate::i18n::mark(
            "Start downloading immediately while displaying \"Download File Info\" dialog",
        ),
        How::Plain,
    ),
    (
        "queue_panel_later",
        crate::i18n::mark("Show queue selection panel on pressing \"Download Later\" button"),
        How::Plain,
    ),
    (
        "queue_panel_batch",
        crate::i18n::mark("Show queue selection panel on closing batch download dialogs"),
        How::Plain,
    ),
    (
        "ignore_mtime",
        crate::i18n::mark("Ignore file modification time changes when resuming a download"),
        How::Plain,
    ),
    (
        "exit_when_all_done",
        crate::i18n::mark("Exit MDM when all downloads finish"),
        How::Plain,
    ),
    (
        "duplicate_action",
        crate::i18n::mark("If a duplicate download link is added:"),
        How::Words(DUPLICATE, false),
    ),
    (
        "user_agent",
        crate::i18n::mark("User-Agent for manually added downloads:"),
        How::Text(crate::i18n::mark("Automatic")),
    ),
    (
        "conn_exceptions",
        // i18n: Import settings: Options → Connection → Exceptions: a server and its number of connections
        crate::i18n::mark("Connections per server"),
        How::Pair(&How::Plain, &How::Unit(Unit::Count, None)),
    ),
    (
        "site_rules",
        crate::i18n::mark("Site rules"),
        How::Fields(SITE_RULE),
    ),
    (
        "proxy_from_browser",
        // i18n: Import settings: Options → Proxy / Socks: the proxy taken from the browser's settings
        crate::i18n::mark("Proxy from the browser"),
        How::Plain,
    ),
    (
        "proxy_mode",
        crate::i18n::mark("Proxy / socks configuration"),
        How::Words(PROXY_MODES, false),
    ),
    (
        "proxy_none_chosen",
        // i18n: Import settings: "No proxy/socks" was chosen on the Proxy / Socks page, so video sites go without a proxy too
        crate::i18n::mark("No proxy for video sites either"),
        How::Plain,
    ),
    (
        "proxy_script",
        // i18n: Import settings: Options → Proxy / Socks: the automatic configuration script's address
        crate::i18n::mark("Proxy configuration script"),
        How::Plain,
    ),
    (
        "proxy_host",
        crate::i18n::mark("Proxy server address"),
        How::Plain,
    ),
    // i18n: Import settings: Options → Proxy / Socks: the proxy server's port
    ("proxy_port", crate::i18n::mark("Proxy port"), How::Plain),
    (
        "proxy_user",
        crate::i18n::mark("Proxy user name"),
        How::Plain,
    ),
    (
        "proxy_http",
        // i18n: Import settings: Options → Proxy / Socks: the proxy is used for http:// addresses
        crate::i18n::mark("Proxy for HTTP"),
        How::Plain,
    ),
    (
        "proxy_https",
        // i18n: Import settings: Options → Proxy / Socks: the proxy is used for https:// addresses
        crate::i18n::mark("Proxy for HTTPS"),
        How::Plain,
    ),
    // i18n: Import settings: Options → Proxy / Socks: the proxy is used for ftp:// addresses
    ("proxy_ftp", crate::i18n::mark("Proxy for FTP"), How::Plain),
    (
        "proxy_kind",
        // i18n: Import settings: Options → Proxy / Socks: HTTP, SOCKS4 or SOCKS5
        crate::i18n::mark("Proxy type"),
        How::With(proxy_kind),
    ),
    (
        "proxy_remote_dns",
        crate::i18n::mark("Look up site names through the proxy"),
        How::Plain,
    ),
    (
        "dns_mode",
        crate::i18n::mark("DNS settings"),
        How::Words(DNS_MODES, false),
    ),
    (
        "dns_provider",
        // i18n: Import settings: Options → Connection → DNS settings: the DNS service chosen
        crate::i18n::mark("DNS service"),
        How::With(dns_provider),
    ),
    // i18n: Import settings: Options → Connection → DNS settings: the DNS servers' addresses typed
    ("dns_servers", crate::i18n::mark("DNS servers"), How::Plain),
    (
        "dns_tls_name",
        crate::i18n::mark("DNS over TLS"),
        How::Plain,
    ),
    (
        "dns_doh_url",
        crate::i18n::mark("DNS over HTTPS address"),
        How::Plain,
    ),
    (
        "dns_nextdns_id",
        // i18n: Import settings: Options → Connection → DNS settings: the NextDNS configuration's ID
        crate::i18n::mark("NextDNS ID"),
        How::Plain,
    ),
    (
        "dns_fallback",
        crate::i18n::mark("If it can't be reached, use the system's DNS"),
        How::Plain,
    ),
    (
        "net_adapter",
        // i18n: Import settings: Options → Connection: the network adapter downloads go through
        crate::i18n::mark("Network adapter"),
        How::Text(crate::i18n::mark("Any (the system chooses)")),
    ),
    (
        "ftp_passive",
        crate::i18n::mark("Use FTP in PASV mode"),
        How::Plain,
    ),
    (
        "debrid_on",
        crate::i18n::mark("Download supported file-host links through these accounts"),
        How::Plain,
    ),
    (
        "debrid_torrents",
        crate::i18n::mark(
            "Send torrents and magnet links to the first account instead of to peers",
        ),
        How::Plain,
    ),
    ("sounds", crate::i18n::mark("Sounds"), How::With(sounds)),
    (
        "automation_api",
        // i18n: Import settings: the local automation API (status queries over MDM's command channel)
        crate::i18n::mark("Automation API"),
        How::Plain,
    ),
    (
        "remote_on",
        crate::i18n::mark("Let phones and computers on the local network control MDM"),
        How::Plain,
    ),
    (
        "remote_port",
        // i18n: Import settings: Options → Remote: the remote control's port
        crate::i18n::mark("Remote control port"),
        How::Unit(Unit::Port, None),
    ),
    (
        "remote_listen",
        // i18n: Import settings: Options → Remote → Listen on: the address the remote control answers on
        crate::i18n::mark("Remote control address"),
        How::Words(LISTEN_ON, true),
    ),
    (
        "aria2_on",
        crate::i18n::mark("Answer aria2 RPC calls"),
        How::Plain,
    ),
    (
        "aria2_port",
        // i18n: Import settings: Options → Remote → aria2 RPC: its port
        crate::i18n::mark("aria2 RPC port"),
        How::Unit(Unit::Port, None),
    ),
    (
        "aria2_network",
        crate::i18n::mark("Also from the local network (Remote's Listen on)"),
        How::Plain,
    ),
    (
        "aria2_pages",
        // i18n: Import settings: Options → Remote → aria2 RPC: web pages of other sites may call it (AriaNg in a browser tab)
        crate::i18n::mark("Let web pages use aria2 RPC (AriaNg in a browser tab)"),
        How::Plain,
    ),
    (
        "torrent_keep_sharing",
        crate::i18n::mark("Keep sharing torrents after they finish"),
        How::Plain,
    ),
    (
        "torrent_save_file",
        crate::i18n::mark("Save .torrent links as a normal download"),
        How::Plain,
    ),
    (
        "torrent_no_magnets",
        // i18n: Torrent settings: MDM doesn't take magnet links (from the browser or the system); another torrent program gets them
        crate::i18n::mark("Leave magnet links to another program"),
        How::Plain,
    ),
    (
        "torrent_incoming",
        // i18n: Import settings: Torrent settings: accept connections from other peers
        crate::i18n::mark("Incoming torrent connections"),
        How::Plain,
    ),
    (
        "torrent_upnp",
        // i18n: Import settings: Torrent settings: open the torrent port on the router (UPnP)
        crate::i18n::mark("Open the torrent port on the router"),
        How::Plain,
    ),
    (
        "torrent_port",
        // i18n: Import settings: Torrent settings: the port torrents listen on
        crate::i18n::mark("Torrent port"),
        How::Unit(Unit::Port, Some(crate::i18n::mark("Any free port"))),
    ),
    (
        "torrent_utp",
        crate::i18n::mark("Connect over uTP too"),
        How::Plain,
    ),
    (
        "torrent_dht",
        crate::i18n::mark("Find peers through the DHT"),
        How::Plain,
    ),
    (
        "torrent_lsd",
        crate::i18n::mark("Find peers on the local network"),
        How::Plain,
    ),
    (
        "torrent_proxy",
        // i18n: Import settings: Torrent settings: torrents' connections through the proxy too
        crate::i18n::mark("Torrents through the proxy"),
        How::Plain,
    ),
    (
        "torrent_blocklist",
        // i18n: Import settings: Torrent settings: the address of the list of blocked peers
        crate::i18n::mark("Torrent blocklist"),
        How::Text(crate::i18n::mark("(none)")),
    ),
    (
        "torrent_public_trackers",
        crate::i18n::mark("Add the trackers of this public list to public torrents:"),
        How::Plain,
    ),
    (
        "torrent_public_trackers_url",
        // i18n: Import settings: Torrent settings: the address of the public trackers' list
        crate::i18n::mark("Public trackers list"),
        // i18n: Import settings: the public trackers' list MDM uses when none is typed
        How::Text(crate::i18n::mark("MDM's default list")),
    ),
    (
        "torrent_extra_trackers",
        // i18n: Import settings: Torrent settings: the user's own trackers, added to every new public torrent
        crate::i18n::mark("Your own trackers"),
        How::Plain,
    ),
    (
        "torrent_watch_dir",
        // i18n: Import settings: Torrent settings: the folder MDM watches for .torrent files
        crate::i18n::mark("Watched folder for .torrent files"),
        // i18n: Import settings: no watched folder
        How::Text(crate::i18n::mark("None")),
    ),
    (
        "torrent_watch_quiet",
        crate::i18n::mark("Add them without asking"),
        How::Plain,
    ),
    (
        "torrent_banned",
        // i18n: Import settings: Torrent settings: the peers' addresses torrents never connect to
        crate::i18n::mark("Banned peers"),
        How::Plain,
    ),
    (
        "torrent_excluded",
        // i18n: Import settings: Add torrent: the file names whose files start unticked (*.lnk, *.exe)
        crate::i18n::mark("Excluded file names"),
        How::Plain,
    ),
    (
        "torrent_create_folder",
        // i18n: Import settings: Add torrent: whether a torrent of several files gets a folder of its own in Save to
        crate::i18n::mark("Create a folder for each torrent"),
        How::Plain,
    ),
    (
        "torrent_stop_idle",
        crate::i18n::mark("Stop the torrent engine when no torrent is running"),
        How::Plain,
    ),
    (
        "torrent_upload_on",
        crate::i18n::mark("Limit uploading"),
        How::Plain,
    ),
    (
        "torrent_upload_kb",
        crate::i18n::mark("Upload limit"),
        How::Unit(Unit::KbPerSec, None),
    ),
    (
        "torrent_stop_ratio_on",
        crate::i18n::mark("Stop at a share ratio"),
        How::Plain,
    ),
    (
        "torrent_stop_ratio",
        crate::i18n::mark("Share ratio"),
        How::Unit(Unit::Ratio, None),
    ),
    (
        "torrent_stop_minutes_on",
        crate::i18n::mark("Stop after a sharing time"),
        How::Plain,
    ),
    (
        "torrent_stop_minutes",
        crate::i18n::mark("Sharing time"),
        How::Unit(Unit::Minutes, None),
    ),
    (
        "torrent_stop_seeds_on",
        crate::i18n::mark("Stop once enough other seeds share it"),
        How::Plain,
    ),
    (
        "torrent_stop_seeds",
        crate::i18n::mark("Other seeds"),
        How::Unit(Unit::Count, None),
    ),
    (
        "torrent_encryption",
        crate::i18n::mark("Encryption:"),
        How::Words(ENCRYPTION, false),
    ),
    (
        "torrent_metered_pause",
        crate::i18n::mark("Pause sharing on metered connections (mobile data, hotspots)"),
        How::Plain,
    ),
    (
        "torrent_upload_auto",
        crate::i18n::mark("Use at most half of my upload speed"),
        How::Plain,
    ),
    (
        "update_check",
        crate::i18n::mark("Check for updates"),
        How::Plain,
    ),
    (
        "custom_categories",
        crate::i18n::mark("Categories"),
        How::Fields(CUSTOM_CATEGORY),
    ),
    (
        "builtin_categories",
        // i18n: Import settings: the built-in categories the user renamed, gave other file types or deleted
        crate::i18n::mark("Built-in categories"),
        How::Fields(BUILTIN_CATEGORY),
    ),
    (
        "video_subs",
        crate::i18n::mark("Subtitles"),
        How::Fields(SUBTITLES),
    ),
    (
        "video_chapters",
        crate::i18n::mark("Embed chapters"),
        How::Plain,
    ),
    (
        "video_split_chapters",
        crate::i18n::mark("Split into chapters"),
        How::Plain,
    ),
    (
        "video_cover",
        crate::i18n::mark("Put the video's thumbnail in the audio file as its cover"),
        How::Plain,
    ),
    (
        "video_container",
        // i18n: Import settings: the file type videos are saved in (Download video: MP4 or MKV)
        crate::i18n::mark("Video file type"),
        How::Plain,
    ),
    (
        "playlist_name_template",
        // i18n: Import settings: the template a playlist's videos are named with (Download video, File names)
        crate::i18n::mark("Playlist file names"),
        How::Plain,
    ),
    (
        "video_sound_language",
        crate::i18n::mark("Videos' sound"),
        How::With(sound_language),
    ),
    (
        "video_cookies",
        crate::i18n::mark("Cookies for video sites"),
        How::Words(VIDEO_COOKIES, true),
    ),
    (
        "video_cookies_profile",
        // i18n: Import settings: Options → Downloads → Cookies for video sites: the browser's profile
        crate::i18n::mark("Browser profile for cookies"),
        // i18n: Import settings: no profile chosen: the browser's last used one
        How::Text(crate::i18n::mark("The browser's last used")),
    ),
    (
        "video_cookies_file",
        // i18n: Import settings: Options → Sites Logins → Cookies for video sites: the cookie file chosen
        crate::i18n::mark("Cookie file for video sites"),
        How::Text(crate::i18n::mark("(none)")),
    ),
    (
        "ytdlp_config",
        crate::i18n::mark("Use my yt-dlp config file"),
        How::Plain,
    ),
    (
        "extract_auto",
        crate::i18n::mark("Extract archives when their download completes"),
        How::Plain,
    ),
    (
        "hide_auto_7zip_notice",
        // i18n: Import settings: the reminder that 7-Zip is missing after an automatic extraction is skipped
        crate::i18n::mark("Don't remind me that 7-Zip is missing"),
        How::Plain,
    ),
    (
        "extract_delete",
        crate::i18n::mark("Then move the archives to the Recycle Bin"),
        How::Plain,
    ),
    (
        "extract_in_place",
        crate::i18n::mark("Extract in place with HatchZip: only the files need room"),
        How::Plain,
    ),
    (
        "seven_zip_path",
        // i18n: Import settings: the setting Options → Archives → Use another program... chooses
        crate::i18n::mark("7-Zip program"),
        // i18n: Import settings: no 7-Zip program chosen: the one MDM finds
        How::Text(crate::i18n::mark("The one MDM finds")),
    ),
    (
        "extract_subfolder",
        crate::i18n::mark("What an archive holds goes:"),
        How::Words(EXTRACT_INTO, false),
    ),
    (
        "test_archives",
        crate::i18n::mark("Test archives when their download completes"),
        How::Plain,
    ),
    (
        "test_archives_gb",
        crate::i18n::mark("Test archives up to"),
        How::Unit(Unit::Gb, None),
    ),
    (
        "grabber_check",
        crate::i18n::mark("Look links up when they arrive (name, size, online)"),
        How::Plain,
    ),
    (
        "grabber_hide_pages",
        crate::i18n::mark("Hide web pages"),
        How::Plain,
    ),
    (
        "add_url_page_files",
        crate::pagefiles::TICK_LABEL,
        How::Plain,
    ),
    (
        "grabber_depth",
        // i18n: Import settings: Link grabber: how many levels of subfolders a folder given to it is read into
        crate::i18n::mark("Subfolder levels read"),
        How::Unit(Unit::Count, None),
    ),
    (
        "grabber_types",
        crate::i18n::mark("Only these file types"),
        How::Text(crate::i18n::mark("All file types")),
    ),
    (
        "cnl_on",
        crate::i18n::mark("Accept Click'n'Load from web pages (port 9666)"),
        How::Plain,
    ),
    (
        "cnl_sites",
        // i18n: Import settings: the sites allowed or blocked from sending links by Click'n'Load
        crate::i18n::mark("Click'n'Load sites"),
        How::Pair(&How::Plain, &How::Words(ON_OFF_ALLOWED, false)),
    ),
];

fn row(key: &str) -> Option<&'static (&'static str, &'static str, How)> {
    NAMES.iter().find(|(k, _, _)| *k == key)
}

/// A setting's name as the review shows it, translated (a label's colon taken off); None for
/// a key this version doesn't know.
pub fn name(key: &str) -> Option<String> {
    row(key).map(|(_, label, _)| crate::options::no_colon_text(crate::i18n::t(label)).to_owned())
}

/// A setting's value in words ([`NAMES`]); a key this version doesn't know as it is.
pub fn value(key: &str, v: &Value) -> String {
    words(&row(key).map_or(How::Plain, |(_, _, how)| *how), v)
}

/// A value as `how` reads it: a list entry by entry.
pub fn words(how: &How, v: &Value) -> String {
    if let Value::Array(a) = v {
        let pair = matches!(how, How::Pair(..)) && !a.is_empty() && !a.iter().any(Value::is_array);
        if !pair && !matches!(how, How::With(_)) {
            if a.is_empty() {
                // i18n: Import settings: a list setting that holds nothing (no folders, no sites)
                return crate::i18n::t("(none)").to_owned();
            }
            return a
                .iter()
                .map(|e| words(how, e))
                .collect::<Vec<_>>()
                .join("; ");
        }
    }
    match how {
        How::Plain => plain(v),
        How::Text(none) => match v {
            Value::Null => crate::i18n::t(none).to_owned(),
            Value::String(s) if s.trim().is_empty() => crate::i18n::t(none).to_owned(),
            _ => plain(v),
        },
        How::Words(table, _) => {
            let k = as_key(v);
            table
                .iter()
                .find(|(w, _)| *w == k)
                .map_or_else(|| plain(v), |(_, l)| crate::i18n::t(l).to_owned())
        }
        How::Unit(unit, zero) => match (v.as_u64(), zero) {
            (Some(0), Some(zero)) => crate::i18n::t(zero).to_owned(),
            (Some(n), _) => in_unit(*unit, n),
            _ => plain(v),
        },
        How::Translated => v
            .as_str()
            .map_or_else(|| plain(v), |s| crate::i18n::t(s).to_owned()),
        How::Pair(a, b) => match v.as_array().map(Vec::as_slice) {
            Some([x, y]) => format!("{}: {}", words(a, x), words(b, y)),
            _ => plain(v),
        },
        How::Fields(fields) => match v {
            Value::Object(o) => record(fields, o, None),
            _ => plain(v),
        },
        How::With(f) => f(v).unwrap_or_else(|| plain(v)),
    }
}

/// A record's fields by their names ([`How::Fields`]), the field `skip` left out.
fn record(
    fields: &[(&str, &str, How)],
    o: &serde_json::Map<String, Value>,
    skip: Option<&str>,
) -> String {
    fields
        .iter()
        .filter(|(k, label, _)| !label.is_empty() && Some(*k) != skip)
        .filter_map(|(k, label, how)| {
            let f = o.get(*k)?;
            let empty = f.is_null()
                || f.as_str().is_some_and(str::is_empty)
                || f.as_array().is_some_and(Vec::is_empty);
            (!empty).then(|| {
                format!(
                    "{}: {}",
                    crate::options::no_colon_text(crate::i18n::t(label)),
                    words(how, f)
                )
            })
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// One entry of list setting `key` (#2600), at its place `at`, in words: what it is (a rule's
/// site, a category's name, a sound's event, a tracker's address) and the rest of its value
/// (empty when the entry is all its name).
pub fn entry(key: &str, at: usize, v: &Value) -> (String, String) {
    let how = row(key).map_or(How::Plain, |(_, _, how)| *how);
    match (how, v) {
        (How::With(_), _) if key == "sounds" => (
            crate::options::SOUND_EVENTS
                .get(at)
                .map(|e| crate::i18n::t(e).to_owned())
                .unwrap_or_default(),
            sound(v).unwrap_or_else(|| plain(v)),
        ),
        (How::Pair(a, b), Value::Array(pair)) if pair.len() == 2 => {
            (words(a, &pair[0]), words(b, &pair[1]))
        }
        (How::Fields(fields), Value::Object(o)) => {
            let named = ["site", "category", "name"].into_iter().find(|k| {
                fields
                    .iter()
                    .any(|(f, label, _)| f == k && !label.is_empty())
                    && o.get(*k).is_some_and(|v| !v.is_null())
            });
            match named {
                Some(k) => {
                    let field = fields.iter().find(|(f, _, _)| *f == k).map(|f| f.2);
                    (
                        words(&field.unwrap_or(How::Plain), &o[k]),
                        record(fields, o, Some(k)),
                    )
                }
                None => (record(fields, o, None), String::new()),
            }
        }
        (how, v) => (words(&how, v), String::new()),
    }
}

/// A value as the file writes it, for [`How::Words`]: `3`, `true`, `dmy`.
fn as_key(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn in_unit(unit: Unit, n: u64) -> String {
    // The list's own unit templates (model.rs), with the language's digits.
    let measure =
        |template: &str| crate::i18n::i18n().measure(crate::i18n::lang(), n as f64, 0, template);
    let count = crate::i18n::integer(n);
    match unit {
        Unit::KbPerSec => measure("{n} KB/sec"),
        Unit::Kb => measure("{n} KB"),
        Unit::Mb => measure("{n} MB"),
        Unit::Gb => measure("{n} GB"),
        Unit::Hours => crate::i18n::tn(n, "{n} hour", "{n} hours").replace("{n}", &count),
        Unit::Minutes => crate::i18n::tn(n, "{n} minute", "{n} minutes").replace("{n}", &count),
        Unit::Percent => crate::i18n::percent(n as f64 / 100.0, 0),
        Unit::Ratio => crate::i18n::decimal(n as f64 / 100.0, 2),
        Unit::Count => count,
        Unit::Port => n.to_string(),
    }
}

/// A value with no words of its own (a newer MDM's setting): On / Off, a number, a text.
pub fn plain(v: &Value) -> String {
    match v {
        // i18n: Import settings: a setting that is not set (no font chosen, no limit)
        Value::Null => crate::i18n::t("(not set)").to_owned(),
        // i18n: Import settings: an on/off setting's value: on
        Value::Bool(true) => crate::i18n::t("On").to_owned(),
        // i18n: Import settings: an on/off setting's value: off
        Value::Bool(false) => crate::i18n::t("Off").to_owned(),
        Value::Number(n) => n.to_string(),
        // i18n: Import settings: a text setting that is empty
        Value::String(s) if s.is_empty() => crate::i18n::t("(empty)").to_owned(),
        Value::String(s) => s.clone(),
        Value::Array(a) if a.is_empty() => crate::i18n::t("(none)").to_owned(),
        Value::Array(a) => a.iter().map(plain).collect::<Vec<_>>().join("; "),
        Value::Object(o) => o
            .iter()
            .filter(|(_, v)| !v.is_null())
            .map(|(k, v)| format!("{k}: {}", plain(v)))
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// What in a value `how` would show raw (a bare number, a field's key, a value with no words),
/// by where it is: none for a value it words fully.
#[cfg(test)]
pub fn unworded(how: &How, v: &Value, at: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Value::Array(a) = v {
        let pair = matches!(how, How::Pair(..)) && !a.is_empty() && !a.iter().any(Value::is_array);
        if !pair && !matches!(how, How::With(_)) {
            for (i, e) in a.iter().enumerate() {
                out.extend(unworded(how, e, &format!("{at}[{i}]")));
            }
            return out;
        }
    }
    let raw = |why: &str| vec![format!("{at}: {why} ({v})")];
    match how {
        How::Plain | How::Text(_) => match v {
            Value::Number(_) => raw("a bare number"),
            Value::Object(_) => raw("a record's raw fields"),
            _ => out,
        },
        How::Words(table, other) => {
            let k = as_key(v);
            if table.iter().any(|(w, _)| *w == k) || (*other && v.is_string()) {
                out
            } else {
                raw("a value with no words")
            }
        }
        How::Unit(..) => {
            if v.is_u64() {
                out
            } else {
                raw("not a number")
            }
        }
        How::Translated => {
            if v.is_string() {
                out
            } else {
                raw("not a name")
            }
        }
        How::Pair(a, b) => match v.as_array().map(Vec::as_slice) {
            Some([x, y]) => {
                out.extend(unworded(a, x, &format!("{at}.0")));
                out.extend(unworded(b, y, &format!("{at}.1")));
                out
            }
            _ => raw("not a pair"),
        },
        How::Fields(fields) => match v {
            Value::Object(o) => {
                for (k, f) in o {
                    match fields.iter().find(|(name, _, _)| name == k) {
                        None if !f.is_null() => out.push(format!("{at}.{k}: a field with no name")),
                        Some((_, label, how)) if !label.is_empty() => {
                            out.extend(unworded(how, f, &format!("{at}.{k}")));
                        }
                        _ => {}
                    }
                }
                out
            }
            _ => raw("not a record"),
        },
        How::With(f) => {
            if f(v).is_some() {
                out
            } else {
                raw("a value with no words")
            }
        }
    }
}

/// How a setting reads ([`NAMES`]), for the guard test.
#[cfg(test)]
pub fn how(key: &str) -> Option<How> {
    row(key).map(|(_, _, how)| *how)
}
