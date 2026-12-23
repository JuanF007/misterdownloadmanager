//! The crash monitor's process (`--crash-monitor`, started by crash.rs) and its report window.
//!
//! The monitor waits without a window. When MDM crashes, panics or freezes, mdm-crash writes the
//! dump and this window opens: what happened, a box for what the user was doing, the whole report
//! to read, and Send on GitHub (the browser opens the Crash report form filled in; nothing is sent
//! by itself). Behind it, the report is made readable: the release's symbols are fetched when the
//! stacks show bare addresses, and GitHub is searched for the issue already filed for the same
//! problem. An unexplained exit (it may be the system shutting down) is only saved, no window.
//!
//! Automatic reports (#2707, crashsend.rs): for a report that can go by itself, the buttons offer
//! Send automatically beside Send manually (the browser's way), with See what's sent (exactly the
//! payload). Send automatically sends the report with the note at once and keeps the answer:
//! every report after it goes by itself when its window closes. The monitor sends what waits in
//! the outbox at each start.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use egui::{Pos2, Rect, Ui};
use mdm_crash::MonitorArgs;
use mdm_crash::auto::{self, NotSent, Outcome, Payload};
use mdm_crash::github::{self, Found};
use mdm_crash::monitor::{self, Event};
use mdm_crash::protocol::{Kind, Notes};
use mdm_crash::report::{self, Made};

use crate::crashsend::{self, Mode};
use crate::winui::{self, ButtonKind, r};

const CLIENT: [f32; 2] = [620.0, 540.0];
/// The content's right edge and width (16 px margins).
const RIGHT: f32 = CLIENT[0] - 16.0;
const INNER: f32 = CLIENT[0] - 32.0;

pub fn monitor_main(m: MonitorArgs) -> eframe::Result {
    mdm_crash::logs::init(&m.data, mdm_crash::logs::MONITOR);
    tracing::info!(
        "crash monitor (process {}) for {}",
        std::process::id(),
        m.parent
    );
    // Automatic reports that wait (sent offline, or cut off when their window closed).
    crashsend::flush_at_start(m.data.clone());
    let (tx, rx) = channel();
    {
        let (socket, data, tx, failed) = (m.socket.clone(), m.data.clone(), tx.clone(), tx.clone());
        let parent = m.parent;
        std::thread::spawn(move || {
            if let Err(e) = monitor::serve(&socket, &data, parent, tx) {
                // The app can't connect: say so, rather than waiting beside it as a second
                // process that can never report anything.
                let _ = failed.send(Event::ServeFailed(e));
            }
        });
    }
    // An app that died before it connected never disconnects: leave once it is gone. Once it
    // has said something its connection's end says it (`monitor::heard`), and the look every
    // 2 s ends (#3542).
    {
        let parent = m.parent;
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(2));
                if mdm_crash::monitor::heard() {
                    return;
                }
                if !alive(parent) {
                    std::thread::sleep(Duration::from_secs(8));
                    let _ = tx.send(Event::Gone {
                        clean: true,
                        notes: Notes::default(),
                    });
                    return;
                }
            }
        });
    }
    let (dump, kind, notes) = loop {
        match rx.recv() {
            Ok(Event::Dump { path, kind, notes }) => break (Some(path), kind, notes),
            Ok(Event::DumpFailed { kind, notes, error }) => {
                tracing::error!("crash monitor: no dump ({error})");
                break (None, kind, notes);
            }
            Ok(Event::Gone { clean, notes }) => {
                if !clean && notes.session.is_some() {
                    // Kept for a later look, without a window (a shutdown can look the same).
                    let made = report::make(None, Kind::Exit, notes, &m.data, &[]);
                    tracing::warn!("MDM ended unexpectedly: {}", made.path.display());
                }
                return Ok(());
            }
            Ok(Event::Recovered) => {}
            Ok(Event::ServeFailed(e)) => {
                tracing::error!("crash monitor: {e}");
                return Ok(());
            }
            Err(_) => return Ok(()),
        }
    };
    tracing::warn!("crash monitor: {} report", kind.word());

    // The window speaks MDM's language and follows its theme. The language first: the title
    // below is translated before the window exists, and Windows' caption is found by it
    // (`win32::caption_dark` in `update`).
    let settings = crate::store::load().settings;
    // The window waits while a full-screen app, a presentation or the locked screen is on, as
    // MDM's other windows that come up by themselves do (#1773); the dump is written already.
    if settings.hold_popups {
        let mut told = false;
        while let Some(why) = crate::hold::system_waited() {
            if !told {
                told = true;
                tracing::info!("crash monitor: the report waits: {} is on", why.says());
            }
            std::thread::sleep(crate::hold::LOOK_EVERY);
        }
    }
    crate::i18n::set_lang(settings.language.as_deref());
    // And its interface size (#262): the window is made before the zoom applies, so its size is
    // given zoomed (brought inside the screen at its first frame).
    let zoom = crate::scale::startup(settings.interface_size);
    crate::theme::init_smooth_text(settings.smooth_text);
    // View → Font (#1489): the crash report in the interface's own font and text size too.
    crate::theme::set_ui_font(settings.interface_font.clone(), false, false);
    crate::theme::init_text_size(settings.interface_text_size);
    let builder = crate::quiet(
        crate::window_builder()
            .with_title(crate::i18n::os_text(crate::i18n::t(
                "Mister Download Manager crash report",
            )))
            .with_inner_size([CLIENT[0] * zoom, CLIENT[1] * zoom])
            .with_resizable(false)
            .with_maximize_button(false)
            .with_icon(crate::main_icon()),
    );
    let builder = if crate::offscreen() {
        // Where the main window goes too: on a runner's screen (MDM_OFFSCREEN_AT), whose software
        // OpenGL draws nothing off the screens (docs-shots.yml).
        builder.with_position(crate::offscreen_at())
    } else {
        builder
    };
    let options = || eframe::NativeOptions {
        viewport: builder.clone(),
        ..Default::default()
    };
    // What the app draws with (renderer.rs, MDM_RENDERER too), the next way when one can't
    // start. A way the app failed with, or is still starting with (this report may be about it),
    // is passed over: WARP when its Direct3D on the card did, OpenGL when WARP did too; only the
    // app's own starts are watched.
    // View → Draw with → Software too (#2729): a driver that draws the app wrongly draws this
    // window so as well.
    let mut plan = crate::renderer::plan_for(
        settings.renderer,
        crate::renderer::software_asked(settings.software_drawing, &[]),
        crate::renderer::overridden(&[]).as_deref(),
        crate::renderer::Known::suspect(),
    );
    plan.watch.clear();
    plan.gl_checked = false;
    let data = m.data.clone();
    // Whether reports are sent automatically (None: never chosen).
    let consent = auto::consent(&m.data);
    // What goes once the window is gone (an automatic report with its note), set by the window.
    let after_close: Arc<Mutex<Option<Payload>>> = Arc::default();
    let to_send = after_close.clone();
    let shown = crate::renderer::run("misterdownloadmanager-crash", &plan, options, move |cc| {
        crate::scale::start(&cc.egui_ctx, zoom);
        crate::theme::select(&crate::theme::startup_id(&settings.theme), &cc.egui_ctx);
        crate::theme::apply(&cc.egui_ctx);
        crate::theme::language_fonts(&cc.egui_ctx);
        crate::theme::update(
            settings.dark_mode_support,
            settings.always_dark,
            &cc.egui_ctx,
        );
        ReportWindow::new(
            cc.egui_ctx.clone(),
            Job {
                dump,
                kind,
                notes,
                data,
                parent: m.parent,
                id: auto::new_id(),
                consent,
                after_close: to_send,
            },
            rx,
        )
    });
    // The window is gone: its automatic report goes now, for a few seconds at most (what isn't
    // answered by then waits for the next start).
    let last = after_close.lock().ok().and_then(|mut p| p.take());
    if let Some(p) = last {
        let outcome = crashsend::send_after_close(&m.data, &p);
        tracing::info!("automatic report after the window: {outcome:?}");
    }
    shown
}

