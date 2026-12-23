//! The aria2 RPC (#2171) end to end: the real app, headless, with its own data and download
//! folders, its aria2 RPC on a free port of 127.0.0.1 (it listens nowhere else: a test copy is
//! held to 127.0.0.1, `MDM_LOOPBACK_ONLY`), downloads from the lab server (127.0.0.1 too), driven
//! with plain JSON-RPC over HTTP and a WebSocket as aria2's programs drive aria2: add, see it
//! finish, pause, unpause, remove, results cleared, a paused add kept with its GID across a
//! restart.

use std::io::BufRead;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use futures::{SinkExt, StreamExt};
use mdm_labserver::{Config, Faults, LabServer};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

const APP: &str = env!("CARGO_BIN_EXE_misterdownloadmanager");
const SECRET: &str = "integration-test-secret";
/// A deadlock breaker for waits on the app, never the time a check is about.
const STUCK: Duration = Duration::from_secs(120);

/// Held while a port is tried and while a program is started, never both at once. macOS can't
/// open a socket already closed to new programs (it is marked right after): an app started in
/// between by another test keeps [`free_port`]'s socket as long as it runs, and the app given
/// that port finds it used.
static PORT_OR_PROGRAM: Mutex<()> = Mutex::new(());

/// `command` started, no port being tried meanwhile ([`PORT_OR_PROGRAM`]).
fn spawn(command: &mut Command) -> std::io::Result<Child> {
    // A test that failed while it held this left nothing half-done.
    let _alone = PORT_OR_PROGRAM
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    command.spawn()
}

/// A port for the app's aria2 RPC: free a moment ago on 127.0.0.1, and below the ports every
/// system hands out by itself (Linux from 32768, Windows and macOS from 49152), to connections'
/// own ends and to a `bind` to port 0. A port from that range (as a bind to 127.0.0.1:0 gives)
/// could be taken by any connection on the computer between this check and the app's own bind,
/// and the app then never listened on it: it failed so on a GitHub runner, both tests' apps
/// downloading and connecting meanwhile.
fn free_port() -> u16 {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    // Apart for each process, so two runs at once (two checkouts) don't try the same ports.
    let base = std::process::id() % 600 * 20;
    for _ in 0..12_000 {
        let next = NEXT.fetch_add(1, Ordering::SeqCst);
        let port = u16::try_from(20_000 + (base + next) % 12_000).unwrap();
        let _alone = PORT_OR_PROGRAM
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }
    panic!("no free port from 20000 to 31999 on 127.0.0.1");
}

/// The app, headless, and its output line by line. Ended when dropped unless it quit: a check
/// that fails never leaves a headless MDM running.
struct Running {
    child: Child,
    lines: Receiver<String>,
    said: Vec<String>,
}

