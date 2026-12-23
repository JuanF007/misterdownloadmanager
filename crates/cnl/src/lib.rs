//! Click'n'Load 2 (#37): a link site's button posts its links to a small web server on this
//! computer, as JDownloader's page for web sites documents it
//! (<https://jdownloader.org/knowledge/wiki/glossary/cnl2>, read 2026-11-09):
//!
//! - The server listens on `127.0.0.1:9666`, this computer only.
//! - `POST /flash/addcrypted2` (form): `crypted`, the links (one a line) encrypted with
//!   AES-128-CBC, the key as IV too, in Base64; `jk`, a JavaScript function returning that key in
//!   hexadecimal (only its `return '…'` is read, no script is run); `passwords`, the archive
//!   passwords; `source`, the page; `package`, its name.
//! - `POST /flash/add`: `urls`, the links as they are ("plain CNL2"), with the same fields.
//!
//! The two checks that page documents aren't answered: `GET /jdcheck.js` is a script that sets a
//! variable named after JDownloader, and `GET /flash/` a page with its name in it. MDM doesn't
//! say it is another program, so a page that asks first sees no program here; one that posts
//! its form is taken (#486).
//!
//! Any web page can post to it, so what it takes is limited ([`MAX_BODY`], [`MAX_LINKS`],
//! [`POSTS_PER_MINUTE`] for each site) and only ever shown: the app asks once per site before a
//! package goes to Link grabber, where nothing is looked up or downloaded until the user acts on
//! it. The site is the one the browser names (`Origin`, else `Referer`), never one the page
//! names itself; links to this computer or its network are left out. Off unless the user turns
//! it on. The phone's browser (Android) opens no port: it hands what its own pages post to an
//! [`Intake`], under the same limits. (`/flash/addcrypted`, a DLC container, isn't taken: reading one needs a
//! key MDM can't use, #486.)

mod crypto;

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Bytes;
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, post};

use crypto::{aes_cbc_decrypt, base64};

/// The documented port.
pub const PORT: u16 = 9666;
/// The most a post may be: a page's few hundred links fit many times over.
pub const MAX_BODY: usize = 256 * 1024;
/// The most links one post may bring; a post with more is refused.
pub const MAX_LINKS: usize = 500;
/// The most passwords kept from a post, and the longest password or package name.
pub const MAX_PASSWORDS: usize = 10;
pub const MAX_TEXT: usize = 200;
/// Posts taken a minute from one site (pages that name none count as one); more are refused
/// until the minute is over, so a page that floods uses up only its own.
pub const POSTS_PER_MINUTE: usize = 10;
/// The most sites counted at once: a post from one more is refused until a counted site's
/// minute is over.
pub const SITES_COUNTED: usize = 100;

/// A set of links as a site packed them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Package {
    /// The site's name for it; empty when it gave none.
    pub name: String,
    /// The archive passwords that came with it (Link grabber's "Archive password").
    pub passwords: Vec<String>,
    pub links: Vec<String>,
}

/// What a page posted, and the site it came from: the host of the browser's `Origin` (without
/// that header, of its `Referer`), None when the browser names none. Only the browser's own
/// headers name the site a page is on; the form's fields (`source`) are the page's to choose,
/// and are never used for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub package: Package,
    pub site: Option<String>,
    /// From a private tab, as the phone's own browser says; a post to the [`Listener`] never
    /// says so.
    pub private: bool,
}

/// Called for each post taken, off the async threads: whether the app took it.
pub type OnFound = Arc<dyn Fn(Found) -> bool + Send + Sync>;

