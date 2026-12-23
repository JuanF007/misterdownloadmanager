//! The headers a site rule adds to a download's requests (Options → Connection → Site rules,
//! #1778): asked for each address as a request goes there, a redirect's too, and kept apart from
//! the download's own headers (`Request::headers`), so each request carries what the rules say
//! for its own address.

use std::sync::Arc;

use reqwest::header::{self, HeaderMap, HeaderName, HeaderValue};
use url::Url;

use crate::cookies::CookieJar;

/// What the site rules add to a request, by its address (`Options::rule_headers`). A User-Agent
/// among the headers is sent there in place of the download's.
#[derive(Clone)]
pub struct RuleHeaders {
    at: Arc<dyn Fn(&Url) -> HeaderMap + Send + Sync>,
    /// The user's own choices for this download, which come before the rules' of their names.
    chosen: Vec<HeaderName>,
}

/// Never the headers: they can be credentials.
impl std::fmt::Debug for RuleHeaders {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuleHeaders")
            .field("chosen", &self.chosen)
            .finish_non_exhaustive()
    }
}

impl RuleHeaders {
    /// `at` gives the headers the rules add to a request to an address.
    pub fn new(at: impl Fn(&Url) -> HeaderMap + Send + Sync + 'static) -> RuleHeaders {
        RuleHeaders {
            at: Arc::new(at),
            chosen: Vec::new(),
        }
    }

    /// The user chose this download's own `name`: no rule's replaces it.
    pub fn keep_own(&mut self, name: HeaderName) {
        if !self.chosen.contains(&name) {
            self.chosen.push(name);
        }
    }

    /// What the rules add to a request to `url` whose own headers are `own`. A header of the
    /// user's choice comes first where the request still carries it; the User-Agent, which the
    /// options may hold instead, always.
    pub(crate) fn at(&self, url: &Url, own: &HeaderMap) -> HeaderMap {
        let mut add = (self.at)(url);
        for name in &self.chosen {
            if *name == header::USER_AGENT || own.contains_key(name) {
                add.remove(name);
            }
        }
        add
    }

    /// The User-Agent the rules give requests to `url`, unless the user chose another.
    pub fn agent_at(&self, url: &Url) -> Option<HeaderValue> {
        self.at(url, &HeaderMap::new()).remove(header::USER_AGENT)
    }

    /// Whether the rules add anything at either end of a redirect: such a redirect is followed
    /// by hand, its next request made with the headers of its own address.
    pub(crate) fn touch(&self, from: &Url, to: &Url) -> bool {
        !(self.at)(from).is_empty() || !(self.at)(to).is_empty()
    }
}

/// A request to `url` about to go with `own` headers: those headers with the rules' for `url`.
/// The cookies go through the download's jar (`CookieJar::ready`); a rule's Cookie takes the
/// place of the own one, beside the jar's. `secure`: as in [`split`].
pub(crate) fn dress(
    rules: Option<&RuleHeaders>,
    url: &Url,
    own: &HeaderMap,
    jar: Option<&CookieJar>,
    secure: bool,
) -> HeaderMap {
    let (mut out, ruled) = split(rules, url, own, jar, secure);
    if let Some(jar) = jar {
        jar.ready(url, &mut out, false);
    }
    put(ruled, url, &mut out, jar);
    out
}

/// What the rules add (`ruled`) to a request to `url`, as it goes on that kind of connection.
/// `secure`: this request, or an earlier one it was redirected from, went over HTTPS. As
/// everywhere in MDM, credentials then don't go over plain HTTP, a rule's neither. Its other
/// headers do, and so does everything where the way was plain HTTP from its start.
pub fn for_connection(mut ruled: HeaderMap, url: &Url, secure: bool) -> HeaderMap {
    if secure && url.scheme() != "https" {
        crate::download::drop_credentials(&mut ruled);
    }
    ruled
}

/// The first half of [`dress`], before the request's cookies are looked at: its own headers,
/// without a Cookie a rule replaces, and what the rules add ([`put`] puts it on).
/// `secure`: as in [`for_connection`].
pub(crate) fn split(
    rules: Option<&RuleHeaders>,
    url: &Url,
    own: &HeaderMap,
    jar: Option<&CookieJar>,
    secure: bool,
) -> (HeaderMap, HeaderMap) {
    let mut own = own.clone();
    let ruled = rules.map(|r| r.at(url, &own)).unwrap_or_default();
    let secure = secure || jar.is_some_and(CookieJar::went_secure);
    let ruled = for_connection(ruled, url, secure);
    if ruled.contains_key(header::COOKIE) {
        own.remove(header::COOKIE);
    }
    (own, ruled)
}

