//! Mister Download Manager's app as a library: `main.rs` is the desktop program that runs it.

mod app;
mod archtest;
mod batch;
mod browsericons;
mod categories;
mod checksum;
mod chrome;
mod chromeapply;
mod chromespec;
mod clipbatch;
mod clipboard;
mod clock;
mod cnl;
mod columns;
mod countries;
mod crash;
mod crashsend;
mod crashui;
mod debrid;
mod defaultbrowser;
mod deferred_rename;
mod deleter;
mod derive;
mod dialogs;
mod diskwatch;
mod dropread;
mod droptarget;
mod edition;
mod errors;
mod extension;
mod extractq;
mod fileclip;
mod fileicons;
mod filematch;
mod filetreeview;
mod find;
mod finish;
mod firewall;
mod freshlink;
mod gallerydlg;
mod grabber;
mod headless;
mod help;
mod helpers;
mod helperstatus;
mod hold;
mod hotkey;
mod i18n;
mod icons;
mod interrupted;
mod langpick;
mod launch;
mod linkparts;
mod list;
mod listbackup;
mod listbench;
mod logo;
mod lookwatch;
mod metered;
mod model;
mod mover;
mod native;
mod netcheck;
mod netwatch;
mod options;
mod pacfetch;
mod palette;
mod partpack;
mod phonefiletree;
mod phonekit;
mod phonesel;
mod pixels;
mod playlistdlg;
mod preview;
mod progress;
mod properties;
mod queue;
mod quota;
mod recent;
mod refreshdlg;
mod regional;
mod relocate;
mod remote;
mod renderer;
mod requestedit;
mod resumeread;
mod rss;
mod rssdlg;
mod scale;
mod scheduler;
mod schemes;
mod scrollbar;
mod secrets;
mod selection;
mod selfcheck;
mod settings;
mod settingsio;
// Each setting's name and its value in words, for the import review (#1891).
mod settingsnames;
mod sharecap;
mod sharelimits;
// The offer of Mesa's software renderer (#476): Windows only, where WARP draws without a card;
// Linux and macOS have their own software OpenGL.
mod moved;
mod pagefiles;
mod setup;
mod sitewait;
#[cfg(windows)]
mod softgl;
mod startcheck;
mod stats;
mod statswin;
mod store;
mod sysprogress;
// Off-screen test copies: pointer steps played into the main window (#2692's checks).
mod testpointer;
mod theme;
mod themefile;
mod themeicons;
mod torrent_ownership;
mod torrent_rename;
mod torrentdlg;
mod torrentfiles;
mod torrents;
mod torrentsleft;
mod torrentwatch;
mod transfer;
mod trash;
#[cfg(not(target_os = "android"))]
mod tray;
mod undeleted;
// Android has no notification-area icon: the app's ongoing notification stands for it there.
#[cfg(target_os = "android")]
#[path = "tray/none.rs"]
mod tray;
mod traypanel;
// Mini mode (#2689): a small window of the running downloads, beside the hidden main window.
mod minimode;
// Android's platform calls (re-exported by unix.rs), also built here for their tests.
#[cfg(any(target_os = "android", feature = "android-core"))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub mod android;
// The phone's browser (Android), what its screens ask of the app; built here for its tests.
#[cfg(any(target_os = "android", feature = "android-core"))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub mod phonebrowser;
// Download video's sign-in through the phone's browser (its cookies for one site, for yt-dlp).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod signin;
#[cfg(unix)]
mod unix;
mod update;
mod videodlg;
mod videolookup;
mod videoplace;
mod wake;
mod webmark;
mod whereis;
#[cfg(windows)]
mod win32;
mod winui;
mod winupdate;
#[cfg(any(target_os = "linux", test))]
mod xdgapps;
#[cfg(any(target_os = "linux", test))]
mod xdgicons;
mod zippreview;

/// The application's id: Wayland's app_id and X11's WM_CLASS of every window of ours
/// ([`window_builder`]). The desktop matches a window to the desktop entry whose
/// `StartupWMClass=` names it (tools/installer/build-linux.sh, in the AppImage and the packages),
/// so a window pinned to the taskbar or the dock is the launcher's, whatever name an AppImage
/// manager gave the entry (#940). Also the entry's own name and the program's.
pub const APP_ID: &str = "misterdownloadmanager";

/// A new window's builder: every window of ours starts from it, so each carries [`APP_ID`]
/// (eframe gives the main window its app name, a dialog nothing). Without it a dialog had no
/// app_id on Wayland and X11's default WM_CLASS, the program's file name (an AppImage's own name),
/// so the dock showed it apart from the launcher and the main window (#940). Windows and macOS
/// have no such id: nothing changes there.
///
/// macOS: opaque, so AppKit draws the title bar on the window's own background (#3390). The
/// main window is made transparent (below, for a theme's drawn title bar), and eframe's OpenGL
/// gives a window whose builder says nothing about it the main window's transparency: from
/// macOS 26, which draws the bar from the window's background, every dialog's title and buttons
/// then floated over what was behind, and clicks there went through. The main window says
/// transparent after this, and so do the borderless ones (`chrome::borderless`).
pub fn window_builder() -> egui::ViewportBuilder {
    let builder = egui::ViewportBuilder::default().with_app_id(APP_ID);
    if cfg!(target_os = "macos") {
        builder.with_transparent(false)
    } else {
        builder
    }
}

/// The main window's title (dialogs find their owner by it).
pub const MAIN_TITLE: &str = concat!("Mister Download Manager ", env!("CARGO_PKG_VERSION"));

/// The app icon (art/, made with ChatGPT; sizes by tools/icon/build_icon.py), for windows that
/// show one as IDM's do: the 256 px size, which Linux's window managers scale down. Windows shrank
/// it badly (#3294): there each window gets the sizes it draws once it is framed
/// (`win32::give_icons`), and this one only until then. On macOS none: the Dock keeps the app
/// bundle's own icon (AppIcon.icns, every size, tools/installer/build-macos.sh), which an icon
/// set at run time would replace.
pub fn app_icon() -> std::sync::Arc<egui::IconData> {
    if cfg!(target_os = "macos") {
        // eframe takes an empty icon as "none" (AppTitleIconSetter).
        static NONE: std::sync::OnceLock<std::sync::Arc<egui::IconData>> =
            std::sync::OnceLock::new();
        return NONE.get_or_init(Default::default).clone();
    }
    static ICON: std::sync::OnceLock<std::sync::Arc<egui::IconData>> = std::sync::OnceLock::new();
    ICON.get_or_init(|| {
        std::sync::Arc::new(eframe::icon_data::from_png_bytes(logo::png(256)).unwrap_or_default())
    })
    .clone()
}

/// [`app_icon`] for a program's first window (the main one, the crash report's). None on Windows:
/// eframe would shrink it itself and give it to whichever window is active once, over the sizes
/// `win32::keep_window_icons` gives.
pub fn main_icon() -> std::sync::Arc<egui::IconData> {
    if cfg!(windows) {
        std::sync::Arc::default()
    } else {
        app_icon()
    }
}

/// Hands off the person's computer: nothing opens in their browser, file manager or programs
/// ([`launch`]). An off-screen run ([`offscreen`]) logs what would have opened instead, and so do
/// this crate's own tests, which run on a computer someone is using: the expired-link tests
/// opened their test server's `http://127.0.0.1:<port>/page` in that person's browser. (The
/// clipboard needs no such rule: tests write only a private one, `win32::private_clipboard`.)
pub fn hands_off() -> bool {
    offscreen() || cfg!(test)
}

/// MDM_OFFSCREEN=1, for screenshots and checks (tools/lab/docs-shots.ps1): every window opens
/// far off the screens, never takes the focus and has no taskbar button, and there is no tray
/// icon and no sound, so nothing shows while it runs. The windows still draw, and PrintWindow
/// captures them.
pub fn offscreen() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("MDM_OFFSCREEN").is_some_and(|v| v == "1"))
}

