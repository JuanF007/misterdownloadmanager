//! The [`App`] a test works on, and its runtime: both end with the test, their threads too.
//!
//! An [`App`] starts threads (deletes, moves, the list's and the feeds' savers) and its runtime
//! has its own. Kept to the end of the run, those of some two hundred tests came to 900: at 2 MB
//! of address space each, more than a 32-bit test program has ("failed to spawn thread").

use super::App;
use crate::store;
use std::ops::{Deref, DerefMut};

/// A runtime of a test's own. It ends without waiting for what still runs on it: a test may
/// leave a download, or a disk it holds, half-way.
pub(crate) struct TestRuntime(Option<tokio::runtime::Runtime>);

impl TestRuntime {
    /// One that only runs what is waited for on it (`block_on`): the tasks an App starts stay
    /// where they are.
    pub(crate) fn idle() -> Self {
        Self::of(&mut tokio::runtime::Builder::new_current_thread())
    }

    /// One whose `threads` threads run the tasks started on it.
    pub(crate) fn running(threads: usize) -> Self {
        Self::of(tokio::runtime::Builder::new_multi_thread().worker_threads(threads))
    }

    fn of(builder: &mut tokio::runtime::Builder) -> Self {
        TestRuntime(Some(builder.enable_all().build().unwrap()))
    }
}

impl Deref for TestRuntime {
    type Target = tokio::runtime::Runtime;

    fn deref(&self) -> &Self::Target {
        self.0.as_ref().expect("there until it is dropped")
    }
}

impl Drop for TestRuntime {
    fn drop(&mut self) {
        if let Some(rt) = self.0.take() {
            rt.shutdown_background();
        }
    }
}

/// An [`App`] over a list of the test's own, no window. It ends as it goes out of the test's
/// scope and saves nothing (`App`'s `Drop`).
pub(crate) struct TestApp {
    app: App,
    /// After the App: fields end in their order here.
    _rt: Option<TestRuntime>,
}

impl TestApp {
    /// An App with a runtime of its own.
    pub(crate) fn new(rt: TestRuntime, loaded: store::Loaded, start: crate::Start) -> Self {
        let mut app = Self::on(&rt, loaded, start);
        app._rt = Some(rt);
        app
    }

    /// An App on the runtime the test keeps (its server's).
    pub(crate) fn on(
        rt: &tokio::runtime::Runtime,
        loaded: store::Loaded,
        start: crate::Start,
    ) -> Self {
        let (_, commands) = std::sync::mpsc::channel();
        TestApp {
            app: App::assemble(
                &egui::Context::default(),
                rt.handle().clone(),
                commands,
                loaded,
                start,
            ),
            _rt: None,
        }
    }
}

impl Deref for TestApp {
    type Target = App;

    fn deref(&self) -> &App {
        &self.app
    }
}

impl DerefMut for TestApp {
    fn deref_mut(&mut self) -> &mut App {
        &mut self.app
    }
}

// macOS has no plain count of a program's threads; what is tested is the same code there.
#[cfg(all(test, any(windows, target_os = "linux")))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    /// This program's threads now.
    fn threads() -> usize {
        #[cfg(windows)]
        return crate::win32::thread_count();
        #[cfg(target_os = "linux")]
        std::fs::read_dir("/proc/self/task").unwrap().count()
    }

    /// Set in the program [`a_tests_app_ends_with_its_threads_and_saves_nothing`] starts.
    const CHILD: &str = "MDM_TEST_APPS_END";
    const APPS: usize = 20;

    /// The 32-bit test programs ran out of address space for threads: every test's App left its
    /// own behind. Counted in a program of its own (this test alone, started again), where no
    /// other test starts any: Apps made and dropped leave less than one thread each, and nothing
    /// in the data folder, though their lists had changes to save.
    #[test]
    fn a_tests_app_ends_with_its_threads_and_saves_nothing() {
        if std::env::var_os(CHILD).is_some() {
            return apps_made_and_dropped();
        }
        let data = tempfile::tempdir().unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "app::testapp::tests::a_tests_app_ends_with_its_threads_and_saves_nothing",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, "1")
            .env("MDM_DATA_DIR", data.path())
            .output()
            .unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "{said}");
        assert!(said.contains("1 passed"), "the child ran no test: {said}");
        let left: Vec<_> = std::fs::read_dir(data.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert!(left.is_empty(), "written by a test's App: {left:?}");
    }

    fn apps_made_and_dropped() {
        let before = threads();
        let apps: Vec<TestApp> = (0..APPS)
            .map(|n| {
                let loaded = store::Loaded {
                    next_id: 1,
                    items: Vec::new(),
                    columns: None,
                    settings: Default::default(),
                    queues: Vec::new(),
                };
                let rt = if n % 2 == 0 {
                    TestRuntime::idle()
                } else {
                    TestRuntime::running(1)
                };
                let mut app = TestApp::new(rt, loaded, crate::Start::Shown);
                app.dirty = true;
                app
            })
            .collect();
        let with = threads();
        assert!(
            with >= before + APPS,
            "{before} threads, {with} with {APPS} Apps: they aren't counted"
        );
        drop(apps);
        // What the first App starts for the whole program (fewer than the Apps) may stay.
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            let left = threads();
            if left < before + APPS {
                break;
            }
            assert!(
                Instant::now() < end,
                "{before} threads before, {with} with {APPS} Apps, {left} once they were dropped"
            );
            std::thread::sleep(Duration::from_millis(10)); // sleep-ok: polls the threads' end, with a deadline
        }
    }
}
