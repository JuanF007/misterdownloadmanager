//! Download list items, IDM's default categories, and IDM-style formatting.

use std::path::{Path, PathBuf};
use std::time::Instant;

use mdm_engine::Download;
use mdm_engine::download::State;
use serde::{Deserialize, Serialize};
use url::Url;

/// IDM's default file categories (notes/research/idm-ui-and-integration.md, notes/UI.md), our
/// Torrents (D-021) and the user's own (D-021: Options → Save to → New, the Categories
/// right-click menu). Built-in ones are saved by name, so lists from before load unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Category {
    General,
    Compressed,
    Documents,
    Music,
    Programs,
    Video,
    /// Every torrent download (not by file type): its own folder, `Downloads\Torrents`.
    Torrents,
    /// The user's category with this id (`Settings::custom_categories`).
    Custom(u32),
}

/// A category the user made: its name, file types (`MP4 R0*`…, as Options lists them), the
/// sites it is limited to (Options → Save to → Sites; empty: every site) and folder (None:
/// `Downloads\<name>`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomCategory {
    pub id: u32,
    pub name: String,
    pub types: String,
    /// Space-separated hosts (`a.com *.a.com`); empty: the category takes files from anywhere.
    #[serde(default)]
    pub sites: String,
    pub folder: Option<String>,
}

pub fn set_custom(list: &[CustomCategory]) {
    // The rules' lock first, as `rules` takes it: nobody matches a name against half a change.
    with_registry(|registry| {
        let mut rules = registry.rules.write().unwrap();
        let mut custom = registry.custom.write().unwrap();
        if *custom != list {
            *custom = list.to_vec();
            *rules = None;
            registry
                .changes
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    });
}

pub fn custom(id: u32) -> Option<CustomCategory> {
    with_registry(|registry| {
        registry
            .custom
            .read()
            .unwrap()
            .iter()
            .find(|c| c.id == id)
            .cloned()
    })
}

/// A built-in category the user changed (#93): another name, other file types, the sites it is
/// limited to (#385), or deleted.
/// What it doesn't say stays as shipped (its folder lives in `Settings::category_dirs`, under
/// the built-in's `key`, as before).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuiltinEdit {
    pub category: Category,
    /// The user's name for it, kept as typed (None: the shipped name, translated).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its file types, as Options lists them (`MP3 FLAC`; None: the shipped ones).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub types: Option<String>,
    /// The sites it takes files from, as `CustomCategory::sites` (None: every site, as shipped).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sites: Option<String>,
    /// Deleted: not in the Categories pane, Options or Download File Info, and no file goes to it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
}

pub fn set_builtin(list: &[BuiltinEdit]) {
    with_registry(|registry| {
        let mut rules = registry.rules.write().unwrap();
        let mut builtin = registry.builtin.write().unwrap();
        if *builtin != list {
            *builtin = list.to_vec();
            *rules = None;
            registry
                .changes
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    });
}

/// The file types each category takes and the sites it is limited to (#385, as matched:
/// [`site_pattern`]; empty: every site), in the order [`Category::of`] tries them: the user's
/// categories, then the built-in ones not deleted. Worked out from the category settings once,
/// and again after they change (`None` until then): `of` runs for each link of a list of
/// thousands, and listing every category's types again for each name held the window (#1063).
type Rules = Vec<(Category, Vec<String>, Vec<String>)>;

/// The categories as the settings hold them, for code that only has a `Category` (its label,
/// its file types). The app has one, [`CATEGORY_REGISTRY`]; a test can take one of its own
/// ([`isolate_categories`]), so parallel tests never see each other's categories (#2389).
struct CategoryRegistry {
    /// The user's categories; set at start and whenever they change (`set_custom`).
    custom: std::sync::RwLock<Vec<CustomCategory>>,
    /// The built-in categories' edits; set at start and whenever they change (`set_builtin`).
    builtin: std::sync::RwLock<Vec<BuiltinEdit>>,
    /// See [`Rules`].
    rules: std::sync::RwLock<Option<Rules>>,
    /// How many times the categories changed (`set_custom`, `set_builtin`): what was worked
    /// out from them (a link's category) is worked out again when this moves.
    changes: std::sync::atomic::AtomicU64,
}

impl CategoryRegistry {
    const fn new() -> Self {
        Self {
            custom: std::sync::RwLock::new(Vec::new()),
            builtin: std::sync::RwLock::new(Vec::new()),
            rules: std::sync::RwLock::new(None),
            changes: std::sync::atomic::AtomicU64::new(0),
        }
    }
}

static CATEGORY_REGISTRY: CategoryRegistry = CategoryRegistry::new();

#[cfg(test)]
thread_local! {
    /// A test's own registry, while its [`IsolatedCategories`] lives.
    static TEST_REGISTRY: std::cell::RefCell<Option<CategoryRegistry>> = const { std::cell::RefCell::new(None) };
}

/// `f` with the categories: the app's, or in a test that took one, that test's own.
#[inline]
fn with_registry<R>(f: impl FnOnce(&CategoryRegistry) -> R) -> R {
    #[cfg(test)]
    {
        TEST_REGISTRY.with(|slot| match &*slot.borrow() {
            Some(registry) => f(registry),
            None => f(&CATEGORY_REGISTRY),
        })
    }
    #[cfg(not(test))]
    {
        f(&CATEGORY_REGISTRY)
    }
}

/// A test's own, empty categories until this is dropped (on this thread only: not `Send`).
#[cfg(test)]
pub(crate) struct IsolatedCategories(std::marker::PhantomData<std::rc::Rc<()>>);

#[cfg(test)]
pub(crate) fn isolate_categories() -> IsolatedCategories {
    TEST_REGISTRY.with(|slot| {
        assert!(
            slot.borrow().is_none(),
            "category registry is already isolated"
        );
        *slot.borrow_mut() = Some(CategoryRegistry::new());
    });
    IsolatedCategories(std::marker::PhantomData)
}

#[cfg(test)]
impl Drop for IsolatedCategories {
    fn drop(&mut self) {
        TEST_REGISTRY.with(|slot| *slot.borrow_mut() = None);
    }
}

/// How many times the categories changed: see [`CategoryRegistry::changes`].
pub fn categories_changed() -> u64 {
    with_registry(|registry| registry.changes.load(std::sync::atomic::Ordering::Relaxed))
}

/// `f` with the rules, worked out first if the categories changed since.
fn rules<R>(f: impl FnOnce(&Rules) -> R) -> R {
    with_registry(|registry| {
        if let Some(rules) = registry.rules.read().unwrap().as_ref() {
            return f(rules);
        }
        let mut rules = registry.rules.write().unwrap();
        f(rules.get_or_insert_with(|| {
            let custom: Vec<Category> = registry
                .custom
                .read()
                .unwrap()
                .iter()
                .map(|c| Category::Custom(c.id))
                .collect();
            // A deleted built-in takes no file: its types go to another category, or to General.
            custom
                .into_iter()
                .chain(Category::BUILT_IN.into_iter().filter(|c| !c.deleted()))
                .map(|c| {
                    let sites = c.sites().iter().map(|s| site_pattern(s)).collect();
                    (c, c.extensions(), sites)
                })
                .collect()
        }))
    })
}

fn builtin(cat: Category) -> Option<BuiltinEdit> {
    with_registry(|registry| {
        registry
            .builtin
            .read()
            .unwrap()
            .iter()
            .find(|e| e.category == cat)
            .cloned()
    })
}

/// `types` (`MP3 *.flac, R0*`) as a list of lower-case patterns.
fn parse_types(types: &str) -> Vec<String> {
    types
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .map(|t| t.trim_start_matches("*.").trim_start_matches('.'))
        .filter(|t| !t.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// Does `ext` match a file-type pattern (`mp4`, `r0*`), in any case?
fn type_matches(pattern: &str, ext: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => ext
            .get(..prefix.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(prefix)),
        None => ext.eq_ignore_ascii_case(pattern),
    }
}

/// The host an address names, lower-cased, without a leading "www." or a trailing dot:
/// `https://www.A.com:8080/x` → `a.com`. None when the address is not a URL with a host (a
/// magnet link, a plain file name).
fn host_of(url: &str) -> Option<String> {
    let u = Url::parse(url.trim()).ok()?;
    let h = u.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    let h = h.strip_prefix("www.").map(str::to_owned).unwrap_or(h);
    (!h.is_empty()).then_some(h)
}

/// The host a download's site is read from (#385): the page it was started from, else the page
/// its Referer names, and the file's own address only when there is neither. A video's own
/// address is a streaming host's (`googlevideo.com`) and a file host hands out a CDN link, so
/// the page is what "files from this site" means; a link with no page keeps its own host.
/// (The page-first rule and its test are @wohusaixing's, from #1303.)
pub fn site_host(page: Option<&str>, referer: Option<&str>, url: &str) -> Option<String> {
    [page, referer]
        .into_iter()
        .flatten()
        .find_map(host_of)
        .or_else(|| host_of(url))
}

/// Options' Sites box as the matching reads it: one host per word, without the scheme, port,
/// path or "www." people type by habit (`https://a.com/x a.com` → `a.com a.com`).
pub fn split_sites(typed: &str) -> Vec<String> {
    typed
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .map(|s| {
            let s = s.trim().trim_end_matches('.');
            let s = s
                .strip_prefix("https://")
                .or_else(|| s.strip_prefix("http://"))
                .unwrap_or(s);
            let host = s.split(['/', ':']).next().unwrap_or("");
            host.strip_prefix("www.")
                .unwrap_or(host)
                .to_ascii_lowercase()
        })
        .filter(|h| !h.is_empty())
        .collect()
}

/// A site as typed (`*.bücher.de`) in the form an address's host has (`*.xn--bcher-kva.de`):
/// lower case, and a name in another script as the address spells it, so a site typed as people
/// read it matches. Left as it is when it is not a host name.
fn site_pattern(site: &str) -> String {
    let (star, base) = match site.strip_prefix("*.") {
        Some(base) => ("*.", base),
        None => ("", site),
    };
    match url::Host::parse(base) {
        Ok(url::Host::Domain(d)) => format!("{star}{d}"),
        _ => site.to_lowercase(),
    }
}

/// Whether `host` is one of the sites a category names: an exact host (`a.com`) or, with a
/// leading `*`, that host and everything under it (`*.a.com` takes `a.com` and `x.a.com`).
fn site_matches(pattern: &str, host: &str) -> bool {
    let p = pattern.trim().trim_end_matches('.').to_ascii_lowercase();
    let p = p.strip_prefix("www.").unwrap_or(&p);
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    let h = h.strip_prefix("www.").unwrap_or(&h);
    match p.strip_prefix("*.") {
        Some(base) => !base.is_empty() && (h == base || h.ends_with(&format!(".{base}"))),
        None => !p.is_empty() && h == p,
    }
}

impl Category {
    /// IDM's named categories, then Torrents.
    pub const BUILT_IN: [Category; 6] = [
        Category::Compressed,
        Category::Documents,
        Category::Music,
        Category::Programs,
        Category::Video,
        Category::Torrents,
    ];

    /// The named categories: the built-in ones not deleted, then the user's (as in the
    /// Categories tree).
    pub fn named() -> Vec<Category> {
        with_registry(|registry| {
            let custom = registry.custom.read().unwrap();
            Category::BUILT_IN
                .into_iter()
                .filter(|c| !c.deleted())
                .chain(custom.iter().map(|c| Category::Custom(c.id)))
                .collect()
        })
    }

    /// A built-in category the user deleted (#93).
    pub fn deleted(self) -> bool {
        !self.is_custom() && builtin(self).is_some_and(|e| e.deleted)
    }

    /// Can its name and file types be changed, and can it be deleted? The user's categories and
    /// the built-in ones by file type; not General (where everything else goes) nor Torrents
    /// (by source, not by file type).
    pub fn editable(self) -> bool {
        !matches!(self, Category::General | Category::Torrents)
    }

    /// The name settings and folders know it by, whatever the user renamed it to: a built-in
    /// one's English name (`Downloads\Music`, Options' stored folder), the user's for theirs.
    pub fn key(self) -> std::borrow::Cow<'static, str> {
        match self {
            Category::Custom(_) => self.label(),
            c => std::borrow::Cow::Borrowed(c.shipped_name()),
        }
    }

    /// A built-in category's name as shipped (English; shown translated).
    fn shipped_name(self) -> &'static str {
        match self {
            // i18n: category name: files of no particular kind
            Category::General => crate::i18n::mark("General"),
            // i18n: category name: compressed archives (zip, rar, 7z)
            Category::Compressed => crate::i18n::mark("Compressed"),
            // i18n: category name: documents (pdf, doc…)
            Category::Documents => crate::i18n::mark("Documents"),
            // i18n: category name: audio files
            Category::Music => crate::i18n::mark("Music"),
            // i18n: category name: programs and installers (exe, msi)
            Category::Programs => crate::i18n::mark("Programs"),
            // i18n: category name: video files
            Category::Video => crate::i18n::mark("Video"),
            // i18n: category name: torrent downloads (BitTorrent)
            Category::Torrents => crate::i18n::mark("Torrents"),
            Category::Custom(_) => "",
        }
    }

    /// The name as shown, in the interface language (the user's names as typed).
    pub fn shown(self) -> String {
        match self {
            Category::Custom(_) => self.label().into_owned(),
            c => match builtin(c).and_then(|e| e.name) {
                Some(name) => name,
                None => c.shipped_shown(),
            },
        }
    }

    /// A built-in category's shipped name in the interface language.
    pub fn shipped_shown(self) -> String {
        crate::i18n::t(self.shipped_name()).to_owned()
    }

    /// Its icon: the Categories tree's, and its choice's in the category drop-downs (#2008).
    /// Silk icons standing in for IDM's XP-era category icons; a theme's icon set may replace
    /// them (`crate::themeicons`).
    pub fn icon(self) -> crate::chrome::IconKey {
        let (need, silk) = match self {
            Category::Compressed => ("cat-compressed", "page_white_zip"),
            Category::Documents => ("cat-documents", "page_white"),
            Category::Music => ("cat-music", "music"),
            Category::Programs => ("cat-programs", "application_xp"),
            Category::Video => ("cat-video", "film"),
            Category::General => ("cat-documents", "page_white"),
            Category::Torrents => ("cat-torrents", "folder_link"),
            Category::Custom(_) => ("cat-folder", "folder"),
        };
        crate::chrome::IconKey::Themed(need, silk)
    }

    /// Every category: General first.
    pub fn all() -> Vec<Category> {
        std::iter::once(Category::General)
            .chain(Category::named())
            .collect()
    }

    /// The name: English for built-in ones as shipped (shown translated, `t`), the user's for
    /// theirs and for a built-in one they renamed. Settings and folders use [`Self::key`].
    pub fn label(self) -> std::borrow::Cow<'static, str> {
        use std::borrow::Cow::{Borrowed, Owned};
        match self {
            Category::Custom(id) => Owned(custom(id).map_or_else(|| "?".to_owned(), |c| c.name)),
            c => match builtin(c).and_then(|e| e.name) {
                Some(name) => Owned(name),
                None => Borrowed(c.shipped_name()),
            },
        }
    }

    /// The user's own category (editable, deletable)?
    pub fn is_custom(self) -> bool {
        matches!(self, Category::Custom(_))
    }

    fn extensions(self) -> Vec<String> {
        if let Some(types) = builtin(self).and_then(|e| e.types) {
            return parse_types(&types);
        }
        self.shipped_extensions()
    }

    /// A built-in category's file types as shipped (the user's: theirs). IDM's lists first, then
    /// the files people download today that IDM's leave to General (#1725): app packages and
    /// installers of every system, disc and disk images, newer archives, e-books, OpenDocument
    /// and spreadsheets, lossless and Opus audio, camcorder video. A list the user edited is
    /// theirs (`BuiltinEdit::types`) and gains none of them; an untouched one has no edit, so it
    /// follows this list. Each list: IDM's types, then #1725's (from `tar`, `xls`, `flac`, `msix`
    /// and `m2ts` on).
    fn shipped_extensions(self) -> Vec<String> {
        let fixed: &[&str] = match self {
            Category::General | Category::Torrents => &[],
            Category::Compressed => &[
                "zip", "rar", "r0*", "r1*", "arj", "gz", "sit", "sitx", "sea", "ace", "bz2", "7z",
                "tar", "xz", "zst", "lz", "lzma", "lz4", "tgz", "tbz2", "txz", "cab", "iso", "img",
                "vhd", "vhdx", "vmdk", "qcow2", "wim", "esd",
            ],
            Category::Documents => &[
                "doc", "pdf", "ppt", "pps", "docx", "pptx", "xls", "xlsx", "odt", "ods", "odp",
                "csv", "md", "epub", "mobi", "azw3", "djvu",
            ],
            Category::Music => &[
                "mp3", "wav", "wma", "mpa", "ram", "ra", "aac", "aif", "m4a", "tsa", "flac",
                "opus", "aiff", "m4b",
            ],
            Category::Programs => &[
                "exe",
                "msi",
                "msix",
                "msixbundle",
                "appx",
                "appxbundle",
                "apk",
                "apks",
                "xapk",
                "aab",
                "ipa",
                "appimage",
                "deb",
                "rpm",
                "flatpak",
                "snap",
                "dmg",
                "pkg",
                "run",
                "jar",
            ],
            Category::Video => &[
                "avi", "mpg", "mpe", "mpeg", "asf", "wmv", "mov", "qt", "rm", "mp4", "flv", "m4v",
                "webm", "ogv", "ogg", "mkv", "ts", "tsv", "m2ts", "mts",
            ],
            Category::Custom(id) => {
                return custom(id)
                    .map(|c| parse_types(&c.types))
                    .unwrap_or_default();
            }
        };
        fixed.iter().map(|e| (*e).to_owned()).collect()
    }

    /// A built-in category's file types as shipped, as Options writes them (`ZIP RAR R0*`).
    pub fn shipped_types_text(self) -> String {
        upper_list(&self.shipped_extensions())
    }

    /// Options → Save to: "Automatically put in this category the following file types".
    pub fn types_text(self) -> String {
        match self {
            Category::General => {
                crate::i18n::t("The file types that are not listed in any other category").into()
            }
            Category::Torrents => {
                crate::i18n::t("Torrent downloads (magnet links and .torrent files)").into()
            }
            c => upper_list(&c.extensions()),
        }
    }

    /// The category a file name falls into when no site is known for it (a file a paired
    /// device handed over, a tile's colour): the user's categories first (that is why they made
    /// one), then IDM's; Torrents only by source, never by name. A category limited to sites
    /// (#385) takes nothing here: a download with an address goes through [`Self::of_site`].
    /// Nothing is listed or copied for a name: the categories' types are worked out once
    /// (cached category rules, #1063).
    pub fn of(file_name: &str) -> Category {
        Self::of_site(file_name, None)
    }

    /// The category a download falls into, by its file name and its site's host
    /// ([`site_host`]: the page it came from, else the file's own address): the user's
    /// categories first, then IDM's. A category that names sites (Options → Save to → Sites,
    /// #385) takes a file only from those, so a category made for one site leaves the same file
    /// type from another to the category it would have gone to anyway; with no host (a magnet
    /// link) it takes nothing.
    pub fn of_site(file_name: &str, host: Option<&str>) -> Category {
        let Some((_, ext)) = file_name.rsplit_once('.') else {
            return Category::General;
        };
        rules(|rules| {
            rules
                .iter()
                .find(|(_, types, sites)| {
                    types.iter().any(|p| type_matches(p, ext))
                        && (sites.is_empty()
                            || host.is_some_and(|h| sites.iter().any(|p| site_matches(p, h))))
                })
                .map_or(Category::General, |(c, _, _)| *c)
        })
    }

    /// [`Self::of_site`] for a download the browser, the command line or the automation API
    /// sent: its site is the page or Referer the command carries, else `url`'s host.
    pub fn of_download(file_name: &str, url: &str, cmd: &mdm_ipc::Command) -> Category {
        let host = site_host(cmd.page_url.as_deref(), cmd.referer.as_deref(), url);
        Self::of_site(file_name, host.as_deref())
    }

    /// The sites this category is limited to, as Options writes them; empty: every site.
    /// General and Torrents have none (General takes what no other category does).
    pub fn sites(&self) -> Vec<String> {
        let typed = match self {
            Category::Custom(id) => custom(*id).map(|c| c.sites),
            c if c.editable() => builtin(*c).and_then(|e| e.sites),
            _ => None,
        };
        typed.map(|t| split_sites(&t)).unwrap_or_default()
    }

    /// Whether `file_name` is a video or a sound file (#1682: Preview opens only what a player
    /// can show before it is complete; other types shouldn't be opened unfinished). A fixed list
    /// of media types, never the categories' lists, which the user can widen with patterns.
    pub fn playable(file_name: &str) -> bool {
        const MEDIA: &[&str] = &[
            "avi", "mpg", "mpe", "mpeg", "asf", "wmv", "mov", "qt", "rm", "mp4", "flv", "m4v",
            "webm", "ogv", "ogg", "mkv", "ts", "m2ts", "mts", "mp3", "wav", "wma", "mpa", "ra",
            "aac", "aif", "aiff", "m4a", "flac", "opus", "m4b",
        ];
        let Some((_, ext)) = file_name.rsplit_once('.') else {
            return false;
        };
        MEDIA.iter().any(|m| ext.eq_ignore_ascii_case(m))
    }

    /// [`Self::of`] as it was before #1063 (every category's types listed again for each
    /// name), for the tests that show both give the same answers.
    #[cfg(test)]
    pub fn of_as_before(file_name: &str) -> Category {
        let Some((_, ext)) = file_name.rsplit_once('.') else {
            return Category::General;
        };
        let ext = ext.to_ascii_lowercase();
        let type_matches = |pattern: &str, ext: &str| {
            let pattern = pattern.to_ascii_lowercase();
            match pattern.strip_suffix('*') {
                Some(prefix) => ext.starts_with(prefix),
                None => ext == pattern,
            }
        };
        let custom: Vec<Category> = with_registry(|registry| {
            registry
                .custom
                .read()
                .unwrap()
                .iter()
                .map(|c| Category::Custom(c.id))
                .collect()
        });
        custom
            .into_iter()
            .chain(Category::BUILT_IN.into_iter().filter(|c| !c.deleted()))
            .find(|c| c.extensions().iter().any(|p| type_matches(p, &ext)))
            .unwrap_or(Category::General)
    }

    /// Default folder: `Downloads\` for General, `Downloads\<Category>\` otherwise (a user's
    /// category: its own folder when it has one).
    pub fn folder(self, downloads: &Path) -> PathBuf {
        match self {
            Category::Custom(id) => match custom(id) {
                Some(CustomCategory {
                    folder: Some(f), ..
                }) => PathBuf::from(f),
                _ => self.default_folder(downloads),
            },
            c => c.default_folder(downloads),
        }
    }

    /// The folder it has when none was chosen: `Downloads\<name>` (General: `Downloads\`).
    pub fn default_folder(self, downloads: &Path) -> PathBuf {
        match self {
            Category::General => downloads.to_owned(),
            Category::Custom(id) => match custom(id) {
                Some(c) => downloads.join(mdm_engine::naming::sanitize(&c.name)),
                None => downloads.to_owned(),
            },
            // The shipped name, whatever it is called now: renaming doesn't move a folder.
            c => downloads.join(c.key().as_ref()),
        }
    }
}

/// `["zip", "r0*"]` as Options writes it: `ZIP R0*`.
fn upper_list(exts: &[String]) -> String {
    exts.iter()
        .map(|e| e.to_ascii_uppercase())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The base folder that categories without their own folder live under (#556): General's
/// folder when one was chosen in Options → Save to, else `downloads`.
pub fn default_downloads<'a>(
    downloads: &'a Path,
    dirs: &'a [(String, String)],
) -> std::borrow::Cow<'a, Path> {
    let general = Category::General.key();
    dirs.iter()
        .find(|(c, _)| *c == *general)
        .map(|(_, d)| std::borrow::Cow::Owned(crate::dialogs::resolve_path(d)))
        .unwrap_or(std::borrow::Cow::Borrowed(downloads))
}

/// The name a download from `context` has before its server answers, when nobody named it: the
/// address's ([`mdm_engine::naming::answer_name`]), typed by the browser's own type for it and,
/// for a page's media whose address names nothing (a script, a bare id), its page's title
/// (#695, #800). The engine names it again from the server's answer as it starts.
pub fn browser_guess(url: &url::Url, context: &mdm_ipc::Command) -> String {
    mdm_engine::naming::answer_name(
        url,
        &mdm_engine::naming::Answer {
            content_type: context.mime.as_deref(),
            title: context.video_title.as_deref(),
            ..Default::default()
        },
    )
}

/// The category whose folder a new download of `cat` takes (#1973): `cat`, or General when
/// every download goes to one folder (Options → Save to), whatever its category; the download
/// keeps `cat` for sorting the list.
pub fn folder_category(cat: Category, one_folder: bool) -> Category {
    if one_folder { Category::General } else { cat }
}

/// The folder a new download of `cat` goes to: [`category_folder`] of [`folder_category`].
pub fn save_folder(
    cat: Category,
    one_folder: bool,
    downloads: &Path,
    dirs: &[(String, String)],
) -> PathBuf {
    category_folder(folder_category(cat, one_folder), downloads, dirs)
}

/// The category's folder: the one chosen in Options → Save to (or remembered from Download
/// File Info), else the default under [`default_downloads`] (#556).
pub fn category_folder(cat: Category, downloads: &Path, dirs: &[(String, String)]) -> PathBuf {
    let base = default_downloads(downloads, dirs);
    if cat.is_custom() {
        return cat.folder(&base);
    }
    let key = cat.key();
    dirs.iter()
        .find(|(c, _)| *c == *key)
        // A folder may be saved as shown, relative to the user's home.
        .map(|(_, d)| crate::dialogs::resolve_path(d))
        .unwrap_or_else(|| cat.folder(&base))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    /// Added with "Download Later", never started.
    Queued,
    Downloading,
    /// Stopped by the user; resumable from its state file.
    Stopped,
    Complete,
    Error,
}