/// Pictures (MDM_TEST_ACTIVE): every window drawn as the focused one, title bars (winui::caption,
/// win32::keep_from_foreground for the system's own) and all, though off-screen windows never
/// have the focus. One switch, read once.
pub fn test_active() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("MDM_TEST_ACTIVE").is_some())
}

/// Pictures (MDM_TEST_CAPTION_STATE, e.g. `hover:close,pressed:maximize`): the drawn title bars'
/// buttons painted as under the pointer or pressed, though no pointer reaches a window off the
/// screens (the theme matrix's hover and pressed rows). Painting only: nothing is clicked. The
/// buttons: `close`, `maximize`, `minimize`, `tray`; read once.
pub fn test_caption_state() -> &'static [(String, String)] {
    static SET: std::sync::OnceLock<Vec<(String, String)>> = std::sync::OnceLock::new();
    SET.get_or_init(|| {
        let v = std::env::var("MDM_TEST_CAPTION_STATE").unwrap_or_default();
        v.split(',')
            .filter_map(|s| s.trim().split_once(':'))
            .map(|(state, button)| (state.trim().to_owned(), button.trim().to_owned()))
            .collect()
    })
}

/// The clipboard's text, if any. Never read in an off-screen run ([`offscreen`]): its windows
/// open from scripts, and the clipboard belongs to the person at the computer (Add URL's
/// address came from it, and was fetched). It may wait for the clipboard's owner for ever:
/// never called on the window's thread, only by `clipboard`'s reader (#418, #661).
pub fn clipboard_text() -> clipboard::Read {
    // Off-screen test copies: MDM_TEST_CLIPBOARD=<file> is what they find in the clipboard
    // (#709's checks of Add batch download from clipboard), read when they ask, as the
    // clipboard would be; the person's own clipboard is never read. No file: an empty
    // clipboard; a file that can't be read (a check holds it open, #1157's): one that can't be.
    if offscreen()
        && let Some(file) = std::env::var_os("MDM_TEST_CLIPBOARD")
    {
        return match std::fs::read_to_string(file) {
            Ok(text) => clipboard::Read::Text(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => clipboard::Read::NoText,
            Err(e) => {
                tracing::debug!("clipboard: not read now ({e})");
                clipboard::Read::Failed
            }
        };
    }
    // Nor in unit tests: the person's clipboard isn't theirs, and tests opening a window that
    // reads it (Download video's) on parallel threads corrupted the heap (Windows' clipboard,
    // opened from two threads at once).
    read_clipboard(offscreen() || cfg!(test), system_clipboard_text)
}

/// The system clipboard's text, read with arboard (under [`clipboard_lock`], [`read_clipboard`]).
/// An empty clipboard, or one that holds no text (or none arboard can convert), has no text; any
/// other error is a read that failed now (another program has the clipboard open, the system
/// refused) and says nothing of what it holds (#1157). On X11, arboard answers an owner that
/// doesn't answer in time as having no text: the two can't be told apart there.
#[cfg(not(target_os = "android"))]
fn system_clipboard_text() -> clipboard::Read {
    #[cfg(target_os = "linux")]
    let got = linux_clipboard_text();
    #[cfg(not(target_os = "linux"))]
    let got = arboard::Clipboard::new().and_then(|mut c| c.get_text());
    match got {
        Ok(text) => clipboard::Read::Text(text),
        Err(arboard::Error::ContentNotAvailable | arboard::Error::ConversionFailure) => {
            clipboard::Read::NoText
        }
        Err(e) => {
            // At most once a second (the watch's look), and only while it fails.
            tracing::debug!("clipboard: not read now ({e})");
            clipboard::Read::Failed
        }
    }
}

/// Linux: the clipboard's text through one arboard clipboard, kept by the thread that reads
/// ([`system_clipboard_text`]'s, the watch's), made again only after a read that failed. Made
/// anew for each look, in a Wayland session whose compositor has no clipboard protocol for
/// programs in the background (GNOME's) arboard connected to it, failed, fell back to X11's and
/// logged a warning every 2 s that buried the rest of the log (#2444). On X11 nothing changes:
/// arboard shares one connection for the whole program and opens one more for each read either
/// way.
#[cfg(target_os = "linux")]
fn linux_clipboard_text() -> Result<String, arboard::Error> {
    thread_local! {
        static KEPT: std::cell::RefCell<Option<arboard::Clipboard>> =
            const { std::cell::RefCell::new(None) };
    }
    KEPT.with_borrow_mut(|kept| {
        let clipboard = match kept {
            Some(c) => c,
            None => kept.insert(arboard::Clipboard::new()?),
        };
        let got = clipboard.get_text();
        if let Err(e) = &got
            && !matches!(
                e,
                arboard::Error::ContentNotAvailable | arboard::Error::ConversionFailure
            )
        {
            *kept = None;
        }
        got
    })
}

/// Android: arboard has no clipboard there; only the app in front may read it, through Java
/// (the Android app's part, android.rs `Host::clipboard`).
#[cfg(target_os = "android")]
fn system_clipboard_text() -> clipboard::Read {
    android::clipboard_read()
}

/// A number that changes whenever the clipboard does, so the watch for copied links
/// (clipboard.rs) reads it only then: Windows' sequence number. None where the system keeps none
/// a program can ask for without opening the clipboard (Linux, macOS): read at each look.
/// Off-screen test copies: when their `MDM_TEST_CLIPBOARD` file last changed (or never).
pub fn clipboard_changes() -> Option<u64> {
    if offscreen() {
        let changed = std::env::var_os("MDM_TEST_CLIPBOARD")
            .and_then(|f| std::fs::metadata(f).ok()?.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos() as u64);
        return Some(changed);
    }
    #[cfg(windows)]
    return Some(u64::from(win32::clipboard_sequence()));
    // Android: one its clipboard's listener counts (each read there shows the person a notice,
    // so the watch must not read once a second).
    #[cfg(target_os = "android")]
    return android::clipboard_changes();
    // Linux and macOS: no such number without the clipboard's own protocol (X11's XFixes,
    // macOS's changeCount): the watch reads the text each time, off the window's thread.
    #[cfg(not(any(windows, target_os = "android")))]
    None
}

/// How long a read or write of the clipboard waits for the one under way in this process.
/// Ours take milliseconds; one that waits on a program that owns the clipboard and hangs
/// (#418) is given up on, so the window's thread is never held by it for longer.
const CLIPBOARD_WAIT: std::time::Duration = std::time::Duration::from_millis(500);

/// One use of the clipboard at a time in the whole process, egui's copy and paste included
/// (the same lock, `egui_winit::clipboard::lock_system_clipboard`): Windows lets the threads
/// of a process open it at the same time, and two reads at once (the clipboard monitor's and
/// Add URL's) corrupted the heap and ended MDM (#629). None: the wait ran out.
fn clipboard_lock() -> Option<egui_winit::clipboard::SystemClipboardLock> {
    let lock = egui_winit::clipboard::lock_system_clipboard(CLIPBOARD_WAIT);
    if lock.is_none() {
        tracing::warn!("clipboard: still in use elsewhere in MDM, not read or written");
    }
    lock
}

/// `read` under [`clipboard_lock`]; `off`: not read at all, no text. A wait for the lock that
/// ran out is a read that failed: the clipboard wasn't looked at.
fn read_clipboard(off: bool, read: impl FnOnce() -> clipboard::Read) -> clipboard::Read {
    if off {
        return clipboard::Read::NoText;
    }
    let Some(_lock) = clipboard_lock() else {
        return clipboard::Read::Failed;
    };
    read()
}

/// Put `text` on the clipboard (egui hands it to the system after the frame). An off-screen
/// run leaves the clipboard alone and logs what it would have copied, for a check to read.
pub fn copy_text(ctx: &egui::Context, text: String) {
    // Android: egui's copy goes nowhere there; the Android app's clipboard takes it.
    #[cfg(target_os = "android")]
    {
        let _ = ctx;
        let _ = set_clipboard(&text);
    }
    #[cfg(not(target_os = "android"))]
    if let Some(text) = write_clipboard(offscreen(), text) {
        ctx.copy_text(text);
    }
}

/// [`copy_text`] at once, outside a frame; whether the clipboard took it (off-screen: logged,
/// and true).
pub fn set_clipboard(text: &str) -> bool {
    match write_clipboard(offscreen(), text.to_owned()) {
        #[cfg(not(target_os = "android"))]
        Some(text) => clipboard_lock().is_some_and(|_lock| {
            arboard::Clipboard::new()
                .and_then(|mut c| c.set_text(text))
                .is_ok()
        }),
        // Android: arboard has no clipboard there (the Android app's part, through Java).
        #[cfg(target_os = "android")]
        Some(text) => android::clipboard_write(&text),
        None => true,
    }
}

fn write_clipboard(off: bool, text: String) -> Option<String> {
    if off {
        tracing::info!("clipboard (off-screen, not copied): {text}");
        None
    } else {
        clipboard::own_copy(&text);
        Some(text)
    }
}

/// Where [`offscreen`] puts the main window: far off the screens, or at `MDM_OFFSCREEN_AT=x,y`.
/// That is for a machine whose screen nobody watches (the docs screenshots on GitHub's runner,
/// .github/workflows/docs-shots.yml): there the software OpenGL (Mesa's llvmpipe) presents
/// through GDI, which draws nothing off the screens.
pub fn offscreen_at() -> [f32; 2] {
    std::env::var("MDM_OFFSCREEN_AT")
        .ok()
        .and_then(|v| {
            let (x, y) = v.split_once(',')?;
            Some([x.trim().parse().ok()?, y.trim().parse().ok()?])
        })
        .unwrap_or([-20000.0, -20000.0])
}

/// A window's builder as [`offscreen`] wants it; unchanged otherwise. Dialogs open centred on
/// the main window, so they are off the screens with it.
pub fn quiet(builder: egui::ViewportBuilder) -> egui::ViewportBuilder {
    if offscreen() {
        builder.with_active(false).with_taskbar(false)
    } else {
        builder
    }
}

/// The most worker threads the runtime downloads run on starts (#2447). Tokio's default is one
/// per logical core: 16 on a 16-core PC, 53 threads in all, idle. Downloads wait on the network
/// and the disk (the disk's writes run on the runtime's blocking threads, apart from these).
/// Measured there (10 HTTPS downloads of 100 MB at once from 127.0.0.1, then a 1 GB torrent from
/// four seeders on 127.0.0.1, 5 interleaved runs each): 4 workers kept both at full speed, as
/// fast as 16 (0.91 s and 2.56 s against 1.01 s and 2.58 s), with 12 fewer threads; 2 workers
/// fell behind (4.47 s and 3.83 s).
const RUNTIME_WORKERS: usize = 4;

/// The runtime downloads, torrents, the remote control and the window's other background work
/// run on: [`RUNTIME_WORKERS`] workers, or one per core when there are fewer. `TOKIO_WORKER_THREADS`
/// still sets the number, as for any Tokio program.
pub(crate) fn runtime() -> std::io::Result<tokio::runtime::Runtime> {
    let mut builder = tokio::runtime::Builder::new_multi_thread();
    if std::env::var_os("TOKIO_WORKER_THREADS").is_none() {
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        builder.worker_threads(RUNTIME_WORKERS.min(cores));
    }
    builder.enable_all().build()
}

/// How this start shows the main window (#226).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// In front, as a start by the user does.
    Shown,
    /// Started with the session (the startup entry's [`mdm_ipc::STARTUP`]): hidden, downloads,
    /// queues and the Scheduler running. It stays in the notification area once MDM's icon is
    /// there, or shows minimized if none comes (app.rs `at_login`, decided there alone).
    Session,
    /// Started hidden by the browser host or a background caller ([`mdm_ipc::FROM_HOST`], #1333):
    /// the main window is hidden, without marking an OS session login.
    Hidden,
    /// Started with the session where a window can't be hidden (a desktop with a dock or a
    /// taskbar on Wayland): minimized.
    Minimized,
}

