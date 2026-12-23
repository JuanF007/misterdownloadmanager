//! The full edition's own updater on Android: a newer version on GitHub is said, downloaded,
//! checked and handed to Android's installer, which asks the person (`SelfUpdate.kt`, in the full
//! edition's sources only). The Google Play edition has none of it: this module, its page
//! (`phoneupdate.rs`), its texts (build.rs leaves the "updater" context's rows out) and its Kotlin
//! are not in that build.
//!
//! **What makes an update trusted.** Before Android's installer is asked, the file has MDM's
//! package name, a higher version code, the same edition and the same signing certificate as the
//! installed app (`SelfUpdate.kt` `check`), and the SHA-256 the release's Android checksum list
//! gives. That list has no signature of its own: the certificate is the trust, and the sum only
//! finds a damaged or incomplete file. Android's installer checks the certificate and the version
//! again by itself.
//!
//! What comes from outside, and how far it goes:
//! - the release's answer: its version number is shown, and compared; its file addresses are used
//!   only when they are exactly these files' own in this repository's releases
//!   ([`allowed_address`]);
//! - the checksum list: 64 KiB at most, one line of it, 32 bytes;
//! - the file: into the app's own storage, where no other app writes, and checked there;
//! - Android's answers: a few known words ([`Fault::of`]), anything else is "couldn't be installed".
//!
//! The state is the app's, not the page's: a download goes on with the page closed. It needs no
//! Android to be tested ([`World`]).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use mdm_tools::update::Progress;
use serde::{Deserialize, Serialize};

use crate::help::Release;

/// Where a release's files are: any other address in the release's answer is no offer.
const RELEASES: &str = "https://github.com/anefzaoui/misterdownloadmanager/releases/download/";
/// A test's feed and files (a debuggable build only, [`SelfUpdate::set_test_feed`]).
const TEST_SITE: &str = "http://127.0.0.1:";
/// Google Play, as an app's installer of record.
const PLAY_STORE: &str = "com.android.vending";
/// How long after Android's permission page was opened a new start of the app goes on with the
/// update by itself: Android may end the app as the person allows it there.
const RESUMES_FOR: i64 = 3600;

/// The release's APK for `version`, as tools/android/attach-release.mjs names it: one for every
/// processor since the release after 0.6.1.
pub fn apk_name(version: &str) -> String {
    format!("MisterDownloadManager-{version}-android-universal.apk")
}

/// The release's checksum list of its Android files.
pub fn sums_name(version: &str) -> String {
    format!("MisterDownloadManager-{version}-android-SHA256SUMS.txt")
}

/// The files of `version` this updater needs, for the check that asks GitHub's pages (help.rs).
pub fn files_of(version: &str) -> Vec<String> {
    vec![sums_name(version), apk_name(version)]
}

/// Whether `url` may be used for file `name` of `version`: exactly its address in this
/// repository's releases (its start alone would let `../` lead to another one), or, in a test
/// (`test`), the test's own server on this phone.
fn allowed_address(url: &str, version: &str, name: &str, test: bool) -> bool {
    url == format!("{RELEASES}v{version}/{name}") || (test && test_address(url))
}

/// Whether `url` is on a test's server on this phone: 127.0.0.1, a port, a path.
fn test_address(url: &str) -> bool {
    url.strip_prefix(TEST_SITE)
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(port, _)| port.parse::<u16>().is_ok())
}

/// A newer version that can be installed: both its files are there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub version: String,
    pub date: String,
    /// The release's page (What's new).
    pub page: String,
    apk: String,
    sums: String,
}

/// What a newer release offers here: None when its APK or its checksum list isn't there (they are
/// attached some time after a release is published), or is somewhere else than it should be.
pub fn offer(rel: &Release, test: bool) -> Option<Offer> {
    let find = |name: String| {
        rel.assets
            .iter()
            .find(|(n, u)| *n == name && allowed_address(u, &rel.version, n, test))
            .map(|(_, u)| u.clone())
    };
    Some(Offer {
        version: rel.version.clone(),
        date: rel.date.clone(),
        page: rel.page.clone(),
        apk: find(apk_name(&rel.version))?,
        sums: find(sums_name(&rel.version))?,
    })
}

/// Why the update stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The release's file or its sum is not there.
    NoFile,
    /// The network, in the engine's words.
    Network(String),
    /// Not enough free space: this many bytes are needed, when known.
    NoSpace(Option<u64>),
    /// The file isn't what the list says, or Android can't read it.
    Damaged,
    /// Another package, or MDM's other edition.
    WrongApp,
    /// Not newer than the installed one.
    NotNewer,
    /// Signed by someone else than the installed copy.
    OtherSigner,
    /// This phone can't run it.
    Incompatible,
    /// Play Protect, the phone's maker or an administrator refused it.
    Blocked,
    /// The person said no in Android's question.
    Cancelled,
    /// Android waited too long for the answer.
    TimedOut,
    /// Android's installer failed, in its own words (may be empty).
    Failed(String),
}

impl Fault {
    /// `SelfUpdate.kt`'s word for a file it refuses or an install that ended badly (`check` and
    /// `outcome`), with the system's own message after a tab.
    fn of(answer: &str) -> Fault {
        let (word, said) = answer.split_once('\t').unwrap_or((answer, ""));
        match word {
            "unreadable" | "invalid" => Fault::Damaged,
            "package" | "edition" => Fault::WrongApp,
            "version" => Fault::NotNewer,
            "signer" | "conflict" => Fault::OtherSigner,
            "incompatible" => Fault::Incompatible,
            "storage" => Fault::NoSpace(None),
            "blocked" => Fault::Blocked,
            "cancelled" => Fault::Cancelled,
            "timeout" => Fault::TimedOut,
            // The system's words are one short line on the page.
            _ => Fault::Failed(said.chars().take(200).collect()),
        }
    }

    fn of_fetch(e: mdm_tools::Error) -> Fault {
        use mdm_tools::Error;
        let full = |e: &std::io::Error| e.kind() == std::io::ErrorKind::StorageFull;
        match e {
            Error::BadChecksum => Fault::Damaged,
            Error::Missing(_) => Fault::NoFile,
            Error::Http(e) if e.status().is_some_and(|s| s.as_u16() == 404) => Fault::NoFile,
            Error::Io(e) if full(&e) => Fault::NoSpace(None),
            Error::Download {
                error: mdm_engine::Error::NoSpace { needed, .. },
                ..
            } => Fault::NoSpace(Some(needed)),
            Error::Download {
                error: mdm_engine::Error::Io(e),
                ..
            } if full(&e) => Fault::NoSpace(None),
            e => Fault::Network(e.to_string()),
        }
    }
}

/// Where the update is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Nothing under way (a version may be offered).
    Idle,
    /// The first use: what MDM will do, asked once.
    Consent,
    /// The checksum list and the size are being asked for.
    Looking,
    /// The network is metered: go on with this many bytes (when known)?
    Metered(Option<u64>),
    Downloading,
    Checking,
    /// Android doesn't let MDM install apps yet: said before its page opens.
    Permission,
    /// Android's page is open; the activity had been started this many times then.
    Allowing(u64),
    /// They came back without allowing it.
    NotAllowed,
    /// Downloads run: install when they finish, or now?
    Running,
    /// It installs once nothing downloads.
    Waiting,
    /// Checked and allowed: Android's installer next, once the app is in front.
    Ready,
    /// Android asks, or installs.
    Installing,
    Failed(Fault),
}

/// What the app has to do for the updater ([`SelfUpdate::tick`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Stop what downloads, for the install, and say what with [`SelfUpdate::paused`].
    Pause,
    /// Save the list, then [`SelfUpdate::install`].
    Install,
    /// These go on: the install is over, or didn't happen.
    Resume(Paused),
    /// The page is wanted (the update goes on after a new start of the app).
    Show,
    /// The app is this version now, for the first time.
    Updated(String),
}

/// What ran when the install began.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paused {
    pub ids: Vec<u64>,
    pub queues: Vec<String>,
}

/// An update handed to Android's permission page or installer, kept for the app's next start.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Pending {
    version: String,
    /// The installed version then.
    from: String,
    /// The APK's SHA-256, in hexadecimal.
    sum: String,
    /// Android's permission page was open (else its installer).
    allowing: bool,
    /// When (seconds since 1970, UTC).
    at: i64,
}

/// What the updater keeps between two starts (`updates/state.json`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    /// The person said yes to MDM downloading and installing its versions from GitHub.
    agreed: bool,
    /// The version not to offer again.
    skipped: String,
    pending: Option<Pending>,
    paused: Option<Paused>,
}