fn alive(pid: u32) -> bool {
    #[cfg(windows)]
    return crate::win32::process_alive(pid);
    #[cfg(unix)]
    return crate::unix::process_alive(pid);
}

fn end(pid: u32) -> bool {
    #[cfg(windows)]
    return crate::win32::end_process(pid);
    #[cfg(unix)]
    return crate::unix::end_process(pid);
}

struct Job {
    dump: Option<PathBuf>,
    kind: Kind,
    notes: Notes,
    data: PathBuf,
    parent: u32,
    /// The automatic report's id (one per report, kept when the symbols remake it).
    id: String,
    /// Whether reports are sent automatically (kept when Send automatically was chosen), as it
    /// was when the window opened; None: never chosen.
    consent: Option<bool>,
    /// The automatic report to send once the window is gone ([`monitor_main`]).
    after_close: Arc<Mutex<Option<Payload>>>,
}

/// What the work behind the window has reached.
#[derive(Default)]
struct Shared {
    made: Option<Made>,
    /// Fetching the symbols: (bytes so far, total).
    fetching: Option<(u64, Option<u64>)>,
    /// The symbols couldn't be fetched (why).
    no_symbols: Option<String>,
    /// A pre-release build's report lacks symbols: none are published for it (only releases'
    /// are), so none are fetched.
    unpublished: bool,
    searching: bool,
    found: Option<Found>,
    /// The automatic report, or why this one can't go by itself (made with `made`).
    payload: Option<Result<Payload, NotSent>>,
    /// The automatic report is on its way (Send automatically).
    sending: bool,
    /// The relay's answer to Send automatically.
    sent: Option<Outcome>,
}

struct ReportWindow {
    job: Job,
    shared: Arc<Mutex<Shared>>,
    events: Receiver<Event>,
    what: String,
    attach: bool,
    recovered: bool,
    /// Whether reports are sent automatically (None: never chosen).
    consent: Option<bool>,
    /// The report box shows what an automatic report sends (See what's sent).
    show_sent: bool,
    /// The automatic report was kept in the outbox (once, as soon as it may go).
    kept: bool,
    /// The relay refused it: the browser's way, for this report.
    refused: bool,
    /// Something to tell under the report (copied, sent…).
    told: Option<String>,
    /// Windows' caption follows the window's theme (set once the window exists).
    caption_set: bool,
    /// DWM gave the caption its light or dark (once: asked every second, it caught the window's
    /// thread in a stalled system, #633).
    #[cfg(windows)]
    caption_dwm: bool,
    /// Brought inside the screen once it exists (scale::fit_window, #262).
    fitted: bool,
}

impl ReportWindow {
    fn new(ctx: egui::Context, job: Job, events: Receiver<Event>) -> ReportWindow {
        let shared = Arc::new(Mutex::new(Shared::default()));
        prepare(&job, shared.clone(), ctx);
        ReportWindow {
            recovered: job.notes.recovered,
            consent: job.consent,
            show_sent: false,
            kept: false,
            refused: false,
            job,
            shared,
            events,
            what: String::new(),
            attach: false,
            told: None,
            caption_set: false,
            #[cfg(windows)]
            caption_dwm: false,
            fitted: false,
        }
    }

    fn app_alive(&self) -> bool {
        alive(self.job.parent)
    }
}

/// How the monitor connects (the known issue's search, the release's symbols): as MDM's own
/// downloads do ([`crate::settings::own_net`]), with the proxy and DNS of the settings `saved`
/// (#2730: "No proxy/socks" is direct here too); the system's when there are none.
fn monitor_net(saved: Option<&crate::settings::Settings>) -> mdm_engine::Options {
    let net = crate::settings::own_net();
    match saved {
        Some(s) => mdm_engine::Options {
            proxy: s.proxy(),
            dns: s.dns(),
            ..net
        },
        None => net,
    }
}

