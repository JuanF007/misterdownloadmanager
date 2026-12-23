//! The site rules' headers (`Options::rule_headers`): every request of a download carries those
//! for its own address, whatever way led there.

use std::time::Duration;

use mdm_engine::ruleheaders::RuleHeaders;
use mdm_engine::{Destination, Download, Options, Request};
use mdm_labserver::{Config, LabServer, LogEntry};
use reqwest::header::{HeaderMap, HeaderValue};

async fn lab() -> LabServer {
    LabServer::start(Config::default()).await.unwrap()
}

/// Every kind of header, for requests to `site`'s port on any scheme.
fn rule_for(site: &LabServer) -> RuleHeaders {
    let port = site.addr().port();
    RuleHeaders::new(move |url| {
        let mut h = HeaderMap::new();
        if url.port() == Some(port) {
            for (name, value) in [
                ("user-agent", "Rule/1"),
                ("x-rule", "1"),
                ("referer", "https://rule.test/"),
                ("cookie", "rule=1"),
                ("authorization", "Bearer rule"),
            ] {
                h.insert(name, HeaderValue::from_static(value));
            }
        }
        h
    })
}

fn opts(rules: RuleHeaders) -> Options {
    Options {
        rule_headers: Some(rules),
        retry_delay: Duration::from_millis(50),
        user_agent: "Own/1".into(),
        max_connections: 4,
        ..Options::default()
    }
}

fn enc(u: &str) -> String {
    url::form_urlencoded::byte_serialize(u.as_bytes()).collect()
}

/// User-Agent, X-Rule, Referer, Cookie, Authorization: which are the rule's.
fn carried(e: &LogEntry) -> [bool; 5] {
    [
        e.user_agent.as_deref() == Some("Rule/1"),
        e.x_headers.iter().any(|(n, _)| n == "x-rule"),
        e.referer.as_deref() == Some("https://rule.test/"),
        e.cookie.as_deref().is_some_and(|c| c.contains("rule=1")),
        e.authorization.is_some(),
    ]
}

async fn all_carried(lab: &LabServer, want: [bool; 5], what: &str) {
    lab.settled().await;
    for e in lab.log() {
        assert_eq!(carried(&e), want, "{what}: {e:?}");
    }
}

async fn download(url: &str, headers: HeaderMap, opts: Options) -> mdm_engine::Outcome {
    let dir = tempfile::tempdir().unwrap();
    let req = Request {
        url: url.parse().unwrap(),
        headers,
        dest: Destination::Dir(dir.path().to_owned()),
    };
    Download::start(req, opts).wait().await.expect("downloaded")
}

/// Every way through up to three addresses of two sites, one of them the rule's: by redirects
/// and by pages that lead on, on MDM's own connection and the browser-like one.
#[tokio::test]
async fn each_request_carries_the_headers_of_its_own_address() {
    let ways: &[bool] = if mdm_engine::browserlike::AVAILABLE {
        &[false, true]
    } else {
        &[false]
    };
    for browser_first in ways {
        for by in ["redirect", "redirect?code=307", "hop"] {
            // The browser-like connection follows redirects only.
            if *browser_first && by == "hop" {
                continue;
            }
            for path in 0..8u32 {
                let (ruled, other) = (lab().await, lab().await);
                let site = |i: u32| if path >> i & 1 == 1 { &ruled } else { &other };
                let mut url = site(0).url("/gen/2M/f.bin?seed=9");
                for i in 1..3 {
                    let sep = if by.contains('?') { '&' } else { '?' };
                    url = site(i).url(&format!("/logged/{by}{sep}to={}", enc(&url)));
                }
                let opts = Options {
                    browser_first: *browser_first,
                    ..opts(rule_for(&ruled))
                };
                let out = download(&url, HeaderMap::new(), opts).await;
                assert_eq!(out.size, 2 << 20);
                let what = format!("{by}, {path:03b}, browser {browser_first}");
                all_carried(&ruled, [true; 5], &what).await;
                all_carried(&other, [false; 5], &what).await;
                let asked = ruled.log().len() + other.log().len();
                assert!(asked >= 3, "{what}: {asked} requests");
            }
        }
    }
}

