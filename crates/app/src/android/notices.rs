//! The downloads' notifications on Android, kept up to date by a thread of their own.
//!
//! The window's `logic` runs only while eframe has a window to draw in, and Android takes it
//! away as soon as the app is in the background (another app in front, the screen off): the
//! downloads go on, on their own threads, but nothing that waits for a frame does. So the
//! notifications aren't told from a frame. The window lists what runs ([`publish`], each pass
//! it makes while it is in front), and this thread reads the downloads themselves once a
//! second, frame or no frame: how far each one is, its speed and time left, and which have
//! ended, for the service's notification and each download's own. With nothing running it
//! sleeps until the window lists something again.
//!
//! A notification's Stop and Stop All act here too ([`stop`], [`stop_all`]): they stop the
//! downloads at once, in the background as well, and the window takes them as the user's own
//! stops when it runs again ([`take_stops`]), so a queue doesn't start them again.

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::model::Speed;
use mdm_engine::download::State;

/// What the thread reads of a running download (a [`crate::model::Job`]; a test's stand-in).
pub trait Probe: Send + Sync {
    /// How it is now.
    fn look(&self) -> Seen;
    /// Stop it, as the window's Stop does (what came stays, to resume).
    fn stop(&self);
}

/// A download's state, size and bytes as [`Probe::look`] finds them.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub state: State,
    pub size: Option<u64>,
    pub downloaded: u64,
    /// The bytes its speed is measured by ([`crate::model::Job::arrived`]).
    pub arrived: Option<u64>,
    /// The finished file, when the job names it (a video's, whose name yt-dlp picks).
    pub file: Option<PathBuf>,
}

impl Probe for crate::model::Job {
    fn look(&self) -> Seen {
        let s = self.snapshot();
        Seen {
            state: s.state,
            size: s.size,
            downloaded: s.downloaded,
            arrived: self.arrived(s.downloaded),
            file: s.file,
        }
    }
    fn stop(&self) {
        self.cancel();
    }
}

/// A running download as the window lists it ([`publish`]).
pub struct Watch {
    pub id: u64,
    pub name: String,
    /// Where it is saved, for a finished one's Open.
    pub dest: PathBuf,
    pub job: Arc<dyn Probe>,
}

/// What the notifications say of the downloads, and where to say it: the Android app's
/// [`super::Host`] in the app, a test's record in the tests.
pub trait Teller: Send + Sync {
    /// The service's notification: how the downloads go, and its Stop All button's label.
    fn status(&self, line: &str, stop: &str);
    /// Each running download's notification and those just completed (JSON, [`notices_json`]).
    fn downloads(&self, json: &str);
    /// Nothing has run for a while: the service and its locks may go ([`super::Host::keep_awake`]
    /// with None), or come back (`Some`) when something runs again.
    fn awake(&self, reason: Option<&str>);
}

/// How often the notifications are told.
const EVERY: Duration = Duration::from_secs(1);
/// How long nothing must run before the service goes: a queue's next download starts within a
/// frame of the last one's end, and the service shouldn't go and come back between the two.
const IDLE_AFTER: Duration = Duration::from_secs(5);
/// A download the window no longer lists, but whose job doesn't say it has ended, is let go
/// after this long (the window ended it some way its job doesn't show).
const UNLISTED_FOR: Duration = Duration::from_secs(10);

struct Entry {
    watch: Watch,
    /// When the window stopped listing it (None: it is listed).
    unlisted: Option<Instant>,
    /// Its speed and time left, measured as the window measures them.
    speed: Speed,
}

#[derive(Default)]
struct Shared {
    entries: Vec<Entry>,
    /// The notifications' Stop All and Stops, for the window ([`take_stops`]).
    stop_all: bool,
    stops: Vec<u64>,
    /// The notifications' Resumes (a paused download's), for the window ([`take_resumes`]).
    resumes: Vec<u64>,
    /// The notifications' Cancels, for the window ([`take_cancels`]).
    cancels: Vec<u64>,
    /// Downloads cancelled from their notification: it goes (no Paused one with Resume).
    dismissed: Vec<u64>,
    /// Finished archives found damaged: their notification says so, never "complete".
    damaged: Vec<u64>,
    /// Why the window keeps the phone awake (its last [`super::keep_awake`]), and whether this
    /// thread let the service go meanwhile, nothing running.
    reason: Option<String>,
    idled: bool,
    /// The window has work for the background (a queue with downloads still to start): the
    /// service stays, even between two downloads.
    busy: bool,
}