/// The key in `jk`'s `return '…'` (or `"…"`): 32 hexadecimal digits.
pub fn key_of(jk: &str) -> Option<[u8; 16]> {
    let after = &jk[jk.find("return")? + "return".len()..];
    let after = after.trim_start();
    let quote = after.chars().next().filter(|c| *c == '\'' || *c == '"')?;
    let hex = after[1..].split(quote).next()?.trim();
    if hex.len() != 32 {
        return None;
    }
    let mut key = [0u8; 16];
    for (k, pair) in key.iter_mut().zip(hex.as_bytes().chunks(2)) {
        *k = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(key)
}

/// `crypted` opened with `jk`'s key: its links.
pub fn decrypt(crypted: &str, jk: &str) -> Option<Vec<String>> {
    let key = key_of(jk)?;
    let data = base64(crypted)?;
    let plain = aes_cbc_decrypt(&key, &key, &data)?;
    Some(crypto::lines(&String::from_utf8_lossy(&plain)))
}

/// At most `max` characters of `s`, trimmed.
fn short(s: &str, max: usize) -> String {
    s.trim().chars().take(max).collect()
}

/// The passwords a form sent: one a line (or a single one), at most [`MAX_PASSWORDS`].
fn passwords(form: &HashMap<String, String>) -> Vec<String> {
    form.get("passwords")
        .map(|p| {
            p.lines()
                .map(|p| short(p, MAX_TEXT))
                .filter(|p| !p.is_empty())
                .take(MAX_PASSWORDS)
                .collect()
        })
        .unwrap_or_default()
}

fn form(body: &[u8]) -> HashMap<String, String> {
    url::form_urlencoded::parse(body).into_owned().collect()
}

/// A web address's host, lower case.
fn host(address: &str) -> Option<String> {
    url::Url::parse(address)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https"))
        .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
}

/// The site a post came from (see [`Found`]). An `Origin` that names no web site (`null`: a
/// sandboxed frame, a page that hides where it is) means no site, whatever the `Referer` says:
/// such a post is asked about every time.
fn site(headers: &HeaderMap) -> Option<String> {
    let header = |name| headers.get(name).map(|v| v.to_str().ok().and_then(host));
    match header(header::ORIGIN) {
        Some(origin) => origin,
        None => header(header::REFERER).flatten(),
    }
}

/// What a post is: its package, or why not (the answer's text).
fn read(path: &str, form: &HashMap<String, String>) -> Result<Package, &'static str> {
    let links = match path {
        "addcrypted2" => {
            let (Some(c), Some(jk)) = (form.get("crypted"), form.get("jk")) else {
                return Err("failed: crypted and jk are needed");
            };
            decrypt(c, jk).ok_or("failed: the links can't be read")?
        }
        "add" => crypto::lines(form.get("urls").map_or("", |u| u)),
        _ => return Err("failed: unknown"),
    };
    if links.is_empty() {
        return Err("failed: no links");
    }
    if links.len() > MAX_LINKS {
        return Err("failed: too many links");
    }
    Ok(Package {
        name: form
            .get("package")
            .map(|n| short(n, MAX_TEXT))
            .unwrap_or_default(),
        passwords: passwords(form),
        links,
    })
}

/// Each site's posts of the last minute, to keep them under [`POSTS_PER_MINUTE`] (None: the
/// pages that name no site, together).
#[derive(Default)]
struct Rate(Mutex<HashMap<Option<String>, VecDeque<Instant>>>);

impl Rate {
    /// One more post from `site` now, if its minute has room.
    fn take(&self, site: &Option<String>, now: Instant) -> bool {
        let mut sites = self.0.lock().unwrap();
        // What is older than a minute is forgotten, and a site with nothing left with it.
        sites.retain(|_, sent| {
            while sent
                .front()
                .is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(60))
            {
                sent.pop_front();
            }
            !sent.is_empty()
        });
        if !sites.contains_key(site) && sites.len() >= SITES_COUNTED {
            return false;
        }
        let sent = sites.entry(site.clone()).or_default();
        if sent.len() >= POSTS_PER_MINUTE {
            return false;
        }
        sent.push_back(now);
        true
    }
}

/// Why a post wasn't taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Its site's minute is full ([`POSTS_PER_MINUTE`]).
    TooMany,
    /// Longer than [`MAX_BODY`].
    TooLong,
    /// It holds no package MDM can read: the answer's text ("failed: no links").
    Unread(&'static str),
}

