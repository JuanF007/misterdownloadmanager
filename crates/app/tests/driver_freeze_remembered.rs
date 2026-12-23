//! #3345: MDM's window froze in wgpu's own wait for the graphics card (no driver's module on the
//! stack, only Windows' wait functions above MDM's program), and the next start drew with
//! Direct3D 12 again. The real app, off the screens (MDM_OFFSCREEN), with a data folder of its
//! own, drawing with Direct3D 12's software renderer taken for a card (`MDM_RENDERER=warp`,
//! `MDM_TEST_SOFTWARE_CARD=1`: the work is the processors', never the computer's graphics card):
//! about [`BUSY_MS`] of work is queued (`/show gpu-busy`), a new window opens though the renderer
//! is still busy (after `renderer.rs` `NEW_WINDOW_WAIT`), and the window freezes in that wait. The
//! freeze report must remember it, and the next start must draw with OpenGL.
//!
//! The report needs the functions' names: here from the build's own debug info (the feature
//! `mdm-crash/native-symbols`), in a release from its published symbols.
//!
//! Windows only: Direct3D 12 is. It opens windows and keeps the processors busy for most of a
//! minute, so it runs on request:
//! `cargo test -p mdm-app --features mdm-crash/native-symbols --test driver_freeze_remembered -- --ignored`.

#![cfg(windows)]

use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const APP: &str = env!("CARGO_BIN_EXE_misterdownloadmanager");

/// How long the renderer is kept busy: the 10 s a new window waits for it, the 8 s a freeze
/// takes, and room for a slow computer.
const BUSY_MS: u64 = 45_000;

/// The app's and its monitor's logs so far (every file of `logs/`).
fn log(data: &Path) -> String {
    let mut all = String::new();
    if let Ok(dir) = std::fs::read_dir(data.join("logs")) {
        for f in dir.flatten() {
            all += &std::fs::read_to_string(f.path()).unwrap_or_default();
        }
    }
    all
}

/// The freeze report's text, once written.
fn freeze_report(data: &Path) -> Option<String> {
    let path = std::fs::read_dir(data.join("crashes"))
        .ok()?
        .flatten()
        .map(|f| f.path())
        .find(|p| p.to_string_lossy().ends_with("-freeze.txt"))?;
    std::fs::read_to_string(path).ok()
}

/// Wait until `done` holds, failing if the app ends first or `wait` passes.
fn wait_until(app: &mut Child, data: &Path, what: &str, wait: Duration, done: impl Fn() -> bool) {
    let until = Instant::now() + wait;
    while !done() {
        if let Some(status) = app.try_wait().unwrap() {
            panic!("the app closed ({status}) before {what}:\n{}", log(data));
        }
        assert!(
            Instant::now() < until,
            "no {what} after {wait:?}:\n{}",
            log(data)
        );
        // sleep-ok: the pause between two looks at the log
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// The app on `data`, off the screens.
fn app(data: &Path) -> Command {
    let mut c = Command::new(APP);
    c.env("MDM_DATA_DIR", data)
        .env("MDM_OFFSCREEN", "1")
        .env("MDM_CRASH_TEST", "1")
        .env_remove("MDM_RENDERER")
        .env_remove("MDM_TEST_SOFTWARE_CARD");
    c
}

/// A second launch with `args`: it hands them to the running app and quits.
fn second_launch(data: &Path, args: &[&str]) {
    let status = app(data).args(args).status().unwrap();
    assert!(status.success(), "second launch {args:?}: {status}");
}

/// End the crash monitor this test's app started (its report window stays open otherwise).
fn end_monitor(data: &Path) {
    let text = log(data);
    let pid = text
        .split("crash monitor (process ")
        .nth(1)
        .and_then(|t| t.split(')').next())
        .and_then(|p| p.parse::<u32>().ok());
    if let Some(pid) = pid {
        let _ = Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .output();
    }
}

/// A data folder and a download folder in `dir`, no first-start questions.
fn data_folder(dir: &Path) -> std::path::PathBuf {
    let data = dir.join("data");
    let files = dir.join("Downloads");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&files).unwrap();
    let settings = serde_json::json!({
        "language": "en", "update_check": false, "helpers_asked": true, "language_asked": true,
        "extension_never_ask": true, "clipboard_autostart": false,
        "torrent_dht": false, "torrent_lsd": false, "torrent_upnp": false,
        "torrent_incoming": false,
        "category_dirs": [["General", files.to_string_lossy()]],
    });
    std::fs::write(
        data.join("downloads.json"),
        serde_json::json!({ "next_id": 1, "items": [], "version": 2, "settings": settings })
            .to_string(),
    )
    .unwrap();
    data
}

/// Start the app on `data` as a user does, wait for its first frame, quit it: its log.
fn start_and_quit(data: &Path) -> String {
    let _ = std::fs::remove_dir_all(data.join("logs"));
    let mut next = app(data).spawn().unwrap();
    let drew = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        wait_until(
            &mut next,
            data,
            "first frame",
            Duration::from_secs(120),
            || log(data).contains("first frame drawn"),
        );
    }));
    second_launch(data, &["/exit"]);
    let until = Instant::now() + Duration::from_secs(60);
    while next.try_wait().unwrap().is_none() && Instant::now() < until {
        // sleep-ok: the pause between two looks at the app's exit
        std::thread::sleep(Duration::from_millis(250));
    }
    let _ = next.kill();
    let _ = next.wait();
    if let Err(e) = drew {
        std::panic::resume_unwind(e);
    }
    let text = log(data);
    for l in text.lines().filter(|l| l.contains("renderer:")) {
        println!("{l}");
    }
    text
}

