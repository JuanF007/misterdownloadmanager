//! Settings as a portable text (#1891): Options → Export / Import... (and the phone's Settings →
//! Export and import) write them to a file or copy them as text, and read either back. One
//! format for both, readable JSON that survives a chat or a mail:
//!
//! ```json
//! { "mdm_settings": 1, "mdm_version": "0.6.0", "settings": { "max_connections": 16, ... } }
//! ```
//!
//! Never in it ([`LEFT_OUT`]): the passwords and sign-ins (they stay in the system's keychain),
//! the download list (it has its own export), and what belongs to one computer (window places,
//! histories, what was asked once). Install IDs and crash-report state aren't settings at all
//! (crash.rs keeps them in files of their own), so nothing here can carry them.
//!
//! Reading is never applying: [`read`] takes the text apart, [`review`] works out what would
//! change (each setting, its value now and the new one), off the window's thread because it
//! looks at the disk (a folder on a network drive that is gone can take seconds), and the
//! person applies the list or not. Settings from a newer MDM are read as far as this one
//! understands them; keys it doesn't know are kept in the settings (`Settings::extra`), so they
//! are there once MDM is updated, and a value it can't read is left as it is.

use std::path::Path;

use serde_json::{Map, Value};

use crate::settings::Settings;

/// The format written now: `"mdm_settings": 1`. A text with a higher number is read as far as
/// it goes.
pub const FORMAT: u64 = 1;
/// The key that says a text is MDM's settings, its format's number.
const TAG: &str = "mdm_settings";
/// The settings file's name when it is saved (Export).
pub const FILE_NAME: &str = "mdm-settings.json";
/// The largest settings file read: a real one is some kilobytes.
pub const MAX_BYTES: u64 = 1 << 20;

/// Why a setting is never exported or imported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    /// A password, a sign-in, a token: kept in the system's keychain, never in a text.
    Secret,
    /// This computer's or this window's own: places, sizes, what was asked once, histories.
    Machine,
}

/// The settings never exported or imported, by their key, and why. A new setting that holds a
/// secret goes here (`a_secret_like_setting_is_never_exported` fails until it is listed, or
/// listed in [`NOT_SECRET`] with the reason it is not one).
pub const LEFT_OUT: &[(&str, Left)] = &[
    // Secrets: in the system's keychain on disk (secrets.rs), never in an export.
    ("proxy_pass", Left::Secret),
    ("archive_passwords", Left::Secret),
    ("aria2_token", Left::Secret),
    ("site_logins", Left::Secret),
    ("debrid_accounts", Left::Secret),
    // The windows as they were left on this computer's screens.
    ("window", Left::Machine),
    ("window_maximized", Left::Machine),
    ("categories_width", Left::Machine),
    ("show_categories", Left::Machine),
    ("branches", Left::Machine),
    ("view", Left::Machine),
    ("preview_width", Left::Machine),
    ("drop_target", Left::Machine),
    ("drop_target_pos", Left::Machine),
    ("mini_mode", Left::Machine),
    ("mini_mode_rect", Left::Machine),
    ("mini_mode_on_top", Left::Machine),
    ("grabber_size", Left::Machine),
    ("grabber_queue", Left::Machine),
    ("scheduler_size", Left::Machine),
    ("column_widths", Left::Machine),
    ("file_info_width", Left::Machine),
    ("file_info_sizes", Left::Machine),
    ("video_size", Left::Machine),
    // Where the user last moved each kind of download window, in this computer's screen pixels.
    ("download_window_places", Left::Machine),
    // How this computer draws MDM (its graphics, its desktop session).
    ("renderer", Left::Machine),
    ("window_system", Left::Machine),
    // What this copy asked once, its snooze and its last update check.
    ("language_asked", Left::Machine),
    ("helpers_asked", Left::Machine),
    // Folder preparation belongs to this installation; another copy must prepare its own.
    ("category_folders_initialized", Left::Machine),
    ("extension_never_ask", Left::Machine),
    ("software_renderer_asked", Left::Machine),
    ("win7_switch_asked", Left::Machine),
    ("private_notice_shown", Left::Machine),
    ("complete_snoozed_until", Left::Machine),
    ("update_checked", Left::Machine),
    // How this copy's list file was read (#2730); a text says it at its top instead (`export`).
    ("proxy_2730", Left::Machine),
    // The system's own registration of .torrent files and magnet links (Torrent settings set
    // it up on this computer; a value alone would only make the box say what isn't so).
    ("torrent_handler", Left::Machine),
    ("torrent_associations", Left::Machine),
    // Whether this copy asked "Keep sharing?" (#2577): its person answered here; another
    // computer's MDM asks its own person once. An import that changes Keep sharing counts as
    // the answer (`App::follow_running`).
    ("torrent_share_asked", Left::Machine),
    // Whether this copy asked about Windows Firewall (#1663): the rule is this computer's.
    ("torrent_firewall_asked", Left::Machine),
    // The upload speeds measured on this computer's networks (by a hash of their names) for
    // the automatic upload cap (sharecap.rs): another computer's connections are its own.
    ("torrent_upload_measured", Left::Machine),
    // The addresses and folders used here: the list's, not settings.
    ("url_history", Left::Machine),
    ("folder_history", Left::Machine),
    // The certificates this computer's person chose to trust anyway (Connection → Certificate):
    // a trust decision made here, never carried to another computer or brought in from one.
    ("allowed_certs", Left::Machine),
    // The start check's findings on this computer (#2544, startcheck.rs): the folders used here
    // instead of ones that can't be written, and the windows turned off for problems found here.
    ("moved_places", Left::Machine),
    ("start_checks_off", Left::Machine),
];

/// Keys whose names look like a secret's and aren't, and why.
pub const NOT_SECRET: &[(&str, &str)] = &[
    ("show_hide_hotkey", "a keyboard shortcut"),
    (
        "capture_bypass_key",
        "the keyboard key held while clicking a link to leave it to the browser",
    ),
    (
        "video_cookies",
        "the name of the browser yt-dlp reads cookies from",
    ),
    (
        "video_cookies_profile",
        "that browser's profile name or folder",
    ),
    (
        "video_cookies_file",
        "the place of a cookie file, never its cookies",
    ),
    ("proxy_user", "the proxy's user name, never its password"),
    ("ftp_passive", "FTP's passive mode, on or off"),
];

use crate::settings::RETIRED;

/// Whether a key's name looks like it holds a secret.
pub fn secret_like(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    [
        "pass",
        "secret",
        "token",
        "credential",
        "cookie",
        "login",
        "auth",
        "key",
        "session",
    ]
    .iter()
    .any(|w| k.contains(w))
}

fn left_out(key: &str) -> bool {
    LEFT_OUT.iter().any(|(k, _)| *k == key) || RETIRED.contains(&key)
}

/// A key that goes into a text and comes out of one: none left out, and an unknown key (a newer
/// MDM's) only when its name doesn't look like a secret's.
fn carried(key: &str, known: bool) -> bool {
    !left_out(key) && (known || !secret_like(key) || NOT_SECRET.iter().any(|(k, _)| *k == key))
}

/// The settings' keys this version knows (every field, by its name in the file).
fn known_keys() -> std::collections::HashSet<String> {
    let mut s = Settings {
        complete_snoozed_until: Some(0),
        window_system: Some(crate::settings::WindowSystemPick::X11),
        interface_font: Some("font".into()),
        ..Default::default()
    };
    s.extra.clear();
    let mut keys: std::collections::HashSet<String> = crate::secrets::prepared(|| {
        serde_json::to_value(&s)
            .ok()
            .and_then(|v| v.as_object().map(|o| o.keys().cloned().collect()))
            .unwrap_or_default()
    });
    // Read only, under its old name.
    keys.insert("torrent_associations".into());
    keys
}

/// What a site rule's request header named so may hold: a sign-in.
pub(crate) fn secret_header(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    n == "cookie" || n == "authorization" || n == "proxy-authorization" || secret_like(&n)
}

/// An address with a sign-in in it, without it: `socks5://me:pw@host` and `me:pw@host:1080`
/// (a proxy typed without its scheme, as Options keeps it) become `socks5://host` and
/// `host:1080`. Without a scheme, only a user name with a password (`me:pw@`) is taken out,
/// unless `address` says the text is an address (a proxy's), when a user name alone is too.
fn without_login(text: &str, address: bool) -> Option<String> {
    let t = text.trim();
    if !t.contains('@') {
        return None;
    }
    if let Some((scheme, rest)) = t.split_once("://") {
        if let Ok(mut url) = url::Url::parse(t) {
            if url.username().is_empty() && url.password().is_none() {
                return None;
            }
            url.set_username("").ok()?;
            url.set_password(None).ok()?;
            return Some(url.to_string());
        }
        return without_userinfo(rest, true).map(|rest| format!("{scheme}://{rest}"));
    }
    without_userinfo(t, address)
}

/// `user:pw@host/rest` without its `user:pw@` (with `any`, `user@` too), when what follows the
/// `@` is a host (a name, an address, a port): never a part of a path or of a sentence.
fn without_userinfo(rest: &str, any: bool) -> Option<String> {
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let (user, host) = authority.rsplit_once('@')?;
    let host_like = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-_:[]".contains(c));
    let user_like = !user.is_empty() && !user.contains(['\\', ' ', '\t']);
    (host_like && user_like && (any || user.contains(':'))).then(|| format!("{host}{tail}"))
}

/// Every string in `v` with a sign-in in it, without it ([`without_login`]).
pub(crate) fn scrub_logins(v: &mut Value, address: bool) {
    match v {
        Value::String(s) => {
            if let Some(clean) = without_login(s, address) {
                *s = clean;
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|v| scrub_logins(v, address)),
        Value::Object(o) => o.values_mut().for_each(|v| scrub_logins(v, address)),
        _ => {}
    }
}

/// Whether an address carries a sign-in of its own: a query (`?passkey=…`, `?token=…`) or a
/// path part that looks like a key (a private tracker's `/0a1b…9f/announce`, a DNS service's
/// account in its DNS over HTTPS address). Such an address is the account's, not a setting.
pub fn private_address(text: &str) -> bool {
    let Ok(url) = url::Url::parse(text.trim()) else {
        return false;
    };
    url.query().is_some_and(|q| !q.is_empty())
        || url.path_segments().into_iter().flatten().any(key_like)
}

/// A part of an address that looks like a key: 16 letters and digits or more, both in it.
fn key_like(part: &str) -> bool {
    part.len() >= 16
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && part.chars().any(|c| c.is_ascii_digit())
        && part.chars().any(|c| c.is_ascii_alphabetic())
}

/// The settings that are addresses, each left out when it carries a sign-in of its own
/// ([`private_address`]); a list keeps its other entries.
const ADDRESSES: &[&str] = &[
    "torrent_extra_trackers",
    "torrent_blocklist",
    "torrent_public_trackers_url",
    "dns_doh_url",
    "proxy_script",
];

/// The settings that name a proxy: a user name in them goes too ([`without_login`]).
const PROXY_ADDRESSES: &[&str] = &["proxy_host"];

/// The settings' object as it may be carried: the keys left out gone, site rules without their
/// proxy password and secret headers, no address with a login in it. Both ways: what is written,
/// and what is read (a hand-edited text that holds a password never brings it in).
fn carried_object(
    mut o: Map<String, Value>,
    known: &std::collections::HashSet<String>,
) -> Map<String, Value> {
    o.retain(|k, _| carried(k, known.contains(k)));
    if let Some(Value::Array(rules)) = o.get_mut("site_rules") {
        for rule in rules.iter_mut().filter_map(Value::as_object_mut) {
            rule.remove("proxy_pass");
            if let Some(Value::Array(headers)) = rule.get_mut("headers") {
                headers.retain(|h| !h.get(0).and_then(Value::as_str).is_some_and(secret_header));
            }
            if let Some(proxy) = rule.get_mut("proxy") {
                scrub_logins(proxy, true);
            }
        }
    }
    for key in PROXY_ADDRESSES {
        if let Some(v) = o.get_mut(*key) {
            scrub_logins(v, true);
        }
    }
    for key in ADDRESSES {
        match o.get_mut(*key) {
            Some(Value::Array(list)) => {
                list.retain(|v| !v.as_str().is_some_and(private_address));
            }
            Some(Value::String(text)) if private_address(text) => {
                o.remove(*key);
            }
            _ => {}
        }
    }
    let mut v = Value::Object(o);
    scrub_logins(&mut v, false);
    match v {
        Value::Object(o) => o,
        _ => Map::new(),
    }
}

/// `s` with every secret emptied: what is serialized for an export is never sealed or
/// referenced anywhere (the keys are dropped as well, [`carried_object`]).
fn without_secrets(s: &Settings) -> Settings {
    let mut s = s.clone();
    s.proxy_pass.clear();
    s.archive_passwords.clear();
    s.aria2_token.clear();
    s.site_logins.clear();
    s.debrid_accounts.clear();
    for rule in &mut s.site_rules {
        rule.proxy_pass.clear();
    }
    s
}

/// The settings as an export carries them (the object under `"settings"`).
fn exported_object(s: &Settings) -> Map<String, Value> {
    let known = known_keys();
    let object = serde_json::to_value(without_secrets(s))
        .ok()
        .and_then(|v| match v {
            Value::Object(o) => Some(o),
            _ => None,
        })
        .unwrap_or_default();
    carried_object(object, &known)
}

/// The settings as the text Export writes and Copy as text copies.
pub fn export(s: &Settings) -> String {
    let mut top = Map::new();
    top.insert(TAG.into(), Value::from(FORMAT));
    top.insert("mdm_version".into(), Value::from(env!("CARGO_PKG_VERSION")));
    // Its "No proxy/socks" is direct (#2730): read as it is, never switched (`read`).
    top.insert("proxy_2730".into(), Value::Bool(true));
    top.insert("settings".into(), Value::Object(exported_object(s)));
    let mut text = serde_json::to_string_pretty(&Value::Object(top)).unwrap_or_default();
    text.push('\n');
    text
}

/// A text that was read as MDM's settings ([`read`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Incoming {
    /// Its format's number.
    pub format: u64,
    /// The MDM that wrote it, as it says.
    pub version: Option<String>,
    /// Its settings, by key (those left out already gone).
    pub values: Map<String, Value>,
}

