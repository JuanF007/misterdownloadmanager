//! The aria2 RPC server's side in the app (#2171; the server is crates/aria2): starting it as
//! Options says, and answering its questions ([`mdm_ipc::aria2::Ask`]) from the list: every
//! download as aria2's programs see it, adds with their options, and actions by GID. A child
//! module of `app` (as `phone`), so it acts through the App's own methods: a download added so
//! is added, started, queued, paused and removed exactly as the list's own are.
//!
//! What only aria2 has is kept here: the GIDs (saved with each download, `Item::aria2`), the
//! downloads removed by `aria2.remove` (their results, until purged), and the torrents whose
//! files are being looked up. Downloads from a private window are never shown to aria2's
//! programs.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use mdm_ipc::aria2::{Act, Acted, Add, Answer, Ask, Change, Global, Row, Snapshot, TorrentRow};

use super::App;
use crate::model::{Aria2Tag, Category, Item, Status};
use crate::settings::Settings;

/// The removed and failed results kept (aria2's own `--max-download-result` default).
const RESULTS: usize = 1000;

/// What the app keeps for aria2's programs besides the list (memory only, as aria2 keeps
/// its results).
#[derive(Default)]
pub struct Rpc {
    /// Downloads `aria2.remove` took off the list: their last row, `removed`, oldest first.
    removed: VecDeque<Row>,
    /// Torrents whose look-up (a magnet link's files) failed: `error`.
    failed: VecDeque<Row>,
    /// Torrents being looked up: `active`, their files unknown yet.
    pending: Vec<Row>,
    /// Running downloads `aria2.remove` stopped: off the list once they have.
    remove_after_stop: Vec<u64>,
}

/// An add of a torrent whose files are being looked up ([`crate::remote::Lookup::aria2`]).
#[derive(Clone, Debug, Default)]
pub struct Lookup {
    pub gid: String,
    /// `select-file`: the files to download (None: all).
    pub files: Option<Vec<usize>>,
    /// `pause`: added paused.
    pub pause: bool,
}

/// A new secret: 128 random bits from the system's generator, in hex.
pub fn new_secret() -> String {
    mdm_remote::devices::random(16)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A secret the user typed is taken when it has at least this many characters (MDM's own are
/// 32).
pub const MIN_SECRET: usize = 16;

/// The server for `settings`, started (or not) as they say.
pub fn start(
    rt: &tokio::runtime::Handle,
    sink: mdm_ipc::Sink,
    settings: &Settings,
) -> mdm_aria2::Server {
    let server = mdm_aria2::Server::new(
        rt.clone(),
        std::sync::Arc::new(mdm_aria2::SinkBackend(sink)),
        crate::help::VERSION,
    );
    server.apply(config(settings));
    server
}

/// Where and whether to listen, from `settings`: 127.0.0.1, and with the local network allowed,
/// the remote control's Listen on addresses (every local network address by default).
pub fn config(settings: &Settings) -> mdm_aria2::Config {
    let network = if settings.aria2_network {
        let listen = settings.remote_listen.trim();
        // Remote's "this computer only" leaves nothing more.
        mdm_remote::addrs::chosen(listen, &mdm_engine::net::adapters())
            .into_iter()
            .filter(|ip| !ip.is_loopback())
            .collect()
    } else {
        Vec::new()
    };
    let remote = crate::remote::config(settings);
    mdm_aria2::Config {
        on: settings.aria2_on,
        port: settings.aria2_port,
        network,
        hosts: remote.hosts,
        secret: settings.aria2_token.trim().to_owned(),
        pages: settings.aria2_pages,
        ..Default::default()
    }
}

/// A path as aria2 writes it in its answers: with `/` between its names on Windows too, as
/// aria2's programs split it (AriaNg names a download by what follows the last `/`).
fn slashed(p: &Path) -> String {
    let s = p.to_string_lossy();
    if cfg!(windows) {
        s.replace('\\', "/")
    } else {
        s.into_owned()
    }
}

/// Whether `dir` is `root` or inside it, by its components (no `..` taken), without regard to
/// case on Windows.
fn inside(dir: &Path, root: &Path) -> bool {
    use std::path::Component;
    if dir
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return false;
    }
    let norm = |p: &Path| -> Vec<String> {
        p.components()
            .filter(|c| !matches!(c, Component::CurDir))
            .map(|c| {
                let s = c.as_os_str().to_string_lossy().into_owned();
                if cfg!(windows) { s.to_lowercase() } else { s }
            })
            .collect()
    };
    let (d, r) = (norm(dir), norm(root));
    !r.is_empty() && d.len() >= r.len() && d[..r.len()] == r[..]
}

/// What a path starts with on Windows: a network share (`\\host\share`, `\\?\UNC\…`), a
/// device (`\\.\…`), or another `\\?\` path. None elsewhere, and for a plain `C:\…`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Root {
    Share,
    Device,
    Verbatim,
}