/// What the updater asks of the phone (Android; a test's stand-in).
pub trait World: Send + Sync + 'static {
    /// A question to `SelfUpdate.kt` through `Platform.call`.
    fn query(&self, what: &str, arg: Option<&str>) -> Option<String>;
    /// Whether the network costs by the byte (mobile data, a hotspot).
    fn metered(&self) -> bool;
    /// Whether the app is in front.
    fn in_front(&self) -> bool;
    /// How many times the activity has come to the front.
    fn starts(&self) -> u64;
    /// The free bytes where `folder` is.
    fn free(&self, folder: &Path) -> Option<u64>;
    /// Now, in seconds since 1970 (UTC).
    fn now(&self) -> i64;
}

/// Android.
struct Phone;

impl World for Phone {
    fn query(&self, what: &str, arg: Option<&str>) -> Option<String> {
        super::query(what, arg)
    }
    fn metered(&self) -> bool {
        // Unknown: asked, as on mobile data.
        super::network_state().is_none_or(|n| n.metered)
    }
    fn in_front(&self) -> bool {
        super::in_front()
    }
    fn starts(&self) -> u64 {
        super::starts()
    }
    fn free(&self, folder: &Path) -> Option<u64> {
        mdm_engine::disk::volume_of(folder).map(|v| v.free)
    }
    fn now(&self) -> i64 {
        chrono::Utc::now().timestamp()
    }
}

/// What the installed copy is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Facts {
    /// Its installer of record's package, or empty.
    installer: String,
    /// That installer's name, for the person; empty when it is Android's own, or MDM.
    store: String,
    /// A debug build: a test's feed is taken.
    debuggable: bool,
}

/// `updateFacts`' three lines.
fn facts_of(answer: &str) -> Facts {
    let mut lines = answer.lines();
    let mut next = || lines.next().unwrap_or("").trim().to_owned();
    Facts {
        installer: next(),
        store: next(),
        debuggable: next() == "1",
    }
}

/// What a background step came to.
enum Outcome {
    Looked(Result<([u8; 32], Option<u64>), Fault>),
    Fetched(Result<(), Fault>),
    Checked(Result<(), Fault>),
}

/// A step under way; dropped, it stops.
struct Job {
    slot: Arc<Mutex<Option<Outcome>>>,
    rt: tokio::runtime::Handle,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl Job {
    /// Stopped, and what a download wrote at `file` removed once it has really ended: the task
    /// that does it.
    fn stop(
        mut self,
        file: Option<PathBuf>,
        progress: Arc<Progress>,
    ) -> Option<tokio::task::JoinHandle<()>> {
        let task = self.task.take()?;
        progress
            .stop
            .store(true, std::sync::atomic::Ordering::Relaxed);
        Some(self.rt.spawn(async move {
            let _ = task.await;
            if let Some(f) = file {
                mdm_tools::update::discard(&f);
            }
        }))
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.abort();
        }
    }
}

/// The updater ([the module](self)).
pub struct SelfUpdate {
    world: Arc<dyn World>,
    /// Its folder in the app's own storage; None where there is none.
    dir: Option<PathBuf>,
    begun: bool,
    facts: Option<Facts>,
    saved: Saved,
    offer: Option<Offer>,
    /// The automatic check found it, and it wasn't put away: the notice over the downloads.
    notice: bool,
    stage: Stage,
    /// The stage last written to the log.
    logged: Stage,
    job: Option<Job>,
    /// A cancelled step on its way out: the next download waits for it.
    ending: Option<tokio::task::JoinHandle<()>>,
    progress: Arc<Progress>,
    /// The checked sum and the size.
    sum: [u8; 32],
    size: Option<u64>,
    /// The file is there and was checked in this run of the app.
    checked: bool,
    /// Downloads: install when they finish, or stop them now.
    when_done: bool,
    now: bool,
    test_feed: Option<String>,
}

impl Default for SelfUpdate {
    fn default() -> Self {
        Self::new(Arc::new(Phone), crate::update::folder())
    }
}

impl SelfUpdate {
    fn new(world: Arc<dyn World>, dir: Option<PathBuf>) -> Self {
        SelfUpdate {
            world,
            dir,
            begun: false,
            facts: None,
            saved: Saved::default(),
            offer: None,
            notice: false,
            stage: Stage::Idle,
            logged: Stage::Idle,
            job: None,
            ending: None,
            progress: Arc::default(),
            sum: [0; 32],
            size: None,
            checked: false,
            when_done: false,
            now: false,
            test_feed: None,
        }
    }

    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    pub fn offer(&self) -> Option<&Offer> {
        self.offer.as_ref()
    }

    pub fn progress(&self) -> &Progress {
        &self.progress
    }

    /// The file's size, once asked.
    pub fn size(&self) -> Option<u64> {
        self.size
    }

    /// The store this copy came from, when it wasn't Android's own installer nor MDM.
    pub fn store(&self) -> Option<&str> {
        let f = self.facts.as_ref()?;
        (!f.store.is_empty()).then_some(f.store.as_str())
    }

    /// Google Play installed this copy: it updates it, MDM doesn't, and doesn't look for updates.
    pub fn from_play(&self) -> bool {
        self.facts
            .as_ref()
            .is_some_and(|f| f.installer == PLAY_STORE)
    }

    /// The version the notice over the downloads says.
    pub fn notice(&self) -> Option<&str> {
        let o = self.offer.as_ref().filter(|_| self.notice)?;
        (self.stage == Stage::Idle).then_some(o.version.as_str())
    }

    /// Later, and the notice's ×: not said again in this run of the app.
    pub fn later(&mut self) {
        self.notice = false;
    }

    /// Skip this version: the automatic check doesn't say it again.
    pub fn skip(&mut self) {
        if let Some(o) = &self.offer {
            self.saved.skipped = o.version.clone();
            self.notice = false;
            self.save();
        }
    }

    /// Whether the offered version is the one skipped.
    pub fn skipped(&self) -> bool {
        self.offer
            .as_ref()
            .is_some_and(|o| o.version == self.saved.skipped)
    }

    /// A test's release feed (`show:update-feed:<address>`, the debug build's test extra): taken
    /// only by a debuggable build, only from this phone. A release build isn't debuggable
    /// (tools/android/verify-release.mjs checks it), so nothing makes it read another address.
    pub fn set_test_feed(&mut self, url: &str) -> bool {
        let debuggable = self.facts.as_ref().is_some_and(|f| f.debuggable);
        let ok = debuggable && test_address(url);
        if ok {
            self.test_feed = Some(url.to_owned());
        }
        ok
    }

    /// The test's feed, when one was taken.
    pub fn test_feed(&self) -> Option<String> {
        self.test_feed.clone()
    }

    /// A check found `rel`, newer than this version. `auto`: by itself, so a version skipped
    /// isn't said. False when the release has no file for this app (yet).
    pub fn found(&mut self, rel: &Release, auto: bool) -> bool {
        if self.from_play() {
            return false;
        }
        // One under way isn't replaced.
        if !matches!(self.stage, Stage::Idle | Stage::Failed(_)) {
            return true;
        }
        let Some(o) = offer(rel, self.test_feed.is_some()) else {
            tracing::info!("{}: no Android file in the release (yet)", rel.version);
            self.offer = None;
            self.notice = false;
            return false;
        };
        if self.offer.as_ref() != Some(&o) {
            self.checked = false;
            self.stage = Stage::Idle;
        }
        self.notice = auto && o.version != self.saved.skipped;
        self.offer = Some(o);
        true
    }

    /// A check found nothing newer: an earlier offer (a release taken back) goes.
    pub fn nothing_newer(&mut self) {
        if self.stage == Stage::Idle {
            self.offer = None;
            self.notice = false;
        }
    }

    /// The page's main button, at this stage.
    pub fn main(&mut self) {
        match self.stage {
            Stage::Idle if self.offer.is_some() => {
                self.notice = false;
                if self.saved.agreed {
                    self.look();
                } else {
                    self.stage = Stage::Consent;
                }
            }
            Stage::Consent => {
                self.saved.agreed = true;
                self.save();
                self.look();
            }
            Stage::Metered(_) => self.stage = Stage::Downloading,
            Stage::Permission | Stage::NotAllowed => {
                // Kept first: Android may end the app as the person allows it.
                self.keep_pending(true);
                self.stage = Stage::Allowing(self.world.starts());
                if self.world.query("updateAllow", None).is_none() {
                    self.stage = Stage::NotAllowed;
                }
            }
            Stage::Running => {
                self.when_done = true;
                self.stage = Stage::Waiting;
            }
            Stage::Waiting => {
                self.now = true;
                self.stage = Stage::Ready;
            }
            Stage::Failed(_) => {
                if self.checked {
                    self.stage = Stage::Ready;
                } else {
                    self.look();
                }
            }
            _ => {}
        }
    }