/// Read the dump, fetch the release's symbols when its stacks lack them and read it again, then
/// look for the issue already filed: on a thread, the window repainted at each step.
fn prepare(job: &Job, shared: Arc<Mutex<Shared>>, ctx: egui::Context) {
    let (dump, kind, notes, data, id) = (
        job.dump.clone(),
        job.kind,
        job.notes.clone(),
        job.data.clone(),
        job.id.clone(),
    );
    // The automatic report from what was made (nothing but the payload's fields leave).
    let release = notes.session.as_ref().is_some_and(crashsend::release);
    let automatic = move |made: &Made| {
        let p = auto::payload(made, &id, release);
        if let Err(why) = &p {
            tracing::info!("crash report: not one to send automatically ({why:?})");
        }
        p
    };
    std::thread::spawn(move || {
        let version = notes.session.as_ref().map(|s| s.version.clone());
        let from_source = notes
            .session
            .as_ref()
            .is_some_and(|s| s.install == mdm_tools::update::Install::Source.label());
        let store = version
            .as_deref()
            .map(|v| mdm_crash::symbols::store(&data, v));
        let stores: Vec<PathBuf> = store.iter().cloned().collect();
        let made = report::make(dump.as_deref(), kind, notes.clone(), &data, &stores);
        // Once per report: noted again after the symbols, it would count as a second failure
        // in a row and be passed over twice as long (renderer.rs `remember`).
        let noted = note_gl_failure(&made);
        let missing = made
            .analysis
            .as_ref()
            .is_some_and(|a| !a.missing_symbols.is_empty());
        let payload = automatic(&made);
        set(&shared, &ctx, |s| {
            s.made = Some(made);
            s.payload = Some(payload);
        });

        let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        // Options → Proxy / Socks and DNS as saved: "No proxy/socks" goes straight to GitHub
        // (#2730). This process runs no window that would share them.
        let net = monitor_net(crate::store::settings_only().as_ref());
        // The certificates MDM's own connections trust (the system's, Mozilla's where it lacks a
        // root: mdm_engine::tls, #1546).
        let Ok(http) = mdm_engine::tls::configure(mdm_engine::net::own_proxy(
            reqwest::Client::builder(),
            &net.proxy,
        ))
        .user_agent(concat!("MisterDownloadManager/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(120))
        .build() else {
            return;
        };
        // A pre-release (main's builds between releases) has no release, so no symbols to fetch.
        let pre = version.as_deref().is_some_and(mdm_version::is_pre);
        if missing && pre && !from_source {
            tracing::info!("crash report: a pre-release build, its symbols aren't published");
            set(&shared, &ctx, |s| s.unpublished = true);
        }
        // The release's symbols, when the stacks need them and they aren't here yet.
        if let (Some(v), true, false, false) = (version.as_deref(), missing, from_source, pre)
            && !mdm_crash::symbols::have(&data, v)
            && dump.is_some()
        {
            set(&shared, &ctx, |s| s.fetching = Some((0, None)));
            let (sh, cx) = (shared.clone(), ctx.clone());
            let progress = move |done: u64, total: Option<u64>| {
                set(&sh, &cx, |s| s.fetching = Some((done, total)));
            };
            let fetched = rt.block_on(mdm_crash::symbols::fetch(&data, v, net.clone(), &progress));
            set(&shared, &ctx, |s| s.fetching = None);
            match fetched {
                Ok(()) => {
                    let made = report::make(dump.as_deref(), kind, notes, &data, &stores);
                    if !noted {
                        note_gl_failure(&made);
                    }
                    let payload = automatic(&made);
                    set(&shared, &ctx, |s| {
                        s.made = Some(made);
                        s.payload = Some(payload);
                    });
                }
                Err(e) => {
                    tracing::warn!("crash report: symbols not fetched: {e}");
                    set(&shared, &ctx, |s| s.no_symbols = Some(e));
                }
            }
        }
        // The issue already filed for the same problem.
        let signature = shared
            .lock()
            .ok()
            .and_then(|s| s.made.as_ref().map(|m| m.signature.clone()));
        if let Some(sig) = signature {
            set(&shared, &ctx, |s| s.searching = true);
            let found = rt.block_on(github::find(&http, &sig));
            set(&shared, &ctx, |s| {
                s.searching = false;
                s.found = found;
            });
        }
    });
}

/// A freeze while OpenGL drew, its window thread stuck inside OpenGL's driver (#847), or a crash
/// while OpenGL drew, its crashed thread inside OpenGL's driver (#1659), and the same two while
/// Direct3D 12 drew on a graphics card (#847, #3345, #3292): remembered, so the app's next start
/// draws another way (renderer.rs; Windows only). Read from the stack's modules, which need no
/// symbols, except a wait of wgpu's for the card ([`crate::renderer::d3d_wait_frame`]), known by
/// its function's name once the symbols are there. Whether it was remembered.
fn note_gl_failure(made: &Made) -> bool {
    // Off-screen test copies: the app's own stall (MDM_TEST_GL_STALL=1) or, in a debug build,
    // crash (MDM_TEST_GL_CRASH=1) stands for a driver's.
    let stall =
        crate::offscreen() && std::env::var_os("MDM_TEST_GL_STALL").is_some_and(|v| v == "1");
    let crash = crate::renderer::gl_crash_testing();
    // A session drawn with Mesa's llvmpipe (#476): its failure, not Windows' OpenGL's.
    let llvmpipe = made
        .notes
        .session
        .as_ref()
        .is_some_and(|s| crate::renderer::drew_with_llvmpipe(&s.renderer));
    match gl_failure(made, stall, crash) {
        Some(DriverFailure::Froze(module, seconds)) => {
            crate::renderer::remember_gl_froze(&module, seconds, llvmpipe)
        }
        Some(DriverFailure::Crashed(module)) => {
            crate::renderer::remember_gl_crashed(&module, llvmpipe)
        }
        // The same for Direct3D 12 on a graphics card: OpenGL draws from the next start.
        None => match d3d_failure(made, crate::renderer::software_card_testing()) {
            Some(DriverFailure::Froze(place, seconds)) => {
                crate::renderer::remember_d3d_froze(&place, seconds)
            }
            Some(DriverFailure::Crashed(module)) => crate::renderer::remember_d3d_crashed(&module),
            None => return false,
        },
    }
    true
}

/// A freeze or a crash while Direct3D 12 drew on a graphics card (not WARP, `[software]`; a test
/// copy's `software_card` counts as one): the window thread stuck inside Direct3D 12's driver
/// (renderer.rs `d3d_driver_frame`, #847) or in wgpu's own wait for the card (`d3d_wait_frame`,
/// #3345), or the crashed thread inside the card maker's driver (`d3d_crash_frame`, #3292).
fn d3d_failure(made: &Made, software_card: bool) -> Option<DriverFailure> {
    let on_card = made.notes.session.as_ref().is_some_and(|s| {
        s.renderer.starts_with("Direct3D 12")
            && (software_card || !s.renderer.contains("[software]"))
    });
    if !on_card {
        return None;
    }
    if let Some(thread) = made.frozen_window_thread() {
        let place = crate::renderer::d3d_driver_frame(modules(thread)).or_else(|| {
            crate::renderer::d3d_wait_frame(
                thread
                    .frames
                    .iter()
                    .map(|f| (f.module.as_deref(), f.function.as_deref())),
            )
        })?;
        let seconds = made.notes.freeze.as_ref().map_or(0, |f| f.seconds);
        return Some(DriverFailure::Froze(place, seconds));
    }
    crate::renderer::d3d_crash_frame(modules(made.crashed_thread()?)).map(DriverFailure::Crashed)
}

/// A thread's modules, top frame first (None: a frame of no known module).
fn modules(t: &mdm_crash::analyze::Thread) -> Vec<Option<&str>> {
    t.frames.iter().map(|f| f.module.as_deref()).collect()
}

/// What a report says about the graphics driver ([`note_gl_failure`]).
#[derive(Debug, PartialEq, Eq)]
enum DriverFailure {
    /// The window froze inside this module (or wait), for this many seconds.
    Froze(String, u64),
    /// MDM crashed inside this module.
    Crashed(String),
}

/// A freeze or a crash inside OpenGL's driver, in a session that drew with OpenGL (a session
/// drawn with Direct3D 12, Vulkan or Metal, on a card or on a software renderer, never: its
/// `d3d11.dll` or `opengl32.dll` isn't OpenGL's driver drawing MDM). `stall`, `crash`: the test
/// copies' own stall or crash counts (renderer.rs `gl_driver_frame`).
fn gl_failure(made: &Made, stall: bool, crash: bool) -> Option<DriverFailure> {
    let drew_gl = made
        .notes
        .session
        .as_ref()
        .is_some_and(|s| s.renderer.starts_with("OpenGL"));
    if !drew_gl {
        return None;
    }
    if let Some(thread) = made.frozen_window_thread() {
        let test = stall.then_some("MDM_TEST_GL_STALL");
        let module = crate::renderer::gl_driver_frame(modules(thread), test)?;
        let seconds = made.notes.freeze.as_ref().map_or(0, |f| f.seconds);
        return Some(DriverFailure::Froze(module, seconds));
    }
    let thread = made.crashed_thread()?;
    let test = crash.then_some("MDM_TEST_GL_CRASH");
    crate::renderer::gl_crash_frame(modules(thread), test).map(DriverFailure::Crashed)
}

fn set(shared: &Mutex<Shared>, ctx: &egui::Context, f: impl FnOnce(&mut Shared)) {
    if let Ok(mut s) = shared.lock() {
        f(&mut s);
    }
    ctx.request_repaint();
}

impl eframe::App for ReportWindow {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        // View → Font (#1489): the chosen font is read beside the window's thread; once it is
        // in use the report is drawn in it.
        if matches!(
            crate::theme::poll_ui_font(),
            Some(crate::theme::UiFontLoad::Loaded)
        ) {
            crate::theme::reload_fonts(ui.ctx());
        }
        // The caption in the window's light or dark, as every MDM window's (Windows would draw
        // it in its own app mode).
        if !self.caption_set {
            // As the app logs its windows (crash.rs), for the log and the tests.
            tracing::info!("window opened: crash-report");
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::SetTheme(
                crate::theme::system_theme(crate::theme::dark_surface()),
            ));
            self.caption_set = true;
        }
        // Inside the screen at a large interface size (#262); what doesn't fit scrolls.
        if !self.fitted && ui.ctx().input(|i| i.viewport().outer_rect).is_some() {
            self.fitted = true;
            let layout = egui::vec2(CLIENT[0], CLIENT[1]);
            crate::scale::fit_window(ui.ctx(), egui::vec2(120.0, 120.0), Some(layout));
        }
        // And through DWM, as the main window's, once the window is there.
        #[cfg(windows)]
        if !self.caption_dwm {
            self.caption_dwm = crate::win32::caption_dark(
                crate::i18n::t("Mister Download Manager crash report"),
                crate::theme::dark_surface(),
            );
        }
        #[cfg(windows)]
        crate::win32::keep_window_icons(crate::i18n::t("Mister Download Manager crash report"));
        while let Ok(e) = self.events.try_recv() {
            if matches!(e, Event::Recovered) {
                self.recovered = true;
            }
        }
        // MDM's state is checked now and then (a frozen one may recover or be ended).
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        winui::name_window(ui, crate::i18n::t("Mister Download Manager crash report"));
        egui::CentralPanel::no_frame()
            .frame(egui::Frame::new().fill(winui::BG()))
            .show(ui, |ui| {
                let id = egui::Id::unique("crash-report");
                crate::scale::pane(ui, id, egui::vec2(CLIENT[0], CLIENT[1]), |ui, o| {
                    let _surface = winui::Surface::enter(o.x, o.x + CLIENT[0]);
                    self.body(ui, o);
                });
            });
    }
}