/// A download's own request settings (#1778), set in its Properties while it isn't running:
/// each one empty is the site rules' (Options → Connection → Site rules), else Options'. A
/// resume with them still checks it is the same file before going on (the engine's validators,
/// sizes and overlap): changed settings never join two files.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnRequest {
    /// The User-Agent sent instead of the site rule's, the browser's or Options'.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_agent: Option<String>,
    /// Headers added to its requests (name, value), above the site rules' of the same name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<(String, String)>,
    /// Its proxy: "" none (direct), else an address (`http://host:port`, `socks5://…`). None:
    /// Options → Proxy / Socks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy: Option<String>,
    /// Its number of connections instead of the site's exception or Options' default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connections: Option<u32>,
    /// Other addresses of the same file (#1693): parts come from them too, each once it proved
    /// to be the same file (`mdm_engine::mirrors`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mirrors: Vec<Url>,
}

impl OwnRequest {
    pub fn is_empty(&self) -> bool {
        *self == OwnRequest::default()
    }
}

/// A download's part in the aria2 RPC (#2171): [`Item::aria2`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Aria2Tag {
    /// Its GID, when an aria2 program's add gave it one (else it is made from its id,
    /// `mdm_ipc::aria2::gid_of`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gid: Option<String>,
    /// `aria2.removeDownloadResult` / `purgeDownloadResult` cleared it from aria2's view while
    /// it was finished or failed; shown again once it runs again.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

/// A failed download's next try by itself (#2694, [`Item::retry`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RetrySoon {
    /// When it starts again.
    pub at: Instant,
    /// This try's number, from 1, and how many Options allows.
    pub try_no: u32,
    pub of: u32,
}

/// One row of the download list. The persisted part is everything but `live`.
#[derive(Serialize, Deserialize)]
pub struct Item {
    pub id: u64,
    pub url: Url,
    pub file_name: String,
    /// The browser's name for the response, kept apart from the possibly renamed local file.
    /// One download endpoint can serve different files with the very same URL (#2244).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser_file_name: Option<String>,
    pub dest: PathBuf,
    pub size: Option<u64>,
    pub downloaded: u64,
    pub status: Status,
    pub category: Category,
    pub description: String,
    pub last_try: Option<String>,
    pub error: Option<String>,
    /// The last file request failed with HTTP 401 (#2207). Kept so a phone can offer Sign in
    /// after reopening its list; the credentials themselves live only in `login`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub http_unauthorized: bool,
    pub resumable: Option<bool>,
    /// The hash the finished file must have (Verify checksum…; beyond IDM, D-015).
    #[serde(default)]
    pub checksum: Option<mdm_engine::verify::Hash>,
    /// When the download was added ("Added" column), as `Last Try Date` is written. Downloads
    /// added before the column existed have none.
    #[serde(default)]
    pub added: Option<String>,
    /// When it last finished (the preview pane's "Finished", #1368), as `added` is written.
    /// Downloads finished before it was kept have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished: Option<String>,
    /// Active downloading time accumulated across runs, in milliseconds (#2116). `None` for
    /// downloads not yet started or loaded from a list saved before this field existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_ms: Option<u64>,
    /// Its own speed limit, bytes/s (progress window → Speed Limiter, "Remember Speed Limiter
    /// settings for this file on download stop/resume"): used again whenever it starts.
    #[serde(default)]
    pub own_limit: Option<u64>,
    /// A video from a page, downloaded by yt-dlp (its `url` is the page).
    #[serde(default)]
    pub video: Option<VideoSpec>,
    /// A torrent or magnet (M15): its `url` is a magnet link, `dest` its folder or one file.
    #[serde(default)]
    pub torrent: Option<crate::torrents::TorrentSpec>,
    /// An image gallery downloaded by gallery-dl (#58): its `url` is the gallery's page, `dest`
    /// the folder its files go into.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gallery: Option<GallerySpec>,
    /// Files picked out of a ZIP on its server (#1775, Zip preview): its `url` is the archive's,
    /// `dest` the folder they go into (named after the archive), each keeping its path there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zip: Option<ZipPick>,
    /// The event log: (unix seconds, what happened), oldest first, the last `LOG` entries.
    #[serde(default)]
    pub log: Vec<(i64, String)>,
    /// `file_name` is only the address's guess (nobody named it: no browser, no answer, no
    /// user): the download starts into its folder, under the name the server gives (its
    /// Content-Disposition), as a browser does (#28). Cleared once the file is made.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub name_from_url: bool,
    /// Its name was given without waiting for its folder to be looked at (Download File Info:
    /// a sleeping drive or a network folder can take seconds to answer, #743): nothing of its
    /// own is on the disk yet, and it starts under that name or the next free numbered one, as
    /// the engine finds as it starts (`Destination::Free`). Cleared once the file is made. A
    /// video's (Download video's name, given before its folder was read) is numbered on past the
    /// files there beside the window, before it starts (videoplace.rs); cleared then.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub number_at_start: bool,
    /// The file the user chose to replace with this download (#1088: Download File Info's Save
    /// dialog asked "Replace?" and was answered Yes). While the download's place is that file
    /// ([`Item::replaces`]), the engine replaces it as the download completes, never before
    /// (`Options::replace_existing`): one that fails or is cancelled leaves it as it was. Cleared
    /// once complete.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replace_file: Option<PathBuf>,
    /// The file it was to replace as it completed (`replace_file`: a Redownload, #1698, or
    /// #1088's Replace?) that couldn't be replaced (another program had it open): it is kept,
    /// and the new copy saved beside it, numbered (the row follows the new copy). Set as the
    /// download completes, taken by the window, which says so. Memory only.
    #[serde(skip)]
    pub not_replaced: Option<PathBuf>,
    /// The Link grabber package it came in (#37): its archives are extracted together once
    /// every volume is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<PackageTag>,
    /// The downloads it was added with (a playlist, a batch, Link grabber's links, #766): the
    /// first one's id. They show one summary once all are done, not a Download complete window
    /// each; cleared once it was summed up. None for a download added alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<u64>,
    /// Where its server was, as its last run saw it (#140): Properties shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<crate::whereis::Seen>,
    /// Downloaded directly, never through a debrid account (#44): the user's choice (Download
    /// File Info, File Properties), or the browser had already started it (the host was sending
    /// the file). Kept, so a download goes the same way after a restart.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub direct: bool,
    /// A torrent through a debrid account (#44): its `url` is the magnet link, `dest` its folder
    /// (or its one file, once known).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteSpec>,
    /// Safe deferred main name chosen in the progress window: applied in place once the
    /// download reaches `Status::Complete`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rename_on_complete: Option<String>,
    /// What Preview made for it (#1682), by exact path: its preview link, and a part file a
    /// player kept from being renamed as it finished. Kept with the list, so what a crash left
    /// is removed at the next start; nothing else is ever removed for Preview.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preview_made: Vec<PathBuf>,
    /// True when a folder download's destination already held files before MDM added it, so
    /// folder-level deferred rename refuses to sweep untracked files along.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub preexisting_folder: bool,
    /// Its file was dragged out of Download complete and moved to a place MDM couldn't learn
    /// (#869): Open and Open folder say so while it isn't at `dest`. Cleared when it is placed
    /// again (a move MDM follows, Move/Rename) or downloaded again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub moved_away: bool,
    /// The page it was found on, as the browser sent it (its Referer): kept with the list, so
    /// File Properties shows it and a start after a restart sends it again (#795). The request's
    /// own copy is `context.referer`; this one follows it (`set_referer`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referer: Option<String>,
    /// The web page it was started from in the browser, whole (#607), where its Referer is
    /// often the site's address only. Refresh download address opens it; kept with the list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// It waits for a new address, as IDM's downloads do after Refresh download address: its last
    /// run stopped because its address no longer gives the file (a signed link expired, 403, 404,
    /// 410: the engine's `Error::wants_new_address`), or the user chose Refresh download address.
    /// The browser's next download of the same file (`crate::freshlink`) gives it its address and
    /// it goes on, instead of a new row starting over. Kept with the list (a link that expired
    /// overnight is renewed the next day); cleared as it starts again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub waits_for_address: bool,
    /// Its last try failed because the site's bot check refused it (`Error::BotCheck`): the
    /// whole site is given a rest (`crate::sitewait`), not only this file. Not kept with the list.
    #[serde(skip)]
    pub refused_by_site: bool,
    /// It failed for a reason that may pass and starts again soon by itself (Options →
    /// Connection → "Retries when a download fails", #2694): when, and which try. Its status
    /// says so; its queue keeps its place for it. Not kept with the list.
    #[serde(skip)]
    pub retry: Option<RetrySoon>,
    /// How many times it started again by itself since it last failed for good, finished or
    /// was stopped (#2694). Not kept with the list.
    #[serde(skip)]
    pub retried: u32,
    /// It was made from a private (incognito) window's download. Saved (with Options → General →
    /// "Keep private-window downloads in the list"), unlike `context.private`, which is memory
    /// only: read back, the row stays apart from normal windows' downloads (it neither takes
    /// nor gives a fresh address, `crate::freshlink`), never starts waiting by itself, and a
    /// video never falls back to the normal browser's cookie store.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private_window: bool,
    /// A video's (its `url` is the page): the address its file came from, the first stream of
    /// its last run as yt-dlp gave it to MDM's engine (#795). The windows' "Address".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_url: Option<Url>,
    /// Its own request settings, from its Properties → Connection... while it was stopped
    /// (#1778), above the site rules' and Options': [`OwnRequest`]. Saved with the list, so a
    /// resume after a restart asks the same way.
    #[serde(default, skip_serializing_if = "OwnRequest::is_empty")]
    pub own: OwnRequest,
    /// Added by a program that speaks aria2's RPC (#2171, aria2.rs), or shown to one: the GID
    /// it was given, and whether its result was cleared from aria2's view (MDM's list keeps it).
    /// Saved with the list, so a program asks for the same GID after a restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aria2: Option<Aria2Tag>,
    /// Imported unfinished from another computer's export (#2698, partpack.rs), and not finished
    /// yet: when its resume finds that the file changed on the server since (`FileChanged`), it
    /// starts again from the beginning, said in a message and its log, instead of failing.
    /// Saved with the list, so a resume after a restart does the same.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub from_package: bool,
    #[serde(skip)]
    pub live: Option<Live>,
    /// The session's temporary view while a torrent is being checked; never saved.
    #[serde(skip)]
    pub torrent_check: Option<(u64, u64)>,
    /// A finished torrent's sharing now (#2577), as the torrent session last said
    /// (`App::torrent_accounts`); never saved.
    #[serde(skip)]
    pub sharing: crate::torrents::ShareNow,
    /// The engine's last view of this download (segments, connections).
    #[serde(skip)]
    pub snap: Option<mdm_engine::Snapshot>,
    /// "Use authorization" login; kept in memory only, never written to disk.
    #[serde(skip)]
    pub login: Option<(String, String)>,
    /// Request context from the browser (Referer, Cookie, User-Agent); memory only.
    #[serde(skip)]
    pub context: mdm_ipc::Command,
    /// What the Download complete window says besides (a video's subtitles the site refused,
    /// #68), in the interface language; memory only.
    #[serde(skip)]
    pub notices: Vec<String>,
    /// A video chosen in the browser's quality menu: the menu's look-up, for its first run only
    /// (taken then); memory only, never written (its links are signed).
    #[serde(skip)]
    pub preloaded: Option<mdm_tools::video::Preloaded>,
    /// A finished video's subtitles saved beside it (#68): a rename on completion takes them
    /// along (#655). Memory only.
    #[serde(skip)]
    pub(crate) side_files: Vec<PathBuf>,
    /// Files known to belong to a finished gallery or debrid folder download, kept across
    /// restarts so a requeued or resumed folder rename still checks for untracked files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) written_files: Option<Vec<PathBuf>>,
    /// Whether its resume state is at its place, as read beside the window at start, or for a
    /// start that has to know (resumeread.rs): the place read and the answer. Until that read
    /// comes it is taken as there (the safe side: the row keeps its place, and no other row takes
    /// it), and it is forgotten as the row starts (its run makes or removes the state). Memory
    /// only.
    #[serde(skip)]
    pub(crate) state_here: Option<(PathBuf, bool)>,
    /// A copy ([`Item::place_copy`]) of a row that was running: it holds its place as the row
    /// does ([`Item::holds_place`]). Memory only.
    #[serde(skip)]
    pub(crate) live_copy: bool,
    /// Its archive is being tested before the download counts as done (#1661, archtest.rs):
    /// queued or running; the row says "Checking..." and its queue takes it as running. Saved:
    /// a test MDM's closing stopped runs again at the next start.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub testing: bool,
    /// While its test runs: how far it is, in thousandths (its thread counts). Memory only.
    #[serde(skip)]
    pub(crate) test_progress: Option<std::sync::Arc<std::sync::atomic::AtomicU32>>,
    /// Its archive's last test found it damaged (#1661): the row says "Damaged" until it is
    /// downloaded again or a test finds it whole.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub damaged: bool,
    /// Its last run completed, though the file doesn't match the checksum its server announced
    /// (#2064): the hash's kind. The file is kept (a server's hash may be of the object as it
    /// stores it, not of what it sent): the row says "Checksum warning" until it is downloaded
    /// again, or Verify checksum... finds it matches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checksum_warning: Option<mdm_engine::verify::Algo>,
    /// Its archive's damaged parts were just downloaded again (#1661): the test that follows is
    /// the last, never a second re-fetch. Memory only.
    #[serde(skip)]
    pub(crate) refetched: bool,
    /// Its part file and resume state are being moved from this place to `dest` (#1739): set,
    /// and the list saved with it, before a file moves; cleared once the move is done or undone.
    /// Found at start (MDM ended during a move), the files tell where it is
    /// (`relocate::settle`). Meanwhile it doesn't start, and the row says "Moving...".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub move_from: Option<PathBuf>,
    /// The downloaded bytes the list shows, and the tick of the progress clock
    /// ([`SHOWN_PROGRESS_EVERY`]) it was read on: the list's % and downloaded bytes change
    /// on that steady clock, not on every frame, so a mouse move can't make them race.
    /// Memory only.
    #[serde(skip)]
    list_bytes: u64,
    #[serde(skip)]
    list_tick: Option<u64>,
}

/// Adds `more` to a download's `written_files`, each path once, in order. A gallery lists up to
/// 100 000 files: each told from those listed at once, not searched for among them (time
/// squared, on the window's thread).
fn add_written(list: &mut Vec<PathBuf>, more: Vec<PathBuf>) {
    let mut listed: std::collections::HashSet<PathBuf> = list.iter().cloned().collect();
    for p in more {
        if !listed.contains(&p) {
            listed.insert(p.clone());
            list.push(p);
        }
    }
}

/// A Link grabber package, as each of its downloads keeps it (#37).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageTag {
    /// The same for every download of the package.
    pub id: u64,
    pub name: String,
    /// Extract its archives when they are all downloaded.
    pub extract: bool,
    /// Then move them to the Recycle Bin (the Trash).
    pub delete_after: bool,
    /// The archives' password, typed in Link grabber: memory only, never written to disk.
    #[serde(skip)]
    pub password: Option<String>,
}

/// Add `kept` (a video's part files a program held as their stream ended, #2541) to what
/// Preview removes once it is let go (`Item::preview_made`), each once. Whether any was new.
pub fn keep_leftovers(made: &mut Vec<PathBuf>, kept: Vec<PathBuf>) -> bool {
    let mut added = false;
    for part in kept {
        if !made.contains(&part) {
            made.push(part);
            added = true;
        }
    }
    added
}

/// What runs a download: the engine (a file), yt-dlp (a video from a page), gallery-dl (an
/// image gallery, #58), or librqbit (a torrent).
pub enum Job {
    File(Download),
    Video {
        job: mdm_tools::video::VideoJob,
        url: Url,
    },
    Gallery {
        job: mdm_tools::gallery::GalleryJob,
        url: Url,
    },
    Torrent(crate::torrents::Run),
    /// A torrent through a debrid account, then its files over HTTP (#44).
    Remote(mdm_debrid::torrents::RemoteTorrent),
    /// Files picked out of a ZIP on its server (#1775).
    Zip(mdm_engine::remotezip::Fetch),
}

/// A torrent sent to a debrid account (#44).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteSpec {
    /// The account it went to (Options → Accounts).
    pub account: u64,
    /// The service's id for it, once sent: a restart continues there, nothing is sent twice.
    #[serde(default)]
    pub transfer: Option<String>,
    /// The folder its files go into (a torrent of several files gets its own folder there).
    pub folder: PathBuf,
    /// Custom file or folder name chosen in Add torrent (#517), when renamed from the torrent's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub renamed: Option<String>,
    /// The files ticked in Add torrent, by their path in the torrent (`/`-separated); the
    /// service downloads only those. None (and lists saved before it): all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<String>>,
}

/// The files picked out of a ZIP on its server (#1775): fetched one by one, each unpacked,
/// checked against its CRC-32 and written under the download's folder through the extraction's
/// writer. A stop and a start go on with those not out yet.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZipPick {
    /// Their paths in the archive, as its table gives them.
    pub files: Vec<String>,
    /// Those already out (an earlier run's): not fetched again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub done: Vec<String>,
    /// The archive's size when its files were listed: its end is asked for plainly, and an
    /// archive of another size is a changed one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_size: Option<u64>,
}

/// A gallery download's choice (#58).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GallerySpec {
    /// At most this many files (the first the site lists, on most the newest); none: all.
    #[serde(default)]
    pub limit: Option<u64>,
}

/// Why a video failed when joining its picture and sound did (ffmpeg's `error`, in English),
/// and what became of what was downloaded: `kept` beside its file, for Resume to join again
/// without downloading it, until the download is deleted with its files.
fn merge_failure(error: &str, kept: &[PathBuf]) -> String {
    let error = crate::i18n::ltr(error);
    if kept.is_empty() {
        return crate::i18n::fmt(
            // i18n: why a video download failed: ffmpeg couldn't join its picture and sound into one file; {error} = ffmpeg's reason, in English
            crate::i18n::t("its picture and sound couldn't be joined into one file ({error})"),
            &[("error", &error)],
        );
    }
    let files = kept
        .iter()
        .filter_map(|f| f.file_name())
        .map(|n| crate::i18n::isolate(&n.to_string_lossy()))
        .collect::<Vec<_>>()
        .join(", ");
    crate::i18n::fmt(
        // i18n: why a video download failed: ffmpeg couldn't join its picture and sound into one file; {error} = ffmpeg's reason, in English; {files} = the downloaded parts' file names, kept in the download folder; "Also delete the file from disk" is the Delete box's choice
        crate::i18n::t(
            "its picture and sound couldn't be joined into one file ({error}). What was downloaded stays in the folder for Resume to join again ({files}); deleting the download with \"Also delete the file from disk\" removes it",
        ),
        &[("error", &error), ("files", &files)],
    )
}

/// Why a video download failed when MDM's own ffmpeg can't start and its repair didn't help
/// (#3540): what to do, instead of ffmpeg's own error (the log has it), short enough for the
/// progress window's five lines.
fn ffmpeg_trouble(trouble: &mdm_tools::video::FfmpegTrouble) -> String {
    use mdm_tools::video::FfmpegTrouble as T;
    match trouble {
        T::Again(folder) => crate::i18n::fmt(
            // i18n: why a video download failed: MDM's copy of ffmpeg stopped working, MDM installed it again, and it still doesn't start; {folder} = the folder ffmpeg is in, to allow in the security program (antivirus); Resume = the button. Keep it short: it has five lines
            crate::i18n::t(
                "MDM's ffmpeg can't start, even installed again: a security program may be removing or blocking it. Allow this folder there, then press Resume after 10 minutes: {folder}",
            ),
            &[("folder", &crate::i18n::ltr(&folder.display().to_string()))],
        ),
        T::NotRepaired(e) => crate::i18n::fmt(
            // i18n: why a video download failed: MDM's copy of ffmpeg stopped working and couldn't be installed again; {error} = why, in plain words; Resume = the button
            crate::i18n::t(
                "MDM's ffmpeg can't start, and MDM couldn't install it again: {error}. Resume tries once more",
            ),
            &[("error", &crate::errors::tools(e))],
        ),
    }
}

/// Why a video download failed when its saved file holds no picture, though the quality chosen
/// (`quality`, yt-dlp's `2854 1920x1080`) is a video's (#3527): its file `kept` stays.
fn no_picture(quality: &str, kept: &[PathBuf]) -> String {
    let quality = crate::i18n::ltr(quality);
    let files = kept
        .iter()
        .filter_map(|f| f.file_name())
        .map(|n| crate::i18n::isolate(&n.to_string_lossy()))
        .collect::<Vec<_>>()
        .join(", ");
    crate::i18n::fmt(
        // i18n: why a video download failed: the file it saved has no picture (only sound, or nothing to play), though the quality chosen is a video; {quality} = yt-dlp's format number and size, e.g. "2854 1920x1080"; {files} = the saved file's name, left in the download folder; "Also delete the file from disk" is the Delete box's choice
        crate::i18n::t(
            "the file it saved has no picture, though the quality chosen ({quality}) is a video. The file stays in the folder ({files}); deleting the download with \"Also delete the file from disk\" removes it",
        ),
        &[("quality", &quality), ("files", &files)],
    )
}