fn root_of(p: &Path) -> Option<Root> {
    use std::path::{Component, Prefix};
    match p.components().next() {
        Some(Component::Prefix(pre)) => match pre.kind() {
            Prefix::UNC(..) | Prefix::VerbatimUNC(..) => Some(Root::Share),
            Prefix::DeviceNS(..) => Some(Root::Device),
            Prefix::Verbatim(..) | Prefix::VerbatimDisk(..) => Some(Root::Verbatim),
            Prefix::Disk(..) => None,
        },
        _ => None,
    }
}

/// Why an add's `dir` is refused, given MDM's download folders (`roots`). A program on this
/// computer (`local`) may choose any folder, as MDM's command line can, but a network share only
/// when it is one of `roots` (or inside one), and never a device. Everyone else (a web page, a
/// browser add-on, the local network) only `roots` or a folder inside one, and never a share,
/// device or `\\?\` path, even one of them: the folder rule of the local network.
fn dir_refused(dir: &Path, local: bool, roots: &[PathBuf]) -> Option<&'static str> {
    let ours = roots.iter().any(|r| inside(dir, r));
    match (root_of(dir), local) {
        (Some(Root::Device), _) => Some("dir: a device's path isn't a folder"),
        (Some(_), false) => Some("dir: a network share isn't taken from here"),
        (Some(Root::Share), true) if !ours => {
            Some("dir: a network share must be one of MDM's download folders")
        }
        (_, false) if !ours => Some(
            "dir: from a web page, a browser add-on or the local network, it must be one of MDM's download folders",
        ),
        _ => None,
    }
}

/// aria2's status of `i` (`queued`: it waits in a running queue).
fn status_of(i: &Item, queued: bool) -> &'static str {
    let live = i.live.is_some();
    match i.status {
        // A torrent sharing after it finished runs still.
        Status::Complete if live && i.torrent.is_some() => "active",
        Status::Complete => "complete",
        _ if live => "active",
        Status::Error => "error",
        Status::Queued => "waiting",
        _ if queued => "waiting",
        Status::Stopped | Status::Downloading => "paused",
    }
}

/// aria2's code for a failure, from what MDM says of it (its exit statuses: 3 not found, 24
/// not authorized, 9 disk full, 19 name not resolved, 2 time-out, 6 network, 1 the rest).
fn error_code(why: &str) -> u8 {
    let w = why.to_ascii_lowercase();
    if w.contains("404") || w.contains("not found") || w.contains("410") {
        3
    } else if w.contains("401") || w.contains("403") || w.contains("authoriz") {
        24
    } else if w.contains("disk") && (w.contains("full") || w.contains("space")) {
        9
    } else if w.contains("resolve") || w.contains("dns") {
        19
    } else if w.contains("timed out") || w.contains("time-out") || w.contains("timeout") {
        2
    } else if w.contains("connect") || w.contains("network") {
        6
    } else {
        1
    }
}

