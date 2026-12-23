//! Pop-ups that wait (#1773): while a full-screen game or app, a presentation or a full-screen
//! video is on, or the screen is locked, the windows MDM would put forward by itself (Download
//! complete, Downloads complete, a new version, the download limit's warning, an archive's
//! test or password, the browser extension's offer, a link copied to the clipboard) wait, and
//! show when the user is back, one after the other in the order they came. The downloads
//! themselves go on as usual; only their windows wait. The crash report's window, in a process
//! of its own (crashui.rs), waits the same way.
//!
//! What answers the user's own action on this computer is never held: a link clicked in the
//! browser opens its Download File Info (or Download video, Link grabber, Add torrent) at once,
//! as does every window opened from MDM's menus. Nor is the Turn off countdown: it warns that
//! the computer is about to turn off, and its Cancel must stay within reach.
//!
//! Where the system can't tell (an unknown answer, a desktop without the state, macOS), nothing
//! waits: the windows show as they did before. Options → Downloads turns it off.
//!
//! The window's thread never waits for the answer: Windows' shell gives it, and a Windows Explorer
//! that doesn't answer held every frame for 7 s. The shell is asked beside the window ([`Question`]);
//! a window due before the answer waits for it, [`PATIENCE`] at most.

use std::collections::HashSet;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Why pop-ups wait now, as the system tells. A game and presentation mode are Windows' own
/// states; macOS tells none ([`system`]).
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Busy {
    /// A full-screen app or video is in front (Windows: `QUNS_BUSY`; X11: the active window is
    /// full screen).
    FullScreen,
    /// A full-screen Direct3D game (`QUNS_RUNNING_D3D_FULL_SCREEN`).
    Game,
    /// Windows' presentation mode (`QUNS_PRESENTATION_MODE`).
    Presentation,
    /// The session is locked, its screen saver shows, or another user's session is in front.
    Away,
}

impl Busy {
    /// For the log.
    pub fn says(self) -> &'static str {
        match self {
            Busy::FullScreen => "a full-screen app",
            Busy::Game => "a full-screen game",
            Busy::Presentation => "presentation mode",
            Busy::Away => "the locked screen",
        }
    }
}

/// What the system says when asked whether pop-ups should wait.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Says {
    /// They wait, and why.
    Busy(Busy),
    /// They show: the user is free, or the system can't tell.
    Free,
    /// No answer yet: ask again in a moment ([`ASK_AGAIN`]). Never for longer than [`PATIENCE`].
    NotYet,
}

impl From<Option<Busy>> for Says {
    fn from(busy: Option<Busy>) -> Self {
        busy.map_or(Says::Free, Says::Busy)
    }
}

/// A window that can wait: what it is, unique among those open at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PopUp {
    /// Download complete, for a download (its id).
    Complete(u64),
    /// Downloads complete, for a group (its id).
    Summary(u64),
    /// The automatic update check found a new version.
    Update,
    /// Scheduler → Download limits: the limit is reached, downloads stopped.
    LimitReached,
    /// Test archive's outcome, when it found no damage.
    ArchiveTested,
    /// A damaged archive.
    ArchiveDamaged,
    /// An archive asks for its password.
    ArchivePassword,
    /// An archive needs 7-Zip.
    SevenZip,
    /// The browser extension's offer, once per start.
    Extension,
    /// The start's check found something MDM needs missing (startcheck.rs).
    StartCheck,
    /// A link copied to the clipboard (its number): its Download File Info.
    CopiedLink(u64),
}

/// How often the system is asked again while something waits (and at most, while nothing does).
pub const LOOK_EVERY: Duration = Duration::from_secs(1);
/// How long the user must have been back before the windows show: a game's loading screen or
/// an Alt+Tab past the desktop is not "back".
pub const SETTLE: Duration = Duration::from_secs(1);
/// The time between two windows shown in a row, so that each comes up after (above) the one
/// before it, in the order they came.
pub const STEP: Duration = Duration::from_millis(250);

/// How long a window that is due waits for the system's answer; then the system can't tell.
/// Explorer answers within milliseconds when it is well.
#[cfg_attr(not(windows), allow(dead_code))]
pub const PATIENCE: Duration = Duration::from_secs(1);
/// How soon the system is asked again after [`Says::NotYet`].
pub const ASK_AGAIN: Duration = Duration::from_millis(20);
/// An answer this young is passed on without a new question. Shorter than [`LOOK_EVERY`]: each look
/// asks.
#[cfg_attr(not(windows), allow(dead_code))]
const RECENT: Duration = Duration::from_millis(500);
/// While a new question stays open, the last answer counts this long. An answer that took this long
/// is none: Windows gives up on a silent Explorer after 7 s and then says "busy", without an error.
#[cfg_attr(not(windows), allow(dead_code))]
const FRESH: Duration = Duration::from_secs(5);