impl Refused {
    /// The answer the page gets.
    pub fn answer(self) -> &'static str {
        match self {
            Refused::TooMany => "failed: too many, try again in a minute",
            Refused::TooLong => "failed: too long",
            Refused::Unread(why) => why,
        }
    }
}

/// The site an `Origin` names (its host, lower case); None for one that names no web site
/// (`null`).
pub fn site_of(origin: &str) -> Option<String> {
    host(origin)
}

/// What reads the posts, whichever way they come ([`Listener`], or the phone's browser for its
/// own pages), and keeps each site to its share.
#[derive(Default)]
pub struct Intake(Rate);

impl Intake {
    /// A post to `/flash/<path>` (`add`, `addcrypted2`) from a page of `site`, the one the
    /// browser names. Every post counts toward its site's minute, whatever it holds.
    pub fn take(&self, path: &str, body: &[u8], site: Option<String>) -> Result<Found, Refused> {
        self.take_at(path, body, site, Instant::now())
    }

    fn take_at(
        &self,
        path: &str,
        body: &[u8],
        site: Option<String>,
        now: Instant,
    ) -> Result<Found, Refused> {
        if !self.0.take(&site, now) {
            tracing::info!("Click'n'Load: a post refused, too many this minute");
            return Err(Refused::TooMany);
        }
        if body.len() > MAX_BODY {
            return Err(Refused::TooLong);
        }
        let package = read(path, &form(body)).map_err(Refused::Unread)?;
        Ok(Found {
            package,
            site,
            private: false,
        })
    }
}

/// The server, while kept: dropping it stops listening.
pub struct Listener {
    task: tokio::task::JoinHandle<()>,
    pub addr: SocketAddr,
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Listener {
    /// Listen on `addr` (`127.0.0.1:9666`; tests: port 0) on `rt`. An error when it can't, such
    /// as the port being taken (JDownloader running): nothing listens then.
    pub fn start(
        rt: &tokio::runtime::Handle,
        addr: SocketAddr,
        on_found: OnFound,
    ) -> std::io::Result<Listener> {
        let std = std::net::TcpListener::bind(addr)?;
        std.set_nonblocking(true)?;
        let addr = std.local_addr()?;
        let _in = rt.enter();
        let listener = tokio::net::TcpListener::from_std(std)?;
        let app = router(on_found);
        let task = rt.spawn(async move {
            if let Err(e) = axum::serve(listener, app).await {
                tracing::warn!("Click'n'Load stopped: {e}");
            }
        });
        tracing::info!("Click'n'Load listening on {addr}");
        Ok(Listener { task, addr })
    }
}

fn router(on_found: OnFound) -> Router {
    let intake = Arc::new(Intake::default());
    let posted = move |path: &'static str| {
        let (on_found, intake) = (on_found.clone(), intake.clone());
        move |headers: HeaderMap, body: Bytes| {
            let (on_found, intake) = (on_found.clone(), intake.clone());
            async move {
                let found = match intake.take(path, &body, site(&headers)) {
                    Ok(found) => found,
                    Err(why @ Refused::TooMany) => {
                        return (StatusCode::TOO_MANY_REQUESTS, text(why.answer())).into_response();
                    }
                    Err(why) => return text(why.answer()),
                };
                let took = tokio::task::spawn_blocking(move || on_found(found))
                    .await
                    .unwrap_or(false);
                text(if took { "success" } else { "failed: not taken" })
            }
        }
    };
    Router::new()
        .route("/flash/add", post(posted("add")).options(other))
        .route(
            "/flash/addcrypted2",
            post(posted("addcrypted2")).options(other),
        )
        .fallback(any(other))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(axum::middleware::map_response(open_to_pages))
}

fn text(s: &str) -> Response {
    (
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        format!("{s}\r\n"),
    )
        .into_response()
}

