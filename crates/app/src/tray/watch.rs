//! What the shell says of MDM's notification-area icon, asked off the window's thread (#747).
//! Windows' questions about an icon wait for Explorer: for seconds when it is busy (8 s in #747,
//! the window frozen meanwhile). So a thread of its own asks ([`Watch`]), every [`EVERY`], and
//! sets the icon's tip too; the window takes the last answer ([`Watch::latest`]), which never
//! waits, and is woken when it changes. The rule of the clipboard's reads (`clipboard.rs`) and the
//! torrents' numbers (#693).
//!
//! No answer is not an answer: none yet, one too old ([`STALE`]: the shell stopped answering) or
//! one being written as the window looks ([`Icon::Unknown`]) never decides that the icon is gone.
//! Only the shell saying so does ([`Icon::Gone`]): no taskbar at all (Explorer isn't running), or
//! a taskbar that answers and has no icon of MDM's, in any place. A window hidden while the answer
//! is unknown can still come back: from the icon once it answers, and a second start of MDM always
//! brings the window back (`App::handle_command`).
//!
//! An icon the shell refused is added again ([`Again`], #3409): Windows tells programs to add
//! theirs again only when a new taskbar starts, so an icon refused once (a shell still busy at
//! sign-in, or stuck) never came until Explorer was restarted.

// The watcher asks Windows' shell; elsewhere only the answers' meaning is used (macOS asks the
// menu bar on the window's thread, which AppKit wants; Linux asks whether a tray host runs).
#![cfg_attr(not(windows), allow(dead_code))]

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant};

/// How often the shell is asked.
pub const EVERY: Duration = Duration::from_secs(2);

/// An answer this old, from when its question was put, is no answer: the shell has been slow to
/// give the next (three questions' time).
pub const STALE: Duration = Duration::from_secs(6);

/// How long a running shell must have said, answer after answer, that it has no icon of MDM's
/// before a window hidden in the notification area comes back to the taskbar: longer than
/// Explorer takes to start again and be given the icon back (`TaskbarCreated`).
pub const RESCUE_AFTER: Duration = Duration::from_secs(10);

/// The longest wait between two tries to add an icon the shell refuses.
const AGAIN_AT_MOST: Duration = Duration::from_secs(60);

/// When an icon the shell refuses is added again: after one more question's time (`every`), then
/// after twice as long each time, [`AGAIN_AT_MOST`] at most, for as long as it is refused.
struct Again {
    every: Duration,
    wait: Duration,
    due: Option<Instant>,
}

impl Again {
    fn new(every: Duration) -> Again {
        Again {
            every,
            wait: every,
            due: None,
        }
    }

    /// Whether to add the icon now, `shell` having answered. Only a running shell that answers
    /// and has no icon of MDM's is asked: one that is silent may be adding it, and with no
    /// taskbar the next one asks for it itself (`TaskbarCreated`).
    fn step(&mut self, shell: Shell, now: Instant) -> bool {
        match shell {
            Shell::Answered {
                placed: false,
                held: false,
            } => {}
            Shell::Silent => return false,
            _ => {
                *self = Again::new(self.every);
                return false;
            }
        }
        let due = *self.due.get_or_insert(now + self.wait);
        if now < due {
            return false;
        }
        self.wait = (self.wait * 2).min(AGAIN_AT_MOST);
        self.due = Some(now + self.wait);
        true
    }
}

/// One answer of the shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    /// No taskbar: Explorer isn't running (or a shell without a notification area is).
    NoTaskbar,
    /// The taskbar is there and didn't answer (it stopped responding, or the question timed out).
    Silent,
    /// The shell answered: whether it gives the icon a place on screen, and whether it holds it
    /// (an icon among the hidden ones behind ^ may have no place, and is held all the same).
    Answered { placed: bool, held: bool },
}

impl Shell {
    /// Whether this answer says the icon isn't there.
    fn says_gone(self) -> bool {
        matches!(
            self,
            Shell::NoTaskbar
                | Shell::Answered {
                    placed: false,
                    held: false
                }
        )
    }
}

/// What the window makes of the shell's last answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// The shell holds the icon, or gives it a place: it can bring a hidden window back.
    There,
    /// No answer, or none recent: nothing is concluded either way.
    Unknown,
    /// The shell said it has no icon of MDM's, or there is no taskbar.
    Gone,
}