/// How a start shows the main window: `at_login` when the startup entry started it, `hidden`
/// when started hidden from host, `can_hide` where a window can be hidden ([`can_hide`]).
fn start_mode(at_login: bool, hidden: bool, can_hide: bool) -> Start {
    match (at_login, hidden, can_hide) {
        (true, _, true) => Start::Session,
        (true, _, false) => Start::Minimized,
        (false, true, true) => Start::Hidden,
        (false, true, false) => Start::Minimized,
        (false, false, _) => Start::Shown,
    }
}

/// Whether a window can be hidden here (`unix::can_hide_main_window`).
fn can_hide() -> bool {
    #[cfg(target_os = "linux")]
    return unix::can_hide_main_window();
    #[cfg(not(target_os = "linux"))]
    true
}

/// Whether the main window can wait hidden in the notification area (Options' tooltip): a tray
/// shows MDM's icon (Linux: a tray host is there, #59) and the window can be hidden.
pub fn can_start_in_tray() -> bool {
    can_hide() && tray::available()
}

/// The desktop program (`main.rs`).
pub fn main() -> std::process::ExitCode {
    // Setup's check that MDM can run here (#2544): before anything of the app starts, so it
    // opens no window and never touches the data folder.
    if selfcheck::asked() {
        return selfcheck::main();
    }
    renderer::mark_start();
    // PAC's myIpAddress from the routing table, not a UDP socket (a firewall prompt, #35).
    #[cfg(windows)]
    mdm_engine::net::set_source_lookup(win32::source_address);
    // yt-dlp, ffmpeg and the other helpers fail with a status instead of Windows' own dialog.
    #[cfg(windows)]
    mdm_tools::proc::set_quiet_start(win32::without_error_dialogs);
    // Whether paths may pass Windows' MAX_PATH (#1102): names are fitted to it while they may
    // not. Linux and macOS have no such switch, only their own fixed limits (naming::Limits).
    #[cfg(windows)]
    mdm_engine::naming::set_long_paths(win32::long_paths_enabled());
    // misterdownloadmanager-cli's commands (crates/cli): its launcher starts this program for
    // them. Nothing of the app's runs: no window, instance, crash monitor or crash log.
    // `misterdownloadmanager --version` (or `--help`) alone is the command line's too: it prints
    // and ends, instead of starting the app with whatever data folder it was given (#2650: a
    // `--version` started a second MDM, whose "can't open its windows" box came after the first).
    let args_os: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if let Some(cli) = mdm_cli::launched(args_os.clone()).or_else(|| info_only(&args_os)) {
        // On a thread with room for the command line's parser: its many commands (clap's
        // derive) take more than the main thread's 1 MB on Windows in a debug build.
        let run = move || {
            // The default browser's User-Agent (#668): a command's download starts at once, so
            // it waits for it a moment (Windows reads it from the registry; Linux and macOS may
            // ask the browser its version). Only `get` and `resume` download with it: the others
            // don't wait.
            let found = defaultbrowser::start();
            if mdm_cli::downloads(&cli.args) {
                defaultbrowser::wait(&found, std::time::Duration::from_secs(3));
            }
            // A windowed program has no console: the launcher's, unless the output goes to a
            // file or a pipe. On Linux and macOS the launcher became this process, terminal and
            // all.
            #[cfg(windows)]
            win32::cli_console(cli.launcher);
            // Downloads go through the debrid accounts of Options → Accounts (#44), and
            // Options' proxy, DNS and network adapter (#1556).
            mdm_cli::main_with(cli.args, Some(&debrid::CliAccounts), settings::cli_net())
        };
        return std::thread::Builder::new()
            .name("cli".into())
            .stack_size(16 << 20)
            .spawn(run)
            .ok()
            .and_then(|t| t.join().ok())
            .unwrap_or(std::process::ExitCode::FAILURE);
    }
    // The Windows uninstaller, when the user chose to remove the data too: MDM's sign-ins leave
    // the system's keychain with it (#44).
    if std::env::args().nth(1).as_deref() == Some("--forget-sign-ins") {
        return secrets::forget_all();
    }
    // The network notice's Unblock (#2545, netcheck.rs), started elevated: turns off the Windows
    // Firewall rules that block this program's own outgoing connections, and nothing else.
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some(netcheck::UNBLOCK) {
        return netcheck::unblock_main();
    }
    // Torrents and Windows Firewall (#1663, firewall.rs): Allow's elevated helper adds this
    // program's inbound rules; the uninstaller's (and Torrent settings' Remove) takes them away.
    #[cfg(windows)]
    match std::env::args().nth(1).as_deref() {
        Some(firewall::ALLOW) => return firewall::allow_main(),
        Some(firewall::REMOVE) => return firewall::remove_main(),
        _ => {}
    }
    // The local time's offset, asked on a thread of its own from now on (#536).
    clock::start();
    // A server (#157): the app without a window.
    let all: Vec<String> = std::env::args().skip(1).collect();
    let headless = headless::asked(&all);
    let code = if headless {
        headless::main(all)
    } else {
        match app() {
            Ok(()) => std::process::ExitCode::SUCCESS,
            // As `main` returning the error would.
            Err(e) => {
                eprintln!("Error: {e:?}");
                std::process::ExitCode::FAILURE
            }
        }
    };
    // The log's last lines, still on their way to the file (its own thread, #513).
    mdm_crash::logs::flush(LOG_AT_THE_END);
    // Linux: the window's work is done (the list saved, the crash monitor told it's a clean end):
    // the process ends without the libraries' exit handlers, as a session's end does. Left to
    // them, the window system's event loop, kept by eframe for the main thread, is dropped by the
    // C library's exit, and its keyboard library (libxkbcommon) crashed doing so on some systems
    // (CachyOS, Exit from the tray: a crash report after a normal Exit, #2526).
    #[cfg(target_os = "linux")]
    if !headless {
        use std::io::Write;
        let _ = std::io::stdout().flush();
        unix::exit_now(i32::from(code != std::process::ExitCode::SUCCESS));
    }
    code
}