/// A question that can take seconds, asked on a thread of its own, one at a time: the window's
/// thread reads what is known ([`Question::look`]) and never waits.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Question<F> {
    ask: F,
    asked: Mutex<Asked>,
}

/// What [`Question`] knows.
#[cfg_attr(not(windows), allow(dead_code))]
struct Asked {
    /// Wakes the asking thread for one question (none: not started yet).
    thread: Option<Sender<()>>,
    /// Since when the question under way waits for its answer.
    open: Option<Instant>,
    /// The last answer, and when it came.
    answer: Option<(Option<Busy>, Instant)>,
    /// The log says that the system doesn't answer.
    told: bool,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl<F> Question<F> {
    pub const fn new(ask: F) -> Self {
        Question {
            ask,
            asked: Mutex::new(Asked {
                thread: None,
                open: None,
                answer: None,
                told: false,
            }),
        }
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
impl<F: Fn() -> Option<Busy> + Send + Sync + 'static> Question<F> {
    /// What is known now. Asks if the last answer isn't recent and no question is open. Never waits.
    pub fn look(&'static self, now: Instant) -> Says {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        let last = |asked: &Asked, within: Duration| {
            asked
                .answer
                .filter(|(_, at)| now.saturating_duration_since(*at) < within)
                .map(|(busy, _)| Says::from(busy))
        };
        if let Some(says) = last(&asked, RECENT) {
            return says;
        }
        if asked.open.is_none() {
            self.put(&mut asked, now);
        }
        if asked
            .open
            .is_some_and(|since| now.saturating_duration_since(since) < PATIENCE)
        {
            return Says::NotYet;
        }
        if !asked.told {
            asked.told = true;
            tracing::info!("pop-ups: the system doesn't say whether they should wait");
        }
        last(&asked, FRESH).unwrap_or(Says::Free)
    }

    /// Have the thread ask, started at the first question.
    fn put(&'static self, asked: &mut Asked, now: Instant) {
        if asked.thread.is_none() {
            let (wake, questions) = channel::<()>();
            let spawned = std::thread::Builder::new()
                .name("pop-ups-wait".into())
                .spawn(move || {
                    for () in questions {
                        let since = Instant::now();
                        let busy = (self.ask)();
                        self.answered(busy, since.elapsed());
                    }
                });
            match spawned {
                Ok(_) => asked.thread = Some(wake),
                Err(e) => tracing::warn!("pop-ups: no thread to ask the system on ({e})"),
            }
        }
        if let Some(thread) = &asked.thread
            && thread.send(()).is_ok()
        {
            asked.open = Some(now);
        }
    }

    fn answered(&self, busy: Option<Busy>, took: Duration) {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.open = None;
        if took < FRESH {
            asked.answer = Some((busy, Instant::now()));
            if std::mem::take(&mut asked.told) {
                tracing::info!("pop-ups: the system answers again");
            }
        }
    }
}

/// The windows waiting, those let through, and what the system said last.
#[derive(Debug)]
pub struct Hold {
    /// Options → Downloads → "Don't show pop-ups while a full-screen app or presentation is
    /// running". Off: everything shows at once, as before.
    pub on: bool,
    busy: Option<Busy>,
    looked: Option<Instant>,
    /// The system hasn't answered this look yet: when it was last tried.
    unanswered: Option<Instant>,
    /// A window due in this pass waits for that answer, not in line yet.
    due: bool,
    /// Since when the system has said the user is back (none: busy, or not looked yet).
    free_since: Option<Instant>,
    /// Waiting, in the order they came.
    waiting: Vec<PopUp>,
    /// Let through, and still asked for (open).
    shown: HashSet<PopUp>,
    /// Asked for in this pass (the others are gone: closed, or their download deleted).
    asked: HashSet<PopUp>,
    /// When the last waiting window was let through.
    stepped: Option<Instant>,
    /// What the last log line said: the windows began to wait (and why).
    told: Option<Busy>,
}

impl Default for Hold {
    fn default() -> Self {
        Hold {
            on: true,
            busy: None,
            looked: None,
            unanswered: None,
            due: false,
            free_since: None,
            waiting: Vec::new(),
            shown: HashSet::new(),
            asked: HashSet::new(),
            stepped: None,
            told: None,
        }
    }
}

impl Hold {
    /// Waiting while `on` (the setting).
    pub fn new(on: bool) -> Self {
        Hold {
            on,
            ..Default::default()
        }
    }