/// The shell's last answer, when its question was put, and since when every answer in a row said
/// the icon is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    pub shell: Shell,
    pub asked: Instant,
    pub gone_since: Option<Instant>,
}

/// What `seen` (the last answer the window has, if any) says at `now`.
pub fn icon(seen: Option<Seen>, now: Instant) -> Icon {
    let Some(seen) = seen else {
        return Icon::Unknown;
    };
    if now.saturating_duration_since(seen.asked) >= STALE {
        return Icon::Unknown;
    }
    match seen.shell {
        Shell::Silent => Icon::Unknown,
        Shell::Answered { placed, held } if placed || held => Icon::There,
        Shell::NoTaskbar | Shell::Answered { .. } => Icon::Gone,
    }
}

/// Whether the shell refuses the icon for good, as far as can be told: a window hidden in the
/// notification area comes back to the taskbar (minimized), and MDM's window says why. Only once a running shell has said for [`RESCUE_AFTER`] that it has no icon of MDM's. Never on no
/// answer, an old one, or while there is no taskbar: Explorer gives the icon back as it starts
/// again, and a window brought out then would only be in the way.
pub fn refused(seen: Option<Seen>, now: Instant) -> bool {
    icon(seen, now) == Icon::Gone
        && seen.is_some_and(|s| {
            matches!(s.shell, Shell::Answered { .. })
                && s.gone_since
                    .is_some_and(|t| now.saturating_duration_since(t) >= RESCUE_AFTER)
        })
}

/// The shell, as the watcher's thread asks it (Windows: `win32::tray_icon_ask`; tests: a fake).
pub trait Port: Send + 'static {
    /// Ask about the icon (it may wait, for ever).
    fn ask(&mut self) -> Shell;
    /// Set the icon's tip; false if the shell didn't take it.
    fn tip(&mut self, tip: &str) -> bool;
    /// Add the icon again: the shell said it has none. The next question tells whether it took it.
    fn add(&mut self);
}

/// What the shell last said, as the window reads it: nothing until [`Asker::start`].
pub struct Watch {
    shared: Arc<Shared>,
}

/// The other end of a [`Watch`], for the thread that makes the icon to start the questions.
pub struct Asker {
    shared: Arc<Shared>,
}

struct Shared {
    state: Mutex<State>,
    /// A new tip to set, or the watch closed.
    told: Condvar,
}

#[derive(Default)]
struct State {
    seen: Option<Seen>,
    /// The tip the window wants, and its number (one more for each).
    tip: Option<String>,
    tip_number: u64,
    closed: bool,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The state if nobody holds it: the window never waits, even for the watcher's short write.
    fn try_lock(&self) -> Option<MutexGuard<'_, State>> {
        match self.state.try_lock() {
            Ok(s) => Some(s),
            Err(TryLockError::Poisoned(p)) => Some(p.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        }
    }
}

impl Asker {
    /// Ask `port` now and every [`EVERY`] on a thread of its own, until the [`Watch`] is dropped;
    /// `wake` is told when an answer differs from the one before, and when the icon turns out
    /// refused for good ([`refused`]).
    pub fn start(self, port: impl Port, wake: impl Fn() + Send + 'static) {
        self.every(EVERY, port, wake);
    }

