//! A download another app on the phone hands MDM (#2173): a browser whose downloads the user gives
//! to another app, or any app that knows how to ask (`HandedDownload.kt` reads the intent,
//! docs/android.md says what may come with it). It opens Add a link's sheet, filled in, and
//! nothing starts before the answer.
//!
//! Any app may send one, so everything in it is a stranger's: a web address only, each part
//! within its size, a header's value on one line, the name a plain file name. What came is logged
//! by kind, never by value.

use serde::Deserialize;

/// The longest of each part taken, in bytes: a longer address is refused, any other longer part
/// left out. Browsers and servers stop well before these.
const MAX_ADDRESS: usize = 32 * 1024;
const MAX_NAME: usize = 1024;
const MAX_REFERER: usize = 8 * 1024;
const MAX_USER_AGENT: usize = 1024;
const MAX_COOKIES: usize = 32 * 1024;

/// What `HandedDownload.kt` read from the intent, as it came.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Handed {
    /// The file's address, or the shared text that holds it (`shared`).
    address: String,
    shared: bool,
    name: Option<String>,
    referer: Option<String>,
    user_agent: Option<String>,
    cookies: Option<String>,
}

/// `s` when it can be a header's value: on one line, not blank, at most `max` bytes.
fn header(s: Option<String>, max: usize) -> Option<String> {
    s.filter(|v| v.len() <= max && !v.trim().is_empty() && !v.chars().any(char::is_control))
}

/// Whether `address` is a web address with a host.
fn is_web(address: &str) -> bool {
    url::Url::parse(address).is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.has_host())
}

impl Handed {
    /// The command that opens the sheet for it; None when its address isn't one MDM takes here.
    fn command(self) -> Option<mdm_ipc::Command> {
        let address = self.address.trim();
        if address.len() > MAX_ADDRESS || address.chars().any(char::is_control) || !is_web(address)
        {
            return None;
        }
        let referer = header(self.referer, MAX_REFERER).filter(|r| is_web(r));
        Some(mdm_ipc::Command {
            url: Some(address.to_owned()),
            name: self
                .name
                .filter(|n| n.len() <= MAX_NAME)
                .and_then(|n| mdm_engine::naming::single_file_name(&n)),
            page_url: referer.clone(),
            referer,
            user_agent: header(self.user_agent, MAX_USER_AGENT),
            cookies: header(self.cookies, MAX_COOKIES),
            ask_first: true,
            ..Default::default()
        })
    }
}

