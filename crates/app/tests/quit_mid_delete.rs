//! Thousands of downloads deleted with their files, and MDM ended in the middle of it: their rows
//! are off the list by then, so the files left on the disk were nobody's any more. The real app,
//! headless, with a data folder and a download folder of its own: killed as soon as its list is
//! saved without the rows, then started again. The next start deletes the rest, and nothing else.
//! The same for one torrent of thousands of files.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const MANY: usize = 3_000;
/// A torrent's files go without a look at each, so more of them: with 3,000 all were gone before
/// the list was saved.
const TORRENT_FILES: usize = 12_000;
/// A deadlock breaker for waits on the app, never the time a check is about.
const STUCK: Duration = Duration::from_secs(120);

/// A program ended with the test, whatever happens.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// This build's app, or another build's given by `MDM_TEST_APP` (one from before a fix, to see
/// the check fail there).
fn app(data: &Path) -> Command {
    let mut c = Command::new(
        std::env::var_os("MDM_TEST_APP")
            .unwrap_or_else(|| env!("CARGO_BIN_EXE_misterdownloadmanager").into()),
    );
    c.env("MDM_DATA_DIR", data)
        .env("MDM_REMOTE", "off")
        .env("MDM_LOOPBACK_ONLY", "1")
        .env("MDM_OFFSCREEN", "1")
        .stdout(Stdio::null());
    c
}

fn headless(data: &Path, downloads: &Path) -> Running {
    let mut c = app(data);
    c.args(["--headless", "--data"])
        .arg(data)
        .arg("--downloads")
        .arg(downloads);
    Running(c.spawn().unwrap())
}

fn names(dir: &Path) -> BTreeSet<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