    /// [`Asker::start`], asking every `every`.
    fn every(self, every: Duration, mut port: impl Port, wake: impl Fn() + Send + 'static) {
        let worker = self.shared;
        let spawned = std::thread::Builder::new()
            .name("tray icon".into())
            .spawn(move || {
                let mut next = Instant::now();
                let mut last: Option<Shell> = None;
                let mut gone_since: Option<Instant> = None;
                let mut again = Again::new(every);
                let mut was_refused = false;
                // The tip's number the shell has, if it has the current one.
                let mut set: Option<u64> = None;
                loop {
                    if Instant::now() >= next {
                        // Dated from the question: an answer that took long is already old.
                        let asked = Instant::now();
                        // Not under the lock: the window never waits for the shell.
                        let shell = port.ask();
                        next = Instant::now() + every;
                        gone_since = if shell.says_gone() {
                            gone_since.or(Some(asked))
                        } else {
                            None
                        };
                        if !matches!(shell, Shell::Answered { held: true, .. }) {
                            // An icon added again (Explorer started again) has the first tip.
                            set = None;
                        }
                        let changed = last != Some(shell);
                        last = Some(shell);
                        let seen = Some(Seen {
                            shell,
                            asked,
                            gone_since,
                        });
                        {
                            let mut s = worker.lock();
                            if s.closed {
                                return;
                            }
                            s.seen = seen;
                        }
                        let is_refused = refused(seen, Instant::now());
                        if changed {
                            log(shell);
                        }
                        if changed || is_refused != was_refused {
                            was_refused = is_refused;
                            wake();
                        }
                        if again.step(shell, Instant::now()) {
                            tracing::info!("tray icon: the shell has none of MDM's: added again");
                            port.add();
                            // Whether it took it is asked at once.
                            next = Instant::now();
                            continue;
                        }
                    }
                    let (tip, number) = {
                        let s = worker.lock();
                        if s.closed {
                            return;
                        }
                        (s.tip.clone(), s.tip_number)
                    };
                    let held = matches!(last, Some(Shell::Answered { held: true, .. }));
                    if let Some(tip) = tip
                        && held
                        && set != Some(number)
                        && port.tip(&tip)
                    {
                        set = Some(number);
                    }
                    // Until the next question, or a new tip (one the shell didn't take is tried
                    // again with the next question).
                    let mut s = worker.lock();
                    while !s.closed && s.tip_number == number {
                        let left = next.saturating_duration_since(Instant::now());
                        if left.is_zero() {
                            break;
                        }
                        s = worker
                            .told
                            .wait_timeout(s, left)
                            .unwrap_or_else(PoisonError::into_inner)
                            .0;
                    }
                    if s.closed {
                        return;
                    }
                }
            });
        if let Err(e) = spawned {
            tracing::warn!("tray icon: no thread to ask the shell ({e}): its answer stays unknown");
        }
    }
}

impl Watch {
    /// No question asked yet: [`Watch::asker`] starts them once there is an icon to ask about.
    pub fn new() -> Watch {
        Watch {
            shared: Arc::new(Shared {
                state: Mutex::new(State::default()),
                told: Condvar::new(),
            }),
        }
    }

    pub fn asker(&self) -> Asker {
        Asker {
            shared: self.shared.clone(),
        }
    }

    /// The last answer; None before the first, or while the watcher is writing one. Never waits.
    pub fn latest(&self) -> Option<Seen> {
        self.shared.try_lock().and_then(|s| s.seen)
    }

    /// Have the icon's tip set to `tip`. False if the watcher was busy writing an answer: asked
    /// again at the next frame. Never waits.
    pub fn tip(&self, tip: &str) -> bool {
        let Some(mut s) = self.shared.try_lock() else {
            return false;
        };
        if s.tip.as_deref() != Some(tip) {
            s.tip = Some(tip.to_owned());
            s.tip_number += 1;
            self.shared.told.notify_one();
        }
        true
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // Never joined: the thread may be inside a question the shell never answers.
        self.shared.lock().closed = true;
        self.shared.told.notify_one();
    }
}