impl ReportWindow {
    fn heading(&self, alive: bool) -> &'static str {
        match self.job.kind {
            // i18n: crash report window heading: the window of MDM stopped answering, then answered again
            Kind::Freeze if self.recovered => {
                crate::i18n::t("Mister Download Manager stopped responding for a while")
            }
            // i18n: crash report window heading: MDM's window doesn't answer (frozen)
            Kind::Freeze => crate::i18n::t("Mister Download Manager stopped responding"),
            // i18n: crash report window heading: an internal error, MDM still running
            Kind::Panic if alive => crate::i18n::t("Mister Download Manager hit an internal error"),
            // i18n: crash report window heading: MDM crashed and is gone
            _ => crate::i18n::t("Mister Download Manager closed unexpectedly"),
        }
    }

    fn body(&mut self, ui: &mut Ui, o: Pos2) {
        let p = ui.painter().clone();
        let alive = self.app_alive();
        let (made, fetching, no_symbols, unpublished, searching, found, payload, sending, sent) = {
            let s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            (
                s.made.clone(),
                s.fetching,
                s.no_symbols.clone(),
                s.unpublished,
                s.searching,
                s.found.clone(),
                s.payload.clone(),
                s.sending,
                s.sent.clone(),
            )
        };

        // Automatic reports (crashsend.rs): what this report offers. While the dump is read, a
        // release's report is taken as one that can go (its layout doesn't jump once read).
        if matches!(sent, Some(Outcome::Refused(_))) && !self.refused {
            self.refused = true;
            // i18n: crash report window: the crash relay didn't take the automatic report; the browser's way (Send on GitHub) is offered instead
            self.told = Some(crate::i18n::t("This report couldn't be sent automatically: Send on GitHub sends it from your browser.").to_owned());
        }
        let sendable = !self.refused
            && match &payload {
                Some(p) => p.is_ok(),
                None => {
                    self.job.kind != Kind::Exit
                        && self
                            .job
                            .notes
                            .session
                            .as_ref()
                            .is_some_and(crashsend::release)
                }
            };
        let mode = crashsend::mode(self.consent, sendable);
        let auto_payload = payload
            .and_then(Result::ok)
            .map(|p| p.with_note(&self.what));
        let delivered = matches!(sent, Some(Outcome::Filed(_) | Outcome::Held));
        if mode == Mode::Browser {
            self.show_sent = false;
        }
        // What goes when the window closes: kept in the outbox at once (a report survives a
        // monitor that is ended), sent with the note as it is then.
        {
            let last = match (&auto_payload, mode) {
                (Some(p), Mode::Auto) if !delivered => {
                    // Not while Send automatically is on its way: that send keeps it itself.
                    if !self.kept && !sending {
                        self.kept = true;
                        crashsend::keep(self.job.data.clone(), p.clone());
                    }
                    Some(p.clone())
                }
                _ => None,
            };
            if let Ok(mut slot) = self.job.after_close.lock() {
                *slot = last;
            }
        }

        // The app's icon and the heading.
        crate::logo::paint(ui, r(o, 16.0, 16.0, 32.0, 32.0));
        winui::text_font(
            &p,
            winui::tahoma_bold(),
            o.x + 60.0,
            o.y + 30.0,
            self.heading(alive),
            winui::TEXT(),
        );
        let intro = match mode {
            // i18n: crash report window: what the report is and what Send does
            Mode::Browser => crate::i18n::t(
                "A report was saved. Sending it to the developers on GitHub helps them fix this; you can read everything it holds below first. Nothing is sent by itself: Send opens the report form in your browser, filled in, for you to check and submit.",
            ),
            // i18n: crash report window, when Send automatically and Send manually are offered: what the report is
            Mode::Offer => crate::i18n::t(
                "A report was saved. Sending it to the developers helps them fix this; you can read everything it holds below first.",
            ),
            // i18n: crash report window, when the user chose to send crash reports automatically: what happens to this report
            Mode::Auto => crate::i18n::t(
                "A report was saved. It goes to the developers by itself when you close this window, with your note if you write one. Nothing personal is sent.",
            ),
        };
        winui::paragraph(
            &p,
            o.x + 60.0,
            o.y + 50.0,
            intro,
            winui::TEXT(),
            o.x + RIGHT,
            15.0,
        );

        // What the user was doing.
        winui::text(
            &p,
            o.x + 16.0,
            o.y + 118.0,
            // i18n: crash report window: label of the box where the user describes what they did
            crate::i18n::t("What were you doing when it happened? (optional)"),
            winui::TEXT(),
        );
        // Sent with an automatic report: kept as it went.
        let note_open = !(mode == Mode::Auto && (sending || delivered));
        winui::multiline_light(
            ui,
            r(o, 16.0, 124.0, INNER, 58.0),
            &mut self.what,
            "crash-what",
            note_open,
        );

        // Under the note: what Send automatically sends, or that the note stays private.
        let under_note = match mode {
            Mode::Browser => None,
            // i18n: crash report window, under the note box, when Send automatically is offered: what an automatic report holds
            Mode::Offer => Some(crate::i18n::t(
                "Send automatically sends where in MDM's code this happened and which MDM and system it ran on, and your note privately. Nothing personal.",
            )),
            // i18n: crash report window, under the note box when reports are sent automatically: the note isn't public
            Mode::Auto => Some(crate::i18n::t(
                "Your note stays private: only MDM's developer reads it, it is never posted on GitHub.",
            )),
        };
        let report_top = match under_note {
            None => 202.0,
            // Whole, on a second line where a language needs it.
            Some(s) => {
                let lines = winui::paragraph(
                    &p,
                    o.x + 16.0,
                    o.y + 197.0,
                    s,
                    winui::MUTED(),
                    o.x + RIGHT,
                    15.0,
                )
                .max(1) as f32;
                202.0 + 15.0 * lines
            }
        };

        // The report, or what an automatic report sends (See what's sent).
        let showing_sent = self.show_sent && auto_payload.is_some();
        // The link first: the label, painted last, names the box under it for screen readers.
        if mode != Mode::Browser && auto_payload.is_some() {
            let label = see_label(showing_sent);
            let w = winui::text_width(&p, crate::i18n::t(label));
            if winui::link(
                ui,
                &p,
                o.x + RIGHT - w,
                o.y + report_top,
                label,
                "crash-see",
            ) {
                self.show_sent = !showing_sent;
            }
        }
        winui::text(
            &p,
            o.x + 16.0,
            o.y + report_top,
            if showing_sent {
                // i18n: crash report window: label above the exact data an automatic report sends (See what's sent)
                crate::i18n::t("What is sent automatically, exactly")
            } else {
                // i18n: crash report window: label above the report's text
                crate::i18n::t("The report")
            },
            winui::TEXT(),
        );
        let box_top = report_top + 6.0;
        let box_rc = r(o, 16.0, box_top, INNER, 434.0 - box_top);
        match (&made, &auto_payload) {
            (_, Some(sent_now)) if showing_sent => {
                winui::multiline_readonly(ui, box_rc, &sent_now.pretty(), "crash-sent");
            }
            // The report as it is: its lines, left to right in every language (#204).
            (Some(m), _) => {
                winui::field_frame(&p, box_rc, winui::FieldLook::ReadOnly);
                winui::scroll_text(
                    ui,
                    egui::Id::unique("crash-report-text"),
                    Rect::from_min_size(
                        o + egui::vec2(18.0, box_top + 2.0),
                        egui::vec2(INNER - 4.0, 434.0 - box_top - 4.0),
                    ),
                    &m.text,
                    winui::TEXT(),
                    14.0,
                    true,
                )
            }
            (None, _) => {
                winui::field_frame(&p, box_rc, winui::FieldLook::ReadOnly);
                winui::text(
                    &p,
                    o.x + 24.0,
                    o.y + box_top + 18.0,
                    // i18n: crash report window: shown while the crash dump is being read
                    crate::i18n::t("Reading the crash data…"),
                    winui::MUTED(),
                );
            }
        }

        // What is happening behind it.
        let status: Option<String> = if let Some((done, total)) = fetching {
            let mb = |b: u64| crate::i18n::decimal(b as f64 / 1_048_576.0, 1);
            Some(crate::i18n::fmt(
                // i18n: crash report window: downloading the symbols that turn addresses into function names; {done} and {total} are megabytes
                crate::i18n::t(
                    "Making the report readable: fetching the symbols ({done} of {total} MB)…",
                ),
                &[
                    ("done", &mb(done)),
                    ("total", &total.map_or_else(|| "?".to_owned(), mb)),
                ],
            ))
        } else if mode == Mode::Auto {
            self.auto_status(ui, o, &p, sending, sent.as_ref());
            None
        } else if let Some(f) = &found {
            Some(crate::i18n::fmt(
                // i18n: crash report window: the same problem has an issue on GitHub already; {number} and {title} are the issue's
                crate::i18n::t("Already reported as issue #{number}: {title}"),
                &[("number", &f.number.to_string()), ("title", &f.title)],
            ))
        } else if searching {
            // i18n: crash report window: looking on GitHub for an issue about the same problem
            Some(crate::i18n::t("Looking for this problem on GitHub…").to_owned())
        } else if no_symbols.is_some() {
            // i18n: crash report window: the symbols couldn't be downloaded; the report still works
            Some(crate::i18n::t("The symbols couldn't be fetched: some lines of the report show addresses instead of names (the developers can still read them).").to_owned())
        } else if unpublished {
            // i18n: crash report window: this copy is a test build made between releases, whose symbols (names for the report's lines) are not published
            Some(crate::i18n::t("A pre-release build: its symbols aren't published, so some lines of the report show addresses instead of names (the developers can still read them).").to_owned())
        } else {
            None
        };
        if let Some(s) = self.told.clone().or(status) {
            // One line between the report and the check box: a long one (the symbols' note, a
            // translation, an issue's title) is cut at the window's right margin with "...",
            // and shown whole under the pointer (#164).
            let (rc, cut) =
                winui::text_fit(&p, o.x + 16.0, o.y + 452.0, &s, winui::TEXT(), o.x + RIGHT);
            if cut {
                winui::full_on_hover(ui, rc, "crash-status", &s);
            }
        }
        // The crash data never goes automatically: attached only on the browser's way.
        if mode != Mode::Auto
            && let Some(d) = made.as_ref().and_then(|m| m.dump.as_ref())
            && d.exists()
        {
            winui::checkbox(
                ui,
                o + egui::vec2(16.0, 462.0),
                &mut self.attach,
                // i18n: crash report window: checkbox; the .dmp file holds what MDM had in memory
                "Also attach the crash data (.dmp): it may hold addresses, cookies and passwords",
                true,
            );
        }

        // The buttons, each as wide as its label in this language (#204): the row fills the
        // window's width, those wider than their label giving room to those that need it. Where
        // reports can go by itself, Send automatically comes first, then Send manually (the
        // browser's way); once it was chosen, only Send manually (the report goes as the window
        // closes).
        let manual_label = if mode != Mode::Browser {
            // i18n: crash report window button: send this report yourself, from your browser (GitHub's crash report form, or the issue already filed), as before automatic reports
            "Send manually"
        } else if found.is_some() {
            // i18n: crash report window button: open the GitHub issue already filed (and copy the report to add it there)
            "Open the reported issue"
        } else {
            // i18n: crash report window button: open GitHub's crash report form filled in
            "Send on GitHub"
        };
        // A frozen MDM can be ended; a gone one started again.
        let frozen = self.job.kind == Kind::Freeze && alive && !self.recovered;
        let restart_label = if frozen {
            // i18n: crash report window button: end the frozen MDM and start it again
            "End and restart MDM"
        } else {
            // i18n: crash report window button: start MDM again
            "Restart MDM"
        };
        let offer = mode == Mode::Offer;
        // In the row's order; the restart's place kept while it isn't shown, as before.
        let mut labels: Vec<&str> = Vec::with_capacity(6);
        if offer {
            // i18n: crash report window button: send this report to the developers now, and every report after it by itself (changed in Options → General)
            labels.push(crate::i18n::mark("Send automatically"));
        }
        labels.push(manual_label);
        // i18n: crash report window button: copy the report's text
        labels.push(crate::i18n::mark("Copy report"));
        // i18n: crash report window button: show the report's file in its folder
        labels.push(crate::i18n::mark("Open folder"));
        labels.push(restart_label);
        labels.push(crate::i18n::mark("Close"));
        let row = if mode != Mode::Browser {
            // Each label whole, on two lines where a language needs the room.
            winui::fit_button_row(&p, &labels, 16.0, RIGHT, 6.0)
        } else {
            // The browser's way only: at their places from before automatic reports.
            let places = winui::button_row(
                &p,
                &[
                    (labels[0], 16.0, 170.0),
                    (labels[1], 192.0, 110.0),
                    (labels[2], 308.0, 110.0),
                    (labels[3], 424.0, 112.0),
                    (labels[4], 542.0, 62.0),
                ],
                6.0,
                16.0,
                260.0,
            );
            winui::FitRow {
                places,
                labels: labels
                    .iter()
                    .map(|l| crate::i18n::t(l).to_owned())
                    .collect(),
                height: 25.0,
            }
        };
        // The row ends 15 px above the window's bottom, a taller one starting higher.
        let y = CLIENT[1] - 15.0 - row.height;
        let at = |i: usize| r(o, row.places[i].0, y, row.places[i].1, row.height);
        let read = |kind: ButtonKind| {
            if made.is_some() {
                kind
            } else {
                ButtonKind::Disabled
            }
        };
        let auto_send = offer
            && winui::button_shown(
                ui,
                at(0),
                &row.labels[0],
                if auto_payload.is_some() && !sending {
                    ButtonKind::Default
                } else {
                    ButtonKind::Disabled
                },
            )
            .clicked();
        let first = usize::from(offer);
        let send = winui::button_shown(
            ui,
            at(first),
            &row.labels[first],
            read(if mode == Mode::Browser {
                ButtonKind::Default
            } else {
                ButtonKind::Normal
            }),
        )
        .clicked();
        let copy = winui::button_shown(
            ui,
            at(first + 1),
            &row.labels[first + 1],
            read(ButtonKind::Normal),
        )
        .clicked();
        let folder = winui::button_shown(
            ui,
            at(first + 2),
            &row.labels[first + 2],
            ButtonKind::Normal,
        )
        .clicked();
        // Once the report is read: a freeze or a crash inside OpenGL's driver is noted then
        // (`note_gl_failure`), so the start this asks for draws another way, not into the same
        // crash (an old computer reads a dump for seconds).
        let restart = (!alive || frozen)
            && winui::button_shown(
                ui,
                at(first + 3),
                &row.labels[first + 3],
                read(ButtonKind::Normal),
            )
            .clicked();
        let close = winui::button_shown(
            ui,
            at(first + 4),
            &row.labels[first + 4],
            ButtonKind::Normal,
        )
        .clicked();

        let Some(made) = made else {
            if close {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return;
        };
        let full = self.full_text(&made);
        // Send automatically: this report now, and every one after it by itself.
        if auto_send && let Some(p) = auto_payload.clone() {
            self.answer(true);
            self.send_now(ui.ctx(), p);
        }
        if send {
            if let Some(f) = &found {
                crate::copy_text(ui.ctx(), full.clone());
                crate::launch::open(&f.html_url);
                // i18n: crash report window: after opening the existing issue
                self.told = Some(
                    crate::i18n::t(
                        "The report is on your clipboard: paste it in a comment on the issue.",
                    )
                    .to_owned(),
                );
            } else {
                let url = github::new_issue_url(
                    &format!(
                        "{}: {}",
                        report::description(made.kind, &made.notes),
                        made.signature
                    ),
                    &self.fields(&made),
                    &made.text,
                    "(The report was cut to fit here. The whole of it is in the .txt file in the folder that just opened: please drag it into this box.)",
                );
                crate::launch::open(url);
                crate::dialogs::show_in_folder(&made.path);
                // i18n: crash report window: after Send opened the browser
                self.told = Some(crate::i18n::t("The form opened in your browser. Drag the report's file (and the .dmp, if you chose to) into it, then submit.").to_owned());
            }
            if self.attach
                && let Some(d) = &made.dump
            {
                crate::dialogs::show_in_folder(d);
            }
            tracing::info!("crash report sent to the browser ({})", made.signature);
        }
        if copy {
            crate::copy_text(ui.ctx(), full);
            // i18n: crash report window: after Copy report
            self.told = Some(crate::i18n::t("The report is on your clipboard.").to_owned());
        }
        if folder {
            crate::dialogs::show_in_folder(&made.path);
        }
        if restart {
            // An automatic report waits in the outbox with the note as it is now, before the next
            // MDM starts: its monitor sends what waits at once, maybe before this window's last
            // send, and the relay keeps only the first copy of a report.
            if let Some(p) = self.job.after_close.lock().ok().and_then(|s| s.clone())
                && let Err(e) = auto::queue(&self.job.data, &p)
            {
                tracing::warn!("automatic report {}: not kept ({e})", p.id);
            }
            if frozen {
                end(self.job.parent);
                std::thread::sleep(Duration::from_millis(500));
            }
            if let Ok(exe) = std::env::current_exe() {
                // An update may have replaced it meanwhile.
                let exe = mdm_tools::update::program_place(exe);
                let _ = std::process::Command::new(exe).spawn();
            }
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if close {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Send automatically chosen (`yes`), kept for every report after this one, off the window's
    /// thread (Options → General changes it).
    fn answer(&mut self, yes: bool) {
        self.consent = Some(yes);
        tracing::info!(
            "automatic reports: {} by the user",
            if yes { "on" } else { "off" }
        );
        let data = self.job.data.clone();
        std::thread::spawn(move || {
            if let Err(e) = auto::set_consent(&data, yes) {
                tracing::warn!("automatic reports: the answer wasn't kept ({e})");
            }
        });
    }

    /// The automatic report's line under the report: when it goes, then how it went (and the
    /// issue it was filed as, to follow).
    fn auto_status(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        p: &egui::Painter,
        sending: bool,
        sent: Option<&Outcome>,
    ) {
        let (x, y, right) = (o.x + 16.0, o.y + 452.0, o.x + RIGHT);
        let line = |ui: &mut Ui, s: &str| {
            let (rc, cut) = winui::text_fit(p, x, y, s, winui::TEXT(), right);
            if cut {
                winui::full_on_hover(ui, rc, "crash-status", s);
            }
        };
        match sent {
            _ if sending => {
                // i18n: crash report window: the automatic report is on its way to the developers
                line(ui, crate::i18n::t("Sending the report…"));
            }
            Some(Outcome::Filed(Some(n))) => {
                let s = crate::i18n::fmt(
                    // i18n: crash report window: the automatic report was filed on GitHub as this issue; {number} is the issue's number
                    crate::i18n::t("Reported: #{number}."),
                    &[("number", &n.to_string())],
                );
                // i18n: crash report window: link that opens the GitHub issue the automatic report was filed as
                if winui::note_with_link(
                    ui,
                    p,
                    x,
                    y,
                    15.0,
                    &s,
                    winui::TEXT(),
                    right,
                    "Follow it on GitHub",
                    "crash-issue",
                ) {
                    crate::launch::open(auto::issue_url(*n));
                }
            }
            Some(Outcome::Filed(None) | Outcome::Held) => {
                // i18n: crash report window: the automatic report reached the developers (not filed as a public issue, or no number given)
                line(
                    ui,
                    crate::i18n::t("Sent: the developers have it. Thank you."),
                );
            }
            Some(Outcome::Later(_)) => {
                // i18n: crash report window: the automatic report couldn't be sent now (offline, server busy); it is tried again later
                line(
                    ui,
                    crate::i18n::t(
                        "The developers' server couldn't be reached: the report waits, and is sent at a later start.",
                    ),
                );
            }
            // Refused: the browser's way (`body`).
            Some(Outcome::Refused(_)) | None => {
                // i18n: crash report window: when reports are sent automatically, before it is sent
                line(
                    ui,
                    crate::i18n::t("This report is sent automatically when you close this window."),
                );
            }
        }
    }

    /// Send automatically: the report with its note goes at once, on a thread; the window shows
    /// how it went.
    fn send_now(&mut self, ctx: &egui::Context, p: Payload) {
        let (shared, cx) = (self.shared.clone(), ctx.clone());
        set(&self.shared, ctx, |s| {
            s.sending = true;
            s.sent = None;
        });
        tracing::info!("automatic report {}: sent now", p.id);
        crashsend::send_now(self.job.data.clone(), p, move |o| {
            set(&shared, &cx, |s| {
                s.sending = false;
                s.sent = Some(o);
            });
        });
    }

    /// The report with what the user wrote at its top.
    fn full_text(&self, made: &Made) -> String {
        if self.what.trim().is_empty() {
            made.text.clone()
        } else {
            format!("What I was doing:\n{}\n\n{}", self.what.trim(), made.text)
        }
    }

    fn fields(&self, made: &Made) -> github::Fields {
        fields(&made.notes, made.kind, &made.signature, &self.what)
    }
}

/// The link between the report and what an automatic report sends (English).
fn see_label(showing_sent: bool) -> &'static str {
    if showing_sent {
        // i18n: crash report window link: back from what an automatic report sends to the whole report
        "See the report"
    } else {
        // i18n: crash report window link: shows exactly the data an automatic crash report sends
        "See what's sent"
    }
}

/// The Crash report form's fields (.github/ISSUE_TEMPLATE/crash.yml ids), the report aside.
fn fields(notes: &Notes, kind: Kind, signature: &str, what: &str) -> github::Fields {
    let s = notes.session.clone().unwrap_or_default();
    vec![
        ("version", format!("{} ({})", s.version, s.commit)),
        ("os", s.os),
        ("os-version", s.os_version),
        ("install", s.install),
        ("kind", kind.word().to_owned()),
        ("signature", signature.to_owned()),
        ("what", what.trim().to_owned()),
    ]
}

#[cfg(test)]
mod tests {
    use super::{DriverFailure, d3d_failure, gl_failure, monitor_net};
    use mdm_crash::analyze::{Analysis, Frame, Thread};
    use mdm_crash::protocol::{Freeze, Kind, Notes, Session};
    use mdm_crash::report::Made;

    /// A report of `kind` drawn with `renderer`, its thread 7 (the crashed one, and the window
    /// thread of a freeze) on these modules, top first (`?`: a frame of no known module).
    fn report(kind: Kind, renderer: &str, modules: &[&str]) -> Made {
        let frames = modules
            .iter()
            .map(|m| Frame {
                function: None,
                file: None,
                line: None,
                module: (*m != "?").then(|| (*m).to_owned()),
                offset: 0x1969e1,
            })
            .collect();
        Made {
            kind,
            text: String::new(),
            signature: String::new(),
            path: Default::default(),
            dump: None,
            analysis: Some(Analysis {
                requesting: Some(7),
                threads: vec![Thread {
                    id: 7,
                    name: None,
                    frames,
                }],
                ..Default::default()
            }),
            notes: Notes {
                session: Some(Session {
                    renderer: renderer.to_owned(),
                    ..Default::default()
                }),
                freeze: (kind == Kind::Freeze).then(|| Freeze {
                    ui_thread: 7,
                    main: false,
                    seconds: 9,
                    busy: None,
                    step: String::new(),
                }),
                ..Default::default()
            },
        }
    }

    const NVIDIA_GL: &str =
        "OpenGL on NVIDIA GeForce RTX 5060 Laptop GPU/PCIe/SSE2 (3.3.0 NVIDIA 621.24)";

    /// #847: a freeze inside Direct3D 12's driver counts when the session drew with Direct3D 12
    /// on a card (#807's Intel stack), never on WARP, never a crash, never OpenGL's session.
    #[test]
    fn a_freeze_inside_a_direct3d_12_driver_is_noted() {
        let mdm = "misterdownloadmanager.exe";
        let card = "Direct3D 12 on Intel(R) Iris(R) Xe Graphics (driver 32.0.101.6881)";
        let stack = [
            "ntdll.dll",
            "D3D12Core.dll",
            "igd12um64xel.dll",
            "D3D12Core.dll",
            "D3D12.dll",
            mdm,
        ];
        let froze = report(Kind::Freeze, card, &stack);
        assert_eq!(
            d3d_failure(&froze, false),
            Some(DriverFailure::Froze("D3D12Core.dll".to_owned(), 9))
        );
        let warp = "Direct3D 12 on Microsoft Basic Render Driver (driver 10.0.26100.1) [software]";
        assert_eq!(
            d3d_failure(&report(Kind::Freeze, warp, &stack), false),
            None
        );
        assert_eq!(
            d3d_failure(&report(Kind::Freeze, NVIDIA_GL, &stack), false),
            None
        );
        let own = report(Kind::Freeze, card, &["ntdll.dll", mdm, "D3D12.dll"]);
        assert_eq!(d3d_failure(&own, false), None);
    }

    /// #3345: a freeze in wgpu's own wait for the card counts once the report has its function's
    /// name (the release's symbols); without names, on WARP or in an OpenGL session it doesn't.
    #[test]
    fn a_freeze_in_wgpus_wait_for_the_card_is_noted() {
        let mdm = "misterdownloadmanager.exe";
        let card = "Direct3D 12 on NVIDIA GeForce GTX 1650 (driver 31.0.15.5222)";
        let warp = "Direct3D 12 on Microsoft Basic Render Driver (driver 10.0.26100.1) [software]";
        let froze = |renderer: &str, function: Option<&str>| {
            let mut r = report(
                Kind::Freeze,
                renderer,
                &["ntdll.dll", "KERNELBASE.dll", mdm],
            );
            let frames = &mut r.analysis.as_mut().unwrap().threads[0].frames;
            frames[2].function = function.map(str::to_owned);
            r
        };
        let wait = Some("wgpu_hal::dynamic::device::impl$0::wait<wgpu_hal::dx12::Device>()");
        let noted = Some(DriverFailure::Froze(
            "wgpu's wait for the graphics card".into(),
            9,
        ));
        assert_eq!(d3d_failure(&froze(card, wait), false), noted);
        assert_eq!(d3d_failure(&froze(card, None), false), None);
        assert_eq!(d3d_failure(&froze(warp, wait), false), None);
        assert_eq!(d3d_failure(&froze(warp, wait), true), noted);
        assert_eq!(d3d_failure(&froze(NVIDIA_GL, wait), false), None);
        let own = Some("std::thread::functions::sleep()");
        assert_eq!(d3d_failure(&froze(card, own), false), None);
    }

    /// #3292: a crash inside the card maker's Direct3D 12 driver counts when the session drew
    /// with Direct3D 12 on a card; on WARP, in an OpenGL session, as a panic, or under another
    /// program's hook (#2926) it doesn't.
    #[test]
    fn a_crash_inside_a_direct3d_12_driver_is_noted() {
        let mdm = "misterdownloadmanager.exe";
        let card = "Direct3D 12 on NVIDIA GeForce MX250 (driver 32.0.15.8266)";
        let warp = "Direct3D 12 on Microsoft Basic Render Driver (driver 10.0.26100.1) [software]";
        let stack = ["nvwgf2umx.dll", "D3D12Core.dll", "dxgi.dll", mdm];
        let noted = |kind, renderer: &str, stack: &[&str]| {
            d3d_failure(&report(kind, renderer, stack), false)
        };
        assert_eq!(
            noted(Kind::Crash, card, &stack),
            Some(DriverFailure::Crashed("nvwgf2umx.dll".into()))
        );
        assert_eq!(noted(Kind::Crash, warp, &stack), None);
        assert_eq!(noted(Kind::Crash, NVIDIA_GL, &stack), None);
        assert_eq!(noted(Kind::Crash, "", &stack), None);
        assert_eq!(noted(Kind::Panic, card, &stack), None);
        let hook = ["?", "bdcam64.dll", "dxgi.dll", "D3D12Core.dll", mdm];
        assert_eq!(noted(Kind::Crash, card, &hook), None);
        assert_eq!(noted(Kind::Crash, card, &[mdm, "nvwgf2umx.dll"]), None);
    }

    /// #1659: a crash inside OpenGL's driver counts when the session drew with OpenGL, and only
    /// then; MDM's own crash doesn't, unless a test copy's crash stands for the driver's.
    #[test]
    fn a_crash_inside_the_opengl_driver_is_noted() {
        let mdm = "misterdownloadmanager.exe";
        let crashed = |m: &str| Some(DriverFailure::Crashed(m.to_owned()));
        // #1205, #1939: NVIDIA's Direct3D 11 thread under OpenGL.
        let d3d11 = report(Kind::Crash, NVIDIA_GL, &["d3d11.dll", "?"]);
        assert_eq!(gl_failure(&d3d11, false, false), crashed("d3d11.dll"));
        // #1658: Intel's driver thread.
        let intel = report(
            Kind::Crash,
            "OpenGL on Intel(R) UHD Graphics 600 (3.3.0 - Build 30.0.101.1994)",
            &[
                "?",
                "ig9icd64.dll",
                "KERNELBASE.dll",
                "ig9icd64.dll",
                "ntdll.dll",
            ],
        );
        assert_eq!(gl_failure(&intel, false, false), crashed("ig9icd64.dll"));
        // #1759: AMD's driver on the window thread.
        let amd = report(
            Kind::Crash,
            "OpenGL on AMD Radeon(TM) Graphics (3.3.0 Core Profile Context 26.5.2.260413)",
            &["atio6axx.dll", "atio6axx.dll", "user32.dll", "uxtheme.dll"],
        );
        assert_eq!(gl_failure(&amd, false, false), crashed("atio6axx.dll"));

        // The same stacks in a session drawn with Direct3D 12 (on the card or on WARP): not
        // OpenGL's driver.
        for renderer in [
            "Direct3D 12 on NVIDIA GeForce RTX 5060 Laptop GPU (driver 32.0.16.2101)",
            "Direct3D 12 (WARP) on Microsoft Basic Render Driver",
            "",
        ] {
            for modules in [
                &["d3d11.dll", "?"][..],
                &["?", "ig9icd64.dll"],
                &["atio6axx.dll"],
            ] {
                let r = report(Kind::Crash, renderer, modules);
                assert_eq!(gl_failure(&r, false, true), None, "{renderer} {modules:?}");
            }
        }
        // Direct3D 11 with MDM's own code on the thread: MDM's.
        for modules in [
            &["d3d11.dll", mdm][..],
            &[mdm, "d3d11.dll"],
            &["d3d11.dll", "?", mdm],
        ] {
            let r = report(Kind::Crash, NVIDIA_GL, modules);
            assert_eq!(gl_failure(&r, false, false), None, "{modules:?}");
        }
        // MDM's own crash: only a test copy's (MDM_TEST_GL_CRASH) counts, named by the test.
        let own = report(Kind::Crash, NVIDIA_GL, &[mdm, "user32.dll"]);
        assert_eq!(gl_failure(&own, false, false), None);
        assert_eq!(gl_failure(&own, true, false), None);
        assert_eq!(gl_failure(&own, false, true), crashed("MDM_TEST_GL_CRASH"));
        // A panic isn't a crash inside a driver.
        let panic = report(Kind::Panic, NVIDIA_GL, &["d3d11.dll", "?"]);
        assert_eq!(gl_failure(&panic, false, false), None);
    }

    /// #847: a freeze inside OpenGL's driver, as before; Direct3D 11 counts for a crash only.
    #[test]
    fn a_freeze_inside_the_opengl_driver_is_noted() {
        let mdm = "misterdownloadmanager.exe";
        let froze = report(Kind::Freeze, NVIDIA_GL, &["ntdll.dll", "nvoglv64.dll", mdm]);
        assert_eq!(
            gl_failure(&froze, false, false),
            Some(DriverFailure::Froze("nvoglv64.dll".into(), 9))
        );
        let d3d11 = report(Kind::Freeze, NVIDIA_GL, &["d3d11.dll", "?"]);
        assert_eq!(gl_failure(&d3d11, false, false), None);
        let own = report(Kind::Freeze, NVIDIA_GL, &["ntdll.dll", mdm]);
        assert_eq!(gl_failure(&own, false, true), None);
        assert_eq!(
            gl_failure(&own, true, false),
            Some(DriverFailure::Froze("MDM_TEST_GL_STALL".into(), 9))
        );
    }

    #[test]
    fn the_report_fills_fields_the_crash_form_has() {
        // A Windows checkout may give the form CRLF line ends.
        let form = include_str!("../../../.github/ISSUE_TEMPLATE/crash.yml").replace("\r\n", "\n");
        let f = super::fields(&Default::default(), super::Kind::Freeze, "freeze in x", "");
        for (id, _) in f.iter().chain([("report", String::new())].iter()) {
            let line = format!("id: {id}\n");
            assert!(form.contains(&line), "no field {id} in crash.yml");
            // Text fields only (GitHub's page drops a prefilled dropdown's value).
            let before = form.split(&line).next().unwrap();
            assert!(
                before.ends_with("- type: input\n    ")
                    || before.ends_with("- type: textarea\n    "),
                "{id} isn't a text field"
            );
        }
    }

    /// #2730: the monitor connects as the saved settings say, not as a process without them:
    /// "No proxy/socks" straight to GitHub (the system's proxy never asked), "Use system
    /// settings" and a manual proxy as they are, and the system's settings with nothing saved.
    #[test]
    fn the_monitor_connects_as_the_saved_settings_say() {
        use crate::settings::Settings;
        use mdm_engine::Proxy;
        let none = Settings {
            proxy_mode: 0,
            ..Settings::default()
        };
        assert_eq!(monitor_net(Some(&none)).proxy, Proxy::Direct);
        assert_eq!(monitor_net(Some(&Settings::default())).proxy, Proxy::System);
        let manual = Settings {
            proxy_mode: 3,
            proxy_host: "127.0.0.1".into(),
            proxy_port: "3128".into(),
            ..Settings::default()
        };
        assert_eq!(monitor_net(Some(&manual)).proxy, manual.proxy());
        assert_ne!(manual.proxy(), Proxy::System);
        assert_eq!(monitor_net(None).proxy, crate::settings::own_net().proxy);
    }
}
