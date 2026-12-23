//! Linux and macOS counterparts of what `win32` does through Windows:
//! starting with the session, the browsers' host registration, sounds, showing a file in its
//! folder, and the torrent link handler. Each runs the system's own tool, so nothing here needs
//! a library; the exceptions are the desktop's dark mode on Linux (D-Bus through zbus, the
//! settings daemon's XSETTINGS through x11rb), the dock's progress (zbus; AppKit on macOS) and the
//! crash reports (at the end): signals and Mach exceptions through crash-handler, thread and
//! process ids through libc.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(target_os = "macos")]
pub(crate) fn region_formats() -> Option<crate::regional::Regional> {
    use crate::regional::{DateOrder, Regional};
    use objc2_core_foundation::{CFCalendar, CFDateFormatter, CFDateFormatterStyle, CFLocale};

    let locale = CFLocale::current()?;
    // SAFETY: None selects the default allocator and the retained locale is valid for the call.
    #[allow(unsafe_code)]
    let formatter = unsafe {
        CFDateFormatter::new(
            None,
            Some(&locale),
            CFDateFormatterStyle::ShortStyle,
            CFDateFormatterStyle::ShortStyle,
        )
    }?;
    let pattern = formatter.format()?.to_string();

    // Date format patterns put literal text in single quotes.
    let mut fields = pattern.split('\'').step_by(2).flat_map(str::chars);
    let year = fields
        .clone()
        .position(|field| matches!(field, 'y' | 'u'))?;
    let month = fields
        .clone()
        .position(|field| matches!(field, 'M' | 'L'))?;
    let day = fields.clone().position(|field| field == 'd')?;
    let order = if year < month && month < day {
        DateOrder::Ymd
    } else if month < day && day < year {
        DateOrder::Mdy
    } else if day < month && month < year {
        DateOrder::Dmy
    } else {
        return None;
    };
    let clock24 = fields.find_map(|field| match field {
        'H' | 'k' => Some(true),
        'h' | 'K' => Some(false),
        _ => None,
    })?;

    let first_weekday = CFCalendar::current()?.first_weekday();
    if !(1..=7).contains(&first_weekday) {
        return None;
    }
    Some(Regional {
        custom: false,
        order,
        clock24,
        week_start: u8::try_from(first_weekday - 1).ok()?,
    })
}

/// Inode and birth time: a freed inode is soon given to another file, so the inode alone can
/// name a file the person saved later. The device is left out on purpose: its number depends on
/// the order disks were plugged in and changes across a reboot or a replug, which would make
/// MDM's own files look like strangers. A filesystem that keeps no birth time gives no
/// identity, and such files are never deleted by MDM; a start asks before writing to them.
pub fn torrent_file_identity(file: &std::fs::File) -> std::io::Result<[u64; 5]> {
    use std::os::unix::fs::MetadataExt;
    let metadata = file.metadata()?;
    let born = match metadata.created() {
        Ok(born) => born,
        // Android: Rust reads no birth time there at all, and the phone's shared storage (a
        // FUSE file system) keeps none, so no torrent file had an identity and none was ever
        // deleted (#2475). From Android 11 the system shows an app only the files it made
        // itself in shared storage, so the inode tells MDM's own files apart: one MDM didn't
        // make can't be seen here, and so can't be named by an inode a file of MDM's had.
        // Android 10 and older let MDM see every file: no identity, the files are kept.
        #[cfg(target_os = "android")]
        Err(_) if android_api_level() >= 30 => {
            return Ok([ANDROID_OWN_FILES, metadata.ino(), 0, 0, 0]);
        }
        Err(e) => return Err(e),
    };
    let born = born
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(std::io::Error::other)?;
    if born.is_zero() {
        return Err(std::io::ErrorKind::Unsupported.into());
    }
    Ok([
        0,
        metadata.ino(),
        0,
        born.as_secs(),
        u64::from(born.subsec_nanos()),
    ])
}

/// The first number of an Android identity made without a birth time (an inode the system
/// shows MDM only for its own files): never a device number, which identities leave at 0.
#[cfg(target_os = "android")]
const ANDROID_OWN_FILES: u64 = u64::from_be_bytes(*b"mdm-andr");

/// The phone's Android API level (`ro.build.version.sdk`), read once; 0 when it can't be read.
#[cfg(target_os = "android")]
#[allow(unsafe_code)]
pub fn android_api_level() -> u32 {
    static LEVEL: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *LEVEL.get_or_init(|| {
        let mut value = [0u8; 92]; // PROP_VALUE_MAX
        // SAFETY: the name is NUL-ended and the buffer is PROP_VALUE_MAX bytes, as bionic's
        // __system_property_get requires; it writes a NUL-ended value of at most that length.
        let n = unsafe {
            libc::__system_property_get(
                c"ro.build.version.sdk".as_ptr(),
                value.as_mut_ptr().cast::<libc::c_char>(),
            )
        };
        let n = usize::try_from(n).unwrap_or(0).min(value.len());
        std::str::from_utf8(&value[..n])
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0)
    })
}

/// Tests only: the processor time the calling thread has used so far. A test that bounds how
/// much work something is measures this, not the clock: on a busy computer the thread waits for
/// a processor, and the clock counts that wait too.
#[cfg(test)]
#[allow(unsafe_code)]
pub fn thread_cpu_time() -> std::time::Duration {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: a timespec to fill; CLOCK_THREAD_CPUTIME_ID is the calling thread's clock (Linux,
    // Android, macOS 10.12 and later, the BSDs).
    let ok = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut now) };
    assert_eq!(ok, 0, "{}", std::io::Error::last_os_error());
    std::time::Duration::new(
        u64::try_from(now.tv_sec).unwrap_or(0),
        u32::try_from(now.tv_nsec).unwrap_or(0),
    )
}

/// The identity of the plain file or folder at `path` (the folders MDM made for a torrent are
/// recorded too). Anything else there (a pipe, a device, a link) has none and is not opened:
/// opening a FIFO with nobody writing to it waits for ever, and the torrent would stay busy
/// until MDM was restarted.
pub fn torrent_file_identity_at(path: &Path) -> std::io::Result<[u64; 5]> {
    use std::os::unix::fs::OpenOptionsExt;
    let kind = std::fs::symlink_metadata(path)?.file_type();
    if !kind.is_file() && !kind.is_dir() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    // Not through a link or a pipe that took the name since the check above.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let kind = file.metadata()?.file_type();
    if !kind.is_file() && !kind.is_dir() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    torrent_file_identity(&file)
}

/// Open (or, with `create`, make with `create_new`) the file at `path` for the torrent engine
/// without following a link at its end (`O_NOFOLLOW`), and without waiting on a pipe
/// (`O_NONBLOCK`). What was opened must be a plain file.
pub fn open_torrent_file(path: &Path, create: bool) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut options = std::fs::OpenOptions::new();
    options
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    if create {
        options.create_new(true);
    }
    let file = options.open(path)?;
    if !file.metadata()?.file_type().is_file() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    Ok(file)
}

/// Where the opened object really is, links resolved: `/proc/self/fd` on Linux, `F_GETPATH` on
/// macOS. A system that can't say gives `Unsupported`.
#[allow(unsafe_code)]
pub fn torrent_file_path(file: &std::fs::File) -> std::io::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::AsRawFd;
        std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::{fd::AsRawFd, unix::ffi::OsStringExt};
        let mut buffer = vec![0u8; libc::PATH_MAX as usize];
        // SAFETY: F_GETPATH fills the buffer, which is PATH_MAX bytes, with a NUL-ended path.
        let r = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETPATH, buffer.as_mut_ptr()) };
        if r == -1 {
            return Err(std::io::Error::last_os_error());
        }
        let end = buffer.iter().position(|b| *b == 0).unwrap_or(buffer.len());
        buffer.truncate(end);
        Ok(PathBuf::from(std::ffi::OsString::from_vec(buffer)))
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = file;
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

/// Delete `path` when it is still the object whose identity is `expected`. POSIX can't delete
/// through a handle: the identity is checked, then the file is removed by name, so a rename in
/// that gap by another program can still make this remove the wrong file. (Windows deletes
/// through the verified handle.)
pub fn remove_owned_torrent_file(path: &Path, expected: [u64; 5]) -> std::io::Result<bool> {
    // Without following a link or waiting on a pipe: the identity read of the path does both.
    if torrent_file_identity_at(path)? != expected {
        return Ok(false);
    }
    std::fs::remove_file(path)?;
    Ok(true)
}

/// The program to start again later: the AppImage file itself when running from one (its
/// programs sit in a temporary mount), else this executable.
pub fn program() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok().map(present))
}

/// A running program's path as it is on disk now: Linux says `<path> (deleted)` once an upgrade
/// replaced the file while it ran (dpkg, rpm and pacman write the new one in its place), and an
/// entry or a registration naming that would start nothing (#1484).
fn present(exe: PathBuf) -> PathBuf {
    match exe.to_str().and_then(|s| s.strip_suffix(DELETED)) {
        Some(was) if !exe.exists() => PathBuf::from(was),
        _ => exe,
    }
}

/// Run a tool quietly, without waiting for it.
fn spawn(cmd: &mut Command) {
    let _ = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// Where "start with the session" is kept: an XDG autostart entry on Linux, a LaunchAgent on
/// macOS.
fn startup_file() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    if cfg!(target_os = "macos") {
        Some(home.join("Library/LaunchAgents/io.github.anefzaoui.misterdownloadmanager.plist"))
    } else {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".config"));
        Some(config.join("autostart/misterdownloadmanager.desktop"))
    }
}

/// A headless run (#157) is asked to stop: SIGTERM (`docker stop`, systemd) or SIGINT (Ctrl+C).
pub async fn terminated() {
    use tokio::signal::unix::{SignalKind, signal};
    match (
        signal(SignalKind::terminate()),
        signal(SignalKind::interrupt()),
    ) {
        (Ok(mut term), Ok(mut int)) => {
            tokio::select! {
                _ = term.recv() => {}
                _ = int.recv() => {}
            }
        }
        _ => {
            let _ = tokio::signal::ctrl_c().await;
        }
    }
}

// ---- The session's end (Linux: logging out, shutting down; a `kill`; the display going away) ---

/// Linux: why MDM's session ends, as the system says it (Windows: `win32::SessionEnd`; macOS's
/// logout quits the app through AppKit, which `App`'s drop saves, lib.rs).
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionEnd {
    /// SIGTERM: logind ending the session's programs at logout or shutdown (systemd stops their
    /// scopes; SIGKILL follows 90 s later by default, sooner on some desktops), or a `kill`.
    Terminated,
    /// SIGHUP: the terminal MDM was started from closed.
    HungUp,
    /// SIGINT: Ctrl+C in the terminal MDM was started from.
    Interrupted,
    /// The display went away: the X server's connection is lost (GNOME's X server ends at logout
    /// before logind's SIGTERM comes).
    DisplayLost,
}

#[cfg(target_os = "linux")]
impl SessionEnd {
    const ALL: [SessionEnd; 4] = [
        SessionEnd::Terminated,
        SessionEnd::HungUp,
        SessionEnd::Interrupted,
        SessionEnd::DisplayLost,
    ];

    /// The signal that says it; None for the display going away.
    fn signal(self) -> Option<libc::c_int> {
        match self {
            SessionEnd::Terminated => Some(libc::SIGTERM),
            SessionEnd::HungUp => Some(libc::SIGHUP),
            SessionEnd::Interrupted => Some(libc::SIGINT),
            SessionEnd::DisplayLost => None,
        }
    }

    /// Kept in [`END_ASKED`]: 0 is none.
    fn code(self) -> u8 {
        Self::ALL
            .iter()
            .position(|&e| e == self)
            .map_or(0, |i| i as u8 + 1)
    }

    fn of_code(code: u8) -> Option<SessionEnd> {
        Self::ALL.get(usize::from(code).checked_sub(1)?).copied()
    }
}

/// The end asked for and not yet run ([`SessionEnd::code`]; 0: none).
#[cfg(target_os = "linux")]
static END_ASKED: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The end is asked for: true the first time (the window's thread is to run it), false when it
/// already was.
#[cfg(target_os = "linux")]
fn ask_end(why: SessionEnd) -> bool {
    use std::sync::atomic::Ordering;
    END_ASKED
        .compare_exchange(0, why.code(), Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}

/// Linux: the session's end that was asked for ([`on_session_end`]), for the window's thread to
/// run at its next frame (lib.rs).
#[cfg(target_os = "linux")]
pub fn session_ending() -> Option<SessionEnd> {
    SessionEnd::of_code(END_ASKED.load(std::sync::atomic::Ordering::Acquire))
}

/// How long the window's thread has, once the end is asked for, before MDM ends without it: a
/// frame that never comes (the window's thread held up) must not hold the session's end until
/// logind's SIGKILL. The end itself takes at most `App::end_session`'s 4 s and the log's 2 s.
#[cfg(target_os = "linux")]
const END_GRACE: std::time::Duration = std::time::Duration::from_secs(10);

/// Linux: the session's end reaches MDM as a signal: logind's SIGTERM at logout and shutdown (and
/// a `kill`), SIGHUP and SIGINT from the terminal it was started from. Each is run as Windows'
/// session end is: `wake` brings the window's next frame, which saves as an Exit saves and ends
/// MDM (lib.rs). A signal ignored when MDM started (`nohup`'s SIGHUP, a background job's SIGINT)
/// stays ignored. Ctrl+C once more ends MDM at once, and so does a window that hasn't ended
/// within [`END_GRACE`]: then each download resumes from its last save, as before. Heard on
/// `rt`, a signal handler itself only wakes it (tokio's).
#[cfg(target_os = "linux")]
pub fn on_session_end(rt: &tokio::runtime::Handle, wake: std::sync::Arc<dyn Fn() + Send + Sync>) {
    hear_signals(rt, wake, Some(END_GRACE));
}

/// [`on_session_end`]'s signals, the window given `grace` (None: as long as it takes, the tests).
#[cfg(target_os = "linux")]
fn hear_signals(
    rt: &tokio::runtime::Handle,
    wake: std::sync::Arc<dyn Fn() + Send + Sync>,
    grace: Option<std::time::Duration>,
) {
    use tokio::signal::unix::{SignalKind, signal};
    let _ = WAKE.set(wake.clone());
    for why in SessionEnd::ALL {
        let Some(sig) = why.signal() else { continue };
        if ignored(sig) {
            tracing::info!("{why:?}: its signal is ignored, as when MDM was started");
            continue;
        }
        let wake = wake.clone();
        rt.spawn(async move {
            let mut heard = match signal(SignalKind::from_raw(sig)) {
                Ok(s) => s,
                Err(e) => {
                    tracing::warn!("{why:?}: its signal isn't heard ({e})");
                    return;
                }
            };
            while heard.recv().await.is_some() {
                end_asked(why, &*wake, grace);
            }
        });
    }
}

/// A signal asks for the end ([`on_session_end`]).
#[cfg(target_os = "linux")]
fn end_asked(why: SessionEnd, wake: &dyn Fn(), grace: Option<std::time::Duration>) {
    if !ask_end(why) {
        if again_ends_now(why) {
            tracing::warn!("asked again to end ({why:?}): MDM ends now");
            end_now();
        }
        tracing::info!("asked again to end ({why:?}): the end is under way");
        return;
    }
    tracing::info!("asked to end ({why:?}): the window saves and ends");
    wait_for_the_window(wake, grace);
}

/// Whether `why`, once the end is under way, cuts it short: Ctrl+C once more does. Nothing else:
/// systemd sends a session's programs SIGHUP right after its SIGTERM at shutdown (logind's
/// session scopes, SendSIGHUP), which must not undo the end it asked for.
#[cfg(target_os = "linux")]
fn again_ends_now(why: SessionEnd) -> bool {
    why == SessionEnd::Interrupted
}

/// The end is asked of the window's thread: `wake` brings its next frame, which runs it; one
/// that hasn't come within `grace` ends MDM without it.
#[cfg(target_os = "linux")]
fn wait_for_the_window(wake: &dyn Fn(), grace: Option<std::time::Duration>) {
    wake();
    let Some(grace) = grace else { return };
    let _ = std::thread::Builder::new()
        .name("session end".into())
        .spawn(move || {
            std::thread::sleep(grace);
            tracing::warn!("the window didn't end within {grace:?}: MDM ends without it");
            end_now();
        });
}

/// What wakes the window's thread ([`on_session_end`]'s), for the display's end too.
#[cfg(target_os = "linux")]
static WAKE: std::sync::OnceLock<std::sync::Arc<dyn Fn() + Send + Sync>> =
    std::sync::OnceLock::new();

/// Linux: the process ends now, once the session's end has saved (lib.rs), without the
/// libraries' exit handlers: with the display gone they would only touch it again, which runs
/// Xlib's handler (and so the end) once more.
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
pub fn exit_now(code: i32) -> ! {
    // SAFETY: ends the process; the log was flushed by the caller.
    unsafe { libc::_exit(code) }
}

/// MDM ends at once, the list and the downloads as last saved: the session's end, not a crash.
#[cfg(target_os = "linux")]
fn end_now() -> ! {
    // yt-dlp and gallery-dl end with it (#1301).
    mdm_tools::proc::end_all();
    crate::crash::clean_exit();
    std::process::exit(1);
}

/// Whether the signal `sig` is ignored (SIG_IGN), as MDM was started.
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
fn ignored(sig: libc::c_int) -> bool {
    // SAFETY: zeroed is a valid `sigaction` (plain integers and a mask) for the call to fill.
    let mut old: libc::sigaction = unsafe { std::mem::zeroed() };
    // SAFETY: a null new action only reads the current one into `old`.
    let read = unsafe { libc::sigaction(sig, std::ptr::null(), &mut old) } == 0;
    read && old.sa_sigaction == libc::SIG_IGN
}

/// What the display going away runs ([`on_display_lost`]): the end now, true; false when the app
/// is busy in a frame of its own (the window's thread is in it), and nothing was done.
#[cfg(target_os = "linux")]
type OnDisplayLost = Box<dyn Fn() -> bool>;

#[cfg(target_os = "linux")]
thread_local! {
    /// Run when the display goes away, on the window's thread.
    static DISPLAY_LOST: std::cell::RefCell<Option<OnDisplayLost>> =
        const { std::cell::RefCell::new(None) };
}

/// Xlib returns from its I/O error handler to the call that failed, instead of ending the
/// program ([`on_display_lost`]: XSetIOErrorExitHandler, Xlib 1.7 and later).
#[cfg(target_os = "linux")]
static XLIB_RETURNS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Linux, X11 (XWayland too): when the X server of `display` (eframe's creation context) goes
/// away (GNOME's at logout, before logind's SIGTERM comes), MDM saves as an Exit does and ends:
/// `end` runs on the window's thread between two frames, or, when the display's end is found in
/// the middle of one, the end waits for the next frame (`session_ending`), as a SIGTERM's does.
/// Call it on the window's thread once the window is open. It is found two ways, whichever comes
/// first: winit's own calls on the lost connection fail and panic on the window's thread
/// (`inner_size`'s unwrap: crash.rs asks [`display_lost_panic`]); or Xlib sees it and calls its
/// I/O error handler, whose default ends the program (`exit(1)`). Either way MDM ended unsaved,
/// or with a crash report. Wayland's windows: winit's event loop ends on its own when the
/// connection is lost, and eframe drops the app, which saves as an Exit does.
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
pub fn on_display_lost(
    display: &impl raw_window_handle::HasDisplayHandle,
    end: impl Fn() -> bool + 'static,
) {
    if on_wayland() {
        return;
    }
    DISPLAY_LOST.with(|d| *d.borrow_mut() = Some(Box::new(end)));
    type IoErrorHandler = unsafe extern "C" fn(*mut std::ffi::c_void) -> libc::c_int;
    type SetIoErrorHandler = unsafe extern "C" fn(Option<IoErrorHandler>) -> Option<IoErrorHandler>;
    type ExitHandler = unsafe extern "C" fn(*mut std::ffi::c_void, *mut std::ffi::c_void);
    type SetExitHandler =
        unsafe extern "C" fn(*mut std::ffi::c_void, Option<ExitHandler>, *mut std::ffi::c_void);
    // SAFETY: a NUL-terminated name; RTLD_NOLOAD only finds the library winit already loaded
    // (and keeps it loaded, which it is for the program's life anyway).
    let lib = unsafe {
        libc::dlopen(
            c"libX11.so.6".as_ptr(),
            libc::RTLD_LAZY | libc::RTLD_LOCAL | libc::RTLD_NOLOAD,
        )
    };
    if lib.is_null() {
        tracing::warn!("Xlib's end of the display isn't heard: Xlib isn't loaded");
        return;
    }
    // SAFETY: the handle dlopen just gave; NUL-terminated names.
    let (set, set_exit) = unsafe {
        (
            libc::dlsym(lib, c"XSetIOErrorHandler".as_ptr()),
            libc::dlsym(lib, c"XSetIOErrorExitHandler".as_ptr()),
        )
    };
    if set.is_null() {
        tracing::warn!("Xlib's end of the display isn't heard: no XSetIOErrorHandler");
        return;
    }
    // The display winit opened, for Xlib to return to it once its I/O error handler has.
    let xlib_display = match display.display_handle().map(|h| h.as_raw()) {
        Ok(raw_window_handle::RawDisplayHandle::Xlib(h)) => h.display,
        _ => None,
    };
    if let Some(dpy) = xlib_display
        && !set_exit.is_null()
    {
        // SAFETY: the symbol is Xlib's XSetIOErrorExitHandler, of this signature (Xlib.h).
        let set_exit =
            unsafe { std::mem::transmute::<*mut std::ffi::c_void, SetExitHandler>(set_exit) };
        // SAFETY: winit's display, open for the program's life; the handler a function of the
        // signature Xlib calls, for the program's life.
        unsafe { set_exit(dpy.as_ptr(), Some(xlib_returns), std::ptr::null_mut()) };
        XLIB_RETURNS.store(true, std::sync::atomic::Ordering::Release);
    }
    // SAFETY: the symbol is Xlib's XSetIOErrorHandler, of this signature (Xlib.h).
    let set = unsafe { std::mem::transmute::<*mut std::ffi::c_void, SetIoErrorHandler>(set) };
    // SAFETY: the handler is a function of the signature Xlib calls, for the program's life.
    unsafe { set(Some(xlib_lost_display)) };
}

/// Xlib's I/O error handler ([`on_display_lost`]): the X server's connection is lost.
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
unsafe extern "C" fn xlib_lost_display(_display: *mut std::ffi::c_void) -> libc::c_int {
    tracing::warn!("the display went away (Xlib: the X server's connection is lost)");
    display_lost();
    if !XLIB_RETURNS.load(std::sync::atomic::Ordering::Acquire) {
        // An older Xlib ends the program once this returns: before it, as it is.
        tracing::warn!("in the middle of a frame: nothing more is saved");
        crate::crash::clean_exit();
        mdm_crash::logs::flush(std::time::Duration::from_secs(1));
        // SAFETY: ends the process, as Xlib's own handler would (with exit).
        unsafe { libc::_exit(1) }
    }
    0
}

/// Xlib's exit handler ([`on_display_lost`]): returning lets the call that failed return.
#[cfg(target_os = "linux")]
extern "C" fn xlib_returns(_display: *mut std::ffi::c_void, _data: *mut std::ffi::c_void) {}

/// Linux: whether a panic on `thread` is winit's on a lost display ([`on_display_lost`]): on the
/// window's thread, with MDM's windows on X11 and its X server gone (a new connection to it is
/// refused). Then it's the session's end, not a crash: [`display_lost`] instead of a report.
#[cfg(target_os = "linux")]
pub fn display_lost_panic(thread: &str) -> bool {
    thread == "main"
        && DISPLAY_LOST.with(|d| d.try_borrow().is_ok_and(|d| d.is_some()))
        && x11rb::rust_connection::RustConnection::connect(None).is_err()
}

/// The display went away. Between two frames: the end now ([`on_display_lost`]'s), and MDM ends
/// at once, without the libraries' exit handlers, which would only touch the lost display again.
/// In the middle of a frame (the app busy in it): the end is asked of the next frame, as a
/// SIGTERM's is, and this returns; a panic of winit's then unwinds, which drops the app, and its
/// drop saves as an Exit does.
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
pub fn display_lost() {
    let ended = DISPLAY_LOST.with(|d| {
        d.try_borrow()
            .ok()
            .and_then(|d| d.as_ref().map(|end| end()))
    });
    if ended == Some(true) {
        // SAFETY: ends the process, as Xlib's own handler would (with exit).
        unsafe { libc::_exit(0) }
    }
    if ask_end(SessionEnd::DisplayLost) {
        tracing::info!("the display went away during a frame: the next one saves and ends");
        crate::crash::clean_exit();
        let wake = WAKE.get().cloned();
        wait_for_the_window(&|| wake.as_ref().map_or((), |w| w()), Some(END_GRACE));
    }
}

/// Whether MDM starts with the session: its startup entry is there, on, and starts this very
/// program (#1484). An entry turned off in the desktop's own startup settings (Cinnamon's,
/// GNOME's, KDE's), one naming a program that is gone (a copy replaced by an upgrade while it
/// ran, an AppImage moved) or another copy of MDM's isn't this one starting: Options says off,
/// and ticking it writes the entry for this program.
pub fn run_at_startup() -> bool {
    let (Some(file), Some(exe)) = (startup_file(), program()) else {
        return false;
    };
    let Ok(text) = std::fs::read_to_string(&file) else {
        return false;
    };
    matches!(
        startup_state(&text, &exe, cfg!(target_os = "macos"), resolve_program),
        StartupState::Ours | StartupState::Outdated
    )
}

/// What a startup entry does for this program ([`startup_state`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartupState {
    /// It starts this program in the notification area (`/startup`).
    Ours,
    /// It starts this program, but was written before #226, without `/startup`.
    Outdated,
    /// Turned off in the desktop's own startup settings: `Hidden=true`, or
    /// `X-GNOME-Autostart-enabled=false` (and the other desktops' `X-…-Autostart-enabled`).
    Off,
    /// It names no program, or one that isn't there any more: this program's path as it was
    /// before an upgrade replaced it while it ran (`… (deleted)`), an AppImage since moved or
    /// deleted. Nothing starts.
    Stale,
    /// Another copy of MDM that is still there (an AppImage elsewhere): not this one's to rewrite.
    Other,
}

/// What the startup entry `text` does for the program `exe` (`resolve`: a program's path as
/// the system finds it, links followed; None when there is none).
fn startup_state(
    text: &str,
    exe: &Path,
    macos: bool,
    resolve: impl Fn(&str) -> Option<PathBuf>,
) -> StartupState {
    if !macos && autostart_off(text) {
        return StartupState::Off;
    }
    let Some(program) = entry_program(text, macos) else {
        return StartupState::Stale;
    };
    if program.ends_with(DELETED) {
        return StartupState::Stale;
    }
    let Some(found) = resolve(&program) else {
        return StartupState::Stale;
    };
    let this = resolve(&exe.to_string_lossy()).unwrap_or_else(|| exe.to_path_buf());
    if found != this {
        StartupState::Other
    } else if text.contains(mdm_ipc::STARTUP) {
        StartupState::Ours
    } else {
        StartupState::Outdated
    }
}

/// Whether an XDG autostart entry is turned off: `Hidden=true` (the specification's "deleted"),
/// or an `X-<desktop>-Autostart-enabled=false`, which GNOME's, Cinnamon's and MATE's startup
/// settings write when its switch is turned off. Only the `[Desktop Entry]` group counts.
fn autostart_off(text: &str) -> bool {
    let mut group = "";
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            group = name;
            continue;
        }
        if group != "Desktop Entry" {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        let enabled_key = key.starts_with("X-") && key.ends_with("-Autostart-enabled");
        if (key == "Hidden" && value.eq_ignore_ascii_case("true"))
            || (enabled_key && value.eq_ignore_ascii_case("false"))
        {
            return true;
        }
    }
    false
}

/// What Linux adds to a running program's path once the file was replaced or removed (an
/// upgrade by the package manager while MDM ran): `/proc/self/exe` then reads `<path> (deleted)`.
const DELETED: &str = " (deleted)";

/// A startup entry's program as the system finds it: an absolute path with its links followed,
/// or a bare name looked up in `PATH`. None: there is no such program.
fn resolve_program(program: &str) -> Option<PathBuf> {
    let path = Path::new(program);
    if path.is_absolute() {
        return std::fs::canonicalize(path).ok().filter(|p| p.is_file());
    }
    if program.contains('/') || program.is_empty() {
        return None;
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(program))
        .find(|p| p.is_file())
        .and_then(|p| std::fs::canonicalize(p).ok())
}
/// The startup entry for the program `exe`: started with the session, MDM waits in the
/// notification area (`/startup`, #226). A LaunchAgent on macOS, an XDG autostart entry on
/// Linux.
fn startup_entry(exe: &Path, macos: bool) -> String {
    let exe = exe.display().to_string();
    let arg = mdm_ipc::STARTUP;
    if macos {
        let exe = exe
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
             \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n<dict>\n\
             \x20 <key>Label</key><string>io.github.anefzaoui.misterdownloadmanager</string>\n\
             \x20 <key>ProgramArguments</key><array><string>{exe}</string>\
             <string>{arg}</string></array>\n\
             \x20 <key>RunAtLoad</key><true/>\n\
             </dict>\n</plist>\n"
        )
    } else {
        // Desktop Entry quoting: the path in double quotes, with \ " ` $ escaped.
        let quoted: String = exe
            .chars()
            .flat_map(|c| match c {
                '\\' | '"' | '`' | '$' => vec!['\\', c],
                c => vec![c],
            })
            .collect();
        format!(
            "[Desktop Entry]\nType=Application\nName=Mister Download Manager\n\
             Exec=\"{quoted}\" {arg}\nIcon=misterdownloadmanager\nTerminal=false\n\
             X-GNOME-Autostart-enabled=true\n"
        )
    }
}

/// The program a startup entry starts: a LaunchAgent's first argument, an autostart entry's
/// `Exec=` program (unquoted as the Desktop Entry specification quotes it).
fn entry_program(text: &str, macos: bool) -> Option<String> {
    if macos {
        let start = text.find("<array><string>")? + "<array><string>".len();
        let end = start + text[start..].find("</string>")?;
        return Some(
            text[start..end]
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&amp;", "&"),
        );
    }
    let line = text.lines().find_map(|l| l.strip_prefix("Exec="))?;
    let Some(rest) = line.strip_prefix('"') else {
        return line.split_whitespace().next().map(str::to_owned);
    };
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.extend(chars.next()),
            '"' => return Some(out),
            c => out.push(c),
        }
    }
    None
}

pub fn set_run_at_startup(on: bool) {
    let (Some(file), Some(exe)) = (startup_file(), program()) else {
        return;
    };
    write_startup_entry(&file, &exe, on);
}

fn write_startup_entry(file: &Path, exe: &Path, on: bool) {
    if !on {
        let _ = std::fs::remove_file(file);
        return;
    }
    let text = startup_entry(exe, cfg!(target_os = "macos"));
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, text);
}

/// The startup entry written again for this program, at each start: one written without its
/// argument (by versions before 0.5.0) for this very program (#226), and one that names a
/// program no longer there, which starts nothing (#1484): the path this program had before an
/// upgrade replaced it while it ran, an AppImage moved since. One turned off in the desktop's
/// startup settings stays off, and another copy's that is still there stays that copy's.
pub fn update_run_at_startup() {
    let (Some(file), Some(exe)) = (startup_file(), program()) else {
        return;
    };
    let Ok(text) = std::fs::read_to_string(&file) else {
        return;
    };
    match startup_state(&text, &exe, cfg!(target_os = "macos"), resolve_program) {
        StartupState::Outdated => {
            tracing::info!("startup entry written again, to start in the notification area");
            set_run_at_startup(true);
        }
        StartupState::Stale => {
            tracing::info!(
                "startup entry written again: it named a program that is no longer there ({})",
                entry_program(&text, cfg!(target_os = "macos")).unwrap_or_default()
            );
            set_run_at_startup(true);
        }
        StartupState::Off => tracing::info!("startup entry turned off in the desktop's settings"),
        StartupState::Ours | StartupState::Other => {}
    }
}
/// The browsers' helper program (crates/nmhost), beside this one.
const HOST: &str = "misterdownloadmanager-nmhost";
/// The manifest it writes in each browser's folder.
const MANIFEST: &str = "com.misterdownloadmanager.host.json";
/// How long the helper's `--repair` has at a start (it writes a few small files).
const REGISTER_LIMIT: std::time::Duration = std::time::Duration::from_secs(20);

/// Browser integration: the host's manifests in every installed browser's folder. There is no
/// installer step on Linux and macOS, so this runs at each start, on a thread of its own: a
/// moved app, a browser installed since, or a helper copy that went missing is repaired. A
/// manifest that works naming another copy of MDM is left alone (the helper's `--repair`, #818):
/// Set it up takes it.
///
/// From an AppImage, whose programs sit in a mount that is gone once it quits, the host is first
/// copied to the data folder with the AppImage's path beside it (`app-path`: the host starts
/// that when MDM isn't running), and registered from there (#253).
pub fn register_browsers() {
    // Android: a phone's browsers take no add-on's native messaging host; links come to MDM
    // through Share and Open with instead (the Android app's manifest).
    if cfg!(target_os = "android") {
        return;
    }
    let started = std::thread::Builder::new()
        .name("register-browsers".into())
        .spawn(|| register_browsers_now(REGISTER_LIMIT, "--repair"));
    if let Err(e) = started {
        tracing::warn!("browser integration: not set up, no thread for it: {e}");
    }
}

/// `register_browsers` with the helper's `arg` (`--register`: Set it up, which takes the
/// browsers from any other copy), waiting for it to finish, up to `limit` (on a thread of its
/// own: extension::set_up). Every failure is logged and kept for Test browser integration.
pub fn register_browsers_now(limit: std::time::Duration, arg: &str) {
    let result = host_program().and_then(|host| crate::extension::run_host(&host, arg, limit));
    crate::extension::registered_as(&result);
}

/// The helper to register: beside this program, or from an AppImage its copy in the data folder
/// (made or repaired first).
fn host_program() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("this program's path: {e}"))?;
    let host = exe.with_file_name(HOST);
    let Some(image) = std::env::var_os("APPIMAGE").filter(|i| !i.is_empty()) else {
        return if host.is_file() {
            Ok(host)
        } else {
            Err(format!("{}: not found", host.display()))
        };
    };
    let data = mdm_ipc::data_dir().ok_or("no data folder to copy the helper to")?;
    install_host_copy(&host, &data.join("browser-host"), Path::new(&image))
}

/// The AppImage's helper `from` copied into `dir`, with the AppImage's path (`image`) beside it
/// in `app-path`; each written only when it differs. A copy is written under a temporary name,
/// made executable, then renamed over the old one: a browser still running the old copy keeps it
/// (writing over a running program fails with "Text file busy"), and the manifest never names a
/// half-written file.
fn install_host_copy(from: &Path, dir: &Path, image: &Path) -> Result<PathBuf, String> {
    let failed = |what: &Path, e: std::io::Error| format!("{}: {e}", what.display());
    std::fs::create_dir_all(dir).map_err(|e| failed(dir, e))?;
    let copy = dir.join(HOST);
    let program = std::fs::read(from).map_err(|e| failed(from, e))?;
    if !(runs(&copy) && std::fs::read(&copy).is_ok_and(|old| old == program)) {
        replace(&copy, &program, 0o755).map_err(|e| failed(&copy, e))?;
        tracing::info!("browser integration: helper copied to {}", copy.display());
    }
    let app_path = dir.join("app-path");
    let image = image.as_os_str().as_encoded_bytes();
    if std::fs::read(&app_path).ok().as_deref() != Some(image) {
        replace(&app_path, image, 0o644).map_err(|e| failed(&app_path, e))?;
    }
    Ok(copy)
}

/// `path` written as `bytes` with `mode`, through a temporary file renamed over it.
fn replace(path: &Path, bytes: &[u8], mode: u32) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(mode)
        .open(&tmp)
        .and_then(|mut f| {
            f.write_all(bytes)?;
            // The mode asked for, whatever the umask took away.
            f.set_permissions(std::fs::Permissions::from_mode(mode))?;
            mdm_engine::disk::flush(&f)
        })
        .and_then(|()| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

/// A program file that can be run.
fn runs(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Where browser integration stands (Options → General → Test browser integration): the
/// manifests in the folders the browsers here read (mdm_ipc::browsers), for this user, or for
/// everyone when no browser is there for this user, and the helper each names. A browser that
/// reads the package's manifest for everyone naming this helper (#266) needs none of its own.
pub fn host_registration() -> crate::extension::Registration {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    let mac = cfg!(target_os = "macos");
    let host = registered_host();
    let user = mdm_ipc::browsers::host_dirs(&home, &config, mac, false, host.as_deref());
    if user.is_empty() {
        registration_in(
            mdm_ipc::browsers::host_dirs(&home, &config, mac, true, None),
            true,
        )
    } else {
        registration_in(user, false)
    }
}

/// The helper `register_browsers` registers, without copying anything: beside this program, or
/// from an AppImage its copy in the data folder.
fn registered_host() -> Option<PathBuf> {
    if std::env::var_os("APPIMAGE").is_some_and(|i| !i.is_empty()) {
        return mdm_ipc::data_dir().map(|d| d.join("browser-host").join(HOST));
    }
    std::env::current_exe().ok().map(|e| e.with_file_name(HOST))
}

/// `host_registration` for the host folders `dirs`, everyone's (`all_users`) or one user's.
fn registration_in(
    dirs: Vec<(PathBuf, mdm_ipc::browsers::Family)>,
    all_users: bool,
) -> crate::extension::Registration {
    registration_with(dirs, all_users, &|dir| {
        cfg!(target_os = "macos") && refused(dir)
    })
}

/// macOS refused to let MDM into the browser folder `dir` (#1218): its manifest, or the folder
/// itself, can't be read, "Operation not permitted" (EPERM). macOS's protection of other apps'
/// data says so; a folder that is simply not there, or not MDM's to read, says other errors.
fn refused(dir: &Path) -> bool {
    let eperm = |e: std::io::Error| e.raw_os_error() == Some(libc::EPERM);
    std::fs::File::open(dir.join(MANIFEST))
        .err()
        .is_some_and(eperm)
        || std::fs::read_dir(dir).err().is_some_and(eperm)
}

/// `registration_in`, with `refuses` telling a folder whose manifest is missing because the
/// system refused it.
fn registration_with(
    dirs: Vec<(PathBuf, mdm_ipc::browsers::Family)>,
    all_users: bool,
    refuses: &dyn Fn(&Path) -> bool,
) -> crate::extension::Registration {
    use crate::extension::Registration;
    if dirs.is_empty() {
        return Registration::NoBrowser;
    }
    // A browser reads its user folder's manifest first: each must be there and name a helper
    // that runs. Everyone's folders: one that works is enough.
    let (mut ready, mut missing, mut broken, mut refused) = (0, 0, None, None);
    for (dir, _) in dirs {
        match mdm_ipc::browsers::Holder::of(&dir.join(MANIFEST)) {
            mdm_ipc::browsers::Holder::Alive(_) => ready += 1,
            mdm_ipc::browsers::Holder::ProgramGone(p) => broken = broken.or(Some(p)),
            mdm_ipc::browsers::Holder::ManifestGone(_) => {
                missing += 1;
                if refused.is_none() && refuses(&dir) {
                    refused = Some(dir);
                }
            }
        }
    }
    match (broken, refused) {
        (Some(p), _) if !(all_users && ready > 0) => Registration::HelperMissing(p),
        _ if ready > 0 && (all_users || missing == 0) => Registration::Ready,
        // Missing because the system refused it: said, with what to do (extension::Refused).
        (_, Some(dir)) => Registration::Refused(dir),
        _ => Registration::Missing,
    }
}

/// Options → Sounds: play a sound file (macOS: afplay; Linux: PulseAudio / PipeWire's paplay,
/// else ALSA's aplay).
pub fn play_sound(file: &str) {
    if cfg!(target_os = "macos") {
        spawn(Command::new("afplay").arg(file));
    } else {
        let file = file.to_owned();
        std::thread::spawn(move || {
            let played = Command::new("paplay")
                .arg(&file)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if !played {
                spawn(Command::new("aplay").arg("-q").arg(&file));
            }
        });
    }
}

/// The system and its version, for problem reports: "macOS 15.1" (sw_vers), or the Linux
/// distribution's name from /etc/os-release ("Ubuntu 24.04.1 LTS").
pub fn os_version() -> String {
    if cfg!(target_os = "macos") {
        let v = crate::launch::output_within(
            Command::new("sw_vers").arg("-productVersion"),
            std::time::Duration::from_secs(2),
        )
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
        return format!("macOS {v}").trim_end().to_owned();
    }
    std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.strip_prefix("PRETTY_NAME="))
                .map(|v| v.trim_matches('"').to_owned())
        })
        .unwrap_or_else(|| "Linux".into())
}

/// macOS's version, "12.7.6" (`sw_vers -productVersion`), or None when it can't be read. It
/// starts a program: never on the UI thread.
#[cfg(target_os = "macos")]
pub fn macos_version() -> Option<String> {
    printed_within(Command::new("sw_vers").arg("-productVersion"), 2)
}

/// What `cmd` prints, trimmed, when it succeeds within `secs` seconds (`launch::output_within`).
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn printed_within(cmd: &mut Command, secs: u64) -> Option<String> {
    crate::launch::output_within(cmd, std::time::Duration::from_secs(secs))
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// The default browser (#668): the desktop's choice for web links (`xdg-settings`, else
/// `mimeapps.list`), the program its `.desktop` file runs, and that program's version (Firefox's
/// `application.ini` beside it, else its `--version`, on this thread, bounded in time). None when
/// it isn't a browser MDM knows (MDM then speaks as Chrome).
#[cfg(target_os = "linux")]
pub fn default_browser() -> Option<mdm_engine::agent::Found> {
    use crate::defaultbrowser::{exec_program, mimeapps_https, version_in};
    use crate::xdgicons::{Dirs, ini_value};
    use mdm_engine::agent::{Browser, Found};
    let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
    let home = var("HOME");
    let desktop = printed_within(
        Command::new("xdg-settings").args(["get", "default-web-browser"]),
        5,
    )
    .filter(|d| d.ends_with(".desktop"))
    .or_else(|| {
        let config =
            var("XDG_CONFIG_HOME").or_else(|| home.as_ref().map(|h| format!("{h}/.config")));
        let lists = config
            .iter()
            .map(|c| format!("{c}/mimeapps.list"))
            .chain(["/etc/xdg/mimeapps.list".to_owned()]);
        lists
            .filter_map(|l| std::fs::read_to_string(l).ok())
            .find_map(|t| mimeapps_https(&t))
    })?;
    let dirs = Dirs::new(
        home.as_deref(),
        var("XDG_DATA_HOME").as_deref(),
        var("XDG_DATA_DIRS").as_deref(),
    );
    // Snaps' and Flatpaks' launchers, also when the session's XDG_DATA_DIRS doesn't list them.
    let entry = dirs
        .data
        .iter()
        .map(|d| d.join("applications"))
        .chain(
            [
                "/var/lib/snapd/desktop/applications",
                "/var/lib/flatpak/exports/share/applications",
            ]
            .map(PathBuf::from),
        )
        .find_map(|d| std::fs::read_to_string(d.join(&desktop)).ok());
    let program = entry
        .as_deref()
        .and_then(|e| ini_value(e, "Desktop Entry", "Exec"))
        .and_then(|e| exec_program(&e));
    let base = program
        .as_deref()
        .and_then(|p| Path::new(p).file_name())
        .map(|b| b.to_string_lossy().into_owned());
    let browser = Browser::named(&desktop).or_else(|| base.as_deref().and_then(Browser::named))?;
    let firefox = matches!(browser, Browser::Firefox | Browser::FirefoxFork);
    // A Flatpak's launcher would start its sandbox, and its files are inside it: its version
    // stays unknown (MDM's estimate of today's).
    let program = program.filter(|_| base.as_deref() != Some("flatpak"));
    let install = program
        .as_deref()
        .filter(|_| firefox)
        .and_then(|p| firefox_install(p, browser == Browser::Firefox));
    let version = install
        .as_ref()
        .and_then(|d| std::fs::read_to_string(d.join("application.ini")).ok())
        .and_then(|t| ini_value(&t, "App", "Version"))
        .or_else(|| {
            let program = program.as_deref()?;
            version_in(&printed_within(Command::new(program).arg("--version"), 10)?)
        });
    // Ubuntu's own Firefox (its snap) says so in its User-Agent, and its distribution file
    // names Ubuntu as its partner.
    let ubuntu = install
        .and_then(|d| std::fs::read_to_string(d.join("distribution/distribution.ini")).ok())
        .is_some_and(|t| t.contains("partner.id=\"ubuntu\""));
    Some(Found {
        browser,
        version,
        ubuntu,
    })
}

/// The folder a Firefox `program` runs from (the one holding its `application.ini`): a snap's
/// (`/snap/bin/firefox` → `/snap/firefox/current/usr/lib/firefox`), the program's own folder
/// with its links followed, else (`plain`: Firefox itself, not a fork) the distributions' usual
/// places, for a `/usr/bin/firefox` that is a script.
#[cfg(target_os = "linux")]
fn firefox_install(program: &str, plain: bool) -> Option<PathBuf> {
    let path = if program.contains('/') {
        PathBuf::from(program)
    } else {
        std::env::split_paths(&std::env::var_os("PATH")?)
            .map(|d| d.join(program))
            .find(|p| p.is_file())?
    };
    let snap = path
        .strip_prefix("/snap/bin")
        .ok()
        .and_then(|n| n.to_str())
        .map(|n| PathBuf::from(format!("/snap/{n}/current/usr/lib/{n}")));
    let own = std::fs::canonicalize(&path)
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let usual = ["/usr/lib/firefox", "/usr/lib64/firefox", "/opt/firefox"]
        .map(PathBuf::from)
        .into_iter()
        .filter(|_| plain);
    snap.into_iter()
        .chain(own)
        .chain(usual)
        .find(|d| d.join("application.ini").is_file())
}

/// The default browser (#668): the app macOS opens https links with (LaunchServices' handlers;
/// none set is Safari), and its version (its Info.plist's). None when it isn't a browser MDM
/// knows (MDM then speaks as Chrome).
#[cfg(target_os = "macos")]
pub fn default_browser() -> Option<mdm_engine::agent::Found> {
    use mdm_engine::agent::{Browser, Found};
    let handlers = printed_within(
        Command::new("defaults").args([
            "read",
            "com.apple.LaunchServices/com.apple.launchservices.secure",
            "LSHandlers",
        ]),
        5,
    );
    let id = handlers
        .as_deref()
        .and_then(|h| crate::defaultbrowser::ls_handler(h, "https"))
        .unwrap_or_else(|| "com.apple.safari".to_owned());
    let browser = Browser::named(&id)?;
    // Where the app is: Spotlight's answer, else where browsers install themselves.
    let safe_id: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    let found = printed_within(
        Command::new("mdfind").arg(format!("kMDItemCFBundleIdentifier == '{safe_id}'c")),
        5,
    )
    .and_then(|o| o.lines().find(|l| l.ends_with(".app")).map(PathBuf::from));
    let app = found.or_else(|| {
        let name = match browser {
            Browser::Chrome => "Google Chrome",
            Browser::Edge => "Microsoft Edge",
            Browser::Brave => "Brave Browser",
            other => other.name(),
        };
        let home = std::env::var_os("HOME").map(PathBuf::from);
        [
            Some(PathBuf::from("/Applications")),
            home.map(|h| h.join("Applications")),
        ]
        .into_iter()
        .flatten()
        .map(|d| d.join(format!("{name}.app")))
        .find(|a| a.is_dir())
    });
    let version = app.and_then(|a| {
        printed_within(
            Command::new("defaults")
                .arg("read")
                .arg(a.join("Contents/Info"))
                .arg("CFBundleShortVersionString"),
            5,
        )
    });
    Some(Found {
        browser,
        version,
        ubuntu: false,
    })
}

/// How long the file manager has to answer ShowItems before its folder is opened instead: one
/// started for it (D-Bus activation) answers in a second or two.
const SHOW_ITEMS_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);

/// Show the file selected in the file manager (macOS: Finder; Linux: the desktop's file
/// manager through D-Bus, else its folder opened). Returns at once: the file manager is asked
/// on a thread of its own (crate::launch), as one slow to start, or that never answers, froze
/// the window for as long as `gdbus` waited (#222); when it doesn't answer within
/// [`SHOW_ITEMS_LIMIT`], the folder is opened instead.
///
/// Linux: when the person chose another file manager for folders than the one answering
/// FileManager1 ([`folder_openers`], #2673), the folder opens in theirs, without the file
/// selected (no way of asking for that works with every file manager). Open folder
/// (`launch::open_folder`) already goes to that default through `xdg-open`.
///
/// `gdbus` rather than a zbus call: the same tool and call the desktops answered before, ended
/// at the limit by crate::launch (zbus's blocking calls have no time limit of their own, and a
/// connection to the session bus would be made for this one call).
pub fn show_in_folder(path: &Path) {
    // Android has no folder view to give a file to: its Downloads, where MDM's folder is.
    #[cfg(target_os = "android")]
    {
        if let Err(e) = crate::android::open_with_system("folder", &path.to_string_lossy()) {
            tracing::warn!("show in folder: {e}");
        }
        return;
    }
    #[cfg_attr(target_os = "android", allow(unreachable_code))]
    let dir = path.parent().map(Path::to_path_buf);
    if !path.exists() {
        if let Some(dir) = dir.filter(|d| d.is_dir()) {
            crate::launch::open(dir);
        }
        return;
    }
    if cfg!(target_os = "macos") {
        spawn(Command::new("open").arg("-R").arg(path));
        return;
    }
    let Ok(url) = url::Url::from_file_path(path) else {
        return;
    };
    // Linux: the file manager the person chose for folders, when another one answers
    // FileManager1 (#2673). Asked on a thread of its own, as it starts `xdg-mime` and `gdbus`.
    // The BSDs (MDM isn't built for them) ask FileManager1 as before.
    #[cfg(target_os = "linux")]
    crate::launch::spawn("show in folder", move || {
        match folder_openers() {
            Some(o) if o.chosen_program != o.answering => {
                // It can't be told which file to select in a way every file manager reads: its
                // folder, in the program the person chose (`xdg-open` runs their default).
                tracing::info!(
                    "show in folder: folders open with {} ({}), not {} (which answers \
                     FileManager1): the folder opened there",
                    o.chosen,
                    o.chosen_program,
                    o.answering
                );
                if let Some(dir) = dir {
                    let _ = open::that_detached(dir);
                }
            }
            o => {
                if let Some(o) = o {
                    tracing::info!(
                        "show in folder: FileManager1 ({}) is the folders' default ({})",
                        o.answering,
                        o.chosen
                    );
                }
                show_items(&url, dir);
            }
        }
    });
    #[cfg(not(target_os = "linux"))]
    show_items(&url, dir);
}

/// Ask the program answering `org.freedesktop.FileManager1` to show the file at `url` selected,
/// and open its folder `dir` instead when it doesn't answer within [`SHOW_ITEMS_LIMIT`].
fn show_items(url: &url::Url, dir: Option<PathBuf>) {
    let mut gdbus = Command::new("gdbus");
    gdbus.args([
        "call",
        "--session",
        "--dest",
        "org.freedesktop.FileManager1",
        "--object-path",
        "/org/freedesktop/FileManager1",
        "--method",
        "org.freedesktop.FileManager1.ShowItems",
        &format!("['{}']", url.as_str().replace('\'', "%27")),
        "",
    ]);
    crate::launch::run_detached_with_fallback(gdbus, SHOW_ITEMS_LIMIT, move || {
        if let Some(dir) = dir {
            let _ = open::that_detached(dir);
        }
    });
}

/// The two programs that may show a folder ([`folder_openers`]).
#[cfg(target_os = "linux")]
struct FolderOpeners {
    /// The `.desktop` file the person chose to open folders with (`inode/directory`).
    chosen: String,
    /// The program it runs, as `xdgapps::program_key` names it (`nautilus`, `dolphin`).
    chosen_program: String,
    /// The program answering `org.freedesktop.FileManager1`, named the same way.
    answering: String,
}

/// Which program opens folders and which one answers FileManager1 (#2673), or None when either
/// can't be told (Show in folder then asks FileManager1, as before). Starts `xdg-mime` and
/// `gdbus`, each bounded in time: never on the window's thread.
///
/// The default is the desktop's own answer (`xdg-mime query default inode/directory`, what
/// `xdg-open` follows), else the `mimeapps.list` files read as the specification orders them.
/// The program answering FileManager1 is the one running under that name (its process), else
/// the one its D-Bus service file would start.
///
/// In a Flatpak, MDM sees neither the computer's `mimeapps.list` files nor its processes, and
/// its folders open through the desktop's portal: FileManager1 as before. An AppImage runs
/// outside any sandbox and reads them as an installed MDM does.
#[cfg(target_os = "linux")]
fn folder_openers() -> Option<FolderOpeners> {
    use crate::xdgapps::{
        config_dirs, default_for, desktop_file, mimeapps_lists, program_key, service_exec,
        usable_entry,
    };
    use crate::xdgicons::{Dirs, ini_value};
    if Path::new("/.flatpak-info").exists() {
        return None;
    }
    let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
    let home = var("HOME");
    let dirs = Dirs::new(
        home.as_deref(),
        var("XDG_DATA_HOME").as_deref(),
        var("XDG_DATA_DIRS").as_deref(),
    );
    let entry = |id: &str| {
        desktop_file(&dirs.data, id)
            .and_then(|f| std::fs::read_to_string(f).ok())
            .filter(|t| usable_entry(t))
    };
    let asked = printed_within(
        Command::new("xdg-mime").args(["query", "default", "inode/directory"]),
        3,
    )
    .and_then(|o| o.lines().next().map(|l| l.trim().to_owned()))
    .filter(|d| d.ends_with(".desktop") && entry(d).is_some());
    let chosen = asked.or_else(|| {
        let config_home = var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| home.as_ref().map(|h| PathBuf::from(h).join(".config")));
        let lists = mimeapps_lists(
            config_home.as_deref(),
            &config_dirs(var("XDG_CONFIG_DIRS").as_deref()),
            &dirs.data,
            &var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
        );
        default_for(
            lists.iter().filter_map(|l| std::fs::read_to_string(l).ok()),
            "inode/directory",
            |d| entry(d).is_some(),
        )
    })?;
    let chosen_program = entry(&chosen)
        .and_then(|t| ini_value(&t, "Desktop Entry", "Exec"))
        .and_then(|e| program_key(&e))?;
    let answering = file_manager_running().or_else(|| {
        service_exec(&dirs.data, "org.freedesktop.FileManager1").and_then(|e| program_key(&e))
    })?;
    Some(FolderOpeners {
        chosen,
        chosen_program,
        answering,
    })
}

/// The program running under `org.freedesktop.FileManager1` (its process's file, named as
/// `xdgapps::program_key` names programs), or None when none is (or the bus doesn't say).
#[cfg(target_os = "linux")]
fn file_manager_running() -> Option<String> {
    let said = printed_within(
        Command::new("gdbus").args([
            "call",
            "--session",
            "--dest",
            "org.freedesktop.DBus",
            "--object-path",
            "/org/freedesktop/DBus",
            "--method",
            "org.freedesktop.DBus.GetConnectionUnixProcessID",
            "org.freedesktop.FileManager1",
        ]),
        2,
    )?;
    // `(uint32 4242,)`
    let pid: u32 = said
        .trim_start_matches('(')
        .strip_prefix("uint32")?
        .split(',')
        .next()?
        .trim()
        .parse()
        .ok()?;
    let exe = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    let exe = exe.to_string_lossy();
    let exe = exe.strip_suffix(DELETED).unwrap_or(&exe);
    Path::new(exe)
        .file_name()
        .map(|b| b.to_string_lossy().to_lowercase())
}

/// Torrent settings → open magnet links and .torrent files with Mister Download Manager: Linux
/// records it with xdg-mime for the desktop entry the packages install, macOS with Launch
/// Services for the app (`open_events::make_default`, #698). Turning it off leaves the choice to
/// the desktop's settings (macOS: Finder's Get Info → Open with).
///
/// `magnets` false (Torrent settings' "Leave magnet links to another program", #2669): .torrent
/// files only. Linux: MDM's entry is taken out of magnet links' handlers in the user's
/// `mimeapps.list` and listed under Removed Associations, so the desktop never picks it for
/// them even though its desktop entry says it can open them; true again undoes that. macOS:
/// Launch Services can't unset a default, only hand it to another app: MDM no longer makes
/// itself the default for magnet links, and the other program, chosen once (it asks at its
/// start, or Finder's Get Info), keeps them.
pub fn set_torrent_handlers(on: bool, magnets: bool) {
    #[cfg(not(target_os = "macos"))]
    if let Some(file) = mimeapps_file() {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let changed = mimeapps_magnets(&text, !magnets);
        if changed != text
            && let Err(e) = std::fs::write(&file, changed)
        {
            tracing::info!("torrents: mimeapps.list not written: {e}");
        }
    }
    if !on {
        return;
    }
    #[cfg(target_os = "macos")]
    open_events::make_default(magnets);
    #[cfg(not(target_os = "macos"))]
    {
        let mut types = vec!["application/x-bittorrent"];
        if magnets {
            types.insert(0, MAGNET_TYPE);
        }
        spawn(
            Command::new("xdg-mime")
                .args(["default", DESKTOP_ENTRY])
                .args(types),
        );
    }
}

/// Magnet links' MIME type, and the desktop entry the packages install.
#[cfg(not(target_os = "macos"))]
const MAGNET_TYPE: &str = "x-scheme-handler/magnet";
#[cfg(not(target_os = "macos"))]
const DESKTOP_ENTRY: &str = "misterdownloadmanager.desktop";

/// The user's `mimeapps.list` (`$XDG_CONFIG_HOME`, else `~/.config`), where xdg-mime writes.
#[cfg(not(target_os = "macos"))]
fn mimeapps_file() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|c| !c.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
    Some(config.join("mimeapps.list"))
}

/// #2669: `text` (a `mimeapps.list`) with MDM left out of magnet links' handlers (`leave`):
/// its entry gone from Default Applications and Added Associations, and listed under Removed
/// Associations (the specification's way to say an app's desktop entry must not be used for a
/// type it lists); `leave` false takes that Removed entry out again. Other apps' entries stay.
#[cfg(not(target_os = "macos"))]
fn mimeapps_magnets(text: &str, leave: bool) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut section = String::new();
    let mut removed_line = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            section = t.to_owned();
            out.push(line.to_owned());
            continue;
        }
        let entry = t.split_once('=').filter(|(k, _)| k.trim() == MAGNET_TYPE);
        let Some((_, apps)) = entry else {
            out.push(line.to_owned());
            continue;
        };
        let mut others: Vec<&str> = apps
            .split(';')
            .map(str::trim)
            .filter(|a| !a.is_empty() && *a != DESKTOP_ENTRY)
            .collect();
        match section.as_str() {
            "[Default Applications]" | "[Added Associations]" if leave => {}
            "[Removed Associations]" => {
                removed_line = true;
                if leave {
                    others.push(DESKTOP_ENTRY);
                }
            }
            _ => {
                out.push(line.to_owned());
                continue;
            }
        }
        if !others.is_empty() {
            out.push(format!("{MAGNET_TYPE}={};", others.join(";")));
        }
    }
    if leave && !removed_line {
        let entry = format!("{MAGNET_TYPE}={DESKTOP_ENTRY};");
        match out
            .iter()
            .position(|l| l.trim() == "[Removed Associations]")
        {
            Some(i) => out.insert(i + 1, entry),
            None => {
                if out.last().is_some_and(|l| !l.trim().is_empty()) {
                    out.push(String::new());
                }
                out.push("[Removed Associations]".to_owned());
                out.push(entry);
            }
        }
    }
    if out.is_empty() {
        return String::new();
    }
    out.join("\n") + "\n"
}

#[cfg(all(test, not(target_os = "macos")))]
mod magnet_tests {
    use super::mimeapps_magnets;

    /// #2669: left to another program, MDM leaves magnet links' Default and Added lines (other
    /// apps' entries stay) and is listed under Removed Associations; taken again, only that
    /// Removed entry goes. A file without any gets the section.
    #[test]
    fn magnet_links_leave_mdm_in_mimeapps_and_come_back() {
        let before = "[Default Applications]\nx-scheme-handler/magnet=misterdownloadmanager.desktop\ntext/html=firefox.desktop\n\n[Added Associations]\nx-scheme-handler/magnet=misterdownloadmanager.desktop;org.qbittorrent.qBittorrent.desktop;\n";
        let left = mimeapps_magnets(before, true);
        assert_eq!(
            left,
            "[Default Applications]\ntext/html=firefox.desktop\n\n[Added Associations]\nx-scheme-handler/magnet=org.qbittorrent.qBittorrent.desktop;\n\n[Removed Associations]\nx-scheme-handler/magnet=misterdownloadmanager.desktop;\n"
        );
        assert_eq!(mimeapps_magnets(&left, true), left, "twice: the same");
        let back = mimeapps_magnets(&left, false);
        assert_eq!(
            back,
            "[Default Applications]\ntext/html=firefox.desktop\n\n[Added Associations]\nx-scheme-handler/magnet=org.qbittorrent.qBittorrent.desktop;\n\n[Removed Associations]\n"
        );
        assert_eq!(
            mimeapps_magnets("", true),
            "[Removed Associations]\nx-scheme-handler/magnet=misterdownloadmanager.desktop;\n"
        );
        assert_eq!(mimeapps_magnets("", false), "");
    }
}

/// `win32::torrent_handler_is_ours`: is MDM what the desktop opens .torrent files with? Linux:
/// xdg-mime's default app for them is the packages' desktop entry; macOS: Launch Services'
/// default for the type is this app (`open_events::is_default`). Asked once, to settle Torrent
/// settings' switch (#1058).
pub fn torrent_handler_is_ours() -> bool {
    #[cfg(target_os = "macos")]
    return open_events::is_default();
    #[cfg(not(target_os = "macos"))]
    Command::new("xdg-mime")
        .args(["query", "default", "application/x-bittorrent"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "misterdownloadmanager.desktop")
}

/// `win32::assistive_technology_listening`: Linux's AT-SPI adapter answers a screen reader with
/// the first tree a frame produces (no placeholder to replace), and macOS has no such cheap
/// question; there, as on Windows, a window's tree is ready at once for any window read after
/// the first one (egui keeps AccessKit on from the first request).
pub fn assistive_technology_listening() -> bool {
    false
}

/// `win32::wheel_lines`: Linux and macOS have no such setting shared by every toolkit; three
/// rows a notch, as GTK, Qt and Windows' default do.
pub fn wheel_lines() -> Option<f32> {
    Some(3.0)
}

/// The desktop's light or dark preference on Linux: `Some(true)` dark, `Some(false)` light,
/// `None` when nothing says (then the window system's answer is used). X11 reports no theme to
/// winit at all, so without this "Dark Mode support" never turns dark there.
///
/// First the freedesktop portal (`org.freedesktop.appearance` `color-scheme`, which KDE, GNOME,
/// Cinnamon, COSMIC and the others set). When it has no Settings interface (XFCE's, MATE's and
/// older desktops' portals) or no preference, the desktop's theme settings decide
/// ([`theme_settings_dark`]). The first call starts a thread that reads the portal and follows
/// its changes (D-Bus can take seconds to answer, or start the portal), and the fallback's
/// watchers when it is needed; `ctx` is repainted when either changes.
#[cfg(target_os = "linux")]
pub fn desktop_dark(ctx: &egui::Context) -> Option<bool> {
    use std::sync::atomic::Ordering;
    static WATCH: std::sync::Once = std::sync::Once::new();
    WATCH.call_once(|| {
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("desktop-theme".into())
            .spawn(move || {
                let set = |v: &zbus::zvariant::Value| {
                    let scheme = match color_scheme(v) {
                        Some(1) => 1,
                        Some(2) => 2,
                        _ => 0,
                    };
                    if SCHEME.swap(scheme, Ordering::Relaxed) != scheme {
                        desktop_changed(&ctx);
                    }
                    // No preference: the theme settings may still say (GNOME's "default" with
                    // a dark GTK theme, a portal that answers 0 for every desktop).
                    if scheme == 0 {
                        watch_theme_settings(&ctx);
                    }
                };
                let watch = || -> zbus::Result<()> {
                    let conn = zbus::blocking::Connection::session()?;
                    let portal = zbus::blocking::Proxy::new(
                        &conn,
                        "org.freedesktop.portal.Desktop",
                        "/org/freedesktop/portal/desktop",
                        "org.freedesktop.portal.Settings",
                    )?;
                    let changes = portal.receive_signal("SettingChanged")?;
                    let key = ("org.freedesktop.appearance", "color-scheme");
                    // ReadOne since version 2 of the portal; Read (the value wrapped once more)
                    // before it.
                    let now: zbus::zvariant::OwnedValue = portal
                        .call("ReadOne", &key)
                        .or_else(|_| portal.call("Read", &key))?;
                    set(&now);
                    for change in changes {
                        let (namespace, name, value): (String, String, zbus::zvariant::OwnedValue) =
                            change.body().deserialize()?;
                        if (namespace.as_str(), name.as_str()) == key {
                            set(&value);
                        }
                    }
                    Ok(())
                };
                if let Err(e) = watch() {
                    tracing::info!("desktop theme: no answer from the portal ({e})");
                    SCHEME.store(0, Ordering::Relaxed);
                    watch_theme_settings(&ctx);
                }
            });
    });
    let known = |v: u8| match v {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    };
    known(SCHEME.load(Ordering::Relaxed)).or_else(|| known(SETTINGS.load(Ordering::Relaxed)))
}

/// How many times the desktop's light or dark, accent or contrast changed (the watchers here).
/// The app's theme check runs every 2 s; a change seen here runs it at once ([`desktop_changed`]),
/// so the window follows the desktop in the frame that the change wakes (#156).
#[cfg(target_os = "linux")]
static DESKTOP_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// See [`DESKTOP_GENERATION`].
#[cfg(target_os = "linux")]
pub fn desktop_generation() -> u64 {
    DESKTOP_GENERATION.load(std::sync::atomic::Ordering::Relaxed)
}

/// The desktop's look changed: counted, and a frame woken to show it.
#[cfg(target_os = "linux")]
fn desktop_changed(ctx: &egui::Context) {
    DESKTOP_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    ctx.request_repaint();
}

// The portal's answer and the theme settings' (0: not known, 1: dark, 2: light).
#[cfg(target_os = "linux")]
static SCHEME: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
#[cfg(target_os = "linux")]
static SETTINGS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// The running settings daemon's `Net/ThemeName` (XSETTINGS), kept by its watcher.
#[cfg(target_os = "linux")]
static XSETTINGS_THEME: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The desktop's dark or light from its theme settings, for when the portal can't say. In order:
/// - GNOME and its relatives: `org.gnome.desktop.interface color-scheme` (what the portal
///   would have answered), when it says prefer-dark or prefer-light;
/// - `GTK_THEME` (e.g. `Adwaita:dark`), which overrides everything for GTK programs;
/// - XSETTINGS `Net/ThemeName`: the GTK theme that the running settings daemon gives every
///   program (xfsettingsd, mate-, cinnamon- and gnome-settings-daemon, LXDE's, Budgie's);
/// - the desktop's own setting: XFCE's `xfconf` xsettings channel, MATE's and Cinnamon's
///   `gtk-theme`, GNOME's (Wayland without XWayland's daemon);
/// - GTK's `settings.ini` (window managers with no settings daemon);
/// - on a window manager's session (`window_manager_session`), GNOME's `gtk-theme` when it names
///   a dark theme: Hyprland's, sway's and the others' guides set it with `gsettings`, and a light
///   value there is only the key's default.
///
/// A theme is dark when a word of its name is "dark" (Adwaita-dark, Yaru-dark, Mint-Y-Dark-Aqua,
/// Greybird-dark, Breeze-Dark); not "Arc-Darker", whose views are light. Another desktop's
/// leftover settings are not read: GNOME's dconf keys stay after a switch to XFCE. A window
/// manager's session has no theme setting of its own, so GNOME's `color-scheme` and `gtk-theme`
/// are the ones its users set for GTK programs (#324).
#[cfg(target_os = "linux")]
fn theme_settings_dark() -> Option<(bool, &'static str)> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let is = |names: &[&str]| desktop.split(':').any(|d| names.contains(&d));
    let gnome = is(&[
        "gnome",
        "unity",
        "ubuntu",
        "budgie",
        "pantheon",
        "gnome-classic",
    ]);
    let window_manager = window_manager_session(&desktop);
    if (gnome || window_manager)
        && let Some(dark) =
            gsetting("org.gnome.desktop.interface", "color-scheme").and_then(|s| scheme_word(&s))
    {
        return Some((dark, "GNOME's color-scheme"));
    }
    if let Ok(theme) = std::env::var("GTK_THEME")
        && !theme.is_empty()
    {
        return Some((theme_name_dark(&theme), "GTK_THEME"));
    }
    if let Some(theme) = XSETTINGS_THEME
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
    {
        return Some((theme_name_dark(&theme), "XSETTINGS Net/ThemeName"));
    }
    let own = if is(&["xfce"]) {
        command_line("xfconf-query", &["-c", "xsettings", "-p", "/Net/ThemeName"])
    } else if is(&["mate"]) {
        gsetting("org.mate.interface", "gtk-theme")
    } else if is(&["x-cinnamon", "cinnamon"]) {
        gsetting("org.cinnamon.desktop.interface", "gtk-theme")
    } else if gnome {
        gsetting("org.gnome.desktop.interface", "gtk-theme")
    } else {
        None
    };
    if let Some(theme) = own {
        return Some((theme_name_dark(&theme), "the desktop's GTK theme"));
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    let settings_ini = config.and_then(|config| {
        ["gtk-4.0/settings.ini", "gtk-3.0/settings.ini"]
            .iter()
            .find_map(|f| gtk_settings_dark(&std::fs::read_to_string(config.join(f)).ok()?))
    });
    if let Some(dark) = settings_ini {
        return Some((dark, "GTK's settings.ini"));
    }
    // After settings.ini: a key's default ('Adwaita') says nothing here, only a dark name does.
    if window_manager
        && gsetting("org.gnome.desktop.interface", "gtk-theme").is_some_and(|t| theme_name_dark(&t))
    {
        return Some((true, "GNOME's gtk-theme"));
    }
    None
}

/// Is `desktop` (`XDG_CURRENT_DESKTOP`, lower case) a window manager's session rather than a
/// desktop with theme settings of its own (Hyprland, sway, i3, niri, an unset value)? There the
/// freedesktop portal is often missing its Settings part (no `xdg-desktop-portal-gtk`), so what
/// its users set for GTK programs, `gsettings set org.gnome.desktop.interface color-scheme`, is
/// the only theme setting there is (#324).
#[cfg(target_os = "linux")]
fn window_manager_session(desktop: &str) -> bool {
    const DESKTOPS: &[&str] = &[
        "gnome",
        "gnome-classic",
        "unity",
        "ubuntu",
        "budgie",
        "pantheon",
        "xfce",
        "mate",
        "x-cinnamon",
        "cinnamon",
        "kde",
        "plasma",
        "lxqt",
        "lxde",
        "cosmic",
        "deepin",
        "dde",
        "ukui",
    ];
    !desktop.split(':').any(|d| DESKTOPS.contains(&d))
}

/// One GSettings key's value, unquoted (`gsettings get`); None without gsettings or the schema.
#[cfg(target_os = "linux")]
fn gsetting(schema: &str, key: &str) -> Option<String> {
    command_line("gsettings", &["get", schema, key]).map(|s| s.trim_matches('\'').to_string())
}

/// A tool's first line of output, trimmed; None when it fails or prints nothing.
#[cfg(target_os = "linux")]
fn command_line(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()?
        .trim()
        .to_string();
    (out.status.success() && !line.is_empty()).then_some(line)
}

/// GNOME's `color-scheme`: prefer-dark or prefer-light; None for "default" (no preference).
// Linux only: the desktop theme fallback, and `xdgicons` (its INI reader) is built for Linux.
#[cfg(target_os = "linux")]
fn scheme_word(s: &str) -> Option<bool> {
    match s {
        "prefer-dark" => Some(true),
        "prefer-light" => Some(false),
        _ => None,
    }
}

/// Is a GTK theme's name a dark one? A word of it (split at anything but letters and digits)
/// is "dark", in any case: `Adwaita-dark`, `Adwaita:dark` (GTK_THEME's variant), `Mint-Y-Dark`.
// Linux only: the desktop theme fallback, and `xdgicons` (its INI reader) is built for Linux.
#[cfg(target_os = "linux")]
fn theme_name_dark(name: &str) -> bool {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| word.eq_ignore_ascii_case("dark"))
}

/// GTK's `settings.ini`: `gtk-application-prefer-dark-theme`, else the theme's name.
// Linux only: the desktop theme fallback, and `xdgicons` (its INI reader) is built for Linux.
#[cfg(target_os = "linux")]
fn gtk_settings_dark(text: &str) -> Option<bool> {
    use crate::xdgicons::ini_value;
    let prefer = ini_value(text, "Settings", "gtk-application-prefer-dark-theme");
    if let Some(p) = prefer.as_deref()
        && matches!(p, "1" | "true")
    {
        return Some(true);
    }
    ini_value(text, "Settings", "gtk-theme-name").map(|name| theme_name_dark(&name))
}

/// Starts the theme settings' watchers (once): they read [`theme_settings_dark`] now and again
/// whenever the settings daemon's XSETTINGS or a dconf key of the desktop's interface changes.
#[cfg(target_os = "linux")]
fn watch_theme_settings(ctx: &egui::Context) {
    static WATCH: std::sync::Once = std::sync::Once::new();
    WATCH.call_once(|| {
        let refresh = {
            let ctx = ctx.clone();
            move || {
                use std::sync::atomic::Ordering;
                let found = theme_settings_dark();
                let v = match found {
                    Some((true, _)) => 1,
                    Some((false, _)) => 2,
                    None => 0,
                };
                if SETTINGS.swap(v, Ordering::Relaxed) != v {
                    match found {
                        Some((dark, from)) => tracing::info!(
                            "desktop theme: {} from {from}",
                            if dark { "dark" } else { "light" }
                        ),
                        None => tracing::info!("desktop theme: no setting says"),
                    }
                    desktop_changed(&ctx);
                }
            }
        };
        let x = refresh.clone();
        let _ = std::thread::Builder::new()
            .name("desktop-theme-x".into())
            .spawn(move || {
                if let Err(e) = watch_xsettings(&x) {
                    tracing::info!("desktop theme: no XSETTINGS ({e})");
                }
                // Read once without it (Wayland, no X server).
                x();
            });
        let _ = std::thread::Builder::new()
            .name("desktop-theme-dconf".into())
            .spawn(move || {
                if let Err(e) = watch_dconf(&refresh) {
                    tracing::info!("desktop theme: no dconf changes ({e})");
                }
            });
    });
}

/// Follows the XSETTINGS manager's `_XSETTINGS_SETTINGS` (the settings daemon of an X11
/// session, XWayland's in a Wayland one): keeps `Net/ThemeName` in [`XSETTINGS_THEME`] and calls
/// `changed` after each read, also when the daemon ends or another takes over.
#[cfg(target_os = "linux")]
fn watch_xsettings(changed: &dyn Fn()) -> Result<(), Box<dyn std::error::Error>> {
    use x11rb::connection::Connection;
    use x11rb::protocol::Event;
    use x11rb::protocol::xproto::{AtomEnum, ChangeWindowAttributesAux, ConnectionExt, EventMask};
    let (conn, screen) = x11rb::rust_connection::RustConnection::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let atom = |name: &str| -> Result<u32, Box<dyn std::error::Error>> {
        Ok(conn.intern_atom(false, name.as_bytes())?.reply()?.atom)
    };
    let selection = atom(&format!("_XSETTINGS_S{screen}"))?;
    let settings = atom("_XSETTINGS_SETTINGS")?;
    let manager = atom("MANAGER")?;
    // A new manager announces itself on the root window (MANAGER client message).
    conn.change_window_attributes(
        root,
        &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
    )?
    .check()?;
    loop {
        let owner = conn.get_selection_owner(selection)?.reply()?.owner;
        let mut theme = None;
        if owner != x11rb::NONE {
            // The owner may be gone already: then no theme, and its end or the next manager
            // brings us back here.
            let watched = conn
                .change_window_attributes(
                    owner,
                    &ChangeWindowAttributesAux::new()
                        .event_mask(EventMask::PROPERTY_CHANGE | EventMask::STRUCTURE_NOTIFY),
                )?
                .check();
            if watched.is_ok()
                && let Ok(reply) = conn
                    .get_property(false, owner, settings, AtomEnum::ANY, 0, u32::MAX / 4)?
                    .reply()
            {
                theme = xsettings_string(&reply.value, "Net/ThemeName");
            }
        }
        *XSETTINGS_THEME.lock().unwrap_or_else(|e| e.into_inner()) = theme;
        changed();
        // Until the settings change, the daemon ends or a new one starts.
        loop {
            match conn.wait_for_event()? {
                Event::PropertyNotify(e) if e.window == owner && e.atom == settings => break,
                Event::DestroyNotify(e) if e.window == owner => break,
                Event::ClientMessage(e) if e.type_ == manager => break,
                _ => {}
            }
        }
    }
}

/// Calls `changed` whenever dconf writes a key of a desktop's interface settings (GNOME's,
/// MATE's, Cinnamon's color-scheme or gtk-theme): dconf's writer announces every change on the
/// session bus.
#[cfg(target_os = "linux")]
fn watch_dconf(changed: &dyn Fn()) -> zbus::Result<()> {
    let conn = zbus::blocking::Connection::session()?;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("ca.desrt.dconf.Writer")?
        .member("Notify")?
        .build();
    for message in zbus::blocking::MessageIterator::for_match_rule(rule, &conn, None)? {
        let message = message?;
        let Ok((prefix, keys, _tag)) = message
            .body()
            .deserialize::<(String, Vec<String>, String)>()
        else {
            continue;
        };
        let interface = |path: &str| {
            [
                "/org/gnome/desktop/interface/",
                "/org/mate/desktop/interface/",
                "/org/cinnamon/desktop/interface/",
            ]
            .iter()
            .any(|dir| path.starts_with(dir) || dir.starts_with(path))
        };
        let touched = if keys.is_empty() {
            interface(&prefix)
        } else {
            keys.iter().any(|k| interface(&format!("{prefix}{k}")))
        };
        if touched {
            changed();
        }
    }
    Ok(())
}

/// A string setting from an XSETTINGS property (the freedesktop XSETTINGS format: a byte-order
/// byte, the serial, the number of settings, then each one's type, name, serial and value, all
/// padded to 4 bytes). None when it isn't there, isn't a string, or the data is cut short.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn xsettings_string(data: &[u8], key: &str) -> Option<String> {
    let big = *data.first()? == 1;
    let u16_at = |at: usize| -> Option<usize> {
        let b: [u8; 2] = data.get(at..at + 2)?.try_into().ok()?;
        Some(if big {
            u16::from_be_bytes(b)
        } else {
            u16::from_le_bytes(b)
        } as usize)
    };
    let u32_at = |at: usize| -> Option<usize> {
        let b: [u8; 4] = data.get(at..at + 4)?.try_into().ok()?;
        Some(if big {
            u32::from_be_bytes(b)
        } else {
            u32::from_le_bytes(b)
        } as usize)
    };
    let pad = |n: usize| n.div_ceil(4) * 4;
    let count = u32_at(8)?;
    let mut at = 12;
    for _ in 0..count {
        let kind = *data.get(at)?;
        let name_len = u16_at(at + 2)?;
        let name = data.get(at + 4..at + 4 + name_len)?;
        at += 4 + pad(name_len) + 4; // the name, then its last-change serial
        match kind {
            0 => at += 4, // an integer
            1 => {
                let len = u32_at(at)?;
                let value = data.get(at + 4..at + 4 + len)?;
                if name == key.as_bytes() {
                    return Some(String::from_utf8_lossy(value).into_owned());
                }
                at += 4 + pad(len);
            }
            2 => at += 8, // a colour: four 16-bit parts
            _ => return None,
        }
    }
    None
}

/// The desktop's accent colour and whether it asks for higher contrast (the freedesktop portal's
/// `accent-color` and `contrast`, GNOME 47+, KDE Plasma), read on a thread of their own that
/// follows their changes; `ctx` is repainted when one changes. None / false until the portal
/// answers, or when it has neither.
#[cfg(target_os = "linux")]
fn desktop_look(ctx: &egui::Context) -> (Option<egui::Color32>, bool) {
    use std::sync::Mutex;
    static LOOK: Mutex<(Option<egui::Color32>, bool)> = Mutex::new((None, false));
    static WATCH: std::sync::Once = std::sync::Once::new();
    WATCH.call_once(|| {
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("desktop-look".into())
            .spawn(move || {
                let set = |name: &str, v: &zbus::zvariant::Value| {
                    let mut look = LOOK.lock().unwrap_or_else(|e| e.into_inner());
                    let before = *look;
                    match name {
                        "accent-color" => look.0 = accent_color(v),
                        "contrast" => look.1 = color_scheme(v) == Some(1),
                        _ => {}
                    }
                    if *look != before {
                        desktop_changed(&ctx);
                    }
                };
                let watch = || -> zbus::Result<()> {
                    let conn = zbus::blocking::Connection::session()?;
                    let portal = zbus::blocking::Proxy::new(
                        &conn,
                        "org.freedesktop.portal.Desktop",
                        "/org/freedesktop/portal/desktop",
                        "org.freedesktop.portal.Settings",
                    )?;
                    let changes = portal.receive_signal("SettingChanged")?;
                    for name in ["accent-color", "contrast"] {
                        let key = ("org.freedesktop.appearance", name);
                        let now: zbus::Result<zbus::zvariant::OwnedValue> = portal
                            .call("ReadOne", &key)
                            .or_else(|_| portal.call("Read", &key));
                        if let Ok(now) = now {
                            set(name, &now);
                        }
                    }
                    for change in changes {
                        let (namespace, name, value): (String, String, zbus::zvariant::OwnedValue) =
                            change.body().deserialize()?;
                        if namespace == "org.freedesktop.appearance" {
                            set(&name, &value);
                        }
                    }
                    Ok(())
                };
                if let Err(e) = watch() {
                    tracing::info!("desktop accent: no answer from the portal ({e})");
                }
            });
    });
    *LOOK.lock().unwrap_or_else(|e| e.into_inner())
}

/// The desktop's accent colour (the Native theme's), if it has one.
#[cfg(target_os = "linux")]
pub fn desktop_accent(ctx: &egui::Context) -> Option<egui::Color32> {
    desktop_look(ctx).0
}

/// The desktop asks for higher contrast.
#[cfg(target_os = "linux")]
pub fn desktop_contrast(ctx: &egui::Context) -> bool {
    desktop_look(ctx).1
}

/// The portal's `accent-color`: sRGB, each part from 0 to 1, unwrapped from `Read`'s variants;
/// a part out of range means none is set.
#[cfg(target_os = "linux")]
fn accent_color(v: &zbus::zvariant::Value) -> Option<egui::Color32> {
    use zbus::zvariant::Value;
    match v {
        Value::Value(inner) => accent_color(inner),
        Value::Structure(s) => {
            let parts: Vec<f64> = s
                .fields()
                .iter()
                .filter_map(|f| match f {
                    Value::F64(x) => Some(*x),
                    _ => None,
                })
                .collect();
            accent_parts(&parts)
        }
        _ => None,
    }
}

/// Three parts from 0 to 1 as a colour; None for anything else.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn accent_parts(parts: &[f64]) -> Option<egui::Color32> {
    if parts.len() != 3 || parts.iter().any(|p| !(0.0..=1.0).contains(p)) {
        return None;
    }
    let b = |p: f64| (p * 255.0).round() as u8;
    Some(egui::Color32::from_rgb(
        b(parts[0]),
        b(parts[1]),
        b(parts[2]),
    ))
}

/// macOS's accent colour (System Settings → Appearance), from `defaults read -g
/// AppleAccentColor`: -1 graphite, 0 red, 1 orange, 2 yellow, 3 green, 4 blue, 5 purple, 6 pink;
/// no value is the default (multicolour: blue). Mapped to Apple's published system colours.
///
/// The Native theme asks every 2 s, from the window's thread, so `defaults` runs on a thread of
/// its own (#222, crate::launch::Asked) and this answers what it said last, one check late; only
/// the first answer is waited for, at most half a second, so Native starts in the right colour.
#[cfg(target_os = "macos")]
pub fn mac_accent() -> Option<egui::Color32> {
    use std::time::Duration;
    /// What `defaults` said last (None inside: it couldn't be asked).
    static SAID: std::sync::LazyLock<crate::launch::Asked<(), Option<egui::Color32>>> =
        std::sync::LazyLock::new(Default::default);
    SAID.get(
        &(),
        Duration::ZERO,
        Duration::from_millis(500),
        None,
        |_| {
            let out = crate::launch::output_within(
                Command::new("defaults").args(["read", "-g", "AppleAccentColor"]),
                Duration::from_secs(2),
            );
            out.map(|out| {
                let n = String::from_utf8_lossy(&out.stdout)
                    .trim()
                    .parse::<i32>()
                    .ok();
                mac_accent_color(n)
            })
        },
    )
    .flatten()
}

/// AppleAccentColor's number (None: not set) as the colour it stands for.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn mac_accent_color(n: Option<i32>) -> egui::Color32 {
    let rgb = egui::Color32::from_rgb;
    match n {
        Some(-1) => rgb(0x8c, 0x8c, 0x8c),
        Some(0) => rgb(0xff, 0x3b, 0x30),
        Some(1) => rgb(0xff, 0x95, 0x00),
        Some(2) => rgb(0xff, 0xcc, 0x00),
        Some(3) => rgb(0x28, 0xcd, 0x41),
        Some(5) => rgb(0xaf, 0x52, 0xde),
        Some(6) => rgb(0xff, 0x2d, 0x55),
        _ => rgb(0x00, 0x7a, 0xff),
    }
}

/// The portal's `color-scheme` number (0 no preference, 1 dark, 2 light), unwrapped from the
/// variants `Read` adds around it.
#[cfg(target_os = "linux")]
fn color_scheme(v: &zbus::zvariant::Value) -> Option<u32> {
    match v {
        zbus::zvariant::Value::U32(n) => Some(*n),
        zbus::zvariant::Value::Value(inner) => color_scheme(inner),
        _ => None,
    }
}

/// Linux: a library winit loads when the window opens (not linked: the program starts without
/// it, and the window then can't open), with its package in each family of distributions.
#[cfg(target_os = "linux")]
#[derive(Debug, PartialEq, Eq)]
pub struct WindowLib {
    /// The names winit's loaders try, the usual one first.
    pub names: &'static [&'static str],
    /// Its package on Debian and Ubuntu, Fedora (and RHEL), openSUSE, Arch, Alpine.
    packages: [&'static str; 5],
}

#[cfg(target_os = "linux")]
const XKBCOMMON: WindowLib = WindowLib {
    names: &["libxkbcommon.so.0", "libxkbcommon.so"],
    packages: [
        "libxkbcommon0",
        "libxkbcommon",
        "libxkbcommon0",
        "libxkbcommon",
        "libxkbcommon",
    ],
};

/// What an X11 window (or XWayland's) needs: the keyboard (xkbcommon-dl) and Xlib's parts
/// (x11-dl), as winit opens them.
#[cfg(target_os = "linux")]
const X11_LIBS: &[WindowLib] = &[
    WindowLib {
        names: &["libxkbcommon-x11.so.0", "libxkbcommon-x11.so"],
        packages: [
            "libxkbcommon-x11-0",
            "libxkbcommon-x11",
            "libxkbcommon-x11-0",
            "libxkbcommon-x11",
            "libxkbcommon",
        ],
    },
    XKBCOMMON,
    WindowLib {
        names: &["libX11.so.6", "libX11.so"],
        packages: ["libx11-6", "libX11", "libX11-6", "libx11", "libx11"],
    },
    WindowLib {
        names: &["libX11-xcb.so.1", "libX11-xcb.so"],
        packages: [
            "libx11-xcb1",
            "libX11-xcb",
            "libX11-xcb1",
            "libx11",
            "libx11",
        ],
    },
    WindowLib {
        names: &["libXcursor.so.1", "libXcursor.so"],
        packages: [
            "libxcursor1",
            "libXcursor",
            "libXcursor1",
            "libxcursor",
            "libxcursor",
        ],
    },
    WindowLib {
        names: &["libXi.so.6", "libXi.so"],
        packages: ["libxi6", "libXi", "libXi6", "libxi", "libxi"],
    },
];

/// What a Wayland window needs: the keyboard, and Wayland's client library (winit loads it).
#[cfg(target_os = "linux")]
const WAYLAND_LIBS: &[WindowLib] = &[
    XKBCOMMON,
    WindowLib {
        names: &["libwayland-client.so.0", "libwayland-client.so"],
        packages: [
            "libwayland-client0",
            "libwayland-client",
            "libwayland-client0",
            "wayland",
            "wayland-libs-client",
        ],
    },
];

/// Linux: the display system MDM's windows use, decided once (`window_system`), and what the
/// system lacks for it.
#[cfg(target_os = "linux")]
#[derive(Debug, Default, PartialEq, Eq)]
pub struct WindowSystem {
    /// Wayland's windows, not X11's (or XWayland's).
    pub wayland: bool,
    /// X11's windows in a Wayland session (XWayland): chosen there (winit is told so), or the only
    /// display MDM was given, whose server is XWayland (`on_xwayland_server`).
    x11_over_wayland: bool,
    /// X11 was MDM's choice, but these are missing: Wayland's windows instead.
    pub x11_missing: Vec<&'static WindowLib>,
    /// The chosen system lacks these: no window can open (#265).
    pub missing: Vec<&'static WindowLib>,
    /// A Wayland session that runs XWayland too: View → Window system offers the choice (#624).
    pub both: bool,
    /// What decided it, for the log.
    pub why: &'static str,
}

/// Who chose the window system for this start, strongest first (#624): `MDM_WAYLAND=1` or `0`,
/// else View → Window system (saved, so every way MDM starts agrees: its menu entry, the
/// browser's helper, the session's autostart), else MDM itself (`Pick::Auto`).
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Wayland(&'static str),
    X11(&'static str),
    Auto,
}

#[cfg(target_os = "linux")]
impl Pick {
    /// From `MDM_WAYLAND`'s value and the saved choice.
    pub fn of(
        env: Option<&std::ffi::OsStr>,
        saved: Option<crate::settings::WindowSystemPick>,
    ) -> Pick {
        use crate::settings::WindowSystemPick as Saved;
        match env.and_then(|v| v.to_str()).map(str::trim) {
            Some("1") => return Pick::Wayland("MDM_WAYLAND=1"),
            Some("0") => return Pick::X11("MDM_WAYLAND=0"),
            _ => {}
        }
        match saved {
            Some(Saved::Wayland) => Pick::Wayland("View → Window system"),
            Some(Saved::X11) => Pick::X11("View → Window system"),
            None => Pick::Auto,
        }
    }
}

/// How X11's windows would look in this Wayland session, for MDM's own choice (#624).
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum X11Fit {
    /// The desktop looks after X11 programs: a settings daemon tells them its scale and fonts
    /// (GNOME, KDE Plasma: XSETTINGS).
    CaredFor,
    /// Nothing does, but no screen is scaled: X11's windows are drawn as they are.
    Unscaled,
    /// Nothing does, and a screen is scaled: the compositor scales X11's windows up (blurry), or
    /// leaves them at a fraction of the size (Hyprland's `force_zero_scaling`).
    Scaled,
}

/// The windows' system. In a Wayland session that runs XWayland too, `pick` decides; MDM's own
/// choice (`Pick::Auto`) is X11 unless X11's windows would be scaled (`x11_fit`, #624):
///
/// - X11 (XWayland) lets MDM place its menus and drop lists, windows of their own, under what
///   was clicked (#50; override-redirect: exactly there on tiling compositors too, #267), and
///   hide its window in the notification area. Wayland lets no program place or hide its
///   windows, and winit 0.30 has no popup windows (xdg_popup) there: a menu opens where the
///   compositor puts new windows (labwc and sway: the middle of the screen).
/// - An X11 program is drawn at the screen's scale only when the desktop tells it that scale:
///   GNOME and KDE Plasma run a settings daemon for XWayland (XSETTINGS). wlroots compositors
///   (labwc, Hyprland, sway, …) run none: on a scaled screen they scale X11's windows up,
///   blurry (Hyprland, #624), and Wayland's own windows are right. At scale 1 X11's are right
///   too, and keep their menus in place.
///
/// Without the libraries X11's windows need, Wayland's when there is one (#265). `loads`:
/// whether a library can be loaded. `x11_fit` is only asked when it decides.
#[cfg(target_os = "linux")]
fn choose_window_system(
    wayland_session: bool,
    x11_session: bool,
    pick: Pick,
    x11_fit: impl FnOnce() -> X11Fit,
    loads: impl Fn(&WindowLib) -> bool,
) -> WindowSystem {
    let lacking = |libs: &'static [WindowLib]| libs.iter().filter(|l| !loads(l)).collect();
    let mut ws = WindowSystem {
        both: wayland_session && x11_session,
        ..Default::default()
    };
    let (keep_wayland, why) = match pick {
        _ if !ws.both => (wayland_session, "the session's only one"),
        Pick::Wayland(why) => (true, why),
        Pick::X11(why) => (false, why),
        Pick::Auto => match x11_fit() {
            X11Fit::CaredFor => (false, "automatic: the desktop looks after X11 programs"),
            X11Fit::Unscaled => (false, "automatic: no screen is scaled"),
            X11Fit::Scaled => (
                true,
                "automatic: a screen is scaled and nothing tells X11 programs (no XSETTINGS)",
            ),
        },
    };
    ws.why = why;
    if x11_session && !(wayland_session && keep_wayland) {
        ws.missing = lacking(X11_LIBS);
        if ws.missing.is_empty() {
            ws.x11_over_wayland = wayland_session;
            return ws;
        }
        if !wayland_session {
            return ws;
        }
        ws.x11_missing = std::mem::take(&mut ws.missing);
        ws.why = "X11's libraries are missing";
    }
    if wayland_session {
        ws.wayland = true;
        ws.missing = lacking(WAYLAND_LIBS);
    }
    ws
}

/// `ws`, an X11 session's, as XWayland's when its X server is XWayland (`xwayland`, asked only
/// then): a program started without `WAYLAND_DISPLAY` in a Wayland session (Hyprland's apps
/// started from an environment that lacks it) sees an X11 session only. Its windows are
/// XWayland's all the same, and are paced as such (renderer.rs `Swaps::NoneWait`): taken for
/// Xorg's, the main window's swaps waited for the screen's refresh, which XWayland gives a window
/// the compositor isn't showing (on another workspace, in a special one) only by a timer about a
/// second long; and every dialog is drawn in the main window's pass, so a click in Download File
/// Info or Download complete showed its effect one to two seconds later.
#[cfg(target_os = "linux")]
fn on_xwayland_server(mut ws: WindowSystem, xwayland: impl FnOnce() -> bool) -> WindowSystem {
    if !ws.wayland && !ws.x11_over_wayland && ws.missing.is_empty() && !ws.both && xwayland() {
        ws.x11_over_wayland = true;
        ws.why = "the session's only one, on XWayland: no Wayland display given";
    }
    ws
}

/// Whether the X server is XWayland: it has the XWAYLAND extension (XWayland 23.1 and later;
/// an older one is taken for Xorg, as before).
#[cfg(target_os = "linux")]
fn xwayland_server() -> Result<bool, Box<dyn std::error::Error>> {
    use x11rb::protocol::xproto::ConnectionExt;
    let (conn, _) = x11rb::rust_connection::RustConnection::connect(None)?;
    Ok(conn.query_extension(b"XWAYLAND")?.reply()?.present)
}

/// View → Window system's saved choice, given before the first window opens.
#[cfg(target_os = "linux")]
static SAVED_PICK: std::sync::OnceLock<Option<crate::settings::WindowSystemPick>> =
    std::sync::OnceLock::new();

/// Linux: View → Window system's saved choice (#624), for [`window_system`]: lib.rs gives it
/// once the settings are read, before the first window opens.
#[cfg(target_os = "linux")]
pub fn set_window_system_pick(saved: Option<crate::settings::WindowSystemPick>) {
    let _ = SAVED_PICK.set(saved);
}

/// Linux: the display system MDM's windows use (see `choose_window_system`), decided at the
/// first question, and said in the log.
#[cfg(target_os = "linux")]
pub fn window_system() -> &'static WindowSystem {
    static CHOSEN: std::sync::OnceLock<WindowSystem> = std::sync::OnceLock::new();
    CHOSEN.get_or_init(|| {
        let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
        if SAVED_PICK.get().is_none() {
            tracing::warn!("windows: chosen before the settings were read (View → Window system)");
        }
        let pick = Pick::of(
            std::env::var_os("MDM_WAYLAND").as_deref(),
            SAVED_PICK.get().copied().flatten(),
        );
        let ws = on_xwayland_server(
            choose_window_system(
                set("WAYLAND_DISPLAY"),
                set("DISPLAY"),
                pick,
                x11_fit,
                |lib| lib.names.iter().any(|n| loads(n)),
            ),
            || xwayland_server().unwrap_or(false),
        );
        let system = match (ws.wayland, ws.x11_over_wayland) {
            (true, _) => "Wayland",
            (false, true) => "X11 (XWayland)",
            (false, false) => "X11",
        };
        tracing::info!("windows: {system} ({})", ws.why);
        ws
    })
}

/// Whether no program can run from `dir` because its drive is mounted `noexec` (selfcheck.rs, the
/// helpers' folder, #2544): then yt-dlp and ffmpeg downloaded there don't start. None when the
/// system can't tell.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[allow(unsafe_code)]
pub fn mounted_noexec(dir: &std::path::Path) -> Option<bool> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    #[cfg(target_os = "linux")]
    {
        // SAFETY: a plain C struct, all zeros a valid value; statvfs fills it for the
        // NUL-terminated path and reads nothing else.
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(path.as_ptr(), &mut st) } != 0 {
            return None;
        }
        Some(st.f_flag & libc::ST_NOEXEC != 0)
    }
    #[cfg(target_os = "macos")]
    {
        // SAFETY: as above, with statfs (macOS's statvfs has no noexec flag).
        let mut st: libc::statfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statfs(path.as_ptr(), &mut st) } != 0 {
            return None;
        }
        Some(st.f_flags & libc::MNT_NOEXEC as u32 != 0)
    }
}

/// `--self-check` (selfcheck.rs, #2544): the libraries the window system MDM would choose here
/// lacks (each by its usual name), as [`window_system`] decides, but connecting to no display and
/// without View → Window system's saved choice (the settings aren't read): `MDM_WAYLAND`, else X11
/// where both are there, Wayland's when X11's libraries are missing. None without a display
/// session (a server: `--headless` needs no window).
#[cfg(target_os = "linux")]
pub fn window_libraries_missing() -> Option<Vec<&'static str>> {
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    let (wayland, x11) = (set("WAYLAND_DISPLAY"), set("DISPLAY"));
    if !wayland && !x11 {
        return None;
    }
    let ws = choose_window_system(
        wayland,
        x11,
        Pick::of(std::env::var_os("MDM_WAYLAND").as_deref(), None),
        || X11Fit::Unscaled,
        |lib| lib.names.iter().any(|n| loads(n)),
    );
    Some(ws.missing.iter().map(|l| l.names[0]).collect())
}

/// How X11's windows would look here (#624): looked after by the desktop (a settings daemon owns
/// XSETTINGS on the X server, or the desktop is one that starts one with XWayland,
/// `desktop_looks_after_x11`), else scaled when a Wayland screen has a scale above 1
/// (`wayland_scaled`; unknown: as at scale 1, MDM's choice until now).
#[cfg(target_os = "linux")]
fn x11_fit() -> X11Fit {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    if desktop_looks_after_x11(&desktop) || xsettings_owned().unwrap_or(false) {
        return X11Fit::CaredFor;
    }
    match wayland_scaled() {
        Ok(true) => X11Fit::Scaled,
        Ok(false) => X11Fit::Unscaled,
        Err(e) => {
            tracing::info!("windows: the screens' scale is unknown ({e})");
            X11Fit::Unscaled
        }
    }
}

/// Whether a screen of the Wayland session has a scale above 1, as the compositor tells its
/// programs (`wl_output`'s scale: a fractional scale such as 1.25 is told rounded up, 2).
#[cfg(target_os = "linux")]
fn wayland_scaled() -> Result<bool, Box<dyn std::error::Error>> {
    use wayland_client::protocol::{wl_output, wl_registry};
    use wayland_client::{Connection, Dispatch, QueueHandle};
    #[derive(Default)]
    struct Outputs {
        scales: Vec<i32>,
    }
    impl Dispatch<wl_registry::WlRegistry, ()> for Outputs {
        fn event(
            _: &mut Self,
            registry: &wl_registry::WlRegistry,
            event: wl_registry::Event,
            _: &(),
            _: &Connection,
            qh: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global {
                name,
                interface,
                version,
            } = event
                && interface == "wl_output"
                && version >= 2
            {
                registry.bind::<wl_output::WlOutput, _, _>(name, 2, qh, ());
            }
        }
    }
    impl Dispatch<wl_output::WlOutput, ()> for Outputs {
        fn event(
            state: &mut Self,
            _: &wl_output::WlOutput,
            event: wl_output::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            if let wl_output::Event::Scale { factor } = event {
                state.scales.push(factor);
            }
        }
    }
    let conn = Connection::connect_to_env()?;
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    conn.display().get_registry(&qh, ());
    let mut outputs = Outputs::default();
    // The globals, then each screen's own events.
    queue.roundtrip(&mut outputs)?;
    queue.roundtrip(&mut outputs)?;
    Ok(outputs.scales.iter().any(|s| *s > 1))
}

/// The desktops (`XDG_CURRENT_DESKTOP`, a `:`-separated list) whose Wayland session starts a
/// settings daemon for XWayland's programs: GNOME (Ubuntu's too: `ubuntu:GNOME`) starts
/// gsd-xsettings with XWayland, which it starts at the first X11 program (so its XSETTINGS may
/// come a moment after that program asks), KDE Plasma xsettingsd.
#[cfg(target_os = "linux")]
fn desktop_looks_after_x11(desktop: &str) -> bool {
    desktop.split(':').any(|d| {
        ["GNOME", "KDE"]
            .iter()
            .any(|known| d.trim().eq_ignore_ascii_case(known))
    })
}

/// Whether a settings daemon owns the X server's XSETTINGS.
#[cfg(target_os = "linux")]
fn xsettings_owned() -> Result<bool, Box<dyn std::error::Error>> {
    use x11rb::protocol::xproto::ConnectionExt;
    let (conn, screen) = x11rb::rust_connection::RustConnection::connect(None)?;
    let name = format!("_XSETTINGS_S{screen}");
    let atom = conn.intern_atom(false, name.as_bytes())?.reply()?.atom;
    Ok(conn.get_selection_owner(atom)?.reply()?.owner != x11rb::NONE)
}

/// Whether the library `name` can be loaded, as winit's loaders would load it (and unloaded
/// again at once).
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
fn loads(name: &str) -> bool {
    let Ok(name) = std::ffi::CString::new(name) else {
        return false;
    };
    // SAFETY: a NUL-terminated name; the handle, when there is one, is closed right after and
    // nothing of the library is used.
    let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
    if handle.is_null() {
        return false;
    }
    // SAFETY: the handle dlopen just gave.
    unsafe { libc::dlclose(handle) };
    true
}

/// The hook for `NativeOptions::event_loop_builder` that opens the windows where
/// `window_system` chose; None: winit's own choice (the same).
#[cfg(target_os = "linux")]
pub fn event_loop_hook() -> Option<eframe::EventLoopBuilderHook> {
    let ws = window_system();
    if ws.x11_over_wayland {
        Some(Box::new(|b| {
            use winit::platform::x11::EventLoopBuilderExtX11;
            b.with_x11();
        }))
    } else if ws.wayland {
        Some(Box::new(|b| {
            use winit::platform::wayland::EventLoopBuilderExtWayland;
            b.with_wayland();
        }))
    } else {
        None
    }
}

/// Linux: MDM's windows are Wayland's (not X11's or XWayland's), as `window_system` decided.
#[cfg(target_os = "linux")]
pub fn on_wayland() -> bool {
    window_system().wayland
}

/// Linux: whether the main window can be hidden, with the notification area's icon as the way
/// back. X11's always. A Wayland window is taken off the screen (unmapped) and mapped again as a
/// new one; a desktop with a dock or a taskbar minimizes it there instead, as before. Hyprland,
/// sway and other window managers have nowhere to minimize to and ignore it: the window stayed on
/// the screen (#3615).
#[cfg(target_os = "linux")]
pub fn can_hide_main_window() -> bool {
    !on_wayland() || !desktop_has_taskbar()
}

/// Linux: whether the desktop has a dock or a taskbar of its own ([`has_taskbar`]). A window
/// manager on its own (Hyprland, sway, niri, river) has none; Wayland has no request that tells.
#[cfg(target_os = "linux")]
pub fn desktop_has_taskbar() -> bool {
    has_taskbar(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default())
}

/// [`desktop_has_taskbar`] of `desktop` (`XDG_CURRENT_DESKTOP`, a `:`-separated list).
#[cfg(target_os = "linux")]
fn has_taskbar(desktop: &str) -> bool {
    desktop.split(':').any(|d| {
        [
            "GNOME",
            "KDE",
            "XFCE",
            "Cinnamon",
            "X-Cinnamon",
            "COSMIC",
            "LXQt",
            "LXDE",
            "MATE",
            "Budgie",
            "Pantheon",
            "Unity",
            "Deepin",
            "DDE",
        ]
        .iter()
        .any(|known| d.trim().eq_ignore_ascii_case(known))
    })
}

/// Linux: MDM's windows are X11's in a Wayland session (XWayland), its default there.
#[cfg(target_os = "linux")]
pub fn on_xwayland() -> bool {
    window_system().x11_over_wayland
}

/// Linux, X11 and XWayland: the main window's X11 id, for [`withdraw_main_window`]; 0 until it is
/// known, and on Wayland.
#[cfg(target_os = "linux")]
static MAIN_X11_WINDOW: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Linux: the main window, as eframe made it (`win32::set_main_window`'s counterpart).
#[cfg(target_os = "linux")]
pub fn set_main_window(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let id = match cc.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xlib(h)) => u32::try_from(h.window).unwrap_or(0),
        Ok(RawWindowHandle::Xcb(h)) => h.window.get(),
        _ => 0,
    };
    MAIN_X11_WINDOW.store(id, std::sync::atomic::Ordering::Relaxed);
    // What a theme's drawn chrome may do here (theme API step 8), probed before the first frame.
    csd::start(&cc.egui_ctx);
    // Opened now, before the first frame: from then on the window's thread makes no file call
    // (#1292), and a connection reads its authority file.
    if id != 0 && !on_wayland() {
        match FrameReader::open() {
            Ok(r) => *FRAME_READER.lock().unwrap_or_else(|e| e.into_inner()) = Some(r),
            Err(e) => tracing::debug!("the main window's frame can't be read: {e}"),
        }
    }
}

/// Linux, X11 and XWayland: what [`main_window_frame`] reads with, opened with the main window.
#[cfg(target_os = "linux")]
static FRAME_READER: std::sync::Mutex<Option<FrameReader>> = std::sync::Mutex::new(None);

#[cfg(target_os = "linux")]
struct FrameReader {
    conn: x11rb::rust_connection::RustConnection,
    root: u32,
    extents: u32,
}

#[cfg(target_os = "linux")]
impl FrameReader {
    fn open() -> Result<Self, Box<dyn std::error::Error>> {
        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::ConnectionExt;
        let (conn, screen) = x11rb::rust_connection::RustConnection::connect(None)?;
        let root = conn.setup().roots.get(screen).ok_or("no such screen")?.root;
        let extents = conn
            .intern_atom(false, b"_NET_FRAME_EXTENTS")?
            .reply()?
            .atom;
        Ok(Self {
            conn,
            root,
            extents,
        })
    }

    fn frame(&self, window: u32) -> Result<Option<MainFrame>, Box<dyn std::error::Error>> {
        use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
        // What the window manager says comes first: one that draws the frame without taking the
        // window into a frame window of its own (its parent stays the root) still says it here,
        // and a start puts that frame's corner where it was saved (#2418).
        let reply = self
            .conn
            .get_property(false, window, self.extents, AtomEnum::CARDINAL, 0, 4)?
            .reply()?;
        // EWMH: left, right, top, bottom.
        let v: Vec<u32> = reply.value32().map(|v| v.collect()).unwrap_or_default();
        if v.len() == 4 {
            return Ok(Some(MainFrame::Said(v[0] as i32, v[2] as i32)));
        }
        // Nothing said, and in no frame window of the window manager's: not managed yet, or a
        // window manager without frames.
        if self.conn.query_tree(window)?.reply()?.parent == self.root {
            return Ok(Some(MainFrame::Unframed));
        }
        Ok(None)
    }
}

/// Linux, X11 and XWayland: the window manager's frame around the main window's client area, as
/// [`main_window_frame`] reads it, in physical pixels.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MainFrame {
    /// The left and top of the window's `_NET_FRAME_EXTENTS` (EWMH), as the window manager says
    /// them: kept while the window stays where it is.
    Said(i32, i32),
    /// No `_NET_FRAME_EXTENTS`, and the window in no frame window of the window manager's (not
    /// managed yet, or a window manager without frames): no frame, for now only.
    Unframed,
}

/// Linux, X11 and XWayland: the window manager's frame around the main window's client area
/// ([`MainFrame`]); None where it can't be told (Wayland, no window yet, an error, a window
/// manager that frames the window and doesn't say). Read from the X server each time, for
/// `App::remember_layout` (#2418): what egui reads as the window's outer position comes from
/// winit's copy of the frame, which some starts on GNOME kept at 0 (saved, the place moved down
/// by the title bar at each such start).
#[cfg(target_os = "linux")]
pub fn main_window_frame() -> Option<MainFrame> {
    let window = MAIN_X11_WINDOW.load(std::sync::atomic::Ordering::Relaxed);
    if window == 0 || on_wayland() {
        return None;
    }
    let reader = FRAME_READER.lock().unwrap_or_else(|e| e.into_inner());
    match reader.as_ref()?.frame(window) {
        Ok(frame) => frame,
        Err(e) => {
            tracing::debug!("the main window's frame couldn't be read: {e}");
            None
        }
    }
}

/// Linux: the session's side of a theme's drawn title bar and frame (client-side decorations,
/// theme API step 8, docs/themes.md): what the window manager and the compositor let MDM do,
/// probed from the session's own facts (never the distribution's or the desktop's name), and the
/// few X11 requests the portable viewport commands don't cover.
#[cfg(target_os = "linux")]
pub mod csd {
    use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
    use std::sync::{Mutex, OnceLock};
    use x11rb::connection::{Connection, RequestConnection as _};
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};

    /// The X11 window manager, as the main window found it (X11 and XWayland).
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct WindowManager {
        /// Its `_NET_WM_NAME`, logged; nothing depends on it.
        pub name: String,
        /// `_GTK_SHOW_WINDOW_MENU` is in its `_NET_SUPPORTED`: it opens its own window menu
        /// where a client-side title bar asks (Mutter, KWin, xfwm4, Muffin, Marco).
        pub window_menu: bool,
        /// `_GTK_FRAME_EXTENTS`: it leaves a margin the window paints (a shadow) out of the
        /// window's edges when it maximizes, tiles and snaps it.
        pub frame_extents: bool,
        /// `_NET_MOVERESIZE_WINDOW`: it places and sizes a window where the window asks, its
        /// own box (static gravity), which keeps the outline in place when the margin changes.
        pub move_resize: bool,
    }

    /// The probes' results: set once, with the main window ([`start`]).
    static WM: OnceLock<Option<WindowManager>> = OnceLock::new();
    /// The X server's SHAPE extension takes input shapes (1.1): a shadow's margin can be left
    /// out of the window's input.
    static INPUT_SHAPE: AtomicBool = AtomicBool::new(false);
    /// 0: not known yet, 1: no compositor, 2: a compositor owns `_NET_WM_CM_S<screen>`.
    static COMPOSITED: AtomicU8 = AtomicU8::new(0);
    /// The connection the window's thread sends its few requests on (the window menu, the
    /// shadow's input shape): opened with the main window, before its first frame, so the
    /// window's thread makes no file call (#1292; a connection reads its authority file).
    static CONN: Mutex<Option<Requests>> = Mutex::new(None);

    struct Requests {
        conn: x11rb::rust_connection::RustConnection,
        root: u32,
        check: u32,
        supported: u32,
        show_menu: u32,
        frame_extents: u32,
        move_resize: u32,
        net_frame_extents: u32,
        wm_state: u32,
        max_vert: u32,
        max_horz: u32,
    }

    /// The tests and the matrix's runs: `MDM_TEST_NATIVE_FRAME=1` keeps the window manager's
    /// frame for every look, as a session without a window manager does.
    fn native_asked() -> bool {
        std::env::var_os("MDM_TEST_NATIVE_FRAME").is_some_and(|v| v == "1")
    }

    /// The main window was made transparent ([`transparent_main`]): its corners and a shadow
    /// can show what is under it.
    static TRANSPARENT: AtomicBool = AtomicBool::new(false);
    /// A window manager ran when [`transparent_main`] looked, before the main window existed
    /// (X11: the same test as [`probe`]'s).
    static WM_BEFORE: AtomicBool = AtomicBool::new(false);

    /// Whether the main window is made transparent (asked of its builder, before it exists:
    /// an X11 window's visual can't change later). Where something composes it: always on
    /// Wayland; on X11 when a compositor runs at the start. One that starts later finds the
    /// window opaque (the corners' fallback); one that stops leaves it transparent, painted
    /// opaque all over by then. The same look at the X server says whether a compositor and a
    /// window manager run, before the window's first frame (the compositor's watch only reads
    /// it later, on a thread of its own).
    pub fn transparent_main() -> bool {
        if native_asked() {
            return false;
        }
        let on = super::on_wayland() || {
            let looked = || -> Result<(bool, bool), Box<dyn std::error::Error>> {
                let (conn, screen) = x11rb::rust_connection::RustConnection::connect(None)?;
                let root = conn.setup().roots.get(screen).ok_or("no such screen")?.root;
                let atom = |name: &str| -> Result<u32, Box<dyn std::error::Error>> {
                    Ok(conn.intern_atom(false, name.as_bytes())?.reply()?.atom)
                };
                let selection = atom(&format!("_NET_WM_CM_S{screen}"))?;
                let owned = conn.get_selection_owner(selection)?.reply()?.owner != x11rb::NONE;
                let check = atom("_NET_SUPPORTING_WM_CHECK")?;
                let window = |of: u32| -> Option<u32> {
                    let r = conn
                        .get_property(false, of, check, AtomEnum::WINDOW, 0, 1)
                        .ok()?
                        .reply()
                        .ok()?;
                    r.value32()?.next()
                };
                let wm = window(root).is_some_and(|w| window(w) == Some(w));
                Ok((owned, wm))
            };
            let (owned, wm) = looked().unwrap_or((false, false));
            COMPOSITED.store(if owned { 2 } else { 1 }, Ordering::Relaxed);
            WM_BEFORE.store(wm, Ordering::Relaxed);
            owned
        };
        TRANSPARENT.store(on, Ordering::Relaxed);
        on
    }

    /// Whether the main window is built without the window manager's decorations: when the
    /// look it starts in draws its own title bar (`drawn_look`) and the session lets MDM draw
    /// it (Wayland; X11 with a window manager, as [`transparent_main`] found). Built with them
    /// and stripped at the first frame, the window was placed by its decorated frame and kept
    /// where that frame had put it (xfwm4: moved right by its border at each start). Call
    /// after [`transparent_main`].
    pub fn undecorated_main(drawn_look: bool) -> bool {
        drawn_look && !native_asked() && (super::on_wayland() || WM_BEFORE.load(Ordering::Relaxed))
    }

    /// Whether the main window has MDM's drawn decorations now (what [`apply`] last gave it).
    pub fn drawn() -> bool {
        APPLIED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some_and(|a| a.drawn)
    }

    /// The main window is transparent ([`transparent_main`]).
    pub fn transparent() -> bool {
        TRANSPARENT.load(Ordering::Relaxed)
    }

    /// What the window `handle` (an X11 id; 0 on Wayland) can do with a drawn look's frame
    /// (docs/themes.md, "Capabilities"): MDM's frame always (`draws_frame` false); with a
    /// compositor and a transparent window (the main one), its corners' outside transparent
    /// (`Alpha`) and a painted shadow where its margin can take no input; without, the theme's
    /// corner fallback and no shadow.
    pub fn capabilities(handle: isize) -> crate::chromeapply::Capabilities {
        use crate::chromeapply::{Capabilities, Shadow, Shape};
        if !csd() {
            return Capabilities::NATIVE;
        }
        let main = handle == 0 || handle == super::MAIN_X11_WINDOW.load(Ordering::Relaxed) as isize;
        let alpha = main && TRANSPARENT.load(Ordering::Relaxed) && composited();
        Capabilities {
            csd: true,
            draws_frame: false,
            border_over_client: [false; 4],
            shape: if alpha { Shape::Alpha } else { Shape::None },
            shadow: if alpha && input_shape() {
                Shadow::Painted
            } else {
                Shadow::None
            },
            // MDM's frame asks the window manager to size the window (BeginResize).
            system_resizes: false,
            // GNOME's and KDE's own setting for it can't be read on Wayland: maximize, as GTK.
            double_click: crate::chromeapply::DoubleClick::Maximize,
        }
    }

    /// What [`apply`] last gave the main window.
    #[derive(Clone, Copy, PartialEq, Debug)]
    struct Applied {
        /// MDM draws its decorations (the window manager's are off).
        drawn: bool,
        /// The shadow's margin on each side, in pixels.
        margin: u32,
        /// The band of the margin that takes the pointer, in pixels.
        grab: u32,
        /// The window's size, in pixels (its input shape is a rectangle).
        size: [u32; 2],
        /// Maximized or full screen: the window manager sizes the window.
        filled: bool,
        /// Until when (egui's input time) a change of decorations or margin is left to the
        /// window manager before [`Applied::kept`] is checked.
        settle: f64,
        /// The outline the window showed before that change, to put back once it settled
        /// ([`keep_outline`]).
        kept: Option<Kept>,
    }

    /// The main window before a change of its decorations or margin (pixels on the screen).
    #[derive(Clone, Copy, PartialEq, Debug)]
    struct Kept {
        /// The outline it showed: x, y, width, height.
        outline: [i32; 4],
        /// Its own box: x, y, width, height.
        window: [i32; 4],
        /// The window manager's frame round it then (left, right, top, bottom; 0 undecorated).
        frame: [i32; 4],
        /// Its margin then.
        margin: u32,
    }

    /// What the main window is given this frame ([`apply`]).
    #[derive(Clone, Copy, PartialEq, Debug)]
    struct Now {
        drawn: bool,
        margin: u32,
        grab: u32,
        size: [u32; 2],
        filled: bool,
        time: f64,
    }

    /// What [`apply`] sends for `now` after `last` ([`plan`]), in this order.
    #[derive(Clone, Copy, PartialEq, Debug, Default)]
    struct Plan {
        /// Seconds left before the last change settled: nothing else this frame.
        wait: Option<f64>,
        /// The outline kept from before the last change is checked (and put back).
        restore: bool,
        /// Decorations on or off (`!drawn`).
        decorations: bool,
        /// The outline measured before this change, to keep.
        measure: bool,
        /// The margin's input shape and `_GTK_FRAME_EXTENTS` (removed at margin 0).
        margin: bool,
    }

    /// What [`apply`] sends for `now`, after `last` (None: the first frame). Pure, tested.
    /// The input shape exists only while the margin isn't 0 ([`input_rect`]), and then follows
    /// every change of the window's size: a shape left at an old size passes the presses on
    /// the window's new parts to the window below.
    fn plan(last: Option<Applied>, now: Now) -> Plan {
        let Some(a) = last else {
            return Plan {
                decorations: true,
                margin: now.margin > 0,
                ..Plan::default()
            };
        };
        if now.time < a.settle {
            return Plan {
                wait: Some(a.settle - now.time),
                ..Plan::default()
            };
        }
        let restore = a.kept.is_some();
        if now.drawn != a.drawn || now.margin != a.margin {
            return Plan {
                restore,
                decorations: now.drawn != a.drawn,
                measure: !now.filled && !a.filled,
                margin: true,
                ..Plan::default()
            };
        }
        Plan {
            restore,
            margin: now.margin > 0 && (now.grab, now.size) != (a.grab, a.size),
            ..Plan::default()
        }
    }

    /// How long the window manager is given to settle a change of decorations, in seconds.
    const SETTLE: f64 = 0.5;

    /// The last frame [`apply`] gave the main window.
    static APPLIED: Mutex<Option<Applied>> = Mutex::new(None);

    /// Gives the window `f`'s frame: the window manager's decorations off while MDM draws the
    /// title bar (winit's `set_decorations`, which sets `_MOTIF_WM_HINTS` on X11 and asks
    /// Wayland's compositor for client-side decorations), and the painted shadow's margin out
    /// of its input and its edges (X11). Each only when it changed ([`plan`]).
    ///
    /// The outline the user sees stays where it was when the look or the compositor changes
    /// while MDM runs (X11): it is measured before the change ([`outline`]: the window with the
    /// window manager's frame round it, or less its painted margin), and once the window
    /// manager settled the change, the window is put back round it ([`keep_outline`]). Window
    /// managers differ in what they keep when a frame or a margin comes or goes (the window's
    /// own box, or its outline), and one that kept a different one each way made the window
    /// smaller at each switch. At the start (the window not shown yet) and while it is
    /// maximized, tiled or full screen, nothing is measured.
    pub fn apply(window: crate::chromeapply::Window, f: &crate::chromeapply::FrameApply) {
        let ctx = window.ctx;
        let ppp = f.ppp.max(0.1);
        let (size, filled, time, held) = ctx.input(|i| {
            let v = i.viewport();
            (
                i.viewport_rect().size() * ppp,
                v.maximized == Some(true) || v.fullscreen == Some(true),
                i.time,
                i.pointer.any_down(),
            )
        });
        let size = [
            size.x.round().max(0.0) as u32,
            size.y.round().max(0.0) as u32,
        ];
        let m = u32::from(f.shadow_margin);
        // The band of the margin that still takes the pointer: as wide as MDM's resize areas
        // reach out of the window (dialogs::csd_input: at least 6 pixels).
        let grab = if f.resizable {
            f.widths
                .iter()
                .copied()
                .max()
                .map_or(0, u32::from)
                .max(6)
                .min(m)
        } else {
            0
        };
        let now = Now {
            drawn: f.drawn,
            margin: m,
            grab,
            size,
            filled,
            time,
        };
        let mut last = APPLIED.lock().unwrap_or_else(|e| e.into_inner());
        let p = plan(*last, now);
        if let Some(wait) = p.wait {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            return;
        }
        let mut a = last.unwrap_or(Applied {
            drawn: now.drawn,
            margin: now.margin,
            grab,
            size,
            filled,
            settle: 0.0,
            kept: None,
        });
        if p.restore
            && let Some(kept) = a.kept.take()
            && !filled
            && !a.filled
            && !held
        {
            keep_outline(kept, a.drawn, a.margin);
        }
        let changed = last.is_some() && (now.drawn != a.drawn || now.margin != a.margin);
        let kept = if p.measure && !tiled() {
            measure(!a.drawn).map(|(window, frame)| Kept {
                outline: outline_of(window, frame, a.drawn, a.margin),
                window,
                frame,
                margin: a.margin,
            })
        } else {
            None
        };
        if p.decorations {
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(!now.drawn));
        }
        if p.margin {
            set_margin(m, grab, size);
        }
        *last = Some(Applied {
            drawn: now.drawn,
            margin: m,
            grab,
            size,
            filled,
            settle: if changed { time + SETTLE } else { a.settle },
            kept: if changed { kept } else { None },
        });
        if changed {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(SETTLE));
        }
    }

    /// The main window's box on the screen (x, y, width, height in pixels: its own window,
    /// whatever the window manager frames it in) and the window manager's frame round it
    /// (left, right, top, bottom), read from the X server. The frame is read only where the
    /// window manager draws it (`decorated`): one may leave the frame it had in
    /// `_NET_FRAME_EXTENTS` once the decorations are off.
    fn measure(decorated: bool) -> Option<([i32; 4], [i32; 4])> {
        let window = super::MAIN_X11_WINDOW.load(Ordering::Relaxed);
        if window == 0 || super::on_wayland() {
            return None;
        }
        let guard = CONN.lock().unwrap_or_else(|e| e.into_inner());
        let r = guard.as_ref()?;
        let at = r
            .conn
            .translate_coordinates(window, r.root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        let g = r.conn.get_geometry(window).ok()?.reply().ok()?;
        let frame = if decorated {
            let v: Vec<u32> = r
                .conn
                .get_property(false, window, r.net_frame_extents, AtomEnum::CARDINAL, 0, 4)
                .ok()?
                .reply()
                .ok()?
                .value32()?
                .collect();
            <[u32; 4]>::try_from(v).ok()?.map(|v| v as i32)
        } else {
            [0; 4]
        };
        Some((
            [
                i32::from(at.dst_x),
                i32::from(at.dst_y),
                i32::from(g.width),
                i32::from(g.height),
            ],
            frame,
        ))
    }

    /// The outline a window shows (x, y, width, height): its box `window` with the window
    /// manager's `frame` round it (`drawn` false), or less its painted `margin`.
    fn outline_of(window: [i32; 4], frame: [i32; 4], drawn: bool, margin: u32) -> [i32; 4] {
        let ([x, y, w, h], [l, r, t, b]) = (window, frame);
        let m = if drawn { margin as i32 } else { 0 };
        [x - l + m, y - t + m, w + l + r - 2 * m, h + t + b - 2 * m]
    }

    /// Whether the window's box moved from `before` to `now` by no more than a change of its
    /// frame (`frames`, before and after: left, right, top, bottom) and its margin (`margins`)
    /// can explain: else the user moved or sized it meanwhile, and their place stays.
    fn moved_by_change(
        before: [i32; 4],
        now: [i32; 4],
        frames: [[i32; 4]; 2],
        margins: [u32; 2],
    ) -> bool {
        let margin = 2 * margins.iter().copied().max().unwrap_or(0) as i32;
        // Across: the frame's left and right; down: its top and bottom; the margin on both
        // sides; a pixel of rounding.
        let across = frames
            .iter()
            .map(|f| f[0].abs() + f[1].abs())
            .max()
            .unwrap_or(0);
        let down = frames
            .iter()
            .map(|f| f[2].abs() + f[3].abs())
            .max()
            .unwrap_or(0);
        let slack = [across, down, across, down].map(|s| s + margin + 1);
        (0..4).all(|i| (before[i] - now[i]).abs() <= slack[i])
    }

    /// Puts the main window back round `kept`'s outline (measured before a change of its
    /// decorations or margin), now that it has `drawn` decorations and `margin`: placed and
    /// sized through `_NET_MOVERESIZE_WINDOW` (EWMH; its own box, static gravity) where the
    /// window manager left it elsewhere, nothing where it kept the outline itself, nor where
    /// the user moved or sized it meanwhile, nor while it is tiled.
    fn keep_outline(kept: Kept, drawn: bool, margin: u32) {
        let Some((window, frame)) = measure(!drawn) else {
            return;
        };
        let now = outline_of(window, frame, drawn, margin);
        if now
            .iter()
            .zip(kept.outline)
            .all(|(a, b)| (a - b).abs() <= 1)
        {
            return;
        }
        if !moved_by_change(
            kept.window,
            window,
            [kept.frame, frame],
            [kept.margin, margin],
        ) {
            tracing::debug!(
                "drawn chrome: moved meanwhile ({:?} to {window:?}), left",
                kept.window
            );
            return;
        }
        if tiled()
            || !WM
                .get()
                .and_then(Option::as_ref)
                .is_some_and(|w| w.move_resize)
        {
            return;
        }
        let id = super::MAIN_X11_WINDOW.load(Ordering::Relaxed);
        let [l, r, t, b] = frame;
        let m = if drawn { margin as i32 } else { 0 };
        let [x, y, w, h] = kept.outline;
        let target = [
            x + l - m,
            y + t - m,
            (w - l - r + 2 * m).max(1),
            (h - t - b + 2 * m).max(1),
        ];
        tracing::debug!(
            "drawn chrome: the outline {:?} kept (it was {now:?})",
            kept.outline
        );
        let guard = CONN.lock().unwrap_or_else(|e| e.into_inner());
        let Some(c) = guard.as_ref() else {
            return;
        };
        let sent = (|| -> Result<(), Box<dyn std::error::Error>> {
            use x11rb::protocol::xproto::{ClientMessageEvent, EventMask};
            // Static gravity (10), x, y, width and height given (bits 8 to 11), from an
            // application (1 in bits 12 to 15).
            let flags = 10 | (0b1111 << 8) | (1 << 12);
            let [x, y, w, h] = target.map(|v| v as u32);
            let ev = ClientMessageEvent::new(32, id, c.move_resize, [flags, x, y, w, h]);
            c.conn
                .send_event(
                    false,
                    c.root,
                    EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                    ev,
                )?
                .check()?;
            Ok(())
        })();
        if let Err(e) = sent {
            tracing::info!("drawn chrome: the window couldn't be put back ({e})");
        }
    }

    /// Whether the window manager has the main window maximized one way only (EWMH's
    /// `_NET_WM_STATE_MAXIMIZED_VERT` or `_HORZ`: tiled to half the screen, as GNOME's and
    /// KDE's snapping do on X11): it sizes the window, and a look switch leaves it so.
    fn tiled() -> bool {
        let window = super::MAIN_X11_WINDOW.load(Ordering::Relaxed);
        if window == 0 || super::on_wayland() {
            return false;
        }
        let guard = CONN.lock().unwrap_or_else(|e| e.into_inner());
        let Some(r) = guard.as_ref() else {
            return false;
        };
        let states: Vec<u32> = r
            .conn
            .get_property(false, window, r.wm_state, AtomEnum::ATOM, 0, 64)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|p| p.value32().map(|v| v.collect()))
            .unwrap_or_default();
        states.contains(&r.max_vert) != states.contains(&r.max_horz)
    }

    /// The window manager's frame round the main window as last read (`_NET_FRAME_EXTENTS`:
    /// left, right, top, bottom, pixels), with egui's input time it was read at.
    static FRAME_READ: Mutex<Option<(f64, Option<[u32; 4]>)>> = Mutex::new(None);

    /// The main window's outline on the screen, in points (X11): the window less its drawn
    /// frame's shadow where MDM draws the frame, else the window with the window manager's
    /// frame round it, read from the X server (again each half second: winit's copy of it
    /// can keep the frame of before a change of decorations). None on Wayland, before the
    /// window is known, or when the frame can't be read: the caller keeps egui's.
    pub fn main_outline(ctx: &egui::Context) -> Option<egui::Rect> {
        let window = super::MAIN_X11_WINDOW.load(Ordering::Relaxed);
        if window == 0 || super::on_wayland() {
            return None;
        }
        let (inner, ppp, time) =
            ctx.input(|i| (i.viewport().inner_rect, i.pixels_per_point, i.time));
        let inner = inner?;
        let ppp = ppp.max(0.1);
        let applied = *APPLIED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(a) = applied
            && a.drawn
        {
            return Some(inner.shrink(a.margin as f32 / ppp));
        }
        let mut read = FRAME_READ.lock().unwrap_or_else(|e| e.into_inner());
        let frame = match *read {
            Some((at, frame)) if (0.0..0.5).contains(&(time - at)) => frame,
            _ => {
                let guard = CONN.lock().unwrap_or_else(|e| e.into_inner());
                let r = guard.as_ref()?;
                let frame = r
                    .conn
                    .get_property(false, window, r.net_frame_extents, AtomEnum::CARDINAL, 0, 4)
                    .ok()
                    .and_then(|c| c.reply().ok())
                    .and_then(|p| p.value32().map(|v| v.collect::<Vec<u32>>()))
                    .and_then(|v| <[u32; 4]>::try_from(v).ok());
                *read = Some((time, frame));
                frame
            }
        };
        let [l, r, t, b] = frame?.map(|v| v as f32 / ppp);
        Some(egui::Rect::from_min_max(
            inner.min - egui::vec2(l, t),
            inner.max + egui::vec2(r, b),
        ))
    }

    /// Probes the X server once, with the main window (X11 and XWayland; nothing on Wayland,
    /// where the compositor always composites and decorations are the client's to draw), and
    /// watches its compositor from a thread of its own, `ctx` repainted when it starts or stops.
    pub(super) fn start(ctx: &egui::Context) {
        if super::on_wayland() {
            let _ = WM.set(None);
            return;
        }
        let probed = probe();
        match &probed {
            Ok((wm, shape)) => {
                INPUT_SHAPE.store(*shape, Ordering::Relaxed);
                tracing::info!(
                    "drawn chrome: window manager {:?}, input shapes {shape}",
                    wm.as_ref()
                        .map(|w| (&w.name, w.window_menu, w.frame_extents))
                );
            }
            Err(e) => tracing::info!("drawn chrome: the X server couldn't be probed ({e})"),
        }
        let _ = WM.set(probed.ok().and_then(|(wm, _)| wm));
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("compositor-watch".into())
            .spawn(move || {
                if let Err(e) = watch_compositor(&ctx) {
                    tracing::info!("drawn chrome: the compositor isn't watched ({e})");
                }
            });
    }

    type Probed = (Option<WindowManager>, bool);

    /// EWMH's check window of the window manager that runs: the root names it and it names itself
    /// too (a stale one, left by a window manager that ended, doesn't).
    fn wm_window(conn: &impl Connection, root: u32, check: u32) -> Option<u32> {
        let window = |of: u32| -> Option<u32> {
            let r = conn
                .get_property(false, of, check, AtomEnum::WINDOW, 0, 1)
                .ok()?
                .reply()
                .ok()?;
            r.value32()?.next()
        };
        window(root).filter(|w| window(*w) == Some(*w))
    }

    /// The window manager's `_NET_SUPPORTED`.
    fn wm_supported(conn: &impl Connection, root: u32, supported: u32) -> Vec<u32> {
        conn.get_property(false, root, supported, AtomEnum::ATOM, 0, 4096)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().map(|v| v.collect()))
            .unwrap_or_default()
    }

    fn probe() -> Result<Probed, Box<dyn std::error::Error>> {
        let (conn, screen) = x11rb::rust_connection::RustConnection::connect(None)?;
        let root = conn.setup().roots.get(screen).ok_or("no such screen")?.root;
        let atom = |name: &str| -> Result<u32, Box<dyn std::error::Error>> {
            Ok(conn.intern_atom(false, name.as_bytes())?.reply()?.atom)
        };
        let (check, supported, name, utf8) = (
            atom("_NET_SUPPORTING_WM_CHECK")?,
            atom("_NET_SUPPORTED")?,
            atom("_NET_WM_NAME")?,
            atom("UTF8_STRING")?,
        );
        let (show_menu, frame_extents) =
            (atom("_GTK_SHOW_WINDOW_MENU")?, atom("_GTK_FRAME_EXTENTS")?);
        let (move_resize, net_frame_extents) =
            (atom("_NET_MOVERESIZE_WINDOW")?, atom("_NET_FRAME_EXTENTS")?);
        let (wm_state, max_vert, max_horz) = (
            atom("_NET_WM_STATE")?,
            atom("_NET_WM_STATE_MAXIMIZED_VERT")?,
            atom("_NET_WM_STATE_MAXIMIZED_HORZ")?,
        );
        let wm = wm_window(&conn, root, check).map(|w| {
            let name = conn
                .get_property(false, w, name, utf8, 0, 256)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|r| String::from_utf8_lossy(&r.value).into_owned())
                .unwrap_or_default();
            let list = wm_supported(&conn, root, supported);
            WindowManager {
                name,
                window_menu: list.contains(&show_menu),
                frame_extents: list.contains(&frame_extents),
                move_resize: list.contains(&move_resize),
            }
        });
        let shape = {
            use x11rb::protocol::shape::ConnectionExt as _;
            conn.extension_information(x11rb::protocol::shape::X11_EXTENSION_NAME)?
                .is_some()
                && conn
                    .shape_query_version()?
                    .reply()
                    .is_ok_and(|v| (v.major_version, v.minor_version) >= (1, 1))
        };
        *CONN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Requests {
            conn,
            root,
            check,
            supported,
            show_menu,
            frame_extents,
            move_resize,
            net_frame_extents,
            wm_state,
            max_vert,
            max_horz,
        });
        Ok((wm, shape))
    }

    /// Follows the owner of `_NET_WM_CM_S<screen>` (EWMH's compositing manager selection): set
    /// while a compositor runs, which can start and stop while MDM runs (xfwm4's and Marco's
    /// switch, KWin's Alt+Shift+F12, picom). XFIXES says each change of owner.
    fn watch_compositor(ctx: &egui::Context) -> Result<(), Box<dyn std::error::Error>> {
        use x11rb::protocol::Event;
        use x11rb::protocol::xfixes::{ConnectionExt as _, SelectionEventMask};
        let (conn, screen) = x11rb::rust_connection::RustConnection::connect(None)?;
        let root = conn.setup().roots.get(screen).ok_or("no such screen")?.root;
        let selection = conn
            .intern_atom(false, format!("_NET_WM_CM_S{screen}").as_bytes())?
            .reply()?
            .atom;
        let owned = |conn: &x11rb::rust_connection::RustConnection| -> Result<bool, Box<dyn std::error::Error>> {
            Ok(conn.get_selection_owner(selection)?.reply()?.owner != x11rb::NONE)
        };
        let watched = conn
            .extension_information(x11rb::protocol::xfixes::X11_EXTENSION_NAME)?
            .is_some()
            && conn.xfixes_query_version(5, 0)?.reply().is_ok()
            && conn
                .xfixes_select_selection_input(
                    root,
                    selection,
                    SelectionEventMask::SET_SELECTION_OWNER
                        | SelectionEventMask::SELECTION_WINDOW_DESTROY
                        | SelectionEventMask::SELECTION_CLIENT_CLOSE,
                )?
                .check()
                .is_ok();
        loop {
            let now = owned(&conn)?;
            let was = COMPOSITED.swap(if now { 2 } else { 1 }, Ordering::Relaxed);
            if was != 0 && (was == 2) != now {
                tracing::info!(
                    "drawn chrome: compositor {}",
                    if now { "on" } else { "off" }
                );
            }
            ctx.request_repaint();
            if !watched {
                return Err("XFIXES missing: read once".into());
            }
            while !matches!(conn.wait_for_event()?, Event::XfixesSelectionNotify(_)) {}
        }
    }

    /// Whether a drawn look may replace the window manager's decorations: always on Wayland
    /// (the client's to draw); on X11 where a window manager runs (one that honours
    /// `_MOTIF_WM_HINTS`, which winit sets for an undecorated window: every one tested does).
    /// Without one, or when a test run asks for the native frame, the native decorations stay.
    pub fn csd() -> bool {
        if native_asked() {
            return false;
        }
        super::on_wayland() || WM.get().is_some_and(Option::is_some)
    }

    /// Whether a compositor composes the window (its transparent pixels show what is under it):
    /// always on Wayland; on X11 while `_NET_WM_CM_S<screen>` has an owner.
    pub fn composited() -> bool {
        super::on_wayland() || COMPOSITED.load(Ordering::Relaxed) == 2
    }

    /// Whether the window's input can leave a painted shadow's margin out (X11: SHAPE 1.1 and a
    /// window manager that keeps the margin out of the window's edges, `_GTK_FRAME_EXTENTS`).
    /// Wayland's `wl_surface.set_input_region` and `xdg_surface.set_window_geometry` aren't
    /// reachable through winit's window, so there it is false (no shadow, never a margin
    /// that catches clicks).
    pub fn input_shape() -> bool {
        !super::on_wayland()
            && INPUT_SHAPE.load(Ordering::Relaxed)
            && WM
                .get()
                .and_then(Option::as_ref)
                .is_some_and(|w| w.frame_extents)
    }

    /// Whether X11's window manager has a window menu of its own (`_GTK_SHOW_WINDOW_MENU`):
    /// Mutter, KWin, xfwm4, Muffin and Marco, the desktops' own. i3, sway and Hyprland have none.
    fn has_window_menu() -> bool {
        WM.get()
            .and_then(Option::as_ref)
            .is_some_and(|w| w.window_menu)
    }

    /// Whether X11's window manager is none of the desktops' own ([`has_window_menu`]). Looked up
    /// as a dialog opens until one is found: MDM started with the session can be there first, and
    /// "none yet" isn't a tiling one (#3615).
    #[cfg_attr(test, allow(dead_code))]
    pub fn tiling_window_manager() -> bool {
        static FOUND: OnceLock<bool> = OnceLock::new();
        if let Some(tiling) = FOUND.get() {
            return *tiling;
        }
        let guard = CONN.lock().unwrap_or_else(|e| e.into_inner());
        let Some(r) = guard.as_ref() else {
            return false;
        };
        let list = match wm_window(&r.conn, r.root, r.check) {
            Some(_) => wm_supported(&r.conn, r.root, r.supported),
            None => return false,
        };
        // Not filled in yet: the window manager is still starting.
        if list.is_empty() {
            return false;
        }
        *FOUND.get_or_init(|| !list.contains(&r.show_menu))
    }

    /// Opens the window manager's own window menu for the main window at the pointer (X11:
    /// `_GTK_SHOW_WINDOW_MENU`, as GTK's client-side title bars ask for it); false where it has
    /// none (the caller shows MDM's own).
    pub fn show_window_menu() -> bool {
        let window = super::MAIN_X11_WINDOW.load(Ordering::Relaxed);
        if window == 0 || super::on_wayland() || !has_window_menu() {
            return false;
        }
        let guard = CONN.lock().unwrap_or_else(|e| e.into_inner());
        let Some(r) = guard.as_ref() else {
            return false;
        };
        let sent = (|| -> Result<(), Box<dyn std::error::Error>> {
            use x11rb::protocol::xproto::{ClientMessageEvent, EventMask};
            // Asked on the button's release (dialogs::csd_input): no press holds the pointer.
            let p = r.conn.query_pointer(r.root)?.reply()?;
            // data: the pointer device (unused by the window managers), x, y on the root.
            let ev = ClientMessageEvent::new(
                32,
                window,
                r.show_menu,
                [2, p.root_x as u32, p.root_y as u32, 0, 0],
            );
            r.conn
                .send_event(
                    false,
                    r.root,
                    EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                    ev,
                )?
                .check()?;
            Ok(())
        })();
        match sent {
            Ok(()) => true,
            Err(e) => {
                tracing::info!("drawn chrome: the window menu wasn't asked for ({e})");
                false
            }
        }
    }

    /// The main window's input region for a painted margin (a shadow) `margin` pixels on each
    /// side, of which a band `grab` pixels wide along the window's edges takes the pointer: x,
    /// y, width, height inside the window of `size` pixels. None at margin 0: no input shape,
    /// the X server's own (the whole window, whatever size it takes later). Pure, tested.
    fn input_rect(margin: u32, grab: u32, size: [u32; 2]) -> Option<[u32; 4]> {
        if margin == 0 {
            return None;
        }
        let inset = margin.saturating_sub(grab);
        Some([
            inset,
            inset,
            size[0].saturating_sub(2 * inset),
            size[1].saturating_sub(2 * inset),
        ])
    }

    /// The main window's painted margin (a shadow), `margin` physical pixels on each side: left
    /// out of its edges as the window manager sees them (`_GTK_FRAME_EXTENTS`) and, but for a
    /// band `grab` pixels wide along the window's edges where a drag resizes it (as GTK's own
    /// windows keep), out of its input (SHAPE, [`input_rect`]); 0 takes both away, which gives
    /// the whole window its input back at any size. `size` is the window's in pixels. X11 only
    /// ([`input_shape`]). Each request is checked: an error is logged, not left queued.
    pub fn set_margin(margin: u32, grab: u32, size: [u32; 2]) {
        let window = super::MAIN_X11_WINDOW.load(Ordering::Relaxed);
        if window == 0 || !input_shape() {
            return;
        }
        let guard = CONN.lock().unwrap_or_else(|e| e.into_inner());
        let Some(r) = guard.as_ref() else {
            return;
        };
        let done = (|| -> Result<(), Box<dyn std::error::Error>> {
            use x11rb::protocol::shape::{self, ConnectionExt as _};
            use x11rb::protocol::xproto::{ClipOrdering, PropMode, Rectangle};
            use x11rb::wrapper::ConnectionExt as _;
            match input_rect(margin, grab, size) {
                Some([x, y, w, h]) => {
                    let rect = Rectangle {
                        x: x.min(i16::MAX as u32) as i16,
                        y: y.min(i16::MAX as u32) as i16,
                        width: w.min(u16::MAX as u32) as u16,
                        height: h.min(u16::MAX as u32) as u16,
                    };
                    r.conn
                        .shape_rectangles(
                            shape::SO::SET,
                            shape::SK::INPUT,
                            ClipOrdering::UNSORTED,
                            window,
                            0,
                            0,
                            &[rect],
                        )?
                        .check()?;
                    r.conn
                        .change_property32(
                            PropMode::REPLACE,
                            window,
                            r.frame_extents,
                            AtomEnum::CARDINAL,
                            &[margin; 4],
                        )?
                        .check()?;
                }
                None => {
                    // SHAPE: a mask of None gives the window back its default region.
                    r.conn
                        .shape_mask(shape::SO::SET, shape::SK::INPUT, window, 0, 0, x11rb::NONE)?
                        .check()?;
                    r.conn.delete_property(window, r.frame_extents)?.check()?;
                }
            }
            Ok(())
        })();
        if let Err(e) = done {
            tracing::info!("drawn chrome: the shadow's margin wasn't set ({e})");
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn now(drawn: bool, margin: u32, size: [u32; 2], time: f64) -> Now {
            Now {
                drawn,
                margin,
                grab: margin.min(6),
                size,
                filled: false,
                time,
            }
        }

        fn after(n: Now, settle: f64) -> Applied {
            Applied {
                drawn: n.drawn,
                margin: n.margin,
                grab: n.grab,
                size: n.size,
                filled: n.filled,
                settle,
                kept: None,
            }
        }

        /// #3017's review: a margin back to 0 must take the input shape away (no rectangle
        /// frozen at the size of then), and a shape follows every size while there is one.
        #[test]
        fn the_input_shape_goes_with_the_margin_and_follows_the_size() {
            assert_eq!(input_rect(0, 0, [900, 500]), None);
            assert_eq!(input_rect(12, 6, [900, 500]), Some([6, 6, 888, 488]));
            assert_eq!(input_rect(4, 6, [900, 500]), Some([0, 0, 900, 500]));
            // The first frame: decorations, and the margin only when there is one.
            let first = plan(None, now(true, 12, [900, 500], 0.0));
            assert!(first.decorations && first.margin && !first.measure);
            assert!(!plan(None, now(false, 0, [900, 500], 0.0)).margin);
            // Drawn to the System look: the margin is set (to 0: the shape removed).
            let drawn = after(now(true, 12, [900, 500], 0.0), 0.0);
            let back = plan(Some(drawn), now(false, 0, [900, 500], 1.0));
            assert!(back.decorations && back.margin && back.measure);
            // Then the window grows: no shape to follow.
            let system = after(now(false, 0, [900, 500], 1.0), 1.5);
            assert_eq!(
                plan(Some(system), now(false, 0, [1150, 700], 2.0)),
                Plan::default()
            );
            // A margin's shape follows each new size, and a same size sends nothing.
            assert!(plan(Some(drawn), now(true, 12, [1150, 700], 2.0)).margin);
            assert_eq!(
                plan(Some(drawn), now(true, 12, [900, 500], 2.0)),
                Plan::default()
            );
            // Before the last change settled: wait, nothing sent.
            let p = plan(
                Some(after(now(true, 12, [900, 500], 0.0), 0.5)),
                now(true, 12, [950, 500], 0.2),
            );
            assert_eq!(p.wait.map(|w| (w * 10.0).round()), Some(3.0));
            assert!(!p.margin);
            // Maximized: nothing measured.
            let mut full = now(true, 0, [1280, 800], 3.0);
            full.filled = true;
            assert!(!plan(Some(drawn), full).measure);
        }

        /// #3017's review: the outline is put back only where the change itself moved the
        /// window, never over a move or a resize of the user's in the half second after it.
        #[test]
        fn the_outline_is_kept_only_over_the_changes_own_move() {
            let frames = [[5, 5, 27, 5], [0; 4]];
            // xfwm4: the client kept, moved by its border; KWin: smaller by twice the margin.
            assert!(moved_by_change(
                [220, 160, 900, 500],
                [225, 187, 900, 500],
                frames,
                [0, 12]
            ));
            assert!(moved_by_change(
                [220, 160, 924, 524],
                [232, 172, 900, 500],
                [[0; 4]; 2],
                [12, 0]
            ));
            // The user dragged it 80 px, or made it 120 px wider.
            assert!(!moved_by_change(
                [220, 160, 900, 500],
                [300, 160, 900, 500],
                frames,
                [0, 12]
            ));
            assert!(!moved_by_change(
                [220, 160, 900, 500],
                [220, 160, 1020, 500],
                frames,
                [0, 12]
            ));
        }
    }
}

/// Linux, X11 and XWayland: the main window out of the taskbar and the window list, hidden in the
/// notification area (#1255). winit hides a window by unmapping it, which takes a shown window
/// out of the window manager's hands, but does nothing to a minimized one: the window manager
/// already unmapped it, and keeps it, minimized, in its list (XFCE's window buttons showed it
/// beside the tray icon). ICCCM (4.1.4) asks for both to withdraw a window: the unmap, and a
/// synthetic UnmapNotify sent to the root window, which Xlib's XWithdrawWindow does and winit
/// doesn't. Both here, on a connection of MDM's own, in that order; winit's own unmap after them
/// finds the window unmapped already, and showing it maps it again, as a new window.
#[cfg(target_os = "linux")]
pub fn withdraw_main_window() {
    // Hidden again: no longer maximized again once shown (#2418).
    remaximize_cancel();
    let window = MAIN_X11_WINDOW.load(std::sync::atomic::Ordering::Relaxed);
    if window == 0 || on_wayland() {
        return;
    }
    if let Err(e) = withdraw(window) {
        tracing::warn!("the window couldn't be taken out of the window list: {e}");
    }
}

/// ICCCM's withdrawal of X11 window `window` ([`withdraw_main_window`]).
#[cfg(target_os = "linux")]
fn withdraw(window: u32) -> Result<(), Box<dyn std::error::Error>> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, EventMask, UNMAP_NOTIFY_EVENT, UnmapNotifyEvent};
    let (conn, screen) = x11rb::rust_connection::RustConnection::connect(None)?;
    let root = conn.setup().roots.get(screen).ok_or("no such screen")?.root;
    conn.unmap_window(window)?;
    let unmapped = UnmapNotifyEvent {
        response_type: UNMAP_NOTIFY_EVENT,
        sequence: 0,
        event: root,
        window,
        from_configure: false,
    };
    conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        unmapped,
    )?;
    // A round trip: both requests reached the server before the connection closes.
    conn.get_input_focus()?.reply()?;
    Ok(())
}

/// Linux, X11 and XWayland: the main window's wait to be maximized again ([`remaximize_main_window`],
/// #2418): each new wait (or [`remaximize_cancel`]) moves it on, which ends the one before.
#[cfg(target_os = "linux")]
static REMAXIMIZE_ROUND: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Linux: a wait of [`remaximize_main_window`] is on (its round's number), 0 when none is.
#[cfg(target_os = "linux")]
static REMAXIMIZE_PENDING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Linux, X11 and XWayland: how long after the window manager first reads the main window as its
/// own, shown, it may still be maximized again ([`remaximize_main_window`]). Counted from then,
/// not from the show: a busy computer took minutes to draw a start's first frame (#2418).
#[cfg(target_os = "linux")]
const REMAXIMIZE_WITHIN: std::time::Duration = std::time::Duration::from_secs(5);

/// Linux: how long a maximize asked for is given to show before it is asked again.
#[cfg(target_os = "linux")]
const REMAXIMIZE_AGAIN: std::time::Duration = std::time::Duration::from_secs(1);

/// Linux: how long [`remaximize_main_window`] waits at most for the window manager to have the
/// window at all (a window manager that never sets `WM_STATE`, a window never shown).
#[cfg(target_os = "linux")]
const REMAXIMIZE_WAIT_AT_MOST: std::time::Duration = std::time::Duration::from_secs(600);

/// Linux, X11 and XWayland: the main window maximized again once the window manager has it
/// (#2418). Taken out of the window list (the notification area), a window loses its state
/// (EWMH): KDE Plasma and GNOME brought it back unmaximized. GNOME's mutter also drops a
/// maximize asked for before it manages the window (winit's at the start, and one sent with the
/// show), and a state set on the withdrawn window before it is mapped (EWMH's other way); asked
/// once it manages the window, it holds (the lab's Ubuntu VM, from outside the app first).
///
/// So a thread of its own, on an X11 connection of its own, reads the window's ICCCM `WM_STATE`
/// (which only the window manager sets) and its map state until they say the window manager has
/// it, shown; then asks for the maximize (EWMH's `_NET_WM_STATE` message, as a pager would) and
/// reads `_NET_WM_STATE` until it says maximized, asking again each [`REMAXIMIZE_AGAIN`], for
/// [`REMAXIMIZE_WITHIN`] counted from that first reading. Each check is logged (what was read,
/// and when), so a window that stays unmaximized says why. Off the window's thread, its timing
/// doesn't depend on the frames (a busy computer's are slow), and the window's thread makes no
/// call to the X server for it.
///
/// False where it can't be done so: Wayland's own windows, no window yet, no X11 connection;
/// the caller asks egui instead. [`remaximize_pending`] is true meanwhile.
#[cfg(target_os = "linux")]
pub fn remaximize_main_window(why: &'static str) -> bool {
    use std::sync::atomic::Ordering;
    #[cfg(test)]
    REMAXIMIZE_TEST_ASKED.with_borrow_mut(|asked| asked.push(why));
    let window = MAIN_X11_WINDOW.load(Ordering::Relaxed);
    if window == 0 || on_wayland() {
        return false;
    }
    let round = REMAXIMIZE_ROUND.fetch_add(1, Ordering::SeqCst) + 1;
    REMAXIMIZE_PENDING.store(round, Ordering::SeqCst);
    let spawned = std::thread::Builder::new()
        .name("remaximize".into())
        .spawn(move || {
            if let Err(e) = remaximize_watch(window, round, why) {
                tracing::warn!("main window: not maximized again ({why}): {e} (#2418)");
            }
            // Only this round's own: a newer one keeps its pending.
            let _ =
                REMAXIMIZE_PENDING.compare_exchange(round, 0, Ordering::SeqCst, Ordering::SeqCst);
        });
    if let Err(e) = spawned {
        REMAXIMIZE_PENDING.store(0, Ordering::SeqCst);
        tracing::warn!("main window: the wait to maximize it again didn't start: {e}");
        return false;
    }
    true
}

/// Linux: the main window hidden again; a wait of [`remaximize_main_window`] ends.
#[cfg(target_os = "linux")]
pub fn remaximize_cancel() {
    use std::sync::atomic::Ordering;
    REMAXIMIZE_ROUND.fetch_add(1, Ordering::SeqCst);
    REMAXIMIZE_PENDING.store(0, Ordering::SeqCst);
}

/// Linux: the main window waits to be maximized again ([`remaximize_main_window`]); its state
/// and size are not the layout to save meanwhile.
#[cfg(target_os = "linux")]
pub fn remaximize_pending() -> bool {
    #[cfg(test)]
    if let Some(on) = REMAXIMIZE_TEST_PENDING.get() {
        return on;
    }
    REMAXIMIZE_PENDING.load(std::sync::atomic::Ordering::SeqCst) != 0
}

// Tests of the callers' wiring (app.rs, `remaximize_wiring_tests`), on the test's own thread: what
// it asked [`remaximize_main_window`] for (there is no window, so nothing more happens), and a
// wait to read as on or off in [`remaximize_pending`].
#[cfg(all(test, target_os = "linux"))]
thread_local! {
    pub static REMAXIMIZE_TEST_ASKED: std::cell::RefCell<Vec<&'static str>> =
        const { std::cell::RefCell::new(Vec::new()) };
    pub static REMAXIMIZE_TEST_PENDING: std::cell::Cell<Option<bool>> =
        const { std::cell::Cell::new(None) };
}

/// What [`remaximize_watch`] read of the main window in one check.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct WindowReading {
    /// ICCCM `WM_STATE`: 0 withdrawn, 1 normal, 3 iconic; None while unset.
    wm_state: Option<u32>,
    viewable: bool,
    /// `_NET_WM_STATE` holds both maximized states.
    maximized: bool,
}

#[cfg(target_os = "linux")]
impl WindowReading {
    /// The window manager has the window: shown, or minimized (iconic, which only it sets: the
    /// start with the session shows the window so when there is no notification area). KWin
    /// takes a maximize for a minimized window and keeps it for when it is restored.
    fn managed(self) -> bool {
        self.wm_state == Some(1) && self.viewable || self.wm_state == Some(3)
    }
}

/// What [`remaximize_watch`] does next, given what it read (`reading`), how long it has waited
/// for the window manager (`waited`), since when the window manager has had the window
/// (`managed_for`, None before), and since its last ask (`asked_ago`, None before the first).
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RemaximizeStep {
    /// Not the window manager's yet, or asked a moment ago: read again.
    Wait,
    /// Ask (again) for the maximize.
    Ask,
    /// It reads maximized.
    Done,
    /// No reading of the window manager's in [`REMAXIMIZE_WAIT_AT_MOST`], or not maximized
    /// [`REMAXIMIZE_WITHIN`] after it had the window.
    GiveUp,
}

#[cfg(target_os = "linux")]
fn remaximize_step(
    reading: WindowReading,
    waited: std::time::Duration,
    managed_for: Option<std::time::Duration>,
    asked_ago: Option<std::time::Duration>,
) -> RemaximizeStep {
    let Some(managed_for) = managed_for else {
        return if waited >= REMAXIMIZE_WAIT_AT_MOST {
            RemaximizeStep::GiveUp
        } else {
            RemaximizeStep::Wait
        };
    };
    match asked_ago {
        // Asked once it is the window manager's, even when it may read maximized already:
        // the same ask again changes nothing then.
        None => RemaximizeStep::Ask,
        Some(_) if reading.maximized => RemaximizeStep::Done,
        Some(_) if managed_for >= REMAXIMIZE_WITHIN => RemaximizeStep::GiveUp,
        Some(ago) if ago >= REMAXIMIZE_AGAIN && reading.managed() => RemaximizeStep::Ask,
        Some(_) => RemaximizeStep::Wait,
    }
}

/// [`remaximize_main_window`]'s thread, for X11 window `window`, while `round` is the current one.
#[cfg(target_os = "linux")]
fn remaximize_watch(window: u32, round: u64, why: &str) -> Result<(), Box<dyn std::error::Error>> {
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{
        AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, MapState,
    };
    let (conn, screen) = x11rb::rust_connection::RustConnection::connect(None)?;
    let root = conn.setup().roots.get(screen).ok_or("no such screen")?.root;
    let atom = |name: &[u8]| -> Result<u32, Box<dyn std::error::Error>> {
        Ok(conn.intern_atom(false, name)?.reply()?.atom)
    };
    let wm_state = atom(b"WM_STATE")?;
    let net_state = atom(b"_NET_WM_STATE")?;
    let vert = atom(b"_NET_WM_STATE_MAXIMIZED_VERT")?;
    let horz = atom(b"_NET_WM_STATE_MAXIMIZED_HORZ")?;
    let read = || -> Result<WindowReading, Box<dyn std::error::Error>> {
        let state = conn
            .get_property(false, window, wm_state, wm_state, 0, 2)?
            .reply()?;
        let states = conn
            .get_property(false, window, net_state, AtomEnum::ATOM, 0, 64)?
            .reply()?;
        let states: Vec<u32> = states.value32().map(|v| v.collect()).unwrap_or_default();
        Ok(WindowReading {
            wm_state: state.value32().and_then(|mut v| v.next()),
            viewable: conn.get_window_attributes(window)?.reply()?.map_state == MapState::VIEWABLE,
            maximized: states.contains(&vert) && states.contains(&horz),
        })
    };
    let started = Instant::now();
    let mut managed_at: Option<Instant> = None;
    let mut asked_at: Option<Instant> = None;
    let mut asks = 0u32;
    let mut last: Option<WindowReading> = None;
    let mut same = 0u32;
    for check in 1u32.. {
        if REMAXIMIZE_ROUND.load(Ordering::SeqCst) != round {
            tracing::info!(
                "main window: no longer waiting to maximize it again ({why}): hidden again or a \
                 newer wait, check {check}, {} ms on (#2418)",
                started.elapsed().as_millis()
            );
            return Ok(());
        }
        let reading = read()?;
        if managed_at.is_none() && reading.managed() {
            managed_at = Some(Instant::now());
        }
        let step = remaximize_step(
            reading,
            started.elapsed(),
            managed_at.map(|t| t.elapsed()),
            asked_at.map(|t| t.elapsed()),
        );
        // Each check logged: a reading like the one before, every tenth time only.
        same = if last == Some(reading) { same + 1 } else { 0 };
        last = Some(reading);
        if same.is_multiple_of(10) || step != RemaximizeStep::Wait {
            tracing::info!(
                "main window: maximize again ({why}), check {check} at {} ms: WM_STATE {:?}, \
                 viewable {}, maximized {}, the window manager's for {:?} ms, asked {asks} \
                 times: {step:?} (#2418)",
                started.elapsed().as_millis(),
                reading.wm_state,
                reading.viewable,
                reading.maximized,
                managed_at.map(|t| t.elapsed().as_millis()),
            );
        }
        match step {
            RemaximizeStep::Done => return Ok(()),
            RemaximizeStep::GiveUp => {
                tracing::warn!(
                    "main window: not maximized again ({why}): gave up after {} ms (#2418)",
                    started.elapsed().as_millis()
                );
                return Ok(());
            }
            RemaximizeStep::Ask => {
                // EWMH: _NET_WM_STATE, 1 = add, both maximized states, 1 = a normal application.
                let message = ClientMessageEvent::new(32, window, net_state, [1, vert, horz, 1, 0]);
                conn.send_event(
                    false,
                    root,
                    EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                    message,
                )?;
                conn.flush()?;
                asks += 1;
                asked_at = Some(Instant::now());
            }
            RemaximizeStep::Wait => {}
        }
        // Read often until the window manager has it; a long wait (a window never shown) less.
        let pause = if started.elapsed() < Duration::from_secs(30) || managed_at.is_some() {
            Duration::from_millis(100)
        } else {
            Duration::from_secs(1)
        };
        std::thread::sleep(pause);
    }
    Ok(())
}

/// Linux, X11 and XWayland: MDM's window titled `title` made a dialog of the main window
/// (`dialogs::window_of_main`, #1839): its WM_TRANSIENT_FOR the main window and its type a
/// dialog's (EWMH), so the window manager keeps it over the main window, centred on it, and out
/// of the taskbar and the window switcher, as Windows does with the windows the main window owns.
/// winit sets neither (it has no parent for a top-level window), and KDE Plasma showed each first
/// start window as a program of its own. Said while the window is still hidden, before the window
/// manager first maps it, or as soon as the main window is shown (the window managers read them
/// again when they change: the first passes come before the main window is mapped). Some(true)
/// once said; Some(false) when it can't be (Wayland, which lets a program say nothing of the kind
/// through winit; an X11 error); None while the window isn't there yet or the main window isn't
/// shown (minimized, in the notification area: a dialog of a hidden window would hide with it):
/// the caller asks again on a later pass, for a while.
#[cfg(target_os = "linux")]
pub fn belong_to_main(title: &str) -> Option<bool> {
    let main = MAIN_X11_WINDOW.load(std::sync::atomic::Ordering::Relaxed);
    if main == 0 || on_wayland() {
        return Some(false);
    }
    match make_transient(main, &crate::i18n::os_text(title)) {
        Ok(Some(window)) => {
            tracing::info!("window {title:?} (0x{window:x}): a dialog of the main window");
            Some(true)
        }
        Ok(None) | Err(Transient::MainHidden) => None,
        Err(Transient::X11(e)) => {
            tracing::warn!("window {title:?} couldn't be made a dialog of the main window: {e}");
            Some(false)
        }
    }
}

/// Why [`make_transient`] didn't.
#[cfg(target_os = "linux")]
enum Transient {
    /// The main window isn't shown.
    MainHidden,
    X11(String),
}

#[cfg(target_os = "linux")]
impl<E: std::error::Error> From<E> for Transient {
    fn from(e: E) -> Self {
        Transient::X11(e.to_string())
    }
}

/// [`belong_to_main`]'s work, on a connection of MDM's own: this process's top-level window
/// named `title` (the root window's child while the window manager hasn't framed it yet, in its
/// list of windows, `_NET_CLIENT_LIST`, once it has), made the transient of `main`. The window's
/// id once done; None when there is no such window yet.
#[cfg(target_os = "linux")]
fn make_transient(main: u32, title: &str) -> Result<Option<u32>, Transient> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, MapState, PropMode};
    use x11rb::wrapper::ConnectionExt as _;
    let (conn, screen) = x11rb::rust_connection::RustConnection::connect(None)?;
    let root = match conn.setup().roots.get(screen) {
        Some(s) => s.root,
        None => return Err(Transient::X11("no such screen".to_owned())),
    };
    if conn.get_window_attributes(main)?.reply()?.map_state != MapState::VIEWABLE {
        return Err(Transient::MainHidden);
    }
    let atom = |name: &[u8]| -> Result<u32, Transient> {
        Ok(conn.intern_atom(false, name)?.reply()?.atom)
    };
    let (pid_atom, name_atom, utf8) = (
        atom(b"_NET_WM_PID")?,
        atom(b"_NET_WM_NAME")?,
        atom(b"UTF8_STRING")?,
    );
    let me = std::process::id();
    let mut windows = conn.query_tree(root)?.reply()?.children;
    let managed = conn
        .get_property(
            false,
            root,
            atom(b"_NET_CLIENT_LIST")?,
            AtomEnum::WINDOW,
            0,
            4096,
        )?
        .reply()?;
    windows.extend(managed.value32().into_iter().flatten());
    for window in windows {
        if window == main {
            continue;
        }
        let pid = conn
            .get_property(false, window, pid_atom, AtomEnum::CARDINAL, 0, 1)?
            .reply()?;
        if pid.value32().and_then(|mut v| v.next()) != Some(me) {
            continue;
        }
        let name = conn
            .get_property(false, window, name_atom, utf8, 0, 1024)?
            .reply()?;
        if name.value != title.as_bytes() {
            continue;
        }
        conn.change_property32(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_TRANSIENT_FOR,
            AtomEnum::WINDOW,
            &[main],
        )?;
        let (kind, dialog) = (
            atom(b"_NET_WM_WINDOW_TYPE")?,
            atom(b"_NET_WM_WINDOW_TYPE_DIALOG")?,
        );
        conn.change_property32(PropMode::REPLACE, window, kind, AtomEnum::ATOM, &[dialog])?;
        // A round trip: both reached the server before the connection closes.
        conn.get_input_focus()?.reply()?;
        return Ok(Some(window));
    }
    Ok(None)
}

/// Linux, XWayland only: a window of MDM's was clicked while it hasn't the keyboard (winit
/// saw it lose the X input focus, or never get it), so the X server's input focus goes to it:
/// to the window under the pointer, when it is MDM's and the focus is elsewhere. A window manager
/// gives a clicked window the focus; Hyprland's (0.56) can leave the focus with another X11
/// window than the one it shows active, and never sets it again since it takes that one for
/// focused already: after another X11 program's window took the focus itself (Hyprland's revert
/// then does nothing), or after MDM's main window was hidden in the notification area and shown
/// again (the focus went with the window, and came back to none). Clicks kept working, keys went
/// elsewhere: File Properties' boxes took the caret, but no typing and no Ctrl+V. Keys reach
/// an X11 window only while the compositor gives XWayland the keyboard, so this never takes it
/// from another program. Native Wayland: the compositor alone decides, nothing to do. Plain
/// Xorg: the window manager's own focus rules stand (some keep the keyboard on a dialog while
/// the main window behind it is clicked), nothing to do either.
#[cfg(target_os = "linux")]
pub fn take_keyboard_on_click() {
    if !takes_keyboard_on_click(window_system()) || crate::offscreen() {
        return;
    }
    match keyboard_to_window_under_pointer() {
        Ok(Some(window)) => {
            tracing::info!("a window clicked without the keyboard (X11): given it (0x{window:x})");
        }
        Ok(None) => {}
        Err(e) => tracing::warn!("the clicked window couldn't be given the keyboard: {e}"),
    }
}

/// Whether [`take_keyboard_on_click`] acts under `ws`: only in XWayland, X11 windows in a
/// Wayland session (not native Wayland, not plain Xorg).
#[cfg(target_os = "linux")]
fn takes_keyboard_on_click(ws: &WindowSystem) -> bool {
    ws.x11_over_wayland && !ws.wayland
}

/// [`take_keyboard_on_click`]'s work, on a connection of MDM's own: the X input focus to this
/// process's window under the pointer, unless it has it. Some(window) when it was given.
#[cfg(target_os = "linux")]
fn keyboard_to_window_under_pointer() -> Result<Option<u32>, Box<dyn std::error::Error>> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, InputFocus};
    let (conn, screen) = x11rb::rust_connection::RustConnection::connect(None)?;
    let root = conn.setup().roots.get(screen).ok_or("no such screen")?.root;
    let pid_atom = conn.intern_atom(false, b"_NET_WM_PID")?.reply()?.atom;
    // Down from the root to the program's window under the pointer: XWayland's root holds it,
    // an X11 window manager's frame may (reparenting). The first with a process id is the one.
    let mut window = root;
    let mut ours = None;
    for _ in 0..8 {
        let child = conn.query_pointer(window)?.reply()?.child;
        if child == x11rb::NONE {
            break;
        }
        window = child;
        let pid = conn
            .get_property(false, window, pid_atom, AtomEnum::CARDINAL, 0, 1)?
            .reply()?
            .value32()
            .and_then(|mut v| v.next());
        if let Some(pid) = pid {
            ours = (pid == std::process::id()).then_some(window);
            break;
        }
    }
    let Some(window) = ours else {
        return Ok(None);
    };
    if conn.get_input_focus()?.reply()?.focus == window {
        return Ok(None);
    }
    // The time of now: the click that asks for it has just happened.
    conn.set_input_focus(InputFocus::PARENT, window, x11rb::CURRENT_TIME)?;
    // A round trip: the request reached the server before the connection closes.
    conn.get_input_focus()?.reply()?;
    Ok(Some(window))
}

/// Linux: the vendor OpenGL says it is (`GL_VENDOR`), with eframe's context current.
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
pub fn gl_vendor(gl: &eframe::glow::Context) -> String {
    use eframe::glow::{self, HasContext as _};
    // SAFETY: called while eframe makes the app, with its context current on this thread;
    // glGetString only reads the driver's strings.
    unsafe { gl.get_parameter_string(glow::VENDOR) }
}

/// Linux, X11 and XWayland (MDM's default): a menu's window as X11 menus are (GTK's, Qt's).
/// Override-redirect: no window manager manages it, so it opens exactly where it's placed (a
/// tiling compositor, sway, centred a managed one, #267), and compositors treat it as a menu:
/// Hyprland gives it no border and doesn't slide or pop it in as it does a new window (it only
/// fades it, as any X11 menu), where a managed one came down from the top of the screen (#277).
/// Its type says which menu it is (`menu_window_type`), for the compositors that style each.
/// Never activated either way: the main window keeps the keyboard. Native Wayland
/// (`MDM_WAYLAND=1`) ignores both, and draws its menus in the window (chrome::wayland_menus):
/// winit 0.30 has no popup windows (xdg_popup) there, so a window of its own would come up
/// wherever the compositor put it.
#[cfg(target_os = "linux")]
pub fn menu_window(
    builder: egui::ViewportBuilder,
    kind: crate::chrome::MenuKind,
) -> egui::ViewportBuilder {
    builder
        .with_override_redirect(true)
        .with_window_type(menu_window_type(kind))
}

/// The X11 window type (`_NET_WM_WINDOW_TYPE`) of a menu's window: the menu bar's are drop-down
/// menus, context menus popup menus, a drop-down list's choices a combo's.
#[cfg(target_os = "linux")]
fn menu_window_type(kind: crate::chrome::MenuKind) -> egui::X11WindowType {
    use crate::chrome::MenuKind;
    match kind {
        MenuKind::Bar => egui::X11WindowType::DropdownMenu,
        MenuKind::Context => egui::X11WindowType::PopupMenu,
        MenuKind::List => egui::X11WindowType::Combo,
    }
}

/// The family of distributions /etc/os-release (`os_release`) names: the index of its packages
/// in `WindowLib::packages`, and how it installs one.
#[cfg(target_os = "linux")]
fn installer(os_release: &str) -> Option<(usize, &'static str)> {
    let field = |key: &str| {
        os_release
            .lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
            .map(|v| v.trim().trim_matches(['"', '\'']).to_lowercase())
            .unwrap_or_default()
    };
    let ids = format!("{} {}", field("ID"), field("ID_LIKE"));
    let is = |name: &str| ids.split_whitespace().any(|id| id == name);
    if is("debian") || is("ubuntu") {
        Some((0, "sudo apt install"))
    } else if is("suse") || is("opensuse") || ids.contains("opensuse") {
        Some((2, "sudo zypper install"))
    } else if is("fedora") || is("rhel") || is("centos") {
        Some((1, "sudo dnf install"))
    } else if is("arch") {
        Some((3, "sudo pacman -S"))
    } else if is("alpine") {
        Some((4, "sudo apk add"))
    } else {
        None
    }
}

/// The command that installs `libs` on the distribution /etc/os-release (`os_release`) names;
/// None for one MDM doesn't know.
#[cfg(target_os = "linux")]
fn install_command(libs: &[&WindowLib], os_release: &str) -> Option<String> {
    let (family, command) = installer(os_release)?;
    let mut packages: Vec<&str> = Vec::new();
    for lib in libs {
        if !packages.contains(&lib.packages[family]) {
            packages.push(lib.packages[family]);
        }
    }
    Some(format!("{command} {}", packages.join(" ")))
}

/// What the system lacks for the windows, and how to install it, in the interface language
/// (#265): `opening` says the window can't open, else that X11's windows fell back to Wayland's.
#[cfg(target_os = "linux")]
pub fn missing_text(libs: &[&WindowLib], opening: bool) -> String {
    use crate::i18n::{fmt, ltr, t};
    let names: Vec<&str> = libs.iter().map(|l| l.names[0]).collect();
    let names = ltr(&names.join(", "));
    let what = if opening {
        // i18n: Linux, at start, on the terminal and in a message box: a library the window needs isn't installed; {libraries} = its file names (libxkbcommon-x11.so.0…), left as they are
        t("Mister Download Manager can't open its window: this system lacks {libraries}.")
    } else {
        // i18n: Linux, at start, on the terminal: the libraries an X11 window needs aren't installed, so the window opens through Wayland instead, where menus can't be placed under what was clicked; {libraries} = their file names, left as they are
        t(
            "Mister Download Manager's X11 window needs {libraries}, which this system lacks: it opens on Wayland instead, where its menus may open away from their titles.",
        )
    };
    let what = fmt(what, &[("libraries", &names)]);
    let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let how = match install_command(libs, &release) {
        Some(command) => fmt(
            // i18n: Linux, after a missing library's name: {command} = the terminal command that installs it ("sudo apt install libxkbcommon-x11-0"), left as it is
            t("To install what's missing: {command}"),
            &[("command", &ltr(&command))],
        ),
        // i18n: Linux, after a missing library's name, on a distribution MDM doesn't know
        None => t("Install what's missing from your distribution's packages.").to_owned(),
    };
    format!("{what}\n{how}")
}

/// Says `text` on the terminal, in the log and, when a display is there, in a message box
/// (zenity or kdialog, the first there): MDM's own window can't open.
#[cfg(target_os = "linux")]
pub fn tell_window_failed(text: &str) {
    eprintln!("{text}");
    tracing::error!("{text}");
    let title = "Mister Download Manager";
    // A program of the desktop's draws it: without isolates (#919).
    let text = &crate::i18n::os_text(text);
    let boxes: [(&str, Vec<&str>); 2] = [
        (
            "zenity",
            vec!["--error", "--no-markup", "--title", title, "--text", text],
        ),
        ("kdialog", vec!["--title", title, "--error", text]),
    ];
    for (tool, args) in boxes {
        let shown = Command::new(tool)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        // Not there, or it couldn't show (no display): the next one.
        if shown.is_ok_and(|s| s.code().is_some_and(|c| c != 255 && c != 127)) {
            return;
        }
    }
}

/// Linux: a tray host is there to show MDM's icon (a StatusNotifierWatcher on the session bus:
/// KDE, waybar's tray, GNOME's AppIndicator extension), #59. Without one (MangoWC, plain
/// window managers), closing the window would hide it where nothing can bring it back.
///
/// The window asks every frame, so the bus is asked on a thread of its own at most every 2 s
/// (crate::launch::Asked) and this answers what it said last; only the first answer is waited
/// for, at most a quarter of a second. A bus that doesn't answer reads as no tray host.
#[cfg(target_os = "linux")]
pub fn tray_host() -> bool {
    static ASKED: std::sync::LazyLock<crate::launch::Asked<(), bool>> =
        std::sync::LazyLock::new(Default::default);
    let has = || -> zbus::Result<bool> {
        let bus = zbus::blocking::connection::Builder::session()?
            .method_timeout(std::time::Duration::from_secs(5))
            .build()?;
        let dbus = zbus::blocking::fdo::DBusProxy::new(&bus)?;
        let name = zbus::names::BusName::try_from("org.kde.StatusNotifierWatcher")?;
        Ok(dbus.name_has_owner(name)?)
    };
    ASKED
        .get(
            &(),
            std::time::Duration::from_secs(2),
            std::time::Duration::from_millis(250),
            None,
            move |_| has().unwrap_or(false),
        )
        .unwrap_or(false)
}

/// The X11/XWayland monitor nearest `at`, in physical screen pixels, intersected with the
/// desktop's work area when available. Native Wayland cannot position these windows.
#[cfg(target_os = "linux")]
pub fn work_area(at: egui::Pos2) -> Option<egui::Rect> {
    if on_wayland() {
        return None;
    }
    // Dialogs can ask every frame. Refresh after a second so monitor/panel changes are picked
    // up without opening an X connection for every frame.
    type Areas = (std::time::Instant, Vec<egui::Rect>);
    static AREAS: std::sync::Mutex<Option<Areas>> = std::sync::Mutex::new(None);
    let mut cache = AREAS.lock().ok()?;
    if cache
        .as_ref()
        .is_none_or(|(when, _)| when.elapsed() >= std::time::Duration::from_secs(1))
    {
        *cache = Some((
            std::time::Instant::now(),
            x11_work_areas().unwrap_or_default(),
        ));
    }
    cache.as_ref()?.1.iter().copied().min_by(|a, b| {
        a.distance_sq_to_pos(at)
            .total_cmp(&b.distance_sq_to_pos(at))
    })
}

#[cfg(target_os = "linux")]
fn x11_work_areas() -> Result<Vec<egui::Rect>, Box<dyn std::error::Error>> {
    use x11rb::connection::Connection;
    use x11rb::protocol::{
        randr,
        xproto::{AtomEnum, ConnectionExt},
    };
    let (conn, screen) = x11rb::rust_connection::RustConnection::connect(None)?;
    let screen = &conn.setup().roots[screen];
    let rect = |x: f32, y: f32, w: f32, h: f32| {
        egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h))
    };
    let mut areas: Vec<_> = randr::get_monitors(&conn, screen.root, true)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|reply| {
            reply
                .monitors
                .into_iter()
                .filter(|m| m.width > 0 && m.height > 0)
                .map(|m| rect(m.x as f32, m.y as f32, m.width as f32, m.height as f32))
                .collect()
        })
        .unwrap_or_default();
    if areas.is_empty() {
        areas.push(rect(
            0.0,
            0.0,
            screen.width_in_pixels as f32,
            screen.height_in_pixels as f32,
        ));
    }
    let property = |name: &[u8]| -> Result<Vec<u32>, Box<dyn std::error::Error>> {
        let atom = conn.intern_atom(true, name)?.reply()?.atom;
        if atom == x11rb::NONE {
            return Ok(Vec::new());
        }
        let reply = conn
            .get_property(false, screen.root, atom, AtomEnum::CARDINAL, 0, 4096)?
            .reply()?;
        Ok(reply.value32().map(|v| v.collect()).unwrap_or_default())
    };
    // Some compositors (including Hyprland) publish one work area without a desktop index.
    let desktop = property(b"_NET_CURRENT_DESKTOP")?
        .first()
        .copied()
        .unwrap_or(0) as usize;
    let work = property(b"_NET_WORKAREA")?;
    if let Some(v) = desktop.checked_mul(4).and_then(|i| work.get(i..i + 4)) {
        let work = rect(
            v[0] as i32 as f32,
            v[1] as i32 as f32,
            v[2] as f32,
            v[3] as f32,
        );
        for area in &mut areas {
            let clipped = area.intersect(work);
            if clipped.is_positive() {
                *area = clipped;
            }
        }
    }
    Ok(areas)
}

/// `win32::on_a_screen`: winit has no monitor list before the window exists, so a saved
/// position is trusted (the window manager keeps windows on screen on Linux and macOS).
pub fn on_a_screen(_x: i32, _y: i32) -> bool {
    true
}

// ---- Dock progress (sysprogress.rs, #1777) ----------------------------------------------------

/// `win32::taskbar_progress` on Linux and macOS: the running downloads' progress on MDM's icon
/// in the dock, cleared with `None`. Linux docks that read the launcher interface show it (Ubuntu
/// Dock and Dash to Dock, KDE Plasma's task manager, Latte, Plank); others show nothing, as
/// before. macOS draws it on MDM's Dock icon. Called every tick; only changes reach the system.
pub fn dock_progress(progress: Option<f64>) {
    thread_local! {
        static SHOWN: std::cell::RefCell<crate::sysprogress::Shown> =
            const { std::cell::RefCell::new(crate::sysprogress::Shown::new()) };
    }
    // During the thread's exit the cache may already be gone: nothing left to show then.
    let _ = SHOWN.try_with(|shown| shown.borrow_mut().update(progress, show_dock_progress));
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn show_dock_progress(_value: Option<u32>) -> bool {
    true
}

/// Linux: Unity's launcher interface (`com.canonical.Unity.LauncherEntry`), which the docks
/// read: an `Update` signal naming MDM's desktop entry, with `progress` (0 to 1) and
/// `progress-visible`. Sent from a thread of its own, since a stalled bus must not hold up the
/// window; it sends only the latest value, and sends a shown one again every few seconds for a
/// dock that started (or restarted) after it. When MDM ends, its bus name goes away and the docks
/// drop its progress themselves.
#[cfg(target_os = "linux")]
fn show_dock_progress(value: Option<u32>) -> bool {
    use std::sync::mpsc;
    static SENDER: std::sync::OnceLock<mpsc::Sender<Option<u32>>> = std::sync::OnceLock::new();
    let sender = SENDER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Option<u32>>();
        let _ = std::thread::Builder::new()
            .name("dock-progress".into())
            .spawn(move || {
                if let Err(e) = launcher_entry_loop(&rx) {
                    tracing::info!("dock progress: stopped ({e})");
                }
            });
        tx
    });
    // A thread that found no bus has ended: this fails, and the next tick tries again (cheaply).
    sender.send(value).is_ok()
}

#[cfg(target_os = "linux")]
fn launcher_entry_loop(rx: &std::sync::mpsc::Receiver<Option<u32>>) -> zbus::Result<()> {
    use std::sync::mpsc::RecvTimeoutError;
    use zbus::zvariant::Value;
    const AGAIN: std::time::Duration = std::time::Duration::from_secs(5);
    let conn = zbus::blocking::Connection::session()?;
    let uri = format!("application://{}", desktop_entry_id());
    let mut last: Option<u32> = None;
    loop {
        let mut value = match rx.recv_timeout(AGAIN) {
            Ok(value) => value,
            // Nothing new: a shown bar again, for a dock that wasn't listening.
            Err(RecvTimeoutError::Timeout) if last.is_some() => last,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        // Only the latest value matters.
        while let Ok(newer) = rx.try_recv() {
            value = newer;
        }
        let fraction = f64::from(value.unwrap_or(0)) / f64::from(crate::sysprogress::STEPS);
        let properties: std::collections::HashMap<&str, Value> = [
            ("progress", Value::from(fraction)),
            ("progress-visible", Value::from(value.is_some())),
        ]
        .into_iter()
        .collect();
        conn.emit_signal(
            None::<&str>,
            "/com/canonical/unity/launcherentry/misterdownloadmanager",
            "com.canonical.Unity.LauncherEntry",
            "Update",
            &(uri.as_str(), properties),
        )?;
        last = value;
    }
}

/// The desktop entry the docks know MDM by: `misterdownloadmanager.desktop`, the one the packages
/// install (tools/installer/build-linux.sh), unless the launcher that started this very process
/// named another (GLib's launchers, GNOME's among them, say which entry they started: an AppImage
/// manager's renamed copy, for one). Only for this process: a terminal opened from the dock passes
/// its own entry on to whatever runs in it.
#[cfg(target_os = "linux")]
fn desktop_entry_id() -> String {
    launched_entry(
        std::env::var_os("GIO_LAUNCHED_DESKTOP_FILE").as_deref(),
        std::env::var("GIO_LAUNCHED_DESKTOP_FILE_PID")
            .ok()
            .as_deref(),
        std::process::id(),
    )
    .unwrap_or_else(|| format!("{}.desktop", crate::APP_ID))
}

#[cfg(any(target_os = "linux", test))]
fn launched_entry(file: Option<&std::ffi::OsStr>, pid: Option<&str>, ours: u32) -> Option<String> {
    if pid?.trim().parse::<u32>().ok()? != ours {
        return None;
    }
    let name = Path::new(file?).file_name()?.to_str()?;
    (name.len() > ".desktop".len() && name.ends_with(".desktop")).then(|| name.to_owned())
}

/// macOS: MDM's Dock icon with a bar along its bottom (the tile's content view, drawn by
/// `display`); `None` gives the tile back its plain icon. AppKit on the main thread only, as
/// [`ns_app`] says: elsewhere there is nothing to draw.
#[cfg(target_os = "macos")]
fn show_dock_progress(value: Option<u32>) -> bool {
    use objc2::MainThreadOnly as _;
    use objc2::rc::Retained;
    use objc2_app_kit::{
        NSApplication, NSImageView, NSProgressIndicator, NSProgressIndicatorStyle, NSView,
    };
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    type Views = Option<(Retained<NSImageView>, Retained<NSProgressIndicator>)>;
    thread_local! {
        static VIEWS: std::cell::RefCell<Views> = const { std::cell::RefCell::new(None) };
    }
    let Some(mtm) = objc2::MainThreadMarker::new() else {
        return true;
    };
    let app = NSApplication::sharedApplication(mtm);
    let tile = app.dockTile();
    let Some(value) = value else {
        tile.setContentView(None);
        tile.display();
        return true;
    };
    VIEWS.with_borrow_mut(|views| {
        if views.is_none() {
            let Some(icon) = app.applicationIconImage() else {
                return;
            };
            let size = tile.size();
            let view = NSImageView::imageViewWithImage(&icon, mtm);
            view.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), size));
            // Along the bottom (AppKit's views count up from there), inside the icon's margin.
            let bar_frame = NSRect::new(
                NSPoint::new(size.width * 0.1, size.height * 0.06),
                NSSize::new(size.width * 0.8, size.height * 0.14),
            );
            let bar =
                NSProgressIndicator::initWithFrame(NSProgressIndicator::alloc(mtm), bar_frame);
            bar.setStyle(NSProgressIndicatorStyle::Bar);
            bar.setIndeterminate(false);
            bar.setMinValue(0.0);
            bar.setMaxValue(f64::from(crate::sysprogress::STEPS));
            view.addSubview(&bar);
            *views = Some((view, bar));
        }
        if let Some((view, bar)) = views.as_ref() {
            bar.setDoubleValue(f64::from(value));
            let view: &NSView = view;
            tile.setContentView(Some(view));
            tile.display();
        }
    });
    true
}

// ---- File icons (fileicons.rs) -----------------------------------------------------------------

/// `win32::file_icon` on Linux: the desktop icon theme's file for a type, as its file manager
/// shows it (xdgicons.rs): the type's MIME type from shared-mime-info, its icon names, looked up
/// in the desktop's theme (read once: KDE's kdeglobals, GNOME's gsettings, GTK's settings.ini),
/// the themes it inherits, Adwaita and Breeze when installed, then hicolor. None when no theme
/// has one (fileicons.rs then draws Tango's).
#[cfg(target_os = "linux")]
pub fn file_icon(what: &crate::fileicons::What, px: u32) -> Option<crate::fileicons::Native> {
    use crate::fileicons::{Native, What};
    let (mime, icons) = icon_lookup();
    let names = match what {
        What::Folder => vec!["folder".to_string()],
        What::FolderOpen => vec!["folder-open".to_string(), "folder".to_string()],
        What::File(ext) => {
            let found = ext
                .as_ref()
                .and_then(|e| mime.mime_for(&format!("file.{e}")));
            mime.icon_names(found.unwrap_or("application/octet-stream"))
        }
    };
    icons.find(&names, px).map(Native::File)
}

/// The MIME database and the desktop's icon themes, read once: started at start-up by
/// [`prepare_file_icons`], off the window's thread (it asks `gsettings`, #222).
#[cfg(target_os = "linux")]
fn icon_lookup() -> &'static (crate::xdgicons::MimeDb, crate::xdgicons::Icons) {
    use crate::xdgicons::{Dirs, Icons, MimeDb};
    static LOOKUP: std::sync::OnceLock<(MimeDb, Icons)> = std::sync::OnceLock::new();
    LOOKUP.get_or_init(|| {
        let var = |n: &str| std::env::var(n).ok();
        let dirs = Dirs::new(
            var("HOME").as_deref(),
            var("XDG_DATA_HOME").as_deref(),
            var("XDG_DATA_DIRS").as_deref(),
        );
        let kde = var("XDG_CURRENT_DESKTOP").is_some_and(|d| d.to_uppercase().contains("KDE"));
        let theme = icon_theme(kde);
        tracing::info!("file icons: the {:?} icon theme", theme);
        let default = if kde { "breeze" } else { "Adwaita" };
        let themes = [theme.as_deref().unwrap_or(default), "Adwaita", "breeze"];
        (MimeDb::load(&dirs.data), Icons::new(&dirs.icons, &themes))
    })
}

/// MDM's one-colour tray icon, by its name in the icon themes (#2665): MDM's artwork in one
/// colour (`crates/app/assets/icons/app/mdm-symbolic.svg`), which the packages install as
/// hicolor's `scalable/apps/misterdownloadmanager-symbolic.svg` (tools/installer/build-linux.sh).
/// Linux only: macOS's menu bar draws its own template image, not a themed icon by name.
#[cfg(target_os = "linux")]
pub const TRAY_SYMBOLIC: &str = "misterdownloadmanager-symbolic";

/// The icon name the tray icon is given instead of MDM's colour picture (#2665): [`TRAY_SYMBOLIC`],
/// which the desktop's tray draws in the panel's own colour, light or dark, as it draws the
/// other programs' icons there; or None, and the tray shows MDM's colour icon as before:
/// - on a desktop whose tray isn't known to draw such an icon in the panel's colour
///   ([`tray_recolours`]): it would stay grey there;
/// - in a Flatpak, whose icons the desktop finds only under the application's own id;
/// - when no icon theme folder has it (an AppImage, the tar.gz: their files aren't where the
///   desktop's tray looks), as the tray would then draw no icon at all.
///
/// Reads the icon themes ([`icon_lookup`], which may ask `gsettings`): on the tray's own thread.
#[cfg(target_os = "linux")]
pub fn tray_icon_name() -> Option<&'static str> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let why_not = if Path::new("/.flatpak-info").exists() {
        Some("in a Flatpak")
    } else if !tray_recolours(&desktop) {
        Some("this desktop's tray may not draw it in the panel's colour")
    } else if icon_lookup()
        .1
        .find(&[TRAY_SYMBOLIC.to_owned()], 22)
        .is_none()
    {
        Some("not in an icon theme folder")
    } else {
        None
    };
    match why_not {
        None => {
            tracing::info!("tray icon: {TRAY_SYMBOLIC}, in the panel's colour ({desktop})");
            Some(TRAY_SYMBOLIC)
        }
        Some(why) => {
            tracing::info!("tray icon: MDM's colour icon, not {TRAY_SYMBOLIC}: {why} ({desktop})");
            None
        }
    }
}

/// Whether the trays of the desktop `desktops` (`XDG_CURRENT_DESKTOP`, a `:`-separated list) draw
/// a one-colour (symbolic) icon in the panel's text colour: KDE Plasma (its colour scheme's
/// text colour, `ColorScheme-Text`) and GNOME's AppIndicator extension (a `-symbolic` name,
/// seen on the lab's Ubuntu). Other trays may draw it grey on any panel, so they keep
/// MDM's colour icon until one is seen to.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn tray_recolours(desktops: &str) -> bool {
    desktops
        .split(':')
        .any(|d| matches!(d.trim().to_lowercase().as_str(), "kde" | "gnome"))
}

/// Read the file icons' themes while the window opens ([`icon_lookup`]); the list's first
/// icons only wait for what is still being read.
#[cfg(target_os = "linux")]
pub fn prepare_file_icons() {
    let _ = std::thread::Builder::new()
        .name("file-icons".into())
        .spawn(|| {
            icon_lookup();
        });
}

/// The desktop's icon theme name: KDE's (`kdeglobals` [Icons] Theme) first on KDE, else GNOME's
/// (`gsettings`), then GTK's `settings.ini`.
#[cfg(target_os = "linux")]
fn icon_theme(kde: bool) -> Option<String> {
    use crate::xdgicons::ini_value;
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    let read = |rel: &str| std::fs::read_to_string(config.join(rel)).ok();
    let kdeglobals = || ini_value(&read("kdeglobals")?, "Icons", "Theme");
    let gnome = || {
        let out = crate::launch::output_within(
            Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "icon-theme"]),
            std::time::Duration::from_secs(2),
        )?;
        let name = String::from_utf8_lossy(&out.stdout)
            .trim()
            .trim_matches('\'')
            .to_string();
        (out.status.success() && !name.is_empty()).then_some(name)
    };
    let gtk = || {
        ["gtk-4.0/settings.ini", "gtk-3.0/settings.ini"]
            .iter()
            .find_map(|f| ini_value(&read(f)?, "Settings", "gtk-icon-theme-name"))
    };
    if kde {
        kdeglobals().or_else(gnome).or_else(gtk)
    } else {
        gnome().or_else(gtk).or_else(kdeglobals)
    }
}

/// `win32::file_icon` on macOS: Finder's icon for a type (NSWorkspace), drawn at `px` pixels
/// into a bitmap of our own (AppKit picks the icon's picture made for that size).
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn file_icon(what: &crate::fileicons::What, px: u32) -> Option<crate::fileicons::Native> {
    use crate::fileicons::{Native, What};
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::NSString;
    // An extension, or a type identifier where there is none.
    let ty = match what {
        // Finder has no open folder of its own: its folder.
        What::Folder | What::FolderOpen => "public.folder".to_string(),
        What::File(Some(ext)) => ext.clone(),
        What::File(None) => "public.data".to_string(),
    };
    let side = px.clamp(1, 1024) as usize;
    objc2::rc::autoreleasepool(|_| {
        #[allow(deprecated)] // iconForContentType needs a UTType; this takes the extension as is.
        let image = NSWorkspace::sharedWorkspace().iconForFileType(&NSString::from_str(&ty));
        let rgba = ns_image_rgba(&image, side)?;
        Some(Native::Rgba {
            side: side as u32,
            rgba,
            premultiplied: true,
        })
    })
}

/// `image` drawn at `side` pixels square into a bitmap of our own (AppKit picks its picture made
/// for that size), as premultiplied RGBA.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn ns_image_rgba(image: &objc2_app_kit::NSImage, side: usize) -> Option<Vec<u8>> {
    use objc2::AllocAnyThread as _;
    use objc2_app_kit::{NSBitmapImageRep, NSDeviceRGBColorSpace, NSGraphicsContext};
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    {
        // SAFETY: no planes, so the bitmap allocates and owns its pixels: 8-bit RGBA, packed rows
        // (0 lets it choose the row length and bits per pixel). The colour space name is AppKit's
        // own constant.
        let rep = unsafe {
            NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(),
                std::ptr::null_mut(),
                side as isize,
                side as isize,
                8,
                4,
                true,
                false,
                NSDeviceRGBColorSpace,
                0,
                0,
            )
        }?;
        let gc = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
        NSGraphicsContext::saveGraphicsState_class();
        NSGraphicsContext::setCurrentContext(Some(&gc));
        let edge = side as f64;
        image.drawInRect(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(edge, edge)));
        gc.flushGraphics();
        NSGraphicsContext::restoreGraphicsState_class();
        let row = rep.bytesPerRow() as usize;
        let data = rep.bitmapData();
        if data.is_null() || row < side * 4 {
            return None;
        }
        let mut rgba = Vec::with_capacity(side * side * 4);
        for y in 0..side {
            // SAFETY: the bitmap holds `side` rows of `row` bytes, alive while `rep` is.
            rgba.extend_from_slice(unsafe {
                std::slice::from_raw_parts(data.add(y * row), side * 4)
            });
        }
        Some(rgba)
    }
}

/// Cra's Finder icon at `px` pixels, when it is installed in either Applications folder.
#[cfg(target_os = "macos")]
pub fn cra_icon(px: u32) -> Option<Vec<u8>> {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::NSString;
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let app = [
        PathBuf::from("/Applications/Cra.app"),
        home.join("Applications/Cra.app"),
    ]
    .into_iter()
    .find(|path| path.exists())?;
    let side = px.clamp(1, 512) as usize;
    objc2::rc::autoreleasepool(|_| {
        let icon = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(app.to_str()?));
        let mut rgba = ns_image_rgba(&icon, side)?;
        if rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[3] > 128)
            .count()
            < 2 * side
        {
            return None;
        }
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let alpha = u16::from(pixel[3]);
            for channel in &mut pixel[..3] {
                if let Some(value) = (u16::from(*channel) * 255 + alpha / 2).checked_div(alpha) {
                    *channel = value.min(255) as u8;
                }
            }
        }
        let image = image::RgbaImage::from_raw(side as u32, side as u32, rgba)?;
        let mut png = std::io::Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png).ok()?;
        Some(png.into_inner())
    })
}

// ---- Thumbnails (preview.rs, #1368) -------------------------------------------------------------

/// `win32::thumbnail` on macOS: Finder's icon for the file itself (NSWorkspace `iconForFile`: a
/// program's own, a folder's custom one), drawn at `px` pixels, marked as an icon. Not Quick
/// Look's picture of the file's content: that is QuickLookThumbnailing's QLThumbnailGenerator,
/// which answers later through a completion block, a framework MDM's macOS code doesn't bind
/// (it would bring objc2's QuickLookThumbnailing and block2 bindings), with no Mac at hand to
/// try it on. The pane shows the file's icon there instead.
#[cfg(target_os = "macos")]
pub fn thumbnail(path: &Path, px: u32) -> Option<crate::preview::Picture> {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::NSString;
    let side = px.clamp(16, 512) as usize;
    let path = path.to_str()?;
    objc2::rc::autoreleasepool(|_| {
        let image = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(path));
        let rgba = ns_image_rgba(&image, side)?;
        Some(crate::preview::Picture {
            w: side as u32,
            h: side as u32,
            rgba,
            premultiplied: true,
            icon: true,
        })
    })
}

/// `win32::thumbnail` on Linux: the picture the desktop's file manager made of the file (the
/// freedesktop thumbnail cache, GNOME's and KDE's), else one made here: a photo decoded and
/// scaled down, a video's frame through the ffmpeg MDM uses for videos. None: the type's icon.
#[cfg(target_os = "linux")]
pub fn thumbnail(path: &Path, px: u32) -> Option<crate::preview::Picture> {
    cached_thumbnail(path, px)
        .or_else(|| decoded_picture(path, px))
        .or_else(|| video_frame(path, px))
}

/// The Thumbnail Managing Standard's cache (`$XDG_CACHE_HOME/thumbnails`, `~/.cache/thumbnails`):
/// the file's picture at the smallest size there at least `px`, else the largest, only one made
/// from the file as it is now (its `Thumb::MTime` the file's date).
#[cfg(target_os = "linux")]
fn cached_thumbnail(path: &Path, px: u32) -> Option<crate::preview::Picture> {
    use std::os::unix::ffi::OsStrExt;
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(path)
    };
    let mtime = std::fs::metadata(&path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?
        .join("thumbnails");
    let name =
        crate::preview::thumbnail_name(&crate::preview::thumbnail_uri(path.as_os_str().as_bytes()));
    let mut sizes = [
        ("normal", 128u32),
        ("large", 256),
        ("x-large", 512),
        ("xx-large", 1024),
    ];
    // The smallest at least as large as asked first, then the larger ones, then the smaller.
    sizes.sort_by_key(|(_, s)| {
        if *s >= px {
            (0, *s)
        } else {
            (1, u32::MAX - *s)
        }
    });
    sizes.iter().find_map(|(dir, _)| {
        let file = cache.join(dir).join(&name);
        if std::fs::metadata(&file).ok()?.len() > 16 << 20 {
            return None;
        }
        let bytes = std::fs::read(&file).ok()?;
        let made = crate::preview::png_text(&bytes, "Thumb::MTime")?;
        // Seconds; some writers add a fraction.
        if made.trim().parse::<f64>().ok()? as u64 != mtime {
            return None;
        }
        let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?;
        rgba_picture(img.to_rgba8())
    })
}

/// A photo the desktop has no thumbnail of, decoded here and made `px` on its longer side, within
/// limits (a huge picture is left to its icon).
#[cfg(target_os = "linux")]
fn decoded_picture(path: &Path, px: u32) -> Option<crate::preview::Picture> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp"
    ) {
        return None;
    }
    if std::fs::metadata(path).ok()?.len() > 200 << 20 {
        return None;
    }
    let mut reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    limits.max_alloc = Some(512 << 20);
    reader.limits(limits);
    let img = reader.decode().ok()?;
    rgba_picture(img.thumbnail(px, px).to_rgba8())
}

/// A video's frame a few seconds in (its first when it is shorter), made by ffmpeg (the person's
/// own, MDM's or the system's, as videos use) as a PNG on its output, `px` on its longer side.
#[cfg(target_os = "linux")]
fn video_frame(path: &Path, px: u32) -> Option<crate::preview::Picture> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "mp4"
            | "mkv"
            | "webm"
            | "mov"
            | "avi"
            | "m4v"
            | "wmv"
            | "flv"
            | "mpg"
            | "mpeg"
            | "ts"
            | "3gp"
            | "ogv"
    ) {
        return None;
    }
    let ffmpeg = mdm_tools::tools_dir()
        .as_deref()
        .and_then(mdm_tools::ffmpeg::installed)?;
    let scale = format!("scale={px}:{px}:force_original_aspect_ratio=decrease");
    ["3", "0"].iter().find_map(|at| {
        let mut cmd = Command::new(&ffmpeg.exe);
        cmd.args(["-nostdin", "-v", "error", "-ss", at, "-i"])
            .arg(path)
            .args([
                "-frames:v",
                "1",
                "-vf",
                &scale,
                "-f",
                "image2pipe",
                "-c:v",
                "png",
                "-",
            ]);
        let out = crate::launch::output_within(&mut cmd, std::time::Duration::from_secs(15))?;
        if !out.stdout.starts_with(b"\x89PNG") {
            return None;
        }
        let img = image::load_from_memory_with_format(&out.stdout, image::ImageFormat::Png).ok()?;
        rgba_picture(img.to_rgba8())
    })
}

#[cfg(target_os = "linux")]
fn rgba_picture(img: image::RgbaImage) -> Option<crate::preview::Picture> {
    let (w, h) = img.dimensions();
    (w > 0 && h > 0).then(|| crate::preview::Picture {
        w,
        h,
        rgba: img.into_raw(),
        premultiplied: false,
        icon: false,
    })
}

/// macOS hands an app what it should open (a .torrent double-clicked in Finder or dropped on
/// MDM's icon in the Dock, a magnet link clicked in a browser) as Apple events, not on its
/// command line, also to an MDM already running (#698). These receive them and send each one
/// down the command channel, as a .torrent or magnet link on Windows' or Linux's command line
/// goes (`mdm_ipc::parse_args`): Add torrent opens for it. The app's Info.plist
/// (tools/installer/build-macos.sh) tells macOS that MDM opens them.
///
/// The same goes for MDM opened again while it runs (#1125): a click on its icon in the Dock,
/// or MDM.app opened from Finder, Launchpad or Spotlight. macOS starts no second copy for that:
/// it sends the running one a reopen event, which brings the main window back as a second start
/// does on Windows and Linux. So a window closed into the Dock always has its way back.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub mod open_events {
    use std::ffi::c_void;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Sender;

    use objc2::rc::Retained;
    use objc2::{DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_foundation::{
        NSAppleEventDescriptor, NSAppleEventManager, NSNotification, NSNotificationCenter,
        NSObject, NSString,
    };

    /// Apple event codes (four characters): open documents, get URL, and an event's direct
    /// object (the files, the link).
    const CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
    const OPEN_DOCUMENTS: u32 = u32::from_be_bytes(*b"odoc");
    const INTERNET_EVENT_CLASS: u32 = u32::from_be_bytes(*b"GURL");
    const GET_URL: u32 = u32::from_be_bytes(*b"GURL");
    const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");
    /// kAEReopenApplication: the app opened again while it runs (its icon in the Dock clicked).
    const REOPEN: u32 = u32::from_be_bytes(*b"rapp");

    /// Whether MDM receives the reopen event (its handler is installed as the app starts).
    static REOPENS: AtomicBool = AtomicBool::new(false);

    pub struct Ivars {
        tx: Sender<mdm_ipc::Incoming>,
        wake: Arc<dyn Fn() + Send + Sync>,
    }

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and OpenEvents doesn't implement Drop.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "MDMOpenEvents"]
        #[ivars = Ivars]
        pub struct OpenEvents;

        impl OpenEvents {
            /// AppKit installs its own handlers as the app starts, and dispatches the events
            /// that launched it after this notification: Apple's moment for an app's own
            /// handlers (installed earlier, AppKit's would replace them).
            #[unsafe(method(willFinishLaunching:))]
            fn will_finish_launching(&self, _note: &NSNotification) {
                let manager = NSAppleEventManager::sharedAppleEventManager();
                // SAFETY: both selectors are this class's, taking (event, reply) as the manager
                // calls them; the handler lives as long as MDM (`start`). The event codes are
                // AEEventClass and AEEventID, 32-bit codes.
                unsafe {
                    let _: () = msg_send![&*manager, setEventHandler: self,
                        andSelector: sel!(openDocuments:withReplyEvent:),
                        forEventClass: CORE_EVENT_CLASS, andEventID: OPEN_DOCUMENTS];
                    let _: () = msg_send![&*manager, setEventHandler: self,
                        andSelector: sel!(getURL:withReplyEvent:),
                        forEventClass: INTERNET_EVENT_CLASS, andEventID: GET_URL];
                    // In AppKit's place: its own handler brings back a minimized window, not
                    // one closed into the Dock (ordered out).
                    let _: () = msg_send![&*manager, setEventHandler: self,
                        andSelector: sel!(reopen:withReplyEvent:),
                        forEventClass: CORE_EVENT_CLASS, andEventID: REOPEN];
                }
                REOPENS.store(true, Ordering::Release);
            }

            #[unsafe(method(openDocuments:withReplyEvent:))]
            fn open_documents(
                &self,
                event: &NSAppleEventDescriptor,
                _reply: &NSAppleEventDescriptor,
            ) {
                for path in direct_object(event).map(|l| file_paths(&l)).unwrap_or_default() {
                    self.hand(path);
                }
            }

            #[unsafe(method(getURL:withReplyEvent:))]
            fn get_url(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
                if let Some(link) = direct_object(event).and_then(|d| link(&d)) {
                    self.hand(link);
                }
            }

            /// Opened again (its icon in the Dock clicked): a plain second start, which brings
            /// the main window back in front, hidden or minimized.
            #[unsafe(method(reopen:withReplyEvent:))]
            fn reopen(&self, _event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
                tracing::info!("opened again from the system (the Dock): the window comes back");
                let _ = self.ivars().tx.send(mdm_ipc::Incoming {
                    cmd: mdm_ipc::Command::default(),
                    reply: None,
                });
                (self.ivars().wake)();
            }
        }
    );

    /// Whether a click on MDM's icon in the Dock brings a hidden main window back: the reopen
    /// event's handler is in place. Closing can then leave the window in the Dock, as Mac apps
    /// do, whether the menu bar shows MDM's icon or not.
    pub fn dock_reopens() -> bool {
        REOPENS.load(Ordering::Acquire)
    }

    impl OpenEvents {
        /// A .torrent's path or a magnet link to the app, as its command line would.
        fn hand(&self, item: String) {
            match mdm_ipc::parse_args(std::slice::from_ref(&item)) {
                Some(cmd) => {
                    tracing::info!("opened from the system: {item}");
                    let _ = self.ivars().tx.send(mdm_ipc::Incoming { cmd, reply: None });
                    (self.ivars().wake)();
                }
                None => tracing::info!("opened from the system, not a torrent: {item}"),
            }
        }
    }

    /// Receive the open-documents and get-URL events from now on (`app` calls it on the main
    /// thread, before the window's event loop starts).
    pub fn start(tx: Sender<mdm_ipc::Incoming>, wake: Arc<dyn Fn() + Send + Sync>) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let this = OpenEvents::alloc(mtm).set_ivars(Ivars { tx, wake });
        // SAFETY: NSObject's init, on the object just allocated with its ivars set.
        let this: Retained<OpenEvents> = unsafe { msg_send![super(this), init] };
        let name = NSString::from_str("NSApplicationWillFinishLaunchingNotification");
        // SAFETY: the selector is this class's and takes the notification.
        unsafe {
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                &this,
                sel!(willFinishLaunching:),
                Some(&*name),
                None,
            );
        }
        // Neither the notification centre nor the event manager keeps its observer or handler:
        // this one lives as long as MDM.
        std::mem::forget(this);
    }

    /// The app's identifier and the .torrent file type, as Info.plist names them
    /// (tools/installer/build-macos.sh).
    pub const BUNDLE_ID: &str = "io.github.anefzaoui.misterdownloadmanager";
    pub const TORRENT_TYPE: &str = "org.bittorrent.torrent";

    #[link(name = "CoreServices", kind = "framework")]
    unsafe extern "C" {
        fn LSSetDefaultHandlerForURLScheme(scheme: *const c_void, bundle_id: *const c_void) -> i32;
        fn LSSetDefaultRoleHandlerForContentType(
            content_type: *const c_void,
            role: u32,
            bundle_id: *const c_void,
        ) -> i32;
        fn LSCopyDefaultRoleHandlerForContentType(
            content_type: *const c_void,
            role: u32,
        ) -> *mut c_void;
    }

    /// Is this app Launch Services' default for .torrent files (`unix::torrent_handler_is_ours`)?
    pub fn is_default() -> bool {
        let torrent = NSString::from_str(TORRENT_TYPE);
        // kLSRolesAll, as `make_default` sets it.
        const ALL_ROLES: u32 = 0xFFFF_FFFF;
        // SAFETY: NSString is toll-free bridged to CFString. A Copy function's result is ours to
        // release, which Retained does; null (no default) is None.
        let handler = unsafe {
            Retained::from_raw(
                LSCopyDefaultRoleHandlerForContentType(cf(&torrent), ALL_ROLES).cast::<NSString>(),
            )
        };
        handler.is_some_and(|h| h.to_string().eq_ignore_ascii_case(BUNDLE_ID))
    }

    /// MDM the default app for magnet links (unless `magnets` is false, #2669) and .torrent
    /// files (Torrent settings' switch). A copy started outside its app (`cargo run`) has
    /// nothing to register: the log says so.
    pub fn make_default(magnets: bool) {
        let id = NSString::from_str(BUNDLE_ID);
        let scheme = NSString::from_str("magnet");
        let torrent = NSString::from_str(TORRENT_TYPE);
        // kLSRolesAll: viewer, editor, shell.
        const ALL_ROLES: u32 = 0xFFFF_FFFF;
        // SAFETY: NSString is toll-free bridged to CFString; the strings outlive the calls.
        let (magnet, file) = unsafe {
            (
                if magnets {
                    LSSetDefaultHandlerForURLScheme(cf(&scheme), cf(&id))
                } else {
                    0
                },
                LSSetDefaultRoleHandlerForContentType(cf(&torrent), ALL_ROLES, cf(&id)),
            )
        };
        if magnet != 0 || file != 0 {
            tracing::info!(
                "torrents: Launch Services didn't take MDM for magnet links ({magnet}) or                  .torrent files ({file})"
            );
        }
    }

    fn cf(s: &NSString) -> *const c_void {
        (s as *const NSString).cast()
    }

    fn direct_object(event: &NSAppleEventDescriptor) -> Option<Retained<NSAppleEventDescriptor>> {
        // SAFETY: paramDescriptorForKeyword: takes an AEKeyword (a 32-bit code).
        unsafe { msg_send![event, paramDescriptorForKeyword: DIRECT_OBJECT] }
    }

    /// The paths of an open-documents event's files (a list, numbered from 1, of file URLs or
    /// aliases).
    pub fn file_paths(list: &NSAppleEventDescriptor) -> Vec<String> {
        (1..=list.numberOfItems())
            .filter_map(|i| list.descriptorAtIndex(i))
            .filter_map(|d| d.fileURLValue())
            .filter_map(|u| u.path())
            .map(|p| p.to_string())
            .collect()
    }

    /// A get-URL event's link.
    pub fn link(d: &NSAppleEventDescriptor) -> Option<String> {
        d.stringValue()
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use objc2_foundation::NSURL;

        /// #698: the files of an open-documents event, as Finder sends them, and a magnet
        /// link's get-URL event become what MDM's command line takes.
        #[test]
        fn finder_events_become_commands() {
            let list = NSAppleEventDescriptor::listDescriptor();
            let files = [
                "/Users/me/Downloads/debian.iso.torrent",
                "/tmp/a b/ü.torrent",
            ];
            for (i, p) in files.iter().enumerate() {
                let url = NSURL::fileURLWithPath(&NSString::from_str(p));
                list.insertDescriptor_atIndex(
                    &NSAppleEventDescriptor::descriptorWithFileURL(&url),
                    i as isize + 1,
                );
            }
            let paths = file_paths(&list);
            // A file URL's path comes back as the file system spells it: `ü` decomposed (u and
            // its diaeresis), the same file to every macOS call that opens it.
            assert_eq!(
                paths,
                [
                    "/Users/me/Downloads/debian.iso.torrent",
                    "/tmp/a b/u\u{308}.torrent"
                ]
            );
            let cmd = mdm_ipc::parse_args(&paths[..1]).unwrap();
            assert_eq!(cmd.url.as_deref(), Some(files[0]));

            let magnet = "magnet:?xt=urn:btih:7acf8fb590b2060dd9c3146ef770169d593433b0&dn=x";
            let d = NSAppleEventDescriptor::descriptorWithString(&NSString::from_str(magnet));
            let got = link(&d).unwrap();
            assert_eq!(got, magnet);
            let cmd = mdm_ipc::parse_args(&[got]).unwrap();
            assert_eq!(cmd.url.as_deref(), Some(magnet));
            assert!(file_paths(&NSAppleEventDescriptor::listDescriptor()).is_empty());
        }
    }
}

// ---- Crash reports (crash.rs, mdm-crash) -------------------------------------------------------

static CRASH_HANDLER: std::sync::OnceLock<mdm_crash::crash_handler::CrashHandler> =
    std::sync::OnceLock::new();

/// Catch native crashes (SIGSEGV, SIGBUS, SIGILL, SIGFPE, SIGABRT on Linux; Mach exceptions on
/// macOS) and have `reporter`'s monitor dump this process when one comes. On Linux only the
/// monitor may read this process (ptrace).
#[allow(unsafe_code)]
pub fn attach_crash_handler(reporter: std::sync::Arc<mdm_crash::client::Reporter>) -> bool {
    use mdm_crash::crash_handler::{CrashEventResult, CrashHandler, make_crash_event};
    #[cfg(target_os = "linux")]
    let monitor = reporter.monitor_pid();
    // SAFETY: the closure runs in the signal / exception handler; it only sends the dump request
    // over the monitor's socket, when its connection is open (before it is, the dump is refused
    // and the process dies the system's way).
    let event = unsafe { make_crash_event(move |cc| CrashEventResult::Handled(reporter.dump(cc))) };
    match CrashHandler::attach(event) {
        Ok(h) => {
            #[cfg(target_os = "linux")]
            {
                h.set_ptracer(monitor);
                // Its handler reads a signal's context inside the frame, even where the kernel's
                // frame is smaller than the copy it makes (no XSAVE, #1239).
                if !in_frame::keep_handler_in_frame() {
                    tracing::warn!("crash handler: its signals couldn't be routed in frame");
                }
            }
            CRASH_HANDLER.set(h).is_ok()
        }
        Err(e) => {
            tracing::warn!("crash handler not attached: {e}");
            false
        }
    }
}

// ---- The handler in front of crash-handler's (#1239). examples/crashy.rs in crates/crash keeps
// a copy of this module, from this line to the end mark, that crates/crash/tests/in_frame.rs
// checks is the same.
/// crash-handler's signal handler, kept inside the signal's frame where the kernel's is smaller
/// than the context it copies (no XSAVE: mdm_crash::frame says how). Linux only: crash-handler
/// takes Mach exceptions on macOS, with no signal frame.
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
pub mod in_frame {
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// The signals crash-handler catches (its `EXCEPTION_SIGNALS`).
    pub const SIGNALS: [libc::c_int; 6] = [
        libc::SIGABRT,
        libc::SIGBUS,
        libc::SIGFPE,
        libc::SIGILL,
        libc::SIGSEGV,
        libc::SIGTRAP,
    ];

    type Handler = unsafe extern "C" fn(libc::c_int, *mut libc::siginfo_t, *mut libc::c_void);

    /// crash-handler's own handler, which [`in_frame`] calls; 0 until [`keep_handler_in_frame`]
    /// found it.
    static THEIRS: AtomicUsize = AtomicUsize::new(0);

    /// Put [`in_frame`] in front of crash-handler's handler; call it right after
    /// `CrashHandler::attach`. True when the signals go through it.
    pub fn keep_handler_in_frame() -> bool {
        let mut routed = false;
        for sig in SIGNALS {
            let Some(mut sa) = action(sig) else {
                continue;
            };
            if is_ours(&sa) {
                routed = true;
                continue;
            }
            // crash-handler installs one handler, with SA_SIGINFO, for all six: the first one
            // found is it (SIGABRT's, just attached); a signal left to another isn't touched.
            if sa.sa_flags & libc::SA_SIGINFO == 0 {
                continue;
            }
            let theirs = match THEIRS.compare_exchange(
                0,
                sa.sa_sigaction,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => sa.sa_sigaction,
                Err(found) => found,
            };
            if sa.sa_sigaction != theirs {
                continue;
            }
            // The same mask and flags (SA_ONSTACK, SA_SIGINFO), only the function is ours.
            sa.sa_sigaction = in_frame as Handler as usize;
            // SAFETY: `sa` is crash-handler's own action with `in_frame`, an `extern "C"`
            // handler of the SA_SIGINFO kind, in its place; THEIRS was set above, before a
            // signal can reach it.
            if unsafe { libc::sigaction(sig, &sa, std::ptr::null_mut()) } == 0 {
                routed = true;
            }
        }
        routed
    }

    /// Signal `sig`'s current action.
    pub fn action(sig: libc::c_int) -> Option<libc::sigaction> {
        // SAFETY: a zeroed `sigaction` is a valid value for it (no handler, empty mask).
        let mut sa: libc::sigaction = unsafe { std::mem::zeroed() };
        // SAFETY: sigaction only reads the signal's current action into `sa`.
        (unsafe { libc::sigaction(sig, std::ptr::null(), &mut sa) } == 0).then_some(sa)
    }

    /// True when action `sa` is [`in_frame`]'s.
    pub fn is_ours(sa: &libc::sigaction) -> bool {
        sa.sa_sigaction == in_frame as Handler as usize
    }

    /// The handler in front of crash-handler's: the kernel's context, or the part of it inside
    /// the alternate stack.
    unsafe extern "C" fn in_frame(
        sig: libc::c_int,
        info: *mut libc::siginfo_t,
        uc: *mut libc::c_void,
    ) {
        let theirs = THEIRS.load(Ordering::Acquire);
        // SAFETY: THEIRS holds crash-handler's handler, a function of this type, from before
        // this handler was installed (keep_handler_in_frame).
        let theirs = unsafe { std::mem::transmute::<usize, Handler>(theirs) };
        // SAFETY: a zeroed `stack_t` is a valid value for it (no stack).
        let mut ss: libc::stack_t = unsafe { std::mem::zeroed() };
        // SAFETY: sigaltstack (a plain system call, safe in a signal handler) only reads this
        // thread's alternate stack into `ss`.
        let on_alt_stack = unsafe { libc::sigaltstack(std::ptr::null(), &mut ss) } == 0
            && ss.ss_flags & libc::SS_ONSTACK != 0;
        let stack = on_alt_stack.then(|| ss.ss_sp as usize..ss.ss_sp as usize + ss.ss_size);
        let len = mdm_crash::frame::context_len();
        let readable = mdm_crash::frame::readable(uc as usize, len, stack);
        if readable == len {
            // SAFETY: crash-handler's handler with the kernel's own arguments, as without this.
            unsafe { theirs(sig, info, uc) };
            return;
        }
        mdm_crash::frame::with_copy(|copy| {
            // SAFETY: the first `readable` bytes at `uc` are the kernel's frame, inside the
            // alternate stack; `copy` is a zeroed context of the type crash-handler reads, `len`
            // bytes, more than `readable`.
            unsafe {
                std::ptr::copy_nonoverlapping(uc.cast::<u8>(), copy.cast::<u8>(), readable);
                theirs(sig, info, copy);
            }
        });
    }
}
// ---- End of the handler in front of crash-handler's.

/// Have the monitor dump this process now (a panic, a freeze): every thread, this one asking.
/// The process goes on.
pub fn dump_now() -> bool {
    use mdm_crash::crash_handler::CrashEventResult;
    CRASH_HANDLER.get().is_some_and(|h| {
        #[cfg(target_os = "linux")]
        return matches!(
            h.simulate_signal(libc::SIGUSR2 as u32),
            CrashEventResult::Handled(true)
        );
        #[cfg(target_os = "macos")]
        return h.simulate_exception(None);
        #[allow(unreachable_code)]
        {
            let _ = (h, CrashEventResult::Handled(false));
            false
        }
    })
}

/// The computer's sleep and wake for crash.rs's freeze watchdog (win32.rs has Windows' power
/// notifications). Not asked for here: Linux's and macOS's monotonic clocks stop while the
/// computer sleeps and their wall clocks don't, so the watchdog sees every sleep by its clocks,
/// and a sleep that cuts a report short by the same clocks, after it.
pub fn watch_power(_power: fn(bool)) -> bool {
    false
}

/// This thread's id as the dump knows it: the tid on Linux; on macOS none (the dump's ids are
/// Mach port names of the monitor's own; the window thread is found as the main thread).
#[allow(unsafe_code)]
pub fn thread_id() -> u32 {
    #[cfg(target_os = "linux")]
    // SAFETY: a plain query.
    return unsafe { libc::gettid() } as u32;
    #[allow(unreachable_code)]
    0
}

/// Thread `tid`'s processor time and its page faults from disk so far, from /proc (crash.rs's
/// freeze notes).
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
pub fn thread_usage(tid: u32) -> Option<crate::crash::Usage> {
    let stat = std::fs::read_to_string(format!("/proc/self/task/{tid}/stat")).ok()?;
    // The fields after the name (in parentheses, and it may hold spaces), field 3 on.
    let fields: Vec<&str> = stat[stat.rfind(')')? + 1..].split_whitespace().collect();
    let num = |field: usize| fields.get(field - 3)?.parse::<u64>().ok();
    let (majflt, utime, stime) = (num(12)?, num(14)?, num(15)?);
    // SAFETY: a plain query.
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    let hz = if hz > 0 { hz as u64 } else { 100 };
    Some(crate::crash::Usage {
        cpu_ms: (utime + stime) * 1000 / hz,
        faults: Some(majflt),
        pageins: None,
    })
}

/// The process's pages read back from disk so far, where the window thread's use doesn't carry
/// them (crash.rs's freeze notes, win32.rs counts Windows' hard faults): None here, as Linux's
/// use already has the window thread's major faults and macOS's the task's page-ins
/// ([`thread_usage`]).
pub fn hard_faults() -> Option<u64> {
    None
}

/// The window thread's Mach port (macOS): the dump can't name the thread (`thread_id` is 0), so
/// its use is asked of the kernel by this port instead ([`thread_usage`], #1515).
#[cfg(target_os = "macos")]
static WINDOW_THREAD: std::sync::OnceLock<libc::mach_port_t> = std::sync::OnceLock::new();

/// Remember the calling thread as the window thread (crash.rs, at start, on that thread). macOS
/// only: elsewhere the thread's id ([`thread_id`]) is enough.
#[cfg(target_os = "macos")]
pub fn remember_window_thread() {
    let _ = WINDOW_THREAD.set(this_thread_port());
}

/// The calling thread's Mach port. Not a new reference: the process's own name for the thread,
/// valid as long as the thread lives (the window thread is the main thread: as long as MDM).
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn this_thread_port() -> libc::mach_port_t {
    // SAFETY: plain queries about the calling thread.
    unsafe { libc::pthread_mach_thread_np(libc::pthread_self()) }
}

/// The window thread's processor time so far, with the whole of MDM's page faults and page-ins
/// (pages read from disk) so far (crash.rs's freeze notes). `_tid` is 0 on macOS: the thread is
/// the one [`remember_window_thread`] saw. None before that, or when the kernel doesn't answer.
#[cfg(target_os = "macos")]
pub fn thread_usage(_tid: u32) -> Option<crate::crash::Usage> {
    port_usage(*WINDOW_THREAD.get()?)
}

/// Thread `port`'s use so far: `thread_info(THREAD_BASIC_INFO)` for its time, and the task's
/// `task_info(TASK_EVENTS_INFO)` for the faults (those only when it answers).
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn port_usage(port: libc::mach_port_t) -> Option<crate::crash::Usage> {
    // SAFETY: an all-integer C struct, filled by the kernel below.
    let mut info: libc::thread_basic_info = unsafe { std::mem::zeroed() };
    let mut count = libc::THREAD_BASIC_INFO_COUNT;
    // SAFETY: `info` is a thread_basic_info and `count` its size in integers, as thread_info asks;
    // it writes no more than `count` integers.
    let kr = unsafe {
        libc::thread_info(
            port,
            libc::THREAD_BASIC_INFO as libc::thread_flavor_t,
            (&raw mut info).cast(),
            &mut count,
        )
    };
    if kr != libc::KERN_SUCCESS {
        return None;
    }
    Some(mach_usage(&info, task_events()))
}

/// The task's `task_events_info` (<mach/task_info.h>; the libc crate doesn't carry it).
#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct TaskEventsInfo {
    faults: libc::integer_t,
    pageins: libc::integer_t,
    cow_faults: libc::integer_t,
    messages_sent: libc::integer_t,
    messages_received: libc::integer_t,
    syscalls_mach: libc::integer_t,
    syscalls_unix: libc::integer_t,
    csw: libc::integer_t,
}

/// <mach/task_info.h>'s TASK_EVENTS_INFO flavor.
#[cfg(target_os = "macos")]
const TASK_EVENTS_INFO: libc::task_flavor_t = 2;

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
unsafe extern "C" {
    /// MDM's own task port, which <mach/mach_init.h>'s `mach_task_self()` reads (libc's copy is
    /// deprecated for the mach2 crate, which MDM doesn't otherwise need).
    static mach_task_self_: libc::mach_port_t;
}

/// MDM's own page faults and page-ins so far.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn task_events() -> Option<TaskEventsInfo> {
    let mut events = TaskEventsInfo::default();
    let mut count = (size_of::<TaskEventsInfo>() / size_of::<libc::natural_t>())
        as libc::mach_msg_type_number_t;
    // SAFETY: `events` is a task_events_info and `count` its size in integers, as task_info asks;
    // the task is MDM's own, its port set by the system before MDM runs.
    let kr = unsafe {
        libc::task_info(
            mach_task_self_,
            TASK_EVENTS_INFO,
            (&raw mut events).cast(),
            &mut count,
        )
    };
    (kr == libc::KERN_SUCCESS).then_some(events)
}

/// A thread's basic info and the task's events as [`crate::crash::Usage`]: user + system time
/// in ms, the task's faults and page-ins (the kernel's counters are 32-bit: read as unsigned).
#[cfg(target_os = "macos")]
fn mach_usage(
    info: &libc::thread_basic_info,
    events: Option<TaskEventsInfo>,
) -> crate::crash::Usage {
    let ms = |t: libc::time_value_t| {
        t.seconds.max(0) as u64 * 1000 + t.microseconds.max(0) as u64 / 1000
    };
    crate::crash::Usage {
        cpu_ms: ms(info.user_time) + ms(info.system_time),
        faults: events.map(|e| e.faults as u32 as u64),
        pageins: events.map(|e| e.pageins as u32 as u64),
    }
}

/// Other systems: not measured.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn thread_usage(_tid: u32) -> Option<crate::crash::Usage> {
    None
}

/// macOS: tells the freeze watchdog when the window thread (the main thread, whose run loop
/// AppKit runs) is in the system's event loop rather than in MDM's code (crash.rs `loop_seen`,
/// `loop_waits`; #1314, #1349, #1369). Two observers of the main run loop in its common modes,
/// which in an AppKit app hold the default, the modal panel and the event tracking modes ("Run
/// Loop Modes", Apple's Threading Programming Guide), so AppKit's own loops (menus, window drags,
/// live resizes, modal panels) are seen too. Observers of one stage run "in increasing order" of
/// their `order` (CFRunLoopObserverCreate): every stage but the wait is told first of its
/// observers, and the wait's start last of the `kCFRunLoopBeforeWaiting` ones (after winit's,
/// which runs eframe's frames there: crash.rs adds these after it). False when they couldn't be
/// made.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn watch_run_loop() -> bool {
    use objc2_core_foundation::{
        CFIndex, CFRunLoop, CFRunLoopActivity, CFRunLoopObserver, kCFRunLoopCommonModes,
    };
    use std::ffi::c_void;

    unsafe extern "C-unwind" fn waits(
        _: *mut CFRunLoopObserver,
        _: CFRunLoopActivity,
        _: *mut c_void,
    ) {
        crate::crash::loop_waits();
    }
    unsafe extern "C-unwind" fn seen(
        _: *mut CFRunLoopObserver,
        activity: CFRunLoopActivity,
        _: *mut c_void,
    ) {
        if activity.contains(CFRunLoopActivity::AfterWaiting) {
            crate::crash::loop_woke();
        }
        crate::crash::loop_seen();
    }

    let Some(main) = CFRunLoop::main() else {
        return false;
    };
    // SAFETY: the default allocator (None), repeating observers whose callouts only store
    // atomics and take no context (CF reads none from a null context pointer).
    let (before, after) = unsafe {
        (
            CFRunLoopObserver::new(
                None,
                CFRunLoopActivity::BeforeWaiting.0,
                true,
                CFIndex::MAX,
                Some(waits),
                std::ptr::null_mut(),
            ),
            CFRunLoopObserver::new(
                None,
                (CFRunLoopActivity::Entry
                    | CFRunLoopActivity::BeforeTimers
                    | CFRunLoopActivity::BeforeSources
                    | CFRunLoopActivity::AfterWaiting
                    | CFRunLoopActivity::Exit)
                    .0,
                true,
                CFIndex::MIN,
                Some(seen),
                std::ptr::null_mut(),
            ),
        )
    };
    let (Some(before), Some(after)) = (before, after) else {
        return false;
    };
    // SAFETY: a constant Core Foundation exports, read once.
    let common = unsafe { kCFRunLoopCommonModes };
    // The run loop keeps the observers (it retains them) for the rest of MDM's run.
    main.add_observer(Some(&before), common);
    main.add_observer(Some(&after), common);
    true
}

/// macOS: the mode the window thread's run loop runs in now, for the freeze watchdog's log
/// (crash.rs `loop_mode`); None when it runs none. Asked from the watchdog's thread: Core
/// Foundation's run loop functions may be called from any thread (Apple's Threading Programming
/// Guide, "Thread Safety and Run Loop Objects").
#[cfg(target_os = "macos")]
pub fn main_loop_mode() -> Option<String> {
    objc2_core_foundation::CFRunLoop::main()?
        .current_mode()
        .map(|mode| mode.to_string())
}

#[cfg(all(test, target_os = "macos"))]
mod mach_usage_tests {
    use super::*;

    /// The kernel's answer as the freeze report reads it: user + system time in ms, the task's
    /// faults and page-ins; a counter past 2^31 read as unsigned, not negative.
    #[test]
    #[allow(unsafe_code)]
    fn a_threads_basic_info_is_its_time_in_ms() {
        // SAFETY: an all-integer C struct.
        let mut info: libc::thread_basic_info = unsafe { std::mem::zeroed() };
        info.user_time = libc::time_value_t {
            seconds: 2,
            microseconds: 250_000,
        };
        info.system_time = libc::time_value_t {
            seconds: 0,
            microseconds: 40_999,
        };
        let events = TaskEventsInfo {
            faults: 51_000,
            pageins: -2,
            ..Default::default()
        };
        let u = mach_usage(&info, Some(events));
        assert_eq!(u.cpu_ms, 2_290);
        assert_eq!(u.faults, Some(51_000));
        assert_eq!(u.pageins, Some(u32::MAX as u64 - 1));
        let u = mach_usage(&info, None);
        assert_eq!((u.faults, u.pageins), (None, None));
    }

    /// The real kernel: a thread that runs gets its time counted (however busy the machine,
    /// within a generous 20 s), one that sleeps doesn't.
    #[test]
    fn the_kernel_counts_a_running_thread() {
        let port = this_thread_port();
        let before = port_usage(port).expect("thread_info answers");
        assert!(
            before.faults.is_some() && before.pageins.is_some(),
            "task_info answers"
        );
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let mut n = 0u64;
        while port_usage(port).unwrap().cpu_ms < before.cpu_ms + 200 {
            assert!(
                std::time::Instant::now() < until,
                "200 ms of running never counted"
            );
            for _ in 0..100_000 {
                n = std::hint::black_box(n.wrapping_add(1));
            }
        }
        let before = port_usage(port).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let slept = port_usage(port).unwrap().cpu_ms - before.cpu_ms;
        assert!(slept < 100, "ran {slept} ms of a 300 ms sleep");
    }
}

/// While the window is hidden (#72): glibc hands the heap's free pages back to the system
/// (`malloc_trim`); it keeps them otherwise. Other systems: nothing to do here, since macOS and
/// non-glibc allocators return free pages by themselves, and neither has a working set to trim
/// as Windows does.
#[allow(unsafe_code)]
pub fn trim_heap() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: a plain call; it only releases memory the allocator already holds as free.
    unsafe {
        libc::malloc_trim(0);
    }
}

/// Move `file` to the Trash with the system's own tool (`crate::trash`, when the home folder's
/// Trash can't take it: a file on another drive): `gio trash` (GLib's, on most Linux desktops)
/// or `trash-put`. Neither deletes for good: false when neither could, and the file is kept.
/// A tool's success counts only with the file gone from its place (as Windows' is checked:
/// `win32::recycle`): one that answers 0 and leaves it there didn't take it.
#[cfg(not(any(target_os = "macos", target_os = "android")))]
pub fn to_trash(file: &Path) -> bool {
    let run = |cmd: &mut Command| {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
            && !file.exists()
    };
    run(Command::new("gio").arg("trash").arg("--").arg(file))
        || run(Command::new("trash-put").arg("--").arg(file))
}

/// Is process `pid` still running?
#[allow(unsafe_code)]
pub fn process_alive(pid: u32) -> bool {
    // SAFETY: signal 0 only checks that the process exists.
    unsafe { libc::kill(pid as libc::pid_t, 0) == 0 }
}

/// The OpenGL driver in its own words, for the log and the crash reports (#280): its renderer
/// (the graphics card) and version (Mesa's carries its own: "4.6 (Core Profile) Mesa 24.0.5").
/// Windows: win32.rs.
#[allow(unsafe_code)]
pub fn gl_driver(gl: &eframe::glow::Context) -> String {
    use eframe::glow::{self, HasContext as _};
    // SAFETY: called while eframe makes the app, with its context current on this thread;
    // glGetString only reads the driver's strings.
    let (renderer, version) = unsafe {
        (
            gl.get_parameter_string(glow::RENDERER),
            gl.get_parameter_string(glow::VERSION),
        )
    };
    format!("{renderer} ({version})")
}

/// The graphics drivers (name, version, software renderer), for a remembered failure to be tried
/// again once they change (renderer.rs, #1205). Read without starting Vulkan or Metal:
///
/// - Linux: the Vulkan drivers' manifests (`vulkan/icd.d/*.json`, which a driver's update writes
///   anew: their time stands for the version), lavapipe's (`lvp_icd…`) as the software renderer;
///   and NVIDIA's own version (`/proc/driver/nvidia/version`), whose OpenGL comes with it.
/// - macOS: its build (`sw_vers -buildVersion`): Metal's drivers come with macOS.
///
/// None elsewhere (no system's API there).
pub fn graphics_drivers() -> Option<Vec<(String, String, bool)>> {
    #[cfg(target_os = "macos")]
    {
        let build = printed_within(Command::new("sw_vers").arg("-buildVersion"), 2)?;
        Some(vec![("macOS".to_owned(), build, false)])
    }
    #[cfg(target_os = "linux")]
    {
        let mut dirs: Vec<PathBuf> = std::env::var("XDG_DATA_DIRS")
            .ok()
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".into())
            .split(':')
            .map(|d| Path::new(d).join("vulkan/icd.d"))
            .collect();
        dirs.push(PathBuf::from("/etc/vulkan/icd.d"));
        let mut list = Vec::new();
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if !name.ends_with(".json") {
                    continue;
                }
                let time = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs());
                list.push((name.clone(), time.to_string(), name.starts_with("lvp_icd")));
            }
        }
        if let Ok(v) = std::fs::read_to_string("/proc/driver/nvidia/version")
            && let Some(first) = v.lines().next()
        {
            list.push(("NVIDIA".to_owned(), first.trim().to_owned(), false));
        }
        Some(list)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

/// End process `pid` (a frozen MDM the user chose to close from the crash report).
#[allow(unsafe_code)]
pub fn end_process(pid: u32) -> bool {
    // SAFETY: a signal to a process id we were given.
    unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) == 0 }
}

/// The crash test's segmentation fault (MDM_CRASH_TEST=1, `/show crash-test:crash`).
#[allow(unsafe_code)]
pub fn crash_now() {
    // SAFETY: none: a write through a null pointer, on purpose, to test the crash reports.
    unsafe { std::ptr::write_volatile(std::ptr::null_mut::<u32>(), 1) };
}

/// The browsers installed, by name, with their program: the app bundle on macOS (in
/// /Applications or ~/Applications), the command on the PATH on Linux. The browser extension's
/// offer (extension.rs) opens its page in each.
pub fn browsers() -> Vec<(String, PathBuf)> {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let found = |names: &[&str], dirs: &[PathBuf]| {
        names
            .iter()
            .flat_map(|n| dirs.iter().map(move |d| d.join(n)))
            .find(|p| p.exists())
    };
    let mac = cfg!(target_os = "macos");
    let dirs: Vec<PathBuf> = if mac {
        vec![PathBuf::from("/Applications"), home.join("Applications")]
    } else {
        std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default()
    };
    // A Flatpak browser (`app.zen_browser.zen` …) isn't listed: its sandbox can't start the
    // native host, so the extension couldn't reach MDM (docs/browser-help.md). Nor is a Chromium
    // browser that runs as a Snap (Ubuntu's Chromium): it starts the host inside its sandbox,
    // which can't read MDM's data folder (~/.local/share is hidden from Snaps) and so started a
    // second, sandboxed MDM. The Snap Firefox is listed: it starts the host through the desktop
    // portal, outside its sandbox.
    mdm_ipc::browsers::BROWSERS
        .iter()
        .filter_map(|b| {
            let names = if mac { b.mac_apps } else { b.linux_cmds };
            found(names, &dirs).map(|p| (b, p))
        })
        .filter(|(b, p)| mac || b.family == mdm_ipc::browsers::Family::Gecko || !is_snap(p))
        .map(|(b, p)| (b.name.to_owned(), p))
        .collect()
}

/// Linux: whether the command `p` starts a Snap: /snap/bin's links to `snap`, or the short
/// scripts some distributions put in /usr/bin to start the Snap in a package's place.
fn is_snap(p: &Path) -> bool {
    if std::fs::canonicalize(p).is_ok_and(|real| real.ends_with("usr/bin/snap")) {
        return true;
    }
    std::fs::metadata(p).is_ok_and(|m| m.len() < 16 * 1024)
        && std::fs::read(p)
            .is_ok_and(|b| b.starts_with(b"#!") && b.windows(10).any(|w| w == b"/snap/bin/"))
}

/// Open `url` in the browser whose program is `program` (from `browsers`).
pub fn open_in(program: &Path, url: &str) {
    if cfg!(target_os = "macos") {
        spawn(Command::new("open").arg("-a").arg(program).arg(url));
    } else {
        spawn(Command::new(program).arg(url));
    }
}

/// The counterpart of win32's Mark-of-the-Web on a file being downloaded from `url`: macOS'
/// quarantine attribute (Gatekeeper checks a program before its first start, as for a browser's
/// download), and on Linux the freedesktop.org origin attributes file managers show. Through
/// `webmark::mark`, which asks Options' "Mark downloaded files as coming from the internet" first
/// (neither system has a policy like Windows' "Do not preserve zone information").
pub fn mark_downloaded(path: &Path, url: &str, referrer: Option<&str>) {
    #[cfg(target_os = "macos")]
    {
        let _ = referrer;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        set_xattr(
            path,
            "com.apple.quarantine",
            &format!("0081;{now:x};Mister Download Manager;"),
        );
        let _ = url;
    }
    #[cfg(not(target_os = "macos"))]
    {
        set_xattr(path, "user.xdg.origin.url", url);
        if let Some(r) = referrer.filter(|r| r.starts_with("http")) {
            set_xattr(path, "user.xdg.referrer.url", r);
        }
    }
}

/// One extended attribute; a file system without them is left as it is.
#[allow(unsafe_code)]
fn set_xattr(path: &Path, name: &str, value: &str) {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let (Ok(p), Ok(n)) = (
        CString::new(path.as_os_str().as_bytes()),
        CString::new(name),
    ) else {
        return;
    };
    // SAFETY: both strings are NUL-terminated and live through the call; the value is a byte
    // slice with its length.
    #[cfg(target_os = "macos")]
    let _ = unsafe {
        libc::setxattr(
            p.as_ptr(),
            n.as_ptr(),
            value.as_ptr().cast(),
            value.len(),
            0,
            0,
        )
    };
    #[cfg(not(target_os = "macos"))]
    let _ = unsafe {
        libc::setxattr(
            p.as_ptr(),
            n.as_ptr(),
            value.as_ptr().cast(),
            value.len(),
            0,
        )
    };
}

/// macOS: the files or folders `a` and `b`, both there and on one volume, trade places in one step
/// (rename(2)'s `RENAME_SWAP`): each name always has one of the two, even when MDM or the Mac
/// stops. False, with nothing moved, where the volume can't (APFS can).
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn swap_places(a: &Path, b: &Path) -> std::io::Result<bool> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let a = CString::new(a.as_os_str().as_bytes())?;
    let b = CString::new(b.as_os_str().as_bytes())?;
    // SAFETY: both paths are NUL-terminated and live through the call, which keeps neither.
    if unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } == 0 {
        return Ok(true);
    }
    let e = std::io::Error::last_os_error();
    match e.raw_os_error() {
        // The volume doesn't take the flag; some network ones call it invalid.
        Some(libc::ENOTSUP | libc::EOPNOTSUPP | libc::EINVAL) => Ok(false),
        _ => Err(e),
    }
}

#[cfg(all(test, target_os = "macos"))]
mod swap_tests {
    /// Two folders trade places whole; with one missing nothing moves and it is an error, never
    /// "this volume can't".
    #[test]
    fn two_folders_trade_places() {
        let root = tempfile::tempdir().unwrap();
        let (a, b) = (root.path().join("a"), root.path().join("b"));
        for dir in [&a, &b] {
            std::fs::create_dir(dir).unwrap();
            std::fs::write(
                dir.join("name"),
                dir.file_name().unwrap().as_encoded_bytes(),
            )
            .unwrap();
        }
        assert!(super::swap_places(&a, &b).unwrap());
        assert_eq!(std::fs::read_to_string(a.join("name")).unwrap(), "b");
        assert_eq!(std::fs::read_to_string(b.join("name")).unwrap(), "a");
        let e = super::swap_places(&a, &root.path().join("missing")).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::NotFound);
        assert_eq!(std::fs::read_to_string(a.join("name")).unwrap(), "b");
    }
}

/// Tests: one extended attribute of `path` (`webmark::assert_marked`): None when it has none of
/// that name; `Err` when its file system takes none at all (ENOTSUP, said as
/// `ErrorKind::Unsupported`, so the caller needs no libc) or it can't be read.
#[cfg(test)]
#[allow(unsafe_code)]
pub fn xattr(path: &Path, name: &str) -> std::io::Result<Option<String>> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let invalid = |_| std::io::Error::from(std::io::ErrorKind::InvalidInput);
    let p = CString::new(path.as_os_str().as_bytes()).map_err(invalid)?;
    let n = CString::new(name).map_err(invalid)?;
    let mut buf = vec![0u8; 4096];
    // SAFETY: both strings are NUL-terminated and live through the call, which writes at most
    // `buf.len()` bytes into `buf`.
    #[cfg(target_os = "macos")]
    let got = unsafe {
        libc::getxattr(
            p.as_ptr(),
            n.as_ptr(),
            buf.as_mut_ptr().cast(),
            buf.len(),
            0,
            0,
        )
    };
    #[cfg(not(target_os = "macos"))]
    let got = unsafe { libc::getxattr(p.as_ptr(), n.as_ptr(), buf.as_mut_ptr().cast(), buf.len()) };
    let Ok(len) = usize::try_from(got) else {
        let e = std::io::Error::last_os_error();
        #[cfg(target_os = "macos")]
        let missing = libc::ENOATTR;
        #[cfg(not(target_os = "macos"))]
        let missing = libc::ENODATA;
        return if e.raw_os_error() == Some(missing) {
            Ok(None)
        } else if e.raw_os_error() == Some(libc::ENOTSUP) {
            Err(std::io::Error::new(std::io::ErrorKind::Unsupported, e))
        } else {
            Err(e)
        };
    };
    buf.truncate(len);
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

/// macOS: `NSApp` (`NSApplication.sharedApplication`), or `None` off the main thread. AppKit is
/// used from the main thread only, and the first `sharedApplication` makes the application: made
/// on another thread it traps (SIGTRAP) and the whole program ends. The windows' thread is the
/// main one; a unit test's thread isn't, and the app's logic it runs may still bring a window
/// forward (Download File Info's same address again, #1741), so every AppKit call here starts
/// from this and does nothing elsewhere.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn ns_app() -> Option<*mut objc2::runtime::AnyObject> {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    objc2::MainThreadMarker::new()?;
    let cls = AnyClass::get(c"NSApplication")?;
    // SAFETY: on the main thread (just checked); the class method that gives the application.
    let app: *mut AnyObject = unsafe { msg_send![cls, sharedApplication] };
    (!app.is_null()).then_some(app)
}

/// macOS: whether the system's appearance is dark now (System Settings → Appearance, Auto
/// included), from `NSApplication.effectiveAppearance`, which follows it live; `None` off the
/// main thread or before macOS 10.14. Not the window's: MDM sets the window's own appearance to
/// its light or dark mode (`theme::apply_mode`), and from then on winit reports that one and
/// hears no change of the system's, so a switch to Dark Mode went unseen until a restart (#2529).
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn macos_system_dark() -> Option<bool> {
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{msg_send, sel};
    use objc2_foundation::NSString;
    // SAFETY: on the main thread (`ns_app`); `effectiveAppearance` is asked only where the
    // application answers it, and gives an NSAppearance, whose `name` is an NSString.
    unsafe {
        let app = ns_app()?;
        let answers: Bool = msg_send![app, respondsToSelector: sel!(effectiveAppearance)];
        if !answers.as_bool() {
            return None;
        }
        let appearance: *mut AnyObject = msg_send![app, effectiveAppearance];
        if appearance.is_null() {
            return None;
        }
        let name: *const NSString = msg_send![appearance, name];
        // NSAppearanceNameDarkAqua, its high-contrast and vibrant variants.
        Some(name.as_ref()?.to_string().contains("Dark"))
    }
}

/// macOS: whether `NSApplication.sharedApplication` is currently the active foreground app with a
/// visible, non-minimized titled window (#558).
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn macos_is_active_and_visible() -> bool {
    use objc2::msg_send;
    use objc2::runtime::{AnyObject, Bool};
    // SAFETY: on the main thread (`ns_app`); queries `NSApplication.sharedApplication`.
    unsafe {
        let Some(app) = ns_app() else {
            return false;
        };
        let active: Bool = msg_send![app, isActive];
        if !active.as_bool() {
            return false;
        }
        let hidden: Bool = msg_send![app, isHidden];
        if hidden.as_bool() {
            return false;
        }
        let windows: *mut AnyObject = msg_send![app, windows];
        if windows.is_null() {
            return false;
        }
        let count: usize = msg_send![windows, count];
        for i in 0..count {
            let win: *mut AnyObject = msg_send![windows, objectAtIndex: i];
            if win.is_null() {
                continue;
            }
            let style: usize = msg_send![win, styleMask];
            // NSWindowStyleMaskTitled = 1 << 0 (skips borderless status bar / internal windows).
            if (style & 1) == 0 {
                continue;
            }
            let visible: Bool = msg_send![win, isVisible];
            let mini: Bool = msg_send![win, isMiniaturized];
            if visible.as_bool() && !mini.as_bool() {
                return true;
            }
        }
        false
    }
}

/// A login item starts directly in the menu bar, without a Dock tile or a foreground launch.
#[cfg(target_os = "macos")]
pub fn login_event_loop_hook() -> eframe::EventLoopBuilderHook {
    use egui_winit::winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};

    Box::new(|builder| {
        builder
            .with_activation_policy(ActivationPolicy::Accessory)
            .with_activate_ignoring_other_apps(false);
    })
}

/// An accessory app can present windows and keep its status item while absent from the Dock.
#[cfg(target_os = "macos")]
pub fn macos_show_in_dock(show: bool) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy as Policy};

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let policy = if show {
        Policy::Regular
    } else {
        Policy::Accessory
    };
    if app.activationPolicy() != policy && !app.setActivationPolicy(policy) {
        tracing::warn!("macOS declined the Dock visibility change (show: {show})");
    }
}

/// macOS: unhides the application if [`macos_hide_window`] hid it, without activating it or
/// ordering any window back to the front. While `NSApp` is hidden, macOS lets none of its windows
/// draw, so eframe runs only the app's logic: a window a command opens (the browser's Download
/// video, Download File Info) is never created, and the browser's click seems to do nothing.
/// The main window stays ordered out (hidden to the menu bar) as it was.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn macos_unhide_app() {
    use objc2::msg_send;
    use objc2::runtime::Bool;
    // SAFETY: on the main thread (`ns_app`); reads `isHidden` of, and sends
    // `unhideWithoutActivation` to, `NSApplication.sharedApplication`.
    unsafe {
        let Some(app) = ns_app() else {
            return;
        };
        let hidden: Bool = msg_send![app, isHidden];
        if hidden.as_bool() {
            let _: () = msg_send![app, unhideWithoutActivation];
        }
    }
}

/// macOS: orders out the main window and hides the application when no other titled window is
/// visible, so focus returns cleanly to the previously active app (#558).
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn macos_hide_window() {
    use objc2::msg_send;
    use objc2::runtime::{AnyObject, Bool};
    // SAFETY: on the main thread (`ns_app`); orders out titled windows and hides `NSApp`.
    unsafe {
        let Some(app) = ns_app() else {
            return;
        };
        let null_obj: *mut AnyObject = std::ptr::null_mut();
        let windows: *mut AnyObject = msg_send![app, windows];
        let mut visible_titled = 0usize;
        if !windows.is_null() {
            let count: usize = msg_send![windows, count];
            for i in 0..count {
                let win: *mut AnyObject = msg_send![windows, objectAtIndex: i];
                if win.is_null() {
                    continue;
                }
                let style: usize = msg_send![win, styleMask];
                if (style & 1) == 0 {
                    continue;
                }
                let visible: Bool = msg_send![win, isVisible];
                let mini: Bool = msg_send![win, isMiniaturized];
                if visible.as_bool() && !mini.as_bool() {
                    visible_titled += 1;
                    let _: () = msg_send![win, orderOut: null_obj];
                }
            }
        }
        if visible_titled <= 1 {
            let _: () = msg_send![app, hide: null_obj];
        }
    }
}

/// Whether hiding the main window on macOS should also hide `NSApp` so focus returns cleanly
/// to the previously active application: only when no other titled window (progress window,
/// dialog) is visible alongside it.
#[cfg(any(target_os = "macos", test))]
fn macos_should_hide_app_on_main_close(visible_titled: usize) -> bool {
    visible_titled <= 1
}

/// macOS: orders out the main window and hides the application when no other titled window is
/// visible, returning focus cleanly to the previously active app without disturbing open dialogs
/// or progress windows.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn macos_hide_main_window() {
    use objc2::msg_send;
    use objc2::runtime::{AnyObject, Bool};
    // SAFETY: on the main thread (`ns_app`); inspects `NSApp.windows` and hides `NSApp` only
    // when no other visible titled window remains open.
    unsafe {
        let Some(app) = ns_app() else {
            return;
        };
        let null_obj: *mut AnyObject = std::ptr::null_mut();
        let windows: *mut AnyObject = msg_send![app, windows];
        let mut visible_titled = Vec::new();
        if !windows.is_null() {
            let count: usize = msg_send![windows, count];
            for i in 0..count {
                let win: *mut AnyObject = msg_send![windows, objectAtIndex: i];
                if win.is_null() {
                    continue;
                }
                let style: usize = msg_send![win, styleMask];
                if (style & 1) == 0 {
                    continue;
                }
                let visible: Bool = msg_send![win, isVisible];
                let mini: Bool = msg_send![win, isMiniaturized];
                if visible.as_bool() && !mini.as_bool() {
                    visible_titled.push(win);
                }
            }
        }
        if macos_should_hide_app_on_main_close(visible_titled.len()) {
            for win in visible_titled {
                let _: () = msg_send![win, orderOut: null_obj];
            }
            let _: () = msg_send![app, hide: null_obj];
        }
    }
}

/// Whether bringing a dialog or progress window forward on macOS should activate MDM and order
/// that window front: true when MDM is inactive, hidden, or that window isn't key yet.
#[cfg(any(target_os = "macos", test))]
fn macos_window_needs_lift(app_active: bool, app_hidden: bool, window_key: bool) -> bool {
    !app_active || app_hidden || !window_key
}

/// SAFETY: called on the main UI thread with a valid `NSApplication` pointer.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
unsafe fn activate_nsapp(app: *mut objc2::runtime::AnyObject, all_windows: bool) {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    let null_obj: *mut AnyObject = std::ptr::null_mut();
    // SAFETY: main UI thread; unhides `NSApp` if hidden and activates the current running app.
    unsafe {
        let _: () = msg_send![app, unhide: null_obj];
        if let Some(run_cls) = AnyClass::get(c"NSRunningApplication") {
            let cur: *mut AnyObject = msg_send![run_cls, currentApplication];
            if !cur.is_null() {
                // NSApplicationActivateAllWindows (1) | NSApplicationActivateIgnoringOtherApps (2)
                let opts: usize = if all_windows { 3 } else { 2 };
                let _: Bool = msg_send![cur, activateWithOptions: opts];
            }
        }
        let _: () = msg_send![app, activateIgnoringOtherApps: Bool::YES];
    }
}

/// SAFETY: called on the main UI thread with valid `NSApplication` and `NSWindow` pointers.
///
/// macOS: MDM activated for `window` alone. Activating an app brings its other windows forward
/// with it, so the main window came up in front of the browser too, behind the Download File Info
/// the browser asked for. MDM's other windows that were behind another program's window before
/// are put back behind it once MDM is active; `window` stays in front and takes the keyboard.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
unsafe fn activate_for_window(
    app: *mut objc2::runtime::AnyObject,
    window: *mut objc2::runtime::AnyObject,
) {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    // SAFETY: main UI thread; `window` is one of `[NSApp windows]`; the window numbers are
    // AppKit's own, read and passed back to it.
    unsafe {
        let mine = |n: isize| -> *mut AnyObject { msg_send![app, windowWithWindowNumber: n] };
        // Every application's windows on screen, front to back (NSWindowNumberListAllApplications).
        let numbers = |cls: &AnyClass| -> Vec<isize> {
            let list: *mut AnyObject = msg_send![cls, windowNumbersWithOptions: 1usize];
            if list.is_null() {
                return Vec::new();
            }
            let count: usize = msg_send![list, count];
            (0..count)
                .map(|i| {
                    let n: *mut AnyObject = msg_send![list, objectAtIndex: i];
                    if n.is_null() {
                        0
                    } else {
                        msg_send![n, integerValue]
                    }
                })
                .collect()
        };
        // Only normal windows (level 0) take part: the list holds every level, menu bar items
        // (another program's, and MDM's own) among them.
        let levels = window_levels();
        let normal = |n: isize| levels.get(&n).copied() == Some(0);
        let behind = AnyClass::get(c"NSWindow").map(|cls| {
            let order = numbers(cls);
            // The other program's frontmost normal window (the browser's).
            let front = order.iter().position(|&n| mine(n).is_null() && normal(n));
            let keep: Vec<isize> = match front {
                Some(f) => order[f + 1..]
                    .iter()
                    .copied()
                    .filter(|&n| {
                        let w = mine(n);
                        if w.is_null() || w == window {
                            return false;
                        }
                        let level: isize = msg_send![w, level];
                        level == 0
                    })
                    .collect(),
                None => Vec::new(),
            };
            (front.map(|f| order[f]), keep)
        });
        activate_nsapp(app, false);
        let null_obj: *mut AnyObject = std::ptr::null_mut();
        let _: () = msg_send![window, makeKeyAndOrderFront: null_obj];
        let _: () = msg_send![window, orderFrontRegardless];
        if let Some((Some(other), keep)) = behind {
            // NSWindowBelow (-1), front to back: each one under the other program's window.
            for n in keep.into_iter().rev() {
                let w = mine(n);
                if !w.is_null() {
                    let _: () = msg_send![w, orderWindow: -1isize, relativeTo: other];
                }
            }
        }
    }
}

/// macOS: every window on screen and its level (`kCGWindowLayer`: 0 for normal windows), by
/// window number, from the window server (AppKit tells the level of MDM's own windows only).
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn window_levels() -> std::collections::HashMap<isize, isize> {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> *mut AnyObject;
    }
    let mut out = std::collections::HashMap::new();
    let number = objc2_foundation::NSString::from_str("kCGWindowNumber");
    let layer = objc2_foundation::NSString::from_str("kCGWindowLayer");
    // SAFETY: kCGWindowListOptionOnScreenOnly (1) with no relative window; the CFArray of
    // CFDictionary it returns is toll-free bridged to NSArray / NSDictionary, read here and then
    // released (the caller owns a Copy function's result).
    unsafe {
        let list = CGWindowListCopyWindowInfo(1, 0);
        if list.is_null() {
            return out;
        }
        let count: usize = msg_send![list, count];
        for i in 0..count {
            let info: *mut AnyObject = msg_send![list, objectAtIndex: i];
            if info.is_null() {
                continue;
            }
            let n: *mut AnyObject = msg_send![info, objectForKey: &*number];
            let l: *mut AnyObject = msg_send![info, objectForKey: &*layer];
            if n.is_null() || l.is_null() {
                continue;
            }
            let n: isize = msg_send![n, integerValue];
            let l: isize = msg_send![l, integerValue];
            out.insert(n, l);
        }
        let _: () = msg_send![list, release];
    }
    out
}

/// macOS: activates MDM without pulling up minimized or tray-hidden windows (for `dialogs::raise`).
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn macos_activate_app() {
    // SAFETY: `ns_app` gives `NSApp` on the main thread only.
    unsafe {
        if let Some(app) = ns_app() {
            activate_nsapp(app, false);
        }
    }
}

/// macOS: activates MDM and orders a newly shown visible window matching `title` (already stripped
/// via [`crate::i18n::os_text`]) to the foreground in front of browsers and other apps without
/// deminiaturizing or showing unrelated windows. Returns `Some(lifted)` once the window is
/// visible, or `None` while winit has not yet applied `Visible(true)` (`keep_theme` retries across
/// frames).
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn macos_bring_window_forward(title: &str) -> Option<bool> {
    use objc2::msg_send;
    use objc2::runtime::{AnyObject, Bool};
    use objc2_foundation::NSString;
    let want = NSString::from_str(&crate::i18n::os_text(title));
    // SAFETY: on the main thread (`ns_app`); iterates `[NSApp windows]` and orders the matching
    // visible, non-miniaturized titled window to the front.
    unsafe {
        let app = ns_app()?;
        let windows: *mut AnyObject = msg_send![app, windows];
        if windows.is_null() {
            return None;
        }
        let count: usize = msg_send![windows, count];
        let mut target: *mut AnyObject = std::ptr::null_mut();
        for i in 0..count {
            let win: *mut AnyObject = msg_send![windows, objectAtIndex: i];
            if win.is_null() {
                continue;
            }
            let style: usize = msg_send![win, styleMask];
            if (style & 1) == 0 {
                continue;
            }
            let visible: Bool = msg_send![win, isVisible];
            let mini: Bool = msg_send![win, isMiniaturized];
            if !visible.as_bool() || mini.as_bool() {
                continue;
            }
            let win_title: *mut AnyObject = msg_send![win, title];
            if win_title.is_null() {
                continue;
            }
            let same: Bool = msg_send![win_title, isEqualToString: &*want];
            if same.as_bool() {
                target = win;
                break;
            }
        }
        if target.is_null() {
            return None;
        }
        let active: Bool = msg_send![app, isActive];
        let hidden: Bool = msg_send![app, isHidden];
        let key: Bool = msg_send![target, isKeyWindow];
        let lift = macos_window_needs_lift(active.as_bool(), hidden.as_bool(), key.as_bool());
        // Another app was in front (or MDM hidden): the window is lifted over it, and
        // remembered, so that when it closes while still in front that app gets the keyboard
        // back instead of MDM's main window coming up. A window MDM lifts while it is already
        // the active app (opened from its own main window, not yet key) is not: closing it
        // stays in MDM.
        let over_other_app = !active.as_bool() || hidden.as_bool();
        if lift {
            activate_for_window(app, target);
            if over_other_app {
                // MDM's other windows open now: one opened after this (the progress window
                // Start opens) taking the keyboard as this one closes means the user went on
                // in MDM.
                let windows: *mut AnyObject = msg_send![app, windows];
                let mut before = Vec::new();
                if !windows.is_null() {
                    let count: usize = msg_send![windows, count];
                    for i in 0..count {
                        let w: *mut AnyObject = msg_send![windows, objectAtIndex: i];
                        if !w.is_null() && w != target {
                            before.push(w as usize);
                        }
                    }
                }
                *LIFTED_BEFORE.lock().unwrap_or_else(|e| e.into_inner()) = before;
                LIFTED.store(target as usize, std::sync::atomic::Ordering::Relaxed);
            }
        }
        Some(lift)
    }
}

/// The window [`macos_bring_window_forward`] last lifted over another app's (its address, only
/// compared, never used); 0 when there is none to watch.
#[cfg(target_os = "macos")]
static LIFTED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// MDM's other windows (their addresses, only compared) open when [`LIFTED`] was lifted.
#[cfg(target_os = "macos")]
static LIFTED_BEFORE: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());

/// What [`macos_step_back_if_lifted`] does with a window MDM lifted over another app.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, PartialEq, Eq)]
enum LiftedWatch {
    /// Still open and in front: watched on.
    Keep,
    /// The user went to another app or to another of MDM's windows: nothing to hand back.
    Forget,
    /// Closed while MDM was still active: MDM steps back, and the other app gets the keyboard.
    StepBack,
}

/// `app_active`: MDM is the active app; `open`: the lifted window is still one of MDM's;
/// `other_key`: another of MDM's windows is the key window; `new_key`: that window was opened
/// after the lift (the progress window Start Download opens).
#[cfg(any(target_os = "macos", test))]
fn lifted_watch(app_active: bool, open: bool, other_key: bool, new_key: bool) -> LiftedWatch {
    if !app_active || (open && other_key) {
        LiftedWatch::Forget
    } else if open {
        LiftedWatch::Keep
    } else if other_key && new_key {
        // The window closed into one it opened: the user goes on in MDM.
        LiftedWatch::Forget
    } else {
        LiftedWatch::StepBack
    }
}

/// macOS, each frame: a window MDM lifted over another app (Download File Info, the video
/// button's window, a progress window) that closes while MDM is still active, without the user
/// having turned to another of MDM's windows meanwhile: MDM steps back (`deactivate`), so the app
/// the user was in gets the keyboard again. Before, AppKit made the active app's next window key
/// and brought MDM's main window up over that app.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn macos_step_back_if_lifted() {
    use objc2::msg_send;
    use objc2::runtime::{AnyObject, Bool};
    use std::sync::atomic::Ordering;
    let lifted = LIFTED.load(Ordering::Relaxed);
    if lifted == 0 {
        return;
    }
    // SAFETY: on the main thread (`ns_app`); reads NSApp's windows, key window and state.
    unsafe {
        let Some(app) = ns_app() else {
            return;
        };
        let active: Bool = msg_send![app, isActive];
        let windows: *mut AnyObject = msg_send![app, windows];
        let open = !windows.is_null() && {
            let count: usize = msg_send![windows, count];
            (0..count).any(|i| {
                let w: *mut AnyObject = msg_send![windows, objectAtIndex: i];
                w as usize == lifted
            })
        };
        let key: *mut AnyObject = msg_send![app, keyWindow];
        let other_key = !key.is_null() && key as usize != lifted;
        let new_key = other_key
            && !LIFTED_BEFORE
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains(&(key as usize));
        match lifted_watch(active.as_bool(), open, other_key, new_key) {
            LiftedWatch::Keep => {}
            LiftedWatch::Forget => LIFTED.store(0, Ordering::Relaxed),
            LiftedWatch::StepBack => {
                LIFTED.store(0, Ordering::Relaxed);
                let _: () = msg_send![app, deactivate];
                tracing::info!("a window lifted over another app closed: MDM steps back");
            }
        }
    }
}

/// macOS: whether MDM's titled window named `title` is miniaturized into the Dock now (None: no
/// such window). egui reads it only as the window opens (egui#3494); the freeze watchdog asks at
/// each frame's logic whether anything of MDM's is on screen (#1481).
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn macos_window_miniaturized(title: &str) -> Option<bool> {
    use objc2::msg_send;
    use objc2::runtime::Bool;
    let win = macos_titled_window(title)?;
    // SAFETY: on the main thread (`macos_titled_window` gives a window only there); reads the
    // window's `isMiniaturized`, changing nothing.
    let mini: Bool = unsafe { msg_send![win, isMiniaturized] };
    Some(mini.as_bool())
}

/// macOS: MDM's titled window named `title` (`[NSApp windows]`, its title compared as
/// [`crate::i18n::os_text`] gives it), or None: no such window, or off the main thread.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn macos_titled_window(title: &str) -> Option<*mut objc2::runtime::AnyObject> {
    use objc2::msg_send;
    use objc2::runtime::{AnyObject, Bool};
    use objc2_foundation::NSString;
    let want = NSString::from_str(&crate::i18n::os_text(title));
    // SAFETY: on the main thread (`ns_app`); iterates `[NSApp windows]`, reading each one's style
    // and title, changing nothing.
    unsafe {
        let app = ns_app()?;
        let windows: *mut AnyObject = msg_send![app, windows];
        if windows.is_null() {
            return None;
        }
        let count: usize = msg_send![windows, count];
        for i in 0..count {
            let win: *mut AnyObject = msg_send![windows, objectAtIndex: i];
            if win.is_null() {
                continue;
            }
            let style: usize = msg_send![win, styleMask];
            // NSWindowStyleMaskTitled = 1 << 0 (skips borderless status bar / internal windows).
            if (style & 1) == 0 {
                continue;
            }
            let win_title: *mut AnyObject = msg_send![win, title];
            if win_title.is_null() {
                continue;
            }
            let same: Bool = msg_send![win_title, isEqualToString: &*want];
            if same.as_bool() {
                return Some(win);
            }
        }
        None
    }
}

/// macOS: brings MDM and its windows to the topmost foreground in front of all other apps when
/// woken from the menu bar icon or the global hotkey (#558).
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn macos_activate_and_show() {
    use objc2::msg_send;
    use objc2::runtime::{AnyObject, Bool};
    // SAFETY: on the main thread (`ns_app`); activates `NSRunningApplication.currentApplication` and
    // `NSApplication.sharedApplication`, and orders all titled windows to the front.
    unsafe {
        let Some(app) = ns_app() else {
            return;
        };
        let null_obj: *mut AnyObject = std::ptr::null_mut();
        activate_nsapp(app, true);
        let windows: *mut AnyObject = msg_send![app, windows];
        if !windows.is_null() {
            let count: usize = msg_send![windows, count];
            for i in 0..count {
                let win: *mut AnyObject = msg_send![windows, objectAtIndex: i];
                if win.is_null() {
                    continue;
                }
                let style: usize = msg_send![win, styleMask];
                if (style & 1) == 0 {
                    continue;
                }
                let mini: Bool = msg_send![win, isMiniaturized];
                if mini.as_bool() {
                    let _: () = msg_send![win, deminiaturize: null_obj];
                }
                let _: () = msg_send![win, makeKeyAndOrderFront: null_obj];
                let _: () = msg_send![win, orderFrontRegardless];
            }
        }
    }
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod macos_hotkey {
    use crate::hotkey::Shortcut;
    use std::ffi::c_void;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    type OSStatus = i32;
    type EventTargetRef = *mut c_void;
    type EventHandlerCallRef = *mut c_void;
    type EventRef = *mut c_void;
    type EventHandlerRef = *mut c_void;
    type EventHotKeyRef = *mut c_void;
    type EventHandlerUPP =
        unsafe extern "C" fn(EventHandlerCallRef, EventRef, *mut c_void) -> OSStatus;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct EventTypeSpec {
        event_class: u32,
        event_kind: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct EventHotKeyID {
        signature: u32,
        id: u32,
    }

    const K_EVENT_CLASS_KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
    const K_EVENT_HOT_KEY_PRESSED: u32 = 5;
    const HOTKEY_SIGNATURE: u32 = u32::from_be_bytes(*b"MDMH");

    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        fn GetApplicationEventTarget() -> EventTargetRef;
        fn InstallEventHandler(
            in_target: EventTargetRef,
            in_handler: EventHandlerUPP,
            in_num_types: u32,
            in_list: *const EventTypeSpec,
            in_user_data: *mut c_void,
            out_ref: *mut EventHandlerRef,
        ) -> OSStatus;
        fn RemoveEventHandler(in_handler_ref: EventHandlerRef) -> OSStatus;
        fn RegisterEventHotKey(
            in_hot_key_code: u32,
            in_hot_key_modifiers: u32,
            in_hot_key_id: EventHotKeyID,
            in_target: EventTargetRef,
            in_options: u32,
            out_ref: *mut EventHotKeyRef,
        ) -> OSStatus;
        fn UnregisterEventHotKey(in_hot_key_ref: EventHotKeyRef) -> OSStatus;
    }

    struct CallbackCtx {
        fired: Arc<AtomicBool>,
        ctx: egui::Context,
    }

    unsafe extern "C" fn hotkey_handler(
        _next: EventHandlerCallRef,
        _event: EventRef,
        user_data: *mut c_void,
    ) -> OSStatus {
        if !user_data.is_null() {
            // SAFETY: `user_data` points to `Box<CallbackCtx>` owned by `GlobalHotKeyOs` until
            // after `RemoveEventHandler` completes in `Drop`.
            let cb = unsafe { &*(user_data as *const CallbackCtx) };
            cb.fired.store(true, Ordering::SeqCst);
            cb.ctx.request_ui_pass(egui::ViewportId::ROOT);
            cb.ctx.request_repaint();
        }
        0
    }

    pub struct GlobalHotKeyOs {
        hotkey_ref: EventHotKeyRef,
        handler_ref: EventHandlerRef,
        _cb: Box<CallbackCtx>,
    }

    impl GlobalHotKeyOs {
        pub fn register(
            shortcut: Shortcut,
            fired: Arc<AtomicBool>,
            taken: Arc<AtomicBool>,
            ctx: egui::Context,
        ) -> Option<Self> {
            let mut cb = Box::new(CallbackCtx { fired, ctx });
            let user_data = (&mut *cb as *mut CallbackCtx).cast::<c_void>();
            let spec = EventTypeSpec {
                event_class: K_EVENT_CLASS_KEYBOARD,
                event_kind: K_EVENT_HOT_KEY_PRESSED,
            };
            let mut handler_ref: EventHandlerRef = std::ptr::null_mut();
            let mut hotkey_ref: EventHotKeyRef = std::ptr::null_mut();

            // SAFETY: called on the main UI thread; installs a Carbon application event handler
            // and registers the global hotkey with HIToolbox.
            unsafe {
                let target = GetApplicationEventTarget();
                if target.is_null() {
                    return None;
                }
                let status = InstallEventHandler(
                    target,
                    hotkey_handler,
                    1,
                    &spec,
                    user_data,
                    &mut handler_ref,
                );
                if status != 0 || handler_ref.is_null() {
                    tracing::warn!("global hotkey: InstallEventHandler failed ({status})");
                    return None;
                }
                let id = EventHotKeyID {
                    signature: HOTKEY_SIGNATURE,
                    id: 1,
                };
                let reg_status = RegisterEventHotKey(
                    shortcut.key.carbon_vk(),
                    shortcut.carbon_modifiers(),
                    id,
                    target,
                    0,
                    &mut hotkey_ref,
                );
                if reg_status != 0 || hotkey_ref.is_null() {
                    let _ = RemoveEventHandler(handler_ref);
                    taken.store(true, Ordering::SeqCst);
                    tracing::warn!(
                        "global hotkey: RegisterEventHotKey({}) failed ({reg_status})",
                        shortcut.canonical()
                    );
                    return None;
                }
            }
            tracing::info!("global hotkey registered: {}", shortcut.canonical());
            Some(Self {
                hotkey_ref,
                handler_ref,
                _cb: cb,
            })
        }
    }

    impl Drop for GlobalHotKeyOs {
        fn drop(&mut self) {
            // SAFETY: unregisters the hotkey and removes the handler before `_cb` is dropped.
            unsafe {
                if !self.hotkey_ref.is_null() {
                    let _ = UnregisterEventHotKey(self.hotkey_ref);
                    self.hotkey_ref = std::ptr::null_mut();
                }
                if !self.handler_ref.is_null() {
                    let _ = RemoveEventHandler(self.handler_ref);
                    self.handler_ref = std::ptr::null_mut();
                }
            }
        }
    }
}

/// Rename `from` to `to` without ever replacing an existing entry (`ErrorKind::AlreadyExists`
/// when `to` is already there).
#[allow(unsafe_code)]
pub fn rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let from_c = CString::new(from.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "interior NUL"))?;
    let to_c = CString::new(to.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "interior NUL"))?;

    #[cfg(target_os = "macos")]
    {
        // SAFETY: both paths are valid NUL-terminated C strings alive for the call.
        let rc = unsafe { libc::renamex_np(from_c.as_ptr(), to_c.as_ptr(), libc::RENAME_EXCL) };
        if rc == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        #[cfg(target_os = "linux")]
        {
            // SAFETY: AT_FDCWD with two valid NUL-terminated C strings and RENAME_NOREPLACE.
            let rc = unsafe {
                libc::syscall(
                    libc::SYS_renameat2,
                    libc::AT_FDCWD,
                    from_c.as_ptr(),
                    libc::AT_FDCWD,
                    to_c.as_ptr(),
                    libc::RENAME_NOREPLACE as libc::c_uint,
                )
            };
            if rc == 0 {
                return Ok(());
            }
            let err = std::io::Error::last_os_error();
            if !matches!(err.raw_os_error(), Some(libc::ENOSYS | libc::EINVAL)) {
                return Err(err);
            }
        }
        // Android: the fallback alone (its app sandbox's system call filter isn't relied on for
        // renameat2).
        #[cfg(target_os = "android")]
        let _ = (from_c, to_c);

        fallback_rename_no_replace(from, to)
    }
}

/// Non-replacing POSIX fallback when `RENAME_NOREPLACE` is unavailable (`ENOSYS` / `EINVAL` or
/// non-Linux Unix):
/// - Directories claim `to` atomically via `create_dir(to)` (`EEXIST` -> `AlreadyExists` even if
///   `to` is an empty folder), then `fs::rename(from, to)` replaces only our own placeholder.
/// - Files link atomically via `hard_link(from, to)` (`EEXIST` -> `AlreadyExists` without ever
///   falling through to `fs::rename`), falling back to `symlink_metadata` + `fs::rename` only on
///   filesystems that reject hard links (`EXDEV` / `EOPNOTSUPP` / `EPERM`).
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn fallback_rename_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    if meta.is_dir() {
        std::fs::create_dir(to)?;
        if let Err(e) = std::fs::rename(from, to) {
            let _ = std::fs::remove_dir(to);
            return Err(e);
        }
        return Ok(());
    }
    match std::fs::hard_link(from, to) {
        Ok(()) => {
            if let Err(e) = std::fs::remove_file(from) {
                let _ = std::fs::remove_file(to);
                return Err(e);
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(e),
        Err(_) => {
            if std::fs::symlink_metadata(to).is_ok() {
                return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
            }
            std::fs::rename(from, to)
        }
    }
}

#[cfg(target_os = "macos")]
pub use macos_hotkey::GlobalHotKeyOs;

/// Whether `path` is on a local volume (`MNT_LOCAL`), whose Trash takes its files; a network
/// one (SMB, NFS, AFP) deletes them for good (`crate::trash::Bins`, #2946). From the kernel's
/// table of mounted volumes (`getfsstat` with `MNT_NOWAIT`: what it already knows, asking no
/// drive) and the path alone: the longest mount point above it, as Linux reads its mount table.
/// Nothing on the drive is looked at, so a dead network mount can't hold the window. True when
/// the system can't tell (the Trash is then tried, and a file it turns down stays).
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn local_volume(path: &std::path::Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::path::absolute(path) else {
        return true;
    };
    // SAFETY: a null buffer asks only how many volumes there are.
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    if count <= 0 {
        return true;
    }
    // Room for a few mounted meanwhile.
    let room = count as usize + 8;
    // SAFETY: plain C structs, all zeros valid values.
    let mut table: Vec<libc::statfs> = vec![unsafe { std::mem::zeroed() }; room];
    let bytes = (room * std::mem::size_of::<libc::statfs>()) as libc::c_int;
    // SAFETY: `table` holds `room` structs, `bytes` long; getfsstat fills at most that many.
    let filled = unsafe { libc::getfsstat(table.as_mut_ptr(), bytes, libc::MNT_NOWAIT) };
    if filled <= 0 {
        return true;
    }
    table
        .iter()
        .take(filled as usize)
        .filter_map(|st| {
            // SAFETY: the kernel's NUL-terminated mount point, inside the struct.
            let on = unsafe { std::ffi::CStr::from_ptr(st.f_mntonname.as_ptr()) };
            let on = std::path::Path::new(std::ffi::OsStr::from_bytes(on.to_bytes()));
            path.starts_with(on)
                .then_some((on.components().count(), st.f_flags))
        })
        .max_by_key(|(depth, _)| *depth)
        .is_none_or(|(_, flags)| flags & libc::MNT_LOCAL as u32 != 0)
}

/// Foundation's own Trash for a deleted download's file (#2661, `crate::trash`): the file
/// goes to the Trash of its volume.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn trash_item(file: &std::path::Path) -> std::io::Result<()> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    use std::io;
    let path = std::path::absolute(file)?;
    let path = NSString::from_str(&path.to_string_lossy());
    #[allow(unused_unsafe)]
    // SAFETY: a file URL made from a path, and the default file manager, on this thread.
    let done = unsafe {
        let url = NSURL::fileURLWithPath(&path);
        NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url, None)
    };
    done.map_err(|e| io::Error::other(e.localizedDescription().to_string()))
}

#[cfg(test)]
mod macos_focus_tests {
    #[test]
    fn macos_window_needs_lift_when_inactive_hidden_or_not_key() {
        assert!(!super::macos_window_needs_lift(true, false, true));
        assert!(super::macos_window_needs_lift(false, false, true));
        assert!(super::macos_window_needs_lift(true, true, true));
        assert!(super::macos_window_needs_lift(true, false, false));
        assert!(super::macos_window_needs_lift(false, true, false));
    }

    /// A dialog lifted over the browser that closes while MDM is still active hands the
    /// keyboard back; the user going to another app or another of MDM's windows ends the watch.
    #[test]
    fn a_lifted_window_closing_in_front_steps_back() {
        use super::{LiftedWatch, lifted_watch};
        // Open and in front (key, or no key window at all): watched on.
        assert_eq!(lifted_watch(true, true, false, false), LiftedWatch::Keep);
        // Closed while MDM is active, into no key window or one open before it was lifted
        // (the main window AppKit makes key in its place).
        assert_eq!(
            lifted_watch(true, false, false, false),
            LiftedWatch::StepBack
        );
        assert_eq!(
            lifted_watch(true, false, true, false),
            LiftedWatch::StepBack
        );
        // Closed into a window it opened (Start Download's progress window): stays in MDM.
        assert_eq!(lifted_watch(true, false, true, true), LiftedWatch::Forget);
        // The user picked another of MDM's windows while it was open.
        assert_eq!(lifted_watch(true, true, true, false), LiftedWatch::Forget);
        assert_eq!(lifted_watch(true, true, true, true), LiftedWatch::Forget);
        // The user went to another app: nothing to hand back, open or closed.
        assert_eq!(lifted_watch(false, true, false, false), LiftedWatch::Forget);
        assert_eq!(
            lifted_watch(false, false, false, false),
            LiftedWatch::Forget
        );
        assert_eq!(lifted_watch(false, true, true, false), LiftedWatch::Forget);
    }

    #[test]
    fn macos_main_close_hides_app_only_without_other_titled_windows() {
        assert!(super::macos_should_hide_app_on_main_close(0));
        assert!(super::macos_should_hide_app_on_main_close(1));
        assert!(!super::macos_should_hide_app_on_main_close(2));
    }

    /// AppKit off the main thread does nothing (`ns_app`): Download File Info's same address
    /// again brought its window forward from a test's thread, and the first `NSApp` made there
    /// trapped and ended the whole macOS test run (#1741).
    #[cfg(target_os = "macos")]
    #[test]
    fn appkit_off_the_main_thread_does_nothing() {
        std::thread::spawn(|| {
            assert!(super::ns_app().is_none());
            super::macos_activate_app();
            super::macos_unhide_app();
            super::macos_hide_window();
            super::macos_hide_main_window();
            super::macos_activate_and_show();
            assert!(!super::macos_is_active_and_visible());
            assert_eq!(
                super::macos_bring_window_forward("Download File Info"),
                None
            );
            assert_eq!(super::macos_window_miniaturized("Download File Info"), None);
            super::dock_progress(Some(0.5));
            super::dock_progress(None);
        })
        .join()
        .expect("nothing traps or panics");
    }
}

#[cfg(test)]
mod dock_progress_tests {
    use std::ffi::OsStr;

    use super::launched_entry;

    /// The entry a launcher named counts only for the process it started (#1777).
    #[test]
    fn the_launched_entry_is_ours_only_when_its_pid_is() {
        let renamed = OsStr::new("/home/u/.local/share/applications/appimagekit_0f-mdm.desktop");
        assert_eq!(
            launched_entry(Some(renamed), Some("4242"), 4242).as_deref(),
            Some("appimagekit_0f-mdm.desktop")
        );
        // A terminal started from the dock hands its own entry down to what runs in it.
        let terminal = OsStr::new("/usr/share/applications/org.gnome.Terminal.desktop");
        assert_eq!(launched_entry(Some(terminal), Some("4000"), 4242), None);
        assert_eq!(launched_entry(Some(terminal), None, 4242), None);
        assert_eq!(launched_entry(None, Some("4242"), 4242), None);
        assert_eq!(
            launched_entry(Some(OsStr::new("/tmp/notes.txt")), Some("4242"), 4242),
            None
        );
        assert_eq!(
            launched_entry(Some(OsStr::new("/x/.desktop")), Some("4242"), 4242),
            None
        );
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use zbus::zvariant::Value;

    use super::{
        Pick, WindowLib, X11_LIBS, X11Fit, choose_window_system, desktop_looks_after_x11,
        install_command, menu_window_type, on_xwayland_server,
    };

    /// #277: each menu's window says which menu it is, as GTK's and Qt's do.
    #[test]
    fn menu_windows_have_their_x11_type() {
        use crate::chrome::MenuKind;
        use egui::X11WindowType;
        assert_eq!(menu_window_type(MenuKind::Bar), X11WindowType::DropdownMenu);
        assert_eq!(
            menu_window_type(MenuKind::Context),
            X11WindowType::PopupMenu
        );
        assert_eq!(menu_window_type(MenuKind::List), X11WindowType::Combo);
        let b = super::menu_window(crate::window_builder(), MenuKind::Bar);
        assert_eq!(b.override_redirect, Some(true));
        assert_eq!(b.window_type, Some(X11WindowType::DropdownMenu));
    }

    /// PR #1360: a click gives the keyboard only in XWayland; plain Xorg keeps its window
    /// manager's focus rules, native Wayland the compositor's.
    #[test]
    fn a_click_takes_the_keyboard_in_xwayland_only() {
        use super::takes_keyboard_on_click as takes;
        let ws = |wayland, x11| choose_window_system(wayland, x11, Pick::Auto, CARED, |_| true);
        assert!(takes(&ws(true, true)), "XWayland");
        assert!(!takes(&ws(false, true)), "plain Xorg");
        assert!(!takes(&ws(true, false)), "native Wayland, the only system");
        let wayland = choose_window_system(true, true, Pick::Wayland("test"), CARED, |_| true);
        assert!(!takes(&wayland), "native Wayland chosen");
    }

    const X11_KEYBOARD: &str = "libxkbcommon-x11.so.0";

    /// Every library loads but X11's keyboard.
    fn without_x11_keyboard(lib: &WindowLib) -> bool {
        lib.names[0] != X11_KEYBOARD
    }

    /// MDM's own choice, with the desktop looking after X11 programs (GNOME, KDE Plasma).
    const CARED: fn() -> X11Fit = || X11Fit::CaredFor;

    /// #265: without libxkbcommon-x11, an X11 session can't open the window (said, not a
    /// panic); a Wayland session opens it on Wayland instead; with everything there, X11 as
    /// before (#50).
    #[test]
    fn a_missing_x11_library_is_named_or_wayland_used() {
        let x11_only = choose_window_system(false, true, Pick::Auto, CARED, without_x11_keyboard);
        assert!(!x11_only.wayland);
        let names: Vec<&str> = x11_only.missing.iter().map(|l| l.names[0]).collect();
        assert_eq!(names, [X11_KEYBOARD]);

        let both = choose_window_system(true, true, Pick::Auto, CARED, without_x11_keyboard);
        assert!(both.wayland && both.missing.is_empty(), "{both:?}");
        assert_eq!(both.x11_missing.len(), 1);
        assert!(!both.x11_over_wayland);

        let fine = choose_window_system(true, true, Pick::Auto, CARED, |_| true);
        assert!(!fine.wayland && fine.x11_over_wayland && fine.missing.is_empty());
        let asked =
            choose_window_system(true, true, Pick::Wayland("MDM_WAYLAND=1"), CARED, |_| true);
        assert!(asked.wayland && !asked.x11_over_wayland && asked.x11_missing.is_empty());

        // Nothing loads: on Wayland, its own libraries are named.
        let none = choose_window_system(true, false, Pick::Auto, CARED, |_| false);
        assert!(none.wayland);
        assert_eq!(none.missing[0].names[0], "libxkbcommon.so.0");
    }

    /// #624: MDM_WAYLAND first (1 or 0), then View → Window system's saved choice, then MDM's
    /// own: the same however MDM is started, as the saved choice goes with every start.
    #[test]
    fn the_window_system_is_picked_the_same_way_at_every_start() {
        use crate::settings::WindowSystemPick as Saved;
        use std::ffi::OsStr;
        let env = |v: &'static str| Some(OsStr::new(v));
        assert_eq!(Pick::of(None, None), Pick::Auto);
        assert_eq!(Pick::of(env(""), None), Pick::Auto);
        assert_eq!(Pick::of(env("yes"), None), Pick::Auto);
        assert!(matches!(
            Pick::of(None, Some(Saved::Wayland)),
            Pick::Wayland(_)
        ));
        assert!(matches!(Pick::of(None, Some(Saved::X11)), Pick::X11(_)));
        assert!(matches!(
            Pick::of(env("1"), Some(Saved::X11)),
            Pick::Wayland(_)
        ));
        assert!(matches!(
            Pick::of(env("0"), Some(Saved::Wayland)),
            Pick::X11(_)
        ));
        assert!(matches!(Pick::of(env("0"), None), Pick::X11(_)));
    }

    /// #624: MDM chooses X11 (XWayland: its menus placed under their titles, its window hidden in
    /// the tray) unless X11's windows would be scaled up, blurry: a scaled screen, and nothing
    /// to tell X11 programs (Hyprland at 1.5, labwc or sway at 2). A choice made wins either
    /// way; the desktop is only asked when it decides.
    #[test]
    fn mdm_chooses_wayland_where_x11_windows_would_be_scaled() {
        let ok = |_: &WindowLib| true;
        let scaled = choose_window_system(true, true, Pick::Auto, || X11Fit::Scaled, ok);
        assert!(scaled.wayland && scaled.both, "{scaled:?}");
        let unscaled = choose_window_system(true, true, Pick::Auto, || X11Fit::Unscaled, ok);
        assert!(!unscaled.wayland && unscaled.x11_over_wayland && unscaled.both);
        let cared = choose_window_system(true, true, Pick::Auto, CARED, ok);
        assert!(!cared.wayland && cared.x11_over_wayland && cared.both);
        let x11 = choose_window_system(true, true, Pick::X11("saved"), || panic!("asked"), ok);
        assert!(!x11.wayland && x11.x11_over_wayland && x11.why == "saved");
        let wl = choose_window_system(true, true, Pick::Wayland("saved"), || panic!("asked"), ok);
        assert!(wl.wayland && wl.why == "saved");
        // One system only: no choice to offer, nothing asked.
        let x11_session =
            choose_window_system(false, true, Pick::Wayland("saved"), || panic!(), ok);
        assert!(!x11_session.wayland && !x11_session.both && !x11_session.x11_over_wayland);
        let wayland_only = choose_window_system(true, false, Pick::X11("saved"), || panic!(), ok);
        assert!(wayland_only.wayland && !wayland_only.both);
    }

    /// Started without WAYLAND_DISPLAY in a Wayland session, MDM sees an X11 session only: its
    /// windows are XWayland's when the X server is (they swap without waiting there, so a dialog
    /// answers a click at once while the main window is out of sight). The server is asked only
    /// for an X11-only session MDM can open its windows in.
    #[test]
    fn an_x11_only_session_on_xwayland_is_xwaylands() {
        let ok = |_: &WindowLib| true;
        let x11_only = || choose_window_system(false, true, Pick::Auto, || panic!(), ok);
        let on_xwayland = on_xwayland_server(x11_only(), || true);
        assert!(!on_xwayland.wayland && on_xwayland.x11_over_wayland && !on_xwayland.both);
        assert!(on_xwayland.why.contains("XWayland"), "{on_xwayland:?}");
        let xorg = on_xwayland_server(x11_only(), || false);
        assert_eq!(xorg, x11_only());
        // A Wayland session's choice stands; the server isn't asked.
        let asked = || -> bool { panic!("asked") };
        let wayland = choose_window_system(true, true, Pick::Wayland("saved"), || panic!(), ok);
        assert_eq!(on_xwayland_server(wayland, asked).why, "saved");
        let x11 = choose_window_system(true, true, Pick::X11("saved"), || panic!(), ok);
        assert!(on_xwayland_server(x11, asked).x11_over_wayland);
        // X11's libraries missing: nothing opens on it, nothing to pace.
        let missing = choose_window_system(false, true, Pick::Auto, || panic!(), |_| false);
        assert!(!on_xwayland_server(missing, asked).x11_over_wayland);
    }

    /// The desktops that start a settings daemon for XWayland's programs, by
    /// XDG_CURRENT_DESKTOP; the others are asked through XSETTINGS itself.
    #[test]
    fn gnome_and_plasma_look_after_x11_programs() {
        for d in ["GNOME", "ubuntu:GNOME", "KDE", "Budgie:GNOME", "gnome"] {
            assert!(desktop_looks_after_x11(d), "{d}");
        }
        for d in [
            "",
            "labwc:wlroots",
            "Hyprland",
            "sway",
            "niri",
            "river",
            "Wayfire",
        ] {
            assert!(!desktop_looks_after_x11(d), "{d}");
        }
    }

    /// #3615: the desktops that place every window themselves, and the window managers that tile.
    #[test]
    fn desktops_have_a_taskbar_and_tiling_window_managers_none() {
        for d in [
            "GNOME",
            "ubuntu:GNOME",
            "KDE",
            "XFCE",
            "X-Cinnamon",
            "COSMIC",
            "LXQt",
            "Budgie:GNOME",
        ] {
            assert!(super::has_taskbar(d), "{d}");
        }
        for d in ["", "Hyprland", "sway", "niri", "river", "labwc:wlroots"] {
            assert!(!super::has_taskbar(d), "{d}");
        }
    }

    /// The package to install, by the distribution's family (/etc/os-release's ID and ID_LIKE).
    #[test]
    fn the_install_command_fits_the_distribution() {
        let keyboard = [&X11_LIBS[0]];
        let cases = [
            (
                "ID=debian
",
                Some("sudo apt install libxkbcommon-x11-0"),
            ),
            (
                "ID=linuxmint
ID_LIKE=\"ubuntu debian\"
",
                Some("sudo apt install libxkbcommon-x11-0"),
            ),
            (
                "ID=fedora
",
                Some("sudo dnf install libxkbcommon-x11"),
            ),
            (
                "ID=\"rocky\"
ID_LIKE=\"rhel centos fedora\"
",
                Some("sudo dnf install libxkbcommon-x11"),
            ),
            (
                "ID=\"opensuse-tumbleweed\"
ID_LIKE=\"opensuse suse\"
",
                Some("sudo zypper install libxkbcommon-x11-0"),
            ),
            (
                "ID=arch
",
                Some("sudo pacman -S libxkbcommon-x11"),
            ),
            (
                "ID=endeavouros
ID_LIKE=arch
",
                Some("sudo pacman -S libxkbcommon-x11"),
            ),
            (
                "ID=alpine
",
                Some("sudo apk add libxkbcommon"),
            ),
            (
                "ID=nixos
",
                None,
            ),
            ("", None),
        ];
        for (release, want) in cases {
            assert_eq!(
                install_command(&keyboard, release).as_deref(),
                want,
                "{release}"
            );
        }
        // Two libraries from one package are asked once (Arch's libx11).
        let xlib = [&X11_LIBS[2], &X11_LIBS[3]];
        assert_eq!(
            install_command(
                &xlib, "ID=arch
"
            )
            .as_deref(),
            Some("sudo pacman -S libx11")
        );
    }

    /// `ReadOne` answers the number, `Read` the number wrapped in one more variant.
    #[test]
    fn color_scheme_unwraps_the_portals_answers() {
        assert_eq!(super::color_scheme(&Value::U32(1)), Some(1));
        assert_eq!(
            super::color_scheme(&Value::Value(Box::new(Value::U32(2)))),
            Some(2)
        );
        assert_eq!(super::color_scheme(&Value::Str("dark".into())), None);
    }

    /// An XSETTINGS property as a settings daemon writes it, in either byte order: an integer,
    /// a colour and two strings.
    fn xsettings(big: bool) -> Vec<u8> {
        let n16 = |n: u16| {
            if big {
                n.to_be_bytes()
            } else {
                n.to_le_bytes()
            }
        };
        let n32 = |n: u32| {
            if big {
                n.to_be_bytes()
            } else {
                n.to_le_bytes()
            }
        };
        let mut d = vec![u8::from(big), 0, 0, 0];
        d.extend(n32(7)); // serial
        d.extend(n32(4)); // settings
        let head = |d: &mut Vec<u8>, kind: u8, name: &str| {
            d.extend([kind, 0]);
            d.extend(n16(name.len() as u16));
            d.extend(name.as_bytes());
            d.resize(d.len().div_ceil(4) * 4, 0);
            d.extend(n32(3)); // last change
        };
        head(&mut d, 0, "Net/DoubleClickTime");
        d.extend(n32(400));
        head(&mut d, 2, "Gtk/Color");
        d.extend([0; 8]);
        head(&mut d, 1, "Net/IconThemeName");
        d.extend(n32(10));
        d.extend(b"elementary\0\0"); // padded to 4
        head(&mut d, 1, "Net/ThemeName");
        d.extend(n32(12));
        d.extend(b"Adwaita-dark");
        d
    }

    #[test]
    fn xsettings_strings_are_found_in_either_byte_order() {
        for big in [false, true] {
            let d = xsettings(big);
            assert_eq!(
                super::xsettings_string(&d, "Net/ThemeName").as_deref(),
                Some("Adwaita-dark")
            );
            assert_eq!(
                super::xsettings_string(&d, "Net/IconThemeName").as_deref(),
                Some("elementary")
            );
            assert_eq!(super::xsettings_string(&d, "Net/DoubleClickTime"), None);
            assert_eq!(super::xsettings_string(&d, "Gtk/FontName"), None);
            // Cut short anywhere: nothing, no panic.
            for end in 0..d.len() {
                let _ = super::xsettings_string(&d[..end], "Net/ThemeName");
            }
        }
    }

    #[test]
    fn dark_theme_names() {
        for dark in [
            "Adwaita-dark",
            "Adwaita:dark",
            "Yaru-dark",
            "Mint-Y-Dark-Aqua",
            "Greybird-dark",
            "Breeze-Dark",
            "Materia-dark-compact",
        ] {
            assert!(super::theme_name_dark(dark), "{dark}");
        }
        for light in ["Adwaita", "Yaru", "Arc-Darker", "Greybird", "Darkroom", ""] {
            assert!(!super::theme_name_dark(light), "{light}");
        }
    }

    /// A window manager's session reads GNOME's dark settings (what its users set for GTK
    /// programs, #324); a desktop with theme settings of its own keeps to those.
    #[test]
    fn window_managers_read_gnomes_settings() {
        for wm in ["hyprland", "sway", "i3", "niri", "river", "wayfire", ""] {
            assert!(super::window_manager_session(wm), "{wm:?}");
        }
        for desktop in [
            "gnome",
            "ubuntu:gnome",
            "kde",
            "xfce",
            "x-cinnamon",
            "mate",
            "lxqt",
            "cosmic",
        ] {
            assert!(!super::window_manager_session(desktop), "{desktop:?}");
        }
    }

    #[test]
    fn gnome_color_scheme_and_gtk_settings() {
        assert_eq!(super::scheme_word("prefer-dark"), Some(true));
        assert_eq!(super::scheme_word("prefer-light"), Some(false));
        assert_eq!(super::scheme_word("default"), None);
        let ini = |body: &str| format!("[Settings]\n{body}\n");
        assert_eq!(
            super::gtk_settings_dark(&ini("gtk-application-prefer-dark-theme=1")),
            Some(true)
        );
        assert_eq!(
            super::gtk_settings_dark(&ini(
                "gtk-application-prefer-dark-theme=false\ngtk-theme-name=Arc-Dark"
            )),
            Some(true)
        );
        assert_eq!(
            super::gtk_settings_dark(&ini("gtk-theme-name=Adwaita")),
            Some(false)
        );
        assert_eq!(
            super::gtk_settings_dark(&ini("gtk-font-name=Sans 10")),
            None
        );
    }

    /// The child of [`show_in_folder_never_waits_for_the_file_manager`]: the file it shows.
    const SHOW_CHILD: &str = "MDM_TEST_SHOW_IN_FOLDER_CHILD";

    /// #222: a file manager that never answers ShowItems (here a `gdbus` that hangs for 30 s)
    /// leaves `show_in_folder` returning at once, and the folder is opened instead after
    /// SHOW_ITEMS_LIMIT (here an `xdg-open` that notes what it was given). PATH is the test's
    /// own, so the test runs itself again as a child with it (no `set_var` in a test).
    #[test]
    fn show_in_folder_never_waits_for_the_file_manager() {
        use std::time::{Duration, Instant};
        if let Some(file) = std::env::var_os(SHOW_CHILD) {
            let file = std::path::PathBuf::from(file);
            let start = Instant::now();
            super::show_in_folder(&file);
            println!(
                "show_in_folder returned after {} ms",
                start.elapsed().as_millis()
            );
            // The fallback runs on its thread: wait for it before the child ends.
            let opened = file.with_file_name("opened.txt");
            let until = Instant::now() + Duration::from_secs(15);
            while !opened.exists() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(50));
            }
            return;
        }
        let root = std::env::temp_dir().join(format!("mdm-show-222-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (bin, folder) = (root.join("bin"), root.join("Downloads"));
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("done.zip");
        std::fs::write(&file, b"test").unwrap();
        let opened = folder.join("opened.txt");
        let tool = |name: &str, body: String| {
            super::write_program(&bin.join(name), format!("#!/bin/sh\n{body}\n").as_bytes());
        };
        tool("gdbus", "exec sleep 30".into());
        tool("xdg-open", format!("echo \"$1\" > '{}'", opened.display()));
        // No default file manager for folders (#2673): FileManager1, as before.
        tool("xdg-mime", "exit 1".into());
        // Only these tools and the system's (no Windows programs under WSL, no real opener).
        let path = format!("{}:/usr/bin:/bin", bin.display());
        let start = Instant::now();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "unix::tests::show_in_folder_never_waits_for_the_file_manager",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(SHOW_CHILD, &file)
            .env("PATH", path)
            .output()
            .unwrap();
        let took = start.elapsed();
        let text = String::from_utf8_lossy(&out.stdout);
        // libtest prints the test's name on the same line, before it.
        let returned = text
            .split("show_in_folder returned after ")
            .nth(1)
            .and_then(|l| l.split(" ms").next()?.parse::<u64>().ok())
            .unwrap_or_else(|| panic!("the child said nothing: {text}"));
        assert!(
            returned < 500,
            "show_in_folder waited {returned} ms for gdbus"
        );
        let shown = std::fs::read_to_string(&opened).unwrap_or_default();
        assert_eq!(
            shown.trim(),
            folder.display().to_string(),
            "the folder wasn't opened"
        );
        // The folder opened after the limit, not after gdbus's 30 s.
        assert!(took < Duration::from_secs(20), "took {took:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The child of [`show_in_folder_follows_the_chosen_file_manager`]: the file it shows.
    const CHOSEN_CHILD: &str = "MDM_TEST_SHOW_IN_CHOSEN_CHILD";

    /// #2673: with Nemo chosen for folders (`xdg-mime`) while Nautilus answers FileManager1 (its
    /// D-Bus service file; nothing runs under the name), Show in folder opens the folder through
    /// `xdg-open` and never asks FileManager1; with Nautilus chosen, FileManager1 is asked. Here
    /// `gdbus` notes each call, `xdg-open` what it opened, in a made-up home and data folder.
    #[test]
    fn show_in_folder_follows_the_chosen_file_manager() {
        use std::time::{Duration, Instant};
        if let Some(file) = std::env::var_os(CHOSEN_CHILD) {
            let file = std::path::PathBuf::from(file);
            super::show_in_folder(&file);
            // Its threads: wait for either program to be run before the child ends.
            let (opened, asked) = (
                file.with_file_name("opened.txt"),
                file.with_file_name("asked.txt"),
            );
            let until = Instant::now() + Duration::from_secs(15);
            while !opened.exists() && !asked.exists() && Instant::now() < until {
                // sleep-ok: the poll interval while waiting for either program to run.
                std::thread::sleep(Duration::from_millis(50));
            }
            // sleep-ok: the point: a second program (ShowItems after it) runs in this time.
            std::thread::sleep(Duration::from_millis(300));
            return;
        }
        let root = std::env::temp_dir().join(format!("mdm-show-2673-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (bin, folder, share) = (root.join("bin"), root.join("Downloads"), root.join("share"));
        for d in [
            &bin,
            &folder,
            &share.join("dbus-1/services"),
            &share.join("applications"),
        ] {
            std::fs::create_dir_all(d).unwrap();
        }
        let file = folder.join("done.zip");
        std::fs::write(&file, b"test").unwrap();
        let (opened, asked) = (folder.join("opened.txt"), folder.join("asked.txt"));
        let tool = |name: &str, body: String| {
            super::write_program(&bin.join(name), format!("#!/bin/sh\n{body}\n").as_bytes());
        };
        // Nothing owns the name (the bus's question fails); ShowItems is noted.
        tool(
            "gdbus",
            format!(
                "case \"$*\" in *GetConnectionUnixProcessID*) exit 1;; esac\necho \"$*\" >> '{}'",
                asked.display()
            ),
        );
        tool("xdg-open", format!("echo \"$1\" > '{}'", opened.display()));
        std::fs::write(
            share.join("dbus-1/services/org.freedesktop.FileManager1.service"),
            "[D-BUS Service]\nName=org.freedesktop.FileManager1\nExec=/usr/bin/nautilus --gapplication-service\n",
        )
        .unwrap();
        std::fs::write(
            share.join("applications/nemo.desktop"),
            "[Desktop Entry]\nType=Application\nExec=nemo %U\n",
        )
        .unwrap();
        std::fs::write(
            share.join("applications/org.gnome.Nautilus.desktop"),
            "[Desktop Entry]\nType=Application\nExec=nautilus --new-window %U\n",
        )
        .unwrap();
        let path = format!("{}:/usr/bin:/bin", bin.display());
        let run = |chosen: &str| {
            let _ = std::fs::remove_file(&opened);
            let _ = std::fs::remove_file(&asked);
            tool("xdg-mime", format!("echo {chosen}"));
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "unix::tests::show_in_folder_follows_the_chosen_file_manager",
                    "--exact",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(CHOSEN_CHILD, &file)
                .env("PATH", &path)
                .env("HOME", root.join("home"))
                .env("XDG_DATA_HOME", root.join("home/.local/share"))
                .env("XDG_DATA_DIRS", &share)
                .env("XDG_CONFIG_HOME", root.join("home/.config"))
                .env_remove("XDG_CONFIG_DIRS")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            (
                std::fs::read_to_string(&opened).unwrap_or_default(),
                std::fs::read_to_string(&asked).unwrap_or_default(),
            )
        };
        let (shown, called) = run("nemo.desktop");
        assert_eq!(
            shown.trim(),
            folder.display().to_string(),
            "Nemo's folder wasn't opened"
        );
        assert_eq!(called, "", "FileManager1 was asked with Nemo chosen");
        let (shown, called) = run("org.gnome.Nautilus.desktop");
        assert!(
            called.contains("ShowItems"),
            "FileManager1 wasn't asked: {called:?}"
        );
        assert_eq!(shown, "", "the folder was opened beside ShowItems");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// #2665: the one-colour tray icon only where the desktop's tray draws it in the panel's
    /// colour; the colour icon elsewhere.
    #[test]
    fn the_tray_icon_is_one_colour_where_the_tray_recolours_it() {
        for d in ["KDE", "GNOME", "ubuntu:GNOME", "GNOME-Classic:GNOME"] {
            assert!(super::tray_recolours(d), "{d}");
        }
        for d in ["", "LXQt", "MATE", "sway", "Hyprland"] {
            assert!(!super::tray_recolours(d), "{d}");
        }
    }
}

/// Write a program a test then runs: `content` goes to `path`, executable.
///
/// A `sh` of its own writes it, never this process: a file written here while another test's
/// thread starts a program is handed to that child still open for writing, and Linux refuses to
/// run a file open for writing anywhere ("Text file busy"), so running it would fail now and
/// then.
#[cfg(test)]
fn write_program(path: &Path, content: &[u8]) {
    use std::io::Write;
    let mut sh = Command::new("/bin/sh")
        .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    sh.stdin.take().unwrap().write_all(content).unwrap();
    assert!(sh.wait().unwrap().success(), "{}", path.display());
}

#[cfg(all(test, target_os = "linux"))]
mod session_end_tests {
    use super::{SessionEnd, again_ends_now, ask_end, hear_signals, ignored, session_ending};
    use std::time::Duration;

    #[test]
    fn each_end_is_kept_as_its_own_code_and_none_as_zero() {
        for why in SessionEnd::ALL {
            assert_ne!(why.code(), 0);
            assert_eq!(SessionEnd::of_code(why.code()), Some(why));
        }
        assert_eq!(SessionEnd::of_code(0), None);
        assert_eq!(SessionEnd::of_code(99), None);
        assert_eq!(SessionEnd::Terminated.signal(), Some(libc::SIGTERM));
        assert_eq!(SessionEnd::DisplayLost.signal(), None);
    }

    /// Once the end is under way, only Ctrl+C again cuts it short: systemd's SIGHUP right after
    /// its SIGTERM at shutdown (seen in the lab's VM) must not.
    #[test]
    fn only_ctrl_c_again_cuts_the_end_short() {
        assert!(again_ends_now(SessionEnd::Interrupted));
        assert!(!again_ends_now(SessionEnd::HungUp));
        assert!(!again_ends_now(SessionEnd::Terminated));
        assert!(!again_ends_now(SessionEnd::DisplayLost));
    }

    /// A real SIGHUP to this process (tokio's handler in place, so it doesn't end it): the end is
    /// asked for, the window woken, and `session_ending` gives it to the window's next frame. A
    /// second ask is refused (Ctrl+C again would end the process: not tried here). The only test
    /// that touches the end's flag (it's the process's).
    #[test]
    #[allow(unsafe_code)]
    fn a_signal_asks_for_the_end_and_wakes_the_window_once() {
        if ignored(libc::SIGHUP) {
            // Run under nohup: MDM leaves an ignored SIGHUP ignored, so nothing would come.
            return;
        }
        assert_eq!(session_ending(), None);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (tx, woken) = std::sync::mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        hear_signals(
            rt.handle(),
            std::sync::Arc::new(move || {
                let _ = tx.lock().unwrap().send(());
            }),
            None,
        );
        // The listeners are spawned tasks: once SIGHUP's handler is tokio's (the default one
        // would end the test's process), and its listener settled, one SIGHUP.
        let handled = |sig| {
            // SAFETY: zeroed is a valid `sigaction` for the call to fill.
            let mut now: libc::sigaction = unsafe { std::mem::zeroed() };
            // SAFETY: a null new action only reads the current one.
            unsafe { libc::sigaction(sig, std::ptr::null(), &mut now) };
            now.sa_sigaction != libc::SIG_DFL
        };
        let mut waited = 0;
        while !handled(libc::SIGHUP) {
            assert!(waited < 100, "SIGHUP's handler wasn't installed");
            std::thread::sleep(Duration::from_millis(20));
            waited += 1;
        }
        std::thread::sleep(Duration::from_millis(200));
        // SAFETY: a signal to this process, which tokio's handler (installed above) takes.
        unsafe { libc::kill(libc::getpid(), libc::SIGHUP) };
        assert!(
            woken.recv_timeout(Duration::from_secs(5)).is_ok(),
            "the window wasn't woken"
        );
        assert_eq!(session_ending(), Some(SessionEnd::HungUp));
        // Asked again (here directly: a second signal would end the test's process).
        assert!(!ask_end(SessionEnd::Terminated));
        assert_eq!(session_ending(), Some(SessionEnd::HungUp));
    }
}

#[cfg(test)]
mod host_copy_tests {
    use super::{HOST, MANIFEST, install_host_copy, registration_in, registration_with, runs};
    use crate::extension::Registration;
    use mdm_ipc::browsers::Family;
    use std::path::Path;

    fn program(dir: &Path, name: &str, body: &str) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    /// #253: the AppImage's helper is copied out of its mount, executable, with the AppImage's
    /// path beside it; a copy that went missing is made again at the next start.
    #[test]
    fn the_helper_is_copied_and_repaired() {
        let t = tempfile::tempdir().unwrap();
        let from = program(t.path(), "mount-host", "echo one");
        let dir = t.path().join("data/browser-host");
        let image = Path::new("/home/u/Apps/MDM.AppImage");
        let copy = install_host_copy(&from, &dir, image).unwrap();
        assert_eq!(copy, dir.join(HOST));
        assert!(runs(&copy));
        assert_eq!(std::fs::read(&copy).unwrap(), std::fs::read(&from).unwrap());
        assert_eq!(
            std::fs::read_to_string(dir.join("app-path")).unwrap(),
            "/home/u/Apps/MDM.AppImage"
        );
        // Moved by an AppImage manager, and the copy deleted: both put right.
        std::fs::remove_file(&copy).unwrap();
        let moved = Path::new("/home/u/Applications/mdm.appimage");
        install_host_copy(&from, &dir, moved).unwrap();
        assert!(runs(&copy));
        assert_eq!(
            std::fs::read_to_string(dir.join("app-path")).unwrap(),
            moved.to_str().unwrap()
        );
        // Not executable any more: made so again.
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        assert!(!runs(&copy));
        install_host_copy(&from, &dir, moved).unwrap();
        assert!(runs(&copy));
        // Nothing temporary is left behind.
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
        assert_eq!(left.len(), 2, "{left:?}");
    }

    /// #253: a browser still runs the old copy (writing over a running program fails with "Text
    /// file busy"): the new one replaces it all the same, and the old one keeps running.
    #[test]
    fn the_helper_is_replaced_while_a_browser_runs_it() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("browser-host");
        std::fs::create_dir_all(&dir).unwrap();
        // A real program (a script would run as the shell, its file only read). The shell, which
        // runs under any name: Ubuntu 26.04's `sleep` is one program for every core tool, telling
        // them apart by the name it's started under, so a copy of it named after the helper ended
        // at once. `; :` keeps the shell from replacing itself with `sleep`.
        let old = dir.join(HOST);
        super::write_program(&old, &std::fs::read("/bin/sh").unwrap());
        let mut running = std::process::Command::new(&old)
            .args(["-c", "sleep 30; :"])
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(running.try_wait().unwrap().is_none(), "the old copy runs");
        assert!(
            std::fs::write(&old, b"x").is_err() || cfg!(target_os = "macos"),
            "Linux refuses to write over a running program"
        );
        let from = program(t.path(), "new-host", "echo two");
        let copy = install_host_copy(&from, &dir, Path::new("/x.AppImage")).unwrap();
        assert_eq!(std::fs::read(&copy).unwrap(), std::fs::read(&from).unwrap());
        assert!(
            running.try_wait().unwrap().is_none(),
            "the old copy still runs"
        );
        let _ = running.kill();
        let _ = running.wait();
    }

    #[test]
    fn a_copy_that_cant_be_made_says_why() {
        let t = tempfile::tempdir().unwrap();
        let err = install_host_copy(
            &t.path().join("no-such-host"),
            &t.path().join("browser-host"),
            Path::new("/x.AppImage"),
        )
        .unwrap_err();
        assert!(err.contains("no-such-host"), "{err}");
    }

    /// Test browser integration: every user folder must have the manifest, naming a helper that
    /// runs; a manifest naming a missing helper is said as such (#253).
    #[test]
    fn registration_reads_the_manifests_and_their_helper() {
        let t = tempfile::tempdir().unwrap();
        let helper = program(t.path(), HOST, "true");
        let (a, b) = (t.path().join("a"), t.path().join("b"));
        for d in [&a, &b] {
            std::fs::create_dir_all(d).unwrap();
        }
        let write = |dir: &Path, path: &Path| {
            let json =
                serde_json::json!({ "name": "com.misterdownloadmanager.host", "path": path });
            std::fs::write(dir.join(MANIFEST), json.to_string()).unwrap();
        };
        let dirs = || vec![(a.clone(), Family::Chromium), (b.clone(), Family::Gecko)];
        assert_eq!(registration_in(vec![], false), Registration::NoBrowser);
        assert_eq!(registration_in(dirs(), false), Registration::Missing);
        write(&a, &helper);
        assert_eq!(
            registration_in(dirs(), false),
            Registration::Missing,
            "one browser's folder lacks it"
        );
        assert_eq!(
            registration_in(dirs(), true),
            Registration::Ready,
            "everyone's: one is enough"
        );
        write(&b, &helper);
        assert_eq!(registration_in(dirs(), false), Registration::Ready);
        let gone = t.path().join("gone/misterdownloadmanager-nmhost");
        write(&b, &gone);
        assert_eq!(
            registration_in(dirs(), false),
            Registration::HelperMissing(gone.clone())
        );
        assert_eq!(registration_in(dirs(), true), Registration::Ready);
    }

    /// #1218: a browser's folder the system refused (macOS: "Operation not permitted") is said
    /// as such, with the folder; one that works for everyone is still enough; Linux never says
    /// it (`registration_in` asks only on macOS).
    #[test]
    fn a_refused_folder_is_said_as_refused() {
        let t = tempfile::tempdir().unwrap();
        let helper = program(t.path(), HOST, "true");
        let (a, b) = (t.path().join("a"), t.path().join("b"));
        std::fs::create_dir_all(&a).unwrap();
        let json = serde_json::json!({ "name": "com.misterdownloadmanager.host", "path": helper });
        std::fs::write(a.join(MANIFEST), json.to_string()).unwrap();
        let dirs = || vec![(a.clone(), Family::Chromium), (b.clone(), Family::Chromium)];
        let refuses_b = |d: &Path| d == b;
        assert_eq!(
            registration_with(dirs(), false, &refuses_b),
            Registration::Refused(b.clone())
        );
        assert_eq!(
            registration_with(dirs(), true, &refuses_b),
            Registration::Ready
        );
        assert_eq!(
            registration_with(dirs(), false, &|_| false),
            Registration::Missing
        );
        if cfg!(target_os = "linux") {
            assert_eq!(registration_in(dirs(), false), Registration::Missing);
        }
    }
}

// ---- pop-ups that wait (#1773, hold.rs) ---------------------------------------------------

/// The session's lock as logind last said it (`LockedHint`): 0 not known, 1 unlocked, 2 locked.
#[cfg(target_os = "linux")]
static SESSION_LOCKED: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Linux: why MDM's pop-ups wait now: the session locked (logind's `LockedHint`, which GNOME's
/// and KDE's lock screens set), or the active X11 window full screen (`_NET_WM_STATE_FULLSCREEN`:
/// a game, a video, a presentation; on Wayland, the programs that run on XWayland, as most games
/// do). A Wayland program's own full screen can't be seen: Wayland tells no program about
/// another's windows. Nor is the desktop's idle inhibition taken for "busy": a video playing in a
/// window, or music, holds it too. None where neither can be known: pop-ups show as before.
#[cfg(target_os = "linux")]
pub fn pop_ups_wait() -> Option<crate::hold::Busy> {
    watch_session_lock();
    if SESSION_LOCKED.load(std::sync::atomic::Ordering::Relaxed) == 2 {
        return Some(crate::hold::Busy::Away);
    }
    active_window_full_screen().then_some(crate::hold::Busy::FullScreen)
}

/// Follows logind's `LockedHint` for this session on a thread of its own, from the first call.
#[cfg(target_os = "linux")]
fn watch_session_lock() {
    static WATCH: std::sync::Once = std::sync::Once::new();
    WATCH.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("session-lock".into())
            .spawn(|| {
                let set = |locked: bool| {
                    let v = if locked { 2 } else { 1 };
                    if SESSION_LOCKED.swap(v, std::sync::atomic::Ordering::Relaxed) != v {
                        tracing::info!(
                            "the session is {}",
                            if locked { "locked" } else { "unlocked" }
                        );
                    }
                };
                let watch = || -> zbus::Result<()> {
                    let conn = zbus::blocking::Connection::system()?;
                    // The user's graphical session, whose screen locks (logind's `User.Display`);
                    // else "auto": this program's session, or its user's graphical one when the
                    // program runs outside a session (started by the desktop's systemd user
                    // manager); "self" on a logind before "auto". The program's own session can
                    // be another one, without a screen (a remote login that started it).
                    let display = zbus::blocking::Proxy::new(
                        &conn,
                        "org.freedesktop.login1",
                        "/org/freedesktop/login1/user/self",
                        "org.freedesktop.login1.User",
                    )
                    .and_then(|user| {
                        user.get_property::<(String, zbus::zvariant::OwnedObjectPath)>("Display")
                    })
                    .ok()
                    .map(|(_, path)| path.to_string())
                    .filter(|path| path != "/");
                    let session = display
                        .into_iter()
                        .chain([
                            "/org/freedesktop/login1/session/auto".to_owned(),
                            "/org/freedesktop/login1/session/self".to_owned(),
                        ])
                        .find_map(|path| {
                            let p = zbus::blocking::Proxy::new(
                                &conn,
                                "org.freedesktop.login1",
                                path.clone(),
                                "org.freedesktop.login1.Session",
                            )
                            .ok()?;
                            let now = p.get_property::<bool>("LockedHint").ok()?;
                            Some((p, now, path))
                        });
                    let Some((session, now, path)) = session else {
                        return Err(zbus::Error::Failure("no session of logind's".into()));
                    };
                    tracing::info!("the session's lock: followed on {path}");
                    set(now);
                    for change in session.receive_property_changed::<bool>("LockedHint") {
                        set(change.get()?);
                    }
                    Ok(())
                };
                if let Err(e) = watch() {
                    tracing::info!("the session's lock isn't known: {e}");
                }
            });
    });
}

/// Whether the X server's active window (EWMH `_NET_ACTIVE_WINDOW`) belongs to another program:
/// the window in front, as the window manager says, whoever it gave the keyboard to. An open menu
/// asks while it is open (chrome.rs): XWayland can leave the X input focus with MDM's window
/// while the user is in another program, so the focus alone can't tell (#859's counterpart for
/// X11). Every window of MDM's counts as ours by its `_NET_WM_PID`: the main window, a dialog, a
/// progress window. A window of no known program (a Wayland window has no X window: GNOME's
/// Mutter leaves a bare placeholder there) is another program's. Unknown, and so left to the
/// focus and FOCUS_GRACE (#250): no window at all (the desktop, and what Mutter reports in
/// between), a window manager that says nothing (no EWMH), and no X server.
#[cfg(target_os = "linux")]
pub fn active_window_is_another_program() -> bool {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
    /// The X server's connection for this question, and the atoms it asks with.
    struct ActiveLook {
        conn: x11rb::rust_connection::RustConnection,
        root: u32,
        active: u32,
        pid: u32,
    }
    // Not tried yet: None; no X server: Some(None).
    static X11: std::sync::Mutex<Option<Option<ActiveLook>>> = std::sync::Mutex::new(None);
    if std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
        return false;
    }
    let Ok(mut x11) = X11.lock() else {
        return false;
    };
    let connect = || -> Result<ActiveLook, Box<dyn std::error::Error>> {
        let (conn, screen) = x11rb::rust_connection::RustConnection::connect(None)?;
        let atom = |name: &[u8]| -> Result<u32, Box<dyn std::error::Error>> {
            Ok(conn.intern_atom(false, name)?.reply()?.atom)
        };
        let (active, pid) = (atom(b"_NET_ACTIVE_WINDOW")?, atom(b"_NET_WM_PID")?);
        Ok(ActiveLook {
            root: conn.setup().roots[screen].root,
            conn,
            active,
            pid,
        })
    };
    let look = x11.get_or_insert_with(|| connect().ok());
    let Some(x) = look.as_ref() else {
        return false;
    };
    let ask = || -> Result<bool, Box<dyn std::error::Error>> {
        let front = x
            .conn
            .get_property(false, x.root, x.active, AtomEnum::WINDOW, 0, 1)?
            .reply()?;
        // No value: the window manager doesn't say (_NET_ACTIVE_WINDOW is missing, an X11 window
        // manager without EWMH). Unknown, as before.
        let Some(window) = front.value32().and_then(|mut v| v.next()) else {
            return Ok(false);
        };
        // No window at all: the desktop, and what Mutter reports between two of MDM's own windows
        // (0x0). Unknown, as #250 asks: the focus and FOCUS_GRACE decide, so a menu moving between
        // our windows isn't shut by a gap.
        if window == x11rb::NONE {
            return Ok(false);
        }
        // A window the window manager names but that is gone before it answers: not MDM's.
        let pid = match x
            .conn
            .get_property(false, window, x.pid, AtomEnum::CARDINAL, 0, 1)
        {
            Ok(cookie) => match cookie.reply() {
                Ok(reply) => reply.value32().and_then(|mut v| v.next()),
                Err(_) => return Ok(true),
            },
            Err(_) => return Ok(true),
        };
        // A window with no process id is no window of MDM's (the windows of its own are made by
        // the window library, which sets one): Mutter's bare placeholder for a Wayland window, or
        // another program that sets none. Ours, and only then, false.
        Ok(pid.is_none_or(|pid| pid != std::process::id()))
    };
    match ask() {
        Ok(elsewhere) => elsewhere,
        Err(_) => {
            // The window gone between the two questions, or the connection lost: asked again
            // next time, over a new connection.
            *x11 = None;
            false
        }
    }
}

/// The X server's connection for [`active_window_full_screen`], and the atoms it asks with.
#[cfg(target_os = "linux")]
struct FullScreenLook {
    conn: x11rb::rust_connection::RustConnection,
    root: u32,
    active: u32,
    state: u32,
    full: u32,
}

/// Whether the X server's active window is full screen (EWMH). False without an X server.
#[cfg(target_os = "linux")]
fn active_window_full_screen() -> bool {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
    // Not tried yet: None; no X server: Some(None).
    static X11: std::sync::Mutex<Option<Option<FullScreenLook>>> = std::sync::Mutex::new(None);
    if std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
        return false;
    }
    let Ok(mut x11) = X11.lock() else {
        return false;
    };
    let connect = || -> Result<FullScreenLook, Box<dyn std::error::Error>> {
        let (conn, screen) = x11rb::rust_connection::RustConnection::connect(None)?;
        let atom = |name: &[u8]| -> Result<u32, Box<dyn std::error::Error>> {
            Ok(conn.intern_atom(false, name)?.reply()?.atom)
        };
        let (active, state, full) = (
            atom(b"_NET_ACTIVE_WINDOW")?,
            atom(b"_NET_WM_STATE")?,
            atom(b"_NET_WM_STATE_FULLSCREEN")?,
        );
        let root = conn.setup().roots[screen].root;
        Ok(FullScreenLook {
            conn,
            root,
            active,
            state,
            full,
        })
    };
    let look = x11.get_or_insert_with(|| connect().ok());
    let Some(x) = look.as_ref() else {
        return false;
    };
    let ask = || -> Result<bool, Box<dyn std::error::Error>> {
        let active = x
            .conn
            .get_property(false, x.root, x.active, AtomEnum::WINDOW, 0, 1)?
            .reply()?;
        let Some(window) = active.value32().and_then(|mut v| v.next()) else {
            return Ok(false);
        };
        if window == x11rb::NONE {
            return Ok(false);
        }
        let state = x
            .conn
            .get_property(false, window, x.state, AtomEnum::ATOM, 0, 64)?
            .reply()?;
        Ok(state.value32().is_some_and(|mut v| v.any(|a| a == x.full)))
    };
    match ask() {
        Ok(full) => full,
        Err(_) => {
            // A window gone between the two questions, or the connection lost: asked again
            // next time, over a new connection.
            *x11 = None;
            false
        }
    }
}

#[cfg(test)]
mod startup_tests {
    use super::{DELETED, StartupState, entry_program, present, startup_entry, startup_state};
    use std::path::{Path, PathBuf};

    /// The entries versions before 0.5.0 wrote: the program alone.
    fn old_entry(exe: &str, macos: bool) -> String {
        if macos {
            format!(
                "<plist version=\"1.0\">\n<dict>\n  <key>ProgramArguments</key><array>\
                 <string>{exe}</string></array>\n  <key>RunAtLoad</key><true/>\n</dict>\n</plist>\n"
            )
        } else {
            format!("[Desktop Entry]\nType=Application\nExec=\"{exe}\"\nTerminal=false\n")
        }
    }

    /// What an entry does for `exe` on a system where every program named is there, as named.
    fn state(text: &str, exe: &str, macos: bool) -> StartupState {
        startup_state(text, Path::new(exe), macos, |p| Some(PathBuf::from(p)))
    }

    /// The autostart entry and the LaunchAgent start MDM with `/startup` (#226), and name the
    /// program as it is, quoting and all.
    #[test]
    fn the_startup_entries_start_mdm_in_the_tray() {
        for exe in [
            "/home/ana/Apps/Mister Download Manager.AppImage",
            "/opt/mdm/misterdownloadmanager",
            "/Applications/Mister Download Manager.app/Contents/MacOS/misterdownloadmanager",
            "/home/a\"b$c/m&d<m>",
        ] {
            for macos in [false, true] {
                let text = startup_entry(Path::new(exe), macos);
                assert!(text.contains("/startup"), "{text}");
                assert_eq!(entry_program(&text, macos).as_deref(), Some(exe), "{text}");
                assert_eq!(state(&text, exe, macos), StartupState::Ours, "{text}");
            }
        }
        let desktop = startup_entry(Path::new("/opt/mdm/misterdownloadmanager"), false);
        assert!(desktop.contains("Exec=\"/opt/mdm/misterdownloadmanager\" /startup\n"));
        let plist = startup_entry(Path::new("/opt/mdm/misterdownloadmanager"), true);
        assert!(plist.contains(
            "<array><string>/opt/mdm/misterdownloadmanager</string><string>/startup</string></array>"
        ));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn switching_login_on_and_off_installs_and_removes_the_agent() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("LaunchAgents/mdm.plist");
        let exe = "/Applications/Mister Download Manager.app/Contents/MacOS/misterdownloadmanager";
        super::write_startup_entry(&file, Path::new(exe), true);
        let plist = std::fs::read_to_string(&file).unwrap();
        assert_eq!(state(&plist, exe, true), StartupState::Ours);
        assert!(plist.contains("<key>RunAtLoad</key><true/>"));
        super::write_startup_entry(&file, Path::new(exe), false);
        assert!(!file.exists());
    }

    /// An entry of a version before 0.5.0 for this program is written again; another copy's is not.
    #[test]
    fn old_startup_entries_are_rewritten() {
        let exe = "/home/ana/Apps/Mister Download Manager.AppImage";
        for macos in [false, true] {
            assert_eq!(
                state(&old_entry(exe, macos), exe, macos),
                StartupState::Outdated
            );
            assert_eq!(
                state(&old_entry("/elsewhere/mdm.AppImage", macos), exe, macos),
                StartupState::Other
            );
        }
    }

    /// #1484: an entry that starts nothing isn't "on". One naming the path this program had
    /// before an upgrade replaced it while it ran, or a program that's gone, is stale (written
    /// again at the next start, or when Options turns it on); so is one naming no program.
    #[test]
    fn an_entry_naming_a_program_that_is_gone_is_stale() {
        let exe = "/usr/bin/misterdownloadmanager";
        let replaced = format!("{exe}{DELETED}");
        let text = startup_entry(Path::new(&replaced), false);
        assert_eq!(state(&text, exe, false), StartupState::Stale, "{text}");
        let moved = "/home/ana/Apps/MDM-0.5.1.AppImage";
        let gone = |p: &str| (p != moved).then(|| PathBuf::from(p));
        for macos in [false, true] {
            let text = startup_entry(Path::new(moved), macos);
            assert_eq!(
                startup_state(&text, Path::new(exe), macos, gone),
                StartupState::Stale
            );
        }
        assert_eq!(state("", exe, false), StartupState::Stale);
        assert_eq!(
            state("[Desktop Entry]\nExec=\n", exe, false),
            StartupState::Stale
        );
    }

    /// The program named through a link (/usr/bin to /opt) is this one all the same.
    #[test]
    fn a_link_to_this_program_is_this_program() {
        let exe = "/opt/mdm/misterdownloadmanager";
        let text = startup_entry(Path::new("/usr/bin/misterdownloadmanager"), false);
        let links = |p: &str| {
            Some(PathBuf::from(if p == "/usr/bin/misterdownloadmanager" {
                exe
            } else {
                p
            }))
        };
        assert_eq!(
            startup_state(&text, Path::new(exe), false, links),
            StartupState::Ours
        );
    }

    /// #1484: an entry turned off in the desktop's startup settings (Cinnamon's and GNOME's
    /// switch writes X-GNOME-Autostart-enabled=false; Hidden=true is the specification's own) is
    /// off, whatever it starts; only the [Desktop Entry] group counts.
    #[test]
    fn an_entry_turned_off_in_the_desktops_settings_is_off() {
        let exe = "/usr/bin/misterdownloadmanager";
        let on = startup_entry(Path::new(exe), false);
        assert!(on.contains("X-GNOME-Autostart-enabled=true"));
        let off = on.replace(
            "X-GNOME-Autostart-enabled=true",
            "X-GNOME-Autostart-enabled=false",
        );
        assert_eq!(state(&off, exe, false), StartupState::Off);
        assert_eq!(
            state(&format!("{on}Hidden=true\n"), exe, false),
            StartupState::Off
        );
        assert_eq!(
            state(
                &format!("{on}X-MATE-Autostart-enabled = False\n"),
                exe,
                false
            ),
            StartupState::Off
        );
        assert_eq!(
            state(&format!("{on}Hidden=false\n"), exe, false),
            StartupState::Ours
        );
        assert_eq!(
            state(
                &format!("{on}\n[Desktop Action x]\nHidden=true\n"),
                exe,
                false
            ),
            StartupState::Ours
        );
    }

    /// The running program's path without Linux's " (deleted)", which an upgrade adds to it
    /// while it runs: the new file is where the old one was.
    #[test]
    fn a_replaced_programs_path_is_where_its_new_file_is() {
        assert_eq!(
            present(PathBuf::from(format!("/nowhere/mdm-test-program{DELETED}"))),
            PathBuf::from("/nowhere/mdm-test-program")
        );
        assert_eq!(
            present(PathBuf::from("/usr/bin/misterdownloadmanager")),
            PathBuf::from("/usr/bin/misterdownloadmanager")
        );
        // A file that really is named so stays as it is.
        let dir = tempfile::tempdir().unwrap();
        let named = dir.path().join(format!("odd{DELETED}"));
        std::fs::write(&named, b"").unwrap();
        assert_eq!(present(named.clone()), named);
    }
}
// Sign-in secrets in the system's keychain (#44, secrets.rs). Linux: the Secret Service
// (GNOME Keyring, KeePassXC, KDE's wallet in its Secret Service mode) over D-Bus, its default
// collection only, and only while it is unlocked: MDM never unlocks it nor answers a prompt
// (desktops that log in on their own often have a locked keyring, #164), so a locked or missing
// keyring leaves the secrets in the owner-only settings. macOS: the login keychain's generic
// passwords (SecItemAdd / SecItemCopyMatching, through security-framework).

// Android: the keystore and wake locks, which the Android app holds (android.rs); its exact
// alarm is set from wake.rs itself (it takes the queue and its start as well).
#[cfg(target_os = "android")]
pub use crate::android::{
    default_browser, file_icon, keep_awake, keychain_delete, keychain_list, keychain_probe,
    keychain_read, keychain_write, thumbnail,
};

#[cfg(target_os = "linux")]
pub use secret_service::{
    delete as keychain_delete, list as keychain_list, probe as keychain_probe,
    read as keychain_read, write as keychain_write,
};

#[cfg(target_os = "macos")]
pub use mac_keychain::{
    delete as keychain_delete, list as keychain_list, probe as keychain_probe,
    read as keychain_read, write as keychain_write,
};

#[cfg(target_os = "linux")]
mod secret_service {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

    use crate::secrets::Fault;

    const BUS: &str = "org.freedesktop.secrets";
    const ROOT: &str = "/org/freedesktop/secrets";
    const SERVICE: &str = "org.freedesktop.Secret.Service";
    const COLLECTION: &str = "org.freedesktop.Secret.Collection";
    const ITEM: &str = "org.freedesktop.Secret.Item";
    const SESSION: &str = "org.freedesktop.Secret.Session";
    /// Groups MDM's entries in Seahorse and the like.
    const SCHEMA: &str = "io.github.anefzaoui.misterdownloadmanager.Secret";

    /// The D-Bus error's kind; its text (the service's own words) is never kept.
    fn fault(e: zbus::Error) -> Fault {
        let name = match &e {
            zbus::Error::MethodError(name, _, _) => name.as_str().to_owned(),
            zbus::Error::FDO(f) => zbus::DBusError::name(&**f).as_str().to_owned(),
            zbus::Error::InputOutput(_)
            | zbus::Error::Address(_)
            | zbus::Error::Connection(..)
            | zbus::Error::Handshake(_) => return Fault::Missing,
            _ => return Fault::Failed("D-Bus call failed".into()),
        };
        if name == "org.freedesktop.Secret.Error.IsLocked" {
            Fault::Locked
        } else if name.starts_with("org.freedesktop.DBus.Error.") {
            // No such service, none to start, no such object or method: no keyring.
            Fault::Missing
        } else {
            Fault::Failed(name)
        }
    }

    /// The session bus, once (a call answers within 5 s or is taken as no keyring).
    fn connection() -> Result<Connection, Fault> {
        static CONN: Mutex<Option<Connection>> = Mutex::new(None);
        let mut held = CONN.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = &*held {
            return Ok(c.clone());
        }
        let conn = zbus::blocking::connection::Builder::session()
            .and_then(|b| b.method_timeout(std::time::Duration::from_secs(5)).build())
            .map_err(|_| Fault::Missing)?;
        *held = Some(conn.clone());
        Ok(conn)
    }

    fn proxy<'a>(conn: &Connection, path: &'a str, iface: &'a str) -> Result<Proxy<'a>, Fault> {
        zbus::blocking::proxy::Builder::<Proxy<'a>>::new(conn)
            .destination(BUS)
            .and_then(|b| b.path(path))
            .and_then(|b| b.interface(iface))
            .map(|b| b.cache_properties(zbus::proxy::CacheProperties::No))
            .and_then(|b| b.build())
            .map_err(fault)
    }

    /// A session with the service ("plain": the secret crosses only the user's own session bus),
    /// closed when dropped.
    struct Session {
        conn: Connection,
        path: OwnedObjectPath,
    }

    impl Session {
        fn open() -> Result<Session, Fault> {
            let conn = connection()?;
            let (_, path): (OwnedValue, OwnedObjectPath) = proxy(&conn, ROOT, SERVICE)?
                .call("OpenSession", &("plain", Value::from("")))
                .map_err(fault)?;
            Ok(Session { conn, path })
        }

        fn path(&self) -> ObjectPath<'_> {
            self.path.as_ref()
        }

        /// The default collection, only while it is unlocked (never unlocked from here).
        fn collection(&self) -> Result<OwnedObjectPath, Fault> {
            let path: OwnedObjectPath = proxy(&self.conn, ROOT, SERVICE)?
                .call("ReadAlias", &("default",))
                .map_err(fault)?;
            if path.as_str() == "/" {
                return Err(Fault::Missing);
            }
            let locked: bool = proxy(&self.conn, path.as_str(), COLLECTION)?
                .get_property("Locked")
                .map_err(fault)?;
            if locked {
                return Err(Fault::Locked);
            }
            Ok(path)
        }

        /// MDM's items of `service` (one account's, or all): (unlocked, locked).
        fn find(
            &self,
            service: &str,
            account: Option<&str>,
        ) -> Result<(Vec<OwnedObjectPath>, Vec<OwnedObjectPath>), Fault> {
            let mut attrs = HashMap::from([("service", service)]);
            if let Some(account) = account {
                attrs.insert("account", account);
            }
            proxy(&self.conn, ROOT, SERVICE)?
                .call("SearchItems", &(attrs,))
                .map_err(fault)
        }
    }

    impl Drop for Session {
        fn drop(&mut self) {
            if let Ok(p) = proxy(&self.conn, self.path.as_str(), SESSION) {
                let _ = p.call::<_, _, ()>("Close", &());
            }
        }
    }

    pub fn probe(_service: &str) -> Result<(), Fault> {
        Session::open()?.collection().map(|_| ())
    }

    pub fn read(service: &str, account: &str) -> Result<Option<String>, Fault> {
        let s = Session::open()?;
        let (unlocked, locked) = s.find(service, Some(account))?;
        let Some(item) = unlocked.first() else {
            return if locked.is_empty() {
                Ok(None)
            } else {
                Err(Fault::Locked)
            };
        };
        let (_, _, value, _): (OwnedObjectPath, Vec<u8>, Vec<u8>, String) =
            proxy(&s.conn, item.as_str(), ITEM)?
                .call("GetSecret", &(s.path(),))
                .map_err(fault)?;
        String::from_utf8(value)
            .map(Some)
            .map_err(|_| Fault::Failed("not UTF-8".into()))
    }

    pub fn write(service: &str, account: &str, label: &str, secret: &str) -> Result<(), Fault> {
        let s = Session::open()?;
        let collection = s.collection()?;
        let attrs = HashMap::from([
            ("service", service),
            ("account", account),
            ("xdg:schema", SCHEMA),
        ]);
        let props = HashMap::from([
            ("org.freedesktop.Secret.Item.Label", Value::from(label)),
            ("org.freedesktop.Secret.Item.Attributes", Value::from(attrs)),
        ]);
        let value = (
            s.path(),
            Vec::<u8>::new(),
            secret.as_bytes(),
            "text/plain; charset=utf8",
        );
        let (_, prompt): (OwnedObjectPath, OwnedObjectPath) =
            proxy(&s.conn, collection.as_str(), COLLECTION)?
                .call("CreateItem", &(props, value, true))
                .map_err(fault)?;
        // It wants to ask the user (to unlock): never done from here.
        if prompt.as_str() != "/" {
            return Err(Fault::Locked);
        }
        Ok(())
    }

    pub fn delete(service: &str, account: &str) -> Result<(), Fault> {
        let s = Session::open()?;
        let (unlocked, locked) = s.find(service, Some(account))?;
        if unlocked.is_empty() && !locked.is_empty() {
            return Err(Fault::Locked);
        }
        for item in unlocked {
            let prompt: OwnedObjectPath = proxy(&s.conn, item.as_str(), ITEM)?
                .call("Delete", &())
                .map_err(fault)?;
            if prompt.as_str() != "/" {
                return Err(Fault::Locked);
            }
        }
        Ok(())
    }

    /// The accounts of `service`'s unlocked items.
    pub fn list(service: &str) -> Result<Vec<String>, Fault> {
        let s = Session::open()?;
        let (unlocked, _) = s.find(service, None)?;
        let mut accounts = Vec::new();
        for item in unlocked {
            let attrs: OwnedValue = proxy(&s.conn, item.as_str(), ITEM)?
                .get_property("Attributes")
                .map_err(fault)?;
            let attrs = HashMap::<String, String>::try_from(attrs)
                .map_err(|_| Fault::Failed("attributes".into()))?;
            if attrs.get("service").is_some_and(|s| s == service)
                && let Some(account) = attrs.get("account")
            {
                accounts.push(account.clone());
            }
        }
        Ok(accounts)
    }
}

#[cfg(target_os = "macos")]
mod mac_keychain {
    use security_framework::item::{ItemClass, ItemSearchOptions, Limit};
    use security_framework::passwords::{
        PasswordOptions, delete_generic_password, generic_password, set_generic_password_options,
    };

    use crate::secrets::Fault;

    const ITEM_NOT_FOUND: i32 = -25300;
    const INTERACTION_NOT_ALLOWED: i32 = -25308;
    const NO_SUCH_KEYCHAIN: i32 = -25294;
    const NOT_AVAILABLE: i32 = -25291;

    fn fault(e: security_framework::base::Error) -> Fault {
        match e.code() {
            INTERACTION_NOT_ALLOWED => Fault::Locked,
            NO_SUCH_KEYCHAIN | NOT_AVAILABLE => Fault::Missing,
            code => Fault::Failed(format!("Security error {code}")),
        }
    }

    pub fn probe(service: &str) -> Result<(), Fault> {
        list(service).map(|_| ())
    }

    pub fn read(service: &str, account: &str) -> Result<Option<String>, Fault> {
        match generic_password(PasswordOptions::new_generic_password(service, account)) {
            Ok(bytes) => String::from_utf8(bytes)
                .map(Some)
                .map_err(|_| Fault::Failed("not UTF-8".into())),
            Err(e) if e.code() == ITEM_NOT_FOUND => Ok(None),
            Err(e) => Err(fault(e)),
        }
    }

    pub fn write(service: &str, account: &str, label: &str, secret: &str) -> Result<(), Fault> {
        let mut options = PasswordOptions::new_generic_password(service, account);
        options.set_label(label);
        set_generic_password_options(secret.as_bytes(), options).map_err(fault)
    }

    pub fn delete(service: &str, account: &str) -> Result<(), Fault> {
        match delete_generic_password(service, account) {
            Err(e) if e.code() != ITEM_NOT_FOUND => Err(fault(e)),
            _ => Ok(()),
        }
    }

    /// The accounts of `service`'s generic passwords (their attributes only, not their data).
    pub fn list(service: &str) -> Result<Vec<String>, Fault> {
        let found = ItemSearchOptions::new()
            .class(ItemClass::generic_password())
            .service(service)
            .load_attributes(true)
            .limit(Limit::All)
            .search();
        match found {
            Ok(items) => Ok(items
                .iter()
                .filter_map(|i| i.simplify_dict()?.get("acct").cloned())
                .collect()),
            Err(e) if e.code() == ITEM_NOT_FOUND => Ok(Vec::new()),
            Err(e) => Err(fault(e)),
        }
    }
}

// ---- waking the computer for a queue (#142) -----------------------------------------------

/// Linux: the clock chip's wake alarm, in seconds since 1970. Root's alone unless an
/// administrator lets users write it (docs/queues-and-scheduler.md shows a tmpfiles.d line).
/// Without it nothing else wakes a sleeping Linux for a program: a systemd user timer's
/// `WakeSystem=` needs the system manager, rtcwake needs root, alarm timers CAP_WAKE_ALARM.
#[cfg(target_os = "linux")]
const WAKEALARM: &str = "/sys/class/rtc/rtc0/wakealarm";

/// Whether MDM may wake this computer.
pub fn wake_support() -> crate::wake::Support {
    #[cfg(target_os = "linux")]
    {
        use crate::wake::Support;
        let path = Path::new(WAKEALARM);
        if !path.exists() {
            return Support::NoAlarm;
        }
        // Opening it for writing changes nothing: it only asks whether we may.
        if std::fs::OpenOptions::new().write(true).open(path).is_ok() {
            Support::Ready
        } else {
            Support::NeedsAdmin
        }
    }
    // macOS: `pmset schedule wake` and IOPMSchedulePowerEvent need an administrator, and MDM
    // never asks for one by itself.
    #[cfg(target_os = "macos")]
    {
        crate::wake::Support::MacAdmin
    }
    // Android: an exact alarm starts the app, once the Android app is there to set it.
    #[cfg(target_os = "android")]
    {
        crate::android::wake_support()
    }
}

/// Seconds to add to a system time to have the clock chip's: the chip may keep local time
/// (/etc/adjtime: LOCAL), or have drifted from the system's clock (a virtual machine's was a
/// minute and a half behind). The alarm is set in the chip's time, as rtcwake does.
#[cfg(target_os = "linux")]
fn rtc_offset() -> i64 {
    let chip = std::fs::read_to_string("/sys/class/rtc/rtc0/since_epoch")
        .ok()
        .and_then(|s| s.trim().parse::<i64>().ok());
    match chip {
        Some(chip) => chip - chrono::Utc::now().timestamp(),
        None => 0,
    }
}

/// Wake the computer at `at` (seconds since 1970, UTC), or cancel MDM's wake (None).
#[cfg(target_os = "linux")]
pub fn wake_at(at: Option<i64>) -> Result<(), String> {
    // The alarm MDM set (in the chip's time), to tell it from another program's: kept in the
    // data folder, so an alarm left by an MDM that was killed (or signed out of) is still ours.
    let file = mdm_ipc::data_dir().map(|d| d.join("wake-alarm"));
    let mut ours = file
        .as_ref()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|s| s.trim().parse::<i64>().ok());
    let keep = |v: Option<i64>| {
        if let Some(f) = &file {
            let _ = match v {
                Some(v) => std::fs::write(f, v.to_string()),
                None => std::fs::remove_file(f),
            };
        }
    };
    let set_now = std::fs::read_to_string(WAKEALARM)
        .ok()
        .and_then(|s| s.trim().parse::<i64>().ok());
    let want = at.map(|t| t + rtc_offset());
    // The same alarm within a couple of seconds (the two clocks are read a moment apart).
    let close = |a: i64, b: i64| (a - b).abs() <= 2;
    match (set_now, want) {
        (Some(now), Some(w)) if close(now, w) => {
            if ours != Some(now) {
                keep(Some(now));
            }
            return Ok(());
        }
        (None, None) => {
            if ours.is_some() {
                keep(None);
            }
            return Ok(());
        }
        _ => {}
    }
    // There is one alarm: one that another program (rtcwake, a script) set stays theirs.
    if let Some(theirs) = set_now
        && ours.is_none_or(|o| !close(o, theirs))
    {
        if want.is_none() {
            return Ok(());
        }
        return Err(crate::i18n::t(
            // i18n: the Scheduler, under "Wake the computer to run this queue" (Linux): the computer's one wake alarm is already set by something else
            "Another program has set the computer's wake alarm",
        )
        .to_owned());
    }
    let write = |v: &str| std::fs::write(WAKEALARM, v).map_err(|e| e.to_string());
    // An alarm is replaced by clearing it first (writing over it is refused).
    if set_now.is_some() {
        write("0")?;
    }
    ours = None;
    if let Some(v) = want {
        write(&v.to_string())?;
        ours = Some(v);
    }
    keep(ours);
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn wake_at(at: Option<i64>) -> Result<(), String> {
    match at {
        None => Ok(()),
        Some(_) => Err("macOS lets only an administrator schedule a wake".to_owned()),
    }
}

/// Keep the computer from sleeping while `reason` is given; None lets it sleep again as the
/// system's settings say. Linux: logind's sleep inhibitor, held by its file descriptor
/// (`systemd-inhibit --list` shows it with its reason); a user in the active session may take it
/// without a password. It stops the desktop's automatic suspend (GNOME, KDE) and logind's own
/// idle action, which go through logind's suspend; not the screen's dimming, turning off and
/// locking, as Windows' power request and `caffeinate -i` don't either. (An `idle` inhibitor
/// too would keep KDE's screen on for as long as downloads run, #939.) False when logind refused,
/// or didn't answer within 25 s. Called on wake::Holder's thread, never the window's: logind can
/// be slow right after a resume.
#[cfg(target_os = "linux")]
pub fn keep_awake(reason: Option<&str>) -> bool {
    use std::sync::Mutex;
    static LOCK: Mutex<Option<zbus::zvariant::OwnedFd>> = Mutex::new(None);
    let mut held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // Closing the descriptor ends the inhibitor.
    *held = None;
    let Some(reason) = reason else {
        return true;
    };
    let take = || -> zbus::Result<zbus::zvariant::OwnedFd> {
        let conn = zbus::blocking::connection::Builder::system()?
            .method_timeout(std::time::Duration::from_secs(25))
            .build()?;
        let logind = zbus::blocking::Proxy::new(
            &conn,
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
        )?;
        logind.call(
            "Inhibit",
            &("sleep", "Mister Download Manager", reason, "block"),
        )
    };
    match take() {
        Ok(fd) => {
            *held = Some(fd);
            true
        }
        Err(e) => {
            // Once per refusal of its own: a system without logind (a container, #157) refuses
            // every time downloads run, asked again once a minute.
            static LAST: Mutex<String> = Mutex::new(String::new());
            let why = e.to_string();
            let mut last = LAST.lock().unwrap_or_else(|p| p.into_inner());
            if *last != why {
                tracing::warn!("wake: logind's inhibitor refused ({why})");
                *last = why;
            }
            false
        }
    }
}

/// macOS: `caffeinate -i` (no idle sleep) for as long as MDM runs, ended when not needed.
#[cfg(target_os = "macos")]
pub fn keep_awake(reason: Option<&str>) -> bool {
    use std::sync::Mutex;
    static CHILD: Mutex<Option<std::process::Child>> = Mutex::new(None);
    let mut held = CHILD.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(mut c) = held.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
    if reason.is_some() {
        *held = Command::new("caffeinate")
            .args(["-i", "-w", &std::process::id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok();
        return held.is_some();
    }
    true
}

// ---- a downloaded file handed to other programs (#1496, fileclip.rs) ---------------------------

/// The clipboard's contents for files, as Linux file managers copy them: `x-special/gnome-copied-files`
/// ("copy", then each file's URI: GNOME's Files, Nemo, Caja, Thunar and PCManFM paste it),
/// `text/uri-list` (KDE's Dolphin, a browser's upload box, chats; lines ending in CRLF, as RFC
/// 2483 has them) and the paths as text. None when a path isn't a full one.
#[cfg(target_os = "linux")]
pub fn copied_files(paths: &[&Path]) -> Option<(String, String, String)> {
    let uris = paths
        .iter()
        .map(|p| url::Url::from_file_path(p).ok().map(String::from))
        .collect::<Option<Vec<String>>>()?;
    if uris.is_empty() {
        return None;
    }
    let gnome = format!("copy\n{}", uris.join("\n"));
    let uri_list = uris.iter().map(|u| format!("{u}\r\n")).collect();
    let text = paths
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    Some((gnome, uri_list, text))
}

/// Put `paths` on the clipboard as a file manager's Copy does (#1496), [`copied_files`]. X11
/// keeps no copy: the program that copied answers each paste, so a thread of MDM's owns the
/// clipboard and answers until another program takes it (the thread then ends). Over XWayland
/// in a Wayland session too: the compositor hands it to Wayland programs. Without an X11
/// display (a Wayland session with no XWayland) it can't be done this way.
#[cfg(target_os = "linux")]
pub fn copy_files(paths: &[&Path]) -> Result<(), crate::fileclip::Refused> {
    use crate::fileclip::Refused;
    if std::env::var_os("DISPLAY").is_none() {
        return Err(Refused::Unsupported);
    }
    let Some(contents) = copied_files(paths) else {
        return Err(Refused::Failed("not a full path".into()));
    };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("clipboard (files)".into())
        .spawn(move || {
            if let Err(e) = serve_copied_files(&contents, &tx) {
                // Before it owned the clipboard: said to the caller; after: logged.
                let _ = tx.send(Err(e.to_string()));
                tracing::debug!("clipboard (files): {e}");
            }
        })
        .map_err(|e| Refused::Failed(e.to_string()))?;
    match rx.recv_timeout(std::time::Duration::from_secs(3)) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => Err(Refused::Failed(e)),
        Err(_) => Err(Refused::Failed("the X server didn't answer".into())),
    }
}

/// Own X11's CLIPBOARD with `contents` ([`copied_files`]) and answer every paste until another
/// program owns it. `said` hears once whether it became the owner.
#[cfg(target_os = "linux")]
fn serve_copied_files(
    (gnome, uri_list, text): &(String, String, String),
    said: &std::sync::mpsc::Sender<Result<(), String>>,
) -> Result<(), Box<dyn std::error::Error>> {
    use x11rb::connection::Connection;
    use x11rb::protocol::Event;
    use x11rb::protocol::xproto::{
        AtomEnum, ConnectionExt, CreateWindowAux, EventMask, PropMode, SELECTION_NOTIFY_EVENT,
        SelectionNotifyEvent, WindowClass,
    };
    use x11rb::wrapper::ConnectionExt as _;
    let (conn, screen) = x11rb::rust_connection::RustConnection::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let atom = |name: &str| -> Result<u32, Box<dyn std::error::Error>> {
        Ok(conn.intern_atom(false, name.as_bytes())?.reply()?.atom)
    };
    let clipboard = atom("CLIPBOARD")?;
    let targets = atom("TARGETS")?;
    let timestamp = atom("TIMESTAMP")?;
    let utf8 = atom("UTF8_STRING")?;
    let gnome_files = atom("x-special/gnome-copied-files")?;
    let uris = atom("text/uri-list")?;
    let stamp = atom("MDM_CLIPBOARD_TIME")?;
    let window = conn.generate_id()?;
    conn.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        window,
        root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_ONLY,
        x11rb::COPY_FROM_PARENT,
        &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
    )?;
    // The server's time, which owning a selection is asked with (ICCCM: never CurrentTime): a
    // property changed on our window says it.
    conn.change_property8(PropMode::APPEND, window, stamp, AtomEnum::STRING, b"")?;
    conn.flush()?;
    let time = loop {
        if let Event::PropertyNotify(e) = conn.wait_for_event()?
            && e.window == window
        {
            break e.time;
        }
    };
    conn.set_selection_owner(window, clipboard, time)?;
    if conn.get_selection_owner(clipboard)?.reply()?.owner != window {
        return Err("another program kept the clipboard".into());
    }
    let _ = said.send(Ok(()));
    let offered = [
        targets,
        timestamp,
        gnome_files,
        uris,
        utf8,
        AtomEnum::STRING.into(),
    ];
    loop {
        match conn.wait_for_event()? {
            Event::SelectionRequest(req) if req.selection == clipboard => {
                // An old client names no property: the target's name is used (ICCCM).
                let property = if req.property == x11rb::NONE {
                    req.target
                } else {
                    req.property
                };
                let mut answered = true;
                if req.target == targets {
                    conn.change_property32(
                        PropMode::REPLACE,
                        req.requestor,
                        property,
                        AtomEnum::ATOM,
                        &offered,
                    )?;
                } else if req.target == timestamp {
                    conn.change_property32(
                        PropMode::REPLACE,
                        req.requestor,
                        property,
                        AtomEnum::INTEGER,
                        &[time],
                    )?;
                } else if req.target == gnome_files {
                    conn.change_property8(
                        PropMode::REPLACE,
                        req.requestor,
                        property,
                        gnome_files,
                        gnome.as_bytes(),
                    )?;
                } else if req.target == uris {
                    conn.change_property8(
                        PropMode::REPLACE,
                        req.requestor,
                        property,
                        uris,
                        uri_list.as_bytes(),
                    )?;
                } else if req.target == utf8 || req.target == u32::from(AtomEnum::STRING) {
                    conn.change_property8(
                        PropMode::REPLACE,
                        req.requestor,
                        property,
                        req.target,
                        text.as_bytes(),
                    )?;
                } else {
                    answered = false;
                }
                let notify = SelectionNotifyEvent {
                    response_type: SELECTION_NOTIFY_EVENT,
                    sequence: 0,
                    time: req.time,
                    requestor: req.requestor,
                    selection: req.selection,
                    target: req.target,
                    property: if answered { property } else { x11rb::NONE },
                };
                conn.send_event(false, req.requestor, EventMask::NO_EVENT, notify)?;
                conn.flush()?;
            }
            // Another program copied something: ours is done.
            Event::SelectionClear(e) if e.selection == clipboard => return Ok(()),
            _ => {}
        }
    }
}

/// macOS's share sheet for the file at `path` (#1496): AppKit's sharing service picker, shown
/// from a window of MDM's own at the pointer (1×1, transparent: the picker needs a view to
/// stand by). On the main thread (the app answers the browser there). The window stays, hidden
/// behind the picker, until the next share.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn share_file(path: &Path) -> Result<(), String> {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{AllocAnyThread as _, MainThreadMarker, MainThreadOnly as _};
    use objc2_app_kit::{
        NSApplication, NSBackingStoreType, NSColor, NSEvent, NSSharingServicePicker, NSWindow,
        NSWindowStyleMask,
    };
    use objc2_foundation::{NSArray, NSPoint, NSRect, NSRectEdge, NSSize, NSString, NSURL};
    thread_local! {
        static ANCHOR: std::cell::RefCell<Option<Retained<NSWindow>>> =
            const { std::cell::RefCell::new(None) };
    }
    let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let item: Retained<AnyObject> = Retained::into_super(Retained::into_super(url));
    let items = NSArray::from_retained_slice(&[item]);
    let at = NSEvent::mouseLocation();
    let rect = NSRect::new(NSPoint::new(at.x, at.y), NSSize::new(1.0, 1.0));
    // SAFETY: a borderless window of our own, kept in ANCHOR (not released when closed: the
    // Retained owns it); the picker gets an array of NSURLs, as it takes.
    unsafe {
        let window = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            rect,
            NSWindowStyleMask::Borderless,
            NSBackingStoreType::Buffered,
            false,
        );
        window.setReleasedWhenClosed(false);
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setIgnoresMouseEvents(true);
        window.orderFrontRegardless();
        #[allow(deprecated)] // activate() needs macOS 14; this one works on every version.
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        let view = window.contentView().ok_or("no view for the share sheet")?;
        let picker = NSSharingServicePicker::initWithItems(NSSharingServicePicker::alloc(), &items);
        picker.showRelativeToRect_ofView_preferredEdge(view.bounds(), &view, NSRectEdge::MinY);
        ANCHOR.with(|a| {
            if let Some(old) = a.borrow_mut().replace(window) {
                old.close();
            }
        });
    }
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod fileclip_tests {
    /// What a paste reads (#1496): GNOME's list with "copy", the URI list with CRLF, the paths.
    #[test]
    fn copied_files_are_offered_as_file_managers_read_them() {
        let a = std::path::Path::new("/home/user/Downloads/a report.pdf");
        let b = std::path::Path::new("/tmp/b.zip");
        let (gnome, uris, text) = super::copied_files(&[a, b]).unwrap();
        assert_eq!(
            gnome,
            "copy\nfile:///home/user/Downloads/a%20report.pdf\nfile:///tmp/b.zip"
        );
        assert_eq!(
            uris,
            "file:///home/user/Downloads/a%20report.pdf\r\nfile:///tmp/b.zip\r\n"
        );
        assert_eq!(text, "/home/user/Downloads/a report.pdf\n/tmp/b.zip");
        assert!(super::copied_files(&[std::path::Path::new("relative.zip")]).is_none());
    }
}

/// Why MDM can't connect (#2545, netcheck.rs): the outgoing firewalls this computer runs, each
/// one's name and whether it is known to stop programs' outgoing connections here, read without
/// root and without changing anything. Linux: OpenSnitch (asks about every program's outgoing
/// connections), ufw (on, and its default for outgoing connections in /etc/default/ufw),
/// firewalld (its zones filter incoming connections; outgoing only with rules of its own, which
/// need root to read) and nftables (its configuration, when readable, with an output chain that
/// drops). The ruleset in force (`nft list ruleset`, `iptables -S`) needs root: not read.
#[cfg(target_os = "linux")]
pub(crate) fn security_products() -> Vec<(String, bool)> {
    let read = |p: &str| std::fs::read_to_string(p).ok();
    let mut out = Vec::new();
    if process_running("opensnitchd") {
        out.push(("OpenSnitch".to_owned(), true));
    }
    if let (Some(conf), Some(defaults)) = (read("/etc/ufw/ufw.conf"), read("/etc/default/ufw"))
        && let Some(blocks) = crate::netcheck::ufw_blocks_out(&conf, &defaults)
    {
        out.push(("ufw".to_owned(), blocks));
    }
    if process_running("firewalld") {
        out.push(("firewalld".to_owned(), false));
    }
    if read("/etc/nftables.conf").is_some_and(|c| crate::netcheck::nft_drops_output(&c)) {
        out.push(("nftables".to_owned(), true));
    }
    out
}

/// Whether a process named `name` runs (its /proc/<pid>/comm, readable by every user).
#[cfg(target_os = "linux")]
fn process_running(name: &str) -> bool {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return false;
    };
    dir.flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .bytes()
                .all(|b| b.is_ascii_digit())
        })
        .any(|e| std::fs::read_to_string(e.path().join("comm")).is_ok_and(|c| c.trim_end() == name))
}

/// macOS: the outgoing firewalls installed (Little Snitch, LuLu), from their apps in
/// /Applications. macOS's own firewall (System Settings → Network → Firewall) filters incoming
/// connections only: it never stops MDM's own.
#[cfg(target_os = "macos")]
pub(crate) fn security_products() -> Vec<(String, bool)> {
    [
        ("/Applications/Little Snitch.app", "Little Snitch"),
        ("/Applications/LuLu.app", "LuLu"),
    ]
    .into_iter()
    .filter(|(app, _)| Path::new(app).exists())
    .map(|(_, name)| (name.to_owned(), true))
    .collect()
}

/// The connection as NetworkManager describes it (#2577, `crate::metered`): metered when its
/// `Metered` says yes or guesses yes (a phone's hotspot, a mobile modem, a connection marked so),
/// and the primary connection's name. None without NetworkManager (on the system bus within 5 s):
/// nothing counts as metered then.
#[cfg(target_os = "linux")]
pub fn network_state() -> Option<crate::metered::NetState> {
    use std::sync::Mutex;
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{OwnedObjectPath, OwnedValue};
    const NM: &str = "org.freedesktop.NetworkManager";
    // One connection to the system bus, made again only after it failed.
    static CONN: Mutex<Option<Connection>> = Mutex::new(None);
    let mut held = CONN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let conn = match held.as_ref() {
        Some(c) => c.clone(),
        None => {
            let c = zbus::blocking::connection::Builder::system()
                .and_then(|b| b.method_timeout(std::time::Duration::from_secs(5)).build())
                .ok()?;
            *held = Some(c.clone());
            c
        }
    };
    drop(held);
    let get = |path: &str, iface: &str, name: &str| -> zbus::Result<OwnedValue> {
        let props: Proxy<'_> = zbus::blocking::proxy::Builder::new(&conn)
            .destination(NM)?
            .path(path)?
            .interface("org.freedesktop.DBus.Properties")?
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()?;
        props.call("Get", &(iface, name))
    };
    let metered = match get("/org/freedesktop/NetworkManager", NM, "Metered") {
        Ok(v) => u32::try_from(v).unwrap_or(0),
        Err(e) => {
            tracing::debug!("metered: no answer from NetworkManager ({e})");
            if !matches!(e, zbus::Error::MethodError(..)) {
                *CONN
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            }
            return None;
        }
    };
    let network = get("/org/freedesktop/NetworkManager", NM, "PrimaryConnection")
        .ok()
        .and_then(|v| OwnedObjectPath::try_from(v).ok())
        .filter(|p| p.as_str() != "/")
        .and_then(|p| {
            get(
                p.as_str(),
                "org.freedesktop.NetworkManager.Connection.Active",
                "Id",
            )
            .ok()
        })
        .and_then(|v| String::try_from(v).ok())
        .unwrap_or_default();
    // NMMetered: 1 yes, 3 guessed yes (0 unknown, 2 no, 4 guessed no).
    Some(crate::metered::NetState {
        metered: matches!(metered, 1 | 3),
        network,
    })
}

/// Windows 7's missing `AddDllDirectory` (win32.rs): not needed here, nothing is missing.
pub fn dll_directories_missing() -> bool {
    false
}

/// win32.rs' `open_held`: opened to read. Nothing here keeps others from changing the file
/// meanwhile, and nothing needs to: only Windows installs Microsoft's update from it.
pub fn open_held(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    std::fs::File::open(path)
}

#[cfg(all(test, target_os = "linux"))]
mod remaximize_tests {
    use super::*;
    use std::time::Duration;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    fn read(wm_state: Option<u32>, viewable: bool, maximized: bool) -> WindowReading {
        WindowReading {
            wm_state,
            viewable,
            maximized,
        }
    }

    /// #2418: nothing is asked before the window manager has the window, however long that
    /// takes (a busy computer's start took minutes); the limit counts from its first reading.
    #[test]
    fn waits_for_the_window_manager_then_asks_and_checks() {
        let unmanaged = read(None, false, false);
        let shown = read(Some(1), true, false);
        let maximized = read(Some(1), true, true);
        // Two minutes without the window manager: still waiting.
        assert_eq!(
            remaximize_step(unmanaged, Duration::from_secs(120), None, None),
            RemaximizeStep::Wait
        );
        assert_eq!(
            remaximize_step(read(Some(0), true, false), MS(500), None, None),
            RemaximizeStep::Wait
        );
        // The window manager has it, two minutes on: asked at once.
        assert_eq!(
            remaximize_step(shown, Duration::from_secs(120), Some(MS(0)), None),
            RemaximizeStep::Ask
        );
        // Asked; it reads maximized: done.
        assert_eq!(
            remaximize_step(maximized, MS(300), Some(MS(200)), Some(MS(100))),
            RemaximizeStep::Done
        );
        // Not yet: waits, asks again after a second, gives up five seconds after the first
        // reading of the window manager's.
        assert_eq!(
            remaximize_step(shown, MS(400), Some(MS(300)), Some(MS(300))),
            RemaximizeStep::Wait
        );
        assert_eq!(
            remaximize_step(shown, MS(1200), Some(MS(1100)), Some(MS(1000))),
            RemaximizeStep::Ask
        );
        assert_eq!(
            remaximize_step(shown, MS(5200), Some(MS(5000)), Some(MS(500))),
            RemaximizeStep::GiveUp
        );
        // Never the window manager's: given up after the longest wait.
        assert_eq!(
            remaximize_step(unmanaged, REMAXIMIZE_WAIT_AT_MOST, None, None),
            RemaximizeStep::GiveUp
        );
    }

    /// #2418: a start with the session and no notification area shows the window minimized:
    /// iconic, the window manager has it (asked then, kept for when it is restored); withdrawn
    /// or unset, it doesn't.
    #[test]
    fn a_minimized_window_is_the_window_managers() {
        assert!(read(Some(3), false, false).managed());
        assert!(read(Some(1), true, false).managed());
        assert!(!read(Some(1), false, false).managed());
        assert!(!read(Some(0), false, false).managed());
        assert!(!read(None, true, false).managed());
    }
}

/// win32.rs' `processor_times`: the processors' idle time and all their time since the system
/// started (summed over every processor), for how busy they are: the first frame's watch
/// (renderer.rs). Linux: `/proc/stat`, in clock ticks.
#[cfg(target_os = "linux")]
#[cfg_attr(not(gpu), allow(dead_code))]
pub fn processor_times() -> Option<(u64, u64)> {
    proc_stat_times(&std::fs::read_to_string("/proc/stat").ok()?)
}

/// `/proc/stat`'s first line, `cpu  user nice system idle iowait irq softirq steal guest
/// guest_nice`: idle (with the time waiting for a disk, when nothing else ran either) and all
/// (the guests' time is in the user time already).
#[cfg(any(target_os = "linux", test))]
fn proc_stat_times(stat: &str) -> Option<(u64, u64)> {
    let mut fields = stat.lines().next()?.split_whitespace();
    if fields.next()? != "cpu" {
        return None;
    }
    let ticks = fields
        .take(8)
        .map(|f| f.parse::<u64>().ok())
        .collect::<Option<Vec<_>>>()?;
    let idle = ticks.get(3)? + ticks.get(4).copied().unwrap_or(0);
    Some((idle, ticks.iter().sum()))
}

/// macOS: the host's processor load (Mach's `host_statistics`), in clock ticks.
#[cfg(target_os = "macos")]
// libc marks its Mach calls deprecated in favour of the mach2 crate; they are the system's own.
#[allow(unsafe_code, deprecated)]
#[cfg_attr(not(gpu), allow(dead_code))]
pub fn processor_times() -> Option<(u64, u64)> {
    use std::sync::OnceLock;
    // The host's port, asked once: each `mach_host_self` adds a reference to it.
    static HOST: OnceLock<libc::mach_port_t> = OnceLock::new();
    // SAFETY: no arguments; it returns a port name (0 when it fails, which the call below
    // refuses).
    let host = *HOST.get_or_init(|| unsafe { libc::mach_host_self() });
    let mut info = libc::host_cpu_load_info {
        cpu_ticks: [0; libc::CPU_STATE_MAX as usize],
    };
    let mut count = libc::HOST_CPU_LOAD_INFO_COUNT;
    // SAFETY: `info` holds HOST_CPU_LOAD_INFO_COUNT integers, as `count` tells the call.
    let r = unsafe {
        libc::host_statistics(
            host,
            libc::HOST_CPU_LOAD_INFO,
            (&raw mut info).cast(),
            &mut count,
        )
    };
    if r != libc::KERN_SUCCESS {
        return None;
    }
    let ticks = info.cpu_ticks.map(u64::from);
    Some((ticks[libc::CPU_STATE_IDLE as usize], ticks.iter().sum()))
}

/// Elsewhere (the BSDs) nothing draws through wgpu, so no start is watched.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
#[allow(dead_code)]
pub fn processor_times() -> Option<(u64, u64)> {
    None
}

#[cfg(test)]
mod processor_tests {
    use super::proc_stat_times;

    #[test]
    fn proc_stat_reads_idle_and_all() {
        // A 4.x kernel's line: user nice system idle iowait irq softirq steal guest guest_nice.
        let stat = "cpu  100 5 50 800 20 3 2 0 40 0\ncpu0 50 2 25 400 10 1 1 0 20 0\nintr 1 2";
        // Idle with the disk's wait; the guests' 40 aren't counted twice.
        assert_eq!(proc_stat_times(stat), Some((820, 980)));
        // An old kernel's four fields.
        assert_eq!(proc_stat_times("cpu 1 2 3 4"), Some((4, 10)));
        assert_eq!(proc_stat_times("cpu0 1 2 3 4"), None);
        assert_eq!(proc_stat_times("cpu 1 2 x 4"), None);
        assert_eq!(proc_stat_times("cpu 1 2"), None);
        assert_eq!(proc_stat_times(""), None);
    }
}

// ---- The window's frame on Linux (theme API step 8 builds it here) -----------------------------

/// What a Linux window's session can do with a drawn look's frame (`crate::chromeapply`):
/// client-side decorations, probed from the session ([`csd::capabilities`]).
#[cfg(target_os = "linux")]
pub fn frame_capabilities(window: crate::chromeapply::Window) -> crate::chromeapply::Capabilities {
    csd::capabilities(window.handle)
}

/// Give a Linux window the frame MDM asks for: the window manager's decorations off or on, the
/// painted shadow's margin out of its input ([`csd::apply`]).
#[cfg(target_os = "linux")]
pub fn frame_apply(window: crate::chromeapply::Window, f: &crate::chromeapply::FrameApply) {
    csd::apply(window, f);
}

// ---- The window's frame on macOS (theme API step 9 builds it here) -----------------------------

/// What a macOS window can do with a drawn look's frame (`crate::chromeapply`, theme API step 9):
/// MDM draws the title bar (AppKit's is hidden: no frame of
/// its own to draw), AppKit keeps the window titled, so it still resizes it from its edges, rounds
/// and shadows it ([`frame_apply`]); the window isn't opaque, so the painter leaves its corners'
/// outside transparent, and AppKit's shadow follows the window's alpha. A double-click on the bar
/// does what the user set for title bars ([`macos_title_double_click`]).
#[cfg(target_os = "macos")]
pub fn frame_capabilities(_window: crate::chromeapply::Window) -> crate::chromeapply::Capabilities {
    use crate::chromeapply::{Capabilities, Shadow, Shape};
    Capabilities {
        csd: true,
        draws_frame: false,
        border_over_client: [false; 4],
        shape: Shape::Alpha,
        shadow: Shadow::System,
        system_resizes: true,
        double_click: macos_title_double_click(),
    }
}

/// macOS: the main window isn't opaque now (a drawn look's title bar, [`frame_apply`]).
#[cfg(target_os = "macos")]
static MAIN_TRANSPARENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// macOS: whether the main window is cleared to nothing before MDM paints it (lib.rs
/// `clear_color`): while a theme draws its title bar, so the outside of the corners MDM cuts
/// (`caption::frame_clip`) shows what is under the window.
#[cfg(target_os = "macos")]
pub fn macos_main_transparent() -> bool {
    MAIN_TRANSPARENT.load(std::sync::atomic::Ordering::Relaxed)
}

/// Give a macOS window the frame MDM asks for: a drawn look's chrome on it, or AppKit's own back
/// ([`macos_drawn_chrome`]), once each time `f.drawn` changes for that window. `window.handle`
/// is its NSWindow, or 0 for the main window (found by its title: the app hands the main window
/// over without a handle). Nothing while the window isn't there yet (the first frames): asked
/// again at the next.
#[cfg(target_os = "macos")]
pub fn frame_apply(window: crate::chromeapply::Window, f: &crate::chromeapply::FrameApply) {
    use std::collections::HashMap;
    use std::sync::Mutex;
    /// What each window was last given (by its NSWindow): drawn or not.
    static APPLIED: Mutex<Option<HashMap<isize, bool>>> = Mutex::new(None);
    let main = window.handle == 0;
    let id = match window.handle {
        0 => match macos_titled_window(crate::MAIN_TITLE) {
            Some(w) => w as isize,
            None => return,
        },
        h => h,
    };
    let mut applied = APPLIED.lock().unwrap_or_else(|e| e.into_inner());
    let applied = applied.get_or_insert_with(HashMap::new);
    if applied.get(&id) == Some(&f.drawn) {
        return;
    }
    if macos_drawn_chrome(id, f.drawn) {
        applied.insert(id, f.drawn);
        if main {
            MAIN_TRANSPARENT.store(f.drawn, std::sync::atomic::Ordering::Relaxed);
        }
        // The content view now starts at the window's top (or below AppKit's bar again): a
        // frame at the new size.
        window.ctx.request_repaint();
    }
}

/// macOS: the NSWindow `id` if it is still one of MDM's windows (a window
/// closed since is never touched), else None.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn macos_window_by_id(id: isize) -> Option<*mut objc2::runtime::AnyObject> {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    // SAFETY: on the main thread (`ns_app`); compares `[NSApp windows]`' pointers with `id`,
    // never using `id` itself unless it is one of them.
    unsafe {
        let app = ns_app()?;
        let windows: *mut AnyObject = msg_send![app, windows];
        if windows.is_null() {
            return None;
        }
        let count: usize = msg_send![windows, count];
        (0..count).find_map(|i| {
            let w: *mut AnyObject = msg_send![windows, objectAtIndex: i];
            (!w.is_null() && w as isize == id).then_some(w)
        })
    }
}

/// macOS: a drawn look's chrome on MDM's window `id` (its NSWindow), or AppKit's own back
/// (`drawn` false: the System look). Drawn, the window stays titled, so AppKit still resizes it
/// from its edges (winit can't start a resize on macOS: its `drag_resize_window` is unsupported
/// there), zooms it, rounds and shadows it. Its content view takes the whole window (a full-size
/// content view), the title bar is transparent with its title and its three buttons (close,
/// minimize, zoom) hidden, so MDM's bar is the only one seen; and the window isn't opaque, so
/// what MDM leaves unpainted (the outside of rounded corners: shape Alpha) shows what is behind
/// it. The shadow is AppKit's, made again from the window's alpha. False when there is no such
/// window (gone, or off the main thread).
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn macos_drawn_chrome(id: isize, drawn: bool) -> bool {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2_foundation::{NSPoint, NSRect};
    /// NSWindowStyleMaskFullSizeContentView.
    const FULL_SIZE_CONTENT_VIEW: usize = 1 << 15;
    let Some(win) = macos_window_by_id(id) else {
        return false;
    };
    // SAFETY: on the main thread (`macos_window_by_id` gives a window only there), one of NSApp's
    // windows; NSWindow's documented setters with their own types (the style mask an
    // NSUInteger, the title's visibility an NSInteger, a standard button's kind an NSUInteger,
    // BOOLs, the frame an NSRect, its corner an NSPoint, the content view an NSView the window
    // keeps), and NSColor's class colours.
    unsafe {
        let style: usize = msg_send![win, styleMask];
        let want = if drawn {
            style | FULL_SIZE_CONTENT_VIEW
        } else {
            style & !FULL_SIZE_CONTENT_VIEW
        };
        if want != style {
            // AppKit keeps the content's rect, so the frame's top moves by the title bar's
            // height: the window's top-left corner is put back where it was. Else a start in a
            // drawn look (made with AppKit's bar, then switched) saved its place that much lower,
            // and the window crept down the screen at every start.
            let before: NSRect = msg_send![win, frame];
            let _: () = msg_send![win, setStyleMask: want];
            let top_left = NSPoint::new(before.origin.x, before.origin.y + before.size.height);
            let _: () = msg_send![win, setFrameTopLeftPoint: top_left];
            // A new style mask can leave the window without a first responder, and the keys
            // then go nowhere until a click (winit's own setter does the same, for that reason).
            // The content view is the one egui draws in and takes the keys.
            let view: *mut AnyObject = msg_send![win, contentView];
            if !view.is_null() {
                let _: Bool = msg_send![win, makeFirstResponder: view];
            }
        }
        let _: () = msg_send![win, setTitlebarAppearsTransparent: Bool::new(drawn)];
        // NSWindowTitleHidden = 1, NSWindowTitleVisible = 0.
        let _: () = msg_send![win, setTitleVisibility: isize::from(drawn)];
        // NSWindowCloseButton, NSWindowMiniaturizeButton, NSWindowZoomButton: the traffic lights.
        for kind in 0usize..3 {
            let button: *mut AnyObject = msg_send![win, standardWindowButton: kind];
            if !button.is_null() {
                let _: () = msg_send![button, setHidden: Bool::new(drawn)];
            }
        }
        let _: () = msg_send![win, setOpaque: Bool::new(!drawn)];
        if let Some(cls) = AnyClass::get(c"NSColor") {
            let colour: *mut AnyObject = if drawn {
                msg_send![cls, clearColor]
            } else {
                msg_send![cls, windowBackgroundColor]
            };
            if !colour.is_null() {
                let _: () = msg_send![win, setBackgroundColor: colour];
            }
        }
        let _: () = msg_send![win, invalidateShadow];
    }
    tracing::info!(
        "macOS: the title bar is {}",
        if drawn { "MDM's" } else { "AppKit's" }
    );
    true
}

/// macOS: each visible window's AppKit state, logged when it first shows and again whenever it
/// changes: whether it has a title bar (titled), is opaque, its background colour's alpha, and
/// whether its title bar is transparent (a theme's drawn one, [`macos_drawn_chrome`]). A titled
/// window that isn't opaque, with AppKit's own bar, lets what is behind show through that bar
/// on macOS 26 and later, which draw it from the window's background, and clicks there fall
/// through (#3390). Each frame (lib.rs); tools/lab/macos/verify.sh reads it.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn macos_log_windows() {
    use objc2::msg_send;
    use objc2::runtime::{AnyObject, Bool};
    use objc2_foundation::NSString;
    use std::collections::HashMap;
    use std::sync::Mutex;
    /// NSWindowStyleMaskTitled.
    const TITLED: usize = 1;
    /// What was last logged for each window (by its NSWindow).
    static LOGGED: Mutex<Option<HashMap<isize, String>>> = Mutex::new(None);
    let Some(app) = ns_app() else {
        return;
    };
    let mut seen = Vec::new();
    // SAFETY: on the main thread (`ns_app`); NSApp's window list and NSWindow's documented
    // getters with their own types (the style mask an NSUInteger, BOOLs, the background an
    // NSColor or nil whose alpha is a CGFloat, any colour space, the title an NSString).
    unsafe {
        let windows: *mut AnyObject = msg_send![app, windows];
        if windows.is_null() {
            return;
        }
        let count: usize = msg_send![windows, count];
        for i in 0..count {
            let w: *mut AnyObject = msg_send![windows, objectAtIndex: i];
            if w.is_null() {
                continue;
            }
            let visible: Bool = msg_send![w, isVisible];
            if !visible.as_bool() {
                continue;
            }
            let style: usize = msg_send![w, styleMask];
            let opaque: Bool = msg_send![w, isOpaque];
            let bar_clear: Bool = msg_send![w, titlebarAppearsTransparent];
            let colour: *mut AnyObject = msg_send![w, backgroundColor];
            let alpha: f64 = if colour.is_null() {
                0.0
            } else {
                msg_send![colour, alphaComponent]
            };
            let title: *const NSString = msg_send![w, title];
            let title = title.as_ref().map(|t| t.to_string()).unwrap_or_default();
            let yes = |b: bool| if b { "yes" } else { "no" };
            seen.push((
                w as isize,
                format!(
                    "macOS window {title:?}: titled {}, opaque {}, background alpha {alpha:.2}, \
                     title bar transparent {}",
                    yes(style & TITLED != 0),
                    yes(opaque.as_bool()),
                    yes(bar_clear.as_bool()),
                ),
            ));
        }
    }
    let mut logged = LOGGED.lock().unwrap_or_else(|e| e.into_inner());
    let logged = logged.get_or_insert_with(HashMap::new);
    for (id, state) in seen {
        if logged.get(&id) != Some(&state) {
            tracing::info!("{state}");
            logged.insert(id, state);
        }
    }
}

/// What a double-click on a title bar does, as the user set it on macOS (System Settings →
/// Desktop & Dock → "Double-click a window's title bar to"): the global default
/// `AppleActionOnDoubleClick`, read each time (it can change while MDM runs; NSUserDefaults
/// keeps it in memory).
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn macos_title_double_click() -> crate::chromeapply::DoubleClick {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::NSString;
    let key = NSString::from_str("AppleActionOnDoubleClick");
    // SAFETY: NSUserDefaults' class method and `stringForKey:`, which gives an NSString or nil
    // (NSUserDefaults is safe to read from any thread).
    let action = unsafe {
        AnyClass::get(c"NSUserDefaults").and_then(|cls| {
            let defaults: *mut AnyObject = msg_send![cls, standardUserDefaults];
            if defaults.is_null() {
                return None;
            }
            let value: *const NSString = msg_send![defaults, stringForKey: &*key];
            value.as_ref().map(|s| s.to_string())
        })
    };
    mac_double_click(action.as_deref())
}

/// `AppleActionOnDoubleClick`'s value read: "Minimize" minimizes, "None" does nothing, and
/// "Maximize" (shown as Zoom), "Fill" (macOS 15) or no setting zoom (egui's Maximized: AppKit's
/// zoom).
#[cfg(any(target_os = "macos", test))]
fn mac_double_click(value: Option<&str>) -> crate::chromeapply::DoubleClick {
    use crate::chromeapply::DoubleClick;
    match value {
        Some("Minimize") => DoubleClick::Minimize,
        Some("None") => DoubleClick::Nothing,
        _ => DoubleClick::Maximize,
    }
}

#[cfg(test)]
mod mac_chrome_tests {
    use super::*;

    /// macOS's title-bar double-click setting, read as its System Settings choices: Zoom (and
    /// Fill, and nothing set) maximize, Minimize minimizes, Do Nothing does nothing.
    #[test]
    fn a_title_bar_double_click_follows_the_macos_setting() {
        use crate::chromeapply::DoubleClick;
        assert_eq!(mac_double_click(Some("Minimize")), DoubleClick::Minimize);
        assert_eq!(mac_double_click(Some("None")), DoubleClick::Nothing);
        assert_eq!(mac_double_click(Some("Maximize")), DoubleClick::Maximize);
        assert_eq!(mac_double_click(Some("Fill")), DoubleClick::Maximize);
        assert_eq!(mac_double_click(None), DoubleClick::Maximize);
    }
}

/// A drag of downloads' files out of MDM is under way ([`drag_files_out`]): one at a time, the
/// mouse holds only one.
#[cfg(any(target_os = "linux", target_os = "macos"))]
static DRAGGING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// When the last drag out ended.
#[cfg(any(target_os = "linux", target_os = "macos"))]
static DRAG_ENDED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// A drag out is under way, or ended a moment ago (`win32::dragging_out`'s counterpart): Enter
/// and Escape pressed for the drag aren't the list's or the window's.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn dragging_out() -> bool {
    use std::sync::atomic::Ordering;
    DRAGGING.load(Ordering::Acquire)
        || DRAG_ENDED
            .lock()
            .ok()
            .and_then(|t| *t)
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(500))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn drag_ended() {
    if let Ok(mut t) = DRAG_ENDED.lock() {
        *t = Some(std::time::Instant::now());
    }
    DRAGGING.store(false, std::sync::atomic::Ordering::Release);
}

/// Linux: Escape was pressed in the window during a drag out ([`xdnd`] has no keys of its own).
#[cfg(target_os = "linux")]
static DRAG_CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Linux: whether the window under the pointer takes the files: 0 none or not said, 1 refused,
/// 2 taken.
#[cfg(target_os = "linux")]
static DRAG_TAKEN: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Linux: end the drag out under way without dropping (Escape in the window).
#[cfg(target_os = "linux")]
pub fn cancel_drag_out() {
    DRAG_CANCEL.store(true, std::sync::atomic::Ordering::Release);
}

/// Linux: during a drag out, whether the window under the pointer takes the files, for the
/// pointer's shape (the window keeps the pointer during the drag, so its shape shows); `None`
/// with no drag.
#[cfg(target_os = "linux")]
pub fn drag_out_taken() -> Option<bool> {
    use std::sync::atomic::Ordering;
    DRAGGING
        .load(Ordering::Acquire)
        .then(|| DRAG_TAKEN.load(Ordering::Acquire) == 2)
}

/// Linux: drag `files` out of MDM's window, as a file manager drags files
/// (`win32::drag_files_out`'s counterpart, #1210): XDND, the drag protocol of X11, offering the
/// files' addresses (`text/uri-list`) as a copy, to a file manager's folder, the desktop, a mail
/// or a chat. The download keeps its file: nothing to follow. The drag runs on a thread of its
/// own, with a connection of its own (none is opened on the window's thread, #1292), and the
/// files are looked for there (#743): those that aren't there are left out, and with none there
/// is no drag.
///
/// The window keeps the pointer while the button is held (X11 gives it to the window it was
/// pressed in), so the drag follows the pointer by asking where it is, sees the button let go,
/// and drops there; the window shows whether the window under the pointer takes the files
/// ([`drag_out_taken`]) and gives Escape to [`cancel_drag_out`]. A window of MDM's own takes
/// nothing: a file dropped back isn't added as a download.
///
/// MDM's own Wayland windows (`MDM_WAYLAND=1`, View → Window system, or a scaled screen without
/// XSETTINGS, `choose_window_system`) have no drag out: a Wayland drag starts from the button
/// press's serial (`wl_data_device.start_drag`), which winit 0.30 keeps to itself and gives no
/// way to use. XWayland's windows, MDM's default in a Wayland session, have it.
#[cfg(target_os = "linux")]
pub fn drag_files_out(ctx: &egui::Context, files: Vec<PathBuf>) {
    use std::sync::atomic::Ordering;
    if on_wayland() {
        tracing::info!("drag out: none on Wayland's windows (winit gives no drag source there)");
        return;
    }
    if DRAGGING.swap(true, Ordering::AcqRel) {
        return;
    }
    DRAG_CANCEL.store(false, Ordering::Release);
    DRAG_TAKEN.store(0, Ordering::Release);
    let wake = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name("drag out".into())
        .spawn(move || {
            let there: Vec<PathBuf> = files.into_iter().filter(|f| f.exists()).collect();
            let urls = crate::dialogs::file_urls(&there);
            let changed = || wake.request_repaint();
            if !urls.is_empty() {
                match xdnd::drag(&crate::dialogs::uri_list(&urls), &changed) {
                    Ok(true) => tracing::info!("drag out: {} file(s) dropped", urls.len()),
                    Ok(false) => tracing::info!("drag out: not dropped"),
                    Err(e) => tracing::warn!("drag out: {e}"),
                }
            }
            drag_ended();
            wake.request_repaint();
        });
    if let Err(e) = spawned {
        tracing::warn!("drag out: {e}");
        DRAGGING.store(false, Ordering::Release);
    }
}

/// Linux: the source side of XDND (freedesktop.org's Drag-and-Drop Protocol for the X Window
/// System, version 5), for [`drag_files_out`].
#[cfg(target_os = "linux")]
mod xdnd {
    use std::error::Error;
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    use x11rb::connection::Connection;
    use x11rb::protocol::Event;
    use x11rb::protocol::xproto::{
        AtomEnum, ClientMessageEvent, ConnectionExt as _, CreateWindowAux, EventMask, KeyButMask,
        PropMode, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent, SelectionRequestEvent, WindowClass,
    };
    use x11rb::rust_connection::RustConnection;
    use x11rb::wrapper::ConnectionExt as _;

    x11rb::atom_manager! {
        Atoms: AtomsCookie {
            XdndAware,
            XdndProxy,
            XdndEnter,
            XdndPosition,
            XdndStatus,
            XdndLeave,
            XdndDrop,
            XdndFinished,
            XdndSelection,
            XdndActionCopy,
            TARGETS,
            _NET_WM_PID,
            MDM_DRAG_TIME,
            URI_LIST: b"text/uri-list",
        }
    }

    /// The protocol's version MDM speaks; targets of version 3 and later are spoken to in theirs.
    const VERSION: u32 = 5;
    /// How often the pointer is asked where it is.
    const POLL: Duration = Duration::from_millis(10);
    /// How long a target that was dropped on has to ask for the files and say it's done.
    const FINISH_WAIT: Duration = Duration::from_secs(10);
    /// How long the last position's answer is waited for once the button is let go.
    const STATUS_WAIT: Duration = Duration::from_millis(500);

    /// The window under the pointer that takes drops: `to` gets the messages (its proxy, or
    /// itself).
    #[derive(Clone, Copy, PartialEq, Eq)]
    struct Target {
        window: u32,
        to: u32,
        version: u32,
    }

    struct Drag<'a> {
        conn: RustConnection,
        atoms: Atoms,
        root: u32,
        /// Our window: the selection's owner and the messages' source.
        me: u32,
        uris: &'a str,
        over: Option<Target>,
        /// The target said it takes the files at the last position.
        taken: bool,
        /// A position went to the target and its answer hasn't come.
        waiting: bool,
        /// The target that was dropped on said it's done (and whether it took them).
        finished: Option<bool>,
        /// The server's time at the start, and when that was.
        time: (u32, Instant),
    }

    /// Drag the files of `uris` (`text/uri-list`) from where the pointer is until the button is
    /// let go (or Escape): whether a target took them. `changed`: the target under the pointer
    /// or its answer changed (the window shows it).
    pub fn drag(uris: &str, changed: &dyn Fn()) -> Result<bool, Box<dyn Error>> {
        let (conn, screen) = RustConnection::connect(None)?;
        let root = conn.setup().roots.get(screen).ok_or("no such screen")?.root;
        let atoms = Atoms::new(&conn)?.reply()?;
        let me = conn.generate_id()?;
        conn.create_window(
            0,
            me,
            root,
            -10,
            -10,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new()
                .override_redirect(1)
                .event_mask(EventMask::PROPERTY_CHANGE),
        )?;
        let started = server_time(&conn, me, atoms.MDM_DRAG_TIME)?;
        let mut d = Drag {
            conn,
            atoms,
            root,
            me,
            uris,
            over: None,
            taken: false,
            waiting: false,
            finished: None,
            time: (started, Instant::now()),
        };
        d.conn
            .set_selection_owner(me, d.atoms.XdndSelection, started)?;
        if d.conn
            .get_selection_owner(d.atoms.XdndSelection)?
            .reply()?
            .owner
            != me
        {
            return Err("the drag's selection couldn't be taken".into());
        }
        d.run(changed)
    }

    /// The server's time now: a property changed on our window says it (ICCCM's way to get one
    /// without an event from the user).
    fn server_time(conn: &RustConnection, me: u32, atom: u32) -> Result<u32, Box<dyn Error>> {
        conn.change_property8(PropMode::APPEND, me, atom, AtomEnum::STRING, &[])?;
        conn.flush()?;
        loop {
            if let Event::PropertyNotify(e) = conn.wait_for_event()?
                && e.window == me
            {
                return Ok(e.time);
            }
        }
    }

    impl Drag<'_> {
        fn now(&self) -> u32 {
            let (t, at) = self.time;
            t.wrapping_add(at.elapsed().as_millis() as u32)
        }

        fn run(&mut self, changed: &dyn Fn()) -> Result<bool, Box<dyn Error>> {
            let mut last = None;
            let mut moved = false;
            loop {
                let was = (self.over, self.taken);
                self.events()?;
                if super::DRAG_CANCEL.load(Ordering::Acquire) {
                    self.leave()?;
                    return Ok(false);
                }
                let p = self.conn.query_pointer(self.root)?.reply()?;
                if !p.mask.contains(KeyButMask::BUTTON1) {
                    return self.drop_here();
                }
                let at = (p.root_x, p.root_y);
                if last != Some(at) {
                    last = Some(at);
                    moved = true;
                    let found = if p.same_screen {
                        self.target_at()?
                    } else {
                        None
                    };
                    if found != self.over {
                        self.leave()?;
                        if let Some(t) = found {
                            let data = [self.me, t.version << 24, self.atoms.URI_LIST, 0, 0];
                            self.send(t, self.atoms.XdndEnter, data)?;
                            self.over = Some(t);
                        }
                    }
                }
                if moved
                    && !self.waiting
                    && let Some(t) = self.over
                {
                    let xy = ((at.0 as u16 as u32) << 16) | at.1 as u16 as u32;
                    let data = [self.me, 0, xy, self.now(), self.atoms.XdndActionCopy];
                    self.send(t, self.atoms.XdndPosition, data)?;
                    self.waiting = true;
                    moved = false;
                }
                if was != (self.over, self.taken) {
                    let taken = if self.over.is_some() && self.taken {
                        2
                    } else {
                        1
                    };
                    super::DRAG_TAKEN.store(taken, Ordering::Release);
                    changed();
                }
                // sleep-ok: a poll's pause (X11 tells the drag nothing of the pointer)
                std::thread::sleep(POLL);
            }
        }

        /// The button was let go: drop on the target if it takes the files, and serve them
        /// until it says it's done.
        fn drop_here(&mut self) -> Result<bool, Box<dyn Error>> {
            let Some(t) = self.over else {
                return Ok(false);
            };
            let asked = Instant::now();
            while self.waiting && asked.elapsed() < STATUS_WAIT {
                // sleep-ok: a poll's pause (X11 tells the drag nothing of the pointer)
                std::thread::sleep(POLL);
                self.events()?;
            }
            if !self.taken {
                self.leave()?;
                return Ok(false);
            }
            self.send(t, self.atoms.XdndDrop, [self.me, 0, self.now(), 0, 0])?;
            let dropped = Instant::now();
            while self.finished.is_none() && dropped.elapsed() < FINISH_WAIT {
                // sleep-ok: a poll's pause (X11 tells the drag nothing of the pointer)
                std::thread::sleep(POLL);
                self.events()?;
            }
            Ok(self.finished.unwrap_or(false))
        }

        fn leave(&mut self) -> Result<(), Box<dyn Error>> {
            if let Some(t) = self.over.take() {
                self.send(t, self.atoms.XdndLeave, [self.me, 0, 0, 0, 0])?;
            }
            self.taken = false;
            self.waiting = false;
            Ok(())
        }

        fn send(&self, t: Target, kind: u32, data: [u32; 5]) -> Result<(), Box<dyn Error>> {
            let message = ClientMessageEvent::new(32, t.window, kind, data);
            self.conn
                .send_event(false, t.to, EventMask::NO_EVENT, message)?;
            self.conn.flush()?;
            Ok(())
        }

        /// What came: the target's answers, and its requests for the files.
        fn events(&mut self) -> Result<(), Box<dyn Error>> {
            while let Some(event) = self.conn.poll_for_event()? {
                match event {
                    Event::ClientMessage(m) if m.format == 32 => {
                        let d = m.data.as_data32();
                        let from_target = self.over.is_some_and(|t| t.window == d[0]);
                        if m.type_ == self.atoms.XdndStatus && from_target {
                            self.waiting = false;
                            self.taken = d[1] & 1 != 0;
                        } else if m.type_ == self.atoms.XdndFinished && from_target {
                            // Before version 5 a target says nothing of the outcome.
                            let version = self.over.map_or(VERSION, |t| t.version);
                            self.finished = Some(version < 5 || d[1] & 1 != 0);
                        }
                    }
                    Event::SelectionRequest(r) => self.give(&r)?,
                    _ => {}
                }
            }
            Ok(())
        }

        /// A request for the drag's data: the files' addresses, or the forms they come in.
        fn give(&self, r: &SelectionRequestEvent) -> Result<(), Box<dyn Error>> {
            let (atoms, conn) = (&self.atoms, &self.conn);
            // ICCCM: a requestor of the old kind names no property; the target's name is used.
            let property = if r.property == x11rb::NONE {
                r.target
            } else {
                r.property
            };
            let given = if r.selection != atoms.XdndSelection {
                false
            } else if r.target == atoms.TARGETS {
                let forms = [atoms.TARGETS, atoms.URI_LIST];
                conn.change_property32(
                    PropMode::REPLACE,
                    r.requestor,
                    property,
                    AtomEnum::ATOM,
                    &forms,
                )?;
                true
            } else if r.target == atoms.URI_LIST {
                conn.change_property8(
                    PropMode::REPLACE,
                    r.requestor,
                    property,
                    atoms.URI_LIST,
                    self.uris.as_bytes(),
                )?;
                true
            } else {
                false
            };
            let said = SelectionNotifyEvent {
                response_type: SELECTION_NOTIFY_EVENT,
                sequence: 0,
                time: r.time,
                requestor: r.requestor,
                selection: r.selection,
                target: r.target,
                property: if given { property } else { x11rb::NONE },
            };
            conn.send_event(false, r.requestor, EventMask::NO_EVENT, said)?;
            conn.flush()?;
            Ok(())
        }

        /// The window under the pointer that takes drops: from the root down, the first that
        /// says so (XdndAware, itself or through its proxy), not one of MDM's own.
        fn target_at(&self) -> Result<Option<Target>, Box<dyn Error>> {
            let mut w = self.root;
            loop {
                let child = self.conn.query_pointer(w)?.reply()?.child;
                if child == x11rb::NONE {
                    return Ok(None);
                }
                let to = self.proxy(child)?.unwrap_or(child);
                if let Some(version) = self.aware(to)? {
                    if self.ours(child)? {
                        return Ok(None);
                    }
                    return Ok(Some(Target {
                        window: child,
                        to,
                        version: version.min(VERSION),
                    }));
                }
                w = child;
            }
        }

        /// The XDND version `w` speaks, if it takes drops in one MDM can speak (3 and later).
        fn aware(&self, w: u32) -> Result<Option<u32>, Box<dyn Error>> {
            let r = self
                .conn
                .get_property(false, w, self.atoms.XdndAware, AtomEnum::ATOM, 0, 1)?
                .reply()?;
            Ok(r.value32().and_then(|mut v| v.next()).filter(|v| *v >= 3))
        }

        /// The window `w` has its drops go to, if one: a proxy names itself as its own proxy.
        fn proxy(&self, w: u32) -> Result<Option<u32>, Box<dyn Error>> {
            let read = |w: u32| -> Result<Option<u32>, Box<dyn Error>> {
                let r = self
                    .conn
                    .get_property(false, w, self.atoms.XdndProxy, AtomEnum::WINDOW, 0, 1)?
                    .reply()?;
                Ok(r.value32().and_then(|mut v| v.next()))
            };
            Ok(match read(w)? {
                Some(p) if read(p).ok().flatten() == Some(p) => Some(p),
                _ => None,
            })
        }

        /// `w` is one of MDM's windows.
        fn ours(&self, w: u32) -> Result<bool, Box<dyn Error>> {
            if w == super::MAIN_X11_WINDOW.load(Ordering::Relaxed) {
                return Ok(true);
            }
            let r = self
                .conn
                .get_property(false, w, self.atoms._NET_WM_PID, AtomEnum::CARDINAL, 0, 1)?
                .reply()?;
            Ok(r.value32().and_then(|mut v| v.next()) == Some(std::process::id()))
        }
    }
}

/// macOS: drag `files` out of MDM's window, as Finder drags files (`win32::drag_files_out`'s
/// counterpart, #1210): an AppKit dragging session whose items are the files' URLs (the
/// pasteboard's file URLs, [`crate::dialogs::file_urls`]), offered as a copy, to a Finder window,
/// the desktop, Mail or a chat. The download keeps its file: nothing to follow. AppKit starts it
/// on the window's thread from the mouse event that moved the pointer, runs it in its own event
/// tracking, and doesn't wait for it. The files aren't looked for first (no file call on the
/// window's thread, #1292): a file that's gone is refused where it's dropped.
#[cfg(target_os = "macos")]
pub fn drag_files_out(_ctx: &egui::Context, files: Vec<PathBuf>) {
    use std::sync::atomic::Ordering;
    let urls = crate::dialogs::file_urls(&files);
    if urls.is_empty() || DRAGGING.swap(true, Ordering::AcqRel) {
        return;
    }
    if let Err(e) = mac_drag::drag(&urls) {
        tracing::warn!("drag out: {e}");
        DRAGGING.store(false, Ordering::Release);
    }
}

/// macOS: AppKit's side of [`drag_files_out`].
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod mac_drag {
    use std::cell::OnceCell;
    use std::sync::atomic::{AtomicIsize, Ordering};

    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
    use objc2::{AllocAnyThread as _, MainThreadMarker, MainThreadOnly, define_class, msg_send};
    use objc2_app_kit::{
        NSApplication, NSDragOperation, NSDraggingContext, NSDraggingItem, NSDraggingSession,
        NSDraggingSource, NSEvent, NSEventModifierFlags, NSEventType, NSImage,
    };
    use objc2_foundation::{NSArray, NSObject, NSPoint, NSRect, NSSize, NSString, NSURL};

    /// The window the drag started from, by its number: it gets the button's release.
    static FROM: AtomicIsize = AtomicIsize::new(0);

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and DragOut doesn't implement Drop.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "MDMDragOut"]
        struct DragOut;

        unsafe impl NSObjectProtocol for DragOut {}

        unsafe impl NSDraggingSource for DragOut {
            /// A copy, wherever it goes: the download keeps its file.
            #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
            fn operations(
                &self,
                _session: &NSDraggingSession,
                _context: NSDraggingContext,
            ) -> NSDragOperation {
                NSDragOperation::Copy
            }

            #[unsafe(method(draggingSession:endedAtPoint:operation:))]
            fn ended(
                &self,
                _session: &NSDraggingSession,
                _at: NSPoint,
                operation: NSDragOperation,
            ) {
                if operation == NSDragOperation::None {
                    tracing::info!("drag out: not dropped");
                } else {
                    tracing::info!("drag out: dropped");
                }
                super::drag_ended();
                release_button(self.mtm());
            }
        }
    );

    thread_local! {
        /// The drags' source, made once: a session doesn't keep its source.
        static SOURCE: OnceCell<Retained<DragOut>> = const { OnceCell::new() };
    }

    /// Start the session for `urls` (file URLs) from the event that moved the pointer.
    pub fn drag(urls: &[String]) -> Result<(), String> {
        let mtm = MainThreadMarker::new().ok_or("not on the window's thread")?;
        let app = NSApplication::sharedApplication(mtm);
        let current = app.currentEvent().ok_or("no event")?;
        let window = current
            .window(mtm)
            .or_else(|| app.keyWindow())
            .ok_or("no window")?;
        let view = window.contentView().ok_or("no view")?;
        // AppKit starts a drag from the press or a move with the button held; the window's frame
        // may run on another event (a timer's): a move is made for it, at the pointer.
        let event = match current.r#type() {
            NSEventType::LeftMouseDragged | NSEventType::LeftMouseDown => current,
            _ => mouse_event(
                &window,
                NSEventType::LeftMouseDragged,
                current.timestamp(),
                1.0,
            )
            .ok_or("no event to start from")?,
        };
        FROM.store(window.windowNumber(), Ordering::Relaxed);
        let at = view.convertPoint_fromView(event.locationInWindow(), None);
        let picture = NSImage::imageNamed(&NSString::from_str(if urls.len() > 1 {
            "NSMultipleDocuments"
        } else {
            "NSGenericDocument"
        }));
        let items: Vec<Retained<NSDraggingItem>> = urls
            .iter()
            .filter_map(|u| NSURL::URLWithString(&NSString::from_str(u)))
            .enumerate()
            .map(|(i, url)| {
                let item = NSDraggingItem::initWithPasteboardWriter(
                    NSDraggingItem::alloc(),
                    ProtocolObject::from_ref(&*url),
                );
                // Fanned out a little under the pointer, as Finder shows several.
                let step = (i.min(4) as f64) * 6.0;
                let frame = NSRect::new(
                    NSPoint::new(at.x - 16.0 + step, at.y - 16.0 - step),
                    NSSize::new(32.0, 32.0),
                );
                let contents: Option<&AnyObject> = picture.as_deref().map(|p| {
                    let p: &AnyObject = p;
                    p
                });
                // SAFETY: an image is what a dragging item's contents may be (or none).
                unsafe { item.setDraggingFrame_contents(frame, contents) };
                item
            })
            .collect();
        if items.is_empty() {
            return Err("no file address".into());
        }
        let source = SOURCE.with(|s| {
            s.get_or_init(|| {
                let this = DragOut::alloc(mtm).set_ivars(());
                // SAFETY: NSObject's init, on the object just allocated.
                unsafe { msg_send![super(this), init] }
            })
            .clone()
        });
        let session = view.beginDraggingSessionWithItems_event_source(
            &NSArray::from_retained_slice(&items),
            &event,
            ProtocolObject::from_ref(&*source),
        );
        session.setAnimatesToStartingPositionsOnCancelOrFail(true);
        Ok(())
    }

    /// A mouse event of `kind` in `window`, at the pointer.
    fn mouse_event(
        window: &objc2_app_kit::NSWindow,
        kind: NSEventType,
        time: f64,
        pressure: f32,
    ) -> Option<Retained<NSEvent>> {
        NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            kind,
            window.convertPointFromScreen(NSEvent::mouseLocation()),
            NSEventModifierFlags::empty(),
            time,
            window.windowNumber(),
            None,
            0,
            1,
            pressure,
        )
    }

    /// AppKit's drag took the button's release, so the window never saw it: told now, at the
    /// pointer, as `win32::release_button` does (without it the window still thought the button
    /// held, and its next click only ended that).
    fn release_button(mtm: MainThreadMarker) {
        if NSEvent::pressedMouseButtons() & 1 != 0 {
            return;
        }
        let app = NSApplication::sharedApplication(mtm);
        let Some(window) = app
            .windowWithWindowNumber(FROM.load(Ordering::Relaxed))
            .or_else(|| app.keyWindow())
        else {
            return;
        };
        let time = app.currentEvent().map_or(0.0, |e| e.timestamp());
        if let Some(up) = mouse_event(&window, NSEventType::LeftMouseUp, time, 0.0) {
            app.postEvent_atStart(&up, false);
        }
    }
}