/// `text` with every web address in it cut before its query and fragment (`?…`, `#…`): what a
/// log may keep of a download's failure (#1262), since a log is attached to reports and an
/// address's query often carries a token.
fn without_queries(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = ["https://", "http://"]
        .iter()
        .filter_map(|p| rest.find(p))
        .min()
    {
        out.push_str(&rest[..at]);
        let addr = &rest[at..];
        let end = addr
            .find(|c: char| c.is_whitespace() || matches!(c, ')' | '"' | '\'' | '>' | ']'))
            .unwrap_or(addr.len());
        let (url, after) = addr.split_at(end);
        match url.find(['?', '#']) {
            Some(q) => {
                out.push_str(&url[..q]);
                out.push_str("?…");
            }
            None => out.push_str(url),
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// A helper's progress (yt-dlp's, gallery-dl's) as the engine's view: one segment when its size
/// is known, one connection (theirs: neither opens more), its notes as events. A video whose
/// streams MDM's engine downloads (#769) shows the engine's own: the streams' segments one after
/// another, the connections of the one under way, its server.
fn tool_snapshot(p: mdm_tools::video::Progress, url: &Url) -> mdm_engine::Snapshot {
    use mdm_engine::download::{ConnStatus, ConnView};
    use mdm_tools::video::State as V;
    // Its streams being chosen from the page in hand (read below, before `p.state` is taken).
    let choosing = p.stage() == mdm_tools::video::Stage::Starting;
    let (state, file, error) = match p.state {
        // Every stream in, their file being joined (#736).
        V::Running if p.merging.is_some() => (State::Merging, None, None),
        V::Running => (State::Downloading, None, None),
        V::Done(f) => (State::Done, Some(f), None),
        V::Failed(e) => {
            let why = match (&p.no_picture, &p.merge_failed) {
                // Its file holds no picture, though a video's quality was chosen (#3527).
                (Some(quality), kept) => no_picture(quality, kept.as_deref().unwrap_or_default()),
                (None, Some(kept)) => merge_failure(&e, kept),
                // A path yt-dlp couldn't make, too long for the system (#1102): said as such,
                // not as Python's "No such file or directory".
                (None, None) => match mdm_tools::video::too_long(&e) {
                    Some(path) => crate::errors::describe(&mdm_engine::Error::PathTooLong(path)),
                    None => e,
                },
            };
            let why = match &p.ffmpeg {
                Some(trouble) => ffmpeg_trouble(trouble),
                None => why,
            };
            (State::Failed, None, Some(why))
        }
        V::Stopped => (State::Cancelled, None, None),
    };
    let size = p.total;
    // A live stream yt-dlp records says no progress: what it has recorded is what's downloaded,
    // so Downloaded and the rate (from its growth) follow the recording.
    let downloaded = p.downloaded.max(p.recorded);
    // Downloaded by the helper itself (a live stream, RTMP; looking the page up): its one
    // connection, not an empty list (#793); receiving once a live stream's recorder has opened
    // its file (it is connected: `recording`, its file still 0 bytes until its first block) or
    // its recording grows, though yt-dlp gives it no speed. None while its streams are chosen
    // from the page in hand (`Stage::Starting`): nothing connects then, the engine's connections
    // come next. The stage, not `starting` alone: that stays true for the whole run, and a
    // recorder that opened its file has begun though nothing is written yet.
    let own = (p.engine.is_none() && state == State::Downloading && !choosing).then(|| ConnView {
        id: 0,
        downloaded,
        status: if p.speed > 0.0 || p.recorded > 0 || p.recording {
            ConnStatus::Receiving
        } else {
            ConnStatus::Connecting
        },
        speed: p.speed as u64,
        mirror: None,
    });
    let engine = p.engine.unwrap_or_default();
    let segments = if engine.segments.is_empty() {
        size.map(|t| {
            vec![mdm_engine::download::SegmentView {
                start: 0,
                cursor: downloaded.min(t),
                end: t,
            }]
        })
        .unwrap_or_default()
    } else {
        engine.segments
    };
    mdm_engine::Snapshot {
        state,
        // The stream under way's own address once the engine downloads it (#795), else the
        // page's.
        url: engine.address.clone().unwrap_or_else(|| url.clone()),
        file,
        size,
        downloaded,
        resumable: Some(true),
        segments,
        connections: own.into_iter().chain(engine.connections).collect(),
        error,
        failure: None,
        events: p
            .events
            .iter()
            .enumerate()
            .map(|(i, (at, text))| mdm_engine::download::Event {
                seq: i as u64 + 1,
                at: *at,
                text: text.clone(),
            })
            .collect(),
        // yt-dlp's and gallery-dl's connections are theirs: not seen here (#140); the engine's
        // are (#769).
        server: engine.server,
        at_service: None,
        finishing: p.merging.flatten(),
        kept: None,
        checksum_warning: None,
        mirrors: Vec::new(),
    }
}

/// What a running download does now, for the line under it (#2201): the stages its figures
/// alone don't tell. The phone's rows and the notifications name them ([`Stage::label`]).
// Read by the phone's rows (phone.rs `stage_of`); not every stage is made by every job yet.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The video tool (yt-dlp) is being downloaded and checked, on its first use
    /// ("Installing the video tool…"): the Download video window's ([`crate::videodlg`]).
    InstallingTool,
    /// A video: yt-dlp reads its page ("Getting the video…"); no byte yet. The Download video
    /// window's Look up too.
    GettingVideo,
    /// A video whose page is in hand (the look-up it was chosen from, or its own): its formats
    /// chosen and its first connection made ("Starting the video's download…"); no byte yet.
    Starting,
    /// The bytes come down (the figures say how it goes).
    Downloading,
    /// A video: its streams joined into one file ("Merging…").
    Merging,
    /// A video: every byte in, yt-dlp's last steps ("Finishing…").
    Finishing,
}

#[allow(dead_code)]
impl Stage {
    /// What a status line says for it, translated; None for [`Stage::Downloading`] (the
    /// figures say it).
    pub fn label(self) -> Option<&'static str> {
        match self {
            // i18n: status while MDM downloads and checks the video tool (yt-dlp), once, on its first use
            Stage::InstallingTool => Some(crate::i18n::t("Installing the video tool…")),
            // i18n: a video download's status while the video tool reads its page, before any byte comes
            Stage::GettingVideo => Some(crate::i18n::t("Getting the video…")),
            // i18n: a video download's status once its page is read, while the video tool chooses its streams and the first connection is made, before any byte comes
            Stage::Starting => Some(crate::i18n::t("Starting the video's download…")),
            Stage::Downloading => None,
            // i18n: a video download's status while its picture and sound are joined into one file
            Stage::Merging => Some(crate::i18n::t("Merging…")),
            // i18n: a video download's status once every byte is in, during the video tool's last steps
            Stage::Finishing => Some(crate::i18n::t("Finishing…")),
        }
    }
}

impl Job {
    /// What it does now ([`Stage`]): a video's stage from yt-dlp's progress; any other download
    /// downloads.
    pub fn stage(&self) -> Stage {
        match self {
            Job::Video { job, .. } => match job.progress().stage() {
                mdm_tools::video::Stage::GettingVideo => Stage::GettingVideo,
                mdm_tools::video::Stage::Starting => Stage::Starting,
                mdm_tools::video::Stage::Downloading => Stage::Downloading,
                mdm_tools::video::Stage::Merging => Stage::Merging,
                mdm_tools::video::Stage::Finishing => Stage::Finishing,
            },
            _ => Stage::Downloading,
        }
    }

    /// The engine's view, or one made from yt-dlp's progress (one segment, no connections).
    pub fn snapshot(&self) -> mdm_engine::Snapshot {
        match self {
            Job::File(d) => d.snapshot(),
            Job::Torrent(t) => t.snapshot(),
            Job::Remote(r) => r.snapshot(),
            Job::Zip(z) => z.snapshot(),
            Job::Video { job, url } => tool_snapshot(job.progress(), url),
            Job::Gallery { job, url } => tool_snapshot(job.progress(), url),
        }
    }

    /// The bytes that have arrived, which its speed is measured by, `downloaded` being what its
    /// snapshot says: a torrent's as its peers and web seeds send them (what it says it
    /// downloaded grows by whole checked pieces, of several MB each, #3670). None: a torrent
    /// that isn't in the session yet.
    pub fn arrived(&self, downloaded: u64) -> Option<u64> {
        match self {
            Job::Torrent(t) => t.fetched(),
            _ => Some(downloaded),
        }
    }

    pub fn cancel(&self) {
        match self {
            Job::File(d) => d.cancel(),
            Job::Video { job, .. } => job.stop(),
            Job::Gallery { job, .. } => job.stop(),
            Job::Torrent(t) => t.cancel(),
            Job::Remote(r) => r.cancel(),
            Job::Zip(z) => z.cancel(),
        }
    }

    /// Stop and save: a live stream yt-dlp records is stopped and what it recorded kept
    /// as a video, the download then done; anything else is cancelled as [`Job::cancel`] does
    /// (an endless stream too: only [`Job::keep`] keeps one).
    pub fn save(&self) {
        match self {
            Job::Video { job, .. } => job.save(),
            _ => self.cancel(),
        }
    }

    /// Stop and keep (#1780), the progress window's button only: an endless stream (an internet
    /// radio, a camera feed: no length, no resume) is stopped and what arrived kept as its
    /// finished file (`Download::keep`); anything else is stopped as [`Job::save`] stops it.
    /// Whether an endless stream was kept.
    pub fn keep(&self) -> bool {
        match self {
            Job::File(d) => d.keep(),
            _ => {
                self.save();
                false
            }
        }
    }

    /// A live stream's download: recording, being saved, or neither (`None`: every other job).
    pub fn live_state(&self) -> Option<mdm_tools::video::LiveState> {
        match self {
            Job::Video { job, .. } => job.live_state(),
            _ => None,
        }
    }

    /// A helper program downloads it, and takes a speed limit only as it starts, so a new limit
    /// starts it again (#708, `App::reapply_helper_limits`): gallery-dl, and yt-dlp for a video
    /// MDM's engine doesn't download (#769: a live stream, RTMP…).
    pub fn is_helper(&self) -> bool {
        match self {
            Job::Video { job, .. } => job.helper().is_some(),
            Job::Gallery { job, .. } => job.on_helper(),
            _ => false,
        }
    }

    /// The speed limit can change while a file downloads, and while the engine downloads a
    /// video's streams (#769); gallery-dl, and yt-dlp downloading by itself, take it at the start
    /// (the app starts them again, `is_helper`); a torrent's applies to the whole torrent session.
    pub fn set_speed_limit(&self, rate: Option<u64>) {
        match self {
            Job::File(d) => d.set_speed_limit(rate),
            Job::Torrent(t) => t.set_speed_limit(rate),
            Job::Remote(r) => r.set_speed_limit(rate),
            Job::Zip(z) => z.set_speed_limit(rate),
            Job::Video { job, .. } => job.set_speed_limit(rate),
            Job::Gallery { job, .. } => job.set_speed_limit(rate),
        }
    }

    /// Its number of connections changed while it runs (#2687): only the engine's own file
    /// downloads take it (a torrent's peers, a video's helper, a remote job or a ZIP's look
    /// have no such number). Whether it took it.
    pub fn set_connections(&self, n: u32) -> bool {
        match self {
            Job::File(d) => {
                d.set_connections(n);
                true
            }
            _ => false,
        }
    }

    /// How many connections it keeps open now (#2687): a file download's, once its
    /// connections started (None for the others).
    pub fn connections(&self) -> Option<u32> {
        match self {
            Job::File(d) => d.connections(),
            _ => None,
        }
    }

    /// Preview: a file's download goes on from its start onward. Only the engine's own file
    /// downloads take it (a torrent, a video's helper or a remote job go on as they were).
    pub fn set_sequential(&self) {
        if let Job::File(d) = self {
            d.set_sequential(true);
        }
    }

    pub fn speed_limit(&self) -> Option<u64> {
        match self {
            Job::File(d) => d.speed_limit(),
            Job::Torrent(t) => t.speed_limit(),
            Job::Video { job, .. } => job.speed_limit(),
            Job::Gallery { job, .. } => job.speed_limit(),
            Job::Remote(r) => r.speed_limit(),
            Job::Zip(z) => z.speed_limit(),
        }
    }
}

/// A subtitle language a video came without, in the interface language (#68).
pub fn sub_notice(p: &mdm_tools::video::SubProblem, site: &str) -> String {
    use mdm_tools::video::SubReason;
    let language = p.name.as_str();
    if p.beside {
        return crate::i18n::fmt(
            // i18n: after a video download: {language} = a language's name; its subtitles were to go inside the video, but came on a second try, so they're a separate file beside it
            crate::i18n::t(
                "Subtitles in {language} came on a second try: they're beside the video, not in it.",
            ),
            &[("language", language)],
        );
    }
    match &p.reason {
        SubReason::TooManyRequests => crate::i18n::fmt(
            // i18n: after a video download: {language} = a language's name, {site} = a web site's name (youtube.com); the site refused because it was asked too often
            crate::i18n::t(
                "Subtitles in {language} couldn't be downloaded: {site} refused (too many requests).",
            ),
            &[("language", language), ("site", site)],
        ),
        SubReason::Other(why) => crate::i18n::fmt(
            // i18n: after a video download: {language} = a language's name, {reason} = the helper program's own (English) words
            crate::i18n::t("Subtitles in {language} couldn't be downloaded: {reason}"),
            &[("language", language), ("reason", why)],
        ),
    }
}

/// A video download's choice (from "Download video from a page"): the page and yt-dlp's
/// format selector.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoSpec {
    pub selector: String,
    /// The subtitles saved with it (#68; none in a list saved before them).
    #[serde(default)]
    pub subs: mdm_tools::video::Subs,
    /// External subtitle URLs captured by the browser extension (`<track>` / network).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub external_subs: Vec<mdm_ipc::ExternalSub>,
    /// What its last run kept beside its file when joining its streams failed, for Resume
    /// (`mdm_tools::video::Progress::merge_failed`): deleting it with its files removes them,
    /// whatever yt-dlp named them (`Talk.faud-English.mp4`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<PathBuf>,
    /// The user typed its file name (#1102): kept as typed, never shortened to fit the path
    /// limits; one too long for its folder says so when it starts. A name MDM gave (the page's
    /// title) is shortened instead.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub named: bool,
    /// The chapter files yt-dlp wrote when this download was split (paths as yt-dlp saved them).
    /// Used to delete exactly the files this split produced, never unrelated files in the folder.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chapter_files: Vec<PathBuf>,
    /// The video's length (whole seconds) as its look-up said: the same video picked again on
    /// its page is known by it when its stream's address is signed in its path for each load
    /// (`same_video`). None in a list saved before it, for a live stream or a length not said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<u32>,
    /// Only this part of it (#1662): its times and its cut; none for the whole video (and in a
    /// list saved before parts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<mdm_tools::part::Part>,
    /// The file it is saved in (#2667): MP4, or MKV (every stream copied as it comes). MP4 in a
    /// list saved before the choice, and not written for it.
    #[serde(
        default,
        skip_serializing_if = "mdm_tools::video::Container::is_default"
    )]
    pub container: mdm_tools::video::Container,
}

/// Monotonic awake time in microseconds (pauses while the computer sleeps on every OS).
pub(crate) fn awake_us() -> u64 {
    #[cfg(windows)]
    {
        crate::win32::awake_us()
    }
    #[cfg(not(windows))]
    {
        // Linux's CLOCK_MONOTONIC and macOS's mach_absolute_time already pause during sleep.
        static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        EPOCH.get_or_init(Instant::now).elapsed().as_micros() as u64
    }
}

/// A running download and its speed measurement.
pub struct Live {
    /// Shared with what watches it beside the window: Android's notifications, which keep
    /// counting while the app is in the background and draws no frames (android.rs `ticker`).
    pub dl: std::sync::Arc<Job>,
    pub speed: Speed,
    /// A torrent's files are being checked: `speed` is how fast they are read, for the time the
    /// check has left, and no transfer rate ([`Item::rate`]).
    checking: bool,
    /// The engine's last event already copied into the item's log.
    seen: u64,
    /// A video's first stream address of this run is in `Item::file_url` (#795).
    addressed: bool,
    /// Monotonic awake-clock cursor in microseconds (`awake_us`); `None` when a completed torrent
    /// is started only to seed. Never persisted.
    active_at_us: Option<u64>,
    /// What it had when this run began: a download that already had data but no time kept (one
    /// begun before the time was kept, #2433) stays untimed rather than show a wrong speed.
    from: u64,
    /// At the last look, every connection waited to retry and none received (#2433): that wait
    /// isn't time spent downloading.
    waiting: bool,
}

impl Live {
    pub fn new(dl: Job, downloaded: u64) -> Self {
        let arrived = dl.arrived(downloaded);
        Live {
            dl: std::sync::Arc::new(dl),
            seen: 0,
            addressed: false,
            // A torrent's count begins once it is in the session ([`Job::arrived`]).
            speed: Speed::new(Instant::now(), arrived, downloaded),
            checking: false,
            active_at_us: Some(awake_us()),
            from: downloaded,
            waiting: false,
        }
    }

    /// A completed torrent started to seed: runs in the session without counting as download time.
    pub fn seeding(dl: Job, downloaded: u64) -> Self {
        let arrived = dl.arrived(downloaded);
        Live {
            dl: std::sync::Arc::new(dl),
            seen: 0,
            addressed: false,
            speed: Speed::new(Instant::now(), arrived, downloaded),
            checking: false,
            active_at_us: None,
            from: downloaded,
            waiting: false,
        }
    }
}

/// Add whole milliseconds since `*active_at_us` to `*total`, keeping sub-ms remainder.
fn tick_active(active_at_us: &mut Option<u64>, total: &mut Option<u64>, now_us: u64) {
    let Some(at) = active_at_us.as_mut() else {
        return;
    };
    let acc = total.get_or_insert(0);
    let dt_ms = now_us.saturating_sub(*at) / 1_000;
    if dt_ms > 0 {
        *acc = acc.saturating_add(dt_ms);
        *at = at.saturating_add(dt_ms.saturating_mul(1_000));
    }
}

/// One look's share of a run's active time (#2116, #2433), from its cursor to `now_us`: counted
/// while it downloads; skipped (the cursor moved on) while every connection `waiting` to retry;
/// never for a run that began with data (`from` bytes) but no time kept (`*total` None): that
/// download began before the time was kept, and its speed over this run's time alone would be
/// wrong, so it stays without one.
fn account(
    active_at_us: &mut Option<u64>,
    total: &mut Option<u64>,
    now_us: u64,
    from: u64,
    waiting: bool,
) {
    if total.is_none() && from > 0 {
        *active_at_us = None;
    } else if waiting {
        if let Some(at) = active_at_us.as_mut() {
            *at = (*at).max(now_us);
        }
    } else {
        tick_active(active_at_us, total, now_us);
    }
}

/// Every connection of a download waits to retry, none connects or receives (#2433): the
/// time until one does isn't time spent downloading. Its first request too (`Probing`): a busy
/// server's "trying again in 5 s" before any data.
fn waiting_to_retry(s: &mdm_engine::Snapshot) -> bool {
    use mdm_engine::download::ConnStatus;
    matches!(s.state, State::Probing | State::Downloading)
        && s.connections
            .iter()
            .any(|c| matches!(c.status, ConnStatus::Retrying(_)))
        && !s
            .connections
            .iter()
            .any(|c| matches!(c.status, ConnStatus::Receiving | ConnStatus::Connecting))
}

/// How long the speed shown takes to settle on a new pace (seconds): its average follows the
/// bytes with this time constant (#1176), about two thirds of the way in 3 s.
pub const SPEED_TAU: f64 = 3.0;
/// The same for the global limiter's split between files and torrents (app.rs).
pub const SPLIT_TAU: f64 = 2.0;
/// How often the speed shown changes (seconds), with its time left: every download's on the
/// same clock, so the list's rows and the total beside them change together (#1176).
pub const SHOWN_EVERY: f64 = 0.5;
/// How often the downloaded bytes and % shown in the list change (seconds): every 250 ms,
/// like the list's redraw, whatever the mouse does. A frame for every mouse movement would
/// otherwise make them race at 15-60 updates a second, then fall back to 4 when the pointer
/// stops, and that contrast makes the steady 4 a second look stuck (#1441). The speed stays
/// on its twice-a-second clock ([`SHOWN_EVERY`]).
pub const SHOWN_PROGRESS_EVERY: f64 = 0.25;
/// How often the list redraws while downloads run when the windows are drawn on the processor
/// (WARP, llvmpipe: no graphics card, `renderer::on_processor`): a frame of the main window
/// costs a good part of a core there, and four a second kept two cores busy for a download
/// (#2637, #476). Once a second, on a tick of both clocks above (a whole number of each), so
/// every figure shown moves with it.
pub const ON_PROCESSOR_EVERY: f64 = 1.0;
/// No byte for this long (seconds): the speed is 0, not what is left of the average.
const STILL: f64 = 5.0;

/// `avg` (bytes a second) after `bytes` came in `dt` seconds: an exponential average whose
/// weight is the time that passed (1 − e^(−dt/τ), `tau` seconds), so it is the same whatever
/// the frame rate that reads the bytes.
pub fn average(avg: f64, bytes: u64, dt: f64, tau: f64) -> f64 {
    if dt <= 0.0 {
        return avg;
    }
    let k = 1.0 - (-dt / tau).exp();
    avg + (bytes as f64 / dt - avg) * k
}

/// The clock the shown speeds change on ([`SHOWN_EVERY`]).
fn shown_epoch() -> Instant {
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

/// The tick of the shown speeds' clock that `now` is in.
fn shown_tick(now: Instant) -> u64 {
    (now.saturating_duration_since(shown_epoch()).as_secs_f64() / SHOWN_EVERY) as u64
}

/// How long from `now` to the next change of the shown speeds, a few milliseconds past it so the
/// frame lands in the new tick.
pub fn until_shown(now: Instant) -> std::time::Duration {
    let t = now.saturating_duration_since(shown_epoch()).as_secs_f64();
    let next = ((t / SHOWN_EVERY).floor() + 1.0) * SHOWN_EVERY;
    std::time::Duration::from_secs_f64(next - t + 0.005)
}

/// The tick of the shown progress clock ([`SHOWN_PROGRESS_EVERY`]) that `now` is in.
fn progress_tick(now: Instant) -> u64 {
    (now.saturating_duration_since(shown_epoch()).as_secs_f64() / SHOWN_PROGRESS_EVERY) as u64
}

/// How long from `now` to the next tick of the shown progress clock, a few milliseconds
/// past it so the frame lands in the new tick: the list redraws on that clock, so a figure
/// read on one tick never waits a whole tick after the one it missed (#1441).
pub fn until_progress_tick(now: Instant) -> std::time::Duration {
    let t = now.saturating_duration_since(shown_epoch()).as_secs_f64();
    let next = ((t / SHOWN_PROGRESS_EVERY).floor() + 1.0) * SHOWN_PROGRESS_EVERY;
    std::time::Duration::from_secs_f64(next - t + 0.005)
}

/// How long from `now` to the list's next redraw on the processor ([`ON_PROCESSOR_EVERY`]), a
/// few milliseconds past it, as [`until_progress_tick`].
pub fn until_on_processor_tick(now: Instant) -> std::time::Duration {
    let t = now.saturating_duration_since(shown_epoch()).as_secs_f64();
    let next = ((t / ON_PROCESSOR_EVERY).floor() + 1.0) * ON_PROCESSOR_EVERY;
    std::time::Duration::from_secs_f64(next - t + 0.005)
}

/// A download's speed (#1176): an average of the bytes over time ([`average`]), whatever the
/// frames that read them, and the figure shown from it, which changes on a steady clock
/// ([`SHOWN_EVERY`]) so its digits can be read. The time left goes with the figure shown.
///
/// It is measured by the bytes that arrive, which for a torrent aren't the bytes done: those
/// grow by whole checked pieces, so their pace is 0 for seconds, then far above the
/// connection's (#3670). Any other download's are the same count.
#[derive(Clone, Debug)]
pub struct Speed {
    /// The average (bytes a second) and how much of it is measured (0 to 1): until the
    /// average has had a few seconds, it is the bytes over the time measured, not pulled
    /// towards the 0 it began at.
    avg: f64,
    weight: f64,
    /// The bytes that had arrived when last read (None: not counted yet), and when.
    last: (Instant, Option<u64>),
    /// The bytes done last read, and how many had arrived when they last changed: what has
    /// arrived since is done too once its piece is checked.
    done: (u64, u64),
    /// When a byte last came.
    moved: Instant,
    /// The figures shown: the speed, the bytes done and those arrived since when it was read,
    /// and its tick.
    shown: f64,
    shown_done: u64,
    shown_ahead: u64,
    tick: Option<u64>,
}

impl Speed {
    pub fn new(now: Instant, arrived: Option<u64>, done: u64) -> Self {
        Speed {
            avg: 0.0,
            weight: 0.0,
            last: (now, arrived),
            done: (done, arrived.unwrap_or(0)),
            moved: now,
            shown: 0.0,
            shown_done: done,
            shown_ahead: 0,
            tick: None,
        }
    }

    /// The average now (bytes a second).
    pub fn average(&self) -> f64 {
        if self.weight > 0.0 {
            self.avg / self.weight
        } else {
            0.0
        }
    }

    /// The bytes that have `arrived` and those `done`, read at `now`. Nothing is read while the
    /// first aren't counted (None).
    pub fn read(&mut self, now: Instant, arrived: Option<u64>, done: u64) {
        let Some(arrived) = arrived else { return };
        let (at, counted) = self.last;
        // The first count: what arrived before it came at no known pace.
        let before = counted.unwrap_or(arrived);
        if counted.is_none() || arrived < before || done != self.done.0 {
            self.done = (done, arrived);
        }
        let dt = now.saturating_duration_since(at).as_secs_f64();
        if arrived < before {
            // Fewer bytes than read before: bytes a dropped connection had counted, a video's
            // next stream, a file started over, a torrent's count from its resume. The average
            // goes on from here (it says how fast the bytes come); a fresh one over a moment
            // would jump.
            self.last = (now, Some(arrived));
        } else if self.weight == 0.0 && arrived == before {
            // Nothing yet: the wait for the first byte isn't averaged in.
            self.last = (now, Some(arrived));
            self.moved = now;
        } else if dt > 0.0 {
            let k = 1.0 - (-dt / SPEED_TAU).exp();
            self.avg = average(self.avg, arrived - before, dt, SPEED_TAU);
            self.weight += (1.0 - self.weight) * k;
            self.last = (now, Some(arrived));
            if arrived > before {
                self.moved = now;
            } else if now.saturating_duration_since(self.moved).as_secs_f64() >= STILL {
                self.avg = 0.0;
            }
        }
        let tick = shown_tick(now);
        if self.tick != Some(tick) {
            self.tick = Some(tick);
            self.shown = self.average();
            self.shown_done = done;
            self.shown_ahead = arrived - self.done.1;
        }
    }

    /// No speed any more, at once (every byte is in, #736); measured afresh from here.
    pub fn clear(&mut self, now: Instant, arrived: Option<u64>, done: u64) {
        *self = Speed {
            tick: self.tick,
            ..Speed::new(now, arrived, done)
        };
    }

    /// The speed shown (bytes a second).
    pub fn shown(&self) -> f64 {
        self.shown
    }

    /// The time left (seconds) to `size` at the speed shown, from the bytes done when it was
    /// read and those arrived since; None without a speed. None too once more has arrived than
    /// was missing: some of it is thrown away (a torrent's piece that failed its check), and how
    /// much is still to come isn't known until the next piece is done.
    pub fn seconds_left(&self, size: u64) -> Option<f64> {
        let missing = size.saturating_sub(self.shown_done);
        let known = self.shown_ahead == 0 || self.shown_ahead < missing;
        (self.shown > 1.0 && known).then(|| (missing - self.shown_ahead) as f64 / self.shown)
    }
}

/// Entries kept in an item's event log.
pub const LOG: usize = 50;

fn push_log(log: &mut Vec<(i64, String)>, at: i64, text: String) {
    if log.len() >= LOG {
        log.remove(0);
    }
    log.push((at, text));
}

/// The size a row shows after a snapshot: the server's when it said one, else what was known. A
/// download that ended without one is as long as what came down, not what the browser announced
/// for the file it was going to fetch (#374).
fn size_after(
    state: State,
    server: Option<u64>,
    downloaded: u64,
    known: Option<u64>,
) -> Option<u64> {
    match server {
        None if state == State::Done => Some(downloaded),
        server => server.or(known),
    }
}

/// A private (incognito) window's download in the list (#1581, [`Item::private_mark`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrivateMark {
    /// Saved in the list: still there after MDM restarts.
    Kept,
    /// In memory only: gone when MDM closes.
    MemoryOnly,
}

impl PrivateMark {
    /// What the mark's tip says (and a screen reader, of the row).
    pub fn tip(self) -> &'static str {
        match self {
            // i18n: tooltip of the mark (a mask) before a download's status in the list: it came from a browser's private (incognito) window, and MDM's list keeps it after a restart (Options → General → Keep private-window downloads in the list)
            PrivateMark::Kept => crate::i18n::t("From a private window: kept in the list"),
            // i18n: tooltip of the mark (a mask) before a download's status in the list: it came from a browser's private (incognito) window, and it is in memory only, gone from the list when MDM closes
            PrivateMark::MemoryOnly => crate::i18n::t(
                "From a private window: in memory only, gone from the list when MDM closes",
            ),
        }
    }
}

impl Item {
    /// What it does now while it runs ([`Stage`], #2201); None while it doesn't run. The phone's
    /// rows name it (`phone::stage_of`).
    pub fn stage(&self) -> Option<Stage> {
        self.live.as_ref().map(|l| l.dl.stage())
    }

    /// The folder the download is saved in, as the list's **Save To** column and the preview
    /// pane's **Save To:** show it: the folder that holds its file (or a torrent's or a
    /// gallery's own folder).
    pub fn save_folder(&self) -> &Path {
        self.dest.parent().unwrap_or(Path::new(""))
    }

    /// Made from a private window's download, in this session or one before it.
    pub fn is_private_window(&self) -> bool {
        self.private_window || self.context.private
    }

    /// The list's mark for a private window's download (#1581), with whether the list keeps it:
    /// one read back from an earlier session is saved already; one of this session is saved
    /// while Options → General → "Keep private-window downloads in the list" (`keep`) is on.
    pub fn private_mark(&self, keep: bool) -> Option<PrivateMark> {
        if !self.is_private_window() {
            None
        } else if keep || !self.context.private {
            Some(PrivateMark::Kept)
        } else {
            Some(PrivateMark::MemoryOnly)
        }
    }

