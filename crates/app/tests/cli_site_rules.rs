//! The command line's downloads follow the app's site rules (#1778), read from the data folder:
//! each request carries the headers of the rule that names its own address, wherever a link
//! leads. Two lab servers on 127.0.0.1 stand for two sites, told apart by their ports.

use std::path::Path;
use std::process::{Command, Output};

use mdm_labserver::{Config, LabServer, LogEntry};

const APP: &str = env!("CARGO_BIN_EXE_misterdownloadmanager");

async fn lab() -> LabServer {
    LabServer::start(Config::default()).await.unwrap()
}

/// `path` on `from`, which leads to `to`.
fn leads(from: &LabServer, to: &str) -> String {
    let to: String = url::form_urlencoded::byte_serialize(to.as_bytes()).collect();
    from.url(&format!("/logged/redirect?to={to}"))
}

/// A data folder with a rule for `site` that sets every kind of header.
fn data_with_rule(site: &LabServer) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let settings = serde_json::json!({ "site_rules": [{
        "site": format!("127.0.0.1:{}", site.addr().port()),
        "user_agent": "Rule/1",
        "headers": [
            ["X-Rule", "1"],
            ["Referer", "https://rule.test/"],
            ["Cookie", "rule=1"],
            ["Authorization", "Bearer rule"],
        ],
    }]});
    std::fs::write(
        dir.path().join("downloads.json"),
        serde_json::json!({ "settings": settings }).to_string(),
    )
    .unwrap();
    dir
}

async fn get(url: String, data: &Path, extra: &[&str]) -> Output {
    let (data, extra) = (
        data.to_owned(),
        extra.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
    );
    tokio::task::spawn_blocking(move || {
        let out = tempfile::tempdir().unwrap();
        Command::new(APP)
            .arg(mdm_cli::FLAG)
            .args(["--json", "get", &url, "-c", "4", "-o"])
            .arg(out.path())
            .args(&extra)
            .env("MDM_DATA_DIR", &data)
            .env("NO_PROXY", "*")
            .output()
            .unwrap()
    })
    .await
    .unwrap()
}

/// What of the rule each request carried: User-Agent, X-Rule, Referer, Cookie, Authorization.
fn carried(e: &LogEntry) -> [bool; 5] {
    [
        e.user_agent.as_deref() == Some("Rule/1"),
        e.x_headers.iter().any(|(n, _)| n == "x-rule"),
        e.referer.as_deref() == Some("https://rule.test/"),
        e.cookie.as_deref().is_some_and(|c| c.contains("rule=1")),
        e.authorization.is_some(),
    ]
}

/// Every request `lab` got, by path, with what it carried; the requests must be there.
fn all_carried(lab: &LabServer, want: [bool; 5]) {
    let log: Vec<_> = lab
        .log()
        .iter()
        .map(|e| (e.path.clone(), carried(e)))
        .collect();
    assert!(!log.is_empty(), "nothing was asked");
    let wrong: Vec<_> = log.iter().filter(|(_, c)| *c != want).collect();
    assert!(wrong.is_empty(), "want {want:?}, got {wrong:?}");
}

fn ok(out: &Output) {
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The rule's site leads to another: its redirect and each of the file's connections.
#[tokio::test(flavor = "multi_thread")]
async fn a_link_that_leads_to_another_site() {
    let (ruled, other) = (lab().await, lab().await);
    let data = data_with_rule(&ruled);
    let url = leads(&ruled, &other.url("/gen/8M/f.bin?seed=5&rate=4M"));
    ok(&get(url, data.path(), &[]).await);
    all_carried(&ruled, [true; 5]);
    all_carried(&other, [false; 5]);
}

/// Another site leads to the rule's, and the rule's to another and back.
#[tokio::test(flavor = "multi_thread")]
async fn a_link_that_leads_to_the_rules_site() {
    let (ruled, other) = (lab().await, lab().await);
    let data = data_with_rule(&ruled);
    let file = ruled.url("/gen/8M/f.bin?seed=6&rate=4M");
    ok(&get(leads(&other, &file), data.path(), &[]).await);
    ok(&get(leads(&ruled, &leads(&other, &file)), data.path(), &[]).await);
    all_carried(&ruled, [true; 5]);
    all_carried(&other, [false; 5]);
}

/// What the command line gives comes before the rule's.
#[tokio::test(flavor = "multi_thread")]
async fn the_command_lines_own_come_first() {
    let ruled = lab().await;
    let data = data_with_rule(&ruled);
    let own = ["--user-agent", "Mine/1", "-r", "https://mine.test/"];
    ok(&get(ruled.url("/gen/1M/f.bin?seed=7"), data.path(), &own).await);
    all_carried(&ruled, [false, true, false, true, true]);
}