/// The watched downloads and what the window and the notifications tell each other: one per
/// process ([`hub`]), a test's own in the tests.
#[derive(Default)]
struct Hub {
    shared: Mutex<Shared>,
    wake: Condvar,
}

/// The process's [`Hub`].
fn hub() -> &'static Hub {
    static HUB: OnceLock<Hub> = OnceLock::new();
    HUB.get_or_init(Hub::default)
}

fn same(a: &Arc<dyn Probe>, b: &Arc<dyn Probe>) -> bool {
    std::ptr::eq(Arc::as_ptr(a).cast::<()>(), Arc::as_ptr(b).cast::<()>())
}

impl Hub {
    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn publish(&self, list: Vec<Watch>) {
        let now = Instant::now();
        let mut s = self.lock();
        for e in &mut s.entries {
            if !list.iter().any(|w| same(&w.job, &e.watch.job)) {
                e.unlisted.get_or_insert(now);
            }
        }
        for w in list {
            if let Some(e) = s.entries.iter_mut().find(|e| same(&e.watch.job, &w.job)) {
                e.watch.name = w.name;
                e.watch.dest = w.dest;
                e.unlisted = None;
            } else {
                s.entries.push(Entry {
                    watch: w,
                    unlisted: None,
                    speed: Speed::new(now, None, 0),
                });
            }
        }
        let any = !s.entries.is_empty();
        drop(s);
        if any {
            self.wake.notify_all();
        }
    }

    fn note_reason(&self, reason: Option<&str>) {
        let mut s = self.lock();
        s.reason = reason.map(str::to_owned);
        s.idled = false;
    }

    fn stop(&self, id: u64) {
        let mut s = self.lock();
        for e in s.entries.iter().filter(|e| e.watch.id == id) {
            e.watch.job.stop();
        }
        s.stops.push(id);
    }

    fn stop_all(&self) {
        let mut s = self.lock();
        for e in &s.entries {
            e.watch.job.stop();
        }
        s.stop_all = true;
    }

    fn resume(&self, id: u64) {
        self.lock().resumes.push(id);
        self.wake.notify_all();
    }

    fn take_stops(&self) -> (bool, Vec<u64>) {
        let mut s = self.lock();
        (
            std::mem::take(&mut s.stop_all),
            std::mem::take(&mut s.stops),
        )
    }
}

/// The downloads running now, as the window sees them (called from its `logic`, while it is in
/// front). New ones are watched from now on; one no longer listed is watched until it ends.
pub fn publish(list: Vec<Watch>) {
    hub().publish(list);
}

/// Whether the app has work while nothing downloads (a running queue's next download): the
/// service isn't let go meanwhile.
pub fn set_busy(on: bool) {
    hub().lock().busy = on;
}

/// Why the window keeps the phone awake now (`super::keep_awake`): this thread gives it back
/// when something runs again after it let the service go.
pub fn note_reason(reason: Option<&str>) {
    hub().note_reason(reason);
}

/// A download's notification's Stop: it stops now, and the window takes it as the user's.
pub fn stop(id: u64) {
    hub().stop(id);
}

/// The service's notification's Stop All: every download stops now, and the window stops the
/// queues too when it runs again.
pub fn stop_all() {
    hub().stop_all();
}

/// The notifications' stops since the last call: Stop All, and each download's Stop.
pub fn take_stops() -> (bool, Vec<u64>) {
    hub().take_stops()
}

/// A paused download's notification's Resume: the window resumes it ([`take_resumes`]).
pub fn resume(id: u64) {
    hub().resume(id);
}

/// A download's notification's Cancel: it stops now, and the window cancels it (its partial
/// data goes, as the download page's Cancel does).
pub fn cancel(id: u64) {
    let hub = hub();
    let mut s = hub.lock();
    for e in s.entries.iter().filter(|e| e.watch.id == id) {
        e.watch.job.stop();
    }
    s.cancels.push(id);
    s.dismissed.push(id);
    drop(s);
    hub.wake.notify_all();
}