impl App {
    /// The aria2 RPC's question `ask`, answered as JSON ([`Answer`]); refused while it is off.
    pub(super) fn aria2_answer(&mut self, ask: &Ask) -> String {
        let answer = if !self.settings.aria2_on {
            Answer::Error("the aria2 RPC is off in MDM".into())
        } else {
            match ask {
                Ask::List => Answer::Snapshot(self.aria2_snapshot()),
                Ask::Add(add) => self.aria2_add(add),
                Ask::Act { act, gids } => self.aria2_act(*act, gids),
                Ask::Change { gid, change } => self.aria2_change(gid.as_deref(), change),
            }
        };
        serde_json::to_string(&answer).unwrap_or_default()
    }

    /// Download `i`'s GID.
    fn aria2_gid(i: &Item) -> String {
        i.aria2
            .as_ref()
            .and_then(|t| t.gid.clone())
            .unwrap_or_else(|| mdm_ipc::aria2::gid_of(i.id))
    }

    /// The downloads aria2's programs see: the list's (but a private window's, those cleared
    /// from their view and those being removed), the torrents being looked up, the failed
    /// look-ups and the removed downloads.
    fn aria2_snapshot(&mut self) -> Snapshot {
        // A download cleared from aria2's view while finished is shown again once it runs again.
        for i in &mut self.items {
            if let Some(t) = &mut i.aria2
                && t.hidden
                && (i.live.is_some() || !matches!(i.status, Status::Complete | Status::Error))
            {
                t.hidden = false;
                self.dirty = true;
            }
        }
        let running: std::collections::HashSet<u64> = self
            .queues
            .iter()
            .filter(|q| q.running)
            .flat_map(|q| q.items.iter().copied())
            .collect();
        let max_connections = self.aria2_max_connections();
        let torrents = self.torrent_host.get();
        let mut rows = Vec::new();
        for i in &self.items {
            if i.private_window || self.aria2.remove_after_stop.contains(&i.id) {
                continue;
            }
            let status = status_of(i, running.contains(&i.id));
            if matches!(status, "complete" | "error") && i.aria2.as_ref().is_some_and(|t| t.hidden)
            {
                continue;
            }
            let mut uri = i.url.clone();
            let _ = uri.set_password(None);
            let connections = match (&i.torrent, &i.snap) {
                _ if i.live.is_none() => 0,
                (Some(t), _) => t.peers as u32,
                (None, Some(s)) => s.connections.len() as u32,
                _ => 0,
            };
            let torrent = i.torrent.as_ref().map(|t| {
                let files = torrents
                    .as_ref()
                    .and_then(|s| s.seen_files(&t.hash))
                    .map(|(files, _, _)| {
                        files
                            .iter()
                            .enumerate()
                            .filter(|(_, f)| !f.padding)
                            .map(|(n, f)| {
                                let chosen = t.files.as_ref().is_none_or(|c| c.contains(&n));
                                (slashed(&t.folder.join(&f.path)), f.size, chosen)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                TorrentRow {
                    hash: t.hash.clone(),
                    name: i.file_name.clone(),
                    files,
                    seeder: i.status == Status::Complete,
                    metadata: false,
                }
            });
            let error = (i.status == Status::Error).then(|| i.error.clone().unwrap_or_default());
            rows.push(Row {
                gid: Self::aria2_gid(i),
                id: Some(i.id),
                status: status.into(),
                uri: uri.to_string(),
                dir: i.dest.parent().map(slashed).unwrap_or_default(),
                path: slashed(&i.dest),
                name: i.file_name.clone(),
                total: i.size.unwrap_or(0),
                done: i.downloaded,
                speed: if i.live.is_some() { i.rate() as u64 } else { 0 },
                up_speed: i.torrent.as_ref().map_or(0, |t| t.up_speed as u64),
                uploaded: i.torrent.as_ref().map_or(0, |t| t.uploaded),
                connections,
                error_code: error.as_deref().map_or(0, error_code),
                error,
                limit: i.own_limit,
                connections_set: i
                    .own
                    .connections
                    .unwrap_or(self.settings.max_connections)
                    .clamp(1, max_connections),
                torrent,
            });
        }
        rows.extend(self.aria2.pending.iter().cloned());
        rows.extend(self.aria2.failed.iter().cloned());
        rows.extend(self.aria2.removed.iter().cloned());
        let speed: f64 = self
            .items
            .iter()
            .filter(|i| i.live.is_some())
            .map(|i| i.rate())
            .sum();
        let up_speed: f64 = self
            .items
            .iter()
            .filter_map(|i| i.torrent.as_ref())
            .map(|t| t.up_speed)
            .sum();
        let s = &self.settings;
        Snapshot {
            rows,
            global: Global {
                speed: speed as u64,
                up_speed: up_speed as u64,
                dir: slashed(&s.save_dir(Category::General, &self.downloads)),
                max_concurrent: self.queues.first().map_or(1, |q| q.files_at_once),
                limit: if s.global_limit_on {
                    s.global_limit_kb.max(1) * 1024
                } else {
                    0
                },
                connections: s.max_connections,
                max_connections,
                version: crate::help::VERSION.to_owned(),
            },
        }
    }

    /// The most connections a download may have (Options → Connection).
    fn aria2_max_connections(&self) -> u32 {
        if self.settings.many_connections {
            mdm_engine::download::MAX_CONNECTIONS_UNLOCKED
        } else {
            mdm_engine::download::MAX_CONNECTIONS
        }
    }

    /// Whether `gid` names a download already (aria2's programs may choose one).
    fn aria2_gid_taken(&self, gid: &str) -> bool {
        self.items.iter().any(|i| Self::aria2_gid(i) == gid)
            || self
                .aria2
                .pending
                .iter()
                .chain(&self.aria2.failed)
                .chain(&self.aria2.removed)
                .any(|r| r.gid == gid)
    }

    /// MDM's download folders: the default one and each category's ([`dir_refused`]).
    fn aria2_roots(&self) -> Vec<PathBuf> {
        let mut roots = vec![self.downloads.clone()];
        roots.extend(
            Category::all()
                .into_iter()
                .map(|c| self.settings.category_dir(c, &self.downloads)),
        );
        roots
    }

    /// `aria2.addUri` / `aria2.addTorrent`: added as a silent command line's download is (its
    /// category by its type, Options' folder unless `dir`), with the request's own settings
    /// (headers, User-Agent, proxy, connections, speed limit), started now unless `pause`.
    fn aria2_add(&mut self, a: &Add) -> Answer {
        let fail = |e: &str| Answer::Error(e.to_owned());
        if self.aria2_gid_taken(&a.gid) {
            return fail("this GID is in use");
        }
        if let Some(uri) = &a.uri
            && let Some(why) = crate::edition::refused(uri)
        {
            return Answer::Error(why);
        }
        if let Some(d) = &a.dir
            && let Some(why) = dir_refused(d, a.local, &self.aria2_roots())
        {
            return fail(why);
        }
        let torrent = match (&a.torrent, &a.uri) {
            (Some(bytes), _) => Some((mdm_torrent::Source::File(bytes.clone()), false)),
            (None, Some(u)) => mdm_torrent::Source::magnet(u.trim()).map(|m| (m, true)),
            _ => None,
        };
        if let Some((source, from_magnet)) = torrent {
            let name = match &source {
                mdm_torrent::Source::File(_) => "torrent".to_owned(),
                _ => a
                    .uri
                    .as_deref()
                    .and_then(|u| url::Url::parse(u).ok())
                    .and_then(|u| {
                        u.query_pairs()
                            .find(|(k, _)| k == "dn" || k == "xt")
                            .map(|(_, v)| v.into_owned())
                    })
                    .unwrap_or_else(|| "magnet".into()),
            };
            let slot = self.look_up_torrent(source);
            self.remote_torrents.push(crate::remote::Lookup {
                slot,
                category: None,
                queue: None,
                start: false,
                from_magnet,
                dir: a.dir.clone(),
                group: None,
                tell: false,
                aria2: Some(Lookup {
                    gid: a.gid.clone(),
                    files: a.select.clone(),
                    pause: a.pause,
                }),
            });
            self.aria2.pending.push(Row {
                gid: a.gid.clone(),
                status: "active".into(),
                uri: a.uri.clone().unwrap_or_default(),
                dir: a.dir.as_deref().map(slashed).unwrap_or_default(),
                name: name.clone(),
                torrent: Some(TorrentRow {
                    name,
                    metadata: true,
                    ..Default::default()
                }),
                ..Default::default()
            });
            return Answer::Gid(a.gid.clone());
        }
        let Some(url) = a
            .uri
            .as_deref()
            .and_then(|u| url::Url::parse(u.trim()).ok())
            .filter(mdm_engine::supported)
        else {
            return fail("not an address MDM downloads");
        };
        // Its own request: a Referer or User-Agent given as a header goes where those go, in the
        // option's place when both are given, as aria2 sends them (#3278).
        let mut headers = Vec::new();
        let (mut referer, mut user_agent) = (a.referer.clone(), a.user_agent.clone());
        for (k, v) in &a.headers {
            if k.eq_ignore_ascii_case("referer") {
                referer = Some(v.clone());
            } else if k.eq_ignore_ascii_case("user-agent") {
                user_agent = Some(v.clone());
            } else {
                headers.push((k.clone(), v.clone()));
            }
        }
        let cmd = mdm_ipc::Command {
            url: Some(url.to_string()),
            referer: referer.clone(),
            user_agent: user_agent.clone(),
            checksum: a.checksum.clone(),
            silent: true,
            ..Default::default()
        };
        if let Err((_, why)) = super::add_checksum(&cmd) {
            return fail(why);
        }
        // A plain file name only (no folder in it): the folder is `dir`'s or Options'.
        let given = a
            .out
            .as_deref()
            .map(mdm_engine::naming::sanitize)
            .filter(|n| !n.is_empty() && n != "download");
        let name = given.clone().unwrap_or_else(|| {
            mdm_engine::naming::sanitize(&mdm_engine::naming::file_name(None, &url))
        });
        let category = Category::of_download(&name, url.as_str(), &cmd);
        let dir: PathBuf = a
            .dir
            .clone()
            .unwrap_or_else(|| self.settings.save_dir(category, &self.downloads));
        // Numbered on as it starts if the name is taken then (#743): no disk here.
        let dest = mdm_engine::naming::guess(&dir, &name);
        let max = self.aria2_max_connections();
        let id = self.push_item(
            url,
            dest,
            category,
            String::new(),
            None,
            None,
            cmd,
            // i18n: where a download came from (its Properties): a program that speaks aria2's RPC (AriaNg, a browser add-on, a script)
            crate::i18n::mark("from an aria2 program"),
        );
        self.name_guessed(id, given.is_none());
        self.number_at_start(id);
        if let Some(item) = self.item(id) {
            item.own.user_agent = user_agent;
            item.own.headers = headers;
            item.own.proxy = a.proxy.clone();
            item.own.connections = a.connections.map(|c| c.clamp(1, max));
            item.own_limit = a.limit;
            item.aria2 = Some(Aria2Tag {
                gid: Some(a.gid.clone()),
                hidden: false,
            });
            if a.pause {
                item.status = Status::Stopped;
            }
        }
        if !a.pause {
            self.start(id, false);
        }
        self.dirty = true;
        Answer::Gid(a.gid.clone())
    }

    /// A torrent an aria2 program added was looked up: `id` its download (None: it went to a
    /// debrid account, or wasn't added), or why it failed.
    pub(super) fn aria2_looked_up(&mut self, l: &Lookup, got: Result<Option<u64>, String>) {
        let Some(at) = self.aria2.pending.iter().position(|r| r.gid == l.gid) else {
            return;
        };
        let mut row = self.aria2.pending.remove(at);
        match got {
            Ok(Some(id)) => {
                if let Some(item) = self.item(id) {
                    item.aria2 = Some(Aria2Tag {
                        gid: Some(l.gid.clone()),
                        hidden: false,
                    });
                }
                if l.pause {
                    for q in &mut self.queues {
                        q.items.retain(|x| *x != id);
                    }
                    if let Some(item) = self.item(id)
                        && item.live.is_none()
                    {
                        item.status = Status::Stopped;
                    }
                }
                self.dirty = true;
            }
            Ok(None) => {}
            Err(e) => {
                row.status = "error".into();
                row.error_code = 1;
                row.error = Some(e);
                if let Some(t) = &mut row.torrent {
                    t.metadata = false;
                }
                self.aria2.failed.push_back(row);
                while self.aria2.failed.len() > RESULTS {
                    self.aria2.failed.pop_front();
                }
            }
        }
    }

    /// Each frame: the downloads `aria2.remove` stopped go off the list once they have.
    pub(super) fn aria2_tick(&mut self) {
        if self.aria2.remove_after_stop.is_empty() {
            return;
        }
        let stopped: Vec<u64> = self
            .aria2
            .remove_after_stop
            .iter()
            .copied()
            .filter(|id| {
                self.items
                    .iter()
                    .find(|i| i.id == *id)
                    .is_none_or(|i| i.live.is_none())
            })
            .collect();
        if stopped.is_empty() {
            return;
        }
        self.aria2
            .remove_after_stop
            .retain(|id| !stopped.contains(id));
        // A torrent its session is busy with is tried again at the next frame.
        if let Ok(r) = self.act("remove", &stopped) {
            for s in r.skipped.into_iter().filter(|s| s.why == "busy") {
                self.aria2.remove_after_stop.push(s.id);
            }
        }
    }

    /// Remember download `id`'s last row as removed (`aria2.remove`).
    fn aria2_keep_removed(&mut self, mut row: Row) {
        row.status = "removed".into();
        row.id = None;
        row.speed = 0;
        row.up_speed = 0;
        row.connections = 0;
        self.aria2.removed.push_back(row);
        while self.aria2.removed.len() > RESULTS {
            self.aria2.removed.pop_front();
        }
    }

    fn aria2_act(&mut self, act: Act, gids: &[String]) -> Answer {
        match act {
            Act::PauseAll => {
                // MDM's Stop All: every download stops, and the queues with them (else a running
                // queue would start its next ones at once).
                self.stop_all();
                self.dirty = true;
                return Answer::Ok;
            }
            Act::UnpauseAll => {
                let ids: Vec<u64> = self
                    .items
                    .iter()
                    .filter(|i| {
                        i.live.is_none() && i.status == Status::Stopped && !i.private_window
                    })
                    .map(|i| i.id)
                    .collect();
                let _ = self.act("start", &ids);
                return Answer::Ok;
            }
            Act::Purge => {
                for i in &mut self.items {
                    if i.live.is_none() && matches!(i.status, Status::Complete | Status::Error) {
                        i.aria2.get_or_insert_with(Default::default).hidden = true;
                    }
                }
                self.aria2.removed.clear();
                self.aria2.failed.clear();
                self.dirty = true;
                return Answer::Ok;
            }
            _ => {}
        }
        let snap = self.aria2_snapshot();
        let mut acted = Acted::default();
        for gid in gids {
            let Some(row) = snap.rows.iter().find(|r| &r.gid == gid).cloned() else {
                acted.skipped.push((gid.clone(), "no such download".into()));
                continue;
            };
            match self.aria2_act_one(act, &row) {
                Ok(()) => acted.done.push(gid.clone()),
                Err(why) => acted.skipped.push((gid.clone(), why.into())),
            }
        }
        self.dirty = true;
        Answer::Acted(acted)
    }

    fn aria2_act_one(&mut self, act: Act, row: &Row) -> Result<(), &'static str> {
        let status = row.status.as_str();
        let Some(id) = row.id else {
            // A torrent being looked up, a failed look-up, a removed download.
            return match (act, status) {
                (Act::Remove, "active") => {
                    let gid = row.gid.clone();
                    self.remote_torrents
                        .retain(|l| l.aria2.as_ref().is_none_or(|a| a.gid != gid));
                    self.aria2.pending.retain(|r| r.gid != gid);
                    self.aria2_keep_removed(row.clone());
                    Ok(())
                }
                (Act::Forget, "error" | "removed") => {
                    self.aria2.failed.retain(|r| r.gid != row.gid);
                    self.aria2.removed.retain(|r| r.gid != row.gid);
                    Ok(())
                }
                _ => Err("not now: its files are being looked up"),
            };
        };
        let done = |r: Result<mdm_ipc::api::ActAnswer, mdm_ipc::api::ErrorAnswer>| match r {
            Ok(a) if a.done.contains(&id) => Ok(()),
            _ => Err("MDM could not do it now"),
        };
        match (act, status) {
            (Act::Pause, "active") => done(self.act("pause", &[id])),
            (Act::Pause, "paused") => Ok(()),
            (Act::Pause, "waiting") => {
                // Out of the queues it waits in: it doesn't start until unpaused.
                for q in &mut self.queues {
                    q.items.retain(|x| *x != id);
                }
                if let Some(i) = self.item(id) {
                    i.status = Status::Stopped;
                }
                Ok(())
            }
            (Act::Pause, _) => Err("it isn't running or waiting"),
            (Act::Unpause, "paused" | "waiting") => done(self.act("start", &[id])),
            (Act::Unpause, _) => Err("it isn't paused"),
            (Act::Remove, "complete" | "error") => {
                Err("it is finished: aria2.removeDownloadResult clears it")
            }
            (Act::Remove, "active") => {
                done(self.act("pause", &[id]))?;
                self.aria2.remove_after_stop.push(id);
                self.aria2_keep_removed(row.clone());
                Ok(())
            }
            (Act::Remove, _) => {
                done(self.act("remove", &[id]))?;
                self.aria2_keep_removed(row.clone());
                Ok(())
            }
            (Act::Forget, "complete" | "error") => {
                if let Some(i) = self.item(id) {
                    i.aria2.get_or_insert_with(Default::default).hidden = true;
                }
                Ok(())
            }
            (Act::Forget, _) => Err("it isn't finished"),
            _ => Err("not an action on one download"),
        }
    }

    /// `aria2.changeOption` (one download, `gid`) or `aria2.changeGlobalOption`.
    fn aria2_change(&mut self, gid: Option<&str>, c: &Change) -> Answer {
        let Some(gid) = gid else {
            if let Some(limit) = c.limit {
                self.settings.global_limit_on = limit > 0;
                if limit > 0 {
                    self.settings.global_limit_kb = limit.div_ceil(1024).max(1);
                }
                self.apply_global_limit();
                self.apply_speed_limit();
            }
            if let (Some(n), Some(q)) = (c.max_concurrent, self.queues.first_mut()) {
                q.files_at_once = n.max(1);
            }
            self.dirty = true;
            return Answer::Ok;
        };
        let max = self.aria2_max_connections();
        let global = self.settings.speed_limit();
        let Some(item) = self
            .items
            .iter_mut()
            .find(|i| !i.private_window && Self::aria2_gid(i) == gid)
        else {
            return Answer::Error("no such download".into());
        };
        if let Some(limit) = c.limit {
            item.own_limit = (limit > 0).then_some(limit);
            if let Some(l) = &item.live {
                l.dl.set_speed_limit(item.own_limit.or(global));
            }
        }
        if let Some(n) = c.connections {
            // From its next start, as its Properties' Connection... does.
            item.own.connections = Some(n.clamp(1, max));
        }
        self.dirty = true;
        Answer::Ok
    }

    /// The aria2 RPC as Options say now (started, stopped, moved or given a new secret).
    pub(super) fn aria2_apply(&mut self) {
        if self.settings.aria2_on && self.settings.aria2_token.trim().len() < MIN_SECRET {
            self.settings.aria2_token = new_secret();
            self.dirty = true;
        }
        if let Some(s) = &self.aria2_server {
            s.apply(config(&self.settings));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_inside_the_download_folders() {
        let root = if cfg!(windows) {
            PathBuf::from("C:\\Users\\Ann\\Downloads")
        } else {
            PathBuf::from("/home/ann/Downloads")
        };
        assert!(inside(&root, &root));
        assert!(inside(&root.join("Video").join("new"), &root));
        assert!(!inside(&root.join("..").join("Desktop"), &root));
        assert!(!inside(root.parent().unwrap(), &root));
        let sibling = PathBuf::from(format!("{}2", root.display()));
        assert!(!inside(&sibling, &root));
        if cfg!(windows) {
            assert!(inside(Path::new("c:\\users\\ann\\downloads\\x"), &root));
        }
    }

    #[test]
    fn folders_by_who_asks() {
        let root = if cfg!(windows) {
            PathBuf::from("C:\\Users\\Ann\\Downloads")
        } else {
            PathBuf::from("/home/ann/Downloads")
        };
        let roots = vec![root.clone()];
        let elsewhere = if cfg!(windows) {
            PathBuf::from(
                "C:\\Users\\Ann\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\Startup",
            )
        } else {
            PathBuf::from("/home/ann/.config/autostart")
        };
        // A program here: anywhere on the disk; others: MDM's folders only.
        assert_eq!(dir_refused(&elsewhere, true, &roots), None);
        assert!(dir_refused(&elsewhere, false, &roots).is_some());
        assert_eq!(dir_refused(&root.join("Video"), false, &roots), None);
        if cfg!(windows) {
            let share = PathBuf::from("\\\\fileserver\\drop");
            let verbatim_share = PathBuf::from("\\\\?\\UNC\\fileserver\\drop");
            let device = PathBuf::from("\\\\.\\PhysicalDrive0");
            let verbatim = PathBuf::from("\\\\?\\C:\\Users\\Ann\\Downloads");
            let forward = PathBuf::from("//fileserver/drop");
            for p in [&share, &verbatim_share, &forward] {
                // A share: never from a page, an add-on or the network; from a program here,
                // only one of MDM's folders.
                assert!(dir_refused(p, false, &roots).is_some(), "{p:?}");
                assert!(dir_refused(p, true, &roots).is_some(), "{p:?}");
                assert!(
                    dir_refused(p, false, std::slice::from_ref(&share)).is_some(),
                    "{p:?}"
                );
            }
            // A share that is one of MDM's folders (the user chose it), from a program here.
            assert_eq!(
                dir_refused(&share.join("x"), true, std::slice::from_ref(&share)),
                None
            );
            assert!(dir_refused(&device, true, &roots).is_some());
            // `\\?\` around one of MDM's folders: a program here, yes; anyone else, no.
            assert_eq!(dir_refused(&verbatim, true, &roots), None);
            assert!(dir_refused(&verbatim, false, &roots).is_some());
        }
    }

    #[test]
    fn paths_are_written_with_slashes() {
        if cfg!(windows) {
            assert_eq!(
                slashed(Path::new("C:\\Downloads\\a.bin")),
                "C:/Downloads/a.bin"
            );
        } else {
            assert_eq!(slashed(Path::new("/srv/a.bin")), "/srv/a.bin");
        }
    }

    #[test]
    fn failures_get_aria2_codes() {
        assert_eq!(error_code("HTTP 404 Not Found"), 3);
        assert_eq!(error_code("403 Forbidden"), 24);
        assert_eq!(error_code("The disk is full"), 9);
        assert_eq!(error_code("could not resolve the host name"), 19);
        assert_eq!(error_code("the connection timed out"), 2);
        assert_eq!(error_code("something else"), 1);
    }

    #[test]
    fn secrets_are_long_and_new() {
        let (a, b) = (new_secret(), new_secret());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
        assert!(a.len() >= MIN_SECRET);
    }
}