    /// Add an app-side event (added, started, stopped …) to the log.
    pub fn note(&mut self, text: impl Into<String>) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        push_log(&mut self.log, now, text.into());
    }

    /// The last `n` log entries as tooltip lines ("14:02:11  Connected to …").
    pub fn log_lines(&self, n: usize) -> String {
        self.log
            .iter()
            .rev()
            .take(n)
            .rev()
            .map(|(at, text)| {
                // In the interface's way (English month names in every language before).
                // With the offset of now (crate::clock, #536).
                let t = crate::clock::local_at(*at)
                    .map(|t| when_text(t.naive_local()))
                    .unwrap_or_default();
                format!("{t}  {text}")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The file at its place is the one the user chose to replace (`replace_file`): the engine
    /// replaces it as the download completes. Its place moved since (renamed, numbered): no.
    pub fn replaces(&self) -> bool {
        self.replace_file.as_ref() == Some(&self.dest)
    }

    /// Can it be downloaded again from the start (Redownload)? A file download that isn't
    /// running. Not a torrent (its pieces are checked against their hashes: Recheck files finds
    /// and fetches the damaged ones, and its data keeps seeding), a video (its file is yt-dlp's to
    /// make), a gallery (gallery-dl fetches only the files not there yet: Download Now does
    /// that), nor a torrent through a debrid account (the service's files, #44). Nor one whose
    /// unfinished file is being moved (`move_from`, #1739): its part file is on its way.
    pub fn can_redownload(&self) -> bool {
        self.live.is_none()
            && self.move_from.is_none()
            && self.torrent.is_none()
            && self.video.is_none()
            && self.gallery.is_none()
            && self.remote.is_none()
            && self.zip.is_none()
    }

    /// What tells where this row's files are (its place, its kind, the files it wrote), for a
    /// look at the disk on a thread other than the window's (#743): no live download, no log.
    pub fn place_copy(&self) -> Item {
        let mut c = Item::new(self.id, self.url.clone(), self.dest.clone(), self.category);
        c.file_name.clone_from(&self.file_name);
        c.status = self.status;
        c.downloaded = self.downloaded;
        c.list_bytes = self.list_downloaded();
        c.list_tick = self.list_tick;
        c.video.clone_from(&self.video);
        c.torrent.clone_from(&self.torrent);
        c.gallery.clone_from(&self.gallery);
        c.zip.clone_from(&self.zip);
        c.remote.clone_from(&self.remote);
        c.preexisting_folder = self.preexisting_folder;
        c.written_files.clone_from(&self.written_files);
        c.number_at_start = self.number_at_start;
        c.state_here.clone_from(&self.state_here);
        c.live_copy = self.live.is_some() || self.live_copy;
        c
    }

    /// A new, not yet started download (queued state, nothing on disk).
    pub fn new(id: u64, url: Url, dest: PathBuf, category: Category) -> Self {
        Item {
            id,
            url,
            file_name: dest
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            dest,
            size: None,
            downloaded: 0,
            status: Status::Queued,
            category,
            description: String::new(),
            last_try: None,
            error: None,
            http_unauthorized: false,
            resumable: None,
            checksum: None,
            added: Some(now_stamp()),
            finished: None,
            active_ms: None,
            own_limit: None,
            video: None,
            torrent: None,
            gallery: None,
            zip: None,
            log: Vec::new(),
            browser_file_name: None,
            name_from_url: false,
            number_at_start: false,
            replace_file: None,
            not_replaced: None,
            package: None,
            group: None,
            server: None,
            direct: false,
            remote: None,
            rename_on_complete: None,
            preview_made: Vec::new(),
            preexisting_folder: false,
            moved_away: false,
            referer: None,
            page: None,
            waits_for_address: false,
            refused_by_site: false,
            retry: None,
            retried: 0,
            private_window: false,
            file_url: None,
            own: OwnRequest::default(),
            aria2: None,
            from_package: false,
            live: None,
            torrent_check: None,
            sharing: Default::default(),
            snap: None,
            login: None,
            context: Default::default(),
            notices: Vec::new(),
            preloaded: None,
            side_files: Vec::new(),
            written_files: None,
            state_here: None,
            live_copy: false,
            testing: false,
            test_progress: None,
            damaged: false,
            checksum_warning: None,
            refetched: false,
            move_from: None,
            list_bytes: 0,
            list_tick: None,
        }
    }

    pub(crate) fn needs_http_login(&self) -> bool {
        self.http_unauthorized && self.status == Status::Error && self.live.is_none()
    }

    /// A download of MDM's own engine (not a video, a gallery or a torrent, whose helper or
    /// session keeps its unfinished files): its part file and resume state are all it has on
    /// the disk before it is finished.
    pub fn engine_file(&self) -> bool {
        self.video.is_none()
            && self.gallery.is_none()
            && self.torrent.is_none()
            && self.remote.is_none()
            && self.zip.is_none()
    }

    /// Why Move/Rename (and File Properties → Move) can't take this download now, as a text
    /// marked for translation; None when it can (#1739): a finished download, one not started,
    /// or one of MDM's own engine stopped part-way (its part file and resume state go along, and
    /// it resumes from where it was). The same answer greys the commands and says why.
    pub fn move_refused(&self) -> Option<&'static str> {
        if self.live.is_some() {
            // i18n: tooltip of the greyed Move button in File Properties
            return Some(crate::i18n::mark("Pause the download first"));
        }
        if self.move_from.is_some() {
            // i18n: why a download can't be moved or renamed now: it is being moved already
            return Some(crate::i18n::mark("The download is being moved"));
        }
        if self
            .torrent
            .as_ref()
            .is_some_and(|t| t.shares_folder(&self.dest))
        {
            // i18n: shown when Move or Rename is refused: a torrent saved straight in Save to shares that folder with other files
            return Some(crate::i18n::mark(
                "This torrent shares its destination folder",
            ));
        }
        if self.status == Status::Complete || self.downloaded == 0 || self.engine_file() {
            return None;
        }
        if self.zip.is_some() {
            // i18n: why files being taken out of a ZIP on its server (#1775) can't be moved or renamed yet: those already out are in its folder, the others still to come there
            return Some(crate::i18n::mark(
                "Files taken out of a ZIP can be moved once they're all out",
            ));
        }
        Some(if self.torrent.is_some() || self.remote.is_some() {
            // i18n: why a torrent that isn't finished can't be moved or renamed: the torrent engine writes its pieces into the files where they are
            crate::i18n::mark(
                "A torrent can be moved once it's finished: until then the torrent engine writes its pieces where they are",
            )
        } else {
            // i18n: why a video or an image gallery that isn't finished can't be moved or renamed: yt-dlp, ffmpeg or gallery-dl keep their unfinished files in its folder
            crate::i18n::mark(
                "A video or a gallery can be moved once it's finished: until then its helper programs keep their unfinished files in its folder",
            )
        })
    }
    /// This row's resume state is at its place. `downloaded` can't say: after a crash the list
    /// holds what it held at its last save, often nothing. As read beside the window while that
    /// holds (`state_here`), else from the disk: so never on the window's thread, which asks
    /// [`Item::resume_state_known`] and has it read beside it when that doesn't know.
    pub fn owns_resume_state(&self) -> bool {
        if let Some(here) = self.resume_state_known() {
            return here;
        }
        // The window's thread never waits on the disk (diskwatch.rs); a debug build says so
        // where it is called from, as its disk watch would.
        debug_assert!(
            !crate::diskwatch::on_window_thread(),
            "a resume state read on the window's thread"
        );
        let state = mdm_engine::state::state_path(&self.dest);
        mdm_engine::state::ResumeState::load(&state).is_ok_and(|s| s.url == self.url)
    }

    /// [`Item::owns_resume_state`] as far as it is known without the disk: read beside the window
    /// for its place now (or taken as its own while that read is under way); None when not.
    pub fn resume_state_known(&self) -> Option<bool> {
        match &self.state_here {
            Some((at, here)) if *at == self.dest => Some(*here),
            _ => None,
        }
    }

    /// Whether this row has its place on the disk: running, part-way (its pieces and resume
    /// state are there), or finished with the file still there. A row not started yet holds
    /// nothing: several may wait under one name, and the first to start keeps it.
    pub fn holds_place(&self) -> bool {
        self.live.is_some()
            || self.live_copy
            || if self.status == Status::Complete {
                self.dest.exists()
            } else {
                self.downloaded > 0 || self.owns_resume_state()
            }
    }

    /// Pull the engine's snapshot into the row. Returns true when the download just ended.
    pub fn poll(&mut self) -> bool {
        let Some(live) = &mut self.live else {
            return false;
        };
        account(
            &mut live.active_at_us,
            &mut self.active_ms,
            awake_us(),
            live.from,
            live.waiting,
        );
        // Before the snapshot, not after: a live stream recording or being saved as this is read
        // can only show, in the snapshot taken next, more recorded, 0 (its run over, being
        // saved) or its file's size (saved). Read after, a save begun or ended in between would
        // show 0 for one look, unheld, and its file's size counted again by the download limit.
        let live_now = live.dl.live_state();
        let s = live.dl.snapshot();
        // The service's id for a torrent sent to it (#44), kept to continue after a restart.
        if let (Job::Remote(r), Some(spec)) = (&*live.dl, self.remote.as_mut())
            && spec.transfer.is_none()
        {
            spec.transfer = r.transfer();
        }
        // The files picked out of a ZIP that are out (#1775): kept, so a stop and a start go on
        // with the others, and known as this download's.
        if let (Job::Zip(z), Some(spec)) = (&*live.dl, self.zip.as_mut()) {
            for (name, path) in z.done() {
                if !spec.done.contains(&name) {
                    spec.done.push(name);
                    add_written(self.written_files.get_or_insert_with(Vec::new), vec![path]);
                }
            }
        }
        if let Some(server) = &s.server {
            self.server = Some(crate::whereis::Seen::from(server));
        }
        // A video's file address (#795): its first stream's, once the engine downloads it.
        if self.video.is_some() && !live.addressed && s.url != self.url {
            live.addressed = true;
            self.file_url = Some(s.url.clone());
        }
        live.waiting = waiting_to_retry(&s);
        self.downloaded = shown_downloaded(live_now, s.downloaded, self.downloaded);
        // The list's % and downloaded bytes change on the steady progress clock, not on
        // every frame: a frame for every mouse movement must not make them race.
        let tick = progress_tick(Instant::now());
        if self.list_tick != Some(tick) {
            self.list_tick = Some(tick);
            self.list_bytes = self.downloaded;
        }
        self.size = size_after(s.state, s.size, s.downloaded, self.size);
        self.resumable = s.resumable.or(self.resumable);
        if let Some(f) = &s.file {
            // Named now: a later start from scratch keeps this name, and its file is its own.
            let guessed = std::mem::take(&mut self.name_from_url);
            self.number_at_start = false;
            if *f != self.dest {
                // It was to replace the file at its place as it completed, and the engine saved
                // it beside instead: that file couldn't be replaced (open in another program),
                // and both stay (#1698).
                // (`Item::replaces`, by its fields: `live` is borrowed.)
                if s.state == State::Done && self.replace_file.as_ref() == Some(&self.dest) {
                    self.not_replaced = Some(self.dest.clone());
                }
                // The file as saved (a video's real extension, a numbered duplicate, the name
                // the server gave).
                self.dest = f.clone();
                if let Some(name) = f.file_name() {
                    self.file_name = name.to_string_lossy().into_owned();
                }
                // The guess's category was the address's: the real name's now (the file stays
                // in the folder it was started in).
                if guessed {
                    let host = site_host(
                        self.page.as_deref(),
                        self.referer.as_deref(),
                        self.url.as_str(),
                    );
                    self.category = Category::of_site(&self.file_name, host.as_deref());
                }
            }
        }
        if self.torrent.is_none() && every_byte_in(&s) {
            // Every byte in (#736): nothing comes in while the last of it is written out, the
            // file checked, joined or named; the rate the download ended on isn't one any more.
            let arrived = live.dl.arrived(self.downloaded);
            live.speed.clear(Instant::now(), arrived, self.downloaded);
        } else {
            // A torrent's files being checked: the pace they are read at, measured apart from
            // the one its bytes arrive at.
            let checking = matches!(&*live.dl, Job::Torrent(_)) && s.state == State::Verifying;
            let arrived = if checking {
                Some(self.downloaded)
            } else {
                live.dl.arrived(self.downloaded)
            };
            if checking != live.checking {
                live.checking = checking;
                live.speed.clear(Instant::now(), arrived, self.downloaded);
            }
            live.speed.read(Instant::now(), arrived, self.downloaded);
        }
        let seen = live.seen;
        for e in s.events.iter().filter(|e| e.seq > seen) {
            let at =
                e.at.duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs() as i64);
            live.seen = e.seq;
            push_log(&mut self.log, at, e.text.clone());
        }
        self.http_unauthorized = s.state == State::Failed
            && matches!(&*live.dl, Job::File(_))
            && matches!(&s.failure, Some(mdm_engine::Error::Status(code)) if *code == reqwest::StatusCode::UNAUTHORIZED)
            && matches!(self.url.scheme(), "http" | "https")
            && self.url.origin() == s.url.origin();
        self.snap = Some(s.clone());
        let ended = match s.state {
            State::Probing
            | State::Downloading
            | State::Verifying
            | State::Merging
            | State::Completing => None,
            State::Done => Some(Status::Complete),
            // Stopped, its last bytes and state still being written (#1328): stopped for the
            // list now; a start at its place waits for them in the engine.
            State::Stopping | State::Cancelled => Some(Status::Stopped),
            State::Failed => Some(Status::Error),
        };
        match ended {
            Some(status) => {
                let failed_now = status == Status::Error && self.status != Status::Error;
                // The reason in English, for the log: the engine's failure, else the helper's.
                let reason = failed_now.then(|| {
                    s.failure
                        .as_ref()
                        .map(ToString::to_string)
                        .or_else(|| s.error.clone())
                        .map_or_else(|| "no reason given".to_owned(), |r| without_queries(&r))
                });
                self.status = status;
                // A file's address that no longer gives it (expired, refused): it waits for a
                // fresh one, which the browser's next download of the file gives it.
                if failed_now
                    && self.video.is_none()
                    && !self.is_private_window()
                    && crate::freshlink::expiring_site(&self.url)
                    && s.failure
                        .as_ref()
                        .is_some_and(mdm_engine::Error::wants_new_address)
                {
                    self.waits_for_address = true;
                }
                self.refused_by_site =
                    failed_now && matches!(s.failure, Some(mdm_engine::Error::BotCheck));
                // In the interface language; the engine's English when it gave no failure.
                self.error = s.failure.as_ref().map(crate::errors::describe).or(s.error);
                if self.video.is_some()
                    && self.is_private_window()
                    && let Some(error) = self
                        .error
                        .as_ref()
                        .and_then(|e| crate::videodlg::private_auth_error(e))
                {
                    self.error = Some(error);
                }
                // Why it failed, in the log too, once (#1262: 0.5.2's log said nothing of a
                // video yt-dlp couldn't download, only the progress window did). The site's
                // name, not its address: a log is attached to reports, and addresses carry
                // tokens.
                if let Some(reason) = reason {
                    tracing::warn!(
                        "download {} failed ({}{}): {reason}",
                        self.id,
                        if self.video.is_some() {
                            "a video, "
                        } else {
                            ""
                        },
                        self.url.host_str().unwrap_or("no host"),
                    );
                }
                // A video's streams kept after its merge failed: its own, for Delete.
                if let Some(Job::Video { job, .. }) = self.live.as_ref().map(|l| &*l.dl)
                    && let Some(v) = self.video.as_mut()
                {
                    v.parts = job.progress().merge_failed.unwrap_or_default();
                }
                // The part files a program held as a stream's pieces were all in (#2541: a
                // player Preview opened, before a Stop or not, or any other program): copied to
                // the stream's file, they are Preview's leftovers, removed once it lets go. Taken
                // as the run ends, whatever ended it, so none is missed.
                if let Some(Job::Video { job, .. }) = self.live.as_ref().map(|l| &*l.dl) {
                    keep_leftovers(&mut self.preview_made, job.preview_kept());
                }
                if status == Status::Complete {
                    self.finished = Some(now_stamp());
                    self.downloaded = self.size.unwrap_or(self.downloaded);
                    // Replaced (or kept, when it couldn't be): the file there now is its own.
                    self.replace_file = None;
                }
                // The run is over: the list shows its bytes as they are at once (100 % when
                // complete), and a later start, a new destination or Recheck never shows the
                // old % again from the tick of the run just ended (#1441).
                self.list_tick = None;
                // A video and its subtitles (#68), already marked as downloaded from the web by
                // its job, before it said it was done (#1103).
                let mut notices = Vec::new();
                if status == Status::Complete
                    && let Some(Job::Video { job, url }) = self.live.as_ref().map(|l| &*l.dl)
                {
                    let done = job.progress();
                    // The subtitles the site wouldn't give: said in the log and the Download
                    // complete window (the video is saved all the same).
                    if matches!(url.scheme(), "http" | "https") {
                        let site = url.host_str().unwrap_or("").trim_start_matches("www.");
                        notices = done
                            .sub_problems
                            .iter()
                            .map(|p| sub_notice(p, site))
                            .collect();
                    }
                    self.side_files = done.side_files;
                    if let Some(v) = self.video.as_mut()
                        && !done.chapter_files.is_empty()
                    {
                        v.chapter_files = done.chapter_files;
                    }
                }
                // A gallery's files (#58), already marked by its job as the video's are.
                if status == Status::Complete
                    && let Some(Job::Gallery { job, .. }) = self.live.as_ref().map(|l| &*l.dl)
                {
                    let known = job.known_files();
                    add_written(self.written_files.get_or_insert_with(Vec::new), known);
                }
                if status == Status::Complete
                    && let Some(Job::Remote(r)) = self.live.as_ref().map(|l| &*l.dl)
                {
                    if r.preexisting_folder() {
                        self.preexisting_folder = true;
                    }
                    let saved = r.saved_files();
                    add_written(self.written_files.get_or_insert_with(Vec::new), saved);
                }
                // Complete though its server's own checksum didn't match (#2064): kept, and said
                // in its row, its log and Download complete. Each completion says it anew.
                if status == Status::Complete {
                    self.checksum_warning = s.checksum_warning;
                    if let Some(warning) = self.checksum_warning_text(false) {
                        self.note(warning);
                    }
                }
                for n in &notices {
                    self.note(n.clone());
                }
                self.notices = notices;
                self.live = None;
                // The session's last check numbers belong to the run just ended (a finished
                // torrent leaves the session): not left saying "Checking" until the next tick.
                self.torrent_check = None;
                true
            }
            None => false,
        }
    }

    /// It failed because the site sent a web page where its file was expected (a file host's
    /// countdown or captcha, #701): the browser gets past it, so the progress window offers to
    /// open the link there. As its last run ended (the engine's failure, this session only).
    pub fn got_web_page(&self) -> bool {
        self.status == Status::Error
            && self.live.is_none()
            && self.snap.as_ref().is_some_and(|s| {
                s.state == State::Failed && matches!(s.failure, Some(mdm_engine::Error::GotWebPage))
            })
    }

    /// It failed because the server's answer was no larger than a web page where the browser's
    /// file was larger than any (#1460): the progress window explains it in full under "Error",
    /// as a site's page. As its last run ended (this session only).
    pub fn got_other_answer(&self) -> bool {
        self.status == Status::Error
            && self.live.is_none()
            && self.snap.as_ref().is_some_and(|s| {
                s.state == State::Failed
                    && matches!(s.failure, Some(mdm_engine::Error::NotTheFile { .. }))
            })
    }

    /// Its last run failed joining a video's streams and kept them for Resume
    /// ([`VideoSpec::parts`]): the progress window explains it in full under "Error", as a
    /// site's page (#701).
    pub fn merge_failed(&self) -> bool {
        self.status == Status::Error && self.video.as_ref().is_some_and(|v| !v.parts.is_empty())
    }

    /// Where its file comes from, the windows' "Address" (#795): a running video's stream under
    /// way (its page until the engine has one), a stopped or finished one's first stream of its
    /// last run; a file's (and a video's never downloaded) own address.
    pub fn file_address(&self) -> &Url {
        if self.video.is_none() {
            return &self.url;
        }
        match (&self.live, &self.snap) {
            (Some(_), Some(s)) => &s.url,
            _ => self.file_url.as_ref().unwrap_or(&self.url),
        }
    }

    /// The web page it was obtained from (#795): a video's or a gallery's is its own address
    /// (the page yt-dlp, gallery-dl look up); a file's the page the browser started it from
    /// (#607), else the one it sent as its referer (an older extension's, Import's, File
    /// Properties'). Refresh download address opens it. A site's address alone (a Referer a
    /// referrer policy cut, `https://host/`) only when none of them names a page on it.
    pub fn web_page(&self) -> Option<&str> {
        if self.video.is_some() || self.gallery.is_some() {
            return Some(self.url.as_str());
        }
        let known = [
            self.page.as_deref(),
            self.context.referer.as_deref(),
            self.referer.as_deref(),
        ];
        let mut known = known.into_iter().flatten().filter(|r| !r.is_empty());
        let first = known.clone().next()?;
        Some(known.find(|r| !site_only(r)).unwrap_or(first))
    }

    /// The referer sent with it from now on (the browser's, File Properties'): the request's
    /// copy and the list's together (#795).
    pub fn set_referer(&mut self, referer: Option<String>) {
        self.referer = referer.clone().filter(|r| !r.is_empty());
        self.context.referer = referer;
    }

    /// Why yt-dlp downloads this running video itself (#769), once it has found out: MDM's engine
    /// downloads every other one.
    pub fn video_helper(&self) -> Option<mdm_tools::streams::Helper> {
        match self.live.as_ref().map(|l| &*l.dl) {
            Some(Job::Video { job, .. }) => job.helper(),
            _ => None,
        }
    }

    /// What Preview plays of this running video now (#2541): its stream under way in pieces,
    /// joined so far from its start; or why nothing (nothing runs: not yet).
    pub fn video_preview(&self) -> Result<mdm_tools::pieces::Growing, mdm_tools::video::NoPreview> {
        match self.live.as_ref().map(|l| &*l.dl) {
            Some(Job::Video { job, .. }) => job.preview(),
            _ => Err(mdm_tools::video::NoPreview::NotYet),
        }
    }

    /// A running live stream's download: recording, or its recording being saved
    /// ([`Job::live_state`]); `None` when nothing runs.
    pub fn live_state(&self) -> Option<mdm_tools::video::LiveState> {
        self.live.as_ref().and_then(|l| l.dl.live_state())
    }

    /// Running, an answer with no length that can't be resumed (an internet radio, a camera
    /// feed, #1780): its progress window's Pause button reads "Stop and keep" and keeps what
    /// arrived as its finished file (`Job::keep`); its other stops keep nothing. As its last
    /// snapshot says.
    pub fn endless(&self) -> bool {
        matches!(self.live.as_ref().map(|l| &*l.dl), Some(Job::File(_)))
            && self
                .snap
                .as_ref()
                .is_some_and(mdm_engine::Snapshot::endless)
    }

    /// Resume / Download Now may start it: not running, and not finished (a gallery finished
    /// may start again: it fetches the files not there yet, #58).
    pub fn can_start(&self) -> bool {
        self.live.is_none()
            && (matches!(
                self.status,
                Status::Queued | Status::Stopped | Status::Error
            ) || (self.status == Status::Complete && self.gallery.is_some()))
    }

    /// The speed shown (bytes a second): the list's Transfer rate, the progress window's, the
    /// total in the status strip and the tray's tip all show this one ([`Speed`]).
    pub fn rate(&self) -> f64 {
        self.live
            .as_ref()
            .filter(|l| !l.checking)
            .map_or(0.0, |l| l.speed.shown())
    }

    /// The time left (seconds) at the speed shown, while it downloads with a known size.
    pub fn seconds_left(&self) -> Option<f64> {
        if self.status != Status::Downloading || self.past_last_byte() {
            return None;
        }
        let size = self.size?;
        self.live.as_ref()?.speed.seconds_left(size)
    }

    /// How much has come, 0 to 1, or None without a size to take a share of (a live stream,
    /// some HLS, a server that doesn't say): no percentage rather than 0 %. A video reads at
    /// most 99.9 % until the file is finished: another stream or the merge may still follow
    /// (#344), and the sizes beside it stay the real ones.
    pub fn fraction(&self) -> Option<f64> {
        self.fraction_of(self.downloaded)
    }

    /// [`Item::fraction`] for `downloaded` bytes.
    fn fraction_of(&self, downloaded: u64) -> Option<f64> {
        let total = self.size.filter(|t| *t > 0)?;
        let f = (downloaded as f64 / total as f64).clamp(0.0, 1.0);
        Some(if self.video.is_some() && self.status != Status::Complete {
            f.min(mdm_tools::video::MAX_WHILE_RUNNING)
        } else {
            f
        })
    }

    /// The downloaded bytes the list shows: while it runs, the bytes read on the last tick
    /// of the steady progress clock ([`SHOWN_PROGRESS_EVERY`]), not the bytes as they are
    /// on this frame — a frame for every mouse movement would otherwise make them race.
    /// Before the first tick, or once it is not running, the bytes as they are: a tick left
    /// over from a run must not keep showing an old % after the download stops, a new
    /// destination is chosen, Recheck runs, or it is downloaded again (#1441).
    pub fn list_downloaded(&self) -> u64 {
        if self.status == Status::Downloading && self.list_tick.is_some() {
            self.list_bytes
        } else {
            self.downloaded
        }
    }

    /// The list's %: [`Item::fraction`] of the bytes the list shows ([`Item::list_downloaded`]),
    /// so it changes on the same steady clock, whatever the mouse does.
    pub fn list_fraction(&self) -> Option<f64> {
        self.fraction_of(self.list_downloaded())
    }

    /// The Status column: `13.38%`, `Complete`, `Error`, or blank.
    /// A torrent at its debrid service (#44), before its files come, or a file-host link whose file
    /// the service fetches first (TorBox): "45% at Real-Debrid" (the percentage first: the list's
    /// Status column is narrow).
    pub fn at_service(&self) -> Option<String> {
        let (service, progress) = match self.live.as_ref().map(|l| &*l.dl) {
            Some(Job::Remote(r)) => r.at_service().map(|(s, p)| (s.to_owned(), p))?,
            Some(_) => self.snap.as_ref()?.at_service.clone()?,
            None => return None,
        };
        let service = service.as_str();
        Some(crate::i18n::fmt(
            // i18n: a torrent's status while the user's debrid service downloads it, before MDM gets its files; {service} the service ("Real-Debrid"), {percent} how far it is ("45%")
            crate::i18n::t("{percent} at {service}"),
            &[
                ("service", service),
                (
                    "percent",
                    &progress.map_or_else(|| "...".to_owned(), |p| percent(p as f64)),
                ),
            ],
        ))
    }

    /// "Checking 42%" while a torrent's files are read and checked (added over files already
    /// there, Recheck): a running one from its live numbers (librqbit counts the bytes checked),
    /// one not running from the session's (`torrent_check`, every 2 s). Whole percents: the
    /// list's Status column is narrow.
    pub fn torrent_checking(&self) -> Option<String> {
        self.torrent.as_ref()?;
        let (checked, total) = match (&self.live, &self.snap) {
            (Some(_), Some(s)) if s.state == State::Verifying => {
                (s.downloaded, s.size.unwrap_or(0))
            }
            (Some(_), _) => return None,
            (None, _) => self.torrent_check?,
        };
        let ratio = if total > 0 {
            checked as f64 / total as f64
        } else {
            0.0
        };
        Some(checking(&crate::i18n::percent(ratio.min(1.0), 0)))
    }

    /// After the last byte, while the file is checked against its checksum or a video's
    /// streams are joined (#736): "Verifying... (45%)", "Merging...", with how far it is when
    /// that's known. `short`: the list's Status column, one short word and how far, "Checking
    /// 45%" (as a torrent's check) and "Merging 45%" ("Merging ..." before that is known); the
    /// column is wide enough for them in the interface language and font ([`crate::list::status_width`]). The
    /// cell's tip and a screen reader say it whole ([`crate::list::Row::status_whole`]).
    pub fn finishing(&self, short: bool) -> Option<String> {
        if let Some(testing) = self.archive_testing(short) {
            return Some(testing);
        }
        let s = self.snap.as_ref()?;
        if !matches!(s.state, State::Verifying | State::Merging) {
            return None;
        }
        let percent = s
            .finishing
            .map(|f| crate::i18n::percent(f.clamp(0.0, 1.0), 0));
        let verifying = s.state == State::Verifying;
        Some(match (short, percent) {
            // As "... at Real-Debrid" before its service says how far.
            (true, percent) => {
                let percent = percent.as_deref().unwrap_or("...");
                if verifying {
                    checking(percent)
                } else {
                    merging(percent)
                }
            }
            (false, Some(percent)) => crate::i18n::fmt(
                if verifying {
                    // i18n: a download's status while the finished file is checked against its checksum; {percent} how much is checked, e.g. "45%"
                    crate::i18n::t("Verifying... ({percent})")
                } else {
                    // i18n: a video's status while its picture and sound are joined into one file (ffmpeg); {percent} how far, e.g. "45%"
                    crate::i18n::t("Merging... ({percent})")
                },
                &[("percent", &percent)],
            ),
            (false, None) if verifying => {
                // i18n: a download's status while the finished file is checked against its checksum
                crate::i18n::t("Verifying...").to_owned()
            }
            (false, None) => {
                // i18n: a video's status while its picture and sound are joined into one file (ffmpeg)
                crate::i18n::t("Merging...").to_owned()
            }
        })
    }

    /// While its archive is tested before the download counts as done (#1661): "Checking 45%"
    /// (`short`, the list's Status column, as a checksum's check) or "Testing the archive...
    /// (45%)", with how far it is once its test runs.
    fn archive_testing(&self, short: bool) -> Option<String> {
        if !self.testing || self.status != Status::Complete {
            return None;
        }
        let percent = self.test_progress.as_ref().map(|p| {
            let done = p.load(std::sync::atomic::Ordering::Relaxed).min(1000);
            crate::i18n::percent(f64::from(done) / 1000.0, 0)
        });
        Some(match (short, percent) {
            (true, percent) => checking(percent.as_deref().unwrap_or("...")),
            (false, Some(percent)) => crate::i18n::fmt(
                // i18n: a download's status while its archive (zip, 7z, rar) is read back and checked before the download counts as done; {percent} how far, e.g. "45%"
                crate::i18n::t("Testing the archive... ({percent})"),
                &[("percent", &percent)],
            ),
            (false, None) => crate::i18n::t("Testing the archive...").to_owned(),
        })
    }

    /// Its archive's last test found it damaged (#1661): "Damaged" in the list's Status column
    /// (`short`), whole for its tip and a screen reader.
    pub fn damaged_text(&self, short: bool) -> Option<String> {
        if !self.damaged || self.status != Status::Complete || self.testing {
            return None;
        }
        Some(if short {
            // i18n: a download's status: its archive's test (Options → Archives) found it damaged. One short word: the list's Status column is narrow
            crate::i18n::t("Damaged").to_owned()
        } else {
            crate::i18n::t(
                // i18n: a download's status, whole (the Status cell's tip): its archive's test found it damaged; "Redownload" is the right-click command
                "Damaged: its archive test found errors. Right-click → Redownload downloads it again",
            )
            .to_owned()
        })
    }

    /// It completed though the file doesn't match the checksum its server announced (#2064):
    /// "Checksum warning" in the list's Status column (`short`), whole for its tip, Properties,
    /// its log and Download complete.
    pub fn checksum_warning_text(&self, short: bool) -> Option<String> {
        let algo = self.checksum_warning?;
        if self.status != Status::Complete || self.testing || self.damaged {
            return None;
        }
        Some(if short {
            // i18n: a download's status: it finished, but the checksum its server announced didn't match its file (the file is kept). Short: the list's Status column is narrow
            crate::i18n::t("Checksum warning").to_owned()
        } else {
            crate::i18n::fmt(
                crate::i18n::t(
                    // i18n: a download's status, whole (the Status cell's tip, Properties, the log, Download complete): it finished, but the checksum its server announced didn't match the file, which is kept. "Check it": the user can verify the file against a checksum they trust (right-click → Verify checksum...)
                    "Downloaded, but the server's {algorithm} checksum didn't match; the file may still be fine. Check it if it matters",
                ),
                &[("algorithm", algo.name())],
            )
        })
    }

    /// Every byte is in (#736): no rate and no time left, as once it is complete.
    pub fn past_last_byte(&self) -> bool {
        self.torrent.is_none() && self.snap.as_ref().is_some_and(every_byte_in)
    }

    /// The icon before its status (#2008), for what [`Item::status_text`] says: being moved,
    /// checked or joined is still under way; an archive found damaged is a failure; a finished
    /// torrent connected to peers is seeding. (A file kept though its server's checksum didn't
    /// match is complete: the list draws the warning mark in its place, #2064.)
    pub fn status_icon(&self) -> crate::icons::StatusIcon {
        use crate::icons::StatusIcon as S;
        if self.move_from.is_some()
            || self.torrent_checking().is_some()
            || self.finishing(true).is_some()
        {
            return S::Checking;
        }
        if self.damaged_text(true).is_some() {
            return S::Error;
        }
        match self.status {
            Status::Complete
                if self
                    .torrent
                    .as_ref()
                    .is_some_and(|t| t.peers > 0 || t.up_speed > 0.0) =>
            {
                S::Seeding
            }
            Status::Complete => S::Complete,
            Status::Error => S::Error,
            Status::Queued => S::Queued,
            Status::Stopped => S::Paused,
            Status::Downloading => S::Downloading,
        }
    }

    /// "Retrying in 16 s (1 of 3)": a failed download about to start again by itself (#2694),
    /// as its row and its progress window say it.
    pub fn retry_text(&self, now: Instant) -> Option<String> {
        let r = self
            .retry
            .as_ref()
            .filter(|_| self.status == Status::Error)?;
        let left = r.at.saturating_duration_since(now);
        let secs = left.as_secs() + u64::from(left.subsec_millis() > 0);
        Some(crate::i18n::fmt(
            // i18n: a download's status (#2694): it failed for a reason that may pass (the network, a busy server) and starts again by itself in {n} seconds; this is try {try} of the {of} set in Options → Connection
            crate::i18n::t("Retrying in {n} s ({try} of {of})"),
            &[
                ("n", &crate::i18n::integer(secs)),
                ("try", &crate::i18n::integer(u64::from(r.try_no))),
                ("of", &crate::i18n::integer(u64::from(r.of))),
            ],
        ))
    }

    /// A video that runs and has no byte yet from this run: what it does meanwhile, whole
    /// ("Getting the video…" while its page is read, "Starting the video's download…" once it is
    /// in hand), with a busy sign beside it, in place of figures that would all say 0. None
    /// once its streams come (the engine's connections then say how they go).
    pub fn video_start(&self) -> Option<&'static str> {
        if self.status != Status::Downloading {
            return None;
        }
        match self.stage()? {
            stage @ (Stage::GettingVideo | Stage::Starting) => stage.label(),
            _ => None,
        }
    }

    pub fn status_text(&self) -> String {
        if self.move_from.is_some() {
            // i18n: a download's status: its unfinished file is being moved to another folder
            return crate::i18n::t("Moving...").into();
        }
        if let Some(at) = self.at_service() {
            return at;
        }
        if let Some(checking) = self.torrent_checking() {
            return checking;
        }
        if let Some(finishing) = self.finishing(true) {
            return finishing;
        }
        if let Some(damaged) = self.damaged_text(true) {
            return damaged;
        }
        if let Some(warning) = self.checksum_warning_text(true) {
            return warning;
        }
        // A finished torrent being shared, or its sharing paused (#2577).
        if self.status == Status::Complete
            && self.torrent.is_some()
            && let Some(sharing) = self.sharing.text()
        {
            return sharing;
        }
        if let Some(retrying) = self.retry_text(Instant::now()) {
            return retrying;
        }
        // A video before its first byte: "Starting..." rather than a blank cell (its tip says
        // it whole, `video_start`); once some of it is in, its share as before.
        if self.video_start().is_some() && self.list_downloaded() == 0 {
            // i18n: a video download's status in the list's narrow Status column, before its first byte (its page read, its streams chosen, the first connection made)
            return crate::i18n::t("Starting...").into();
        }
        match self.status {
            // i18n: a download's status (state it is in, not a command): finished
            Status::Complete => crate::i18n::t("Complete").into(),
            // i18n: a download's status (state it is in, not a command): it failed
            Status::Error => crate::i18n::t("Error").into(),
            // Where IDM leaves the cell blank (nothing yet, or no size to take a share of), it
            // says what the download is doing.
            // i18n: a download's status (state it is in, not a command): waiting in a queue for its turn
            Status::Queued if self.downloaded == 0 => crate::i18n::t("Waiting").into(),
            _ => match (self.list_fraction(), self.status) {
                (Some(f), _) => percent(f),
                // i18n: a download's status (state it is in, not a command): stopped by the user
                (_, Status::Stopped) => crate::i18n::t("Stopped").into(),
                (_, Status::Queued) => crate::i18n::t("Waiting").into(),
                // No size to take a share of: how much has come (it looked idle).
                (_, Status::Downloading) if self.list_downloaded() > 0 => {
                    size_list(self.list_downloaded())
                }
                _ => String::new(),
            },
        }
    }

    pub fn time_left(&self) -> String {
        self.seconds_left().map_or(String::new(), time)
    }

    /// Flush active download time up to `now_us` and stop counting for this session (used at exit).
    pub fn freeze_active(&mut self, now_us: u64) {
        if let Some(live) = &mut self.live {
            account(
                &mut live.active_at_us,
                &mut self.active_ms,
                now_us,
                live.from,
                live.waiting,
            );
            live.active_at_us = None;
        }
    }

    /// Accumulated active download time in milliseconds, or `None` if never tracked.
    pub fn active_ms(&self) -> Option<u64> {
        self.active_ms
            .or_else(|| self.live.as_ref()?.active_at_us.map(|_| 0))
    }

    /// The "Download duration" column's text (`MM:SS` or `HH:MM:SS`), blank when unmeasured.
    pub fn duration_text(&self) -> String {
        self.active_ms().map_or(String::new(), duration)
    }

    /// Its average speed, bytes/s (#2433): what came in over its active time ([`Self::active_ms`]).
    /// None while nothing is measured: no active time yet (a download from before #2116 too) or
    /// nothing in.
    pub fn average_rate(&self) -> Option<f64> {
        average_rate(self.downloaded, self.active_ms()?)
    }

    /// The "Average speed" column's text, blank when unmeasured.
    pub fn average_rate_text(&self) -> String {
        self.average_rate().map_or(String::new(), rate)
    }

    /// How long it took (#2433), as the dialogs write times ("6 min 12 sec"): its active time,
    /// None when unmeasured (a download from before the time was kept shows nothing).
    pub fn time_taken(&self) -> Option<String> {
        self.active_ms().map(|ms| time(ms as f64 / 1000.0))
    }
}

