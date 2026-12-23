//! Add URL's "Add the page's files instead of the page": a web page's address given with that
//! box ticked is read for its links as Link grabber reads a page given on its own
//! (`mdm_engine::page_links`), and the files among them (not the page itself, not other pages,
//! not other schemes) go to Link grabber's list, ticked, in a package named after the page, to
//! be picked there before any becomes a download. Add URL stays open while the page is read;
//! an address that isn't a page, or a page without such files, is said so there and not added.
//! The link filter is zahef's (#3044).

use url::Url;

use crate::transfer::Imported;

// i18n: Add URL window: the check box under the address; when ticked, OK reads the web page at the address and lists the files linked from it to pick from, instead of downloading the page itself
pub const TICK_LABEL: &str = crate::i18n::mark("Add the page's files instead of the page");

/// Whether Add URL reads the address as a web page for its files: an `http` or `https` one whose
/// address doesn't name a file (`https://site.test/downloads/`, not `.../setup.exe`, which is
/// added as it is, unread).
pub fn worth_reading(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https") && file_name(url).is_none()
}

/// A link's file name, when its address names a file (its last part has an extension that
/// isn't a web page's): decoded, as a download would be named.
pub fn file_name(url: &Url) -> Option<String> {
    let last = url.path_segments()?.next_back()?;
    let name = percent_decode(last);
    let (stem, ext) = name.rsplit_once('.')?;
    let ext = ext.to_ascii_lowercase();
    let page = [
        "htm", "html", "xhtml", "shtml", "php", "asp", "aspx", "jsp", "cgi", "pl",
    ];
    (!stem.is_empty() && !ext.is_empty() && ext.len() <= 8 && !page.contains(&ext.as_str()))
        .then_some(name)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = bytes.get(i + 1..i + 3)
            && let Ok(hex) = std::str::from_utf8(hex)
            && let Ok(b) = u8::from_str_radix(hex, 16)
        {
            out.push(b);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The same address but for its `#fragment`.
fn same_place(a: &Url, b: &Url) -> bool {
    let (mut a, mut b) = (a.clone(), b.clone());
    a.set_fragment(None);
    b.set_fragment(None);
    a == b
}

/// Of a page's `links` (read at `page`, the address it came from after any redirect; `asked`,
/// the one typed), the files, once each, as Link grabber's rows: named as their addresses name
/// them, the page their referer (so they make one package, named after it), ticked. Magnet
/// links to a torrent come too (#2676), each torrent once, named by Link grabber. The page
/// itself, other pages and other schemes are left out.
pub fn files(links: &[Url], page: &Url, asked: &Url) -> Vec<Imported> {
    let mut seen = std::collections::HashSet::new();
    links
        .iter()
        .filter(|u| {
            matches!(u.scheme(), "http" | "https" | "ftp")
                || crate::transfer::magnet_hash(u.as_str()).is_some()
        })
        .filter(|u| !same_place(u, page) && !same_place(u, asked))
        .filter_map(|u| {
            let name = if u.scheme() == "magnet" {
                None
            } else {
                Some(file_name(u)?)
            };
            seen.insert(crate::transfer::same_key(u.as_str()))
                .then(|| Imported {
                    url: u.to_string(),
                    name,
                    referer: Some(page.to_string()),
                    ..Default::default()
                })
        })
        .collect()
}

/// The addresses of `files` on the site of the page typed in Add URL (`asked`): the same
/// scheme, host and port. A sign-in typed for the page goes with these. `asked`, not the address
/// a redirect led to: the sign-in was typed for that one.
pub fn same_site<'a>(files: &'a [Imported], asked: &Url) -> Vec<&'a str> {
    let site = asked.origin();
    files
        .iter()
        .filter(|f| Url::parse(&f.url).is_ok_and(|u| u.origin() == site))
        .map(|f| f.url.as_str())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    /// The files, once each, named as their address names them, with the page as their
    /// referer; pages, the page itself (with or without a fragment, typed or redirected to) and
    /// other schemes are left out.
    #[test]
    fn a_pages_files_once_each_without_pages() {
        let asked = at("https://site.test/downloads");
        let page = at("https://site.test/downloads/");
        let links = [
            at("https://site.test/downloads/"),
            at("https://site.test/downloads/#top"),
            at("https://site.test/downloads"),
            at("https://site.test/about.html"),
            at("https://site.test/news"),
            at("https://cdn.site.test/files/Big%20Pack.zip?token=1"),
            at("https://cdn.site.test/files/Big%20Pack.zip?token=1"),
            at("https://cdn.site.test/files/manual.pdf"),
            at("https://cdn.site.test/files/manual.pdf#page=2"),
            at("https://cdn.site.test/files/photo.jpg"),
            at("ftp://ftp.site.test/pub/setup.exe"),
            at("mailto:me@site.test"),
            at("magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Show"),
            // The same torrent with its trackers: once.
            at(
                "magnet:?xt=urn:btih:0123456789ABCDEF0123456789ABCDEF01234567&tr=udp%3A%2F%2Ft.example%3A80",
            ),
            // A magnet link to no torrent: left out.
            at("magnet:?dn=nothing"),
        ];
        let found = files(&links, &page, &asked);
        let names: Vec<&str> = found.iter().filter_map(|d| d.name.as_deref()).collect();
        assert_eq!(
            names,
            ["Big Pack.zip", "manual.pdf", "photo.jpg", "setup.exe"]
        );
        // #2676: the magnet link too, once, unnamed (Link grabber names it from its `dn`).
        let magnets: Vec<&str> = found
            .iter()
            .filter(|d| d.url.starts_with("magnet:"))
            .map(|d| d.url.as_str())
            .collect();
        assert_eq!(
            magnets,
            ["magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Show"]
        );
        assert!(
            found.iter().all(
                |d| d.referer.as_deref() == Some("https://site.test/downloads/")
                    && !d.unticked
                    && !d.from_page
            ),
            "the page is each one's referer; all come ticked, looked up"
        );
        assert_eq!(
            found[0].url,
            "https://cdn.site.test/files/Big%20Pack.zip?token=1"
        );
    }

    /// A sign-in typed for a page goes with the files on the page's own site (scheme, host and
    /// port), relative links among them, and with no others.
    #[test]
    fn a_typed_sign_in_goes_with_the_pages_own_site() {
        let asked = at("https://site.test/downloads/");
        let html = r#"
            <a href="a.zip">relative</a>
            <a href="/files/b.zip">from the root</a>
            <a href="https://site.test:443/c.zip">the port named</a>
            <a href="https://other.test/d.zip">another host</a>
            <a href="//other.test/e.zip">another host, the page's scheme</a>
            <a href="https://cdn.site.test/f.zip">a host under it</a>
            <a href="https://site.test:8443/g.zip">another port</a>
            <a href="http://site.test/h.zip">another scheme</a>
            <a href="ftp://site.test/i.zip">ftp</a>
            <a href="magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567">magnet</a>
        "#;
        let found = files(&mdm_engine::html::links(html, &asked), &asked, &asked);
        assert_eq!(found.len(), 10, "every file is still listed");
        assert_eq!(
            same_site(&found, &asked),
            [
                "https://site.test/downloads/a.zip",
                "https://site.test/files/b.zip",
                "https://site.test/c.zip",
            ]
        );

        // The page answered from another host: its relative links are there, not on the site
        // typed.
        let led_to = at("https://other.test/downloads/");
        let html = r#"<a href="a.zip">there</a> <a href="https://site.test/b.zip">here</a>"#;
        let found = files(&mdm_engine::html::links(html, &led_to), &led_to, &asked);
        assert_eq!(found.len(), 2, "every file is still listed");
        assert_eq!(same_site(&found, &asked), ["https://site.test/b.zip"]);
    }

    /// Only a page's address is read: a file's is added as it is, and so is any scheme but
    /// http and https.
    #[test]
    fn only_a_pages_address_is_read() {
        assert!(worth_reading(&at("https://site.test/downloads/")));
        assert!(worth_reading(&at("https://site.test/")));
        assert!(worth_reading(&at("http://site.test/files.php?id=2")));
        assert!(worth_reading(&at("https://site.test/index.html")));
        assert!(!worth_reading(&at("https://site.test/files/setup.exe")));
        assert!(!worth_reading(&at("https://site.test/a%20b.zip")));
        assert!(!worth_reading(&at("ftp://ftp.site.test/pub/")));
        assert_eq!(file_name(&at("https://a.test/x/")), None);
        assert_eq!(file_name(&at("https://a.test/run.php?id=2")), None);
        assert_eq!(file_name(&at("https://a.test/.hidden")), None);
        assert_eq!(
            file_name(&at("https://a.test/R%C3%A9sum%C3%A9.pdf")).as_deref(),
            Some("Résumé.pdf")
        );
    }
}