impl Running {
    /// `command` started with its output read on a thread of its own.
    fn start(mut command: Command) -> Self {
        let mut child = spawn(command.stdout(Stdio::piped())).unwrap();
        let out = child.stdout.take().unwrap();
        let (tx, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(out).lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Running {
            child,
            lines,
            said: Vec::new(),
        }
    }

    /// Waits until the app says where its aria2 RPC listens, which it says once it is bound:
    /// that address. Panics with the reason when it says it doesn't listen.
    fn listening(&mut self) -> String {
        loop {
            let line = match self.lines.recv_timeout(STUCK) {
                Ok(line) => line,
                Err(e) => panic!("nothing about the aria2 RPC ({e:?}): {:?}", self.said),
            };
            self.said.push(line.clone());
            if let Some(at) = line.strip_prefix("The aria2 RPC listens at: ") {
                return at.split_whitespace().next().unwrap().to_owned();
            }
            assert!(
                !line.contains("aria2 RPC could not start")
                    && !line.contains("used by another program: choose another with --aria2-port"),
                "{line}"
            );
        }
    }

    /// Save and quit (`/exit`, as the installer does), and wait for it: its whole output.
    fn quit(mut self, data: &Path) -> Vec<String> {
        let exit = spawn(
            Command::new(APP)
                .arg("/exit")
                .env("MDM_DATA_DIR", data)
                .env("MDM_OFFSCREEN", "1"),
        );
        let _ = exit.and_then(|mut e| e.wait());
        // Its output ends when it does.
        loop {
            match self.lines.recv_timeout(STUCK) {
                Ok(line) => self.said.push(line),
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => panic!("the app didn't quit: {:?}", self.said),
            }
        }
        self.child.wait().unwrap();
        std::mem::take(&mut self.said)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// The app, headless, on `data` and `downloads`, its aria2 RPC on `port`.
fn launch(data: &Path, downloads: &Path, port: u16) -> Running {
    let mut command = Command::new(APP);
    command
        .args(["--headless", "--data"])
        .arg(data)
        .arg("--downloads")
        .arg(downloads)
        .env("MDM_DATA_DIR", data)
        .env("MDM_REMOTE", "off")
        .env("MDM_LOOPBACK_ONLY", "1")
        .env("MDM_OFFSCREEN", "1")
        .env("MDM_ARIA2", "on")
        .env("MDM_ARIA2_PORT", port.to_string())
        .env("MDM_ARIA2_SECRET", SECRET);
    Running::start(command)
}

struct Rpc {
    url: String,
    http: reqwest::Client,
}

impl Rpc {
    async fn call(&self, method: &str, params: Value) -> Value {
        let mut p = vec![json!(format!("token:{SECRET}"))];
        if let Value::Array(a) = params {
            p.extend(a);
        }
        let body = json!({"jsonrpc": "2.0", "id": "it", "method": method, "params": p});
        let r: Value = self
            .http
            .post(&self.url)
            .body(body.to_string())
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        r
    }

    async fn ok(&self, method: &str, params: Value) -> Value {
        let r = self.call(method, params).await;
        assert!(r.get("error").is_none(), "{method}: {r}");
        r["result"].clone()
    }

    /// `gid`'s status, until `want` (at most `wait`).
    async fn status_until(&self, gid: &str, want: &str, wait: Duration) -> Value {
        let until = Instant::now() + wait;
        loop {
            let s = self.call("aria2.tellStatus", json!([gid])).await;
            if s["result"]["status"] == want {
                return s["result"].clone();
            }
            assert!(Instant::now() < until, "{gid} never {want}: {s}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// The notifications the WebSocket sent so far, waited for until `method` about `gid` came.
async fn told(ws: &mut Socket, seen: &mut Vec<(String, String)>, method: &str, gid: &str) {
    let until = Instant::now() + Duration::from_secs(60);
    while !seen.iter().any(|(m, g)| m == method && g == gid) {
        assert!(Instant::now() < until, "no {method} for {gid}: {seen:?}");
        if let Ok(Some(Ok(Message::Text(t)))) =
            tokio::time::timeout(Duration::from_secs(2), ws.next()).await
        {
            let v: Value = serde_json::from_str(t.as_str()).unwrap();
            if let (Some(m), Some(g)) = (v["method"].as_str(), v["params"][0]["gid"].as_str()) {
                seen.push((m.to_owned(), g.to_owned()));
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn aria2_programs_drive_mdm() {
    let lab = LabServer::start(Config {
        faults: Faults::parse("").unwrap(),
        ..Config::default()
    })
    .await
    .unwrap();
    let data = tempfile::tempdir().unwrap();
    let downloads = tempfile::tempdir().unwrap();
    let port = free_port();
    let mut app = launch(data.path(), downloads.path(), port);
    let url = tokio::task::block_in_place(|| app.listening());
    assert_eq!(url, format!("http://127.0.0.1:{port}/jsonrpc"));
    let rpc = Rpc {
        url,
        http: reqwest::Client::new(),
    };
    // It listens on 127.0.0.1 only.
    let opts = rpc.ok("aria2.getGlobalOption", json!([])).await;
    assert_eq!(opts["rpc-listen-all"], "false", "{opts}");

    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/jsonrpc"))
        .await
        .unwrap();
    let mut seen = Vec::new();
    // The WebSocket answers calls as HTTP does.
    ws.send(Message::text(
        json!({"jsonrpc":"2.0","id":"w","method":"aria2.getGlobalStat","params":[format!("token:{SECRET}")]})
            .to_string(),
    ))
    .await
    .unwrap();
    loop {
        let Some(Ok(Message::Text(t))) = ws.next().await else {
            panic!("the WebSocket closed");
        };
        let v: Value = serde_json::from_str(t.as_str()).unwrap();
        if v["id"] == "w" {
            assert!(v["result"]["numActive"].is_string(), "{v}");
            break;
        }
    }

    // A small file, named and placed by the program.
    let folder = downloads.path().join("from-aria2");
    let gid = rpc
        .ok(
            "aria2.addUri",
            json!([[lab.url("/gen/3M?seed=7")], {"dir": folder.to_string_lossy(), "out": "first.bin", "split": "4"}]),
        )
        .await;
    let gid = gid.as_str().unwrap().to_owned();
    told(&mut ws, &mut seen, "aria2.onDownloadComplete", &gid).await;
    let s = rpc
        .status_until(&gid, "complete", Duration::from_secs(60))
        .await;
    assert_eq!(s["totalLength"], (3u64 << 20).to_string());
    assert_eq!(s["completedLength"], (3u64 << 20).to_string());
    assert_eq!(s["errorCode"], "0");
    let file = folder.join("first.bin");
    assert_eq!(std::fs::metadata(&file).unwrap().len(), 3 << 20);
    assert_eq!(
        Path::new(s["files"][0]["path"].as_str().unwrap()),
        file.as_path()
    );
    let o = rpc.ok("aria2.getOption", json!([gid])).await;
    assert_eq!(o["split"], "4", "{o}");

    // A slow one: paused, unpaused, removed.
    let slow = rpc
        .ok(
            "aria2.addUri",
            json!([[lab.url("/gen/40M?seed=8&rate=300000")], {"out": "slow.bin"}]),
        )
        .await;
    let slow = slow.as_str().unwrap().to_owned();
    told(&mut ws, &mut seen, "aria2.onDownloadStart", &slow).await;
    let active = rpc.ok("aria2.tellActive", json!([["gid", "status"]])).await;
    assert!(
        active.as_array().unwrap().iter().any(|r| r["gid"] == slow),
        "{active}"
    );
    assert_eq!(rpc.ok("aria2.pause", json!([slow])).await, slow);
    rpc.status_until(&slow, "paused", Duration::from_secs(20))
        .await;
    told(&mut ws, &mut seen, "aria2.onDownloadPause", &slow).await;
    let waiting = rpc.ok("aria2.tellWaiting", json!([0, 100, ["gid"]])).await;
    assert!(
        waiting.as_array().unwrap().iter().any(|r| r["gid"] == slow),
        "{waiting}"
    );
    assert_eq!(rpc.ok("aria2.unpause", json!([slow])).await, slow);
    rpc.status_until(&slow, "active", Duration::from_secs(20))
        .await;
    assert_eq!(rpc.ok("aria2.remove", json!([slow])).await, slow);
    rpc.status_until(&slow, "removed", Duration::from_secs(20))
        .await;
    told(&mut ws, &mut seen, "aria2.onDownloadStop", &slow).await;
    let stopped = rpc
        .ok("aria2.tellStopped", json!([0, 100, ["gid", "status"]]))
        .await;
    assert!(
        stopped
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["gid"] == slow && r["status"] == "removed")
    );
    assert_eq!(
        rpc.ok("aria2.removeDownloadResult", json!([slow])).await,
        "OK"
    );
    assert_eq!(
        rpc.call("aria2.tellStatus", json!([slow])).await["error"]["code"],
        1
    );

    // A paused add keeps its GID (the program's own) across a restart.
    let kept = "0123456789abcdef";
    rpc.ok(
        "aria2.addUri",
        json!([[lab.url("/gen/1M?seed=9")], {"pause": "true", "gid": kept, "out": "later.bin"}]),
    )
    .await;
    rpc.status_until(kept, "paused", Duration::from_secs(10))
        .await;
    // Cleared results stay in MDM's list, and out of aria2's view.
    assert_eq!(rpc.ok("aria2.purgeDownloadResult", json!([])).await, "OK");
    assert_eq!(
        rpc.call("aria2.tellStatus", json!([gid])).await["error"]["code"],
        1
    );
    // A multicall, as AriaNg polls; the wrong secret in one of its calls.
    let m = rpc.call("system.multicall", json!([])).await;
    assert!(m.get("error").is_some());
    let body = json!({"jsonrpc":"2.0","id":"m","method":"system.multicall","params":[[
        {"methodName":"aria2.tellActive","params":[format!("token:{SECRET}")]},
        {"methodName":"aria2.getGlobalStat","params":["token:nope"]},
    ]]});
    let m: Value = rpc
        .http
        .post(&rpc.url)
        .body(body.to_string())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(m["result"][0][0].is_array(), "{m}");
    assert_eq!(m["result"][1]["message"], "Unauthorized");
    drop(ws);
    tokio::task::block_in_place(|| app.quit(data.path()));

    let mut app = launch(data.path(), downloads.path(), port);
    assert_eq!(tokio::task::block_in_place(|| app.listening()), rpc.url);
    let s = rpc
        .status_until(kept, "paused", Duration::from_secs(10))
        .await;
    assert!(
        s["files"][0]["path"]
            .as_str()
            .unwrap()
            .ends_with("later.bin"),
        "{s}"
    );
    // Still out of view after the restart: its result was cleared.
    assert_eq!(
        rpc.call("aria2.tellStatus", json!([gid])).await["error"]["code"],
        1
    );
    tokio::task::block_in_place(|| app.quit(data.path()));
    assert!(file.exists(), "a cleared result keeps its file");
}

/// Without `MDM_ARIA2_SECRET`, a headless run makes a secret and keeps it in the data folder's
/// `aria2-secret`, readable by its user only, and says where it is: its output, often kept in a
/// server's logs, never holds the secret itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_server_keeps_its_secret_out_of_its_output() {
    let data = tempfile::tempdir().unwrap();
    let downloads = tempfile::tempdir().unwrap();
    let port = free_port();
    let mut command = Command::new(APP);
    command
        .args(["--headless", "--data"])
        .arg(data.path())
        .arg("--downloads")
        .arg(downloads.path())
        .env("MDM_DATA_DIR", data.path())
        .env("MDM_REMOTE", "off")
        .env("MDM_LOOPBACK_ONLY", "1")
        .env("MDM_OFFSCREEN", "1")
        .env("MDM_ARIA2", "on")
        .env("MDM_ARIA2_PORT", port.to_string())
        .env_remove("MDM_ARIA2_SECRET");
    let mut app = Running::start(command);
    let url = tokio::task::block_in_place(|| app.listening());
    assert_eq!(url, format!("http://127.0.0.1:{port}/jsonrpc"));
    // Written before the RPC listens.
    let file = data.path().join("aria2-secret");
    let secret = std::fs::read_to_string(&file).unwrap();
    assert!(secret.len() >= 32, "a long secret");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    // It works with that secret.
    let body = json!({"jsonrpc":"2.0","id":1,"method":"aria2.getVersion","params":[format!("token:{secret}")]});
    let v: Value = reqwest::Client::new()
        .post(&url)
        .body(body.to_string())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(v["result"].is_object(), "{v}");
    let said = tokio::task::block_in_place(|| app.quit(data.path())).join("\n");
    assert!(said.contains("aria2-secret"), "{said}");
    assert!(!said.contains(&secret), "the secret was printed");
}

/// A `User-Agent` or a `Referer` given as a header is the one sent, whatever the option of its
/// name says, as aria2 sends them (#3278: a site's script gave the site's own User-Agent as a
/// header and the browser's as `user-agent`; MDM sent the browser's and the site answered 403).
/// The options alone are sent as they are.
#[tokio::test(flavor = "multi_thread")]
async fn a_header_wins_over_the_option_of_its_name() {
    let lab = LabServer::start(Config {
        faults: Faults::parse("").unwrap(),
        ..Config::default()
    })
    .await
    .unwrap();
    let data = tempfile::tempdir().unwrap();
    let downloads = tempfile::tempdir().unwrap();
    let mut app = launch(data.path(), downloads.path(), free_port());
    let rpc = Rpc {
        url: tokio::task::block_in_place(|| app.listening()),
        http: reqwest::Client::new(),
    };
    for (file, headers, sent) in [
        (
            "/gen/1M",
            json!(["User-Agent: Header/1", "Referer: http://header.example/"]),
            (Some("Header/1"), Some("http://header.example/")),
        ),
        (
            "/gen/2M",
            json!([]),
            (Some("Option/1"), Some("http://option.example/")),
        ),
    ] {
        let gid = rpc
            .ok(
                "aria2.addUri",
                json!([[lab.url(file)], {
                    "header": headers,
                    "user-agent": "Option/1",
                    "referer": "http://option.example/",
                }]),
            )
            .await;
        rpc.status_until(gid.as_str().unwrap(), "complete", Duration::from_secs(60))
            .await;
        // The lab server logs a response as it lets go of it, which can trail the download's end.
        tokio::time::timeout(STUCK, lab.settled()).await.unwrap();
        let asked: Vec<_> = lab.log().into_iter().filter(|e| e.path == file).collect();
        assert!(!asked.is_empty(), "{file} was never asked for");
        for e in asked {
            assert_eq!(
                (e.user_agent.as_deref(), e.referer.as_deref()),
                sent,
                "{file}"
            );
        }
    }
    tokio::task::block_in_place(|| app.quit(data.path()));
}