    /// The start of a pass that may show pop-ups: the system is asked (`ask`, at most every
    /// [`LOOK_EVERY`]) why they should wait, if they should. With no answer yet, the next pass asks
    /// again, and no further window shows until there is one.
    pub fn begin(&mut self, now: Instant, ask: impl FnOnce() -> Says) {
        self.asked.clear();
        self.due = false;
        if !self.on {
            self.busy = None;
            self.free_since = None;
            self.unanswered = None;
            return;
        }
        if self
            .looked
            .is_none_or(|t| now.saturating_duration_since(t) >= LOOK_EVERY)
        {
            let busy = match ask() {
                Says::Busy(why) => Some(why),
                Says::Free => None,
                Says::NotYet => {
                    self.unanswered = Some(now);
                    return;
                }
            };
            self.unanswered = None;
            self.looked = Some(now);
            if busy.is_some() {
                self.free_since = None;
            } else if self.busy.is_some() || self.free_since.is_none() {
                self.free_since = Some(now);
            }
            self.busy = busy;
        }
    }

    /// Whether the window `p` may show now. Asked in every pass while it would be open: one no
    /// longer asked for is gone. A new one waits while the user is busy, or behind the ones
    /// already waiting; those are let through one by one ([`STEP`]) once the user has been back
    /// for [`SETTLE`]. One already shown stays.
    pub fn lets(&mut self, p: PopUp, now: Instant) -> bool {
        self.asked.insert(p);
        if !self.on || self.shown.contains(&p) {
            self.waiting.retain(|w| *w != p);
            self.shown.insert(p);
            return true;
        }
        if !self.waiting.contains(&p) {
            if self.unanswered.is_some() && self.waiting.is_empty() {
                self.due = true;
                return false;
            }
            if self.busy.is_none() && self.waiting.is_empty() {
                self.shown.insert(p);
                return true;
            }
            self.waiting.push(p);
            if let Some(why) = self.busy
                && self.told != Some(why)
            {
                self.told = Some(why);
                tracing::info!("pop-ups wait: {} is on", why.says());
            }
            return false;
        }
        if self.waiting.first() != Some(&p) || !self.back(now) {
            return false;
        }
        if self
            .stepped
            .is_some_and(|t| now.saturating_duration_since(t) < STEP)
        {
            return false;
        }
        if let Some(why) = self.told.take() {
            tracing::info!(
                "pop-ups shown: {} is over, {} waited",
                why.says(),
                self.waiting.len()
            );
        }
        self.waiting.remove(0);
        self.stepped = Some(now);
        self.shown.insert(p);
        true
    }

    /// The end of the pass: windows no longer asked for leave both lists.
    pub fn end(&mut self) {
        let asked = &self.asked;
        self.shown.retain(|p| asked.contains(p));
        self.waiting.retain(|p| asked.contains(p));
    }

    /// The user is busy now (as last asked): new pop-ups wait.
    pub fn busy(&self) -> Option<Busy> {
        if self.on { self.busy } else { None }
    }

    /// Whether `p` is waiting.
    pub fn is_waiting(&self, p: &PopUp) -> bool {
        self.waiting.contains(p)
    }

    /// How many windows wait (the tray icon's tip says so).
    pub fn waiting(&self) -> usize {
        if self.on { self.waiting.len() } else { 0 }
    }

    /// Back long enough for the waiting windows to show.
    fn back(&self, now: Instant) -> bool {
        self.busy.is_none()
            && self.unanswered.is_none()
            && self
                .free_since
                .is_some_and(|t| now.saturating_duration_since(t) >= SETTLE)
    }