/// #2729: a display failure made Direct3D 12 and OpenGL fail on a good card the evening before,
/// and MDM drew with WARP for a week and more. The next day's start tries the card again, once.
#[test]
#[ignore = "opens the app's windows (off-screen); needs a graphics card with Direct3D 12"]
fn the_day_after_a_bad_evening_the_card_draws_again() {
    let dir = tempfile::tempdir().unwrap();
    let data = data_folder(dir.path());
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let (card, gl) = (
        data.join("direct3d-failed.txt"),
        data.join("opengl-unfit.txt"),
    );
    let evening = |early: &str| {
        let when = now - 10 * 3_600;
        std::fs::write(
            &card,
            format!("no-first-frame\nno first frame\nwhen={when}\ntries=2{early}"),
        )
        .unwrap();
        std::fs::write(
            &gl,
            format!("no-first-frame\nno first frame\nwhen={when}\ntries=1"),
        )
        .unwrap();
    };
    // Its early try used up: software drawing, as before.
    evening(&format!("\nearly={}", now - 60));
    let text = start_and_quit(&data);
    assert!(
        text.contains("[software]"),
        "the card was tried twice:\n{text}"
    );
    evening("");
    let text = start_and_quit(&data);
    assert!(
        text.contains("drawing with Direct3D 12 on") && !text.contains("[software]"),
        "the card didn't draw:\n{text}"
    );
    assert!(!card.exists(), "a card that drew is still passed over");
}

#[test]
#[ignore = "opens the app's windows (off-screen) with Direct3D 12's WARP; run with --ignored"]
fn a_freeze_waiting_for_the_card_draws_with_opengl_at_the_next_start() {
    let dir = tempfile::tempdir().unwrap();
    let data = data_folder(dir.path());
    let failed = data.join("direct3d-failed.txt");
    let minute = Duration::from_secs(60);

    let mut first = app(&data)
        .env("MDM_RENDERER", "warp")
        .env("MDM_TEST_SOFTWARE_CARD", "1")
        .spawn()
        .unwrap();
    let froze = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        wait_until(&mut first, &data, "first frame", 2 * minute, || {
            let l = log(&data);
            l.contains("first frame drawn") && l.contains("crash reports on")
        });
        second_launch(&data, &["/show", &format!("gpu-busy:{BUSY_MS}")]);
        wait_until(&mut first, &data, "work queued", minute, || {
            log(&data).contains("gpu busy:")
        });
        second_launch(&data, &["/show", "about"]);
        wait_until(&mut first, &data, "freeze report", 2 * minute, || {
            freeze_report(&data).is_some()
        });
        let report = freeze_report(&data).unwrap();
        // Shown with --nocapture: what drew, and the frozen thread's top frames.
        let thread = report.find("-- Window thread").unwrap_or(0);
        for l in report
            .lines()
            .filter(|l| l.starts_with("Drawing with"))
            .chain(report[thread..].lines().take(16))
        {
            println!("  | {l}");
        }
        assert!(
            report.contains("wgpu_hal"),
            "not in wgpu's wait, or no function names (built without mdm-crash/native-symbols?):\n{report}"
        );
        // Remembered as the report is read, before its window has looked anything up.
        let until = Instant::now() + Duration::from_secs(30);
        while !failed.exists() && Instant::now() < until {
            // sleep-ok: the pause between two looks for the file
            std::thread::sleep(Duration::from_millis(250));
        }
        let text = std::fs::read_to_string(&failed).unwrap_or_default();
        println!("direct3d-failed.txt:\n{text}");
        assert!(
            text.starts_with("froze-in-driver\n"),
            "the freeze wasn't remembered ({text:?}):\n{report}"
        );
    }));
    end_monitor(&data);
    let _ = first.kill();
    let _ = first.wait();
    if let Err(e) = froze {
        std::panic::resume_unwind(e);
    }

    // The next start, as a user's: nothing overridden.
    let text = start_and_quit(&data);
    assert!(
        text.contains("failed here before (FrozeInDriver")
            && text.contains("drawing with OpenGL on"),
        "the next start didn't draw with OpenGL:\n{text}"
    );
}
