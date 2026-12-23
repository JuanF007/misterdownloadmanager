//! The notification-area icon (IDM: "IDM menu pops up when you right click on IDM icon"
//! [IDM-doc]). Left click shows the downloads panel (traypanel.rs, #1365), or, with Options →
//! General's "Show downloads when the notification area icon is clicked" unticked, shows the
//! window again or hides it there while it shows; a double click (Windows) opens the window;
//! right click shows the menu. The menu's
//! contents are ours ([unknown] IDM's exact items, lab). Windows, macOS (menu bar) and Linux
//! (StatusNotifierItem over D-Bus: KDE, GNOME with its AppIndicator extension).

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

mod beside;
#[cfg(target_os = "macos")]
mod macos;
mod picture;
mod watch;

#[cfg(windows)]
pub(crate) use picture::small_icon_px;

#[cfg(windows)]
pub use beside::Turn;
pub use watch::Icon;

use tray_icon::menu::{
    CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// What the tray asks the app to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayCmd {
    Show,
    /// Left click on the icon, where it was (screen pixels; None where the tray doesn't say,
    /// [`click_at`]): the downloads panel there (#1365), or with Options' "Show downloads when the
    /// notification area icon is clicked" unticked the window back when hidden or behind other
    /// windows, hidden there when frontmost.
    Click(Option<(i32, i32)>),
    /// Left double click on the icon (Windows only: the other trays send none): the window.
    DoubleClick,
    AddUrl,
    Batch,
    /// Add batch download from clipboard (#709).
    BatchClipboard,
    LimiterOn,
    LimiterOff,
    Scheduler,
    StartQueue,
    StopQueue,
    Options,
    Exit,
    /// Mini mode (#2689): opened, or brought to the front when open.
    MiniMode,
    /// "Downloads in progress" → a download: its progress window, shown again (#63).
    ShowDownload(u64),
}

/// Whether a tray shows MDM's icon at all, so hiding a window there can be undone. Windows and
/// macOS (the menu bar) always have one; on Linux only when a StatusNotifierItem host runs (#59),
/// asked each time: it may come and go. (Linux's icon itself is made beside the window: `Setup`.)
pub fn available() -> bool {
    #[cfg(target_os = "linux")]
    return crate::unix::tray_host();
    #[cfg(not(target_os = "linux"))]
    true
}

/// What closing the main window does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnClose {
    /// Hidden in the notification area (the menu bar on macOS); downloads go on.
    Hide,
    /// Left in the taskbar (the Dock on macOS), minimized: the tray has no icon to come back
    /// from; downloads go on.
    Minimize,
    Quit,
}

/// What closing the main window does: `quitting` whether MDM was asked to quit (File → Exit, the
/// tray's Exit, `/exit`, Update now, a queue's or a download's "Exit when done": `App::quit`),
/// which quits whatever the rest says; `keep_running` is Options' "Keep running when closing the
/// window", `tray` whether a tray object exists, `icon` what the shell last said of its icon
/// ([`Tray::icon`]; Linux: there when a tray host runs), `taskbar` whether a window can wait in the
/// taskbar or the Dock instead (not Linux: #59, a window there that merely minimized could never
/// be closed), `dock` whether a click on the app's icon in the Dock brings a hidden window back
/// (macOS, `unix::open_events::dock_reopens`).
///
/// Never a hidden window with no icon to bring it back: the taskbar (or quitting) only when the
/// shell said the icon is gone. No answer, or an old one, hides the window as an icon that is
/// there does (#750, #718, #754: a shell that couldn't confirm the icon left the window in the
/// taskbar with the icon right there); such a window still comes back from the icon once the
/// shell answers, and a second start of MDM always brings it back. On macOS the Dock is that way
/// back (#1125): MDM's icon stays there while it runs, and a click on it shows the window, so
/// closing hides the window as Mac apps do, whatever the menu bar shows (an icon behind the
/// notch, or turned off in System Settings, is no way back).
pub fn on_close(
    quitting: bool,
    keep_running: bool,
    tray: bool,
    icon: Icon,
    taskbar: bool,
    dock: bool,
) -> OnClose {
    if quitting || !keep_running {
        OnClose::Quit
    } else if dock {
        OnClose::Hide
    } else if !tray {
        OnClose::Quit
    } else if icon != Icon::Gone {
        OnClose::Hide
    } else if taskbar {
        OnClose::Minimize
    } else {
        OnClose::Quit
    }
}

/// Whether Minimize hides the main window in the notification area (Options → General →
/// "Minimize to the notification area", #63) rather than leaving it in the taskbar: `tray`
/// whether a tray object exists, `minimize_to_tray` the option, `can_hide` whether the system can
/// hide a window at all (not Wayland), `quitting` as for [`on_close`], `icon` the shell's last
/// answer about the icon ([`Tray::icon`]).
///
/// The same icon rule as closing ([`on_close`]): only the shell saying the icon is gone keeps the
/// window in the taskbar. An icon behind ^ that the shell holds but gives no place is there, every
/// time (#2609, #2928: 0.5.2 asked only for the place, so once Windows moved a new icon behind ^,
/// Minimize and × both left MDM in the taskbar; #764 asks whether the shell holds it too).
pub fn minimize_hides(
    tray: bool,
    minimize_to_tray: bool,
    can_hide: bool,
    quitting: bool,
    icon: Icon,
) -> bool {
    tray && minimize_to_tray && can_hide && !quitting && icon != Icon::Gone
}