/// A web address that is a site's only (`https://host/`, no path, query or fragment): what a
/// referrer policy leaves of the page a download was started from ([`Item::web_page`]).
fn site_only(address: &str) -> bool {
    Url::parse(address)
        .is_ok_and(|u| u.path() == "/" && u.query().is_none() && u.fragment().is_none())
}

/// What a running download shows as downloaded: `now`, its job's; a live stream recording or
/// being saved (`live`, read before `now`) never less than `shown`. Its recording being saved, its
/// run is over and what it recorded no longer counts in its progress (0 until its file is
/// there): what it got stays, for the window and for the download limit, which counts only what
/// is more than before (`Quota::record`) and would count the recording again as it came back.
fn shown_downloaded(live: Option<mdm_tools::video::LiveState>, now: u64, shown: u64) -> u64 {
    if live.is_some() { now.max(shown) } else { now }
}

/// Every byte of a download is in (#736): the last of it is written out (its whole size
/// received and no connection receiving or connecting, as the progress window's "Finishing..."),
/// the file checked, a video's streams joined, or the file named. Nothing comes in any more.
fn every_byte_in(s: &mdm_engine::Snapshot) -> bool {
    use mdm_engine::download::ConnStatus;
    matches!(
        s.state,
        State::Verifying | State::Merging | State::Completing
    ) || (s.state == State::Downloading
        && s.size.is_some_and(|t| t > 0 && s.downloaded >= t)
        && !s
            .connections
            .iter()
            .any(|c| matches!(c.status, ConnStatus::Receiving | ConnStatus::Connecting)))
}

/// The list's Status column while a torrent's files or a finished file are checked (against
/// the torrent's hashes, against a checksum): one short word and how far (#736).
pub fn checking(percent: &str) -> String {
    crate::i18n::fmt(
        // i18n: the list's Status column while a torrent's files or a finished file are checked (against the torrent's hashes or a checksum); {percent} how much is checked, e.g. "42%". One short word: the column is narrow
        crate::i18n::t("Checking {percent}"),
        &[("percent", percent)],
    )
}

/// The list's Status column while a video's picture and sound are joined: one short word and
/// how far (#736).
pub fn merging(percent: &str) -> String {
    crate::i18n::fmt(
        // i18n: the list's Status column while a video's picture and sound are joined into one file (ffmpeg); {percent} how far, e.g. "45%". One short word: the column is narrow
        crate::i18n::t("Merging {percent}"),
        &[("percent", percent)],
    )
}

/// The "Last Try Date" and "Added" columns as stored, e.g. `Oct 28 21:44:12 2026` (the list's
/// format; read back by `stamp_time`).
pub fn now_stamp() -> String {
    crate::clock::now().format(STAMP).to_string()
}

const STAMP: &str = "%b %d %H:%M:%S %Y";

/// A stored stamp as a time (local), for sorting and for `date_text`.
pub fn stamp_time(stored: &str) -> Option<chrono::NaiveDateTime> {
    chrono::NaiveDateTime::parse_from_str(stored.trim(), STAMP).ok()
}

/// A stored stamp as the list shows it: in the formats chosen in Options → Regional; else IDM's
/// own text in English (on the system's 12- or 24-hour clock), and the user's Windows region
/// format in other languages (its digits and order; month names would be in the region's
/// language).
pub fn date_text(stored: &str) -> String {
    let Some(t) = stamp_time(stored) else {
        return stored.to_owned();
    };
    when_text(t)
}

/// A local time as the interface writes dates and times (Options → Regional; IDM's text in
/// English, on the system's clock; the Windows region's elsewhere).
pub fn when_text(t: chrono::NaiveDateTime) -> String {
    let formats = crate::regional::current();
    if formats.custom {
        return crate::i18n::ltr(&crate::regional::short_date_time(t));
    }
    if english() {
        return stamp_text(t, formats.clock24);
    }
    #[cfg(windows)]
    if let Some(s) = crate::win32::local_date_time(t) {
        return crate::i18n::ltr(&s);
    }
    crate::i18n::ltr(&crate::regional::short_date_time(t))
}

/// IDM's text for a time, as stored (`Oct 28 21:44:12 2026`) on a 24-hour clock, and with the
/// system's 12-hour clock (#392) `Oct 28 9:44:12 PM 2026`.
fn stamp_text(t: chrono::NaiveDateTime, clock24: bool) -> String {
    use chrono::Timelike;
    format!(
        "{} {} {}",
        t.format("%b %d"),
        crate::regional::time_text(t.hour(), t.minute(), t.second(), clock24),
        t.format("%Y")
    )
}

/// Whether numbers are written IDM's way (English): `7.05 MB`, `13.38%`, `1 min 22 sec`.
/// Every other language writes them as its region does (digits, decimal mark, unit names; D-019).
fn english() -> bool {
    crate::i18n::code() == "en"
}

/// `13.38%` (IDM), or the interface language's percentage (`13,38 %`).
pub fn percent(ratio: f64) -> String {
    crate::i18n::percent(ratio, 2)
}

/// `{n} MB`-style unit text in the interface language (catalog context `unit`).
fn unit(n: f64, decimals: usize, template: &str) -> String {
    crate::i18n::i18n().measure(crate::i18n::lang(), n, decimals, template)
}

/// A size's or speed's unit: the largest whose number stays under 1024 as it is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Measure {
    Bytes,
    Kb,
    Mb,
    Gb,
}

/// `v` in `step`s, rounded as `decimals` digits show it: a value that would print as 1024 of a
/// unit belongs in the next one (1048575 bytes is "1.00 MB", not "1024.00 KB").
fn shown(v: f64, step: f64, decimals: usize) -> f64 {
    let scale = 10f64.powi(decimals as i32);
    (v / step * scale).round() / scale
}

/// The unit `size` and `size3` show `v` in, at `decimals` digits.
fn measure(v: f64, decimals: usize) -> Measure {
    let k = 1024.0;
    if shown(v, k * k * k, decimals) >= 1024.0 || shown(v, k * k, decimals) >= 1024.0 {
        Measure::Gb
    } else if shown(v, k, decimals) >= 1024.0 {
        Measure::Mb
    } else if v >= k {
        Measure::Kb
    } else {
        Measure::Bytes
    }
}

/// `7.05 MB`, `412.20 KB`, `1.97 GB` — IDM shows two decimals.
pub fn size(b: u64) -> String {
    let k = 1024.0;
    if !english() {
        let v = b as f64;
        return match measure(v, 2) {
            Measure::Gb => unit(v / (k * k * k), 2, "{n} GB"),
            Measure::Mb => unit(v / (k * k), 2, "{n} MB"),
            Measure::Kb => unit(v / k, 2, "{n} KB"),
            Measure::Bytes => crate::i18n::tn(b, "{n} byte", "{n} bytes"),
        };
    }
    let b = b as f64;
    match measure(b, 2) {
        Measure::Gb => format!("{:.2} GB", b / (k * k * k)), // not translated: English path
        Measure::Mb => format!("{:.2} MB", b / (k * k)),     // not translated: English path
        Measure::Kb => format!("{:.2} KB", b / k),           // not translated: English path
        Measure::Bytes => bytes_text(b),                     // not translated: English path
    }
}

/// `1 Byte`, `2 Bytes`, `0 Bytes` - the English path's words below a kilobyte.
fn bytes_text(n: f64) -> String {
    if n == 1.0 {
        "1 Byte".to_owned()
    } else {
        format!("{n} Bytes")
    }
}

/// `200.000 MB` — the progress dialog uses three decimals (and KB below a kilobyte).
pub fn size3(b: u64) -> String {
    let v = b as f64;
    let k = 1024.0;
    let measure = measure(v, 3);
    if !english() {
        return match measure {
            Measure::Gb => unit(v / (k * k * k), 3, "{n} GB"),
            Measure::Mb => unit(v / (k * k), 3, "{n} MB"),
            Measure::Kb | Measure::Bytes => unit(v / k, 3, "{n} KB"),
        };
    }
    match measure {
        Measure::Gb => format!("{:.3} GB", v / (k * k * k)), // not translated: English path
        Measure::Mb => format!("{:.3} MB", v / (k * k)),     // not translated: English path
        Measure::Kb | Measure::Bytes => format!("{:.3} KB", v / k), // not translated: English path
    }
}

