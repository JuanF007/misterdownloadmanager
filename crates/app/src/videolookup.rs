//! The browser's quality menu over a video (the extension's button, crates/nmhost): MDM looks
//! the video up with yt-dlp on a thread of its own and answers at once with a token
//! (`video_lookup`); the browser asks how it goes (`video_poll`) and sends the choice made there
//! (`video_pick`), a place in the list MDM offered, which MDM downloads with its own selector for
//! it and the look-up's own browser context.
//!
//! Faster than a look-up and a download each running yt-dlp on the page:
//! - an HLS playlist or a DASH manifest MDM can read exactly as yt-dlp would is read by MDM itself
//!   (`mdm_tools::manifest`), and its qualities offered a second and more sooner; yt-dlp looks
//!   it up at the same time, for the download;
//! - yt-dlp's look-up is kept as it answered (`InfoSlot`), and the download chosen from it
//!   starts from it instead of reading the page again (`mdm_tools::video::Preloaded`);
//! - a second click on the same video, with exactly the same browser context, shares the first
//!   one's look-up while it runs or once it found the video ([`Lookups::share`]).
//!
//! Nothing else is shared between look-ups (a private window's never meets another's, a failure
//! is never reused), and none is kept past 10 minutes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use mdm_ipc::api::{VideoChoice, VideoLookupAnswer, VideoNotice, VideoSubtitle, lookup};
use mdm_tools::resolve::{Choice, Looked, Video};
use mdm_tools::video::{InfoSlot, LOOKUP_WAIT, Preloaded, Subs};

use crate::videodlg::VideoAdd;

/// How long a look-up's token is kept.
pub const TTL: Duration = Duration::from_secs(10 * 60);
/// Look-ups kept at once; a new one makes room by forgetting the oldest.
pub const KEPT: usize = 20;
/// yt-dlp look-ups running at once; one more is answered `busy`.
pub const RUNNING: usize = 2;
/// Choices offered at most (a page has a handful, twice that with the pictures alone, #1735; the
/// browser's messages are capped at 1 MB).
const CHOICES: usize = 96;
/// The longest title and message sent to the browser.
const TITLE_MAX: usize = 300;
const MESSAGE_MAX: usize = 2000;

/// Where a look-up is.
#[derive(Debug, Default)]
pub enum Found {
    #[default]
    Looking,
    /// A video, with the choices offered for it (none: nothing this can download).
    Video(Video, Vec<Choice>),
    /// A list of videos (a playlist, a channel): chosen from in MDM's window.
    List,
    /// yt-dlp's error.
    Failed(String),
    /// Not looked up: its helpers aren't there ([`Missing`]).
    NotLooked(Missing),
}

/// Why a look-up wasn't run: what the menu is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// yt-dlp isn't installed.
    Ytdlp,
    /// The first read of the helpers didn't come in time ([`Helpers::Later`]).
    Late,
}

impl Missing {
    /// The menu's answer.
    pub fn answer(self) -> VideoLookupAnswer {
        match self {
            Missing::Ytdlp => VideoLookupAnswer::failed(lookup::NO_YTDLP, None),
            Missing::Late => VideoLookupAnswer::failed(lookup::ERROR, Some(no_helpers_yet())),
        }
    }
}

/// yt-dlp's program, whether ffmpeg is there (the qualities that need merging are offered), and
/// whether yt-dlp is the system's own copy (which MDM never updates automatically).
pub struct Known {
    pub exe: PathBuf,
    pub merge: bool,
    pub system_ytdlp: bool,
}

/// The helpers a look-up runs with, as the shared status has them (helperstatus.rs).
pub enum Helpers {
    /// Known already from the shared status.
    Known(Known),
    /// Not known yet (the browser started MDM for this look-up, before the first read of them was
    /// in): the look-up's own thread waits for them, never the window's.
    Later(Box<dyn FnOnce() -> Result<Known, Missing> + Send>),
}

/// How long a look-up that came before the first read of the helpers waits for it, on its own
/// thread ([`Helpers::Later`]).
pub const HELPERS_WAIT: Duration = Duration::from_secs(10);

/// The helpers for a look-up of the browser's menu: as `latest` (the shared status's latest copy)
/// has them, or, with none yet, as `shared`'s first copy will, waited for on the look-up's own
/// thread at most `limit` (and asked for, if it wasn't). Never a file call nor a wait here (the
/// window's thread). Err: answered at once ([`Missing::answer`]: yt-dlp isn't there).
pub fn helpers_for(
    latest: Option<Arc<crate::helperstatus::Status>>,
    shared: &'static crate::helperstatus::Shared,
    limit: Duration,
) -> Result<Helpers, Missing> {
    match latest {
        Some(status) => tools_of(&status).map(Helpers::Known),
        None => {
            shared.opened();
            Ok(Helpers::Later(Box::new(move || {
                let status = shared.wait_first(limit).ok_or(Missing::Late)?;
                tools_of(&status)
            })))
        }
    }
}

/// What the menu says when the helpers weren't known in time.
fn no_helpers_yet() -> String {
    // i18n: the browser's video menu, when MDM had just started and couldn't find out in time whether yt-dlp is installed
    crate::i18n::t("MDM couldn't check its helpers in time. Try again in a moment.").to_owned()
}

/// yt-dlp's program, whether ffmpeg is there, and whether yt-dlp is the system's copy, from
/// `status`.
fn tools_of(status: &crate::helperstatus::Status) -> Result<Known, Missing> {
    let tool = status.found.ytdlp.as_ref().ok_or(Missing::Ytdlp)?;
    Ok(Known {
        exe: tool.exe.clone(),
        merge: status.found.ffmpeg.is_some(),
        system_ytdlp: tool.is_system(),
    })
}

impl Found {
    /// What yt-dlp's look-up found, with the choices the Download video window offers for it
    /// (merged qualities when `merge`: ffmpeg is there): in Options' sound language when the
    /// video's sound comes in several, else its original, then each other language's sound
    /// (#1961).
    pub fn of(res: Result<Looked, String>, merge: bool) -> Found {
        match res {
            Ok(Looked::Video(v)) => {
                let preferred = crate::settings::sound_language();
                let choices =
                    mdm_tools::resolve::choices_by_language(&v, merge, preferred.as_deref());
                Found::Video(v, choices)
            }
            Ok(Looked::List(_)) => Found::List,
            Err(e) => Found::Failed(e),
        }
    }
}

/// A look-up's state: written by its thread, read by the questions about it.
pub type Shared = Arc<Mutex<Found>>;

/// The state, even when a thread panicked holding it (it only ever writes a whole value).
fn lock(found: &Shared) -> MutexGuard<'_, Found> {
    found.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One look-up's token.
struct Search {
    /// What yt-dlp looks up.
    address: String,
    /// The browser's request context it came with ([`context_of`]): yt-dlp's, then its
    /// download's.
    context: mdm_ipc::Command,
    /// The browser's cookie store it came from.
    store_id: Option<String>,
    created: Instant,
    found: Shared,
    /// yt-dlp's look-up as it answered, for the download chosen from it.
    info: InfoSlot,
    /// Its choices are merged qualities (ffmpeg was there): known once its helpers are
    /// ([`Helpers::Later`]: set by its thread before anything is found).
    merge: Merge,
    /// Whether the look-up ran the system's yt-dlp (#2973, #2731): known once its helpers are.
    system_ytdlp: Merge,
    /// The menu that asked lists the picture without its sound too (#1735, [`offered`]).
    silent: bool,
}

/// Whether a look-up's choices are merged qualities, once known.
pub type Merge = Arc<OnceLock<bool>>;

/// A [`Merge`] known already.
fn merge_of(merge: bool) -> Merge {
    Arc::new(OnceLock::from(merge))
}

/// What makes two clicks one look-up ([`Lookups::share`]): the address looked up and everything
/// of the browser's context yt-dlp asks with, exactly, and merged choices or not. Not the page's
/// title: each click keeps its own (the file is named after its page, #345).
#[derive(PartialEq)]
struct Key {
    address: String,
    private: bool,
    store_id: Option<String>,
    cookies: Option<String>,
    jar: Vec<mdm_ipc::BrowserCookie>,
    referer: Option<String>,
    origin: Option<String>,
    user_agent: Option<String>,
    merge: bool,
}

impl Key {
    fn of(context: &mdm_ipc::Command, store_id: &Option<String>, merge: bool) -> Key {
        Key {
            address: context.video_page.clone().unwrap_or_default(),
            private: context.private,
            store_id: store_id.clone(),
            cookies: context.cookies.clone(),
            jar: context.cookie_jar.clone(),
            referer: context.referer.clone(),
            origin: context.origin.clone(),
            user_agent: context.user_agent.clone(),
            merge,
        }
    }
}

/// A look-up another click may share ([`Lookups::share`]), kept apart from the tokens: a choice
/// taken from one of them leaves it here.
struct Recent {
    key: Key,
    started: Instant,
    found: Shared,
    info: InfoSlot,
    system_ytdlp: Merge,
}