    /// The page's other button: Later, No, Cancel, or (with downloads running) Install now.
    pub fn second(&mut self) {
        match self.stage {
            Stage::Idle => self.later(),
            Stage::Running => {
                self.now = true;
                self.stage = Stage::Ready;
            }
            _ => self.cancel(),
        }
    }

    /// Everything under way stops; the version is still offered.
    pub fn cancel(&mut self) {
        if self.stage == Stage::Installing {
            let _ = self.world.query("updateAbandon", None);
        }
        if let Some(job) = self.job.take() {
            if self.stage != Stage::Downloading
                && let Some(task) = &job.task
            {
                task.abort();
            }
            self.ending = job.stop(self.file(), self.progress.clone());
        }
        self.stage = Stage::Idle;
        self.forget();
    }

    /// The file and what was kept about it go.
    fn forget(&mut self) {
        self.checked = false;
        self.when_done = false;
        self.now = false;
        self.saved.pending = None;
        self.save();
        if let Some(f) = self.file() {
            mdm_tools::update::discard(&f);
        }
    }

    fn fail(&mut self, fault: Fault) {
        tracing::warn!("the update stopped: {fault:?}");
        // Cancelled in Android's question: the checked file stays until the app ends, so asking
        // again downloads nothing. Anything else: it goes.
        let keep = fault == Fault::Cancelled && self.checked;
        if keep {
            self.saved.pending = None;
            self.now = false;
            self.when_done = false;
            self.save();
        } else {
            self.forget();
        }
        self.stage = Stage::Failed(fault);
    }

    fn file(&self) -> Option<PathBuf> {
        Some(
            self.dir
                .as_ref()?
                .join(apk_name(&self.offer.as_ref()?.version)),
        )
    }

    fn look(&mut self) {
        self.job = None;
        self.checked = false;
        self.stage = Stage::Looking;
    }

    /// The step of this stage, started once.
    fn start(
        &mut self,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        work: impl Future<Output = Outcome> + Send + 'static,
    ) {
        let slot = Arc::new(Mutex::new(None));
        let (out, ctx) = (slot.clone(), ctx.clone());
        let task = rt.spawn(async move {
            let res = work.await;
            *out.lock().unwrap_or_else(|e| e.into_inner()) = Some(res);
            ctx.request_repaint();
        });
        self.job = Some(Job {
            slot,
            rt: rt.clone(),
            task: Some(task),
        });
    }

    /// The updater's part of the app's tick; `running`: something downloads or a queue runs.
    pub fn tick(
        &mut self,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        running: bool,
    ) -> Option<Act> {
        let act = self.step(rt, ctx, running);
        if self.stage != self.logged {
            tracing::info!("the update's stage: {:?}", self.stage);
            self.logged = self.stage.clone();
        }
        act
    }