/// A left click this soon after a double click is the double click's last release: the
/// system's double-click time (Windows; the other trays send no double click).
fn double_click() -> std::time::Duration {
    #[cfg(windows)]
    return crate::win32::double_click_time();
    #[cfg(not(windows))]
    std::time::Duration::from_millis(500)
}

/// A click's place as the tray gave it (screen pixels), or None where it gave none: a
/// StatusNotifierItem host may send 0, 0 for "unknown" (GNOME's AppIndicator extension can),
/// which is no place on any screen's taskbar.
fn click_at(x: f64, y: f64) -> Option<(i32, i32)> {
    let (x, y) = (x.round() as i32, y.round() as i32);
    (x != 0 || y != 0).then_some((x, y))
}

/// The longest download name in the tray menu, in characters (the rest ends in "…").
const MENU_NAME_MAX: usize = 48;

/// The tray icon as the window holds it: the icon and its menu (macOS: made on the window's
/// thread; Windows and Linux: on a thread of its own, `beside`), and the commands they send.
pub struct Tray {
    native: Held,
    /// What the thread that asks the shell about the icon last heard (#747: never the window's).
    #[cfg(windows)]
    watch: watch::Watch,
    /// The last answer the window took from it, for a frame where the watcher is busy writing
    /// the next.
    #[cfg(windows)]
    seen: std::cell::Cell<Option<watch::Seen>>,
    rx: Receiver<TrayCmd>,
    /// The tip shown and when, so the shell is told at most once a second.
    tip: std::cell::RefCell<(String, Option<std::time::Instant>)>,
    /// What Start and Stop main download queue were last set to (told only when it changes).
    queue_running: std::cell::Cell<Option<bool>>,
    /// The downloads "Downloads in progress" was last given (rebuilt only when they change).
    shown_downloads: std::cell::RefCell<Vec<(u64, String)>>,
}

/// The icon and its menu, as the system's tray library makes them.
struct Native {
    #[cfg(target_os = "macos")]
    mac_menu: macos::StatusMenu,
    limiter_on: CheckMenuItem,
    limiter_off: CheckMenuItem,
    /// Start and Stop main download queue: one of them enabled, as the queue runs.
    start_queue: MenuItem,
    stop_queue: MenuItem,
    /// The icon itself, kept for as long as the tray (Windows asks and tells the shell about it
    /// from the watcher's thread, through its hidden window).
    #[cfg_attr(windows, allow(dead_code))]
    tray: TrayIcon,
    /// "Downloads in progress": one entry per running download, rebuilt when they change.
    #[cfg(not(target_os = "macos"))]
    downloads: Submenu,
    download_ids: Arc<Mutex<Vec<(MenuId, u64)>>>,
    /// Every entry with its English text, to translate again when the language changes.
    labels: Vec<(Entry, &'static str)>,
    /// What [`Tray::icon`] last saw and when: the minimize path asks every frame, and the menu
    /// bar shouldn't be asked that often (a second of staleness is enough).
    #[cfg(target_os = "macos")]
    visible_checked: std::cell::Cell<Option<(Icon, std::time::Instant)>>,
    /// The menu bar's last answer, logged when it changes.
    #[cfg(target_os = "macos")]
    answer: std::cell::Cell<Option<bool>>,
}

/// A menu entry whose text is translated.
enum Entry {
    Item(MenuItem),
    Check(CheckMenuItem),
    Sub(Submenu),
}

impl Tray {
    /// The icon and its menu; events wake `ctx`. None if they can't be made (logged).
    /// Linux makes it beside the window instead: [`Setup`].
    #[cfg(target_os = "macos")]
    pub fn new(ctx: &egui::Context, limiter: bool) -> Option<Tray> {
        let (tx, rx) = channel();
        Some(Tray::with(Native::new(ctx, limiter, tx)?, rx))
    }

    /// The icon and its menu, made and kept on a thread of their own (#3183: adding the icon
    /// waits for Explorer, for seconds while the desktop loads). Never waits for it: until the
    /// shell has answered, what it says of the icon is [`Icon::Unknown`]; [`Tray::failed`] tells
    /// an icon that can't be made.
    #[cfg(windows)]
    pub fn new(ctx: &egui::Context, limiter: bool) -> Option<Tray> {
        let (tx, rx) = channel();
        let watch = watch::Watch::new();
        let asker = watch.asker();
        let (made, wake) = (ctx.clone(), ctx.clone());
        let native = beside::Beside::start_turning(
            "tray icon",
            move || {
                let start = std::time::Instant::now();
                let native = Native::new(&made, limiter, tx, asker);
                if native.is_some() {
                    tracing::info!("tray icon shown ({} ms)", start.elapsed().as_millis());
                }
                native
            },
            move || wake.request_repaint(),
            crate::win32::MessageTurn::default(),
        );
        Some(Tray::with(native, rx, watch))
    }

    /// Whether the icon was handed to the shell, which took it or refused it.
    #[cfg(windows)]
    pub fn made(&self) -> bool {
        self.native.made() == beside::Made::Up
    }

    /// Whether there is no icon to hand to the shell (no window or picture for it: logged).
    #[cfg(windows)]
    pub fn failed(&self) -> bool {
        self.native.made() == beside::Made::Failed
    }

    fn with(native: Held, rx: Receiver<TrayCmd>, #[cfg(windows)] watch: watch::Watch) -> Tray {
        Tray {
            native,
            #[cfg(windows)]
            watch,
            #[cfg(windows)]
            seen: Default::default(),
            rx,
            tip: Default::default(),
            queue_running: std::cell::Cell::new(None),
            shown_downloads: Default::default(),
        }
    }