/// The notifications' Cancels since the last call.
pub fn take_cancels() -> Vec<u64> {
    std::mem::take(&mut hub().lock().cancels)
}

/// Whether a notification's Resume waits for the window.
pub fn resumes_waiting() -> bool {
    let s = hub().lock();
    !s.resumes.is_empty() || !s.cancels.is_empty()
}

/// The notifications' Resumes since the last call.
pub fn take_resumes() -> Vec<u64> {
    std::mem::take(&mut hub().lock().resumes)
}

/// Downloads taken off the list: their notifications (a finished one's, a paused one's) go too.
pub fn forget(ids: &[u64]) {
    if ids.is_empty() {
        return;
    }
    if let Some(h) = super::host() {
        h.downloads(&serde_json::json!({ "gone": ids }).to_string());
    }
}

/// A finished archive whose test found it damaged: its "Download complete" becomes a
/// "Damaged" notification (it isn't a success).
pub fn damaged(id: u64, name: &str) {
    hub().lock().damaged.push(id);
    if let Some(h) = super::host() {
        h.downloads(
            &serde_json::json!({
                "damaged": [{ "id": id, "name": name }],
                // i18n: a notification's title: a finished archive whose test found damaged files
                "damaged_title": crate::i18n::t("Damaged download"),
            })
            .to_string(),
        );
    }
}

/// Start the thread (once): it tells `teller` until the process ends, asleep while nothing
/// runs.
pub fn start(teller: Arc<dyn Teller>) {
    static STARTED: OnceLock<()> = OnceLock::new();
    if STARTED.set(()).is_err() {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("notifications".into())
        .spawn(move || {
            let mut ticker = Ticker::default();
            loop {
                {
                    let hub = hub();
                    let mut s = hub.lock();
                    // Nothing to watch, and the notifications already say so: asleep.
                    while s.entries.is_empty() && ticker.quiet {
                        s = hub
                            .wake
                            .wait(s)
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                    }
                }
                ticker.tick(hub(), teller.as_ref(), Instant::now());
                std::thread::sleep(EVERY);
            }
        });
    if let Err(e) = spawned {
        tracing::warn!("the notifications' thread didn't start: {e}");
    }
}

/// What the thread last told, to tell only what changed.
#[derive(Default)]
struct Ticker {
    line: Option<String>,
    json: Option<String>,
    /// Since when nothing runs.
    idle_since: Option<Instant>,
    /// Nothing runs and every notification says so.
    quiet: bool,
}

/// A running download's notification, or a completed one's.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Notice {
    pub id: u64,
    pub name: String,
    /// How far it is (0 to 100), when its size is known.
    pub percent: Option<u8>,
    /// Its figures: "45%  ·  1.25 MB/sec  ·  2 min"; a completed one's size.
    pub line: String,
    /// The file, for a completed one's Open.
    pub path: String,
}

/// Whether a download has ended (or is ending: stopped, its last bytes being saved).
fn ended(state: State) -> bool {
    matches!(
        state,
        State::Done | State::Failed | State::Cancelled | State::Stopping
    )
}