/// The shell's answer in the log, when it changes: a log in a report says which case it was.
fn log(shell: Shell) {
    match shell {
        Shell::NoTaskbar => tracing::info!("tray icon: no taskbar (Explorer isn't running)"),
        Shell::Silent => tracing::info!("tray icon: the shell didn't answer"),
        Shell::Answered { placed, held } => {
            tracing::info!("tray icon: placed {placed}, held by the shell {held}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn seen(shell: Shell, asked: Instant) -> Option<Seen> {
        Some(Seen {
            shell,
            asked,
            gone_since: shell.says_gone().then_some(asked),
        })
    }

    const HELD: Shell = Shell::Answered {
        placed: false,
        held: true,
    };
    const PLACED: Shell = Shell::Answered {
        placed: true,
        held: false,
    };
    const NONE: Shell = Shell::Answered {
        placed: false,
        held: false,
    };

    /// An icon the shell holds (behind ^, maybe with no place: #750, #718, #754) or places is
    /// there; a running shell that has neither, or no taskbar, says it is gone.
    #[test]
    fn held_or_placed_is_there_and_only_the_shell_says_gone() {
        let now = Instant::now();
        for shell in [
            HELD,
            PLACED,
            Shell::Answered {
                placed: true,
                held: true,
            },
        ] {
            assert_eq!(icon(seen(shell, now), now), Icon::There, "{shell:?}");
        }
        assert_eq!(icon(seen(NONE, now), now), Icon::Gone);
        assert_eq!(icon(seen(Shell::NoTaskbar, now), now), Icon::Gone);
    }

    /// No answer yet, a shell that didn't answer, an answer too old (or a lock the watcher holds:
    /// `latest` gives None, as before the first) is unknown, never gone.
    #[test]
    fn no_answer_or_an_old_one_is_unknown() {
        let now = Instant::now();
        assert_eq!(icon(None, now), Icon::Unknown);
        assert_eq!(icon(seen(Shell::Silent, now), now), Icon::Unknown);
        for shell in [HELD, NONE, Shell::NoTaskbar] {
            let old = now.checked_sub(STALE).unwrap();
            assert_eq!(icon(seen(shell, old), now), Icon::Unknown, "{shell:?}");
            let recent = now.checked_sub(STALE - Duration::from_millis(1)).unwrap();
            assert_ne!(icon(seen(shell, recent), now), Icon::Unknown, "{shell:?}");
        }
    }

    /// A hidden window comes back only once a running shell has said for RESCUE_AFTER, answer
    /// after answer, that it has no icon: not on no answer, an old or a silent one, a short gap
    /// (Explorer starting again), or while there is no taskbar at all.
    #[test]
    fn only_a_lasting_answer_of_no_icon_brings_a_hidden_window_back() {
        let now = Instant::now();
        let long_ago = now.checked_sub(RESCUE_AFTER).unwrap();
        let gone = |shell, since| {
            Some(Seen {
                shell,
                asked: now,
                gone_since: Some(since),
            })
        };
        assert!(refused(gone(NONE, long_ago), now));
        assert!(!refused(gone(NONE, now - Duration::from_secs(3)), now));
        assert!(!refused(gone(Shell::NoTaskbar, long_ago), now));
        assert!(!refused(None, now));
        assert!(!refused(seen(Shell::Silent, now), now));
        assert!(!refused(seen(HELD, now), now));
        // The last of a long run of "no icon", but from long ago: the shell stopped answering.
        let stale = Some(Seen {
            shell: NONE,
            asked: now.checked_sub(STALE).unwrap(),
            gone_since: Some(long_ago.checked_sub(STALE).unwrap()),
        });
        assert!(!refused(stale, now));
    }

    /// A fake shell: answers what the test sends, waiting for it (for ever, if nothing comes).
    struct Fake {
        answers: mpsc::Receiver<Shell>,
        asked: mpsc::Sender<()>,
        tips: mpsc::Sender<String>,
        take_tips: bool,
        adds: Arc<std::sync::atomic::AtomicU32>,
    }

    impl Port for Fake {
        fn ask(&mut self) -> Shell {
            let _ = self.asked.send(());
            self.answers.recv().unwrap_or(Shell::Silent)
        }
        fn tip(&mut self, tip: &str) -> bool {
            let _ = self.tips.send(tip.to_owned());
            self.take_tips
        }
        fn add(&mut self) {
            self.adds.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// Have the tip set, as the window does at each frame until the watch isn't busy.
    fn tip(w: &Watch, tip: &str) {
        while !w.tip(tip) {
            std::thread::yield_now();
        }
    }

    /// How often the tests' watches ask: the fake shell answers when the test says.
    const QUICK: Duration = Duration::from_millis(20);

    /// A watch whose questions to `port` started, every [`QUICK`].
    fn watch(port: impl Port, wake: impl Fn() + Send + 'static) -> Watch {
        let w = Watch::new();
        w.asker().every(QUICK, port, wake);
        w
    }

    fn fake(
        take_tips: bool,
    ) -> (
        Fake,
        mpsc::Sender<Shell>,
        mpsc::Receiver<()>,
        mpsc::Receiver<String>,
    ) {
        let (answer, answers) = mpsc::channel();
        let (asked, was_asked) = mpsc::channel();
        let (tips, tipped) = mpsc::channel();
        (
            Fake {
                answers,
                asked,
                tips,
                take_tips,
                adds: Arc::default(),
            },
            answer,
            was_asked,
            tipped,
        )
    }

    /// #747: a shell that never answers holds up nothing: the window's reads and tips return at
    /// once, the answer stays unknown, and dropping the watch doesn't wait for the thread.
    #[test]
    fn a_shell_that_never_answers_holds_up_nothing() {
        let (port, _answer, was_asked, _tipped) = fake(true);
        let w = watch(port, || {});
        was_asked.recv_timeout(Duration::from_secs(5)).unwrap();
        let start = Instant::now();
        for _ in 0..10_000 {
            assert_eq!(w.latest(), None);
            assert!(w.tip("MDM"));
            assert_eq!(icon(w.latest(), Instant::now()), Icon::Unknown);
        }
        drop(w);
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    /// The window reading while the watcher writes gets None, unknown: never gone.
    #[test]
    fn a_busy_watch_is_no_answer() {
        let (port, answer, was_asked, _tipped) = fake(true);
        let w = watch(port, || {});
        was_asked.recv_timeout(Duration::from_secs(5)).unwrap();
        answer.send(NONE).unwrap();
        let start = Instant::now();
        while w.latest().is_none() {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::yield_now();
        }
        let _writing = w.shared.lock();
        assert_eq!(w.latest(), None);
        assert_eq!(icon(w.latest(), Instant::now()), Icon::Unknown);
        assert!(
            !w.tip("MDM"),
            "a busy watch takes the tip at the next frame"
        );
    }

    /// Answers reach the window, which is woken only when one differs from the one before; the
    /// tip is set once the shell holds the icon, and again once the icon comes back.
    #[test]
    fn answers_wake_the_window_when_they_change_and_the_tip_follows_the_icon() {
        let (port, answer, was_asked, tipped) = fake(true);
        let (woke, woken) = mpsc::channel();
        let w = watch(port, move || {
            let _ = woke.send(());
        });
        tip(&w, "MDM 1");
        // Not held yet: no tip set.
        was_asked.recv_timeout(Duration::from_secs(5)).unwrap();
        answer.send(NONE).unwrap();
        woken.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(w.shared.lock().seen.map(|s| s.shell), Some(NONE));
        assert!(tipped.recv_timeout(Duration::from_millis(200)).is_err());
        // Held: the tip goes, and the window is woken.
        was_asked.recv_timeout(Duration::from_secs(5)).unwrap();
        answer.send(HELD).unwrap();
        woken.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(
            tipped.recv_timeout(Duration::from_secs(5)).unwrap(),
            "MDM 1"
        );
        // The same answer again: no wake, and the tip isn't sent again.
        was_asked.recv_timeout(Duration::from_secs(5)).unwrap();
        answer.send(HELD).unwrap();
        assert!(woken.recv_timeout(Duration::from_millis(300)).is_err());
        assert!(tipped.try_recv().is_err());
        // A new tip goes with the next answer.
        tip(&w, "MDM 2");
        was_asked.recv_timeout(Duration::from_secs(5)).unwrap();
        answer.send(HELD).unwrap();
        assert_eq!(
            tipped.recv_timeout(Duration::from_secs(5)).unwrap(),
            "MDM 2"
        );
        // The icon lost and added back (Explorer started again): the tip is set again.
        was_asked.recv_timeout(Duration::from_secs(5)).unwrap();
        answer.send(Shell::NoTaskbar).unwrap();
        woken.recv_timeout(Duration::from_secs(5)).unwrap();
        was_asked.recv_timeout(Duration::from_secs(5)).unwrap();
        answer.send(HELD).unwrap();
        assert_eq!(
            tipped.recv_timeout(Duration::from_secs(5)).unwrap(),
            "MDM 2"
        );
    }

    /// "Gone" is dated from the first of an unbroken run of such answers: one answer that isn't
    /// (the icon back, or no answer) starts it again.
    #[test]
    fn the_run_of_gone_answers_restarts_after_any_other() {
        let (port, answer, was_asked, _tipped) = fake(false);
        let w = watch(port, || {});
        let next = |shell| {
            was_asked.recv_timeout(Duration::from_secs(5)).unwrap();
            answer.send(shell).unwrap();
            let start = Instant::now();
            loop {
                if let Some(s) = w.latest()
                    && s.shell == shell
                {
                    return s;
                }
                assert!(start.elapsed() < Duration::from_secs(5));
                std::thread::yield_now();
            }
        };
        let first = next(NONE);
        assert_eq!(first.gone_since, Some(first.asked));
        let second = next(Shell::NoTaskbar);
        assert_eq!(second.gone_since, Some(first.asked));
        let silent = next(Shell::Silent);
        assert_eq!(silent.gone_since, None);
        let again = next(NONE);
        assert_eq!(again.gone_since, Some(again.asked));
    }

    /// #3409: an icon the shell refuses is added again and again, each time after a longer wait,
    /// and no more once the shell has it.
    #[test]
    fn a_refused_icon_is_added_again_ever_more_seldom() {
        let start = Instant::now();
        let mut again = Again::new(EVERY);
        let mut added = Vec::new();
        for s in (0..600).step_by(EVERY.as_secs() as usize) {
            if again.step(NONE, start + Duration::from_secs(s)) {
                added.push(s);
            }
        }
        assert_eq!(
            added,
            [2, 6, 14, 30, 62, 122, 182, 242, 302, 362, 422, 482, 542]
        );
        // Taken, then lost much later: from the start again.
        let later = start + Duration::from_secs(1000);
        assert!(!again.step(HELD, later));
        assert!(!again.step(NONE, later + EVERY));
        assert!(again.step(NONE, later + EVERY * 2));
    }

    /// Only a running shell that answered "none" is given the icon again: not one that has it,
    /// one that didn't answer (it may be adding it), nor while there is no taskbar.
    #[test]
    fn only_a_shell_that_says_it_has_no_icon_is_given_it_again() {
        let start = Instant::now();
        for shell in [HELD, PLACED, Shell::Silent, Shell::NoTaskbar] {
            let mut again = Again::new(EVERY);
            for s in 0..200 {
                assert!(
                    !again.step(shell, start + Duration::from_secs(s)),
                    "{shell:?}"
                );
            }
        }
        // A silence in between neither adds the icon nor starts the waits again.
        let mut again = Again::new(EVERY);
        assert!(!again.step(NONE, start));
        assert!(!again.step(Shell::Silent, start + EVERY));
        assert!(again.step(NONE, start + EVERY * 2));
    }

    /// A shell that is slow, then refuses the icon until it was added `takes_at` times.
    struct Stubborn {
        adds: Arc<std::sync::atomic::AtomicU32>,
        takes_at: u32,
        slow: Option<mpsc::Receiver<()>>,
    }

    impl Port for Stubborn {
        fn ask(&mut self) -> Shell {
            if let Some(slow) = self.slow.take() {
                let _ = slow.recv();
            }
            if self.adds.load(std::sync::atomic::Ordering::SeqCst) >= self.takes_at {
                HELD
            } else {
                NONE
            }
        }
        fn tip(&mut self, _tip: &str) -> bool {
            true
        }
        fn add(&mut self) {
            self.adds.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// The whole of #3409 against such a shell: unknown while it is slow, gone while it refuses,
    /// there by itself once it takes the icon, and not added once more after that.
    #[test]
    fn a_shell_that_is_slow_then_refuses_then_accepts_ends_with_the_icon() {
        let adds: Arc<std::sync::atomic::AtomicU32> = Arc::default();
        let (answer, slow) = mpsc::channel();
        let (woke, woken) = mpsc::channel();
        let w = watch(
            Stubborn {
                adds: adds.clone(),
                takes_at: 3,
                slow: Some(slow),
            },
            move || {
                let _ = woke.send(());
            },
        );
        assert_eq!(icon(w.latest(), Instant::now()), Icon::Unknown);
        answer.send(()).unwrap();
        // Woken for "none", then for "has it".
        for _ in 0..2 {
            woken.recv_timeout(Duration::from_secs(10)).unwrap();
        }
        let seen = w.shared.lock().seen;
        assert_eq!(seen.map(|s| s.shell), Some(HELD));
        assert!(woken.recv_timeout(QUICK * 10).is_err());
        assert_eq!(adds.load(std::sync::atomic::Ordering::SeqCst), 3);
    }
}
