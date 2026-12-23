//! Linux's tray icon, set up and kept on a thread of its own (#828). Its library (tray-icon over
//! ksni) connects to the session bus as the icon is made, and waits for the bus at each change of
//! the icon after: for ever where the bus doesn't answer (a session started without D-Bus, a bus
//! that hangs), and the window froze while it waited. So a thread beside the window makes the icon
//! and keeps it ([`Beside`]), the window hands it each change as a job and never waits for one, and
//! it reads how far the making got ([`Beside::made`]), which never waits either. The rule of the
//! notification-area icon's questions on Windows (`watch.rs`, #747) and of the clipboard's reads.
//!
//! Windows' icon is made and kept the same way (#3183: adding it waits for Explorer, 8 s in the
//! report, and so does all it does after). It has a window of its own there, whose messages (the
//! clicks, the menu, `TaskbarCreated`) come to the thread that made it: that thread waits for
//! messages, not for jobs ([`Turn`], [`Beside::start_turning`]), and each job wakes it.
//!
//! Until Linux's icon is made the window behaves as with no tray host (closing quits, #59). After
//! [`WAIT`] it says in the log that it carries on without one ([`Phase::GaveUp`]); a bus that
//! answers later still brings the icon, and closing then hides the window in it.

// Linux and Windows each use their part of this, macOS none; all of it is tested everywhere.
#![allow(dead_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::Duration;

/// How long the window waits for the icon before it says it carries on without it.
pub const WAIT: Duration = Duration::from_secs(5);

/// How far the thread got in making the icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    /// Still making it (waiting for the bus).
    Not,
    /// Made: it takes jobs.
    Up,
    /// The system refused it (no bus at all, no picture): logged by the maker.
    Failed,
}

/// What the window makes of [`Made`] after `waited`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Being made, for less than [`WAIT`]: the window behaves as with no tray host.
    Waiting,
    /// Not made after [`WAIT`]: the window carries on without it, and still takes it if it comes.
    GaveUp,
    /// The icon is there to use.
    Up,
    /// No icon this run.
    Failed,
}

/// The window's reading of `made` after `waited` since the thread started.
pub fn phase(made: Made, waited: Duration) -> Phase {
    match made {
        Made::Up => Phase::Up,
        Made::Failed => Phase::Failed,
        Made::Not if waited >= WAIT => Phase::GaveUp,
        Made::Not => Phase::Waiting,
    }
}

const NOT: u8 = 0;
const UP: u8 = 1;
const FAILED: u8 = 2;

/// A change for the thing the thread keeps.
type Job<T> = Box<dyn FnOnce(&T) + Send>;

/// A thing made and kept on a thread of its own (`T` never leaves it: tray-icon's icon and menu
/// can't cross threads); the window hands it jobs.
pub struct Beside<T> {
    made: Arc<AtomicU8>,
    /// None once the window lets the thing go ([`Beside::end`]).
    jobs: Option<Sender<Job<T>>>,
    /// How a thread that waits for something else than jobs is told of one.
    turn: Option<Arc<dyn Turn>>,
    /// Closed once the thread has dropped the thing.
    gone: Receiver<()>,
}

/// How the thread waits between jobs where its thing needs more than them (Windows: messages,
/// `win32::MessageTurn`).
pub trait Turn: Send + Sync + 'static {
    /// On the thread, before the thing is made: from here on [`Turn::wake`] is never lost.
    fn begin(&self);
    /// On the thread: wait for something to do, and do it. Returns after each, and after a wake.
    fn wait(&self);
    /// From any thread: end a [`Turn::wait`] under way, or the next one.
    fn wake(&self);
}