    fn step(
        &mut self,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
        running: bool,
    ) -> Option<Act> {
        if !self.begun {
            // Before the activity answers (and where there is none, in the desktop's tests):
            // nothing.
            self.facts = Some(facts_of(&self.world.query("updateFacts", None)?));
            self.begun = true;
            if let Some(act) = self.begin() {
                return Some(act);
            }
        }
        // Stopped for an install that is over, or that didn't happen.
        if !matches!(
            self.stage,
            Stage::Ready | Stage::Installing | Stage::Checking
        ) && let Some(p) = self.saved.paused.take()
        {
            self.save();
            return Some(Act::Resume(p));
        }
        let outcome = self
            .job
            .as_ref()
            .and_then(|j| j.slot.lock().unwrap_or_else(|e| e.into_inner()).take());
        if outcome.is_some() {
            self.job = None;
        }
        match outcome {
            Some(Outcome::Looked(Ok((sum, size)))) => {
                self.sum = sum;
                self.size = size;
                self.stage = if self.world.metered() {
                    Stage::Metered(size)
                } else {
                    Stage::Downloading
                };
            }
            Some(Outcome::Fetched(Ok(()))) => self.stage = Stage::Checking,
            Some(Outcome::Checked(Ok(()))) => {
                self.checked = true;
                self.stage = Stage::Ready;
            }
            Some(Outcome::Looked(Err(f)) | Outcome::Fetched(Err(f)) | Outcome::Checked(Err(f))) => {
                self.fail(f)
            }
            None => {}
        }
        match self.stage {
            Stage::Looking if self.job.is_none() => self.start_look(rt, ctx),
            Stage::Downloading if self.job.is_none() => self.start_fetch(rt, ctx),
            Stage::Checking if self.job.is_none() => self.start_check(rt, ctx),
            Stage::Downloading => {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
            Stage::Allowing(starts) => {
                if self.allowed() {
                    self.stage = Stage::Ready;
                    return self.next(running);
                }
                if self.world.in_front() && self.world.starts() != starts {
                    self.stage = Stage::NotAllowed;
                    self.saved.pending = None;
                    self.save();
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
            Stage::Ready => return self.next(running),
            Stage::Running | Stage::Waiting if !running => {
                self.stage = Stage::Ready;
                return self.next(running);
            }
            Stage::Installing => {
                if let Some(said) = self.world.query("updateStatus", None) {
                    if said == "asked" {
                        tracing::info!("the update: Android asks the person");
                    } else {
                        self.fail(Fault::of(&said));
                    }
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
            _ => {}
        }
        None
    }

    fn allowed(&self) -> bool {
        self.world.query("updateAllowed", None).as_deref() == Some("1")
    }

    /// The checked file: what stands between it and Android's installer.
    fn next(&mut self, running: bool) -> Option<Act> {
        if !self.allowed() {
            self.stage = Stage::Permission;
            return None;
        }
        if running {
            if self.now {
                return Some(Act::Pause);
            }
            self.stage = if self.when_done {
                Stage::Waiting
            } else {
                Stage::Running
            };
            return None;
        }
        // Android shows its question only over an app in front.
        self.world.in_front().then_some(Act::Install)
    }

    /// What the app stopped for the install, kept until it goes on (over a restart too).
    pub fn paused(&mut self, p: Paused) {
        let all = self.saved.paused.get_or_insert_default();
        for id in p.ids {
            if !all.ids.contains(&id) {
                all.ids.push(id);
            }
        }
        for q in p.queues {
            if !all.queues.contains(&q) {
                all.queues.push(q);
            }
        }
        self.save();
    }

    /// The checked file to Android's installer, which asks the person.
    pub fn install(&mut self) {
        self.keep_pending(false);
        self.stage = Stage::Installing;
        // With the notice's words for after it: Android ends the app and lets none open itself.
        let ask = self.file().map(|f| {
            let version = self.offer.as_ref().map_or("", |o| &o.version);
            format!(
                "{}\n{}\n{}",
                f.to_string_lossy(),
                updated_text(version),
                // i18n: Android's updater: the notification's text once the update is in, under "Mister Download Manager was updated to version {version}."
                crate::i18n::tc("updater", "Tap to open it.")
            )
        });
        if self.world.query("updateInstall", ask.as_deref()).is_none() {
            self.fail(Fault::Failed(String::new()));
        }
    }

    fn keep_pending(&mut self, allowing: bool) {
        let Some(o) = &self.offer else { return };
        self.saved.pending = Some(Pending {
            version: o.version.clone(),
            from: self.version(),
            sum: self.sum.iter().map(|b| format!("{b:02x}")).collect(),
            allowing,
            at: self.world.now(),
        });
        self.save();
    }

    /// The installed version.
    fn version(&self) -> String {
        self.world.query("version", None).unwrap_or_default()
    }

    fn start_look(&mut self, rt: &tokio::runtime::Handle, ctx: &egui::Context) {
        let Some(o) = self.offer.clone() else { return };
        self.start(rt, ctx, async move {
            let net = crate::settings::own_net();
            let name = apk_name(&o.version);
            Outcome::Looked(
                mdm_tools::update::unsigned_entry(&o.sums, &o.apk, &name, &net)
                    .await
                    .map_err(Fault::of_fetch),
            )
        });
    }

    fn start_fetch(&mut self, rt: &tokio::runtime::Handle, ctx: &egui::Context) {
        let (Some(o), Some(file)) = (self.offer.clone(), self.file()) else {
            return self.fail(Fault::Failed(String::new()));
        };
        self.progress = Arc::default();
        let (progress, world) = (self.progress.clone(), self.world.clone());
        let (sum, size, ending) = (self.sum, self.size, self.ending.take());
        self.start(rt, ctx, async move {
            if let Some(ending) = ending {
                let _ = ending.await;
            }
            let free = {
                let dir = file.parent().unwrap_or(&file).to_owned();
                tokio::task::spawn_blocking(move || {
                    let _ = std::fs::create_dir_all(&dir);
                    world.free(&dir)
                })
                .await
                .ok()
                .flatten()
            };
            if let (Some(size), Some(free)) = (size, free)
                && free < needed(size)
            {
                return Outcome::Fetched(Err(Fault::NoSpace(Some(needed(size)))));
            }
            let net = crate::settings::own_net();
            Outcome::Fetched(
                mdm_tools::update::fetch_summed(&o.apk, &file, sum, size, &net, &progress)
                    .await
                    .map_err(Fault::of_fetch),
            )
        });
    }

    /// The file as it is on the disk now: its sum (after a new start of the app it was checked
    /// only then), then what Android reads in it.
    fn start_check(&mut self, rt: &tokio::runtime::Handle, ctx: &egui::Context) {
        let Some(file) = self.file() else {
            return self.fail(Fault::Failed(String::new()));
        };
        let (sum, world) = (self.sum, self.world.clone());
        self.start(rt, ctx, async move {
            let done = tokio::task::spawn_blocking(move || {
                match mdm_engine::verify::digest(&file, mdm_engine::verify::Algo::Sha256) {
                    Ok(found) if found == sum => {}
                    _ => return Err(Fault::Damaged),
                }
                match world
                    .query("updateCheck", Some(&file.to_string_lossy()))
                    .as_deref()
                {
                    Some("good") => Ok(()),
                    Some(refused) => Err(Fault::of(refused)),
                    None => Err(Fault::Failed(String::new())),
                }
            });
            Outcome::Checked(done.await.unwrap_or(Err(Fault::Failed(String::new()))))
        });
    }

    /// The app's start: an update that went in is said, one stopped at Android's permission page
    /// goes on, and any other file left in the folder goes.
    fn begin(&mut self) -> Option<Act> {
        self.saved = self
            .dir
            .as_ref()
            .and_then(|d| std::fs::read(d.join(STATE)).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let here = self.version();
        let _ = self.world.query("updateAbandon", None);
        let pending = self.saved.pending.take();
        if let Some(p) = &pending
            && here != p.from
            && !crate::help::newer(&p.version, &here)
        {
            tracing::info!("updated from {} to {here}", p.from);
            self.purge();
            self.save();
            return Some(Act::Updated(here));
        }
        if let Some(p) = pending
            && p.allowing
            && here == p.from
            && (0..RESUMES_FOR).contains(&(self.world.now() - p.at))
            && mdm_version::tag_version(&format!("v{}", p.version)).is_some()
            && let Some(sum) = hex32(&p.sum)
        {
            self.offer = Some(Offer {
                version: p.version,
                date: String::new(),
                page: String::new(),
                apk: String::new(),
                sums: String::new(),
            });
            if self.file().is_some_and(|f| f.is_file()) && self.allowed() {
                tracing::info!("the update goes on: MDM may install it now");
                self.sum = sum;
                self.stage = Stage::Checking;
                self.save();
                return Some(Act::Show);
            }
            self.offer = None;
        }
        self.purge();
        self.save();
        None
    }

    /// Every file in the updater's own folder but its state.
    fn purge(&self) {
        let Some(files) = self.dir.as_ref().and_then(|d| std::fs::read_dir(d).ok()) else {
            return;
        };
        for f in files.flatten() {
            let path = f.path();
            let name = f.file_name().to_string_lossy().into_owned();
            if name == STATE || !path.is_file() {
                continue;
            }
            tracing::info!("an update's file left over goes: {name}");
            // With its resume state, which Android keeps in another folder.
            let whole = path.with_file_name(name.trim_end_matches(".mdm.part"));
            mdm_tools::update::discard(&whole);
            let _ = std::fs::remove_file(&path);
        }
    }

    fn save(&self) {
        let Some(dir) = &self.dir else { return };
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(dir)?;
            let new = dir.join("state.json.new");
            std::fs::write(&new, serde_json::to_vec(&self.saved)?)?;
            std::fs::rename(&new, dir.join(STATE))
        };
        if let Err(e) = write() {
            tracing::warn!("the updater's state wasn't saved: {e}");
        }
    }
}

/// What the page shows at a stage: `phoneupdate.rs` draws it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Face {
    pub title: String,
    pub lines: Vec<String>,
    /// A progress bar: how far (0 to 1), or on its way without saying how far.
    pub bar: Option<Option<f32>>,
    /// The two buttons: the one that waits or stops, and the main one.
    pub second: Option<&'static str>,
    pub main: Option<&'static str>,
    /// Neither button stands out: a consent is a free choice.
    pub equal: bool,
}

/// One of the updater's own texts, its `{name}` slots filled. They are in the "updater" context,
/// whose rows the Play edition's catalogs leave out (build.rs).
fn say(text: &str, slots: &[(&str, &str)]) -> String {
    crate::i18n::fmt(text, slots)
}

impl SelfUpdate {
    /// What the page says now; None with nothing offered.
    pub fn face(&self) -> Option<Face> {
        use crate::i18n::{ltr, t, tc};
        let o = self.offer.as_ref()?;
        let version = ltr(&o.version);
        let size = self.size.map(crate::model::size);
        let cancel = Some(t("Cancel"));
        let settings = Some(
            // i18n: Android's updater: the button that opens Android's page where MDM is allowed to install apps
            tc("updater", "Open settings"),
        );
        let how = say(
            // i18n: Android's updater: what to do on Android's own page; "Allow from this source" is that page's switch, as Android names it in the reader's language
            tc(
                "updater",
                "On the page Android opens for Mister Download Manager, turn on \"Allow from this source\", then come back.",
            ),
            &[],
        );
        Some(match &self.stage {
            Stage::Idle => {
                let mut lines = vec![crate::i18n::fmt(
                    t("You have version {version}."),
                    &[("version", &ltr(&self.version()))],
                )];
                lines.push(match self.store() {
                    // i18n: Android's updater: the copy came from an app store (F-Droid, IzzyOnDroid...); {store} its name
                    Some(store) => say(tc("updater", "This copy was installed with {store}. This update comes from Mister Download Manager's page on GitHub instead."), &[("store", &crate::i18n::isolate(store))]),
                    // i18n: Android's updater: where the new version comes from
                    None => say(tc("updater", "It comes from Mister Download Manager's page on GitHub."), &[]),
                });
                if self.skipped() {
                    // i18n: Android's updater, on a version the person chose to skip before
                    lines.push(say(tc("updater", "You chose to skip this version."), &[]));
                }
                Face {
                    title: say(
                        // i18n: Android's updater: a newer version of MDM is out; {version} its number
                        tc("updater", "Version {version} is available"),
                        &[("version", &version)],
                    ),
                    lines,
                    second: Some(t("Later")),
                    main: Some(t("Update now")),
                    ..Default::default()
                }
            }
            Stage::Consent => Face {
                // i18n: Android's updater, its first use: the question's title
                title: say(tc("updater", "Update from GitHub?"), &[]),
                lines: vec![say(
                    // i18n: Android's updater, its first use: what the person agrees to
                    tc(
                        "updater",
                        "Mister Download Manager will download its new versions from its page on GitHub and install them. Each time, you start it, and Android asks you before anything is installed.",
                    ),
                    &[],
                )],
                // i18n: Android's updater, its first use: the button that says no
                second: Some(tc("updater", "Don't agree")),
                // i18n: Android's updater, its first use: the button that says yes
                main: Some(tc("updater", "Agree")),
                equal: true,
                ..Default::default()
            },
            Stage::Looking => Face {
                // i18n: Android's updater: asking GitHub for the new version's size and checksum
                title: say(tc("updater", "Looking at the new version..."), &[]),
                bar: Some(None),
                second: cancel,
                ..Default::default()
            },
            Stage::Metered(_) => Face {
                title: match &size {
                    Some(size) => say(
                        // i18n: Android's updater, on mobile data: the question's title; {size} the download's size ("92.10 MB")
                        tc("updater", "Download {size} on this connection?"),
                        &[("size", size)],
                    ),
                    None => say(
                        // i18n: Android's updater, on mobile data, the size not known: the question's title
                        tc("updater", "Download the update on this connection?"),
                        &[],
                    ),
                },
                lines: vec![say(
                    // i18n: Android's updater: why it asks before downloading on mobile data
                    tc(
                        "updater",
                        "You're on mobile data, or another connection that may cost money.",
                    ),
                    &[],
                )],
                second: cancel,
                main: Some(t("Download")),
                ..Default::default()
            },
            Stage::Downloading => {
                let got = self.progress.got.load(std::sync::atomic::Ordering::Relaxed);
                Face {
                    title: say(
                        // i18n: Android's updater: the new version is being downloaded; {version} its number
                        tc("updater", "Downloading version {version}"),
                        &[("version", &version)],
                    ),
                    lines: size
                        .iter()
                        .map(|size| {
                            say(
                                // i18n: Android's updater: how much of the update is downloaded: "12.00 MB of 92.10 MB"
                                tc("updater", "{got} of {size}"),
                                &[("got", &crate::model::size(got)), ("size", size)],
                            )
                        })
                        .collect(),
                    bar: Some(self.progress.fraction()),
                    second: cancel,
                    ..Default::default()
                }
            }
            Stage::Checking => Face {
                // i18n: Android's updater: the downloaded file is being checked before it's installed
                title: say(tc("updater", "Checking the download..."), &[]),
                bar: Some(None),
                second: cancel,
                ..Default::default()
            },
            Stage::Permission => Face {
                // i18n: Android's updater: Android must allow MDM to install apps first
                title: say(tc("updater", "Android needs your permission first"), &[]),
                lines: vec![how],
                second: cancel,
                main: settings,
                ..Default::default()
            },
            Stage::Allowing(_) => Face {
                // i18n: Android's updater: Android's own page is open, where the person allows MDM to install apps
                title: say(tc("updater", "Waiting for Android's permission..."), &[]),
                lines: vec![how],
                bar: Some(None),
                second: cancel,
                ..Default::default()
            },
            Stage::NotAllowed => Face {
                title: say(
                    // i18n: Android's updater: the person came back from Android's page without allowing it
                    tc(
                        "updater",
                        "Android doesn't let the app install its update yet",
                    ),
                    &[],
                ),
                lines: vec![
                    how,
                    say(
                        // i18n: Android's updater: what else the person can do when they don't want to give the permission
                        tc(
                            "updater",
                            "If you'd rather not, cancel and get the new version from GitHub.",
                        ),
                        &[],
                    ),
                ],
                second: cancel,
                main: settings,
                ..Default::default()
            },
            Stage::Running => Face {
                // i18n: Android's updater: the update is ready, but downloads run
                title: say(tc("updater", "Downloads are running"), &[]),
                lines: vec![say(
                    // i18n: Android's updater: the choice between waiting for the downloads and installing now
                    tc(
                        "updater",
                        "Installing closes the app. The update can wait until they finish. If you install it now, they're paused, and go on when you open the app again.",
                    ),
                    &[],
                )],
                // i18n: Android's updater: the button that installs the update without waiting for the downloads
                second: Some(tc("updater", "Install now")),
                // i18n: Android's updater: the button that installs the update once the downloads finish
                main: Some(tc("updater", "When they finish")),
                ..Default::default()
            },
            Stage::Waiting => Face {
                // i18n: Android's updater: the update waits for the downloads
                title: say(tc("updater", "The update waits for your downloads"), &[]),
                lines: vec![say(
                    // i18n: Android's updater, while the update waits for the downloads
                    tc(
                        "updater",
                        "It's installed when they finish and the app is open.",
                    ),
                    &[],
                )],
                second: cancel,
                main: Some(tc("updater", "Install now")),
                ..Default::default()
            },
            Stage::Ready => Face {
                // i18n: Android's updater: Android's installer is about to ask
                title: say(tc("updater", "Opening Android's installer..."), &[]),
                bar: Some(None),
                second: cancel,
                ..Default::default()
            },
            Stage::Installing => Face {
                // i18n: Android's updater: Android's own window asks whether to update
                title: say(tc("updater", "Android asks you to confirm"), &[]),
                lines: vec![say(
                    // i18n: Android's updater: what happens once the person confirms in Android's window
                    tc(
                        "updater",
                        "The app closes while it's updated. Open it again after that.",
                    ),
                    &[],
                )],
                bar: Some(None),
                second: cancel,
                ..Default::default()
            },
            Stage::Failed(fault) => Face {
                // i18n: Android's updater: the update stopped; the reason is under it
                title: say(tc("updater", "The update wasn't installed"), &[]),
                lines: vec![fault.words()],
                second: Some(t("Close")),
                // A new try changes nothing where the file or the phone is the reason.
                main: (!matches!(
                    fault,
                    Fault::WrongApp | Fault::OtherSigner | Fault::NotNewer | Fault::Incompatible
                ))
                .then(|| t("Try again")),
                ..Default::default()
            },
        })
    }
}

impl Fault {
    /// What happened and what to do, for the person.
    pub fn words(&self) -> String {
        use crate::i18n::tc;
        match self {
            Fault::NoFile => say(
                // i18n: why Android's update stopped
                tc(
                    "updater",
                    "The release on GitHub has no file for Android yet. Try again later.",
                ),
                &[],
            ),
            Fault::Network(why) => say(
                // i18n: why Android's update stopped; {why} what went wrong with the network
                tc("updater", "The new version couldn't be downloaded: {why}"),
                &[("why", &crate::app::phonesystem::plain_error(why))],
            ),
            Fault::NoSpace(Some(size)) => say(
                // i18n: why Android's update stopped; {size} the free space it needs ("300.00 MB")
                tc(
                    "updater",
                    "There isn't enough free space: {size} is needed. Make some room, then try again.",
                ),
                &[("size", &crate::model::size(*size))],
            ),
            Fault::NoSpace(None) => say(
                // i18n: why Android's update stopped
                tc(
                    "updater",
                    "There isn't enough free space on the phone. Make some room, then try again.",
                ),
                &[],
            ),
            Fault::Damaged => say(
                // i18n: why Android's update stopped
                tc(
                    "updater",
                    "The downloaded file is damaged, so it was deleted. Try again.",
                ),
                &[],
            ),
            Fault::WrongApp => say(
                // i18n: why Android's update stopped
                tc(
                    "updater",
                    "The downloaded file isn't this edition of Mister Download Manager, so it was deleted.",
                ),
                &[],
            ),
            Fault::NotNewer => say(
                // i18n: why Android's update stopped
                tc(
                    "updater",
                    "The downloaded file isn't newer than the version you have, so it was deleted.",
                ),
                &[],
            ),
            Fault::OtherSigner => say(
                // i18n: why Android's update stopped: Android puts an app over another only when the same publisher signed both
                tc(
                    "updater",
                    "The new version and your copy are signed by different publishers, so Android can't update one with the other. A copy from an app store, such as F-Droid, is updated there.",
                ),
                &[],
            ),
            // i18n: why Android's update stopped
            Fault::Incompatible => say(tc("updater", "This phone can't run the new version."), &[]),
            Fault::Blocked => say(
                // i18n: why Android's update stopped: Google's Play Protect, a phone maker's check or a company's administrator refused it
                tc(
                    "updater",
                    "The phone blocked the installation. Play Protect, the phone's maker or its administrator can do that: look in the phone's security settings.",
                ),
                &[],
            ),
            Fault::Cancelled => say(
                // i18n: why Android's update stopped: the person said no in Android's window
                tc(
                    "updater",
                    "You cancelled the installation. The new version is still ready to install.",
                ),
                &[],
            ),
            Fault::TimedOut => say(
                // i18n: why Android's update stopped
                tc(
                    "updater",
                    "Android waited too long for your answer. Try again.",
                ),
                &[],
            ),
            Fault::Failed(why) if why.is_empty() => {
                // i18n: why Android's update stopped, Android giving no reason
                say(tc("updater", "Android couldn't install the update."), &[])
            }
            Fault::Failed(why) => say(
                // i18n: why Android's update stopped; {why} Android's own message, in English
                tc("updater", "Android couldn't install the update: {why}"),
                &[("why", &crate::i18n::isolate(why))],
            ),
        }
    }
}

/// The app was updated to `version`: its notification, and its first start's message.
pub fn updated_text(version: &str) -> String {
    say(
        // i18n: Android's updater, once the update is in; {version} the version it is now
        crate::i18n::tc(
            "updater",
            "Mister Download Manager was updated to version {version}.",
        ),
        &[("version", &crate::i18n::ltr(version))],
    )
}

/// The updater's state, in its folder.
const STATE: &str = "state.json";

/// The free space an update of `size` bytes needs: the file, Android's copy of it, and the app
/// unpacked from it.
fn needed(size: u64) -> u64 {
    size.saturating_mul(3)
}

fn hex32(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    let mut out = [0; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::time::{Duration, Instant};

    const SHA: &str = "0000000000000000000000000000000000000000000000000000000000000000";

    /// A phone: its answers, and what it was asked.
    #[derive(Default)]
    struct Fake {
        answers: Mutex<HashMap<String, String>>,
        asked: Mutex<Vec<String>>,
        metered: AtomicBool,
        away: AtomicBool,
        starts: AtomicU64,
        free: AtomicU64,
        now: AtomicU64,
    }

    impl Fake {
        fn new() -> Arc<Fake> {
            let f = Fake::default();
            f.free.store(u64::MAX, Ordering::SeqCst);
            f.now.store(1_800_000_000, Ordering::SeqCst);
            f.say("version", "0.6.1");
            f.say("updateFacts", "\n\n1");
            f.say("updateAllowed", "1");
            f.say("updateAllow", "");
            f.say("updateCheck", "good");
            f.say("updateInstall", "");
            f.say("updateAbandon", "");
            Arc::new(f)
        }
        fn say(&self, what: &str, answer: &str) {
            self.answers
                .lock()
                .unwrap()
                .insert(what.into(), answer.into());
        }
        fn asked(&self, what: &str) -> usize {
            self.asked
                .lock()
                .unwrap()
                .iter()
                .filter(|a| *a == what)
                .count()
        }
    }

    impl World for Fake {
        fn query(&self, what: &str, _arg: Option<&str>) -> Option<String> {
            self.asked.lock().unwrap().push(what.to_owned());
            self.answers.lock().unwrap().get(what).cloned()
        }
        fn metered(&self) -> bool {
            self.metered.load(Ordering::SeqCst)
        }
        fn in_front(&self) -> bool {
            !self.away.load(Ordering::SeqCst)
        }
        fn starts(&self) -> u64 {
            self.starts.load(Ordering::SeqCst)
        }
        fn free(&self, _folder: &Path) -> Option<u64> {
            Some(self.free.load(Ordering::SeqCst))
        }
        fn now(&self) -> i64 {
            self.now.load(Ordering::SeqCst) as i64
        }
    }

    fn release(version: &str, site: &str) -> Release {
        let file = |n: String| (n.clone(), format!("{site}{n}"));
        Release {
            version: version.into(),
            date: "2026-12-30".into(),
            notes: String::new(),
            page: "https://github.com/anefzaoui/misterdownloadmanager/releases".into(),
            assets: vec![file(apk_name(version)), file(sums_name(version))],
        }
    }

    /// An updater on a phone, a lab server with a release's files, and its folders.
    struct Lab {
        rt: tokio::runtime::Runtime,
        ctx: egui::Context,
        fake: Arc<Fake>,
        up: SelfUpdate,
        dir: tempfile::TempDir,
        files: tempfile::TempDir,
        site: String,
        _server: mdm_labserver::LabServer,
    }

    impl Lab {
        fn new() -> Lab {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .unwrap();
            let files = tempfile::tempdir().unwrap();
            let server = rt
                .block_on(mdm_labserver::LabServer::start(mdm_labserver::Config {
                    files: Some(files.path().to_owned()),
                    ..Default::default()
                }))
                .unwrap();
            let site = format!("http://{}/files/", server.addr());
            let dir = tempfile::tempdir().unwrap();
            let fake = Fake::new();
            let mut lab = Lab {
                rt,
                ctx: egui::Context::default(),
                up: SelfUpdate::new(fake.clone(), Some(dir.path().join("updates"))),
                fake,
                dir,
                files,
                site,
                _server: server,
            };
            lab.publish("9.0.0", None);
            lab
        }

        /// The release's files on the server; `sum`: another sum than the file's.
        fn publish(&mut self, version: &str, sum: Option<&str>) {
            use mdm_engine::verify::{Algo, digest};
            let apk = self.files.path().join(apk_name(version));
            std::fs::write(&apk, vec![7u8; 300_000]).unwrap();
            let real: String = digest(&apk, Algo::Sha256)
                .unwrap()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            std::fs::write(
                self.files.path().join(sums_name(version)),
                format!("{}  {}\n", sum.unwrap_or(&real), apk_name(version)),
            )
            .unwrap();
        }

        fn tick(&mut self, running: bool) -> Option<Act> {
            self.up.tick(self.rt.handle(), &self.ctx, running)
        }

        /// Ticks until `stage` (or an act), 20 s at most.
        fn until(&mut self, running: bool, stop: impl Fn(&Stage) -> bool) -> Option<Act> {
            let end = Instant::now() + Duration::from_secs(20);
            loop {
                if let Some(act) = self.tick(running) {
                    return Some(act);
                }
                if stop(self.up.stage()) {
                    return None;
                }
                assert!(Instant::now() < end, "still {:?}", self.up.stage());
                // sleep-ok: the pause between two looks, with a deadline above
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        /// Waits until the files in the updater's folder are `so`, 20 s at most.
        fn wait_left(&self, so: impl Fn(&[String]) -> bool) {
            let end = Instant::now() + Duration::from_secs(20);
            while !so(&self.left()) {
                assert!(Instant::now() < end, "still {:?}", self.left());
                // sleep-ok: the pause between two looks, with a deadline above
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        /// Offered, agreed to and started.
        fn begin(&mut self) {
            self.tick(false);
            assert!(self.up.set_test_feed("http://127.0.0.1:1/latest.json"));
            assert!(self.up.found(&release("9.0.0", &self.site), true));
            assert_eq!(self.up.notice(), Some("9.0.0"));
            self.up.main();
            assert_eq!(*self.up.stage(), Stage::Consent);
            self.up.main();
        }

        fn fault(&mut self) -> Fault {
            assert_eq!(self.until(false, |s| matches!(s, Stage::Failed(_))), None);
            match self.up.stage() {
                Stage::Failed(f) => f.clone(),
                _ => unreachable!(),
            }
        }

        /// The updater's folder: every file but its state.
        fn left(&self) -> Vec<String> {
            let Ok(d) = std::fs::read_dir(self.dir.path().join("updates")) else {
                return Vec::new();
            };
            d.flatten()
                .map(|f| f.file_name().to_string_lossy().into_owned())
                .filter(|n| n != STATE)
                .collect()
        }

        /// The app ended and started again.
        fn restart(&mut self) {
            self.up = SelfUpdate::new(self.fake.clone(), Some(self.dir.path().join("updates")));
        }
    }

    #[test]
    fn a_newer_version_is_downloaded_checked_and_handed_over() {
        let mut lab = Lab::new();
        lab.begin();
        assert_eq!(lab.until(false, |_| false), Some(Act::Install));
        assert_eq!(lab.left(), [apk_name("9.0.0")]);
        lab.up.install();
        assert_eq!(*lab.up.stage(), Stage::Installing);
        // Android ended the app and put the new version in: it says so once, the APK is gone.
        lab.restart();
        lab.fake.say("version", "9.0.0");
        assert_eq!(lab.tick(false), Some(Act::Updated("9.0.0".into())));
        assert_eq!(lab.left(), [""; 0]);
        assert_eq!(lab.tick(false), None);
        lab.restart();
        assert_eq!(lab.tick(false), None);
    }

    #[test]
    fn the_consent_is_asked_once() {
        let mut lab = Lab::new();
        lab.tick(false);
        lab.up.set_test_feed("http://127.0.0.1:1/");
        lab.up.found(&release("9.0.0", &lab.site), false);
        lab.up.main();
        assert!(lab.up.face().unwrap().equal, "neither button stands out");
        lab.up.second();
        assert_eq!(*lab.up.stage(), Stage::Idle);
        lab.up.main();
        assert_eq!(*lab.up.stage(), Stage::Consent, "a no is asked again");
        lab.up.main();
        lab.up.cancel();
        lab.restart();
        lab.tick(false);
        lab.up.set_test_feed("http://127.0.0.1:1/");
        lab.up.found(&release("9.0.0", &lab.site), false);
        lab.up.main();
        assert_eq!(*lab.up.stage(), Stage::Looking);
    }

    #[test]
    fn a_release_without_its_files_offers_nothing() {
        let whole = release("9.0.0", &format!("{RELEASES}v9.0.0/"));
        assert!(offer(&whole, false).is_some());
        for missing in 0..2 {
            let mut r = whole.clone();
            r.assets.remove(missing);
            assert_eq!(offer(&r, false), None);
        }
        // Another version's files are no better, nor 0.6.1's one per processor.
        let mut r = whole.clone();
        r.assets = release("8.0.0", &format!("{RELEASES}v8.0.0/")).assets;
        assert_eq!(offer(&r, false), None);
        let mut r = whole;
        r.assets[0].0 = "MisterDownloadManager-9.0.0-android-arm64-v8a.apk".into();
        assert_eq!(offer(&r, false), None);
    }

    #[test]
    fn files_are_taken_only_from_the_releases_page() {
        for site in [
            "https://github.com/someone/misterdownloadmanager/releases/download/v9/",
            "https://example.com/",
            "http://github.com/anefzaoui/misterdownloadmanager/releases/download/v9/",
            "http://127.0.0.1:8099/",
        ] {
            assert_eq!(offer(&release("9.0.0", site), false), None, "{site}");
        }
        // The files' own addresses, and nothing that only begins like them.
        let own = format!("{RELEASES}v9.0.0/");
        assert!(offer(&release("9.0.0", &own), false).is_some());
        for site in [
            format!("{RELEASES}../../../../other/repo/releases/download/v9.0.0/"),
            format!("{RELEASES}%2e%2e/%2E%2E/../../other/repo/releases/download/v9.0.0/"),
            format!("{RELEASES}v9.0.0/../v8.0.0/"),
            format!("{RELEASES}v8.0.0/"),
            RELEASES.to_owned(),
        ] {
            assert_eq!(offer(&release("9.0.0", &site), false), None, "{site}");
        }
        let mut other = release("9.0.0", &own);
        other.assets[0].1.push_str("?x=1");
        assert_eq!(offer(&other, false), None);
        // A test's own server, in a test; nothing else even there.
        assert!(offer(&release("9.0.0", "http://127.0.0.1:8099/"), true).is_some());
        for site in ["http://127.0.0.1.example.com/", "http://10.0.2.2:8099/"] {
            assert_eq!(offer(&release("9.0.0", site), true), None, "{site}");
        }
    }

    #[test]
    fn a_release_build_takes_no_test_feed() {
        let mut lab = Lab::new();
        lab.fake.say("updateFacts", "\n\n0");
        assert!(
            !lab.up.set_test_feed("http://127.0.0.1:1/"),
            "before it knows"
        );
        lab.tick(false);
        assert!(!lab.up.set_test_feed("http://127.0.0.1:1/"));
        assert_eq!(lab.up.test_feed(), None);
        assert!(!lab.up.found(&release("9.0.0", &lab.site), true));
        // A test build: from this phone only.
        let mut lab = Lab::new();
        lab.tick(false);
        assert!(!lab.up.set_test_feed("https://example.com/latest.json"));
        assert!(
            !lab.up
                .set_test_feed("http://127.0.0.1:1@example.com/latest.json")
        );
        assert!(lab.up.set_test_feed("http://127.0.0.1:1/"));
    }

    #[test]
    fn a_wrong_sum_is_a_damaged_file_and_it_goes() {
        let mut lab = Lab::new();
        lab.publish("9.0.0", Some(&"ab".repeat(32)));
        lab.begin();
        assert_eq!(lab.fault(), Fault::Damaged);
        assert_eq!(lab.left(), [""; 0]);
        assert_eq!(lab.fake.asked("updateInstall"), 0);
    }

    #[test]
    fn a_file_the_list_does_not_name_is_not_downloaded() {
        let mut lab = Lab::new();
        std::fs::write(
            lab.files.path().join(sums_name("9.0.0")),
            format!("{SHA}  other.apk\n"),
        )
        .unwrap();
        lab.begin();
        assert_eq!(lab.fault(), Fault::NoFile);
        assert_eq!(lab.left(), [""; 0]);
    }

    #[test]
    fn what_android_reads_in_the_file_can_refuse_it() {
        for (word, fault) in [
            ("package", Fault::WrongApp),
            ("edition", Fault::WrongApp),
            ("version", Fault::NotNewer),
            ("signer", Fault::OtherSigner),
            ("unreadable", Fault::Damaged),
        ] {
            let mut lab = Lab::new();
            lab.fake.say("updateCheck", word);
            lab.begin();
            assert_eq!(lab.fault(), fault, "{word}");
            assert_eq!(lab.left(), [""; 0], "{word}: the file goes");
            assert_eq!(lab.fake.asked("updateInstall"), 0, "{word}: not installed");
        }
    }

    #[test]
    fn too_little_room_is_said_before_the_download() {
        let mut lab = Lab::new();
        lab.fake.free.store(needed(300_000) - 1, Ordering::SeqCst);
        lab.begin();
        assert_eq!(lab.fault(), Fault::NoSpace(Some(900_000)));
        assert_eq!(lab.left(), [""; 0]);
        lab.fake.free.store(needed(300_000), Ordering::SeqCst);
        lab.up.main();
        assert_eq!(lab.until(false, |_| false), Some(Act::Install));
    }

    #[test]
    fn every_installer_answer_has_its_own_words() {
        let mut said = Vec::new();
        for (answer, fault) in [
            ("blocked\t", Fault::Blocked),
            ("cancelled\t", Fault::Cancelled),
            ("conflict\t", Fault::OtherSigner),
            ("storage\t", Fault::NoSpace(None)),
            ("incompatible\t", Fault::Incompatible),
            ("invalid\t", Fault::Damaged),
            ("timeout\t", Fault::TimedOut),
            ("failed\t", Fault::Failed(String::new())),
            (
                "failed\tINSTALL_FAILED_X",
                Fault::Failed("INSTALL_FAILED_X".into()),
            ),
        ] {
            let mut lab = Lab::new();
            lab.begin();
            assert_eq!(lab.until(false, |_| false), Some(Act::Install));
            lab.up.install();
            // Asked first, then the answer.
            lab.fake.say("updateStatus", "asked");
            lab.tick(false);
            assert_eq!(*lab.up.stage(), Stage::Installing);
            lab.fake.say("updateStatus", answer);
            assert_eq!(lab.fault(), fault, "{answer}");
            let face = lab.up.face().unwrap();
            assert!(face.lines[0].len() > 20, "{answer}: {:?}", face.lines);
            said.push(face.lines[0].clone());
            // Only a no keeps the file: asking again downloads nothing.
            assert_eq!(lab.left().len(), usize::from(fault == Fault::Cancelled));
        }
        let all = said.len();
        said.sort();
        said.dedup();
        assert_eq!(said.len(), all, "two answers say the same: {said:?}");
    }

    #[test]
    fn cancelled_in_androids_question_asks_again_without_a_download() {
        let mut lab = Lab::new();
        lab.begin();
        lab.until(false, |_| false);
        lab.up.install();
        lab.fake.say("updateStatus", "cancelled\t");
        assert_eq!(lab.fault(), Fault::Cancelled);
        std::fs::remove_file(lab.files.path().join(apk_name("9.0.0"))).unwrap();
        lab.up.main();
        assert_eq!(lab.tick(false), Some(Act::Install));
        // The next start leaves nothing.
        lab.restart();
        assert_eq!(lab.tick(false), None);
        assert_eq!(lab.left(), [""; 0]);
    }

    #[test]
    fn mobile_data_asks_first_and_says_the_size() {
        let mut lab = Lab::new();
        lab.fake.metered.store(true, Ordering::SeqCst);
        lab.begin();
        lab.until(false, |s| matches!(s, Stage::Metered(_)));
        assert_eq!(*lab.up.stage(), Stage::Metered(Some(300_000)));
        let size = crate::model::size(300_000);
        assert!(lab.up.face().unwrap().title.contains(&size));
        assert_eq!(lab.left(), [""; 0], "nothing before the answer");
        lab.up.second();
        assert_eq!(*lab.up.stage(), Stage::Idle);
        lab.up.main();
        lab.until(false, |s| matches!(s, Stage::Metered(_)));
        lab.up.main();
        assert_eq!(lab.until(false, |_| false), Some(Act::Install));
    }

    #[test]
    fn the_permission_page_goes_on_by_itself_once_allowed() {
        let mut lab = Lab::new();
        lab.fake.say("updateAllowed", "0");
        lab.begin();
        lab.until(false, |s| *s == Stage::Permission);
        lab.up.main();
        assert_eq!(*lab.up.stage(), Stage::Allowing(0));
        lab.fake.away.store(true, Ordering::SeqCst);
        assert_eq!(lab.tick(false), None);
        // Back without it: what to do is said, and the button opens the page again.
        lab.fake.away.store(false, Ordering::SeqCst);
        lab.fake.starts.store(1, Ordering::SeqCst);
        assert_eq!(lab.tick(false), None);
        assert_eq!(*lab.up.stage(), Stage::NotAllowed);
        lab.up.main();
        assert_eq!(lab.fake.asked("updateAllow"), 2);
        // Back with it.
        lab.fake.starts.store(2, Ordering::SeqCst);
        lab.fake.say("updateAllowed", "1");
        assert_eq!(lab.tick(false), Some(Act::Install));
    }

    #[test]
    fn the_app_ended_on_the_permission_page_goes_on_at_its_next_start() {
        let mut lab = Lab::new();
        lab.fake.say("updateAllowed", "0");
        lab.begin();
        lab.until(false, |s| *s == Stage::Permission);
        lab.up.main();
        lab.restart();
        lab.fake.say("updateAllowed", "1");
        assert_eq!(lab.tick(false), Some(Act::Show));
        assert_eq!(lab.until(false, |_| false), Some(Act::Install));

        // Changed on the disk meanwhile: refused as damaged.
        let mut lab = Lab::new();
        lab.fake.say("updateAllowed", "0");
        lab.begin();
        lab.until(false, |s| *s == Stage::Permission);
        lab.up.main();
        let apk = lab.dir.path().join("updates").join(apk_name("9.0.0"));
        std::fs::write(&apk, b"something else").unwrap();
        lab.restart();
        lab.fake.say("updateAllowed", "1");
        assert_eq!(lab.tick(false), Some(Act::Show));
        assert_eq!(lab.fault(), Fault::Damaged);

        // Not allowed, or a day later: the file goes, nothing opens.
        for (allowed, later) in [("0", 10), ("1", 86_400)] {
            let mut lab = Lab::new();
            lab.fake.say("updateAllowed", "0");
            lab.begin();
            lab.until(false, |s| *s == Stage::Permission);
            lab.up.main();
            lab.restart();
            lab.fake.say("updateAllowed", allowed);
            lab.fake.now.fetch_add(later, Ordering::SeqCst);
            assert_eq!(lab.tick(false), None);
            assert_eq!(lab.left(), [""; 0]);
        }
    }

    #[test]
    fn running_downloads_are_waited_for_or_paused_and_go_on() {
        let mut lab = Lab::new();
        lab.begin();
        assert_eq!(lab.until(true, |s| *s == Stage::Running), None);
        lab.up.main();
        assert_eq!(*lab.up.stage(), Stage::Waiting);
        assert_eq!(lab.tick(true), None);
        // Finished while the app is away: Android's question waits for the person.
        lab.fake.away.store(true, Ordering::SeqCst);
        assert_eq!(lab.tick(false), None);
        lab.fake.away.store(false, Ordering::SeqCst);
        assert_eq!(lab.tick(false), Some(Act::Install));

        // Now: paused, installed, and resumed after a no.
        let mut lab = Lab::new();
        lab.begin();
        lab.until(true, |s| *s == Stage::Running);
        lab.up.second();
        assert_eq!(lab.tick(true), Some(Act::Pause));
        let what = Paused {
            ids: vec![3, 5],
            queues: vec!["Main download queue".into()],
        };
        lab.up.paused(what.clone());
        assert_eq!(lab.tick(false), Some(Act::Install));
        lab.up.install();
        lab.fake.say("updateStatus", "cancelled\t");
        lab.fault();
        assert_eq!(lab.tick(false), Some(Act::Resume(what.clone())));
        assert_eq!(lab.tick(false), None);

        // And after the update, in the new version.
        lab.up.paused(what.clone());
        lab.up.stage = Stage::Ready;
        lab.up.install();
        lab.restart();
        lab.fake.say("version", "9.0.0");
        assert_eq!(lab.tick(true), Some(Act::Updated("9.0.0".into())));
        assert_eq!(lab.tick(true), Some(Act::Resume(what)));
    }

    #[test]
    fn a_start_removes_what_an_update_left() {
        let mut lab = Lab::new();
        let dir = lab.dir.path().join("updates");
        std::fs::create_dir_all(&dir).unwrap();
        let apk = apk_name("9.0.0");
        for f in [
            apk.clone(),
            format!("{apk}.mdm.part"),
            "state.json.new".into(),
        ] {
            std::fs::write(dir.join(f), b"left").unwrap();
        }
        assert_eq!(lab.tick(false), None);
        assert_eq!(lab.left(), [""; 0]);
        assert_eq!(lab.fake.asked("updateAbandon"), 1, "Android's copy too");
    }

    #[test]
    fn a_skipped_version_is_not_said_again_but_the_next_is() {
        let mut lab = Lab::new();
        lab.tick(false);
        lab.up.set_test_feed("http://127.0.0.1:1/");
        lab.up.found(&release("9.0.0", &lab.site), true);
        lab.up.skip();
        assert_eq!(lab.up.notice(), None);
        lab.restart();
        lab.tick(false);
        lab.up.set_test_feed("http://127.0.0.1:1/");
        lab.up.found(&release("9.0.0", &lab.site), true);
        assert_eq!(lab.up.notice(), None);
        assert!(
            lab.up.offer().is_some(),
            "Check for updates still offers it"
        );
        lab.up.found(&release("9.0.1", &lab.site), true);
        assert_eq!(lab.up.notice(), Some("9.0.1"));
        lab.up.later();
        assert_eq!(lab.up.notice(), None);
    }

    #[test]
    fn a_copy_from_google_play_is_left_to_it_and_another_stores_is_said() {
        let mut lab = Lab::new();
        lab.fake
            .say("updateFacts", "com.android.vending\nGoogle Play\n1");
        lab.tick(false);
        lab.up.set_test_feed("http://127.0.0.1:1/");
        assert!(lab.up.from_play());
        assert!(!lab.up.found(&release("9.0.0", &lab.site), true));
        assert_eq!(lab.up.notice(), None);

        let mut lab = Lab::new();
        lab.fake.say("updateFacts", "org.fdroid.fdroid\nF-Droid\n1");
        lab.tick(false);
        lab.up.set_test_feed("http://127.0.0.1:1/");
        assert!(lab.up.found(&release("9.0.0", &lab.site), true));
        let lines = lab.up.face().unwrap().lines.join(" ");
        assert!(
            lines.contains("F-Droid") && lines.contains("GitHub"),
            "{lines}"
        );
    }

    #[test]
    fn cancel_stops_the_download_and_leaves_nothing() {
        let mut lab = Lab::new();
        let slow = format!("{}?rate=1K", apk_name("9.0.0"));
        lab.tick(false);
        lab.up.set_test_feed("http://127.0.0.1:1/");
        let mut r = release("9.0.0", &lab.site);
        r.assets[0].1 = format!("{}{slow}", lab.site);
        lab.up.found(&r, false);
        lab.up.main();
        lab.up.main();
        lab.until(false, |s| *s == Stage::Downloading);
        lab.tick(false);
        lab.wait_left(|files| !files.is_empty());
        lab.up.second();
        assert_eq!(*lab.up.stage(), Stage::Idle);
        lab.wait_left(|files| files.is_empty());
    }

    /// The Play edition's catalogs leave out the rows of the "updater" context (build.rs): every
    /// text of this updater is in it, but for those other pages of the app say too.
    #[test]
    fn the_updaters_own_texts_are_in_its_context() {
        let rows = include_str!("../../../../i18n/en.tsv");
        let plain: Vec<&str> = include_str!("selfupdate.rs")
            .split("mod tests {")
            .next()
            .unwrap()
            .split(" t(\"")
            .skip(1)
            .chain(
                include_str!("../phoneupdate.rs")
                    .split("i18n::t(")
                    .skip(1)
                    .map(|s| s.trim_start().trim_start_matches('"')),
            )
            .filter_map(|s| s.split('"').next())
            .collect();
        assert!(plain.len() > 10, "{plain:?}");
        for text in plain {
            let row = format!("\n\t{text}\t");
            let at = rows.find(&row).unwrap_or_else(|| panic!("no row: {text}"));
            let notes = rows[..at].rsplit("\n\t").next().unwrap_or("");
            assert!(
                !notes.contains("Android's updater"),
                "{text}: the updater's own, in the shared context"
            );
        }
    }
}