/// `--version`, `-V`, `--help` or `-h` as the program's only argument: the command line's (it
/// prints and ends), not the app's (#2650).
fn info_only(args: &[std::ffi::OsString]) -> Option<mdm_cli::Launch> {
    let [_, only] = args else {
        return None;
    };
    ["--version", "-V", "--help", "-h"]
        .iter()
        .any(|f| only == f)
        .then(|| mdm_cli::Launch {
            launcher: None,
            args: vec![only.clone()],
        })
}

/// How long MDM's end waits for its log's last lines (a disk that holds them longer loses them).
const LOG_AT_THE_END: std::time::Duration = std::time::Duration::from_secs(2);

fn app() -> eframe::Result {
    // MDM's crash monitor (crash.rs started it): the report window when the app crashes or
    // freezes; it never becomes MDM's instance.
    let all: Vec<String> = std::env::args().collect();
    if let Some(m) = mdm_crash::MonitorArgs::parse(&all) {
        return crashui::monitor_main(m);
    }

    // A windowed app has no console: record panics in %APPDATA%\misterdownloadmanager\crash.log.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(dir) = mdm_ipc::data_dir() {
            let _ = std::fs::create_dir_all(&dir);
            let bt = std::backtrace::Backtrace::force_capture();
            let _ = std::fs::write(dir.join("crash.log"), format!("{info}\n\n{bt}"));
        }
        default_hook(info);
    }));

    // IDM-style command line; hand it to a running instance if there is one.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = mdm_ipc::parse_args(&args);
    // Started by an update (update.rs): the old copy may still be closing; this one waits for
    // it rather than handing it anything.
    let after_update = args.iter().any(|a| a.eq_ignore_ascii_case(update::UPDATED));
    // A second launch brings the running copy's window to the front: this launch, just started
    // by the user, passes its right to the foreground on (as the browser's native host does), so
    // Windows lets it come forward with no trick (#1645).
    #[cfg(windows)]
    if !after_update && let Some(pid) = mdm_ipc::app_pid() {
        win32::allow_foreground(pid);
    }
    // Every attempt to hand the command over carries one id: the running app takes it once,
    // however many attempts reach it (#1651: an attempt whose answer came late was sent again, and
    // the app got a `/d` twice).
    let handover = mdm_ipc::Handover::new(cmd.clone().unwrap_or_default());
    let exit = cmd.as_ref().is_some_and(|c| c.exit);
    if !after_update && handover.send().is_ok() {
        return Ok(());
    }
    // No instance answered. Only one launch may become the instance (two started together
    // would both get here); the other forwards its command once the winner listens. So does a
    // launch whose one attempt failed while the app runs (its channel busy, a connection the
    // system didn't let through in time, an answer late): `/exit` too, which was given up
    // then, and the app went on running (#1651).
    let lock = if after_update {
        update::lock_after_update()
    } else {
        mdm_ipc::instance_lock()
    };
    let Some(_instance) = lock else {
        let wait = std::time::Duration::from_secs(10);
        let _ = if exit {
            // Until it has it, or has quit (the instance lock free again: an earlier attempt
            // reached it, its answer didn't come back).
            handover.send_while(wait, || mdm_ipc::instance_lock().is_none())
        } else {
            handover.send_waiting(wait)
        };
        return Ok(());
    };
    // `/exit` starts nothing when no app runs.
    if exit && !after_update {
        return Ok(());
    }
    #[cfg(windows)]
    win32::mark_running();
    // Started with the session (#226) or from browser native messaging host (#1333): read before
    // the command goes to the channel; the start's mode once the window system is known (below).
    let at_login = cmd.as_ref().is_some_and(|c| c.startup);
    let from_host = cmd.as_ref().is_some_and(|c| c.hidden);
    // This launch is MDM: its fonts are looked up while the rest starts (only the instance pays
    // for them, not a launch that hands its command over).
    theme::prepare_fonts();
    // And the file icons' themes (Linux: gsettings), off the window's thread.
    #[cfg(target_os = "linux")]
    unix::prepare_file_icons();
    // What an earlier update set aside (old programs, a Mac's old app, downloaded files).
    update::tidy(after_update);
    // The command channel opens now, before the window: the browser's host that started MDM
    // waits for it, and what arrives meanwhile is handled at the first frame. Without it the
    // app still works; it just can't receive commands.
    let (tx, commands) = std::sync::mpsc::channel();
    if let Some(cmd) = cmd {
        let _ = tx.send(mdm_ipc::Incoming { cmd, reply: None });
    }
    let window: std::sync::Arc<std::sync::OnceLock<egui::Context>> = Default::default();
    let wake = window.clone();
    let wake: std::sync::Arc<dyn Fn() + Send + Sync> = std::sync::Arc::new(move || {
        // A command came in: someone waits for the window's answer, hidden or not (#1126).
        crash::asked();
        // The main window's pass reads the commands (`App::tick`), whichever window draws now:
        // `request_repaint` asks for the window being drawn at this moment, a dialog's when
        // one is open, and the main window, minimized, waited for its next timed pass (#1651).
        if let Some(ctx) = wake.get() {
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    });
    #[cfg(target_os = "linux")]
    let wake_at_end = wake.clone();
    // macOS: so do the .torrent files and magnet links Finder and the browsers hand over (#698).
    #[cfg(target_os = "macos")]
    unix::open_events::start(tx.clone(), wake.clone());
    // The remote control (#141) sends its commands down the same channel.
    let sink = mdm_ipc::Sink::new(tx.clone(), wake.clone());
    // Downloads run on a Tokio runtime; the UI thread only reads snapshots.
    let rt = runtime().expect("tokio runtime");
    let handle = rt.handle().clone();
    // The browser's quality menu: its look-ups and the questions about them are answered on the
    // channel's own threads as they come, never waiting for the window's frames (one that came
    // before the first frame was answered `busy`: videolookup.rs `Menu`). The window takes the
    // same look-ups (`App::share_lookups`).
    let menu = videolookup::Menu::starting();
    let _ = mdm_ipc::serve_answering(tx, move || wake(), {
        let (menu, rt) = (menu.clone(), handle.clone());
        move |cmd: &mdm_ipc::Command| videolookup::answer_here(&menu, cmd, &rt)
    });
    // The list and settings, read before the window opens: it comes back where it was left.
    let loaded = store::load();
    // Its language and Options' subtitles: the menu's answers about found videos are given
    // from now on (before, they are `pending`, and the browser asks again).
    i18n::set_lang(loaded.settings.language.as_deref());
    menu.lock().set_sub_pref(&loaded.settings.video_subs);
    // View → Interface size (#262), or MDM_ZOOM=2 (everything drawn twice as large: sharp 2×
    // screenshots, the windows' sizing at high display scaling). The window is made before the
    // zoom applies: its sizes are given zoomed here.
    let z = scale::startup(loaded.settings.interface_size);
    // The log (release builds too) and the crash monitor. The interface's font and text size come
    // after it: a saved file that can't be read warns from the `ui-font` thread, and that line
    // must reach a logger that exists (#1489).
    if let Some(data) = mdm_ipc::data_dir() {
        mdm_crash::logs::init(&data, mdm_crash::logs::APP);
        tracing::info!(
            "Mister Download Manager {} ({}) starting",
            help::VERSION,
            help::COMMIT
        );
        // A save cut short by a crash or a power cut leaves its staging file beside the file
        // it was writing (craft-atomic's `.<name>.<pid>-<n>.craft_tmp`); the file itself is
        // whole. Those in the data folder go once they are an hour old: no save into it takes
        // that long, this instance's or a command line's, so one still being written stays.
        match craft_atomic::sweep_temp_files(&data, std::time::Duration::from_secs(3600)) {
            Ok(0) => {}
            Ok(n) => tracing::info!("removed {n} staging file(s) an interrupted save left"),
            Err(e) => tracing::warn!("staging files not swept: {e}"),
        }
    }
    // View → Font (#1489): the interface's own font and text size, apart from that zoom.
    theme::init_smooth_text(loaded.settings.smooth_text);
    theme::set_ui_font(loaded.settings.interface_font.clone(), false, false);
    theme::init_text_size(loaded.settings.interface_text_size);
    // The default browser, looked for once on a thread of its own (logged): its User-Agent is
    // the one links added by hand go with (#668).
    defaultbrowser::start();
    if let Some(data) = mdm_ipc::data_dir() {
        crash::start(
            &data,
            crash::session(
                loaded.settings.language.as_deref().unwrap_or("system"),
                loaded.settings.dark_mode_support,
            ),
            at_login,
        );
    }
    // This thread is the window's: from its first frame on, it makes no file call (#1292,
    // diskwatch.rs; debug builds log any it makes).
    diskwatch::start();
    // Which helpers are there, looked for beside the window from now on (helperstatus.rs).
    helperstatus::refresh();
    // Linux: the session's end (logind's SIGTERM at logout or shutdown) is heard from now on,
    // and run at the window's next frame (`Shared::logic`).
    #[cfg(target_os = "linux")]
    unix::on_session_end(rt.handle(), wake_at_end);
    // Linux: the libraries the window loads when it opens (#265). Without them it can't open
    // (winit stopped at start): MDM says what's missing, in its language, and how to install it.
    #[cfg(target_os = "linux")]
    {
        i18n::set_lang(loaded.settings.language.as_deref());
        // View → Window system's choice (#624): the same however MDM was started.
        unix::set_window_system_pick(loaded.settings.window_system);
        let ws = unix::window_system();
        if !ws.missing.is_empty() {
            crash::clean_exit();
            unix::tell_window_failed(&unix::missing_text(&ws.missing, true));
            std::process::exit(1);
        }
        if !ws.x11_missing.is_empty() {
            let text = unix::missing_text(&ws.x11_missing, false);
            eprintln!("{text}");
            tracing::warn!("{text}");
        }
    }
    // Started with the session (#226) or from host (#1333): in the notification area, not in
    // front, where a window can be hidden (Linux: known once the window system is chosen above,
    // with the saved choice).
    let start = start_mode(at_login, from_host, can_hide());
    // Secrets from before (sealed, or kept as they were) go to the system's keychain now; the
    // list is saved with their references once it holds them (secrets.rs, #44).
    let _ = loaded.settings.for_disk();
    #[cfg(unix)]
    use unix::on_a_screen;
    #[cfg(windows)]
    use win32::on_a_screen;
    let saved = loaded
        .settings
        .window
        .filter(|_| scale::test_zoom().is_none() && !offscreen())
        .filter(|[x, y, w, h]| *w >= 600 && *h >= 300 && on_a_screen(x + 40, y + 10));
    let size = saved.map_or([930.0 * z, 470.0 * z], |[_, _, w, h]| [w as f32, h as f32]);
    // MDM_PHONE=1 (phone.rs): a phone's screen (a Pixel's 412 × 892 points), to look at the
    // phone's layout on a desktop; MDM_PHONE=360, a phone that many points wide.
    let phone_var = std::env::var("MDM_PHONE").ok();
    let phone = phone_var.is_some();
    let phone_w = phone_var
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|w| (320.0..600.0).contains(w))
        .unwrap_or(412.0);
    let (size, min) = if phone {
        ([phone_w * z, 892.0 * z], [320.0 * z, 480.0 * z])
    } else {
        (size, [600.0 * z, 300.0 * z])
    };
    let mut viewport = quiet(
        window_builder()
            .with_title(MAIN_TITLE)
            .with_inner_size(size)
            .with_min_inner_size(min)
            .with_maximized(loaded.settings.window_maximized && !offscreen())
            .with_icon(main_icon()),
    );
    if let Some([x, y, ..]) = saved {
        viewport = viewport.with_position([x as f32, y as f32]);
    }
    if offscreen() {
        viewport = viewport.with_position(offscreen_at());
    }
    // Linux: transparent where a compositor composes it, for a drawn look's corners and shadow
    // (unix::csd, theme API step 8); its visual can't change once it exists.
    #[cfg(target_os = "linux")]
    if unix::csd::transparent_main() {
        viewport = viewport.with_transparent(true);
    }
    // Linux: built without the window manager's decorations when it starts in a drawn look, so
    // the window manager places the window itself where it was saved, not its frame there
    // (stripped at the first frame instead, xfwm4 kept the window where its frame had put it:
    // a few pixels further at each start).
    #[cfg(target_os = "linux")]
    if unix::csd::undecorated_main(theme::draws_caption(&theme::startup_id(
        &loaded.settings.theme,
    ))) {
        viewport = viewport.with_decorations(false);
    }
    // macOS: a window that can be transparent, for a drawn look's title bar (theme API step 9,
    // unix::frame_apply): the outside of its rounded corners is left so. Only a window made so
    // gets a surface with an alpha channel; the System look paints the whole window, and
    // frame_apply makes it opaque again.
    #[cfg(target_os = "macos")]
    {
        viewport = viewport.with_transparent(true);
    }
    // Hidden from its first frame on (eframe keeps a root window built hidden so), until the
    // app knows whether its tray icon is shown (app.rs at_login).
    if matches!(start, Start::Session | Start::Hidden) {
        if start == Start::Session {
            tracing::info!("started with the session: hidden");
        } else {
            tracing::info!("started from host: hidden");
        }
        viewport = viewport.with_visible(false);
    }
    // OpenGL or Direct3D (View → Draw with, #89), the next way when one can't start (Direct3D on
    // WARP before OpenGL, #847).
    // A first frame late in a start with the session is the busy login's first (#1205).
    renderer::started_with_session(at_login);
    // View → Draw with → Software, or `--software-drawing` for this start (#2729).
    let plan = renderer::plan_for(
        loaded.settings.renderer,
        renderer::software_asked(loaded.settings.software_drawing, &args),
        renderer::overridden(&args).as_deref(),
        renderer::Known::read(),
    );
    #[cfg(target_os = "macos")]
    let menu_bar_only = start == Start::Session;
    let options = || eframe::NativeOptions {
        viewport: viewport.clone(),
        // Linux: X11 (XWayland) over Wayland when both are there, so menus open where clicked.
        #[cfg(target_os = "linux")]
        event_loop_builder: unix::event_loop_hook(),
        // Windows: the wheel reaches a drop-down list under the pointer whatever the system's
        // "Scroll inactive windows" says.
        #[cfg(windows)]
        event_loop_builder: Some(win32::event_loop_hook()),
        #[cfg(target_os = "macos")]
        event_loop_builder: menu_bar_only.then(unix::login_event_loop_hook),
        ..Default::default()
    };
    let result = renderer::run(APP_ID, &plan, options, move |cc| {
        #[cfg(windows)]
        win32::set_main_window(cc);
        #[cfg(target_os = "linux")]
        unix::set_main_window(cc);
        // A Wayland window comes on the screen with its first frame, however it was built.
        #[cfg(target_os = "linux")]
        if matches!(start, Start::Session | Start::Hidden)
            && unix::on_wayland()
            && let Some(main) = cc.winit_window()
        {
            main.set_visible(false);
        }
        scale::start(&cc.egui_ctx, z);
        // The phone's layout looked at on a desktop (MDM_PHONE): its dialogs in the window, as
        // Android has them (one window), not windows of their own.
        if phone {
            cc.egui_ctx.set_embed_viewports(true);
        }
        let _ = window.set(cc.egui_ctx.clone());
        clipboard::wake(&cc.egui_ctx);
        renderer::test_slow_start();
        let app = std::rc::Rc::new(std::cell::RefCell::new(app::App::new(
            &cc.egui_ctx,
            handle,
            commands,
            sink,
            loaded,
            start,
        )));
        // The look-ups the command channel answered and answers, the window's too.
        app.borrow_mut().share_lookups(menu);
        // MDM started itself again after its graphics device was lost (renderer.rs
        // `start_again`, #2278): the downloads the last copy ran go on.
        // Shared as running until the first tick starts them: a copy that ends before then
        // hands them on again.
        let interrupted = interrupted::take();
        interrupted::share_running(interrupted.iter().copied());
        app.borrow_mut().resume_at_start(interrupted);
        // The session's end saves as an Exit saves, and MDM ends. Windows (shut down, restart,
        // sign out, an installer's Restart Manager): before Windows is answered. Linux (logout,
        // shutdown): logind's SIGTERM at the next frame (`Shared::logic`, heard since the start:
        // `unix::on_session_end`), or the X server going away (GNOME's ends at logout before the
        // SIGTERM comes) as soon as winit or Xlib finds out (`unix::on_display_lost`); Wayland's
        // lost connection ends winit's loop, and eframe drops the app, which saves as an Exit
        // does (unchecked). macOS: AppKit's terminate at logout reaches
        // eframe as winit's exit, which drops the app (`Drop` saves as an Exit does, and tells
        // the crash monitor the exit was clean: #1125); signals aren't how macOS ends a session.
        #[cfg(windows)]
        {
            let app = std::rc::Rc::downgrade(&app);
            win32::on_session_end(move |why| end_session(&app, why));
            // The session's lock and unlock (#1773): pop-ups that waited show once it is
            // unlocked, at the frame this asks for.
            let ctx = cc.egui_ctx.clone();
            win32::watch_session_lock(move || ctx.request_repaint());
        }
        #[cfg(target_os = "linux")]
        {
            let app = std::rc::Rc::downgrade(&app);
            unix::on_display_lost(cc, move || {
                match app.upgrade() {
                    // Busy in its frame: the next one (`Shared::logic`).
                    Some(app) if app.try_borrow_mut().is_err() => return false,
                    Some(app) => drop(save_for_session_end(&app, unix::SessionEnd::DisplayLost)),
                    None => crash::clean_exit(),
                }
                mdm_crash::logs::flush(LOG_AT_THE_END);
                true
            });
        }
        Shared(app)
    });
    // No way of drawing started: said in a message box, instead of an end without a word. In
    // Windows 7's build OpenGL is the only way (no Direct3D 12 there, docs/windows-7.md), so it
    // names the OpenGL 2.1 driver it needs; elsewhere Direct3D 12, its software renderer and
    // OpenGL all failed, so it points at the graphics driver. The details are the last way's
    // error, as the log has it.
    #[cfg(windows)]
    if let Err(e) = &result
        && !renderer::drew()
        && !offscreen()
    {
        #[cfg(target_vendor = "win7")]
        let template = i18n::t(
            // i18n: Windows 7: a message box when Mister Download Manager can't draw its windows at all: Windows 7 has only OpenGL for it, and this computer's graphics driver has no OpenGL 2.1 or later (a PC without its graphics card's driver, a virtual machine, Remote Desktop); {details} = the system's error, in English
            "Mister Download Manager can't open its windows: on Windows 7 it needs a graphics driver with OpenGL 2.1 or later, and this computer's has none. Install your graphics card's driver (from its maker or Windows Update), then start Mister Download Manager again.\n\n{details}",
        );
        #[cfg(not(target_vendor = "win7"))]
        let template = i18n::t(
            // i18n: Windows 10 and 11: a message box when Mister Download Manager can't draw its windows at all: none of the ways it draws them (Direct3D 12, Windows' software renderer for it, OpenGL) started on this computer; {details} = the system's error, in English
            "Mister Download Manager can't open its windows: none of the ways it draws them worked on this computer. Install or update your graphics card's driver (from its maker or Windows Update), then start Mister Download Manager again.\n\n{details}",
        );
        let details = short(&e.to_string(), 300);
        // Windows 7's build (#2651) and 32-bit Windows 10 and 11 (where WARP can't draw either):
        // Mesa's llvmpipe offered first, when it isn't here yet (once here, the plan tried it, and
        // this message says that failed too).
        #[cfg(any(not(gpu), all(windows, target_arch = "x86")))]
        if renderer::mesa_dll().is_none() {
            // A runtime of its own for the list and the download (#3175): on the app's, after its
            // window failed, the list's two small requests waited past 30 s in a 32-bit Windows 10
            // VM where the same build's command line fetched it in 1 s. The app's runtime if a new
            // one can't be made.
            let fresh = runtime().ok();
            match softgl::offer_without_windows(fresh.as_ref().unwrap_or(&rt), &details) {
                softgl::NoWindows::Installed => renderer::start_again("Mesa's llvmpipe installed"),
                softgl::NoWindows::Done => {
                    crash::clean_exit();
                    return result;
                }
                softgl::NoWindows::NotOffered(why) => {
                    tracing::info!("Mesa's software renderer isn't offered: {why}");
                }
            }
        }
        let text = i18n::fmt(template, &[("details", &details)]);
        win32::message_box("Mister Download Manager", &text);
    }
    crash::clean_exit();
    result
}