/// A download another app handed over ([`Handed`] as JSON), to its sheet. A shared text that
/// isn't one web address goes the way of every shared text ([`super::links_given`]).
pub fn given(json: &str) {
    let mut handed: Handed = match serde_json::from_str(json) {
        Ok(h) => h,
        // Its place only: serde's own message may quote what it read.
        Err(e) => {
            tracing::warn!(
                "another app's download can't be read (column {})",
                e.column()
            );
            return;
        }
    };
    if handed.shared {
        let mut links = super::links_in(&handed.address);
        if links.len() != 1 || !is_web(&links[0]) {
            super::links_given(&handed.address);
            return;
        }
        handed.address = links.remove(0);
    }
    let Some(cmd) = handed.command() else {
        tracing::warn!("another app's download: no web address MDM takes, not added");
        return;
    };
    let came: Vec<&str> = [
        ("a name", cmd.name.is_some()),
        ("a Referer", cmd.referer.is_some()),
        ("a User-Agent", cmd.user_agent.is_some()),
        ("cookies", cmd.cookies.is_some()),
    ]
    .into_iter()
    .filter_map(|(what, there)| there.then_some(what))
    .collect();
    tracing::info!("another app's download: asked about, with {came:?}");
    super::hand(cmd);
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "https://files.example/get?id=1";

    fn read(json: serde_json::Value) -> Option<mdm_ipc::Command> {
        serde_json::from_value::<Handed>(json).unwrap().command()
    }

    #[test]
    fn a_whole_download_is_asked_about_with_all_it_came_with() {
        let cmd = read(serde_json::json!({
            "address": FILE, "name": "report 2026.pdf", "referer": "https://files.example/list",
            "user_agent": "Mozilla/5.0 (Linux; Android 16)", "cookies": "sid=1; a=2",
        }))
        .unwrap();
        assert_eq!(cmd.url.as_deref(), Some(FILE));
        assert_eq!(cmd.name.as_deref(), Some("report 2026.pdf"));
        assert_eq!(cmd.referer.as_deref(), Some("https://files.example/list"));
        assert_eq!(cmd.page_url, cmd.referer);
        assert_eq!(
            cmd.user_agent.as_deref(),
            Some("Mozilla/5.0 (Linux; Android 16)")
        );
        assert_eq!(cmd.cookies.as_deref(), Some("sid=1; a=2"));
        assert!(cmd.ask_first && !cmd.silent && !cmd.later && !cmd.browser_handoff);
    }

    #[test]
    fn missing_and_blank_parts_are_left_out() {
        for json in [
            serde_json::json!({ "address": FILE }),
            serde_json::json!({ "address": FILE, "name": " ", "referer": "", "user_agent": " ", "cookies": "" }),
            serde_json::json!({ "address": FILE, "name": null, "referer": null, "user_agent": null, "cookies": null }),
        ] {
            let cmd = read(json).unwrap();
            assert!(cmd.name.is_none() && cmd.referer.is_none());
            assert!(cmd.user_agent.is_none() && cmd.cookies.is_none());
            assert!(cmd.ask_first);
        }
    }

    #[test]
    fn web_addresses_only() {
        for address in [
            "",
            "files.example/a.zip",
            "http://",
            "ftp://files.example/a.zip",
            "file:///sdcard/a.zip",
            "content://files.example/1",
            "javascript:alert(1)",
            "data:text/plain,a",
            "intent://files.example/#Intent;end",
            "magnet:?xt=urn:btih:abc",
            "https://files.example/a\r\nCookie: b",
        ] {
            assert!(
                read(serde_json::json!({ "address": address })).is_none(),
                "{address:?}"
            );
        }
        assert!(read(serde_json::json!({ "address": "HTTP://Files.Example/a.zip" })).is_some());
    }

    #[test]
    fn each_part_up_to_its_size() {
        let long = |start: &str, n: usize| format!("{start}{}", "a".repeat(n - start.len()));
        let at = |address, name, referer, agent, cookies| {
            read(serde_json::json!({
                "address": long("https://f.example/", address), "name": long("", name),
                "referer": long("https://f.example/", referer), "user_agent": long("", agent),
                "cookies": long("a=", cookies),
            }))
        };
        let most = at(
            MAX_ADDRESS,
            MAX_NAME,
            MAX_REFERER,
            MAX_USER_AGENT,
            MAX_COOKIES,
        )
        .unwrap();
        assert!(most.name.is_some() && most.referer.is_some());
        assert!(most.user_agent.is_some() && most.cookies.is_some());
        let over = at(
            MAX_ADDRESS,
            MAX_NAME + 1,
            MAX_REFERER + 1,
            MAX_USER_AGENT + 1,
            MAX_COOKIES + 1,
        )
        .unwrap();
        assert!(over.name.is_none() && over.referer.is_none());
        assert!(over.user_agent.is_none() && over.cookies.is_none());
        assert!(at(MAX_ADDRESS + 1, 1, 100, 1, 10).is_none());
    }

    #[test]
    fn a_header_with_a_line_break_is_dropped() {
        for end in ["\r\nX-Other: 1", "\n", "\r", "\0", "\u{85}"] {
            let cmd = read(serde_json::json!({
                "address": FILE, "referer": format!("https://files.example/{end}"),
                "user_agent": format!("Browser/1{end}"), "cookies": format!("sid=1{end}"),
            }))
            .unwrap();
            assert!(cmd.referer.is_none(), "{end:?}");
            assert!(cmd.user_agent.is_none(), "{end:?}");
            assert!(cmd.cookies.is_none(), "{end:?}");
        }
    }

    #[test]
    fn a_referer_is_a_web_address() {
        for referer in [
            "android-app://com.example.browser",
            "files.example",
            "file:///a",
        ] {
            let cmd = read(serde_json::json!({ "address": FILE, "referer": referer })).unwrap();
            assert!(
                cmd.referer.is_none() && cmd.page_url.is_none(),
                "{referer:?}"
            );
        }
    }

    #[test]
    fn a_name_is_a_plain_file_name() {
        for (given, name) in [
            ("../../databases/list.db", Some("list.db")),
            ("/sdcard/Download/a.zip", Some("a.zip")),
            ("C:\\files\\a.zip", Some("a.zip")),
            ("a\nb.zip", Some("a_b.zip")),
            ("invoice\u{202E}fdp.exe", Some("invoicefdp.exe")),
            ("..", None),
            ("folder/", None),
        ] {
            let cmd = read(serde_json::json!({ "address": FILE, "name": given })).unwrap();
            assert_eq!(cmd.name.as_deref(), name, "{given:?}");
        }
    }
}