    /// Run `job` on the icon: here on macOS, elsewhere on its own thread (never waiting for it).
    fn at(&self, job: impl FnOnce(&Native) + Send + 'static) {
        #[cfg(target_os = "macos")]
        job(&self.native);
        #[cfg(not(target_os = "macos"))]
        self.native.run(job);
    }

    /// What the shell says of the icon: [`Native::icon`].
    #[cfg(target_os = "macos")]
    pub fn icon(&self) -> Icon {
        self.native.icon()
    }

    /// [`Native::icon_now`].
    #[cfg(target_os = "macos")]
    pub fn icon_now(&self) -> Icon {
        self.native.icon_now()
    }

    /// What the shell says of the icon, as the window may act on it: closing, Minimize to the
    /// notification area and the start with the session ask it every frame. The last answer of the
    /// watcher's thread, never waiting for the shell. (macOS: [`Native::icon`]. Linux has no such
    /// question: its [`available`] stands for it.)
    #[cfg(windows)]
    pub fn icon(&self) -> Icon {
        test_visible().unwrap_or_else(|| watch::icon(self.seen(), std::time::Instant::now()))
    }

    /// [`Tray::icon`], for closing: the same last answer, whose age it weighs.
    #[cfg(windows)]
    pub fn icon_now(&self) -> Icon {
        self.icon()
    }

    /// Whether the shell, running and answering, has said for some seconds that it has no icon of
    /// MDM's (`watch::refused`): a window hidden in the notification area comes back to the
    /// taskbar, and the window says why. Never on no answer. Windows only: macOS leaves a window
    /// hidden in the menu bar as it was.
    #[cfg(windows)]
    pub fn refused(&self) -> bool {
        test_visible().is_none() && watch::refused(self.seen(), std::time::Instant::now())
    }

    /// The watcher's last answer, or the one the window took before while it is busy writing.
    #[cfg(windows)]
    fn seen(&self) -> Option<watch::Seen> {
        if let Some(seen) = self.watch.latest() {
            self.seen.set(Some(seen));
        }
        self.seen.get()
    }

    #[cfg(target_os = "macos")]
    pub fn set_panel(&self, panel: bool) {
        self.native.tray.set_show_menu_on_left_click(!panel);
    }

    /// The commands since the last call.
    pub fn poll(&self) -> Vec<TrayCmd> {
        self.rx.try_iter().collect()
    }

    /// Translate the menu again (the interface language changed).
    pub fn relabel(&self) {
        self.at(Native::relabel);
    }

    /// Keep Start / Stop main download queue in step with the queue (the menu is only told
    /// when it changes).
    pub fn set_queue(&self, running: bool) {
        if self.queue_running.replace(Some(running)) != Some(running) {
            self.at(move |n| n.set_queue(running));
        }
    }

    /// The icon's tip: the app's name, and while downloads run how many and how fast.
    pub fn set_tooltip(&self, tip: &str) {
        // The shell draws it: without isolates (#919).
        let tip = crate::i18n::os_text(tip);
        let tip = tip.as_str();
        let mut last = self.tip.borrow_mut();
        let due = last
            .1
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(1));
        if last.0 != tip && due {
            // Windows: the watcher's thread sets it, as setting it waits for Explorer (#747).
            #[cfg(windows)]
            if !self.watch.tip(tip) {
                return;
            }
            #[cfg(not(windows))]
            {
                let tip = tip.to_owned();
                self.at(move |n| n.tip(&tip));
            }
            *last = (tip.to_owned(), Some(std::time::Instant::now()));
        }
    }

    /// "Downloads in progress": the running downloads (id, name), the menu rebuilt only when they
    /// change; greyed when none runs.
    pub fn set_downloads(&self, running: &[(u64, String)]) {
        if *self.shown_downloads.borrow() == running {
            return;
        }
        let running = running.to_vec();
        *self.shown_downloads.borrow_mut() = running.clone();
        self.at(move |n| n.set_downloads(&running));
    }

    /// Keep the Speed Limiter checks in step with the app.
    pub fn set_limiter(&self, on: bool) {
        self.at(move |n| n.set_limiter(on));
    }
}

/// How long MDM's end waits for the shell to take the icon out: one left behind by a program that
/// is gone stays until the pointer passes over it, and a busy Explorer mustn't keep MDM running.
#[cfg(windows)]
const TAKEN_OUT: std::time::Duration = std::time::Duration::from_secs(2);

#[cfg(windows)]
impl Drop for Tray {
    fn drop(&mut self) {
        if !self.native.end(TAKEN_OUT) {
            tracing::warn!("tray icon: the shell is busy: left for it to take out");
        }
    }
}

/// The icon as [`Tray`] holds it: itself (macOS), or the thread that keeps it (Windows, Linux).
#[cfg(target_os = "macos")]
type Held = Native;
#[cfg(not(target_os = "macos"))]
type Held = beside::Beside<Native>;

/// Linux's tray icon on its way (#828): made on a thread of its own, as its library waits for the
/// session bus, for ever where none answers. Until it is made the window behaves as with no tray
/// host; [`Setup::poll`] hands it over once it is, however late.
#[cfg(target_os = "linux")]
pub struct Setup {
    native: Option<beside::Beside<Native>>,
    rx: Option<Receiver<TrayCmd>>,
    started: std::time::Instant,
    /// The interface language the menu was made in, to translate it again if it changed since.
    lang: &'static str,
    /// The phase last seen, to log each change once.
    told: beside::Phase,
}