/// `what` until it holds, looked at often; whether it did within `most`.
fn until(most: Duration, mut what: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + most;
    while !what() {
        if Instant::now() > end {
            return false;
        }
        // sleep-ok: a poll interval
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

/// MDM with these rows in its list, all of them deleted with their files, and killed as soon as
/// its list is saved without them.
fn killed_in_the_middle_of_a_delete(data: &Path, downloads: &Path, items: Vec<serde_json::Value>) {
    let many = items.len();
    let settings = serde_json::json!({
        "update_check": false, "helpers_asked": true, "language_asked": true,
        "extension_never_ask": true, "automation_api": true, "delete_for_good": true,
        "torrent_dht": false, "torrent_lsd": false, "torrent_upnp": false,
        "torrent_incoming": false,
    });
    let list = data.join("downloads.json");
    let whole = serde_json::json!({
        "next_id": many + 1, "items": items, "version": 2, "settings": settings,
    });
    std::fs::write(&list, whole.to_string()).unwrap();
    let rows = || -> Option<usize> {
        let list: serde_json::Value = serde_json::from_slice(&std::fs::read(&list).ok()?).ok()?;
        Some(list["items"].as_array()?.len())
    };

    let first = headless(data, downloads);
    // It answers once it has started: asked again until then.
    let deleted = until(STUCK, || {
        let mut ask = app(data);
        ask.args(["--cli", "delete"])
            .args((1..=many).map(|id| id.to_string()))
            .stderr(Stdio::null());
        ask.status().unwrap().success()
    });
    assert!(deleted, "the delete never reached the app");
    assert!(until(STUCK, || rows() == Some(0)), "rows: {:?}", rows());
    drop(first);
}

#[test]
fn files_left_by_an_end_in_the_middle_of_a_delete_go_at_the_next_start() {
    let root = tempfile::tempdir().unwrap();
    let (data, downloads) = (root.path().join("data"), root.path().join("downloads"));
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&downloads).unwrap();
    let items: Vec<serde_json::Value> = (1..=MANY)
        .map(|id| {
            let name = format!("Lesson {id:05} of a long course.mp4");
            std::fs::write(downloads.join(&name), b"downloaded").unwrap();
            serde_json::json!({
                "id": id, "url": format!("http://127.0.0.1:9/{id}"), "file_name": name,
                "dest": downloads.join(&name), "size": 10, "downloaded": 10, "status": "Complete",
                "category": "Video", "description": "", "last_try": "2026-12-20 10:00:00",
                "error": null, "resumable": true, "video": { "selector": "best" },
            })
        })
        .collect();
    std::fs::write(downloads.join("notes.txt"), b"the person's").unwrap();
    killed_in_the_middle_of_a_delete(&data, &downloads, items);
    let at_the_end = names(&downloads).len() - 1;

    // One of those left is given to another file meanwhile.
    let taken = (names(&downloads).into_iter()).rfind(|n| n.ends_with(".mp4"));
    let mut stays = BTreeSet::from(["notes.txt".to_owned()]);
    if let Some(name) = taken {
        std::fs::remove_file(downloads.join(&name)).unwrap();
        std::fs::write(downloads.join(&name), b"the person's own").unwrap();
        stays.insert(name);
    }
    let second = headless(&data, &downloads);
    until(Duration::from_secs(60), || names(&downloads) == stays);
    drop(second);
    let left = names(&downloads);
    assert!(
        left == stays,
        "of {MANY} deleted downloads' files, {at_the_end} were left as MDM ended and {} after its \
         next start",
        left.difference(&stays).count()
    );
}

/// One torrent of thousands of files (from a list older than MDM's records of what a torrent
/// made: those are in torrents.rs's own tests), in a folder with a file of the person's.
#[tokio::test]
async fn a_torrents_files_left_by_an_end_in_the_middle_go_at_the_next_start() {
    use mdm_torrent::librqbit;
    let root = tempfile::tempdir().unwrap();
    let (data, downloads) = (root.path().join("data"), root.path().join("downloads"));
    let folder = downloads.join("Long course");
    std::fs::create_dir_all(data.join("torrents").join("files")).unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    for n in 1..=TORRENT_FILES {
        std::fs::write(folder.join(format!("Lesson {n:05}.mp4")), n.to_string()).unwrap();
    }
    let made = librqbit::create_torrent(
        &folder,
        librqbit::CreateTorrentOptions {
            name: Some("Long course"),
            trackers: Vec::new(),
            piece_length: Some(64 << 10),
        },
        &librqbit::spawn_utils::BlockingSpawner::new(2),
    )
    .await
    .unwrap();
    let hash = made.info_hash().as_string();
    let file = data.join("torrents").join("files");
    let file = file.join(format!("{hash}.torrent"));
    std::fs::write(&file, made.as_bytes().unwrap()).unwrap();
    std::fs::write(folder.join("notes.txt"), b"the person's").unwrap();
    let row = serde_json::json!({
        "id": 1, "url": format!("magnet:?xt=urn:btih:{hash}"), "file_name": "Long course",
        "dest": folder, "size": 10, "downloaded": 10, "status": "Complete",
        "category": "Video", "description": "", "last_try": "2026-12-20 10:00:00",
        "error": null, "resumable": true,
        "torrent": { "hash": hash, "files": null, "folder": folder },
    });
    killed_in_the_middle_of_a_delete(&data, &downloads, vec![row]);
    let at_the_end = names(&folder).len() - 1;

    let taken = (names(&folder).into_iter()).rfind(|n| n.ends_with(".mp4"));
    let mut stays = BTreeSet::from(["notes.txt".to_owned()]);
    if let Some(name) = taken {
        std::fs::remove_file(folder.join(&name)).unwrap();
        std::fs::write(folder.join(&name), b"the person's own").unwrap();
        stays.insert(name);
    }
    let second = headless(&data, &downloads);
    let gone = || names(&folder) == stays && !file.exists();
    until(Duration::from_secs(60), gone);
    drop(second);
    let left = names(&folder);
    assert!(
        left == stays && !file.exists(),
        "of a deleted torrent's {TORRENT_FILES} files, {at_the_end} were left as MDM ended and {} after \
         its next start",
        left.difference(&stays).count()
    );
}