/// Puts what the rules add (`split`) on a request to `url`. A rule's Cookie goes with the jar's,
/// a server's newer value first, and is never given to the jar, which would send it to every
/// port and path of the host.
pub(crate) fn put(ruled: HeaderMap, url: &Url, out: &mut HeaderMap, jar: Option<&CookieJar>) {
    for (name, value) in &ruled {
        out.insert(name, value.clone());
    }
    let Some(kept) = ruled.get(header::COOKIE).and_then(|_| jar?.header_for(url)) else {
        return;
    };
    let text = |v: &HeaderValue| String::from_utf8_lossy(v.as_bytes()).into_owned();
    let name = |c: &str| c.split('=').next().unwrap_or_default().trim().to_owned();
    let kept = text(&kept);
    let known: Vec<String> = kept.split(';').map(name).collect();
    let rule = text(&ruled[header::COOKIE]);
    let mut all: Vec<&str> = rule
        .split(';')
        .map(str::trim)
        .filter(|c| !c.is_empty() && !known.contains(&name(c)))
        .collect();
    all.push(&kept);
    if let Ok(v) = HeaderValue::from_bytes(all.join("; ").as_bytes()) {
        out.insert(header::COOKIE, v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    fn map(list: &[(&'static str, &'static str)]) -> HeaderMap {
        list.iter()
            .map(|(n, v)| (HeaderName::from_static(n), HeaderValue::from_static(v)))
            .collect()
    }

    /// Rules for `ruled.test` (any scheme and port) only.
    fn rules(list: &'static [(&'static str, &'static str)]) -> RuleHeaders {
        RuleHeaders::new(move |url| match url.host_str() {
            Some("ruled.test") => map(list),
            _ => HeaderMap::new(),
        })
    }

    fn text(h: &HeaderMap, name: &str) -> String {
        h.get(name).map_or("-", |v| v.to_str().unwrap()).to_owned()
    }

    const ALL: &[(&str, &str)] = &[
        ("authorization", "Bearer rule"),
        ("cookie", "k=rule"),
        ("referer", "https://rule.test/"),
        ("user-agent", "Rule/1"),
        ("x-key", "rule"),
    ];

    #[test]
    fn each_address_gets_its_own() {
        let r = rules(ALL);
        let own = map(&[("referer", "https://own.test/"), ("x-own", "1")]);
        let there = dress(Some(&r), &u("https://ruled.test/f"), &own, None, false);
        for (name, value) in ALL {
            assert_eq!(text(&there, name), *value);
        }
        assert_eq!(text(&there, "x-own"), "1");
        let elsewhere = dress(Some(&r), &u("https://other.test/f"), &own, None, false);
        assert_eq!(elsewhere, own);
    }

    #[test]
    fn the_users_own_choice_comes_first() {
        let mut r = rules(ALL);
        for name in [header::AUTHORIZATION, header::USER_AGENT] {
            r.keep_own(name);
        }
        let url = u("https://ruled.test/f");
        let own = map(&[("authorization", "Bearer own")]);
        let sent = dress(Some(&r), &url, &own, None, false);
        assert_eq!(text(&sent, "authorization"), "Bearer own");
        assert_eq!(text(&sent, "user-agent"), "-", "the options hold it");
        assert_eq!(text(&sent, "x-key"), "rule");
        // Its own login stayed with its site: the rule's is this one's.
        let sent = dress(Some(&r), &url, &HeaderMap::new(), None, false);
        assert_eq!(text(&sent, "authorization"), "Bearer rule");
        assert_eq!(r.agent_at(&url), None);
    }

    #[test]
    fn credentials_stay_off_plain_http_after_https() {
        let r = rules(ALL);
        let own = HeaderMap::new();
        let plain = u("http://ruled.test/f");
        let first = dress(Some(&r), &plain, &own, None, false);
        assert_eq!(text(&first, "authorization"), "Bearer rule");
        let jar = CookieJar::new();
        jar.note(&u("https://ruled.test/"));
        for sent in [
            dress(Some(&r), &plain, &own, None, true),
            dress(Some(&r), &plain, &own, Some(&jar), false),
        ] {
            assert_eq!(text(&sent, "authorization"), "-");
            assert_eq!(text(&sent, "cookie"), "-");
            assert_eq!(text(&sent, "x-key"), "rule");
        }
    }

    /// A rule's Cookie goes with the servers' newer ones and never into the jar, whose cookies
    /// go to every port and path of a host.
    #[test]
    fn a_rules_cookie_stays_out_of_the_jar() {
        let r = rules(&[("cookie", "k=rule; sid=old")]);
        let jar = CookieJar::new();
        let url = u("http://ruled.test/f");
        let mut set = HeaderMap::new();
        set.insert(header::SET_COOKIE, "sid=new; Path=/".parse().unwrap());
        jar.take(&set, &url);
        let sent = dress(
            Some(&r),
            &url,
            &map(&[("cookie", "own=1")]),
            Some(&jar),
            false,
        );
        assert_eq!(text(&sent, "cookie"), "k=rule; sid=new");
        assert_eq!(jar.header_for(&url).unwrap(), "sid=new");
    }
}