/// Options → Regional → "Show download speeds in bits per second" (#2674): every speed MDM
/// shows (the list, the progress window, the status bar and tray tip, the phone, the remote
/// page, the import review) in Kbit/s, Mbit/s or Gbit/s instead of bytes. Sizes stay in bytes,
/// and so do speed limits, shown and typed (the Speed Limiter's boxes take KBytes/sec whatever
/// this says). Off by default; set from the settings when they load and at Options → OK.
static SPEED_BITS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Show speeds in bits per second from now on (or bytes, `false`).
pub fn set_speed_bits(on: bool) {
    SPEED_BITS.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether speeds show in bits per second (Options → Regional).
pub fn speed_bits() -> bool {
    SPEED_BITS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Bits a second in the units internet lines are sold in: decimal, as providers rate them
/// (1 Mbit/s = 1,000,000 bits a second), so a "100 Mbit/s" line reads 100 Mbit/s here. `bps`
/// is bytes a second; the unit is the largest whose number, as `decimals` digits show it,
/// stays under 1000 (999.9996 Kbit/s at three decimals is "1.000 Mbit/s").
fn bits_text(bps: f64, decimals: usize) -> String {
    let bits = bps * 8.0;
    if shown(bits, 1_000_000.0, decimals) >= 1000.0 {
        bits_in(bits / 1e9, decimals, "{n} Gbit/s")
    } else if shown(bits, 1000.0, decimals) >= 1000.0 {
        bits_in(bits / 1e6, decimals, "{n} Mbit/s")
    } else {
        bits_in(bits / 1e3, decimals, "{n} Kbit/s")
    }
}

/// `n` in a bits unit's `template`, in the interface language's digits and words.
fn bits_in(n: f64, decimals: usize, template: &str) -> String {
    if english() {
        template.replace("{n}", &format!("{n:.decimals$}")) // not translated: English path
    } else {
        unit(n, decimals, template)
    }
}

/// A speed as the phone writes it everywhere (rows, the card, notifications): `487 KB/s`,
/// `1.4 MB/s`, no decimals under a megabyte and one above, in the interface language's digits
/// and unit words ("/sec" shortened to "/s" where the words have it). In bits: `950 Kbit/s`,
/// `11.7 Mbit/s`.
pub fn phone_speed(bps: f64) -> String {
    phone_speed_in(bps, speed_bits())
}

fn phone_speed_in(bps: f64, bits: bool) -> String {
    let bps = if bps > 0.0 { bps } else { 0.0 };
    if bits {
        // Whole Kbit/s under a megabit (as it shows), then one decimal.
        let bits = bps * 8.0;
        return if shown(bits, 1000.0, 0) < 1000.0 {
            bits_in(bits / 1e3, 0, "{n} Kbit/s")
        } else if shown(bits, 1_000_000.0, 1) < 1000.0 {
            bits_in(bits / 1e6, 1, "{n} Mbit/s")
        } else {
            bits_in(bits / 1e9, 1, "{n} Gbit/s")
        };
    }
    let mb = shown(bps, 1024.0, 0) >= 1024.0;
    let text = if !english() {
        if mb {
            unit(bps / (1024.0 * 1024.0), 1, "{n} MB/sec")
        } else {
            unit(bps / 1024.0, 0, "{n} KB/sec")
        }
    } else if mb {
        format!("{:.1} MB/sec", bps / (1024.0 * 1024.0)) // not translated: English path
    } else {
        format!("{:.0} KB/sec", bps / 1024.0) // not translated: English path
    };
    text.replace("/sec", "/s")
}

/// `11.623 MB/sec`, `512.000 KB/sec` (IDM's progress dialog uses three decimals); in bits
/// `97.502 Mbit/s`. No speed (negative zero, which an empty sum of speeds is, or not a number)
/// is `0.000 KB/sec` (`0.000 Kbit/s`).
pub fn rate(bps: f64) -> String {
    rate_in(bps, speed_bits())
}

fn rate_in(bps: f64, bits: bool) -> String {
    let bps = if bps > 0.0 { bps } else { 0.0 };
    if bits {
        return bits_text(bps, 3);
    }
    let mb = shown(bps, 1024.0, 3) >= 1024.0;
    if !english() {
        return if mb {
            unit(bps / (1024.0 * 1024.0), 3, "{n} MB/sec")
        } else {
            unit(bps / 1024.0, 3, "{n} KB/sec")
        };
    }
    if mb {
        format!("{:.3} MB/sec", bps / (1024.0 * 1024.0)) // not translated: English path
    } else {
        format!("{:.3} KB/sec", bps / 1024.0) // not translated: English path
    }
}

/// A speed limit as the user typed it, in whole KBytes/sec: `512 KB/sec`, `2048 KB/sec` (the
/// Speed Limiter's boxes take KBytes/sec). Limits stay in bytes with speeds in bits (#2674):
/// they read as they were typed.
pub fn limit_rate(bps: u64) -> String {
    let kb = (bps / 1024).max(1);
    if english() {
        format!("{kb} KB/sec") // not translated: English path
    } else {
        unit(kb as f64, 0, "{n} KB/sec")
    }
}

/// The speed limit that holds a running download back (#1191): what its Transfer rate says
/// beside the speed, so a limiter left on is not forgotten.
///
/// It names the limit, not that the download is "limited": the speed measured goes a little
/// above and below a limit it runs at, and a download slower than its limit (a slow server) is
/// under that limit all the same, so comparing the two would flicker or claim too much.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// At most this many bytes a second for this download: its own limit (its progress
    /// window's Speed Limiter tab, or remembered for the file), else the Speed Limiter's for one
    /// file.
    One(u64),
    /// This many bytes a second for all downloads together (Speed Limiter settings, beyond
    /// IDM), the tighter one for this download.
    All(u64),
}

impl Limit {
    /// The limit that binds a download whose own limit is `one`, while the limit for all
    /// downloads together is `all` (both bytes/s, None: off) and `running` downloads share it
    /// (this one among them). Its own binds unless that many downloads, each at it, would go
    /// over the shared one: then each gets less than its own, and the shared one binds.
    pub fn binding(one: Option<u64>, all: Option<u64>, running: usize) -> Option<Limit> {
        match (one, all) {
            (None, None) => None,
            (Some(one), None) => Some(Limit::One(one)),
            (None, Some(all)) => Some(Limit::All(all)),
            (Some(one), Some(all)) => {
                let together = one.saturating_mul(running.max(1) as u64);
                Some(if together <= all {
                    Limit::One(one)
                } else {
                    Limit::All(all)
                })
            }
        }
    }

    /// Bytes a second.
    pub fn rate(self) -> u64 {
        match self {
            Limit::One(r) | Limit::All(r) => r,
        }
    }

    /// The progress window's Transfer rate with the limit after the speed `shown` (a
    /// [`rate`]): `512.000 KB/sec (limit: 512 KB/sec)`.
    pub fn after(self, shown: &str) -> String {
        let limit = limit_rate(self.rate());
        let template = match self {
            // i18n: the progress window's Transfer rate row while a speed limit applies: {rate} is the download's speed now ("512.000 KB/sec"), {limit} the most this download may take ("512 KB/sec"). The row is narrow: keep it short
            Limit::One(_) => crate::i18n::t("{rate} (limit: {limit})"),
            // i18n: the progress window's Transfer rate row while the limit for all downloads together applies: {rate} is this download's speed now ("512.000 KB/sec"), {limit} the most all downloads together may take ("1024 KB/sec"). The row is narrow: keep it short
            Limit::All(_) => crate::i18n::t("{rate} (limit for all downloads: {limit})"),
        };
        crate::i18n::fmt(template, &[("rate", shown), ("limit", &limit)])
    }

    /// The tip of a download's Transfer rate cell in the list (the column is too narrow for
    /// the limit beside the speed).
    pub fn tip(self) -> String {
        let limit = limit_rate(self.rate());
        let template = match self {
            // i18n: tip of a download's Transfer rate in the list: {limit} is the most this download may take ("512 KB/sec"), set with the Speed Limiter
            Limit::One(_) => crate::i18n::t("Speed Limiter: at most {limit} for this download"),
            // i18n: tip of a download's Transfer rate in the list: {limit} is the most all downloads together may take ("1024 KB/sec"), set in the Speed Limiter's settings
            Limit::All(_) => crate::i18n::t("Speed Limiter: {limit} for all downloads together"),
        };
        crate::i18n::fmt(template, &[("limit", &limit)])
    }
}

/// The status strip's and the tray tip's word that the Speed Limiter is on (#1191), whatever
/// runs: the limit for one download (`one`, Downloads → Speed Limiter → Turn on) and the limit
/// for all downloads together (`all`, while it applies), bytes/s. None while both are off.
pub fn limiter_hint(one: Option<u64>, all: Option<u64>) -> Option<String> {
    let t = crate::i18n::t;
    Some(match (one, all) {
        (None, None) => return None,
        (Some(one), None) => crate::i18n::fmt(
            // i18n: the status bar and the tray icon's tip while Downloads → Speed Limiter is turned on: {limit} is the most each download may take ("512 KB/sec")
            t("Speed Limiter: {limit} per download"),
            &[("limit", &limit_rate(one))],
        ),
        (None, Some(all)) => crate::i18n::fmt(
            // i18n: the status bar and the tray icon's tip while the Speed Limiter's limit for all downloads together is on: {limit} is the most they may take together ("1024 KB/sec")
            t("Speed Limiter: {limit} for all downloads"),
            &[("limit", &limit_rate(all))],
        ),
        (Some(one), Some(all)) => crate::i18n::fmt(
            // i18n: the status bar and the tray icon's tip while both Speed Limiter limits are on: {one} is the most each download may take ("512 KB/sec"), {all} the most all of them together may take ("1024 KB/sec")
            t("Speed Limiter: {one} per download, {all} for all"),
            &[("one", &limit_rate(one)), ("all", &limit_rate(all))],
        ),
    })
}

/// The list's Size column: IDM puts two spaces before the unit (`200.00  MB`).
pub fn size_list(b: u64) -> String {
    if english() {
        size(b).replacen(' ', "  ", 1)
    } else {
        size(b)
    }
}

/// `bytes` over `ms` milliseconds, bytes/s (#2433); None for no time or nothing in.
fn average_rate(bytes: u64, ms: u64) -> Option<f64> {
    (bytes > 0 && ms > 0).then(|| bytes as f64 * 1000.0 / ms as f64)
}

/// `00:14`, `02:35`, `01:12:35` — compact active download duration (`MM:SS` under an hour,
/// `HH:MM:SS` from one hour up).
pub fn duration(ms: u64) -> String {
    let s = ms / 1000;
    if s < 3600 {
        format!("{:02}:{:02}", s / 60, s % 60)
    } else {
        format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
    }
}

/// A duration as the phone writes it (rows, the summary card, a download's page, its
/// notification): `45 s`, `52 min`, `1 h 6 min`, Material's short units; the desktop keeps IDM's
/// `1 hour(s) 6 min` ([`time`]).
pub fn phone_time(secs: f64) -> String {
    let s = if secs.is_finite() && secs > 0.0 {
        secs.round() as u64
    } else {
        0
    };
    let n = crate::i18n::integer;
    let (h, m, sec) = (n(s / 3600), n((s % 3600) / 60), n(s % 60));
    match s {
        // i18n: the phone's short time: seconds, as "45 s" (a time left); {s} = seconds
        0..60 => crate::i18n::fmt(crate::i18n::t("{s} s"), &[("s", &sec)]),
        // i18n: the phone's short time: minutes, as "52 min" (a time left); {m} = minutes
        60..3600 => crate::i18n::fmt(crate::i18n::t("{m} min"), &[("m", &m)]),
        _ => crate::i18n::fmt(
            // i18n: the phone's short time: hours and minutes, as "1 h 6 min" (a time left); {h} = hours, {m} = minutes
            crate::i18n::t("{h} h {m} min"),
            &[("h", &h), ("m", &m)],
        ),
    }
}

/// `14 sec`, `1 min 22 sec`, `2 hour(s) 5 min`.
pub fn time(secs: f64) -> String {
    let s = secs.round() as u64;
    if !english() {
        let n = crate::i18n::integer;
        let (h, m, sec) = (n(s / 3600), n((s % 3600) / 60), n(s % 60));
        let t = crate::i18n::t;
        return match s {
            0..60 => crate::i18n::fmt(t("{s} sec"), &[("s", &sec)]),
            60..3600 => crate::i18n::fmt(t("{m} min {s} sec"), &[("m", &m), ("s", &sec)]),
            _ => crate::i18n::fmt(t("{h} hour(s) {m} min"), &[("h", &h), ("m", &m)]),
        };
    }
    match s {
        0..60 => format!("{s} sec"), // not translated: English path
        60..3600 => format!("{} min {} sec", s / 60, s % 60), // not translated: English path
        _ => format!("{} hour(s) {} min", s / 3600, (s % 3600) / 60), // not translated: English path
    }
}

#[cfg(test)]
mod phone_time_tests {
    /// The phone's short times (#2466): seconds, minutes, hours and minutes; never IDM's
    /// "hour(s)", nothing negative or endless.
    #[test]
    fn a_phone_says_times_short() {
        let t = super::phone_time;
        assert_eq!(t(45.2), "45 s");
        assert_eq!(t(59.6), "1 min");
        assert_eq!(t(52.0 * 60.0 + 13.0), "52 min");
        assert_eq!(t(3600.0 + 6.0 * 60.0 + 20.0), "1 h 6 min");
        assert_eq!(t(26.0 * 3600.0), "26 h 0 min");
        assert_eq!(t(-3.0), "0 s");
        assert_eq!(t(f64::INFINITY), "0 s");
    }
}

#[cfg(test)]
mod private_mark_tests {
    use super::*;

    /// #1581: the list's mark, and what it says: a normal row has none; this session's private
    /// row is kept as the option says; one read back from an earlier session was kept already.
    #[test]
    fn a_private_rows_mark_says_whether_it_is_kept() {
        let url: Url = "https://files.example.com/a.zip".parse().unwrap();
        let mut i = Item::new(1, url, PathBuf::from("a.zip"), Category::Compressed);
        assert_eq!((i.private_mark(true), i.private_mark(false)), (None, None));
        (i.private_window, i.context.private) = (true, true);
        assert_eq!(i.private_mark(true), Some(PrivateMark::Kept));
        assert_eq!(i.private_mark(false), Some(PrivateMark::MemoryOnly));
        let reloaded: Item = serde_json::from_str(&serde_json::to_string(&i).unwrap()).unwrap();
        assert!(!reloaded.context.private);
        assert_eq!(reloaded.private_mark(false), Some(PrivateMark::Kept));
        assert_ne!(PrivateMark::Kept.tip(), PrivateMark::MemoryOnly.tip());
    }
}

#[cfg(test)]
mod file_address_tests {
    use super::*;

    const PAGE: &str = "https://www.example.com/watch?v=abc";
    const STREAM: &str = "https://media.example.net/videoplayback?itag=399";

    fn video() -> Item {
        let mut i = Item::new(
            1,
            PAGE.parse().unwrap(),
            PathBuf::from("Clip.mp4"),
            Category::Video,
        );
        i.video = Some(VideoSpec {
            selector: "best".into(),
            subs: Default::default(),
            external_subs: Vec::new(),
            parts: Vec::new(),
            named: false,
            chapter_files: Vec::new(),
            duration: None,
            part: None,
            container: Default::default(),
        });
        i
    }

    /// The engine's view of a video's stream carries its address: the snapshot's (#795).
    #[test]
    fn a_video_snapshot_has_its_streams_address() {
        let page: Url = PAGE.parse().unwrap();
        let mut p = mdm_tools::video::Progress {
            state: mdm_tools::video::State::Running,
            downloaded: 0,
            total: None,
            speed: 0.0,
            events: Vec::new(),
            side_files: Vec::new(),
            sub_problems: Vec::new(),
            engine: None,
            helper: None,
            merging: None,
            merge_failed: None,
            no_picture: None,
            ffmpeg: None,
            chapter_files: Vec::new(),
            recorded: 0,
            recording: false,
            starting: false,
        };
        // Looking the page up: no stream yet.
        assert_eq!(tool_snapshot(p.clone(), &page).url, page);
        p.engine = Some(mdm_tools::streams::View {
            address: Some(STREAM.parse().unwrap()),
            ..Default::default()
        });
        assert_eq!(tool_snapshot(p, &page).url.as_str(), STREAM);
    }

    /// Address: a video's stream, its page the web page it was obtained from; a file's own
    /// address, its referer the page (#795).
    #[test]
    fn the_windows_show_the_file_address_and_the_page() {
        let mut v = video();
        assert_eq!(v.file_address().as_str(), PAGE);
        v.file_url = Some(STREAM.parse().unwrap());
        assert_eq!(v.file_address().as_str(), STREAM);
        assert_eq!(v.web_page(), Some(PAGE));

        let mut f = Item::new(
            2,
            "https://files.example.net/a.zip".parse().unwrap(),
            PathBuf::from("a.zip"),
            Category::Compressed,
        );
        assert_eq!(f.file_address().as_str(), "https://files.example.net/a.zip");
        assert_eq!(f.web_page(), None);
        f.set_referer(Some("https://www.example.com/get".into()));
        assert_eq!(f.web_page(), Some("https://www.example.com/get"));
        assert_eq!(
            f.context.referer.as_deref(),
            Some("https://www.example.com/get")
        );
        // The page the browser started it from, whole, before its Referer (#607): a referrer
        // policy often cuts that to the site's address.
        f.set_referer(Some("https://www.example.com/".into()));
        f.page = Some("https://www.example.com/files/a.html".into());
        assert_eq!(f.web_page(), Some("https://www.example.com/files/a.html"));
        // A site's address alone is the page only when nothing names one on it: a page the
        // browser gave as only the site's (a tab gone to the home page) gives way to a Referer
        // that is a whole page; a Referer cut to the site, with no page, is still shown.
        f.page = Some("https://www.example.com/".into());
        f.set_referer(Some("https://www.example.com/files/a.html".into()));
        assert_eq!(f.web_page(), Some("https://www.example.com/files/a.html"));
        f.page = None;
        f.set_referer(Some("https://www.example.com/".into()));
        assert_eq!(f.web_page(), Some("https://www.example.com/"));
        f.page = Some(String::new());
        assert_eq!(f.web_page(), Some("https://www.example.com/"));
    }

    /// The referer and a video's file address are kept with the list (#795); the browser's
    /// other context is not.
    #[test]
    fn the_referer_and_file_address_are_saved() {
        let mut v = video();
        v.file_url = Some(STREAM.parse().unwrap());
        v.set_referer(Some("https://www.example.com/".into()));
        v.context.cookies = Some("sid=1".into());
        let json = serde_json::to_string(&v).unwrap();
        assert!(!json.contains("sid=1"));
        let back: Item = serde_json::from_str(&json).unwrap();
        assert_eq!(back.referer.as_deref(), Some("https://www.example.com/"));
        assert_eq!(back.file_url.as_ref().map(Url::as_str), Some(STREAM));
        // A list saved before them reads as before.
        let old = json
            .replace(r#","referer":"https://www.example.com/""#, "")
            .replace(&format!(",\"file_url\":\"{STREAM}\""), "");
        let back: Item = serde_json::from_str(&old).unwrap();
        assert_eq!((back.referer, back.file_url), (None, None));
    }

    /// The page a download was started from is kept with the list (#607), and none is written
    /// for a download without one.
    #[test]
    fn the_page_it_was_started_from_is_saved() {
        let mut f = Item::new(
            3,
            "https://cdn.example.net/a.zip".parse().unwrap(),
            PathBuf::from("a.zip"),
            Category::Compressed,
        );
        assert!(!serde_json::to_string(&f).unwrap().contains("\"page\""));
        f.page = Some("https://www.example.com/files/a.html".into());
        let back: Item = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
        assert_eq!(
            back.web_page(),
            Some("https://www.example.com/files/a.html")
        );
    }
}

#[cfg(test)]
mod size_tests {
    use super::*;

    #[test]
    fn a_finished_download_is_as_long_as_what_came_down() {
        // The browser announced 178 MB; the server sent a 15 KB page and no size.
        assert_eq!(
            size_after(State::Done, None, 14473, Some(186662440)),
            Some(14473)
        );
        assert_eq!(
            size_after(State::Downloading, None, 14473, Some(186662440)),
            Some(186662440)
        );
        assert_eq!(size_after(State::Done, Some(100), 100, None), Some(100));
    }
}

#[cfg(test)]
mod tests {
    /// #2433: the average speed is what came in over the active time; none without either.
    #[test]
    fn the_average_speed_is_what_came_in_over_the_active_time() {
        assert_eq!(
            average_rate(10 * 1024 * 1024, 4_000),
            Some(2.5 * 1024.0 * 1024.0)
        );
        assert_eq!(average_rate(0, 4_000), None);
        assert_eq!(average_rate(1024, 0), None);
    }
    #[test]
    fn a_single_byte_is_written_in_the_singular() {
        assert_eq!(super::bytes_text(0.0), "0 Bytes");
        assert_eq!(super::bytes_text(1.0), "1 Byte");
        assert_eq!(super::bytes_text(2.0), "2 Bytes");
        assert_eq!(super::bytes_text(1023.0), "1023 Bytes");
    }

    #[test]
    fn a_size_that_rounds_to_1024_moves_up_a_unit() {
        use super::{Measure, measure, shown};
        assert_eq!(measure(1023.0, 2), Measure::Bytes);
        assert_eq!(measure(1024.0, 2), Measure::Kb);
        // 1 MiB - 1 byte, at two decimals: 1023.999... KB would print as 1024.00 KB.
        assert_eq!(measure(1024.0 * 1024.0 - 1.0, 2), Measure::Mb);
        assert_eq!(measure(1024.0 * 1024.0 * 1024.0 - 1.0, 2), Measure::Gb);
        // Three decimals: the same MiB boundary still prints 1023.999 KB...
        assert_eq!(measure(1024.0 * 1024.0 - 1.0, 3), Measure::Kb);
        // ...but 1 GiB - 1 would print 1024.000 MB, so it is GB.
        assert_eq!(measure(1024.0 * 1024.0 * 1024.0 - 1.0, 3), Measure::Gb);
        assert_eq!(shown(1024.0 * 1024.0 - 1.0, 1024.0, 2), 1024.0);
    }

    /// A debrid torrent's ticked files are kept with the list; a list saved before them (no
    /// `files`) means all of them.
    #[test]
    fn a_debrid_torrents_ticked_files_are_saved_and_older_lists_mean_all() {
        let old: super::RemoteSpec =
            serde_json::from_str(r#"{"account":7,"transfer":"RDT2","folder":"C:/dl"}"#).unwrap();
        assert_eq!(old.files, None);
        let spec = super::RemoteSpec {
            account: 7,
            files: Some(vec!["extras/notes.txt".into()]),
            ..Default::default()
        };
        let text = serde_json::to_string(&spec).unwrap();
        assert_eq!(
            serde_json::from_str::<super::RemoteSpec>(&text).unwrap(),
            spec
        );
        assert!(!serde_json::to_string(&old).unwrap().contains("files"));
    }

    /// #1262: a failure's reason goes to the log without the queries of the addresses in it.
    #[test]
    fn a_failure_is_logged_without_tokens() {
        assert_eq!(
            super::without_queries(
                "error sending request for url (https://cdn.example/v/1.m3u8?vid=9&dt=abc): 414"
            ),
            "error sending request for url (https://cdn.example/v/1.m3u8?…): 414"
        );
        assert_eq!(
            super::without_queries("http://a.example/x#frag and https://b.example/y"),
            "http://a.example/x?… and https://b.example/y"
        );
        assert_eq!(
            super::without_queries("HTTP Error 414: URI Too Long"),
            "HTTP Error 414: URI Too Long"
        );
    }

    use super::*;

    /// #1088: a download replaces the file chosen in the Save dialog only while its place is that
    /// file; the choice is kept with the list (a download queued with Later, MDM restarted).
    #[test]
    fn a_download_replaces_only_the_file_chosen_while_it_is_its_place() {
        let url = Url::parse("http://127.0.0.1:9/a.7z").unwrap();
        let taken = PathBuf::from("dl").join("taken.7z");
        let mut it = Item::new(1, url, taken.clone(), Category::Compressed);
        assert!(!it.replaces());
        it.replace_file = Some(taken.clone());
        assert!(it.replaces());
        let back: Item = serde_json::from_str(&serde_json::to_string(&it).unwrap()).unwrap();
        assert_eq!(back.replace_file.as_deref(), Some(taken.as_path()));
        assert!(back.replaces());
        // Its place moved (another row's, a rename): nothing replaced there.
        it.dest = PathBuf::from("dl").join("taken (1).7z");
        assert!(!it.replaces());
        // Never written for a download without one.
        let none = Item::new(
            2,
            Url::parse("http://127.0.0.1:9/b.7z").unwrap(),
            PathBuf::from("b.7z"),
            Category::Compressed,
        );
        assert!(
            !serde_json::to_string(&none)
                .unwrap()
                .contains("replace_file")
        );
    }

    /// A finished gallery's files join its written files in time linear in them, each once.
    #[test]
    fn written_files_join_in_linear_time() {
        let paths = |from: usize, n: usize| -> Vec<PathBuf> {
            (from..from + n)
                .map(|i| PathBuf::from(format!("/gallery/image-{i:09}.jpg")))
                .collect()
        };
        mdm_labserver::growth::assert_linear(
            2_000,
            |n| (paths(0, n / 2), paths(n / 4, n)),
            |(mut list, more)| {
                add_written(&mut list, more);
                list.len()
            },
        );
        let mut list = paths(0, 3);
        add_written(&mut list, paths(2, 3));
        assert_eq!(list, paths(0, 5));
    }

    fn video_item(size: Option<u64>, downloaded: u64, status: Status) -> Item {
        let url = Url::parse("https://example.org/a.mp4").unwrap();
        let mut it = Item::new(1, url, PathBuf::from("a.mp4"), Category::Video);
        it.size = size;
        it.downloaded = downloaded;
        it.status = status;
        it.video = Some(VideoSpec {
            selector: "18".into(),
            subs: Default::default(),
            external_subs: Vec::new(),
            parts: Vec::new(),
            named: false,
            chapter_files: Vec::new(),
            duration: None,
            part: None,
            container: Default::default(),
        });
        it
    }

    /// Joining a video's streams failed: why, and that what was downloaded stays for Resume,
    /// by name; without anything kept, only why.
    #[test]
    fn a_failed_merge_says_what_stays() {
        let url = Url::parse("https://example.org/a.mp4").unwrap();
        let mut p = mdm_tools::video::Progress {
            state: mdm_tools::video::State::Failed("Postprocessing: Conversion failed!".into()),
            merge_failed: Some(vec![
                PathBuf::from("/v/Talk.f640.mp4"),
                PathBuf::from("/v/Talk.faud-English.mp4"),
            ]),
            ..Default::default()
        };
        let e = super::tool_snapshot(p.clone(), &url).error.unwrap();
        assert!(e.contains("Conversion failed!"), "{e}");
        assert!(e.contains("Resume"), "{e}");
        assert!(
            e.contains("Talk.f640.mp4") && e.contains("Talk.faud-English.mp4"),
            "{e}"
        );
        p.merge_failed = Some(Vec::new());
        let e = super::tool_snapshot(p.clone(), &url).error.unwrap();
        assert!(
            e.contains("Conversion failed!") && !e.contains("Resume"),
            "{e}"
        );
        // Any other failure: yt-dlp's words as they are.
        p.merge_failed = None;
        let e = super::tool_snapshot(p, &url).error.unwrap();
        assert_eq!(e, "Postprocessing: Conversion failed!");
    }

    /// #3540: MDM's own ffmpeg, installed again and broken all the same, or not installed again:
    /// the download says which and what to do, not ffmpeg's own error.
    #[test]
    fn a_failed_ffmpeg_repair_is_said() {
        use mdm_tools::video::FfmpegTrouble;
        let url = Url::parse("https://example.org/a.mp4").unwrap();
        let mut p = mdm_tools::video::Progress {
            state: mdm_tools::video::State::Failed("yt-dlp couldn't use ffmpeg".into()),
            merge_failed: Some(vec![PathBuf::from("/v/Talk.f137.mp4")]),
            ffmpeg: Some(FfmpegTrouble::Again(PathBuf::from("/tools/ffmpeg/9.1"))),
            ..Default::default()
        };
        let e = super::tool_snapshot(p.clone(), &url).error.unwrap();
        assert!(e.contains("even installed again") && e.contains("/tools/ffmpeg/9.1"));
        assert!(!e.contains("yt-dlp"));
        // A sound to convert: no stream kept.
        p.merge_failed = None;
        p.ffmpeg = Some(FfmpegTrouble::NotRepaired(std::sync::Arc::new(
            mdm_tools::Error::BadChecksum,
        )));
        let e = super::tool_snapshot(p, &url).error.unwrap();
        assert!(e.contains("couldn't install it again") && e.contains("signed checksum"));
    }

    /// #3527: a video whose saved file holds no picture, though a video's quality was chosen,
    /// failed: the list says why (not yt-dlp's words, not a merge's), and that the file stays.
    #[test]
    fn a_video_without_a_picture_says_so() {
        let url = Url::parse("https://example.org/a.mp4").unwrap();
        let p = mdm_tools::video::Progress {
            state: mdm_tools::video::State::Failed("The saved file holds only sound".into()),
            merge_failed: Some(vec![PathBuf::from("/v/Talk.mp4")]),
            no_picture: Some("2854 1920x1080".into()),
            ..Default::default()
        };
        let e = super::tool_snapshot(p, &url).error.unwrap();
        assert!(e.contains("no picture") && e.contains("2854 1920x1080"));
        assert!(e.contains("Talk.mp4") && !e.contains("joined"));
    }

    /// #736: after the last byte the Status column says what is happening and how far.
    #[test]
    fn verifying_and_merging_say_how_far() {
        let m = 1 << 20;
        let mut it = video_item(Some(100 * m), 100 * m, Status::Downloading);
        let url = Url::parse("https://example.org/a.mp4").unwrap();
        let mut p = mdm_tools::video::Progress {
            total: Some(100 * m),
            downloaded: 100 * m,
            merging: Some(Some(0.45)),
            ..Default::default()
        };
        it.snap = Some(super::tool_snapshot(p.clone(), &url));
        // A short word and how far in the list; the progress window says it whole.
        assert_eq!(it.status_text(), "Merging 45%");
        assert_eq!(it.status_icon(), crate::icons::StatusIcon::Checking);
        assert_eq!(it.finishing(false).as_deref(), Some("Merging... (45%)"));
        assert!(it.past_last_byte());
        p.merging = Some(None);
        it.snap = Some(super::tool_snapshot(p.clone(), &url));
        assert_eq!(it.status_text(), "Merging ...");
        assert_eq!(it.finishing(false).as_deref(), Some("Merging..."));
        let mut s = super::tool_snapshot(p.clone(), &url);
        s.state = State::Verifying;
        s.finishing = Some(0.5);
        it.snap = Some(s);
        assert_eq!(it.status_text(), "Checking 50%");
        assert_eq!(it.status_icon(), crate::icons::StatusIcon::Checking);
        assert_eq!(it.finishing(false).as_deref(), Some("Verifying... (50%)"));
        assert!(it.past_last_byte());
        // Still coming in (yt-dlp's own connection receiving): a rate and a time left as before.
        p.merging = None;
        p.speed = 1000.0;
        it.snap = Some(super::tool_snapshot(p.clone(), &url));
        assert!(!it.past_last_byte());
        assert_eq!(it.finishing(true), None);
        // Every byte in, the engine's connections done, before the merge: nothing comes in.
        p.speed = 0.0;
        p.engine = Some(Default::default());
        it.snap = Some(super::tool_snapshot(p.clone(), &url));
        assert!(it.past_last_byte());
        // Short of the whole size: still coming.
        p.downloaded = 99 * m;
        it.snap = Some(super::tool_snapshot(p, &url));
        assert!(!it.past_last_byte());
    }

    /// #2008: each state its icon before the status: stopped part way is paused, a finished
    /// torrent connected to peers is seeding, an archive found damaged a failure.
    #[test]
    fn each_state_has_its_status_icon() {
        use crate::icons::StatusIcon as S;
        let mut it = video_item(Some(100), 10, Status::Downloading);
        it.video = None;
        for (status, icon) in [
            (Status::Downloading, S::Downloading),
            (Status::Stopped, S::Paused),
            (Status::Queued, S::Queued),
            (Status::Error, S::Error),
            (Status::Complete, S::Complete),
        ] {
            it.status = status;
            assert_eq!(it.status_icon(), icon, "{status:?}");
        }
        it.damaged = true;
        assert_eq!(it.status_text(), "Damaged");
        assert_eq!(it.status_icon(), S::Error);
        it.damaged = false;
        // #2064: complete though its server's checksum didn't match: a warning, still complete.
        it.checksum_warning = Some(mdm_engine::verify::Algo::Md5);
        assert_eq!(it.status_text(), "Checksum warning");
        assert_eq!(it.status_icon(), S::Complete);
        let whole = it.checksum_warning_text(false).unwrap();
        assert!(
            whole.starts_with("Downloaded, but the server's MD5 checksum didn't match"),
            "{whole}"
        );
        it.status = Status::Downloading;
        assert_eq!(it.checksum_warning_text(true), None, "only once complete");
        it.status = Status::Complete;
        it.damaged = true;
        assert_eq!(
            it.status_text(),
            "Damaged",
            "a damaged archive says so first"
        );
        it.damaged = false;
        it.checksum_warning = None;
        assert_eq!(it.status_text(), "Complete");
        it.move_from = Some(PathBuf::from("old"));
        assert_eq!(it.status_icon(), S::Checking);
        it.move_from = None;
        let spec: crate::torrents::TorrentSpec = serde_json::from_str(
            r#"{"hash":"0123456789abcdef0123456789abcdef01234567","folder":"t"}"#,
        )
        .unwrap();
        it.torrent = Some(spec);
        assert_eq!(it.status_icon(), S::Complete, "no peers: not seeding");
        it.torrent.as_mut().unwrap().peers = 3;
        assert_eq!(it.status_icon(), S::Seeding);
    }

    /// Without a size there's no share to show: no 0 % (from #384).
    #[test]
    fn no_size_no_percentage() {
        let it = video_item(None, 5_000_000, Status::Downloading);
        assert_eq!(it.fraction(), None);
        assert_eq!(video_item(Some(0), 5, Status::Downloading).fraction(), None);
    }

    /// A video with all its bytes in may still be merging: 99.9 % until the file is finished,
    /// with the real sizes beside it.
    #[test]
    fn a_video_reads_100_only_when_finished() {
        let m = 1 << 20;
        let running = video_item(Some(100 * m), 100 * m, Status::Downloading);
        assert_eq!(running.fraction(), Some(0.999));
        let done = video_item(Some(100 * m), 100 * m, Status::Complete);
        assert_eq!(done.fraction(), Some(1.0));
        let mut file = video_item(Some(100), 100, Status::Downloading);
        file.video = None;
        assert_eq!(file.fraction(), Some(1.0));
    }

    /// #385: the Sites box reads as hosts, and a site pattern matches a host.
    #[test]
    fn typed_sites_are_hosts_and_match() {
        assert_eq!(
            split_sites("https://www.a.com/x  b.com:8080  *.c.com"),
            ["a.com", "b.com", "*.c.com"]
        );
        assert!(site_matches("a.com", "a.com"));
        assert!(
            site_matches("a.com", "www.a.com"),
            "the habit of typing www"
        );
        assert!(
            !site_matches("a.com", "x.a.com"),
            "an exact host is just that host"
        );
        assert!(site_matches("*.a.com", "x.a.com"));
        assert!(site_matches("*.a.com", "a.com"), "the bare host too");
        assert!(!site_matches("*.a.com", "a.com.evil"));
        assert_eq!(
            host_of("https://www.A.com:8080/x").as_deref(),
            Some("a.com")
        );
        assert_eq!(host_of("magnet:?xt=urn:btih:x"), None);
    }

    /// The list's % is the shown bytes, not the bytes as they are on this frame: a frame
    /// for every mouse movement must not make it race (#1441). Before the first tick, it
    /// is the bytes as they are.
    #[test]
    fn the_list_shows_the_shown_bytes_not_the_live_ones() {
        let mut it = video_item(Some(100), 80, Status::Downloading);
        it.video = None;
        assert_eq!(it.fraction(), Some(0.8));
        assert_eq!(it.list_fraction(), Some(0.8));
        assert_eq!(it.status_text(), percent(0.8));
        it.list_bytes = 25;
        it.list_tick = Some(0);
        assert_eq!(it.fraction(), Some(0.8));
        assert_eq!(it.list_fraction(), Some(0.25));
        assert_eq!(it.status_text(), percent(0.25));
        // No size: the list's downloaded bytes are the shown ones too.
        it.size = None;
        assert_eq!(it.status_text(), size_list(25));
    }

    /// A stopped item shows its bytes as they are, not the last tick's: after a run ends,
    /// a new destination, Recheck, or Download again must not leave the old % on the row
    /// (#1441).
    #[test]
    fn a_stopped_item_shows_its_bytes_not_the_last_tick() {
        let mut it = video_item(Some(100), 80, Status::Downloading);
        it.video = None;
        it.list_bytes = 45;
        it.list_tick = Some(0);
        assert_eq!(it.list_fraction(), Some(0.45));
        // The run ends and the bytes change after it (a new destination, Recheck,
        // Download again).
        it.status = Status::Stopped;
        it.downloaded = 10;
        assert_eq!(it.list_downloaded(), 10);
        assert_eq!(it.list_fraction(), Some(0.1));
        assert_eq!(it.status_text(), percent(0.1));
    }

    #[test]
    fn a_folder_saved_as_shown_is_under_home() {
        let home = dirs::home_dir().unwrap();
        let dirs = vec![("Video".to_owned(), "Downloads/Video".to_owned())];
        let got = category_folder(Category::Video, Path::new("x"), &dirs);
        assert_eq!(got, home.join("Downloads/Video"));
        assert!(got.is_absolute());
        let whole = home.join("Elsewhere").display().to_string();
        let dirs = vec![("Video".to_owned(), whole.clone())];
        assert_eq!(
            category_folder(Category::Video, Path::new("x"), &dirs),
            PathBuf::from(whole)
        );
    }

    /// Options → Save to: General's folder is the parent of every category that has no folder
    /// of its own (#556), so one folder holds them all; a category's own folder stays its own.
    #[test]
    fn general_folder_holds_every_category_without_its_own() {
        let all = dirs::home_dir().unwrap().join("All downloads");
        let mut dirs = vec![(
            Category::General.key().into_owned(),
            all.display().to_string(),
        )];
        assert_eq!(
            category_folder(Category::General, Path::new("x"), &dirs),
            all
        );
        for cat in Category::BUILT_IN {
            assert_eq!(
                category_folder(cat, Path::new("x"), &dirs),
                all.join(cat.key().as_ref()),
                "{cat:?}"
            );
        }
        let own = dirs::home_dir().unwrap().join("Films");
        dirs.push((
            Category::Video.key().into_owned(),
            own.display().to_string(),
        ));
        assert_eq!(category_folder(Category::Video, Path::new("x"), &dirs), own);
        assert_eq!(
            category_folder(Category::Music, Path::new("x"), &dirs),
            all.join(Category::Music.key().as_ref())
        );
    }

    #[test]
    fn categories() {
        assert_eq!(Category::of("a.ZIP"), Category::Compressed);
        assert_eq!(Category::of("movie.part.r01"), Category::Compressed);
        assert_eq!(Category::of("setup.exe"), Category::Programs);
        assert_eq!(Category::of("song.mp3"), Category::Music);
        // #1682: what Preview offers to open before it is complete.
        for yes in ["film.MKV", "clip.mp4", "song.mp3", "book.m4b"] {
            assert!(Category::playable(yes), "{yes}");
        }
        for no in [
            "setup.exe",
            "archive.zip",
            "paper.pdf",
            "README",
            "film.mkv.torrent",
            "film.mp4.exe",
            "list.m3u",
            "clip.ram",
            "table.tsv",
            "run.bat",
            "page.hta",
        ] {
            assert!(!Category::playable(no), "{no}");
        }
        assert_eq!(Category::of("README"), Category::General);
        assert_eq!(Category::of("x.unknown"), Category::General);
    }

    #[test]
    fn formatting() {
        assert_eq!(size(7_392_461), "7.05 MB");
        assert_eq!(size(500), "500 Bytes");
        assert_eq!(time(14.2), "14 sec");
        assert_eq!(time(82.0), "1 min 22 sec");
        assert_eq!(time(7500.0), "2 hour(s) 5 min");
        assert_eq!(rate(12_187_628.0), "11.623 MB/sec");
    }

    /// No download running: the speeds' sum is an empty one, which for f64 is -0.0; it shows
    /// as no speed, never "-0.000 KB/sec" (the phone's card, Android).
    #[test]
    fn no_speed_is_zero_never_negative() {
        let none: f64 = std::iter::empty::<f64>().sum();
        assert!(none.is_sign_negative(), "an empty f64 sum is -0.0");
        assert_eq!(rate(none), "0.000 KB/sec");
        assert_eq!(rate(f64::NAN), "0.000 KB/sec");
        assert_eq!(rate(-1.0), "0.000 KB/sec");
    }
}

#[cfg(test)]
mod stamp_tests {
    #[test]
    fn stamps_read_back_and_sort_by_time() {
        let apr = super::stamp_time("Apr 02 08:00:00 2027").unwrap();
        let oct = super::stamp_time("Oct 28 21:44:12 2026").unwrap();
        assert!(oct < apr, "October 2026 comes before April 2027");
        assert!(super::stamp_time("not a date").is_none());
    }

    #[test]
    fn english_stamps_follow_the_clock() {
        let at = |s| super::stamp_time(s).unwrap();
        // 24-hour: exactly as stored.
        for s in ["Oct 28 21:44:12 2026", "Jan 01 00:05:09 2027"] {
            assert_eq!(super::stamp_text(at(s), true), s);
        }
        // 12-hour (#392): midnight and noon are 12.
        assert_eq!(
            super::stamp_text(at("Oct 28 21:44:12 2026"), false),
            "Oct 28 9:44:12 PM 2026"
        );
        assert_eq!(
            super::stamp_text(at("Jan 01 00:05:09 2027"), false),
            "Jan 01 12:05:09 AM 2027"
        );
        assert_eq!(
            super::stamp_text(at("Jun 15 12:00:00 2027"), false),
            "Jun 15 12:00:00 PM 2027"
        );
    }
}

/// An address as typed: `www.example.com/a.zip` (no scheme, as browsers take it) is read as
/// https; a `thunder://`, `flashget://` or `qqdl://` link as the address wrapped in it (#1782);
/// anything else as written. A wrapped link without an address MDM downloads inside stays as
/// written, with its own scheme, so every caller refuses it as it does any other address MDM
/// doesn't download.
pub fn parse_address(typed: &str) -> Result<url::Url, url::ParseError> {
    let typed = typed.trim();
    let inner;
    let typed = match crate::transfer::unwrapped(typed) {
        crate::transfer::Wrapped::Address(address) => {
            inner = address;
            inner.as_str()
        }
        _ => typed,
    };
    match url::Url::parse(typed) {
        Err(url::ParseError::RelativeUrlWithoutBase)
            if !typed.contains(char::is_whitespace)
                && typed
                    .split('/')
                    .next()
                    .is_some_and(|host| host.contains('.')) =>
        {
            url::Url::parse(&format!("https://{typed}"))
        }
        other => other,
    }
}

#[cfg(test)]
mod address_tests {
    #[test]
    fn an_address_without_its_scheme_is_https() {
        let u = super::parse_address(" www.example.com/a.zip ").unwrap();
        assert_eq!(u.as_str(), "https://www.example.com/a.zip");
        assert_eq!(super::parse_address("ftp://h/f").unwrap().scheme(), "ftp");
        assert!(super::parse_address("not an address").is_err());
    }

    /// #1782: a wrapped link typed in Add URL is the address inside it; one with nothing MDM
    /// downloads inside stays an address MDM doesn't download, which the windows refuse.
    #[test]
    fn a_wrapped_link_is_the_address_inside_it() {
        use base64::Engine as _;
        let b64 = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
        let wrappers = |address: &str| {
            [
                format!("thunder://{}", b64(format!("AA{address}ZZ").as_bytes())),
                format!(
                    "flashget://{}",
                    b64(format!("[FLASHGET]{address}[FLASHGET]").as_bytes())
                ),
                format!("qqdl://{}", b64(address.as_bytes())),
            ]
        };
        let magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Show";
        for address in [
            "http://dl.example.org/pack/a.zip",
            "https://dl.example.org/pack/b.rar?id=7&key=x",
            "ftp://ftp.example.org/pub/c.iso",
            magnet,
        ] {
            for wrapped in wrappers(address) {
                let u = super::parse_address(&wrapped).expect(&wrapped);
                assert_eq!(u.as_str(), address, "{wrapped}");
            }
        }
        let [thunder, flashget, _] = wrappers("https://dl.example.org/pack/a.zip");
        for wrapped in [
            format!(" {} ", thunder.replacen("thunder", "Thunder", 1)),
            format!("{flashget}&abc"),
            format!("{}/", thunder.trim_end_matches('=')),
            "qqdl://aHR0cHM6Ly9kbC5leGFtcGxlLm9yZy9wYWNrL2Euemlw".to_owned(),
        ] {
            let u = super::parse_address(&wrapped).expect(&wrapped);
            assert_eq!(u.as_str(), "https://dl.example.org/pack/a.zip", "{wrapped}");
        }
        let mut not: Vec<String> = Vec::new();
        not.extend(wrappers("ed2k://|file|a.iso|733468672|0123456789ABCDEF|/"));
        not.extend(wrappers("file:///C:/Windows/win.ini"));
        not.extend([
            "thunder://not*base64".to_owned(),
            format!("thunder://{}", b64(b"https://dl.example.org/pack/a.zip")),
            format!("flashget://{}", b64(b"AAhttps://dl.example.org/a.zipZZ")),
            format!("qqdl://{}", b64(b"http://dl.example.org/\xd6\xd0.zip")),
        ]);
        for wrapped in not {
            // What Add URL and Download File Info ask before they take an address.
            let taken = super::parse_address(&wrapped)
                .is_ok_and(|u| mdm_engine::supported(&u) || u.scheme() == "magnet");
            assert!(!taken, "{wrapped}");
        }
    }
}

/// A finished download whose file was moved or deleted (#342). Not when its folder is gone too:
/// that is more likely a drive that is unplugged, and the file may come back.
pub fn finished_file_gone(status: Status, dest: &std::path::Path) -> bool {
    // Through a folder's grant on a removable drive (#3243), else by path.
    status == Status::Complete
        && !mdm_engine::docs::exists(dest)
        && dest.parent().is_some_and(mdm_engine::docs::is_dir)
}

#[cfg(test)]
mod preview_leftover_tests {
    use super::*;

    /// #2541: the part files a program held as a video's streams ended are Preview's to remove,
    /// each once, however many times the run's end reports them.
    #[test]
    fn a_held_part_is_kept_once_for_preview_to_remove() {
        let link = PathBuf::from("Videos/.mdm-preview/Clip.ts");
        let part = PathBuf::from("Videos/Clip.fhls-720.mp4.mdm.part");
        let mut made = vec![link.clone()];
        assert!(keep_leftovers(&mut made, vec![part.clone()]));
        assert!(!keep_leftovers(&mut made, vec![part.clone()]));
        assert!(!keep_leftovers(&mut made, Vec::new()));
        assert_eq!(made, [link, part]);
    }
}

#[cfg(test)]
mod finished_file_gone_tests {
    use super::*;

    #[test]
    fn only_a_finished_file_gone_from_a_folder_that_is_there() {
        let dir = std::env::temp_dir().join(format!("mdm-342-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let there = dir.join("there.bin");
        std::fs::write(&there, b"x").unwrap();
        assert!(!finished_file_gone(Status::Complete, &there));
        assert!(finished_file_gone(Status::Complete, &dir.join("gone.bin")));
        // Not finished: its file isn't expected yet.
        assert!(!finished_file_gone(Status::Queued, &dir.join("gone.bin")));
        // Its folder is gone too: maybe a drive that is unplugged.
        assert!(!finished_file_gone(
            Status::Complete,
            &dir.join("no").join("gone.bin")
        ));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
mod helper_connection_tests {
    use super::*;
    use mdm_engine::download::{ConnStatus, ConnView};

    fn progress() -> mdm_tools::video::Progress {
        mdm_tools::video::Progress {
            state: mdm_tools::video::State::Running,
            downloaded: 0,
            total: None,
            speed: 0.0,
            events: Vec::new(),
            side_files: Vec::new(),
            sub_problems: Vec::new(),
            engine: None,
            helper: None,
            merging: None,
            merge_failed: None,
            no_picture: None,
            ffmpeg: None,
            chapter_files: Vec::new(),
            recorded: 0,
            recording: false,
            starting: false,
        }
    }

    /// A video's page being read: yt-dlp's one connection, connecting. Its page in hand and its
    /// streams being chosen (#2731): no connection at all (nothing connects then), not a
    /// "Connecting..." row at 0; the engine's own connections come next.
    #[test]
    fn a_video_choosing_its_streams_shows_no_connection() {
        let page: Url = "https://www.example.com/watch".parse().unwrap();
        let mut p = progress();
        let s = tool_snapshot(p.clone(), &page);
        assert_eq!(s.connections.len(), 1);
        assert!(matches!(s.connections[0].status, ConnStatus::Connecting));
        p.starting = true;
        assert!(tool_snapshot(p, &page).connections.is_empty());
    }

    /// A live stream yt-dlp records says no progress: what it has recorded is what's downloaded
    /// (Downloaded, and the rate from its growth); a progress of its own counts when larger.
    #[test]
    fn a_recording_counts_as_downloaded() {
        let page: Url = "https://www.example.com/live".parse().unwrap();
        let mut p = progress();
        p.helper = Some(mdm_tools::streams::Helper::Live);
        p.recorded = 3 << 20;
        let s = tool_snapshot(p.clone(), &page);
        assert_eq!(s.downloaded, 3 << 20);
        assert_eq!(s.connections[0].downloaded, 3 << 20);
        assert!(matches!(s.connections[0].status, ConnStatus::Receiving));
        p.downloaded = 4 << 20;
        assert_eq!(tool_snapshot(p.clone(), &page).downloaded, 4 << 20);
        p.recorded = 0;
        p.downloaded = 0;
        assert_eq!(tool_snapshot(p, &page).downloaded, 0);
    }

    /// A live stream whose recorder has opened its file is receiving, though nothing is written
    /// yet (the file stays 0 bytes until its first block): not "Connecting", and not left out as
    /// a run still choosing its streams (#2731: its run has the page, `starting`, all along).
    /// While its page is read, it is connecting.
    #[test]
    fn a_recorder_that_opened_its_file_is_receiving() {
        let page: Url = "https://www.example.com/live".parse().unwrap();
        let mut p = progress();
        p.helper = Some(mdm_tools::streams::Helper::Live);
        let s = tool_snapshot(p.clone(), &page);
        assert!(matches!(s.connections[0].status, ConnStatus::Connecting));
        // The page in hand: `starting` stays true for the rest of the run.
        p.starting = true;
        p.recording = true;
        let s = tool_snapshot(p, &page);
        assert_eq!((s.downloaded, s.connections[0].downloaded), (0, 0));
        assert!(matches!(s.connections[0].status, ConnStatus::Receiving));
    }

    /// A live stream recorded, stopped and saved: what it shows as downloaded never drops while
    /// it is saved (its run over, its progress 0), and the download limit counts the recording
    /// once, not again as its file comes. A live stream started anew shows its new recording.
    #[test]
    fn a_saved_recording_is_counted_once() {
        use mdm_tools::video::LiveState::{Recording, Saving};
        const M: u64 = 1 << 20;
        // (live_state read before the snapshot, the snapshot's downloaded)
        let looks = [
            // Started: nothing recorded yet.
            (None, 0),
            (Some(Recording), 4 * M),
            (Some(Recording), 10 * M),
            // Stop and save: read as recording, its run over in the snapshot.
            (Some(Recording), 0),
            (Some(Saving), 0),
            // Saved as the snapshot was taken: its file's size.
            (Some(Saving), 10 * M - 1000),
            (None, 10 * M - 1000),
        ];
        let start = std::time::Instant::now();
        let mut quota = crate::quota::Quota::default();
        let mut shown = 0;
        for (n, (live, now)) in looks.into_iter().enumerate() {
            let before = shown;
            shown = shown_downloaded(live, now, shown);
            if live.is_some() {
                assert!(shown >= before, "look {n}: {shown} < {before}");
            }
            quota.record(start, std::iter::once((7, shown)));
        }
        assert_eq!(shown, 10 * M - 1000);
        assert_eq!(
            quota.used(start, std::time::Duration::from_secs(3600)),
            10 * M
        );
        // Not a live stream, or one not recording (yet, again): its job's own figure.
        assert_eq!(shown_downloaded(None, 0, 10 * M), 0);
    }

    /// #793: a video yt-dlp downloads itself shows its one connection, not an empty list; one
    /// MDM's engine downloads shows the engine's connections, every one of them.
    #[test]
    fn the_connections_list_is_never_empty_while_a_video_downloads() {
        let page: Url = "https://www.example.com/watch?v=abc".parse().unwrap();
        let mut p = progress();
        let s = tool_snapshot(p.clone(), &page);
        assert_eq!(s.connections.len(), 1);
        assert!(matches!(s.connections[0].status, ConnStatus::Connecting));
        p.downloaded = 5_000;
        p.speed = 1_000.0;
        p.helper = Some(mdm_tools::streams::Helper::Live);
        let s = tool_snapshot(p.clone(), &page);
        assert_eq!(
            (s.connections[0].id, s.connections[0].downloaded),
            (0, 5_000)
        );
        assert!(matches!(s.connections[0].status, ConnStatus::Receiving));

        let conn = |id| ConnView {
            id,
            downloaded: 100,
            status: ConnStatus::Receiving,
            speed: 10,
            mirror: None,
        };
        p.helper = None;
        p.engine = Some(mdm_tools::streams::View {
            connections: (0..8).map(conn).collect(),
            ..Default::default()
        });
        let s = tool_snapshot(p.clone(), &page);
        assert_eq!(
            s.connections.iter().map(|c| c.id).collect::<Vec<_>>(),
            (0..8).collect::<Vec<_>>()
        );

        // Done: no connection left.
        p.engine = None;
        p.state = mdm_tools::video::State::Done("Clip.mp4".into());
        assert!(tool_snapshot(p, &page).connections.is_empty());
    }
}

/// The speed's average and the figure shown (#1176).
#[cfg(test)]
mod speed_tests {
    use super::{
        ON_PROCESSOR_EVERY, SHOWN_EVERY, SHOWN_PROGRESS_EVERY, STILL, Speed, progress_tick,
        shown_epoch, shown_tick, until_progress_tick, until_shown,
    };
    use std::time::{Duration, Instant};

    const MB: f64 = 1_048_576.0;

    fn at(t: f64) -> Instant {
        shown_epoch() + Duration::from_secs_f64(t)
    }

    /// Reads `bytes(t)` at each moment of `times`: the average after each, and the figure shown.
    fn run(times: &[f64], bytes: impl Fn(f64) -> u64) -> (Speed, Vec<(f64, f64, f64)>) {
        let mut s = Speed::new(at(0.0), Some(0), 0);
        let mut seen = Vec::new();
        for &t in times {
            s.read(at(t), Some(bytes(t)), bytes(t));
            seen.push((t, s.average(), s.shown()));
        }
        (s, seen)
    }

    /// 1 MB/s for 5 s, then 3 MB/s.
    fn step(t: f64) -> u64 {
        if t < 5.0 {
            (t * MB) as u64
        } else {
            (5.0 * MB + (t - 5.0) * 3.0 * MB) as u64
        }
    }

    fn every(gap: f64, until: f64) -> Vec<f64> {
        (1..)
            .map(|n| n as f64 * gap)
            .take_while(|t| *t <= until + 1e-9)
            .collect()
    }

    /// Frames 25 a second, four a second, twice a second, or uneven: the same bytes make the
    /// same average (the old fixed weight settled in 0.5 s at one and in 6 s at another).
    #[test]
    fn the_same_bytes_make_the_same_average_whatever_the_frames() {
        let uneven: Vec<f64> = (1..)
            .scan(0.0, |t, n: u32| {
                *t += [0.25, 0.31, 0.19, 0.27, 0.42, 0.04][n as usize % 6];
                Some(*t)
            })
            .take_while(|t| *t <= 10.0)
            .chain([10.0])
            .collect();
        let gaps = [
            every(0.04, 10.0),
            every(0.25, 10.0),
            every(0.5, 10.0),
            uneven,
        ];
        for check in [6.5, 10.0] {
            let averages: Vec<f64> = gaps
                .iter()
                .map(|times| {
                    let upto: Vec<f64> = times.iter().copied().filter(|t| *t <= check).collect();
                    run(&upto, step).0.average()
                })
                .collect();
            let (lo, hi) = averages
                .iter()
                .fold((f64::MAX, 0.0f64), |(lo, hi), a| (lo.min(*a), hi.max(*a)));
            assert!(hi / lo < 1.04, "at {check} s: {averages:?}");
        }
    }

    /// It settles on a new pace: about two thirds of the way in three seconds, all of it in 15.
    #[test]
    fn it_settles_on_a_new_pace() {
        let (s, seen) = run(&every(0.25, 20.0), step);
        assert!(
            (s.average() / (3.0 * MB) - 1.0).abs() < 0.01,
            "{}",
            s.average()
        );
        let after_3 = seen.iter().find(|(t, ..)| *t >= 8.0).unwrap().1 / MB;
        assert!((2.1..2.5).contains(&after_3), "{after_3}");
    }

    /// From the first figure on, the average is the speed, not a climb from 0; the wait for the
    /// first byte isn't counted in it.
    #[test]
    fn it_starts_at_the_speed() {
        let (s, _) = run(&every(0.25, 0.5), |t| (t * MB) as u64);
        assert!((s.average() / MB - 1.0).abs() < 1e-6, "{}", s.average());
        let (s, _) = run(&every(0.25, 2.5), |t| ((t - 2.0).max(0.0) * MB) as u64);
        assert!((s.average() / MB - 1.0).abs() < 0.15, "{}", s.average());
    }

    /// A steady download whose bytes come in bursts (64 KB at a time, read at uneven frames)
    /// shows a steady figure: within 3 % of its speed once it has had three seconds.
    #[test]
    fn steady_bytes_show_a_steady_figure() {
        let chunk = 64 * 1024;
        let bursts = |t: f64| ((t * 2.0 * MB) as u64 / chunk) * chunk;
        let times: Vec<f64> = (1..)
            .scan(0.0, |t, n: u32| {
                *t += [0.25, 0.21, 0.3, 0.04, 0.33][n as usize % 5];
                Some(*t)
            })
            .take_while(|t| *t <= 20.0)
            .collect();
        let (_, seen) = run(&times, bursts);
        for (t, _, shown) in seen.iter().filter(|(t, ..)| *t >= 3.0) {
            assert!((shown / (2.0 * MB) - 1.0).abs() < 0.03, "{shown} at {t}");
        }
    }

    /// The figure shown changes on the clock's ticks, twice a second, however often it is read;
    /// the average moves under it meanwhile.
    #[test]
    fn the_figure_shown_changes_twice_a_second() {
        // A speed that wobbles about 1 MB/s.
        let wobble = |t: f64| ((t + 0.5 * (1.0 - t.cos())) * MB) as u64;
        let (_, seen) = run(&every(0.04, 5.0), wobble);
        let changes: Vec<_> = seen.windows(2).filter(|w| w[0].2 != w[1].2).collect();
        // One each tick after the first.
        let ticks = (5.0 / SHOWN_EVERY) as usize;
        assert!((ticks - 1..=ticks).contains(&changes.len()), "{changes:?}");
        for w in &changes {
            assert_ne!(shown_tick(at(w[0].0)), shown_tick(at(w[1].0)), "{w:?}");
        }
        // Between ticks the figure stays as it is.
        let within: Vec<_> = seen
            .iter()
            .filter(|(t, ..)| (2.1..2.45).contains(t))
            .collect();
        assert!(within.iter().all(|x| x.2 == within[0].2));
        assert!(within.first().unwrap().1 != within.last().unwrap().1);
        // The next frame is asked for as the clock ticks.
        let wait = until_shown(at(2.3)).as_secs_f64();
        assert!((0.2..0.21).contains(&wait), "{wait}");
        assert_eq!(
            shown_tick(at(2.3) + until_shown(at(2.3))),
            shown_tick(at(2.6))
        );
    }

    /// The list's progress clock ticks every 250 ms, four times a second, however often
    /// it is read (#1441).
    #[test]
    fn the_list_progress_changes_four_times_a_second() {
        assert_eq!(SHOWN_PROGRESS_EVERY, 0.25);
        // On the processor, a tick of both clocks: a whole number of each (#2637).
        for every in [SHOWN_EVERY, SHOWN_PROGRESS_EVERY] {
            let n = ON_PROCESSOR_EVERY / every;
            assert_eq!(n, n.round());
        }
        assert_eq!(progress_tick(at(0.1)), progress_tick(at(0.2)));
        assert_ne!(progress_tick(at(0.2)), progress_tick(at(0.3)));
        assert_eq!(progress_tick(at(1.0)), 4);
    }

    /// The next frame is asked for as the progress clock ticks, so a figure read on one
    /// tick never waits a whole tick after the one it missed (#1441).
    #[test]
    fn the_next_frame_is_asked_for_as_the_progress_clock_ticks() {
        let wait = until_progress_tick(at(2.3)).as_secs_f64();
        assert!((0.2..0.21).contains(&wait), "{wait}");
        assert_eq!(
            progress_tick(at(2.3) + until_progress_tick(at(2.3))),
            progress_tick(at(2.5))
        );
    }

    /// The time left goes with the figure shown: from the bytes done when it was read.
    #[test]
    fn the_time_left_goes_with_the_figure_shown() {
        let (s, _) = run(&every(0.04, 4.02), |t| (t * MB) as u64);
        let left = s.seconds_left((10.0 * MB) as u64).unwrap();
        assert!((left - 6.0).abs() < 0.05, "{left}");
        assert_eq!(Speed::new(at(0.0), Some(0), 0).seconds_left(100), None);
    }

    /// Nothing for a while: 0, not what is left of the average. Every byte in (#736): 0 at once.
    /// Fewer bytes than before (a connection's dropped, a file started over): the average goes
    /// on, no jump.
    #[test]
    fn a_stall_an_end_and_a_start_over() {
        let mut times = every(0.25, 3.0);
        times.extend(every(0.25, STILL + 1.0).into_iter().map(|t| t + 3.0));
        let (s, _) = run(&times, |t| (t.min(3.0) * MB) as u64);
        assert_eq!((s.average(), s.shown()), (0.0, 0.0));

        let (mut s, _) = run(&every(0.25, 3.0), |t| (t * MB) as u64);
        let done = (3.1 * MB) as u64;
        s.clear(at(3.1), Some(done), done);
        assert_eq!((s.average(), s.shown()), (0.0, 0.0));

        let (mut s, _) = run(&every(0.25, 3.0), |t| (t * MB) as u64);
        s.read(at(3.25), Some(1000), 1000);
        assert!((s.average() / MB - 1.0).abs() < 1e-6, "{}", s.average());
        let more = 1000 + MB as u64 / 4;
        s.read(at(3.5), Some(more), more);
        assert!((s.average() / MB - 1.0).abs() < 1e-6, "{}", s.average());
    }

    /// A torrent's speed (#3670): the bytes as they arrive, whatever the size of its pieces,
    /// which are done only whole. Pieces of 16 KB to 64 MB at a wobbling 1 MB/s show the very
    /// figures a file arriving so shows, and the time left moves with the bytes too, never by a
    /// piece at a time.
    #[test]
    fn a_torrents_speed_is_the_same_whatever_its_pieces() {
        let arrives = |t: f64| ((t + 0.5 * (1.0 - t.cos())) * MB) as u64;
        let times = every(0.25, 100.0);
        let (_, file) = run(&times, arrives);
        let size = (200.0 * MB) as u64;
        for piece in [16 << 10, 1 << 20, 16 << 20, 64u64 << 20] {
            let mut s = Speed::new(at(0.0), Some(0), 0);
            for (t, average, shown) in &file {
                let arrived = arrives(*t);
                s.read(at(*t), Some(arrived), arrived / piece * piece);
                assert_eq!(
                    (s.average(), s.shown()),
                    (*average, *shown),
                    "at {t} s, pieces of {piece}"
                );
                if *t > 5.0 {
                    let left = s.seconds_left(size).unwrap() * s.shown();
                    let real = (size - arrived) as f64;
                    assert!(
                        (left - real).abs() < 1.5 * MB,
                        "{left} bytes left shown, {real} really, at {t} s, pieces of {piece}"
                    );
                }
            }
        }
    }

    /// A torrent's count of what arrived starts once it is in the session, and from 0 again when
    /// it resumes (#3670): neither what came before nor the drop to 0 is a speed.
    #[test]
    fn a_torrents_count_starting_and_starting_over_is_no_speed() {
        let had = (300.0 * MB) as u64;
        let mut s = Speed::new(at(0.0), None, had);
        s.read(at(0.25), None, had);
        // In the session, already running: 80 MB came before the first look.
        for t in every(0.25, 4.0).into_iter().map(|t| t + 0.25) {
            s.read(at(t), Some(((80.0 + t) * MB) as u64), had);
            assert!(s.average() < 1.01 * MB, "{} at {t}", s.average());
        }
        assert!((s.average() / MB - 1.0).abs() < 0.01, "{}", s.average());
        // Its count starts over.
        for t in every(0.25, 4.0) {
            s.read(at(4.25 + t), Some((t * MB) as u64), had);
            assert!(
                (s.average() / MB - 1.0).abs() < 0.1,
                "{} at {t}",
                s.average()
            );
        }
    }

    /// A torrent's piece that fails its check is thrown away and comes again (#3670): the speed
    /// goes on (the bytes did arrive), and the time left, once more has arrived than was
    /// missing, is unknown rather than 0, until the next piece is done.
    #[test]
    fn a_piece_thrown_away_leaves_the_speed_and_no_false_time_left() {
        let size = (8.0 * MB) as u64;
        let mut s = Speed::new(at(0.0), Some(0), 0);
        for t in every(0.25, 15.75) {
            s.read(at(t), Some((t * MB) as u64), 0);
            assert!((s.average() / MB - 1.0).abs() < 1e-6, "{}", s.average());
            let left = s.seconds_left(size);
            match t {
                t if t < 1.0 => {}
                t if t < 8.0 => assert!((left.unwrap() - (8.0 - t)).abs() < 0.6, "{left:?} at {t}"),
                t if t > 8.5 => assert_eq!(left, None, "at {t}"),
                _ => {}
            }
        }
        // Another torrent piece done: known again.
        s.read(at(16.5), Some((16.5 * MB) as u64), size / 2);
        assert!((s.seconds_left(size).unwrap() - 4.0).abs() < 0.1);
    }
}

/// Which speed limit a download's Transfer rate names, and how (#1191).
#[cfg(test)]
mod limit_tests {
    use super::{Limit, limit_rate, limiter_hint, phone_speed_in, rate_in};
    use std::path::Path;

    const KB: u64 = 1024;

    #[test]
    fn its_own_limit_binds_until_the_shared_one_is_tighter() {
        assert_eq!(Limit::binding(None, None, 1), None);
        assert_eq!(
            Limit::binding(Some(10 * KB), None, 3),
            Some(Limit::One(10 * KB))
        );
        assert_eq!(
            Limit::binding(None, Some(500 * KB), 3),
            Some(Limit::All(500 * KB))
        );
        // One download at 10 KB/s under 500 KB/s for all: its own limit holds it.
        assert_eq!(
            Limit::binding(Some(10 * KB), Some(500 * KB), 1),
            Some(Limit::One(10 * KB))
        );
        // 50 of them at 10 KB/s fill 500 KB/s exactly: still their own.
        assert_eq!(
            Limit::binding(Some(10 * KB), Some(500 * KB), 50),
            Some(Limit::One(10 * KB))
        );
        // 51 would take more than 500 KB/s together: the shared limit holds them.
        assert_eq!(
            Limit::binding(Some(10 * KB), Some(500 * KB), 51),
            Some(Limit::All(500 * KB))
        );
        // Its own above the shared one: the shared one, even alone.
        assert_eq!(
            Limit::binding(Some(800 * KB), Some(500 * KB), 1),
            Some(Limit::All(500 * KB))
        );
        // No count (asked before it runs) counts it alone; no overflow at the top.
        assert_eq!(
            Limit::binding(Some(10 * KB), Some(500 * KB), 0),
            Some(Limit::One(10 * KB))
        );
        assert_eq!(
            Limit::binding(Some(u64::MAX), Some(500 * KB), 2),
            Some(Limit::All(500 * KB))
        );
    }

    #[test]
    fn limits_read_as_typed() {
        assert_eq!(limit_rate(512 * KB), "512 KB/sec");
        assert_eq!(limit_rate(2048 * KB), "2048 KB/sec");
        // Below a kilobyte (a share of the limit for all): never "0 KB/sec".
        assert_eq!(limit_rate(100), "1 KB/sec");
    }

    /// #2674: speeds in bits are decimal, as lines are sold: a 100 Mbit/s line's 12.5 million
    /// bytes a second read "100.000 Mbit/s", never 95.367 (1024-based).
    #[test]
    fn speeds_in_bits_match_the_line() {
        assert_eq!(rate_in(12_500_000.0, true), "100.000 Mbit/s");
        assert_eq!(rate_in(125_000_000.0, true), "1.000 Gbit/s");
        assert_eq!(rate_in(64_000.0, true), "512.000 Kbit/s");
        assert_eq!(rate_in(12_187_628.0, true), "97.501 Mbit/s");
        // The same speeds in bytes, as before.
        assert_eq!(rate_in(12_187_628.0, false), "11.623 MB/sec");
        assert_eq!(rate_in(64_000.0, false), "62.500 KB/sec");
        // No speed, in bits too.
        assert_eq!(rate_in(-0.0, true), "0.000 Kbit/s");
        assert_eq!(rate_in(f64::NAN, true), "0.000 Kbit/s");
        // The phone: no decimals under a megabit, one above.
        assert_eq!(phone_speed_in(64_000.0, true), "512 Kbit/s");
        assert_eq!(phone_speed_in(1_462_500.0, true), "11.7 Mbit/s");
        assert_eq!(phone_speed_in(1_462_500.0, false), "1.4 MB/s");
        assert_eq!(phone_speed_in(250_000_000.0, true), "2.0 Gbit/s");
    }

    /// A number that would print as 1000 of a unit is written in the next one (as bytes do at
    /// 1024): 999,999.6 bits a second is "1.000 Mbit/s", never "1000.000 Kbit/s".
    #[test]
    fn bits_round_into_the_next_unit() {
        assert_eq!(rate_in(999_999.6 / 8.0, true), "1.000 Mbit/s");
        assert_eq!(rate_in(999_999.0 / 8.0, true), "999.999 Kbit/s");
        assert_eq!(rate_in(999_999_999.6 / 8.0, true), "1.000 Gbit/s");
        assert_eq!(phone_speed_in(999_600.0 / 8.0, true), "1.0 Mbit/s");
        assert_eq!(phone_speed_in(999_400.0 / 8.0, true), "999 Kbit/s");
    }

    /// #2674's guard: every speed MDM shows goes through the formatters above (`rate`,
    /// `phone_speed`), which follow the bits option. A speed unit written anywhere else in the
    /// app's code would show bytes with the option on. Speed limits are the exception, by the
    /// owner's choice: they stay in KBytes/sec, shown (`limit_rate`) and typed (the Speed
    /// Limiter's boxes, listed below one by one).
    #[test]
    fn every_speed_goes_through_the_shared_formatter() {
        const UNITS: &[&str] = &[
            "KB/sec",
            "MB/sec",
            "GB/sec",
            "KBytes/sec",
            "KB/s\"",
            "MB/s\"",
            "KB/s ",
            "MB/s ",
        ];
        // Where a byte unit may stand, and why.
        const ALLOWED: &[(&str, &str)] = &[
            // The formatters themselves.
            ("model.rs", ""),
            // The remote page's unit templates, sent with its bits switch.
            ("remote.rs", "\"{n} KB/sec\""),
            ("remote.rs", "\"{n} MB/sec\""),
            // The Speed Limiter's boxes: limits stay in KBytes/sec, whatever the option says.
            // Downloads → Speed Limiter → Settings: its sentence and its second box's unit.
            ("dialogs.rs", "{kb} KBytes/sec"),
            ("dialogs.rs", "crate::i18n::t(\"KBytes/sec\")"),
            // A progress window's Speed Limiter tab (download and upload boxes).
            ("progress.rs", "crate::i18n::t(\"KBytes/sec\")"),
            // Torrent settings' upload limit.
            ("torrentdlg.rs", "crate::i18n::t(\"KBytes/sec\")"),
            // The phone's limit boxes and their rows.
            ("phonesettings.rs", "crate::i18n::t(\"KB/s\")"),
            // Import settings' review of the limits.
            ("settingsnames.rs", "Unit::KbPerSec =>"),
            // The phone kit's parts gallery: a sample slider, not a speed.
            ("phonekit.rs", "tr(\"KBytes/sec\")"),
            // Log lines (not shown to users).
            ("sharecap.rs", "tracing::"),
        ];
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        let mut dirs = vec![src.clone()];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    files.push(p);
                }
            }
        }
        let mut found = Vec::new();
        for f in &files {
            let name = f.file_name().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(f).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            for (k, line) in lines.iter().enumerate() {
                let t = line.trim_start();
                // A test module (they end the files): its strings are expectations.
                if t.starts_with("#[cfg(test)]")
                    && lines[k + 1..]
                        .iter()
                        .find(|l| !l.trim().is_empty())
                        .is_some_and(|l| l.trim_start().starts_with("mod "))
                {
                    break;
                }
                if t.starts_with("//") || !UNITS.iter().any(|u| line.contains(u)) {
                    continue;
                }
                // A log line's format string may run over the lines below `tracing::`.
                let near = lines[k.saturating_sub(3)..=k].join("\n");
                let ok = ALLOWED
                    .iter()
                    .any(|(file, mark)| *file == name && (mark.is_empty() || near.contains(mark)));
                if !ok {
                    found.push(format!("{name}:{}: {}", k + 1, t));
                }
            }
        }
        assert!(
            found.is_empty(),
            "speeds written outside the shared formatter (model.rs) miss the bits option:\n{}",
            found.join("\n")
        );
    }

    #[test]
    fn transfer_rate_tip_and_hint() {
        assert_eq!(
            Limit::One(512 * KB).after("511.998 KB/sec"),
            "511.998 KB/sec (limit: 512 KB/sec)"
        );
        assert_eq!(
            Limit::All(1024 * KB).after("340.112 KB/sec"),
            "340.112 KB/sec (limit for all downloads: 1024 KB/sec)"
        );
        assert_eq!(
            Limit::One(10 * KB).tip(),
            "Speed Limiter: at most 10 KB/sec for this download"
        );
        assert_eq!(
            Limit::All(500 * KB).tip(),
            "Speed Limiter: 500 KB/sec for all downloads together"
        );
        assert_eq!(limiter_hint(None, None), None);
        assert_eq!(
            limiter_hint(Some(10 * KB), None).as_deref(),
            Some("Speed Limiter: 10 KB/sec per download")
        );
        assert_eq!(
            limiter_hint(None, Some(500 * KB)).as_deref(),
            Some("Speed Limiter: 500 KB/sec for all downloads")
        );
        assert_eq!(
            limiter_hint(Some(10 * KB), Some(500 * KB)).as_deref(),
            Some("Speed Limiter: 10 KB/sec per download, 500 KB/sec for all")
        );
    }
}

#[cfg(test)]
mod duration_tests {
    use super::*;

    fn sample_item() -> Item {
        Item::new(
            1,
            "https://files.example.com/a.bin".parse().unwrap(),
            PathBuf::from("a.bin"),
            Category::General,
        )
    }

    #[test]
    fn formats_compact_mm_ss_and_hh_mm_ss() {
        assert_eq!(duration(0), "00:00");
        assert_eq!(duration(999), "00:00");
        assert_eq!(duration(1_000), "00:01");
        assert_eq!(duration(14_000), "00:14");
        assert_eq!(duration(155_000), "02:35");
        assert_eq!(duration(3_599_999), "59:59");
        assert_eq!(duration(3_600_000), "01:00:00");
        assert_eq!(duration(4_355_000), "01:12:35");
        assert_eq!(duration(360_000_000), "100:00:00");
    }

    #[test]
    fn tick_active_accumulates_without_subms_drift_and_excludes_paused_gaps() {
        let t0 = 10_000_000u64;
        let mut cursor = Some(t0);
        let mut total = None;

        // Sub-millisecond polls carry remainder forward instead of losing time.
        tick_active(&mut cursor, &mut total, t0 + 600);
        assert_eq!(total, Some(0));
        tick_active(&mut cursor, &mut total, t0 + 1_200);
        assert_eq!(total, Some(1));
        tick_active(&mut cursor, &mut total, t0 + 2_000_000);
        assert_eq!(total, Some(2_000));

        // Paused: cursor cleared, 10 s elapse, then resumed with a fresh cursor.
        cursor = None;
        let resumed = t0 + 12_000_000;
        tick_active(&mut cursor, &mut total, resumed);
        assert_eq!(total, Some(2_000), "paused time is never added");

        cursor = Some(resumed);
        tick_active(&mut cursor, &mut total, resumed + 3_000_000);
        assert_eq!(total, Some(5_000), "only active time counts across resume");
    }

    #[test]
    fn awake_clock_is_monotonic_while_awake() {
        let a = awake_us();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let b = awake_us();
        assert!(b >= a + 10_000, "awake_us did not advance: {a} -> {b}");
    }

    #[test]
    fn seeding_cursor_never_modifies_active_ms() {
        let mut cursor = None;
        let mut total = Some(42_000);
        tick_active(&mut cursor, &mut total, 60_000_000);
        assert_eq!(total, Some(42_000));

        let mut unmeasured = None;
        tick_active(&mut cursor, &mut unmeasured, 60_000_000);
        assert_eq!(unmeasured, None);
    }

    /// Waiting to retry isn't downloading (#2433): the wait is skipped, the time after it counts.
    #[test]
    fn a_wait_to_retry_is_not_counted() {
        let t0 = 5_000_000u64;
        let mut cursor = Some(t0);
        let mut total = None;
        account(&mut cursor, &mut total, t0 + 2_000_000, 0, false);
        assert_eq!(total, Some(2_000));
        // 30 s waiting to retry: skipped.
        account(&mut cursor, &mut total, t0 + 32_000_000, 0, true);
        assert_eq!(total, Some(2_000), "the wait isn't counted");
        // Receiving again: only what follows counts.
        account(&mut cursor, &mut total, t0 + 35_000_000, 0, false);
        assert_eq!(total, Some(5_000));
    }

    /// What counts as waiting to retry (#2433): every connection waiting, before the first data
    /// too; not while one still connects or receives, nor once it is done.
    #[test]
    fn waiting_to_retry_is_every_connection_waiting() {
        use mdm_engine::download::{ConnStatus, ConnView};
        let url: Url = "https://files.example.com/a.bin".parse().unwrap();
        let p = mdm_tools::video::Progress {
            state: mdm_tools::video::State::Running,
            downloaded: 0,
            total: None,
            speed: 0.0,
            events: Vec::new(),
            side_files: Vec::new(),
            sub_problems: Vec::new(),
            engine: None,
            helper: None,
            merging: None,
            merge_failed: None,
            no_picture: None,
            ffmpeg: None,
            chapter_files: Vec::new(),
            recorded: 0,
            recording: false,
            starting: false,
        };
        let conn = |id, status| ConnView {
            id,
            downloaded: 0,
            status,
            speed: 0,
            mirror: None,
        };
        let busy = || ConnStatus::Retrying(mdm_engine::Error::BotCheck);
        let mut s = tool_snapshot(p, &url);
        s.connections = vec![];
        assert!(!waiting_to_retry(&s), "no connection: not waiting");
        s.state = State::Probing;
        s.connections = vec![conn(0, busy())];
        assert!(waiting_to_retry(&s), "the first request waits to retry");
        s.state = State::Downloading;
        s.connections = vec![conn(0, busy()), conn(1, ConnStatus::Finished)];
        assert!(waiting_to_retry(&s));
        s.connections = vec![conn(0, busy()), conn(1, ConnStatus::Receiving)];
        assert!(!waiting_to_retry(&s), "one still receives");
        s.connections = vec![conn(0, busy()), conn(1, ConnStatus::Connecting)];
        assert!(!waiting_to_retry(&s), "one connects");
        s.state = State::Done;
        s.connections = vec![conn(0, busy())];
        assert!(!waiting_to_retry(&s));
    }

    /// A download begun before the time was kept, resumed now (#2433): it had data and no time,
    /// so it stays without one rather than show its old bytes over this run's time.
    #[test]
    fn an_old_download_resumed_stays_untimed() {
        let mut cursor = Some(1_000_000u64);
        let mut total = None;
        account(&mut cursor, &mut total, 9_000_000, 4_096, false);
        assert_eq!(total, None, "no time for a download with an untimed past");
        assert_eq!(cursor, None, "and none counted later in this run");
        account(&mut cursor, &mut total, 20_000_000, 4_096, false);
        assert_eq!(total, None);
        // One that has time kept goes on counting after a restart, whatever it had.
        let mut cursor = Some(1_000_000u64);
        let mut total = Some(7_000);
        account(&mut cursor, &mut total, 3_000_000, 4_096, false);
        assert_eq!(total, Some(9_000));
    }

    /// Pause, resume and a restart of MDM in between (#2433): the time adds up over the runs,
    /// and the average speed is everything over all of it.
    #[test]
    fn time_adds_up_over_pauses_and_restarts() {
        let mut item = sample_item();
        // First run: 4 s, then paused (the run's cursor is gone).
        let mut cursor = Some(0u64);
        account(&mut cursor, &mut item.active_ms, 4_000_000, 0, false);
        item.downloaded = 4 * 1024 * 1024;
        // Saved and loaded again (MDM restarted), then resumed for 4 s more.
        let json = serde_json::to_string(&item).unwrap();
        let mut item: Item = serde_json::from_str(&json).unwrap();
        assert_eq!(item.active_ms(), Some(4_000));
        let mut cursor = Some(100_000_000u64);
        account(
            &mut cursor,
            &mut item.active_ms,
            104_000_000,
            item.downloaded,
            false,
        );
        item.downloaded = 8 * 1024 * 1024;
        assert_eq!(item.active_ms(), Some(8_000));
        assert_eq!(item.average_rate(), Some(1024.0 * 1024.0));
        assert_eq!(item.time_taken(), Some(time(8.0)));
        // A download from a list saved before the time was kept: nothing shown.
        item.active_ms = None;
        assert_eq!(item.time_taken(), None);
        assert_eq!(item.average_rate(), None);
    }

    #[test]
    fn active_ms_persists_without_instant_and_loads_old_json_as_none() {
        let mut item = sample_item();
        assert_eq!(item.active_ms(), None);
        assert_eq!(item.duration_text(), "");
        let json_none = serde_json::to_string(&item).unwrap();
        assert!(!json_none.contains("active_ms"));
        let reloaded_old: Item = serde_json::from_str(&json_none).unwrap();
        assert_eq!(reloaded_old.active_ms(), None);
        assert_eq!(reloaded_old.duration_text(), "");

        item.active_ms = Some(155_000);
        assert_eq!(item.duration_text(), "02:35");
        let json = serde_json::to_string(&item).unwrap();
        assert!(json.contains("\"active_ms\":155000"));
        assert!(!json.contains("active_at"));
        let reloaded: Item = serde_json::from_str(&json).unwrap();
        assert_eq!(reloaded.active_ms(), Some(155_000));
        assert!(reloaded.live.is_none());
    }
}