/// `text`'s first `max` characters, with "…" when it is longer (an error's details for a message
/// box: OpenGL's can list a whole pixel format).
#[cfg(windows)]
fn short(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// The app as eframe runs it, shared with the window's own messages: the session's end saves
/// through it between two frames (`end_session`).
struct Shared(std::rc::Rc<std::cell::RefCell<app::App>>);

impl eframe::App for Shared {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // Linux: the session ends (logind's SIGTERM, unix::on_session_end; or the display went
        // away during the last frame, unix::on_display_lost): saved before this frame does
        // anything, and the process ends, as logind would end it.
        #[cfg(target_os = "linux")]
        if let Some(why) = unix::session_ending() {
            drop(save_for_session_end(&self.0, why));
            mdm_crash::logs::flush(LOG_AT_THE_END);
            unix::exit_now(0);
        }
        eframe::App::logic(&mut *self.0.borrow_mut(), ctx, frame);
        // macOS: the windows' AppKit state in the log when it changes (#3390).
        #[cfg(target_os = "macos")]
        unix::macos_log_windows();
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        eframe::App::ui(&mut *self.0.borrow_mut(), ui, frame);
    }

    /// Linux, a transparent main window (a theme's drawn chrome where a compositor runs, theme
    /// API step 8), and macOS's while a theme draws its title bar (step 9): cleared to nothing, so its corners' outside and its shadow's margin show what
    /// is under the window; MDM paints the rest. Elsewhere eframe's own.
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        #[cfg(target_os = "linux")]
        if unix::csd::transparent() {
            return [0.0; 4];
        }
        // macOS: the main window while its title bar is a drawn look's (theme API step 9): the
        // same, the outside of its top corners left to what is under the window.
        #[cfg(target_os = "macos")]
        if unix::macos_main_transparent() {
            return [0.0; 4];
        }
        let _ = visuals;
        egui::Color32::from_rgba_unmultiplied(12, 12, 12, 180).to_normalized_gamma_f32()
    }
}