impl Ticker {
    /// Read every download, and tell what changed.
    fn tick(&mut self, hub: &Hub, teller: &dyn Teller, now: Instant) {
        // Read outside the lock: a job's look takes its own.
        let jobs: Vec<(Arc<dyn Probe>, Option<Instant>)> = hub
            .lock()
            .entries
            .iter()
            .map(|e| (e.watch.job.clone(), e.unlisted))
            .collect();
        let seen: Vec<Seen> = jobs.iter().map(|(j, _)| j.look()).collect();
        let mut s = hub.lock();
        let mut running = Vec::new();
        let mut done = Vec::new();
        let mut failed = Vec::new();
        let mut paused = Vec::new();
        let mut total = 0.0;
        let mut keep = Vec::with_capacity(s.entries.len());
        for mut e in std::mem::take(&mut s.entries) {
            // Matched by its job: one listed meanwhile is read next time.
            let Some(look) = jobs
                .iter()
                .position(|(j, _)| same(j, &e.watch.job))
                .map(|k| &seen[k])
            else {
                keep.push(e);
                continue;
            };
            if ended(look.state) {
                // Failed: said (a failure is never silent), with what the download is.
                if look.state == State::Failed {
                    failed.push(Notice {
                        id: e.watch.id,
                        name: e.watch.name.clone(),
                        percent: None,
                        line: String::new(),
                        path: String::new(),
                    });
                }
                // Paused (by its notification, the app or a queue): its notification stays,
                // with Resume, as one notification per download.
                if look.state == State::Cancelled && s.dismissed.contains(&e.watch.id) {
                    s.dismissed.retain(|d| *d != e.watch.id);
                } else if look.state == State::Cancelled {
                    let frac = look
                        .size
                        .filter(|t| *t > 0)
                        .map(|t| (look.downloaded as f64 / t as f64).clamp(0.0, 1.0));
                    paused.push(Notice {
                        id: e.watch.id,
                        name: e.watch.name.clone(),
                        percent: frac.map(|f| (f * 100.0).floor() as u8),
                        line: frac.map(|f| crate::i18n::percent(f, 0)).unwrap_or_default(),
                        path: String::new(),
                    });
                }
                if look.state == State::Done && !s.damaged.contains(&e.watch.id) {
                    done.push(Notice {
                        id: e.watch.id,
                        name: e.watch.name.clone(),
                        percent: Some(100),
                        line: crate::model::size(look.size.unwrap_or(look.downloaded)),
                        path: look
                            .file
                            .clone()
                            .unwrap_or_else(|| e.watch.dest.clone())
                            .display()
                            .to_string(),
                    });
                }
                continue;
            }
            if e.unlisted
                .is_some_and(|t| now.duration_since(t) >= UNLISTED_FOR)
            {
                continue;
            }
            e.speed.read(now, look.arrived, look.downloaded);
            total += e.speed.shown();
            running.push(running_notice(&e.watch, look, &e.speed));
            keep.push(e);
        }
        s.entries = keep;
        // Nothing running for a while: the service goes; something running again after that,
        // it comes back.
        let reason = s.reason.clone();
        // Asleep only once the service may go too: let go here, or by the window.
        let settled = |s: &Shared| (s.idled || s.reason.is_none()) && !s.busy;
        let mut quiet = false;
        if running.is_empty() {
            let since = *self.idle_since.get_or_insert(now);
            if !s.idled && !s.busy && reason.is_some() && now.duration_since(since) >= IDLE_AFTER {
                s.idled = true;
                drop(s);
                teller.awake(None);
                quiet = true;
            } else {
                quiet = settled(&s);
                drop(s);
            }
        } else {
            self.idle_since = None;
            if std::mem::take(&mut s.idled)
                && let Some(why) = &reason
            {
                drop(s);
                teller.awake(Some(why));
            } else {
                drop(s);
            }
        }
        let line = (!running.is_empty()).then(|| status_line(running.len(), total));
        if let Some(l) = &line
            && self.line.as_ref() != Some(l)
        {
            teller.status(l, crate::i18n::t("Pause all"));
        }
        self.line = line;
        let json = notices_json(&running, &done, &failed, &paused);
        if self.json.as_ref() != Some(&json) {
            teller.downloads(&json);
            self.json = Some(json);
        }
        self.quiet = quiet && done.is_empty() && failed.is_empty() && paused.is_empty();
    }
}

fn running_notice(w: &Watch, look: &Seen, speed: &Speed) -> Notice {
    let frac = look
        .size
        .filter(|t| *t > 0)
        .map(|t| (look.downloaded as f64 / t as f64).clamp(0.0, 1.0));
    let mut parts = Vec::new();
    if let Some(f) = frac {
        parts.push(crate::i18n::percent(f, 0));
    }
    if speed.shown() > 0.5 {
        parts.push(crate::app::phone::phone_rate(speed.shown()));
        if let Some(left) = look.size.and_then(|t| speed.seconds_left(t)) {
            parts.push(crate::model::phone_time(left));
        }
    }
    Notice {
        id: w.id,
        name: w.name.clone(),
        percent: frac.map(|f| (f * 100.0).floor() as u8),
        line: parts.join(" · "),
        path: w.dest.display().to_string(),
    }
}