/// A running look-up's place among the [`RUNNING`]: given back when dropped, however its
/// thread ends.
pub struct Running(Arc<AtomicUsize>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A look-up to run on a thread of its own ([`run`]).
pub struct Job {
    pub token: String,
    pub address: String,
    /// yt-dlp's view of the look-up's browser context.
    pub browser: mdm_tools::proc::FromBrowser,
    pub external_subs: Vec<mdm_ipc::ExternalSub>,
    pub found: Shared,
    pub info: InfoSlot,
    /// The qualities that need merging are offered (ffmpeg is there), once its helpers are
    /// known.
    pub merge: Merge,
    /// Whether the look-up ran the system's yt-dlp (#2973), once its helpers are known.
    pub system_ytdlp: Merge,
    pub running: Running,
}

/// A choice made in the browser that fits its look-up.
#[derive(Debug)]
pub struct Picked {
    pub address: String,
    pub context: mdm_ipc::Command,
    pub video: Video,
    pub choice: Choice,
    /// Subtitle language picked in the browser overlay (`Some("")` = None, `Some(code)` = track).
    pub sub_lang: Option<String>,
    pub sub_auto: Option<bool>,
    /// yt-dlp's look-up, for the download (its `Debug` shows nothing of it).
    pub info: InfoSlot,
    pub merge: bool,
}

/// The look-ups the browser's quality menu asked for (`App::lookups`, shared: [`Menu`]).
pub struct Lookups {
    searches: HashMap<String, Search>,
    /// The look-ups a click may share, at most [`KEPT`], for [`TTL`] after they began.
    recent: Vec<Recent>,
    running: Arc<AtomicUsize>,
    /// Options' subtitles (`settings.video_subs`), for the one preselected; None while MDM
    /// starts, before its list is read ([`Menu::starting`]).
    sub_pref: Option<Subs>,
}

impl Default for Lookups {
    fn default() -> Self {
        Lookups {
            searches: HashMap::new(),
            recent: Vec::new(),
            running: Arc::default(),
            sub_pref: Some(Subs::default()),
        }
    }
}

impl Lookups {
    /// Updates the default subtitle preference (`settings.video_subs`) used for preselection.
    pub fn set_sub_pref(&mut self, pref: &Subs) {
        if self.sub_pref.as_ref() != Some(pref) {
            self.sub_pref = Some(pref.clone());
        }
    }
    /// Look `ask` up with `helpers` (yt-dlp's program, and whether ffmpeg is there: the
    /// qualities that need merging are offered, as the window offers them) and the browser's
    /// context of `cmd` (`rt`: for a plain file's server): answered at once, never waiting,
    /// `pending` with its token (`busy` while [`RUNNING`] run already). Helpers not known yet
    /// ([`Helpers::Later`]) are waited for on the look-up's own thread; such a look-up is never
    /// shared (what it offers isn't known before).
    pub fn start(
        &mut self,
        ask: &mdm_ipc::VideoLookup,
        cmd: &mdm_ipc::Command,
        helpers: Helpers,
        rt: tokio::runtime::Handle,
        now: Instant,
    ) -> VideoLookupAnswer {
        let (merge, system_ytdlp) = match &helpers {
            Helpers::Known(k) => (Some(k.merge), Some(k.system_ytdlp)),
            Helpers::Later(_) => (None, None),
        };
        if let Some(merge) = merge
            && let Some(token) = self.share(ask, cmd, merge, now)
        {
            return self.poll(&token, now);
        }
        let Some(job) = self.open(ask, cmd, merge, system_ytdlp, now) else {
            return VideoLookupAnswer::of(lookup::BUSY);
        };
        let (token, found, info) = (job.token.clone(), job.found.clone(), job.info.clone());
        match run(job, helpers, rt) {
            Ok(()) => VideoLookupAnswer::pending(&token),
            // No thread for it (its place came back with the job): said as yt-dlp's error is.
            Err(e) => {
                *lock(&found) = Found::Failed(e.to_string());
                info.fail();
                self.poll(&token, now)
            }
        }
    }

    /// A token of its own for an earlier look-up of the same thing as `ask` with the browser's
    /// context of `cmd` (a second click on the same video): the same address, the same context
    /// for yt-dlp (kind of window, cookie store, cookies, cookie jar, referrer, User-Agent, all
    /// exactly) and the same kind of choices (`merge`). Shared while it runs, if it began less
    /// than [`LOOKUP_WAIT`] ago (no second yt-dlp, no place among the [`RUNNING`] taken), or once
    /// it found the video, within [`TTL`] of its start, never longer. A failure or a list is
    /// never shared: the click looks it up again. None: nothing to share.
    pub fn share(
        &mut self,
        ask: &mdm_ipc::VideoLookup,
        cmd: &mdm_ipc::Command,
        merge: bool,
        now: Instant,
    ) -> Option<String> {
        self.prune(now);
        let context = context_of(ask, cmd);
        let store_id = store(&ask.store_id);
        let key = Key::of(&context, &store_id, merge);
        let earlier = self.recent.iter().find(|r| {
            let age = now.saturating_duration_since(r.started);
            r.key == key
                && match &*lock(&r.found) {
                    Found::Looking => age < LOOKUP_WAIT,
                    Found::Video(..) => age < TTL,
                    Found::List | Found::Failed(_) | Found::NotLooked(..) => false,
                }
        })?;
        let (found, info, system_ytdlp) = (
            earlier.found.clone(),
            earlier.info.clone(),
            earlier.system_ytdlp.clone(),
        );
        if !context.external_subs.is_empty()
            && let Found::Video(v, _) = &mut *lock(&found)
        {
            merge_external_subs(v, &context.external_subs);
        }
        self.make_room();
        let token = mdm_ipc::random_token();
        self.searches.insert(
            token.clone(),
            Search {
                address: key.address,
                context,
                store_id,
                created: now,
                found,
                info,
                merge: merge_of(merge),
                system_ytdlp,
                silent: ask.silent,
            },
        );
        Some(token)
    }

    /// Reuses a recent browser lookup for the Download video dialog when its request context
    /// matches. A failure or a playlist is left for the dialog's own lookup.
    pub fn for_dialog(
        &self,
        page: &str,
        cmd: &mdm_ipc::Command,
        merge: bool,
        now: Instant,
    ) -> Option<(Shared, InfoSlot)> {
        let address = mdm_tools::pages::video_address(page);
        let referer = if address == page {
            cmd.referer.as_ref()
        } else {
            None
        };
        let recent = self.recent.iter().rev().find(|r| {
            let age = now.saturating_duration_since(r.started);
            r.key.address == address
                && r.key.private == cmd.private
                && r.key.cookies == cmd.cookies
                && r.key.jar == cmd.cookie_jar
                && r.key.referer.as_ref() == referer
                && r.key.origin == cmd.origin
                && r.key.user_agent == cmd.user_agent
                && r.key.merge == merge
                && match &*lock(&r.found) {
                    Found::Looking => age < LOOKUP_WAIT,
                    Found::Video(..) => age < TTL,
                    Found::List | Found::Failed(_) | Found::NotLooked(..) => false,
                }
        })?;
        Some((recent.found.clone(), recent.info.clone()))
    }

    /// A new look-up of `ask` with the browser's context of `cmd` (`merge`: offering merged
    /// qualities), for the caller to run ([`run`]); none (`busy`) while [`RUNNING`] run already.
    /// The tests' way in ([`Lookups::start`] opens its own).
    #[cfg(test)]
    pub fn begin(
        &mut self,
        ask: &mdm_ipc::VideoLookup,
        cmd: &mdm_ipc::Command,
        merge: bool,
        now: Instant,
    ) -> Option<Job> {
        self.open(ask, cmd, Some(merge), Some(false), now)
    }

    /// [`Lookups::begin`], with `merge` and `system_ytdlp` not known yet (None: its helpers are
    /// waited for on its thread, [`Helpers::Later`]); a click shares it only when it is known.
    fn open(
        &mut self,
        ask: &mdm_ipc::VideoLookup,
        cmd: &mdm_ipc::Command,
        merge: Option<bool>,
        system_ytdlp: Option<bool>,
        now: Instant,
    ) -> Option<Job> {
        self.prune(now);
        // Places are taken only under the look-ups' lock ([`Menu`]); the look-ups' threads only
        // give them back, so the count can't pass RUNNING between the check and the taking.
        if self.running.load(Ordering::SeqCst) >= RUNNING {
            return None;
        }
        self.running.fetch_add(1, Ordering::SeqCst);
        let running = Running(self.running.clone());
        self.make_room();
        let token = mdm_ipc::random_token();
        let context = context_of(ask, cmd);
        let address = context.video_page.clone().unwrap_or_default();
        let store_id = store(&ask.store_id);
        let found = Shared::default();
        let info = InfoSlot::new(now);
        let merged: Merge = Arc::new(merge.map(OnceLock::from).unwrap_or_default());
        let sys: Merge = Arc::new(system_ytdlp.map(OnceLock::from).unwrap_or_default());
        let job = Job {
            token: token.clone(),
            address: address.clone(),
            browser: crate::videodlg::from_browser(&context),
            external_subs: context.external_subs.clone(),
            found: found.clone(),
            info: info.clone(),
            merge: merged.clone(),
            system_ytdlp: sys.clone(),
            running,
        };
        // The one a later click shares, in place of any earlier one of the same thing.
        if let Some(merge) = merge {
            let key = Key::of(&context, &store_id, merge);
            self.recent.retain(|r| r.key != key);
            while self.recent.len() >= KEPT {
                self.recent.remove(0);
            }
            self.recent.push(Recent {
                key,
                started: now,
                found: found.clone(),
                info: info.clone(),
                system_ytdlp: sys.clone(),
            });
        }
        self.searches.insert(
            token,
            Search {
                address,
                context,
                store_id,
                created: now,
                found,
                info,
                merge: merged,
                system_ytdlp: sys,
                silent: ask.silent,
            },
        );
        Some(job)
    }

    /// Room for one more token: the oldest forgotten while [`KEPT`] are there.
    fn make_room(&mut self) {
        while self.searches.len() >= KEPT {
            let oldest = self
                .searches
                .iter()
                .min_by_key(|(_, s)| s.created)
                .map(|(t, _)| t.clone());
            match oldest {
                Some(t) => self.searches.remove(&t),
                None => break,
            };
        }
    }

    /// How look-up `token` goes (`gone`: never given, or forgotten).
    pub fn poll(&mut self, token: &str, now: Instant) -> VideoLookupAnswer {
        self.prune(now);
        match (self.searches.get(token), &self.sub_pref) {
            (Some(s), Some(pref)) => answer(token, s, pref),
            // MDM is starting: until Options are read (their subtitles and the interface's
            // language, which the answer is in), it is `pending`; the browser asks again.
            (Some(_), None) => VideoLookupAnswer::pending(token),
            (None, _) => VideoLookupAnswer::of(lookup::GONE),
        }
    }

    /// The choice `pick` made in the browser (from a private window: `private`), if it fits
    /// its look-up: found, one of the choices offered, from the same kind of window and the
    /// same cookie store. Taken once: the look-up is forgotten then.
    pub fn pick(
        &mut self,
        pick: &mdm_ipc::VideoPick,
        private: bool,
        now: Instant,
    ) -> Option<Picked> {
        self.prune(now);
        let s = self.searches.get(&pick.token)?;
        if s.context.private != private || s.store_id != store(&pick.store_id) {
            return None;
        }
        // Subtitles only (#2731) and Thumbnail only (#3524) name no place in the list
        // (`SUBS_ONLY_CHOICE`, `THUMB_ONLY_CHOICE`, beyond it).
        if !pick.subs_only && !pick.thumb_only && pick.choice >= CHOICES {
            return None;
        }
        let merge = s.merge.get().copied().unwrap_or(false);
        let (video, choice) = match &*lock(&s.found) {
            // The menu's Subtitles only (#2731): the window's choice, whatever `choice` says.
            Found::Video(v, choices) if pick.subs_only => {
                (v.clone(), subs_only_choice(v, choices)?)
            }
            // Its Thumbnail only (#3524), the same way.
            Found::Video(v, choices) if pick.thumb_only => {
                (v.clone(), thumb_only_choice(v, choices)?)
            }
            Found::Video(v, choices) => (
                v.clone(),
                offered(v, choices, merge, s.silent)
                    .get(pick.choice)?
                    .0
                    .as_ref()
                    .clone(),
            ),
            _ => return None,
        };
        let s = self.searches.remove(&pick.token)?;
        Some(Picked {
            address: s.address,
            context: s.context,
            video,
            choice,
            sub_lang: pick.sub_lang.clone(),
            sub_auto: pick.sub_auto,
            info: s.info,
            // Known: its thread wrote it before the video was found.
            merge,
        })
    }

    /// Forgets the look-ups past [`TTL`], which keep a page's cookies: on the app's clock too, so
    /// with no other look-up coming along.
    pub fn prune(&mut self, now: Instant) {
        self.searches
            .retain(|_, s| now.saturating_duration_since(s.created) < TTL);
        self.recent
            .retain(|r| now.saturating_duration_since(r.started) < TTL);
    }
}

/// The look-ups, shared by the window (`App::lookups`: a choice, Download video's window, the
/// clock's pruning) and the app's command channel, where the browser's look-ups and its
/// questions about them are answered as they arrive ([`answer_here`]). They need no window, and
/// waited for one: the app takes commands on its frames, and a look-up sent as MDM started,
/// before the first frame (seconds on a slow computer), outlasted the channel's 2 s; the
/// browser was told `busy` while the look-up, taken at the first frame, ran for nobody.
#[derive(Clone, Default)]
pub struct Menu(Arc<Mutex<Lookups>>);

impl Menu {
    /// The app's, made as it starts, before its list is read: answers about found videos wait
    /// for Options ([`Lookups::poll`]; set by [`Lookups::set_sub_pref`]).
    pub fn starting() -> Menu {
        Menu(Arc::new(Mutex::new(Lookups {
            sub_pref: None,
            ..Default::default()
        })))
    }

    /// The look-ups, for a moment (nothing waits while they are held: no file call, no wait for
    /// a look-up's thread).
    pub fn lock(&self) -> MutexGuard<'_, Lookups> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The browser's quality menu asking about a look-up: a new one (`video_lookup`, with
    /// `helpers`' yt-dlp and ffmpeg, or a wait for them on its own thread) or a question about one
    /// (`video_poll`), answered at once as the window answered it (`App::quality_menu`); `rt`
    /// for the look-up's thread. None for anything else (a choice: the window adds it).
    pub fn answer(
        &self,
        cmd: &mdm_ipc::Command,
        rt: &tokio::runtime::Handle,
        helpers: impl FnOnce() -> Result<Helpers, Missing>,
    ) -> Option<VideoLookupAnswer> {
        if cmd.video_lookup.is_none() && cmd.video_poll.is_none() {
            return None;
        }
        if crate::app::menu_needs_window(cmd) {
            return Some(VideoLookupAnswer::of(lookup::USE_WINDOW));
        }
        let now = Instant::now();
        if let Some(ask) = &cmd.video_lookup {
            return Some(match helpers() {
                Ok(helpers) => self.lock().start(ask, cmd, helpers, rt.clone(), now),
                Err(missing) => missing.answer(),
            });
        }
        let token = cmd.video_poll.as_ref()?;
        Some(self.lock().poll(token, now))
    }
}

/// The app's command channel, for each question as it arrives (lib.rs, `mdm_ipc::serve_answering`):
/// the quality menu's look-ups and questions about them answered here, on the channel's thread,
/// whatever the window does ([`Menu::answer`], the helpers as the shared status has them, as
/// `App::quality_menu` takes them); everything else (None) for the window, in its turn: the
/// aria2 RPC's questions (which `App::answer` takes first), a paired device's (never the
/// menu's), a choice made in the menu.
pub fn answer_here(
    menu: &Menu,
    cmd: &mdm_ipc::Command,
    rt: &tokio::runtime::Handle,
) -> Option<String> {
    answer_here_with(menu, cmd, rt, || {
        helpers_for(
            crate::helperstatus::latest(),
            crate::helperstatus::shared(),
            HELPERS_WAIT,
        )
    })
}

/// [`answer_here`], a look-up's helpers from `helpers` (a test's own).
fn answer_here_with(
    menu: &Menu,
    cmd: &mdm_ipc::Command,
    rt: &tokio::runtime::Handle,
    helpers: impl FnOnce() -> Result<Helpers, Missing>,
) -> Option<String> {
    if cmd.aria2.is_some() || cmd.remote {
        return None;
    }
    menu.answer(cmd, rt, helpers)
        .map(|a| mdm_ipc::api::line(&a))
}

/// A cookie store's name, none when blank.
fn store(s: &Option<String>) -> Option<String> {
    s.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// `s` cut to `max` characters.
fn cut(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// The browser's request context a look-up keeps, for yt-dlp and then its download (as the
/// Download video window keeps the click's): the address looked up (as the window looks it up,
/// `pages::video_address`), the page's referrer, cookies and User-Agent, whether from a private
/// window, and the page's title (a video yt-dlp knows only by its address is named by it, #345).
pub fn context_of(ask: &mdm_ipc::VideoLookup, cmd: &mdm_ipc::Command) -> mdm_ipc::Command {
    mdm_ipc::Command {
        video_page: Some(mdm_tools::pages::video_address(&ask.address)),
        video_title: ask
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(|t| cut(t, TITLE_MAX)),
        referer: cmd.referer.clone(),
        // The page it was picked on (#607): the download keeps it, and knows the same video
        // picked again by it (a stream's address is often signed for each load).
        page_url: cmd.page_url.clone(),
        origin: cmd.origin.clone(),
        cookies: cmd.cookies.clone(),
        cookie_jar: cmd.cookie_jar.clone(),
        user_agent: cmd.user_agent.clone(),
        private: cmd.private,
        external_subs: cmd.external_subs.clone(),
        ..Default::default()
    }
}

/// Append browser-discovered external subtitles (`ext:0`, `ext:1`, ...) into `v.subtitles`.
pub(crate) fn merge_external_subs(v: &mut Video, subs: &[mdm_ipc::ExternalSub]) {
    for (i, sub) in subs.iter().enumerate() {
        let code = format!("ext:{i}");
        if v.subtitles.iter().any(|t| t.code == code) {
            continue;
        }
        let lang = sub.lang.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let name_field = sub.name.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let ext = sub
            .ext
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("vtt")
            .to_ascii_uppercase();
        let label = match (name_field, lang) {
            (Some(n), Some(l)) if !n.to_ascii_lowercase().contains(&l.to_ascii_lowercase()) => {
                format!("{n} ({l}, {ext})")
            }
            (Some(n), _) => format!("{n} ({ext})"),
            (None, Some(l)) => format!("{} ({ext})", l.to_ascii_uppercase()),
            (None, None) => crate::i18n::fmt(
                // i18n: fallback label in the video subtitle list when a captured track has no name or language ({n} = 1, 2…, {ext} = VTT, SRT…)
                crate::i18n::t("Subtitle {n} ({ext})"),
                &[("n", &(i + 1).to_string()), ("ext", &ext)],
            ),
        };
        v.subtitles
            .push(mdm_tools::resolve::Track { code, name: label });
    }
}

/// The Download video window's "Subtitles only" choice for video `v` (#2731,
/// [`mdm_tools::resolve::with_lines_alone`]), which the menu offers apart from `choices`
/// when the video has subtitles it lists ([`menu_subtitles`]); None for one without.
fn subs_only_choice(v: &Video, choices: &[Choice]) -> Option<Choice> {
    if mdm_tools::resolve::sub_choices(v, crate::i18n::code()).is_empty() {
        return None;
    }
    mdm_tools::resolve::with_lines_alone(choices.to_vec(), v)
        .pop()
        .filter(|c| mdm_tools::resolve::subtitles_only(&c.selector))
}

/// The Download video window's "Thumbnail only" choice for video `v` (#3524), which the menu
/// offers apart from `choices` when the page names a picture of it; None for one without.
fn thumb_only_choice(v: &Video, choices: &[Choice]) -> Option<Choice> {
    (v.thumbnail && !choices.is_empty()).then(mdm_tools::resolve::thumbnail_choice)
}

/// Map `v`'s manual + automatic subtitle tracks (plus any default selection) for the overlay menu.
fn menu_subtitles(
    v: &Video,
    choices: &[Choice],
    pref: &Subs,
) -> (Vec<VideoSubtitle>, Option<String>) {
    let all_tracks = mdm_tools::resolve::sub_choices(v, crate::i18n::code());
    if all_tracks.is_empty() {
        return (Vec::new(), None);
    }
    let preselected = choices.first().and_then(|c| {
        let s = crate::videodlg::default_subs(v, c, pref);
        s.langs
            .first()
            .filter(|l| l.as_str() != mdm_tools::video::ALL_UPLOADERS)
            .cloned()
    });
    let mut out: Vec<VideoSubtitle> = Vec::new();
    let mut auto_count = 0usize;
    for t in &all_tracks {
        if t.automatic {
            if auto_count >= 12 {
                continue;
            }
            auto_count += 1;
        }
        out.push(VideoSubtitle {
            code: t.code.clone(),
            label: t.name.clone(),
            automatic: t.automatic,
        });
        if out.len() >= 32 {
            break;
        }
    }
    let default_sub = preselected.filter(|code| out.iter().any(|s| s.code == *code));
    (out, default_sub)
}

/// The title video `v`, looked up at `address` with the browser's `context`, is offered and
/// saved under, as the Download video window names it: the page's when yt-dlp knows it only by
/// that address (#345), else yt-dlp's.
fn title_of<'a>(v: &'a Video, address: &str, context: &'a mdm_ipc::Command) -> &'a str {
    crate::videodlg::page_title(context, v, address).unwrap_or(&v.title)
}

/// Choice `c` of video `v` as the browser's quality menu shows it: its label in MDM's language,
/// and what the menu's line says beside it (#755: height, codec, frame rate, range; #801: an
/// about size; #1439: the most compatible one; #1961: its sound's language, the original
/// marked, when the video's comes in several).
fn menu_choice(v: &Video, c: &Choice, silent: bool) -> VideoChoice {
    let language = c.language.as_deref().map(|code| {
        let original = mdm_tools::resolve::sound_languages(v)
            .iter()
            .any(|l| l.original && l.code == code);
        crate::videodlg::sound_language_name(code, original)
    });
    VideoChoice {
        language,
        label: crate::videodlg::choice_label(&c.label),
        ext: c.ext.clone(),
        size: c.size,
        audio: mdm_tools::resolve::is_audio(c),
        height: c.height,
        fps: c.fps,
        kbps: c.kbps,
        original: mdm_tools::resolve::original_sound(&c.selector),
        codec: c.codec.clone(),
        range: c.range.clone(),
        approx: c.approx && c.size.is_some(),
        compatible: mdm_tools::resolve::is_compatible(c),
        silent,
    }
}

/// The choices look-up `s`'s menu is offered for video `v` (`choices`, as the Download video
/// window has them), each with whether it is the picture alone: then, when it asked for them
/// (#1735), the pictures without their sound ([`mdm_tools::resolve::silent_choices`], with
/// ffmpeg when `merge`). A menu picks by place in this list, so the others keep theirs, and an
/// older one, which never asks, sees the list it always had.
fn offered<'a>(
    v: &Video,
    choices: &'a [Choice],
    merge: bool,
    silent: bool,
) -> Vec<(std::borrow::Cow<'a, Choice>, bool)> {
    let mut out: Vec<_> = choices
        .iter()
        .map(|c| (std::borrow::Cow::Borrowed(c), false))
        .collect();
    if silent {
        out.extend(
            mdm_tools::resolve::silent_choices(v, merge)
                .into_iter()
                .map(|c| (std::borrow::Cow::Owned(c), true)),
        );
    }
    out.truncate(CHOICES);
    out
}

/// What the menu says with video `v`'s choices, as the Download video window says it (#852:
/// YouTube looked up without a JavaScript runtime), with its help page in MDM's language.
fn notice(v: &Video) -> Option<VideoNotice> {
    v.needs_js_runtime.then(runtime_notice)
}

/// The menu's note that YouTube needs a JavaScript runtime, with its help page: beside the
/// qualities found without one, or a failed look-up's error when none was left (#3108).
fn runtime_notice() -> VideoNotice {
    VideoNotice {
        text: crate::videodlg::js_runtime_note().to_owned(),
        // i18n: link in the browser's video menu, after the note that YouTube needs a JavaScript runtime: opens the help page that says how to install Node.js or Deno
        link: crate::i18n::t("How to install one").to_owned(),
        url: crate::help::page_url(crate::videodlg::JS_RUNTIME_HELP, crate::i18n::code()),
    }
}

/// The menu's note when a failed look-up ran the system's yt-dlp and the error looks like an
/// outdated yt-dlp (#2973, #2731), with its help page.
fn outdated_system_ytdlp_notice() -> VideoNotice {
    VideoNotice {
        text: crate::videodlg::outdated_system_ytdlp_note().to_owned(),
        // i18n: link in the browser's video menu, after the note that a failed look-up used the system's yt-dlp: opens the help page that explains how MDM updates its own helpers
        link: crate::i18n::t("How to fix it").to_owned(),
        url: crate::help::page_url(crate::videodlg::HELPER_UPDATES_HELP, crate::i18n::code()),
    }
}

/// The answer for look-up `token` as it stands: the choices labelled in MDM's language, an
/// error in its words (as the Download video window says them).
fn answer(token: &str, s: &Search, sub_pref: &Subs) -> VideoLookupAnswer {
    match &*lock(&s.found) {
        Found::Looking => VideoLookupAnswer::pending(token),
        Found::Video(v, choices) if choices.is_empty() => VideoLookupAnswer {
            notice: notice(v),
            ..VideoLookupAnswer::failed(lookup::NO_CHOICES, None)
        },
        Found::Video(v, choices) => {
            let (subtitles, default_sub) = menu_subtitles(v, choices, sub_pref);
            VideoLookupAnswer {
                token: Some(token.to_owned()),
                title: Some(cut(title_of(v, &s.address, &s.context), TITLE_MAX)),
                choices: offered(
                    v,
                    choices,
                    s.merge.get().copied().unwrap_or(false),
                    s.silent,
                )
                .iter()
                .map(|(c, silent)| menu_choice(v, c, *silent))
                .collect(),
                subtitles,
                default_sub,
                subs_only: subs_only_choice(v, choices).is_some(),
                thumb_only: thumb_only_choice(v, choices).is_some(),
                notice: notice(v),
                ..VideoLookupAnswer::of(lookup::READY)
            }
        }
        Found::List => VideoLookupAnswer::of(lookup::LIST),
        Found::NotLooked(missing) => missing.answer(),
        Found::Failed(e) => {
            let message =
                crate::videodlg::request_error(e, &crate::videodlg::from_browser(&s.context));
            let notice = if mdm_tools::proc::runtime_missing_failure(e) {
                Some(runtime_notice())
            } else if s.system_ytdlp.get().copied().unwrap_or(false)
                && mdm_tools::autoupdate::outdated(mdm_tools::autoupdate::Tool::YtDlp, e)
                && !mdm_tools::helpers_frozen()
            {
                Some(outdated_system_ytdlp_notice())
            } else {
                None
            };
            VideoLookupAnswer {
                notice,
                ..VideoLookupAnswer::failed(lookup::ERROR, Some(cut(&message, MESSAGE_MAX)))
            }
        }
    }
}

/// The download choice `p` adds, into `folder` (the Video category's), or `music` (the Music
/// category's, None when the user deleted it) for a sound-only choice, listed under that category
/// as the Download video window does (#611): MDM's own selector for it, the file named as the
/// Download video window names it, the subtitles that window would preselect from `pref`
/// (settings.video_subs, not changed by it), started now unless `start_now` is false (Options:
/// only add to the queue), from the look-up's own yt-dlp answer (its first run), in the file
/// the window last chose (`container`, settings.video_container, #2667: an MKV for a video when
/// the look-up had ffmpeg). None for an address MDM can't take.
pub fn video_add(
    p: Picked,
    folder: &Path,
    music: Option<&Path>,
    start_now: bool,
    pref: &Subs,
    container: mdm_tools::video::Container,
) -> Option<VideoAdd> {
    let page = url::Url::parse(&p.address)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https"))?;
    let container = crate::videodlg::container_for(&p.choice, container, p.merge);
    let name = crate::videodlg::file_name_in(
        title_of(&p.video, &p.address, &p.context),
        &p.choice,
        container,
    );
    let (category, folder) = match music {
        Some(m) if mdm_tools::resolve::is_audio(&p.choice) => (crate::model::Category::Music, m),
        _ => (crate::model::Category::Video, folder),
    };
    let offered = menu_subtitles(&p.video, std::slice::from_ref(&p.choice), pref).0;
    // Subtitles only (#2731) with no language picked in the menu: the one the window would pick.
    let subs_only = mdm_tools::resolve::subtitles_only(&p.choice.selector);
    let subs = match p.sub_lang.as_deref() {
        Some("") | None if subs_only => crate::videodlg::subs_only_default(&p.video, pref),
        Some("") => Subs {
            embed: pref.embed,
            ..Default::default()
        },
        Some(code) => offered
            .iter()
            .find(|s| s.code == code && p.sub_auto.is_none_or(|a| s.automatic == a))
            .or_else(|| offered.iter().find(|s| s.code == code))
            .map(|s| {
                crate::videodlg::subs_for_choice(
                    &p.choice,
                    &Subs {
                        langs: vec![s.code.clone()],
                        automatic: s.automatic,
                        embed: pref.embed,
                    },
                )
            })
            // A language the video doesn't list: Subtitles only still saves one (the window's
            // rule), never a job with none.
            .unwrap_or_else(|| {
                if subs_only {
                    crate::videodlg::subs_only_default(&p.video, pref)
                } else {
                    crate::videodlg::default_subs(&p.video, &p.choice, pref)
                }
            }),
        None => crate::videodlg::default_subs(&p.video, &p.choice, pref),
    };
    Some(VideoAdd {
        page,
        selector: p.choice.selector.clone(),
        dest: folder.join(mdm_engine::naming::sanitize(name.trim())),
        category,
        size: p.choice.size,
        start_now,
        subs,
        context: p.context,
        remember: None,
        preloaded: Some(Preloaded {
            slot: p.info,
            selector: p.choice.selector,
            label: p.choice.label,
            merge: p.merge,
        }),
        // The page's title, shortened to fit (#1102).
        named: false,
        duration: crate::videodlg::whole_seconds(p.video.duration),
        part: None,
        container,
    })
}

/// Writes the look-up's end when its thread ends without one (a panic on it): nothing stays
/// "looking" (a second click would share it) nor pending (its download would wait for it).
struct Ended {
    found: Shared,
    info: InfoSlot,
}

impl Drop for Ended {
    fn drop(&mut self) {
        let mut found = lock(&self.found);
        if matches!(*found, Found::Looking) {
            // yt-dlp's words for an end without an answer.
            *found = Found::Failed(
                mdm_tools::proc::ProcError::Failed {
                    tool: "yt-dlp".into(),
                    message: "it stopped without saying why".into(),
                }
                .to_string(),
            );
        }
        self.info.fail();
    }
}

/// yt-dlp's look-up as `videodlg::look_up_kept` makes it: what it found, and its answer as it
/// gave it.
type Kept = (Result<Looked, String>, Option<mdm_tools::proc::LookedUp>);

/// A look-up's two readings at once, the first answer taking the menu: MDM's own of a stream's
/// playlists (`fast`, on the runtime `rt`, 5 s at most; preferred, and much the quicker), and
/// yt-dlp's (`slow`, on this thread), started at once whatever the other does (a slow playlist
/// server never holds it up) and kept for the download either way (`info`). An answer once
/// written stays (the browser may be showing its choices, and picks by place in them); a
/// failure of yt-dlp's waits for MDM's reading, which may still bring the video.
fn settle(
    found: &Shared,
    info: &InfoSlot,
    merge: bool,
    rt: &tokio::runtime::Handle,
    fast: impl std::future::Future<Output = Option<Video>> + Send + 'static,
    slow: impl FnOnce() -> Kept,
) {
    let mine = found.clone();
    let reading = rt.spawn(async move {
        if let Some(v) = fast.await {
            let mut found = lock(&mine);
            if matches!(*found, Found::Looking) {
                *found = Found::of(Ok(Looked::Video(v)), merge);
            }
        }
    });
    let (res, kept) = slow();
    match (&res, kept) {
        (Ok(Looked::Video(_)), Some(out)) => info.fill(out.json, out.without_cookies),
        _ => info.fail(),
    }
    if res.is_err() {
        let _ = rt.block_on(reading);
    }
    let mut found = lock(found);
    if matches!(*found, Found::Looking) {
        *found = Found::of(res, merge);
    }
}

/// The helpers of a look-up asked before they were known ([`Helpers::Later`]), waited for on its
/// thread, the wait logged.
fn waited(wait: Box<dyn FnOnce() -> Result<Known, Missing> + Send>) -> Result<Known, Missing> {
    let asked = Instant::now();
    let known = wait();
    tracing::info!(
        "video look-up: asked before the helpers were known; waited {} ms for them on its own thread",
        asked.elapsed().as_millis()
    );
    known
}

/// Run `job` with `helpers` on a thread of its own, as the Download video window looks a
/// video up (`rt`: a plain file's size from its server, and an HLS stream's playlists): its
/// helpers waited for there when they aren't known yet ([`Helpers::Later`]), its state written
/// when yt-dlp answers (within its 90 s, twice that without the cookies), or sooner when MDM
/// reads the stream itself ([`settle`]), its place given back as the thread ends. A look-up
/// forgotten meanwhile (10 minutes, or 20 newer ones) ends all the same, with nothing to read it.
pub fn run(job: Job, helpers: Helpers, rt: tokio::runtime::Handle) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("mdm-video-lookup".into())
        .spawn(move || {
            let Job {
                address,
                browser,
                external_subs,
                found,
                info,
                merge: merged,
                system_ytdlp: sys,
                running,
                ..
            } = job;
            let _ended = Ended {
                found: found.clone(),
                info: info.clone(),
            };
            let Known {
                exe,
                merge,
                system_ytdlp,
            } = match helpers {
                Helpers::Known(known) => known,
                Helpers::Later(wait) => match waited(wait) {
                    Ok(known) => known,
                    // No yt-dlp, or not known in time: said so (its place given back as it ends).
                    Err(missing) => {
                        *lock(&found) = Found::NotLooked(missing);
                        return;
                    }
                },
            };
            // Before anything is found: a choice taken from it reads it (`Lookups::pick`).
            let _ = merged.set(merge);
            let _ = sys.set(system_ytdlp);
            // A stream's playlist MDM reads exactly as yt-dlp would (as Options' proxy, or a
            // site rule's for its address, #1960, and the browser's request for it); none for
            // anything else.
            let fast = {
                let (address, browser, ext) =
                    (address.clone(), browser.clone(), external_subs.clone());
                let mut opts = crate::settings::own_net();
                if let Some(proxy) = url::Url::parse(&address)
                    .ok()
                    .as_ref()
                    .and_then(mdm_tools::proc::site_proxy)
                {
                    opts.proxy = proxy;
                }
                async move {
                    let mut v = mdm_tools::manifest::fetch(&address, &browser, &opts).await?;
                    merge_external_subs(&mut v, &ext);
                    Some(v)
                }
            };
            // yt-dlp's look-up all the same (the click asked for the video): kept for the
            // download, and the menu's answer when MDM can't read the stream.
            settle(&found, &info, merge, &rt, fast, || {
                let (mut res, kept) = crate::videodlg::look_up_kept(&exe, &address, &browser, &rt);
                if let Ok(Looked::Video(v)) = &mut res {
                    merge_external_subs(v, &external_subs);
                }
                (res, kept)
            });
            drop(running);
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdm_ipc::{Command, VideoLookup, VideoPick};

    #[test]
    fn browser_menu_notice_is_reserved_for_a_missing_javascript_runtime() {
        let mut video = mdm_tools::resolve::parse(
            br#"{"title":"A film","formats":[
            {"format_id":"video","ext":"mp4","height":720,"vcodec":"avc1","acodec":"none"},
            {"format_id":"audio","ext":"m4a","vcodec":"none","acodec":"mp4a"}] }"#,
        )
        .unwrap();
        assert!(notice(&video).is_none());
        video.needs_js_runtime = true;
        let notice = notice(&video).unwrap();
        assert!(notice.text.contains("JavaScript runtime"));
        assert!(!notice.text.contains("ffmpeg"));
    }

    /// A stream's manifest as yt-dlp sees it (named after its address) with two variants and
    /// German subtitles.
    const STREAM: &str = r#"{"title": "master", "duration": 60, "formats": [
        {"format_id": "hls-2500", "ext": "mp4", "height": 720, "vcodec": "avc1", "acodec": "mp4a", "tbr": 2500},
        {"format_id": "hls-800", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a", "tbr": 800}],
        "subtitles": {"de": [{"name": "German"}]}}"#;
    const SRC: &str = "https://cdn.test/v/hls/master.m3u8";
    const PAGE: &str = "https://videos.test/watch?v=1";

    fn look(address: &str, title: Option<&str>, store: Option<&str>) -> VideoLookup {
        VideoLookup {
            address: address.into(),
            title: title.map(str::to_owned),
            store_id: store.map(str::to_owned),
            silent: false,
        }
    }

    /// The host's command: the browser's context with the look-up.
    fn sent(private: bool, cookies: &str) -> Command {
        Command {
            referer: Some(PAGE.into()),
            page_url: Some(PAGE.into()),
            cookies: Some(cookies.into()),
            user_agent: Some("UA".into()),
            private,
            startup: true,
            ..Default::default()
        }
    }

    fn pick(token: &str, choice: usize, store: Option<&str>) -> VideoPick {
        VideoPick {
            token: token.into(),
            choice,
            store_id: store.map(str::to_owned),
            ..Default::default()
        }
    }

    /// The look-up's thread, as yt-dlp answers it.
    fn answered(job: &Job, json: &str) {
        let v = mdm_tools::resolve::parse_looked(json.as_bytes()).unwrap();
        *lock(&job.found) = Found::of(Ok(v), false);
    }

    /// #1735: the pictures without their sound, only for a menu that asks for them, after every
    /// other choice (whose places stay what an older menu picks by); a pick of one downloads that
    /// picture alone.
    #[test]
    fn the_picture_alone_only_for_a_menu_that_asks() {
        const DASH: &str = r#"{"title": "A talk", "duration": 60, "formats": [
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "filesize": 1000000},
            {"format_id": "136", "ext": "mp4", "height": 720, "vcodec": "avc1", "acodec": "none", "filesize": 20000000},
            {"format_id": "247", "ext": "webm", "height": 720, "vcodec": "vp9", "acodec": "none", "filesize": 15000000}]}"#;
        let mut l = Lookups::default();
        let now = Instant::now();
        let mut ask = look(PAGE, None, None);
        let old = l.begin(&ask, &sent(false, "a=1"), true, now).unwrap();
        ask.silent = true;
        let new = l.begin(&ask, &sent(false, "b=2"), true, now).unwrap();
        for job in [&old, &new] {
            let v = mdm_tools::resolve::parse_looked(DASH.as_bytes()).unwrap();
            *lock(&job.found) = Found::of(Ok(v), true);
        }
        let before = l.poll(&old.token, now).choices;
        assert!(
            before.iter().all(|c| !c.silent),
            "an older menu's list is as it was"
        );
        let after = l.poll(&new.token, now).choices;
        assert_eq!(
            &after[..before.len()],
            &before[..],
            "the others keep their places"
        );
        let silent: Vec<_> = after[before.len()..].iter().collect();
        assert_eq!(silent.len(), 2);
        assert!(
            silent
                .iter()
                .all(|c| c.silent && !c.audio && c.height == Some(720))
        );
        assert_eq!(
            silent
                .iter()
                .map(|c| (c.ext.as_str(), c.size))
                .collect::<Vec<_>>(),
            [("webm", Some(15_000_000)), ("mp4", Some(20_000_000))],
            "each in its own file, sized without the sound"
        );
        // An older menu can't pick past its list; the newer one's pick is the picture alone.
        assert!(
            l.pick(&pick(&old.token, before.len(), None), false, now)
                .is_none()
        );
        let picked = l
            .pick(&pick(&new.token, before.len() + 1, None), false, now)
            .unwrap();
        assert_eq!(
            picked.choice.selector,
            "136/bv[height=720][vcodec^=avc1]/bv[height=720]"
        );
        assert!(!mdm_tools::resolve::is_audio(&picked.choice));
    }

    #[test]
    fn each_look_up_keeps_its_own_context() {
        let mut l = Lookups::default();
        let now = Instant::now();
        let a = l
            .begin(
                &look(
                    SRC,
                    Some(" A talk: in Lisbon "),
                    Some("firefox-container-1"),
                ),
                &sent(false, "a=1"),
                false,
                now,
            )
            .unwrap();
        let b = l
            .begin(&look(PAGE, None, None), &sent(false, "b=2"), false, now)
            .unwrap();
        assert_ne!(a.token, b.token);
        assert_eq!(a.token.len(), 64);
        // yt-dlp asks with each one's own.
        assert_eq!(
            (a.address.as_str(), a.browser.cookies.as_deref()),
            (SRC, Some("a=1"))
        );
        assert_eq!(
            (b.address.as_str(), b.browser.cookies.as_deref()),
            (PAGE, Some("b=2"))
        );
        assert_eq!(a.browser.referer.as_deref(), Some(PAGE));
        assert_eq!(l.poll(&a.token, now), VideoLookupAnswer::pending(&a.token));
        answered(&a, STREAM);
        let ready = l.poll(&a.token, now);
        assert_eq!(ready.state, lookup::READY);
        assert_eq!(ready.token.as_deref(), Some(a.token.as_str()));
        assert_eq!(
            ready.title.as_deref(),
            Some("A talk: in Lisbon"),
            "the page's, not yt-dlp's `master`"
        );
        assert_eq!(ready.choices.len(), 2);
        assert!(
            ready.choices[0].label.contains("720p"),
            "{:?}",
            ready.choices
        );
        assert_eq!(ready.choices[0].ext, "mp4");
        assert_eq!(ready.choices[0].size, Some(60 * 2500 * 125), "estimated");
        assert!(ready.choices.iter().all(|c| !c.audio), "videos");
        assert_eq!(ready.notice, None, "nothing lacked");
        assert_eq!(l.poll(&b.token, now).state, lookup::PENDING, "its own");
        // The choice takes the look-up's context and MDM's selector for that place.
        let p = l
            .pick(&pick(&a.token, 1, Some("firefox-container-1")), false, now)
            .unwrap();
        assert_eq!(p.address, SRC);
        assert_eq!(p.context.cookies.as_deref(), Some("a=1"));
        assert_eq!(p.context.referer.as_deref(), Some(PAGE));
        assert_eq!(
            p.context.page_url.as_deref(),
            Some(PAGE),
            "the page it was picked on: the download keeps it, for the duplicate check (#607)"
        );
        assert_eq!(p.context.user_agent.as_deref(), Some("UA"));
        assert_eq!(p.context.video_title.as_deref(), Some("A talk: in Lisbon"));
        assert!(!p.context.private && !p.context.startup);
        assert_eq!(
            p.choice.selector,
            "hls-800/b[height=360][vcodec^=avc1]/b[height=360]"
        );
        // Once.
        assert!(
            l.pick(&pick(&a.token, 1, Some("firefox-container-1")), false, now)
                .is_none()
        );
        assert_eq!(l.poll(&a.token, now).state, lookup::GONE);
        assert_eq!(l.poll("nonsense", now).state, lookup::GONE);
    }

    /// A private window's look-up is taken from a private window only, and from the same
    /// cookie store; a normal one from a normal window only.
    #[test]
    fn a_private_windows_look_up_is_its_own() {
        let mut l = Lookups::default();
        let now = Instant::now();
        let private = l
            .begin(
                &look(PAGE, None, Some("firefox-private")),
                &sent(true, "p=1"),
                false,
                now,
            )
            .unwrap();
        let normal = l
            .begin(&look(PAGE, None, None), &sent(false, "n=1"), false, now)
            .unwrap();
        answered(&private, STREAM);
        answered(&normal, STREAM);
        let t = private.token.clone();
        assert!(
            l.pick(&pick(&t, 0, Some("firefox-private")), false, now)
                .is_none()
        );
        assert!(l.pick(&pick(&t, 0, None), true, now).is_none());
        assert!(
            l.pick(&pick(&t, 0, Some("firefox-default")), true, now)
                .is_none()
        );
        assert!(l.pick(&pick(&normal.token, 0, None), true, now).is_none());
        assert!(
            l.pick(&pick(&normal.token, 0, Some("firefox-private")), false, now)
                .is_none()
        );
        // The refusals forgot nothing.
        let p = l
            .pick(&pick(&t, 0, Some("firefox-private")), true, now)
            .unwrap();
        assert!(p.context.private);
        assert_eq!(p.context.cookies.as_deref(), Some("p=1"));
        // A blank store is none.
        assert!(
            l.pick(&pick(&normal.token, 0, Some(" ")), false, now)
                .is_some()
        );
    }

    /// A second click on the same video, with the same browser context, gets a token of its own
    /// for the first click's look-up: no second yt-dlp, no place among the two taken, the same
    /// answer when it comes, yt-dlp's kept answer for its download; its own page title (each
    /// click names its file after its page). Shared after a choice was taken from it, too.
    #[test]
    fn a_second_click_shares_the_first_look_up() {
        let mut l = Lookups::default();
        let now = Instant::now();
        let first = l
            .begin(
                &look(SRC, Some("Talk A"), None),
                &sent(false, "a=1"),
                false,
                now,
            )
            .unwrap();
        let other = l
            .begin(&look(PAGE, None, None), &sent(false, "b=2"), false, now)
            .unwrap();
        // Both places taken: still shared.
        let later = now + Duration::from_secs(30);
        let second = l
            .share(
                &look(SRC, Some("Talk B"), None),
                &sent(false, "a=1"),
                false,
                later,
            )
            .expect("shared");
        assert_ne!(second, first.token);
        assert_eq!(l.running.load(Ordering::SeqCst), RUNNING, "no place taken");
        assert_eq!(l.poll(&second, later), VideoLookupAnswer::pending(&second));
        answered(&first, STREAM);
        first.info.fill(STREAM.as_bytes().to_vec(), false);
        let (a, b) = (l.poll(&first.token, later), l.poll(&second, later));
        assert_eq!(
            (a.state.as_str(), b.state.as_str()),
            (lookup::READY, lookup::READY)
        );
        assert_eq!(a.choices, b.choices);
        assert_eq!(
            (a.title.as_deref(), b.title.as_deref()),
            (Some("Talk A"), Some("Talk B")),
            "each its own page's"
        );
        let p = l.pick(&pick(&second, 0, None), false, later).unwrap();
        assert!(!p.info.pending(), "the first click's yt-dlp answer");
        assert_eq!(p.context.video_title.as_deref(), Some("Talk B"));
        // A choice taken leaves it to share.
        assert!(
            l.share(&look(SRC, None, None), &sent(false, "a=1"), false, later)
                .is_some()
        );
        drop(other);
    }

    #[test]
    fn a_video_dialog_reuses_only_a_recent_lookup_with_the_same_context() {
        let mut l = Lookups::default();
        let now = Instant::now();
        let cmd = sent(false, "a=1");
        let job = l.begin(&look(SRC, None, None), &cmd, false, now).unwrap();

        let (shared, info) = l
            .for_dialog(SRC, &cmd, false, now)
            .expect("an in-flight lookup can be reused");
        assert!(Arc::ptr_eq(&shared, &job.found));
        assert!(info.pending());
        assert!(
            l.for_dialog(SRC, &sent(false, "other=1"), false, now)
                .is_none(),
            "a different cookie context must not share"
        );
        let mut other_referer = cmd.clone();
        other_referer.referer = Some("https://videos.test/other".into());
        assert!(l.for_dialog(SRC, &other_referer, false, now).is_none());

        answered(&job, STREAM);
        let (shared, _) = l
            .for_dialog(SRC, &cmd, false, now + Duration::from_secs(30))
            .expect("a completed lookup can be reused");
        assert!(Arc::ptr_eq(&shared, &job.found));
        assert!(l.for_dialog(SRC, &cmd, true, now).is_none());
        assert!(l.for_dialog(SRC, &cmd, false, now + TTL).is_none());
    }

    /// The context a second click must share exactly, one part of it changed.
    fn shares_with(change: impl Fn(&mut VideoLookup, &mut Command, &mut bool)) -> bool {
        let mut l = Lookups::default();
        let now = Instant::now();
        let base = || {
            let mut cmd = sent(false, "a=1");
            cmd.cookie_jar = vec![mdm_ipc::BrowserCookie {
                name: "sid".into(),
                value: "1".into(),
                domain: ".cdn.test".into(),
                ..Default::default()
            }];
            (
                look(SRC, Some("A talk"), Some("firefox-container-1")),
                cmd,
                false,
            )
        };
        let (ask, cmd, merge) = base();
        let job = l.begin(&ask, &cmd, merge, now).unwrap();
        let (mut ask, mut cmd, mut merge) = base();
        change(&mut ask, &mut cmd, &mut merge);
        let shared = l.share(&ask, &cmd, merge, now).is_some();
        drop(job);
        shared
    }

    #[test]
    fn the_same_context_shares() {
        assert!(shares_with(|_, _, _| {}));
        // The page's title isn't part of it.
        assert!(shares_with(
            |a, _, _| a.title = Some("Another tab's title".into())
        ));
    }

    #[test]
    fn another_address_is_its_own_look_up() {
        assert!(!shares_with(|a, _, _| a.address = PAGE.into()));
    }

    #[test]
    fn another_kind_of_window_is_its_own_look_up() {
        assert!(!shares_with(|_, c, _| c.private = true));
    }

    #[test]
    fn another_cookie_store_is_its_own_look_up() {
        assert!(!shares_with(
            |a, _, _| a.store_id = Some("firefox-container-2".into())
        ));
        assert!(!shares_with(|a, _, _| a.store_id = None));
    }

    #[test]
    fn other_cookies_are_their_own_look_up() {
        assert!(!shares_with(|_, c, _| c.cookies = Some("a=2".into())));
        assert!(!shares_with(|_, c, _| c.cookies = None));
    }

    #[test]
    fn another_cookie_jar_is_its_own_look_up() {
        assert!(!shares_with(|_, c, _| c.cookie_jar[0].value = "2".into()));
        assert!(!shares_with(|_, c, _| c.cookie_jar.clear()));
    }

    #[test]
    fn another_referrer_is_its_own_look_up() {
        assert!(!shares_with(
            |_, c, _| c.referer = Some("https://videos.test/other".into())
        ));
    }

    #[test]
    fn another_user_agent_is_its_own_look_up() {
        assert!(!shares_with(|_, c, _| c.user_agent = Some("UA/2".into())));
    }

    #[test]
    fn other_choices_are_their_own_look_up() {
        assert!(!shares_with(|_, _, m| *m = true));
    }

    /// Never shared: a failure or a list (the click looks it up again), a look-up running longer
    /// than it may, a video found more than ten minutes after its look-up began (however late a
    /// click shared it before).
    #[test]
    fn what_a_click_never_shares() {
        let now = Instant::now();
        let ask = look(SRC, None, None);
        let cmd = sent(false, "a=1");
        let mut l = Lookups::default();
        let job = l.begin(&ask, &cmd, false, now).unwrap();
        *lock(&job.found) = Found::Failed("yt-dlp failed".into());
        assert!(l.share(&ask, &cmd, false, now).is_none());
        *lock(&job.found) = Found::List;
        assert!(l.share(&ask, &cmd, false, now).is_none());
        *lock(&job.found) = Found::Looking;
        assert!(
            l.share(
                &ask,
                &cmd,
                false,
                now + LOOKUP_WAIT - Duration::from_secs(1)
            )
            .is_some()
        );
        assert!(l.share(&ask, &cmd, false, now + LOOKUP_WAIT).is_none());
        answered(&job, STREAM);
        let late = now + TTL - Duration::from_secs(1);
        let token = l.share(&ask, &cmd, false, late).unwrap();
        assert!(
            l.share(&ask, &cmd, false, now + TTL).is_none(),
            "never extended"
        );
        // The token given late lives its own ten minutes.
        assert_eq!(l.poll(&token, now + TTL).state, lookup::READY);
        // A new look-up of the same thing takes the old one's place.
        let mut l = Lookups::default();
        let a = l.begin(&ask, &cmd, false, now).unwrap();
        let b = l.begin(&ask, &cmd, false, now).unwrap();
        answered(&a, STREAM);
        let t = l.share(&ask, &cmd, false, now).unwrap();
        answered(&b, &STREAM.replace("hls-2500", "other"));
        assert!(Arc::ptr_eq(&l.searches[&t].found, &b.found));
        // At most KEPT of them.
        let mut l = Lookups::default();
        for i in 0..KEPT + 5 {
            let job = l
                .begin(&look(&format!("{SRC}?{i}"), None, None), &cmd, false, now)
                .unwrap();
            drop(job);
        }
        assert_eq!(l.recent.len(), KEPT);
    }

    /// A look-up's thread that ends without an answer (a panic) leaves it failed, never
    /// "looking" (a second click would share it) nor its yt-dlp answer pending (its download
    /// would wait for it).
    #[test]
    fn a_look_up_ended_without_an_answer_is_failed() {
        let found = Shared::default();
        let info = InfoSlot::new(Instant::now());
        let (f, i) = (found.clone(), info.clone());
        let ended = std::thread::spawn(move || {
            let _ended = Ended { found: f, info: i };
            panic!("on the look-up's thread");
        })
        .join();
        assert!(ended.is_err());
        assert!(
            matches!(&*lock(&found), Found::Failed(e) if e.contains("stopped without saying why"))
        );
        assert!(!info.pending());
        // The menu's answer stays when only yt-dlp's for the download is missing.
        let found: Shared = Arc::new(Mutex::new(Found::List));
        let info = InfoSlot::new(Instant::now());
        drop(Ended {
            found: found.clone(),
            info: info.clone(),
        });
        assert!(matches!(&*lock(&found), Found::List));
        assert!(!info.pending());
    }

    /// MDM's reading of a stream and yt-dlp's run at once: yt-dlp starts at once however slow
    /// the stream's server, the first answer takes the menu and stays, MDM's reading wins
    /// against a yt-dlp that failed; yt-dlp's answer is kept for the download either way.
    #[test]
    fn the_two_readings_run_at_once() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let video = |title: &str| {
            mdm_tools::resolve::parse(
                STREAM
                    .replace("\"master\"", &format!("{title:?}"))
                    .as_bytes(),
            )
            .unwrap()
        };
        let ytdlp = |title: &str| -> Kept {
            (
                Ok(Looked::Video(video(title))),
                Some(mdm_tools::proc::LookedUp {
                    json: STREAM.as_bytes().to_vec(),
                    without_cookies: false,
                    impersonated: false,
                    warnings: Vec::new(),
                }),
            )
        };
        let failed = || -> Kept { (Err("yt-dlp failed: no".into()), None) };
        let title = |found: &Shared| match &*lock(found) {
            Found::Video(v, _) => v.title.clone(),
            Found::Failed(e) => format!("failed: {e}"),
            _ => "other".into(),
        };
        // Every order below is made by the test, never by a sleep: a busy computer can keep
        // either thread waiting longer than any sleep (seen beside 512 busy threads). `STUCK`
        // only turns a hang into a failure; it is never the time a check is about.
        const STUCK: Duration = Duration::from_secs(60);
        let until = |what: &str, done: &dyn Fn() -> bool| {
            let since = Instant::now();
            while !done() {
                assert!(since.elapsed() < STUCK, "still waiting for {what}");
                std::thread::yield_now();
            }
        };
        // MDM's reading, its answer at once (none for "").
        let reading = |title: &'static str| {
            let v = (!title.is_empty()).then(|| video(title));
            async move { v }
        };
        // MDM's reading held until the test lets it go (`go`), its end told (`ended`).
        let held = |title: &'static str| {
            let v = (!title.is_empty()).then(|| video(title));
            let (go, gate) = tokio::sync::oneshot::channel::<()>();
            let ended = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let told = ended.clone();
            let fast = async move {
                let _ = tokio::time::timeout(STUCK, gate).await;
                told.store(true, Ordering::SeqCst);
                v
            };
            (go, ended, fast)
        };
        let fresh = || (Shared::default(), InfoSlot::new(Instant::now()));

        // MDM's reading first: the menu's; yt-dlp's kept for the download.
        let (found, info) = fresh();
        settle(&found, &info, false, rt.handle(), reading("mine"), || {
            // yt-dlp answers once MDM's reading has written its answer.
            until("MDM's reading", &|| {
                !matches!(*lock(&found), Found::Looking)
            });
            ytdlp("yt-dlp's")
        });
        assert_eq!(title(&found), "mine");
        assert!(!info.pending());

        // yt-dlp first: its answer, which MDM's later reading doesn't replace.
        let (found, info) = fresh();
        let (go, ended, mine) = held("mine");
        settle(&found, &info, false, rt.handle(), mine, || {
            ytdlp("yt-dlp's")
        });
        assert_eq!(title(&found), "yt-dlp's");
        go.send(()).unwrap();
        until("MDM's reading to end", &|| {
            ended.load(Ordering::SeqCst) && rt.metrics().num_alive_tasks() == 0
        });
        assert_eq!(title(&found), "yt-dlp's", "stays");
        drop(info);

        // yt-dlp failed first: MDM's reading still brings the video.
        let (found, info) = fresh();
        let (go, _, mine) = held("mine");
        settle(&found, &info, false, rt.handle(), mine, || {
            let answer = failed();
            go.send(()).unwrap();
            answer
        });
        assert_eq!(title(&found), "mine");
        assert!(!info.pending(), "nothing kept: the download looks it up");

        // Both fail: yt-dlp's error.
        let (found, info) = fresh();
        let (go, _, none) = held("");
        settle(&found, &info, false, rt.handle(), none, || {
            let answer = failed();
            go.send(()).unwrap();
            answer
        });
        assert_eq!(title(&found), "failed: yt-dlp failed: no");
        drop(info);

        // A slow playlist server never holds yt-dlp up: yt-dlp runs and its answer is written
        // while MDM's reading is still waiting on the server.
        let (found, info) = fresh();
        let (go, ended, slow_server) = held("");
        let mut waited = None;
        settle(&found, &info, false, rt.handle(), slow_server, || {
            waited = Some(ended.load(Ordering::SeqCst));
            ytdlp("yt-dlp's")
        });
        assert_eq!(waited, Some(false), "yt-dlp waited for MDM's reading");
        assert!(
            !ended.load(Ordering::SeqCst),
            "settled only once MDM's reading ended"
        );
        assert_eq!(title(&found), "yt-dlp's");
        drop(go);
        drop(info);
    }

    /// The menu looks up what the Download video window would: Dailymotion's embedded player is
    /// the video's own page (#359), downloaded from there too.
    #[test]
    fn the_menu_looks_up_what_the_window_would() {
        let mut l = Lookups::default();
        let now = Instant::now();
        let player = "https://geo.dailymotion.com/player/x19jsm.html?video=k4lGbCpdJJFSQgMvE8W";
        let own = "https://www.dailymotion.com/video/k4lGbCpdJJFSQgMvE8W";
        let job = l
            .begin(&look(player, None, None), &sent(false, ""), false, now)
            .unwrap();
        assert_eq!(job.address, own);
        answered(&job, STREAM);
        let p = l.pick(&pick(&job.token, 0, None), false, now).unwrap();
        assert_eq!(
            (p.address.as_str(), p.context.video_page.as_deref()),
            (own, Some(own))
        );
    }

    /// Two yt-dlp look-ups at a time: the third is `busy` until one of them ends, its place given
    /// back whatever happens to its token.
    #[test]
    fn two_look_ups_at_a_time() {
        let mut l = Lookups::default();
        let now = Instant::now();
        let a = l
            .begin(&look(PAGE, None, None), &sent(false, ""), false, now)
            .unwrap();
        let b = l
            .begin(&look(PAGE, None, None), &sent(false, ""), false, now)
            .unwrap();
        assert!(
            l.begin(&look(PAGE, None, None), &sent(false, ""), false, now)
                .is_none(),
            "busy"
        );
        // One ends on its own thread.
        let Job { running, .. } = a;
        std::thread::spawn(move || drop(running)).join().unwrap();
        let c = l
            .begin(&look(PAGE, None, None), &sent(false, ""), false, now)
            .unwrap();
        assert!(
            l.begin(&look(PAGE, None, None), &sent(false, ""), false, now)
                .is_none()
        );
        // Forgotten tokens' threads still give their places back.
        let later = now + TTL;
        assert_eq!(l.poll(&b.token, later).state, lookup::GONE);
        drop(b);
        drop(c);
        assert!(
            l.begin(&look(PAGE, None, None), &sent(false, ""), false, later)
                .is_some()
        );
        assert_eq!(l.running.load(Ordering::SeqCst), 0, "dropped at once here");
    }

    /// Ten minutes, or twenty newer look-ups, and a token is gone.
    #[test]
    fn tokens_are_forgotten() {
        let mut l = Lookups::default();
        let now = Instant::now();
        let first = l
            .begin(&look(PAGE, None, None), &sent(false, ""), false, now)
            .unwrap()
            .token;
        assert_eq!(
            l.poll(&first, now + TTL - Duration::from_secs(1)).state,
            lookup::PENDING
        );
        assert_eq!(l.poll(&first, now + TTL).state, lookup::GONE);
        let tokens: Vec<String> = (0..=KEPT as u64)
            .map(|i| {
                l.begin(
                    &look(PAGE, None, None),
                    &sent(false, ""),
                    false,
                    now + Duration::from_millis(i),
                )
                .unwrap()
                .token
            })
            .collect();
        let at = now + Duration::from_secs(1);
        assert_eq!(l.poll(&tokens[0], at).state, lookup::GONE, "the oldest");
        assert_eq!(l.poll(&tokens[KEPT], at).state, lookup::PENDING);
        assert_eq!(l.poll(&tokens[1], at).state, lookup::PENDING);
        assert_eq!(l.searches.len(), KEPT);
    }

    /// The browser never names a selector: only a place among the choices offered, while they
    /// are the ones offered.
    #[test]
    fn a_choice_must_be_one_offered() {
        let mut l = Lookups::default();
        let now = Instant::now();
        let job = l
            .begin(&look(SRC, None, None), &sent(false, ""), false, now)
            .unwrap();
        let t = job.token.clone();
        assert!(
            l.pick(&pick(&t, 0, None), false, now).is_none(),
            "still looking"
        );
        answered(&job, STREAM);
        assert!(
            l.pick(&pick(&t, 2, None), false, now).is_none(),
            "out of range"
        );
        assert!(l.pick(&pick(&t, usize::MAX, None), false, now).is_none());
        assert!(l.pick(&pick("other", 0, None), false, now).is_none());
        assert!(
            l.pick(&pick(&t, 0, None), false, now + TTL).is_none(),
            "forgotten"
        );
        let job = l
            .begin(&look(SRC, None, None), &sent(false, ""), false, now)
            .unwrap();
        *lock(&job.found) = Found::List;
        assert!(l.pick(&pick(&job.token, 0, None), false, now).is_none());
        *lock(&job.found) = Found::Failed("yt-dlp failed".into());
        assert!(l.pick(&pick(&job.token, 0, None), false, now).is_none());
    }

    /// What isn't a video to choose from is said: a list, nothing to download, yt-dlp's error
    /// (in MDM's words when it has some).
    #[test]
    fn lists_and_failures_are_said() {
        let mut l = Lookups::default();
        let now = Instant::now();
        let job = l
            .begin(&look(PAGE, None, None), &sent(false, ""), false, now)
            .unwrap();
        answered(
            &job,
            r#"{"_type": "playlist", "title": "Talks", "playlist_count": 12}"#,
        );
        assert_eq!(l.poll(&job.token, now), VideoLookupAnswer::of(lookup::LIST));
        answered(
            &job,
            r#"{"title": "Slides", "formats": [{"format_id": "0", "ext": "jpg", "vcodec": "none", "acodec": "none"}]}"#,
        );
        assert_eq!(
            l.poll(&job.token, now),
            VideoLookupAnswer::failed(lookup::NO_CHOICES, None)
        );
        *lock(&job.found) = Found::Failed("yt-dlp failed: Video unavailable".into());
        let failed = l.poll(&job.token, now);
        assert_eq!(
            (failed.state.as_str(), failed.reason.as_deref()),
            (lookup::FAILED, Some(lookup::ERROR))
        );
        assert_eq!(
            failed.message.as_deref(),
            Some("yt-dlp failed: Video unavailable")
        );
        *lock(&job.found) = Found::Failed("x".repeat(10_000));
        assert_eq!(
            l.poll(&job.token, now).message.unwrap().chars().count(),
            MESSAGE_MAX
        );
        assert!(matches!(Found::of(Err("e".into()), true), Found::Failed(_)));
    }

    /// The choice is added with MDM's selector for it, named after the page that played it,
    /// with the subtitles the window would preselect; started, or queued when Options say so.
    #[test]
    fn the_choice_is_added_as_the_window_would() {
        let mut l = Lookups::default();
        let now = Instant::now();
        let folder = PathBuf::from("downloads").join("Video");
        let de = Subs {
            langs: vec!["de".into()],
            automatic: false,
            embed: false,
        };
        let job = l
            .begin(
                &look(SRC, Some("A talk: in Lisbon"), None),
                &sent(false, "a=1"),
                false,
                now,
            )
            .unwrap();
        answered(&job, STREAM);
        let p = l.pick(&pick(&job.token, 0, None), false, now).unwrap();
        drop(job);
        let add = video_add(p, &folder, None, true, &de, Default::default()).unwrap();
        assert_eq!(add.page.as_str(), SRC);
        assert_eq!(
            add.selector, "hls-2500/b[height=720][vcodec^=avc1]/b[height=720]",
            "MDM's own, never the browser's"
        );
        assert_eq!(add.dest, folder.join("A talk_ in Lisbon.mp4"));
        assert_eq!(add.size, Some(60 * 2500 * 125));
        assert!(add.start_now);
        assert_eq!(add.context.cookies.as_deref(), Some("a=1"));
        assert_eq!(
            add.subs.langs,
            ["de"],
            "the last video's choice, on this page too"
        );
        assert!(add.remember.is_none(), "the remembered choice stays");
        // The look-up's yt-dlp answer goes with it, for the very choice made.
        let pre = add.preloaded.as_ref().unwrap();
        assert_eq!(
            (pre.selector.as_str(), pre.label.as_str(), pre.merge),
            (
                "hls-2500/b[height=720][vcodec^=avc1]/b[height=720]",
                "720p MP4 · H.264",
                false
            )
        );
        // No page title (a page yt-dlp names itself), Options' "only add to the queue", a
        // language this page doesn't have.
        let job = l
            .begin(&look(SRC, None, None), &sent(false, ""), false, now)
            .unwrap();
        answered(&job, STREAM);
        let p = l.pick(&pick(&job.token, 1, None), false, now).unwrap();
        drop(job);
        let ja = Subs {
            langs: vec!["ja".into()],
            ..Default::default()
        };
        let add = video_add(p, &folder, None, false, &ja, Default::default()).unwrap();
        assert_eq!(add.dest, folder.join("master.mp4"));
        assert_eq!(
            add.selector,
            "hls-800/b[height=360][vcodec^=avc1]/b[height=360]"
        );
        assert!(!add.start_now);
        assert!(add.subs.langs.is_empty());
        // A video yt-dlp titled itself keeps its title, whatever the page's (#345).
        let job = l
            .begin(
                &look(PAGE, Some("The page's title"), None),
                &sent(false, ""),
                false,
                now,
            )
            .unwrap();
        answered(&job, &STREAM.replace("\"master\"", "\"Its own title\""));
        assert_eq!(
            l.poll(&job.token, now).title.as_deref(),
            Some("Its own title")
        );
        let p = l.pick(&pick(&job.token, 0, None), false, now).unwrap();
        drop(job);
        let add = video_add(p, &folder, None, true, &Subs::default(), Default::default()).unwrap();
        assert_eq!(add.dest, folder.join("Its own title.mp4"));
        // Never an address that isn't on the web.
        let job = l
            .begin(
                &look("file:///C:/v.mp4", None, None),
                &sent(false, ""),
                false,
                now,
            )
            .unwrap();
        answered(&job, STREAM);
        let p = l.pick(&pick(&job.token, 0, None), false, now).unwrap();
        assert!(video_add(p, &folder, None, true, &Subs::default(), Default::default()).is_none());
    }

    /// What the browser's menu is told of each choice (#755, #801): the height, frame rate,
    /// codec and range of a video's, the sound's bitrate, whether its size is about, which one is
    /// the most compatible (#1439).
    #[test]
    fn the_buttons_details_of_each_choice() {
        const V: &str = r#"{"title": "A talk", "duration": 60, "formats": [
            {"format_id": "140", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "tbr": 129.5, "filesize": 900},
            {"format_id": "701", "ext": "mp4", "height": 1080, "fps": 60, "vcodec": "av01.0.09M.10", "acodec": "none", "dynamic_range": "HDR10", "filesize": 9000},
            {"format_id": "299", "ext": "mp4", "height": 1080, "fps": 60, "vcodec": "avc1", "acodec": "none", "dynamic_range": "SDR", "filesize": 8000},
            {"format_id": "136", "ext": "mp4", "height": 720, "fps": 30, "vcodec": "avc1", "acodec": "none", "filesize_approx": 7000}]}"#;
        let v = mdm_tools::resolve::parse(V.as_bytes()).unwrap();
        let a: Vec<VideoChoice> = mdm_tools::resolve::choices(&v, true)
            .iter()
            .map(|c| menu_choice(&v, c, false))
            .collect();
        let of = |i: usize| {
            let c = &a[i];
            (
                c.height,
                c.fps,
                c.codec.as_deref(),
                c.range.as_deref(),
                c.size,
                c.approx,
            )
        };
        assert_eq!(
            of(0),
            (
                Some(1080),
                Some(60),
                Some("AV1"),
                Some("HDR"),
                Some(9900),
                false
            )
        );
        // #1439: the most compatible, H.264 with AAC, right after the best, said to be.
        assert_eq!(
            of(1),
            (Some(1080), Some(60), Some("H.264"), None, Some(8900), false)
        );
        assert!(a[1].compatible);
        assert_eq!(a.iter().filter(|c| c.compatible).count(), 1);
        assert_eq!(
            of(2),
            (
                Some(1080),
                Some(60),
                Some("H.264"),
                Some("SDR"),
                Some(8900),
                false
            )
        );
        assert_eq!(
            of(3),
            (Some(720), Some(30), Some("H.264"), None, Some(7900), true),
            "a size the site only guessed"
        );
        let sound = &a[4];
        assert!(sound.original && sound.audio);
        assert_eq!(
            (sound.kbps, sound.size, sound.approx),
            (Some(130), Some(900), false)
        );
        let mp3 = a.iter().find(|c| c.label.contains("320")).unwrap();
        assert_eq!(
            (mp3.kbps, mp3.approx, mp3.original),
            (Some(320), true, false)
        );
        let vbr = a.iter().find(|c| c.label.contains("VBR")).unwrap();
        assert_eq!(vbr.kbps, None, "VBR says no rate");
    }

    /// #852: YouTube looked up without a JavaScript runtime: the menu says so with its
    /// qualities, as the Download video window does, with the help page's section; a look-up
    /// that left nothing to offer says it too.
    #[test]
    fn a_look_up_without_a_javascript_runtime_says_so_in_the_menu() {
        let mut l = Lookups::default();
        let now = Instant::now();
        let a = l
            .begin(&look(PAGE, None, None), &sent(false, "a=1"), false, now)
            .unwrap();
        let mut v = match mdm_tools::resolve::parse_looked(STREAM.as_bytes()).unwrap() {
            Looked::Video(v) => v,
            Looked::List(_) => unreachable!(),
        };
        v.needs_js_runtime = true;
        *lock(&a.found) = Found::of(Ok(Looked::Video(v.clone())), false);
        let ready = l.poll(&a.token, now);
        assert_eq!(ready.state, lookup::READY);
        let notice = ready.notice.expect("the notice");
        assert_eq!(notice.text, crate::videodlg::js_runtime_note());
        assert!(
            notice.text.contains("JavaScript runtime"),
            "{}",
            notice.text
        );
        assert!(!notice.link.is_empty());
        assert!(
            notice.url.starts_with("https://misterdownloadmanager.com/")
                && notice.url.ends_with("/help/video.html#javascript-runtime"),
            "{}",
            notice.url
        );
        // Nothing to offer at all: said with the reason.
        v.formats.clear();
        *lock(&a.found) = Found::of(Ok(Looked::Video(v)), false);
        let none = l.poll(&a.token, now);
        assert_eq!(
            (none.state.as_str(), none.reason.as_deref()),
            (lookup::FAILED, Some(lookup::NO_CHOICES))
        );
        assert!(none.notice.is_some());
        // #3108: the look-up failed, yt-dlp having found no format for want of a runtime: the
        // error with the same note; another failure without it.
        *lock(&a.found) = Found::Failed(
            "yt-dlp failed: [youtube] x: Requested format is not available (no supported JavaScript runtime)".into(),
        );
        let failed = l.poll(&a.token, now);
        assert_eq!(failed.state, lookup::FAILED);
        assert_eq!(
            failed.notice.map(|n| n.text).as_deref(),
            Some(crate::videodlg::js_runtime_note())
        );
        let mut other = Lookups::default();
        let b = other
            .begin(&look(PAGE, None, None), &sent(false, "a=1"), false, now)
            .unwrap();
        *lock(&b.found) =
            Found::Failed("yt-dlp failed: [youtube] x: Requested format is not available".into());
        let plain = other.poll(&b.token, now);
        assert_eq!(plain.state, lookup::FAILED);
        assert!(plain.notice.is_none());
    }

    /// #2973, #2731: a look-up that failed with words meaning yt-dlp is out of date while MDM
    /// ran the system's copy tells the browser's video menu so, with its help link; MDM's own
    /// copy, a missing runtime (which keeps its own note) or a private video doesn't.
    #[test]
    fn a_failed_look_up_on_an_outdated_system_ytdlp_says_so_in_the_menu() {
        let now = Instant::now();
        let mut sys = Lookups::default();
        let a = sys
            .open(
                &look(PAGE, None, None),
                &sent(false, "a=1"),
                Some(false),
                Some(true),
                now,
            )
            .unwrap();
        *lock(&a.found) =
            Found::Failed("yt-dlp failed: [youtube] x: The page needs to be reloaded.".into());
        let failed = sys.poll(&a.token, now);
        assert_eq!(failed.state, lookup::FAILED);
        let notice = failed.notice.expect("the system yt-dlp notice");
        assert_eq!(notice.text, crate::videodlg::outdated_system_ytdlp_note());
        assert!(!notice.link.is_empty());
        assert!(
            notice.url.starts_with("https://misterdownloadmanager.com/")
                && notice.url.ends_with("/help/video.html#helper-updates"),
            "{}",
            notice.url
        );
        // Runtime-missing failure keeps the runtime note even on a system yt-dlp.
        *lock(&a.found) = Found::Failed(
            "yt-dlp failed: [youtube] x: Requested format is not available (no supported JavaScript runtime)".into(),
        );
        assert_eq!(
            sys.poll(&a.token, now).notice.map(|n| n.text).as_deref(),
            Some(crate::videodlg::js_runtime_note())
        );
        // A refusal a newer yt-dlp can't help (private video): no notice.
        *lock(&a.found) = Found::Failed("yt-dlp failed: [youtube] x: Private video.".into());
        assert!(sys.poll(&a.token, now).notice.is_none());
        // MDM's own yt-dlp (system_ytdlp = false): no system-copy notice.
        let mut own = Lookups::default();
        let b = own
            .begin(&look(PAGE, None, None), &sent(false, "a=1"), false, now)
            .unwrap();
        *lock(&b.found) =
            Found::Failed("yt-dlp failed: [youtube] x: The page needs to be reloaded.".into());
        assert!(own.poll(&b.token, now).notice.is_none());
    }

    /// A shared status of a test's own whose reads wait while `gate` is held, then find
    /// `found` (no file call).
    fn gated(
        gate: &'static Mutex<()>,
        found: crate::helperstatus::Found,
    ) -> &'static crate::helperstatus::Shared {
        Box::leak(Box::new(crate::helperstatus::Shared::new(
            || Some(PathBuf::from("tools")),
            move |_| {
                drop(gate.lock().unwrap_or_else(PoisonError::into_inner));
                found.clone()
            },
            || 1,
        )))
    }

    /// Polls look-up `token` until it isn't pending, up to 10 s.
    fn settled(l: &mut Lookups, token: &str) -> VideoLookupAnswer {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let a = l.poll(token, Instant::now());
            if a.state != lookup::PENDING {
                return a;
            }
            assert!(Instant::now() < until, "still pending after 10 s");
            std::thread::sleep(Duration::from_millis(10)); // sleep-ok: polls a look-up's thread, with a deadline
        }
    }

    /// A look-up that comes before the first read of the helpers (the browser started MDM for
    /// it) is answered at once, `pending`, never waiting on the window's thread (the read is held
    /// back meanwhile: a wait for it here would never end); its own thread waits for them, then
    /// goes on as they are: no yt-dlp; yt-dlp there, with ffmpeg's merged qualities; none known
    /// in time.
    #[test]
    fn a_look_up_before_the_helpers_are_known_waits_on_its_own_thread() {
        use crate::helperstatus::Found as HelperFound;
        // Kept for the look-up threads that outlive the test (yt-dlp's, below).
        let rt: &'static tokio::runtime::Runtime =
            // test-app-ok: look-up threads outlive the test; one thread each, two tests
            Box::leak(Box::new(
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(1)
                    .enable_all()
                    .build()
                    .unwrap(),
            ));
        let ask = look("file:///C:/nothing-here.mp4", None, None);
        let cmd = sent(false, "");

        // No yt-dlp, said once the first read is in.
        static NONE: Mutex<()> = Mutex::new(());
        let gate = NONE.lock().unwrap();
        let shared = gated(&NONE, HelperFound::default());
        let mut l = Lookups::default();
        let helpers = helpers_for(shared.latest(), shared, HELPERS_WAIT).unwrap();
        let first = l.start(&ask, &cmd, helpers, rt.handle().clone(), Instant::now());
        assert_eq!(
            first.state,
            lookup::PENDING,
            "answered with the read held back"
        );
        let token = first.token.clone().unwrap();
        assert_eq!(l.poll(&token, Instant::now()).state, lookup::PENDING);
        assert!(
            l.share(&ask, &cmd, false, Instant::now()).is_none(),
            "not shared before its choices are known"
        );
        drop(gate);
        assert_eq!(
            settled(&mut l, &token),
            VideoLookupAnswer::failed(lookup::NO_YTDLP, None)
        );
        // Known now: answered at once.
        assert_eq!(
            helpers_for(shared.latest(), shared, HELPERS_WAIT).err(),
            Some(Missing::Ytdlp)
        );

        // yt-dlp there, ffmpeg too: the look-up goes on with them (merged qualities offered),
        // written before anything is found. (The program isn't there: its thread ends with
        // yt-dlp's error, later.)
        static BOTH: Mutex<()> = Mutex::new(());
        let gate = BOTH.lock().unwrap();
        let tool = |name: &str| mdm_tools::Installed {
            version: "1.0".into(),
            exe: PathBuf::from("C:/no/such/folder").join(name),
        };
        let shared = gated(
            &BOTH,
            HelperFound {
                ytdlp: Some(tool("yt-dlp-missing.exe")),
                ffmpeg: Some(tool("ffmpeg-missing.exe")),
                ..Default::default()
            },
        );
        let mut l = Lookups::default();
        let helpers = helpers_for(shared.latest(), shared, HELPERS_WAIT).unwrap();
        let token = l
            .start(&ask, &cmd, helpers, rt.handle().clone(), Instant::now())
            .token
            .unwrap();
        let merge = l.searches[&token].merge.clone();
        assert!(merge.get().is_none(), "not known yet");
        drop(gate);
        let until = Instant::now() + Duration::from_secs(10);
        while merge.get().is_none() {
            assert!(
                Instant::now() < until,
                "the helpers never reached the look-up"
            );
            std::thread::sleep(Duration::from_millis(10)); // sleep-ok: polls a look-up's thread, with a deadline
        }
        assert_eq!(merge.get(), Some(&true), "ffmpeg's there");
        assert!(
            !matches!(&*lock(&l.searches[&token].found), Found::NotLooked(_)),
            "looked up"
        );

        // None in time: said so, with what to do.
        static NEVER: Mutex<()> = Mutex::new(());
        let _held = NEVER.lock().unwrap();
        let shared = gated(&NEVER, HelperFound::default());
        let mut l = Lookups::default();
        let helpers = helpers_for(shared.latest(), shared, Duration::from_millis(100)).unwrap();
        let token = l
            .start(&ask, &cmd, helpers, rt.handle().clone(), Instant::now())
            .token
            .unwrap();
        let late = settled(&mut l, &token);
        assert_eq!(late, Missing::Late.answer());
        assert_eq!(
            (late.reason.as_deref(), late.message),
            (Some(lookup::ERROR), Some(no_helpers_yet()))
        );
    }

    /// The command channel answers the menu's look-ups and the questions about them itself, as
    /// they arrive, with no window (one sent before the window's first frame waited for it, and
    /// the browser was told `busy`): a look-up is `pending` with its token at once; while MDM is
    /// still reading its list (Options' subtitles and language unknown) a found video is
    /// `pending` too, and `ready` once they are in. A choice, the aria2 RPC's questions and a
    /// paired device's are the window's.
    #[test]
    fn the_command_channel_answers_the_menu_with_no_window() {
        let rt: &'static tokio::runtime::Runtime =
            // test-app-ok: look-up threads outlive the test; one thread each, two tests
            Box::leak(Box::new(
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(1)
                    .enable_all()
                    .build()
                    .unwrap(),
            ));
        let menu = Menu::starting();
        let lookup_cmd = |address: &str| Command {
            video_lookup: Some(look(address, Some("A talk"), None)),
            ..sent(false, "a=1")
        };
        // yt-dlp's program isn't there: its thread ends with yt-dlp's error, later.
        let known = || {
            Ok(Helpers::Known(Known {
                exe: PathBuf::from("C:/no/such/folder/yt-dlp-missing.exe"),
                merge: false,
                system_ytdlp: false,
            }))
        };
        // On this computer, at a port nothing listens on: nothing is asked of any site.
        let here = "http://127.0.0.1:9/hls/master.m3u8";
        let first = answer_here_with(&menu, &lookup_cmd(here), rt.handle(), known).unwrap();
        let first: VideoLookupAnswer = serde_json::from_str(&first).unwrap();
        assert_eq!(first.state, lookup::PENDING);
        assert!(first.token.is_some());

        // A video found while the list is still read: `pending`, then `ready` once it is in.
        let job = menu
            .lock()
            .begin(
                &look(PAGE, None, None),
                &sent(false, "b=2"),
                false,
                Instant::now(),
            )
            .unwrap();
        answered(&job, STREAM);
        let poll = Command {
            video_poll: Some(job.token.clone()),
            ..Default::default()
        };
        let asked = |cmd: &Command| -> VideoLookupAnswer {
            serde_json::from_str(&answer_here_with(&menu, cmd, rt.handle(), known).unwrap())
                .unwrap()
        };
        assert_eq!(asked(&poll), VideoLookupAnswer::pending(&job.token));
        menu.lock().set_sub_pref(&Subs::default());
        assert_eq!(asked(&poll).state, lookup::READY);

        // Not on the web: the window's Download video (as the window answers it).
        assert_eq!(
            asked(&lookup_cmd("file:///C:/talk.mp4")),
            VideoLookupAnswer::of(lookup::USE_WINDOW)
        );
        // The window's, in its turn.
        let choice = Command {
            video_pick: Some(pick(&job.token, 0, None)),
            ..Default::default()
        };
        assert_eq!(answer_here_with(&menu, &choice, rt.handle(), known), None);
        let remote = Command {
            remote: true,
            ..lookup_cmd(here)
        };
        assert_eq!(answer_here_with(&menu, &remote, rt.handle(), known), None);
        let other = Command {
            query: Some("list".into()),
            ..Default::default()
        };
        assert_eq!(answer_here_with(&menu, &other, rt.handle(), known), None);
    }

    /// The menu's subtitle chips with a quality: the chip shown checked (the answer's
    /// `default_sub`, Options' language) is what a pick without a chip saves, as an add-on that
    /// never showed the chips (0.6.0's) sends it; "None" clicked sends an empty `sub_lang` and
    /// saves none; a chip clicked saves its language even when Options have none. 0.6.0's
    /// `video_add` reads `sub_lang` the same way, so a newer add-on's chip means the same there.
    #[test]
    fn the_menus_subtitle_chips_go_with_a_quality() {
        let mut l = Lookups::default();
        let now = Instant::now();
        let pref_de = Subs {
            langs: vec!["de".into()],
            ..Default::default()
        };
        let mut ask = |idx: usize, pref: &Subs, pick: serde_json::Value| {
            l.set_sub_pref(pref);
            let job = l
                .begin(
                    &look(SRC, None, None),
                    &sent(false, &format!("a={idx}")),
                    false,
                    now,
                )
                .unwrap();
            let v = mdm_tools::resolve::parse(STREAM.as_bytes()).unwrap();
            *lock(&job.found) = Found::of(Ok(Looked::Video(v)), false);
            let polled = serde_json::to_value(l.poll(&job.token, now)).unwrap();
            let mut pick = pick;
            pick["token"] = job.token.into();
            let pick: VideoPick = serde_json::from_value(pick).unwrap();
            let p = l.pick(&pick, false, now).expect("picked");
            let folder = PathBuf::from("Downloads");
            let add = video_add(p, &folder, None, true, pref, Default::default()).unwrap();
            (polled, add)
        };
        // No chip clicked, or an add-on without them: Options' subtitles, the chip shown checked.
        let (polled, add) = ask(1, &pref_de, serde_json::json!({ "choice": 0 }));
        assert_eq!(polled["subtitles"][0]["code"], "de", "{polled}");
        assert_eq!(polled["default_sub"], "de", "the field the add-on reads");
        assert_eq!(add.subs.langs, ["de"]);
        // "None" clicked: none, whatever Options say.
        let (_, add) = ask(
            2,
            &pref_de,
            serde_json::json!({ "choice": 0, "sub_lang": "" }),
        );
        assert!(add.subs.langs.is_empty());
        // A chip clicked: its language, Options having none (nothing checked but "None").
        let (polled, add) = ask(
            3,
            &Subs::default(),
            serde_json::json!({ "choice": 0, "sub_lang": "de", "sub_auto": false }),
        );
        assert!(polled.get("default_sub").is_none(), "{polled}");
        assert_eq!(add.subs.langs, ["de"]);
        assert!(!add.subs.automatic);
    }

    #[test]
    fn external_subtitles_expose_and_pick_cleanly() {
        let mut l = Lookups::default();
        let now = Instant::now();
        let mut cmd = sent(false, "a=1");
        cmd.external_subs = vec![mdm_ipc::ExternalSub {
            url: "https://cdn.test/subs/tr.vtt".into(),
            lang: Some("tr".into()),
            name: Some("Türkçe".into()),
            ext: Some("vtt".into()),
            ..Default::default()
        }];
        let mut pick_sub =
            |sub_lang: Option<&str>, sub_auto: Option<bool>, pref: &Subs, idx: usize| {
                let mut c = cmd.clone();
                c.cookies = Some(format!("a={idx}"));
                let job = l.begin(&look(SRC, None, None), &c, false, now).unwrap();
                let mut v = mdm_tools::resolve::parse(STREAM.as_bytes()).unwrap();
                merge_external_subs(&mut v, &job.external_subs);
                *lock(&job.found) = Found::of(Ok(Looked::Video(v)), false);

                let polled = l.poll(&job.token, now);
                assert_eq!(polled.state, lookup::READY);
                assert!(
                    polled.subtitles.iter().any(|s| s.code == "ext:0"),
                    "external sub exposed in answer: {:?}",
                    polled.subtitles
                );

                let picked = l
                    .pick(
                        &VideoPick {
                            token: job.token,
                            choice: 0,
                            store_id: None,
                            sub_lang: sub_lang.map(str::to_owned),
                            sub_auto,
                            subs_only: false,
                            thumb_only: false,
                        },
                        false,
                        now,
                    )
                    .unwrap();
                video_add(
                    picked,
                    &PathBuf::from("Downloads"),
                    None,
                    true,
                    pref,
                    Default::default(),
                )
                .unwrap()
            };

        let add = pick_sub(Some("ext:0"), Some(false), &Subs::default(), 1);
        assert_eq!(add.subs.langs, ["ext:0"]);
        assert_eq!(add.context.external_subs.len(), 1);

        // An unoffered subtitle code is ignored and falls back to the default preference.
        let pref_de = Subs {
            langs: vec!["de".into()],
            embed: true,
            ..Default::default()
        };
        let bad_add = pick_sub(Some("not-offered"), Some(false), &pref_de, 2);
        assert_eq!(bad_add.subs.langs, ["de"]);

        // Explicit empty sub_lang chooses no subtitles even with a default preference.
        let none_add = pick_sub(Some(""), None, &pref_de, 3);
        assert!(none_add.subs.langs.is_empty());
    }

    /// #2731: the menu's Subtitles only. Offered for a video with subtitles, never for one
    /// without; picked whatever `choice` says, it adds the window's Subtitles only download
    /// (its selector, no video), named as the video would be, with the language picked in the
    /// menu, else (none, or one the video doesn't list) the one the window picks (here the only
    /// one, German).
    #[test]
    fn subtitles_only_from_the_menu() {
        let mut l = Lookups::default();
        let now = Instant::now();
        let without = STREAM.replace(r#""subtitles": {"de": [{"name": "German"}]}"#, r#""x": 0"#);
        let mut ask = |json: &str, idx: usize, pick: serde_json::Value| {
            let job = l
                .begin(
                    &look(SRC, None, None),
                    &sent(false, &format!("a={idx}")),
                    false,
                    now,
                )
                .unwrap();
            let v = mdm_tools::resolve::parse(json.as_bytes()).unwrap();
            *lock(&job.found) = Found::of(Ok(Looked::Video(v)), false);
            let polled = serde_json::to_value(l.poll(&job.token, now)).unwrap();
            let mut pick = pick;
            pick["token"] = job.token.into();
            let pick: VideoPick = serde_json::from_value(pick).unwrap();
            let add = l.pick(&pick, false, now).map(|p| {
                let folder = PathBuf::from("Downloads");
                video_add(p, &folder, None, true, &Subs::default(), Default::default()).unwrap()
            });
            (polled, add)
        };
        let subs_only = |sub_lang: Option<&str>| {
            serde_json::json!({
                "choice": mdm_ipc::SUBS_ONLY_CHOICE, "subs_only": true, "sub_lang": sub_lang,
            })
        };
        // A language the video doesn't list (only another client could send one): still the
        // window's pick, never a Subtitles only job without a language.
        for (idx, sub_lang) in [(1, None), (2, Some("")), (3, Some("de")), (7, Some("xx"))] {
            let (polled, add) = ask(STREAM, idx, subs_only(sub_lang));
            let offered = polled["subs_only"] == true;
            assert!(offered, "offered: the video has subtitles");
            let add = add.expect("picked");
            assert_eq!(add.selector, mdm_tools::resolve::SUBS_ONLY, "{sub_lang:?}");
            assert_eq!(add.subs.langs, ["de"], "{sub_lang:?}");
            assert!(!add.subs.embed);
            assert_eq!(add.category, crate::model::Category::Video);
            assert_eq!(add.dest, PathBuf::from("Downloads").join("master.srt"));
        }
        let (polled, add) = ask(&without, 4, subs_only(None));
        assert!(
            polled.get("subs_only").is_none(),
            "no subtitles: not offered"
        );
        assert!(add.is_none(), "nor taken");
        // An app that doesn't know `subs_only` (0.6.0): the place the pick names is past its
        // list, so it refuses it (`use-window`) and never downloads a quality instead.
        let (_, add) = ask(
            STREAM,
            5,
            serde_json::json!({ "choice": mdm_ipc::SUBS_ONLY_CHOICE }),
        );
        assert!(add.is_none(), "refused, not a video");
        // An add-on that doesn't know it (0.6.0) with this app: the same qualities in the same
        // places, Subtitles only not among them, and a quality picked as before.
        let (polled, add) = ask(STREAM, 6, serde_json::json!({ "choice": 0 }));
        let labels: Vec<&str> = polled["choices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["label"].as_str().unwrap())
            .collect();
        assert_eq!(labels.len(), 2, "{labels:?}");
        assert!(
            !labels.iter().any(|l| l.contains("Subtitles")),
            "{labels:?}"
        );
        let add = add.expect("a quality picked");
        assert_ne!(add.selector, mdm_tools::resolve::SUBS_ONLY);
        assert!(add.subs.langs.is_empty(), "Options' subtitles: none");
        assert_eq!(add.dest.extension().unwrap(), "mp4");
    }

    /// #3524: the menu's Thumbnail only. Offered for a video whose page names a picture of it,
    /// never for one without; picked whatever `choice` says, it adds the window's Thumbnail only
    /// download, without the subtitles last chosen. An app that doesn't know the field refuses
    /// the place it names.
    #[test]
    fn thumbnail_only_from_the_menu() {
        let mut l = Lookups::default();
        let now = Instant::now();
        let mut ask = |thumbnail: &str, idx: usize, pick: serde_json::Value| {
            let job = l
                .begin(
                    &look(SRC, None, None),
                    &sent(false, &format!("t={idx}")),
                    false,
                    now,
                )
                .unwrap();
            let mut page: serde_json::Value = serde_json::from_str(STREAM).unwrap();
            page["thumbnail"] = thumbnail.into();
            let v = mdm_tools::resolve::parse(page.to_string().as_bytes()).unwrap();
            *lock(&job.found) = Found::of(Ok(Looked::Video(v)), false);
            let polled = serde_json::to_value(l.poll(&job.token, now)).unwrap();
            let mut pick = pick;
            pick["token"] = job.token.into();
            let pick: VideoPick = serde_json::from_value(pick).unwrap();
            let german = Subs {
                langs: vec!["de".into()],
                automatic: false,
                embed: false,
            };
            let add = l.pick(&pick, false, now).map(|p| {
                let folder = PathBuf::from("Downloads");
                video_add(p, &folder, None, true, &german, Default::default()).unwrap()
            });
            (polled, add)
        };
        let picked = serde_json::json!({"choice": mdm_ipc::THUMB_ONLY_CHOICE, "thumb_only": true});
        let (polled, add) = ask("https://cdn.example/t.webp", 1, picked.clone());
        assert_eq!(polled["thumb_only"], true);
        assert!(
            !polled["choices"].to_string().contains("Thumbnail"),
            "not among the qualities"
        );
        let add = add.expect("picked");
        assert_eq!(add.selector, mdm_tools::resolve::THUMB_ONLY);
        assert_eq!(add.subs, Subs::default());
        assert_eq!(add.dest, PathBuf::from("Downloads").join("master.jpg"));
        let (polled, add) = ask("", 2, picked);
        assert!(
            polled.get("thumb_only").is_none(),
            "no picture: not offered"
        );
        assert!(add.is_none(), "nor taken");
        let unknown = serde_json::json!({"choice": mdm_ipc::THUMB_ONLY_CHOICE});
        assert!(ask("https://cdn.example/t.webp", 3, unknown).1.is_none());
    }
}