impl Incoming {
    /// Whether a newer MDM wrote it: a newer format, or a newer version.
    pub fn newer(&self) -> bool {
        self.format > FORMAT
            || self
                .version
                .as_deref()
                .is_some_and(|v| newer_version(v, env!("CARGO_PKG_VERSION")))
    }
}

/// Whether version `a` (`0.6.1`, `0.7.0-beta.2`) is newer than `b`, by its numbers.
pub(crate) fn newer_version(a: &str, b: &str) -> bool {
    let numbers = |v: &str| -> Vec<u64> {
        v.trim()
            .trim_start_matches('v')
            .split(['-', '+'])
            .next()
            .unwrap_or_default()
            .split('.')
            .map(|n| n.parse().unwrap_or(0))
            .collect()
    };
    numbers(a) > numbers(b)
}

/// Why a text isn't read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Nothing in it.
    Empty,
    /// Something else than MDM's settings.
    NotSettings,
    /// More than a settings file could be ([`MAX_BYTES`]).
    TooLarge,
}

impl Refused {
    /// What to tell the person.
    pub fn text(self) -> &'static str {
        match self {
            // i18n: Options → Export / Import settings: Paste text or Import from a file found nothing to read
            Refused::Empty => crate::i18n::t("There is nothing to import: the text is empty."),
            // i18n: Options → Export / Import settings: what was pasted or picked is something else than settings copied or exported from Mister Download Manager
            Refused::NotSettings => crate::i18n::t(
                "This isn't Mister Download Manager settings. Copy them with Copy as text, or save them with Export to a file, in the other MDM.",
            ),
            // i18n: Options → Export / Import settings: the file picked or the text pasted is far larger than settings are (over 1 MB)
            Refused::TooLarge => {
                crate::i18n::t("This is too large to be Mister Download Manager settings.")
            }
        }
    }
}

/// `text` read as MDM's settings: the whole text, or the one object in it (pasted from a chat or
/// a mail with words around it, or in a code block).
pub fn read(text: &str) -> Result<Incoming, Refused> {
    if text.len() as u64 > MAX_BYTES {
        return Err(Refused::TooLarge);
    }
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Err(Refused::Empty);
    }
    let value: Value = serde_json::from_str(text)
        .or_else(|_| {
            let (from, to) = (text.find('{'), text.rfind('}'));
            match (from, to) {
                (Some(a), Some(b)) if a < b => serde_json::from_str(&text[a..=b]),
                _ => serde_json::from_str(""),
            }
        })
        .map_err(|_| Refused::NotSettings)?;
    let top = value.as_object().ok_or(Refused::NotSettings)?;
    let format = top
        .get(TAG)
        .and_then(Value::as_u64)
        .filter(|f| *f >= 1)
        .ok_or(Refused::NotSettings)?;
    let settings = top
        .get("settings")
        .and_then(Value::as_object)
        .ok_or(Refused::NotSettings)?;
    let known = known_keys();
    let mut values = carried_object(settings.clone(), &known);
    if top.get("proxy_2730") != Some(&Value::Bool(true)) {
        proxy_from_before_2730(&mut values);
    }
    Ok(Incoming {
        format,
        version: top
            .get("mdm_version")
            .and_then(Value::as_str)
            .map(str::to_owned),
        values,
    })
}

/// Settings a text from before #2730 holds (0.6.0's and older, a list backup's too: no
/// `proxy_2730` at its top): their "No proxy/socks" with the browser's box ticked went through
/// the system's proxy, so it comes in as "Use system settings", as such a list file is read
/// ([`Settings::proxy_from_before_2730`]). Not by the version they name: this one says 0.6.0
/// until its release.
fn proxy_from_before_2730(values: &mut Map<String, Value>) {
    let none = values.get("proxy_mode").and_then(Value::as_u64) == Some(0);
    // Ticked by default then.
    let ticked = values
        .get("proxy_from_browser")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    if none && ticked {
        values.insert("proxy_mode".into(), Value::from(1));
    }
}

/// What a change in the review says besides its values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    None,
    /// Folders or files it names that this computer doesn't have (they may be made later: a
    /// download's folder is), and those on another computer (`\\server\share`), never looked
    /// at before Apply: looking would reach that computer. Applied all the same.
    Paths {
        missing: Vec<String>,
        network: Vec<String>,
    },
    /// A key this version doesn't know (a newer MDM's): kept for when MDM is updated.
    Kept,
    /// A value this version can't read: left as it is, not applied.
    NotRead,
}

/// One setting the import changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// Its key, as the file names it.
    pub key: String,
    /// What it decides when that matters most ([`RISKY`]): shown first, under Options' name.
    pub risk: Option<Risk>,
    /// Its value now and the new one, as text ([`shown`]).
    pub now: String,
    pub new: String,
    pub note: Note,
    /// Whether Apply makes it (#2600): ticked unless it runs a program ([`Risk::Runs`]); a list
    /// with [`Change::items`] is ticked by them instead.
    pub on: bool,
    /// A list's entries the import adds, changes or takes off (site rules, categories, own
    /// trackers), each ticked on its own; empty for a setting taken whole.
    pub items: Vec<Item>,
    /// How the list is made of the entries ticked ([`Plan::made`]).
    plan: Option<Plan>,
}

/// What an import does to one entry of a list setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Added,
    Changed,
    Removed,
}

/// One entry of a list setting an import adds, changes or takes off (#2600): the others stay
/// as they are whichever of these are ticked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub entry: Entry,
    /// What it is (a rule's site, a category's name, a tracker's address).
    pub name: String,
    /// Its value now and the new one, in words; empty when it isn't in that list.
    pub now: String,
    pub new: String,
    pub on: bool,
}

impl Item {
    /// Its value now as the review shows it, or that the list hasn't it.
    pub fn now_text(&self) -> String {
        Item::text(self.entry != Entry::Added, &self.now)
    }

    /// Its new value as the review shows it, or that the list won't have it.
    pub fn new_text(&self) -> String {
        Item::text(self.entry != Entry::Removed, &self.new)
    }

    fn text(there: bool, words: &str) -> String {
        match (there, words.is_empty()) {
            // i18n: Import settings: an entry of a list setting (a site rule, a tracker, a category) that the list doesn't have (before the import, or after it)
            (false, _) => crate::i18n::t("Not in the list").to_owned(),
            // i18n: Import settings: an entry of a list setting (a tracker's address) that the list has, shown by its name alone
            (true, true) => crate::i18n::t("In the list").to_owned(),
            (true, false) => words.to_owned(),
        }
    }
}

/// Whether something is ticked: all of it, some of it (a group, a list), none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    On,
    Part,
    Off,
}

impl Tick {
    /// All of `ticks` together: none counts as Off.
    fn of(ticks: impl IntoIterator<Item = Tick>) -> Tick {
        let (mut on, mut off) = (false, false);
        for t in ticks {
            match t {
                Tick::On => on = true,
                Tick::Off => off = true,
                Tick::Part => return Tick::Part,
            }
        }
        match (on, off) {
            (true, false) => Tick::On,
            (true, true) => Tick::Part,
            _ => Tick::Off,
        }
    }
}

/// A list setting's entries, now and as the import has them (with this computer's secrets, as
/// the settings hold them), and which of them are the same entry.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Plan {
    now: Vec<Value>,
    new: Vec<Value>,
    /// In the new list's order, then the entries it takes off: (its place now, its place in
    /// the new list, its item when it differs).
    slots: Vec<(Option<usize>, Option<usize>, Option<usize>)>,
}

impl Plan {
    /// The list with only the ticked `items` done: an entry not ticked stays as it is now (or
    /// isn't added), one that a text can't carry (a tracker's address with a key in it) stays,
    /// each where it was; every entry ticked gives the new list as the import has it.
    fn made(&self, items: &[Item]) -> Vec<Value> {
        let ticked = |i: Option<usize>| i.is_some_and(|i| items.get(i).is_some_and(|it| it.on));
        // (entry, its place now): the places anchor the entries kept below.
        let mut out: Vec<(Value, Option<usize>)> = Vec::new();
        let mut placed = vec![false; self.now.len()];
        for &(now, new, item) in &self.slots {
            let Some(new) = new else { continue };
            match (now, item) {
                // The same entry: as it is here.
                (Some(n), None) => out.push((self.now[n].clone(), Some(n))),
                (Some(n), Some(_)) => {
                    let v = if ticked(item) {
                        &self.new[new]
                    } else {
                        &self.now[n]
                    };
                    out.push((v.clone(), Some(n)));
                }
                (None, _) => {
                    if ticked(item) {
                        out.push((self.new[new].clone(), None));
                    }
                }
            }
            if let Some(n) = now {
                placed[n] = true;
            }
        }
        let taken_off: Vec<usize> = self
            .slots
            .iter()
            .filter(|(_, new, item)| new.is_none() && ticked(*item))
            .filter_map(|(now, _, _)| *now)
            .collect();
        for (n, was) in self.now.iter().enumerate() {
            if placed[n] || taken_off.contains(&n) {
                continue;
            }
            // After the last entry that came before it here.
            let at = out
                .iter()
                .rposition(|(_, was)| was.is_some_and(|w| w < n))
                .map_or(0, |p| p + 1);
            out.insert(at, (was.clone(), Some(n)));
        }
        out.into_iter().map(|(v, _)| v).collect()
    }
}

/// Lists whose entries are known by their place, not by what they hold (the four sounds).
const BY_PLACE: &[&str] = &["sounds"];

/// What makes an entry of list `key` the same entry in two lists: its place ([`BY_PLACE`]), a
/// record's id, site or name, a pair's first value, or the entry itself.
fn entry_id(key: &str, at: usize, v: &Value) -> String {
    if BY_PLACE.contains(&key) {
        return at.to_string();
    }
    match v {
        Value::Array(a) => a.first().map(Value::to_string).unwrap_or_default(),
        Value::Object(o) => ["id", "site", "category", "name"]
            .iter()
            .find_map(|f| o.get(*f).filter(|v| !v.is_null()))
            .map_or_else(|| v.to_string(), |v| format!("{v}")),
        other => other.to_string(),
    }
}

/// Each entry's id, the second and later of the same id told apart by their number.
fn entry_ids(key: &str, list: &[Option<Value>]) -> Vec<Option<String>> {
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    list.iter()
        .enumerate()
        .map(|(at, v)| {
            let v = v.as_ref()?;
            let id = entry_id(key, at, v);
            let n = seen.entry(id.clone()).or_default();
            *n += 1;
            Some(format!("{id}#{n}"))
        })
        .collect()
}