    /// When the next pass that may show pop-ups is due, while windows wait (none: nothing
    /// waits, the passes come as they do): the next look at the system while the user is busy or
    /// the system hasn't answered, the next window's turn once back.
    pub fn next_pass(&self, now: Instant) -> Option<Duration> {
        if self.waiting() == 0 && !self.due {
            return None;
        }
        let after = |t: Option<Instant>, wait: Duration| {
            t.map_or(Duration::ZERO, |t| {
                wait.saturating_sub(now.saturating_duration_since(t))
            })
        };
        Some(if self.unanswered.is_some() {
            after(self.unanswered, ASK_AGAIN)
        } else if self.busy.is_some() {
            after(self.looked, LOOK_EVERY)
        } else if !self.back(now) {
            after(self.free_since, SETTLE).max(after(self.looked, LOOK_EVERY))
        } else {
            after(self.stepped, STEP)
        })
    }
}

/// Why pop-ups should wait now, as the system tells (none: they show; also where it can't tell).
/// Never waits for the answer. Off-screen test runs never hold a window: they are drawn for
/// screenshots and tests, whatever the computer they run on shows (MDM_TEST_HOLD=1 asks all the
/// same: tools/lab/tray/tray_shell.py).
pub fn system() -> Says {
    if crate::offscreen() && std::env::var_os("MDM_TEST_HOLD").is_none_or(|v| v != "1") {
        return Says::Free;
    }
    #[cfg(windows)]
    return crate::win32::pop_ups_wait();
    #[cfg(target_os = "linux")]
    return crate::unix::pop_ups_wait().into();
    // macOS: no public call tells whether another program is full screen or presenting. It needs
    // none for those: a full-screen app has a Space of its own, and MDM's windows (none of which
    // joins every Space) open on the desktop's, never over it; the locked screen covers every
    // window. So they already wait there, and are where they were when the user goes back.
    #[cfg(not(any(windows, target_os = "linux")))]
    Says::Free
}

/// [`system`], its answer waited for ([`PATIENCE`] at most). For a program with no window yet (the
/// crash report's), never for a window's thread.
pub fn system_waited() -> Option<Busy> {
    loop {
        match system() {
            Says::Busy(why) => return Some(why),
            Says::Free => return None,
            Says::NotYet => std::thread::sleep(ASK_AGAIN),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    /// One pass: the system says `busy`, the windows `asked` ask to show; those let through.
    fn pass(h: &mut Hold, now: Instant, busy: Option<Busy>, asked: &[PopUp]) -> Vec<PopUp> {
        h.begin(now, || busy.into());
        let out = asked.iter().copied().filter(|p| h.lets(*p, now)).collect();
        h.end();
        out
    }

    #[test]
    fn nothing_waits_while_the_user_is_free_or_the_system_cannot_tell() {
        let t0 = Instant::now();
        let mut h = Hold::default();
        let one = PopUp::Complete(1);
        assert_eq!(pass(&mut h, t0, None, &[one]), [one]);
        assert_eq!(h.waiting(), 0);
        assert_eq!(h.next_pass(t0), None);
    }

    #[test]
    fn a_window_waits_while_busy_and_shows_once_back_for_a_moment() {
        let t0 = Instant::now();
        let mut h = Hold::default();
        let one = PopUp::Complete(1);
        let game = Some(Busy::Game);
        assert!(pass(&mut h, t0, game, &[one]).is_empty());
        assert!(h.is_waiting(&one));
        assert_eq!(h.next_pass(t0), Some(LOOK_EVERY));
        // Still in the game a second later.
        assert!(pass(&mut h, at(t0, 1000), game, &[one]).is_empty());
        // Back: not at once (a loading screen, an Alt+Tab), after SETTLE.
        assert!(pass(&mut h, at(t0, 2000), None, &[one]).is_empty());
        assert_eq!(h.next_pass(at(t0, 2000)), Some(SETTLE));
        assert_eq!(pass(&mut h, at(t0, 3000), None, &[one]), [one]);
        // Shown, it stays shown, even if a game starts again.
        assert_eq!(pass(&mut h, at(t0, 4000), game, &[one]), [one]);
        assert_eq!(h.waiting(), 0);
    }

    #[test]
    fn waiting_windows_show_one_by_one_in_the_order_they_came() {
        let t0 = Instant::now();
        let mut h = Hold::default();
        let (a, b, c) = (PopUp::Update, PopUp::Complete(7), PopUp::Summary(3));
        let busy = Some(Busy::FullScreen);
        // They come in this order, a pass apart; each pass asks them in code order (c, b, a).
        pass(&mut h, t0, busy, &[a]);
        pass(&mut h, at(t0, 100), busy, &[b, a]);
        pass(&mut h, at(t0, 200), busy, &[c, b, a]);
        assert_eq!(h.waiting(), 3);
        let all = [c, b, a];
        pass(&mut h, at(t0, 1000), None, &all);
        let mut shown = Vec::new();
        let mut now = 2000;
        while shown.len() < 3 && now < 5000 {
            // Each window once, as it comes up (one shown stays let through).
            for p in pass(&mut h, at(t0, now), None, &all) {
                if !shown.contains(&p) {
                    shown.push(p);
                }
            }
            now += 50;
        }
        assert_eq!(shown, [a, b, c]);
    }

    #[test]
    fn a_new_window_waits_behind_those_already_waiting() {
        let t0 = Instant::now();
        let mut h = Hold::default();
        let (a, b) = (PopUp::Complete(1), PopUp::Complete(2));
        pass(&mut h, t0, Some(Busy::Away), &[a]);
        pass(&mut h, at(t0, 1000), None, &[a]);
        // Back, but before SETTLE: b comes and goes behind a.
        assert!(pass(&mut h, at(t0, 1500), None, &[b, a]).is_empty());
        assert_eq!(pass(&mut h, at(t0, 2000), None, &[b, a]), [a]);
        // a stays up; b's turn comes a STEP later.
        assert_eq!(pass(&mut h, at(t0, 2100), None, &[b, a]), [a]);
        assert_eq!(pass(&mut h, at(t0, 2300), None, &[b, a]), [b, a]);
    }

    #[test]
    fn a_window_gone_while_it_waited_leaves_the_line() {
        let t0 = Instant::now();
        let mut h = Hold::default();
        let (a, b) = (PopUp::Complete(1), PopUp::Complete(2));
        pass(&mut h, t0, Some(Busy::Game), &[a, b]);
        // a's download was deleted meanwhile: only b is asked for.
        pass(&mut h, at(t0, 500), Some(Busy::Game), &[b]);
        assert!(!h.is_waiting(&a));
        pass(&mut h, at(t0, 1000), None, &[b]);
        assert_eq!(pass(&mut h, at(t0, 2000), None, &[b]), [b]);
    }

    #[test]
    fn turned_off_everything_shows_at_once_as_before() {
        let t0 = Instant::now();
        let mut h = Hold::default();
        let (a, b) = (PopUp::Complete(1), PopUp::Update);
        pass(&mut h, t0, Some(Busy::Presentation), &[a]);
        assert_eq!(h.waiting(), 1);
        h.on = false;
        assert_eq!(
            pass(&mut h, at(t0, 10), Some(Busy::Presentation), &[a, b]),
            [a, b]
        );
        assert_eq!(h.busy(), None);
        // Nothing left in line for when it is turned on again.
        h.on = true;
        assert_eq!(h.waiting(), 0);
    }

    #[test]
    fn the_system_is_asked_at_most_every_second() {
        let t0 = Instant::now();
        let mut h = Hold::default();
        let mut asked = 0;
        for ms in (0..2000).step_by(100) {
            h.begin(at(t0, ms), || {
                asked += 1;
                Says::Free
            });
        }
        assert_eq!(asked, 2);
    }

    type Shell = dyn Fn() -> Option<Busy> + Send + Sync;

    /// A shell that answers when the test says so, and how often it was asked.
    fn shell() -> (
        &'static Question<Box<Shell>>,
        Sender<Option<Busy>>,
        std::sync::Arc<std::sync::atomic::AtomicUsize>,
    ) {
        let (answer, answers) = channel();
        let answers = Mutex::new(answers);
        let asked = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = asked.clone();
        let ask: Box<Shell> = Box::new(move || {
            count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            // The test's end lets a thread still asking go.
            answers.lock().unwrap().recv().unwrap_or(None)
        });
        (Box::leak(Box::new(Question::new(ask))), answer, asked)
    }

    /// Waits until the answer given to `shell` is in.
    fn heard(shell: &Question<Box<Shell>>) {
        let start = Instant::now();
        while shell.asked.lock().unwrap().open.is_some() {
            assert!(start.elapsed() < Duration::from_secs(20), "no answer heard");
            std::thread::yield_now();
        }
    }

    /// Runs `test` on a thread of its own: a window's thread that is held fails it, and doesn't
    /// hang it.
    fn unheld<T: Send + 'static>(test: impl FnOnce() -> T + Send + 'static) -> T {
        let test = std::thread::spawn(test);
        let start = Instant::now();
        while !test.is_finished() {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "held by a shell that doesn't answer"
            );
            // sleep-ok: a poll interval
            std::thread::sleep(Duration::from_millis(5));
        }
        test.join().unwrap()
    }

    /// A shell that never answers holds no frame, is asked one question only, and a pop-up due
    /// meanwhile shows after [`PATIENCE`], as where the system can't tell.
    #[test]
    fn a_shell_that_never_answers_holds_no_frame() {
        let (shown, asked) = unheld(|| {
            let (shell, _answer, asked) = shell();
            let t0 = Instant::now();
            let mut h = Hold::default();
            let one = PopUp::Complete(1);
            let mut shown = None;
            for ms in (0..60_000).step_by(20) {
                let now = at(t0, ms);
                h.begin(now, || shell.look(now));
                if h.lets(one, now) && shown.is_none() {
                    shown = Some(ms);
                }
                h.end();
                if shown.is_none() {
                    assert_eq!(h.next_pass(now), Some(ASK_AGAIN), "at {ms} ms");
                }
            }
            (shown, asked.load(std::sync::atomic::Ordering::SeqCst))
        });
        assert_eq!(shown, Some(PATIENCE.as_millis() as u64));
        assert!(asked <= 1, "{asked} questions at once");
    }

    /// The answer counts when it comes late, for [`FRESH`] while the next one is waited for.
    #[test]
    fn a_late_answer_is_used_until_it_is_old() {
        unheld(|| {
            let (shell, answer, _) = shell();
            let t0 = Instant::now();
            assert_eq!(shell.look(t0), Says::NotYet);
            assert_eq!(shell.look(at(t0, 1000)), Says::Free, "can't tell");
            answer.send(Some(Busy::Presentation)).unwrap();
            heard(shell);
            let busy = Says::Busy(Busy::Presentation);
            let t1 = Instant::now();
            assert_eq!(shell.look(t1), busy);
            // Not recent any more: asked again, and waited for a moment.
            assert_eq!(shell.look(at(t1, 1000)), Says::NotYet);
            assert_eq!(shell.look(at(t1, 2000)), busy, "the last answer");
            assert_eq!(shell.look(at(t1, 4000)), busy, "the last answer");
            assert_eq!(shell.look(at(t1, 5000)), Says::Free, "too old");
        });
    }

    /// Windows gives up on a silent Explorer after 7 s and says "busy": that is no answer.
    #[test]
    fn an_answer_that_took_as_long_as_giving_up_is_none() {
        unheld(|| {
            let (shell, _answer, _) = shell();
            let t0 = Instant::now();
            assert_eq!(shell.look(t0), Says::NotYet);
            shell.answered(Some(Busy::FullScreen), Duration::from_secs(7));
            assert_eq!(shell.asked.lock().unwrap().answer, None);
        });
    }

    /// A pop-up due while the last answer is old waits for the new one: it shows at once when
    /// the user is free, and stays in line when not.
    #[test]
    fn a_window_due_waits_for_the_answer_and_then_follows_it() {
        let t0 = Instant::now();
        let one = PopUp::Complete(1);
        let ask = |h: &mut Hold, ms: u64, says: Says| {
            let now = at(t0, ms);
            h.begin(now, || says);
            let shown = h.lets(one, now);
            h.end();
            shown
        };
        // The last answer, a minute ago, was "a game".
        for (says, shows) in [(Says::Free, true), (Says::Busy(Busy::Presentation), false)] {
            let mut h = Hold::default();
            h.begin(t0, || Says::Busy(Busy::Game));
            h.end();
            assert!(!ask(&mut h, 60_000, Says::NotYet));
            assert_eq!(h.waiting(), 0, "not in line before the answer");
            assert_eq!(h.next_pass(at(t0, 60_000)), Some(ASK_AGAIN));
            // Due by then: the pass asks for the window's own (a hidden window runs none itself).
            assert_eq!(h.next_pass(at(t0, 60_020)), Some(Duration::ZERO));
            assert_eq!(ask(&mut h, 60_020, says), shows, "{says:?}");
            assert_eq!(h.waiting(), usize::from(!shows), "{says:?}");
        }
    }

    /// Windows in line stay there while a look has no answer.
    #[test]
    fn a_window_in_line_stays_there_until_the_system_answers() {
        let t0 = Instant::now();
        let mut h = Hold::default();
        let one = PopUp::Complete(1);
        pass(&mut h, t0, Some(Busy::Game), &[one]);
        pass(&mut h, at(t0, 1000), None, &[one]);
        let late = at(t0, 2000);
        h.begin(late, || Says::NotYet);
        assert!(!h.lets(one, late));
        h.end();
        assert_eq!(h.next_pass(late), Some(ASK_AGAIN));
        assert_eq!(pass(&mut h, at(t0, 2020), None, &[one]), [one]);
    }
}