impl<T: 'static> Beside<T> {
    /// Make the thing with `make` on a thread named `name`, then run the jobs the window hands it
    /// until the window drops this (the thing is then dropped there too, never waited for).
    /// `wake` is told once `make` returns.
    pub fn start(
        name: &str,
        make: impl FnOnce() -> Option<T> + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
    ) -> Beside<T> {
        Beside::on_a_thread(name, make, wake, None)
    }

    /// [`Beside::start`] for a thing whose thread waits as `turn` says, the jobs run in between.
    pub fn start_turning(
        name: &str,
        make: impl FnOnce() -> Option<T> + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
        turn: impl Turn,
    ) -> Beside<T> {
        Beside::on_a_thread(name, make, wake, Some(Arc::new(turn)))
    }

    fn on_a_thread(
        name: &str,
        make: impl FnOnce() -> Option<T> + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
        turn: Option<Arc<dyn Turn>>,
    ) -> Beside<T> {
        let made = Arc::new(AtomicU8::new(NOT));
        let (jobs, rx) = channel::<Job<T>>();
        let (here, gone) = channel::<()>();
        let state = made.clone();
        let turns = turn.clone();
        let spawned = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                // Dropped last, after the thing: `Beside::end` waits for it.
                let _here = here;
                if let Some(turn) = &turns {
                    turn.begin();
                }
                let thing = make();
                state.store(if thing.is_some() { UP } else { FAILED }, Ordering::Release);
                wake();
                let Some(thing) = thing else {
                    return;
                };
                let Some(turn) = turns else {
                    for job in rx {
                        job(&thing);
                    }
                    return;
                };
                loop {
                    match rx.try_recv() {
                        Ok(job) => job(&thing),
                        Err(TryRecvError::Empty) => turn.wait(),
                        Err(TryRecvError::Disconnected) => return,
                    }
                }
            });
        if let Err(e) = spawned {
            tracing::warn!("{name}: no thread to make it on ({e})");
            made.store(FAILED, Ordering::Release);
        }
        Beside {
            made,
            jobs: Some(jobs),
            turn,
            gone,
        }
    }

    /// How far the making got. Never waits.
    pub fn made(&self) -> Made {
        match self.made.load(Ordering::Acquire) {
            UP => Made::Up,
            FAILED => Made::Failed,
            _ => Made::Not,
        }
    }

    /// Have `job` run on the thing, in the order given. Never waits (a thread stuck on the bus
    /// only holds up the jobs after it).
    pub fn run(&self, job: impl FnOnce(&T) + Send + 'static) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(Box::new(job));
        }
        if let Some(turn) = &self.turn {
            turn.wake();
        }
    }

    /// Let the thing go, and wait until its thread has dropped it, `within` at most: false when it
    /// was still busy then. (Dropping this lets it go too, and waits for nothing.)
    pub fn end(&mut self, within: Duration) -> bool {
        self.jobs = None;
        if let Some(turn) = &self.turn {
            turn.wake();
        }
        !matches!(
            self.gone.recv_timeout(within),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        )
    }
}

impl<T> Drop for Beside<T> {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(turn) = &self.turn {
            turn.wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::sync::mpsc;
    use std::time::Instant;

    /// The window's reading of the thread's progress: waiting, then giving up after WAIT; made
    /// or refused whenever it comes, a late icon included.
    #[test]
    fn the_window_waits_a_few_seconds_then_carries_on_and_still_takes_a_late_icon() {
        assert_eq!(phase(Made::Not, Duration::ZERO), Phase::Waiting);
        assert_eq!(
            phase(Made::Not, WAIT - Duration::from_millis(1)),
            Phase::Waiting
        );
        assert_eq!(phase(Made::Not, WAIT), Phase::GaveUp);
        assert_eq!(phase(Made::Not, Duration::from_secs(3600)), Phase::GaveUp);
        for waited in [Duration::ZERO, WAIT, Duration::from_secs(3600)] {
            assert_eq!(phase(Made::Up, waited), Phase::Up, "{waited:?}");
            assert_eq!(phase(Made::Failed, waited), Phase::Failed, "{waited:?}");
        }
    }

    /// A thing whose making waits for the test (for ever, if the test never says).
    fn held(until: mpsc::Receiver<bool>) -> impl FnOnce() -> Option<Cell<u32>> + Send + 'static {
        move || until.recv().ok().and_then(|up| up.then(|| Cell::new(0)))
    }