/// What [`Setup::poll`] found.
#[cfg(target_os = "linux")]
pub enum Came {
    /// Not yet: the window behaves as with no tray host.
    Waiting,
    /// The icon, made.
    Up(Tray),
    /// No icon this run (logged).
    Failed,
}

#[cfg(target_os = "linux")]
impl Setup {
    /// Start making the icon and its menu beside the window; its events, and its coming, wake
    /// `ctx`.
    pub fn start(ctx: &egui::Context, limiter: bool) -> Setup {
        let (tx, rx) = channel();
        let made = ctx.clone();
        let wake = ctx.clone();
        let native = beside::Beside::start(
            "tray icon",
            move || Native::new(&made, limiter, tx),
            move || wake.request_repaint(),
        );
        // To log a long wait once it is long, even with nothing else to draw.
        ctx.request_repaint_after(beside::WAIT);
        Setup {
            native: Some(native),
            rx: Some(rx),
            started: std::time::Instant::now(),
            lang: crate::i18n::code(),
            told: beside::Phase::Waiting,
        }
    }

    /// Whether the icon is made. Never waits for it.
    pub fn poll(&mut self) -> Came {
        let Some(native) = &self.native else {
            return Came::Failed;
        };
        let waited = self.started.elapsed();
        let phase = beside::phase(native.made(), waited);
        let was = std::mem::replace(&mut self.told, phase);
        match phase {
            beside::Phase::Waiting => Came::Waiting,
            beside::Phase::GaveUp => {
                if was != phase {
                    tracing::warn!(
                        "tray icon: the session bus hasn't answered in {} s: carrying on without the icon (closing quits) until it does",
                        beside::WAIT.as_secs()
                    );
                }
                Came::Waiting
            }
            beside::Phase::Failed => {
                self.native = None;
                Came::Failed
            }
            beside::Phase::Up => {
                let (Some(native), Some(rx)) = (self.native.take(), self.rx.take()) else {
                    return Came::Failed;
                };
                if was == beside::Phase::GaveUp {
                    tracing::info!(
                        "tray icon: the session bus answered late, {} ms on",
                        waited.as_millis()
                    );
                } else {
                    tracing::info!("tray icon: made in {} ms", waited.as_millis());
                }
                let tray = Tray::with(native, rx);
                if crate::i18n::code() != self.lang {
                    tray.relabel();
                }
                Came::Up(tray)
            }
        }
    }
}

impl Native {
    /// What the menu bar says of the icon, as the window may act on it: its item's frame (AppKit's,
    /// asked on the window's thread), a second old at most.
    #[cfg(target_os = "macos")]
    pub fn icon(&self) -> Icon {
        if let Some(v) = test_visible() {
            return v;
        }
        if let Some((icon, checked)) = self.visible_checked.get()
            && checked.elapsed() < std::time::Duration::from_secs(1)
        {
            return icon;
        }
        self.icon_now()
    }

    /// [`Native::icon`], for closing: without the one-second cache (an icon gone since must not
    /// hide the window).
    #[cfg(target_os = "macos")]
    pub fn icon_now(&self) -> Icon {
        if let Some(v) = test_visible() {
            return v;
        }
        // MDM_TEST_TRAY_RECT=0: the menu bar gives the item no place.
        let placed = self.tray.rect().is_some()
            && std::env::var_os("MDM_TEST_TRAY_RECT").is_none_or(|v| v != "0");
        if self.answer.replace(Some(placed)) != Some(placed) {
            tracing::info!("tray icon: placed {placed}");
        }
        let icon = if placed { Icon::There } else { Icon::Gone };
        self.visible_checked
            .set(Some((icon, std::time::Instant::now())));
        icon
    }

