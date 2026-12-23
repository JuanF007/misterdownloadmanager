//! The only Windows FFI in Mister Download Manager (D-008): IDM's dialog frame for our dialog windows, and the
//! shell's own small file-type icons (the ones Explorer and IDM show — Windows' artwork, not IDM's),
//! and the drop target's OLE `IDropTarget` (`ole`).
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::mem::{size_of, zeroed};

/// Stable identity of the opened object; paths alone do not prove ownership.
/// Volume, file index and creation time: file indexes are reused (FAT and exFAT derive them
/// from the directory entry, ReFS does not promise uniqueness), a creation time tells a file
/// that took the name later from the one recorded. Without all three, no identity.
pub fn torrent_file_identity(file: &std::fs::File) -> std::io::Result<[u64; 5]> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_BASIC_INFO, FILE_ID_INFO, FileBasicInfo, FileIdInfo, GetFileInformationByHandleEx,
    };
    // SAFETY: every field of this output structure admits zero.
    let mut id: FILE_ID_INFO = unsafe { zeroed() };
    // SAFETY: every field of this output structure admits zero.
    let mut basic: FILE_BASIC_INFO = unsafe { zeroed() };
    // SAFETY: the file owns a live handle and info is a writable output structure.
    if unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            (&mut id as *mut FILE_ID_INFO).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
    } == 0
    {
        let e = std::io::Error::last_os_error();
        // Windows 7 has no FileIdInfo (Windows 8 and later) and refuses it as an invalid
        // parameter: no file had an identity there, so every start of a torrent, a Resume after
        // Pause too, asked about MDM's own files (#2648). Its file index then ([`file_index`]).
        if !(cfg!(target_vendor = "win7")
            && e.raw_os_error()
                == Some(windows_sys::Win32::Foundation::ERROR_INVALID_PARAMETER as i32))
        {
            return Err(e);
        }
        id = file_index(file)?;
    }
    // SAFETY: the live handle and correctly sized output are valid for FileBasicInfo.
    if unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileBasicInfo,
            (&mut basic as *mut FILE_BASIC_INFO).cast(),
            size_of::<FILE_BASIC_INFO>() as u32,
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    if id.FileId.Identifier == [0; 16] || basic.CreationTime <= 0 || !keeps_file_ids(file) {
        return Err(std::io::ErrorKind::Unsupported.into());
    }
    Ok([
        id.VolumeSerialNumber,
        u64::from_le_bytes(id.FileId.Identifier[..8].try_into().unwrap()),
        u64::from_le_bytes(id.FileId.Identifier[8..].try_into().unwrap()),
        basic.CreationTime as u64,
        0,
    ])
}

/// The file's volume and index as `FileIdInfo` gives them, from `GetFileInformationByHandle`
/// (Windows XP and later), for Windows 7, which lacks `FileIdInfo`. On NTFS, the only file system
/// [`keeps_file_ids`] lets through there (ReFS came with Windows 8), the index is the file's
/// 64-bit reference number, `FileIdInfo`'s first 8 bytes on later Windows; the volume is the
/// 32-bit serial number.
fn file_index(
    file: &std::fs::File,
) -> std::io::Result<windows_sys::Win32::Storage::FileSystem::FILE_ID_INFO> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ID_INFO, GetFileInformationByHandle,
    };
    // SAFETY: every field of this output structure admits zero.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { zeroed() };
    // SAFETY: the file owns a live handle and info is a writable output structure.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    // SAFETY: every field of this output structure admits zero.
    let mut id: FILE_ID_INFO = unsafe { zeroed() };
    id.VolumeSerialNumber = u64::from(info.dwVolumeSerialNumber);
    id.FileId.Identifier[..8].copy_from_slice(&index.to_le_bytes());
    Ok(id)
}

/// Whether the file's volume is NTFS or ReFS, where a file's index is its own and a recreated
/// file gets a new one. FAT and exFAT make the index from the entry's place in its folder and
/// restore a creation time within about 15 seconds ("tunnelling"), so a file saved under the
/// same name just after another was deleted looks the same: there, no identity is given, and
/// the files are never deleted by MDM and a start asks before writing to them.
fn keeps_file_ids(file: &std::fs::File) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::GetVolumeInformationByHandleW;
    let mut name = [0u16; 32];
    // SAFETY: the file owns a live handle; `name` is a writable buffer of the length given, and
    // the other outputs are not asked for.
    let ok = unsafe {
        GetVolumeInformationByHandleW(
            file.as_raw_handle(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            name.as_mut_ptr(),
            name.len() as u32,
        )
    };
    if ok == 0 {
        return false;
    }
    let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
    let name = String::from_utf16_lossy(&name[..end]);
    name.eq_ignore_ascii_case("NTFS") || name.eq_ignore_ascii_case("ReFS")
}

#[cfg(test)]
mod file_index_tests {
    use super::*;

    /// `FileIdInfo` as Windows 8 and later give it.
    fn file_id_info(file: &std::fs::File) -> windows_sys::Win32::Storage::FileSystem::FILE_ID_INFO {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ID_INFO, FileIdInfo, GetFileInformationByHandleEx,
        };
        // SAFETY: every field of this output structure admits zero.
        let mut id: FILE_ID_INFO = unsafe { zeroed() };
        // SAFETY: the file owns a live handle and id is a writable output structure.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileIdInfo,
                (&mut id as *mut FILE_ID_INFO).cast(),
                size_of::<FILE_ID_INFO>() as u32,
            )
        };
        assert_ne!(ok, 0, "{}", std::io::Error::last_os_error());
        id
    }

    /// #2648: Windows 7's file index (no `FileIdInfo` there) is the number `FileIdInfo` gives on
    /// NTFS: the same file opened again has it, another file has another, and the volume is
    /// the serial number's 32 bits.
    #[test]
    fn windows_7s_file_index_is_file_id_infos_on_ntfs() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a.bin"), dir.path().join("b.bin"));
        let fa = std::fs::File::create(&a).unwrap();
        let fb = std::fs::File::create(&b).unwrap();
        if !keeps_file_ids(&fa) {
            eprintln!("the temporary folder isn't on NTFS or ReFS: not checked");
            return;
        }
        let new = file_id_info(&fa);
        let old = file_index(&fa).unwrap();
        // ReFS's ids are 128 bits; NTFS's fill the first 8 bytes.
        if new.FileId.Identifier[8..] != [0; 8] {
            eprintln!("a ReFS volume: not checked");
            return;
        }
        assert_eq!(old.FileId.Identifier, new.FileId.Identifier);
        assert_ne!(old.FileId.Identifier, [0; 16]);
        assert_eq!(
            old.VolumeSerialNumber,
            new.VolumeSerialNumber & u64::from(u32::MAX)
        );
        let again = std::fs::File::open(&a).unwrap();
        assert_eq!(
            file_index(&again).unwrap().FileId.Identifier,
            old.FileId.Identifier
        );
        assert_ne!(
            file_index(&fb).unwrap().FileId.Identifier,
            old.FileId.Identifier
        );
    }
}

pub fn torrent_file_identity_at(path: &std::path::Path) -> std::io::Result<[u64; 5]> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
    };
    let file = std::fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    torrent_file_identity(&file)
}

/// Open (or, with `create`, make with `create_new`) the file at `path` for the torrent engine
/// without following a link at its end: `FILE_FLAG_OPEN_REPARSE_POINT` opens a symbolic link
/// itself, not what it points to, and one is refused. A folder is refused too.
pub fn open_torrent_file(path: &std::path::Path, create: bool) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
    };
    let mut options = std::fs::OpenOptions::new();
    options
        .read(true)
        .write(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    if create {
        options.create_new(true);
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    let attributes = metadata.file_attributes();
    if attributes & FILE_ATTRIBUTE_DIRECTORY != 0
        || (attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 && metadata.file_type().is_symlink())
    {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    Ok(file)
}

/// Where the opened object really is: the system's final path of the handle, links resolved.
pub fn torrent_file_path(file: &std::fs::File) -> std::io::Result<std::path::PathBuf> {
    use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;
    let handle = file.as_raw_handle();
    let mut buffer = vec![0u16; 1024];
    loop {
        // SAFETY: the live handle and a buffer of the length given.
        let n = unsafe {
            GetFinalPathNameByHandleW(handle, buffer.as_mut_ptr(), buffer.len() as u32, 0)
        } as usize;
        if n == 0 {
            return Err(std::io::Error::last_os_error());
        }
        if n < buffer.len() {
            buffer.truncate(n);
            return Ok(std::ffi::OsString::from_wide(&buffer).into());
        }
        buffer.resize(n + 1, 0);
    }
}

/// Delete the verified object through its handle, even if the path is replaced. The handle is
/// opened sharing read, write and delete, so a program that has the file open (the torrent
/// engine on its way out, an antivirus scanning a file just made, the indexer) does not stop it,
/// and the name goes at once, as `std::fs::remove_file` does; where the system doesn't know that
/// way (before Windows 10 1709) the older one is used. A refusal that is only a moment's
/// contention is tried again a few times.
pub fn remove_owned_torrent_file(
    path: &std::path::Path,
    expected: [u64; 5],
) -> std::io::Result<bool> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        DELETE, FILE_DISPOSITION_FLAG_DELETE, FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
        FILE_DISPOSITION_FLAG_POSIX_SEMANTICS, FILE_DISPOSITION_INFO, FILE_DISPOSITION_INFO_EX,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
        FILE_SHARE_WRITE, FileDispositionInfo, FileDispositionInfoEx, SetFileInformationByHandle,
    };
    let mut last = None;
    for attempt in 0..4 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(100 * attempt));
        }
        let file = match std::fs::OpenOptions::new()
            .access_mode(DELETE | FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
        {
            Ok(file) => file,
            // Gone already, or a refusal that may pass: look again.
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32)) => {
                last = Some(e);
                continue;
            }
            Err(e) => return Err(e),
        };
        if torrent_file_identity(&file)? != expected {
            return Ok(false);
        }
        let handle = file.as_raw_handle();
        let ex = FILE_DISPOSITION_INFO_EX {
            Flags: FILE_DISPOSITION_FLAG_DELETE
                | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS
                | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
        };
        // SAFETY: the live handle permits deletion; the structure and its size are the ones
        // the information class names.
        if unsafe {
            SetFileInformationByHandle(
                handle,
                FileDispositionInfoEx,
                (&ex as *const FILE_DISPOSITION_INFO_EX).cast(),
                size_of::<FILE_DISPOSITION_INFO_EX>() as u32,
            )
        } != 0
        {
            return Ok(true);
        }
        let first = std::io::Error::last_os_error();
        // DeleteFile is a BOOLEAN (one byte, u8 in windows-sys), as in the SDK.
        let info = FILE_DISPOSITION_INFO { DeleteFile: 1 };
        // SAFETY: as above, for the older structure.
        if unsafe {
            SetFileInformationByHandle(
                handle,
                FileDispositionInfo,
                (&info as *const FILE_DISPOSITION_INFO).cast(),
                size_of::<FILE_DISPOSITION_INFO>() as u32,
            )
        } != 0
        {
            return Ok(true);
        }
        let second = std::io::Error::last_os_error();
        if matches!(second.raw_os_error(), Some(5 | 32))
            || matches!(first.raw_os_error(), Some(5 | 32))
        {
            last = Some(second);
            continue;
        }
        return Err(second);
    }
    Err(last.unwrap_or_else(|| std::io::ErrorKind::PermissionDenied.into()))
}

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, ReleaseDC,
};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, SHFILEINFOW, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW, SetWindowSubclass,
};
#[cfg(target_pointer_width = "64")]
use windows_sys::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, EnumWindows, GWL_EXSTYLE, GWL_STYLE, GetIconInfo, GetWindowLongPtrW,
    GetWindowThreadProcessId, ICONINFO, InternalGetWindowText, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOZORDER, SetWindowPos, WM_NCCALCSIZE, WM_NCHITTEST, WS_EX_DLGMODALFRAME,
    WS_THICKFRAME,
};

/// 32-bit Windows: `SetWindowLongPtrW` is `SetWindowLongW` there, whose value is 32 bits (all a
/// pointer is on it); taking a pointer-sized value as the 64-bit one does, the calls below are the
/// same on both.
#[cfg(target_pointer_width = "32")]
#[allow(non_snake_case)]
unsafe fn SetWindowLongPtrW(
    hwnd: HWND,
    index: windows_sys::Win32::UI::WindowsAndMessaging::WINDOW_LONG_PTR_INDEX,
    value: isize,
) -> isize {
    // SAFETY: the caller's call, as the 64-bit function's.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SetWindowLongW(hwnd, index, value as i32)
            as isize
    }
}

struct Find {
    pid: u32,
    title: Vec<u16>,
    /// Where each window's title is read: as long as the title looked for, one more unit and the
    /// NUL, so a longer title reads longer, never the same. A fixed 256 units cut every title to
    /// 255, and a window named after a long file was never found (#540).
    buf: Vec<u16>,
    found: HWND,
}

unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
    // SAFETY: lparam is the &mut Find passed to EnumWindows below, alive for the call.
    let f = unsafe { &mut *(lparam as *mut Find) };
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid != f.pid {
        return 1;
    }
    // The title as the window keeps it, read without a message: GetWindowTextW sends WM_GETTEXT
    // to a window of this process, and one whose thread is busy (on a stalled disk: the file
    // icons' COM window) held the window's thread until it answered (#583).
    // SAFETY: InternalGetWindowText writes at most buf.len() units, the NUL included.
    let n = unsafe { InternalGetWindowText(hwnd, f.buf.as_mut_ptr(), f.buf.len() as i32) };
    if n > 0 && f.buf[..n as usize] == f.title[..] {
        f.found = hwnd;
        return 0;
    }
    1
}

/// The window of this thread that holds the mouse capture (a button is down in it), if any.
fn own_capture() -> Option<HWND> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetCapture;
    // SAFETY: a plain query; GetCapture only sees this thread's windows.
    let h = unsafe { GetCapture() };
    (!h.is_null()).then_some(h)
}

/// Whether the user is moving or sizing our window titled `title` right now: its frame dragged
/// (the system's move and size loop, on this thread). A dialog that changes its size while it is
/// being sized (dialogs.rs, #2888) fights the drag: the loop puts back the size it tracks at the
/// pointer's next move.
pub fn being_sized(title: &str) -> bool {
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GUI_INMOVESIZE, GUITHREADINFO, GetGUIThreadInfo,
    };
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: a plain query about this thread; `info` is a local with its size set, written
    // during the call.
    if unsafe { GetGUIThreadInfo(GetCurrentThreadId(), &mut info) } == 0
        || info.flags & GUI_INMOVESIZE == 0
        || info.hwndMoveSize.is_null()
    {
        return false;
    }
    find_own_window(title) == Some(info.hwndMoveSize)
}

/// The main window of this run, once it exists ([`set_main_window`]). 0: not known yet.
static MAIN_WINDOW: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Whether the main window is in front: no visible window of another program covers any part
/// of it from above. A tray click asks (#520): the click itself takes the focus first, and with
/// the icon under the taskbar's ^ the focus went to the flyout well before, so focus alone
/// can't tell. The taskbar and its flyout, always on top, don't count, nor do hidden, minimized
/// or cloaked windows (another virtual desktop, a suspended app) or this program's own (its
/// dialogs over it). None: the main window isn't known yet.
pub fn main_window_in_front() -> Option<bool> {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GW_HWNDPREV, GetWindow, GetWindowRect, IsIconic, IsWindowVisible, WS_EX_TOPMOST,
    };
    let main = MAIN_WINDOW.load(std::sync::atomic::Ordering::Relaxed) as HWND;
    if main.is_null() {
        return None;
    }
    let rect = |h: HWND| {
        let mut r = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: a read into a local; a gone window fails harmlessly.
        (unsafe { GetWindowRect(h, &mut r) } != 0 && r.right > r.left && r.bottom > r.top)
            .then_some(r)
    };
    let m = rect(main)?;
    // SAFETY: plain queries about windows, walking the z-order up from ours.
    let me = unsafe { GetCurrentProcessId() };
    let mut h = unsafe { GetWindow(main, GW_HWNDPREV) };
    // A bound, in case windows come and go under the walk.
    for _ in 0..4096 {
        if h.is_null() {
            break;
        }
        let mut pid = 0;
        // SAFETY: as above.
        let (visible, topmost) = unsafe {
            GetWindowThreadProcessId(h, &mut pid);
            (
                IsWindowVisible(h) != 0 && IsIconic(h) == 0,
                GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0,
            )
        };
        if visible && !topmost && pid != me {
            let mut cloaked: u32 = 0;
            // SAFETY: a u32 read into a local of that size.
            let known = unsafe {
                DwmGetWindowAttribute(
                    h,
                    DWMWA_CLOAKED as _,
                    (&mut cloaked as *mut u32).cast(),
                    std::mem::size_of::<u32>() as u32,
                )
            } >= 0;
            if !(known && cloaked != 0)
                && let Some(r) = rect(h)
                && r.left < m.right
                && m.left < r.right
                && r.top < m.bottom
                && m.top < r.bottom
            {
                return Some(false);
            }
        }
        // SAFETY: as above.
        h = unsafe { GetWindow(h, GW_HWNDPREV) };
    }
    Some(true)
}

/// Remember the window the app was made for: the one that stays. A way of drawing that fails
/// (Direct3D with no usable adapter, renderer.rs) leaves its own window behind under the same
/// title until the event loop next runs, and a dialog owned by that window goes down with it
/// (#337).
pub fn set_main_window(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let Ok(RawWindowHandle::Win32(h)) = cc.window_handle().map(|h| h.as_raw()) {
        MAIN_WINDOW.store(h.hwnd.get(), std::sync::atomic::Ordering::Relaxed);
    }
}

// ---- winit's own window, made off the screens -------------------------------------------------

/// The class of the window winit makes with its event loop, one per loop: posted wake-ups,
/// device and display changes, and the WM_PAINT it runs a resize's frames from. winit makes it
/// at 0,0 and then gives it `WS_VISIBLE | WS_POPUP` (it has to be visible to get WM_PAINT): never
/// drawn (layered, with nothing given to draw) and clicks go through it, but a shown window, 6×6
/// px at the top left of the main screen, for every program that lists windows (an agent's or a
/// screen reader's, a recorder's window picker). An off-screen test copy (MDM_OFFSCREEN) showed it
/// there, on the screen of the person at the computer, while its own windows were far off.
const EVENT_TARGET_CLASS: &str = "Winit Thread Event Target";

/// Where that window is made instead ([`EventTargetOffScreen`]): far off every screen, in normal
/// runs as in off-screen ones (no program of MDM's ever needs it on a screen).
const EVENT_TARGET_AT: [i32; 2] = [-32000, -32000];

thread_local! {
    /// The CBT hook of [`EventTargetOffScreen`] on this thread, while it is installed.
    static CBT_HOOK: std::cell::Cell<windows_sys::Win32::UI::WindowsAndMessaging::HHOOK> =
        const { std::cell::Cell::new(std::ptr::null_mut()) };
}

/// While it lives, the window winit makes for its event loop on this thread
/// ([`EVENT_TARGET_CLASS`]) is made at [`EVENT_TARGET_AT`], off the screens, before it exists
/// anywhere: a CBT hook on this thread only changes its place in its CREATESTRUCT, and goes as
/// soon as that window is made (or with the guard). Held around eframe's start
/// (renderer::run), which makes the event loop on this thread; every other window is left as it
/// is made.
pub struct EventTargetOffScreen(());

impl EventTargetOffScreen {
    pub fn install() -> Self {
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowsHookExW, WH_CBT};
        unhook_cbt();
        // SAFETY: a hook on this thread only (no module: our own procedure, in this process),
        // whose procedure lives as long as the program; removed by `unhook_cbt`.
        let hook = unsafe {
            SetWindowsHookExW(
                WH_CBT,
                Some(event_target_cbt),
                std::ptr::null_mut(),
                GetCurrentThreadId(),
            )
        };
        if hook.is_null() {
            tracing::warn!(
                "winit's event loop window may be made on the screen: {}",
                std::io::Error::last_os_error()
            );
        }
        CBT_HOOK.with(|h| h.set(hook));
        EventTargetOffScreen(())
    }
}

impl Drop for EventTargetOffScreen {
    fn drop(&mut self) {
        unhook_cbt();
    }
}

fn unhook_cbt() {
    use windows_sys::Win32::UI::WindowsAndMessaging::UnhookWindowsHookEx;
    let hook = CBT_HOOK.with(|h| h.replace(std::ptr::null_mut()));
    if !hook.is_null() {
        // SAFETY: the hook this thread installed and hasn't removed yet (taken out above).
        unsafe { UnhookWindowsHookEx(hook) };
    }
}

/// Whether `class` (a window's class as CreateWindowExW was given it: a string, or an atom in
/// its low 16 bits) is [`EVENT_TARGET_CLASS`].
///
/// # Safety
/// `class` is an atom, or a NUL-terminated UTF-16 string.
unsafe fn is_event_target_class(class: *const u16) -> bool {
    if (class as usize) >> 16 == 0 {
        return false;
    }
    // Read no further than the name and its NUL: a shorter string ends at its own NUL first.
    for (i, w) in EVENT_TARGET_CLASS.encode_utf16().chain([0]).enumerate() {
        // SAFETY: (the caller's) a NUL-terminated string, read up to its NUL at most.
        if unsafe { *class.add(i) } != w {
            return false;
        }
    }
    true
}

/// [`EventTargetOffScreen`]'s hook: winit's window made at [`EVENT_TARGET_AT`], then the hook
/// removed. Everything else goes on as it came.
unsafe extern "system" fn event_target_cbt(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CBT_CREATEWNDW, CallNextHookEx, HCBT_CREATEWND,
    };
    let mut made = false;
    if code == HCBT_CREATEWND as i32 {
        // SAFETY: for HCBT_CREATEWND, lparam is the CBT_CREATEWNDW of the window being made, and
        // its CREATESTRUCTW may be changed by the hook (the system makes the window from it).
        unsafe {
            let cw = lparam as *const CBT_CREATEWNDW;
            if let Some(cs) = cw.as_ref().and_then(|cw| cw.lpcs.as_mut())
                && is_event_target_class(cs.lpszClass)
            {
                cs.x = EVENT_TARGET_AT[0];
                cs.y = EVENT_TARGET_AT[1];
                made = true;
            }
        }
    }
    // SAFETY: the hook chain's own arguments, passed on (the first is ignored).
    let next = unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) };
    if made {
        unhook_cbt();
    }
    next
}

#[cfg(test)]
mod event_target_tests {
    use super::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    #[test]
    fn only_winit_s_class_is_matched() {
        // SAFETY: NUL-terminated strings, and an atom.
        unsafe {
            assert!(is_event_target_class(wide(EVENT_TARGET_CLASS).as_ptr()));
            assert!(!is_event_target_class(wide("Window Class").as_ptr()));
            assert!(!is_event_target_class(wide("Winit Thread Event").as_ptr()));
            assert!(!is_event_target_class(
                wide("Winit Thread Event Target 2").as_ptr()
            ));
            assert!(!is_event_target_class(wide("").as_ptr()));
            assert!(!is_event_target_class(0xC123 as *const u16));
        }
    }

    unsafe extern "system" fn find_class(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
        use windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW;
        // SAFETY: lparam is the test's `target`, alive for the enumeration.
        let found = unsafe { &mut *(lparam as *mut HWND) };
        let mut buf = [0u16; 64];
        // SAFETY: at most buf.len() units written, the NUL included.
        let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if n > 0 && String::from_utf16_lossy(&buf[..n as usize]) == EVENT_TARGET_CLASS {
            *found = hwnd;
            return 0;
        }
        1
    }

    /// winit's real event loop, made as eframe makes it inside the guard: its window is made off
    /// every screen, the hook is gone once it is, and the window still gets the WM_PAINT winit
    /// runs a resize's frames from (it stays visible, only elsewhere).
    #[test]
    fn winit_s_event_loop_window_is_made_off_the_screens() {
        use egui_winit::winit::event_loop::EventLoop;
        use egui_winit::winit::platform::windows::EventLoopBuilderExtWindows;
        use windows_sys::Win32::Graphics::Gdi::{
            MONITOR_DEFAULTTONULL, MonitorFromRect, RDW_INTERNALPAINT, RedrawWindow,
        };
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            EnumThreadWindows, GetWindowRect, IsWindowVisible, MSG, PM_NOREMOVE, PeekMessageW,
            WM_PAINT,
        };
        let guard = EventTargetOffScreen::install();
        assert!(
            !CBT_HOOK.with(|h| h.get()).is_null(),
            "the hook is installed"
        );
        // The only event loop of this test program (winit makes one per process).
        let mut builder = EventLoop::<eframe::UserEvent>::with_user_event();
        event_loop_hook()(&mut builder);
        let event_loop = builder.with_any_thread(true).build().unwrap();
        assert!(
            CBT_HOOK.with(|h| h.get()).is_null(),
            "the hook goes once winit's window is made"
        );
        drop(guard);
        let mut target: HWND = std::ptr::null_mut();
        // SAFETY: plain queries about this thread's windows; `target` outlives the enumeration;
        // a message looked at, not taken.
        unsafe {
            EnumThreadWindows(
                GetCurrentThreadId(),
                Some(find_class),
                &mut target as *mut HWND as LPARAM,
            );
            assert!(!target.is_null(), "winit's window, found by its class");
            let mut r: RECT = zeroed();
            GetWindowRect(target, &mut r);
            assert_eq!([r.left, r.top], EVENT_TARGET_AT);
            // On no screen, not even at its corner.
            let corner = RECT {
                left: r.left,
                top: r.top,
                right: r.left + 1,
                bottom: r.top + 1,
            };
            assert!(MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_null());
            assert!(MonitorFromRect(&corner, MONITOR_DEFAULTTONULL).is_null());
            assert_eq!(IsWindowVisible(target), 1, "winit's style is kept");
            RedrawWindow(
                target,
                std::ptr::null(),
                std::ptr::null_mut(),
                RDW_INTERNALPAINT,
            );
            let mut msg: MSG = zeroed();
            assert_ne!(
                PeekMessageW(&mut msg, target, WM_PAINT, WM_PAINT, PM_NOREMOVE),
                0,
                "still painted where it is"
            );
        }
        the_wheel_reaches_a_popup_through_winit(event_loop);
    }

    /// [`event_loop_hook`] in winit's own loop (here, as a test program has only one): the wheel
    /// queued for a dialog while a popup is under the pointer is the popup's, once, and one
    /// queued for the popup itself too.
    fn the_wheel_reaches_a_popup_through_winit(
        mut event_loop: egui_winit::winit::event_loop::EventLoop<eframe::UserEvent>,
    ) {
        use super::wheel_to_popup_tests::{Off, at, got};
        use egui_winit::winit::platform::pump_events::EventLoopExtPumpEvents;
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_MOUSEWHEEL};
        let (x, y) = (-24000, -24000);
        let dialog = Off::new("winit's dialog", x, y, false);
        let popup = Off::new("winit's list", x + 200, y, true);
        let (turn, over) = ((120 << 16) as WPARAM, at(x + 210, y + 10));
        for to in [&dialog, &popup] {
            // SAFETY: a message posted to a window of this thread.
            assert_ne!(unsafe { PostMessageW(to.0, WM_MOUSEWHEEL, turn, over) }, 0);
        }
        #[allow(deprecated)] // the closure form: no application to make for one look
        event_loop.pump_events(Some(std::time::Duration::ZERO), |_, _| {});
        let once = (popup.0 as isize, WM_MOUSEWHEEL, turn, over);
        assert_eq!(got(), [once, once]);
    }
}

// ---- The session's end (shut down, restart, sign out; an installer closing MDM) ---------------

/// Why the session ends, as WM_QUERYENDSESSION and WM_ENDSESSION say (their lParam).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionEnd {
    /// The computer shuts down or restarts.
    ShutDown,
    /// The user signs out.
    SignOut,
    /// A program closes MDM through the Restart Manager (an installer replacing its files).
    Closed,
}

impl SessionEnd {
    fn of(lparam: LPARAM) -> SessionEnd {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ENDSESSION_CLOSEAPP, ENDSESSION_LOGOFF};
        let flags = lparam as u32;
        if flags & ENDSESSION_CLOSEAPP != 0 {
            SessionEnd::Closed
        } else if flags & ENDSESSION_LOGOFF != 0 {
            SessionEnd::SignOut
        } else {
            SessionEnd::ShutDown
        }
    }
}

/// The subclass that hears the session's end on the main window.
const SESSION_SUBCLASS: usize = 0x5e5;

/// What the session's end runs ([`on_session_end`]).
type OnSessionEnd = Box<dyn FnOnce(SessionEnd)>;

thread_local! {
    /// Taken when the session's end comes.
    static SESSION_END: std::cell::RefCell<Option<OnSessionEnd>> =
        const { std::cell::RefCell::new(None) };
}

/// At the session's end, run `end` on the window's thread before Windows is answered: Windows may
/// end the process as soon as WM_ENDSESSION returns, so whatever must be saved is saved in it.
/// Heard on the main window ([`set_main_window`]; call this after it, on its thread): Windows
/// asks every top-level window, hidden in the tray or not. winit answers neither message itself.
pub fn on_session_end(end: impl FnOnce(SessionEnd) + 'static) {
    let hwnd = MAIN_WINDOW.load(std::sync::atomic::Ordering::Relaxed);
    if hwnd == 0 {
        tracing::warn!("the session's end isn't heard: no main window");
        return;
    }
    // SAFETY: the main window, made on this thread (eframe's creator runs on it).
    unsafe { watch_session_end(hwnd as HWND, Box::new(end)) };
}

/// # Safety
/// `hwnd` is a window of this thread.
unsafe fn watch_session_end(hwnd: HWND, end: OnSessionEnd) {
    SESSION_END.with(|s| *s.borrow_mut() = Some(end));
    // SAFETY: (the caller's) our own window; the proc lives as long as the program.
    unsafe { SetWindowSubclass(hwnd, Some(session_proc), SESSION_SUBCLASS, 0) };
}

/// MDM never holds the session up: nothing it does then needs the user (a download stops where
/// it is and resumes at the next start), so it answers yes at once and does its saving when the
/// end is certain (WM_ENDSESSION), not when another program could still cancel it.
unsafe extern "system" fn session_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{WM_ENDSESSION, WM_QUERYENDSESSION};
    match msg {
        WM_QUERYENDSESSION => {
            let why = SessionEnd::of(lparam);
            tracing::info!("Windows asks whether the session may end ({why:?}): yes");
            return 1;
        }
        WM_ENDSESSION if wparam != 0 => {
            let why = SessionEnd::of(lparam);
            tracing::info!("the session ends ({why:?})");
            let end = SESSION_END.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.take()));
            if let Some(end) = end {
                end(why);
            }
            return 0;
        }
        WM_ENDSESSION => {
            tracing::info!("the session goes on (another program kept it, or it was cancelled)");
            return 0;
        }
        _ => {}
    }
    // SAFETY: the subclass's own arguments, passed on.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod session_end_tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, ENDSESSION_CLOSEAPP, ENDSESSION_LOGOFF,
        RegisterClassW, SendMessageW, WM_ENDSESSION, WM_QUERYENDSESSION, WNDCLASSW,
        WS_OVERLAPPEDWINDOW,
    };

    #[test]
    fn the_reason_comes_from_lparam() {
        assert_eq!(SessionEnd::of(0), SessionEnd::ShutDown);
        assert_eq!(
            SessionEnd::of(ENDSESSION_LOGOFF as LPARAM),
            SessionEnd::SignOut
        );
        assert_eq!(
            SessionEnd::of(ENDSESSION_CLOSEAPP as LPARAM),
            SessionEnd::Closed
        );
        // A critical end (the battery running out) is still a shut down.
        assert_eq!(SessionEnd::of(0x4000_0000), SessionEnd::ShutDown);
    }

    /// A real hidden top-level window, sent what Windows sends: asked, it says yes at once
    /// without running the end; a session that goes on runs nothing; the end runs it, once,
    /// before WM_ENDSESSION returns.
    #[test]
    fn a_window_answers_the_session_s_end_and_saves_before_it_returns() {
        use std::cell::RefCell;
        use std::rc::Rc;
        let ran: Rc<RefCell<Vec<SessionEnd>>> = Rc::default();
        let class: Vec<u16> = "mdm-session-end-test\0".encode_utf16().collect();
        let title: Vec<u16> = "mdm session end test\0".encode_utf16().collect();
        // SAFETY: a class with the system's own procedure and a hidden window of it on this
        // thread, destroyed below; NUL-terminated strings; messages sent to it.
        unsafe {
            let mut wc: WNDCLASSW = zeroed();
            wc.lpfnWndProc = Some(DefWindowProcW);
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                -20000,
                -20000,
                200,
                100,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            assert!(!hwnd.is_null());
            let seen = ran.clone();
            watch_session_end(hwnd, Box::new(move |why| seen.borrow_mut().push(why)));
            let logoff = ENDSESSION_LOGOFF as LPARAM;
            assert_eq!(SendMessageW(hwnd, WM_QUERYENDSESSION, 0, logoff), 1);
            assert!(
                ran.borrow().is_empty(),
                "nothing is done while it may be cancelled"
            );
            assert_eq!(SendMessageW(hwnd, WM_ENDSESSION, 0, logoff), 0);
            assert!(
                ran.borrow().is_empty(),
                "a session that goes on ends nothing"
            );
            SendMessageW(hwnd, WM_ENDSESSION, 1, logoff);
            assert_eq!(*ran.borrow(), [SessionEnd::SignOut]);
            SendMessageW(hwnd, WM_ENDSESSION, 1, logoff);
            assert_eq!(ran.borrow().len(), 1, "once");
            DestroyWindow(hwnd);
        }
    }
}

/// The system's double-click time (Control Panel → Mouse): a tray icon's double click is two
/// clicks within it (#1365).
pub fn double_click_time() -> std::time::Duration {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
    // SAFETY: a plain query with no arguments.
    std::time::Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }))
}

/// This process's top-level window with exactly `title`; the main window by its handle.
pub(crate) fn find_own_window(title: &str) -> Option<HWND> {
    let known = MAIN_WINDOW.load(std::sync::atomic::Ordering::Relaxed);
    own_window(
        title,
        (title == crate::MAIN_TITLE && known != 0).then_some(known as HWND),
    )
}

/// `known` while that window exists, else the top-level window of this process titled `title`.
fn own_window(title: &str, known: Option<HWND>) -> Option<HWND> {
    use windows_sys::Win32::UI::WindowsAndMessaging::IsWindow;
    // SAFETY: a plain query; any value is accepted as the handle.
    if let Some(h) = known.filter(|h| unsafe { IsWindow(*h) } != 0) {
        return Some(h);
    }
    // As the window was given it (dialogs.rs, progress.rs): without isolates (#919).
    let title: Vec<u16> = crate::i18n::os_text(title).encode_utf16().collect();
    let mut f = Find {
        pid: unsafe { GetCurrentProcessId() },
        buf: vec![0; title.len() + 2],
        title,
        found: std::ptr::null_mut(),
    };
    unsafe { EnumWindows(Some(enum_cb), &mut f as *mut Find as LPARAM) };
    (!f.found.is_null()).then_some(f.found)
}

/// The address a connection to `dst` would leave from (PAC's `myIpAddress`), asked of the
/// routing table (GetBestRoute2). No socket is opened: a UDP socket, the usual way to ask, is a
/// listening socket to Windows' firewall, which would ask the user about MDM. Installed as the
/// engine's lookup at start (`mdm_engine::net::set_source_lookup`); unix.rs has none (the
/// engine's UDP way raises no prompt there).
pub fn source_address(dst: std::net::IpAddr) -> Option<std::net::IpAddr> {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetBestRoute2, MIB_IPFORWARD_ROW2};
    use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, SOCKADDR_INET};
    // SAFETY: plain-data structures, zero is a valid value for each; the union is written and
    // read by its family; GetBestRoute2 only reads `dest` and writes `row` and `src`.
    unsafe {
        let mut dest: SOCKADDR_INET = zeroed();
        match dst {
            IpAddr::V4(a) => {
                dest.Ipv4.sin_family = AF_INET;
                dest.Ipv4.sin_addr.S_un.S_addr = u32::from_ne_bytes(a.octets());
            }
            IpAddr::V6(a) => {
                dest.Ipv6.sin6_family = AF_INET6;
                dest.Ipv6.sin6_addr.u.Byte = a.octets();
            }
        }
        let mut row: MIB_IPFORWARD_ROW2 = zeroed();
        let mut src: SOCKADDR_INET = zeroed();
        let r = GetBestRoute2(
            std::ptr::null(),
            0,
            std::ptr::null(),
            &dest,
            0,
            &mut row,
            &mut src,
        );
        if r != 0 {
            return None;
        }
        match src.si_family {
            AF_INET => Some(IpAddr::V4(Ipv4Addr::from(
                src.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes(),
            ))),
            AF_INET6 => Some(IpAddr::V6(Ipv6Addr::from(src.Ipv6.sin6_addr.u.Byte))),
            _ => None,
        }
    }
}

/// Off-screen test runs (MDM_OFFSCREEN=1): every top-level window of ours gets WS_EX_NOACTIVATE,
/// so Windows never makes it the foreground window, whatever asks (a click, a dialog coming to
/// the front, an accessibility client): the user's keystrokes stay in their own window while
/// tests run. UI Automation still works on them (Select, Invoke, Toggle need no activation).
/// Cheap: only our own windows are touched, once each.
pub fn keep_from_foreground() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowThreadProcessId, IsWindowVisible, SendMessageW, WM_NCACTIVATE, WS_EX_NOACTIVATE,
    };
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
        let pid = lparam as u32;
        let mut owner = 0u32;
        // SAFETY: plain queries and a style change on a window of this process.
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut owner);
            if owner == pid && IsWindowVisible(hwnd) != 0 {
                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
                if ex & WS_EX_NOACTIVATE == 0 {
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (ex | WS_EX_NOACTIVATE) as isize);
                }
                // Pictures (MDM_TEST_ACTIVE): the system's own title bar drawn as the active
                // window's too, as winui::caption does for the bars MDM draws.
                if crate::test_active() {
                    SendMessageW(hwnd, WM_NCACTIVATE, 1, 0);
                }
            }
        }
        1
    }
    // SAFETY: the callback only reads its pid from lparam.
    unsafe {
        EnumWindows(Some(cb), GetCurrentProcessId() as LPARAM);
    }
}

/// Our window titled `title`, just shown (dialogs::keep_theme), in front of the other programs'
/// windows if Windows didn't make it the foreground window (#208). Windows gives a program the
/// foreground only when it may take it (the user's click is in it, or the browser's native host
/// passed its right on, `AllowSetForegroundWindow`, which the user's next input elsewhere ends).
/// Refused, the window is placed under the program in front, just above our own windows, and
/// stays there: `HWND_TOP` and `BringWindowToTop` don't move it either. So a window opened at the
/// browser's request (Download File Info, a progress window) could open behind the browser. A
/// round trip through topmost puts it above every window that isn't topmost, as Download
/// complete is (#77), without taking the keyboard from the program being typed in (a click on
/// it does). None while it isn't shown yet (ask again in the next frame); else whether it was
/// lifted.
pub fn come_forward(title: &str) -> Option<bool> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, IsIconic, IsWindowVisible, WS_EX_TOPMOST,
    };
    let hwnd = find_own_window(title)?;
    // SAFETY: plain queries about our own window.
    let (visible, foreground, topmost, minimized) = unsafe {
        (
            IsWindowVisible(hwnd) != 0,
            GetForegroundWindow() == hwnd,
            GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0,
            IsIconic(hwnd) != 0,
        )
    };
    if !visible {
        return None;
    }
    let lift = lifted_when_shown(foreground, topmost, minimized);
    if lift {
        // SAFETY: our own window, on its thread.
        unsafe { above_others(hwnd) };
    }
    Some(lift)
}

/// Whether the window in front (the one the keyboard goes to) is the main window or one of the
/// dialogs it owns: the user is working in the main window. Not another program's window, nor
/// a window of ours that stands on its own (a progress window, a dialog opened over the browser).
pub fn main_in_front() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GW_OWNER, GetForegroundWindow, GetWindow};
    let Some(main) = find_own_window(crate::MAIN_TITLE) else {
        return false;
    };
    // SAFETY: plain queries; any handle, or none, is accepted.
    let mut hwnd = unsafe { GetForegroundWindow() };
    // A dialog's question is owned by the main window too: a short chain.
    for _ in 0..4 {
        if hwnd.is_null() {
            return false;
        }
        if hwnd == main {
            return true;
        }
        // SAFETY: as above.
        hwnd = unsafe { GetWindow(hwnd, GW_OWNER) };
    }
    false
}

/// Whether our window titled `title` exists and is not on the screen: hidden and not minimized
/// (a window whose owner is minimized counts: Windows hides it with its owner).
pub fn window_hidden(title: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
    // SAFETY: plain queries about our own window.
    find_own_window(title).is_some_and(|h| unsafe { IsWindowVisible(h) == 0 && IsIconic(h) == 0 })
}

/// Whether our dialog titled `title` is owned by the main window: one opened from it (its Help
/// menu, a toolbar button), as IDM's dialogs are. Ask while the dialog still exists (its closing
/// pass, #1852).
pub fn owned_by_main_window(title: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GW_OWNER, GetWindow};
    let (Some(dialog), Some(main)) = (find_own_window(title), find_own_window(crate::MAIN_TITLE))
    else {
        return false;
    };
    // SAFETY: plain queries about our own windows.
    unsafe { GetWindow(dialog, GW_OWNER) == main }
}

/// Whether the main window should come back to the front now (#1852): it is on the screen
/// (neither hidden nor minimized) and the window in front is one of ours (a dialog closing) or
/// the shell (the taskbar or the desktop). Windows leaves the focus on the taskbar when a dialog
/// activated from its button closes, and the main window behind it never takes it back. False
/// while another program is in front: its window stays the person's.
pub fn main_should_come_back() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, IsIconic, IsWindowVisible,
    };
    let Some(main) = find_own_window(crate::MAIN_TITLE) else {
        return false;
    };
    // SAFETY: plain queries about any window; the class name is a local.
    unsafe {
        if IsWindowVisible(main) == 0 || IsIconic(main) != 0 {
            return false;
        }
        let front = GetForegroundWindow();
        if front.is_null() || front == main {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(front, &mut pid);
        if pid == GetCurrentProcessId() {
            return true;
        }
        let mut class = [0u16; 32];
        let n = GetClassNameW(front, class.as_mut_ptr(), class.len() as i32);
        let class = String::from_utf16_lossy(&class[..n.max(0) as usize]);
        matches!(
            class.as_str(),
            "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW"
        )
    }
}

/// Our window titled `title` shown (it was hidden behind winit's back), not activated, and above
/// the other programs' windows ([`come_forward`]) unless off-screen.
pub fn show_hidden(title: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindow};
    if let Some(h) = find_own_window(title) {
        // SAFETY: our own window, on its thread.
        unsafe { ShowWindow(h, SW_SHOWNOACTIVATE) };
        if !crate::offscreen() {
            come_forward(title);
        }
    }
}

/// Whether a window just shown goes above the others ([`come_forward`]): it isn't the foreground
/// window, isn't minimized, and isn't topmost already (a question, a notice: lifting it would
/// end its topmost).
fn lifted_when_shown(foreground: bool, topmost: bool, minimized: bool) -> bool {
    !foreground && !topmost && !minimized
}

/// Window `hwnd` above every window that isn't topmost, not activated, nothing else changed (its
/// size, place, frame and styles; its owner stays where it is).
///
/// # Safety
/// `hwnd` is a window of this thread.
unsafe fn above_others(hwnd: HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOOWNERZORDER, SWP_NOSIZE,
    };
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
    // SAFETY: (the caller's) our own window; z-order changes only.
    unsafe {
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, flags);
        SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, flags);
    }
}

/// The app icon's sizes for a window at `dpi`: its title bar's (`SM_CXSMICON`) and the taskbar's
/// and Alt+Tab's (`SM_CXICON`).
fn window_icon_sizes(dpi: u32) -> [u32; 2] {
    use windows_sys::Win32::UI::WindowsAndMessaging::SM_CXICON;
    let small = small_icon_px_for_dpi(dpi).unwrap_or_else(|| (16 * dpi + 48) / 96);
    let big = dpi_fns()
        .get_system_metrics_for_dpi
        // SAFETY: a plain query.
        .and_then(|f| u32::try_from(unsafe { f(SM_CXICON, dpi) }).ok())
        .filter(|&px| px > 0)
        .unwrap_or((32 * dpi + 48) / 96);
    [small, big]
}

/// The app icon at `px` px (crate::logo) as Windows takes it, made once a size and kept: windows
/// hold it until they close.
fn logo_icon(px: u32) -> Option<isize> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, LR_DEFAULTCOLOR};
    static MADE: std::sync::Mutex<Vec<(u32, isize)>> = std::sync::Mutex::new(Vec::new());
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, icon)) = made.iter().find(|m| m.0 == px) {
        return Some(*icon);
    }
    let p = crate::logo::at(px).ok()?;
    let mut png = std::io::Cursor::new(Vec::new());
    image::write_buffer_with_format(
        &mut png,
        &p.rgba,
        p.size,
        p.size,
        image::ExtendedColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .ok()?;
    let png = png.into_inner();
    let side = p.size as i32;
    // SAFETY: the bytes are a whole PNG of the size said, only read during the call.
    let icon = unsafe {
        CreateIconFromResourceEx(
            png.as_ptr(),
            png.len() as u32,
            1,
            0x0003_0000,
            side,
            side,
            LR_DEFAULTCOLOR,
        )
    } as isize;
    if icon == 0 {
        tracing::warn!("the app icon at {px} px wasn't made");
        return None;
    }
    made.push((px, icon));
    Some(icon)
}

/// Give `hwnd` the app icon in the sizes Windows draws at the window's own scale, from the
/// hand-made pictures: given one 256 px picture, Windows shrank it to the title bar's 16 to 32 px
/// blocky (#3294). Every frame function below calls it (a new scale frames the window again).
fn give_icons(hwnd: HWND) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ICON_BIG, ICON_SMALL, SendMessageW, WM_GETICON, WM_SETICON,
    };
    let [small, big] = window_icon_sizes(window_dpi(hwnd));
    for (kind, px) in [(ICON_BIG, big), (ICON_SMALL, small)] {
        let Some(icon) = logo_icon(px) else { continue };
        // SAFETY: our own window, on its thread; the icon lives as long as the program.
        unsafe {
            if SendMessageW(hwnd, WM_GETICON, kind as usize, 0) != icon {
                SendMessageW(hwnd, WM_SETICON, kind as usize, icon);
            }
        }
    }
}

/// [`give_icons`] for our window titled `title`, which no frame function frames again at a new
/// scale (the main window, the crash report's): called every frame, it only sets what changed.
pub fn keep_window_icons(title: &str) {
    if let Some(hwnd) = find_own_window(title) {
        give_icons(hwnd);
    }
}

/// Give our window titled `title` IDM's modal-dialog frame (WS_EX_DLGMODALFRAME, no sizing
/// frame: 3 px borders, 26 px caption) and resize it so the client stays `client` points, at
/// `scale` pixels per point (the display's scaling times any zoom), with the frame measured for
/// the window's own DPI. `light` dialogs get a light caption. `owned`: the main window owns it
/// (see there). `sizable`: a dialog the user resizes (Link grabber, #714) keeps the system's
/// sizing frame instead of IDM's fixed one.
/// Returns true once applied (call again each frame until it is).
pub fn dialog_frame(
    title: &str,
    client: [f32; 2],
    light: bool,
    scale: f32,
    owned: bool,
    sizable: bool,
) -> bool {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
    let Some(hwnd) = find_own_window(title) else {
        return false;
    };
    give_icons(hwnd);
    unsafe {
        // IDM's light dialogs keep a light caption even in dark mode.
        let dark: i32 = (!light).into();
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &dark as *const i32 as *const c_void,
            size_of::<i32>() as u32,
        );
        // Owned by the main window, as IDM's dialogs are: no taskbar button, kept above it. Only
        // when asked for (`owned`): Windows brings an owned window's owner forward with it each
        // time it is activated (by MDM, or by a click on it), so a dialog over another program
        // (the browser's duplicate question) brought the main window up from behind it. One on
        // its own has its own taskbar button.
        if owned && let Some(main) = find_own_window(crate::MAIN_TITLE) {
            use windows_sys::Win32::UI::WindowsAndMessaging::{GWLP_HWNDPARENT, WS_EX_APPWINDOW};
            SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, main as isize);
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & !WS_EX_APPWINDOW;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex as isize);
        }
        let (style, ex) = (
            GetWindowLongPtrW(hwnd, GWL_STYLE) as u32,
            GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32,
        );
        let (style, ex) = if sizable {
            (style | WS_THICKFRAME, ex & !WS_EX_DLGMODALFRAME)
        } else {
            (style & !WS_THICKFRAME, ex | WS_EX_DLGMODALFRAME)
        };
        SetWindowLongPtrW(hwnd, GWL_STYLE, style as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex as isize);
        size_to_client(hwnd, style, ex, client_px(client, scale));
    }
    true
}

/// A client of `client` points at `scale` pixels per point, in whole device pixels.
fn client_px(client: [f32; 2], scale: f32) -> [i32; 2] {
    [
        (client[0] * scale).round() as i32,
        (client[1] * scale).round() as i32,
    ]
}

/// Size our window `hwnd` so its client is `client` device pixels: the window its styles
/// (`style`, `ex`) put round that client at the window's own DPI, then its client measured and
/// the window made larger or smaller by what it came back short or over (#1495). A dialog is as
/// large as its fixed layout: a client a few pixels short of it showed both scroll bars over a
/// window whose content was all there, its buttons cut at the bottom. The frame of a window
/// whose title bar is ours was reckoned, not measured, on Windows 10 in 0.5.2: 2 px a side
/// counted, the system's sizing frame less 6 px drawn, which is 3 px at 125 %, 5 at 150 %.
/// Measured, the client is what was asked for, whatever puts the frame round it (a version of
/// Windows, a scale, a tool that changes the window borders). Not while minimized or maximized,
/// whose client isn't the window's own size.
///
/// # Safety
/// `hwnd` is a window of this thread.
unsafe fn size_to_client(hwnd: HWND, style: u32, ex: u32, client: [i32; 2]) {
    // SAFETY: (the caller's) `hwnd` is a window of this thread.
    unsafe { size_to_client_with_excess(hwnd, style, ex, client, [0, 0]) };
}

/// [`size_to_client`], subtracting `excess` from the initial `AdjustWindowRectExForDpi` size
/// when `WM_NCCALCSIZE` gives part of the style's frame to the client.
///
/// # Safety
/// `hwnd` is a window of this thread.
unsafe fn size_to_client_with_excess(
    hwnd: HWND,
    style: u32,
    ex: u32,
    client: [i32; 2],
    excess: [i32; 2],
) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetWindowRect, IsIconic, IsZoomed,
    };
    // SAFETY: (the caller's) our own window, on its thread; the rectangles are locals written
    // during the calls.
    unsafe {
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: client[0],
            bottom: client[1],
        };
        adjust_window_rect_for_window(hwnd, &mut rc, style, ex);
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            (rc.right - rc.left - excess[0]).max(1),
            (rc.bottom - rc.top - excess[1]).max(1),
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        if IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0 {
            return;
        }
        let (mut w, mut c): (RECT, RECT) = (zeroed(), zeroed());
        if GetWindowRect(hwnd, &mut w) == 0 || GetClientRect(hwnd, &mut c) == 0 {
            return;
        }
        let got = [c.right - c.left, c.bottom - c.top];
        let Some(outer) = outer_for_client([w.right - w.left, w.bottom - w.top], got, client)
        else {
            return;
        };
        tracing::info!(
            "window client {got:?} where {client:?} was asked for: the window made {outer:?}"
        );
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            outer[0],
            outer[1],
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// The size for a window of `outer` pixels whose client came back `got` to have the client
/// `want`: its frame kept, whatever it measures. None when the client is right already.
fn outer_for_client(outer: [i32; 2], got: [i32; 2], want: [i32; 2]) -> Option<[i32; 2]> {
    (got != want).then(|| [outer[0] + want[0] - got[0], outer[1] + want[1] - got[1]])
}

/// Hit-test results (winuser.h).
const HTCLIENT: LRESULT = 1;
const HTCAPTION: LRESULT = 2;
const HTSYSMENU: LRESULT = 3;

/// The system menu's "Hide to the notification area" (#63): a command id of ours (below
/// 0xF000, its low 4 bits clear, as WM_SYSCOMMAND wants).
const SC_HIDE_TO_TRAY: usize = 0x0E10;

/// Where a drawn title bar's parts are, in client pixels (egui publishes them each frame,
/// `set_caption_hits`): the caption strip's height, the icon (the system menu's place) and the
/// caption buttons, each [left, top, right, bottom].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CaptionHits {
    pub strip_h: i32,
    pub icon: [i32; 4],
    pub buttons: Vec<[i32; 4]>,
    /// Which of `buttons` is Maximize, answered as the system's (a resizable window, #45).
    pub max_button: Option<usize>,
}

thread_local! {
    /// Each framed window's caption parts, by HWND. Read in its subclass proc with try_borrow:
    /// WM_NCHITTEST can arrive while egui's frame holds the map (re-entered messages).
    static CAPTION_HITS: std::cell::RefCell<std::collections::HashMap<isize, CaptionHits>> =
        Default::default();
    /// Windows whose system menu's "Hide to the notification area" was chosen.
    static HIDE_ASKED: std::cell::RefCell<std::collections::HashSet<isize>> = Default::default();
}

/// Publish where window `hwnd`'s drawn title bar's parts are (client pixels), for its hit test.
pub fn set_caption_hits(hwnd: isize, hits: CaptionHits) {
    CAPTION_HITS.with(|m| {
        if let Ok(mut m) = m.try_borrow_mut() {
            m.insert(hwnd, hits);
        }
    });
}

/// The window is gone: forget its caption parts.
pub fn forget_caption(hwnd: isize) {
    CAPTION_HITS.with(|m| {
        if let Ok(mut m) = m.try_borrow_mut() {
            m.remove(&hwnd);
        }
    });
    HIDE_ASKED.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut() {
            s.remove(&hwnd);
        }
    });
    for set in [&ANIMATING, &FADING] {
        set.with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.remove(&hwnd);
            }
        });
    }
    FRAMES.with(|m| {
        if let Ok(mut m) = m.try_borrow_mut() {
            m.remove(&hwnd);
        }
    });
    FRAME_ACTIVE.with(|m| {
        if let Ok(mut m) = m.try_borrow_mut() {
            m.remove(&hwnd);
        }
    });
    REGIONS.with(|m| {
        if let Ok(mut m) = m.try_borrow_mut() {
            m.remove(&hwnd);
        }
    });
}

/// Was "Hide to the notification area" chosen in window `hwnd`'s system menu (once)?
pub fn take_hide_asked(hwnd: isize) -> bool {
    HIDE_ASKED.with(|s| s.try_borrow_mut().is_ok_and(|mut s| s.remove(&hwnd)))
}

fn inside(r: &[i32; 4], x: i32, y: i32) -> bool {
    x >= r[0] && x < r[2] && y >= r[1] && y < r[3]
}

/// The rows and columns along a resizable window's client edges that are its sizing frame
/// ([`sizable_client`]): `left`, `top`, `right` and `bottom` pixels deep in a client `width` ×
/// `height` (none: [`SizeBands::NONE`]). With desktop composition only the top band (the other
/// sides are the system's frame, which DWM keeps invisible); without it, all four.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SizeBands {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    width: i32,
    height: i32,
}

impl SizeBands {
    /// A fixed window's, or a maximized one's (its frame is beyond the screen's edge).
    const NONE: SizeBands = SizeBands {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
        width: 0,
        height: 0,
    };

    /// The bands of a client `width` × `height` whose window has the system's sizing frame
    /// `frame` (left, top, right, bottom) round it: its top (the frame's top is the client's,
    /// [`sizable_client`]), or, without composition, every side less the frame MDM draws there,
    /// `border` ([`drawn_border`]).
    fn of(frame: [i32; 4], border: [i32; 4], width: i32, height: i32, composed: bool) -> SizeBands {
        let [l, t, r, b] = frame;
        if composed {
            SizeBands {
                top: t,
                width,
                height,
                ..SizeBands::NONE
            }
        } else {
            let [bl, bt, br, bb] = border;
            let less = |n: i32, drawn: i32| (n - drawn).max(0);
            SizeBands {
                left: less(l, bl),
                top: less(t, bt),
                right: less(r, br),
                bottom: less(b, bb),
                width,
                height,
            }
        }
    }

    /// The sizing edge client point `(x, y)` is on (HTLEFT … HTBOTTOMRIGHT), if any. A corner
    /// reaches as far along its edges as the deepest band (as the system's corners do).
    fn hit(&self, x: i32, y: i32) -> Option<LRESULT> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT,
        };
        let s = self;
        let within = (0..s.width).contains(&x) || s.left == 0 && s.right == 0;
        let (on_l, on_r) = (
            within && x < s.left,
            within && s.right > 0 && x >= s.width - s.right,
        );
        let (on_t, on_b) = (
            y >= 0 && y < s.top,
            s.bottom > 0 && y >= s.height - s.bottom && y < s.height,
        );
        if !(on_l || on_r || on_t || on_b) {
            return None;
        }
        let reach = s.left.max(s.top).max(s.right).max(s.bottom);
        let across = on_t || on_b;
        let along = on_l || on_r;
        let west = on_l || across && x < reach;
        let east = on_r || across && x >= s.width - reach;
        let north = on_t || along && y < reach;
        let south = on_b || along && y >= s.height - reach;
        let hit = match (north, south, west, east) {
            (true, _, true, _) => HTTOPLEFT,
            (true, _, _, true) => HTTOPRIGHT,
            (_, true, true, _) => HTBOTTOMLEFT,
            (_, true, _, true) => HTBOTTOMRIGHT,
            (true, ..) => HTTOP,
            (_, true, ..) => HTBOTTOM,
            (_, _, true, _) => HTLEFT,
            _ => HTRIGHT,
        };
        Some(hit as LRESULT)
    }
}

/// The border drawn round a resizable window whose title bar is ours where Windows paints its
/// sizing frame itself (no desktop composition: Windows 7's Basic and Classic themes), in
/// pixels: the one line Windows 10 and 11 draw round it ([`sizable_client`]).
const PLAIN_BORDER: i32 = 1;

/// Is the desktop composed (DWM)? Always on Windows 8 and later; on Windows 7 not with its
/// Basic or Classic themes, a remote session or a virtual machine without 3D.
fn composed() -> bool {
    #[cfg(test)]
    if NO_COMPOSITION.with(|c| c.get()) {
        return false;
    }
    let mut on = 0;
    // SAFETY: a plain query into a local.
    let ok = unsafe { windows_sys::Win32::Graphics::Dwm::DwmIsCompositionEnabled(&mut on) };
    ok != 0 || on != 0
}

#[cfg(test)]
thread_local! {
    /// Tests: frame this thread's windows as without desktop composition.
    static NO_COMPOSITION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The client a resizable window framed by [`caption_less`] gets inside `window` (its rectangle)
/// from `framed`, the client its sizing frame leaves there (the system's, or the one worked out
/// for an animation): the top of the frame is the client's too, so the drawn title bar reaches
/// the window's top edge, as a title bar does (#2555). Without that, Windows 11 showed the
/// frame's top as a strip in the bar's colour above it (Windows 10 in its own title bar colour,
/// #802), 6 px at 100 % and 7 at 125 % (with Windows 11's 1 px border, the frame's 7 and 8):
/// the bar that much taller, the icon and title lower, and Windows 7's buttons, which hang from
/// the window's top, hung that far below it. Maximized, the frame is beyond the screen's edges
/// (the system's client: the work area).
///
/// Without desktop composition (`composed` false: Windows 7's Basic and Classic themes, most
/// virtual machines and many older PCs) Windows paints the sizing frame itself, and for a window
/// without a caption it paints the old flat one: a light band 7 px wide down the left, right and
/// bottom in the inactive border colour, between a white and a dark edge. The client is then the
/// whole window less the frame MDM draws round it, `border` (left, top, right, bottom: the
/// theme's rings, [`paint_frame_rings`], or [`PLAIN_BORDER`] all round until the theme's frame is
/// asked for, [`drawn_border`]), and the system's sizing frame's other bands size the window from
/// inside the client too ([`SizeBands`]).
fn sizable_client(
    window: &RECT,
    framed: RECT,
    zoomed: bool,
    composed: bool,
    border: [i32; 4],
) -> RECT {
    if zoomed {
        framed
    } else if composed {
        RECT {
            top: window.top,
            ..framed
        }
    } else {
        let [l, t, r, b] = border;
        RECT {
            left: window.left + l,
            top: window.top + t,
            right: window.right - r,
            bottom: window.bottom - b,
        }
    }
}

/// What client point `(x, y)` is: our caption buttons are the client's (egui hovers and clicks
/// them); a resizable window's sizing bands ([`SizeBands`]) size it from that edge, or its
/// corners; the icon is the system menu, the rest of the caption strip is the caption (the system
/// moves, snaps and shakes the window from it, double-clicks and right-clicks it), below it the
/// client's.
fn frame_hit(x: i32, y: i32, hits: &CaptionHits, bands: SizeBands) -> LRESULT {
    if hits.buttons.iter().any(|b| inside(b, x, y)) {
        HTCLIENT
    } else if let Some(edge) = bands.hit(x, y) {
        edge
    } else if inside(&hits.icon, x, y) {
        HTSYSMENU
    } else if y >= 0 && y < hits.strip_h {
        HTCAPTION
    } else {
        HTCLIENT
    }
}

/// The Maximize button of a resizable window whose title bar is ours: under the pointer, or
/// pressed. Windows hit-tests it as the system's (HTMAXBUTTON), so Windows 11 shows its Snap
/// Layouts over it; the clicks are then the frame's, and so is its hover, which egui can't see:
/// the title bar reads it from here ([`max_button_state`]).
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct MaxButton {
    pub hot: bool,
    pub pressed: bool,
}

thread_local! {
    static MAX_BUTTON: std::cell::RefCell<std::collections::HashMap<isize, MaxButton>> =
        Default::default();
}

/// Window `hwnd`'s Maximize button's state (see [`MaxButton`]).
pub fn max_button_state(hwnd: isize) -> MaxButton {
    MAX_BUTTON.with(|m| {
        m.try_borrow()
            .ok()
            .and_then(|m| m.get(&hwnd).copied())
            .unwrap_or_default()
    })
}

fn set_max_button(hwnd: HWND, state: MaxButton) {
    use windows_sys::Win32::Graphics::Gdi::InvalidateRect;
    let changed = MAX_BUTTON.with(|m| {
        m.try_borrow_mut()
            .is_ok_and(|mut m| m.insert(hwnd as isize, state) != Some(state))
    });
    if changed {
        // SAFETY: our own window; a repaint is asked for (winit draws a frame).
        unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
    }
}

/// Give the resizable window titled `title` its title bar drawn by us (`on`), or the system's
/// back. Returns the window when done.
pub fn drawn_frame(title: &str, on: bool) -> Option<isize> {
    let hwnd = find_own_window(title)?;
    // Without a caption style on every version, as the progress window and the dialogs (#802):
    // on Windows 10 the caption style hidden by our WM_NCCALCSIZE put the window's picture a
    // title bar lower than its input there too, a black band above the bar and every click
    // landing above what it showed (#620).
    // SAFETY: our own window, on its thread.
    unsafe {
        if on {
            caption_less(hwnd, Drawn::Sizable);
        } else {
            caption_back(hwnd);
        }
    }
    if !on {
        forget_caption(hwnd as isize);
    }
    Some(hwnd as isize)
}

/// Give our window titled `title`, whose title bar is drawn by us (winui::caption, #63), its fixed
/// frame without a caption style ([`caption_less`], #208, #620), the client staying `client`
/// points (the drawn title bar included) at `scale` pixels per point. With `hide_item` (the
/// translated "Hide to the notification area"), the system menu gets it, Alt+Space reaching it
/// from the keyboard; None takes it out. Call while the window is still hidden, and again when
/// the size, the scale or the item changes. Returns the window, once applied.
pub fn thin_frame(
    title: &str,
    client: [f32; 2],
    scale: f32,
    hide_item: Option<&str>,
) -> Option<isize> {
    thin_frame_on(find_own_window(title)? as isize, client, scale, hide_item)
}

/// [`thin_frame`] for a dialog the user resizes (Link grabber, #714): the resizable main window's
/// frame ([`Drawn::Sizable`]: the system's sizing frame round a client that draws its own title
/// bar), the client made `client` points at `scale`. Call while the window is still hidden, and
/// again when the scale changes; not when the user resized it. Returns the window, once applied.
pub fn sizable_thin_frame(title: &str, client: [f32; 2], scale: f32) -> Option<isize> {
    let hwnd = find_own_window(title)?;
    give_icons(hwnd);
    // SAFETY: our own window, on its thread.
    unsafe {
        caption_less(hwnd, Drawn::Sizable);
        let style = drawn_style(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32, Drawn::Sizable);
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let edges = drawn_frame_edges(hwnd, Drawn::Sizable);
        let excess = sizable_frame_excess(edges, edges, composed(), drawn_border(hwnd));
        size_to_client_with_excess(hwnd, style, ex, client_px(client, scale), excess);
    }
    Some(hwnd as isize)
}

/// Reapply a frame to the bound window, even when another download has the same title.
pub fn thin_frame_on(
    window: isize,
    client: [f32; 2],
    scale: f32,
    hide_item: Option<&str>,
) -> Option<isize> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, DeleteMenu, GetSystemMenu, IsWindow, MF_BYCOMMAND, MF_STRING,
    };
    let hwnd = window as HWND;
    let mut pid = 0;
    // SAFETY: queries accepting any handle; pid is a writable local.
    if unsafe { IsWindow(hwnd) } == 0
        || unsafe { GetWindowThreadProcessId(hwnd, &mut pid) } == 0
        || pid != unsafe { GetCurrentProcessId() }
    {
        return None;
    }
    give_icons(hwnd);
    // Windows 11 draws its 1 px border round a window without a caption style; Windows 10 draws
    // none, so there it has the system's own (WS_BORDER).
    let kind = if windows_11() {
        Drawn::Fixed
    } else {
        Drawn::Edged
    };
    // SAFETY: our own window, on its thread; the menu text and the rectangle are locals read
    // during the calls.
    unsafe {
        caption_less(hwnd, kind);
        let menu = GetSystemMenu(hwnd, 0);
        if !menu.is_null() {
            DeleteMenu(menu, SC_HIDE_TO_TRAY as u32, MF_BYCOMMAND);
            if let Some(text) = hide_item {
                let w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
                AppendMenuW(menu, MF_STRING, SC_HIDE_TO_TRAY, w.as_ptr());
            }
        }
        // The window is the client and the frame its styles describe round it, for its own DPI:
        // none on Windows 11, the 1 px border on Windows 10 (without the caption style a
        // minimized window has for its animation, [`animation_caption`]).
        let style = drawn_style(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32, kind);
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        size_to_client(hwnd, style, ex, client_px(client, scale));
    }
    Some(hwnd as isize)
}

/// Windows 11 (build 22000 on). Every window whose title bar is ours and that keeps its size
/// (the progress window, a style theme's dialogs) is framed without a caption style on every
/// version ([`thin_frame`]): with the caption style hidden by our WM_NCCALCSIZE, a Windows 11
/// Insider build (#208) and Windows 10 22H2 (#620) showed the window's picture where the style's
/// client would have been, a black band a title bar tall above it, every click landing above what
/// it showed. The resizable main window with a style theme is framed so too ([`drawn_frame`],
/// #802); its sizing frame's top is its client's ([`sizable_client`], #2555), so no strip of it
/// shows above its title bar. Windows 11 gives its frame the bar's colour ([`caption_colour`]);
/// Windows 10 can't (DWMWA_CAPTION_COLOR is Windows 11's).
pub(crate) fn windows_11() -> bool {
    windows_build().is_some_and(|build| build >= 22000)
}

/// Windows 10 or later (build 10240 and up): what the regular build needs (Rust's `-pc-` Windows
/// targets), so a Windows 7 copy there offers to switch to it (update.rs `offers_switch`). Read
/// from the registry, which says the truth to a program without Windows 10 in its manifest.
#[cfg_attr(not(target_vendor = "win7"), allow(dead_code))]
pub(crate) fn windows_10_or_later() -> bool {
    windows_build().is_some_and(|build| build >= 10240)
}

fn windows_build() -> Option<u32> {
    use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    static BUILD: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    *BUILD.get_or_init(|| {
        reg_string_in(
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            "CurrentBuild",
        )
        .and_then(|build| build.parse().ok())
    })
}

/// How a window whose title bar is ours is framed without a caption style ([`caption_less`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Drawn {
    /// A fixed size (the progress window, a dialog with a style theme's title bar): a plain
    /// popup, all client, as the drop target and the menus are (#210, #231). Windows 11 draws
    /// its border, over the client's edge.
    Fixed,
    /// The same with the system's 1 px border round the client (WS_BORDER): Windows 10, which
    /// draws no border round a window without a caption style (#620).
    Edged,
    /// Resizable (the main window with a style theme): a popup with the system's sizing frame,
    /// for resizing on every edge, Aero Snap and Snap Layouts, the shadow, and maximizing.
    Sizable,
}

/// The subclass of a window framed by [`caption_less`]: its id, and its data for each kind.
const DRAWN_SUBCLASS: usize = 0x1d8;

impl Drawn {
    fn data(self) -> usize {
        match self {
            Drawn::Fixed => 0,
            Drawn::Sizable => 1,
            Drawn::Edged => 2,
        }
    }

    fn of(data: usize) -> Drawn {
        match data {
            1 => Drawn::Sizable,
            2 => Drawn::Edged,
            _ => Drawn::Fixed,
        }
    }
}

/// The style of a window whose title bar is ours, framed without a caption style (#208): a
/// popup with no caption, border or dialog frame, with the system's sizing frame when it is
/// resizable; its system menu and its Minimize and Maximize kept (the taskbar's and Alt+Space's
/// commands). With a caption style hidden by our WM_NCCALCSIZE, a Windows 11 Insider build
/// (22635) placed the window's picture where the style's client would have been: a black band a
/// title bar tall across the top of the progress window, as it did with the menus (#210) and the
/// drop target (#231). Here what the styles describe is what the window is: the system's own
/// WM_NCCALCSIZE frames it, no other reading can differ.
pub(crate) fn drawn_style(style: u32, kind: Drawn) -> u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{WS_BORDER, WS_CAPTION, WS_POPUP};
    // WS_CAPTION is WS_BORDER | WS_DLGFRAME: both go, and the border comes back where wanted.
    let plain = (style & !(WS_CAPTION | WS_THICKFRAME)) | WS_POPUP;
    match kind {
        Drawn::Fixed => plain,
        Drawn::Edged => plain | WS_BORDER,
        Drawn::Sizable => plain | WS_THICKFRAME,
    }
}

/// Its extended styles: without the edges that add to a frame (IDM's dialog frame among them).
/// The rest stays: a taskbar button where it had one, never-activate in an off-screen test copy.
pub(crate) fn drawn_ex_style(ex: u32) -> u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{WS_EX_CLIENTEDGE, WS_EX_STATICEDGE};
    ex & !(WS_EX_DLGMODALFRAME | WS_EX_CLIENTEDGE | WS_EX_STATICEDGE)
}

/// Frame our window `hwnd`, whose title bar is ours, without a caption style ([`drawn_style`]).
/// Its subclass keeps the styles when winit sets its own again (on every change of its window
/// flags) and hit-tests the drawn title bar. Again on the same window: the styles applied again.
///
/// # Safety
/// `hwnd` is a window of this thread.
unsafe fn caption_less(hwnd: HWND, kind: Drawn) {
    use windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOSIZE;
    // Register before the subclass can receive the shell's first button notification.
    taskbar_button_created_message();
    // SAFETY: (the caller's) our own window; the proc lives as long as the program; the DWM
    // attribute is read from a local during the call.
    unsafe {
        // The subclass first: it keeps the styles below when winit sets its own again.
        SetWindowSubclass(hwnd, Some(caption_less_proc), DRAWN_SUBCLASS, kind.data());
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, drawn_ex_style(ex) as isize);
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        SetWindowLongPtrW(hwnd, GWL_STYLE, drawn_style(style, kind) as isize);
        // Windows 11 rounds a window with a caption style by itself, not a popup: asked for, as
        // the theme's corners say (again by [`frame_apply`] when the theme changes).
        set_corner_preference(
            hwnd,
            corner_preference(crate::chromespec::current().corners.top),
        );
        // The frame measured again (WM_NCCALCSIZE), by the system.
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// The system's title bar back on a window framed by [`caption_less`] (the main window, back to
/// a theme without a title bar of its own).
///
/// # Safety
/// `hwnd` is a window of this thread.
unsafe fn caption_back(hwnd: HWND) {
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_CAPTION_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT,
        DwmSetWindowAttribute,
    };
    use windows_sys::Win32::UI::Shell::RemoveWindowSubclass;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SWP_NOSIZE, WS_CAPTION, WS_POPUP};
    // SAFETY: (the caller's) our own window; DWM attributes read from locals during the calls.
    unsafe {
        RemoveWindowSubclass(hwnd, Some(caption_less_proc), DRAWN_SUBCLASS);
        dwm_frame_off(hwnd, false);
        // The system's frame and corners back (a region cut for the theme's corners goes).
        windows_sys::Win32::Graphics::Gdi::SetWindowRgn(hwnd, std::ptr::null_mut(), 1);
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        SetWindowLongPtrW(hwnd, GWL_STYLE, ((style & !WS_POPUP) | WS_CAPTION) as isize);
        let corner = DWMWCP_DEFAULT;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &corner as *const _ as *const c_void,
            size_of::<i32>() as u32,
        );
        let colour = DWMWA_COLOR_DEFAULT;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR as u32,
            &colour as *const u32 as *const c_void,
            size_of::<u32>() as u32,
        );
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    CAPTION_COLOUR.with(|m| {
        if let Ok(mut m) = m.try_borrow_mut() {
            m.remove(&(hwnd as isize));
        }
    });
    for set in [&ANIMATING, &FADING] {
        set.with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.remove(&(hwnd as isize));
            }
        });
    }
}

thread_local! {
    /// The windows framed by [`caption_less`] that have the caption style for the length of a
    /// minimize, maximize or restore ([`animation_caption`]), by HWND.
    static ANIMATING: std::cell::RefCell<std::collections::HashSet<isize>> = Default::default();
    /// Those of them that have it for the moment they are hidden ([`fade_caption`]).
    static FADING: std::cell::RefCell<std::collections::HashSet<isize>> = Default::default();
}

fn animating(hwnd: HWND) -> bool {
    ANIMATING.with(|s| s.try_borrow().is_ok_and(|s| s.contains(&(hwnd as isize))))
}

/// The message a window framed by [`caption_less`] posts itself when it changed size or place
/// with the caption style of its animation still on: it is taken off once the window is out of
/// the taskbar ([`animation_caption`]).
fn settled_message() -> u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW;
    static ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ID.get_or_init(|| {
        let name: Vec<u16> = "MDM.caption-less.settled\0".encode_utf16().collect();
        // SAFETY: a NUL-terminated string read during the call.
        unsafe { RegisterWindowMessageW(name.as_ptr()) }
    })
}

/// The caption style on (`on`) or off a window framed by [`caption_less`], for the length of the
/// system's minimize, maximize or restore (#874). Windows plays those animations only for a
/// window with a caption style; one without just pops in and out. The style is given as the
/// system's command starts and taken back as soon as the window is in its new state (minimized:
/// once it is back), and WM_NCCALCSIZE keeps the frame of the window without it the whole time
/// (the client filling the window inside its frame), so its picture never moves: a caption style
/// hidden for good is what put the black band above the title bar on Windows 10 (#620, #802).
///
/// # Safety
/// `hwnd` is a window of this thread framed by [`caption_less`] as `kind`.
unsafe fn animation_caption(hwnd: HWND, kind: Drawn, on: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsZoomed, SWP_NOSIZE, WS_CAPTION};
    if animating(hwnd) == on {
        return;
    }
    // First: the subclass's WM_STYLECHANGING keeps the caption style only while it is listed.
    ANIMATING.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut() {
            if on {
                s.insert(hwnd as isize);
            } else {
                s.remove(&(hwnd as isize));
            }
        }
    });
    // SAFETY: (the caller's) our own window, on its thread.
    unsafe {
        if on {
            dwm_frame_off(hwnd, true);
        }
        let style = drawn_style(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32, kind);
        let style = if on { style | WS_CAPTION } else { style };
        SetWindowLongPtrW(hwnd, GWL_STYLE, style as isize);
        // The frame measured again: the same, by our WM_NCCALCSIZE with the caption style on, by
        // the system's without it. Maximized with the caption style, the window was placed by
        // the system for a caption's frame, a pixel wider than its own on every side: put back
        // where it is maximized without it, its client the work area.
        let maximized = (!on && kind == Drawn::Sizable && IsZoomed(hwnd) != 0)
            .then(|| maximized_to_work_area(hwnd))
            .flatten();
        let (r, place) = match maximized {
            Some((r, _)) => (r, 0),
            None => (zeroed(), SWP_NOMOVE | SWP_NOSIZE),
        };
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE | place,
        );
        if !on {
            dwm_frame_off(hwnd, false);
        }
    }
}

/// A set of windows by HWND, kept by the window thread ([`ANIMATING`], [`FADING`]).
type WindowSet = std::thread::LocalKey<std::cell::RefCell<std::collections::HashSet<isize>>>;

fn fading(hwnd: HWND) -> bool {
    FADING.with(|s| s.try_borrow().is_ok_and(|s| s.contains(&(hwnd as isize))))
}

/// The caption style on (`on`) or off a window framed by [`caption_less`] for the moment it is
/// hidden (the main window or a progress window into the tray): Windows fades a window out only
/// when it has a caption style as it goes (#874). Unlike [`animation_caption`], the style alone
/// changes: nothing is measured again, so the window's frame and picture stay as they are. Not
/// while it has the caption of a minimize, nor taken off one minimized meanwhile (its restore
/// takes it off). (Shown again, a window appears at once, with Classic too: Windows fades in
/// none of MDM's windows.)
///
/// # Safety
/// `hwnd` is a window of this thread framed by [`caption_less`] as `kind`.
unsafe fn fade_caption(hwnd: HWND, kind: Drawn, on: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, WS_CAPTION};
    if on == fading(hwnd) || (on && animating(hwnd)) {
        return;
    }
    // First: the subclass's WM_STYLECHANGING keeps the caption style only while it is listed.
    let list = |set: &'static WindowSet| {
        set.with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                if on {
                    s.insert(hwnd as isize);
                } else {
                    s.remove(&(hwnd as isize));
                }
            }
        })
    };
    list(&FADING);
    // SAFETY: (the caller's) our own window, on its thread.
    unsafe {
        if !on && IsIconic(hwnd) != 0 {
            return;
        }
        list(&ANIMATING);
        if on {
            dwm_frame_off(hwnd, true);
        }
        let style = drawn_style(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32, kind);
        let style = if on { style | WS_CAPTION } else { style };
        SetWindowLongPtrW(hwnd, GWL_STYLE, style as isize);
        if !on {
            dwm_frame_off(hwnd, false);
        }
    }
}

/// DWM's own frame off (`caption`) or back on a window framed by [`caption_less`] for as long as it
/// has the caption style of an animation or a fade, on Windows 10: there DWM draws the caption
/// style's title bar over the window's for those frames, a white (or accent-coloured) band above
/// MDM's own title bar (#874). With DWM's frame off, a thin edge shows instead; the window is the
/// same before and after. Windows 11 draws no such band.
///
/// # Safety
/// `hwnd` is a window of this thread.
unsafe fn dwm_frame_off(hwnd: HWND, caption: bool) {
    use windows_sys::Win32::Graphics::Dwm::{
        DWMNCRP_DISABLED, DWMNCRP_USEWINDOWSTYLE, DWMWA_NCRENDERING_POLICY, DwmSetWindowAttribute,
    };
    if windows_11() {
        return;
    }
    let policy = if caption {
        DWMNCRP_DISABLED
    } else {
        DWMNCRP_USEWINDOWSTYLE
    };
    // SAFETY: (the caller's) our own window; the policy is read from a local during the call.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY as u32,
            &policy as *const _ as *const c_void,
            size_of::<i32>() as u32,
        );
    }
}

/// The frame (left, top, right, bottom) of a window framed by [`caption_less`] as `kind`, in its
/// own DPI's pixels, without the caption style of its animation ([`animation_caption`]).
///
/// # Safety
/// `hwnd` is a window of this thread.
unsafe fn drawn_frame_edges(hwnd: HWND, kind: Drawn) -> [i32; 4] {
    // SAFETY: (the caller's) our own window; the rectangle is a local.
    unsafe {
        let style = drawn_style(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32, kind);
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let mut f: RECT = zeroed();
        adjust_window_rect_for_window(hwnd, &mut f, style, ex);
        [-f.left, -f.top, f.right, f.bottom]
    }
}

/// What [`sizable_client`] keeps outside the client (left, top, right, bottom) of a resizable
/// window framed by [`caption_less`] whose sizing frame is `drawn_edges` and, without
/// composition, whose frame MDM draws is `border` ([`drawn_border`]: the theme's, else
/// [`PLAIN_BORDER`]), not maximized. Worked out by [`sizable_client`] itself, on a window at the
/// origin, so the least size and the first size follow whatever it gives the client, with or
/// without composition, whichever frame the theme gives (#2728).
fn sizable_kept_frame(drawn_edges: [i32; 4], composed: bool, border: [i32; 4]) -> [i32; 4] {
    // Any window larger than its frame: only the differences count.
    let window = RECT {
        left: 0,
        top: 0,
        right: 10_000,
        bottom: 10_000,
    };
    let [l, t, r, b] = drawn_edges;
    let framed = RECT {
        left: window.left + l,
        top: window.top + t,
        right: window.right - r,
        bottom: window.bottom - b,
    };
    let c = sizable_client(&window, framed, false, composed, border);
    [
        c.left - window.left,
        c.top - window.top,
        window.right - c.right,
        window.bottom - c.bottom,
    ]
}

/// How much wider and taller a window sized for `style_edges` is than what [`sizable_client`]
/// leaves outside the client ([`sizable_kept_frame`]).
fn sizable_frame_excess(
    style_edges: [i32; 4],
    drawn_edges: [i32; 4],
    composed: bool,
    border: [i32; 4],
) -> [i32; 2] {
    let [cl, ct, cr, cb] = style_edges;
    let [kl, kt, kr, kb] = sizable_kept_frame(drawn_edges, composed, border);
    [
        ((cl + cr) - (kl + kr)).max(0),
        ((ct + cb) - (kt + kb)).max(0),
    ]
}

/// Trim `excess` from a `MINMAXINFO` track size when the underlying procedure filled it in.
fn adjust_track_size(
    before: windows_sys::Win32::Foundation::POINT,
    after: windows_sys::Win32::Foundation::POINT,
    excess: [i32; 2],
) -> windows_sys::Win32::Foundation::POINT {
    if after.x != before.x || after.y != before.y {
        windows_sys::Win32::Foundation::POINT {
            x: (after.x - excess[0]).max(1),
            y: (after.y - excess[1]).max(1),
        }
    } else {
        after
    }
}

/// Frame pixels `winit` counts in `WM_GETMINMAXINFO` beyond what [`sizable_client`] keeps
/// outside the client (#2728).
///
/// # Safety
/// `hwnd` is a window of this thread.
unsafe fn sizable_track_excess(hwnd: HWND) -> [i32; 2] {
    // SAFETY: (the caller's) our own window, on its thread; `f` is a local rectangle.
    let style_edges = unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let mut f: RECT = zeroed();
        adjust_window_rect_for_window(hwnd, &mut f, style, ex);
        [-f.left, -f.top, f.right, f.bottom]
    };
    // SAFETY: (the caller's) our own window, on its thread.
    let drawn_edges = unsafe { drawn_frame_edges(hwnd, Drawn::Sizable) };
    sizable_frame_excess(style_edges, drawn_edges, composed(), drawn_border(hwnd))
}

/// Minimize our window `hwnd` as its title bar's own Minimize does: by the system's command
/// (WM_SYSCOMMAND), which a window framed by [`caption_less`] animates (#874), where winit
/// minimizes it at once.
pub fn minimize(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, SC_MINIMIZE, WM_SYSCOMMAND};
    // SAFETY: a message posted to our own window, a system command it handles.
    unsafe { PostMessageW(hwnd as HWND, WM_SYSCOMMAND, SC_MINIMIZE as WPARAM, 0) };
}

/// Maximize our window `hwnd`, or restore it when it is maximized, as its title bar's own
/// Maximize does (see [`minimize`]).
pub fn toggle_maximized(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsZoomed, PostMessageW, SC_MAXIMIZE, SC_RESTORE, WM_SYSCOMMAND,
    };
    // SAFETY: a query about our own window, and a system command posted to it.
    unsafe {
        let cmd = if IsZoomed(hwnd as HWND) != 0 {
            SC_RESTORE
        } else {
            SC_MAXIMIZE
        };
        PostMessageW(hwnd as HWND, WM_SYSCOMMAND, cmd as WPARAM, 0);
    }
}

/// Where the system's one-pixel window border lies over our window `hwnd`'s client, edge by edge
/// (left, top, right, bottom; true: that edge's outer pixel is under the border). Measured: the
/// visible bounds DWM draws the border round (DWMWA_EXTENDED_FRAME_BOUNDS) against the client.
/// Windows 11 draws a fixed window's border over all four edges, and a resizable one's over its
/// top (its sizing frame's top is the client's, [`sizable_client`]); Windows 10 the latter too.
/// Where the border is outside the client (Windows 10's dialogs, WS_BORDER; Windows 7 without
/// composition, [`PLAIN_BORDER`]), or DWM can't say, none. A drawn title bar keeps the faces of
/// its buttons clear of it (winui::caption::frame_border): Metro's Close lay under it.
pub fn border_over_client(hwnd: isize) -> [bool; 4] {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, IsIconic, IsZoomed};
    let hwnd = hwnd as HWND;
    // SAFETY: plain queries about our own window into locals.
    unsafe {
        let (mut v, mut c): (RECT, RECT) = (zeroed(), zeroed());
        let mut at = POINT { x: 0, y: 0 };
        // Maximized, a window has no border (its frame is beyond the screen's edges).
        if IsIconic(hwnd) != 0
            || IsZoomed(hwnd) != 0
            || DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                &mut v as *mut RECT as *mut c_void,
                size_of::<RECT>() as u32,
            ) != 0
            || GetClientRect(hwnd, &mut c) == 0
            || ClientToScreen(hwnd, &mut at) == 0
        {
            return [false; 4];
        }
        border_edges(
            &v,
            &RECT {
                left: at.x,
                top: at.y,
                right: at.x + c.right,
                bottom: at.y + c.bottom,
            },
        )
    }
}

/// [`border_over_client`] from the visible bounds `v` and the client `c` (both on the screen):
/// an edge of the client on the bounds' edge is under the border.
fn border_edges(v: &RECT, c: &RECT) -> [bool; 4] {
    [
        c.left <= v.left,
        c.top <= v.top,
        c.right >= v.right,
        c.bottom >= v.bottom,
    ]
}

/// What `window`'s system can do with a drawn look's frame (`crate::chromeapply`): Windows 11
/// rounds it by a preference, Windows 10 and Windows 7 with composition leave it square, and
/// Windows 7 without composition (Basic, Classic) leaves the whole frame to MDM, its corners cut
/// by a window region; DWM gives the shadow wherever it composes.
pub fn frame_capabilities(window: crate::chromeapply::Window) -> crate::chromeapply::Capabilities {
    use crate::chromeapply::{Capabilities, Shadow, Shape};
    let composed = composed();
    Capabilities {
        csd: true,
        draws_frame: composed,
        border_over_client: if window.handle != 0 && composed {
            border_over_client(window.handle)
        } else {
            [false; 4]
        },
        shape: if !composed {
            Shape::Region
        } else if windows_11() {
            Shape::Preference
        } else {
            Shape::None
        },
        shadow: if composed {
            Shadow::System
        } else {
            Shadow::None
        },
        system_resizes: true,
        double_click: crate::chromeapply::DoubleClick::Maximize,
    }
}

/// Give `window` the frame `f` asks for (`crate::chromeapply`).
pub fn frame_apply(window: crate::chromeapply::Window, f: &crate::chromeapply::FrameApply) {
    if window.handle != 0 {
        apply_frame(window.handle as HWND, f);
    }
}

thread_local! {
    /// The frame last asked for each window whose title bar is ours ([`frame_apply`]).
    static FRAMES: std::cell::RefCell<std::collections::HashMap<isize, crate::chromeapply::FrameApply>> =
        Default::default();
}

/// [`frame_apply`] on our window `hwnd`: kept for its frame's measuring and painting, and
/// carried out where it changed: Windows 11's corner preference; without composition the frame
/// measured again (its widths, [`sizable_client`]), painted again (its rings,
/// [`paint_frame_rings`]) and its corners cut again ([`cut_region`]).
fn apply_frame(hwnd: HWND, f: &crate::chromeapply::FrameApply) {
    use windows_sys::Win32::Graphics::Gdi::{RDW_FRAME, RDW_INVALIDATE, RedrawWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOSIZE;
    let Some(before) = FRAMES.with(|m| {
        m.try_borrow_mut()
            .ok()
            .map(|mut m| m.insert(hwnd as isize, f.clone()))
    }) else {
        return;
    };
    if before.as_ref() == Some(f) {
        return;
    }
    let corners_changed = before.as_ref().is_none_or(|b| b.corners != f.corners);
    if f.drawn && corners_changed && windows_11() {
        // SAFETY: our own window, on its thread.
        unsafe { set_corner_preference(hwnd, corner_preference(f.corners[0])) };
    }
    if composed() {
        return;
    }
    // SAFETY: our own window, on its thread: the system measures and paints its frame again.
    unsafe {
        if before.as_ref().is_none_or(|b| b.widths != f.widths) {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        } else {
            RedrawWindow(
                hwnd,
                std::ptr::null(),
                std::ptr::null_mut(),
                RDW_FRAME | RDW_INVALIDATE,
            );
        }
        cut_region(hwnd);
    }
}

/// The frame asked for our window `hwnd` ([`frame_apply`]), where MDM draws one round it
/// (a drawn look, without composition).
fn mdm_frame(hwnd: HWND) -> Option<crate::chromeapply::FrameApply> {
    FRAMES.with(|m| {
        m.try_borrow().ok().and_then(|m| {
            m.get(&(hwnd as isize))
                .filter(|f| f.drawn && f.widths != [0; 4])
                .cloned()
        })
    })
}

/// The frame MDM gives a resizable window round its client without composition (left, top,
/// right, bottom, in pixels): the theme's ([`frame_apply`]), else [`PLAIN_BORDER`] all round
/// (before its first frame is asked for).
fn drawn_border(hwnd: HWND) -> [i32; 4] {
    mdm_frame(hwnd).map_or([PLAIN_BORDER; 4], |f| f.widths.map(i32::from))
}

/// Windows 11's corner preference for a theme's top corners `top` (points): 0 not rounded, up
/// to 4 rounded small, 5 and up rounded (docs/themes.md). No look is a special case.
fn corner_preference(top: f32) -> i32 {
    use windows_sys::Win32::Graphics::Dwm::{DWMWCP_DONOTROUND, DWMWCP_ROUND, DWMWCP_ROUNDSMALL};
    if top <= 0.0 {
        DWMWCP_DONOTROUND
    } else if top < 5.0 {
        DWMWCP_ROUNDSMALL
    } else {
        DWMWCP_ROUND
    }
}

/// Ask DWM to round our window `hwnd`'s corners as `pref` says (Windows 11; ignored before).
///
/// # Safety
/// `hwnd` is a window of this thread.
unsafe fn set_corner_preference(hwnd: HWND, pref: i32) {
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DwmSetWindowAttribute,
    };
    // SAFETY: (the caller's) our own window; the preference is read from a local during the call.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &pref as *const i32 as *const c_void,
            size_of::<i32>() as u32,
        );
    }
}

/// A window's region's size (width, height) and its corners' radii (top, bottom), in pixels.
type RegionKey = (i32, i32, [u16; 2]);

thread_local! {
    /// Whether each window whose frame MDM paints is the active one (WM_NCACTIVATE).
    static FRAME_ACTIVE: std::cell::RefCell<std::collections::HashMap<isize, bool>> =
        Default::default();
    /// The region each window's corners were last cut by: its size and its corners' radii.
    static REGIONS: std::cell::RefCell<std::collections::HashMap<isize, RegionKey>> =
        Default::default();
}

/// Whether our window `hwnd`'s frame is painted as the active window's: as the system last said
/// (WM_NCACTIVATE), else whether it is; always in pictures of windows off the screens
/// (MDM_TEST_ACTIVE), as their title bars are.
fn frame_active(hwnd: HWND) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
    crate::test_active()
        || FRAME_ACTIVE
            .with(|m| {
                m.try_borrow()
                    .ok()
                    .and_then(|m| m.get(&(hwnd as isize)).copied())
            })
            // SAFETY: a plain query.
            .unwrap_or_else(|| unsafe { GetActiveWindow() } == hwnd)
}

/// WM_NCPAINT without desktop composition for our window `hwnd` whose frame MDM paints
/// ([`frame_apply`]): its rings, from [`crate::chromeapply::FrameApply::strips`] (the boxes every
/// system paints its frame from), in the window's DC. False when MDM paints none there.
///
/// # Safety
/// `hwnd` is our own window, on its thread.
unsafe fn paint_frame_rings(hwnd: HWND) -> bool {
    use windows_sys::Win32::Graphics::Gdi::{CreateSolidBrush, FillRect, GetWindowDC, ReleaseDC};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let Some(f) = mdm_frame(hwnd) else {
        return false;
    };
    let active = frame_active(hwnd);
    // SAFETY: (the caller's) our own window; its DC is released and each brush deleted below;
    // the rectangles are locals.
    unsafe {
        let mut window: RECT = zeroed();
        if GetWindowRect(hwnd, &mut window) == 0 {
            return false;
        }
        let dc = GetWindowDC(hwnd);
        if dc.is_null() {
            return false;
        }
        let (w, h) = (window.right - window.left, window.bottom - window.top);
        for ([left, top, right, bottom], c) in f.strips(w, h, active) {
            let brush = CreateSolidBrush(u32::from_le_bytes([c.r(), c.g(), c.b(), 0]));
            if !brush.is_null() {
                let r = RECT {
                    left,
                    top,
                    right,
                    bottom,
                };
                FillRect(dc, &r, brush);
                DeleteObject(brush as _);
            }
        }
        ReleaseDC(hwnd, dc);
    }
    true
}

/// Cut our window `hwnd`'s corners by a window region as its frame asks ([`frame_apply`]: the
/// theme's corners, without composition), along the curve its bar is painted with
/// ([`crate::pixels::corner_cuts`]); or take its region away (with composition, maximized,
/// minimized, square corners). Only when its size or its corners changed.
///
/// # Safety
/// `hwnd` is our own window, on its thread.
unsafe fn cut_region(hwnd: HWND) {
    use windows_sys::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, RGN_OR, SetWindowRgn};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsIconic, IsZoomed};
    // SAFETY: (the caller's) our own window; the regions made here are combined and deleted
    // here, the last one handed to the system (which owns it once set).
    unsafe {
        let mut window: RECT = zeroed();
        if GetWindowRect(hwnd, &mut window) == 0 {
            return;
        }
        let (w, h) = (window.right - window.left, window.bottom - window.top);
        let radii = (!composed() && IsZoomed(hwnd) == 0 && IsIconic(hwnd) == 0)
            .then(|| mdm_frame(hwnd))
            .flatten()
            .map(|f| f.corners_px())
            .filter(|r| {
                *r != [0, 0] && i32::from(r[0] + r[1]) <= h && 2 * i32::from(r[0].max(r[1])) <= w
            });
        let key = radii.map(|r| (w, h, r));
        let last = REGIONS.with(|m| {
            m.try_borrow()
                .ok()
                .and_then(|m| m.get(&(hwnd as isize)).copied())
        });
        if key == last {
            return;
        }
        REGIONS.with(|m| {
            if let Ok(mut m) = m.try_borrow_mut() {
                match key {
                    Some(k) => m.insert(hwnd as isize, k),
                    None => m.remove(&(hwnd as isize)),
                };
            }
        });
        let Some([top, bottom]) = radii else {
            SetWindowRgn(hwnd, std::ptr::null_mut(), 1);
            return;
        };
        let (top, bottom) = (
            crate::pixels::corner_cuts(top),
            crate::pixels::corner_cuts(bottom),
        );
        let rgn = CreateRectRgn(0, top.len() as i32, w, h - bottom.len() as i32);
        if rgn.is_null() {
            return;
        }
        let rows = top.iter().enumerate().map(|(y, n)| (y as i32, *n)).chain(
            bottom
                .iter()
                .enumerate()
                .map(|(y, n)| (h - 1 - y as i32, *n)),
        );
        for (y, n) in rows {
            let row = CreateRectRgn(n, y, w - n, y + 1);
            if !row.is_null() {
                CombineRgn(rgn, rgn, row, RGN_OR);
                DeleteObject(row as _);
            }
        }
        if SetWindowRgn(hwnd, rgn, 1) == 0 {
            DeleteObject(rgn as _);
        }
    }
}

thread_local! {
    /// The caption colour last given to each resizable window whose title bar is ours.
    static CAPTION_COLOUR: std::cell::RefCell<std::collections::HashMap<isize, u32>> =
        Default::default();
}

/// The main window's caption colour: the top of its drawn title bar (`rgb`), so whatever of its
/// sizing frame Windows 11 paints (in the caption colour, for a window without a caption style)
/// reads as the bar. The frame's top is the client's ([`sizable_client`]), so no strip of it
/// shows above the bar any more; Windows 10 paints in its own colour, which no app can set.
/// Cheap: DWM is asked only when it changes.
pub fn caption_colour(hwnd: isize, rgb: [u8; 3]) {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DwmSetWindowAttribute};
    if !windows_11() {
        return;
    }
    let colour = u32::from_le_bytes([rgb[0], rgb[1], rgb[2], 0]);
    let changed = CAPTION_COLOUR.with(|m| {
        m.try_borrow_mut()
            .is_ok_and(|mut m| m.insert(hwnd, colour) != Some(colour))
    });
    if changed {
        // SAFETY: our own window; the colour is read from a local during the call.
        unsafe {
            DwmSetWindowAttribute(
                hwnd as HWND,
                DWMWA_CAPTION_COLOR as u32,
                &colour as *const u32 as *const c_void,
                size_of::<u32>() as u32,
            );
        }
    }
}

/// The window menu (the system menu) of a window framed by [`caption_less`], opened at screen
/// point `(x, y)` as the system opens it from a caption: right-click on the title bar, a click on
/// its icon. Its items are enabled as the window's state allows; the command chosen is carried
/// out as the system's (WM_SYSCOMMAND). Alt+Space opens it through the system already.
fn window_menu(hwnd: HWND, x: i32, y: i32, sizable: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnableMenuItem, GetSystemMenu, IsIconic, IsZoomed, MF_BYCOMMAND, MF_ENABLED, MF_GRAYED,
        PostMessageW, SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE, SC_MOVE, SC_RESTORE, SC_SIZE,
        SetMenuDefaultItem, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_SYSCOMMAND,
        WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
    };
    // SAFETY: our own window and its system menu, on its thread.
    unsafe {
        let menu = GetSystemMenu(hwnd, 0);
        if menu.is_null() {
            return;
        }
        let (zoomed, iconic) = (IsZoomed(hwnd) != 0, IsIconic(hwnd) != 0);
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        for (cmd, on) in [
            (SC_RESTORE, zoomed || iconic),
            (SC_MOVE, !zoomed),
            (SC_SIZE, sizable && !zoomed && !iconic),
            (SC_MINIMIZE, style & WS_MINIMIZEBOX != 0 && !iconic),
            (
                SC_MAXIMIZE,
                sizable && style & WS_MAXIMIZEBOX != 0 && !zoomed,
            ),
            (SC_CLOSE, true),
        ] {
            let flag = if on { MF_ENABLED } else { MF_GRAYED };
            EnableMenuItem(menu, cmd, MF_BYCOMMAND | flag);
        }
        SetMenuDefaultItem(menu, SC_CLOSE, 0);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            x,
            y,
            0,
            hwnd,
            std::ptr::null(),
        );
        if cmd != 0 {
            PostMessageW(hwnd, WM_SYSCOMMAND, cmd as WPARAM, 0);
        }
    }
}

/// WM_NCPAINT for a resizable window framed by [`caption_less`]: the system's painting of its
/// frame (`update`: 1 for all of it, else the region to paint, in screen coordinates), clipped
/// to the frame round the client. Its top sizing band is the client's ([`sizable_client`]), and
/// the system would paint over the drawn title bar there (#2624).
///
/// # Safety
/// `hwnd` is our own window, subclassed by [`caption_less_proc`], on its thread; `update` and
/// `lparam` are the message's own.
unsafe fn paint_frame_round_client(hwnd: HWND, update: WPARAM, lparam: LPARAM) -> LRESULT {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{
        ClientToScreen, CombineRgn, CreateRectRgn, HRGN, RGN_AND, RGN_DIFF,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetWindowRect, WM_NCPAINT};
    // SAFETY: (the caller's) our own window; the regions are made, combined and deleted here,
    // the message's own region only read.
    unsafe {
        let (mut window, mut client): (RECT, RECT) = (zeroed(), zeroed());
        let mut at = POINT { x: 0, y: 0 };
        if GetWindowRect(hwnd, &mut window) == 0
            || GetClientRect(hwnd, &mut client) == 0
            || ClientToScreen(hwnd, &mut at) == 0
        {
            return DefSubclassProc(hwnd, WM_NCPAINT, update, lparam);
        }
        let frame = CreateRectRgn(window.left, window.top, window.right, window.bottom);
        let inside = CreateRectRgn(at.x, at.y, at.x + client.right, at.y + client.bottom);
        if frame.is_null() || inside.is_null() {
            for r in [frame, inside] {
                if !r.is_null() {
                    DeleteObject(r as _);
                }
            }
            return DefSubclassProc(hwnd, WM_NCPAINT, update, lparam);
        }
        if update > 1 {
            CombineRgn(frame, frame, update as HRGN, RGN_AND);
        }
        CombineRgn(frame, frame, inside, RGN_DIFF);
        let res = DefSubclassProc(hwnd, WM_NCPAINT, frame as WPARAM, lparam);
        DeleteObject(inside as _);
        DeleteObject(frame as _);
        res
    }
}

/// WM_NCPAINT for a resizable window framed by [`caption_less`] without desktop composition: its
/// frame is the [`PLAIN_BORDER`] round the client ([`sizable_client`]), painted in the window
/// frame colour, as Windows paints a dialog's thin border (the progress window's, the dialogs'
/// there: [`Drawn::Edged`]).
///
/// # Safety
/// `hwnd` is our own window, on its thread.
unsafe fn paint_plain_border(hwnd: HWND) {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{
        COLOR_WINDOWFRAME, ClientToScreen, CreateSolidBrush, FillRect, GetSysColor, GetWindowDC,
        ReleaseDC,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetWindowRect};
    // SAFETY: (the caller's) our own window; its DC is released and the brush deleted below; the
    // rectangles are locals.
    unsafe {
        let (mut window, mut client): (RECT, RECT) = (zeroed(), zeroed());
        let mut at = POINT { x: 0, y: 0 };
        if GetWindowRect(hwnd, &mut window) == 0
            || GetClientRect(hwnd, &mut client) == 0
            || ClientToScreen(hwnd, &mut at) == 0
        {
            return;
        }
        let dc = GetWindowDC(hwnd);
        if dc.is_null() {
            return;
        }
        let brush = CreateSolidBrush(GetSysColor(COLOR_WINDOWFRAME));
        if !brush.is_null() {
            // In the window DC's coordinates (its top left is the window's): the four strips
            // round the client.
            let (w, h) = (window.right - window.left, window.bottom - window.top);
            let (l, t) = (at.x - window.left, at.y - window.top);
            let (r, b) = (l + client.right, t + client.bottom);
            for strip in [
                RECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: t,
                },
                RECT {
                    left: 0,
                    top: b,
                    right: w,
                    bottom: h,
                },
                RECT {
                    left: 0,
                    top: t,
                    right: l,
                    bottom: b,
                },
                RECT {
                    left: r,
                    top: t,
                    right: w,
                    bottom: b,
                },
            ] {
                if strip.right > strip.left && strip.bottom > strip.top {
                    FillRect(dc, &strip, brush);
                }
            }
            DeleteObject(brush as _);
        }
        ReleaseDC(hwnd, dc);
    }
}

/// A window framed by [`caption_less`]: it keeps its styles, the system frames it
/// (WM_NCCALCSIZE as its styles say), and its drawn title bar is hit-tested as a caption: the
/// buttons are the client's (egui), the icon the system menu's, the rest the caption (moved,
/// snapped, shaken, double-clicked by the system). A resizable one's Maximize answers as the
/// system's (Snap Layouts) and it maximizes to the work area, as a window with a caption does.
unsafe extern "system" fn caption_less_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, GetClientRect, HTMAXBUTTON, IsIconic, IsZoomed, NCCALCSIZE_PARAMS,
        PostMessageW, SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE, SC_RESTORE, STYLESTRUCT, SWP_HIDEWINDOW,
        SendMessageW, WINDOWPOS, WM_DWMCOMPOSITIONCHANGED, WM_GETMINMAXINFO, WM_NCACTIVATE,
        WM_NCDESTROY, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE,
        WM_NCMOUSEMOVE, WM_NCPAINT, WM_NCRBUTTONUP, WM_STYLECHANGING, WM_SYSCOMMAND,
        WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, WS_CAPTION, WS_MINIMIZE,
    };
    const HT_MAX: LRESULT = HTMAXBUTTON as LRESULT;
    let kind = Drawn::of(data);
    let sizable = kind == Drawn::Sizable;
    let at = |lp: LPARAM| {
        (
            (lp & 0xffff) as i16 as i32,
            ((lp >> 16) & 0xffff) as i16 as i32,
        )
    };
    match msg {
        m if m != 0 && m == taskbar_button_created_message() => {
            // COM can dispatch this while a progress update is in flight. Record it only:
            // the next watchdog-covered taskbar step resends even an unchanged fraction.
            TASKBAR_BUTTONS.with_borrow_mut(|(generation, windows)| {
                *generation = generation.wrapping_add(1);
                windows.insert(hwnd as isize, *generation);
            });
            return 0;
        }
        WM_NCDESTROY => {
            TASKBAR_BUTTONS.with_borrow_mut(|(_, windows)| {
                windows.remove(&(hwnd as isize));
            });
            forget_caption(hwnd as isize);
        }
        WM_STYLECHANGING if lparam != 0 => {
            // SAFETY: for WM_STYLECHANGING, lParam points to the STYLESTRUCT of the change,
            // whose styleNew the window may alter (Win32 contract).
            let s = unsafe { &mut *(lparam as *mut STYLESTRUCT) };
            match wparam as i32 {
                GWL_STYLE => {
                    // The caption style stays only for the length of an animation.
                    let caption = if animating(hwnd) { WS_CAPTION } else { 0 };
                    s.styleNew = drawn_style(s.styleNew, kind) | caption;
                }
                GWL_EXSTYLE => s.styleNew = drawn_ex_style(s.styleNew),
                _ => {}
            }
            return 0;
        }
        // The frame of the window without the caption style of an animation (#874): the
        // system's for these styles, or, while it has that caption style, the same worked out
        // from them, so its picture doesn't move. A resizable one's top sizing frame is its
        // client's ([`sizable_client`], #2555). Minimized, the system's.
        // SAFETY: our own window.
        WM_NCCALCSIZE
            if lparam != 0
                && (sizable || animating(hwnd))
                && unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32 & WS_MINIMIZE == 0 =>
        {
            // SAFETY: with wParam TRUE, lParam points to NCCALCSIZE_PARAMS, whose first
            // rectangle is the window's and becomes its client's; with FALSE, to that rectangle
            // alone (Win32 contract). Read and written through the pointer only, around the
            // system's own use of it.
            unsafe {
                let r: *mut RECT = if wparam != 0 {
                    &raw mut (*(lparam as *mut NCCALCSIZE_PARAMS)).rgrc[0]
                } else {
                    lparam as *mut RECT
                };
                let window = *r;
                if animating(hwnd) {
                    let [l, t, rt, b] = drawn_frame_edges(hwnd, kind);
                    (*r).left += l;
                    (*r).top += t;
                    (*r).right -= rt;
                    (*r).bottom -= b;
                } else {
                    DefWindowProcW(hwnd, msg, wparam, lparam);
                }
                if sizable {
                    *r = sizable_client(
                        &window,
                        *r,
                        IsZoomed(hwnd) != 0,
                        composed(),
                        drawn_border(hwnd),
                    );
                }
            }
            return 0;
        }
        // The system's frame for these styles, nothing of ours or winit's: what any reading of
        // the styles finds.
        WM_NCCALCSIZE => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        // Minimize, maximize and restore (the title bar's buttons, the taskbar, Win+Up and
        // Win+Down, the window menu all send these) animated: the caption style for their
        // length (#874), taken back once the window is in its new state, or once it is back
        // when it went to the taskbar.
        WM_SYSCOMMAND
            if matches!(
                (wparam & 0xFFF0) as u32,
                SC_MINIMIZE | SC_MAXIMIZE | SC_RESTORE
            ) =>
        {
            // SAFETY: our own window, framed by caption_less as `kind`, on its thread.
            unsafe {
                animation_caption(hwnd, kind, true);
                let res = DefSubclassProc(hwnd, msg, wparam, lparam);
                if IsIconic(hwnd) == 0 {
                    animation_caption(hwnd, kind, false);
                }
                return res;
            }
        }
        // Hidden (into the tray): the caption style for that moment, so it fades out as a window
        // with a title bar does (#874), taken back once it is hidden.
        WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED if lparam != 0 => {
            // SAFETY: for both, lParam points to the WINDOWPOS of the change (Win32 contract),
            // read here.
            let flags = unsafe { (*(lparam as *const WINDOWPOS)).flags };
            if flags & SWP_HIDEWINDOW != 0 {
                // SAFETY: our own window, framed by caption_less as `kind`, on its thread.
                unsafe { fade_caption(hwnd, kind, msg == WM_WINDOWPOSCHANGING) };
            }
            if msg == WM_WINDOWPOSCHANGED && !composed() {
                // Its corners cut again for its new size, or uncut when maximized.
                // SAFETY: our own window, on its thread.
                unsafe { cut_region(hwnd) };
            }
            if msg == WM_WINDOWPOSCHANGED && animating(hwnd) {
                // As below.
                // SAFETY: a message posted to our own window.
                unsafe { PostMessageW(hwnd, settled_message(), 0, 0) };
            }
        }
        // Back from the taskbar some other way (winit restoring it, a program's ShowWindow):
        // the caption style goes as soon as the change is over.
        WM_WINDOWPOSCHANGED if animating(hwnd) => {
            // SAFETY: a message posted to our own window.
            unsafe { PostMessageW(hwnd, settled_message(), 0, 0) };
        }
        m if m == settled_message() => {
            // SAFETY: our own window, framed by caption_less as `kind`, on its thread.
            unsafe {
                if IsIconic(hwnd) == 0 {
                    animation_caption(hwnd, kind, false);
                }
            }
            return 0;
        }
        // Activation changes repaint the non-client area: with lParam -1 the system skips that.
        // Without composition MDM's frame is painted again in the colours of the new state.
        WM_NCACTIVATE => {
            FRAME_ACTIVE.with(|m| {
                if let Ok(mut m) = m.try_borrow_mut() {
                    m.insert(hwnd as isize, wparam != 0);
                }
            });
            // SAFETY: our own window, on its thread.
            unsafe {
                let res = DefSubclassProc(hwnd, msg, wparam, -1);
                if !composed() {
                    paint_frame_rings(hwnd);
                }
                return res;
            }
        }
        // The system paints a resizable window's sizing frame as its styles have it, the top
        // band too, though that band is the client's here ([`sizable_client`], #2555): wherever
        // the window's picture is drawn into its own surface (OpenGL, Mesa's llvmpipe), it
        // painted Windows' frame colour over the top rows of the drawn title bar, until the bar
        // was drawn again, and Metro's buttons, which hang from there, looked cut off (#2624).
        // Its painting is kept to the frame round the client.
        // SAFETY: our own window; for WM_NCPAINT, wParam is 1 (all of the frame) or the update
        // region in screen coordinates, which stays the system's (Win32 contract); the regions
        // made here are ours, deleted once the system has painted.
        // Without desktop composition the frame round the client is our one-pixel border
        // ([`sizable_client`]), painted here; Windows' own painting of it is the old flat frame.
        // Where MDM draws the frame (its theme's, [`frame_apply`]): its rings, round every
        // window whose title bar is ours, the dialogs' one-pixel border too (Windows paints
        // that in the window frame colour, black in Classic).
        // SAFETY: our own window, on its thread.
        WM_NCPAINT if !composed() && unsafe { paint_frame_rings(hwnd) } => return 0,
        WM_NCPAINT if sizable && !composed() => {
            // SAFETY: our own window, on its thread.
            unsafe { paint_plain_border(hwnd) };
            return 0;
        }
        WM_NCPAINT if sizable => return unsafe { paint_frame_round_client(hwnd, wparam, lparam) },
        // Composition turned on or off (Windows 7: a theme of the other kind chosen): the frame
        // measured again, as the new state has it.
        WM_DWMCOMPOSITIONCHANGED if sizable => {
            // SAFETY: our own window, on its thread.
            unsafe {
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_FRAMECHANGED
                        | SWP_NOMOVE
                        | windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOSIZE
                        | SWP_NOZORDER
                        | SWP_NOACTIVATE,
                );
            }
        }
        WM_SYSCOMMAND if (wparam & 0xFFF0) == SC_HIDE_TO_TRAY => {
            HIDE_ASKED.with(|s| {
                if let Ok(mut s) = s.try_borrow_mut() {
                    s.insert(hwnd as isize);
                }
            });
            return 0;
        }
        // The window menu from the title bar, which the system opens only from a caption.
        WM_NCRBUTTONUP if wparam as LRESULT == HTCAPTION || wparam as LRESULT == HTSYSMENU => {
            let (x, y) = at(lparam);
            window_menu(hwnd, x, y, sizable);
            return 0;
        }
        WM_NCLBUTTONDOWN if wparam as LRESULT == HTSYSMENU => {
            // Under the icon, as the system opens it from its own.
            let hits = CAPTION_HITS.with(|m| {
                m.try_borrow()
                    .ok()
                    .and_then(|m| m.get(&(hwnd as isize)).map(|h| h.icon))
            });
            let mut pt = match hits {
                Some(icon) => POINT {
                    x: icon[0],
                    y: icon[3],
                },
                None => POINT { x: 0, y: 0 },
            };
            // SAFETY: our own window; the point is a local.
            unsafe { windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut pt) };
            window_menu(hwnd, pt.x, pt.y, sizable);
            return 0;
        }
        WM_NCLBUTTONDBLCLK if wparam as LRESULT == HTSYSMENU => {
            // SAFETY: our own window, a system command it handles.
            unsafe { PostMessageW(hwnd, WM_SYSCOMMAND, SC_CLOSE as WPARAM, 0) };
            return 0;
        }
        // Maximize: pressed and released on it toggles the window (the system's own button would
        // draw itself over ours).
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if sizable && wparam as LRESULT == HT_MAX => {
            set_max_button(
                hwnd,
                MaxButton {
                    hot: true,
                    pressed: true,
                },
            );
            return 0;
        }
        WM_NCLBUTTONUP if sizable && wparam as LRESULT == HT_MAX => {
            let was = max_button_state(hwnd as isize);
            set_max_button(
                hwnd,
                MaxButton {
                    hot: true,
                    pressed: false,
                },
            );
            if was.pressed {
                // SAFETY: our own window, a system command it handles.
                let zoomed = unsafe { IsZoomed(hwnd) } != 0;
                let cmd = if zoomed { SC_RESTORE } else { SC_MAXIMIZE };
                unsafe { SendMessageW(hwnd, WM_SYSCOMMAND, cmd as WPARAM, 0) };
            }
            return 0;
        }
        WM_NCMOUSEMOVE if sizable => {
            let on = wparam as LRESULT == HT_MAX;
            let was = max_button_state(hwnd as isize);
            set_max_button(
                hwnd,
                MaxButton {
                    hot: on,
                    pressed: was.pressed && on,
                },
            );
            if on {
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE | TME_NONCLIENT,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY: a plain call with a filled struct, our own window.
                unsafe { TrackMouseEvent(&mut t) };
            }
        }
        WM_NCMOUSELEAVE if sizable => set_max_button(hwnd, MaxButton::default()),
        WM_GETMINMAXINFO if sizable && lparam != 0 => {
            // SAFETY: for WM_GETMINMAXINFO, lParam points to the MINMAXINFO to fill.
            let (before_min, before_max) = unsafe {
                let info =
                    &*(lparam as *const windows_sys::Win32::UI::WindowsAndMessaging::MINMAXINFO);
                (info.ptMinTrackSize, info.ptMaxTrackSize)
            };
            let res = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
            // SAFETY: `hwnd` is our own window on this thread.
            let excess = unsafe { sizable_track_excess(hwnd) };
            // SAFETY: for WM_GETMINMAXINFO, lParam points to the MINMAXINFO to fill.
            let info = unsafe {
                &mut *(lparam as *mut windows_sys::Win32::UI::WindowsAndMessaging::MINMAXINFO)
            };
            info.ptMinTrackSize = adjust_track_size(before_min, info.ptMinTrackSize, excess);
            info.ptMaxTrackSize = adjust_track_size(before_max, info.ptMaxTrackSize, excess);
            if let Some((r, m)) = maximized_to_work_area(hwnd) {
                info.ptMaxPosition = POINT {
                    x: r.left - m.x,
                    y: r.top - m.y,
                };
                info.ptMaxSize = POINT {
                    x: r.right - r.left,
                    y: r.bottom - r.top,
                };
            }
            return res;
        }
        _ => {}
    }
    let res = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
    if msg == WM_NCHITTEST && res == HTCLIENT {
        let (x, y) = at(lparam);
        let mut pt = POINT { x, y };
        // SAFETY: our own window; the point is a local.
        unsafe { ScreenToClient(hwnd, &mut pt) };
        // A resizable window's top sizing frame is its client's (#2555), and without desktop
        // composition every side's ([`sizable_client`]): it still sizes the window there, unless
        // maximized.
        // SAFETY: our own window; the rectangle is a local.
        let top = unsafe {
            if sizable && IsZoomed(hwnd) == 0 {
                let mut c: RECT = zeroed();
                GetClientRect(hwnd, &mut c);
                SizeBands::of(
                    drawn_frame_edges(hwnd, kind),
                    drawn_border(hwnd),
                    c.right,
                    c.bottom,
                    composed(),
                )
            } else {
                SizeBands::NONE
            }
        };
        let hit = CAPTION_HITS.with(|m| {
            m.try_borrow().ok().and_then(|m| {
                m.get(&(hwnd as isize)).map(|h| {
                    if sizable
                        && h.max_button
                            .and_then(|i| h.buttons.get(i))
                            .is_some_and(|b| inside(b, pt.x, pt.y))
                    {
                        HT_MAX
                    } else {
                        frame_hit(pt.x, pt.y, h, top)
                    }
                })
            })
        });
        return hit.unwrap_or_else(|| frame_hit(pt.x, pt.y, &CaptionHits::default(), top));
    }
    res
}

/// Where window `hwnd` is when maximized, on the screen: its monitor's work area (not over the
/// taskbar), with its sizing frame (without the caption style it has while it maximizes, #874)
/// beyond the work area's edges, as a window with a caption style is maximized (Windows maximizes
/// one without a caption over the whole monitor). And its monitor's top left, from which
/// WM_GETMINMAXINFO counts.
fn maximized_to_work_area(hwnd: HWND) -> Option<(RECT, windows_sys::Win32::Foundation::POINT)> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    // SAFETY: plain queries about our own window and its monitor, into locals.
    unsafe {
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if mon.is_null() || GetMonitorInfoW(mon, &mut mi) == 0 {
            return None;
        }
        let (w, m) = (mi.rcWork, mi.rcMonitor);
        let [l, t, r, b] = drawn_frame_edges(hwnd, Drawn::Sizable);
        Some((
            RECT {
                left: w.left - l,
                top: w.top - t,
                right: w.right + r,
                bottom: w.bottom + b,
            },
            POINT {
                x: m.left,
                y: m.top,
            },
        ))
    }
}

#[cfg(test)]
mod frame_tests {
    use super::*;

    #[test]
    fn the_drawn_title_bar_hits_as_caption_icon_and_buttons() {
        // 548 × 32 points at 1.5 px per point, 4 buttons of 46 at the end, the icon at the start.
        let h = CaptionHits {
            strip_h: 48,
            icon: [0, 0, 48, 48],
            buttons: (0..4)
                .map(|i| {
                    let x1 = 822 - i * 69;
                    [x1 - 69, 0, x1, 48]
                })
                .collect(),
            max_button: None,
        };
        let none = SizeBands::NONE;
        assert_eq!(frame_hit(10, 10, &h, none), HTSYSMENU);
        assert_eq!(frame_hit(300, 10, &h, none), HTCAPTION);
        assert_eq!(frame_hit(821, 10, &h, none), HTCLIENT);
        assert_eq!(frame_hit(822 - 4 * 69, 10, &h, none), HTCLIENT);
        assert_eq!(frame_hit(822 - 4 * 69 - 1, 10, &h, none), HTCAPTION);
        // Below the bar: the client's.
        assert_eq!(frame_hit(300, 48, &h, none), HTCLIENT);
        // Nothing published yet: everything the client's.
        assert_eq!(frame_hit(300, 10, &CaptionHits::default(), none), HTCLIENT);
        // A resizable window's top sizing frame, 10 px at 150 % (#2555): it sizes the window
        // from the top and its corners, the buttons excepted; under it, the bar as before.
        use windows_sys::Win32::UI::WindowsAndMessaging::{HTTOP, HTTOPLEFT, HTTOPRIGHT};
        let top = SizeBands::of([10, 10, 10, 10], [PLAIN_BORDER; 4], 822, 600, true);
        assert_eq!(frame_hit(300, 0, &h, top), HTTOP as LRESULT);
        assert_eq!(frame_hit(300, 9, &h, top), HTTOP as LRESULT);
        assert_eq!(frame_hit(300, 10, &h, top), HTCAPTION);
        assert_eq!(frame_hit(2, 2, &h, top), HTTOPLEFT as LRESULT);
        assert_eq!(frame_hit(20, 2, &h, top), HTTOP as LRESULT);
        assert_eq!(frame_hit(20, 12, &h, top), HTSYSMENU);
        assert_eq!(frame_hit(821, 2, &h, top), HTCLIENT);
        assert_eq!(frame_hit(822 - 4 * 69, 0, &h, top), HTCLIENT);
        assert_eq!(frame_hit(822 - 4 * 69 - 1, 0, &h, top), HTTOP as LRESULT);
        let no_buttons = CaptionHits::default();
        assert_eq!(frame_hit(815, 2, &no_buttons, top), HTTOPRIGHT as LRESULT);
        assert_eq!(frame_hit(300, 2, &no_buttons, top), HTTOP as LRESULT);
        assert_eq!(frame_hit(300, 10, &no_buttons, top), HTCLIENT);
        // Composed, the other sides are the system's frame (outside the client): nothing there.
        assert_eq!(frame_hit(2, 300, &no_buttons, top), HTCLIENT);
        assert_eq!(frame_hit(300, 598, &no_buttons, top), HTCLIENT);
    }

    /// The window border over the client's edges: where the visible bounds and the client meet.
    #[test]
    fn the_border_is_over_the_client_where_they_meet() {
        let r = |l, t, rt, b| RECT {
            left: l,
            top: t,
            right: rt,
            bottom: b,
        };
        // Windows 11's resizable window (measured: 7 px sizing frame, 1 px border outside the
        // client but at the top), its fixed dialogs (all four), Windows 10's dialogs (WS_BORDER,
        // all outside).
        let main = border_edges(
            &r(-19994, -20000, -19060, -19497),
            &r(-19993, -20000, -19061, -19498),
        );
        assert_eq!(main, [false, true, false, false]);
        let fixed = border_edges(&r(0, 0, 400, 300), &r(0, 0, 400, 300));
        assert_eq!(fixed, [true; 4]);
        let edged = border_edges(&r(0, 0, 400, 300), &r(1, 1, 399, 299));
        assert_eq!(edged, [false; 4]);
    }

    /// Without desktop composition (Windows 7 Basic and Classic) a resizable window's client is
    /// all of it but a 1 px border, and its sizing frame's bands, less that border, size it from
    /// inside the client on every side, its corners as far along as the deepest band.
    #[test]
    fn without_composition_every_side_sizes_from_the_client() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT,
        };
        let window = RECT {
            left: 100,
            top: 50,
            right: 1030,
            bottom: 600,
        };
        let framed = RECT {
            left: 108,
            top: 58,
            right: 1022,
            bottom: 592,
        };
        let c = sizable_client(&window, framed, false, false, [PLAIN_BORDER; 4]);
        assert_eq!([c.left, c.top, c.right, c.bottom], [101, 51, 1029, 599]);
        // Maximized: the system's client, as with composition.
        let c = sizable_client(&window, framed, true, false, [PLAIN_BORDER; 4]);
        assert_eq!([c.left, c.top, c.right, c.bottom], [108, 58, 1022, 592]);
        // An 8 px frame (Windows 7 at 100 %) in a 928 × 548 client: 7 px bands.
        let bands = SizeBands::of([8, 8, 8, 8], [PLAIN_BORDER; 4], 928, 548, false);
        assert_eq!(
            [bands.left, bands.top, bands.right, bands.bottom],
            [7, 7, 7, 7]
        );
        let h = CaptionHits {
            strip_h: 32,
            icon: [0, 0, 32, 32],
            buttons: vec![[882, 0, 928, 32]],
            max_button: None,
        };
        let hit = |x, y| frame_hit(x, y, &h, bands);
        let lr = |v: u32| v as LRESULT;
        assert_eq!(hit(0, 300), lr(HTLEFT));
        assert_eq!(hit(6, 300), lr(HTLEFT));
        assert_eq!(hit(7, 300), HTCLIENT);
        assert_eq!(hit(927, 300), lr(HTRIGHT));
        assert_eq!(hit(921, 300), lr(HTRIGHT));
        assert_eq!(hit(920, 300), HTCLIENT);
        assert_eq!(hit(400, 547), lr(HTBOTTOM));
        assert_eq!(hit(400, 541), lr(HTBOTTOM));
        assert_eq!(hit(400, 540), HTCLIENT);
        assert_eq!(hit(400, 0), lr(HTTOP));
        assert_eq!(hit(400, 7), HTCAPTION);
        assert_eq!(hit(0, 0), lr(HTTOPLEFT));
        assert_eq!(hit(0, 547), lr(HTBOTTOMLEFT));
        assert_eq!(hit(3, 543), lr(HTBOTTOMLEFT));
        assert_eq!(hit(927, 547), lr(HTBOTTOMRIGHT));
        // The caption buttons stay the client's, up to the window's end.
        assert_eq!(hit(927, 2), HTCLIENT);
        let none = CaptionHits::default();
        assert_eq!(frame_hit(927, 2, &none, bands), lr(HTTOPRIGHT));
        // Off the client (the 1 px border, the system's): not ours to answer.
        assert_eq!(bands.hit(928, 300), None);
        assert_eq!(bands.hit(400, 548), None);
    }

    /// Theme API step 7: without composition a theme's frame (Windows XP's, 4 px on the sides
    /// and bottom, its outer ring above the bar) is the client's edge, and the system's sizing
    /// frame's rest still sizes the window from inside the client.
    #[test]
    fn without_composition_the_theme_s_frame_rounds_the_client() {
        let window = RECT {
            left: 100,
            top: 50,
            right: 1030,
            bottom: 600,
        };
        let framed = RECT {
            left: 108,
            top: 58,
            right: 1022,
            bottom: 592,
        };
        let luna = [4, 1, 4, 4];
        let c = sizable_client(&window, framed, false, false, luna);
        assert_eq!([c.left, c.top, c.right, c.bottom], [104, 51, 1026, 596]);
        // With composition or maximized, the theme's frame isn't MDM's: as before.
        let c = sizable_client(&window, framed, false, true, luna);
        assert_eq!([c.left, c.top, c.right, c.bottom], [108, 50, 1022, 592]);
        let c = sizable_client(&window, framed, true, false, luna);
        assert_eq!([c.left, c.top, c.right, c.bottom], [108, 58, 1022, 592]);
        // The 8 px sizing frame less the drawn one: 4 px bands at the sides and bottom, 7 at
        // the top.
        let bands = SizeBands::of([8, 8, 8, 8], luna, 922, 545, false);
        assert_eq!(
            [bands.left, bands.top, bands.right, bands.bottom],
            [4, 7, 4, 4]
        );
        // A frame as wide as the sizing frame: the system's own frame sizes it, no band inside.
        let bands = SizeBands::of([8, 8, 8, 8], [8, 1, 8, 8], 914, 541, false);
        assert_eq!([bands.left, bands.right, bands.bottom], [0, 0, 0]);
    }

    /// Windows 11's corner preference follows the theme's top radius alone (points): none
    /// square, up to 4 small, 5 and up round.
    #[test]
    fn windows_11_rounds_as_the_theme_s_corners_say() {
        use windows_sys::Win32::Graphics::Dwm::{
            DWMWCP_DONOTROUND, DWMWCP_ROUND, DWMWCP_ROUNDSMALL,
        };
        for (top, want) in [
            (0.0, DWMWCP_DONOTROUND),
            (1.0, DWMWCP_ROUNDSMALL),
            (3.0, DWMWCP_ROUNDSMALL),
            (4.5, DWMWCP_ROUNDSMALL),
            (5.0, DWMWCP_ROUND),
            (8.0, DWMWCP_ROUND),
        ] {
            assert_eq!(corner_preference(top), want, "{top}");
        }
        // The presets: Windows 8's square, KDE's small, the rest round.
        use crate::palette::CaptionLook;
        for (name, look) in crate::chromespec::PRESETS {
            let want = match look {
                CaptionLook::Metro => DWMWCP_DONOTROUND,
                CaptionLook::Breeze => DWMWCP_ROUNDSMALL,
                _ => DWMWCP_ROUND,
            };
            let top = crate::chromespec::Chrome::preset(look).corners.top;
            assert_eq!(corner_preference(top), want, "{name}");
        }
    }

    /// #2555: a resizable window whose title bar is ours keeps the system's sizing frame left,
    /// right and below, its top the client's (the drawn bar at the window's top edge, as the
    /// dialogs'); maximized, the system's client (the frame beyond the screen's edges).
    #[test]
    fn a_resizable_window_s_top_frame_is_its_client() {
        let window = RECT {
            left: 100,
            top: 50,
            right: 1030,
            bottom: 600,
        };
        // The system's client for a 7 px sizing frame (100 %).
        let framed = RECT {
            left: 107,
            top: 57,
            right: 1023,
            bottom: 593,
        };
        let c = sizable_client(&window, framed, false, true, [PLAIN_BORDER; 4]);
        assert_eq!(
            [c.left, c.top, c.right, c.bottom],
            [107, 50, 1023, 593],
            "the top at the window's edge, the other sides framed"
        );
        let c = sizable_client(&window, framed, true, true, [PLAIN_BORDER; 4]);
        assert_eq!([c.left, c.top, c.right, c.bottom], [107, 57, 1023, 593]);
    }

    #[test]
    fn sizable_frame_excess_and_track_size_adjustment() {
        use windows_sys::Win32::Foundation::POINT;
        // What sizable_client keeps outside the client: the frame less its top when composed,
        // the plain border on every side without composition.
        let plain = [PLAIN_BORDER; 4];
        assert_eq!(sizable_kept_frame([7, 7, 7, 7], true, plain), [7, 0, 7, 7]);
        assert_eq!(
            sizable_kept_frame([8, 9, 10, 11], true, plain),
            [8, 0, 10, 11]
        );
        assert_eq!(sizable_kept_frame([7, 7, 7, 7], false, plain), plain);
        assert_eq!(
            sizable_frame_excess([7, 7, 7, 7], [7, 7, 7, 7], true, plain),
            [0, 7]
        );
        assert_eq!(
            sizable_frame_excess([7, 38, 7, 7], [7, 7, 7, 7], true, plain),
            [0, 38]
        );
        assert_eq!(
            sizable_frame_excess([7, 7, 7, 7], [7, 7, 7, 7], false, plain),
            [12, 12]
        );

        let before = POINT { x: 136, y: 39 };
        let unchanged = adjust_track_size(before, before, [0, 7]);
        assert_eq!(
            [unchanged.x, unchanged.y],
            [136, 39],
            "untouched track size stays unchanged"
        );
        let min_hit = adjust_track_size(before, POINT { x: 514, y: 538 }, [0, 7]);
        assert_eq!([min_hit.x, min_hit.y], [514, 531]);
        let clamped = adjust_track_size(before, POINT { x: 4, y: 5 }, [12, 12]);
        assert_eq!([clamped.x, clamped.y], [1, 1]);
    }

    /// #2728's trim with the theme's frames (theme API step 7): what is trimmed from the track
    /// sizes is the sizing frame less the frame MDM really keeps round the client, the theme's
    /// where MDM draws one, so a frame is never trimmed twice, and a frame with no excess
    /// leaves the track sizes as the window's procedure gave them.
    #[test]
    fn track_size_trim_follows_the_theme_s_frame() {
        use crate::chromeapply::{Capabilities, DoubleClick, FrameApply, Shadow, Shape};
        use windows_sys::Win32::Foundation::POINT;
        let sizing = [8, 8, 8, 8];
        let plain = [PLAIN_BORDER; 4];
        let before = POINT { x: 136, y: 39 };
        let filled = POINT { x: 516, y: 540 };

        // The default frame, without composition: all but its one pixel trimmed.
        assert_eq!(sizable_frame_excess(sizing, sizing, false, plain), [14, 14]);
        // A theme's frame as wide as the sizing frame keeps it all: nothing to trim, and the
        // track sizes stay as filled in.
        let excess = sizable_frame_excess(sizing, sizing, false, sizing);
        assert_eq!(excess, [0, 0]);
        let kept = adjust_track_size(before, filled, excess);
        assert_eq!([kept.x, kept.y], [filled.x, filled.y]);

        // Every preset's frame on Windows 7 without composition (Region, MDM's frame): kept
        // round the client as asked, only the rest of the sizing frame trimmed.
        let pal = &crate::palette::CLASSIC.light;
        let no_dwm = Capabilities {
            csd: true,
            draws_frame: false,
            border_over_client: [false; 4],
            shape: Shape::Region,
            shadow: Shadow::None,
            system_resizes: true,
            double_click: DoubleClick::Maximize,
        };
        let dwm = Capabilities {
            draws_frame: true,
            shape: Shape::Preference,
            shadow: Shadow::System,
            ..no_dwm
        };
        for (name, look) in crate::chromespec::PRESETS {
            let chrome = crate::chromespec::Chrome::preset(look);
            let f = FrameApply::new(chrome, pal, &no_dwm, 1.0, true, true);
            let border = f.widths.map(i32::from);
            assert_eq!(sizable_kept_frame(sizing, false, border), border, "{name}");
            let [l, t, r, b] = border;
            assert_eq!(
                sizable_frame_excess(sizing, sizing, false, border),
                [16 - (l + r), 16 - (t + b)],
                "{name}"
            );
            // With composition (Windows 10 and 11) the system frames the window: MDM's frame
            // has no width (drawn_border is the default), and the trim is the default frame's
            // whatever border is given, the top band alone (the Windows 10 fix).
            let f = FrameApply::new(chrome, pal, &dwm, 1.0, true, true);
            assert_eq!(f.widths, [0; 4], "{name}");
            for border in [plain, border, sizing] {
                assert_eq!(
                    sizable_frame_excess([7, 7, 7, 7], [7, 7, 7, 7], true, border),
                    [0, 7],
                    "{name} {border:?}"
                );
            }
            let trimmed = adjust_track_size(before, filled, [0, 7]);
            assert_eq!([trimmed.x, trimmed.y], [516, 533], "{name}");
        }
    }
}

#[cfg(test)]
mod caption_less_tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AdjustWindowRectEx, CreateWindowExW, DestroyWindow, DispatchMessageW, GetClientRect,
        GetWindowRect, MINMAXINFO, MSG, PM_REMOVE, PeekMessageW, SWP_NOSIZE, SendMessageW,
        WM_GETMINMAXINFO, WS_BORDER, WS_CAPTION, WS_EX_APPWINDOW, WS_POPUP,
    };

    /// The styles winit gives the progress window (a caption, a sizing frame trimmed by us, a
    /// system menu, Minimize; 0x14CE0000 less WS_VISIBLE) and the main window (Maximize too), and
    /// their extended styles (a window edge, an app window: a taskbar button).
    const WINIT_PROGRESS: u32 = 0x04CE_0000;
    const WINIT_MAIN: u32 = 0x04CF_0000;
    const WINIT_EX: u32 = 0x0004_0100;

    /// The frame (left, top, right, bottom) the styles alone put round a client: what a reader
    /// of the styles, rather than of the window's WM_NCCALCSIZE, takes for it.
    fn styles_frame(style: u32, ex: u32) -> [i32; 4] {
        let mut rc: RECT = unsafe { zeroed() };
        // SAFETY: plain computation on a local rectangle.
        unsafe { AdjustWindowRectEx(&mut rc, style, 0, ex) };
        [-rc.left, -rc.top, rc.right, rc.bottom]
    }

    #[test]
    fn a_drawn_title_bar_s_window_has_no_caption_style() {
        // The caption style the band came from (#208): 31 px above the client, by the styles.
        assert!(styles_frame(WINIT_PROGRESS, WINIT_EX)[1] > 20);
        let fixed = drawn_style(WINIT_PROGRESS, Drawn::Fixed);
        assert_eq!(fixed & WS_CAPTION, 0);
        assert_eq!(fixed & WS_THICKFRAME, 0);
        assert_ne!(fixed & WS_POPUP, 0);
        // The system menu and Minimize stay (Alt+Space, the taskbar's commands).
        assert_eq!(fixed & 0x000A_0000, 0x000A_0000);
        assert_eq!(styles_frame(fixed, drawn_ex_style(WINIT_EX)), [0, 0, 0, 0]);
        // Windows 10's (#620): the same with the system's 1 px border, the same on every side.
        let edged = drawn_style(WINIT_PROGRESS, Drawn::Edged);
        assert_eq!(edged & WS_CAPTION, WS_BORDER);
        assert_eq!(edged & WS_THICKFRAME, 0);
        assert_ne!(edged & WS_POPUP, 0);
        assert_eq!(edged & 0x000A_0000, 0x000A_0000);
        assert_eq!(styles_frame(edged, drawn_ex_style(WINIT_EX)), [1, 1, 1, 1]);
        // Resizable: the sizing frame, the same on every side (none taller at the top).
        let sizable = drawn_style(WINIT_MAIN, Drawn::Sizable);
        assert_eq!(sizable & WS_CAPTION, 0);
        assert_ne!(sizable & WS_THICKFRAME, 0);
        assert_eq!(sizable & 0x000B_0000, 0x000B_0000);
        let [l, t, r, b] = styles_frame(sizable, WINIT_EX);
        assert!(l > 0 && l == t && t == r && r == b, "{l} {t} {r} {b}");
        // Applied again (winit setting its own styles once more), nothing changes.
        assert_eq!(drawn_style(fixed, Drawn::Fixed), fixed);
        assert_eq!(drawn_style(edged, Drawn::Edged), edged);
        for kind in [Drawn::Fixed, Drawn::Edged, Drawn::Sizable] {
            assert_eq!(Drawn::of(kind.data()), kind);
        }
        assert_eq!(drawn_style(sizable, Drawn::Sizable), sizable);
        // IDM's dialog frame goes; the taskbar button stays.
        let ex = drawn_ex_style(WINIT_EX | WS_EX_DLGMODALFRAME);
        assert_eq!(ex & WS_EX_DLGMODALFRAME, 0);
        assert_ne!(ex & WS_EX_APPWINDOW, 0);
    }

    /// A real (hidden, off-screen) window with winit's styles, framed by caption_less: its client
    /// is where its styles say, it keeps its styles when they are set again (winit does on every
    /// change of its flags), its edges size it (resizable) or don't (fixed), and maximized it
    /// fills its monitor's work area, not the whole monitor.
    #[test]
    fn caption_less_frames_a_real_window_as_its_styles_say() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{HTBOTTOMRIGHT, HTLEFT, HTTOP};
        // The last without desktop composition (Windows 7 Basic and Classic): the client all of
        // the window but a 1 px border, every side's sizing band inside it.
        for (n, (style, kind, plain)) in [
            (WINIT_PROGRESS, Drawn::Fixed, false),
            (WINIT_PROGRESS, Drawn::Edged, false),
            (WINIT_MAIN, Drawn::Sizable, false),
            (WINIT_MAIN, Drawn::Sizable, true),
        ]
        .into_iter()
        .enumerate()
        {
            NO_COMPOSITION.with(|c| c.set(plain));
            let title = format!("mdm caption-less test {n} {}", std::process::id());
            let wide: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
            // A class of its own whose procedure is the system's (a STATIC control answers
            // every hit test as transparent).
            let class: Vec<u16> = "mdm-caption-less-test\0".encode_utf16().collect();
            // SAFETY: a class registered with the system's own procedure, and a hidden window
            // of it on this thread, destroyed below; the strings are NUL-terminated; plain
            // queries and messages to it.
            unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    DefWindowProcW, RegisterClassW, WNDCLASSW,
                };
                let mut wc: WNDCLASSW = zeroed();
                wc.lpfnWndProc = Some(DefWindowProcW);
                wc.lpszClassName = class.as_ptr();
                // Registered once for both windows (the second call fails: already there).
                RegisterClassW(&wc);
                let hwnd = CreateWindowExW(
                    WINIT_EX,
                    class.as_ptr(),
                    wide.as_ptr(),
                    style,
                    -20000,
                    -20000,
                    548,
                    444,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                );
                assert!(!hwnd.is_null());
                caption_less(hwnd, kind);
                let st = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
                assert_eq!(st, drawn_style(style, kind));
                // winit setting its caption style again: the subclass keeps ours.
                SetWindowLongPtrW(hwnd, GWL_STYLE, (st | WS_CAPTION) as isize);
                assert_eq!(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32, st);
                // The client is where the styles alone put it, except a resizable window's top
                // sizing frame, which is its client's (#2555): its drawn title bar at the
                // window's top edge, not under a strip of frame.
                let sizable = kind == Drawn::Sizable;
                let (mut w, mut c): (RECT, RECT) = (zeroed(), zeroed());
                GetWindowRect(hwnd, &mut w);
                GetClientRect(hwnd, &mut c);
                let mut at = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
                windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut at);
                let [sl, t, sr, sb] = styles_frame(st, ex);
                if sizable {
                    assert!(t > 0, "a sizing frame at the top by the styles: {t}");
                }
                // The client's top, from the window's, and its other sides.
                let ct = if plain {
                    PLAIN_BORDER
                } else if sizable {
                    0
                } else {
                    t
                };
                let [l, r, b] = if plain {
                    [PLAIN_BORDER; 3]
                } else {
                    [sl, sr, sb]
                };
                assert_eq!([at.x - w.left, at.y - w.top], [l, ct]);
                assert_eq!(
                    [c.right, c.bottom],
                    [w.right - w.left - l - r, w.bottom - w.top - ct - b]
                );
                // Its edges: the system's sizing edges where it is resizable, else the client's
                // (the progress window keeps its size).
                let hit = |x: i32, y: i32| {
                    SendMessageW(
                        hwnd,
                        WM_NCHITTEST,
                        0,
                        ((y as u16 as u32) << 16 | x as u16 as u32) as LPARAM,
                    )
                };
                let mid = (w.top + w.bottom) / 2;
                assert_eq!(
                    hit(w.left + 1, mid),
                    if sizable { HTLEFT as LRESULT } else { HTCLIENT }
                );
                // The top sizing frame, the client's now, still sizes it; under it, the client.
                let centre = (w.left + w.right) / 2;
                assert_eq!(
                    hit(centre, w.top + 1),
                    if sizable { HTTOP as LRESULT } else { HTCLIENT }
                );
                if sizable {
                    for y in [w.top, w.top + t - 1] {
                        assert_eq!(hit(centre, y), HTTOP as LRESULT, "{y}");
                    }
                    assert_eq!(hit(centre, w.top + t), HTCLIENT);
                }
                assert_eq!(
                    hit(w.right - 2, w.bottom - 2),
                    if sizable {
                        HTBOTTOMRIGHT as LRESULT
                    } else {
                        HTCLIENT
                    }
                );
                // Resized, the client follows as the styles say.
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    0,
                    0,
                    700,
                    500,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                GetClientRect(hwnd, &mut c);
                assert_eq!([c.right, c.bottom], [700 - l - r, 500 - ct - b]);
                // Minimizing, maximizing or restoring (#874): the caption style for the length of
                // the animation, and the window framed as without it, its client in place.
                animation_caption(hwnd, kind, true);
                let on = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
                assert_eq!(on, st | WS_CAPTION);
                // winit setting its own styles again: it stays while the animation lasts.
                SetWindowLongPtrW(hwnd, GWL_STYLE, st as isize);
                assert_eq!(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32, on);
                let framed = |hwnd| {
                    let (mut w, mut c): (RECT, RECT) = (zeroed(), zeroed());
                    GetWindowRect(hwnd, &mut w);
                    GetClientRect(hwnd, &mut c);
                    let mut at = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
                    windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut at);
                    [
                        at.x - w.left,
                        at.y - w.top,
                        w.right - w.left - c.right,
                        w.bottom - w.top - c.bottom,
                    ]
                };
                assert_eq!(framed(hwnd), [l, ct, l + r, ct + b]);
                // Maximized (asked, not done: that would show it): its monitor's work area, with
                // the caption style of the animation on as without it.
                if sizable {
                    let mut info: MINMAXINFO = zeroed();
                    SendMessageW(
                        hwnd,
                        WM_GETMINMAXINFO,
                        0,
                        &mut info as *mut MINMAXINFO as LPARAM,
                    );
                    // The work area with the sizing frame beyond its edges, from the monitor's
                    // top left.
                    use windows_sys::Win32::Graphics::Gdi::{
                        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
                    };
                    let mut mi: MONITORINFO = zeroed();
                    mi.cbSize = size_of::<MONITORINFO>() as u32;
                    GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
                    let (wa, m) = (mi.rcWork, mi.rcMonitor);
                    assert_eq!(
                        [info.ptMaxPosition.x, info.ptMaxPosition.y],
                        [wa.left - m.left - sl, wa.top - m.top - t]
                    );
                    assert_eq!(
                        [info.ptMaxSize.x, info.ptMaxSize.y],
                        [wa.right - wa.left + sl + sr, wa.bottom - wa.top + t + sb]
                    );
                }
                // Moved or sized with it on (a window back from the taskbar): it goes once the
                // window has settled, by the message the window posts itself; nothing else moves.
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    -19990,
                    -19990,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                assert_eq!(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32, on);
                assert_eq!(framed(hwnd), [l, ct, l + r, ct + b]);
                let mut msg: MSG = zeroed();
                while PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
                assert_eq!(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32, st);
                assert!(!animating(hwnd));
                assert_eq!(framed(hwnd), [l, ct, l + r, ct + b]);
                // Hidden (#874: into the tray, so Windows fades it out): the caption style from
                // the change's start, kept if winit sets its styles meanwhile, the frame
                // untouched, gone once it is hidden. Shown, or moved, nothing changes. (The
                // messages of the change, sent as the system sends them: the test window itself
                // never shows.)
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    SWP_HIDEWINDOW, SWP_SHOWWINDOW, WINDOWPOS, WM_WINDOWPOSCHANGED,
                    WM_WINDOWPOSCHANGING,
                };
                for change in [SWP_HIDEWINDOW, SWP_SHOWWINDOW, 0] {
                    let mut pos: WINDOWPOS = zeroed();
                    pos.hwnd = hwnd;
                    pos.flags = change | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
                    let lp = &mut pos as *mut WINDOWPOS as LPARAM;
                    SendMessageW(hwnd, WM_WINDOWPOSCHANGING, 0, lp);
                    let during = if change == SWP_HIDEWINDOW {
                        st | WS_CAPTION
                    } else {
                        st
                    };
                    assert_eq!(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32, during);
                    SetWindowLongPtrW(hwnd, GWL_STYLE, st as isize);
                    assert_eq!(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32, during);
                    assert_eq!(framed(hwnd), [l, ct, l + r, ct + b]);
                    SendMessageW(hwnd, WM_WINDOWPOSCHANGED, 0, lp);
                    assert_eq!(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32, st);
                    assert!(!animating(hwnd) && !fading(hwnd));
                    assert_eq!(framed(hwnd), [l, ct, l + r, ct + b]);
                }
                // Hidden while it sits minimized with the caption of its animation: it keeps
                // it (it goes once the window is back, as above).
                animation_caption(hwnd, kind, true);
                let mut pos: WINDOWPOS = zeroed();
                pos.hwnd = hwnd;
                pos.flags = SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER;
                let lp = &mut pos as *mut WINDOWPOS as LPARAM;
                SendMessageW(hwnd, WM_WINDOWPOSCHANGING, 0, lp);
                SendMessageW(hwnd, WM_WINDOWPOSCHANGED, 0, lp);
                assert_eq!(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32, st | WS_CAPTION);
                assert!(animating(hwnd));
                animation_caption(hwnd, kind, false);
                assert_eq!(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32, st);
                // Maximized (its maximized style set on the hidden window, framed again): the
                // system's frame all round, its top beyond the screen's edge with the others
                // (#2555), and no top edge of its own to size it from.
                if sizable {
                    use windows_sys::Win32::UI::WindowsAndMessaging::WS_MAXIMIZE;
                    let reframe = |hwnd| {
                        SetWindowPos(
                            hwnd,
                            std::ptr::null_mut(),
                            0,
                            0,
                            0,
                            0,
                            SWP_FRAMECHANGED
                                | SWP_NOMOVE
                                | SWP_NOSIZE
                                | SWP_NOZORDER
                                | SWP_NOACTIVATE,
                        )
                    };
                    SetWindowLongPtrW(hwnd, GWL_STYLE, (st | WS_MAXIMIZE) as isize);
                    reframe(hwnd);
                    assert_eq!(framed(hwnd), [sl, t, sl + sr, t + sb]);
                    let mut w: RECT = zeroed();
                    GetWindowRect(hwnd, &mut w);
                    assert_eq!(hit((w.left + w.right) / 2, w.top + t), HTCLIENT);
                    SetWindowLongPtrW(hwnd, GWL_STYLE, st as isize);
                    reframe(hwnd);
                    assert_eq!(framed(hwnd), [l, ct, l + r, ct + b]);
                }
                DestroyWindow(hwnd);
            }
        }
        NO_COMPOSITION.with(|c| c.set(false));
    }

    #[test]
    fn sizable_thin_frame_keeps_exact_client_height_at_min_size() {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            DefWindowProcW, RegisterClassW, WNDCLASSW,
        };

        thread_local! {
            static MIN_CLIENT: std::cell::Cell<Option<[i32; 2]>> = const { std::cell::Cell::new(None) };
        }
        struct TestGuard;
        impl Drop for TestGuard {
            fn drop(&mut self) {
                NO_COMPOSITION.with(|c| c.set(false));
                MIN_CLIENT.with(|m| m.set(None));
            }
        }
        unsafe extern "system" fn winit_like_min_track_proc(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            if msg == WM_GETMINMAXINFO
                && lparam != 0
                && let Some([mw, mh]) = MIN_CLIENT.with(|m| m.get())
            {
                // SAFETY: `lparam` points to `MINMAXINFO` (Win32 contract); `hwnd` is our test
                // window on this thread.
                unsafe {
                    DefWindowProcW(hwnd, msg, wparam, lparam);
                    let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
                    let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
                    let mut rc = RECT {
                        left: 0,
                        top: 0,
                        right: mw,
                        bottom: mh,
                    };
                    adjust_window_rect_for_window(hwnd, &mut rc, style, ex);
                    (*(lparam as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                        x: rc.right - rc.left,
                        y: rc.bottom - rc.top,
                    };
                }
                return 0;
            }
            // SAFETY: delegates unhandled messages to the system window procedure.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }

        let _guard = TestGuard;
        let class: Vec<u16> = "mdm-sizable-min-track-test\0".encode_utf16().collect();
        // SAFETY: a test class (left registered, as the other tests' are) and hidden off-screen
        // windows on this thread, destroyed before returning; `info` and the rectangles are locals.
        unsafe {
            let mut wc: WNDCLASSW = zeroed();
            wc.lpfnWndProc = Some(winit_like_min_track_proc);
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);

            for plain in [false, true] {
                NO_COMPOSITION.with(|c| c.set(plain));
                MIN_CLIENT.with(|m| m.set(None));
                let title = format!("mdm sizable min test {plain} {}", std::process::id());
                let wide: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
                let hwnd = CreateWindowExW(
                    WINIT_EX,
                    class.as_ptr(),
                    wide.as_ptr(),
                    WINIT_MAIN,
                    -20000,
                    -20000,
                    548,
                    580,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                );
                assert!(!hwnd.is_null());
                MIN_CLIENT.with(|m| m.set(Some([500, 524])));
                assert!(sizable_thin_frame(&title, [500.0, 524.0], 1.0).is_some());

                let mut c: RECT = zeroed();
                GetClientRect(hwnd, &mut c);
                assert_eq!([c.right, c.bottom], [500, 524], "plain={plain}");

                // The frame the window really keeps outside its client, as its own
                // WM_NCCALCSIZE (sizable_client) gave it: the least size is the least client
                // plus exactly that, whatever sizable_client gives the client.
                let mut w: RECT = zeroed();
                GetWindowRect(hwnd, &mut w);
                let kept = [w.right - w.left - c.right, w.bottom - w.top - c.bottom];
                let mut info: MINMAXINFO = zeroed();
                info.ptMinTrackSize = POINT { x: 136, y: 39 };
                info.ptMaxTrackSize = POINT { x: 4000, y: 3000 };
                SendMessageW(
                    hwnd,
                    WM_GETMINMAXINFO,
                    0,
                    &mut info as *mut MINMAXINFO as LPARAM,
                );
                assert_eq!(
                    [info.ptMinTrackSize.x, info.ptMinTrackSize.y],
                    [500 + kept[0], 524 + kept[1]],
                    "least size vs the frame the window keeps {kept:?} (plain={plain})"
                );
                assert_eq!(
                    [info.ptMaxTrackSize.x, info.ptMaxTrackSize.y],
                    [4000, 3000],
                    "ptMaxTrackSize untouched when base proc does not set it (plain={plain})"
                );

                // Sized far below its least size, as a drag of its edge to the end does: the
                // system holds it at the least size, and the client is the least client asked.
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    0,
                    0,
                    100,
                    100,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                let mut c: RECT = zeroed();
                GetClientRect(hwnd, &mut c);
                let mut w: RECT = zeroed();
                GetWindowRect(hwnd, &mut w);
                assert_eq!(
                    [c.right, c.bottom],
                    [500, 524],
                    "client at the least size (window {}x{}, plain={plain})",
                    w.right - w.left,
                    w.bottom - w.top
                );
                DestroyWindow(hwnd);
            }
        }
    }
}

#[cfg(test)]
mod size_to_client_tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowRect,
        NCCALCSIZE_PARAMS, RegisterClassW, WNDCLASSW, WS_BORDER, WS_POPUP,
    };

    /// The size a window must be for the client asked for: its frame added back, whatever it is.
    #[test]
    fn the_window_grows_or_shrinks_by_what_its_client_is_off() {
        // #1495: Keys at 125 % on Windows 10 in 0.5.2, a 500 × 240 px client asked for in a
        // window of 505 × 243 whose frame was 3 px a side, not 2.5: 499 × 240 came back.
        assert_eq!(
            outer_for_client([505, 243], [499, 240], [500, 240]),
            Some([506, 243])
        );
        // Over: smaller.
        assert_eq!(
            outer_for_client([512, 250], [504, 246], [500, 240]),
            Some([508, 244])
        );
        assert_eq!(outer_for_client([502, 242], [500, 240], [500, 240]), None);
        assert_eq!(client_px([400.0, 192.0], 1.25), [500, 240]);
        assert_eq!(client_px([420.0, 268.0], 1.15), [483, 308]);
    }

    /// A window procedure framing the client as Windows 10 framed a window whose title bar is
    /// ours in 0.5.2 at 125 %: 3 px left, right and bottom (the 9 px sizing frame less a fixed
    /// 6), none at the top, where its styles (a plain popup) say there is none.
    unsafe extern "system" fn three_px_frame(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_NCCALCSIZE && wparam != 0 {
            // SAFETY: with wParam TRUE, lParam points to NCCALCSIZE_PARAMS (Win32 contract).
            let r = unsafe { &mut (*(lparam as *mut NCCALCSIZE_PARAMS)).rgrc[0] };
            r.left += 3;
            r.right -= 3;
            r.bottom -= 3;
            return 0;
        }
        // SAFETY: the system's own procedure, with the message as it came.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    /// Real (hidden, off-screen) windows: one framed as its styles say has its client at once;
    /// one framed otherwise (0.5.2's frame on Windows 10 at 125 %) has it too, its window
    /// made larger by what the client came back short.
    #[test]
    fn a_window_s_client_is_what_was_asked_whatever_its_frame() {
        for (n, (proc_, style, frame)) in [
            (
                DefWindowProcW as unsafe extern "system" fn(_, _, _, _) -> _,
                WS_POPUP | WS_BORDER,
                [2, 2],
            ),
            (three_px_frame, WS_POPUP, [6, 3]),
        ]
        .into_iter()
        .enumerate()
        {
            let class: Vec<u16> = format!("mdm-size-to-client-test-{n}\0")
                .encode_utf16()
                .collect();
            // SAFETY: a class of this test's, and a hidden window of it on this thread,
            // destroyed below; the strings are NUL-terminated; plain queries to it.
            unsafe {
                let mut wc: WNDCLASSW = zeroed();
                wc.lpfnWndProc = Some(proc_);
                wc.lpszClassName = class.as_ptr();
                RegisterClassW(&wc);
                let hwnd = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    class.as_ptr(),
                    style,
                    -20000,
                    -20000,
                    300,
                    200,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                );
                assert!(!hwnd.is_null());
                size_to_client(hwnd, style, 0, [500, 240]);
                let (mut w, mut c): (RECT, RECT) = (zeroed(), zeroed());
                GetWindowRect(hwnd, &mut w);
                GetClientRect(hwnd, &mut c);
                assert_eq!([c.right, c.bottom], [500, 240], "{n}");
                assert_eq!(
                    [w.right - w.left, w.bottom - w.top],
                    [500 + frame[0], 240 + frame[1]],
                    "{n}"
                );
                DestroyWindow(hwnd);
            }
        }
    }
}

#[cfg(test)]
mod find_own_window_tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, WNDCLASSW,
    };

    /// Our windows are found by their whole title, however long (a progress window is named
    /// after its file, #540), and never by a title that only starts the same.
    #[test]
    fn a_window_is_found_by_its_whole_title_however_long() {
        let class: Vec<u16> = "mdm-find-own-window-test\0".encode_utf16().collect();
        // SAFETY: a class registered with the system's own procedure, and hidden windows of it
        // on this thread, destroyed below; the strings are NUL-terminated.
        unsafe {
            let mut wc: WNDCLASSW = zeroed();
            wc.lpfnWndProc = Some(DefWindowProcW);
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let make = |title: &str| {
                let t: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
                let h = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    t.as_ptr(),
                    0,
                    -20000,
                    -20000,
                    100,
                    100,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                );
                assert!(!h.is_null());
                h
            };
            for len in [40, 255, 256, 300, 1000] {
                let head = format!("mdm find test {} {len} ", std::process::id());
                let title = format!("{head}{}", "x".repeat(len - head.len()));
                assert_eq!(title.encode_utf16().count(), len);
                // One title longer by a unit, made first: found first, were it taken for ours.
                let longer = make(&format!("{title}x"));
                let window = make(&title);
                assert_eq!(find_own_window(&title), Some(window), "{len} units");
                DestroyWindow(window);
                assert_eq!(find_own_window(&title), None, "{len} units, gone");
                assert_eq!(find_own_window(&format!("{title}x")), Some(longer));
                DestroyWindow(longer);
            }
        }
    }

    /// #919: a window is given its title without isolates, and found by the title MDM knows it
    /// by, isolates and all.
    #[test]
    fn a_window_titled_without_isolates_is_found() {
        let title = format!(
            "71% {} {}",
            crate::i18n::isolate("mdm isolate test.zip"),
            std::process::id()
        );
        let given = crate::i18n::os_text(&title);
        assert!(
            !given
                .chars()
                .any(|c| ('\u{2066}'..='\u{2069}').contains(&c))
        );
        let window = test_window(&given);
        assert_eq!(find_own_window(&title), Some(window));
        // SAFETY: the test's own window, made on this thread.
        unsafe { DestroyWindow(window) };
    }

    /// A hidden test window of this thread titled `title`, destroyed by the caller.
    fn test_window(title: &str) -> HWND {
        let class: Vec<u16> = "mdm-find-own-window-test-2\0".encode_utf16().collect();
        let t: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
        // SAFETY: a class registered with the system's own procedure (again: a no-op), and a
        // hidden window of it on this thread; the strings are NUL-terminated.
        unsafe {
            let mut wc: WNDCLASSW = zeroed();
            wc.lpfnWndProc = Some(DefWindowProcW);
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let h = CreateWindowExW(
                0,
                class.as_ptr(),
                t.as_ptr(),
                0,
                -20000,
                -20000,
                100,
                100,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            assert!(!h.is_null());
            h
        }
    }

    /// #3294: a framed dialog has the app icon in the sizes its title bar and the taskbar draw,
    /// not one big picture for Windows to shrink; each display scale has its own.
    #[test]
    fn a_framed_dialog_has_icons_of_the_sizes_drawn() {
        use windows_sys::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetIconInfo, ICON_BIG, ICON_SMALL, ICONINFO, SendMessageW, WM_GETICON,
        };
        let title = format!("mdm icon sizes {}", std::process::id());
        let window = test_window(&title);
        assert!(dialog_frame(
            &title,
            [200.0, 100.0],
            true,
            1.0,
            false,
            false
        ));
        let dpi = window_dpi(window);
        let wide = |kind: u32| {
            // SAFETY: the test's own window and icon; the bitmaps GetIconInfo makes are freed.
            unsafe {
                let icon = SendMessageW(window, WM_GETICON, kind as usize, 0);
                let mut info: ICONINFO = zeroed();
                if icon == 0 || GetIconInfo(icon as _, &mut info) == 0 {
                    return 0;
                }
                let mut b: BITMAP = zeroed();
                GetObjectW(
                    info.hbmColor as _,
                    size_of::<BITMAP>() as i32,
                    (&raw mut b).cast(),
                );
                DeleteObject(info.hbmColor as _);
                DeleteObject(info.hbmMask as _);
                b.bmWidth as u32
            }
        };
        let got = [wide(ICON_SMALL), wide(ICON_BIG)];
        // SAFETY: the test's own window, made on this thread.
        unsafe { DestroyWindow(window) };
        assert_eq!(got, window_icon_sizes(dpi), "at {dpi} DPI");
        for (dpi, sizes) in [
            (96, [16, 32]),
            (120, [20, 40]),
            (144, [24, 48]),
            (192, [32, 64]),
        ] {
            assert_eq!(window_icon_sizes(dpi), sizes, "{dpi} DPI");
        }
    }

    /// #583: looking for our window doesn't wait for another thread of this process whose window
    /// isn't answering (busy, on a stalled disk): the titles are read without a message.
    #[test]
    fn a_busy_threads_window_does_not_hold_the_search() {
        let pid = std::process::id();
        let (made, window_made) = std::sync::mpsc::channel();
        let (release, released) = std::sync::mpsc::channel::<()>();
        let busy = std::thread::spawn(move || {
            let h = test_window(&format!("mdm busy window {pid}"));
            made.send(()).unwrap();
            // Busy: no message is taken until the test is done.
            let _ = released.recv();
            // SAFETY: the window made above, on this thread.
            unsafe { DestroyWindow(h) };
        });
        window_made.recv().unwrap();
        let (answer, answered) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = answer.send(find_own_window(&format!("mdm no such window {pid}")).is_some());
        });
        let got = answered.recv_timeout(std::time::Duration::from_secs(3));
        release.send(()).unwrap();
        busy.join().unwrap();
        assert_eq!(
            got,
            Ok(false),
            "the search waited for the busy thread's window"
        );
    }

    /// #633: DWM is asked for a window's caption once per change, not each time it's re-asserted.
    #[test]
    fn the_caption_goes_to_dwm_only_when_it_changes() {
        let title = format!("mdm caption test {}", std::process::id());
        let h = test_window(&title);
        let calls = || CAPTION_DWM_CALLS.with(|c| c.get());
        let before = calls();
        for _ in 0..50 {
            assert!(caption_dark(&title, true));
        }
        assert_eq!(calls() - before, 1, "dark, asked once");
        for _ in 0..50 {
            assert!(caption_dark(&title, false));
        }
        assert_eq!(calls() - before, 2, "light, once more");
        assert!(caption_dark(&title, true));
        assert_eq!(calls() - before, 3, "dark again");
        // SAFETY: the window made above, on this thread.
        unsafe { DestroyWindow(h) };
        assert!(!caption_dark(&title, true), "gone: not found");
        assert_eq!(calls() - before, 3);
    }
}

#[cfg(test)]
mod come_forward_tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GW_HWNDNEXT, GetClientRect, GetTopWindow,
        GetWindow, GetWindowRect, RegisterClassW, WNDCLASSW, WS_EX_TOPMOST,
    };

    /// Lifted only when it didn't get the foreground, and never a topmost one (a question, a
    /// notice) or a minimized one.
    #[test]
    fn only_a_window_left_behind_is_lifted() {
        assert!(lifted_when_shown(false, false, false));
        assert!(!lifted_when_shown(true, false, false));
        assert!(!lifted_when_shown(false, true, false));
        assert!(!lifted_when_shown(false, false, true));
    }

    /// Where `hwnd` is in the z-order of the top-level windows (0: the top).
    fn z(hwnd: HWND) -> usize {
        // SAFETY: plain queries walking the desktop's top-level windows.
        unsafe {
            let mut w = GetTopWindow(std::ptr::null_mut());
            let mut i = 0;
            while !w.is_null() && w != hwnd {
                w = GetWindow(w, GW_HWNDNEXT);
                i += 1;
            }
            assert!(!w.is_null(), "not a top-level window");
            i
        }
    }

    /// Two real (hidden, off-screen) windows with winit's styles for the progress window, one
    /// framed by caption_less as on Windows 11: each in turn goes above the other, neither stays
    /// topmost, and nothing else of it changes (styles, place, size, client: the frame #208's
    /// first part made stays as it was).
    #[test]
    fn above_others_lifts_a_real_window_and_changes_nothing_else() {
        const WINIT_PROGRESS: u32 = 0x04CE_0000;
        const WINIT_EX: u32 = 0x0004_0100;
        let class: Vec<u16> = "mdm-come-forward-test\0".encode_utf16().collect();
        // SAFETY: a class registered with the system's own procedure, and hidden windows of it on
        // this thread, destroyed below; the strings are NUL-terminated; plain queries, and
        // z-order changes of our own windows.
        unsafe {
            let mut wc: WNDCLASSW = zeroed();
            wc.lpfnWndProc = Some(DefWindowProcW);
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let make = |n: u32| {
                let title: Vec<u16> = format!("mdm come-forward test {n} {}", std::process::id())
                    .encode_utf16()
                    .chain(Some(0))
                    .collect();
                let h = CreateWindowExW(
                    WINIT_EX,
                    class.as_ptr(),
                    title.as_ptr(),
                    WINIT_PROGRESS,
                    -20000,
                    -20000,
                    548,
                    444,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                );
                assert!(!h.is_null());
                h
            };
            let (a, b) = (make(0), make(1));
            caption_less(a, Drawn::Fixed);
            let state = |h: HWND| {
                let (mut w, mut c): (RECT, RECT) = (zeroed(), zeroed());
                GetWindowRect(h, &mut w);
                GetClientRect(h, &mut c);
                (
                    GetWindowLongPtrW(h, GWL_STYLE) as u32,
                    GetWindowLongPtrW(h, GWL_EXSTYLE) as u32,
                    [w.left, w.top, w.right, w.bottom],
                    [c.right, c.bottom],
                )
            };
            for (up, other) in [(a, b), (b, a), (a, b)] {
                let before = state(up);
                above_others(up);
                assert!(z(up) < z(other), "lifted above the other window");
                let after = state(up);
                assert_eq!(after.1 & WS_EX_TOPMOST, 0, "left topmost");
                assert_eq!(before, after, "only its place in the z-order changes");
            }
            DestroyWindow(a);
            DestroyWindow(b);
        }
    }
}

#[cfg(test)]
mod main_window_tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, WNDCLASSW,
    };

    /// #337: two windows under one title, the way a failed Direct3D start leaves them. The
    /// window the app was made for is the one found, whichever is on top; and once it is gone
    /// the search by title still answers.
    #[test]
    fn the_known_window_wins_over_its_namesake() {
        let class: Vec<u16> = "mdm-main-window-test ".encode_utf16().collect();
        let name = format!("mdm main window test {}", std::process::id());
        let title: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        // SAFETY: a class registered with the system's own procedure, and hidden windows of it
        // on this thread, destroyed below; the strings are NUL-terminated.
        unsafe {
            let mut wc: WNDCLASSW = zeroed();
            wc.lpfnWndProc = Some(DefWindowProcW);
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let make = || {
                let h = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    title.as_ptr(),
                    0,
                    -20000,
                    -20000,
                    100,
                    100,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                );
                assert!(!h.is_null());
                h
            };
            let (a, b) = (make(), make());
            assert_eq!(own_window(&name, Some(a)), Some(a));
            assert_eq!(own_window(&name, Some(b)), Some(b));
            assert!(own_window(&name, None).is_some());
            DestroyWindow(b);
            assert_eq!(own_window(&name, Some(b)), Some(a), "gone: found by title");
            DestroyWindow(a);
            assert_eq!(own_window(&name, Some(a)), None);
        }
    }
}

/// The main window's "Minimize to the notification area" (#63): its minimize command (title bar,
/// system menu, taskbar) asks the app to hide it instead. The app can't see the window go
/// minimized: an idle app runs no frame while minimized, so it would never know.
struct MainMinimize {
    hwnd: isize,
    ctx: Option<egui::Context>,
    enabled: bool,
    asked: bool,
}

thread_local! {
    static MAIN_MINIMIZE: std::cell::RefCell<MainMinimize> = const {
        std::cell::RefCell::new(MainMinimize { hwnd: 0, ctx: None, enabled: false, asked: false })
    };
}

unsafe extern "system" fn main_minimize_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::WM_SYSCOMMAND;
    const SC_MINIMIZE: usize = 0xF020;
    if msg == WM_SYSCOMMAND && (wparam & 0xFFF0) == SC_MINIMIZE {
        let caught = MAIN_MINIMIZE.with(|m| {
            let Ok(mut m) = m.try_borrow_mut() else {
                return false;
            };
            if !m.enabled {
                return false;
            }
            m.asked = true;
            if let Some(ctx) = &m.ctx {
                ctx.request_repaint();
            }
            true
        });
        if caught {
            return 0;
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// Keep the main window's minimize command in step with "Minimize to the notification area"
/// (`enabled`: the option is on and a tray shows MDM's icon). Call every frame (cheap once the
/// window is found). True once after the command came: hide the window now.
pub fn main_minimize_to_tray(ctx: &egui::Context, enabled: bool) -> bool {
    MAIN_MINIMIZE.with(|m| {
        let Ok(mut m) = m.try_borrow_mut() else {
            return false;
        };
        if m.hwnd == 0
            && let Some(hwnd) = find_own_window(crate::MAIN_TITLE)
        {
            // SAFETY: our own window; the proc lives as long as the program.
            unsafe { SetWindowSubclass(hwnd, Some(main_minimize_proc), 0x7a1, 0) };
            m.hwnd = hwnd as isize;
            m.ctx = Some(ctx.clone());
        }
        m.enabled = enabled;
        std::mem::take(&mut m.asked)
    })
}

/// The highest icon id [`tray_icon_ask`] tries. tray-icon gives each icon an id of its own
/// from a counter it shares with its icon names, and doesn't say which (a program's first icon
/// has 2).
const TRAY_ICON_IDS: u32 = 16;

/// Longer than the shell takes to answer about an icon: a "no" that took this long is
/// Shell_NotifyIcon giving up on a busy Explorer, not the shell's answer.
const TRAY_SLOW: std::time::Duration = std::time::Duration::from_millis(1500);

/// What the shell said of MDM's notification-area icon ([`tray_icon_ask`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAnswer {
    /// No taskbar (no `Shell_TrayWnd` window): Explorer isn't running, or a shell without a
    /// notification area is.
    NoTaskbar,
    /// The taskbar is there but didn't answer: Windows says it stopped responding, or the
    /// question took as long as a timeout.
    Silent,
    /// The shell answered: the icon's id when it holds it (wherever it shows it), and whether it
    /// gives the icon a place on screen.
    Answered { held: Option<u32>, placed: bool },
}

/// Ask the shell about the notification-area icon of `hwnd` (the tray's own hidden window, which
/// has one icon); `known` is its id once found. Both questions wait for Explorer, for seconds when
/// it is busy (#747: 8 s), so this runs on the tray's watcher thread (tray.rs), never on the
/// window's.
///
/// - Held: an empty `NIM_MODIFY` changes nothing and succeeds only for an icon the shell has, in
///   the taskbar or among the hidden icons behind ^ (`known` first, else each id up to
///   [`TRAY_ICON_IDS`]).
/// - Placed: `Shell_NotifyIconGetRect`. Not enough on its own: Windows 10 and Windows 11 builds
///   before 26200 give an icon behind ^ no place (#750, #718, #754: 0.5.2 asked only this, and
///   left the window in the taskbar with the icon there); build 26200 gives it the place of ^.
///
/// `rect_withheld` answers "no place" without asking (MDM_TEST_TRAY_RECT=0: the reporters' case,
/// on a Windows that gives one).
pub fn tray_icon_ask(hwnd: isize, known: Option<u32>, rect_withheld: bool) -> TrayAnswer {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, IsHungAppWindow};
    let hwnd = hwnd as HWND;
    if hwnd.is_null() {
        return TrayAnswer::Answered {
            held: None,
            placed: false,
        };
    }
    let class: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
    // SAFETY: a NUL-ended class name and no title: no window is sent a message.
    let taskbar = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
    if taskbar.is_null() {
        return TrayAnswer::NoTaskbar;
    }
    // SAFETY: reads the window's state; never waits for it.
    if unsafe { IsHungAppWindow(taskbar) } != 0 {
        return TrayAnswer::Silent;
    }
    let start = std::time::Instant::now();
    let ids = || {
        known
            .into_iter()
            .chain((1..=TRAY_ICON_IDS).filter(move |id| Some(*id) != known))
    };
    let held = ids().find(|id| tray_icon_held(hwnd, *id));
    // An icon it doesn't hold is asked for its place too, under each id: should an empty
    // NIM_MODIFY fail on some Windows for an icon it has, its place still says it is there.
    let placed = !rect_withheld
        && match held {
            Some(id) => tray_icon_placed(hwnd, id),
            None => ids().any(|id| tray_icon_placed(hwnd, id)),
        };
    if held.is_none() && !placed && start.elapsed() >= TRAY_SLOW {
        return TrayAnswer::Silent;
    }
    TrayAnswer::Answered { held, placed }
}

/// Whether the shell holds icon `id` of `hwnd`: an empty `NIM_MODIFY`.
fn tray_icon_held(hwnd: HWND, id: u32) -> bool {
    use windows_sys::Win32::UI::Shell::{NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW};
    let nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: id,
        uFlags: 0,
        // SAFETY: a plain C struct; all zero is its empty value.
        ..unsafe { zeroed() }
    };
    // SAFETY: nid lives for the call; the shell only reads it.
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) != 0 }
}

/// Whether the shell gives icon `id` of `hwnd` a place on screen.
fn tray_icon_placed(hwnd: HWND, id: u32) -> bool {
    use windows_sys::Win32::UI::Shell::{NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect};
    let ident = NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: hwnd,
        uID: id,
        // SAFETY: a plain C struct; with a zero GUID the icon is named by its window and id.
        ..unsafe { zeroed() }
    };
    // SAFETY: a plain C struct, written by the call.
    let mut rect: RECT = unsafe { zeroed() };
    // SAFETY: both live for the call.
    unsafe { Shell_NotifyIconGetRect(&ident, &mut rect) >= 0 }
}

/// Set the tip of icon `id` of `hwnd` (127 characters at most, the rest cut). Waits for Explorer
/// as [`tray_icon_ask`] does, so it too runs on the tray's watcher thread. False when the shell
/// didn't take it (no such icon, or no answer).
pub fn tray_icon_tip(hwnd: isize, id: u32, tip: &str) -> bool {
    use windows_sys::Win32::UI::Shell::{NIF_TIP, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW};
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd as HWND,
        uID: id,
        uFlags: NIF_TIP,
        // SAFETY: a plain C struct; all zero is its empty value.
        ..unsafe { zeroed() }
    };
    // The last unit stays the NUL that ends it. Filled in a copy: on 32-bit Windows the struct
    // is packed, and its fields can't be borrowed in place.
    let mut text = nid.szTip;
    let room = text.len() - 1;
    for (slot, unit) in text.iter_mut().zip(tip.encode_utf16().take(room)) {
        *slot = unit;
    }
    nid.szTip = text;
    // SAFETY: nid lives for the call; the shell only reads it.
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) != 0 }
}

/// How long [`tray_icon_add`] waits for the tray's thread: longer than a busy Explorer holds it
/// (8 s in #3183), and not for ever.
const TRAY_ADD_WAIT_MS: u32 = 15_000;

/// Have the notification-area icon of `hwnd` (the tray's own hidden window) added again, as when a
/// new taskbar starts: tray-icon answers that message, `TaskbarCreated`, by taking its icon out
/// and adding it, with its picture and menu, and never adds one the shell refused by itself
/// (#3409). Only that window is told. It waits for the tray's thread, which waits for Explorer, so
/// it runs on the tray's watcher thread, as [`tray_icon_ask`] does.
pub fn tray_icon_add(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        RegisterWindowMessageW, SMTO_NORMAL, SendMessageTimeoutW,
    };
    let name: Vec<u16> = "TaskbarCreated\0".encode_utf16().collect();
    // SAFETY: a NUL-ended name; then a message without pointers to a window of this program, which
    // may be gone by now (the call then fails); no answer is read.
    unsafe {
        let created = RegisterWindowMessageW(name.as_ptr());
        if created != 0 {
            SendMessageTimeoutW(
                hwnd as HWND,
                created,
                0,
                0,
                SMTO_NORMAL,
                TRAY_ADD_WAIT_MS,
                std::ptr::null_mut(),
            );
        }
    }
}

/// The wait of a thread that keeps windows: for their messages, which it hands to them (the
/// tray's thread, `tray/beside.rs`). Holds that thread's id once it can be woken.
#[derive(Default)]
pub struct MessageTurn(std::sync::atomic::AtomicU32);

impl crate::tray::Turn for MessageTurn {
    fn begin(&self) {
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::WindowsAndMessaging::{MSG, PM_NOREMOVE, PeekMessageW};
        // SAFETY: a local for the message; looking for one gives the thread its queue, without
        // which a wake would be lost.
        unsafe {
            let mut msg: MSG = zeroed();
            PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
            self.0
                .store(GetCurrentThreadId(), std::sync::atomic::Ordering::Release);
        }
    }

    fn wait(&self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, GetMessageW, MSG, TranslateMessage,
        };
        // SAFETY: a local for the message, which goes to the window it is for, on this thread.
        unsafe {
            let mut msg: MSG = zeroed();
            if GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    fn wake(&self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_NULL};
        let thread = self.0.load(std::sync::atomic::Ordering::Acquire);
        if thread != 0 {
            // SAFETY: a message that means nothing, to a thread's queue; it fails harmlessly once
            // the thread is gone.
            unsafe { PostThreadMessageW(thread, WM_NULL, 0, 0) };
        }
    }
}

#[cfg(test)]
mod message_turn_tests {
    use super::*;
    use crate::tray::Turn;

    /// A window on the thread gets its messages while the thread waits, and a wake ends the wait
    /// whether it comes before it or during it.
    #[test]
    fn a_wake_ends_the_wait_and_a_window_gets_its_messages() {
        use std::sync::mpsc::channel;
        use std::time::Duration;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GetWindowTextLengthW, HWND_MESSAGE, SMTO_NORMAL,
            SendMessageTimeoutW, WM_SETTEXT,
        };
        let turn = std::sync::Arc::new(MessageTurn::default());
        turn.wake(); // No thread yet: nothing to wake, nothing fails.
        let (tell, told) = channel();
        let on = turn.clone();
        let thread = std::thread::spawn(move || {
            on.begin();
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            // SAFETY: a system class, a message-only window: it shows nowhere.
            let hwnd = unsafe {
                CreateWindowExW(
                    0,
                    class.as_ptr(),
                    std::ptr::null(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                )
            };
            tell.send(hwnd as isize).unwrap();
            on.wait();
            // SAFETY: this thread's own window.
            let len = unsafe { GetWindowTextLengthW(hwnd) };
            tell.send(len as isize).unwrap();
            on.wait();
            tell.send(-1).unwrap();
            // SAFETY: as above.
            unsafe { DestroyWindow(hwnd) };
        });
        let wait = Duration::from_secs(10);
        let hwnd = told.recv_timeout(wait).unwrap() as HWND;
        assert!(!hwnd.is_null());
        let text: Vec<u16> = "tray\0".encode_utf16().collect();
        // SAFETY: the text lives for the call, which waits for the window's answer.
        let answered = unsafe {
            SendMessageTimeoutW(
                hwnd,
                WM_SETTEXT,
                0,
                text.as_ptr() as LPARAM,
                SMTO_NORMAL,
                10_000,
                std::ptr::null_mut(),
            )
        };
        assert_ne!(answered, 0, "the window answered while its thread waited");
        turn.wake();
        assert_eq!(told.recv_timeout(wait), Ok(4), "the text the window got");
        turn.wake();
        assert_eq!(told.recv_timeout(wait), Ok(-1));
        thread.join().unwrap();
    }
}

/// Windows 10 1607+ HiDPI functions resolved from `user32.dll` at run time so builds start on
/// older Windows versions (such as Windows 10 1507 / build 10240) without static import errors.
#[derive(Clone, Copy)]
struct DpiFns {
    get_dpi_for_window: Option<unsafe extern "system" fn(HWND) -> u32>,
    get_dpi_for_system: Option<unsafe extern "system" fn() -> u32>,
    adjust_window_rect_ex_for_dpi: Option<
        unsafe extern "system" fn(
            *mut RECT,
            u32,
            windows_sys::core::BOOL,
            u32,
            u32,
        ) -> windows_sys::core::BOOL,
    >,
    get_system_metrics_for_dpi: Option<unsafe extern "system" fn(i32, u32) -> i32>,
}

fn dpi_fns() -> DpiFns {
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    static FNS: std::sync::OnceLock<DpiFns> = std::sync::OnceLock::new();
    *FNS.get_or_init(|| {
        let none = DpiFns {
            get_dpi_for_window: None,
            get_dpi_for_system: None,
            adjust_window_rect_ex_for_dpi: None,
            get_system_metrics_for_dpi: None,
        };
        // An off-screen test copy acting as Windows 7 (docs/windows-7.md), which has none of
        // them: the older calls for the system's DPI, the only DPI Windows 7 has.
        if crate::offscreen()
            && std::env::var_os("MDM_TEST_NO_DPI_FUNCTIONS").is_some_and(|v| v == "1")
        {
            return none;
        }
        let name: Vec<u16> = "user32.dll\0".encode_utf16().collect();
        // SAFETY: NUL-terminated System32 DLL name; module stays loaded for the process lifetime,
        // so retrieved function pointers remain valid and match user32's Win10 1607+ ABI.
        unsafe {
            let module = LoadLibraryExW(
                name.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            );
            if module.is_null() {
                return none;
            }
            macro_rules! proc {
                ($sym:literal, $ty:ty) => {
                    GetProcAddress(module, $sym.as_ptr()).map(|p| {
                        std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(p)
                    })
                };
            }
            DpiFns {
                get_dpi_for_window: proc!(
                    b"GetDpiForWindow\0",
                    unsafe extern "system" fn(HWND) -> u32
                ),
                get_dpi_for_system: proc!(b"GetDpiForSystem\0", unsafe extern "system" fn() -> u32),
                adjust_window_rect_ex_for_dpi: proc!(
                    b"AdjustWindowRectExForDpi\0",
                    unsafe extern "system" fn(
                        *mut RECT,
                        u32,
                        windows_sys::core::BOOL,
                        u32,
                        u32,
                    ) -> windows_sys::core::BOOL
                ),
                get_system_metrics_for_dpi: proc!(
                    b"GetSystemMetricsForDpi\0",
                    unsafe extern "system" fn(i32, u32) -> i32
                ),
            }
        }
    })
}

fn system_dpi_with(f: Option<unsafe extern "system" fn() -> u32>) -> u32 {
    use windows_sys::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, LOGPIXELSX, ReleaseDC};
    if let Some(get_dpi_for_system) = f {
        // SAFETY: no arguments; reads the system's DPI.
        let dpi = unsafe { get_dpi_for_system() };
        if dpi > 0 {
            return dpi;
        }
    }
    // SAFETY: desktop DC is released on the same thread after reading LOGPIXELSX.
    unsafe {
        let dc = GetDC(std::ptr::null_mut());
        if dc.is_null() {
            return 96;
        }
        let dpi = GetDeviceCaps(dc, LOGPIXELSX as i32);
        ReleaseDC(std::ptr::null_mut(), dc);
        u32::try_from(dpi).unwrap_or(96).max(96)
    }
}

/// The DPI `hwnd` is drawn at, the system's where Windows doesn't say (before Windows 10 1607).
fn window_dpi(hwnd: HWND) -> u32 {
    let fns = dpi_fns();
    fns.get_dpi_for_window
        // SAFETY: a plain query taking any handle; 0 on failure.
        .map(|f| unsafe { f(hwnd) })
        .filter(|&dpi| dpi > 0)
        .unwrap_or_else(|| system_dpi_with(fns.get_dpi_for_system))
        .max(96)
}

/// Adjusts `rect` for `hwnd`'s window styles using `AdjustWindowRectExForDpi` when present,
/// falling back to `AdjustWindowRectEx` on Windows releases prior to Windows 10 1607.
///
/// # Safety
/// `hwnd` is a valid window on this thread and `rect` is writable.
unsafe fn adjust_window_rect_for_window(hwnd: HWND, rect: &mut RECT, style: u32, ex: u32) {
    let fns = dpi_fns();
    let window_dpi = window_dpi(hwnd);
    // SAFETY: `rect` is a valid mutable local RECT.
    unsafe {
        adjust_window_rect_with(
            fns.adjust_window_rect_ex_for_dpi,
            rect,
            style,
            ex,
            window_dpi,
        );
    }
}

unsafe fn adjust_window_rect_with(
    f: Option<
        unsafe extern "system" fn(
            *mut RECT,
            u32,
            windows_sys::core::BOOL,
            u32,
            u32,
        ) -> windows_sys::core::BOOL,
    >,
    rect: &mut RECT,
    style: u32,
    ex: u32,
    dpi: u32,
) {
    use windows_sys::Win32::UI::WindowsAndMessaging::AdjustWindowRectEx;
    // SAFETY: `rect` points to a valid RECT.
    unsafe {
        if let Some(adjust) = f {
            adjust(rect, style, 0, ex, dpi);
        } else {
            AdjustWindowRectEx(rect, style, 0, ex);
        }
    }
}

/// The size the notification area draws MDM's icon at, in px, and the taskbar it draws it in (its
/// window, 0 if none): Windows' small icon size (`SM_CXSMICON`) at the taskbar's DPI (#1161). The
/// taskbar window's own DPI, not the system's: the system DPI is the main display's scale as it
/// was when the user signed in, kept until they sign out, while Explorer draws the taskbar at its
/// display's scale as soon as it changes. With no taskbar (Explorer isn't running), the system
/// DPI. Never waits: Explorer is sent no message.
pub fn tray_icon_px() -> (isize, u32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
    let fns = dpi_fns();
    let class: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
    // SAFETY: a NUL-ended class name and no title: no window is sent a message.
    let taskbar = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
    let mut dpi = 0;
    if !taskbar.is_null()
        && let Some(get_dpi_for_window) = fns.get_dpi_for_window
    {
        // SAFETY: reads a window's DPI, as its own awareness of DPI has it (Explorer's: its
        // display's); 0 for a window gone since.
        dpi = unsafe { get_dpi_for_window(taskbar) };
    }
    if dpi == 0 {
        dpi = system_dpi_with(fns.get_dpi_for_system);
    }
    let px = small_icon_px_for_dpi(dpi)
        .unwrap_or_else(|| crate::tray::small_icon_px(dpi))
        .clamp(16, 256);
    (taskbar as isize, px)
}

fn small_icon_px_with(
    f: Option<unsafe extern "system" fn(i32, u32) -> i32>,
    dpi: u32,
) -> Option<u32> {
    use windows_sys::Win32::UI::WindowsAndMessaging::SM_CXSMICON;
    let get_metrics = f?;
    // SAFETY: a plain query.
    let px = unsafe { get_metrics(SM_CXSMICON, dpi) };
    u32::try_from(px).ok().filter(|&px| px > 0)
}

/// Windows' small icon size at `dpi` (`GetSystemMetricsForDpi(SM_CXSMICON)`), if it says.
pub fn small_icon_px_for_dpi(dpi: u32) -> Option<u32> {
    small_icon_px_with(dpi_fns().get_system_metrics_for_dpi, dpi)
}

#[cfg(test)]
mod dpi_import_tests {
    /// Checks whether `symbol` appears in the current executable's PE import table.
    fn current_exe_imports_symbol(target: &[u8]) -> bool {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        // SAFETY: reads this module's PE headers and import directory within `SizeOfImage` bounds.
        unsafe {
            let base = GetModuleHandleW(std::ptr::null()) as *const u8;
            if base.is_null() {
                return false;
            }
            let u16_at = |off: usize| std::ptr::read_unaligned(base.add(off) as *const u16);
            let u32_at = |off: usize| std::ptr::read_unaligned(base.add(off) as *const u32);
            if u16_at(0) != 0x5A4D {
                return false;
            }
            let nt = u32_at(0x3C) as usize;
            if nt + 24 > 0x1000 || u32_at(nt) != 0x4550 {
                return false;
            }
            let optional = nt + 4 + 20;
            let size_of_image = u32_at(optional + 56) as usize;
            let dirs = match u16_at(optional) {
                0x10B => optional + 96,
                0x20B => optional + 112,
                _ => return false,
            };
            let imports = u32_at(dirs + 8) as usize;
            if imports == 0 || imports >= size_of_image {
                return false;
            }
            let ptr = std::mem::size_of::<usize>();
            let ordinal_flag: usize = 1 << (ptr * 8 - 1);
            let mut d = imports;
            while d + 20 <= size_of_image {
                let (ilt, dll, iat) = (u32_at(d) as usize, u32_at(d + 12), u32_at(d + 16));
                if dll == 0 && iat == 0 {
                    break;
                }
                d += 20;
                let table = if ilt != 0 { ilt } else { iat as usize };
                if table == 0 {
                    continue;
                }
                let mut i = 0;
                while table + i * ptr + ptr <= size_of_image {
                    let entry = std::ptr::read_unaligned(base.add(table + i * ptr) as *const usize);
                    i += 1;
                    if entry == 0 {
                        break;
                    }
                    if entry & ordinal_flag != 0 || entry + 2 >= size_of_image {
                        continue;
                    }
                    let name = std::ffi::CStr::from_ptr(base.add(entry + 2).cast());
                    if name.to_bytes() == target {
                        return true;
                    }
                }
            }
            false
        }
    }

    #[test]
    fn no_static_win10_1607_dpi_imports() {
        for sym in [
            b"GetDpiForWindow".as_slice(),
            b"GetDpiForSystem".as_slice(),
            b"AdjustWindowRectExForDpi".as_slice(),
            b"GetSystemMetricsForDpi".as_slice(),
        ] {
            assert!(
                !current_exe_imports_symbol(sym),
                "unexpected static import of {} (breaks Windows 10 1507)",
                String::from_utf8_lossy(sym)
            );
        }
    }

    #[test]
    fn runtime_dpi_fallbacks_behave_without_1607_apis() {
        use super::*;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            AdjustWindowRectEx, WS_OVERLAPPEDWINDOW,
        };
        assert!(system_dpi_with(None) >= 96);
        assert_eq!(small_icon_px_with(None, 96), None);

        let mut actual = RECT {
            left: 0,
            top: 0,
            right: 200,
            bottom: 100,
        };
        let mut expected = actual;
        // SAFETY: local writable RECT structs.
        unsafe {
            adjust_window_rect_with(None, &mut actual, WS_OVERLAPPEDWINDOW, 0, 96);
            AdjustWindowRectEx(&mut expected, WS_OVERLAPPEDWINDOW, 0, 0);
        }
        assert_eq!(
            [actual.left, actual.top, actual.right, actual.bottom],
            [expected.left, expected.top, expected.right, expected.bottom]
        );

        // Runtime lookup resolves cleanly and matches GDI/AdjustWindowRectEx on supported hosts.
        let fns = dpi_fns();
        assert!(system_dpi_with(fns.get_dpi_for_system) >= 96);
    }
}

/// A message box with an error's icon and an OK button, for what MDM must say without a window
/// of its own (no way of drawing one started). Returns when it is closed.
pub fn message_box(title: &str, text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let (title, text) = (wide(title), wide(text));
    // SAFETY: NUL-terminated texts that outlive the call; no owner window.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

/// A system message box with Yes and No (no owner window): true for Yes. For a question MDM asks
/// when it can't draw a window of its own (Windows 7 without OpenGL 2.1, #2651). Used by Windows 7's
/// build (no `gpu`); compiled everywhere.
#[cfg_attr(gpu, allow(dead_code))]
pub fn ask_yes_no(title: &str, text: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IDYES, MB_ICONQUESTION, MB_YESNO, MessageBoxW,
    };
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let (title, text) = (wide(title), wide(text));
    // SAFETY: NUL-terminated texts that outlive the call; no owner window.
    let answer = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONQUESTION,
        )
    };
    answer == IDYES
}

/// Windows' own progress window (the shell's IProgressDialog: a title, two lines, a progress bar
/// and Cancel, drawn and run by the shell on a thread of its own), for a download MDM makes when
/// it can't draw a window of its own (Windows 7 without OpenGL 2.1: Mesa's llvmpipe, #2651).
/// Closed when dropped. Used by Windows 7's build (no `gpu`); compiled everywhere.
#[cfg_attr(gpu, allow(dead_code))]
pub struct ShellProgress(windows::Win32::UI::Shell::IProgressDialog);

#[cfg_attr(gpu, allow(dead_code))]
impl ShellProgress {
    /// Shown now, with `title` and `line` (its first line); None if the shell has none.
    pub fn start(title: &str, line: &str) -> Option<ShellProgress> {
        use windows::Win32::System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        };
        use windows::Win32::UI::Shell::{
            CLSID_ProgressDialog, IProgressDialog, PROGDLG_NOMINIMIZE, PROGDLG_NORMAL,
        };
        use windows::core::HSTRING;
        // SAFETY: COM on this thread (a second CoInitializeEx is harmless, and a thread already
        // in another apartment keeps it); the dialog is a live interface from CoCreateInstance,
        // its calls given NUL-terminated texts that outlive them, and no owner window.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let dialog: IProgressDialog =
                CoCreateInstance(&CLSID_ProgressDialog, None, CLSCTX_INPROC_SERVER).ok()?;
            dialog.SetTitle(&HSTRING::from(title)).ok()?;
            dialog.SetLine(1, &HSTRING::from(line), false, None).ok()?;
            dialog
                .StartProgressDialog(
                    None,
                    None::<&windows::core::IUnknown>,
                    PROGDLG_NORMAL | PROGDLG_NOMINIMIZE,
                    None,
                )
                .ok()?;
            Some(ShellProgress(dialog))
        }
    }

    /// Its second line and its bar (`done` of `total`; a total of 0 leaves the bar as it is).
    pub fn set(&self, line: &str, done: u64, total: u64) {
        use windows::core::HSTRING;
        // SAFETY: a live IProgressDialog; a NUL-terminated text that outlives the call.
        unsafe {
            let _ = self.0.SetLine(2, &HSTRING::from(line), false, None);
            if total > 0 {
                let _ = self.0.SetProgress64(done.min(total), total);
            }
        }
    }

    /// Cancel was pressed (or the window closed).
    pub fn cancelled(&self) -> bool {
        // SAFETY: a live IProgressDialog.
        unsafe { self.0.HasUserCancelled().as_bool() }
    }
}

impl Drop for ShellProgress {
    fn drop(&mut self) {
        // SAFETY: a live IProgressDialog, started by `start`.
        unsafe {
            let _ = self.0.StopProgressDialog();
        }
    }
}

/// A picture handed to the shell as the notification-area icon ([`tray_icon_picture`]), kept for
/// as long as the shell may draw it, and destroyed when dropped (the next one handed over, or the
/// icon gone).
pub struct TrayPicture(isize);

impl Drop for TrayPicture {
    fn drop(&mut self) {
        // SAFETY: an icon made by CreateIcon, owned here alone.
        unsafe { DestroyIcon(self.0 as _) };
    }
}

/// Draw icon `id` of `hwnd` with `rgba`, a `size`×`size` picture (straight alpha), from the
/// tray's watcher thread: it waits for Explorer as [`tray_icon_ask`] does. The picture to keep
/// while the shell has it, or None when the shell didn't take it (no such icon, or no answer).
pub fn tray_icon_picture(hwnd: isize, id: u32, rgba: &[u8], size: u32) -> Option<TrayPicture> {
    use windows_sys::Win32::UI::Shell::{NIF_ICON, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW};
    use windows_sys::Win32::UI::WindowsAndMessaging::CreateIcon;
    let side = size as usize;
    if side == 0 || rgba.len() != side * side * 4 {
        return None;
    }
    let bgra: Vec<u8> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[2], p[1], p[0], p[3]])
        .collect();
    // The mask, for whatever draws the icon without its alpha: one bit a pixel, set where it is
    // clear, in rows of whole 16-bit words.
    let row = side.div_ceil(16) * 2;
    let mut mask = vec![0u8; row * side];
    for (i, p) in rgba.as_chunks::<4>().0.iter().enumerate() {
        if p[3] == 0 {
            let (y, x) = (i / side, i % side);
            mask[y * row + x / 8] |= 0x80 >> (x % 8);
        }
    }
    // SAFETY: both buffers live for the call and hold what the size says (32 bits a pixel, and
    // the mask's rows); no module: the icon is made from them.
    let icon = unsafe {
        CreateIcon(
            std::ptr::null_mut(),
            size as i32,
            size as i32,
            1,
            32,
            mask.as_ptr(),
            bgra.as_ptr(),
        )
    };
    if icon.is_null() {
        return None;
    }
    let picture = TrayPicture(icon as isize);
    let nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd as HWND,
        uID: id,
        uFlags: NIF_ICON,
        hIcon: icon,
        // SAFETY: a plain C struct; all zero is its empty value.
        ..unsafe { zeroed() }
    };
    // SAFETY: nid lives for the call; the shell only reads it (the icon stays alive in `picture`).
    (unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) } != 0).then_some(picture)
}

/// Whether the window in front (the foreground window, which takes the keyboard) is another
/// program's: a click outside MDM's windows (the desktop, the taskbar, another program) put it
/// there. False while one of ours is in front, and while none is (Windows passing the foreground
/// on). An open menu closes at once on it (chrome.rs, #859).
pub fn foreground_is_another_program() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    // SAFETY: plain queries about a window handle, which may be gone (then pid stays 0); the
    // out pointer is a local.
    unsafe {
        let front = GetForegroundWindow();
        if front.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(front, &mut pid);
        pid != 0 && pid != GetCurrentProcessId()
    }
}

/// What a borderless window of ours is, for [`popup_window`]: every one is a plain popup
/// ([`popup_style`], #208); they differ in how they take the pointer and how they look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Popup {
    /// A menu (chrome.rs): never activated, so the main window keeps the focus and the
    /// keyboard; Windows 11's small rounded corners and a 1 px border in this colour
    /// (0x00BBGGRR); no window-open animation (menus just appear).
    Menu { border: u32 },
    /// A small floating window (the drop target, droptarget.rs): activated when clicked, as
    /// any window; Windows 11's rounded corners, border and shadow, as it had with its caption
    /// style.
    Floating,
}

/// The subclass of every borderless window of ours ([`popup_proc`]): its id, and its data's
/// flag for a window never activated (a menu).
const POPUP_SUBCLASS: usize = 0x3e1;
const POPUP_NO_ACTIVATE: usize = 1;

/// A borderless window's style: a plain popup, as Win32's own menus are, without the caption,
/// frame and caption buttons winit gives every borderless window (it keeps WS_CAPTION and hides
/// the frame in WM_NCCALCSIZE). With a caption style, whatever lays the window out by its
/// styles rather than by our WM_NCCALCSIZE puts the client a caption lower and a frame to the
/// right: on a Windows 11 Insider build (22635) each menu, and the drop target, showed a black
/// band a caption tall across its top and its picture moved down by as much (#208). Without
/// one, every reading agrees: the client is the whole window.
pub(crate) fn popup_style(style: u32) -> u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU,
    };
    (style & !(WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX))
        | WS_POPUP
}

/// The extended styles a borderless window keeps: no taskbar button or Alt+Tab entry (a tool
/// window, without the app window style winit gives every window, which asks for a button),
/// and a menu is never activated.
fn popup_ex_style(ex: u32, no_activate: bool) -> u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };
    (ex & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW | if no_activate { WS_EX_NOACTIVATE } else { 0 }
}

#[cfg(test)]
mod popup_style_tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AdjustWindowRectEx, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
    };

    /// winit's borderless window as it creates a menu or the drop target (style 0x16CB0000: a
    /// caption, system menu, minimize and maximize boxes), and the extended styles
    /// popup_window gives a menu and the drop target (always on top, a window edge).
    const WINIT_BORDERLESS: u32 = 0x16CB_0000;
    const MENU_EX: u32 = 0x0804_0198;
    const DROP_TARGET_EX: u32 = 0x0000_0198;

    /// The frame (left, top, right, bottom) the styles alone put round a `w` × `h` client: what
    /// a reader of the styles, rather than of our WM_NCCALCSIZE, takes for it.
    fn frame(style: u32, ex: u32, w: i32, h: i32) -> [i32; 4] {
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        // SAFETY: plain computation on a local rectangle.
        unsafe { AdjustWindowRectEx(&mut rc, style, 0, ex) };
        [-rc.left, -rc.top, rc.right - w, rc.bottom - h]
    }

    #[test]
    fn a_menu_window_is_a_popup_whose_client_is_all_of_it() {
        // As created, the styles alone give it a caption and a frame: what a reader of the
        // styles (rather than of our WM_NCCALCSIZE) took for its client on build 22635 (#208).
        assert_ne!(frame(WINIT_BORDERLESS, MENU_EX, 279, 275), [0, 0, 0, 0]);
        let style = popup_style(WINIT_BORDERLESS);
        assert_eq!(
            style,
            WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN
        );
        // As a popup, no reading of its styles finds a frame (at any scale: none to scale).
        assert_eq!(frame(style, MENU_EX, 279, 275), [0, 0, 0, 0]);
        // Applied again (winit setting its styles once more), nothing changes.
        assert_eq!(popup_style(style), style);
    }

    #[test]
    fn the_drop_target_is_a_popup_whose_client_is_all_of_it() {
        // The black band left on build 22635 once menus were fixed (#208): a caption about
        // 26 px tall over the 56 px box, its picture moved down by as much.
        let [_, top, _, _] = frame(WINIT_BORDERLESS, 0x0004_0118, 56, 56);
        assert!(top > 20, "a caption's height above its client: {top}");
        let style = popup_style(WINIT_BORDERLESS);
        assert_eq!(
            style,
            WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN
        );
        // As winit makes it (always on top, a window edge, files accepted, an app window).
        let ex = popup_ex_style(0x0004_0118, false);
        assert_eq!(ex, DROP_TARGET_EX);
        assert_eq!(frame(style, ex, 56, 56), [0, 0, 0, 0]);
        assert_eq!(popup_style(style), style);
    }

    #[test]
    fn a_popup_keeps_its_extended_styles() {
        // winit's own extended styles for it (always on top, a window edge, files accepted,
        // an app window), without ours: they come back, but for the app window's.
        let winit_ex = WS_EX_TOPMOST | 0x0000_0100 | 0x0000_0010 | WS_EX_APPWINDOW;
        let menu = popup_ex_style(winit_ex, true);
        assert_eq!(menu & WS_EX_APPWINDOW, 0);
        assert_eq!(menu & WS_EX_NOACTIVATE, WS_EX_NOACTIVATE);
        assert_eq!(menu & WS_EX_TOOLWINDOW, WS_EX_TOOLWINDOW);
        assert_eq!(menu & WS_EX_TOPMOST, WS_EX_TOPMOST);
        // The drop target is activated as any window (a click on it, a drag), but has no
        // taskbar button either; an off-screen test copy's never-activate stays.
        let floating = popup_ex_style(winit_ex, false);
        assert_eq!(floating & WS_EX_NOACTIVATE, 0);
        assert_eq!(floating & WS_EX_TOOLWINDOW, WS_EX_TOOLWINDOW);
        assert_eq!(floating & WS_EX_TOPMOST, WS_EX_TOPMOST);
        assert_eq!(
            popup_ex_style(winit_ex | WS_EX_NOACTIVATE, false) & WS_EX_NOACTIVATE,
            WS_EX_NOACTIVATE
        );
    }

    /// A real (hidden, off-screen) window with winit's borderless styles, made a popup by
    /// popup_window: plain popup styles, its client the whole window, and both kept when its
    /// styles are set again (winit does on every change of its flags).
    #[test]
    fn popup_window_makes_a_real_window_a_popup_and_keeps_it_one() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GetClientRect, GetWindowRect, WS_CAPTION,
        };
        for (n, kind) in [
            Popup::Floating,
            Popup::Menu {
                border: 0x00ff_0000,
            },
        ]
        .into_iter()
        .enumerate()
        {
            let title = format!("mdm popup test {n} {}", std::process::id());
            let wide: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            // SAFETY: a hidden window of the system's STATIC class on this thread, destroyed
            // below; the strings are NUL-terminated.
            let hwnd = unsafe {
                CreateWindowExW(
                    0x0000_0108,
                    class.as_ptr(),
                    wide.as_ptr(),
                    WINIT_BORDERLESS & !WS_VISIBLE,
                    -20000,
                    -20000,
                    56,
                    56,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                )
            };
            assert!(!hwnd.is_null());
            assert!(popup_window(&title, kind), "applied once");
            assert!(!popup_window(&title, kind), "only once");
            // SAFETY: our own window; plain queries and style changes, as winit's.
            unsafe {
                let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
                assert_eq!(style & WS_CAPTION, 0);
                assert_ne!(style & WS_POPUP, 0);
                // winit setting its caption style again: the subclass keeps the popup's.
                SetWindowLongPtrW(hwnd, GWL_STYLE, (style | WS_CAPTION) as isize);
                assert_eq!(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32, style);
                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, 0x0000_0108);
                assert_eq!(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32, ex);
                assert_eq!(
                    ex & WS_EX_NOACTIVATE != 0,
                    matches!(kind, Popup::Menu { .. })
                );
                // Its size as the drop target's (a window with a caption style can't be made
                // that narrow: a popup can), then its client is the whole window.
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    0,
                    0,
                    56,
                    56,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                let (mut w, mut c): (RECT, RECT) = (zeroed(), zeroed());
                GetWindowRect(hwnd, &mut w);
                GetClientRect(hwnd, &mut c);
                assert_eq!([w.right - w.left, w.bottom - w.top], [56, 56]);
                assert_eq!([c.left, c.top, c.right, c.bottom], [0, 0, 56, 56]);
                DestroyWindow(hwnd);
            }
        }
    }
}

/// Every borderless window of ours: it keeps its popup styles when winit sets the styles again
/// (it does on every change of its window flags, showing the window included), and its client
/// is the whole window, with no frame (winit's borderless frame moves the client a pixel down,
/// for a shadow drawn round a caption style, which a popup has no need of). A menu's (`data`
/// has [`POPUP_NO_ACTIVATE`]) answers mouse-activation with "don't activate": clicking an item
/// must not take focus from the main window (which would close the menu before the click
/// completes).
unsafe extern "system" fn popup_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{STYLESTRUCT, WM_STYLECHANGING};
    const WM_MOUSEACTIVATE: u32 = 0x0021;
    const MA_NOACTIVATE: LRESULT = 3;
    let no_activate = data & POPUP_NO_ACTIVATE != 0;
    if msg == WM_MOUSEACTIVATE && no_activate {
        return MA_NOACTIVATE;
    }
    if msg == WM_STYLECHANGING && lparam != 0 {
        // SAFETY: for WM_STYLECHANGING, lParam points to the STYLESTRUCT of the change, whose
        // styleNew the window may alter (Win32 contract).
        let s = unsafe { &mut *(lparam as *mut STYLESTRUCT) };
        match wparam as i32 {
            GWL_STYLE => s.styleNew = popup_style(s.styleNew),
            GWL_EXSTYLE => s.styleNew = popup_ex_style(s.styleNew, no_activate),
            _ => {}
        }
        return 0;
    }
    if msg == WM_NCCALCSIZE {
        // No non-client area: the proposed window rectangle (rgrc[0], or the RECT itself when
        // wParam is FALSE) stays as the client's.
        return 0;
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// Make our borderless window titled `title` a plain popup window whose client is all of it
/// ([`popup_style`], #208), with no taskbar entry, and the rest of what `kind` says. Every
/// borderless window of ours comes here (chrome.rs's `popup_viewport` and `style_popup`). Call
/// it in the window's own pass, before anything is drawn in it: its frame changes, and a
/// picture drawn before that is lost with the old frame (black until something makes it draw
/// again). Cheap to call every frame: returns true only on the call that applied it; the window
/// is created hidden and should be shown then.
pub fn popup_window(title: &str, kind: Popup) -> bool {
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_BORDER_COLOR, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_ROUND, DWMWCP_ROUNDSMALL, DwmSetWindowAttribute,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetPropW, SWP_NOSIZE, SetPropW};
    let Some(hwnd) = find_own_window(title) else {
        return false;
    };
    let no_activate = matches!(kind, Popup::Menu { .. });
    // SAFETY: our own window, on its thread; the subclass proc lives as long as the program;
    // the DWM attributes are read from locals during the calls.
    unsafe {
        // Done once (comctl32 5.8, which MDM links, has no GetWindowSubclass to ask by).
        let done = popup_mark();
        if !GetPropW(hwnd, done.as_ptr()).is_null() {
            return false;
        }
        SetPropW(hwnd, done.as_ptr(), 1usize as _);
        if let Popup::Menu { .. } = kind {
            let off: i32 = 1;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_TRANSITIONS_FORCEDISABLED as u32,
                &off as *const i32 as *const c_void,
                size_of::<i32>() as u32,
            );
        }
        // The subclass first: it keeps the styles below when winit sets its own again.
        let data = if no_activate { POPUP_NO_ACTIVATE } else { 0 };
        SetWindowSubclass(hwnd, Some(popup_proc), POPUP_SUBCLASS, data);
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, popup_ex_style(ex, no_activate) as isize);
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        SetWindowLongPtrW(hwnd, GWL_STYLE, popup_style(style) as isize);
        // The frame measured again (WM_NCCALCSIZE): no caption, the client the whole window.
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        // Windows 11 rounds a window with a caption style by itself, not a popup: asked for.
        let corner = match kind {
            Popup::Menu { .. } => DWMWCP_ROUNDSMALL,
            Popup::Floating => DWMWCP_ROUND,
        };
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &corner as *const _ as *const c_void,
            size_of::<i32>() as u32,
        );
        if let Popup::Menu { border } = kind {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR as u32,
                &border as *const u32 as *const c_void,
                size_of::<u32>() as u32,
            );
        }
    }
    true
}

/// A message winit took from the queue, before it goes to its window: a turn of the wheel that
/// Windows sent to a window of ours while one of our borderless windows (a menu, a drop-down
/// list) is under the pointer goes to that one instead. True when it was handed over: it must
/// not go to its first window too.
///
/// Windows sends the wheel to the window under the pointer only while its setting "Scroll
/// inactive windows when I hover over them" is on. With it off, and always on Windows 7, the
/// wheel goes to the window with the keyboard focus. A menu's window never takes the focus
/// ([`Popup::Menu`]), so its rows couldn't be scrolled: the dialog under it got the wheel and
/// left it alone, the pointer not being over the dialog. Only these windows are handed the
/// wheel: the user turned the setting off for every other one. The sideways wheel stays where
/// Windows sends it (nothing in these windows scrolls sideways).
///
/// # Safety
/// `msg` was taken from this thread's queue.
unsafe fn wheel_to_popup(msg: &windows_sys::Win32::UI::WindowsAndMessaging::MSG) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, WM_MOUSEWHEEL};
    if msg.message != WM_MOUSEWHEEL {
        return false;
    }
    // The pointer's place on the screen, two signed halves.
    let (x, y) = (msg.lParam as i16, (msg.lParam >> 16) as i16);
    let Some(popup) = popup_at(x.into(), y.into()) else {
        return false;
    };
    if popup == msg.hwnd {
        return false;
    }
    // SAFETY: the message as it came, to another window of this thread; now, not posted, so that
    // the keys held (Ctrl, Shift) are still those of this turn.
    unsafe {
        DispatchMessageW(&MSG {
            hwnd: popup,
            ..*msg
        })
    };
    true
}

/// The borderless window of ours ([`popup_window`]) at this point of the screen, when it is the
/// topmost window there and belongs to this thread.
fn popup_at(x: i32, y: i32) -> Option<HWND> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetPropW, WindowFromPoint};
    // SAFETY: plain queries; the window may be gone or another program's, which they allow.
    unsafe {
        let hwnd = WindowFromPoint(POINT { x, y });
        let ours = !hwnd.is_null()
            && GetWindowThreadProcessId(hwnd, std::ptr::null_mut()) == GetCurrentThreadId()
            && !GetPropW(hwnd, popup_mark().as_ptr()).is_null();
        ours.then_some(hwnd)
    }
}

/// The property that marks a window [`popup_window`] made a popup.
fn popup_mark() -> Vec<u16> {
    "MDM.popup\0".encode_utf16().collect()
}

/// The hook for `NativeOptions::event_loop_builder`: every message winit takes from the queue
/// goes through [`wheel_to_popup`] first.
pub fn event_loop_hook() -> eframe::EventLoopBuilderHook {
    use egui_winit::winit::platform::windows::EventLoopBuilderExtWindows;
    use windows_sys::Win32::UI::WindowsAndMessaging::MSG;
    Box::new(|builder| {
        builder.with_msg_hook(|msg| {
            // SAFETY: winit passes the MSG it just took from this thread's queue.
            unsafe {
                msg.cast::<MSG>()
                    .as_ref()
                    .is_some_and(|m| wheel_to_popup(m))
            }
        });
    })
}

#[cfg(test)]
mod wheel_to_popup_tests {
    use super::*;
    use std::cell::RefCell;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, SW_SHOWNOACTIVATE, ShowWindow,
        WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
    };

    const SIZE: i32 = 60;
    /// A notch down with Shift held, and a touchpad's fine step up.
    const NOTCH: WPARAM = ((-120i16 as u16 as usize) << 16) | 0x0004;
    const FINE: WPARAM = 7 << 16;

    thread_local! {
        /// The wheel messages this thread's test windows got: window, message, wParam, lParam.
        static GOT: RefCell<Vec<(isize, u32, WPARAM, LPARAM)>> = const { RefCell::new(Vec::new()) };
    }

    unsafe extern "system" fn record(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        const HTCLIENT: LRESULT = 1;
        match msg {
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                GOT.with(|g| g.borrow_mut().push((hwnd as isize, msg, wparam, lparam)));
                0
            }
            // A STATIC window lets the pointer through; winit's don't.
            WM_NCHITTEST => HTCLIENT,
            // SAFETY: the subclass's own arguments, passed on.
            _ => unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) },
        }
    }

    /// A shown window far off every screen, never activated, gone with the guard.
    pub(super) struct Off(pub HWND);

    impl Off {
        pub(super) fn new(name: &str, x: i32, y: i32, popup: bool) -> Off {
            let title = format!("mdm wheel test {name} {}", std::process::id());
            let wide: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            // SAFETY: a window of the system's STATIC class on this thread, destroyed by the
            // guard; the strings are NUL-terminated.
            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                    class.as_ptr(),
                    wide.as_ptr(),
                    WS_POPUP,
                    x,
                    y,
                    SIZE,
                    SIZE,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                )
            };
            assert!(!hwnd.is_null());
            if popup {
                assert!(popup_window(&title, Popup::Menu { border: 0 }));
            }
            // SAFETY: our own window, on its thread; the proc lives as long as the program.
            unsafe {
                SetWindowSubclass(hwnd, Some(record), 1, 0);
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            Off(hwnd)
        }
    }

    impl Drop for Off {
        fn drop(&mut self) {
            // SAFETY: the guard's own window, on its thread.
            unsafe { DestroyWindow(self.0) };
        }
    }

    /// The pointer's place as a wheel message carries it.
    pub(super) fn at(x: i32, y: i32) -> LPARAM {
        ((x as i16 as u16 as u32) | ((y as i16 as u16 as u32) << 16)) as i32 as LPARAM
    }

    pub(super) fn got() -> Vec<(isize, u32, WPARAM, LPARAM)> {
        GOT.with(|g| std::mem::take(&mut *g.borrow_mut()))
    }

    /// One message as winit's loop handles it: the hook, then its own window.
    fn deliver(to: &Off, message: u32, wparam: WPARAM, lparam: LPARAM) {
        // SAFETY: a plain C struct; all zero is its empty value.
        let mut msg: MSG = unsafe { zeroed() };
        (msg.hwnd, msg.message, msg.wParam, msg.lParam) = (to.0, message, wparam, lparam);
        // SAFETY: a message for a window of this thread, as if taken from its queue.
        unsafe {
            if !wheel_to_popup(&msg) {
                DispatchMessageW(&msg);
            }
        }
    }

    #[test]
    fn the_wheel_sent_to_a_dialog_scrolls_the_popup_under_the_pointer() {
        let (x, y) = (-21000, -21000);
        let dialog = Off::new("dialog", x, y, false);
        let popup = Off::new("list", x + 200, y, true);
        let over = at(x + 210, y + 10);
        // With "Scroll inactive windows" off (and on Windows 7) the dialog gets the wheel: the
        // list has it, once, a touchpad's fine step and the keys held unchanged.
        for turn in [NOTCH, FINE] {
            deliver(&dialog, WM_MOUSEWHEEL, turn, over);
            assert_eq!(got(), [(popup.0 as isize, WM_MOUSEWHEEL, turn, over)]);
        }
        // With it on, Windows sends it to the list itself: once too.
        deliver(&popup, WM_MOUSEWHEEL, NOTCH, over);
        assert_eq!(got(), [(popup.0 as isize, WM_MOUSEWHEEL, NOTCH, over)]);
    }

    #[test]
    fn the_wheel_stays_with_its_window_everywhere_else() {
        let (x, y) = (-22000, -22000);
        let dialog = Off::new("dialog 2", x, y, false);
        let _other = Off::new("other", x + 200, y, false);
        let _popup = Off::new("list 2", x + 400, y, true);
        for (what, place) in [
            ("the dialog", at(x + 10, y + 10)),
            ("a window of ours that isn't a popup", at(x + 210, y + 10)),
            ("no window", at(x, y + 500)),
        ] {
            deliver(&dialog, WM_MOUSEWHEEL, NOTCH, place);
            assert_eq!(
                got(),
                [(dialog.0 as isize, WM_MOUSEWHEEL, NOTCH, place)],
                "over {what}"
            );
        }
        // The sideways wheel, over the popup.
        let over = at(x + 410, y + 10);
        deliver(&dialog, WM_MOUSEHWHEEL, NOTCH, over);
        assert_eq!(got(), [(dialog.0 as isize, WM_MOUSEHWHEEL, NOTCH, over)]);
    }

    /// A popup that isn't this thread's (another program's, for one) is left alone.
    #[test]
    fn the_wheel_never_goes_to_another_thread_s_window() {
        let (x, y) = (-23000, -23000);
        let dialog = Off::new("dialog 3", x, y, false);
        let (made, is_made) = std::sync::mpsc::channel();
        let (done, is_done) = std::sync::mpsc::channel::<()>();
        let other = std::thread::spawn(move || {
            let popup = Off::new("list 3", x + 200, y, true);
            made.send(popup.0 as isize).unwrap();
            let _ = is_done.recv();
            drop(popup);
            got()
        });
        let popup = is_made.recv().unwrap();
        let over = at(x + 210, y + 10);
        let point = windows_sys::Win32::Foundation::POINT {
            x: x + 210,
            y: y + 10,
        };
        // SAFETY: a plain query.
        let under = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::WindowFromPoint(point) };
        deliver(&dialog, WM_MOUSEWHEEL, NOTCH, over);
        drop(done);
        assert_eq!(other.join().unwrap(), []);
        assert_eq!(under as isize, popup, "the other thread's popup is there");
        assert_eq!(got(), [(dialog.0 as isize, WM_MOUSEWHEEL, NOTCH, over)]);
    }
}

/// Width of `text` in Segoe UI 12 px as GDI measures it (whole-pixel hinted advances) — the
/// width Win32 menus size themselves by. Cached per string.
pub fn menu_text_width(text: &str) -> i32 {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use windows_sys::Win32::Foundation::SIZE;
    use windows_sys::Win32::Graphics::Gdi::{
        CreateFontW, GetTextExtentPoint32W, HFONT, SelectObject,
    };
    thread_local! {
        static FONT: HFONT = {
            let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
            // SAFETY: plain GDI object creation; the font lives for the thread.
            unsafe { CreateFontW(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, face.as_ptr()) }
        };
        static CACHE: RefCell<HashMap<String, i32>> = RefCell::new(HashMap::new());
    }
    if let Some(w) = CACHE.with(|c| c.borrow().get(text).copied()) {
        return w;
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    let w = FONT.with(|font| unsafe {
        let dc = GetDC(std::ptr::null_mut());
        let old = SelectObject(dc, *font);
        let mut size = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(dc, wide.as_ptr(), wide.len() as i32, &mut size);
        SelectObject(dc, old);
        ReleaseDC(std::ptr::null_mut(), dc);
        size.cx
    });
    CACHE.with(|c| c.borrow_mut().insert(text.to_owned(), w));
    w
}

thread_local! {
    /// The caption each of our windows was last given by [`caption_dark`] (dark: true).
    static CAPTION_DARK: std::cell::RefCell<std::collections::HashMap<isize, bool>> =
        Default::default();
}

/// Whether DWM is to be told `dark` for window `hwnd`: not when that is what it was last told.
/// Windows that are gone are forgotten.
fn caption_news(hwnd: isize, dark: bool, alive: impl Fn(isize) -> bool) -> bool {
    CAPTION_DARK.with(|m| {
        let Ok(mut m) = m.try_borrow_mut() else {
            return true;
        };
        if m.get(&hwnd) == Some(&dark) {
            return false;
        }
        m.retain(|h, _| alive(*h));
        m.insert(hwnd, dark);
        true
    })
}

#[cfg(test)]
thread_local! {
    /// How many times [`caption_dark`] has asked DWM on this thread, for the tests: per thread,
    /// as the windows' memory of what DWM was told is (`CAPTION_DARK`), so another test's
    /// window, asked at the same time on its own thread, isn't counted.
    static CAPTION_DWM_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Give our window titled `title` a dark or light caption (DWM). Returns false if not found.
/// DWM is asked only when the window's caption changes, never again for the same one: a call
/// into DWM waits on a system that is stalled (its disk, its memory), and the window's thread
/// waited with it, every 2 s (#633). Callers call it when the theme changes and for a new window.
pub fn caption_dark(title: &str, dark: bool) -> bool {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
    use windows_sys::Win32::Graphics::Gdi::{RDW_FRAME, RDW_INVALIDATE, RedrawWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::IsWindow;
    let Some(hwnd) = find_own_window(title) else {
        return false;
    };
    // SAFETY: a plain query; any value is accepted as the handle.
    let alive = |h: isize| unsafe { IsWindow(h as HWND) } != 0;
    if !caption_news(hwnd as isize, dark, alive) {
        return true;
    }
    #[cfg(test)]
    CAPTION_DWM_CALLS.with(|c| c.set(c.get() + 1));
    let v: i32 = dark.into();
    // SAFETY: documented attribute with a 4-byte BOOL value.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &v as *const i32 as *const c_void,
            size_of::<i32>() as u32,
        );
        // Windows repaints a caption only on the next activation change; force it now.
        RedrawWindow(
            hwnd,
            std::ptr::null(),
            std::ptr::null_mut(),
            RDW_FRAME | RDW_INVALIDATE,
        );
    }
    true
}

/// The popup menus Windows draws for us — the notification-area icon's (tray-icon's), the
/// window menu of a drawn title bar — in MDM's mode, not Windows' (#682): dark on a dark surface
/// (dark mode, a dark theme), light otherwise, whatever Windows' own app mode says. Windows has
/// no documented way: uxtheme's SetPreferredAppMode (ordinal 135, ForceDark 2 / ForceLight 3)
/// sets the process's mode and FlushMenuThemes (ordinal 136) makes menus read it again, as the
/// win32-darkmode project and the apps built on it do. They exist from Windows 10 1903 (build
/// 18362) on; 1809 has another function at 135 and older builds no dark menus, so there menus
/// stay as Windows draws them. Called when the mode changes; asks uxtheme only when it is news.
pub fn menus_dark(dark: bool) {
    use std::sync::atomic::{AtomicU8, Ordering};
    static TOLD: AtomicU8 = AtomicU8::new(u8::MAX);
    let mode: i32 = if dark { 2 } else { 3 };
    if TOLD.swap(mode as u8, Ordering::Relaxed) == mode as u8 {
        return;
    }
    let Some(f) = menu_mode_fns() else {
        return;
    };
    // SAFETY: the functions behind these ordinals on build 18362 and later (menu_mode_fns),
    // SetPreferredAppMode(int) -> int and FlushMenuThemes(void); process-wide, any thread.
    unsafe {
        (f.set_preferred_app_mode)(mode);
        (f.flush_menu_themes)();
    }
}

/// uxtheme's functions that set the mode of the menus Windows draws ([`menus_dark`]).
#[derive(Clone, Copy)]
struct MenuModeFns {
    set_preferred_app_mode: unsafe extern "system" fn(i32) -> i32,
    flush_menu_themes: unsafe extern "system" fn(),
}

/// [`MenuModeFns`], looked up once: None before Windows 10 1903 or if uxtheme lacks them.
fn menu_mode_fns() -> Option<MenuModeFns> {
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    static FNS: std::sync::OnceLock<Option<MenuModeFns>> = std::sync::OnceLock::new();
    *FNS.get_or_init(|| {
        let build = reg_string_in(
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            "CurrentBuild",
        )
        .and_then(|b| b.parse::<u32>().ok())?;
        if build < 18362 {
            return None;
        }
        let name: Vec<u16> = "uxtheme.dll\0".encode_utf16().collect();
        // SAFETY: a NUL-terminated name, loaded from System32 only; the module stays loaded for
        // the process's life (never freed), so the pointers taken from it stay valid. An ordinal
        // goes as the name pointer's low word (MAKEINTRESOURCEA).
        unsafe {
            let module = LoadLibraryExW(
                name.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            );
            if module.is_null() {
                return None;
            }
            let set = GetProcAddress(module, 135usize as *const u8)?;
            let flush = GetProcAddress(module, 136usize as *const u8)?;
            Some(MenuModeFns {
                set_preferred_app_mode: std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    unsafe extern "system" fn(i32) -> i32,
                >(set),
                flush_menu_themes: std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    unsafe extern "system" fn(),
                >(flush),
            })
        }
    })
}

#[cfg(test)]
mod menus_dark_tests {
    /// #682: uxtheme has the menu mode functions on every Windows MDM is tested on (10 1903 and
    /// later, Server 2022's runner included), and setting the mode either way returns.
    #[test]
    fn the_menu_mode_functions_are_found_and_answer() {
        assert!(super::menu_mode_fns().is_some());
        super::menus_dark(true);
        super::menus_dark(false);
    }
}

/// A drag out (of Download complete or the list) is under way ([`drag_files_out`]): one at a
/// time, the mouse holds only one.
static DRAGGING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// When the last drag out ended.
static DRAG_ENDED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// A drag out is under way, or ended a moment ago. Its keys are its own: Escape cancels the
/// drag in OLE's loop, on the drag's thread, while the window (whose thread the keys go to)
/// sees them too, often after the drag already ended, and must not take Escape as Close.
pub fn dragging_out() -> bool {
    use std::sync::atomic::Ordering;
    DRAGGING.load(Ordering::Acquire)
        || DRAG_ENDED
            .lock()
            .ok()
            .and_then(|t| *t)
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(500))
}

/// Start dragging `files` out of our window (to Explorer, a mail, a chat, a player…): from
/// Download complete's grip, as IDM's, or from the download list's rows (#1210). The drag is the
/// shell's own for the files, as Explorer's is (its preview, its formats). The window is the one
/// holding the mouse (the button is down on it: winit captured the mouse for it), so it is the
/// right one when several show the same title; else our window titled `title`, given in the
/// interface language, as it shows. The files are looked for on the drag's thread (#743): those
/// that aren't there are left out, and with none there is no drag.
///
/// The drop target decides what the drag does (#869): MDM offers a move, a copy and a link, so
/// Explorer applies its own rules, as for files dragged in Explorer: moved on the same drive or
/// with Shift, copied to another drive or with Ctrl, a shortcut with Alt. A move is followed:
/// `followed` is told, for each file moved (as it was given), where it went (from the shell's
/// change notifications), or that it went where MDM can't learn; a copy, a link or a cancelled
/// drag tell nothing. It may come long after the drop (a move to another drive copies first),
/// from the drag's thread. MDM never deletes a file itself, even for a target that asks the
/// source to (a move it doesn't optimize): the file stays, so nothing is lost.
///
/// The drag runs on a thread of its own (#561): OLE's drag loop lasts as long as the button is
/// held, and each step calls the program under the pointer (its drop target, in its own process),
/// so on the window thread a busy or hung target, or a target that copies the file before it
/// answers the drop, froze every window until it answered. That thread shares the window
/// thread's input ([`with_shared_input`]): OLE reads the held button and takes the mouse from
/// there, as it did from the window thread.
pub fn drag_files_out(
    title: &str,
    files: Vec<std::path::PathBuf>,
    followed: impl FnMut(std::path::PathBuf, crate::dialogs::DraggedOut) + Send + 'static,
) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    let hwnd = own_capture()
        .or_else(|| find_own_window(title))
        .ok_or("window not found")? as isize;
    if DRAGGING.swap(true, Ordering::AcqRel) {
        return Ok(());
    }
    let started = with_shared_input("drag out", move |shared| {
        if !shared {
            tracing::warn!("drag out: the window's input isn't shared");
        }
        // Looked for here, beside the window (#743): a drive slow to answer doesn't hold it.
        let there: Vec<_> = files.into_iter().filter(|f| f.exists()).collect();
        let result = if there.is_empty() {
            Ok(None)
        } else {
            dragout::drag(hwnd as HWND, &there)
        };
        if let Ok(mut t) = DRAG_ENDED.lock() {
            *t = Some(std::time::Instant::now());
        }
        DRAGGING.store(false, Ordering::Release);
        // OLE's drag loop took the button's release, so the window never saw it: without it
        // the next press on the grip only ended the drag the window still thought was on, and
        // the grip worked every other time.
        release_button(hwnd as HWND);
        let dropped = result.unwrap_or_else(|e| {
            tracing::warn!("drag out: {e}");
            None
        });
        // Once the window's input is given back: what became of the files.
        move || {
            if let Some(dropped) = dropped {
                dropped.follow(followed);
            }
        }
    });
    if started.is_err() {
        DRAGGING.store(false, Ordering::Release);
    }
    started
}

/// A drag out of ours is over our own windows' drop target now: it refuses it (#1210), so a
/// download's file dropped back on MDM isn't taken for a list of links or a torrent to add.
fn own_drag_over_us() -> bool {
    DRAGGING.load(std::sync::atomic::Ordering::Acquire)
}

/// Tell `hwnd` the left button is up, at the pointer, as Windows would have done had OLE's
/// drag loop not taken the release. A move first: the pointer left the window during the drag,
/// and a release with no pointer position is dropped before it reaches the interface.
fn release_button(hwnd: HWND) {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    // The left button's flag in a mouse message's wParam (MK_LBUTTON, winuser.h).
    const MK_LBUTTON: usize = 0x0001;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, PostMessageW, WM_LBUTTONUP, WM_MOUSEMOVE,
    };
    let mut pt = POINT { x: 0, y: 0 };
    // SAFETY: reads into a local; `hwnd` is our own window (a closed one fails harmlessly).
    unsafe {
        GetCursorPos(&mut pt);
        ScreenToClient(hwnd, &mut pt);
    }
    let lparam = (((pt.y as u16 as u32) << 16) | pt.x as u16 as u32) as isize;
    // SAFETY: messages posted to our own window.
    unsafe {
        PostMessageW(hwnd, WM_MOUSEMOVE, MK_LBUTTON, lparam);
        PostMessageW(hwnd, WM_LBUTTONUP, 0, lparam);
    }
}

/// Run `work` on a new thread named `name`, with OLE (a single-threaded apartment) and the
/// calling thread's input state: the keys and mouse buttons held, the mouse capture and the
/// focus (AttachThreadInput), as a modal loop like OLE's drag needs when the button went down in
/// the caller's window. `work` is told whether the input is shared. Returns at once; the input
/// is detached when `work` ends, then what `work` returned runs (still with OLE: the drag's
/// follow-up), and OLE is closed. The caller has a message queue (a window thread).
fn with_shared_input<A: FnOnce()>(
    name: &str,
    work: impl FnOnce(bool) -> A + Send + 'static,
) -> Result<(), String> {
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{MSG, PM_NOREMOVE, PeekMessageW};
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn OleInitialize(reserved: *mut c_void) -> i32;
        fn OleUninitialize();
    }
    // SAFETY: a plain query.
    let caller = unsafe { GetCurrentThreadId() };
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            // SAFETY: OLE for this new thread, closed below on the same thread when it took.
            let ole = unsafe { OleInitialize(std::ptr::null_mut()) } >= 0;
            // A thread is given its message queue by its first window call, and only threads
            // with one can share input: a look at the (empty) queue makes it.
            // SAFETY: a read into a local MSG; nothing is removed.
            let mut msg: MSG = unsafe { zeroed() };
            unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE) };
            // SAFETY: plain calls with two live threads of this process; undone below.
            let me = unsafe { GetCurrentThreadId() };
            let attached = unsafe { AttachThreadInput(me, caller, 1) } != 0;
            let after = work(attached);
            if attached {
                // SAFETY: as above.
                unsafe { AttachThreadInput(me, caller, 0) };
            }
            after();
            if ole {
                // SAFETY: matches the OleInitialize above, on this thread.
                unsafe { OleUninitialize() };
            }
        })
        .map(drop)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod drag_thread_tests {
    use super::*;

    /// The drag's thread (#561): another thread than the window's, which goes on at once, in a
    /// single-threaded apartment (OLE's drag needs one), sharing the window thread's input.
    #[test]
    fn the_drag_runs_beside_the_window_thread_with_its_input() {
        use windows_sys::Win32::System::Com::{APTTYPE, APTTYPEQUALIFIER, CoGetApartmentType};
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::WindowsAndMessaging::{MSG, PM_NOREMOVE, PeekMessageW};
        // This test's thread stands for the window thread: it has a message queue.
        // SAFETY: a read into a local MSG; nothing is removed.
        let mut msg: MSG = unsafe { zeroed() };
        unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE) };
        // SAFETY: a plain query.
        let window_thread = unsafe { GetCurrentThreadId() };
        let (tx, rx) = std::sync::mpsc::channel();
        let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
        with_shared_input("drag test", move |shared| {
            // Held until the caller has gone on: the work doesn't hold the caller up.
            go_rx.recv().unwrap();
            let mut kind: APTTYPE = 0;
            let mut qualifier: APTTYPEQUALIFIER = 0;
            // SAFETY: reads into two locals.
            let hr = unsafe { CoGetApartmentType(&mut kind, &mut qualifier) };
            // SAFETY: a plain query.
            let me = unsafe { GetCurrentThreadId() };
            tx.send((me, shared, hr, kind)).unwrap();
            || {}
        })
        .unwrap();
        go_tx.send(()).unwrap();
        let (me, shared, hr, kind) = rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        assert_ne!(me, window_thread);
        assert!(shared, "the input is shared with the window thread");
        assert_eq!(hr, 0);
        // APTTYPE_STA (0); the first apartment of the process would be APTTYPE_MAINSTA (3).
        assert!(
            kind == 0 || kind == 3,
            "a single-threaded apartment, not {kind}"
        );
    }
}

/// Dragging downloaded files out of Download complete (#869) or the list (#1210): the shell's own
/// data object for them (Explorer's drag image, its formats), offered for a move, a copy or a
/// link so the drop target applies Explorer's rules, and a move followed through the shell's
/// change notifications, so each download can point where its file went.
mod dragout {
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::mem::zeroed;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, HWND_MESSAGE, MSG,
        MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT, RegisterClassW,
        TranslateMessage, WM_APP, WNDCLASSW,
    };

    use crate::dialogs::DraggedOut;

    type HResult = i32;
    const DROPEFFECT_COPY: u32 = 1;
    const DROPEFFECT_MOVE: u32 = 2;
    const DROPEFFECT_LINK: u32 = 4;
    /// SHDoDragDrop's (DoDragDrop's) answer when the file was dropped, not cancelled.
    const DRAGDROP_S_DROP: HResult = 0x0004_0100;
    /// SHChangeNotifyRegister: the shell's own notifications (what Explorer and every program
    /// using the shell's file operations do), not the disks' (which would watch every drive),
    /// delivered as a handle to lock.
    const SHCNRF_SHELL_LEVEL: i32 = 0x0002;
    const SHCNRF_NEW_DELIVERY: i32 = 0x8000;
    const SHCNE_RENAMEITEM: i32 = 0x0000_0001;
    const SHCNE_CREATE: i32 = 0x0000_0002;
    const SHCNE_DELETE: i32 = 0x0000_0004;
    const SHCNE_MKDIR: i32 = 0x0000_0008;
    const SHCNE_RMDIR: i32 = 0x0000_0010;
    const SHCNE_RENAMEFOLDER: i32 = 0x0002_0000;
    /// The notification's message to our watching window.
    const WM_SHELL_CHANGED: u32 = WM_APP + 0x69;
    /// The formats a drop target sets on the data object to say what it did (Shell Clipboard
    /// Formats): an optimized move (Explorer's, on any drive) answers "none" to the drag, so
    /// the source doesn't delete the file the target already moved, and says "move" here.
    const PERFORMED: &str = "Performed DropEffect";
    const LOGICAL_PERFORMED: &str = "Logical Performed DropEffect";
    /// How long a dropped file is watched while it is still there: a target that said it moves
    /// it may be copying it to another drive first; one that said nothing may do so on its own
    /// thread.
    const MOVING_FOR: Duration = Duration::from_secs(30 * 60);
    const DROPPED_FOR: Duration = Duration::from_secs(60);
    /// How long the shell's word on where it went is waited for once the file is gone.
    const GONE_FOR: Duration = Duration::from_secs(3);

    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);
    const IID_IDATAOBJECT: Guid = Guid(0x0000_010e, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

    #[repr(C)]
    struct NotifyEntry {
        pidl: *const c_void,
        recursive: i32,
    }

    #[repr(C)]
    struct FormatEtc {
        cf: u16,
        ptd: *mut c_void,
        aspect: u32,
        lindex: i32,
        tymed: u32,
    }

    #[repr(C)]
    struct StgMedium {
        tymed: u32,
        handle: *mut c_void,
        unk_for_release: *mut c_void,
    }

    /// IDataObject's vtable up to GetData (index 3), all we call.
    #[repr(C)]
    struct DataObjectVtbl {
        _query_interface: usize,
        _add_ref: usize,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        get_data:
            unsafe extern "system" fn(*mut c_void, *const FormatEtc, *mut StgMedium) -> HResult,
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ILCreateFromPathW(path: *const u16) -> *mut c_void;
        fn ILFree(pidl: *mut c_void);
        fn ILClone(pidl: *const c_void) -> *mut c_void;
        fn ILRemoveLastID(pidl: *mut c_void) -> i32;
        fn ILFindLastID(pidl: *const c_void) -> *mut c_void;
        fn ILIsParent(parent: *const c_void, child: *const c_void, immediate: i32) -> i32;
        fn SHCreateDataObject(
            folder: *const c_void,
            count: u32,
            items: *const *const c_void,
            inner: *mut c_void,
            riid: *const Guid,
            out: *mut *mut c_void,
        ) -> HResult;
        fn SHDoDragDrop(
            hwnd: HWND,
            data: *mut c_void,
            source: *mut c_void,
            effects: u32,
            effect: *mut u32,
        ) -> HResult;
        fn SHGetSpecialFolderLocation(hwnd: HWND, csidl: i32, pidl: *mut *mut c_void) -> HResult;
        fn SHChangeNotifyRegister(
            hwnd: HWND,
            sources: i32,
            events: i32,
            msg: u32,
            count: i32,
            entries: *const NotifyEntry,
        ) -> u32;
        fn SHChangeNotifyDeregister(id: u32) -> i32;
        fn SHChangeNotification_Lock(
            change: *mut c_void,
            pid: u32,
            pidls: *mut *mut *mut c_void,
            event: *mut i32,
        ) -> *mut c_void;
        fn SHChangeNotification_Unlock(lock: *mut c_void) -> i32;
        fn SHGetPathFromIDListEx(pidl: *const c_void, path: *mut u16, len: u32, opts: i32) -> i32;
    }
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn ReleaseStgMedium(medium: *mut StgMedium);
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalLock(h: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(h: *mut c_void) -> i32;
        fn GlobalSize(h: *mut c_void) -> usize;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClipboardFormatW(name: *const u16) -> u32;
    }

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        s.encode_wide().chain(Some(0)).collect()
    }

    /// What the shell said happened to a file or folder, as paths.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(super) enum Seen {
        Renamed(PathBuf, PathBuf),
        Created(PathBuf),
        Deleted(PathBuf),
    }

    thread_local! {
        /// What this drag's watch saw (one drag per thread).
        static SEEN: RefCell<Vec<Seen>> = const { RefCell::new(Vec::new()) };
    }

    /// Two paths name the same file: Windows' names don't tell case apart.
    fn same(a: &Path, b: &Path) -> bool {
        let norm = |p: &Path| {
            p.to_string_lossy()
                .replace('/', "\\")
                .trim_end_matches('\\')
                .to_lowercase()
        };
        norm(a) == norm(b)
    }

    /// `path` without the `\\?\` that canonicalize puts before it (the shell's paths have none).
    pub(super) fn plain(path: PathBuf) -> PathBuf {
        let s = path.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            PathBuf::from(format!(r"\\{rest}"))
        } else if let Some(rest) = s.strip_prefix(r"\\?\") {
            PathBuf::from(rest)
        } else {
            path
        }
    }

    /// In a drive's Recycle Bin (`$Recycle.Bin`): thrown away, not put somewhere to open.
    pub(super) fn in_recycle_bin(path: &Path) -> bool {
        path.components().any(|c| {
            c.as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case("$Recycle.Bin")
        })
    }

    /// Where `original` went, from what the shell saw: renamed or moved on its drive (one
    /// notification with both paths, followed as often as it moved), or, gone from its place,
    /// the one file of its name made elsewhere meanwhile (a move to another drive copies then
    /// deletes). None while nothing says, or when two places could be it.
    pub(super) fn followed(original: &Path, seen: &[Seen]) -> Option<PathBuf> {
        let mut at = original.to_path_buf();
        let (mut renamed, mut deleted) = (false, false);
        for s in seen {
            match s {
                Seen::Renamed(from, to) if same(from, &at) => {
                    at = to.clone();
                    renamed = true;
                }
                Seen::Deleted(p) if same(p, original) => deleted = true,
                _ => {}
            }
        }
        if renamed {
            return Some(at);
        }
        if !deleted {
            return None;
        }
        let name = original.file_name()?.to_string_lossy().to_lowercase();
        let mut made = seen.iter().filter_map(|s| match s {
            Seen::Created(p)
                if !same(p, original)
                    && p.file_name()
                        .is_some_and(|n| n.to_string_lossy().to_lowercase() == name) =>
            {
                Some(p)
            }
            _ => None,
        });
        let first = made.next()?;
        if made.any(|p| !same(p, first)) {
            return None;
        }
        Some(first.clone())
    }

    /// The shell's path of an item, if it is one on a disk.
    fn path_of(pidl: *const c_void) -> Option<PathBuf> {
        if pidl.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 32_768];
        // SAFETY: `pidl` is the shell's, valid while its notification is locked; `buf` is as
        // long as said.
        let ok = unsafe { SHGetPathFromIDListEx(pidl, buf.as_mut_ptr(), buf.len() as u32, 0) };
        let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
        (ok != 0 && len > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len])))
    }

    /// The watching window's procedure: each notification, as paths, into [`SEEN`].
    unsafe extern "system" fn watch_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg != WM_SHELL_CHANGED {
            // SAFETY: the system's default for every other message.
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        let mut pidls: *mut *mut c_void = std::ptr::null_mut();
        let mut event = 0i32;
        // SAFETY: a new-delivery notification: wParam its handle, lParam the process to lock
        // it for; the two items read before it is unlocked.
        unsafe {
            let lock = SHChangeNotification_Lock(
                wparam as *mut c_void,
                lparam as u32,
                &mut pidls,
                &mut event,
            );
            if lock.is_null() || pidls.is_null() {
                return 0;
            }
            let item = |i: usize| path_of(*pidls.add(i));
            // The low bits: the event (the high one says it came from the disk).
            let seen = match event & 0x7FFF_FFFF {
                SHCNE_RENAMEITEM | SHCNE_RENAMEFOLDER => {
                    item(0).zip(item(1)).map(|(a, b)| Seen::Renamed(a, b))
                }
                SHCNE_CREATE | SHCNE_MKDIR => item(0).map(Seen::Created),
                SHCNE_DELETE | SHCNE_RMDIR => item(0).map(Seen::Deleted),
                _ => None,
            };
            SHChangeNotification_Unlock(lock);
            if let Some(s) = seen {
                tracing::debug!("drag out: the shell saw {s:?}");
                SEEN.with(|v| v.borrow_mut().push(s));
            }
        }
        0
    }

    /// A hidden window of the drag's thread, told by the shell of every file renamed, made or
    /// deleted through it (the whole namespace: a move goes anywhere).
    struct Watch {
        hwnd: HWND,
        id: u32,
    }

    impl Watch {
        fn start() -> Option<Watch> {
            static CLASS: std::sync::Once = std::sync::Once::new();
            let class: Vec<u16> = "mdm-drag-out-watch\0".encode_utf16().collect();
            // SAFETY: a class with our procedure, registered once; a message-only window of
            // this thread, destroyed in Drop (or below when the shell won't watch); the desktop's
            // item list freed once registered (the shell keeps its own copy).
            unsafe {
                let module = GetModuleHandleW(std::ptr::null());
                CLASS.call_once(|| {
                    let mut wc: WNDCLASSW = zeroed();
                    wc.lpfnWndProc = Some(watch_proc);
                    wc.hInstance = module;
                    wc.lpszClassName = class.as_ptr();
                    RegisterClassW(&wc);
                });
                let hwnd = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    std::ptr::null(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    std::ptr::null_mut(),
                    module,
                    std::ptr::null(),
                );
                if hwnd.is_null() {
                    return None;
                }
                let mut desktop = std::ptr::null_mut();
                // CSIDL_DESKTOP (0): the namespace's root.
                if SHGetSpecialFolderLocation(std::ptr::null_mut(), 0, &mut desktop) < 0 {
                    DestroyWindow(hwnd);
                    return None;
                }
                let entry = NotifyEntry {
                    pidl: desktop,
                    recursive: 1,
                };
                let id = SHChangeNotifyRegister(
                    hwnd,
                    SHCNRF_SHELL_LEVEL | SHCNRF_NEW_DELIVERY,
                    SHCNE_RENAMEITEM
                        | SHCNE_RENAMEFOLDER
                        | SHCNE_CREATE
                        | SHCNE_MKDIR
                        | SHCNE_DELETE
                        | SHCNE_RMDIR,
                    WM_SHELL_CHANGED,
                    1,
                    &entry,
                );
                ILFree(desktop);
                if id == 0 {
                    DestroyWindow(hwnd);
                    return None;
                }
                SEEN.with(|v| v.borrow_mut().clear());
                Some(Watch { hwnd, id })
            }
        }

        /// Wait up to `wait` for messages, and hand every one of this thread's to its window.
        fn pump(&self, wait: Duration) {
            // SAFETY: waits on no handle, then the thread's own message loop.
            unsafe {
                MsgWaitForMultipleObjects(
                    0,
                    std::ptr::null(),
                    0,
                    wait.as_millis() as u32,
                    QS_ALLINPUT,
                );
                let mut msg: MSG = zeroed();
                while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }

    impl Drop for Watch {
        fn drop(&mut self) {
            // SAFETY: what `start` registered and made, on the same thread.
            unsafe {
                SHChangeNotifyDeregister(self.id);
                DestroyWindow(self.hwnd);
            }
            SEEN.with(|v| v.borrow_mut().clear());
        }
    }

    /// The shell's data object for files: what Explorer itself drags (the files, their items,
    /// the drag image), and where a drop target says what it did.
    struct DataObject(*mut c_void);

    impl DataObject {
        fn of(paths: &[PathBuf]) -> Option<DataObject> {
            let free = |pidls: Vec<*mut c_void>| {
                // SAFETY: item lists made by ILCreateFromPathW below, freed once.
                pidls.into_iter().for_each(|p| unsafe { ILFree(p) })
            };
            // SAFETY: the item lists made from NUL-terminated paths (and their folder's) are
            // freed once the data object has its own copies; `out` receives an IDataObject we
            // release in Drop.
            unsafe {
                let mut pidls = Vec::with_capacity(paths.len());
                for p in paths {
                    let w = wide(p.as_os_str());
                    let pidl = ILCreateFromPathW(w.as_ptr());
                    if pidl.is_null() {
                        free(pidls);
                        return None;
                    }
                    pidls.push(pidl);
                }
                let folder = ILClone(*pidls.first()?);
                if folder.is_null() {
                    free(pidls);
                    return None;
                }
                ILRemoveLastID(folder);
                // Files of one folder, as Explorer's own drags give them: the folder, and each
                // file within it. Files of several folders (the list shows every category's):
                // the desktop, the namespace's root, and each file's whole path from there.
                let one_folder = pidls.iter().all(|p| ILIsParent(folder, *p, 1) != 0);
                let (root, items): (*mut c_void, Vec<*const c_void>) = if one_folder {
                    let items = pidls.iter().map(|p| ILFindLastID(*p) as *const c_void);
                    (folder, items.collect())
                } else {
                    ILFree(folder);
                    let mut desktop = std::ptr::null_mut();
                    // CSIDL_DESKTOP (0).
                    if SHGetSpecialFolderLocation(std::ptr::null_mut(), 0, &mut desktop) < 0 {
                        free(pidls);
                        return None;
                    }
                    let items = pidls.iter().map(|p| *p as *const c_void);
                    (desktop, items.collect())
                };
                let mut out = std::ptr::null_mut();
                let hr = SHCreateDataObject(
                    root,
                    items.len() as u32,
                    items.as_ptr(),
                    std::ptr::null_mut(),
                    &IID_IDATAOBJECT,
                    &mut out,
                );
                ILFree(root);
                free(pidls);
                (hr >= 0 && !out.is_null()).then_some(DataObject(out))
            }
        }

        /// A drop effect the drop target set on it, under the format `name`.
        fn effect(&self, name: &str) -> Option<u32> {
            let w = wide(std::ffi::OsStr::new(name));
            // SAFETY: GetData through the object's vtable with a FORMATETC for an HGLOBAL; the
            // medium is read under its lock and released.
            unsafe {
                let cf = RegisterClipboardFormatW(w.as_ptr());
                if cf == 0 {
                    return None;
                }
                let fmt = FormatEtc {
                    cf: cf as u16,
                    ptd: std::ptr::null_mut(),
                    aspect: 1,
                    lindex: -1,
                    tymed: 1,
                };
                let mut medium: StgMedium = zeroed();
                let vtbl = *(self.0 as *const *const DataObjectVtbl);
                if ((*vtbl).get_data)(self.0, &fmt, &mut medium) < 0 {
                    return None;
                }
                let mut value = None;
                if medium.tymed == 1 && GlobalSize(medium.handle) >= 4 {
                    let p = GlobalLock(medium.handle) as *const u32;
                    if !p.is_null() {
                        value = Some(p.read_unaligned());
                        GlobalUnlock(medium.handle);
                    }
                }
                ReleaseStgMedium(&mut medium);
                value
            }
        }

        fn release(&mut self) {
            if !self.0.is_null() {
                // SAFETY: our one reference, released once.
                unsafe {
                    let vtbl = *(self.0 as *const *const DataObjectVtbl);
                    ((*vtbl).release)(self.0);
                }
                self.0 = std::ptr::null_mut();
            }
        }
    }

    impl Drop for DataObject {
        fn drop(&mut self) {
            self.release();
        }
    }

    /// Files dropped somewhere: what it took to learn what became of them.
    pub(super) struct Dropped {
        /// Each file as it was given, and as the shell names it.
        files: Vec<(PathBuf, PathBuf)>,
        data: DataObject,
        watch: Option<Watch>,
        /// What the drag returned.
        effect: u32,
    }

    /// Drag `files` out of `hwnd` (on the drag's thread, OLE set up), offering a move, a copy and
    /// a link. Some when they were dropped.
    pub(super) fn drag(hwnd: HWND, files: &[PathBuf]) -> Result<Option<Dropped>, String> {
        let files = files
            .iter()
            .map(|f| Ok((f.clone(), plain(std::fs::canonicalize(f)?))))
            .collect::<Result<Vec<_>, std::io::Error>>()
            .map_err(|e| e.to_string())?;
        // Watched from before the drop: a move on the same drive is done before the drag ends.
        // MDM_TEST_NO_SHELL_WATCH=1 (debug builds, for checks): not watched, as when the shell
        // won't say, so a move is one MDM can't follow.
        let unwatched = cfg!(debug_assertions)
            && std::env::var_os("MDM_TEST_NO_SHELL_WATCH").is_some_and(|v| v == "1");
        let watch = if unwatched { None } else { Watch::start() };
        if watch.is_none() {
            tracing::warn!("drag out: the shell won't say where files go: a move isn't followed");
        }
        let named: Vec<PathBuf> = files.iter().map(|(_, f)| f.clone()).collect();
        let data = DataObject::of(&named).ok_or("the shell has no data object for the files")?;
        let mut effect = 0u32;
        // SAFETY: our window and data object; the shell makes the drop source and drag image,
        // and runs OLE's drag loop on this thread until the drop.
        let hr = unsafe {
            SHDoDragDrop(
                hwnd,
                data.0,
                std::ptr::null_mut(),
                DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK,
                &mut effect,
            )
        };
        if hr < 0 {
            return Err(format!("SHDoDragDrop failed, {hr:#010x}"));
        }
        if hr != DRAGDROP_S_DROP {
            return Ok(None);
        }
        tracing::info!(
            "drag out: {} dropped, effect {effect}, performed {:?}, logical {:?}",
            files.len(),
            data.effect(PERFORMED),
            data.effect(LOGICAL_PERFORMED)
        );
        Ok(Some(Dropped {
            files,
            data,
            watch,
            effect,
        }))
    }

    impl Dropped {
        /// What became of each file: `told` the ones moved (as they were given: where to, or
        /// that MDM can't learn where), nothing of those that stayed (a copy, a link, a drop
        /// that did nothing). Waits as long as a move may take, on the drag's thread.
        pub(super) fn follow(self, mut told: impl FnMut(PathBuf, DraggedOut)) {
            let since = Instant::now();
            // The files not settled yet, and since when each is gone from its place.
            let mut open: Vec<(PathBuf, PathBuf, Option<Instant>)> = self
                .files
                .iter()
                .map(|(given, file)| (given.clone(), file.clone(), None))
                .collect();
            while !open.is_empty() {
                match &self.watch {
                    Some(w) => w.pump(Duration::from_millis(250)),
                    None => std::thread::sleep(Duration::from_millis(250)),
                }
                let said = [
                    Some(self.effect),
                    self.data.effect(PERFORMED),
                    self.data.effect(LOGICAL_PERFORMED),
                ];
                let moving = said.iter().flatten().any(|e| e & DROPEFFECT_MOVE != 0);
                // A copy or a link, said so: the files stay.
                let kept = !moving
                    && said
                        .iter()
                        .flatten()
                        .any(|e| e & (DROPEFFECT_COPY | DROPEFFECT_LINK) != 0);
                if kept {
                    return;
                }
                let seen = SEEN.with(|v| v.borrow().clone());
                let waited = since.elapsed() > if moving { MOVING_FOR } else { DROPPED_FOR };
                open.retain_mut(|(given, file, gone)| {
                    if let Some(to) = followed(file, &seen) {
                        tracing::info!("drag out: a file was moved");
                        let out = if in_recycle_bin(&to) {
                            DraggedOut::MovedAway
                        } else {
                            DraggedOut::Moved(to)
                        };
                        told(given.clone(), out);
                        false
                    } else if std::fs::symlink_metadata(&*file).is_ok() {
                        *gone = None;
                        !waited
                    } else if gone.get_or_insert_with(Instant::now).elapsed() > GONE_FOR {
                        tracing::info!("drag out: a file was moved where the shell didn't say");
                        told(given.clone(), DraggedOut::MovedAway);
                        false
                    } else {
                        true
                    }
                });
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn p(s: &str) -> PathBuf {
            PathBuf::from(s)
        }

        /// A move on the same drive is one notification with both paths, followed however
        /// often the file moved; a move to another drive is a copy made there and the file
        /// deleted here; the Recycle Bin is no place to open.
        #[test]
        fn a_moved_file_is_followed_by_what_the_shell_saw() {
            let file = p(r"C:\Downloads\video.mp4");
            let moved = Seen::Renamed(file.clone(), p(r"C:\Movies\video.mp4"));
            assert_eq!(
                followed(&file, std::slice::from_ref(&moved)),
                Some(p(r"C:\Movies\video.mp4"))
            );
            // Case and separators don't matter (Windows' names).
            let other_case = Seen::Renamed(p(r"c:\downloads\VIDEO.mp4"), p(r"C:\Movies\video.mp4"));
            assert!(followed(&file, &[other_case]).is_some());
            // Moved again: its last place; a name taken there: the numbered one.
            let again = Seen::Renamed(p(r"C:\Movies\video.mp4"), p(r"C:\Old\video (2).mp4"));
            assert_eq!(
                followed(&file, &[moved.clone(), again]),
                Some(p(r"C:\Old\video (2).mp4"))
            );
            // Another drive: made there, then deleted here.
            let made = Seen::Created(p(r"E:\Backup\video.mp4"));
            let deleted = Seen::Deleted(file.clone());
            assert_eq!(
                followed(&file, std::slice::from_ref(&made)),
                None,
                "still here"
            );
            assert_eq!(
                followed(&file, &[made.clone(), deleted.clone()]),
                Some(p(r"E:\Backup\video.mp4"))
            );
            // Two files of its name made meanwhile: can't tell which.
            let made2 = Seen::Created(p(r"F:\video.mp4"));
            assert_eq!(followed(&file, &[made, made2, deleted.clone()]), None);
            // Deleted, nothing of its name made: not known.
            assert_eq!(followed(&file, &[deleted]), None);
            // Other files' changes say nothing.
            let others = [
                Seen::Renamed(p(r"C:\Downloads\a.zip"), p(r"C:\b.zip")),
                Seen::Deleted(p(r"C:\Downloads\a.zip")),
            ];
            assert_eq!(followed(&file, &others), None);
            assert!(in_recycle_bin(&p(
                r"C:\$Recycle.Bin\S-1-5-21-1\$RAB12CD.mp4"
            )));
            assert!(!in_recycle_bin(&p(r"C:\Movies\video.mp4")));
        }

        #[test]
        fn canonical_paths_as_the_shell_writes_them() {
            assert_eq!(
                plain(p(r"\\?\C:\Downloads\a.zip")),
                p(r"C:\Downloads\a.zip")
            );
            assert_eq!(
                plain(p(r"\\?\UNC\server\share\a.zip")),
                p(r"\\server\share\a.zip")
            );
            assert_eq!(plain(p(r"C:\a.zip")), p(r"C:\a.zip"));
        }
    }
}

/// The key of Windows' "Choose your app mode" (`AppsUseLightTheme`), under HKEY_CURRENT_USER.
/// For tests, `MDM_PERSONALIZE_KEY` names another key to read it from (and to watch), so a check
/// can switch the mode MDM sees without touching the system's.
fn personalize_key() -> String {
    std::env::var("MDM_PERSONALIZE_KEY")
        .ok()
        .filter(|k| !k.trim().is_empty())
        .unwrap_or_else(|| r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize".into())
}

/// Windows' "Choose your app mode": true when apps should be dark (`AppsUseLightTheme` = 0).
/// Missing value (older Windows): light. A registry read, which can wait for seconds (#719): for
/// a thread other than the window's (`lookwatch`).
pub fn apps_use_dark() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let key: Vec<u16> = personalize_key().encode_utf16().chain([0]).collect();
    let name: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    let mut value: u32 = 1;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: plain registry read into a u32 of the stated size.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut value as *mut u32 as *mut c_void,
            &mut size,
        )
    };
    rc == 0 && value == 0
}

/// Windows' accent colour and its shades, from the personalisation settings (`AccentPalette`:
/// 8 colours of 4 bytes, R G B and an unused byte, lightest first: Light3, Light2, Light1, the
/// accent, Dark1, Dark2, Dark3, and one more). None when Windows has none (older versions).
pub fn accent_palette() -> Option<[[u8; 3]; 7]> {
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW,
    };
    let key: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent\0"
        .encode_utf16()
        .collect();
    let name: Vec<u16> = "AccentPalette\0".encode_utf16().collect();
    let mut bytes = [0u8; 32];
    let mut size = bytes.len() as u32;
    // SAFETY: a registry read into a 32-byte buffer of the stated size.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_BINARY,
            std::ptr::null_mut(),
            bytes.as_mut_ptr() as *mut c_void,
            &mut size,
        )
    };
    (rc == 0 && size >= 28).then(|| crate::native::accent_palette_bytes(&bytes))
}

/// Waits for a change to what the theme follows in the registry (#719): the app mode
/// ([`personalize_key`]), the accent colour, high contrast and the system colours, each key
/// watched with `RegNotifyChangeKeyValue`. Opened, armed and waited on by `lookwatch`'s thread,
/// never the window's: those calls can wait as long as a read.
pub struct LookKeys {
    /// The keys open for watching and the event each signals (HKEYs and HANDLEs, kept as numbers
    /// so the watcher can be moved to its thread).
    keys: Vec<(isize, isize)>,
    /// Their notifications are registered (each fires once, and is registered again then).
    armed: bool,
}

impl LookKeys {
    /// The keys that exist (the accent's is missing on older Windows).
    pub fn open() -> Self {
        use windows_sys::Win32::System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, RegCloseKey, RegOpenKeyExW,
        };
        use windows_sys::Win32::System::Threading::CreateEventW;
        let paths = [
            personalize_key(),
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent".into(),
            r"Control Panel\Accessibility\HighContrast".into(),
            r"Control Panel\Colors".into(),
        ];
        let keys = paths
            .iter()
            .filter_map(|p| {
                let wide: Vec<u16> = p.encode_utf16().chain([0]).collect();
                let mut h: HKEY = std::ptr::null_mut();
                // SAFETY: opens a key into `h`, closed in Drop (or below).
                let rc = unsafe {
                    RegOpenKeyExW(HKEY_CURRENT_USER, wide.as_ptr(), 0, KEY_NOTIFY, &mut h)
                };
                if rc != 0 {
                    return None;
                }
                // SAFETY: an unnamed auto-reset event, not signalled; closed in Drop.
                let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
                if event.is_null() {
                    // SAFETY: the key just opened, closed once.
                    unsafe { RegCloseKey(h) };
                    return None;
                }
                Some((h as isize, event as isize))
            })
            .collect();
        LookKeys { keys, armed: false }
    }

    /// Wait until one of the keys changed, or `limit` passed (what the keys miss is read then).
    pub fn wait(&mut self, limit: std::time::Duration) {
        use windows_sys::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
        use windows_sys::Win32::System::Registry::{
            REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_THREAD_AGNOSTIC, RegNotifyChangeKeyValue,
        };
        use windows_sys::Win32::System::Threading::WaitForMultipleObjects;
        if self.keys.is_empty() {
            std::thread::sleep(limit);
            return;
        }
        let arm = |(key, event): (isize, isize)| {
            // SAFETY: an open key and its event; the notification is asynchronous, fires once and
            // ends when the key is closed.
            unsafe {
                RegNotifyChangeKeyValue(
                    key as _,
                    0,
                    REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_THREAD_AGNOSTIC,
                    event as _,
                    1,
                )
            };
        };
        if !self.armed {
            self.keys.iter().copied().for_each(arm);
            self.armed = true;
        }
        let events: Vec<HANDLE> = self.keys.iter().map(|&(_, e)| e as HANDLE).collect();
        let ms = limit.as_millis().min(u128::from(u32::MAX - 1)) as u32;
        // SAFETY: our own events, as many as the count says.
        let rc = unsafe { WaitForMultipleObjects(events.len() as u32, events.as_ptr(), 0, ms) };
        let fired = rc.wrapping_sub(WAIT_OBJECT_0) as usize;
        if let Some(&k) = self.keys.get(fired) {
            // Registered again before the read that follows, so a change during it is seen too.
            arm(k);
        }
    }
}

impl Drop for LookKeys {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Registry::RegCloseKey;
        for &(key, event) in &self.keys {
            // SAFETY: a key and an event made in `open`, each closed once.
            unsafe {
                RegCloseKey(key as _);
                CloseHandle(event as _);
            }
        }
    }
}

/// Whether the Recycle Bin of `file`'s drive takes a file of `size` bytes ([`bin_room`]).
pub fn bin_takes(file: &std::path::Path, size: u64) -> bool {
    bin_room(file).is_some_and(|room| size <= room)
}

/// The largest file the Recycle Bin of `file`'s drive takes, in bytes, with a margin; None when
/// it takes none. From the drive and its settings (the bin's Properties, per drive, and Group
/// Policy), because the shell can't be asked: a file bigger than the bin may hold is announced
/// to `IFileOperation`'s progress sink as a recycle, then deleted for good (#2661, seen in
/// Windows 10 22H2), and so is any file on a drive whose bin is turned off. Asked before every
/// recycle ([`recycle`], the file's size on the disk) and by the delete question
/// (`crate::trash::Bins`, the list's). It reads the drive's kind, name and size and the
/// registry, never the file; a setting it can't read leaves the decision to the shell, whose
/// result [`recycle`] checks after.
pub fn bin_room(file: &std::path::Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Prefix};
    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW,
    };
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    const DRIVE_FIXED: u32 = 3;
    const POLICY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
    let path = std::path::absolute(file).ok()?;
    // A drive letter's path (`C:\`, `\\?\C:\`) only: a network path (`\\server\share`,
    // `\\?\UNC\`) has no bin, and isn't asked (a server that doesn't answer would hold the
    // window).
    let Some(Component::Prefix(p)) = path.components().next() else {
        return None;
    };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = p.kind() else {
        return None;
    };
    // The drive letter's own kind first, from Windows' table of drives: a mapped network drive
    // (`Z:\`) is told here, before anything below looks along the path, which on such a drive
    // asks its server (and waits for one that is down, on the window's thread).
    let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
    // SAFETY: a NUL-terminated root, `C:\`.
    if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED {
        return None;
    }
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // The volume the file is on: its mount path (`C:\`, or the folder another drive is mounted
    // in, whose kind is that drive's), and its name, `\\?\Volume{guid}\`, under whose `{guid}`
    // the bin's settings are kept.
    let mut mount = [0u16; 1024];
    // SAFETY: NUL-terminated input; the output buffer's length passed in characters.
    if unsafe { GetVolumePathNameW(wide.as_ptr(), mount.as_mut_ptr(), mount.len() as u32) } == 0 {
        return None;
    }
    // The volume's own kind too: a USB stick or a CD mounted into a folder of a fixed drive
    // has no bin.
    // SAFETY: `mount` is NUL-terminated (filled above).
    if unsafe { GetDriveTypeW(mount.as_ptr()) } != DRIVE_FIXED {
        return None;
    }
    let mut volume = [0u16; 64];
    // SAFETY: as above.
    let named = unsafe {
        GetVolumeNameForVolumeMountPointW(mount.as_ptr(), volume.as_mut_ptr(), volume.len() as u32)
    } != 0;
    let mut drive_bytes = 0u64;
    // SAFETY: `mount` is NUL-terminated; one u64 out, the others not asked.
    let sized = unsafe {
        GetDiskFreeSpaceExW(
            mount.as_ptr(),
            std::ptr::null_mut(),
            &mut drive_bytes,
            std::ptr::null_mut(),
        )
    } != 0;
    let end = volume.iter().position(|&c| c == 0).unwrap_or(volume.len());
    let name = String::from_utf16_lossy(&volume[..end]);
    // A drive letter with no volume of its own (`subst`, which has no Recycle Bin): the
    // shell would delete for good.
    let guid = match (named, name.find('{'), name.find('}')) {
        (true, Some(start), Some(stop)) if start < stop => &name[start..=stop],
        _ => return None,
    };
    let settings =
        format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{guid}");
    let setting = |name: &str| reg_dword_in(HKEY_CURRENT_USER, &settings, name);
    let policy = |name: &str| {
        reg_dword_in(HKEY_CURRENT_USER, POLICY, name)
            .or_else(|| reg_dword_in(HKEY_LOCAL_MACHINE, POLICY, name))
    };
    bin_room_from(BinSettings {
        policy_off: policy("NoRecycleFiles") == Some(1),
        policy_percent: policy("RecycleBinSize"),
        nuke: setting("NukeOnDelete") == Some(1),
        max_mb: setting("MaxCapacity"),
        drive_bytes: sized.then_some(drive_bytes),
    })
}

/// A drive's Recycle Bin settings, as [`bin_room_from`] weighs them.
#[derive(Clone, Copy, Debug, Default)]
pub struct BinSettings {
    /// Group Policy's "Do not move deleted files to the Recycle Bin" (`NoRecycleFiles` = 1).
    pub policy_off: bool,
    /// Group Policy's "Maximum allowed Recycle Bin size", a percentage of the drive.
    pub policy_percent: Option<u32>,
    /// The drive's "Don't move files to the Recycle Bin" (`NukeOnDelete` = 1).
    pub nuke: bool,
    /// The drive's "Custom size", in MB (`MaxCapacity`).
    pub max_mb: Option<u32>,
    /// The drive's size.
    pub drive_bytes: Option<u64>,
}

/// The largest file a Recycle Bin with `s` is trusted to take, in bytes (None: none, it deletes
/// for good). The policy comes first, then the drive's own settings; a drive whose size isn't
/// set yet has Windows' starting size: a tenth of the drive's first 40 GB and a twentieth of the
/// rest (a 40 GB drive in Windows 10 22H2 starts at 4042 MB). A drive size that can't be read
/// leaves it to the shell (no limit here), whose result [`recycle`] checks after.
///
/// With a margin, because this size is the only guard (the shell announces a too-big file as a
/// recycle): a file over nine tenths of a size that is set (the policy's, `MaxCapacity`) counts
/// as going for good, and over four fifths of Windows' starting size, which is worked out here
/// rather than read. A file near the limit is the one a rounding or a wrong guess would lose;
/// told "for good" beforehand, the user can still say No.
pub fn bin_room_from(s: BinSettings) -> Option<u64> {
    const MB: u64 = 1024 * 1024;
    const FIRST: u64 = 40 * 1024 * MB;
    if s.policy_off || s.nuke {
        return None;
    }
    let set = |room: u64| room / 10 * 9;
    if let Some(p) = s.policy_percent {
        return Some(
            s.drive_bytes
                .map_or(u64::MAX, |d| set(d / 100 * u64::from(p.min(100)))),
        );
    }
    if let Some(mb) = s.max_mb {
        return Some(set(u64::from(mb) * MB));
    }
    Some(s.drive_bytes.map_or(u64::MAX, |d| {
        (d.min(FIRST) / 10 + d.saturating_sub(FIRST) / 20) / 5 * 4
    }))
}

/// Send `file` to the Recycle Bin, silently (no question, no progress, no error box), and only
/// there (`crate::trash`: a deleted download's finished file, an archive after extracting).
/// Ok(true) when it went; Ok(false) when the shell would have deleted it for good instead (the
/// bin turned off for its drive, the file bigger than the bin may hold, a drive with no bin):
/// that delete is never started and the file stays. `SHFileOperationW` with `FOF_ALLOWUNDO`
/// and `FOF_NOCONFIRMATION` deleted such a file for good and still answered success. Three
/// checks, so none of them alone decides: the bin's settings before ([`bin_takes`]); the
/// shell's `IFileOperation`, which tells a progress sink whether each delete is a recycle
/// ([`RecycleOnly`]: a drive with no bin, a turned-off one); and after, whether the bin holds
/// the file (an error when it doesn't, never "recycled"). It runs on a thread of its own, in a
/// single-threaded apartment as `IFileOperation` asks, whatever the caller's thread has made
/// of COM.
pub fn recycle(file: &std::path::Path) -> std::io::Result<bool> {
    use std::os::windows::ffi::OsStrExt;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    };
    use windows::Win32::UI::Shell::{
        FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FileOperation,
        IFileOperation, IFileOperationProgressSink, IShellItem, SHCreateItemFromParsingName,
    };
    let path = std::path::absolute(file)?;
    // A file bigger than the bin may hold is still announced as a recycle (#2661): its settings
    // say it first.
    if !bin_takes(&path, std::fs::metadata(&path)?.len()) {
        return Ok(false);
    }
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let refused = Arc::new(AtomicBool::new(false));
    let lost = Arc::new(AtomicBool::new(false));
    let perform = || -> windows::core::Result<()> {
        // SAFETY: COM objects made and used on this thread only, inside its apartment; `wide`
        // is a NUL-terminated path alive through the calls.
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
            op.SetOperationFlags(FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT)?;
            let sink: IFileOperationProgressSink =
                RecycleOnly(refused.clone(), lost.clone()).into();
            let cookie = op.Advise(&sink)?;
            let item: IShellItem =
                SHCreateItemFromParsingName(windows::core::PCWSTR(wide.as_ptr()), None)?;
            let done = op
                .DeleteItem(&item, None)
                .and_then(|()| op.PerformOperations());
            let _ = op.Unadvise(cookie);
            done
        }
    };
    let outcome = std::thread::scope(|s| {
        s.spawn(|| {
            // SAFETY: COM for this new thread alone, closed below once every object is gone
            // (`perform` drops them before it returns).
            let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            init.ok().map_err(std::io::Error::from)?;
            let done = perform().map_err(std::io::Error::from);
            // SAFETY: pairs the successful CoInitializeEx above, on the same thread.
            unsafe { CoUninitialize() };
            done
        })
        .join()
    });
    let done = match outcome {
        Ok(done) => done,
        Err(_) => return Err(std::io::Error::other("the Recycle Bin's thread failed")),
    };
    let there = path.exists();
    if refused.load(Ordering::SeqCst) && there {
        return Ok(false);
    }
    if lost.load(Ordering::SeqCst) && !there {
        let why =
            // i18n: after "{file} could not be deleted from the disk: ": the file was meant for the Recycle Bin, but Windows erased it instead (it can't be restored)
            crate::i18n::t("Windows deleted it for good instead of moving it to the Recycle Bin");
        return Err(std::io::Error::other(why.to_owned()));
    }
    done?;
    if there {
        // i18n: after "{file} could not be deleted from the disk: ": the Recycle Bin didn't take the file, which is still in its folder
        let why = crate::i18n::t("the Recycle Bin didn't take it");
        return Err(std::io::Error::other(why.to_owned()));
    }
    Ok(true)
}

/// `IFileOperation`'s progress sink for [`recycle`]: a delete the shell would make for good
/// (no `TSF_DELETE_RECYCLE_IF_POSSIBLE` in `PreDeleteItem`'s flags) is stopped before it
/// starts (`E_ABORT`), and said in its first flag. After the delete, its second flag says a
/// file the bin didn't take (`PostDeleteItem` gives no item in the bin: deleted for good).
/// Everything else goes on.
#[windows_core::implement(windows::Win32::UI::Shell::IFileOperationProgressSink)]
struct RecycleOnly(
    std::sync::Arc<std::sync::atomic::AtomicBool>,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
);

/// Whether `PreDeleteItem`'s flags say the delete goes to the Recycle Bin.
pub fn delete_recycles(flags: u32) -> bool {
    use windows::Win32::UI::Shell::TSF_DELETE_RECYCLE_IF_POSSIBLE;
    flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 != 0
}

impl windows::Win32::UI::Shell::IFileOperationProgressSink_Impl for RecycleOnly_Impl {
    fn PreDeleteItem(
        &self,
        dwflags: u32,
        _psiitem: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
    ) -> windows_core::Result<()> {
        if delete_recycles(dwflags) {
            return Ok(());
        }
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        Err(windows::Win32::Foundation::E_ABORT.into())
    }
    fn StartOperations(&self) -> windows_core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _hrresult: windows_core::HRESULT) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(
        &self,
        _dwflags: u32,
        _psiitem: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
        _psznewname: &windows_core::PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        _dwflags: u32,
        _psiitem: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
        _psznewname: &windows_core::PCWSTR,
        _hrrename: windows_core::HRESULT,
        _psinewlycreated: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _dwflags: u32,
        _psiitem: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
        _psidestinationfolder: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
        _psznewname: &windows_core::PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _dwflags: u32,
        _psiitem: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
        _psidestinationfolder: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
        _psznewname: &windows_core::PCWSTR,
        _hrmove: windows_core::HRESULT,
        _psinewlycreated: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _dwflags: u32,
        _psiitem: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
        _psidestinationfolder: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
        _psznewname: &windows_core::PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _dwflags: u32,
        _psiitem: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
        _psidestinationfolder: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
        _psznewname: &windows_core::PCWSTR,
        _hrcopy: windows_core::HRESULT,
        _psinewlycreated: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostDeleteItem(
        &self,
        dwflags: u32,
        _psiitem: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
        hrdelete: windows_core::HRESULT,
        psinewlycreated: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
    ) -> windows_core::Result<()> {
        // A recycle names the file's new place in the bin; a delete for good names none. The
        // result code can't tell them apart: both answer COPYENGINE_S_DONT_PROCESS_CHILDREN.
        if hrdelete.is_ok() && psinewlycreated.is_null() {
            tracing::warn!(
                "the shell deleted a file for good instead of recycling it (flags {dwflags:#x}, {:#010x})",
                hrdelete.0
            );
            self.1.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        Ok(())
    }
    fn PreNewItem(
        &self,
        _dwflags: u32,
        _psidestinationfolder: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
        _psznewname: &windows_core::PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _dwflags: u32,
        _psidestinationfolder: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
        _psznewname: &windows_core::PCWSTR,
        _psztemplatename: &windows_core::PCWSTR,
        _dwfileattributes: u32,
        _hrnew: windows_core::HRESULT,
        _psinewitem: windows_core::Ref<windows::Win32::UI::Shell::IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _iworktotal: u32, _iworksofar: u32) -> windows_core::Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> windows_core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows_core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows_core::Result<()> {
        Ok(())
    }
}

/// Windows' "Animation effects" (Settings → Accessibility → Visual effects; Control Panel's
/// "Animate controls and elements inside windows"): whether motion inside windows is on
/// (#2188, as #2138 read it).
pub fn client_animations() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };
    let mut on: i32 = 1;
    // SAFETY: a read of a BOOL into the local above.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            &mut on as *mut i32 as *mut c_void,
            0,
        )
    };
    // Not answered: animations as Windows has them by default, on.
    ok == 0 || on != 0
}

/// Windows' high-contrast colours while high contrast is on (Settings → Accessibility →
/// Contrast themes): background, text, selection, selection's text, links, greyed text. None
/// while it is off.
pub fn high_contrast_colors() -> Option<[egui::Color32; 6]> {
    use windows_sys::Win32::Graphics::Gdi::{
        COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_HOTLIGHT, COLOR_WINDOW,
        COLOR_WINDOWTEXT, GetSysColor,
    };
    use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW};
    // SAFETY: HIGHCONTRASTW is plain data; its size is set as the call requires.
    let mut hc: HIGHCONTRASTW = unsafe { zeroed() };
    hc.cbSize = size_of::<HIGHCONTRASTW>() as u32;
    // SAFETY: a read into the struct above, of the size it states.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            &mut hc as *mut HIGHCONTRASTW as *mut c_void,
            0,
        )
    };
    if ok == 0 || hc.dwFlags & HCF_HIGHCONTRASTON == 0 {
        return None;
    }
    let color = |i| {
        // SAFETY: a plain call; COLORREF is 0x00BBGGRR.
        let c = unsafe { GetSysColor(i) };
        egui::Color32::from_rgb(c as u8, (c >> 8) as u8, (c >> 16) as u8)
    };
    Some([
        color(COLOR_WINDOW),
        color(COLOR_WINDOWTEXT),
        color(COLOR_HIGHLIGHT),
        color(COLOR_HIGHLIGHTTEXT),
        color(COLOR_HOTLIGHT),
        color(COLOR_GRAYTEXT),
    ])
}

/// Sleep now (not hibernate: rundll32's SetSuspendState read its own window handle as
/// "hibernate"). `force`: don't let programs delay it. False when Windows refused.
pub fn sleep(force: bool) -> bool {
    use windows_sys::Win32::System::Power::SetSuspendState;
    // SAFETY: a plain call; FALSE / force / FALSE (no wake events disabled). Each is a BOOLEAN
    // (one byte, u8 in windows-sys), the result too.
    unsafe { SetSuspendState(0, u8::from(force), 0) != 0 }
}

/// Is this screen point (a saved window's corner, in points) on a monitor now? A window put
/// back where a since-removed screen was would open out of sight.
pub fn on_a_screen(x: i32, y: i32) -> bool {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};
    // SAFETY: a plain query.
    !unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) }.is_null()
}

/// The monitors in screen pixels (each one's rect and work area, [left, top, right, bottom]),
/// the primary first.
pub fn screens() -> Vec<([i32; 4], [i32; 4])> {
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    };
    const MONITORINFOF_PRIMARY: u32 = 1;
    type Found = Vec<(bool, [i32; 4], [i32; 4])>;
    unsafe extern "system" fn cb(
        mon: HMONITOR,
        _dc: HDC,
        _rc: *mut RECT,
        lparam: LPARAM,
    ) -> windows_sys::core::BOOL {
        let rect = |r: RECT| [r.left, r.top, r.right, r.bottom];
        // SAFETY: lparam is the Vec below, alive for the enumeration; mi is a writable local.
        unsafe {
            let found = &mut *(lparam as *mut Found);
            let mut mi: MONITORINFO = zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(mon, &mut mi) != 0 {
                found.push((
                    mi.dwFlags & MONITORINFOF_PRIMARY != 0,
                    rect(mi.rcMonitor),
                    rect(mi.rcWork),
                ));
            }
        }
        1
    }
    let mut found: Found = Vec::new();
    // SAFETY: the callback only pushes to `found`, which outlives the call.
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(cb),
            &mut found as *mut Found as LPARAM,
        );
    }
    // The primary first (a stable sort keeps the others' order).
    found.sort_by_key(|(primary, ..)| !primary);
    found.into_iter().map(|(_, r, w)| (r, w)).collect()
}

/// Our window titled `title`: its rect in screen pixels ([left, top, right, bottom]) and
/// whether it is visible. None while it is minimized (its rect is then the taskbar's icon's).
pub fn window_rect(title: &str) -> Option<([i32; 4], bool)> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsIconic, IsWindowVisible};
    let hwnd = find_own_window(title)?;
    let mut r: RECT = unsafe { zeroed() };
    // SAFETY: plain queries about our own window; r is a writable local.
    let (got, visible, minimized) = unsafe {
        (
            GetWindowRect(hwnd, &mut r) != 0,
            IsWindowVisible(hwnd) != 0,
            IsIconic(hwnd) != 0,
        )
    };
    (got && !minimized).then_some(([r.left, r.top, r.right, r.bottom], visible))
}

/// Our window titled `title` moved to screen pixel (x, y), nothing else changed (its size, its
/// place among the windows, the focus). Moved onto a screen of another scale, Windows gives it
/// that scale (WM_DPICHANGED), which resizes it.
pub fn move_window(title: &str, x: i32, y: i32) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SWP_NOOWNERZORDER, SWP_NOSIZE};
    let Some(hwnd) = find_own_window(title) else {
        return false;
    };
    // SAFETY: our own window, on its thread.
    unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        ) != 0
    }
}

/// Whether an assistive technology (a screen reader, a UI Automation client) is listening to
/// this desktop's windows now (#131): the windows then keep their accessibility tree ready, so
/// a window read for the first time answers with its contents at once.
pub fn assistive_technology_listening() -> bool {
    // SAFETY: a plain query, no arguments.
    unsafe { windows_sys::Win32::UI::Accessibility::UiaClientsAreListening() != 0 }
}

/// Rows a notch of the mouse wheel scrolls (Mouse settings → "lines to scroll at a time", 3
/// unless changed); None when it is set to a screen at a time.
pub fn wheel_lines() -> Option<f32> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETWHEELSCROLLLINES, SystemParametersInfoW,
    };
    let mut lines: u32 = 3;
    // SAFETY: a plain query into a u32 it writes.
    let ok =
        unsafe { SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, (&raw mut lines).cast(), 0) };
    match lines {
        _ if ok == 0 => Some(3.0),
        // WHEEL_PAGESCROLL
        u32::MAX => None,
        n => Some(n as f32),
    }
}

/// Seconds since the last keyboard or mouse input anywhere ("limit while I'm using the
/// computer").
pub fn idle_seconds() -> u64 {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `info` is a LASTINPUTINFO with its size set, as the call requires.
    let (ok, now) = unsafe { (GetLastInputInfo(&mut info), GetTickCount()) };
    if ok == 0 {
        return 0;
    }
    u64::from(now.wrapping_sub(info.dwTime) / 1000)
}

/// Monotonic awake time in microseconds that excludes system sleep, hibernation, and Modern
/// Standby (`QueryUnbiasedInterruptTime`, 100 ns ticks -> us). Used for active download duration
/// (#2116) because `std::time::Instant` (QPC) can keep advancing while Windows sleeps.
pub fn awake_us() -> u64 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn QueryUnbiasedInterruptTime(unbiased_time: *mut u64) -> i32;
    }
    let mut ticks = 0u64;
    // SAFETY: `ticks` is a valid, aligned out-pointer for QueryUnbiasedInterruptTime.
    if unsafe { QueryUnbiasedInterruptTime(&mut ticks) } != 0 {
        ticks / 10
    } else {
        static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        EPOCH
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_micros() as u64
    }
}

// ---- pop-ups that wait (#1773, hold.rs) ---------------------------------------------------

/// The session is locked, as its lock and unlock were last heard ([`watch_session_lock`]).
static SESSION_LOCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Why MDM's pop-ups wait now: the session locked, what the shell says of the user (the state
/// Windows holds its own notifications by: `SHQueryUserNotificationState`), or a frameless
/// window in front filling its monitor (any monitor: [`foreground_full_screen`]). Free when
/// notifications are welcome, or when the shell can't say. Never waits: only the shell can take
/// long to answer, and it is asked beside the window ([`crate::hold::Question`]).
pub fn pop_ups_wait() -> crate::hold::Says {
    use crate::hold::{Busy, Question, Says};
    static SHELL: Question<fn() -> Option<Busy>> = Question::new(shell_says);
    if SESSION_LOCKED.load(std::sync::atomic::Ordering::Relaxed) {
        return Says::Busy(Busy::Away);
    }
    match SHELL.look(std::time::Instant::now()) {
        Says::Free | Says::NotYet if foreground_full_screen() => Says::Busy(Busy::FullScreen),
        says => says,
    }
}

/// What the shell says of the user. Waits for Explorer: 7 s when it doesn't answer (measured on
/// Windows 7, 10 and 11), and then says "busy" (Windows 11). Never on the window's thread.
fn shell_says() -> Option<crate::hold::Busy> {
    use windows_sys::Win32::UI::Shell::SHQueryUserNotificationState;
    let mut state = 0;
    // SAFETY: a plain query writing one i32 we own.
    let hr = unsafe { SHQueryUserNotificationState(&mut state) };
    if hr < 0 { None } else { busy_of(state) }
}

/// Whether the window in front fills its whole monitor without a frame: a game, a video or a
/// slide show full screen. The shell's state says so only for the main monitor (Windows 11 26200
/// answers "accepts notifications" with a full-screen window in front on another one), and
/// games are played on any. Not MDM's own windows, nor the desktop's or the taskbars'.
fn foreground_full_screen() -> bool {
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromWindow,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowRect, IsIconic, IsZoomed, WS_CAPTION,
    };
    // SAFETY: plain queries about the foreground window (any handle is accepted, a gone one
    // fails), writing into structures and buffers we own, with their sizes given.
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(fg, &mut pid);
        if pid == GetCurrentProcessId() {
            return false;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(fg, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        if matches!(
            class.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return false;
        }
        let mut window: RECT = zeroed();
        if GetWindowRect(fg, &mut window) == 0 {
            return false;
        }
        let monitor = MonitorFromWindow(fg, MONITOR_DEFAULTTONULL);
        if monitor.is_null() {
            return false;
        }
        let mut info: MONITORINFO = zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return false;
        }
        let style = GetWindowLongPtrW(fg, GWL_STYLE) as u32;
        fills_monitor(
            window,
            info.rcMonitor,
            style & WS_CAPTION == WS_CAPTION,
            IsZoomed(fg) != 0 || IsIconic(fg) != 0,
        )
    }
}

/// A window at `window` covers the whole monitor at `monitor`, without a title bar and not
/// maximized (a maximized window can cover a monitor that has no taskbar).
fn fills_monitor(window: RECT, monitor: RECT, captioned: bool, maximized: bool) -> bool {
    !captioned
        && !maximized
        && monitor.right > monitor.left
        && window.left <= monitor.left
        && window.top <= monitor.top
        && window.right >= monitor.right
        && window.bottom >= monitor.bottom
}

/// The shell's notification state as a reason to wait.
fn busy_of(state: i32) -> Option<crate::hold::Busy> {
    use crate::hold::Busy;
    use windows_sys::Win32::UI::Shell::{
        QUNS_BUSY, QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
    };
    match state {
        // The screen saver, the locked screen, or another user's session in front.
        QUNS_NOT_PRESENT => Some(Busy::Away),
        // A full-screen app or video in front (borderless games too), or presentation settings.
        QUNS_BUSY => Some(Busy::FullScreen),
        QUNS_RUNNING_D3D_FULL_SCREEN => Some(Busy::Game),
        QUNS_PRESENTATION_MODE => Some(Busy::Presentation),
        // QUNS_ACCEPTS_NOTIFICATIONS; QUNS_QUIET_TIME (the first hour after a new account's
        // first sign-in, which holds Windows' own tips, not a user at work); QUNS_APP (a Store
        // app in front, which is windowed on Windows 10 and 11); and whatever comes later.
        _ => None,
    }
}

/// The subclass that hears the session's lock and unlock on the main window.
const LOCK_SUBCLASS: usize = 0x10c;

/// What a lock or an unlock runs ([`watch_session_lock`]).
type OnLock = Box<dyn Fn()>;

thread_local! {
    /// Run when the session is locked or unlocked (wakes the window for its pop-ups).
    static ON_LOCK: std::cell::RefCell<Option<OnLock>> = const { std::cell::RefCell::new(None) };
}

/// Hear the session's lock and unlock (WM_WTSSESSION_CHANGE) on the main window
/// ([`set_main_window`]; call this after it, on its thread): [`pop_ups_wait`] knows at once, and
/// `changed` runs (a frame, for the windows that waited to show as soon as the user is back).
/// The shell's state says "not present" when locked too, but only when asked.
///
/// No appbar's ABN_FULLSCREENAPP either: the state is asked whenever a pop-up would open, so none
/// is missed; it would only tell the end of a full-screen app sooner than MDM's next look
/// (`hold::LOOK_EVERY`).
pub fn watch_session_lock(changed: impl Fn() + 'static) {
    use windows_sys::Win32::System::RemoteDesktop::{
        NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
    };
    let hwnd = MAIN_WINDOW.load(std::sync::atomic::Ordering::Relaxed);
    if hwnd == 0 {
        tracing::warn!("the session's lock isn't heard: no main window");
        return;
    }
    ON_LOCK.with(|c| *c.borrow_mut() = Some(Box::new(changed)));
    // SAFETY: the main window, made on this thread (eframe's creator runs on it); the proc lives
    // as long as the program. Windows stops the notifications when the window is destroyed.
    unsafe {
        SetWindowSubclass(hwnd as HWND, Some(lock_proc), LOCK_SUBCLASS, 0);
        if WTSRegisterSessionNotification(hwnd as HWND, NOTIFY_FOR_THIS_SESSION) == 0 {
            tracing::warn!("the session's lock isn't heard: WTSRegisterSessionNotification failed");
        }
    }
}

unsafe extern "system" fn lock_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
    };
    if msg == WM_WTSSESSION_CHANGE {
        let locked = match wparam as u32 {
            WTS_SESSION_LOCK => Some(true),
            WTS_SESSION_UNLOCK => Some(false),
            _ => None,
        };
        if let Some(locked) = locked {
            tracing::info!(
                "the session is {}",
                if locked { "locked" } else { "unlocked" }
            );
            SESSION_LOCKED.store(locked, std::sync::atomic::Ordering::Relaxed);
            ON_LOCK.with(|c| {
                if let Ok(c) = c.try_borrow()
                    && let Some(changed) = c.as_ref()
                {
                    changed();
                }
            });
        }
    }
    // SAFETY: the subclass's own arguments, passed on.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod pop_ups_wait_tests {
    use super::*;
    use crate::hold::Busy;
    use windows_sys::Win32::UI::Shell::{
        QUNS_ACCEPTS_NOTIFICATIONS, QUNS_APP, QUNS_BUSY, QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE,
        QUNS_QUIET_TIME, QUNS_RUNNING_D3D_FULL_SCREEN,
    };

    #[test]
    fn the_shell_s_states_that_hold_pop_ups() {
        assert_eq!(busy_of(QUNS_NOT_PRESENT), Some(Busy::Away));
        assert_eq!(busy_of(QUNS_BUSY), Some(Busy::FullScreen));
        assert_eq!(busy_of(QUNS_RUNNING_D3D_FULL_SCREEN), Some(Busy::Game));
        assert_eq!(busy_of(QUNS_PRESENTATION_MODE), Some(Busy::Presentation));
        for free in [QUNS_ACCEPTS_NOTIFICATIONS, QUNS_QUIET_TIME, QUNS_APP, 0, 99] {
            assert_eq!(busy_of(free), None, "{free}");
        }
    }

    #[test]
    fn a_frameless_window_over_its_whole_monitor_is_full_screen() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        // A second monitor up and to the left of the main one.
        let monitor = rect(-1919, -1083, 1, -3);
        assert!(fills_monitor(monitor, monitor, false, false));
        assert!(fills_monitor(
            rect(-1925, -1090, 7, 4),
            monitor,
            false,
            false
        ));
        // A window with a title bar, a maximized one, one short of the edge: not full screen.
        assert!(!fills_monitor(monitor, monitor, true, false));
        assert!(!fills_monitor(
            rect(-1927, -1091, 9, 5),
            monitor,
            false,
            true
        ));
        assert!(!fills_monitor(
            rect(-1919, -1083, 1, -43),
            monitor,
            false,
            false
        ));
    }

    /// The real call answers on this computer (whatever it says).
    #[test]
    fn the_shell_answers() {
        use windows_sys::Win32::UI::Shell::SHQueryUserNotificationState;
        let mut state = 0;
        // SAFETY: a plain query writing one i32 we own.
        let hr = unsafe { SHQueryUserNotificationState(&mut state) };
        assert!(hr >= 0, "{hr:#x}");
        assert!((1..=7).contains(&state), "{state}");
    }

    /// A real hidden window of this thread, sent what Windows sends: the lock holds pop-ups and
    /// wakes the window, the unlock lets them go.
    #[test]
    fn the_session_s_lock_is_heard() {
        use std::cell::Cell;
        use std::rc::Rc;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SendMessageW,
            WM_WTSSESSION_CHANGE, WNDCLASSW, WS_OVERLAPPEDWINDOW, WTS_SESSION_LOCK,
            WTS_SESSION_UNLOCK,
        };
        let class: Vec<u16> = "mdm-session-lock-test\0".encode_utf16().collect();
        let woke = Rc::new(Cell::new(0));
        // SAFETY: a class with the system's own procedure and a hidden window of it on this
        // thread, destroyed below; NUL-terminated strings; messages sent to it.
        unsafe {
            let mut wc: WNDCLASSW = zeroed();
            wc.lpfnWndProc = Some(DefWindowProcW);
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                -20000,
                -20000,
                200,
                100,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            assert!(!hwnd.is_null());
            let seen = woke.clone();
            ON_LOCK.with(|c| *c.borrow_mut() = Some(Box::new(move || seen.set(seen.get() + 1))));
            SetWindowSubclass(hwnd, Some(lock_proc), LOCK_SUBCLASS, 0);
            SendMessageW(hwnd, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK as WPARAM, 0);
            assert_eq!(pop_ups_wait(), crate::hold::Says::Busy(Busy::Away));
            assert_eq!(woke.get(), 1);
            SendMessageW(hwnd, WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK as WPARAM, 0);
            assert!(!SESSION_LOCKED.load(std::sync::atomic::Ordering::Relaxed));
            assert_eq!(woke.get(), 2);
            // Other session changes (a remote connection) change nothing.
            SendMessageW(hwnd, WM_WTSSESSION_CHANGE, 1, 0);
            assert_eq!(woke.get(), 2);
            DestroyWindow(hwnd);
        }
    }
}

// ---- taskbar progress (ITaskbarList3) -----------------------------------------------------
//
// windows-sys has no COM interface tables, so the three calls used are declared here in
// ITaskbarList3's vtable order: IUnknown (3), ITaskbarList (HrInit, AddTab, DeleteTab,
// ActivateTab, SetActiveAlt), ITaskbarList2 (MarkFullscreenWindow), ITaskbarList3
// (SetProgressValue, SetProgressState, …).

#[repr(C)]
struct TaskbarVtbl {
    _query_interface: usize,
    _add_ref: usize,
    _release: usize,
    hr_init: unsafe extern "system" fn(*mut c_void) -> i32,
    _add_tab: usize,
    _delete_tab: usize,
    _activate_tab: usize,
    _set_active_alt: usize,
    _mark_fullscreen_window: usize,
    set_progress_value: unsafe extern "system" fn(*mut c_void, HWND, u64, u64) -> i32,
    set_progress_state: unsafe extern "system" fn(*mut c_void, HWND, u32) -> i32,
}

/// The taskbar object, created on first use on the UI thread.
struct Taskbar {
    obj: *mut *const TaskbarVtbl,
}

thread_local! {
    static TASKBAR: std::cell::RefCell<Option<Taskbar>> = const { std::cell::RefCell::new(None) };
    static MAIN_TASKBAR: std::cell::RefCell<TaskbarProgress> = const { std::cell::RefCell::new(TaskbarProgress::new()) };
    // No borrow survives a shell call: its nested message loop can recreate a button.
    static TASKBAR_BUTTONS: std::cell::RefCell<(u64, std::collections::HashMap<isize, u64>)> = Default::default();
}

fn taskbar_button_created_message() -> u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW;
    static ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ID.get_or_init(|| {
        let name: Vec<u16> = "TaskbarButtonCreated\0".encode_utf16().collect();
        // SAFETY: a NUL-terminated string read during the call.
        unsafe { RegisterWindowMessageW(name.as_ptr()) }
    })
}

/// One window's taskbar progress. The cache belongs to the window, not the COM object:
/// two downloads (or the main window) can have the same fraction and still need an update.
/// Dropping it clears the indicator before the viewport goes away.
#[derive(Default)]
pub struct TaskbarProgress {
    window: isize,
    shown: crate::sysprogress::Shown,
    button_generation: u64,
}

impl TaskbarProgress {
    pub const fn new() -> Self {
        Self {
            window: 0,
            shown: crate::sysprogress::Shown::new(),
            button_generation: 0,
        }
    }

    pub fn window(&self) -> Option<isize> {
        (self.window != 0).then_some(self.window)
    }

    /// A vanished viewport has nothing to clear. Its old HWND may already belong to another
    /// window of this process, so do not send to it while forgetting the binding.
    pub fn window_gone(&mut self) {
        self.window = 0;
        self.shown.forget();
        self.button_generation = 0;
    }

    pub fn set_window(&mut self, window: isize) {
        self.set_window_with(window, write_taskbar_progress);
    }

    fn set_window_with(&mut self, window: isize, mut send: impl FnMut(isize, Option<u32>) -> bool) {
        if self.window != window {
            self.update_with(None, &mut send);
            self.window = window;
            self.shown.forget();
            self.button_generation = 0;
        }
    }

    /// Only changed values or recreated buttons reach the shell; failed calls are retried.
    pub fn update(&mut self, progress: Option<f64>) {
        self.update_with(progress, write_taskbar_progress);
    }

    fn update_with(
        &mut self,
        progress: Option<f64>,
        mut send: impl FnMut(isize, Option<u32>) -> bool,
    ) {
        // The main cache can be dropped after the notification storage during thread exit.
        let generation = TASKBAR_BUTTONS
            .try_with(|buttons| buttons.borrow().1.get(&self.window).copied().unwrap_or(0))
            .unwrap_or(0);
        if self.button_generation != generation {
            self.shown.forget();
            // Take the generation before send: a notification during COM must survive it.
            self.button_generation = generation;
        }
        if self.window != 0 {
            let window = self.window;
            self.shown.update(progress, |value| send(window, value));
        }
    }
}

impl Drop for TaskbarProgress {
    fn drop(&mut self) {
        self.update(None);
    }
}

/// Aggregate progress on the main window; per-download windows own their own cache and handle.
pub fn taskbar_progress(title: &str, progress: Option<f64>) {
    if let Some(hwnd) = find_own_window(title) {
        MAIN_TASKBAR.with_borrow_mut(|bar| {
            bar.set_window(hwnd as isize);
            bar.update(progress);
        });
    }
}

fn write_taskbar_progress(window: isize, value: Option<u32>) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::IsWindow;
    let hwnd = window as HWND;
    let mut pid = 0;
    // SAFETY: queries accepting any handle; pid is a writable local. A closed or foreign
    // window has no indicator of ours to clear, even if Windows recycled the bound handle.
    if unsafe { IsWindow(hwnd) } == 0
        || unsafe { GetWindowThreadProcessId(hwnd, &mut pid) } == 0
        || pid != unsafe { GetCurrentProcessId() }
    {
        return true;
    }
    use windows_sys::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows_sys::core::GUID;
    const CLSID_TASKBARLIST: GUID = GUID::from_u128(0x56fdf344_fd6d_11d0_958a_006097c9a090);
    const IID_ITASKBARLIST3: GUID = GUID::from_u128(0xea1afb91_9e28_4b86_90e9_9e9f8a5eefaf);
    const TBPF_NOPROGRESS: u32 = 0;
    const TBPF_NORMAL: u32 = 2;
    TASKBAR
        .try_with(|cell| {
            let mut slot = cell.borrow_mut();
            if slot.is_none() {
                let mut obj: *mut c_void = std::ptr::null_mut();
                // SAFETY: COM on the UI thread (a second CoInitializeEx is harmless); the out
                // pointer receives an ITaskbarList3 on success, checked before use.
                unsafe {
                    CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
                    let hr = CoCreateInstance(
                        &CLSID_TASKBARLIST,
                        std::ptr::null_mut(),
                        CLSCTX_INPROC_SERVER,
                        &IID_ITASKBARLIST3,
                        &mut obj,
                    );
                    if hr < 0 || obj.is_null() {
                        return false;
                    }
                    let tb = obj as *mut *const TaskbarVtbl;
                    ((**tb).hr_init)(obj);
                    *slot = Some(Taskbar { obj: tb });
                }
            }
            let Some(tb) = slot.as_mut() else {
                return false;
            };
            // SAFETY: `obj` is a live ITaskbarList3 (never released: it lives as long as the UI
            // thread); the calls match the vtable above.
            unsafe {
                let this = tb.obj as *mut c_void;
                match value {
                    Some(v) => {
                        let steps = u64::from(crate::sysprogress::STEPS);
                        ((**tb.obj).set_progress_state)(this, hwnd, TBPF_NORMAL) >= 0
                            && ((**tb.obj).set_progress_value)(this, hwnd, u64::from(v), steps) >= 0
                    }
                    None => ((**tb.obj).set_progress_state)(this, hwnd, TBPF_NOPROGRESS) >= 0,
                }
            }
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod taskbar_tests {
    use super::TaskbarProgress;

    #[test]
    fn taskbar_cache_can_drop_after_notification_storage() {
        std::thread::spawn(|| {
            // The main cache is initialized first, so it is destroyed after TASKBAR_BUTTONS.
            super::MAIN_TASKBAR.with_borrow_mut(|bar| {
                bar.set_window_with(1, |_, _| true);
                bar.update_with(Some(0.5), |_, _| true);
            });
        })
        .join()
        .unwrap();
    }

    #[test]
    fn taskbar_button_creation_resends_stalled_progress_on_the_next_tick() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, SW_HIDE, SW_SHOWNOACTIVATE, SendMessageW, ShowWindow,
            WS_POPUP,
        };
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let message = super::taskbar_button_created_message();
        assert_ne!(message, 0);
        let mut bars = [TaskbarProgress::new(), TaskbarProgress::new()];
        let mut windows = Vec::new();
        let mut calls = Vec::new();
        // SAFETY: hidden/off-screen windows of this thread, destroyed below. Notifications
        // use the shell's registered message, without restarting the user's Explorer.
        unsafe {
            for bar in &mut bars {
                let h = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    class.as_ptr(),
                    WS_POPUP,
                    -20000,
                    -20000,
                    100,
                    100,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                );
                assert!(!h.is_null());
                super::caption_less(h, super::Drawn::Fixed);
                SendMessageW(h, message, 0, 0); // A notification before binding is safe too.
                bar.set_window_with(h as isize, |_, _| true);
                bar.update_with(Some(0.25), |h, v| {
                    calls.push((h, v));
                    true
                });
                windows.push(h);
            }
            for _ in 0..100 {
                for bar in &mut bars {
                    bar.update_with(Some(0.25), |_, _| panic!("unchanged progress"));
                }
            }
            SendMessageW(windows[0], message, 0, 0); // Delayed initial button creation.
            bars[1].update_with(Some(0.25), |_, _| panic!("another window's cache"));
            bars[0].update_with(Some(0.25), |h, v| {
                calls.push((h, v));
                true
            });
            assert_eq!(calls.len(), 3);

            for &h in &windows {
                SendMessageW(h, message, 0, 0); // Explorer recreates both taskbar buttons.
            }
            for bar in &mut bars {
                bar.update_with(Some(0.25), |h, v| {
                    calls.push((h, v));
                    true
                });
            }
            assert_eq!(calls.len(), 5);

            ShowWindow(windows[0], SW_SHOWNOACTIVATE);
            ShowWindow(windows[0], SW_HIDE);
            ShowWindow(windows[0], SW_SHOWNOACTIVATE);
            SendMessageW(windows[0], message, 0, 0); // Back from the tray, same value.
            bars[0].update_with(Some(0.25), |h, v| {
                calls.push((h, v));
                // COM's nested message loop can recreate the button during this send.
                SendMessageW(windows[0], message, 0, 0);
                true
            });
            bars[0].update_with(Some(0.25), |h, v| {
                calls.push((h, v));
                true
            });
            assert_eq!(
                calls.len(),
                7,
                "a notification during send must not be lost"
            );
            bars[0].update_with(Some(0.25), |_, _| panic!("already resent"));
            assert!(calls.iter().all(|(_, v)| *v == Some(250)));
            bars[0].update_with(None, |_, v| {
                assert_eq!(v, None);
                true
            });
            SendMessageW(windows[0], message, 0, 0);
            bars[0].update_with(None, |_, v| {
                assert_eq!(v, None);
                true
            });

            for h in windows {
                DestroyWindow(h);
                super::TASKBAR_BUTTONS.with_borrow(|(_, windows)| {
                    assert!(
                        !windows.contains_key(&(h as isize)),
                        "destroyed HWND forgotten"
                    );
                });
                assert_eq!(
                    super::thin_frame_on(h as isize, [100.0; 2], 1.0, None),
                    None
                );
                assert!(super::write_taskbar_progress(h as isize, Some(250)));
            }
        }
    }

    #[test]
    #[ignore = "child process for foreign_taskbar_windows_are_never_written_or_framed"]
    fn foreign_taskbar_window_host() {
        use std::io::{Write, stdin, stdout};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WS_POPUP,
        };
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // SAFETY: this subprocess's hidden window; only its HWND crosses the process boundary.
        unsafe {
            let h = CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                WS_POPUP,
                -20000,
                -20000,
                100,
                100,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            assert!(!h.is_null());
            println!("TASKBAR_TEST_HWND={}", h as isize);
            stdout().flush().unwrap();
            stdin().read_line(&mut String::new()).unwrap();
            DestroyWindow(h);
        }
    }

    #[test]
    fn foreign_taskbar_windows_are_never_written_or_framed() {
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};
        struct Host(std::process::Child);
        impl Drop for Host {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let mut host = Host(
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "win32::taskbar_tests::foreign_taskbar_window_host",
                    "--ignored",
                    "--nocapture",
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let window: isize = BufReader::new(host.0.stdout.take().unwrap())
            .lines()
            .map(|l| l.unwrap())
            .find_map(|l| {
                l.strip_prefix("TASKBAR_TEST_HWND=")
                    .map(|h| h.parse().unwrap())
            })
            .expect("child window handle");
        let mut pid = 0;
        // SAFETY: plain queries of the subprocess's live HWND.
        unsafe {
            assert_ne!(
                windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(window as _),
                0
            );
            super::GetWindowThreadProcessId(window as _, &mut pid);
        }
        assert_eq!(pid, host.0.id());
        assert_ne!(pid, std::process::id());
        assert_eq!(
            super::thin_frame_on(window, [548.0, 472.0], 1.0, None),
            None
        );
        // The stale binding must be rejected before even borrowing COM, for updates and clears.
        super::TASKBAR.with_borrow_mut(|_| {
            assert!(super::write_taskbar_progress(window, Some(250)));
            assert!(super::write_taskbar_progress(window, None));
        });
    }

    #[test]
    fn taskbar_binding_keeps_shell_titles_without_isolates() {
        use crate::{
            model::{Item, Status},
            progress::{Action, Progress},
        };
        use egui::{Pos2, ViewportId, vec2};
        use std::{cell::RefCell, rc::Rc};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, SetWindowTextW, WS_POPUP,
        };

        let windows = Rc::new(RefCell::new(std::collections::HashMap::new()));
        let titles = Rc::new(RefCell::new(Vec::new()));
        let owned = windows.clone();
        let given = titles.clone();
        egui::Context::set_immediate_viewport_renderer(move |ctx, viewport| {
            let title = viewport.builder.title.as_deref().unwrap();
            given.borrow_mut().push(title.to_owned());
            let wide: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
            let hwnd = *owned
                .borrow_mut()
                .entry(viewport.ids.this)
                .or_insert_with(|| {
                    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
                    // SAFETY: a hidden test window on this thread, using a system class.
                    unsafe {
                        CreateWindowExW(
                            0,
                            class.as_ptr(),
                            wide.as_ptr(),
                            WS_POPUP,
                            -20000,
                            -20000,
                            548,
                            472,
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                            std::ptr::null(),
                        )
                    }
                });
            assert!(!hwnd.is_null());
            // SAFETY: this test's own window and a terminated title.
            unsafe { SetWindowTextW(hwnd, wide.as_ptr()) };
            let input = egui::RawInput {
                viewport_id: viewport.ids.this,
                viewports: std::iter::once((viewport.ids.this, egui::ViewportInfo::default()))
                    .collect(),
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(548.0, 472.0))),
                ..Default::default()
            };
            let mut callback = viewport.viewport_ui_cb;
            let mut out = ctx.run_ui(input, |ui| callback(ui));
            out.textures_delta.clear();
        });
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(false);
        let mut progress = Vec::new();
        for (n, name) in ["same.bin", "same.bin", "שלום (1).txt"]
            .into_iter()
            .enumerate()
        {
            let id = u64::from(std::process::id()) * 1000 + n as u64;
            let mut item = Item::new(
                id,
                "https://example.com/a".parse().unwrap(),
                name.into(),
                crate::model::Category::General,
            );
            item.size = Some(100);
            item.downloaded = 25;
            item.status = Status::Downloading;
            progress.push((Progress::new(id, false), item));
        }
        for opening in 0..3 {
            for pass in 0..2 {
                titles.borrow_mut().clear();
                // show() binds and draws only. Shell writes belong to tick()'s watchdog step.
                let mut out = super::TASKBAR.with_borrow_mut(|_| {
                    ctx.run_ui(egui::RawInput::default(), |ui| {
                        for (window, item) in &mut progress {
                            assert!(matches!(window.show(ui.ctx(), item, None), Action::None));
                        }
                    })
                });
                out.textures_delta.clear();
                assert_eq!(titles.borrow().len(), progress.len());
                for ((_, item), title) in progress.iter().zip(titles.borrow().iter()) {
                    let vid = ViewportId::from_hash_of(("progress", item.id));
                    let expected = crate::i18n::os_text(&format!(
                        "25% {}",
                        crate::i18n::isolate(&item.file_name)
                    ));
                    if pass == 0 {
                        assert_eq!(*title, format!("mdm-progress-{}", item.id));
                        assert!(
                            out.viewport_output[&vid].commands.iter().any(|cmd| {
                                matches!(cmd, egui::ViewportCommand::Title(t) if t == &expected)
                            }),
                            "binding must set the shell-safe title before the window is revealed"
                        );
                    } else {
                        assert_eq!(*title, expected);
                    }
                    assert!(
                        !expected
                            .chars()
                            .any(|c| ('\u{2066}'..='\u{2069}').contains(&c))
                    );
                }
            }
            if opening == 1 {
                // Completion can replace the controller too; exercise both lifecycle paths.
                for (window, item) in &mut progress {
                    *window = Progress::new(item.id, false);
                }
            }
            for (_, hwnd) in windows.borrow_mut().drain() {
                // SAFETY: a hidden window created by this test on this thread.
                unsafe { DestroyWindow(hwnd) };
            }
            // Keep the controller and egui's frame cache through a missing pass, without a
            // close action: keep_theme and the HWND binding must both start fresh on reopening.
            let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
            out.textures_delta.clear();
        }
    }

    #[test]
    fn taskbar_windows_with_equal_titles_keep_their_own_frames() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowRect, RegisterClassW,
            SetWindowTextW, WNDCLASSW, WS_EX_APPWINDOW, WS_POPUP,
        };
        let class: Vec<u16> = "mdm-taskbar-binding-test\0".encode_utf16().collect();
        let titles: Vec<Vec<u16>> = (0..2)
            .map(|id| format!("mdm-progress-test-{id}\0").encode_utf16().collect())
            .collect();
        let same: Vec<u16> = "25% same.bin\0".encode_utf16().collect();
        // SAFETY: hidden test windows on this thread, with the system's window procedure.
        // All strings are terminated; no input or messages go to any other process.
        unsafe {
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(DefWindowProcW);
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let windows: Vec<_> = titles
                .iter()
                .map(|title| {
                    CreateWindowExW(
                        WS_EX_APPWINDOW,
                        class.as_ptr(),
                        title.as_ptr(),
                        WS_POPUP,
                        -20000,
                        -20000,
                        548,
                        472,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null(),
                    )
                })
                .collect();
            assert!(windows.iter().all(|h| !h.is_null()));
            for (i, h) in windows.iter().enumerate() {
                let title = format!("mdm-progress-test-{i}");
                assert_eq!(super::find_own_window(&title), Some(*h));
                SetWindowTextW(*h, same.as_ptr());
            }
            for (i, h) in windows.iter().enumerate() {
                assert_eq!(
                    super::thin_frame_on(*h as isize, [548.0, 472.0], 1.0 + i as f32 * 0.25, None),
                    Some(*h as isize)
                );
            }
            let mut first = std::mem::zeroed();
            let mut second = std::mem::zeroed();
            GetWindowRect(windows[0], &mut first);
            GetWindowRect(windows[1], &mut second);
            assert!(
                second.right - second.left > first.right - first.left,
                "scaling one of two equal titles must resize that window alone"
            );
            for h in windows {
                DestroyWindow(h);
            }
        }
    }

    #[test]
    fn equal_fractions_reach_each_window_and_clear_independently() {
        let mut main = TaskbarProgress::new();
        let mut first = TaskbarProgress::new();
        let mut second = TaskbarProgress::new();
        let mut calls = Vec::new();
        let mut send = |h, v| {
            calls.push((h, v));
            true
        };
        for (bar, h) in [(&mut main, 1), (&mut first, 2), (&mut second, 3)] {
            bar.set_window_with(h, &mut send);
            bar.update_with(Some(0.25), &mut send);
            bar.update_with(Some(0.2501), &mut send);
        }
        first.update_with(None, &mut send);
        second.update_with(Some(0.75), &mut send);
        main.update_with(Some(0.5), &mut send);
        assert_eq!(
            calls,
            [
                (1, Some(250)),
                (2, Some(250)),
                (3, Some(250)),
                (2, None),
                (3, Some(750)),
                (1, Some(500))
            ]
        );
    }

    #[test]
    fn replacing_or_closing_a_window_clears_it_and_reopening_sends_again() {
        let mut bar = TaskbarProgress::new();
        let mut calls = Vec::new();
        let mut send = |h, v| {
            calls.push((h, v));
            true
        };
        bar.set_window_with(1, &mut send);
        bar.update_with(Some(0.5), &mut send);
        bar.set_window_with(2, &mut send);
        bar.update_with(Some(0.5), &mut send);
        bar.set_window_with(0, &mut send);
        bar.update_with(Some(0.9), &mut send); // no window
        bar.set_window_with(2, &mut send); // even a reused HWND is a fresh cache
        bar.update_with(Some(0.5), &mut send);
        assert_eq!(
            calls,
            [
                (1, Some(500)),
                (1, None),
                (2, Some(500)),
                (2, None),
                (2, Some(500))
            ]
        );
    }

    #[test]
    fn failed_shell_calls_are_retried() {
        let mut bar = TaskbarProgress::new();
        bar.set_window_with(1, |_, _| true);
        bar.update_with(Some(0.4), |_, _| false);
        let mut calls = Vec::new();
        bar.update_with(Some(0.4), |h, v| {
            calls.push((h, v));
            true
        });
        assert_eq!(calls, [(1, Some(400))]);
    }

    #[test]
    fn a_vanished_window_is_forgotten_without_writing_to_a_recycled_handle() {
        let mut bar = TaskbarProgress::new();
        bar.set_window_with(1, |_, _| true);
        bar.update_with(Some(0.5), |_, _| true);
        // Even a live, same-process replacement must not receive the old window's clear.
        super::TASKBAR.with_borrow_mut(|_| bar.window_gone());
        assert_eq!(bar.window(), None);
        bar.update_with(Some(0.5), |_, _| panic!("no bound window"));
        bar.set_window_with(1, |_, _| panic!("the vanished window needs no clear"));
        let mut calls = Vec::new();
        bar.update_with(Some(0.5), |h, v| {
            calls.push((h, v));
            true
        });
        assert_eq!(calls, [(1, Some(500))]);
    }
}

/// A REG_SZ / REG_DWORD value under HKEY_CURRENT_USER\`key` (None when absent).
fn reg_string(key: &str, name: &str) -> Option<String> {
    reg_string_in(
        windows_sys::Win32::System::Registry::HKEY_CURRENT_USER,
        key,
        name,
    )
}

/// The language the installer's wizard ran in (tools/installer/mdm.iss writes it on every
/// install), taken once: read, then deleted. A languages.tsv code (`pt-br`); Inno's language
/// names have `_` for `-`.
pub fn take_install_language() -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteKeyValueW};
    const KEY: &str = r"Software\MisterDownloadManager";
    const NAME: &str = "InstallLanguage";
    let value = reg_string(KEY, NAME)?;
    let w = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
    let (key, name) = (w(KEY), w(NAME));
    // SAFETY: NUL-terminated key and value names.
    unsafe {
        RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr());
    }
    Some(install_language_code(&value))
}

/// What the installer's task "Open .torrent files and magnet links with Mister Download
/// Manager" was (tools/installer/mdm.iss writes `1` or `0` on every install): None when no
/// installer wrote it. Only read: the app settles Torrent settings' switch from it once
/// (`Settings::settle_torrent_handler`, #1058), and an upgrade's value is never asked again.
pub fn install_torrents() -> Option<bool> {
    reg_string(r"Software\MisterDownloadManager", "InstallTorrents").map(|v| v.trim() == "1")
}

/// Is this program what Windows opens .torrent files with by their class (the user's or
/// everyone's, as HKEY_CLASSES_ROOT merges them): the installer's task, or Torrent settings'
/// switch? A copy elsewhere (another install, a portable one) isn't this one.
pub fn torrent_handler_is_ours() -> bool {
    use windows_sys::Win32::System::Registry::HKEY_CLASSES_ROOT;
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Some(class) = reg_string_in(HKEY_CLASSES_ROOT, ".torrent", "") else {
        return false;
    };
    let command = format!(r"{}\shell\open\command", class.trim());
    reg_string_in(HKEY_CLASSES_ROOT, &command, "")
        .is_some_and(|c| runs_program(&c, &exe.display().to_string()))
}

/// Does an open command (`"C:\…\misterdownloadmanager.exe" "%1"`) start `exe`? Windows' paths
/// are case-insensitive.
fn runs_program(command: &str, exe: &str) -> bool {
    !exe.is_empty() && command.to_lowercase().contains(&exe.to_lowercase())
}

#[cfg(test)]
mod torrent_handler_tests {
    #[test]
    fn an_open_command_names_its_program() {
        let exe = r"C:\Program Files\Mister Download Manager\misterdownloadmanager.exe";
        let ours = r#""c:\program files\mister download manager\MisterDownloadManager.exe" "%1""#;
        assert!(super::runs_program(ours, exe));
        let other = r#""C:\Program Files\qBittorrent\qbittorrent.exe" "%1""#;
        assert!(!super::runs_program(other, exe));
        assert!(!super::runs_program(ours, ""));
    }
}

/// An Inno language name (`lang_pt_br`, tools/installer/languages.py) as a languages.tsv code.
fn install_language_code(inno: &str) -> String {
    inno.strip_prefix("lang_").unwrap_or(inno).replace('_', "-")
}

#[cfg(test)]
mod install_language_tests {
    #[test]
    fn inno_names_become_codes() {
        assert_eq!(super::install_language_code("lang_pt_br"), "pt-br");
        assert_eq!(super::install_language_code("lang_or"), "or");
        assert_eq!(
            super::install_language_code("lang_ca_es_valencia"),
            "ca-es-valencia"
        );
    }
}

/// The user's Windows region (Control Panel → Region): its short date's order, whether its
/// clock is 24-hour, and the first day of the week (0 = Sunday). None if Windows can't say.
pub fn region_formats() -> Option<(crate::regional::DateOrder, bool, u8)> {
    use windows_sys::Win32::Globalization::{
        GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK, LOCALE_SSHORTDATE, LOCALE_STIMEFORMAT,
    };
    let info = |what: u32| -> Option<String> {
        let mut buf = [0u16; 80];
        // SAFETY: null locale = the user's; the buffer's length is passed in characters.
        let n =
            unsafe { GetLocaleInfoEx(std::ptr::null(), what, buf.as_mut_ptr(), buf.len() as i32) };
        (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
    };
    let date = info(LOCALE_SSHORTDATE)?;
    let at = |c: char| date.find(c).unwrap_or(usize::MAX);
    let (d, m, y) = (at('d'), at('M'), at('y'));
    let order = if y < m && y < d {
        crate::regional::DateOrder::Ymd
    } else if m < d {
        crate::regional::DateOrder::Mdy
    } else {
        crate::regional::DateOrder::Dmy
    };
    // "HH:mm:ss" (24-hour) or "h:mm:ss tt".
    let clock24 = info(LOCALE_STIMEFORMAT).is_some_and(|t| t.contains('H'));
    // Windows counts from Monday (0) to Sunday (6).
    let first = info(LOCALE_IFIRSTDAYOFWEEK)
        .and_then(|s| s.trim().parse::<u8>().ok())
        .map_or(0, |n| (n + 1) % 7);
    Some((order, clock24, first))
}

/// `t` (local time) as the user's Windows region writes a short date and a time with seconds
/// (Control Panel → Region): `30/10/2026 00:38:09`, `2026/10/30 0:38:09`… None if Windows can't.
pub fn local_date_time(t: chrono::NaiveDateTime) -> Option<String> {
    use chrono::{Datelike, Timelike};
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::Globalization::{DATE_SHORTDATE, GetDateFormatEx, GetTimeFormatEx};
    let st = SYSTEMTIME {
        wYear: t.year() as u16,
        wMonth: t.month() as u16,
        wDayOfWeek: t.weekday().num_days_from_sunday() as u16,
        wDay: t.day() as u16,
        wHour: t.hour() as u16,
        wMinute: t.minute() as u16,
        wSecond: t.second() as u16,
        wMilliseconds: 0,
    };
    let mut date = [0u16; 80];
    let mut time = [0u16; 80];
    // SAFETY: null locale = the user's; the buffers' lengths are passed in characters.
    let (d, h) = unsafe {
        (
            GetDateFormatEx(
                std::ptr::null(),
                DATE_SHORTDATE,
                &st,
                std::ptr::null(),
                date.as_mut_ptr(),
                date.len() as i32,
                std::ptr::null(),
            ),
            GetTimeFormatEx(
                std::ptr::null(),
                0,
                &st,
                std::ptr::null(),
                time.as_mut_ptr(),
                time.len() as i32,
            ),
        )
    };
    if d <= 1 || h <= 1 {
        return None;
    }
    let date = String::from_utf16_lossy(&date[..d as usize - 1]);
    let time = String::from_utf16_lossy(&time[..h as usize - 1]);
    Some(format!("{date} {time}"))
}

/// Windows' edition, release and build, e.g. "Windows 11 Pro 24H2 (build 26200)" — for problem
/// reports. ProductName still says "Windows 10" on 11; the build tells them apart.
pub fn windows_version() -> String {
    use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let get = |n| reg_string_in(HKEY_LOCAL_MACHINE, KEY, n);
    let build = get("CurrentBuild").unwrap_or_default();
    let mut product = get("ProductName").unwrap_or_else(|| "Windows".into());
    if build.parse::<u32>().is_ok_and(|b| b >= 22000) {
        product = product.replace("Windows 10", "Windows 11");
    }
    let release = get("DisplayVersion")
        .map(|v| format!(" {v}"))
        .unwrap_or_default();
    format!("{product}{release} (build {build})")
}

/// The default browser (#668): the program https links open with (the user's choice in Default
/// apps, `UserChoice`'s ProgId, and that ProgId's `shell\open\command`), and its file's version.
/// None when it isn't a browser MDM knows (MDM then speaks as Chrome).
pub fn default_browser() -> Option<mdm_engine::agent::Found> {
    use mdm_engine::agent::{Browser, Found};
    use windows_sys::Win32::System::Registry::HKEY_CLASSES_ROOT;
    const HTTPS: &str = r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https";
    // Windows 11 keeps the choice in UserChoiceLatest since 2025, its ProgId in a key of its
    // own (UserChoiceLatest\ProgId's ProgId); UserChoice stays, and may be an older choice.
    let prog_id = [r"UserChoiceLatest\ProgId", "UserChoiceLatest", "UserChoice"]
        .iter()
        .find_map(|k| {
            reg_string(&format!(r"{HTTPS}\{k}"), "ProgId").filter(|p| !p.trim().is_empty())
        })?;
    let command = reg_string_in(
        HKEY_CLASSES_ROOT,
        &format!(r"{prog_id}\shell\open\command"),
        "",
    )?;
    let exe = std::path::PathBuf::from(crate::defaultbrowser::windows_program(&command)?);
    let stem = exe.file_stem()?.to_string_lossy().into_owned();
    // Opera starts through its launcher.exe, in a folder named after it ("Opera", "Opera GX").
    let name = if stem.eq_ignore_ascii_case("launcher") {
        exe.parent()?.file_name()?.to_string_lossy().into_owned()
    } else {
        stem
    };
    let browser = Browser::named(&name).or_else(|| Browser::named(&prog_id))?;
    Some(Found {
        browser,
        version: file_version(&exe),
        ubuntu: false,
    })
}

/// A program's file version ("157.1.99.55"): its version resource's fixed part.
fn file_version(exe: &std::path::Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
    };
    let path: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: a NUL-terminated path; the handle argument is optional and ignored.
    let size = unsafe { GetFileVersionInfoSizeW(path.as_ptr(), std::ptr::null_mut()) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    // SAFETY: `data` holds `size` bytes, as GetFileVersionInfoSizeW asked.
    if unsafe { GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr().cast()) } == 0 {
        return None;
    }
    let root: Vec<u16> = "\\".encode_utf16().chain(Some(0)).collect();
    let (mut info, mut len) = (std::ptr::null_mut::<c_void>(), 0u32);
    // SAFETY: `data` is the version block just read; the pointer returned points into it.
    let ok = unsafe { VerQueryValueW(data.as_ptr().cast(), root.as_ptr(), &mut info, &mut len) };
    if ok == 0 || info.is_null() || (len as usize) < size_of::<VS_FIXEDFILEINFO>() {
        return None;
    }
    // SAFETY: VerQueryValueW returned a VS_FIXEDFILEINFO of `len` bytes inside `data`, which is
    // still alive; read unaligned, as a byte buffer promises no alignment.
    let fixed = unsafe { std::ptr::read_unaligned(info.cast::<VS_FIXEDFILEINFO>()) };
    let (ms, ls) = (fixed.dwFileVersionMS, fixed.dwFileVersionLS);
    Some(format!(
        "{}.{}.{}.{}",
        ms >> 16,
        ms & 0xffff,
        ls >> 16,
        ls & 0xffff
    ))
}

fn reg_string_in(
    root: windows_sys::Win32::System::Registry::HKEY,
    key: &str,
    name: &str,
) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};
    let key: Vec<u16> = key.encode_utf16().chain(Some(0)).collect();
    let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: registry read into `buf`, whose size in bytes is passed in `size`.
    let rc = unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut c_void,
            &mut size,
        )
    };
    if rc != 0 {
        return None;
    }
    let len = (size as usize / 2).saturating_sub(1).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

/// Whether Windows lets programs that ask for it use paths past `MAX_PATH` (Group Policy's
/// "Enable Win32 long paths", `LongPathsEnabled`; off on a new install): yt-dlp and ffmpeg ask,
/// so a video's files may then pass 259 characters (#1102). Read only.
pub fn long_paths_enabled() -> bool {
    reg_dword_in(
        windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE,
        r"SYSTEM\CurrentControlSet\Control\FileSystem",
        "LongPathsEnabled",
    ) == Some(1)
}

fn reg_dword(key: &str, name: &str) -> Option<u32> {
    reg_dword_in(
        windows_sys::Win32::System::Registry::HKEY_CURRENT_USER,
        key,
        name,
    )
}

fn reg_dword_in(
    root: windows_sys::Win32::System::Registry::HKEY,
    key: &str,
    name: &str,
) -> Option<u32> {
    use windows_sys::Win32::System::Registry::{RRF_RT_REG_DWORD, RegGetValueW};
    let key: Vec<u16> = key.encode_utf16().chain(Some(0)).collect();
    let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    let mut value: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: plain registry read into a u32 of the stated size.
    let rc = unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut value as *mut u32 as *mut c_void,
            &mut size,
        )
    };
    (rc == 0).then_some(value)
}

/// Windows' manual proxy (Settings → Network → Proxy), its `ProxyServer` value as written
/// (`host:port`, or `http=host:port;https=…;socks=…`), when it is on. Read by
/// `settings::parse_system_proxy`.
pub fn system_proxy() -> Option<String> {
    const KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";
    if reg_dword(KEY, "ProxyEnable")? == 0 {
        return None;
    }
    reg_string(KEY, "ProxyServer")
}

/// Windows' "Use setup script" (Settings → Network → Proxy; Internet Options' "Use automatic
/// configuration script"): the script's address, when it is on. Proxy programs (Clash, v2rayN)
/// set it in their PAC mode (#1448). As WinHTTP reads this user's settings.
pub fn system_proxy_script() -> Option<String> {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::Networking::WinHttp::{
        WINHTTP_CURRENT_USER_IE_PROXY_CONFIG, WinHttpGetIEProxyConfigForCurrentUser,
    };
    let mut config = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
    // SAFETY: the struct is ours to fill; on success its strings are WinHTTP's, each freed
    // below with GlobalFree as its documentation says, once read.
    if unsafe { WinHttpGetIEProxyConfigForCurrentUser(&mut config) } == 0 {
        return None;
    }
    let read = |p: windows_sys::core::PWSTR| -> Option<String> {
        if p.is_null() {
            return None;
        }
        // SAFETY: a NUL-terminated string WinHTTP allocated, read up to its NUL.
        let len = (0..).take_while(|&i| unsafe { *p.add(i) } != 0).count();
        // SAFETY: `len` units were just read at `p`.
        let units = unsafe { std::slice::from_raw_parts(p, len) };
        Some(String::from_utf16_lossy(units))
    };
    let script = read(config.lpszAutoConfigUrl);
    for p in [
        config.lpszAutoConfigUrl,
        config.lpszProxy,
        config.lpszProxyBypass,
    ] {
        if !p.is_null() {
            // SAFETY: WinHTTP's own allocation, freed once.
            unsafe { GlobalFree(p.cast()) };
        }
    }
    script
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// Play a .wav file without waiting (Options → Sounds).
pub fn play_sound(file: &str) {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
    let wide: Vec<u16> = file.encode_utf16().chain(Some(0)).collect();
    // SAFETY: a NUL-terminated path; SND_ASYNC copies what it needs before returning.
    unsafe {
        PlaySoundW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

/// The name MDM is listed under in Windows' Default apps: its value in RegisteredApplications,
/// the same as its Capabilities' ApplicationName (Microsoft: "ApplicationName must always match
/// the name that is registered under RegisteredApplications"). tools/installer/mdm.iss writes
/// the same.
pub const REGISTERED_NAME: &str = "Mister Download Manager";
/// MDM's Capabilities (Default apps' list of what it can open), under HKCU or HKLM.
const CAPABILITIES: &str = r"Software\MisterDownloadManager\Capabilities";
/// The ProgIDs MDM's Capabilities name: Default apps wants an application-specific one for each
/// file type and protocol, never the generic `magnet` class.
const TORRENT_PROGID: &str = "MisterDownloadManager.Torrent";
const MAGNET_PROGID: &str = "MisterDownloadManager.Magnet";

/// Make MDM (on) or stop it being (off) what Windows opens magnet links and .torrent files
/// with, for the current user (HKCU; no admin). Off removes only what points at us. `magnets`
/// false (Torrent settings' "Leave magnet links to another program", #2669): on registers
/// .torrent files only, and MDM's magnet registration goes as off removes it.
///
/// On writes the classes (`magnet`, `.torrent`), which Windows follows while no one has chosen
/// in Default apps, and registers MDM with Default apps (#1091: Capabilities and
/// RegisteredApplications, so MDM is listed for MAGNET and .torrent). A choice recorded there
/// (UserChoice, hash-protected) stays first: no program can set it, only the user, in Settings →
/// Default apps (`torrent_defaults_elsewhere` tells, `default_apps_page` opens it). An all-users
/// install that registered this program (the installer's HKLM) isn't registered twice.
pub fn set_torrent_handlers(on: bool, magnets: bool) {
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW,
        RegSetKeyValueW,
    };
    let w = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
    let set = |key: &str, name: Option<&str>, value: &str| {
        let (key, value) = (w(key), w(value));
        let name = name.map(w);
        // SAFETY: NUL-terminated strings; the size covers the value's bytes.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ref().map_or(std::ptr::null(), |n| n.as_ptr()),
                REG_SZ,
                value.as_ptr() as *const c_void,
                (value.len() * 2) as u32,
            );
        }
    };
    let get = |key: &str, name: Option<&str>| -> Option<String> {
        let key = w(key);
        let name = name.map(w);
        let mut buf = vec![0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        // SAFETY: NUL-terminated key/name; `len` is the buffer's size in bytes.
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ref().map_or(std::ptr::null(), |n| n.as_ptr()),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr() as *mut c_void,
                &mut len,
            )
        };
        (r == 0).then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe = exe.display().to_string();
    let open = format!("\"{exe}\" \"%1\"");
    let icon = format!("\"{exe}\",0");
    let tree = |k: &str| {
        let k = w(k);
        // SAFETY: NUL-terminated key under HKCU.
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, k.as_ptr()) };
    };
    let value = |key: &str, name: &str| {
        let (k, n) = (w(key), w(name));
        // SAFETY: NUL-terminated key and value names (empty: the default value).
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr()) };
    };
    // MDM's magnet registration, what points at us only: the `magnet` class when its command
    // is this program's, its own ProgID, and its line in Default apps' list.
    let forget_magnets = || {
        if get("Software\\Classes\\magnet\\shell\\open\\command", None)
            .is_some_and(|c| c.contains(&exe))
        {
            tree("Software\\Classes\\magnet");
        }
        tree(&format!("Software\\Classes\\{MAGNET_PROGID}"));
        value(&format!("{CAPABILITIES}\\UrlAssociations"), "magnet");
    };
    if on {
        if magnets {
            set("Software\\Classes\\magnet", None, "URL:Magnet link");
            set("Software\\Classes\\magnet", Some("URL Protocol"), "");
            set("Software\\Classes\\magnet\\DefaultIcon", None, &icon);
            set(
                "Software\\Classes\\magnet\\shell\\open\\command",
                None,
                &open,
            );
        } else {
            forget_magnets();
        }
        let prog = format!("Software\\Classes\\{TORRENT_PROGID}");
        set(&prog, None, "Torrent file");
        set(&format!("{prog}\\DefaultIcon"), None, &icon);
        set(&format!("{prog}\\shell\\open\\command"), None, &open);
        set("Software\\Classes\\.torrent", None, TORRENT_PROGID);
        // Default apps (#1091): MDM listed for MAGNET and .torrent, unless everyone's
        // registration (an all-users install of this program) already lists it.
        if !registered_for_everyone(&exe) {
            if magnets {
                let magnet = format!("Software\\Classes\\{MAGNET_PROGID}");
                set(&magnet, None, "URL:Magnet link");
                set(&magnet, Some("URL Protocol"), "");
                set(&format!("{magnet}\\DefaultIcon"), None, &icon);
                set(&format!("{magnet}\\shell\\open\\command"), None, &open);
            }
            set(CAPABILITIES, Some("ApplicationName"), REGISTERED_NAME);
            set(
                CAPABILITIES,
                Some("ApplicationDescription"),
                // i18n: Windows' Settings → Default apps: what Mister Download Manager is
                crate::i18n::t("Downloads files, videos and torrents"),
            );
            set(CAPABILITIES, Some("ApplicationIcon"), &icon);
            set(
                &format!("{CAPABILITIES}\\FileAssociations"),
                Some(".torrent"),
                TORRENT_PROGID,
            );
            if magnets {
                set(
                    &format!("{CAPABILITIES}\\UrlAssociations"),
                    Some("magnet"),
                    MAGNET_PROGID,
                );
            }
            set(
                "Software\\RegisteredApplications",
                Some(REGISTERED_NAME),
                CAPABILITIES,
            );
        }
    } else {
        forget_magnets();
        tree(&format!("Software\\Classes\\{TORRENT_PROGID}"));
        if get("Software\\Classes\\.torrent", None).as_deref() == Some(TORRENT_PROGID) {
            value("Software\\Classes\\.torrent", "");
        }
        // Off Default apps' list too (#1091): what this user's registration wrote. A choice made
        // there for MDM then finds no program, and Windows asks again, as for an app removed.
        tree(CAPABILITIES);
        if get("Software\\RegisteredApplications", Some(REGISTERED_NAME)).as_deref()
            == Some(CAPABILITIES)
        {
            value("Software\\RegisteredApplications", REGISTERED_NAME);
        }
    }
    // Tell Explorer the associations changed.
    // SAFETY: no pointers are passed.
    unsafe {
        windows_sys::Win32::UI::Shell::SHChangeNotify(
            windows_sys::Win32::UI::Shell::SHCNE_ASSOCCHANGED as i32,
            windows_sys::Win32::UI::Shell::SHCNF_IDLIST,
            std::ptr::null(),
            std::ptr::null(),
        );
    }
}

/// Does everyone's registration (an all-users install, tools/installer/mdm.iss's HKLM) list this
/// program with Default apps? Its magnet ProgID's command starts `exe`.
fn registered_for_everyone(exe: &str) -> bool {
    use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    reg_string_in(
        HKEY_LOCAL_MACHINE,
        r"Software\RegisteredApplications",
        REGISTERED_NAME,
    )
    .is_some_and(|c| c.eq_ignore_ascii_case(CAPABILITIES))
        && reg_string_in(
            HKEY_LOCAL_MACHINE,
            &format!(r"Software\Classes\{MAGNET_PROGID}\shell\open\command"),
            "",
        )
        .is_some_and(|c| runs_program(&c, exe))
}

/// Settings → Default apps at MDM's own page (#1091), where the user picks it for MAGNET and
/// .torrent: `registeredAppMachine` names an all-users registration, `registeredAppUser` this
/// user's (Microsoft's "Launch the Default Apps settings page"; Windows 11 since its 2023-04
/// update, earlier ones open Default apps itself).
pub fn default_apps_page() -> String {
    let Ok(exe) = std::env::current_exe() else {
        return "ms-settings:defaultapps".into();
    };
    default_apps_uri(registered_for_everyone(&exe.display().to_string()))
}

fn default_apps_uri(everyone: bool) -> String {
    let who = if everyone {
        "registeredAppMachine"
    } else {
        "registeredAppUser"
    };
    // The name, URI-escaped: its only character to escape is the space.
    let name = REGISTERED_NAME.replace(' ', "%20");
    format!("ms-settings:defaultapps?{who}={name}")
}

/// What Windows opens magnet links and .torrent files with when that isn't this program (#1091):
/// the other programs' names (as Windows shows them, else their file), none when MDM opens both.
/// Asked as Windows decides (AssocQueryString: the user's choice in Default apps first, then the
/// classes), after Torrent settings' switch was turned on.
pub fn torrent_defaults_elsewhere() -> Vec<String> {
    use windows_sys::Win32::UI::Shell::{
        ASSOCF_IS_PROTOCOL, ASSOCF_NONE, ASSOCSTR_EXECUTABLE, ASSOCSTR_FRIENDLYAPPNAME,
        AssocQueryStringW,
    };
    let Ok(exe) = std::env::current_exe() else {
        return Vec::new();
    };
    let ask = |what: &str, flags, string| -> Option<String> {
        let what: Vec<u16> = what.encode_utf16().chain(Some(0)).collect();
        let open: Vec<u16> = "open".encode_utf16().chain(Some(0)).collect();
        let mut out = vec![0u16; 1024];
        let mut len = out.len() as u32;
        // SAFETY: the strings end in NUL and outlive the call; `len` is `out`'s size in
        // characters, and the call writes at most that many.
        let hr = unsafe {
            AssocQueryStringW(
                flags,
                string,
                what.as_ptr(),
                open.as_ptr(),
                out.as_mut_ptr(),
                &mut len,
            )
        };
        (hr == 0).then(|| {
            let end = out.iter().position(|&c| c == 0).unwrap_or(out.len());
            String::from_utf16_lossy(&out[..end])
        })
    };
    let handlers =
        [("magnet", ASSOCF_IS_PROTOCOL), (".torrent", ASSOCF_NONE)].map(|(what, flags)| Handler {
            program: ask(what, flags, ASSOCSTR_EXECUTABLE),
            name: ask(what, flags, ASSOCSTR_FRIENDLYAPPNAME),
        });
    others(&handlers, &exe.display().to_string())
}

/// The program Windows opens one kind (magnet links, .torrent files) with: its file and its name.
struct Handler {
    program: Option<String>,
    name: Option<String>,
}

/// The names of the handlers that aren't `exe`, each once. One Windows doesn't name (none
/// chosen, nothing found) isn't another program's.
fn others(handlers: &[Handler], exe: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for h in handlers {
        let Some(program) = h.program.as_deref().filter(|p| !p.trim().is_empty()) else {
            continue;
        };
        if program.eq_ignore_ascii_case(exe) || runs_program(program, exe) {
            continue;
        }
        let name = h
            .name
            .clone()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| {
                program
                    .rsplit(['\\', '/'])
                    .next()
                    .unwrap_or(program)
                    .to_owned()
            });
        if !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            names.push(name);
        }
    }
    names
}

#[cfg(test)]
mod default_apps_tests {
    use super::{Handler, default_apps_uri, others};

    const MDM: &str = r"C:\Program Files\Mister Download Manager\misterdownloadmanager.exe";
    const FDM: &str = r"C:\Program Files\Softdeluxe\Free Download Manager\fdm.exe";

    fn h(program: Option<&str>, name: Option<&str>) -> Handler {
        Handler {
            program: program.map(str::to_owned),
            name: name.map(str::to_owned),
        }
    }

    /// #1091: Settings opens at MDM's page, by the hive its registration is in.
    #[test]
    fn the_settings_page_names_the_registration() {
        assert_eq!(
            default_apps_uri(false),
            "ms-settings:defaultapps?registeredAppUser=Mister%20Download%20Manager"
        );
        assert_eq!(
            default_apps_uri(true),
            "ms-settings:defaultapps?registeredAppMachine=Mister%20Download%20Manager"
        );
    }

    /// #1091: another program chosen in Default apps for magnet links or .torrent files is named,
    /// once; MDM itself (any case) and nothing found are not.
    #[test]
    fn another_default_is_named_once() {
        let fdm = || h(Some(FDM), Some("Free Download Manager"));
        let ours = || h(Some(&MDM.to_uppercase()), Some("Mister Download Manager"));
        assert_eq!(others(&[fdm(), fdm()], MDM), ["Free Download Manager"]);
        assert_eq!(others(&[fdm(), ours()], MDM), ["Free Download Manager"]);
        assert!(others(&[ours(), ours()], MDM).is_empty());
        assert!(others(&[h(None, None), h(Some(" "), None)], MDM).is_empty());
        // No name from Windows: the program's file.
        let qb = h(Some(r"C:\Program Files\qBittorrent\qbittorrent.exe"), None);
        assert_eq!(
            others(&[fdm(), qb], MDM),
            ["Free Download Manager", "qbittorrent.exe"]
        );
    }

    /// #1091, run by hand only, as it redirects this process's HKEY_CURRENT_USER, which other
    /// tests read: `cargo test -p mdm-app --bin misterdownloadmanager scratch_hive -- --ignored
    /// --test-threads=1`. `set_torrent_handlers` writes into a scratch key standing for HKCU
    /// (RegOverridePredefKey), never the account's own associations: on, the classes and MDM's
    /// Default apps registration as Microsoft documents it; off, all of it gone.
    #[test]
    #[ignore]
    fn registers_with_default_apps_in_a_scratch_hive() {
        use super::{
            CAPABILITIES, MAGNET_PROGID, REGISTERED_NAME, TORRENT_PROGID, reg_string,
            registered_for_everyone, set_torrent_handlers,
        };
        use windows_sys::Win32::System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_ALL_ACCESS, REG_OPTION_NON_VOLATILE, RegCloseKey,
            RegCreateKeyExW, RegDeleteKeyW, RegDeleteTreeW, RegOverridePredefKey,
        };
        let scratch: Vec<u16> = r"Software\MisterDownloadManagerTest1091"
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let mut key: HKEY = std::ptr::null_mut();
        // SAFETY: a NUL-terminated name; `key` receives the opened handle.
        let created = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                scratch.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_ALL_ACCESS,
                std::ptr::null(),
                &mut key,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(created, 0, "scratch key");
        // SAFETY: `key` is open; from here HKEY_CURRENT_USER is the scratch key in this process.
        let overridden = unsafe { RegOverridePredefKey(HKEY_CURRENT_USER, key) };
        assert_eq!(overridden, 0, "not redirected: nothing written");
        let exe = std::env::current_exe().unwrap().display().to_string();
        let everyone = registered_for_everyone(&exe);
        let read = || {
            [
                (r"Software\Classes\magnet\shell\open\command", ""),
                (r"Software\Classes\.torrent", ""),
                (
                    r"Software\Classes\MisterDownloadManager.Magnet",
                    "URL Protocol",
                ),
                (
                    r"Software\Classes\MisterDownloadManager.Magnet\shell\open\command",
                    "",
                ),
                (CAPABILITIES, "ApplicationName"),
                (CAPABILITIES, "ApplicationDescription"),
                (
                    r"Software\MisterDownloadManager\Capabilities\UrlAssociations",
                    "magnet",
                ),
                (
                    r"Software\MisterDownloadManager\Capabilities\FileAssociations",
                    ".torrent",
                ),
                (r"Software\RegisteredApplications", REGISTERED_NAME),
            ]
            .map(|(k, n)| reg_string(k, n))
        };
        set_torrent_handlers(true, true);
        let on = read();
        // #2669: "Leave magnet links to another program": .torrent stays, the magnet parts go.
        set_torrent_handlers(true, false);
        let torrents_only = read();
        set_torrent_handlers(true, true);
        let again = read();
        set_torrent_handlers(false, true);
        let off = read();
        // SAFETY: back to the real HKEY_CURRENT_USER, then the scratch key is removed.
        unsafe {
            RegOverridePredefKey(HKEY_CURRENT_USER, std::ptr::null_mut());
            RegCloseKey(key);
            RegDeleteTreeW(HKEY_CURRENT_USER, scratch.as_ptr());
            RegDeleteKeyW(HKEY_CURRENT_USER, scratch.as_ptr());
        }
        println!("on: {on:#?}\ntorrents only: {torrents_only:#?}\noff: {off:#?}");
        let open = format!("\"{exe}\" \"%1\"");
        assert_eq!(on[0].as_deref(), Some(open.as_str()));
        assert_eq!(on[1].as_deref(), Some(TORRENT_PROGID));
        if !everyone {
            assert_eq!(on[2].as_deref(), Some(""));
            assert_eq!(on[3].as_deref(), Some(open.as_str()));
            assert_eq!(on[4].as_deref(), Some(REGISTERED_NAME));
            assert!(on[5].as_deref().is_some_and(|d| !d.is_empty()));
            assert_eq!(on[6].as_deref(), Some(MAGNET_PROGID));
            assert_eq!(on[7].as_deref(), Some(TORRENT_PROGID));
            assert_eq!(on[8].as_deref(), Some(CAPABILITIES));
        }
        assert!(off.iter().all(Option::is_none), "{off:#?}");
        // Magnets left to another program: the `magnet` class, MDM's magnet ProgID and its
        // Default apps line are gone; .torrent's registration stays as it was.
        for k in [0, 2, 3, 6] {
            assert_eq!(torrents_only[k], None, "{k}: {torrents_only:#?}");
        }
        for k in [1, 4, 5, 7, 8] {
            assert_eq!(torrents_only[k], on[k], "{k}: {torrents_only:#?}");
        }
        assert_eq!(again, on, "taken again: as before");
    }
}

/// The Run key's value MDM keeps its startup entry in (Options → "Launch on startup", the
/// installer's "Start when Windows starts"). An off-screen test copy never touches the user's:
/// it uses `MDM_TEST_RUN_VALUE`'s name when given one, else none at all (#226's checks).
fn run_value() -> Option<String> {
    if crate::offscreen() {
        return std::env::var("MDM_TEST_RUN_VALUE")
            .ok()
            .filter(|v| v.starts_with("MisterDownloadManagerTest"));
    }
    Some("MisterDownloadManager".to_owned())
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// The startup entry's command for the program `exe`: started with the session, MDM waits in
/// the notification area (`/startup`, #226).
fn startup_command(exe: &std::path::Path) -> String {
    format!("\"{}\" {}", exe.display(), mdm_ipc::STARTUP)
}

/// A startup entry `value` (a command line) written before #226 for the program `exe`: the same
/// program, without the argument. Another program's entry (a copy of MDM elsewhere) is not this
/// one's to rewrite.
fn startup_outdated(value: &str, exe: &std::path::Path) -> bool {
    // The program compared as Windows compares paths: in any case, either slash.
    let norm = |s: &str| s.replace('/', "\\").to_lowercase();
    let exe = norm(&exe.display().to_string());
    let value = value.trim();
    let args = match value.strip_prefix('"') {
        Some(rest) => match rest.split_once('"') {
            Some((program, args)) if norm(program) == exe => args,
            _ => return false,
        },
        // Unquoted (written by hand): the program's path, spaces and all, then its arguments.
        None => match value.get(..exe.len()).zip(value.get(exe.len()..)) {
            Some((program, args))
                if norm(program) == exe && (args.is_empty() || args.starts_with(' ')) =>
            {
                args
            }
            _ => return false,
        },
    };
    !args
        .split_whitespace()
        .any(|a| a.eq_ignore_ascii_case(mdm_ipc::STARTUP))
}

/// Is Mister Download Manager in the user's Run key (set by Options or by the installer's
/// "Start when Windows starts")? The registry is the truth for Options → "Launch on startup".
pub fn run_at_startup() -> bool {
    run_value().is_some_and(|name| {
        reg_string_in(
            windows_sys::Win32::System::Registry::HKEY_CURRENT_USER,
            RUN_KEY,
            &name,
        )
        .is_some()
    })
}

/// The startup entry rewritten with its argument when it was written without (by versions
/// before 0.5.0, or by their installer) for this very program (#226).
pub fn update_run_at_startup() {
    let (Some(name), Ok(exe)) = (run_value(), std::env::current_exe()) else {
        return;
    };
    let value = reg_string_in(
        windows_sys::Win32::System::Registry::HKEY_CURRENT_USER,
        RUN_KEY,
        &name,
    );
    if value.is_some_and(|v| startup_outdated(&v, &exe)) {
        tracing::info!("startup entry written again, to start in the notification area");
        set_run_at_startup(true);
    }
}

pub fn set_run_at_startup(on: bool) {
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW,
    };
    let Some(name) = run_value() else {
        return;
    };
    let key: Vec<u16> = RUN_KEY.encode_utf16().chain(Some(0)).collect();
    let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    if on {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let value: Vec<u16> = startup_command(&exe)
            .encode_utf16()
            .chain(Some(0))
            .collect();
        // SAFETY: NUL-terminated key, name and value; the size covers the value's bytes.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                value.as_ptr() as *const c_void,
                (value.len() * 2) as u32,
            );
        }
    } else {
        // SAFETY: NUL-terminated key and value name.
        unsafe {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr());
        }
    }
}

#[cfg(test)]
mod startup_tests {
    use super::{startup_command, startup_outdated};
    use std::path::Path;

    const EXE: &str = r"C:\Program Files\Mister Download Manager\misterdownloadmanager.exe";

    /// The entry Options and the installer write (#226): the program, quoted, then `/startup`.
    #[test]
    fn the_startup_entry_starts_mdm_in_the_tray() {
        let cmd = startup_command(Path::new(EXE));
        assert_eq!(
            cmd,
            format!("\"{EXE}\" /startup"),
            "as tools/installer/mdm.iss writes it too"
        );
        let args = mdm_ipc::parse_args(&["/startup".to_owned()]).unwrap();
        assert!(args.startup);
        assert!(!startup_outdated(&cmd, Path::new(EXE)));
    }

    /// An entry of a version before 0.5.0, or of its installer, is written again; one for another
    /// copy of MDM, or one already up to date, is left alone.
    #[test]
    fn old_startup_entries_are_rewritten() {
        let exe = Path::new(EXE);
        // Options before 0.5.0, and the installer's: the program alone, quoted.
        assert!(startup_outdated(&format!("\"{EXE}\""), exe));
        // Written by hand: unquoted, in another case, with other slashes.
        assert!(startup_outdated(
            r"c:\program files\mister download manager\MISTERDOWNLOADMANAGER.EXE",
            exe
        ));
        assert!(startup_outdated(
            &format!("\"{}\"", EXE.replace('\\', "/").to_uppercase()),
            exe
        ));
        assert!(!startup_outdated(&format!("{EXE}2"), exe));
        // Already with it (any case).
        assert!(!startup_outdated(&format!("\"{EXE}\" /startup"), exe));
        assert!(!startup_outdated(&format!("\"{EXE}\" /STARTUP"), exe));
        // Another copy's (a portable one, a build elsewhere).
        assert!(!startup_outdated(
            r#""D:\mdm\misterdownloadmanager.exe""#,
            exe
        ));
        assert!(!startup_outdated("", exe));
    }

    /// The installer's "Start when Windows starts" writes the entry Options writes.
    #[test]
    fn the_installer_writes_the_same_entry() {
        let iss = include_str!("../../../tools/installer/mdm.iss");
        assert!(iss.contains(
            r#"ValueName: "MisterDownloadManager"; ValueData: """{app}\{#AppExe}"" /startup""#
        ));
    }
}

/// The work area (left, top, right, bottom) of the monitor nearest to screen point (x, y).
pub fn work_area(x: i32, y: i32) -> Option<[i32; 4]> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    };
    unsafe {
        let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        (GetMonitorInfoW(mon, &mut mi) != 0).then_some([
            mi.rcWork.left,
            mi.rcWork.top,
            mi.rcWork.right,
            mi.rcWork.bottom,
        ])
    }
}

/// The shell's icon for a file type or a folder (fileicons.rs), as Explorer shows it, from the
/// system image list that fits `px` pixels: small, large, extra large (16, 32, 48 at 100 %, more
/// with the system's scale), then jumbo (256) for anything bigger. The file need not exist. Run
/// on fileicons.rs's lookup thread: the first lookup of a type loads its shell handler.
///
/// One lookup at a time in the process (the drag picture asks from the UI thread): two threads
/// in the shell at once could miss an icon. A miss is tried once more (a handler's first load).
pub fn file_icon(what: &crate::fileicons::What, px: u32) -> Option<crate::fileicons::Native> {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _held = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    file_icon_once(what, px).or_else(|| file_icon_once(what, px))
}

fn file_icon_once(what: &crate::fileicons::What, px: u32) -> Option<crate::fileicons::Native> {
    use crate::fileicons::What;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY;
    use windows_sys::Win32::UI::Shell::SHGFI_SYSICONINDEX;
    com_on_this_thread();
    let (name, attrs) = match what {
        What::FolderOpen => return list_icon(open_folder_index()?, px),
        What::Folder => ("folder".to_string(), FILE_ATTRIBUTE_DIRECTORY),
        What::File(Some(ext)) => (format!("file.{ext}"), FILE_ATTRIBUTE_NORMAL),
        What::File(None) => ("file".to_string(), FILE_ATTRIBUTE_NORMAL),
    };
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: `info` is a zeroed SHFILEINFOW of the stated size; the name is NUL-terminated;
    // with SHGFI_USEFILEATTRIBUTES the file need not exist. SYSICONINDEX returns no icon to free.
    let index = unsafe {
        let mut info: SHFILEINFOW = zeroed();
        let ok = SHGetFileInfoW(
            wide.as_ptr(),
            attrs,
            &mut info,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_SYSICONINDEX | SHGFI_USEFILEATTRIBUTES,
        );
        if ok == 0 {
            return None;
        }
        info.iIcon
    };
    list_icon(index, px)
}

/// The system image lists' icon `index` at the list that fits `px` pixels (see `file_icon`).
fn list_icon(index: i32, px: u32) -> Option<crate::fileicons::Native> {
    use windows_sys::Win32::UI::Shell::{SHIL_EXTRALARGE, SHIL_JUMBO, SHIL_LARGE, SHIL_SMALL};
    let mut got: Option<(u32, Vec<u8>)> = None;
    for list in [SHIL_SMALL, SHIL_LARGE, SHIL_EXTRALARGE, SHIL_JUMBO] {
        if got.as_ref().is_some_and(|(side, _)| *side >= px) {
            break;
        }
        let Some((side, rgba)) = image_list_icon(list, index) else {
            continue;
        };
        // A type with no picture that big gets its smaller one in the jumbo list's top-left
        // corner: keep the smaller one then.
        if list == SHIL_JUMBO
            && let Some((prev, _)) = &got
            && drawn_within(&rgba, side, *prev)
        {
            break;
        }
        got = Some((side, rgba));
    }
    let (side, rgba) = got?;
    Some(crate::fileicons::Native::Rgba {
        side,
        rgba,
        premultiplied: false,
    })
}

/// Whether every visible pixel of the `side`-square `rgba` lies in its top-left `within` square.
fn drawn_within(rgba: &[u8], side: u32, within: u32) -> bool {
    rgba.as_chunks::<4>().0.iter().enumerate().all(|(i, c)| {
        let (x, y) = (i as u32 % side, i as u32 / side);
        c[3] == 0 || (x < within && y < within)
    })
}

/// COM for this thread (apartment-threaded, as the shell's icon handlers expect), once.
fn com_on_this_thread() {
    use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    thread_local!(static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    DONE.with(|done| {
        if !done.replace(true) {
            // SAFETY: no reserved pointer; the thread keeps COM for its lifetime.
            unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) };
        }
    });
}

/// The start of the shell's `IImageList` vtable (commoncontrols.h), as far as `GetIcon`. The list
/// is called through it rather than comctl32's `ImageList_GetIcon`, which needs the version 6
/// controls to read the shell's lists.
#[repr(C)]
struct ImageListVtbl {
    _query_interface: usize,
    _add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    // Add, ReplaceIcon, SetOverlayImage, Replace, AddMasked, Draw, Remove.
    _before_get_icon: [usize; 7],
    get_icon: unsafe extern "system" fn(
        *mut c_void,
        i32,
        u32,
        *mut windows_sys::Win32::UI::WindowsAndMessaging::HICON,
    ) -> windows_sys::core::HRESULT,
}

/// IID_IImageList, {46EB5926-582E-4017-9FDF-E8998DAA0950}.
const IID_IMAGE_LIST: windows_sys::core::GUID = windows_sys::core::GUID {
    data1: 0x46EB_5926,
    data2: 0x582E,
    data3: 0x4017,
    data4: [0x9F, 0xDF, 0xE8, 0x99, 0x8D, 0xAA, 0x09, 0x50],
};

/// Icon `index` of the system image list `list` (SHIL_*), as (side, RGBA).
fn image_list_icon(list: u32, index: i32) -> Option<(u32, Vec<u8>)> {
    use windows_sys::Win32::UI::Controls::ILD_TRANSPARENT;
    use windows_sys::Win32::UI::Shell::SHGetImageList;
    // SAFETY: SHGetImageList hands out an IImageList with a reference for us, released below; the
    // vtable is read only as far as GetIcon, whose icon hicon_rgba takes and destroys.
    unsafe {
        let mut list_ptr: *mut c_void = std::ptr::null_mut();
        if SHGetImageList(list as i32, &IID_IMAGE_LIST, &mut list_ptr) < 0 || list_ptr.is_null() {
            return None;
        }
        let vtbl = &**(list_ptr as *const *const ImageListVtbl);
        let mut icon = std::ptr::null_mut();
        let hr = (vtbl.get_icon)(list_ptr, index, ILD_TRANSPARENT, &mut icon);
        (vtbl.release)(list_ptr);
        if hr < 0 || icon.is_null() {
            return None;
        }
        hicon_rgba(icon)
    }
}

/// Windows' type name for a file name ("BIN File", "Compressed (zipped) Folder").
pub fn type_name(file_name: &str) -> Option<String> {
    use windows_sys::Win32::UI::Shell::SHGFI_TYPENAME;
    let name: Vec<u16> = file_name.encode_utf16().chain([0]).collect();
    // SAFETY: `info` is a zeroed SHFILEINFOW of the stated size; the name is NUL-terminated;
    // with SHGFI_USEFILEATTRIBUTES the file need not exist.
    unsafe {
        let mut info: SHFILEINFOW = zeroed();
        let ok = SHGetFileInfoW(
            name.as_ptr(),
            FILE_ATTRIBUTE_NORMAL,
            &mut info,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES,
        );
        // A copy: on 32-bit Windows the struct is packed, and its fields can't be borrowed.
        let type_name = info.szTypeName;
        let len = type_name.iter().position(|c| *c == 0).unwrap_or(0);
        (ok != 0 && len > 0).then(|| String::from_utf16_lossy(&type_name[..len]))
    }
}

/// `icon`'s pixels as (side, straight RGBA), at the size its bitmap has; the icon is destroyed.
/// An icon without alpha (an old one) takes its transparency from its mask.
unsafe fn hicon_rgba(
    icon: windows_sys::Win32::UI::WindowsAndMessaging::HICON,
) -> Option<(u32, Vec<u8>)> {
    use windows_sys::Win32::Graphics::Gdi::{BITMAP, GetObjectW};
    unsafe {
        let mut ii: ICONINFO = zeroed();
        let got = GetIconInfo(icon, &mut ii) != 0;
        let mut out = None;
        if got && !ii.hbmColor.is_null() {
            let mut bm: BITMAP = zeroed();
            let have = GetObjectW(
                ii.hbmColor as _,
                size_of::<BITMAP>() as i32,
                &mut bm as *mut BITMAP as *mut c_void,
            ) != 0;
            let side = bm.bmWidth;
            if have
                && side > 0
                && side == bm.bmHeight.abs()
                && side <= 1024
                && let Some(mut px) = dib_rgba(ii.hbmColor, side)
            {
                if !px.as_chunks::<4>().0.iter().any(|c| c[3] != 0) {
                    // The mask: white (set) where the icon is transparent.
                    let mask = (!ii.hbmMask.is_null())
                        .then(|| dib_rgba(ii.hbmMask, side))
                        .flatten();
                    for (i, c) in px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        c[3] = match &mask {
                            Some(m) if m[i * 4] != 0 => 0,
                            _ => 255,
                        };
                    }
                }
                out = Some((side as u32, px));
            }
        }
        if got {
            DeleteObject(ii.hbmColor as _);
            DeleteObject(ii.hbmMask as _);
        }
        DestroyIcon(icon);
        out
    }
}

/// The first `side` × `side` pixels of `bitmap`, top-down, as RGBA (32 bits per pixel).
unsafe fn dib_rgba(
    bitmap: windows_sys::Win32::Graphics::Gdi::HBITMAP,
    side: i32,
) -> Option<Vec<u8>> {
    unsafe {
        let mut bmi: BITMAPINFO = zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side,
            biHeight: -side, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..zeroed()
        };
        let mut px = vec![0u8; (side * side * 4) as usize];
        let dc = GetDC(std::ptr::null_mut());
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            side as u32,
            px.as_mut_ptr() as *mut c_void,
            &mut bmi,
            DIB_RGB_COLORS,
        );
        ReleaseDC(std::ptr::null_mut(), dc);
        (lines == side).then(|| {
            for c in px.as_chunks_mut::<4>().0 {
                c.swap(0, 2); // BGRA → RGBA
            }
            px
        })
    }
}

// ---- Thumbnails (preview.rs, #1368) -------------------------------------------------------------

/// The start of the shell's `IShellItemImageFactory` vtable (shobjidl_core.h): IUnknown, then
/// `GetImage`, its one method.
#[repr(C)]
struct ImageFactoryVtbl {
    _query_interface: usize,
    _add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_image: unsafe extern "system" fn(
        *mut c_void,
        windows_sys::Win32::Foundation::SIZE,
        i32,
        *mut windows_sys::Win32::Graphics::Gdi::HBITMAP,
    ) -> windows_sys::core::HRESULT,
}

/// IID_IShellItemImageFactory, {BCC18B79-BA16-442F-80C4-8A59C30C463B}.
const IID_IMAGE_FACTORY: windows_sys::core::GUID = windows_sys::core::GUID {
    data1: 0xBCC1_8B79,
    data2: 0xBA16,
    data3: 0x442F,
    data4: [0x80, 0xC4, 0x8A, 0x59, 0xC3, 0x0C, 0x46, 0x3B],
};

/// The shell's picture of the file at `path` (the preview pane, #1368), the one Explorer shows:
/// its thumbnail from whichever handler is registered for its type (pictures, videos, PDFs,
/// Office documents...), fitting `px` pixels with its shape kept; where there is none, its own
/// icon (a program's, a shortcut's), marked as an icon. A program, a shortcut or an icon file is
/// its icon first, as Explorer draws them: the shell's "thumbnail" of one is that icon, small, on
/// a white sheet. Run on preview.rs's pictures thread.
pub fn thumbnail(path: &std::path::Path, px: u32) -> Option<crate::preview::Picture> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{
        SHCreateItemFromParsingName, SIIGBF_ICONONLY, SIIGBF_RESIZETOFIT, SIIGBF_THUMBNAILONLY,
    };
    com_on_this_thread();
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let side = px.clamp(16, 1024) as i32;
    // SAFETY: the path is NUL-terminated; on success the factory carries a reference for us,
    // released below. Its vtable is read only as far as GetImage, whose bitmap is ours to read
    // and delete.
    unsafe {
        let mut factory: *mut c_void = std::ptr::null_mut();
        let hr = SHCreateItemFromParsingName(
            wide.as_ptr(),
            std::ptr::null_mut(),
            &IID_IMAGE_FACTORY,
            &mut factory,
        );
        if hr < 0 || factory.is_null() {
            return None;
        }
        let vtbl = &**(factory as *const *const ImageFactoryVtbl);
        let size = windows_sys::Win32::Foundation::SIZE { cx: side, cy: side };
        let mut got = None;
        let program = path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            [
                "exe", "msi", "com", "scr", "lnk", "ico", "cur", "dll", "appx", "msix",
            ]
            .iter()
            .any(|p| e.eq_ignore_ascii_case(p))
        });
        let thumbnail = (SIIGBF_RESIZETOFIT | SIIGBF_THUMBNAILONLY, false);
        let icon = (SIIGBF_RESIZETOFIT | SIIGBF_ICONONLY, true);
        let order = if program {
            [icon, thumbnail]
        } else {
            [thumbnail, icon]
        };
        for (flags, icon) in order {
            let mut bitmap: windows_sys::Win32::Graphics::Gdi::HBITMAP = std::ptr::null_mut();
            if (vtbl.get_image)(factory, size, flags, &mut bitmap) >= 0 && !bitmap.is_null() {
                let pixels = bitmap_rgba(bitmap);
                DeleteObject(bitmap as _);
                if let Some((w, h, rgba)) = pixels {
                    got = Some(crate::preview::Picture {
                        w,
                        h,
                        rgba,
                        premultiplied: true,
                        icon,
                    });
                    break;
                }
            }
        }
        (vtbl.release)(factory);
        got
    }
}

/// A bitmap's pixels as (width, height, RGBA), alpha premultiplied, as the shell's are; a
/// picture without alpha (a photo's thumbnail: every pixel 0) is opaque.
unsafe fn bitmap_rgba(
    bitmap: windows_sys::Win32::Graphics::Gdi::HBITMAP,
) -> Option<(u32, u32, Vec<u8>)> {
    use windows_sys::Win32::Graphics::Gdi::{BITMAP, GetObjectW};
    unsafe {
        let mut bm: BITMAP = zeroed();
        if GetObjectW(
            bitmap as _,
            size_of::<BITMAP>() as i32,
            &mut bm as *mut BITMAP as *mut c_void,
        ) == 0
        {
            return None;
        }
        let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
        if w <= 0 || h <= 0 || w > 4096 || h > 4096 {
            return None;
        }
        let mut bmi: BITMAPINFO = zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..zeroed()
        };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(std::ptr::null_mut());
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            h as u32,
            px.as_mut_ptr() as *mut c_void,
            &mut bmi,
            DIB_RGB_COLORS,
        );
        ReleaseDC(std::ptr::null_mut(), dc);
        if lines != h {
            return None;
        }
        let opaque = !px.as_chunks::<4>().0.iter().any(|c| c[3] != 0);
        for c in px.as_chunks_mut::<4>().0 {
            c.swap(0, 2); // BGRA → RGBA
            if opaque {
                c[3] = 255;
            }
        }
        Some((w as u32, h as u32, px))
    }
}

/// Windows' own "open folder" (Download complete's, as IDM shows), as its system image list index.
fn open_folder_index() -> Option<i32> {
    use windows_sys::Win32::UI::Shell::{
        SHGSI_SYSICONINDEX, SHGetStockIconInfo, SHSTOCKICONINFO, SIID_FOLDEROPEN,
    };
    // SAFETY: `info` is zeroed with its size set; SYSICONINDEX returns no icon to free.
    unsafe {
        let mut info: SHSTOCKICONINFO = zeroed();
        info.cbSize = size_of::<SHSTOCKICONINFO>() as u32;
        (SHGetStockIconInfo(SIID_FOLDEROPEN, SHGSI_SYSICONINDEX, &mut info) == 0)
            .then_some(info.iSysImageIndex)
    }
}

/// The drop target's OLE side (`droptarget.rs`): a minimal `IDropTarget` that accepts links
/// (UniformResourceLocatorW), text and files.
pub mod ole {

    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Arc, mpsc::Sender};

    use windows_sys::Win32::Foundation::HWND;

    type HResult = i32;
    const S_OK: HResult = 0;
    const E_NOINTERFACE: HResult = 0x8000_4002_u32 as i32;
    const DROPEFFECT_NONE: u32 = 0;
    const DROPEFFECT_COPY: u32 = 1;
    const CF_UNICODETEXT: u16 = 13;
    const CF_HDROP: u16 = 15;
    const TYMED_HGLOBAL: u32 = 1;
    const DVASPECT_CONTENT: u32 = 1;

    #[repr(C)]
    #[derive(PartialEq)]
    struct Guid(u32, u16, u16, [u8; 8]);
    const IID_IUNKNOWN: Guid = Guid(0, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
    const IID_IDROPTARGET: Guid = Guid(0x0000_0122, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

    #[repr(C)]
    struct PointL {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct FormatEtc {
        cf: u16,
        ptd: *mut c_void,
        aspect: u32,
        lindex: i32,
        tymed: u32,
    }

    #[repr(C)]
    struct StgMedium {
        tymed: u32,
        handle: *mut c_void,
        unk_for_release: *mut c_void,
    }

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn OleInitialize(reserved: *mut c_void) -> HResult;
        fn RegisterDragDrop(hwnd: HWND, target: *mut c_void) -> HResult;
        fn RevokeDragDrop(hwnd: HWND) -> HResult;
        fn ReleaseStgMedium(medium: *mut StgMedium);
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalLock(h: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(h: *mut c_void) -> i32;
        fn GlobalSize(h: *mut c_void) -> usize;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClipboardFormatW(name: *const u16) -> u32;
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn DragQueryFileW(hdrop: *mut c_void, i: u32, buf: *mut u16, cch: u32) -> u32;
    }

    /// IDataObject's vtable up to GetData (index 3), all we call.
    #[repr(C)]
    struct DataObjectVtbl {
        _query_interface: usize,
        _add_ref: usize,
        _release: usize,
        get_data:
            unsafe extern "system" fn(*mut c_void, *const FormatEtc, *mut StgMedium) -> HResult,
    }

    #[repr(C)]
    struct Vtbl {
        query_interface:
            unsafe extern "system" fn(*mut Target, *const Guid, *mut *mut c_void) -> HResult,
        add_ref: unsafe extern "system" fn(*mut Target) -> u32,
        release: unsafe extern "system" fn(*mut Target) -> u32,
        drag_enter:
            unsafe extern "system" fn(*mut Target, *mut c_void, u32, PointL, *mut u32) -> HResult,
        drag_over: unsafe extern "system" fn(*mut Target, u32, PointL, *mut u32) -> HResult,
        drag_leave: unsafe extern "system" fn(*mut Target) -> HResult,
        drop: unsafe extern "system" fn(*mut Target, *mut c_void, u32, PointL, *mut u32) -> HResult,
    }

    #[repr(C)]
    struct Target {
        vtbl: &'static Vtbl,
        refs: AtomicU32,
        tx: Sender<String>,
        over: Arc<AtomicBool>,
        /// What the current drag carries (decided at DragEnter).
        accepts: AtomicBool,
        /// Woken at enter, leave and drop: OLE's drag loop sends the window no input, so
        /// egui wouldn't draw the highlight, or take the drop, until something else came.
        wake: egui::Context,
    }

    static VTBL: Vtbl = Vtbl {
        query_interface,
        add_ref,
        release,
        drag_enter,
        drag_over,
        drag_leave,
        drop,
    };

    unsafe extern "system" fn query_interface(
        this: *mut Target,
        iid: *const Guid,
        out: *mut *mut c_void,
    ) -> HResult {
        // SAFETY: COM calls with valid pointers.
        unsafe {
            if *iid == IID_IUNKNOWN || *iid == IID_IDROPTARGET {
                add_ref(this);
                *out = this.cast();
                S_OK
            } else {
                *out = std::ptr::null_mut();
                E_NOINTERFACE
            }
        }
    }

    unsafe extern "system" fn add_ref(this: *mut Target) -> u32 {
        // SAFETY: `this` is a live Target (COM reference counting).
        unsafe { (*this).refs.fetch_add(1, Ordering::AcqRel) + 1 }
    }

    unsafe extern "system" fn release(this: *mut Target) -> u32 {
        // SAFETY: the last release frees the Box made in `Registration::new`.
        unsafe {
            let n = (*this).refs.fetch_sub(1, Ordering::AcqRel) - 1;
            if n == 0 {
                std::mem::drop(Box::from_raw(this));
            }
            n
        }
    }

    unsafe extern "system" fn drag_enter(
        this: *mut Target,
        data: *mut c_void,
        _keys: u32,
        _pt: PointL,
        effect: *mut u32,
    ) -> HResult {
        // SAFETY: valid for the call.
        unsafe {
            // Our own drag out (a download's file): not something to add (#1210).
            let ok = !super::own_drag_over_us() && !read(data).is_empty();
            (*this).accepts.store(ok, Ordering::Relaxed);
            (*this).over.store(ok, Ordering::Relaxed);
            (*this).wake.request_repaint();
            *effect = if ok { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
        }
        S_OK
    }

    unsafe extern "system" fn drag_over(
        this: *mut Target,
        _keys: u32,
        _pt: PointL,
        effect: *mut u32,
    ) -> HResult {
        // SAFETY: valid for the call.
        unsafe {
            *effect = if (*this).accepts.load(Ordering::Relaxed) {
                DROPEFFECT_COPY
            } else {
                DROPEFFECT_NONE
            };
        }
        S_OK
    }

    unsafe extern "system" fn drag_leave(this: *mut Target) -> HResult {
        // SAFETY: valid for the call.
        unsafe {
            (*this).over.store(false, Ordering::Relaxed);
            (*this).wake.request_repaint();
        }
        S_OK
    }

    unsafe extern "system" fn drop(
        this: *mut Target,
        data: *mut c_void,
        _keys: u32,
        _pt: PointL,
        effect: *mut u32,
    ) -> HResult {
        // SAFETY: valid for the call.
        unsafe {
            (*this).over.store(false, Ordering::Relaxed);
            let found = if super::own_drag_over_us() {
                Vec::new()
            } else {
                read(data)
            };
            *effect = if found.is_empty() {
                DROPEFFECT_NONE
            } else {
                DROPEFFECT_COPY
            };
            for s in found {
                let _ = (*this).tx.send(s);
            }
            (*this).wake.request_repaint();
        }
        S_OK
    }

    /// The addresses (or file paths) a drag carries: a link, else text that holds addresses,
    /// else dropped files.
    unsafe fn read(data: *mut c_void) -> Vec<String> {
        // SAFETY: `data` is the IDataObject OLE passed in.
        unsafe {
            let name: Vec<u16> = "UniformResourceLocatorW\0".encode_utf16().collect();
            let url_format = RegisterClipboardFormatW(name.as_ptr()) as u16;
            for cf in [url_format, CF_UNICODETEXT] {
                if let Some(text) = get_text(data, cf) {
                    let urls: Vec<String> = text
                        .split_whitespace()
                        .filter(|w| {
                            let w = w.to_ascii_lowercase();
                            w.starts_with("http://")
                                || w.starts_with("https://")
                                || w.starts_with("ftp://")
                                || w.starts_with("ftps://")
                                || w.starts_with("magnet:")
                        })
                        .map(str::to_owned)
                        .collect();
                    if !urls.is_empty() {
                        return urls;
                    }
                }
            }
            files(data)
        }
    }

    unsafe fn medium(data: *mut c_void, cf: u16) -> Option<StgMedium> {
        // SAFETY: IDataObject::GetData through its vtable.
        unsafe {
            let vtbl = *(data as *const *const DataObjectVtbl);
            let fmt = FormatEtc {
                cf,
                ptd: std::ptr::null_mut(),
                aspect: DVASPECT_CONTENT,
                lindex: -1,
                tymed: TYMED_HGLOBAL,
            };
            let mut m = StgMedium {
                tymed: 0,
                handle: std::ptr::null_mut(),
                unk_for_release: std::ptr::null_mut(),
            };
            (((*vtbl).get_data)(data, &fmt, &mut m) == S_OK && !m.handle.is_null()).then_some(m)
        }
    }

    unsafe fn get_text(data: *mut c_void, cf: u16) -> Option<String> {
        // SAFETY: a locked HGLOBAL of UTF-16, read within its size, then released.
        unsafe {
            let mut m = medium(data, cf)?;
            let p = GlobalLock(m.handle) as *const u16;
            let text = (!p.is_null()).then(|| {
                let n = GlobalSize(m.handle) / 2;
                let s = std::slice::from_raw_parts(p, n);
                let end = s.iter().position(|c| *c == 0).unwrap_or(n);
                String::from_utf16_lossy(&s[..end])
            });
            GlobalUnlock(m.handle);
            ReleaseStgMedium(&mut m);
            text
        }
    }

    unsafe fn files(data: *mut c_void) -> Vec<String> {
        // SAFETY: an HDROP medium, queried with DragQueryFileW, then released.
        unsafe {
            let Some(mut m) = medium(data, CF_HDROP) else {
                return Vec::new();
            };
            let n = DragQueryFileW(m.handle, u32::MAX, std::ptr::null_mut(), 0);
            let mut out = Vec::new();
            for i in 0..n {
                let len = DragQueryFileW(m.handle, i, std::ptr::null_mut(), 0);
                let mut buf = vec![0u16; len as usize + 1];
                DragQueryFileW(m.handle, i, buf.as_mut_ptr(), len + 1);
                out.push(String::from_utf16_lossy(&buf[..len as usize]));
            }
            ReleaseStgMedium(&mut m);
            out
        }
    }

    /// Our target registered on the drop window; revoked when dropped.
    pub struct Registration {
        hwnd: HWND,
        target: *mut Target,
    }

    impl Registration {
        /// None until the window exists (tried again next frame).
        pub fn new(
            title: &str,
            tx: Sender<String>,
            over: Arc<AtomicBool>,
            wake: &egui::Context,
        ) -> Option<Self> {
            let hwnd = crate::win32::find_own_window(title)?;
            let target = Box::into_raw(Box::new(Target {
                vtbl: &VTBL,
                refs: AtomicU32::new(1),
                tx,
                over,
                accepts: AtomicBool::new(false),
                wake: wake.clone(),
            }));
            // SAFETY: OLE on the UI thread (winit initialised it already: S_FALSE is fine);
            // any target winit registered goes first, then ours (RegisterDragDrop AddRefs it).
            unsafe {
                OleInitialize(std::ptr::null_mut());
                RevokeDragDrop(hwnd);
                if RegisterDragDrop(hwnd, target.cast()) != S_OK {
                    release(target);
                    return None;
                }
            }
            Some(Registration { hwnd, target })
        }

        /// Off-screen test copies only (MDM_TEST_DROP, droptarget.rs): `text` dropped on the
        /// window as a browser drops a link, without a mouse: a data object holding it as
        /// "UniformResourceLocatorW" goes to the drop target OLE has registered for the window
        /// (DragEnter, then Drop), as OLE's drag loop hands it. False when the window holds no
        /// registration of ours.
        pub fn test_drop(&self, text: &str) -> bool {
            use windows_sys::Win32::UI::WindowsAndMessaging::GetPropW;
            // OLE keeps the target registered for a window in this property of it (in the
            // process that registered it: the target itself).
            let prop: Vec<u16> = "OleDropTargetInterface\0".encode_utf16().collect();
            // SAFETY: a property read on our own window.
            let registered = unsafe { GetPropW(self.hwnd, prop.as_ptr()) };
            if registered != self.target.cast() {
                tracing::warn!("test drop: the window holds no drop target of ours");
                return false;
            }
            // `files:<path>|<path>`: those files, as Explorer drags them (CF_HDROP: a
            // DROPFILES header, then each path, a second NUL at the end).
            let data = Box::into_raw(Box::new(match text.strip_prefix("files:") {
                Some(paths) => TestData {
                    vtbl: &TEST_DATA_VTBL,
                    text: paths
                        .split('|')
                        .flat_map(|p| p.encode_utf16().chain(Some(0)))
                        .chain(Some(0))
                        .collect(),
                    files: true,
                },
                None => TestData {
                    vtbl: &TEST_DATA_VTBL,
                    text: text.encode_utf16().chain(Some(0)).collect(),
                    files: false,
                },
            }));
            let target = registered as *mut Target;
            let mut effect = DROPEFFECT_COPY;
            // SAFETY: our live target, called through its vtable as OLE does, with a data
            // object that lives until both calls return.
            unsafe {
                let pt = PointL { x: 0, y: 0 };
                ((*target).vtbl.drag_enter)(target, data.cast(), 0, pt, &mut effect);
                let pt = PointL { x: 0, y: 0 };
                ((*target).vtbl.drop)(target, data.cast(), 0, pt, &mut effect);
                std::mem::drop(Box::from_raw(data));
            }
            tracing::info!("test drop: {text} (effect {effect})");
            effect == DROPEFFECT_COPY
        }
    }

    /// The data object of [`Registration::test_drop`]: its text as a link (or plain text), or
    /// files, in memory the receiver frees (ReleaseStgMedium).
    #[repr(C)]
    struct TestData {
        vtbl: &'static TestDataVtbl,
        /// The link, or (`files`) the files' paths, each ending in a NUL, then one more.
        text: Vec<u16>,
        files: bool,
    }

    /// IDataObject's vtable up to GetData, all the receiver calls.
    #[repr(C)]
    struct TestDataVtbl {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> HResult,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        get_data:
            unsafe extern "system" fn(*mut TestData, *const FormatEtc, *mut StgMedium) -> HResult,
    }

    static TEST_DATA_VTBL: TestDataVtbl = TestDataVtbl {
        query_interface: test_data_query,
        add_ref: test_data_ref,
        release: test_data_ref,
        get_data: test_data_get,
    };

    unsafe extern "system" fn test_data_query(
        _this: *mut c_void,
        _iid: *const Guid,
        out: *mut *mut c_void,
    ) -> HResult {
        // SAFETY: `out` is the caller's.
        unsafe { *out = std::ptr::null_mut() };
        E_NOINTERFACE
    }

    /// Owned by test_drop for the calls: no counting.
    unsafe extern "system" fn test_data_ref(_this: *mut c_void) -> u32 {
        1
    }

    unsafe extern "system" fn test_data_get(
        this: *mut TestData,
        fmt: *const FormatEtc,
        out: *mut StgMedium,
    ) -> HResult {
        const DV_E_FORMATETC: HResult = 0x8004_0064_u32 as i32;
        const GMEM_MOVEABLE: u32 = 2;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
        }
        // SAFETY: valid pointers for the call; the memory is filled within its size and handed
        // to the caller, who releases it.
        unsafe {
            let name: Vec<u16> = "UniformResourceLocatorW\0".encode_utf16().collect();
            let url_format = RegisterClipboardFormatW(name.as_ptr()) as u16;
            let files = (*this).files;
            let asked = (*fmt).cf;
            if files != (asked == CF_HDROP)
                || (!files && asked != url_format && asked != CF_UNICODETEXT)
            {
                return DV_E_FORMATETC;
            }
            // DROPFILES: where the paths start (after its 20 bytes), a point, "non-client",
            // and that they are UTF-16.
            let head: [u32; 5] = if files { [20, 0, 0, 0, 1] } else { [0; 5] };
            let head_len = if files { 20 } else { 0 };
            let text = &(*this).text;
            let h = GlobalAlloc(GMEM_MOVEABLE, head_len + text.len() * 2);
            let p = GlobalLock(h) as *mut u8;
            if p.is_null() {
                return DV_E_FORMATETC;
            }
            std::ptr::copy_nonoverlapping(head.as_ptr().cast::<u8>(), p, head_len);
            std::ptr::copy_nonoverlapping(
                text.as_ptr().cast::<u8>(),
                p.add(head_len),
                text.len() * 2,
            );
            GlobalUnlock(h);
            *out = StgMedium {
                tymed: TYMED_HGLOBAL,
                handle: h,
                unk_for_release: std::ptr::null_mut(),
            };
        }
        S_OK
    }

    impl Drop for Registration {
        fn drop(&mut self) {
            // SAFETY: revoke OLE's reference, then ours.
            unsafe {
                RevokeDragDrop(self.hwnd);
                release(self.target);
            }
        }
    }
}

/// A named mutex held while the app runs, so the installer can tell (Inno Setup's `AppMutex`)
/// and wait for `/exit` to finish before replacing or removing the program. The handle closes
/// with the process.
pub fn mark_running() {
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let name: Vec<u16> = "MisterDownloadManager.Running\0".encode_utf16().collect();
    // SAFETY: NUL-terminated name; the handle is deliberately kept for the process's life.
    unsafe {
        CreateMutexW(std::ptr::null(), 0, name.as_ptr());
    }
}

// ---- Crash reports (crash.rs, mdm-crash) -------------------------------------------------------

static CRASH_HANDLER: std::sync::OnceLock<mdm_crash::crash_handler::CrashHandler> =
    std::sync::OnceLock::new();

/// Catch native crashes (access violations, stack overflows, … : Windows' structured exceptions)
/// and have `reporter`'s monitor dump this process when one comes. False when it can't attach.
pub fn attach_crash_handler(reporter: std::sync::Arc<mdm_crash::client::Reporter>) -> bool {
    use mdm_crash::crash_handler::{CrashEventResult, CrashHandler, make_crash_event};
    // SAFETY: the closure runs in the exception's context; it only sends the dump request over
    // the monitor's socket, when its connection is open (no allocation needed by minidumper's
    // request; before it is, the dump is refused and the process dies the system's way).
    let event = unsafe { make_crash_event(move |cc| CrashEventResult::Handled(reporter.dump(cc))) };
    match CrashHandler::attach(event) {
        Ok(h) => CRASH_HANDLER.set(h).is_ok(),
        Err(e) => {
            tracing::warn!("crash handler not attached: {e}");
            false
        }
    }
}

/// Have the monitor dump this process now (a panic, a freeze): every thread, this one asking.
/// The process goes on.
pub fn dump_now() -> bool {
    CRASH_HANDLER.get().is_some_and(|h| {
        matches!(
            h.simulate_exception(None),
            mdm_crash::crash_handler::CrashEventResult::Handled(true)
        )
    })
}

/// This thread's id as Windows (and so the dump) knows it.
pub fn thread_id() -> u32 {
    // SAFETY: a plain query.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
}

/// Tell `power` when the computer is about to sleep (`true`) and when it woke (`false`), on a
/// thread of the system's own, so a window thread that is stuck as the computer goes to sleep
/// doesn't hold the news back (crash.rs's freeze watchdog, #2537). Windows 8 and later
/// (`PowerRegisterSuspendResumeNotification`, looked up at run time: Windows 7 has none, and
/// its watchdog sees a sleep by its clocks alone). False when it couldn't be asked for.
pub fn watch_power(power: fn(bool)) -> bool {
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    use windows_sys::Win32::System::Power::DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND,
    };
    type Register = unsafe extern "system" fn(u32, *mut c_void, *mut *mut c_void) -> u32;
    static POWER: std::sync::OnceLock<fn(bool)> = std::sync::OnceLock::new();
    if POWER.set(power).is_err() {
        return false;
    }
    unsafe extern "system" fn on_power(_: *const c_void, kind: u32, _: *const c_void) -> u32 {
        let asleep = match kind {
            PBT_APMSUSPEND => true,
            PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => false,
            _ => return 0,
        };
        if let Some(power) = POWER.get() {
            power(asleep);
        }
        0
    }
    let name: Vec<u16> = "powrprof.dll\0".encode_utf16().collect();
    // SAFETY: a NUL-terminated System32 DLL name; the module stays loaded for the process's
    // life. The parameters are leaked: the system keeps the pointer for as long as the
    // registration, which is never undone (the process's life). The callback only reads a
    // `OnceLock` and stores atomics (crash.rs `power`), from any thread.
    unsafe {
        let module = LoadLibraryExW(
            name.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if module.is_null() {
            return false;
        }
        let Some(register) = GetProcAddress(
            module,
            c"PowerRegisterSuspendResumeNotification".as_ptr().cast(),
        ) else {
            return false;
        };
        let register =
            std::mem::transmute::<unsafe extern "system" fn() -> isize, Register>(register);
        let params: &'static mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS =
            Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
                Callback: Some(on_power),
                Context: std::ptr::null_mut(),
            }));
        let mut handle: *mut c_void = std::ptr::null_mut();
        register(
            DEVICE_NOTIFY_CALLBACK,
            (params as *mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS).cast(),
            &mut handle,
        ) == 0
    }
}

/// How many threads this program has now.
#[cfg(test)]
pub fn thread_count() -> usize {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    // SAFETY: the snapshot is checked and closed; the entry is a local with its size set.
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        assert_ne!(all, INVALID_HANDLE_VALUE, "no snapshot of the threads");
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut count = 0;
        let mut more = Thread32First(all, &mut entry);
        while more != 0 {
            count += usize::from(entry.th32OwnerProcessID == std::process::id());
            more = Thread32Next(all, &mut entry);
        }
        CloseHandle(all);
        count
    }
}

/// Give this process's working set back to the system while every window is out of sight
/// (#72, #2446: hidden to the tray or minimized): the pages go to the standby list, still in
/// RAM, and come back on first touch (soft faults, no disk). What Task Manager's "Memory" column
/// shows for a tray app is this working set.
pub fn trim_working_set() {
    use windows_sys::Win32::System::ProcessStatus::EmptyWorkingSet;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: a plain call on this process's own pseudo-handle.
    let ok = unsafe { EmptyWorkingSet(GetCurrentProcess()) } != 0;
    if !ok {
        tracing::debug!("EmptyWorkingSet failed");
    }
}

/// A file mapped into memory read-only (#2448): the system's font files, which egui draws with
/// straight from the file, shared with every other program that has them, instead of a private
/// copy of each (some 6 MB at start, Segoe UI and the four others).
///
/// The file stays open while it is mapped, shared for reading and deleting but not for writing:
/// nobody can write to it meanwhile (a program that has it open for writing already makes the
/// mapping fail, and the file is read instead), so the bytes never change under egui. A font
/// replaced while MDM runs (an update renames or deletes the old file and puts the new one in
/// its place, as Windows Update and installers do) leaves this mapping on the old file's bytes;
/// the fonts loaded after that (a change of language or font) map the new one.
pub struct MappedFile {
    file: windows_sys::Win32::Foundation::HANDLE,
    mapping: windows_sys::Win32::Foundation::HANDLE,
    view: windows_sys::Win32::System::Memory::MEMORY_MAPPED_VIEW_ADDRESS,
    len: usize,
}

// SAFETY: the view is read-only memory that nothing writes while it is mapped (see above), and
// the handles are only closed in `drop`.
unsafe impl Send for MappedFile {}
// SAFETY: as for Send: shared, it is only read.
unsafe impl Sync for MappedFile {}

impl AsRef<[u8]> for MappedFile {
    fn as_ref(&self) -> &[u8] {
        // SAFETY: `view` is `len` readable bytes, mapped until `drop`, and nobody may write the
        // file meanwhile.
        unsafe { std::slice::from_raw_parts(self.view.Value as *const u8, self.len) }
    }
}

impl Drop for MappedFile {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Memory::UnmapViewOfFile;
        // SAFETY: the view and the two handles are this value's own, released once.
        unsafe {
            UnmapViewOfFile(self.view);
            CloseHandle(self.mapping);
            CloseHandle(self.file);
        }
    }
}

/// The file at `path` mapped read-only ([`MappedFile`]), or None when it can't be (missing,
/// empty, larger than `max` bytes, or open for writing elsewhere): the caller reads it then.
pub fn map_file(path: &std::path::Path, max: u64) -> Option<MappedFile> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_DELETE, FILE_SHARE_READ, GetFileSizeEx,
        OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Memory::{
        CreateFileMappingW, FILE_MAP_READ, MapViewOfFile, PAGE_READONLY,
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: `wide` is a NUL-ended path alive for the call; each handle is checked, and closed
    // here on failure or by `MappedFile` once it holds it.
    unsafe {
        let file = CreateFileW(
            wide.as_ptr(),
            GENERIC_READ,
            // Not FILE_SHARE_WRITE: no one may write it while it is mapped.
            FILE_SHARE_READ | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        );
        if file == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut size = 0i64;
        if GetFileSizeEx(file, &mut size) == 0 || size <= 0 || size as u64 > max {
            CloseHandle(file);
            return None;
        }
        let mapping = CreateFileMappingW(
            file,
            std::ptr::null(),
            PAGE_READONLY,
            0,
            0,
            std::ptr::null(),
        );
        if mapping.is_null() {
            CloseHandle(file);
            return None;
        }
        let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0);
        if view.Value.is_null() {
            CloseHandle(mapping);
            CloseHandle(file);
            return None;
        }
        Some(MappedFile {
            file,
            mapping,
            view,
            len: size as usize,
        })
    }
}

/// This process's hard page faults so far: the pages Windows had to read back from the disk
/// (the paging file, or a mapped file such as a font) because they were no longer in memory
/// (#2196). `NtQuerySystemInformation`'s list of processes is the one place Windows counts them
/// per process (`HardFaultCount`, Windows 7 on); it lists every process of the computer, a few
/// milliseconds, so the freeze watchdog asks only once a frame is already long. None when
/// ntdll doesn't answer.
pub fn hard_faults() -> Option<u64> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    type Query = unsafe extern "system" fn(u32, *mut c_void, u32, *mut u32) -> i32;
    /// The start of a SYSTEM_PROCESS_INFORMATION entry, up to its process id: the same fields on
    /// 32 and 64 bits, only the pointers' sizes (and so the id's place) differ.
    #[repr(C)]
    struct Head {
        next: u32,
        threads: u32,
        private_set: i64,
        hard_faults: u32,
        threads_peak: u32,
        cycles: u64,
        created: i64,
        user: i64,
        kernel: i64,
        name_len: u16,
        name_max: u16,
        name: *const u16,
        priority: i32,
        pid: usize,
    }
    const SYSTEM_PROCESS_INFORMATION: u32 = 5;
    const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004_u32 as i32;
    static QUERY: std::sync::OnceLock<Option<Query>> = std::sync::OnceLock::new();
    let query = (*QUERY.get_or_init(|| {
        let name: Vec<u16> = "ntdll.dll\0".encode_utf16().collect();
        // SAFETY: ntdll is in every process and never unloaded; the name is NUL-terminated, and
        // the function's signature is NtQuerySystemInformation's.
        unsafe {
            let module = GetModuleHandleW(name.as_ptr());
            if module.is_null() {
                return None;
            }
            GetProcAddress(module, c"NtQuerySystemInformation".as_ptr().cast())
                .map(|p| std::mem::transmute::<unsafe extern "system" fn() -> isize, Query>(p))
        }
    }))?;
    // SAFETY: a plain query.
    let me = unsafe { GetCurrentProcessId() } as usize;
    // u64s: the entries' 8-byte fields aligned.
    let mut buf: Vec<u64> = vec![0; 64 * 1024];
    for _ in 0..4 {
        let bytes = (buf.len() * 8) as u32;
        let mut needed = 0u32;
        // SAFETY: the buffer is `bytes` long and written by the call only within that.
        let status = unsafe {
            query(
                SYSTEM_PROCESS_INFORMATION,
                buf.as_mut_ptr().cast(),
                bytes,
                &mut needed,
            )
        };
        if status == STATUS_INFO_LENGTH_MISMATCH {
            // More processes since: room for them and a few more.
            buf = vec![0; (needed as usize + 64 * 1024) / 8 + 1];
            continue;
        }
        if status < 0 {
            return None;
        }
        let base = buf.as_ptr().cast::<u8>();
        let end = bytes as usize;
        let mut at = 0usize;
        while at + size_of::<Head>() <= end {
            // SAFETY: inside the buffer the call filled (checked above); entries start at
            // 8-byte multiples, read unaligned anyway.
            let head = unsafe { std::ptr::read_unaligned(base.add(at).cast::<Head>()) };
            if head.pid == me {
                return Some(u64::from(head.hard_faults));
            }
            if head.next == 0 {
                return None;
            }
            at += head.next as usize;
        }
        return None;
    }
    None
}

#[cfg(test)]
mod hard_fault_tests {
    /// This process is found in the system's list, and its count only grows.
    #[test]
    fn this_process_hard_faults_are_counted() {
        let first = super::hard_faults().expect("this process in the system's list");
        let then = super::hard_faults().expect("still there");
        assert!(then >= first, "{first} then {then}");
    }
}

/// Thread `tid`'s processor time so far, and this process's page faults so far (soft ones
/// included: Windows counts no hard faults per process here, [`hard_faults`] does): crash.rs's
/// freeze notes.
pub fn thread_usage(tid: u32) -> Option<crate::crash::Usage> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetThreadTimes, OpenThread, THREAD_QUERY_LIMITED_INFORMATION,
    };
    // 100 ns units to ms.
    let ms = |t: FILETIME| (((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64) / 10_000;
    // SAFETY: the handle is checked and closed; the out-parameters are locals of the right size.
    unsafe {
        let h = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, tid);
        if h.is_null() {
            return None;
        }
        let z = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut created, mut exited, mut kernel, mut user) = (z, z, z, z);
        let ok = GetThreadTimes(h, &mut created, &mut exited, &mut kernel, &mut user) != 0;
        CloseHandle(h);
        if !ok {
            return None;
        }
        let mut m: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        m.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let faults = (GetProcessMemoryInfo(GetCurrentProcess(), &mut m, m.cb) != 0)
            .then_some(m.PageFaultCount as u64);
        Some(crate::crash::Usage {
            cpu_ms: ms(kernel) + ms(user),
            faults,
            // Windows counts no page-ins per process here (macOS's, unix.rs).
            pageins: None,
        })
    }
}

/// Is process `pid` still running?
pub fn process_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    // SAFETY: the handle is checked and closed.
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if h.is_null() {
            return false;
        }
        let running = WaitForSingleObject(h, 0) == WAIT_TIMEOUT;
        CloseHandle(h);
        running
    }
}

/// The command line in this windowed program (main.rs, `misterdownloadmanager-cli`'s
/// launcher started it): the console it was started from, for what it prints and reads and for
/// Ctrl+C. Input and output the launcher handed over stay as they are (a file, a pipe, the console
/// itself); only those it didn't have get the console's. With the launcher's process id, this
/// process ends when the launcher does first (killed): nothing else would wait for it.
pub fn cli_console(launcher: Option<u32>) {
    use windows_sys::Win32::Foundation::{
        GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE,
        STD_OUTPUT_HANDLE, SetStdHandle,
    };
    use windows_sys::Win32::System::Threading::{
        INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    let usable = |h: HANDLE| !h.is_null() && h != INVALID_HANDLE_VALUE;
    let ids = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE];
    // SAFETY: plain queries and settings of this process's standard handles; the names are
    // NUL-terminated, and the handles opened are kept for the process's life.
    unsafe {
        let given = ids.map(|id| GetStdHandle(id));
        if AttachConsole(ATTACH_PARENT_PROCESS) != 0 {
            for (id, h) in ids.into_iter().zip(given) {
                if usable(h) {
                    SetStdHandle(id, h);
                } else if !usable(GetStdHandle(id)) {
                    let name = if id == STD_INPUT_HANDLE {
                        "CONIN$\0"
                    } else {
                        "CONOUT$\0"
                    };
                    let name: Vec<u16> = name.encode_utf16().collect();
                    let console = CreateFileW(
                        name.as_ptr(),
                        GENERIC_READ | GENERIC_WRITE,
                        FILE_SHARE_READ | FILE_SHARE_WRITE,
                        std::ptr::null(),
                        OPEN_EXISTING,
                        0,
                        std::ptr::null_mut(),
                    );
                    if usable(console) {
                        SetStdHandle(id, console);
                    }
                }
            }
        }
        let watched = launcher.map_or(std::ptr::null_mut(), |pid| {
            OpenProcess(PROCESS_SYNCHRONIZE, 0, pid)
        });
        if !watched.is_null() {
            // A handle isn't Send; its value is, and the handle stays open.
            let watched = watched as usize;
            std::thread::spawn(move || {
                WaitForSingleObject(watched as HANDLE, INFINITE);
                std::process::exit(1);
            });
        }
    }
}

/// The OpenGL driver in its own words, for the log and the crash reports (#280): its renderer
/// (the graphics card) and version, which on Windows carries the driver's build (Intel's
/// "4.6.0 - Build 31.0.101.…", NVIDIA's "4.6.0 NVIDIA 5xx.xx"). Linux and macOS: unix.rs.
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

/// Mesa's OpenGL (`opengl32.dll`, llvmpipe, in MDM's tools folder: #476) loaded in place of
/// Windows' own, before OpenGL starts (renderer.rs). MDM's program imports Windows' OpenGL
/// delay-loaded (build.rs, `/DELAYLOAD:opengl32.dll`): nothing has loaded an `opengl32.dll` before
/// OpenGL's first start, and once this one is loaded by its full path, every later load by name
/// (eframe's, GDI's pixel formats, the delay-loaded imports) is answered with it, as Windows does
/// for a DLL of that name loaded already. Its own DLLs (Mesa's `libgallium_wgl.dll`) come from
/// its folder, the rest from System32 only. It stays loaded for the process's life.
///
/// Refused when an `opengl32.dll` is loaded already (Windows' own: a start with OpenGL before
/// this one): MDM draws the next way then.
pub fn load_mesa(dll: &std::path::Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::Foundation::{ERROR_INVALID_PARAMETER, GetLastError, HMODULE};
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleFileNameW, GetModuleHandleW, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
        LOAD_LIBRARY_SEARCH_SYSTEM32, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
    };
    let path_of = |m: HMODULE| {
        let mut buf = [0u16; 1024];
        // SAFETY: a loaded module's handle and a buffer of the length given.
        let n = unsafe { GetModuleFileNameW(m, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        String::from_utf16_lossy(&buf[..n.min(buf.len())])
    };
    let name: Vec<u16> = "opengl32.dll\0".encode_utf16().collect();
    // SAFETY: a NUL-terminated name; only looked up, nothing loaded.
    let before = unsafe { GetModuleHandleW(name.as_ptr()) };
    if !before.is_null() {
        return Err(format!(
            "an OpenGL is loaded already ({}): Mesa's can't take its place",
            path_of(before)
        ));
    }
    // llvmpipe only: MDM's own Mesa build has no Direct3D 12 driver, but pal1000's (what lists
    // before it named, still installed where it was) has, which would draw on WARP again. Set
    // before Mesa is loaded (its C runtime takes the environment then); MDM itself reads no
    // GALLIUM_ variable.
    // SAFETY: Windows' environment is the process's own block, written through Rust's lock.
    unsafe { std::env::set_var("GALLIUM_DRIVER", "llvmpipe") };
    let path: Vec<u16> = dll.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: a NUL-terminated full path; the flags keep its imports to its own folder and
    // System32.
    let mut module = unsafe {
        LoadLibraryExW(
            path.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
    // Windows 7 without KB2533623 has no LOAD_LIBRARY_SEARCH_ flags: the DLL's own folder first
    // for its imports, as the older flag says.
    // SAFETY: reads this thread's last error, then the same load as above.
    if module.is_null() && unsafe { GetLastError() } == ERROR_INVALID_PARAMETER {
        module = unsafe {
            LoadLibraryExW(
                path.as_ptr(),
                std::ptr::null_mut(),
                LOAD_WITH_ALTERED_SEARCH_PATH,
            )
        };
    }
    if module.is_null() {
        let e = std::io::Error::last_os_error();
        return Err(format!("{} couldn't be loaded: {e}", dll.display()));
    }
    // SAFETY: as above.
    let by_name = unsafe { GetModuleHandleW(name.as_ptr()) };
    if by_name != module {
        return Err(format!(
            "opengl32.dll by name is {}, not Mesa's",
            path_of(by_name)
        ));
    }
    Ok(())
}

/// The graphics adapters and their drivers' versions, as Direct3D 12 sees them (DXGI; the
/// version as wgpu writes it, "32.0.15.6224"), and whether each is a software renderer (WARP):
/// a remembered failure is tried again once they change (renderer.rs, #1205). Read without
/// starting Direct3D 12 on any of them. None when DXGI can't say.
pub fn graphics_drivers() -> Option<Vec<(String, String, bool)>> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIDevice, IDXGIFactory1,
    };
    use windows::core::Interface as _;
    // SAFETY: a DXGI factory and its adapters, asked for their descriptions and their drivers'
    // versions only; each COM object is released when dropped.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut list = Vec::new();
        // EnumAdapters1 fails past the last one (DXGI_ERROR_NOT_FOUND).
        for i in 0..32 {
            let Ok(adapter) = factory.EnumAdapters1(i) else {
                break;
            };
            let Ok(desc) = adapter.GetDesc1() else {
                continue;
            };
            let end = desc.Description.iter().position(|&c| c == 0);
            let name = String::from_utf16_lossy(&desc.Description[..end.unwrap_or(128)]);
            let version = adapter
                .CheckInterfaceSupport(&IDXGIDevice::IID)
                .map_or_else(
                    |_| String::new(),
                    |v| {
                        let v = v as u64;
                        format!(
                            "{}.{}.{}.{}",
                            (v >> 48) as u16,
                            (v >> 32) as u16,
                            (v >> 16) as u16,
                            v as u16
                        )
                    },
                );
            let software = desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0;
            list.push((name.trim().to_owned(), version, software));
        }
        Some(list)
    }
}

/// Tests only: the processor time the calling thread has used so far (user and kernel). A test
/// that bounds how much work something is measures this, not the clock: on a busy computer the
/// thread waits for a processor, and the clock counts that wait too.
#[cfg(test)]
pub fn thread_cpu_time() -> std::time::Duration {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: the pseudo-handle of the calling thread, never closed; four FILETIMEs to fill.
    let ok = unsafe {
        GetThreadTimes(
            GetCurrentThread(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    };
    assert!(ok != 0, "{}", std::io::Error::last_os_error());
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    // In units of 100 ns.
    std::time::Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
}

/// Windows' clipboard sequence number: it changes each time the clipboard does, and asking for
/// it neither opens the clipboard nor waits for its owner (clipboard.rs: the watch for copied
/// links reads the clipboard only when it changed).
pub fn clipboard_sequence() -> u32 {
    // SAFETY: takes nothing, returns a number.
    unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() }
}

/// Tests only: a clipboard apart from the person's at this computer (#1103).
///
/// Windows keeps one clipboard per window station; the person's is on the interactive one,
/// `WinSta0`. [`in_private_clipboard`] runs a test again in a process of its own that moves to
/// another window station (and a desktop on it) before it touches the clipboard: there the test
/// reads and writes with the real clipboard functions, arboard's and MDM's own, and the person's
/// clipboard is neither read nor written. Without a name, Windows makes (or opens) the window
/// station of the logon session, `Service-0x0-…$`, which shows nothing and whose clipboard no
/// program of the person's uses (a window station with a name of its own is refused to a
/// standard user). Every such test process of the session shares it, those of another test run
/// at the same time (another checkout) too, so they take turns ([`SessionTurn`]).
///
/// [`in_private_clipboard`]: private_clipboard::in_private_clipboard
#[cfg(test)]
pub mod private_clipboard {
    use std::ffi::c_void;

    /// Set in the process [`in_private_clipboard`] starts: the test runs there, and only there.
    const CHILD: &str = "MDM_TEST_PRIVATE_CLIPBOARD";

    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateWindowStationW(
            name: *const u16,
            flags: u32,
            access: u32,
            sa: *const c_void,
        ) -> *mut c_void;
        fn SetProcessWindowStation(winsta: *mut c_void) -> i32;
        fn GetProcessWindowStation() -> *mut c_void;
        fn GetUserObjectInformationW(
            object: *mut c_void,
            index: i32,
            info: *mut c_void,
            len: u32,
            needed: *mut u32,
        ) -> i32;
        fn CreateDesktopW(
            name: *const u16,
            device: *const u16,
            devmode: *const c_void,
            flags: u32,
            access: u32,
            sa: *const c_void,
        ) -> *mut c_void;
        fn SetThreadDesktop(desktop: *mut c_void) -> i32;
        fn GetThreadDesktop(thread: u32) -> *mut c_void;
        fn OpenClipboard(owner: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn GetProcessHeap() -> *mut c_void;
        fn HeapValidate(heap: *mut c_void, flags: u32, block: *const c_void) -> i32;
    }

    const WINSTA_ALL_ACCESS: u32 = 0x37F;
    const GENERIC_ALL: u32 = 0x1000_0000;
    const UOI_NAME: i32 = 2;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// A window station's name (empty: unknown).
    fn station_name(winsta: *mut c_void) -> String {
        let mut buf = [0u16; 256];
        let mut needed = 0;
        // SAFETY: the buffer and its size in bytes; the name comes back NUL-terminated.
        let ok = unsafe {
            GetUserObjectInformationW(
                winsta,
                UOI_NAME,
                buf.as_mut_ptr().cast(),
                size_of_val(&buf) as u32,
                &mut needed,
            )
        };
        if ok == 0 {
            return String::new();
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }

    /// The test's window station and desktop (their handles, as numbers: every thread joins).
    pub struct PrivateClipboard {
        winsta: usize,
        desktop: usize,
    }

    impl PrivateClipboard {
        /// Move this process to a window station other than the one it started on (the
        /// person's), and this thread to a desktop on it. Panics, before anything uses the
        /// clipboard, unless both moved.
        fn enter() -> Self {
            assert!(
                std::env::var_os(CHILD).is_some(),
                "only in the process in_private_clipboard starts"
            );
            // SAFETY: takes nothing; the process's handle, not closed.
            let started_on = station_name(unsafe { GetProcessWindowStation() });
            // SAFETY: no name, no security attributes; the handle is checked.
            let winsta = unsafe {
                CreateWindowStationW(std::ptr::null(), 0, WINSTA_ALL_ACCESS, std::ptr::null())
            };
            assert!(
                !winsta.is_null(),
                "no window station: {}",
                std::io::Error::last_os_error()
            );
            let name = station_name(winsta);
            assert!(
                !name.is_empty() && name != started_on && !name.eq_ignore_ascii_case("WinSta0"),
                "window station {name:?}, started on {started_on:?}"
            );
            // SAFETY: the handle just made.
            let moved = unsafe { SetProcessWindowStation(winsta) };
            assert!(
                moved != 0,
                "process not moved: {}",
                std::io::Error::last_os_error()
            );
            let desk = wide(&format!("mdm-test-{}", std::process::id()));
            // SAFETY: a NUL-terminated name, no device, mode or security attributes; it is made
            // on the process's window station, the test's.
            let desktop = unsafe {
                CreateDesktopW(
                    desk.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    0,
                    GENERIC_ALL,
                    std::ptr::null(),
                )
            };
            assert!(
                !desktop.is_null(),
                "no desktop: {}",
                std::io::Error::last_os_error()
            );
            let clip = PrivateClipboard {
                winsta: winsta as usize,
                desktop: desktop as usize,
            };
            clip.join();
            clip
        }

        /// Put the calling thread on the test's desktop: each thread that uses the clipboard,
        /// first. Panics unless the thread and its process are on the test's window station.
        pub fn join(&self) {
            // SAFETY: the desktop made in `enter`, open for the process's life; the handles
            // compared are only read.
            unsafe {
                let set = SetThreadDesktop(self.desktop as *mut c_void);
                assert!(
                    set != 0,
                    "thread not moved: {}",
                    std::io::Error::last_os_error()
                );
                assert_eq!(
                    GetThreadDesktop(GetCurrentThreadId()) as usize,
                    self.desktop
                );
                assert_eq!(GetProcessWindowStation() as usize, self.winsta);
            }
        }
    }

    /// One test process at a time on the logon session's window station, of every test run on
    /// this computer: its clipboard is the one they all use. Without it two test runs at once (two
    /// checkouts) opened that clipboard in turn, and arboard gives up after five tries 5 ms
    /// apart: on a busy computer, where the process that has it open waits seconds for a
    /// processor, a write failed and the clipboard test with it. A mutex of the session, held
    /// until dropped (or the process ends: Windows then gives it to the next).
    struct SessionTurn(windows_sys::Win32::Foundation::HANDLE);

    impl SessionTurn {
        fn take() -> Self {
            use windows_sys::Win32::Foundation::{WAIT_ABANDONED, WAIT_OBJECT_0};
            use windows_sys::Win32::System::Threading::{
                CreateMutexW, INFINITE, WaitForSingleObject,
            };
            let name = wide("Local\\mdm-test-private-clipboard");
            // SAFETY: a NUL-terminated name, no security attributes, not owned at once; the
            // handle is checked, and closed on drop.
            let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
            assert!(
                !mutex.is_null(),
                "no mutex: {}",
                std::io::Error::last_os_error()
            );
            // SAFETY: the mutex just opened. Waits for the test before it, however long it
            // takes: it ends, or its process does.
            let waited = unsafe { WaitForSingleObject(mutex, INFINITE) };
            assert!(
                waited == WAIT_OBJECT_0 || waited == WAIT_ABANDONED,
                "mutex not taken ({waited}): {}",
                std::io::Error::last_os_error()
            );
            SessionTurn(mutex)
        }
    }

    impl Drop for SessionTurn {
        fn drop(&mut self) {
            use windows_sys::Win32::Foundation::CloseHandle;
            use windows_sys::Win32::System::Threading::ReleaseMutex;
            // SAFETY: the mutex this thread took in `take`, released and closed once.
            unsafe {
                ReleaseMutex(self.0);
                CloseHandle(self.0);
            }
        }
    }

    /// Run `body` in a clipboard of its own: the test (`test`, its path in the crate as `cargo
    /// test` names it) runs again in a process of its own, which moves to a new window station
    /// first ([`PrivateClipboard`]), and passes when `body` passed there.
    pub fn in_private_clipboard(test: &str, body: impl FnOnce(&PrivateClipboard)) {
        if std::env::var_os(CHILD).is_some() {
            let _turn = SessionTurn::take();
            body(&PrivateClipboard::enter());
            return;
        }
        let exe = std::env::current_exe().expect("the test program");
        let out = std::process::Command::new(exe)
            .args([test, "--exact", "--nocapture", "--test-threads=1"])
            .env(CHILD, "1")
            .output()
            .expect("the test's own process");
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "{test}: {:?}\n{said}", out.status);
        assert!(said.contains("1 passed"), "{test} didn't run:\n{said}");
    }

    /// `OpenClipboard` without a window, as arboard opens it; whether it opened.
    pub fn open_without_window() -> bool {
        // SAFETY: no window; the caller closes it ([`close`]).
        unsafe { OpenClipboard(std::ptr::null_mut()) != 0 }
    }

    /// `CloseClipboard`, after [`open_without_window`].
    pub fn close() -> bool {
        // SAFETY: takes nothing.
        unsafe { CloseClipboard() != 0 }
    }

    /// Whether the process's heap (Rust's allocations and the clipboard's memory alike) checks
    /// out whole, every block of it.
    pub fn process_heap_is_whole() -> bool {
        // SAFETY: the process's own heap, checked whole (no block given).
        unsafe { HeapValidate(GetProcessHeap(), 0, std::ptr::null()) != 0 }
    }

    /// egui's clipboard, as a window's text boxes paste and copy with it (arboard, under
    /// egui_winit's `lock_system_clipboard`).
    pub fn egui_clipboard() -> egui_winit::clipboard::Clipboard {
        // SAFETY: no display handle to keep alive: on Windows egui's clipboard is arboard's.
        unsafe { egui_winit::clipboard::Clipboard::new(None) }
    }

    mod tests {
        use super::*;

        /// #629, #1103: why MDM's reads and writes of the clipboard, egui's copy and paste
        /// among them, take one lock (lib.rs `clipboard_lock`). Opened without a window, as
        /// arboard opens it, the clipboard lets a second thread of the process in while the
        /// first still has it open, and the second's close closes it under the first: a read
        /// still under way then works on data the clipboard has let go of, and the heap is
        /// corrupted (STATUS_HEAP_CORRUPTION, on the "clipboard read" thread).
        #[test]
        fn two_threads_open_the_clipboard_at_once_without_a_window() {
            in_private_clipboard(
                "win32::private_clipboard::tests::two_threads_open_the_clipboard_at_once_without_a_window",
                |clip| {
                    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
                    while !open_without_window() {
                        assert!(std::time::Instant::now() < until, "never opened");
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    let (opened, closed) = std::thread::scope(|s| {
                        s.spawn(|| {
                            clip.join();
                            let opened = open_without_window();
                            (opened, opened && close())
                        })
                        .join()
                        .unwrap()
                    });
                    assert!(opened, "Windows kept the second thread out");
                    assert!(closed, "the second closes it");
                    assert!(!close(), "the first's was still open");
                },
            );
        }
    }
}

/// End process `pid` (a frozen MDM the user chose to close from the crash report).
pub fn end_process(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    // SAFETY: the handle is checked and closed.
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if h.is_null() {
            return false;
        }
        let ok = TerminateProcess(h, 1) != 0;
        CloseHandle(h);
        ok
    }
}

/// The processors' idle time and all their time since Windows started (100 ns units, summed over
/// every processor), for how busy they are: the first frame's watch (renderer.rs).
// Only wgpu's starts are watched: none in a build without it (Windows 7's).
#[cfg_attr(not(gpu), allow(dead_code))]
pub fn processor_times() -> Option<(u64, u64)> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetSystemTimes;
    let mut idle = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut kernel, mut user) = (idle, idle);
    // SAFETY: three valid FILETIMEs to write.
    let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } != 0;
    let value = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    // The kernel's time counts the idle time too.
    ok.then(|| (value(idle), value(kernel).saturating_add(value(user))))
}

/// The crash test's access violation (MDM_CRASH_TEST=1, `/show crash-test:crash`).
pub fn crash_now() {
    // SAFETY: none: a write through a null pointer, on purpose, to test the crash reports.
    unsafe { std::ptr::write_volatile(std::ptr::null_mut::<u32>(), 1) };
}

/// The names of the subkeys of `key` under `root`.
fn reg_subkeys(root: windows_sys::Win32::System::Registry::HKEY, key: &str) -> Vec<String> {
    use windows_sys::Win32::System::Registry::{
        HKEY, KEY_READ, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW,
    };
    let wide: Vec<u16> = key.encode_utf16().chain(Some(0)).collect();
    let mut h: HKEY = std::ptr::null_mut();
    // SAFETY: opens a key for reading into `h`, closed below.
    if unsafe { RegOpenKeyExW(root, wide.as_ptr(), 0, KEY_READ, &mut h) } != 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for i in 0.. {
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        // SAFETY: the subkey's name into `buf`, whose length in characters is in `len`.
        let rc = unsafe {
            RegEnumKeyExW(
                h,
                i,
                buf.as_mut_ptr(),
                &mut len,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if rc != 0 {
            break;
        }
        out.push(String::from_utf16_lossy(&buf[..len as usize]));
    }
    // SAFETY: `h` was opened above.
    unsafe { RegCloseKey(h) };
    out
}

/// The browsers installed, by name, with their program: those Windows lists for "default
/// browser" (StartMenuInternet, this user's then everyone's), named by their program
/// (mdm_ipc::browsers::windows_named: Helium's chrome.exe isn't Chrome) or else by their own
/// display name; then the known programs registered only under the shell's App Paths (a zip or
/// portable install). The browser extension's offer (extension.rs) opens its page in each.
pub fn browsers() -> Vec<(String, std::path::PathBuf)> {
    use mdm_ipc::browsers::{command_program, windows_can_run_extension, windows_named};
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    const CLIENTS: &str = r"Software\Clients\StartMenuInternet";
    const APP_PATHS: &str = r"Software\Microsoft\Windows\CurrentVersion\App Paths";
    let mut out: Vec<(String, std::path::PathBuf)> = Vec::new();
    let mut add = |name: String, path: std::path::PathBuf| {
        let same = |p: &std::path::PathBuf| {
            p.to_string_lossy()
                .eq_ignore_ascii_case(&path.to_string_lossy())
        };
        if path.is_file() && !out.iter().any(|(n, p)| same(p) || *n == name) {
            out.push((name, path));
        }
    };
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for sub in reg_subkeys(root, CLIENTS) {
            let key = format!(r"{CLIENTS}\{sub}");
            let Some(program) = reg_string_in(root, &format!(r"{key}\shell\open\command"), "")
                .as_deref()
                .and_then(command_program)
            else {
                continue;
            };
            if !windows_can_run_extension(&program) {
                continue;
            }
            let name = windows_named(&program)
                .map(str::to_owned)
                .or_else(|| reg_string_in(root, &key, "").filter(|n| !n.trim().is_empty()));
            add(name.unwrap_or(sub), std::path::PathBuf::from(program));
        }
    }
    for (exe, _, _) in mdm_ipc::browsers::WINDOWS_PROGRAMS {
        let key = format!(r"{APP_PATHS}\{exe}");
        let Some(path) = reg_string_in(HKEY_CURRENT_USER, &key, "")
            .or_else(|| reg_string_in(HKEY_LOCAL_MACHINE, &key, ""))
        else {
            continue;
        };
        let path = path.trim().trim_matches('"').to_owned();
        if let Some(name) = windows_named(&path) {
            add(name.to_owned(), std::path::PathBuf::from(path));
        }
    }
    out
}

/// Open `url` in the browser whose program is `program` (from `browsers`).
pub fn open_in(program: &std::path::Path, url: &str) {
    let program = program.to_owned();
    let url = url.to_owned();
    crate::launch::spawn("open browser", move || {
        let _ = std::process::Command::new(program).arg(url).spawn();
    });
}

/// Windows' Group Policy "Do not preserve zone information in file attachments" (#813), as
/// (the computer's, the user's) `SaveZoneInformation` values: 1 keeps no zone information, 2
/// keeps it; None where it isn't set. Browsers save their downloads through Windows'
/// attachment services, which follow it; `webmark::keeps_zones` decides the same way. Two
/// registry reads: for a thread other than the window's (the download's, as it starts).
pub fn zone_policy() -> (Option<u32>, Option<u32>) {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Attachments";
    const NAME: &str = "SaveZoneInformation";
    (
        reg_dword_in(HKEY_LOCAL_MACHINE, KEY, NAME),
        reg_dword_in(HKEY_CURRENT_USER, KEY, NAME),
    )
}

#[cfg(test)]
mod zone_policy_tests {
    use super::*;
    use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;

    /// The policy's values are read as Windows keeps them (a DWORD under either root), and one
    /// that isn't set reads as none. The policy key itself is the administrators' to write, even
    /// the user's: a DWORD every Windows 10 and 11 has stands in for it.
    #[test]
    fn a_dword_is_read_and_a_missing_value_is_none() {
        let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        assert_eq!(
            reg_dword_in(HKEY_LOCAL_MACHINE, key, "CurrentMajorVersionNumber"),
            Some(10)
        );
        assert_eq!(
            reg_dword_in(HKEY_LOCAL_MACHINE, key, "NoSuchValueOfMdm"),
            None
        );
        // A string isn't taken for a number.
        assert_eq!(reg_dword_in(HKEY_LOCAL_MACHINE, key, "ProductName"), None);
        // Whatever this PC's policy is, it is read without failing.
        let _ = zone_policy();
    }
}

/// Mark-of-the-Web on a file being downloaded from `url` (`referrer`'s page): the zone stream
/// browsers write, so SmartScreen checks a program, Office opens a document in Protected View and
/// archive tools pass the mark on, as for the browser's own download. Written on the part file
/// as it is created (the engine renames it, the stream going along). Through `webmark::mark`,
/// which asks the option and Windows' policy first.
pub fn mark_downloaded(path: &std::path::Path, url: &str, referrer: Option<&str>) {
    // Both addresses come without their login (`webmark::source`, `webmark::page`); one line
    // each.
    let clean = |u: &str| u.split(['\r', '\n']).next().unwrap_or("").to_owned();
    let mut text = String::from("[ZoneTransfer]\r\nZoneId=3\r\n");
    if let Some(r) = referrer.filter(|r| r.starts_with("http")) {
        text.push_str(&format!("ReferrerUrl={}\r\n", clean(r)));
    }
    text.push_str(&format!("HostUrl={}\r\n", clean(url)));
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    let _ = std::fs::write(stream, text);
}

/// Rename `from` to `to` without ever replacing an existing entry (`MoveFileExW` without
/// `MOVEFILE_REPLACE_EXISTING`, returning `ErrorKind::AlreadyExists` when `to` is already there).
pub fn rename_no_replace(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let encode = |p: &std::path::Path| -> std::io::Result<Vec<u16>> {
        let mut wide: Vec<u16> = p.as_os_str().encode_wide().collect();
        if wide.contains(&0) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "interior NUL",
            ));
        }
        wide.push(0);
        Ok(wide)
    };
    let from_w = encode(from)?;
    let to_w = encode(to)?;
    // SAFETY: both UTF-16 buffers are NUL-terminated and live through the call; flags = 0 refuses
    // cross-volume copies and refuses replacing an existing destination.
    let ok = unsafe { MoveFileExW(from_w.as_ptr(), to_w.as_ptr(), 0) };
    if ok != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// The default value of the key at `place` (HKLM or HKCU, in its view: #1688), when it is a
/// string.
fn reg_string_at(place: &mdm_ipc::browsers::RegPlace) -> Option<String> {
    use mdm_ipc::browsers::RegView;
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6432KEY,
        RRF_SUBKEY_WOW6464KEY, RegGetValueW,
    };
    let root = if place.machine {
        HKEY_LOCAL_MACHINE
    } else {
        HKEY_CURRENT_USER
    };
    // The computer's 32-bit view is WOW6432Node's (32-bit Windows has one view: ignored there).
    let view = match place.view {
        Some(RegView::Machine32) => RRF_SUBKEY_WOW6432KEY,
        Some(RegView::Machine64) => RRF_SUBKEY_WOW6464KEY,
        _ => 0,
    };
    let key: Vec<u16> = place.key.encode_utf16().chain(Some(0)).collect();
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: registry read into `buf`, whose size in bytes is passed in `size`; a null value
    // name reads the key's default value.
    let rc = unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            std::ptr::null(),
            RRF_RT_REG_SZ | view,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut c_void,
            &mut size,
        )
    };
    if rc != 0 {
        return None;
    }
    let len = (size as usize / 2).saturating_sub(1).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

/// What each browser's registry entries for the native host lead to, for every key the browsers
/// read (`mdm_ipc::browsers::WINDOWS_HOST_KEYS`): the user's (HKCU) and the computer's (HKLM)
/// in both its views, 32-bit and 64-bit (#1688), each with its key. Off-screen test copies read
/// a test registry instead (`mdm_ipc::browsers::test_registry`).
fn host_holders() -> Vec<(&'static str, mdm_ipc::browsers::HostEntries)> {
    use mdm_ipc::browsers::{
        HOST_NAME, Holder, HostEntries, RegView, WINDOWS_HOST_KEYS, reg_place, registered_manifest,
        test_registry,
    };
    let test = test_registry().filter(|_| crate::offscreen());
    WINDOWS_HOST_KEYS
        .iter()
        .map(|(key, _)| {
            let entry = format!(r"{key}\{HOST_NAME}");
            let holder = |view| {
                reg_string_at(&reg_place(view, &entry, test.as_deref()))
                    .map(|v| Holder::of(&registered_manifest(&v)))
            };
            let entries = HostEntries {
                user: holder(RegView::User),
                machine32: holder(RegView::Machine32),
                machine64: holder(RegView::Machine64),
            };
            (*key, entries)
        })
        .collect()
}

/// Where browser integration stands: what a browser looking for the native host finds, for
/// every key the browsers read: the user's entry (HKCU), or without one the computer's (HKLM),
/// its 32-bit view's first, as the browsers read them (Chromium's launch_context_win.cc). One
/// naming a manifest that is gone (a copy run from inside a zip, #818) or a helper program that
/// isn't there is the problem, whatever the others say; a 32-bit entry read instead of the
/// 64-bit one, when it leads nowhere or elsewhere, says so and where it is (#1688: the 64-bit
/// one, the one people find, looked right). Options → General → Test browser integration.
pub fn host_registration() -> crate::extension::Registration {
    use crate::extension::Registration;
    use mdm_ipc::browsers::{HOST_NAME, Holder, RegView};
    let mut ready = false;
    let mut dead = None;
    let mut in_the_way = None;
    for (key, entries) in host_holders() {
        if let Some(read) = entries.in_the_way() {
            let entry = RegView::Machine32.shown(&format!(r"{key}\{HOST_NAME}"));
            tracing::warn!(
                "browser integration: {entry} is read before {}: {read:?}",
                RegView::Machine64.shown(key)
            );
            in_the_way = in_the_way.or(Some((entry, read.clone())));
        }
        match entries.read() {
            Some(Holder::Alive(_)) => ready = true,
            Some(gone) => dead = dead.or(Some(gone.clone())),
            None => {}
        }
    }
    if let Some((entry, read)) = in_the_way {
        return Registration::InTheWay(entry, read);
    }
    match dead {
        Some(Holder::ManifestGone(manifest)) => Registration::Gone(manifest),
        Some(Holder::ProgramGone(program)) => Registration::HelperMissing(program),
        _ if ready => Registration::Ready,
        _ => Registration::Missing,
    }
}

/// At each start, on a thread of its own (#818): when a browser's registration leads nowhere
/// (`mdm_ipc::browsers::windows_repair`: its manifest or helper gone, such as a copy run from
/// inside a zip whose temporary folder was deleted; the computer's 32-bit entry too, which the
/// browsers read first, #1688), the native host's `--repair` points it at this copy, for this
/// user. Nothing runs while every one works or there is none: one that works naming another copy
/// is that copy's, and none is the setup's box unticked.
pub fn repair_browsers() {
    use mdm_ipc::browsers::{Repair, windows_repair};
    let started = std::thread::Builder::new()
        .name("repair-browsers".into())
        .spawn(|| {
            let needed = host_holders().iter().any(|(_, entries)| {
                windows_repair(entries.user.as_ref(), entries.machine()) != Repair::Keep
            });
            if !needed {
                return;
            }
            let result = std::env::current_exe()
                .map_err(|e| e.to_string())
                .and_then(|exe| {
                    crate::extension::run_host(
                        &exe.with_file_name("misterdownloadmanager-nmhost.exe"),
                        "--repair",
                        crate::extension::SET_UP_LIMIT,
                    )
                });
            crate::extension::registered_as(&result);
        });
    if let Err(e) = started {
        tracing::warn!("browser integration: not repaired, no thread for it: {e}");
    }
}

/// The helper program Chrome (or, without an entry of its own, another Chromium browser) starts:
/// what its registry entry's manifest names, when it is there.
pub fn chromium_host() -> Option<std::path::PathBuf> {
    use mdm_ipc::browsers::{Family, Holder, WINDOWS_HOST_KEYS};
    host_holders()
        .into_iter()
        .zip(WINDOWS_HOST_KEYS)
        .filter(|(_, (_, family))| *family == Family::Chromium)
        .find_map(|((_, entries), _)| match entries.read() {
            Some(Holder::Alive(program)) => Some(program.clone()),
            _ => None,
        })
}

/// Windows' own Command Prompt, as the ComSpec variable names it on a computer nobody changed.
pub fn command_prompt() -> std::path::PathBuf {
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    std::path::PathBuf::from(windows)
        .join("System32")
        .join("cmd.exe")
}

/// The native host `program` started the way Chrome and Edge start it (#3620), asked one question
/// and heard: Ok once it answered, else what went wrong, in a line for the log and Test browser
/// integration.
///
/// Chromium doesn't start it directly, as Firefox does: it runs `comspec` (the ComSpec variable's
/// program) with `/d /s /c "<the helper> <the extension's origin> --parent-window=0" < <pipe> >
/// <pipe>`, in the helper's folder and with no window (`launch_context_win.cc`). A ComSpec that
/// isn't Command Prompt, a policy or security software that stops it then keeps Chrome and Edge
/// out while Firefox connects. The question is [`mdm_ipc::extension::HOST_CHECK`]: nothing is
/// noted or started for it.
#[allow(unsafe_code)]
pub fn try_host_as_chromium(
    comspec: Option<&std::ffi::OsStr>,
    program: &std::path::Path,
    origin: &str,
    limit: std::time::Duration,
) -> Result<(), String> {
    use std::io::{ErrorKind, Read, Write};
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicU32, Ordering};
    use windows_sys::Win32::Foundation::{
        ERROR_NO_DATA, ERROR_PIPE_CONNECTED, ERROR_PIPE_LISTENING, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND, PIPE_ACCESS_OUTBOUND,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_NOWAIT, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    };

    static TRIES: AtomicU32 = AtomicU32::new(0);
    let id = format!(
        "{}.{}",
        std::process::id(),
        TRIES.fetch_add(1, Ordering::Relaxed)
    );
    // A pipe of this try's own, which never makes its reader or writer wait.
    let pipe = |name: &str, access: u32| -> Result<std::fs::File, String> {
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        // SAFETY: `wide` is null-terminated and outlives the call; default security (this user's).
        let handle = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                access | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                4096,
                4096,
                0,
                std::ptr::null(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(format!("{name}: {}", std::io::Error::last_os_error()));
        }
        // SAFETY: a handle just opened, owned by nothing else: the File closes it.
        Ok(unsafe { std::fs::File::from_raw_handle(handle as _) })
    };
    // Whether the other end was opened (it may have been closed again since).
    let opened = |pipe: &std::fs::File| -> bool {
        // SAFETY: the handle of an open pipe; without waiting (PIPE_NOWAIT), no OVERLAPPED.
        if unsafe { ConnectNamedPipe(pipe.as_raw_handle() as _, std::ptr::null_mut()) } != 0 {
            return false;
        }
        match std::io::Error::last_os_error().raw_os_error() {
            Some(e) if e == ERROR_PIPE_LISTENING as i32 => false,
            Some(e) => e == ERROR_PIPE_CONNECTED as i32 || e == ERROR_NO_DATA as i32,
            None => false,
        }
    };

    let comspec = comspec
        .filter(|c| !c.is_empty())
        .ok_or("ComSpec is not set")?;
    let answers_at = format!(r"\\.\pipe\mdm.hosttry.out.{id}");
    let questions_at = format!(r"\\.\pipe\mdm.hosttry.in.{id}");
    let mut answers = pipe(&answers_at, PIPE_ACCESS_INBOUND)?;
    let mut questions = pipe(&questions_at, PIPE_ACCESS_OUTBOUND)?;
    let mut cmd = Command::new(comspec);
    cmd.raw_arg(format!(
        r#"/d /s /c ""{}" {origin} --parent-window=0" < {questions_at} > {answers_at}"#,
        program.display()
    ))
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    if let Some(folder) = program.parent() {
        cmd.current_dir(folder);
    }
    no_console(&mut cmd);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("{}: {e}", comspec.to_string_lossy()))?;

    let until = std::time::Instant::now() + limit;
    let question = mdm_ipc::extension::HOST_CHECK.as_bytes();
    let mut to_send = Some([&(question.len() as u32).to_le_bytes()[..], question].concat());
    let (mut listening, mut talking) = (false, false);
    let mut heard: Vec<u8> = Vec::new();
    let result = loop {
        // Whether it has ended is read first: what it said before that is still in the pipe.
        let ended = child.try_wait().ok().flatten();
        listening = listening || opened(&questions);
        talking = talking || opened(&answers);
        if listening && let Some(q) = to_send.take() {
            // Its reader may be gone already: the answer's pipe says so below.
            let _ = questions.write_all(&q);
        }
        let mut closed = false;
        if talking {
            let mut some = [0u8; 4096];
            match answers.read(&mut some) {
                Ok(0) => closed = true,
                Ok(n) => {
                    heard.extend_from_slice(&some[..n]);
                    if let Some(answered) = host_answer(&heard) {
                        break answered;
                    }
                    continue;
                }
                Err(e) if e.raw_os_error() == Some(ERROR_NO_DATA as i32) => {}
                Err(e) if e.kind() == ErrorKind::BrokenPipe => closed = true,
                Err(e) => break Err(e.to_string()),
            }
        }
        if let Some(status) = ended
            && (closed || !talking)
        {
            break Err(format!("the helper ended without an answer ({status})"));
        }
        if std::time::Instant::now() >= until {
            break Err(format!("no answer in {} s", limit.as_secs()));
        }
        // sleep-ok: the pause between two looks at the pipes and the helper, until `until`.
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    // Its input closed, the helper ends; a program that doesn't is stopped.
    drop(questions);
    drop(answers);
    if crate::launch::wait_within(&mut child, std::time::Duration::from_secs(2)).is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

/// What `heard`, the native host's output so far, amounts to: None while its first message isn't
/// whole, Ok for one, an error for anything else (words another program printed first, which
/// Chromium takes for a message's length and gives up).
fn host_answer(heard: &[u8]) -> Option<Result<(), String>> {
    // Chromium's limit for a message from a host.
    const LARGEST: usize = 1024 * 1024;
    let (len, message) = heard.split_first_chunk::<4>()?;
    let len = u32::from_le_bytes(*len) as usize;
    if len > LARGEST {
        let words = String::from_utf8_lossy(&heard[..heard.len().min(80)]);
        return Some(Err(format!("not an answer: {}", words.trim())));
    }
    (message.len() >= len).then_some(Ok(()))
}

/// `cmd` runs without a console window of its own (the native host is a console program).
pub fn no_console(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    // CREATE_NO_WINDOW
    cmd.creation_flags(0x0800_0000);
}

/// Options → Sites Logins' passwords, encrypted for this Windows account (DPAPI) before the list
/// is written: another account, or a copy of the file, can't read them.
#[allow(unsafe_code)]
pub fn protect(plain: &str) -> Option<Vec<u8>> {
    use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CryptProtectData};
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(plain.len()).ok()?,
        pbData: plain.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: `input` points at `plain` for the call (only read); `output` is filled by the
    // system with a buffer we copy and then free with LocalFree, as CryptProtectData requires.
    let ok = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
            &mut output,
        )
    };
    blob_bytes(ok, output)
}

/// The password `protect` encrypted, for this account.
#[allow(unsafe_code)]
pub fn unprotect(sealed: &[u8]) -> Option<String> {
    use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CryptUnprotectData};
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(sealed.len()).ok()?,
        pbData: sealed.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: as in `protect`.
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
            &mut output,
        )
    };
    String::from_utf8(blob_bytes(ok, output)?).ok()
}

/// A DPAPI result's bytes, its buffer freed.
#[allow(unsafe_code)]
fn blob_bytes(
    ok: i32,
    blob: windows_sys::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB,
) -> Option<Vec<u8>> {
    if ok == 0 || blob.pbData.is_null() {
        return None;
    }
    // SAFETY: the system gave `cbData` bytes at `pbData`, ours until LocalFree.
    let bytes = unsafe { std::slice::from_raw_parts(blob.pbData, blob.cbData as usize) }.to_vec();
    // SAFETY: the buffer came from DPAPI, which allocates with LocalAlloc.
    unsafe { windows_sys::Win32::Foundation::LocalFree(blob.pbData.cast()) };
    Some(bytes)
}

// Sign-in secrets in Windows Credential Manager (#44, secrets.rs): generic credentials named
// `<service>/<account>`, for this Windows user, roaming with the profile as MDM's data folder
// (%APPDATA%) does. Credential Manager (Control Panel → Credential Manager → Windows
// Credentials) shows them, the label as their user name, and can remove them.

fn cred_target(service: &str, account: &str) -> Vec<u16> {
    format!("{service}/{account}")
        .encode_utf16()
        .chain(Some(0))
        .collect()
}

/// The last error as a fault: no logon session (a service account) means no keychain.
#[allow(unsafe_code)]
fn cred_fault(what: &str) -> crate::secrets::Fault {
    use crate::secrets::Fault;
    use windows_sys::Win32::Foundation::{ERROR_NO_SUCH_LOGON_SESSION, GetLastError};
    // SAFETY: no arguments; reads this thread's last error.
    let code = unsafe { GetLastError() };
    if code == ERROR_NO_SUCH_LOGON_SESSION {
        Fault::Missing
    } else {
        Fault::Failed(format!("{what}: Windows error {code}"))
    }
}

#[allow(unsafe_code)]
fn cred_not_found() -> bool {
    use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
    // SAFETY: no arguments.
    unsafe { GetLastError() == ERROR_NOT_FOUND }
}

/// Whether Credential Manager answers (listing MDM's own entries).
pub fn keychain_probe(service: &str) -> Result<(), crate::secrets::Fault> {
    keychain_list(service).map(|_| ())
}

#[allow(unsafe_code)]
pub fn keychain_read(
    service: &str,
    account: &str,
) -> Result<Option<String>, crate::secrets::Fault> {
    use windows_sys::Win32::Security::Credentials::{
        CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW,
    };
    let target = cred_target(service, account);
    let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: `target` is a NUL-terminated UTF-16 string alive for the call; `cred` receives a
    // buffer the system allocated, freed below with CredFree.
    let ok = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred) };
    if ok == 0 {
        return if cred_not_found() {
            Ok(None)
        } else {
            Err(cred_fault("CredReadW"))
        };
    }
    // SAFETY: on success `cred` points at a CREDENTIALW whose blob holds `CredentialBlobSize`
    // bytes; both are ours until CredFree.
    let bytes = unsafe {
        let c = &*cred;
        let bytes = if c.CredentialBlob.is_null() {
            Vec::new()
        } else {
            std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
        };
        CredFree(cred.cast());
        bytes
    };
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| crate::secrets::Fault::Failed("not UTF-8".into()))
}

/// Stored as UTF-8. Credential Manager takes at most 2560 bytes: a longer secret stays in the
/// settings, sealed with DPAPI.
#[allow(unsafe_code)]
pub fn keychain_write(
    service: &str,
    account: &str,
    label: &str,
    secret: &str,
) -> Result<(), crate::secrets::Fault> {
    use windows_sys::Win32::Security::Credentials::{
        CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_ENTERPRISE, CRED_TYPE_GENERIC, CREDENTIALW,
        CredWriteW,
    };
    if secret.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
        return Err(crate::secrets::Fault::Failed(
            "longer than Credential Manager takes".into(),
        ));
    }
    let mut target = cred_target(service, account);
    let mut user: Vec<u16> = label.encode_utf16().chain(Some(0)).collect();
    let mut blob = secret.as_bytes().to_vec();
    // SAFETY: all-zero is a valid CREDENTIALW (null pointers, zero sizes).
    let mut cred: CREDENTIALW = unsafe { std::mem::zeroed() };
    cred.Type = CRED_TYPE_GENERIC;
    cred.TargetName = target.as_mut_ptr();
    cred.UserName = user.as_mut_ptr();
    cred.CredentialBlobSize = blob.len() as u32;
    cred.CredentialBlob = blob.as_mut_ptr();
    cred.Persist = CRED_PERSIST_ENTERPRISE;
    // SAFETY: every pointer in `cred` points at a buffer alive for the call (only read).
    let ok = unsafe { CredWriteW(&cred, 0) };
    let fault = (ok == 0).then(|| cred_fault("CredWriteW"));
    // The plain copy doesn't linger in this buffer.
    blob.iter_mut().for_each(|b| *b = 0);
    fault.map_or(Ok(()), Err)
}

#[allow(unsafe_code)]
pub fn keychain_delete(service: &str, account: &str) -> Result<(), crate::secrets::Fault> {
    use windows_sys::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CredDeleteW};
    let target = cred_target(service, account);
    // SAFETY: `target` is NUL-terminated and alive for the call.
    let ok = unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
    if ok == 0 && !cred_not_found() {
        return Err(cred_fault("CredDeleteW"));
    }
    Ok(())
}

/// The accounts of `service`'s generic credentials (the filter `<service>/*`: only MDM's; the
/// others' blobs are never read).
#[allow(unsafe_code)]
pub fn keychain_list(service: &str) -> Result<Vec<String>, crate::secrets::Fault> {
    use windows_sys::Win32::Security::Credentials::{
        CRED_TYPE_GENERIC, CREDENTIALW, CredEnumerateW, CredFree,
    };
    let filter: Vec<u16> = format!("{service}/*")
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let mut count = 0u32;
    let mut creds: *mut *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: `filter` is NUL-terminated; `creds` receives an array of `count` pointers the
    // system allocated, freed below with CredFree.
    let ok = unsafe { CredEnumerateW(filter.as_ptr(), 0, &mut count, &mut creds) };
    if ok == 0 {
        return if cred_not_found() {
            Ok(Vec::new())
        } else {
            Err(cred_fault("CredEnumerateW"))
        };
    }
    let prefix = format!("{service}/");
    let mut accounts = Vec::new();
    // SAFETY: on success `creds` holds `count` valid CREDENTIALW pointers, ours until CredFree;
    // each TargetName is a NUL-terminated UTF-16 string.
    unsafe {
        for i in 0..count as usize {
            let c = &**creds.add(i);
            if c.Type != CRED_TYPE_GENERIC || c.TargetName.is_null() {
                continue;
            }
            let mut n = 0;
            while *c.TargetName.add(n) != 0 {
                n += 1;
            }
            let name = String::from_utf16_lossy(std::slice::from_raw_parts(c.TargetName, n));
            if let Some(account) = name.strip_prefix(&prefix) {
                accounts.push(account.to_owned());
            }
        }
        CredFree(creds.cast());
    }
    Ok(accounts)
}

// ---- waking the computer for a queue (#142) -----------------------------------------------

/// Windows' "Allow wake timers" power option for the active plan (0 off, 1 on, 2 important
/// wake timers only), on mains power (`ac`) and on battery (`dc`), and the power source now.
pub struct WakeTimers {
    pub ac: u32,
    pub dc: u32,
    pub on_battery: bool,
    pub has_battery: bool,
}

/// Power Options → Sleep → Allow wake timers, as `powercfg /q SCHEME_CURRENT SUB_SLEEP
/// RTCWAKE` shows it. Read only; a setting that can't be read counts as on (nothing to warn of).
pub fn wake_timers() -> WakeTimers {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::System::Power::{
        GetSystemPowerStatus, PowerGetActiveScheme, PowerReadACValueIndex, PowerReadDCValueIndex,
        SYSTEM_POWER_STATUS,
    };
    use windows_sys::core::GUID;
    const SUB_SLEEP: GUID = GUID::from_u128(0x238c9fa8_0aad_41ed_83f4_97be242c8f20);
    const RTCWAKE: GUID = GUID::from_u128(0xbd3b718a_0680_4d9d_8ab2_e1d2b4ac806d);
    let (mut ac, mut dc) = (1u32, 1u32);
    let mut scheme: *mut GUID = std::ptr::null_mut();
    // SAFETY: PowerGetActiveScheme allocates the GUID it returns (freed with LocalFree below);
    // the reads only write the u32 given.
    unsafe {
        if PowerGetActiveScheme(std::ptr::null_mut(), &mut scheme) == 0 && !scheme.is_null() {
            let mut v = 0u32;
            if PowerReadACValueIndex(std::ptr::null_mut(), scheme, &SUB_SLEEP, &RTCWAKE, &mut v)
                == 0
            {
                ac = v;
            }
            if PowerReadDCValueIndex(std::ptr::null_mut(), scheme, &SUB_SLEEP, &RTCWAKE, &mut v)
                == 0
            {
                dc = v;
            }
            LocalFree(scheme.cast());
        }
    }
    // SAFETY: plain data, zero is valid; a plain query into it.
    let mut st: SYSTEM_POWER_STATUS = unsafe { zeroed() };
    let ok = unsafe { GetSystemPowerStatus(&mut st) } != 0;
    WakeTimers {
        ac,
        dc,
        // ACLineStatus 0: on battery; BatteryFlag 128: no system battery, 255: unknown.
        on_battery: ok && st.ACLineStatus == 0,
        has_battery: ok && st.BatteryFlag != 128 && st.BatteryFlag != 255,
    }
}

/// Power Options' advanced settings, where "Allow wake timers" is (under Sleep). Never from an
/// off-screen test run: its windows belong to the person at the computer.
pub fn open_power_options() {
    if crate::offscreen() {
        return;
    }
    use std::os::windows::process::CommandExt;
    crate::launch::spawn("power options", move || {
        let _ = std::process::Command::new("control.exe")
            .arg("powercfg.cpl,,3")
            .creation_flags(0x0800_0000)
            .spawn();
    });
}

/// A change to the wake timer, and where its result goes.
struct WakeCmd {
    /// When (seconds since 1970, UTC) and for which queue; None cancels.
    at: Option<(i64, String)>,
    reply: std::sync::mpsc::Sender<Result<(), String>>,
}

/// Wake the computer at `at` (seconds since 1970, UTC; for the queue named), or cancel the wake
/// (None). A waitable timer set to resume the computer (SetWaitableTimer, fResume): it lives in
/// MDM's process (Windows cancels it if the thread that set it ends, so one thread of its own
/// keeps it), lists in `powercfg /waketimers`, and goes with MDM: nothing is left behind when
/// MDM quits or is uninstalled.
pub fn wake_at(at: Option<(i64, &str)>) -> Result<(), String> {
    use std::sync::{Mutex, OnceLock, mpsc};
    static THREAD: OnceLock<Mutex<mpsc::Sender<WakeCmd>>> = OnceLock::new();
    let tx = THREAD.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("mdm-wake".into())
            .spawn(move || wake_thread(rx));
        Mutex::new(tx)
    });
    let (reply, answer) = mpsc::channel();
    let cmd = WakeCmd {
        at: at.map(|(t, q)| (t, q.to_owned())),
        reply,
    };
    let sent = tx.lock().map(|tx| tx.send(cmd).is_ok()).unwrap_or(false);
    let lost = || "the wake timer's thread is gone".to_owned();
    if !sent {
        return Err(lost());
    }
    answer
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap_or_else(|_| Err(lost()))
}

fn wake_thread(rx: std::sync::mpsc::Receiver<WakeCmd>) {
    use std::sync::mpsc::RecvTimeoutError;
    use windows_sys::Win32::Foundation::{ERROR_NOT_SUPPORTED, GetLastError, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        CancelWaitableTimer, CreateWaitableTimerExW, SetWaitableTimer, TIMER_ALL_ACCESS,
        WaitForSingleObject,
    };
    // A synchronization timer (auto-reset): the check below sees each firing once.
    // SAFETY: no name, default security; the handle is this thread's for the process's life.
    let timer =
        unsafe { CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), 0, TIMER_ALL_ACCESS) };
    let mut queue = String::new();
    loop {
        match rx.recv_timeout(std::time::Duration::from_secs(1)) {
            Ok(cmd) => {
                let result = if timer.is_null() {
                    // SAFETY: a plain query.
                    Err(format!("CreateWaitableTimerExW failed ({})", unsafe {
                        GetLastError()
                    }))
                } else if let Some((unix, q)) = cmd.at {
                    // FILETIME: 100 ns steps since 1601, UTC (positive: an absolute time).
                    let due: i64 = (unix + 11_644_473_600) * 10_000_000;
                    // SAFETY: our timer; no completion routine; fResume = TRUE. GetLastError
                    // right after, as the call's documentation asks.
                    let (ok, err) = unsafe {
                        let ok = SetWaitableTimer(timer, &due, 0, None, std::ptr::null(), 1) != 0;
                        (ok, GetLastError())
                    };
                    queue = q;
                    if !ok {
                        Err(format!("SetWaitableTimer failed ({err})"))
                    } else if err == ERROR_NOT_SUPPORTED {
                        // Set, but this computer can't be woken by it.
                        Err(crate::i18n::t(
                            // i18n: the Scheduler, under "Wake the computer to run this queue": Windows set the timer but can't wake this computer with it
                            "This computer can't be woken by a timer",
                        )
                        .to_owned())
                    } else {
                        Ok(())
                    }
                } else {
                    // SAFETY: our timer.
                    unsafe { CancelWaitableTimer(timer) };
                    Ok(())
                };
                let _ = cmd.reply.send(result);
            }
            Err(RecvTimeoutError::Timeout) => {
                // SAFETY: our timer; a zero wait only looks.
                if !timer.is_null() && unsafe { WaitForSingleObject(timer, 0) } == WAIT_OBJECT_0 {
                    tracing::info!("wake: the wake timer went off (queue {queue:?})");
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Keep the computer from sleeping while `reason` is given (a power request, listed with its
/// reason in `powercfg /requests`); None lets it sleep again as its power plan says. False when
/// Windows refused.
pub fn keep_awake(reason: Option<&str>) -> bool {
    use std::sync::Mutex;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Power::{
        PowerClearRequest, PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest,
    };
    use windows_sys::Win32::System::Threading::{
        POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT,
    };
    static REQUEST: Mutex<Option<isize>> = Mutex::new(None);
    let mut held = REQUEST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(h) = held.take() {
        // SAFETY: the request made below, cleared and closed once.
        unsafe {
            PowerClearRequest(h as _, PowerRequestSystemRequired);
            CloseHandle(h as _);
        }
    }
    let Some(reason) = reason else {
        return true;
    };
    let mut text: Vec<u16> = reason.encode_utf16().chain(Some(0)).collect();
    // SAFETY: plain data, zero is valid.
    let mut ctx: REASON_CONTEXT = unsafe { zeroed() };
    // POWER_REQUEST_CONTEXT_VERSION is 0.
    ctx.Version = 0;
    ctx.Flags = POWER_REQUEST_CONTEXT_SIMPLE_STRING;
    ctx.Reason.SimpleReasonString = text.as_mut_ptr();
    // SAFETY: `ctx` and the string it points to live through the call (Windows copies it).
    let h = unsafe { PowerCreateRequest(&ctx) };
    if h.is_null() || h as isize == -1 {
        tracing::warn!("wake: PowerCreateRequest failed");
        return false;
    }
    // SAFETY: the request just made; closed if it can't be set.
    if unsafe { PowerSetRequest(h, PowerRequestSystemRequired) } == 0 {
        tracing::warn!("wake: PowerSetRequest failed");
        unsafe { CloseHandle(h) };
        return false;
    }
    *held = Some(h as isize);
    true
}

/// Latin, Greek and Cyrillic text as Windows' classic controls draw it, in grey (#262, #323,
/// #334): each letter's shape and width come from the font's own hinting for this size, through
/// DirectWrite's GDI-classic mode. Before, egui placed letters by their unhinted widths rounded
/// to whole pixels while the letters themselves were fitted to pixels: the two disagreed by up to
/// a pixel, so letters touched in one place ("download") and stood apart in another ("Resum e").
///
/// `smooth` picks how a letter is drawn: `false`, the classic controls' look (hinted in both
/// directions at a whole pixel size, letters on whole pixels: crisp, and coarse on a large,
/// dense screen), or `true`, DirectWrite's natural look (the size as it is, hinted up and down
/// only, each letter where it falls between two pixels, with all 256 levels of grey: the text of
/// Windows' own modern apps, much easier to read at 1440p).
///
/// `None` from DirectWrite's factory or a font's file keeps egui's rasterizer. A cluster it isn't
/// for ([`classic_char`]) is left to egui too, which shapes it. The rasterizer is told the
/// interface's direction: a bracket in a right-to-left line is mirrored by the shaper, so those
/// stay with egui there.
pub fn text_rasterizer(
    font_dir: std::path::PathBuf,
    rtl: bool,
    smooth: bool,
) -> Option<egui::epaint::text::GlyphRasterizer> {
    let glyphs = classic_text::Glyphs::new(font_dir)
        .map_err(|e| tracing::warn!("text: DirectWrite unavailable, egui draws the text ({e})"))
        .ok()?;
    let glyphs = std::sync::Mutex::new(glyphs);
    Some(
        egui::epaint::text::GlyphRasterizer::new(
            "mdm::win32::classic_text",
            move |req: &egui::epaint::text::GlyphRasterizerRequest<'_>| {
                glyphs.lock().ok()?.glyph(req, rtl, smooth)
            },
        )
        .with_priority(egui::epaint::text::FontPriority::Highest),
    )
}

/// Does [`text_rasterizer`] draw this character? One code point that needs no shaping: Latin,
/// Greek and Cyrillic letters, digits and punctuation, and the CJK characters (the family's own
/// face, usually the chosen file, draws them when it has them, and the interface language's
/// script font draws the rest). Scripts whose letters change shape (Arabic, Indic, ...) and the
/// invisible marks are left to egui and its shaper; so are the brackets of a right-to-left line,
/// which the shaper mirrors.
fn classic_char(c: char, rtl: bool) -> bool {
    if rtl
        && matches!(
            c,
            '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '«' | '»' | '‹' | '›'
        )
    {
        return false;
    }
    matches!(c,
        ' '..='~'
        | '\u{A0}'..='\u{AC}' // Latin-1, without the soft hyphen
        | '\u{AE}'..='\u{2AF}' // Latin Extended and IPA
        | '\u{370}'..='\u{3FF}' // Greek
        | '\u{400}'..='\u{52F}' // Cyrillic
        | '\u{1E00}'..='\u{1EFF}' // Vietnamese and other precomposed Latin
        | '\u{2010}'..='\u{2027}' // dashes, quotes, bullets, ellipsis
        | '\u{2030}'..='\u{205E}' // per mille, primes, guillemets
        | '\u{20A0}'..='\u{20BF}' // currency
    ) || crate::theme::cjk_script(c).is_some()
}

/// The font file of a family `theme.rs` sets up (the interface's own, View → Font's too, leads
/// the regular families; Segoe UI is the computer's own).
fn classic_font_file(family: &egui::FontFamily) -> Option<std::path::PathBuf> {
    // View → Font (#1489): the chosen file leads the regular families (`theme::fonts`), so
    // DirectWrite draws its letters too - Chinese, Japanese and Korean ones as well when it has
    // them, since `lookup` tries it before the language's script files. The bold families keep
    // their own faces, and `system-ui` is always the computer's own font (the way back from a
    // damaged file).
    let chosen = || crate::theme::chosen_ui_font();
    let font = |name: &str| crate::theme::font_dir().join(name);
    match family {
        egui::FontFamily::Proportional | egui::FontFamily::Monospace => {
            Some(chosen().unwrap_or_else(|| font("segoeui.ttf")))
        }
        egui::FontFamily::Name(name) => match &**name {
            "tahoma" => Some(chosen().unwrap_or_else(|| font("tahoma.ttf"))),
            "tahoma-bold" => Some(font("tahomabd.ttf")),
            "arial-bold" => Some(font("arialbd.ttf")),
            "system-ui" => Some(font("segoeui.ttf")),
            _ => None,
        },
    }
}

mod classic_text {
    use std::collections::HashMap;
    use std::os::windows::ffi::OsStrExt as _;
    use std::path::PathBuf;

    use egui::epaint::text::{GlyphBitmap, GlyphRasterizerRequest, RasterizedGlyph};
    use egui::epaint::{Color32, ColorImage};
    use windows::Win32::Graphics::DirectWrite::{
        DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FACE_TYPE_TRUETYPE,
        DWRITE_FONT_FACE_TYPE_TRUETYPE_COLLECTION, DWRITE_FONT_METRICS,
        DWRITE_FONT_SIMULATIONS_NONE, DWRITE_GLYPH_METRICS, DWRITE_GLYPH_OFFSET, DWRITE_GLYPH_RUN,
        DWRITE_GRID_FIT_MODE_ENABLED, DWRITE_MEASURING_MODE_GDI_CLASSIC,
        DWRITE_MEASURING_MODE_NATURAL, DWRITE_RENDERING_MODE_GDI_CLASSIC,
        DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC, DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE,
        DWRITE_TEXTURE_ALIASED_1x1, DWriteCreateFactory, IDWriteFactory2, IDWriteFontFace,
    };

    /// How much the smooth look thins its edges: 1.0 keeps DirectWrite's coverage as it is.
    const SMOOTH_COVERAGE_GAMMA: f32 = 1.8;

    /// Below this width (px, the font's own) a letter is narrow: i, l, ı, I, j, t, f, !...
    const NARROW: f32 = 4.0;

    /// A letter's width in the classic look: the whole pixels GDI's hinting gives it (`hinted`),
    /// as Windows' own controls draw it, but for a narrow letter that hinting makes a whole
    /// pixel or more narrower than the font's own width (`linear`), which keeps that width,
    /// rounded. Tahoma's hinting draws i, l, ı, I and İ two pixels wide at 14 and 15 px, beside
    /// an n of 8: the size MDM's 11 px text takes at 125 % (13.75), where Windows' own dialogs
    /// use 13 px and give them 3. Turkish, with an ı in most words, showed it most: "Bağlanılıyor"
    /// with its ı, l, ı touching (#2594). Elsewhere (Tahoma at 11 px, its bold at 13) the
    /// hinting keeps its look: the letters it narrows there are wide ones.
    pub(super) fn classic_advance(hinted: f32, linear: Option<f32>) -> f32 {
        match linear {
            Some(linear) if linear < NARROW && linear - hinted >= 1.0 => linear.round(),
            _ => hinted,
        }
    }

    pub struct Glyphs {
        factory: IDWriteFactory2,
        dir: PathBuf,
    }

    // SAFETY: DirectWrite's shared factory and the objects it makes are free-threaded
    // (documented thread-safe); `Glyphs` is only used behind a Mutex.
    unsafe impl Send for Glyphs {}

    /// A font file opened by DirectWrite; `None` for one it can't use.
    struct Face(Option<IDWriteFontFace>);

    // SAFETY: DirectWrite's objects are free-threaded (documented thread-safe).
    unsafe impl Send for Face {}

    /// The font files opened so far, for every rasterizer made (one is made again with each
    /// change of the text's look): each file is opened once.
    static FACES: std::sync::Mutex<Option<HashMap<PathBuf, Face>>> = std::sync::Mutex::new(None);

    /// Open `full` as a DirectWrite face (this reads the file).
    fn open_face(factory: &IDWriteFactory2, full: &std::path::Path) -> Option<IDWriteFontFace> {
        // A .ttc holds a collection: the face egui draws with too (#1483).
        let collection = full
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ttc"));
        let index = if collection {
            crate::theme::font_face_index(full)
        } else {
            0
        };
        let path: Vec<u16> = full.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: `path` is NUL-terminated and outlives the calls; plain COM calls.
        unsafe {
            let font = factory
                .CreateFontFileReference(windows::core::PCWSTR(path.as_ptr()), None)
                .ok()?;
            factory
                .CreateFontFace(
                    if collection {
                        DWRITE_FONT_FACE_TYPE_TRUETYPE_COLLECTION
                    } else {
                        DWRITE_FONT_FACE_TYPE_TRUETYPE
                    },
                    &[Some(font)],
                    index,
                    DWRITE_FONT_SIMULATIONS_NONE,
                )
                .ok()
        }
    }

    /// Keep `file`'s face (the first one kept, when two were opened at once).
    fn keep_face(file: PathBuf, face: Option<IDWriteFontFace>) -> Option<IDWriteFontFace> {
        FACES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(HashMap::new)
            .entry(file)
            .or_insert(Face(face))
            .0
            .clone()
    }

    impl Glyphs {
        pub fn new(dir: PathBuf) -> windows::core::Result<Glyphs> {
            // SAFETY: a plain COM call.
            let factory: IDWriteFactory2 =
                unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
            Ok(Glyphs { factory, dir })
        }

        /// `file`'s face, once opened. Once the window draws, a file not opened yet is opened
        /// beside its thread (#1292, `theme::beside`), and egui draws its letters until then.
        fn face(&mut self, file: &std::path::Path) -> Option<IDWriteFontFace> {
            if let Some(known) = FACES
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .and_then(|faces| faces.get(file))
            {
                return known.0.clone();
            }
            if crate::theme::beside::started() {
                let file = file.to_path_buf();
                crate::theme::beside::run(format!("face {}", file.display()), move || {
                    // SAFETY: a plain COM call (the process's shared factory).
                    let factory: Option<IDWriteFactory2> =
                        unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok() };
                    let face = factory.and_then(|f| open_face(&f, &file));
                    keep_face(file, face);
                });
                return None;
            }
            keep_face(file.to_path_buf(), open_face(&self.factory, file))
        }

        /// The face and glyph id for `ch`: the family's own face first (the chosen file, for the
        /// regular families), then the interface language's CJK face for Chinese, Japanese and
        /// Korean text. None when no face has a glyph for it: egui and its shaper draw it
        /// instead.
        fn lookup(
            &mut self,
            family: &egui::FontFamily,
            ch: char,
        ) -> Option<(IDWriteFontFace, u16, DWRITE_FONT_METRICS)> {
            let own = super::classic_font_file(family);
            let files: Vec<PathBuf> = if crate::theme::cjk_script(ch).is_some() {
                // View → Font (#1489): a chosen file that carries Chinese, Japanese or Korean
                // text draws it too, as it already draws the Latin; the language's script files
                // follow it, so a chosen file without the glyph leaves it to them. `system-ui`
                // and the bold families keep their own faces, which have no such glyph either,
                // and the search goes on to those files.
                let mut files: Vec<PathBuf> = own.into_iter().collect();
                files.extend(
                    crate::theme::cjk_font_files(ch)
                        .into_iter()
                        .map(|file| self.dir.join(file)),
                );
                files
            } else {
                own.into_iter().collect()
            };
            for file in &files {
                let Some(face) = self.face(file) else {
                    continue;
                };
                let mut id = 0u16;
                // SAFETY: the pointer is to one element, the count given.
                if unsafe { face.GetGlyphIndices(&(ch as u32), 1, &mut id) }.is_err() {
                    continue;
                }
                if id == 0 {
                    continue;
                }
                let mut font = DWRITE_FONT_METRICS::default();
                // SAFETY: the pointer is to one element.
                unsafe {
                    face.GetMetrics(&mut font);
                }
                return Some((face, id, font));
            }
            None
        }

        pub fn glyph(
            &mut self,
            req: &GlyphRasterizerRequest<'_>,
            rtl: bool,
            smooth: bool,
        ) -> Option<RasterizedGlyph> {
            let mut chars = req.cluster.chars();
            let ch = chars.next()?;
            if chars.next().is_some() || !super::classic_char(ch, rtl) {
                return None;
            }
            if req.font_size_px.is_nan() || req.font_size_px < 1.0 {
                return None;
            }
            let (face, id, font) = self.lookup(req.family, ch)?;
            // GDI's sizes are whole pixels; the natural look keeps the size it is asked for.
            let em = if smooth {
                req.font_size_px
            } else {
                req.font_size_px.round()
            };
            let mut metrics = DWRITE_GLYPH_METRICS::default();
            // SAFETY: each pointer is to one element, the count given.
            unsafe {
                if smooth {
                    face.GetDesignGlyphMetrics(&id, 1, &mut metrics, false)
                        .ok()?;
                } else {
                    face.GetGdiCompatibleGlyphMetrics(
                        em,
                        1.0,
                        None,
                        false,
                        &id,
                        1,
                        &mut metrics,
                        false,
                    )
                    .ok()?;
                }
            }
            let upem = f32::from(font.designUnitsPerEm);
            let advance = metrics.advanceWidth as f32 * em / upem;
            // Smooth: the font's own width, as egui lays a line out by it (and places each letter
            // at a quarter pixel). Classic: the whole pixels GDI's hinting gives, but for a narrow
            // letter it squeezes ([`classic_advance`]).
            let advance_px = if smooth {
                advance
            } else {
                let mut design = DWRITE_GLYPH_METRICS::default();
                // SAFETY: one element, the count given.
                let linear = unsafe { face.GetDesignGlyphMetrics(&id, 1, &mut design, false) }
                    .ok()
                    .map(|()| design.advanceWidth as f32 * em / upem);
                classic_advance(advance.round(), linear)
            };
            let origin = if smooth { req.subpixel_offset_px } else { 0.0 };
            let bitmap = self
                .draw(face, id, em, smooth, origin)
                .unwrap_or(GlyphBitmap {
                    // A space: egui still wants a bitmap to carry the advance.
                    image: ColorImage::new([1, 1], vec![Color32::TRANSPARENT]),
                    offset_px: egui::vec2(0.0, 0.0),
                    is_color: false,
                });
            Some(RasterizedGlyph { bitmap, advance_px })
        }

        /// The glyph in grey, placed from its origin; `None` when it has no ink.
        fn draw(
            &self,
            face: IDWriteFontFace,
            id: u16,
            em: f32,
            smooth: bool,
            origin_x: f32,
        ) -> Option<GlyphBitmap> {
            let (ids, advances, offsets) = ([id], [0f32], [DWRITE_GLYPH_OFFSET::default()]);
            let run = DWRITE_GLYPH_RUN {
                fontFace: std::mem::ManuallyDrop::new(Some(face)),
                fontEmSize: em,
                glyphCount: 1,
                glyphIndices: ids.as_ptr(),
                glyphAdvances: advances.as_ptr(),
                glyphOffsets: offsets.as_ptr(),
                isSideways: false.into(),
                bidiLevel: 0,
            };
            // SAFETY: `run` and the arrays it points to live through the calls; the texture
            // buffer is exactly the bounds' size.
            let drawn = unsafe {
                self.factory
                    .CreateGlyphRunAnalysis(
                        &run,
                        None,
                        if smooth {
                            DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC
                        } else {
                            DWRITE_RENDERING_MODE_GDI_CLASSIC
                        },
                        if smooth {
                            DWRITE_MEASURING_MODE_NATURAL
                        } else {
                            DWRITE_MEASURING_MODE_GDI_CLASSIC
                        },
                        DWRITE_GRID_FIT_MODE_ENABLED,
                        DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE,
                        origin_x,
                        0.0,
                    )
                    .and_then(|a| {
                        let r = a.GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1)?;
                        let w = (r.right - r.left).max(0) as usize;
                        let h = (r.bottom - r.top).max(0) as usize;
                        let mut coverage = vec![0u8; w * h];
                        if w > 0 && h > 0 {
                            a.CreateAlphaTexture(DWRITE_TEXTURE_ALIASED_1x1, &r, &mut coverage)?;
                        }
                        Ok((r, w, h, coverage))
                    })
            };
            drop(std::mem::ManuallyDrop::into_inner(run.fontFace));
            let (r, w, h, coverage) = drawn.ok()?;
            if w == 0 || h == 0 {
                return None;
            }
            // White with alpha, premultiplied (`GlyphBitmap`).
            // Smooth: less ink at the edges, so the weight matches what Windows' own
            // DirectWrite text shows (WPF's grey-scale text, compared side by side): coverage
            // blended as it is reads bolder, most of all light on dark.
            let gamma = if smooth { SMOOTH_COVERAGE_GAMMA } else { 1.0 };
            let pixels = coverage
                .into_iter()
                .map(|a| {
                    let a = ((f32::from(a) / 255.0).powf(gamma) * 255.0).round() as u8;
                    Color32::from_rgba_premultiplied(a, a, a, a)
                })
                .collect();
            Some(GlyphBitmap {
                image: ColorImage::new([w, h], pixels),
                offset_px: egui::vec2(r.left as f32, r.top as f32),
                is_color: false,
            })
        }
    }
}

/// What Explorer's "Open with → Choose another app" asks of the chooser: the "Always use this
/// app" choice may be saved for the file's type (`ALLOW_REGISTRATION`, `REGISTER_EXT`), and the
/// app chosen opens the file (`EXEC`; without it the chooser only records the choice).
const OPEN_WITH_FLAGS: windows_sys::Win32::UI::Shell::OPEN_AS_INFO_FLAGS = {
    use windows_sys::Win32::UI::Shell::{OAIF_ALLOW_REGISTRATION, OAIF_EXEC, OAIF_REGISTER_EXT};
    OAIF_ALLOW_REGISTRATION | OAIF_REGISTER_EXT | OAIF_EXEC
};

/// `path` as `SHOpenWithDialog` reads it: the path itself, wide and NUL-ended, with no quotes
/// round it (a path with spaces is one string here, not a command line).
fn open_with_file(path: &std::path::Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

/// Windows' own "Open with" chooser for the file `path` ("How do you want to open this file?"),
/// as Explorer shows it: the app chosen there opens the file (#720). It waits until the chooser
/// is closed, so it is called on a thread of its own (with COM, apartment-threaded, as the shell
/// expects). `Err(HRESULT)` when Windows couldn't show it; closing the chooser without a choice
/// is `Ok`.
///
/// It used to run `rundll32 shell32.dll,OpenAs_RunDLL <path>`, which takes the rest of its
/// command line as the path, quotes included: the quotes a path with a space gets made it a file
/// that isn't there, and the chooser never showed.
pub fn open_with_dialog(path: &std::path::Path) -> Result<(), i32> {
    use windows_sys::Win32::Foundation::ERROR_CANCELLED;
    use windows_sys::Win32::UI::Shell::{OPENASINFO, SHOpenWithDialog};
    com_on_this_thread();
    let file = open_with_file(path);
    let info = OPENASINFO {
        pcszFile: file.as_ptr(),
        pcszClass: std::ptr::null(),
        oaifInFlags: OPEN_WITH_FLAGS,
    };
    // SAFETY: `info` and the NUL-ended `file` it points to outlive the call, which only reads
    // them. No owner window: the window's thread isn't this one, and an owner would tie the two
    // threads' input together while the chooser is open.
    let hr = unsafe { SHOpenWithDialog(std::ptr::null_mut(), &info) };
    // HRESULT_FROM_WIN32(ERROR_CANCELLED): the chooser closed without a choice.
    let cancelled = (0x8007_0000 | ERROR_CANCELLED) as i32;
    if hr >= 0 || hr == cancelled {
        Ok(())
    } else {
        Err(hr)
    }
}

#[cfg(test)]
mod open_with_tests {
    use super::*;

    #[test]
    fn the_chooser_opens_the_file_chosen() {
        use windows_sys::Win32::UI::Shell::{OAIF_EXEC, OAIF_REGISTER_EXT};
        assert_eq!(OPEN_WITH_FLAGS & OAIF_EXEC, OAIF_EXEC);
        assert_eq!(OPEN_WITH_FLAGS & OAIF_REGISTER_EXT, OAIF_REGISTER_EXT);
    }

    #[test]
    fn a_path_with_spaces_is_given_whole_and_unquoted() {
        let path = std::path::Path::new(r"C:\Users\A B\Downloads\my file.zip");
        let wide = open_with_file(path);
        assert_eq!(wide.last(), Some(&0));
        assert_eq!(
            String::from_utf16(&wide[..wide.len() - 1]).unwrap(),
            r"C:\Users\A B\Downloads\my file.zip"
        );
        assert!(!wide.contains(&u16::from(b'"')));
    }
}

/// Open a file with its registered default application via Win32 `ShellExecuteW` (#811).
///
/// Unlike invoking `explorer.exe <file>`, which fails with `ExitStatus(1)` on archive files
/// (.zip, .7z) when a third-party tool such as 7-Zip is the default handler, `ShellExecuteW`
/// invokes the user's registered file association directly.
///
/// The program starts in the file's folder, as Explorer starts it (#1216): without a folder it
/// would start in MDM's own working folder, which is `C:\Windows\System32` when Windows started
/// MDM with the session, and a downloaded program writing beside itself would be refused there.
pub fn open_file_shell(path: &std::path::Path) -> Result<(), std::io::Error> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    com_on_this_thread();
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let folder: Option<Vec<u16>> = std::path::absolute(path).ok().and_then(|p| {
        p.parent()
            .map(|d| d.as_os_str().encode_wide().chain(Some(0)).collect())
    });
    // SAFETY: lpFile and lpDirectory (or NULL) are null-terminated UTF-16 strings that outlive
    // the call; lpOperation is NULL so Windows executes the default action for the file type.
    let ret = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            std::ptr::null(),
            wide.as_ptr(),
            std::ptr::null(),
            folder.as_ref().map_or(std::ptr::null(), |f| f.as_ptr()),
            SW_SHOWNORMAL,
        )
    };
    let code = ret as usize;
    if code <= 32 {
        let err = std::io::Error::last_os_error();
        return Err(if err.raw_os_error().unwrap_or(0) != 0 {
            err
        } else {
            std::io::Error::from_raw_os_error(code as i32)
        });
    }
    Ok(())
}

/// [`open_file_shell`] with the program registered for the file type `ext` (".mkv") instead of
/// `path`'s own: Preview opens a download's `.mdm.part` with the user's video player.
pub fn open_file_as(path: &std::path::Path, ext: &str) -> Result<(), std::io::Error> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_CLASSNAME, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    if ext.is_empty() {
        return open_file_shell(path);
    }
    com_on_this_thread();
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let class: Vec<u16> = ext.encode_utf16().chain(Some(0)).collect();
    let folder: Option<Vec<u16>> = std::path::absolute(path).ok().and_then(|p| {
        p.parent()
            .map(|d| d.as_os_str().encode_wide().chain(Some(0)).collect())
    });
    // SAFETY: zeroed is a valid SHELLEXECUTEINFOW (all pointers NULL); cbSize is set as the API
    // requires.
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_CLASSNAME | SEE_MASK_NOASYNC;
    info.lpFile = wide.as_ptr();
    info.lpClass = class.as_ptr();
    info.lpDirectory = folder.as_ref().map_or(std::ptr::null(), |f| f.as_ptr());
    info.nShow = SW_SHOWNORMAL;
    // SAFETY: `info` and the NUL-ended strings it points to outlive the call.
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod open_file_as_tests {
    /// Preview: a part file opens in the program for the video's type. Opens a player, so run
    /// by hand on a partial video: `MDM_PREVIEW_FILE=<x.mkv.mdm.part> cargo test -p mdm-app
    /// a_part_file_opens_as_a_video -- --ignored`.
    #[test]
    #[ignore = "opens the video player"]
    fn a_part_file_opens_as_a_video() {
        let part = std::path::PathBuf::from(std::env::var("MDM_PREVIEW_FILE").unwrap());
        super::open_file_as(&part, ".mkv").unwrap();
    }
}

#[cfg(test)]
mod open_file_tests {
    /// #1216: the program a file opens with starts in the file's folder, not in MDM's own
    /// working folder. A batch file writes where it runs; Windows shows its console a moment,
    /// so it is run by hand: `cargo test -p mdm-app opened_in_its_folder -- --ignored`.
    #[test]
    #[ignore = "opens a console window for a moment"]
    fn a_file_is_opened_in_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("where.cmd");
        std::fs::write(&script, "@cd > \"%~dp0cwd.txt\"\r\n").unwrap();
        assert_ne!(std::env::current_dir().unwrap(), dir.path());
        super::open_file_shell(&script).unwrap();
        let said = dir.path().join("cwd.txt");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let text = loop {
            match std::fs::read_to_string(&said) {
                Ok(t) if t.ends_with('\n') => break t,
                _ if std::time::Instant::now() > deadline => panic!("the batch file didn't run"),
                _ => std::thread::sleep(std::time::Duration::from_millis(100)),
            }
        };
        let real = |p: &std::path::Path| std::fs::canonicalize(p).unwrap();
        assert_eq!(real(std::path::Path::new(text.trim())), real(dir.path()));
    }
}

/// The `(Default)` verb under `HKCR\<class>\shell`, when a file manager registers its own verb
/// name (such as `OpenInOneCommander`) instead of `open`: `AssocQueryStringW` with `verb = None`
/// looks up `open` rather than `shell`'s `(Default)` value. The value may list several verbs,
/// comma-separated, in order: the first is the default.
fn default_shell_verb(class: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::HKEY_CLASSES_ROOT;
    reg_string_in(HKEY_CLASSES_ROOT, &format!(r"{class}\shell"), "")
        .as_deref()
        .and_then(first_verb)
}

/// The first verb of a `shell` key's `(Default)` value, which may list several (`a, b`).
fn first_verb(value: &str) -> Option<String> {
    let first = value.split(',').next().unwrap_or("").trim();
    (!first.is_empty()).then(|| first.to_owned())
}

/// The program Windows runs to open folders, when that isn't Explorer (a file manager such as
/// Directory Opus or One Commander set up to replace it, #446, #1335); None for Explorer, or
/// when Windows doesn't say.
pub fn folder_opener() -> Option<String> {
    use windows_sys::Win32::UI::Shell::{ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW};
    other_folder_opener(default_shell_verb, |class, verb| {
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let class = wide(class);
        let verb = verb.map(wide);
        let mut out = vec![0u16; 1024];
        let mut len = out.len() as u32;
        // SAFETY: the strings end in NUL and outlive the call; `len` is `out`'s size in
        // characters, and the call writes at most that many.
        let hr = unsafe {
            AssocQueryStringW(
                ASSOCF_NONE,
                ASSOCSTR_EXECUTABLE,
                class.as_ptr(),
                verb.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
                out.as_mut_ptr(),
                &mut len,
            )
        };
        (hr == 0).then(|| {
            let end = out.iter().position(|&c| c == 0).unwrap_or(out.len());
            String::from_utf16_lossy(&out[..end])
        })
    })
}

/// Who opens a folder, asked of `default_verb_for(class)` and `executable_for(class, verb)` as
/// the shell reads it: a folder is a `Directory` first (where a replacement registers its verb,
/// as `shell`'s `(Default)` verb, as the default query, or as `open`), then a `Folder` (where
/// Windows registers Explorer, or another manager sets `Folder\shell`'s `(Default)`). An installed
/// program's other verbs there ("Open with Code") are not the default and aren't asked for.
fn other_folder_opener(
    default_verb_for: impl Fn(&str) -> Option<String>,
    executable_for: impl Fn(&str, Option<&str>) -> Option<String>,
) -> Option<String> {
    let dir_default = default_verb_for("Directory");
    let folder_default = default_verb_for("Folder");
    let candidates = [
        dir_default.as_deref().map(|v| ("Directory", Some(v))),
        Some(("Directory", None)),
        Some(("Directory", Some("open"))),
        folder_default.as_deref().map(|v| ("Folder", Some(v))),
        Some(("Folder", None)),
    ];
    let opener = candidates
        .into_iter()
        .flatten()
        .find_map(|(class, verb)| executable_for(class, verb))?;
    let name = opener.rsplit(['\\', '/']).next().unwrap_or(&opener);
    (!name.is_empty() && !name.eq_ignore_ascii_case("explorer.exe")).then_some(opener)
}

#[cfg(test)]
mod folder_opener_tests {
    use super::other_folder_opener;

    const EXPLORER: &str = r"C:\Windows\Explorer.exe";
    const OPUS: &str = r"C:\Program Files\GPSoftware\Directory Opus\dopusrt.exe";
    const ONE_COMMANDER: &str =
        r"C:\Users\example\scoop\apps\onecommander\current\OneCommander.exe";

    /// #446: as Windows is shipped (what `reg query` shows on a clean system), Explorer it is.
    #[test]
    fn explorer_as_shipped_is_no_other_opener() {
        let shipped =
            |c: &str, v: Option<&str>| (c == "Folder" && v.is_none()).then(|| EXPLORER.to_owned());
        assert_eq!(other_folder_opener(|_| None, shipped), None);
    }

    /// A replacement's default verb on `Directory` wins over Explorer on `Folder`.
    #[test]
    fn a_replacement_on_directory_is_the_opener() {
        let opus = |c: &str, v: Option<&str>| match (c, v) {
            ("Directory", None) => Some(OPUS.to_owned()),
            ("Folder", None) => Some(EXPLORER.to_owned()),
            _ => None,
        };
        assert_eq!(other_folder_opener(|_| None, opus).as_deref(), Some(OPUS));
    }

    /// A `shell` key's `(Default)` may list verbs in order; the first is the default.
    #[test]
    fn the_first_listed_verb_is_the_default() {
        use super::first_verb;
        assert_eq!(
            first_verb("OpenInOneCommander").as_deref(),
            Some("OpenInOneCommander")
        );
        assert_eq!(
            first_verb(" OpenInOneCommander , open").as_deref(),
            Some("OpenInOneCommander")
        );
        assert_eq!(first_verb("  "), None);
        assert_eq!(first_verb(",open"), None);
    }

    /// #1335: a replacement registering a custom `(Default)` verb under `Directory\shell` (such
    /// as `OpenInOneCommander`), or `Folder\shell`, where `AssocQueryStringW(..., None)` returns
    /// no association.
    #[test]
    fn a_custom_default_verb_in_registry_is_the_opener() {
        let dir_verb = |c: &str| (c == "Directory").then(|| "OpenInOneCommander".to_owned());
        let one_commander = |c: &str, v: Option<&str>| match (c, v) {
            ("Directory", Some("OpenInOneCommander")) => Some(ONE_COMMANDER.to_owned()),
            ("Folder", Some("open")) => Some(EXPLORER.to_owned()),
            _ => None,
        };
        assert_eq!(
            other_folder_opener(dir_verb, one_commander).as_deref(),
            Some(ONE_COMMANDER)
        );

        let folder_verb = |c: &str| (c == "Folder").then(|| "openindopus".to_owned());
        let opus = |c: &str, v: Option<&str>| match (c, v) {
            ("Folder", Some("openindopus")) => Some(OPUS.to_owned()),
            _ => None,
        };
        assert_eq!(
            other_folder_opener(folder_verb, opus).as_deref(),
            Some(OPUS)
        );

        let custom_explorer = |c: &str, v: Option<&str>| match (c, v) {
            ("Directory", Some("OpenInExplorer")) => Some(EXPLORER.to_owned()),
            _ => None,
        };
        assert_eq!(
            other_folder_opener(
                |c| (c == "Directory").then(|| "OpenInExplorer".to_owned()),
                custom_explorer
            ),
            None
        );
    }

    /// One that replaces `Directory`'s `open` verb, or `Folder`'s own.
    #[test]
    fn a_replaced_open_verb_or_folder_is_the_opener() {
        let open = |c: &str, v: Option<&str>| match (c, v) {
            ("Directory", Some("open")) => Some(r"C:\Apps\files.exe".to_owned()),
            ("Folder", None) => Some(EXPLORER.to_owned()),
            _ => None,
        };
        assert_eq!(
            other_folder_opener(|_| None, open).as_deref(),
            Some(r"C:\Apps\files.exe")
        );
        let folder = |c: &str, v: Option<&str>| {
            (c == "Folder" && v.is_none()).then(|| r"C:\Apps\tc.exe".to_owned())
        };
        assert_eq!(
            other_folder_opener(|_| None, folder).as_deref(),
            Some(r"C:\Apps\tc.exe")
        );
    }

    /// Explorer written any way stays Explorer; nothing registered, nothing to say.
    #[test]
    fn explorer_any_case_or_no_answer_is_no_other_opener() {
        let upper = |_: &str, _: Option<&str>| Some(r"C:\WINDOWS\EXPLORER.EXE".to_owned());
        assert_eq!(other_folder_opener(|_| None, upper), None);
        assert_eq!(other_folder_opener(|_| None, |_, _| None), None);
    }
}

#[cfg(test)]
mod classic_text_tests {
    use egui::FontFamily;
    use egui::epaint::text::GlyphRasterizerRequest;

    fn glyphs() -> super::classic_text::Glyphs {
        let dir = std::env::var_os("WINDIR")
            .map(|w| std::path::PathBuf::from(w).join("Fonts"))
            .unwrap();
        super::classic_text::Glyphs::new(dir).unwrap()
    }

    fn req<'a>(cluster: &'a str, family: &'a FontFamily, size: f32) -> GlyphRasterizerRequest<'a> {
        GlyphRasterizerRequest {
            cluster,
            family,
            font_size_px: size,
            subpixel_offset_px: 0.0,
        }
    }

    /// #334: every letter gets a whole pixel width, and is drawn within it: the two can't drift
    /// apart any more. The letters of the words the report names, at the sizes of 100 % to 200 %.
    #[test]
    fn letters_have_whole_pixel_advances_and_stay_inside_them() {
        let mut g = glyphs();
        for family in [FontFamily::Proportional, FontFamily::Name("tahoma".into())] {
            for size in [11.0, 12.0, 13.2, 15.0, 16.5, 18.0, 24.0] {
                for ch in "downloadefaultakeDRsum".chars() {
                    let text = ch.to_string();
                    let glyph = g.glyph(&req(&text, &family, size), false, false).unwrap();
                    assert_eq!(glyph.advance_px.fract(), 0.0, "{ch} at {size}");
                    assert!(glyph.advance_px >= 1.0, "{ch} at {size}");
                    let right = glyph.bitmap.offset_px.x + glyph.bitmap.image.size[0] as f32;
                    assert!(
                        right <= glyph.advance_px + 1.0,
                        "{ch} at {size}: ink ends at {right}, advance {}",
                        glyph.advance_px
                    );
                }
            }
        }
    }

    /// #2594: at 14 and 15 px (MDM's 11 px text at 125 %), Tahoma's hinting gave i, l and ı two
    /// pixels beside an n of eight, and Turkish's "Bağlanılıyor" ran its ı, l, ı together. They
    /// get the font's own width there; at 11 px (100 %) and in bold at 13, GDI's widths stay.
    #[test]
    fn narrow_letters_keep_their_width_where_hinting_squeezes_them() {
        use super::classic_text::classic_advance;
        assert_eq!(classic_advance(2.0, Some(3.2)), 3.0, "i at 14 px");
        assert_eq!(classic_advance(2.0, Some(3.43)), 3.0, "l at 15 px");
        assert_eq!(classic_advance(2.0, Some(2.51)), 2.0, "i at 11 px: GDI's 2");
        assert_eq!(
            classic_advance(8.0, Some(9.2)),
            8.0,
            "m at 11 px: a wide letter"
        );
        assert_eq!(classic_advance(5.0, Some(6.3)), 5.0, "bold I at 13 px");
        assert_eq!(classic_advance(3.0, None), 3.0);
        let mut g = glyphs();
        let tahoma = FontFamily::Name("tahoma".into());
        let width = |g: &mut super::classic_text::Glyphs, ch: &str, size: f32| {
            g.glyph(&req(ch, &tahoma, size), false, false)
                .unwrap()
                .advance_px
        };
        for size in [13.75, 15.0] {
            for ch in ["i", "l", "ı"] {
                assert!(width(&mut g, ch, size) >= 3.0, "{ch} at {size}");
            }
            assert!(width(&mut g, "n", size) >= 8.0);
        }
        // 100 %: as Windows' own dialogs draw Tahoma 8 pt.
        assert_eq!(width(&mut g, "i", 11.0), 2.0);
        assert_eq!(width(&mut g, "n", 11.0), 6.0);
    }

    /// #837: Chinese, Japanese and Korean characters are drawn by the same rasterizer as the
    /// Latin beside them, at whole-pixel widths in the classic look. Fractional interface sizes
    /// (110 %, 115 %…) round to a whole em instead of blurring the CJK fallback.
    #[test]
    fn cjk_letters_are_drawn_with_whole_pixel_advances() {
        let mut g = glyphs();
        let dir = std::env::var_os("WINDIR")
            .map(|w| std::path::PathBuf::from(w).join("Fonts"))
            .unwrap();
        for ch in ['中', '文', '語', 'か', '한', '，', '。'] {
            // A computer without that script's font (a CI image with no CJK fonts) draws it
            // through egui's provider, if at all: nothing to check here.
            if !crate::theme::cjk_font_files(ch)
                .iter()
                .any(|f| dir.join(f).exists())
            {
                eprintln!("no font for {ch}, not checked");
                continue;
            }
            for size in [11.0, 12.0, 13.2] {
                let text = ch.to_string();
                let glyph = g
                    .glyph(&req(&text, &FontFamily::Proportional, size), false, false)
                    .unwrap_or_else(|| panic!("{ch} at {size} not drawn"));
                assert_eq!(glyph.advance_px.fract(), 0.0, "{ch} at {size}");
                assert!(glyph.advance_px >= 1.0, "{ch} at {size}");
                assert!(glyph.bitmap.image.size[0] > 0, "{ch} at {size}: no bitmap");
            }
        }
    }

    /// #837: a mark that a shaper must place with its base, and every multi-codepoint cluster,
    /// stay with egui.
    #[test]
    fn cjk_marks_and_clusters_stay_with_egui() {
        let mut g = glyphs();
        let f = FontFamily::Proportional;
        for not in [
            "\u{302A}",         // combining left tone mark
            "\u{3099}",         // combining voiced sound mark
            "\u{304B}\u{3099}", // か + voiced mark
            "\u{4E2D}\u{302A}", // 中 + tone mark
        ] {
            assert!(
                g.glyph(&req(not, &f, 12.0), false, false).is_none(),
                "{not:?}"
            );
        }
    }

    /// #837: the boundaries of the ranges the rasterizer takes, and the ones a shaper must keep
    /// (conjoining Jamo, combining marks, halfwidth sound marks).
    #[test]
    fn cjk_script_boundaries() {
        use crate::theme::cjk_script;
        for not in [
            '\u{1100}',
            '\u{11FF}',
            '\u{A960}',
            '\u{A97F}',
            '\u{D7B0}',
            '\u{D7FF}',
            '\u{302A}',
            '\u{302F}',
            '\u{3099}',
            '\u{309A}',
            '\u{FF9E}',
            '\u{FF9F}',
            '\u{2000}',
            '\u{1FFFF}',
            '\u{40000}',
        ] {
            assert_eq!(cjk_script(not), None, "U+{:04X}", not as u32);
        }
        for c in ['\u{3040}', '\u{30FF}', '\u{FF9D}'] {
            assert_eq!(cjk_script(c), Some("japanese"), "U+{:04X}", c as u32);
        }
        for c in ['\u{3130}', '\u{318F}', '\u{AC00}', '\u{D7A3}'] {
            assert_eq!(cjk_script(c), Some("hangul"), "U+{:04X}", c as u32);
        }
        for c in ['\u{4E00}', '\u{9FFF}', '\u{20000}', '\u{3FFFF}'] {
            assert_eq!(cjk_script(c), Some("han"), "U+{:04X}", c as u32);
        }
    }

    /// #837: the interface language's own face leads its Han text; kana and Hangul keep their
    /// script's face whatever the interface language. A language parameter, so no global race.
    #[test]
    fn cjk_faces_follow_the_interface_language() {
        use crate::theme::cjk_font_files_for;
        assert_eq!(cjk_font_files_for('\u{4E2D}', "zh-hans")[0], "msyh.ttc");
        assert_eq!(cjk_font_files_for('\u{4E2D}', "zh-hant")[0], "msjh.ttc");
        assert_eq!(cjk_font_files_for('\u{4E2D}', "ja")[0], "YuGothM.ttc");
        assert_eq!(cjk_font_files_for('\u{4E2D}', "ko")[0], "malgun.ttf");
        assert_eq!(cjk_font_files_for('\u{4E2D}', "en")[0], "msyh.ttc");
        assert_eq!(cjk_font_files_for('\u{304B}', "ko")[0], "YuGothM.ttc");
        assert_eq!(cjk_font_files_for('\u{D55C}', "zh-hans")[0], "malgun.ttf");
    }

    /// #837: a supplementary Han character no face has returns to egui instead of drawing tofu.
    #[test]
    fn an_unassigned_supplementary_han_falls_back_to_egui() {
        let mut g = glyphs();
        assert!(
            g.glyph(
                &req("\u{3FFFF}", &FontFamily::Proportional, 12.0),
                false,
                false
            )
            .is_none()
        );
    }

    /// The smooth look keeps the font's own width and draws more levels of grey than the
    /// classic one, whose letters are fitted to whole pixels.
    #[test]
    fn smooth_letters_keep_their_width_and_their_greys() {
        let mut g = glyphs();
        let f = FontFamily::Proportional;
        let levels = |glyph: &egui::epaint::text::RasterizedGlyph| {
            let mut l: Vec<u8> = glyph.bitmap.image.pixels.iter().map(|p| p.a()).collect();
            l.sort_unstable();
            l.dedup();
            l.len()
        };
        let classic = g.glyph(&req("o", &f, 13.2), false, false).unwrap();
        let smooth = g.glyph(&req("o", &f, 13.2), false, true).unwrap();
        assert_eq!(classic.advance_px.fract(), 0.0);
        assert!(smooth.advance_px.fract() != 0.0, "{}", smooth.advance_px);
        assert!(levels(&smooth) > levels(&classic));
        // A quarter pixel to the right changes the picture, not the width.
        let mut shifted = req("o", &f, 13.2);
        shifted.subpixel_offset_px = 0.5;
        let moved = g.glyph(&shifted, false, true).unwrap();
        assert_eq!(moved.advance_px, smooth.advance_px);
        assert_ne!(moved.bitmap.image.pixels, smooth.bitmap.image.pixels);
    }

    #[test]
    fn a_space_keeps_its_advance() {
        let mut g = glyphs();
        let s = g
            .glyph(&req(" ", &FontFamily::Proportional, 12.0), false, false)
            .unwrap();
        assert!(s.advance_px > 0.0);
    }

    #[test]
    fn what_needs_shaping_stays_with_egui() {
        let mut g = glyphs();
        let f = FontFamily::Proportional;
        for not in [
            "\u{62a}",
            "\u{5d0}",
            "\u{93e}",
            "\u{e14}",
            "e\u{301}",
            "\u{1F600}",
        ] {
            assert!(
                g.glyph(&req(not, &f, 12.0), false, false).is_none(),
                "{not:?}"
            );
        }
        // A bracket is mirrored by the shaper in a right-to-left line, only.
        assert!(g.glyph(&req("(", &f, 12.0), false, false).is_some());
        assert!(g.glyph(&req("(", &f, 12.0), true, false).is_none());
        // A family it isn't told about stays with egui.
        let other = FontFamily::Name("other".into());
        assert!(g.glyph(&req("a", &other, 12.0), false, false).is_none());
    }
}

/// Global shortcut registration via Win32 `RegisterHotKey` on a dedicated message-queue thread (#558).
pub struct GlobalHotKeyOs {
    thread_id: std::sync::Arc<std::sync::atomic::AtomicU32>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl GlobalHotKeyOs {
    pub fn register(
        shortcut: crate::hotkey::Shortcut,
        fired: std::sync::Arc<std::sync::atomic::AtomicBool>,
        taken: std::sync::Arc<std::sync::atomic::AtomicBool>,
        ctx: egui::Context,
    ) -> Option<Self> {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
        use windows_sys::Win32::System::Threading::GetCurrentThreadId;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, WM_HOTKEY,
        };

        let thread_id = Arc::new(AtomicU32::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let tid_clone = thread_id.clone();
        let stop_clone = stop.clone();
        let vk = shortcut.key.win32_vk();
        let mods = shortcut.win32_modifiers();
        let handle = std::thread::Builder::new()
            .name("mdm-global-hotkey".into())
            .spawn(move || {
                // SAFETY: creates the thread's message queue (`PeekMessageW` with `PM_NOREMOVE`)
                // before publishing `thread_id`, so `PostThreadMessageW(WM_QUIT)` from `Drop`
                // never targets a thread without a queue; clears `thread_id` if `RegisterHotKey`
                // fails or when the message loop ends.
                unsafe {
                    let mut msg: MSG = zeroed();
                    PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
                    tid_clone.store(GetCurrentThreadId(), Ordering::SeqCst);
                    if stop_clone.load(Ordering::SeqCst) {
                        tid_clone.store(0, Ordering::SeqCst);
                        return;
                    }
                    if RegisterHotKey(std::ptr::null_mut(), 1, mods, vk) == 0 {
                        tid_clone.store(0, Ordering::SeqCst);
                        taken.store(true, Ordering::SeqCst);
                        ctx.request_ui_pass(egui::ViewportId::ROOT);
                        ctx.request_repaint();
                        return;
                    }
                    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                        if msg.message == WM_HOTKEY {
                            // The window is asked for: a stall now is felt (crash.rs, #1126).
                            crate::crash::asked();
                            fired.store(true, Ordering::SeqCst);
                            ctx.request_ui_pass(egui::ViewportId::ROOT);
                            ctx.request_repaint();
                        }
                    }
                    let _ = UnregisterHotKey(std::ptr::null_mut(), 1);
                    tid_clone.store(0, Ordering::SeqCst);
                }
            })
            .ok()?;
        Some(Self {
            thread_id,
            stop,
            handle: Some(handle),
        })
    }
}

impl Drop for GlobalHotKeyOs {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering;
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};

        self.stop.store(true, Ordering::SeqCst);
        let tid = self.thread_id.swap(0, Ordering::SeqCst);
        if tid != 0 {
            // SAFETY: posts `WM_QUIT` to our own hotkey listener thread whose message queue exists.
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, 0, 0);
            }
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

// ---- a downloaded file handed to other programs (#1496, fileclip.rs) ---------------------------

/// Show `folder` in the Explorer window already open on it, in front (out of the taskbar when it
/// was minimized), with `file` selected (#3627). False when no window shows it or one can't be
/// used; nothing was changed then, and the caller opens a new window.
///
/// Not `SHOpenFolderAndSelectItems`: Microsoft doesn't say that it uses an open window, on
/// Windows 11 it selects in a tab that stays behind another one, and opening a window it can
/// leave the file unselected and still say it worked. Explorer's own list of its windows
/// (`IShellWindows`) says which window shows what, and the window's view selects the file.
///
/// Waits for Explorer: called on a thread of its own, never the window's.
pub fn show_in_open_window(folder: &std::path::Path, file: Option<&std::ffi::OsStr>) -> bool {
    use crate::launch::folders::{ACT, LOOK, in_time};
    let folder = std::path::absolute(folder).unwrap_or_else(|_| folder.to_owned());
    let file = file.map(std::ffi::OsStr::to_owned);
    in_time(LOOK, ACT, move |go| {
        open_folders::show(&folder, file.as_deref(), go)
    })
}

/// Explorer's open windows, and what each shows.
mod open_folders {
    use std::ffi::{OsStr, OsString};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::Path;

    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::System::Com::{
        CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, CoUninitialize, IServiceProvider,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{
        GPFIDL_DEFAULT, IFolderView, IPersistFolder2, IShellBrowser, IShellFolder, IShellView,
        IShellWindows, SHBindToObject, SHGetPathFromIDListEx, SID_STopLevelBrowser,
        SVGIO_SELECTION, SVSI_DESELECTOTHERS, SVSI_ENSUREVISIBLE, SVSI_FOCUSED, SVSI_SELECT,
        ShellWindows,
    };
    use windows::core::{Interface, PCWSTR, Result, w};

    /// COM on this thread, until dropped.
    struct Apartment;

    impl Apartment {
        fn enter() -> Result<Apartment> {
            // SAFETY: this thread is ours alone (`in_time`); paired with the drop.
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
            Ok(Apartment)
        }
    }

    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: pairs the successful CoInitializeEx of `enter`, on the same thread.
            unsafe { CoUninitialize() };
        }
    }

    /// An item list the shell gave us, freed once.
    pub(super) struct Items(pub(super) *mut ITEMIDLIST);

    impl Drop for Items {
        fn drop(&mut self) {
            // SAFETY: allocated by the shell with COM's allocator, and ours; null is allowed.
            unsafe { CoTaskMemFree(Some(self.0 as *const _)) };
        }
    }

    /// A window showing the folder.
    struct Window {
        hwnd: windows_sys::Win32::Foundation::HWND,
        shell_view: IShellView,
        view: IFolderView,
        /// The file to select, as its folder names it.
        file: Option<(IShellFolder, Items)>,
    }

    /// `super::show_in_open_window`, on its thread; `go` is asked before anything is changed.
    pub(super) fn show(folder: &Path, file: Option<&OsStr>, go: &dyn Fn() -> bool) -> bool {
        let _com = match Apartment::enter() {
            Ok(com) => com,
            Err(e) => {
                tracing::warn!("open folder: no COM: {e}");
                return false;
            }
        };
        match find(folder, file) {
            Ok(Some(window)) => go() && window.show(),
            Ok(None) => false,
            Err(e) => {
                tracing::warn!("open folder: Explorer's windows can't be read: {e}");
                false
            }
        }
    }

    /// The window showing `folder`. By its path first, which asks no disk; then by the folder
    /// itself, for one written another way (a short name, a junction).
    fn find(folder: &Path, file: Option<&OsStr>) -> Result<Option<Window>> {
        let written = find_where(file, |shown| same_folder(shown, folder))?;
        if written.is_some() {
            return Ok(written);
        }
        let Some(ours) = Place::of(folder) else {
            return Ok(None);
        };
        find_where(file, |shown| {
            Place::of(Path::new(shown)).is_some_and(|theirs| theirs == ours)
        })
    }

    /// The window whose folder `wanted` accepts: one that isn't minimized if there is one.
    fn find_where(file: Option<&OsStr>, wanted: impl Fn(&OsStr) -> bool) -> Result<Option<Window>> {
        use windows_sys::Win32::UI::WindowsAndMessaging::IsIconic;
        let mut minimized = None;
        // SAFETY: COM objects made and used on this thread only, inside its apartment.
        unsafe {
            let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
            for i in 0..all.Count()? {
                // A window closing meanwhile, or another program's in the list, is passed over.
                let browser = all
                    .Item(&VARIANT::from(i))
                    .and_then(|w| w.cast::<IServiceProvider>())
                    .and_then(|w| w.QueryService::<IShellBrowser>(&SID_STopLevelBrowser));
                let Ok(browser) = browser else { continue };
                let Ok(Some(window)) = showing(&browser, file, &wanted) else {
                    continue;
                };
                if IsIconic(window.hwnd) == 0 {
                    return Ok(Some(window));
                }
                minimized.get_or_insert(window);
            }
        }
        Ok(minimized)
    }

    /// The window of `browser` (a window, or a tab of one) when `wanted` accepts the
    /// folder it shows now.
    ///
    /// # Safety
    /// On the thread, and inside the apartment, `browser` was made in.
    unsafe fn showing(
        browser: &IShellBrowser,
        file: Option<&OsStr>,
        wanted: &impl Fn(&OsStr) -> bool,
    ) -> Result<Option<Window>> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GA_ROOT, GetAncestor, IsHungAppWindow, IsWindowVisible,
        };
        // SAFETY: as this function's; the window handles are only asked about.
        unsafe {
            let own = browser.GetWindow()?;
            let hwnd = GetAncestor(own.0, GA_ROOT);
            // Explorer keeps windows ready that nobody has seen yet.
            if hwnd.is_null() || IsWindowVisible(hwnd) == 0 || IsHungAppWindow(hwnd) != 0 {
                return Ok(None);
            }
            let shell_view = browser.QueryActiveShellView()?;
            let view: IFolderView = shell_view.cast()?;
            let place = Items(view.GetFolder::<IPersistFolder2>()?.GetCurFolder()?);
            if !path_of(&place).is_some_and(|p| wanted(&p)) {
                return Ok(None);
            }
            if !in_front_tab(HWND(hwnd), own) {
                tracing::info!("open folder: open in a tab behind another one, not used");
                return Ok(None);
            }
            let file = match file {
                Some(name) => Some(item_in(&place, name)?),
                None => None,
            };
            Ok(Some(Window {
                hwnd,
                shell_view,
                view,
                file,
            }))
        }
    }

    /// Whether the tab `tab` is the one the window `window` shows. Windows 11's tabs are child
    /// windows, the one shown above the others; there is no call to bring another one up, and a
    /// window in front on another folder would be worse than a new one. Windows without tabs have
    /// no such child.
    fn in_front_tab(window: HWND, tab: HWND) -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowExW;
        let class = w!("ShellTabWindowClass");
        // SAFETY: a query; the class name is a NUL-ended constant, and no title is asked for.
        let first = unsafe {
            FindWindowExW(
                window.0,
                std::ptr::null_mut(),
                class.as_ptr(),
                std::ptr::null(),
            )
        };
        first.is_null() || first == tab.0
    }

    /// The path an item list stands for: the same for a folder reached through This PC or Quick
    /// access. None for a place that is no folder of a disk (a library, a search).
    pub(super) fn path_of(items: &Items) -> Option<OsString> {
        // The longest path Windows has.
        let mut path = vec![0u16; 32_768];
        // SAFETY: a list the shell made, alive for the call, which writes at most `path`'s length.
        let known = unsafe { SHGetPathFromIDListEx(items.0, &mut path, GPFIDL_DEFAULT) };
        let end = path.iter().position(|&c| c == 0)?;
        (known.as_bool() && end > 0).then(|| OsString::from_wide(&path[..end]))
    }

    /// Whether two paths are the same folder's as they are written: in any case, as Windows
    /// compares names, with or without a last `\` and the long paths' `\\?\`, a drive letter given
    /// by `subst` or to a network folder read as what it stands for. No disk or network is asked.
    pub(super) fn same_folder(a: &OsStr, b: &Path) -> bool {
        use windows_sys::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};
        let (a, b) = (written(a), written(b.as_os_str()));
        let a: Vec<u16> = a.encode_wide().collect();
        let b: Vec<u16> = b.encode_wide().collect();
        // SAFETY: both buffers are read for the lengths given with them.
        let order = unsafe {
            CompareStringOrdinal(a.as_ptr(), a.len() as i32, b.as_ptr(), b.len() as i32, 1)
        };
        !a.is_empty() && order == CSTR_EQUAL
    }

    /// `path` in one way of writing it (see [`same_folder`]).
    fn written(path: &OsStr) -> OsString {
        let mut path = plain(path);
        // `subst` may stand on another `subst`: a few steps, never round in circles.
        for _ in 0..4 {
            let Some(letter) = drive_letter(&path) else {
                break;
            };
            let Some(place) = device_of(letter).and_then(|d| stands_for(&d)) else {
                break;
            };
            let rest = path.encode_wide().skip(2);
            path = OsString::from_wide(&place.encode_wide().chain(rest).collect::<Vec<u16>>());
        }
        path
    }

    /// `path` with `\` only, none at its end, and without the long paths' `\\?\`.
    fn plain(path: &OsStr) -> OsString {
        let slash = u16::from(b'\\');
        let mut p: Vec<u16> = path
            .encode_wide()
            .map(|c| if c == u16::from(b'/') { slash } else { c })
            .collect();
        let long: Vec<u16> = r"\\?\".encode_utf16().collect();
        let long_share: Vec<u16> = r"\\?\UNC\".encode_utf16().collect();
        if p.starts_with(&long_share) {
            // `\\?\UNC\server` is `\\server`.
            p.drain(2..long_share.len());
        } else if p.starts_with(&long) {
            p.drain(..long.len());
        }
        while p.last() == Some(&slash) {
            p.pop();
        }
        OsString::from_wide(&p)
    }

    /// The letter `path` starts with, `C:` and what follows.
    fn drive_letter(path: &OsStr) -> Option<u8> {
        let mut c = path.encode_wide();
        let letter = u8::try_from(c.next()?).ok()?;
        (letter.is_ascii_alphabetic() && c.next() == Some(u16::from(b':'))).then_some(letter)
    }

    /// What Windows has the drive `letter` stand for, from its own table: neither the disk nor a
    /// server is asked.
    fn device_of(letter: u8) -> Option<String> {
        use windows_sys::Win32::Storage::FileSystem::QueryDosDeviceW;
        let drive = [u16::from(letter), u16::from(b':'), 0];
        let mut device = vec![0u16; 32_768];
        // SAFETY: a NUL-ended name, and a writable buffer of the length given.
        let n =
            unsafe { QueryDosDeviceW(drive.as_ptr(), device.as_mut_ptr(), device.len() as u32) };
        let end = device.iter().position(|&c| c == 0)?;
        (n > 0 && end > 0).then(|| String::from_utf16_lossy(&device[..end]))
    }

    /// The folder a drive's `device` stands for: `\??\C:\a b` after `subst`, and for a network
    /// folder's letter its server and share after the letter
    /// (`\Device\LanmanRedirector\;Z:0000000000012345\server\share`). None for a disk of its own.
    pub(super) fn stands_for(device: &str) -> Option<OsString> {
        if let Some(folder) = device.strip_prefix(r"\??\") {
            return Some(plain(OsStr::new(&format!(r"\\?\{folder}"))));
        }
        let (_, mut share) = device.split_once(r"\;")?;
        // The network's own name can come before the letter, after a `;` too.
        while let Some((_, rest)) = share.split_once('\\') {
            share = rest;
            if !share.starts_with(';') {
                break;
            }
        }
        Some(plain(OsStr::new(&format!(r"\\{share}"))))
    }

    /// Whether `path` is on a drive of this computer, so that opening it asks no server, which
    /// may never answer.
    pub(super) fn on_this_computer(path: &Path) -> bool {
        drive_letter(&written(path.as_os_str())).is_some()
    }

    /// A folder itself, however its path is written: its volume and its number there, and where
    /// Windows says it is (a copied disk keeps the numbers of the first).
    pub(super) struct Place {
        volume: u64,
        number: [u8; 16],
        path: Option<std::path::PathBuf>,
        /// Held open while it is compared: a number is a folder's only as long as it is there.
        _open: std::fs::File,
    }

    impl Place {
        /// None for a folder on the network, one that is gone, or a disk that gives no numbers.
        pub(super) fn of(folder: &Path) -> Option<Place> {
            use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
            use windows_sys::Win32::Storage::FileSystem::{
                FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_INFO, FILE_READ_ATTRIBUTES, FileIdInfo,
                GetFileInformationByHandleEx,
            };
            if !on_this_computer(folder) {
                return None;
            }
            // Links are followed: what they lead to is what a window shows.
            let open = std::fs::OpenOptions::new()
                .access_mode(FILE_READ_ATTRIBUTES)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
                .open(folder)
                .ok()?;
            // SAFETY: every field of this output structure admits zero.
            let mut id: FILE_ID_INFO = unsafe { std::mem::zeroed() };
            // SAFETY: a live handle, and a writable structure of the size given.
            let known = unsafe {
                GetFileInformationByHandleEx(
                    open.as_raw_handle(),
                    FileIdInfo,
                    (&mut id as *mut FILE_ID_INFO).cast(),
                    size_of::<FILE_ID_INFO>() as u32,
                )
            };
            if known == 0 {
                // Windows 7, and disks that only know the older question.
                id = super::file_index(&open).ok()?;
            }
            (id.FileId.Identifier != [0; 16]).then(|| Place {
                volume: id.VolumeSerialNumber,
                number: id.FileId.Identifier,
                path: super::torrent_file_path(&open).ok(),
                _open: open,
            })
        }
    }

    impl PartialEq for Place {
        fn eq(&self, other: &Place) -> bool {
            let elsewhere = match (&self.path, &other.path) {
                (Some(a), Some(b)) => a != b,
                _ => false,
            };
            self.volume == other.volume && self.number == other.number && !elsewhere
        }
    }

    /// The file `name` as the folder `place` names it; an error when it isn't there.
    pub(super) fn item_in(place: &Items, name: &OsStr) -> Result<(IShellFolder, Items)> {
        let name: Vec<u16> = name.encode_wide().chain(Some(0)).collect();
        let mut item = std::ptr::null_mut();
        // SAFETY: a list the shell made and a NUL-ended name, alive for the calls; `item` receives
        // a list that is ours to free.
        unsafe {
            let folder: IShellFolder = SHBindToObject(None, place.0, None)?;
            folder.ParseDisplayName(
                HWND::default(),
                None,
                PCWSTR(name.as_ptr()),
                None,
                &mut item,
                std::ptr::null_mut(),
            )?;
            Ok((folder, Items(item)))
        }
    }

    impl Window {
        /// Bring it in front and select its file. False when it refused the file, so a new window
        /// is needed after all.
        fn show(self) -> bool {
            // MDM's own right to the foreground: it is in front as its button is pressed, or was
            // handed the browser's (`super::pass_foreground`).
            let front = super::bring_forward(self.hwnd);
            let selected = match &self.file {
                None => true,
                Some((folder, item)) => match self.select(folder, item) {
                    Ok(selected) => selected,
                    Err(e) => {
                        tracing::warn!("open folder: the open window refused the file: {e}");
                        return false;
                    }
                },
            };
            tracing::info!("open folder: already open (in front {front}, selected {selected})");
            true
        }

        /// Select `item` alone, and look that it is. The view learns of a new file a moment after
        /// it is there, so it is asked again for 2 s.
        fn select(&self, folder: &IShellFolder, item: &Items) -> Result<bool> {
            let how = SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_ENSUREVISIBLE.0 | SVSI_FOCUSED.0;
            for _ in 0..20 {
                // SAFETY: the view and the item are this thread's, alive for the call.
                unsafe { self.shell_view.SelectItem(item.0, how as u32)? };
                if self.selected(folder, item).unwrap_or(false) {
                    return Ok(true);
                }
                // sleep-ok: a pause between two looks at the view, on this thread of its own.
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Ok(false)
        }

        /// Whether `item` is the one selected.
        fn selected(&self, folder: &IShellFolder, item: &Items) -> Result<bool> {
            // SAFETY: the view, the folder and the lists are this thread's, alive for the calls.
            unsafe {
                if self.view.ItemCount(SVGIO_SELECTION)? != 1 {
                    return Ok(false);
                }
                let focused = Items(self.view.Item(self.view.GetFocusedItem()?)?);
                let order = folder.CompareIDs(LPARAM(0), focused.0, item.0);
                // The order is the result's low word; 0, the same item.
                Ok(order.is_ok() && order.0 & 0xFFFF == 0)
            }
        }
    }
}

#[cfg(test)]
mod open_folders_tests {
    use super::open_folders::{
        Items, Place, item_in, on_this_computer, path_of, same_folder, stands_for,
    };
    use std::ffi::OsStr;
    use std::path::{Path, PathBuf};

    fn same_place(a: &Path, b: &Path) -> bool {
        Place::of(a).unwrap() == Place::of(b).unwrap()
    }

    #[test]
    fn a_folder_is_known_however_its_path_is_written() {
        let same = |a: &str, b: &str| same_folder(OsStr::new(a), Path::new(b));
        for (a, b) in [
            (r"C:\Users\Me\Downloads", r"c:\users\me\downloads\"),
            (r"C:\Ünï\تنزيلات", r"C:\ÜNÏ\تنزيلات"),
            (r"D:\", r"D:\"),
            (r"C:\a b", r"C:/a b"),
            (r"C:\long", r"\\?\C:\long"),
            (r"\\nas\share\new", r"\\?\UNC\NAS\share\new"),
        ] {
            assert!(same(a, b), "{a} and {b}");
            assert!(same(b, a), "{b} and {a}");
        }
        for (a, b) in [
            (r"C:\Downloads", r"C:\Downloads\Video"),
            (r"C:\Downloads", r"D:\Downloads"),
            (r"C:\Downloads", r"C:\Downloads 2"),
            ("", ""),
        ] {
            assert!(!same(a, b), "{a} and {b}");
        }
    }

    /// Drives that stand for a folder: `subst`'s, and network folders' letters.
    #[test]
    fn a_drive_that_stands_for_a_folder_is_that_folder() {
        let stands = |d: &str| stands_for(d).map(|p| p.to_string_lossy().into_owned());
        for (device, folder) in [
            (r"\??\C:\Users\a b\تنزيلات", Some(r"C:\Users\a b\تنزيلات")),
            (r"\??\UNC\nas\share", Some(r"\\nas\share")),
            (
                r"\Device\LanmanRedirector\;Z:0000000000012345\nas\share\new",
                Some(r"\\nas\share\new"),
            ),
            (
                r"\Device\Mup\;LanmanRedirector\;Z:0000000000012345\nas\share",
                Some(r"\\nas\share"),
            ),
            (r"\Device\HarddiskVolume3", None),
            (r"\Device\CdRom0", None),
        ] {
            assert_eq!(stands(device).as_deref(), folder, "{device}");
        }
    }

    /// A folder on the network is never opened to be compared: a server that is gone would hold
    /// the look.
    #[test]
    fn a_network_folder_is_compared_by_its_path_only() {
        for share in [r"\\nas\share\new", r"\\?\UNC\nas\share\new", "//nas/share"] {
            assert!(!on_this_computer(Path::new(share)), "{share}");
            assert!(Place::of(Path::new(share)).is_none(), "{share}");
        }
        assert!(on_this_computer(&std::env::temp_dir()));
    }

    /// The 8.3 name Windows keeps for `path`, where the disk keeps them.
    fn short_name(path: &Path) -> Option<PathBuf> {
        use std::os::windows::ffi::OsStringExt;
        use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;
        let long = super::open_with_file(path);
        let mut short = [0u16; 1024];
        // SAFETY: a NUL-ended path, and a writable buffer of the length given.
        let n = unsafe { GetShortPathNameW(long.as_ptr(), short.as_mut_ptr(), short.len() as u32) };
        assert!(
            (1..1024).contains(&n),
            "{}",
            std::io::Error::last_os_error()
        );
        let short = PathBuf::from(std::ffi::OsString::from_wide(&short[..n as usize]));
        (short.file_name() != path.file_name()).then_some(short)
    }

    /// The same folder by its short name and through a junction; two folders side by side are two.
    #[test]
    fn a_folder_is_itself_by_any_name() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("A long download folder");
        let other = root.path().join("A long download folder 2");
        std::fs::create_dir(&folder).unwrap();
        std::fs::create_dir(&other).unwrap();
        assert!(same_place(&folder, &folder));
        assert!(!same_place(&folder, &other));

        let junction = root.path().join("junction");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([&junction, &folder])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        assert!(!same_folder(junction.as_os_str(), &folder));
        assert!(same_place(&junction, &folder));
        assert!(!same_place(&junction, &other));

        match short_name(&folder) {
            Some(short) => {
                assert!(!same_folder(short.as_os_str(), &folder), "{short:?}");
                assert!(same_place(&short, &folder), "{short:?}");
                assert!(!same_place(&short, &other), "{short:?}");
            }
            None => eprintln!("this disk keeps no short names: not tried"),
        }
        // The junction alone, before the folder it leads to.
        std::fs::remove_dir(&junction).unwrap();
        assert!(folder.is_dir());
        assert!(Place::of(&root.path().join("gone")).is_none());
    }

    /// The shell's own calls the look rests on, with names of several scripts and spaces; no
    /// window is opened.
    #[test]
    fn a_folder_s_item_list_gives_its_path_and_its_files() {
        use windows::Win32::UI::Shell::SHParseDisplayName;
        super::com_on_this_thread();
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("تنزيلات 日本語 a b");
        std::fs::create_dir(&dir).unwrap();
        let name = OsStr::new("ملف 第1話 (1).tar.gz");
        std::fs::write(dir.join(name), b"x").unwrap();
        let wide = super::open_with_file(&dir);
        let mut items = std::ptr::null_mut();
        // SAFETY: a NUL-ended path alive for the call; the list it gives is freed by `Items`.
        unsafe {
            SHParseDisplayName(
                windows::core::PCWSTR(wide.as_ptr()),
                None,
                &mut items,
                0,
                None,
            )
        }
        .unwrap();
        let items = Items(items);
        let path = path_of(&items).unwrap();
        // The path itself may be written another way: the test's folder can hold a short name.
        assert!(same_place(Path::new(&path), &dir), "{path:?} for {dir:?}");
        assert!(item_in(&items, name).is_ok());
        assert!(item_in(&items, OsStr::new("gone.zip")).is_err());
    }

    /// Explorer's list is read (or can't be, where Explorer doesn't run) and nothing changes: no
    /// window shows a folder made just now.
    #[test]
    fn a_folder_no_window_shows_is_not_open() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.zip"), b"x").unwrap();
        let file = Some(OsStr::new("a.zip"));
        assert!(!super::show_in_open_window(dir.path(), file));
        assert!(!super::show_in_open_window(dir.path(), None));
    }
}

/// Let the program MDM starts now come to the front (#1496): the right the browser's native
/// host passed to MDM (`AllowSetForegroundWindow` on MDM's process) is passed on to any, so a
/// file opened, Explorer's window or the share sheet asked for from the browser popup's list
/// doesn't open behind the browser. Explorer's window comes from an Explorer process already
/// running, not from one MDM starts: hence any, not a process id.
pub fn pass_foreground() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
    // SAFETY: a plain call; it fails harmlessly when MDM has no right to pass on.
    unsafe {
        AllowSetForegroundWindow(ASFW_ANY);
    }
}

/// Let the process `pid` (the running copy of MDM, from a second launch) come to the front
/// now: this process's right to the foreground, if it has one, passed on.
pub fn allow_foreground(pid: u32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
    // SAFETY: a plain call; it fails harmlessly when this process has no right to pass on.
    unsafe {
        AllowSetForegroundWindow(pid);
    }
}

/// The `CF_HDROP` block for `paths` (`DROPFILES`, shellapi.h): its 20-byte header (where the
/// list starts, a point, whether it is a non-client drop, wide characters), then each path in
/// UTF-16 ending with a null, then one more null.
fn drop_files(paths: &[&std::path::Path]) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    let mut out = Vec::new();
    for v in [20u32, 0, 0, 0, 1] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for p in paths {
        for u in p.as_os_str().encode_wide().chain(Some(0)) {
            out.extend_from_slice(&u.to_le_bytes());
        }
    }
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

/// Put `paths` on the clipboard as Explorer's Copy does (#1496): `CF_HDROP` with their paths,
/// and `Preferred DropEffect` = copy, so a paste in a folder copies them (never moves them) and
/// a chat, a mail or a web page's upload box takes them as files. Called under MDM's clipboard
/// lock (fileclip.rs).
pub fn copy_files(paths: &[&std::path::Path]) -> Result<(), String> {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
    };
    const CF_HDROP: u32 = 15;
    const DROPEFFECT_COPY: u32 = 1;
    let name: Vec<u16> = "Preferred DropEffect"
        .encode_utf16()
        .chain(Some(0))
        .collect();
    // SAFETY: a NUL-terminated name; 0 when it can't be registered (then left out).
    let effect = unsafe { RegisterClipboardFormatW(name.as_ptr()) };
    let blocks = [
        (CF_HDROP, drop_files(paths)),
        (effect, DROPEFFECT_COPY.to_le_bytes().to_vec()),
    ];
    // Another program may have it open a moment (a clipboard manager reading what changed).
    let mut opened = false;
    for _ in 0..10 {
        // SAFETY: no owner window, as arboard opens it; closed below.
        if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
            opened = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    if !opened {
        return Err(format!(
            "another program holds the clipboard ({})",
            std::io::Error::last_os_error()
        ));
    }
    let put = || -> Result<(), String> {
        // SAFETY: the clipboard is open on this thread. Each block is copied into memory of its
        // own size, which the clipboard owns once SetClipboardData takes it (freed here when it
        // doesn't).
        unsafe {
            if EmptyClipboard() == 0 {
                return Err(format!("{}", std::io::Error::last_os_error()));
            }
            for (format, bytes) in &blocks {
                if *format == 0 {
                    continue;
                }
                let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
                if mem.is_null() {
                    return Err("out of memory".into());
                }
                let at = GlobalLock(mem);
                if at.is_null() {
                    GlobalFree(mem);
                    return Err("out of memory".into());
                }
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), at.cast::<u8>(), bytes.len());
                GlobalUnlock(mem);
                if SetClipboardData(*format, mem).is_null() {
                    let e = std::io::Error::last_os_error();
                    GlobalFree(mem);
                    return Err(format!("{e}"));
                }
            }
            Ok(())
        }
    };
    let done = put();
    // SAFETY: opened above, on this thread.
    unsafe {
        CloseClipboard();
    }
    done
}

/// How long the share sheet's window waits for the share to end before it goes (a share the
/// sheet never says ended: closed without choosing, on a Windows before 11).
#[cfg(not(target_vendor = "win7"))]
const SHARE_WAIT_MS: u32 = 5 * 60 * 1000;

/// Windows' share sheet for the file at `path` (#1496): DataTransferManager through its interop
/// for desktop programs (`IDataTransferManagerInterop`: `ShowShareUIForWindow` alone fails for
/// them), the file as a `StorageFile` (any size, nothing copied). The sheet belongs to a window:
/// one of MDM's own at the pointer, 1×1, all but transparent and clicks going through it,
/// which the browser's right to come to the front ([`pass_foreground`]) brings up. On a thread
/// of its own, the window's: the sheet asks that thread for the file (`DataRequested`), and
/// the window stays until the share is done or cancelled ([`SHARE_WAIT_MS`] at most). Returns
/// once the sheet was asked for, or why it couldn't be.
#[cfg(not(target_vendor = "win7"))]
pub fn share_file(path: &std::path::Path) -> Result<(), String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let path = path.to_owned();
    std::thread::Builder::new()
        .name("share sheet".into())
        .spawn(move || share_on_this_thread(&path, &tx))
        .map_err(|e| e.to_string())?;
    // The file and the sheet come within a moment; a slower one is taken as asked for (the
    // app's answer to the browser waits meanwhile).
    rx.recv_timeout(std::time::Duration::from_millis(1500))
        .unwrap_or(Ok(()))
}

/// Windows 7's build (docs/windows-7.md): Windows 7 has no share sheet (DataTransferManager is
/// Windows 10's WinRT), and a program that links WinRT's functions doesn't start there.
#[cfg(target_vendor = "win7")]
pub fn share_file(_path: &std::path::Path) -> Result<(), String> {
    Err("Windows 7 has no share sheet".into())
}

#[cfg(not(target_vendor = "win7"))]
fn share_on_this_thread(
    path: &std::path::Path,
    said: &std::sync::mpsc::Sender<Result<(), String>>,
) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, KillTimer, MSG, SetTimer, TranslateMessage, WM_CLOSE,
        WM_TIMER,
    };
    com_on_this_thread();
    let Some(window) = ShareAnchor::new(true) else {
        let _ = said.send(Err("no window for the share sheet".into()));
        return;
    };
    let hwnd = window.0;
    // Its first messages handled (shown, activated) before the sheet is asked for.
    // SAFETY: this thread's own queue.
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{PM_REMOVE, PeekMessageW};
        let mut msg: MSG = zeroed();
        let until = std::time::Instant::now() + std::time::Duration::from_millis(200);
        while std::time::Instant::now() < until {
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    let asked = share_prepare(hwnd, path).and_then(|interop| {
        // SAFETY: our window, shown and in front.
        unsafe { interop.ShowShareUIForWindow(windows::Win32::Foundation::HWND(hwnd)) }
    });
    let failed = asked.as_ref().err().map(|e| e.to_string());
    let _ = said.send(asked.map_err(|e| e.to_string()));
    if let Some(e) = failed {
        tracing::warn!("share sheet: {e}");
        return;
    }
    // SAFETY: this thread's own window and message loop; the timer is ours and killed after.
    unsafe {
        let timer = SetTimer(hwnd, 1, SHARE_WAIT_MS, None);
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.hwnd == hwnd && (msg.message == WM_CLOSE || msg.message == WM_TIMER) {
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        KillTimer(hwnd, timer);
    }
    drop(window);
}

/// Everything the share sheet needs for the file at `path` and window `hwnd` but showing it:
/// the file as a `StorageFile`, the window's DataTransferManager (through the desktop interop),
/// and its `DataRequested` handler, which gives the sheet the file and closes the window once
/// the share is done or cancelled. On the window's thread, with COM on it.
#[cfg(not(target_vendor = "win7"))]
fn share_prepare(
    hwnd: HWND,
    path: &std::path::Path,
) -> windows::core::Result<windows::Win32::UI::Shell::IDataTransferManagerInterop> {
    use windows::ApplicationModel::DataTransfer::{
        DataPackage, DataRequestedEventArgs, DataTransferManager, ShareCompletedEventArgs,
    };
    use windows::Foundation::TypedEventHandler;
    use windows::Storage::{IStorageItem, StorageFile};
    use windows::Win32::UI::Shell::IDataTransferManagerInterop;
    use windows::core::{AgileReference, HSTRING, IInspectable, Interface, Ref};
    use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    {
        let file: StorageFile = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
        // The handler may run on another thread: the file reaches it through an agile
        // reference (a StorageFile itself isn't sent between threads).
        let item = AgileReference::new(&file.cast::<IStorageItem>()?)?;
        let title = HSTRING::from(
            path.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        );
        let interop = windows::core::factory::<DataTransferManager, IDataTransferManagerInterop>()?;
        let raw = windows::Win32::Foundation::HWND(hwnd);
        // SAFETY: our window, alive while its thread's loop runs.
        let manager: DataTransferManager = unsafe { interop.GetForWindow(raw)? };
        // The window's handle as a number, for the handlers (on this thread or another).
        let anchor = hwnd as usize;
        let close = move || {
            // SAFETY: a message to our window; harmless once it is gone.
            unsafe { PostMessageW(anchor as HWND, WM_CLOSE, 0, 0) };
        };
        manager.DataRequested(&TypedEventHandler::new(
            move |_: Ref<DataTransferManager>, args: Ref<DataRequestedEventArgs>| {
                let data = args.ok()?.Request()?.Data()?;
                data.Properties()?.SetTitle(&title)?;
                let items: windows_collections::IIterable<IStorageItem> =
                    vec![Some(item.resolve()?)].into();
                data.SetStorageItemsReadOnly(&items)?;
                // Done or cancelled (Windows 11): the window goes. A Windows without these
                // events keeps it until SHARE_WAIT_MS.
                let _ = data.ShareCompleted(&TypedEventHandler::new(
                    move |_: Ref<DataPackage>, _: Ref<ShareCompletedEventArgs>| {
                        close();
                        Ok(())
                    },
                ));
                let _ = data.ShareCanceled(&TypedEventHandler::new(
                    move |_: Ref<DataPackage>, _: Ref<IInspectable>| {
                        close();
                        Ok(())
                    },
                ));
                Ok(())
            },
        ))?;
        Ok(interop)
    }
}

/// The share sheet's window ([`share_file`]): destroyed when dropped.
#[cfg(not(target_vendor = "win7"))]
struct ShareAnchor(HWND);

#[cfg(not(target_vendor = "win7"))]
impl ShareAnchor {
    /// A 1×1 window at the pointer, all but transparent (a window at alpha 0 counts as hidden);
    /// `show`: shown, activated and brought to the front (the tests make one never shown). The
    /// share sheet belongs to the active window, so a tool window or one never activated gets
    /// none.
    fn new(show: bool) -> Option<ShareAnchor> {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, GetCursorPos, GetForegroundWindow, LWA_ALPHA,
            RegisterClassW, SW_SHOW, SetLayeredWindowAttributes, ShowWindow, WNDCLASSW,
            WS_EX_LAYERED, WS_EX_TOPMOST, WS_POPUP,
        };
        let class: Vec<u16> = "MDM share sheet".encode_utf16().chain(Some(0)).collect();
        // SAFETY: a window class of plain defaults, registered once per process (a second
        // registration fails harmlessly); the window is ours, checked before use.
        unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let mut wc: WNDCLASSW = zeroed();
            wc.lpfnWndProc = Some(DefWindowProcW);
            wc.hInstance = module;
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let mut at = POINT { x: 0, y: 0 };
            GetCursorPos(&mut at);
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST,
                class.as_ptr(),
                class.as_ptr(),
                WS_POPUP,
                at.x,
                at.y,
                1,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                module,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return None;
            }
            SetLayeredWindowAttributes(hwnd, 0, 1, LWA_ALPHA);
            if show {
                // Activated with the right the browser's host passed on, or by joining the
                // foreground window's input ([`bring_forward`]).
                ShowWindow(hwnd, SW_SHOW);
                bring_forward(hwnd);
                tracing::info!(
                    "share sheet: its window in front: {}",
                    GetForegroundWindow() == hwnd
                );
            }
            Some(ShareAnchor(hwnd))
        }
    }
}

#[cfg(not(target_vendor = "win7"))]
impl Drop for ShareAnchor {
    fn drop(&mut self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;
        // SAFETY: our window, on the thread that made it.
        unsafe {
            DestroyWindow(self.0);
        }
    }
}

#[cfg(test)]
mod fileclip_tests {
    use std::path::Path;

    /// The block a paste reads the files from: its header, then each path and the list's end.
    #[test]
    fn the_file_list_is_dropfiles() {
        let a = Path::new(r"C:\Downloads\report.pdf");
        let b = Path::new(r"D:\é\b.zip");
        let block = super::drop_files(&[a, b]);
        let header: Vec<u32> = block[..20]
            .chunks(4)
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .collect();
        assert_eq!(header, [20, 0, 0, 0, 1]);
        let units: Vec<u16> = block[20..]
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let text = String::from_utf16(&units).unwrap();
        assert_eq!(text, "C:\\Downloads\\report.pdf\0D:\\é\\b.zip\0\0");
    }

    /// The share sheet's preparation, everything but showing it (nothing appears on the screen):
    /// a downloaded file as a StorageFile from its path, the DataTransferManager of an MDM window
    /// through the desktop interop, and the handler that gives the sheet the file.
    #[test]
    #[cfg(not(target_vendor = "win7"))]
    fn the_share_sheet_is_prepared_for_a_file() {
        super::com_on_this_thread();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("report é.pdf");
        std::fs::write(&file, b"%PDF").unwrap();
        let window = super::ShareAnchor::new(false).expect("a window");
        super::share_prepare(window.0, &file).expect("prepared");
        // A file that isn't there is refused before any sheet.
        assert!(super::share_prepare(window.0, &dir.path().join("gone.pdf")).is_err());
    }

    /// The real clipboard, a private one (`private_clipboard`: the person's is neither read nor
    /// written): the file goes on it as Explorer's Copy puts it, a paste reads it back as a
    /// file, and Preferred DropEffect says copy.
    #[test]
    fn a_file_goes_on_the_clipboard_as_explorer_copies_it() {
        use crate::win32::private_clipboard::in_private_clipboard;
        in_private_clipboard(
            "win32::fileclip_tests::a_file_goes_on_the_clipboard_as_explorer_copies_it",
            |_| {
                use windows_sys::Win32::System::DataExchange::{
                    CloseClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
                };
                use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
                let dir = tempfile::tempdir().unwrap();
                let file = dir.path().join("a file é.zip");
                std::fs::write(&file, b"zip").unwrap();
                super::copy_files(&[&file]).unwrap();
                let back = arboard::Clipboard::new()
                    .unwrap()
                    .get()
                    .file_list()
                    .unwrap();
                assert_eq!(back.len(), 1);
                assert_eq!(
                    std::fs::canonicalize(&back[0]).unwrap(),
                    std::fs::canonicalize(&file).unwrap()
                );
                let name: Vec<u16> = "Preferred DropEffect"
                    .encode_utf16()
                    .chain(Some(0))
                    .collect();
                // SAFETY: the test's own clipboard, opened and closed here; the block read
                // within its size.
                let effect = unsafe {
                    let format = RegisterClipboardFormatW(name.as_ptr());
                    assert!(OpenClipboard(std::ptr::null_mut()) != 0);
                    let mem = GetClipboardData(format);
                    assert!(!mem.is_null(), "no Preferred DropEffect");
                    assert!(GlobalSize(mem) >= 4);
                    let at = GlobalLock(mem).cast::<u32>();
                    let v = at.read_unaligned();
                    GlobalUnlock(mem);
                    CloseClipboard();
                    v
                };
                assert_eq!(effect, 1, "copy, not move");
            },
        );
    }
}

/// The visible top-level windows of other processes whose title names `file` (its name, or its
/// name without the extension), with their titles: the window of a program showing that file.
fn windows_naming(file: &str) -> Vec<(HWND, String)> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{InternalGetWindowText, IsWindowVisible};
    struct Look {
        own: u32,
        names: Vec<String>,
        found: Vec<(HWND, String)>,
    }
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
        // SAFETY: lparam is the &mut Look passed to EnumWindows below, alive for the call.
        let l = unsafe { &mut *(lparam as *mut Look) };
        let mut pid = 0u32;
        // SAFETY: plain queries about any window.
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid == l.own || unsafe { IsWindowVisible(hwnd) } == 0 {
            return 1;
        }
        let mut buf = vec![0u16; 512];
        // SAFETY: writes at most buf.len() units, the NUL included.
        let n = unsafe { InternalGetWindowText(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        let lower = title.to_lowercase();
        if l.names
            .iter()
            .any(|n| !n.is_empty() && lower.contains(n.as_str()))
        {
            l.found.push((hwnd, title));
        }
        1
    }
    let name = file.to_lowercase();
    let stem = std::path::Path::new(&name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut look = Look {
        // SAFETY: takes nothing.
        own: unsafe { GetCurrentProcessId() },
        names: vec![name, stem],
        found: Vec::new(),
    };
    // SAFETY: the callback only reads windows and writes to `look`, alive for the call.
    unsafe { EnumWindows(Some(each), &mut look as *mut Look as LPARAM) };
    look.found
}

/// Bring the window `hwnd` (another program's, or a window of ours that must be active) to the
/// foreground. Windows refuses it to a program in the background unless the right was passed on
/// (the browser's native host passes it to MDM) or the caller shares the foreground window's
/// input: so, when refused, lifted above the others ([`above_others`]) and asked again while
/// joined to the foreground window's thread. Whether it is the foreground window now.
fn bring_forward(hwnd: HWND) -> bool {
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, IsIconic, SW_RESTORE, SetForegroundWindow,
        ShowWindow,
    };
    // SAFETY: plain calls on window handles and thread ids; they fail harmlessly for a window
    // that is gone; the threads' input is joined only for the call and parted after it.
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        if SetForegroundWindow(hwnd) == 0 || GetForegroundWindow() != hwnd {
            above_others(hwnd);
            let front = GetForegroundWindow();
            let theirs = GetWindowThreadProcessId(front, std::ptr::null_mut());
            let mine = GetCurrentThreadId();
            let joined = theirs != 0 && theirs != mine && AttachThreadInput(mine, theirs, 1) != 0;
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
            if joined {
                AttachThreadInput(mine, theirs, 0);
            }
        }
        GetForegroundWindow() == hwnd
    }
}

/// Our window titled `title` brought to the foreground (`dialogs::focus`, #1645): by
/// [`bring_forward`], with no made-up input (winit's way, a Left Alt press and release sent to
/// the whole system, set off other programs' Alt hotkeys). Refused, its taskbar button flashes
/// until it is clicked, as Windows has a program in the background ask for the user's eye. None
/// while there is no such window on the screen yet (ask again in a later frame); else whether it
/// is the foreground window now.
pub fn bring_own_forward(title: &str) -> Option<bool> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FLASHW_TIMERNOFG, FLASHW_TRAY, FLASHWINFO, FlashWindowEx, GetForegroundWindow,
        IsWindowVisible,
    };
    let hwnd = find_own_window(title)?;
    // SAFETY: plain queries about our own window.
    let (visible, foreground) =
        unsafe { (IsWindowVisible(hwnd) != 0, GetForegroundWindow() == hwnd) };
    if !visible {
        return None;
    }
    if foreground || bring_forward(hwnd) {
        return Some(true);
    }
    let flash = FLASHWINFO {
        cbSize: size_of::<FLASHWINFO>() as u32,
        hwnd,
        dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG,
        uCount: 0,
        dwTimeout: 0,
    };
    // SAFETY: a filled structure about our own window, read for the call only.
    unsafe { FlashWindowEx(&flash) };
    Some(false)
}

/// Open the file at `path` with its program and bring the window showing it in front (#1496:
/// from the browser popup's list). `ShellExecuteW` alone hands a file to a program already
/// running (Explorer for a zip, a browser for a PDF, Notepad's open window), which then shows it
/// in a window of its own and doesn't take the foreground: the window came up behind the browser.
/// So the right to come to the front is passed on first (to any process, and to the program
/// started, when one is), and the window whose title names the file, new or retitled, is looked
/// for for a few seconds and brought forward.
pub fn open_file_in_front(path: &std::path::Path) -> Result<(), std::io::Error> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Threading::GetProcessId;
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, SW_SHOWNORMAL};
    com_on_this_thread();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let before: Vec<(HWND, String)> = windows_naming(&name);
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let folder: Option<Vec<u16>> = std::path::absolute(path).ok().and_then(|p| {
        p.parent()
            .map(|d| d.as_os_str().encode_wide().chain(Some(0)).collect())
    });
    pass_foreground();
    // SAFETY: every field admits zero; the strings are NUL-terminated and outlive the call; the
    // process handle, when one comes back, is closed below.
    let mut info: SHELLEXECUTEINFOW = unsafe { zeroed() };
    info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    info.lpFile = wide.as_ptr();
    info.lpDirectory = folder.as_ref().map_or(std::ptr::null(), |f| f.as_ptr());
    info.nShow = SW_SHOWNORMAL;
    // SAFETY: as above.
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    if !info.hProcess.is_null() {
        // SAFETY: the handle ShellExecuteExW gave, closed once used.
        unsafe {
            AllowSetForegroundWindow(GetProcessId(info.hProcess));
            windows_sys::Win32::Foundation::CloseHandle(info.hProcess);
        }
    }
    // The window naming the file: a new one, or one whose title changed to it (a browser's tab).
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(8) {
        std::thread::sleep(std::time::Duration::from_millis(150));
        let now = windows_naming(&name);
        let fresh = now
            .iter()
            .find(|(h, t)| !before.iter().any(|(b, bt)| b == h && bt == t))
            .or(if before.is_empty() { None } else { now.first() });
        if let Some((hwnd, title)) = fresh {
            // A moment for it to finish showing (Explorer paints, then activates).
            std::thread::sleep(std::time::Duration::from_millis(250));
            let front = bring_forward(*hwnd);
            tracing::info!("open: {title:?} brought in front ({front})");
            return Ok(());
        }
    }
    tracing::info!("open: no window named {name:?} came within 8 s");
    Ok(())
}

/// The file calls MDM's program makes, watched (#1292, diskwatch.rs): their entries in the
/// program's import table point at a watch of ours, which hands each call to
/// [`crate::diskwatch::call`] and then makes it. Rust's own file functions (`File::open`,
/// `metadata`, `exists`, `read_dir`, `rename`, `remove_file`, `create_dir`) and every crate built
/// into the program reach the system through these; the system's own libraries (the shell,
/// DirectWrite) have tables of their own, not watched. False when the table couldn't be read.
pub fn watch_disk() -> bool {
    watch::install()
}

mod watch {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
    use windows_sys::core::BOOL;

    /// A path the system was handed (UTF-16, ended by a 0), as text.
    fn text(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        // SAFETY: the caller handed the system a 0-ended string; it is read up to its 0, at
        // most 32 767 units (the longest path Windows takes).
        unsafe {
            let mut n = 0;
            while n < 32_767 && *p.add(n) != 0 {
                n += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
        }
    }

    /// Each watched function: its name in the import table, where the system's own one is
    /// (saved as the table is changed), and our watch.
    macro_rules! watched {
        ($( $name:literal $orig:ident fn $hook:ident($($a:ident: $t:ty),*) -> $r:ty
            => $what:literal, $path:expr; )*) => {
            $(
                static $orig: AtomicUsize = AtomicUsize::new(0);
                unsafe extern "system" fn $hook($($a: $t),*) -> $r {
                    // Never unwinds into the system's caller: a panic in the watch is dropped.
                    let _ = std::panic::catch_unwind(|| {
                        crate::diskwatch::call($what, &|| $path)
                    });
                    // SAFETY: the system's own function, saved from the table before it was
                    // changed (the watch is only in the table once it is saved), called as it
                    // was called.
                    unsafe {
                        let f: unsafe extern "system" fn($($t),*) -> $r =
                            std::mem::transmute($orig.load(Ordering::Acquire));
                        f($($a),*)
                    }
                }
            )*
            /// The watched functions' names, where their own are kept, and their watches.
            fn hooks() -> Vec<(&'static [u8], &'static AtomicUsize, usize)> {
                vec![$(($name, &$orig, $hook as *const () as usize)),*]
            }
        };
    }

    watched! {
        b"CreateFileW" CREATE_FILE fn create_file(name: *const u16, access: u32, share: u32,
            security: *const c_void, disposition: u32, flags: u32, template: HANDLE) -> HANDLE
            => "open", text(name);
        b"FindFirstFileExW" FIND_FIRST fn find_first(name: *const u16, level: i32,
            data: *mut c_void, op: i32, filter: *const c_void, extra: u32) -> HANDLE
            => "list", text(name);
        b"GetFileAttributesW" ATTRIBUTES fn attributes(name: *const u16) -> u32
            => "look at", text(name);
        b"GetFileAttributesExW" ATTRIBUTES_EX fn attributes_ex(name: *const u16, level: i32,
            data: *mut c_void) -> BOOL
            => "look at", text(name);
        b"MoveFileExW" MOVE_FILE fn move_file(from: *const u16, to: *const u16, flags: u32) -> BOOL
            => "rename", format!("{} -> {}", text(from), text(to));
        b"DeleteFileW" DELETE_FILE fn delete_file(name: *const u16) -> BOOL
            => "delete", text(name);
        b"CreateDirectoryW" CREATE_DIR fn create_dir(name: *const u16, security: *const c_void) -> BOOL
            => "make the folder", text(name);
        b"RemoveDirectoryW" REMOVE_DIR fn remove_dir(name: *const u16) -> BOOL
            => "remove the folder", text(name);
    }

    /// Points the program's import table at the watches: every entry of a watched function,
    /// whichever library it is imported from. True when at least one was changed.
    pub fn install() -> bool {
        static DONE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *DONE.get_or_init(patch)
    }

    fn patch() -> bool {
        // SAFETY: the program's own image, mapped by the system: its headers and import table
        // are read where the PE format puts them (each offset checked against the image's
        // size), and a table entry is changed only with its page made writable first, the
        // system's function saved before the watch is written.
        unsafe {
            let base = GetModuleHandleW(std::ptr::null()) as *const u8;
            if base.is_null() {
                return false;
            }
            let u16_at = |off: usize| std::ptr::read_unaligned(base.add(off) as *const u16);
            let u32_at = |off: usize| std::ptr::read_unaligned(base.add(off) as *const u32);
            if u16_at(0) != 0x5A4D {
                return false;
            }
            let nt = u32_at(0x3C) as usize;
            if u32_at(nt) != 0x4550 {
                return false;
            }
            let optional = nt + 4 + 20;
            let size_of_image = u32_at(optional + 56) as usize;
            // The import table's place: data directory 1, after PE32's 96 or PE32+'s 112 bytes.
            let dirs = match u16_at(optional) {
                0x10B => optional + 96,
                0x20B => optional + 112,
                _ => return false,
            };
            let imports = u32_at(dirs + 8) as usize;
            if imports == 0 || imports >= size_of_image {
                return false;
            }
            let ptr = std::mem::size_of::<usize>();
            let ordinal_flag: usize = 1 << (ptr * 8 - 1);
            let hooks = hooks();
            let mut changed = 0;
            let mut d = imports;
            while d + 20 <= size_of_image {
                let (names, dll, slots) = (u32_at(d) as usize, u32_at(d + 12), u32_at(d + 16));
                if dll == 0 && slots == 0 {
                    break;
                }
                d += 20;
                // A table bound without its names (no lookup table) is left alone.
                if names == 0 {
                    continue;
                }
                let mut i = 0;
                loop {
                    let entry = names + i * ptr;
                    if entry + ptr > size_of_image {
                        break;
                    }
                    let name_rva = std::ptr::read_unaligned(base.add(entry) as *const usize);
                    if name_rva == 0 {
                        break;
                    }
                    let slot = base.add(slots as usize + i * ptr) as *mut usize;
                    i += 1;
                    if name_rva & ordinal_flag != 0 || name_rva + 2 >= size_of_image {
                        continue;
                    }
                    let name = std::ffi::CStr::from_ptr(base.add(name_rva + 2).cast());
                    let Some((_, orig, hook)) =
                        hooks.iter().find(|(n, _, _)| *n == name.to_bytes())
                    else {
                        continue;
                    };
                    let mut old = 0;
                    if VirtualProtect(slot as *const c_void, ptr, PAGE_READWRITE, &mut old) == 0 {
                        continue;
                    }
                    // The system's own first: a watch in the table always has it to call.
                    let _ = orig.compare_exchange(0, *slot, Ordering::AcqRel, Ordering::Acquire);
                    std::ptr::write_volatile(slot, *hook);
                    VirtualProtect(slot as *const c_void, ptr, old, &mut old);
                    changed += 1;
                }
            }
            if changed > 0 {
                tracing::info!("disk watch: {changed} entries of the import table watched");
            }
            changed > 0
        }
    }
}

/// Whether this process runs elevated (as an administrator, past Windows' admin prompt).
pub fn elevated() -> bool {
    // SAFETY: no arguments; reads this process's token.
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}

/// Starts `exe` with `arg` elevated (Windows' admin prompt) and waits for it: its exit code,
/// or why it didn't run (the prompt answered No: "cancelled"). `shown`: its windows are shown
/// (Windows Update Standalone Installer's), else hidden (a helper of MDM's own).
pub fn run_elevated(exe: &std::path::Path, arg: &str, shown: bool) -> Result<u32, String> {
    use std::mem::{size_of, zeroed};
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, GetLastError};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, INFINITE, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};
    let wide = |s: &std::ffi::OsStr| -> Vec<u16> { s.encode_wide().chain(Some(0)).collect() };
    let file = wide(exe.as_os_str());
    let verb = wide("runas".as_ref());
    let params = wide(arg.as_ref());
    // SAFETY: every field admits zero; the strings are NUL-terminated and outlive the call;
    // the process handle, when one comes back, is waited on and closed below.
    let mut info: SHELLEXECUTEINFOW = unsafe { zeroed() };
    info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = params.as_ptr();
    info.nShow = if shown { SW_SHOWNORMAL } else { SW_HIDE };
    // SAFETY: as above.
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        // SAFETY: reads this thread's last error.
        let code = unsafe { GetLastError() };
        return Err(if code == ERROR_CANCELLED {
            "cancelled".to_owned()
        } else {
            std::io::Error::from_raw_os_error(code as i32).to_string()
        });
    }
    if info.hProcess.is_null() {
        return Err("no process".to_owned());
    }
    let mut code = 1u32;
    // SAFETY: the handle ShellExecuteExW gave, waited on, read and closed once.
    unsafe {
        WaitForSingleObject(info.hProcess, INFINITE);
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
    }
    Ok(code)
}

/// Whether Windows lacks `AddDllDirectory` (kernel32's): a Windows 7 SP1 without Microsoft's
/// update KB3063858 (or KB2533623, or the SHA-2 update KB4474419, which bring it too). The yt-dlp
/// built for Windows 7 can't start without it (mdm_tools' `winupdate`).
pub fn dll_directories_missing() -> bool {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    let name: Vec<u16> = "kernel32.dll".encode_utf16().chain(Some(0)).collect();
    // SAFETY: a NUL-terminated name; kernel32 is loaded in every process, and its handle isn't
    // released (GetModuleHandleW takes no reference).
    let kernel32 = unsafe { GetModuleHandleW(name.as_ptr()) };
    if kernel32.is_null() {
        return false;
    }
    // SAFETY: a loaded module's handle and a NUL-terminated ANSI name; the address is only
    // compared, never called.
    unsafe { GetProcAddress(kernel32, c"AddDllDirectory".as_ptr().cast()) }.is_none()
}

/// Windows' System32 folder as Windows gives it (GetSystemDirectoryW; System32 for a 32-bit MDM
/// on 64-bit Windows too): never from `%SystemRoot%`, which any program that starts MDM sets.
/// None unless absolute.
pub fn system_folder() -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut buf = vec![0u16; 512];
    loop {
        // SAFETY: a buffer of the length given, which the call writes at most.
        let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if n == 0 {
            return None;
        }
        // Too small: `n` is the length it needs, its NUL included.
        if n >= buf.len() {
            buf.resize(n + 1, 0);
            continue;
        }
        let path = std::path::PathBuf::from(std::ffi::OsString::from_wide(&buf[..n]));
        return path.is_absolute().then_some(path);
    }
}

/// Opens `path` to read it, letting others read it too but nobody write, rename or delete it
/// while it is open: a file checked through this handle stays the file checked (KB3063858's
/// package, until Windows' installer has read it).
pub fn open_held(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
}

/// Whether Windows itself is 64-bit, whatever this program's build (a 32-bit MDM on 64-bit
/// Windows runs under WOW64).
pub fn windows_is_64_bit() -> bool {
    if cfg!(target_pointer_width = "64") {
        return true;
    }
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, IsWow64Process};
    let mut wow64 = 0;
    // SAFETY: the current process's pseudo handle, and a BOOL to write.
    unsafe { IsWow64Process(GetCurrentProcess(), &mut wow64) != 0 && wow64 != 0 }
}

/// Why MDM can't connect (#2545, netcheck.rs): what Windows says about this computer's security
/// programs and its firewall's rules. Every query only reads, except
/// [`netcheck::disable_block_rules`], which the elevated `--firewall-unblock` helper alone calls.
pub mod netcheck {
    use std::path::Path;

    use windows::Win32::Foundation::{VARIANT_FALSE, VARIANT_TRUE};
    use windows::Win32::NetworkManagement::WindowsFirewall::{
        INetFwPolicy2, INetFwRule, NET_FW_ACTION_ALLOW, NET_FW_ACTION_BLOCK,
        NET_FW_IP_PROTOCOL_ANY, NET_FW_IP_PROTOCOL_TCP, NET_FW_IP_PROTOCOL_UDP,
        NET_FW_PROFILE2_ALL, NET_FW_RULE_DIR_IN, NET_FW_RULE_DIR_OUT, NetFwPolicy2, NetFwRule,
    };
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoSetProxyBlanket, CoUninitialize, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
        RPC_C_IMP_LEVEL_IMPERSONATE,
    };
    use windows::Win32::System::Ole::IEnumVARIANT;
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::System::Wmi::{
        IWbemLocator, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
        WbemLocator,
    };
    use windows::core::{BSTR, Interface};

    /// COM on this thread for as long as it lives (a worker's own thread: multithreaded).
    struct Com(bool);

    impl Com {
        fn on() -> Com {
            // SAFETY: plain COM start on this thread; undone in Drop when it succeeded.
            Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: pairs with the successful CoInitializeEx of `on`.
                unsafe { CoUninitialize() };
            }
        }
    }

    /// The antivirus and firewall programs Windows Security Center knows (WMI's
    /// root\SecurityCenter2: AntiVirusProduct, FirewallProduct): each one's name as it registered
    /// it, and whether it registered as a firewall. Empty where Security Center isn't (Windows
    /// Server) or can't be asked. Read-only. On a worker thread: it takes a few hundred ms.
    pub fn security_products() -> Vec<(String, bool)> {
        let _com = Com::on();
        let mut out: Vec<(String, bool)> = Vec::new();
        for (class, firewall) in [("FirewallProduct", true), ("AntiVirusProduct", false)] {
            match query_names(class) {
                Ok(names) => {
                    for name in names {
                        match out.iter_mut().find(|(n, _)| *n == name) {
                            Some(seen) => seen.1 |= firewall,
                            None => out.push((name, firewall)),
                        }
                    }
                }
                Err(e) => tracing::info!("network check: Security Center's {class}: {e}"),
            }
        }
        out
    }

    fn query_names(class: &str) -> windows::core::Result<Vec<String>> {
        // SAFETY: COM calls on interfaces this function holds; every out value is initialized by
        // the call before it is read, and the VARIANT is dropped (cleared) by its own Drop.
        unsafe {
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let server = locator.ConnectServer(
                &BSTR::from("ROOT\\SecurityCenter2"),
                &BSTR::new(),
                &BSTR::new(),
                &BSTR::new(),
                0,
                &BSTR::new(),
                None,
            )?;
            // RPC_C_AUTHN_WINNT (10), RPC_C_AUTHZ_NONE (0): as Microsoft's WMI client samples.
            CoSetProxyBlanket(
                &server,
                10,
                0,
                None,
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )?;
            let rows = server.ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from(format!("SELECT displayName FROM {class}")),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )?;
            let mut names = Vec::new();
            loop {
                let mut row = [None];
                let mut got = 0u32;
                let hr = rows.Next(WBEM_INFINITE, &mut row, &mut got);
                if hr.is_err() || got == 0 {
                    break;
                }
                let Some(row) = row[0].take() else { break };
                let mut value = VARIANT::default();
                if row
                    .Get(windows::core::w!("displayName"), 0, &mut value, None, None)
                    .is_ok()
                    && value.vt() == windows::Win32::System::Variant::VT_BSTR
                {
                    // A string VARIANT: its BSTR, read in place (the VARIANT keeps owning it).
                    let name = value.Anonymous.Anonymous.Anonymous.bstrVal.to_string();
                    let name = name.trim().to_owned();
                    if !name.is_empty() && !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
            Ok(names)
        }
    }

    /// One Windows Firewall rule as [`block_rules`] weighs it.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Rule {
        pub name: String,
        pub enabled: bool,
        pub outbound: bool,
        pub block: bool,
        /// Its program ("" for a rule about every program).
        pub program: String,
    }

    /// Every rule of Windows Firewall (its local policy, the rules Windows Defender Firewall with
    /// Advanced Security lists), read-only, with the rule interfaces kept for
    /// [`disable_block_rules`].
    fn rules() -> windows::core::Result<Vec<(Rule, INetFwRule)>> {
        // SAFETY: COM calls on interfaces held here; each VARIANT from the enumerator is
        // initialized by Next before it is read and cleared by its own Drop.
        unsafe {
            let policy: INetFwPolicy2 =
                CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)?;
            let all = policy.Rules()?;
            let each: IEnumVARIANT = all._NewEnum()?.cast()?;
            let mut out = Vec::new();
            loop {
                let mut item = [VARIANT::default()];
                let mut got = 0u32;
                let hr = each.Next(&mut item, &mut got);
                if hr.is_err() || got == 0 {
                    break;
                }
                let Ok(dispatch) = windows::Win32::System::Com::IDispatch::try_from(&item[0])
                else {
                    continue;
                };
                let Ok(rule) = dispatch.cast::<INetFwRule>() else {
                    continue;
                };
                let seen = Rule {
                    name: rule.Name().map(|b| b.to_string()).unwrap_or_default(),
                    enabled: rule.Enabled().is_ok_and(|e| e.as_bool()),
                    outbound: rule.Direction().is_ok_and(|d| d == NET_FW_RULE_DIR_OUT),
                    block: rule.Action().is_ok_and(|a| a == NET_FW_ACTION_BLOCK),
                    program: rule
                        .ApplicationName()
                        .map(|b| b.to_string())
                        .unwrap_or_default(),
                };
                out.push((seen, rule));
            }
            Ok(out)
        }
    }

    /// The names of the enabled Windows Firewall rules that block `exe`'s outgoing connections
    /// (crate::netcheck::blocks_program). Read-only. On a worker thread.
    pub fn block_rules(exe: &Path) -> Vec<String> {
        let _com = Com::on();
        match rules() {
            Ok(all) => all
                .into_iter()
                .filter(|(r, _)| crate::netcheck::blocks_program(r, exe))
                .map(|(r, _)| r.name)
                .collect(),
            Err(e) => {
                tracing::info!("network check: Windows Firewall's rules: {e}");
                Vec::new()
            }
        }
    }

    /// The elevated `--firewall-unblock` helper's one change: every enabled rule that blocks
    /// `exe`'s (this program's own) outgoing connections is turned off, nothing else; a rule that
    /// isn't such a rule is never touched, whatever asked. Turned off, not deleted: it can be
    /// turned on again in Windows Defender Firewall's Outbound Rules. The rules' names.
    pub fn disable_block_rules(exe: &Path) -> Result<Vec<String>, String> {
        let _com = Com::on();
        let all = rules().map_err(|e| e.to_string())?;
        let mut done = Vec::new();
        for (r, rule) in all {
            if !crate::netcheck::blocks_program(&r, exe) {
                continue;
            }
            // SAFETY: a COM call on the rule interface held here.
            unsafe { rule.SetEnabled(VARIANT_FALSE) }.map_err(|e| e.to_string())?;
            done.push(r.name);
        }
        Ok(done)
    }

    /// MDM's inbound rules (#1663, crate::firewall): an enabled inbound rule that allows `exe`
    /// (this program), named [`crate::win32::REGISTERED_NAME`], and its protocol (6 TCP, 17
    /// UDP, 256 any).
    fn inbound_rules(all: Vec<(Rule, INetFwRule)>, exe: &Path) -> Vec<(Rule, INetFwRule, i32)> {
        all.into_iter()
            .filter(|(r, _)| {
                r.name == crate::win32::REGISTERED_NAME
                    && !r.outbound
                    && !r.block
                    && crate::netcheck::same_program(&r.program, exe)
            })
            .map(|(r, rule)| {
                // SAFETY: a COM call on the rule interface held here.
                let protocol = unsafe { rule.Protocol() }.unwrap_or(0);
                (r, rule, protocol)
            })
            .collect()
    }

    /// Is `r` an enabled inbound rule that blocks `exe`, whatever its name? Windows' own alert makes
    /// them (named after the program's description, "Mister Download Manager" too) when it is
    /// shown for a program that starts listening and isn't allowed, and a block rule wins over
    /// any allow rule.
    fn blocks_inbound(r: &Rule, exe: &Path) -> bool {
        r.enabled && !r.outbound && r.block && crate::netcheck::same_program(&r.program, exe)
    }

    /// Does Windows Firewall let other peers connect to `exe` (#1663): MDM's inbound rules for
    /// it, enabled, cover TCP and UDP, and no enabled inbound rule blocks it. Read-only. On a
    /// worker thread.
    pub fn inbound_allowed(exe: &Path) -> Result<bool, String> {
        let _com = Com::on();
        let all = rules().map_err(|e| e.to_string())?;
        let blocked = all.iter().any(|(r, _)| blocks_inbound(r, exe));
        let ours = inbound_rules(all, exe);
        let covers = |p: i32| {
            ours.iter()
                .any(|(r, _, q)| r.enabled && (*q == p || *q == NET_FW_IP_PROTOCOL_ANY.0))
        };
        Ok(!blocked && covers(NET_FW_IP_PROTOCOL_TCP.0) && covers(NET_FW_IP_PROTOCOL_UDP.0))
    }

    /// The elevated `--firewall-allow` helper's change (#1663): two inbound rules that allow
    /// `exe` (this program's own file), TCP and UDP, on every network (domain, private, public),
    /// named "Mister Download Manager"; this program's earlier ones are replaced. The inbound
    /// rules that block `exe` (Windows' own alert makes them, see [`blocks_inbound`]) are turned
    /// off, not deleted: they stay listed, as #2545's Unblock leaves outbound ones. Nothing else
    /// is touched.
    pub fn allow_inbound(exe: &Path) -> Result<(), String> {
        let _com = Com::on();
        remove_ours(exe)?;
        let e = |e: windows::core::Error| e.to_string();
        for (r, rule) in rules()
            .map_err(e)?
            .into_iter()
            .filter(|(r, _)| blocks_inbound(r, exe))
        {
            // SAFETY: a COM call on the rule interface held here.
            unsafe { rule.SetEnabled(VARIANT_FALSE) }.map_err(e)?;
            tracing::info!("firewall: turned off the inbound block rule {:?}", r.name);
        }
        // SAFETY: COM calls on interfaces made and held here; the BSTRs live through each call.
        unsafe {
            let policy: INetFwPolicy2 =
                CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER).map_err(e)?;
            let all = policy.Rules().map_err(e)?;
            for protocol in [NET_FW_IP_PROTOCOL_TCP, NET_FW_IP_PROTOCOL_UDP] {
                let rule: INetFwRule =
                    CoCreateInstance(&NetFwRule, None, CLSCTX_INPROC_SERVER).map_err(e)?;
                rule.SetName(&BSTR::from(crate::win32::REGISTERED_NAME))
                    .map_err(e)?;
                rule.SetDescription(&BSTR::from(
                    "Lets other peers connect to Mister Download Manager for torrents.",
                ))
                .map_err(e)?;
                rule.SetApplicationName(&BSTR::from(exe.display().to_string()))
                    .map_err(e)?;
                rule.SetProtocol(protocol.0).map_err(e)?;
                rule.SetDirection(NET_FW_RULE_DIR_IN).map_err(e)?;
                rule.SetAction(NET_FW_ACTION_ALLOW).map_err(e)?;
                rule.SetProfiles(NET_FW_PROFILE2_ALL.0).map_err(e)?;
                rule.SetEnabled(VARIANT_TRUE).map_err(e)?;
                all.Add(&rule).map_err(e)?;
            }
        }
        Ok(())
    }

    /// `--firewall-remove` (#1663): MDM's inbound rules for `exe` go, another copy's (another
    /// path) and every other rule stay. How many went; none there: nothing asked of Windows.
    pub fn remove_inbound(exe: &Path) -> Result<usize, String> {
        let _com = Com::on();
        remove_ours(exe)
    }

    /// Removes MDM's inbound rules for `exe`, each by a name of its own given just before (the
    /// rules' list removes by name, and other copies' rules share theirs).
    fn remove_ours(exe: &Path) -> Result<usize, String> {
        let e = |e: windows::core::Error| e.to_string();
        let ours = inbound_rules(rules().map_err(e)?, exe);
        if ours.is_empty() {
            return Ok(0);
        }
        // SAFETY: COM calls on interfaces made and held here; the BSTRs live through each call.
        unsafe {
            let policy: INetFwPolicy2 =
                CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER).map_err(e)?;
            let all = policy.Rules().map_err(e)?;
            for (k, (_, rule, _)) in ours.iter().enumerate() {
                let alone = BSTR::from(format!(
                    "{} (removing {} {k})",
                    crate::win32::REGISTERED_NAME,
                    std::process::id()
                ));
                rule.SetName(&alone).map_err(e)?;
                all.Remove(&alone).map_err(e)?;
            }
        }
        Ok(ours.len())
    }

    /// Opens Windows' "Allow an app through Windows Firewall" page (Control Panel's Windows
    /// Defender Firewall, its Allowed apps page).
    pub fn open_allowed_apps() {
        let system = std::env::var_os("SystemRoot")
            .map(|r| Path::new(&r).join("System32").join("control.exe"))
            .unwrap_or_else(|| "control.exe".into());
        if let Err(e) = std::process::Command::new(system)
            .args([
                "/name",
                "Microsoft.WindowsFirewall",
                "/page",
                "pageConfigureApps",
            ])
            .spawn()
        {
            tracing::warn!("network check: Windows Firewall's allowed apps didn't open: {e}");
        }
    }
}

/// The internet connection as Windows describes it (#2577, `crate::metered`): metered unless
/// its cost is unrestricted (a fixed or a variable data plan, an unknown cost, roaming, over its
/// data limit), and its profile's name (a Wi-Fi's, "Ethernet 2"). None without a connection to
/// the internet.
#[cfg(not(target_vendor = "win7"))]
pub fn network_state() -> Option<crate::metered::NetState> {
    use windows::Networking::Connectivity::{NetworkCostType, NetworkInformation};
    let profile = NetworkInformation::GetInternetConnectionProfile().ok()?;
    let cost = profile.GetConnectionCost().ok()?;
    let metered = cost.NetworkCostType().ok()? != NetworkCostType::Unrestricted
        || cost.Roaming().unwrap_or(false)
        || cost.OverDataLimit().unwrap_or(false);
    let network = profile
        .ProfileName()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    Some(crate::metered::NetState { metered, network })
}

/// Windows 7's build (docs/windows-7.md): Windows 7 tells programs nothing about a metered
/// connection (NetworkInformation is Windows 8's WinRT, which a Windows 7 program can't link), so
/// none is known.
#[cfg(target_vendor = "win7")]
pub fn network_state() -> Option<crate::metered::NetState> {
    None
}

/// Run `start` (a helper's start, `mdm_tools::proc::set_quiet_start`) with Windows' critical error
/// dialogs off, as the program it starts takes this process' error mode. Put back after: a program
/// the user opens from MDM keeps Windows' own message about a missing DLL.
pub fn without_error_dialogs(start: &mut dyn FnMut()) {
    use windows_sys::Win32::System::Diagnostics::Debug::{
        GetErrorMode, SEM_FAILCRITICALERRORS, SetErrorMode,
    };
    // SAFETY: both calls take and give plain flags of this process.
    let before = unsafe { GetErrorMode() };
    // SAFETY: as above.
    unsafe { SetErrorMode(before | SEM_FAILCRITICALERRORS) };
    start();
    // SAFETY: as above.
    unsafe { SetErrorMode(before) };
}

#[cfg(test)]
mod error_dialog_tests {
    use windows_sys::Win32::System::Diagnostics::Debug::{
        GetErrorMode, SEM_FAILCRITICALERRORS, SetErrorMode,
    };

    const SAY: &str = "MDM_TEST_SAY_ERROR_MODE";
    const ALONE: &str = "MDM_TEST_ERROR_MODE_ALONE";

    /// The helper of the test below: this test program again, saying the mode it was given.
    #[test]
    fn says_its_error_mode() {
        if std::env::var_os(SAY).is_some() {
            // SAFETY: gives plain flags.
            println!("error mode {}.", unsafe { GetErrorMode() });
        }
    }

    /// A helper is started with Windows' error dialogs off, and MDM's own mode is as it was. In a
    /// process of its own: the mode is the whole process', and other tests start helpers too.
    #[test]
    fn a_helper_that_cannot_start_shows_no_dialog() {
        use std::io::Read;
        if std::env::var_os(ALONE).is_none() {
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "win32::error_dialog_tests::a_helper_that_cannot_start_shows_no_dialog",
                    "--nocapture",
                ])
                .env(ALONE, "1")
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(
                out.status.success() && said.contains("1 passed"),
                "{said}{}",
                String::from_utf8_lossy(&out.stderr)
            );
            return;
        }
        // A shell (Git's) may have started the tests with the dialogs off already.
        // SAFETY: plain flags.
        unsafe { SetErrorMode(0) };
        mdm_tools::proc::set_quiet_start(super::without_error_dialogs);
        let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
        cmd.args([
            "--exact",
            "win32::error_dialog_tests::says_its_error_mode",
            "--nocapture",
        ])
        .env(SAY, "1");
        let mut helper = mdm_tools::proc::spawn(cmd, "the test").unwrap();
        let mut said = String::new();
        let mut out = helper.child.stdout.take().unwrap();
        out.read_to_string(&mut said).unwrap();
        let mode: u32 = said
            .split_once("error mode ")
            .and_then(|(_, rest)| rest.split_once('.'))
            .and_then(|(mode, _)| mode.parse().ok())
            .unwrap_or_else(|| panic!("no mode in {said:?}"));
        assert_eq!(mode & SEM_FAILCRITICALERRORS, SEM_FAILCRITICALERRORS);
        // SAFETY: gives plain flags.
        assert_eq!(unsafe { GetErrorMode() }, 0, "MDM's own mode is put back");
    }
}