/// A list setting's entries as the review shows them: what the import adds, changes or takes
/// off, and how to make the list of those ticked. None when it doesn't differ entry by entry
/// (the same entries in another order): then the list is taken whole.
fn list_plan(
    key: &str,
    now: &[Value],
    new: &[Value],
    known: &std::collections::HashSet<String>,
    on: bool,
) -> Option<(Plan, Vec<Item>)> {
    // Compared as a text carries them (no secret, no address with a key in it): an entry that
    // can't be carried isn't one the import could change.
    let carried = |v: &Value| {
        let mut one = Map::new();
        one.insert(key.to_owned(), Value::Array(vec![v.clone()]));
        carried_object(one, known)
            .remove(key)
            .and_then(|l| l.as_array().and_then(|a| a.first().cloned()))
    };
    let now_c: Vec<Option<Value>> = now.iter().map(carried).collect();
    let new_c: Vec<Option<Value>> = new.iter().map(carried).collect();
    let now_ids = entry_ids(key, &now_c);
    let new_ids = entry_ids(key, &new_c);
    let words = |at: usize, v: &Value| crate::settingsnames::entry(key, at, v);
    let mut slots = Vec::new();
    let mut items = Vec::new();
    let mut matched = vec![false; now.len()];
    for (j, id) in new_ids.iter().enumerate() {
        let Some(id) = id else { continue };
        let found = now_ids.iter().position(|n| n.as_ref() == Some(id));
        let new_v = new_c[j].as_ref().unwrap_or(&Value::Null);
        match found {
            Some(i) => {
                matched[i] = true;
                let now_v = now_c[i].as_ref().unwrap_or(&Value::Null);
                if now_v == new_v {
                    slots.push((Some(i), Some(j), None));
                } else {
                    let (name, was) = words(i, now_v);
                    let (new_name, will) = words(j, new_v);
                    slots.push((Some(i), Some(j), Some(items.len())));
                    items.push(Item {
                        entry: Entry::Changed,
                        name: if new_name.is_empty() { name } else { new_name },
                        now: was,
                        new: will,
                        on,
                    });
                }
            }
            None => {
                let (name, will) = words(j, new_v);
                slots.push((None, Some(j), Some(items.len())));
                items.push(Item {
                    entry: Entry::Added,
                    name,
                    now: String::new(),
                    new: will,
                    on,
                });
            }
        }
    }
    for (i, v) in now_c.iter().enumerate() {
        let Some(v) = v.as_ref().filter(|_| !matched[i]) else {
            continue;
        };
        let (name, was) = words(i, v);
        slots.push((Some(i), None, Some(items.len())));
        items.push(Item {
            entry: Entry::Removed,
            name,
            now: was,
            new: String::new(),
            on,
        });
    }
    (!items.is_empty()).then(|| {
        (
            Plan {
                now: now.to_vec(),
                new: new.to_vec(),
                slots,
            },
            items,
        )
    })
}

/// What a setting decides that an import should not change unseen: shown first in the review,
/// each with what it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Risk {
    /// It runs a program, or has one read its own configuration.
    Runs,
    /// Where downloads are saved.
    Folders,
    /// Where MDM's connections go: a proxy, a DNS server, a site's rule, a list fetched.
    Connections,
    /// Which browser's cookies yt-dlp signs in with.
    Cookies,
    /// Other programs or devices that may reach MDM.
    Listens,
    /// Sites that may send links to MDM.
    Sites,
    /// Whether MDM asks before a download starts.
    Asks,
}

impl Risk {
    /// The review's note for it.
    pub fn text(self) -> &'static str {
        match self {
            // i18n: Import settings: what a changed setting does (the 7-Zip program, yt-dlp's own config file)
            Risk::Runs => crate::i18n::t("Runs a program"),
            // i18n: Import settings: what a changed setting does (the categories' folders)
            Risk::Folders => crate::i18n::t("Where downloads are saved"),
            // i18n: Import settings: what a changed setting does (the proxy, DNS, site rules)
            Risk::Connections => crate::i18n::t("Where MDM's connections go"),
            // i18n: Import settings: what a changed setting does (the browser whose cookies yt-dlp reads)
            Risk::Cookies => crate::i18n::t("Which browser's sign-ins yt-dlp uses"),
            // i18n: Import settings: what a changed setting does (remote control, aria2 RPC, incoming torrent connections)
            Risk::Listens => crate::i18n::t("Lets other programs or devices reach MDM"),
            // i18n: Import settings: what a changed setting does (Click'n'Load and the sites allowed to use it)
            Risk::Sites => crate::i18n::t("Which sites may send links to MDM"),
            // i18n: Import settings: what a changed setting does (the start download dialog)
            Risk::Asks => crate::i18n::t("Whether MDM asks before a download starts"),
        }
    }
}

/// The settings that decide what runs, where files go and whom MDM connects to or trusts, in
/// the order the review shows them (their names: settingsnames.rs).
const RISKY: &[(&str, Risk)] = &[
    ("seven_zip_path", Risk::Runs),
    ("ytdlp_config", Risk::Runs),
    ("category_dirs", Risk::Folders),
    ("custom_categories", Risk::Folders),
    ("one_folder", Risk::Folders),
    ("proxy_mode", Risk::Connections),
    ("proxy_from_browser", Risk::Connections),
    ("proxy_kind", Risk::Connections),
    ("proxy_host", Risk::Connections),
    ("proxy_port", Risk::Connections),
    ("proxy_user", Risk::Connections),
    ("proxy_script", Risk::Connections),
    ("proxy_remote_dns", Risk::Connections),
    ("torrent_proxy", Risk::Connections),
    ("dns_mode", Risk::Connections),
    ("dns_provider", Risk::Connections),
    ("dns_servers", Risk::Connections),
    ("dns_doh_url", Risk::Connections),
    ("dns_tls_name", Risk::Connections),
    ("dns_nextdns_id", Risk::Connections),
    ("site_rules", Risk::Connections),
    ("net_adapter", Risk::Connections),
    ("torrent_blocklist", Risk::Connections),
    ("torrent_watch_dir", Risk::Folders),
    ("torrent_watch_quiet", Risk::Asks),
    ("torrent_public_trackers_url", Risk::Connections),
    ("video_cookies", Risk::Cookies),
    ("video_cookies_profile", Risk::Cookies),
    ("video_cookies_file", Risk::Cookies),
    ("remote_on", Risk::Listens),
    ("remote_port", Risk::Listens),
    ("remote_listen", Risk::Listens),
    ("aria2_on", Risk::Listens),
    ("aria2_port", Risk::Listens),
    ("aria2_network", Risk::Listens),
    ("automation_api", Risk::Listens),
    ("torrent_incoming", Risk::Listens),
    ("torrent_upnp", Risk::Listens),
    ("cnl_on", Risk::Sites),
    ("cnl_sites", Risk::Sites),
    ("show_start_dialog", Risk::Asks),
];

/// What a setting decides, when it is one of [`RISKY`].
fn risk(key: &str) -> Option<Risk> {
    RISKY.iter().find(|(k, _)| *k == key).map(|(_, r)| *r)
}

impl Change {
    /// Its name in the review: Options' own, or a plain one (settingsnames.rs); a newer MDM's
    /// setting by its key.
    pub fn label(&self) -> String {
        crate::settingsnames::name(&self.key).unwrap_or_else(|| crate::i18n::ltr(&self.key))
    }

    /// The review's note: what it decides, then what to know about its value (a path, which
    /// may be long, last).
    pub fn note(&self) -> String {
        let risk = self.risk.map(Risk::text).unwrap_or_default();
        let note = note_text(&self.note);
        match (risk.is_empty(), note.is_empty()) {
            (_, true) => risk.to_owned(),
            (true, false) => note,
            (false, false) => format!("{risk} · {note}"),
        }
    }

    /// Whether its note warns (a path that isn't here or wasn't looked at, a value not read).
    pub fn warns(&self) -> bool {
        matches!(self.note, Note::Paths { .. } | Note::NotRead)
    }

    /// Whether Apply could make it: not a value this version can't read.
    pub fn applies(&self) -> bool {
        self.note != Note::NotRead
    }

    /// Whether it is ticked: a list by its entries.
    pub fn tick(&self) -> Tick {
        if !self.applies() {
            Tick::Off
        } else if self.items.is_empty() {
            if self.on { Tick::On } else { Tick::Off }
        } else {
            Tick::of(
                self.items
                    .iter()
                    .map(|i| if i.on { Tick::On } else { Tick::Off }),
            )
        }
    }

    /// Ticks or unticks it, a list's every entry with it.
    pub fn set(&mut self, on: bool) {
        if !self.applies() {
            return;
        }
        self.on = on;
        for i in &mut self.items {
            i.on = on;
        }
    }

    fn new(key: &str, now: &Value, new: &Value, note: Note) -> Change {
        let risk = risk(key);
        Change {
            key: key.to_owned(),
            risk,
            now: shown(key, now),
            new: shown(key, new),
            // A setting that runs a program comes in only when its person ticks it: a file
            // from someone else shouldn't point MDM at a program unseen.
            on: note != Note::NotRead && risk != Some(Risk::Runs),
            note,
            items: Vec::new(),
            plan: None,
        }
    }
}

/// What an import would change ([`review`]).
#[derive(Clone, Debug)]
pub struct Review {
    pub changes: Vec<Change>,
    /// Written by a newer MDM.
    pub newer: bool,
    /// The settings with every change applied (the changes that couldn't be read left out).
    pub settings: Settings,
    /// The settings it was worked out from: what changed since stays
    /// ([`Settings::merge_changes`]).
    pub base: Settings,
}

impl Review {
    /// How many of the changes come first, under their own heading ([`RISKY`]).
    pub fn risky(&self) -> usize {
        self.changes.iter().filter(|c| c.risk.is_some()).count()
    }

    /// How many changes Apply could make (all of them ticked).
    pub fn applied(&self) -> usize {
        self.changes.iter().filter(|c| c.applies()).count()
    }

    /// How many changes Apply makes, as they are ticked (a list with some of its entries
    /// ticked counts).
    pub fn ticked(&self) -> usize {
        self.changes
            .iter()
            .filter(|c| c.tick() != Tick::Off)
            .count()
    }

    /// The review's two groups, by their changes' places: those to check first, the others.
    pub fn groups(&self) -> [std::ops::Range<usize>; 2] {
        let risky = self.risky();
        [0..risky, risky..self.changes.len()]
    }

    /// Whether the changes in `group` are ticked (those that can't be applied aside).
    pub fn tick(&self, group: std::ops::Range<usize>) -> Tick {
        Tick::of(
            self.changes[group]
                .iter()
                .filter(|c| c.applies())
                .map(Change::tick),
        )
    }

    /// Ticks or unticks every change in `group` (Select all, Select none: every change).
    pub fn set(&mut self, group: std::ops::Range<usize>, on: bool) {
        for c in &mut self.changes[group] {
            c.set(on);
        }
    }

    /// The settings Apply makes: these settings as they were ([`Review::base`]) with only the
    /// ticked changes made, a list's ticked entries only. Applied with
    /// [`Settings::merge_changes`] against `base`, so a setting not ticked is never touched.
    pub fn picked(&self) -> Settings {
        crate::secrets::prepared(|| {
            let object = |s: &Settings| {
                serde_json::to_value(s)
                    .ok()
                    .and_then(|v| match v {
                        Value::Object(o) => Some(o),
                        _ => None,
                    })
                    .unwrap_or_default()
            };
            let mut out = object(&self.base);
            let made = object(&self.settings);
            for c in self.changes.iter().filter(|c| c.applies()) {
                match &c.plan {
                    Some(plan) if !c.items.is_empty() => {
                        if c.tick() != Tick::Off {
                            out.insert(c.key.clone(), Value::Array(plan.made(&c.items)));
                        }
                    }
                    _ if c.on => match made.get(&c.key) {
                        Some(v) => {
                            out.insert(c.key.clone(), v.clone());
                        }
                        None => {
                            out.remove(&c.key);
                        }
                    },
                    _ => {}
                }
            }
            // Each value was read alone before (`review`); should they not read together,
            // nothing is applied rather than some of it.
            match serde_json::from_value::<Settings>(Value::Object(out)) {
                Ok(mut s) => {
                    s.list_known_browsers();
                    s
                }
                Err(e) => {
                    tracing::warn!("settings import: the changes ticked don't read together ({e})");
                    self.base.clone()
                }
            }
        })
    }
}

/// What the review asks of this computer: whether a path is there, a theme is.
pub struct Here {
    pub exists: fn(&Path) -> bool,
    pub theme: fn(&str) -> bool,
}

impl Here {
    /// This computer, as it is (asked off the window's thread: a network folder may not answer
    /// at once).
    pub fn this_computer() -> Here {
        Here {
            exists: |p| p.exists(),
            theme: |id| {
                id.is_empty()
                    || id == "classic"
                    || id == "native"
                    || crate::themefile::list().iter().any(|e| e.id == id)
            },
        }
    }
}

/// Whether a path is on another computer (`\\server\share`, `//server/share`,
/// `\\?\UNC\server\share`): looking at it would reach that computer, so it isn't looked at.
pub fn network_path(p: &str) -> bool {
    let mut c = p.trim_start().chars();
    matches!((c.next(), c.next()), (Some('\\' | '/'), Some('\\' | '/')))
}