/// "2 downloading, 1.25 MB/sec": the service's notification, as the window's status strip says
/// it (`App::activity`).
fn status_line(count: usize, speed: f64) -> String {
    crate::i18n::fmt(
        crate::i18n::t("{count}, {speed}"),
        &[
            (
                "count",
                &crate::i18n::tn(count as u64, "{n} downloading", "{n} downloading"),
            ),
            ("speed", &crate::app::phone::phone_rate(speed)),
        ],
    )
}

/// What `Platform.call("downloads")` takes (android/…/Notices.kt): the running downloads, those
/// just completed, and the words their notifications need, in the app's language.
pub fn notices_json(
    running: &[Notice],
    done: &[Notice],
    failed: &[Notice],
    paused: &[Notice],
) -> String {
    serde_json::json!({
        "running": running,
        "done": done,
        "failed": failed,
        "paused": paused,
        "complete": crate::i18n::t("Download complete"),
        // Several completed at once (a batch, a queue): one notification over theirs, heard
        // once (#2481); its title.
        "complete_many": super::completed_together(done.len() as u64),
        "open": crate::i18n::t("Open"),
        // The app's own words: Pause (what comes stays, to resume), as its rows say it.
        "stop": crate::i18n::t("Pause"),
        "resume": crate::i18n::t("Resume"),
        "cancel": crate::i18n::t("Cancel"),
        "paused_title": crate::i18n::t("Paused"),
        // i18n: a notification's title: a download that failed (its name under it)
        "failed_title": crate::i18n::t("Download failed"),
        // i18n: a failed download's notification: a tap opens the app, where Retry is
        "retry_hint": crate::i18n::t("Tap to open it and try again"),
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

    /// A download as a test drives it.
    struct Fake {
        bytes: AtomicU64,
        /// A torrent's bytes that arrived, its `bytes` being its checked pieces'.
        arrived: Option<AtomicU64>,
        size: Option<u64>,
        done: AtomicBool,
        stopped: AtomicBool,
    }

    impl Fake {
        fn new(size: Option<u64>) -> Arc<Fake> {
            Fake::made(size, None)
        }

        fn torrent(size: u64) -> Arc<Fake> {
            Fake::made(Some(size), Some(AtomicU64::new(0)))
        }

        fn made(size: Option<u64>, arrived: Option<AtomicU64>) -> Arc<Fake> {
            Arc::new(Fake {
                bytes: AtomicU64::new(0),
                arrived,
                size,
                done: AtomicBool::new(false),
                stopped: AtomicBool::new(false),
            })
        }
    }

    impl Probe for Fake {
        fn look(&self) -> Seen {
            let state = if self.stopped.load(Ordering::SeqCst) {
                State::Cancelled
            } else if self.done.load(Ordering::SeqCst) {
                State::Done
            } else {
                State::Downloading
            };
            let bytes = self.arrived.as_ref().unwrap_or(&self.bytes);
            Seen {
                state,
                size: self.size,
                downloaded: self.bytes.load(Ordering::SeqCst),
                arrived: Some(bytes.load(Ordering::SeqCst)),
                file: None,
            }
        }
        fn stop(&self) {
            self.stopped.store(true, Ordering::SeqCst);
        }
    }

    #[derive(Default)]
    struct Told(Mutex<Vec<String>>);

    impl Teller for Told {
        fn status(&self, line: &str, _stop: &str) {
            self.0.lock().unwrap().push(format!("status {line}"));
        }
        fn downloads(&self, json: &str) {
            self.0.lock().unwrap().push(format!("downloads {json}"));
        }
        fn awake(&self, reason: Option<&str>) {
            self.0.lock().unwrap().push(format!("awake {reason:?}"));
        }
    }

    fn watch(id: u64, job: &Arc<Fake>) -> Watch {
        Watch {
            id,
            name: format!("file{id}.bin"),
            dest: PathBuf::from(format!("/sdcard/Download/file{id}.bin")),
            job: job.clone(),
        }
    }

    /// The whole life of two downloads with no window drawing (the app in the background):
    /// told each second from the jobs alone, one stopped from its notification, the other
    /// completed with its Open, then the service let go and asleep.
    #[test]
    fn notifications_follow_the_jobs_without_frames() {
        let hub = Hub::default();
        let told = Told::default();
        let mut t = Ticker::default();
        let a = Fake::new(Some(1000));
        let b = Fake::new(None);
        hub.note_reason(Some("downloading"));
        hub.publish(vec![watch(1, &a), watch(2, &b)]);
        let t0 = Instant::now();
        t.tick(&hub, &told, t0);
        a.bytes.store(500, Ordering::SeqCst);
        b.bytes.store(100, Ordering::SeqCst);
        t.tick(&hub, &told, t0 + Duration::from_secs(1));
        let said = told.0.lock().unwrap().join("\n");
        assert!(said.contains("status 2 downloading"), "{said}");
        assert!(said.contains("\"percent\":50"), "{said}");
        assert!(said.contains("\"percent\":null"), "{said}");

        // Stop from download 2's notification: its job stops at once, the window is told.
        hub.stop(2);
        assert!(b.stopped.load(Ordering::SeqCst));
        assert_eq!(hub.take_stops(), (false, vec![2]));
        a.bytes.store(1000, Ordering::SeqCst);
        a.done.store(true, Ordering::SeqCst);
        told.0.lock().unwrap().clear();
        t.tick(&hub, &told, t0 + Duration::from_secs(2));
        let said = told.0.lock().unwrap().join("\n");
        assert!(said.contains("\"done\":[{\"id\":1"), "{said}");
        assert!(said.contains("file1.bin"), "{said}");
        assert!(hub.lock().entries.is_empty());

        // Nothing runs: after a while the service goes, and the thread goes quiet.
        told.0.lock().unwrap().clear();
        t.tick(&hub, &told, t0 + Duration::from_secs(3));
        t.tick(&hub, &told, t0 + Duration::from_secs(9));
        let said = told.0.lock().unwrap().join("\n");
        assert!(said.contains("awake None"), "{said}");
        assert!(t.quiet);

        // Something runs again: the service comes back with the window's reason.
        let c = Fake::new(Some(10));
        hub.publish(vec![watch(3, &c)]);
        told.0.lock().unwrap().clear();
        t.tick(&hub, &told, t0 + Duration::from_secs(10));
        let said = told.0.lock().unwrap().join("\n");
        assert!(said.contains("awake Some(\"downloading\")"), "{said}");
        hub.stop_all();
        assert!(c.stopped.load(Ordering::SeqCst));
        assert_eq!(hub.take_stops(), (true, vec![]));
        t.tick(&hub, &told, t0 + Duration::from_secs(11));
        assert!(hub.lock().entries.is_empty());
    }

    #[test]
    fn a_download_with_no_bytes_for_a_while_shows_no_speed() {
        let (hub, told, mut t) = (Hub::default(), Told::default(), Ticker::default());
        let job = Fake::new(Some(100 << 20));
        hub.publish(vec![watch(9, &job)]);
        let t0 = Instant::now();
        t.tick(&hub, &told, t0);
        job.bytes.store(1 << 20, Ordering::SeqCst);
        t.tick(&hub, &told, t0 + Duration::from_secs(1));
        assert!(hub.lock().entries[0].speed.shown() > 0.0);
        t.tick(&hub, &told, t0 + Duration::from_secs(7));
        assert_eq!(hub.lock().entries[0].speed.shown(), 0.0);
    }

    /// A torrent's notification says the speed its bytes arrive at while its first piece isn't
    /// done (#3670), with 0 % downloaded, and the time left at that speed.
    #[test]
    fn a_torrents_speed_shows_before_its_piece_is_done() {
        let (hub, told, mut t) = (Hub::default(), Told::default(), Ticker::default());
        let job = Fake::torrent(100 << 20);
        hub.publish(vec![watch(9, &job)]);
        let t0 = Instant::now();
        for s in 0..=10u64 {
            let arrived = job.arrived.as_ref().expect("a torrent's");
            arrived.store(s << 20, Ordering::SeqCst);
            t.tick(&hub, &told, t0 + Duration::from_secs(s));
            let shown = hub.lock().entries[0].speed.shown();
            let real = if s == 0 { 0.0 } else { f64::from(1 << 20) };
            assert!((shown - real).abs() < 1.0, "{shown} after {s} s");
        }
        let left = hub.lock().entries[0].speed.seconds_left(100 << 20);
        assert!((left.unwrap() - 90.0).abs() < 0.1, "{left:?}");
        let said = told.0.lock().unwrap().join("\n");
        assert!(said.contains("\"percent\":0"), "{said}");
    }
}