    /// The icon and its menu; events go to `tx` and wake `ctx`. None if they can't be made
    /// (logged). Windows: an icon the shell refuses is made all the same, and `asker`'s thread
    /// adds it again (#3409).
    fn new(
        ctx: &egui::Context,
        limiter: bool,
        tx: Sender<TrayCmd>,
        #[cfg(windows)] asker: watch::Asker,
    ) -> Option<Native> {
        let menu = Menu::new();
        let mut items = Vec::new();
        let mut labels = Vec::new();
        // Labels are translated here and again by `relabel` when the language changes.
        let mut add = |m: &Menu, label: &'static str, cmd: TrayCmd| {
            let item = MenuItem::new(crate::i18n::t(label), true, None);
            items.push((item.id().clone(), cmd));
            m.append(&item).ok();
            labels.push((Entry::Item(item.clone()), label));
            item
        };
        add(
            &menu,
            crate::i18n::mark("Open Mister Download Manager"),
            TrayCmd::Show,
        );
        // Mini mode (#2689): the small window of the running downloads (minimode.rs).
        add(&menu, crate::i18n::mark("Mini mode"), TrayCmd::MiniMode);
        menu.append(&PredefinedMenuItem::separator()).ok();
        let mark = crate::i18n::mark;
        add(&menu, mark("Add new download"), TrayCmd::AddUrl);
        add(&menu, mark("Add batch download"), TrayCmd::Batch);
        // i18n: tray menu: the links copied to the clipboard, to tick in Link grabber (as Tasks → Add batch download from clipboard)
        add(
            &menu,
            mark("Add batch download from clipboard"),
            TrayCmd::BatchClipboard,
        );
        // i18n: tray menu: a submenu of the downloads now running; choosing one shows its progress window
        let downloads_label = mark("Downloads in progress");
        let downloads = Submenu::new(crate::i18n::t(downloads_label), false);
        #[cfg(not(target_os = "macos"))]
        menu.append(&downloads).ok();
        menu.append(&PredefinedMenuItem::separator()).ok();
        let limiter_label = mark("Speed Limiter");
        let limiter_menu = Submenu::new(crate::i18n::t(limiter_label), true);
        // i18n: verb: turn the Speed Limiter on
        let on_label = mark("Turn on");
        // i18n: verb: turn the Speed Limiter off
        let off_label = mark("Turn off");
        let limiter_on = CheckMenuItem::new(crate::i18n::t(on_label), true, limiter, None);
        let limiter_off = CheckMenuItem::new(crate::i18n::t(off_label), true, !limiter, None);
        limiter_menu.append(&limiter_on).ok();
        limiter_menu.append(&limiter_off).ok();
        menu.append(&limiter_menu).ok();
        // i18n: noun: opens the Scheduler (the tool that starts queues on time)
        add(&menu, mark("Scheduler"), TrayCmd::Scheduler);
        let start_queue = add(
            &menu,
            mark("Start main download queue"),
            TrayCmd::StartQueue,
        );
        let stop_queue = add(&menu, mark("Stop main download queue"), TrayCmd::StopQueue);
        // i18n: plural noun: opens the Options window (settings)
        add(&menu, mark("Options"), TrayCmd::Options);
        menu.append(&PredefinedMenuItem::separator()).ok();
        // i18n: verb: quit the app
        add(&menu, mark("Exit"), TrayCmd::Exit);
        drop(add);
        items.push((limiter_on.id().clone(), TrayCmd::LimiterOn));
        items.push((limiter_off.id().clone(), TrayCmd::LimiterOff));

        // Windows: the size the taskbar draws the icon at, and the taskbar, drawn again for another
        // by the watcher (`WindowsShell::fit`).
        #[cfg(windows)]
        let fitted = crate::win32::tray_icon_px();
        #[cfg(windows)]
        let px = fitted.1;
        #[cfg(not(windows))]
        let px = picture::fitting();
        let icon = match picture(px) {
            Ok(icon) => icon,
            Err(e) => {
                tracing::warn!("tray icon: no picture: {e}");
                return None;
            }
        };
        #[cfg(target_os = "macos")]
        let mac_menu = macos::StatusMenu::new(menu.clone());
        let builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip(crate::MAIN_TITLE)
            .with_icon(icon);
        // Linux and the BSDs (StatusNotifierItem): the item's title is its name in the shell's
        // lists, KDE's notification area among them, which showed MDM's icon with no name (#1305).
        // Not on macOS, where a title is text beside the icon in the menu bar; Windows has none.
        #[cfg(not(any(windows, target_os = "macos")))]
        let builder = builder.with_title(crate::MAIN_TITLE);
        // Linux and the BSDs: the item's id is what KDE keeps "Show only in popup" under; the
        // default one has the process id in it, so the choice was lost at each start (#3150).
        #[cfg(not(any(windows, target_os = "macos")))]
        let builder = builder.with_id("misterdownloadmanager");
        // Linux: MDM's one-colour icon by its name where the desktop's tray draws it in the
        // panel's colour, as the other icons there (#2665); the colour picture elsewhere.
        #[cfg(target_os = "linux")]
        let builder = match crate::unix::tray_icon_name() {
            Some(name) => builder.with_native_icon(tray_icon::NativeIcon::from_name(name)),
            None => builder,
        };
        let tray = match builder.build() {
            Ok(tray) => tray,
            Err(e) => {
                tracing::warn!("tray icon: not made: {e}");
                return None;
            }
        };

        // Only the hidden window's handle crosses to the watcher's thread: TrayIcon stays here.
        #[cfg(windows)]
        {
            let wake = ctx.clone();
            asker.start(
                WindowsShell {
                    hwnd: tray.window_handle() as isize,
                    id: None,
                    // MDM_TEST_TRAY_RECT=0: the shell gives the icon no place, as the reporters'
                    // did for one behind ^ (the close test, with a real icon the shell holds).
                    rect_withheld: std::env::var_os("MDM_TEST_TRAY_RECT").is_some_and(|v| v == "0"),
                    fit: picture::Fit::new(fitted),
                    first: px,
                    shown: None,
                },
                move || wake.request_repaint(),
            );
        }