    /// A bus that never answers holds up nothing: the window reads "not made" at once, every
    /// time, its jobs are taken at once, and dropping the handle doesn't wait for the thread.
    #[test]
    fn a_bus_that_never_answers_holds_up_nothing() {
        let (_never, until) = mpsc::channel();
        let b = Beside::start("test tray", held(until), || {});
        let start = Instant::now();
        for _ in 0..10_000 {
            assert_eq!(b.made(), Made::Not);
            b.run(|n: &Cell<u32>| n.set(n.get() + 1));
        }
        drop(b);
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    /// A late answer: the window is woken, reads "up", and the jobs it handed meanwhile and
    /// after run on the thing, in order.
    #[test]
    fn a_late_answer_brings_the_icon_and_runs_the_jobs_in_order() {
        let (answer, until) = mpsc::channel();
        let (woke, woken) = mpsc::channel();
        let b = Beside::start("test tray", held(until), move || {
            let _ = woke.send(());
        });
        let (seen, saw) = mpsc::channel();
        let tell = seen.clone();
        b.run(move |n: &Cell<u32>| {
            n.set(n.get() + 1);
            let _ = tell.send(n.get());
        });
        assert!(woken.recv_timeout(Duration::from_millis(200)).is_err());
        assert_eq!(b.made(), Made::Not);
        answer.send(true).unwrap();
        woken.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(b.made(), Made::Up);
        b.run(move |n: &Cell<u32>| {
            n.set(n.get() + 10);
            let _ = seen.send(n.get());
        });
        assert_eq!(saw.recv_timeout(Duration::from_secs(5)).unwrap(), 1);
        assert_eq!(saw.recv_timeout(Duration::from_secs(5)).unwrap(), 11);
    }

    /// A refused icon (no bus at all): the window is woken and reads "failed"; jobs go nowhere.
    #[test]
    fn a_refused_icon_is_failed_and_jobs_go_nowhere() {
        let (answer, until) = mpsc::channel();
        let (woke, woken) = mpsc::channel();
        let b = Beside::start("test tray", held(until), move || {
            let _ = woke.send(());
        });
        answer.send(false).unwrap();
        woken.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(b.made(), Made::Failed);
        b.run(|_: &Cell<u32>| panic!("no thing to run on"));
    }

    /// A thread that waits for messages, as Windows' does: the test's stand-in for them.
    #[derive(Clone, Default)]
    struct Messages(Arc<(std::sync::Mutex<u32>, std::sync::Condvar)>);

    impl Turn for Messages {
        fn begin(&self) {}
        fn wait(&self) {
            let mut n = self.0.0.lock().unwrap();
            while *n == 0 {
                n = self.0.1.wait(n).unwrap();
            }
            *n -= 1;
        }
        fn wake(&self) {
            *self.0.0.lock().unwrap() += 1;
            self.0.1.notify_all();
        }
    }

    /// Says when it is dropped, as the icon is taken out of the notification area.
    struct Icon(mpsc::Sender<&'static str>);

    impl Drop for Icon {
        fn drop(&mut self) {
            let _ = self.0.send("taken out");
        }
    }

    /// #3183: a shell that takes its time to add the icon holds up nothing: the jobs handed over
    /// meanwhile wait for it, run in order once it is there, and each later one wakes a thread
    /// that waits for messages. At the end the icon is taken out before MDM goes on.
    #[test]
    fn a_thread_waiting_for_messages_takes_each_job_and_lets_the_icon_go_at_the_end() {
        let (answer, until) = mpsc::channel::<()>();
        let (said, says) = mpsc::channel();
        let icon = said.clone();
        let mut b = Beside::start_turning(
            "test tray",
            move || until.recv().ok().map(|()| Icon(icon)),
            || {},
            Messages::default(),
        );
        let start = Instant::now();
        for job in ["first", "second"] {
            let said = said.clone();
            b.run(move |_| said.send(job).unwrap());
        }
        assert_eq!(b.made(), Made::Not);
        let handed = start.elapsed();
        assert!(handed < Duration::from_secs(2), "{handed:?}");
        answer.send(()).unwrap();
        let wait = Duration::from_secs(5);
        assert_eq!(says.recv_timeout(wait), Ok("first"));
        assert_eq!(says.recv_timeout(wait), Ok("second"));
        let late = said.clone();
        b.run(move |_| late.send("later").unwrap());
        assert_eq!(says.recv_timeout(wait), Ok("later"));
        assert!(b.end(wait), "the thread ended");
        assert_eq!(says.try_recv(), Ok("taken out"));
    }

    /// Quitting waits for a shell that doesn't answer no longer than it is told to.
    #[test]
    fn the_end_waits_no_longer_than_told_for_a_silent_shell() {
        let (_never, until) = mpsc::channel::<bool>();
        let mut b = Beside::start_turning("test tray", held(until), || {}, Messages::default());
        let start = Instant::now();
        assert!(!b.end(Duration::from_millis(50)));
        let waited = start.elapsed();
        assert!(waited < Duration::from_secs(2), "{waited:?}");
    }
}