/// A link that expires while it downloads is renewed from the address it came from, and a
/// stopped download goes on: each request still carries its own address's.
#[tokio::test]
async fn a_renewed_link_and_a_resume() {
    for from_rule in [true, false] {
        let (ruled, other) = (lab().await, lab().await);
        let (first, last) = if from_rule {
            (&ruled, &other)
        } else {
            (&other, &ruled)
        };
        let file = last.url("/gen/6M/f.bin?seed=3&rate=1M");
        let url = first.url(&format!("/logged/redirect?uses=3&to={}", enc(&file)));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f.bin");
        let dl = Download::start(
            Request {
                url: url.parse().unwrap(),
                headers: HeaderMap::new(),
                dest: Destination::File(path.clone()),
            },
            opts(rule_for(&ruled)),
        );
        tokio::time::timeout(Duration::from_secs(20), async {
            while dl.snapshot().downloaded < 1 << 20 {
                // sleep-ok: a poll interval
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("some of it arrived");
        dl.cancel();
        let _ = dl.wait().await;
        let state = mdm_engine::state::state_path(&path);
        let before = first.log().len();
        Download::resume(state, HeaderMap::new(), opts(rule_for(&ruled)))
            .unwrap()
            .wait()
            .await
            .expect("resumed");
        assert!(
            first.log().len() > before,
            "the first address was asked again"
        );
        all_carried(&ruled, [true; 5], "renewed").await;
        all_carried(&other, [false; 5], "renewed").await;
    }
}

/// From https down to http, credentials stay behind, a rule's too; its other headers are still
/// for the addresses it names.
#[tokio::test]
async fn from_https_down_to_http() {
    let plain = lab().await;
    let secure = LabServer::start(Config {
        tls: true,
        ..Config::default()
    })
    .await
    .unwrap();
    let url = secure.url(&format!(
        "/logged/redirect?to={}",
        enc(&plain.url("/gen/2M/f.bin"))
    ));
    let opts = Options {
        extra_roots: vec![secure.ca_der().unwrap()],
        ..opts(rule_for(&plain))
    };
    download(&url, HeaderMap::new(), opts).await;
    all_carried(&secure, [false; 5], "https").await;
    all_carried(&plain, [true, true, true, false, false], "http").await;
}

/// The same where the only HTTPS address on the way is one no rule names, for a request without
/// the download's cookie jar (a ZIP's list of files).
#[tokio::test]
async fn through_https_and_down_to_http() {
    let (first, ruled) = (lab().await, lab().await);
    let secure = LabServer::start(Config {
        tls: true,
        ..Config::default()
    })
    .await
    .unwrap();
    let zip = ruled.url("/zip/files.zip");
    let then = secure.url(&format!("/logged/redirect?to={}", enc(&zip)));
    let url = first.url(&format!("/logged/redirect?to={}", enc(&then)));
    let opts = Options {
        extra_roots: vec![secure.ca_der().unwrap()],
        ..opts(rule_for(&ruled))
    };
    let listing =
        mdm_engine::remotezip::list(&url.parse().unwrap(), &HeaderMap::new(), &opts, None).await;
    assert!(!listing.expect("listed").entries.is_empty());
    all_carried(&first, [false; 5], "first").await;
    all_carried(&secure, [false; 5], "https").await;
    all_carried(&ruled, [true, true, true, false, false], "http").await;
    for lab in [&first, &secure, &ruled] {
        assert!(!lab.log().is_empty(), "each address was asked");
    }
}

/// A form's answer that redirects to its file: asked for with GET, without the form, as
/// browsers do, under a rule too.
#[tokio::test]
async fn a_form_becomes_a_get_where_browsers_make_it_one() {
    let ruled = lab().await;
    let mut headers = HeaderMap::new();
    headers.insert(
        "content-type",
        HeaderValue::from_static("application/x-www-form-urlencoded"),
    );
    let opts = Options {
        post: Some("token=abc".into()),
        ..opts(rule_for(&ruled))
    };
    let url = ruled.url("/form/2M/f.bin?see_other=1&seed=4");
    let out = download(&url, headers, opts).await;
    assert_eq!(out.size, 2 << 20);
    all_carried(&ruled, [true; 5], "form").await;
    let log = ruled.log();
    let asked: Vec<_> = log
        .iter()
        .map(|e| (e.method.as_str(), e.req_content_type.is_some()))
        .collect();
    assert_eq!(asked[0], ("POST", true));
    assert!(asked.len() > 1);
    assert!(asked[1..].iter().all(|a| *a == ("GET", false)), "{asked:?}");
}

/// More redirects than browsers follow stop at the same one with a rule as without.
#[tokio::test]
async fn too_many_redirects_stop() {
    let mut asked = Vec::new();
    for with_rule in [false, true] {
        let ruled = lab().await;
        let mut url = ruled.url("/gen/1K/f.bin");
        for _ in 0..25 {
            url = ruled.url(&format!("/logged/redirect?to={}", enc(&url)));
        }
        let mut o = opts(rule_for(&ruled));
        if !with_rule {
            o.rule_headers = None;
        }
        let dir = tempfile::tempdir().unwrap();
        let req = Request {
            url: url.parse().unwrap(),
            headers: HeaderMap::new(),
            dest: Destination::Dir(dir.path().to_owned()),
        };
        let e = Download::start(req, o).wait().await.unwrap_err();
        asked.push((ruled.log().len(), e.to_string()));
    }
    assert_eq!(asked[0].0, 21);
    assert!(asked[0].1.starts_with("too many redirects"), "{asked:?}");
    assert_eq!(asked[1], asked[0]);
}

/// The browser-like connection MDM's other parts ask on (a video's pieces) follows the rules the
/// same way: a cookie the site sets on the way goes beside the rule's, and neither to another.
#[tokio::test]
async fn the_connection_of_other_parts() {
    if !mdm_engine::browserlike::AVAILABLE {
        return;
    }
    static PORT: std::sync::OnceLock<u16> = std::sync::OnceLock::new();
    fn site(url: &url::Url) -> HeaderMap {
        let mut h = HeaderMap::new();
        if url.port() == PORT.get().copied() {
            h.insert("cookie", HeaderValue::from_static("rule=1"));
            h.insert("user-agent", HeaderValue::from_static("Rule/1"));
        }
        h
    }
    let (ruled, other) = (lab().await, lab().await);
    PORT.set(ruled.addr().port()).unwrap();
    let last = other.url("/gen/1K/f.bin");
    let then = ruled.url(&format!("/logged/redirect?to={}", enc(&last)));
    let url: url::Url = ruled
        .url(&format!("/jump?set=gate%3D1&to={}", enc(&then)))
        .parse()
        .unwrap();
    let o = Options {
        user_agent: "Own/1".into(),
        ..Options::default()
    };
    let own = HeaderMap::new();
    let c = mdm_engine::browserlike::Connection::new(&o, &url, &own).unwrap();
    let answer = c.get(url, own, site, &Default::default()).await.unwrap();
    assert_eq!(answer.status, 200);
    drop(answer);
    ruled.settled().await;
    other.settled().await;
    let sent: Vec<_> = ruled
        .log()
        .into_iter()
        .chain(other.log())
        .map(|e| (e.user_agent.unwrap_or_default(), e.cookie))
        .collect();
    let want = |agent: &str, cookie: Option<&str>| (agent.to_owned(), cookie.map(str::to_owned));
    assert_eq!(
        sent,
        [
            want("Rule/1", Some("rule=1")),
            want("Rule/1", Some("rule=1; gate=1")),
            want("Own/1", None),
        ]
    );
}

/// That connection gives them by the kind of connection, as a download's does.
#[tokio::test]
async fn the_connection_of_other_parts_follows_the_engines_rule() {
    if !mdm_engine::browserlike::AVAILABLE {
        return;
    }
    fn site(_: &url::Url) -> HeaderMap {
        [
            ("cookie", "rule=1"),
            ("authorization", "Bearer rule"),
            ("referer", "https://rule.test/"),
            ("user-agent", "Rule/1"),
            ("x-rule", "1"),
        ]
        .into_iter()
        .map(|(n, v)| (n.parse().unwrap(), HeaderValue::from_static(v)))
        .collect::<HeaderMap>()
    }
    let (first, last) = (lab().await, lab().await);
    let secure = LabServer::start(Config {
        tls: true,
        ..Config::default()
    })
    .await
    .unwrap();
    let then = secure.url(&format!(
        "/logged/redirect?to={}",
        enc(&last.url("/gen/1K/f.bin"))
    ));
    let url: url::Url = first
        .url(&format!("/logged/redirect?to={}", enc(&then)))
        .parse()
        .unwrap();
    let o = Options {
        extra_roots: vec![secure.ca_der().unwrap()],
        ..Options::default()
    };
    let own = HeaderMap::new();
    let c = mdm_engine::browserlike::Connection::new(&o, &url, &own).unwrap();
    let answer = c.get(url, own, site, &Default::default()).await.unwrap();
    assert_eq!(answer.status, 200);
    drop(answer);
    all_carried(&first, [true; 5], "http from the start").await;
    all_carried(&secure, [true; 5], "https").await;
    all_carried(&last, [true, true, true, false, false], "http after https").await;
    for lab in [&first, &secure, &last] {
        assert_eq!(lab.log().len(), 1);
    }
}