        let wake = |tx: &Sender<TrayCmd>, ctx: &egui::Context| (tx.clone(), ctx.clone());
        let (icon_tx, icon_ctx) = wake(&tx, ctx);
        // Windows sends a double click as down, up, double click, up: the last up is part of the
        // double click, not a click of its own (it would open the panel again over the window).
        let doubled: Mutex<Option<std::time::Instant>> = Mutex::new(None);
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            let cmd = match e {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    position,
                    ..
                } => {
                    let last = doubled.lock().ok().and_then(|mut d| d.take());
                    if last.is_some_and(|t| t.elapsed() < double_click()) {
                        return;
                    }
                    TrayCmd::Click(click_at(position.x, position.y))
                }
                TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } => {
                    if let Ok(mut d) = doubled.lock() {
                        *d = Some(std::time::Instant::now());
                    }
                    TrayCmd::DoubleClick
                }
                _ => return,
            };
            // The window is asked for: a stall from now on is felt (crash.rs, #1126). Seen
            // during one where the icon's events come on a thread of their own (Windows, Linux).
            crate::crash::asked();
            let _ = icon_tx.send(cmd);
            icon_ctx.request_repaint();
        }));
        let (menu_tx, menu_ctx) = wake(&tx, ctx);
        let download_ids: Arc<Mutex<Vec<(MenuId, u64)>>> = Arc::default();
        let ids = download_ids.clone();
        // muda 0.22 (tray-icon 0.27) takes the handler shared (an Arc) and gives the one it
        // replaces back: none to chain to, this is the app's only menu handler.
        MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
            let cmd = items
                .iter()
                .find(|(id, _): &&(MenuId, TrayCmd)| *id == e.id)
                .map(|(_, c)| *c)
                .or_else(|| {
                    ids.lock()
                        .ok()?
                        .iter()
                        .find(|(id, _)| *id == e.id)
                        .map(|(_, d)| TrayCmd::ShowDownload(*d))
                });
            if let Some(cmd) = cmd {
                crate::crash::asked();
                let _ = menu_tx.send(cmd);
                menu_ctx.request_repaint();
            }
        })));
        labels.push((Entry::Sub(limiter_menu), limiter_label));
        labels.push((Entry::Sub(downloads.clone()), downloads_label));
        labels.push((Entry::Check(limiter_on.clone()), on_label));
        labels.push((Entry::Check(limiter_off.clone()), off_label));
        Some(Native {
            tray,
            limiter_on,
            limiter_off,
            start_queue,
            stop_queue,
            #[cfg(target_os = "macos")]
            mac_menu,
            #[cfg(not(target_os = "macos"))]
            downloads,
            download_ids,
            labels,
            #[cfg(target_os = "macos")]
            visible_checked: Default::default(),
            #[cfg(target_os = "macos")]
            answer: Default::default(),
        })
    }

    /// Translate the menu again (the interface language changed).
    fn relabel(&self) {
        for (entry, source) in &self.labels {
            let text = crate::i18n::t(source);
            match entry {
                Entry::Item(i) => i.set_text(text),
                Entry::Check(i) => i.set_text(text),
                Entry::Sub(i) => i.set_text(text),
            }
        }
    }

    /// Start / Stop main download queue, as the queue runs.
    fn set_queue(&self, running: bool) {
        self.start_queue.set_enabled(!running);
        self.stop_queue.set_enabled(running);
    }

    /// Set the icon's tip (Windows: the watcher's thread does, `WindowsShell`).
    #[cfg(not(windows))]
    fn tip(&self, tip: &str) {
        // Linux and the BSDs: the shell shows the item's title (the app's name) above the
        // tip's text, so the tip's own first line, the name again, is left out (#1305).
        #[cfg(not(target_os = "macos"))]
        let tip = without_name(tip);
        let _ = self.tray.set_tooltip(Some(tip));
    }

    /// "Downloads in progress": the running downloads (id, name); greyed when none runs.
    #[cfg(not(target_os = "macos"))]
    fn set_downloads(&self, running: &[(u64, String)]) {
        for _ in 0..self.downloads.items().len() {
            let _ = self.downloads.remove_at(0);
        }
        let mut ids = Vec::with_capacity(running.len());
        for (id, name) in running {
            let item = MenuItem::new(short(name), true, None);
            ids.push((item.id().clone(), *id));
            self.downloads.append(&item).ok();
        }
        if let Ok(mut d) = self.download_ids.lock() {
            *d = ids;
        }
        self.downloads.set_enabled(!running.is_empty());
    }

    #[cfg(target_os = "macos")]
    fn set_downloads(&self, running: &[(u64, String)]) {
        if let Ok(mut ids) = self.download_ids.lock() {
            self.mac_menu.update_downloads(running, &mut ids);
        }
    }

    /// The Speed Limiter checks.
    fn set_limiter(&self, on: bool) {
        self.limiter_on.set_checked(on);
        self.limiter_off.set_checked(!on);
    }
}

/// What the tests say of the icon, as off-screen tests can't make the shell answer reliably
/// (MDM_TEST_TRAY_VISIBLE: 1 there, anything else gone; the startup and close tests use it with
/// MDM_TEST_TRAY).
#[cfg(any(target_os = "windows", target_os = "macos"))]
fn test_visible() -> Option<Icon> {
    std::env::var_os("MDM_TEST_TRAY_VISIBLE")
        .map(|v| if v == "1" { Icon::There } else { Icon::Gone })
}

/// Windows' shell, as the watcher's thread asks it: the tray's hidden window (one icon) and the
/// icon's id once found.
#[cfg(windows)]
struct WindowsShell {
    hwnd: isize,
    id: Option<u32>,
    rect_withheld: bool,
    /// The size and taskbar the icon is drawn for (#1161).
    fit: picture::Fit<(isize, u32)>,
    /// The size of tray-icon's own picture, which an icon added again has.
    first: u32,
    /// The picture the watcher last drew the icon with, kept while the shell has it (the first is
    /// tray-icon's).
    shown: Option<crate::win32::TrayPicture>,
}