/// The session ends: the app's end as an Exit's (`App::end_session`), within the time the
/// system gives (Windows: 5 s before it says MDM keeps the computer from shutting down), and the
/// crash monitor told it's a clean one. The process ends right after (the caller): the app, when
/// it could be reached, for what's left before.
#[cfg(any(windows, target_os = "linux"))]
fn save_for_session_end(
    app: &std::cell::RefCell<app::App>,
    why: impl std::fmt::Debug,
) -> Option<std::cell::RefMut<'_, app::App>> {
    let app = match app.try_borrow_mut() {
        Ok(mut app) => {
            app.end_session();
            Some(app)
        }
        // In the middle of a frame (a window of the system's open in it): the list and the
        // downloads as last saved.
        Err(_) => {
            tracing::warn!("the session ends during a frame: nothing more is saved");
            None
        }
    };
    tracing::info!("ending with the session ({why:?})");
    crash::clean_exit();
    app
}

/// Windows' session ends (win32::on_session_end): saved (`save_for_session_end`), and the
/// process ends, as Windows would end it once answered (the Restart Manager waits for it to).
#[cfg(windows)]
fn end_session(app: &std::rc::Weak<std::cell::RefCell<app::App>>, why: win32::SessionEnd) {
    let app = app.upgrade();
    let mut saved = match app.as_deref() {
        Some(app) => save_for_session_end(app, why),
        None => {
            tracing::info!("ending with the session ({why:?})");
            crash::clean_exit();
            None
        }
    };
    if why == win32::SessionEnd::Closed
        && let Some(app) = saved.as_mut()
    {
        app.take_down_tray();
    }
    mdm_crash::logs::flush(LOG_AT_THE_END);
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::{Start, start_mode};
    use crate::clipboard::Read;

    /// The tests that take the process-wide clipboard lock, one at a time: they run in parallel
    /// in one process, and the reads of one waited out the others' (more than the 500 ms a read
    /// waits), so a read meant to go through came back empty.
    static CLIPBOARD_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn clipboard_test() -> std::sync::MutexGuard<'static, ()> {
        CLIPBOARD_TESTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Started with the session (#226) or from host (#1333): hidden (the tray decided by
    /// the app), or minimized where a window can't be hidden; a start by the user shows the window.
    #[test]
    fn a_start_with_the_session_waits_in_the_tray() {
        assert_eq!(start_mode(true, false, true), Start::Session);
        assert_eq!(start_mode(true, false, false), Start::Minimized);
        assert_eq!(start_mode(false, true, true), Start::Hidden);
        assert_eq!(start_mode(false, true, false), Start::Minimized);
        assert_eq!(start_mode(false, false, true), Start::Shown);
        assert_eq!(start_mode(false, false, false), Start::Shown);
    }

    /// `--version` and `--help` alone print and end, as the command line's (#2650): they never
    /// start the app; with anything else, or more, the program is the app's as before.
    #[test]
    fn version_and_help_alone_are_the_command_lines() {
        let args = |a: &[&str]| -> Vec<std::ffi::OsString> { a.iter().map(Into::into).collect() };
        for flag in ["--version", "-V", "--help", "-h"] {
            let got = super::info_only(&args(&["mdm.exe", flag])).expect(flag);
            assert_eq!(got.args, args(&[flag]));
            assert_eq!(got.launcher, None);
        }
        assert!(super::info_only(&args(&["mdm.exe"])).is_none());
        assert!(super::info_only(&args(&["mdm.exe", "/d", "https://example.com/a"])).is_none());
        assert!(super::info_only(&args(&["mdm.exe", "--version", "/show", "options"])).is_none());
        assert!(super::info_only(&args(&["mdm.exe", "/updated"])).is_none());
    }

    /// The "can't open its windows" message box's details: an error cut to its first characters.
    #[test]
    #[cfg(windows)]
    fn a_long_error_is_cut_for_its_message_box() {
        assert_eq!(super::short("abc", 3), "abc");
        assert_eq!(super::short("abcd", 3), "abc…");
        assert_eq!(super::short("ééé", 2), "éé…");
    }

    /// An off-screen run neither reads the clipboard (Add URL, Batch, the clipboard monitor…)
    /// nor writes it (Copy magnet link, Copy…): it logs what it would have copied.
    #[test]
    fn offscreen_runs_leave_the_clipboard_alone() {
        let _one = clipboard_test();
        let mut asked = false;
        let got = super::read_clipboard(true, || {
            asked = true;
            Read::Text("https://meet.example/abc".into())
        });
        assert_eq!(got, Read::NoText);
        assert!(!asked, "the clipboard isn't even opened");
        assert_eq!(
            super::read_clipboard(false, || Read::Text("x".into())),
            Read::Text("x".into())
        );
        assert_eq!(
            super::write_clipboard(true, "magnet:?xt=urn:btih:ab".into()),
            None
        );
        assert_eq!(
            super::write_clipboard(false, "magnet:?xt=urn:btih:ab".into()),
            Some("magnet:?xt=urn:btih:ab".into())
        );
    }

    /// #1157: a read that waited out the lock (another use of the clipboard in MDM held it) is
    /// a read that failed, not an empty clipboard: the watch for copied links keeps what it saw.
    #[test]
    fn a_read_that_waits_out_the_lock_failed() {
        let _one = clipboard_test();
        let (held, holding) = std::sync::mpsc::channel();
        let (release, released) = std::sync::mpsc::channel::<()>();
        let holder = std::thread::spawn(move || {
            let _lock = super::clipboard_lock().expect("the lock is free");
            held.send(()).unwrap();
            let _ = released.recv();
        });
        holding.recv().unwrap();
        let mut asked = false;
        let got = super::read_clipboard(false, || {
            asked = true;
            Read::Text("x".into())
        });
        assert_eq!(got, Read::Failed);
        assert!(!asked, "not read without the lock");
        release.send(()).unwrap();
        holder.join().unwrap();
        assert_eq!(
            super::read_clipboard(false, || Read::Text("x".into())),
            Read::Text("x".into())
        );
    }

    /// #629: two reads of the clipboard at the same moment (the clipboard monitor's thread and
    /// Add URL on the window's) corrupted the heap. Every read waits for the one under way.
    #[test]
    fn clipboard_reads_are_one_at_a_time() {
        let _one = clipboard_test();
        use std::sync::atomic::{AtomicUsize, Ordering};
        let inside = std::sync::Arc::new(AtomicUsize::new(0));
        let most = std::sync::Arc::new(AtomicUsize::new(0));
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let (inside, most) = (inside.clone(), most.clone());
                std::thread::spawn(move || {
                    for _ in 0..25 {
                        super::read_clipboard(false, || {
                            let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
                            most.fetch_max(now, Ordering::SeqCst);
                            std::thread::sleep(std::time::Duration::from_millis(1));
                            inside.fetch_sub(1, Ordering::SeqCst);
                            Read::NoText
                        });
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(most.load(Ordering::SeqCst), 1, "reads at the same moment");
    }

    /// #629, #1103 on Windows' real clipboard, a private one (win32.rs `private_clipboard`: the
    /// person's is neither read nor written): MDM's reads (the clipboard monitor's, Add URL's) and
    /// writes, and egui's paste and copy in a text box, all at once from their threads for two
    /// seconds, and on until the reads have found a text and Copy… has written one a hundred
    /// times each (a busy machine does less in two seconds). Every read finds a whole text that
    /// was copied, and the heap stays whole: without the one lock they share, the process ended
    /// with STATUS_HEAP_CORRUPTION. Windows only:
    /// Linux and macOS have no window stations, and arboard keeps their clipboard on its own
    /// thread there.
    #[cfg(windows)]
    #[test]
    fn clipboard_uses_from_many_threads_at_once_leave_the_heap_whole() {
        use crate::win32::private_clipboard::{
            egui_clipboard, in_private_clipboard, process_heap_is_whole,
        };
        use std::sync::atomic::{AtomicU32, Ordering};
        in_private_clipboard(
            "tests::clipboard_uses_from_many_threads_at_once_leave_the_heap_whole",
            |clip| {
                let long = "https://long.example/".to_owned() + &"a/".repeat(5000);
                let texts = [
                    "https://first.example/a.zip".to_owned(),
                    "https://例子.example/下载.zip".to_owned(),
                    long,
                    "x".to_owned(),
                ];
                assert!(super::set_clipboard(&texts[0]));
                // At least this long, all at once, and until each kind has done enough.
                const MIN: std::time::Duration = std::time::Duration::from_secs(2);
                const ENOUGH: u32 = 100;
                // A deadlock breaker, never the time the check is about: a kind still short of
                // ENOUGH that hasn't moved for this long is stuck. It times the lack of
                // progress, not the whole run: on a busy computer every use is slow (the run
                // took over a minute beside 512 busy threads), never none.
                const STUCK: std::time::Duration = std::time::Duration::from_secs(120);
                let (reads, found, writes) =
                    (AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0));
                let all = std::sync::Barrier::new(6);
                let start = std::sync::OnceLock::new();
                // Each kind's count when it last moved, and when.
                let moved = std::sync::Mutex::new(None::<[(u32, std::time::Instant); 2]>);
                let done = || {
                    let start: &std::time::Instant = start.get_or_init(std::time::Instant::now);
                    let now = [
                        found.load(Ordering::Relaxed),
                        writes.load(Ordering::Relaxed),
                    ];
                    let mut moved = moved
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    let moved = moved.get_or_insert_with(|| now.map(|n| (n, *start)));
                    for (kind, (count, at)) in moved.iter_mut().enumerate() {
                        if now[kind] != *count {
                            (*count, *at) = (now[kind], std::time::Instant::now());
                        }
                        assert!(
                            *count > ENOUGH || at.elapsed() < STUCK,
                            "{} reads found a text, {} writes; none more for {:?}",
                            now[0],
                            now[1],
                            at.elapsed()
                        );
                    }
                    start.elapsed() >= MIN && now.iter().all(|&n| n > ENOUGH)
                };
                std::thread::scope(|s| {
                    for who in 0..6 {
                        let (texts, reads, found, writes) = (&texts, &reads, &found, &writes);
                        let (all, done) = (&all, &done);
                        s.spawn(move || {
                            clip.join();
                            let mut egui = egui_clipboard();
                            let mut i = who;
                            // Every thread on the clipboard before any starts.
                            all.wait();
                            while !done() {
                                i += 1;
                                let text = &texts[i % texts.len()];
                                let got = match who {
                                    // The clipboard monitor's and Add URL's reads.
                                    0 | 1 => {
                                        super::read_clipboard(false, super::system_clipboard_text)
                                            .text()
                                    }
                                    // A text box's paste.
                                    2 | 3 => egui.get(),
                                    // Copy… in a menu.
                                    4 => {
                                        // A write gives up only once it has waited its time
                                        // for the others (#418): never for anything else.
                                        let t = std::time::Instant::now();
                                        if super::set_clipboard(text) {
                                            writes.fetch_add(1, Ordering::Relaxed);
                                        } else {
                                            assert!(
                                                t.elapsed() >= super::CLIPBOARD_WAIT,
                                                "a write failed after {:?}",
                                                t.elapsed()
                                            );
                                        }
                                        continue;
                                    }
                                    // A text box's copy.
                                    _ => {
                                        egui.set_text(text.clone());
                                        continue;
                                    }
                                };
                                reads.fetch_add(1, Ordering::Relaxed);
                                if let Some(got) = got {
                                    assert!(texts.contains(&got), "read {} chars", got.len());
                                    found.fetch_add(1, Ordering::Relaxed);
                                }
                            }
                        });
                    }
                });
                assert!(process_heap_is_whole(), "the heap is corrupted");
                let (reads, found) = (reads.into_inner(), found.into_inner());
                let writes = writes.into_inner();
                println!("{reads} reads, {found} found a text, {writes} writes");
                assert!(found > ENOUGH, "{found} of {reads} reads found a text");
            },
        );
    }

    /// Every window carries the application's id (#940): the main window, the dialogs, the
    /// menus, the crash report. A builder made another way would leave its window apart from the
    /// launcher in the dock.
    /// macOS: every window with AppKit's title bar is opaque (#3390). The main window is made
    /// transparent (a theme's drawn title bar, unix::frame_apply), and eframe's OpenGL gives a
    /// window whose builder says nothing about it the main window's transparency: on macOS 26
    /// and later the dialogs' title bars then showed what was behind them, and took no clicks.
    /// Every window starts from window_builder (the test below), opaque there on macOS; the
    /// borderless ones (menus, the drop target, the tray panel, mini mode) keep the main
    /// window's transparency for their rounded corners. Elsewhere nothing is said, as before.
    #[test]
    fn macos_titled_windows_are_opaque() {
        let mac = cfg!(target_os = "macos");
        assert_eq!(
            super::window_builder().transparent,
            mac.then_some(false),
            "a dialog's builder, transparent"
        );
        assert_eq!(
            crate::chrome::popup_viewport("menu").transparent,
            mac.then_some(true),
            "a menu's builder, transparent"
        );
    }

    #[test]
    fn every_window_has_the_app_id() {
        assert_eq!(
            super::window_builder().app_id.as_deref(),
            Some(super::APP_ID)
        );
        // Split, so this test's own line isn't one.
        let made = ["ViewportBuilder", "::default()"].concat();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let Ok(src) = std::fs::read_to_string(&path) else {
                continue;
            };
            let own = path.file_name().is_some_and(|n| n == "lib.rs");
            for (n, line) in src.lines().enumerate() {
                let code = line.split("//").next().unwrap_or_default();
                if code.contains(&made) && !(own && code.contains(".with_app_id(APP_ID)")) {
                    found.push(format!("{}:{}", path.display(), n + 1));
                }
            }
        }
        assert!(found.is_empty(), "windows without the app id: {found:?}");
    }

    /// The desktop entry the AppImage and the packages install names the class the windows
    /// carry (#940): a taskbar or a dock matches them by it.
    #[test]
    fn desktop_entry_names_the_window_class() {
        let script = include_str!("../../../tools/installer/build-linux.sh").replace(
            "
", "
",
        );
        let entry = script
            .split("[Desktop Entry]")
            .nth(1)
            .and_then(|e| e.split("\nEOF\n").next())
            .expect("the desktop entry in build-linux.sh");
        let class = entry
            .lines()
            .find_map(|l| l.strip_prefix("StartupWMClass="));
        assert_eq!(class, Some(super::APP_ID));
    }
}