/// A browser's preflight (CORS, Private Network Access) is allowed; anything else isn't here.
async fn other(method: Method) -> Response {
    if method == Method::OPTIONS {
        StatusCode::NO_CONTENT.into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

/// Pages from anywhere may post here (that is the point): the browser is told so, Chrome's
/// "private network" check included. What they post is limited, asked for per site, and only
/// ever shown, never looked up or started by itself.
async fn open_to_pages(mut r: Response) -> Response {
    let h = r.headers_mut();
    h.insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    h.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, OPTIONS"),
    );
    h.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("content-type"),
    );
    h.insert(
        "access-control-allow-private-network",
        HeaderValue::from_static("true"),
    );
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The documentation's own example: key "1234567890987654", two links.
    const DOC_JK: &str = "function f(){ return '31323334353637383930393837363534';}";

    fn doc_crypted() -> String {
        use base64::Engine;
        let links = "http://rapidshare.com/files/285626259/jDownloader.dmg\r\n\
                     http://rapidshare.com/files/285622259/jDownloader2.dmg";
        let key = *b"1234567890987654";
        base64::engine::general_purpose::STANDARD.encode(crate::crypto::aes_cbc_encrypt(
            &key,
            &key,
            links.as_bytes(),
        ))
    }

    #[test]
    fn the_documented_example_opens() {
        assert_eq!(key_of(DOC_JK), Some(*b"1234567890987654"));
        assert_eq!(
            key_of(r#"function f(){return "31323334353637383930393837363534"}"#),
            Some(*b"1234567890987654")
        );
        assert_eq!(key_of("function f(){ return x(); }"), None);
        // The page's example value, as published.
        assert_eq!(
            decrypt(
                "DRurBGEf2ntP7Z0WDkMP8e1ZeK7PswJGeBHCg4zEYXZSE3Qqxsbi5EF1KosgkKQ9SL8qOOUAI+eDPFypAtQS9A==",
                DOC_JK
            ),
            Some(vec![
                "http://rapidshare.com/files/285626259/jDownloader.dmg".to_owned()
            ])
        );
        assert_eq!(
            decrypt(&doc_crypted(), DOC_JK).unwrap(),
            vec![
                "http://rapidshare.com/files/285626259/jDownloader.dmg",
                "http://rapidshare.com/files/285622259/jDownloader2.dmg"
            ]
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_page_posts_its_links_to_the_listener() {
        let got: Arc<Mutex<Vec<Found>>> = Arc::default();
        let seen = got.clone();
        let l = Listener::start(
            &tokio::runtime::Handle::current(),
            "127.0.0.1:0".parse().unwrap(),
            Arc::new(move |f| {
                seen.lock().unwrap().push(f);
                true
            }),
        )
        .unwrap();
        let base = format!("http://{}", l.addr);
        let c = reqwest::Client::new();
        // The checks that would say "JDownloader is here" aren't answered (#486).
        for path in ["jdcheck.js", "flash/", "flash"] {
            let check = c.get(format!("{base}/{path}")).send().await.unwrap();
            assert_eq!(check.status(), StatusCode::NOT_FOUND, "{path}");
            assert_eq!(
                check
                    .headers()
                    .get("access-control-allow-private-network")
                    .unwrap(),
                "true"
            );
            assert!(!check.text().await.unwrap().contains("ownloader"));
        }
        // Chrome's Private Network Access preflight: answered, with the page's headers.
        let pre = c
            .request(reqwest::Method::OPTIONS, format!("{base}/flash/add"))
            .header("access-control-request-method", "POST")
            .header("access-control-request-private-network", "true")
            .send()
            .await
            .unwrap();
        assert_eq!(pre.status(), StatusCode::NO_CONTENT);
        assert_eq!(
            pre.headers().get("access-control-allow-origin").unwrap(),
            "*"
        );
        assert_eq!(
            pre.headers()
                .get("access-control-allow-private-network")
                .unwrap(),
            "true"
        );
        let post = |path: &str, form: Vec<(&str, String)>| {
            let req = c.post(format!("{base}/flash/{path}")).body(
                url::form_urlencoded::Serializer::new(String::new())
                    .extend_pairs(form)
                    .finish(),
            );
            async move {
                req.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                    .send()
                    .await
                    .unwrap()
                    .text()
                    .await
                    .unwrap()
            }
        };
        assert_eq!(
            post(
                "addcrypted2",
                vec![
                    ("package", "  Holiday  ".into()),
                    ("crypted", doc_crypted()),
                    ("jk", DOC_JK.into()),
                    ("passwords", "myPassword".into()),
                    ("source", "http://jdownloader.org/spielwiese".into()),
                ]
            )
            .await,
            "success\r\n"
        );
        assert_eq!(
            post(
                "add",
                vec![(
                    "urls",
                    "https://a.example/1.zip\nhttps://a.example/2.zip".into()
                )]
            )
            .await,
            "success\r\n"
        );
        assert_eq!(
            post("addcrypted2", vec![("crypted", "AAAA".into())]).await,
            "failed: crypted and jk are needed\r\n"
        );
        let got = got.lock().unwrap().clone();
        assert_eq!(
            got[0],
            Found {
                package: Package {
                    name: "Holiday".into(),
                    passwords: vec!["myPassword".into()],
                    links: vec![
                        "http://rapidshare.com/files/285626259/jDownloader.dmg".into(),
                        "http://rapidshare.com/files/285622259/jDownloader2.dmg".into(),
                    ],
                },
                // No browser headers here: no site, whatever the form's source says.
                site: None,
                private: false,
            }
        );
        assert_eq!(got.len(), 2);
        // A DLC container isn't taken (#486).
        assert_eq!(post("addcrypted", vec![("crypted", "x".into())]).await, "");
        drop(l);
    }

    #[test]
    fn a_taken_port_says_so() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let first = Listener::start(
            rt.handle(),
            "127.0.0.1:0".parse().unwrap(),
            Arc::new(|_| true),
        )
        .unwrap();
        assert!(Listener::start(rt.handle(), first.addr, Arc::new(|_| true)).is_err());
    }

    #[test]
    fn only_the_browser_names_the_site() {
        // No header: no site (the form's `source` is the page's to write, and isn't read).
        let mut h = HeaderMap::new();
        assert_eq!(site(&h), None);
        h.insert(
            header::REFERER,
            "https://Page.Example/list".parse().unwrap(),
        );
        assert_eq!(site(&h).as_deref(), Some("page.example"));
        h.insert(header::ORIGIN, "https://links.example".parse().unwrap());
        assert_eq!(site(&h).as_deref(), Some("links.example"));
        // A sandboxed frame's, or a no-referrer post's, "null" origin: no site, even with a
        // Referer beside it.
        h.insert(header::ORIGIN, "null".parse().unwrap());
        assert_eq!(site(&h), None);
        h.remove(header::REFERER);
        assert_eq!(site(&h), None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_page_cant_pose_as_a_site_through_the_form() {
        let got = Arc::new(Mutex::new(Vec::new()));
        let seen = got.clone();
        let l = Listener::start(
            &tokio::runtime::Handle::current(),
            "127.0.0.1:0".parse().unwrap(),
            Arc::new(move |f: Found| {
                seen.lock().unwrap().push(f.site);
                true
            }),
        )
        .unwrap();
        let c = reqwest::Client::new();
        let body = "urls=https%3A%2F%2Fa.example%2F1&source=https%3A%2F%2Fallowed.example%2F";
        let send = |origin: Option<&str>| {
            let mut r = c
                .post(format!("http://{}/flash/add", l.addr))
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(body);
            if let Some(o) = origin {
                r = r.header(header::ORIGIN, o);
            }
            r.send()
        };
        // As a no-cors post with no referrer, or a sandboxed frame, sends it; then with no
        // header at all; then as the site itself.
        send(Some("null")).await.unwrap();
        send(None).await.unwrap();
        send(Some("https://allowed.example")).await.unwrap();
        assert_eq!(
            *got.lock().unwrap(),
            vec![None, None, Some("allowed.example".to_owned())]
        );
    }

    #[test]
    fn posts_are_capped() {
        let many: String = (0..=MAX_LINKS)
            .map(|i| format!("https://a.example/{i}\n"))
            .collect();
        let f = |pairs: &[(&str, &str)]| -> HashMap<String, String> {
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        assert_eq!(
            read("add", &f(&[("urls", &many)])),
            Err("failed: too many links")
        );
        let pws: String = (0..20).map(|i| format!("pw{i}\n")).collect();
        let long = "n".repeat(1000);
        let p = read(
            "add",
            &f(&[
                ("urls", "https://a.example/1"),
                ("passwords", &pws),
                ("package", &long),
            ]),
        )
        .unwrap();
        assert_eq!(p.passwords.len(), MAX_PASSWORDS);
        assert_eq!(p.name.chars().count(), MAX_TEXT);
        assert_eq!(read("addcrypted", &f(&[])), Err("failed: unknown"));
    }

    /// The phone's way in: no server, the same reading, limits and naming of the site.
    #[test]
    fn a_page_of_the_phones_browser_hands_its_links_over() {
        let form = |pairs: &[(&str, &str)]| {
            url::form_urlencoded::Serializer::new(String::new())
                .extend_pairs(pairs)
                .finish()
        };
        let links = Intake::default();
        let site = || site_of("https://Links.Example:8443");
        let sealed = doc_crypted();
        let found = links
            .take(
                "addcrypted2",
                form(&[
                    ("package", "Holiday"),
                    ("crypted", &sealed),
                    ("jk", DOC_JK),
                    ("passwords", "pw"),
                    ("source", "https://allowed.example/"),
                ])
                .as_bytes(),
                site(),
            )
            .unwrap();
        assert_eq!(found.site.as_deref(), Some("links.example"));
        assert_eq!(found.package.name, "Holiday");
        assert_eq!(found.package.passwords, vec!["pw"]);
        assert_eq!(found.package.links.len(), 2);
        let plain = form(&[(
            "urls",
            "https://a.example/1\r\nhttp://192.168.1.1/x\r\nftp://a.example/2",
        )]);
        let found = links.take("add", plain.as_bytes(), site()).unwrap();
        assert_eq!(
            found.package.links,
            vec!["https://a.example/1", "ftp://a.example/2"]
        );
        // Bad input, each with its answer.
        for (path, body, why) in [
            ("add", "", "failed: no links"),
            ("add", "urls=nothing", "failed: no links"),
            (
                "addcrypted2",
                "crypted=AAAA",
                "failed: crypted and jk are needed",
            ),
            (
                "addcrypted2",
                "crypted=%25%25&jk=return+'31323334353637383930393837363534'",
                "failed: the links can't be read",
            ),
            ("addcrypted", "crypted=x", "failed: unknown"),
        ] {
            assert_eq!(
                links.take(path, body.as_bytes(), site()),
                Err(Refused::Unread(why)),
                "{path} {body}"
            );
        }
        // Too long: at the limit it is read, one byte over it isn't.
        let long = |n: usize| {
            let start = "urls=https%3A%2F%2Fa.example%2F1&pad=";
            format!("{start}{}", "a".repeat(n - start.len()))
        };
        let other = || site_of("https://other.example");
        assert!(
            links
                .take("add", long(MAX_BODY).as_bytes(), other())
                .is_ok()
        );
        assert_eq!(
            links.take("add", long(MAX_BODY + 1).as_bytes(), other()),
            Err(Refused::TooLong)
        );
        // An origin that names no web site is no site.
        for origin in ["null", "", "file://", "about:blank", "content://x"] {
            assert_eq!(site_of(origin), None, "{origin}");
        }
    }

    #[test]
    fn a_page_of_the_phones_browser_keeps_to_its_sites_share() {
        let links = Intake::default();
        let (a, b) = (site_of("https://a.example"), site_of("https://b.example"));
        let body = b"urls=https%3A%2F%2Ff.example%2F1";
        let t = Instant::now();
        for i in 0..POSTS_PER_MINUTE {
            // What can't be read counts too.
            let body: &[u8] = if i % 2 == 0 { body } else { b"" };
            let _ = links.take_at("add", body, a.clone(), t);
        }
        assert_eq!(
            links.take_at("add", body, a.clone(), t),
            Err(Refused::TooMany)
        );
        assert!(links.take_at("add", body, b, t).is_ok());
        let later = t + Duration::from_secs(61);
        assert!(links.take_at("add", body, a, later).is_ok());
    }

    #[test]
    fn ten_posts_a_minute_for_each_site() {
        let rate = Rate::default();
        let t = Instant::now();
        let (a, b, none) = (
            Some("a.example".to_owned()),
            Some("b.example".to_owned()),
            None,
        );
        for _ in 0..POSTS_PER_MINUTE {
            assert!(rate.take(&a, t));
        }
        // a's minute is full; b's, and the unnamed pages', aren't.
        assert!(!rate.take(&a, t + Duration::from_secs(30)));
        assert!(rate.take(&b, t + Duration::from_secs(30)));
        assert!(rate.take(&none, t + Duration::from_secs(30)));
        assert!(rate.take(&a, t + Duration::from_secs(61)));
        // No more sites counted than SITES_COUNTED: one more waits for a minute to pass.
        let rate = Rate::default();
        for i in 0..SITES_COUNTED {
            assert!(rate.take(&Some(format!("s{i}.example")), t));
        }
        assert!(!rate.take(&Some("one-more.example".to_owned()), t));
        assert!(rate.take(&Some("s0.example".to_owned()), t));
        assert!(rate.take(
            &Some("one-more.example".to_owned()),
            t + Duration::from_secs(61)
        ));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_flood_is_refused_and_a_big_post_too() {
        let n = Arc::new(Mutex::new(0usize));
        let seen = n.clone();
        let l = Listener::start(
            &tokio::runtime::Handle::current(),
            "127.0.0.1:0".parse().unwrap(),
            Arc::new(move |_| {
                *seen.lock().unwrap() += 1;
                true
            }),
        )
        .unwrap();
        let c = reqwest::Client::new();
        let url = format!("http://{}/flash/add", l.addr);
        let send = |body: String| {
            c.post(&url)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header(header::ORIGIN, "https://flood.example")
                .body(body)
                .send()
        };
        let mut refused = 0;
        for i in 0..POSTS_PER_MINUTE + 5 {
            let r = send(format!("urls=https%3A%2F%2Fa.example%2F{i}"))
                .await
                .unwrap();
            if r.status() == StatusCode::TOO_MANY_REQUESTS {
                refused += 1;
            }
        }
        assert_eq!((*n.lock().unwrap(), refused), (POSTS_PER_MINUTE, 5));
        // Posts that can't be read count toward their site's minute as well.
        let from_other = |body: &'static str| {
            c.post(&url)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header(header::ORIGIN, "https://other.example")
                .body(body)
                .send()
        };
        for _ in 0..POSTS_PER_MINUTE {
            assert_eq!(
                from_other("urls=").await.unwrap().text().await.unwrap(),
                "failed: no links\r\n"
            );
        }
        assert_eq!(
            from_other("urls=https%3A%2F%2Fa.example%2Fz")
                .await
                .unwrap()
                .status(),
            StatusCode::TOO_MANY_REQUESTS
        );
        assert_eq!(*n.lock().unwrap(), POSTS_PER_MINUTE);
        let big = format!("urls={}", "a".repeat(MAX_BODY + 1));
        assert_eq!(
            send(big).await.unwrap().status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
    }
}