#[cfg(windows)]
impl WindowsShell {
    /// Draw icon `id` again at the size the notification area draws it now, when that changed
    /// ([`picture::Fit`]): the taskbar's display scale changed, or Explorer started again (a new
    /// taskbar, given tray-icon's first picture back). Explorer is waited for here, on the
    /// watcher's thread, never on the window's (#747); a draw it didn't take is tried again with
    /// the next question.
    fn fit(&mut self, id: u32) {
        let now = crate::win32::tray_icon_px();
        if !self.fit.due(now) {
            return;
        }
        let px = now.1;
        match picture::at(px) {
            Ok(p) => {
                if let Some(shown) = crate::win32::tray_icon_picture(self.hwnd, id, &p.rgba, px) {
                    self.shown = Some(shown);
                    self.fit.drawn(now);
                    tracing::info!(
                        "tray icon: drawn at {px} px (from the {} px picture)",
                        crate::logo::source(px)
                    );
                }
            }
            Err(e) => {
                // Never asked again for this size: the picture won't come out better.
                self.fit.drawn(now);
                tracing::warn!("tray icon: no {px} px picture: {e}");
            }
        }
    }
}

#[cfg(windows)]
impl watch::Port for WindowsShell {
    fn ask(&mut self) -> watch::Shell {
        use crate::win32::TrayAnswer;
        match crate::win32::tray_icon_ask(self.hwnd, self.id, self.rect_withheld) {
            TrayAnswer::NoTaskbar => watch::Shell::NoTaskbar,
            TrayAnswer::Silent => watch::Shell::Silent,
            TrayAnswer::Answered { held, placed } => {
                if let Some(id) = held {
                    self.id = held;
                    self.fit(id);
                }
                watch::Shell::Answered {
                    placed,
                    held: held.is_some(),
                }
            }
        }
    }

    fn tip(&mut self, tip: &str) -> bool {
        self.id
            .is_some_and(|id| crate::win32::tray_icon_tip(self.hwnd, id, tip))
    }

    fn add(&mut self) {
        crate::win32::tray_icon_add(self.hwnd);
        self.fit = picture::Fit::new((crate::win32::tray_icon_px().0, self.first));
    }
}

/// A download's name as the tray menu shows it: at most MENU_NAME_MAX characters, the rest "…";
/// "&" doubled, which menus would read as a shortcut mark.
pub(super) fn short(name: &str) -> String {
    let mut s: String = name.chars().take(MENU_NAME_MAX).collect();
    if name.chars().count() > MENU_NAME_MAX {
        s.push('…');
    }
    s.replace('&', "&&")
}

/// The icon's picture at `px` px: the app icon's hand-made picture of the size the system draws
/// it at ([`picture`], #1161). Never an empty one: tray-icon takes a 0×0 picture, and macOS then
/// fails to make the menu bar item of it (it encodes the picture as a PNG, which can't be 0 wide),
/// so before #529 macOS had no menu bar icon and closing the window quit.
fn picture(px: u32) -> Result<tray_icon::Icon, String> {
    let p = picture::at(px)?;
    if p.size == 0 || p.rgba.len() != (p.size * p.size * 4) as usize {
        return Err(format!("{0}×{0} px", p.size));
    }
    tray_icon::Icon::from_rgba(p.rgba, p.size, p.size).map_err(|e| e.to_string())
}