/// The paths a setting's value names that `here` doesn't have, and those on another computer
/// (never looked at: [`network_path`]).
fn missing(key: &str, v: &Value, here: &Here) -> (Vec<String>, Vec<String>) {
    let (mut gone, mut network) = (Vec::new(), Vec::new());
    let mut path = |s: &str| {
        if s.trim().is_empty() {
        } else if network_path(s) {
            network.push(s.to_owned());
        } else if !(here.exists)(Path::new(s)) {
            gone.push(s.to_owned());
        }
    };
    match key {
        "interface_font" | "seven_zip_path" | "video_cookies_file" => {
            v.as_str().into_iter().for_each(&mut path)
        }
        // Its profile may be a name rather than a folder: only a full path is looked for.
        "video_cookies_profile" => v
            .as_str()
            .filter(|s| network_path(s) || Path::new(s).is_absolute())
            .into_iter()
            .for_each(&mut path),
        // [category, folder] pairs; [on, sound file].
        "category_dirs" | "sounds" => {
            for pair in v.as_array().into_iter().flatten() {
                pair.get(1)
                    .and_then(Value::as_str)
                    .into_iter()
                    .for_each(&mut path);
            }
        }
        "custom_categories" => {
            for c in v.as_array().into_iter().flatten() {
                c.get("folder")
                    .and_then(Value::as_str)
                    .into_iter()
                    .for_each(&mut path);
            }
        }
        "theme" => {
            if let Some(id) = v.as_str().filter(|id| !(here.theme)(id)) {
                gone.push(id.to_owned());
            }
        }
        _ => {}
    }
    (gone, network)
}

/// What importing `incoming` into `current` would change, and the settings it would make.
/// Keys `incoming` doesn't have stay as they are (an older MDM's text has fewer).
pub fn review(current: &Settings, incoming: &Incoming, here: &Here) -> Review {
    let known = known_keys();
    // In memory only, with the secrets as they are (prepared: neither sealed nor looked up),
    // so the settings made keep this computer's passwords. What is shown and compared is the
    // carried form, which has none.
    crate::secrets::prepared(|| {
        let full = serde_json::to_value(current)
            .ok()
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        let shown_now = carried_object(full.clone(), &known);
        let mut made = full.clone();
        let mut changes = Vec::new();
        for (key, new) in &incoming.values {
            let now = shown_now.get(key);
            if now == Some(new) {
                continue;
            }
            if !known.contains(key) {
                made.insert(key.clone(), new.clone());
                changes.push(Change::new(
                    key,
                    now.unwrap_or(&Value::Null),
                    new,
                    Note::Kept,
                ));
                continue;
            }
            // One key at a time: a value of the wrong kind (a newer MDM changed what it holds)
            // is left out alone, not the whole import.
            let mut trial = made.clone();
            trial.insert(key.clone(), new.clone());
            if key == "site_rules" {
                keep_rule_secrets(&mut trial, &full);
            }
            match serde_json::from_value::<Settings>(Value::Object(trial.clone())) {
                Ok(s) => {
                    // As this version reads it (a value it takes in another form compares in
                    // that form).
                    let full_back = serde_json::to_value(&s)
                        .ok()
                        .and_then(|v| v.as_object().cloned())
                        .unwrap_or_default();
                    let read_back = carried_object(full_back.clone(), &known)
                        .get(key)
                        .cloned()
                        .unwrap_or(Value::Null);
                    if now == Some(&read_back) || (now.is_none() && read_back.is_null()) {
                        continue;
                    }
                    made = trial;
                    let (missing, network) = missing(key, &read_back, here);
                    let note = if missing.is_empty() && network.is_empty() {
                        Note::None
                    } else {
                        Note::Paths { missing, network }
                    };
                    let mut change =
                        Change::new(key, now.unwrap_or(&Value::Null), &read_back, note);
                    // A list: each entry the import adds, changes or takes off on its own.
                    if let (Some(Value::Array(was)), Some(Value::Array(will))) =
                        (full.get(key), full_back.get(key))
                        && let Some((plan, items)) = list_plan(key, was, will, &known, change.on)
                    {
                        change.plan = Some(plan);
                        change.items = items;
                    }
                    changes.push(change);
                }
                Err(e) => {
                    tracing::info!("settings import: {key} not read ({e})");
                    changes.push(Change::new(
                        key,
                        now.unwrap_or(&Value::Null),
                        new,
                        Note::NotRead,
                    ));
                }
            }
        }
        // What decides what runs, where files go and whom MDM trusts first, in RISKY's order;
        // the rest as the file has them.
        changes.sort_by_key(|c| {
            RISKY
                .iter()
                .position(|(k, _)| *k == c.key)
                .unwrap_or(RISKY.len())
        });
        let mut settings: Settings =
            serde_json::from_value(Value::Object(made)).unwrap_or_else(|_| current.clone());
        // As a list read at start is (store::load_from).
        settings.list_known_browsers();
        Review {
            changes,
            newer: incoming.newer(),
            settings,
            base: current.clone(),
        }
    })
}

/// The site rules in `made` keep what this computer has for the same rule (site, proxy and
/// user) that a text never carries: its proxy password, its sign-in headers.
fn keep_rule_secrets(made: &mut Map<String, Value>, full: &Map<String, Value>) {
    let ours: Vec<&Map<String, Value>> = full
        .get("site_rules")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .collect();
    let same = |a: &Map<String, Value>, b: &Map<String, Value>| {
        ["site", "proxy", "proxy_user"]
            .iter()
            .all(|k| a.get(*k) == b.get(*k))
    };
    if let Some(Value::Array(rules)) = made.get_mut("site_rules") {
        for rule in rules.iter_mut().filter_map(Value::as_object_mut) {
            let Some(mine) = ours.iter().find(|o| same(o, rule)) else {
                continue;
            };
            if let Some(pass) = mine.get("proxy_pass") {
                rule.insert("proxy_pass".into(), pass.clone());
            }
            let name = |h: &Value| {
                h.get(0)
                    .and_then(Value::as_str)
                    .map(str::to_ascii_lowercase)
            };
            let kept: Vec<Value> = mine
                .get("headers")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|h| name(h).is_some_and(|n| secret_header(&n)))
                .cloned()
                .collect();
            if kept.is_empty() {
                continue;
            }
            let headers = rule
                .entry("headers")
                .or_insert_with(|| Value::Array(Vec::new()));
            if let Value::Array(headers) = headers {
                for h in kept {
                    if !headers.iter().any(|x| name(x) == name(&h)) {
                        headers.push(h);
                    }
                }
            }
        }
    }
}

/// The longest value text shown in the review (the whole on hover).
const SHOWN_MAX: usize = 200;

/// A setting's value as the review shows it, in words (settingsnames.rs): On / Off, a choice
/// by its name, a size in its unit, a list's entries.
pub fn shown(key: &str, v: &Value) -> String {
    let text = crate::settingsnames::value(key, v);
    if text.chars().count() > SHOWN_MAX {
        let mut cut: String = text.chars().take(SHOWN_MAX).collect();
        cut.push('…');
        cut
    } else {
        text
    }
}

/// The note column's text for a change.
pub fn note_text(note: &Note) -> String {
    match note {
        Note::None => String::new(),
        Note::Paths { missing, network } => {
            let mut parts = Vec::new();
            if let Some(path) = missing.first() {
                parts.push(crate::i18n::fmt(
                    // i18n: Import settings: the new value names a folder or file that this computer doesn't have; {path} is the first one. Applied all the same
                    crate::i18n::t("Not found on this computer: {path}"),
                    &[("path", &crate::i18n::ltr(path))],
                ));
            }
            if let Some(path) = network.first() {
                parts.push(crate::i18n::fmt(
                    // i18n: Import settings: the new value names a folder on another computer (\\server\share); it isn't looked at before Apply, as looking would reach that computer. {path} is the first one
                    crate::i18n::t("Network path, not checked: {path}"),
                    &[("path", &crate::i18n::ltr(path))],
                ));
            }
            parts.join(" · ")
        }
        // i18n: Import settings: a setting from a newer version of MDM that this version doesn't know; it is kept, and used once MDM is updated
        Note::Kept => crate::i18n::t("From a newer version: kept for later").to_owned(),
        // i18n: Import settings: a setting whose new value this version can't read; the setting stays as it is
        Note::NotRead => crate::i18n::t("Can't be read here: left as it is").to_owned(),
    }
}