/// A tip's text without its first line when that line is the app's name: what a
/// StatusNotifierItem shows under its title, which is the name already (#1305).
#[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
fn without_name(tip: &str) -> &str {
    match tip.strip_prefix(crate::MAIN_TITLE) {
        Some(rest) if rest.is_empty() || rest.starts_with('\n') => rest.trim_start_matches('\n'),
        _ => tip,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #1305: under a StatusNotifierItem's title (the app's name), the tip leaves the name out:
    /// what follows it, or nothing while idle; a tip that doesn't start with the name is kept.
    #[test]
    fn the_tip_under_the_title_leaves_the_name_out() {
        let name = crate::MAIN_TITLE;
        assert_eq!(without_name(name), "");
        assert_eq!(
            without_name(&format!("{name}\n2 downloads, 1.5 MB/s")),
            "2 downloads, 1.5 MB/s"
        );
        assert_eq!(
            without_name(&format!("{name}\n2 downloads\nSpeed Limiter: 512 KB/sec")),
            "2 downloads\nSpeed Limiter: 512 KB/sec"
        );
        assert_eq!(without_name("Something else"), "Something else");
        assert_eq!(
            without_name(&format!("{name}s and more")),
            format!("{name}s and more")
        );
    }

    /// The close decision (#750, #718, #754, #545): an icon the shell says is there, or no answer
    /// at all, hides the window; only the shell saying the icon is gone leaves it in the taskbar.
    #[test]
    fn closing_hides_unless_the_shell_says_the_icon_is_gone() {
        for icon in [Icon::There, Icon::Unknown] {
            assert_eq!(
                on_close(false, true, true, icon, true, false),
                OnClose::Hide,
                "{icon:?}"
            );
        }
        assert_eq!(
            on_close(false, true, true, Icon::Gone, true, false),
            OnClose::Minimize
        );
    }

    /// The rest of the close decision, on every system (#457, #59).
    #[test]
    fn closing_quits_with_the_option_off_no_tray_or_nowhere_to_wait() {
        // No icon and no taskbar to wait in (Linux with no tray host): quit.
        assert_eq!(
            on_close(false, true, true, Icon::Gone, false, false),
            OnClose::Quit
        );
        assert_eq!(
            on_close(false, true, true, Icon::There, false, false),
            OnClose::Hide
        );
        // The option off, or no tray object at all: closing quits, whatever the shell says.
        for icon in [Icon::There, Icon::Unknown, Icon::Gone] {
            assert_eq!(
                on_close(false, false, true, icon, true, false),
                OnClose::Quit
            );
            assert_eq!(
                on_close(false, true, false, icon, true, false),
                OnClose::Quit
            );
        }
    }

    /// #1125: on macOS a click on MDM's icon in the Dock brings the window back, so closing
    /// leaves MDM running there, as Mac apps do, whatever the menu bar shows of its icon and even
    /// with no menu bar icon at all. Unticked, "Keep running when closing the window" still quits.
    #[test]
    fn on_macos_closing_leaves_mdm_in_the_dock() {
        for tray in [true, false] {
            for icon in [Icon::There, Icon::Unknown, Icon::Gone] {
                assert_eq!(on_close(false, true, tray, icon, true, true), OnClose::Hide);
                assert_eq!(
                    on_close(false, false, tray, icon, true, true),
                    OnClose::Quit
                );
                // Cmd+Q, MDM → Quit, Exit when done: quits.
                assert_eq!(on_close(true, true, tray, icon, true, true), OnClose::Quit);
            }
        }
    }

    /// Asked to quit (File → Exit, the tray's Exit, `/exit`, Update now, "Exit when done"), MDM
    /// quits whatever "Keep running when closing the window" and the shell say; only a plain close
    /// of the window follows them (a finished queue set to exit used to hide MDM in the tray).
    #[test]
    fn a_quit_request_quits_whatever_the_close_setting_says() {
        for keep in [true, false] {
            for tray in [true, false] {
                for icon in [Icon::There, Icon::Unknown, Icon::Gone] {
                    for taskbar in [true, false] {
                        assert_eq!(
                            on_close(true, keep, tray, icon, taskbar, false),
                            OnClose::Quit,
                            "{keep} {tray} {icon:?} {taskbar}"
                        );
                    }
                }
            }
        }
        // The same window closed by hand, with the defaults: hidden in the tray.
        assert_eq!(
            on_close(false, true, true, Icon::There, true, false),
            OnClose::Hide
        );
    }

    /// #2609, #2928: with "Minimize to the notification area" and "Keep running when closing the
    /// window" on, Minimize and × hide the window in the tray every time, also once Windows has
    /// moved the new icon behind ^ (held by the shell, given no place); and both ask the icon the
    /// same question, so neither leaves the window in the taskbar while the other hides it.
    #[test]
    fn minimize_and_close_hide_every_time_while_the_shell_holds_the_icon() {
        let now = std::time::Instant::now();
        let answer = |placed, held| {
            watch::icon(
                Some(watch::Seen {
                    shell: watch::Shell::Answered { placed, held },
                    asked: now,
                    gone_since: None,
                }),
                now,
            )
        };
        // Shown at first, then behind ^: the order the reporters saw (it worked once, then not).
        let answers = [answer(true, true), answer(false, true), answer(false, true)];
        for (n, icon) in answers.into_iter().cycle().take(10).enumerate() {
            assert_eq!(icon, Icon::There, "answer {n}");
            assert!(
                minimize_hides(true, true, true, false, icon),
                "minimize {n}"
            );
            assert_eq!(
                on_close(false, true, true, icon, true, false),
                OnClose::Hide,
                "close {n}"
            );
        }
        for icon in [Icon::There, Icon::Unknown, Icon::Gone] {
            let hides = minimize_hides(true, true, true, false, icon);
            let close = on_close(false, true, true, icon, true, false);
            assert_eq!(hides, close == OnClose::Hide, "{icon:?}: {close:?}");
        }
    }

    /// Minimize stays a minimize with the option off, no tray, a system that can't hide a window
    /// (Wayland), or while MDM quits.
    #[test]
    fn minimize_hides_only_with_the_option_a_tray_and_a_way_back() {
        for icon in [Icon::There, Icon::Unknown] {
            assert!(minimize_hides(true, true, true, false, icon));
            assert!(!minimize_hides(false, true, true, false, icon));
            assert!(!minimize_hides(true, false, true, false, icon));
            assert!(!minimize_hides(true, true, false, false, icon));
            assert!(!minimize_hides(true, true, true, true, icon));
        }
        assert!(!minimize_hides(true, true, true, false, Icon::Gone));
    }

    /// #1365: 0, 0 is a tray that didn't say where the click was, not the screen's corner.
    #[test]
    fn a_click_at_0_0_has_no_place() {
        assert_eq!(click_at(0.0, 0.0), None);
        assert_eq!(click_at(1834.4, 1062.6), Some((1834, 1063)));
        assert_eq!(click_at(0.0, 12.0), Some((0, 12)));
    }

    #[test]
    fn menu_names_are_shortened_and_keep_their_ampersands() {
        assert_eq!(short("a & b.zip"), "a && b.zip");
        let s = short(&"x".repeat(60));
        assert_eq!(s.chars().count(), MENU_NAME_MAX + 1);
        assert!(s.ends_with('…'));
    }

    /// #529: the tray's picture is a real one on every system, macOS's menu bar included (where
    /// the window icon, `app_icon`, is empty on purpose), at every size it is drawn at (#1161).
    #[test]
    fn the_tray_picture_is_never_empty() {
        for px in [16, 20, 24, 28, 32, 40, 44, 48, 256] {
            let p = picture::at(px).unwrap();
            assert_eq!(p.rgba.len(), (px * px * 4) as usize);
            assert!(
                p.rgba.chunks(4).any(|c| c[3] > 0),
                "{px} px: a blank picture"
            );
            assert!(picture(px).is_ok(), "{px} px");
        }
        #[cfg(target_os = "macos")]
        assert_eq!(
            crate::app_icon().width,
            0,
            "the Dock keeps the bundle's icon"
        );
    }
}