/// The settings file at `path`, as text: no more than a settings file could be and one byte,
/// so a larger file is said to be too large ([`read`]) rather than not settings.
pub fn read_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
/// `path`, or when `taken` says it is, the first `name (2).json`, `name (3).json`... that isn't
/// (where a picker that doesn't ask would write over an earlier export).
pub fn free_name(path: &Path, taken: impl Fn(&Path) -> bool) -> std::path::PathBuf {
    if !taken(path) {
        return path.to_owned();
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (2..10_000)
        .map(|n| path.with_file_name(format!("{stem} ({n}){ext}")))
        .find(|p| !taken(p))
        .unwrap_or_else(|| path.to_owned())
}

/// An import being read: the text taken apart and reviewed beside the window's thread.
pub type Pending = std::sync::mpsc::Receiver<Result<Review, String>>;

/// Review `text` (or the file at `path`, read first) against `current`, beside the window's
/// thread; the window is woken when it is done.
pub fn start_review(
    ctx: &egui::Context,
    current: &Settings,
    text: Option<String>,
    path: Option<std::path::PathBuf>,
) -> Pending {
    let (tx, rx) = std::sync::mpsc::channel();
    let current = current.clone();
    let ctx = ctx.clone();
    crate::launch::spawn("settings import", move || {
        let text = match (text, path) {
            (Some(t), _) => Ok(t),
            (None, Some(p)) => read_file(&p).map_err(|e| {
                crate::i18n::fmt(
                    // i18n: Options → Export / Import settings: Import from a file couldn't open or read the file picked; {error} is the system's reason
                    crate::i18n::t("The file could not be read: {error}"),
                    &[("error", &e.to_string())],
                )
            }),
            (None, None) => Ok(String::new()),
        };
        let out = text.and_then(|t| {
            read(&t)
                .map(|incoming| review(&current, &incoming, &Here::this_computer()))
                .map_err(|r| r.text().to_owned())
        });
        let _ = tx.send(out);
        ctx.request_repaint();
    });
    rx
}

/// What Export / Import's window (and the phone's page) are doing: a file being picked, the
/// clipboard being read, an import being reviewed, and the last thing said.
#[derive(Default)]
pub struct Transfer {
    /// Paste text: the clipboard's read asked for.
    pub pasting: Option<crate::clipboard::Ask>,
    /// An import being read.
    pub pending: Option<Pending>,
    /// What the last action did (saved, copied) or why it couldn't.
    pub said: String,
    /// Whether `said` is a failure (shown as one).
    pub failed: bool,
}

/// The file pickers' keys (`winui::start_pick`).
pub const PICK_EXPORT: &str = "settings-export";
pub const PICK_IMPORT: &str = "settings-import";

impl Transfer {
    /// Export to a file...: the save dialog, the file's name proposed.
    pub fn pick_export(ctx: &egui::Context) {
        let title = crate::i18n::t("Export settings").to_owned();
        crate::winui::start_pick(ctx, PICK_EXPORT, move || {
            crate::winui::file_dialog(&title)
                .add_filter("JSON", &["json"])
                .set_file_name(FILE_NAME)
                .save_file()
        });
    }

    /// Import from a file...: the open dialog.
    pub fn pick_import(ctx: &egui::Context) {
        let title = crate::i18n::t("Import settings").to_owned();
        crate::winui::start_pick(ctx, PICK_IMPORT, move || {
            crate::winui::file_dialog(&title)
                .add_filter("JSON", &["json", "txt"])
                .add_filter(crate::i18n::t("All files"), &["*"])
                .pick_file()
        });
    }

    /// Copy as text.
    pub fn copy(&mut self, ctx: &egui::Context, s: &Settings) {
        crate::copy_text(ctx, export(s));
        // i18n: Options → Export / Import settings: Copy as text put them on the clipboard
        self.say(
            crate::i18n::t("Copied. Paste them in the other MDM with Paste text."),
            false,
        );
    }

    /// Paste text: the clipboard asked for its text (read beside the window's thread).
    pub fn paste(&mut self) {
        self.pasting = Some(crate::clipboard::ask());
        self.said.clear();
    }

    fn say(&mut self, text: &str, failed: bool) {
        self.said = text.to_owned();
        self.failed = failed;
    }

    /// Export to a file..., the file chosen: the settings written to it, and said so.
    pub fn export_to(&mut self, path: &Path, s: &Settings) {
        match std::fs::write(path, export(s)) {
            Ok(()) => self.say(
                &crate::i18n::fmt(
                    // i18n: Options → Export / Import settings: Export to a file saved them; {file} is the file's name
                    crate::i18n::t("Saved to {file}."),
                    &[(
                        "file",
                        &crate::i18n::ltr(
                            &path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                        ),
                    )],
                ),
                false,
            ),
            Err(e) => self.say(
                &crate::i18n::fmt(
                    // i18n: Options → Export / Import settings: Export to a file failed; {error} is the system's reason
                    crate::i18n::t("The settings could not be saved: {error}"),
                    &[("error", &e.to_string())],
                ),
                true,
            ),
        }
    }

    /// What came in this frame: a file picked to save or to read, the clipboard's text, a
    /// review done (returned, for the window to show).
    pub fn poll(&mut self, ctx: &egui::Context, s: &Settings) -> Option<Review> {
        if let Some(path) = crate::winui::picked(ctx, PICK_EXPORT) {
            // Android's picker gives a folder and the name proposed, and asks nothing about a
            // file already there: an earlier export is kept, this one takes the next free name.
            #[cfg(target_os = "android")]
            let path = free_name(&path, |p| p.exists());
            self.export_to(&path, s);
        }
        if let Some(path) = crate::winui::picked(ctx, PICK_IMPORT) {
            self.said.clear();
            self.pending = Some(start_review(ctx, s, None, Some(path)));
        }
        if let Some(ask) = self.pasting {
            match crate::clipboard::answer(ask) {
                None => ctx.request_repaint_after(std::time::Duration::from_millis(50)),
                Some(text) => {
                    self.pasting = None;
                    match text {
                        Some(t) if t.len() as u64 > MAX_BYTES => {
                            self.say(Refused::TooLarge.text(), true)
                        }
                        Some(t) => self.pending = Some(start_review(ctx, s, Some(t), None)),
                        None => self.say(
                            // i18n: Options → Export / Import settings: Paste text found no text on the clipboard
                            crate::i18n::t("The clipboard holds no text. Copy the settings first."),
                            true,
                        ),
                    }
                }
            }
        }
        let done = self.pending.as_ref().map(|rx| rx.try_recv());
        match done {
            Some(Ok(Ok(review))) => {
                self.pending = None;
                if review.changes.is_empty() {
                    // i18n: Options → Export / Import settings: the imported settings are the same as these
                    self.say(
                        crate::i18n::t("These settings are already the same here."),
                        false,
                    );
                    return None;
                }
                return Some(review);
            }
            Some(Ok(Err(why))) => {
                self.pending = None;
                self.say(&why, true);
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => self.pending = None,
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
            None => {}
        }
        None
    }

    /// Whether a read or a review is under way.
    pub fn busy(&self) -> bool {
        self.pasting.is_some() || self.pending.is_some()
    }
}

// The four commands, the same on the desktop and the phone.
// i18n: button (and the phone's row): Options → Export / Import settings: saves the settings in a file
pub const EXPORT_FILE: &str = crate::i18n::mark("Export to a file...");
// i18n: button (and the phone's row): Options → Export / Import settings: puts the settings on the clipboard as text, to paste in a message
pub const COPY_TEXT: &str = crate::i18n::mark("Copy as text");
// i18n: button (and the phone's row): Options → Export / Import settings: reads settings from a file, then shows what they change
pub const IMPORT_FILE: &str = crate::i18n::mark("Import from a file...");
// i18n: button (and the phone's row): Options → Export / Import settings: reads settings copied as text from the clipboard, then shows what they change
pub const PASTE_TEXT: &str = crate::i18n::mark("Paste text");

// The review's two groups' headings, the same on the desktop and the phone; each ticks or
// unticks its group's changes (#2600).
pub const FIRST_GROUP: &str =
    // i18n: Import settings: heading over the changes listed first
    crate::i18n::mark("Check these first: programs, folders, connections and access to MDM.");
// i18n: Import settings: heading over the rest of the changes
pub const OTHER_GROUP: &str = crate::i18n::mark("Other settings");

/// Never included, said under the buttons (desktop and phone).
// i18n: Options → Export / Import settings (and the phone's page): what the exported settings never hold
pub const NEVER_INCLUDED: &str = crate::i18n::mark(
    "Never included: passwords and sign-ins (they stay in the system's keychain), addresses that carry a sign-in or a private key, the download list, and what belongs to this computer, such as window positions and trusted certificates.",
);

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn here() -> Here {
        Here {
            exists: |p| !p.to_string_lossy().contains("missing"),
            theme: |id| id == "classic" || id == "dark-blue",
        }
    }

    fn import(current: &Settings, text: &str) -> Review {
        review(current, &read(text).expect("read"), &here())
    }

    /// Export, then import into a fresh copy: every carried setting arrives, the review lists
    /// each one that differs from the defaults, and a second import changes nothing.
    #[test]
    fn a_round_trip_carries_every_setting() {
        let mut home = Settings {
            max_connections: 16,
            speed_limit_kb: 750,
            theme: "dark-blue".into(),
            language: Some("de".into()),
            auto_types: "ZIP RAR ISO".into(),
            category_dirs: vec![("Music".into(), "D:/Media/Music".into())],
            torrent_extra_trackers: vec!["udp://tracker.example.test:1337/announce".into()],
            regional: crate::regional::Regional {
                custom: true,
                clock24: true,
                ..Default::default()
            },
            ..Default::default()
        };
        home.site_rules.push(mdm_ipc::siterules::SiteRule {
            site: "*.example.test".into(),
            user_agent: "Agent/1".into(),
            ..Default::default()
        });
        let text = export(&home);
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v[TAG], json!(FORMAT));
        assert_eq!(v["mdm_version"], json!(env!("CARGO_PKG_VERSION")));
        let work = Settings::default();
        let r = import(&work, &text);
        let keys: Vec<&str> = r.changes.iter().map(|c| c.key.as_str()).collect();
        for k in [
            "max_connections",
            "speed_limit_kb",
            "theme",
            "language",
            "auto_types",
            "category_dirs",
            "torrent_extra_trackers",
            "regional",
            "site_rules",
        ] {
            assert!(keys.contains(&k), "{k} in {keys:?}");
        }
        assert!(r.changes.iter().all(|c| c.note == Note::None));
        let s = &r.settings;
        assert_eq!(s.max_connections, 16);
        assert_eq!(s.speed_limit_kb, 750);
        assert_eq!(s.theme, "dark-blue");
        assert_eq!(s.language.as_deref(), Some("de"));
        assert_eq!(s.category_dirs, home.category_dirs);
        assert_eq!(s.site_rules, home.site_rules);
        assert_eq!(s.regional, home.regional);
        // The change reads as the person knows it.
        let c = r
            .changes
            .iter()
            .find(|c| c.key == "max_connections")
            .unwrap();
        assert_eq!((c.now.as_str(), c.new.as_str()), ("8", "16"));
        // Imported again: nothing to change.
        assert!(import(s, &text).changes.is_empty());
        // And the export of the result is the same text.
        assert_eq!(export(s), text);
    }

    /// Secrets, the download list's and the window's own state, histories: never written, and a
    /// hand-edited text that holds them never brings them in. The computer's own passwords stay.
    #[test]
    fn secrets_and_this_computers_state_stay_out() {
        let mut home = Settings {
            proxy_pass: "S3CRET-proxy".into(),
            proxy_host: "socks5://ann:S3CRET-inline@proxy.example.test".into(),
            proxy_user: "ann".into(),
            archive_passwords: "S3CRET-zip".into(),
            aria2_token: "S3CRET-aria2-token".into(),
            site_logins: vec![("a.test".into(), "me".into(), "S3CRET-login".into())],
            debrid_accounts: vec![crate::settings::DebridAccount {
                id: 1,
                user: "me".into(),
                secret: r#"{"kind":"token","token":"S3CRET-debrid"}"#.into(),
                ..Default::default()
            }],
            window: Some([10, 20, 900, 600]),
            window_maximized: true,
            url_history: vec!["https://a.test/S3CRET-history".into()],
            complete_snoozed_until: Some(5),
            update_checked: 77,
            ..Default::default()
        };
        home.site_rules.push(mdm_ipc::siterules::SiteRule {
            site: "*.example.test".into(),
            proxy: Some("127.0.0.1:3128".into()),
            proxy_user: "bob".into(),
            proxy_pass: "S3CRET-rule".into(),
            headers: vec![
                ("Authorization".into(), "Bearer S3CRET-header".into()),
                ("Cookie".into(), "sid=S3CRET-cookie".into()),
                ("X-Api-Key".into(), "S3CRET-key".into()),
                ("Accept-Language".into(), "de".into()),
            ],
            ..Default::default()
        });
        let text = export(&home);
        assert!(!text.contains("S3CRET"), "{text}");
        assert!(
            !text.contains("dpapi:") && !text.contains("keychain:"),
            "{text}"
        );
        let v: Value = serde_json::from_str(&text).unwrap();
        let s = v["settings"].as_object().unwrap();
        for (k, _) in LEFT_OUT {
            assert!(!s.contains_key(*k), "{k} exported");
        }
        assert_eq!(s["proxy_user"], json!("ann"));
        assert_eq!(
            s["site_rules"][0]["headers"],
            json!([["Accept-Language", "de"]])
        );
        assert_eq!(s["proxy_host"], json!("socks5://proxy.example.test"));
        // A text that holds them anyway (written by hand) changes none of them.
        let work = Settings {
            proxy_pass: "mine".into(),
            window: Some([1, 2, 3, 4]),
            ..Default::default()
        };
        let mut hand = v.clone();
        let o = hand["settings"].as_object_mut().unwrap();
        o.insert("proxy_pass".into(), json!("S3CRET-hand"));
        o.insert("window".into(), json!([5, 6, 7, 8]));
        o.insert(
            "site_logins".into(),
            json!([["b.test", "u", "S3CRET-hand"]]),
        );
        o.insert("brand_new_token".into(), json!("S3CRET-newer"));
        let r = import(&work, &hand.to_string());
        assert_eq!(r.settings.proxy_pass, "mine");
        assert_eq!(r.settings.window, Some([1, 2, 3, 4]));
        assert!(r.settings.site_logins.is_empty());
        assert!(!r.settings.extra.contains_key("brand_new_token"));
        for c in &r.changes {
            assert!(
                !c.new.contains("S3CRET") && !c.now.contains("S3CRET"),
                "{c:?}"
            );
        }
        // The same site rule keeps this computer's password and sign-in header for it.
        let mut work = Settings {
            site_rules: home.site_rules.clone(),
            ..Default::default()
        };
        work.site_rules[0].headers = vec![("Authorization".into(), "Bearer S3CRET-mine".into())];
        let r = import(&work, &text);
        let rule = &r.settings.site_rules[0];
        assert_eq!(rule.proxy_pass, "S3CRET-rule");
        assert_eq!(
            rule.headers,
            vec![
                ("Accept-Language".to_owned(), "de".to_owned()),
                ("Authorization".to_owned(), "Bearer S3CRET-mine".to_owned()),
            ]
        );
    }

    /// Settings with every list filled and every Option set, a secret in each place one could
    /// hide: a new list setting fails `a_secret_like_setting_is_never_exported` until it is
    /// given an entry here.
    fn every_setting_filled() -> Settings {
        let mut s = Settings {
            complete_snoozed_until: Some(1),
            window_system: Some(crate::settings::WindowSystemPick::X11),
            interface_font: Some("font.ttf".into()),
            window: Some([1, 2, 3, 4]),
            drop_target_pos: Some((1, 2)),
            grabber_size: Some([1, 2]),
            scheduler_size: Some([1, 2]),
            column_widths: vec![("sched-files".into(), vec![300, 60, 80, 70])],
            file_info_width: Some(1),
            file_info_sizes: vec![(150, [1, 2])],
            video_size: Some([1, 2]),
            download_window_places: vec![("progress".into(), [1, 2])],
            torrent_associations: Some(true),
            language: Some("de".into()),
            browsers: vec![("Brave".into(), true)],
            excluded_addresses: vec!["https://a.test/x".into()],
            category_dirs: vec![("Music".into(), "/m".into())],
            url_history: vec!["https://a.test/S3CRET-history".into()],
            folder_history: vec!["/f".into()],
            conn_exceptions: vec![("a.test".into(), 2)],
            site_logins: vec![("a.test".into(), "me".into(), "S3CRET-login".into())],
            debrid_accounts: vec![crate::settings::DebridAccount {
                id: 1,
                user: "me".into(),
                secret: "S3CRET-debrid".into(),
                ..Default::default()
            }],
            torrent_extra_trackers: vec!["https://t.test/announce?passkey=S3CRET-pk".into()],
            torrent_banned: vec!["203.0.113.9".into()],
            torrent_excluded: vec!["*.lnk".into()],
            cnl_sites: vec![("a.test".into(), true)],
            torrent_upload_measured: vec![crate::sharecap::Measured {
                network: "0123456789abcdef".into(),
                bps: 2_000_000,
                at: 1_800_000_000,
                bounded: false,
            }],
            start_checks_off: vec!["helpers".into()],
            moved_places: vec![mdm_ipc::writable::Moved {
                what: "helpers".into(),
                original: "/data/tools".into(),
                used: "/tmp/tools".into(),
            }],
            ..Default::default()
        };
        s.site_rules.push(mdm_ipc::siterules::SiteRule {
            site: "a.test".into(),
            proxy: Some("u:S3CRET-rule-inline@p.test:1".into()),
            proxy_user: "u".into(),
            proxy_pass: "S3CRET-rule".into(),
            headers: vec![("Authorization".into(), "S3CRET-header".into())],
            ..Default::default()
        });
        s.custom_categories.push(crate::model::CustomCategory {
            id: 1,
            name: "N".into(),
            types: "X".into(),
            sites: String::new(),
            folder: Some("f".into()),
        });
        s.allowed_certs = serde_json::from_value(json!([{
            "host": "a.test", "port": 443, "sha256": "ab".repeat(32), "problem": "untrusted"
        }]))
        .unwrap();
        s.builtin_categories = serde_json::from_value(json!([{
            "category": serde_json::to_value(crate::model::Category::Music).unwrap(),
            "name": "Tunes",
            "sites": "a.test",
        }]))
        .unwrap();
        s.proxy_pass = "S3CRET-proxy".into();
        s.proxy_host = "ann:S3CRET-inline@proxy.test".into();
        s.archive_passwords = "S3CRET-zip".into();
        s.aria2_token = "S3CRET-aria2".into();
        s.dns_doh_url = "https://doh.test/S3CRETabcdef0123456789".into();
        s.extra.clear();
        s
    }

    /// Every setting an export carries has a name in the review and its value in words
    /// (settingsnames.rs): no key, no bare number standing for a choice, no record's raw fields.
    #[test]
    fn every_setting_is_named_and_worded() {
        use crate::settingsnames as names;
        let mut s = every_setting_filled();
        s.proxy_mode = 3;
        s.dns_mode = 3;
        s.dns_provider = "custom".into();
        s.duplicate_action = 1;
        s.extract_subfolder = 2;
        s.proxy_kind = crate::settings::ProxyKind::Socks5;
        s.video_subs.langs = vec!["en".into()];
        s.remote_listen = "192.168.1.2".into();
        s.video_sound_language = "de".into();
        let carried = crate::secrets::prepared(|| exported_object(&s));
        let mut raw = Vec::new();
        for (k, v) in &carried {
            match names::how(k) {
                None => raw.push(format!("{k}: no name (settingsnames.rs NAMES)")),
                Some(how) => raw.extend(names::unworded(&how, v, k)),
            }
        }
        assert!(
            raw.is_empty(),
            "shown raw in the review:\n{}",
            raw.join("\n")
        );
        // Each name once, each a setting's.
        let known = known_keys();
        let mut seen = std::collections::HashSet::new();
        for (k, label, _) in names::NAMES {
            assert!(
                known.contains(*k) && !left_out(k),
                "{k}: not a carried setting"
            );
            assert!(seen.insert(*k), "{k}: named twice");
            assert!(!label.is_empty(), "{k}");
        }
        for (k, _) in RISKY {
            assert!(names::how(k).is_some(), "{k}: risky but unnamed");
        }
        // As the review says them.
        let said = |k: &str, v: Value| shown(k, &v);
        assert_eq!(
            said("proxy_mode", json!(3)),
            "Manual proxy/socks configuration"
        );
        assert_eq!(said("proxy_mode", json!(0)), "No proxy/socks");
        assert_eq!(said("speed_limit_on", json!(true)), "On");
        assert_eq!(said("speed_limit_kb", json!(10)), "10 KB/sec");
        assert_eq!(said("limits_hours", json!(5)), "5 hours");
        assert_eq!(said("torrent_port", json!(0)), "Any free port");
        assert_eq!(said("torrent_stop_ratio", json!(200)), "2.00");
        assert_eq!(
            said("interface_size", json!(125)),
            crate::i18n::percent(1.25, 0)
        );
        assert_eq!(said("proxy_kind", json!("socks5")), "SOCKS5");
        assert_eq!(
            said("remote_listen", json!("")),
            "Every local network address"
        );
        assert_eq!(
            said("cnl_sites", json!([["a.test", false]])),
            "a.test: Blocked"
        );
        assert_eq!(
            said(
                "custom_categories",
                json!([{"id": 4, "name": "Books", "types": "EPUB", "sites": "", "folder": "/b"}])
            ),
            "Name: Books, File types: EPUB, Folder: /b"
        );
        assert_eq!(
            Change::new("max_connections", &Value::Null, &Value::Null, Note::None).label(),
            "Connections per download"
        );
    }

    /// Every setting is walked (each field set, so even one only written when set shows): a key
    /// whose name looks like a secret's must be left out (LEFT_OUT) or said not to be one
    /// (NOT_SECRET). A new secret field can't slip into exports unnoticed.
    #[test]
    fn a_secret_like_setting_is_never_exported() {
        let s = every_setting_filled();
        let every = crate::secrets::prepared(|| serde_json::to_value(&s).unwrap());
        // Every list is filled, so what its entries hold is walked too: a new list setting
        // fails here until it is given an entry above.
        for (k, v) in every.as_object().unwrap() {
            if let Value::Array(a) = v {
                assert!(!a.is_empty(), "{k}: give it an entry in this test");
            }
        }
        let mut unlisted = Vec::new();
        fn walk(v: &Value, path: &str, out: &mut Vec<String>) {
            match v {
                Value::Object(o) => {
                    for (k, v) in o {
                        let p = if path.is_empty() {
                            k.clone()
                        } else {
                            format!("{path}.{k}")
                        };
                        if secret_like(k) {
                            out.push(p.clone());
                        }
                        walk(v, &p, out);
                    }
                }
                Value::Array(a) => a.iter().for_each(|v| walk(v, &format!("{path}[]"), out)),
                _ => {}
            }
        }
        walk(&every, "", &mut unlisted);
        let exported = Value::Object(exported_object(&s));
        let mut out = Vec::new();
        walk(&exported, "", &mut out);
        let allowed = |p: &str| NOT_SECRET.iter().any(|(k, _)| *k == p);
        let leaked: Vec<&String> = out.iter().filter(|p| !allowed(p)).collect();
        assert!(
            leaked.is_empty(),
            "secret-like settings exported: {leaked:?}; list them in settingsio::LEFT_OUT \
             (or NOT_SECRET with the reason), and strip nested ones in carried_object"
        );
        // No value in it carries a sign-in: none of the markers above, no `user:password@`,
        // no address with a key of its own.
        let text = serde_json::to_string(&exported).unwrap();
        assert!(!text.contains("S3CRET"), "{text}");
        fn strings(v: &Value, out: &mut Vec<String>) {
            match v {
                Value::String(s) => out.push(s.clone()),
                Value::Array(a) => a.iter().for_each(|v| strings(v, out)),
                Value::Object(o) => o.values().for_each(|v| strings(v, out)),
                _ => {}
            }
        }
        let mut all = Vec::new();
        strings(&exported, &mut all);
        for text in &all {
            assert!(without_login(text, false).is_none(), "{text}");
        }
        for key in ADDRESSES {
            let mut values = Vec::new();
            strings(&exported[*key], &mut values);
            assert!(
                !values.iter().any(|v| private_address(v)),
                "{key}: {values:?}"
            );
        }
        // Every secret-like top-level field is in one of the two lists.
        for p in unlisted.iter().filter(|p| !p.contains(['.', '['])) {
            assert!(
                LEFT_OUT.iter().any(|(k, _)| k == p) || allowed(p),
                "{p}: secret-like, in neither LEFT_OUT nor NOT_SECRET"
            );
        }
    }

    /// A text from an older MDM has fewer settings: the others stay as they are (not reset to
    /// defaults), and its old forms are read as the list file's are.
    #[test]
    fn an_older_versions_settings_change_only_what_they_have() {
        let work = Settings {
            max_connections: 12,
            video_panel_scale: 120,
            ..Default::default()
        };
        let old = json!({
            "mdm_settings": 1,
            "mdm_version": "0.2.3",
            "settings": {
                "max_connections": 4,
                "user_agent": mdm_engine::agent::IE11_USER_AGENT,
                "keep_private_downloads": false,
                "ftp_pasv": false,
            }
        });
        let r = import(&work, &old.to_string());
        assert!(!r.newer);
        assert_eq!(r.settings.max_connections, 4);
        assert_eq!(r.settings.video_panel_scale, 120, "not in the text: kept");
        // IE 11's agent was the old default: read as the automatic one, unchanged here.
        assert!(r.settings.user_agent.is_empty());
        let keys: Vec<&str> = r.changes.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(keys, ["max_connections"]);
    }

    /// #2730: an export from before (0.6.0's) with "No proxy/socks" and the browser's box ticked,
    /// which went through the system's proxy, comes in as "Use system settings"; unticked, or
    /// exported by this version (`proxy_2730` at its top), "No proxy/socks" stays.
    #[test]
    fn an_old_exports_no_proxy_comes_in_as_the_systems_settings() {
        let work = Settings::default();
        let text = |ticked: bool, version: Option<&str>| {
            let mut v = json!({
                "mdm_settings": 1,
                "settings": { "proxy_mode": 0, "proxy_from_browser": ticked, "max_connections": 4 }
            });
            if let Some(version) = version {
                v["mdm_version"] = version.into();
            }
            v.to_string()
        };
        for version in [None, Some("0.5.2"), Some("0.6.0")] {
            let r = import(&work, &text(true, version));
            assert_eq!(r.settings.proxy_mode, 1, "{version:?}");
            assert!(
                !r.changes.iter().any(|c| c.key == "proxy_mode"),
                "{version:?}"
            );
            assert_eq!(import(&work, &text(false, version)).settings.proxy_mode, 0);
        }
        // This version's own export: "No proxy/socks" is direct, and comes back so.
        let chosen = Settings {
            proxy_mode: 0,
            ..Settings::default()
        };
        let r = import(&work, &export(&chosen));
        assert_eq!(r.settings.proxy_mode, 0);
        assert_eq!(r.settings.proxy(), mdm_engine::Proxy::Direct);
    }

    /// A newer MDM's text: what this version knows is read, an unknown key is kept (in the
    /// settings, written again by the next export), and a value of a kind it can't read is left
    /// out alone.
    #[test]
    fn a_newer_versions_unknown_keys_are_kept() {
        let newer = json!({
            "mdm_settings": 2,
            "mdm_version": "99.0.0",
            "settings": {
                "max_connections": 6,
                "future_switch": true,
                "future_list": ["a", "b"],
                "speed_limit_kb": "fast",
            }
        });
        let r = import(&Settings::default(), &newer.to_string());
        assert!(r.newer);
        assert_eq!(r.settings.max_connections, 6);
        assert_eq!(
            r.settings.speed_limit_kb,
            Settings::default().speed_limit_kb
        );
        assert_eq!(r.settings.extra.get("future_switch"), Some(&json!(true)));
        let note = |k: &str| {
            r.changes
                .iter()
                .find(|c| c.key == k)
                .map(|c| c.note.clone())
        };
        assert_eq!(note("future_switch"), Some(Note::Kept));
        assert_eq!(note("future_list"), Some(Note::Kept));
        assert_eq!(note("speed_limit_kb"), Some(Note::NotRead));
        assert_eq!(r.applied(), 3);
        // Kept through the list file and the next export.
        let disk: Settings =
            serde_json::from_str(&serde_json::to_string(&r.settings).unwrap()).unwrap();
        assert_eq!(disk.extra.get("future_list"), Some(&json!(["a", "b"])));
        assert!(export(&disk).contains("future_switch"));
        // The version's numbers decide, not its letters.
        assert!(newer_version("0.10.0", "0.9.9"));
        assert!(!newer_version("0.6.0-beta.1", "0.6.0"));
    }

    /// Anything else is refused with a reason: not a crash, never a half import.
    #[test]
    fn garbage_is_not_settings() {
        for text in ["", "   \n", "\u{feff}"] {
            assert_eq!(read(text), Err(Refused::Empty));
        }
        for text in [
            "hello",
            "https://example.test/file.zip",
            "{",
            "[1, 2]",
            r#"{"settings": {"max_connections": 4}}"#,
            r#"{"mdm_settings": "one", "settings": {}}"#,
            r#"{"mdm_settings": 0, "settings": {}}"#,
            r#"{"mdm_settings": 1, "settings": [1]}"#,
            r#"{"next_id": 1, "items": [], "settings": {}}"#,
        ] {
            assert_eq!(read(text), Err(Refused::NotSettings), "{text}");
        }
        // Pasted from a chat, with words and a code block around it: read.
        let text = format!(
            "here you go:\n```json\n{}```\nbye",
            export(&Settings {
                max_connections: 3,
                ..Default::default()
            })
        );
        let r = import(&Settings::default(), &text);
        assert_eq!(r.settings.max_connections, 3);
    }

    /// Folders, files and themes this computer doesn't have are flagged, and still applied.
    #[test]
    fn missing_paths_are_flagged() {
        let home = Settings {
            category_dirs: vec![
                ("Music".into(), "/home/ann/missing/Music".into()),
                ("Video".into(), "/srv/Video".into()),
            ],
            seven_zip_path: "/opt/missing/7zz".into(),
            interface_font: Some("/fonts/here.ttf".into()),
            sounds: [
                (true, "/sounds/missing.wav".into()),
                (false, String::new()),
                (false, String::new()),
                (false, String::new()),
            ],
            theme: "gone-theme".into(),
            ..Default::default()
        };
        let r = import(&Settings::default(), &export(&home));
        let note = |k: &str| {
            r.changes
                .iter()
                .find(|c| c.key == k)
                .map(|c| c.note.clone())
        };
        let gone = |p: &str| {
            Some(Note::Paths {
                missing: vec![p.into()],
                network: Vec::new(),
            })
        };
        assert_eq!(note("category_dirs"), gone("/home/ann/missing/Music"));
        assert_eq!(note("seven_zip_path"), gone("/opt/missing/7zz"));
        assert_eq!(note("sounds"), gone("/sounds/missing.wav"));
        assert_eq!(note("theme"), gone("gone-theme"));
        assert_eq!(note("interface_font"), Some(Note::None));
        assert_eq!(r.settings.seven_zip_path, "/opt/missing/7zz");
        assert!(note_text(&gone("x").unwrap()).contains('x'));
    }

    /// A path on another computer is never looked at before Apply (looking would reach it): it
    /// is flagged as not checked, and applied as the others.
    #[test]
    fn network_paths_are_flagged_not_looked_at() {
        let here = Here {
            exists: |p| {
                assert!(
                    !network_path(&p.to_string_lossy()),
                    "looked at {}",
                    p.display()
                );
                true
            },
            theme: |_| true,
        };
        for p in [
            r"\\server\share\Music",
            "//server/share/Music",
            r"\\?\UNC\server\share\Music",
            r"\\127.0.0.1@8445\DavWWWRoot\Music",
            r"/\server\share",
        ] {
            assert!(network_path(p), "{p}");
        }
        for p in [r"C:\Music", "/home/ann/Music", r"\Music", "Music"] {
            assert!(!network_path(p), "{p}");
        }
        let home = Settings {
            category_dirs: vec![
                ("Music".into(), r"\\server\share\Music".into()),
                ("Video".into(), "/srv/Video".into()),
            ],
            seven_zip_path: "//server/tools/7z.exe".into(),
            video_cookies_profile: r"\\server\profiles\ann".into(),
            ..Default::default()
        };
        let r = review(&Settings::default(), &read(&export(&home)).unwrap(), &here);
        let note = |k: &str| {
            r.changes
                .iter()
                .find(|c| c.key == k)
                .map(|c| c.note.clone())
        };
        let unchecked = |p: &str| {
            Some(Note::Paths {
                missing: Vec::new(),
                network: vec![p.into()],
            })
        };
        assert_eq!(note("category_dirs"), unchecked(r"\\server\share\Music"));
        assert_eq!(note("seven_zip_path"), unchecked("//server/tools/7z.exe"));
        assert_eq!(
            note("video_cookies_profile"),
            unchecked(r"\\server\profiles\ann")
        );
        let c = r.changes.iter().find(|c| c.key == "category_dirs").unwrap();
        assert!(c.warns());
        assert!(c.note().contains(r"\\server\share\Music"), "{}", c.note());
        assert_eq!(
            r.settings.category_dirs, home.category_dirs,
            "applied all the same"
        );
    }

    /// A proxy's sign-in written into its address (with its scheme, or without it as Options
    /// keeps a typed `socks5://` address), a site rule's proxy's too, never leaves; an address
    /// that carries a key of its own (a private tracker's, a DNS service's account) is left out.
    #[test]
    fn sign_ins_in_addresses_stay_out() {
        assert_eq!(
            without_login("ann:S3CRET@proxy.example.test:1080", false).as_deref(),
            Some("proxy.example.test:1080")
        );
        assert_eq!(
            without_login("ann@proxy.example.test", true).as_deref(),
            Some("proxy.example.test")
        );
        assert_eq!(
            without_login("ann@example.test", false),
            None,
            "a mail address"
        );
        assert_eq!(without_login(r"C:\Users\a:b@c", false), None, "a path");
        assert_eq!(
            without_login("http://ann:S3CRET@proxy.example.test:8080/x", false).as_deref(),
            Some("http://proxy.example.test:8080/x")
        );
        let mut home = Settings {
            proxy_host: "ann:S3CRET-host@proxy.example.test".into(),
            proxy_script: "http://pac.example.test/proxy.pac?token=S3CRET-pac".into(),
            dns_doh_url: "https://doh.example.test/dns-query/S3CRETabcdef0123456789".into(),
            torrent_blocklist: "https://lists.example.test/block.p2p?key=S3CRET-bl".into(),
            torrent_extra_trackers: vec![
                "udp://tracker.example.test:1337/announce".into(),
                "https://private.example.test/0a1b2c3d4e5f6a7bS3CRET9e8d7c6b5a4/announce".into(),
                "https://private.example.test/announce.php?passkey=S3CRET".into(),
                "https://bob:S3CRET-tr@tracker.example.test/announce".into(),
            ],
            ..Default::default()
        };
        home.site_rules.push(mdm_ipc::siterules::SiteRule {
            site: "a.test".into(),
            proxy: Some("bob:S3CRET-rule@rule-proxy.example.test:3128".into()),
            ..Default::default()
        });
        let text = export(&home);
        assert!(!text.contains("S3CRET"), "{text}");
        let v: Value = serde_json::from_str(&text).unwrap();
        let s = &v["settings"];
        assert_eq!(s["proxy_host"], json!("proxy.example.test"));
        assert_eq!(
            s["site_rules"][0]["proxy"],
            json!("rule-proxy.example.test:3128")
        );
        assert_eq!(
            s["torrent_extra_trackers"],
            json!([
                "udp://tracker.example.test:1337/announce",
                "https://tracker.example.test/announce"
            ])
        );
        for k in ["proxy_script", "dns_doh_url", "torrent_blocklist"] {
            assert!(s.get(k).is_none(), "{k}: {s}");
        }
        // Public addresses travel.
        let public = Settings {
            dns_doh_url: "https://dns.example.test/dns-query".into(),
            torrent_blocklist: "https://lists.example.test/level1.gz".into(),
            ..Default::default()
        };
        let v: Value = serde_json::from_str(&export(&public)).unwrap();
        assert_eq!(
            v["settings"]["dns_doh_url"],
            json!("https://dns.example.test/dns-query")
        );
        assert_eq!(
            v["settings"]["torrent_blocklist"],
            json!("https://lists.example.test/level1.gz")
        );
        // A hand-written text can't bring one in either: this computer's own stays.
        let work = Settings {
            dns_doh_url: "https://dns.example.test/dns-query".into(),
            ..Default::default()
        };
        let hand = json!({"mdm_settings": 1, "settings": {
            "dns_doh_url": "https://doh.example.test/q?account=S3CRET",
            "proxy_host": "x:S3CRET@p.example.test",
        }});
        let r = import(&work, &hand.to_string());
        assert_eq!(r.settings.dns_doh_url, "https://dns.example.test/dns-query");
        assert_eq!(r.settings.proxy_host, "p.example.test");
    }

    /// The certificates trusted on this computer are its own decision: never exported, never
    /// imported.
    #[test]
    fn trusted_certificates_stay_on_this_computer() {
        let cert: mdm_engine::AllowedCert = serde_json::from_value(json!({
            "host": "self-signed.example.test",
            "port": 443,
            "sha256": "ab".repeat(32),
            "problem": "untrusted",
        }))
        .unwrap();
        let home = Settings {
            allowed_certs: vec![cert.clone()],
            ..Default::default()
        };
        let text = export(&home);
        assert!(!text.contains("self-signed.example.test"), "{text}");
        let mut hand: Value = serde_json::from_str(&text).unwrap();
        hand["settings"]["allowed_certs"] = serde_json::to_value(vec![cert]).unwrap();
        let r = import(&Settings::default(), &hand.to_string());
        assert!(r.settings.allowed_certs.is_empty());
        assert!(r.changes.iter().all(|c| c.key != "allowed_certs"));
    }

    /// What decides what runs, where files go and whom MDM connects to comes first, under
    /// Options' names, each with what it does; the rest follow under their keys.
    #[test]
    fn deciding_changes_come_first() {
        let home = Settings {
            max_connections: 16,
            show_start_dialog: false,
            seven_zip_path: "/opt/7zz".into(),
            proxy_host: "proxy.example.test".into(),
            remote_on: true,
            cnl_sites: vec![("a.test".into(), true)],
            ..Default::default()
        };
        let r = import(&Settings::default(), &export(&home));
        let keys: Vec<&str> = r.changes.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "seven_zip_path",
                "proxy_host",
                "remote_on",
                "cnl_sites",
                "show_start_dialog",
                "max_connections"
            ]
        );
        assert_eq!(r.risky(), 5);
        let c = &r.changes[0];
        assert_eq!(
            (c.risk, c.label().as_str()),
            (Some(Risk::Runs), "7-Zip program")
        );
        assert!(c.note().contains("Runs a program"), "{}", c.note());
        assert_eq!(r.changes[5].label(), "Connections per download");
        assert_eq!(r.changes[5].note(), "");
        // Every key in the table is a setting.
        let known = known_keys();
        for (k, _) in RISKY {
            assert!(known.contains(*k), "{k}");
        }
    }

    /// Paste text and Import from a file read no more than a settings file could be, and say
    /// so; an export beside an earlier one on a phone takes the next free name.
    #[test]
    fn too_large_and_free_names() {
        let big = format!(
            "{{\"mdm_settings\": 1, \"settings\": {{\"x\": \"{}\"}}}}",
            "a".repeat(MAX_BYTES as usize)
        );
        assert_eq!(read(&big), Err(Refused::TooLarge));
        let dir = std::env::temp_dir().join(format!("mdm-settingsio-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("big.json");
        std::fs::write(&file, &big).unwrap();
        assert_eq!(read(&read_file(&file).unwrap()), Err(Refused::TooLarge));
        std::fs::remove_dir_all(&dir).unwrap();
        let at = Path::new("/d/mdm-settings.json");
        assert_eq!(free_name(at, |_| false), at);
        let taken = |p: &Path| !p.ends_with("mdm-settings (3).json");
        assert_eq!(free_name(at, taken), Path::new("/d/mdm-settings (3).json"));
    }

    /// The settings as a JSON object, as the list file holds them (in memory, secrets as they
    /// are), for comparing what Apply makes.
    fn object(s: &Settings) -> Map<String, Value> {
        crate::secrets::prepared(|| match serde_json::to_value(s).unwrap() {
            Value::Object(o) => o,
            _ => unreachable!(),
        })
    }

    /// The keys whose values differ between `a` and `b`.
    fn differ(a: &Settings, b: &Settings) -> Vec<String> {
        let (a, b) = (object(a), object(b));
        let mut keys: Vec<String> = a
            .keys()
            .chain(b.keys())
            .filter(|k| a.get(*k) != b.get(*k))
            .cloned()
            .collect();
        keys.sort();
        keys.dedup();
        keys
    }

    fn change<'a>(r: &'a mut Review, key: &str) -> &'a mut Change {
        r.changes.iter_mut().find(|c| c.key == key).unwrap()
    }

    /// Apply makes only the changes ticked: a setting unticked keeps its value here.
    #[test]
    fn only_ticked_settings_change() {
        let work = Settings {
            max_connections: 12,
            ..Default::default()
        };
        let home = Settings {
            max_connections: 16,
            speed_limit_kb: 750,
            theme: "dark-blue".into(),
            proxy_host: "proxy.example.test".into(),
            ..Default::default()
        };
        let mut r = import(&work, &export(&home));
        assert_eq!(r.applied(), 4);
        // Ticked by default: Apply takes them all, as before.
        assert_eq!(r.ticked(), 4);
        assert_eq!(object(&r.picked()), object(&r.settings));
        change(&mut r, "max_connections").set(false);
        change(&mut r, "proxy_host").set(false);
        let s = r.picked();
        assert_eq!(s.max_connections, 12, "unticked: as it is here");
        assert_eq!(s.proxy_host, "");
        assert_eq!(s.speed_limit_kb, 750);
        assert_eq!(s.theme, "dark-blue");
        assert_eq!(differ(&work, &s), ["speed_limit_kb", "theme"]);
        // Applied over settings changed while the review was open: those stay too.
        let live = Settings {
            max_connections: 20,
            ..work.clone()
        };
        let out = Settings::merge_changes(&live, &r.base, &s);
        assert_eq!(out.max_connections, 20);
        assert_eq!(out.speed_limit_kb, 750);
    }

    /// A setting that runs a program (the 7-Zip program, yt-dlp's own configuration) comes in
    /// unticked, with its warning; ticked by its person, it is applied.
    #[test]
    fn programs_start_unticked() {
        let home = Settings {
            seven_zip_path: "/opt/7zz".into(),
            ytdlp_config: true,
            max_connections: 16,
            ..Default::default()
        };
        let mut r = import(&Settings::default(), &export(&home));
        for key in ["seven_zip_path", "ytdlp_config"] {
            let c = change(&mut r, key);
            assert_eq!(c.risk, Some(Risk::Runs), "{key}");
            assert!(!c.on, "{key} ticked");
            assert_eq!(c.tick(), Tick::Off);
            assert!(c.note().contains("Runs a program"), "{}", c.note());
        }
        assert_eq!(change(&mut r, "max_connections").tick(), Tick::On);
        assert_eq!((r.ticked(), r.applied()), (1, 3));
        let s = r.picked();
        assert_eq!(s.seven_zip_path, "");
        assert!(!s.ytdlp_config);
        assert_eq!(s.max_connections, 16);
        change(&mut r, "seven_zip_path").set(true);
        assert_eq!(r.picked().seven_zip_path, "/opt/7zz");
        assert!(!r.picked().ytdlp_config);
    }

    /// A group's heading ticks all its changes or none, and shows when some are ticked; Select
    /// all and Select none take every change; a value that can't be read is never ticked.
    #[test]
    fn groups_tick_all_some_or_none() {
        let home = Settings {
            seven_zip_path: "/opt/7zz".into(),
            proxy_host: "proxy.example.test".into(),
            max_connections: 16,
            speed_limit_kb: 750,
            ..Default::default()
        };
        let mut text: Value = serde_json::from_str(&export(&home)).unwrap();
        text["settings"]["global_limit_kb"] = json!("fast");
        let mut r = import(&Settings::default(), &text.to_string());
        let [top, rest] = r.groups();
        assert_eq!(top, 0..2);
        assert_eq!(rest, 2..5);
        // The program unticked, the proxy ticked.
        assert_eq!(r.tick(top.clone()), Tick::Part);
        assert_eq!(r.tick(rest.clone()), Tick::On, "the value not read aside");
        r.set(top.clone(), true);
        assert_eq!(r.tick(top.clone()), Tick::On);
        r.set(top.clone(), false);
        assert_eq!(r.tick(top.clone()), Tick::Off);
        assert_eq!(r.tick(rest.clone()), Tick::On, "the other group untouched");
        change(&mut r, "max_connections").set(false);
        assert_eq!(r.tick(rest.clone()), Tick::Part);
        let all = 0..r.changes.len();
        r.set(all.clone(), true);
        assert_eq!(r.tick(all.clone()), Tick::On);
        let unread = change(&mut r, "global_limit_kb");
        assert_eq!(unread.tick(), Tick::Off);
        assert!(!unread.on);
        assert_eq!((r.ticked(), r.applied()), (4, 4));
        r.set(all.clone(), false);
        assert_eq!(r.tick(all), Tick::Off);
        assert_eq!(r.ticked(), 0);
        assert_eq!(differ(&r.base, &r.picked()), Vec::<String>::new());
    }

    /// A list's entries are picked one by one: one rule added, changed or taken off, and the
    /// others left exactly as they are here (this computer's proxy password with them).
    #[test]
    fn list_entries_are_picked_one_by_one() {
        let rule = |site: &str, agent: &str| mdm_ipc::siterules::SiteRule {
            site: site.into(),
            user_agent: agent.into(),
            ..Default::default()
        };
        let mut work = Settings {
            site_rules: vec![
                rule("a.test", "A"),
                rule("b.test", "B"),
                rule("c.test", "C"),
            ],
            torrent_extra_trackers: vec![
                "udp://one.test:1/announce".into(),
                "udp://two.test:1/announce".into(),
                "https://private.test/announce.php?passkey=S3CRET".into(),
            ],
            ..Default::default()
        };
        work.site_rules[1].proxy = Some("p.test:3128".into());
        work.site_rules[1].proxy_user = "u".into();
        work.site_rules[1].proxy_pass = "S3CRET-mine".into();
        let home = Settings {
            site_rules: vec![
                rule("a.test", "A"),
                rule("b.test", "B2"),
                rule("d.test", "D"),
            ],
            torrent_extra_trackers: vec![
                "udp://one.test:1/announce".into(),
                "udp://three.test:1/announce".into(),
            ],
            ..Default::default()
        };
        let mut r = import(&work, &export(&home));
        let rules = change(&mut r, "site_rules");
        let entries: Vec<(Entry, &str)> = rules
            .items
            .iter()
            .map(|i| (i.entry, i.name.as_str()))
            .collect();
        assert_eq!(
            entries,
            [
                (Entry::Changed, "b.test"),
                (Entry::Added, "d.test"),
                (Entry::Removed, "c.test"),
            ]
        );
        assert!(rules.items[0].now.contains('B'), "{:?}", rules.items[0]);
        assert!(rules.items[0].new.contains("B2"), "{:?}", rules.items[0]);
        assert_eq!(rules.items[1].now_text(), "Not in the list");
        assert_eq!(rules.items[2].new_text(), "Not in the list");
        let sites = |s: &Settings| {
            s.site_rules
                .iter()
                .map(|r| format!("{}={}", r.site, r.user_agent))
                .collect::<Vec<_>>()
        };
        let only = |r: &mut Review, k: usize| {
            let c = change(r, "site_rules");
            c.set(false);
            c.items[k].on = true;
            assert_eq!(c.tick(), Tick::Part);
            r.picked()
        };
        // Changed only.
        let s = only(&mut r, 0);
        assert_eq!(sites(&s), ["a.test=A", "b.test=B2", "c.test=C"]);
        // Added only: the others as they are, b.test's password with it.
        let s = only(&mut r, 1);
        assert_eq!(sites(&s), ["a.test=A", "b.test=B", "c.test=C", "d.test=D"]);
        assert_eq!(s.site_rules[1], work.site_rules[1]);
        // Taken off only.
        let s = only(&mut r, 2);
        assert_eq!(sites(&s), ["a.test=A", "b.test=B"]);
        assert_eq!(s.site_rules[1].proxy_pass, "S3CRET-mine");
        // All of them: the list as the file has it. None: the list as it is.
        change(&mut r, "site_rules").set(true);
        assert_eq!(sites(&r.picked()), ["a.test=A", "b.test=B2", "d.test=D"]);
        change(&mut r, "site_rules").set(false);
        assert_eq!(r.picked().site_rules, work.site_rules);
        // A text list: one tracker added; the private one (never carried) stays all along.
        let trackers = change(&mut r, "torrent_extra_trackers");
        let entries: Vec<(Entry, &str)> = trackers
            .items
            .iter()
            .map(|i| (i.entry, i.name.as_str()))
            .collect();
        assert_eq!(
            entries,
            [
                (Entry::Added, "udp://three.test:1/announce"),
                (Entry::Removed, "udp://two.test:1/announce"),
            ]
        );
        assert_eq!(trackers.items[0].new_text(), "In the list");
        trackers.items[1].on = false;
        assert_eq!(
            r.picked().torrent_extra_trackers,
            [
                "udp://one.test:1/announce",
                "udp://two.test:1/announce",
                "https://private.test/announce.php?passkey=S3CRET",
                "udp://three.test:1/announce",
            ]
        );
        change(&mut r, "torrent_extra_trackers").set(true);
        assert_eq!(
            r.picked().torrent_extra_trackers,
            [
                "udp://one.test:1/announce",
                "https://private.test/announce.php?passkey=S3CRET",
                "udp://three.test:1/announce",
            ]
        );
    }

    /// Categories are the same category by their id; a pair list (Click'n'Load's sites) by its
    /// first value, its entry's state its value; the sounds by their place.
    #[test]
    fn list_entries_know_their_own() {
        let cat = |id: u32, name: &str, types: &str| crate::model::CustomCategory {
            id,
            name: name.into(),
            types: types.into(),
            sites: String::new(),
            folder: None,
        };
        let work = Settings {
            custom_categories: vec![cat(1, "Books", "EPUB"), cat(2, "Fonts", "TTF")],
            cnl_sites: vec![("a.test".into(), true), ("b.test".into(), true)],
            ..Default::default()
        };
        let mut home = Settings {
            custom_categories: vec![cat(1, "Books", "EPUB PDF"), cat(2, "Fonts", "TTF")],
            cnl_sites: vec![("a.test".into(), false), ("b.test".into(), true)],
            ..Default::default()
        };
        home.sounds[2] = (true, "/s/started.wav".into());
        let r = import(&work, &export(&home));
        let items = |key: &str| {
            r.changes
                .iter()
                .find(|c| c.key == key)
                .unwrap()
                .items
                .iter()
                .map(|i| (i.entry, i.name.clone(), i.now.clone(), i.new.clone()))
                .collect::<Vec<_>>()
        };
        let books = items("custom_categories");
        assert_eq!(books.len(), 1);
        assert_eq!((books[0].0, books[0].1.as_str()), (Entry::Changed, "Books"));
        assert!(books[0].3.contains("EPUB PDF"), "{books:?}");
        assert_eq!(
            items("cnl_sites"),
            [(
                Entry::Changed,
                "a.test".to_owned(),
                "Allowed".to_owned(),
                "Blocked".to_owned()
            )]
        );
        assert_eq!(
            items("sounds"),
            [(
                Entry::Changed,
                "Queue processing started".to_owned(),
                "Off".to_owned(),
                "On, /s/started.wav".to_owned()
            )]
        );
    }

    /// Apply says how many changes it makes: a list with some of its entries ticked counts
    /// once; none ticked, nothing to apply.
    #[test]
    fn apply_counts_the_changes_ticked() {
        let work = Settings {
            torrent_extra_trackers: vec!["udp://one.test:1/announce".into()],
            ..Default::default()
        };
        let home = Settings {
            max_connections: 16,
            speed_limit_kb: 750,
            seven_zip_path: "/opt/7zz".into(),
            torrent_extra_trackers: vec![
                "udp://two.test:1/announce".into(),
                "udp://three.test:1/announce".into(),
            ],
            ..Default::default()
        };
        let mut r = import(&work, &export(&home));
        assert_eq!((r.ticked(), r.applied()), (3, 4));
        let trackers = change(&mut r, "torrent_extra_trackers");
        assert_eq!(trackers.items.len(), 3);
        trackers.items[0].on = false;
        trackers.items[1].on = false;
        assert_eq!(r.ticked(), 3, "a list partly ticked counts");
        change(&mut r, "torrent_extra_trackers").items[2].on = false;
        assert_eq!(r.ticked(), 2);
        change(&mut r, "seven_zip_path").set(true);
        assert_eq!(r.ticked(), 3);
        r.set(0..r.changes.len(), false);
        assert_eq!(r.ticked(), 0);
    }

    /// The guard: no setting is changed by Apply unless its change is ticked. Every setting an
    /// export carries changes in the file; with none ticked Apply changes nothing, with one
    /// ticked only that one, and with all ticked it makes what the whole import makes.
    #[test]
    fn nothing_unticked_is_ever_applied() {
        let mut home = every_setting_filled();
        home.proxy_mode = 3;
        home.seven_zip_path = "/opt/7zz".into();
        home.ytdlp_config = true;
        home.max_connections = 3;
        let work = Settings::default();
        let mut r = import(&work, &export(&home));
        assert!(r.changes.len() > 10, "{}", r.changes.len());
        let all = 0..r.changes.len();
        r.set(all.clone(), false);
        assert!(
            differ(&work, &r.picked()).is_empty(),
            "{:?}",
            differ(&work, &r.picked())
        );
        for i in all.clone() {
            r.set(all.clone(), false);
            r.changes[i].set(true);
            let key = r.changes[i].key.clone();
            let changed = differ(&work, &r.picked());
            assert!(
                changed.iter().all(|k| *k == key),
                "{key} ticked alone, also changed: {changed:?}"
            );
            // And each entry of a list alone.
            for k in 0..r.changes[i].items.len() {
                r.changes[i].set(false);
                r.changes[i].items[k].on = true;
                let changed = differ(&work, &r.picked());
                assert!(
                    changed.iter().all(|c| *c == key),
                    "{key}[{k}] ticked alone, also changed: {changed:?}"
                );
            }
        }
        r.set(all, true);
        assert_eq!(object(&r.picked()), object(&r.settings));
    }
}
