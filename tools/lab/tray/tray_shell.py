#!/usr/bin/env python3
"""MDM's notification-area icon against a stand-in for Windows' shell, with no real icon added.

A desktop of its own (CreateDesktop: never shown, and Explorer isn't on it) gets a window of the
taskbar's class, `Shell_TrayWnd`. Windows' own Shell_NotifyIcon and Shell_NotifyIconGetRect look
for that window on the caller's desktop and send it their questions (WM_COPYDATA), so the real
MDM, its real tray library and the real shell32 talk to this program, which can be slow, refuse
the icon, take it later, come late or start again. How long the window's thread is held meanwhile
is how long it takes to do what it is asked by a posted message or a second start (a message sent
to it would be answered from inside its own wait for the shell).

    python tools/lab/tray/tray_shell.py <misterdownloadmanager.exe> <empty folder> [case ...]

Cases: slow, silent, refuse, login, late, restart, menu (default: all). MDM runs off the screens with a
data folder of its own inside <empty folder>. Windows only.
"""

import ctypes
import json
import os
import subprocess
import sys
import threading
import time
from ctypes import wintypes as w
from pathlib import Path

DESKTOP = f"mdm-tray-{os.getpid()}"
TASKBAR = "Shell_TrayWnd"
NIM = {0: "add", 1: "modify", 2: "delete", 3: "focus", 4: "version"}
WM_CLOSE, WM_COPYDATA, WM_COMMAND = 0x10, 0x4A, 0x111
FIRST_ENTRY = 1000  # muda numbers its entries from here

user32 = ctypes.WinDLL("user32", use_last_error=True)
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
LRESULT = ctypes.c_ssize_t
WNDPROC = ctypes.WINFUNCTYPE(LRESULT, w.HWND, w.UINT, w.WPARAM, w.LPARAM)
ENUM = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)


class WNDCLASS(ctypes.Structure):
    _fields_ = [("style", w.UINT), ("proc", WNDPROC), ("cls", ctypes.c_int), ("wnd", ctypes.c_int),
                ("instance", w.HINSTANCE), ("icon", w.HANDLE), ("cursor", w.HANDLE),
                ("brush", w.HANDLE), ("menu", w.LPCWSTR), ("name", w.LPCWSTR)]


class COPYDATA(ctypes.Structure):
    _fields_ = [("kind", ctypes.c_size_t), ("size", w.DWORD), ("data", ctypes.c_void_p)]


class STARTUPINFO(ctypes.Structure):
    _fields_ = [("cb", w.DWORD), ("r1", w.LPWSTR), ("desktop", w.LPWSTR), ("title", w.LPWSTR),
                ("x", w.DWORD), ("y", w.DWORD), ("xs", w.DWORD), ("ys", w.DWORD), ("xc", w.DWORD),
                ("yc", w.DWORD), ("fill", w.DWORD), ("flags", w.DWORD), ("show", w.WORD),
                ("r2", w.WORD), ("r3", ctypes.c_void_p), ("i", w.HANDLE), ("o", w.HANDLE),
                ("e", w.HANDLE)]


class PROCESSINFO(ctypes.Structure):
    _fields_ = [("process", w.HANDLE), ("thread", w.HANDLE), ("pid", w.DWORD), ("tid", w.DWORD)]


def declare(f, result, *args):
    f.restype, f.argtypes = result, args
    return f


DefWindowProc = declare(user32.DefWindowProcW, LRESULT, w.HWND, w.UINT, w.WPARAM, w.LPARAM)
CreateWindowEx = declare(user32.CreateWindowExW, w.HWND, w.DWORD, w.LPCWSTR, w.LPCWSTR, w.DWORD,
                         ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, w.HWND, w.HANDLE,
                         w.HINSTANCE, ctypes.c_void_p)
FindWindow = declare(user32.FindWindowW, w.HWND, w.LPCWSTR, w.LPCWSTR)
PostMessage = declare(user32.PostMessageW, w.BOOL, w.HWND, w.UINT, w.WPARAM, w.LPARAM)
GetWindowThreadProcessId = declare(user32.GetWindowThreadProcessId, w.DWORD, w.HWND,
                                   ctypes.POINTER(w.DWORD))
CreateDesktop = declare(user32.CreateDesktopW, w.HANDLE, w.LPCWSTR, ctypes.c_void_p,
                        ctypes.c_void_p, w.DWORD, w.DWORD, ctypes.c_void_p)
for f in ("IsWindowVisible", "IsIconic", "IsWindow", "IsHungAppWindow"):
    declare(getattr(user32, f), w.BOOL, w.HWND)
declare(user32.EnumWindows, w.BOOL, ENUM, w.LPARAM)
declare(user32.GetForegroundWindow, w.HWND)


def text_of(f, hwnd):
    buf = ctypes.create_unicode_buffer(256)
    f(w.HWND(hwnd), buf, 256)
    return buf.value


def windows(pid):
    """The desktop's top-level windows of program `pid`: (hwnd, class, title)."""
    found = []

    def each(hwnd, _):
        owner = w.DWORD()
        GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid:
            found.append((hwnd, text_of(user32.GetClassNameW, hwnd),
                          text_of(user32.GetWindowTextW, hwnd)))
        return True

    user32.EnumWindows(ENUM(each), 0)
    return found


class Shell:
    """The taskbar's window, on a thread of its own: it keeps the icons it takes."""

    def __init__(self):
        self.accept, self.slow, self.adding = True, 0.0, False
        self.going = threading.Event()  # cleared: it answers nothing, as a paused Explorer
        self.going.set()
        self.icons, self.calls = set(), []  # calls: (start, end, what, id, answer)
        self.hwnd = None
        self.proc = WNDPROC(self.answer)
        cls = WNDCLASS(proc=self.proc, name=TASKBAR)
        cls.instance = kernel32.GetModuleHandleW(None)
        if not user32.RegisterClassW(ctypes.byref(cls)):
            sys.exit(f"no {TASKBAR} class: {ctypes.get_last_error()}")

    def start(self):
        """The taskbar comes, and says so as Explorer does."""
        up = threading.Event()
        threading.Thread(target=self.run, args=(up,), daemon=True).start()
        up.wait(10)
        created = user32.RegisterWindowMessageW("TaskbarCreated")
        everyone = []
        user32.EnumWindows(ENUM(lambda h, _: everyone.append(h) or True), 0)
        for hwnd in everyone:
            PostMessage(hwnd, created, 0, 0)

    def run(self, up):
        self.hwnd = CreateWindowEx(0x80, TASKBAR, None, 0x80000000, 0, 0, 10, 10, None, None, None, None)
        up.set()
        msg = w.MSG()
        while user32.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
            user32.DispatchMessageW(ctypes.byref(msg))

    def stop(self):
        """The taskbar goes, its icons with it."""
        PostMessage(self.hwnd, WM_CLOSE, 0, 0)
        while user32.IsWindow(self.hwnd):
            time.sleep(0.02)
        self.icons.clear()

    def answer(self, hwnd, msg, wp, lp):
        self.going.wait()
        if msg == 0x2:
            user32.PostQuitMessage(0)
            return 0
        if msg != WM_COPYDATA:
            return DefWindowProc(hwnd, msg, wp, lp)
        sent = ctypes.cast(lp, ctypes.POINTER(COPYDATA)).contents
        raw = ctypes.string_at(sent.data, sent.size)
        word = lambda at: int.from_bytes(raw[at:at + 4], "little")
        began = time.perf_counter()
        if sent.kind == 1:  # Shell_NotifyIcon: signature, NIM_*, NOTIFYICONDATA (32-bit handles)
            what, icon = NIM.get(word(4), word(4)), (word(12), word(16))
            if what == "add":
                self.adding = True
                time.sleep(self.slow)
                self.adding = False
                ok = self.accept and icon not in self.icons
                self.icons |= {icon} if ok else set()
            else:
                ok = icon in self.icons
                if what == "delete":
                    self.icons.discard(icon)
            self.calls.append((began, time.perf_counter(), what, icon[1], ok))
            return int(ok)
        if sent.kind == 3:  # Shell_NotifyIconGetRect: signature, 1 place / 2 size, ..., hWnd, uID
            icon = (word(16), word(20))
            held = icon in self.icons or any(i[0] in (word(12), word(16), word(20)) for i in self.icons)
            return (24 << 16 | 24) if held else 0
        return 0

    def adds(self):
        return [c for c in self.calls if c[2] == "add"]


class App:
    """The real MDM, off the screens, on this desktop (it starts on its parent's)."""

    def __init__(self, exe, folder, *args, settings=()):
        self.exe, self.data = exe, folder / "data"
        self.data.mkdir(parents=True)
        (folder / "temp").mkdir()
        self.env = dict(os.environ, MDM_DATA_DIR=str(self.data), MDM_OFFSCREEN="1",
                        MDM_TEST_TRAY="1", MDM_TEST_HOLD="1", TEMP=str(folder / "temp"), TMP=str(folder / "temp"),
                        MDM_TEST_RUN_VALUE=f"MdmTrayShell{os.getpid()}")
        chosen = {"update_check": False, "helpers_asked": True, "language_asked": True,
                  "extension_never_ask": True, "language": "en", "close_to_tray": True,
                  "minimize_to_tray": True, "tray_panel": True, "torrent_dht": False,
                  "torrent_lsd": False, "torrent_upnp": False, "torrent_incoming": False,
                  **dict(settings)}
        (self.data / "downloads.json").write_text(json.dumps(
            {"next_id": 1, "items": [], "version": 2, "settings": chosen}), encoding="utf-8")
        self.began = time.perf_counter()
        self.process = subprocess.Popen([exe, *args], env=self.env)
        self.main, self.hung, self.watching = None, 0.0, True
        threading.Thread(target=self.watch, daemon=True).start()

    def watch(self):
        """Find the main window, and add up how long Windows calls it "Not responding" (it says so
        once a window took no message for 5 s)."""
        last = time.perf_counter()
        while self.watching:
            if not self.main:
                self.main = next((h for h, _, title in windows(self.process.pid)
                                  if title.startswith("Mister Download Manager ")), None)
            now = time.perf_counter()
            if self.main and user32.IsHungAppWindow(self.main):
                self.hung += now - last
            last = now
            time.sleep(0.01)

    def until(self, place, seconds):
        """How long the main window takes to be `place`, in ms (None: it didn't in time)."""
        since = time.perf_counter()
        return round(1000 * (time.perf_counter() - since)) if self.wait(
            lambda: self.place() == place, seconds) else None

    def log(self):
        return "".join(p.read_text("utf-8", "replace") for p in sorted((self.data / "logs").glob("*")))

    def wait(self, what, seconds):
        until = time.perf_counter() + seconds
        while time.perf_counter() < until:
            if what():
                return True
            if self.process.poll() is not None:
                raise SystemExit(f"MDM ended ({self.process.returncode}):\n{self.log()}")
            time.sleep(0.01)
        return False

    def place(self):
        """Where the main window is."""
        if not self.main or not user32.IsWindowVisible(self.main):
            return "hidden"
        return "minimized" if user32.IsIconic(self.main) else "shown"

    def tray_window(self):
        return next((h for h, cls, _ in windows(self.process.pid) if cls == "tray_icon_app"), None)

    def close(self):
        PostMessage(self.main, WM_CLOSE, 0, 0)

    def quit(self):
        self.watching = False
        subprocess.run([self.exe, "/exit"], env=self.env, timeout=60)
        try:
            self.process.wait(30)
        except subprocess.TimeoutExpired:
            self.process.kill()
            return "killed"
        return "quit"


FAILED = []


def check(name, ok, value):
    print(f"  {'ok  ' if ok else 'FAIL'} {name}: {value}", flush=True)
    if not ok:
        FAILED.append(name)


def drawn(app):
    app.wait(lambda: "first frame drawn" in app.log() and app.main, 90)


def show_log(app):
    for line in app.log().splitlines():
        if any(k in line for k in ("tray", "notification area", "started with", "close:", "taskbar")):
            print("    |", line[:200], flush=True)


def case_slow(exe, folder):
    """#3183: Explorer takes 8 s to take the icon; the window is closed 1 s into that."""
    shell = Shell()
    shell.slow = 8.0
    shell.start()
    app = App(exe, folder)
    app.wait(lambda: shell.adding, 90)
    time.sleep(1)
    app.close()
    since = time.perf_counter()
    app.wait(lambda: "close: " in app.log(), 20)
    took = 1000 * (time.perf_counter() - since)
    check("the close was taken in under 2 s", took < 2000, f"{took:.0f} ms")
    app.wait(lambda: "held by the shell true" in app.log(), 20)
    check("never Not responding", app.hung == 0, f"{app.hung:.1f} s")
    check("the shell has the icon", bool(shell.icons), f"asked {len(shell.adds())} times")
    time.sleep(3)
    check("still in the notification area", app.place() == "hidden", app.place())
    return shell, app


def case_silent(exe, folder):
    """Explorer answers nothing at all for 30 s, as when it is paused; MDM's window is used."""
    shell = Shell()
    shell.start()
    app = App(exe, folder)
    drawn(app)
    app.wait(lambda: "held by the shell true" in app.log(), 20)
    shell.going.clear()
    silent, took = time.perf_counter(), []
    while time.perf_counter() - silent < 30:
        closes = app.log().count("close: ")
        since = time.perf_counter()
        app.close()
        app.wait(lambda: app.log().count("close: ") > closes, 20)
        took.append(round(1000 * (time.perf_counter() - since)))
        subprocess.run([exe], env=app.env, timeout=60)
        shown = app.until("shown", 20)
        took.append(20000 if shown is None else shown)
        time.sleep(1.5)
    check("each close and second start was taken in under 2 s", max(took) < 2000, f"{took} ms")
    check("never Not responding", app.hung == 0, f"{app.hung:.1f} s")
    shell.going.set()
    time.sleep(3)
    app.close()
    app.wait(lambda: app.place() == "hidden", 20)
    check("Explorer goes on: closed to the notification area", app.place() == "hidden", app.place())
    return shell, app


def case_refuse(exe, folder):
    """#3409: the shell refuses the icon, and takes it later, never started again."""
    shell = Shell()
    shell.accept = False
    shell.start()
    app = App(exe, folder)
    drawn(app)
    app.wait(lambda: "held by the shell false" in app.log(), 30)
    app.close()
    app.wait(lambda: app.place() == "minimized", 10)
    check("closed while refused", app.place() == "minimized", app.place())
    time.sleep(12)
    refused = len(shell.adds())
    check("asked again while refused", refused >= 2, f"{refused} asks in {time.perf_counter() - app.began:.0f} s")
    shell.accept = True
    came = app.wait(lambda: shell.icons, 70)
    check("the icon came by itself", came, f"{len(shell.adds())} asks")
    app.wait(lambda: app.place() == "hidden", 15)
    check("then the closed window", app.place() == "hidden", app.place())
    subprocess.run([exe], env=app.env, timeout=60)
    app.wait(lambda: app.place() == "shown", 15)
    check("a second start shows it", app.place() == "shown", app.place())
    return shell, app


def case_login(exe, folder):
    """#765, #3409: a start with Windows while the shell refuses the icon for 45 s."""
    shell = Shell()
    shell.accept = False
    shell.start()
    app = App(exe, folder, "/startup")
    drawn(app)
    places, until = [], time.perf_counter() + 45
    while time.perf_counter() < until:
        now = app.place()
        if not places or places[-1][1] != now:
            places.append((round(time.perf_counter() - app.began, 1), now))
        time.sleep(0.02)
    check("never open in front", "shown" not in [p for _, p in places], places)
    shell.accept = True
    app.wait(lambda: shell.icons, 70)
    app.wait(lambda: app.place() == "hidden", 15)
    check("in the notification area once the icon is there", app.place() == "hidden", app.place())
    return shell, app


def case_late(exe, folder):
    """A start with Windows before Explorer: no taskbar for 12 s."""
    shell = Shell()
    app = App(exe, folder, "/startup")
    drawn(app)
    time.sleep(12)
    check("hidden with no taskbar yet", app.place() == "hidden", app.place())
    shell.start()
    came = app.wait(lambda: shell.icons, 20)
    check("the icon came with the taskbar", came, f"{len(shell.adds())} asks")
    time.sleep(25)
    check("still hidden, 35 s after the start", app.place() == "hidden", app.place())
    return shell, app


def case_restart(exe, folder):
    """Explorer ends and starts again while MDM waits in the notification area."""
    shell = Shell()
    shell.start()
    app = App(exe, folder, "/startup")
    drawn(app)
    app.wait(lambda: "held by the shell true" in app.log(), 20)
    shell.stop()
    time.sleep(5)
    shell.slow = 8.0
    shell.start()
    app.wait(lambda: shell.adding, 40)
    subprocess.run([exe], env=app.env, timeout=60)
    took = app.until("shown", 30)
    check("a second start shows it meanwhile in under 2 s", took is not None and took < 2000, f"{took} ms")
    app.wait(lambda: shell.icons, 40)
    check("the icon came back", bool(shell.icons), sorted(i for _, i in shell.icons))
    check("never Not responding", app.hung == 0, f"{app.hung:.1f} s")
    return shell, app


def case_menu(exe, folder):
    """The icon menu's first entry, Open Mister Download Manager, shows the window.

    Its command is sent as the menu sends it. The menu itself and clicks on the icon need the
    pointer, which a desktop that isn't on the screen has none of: they are tried by hand.
    """
    shell = Shell()
    shell.start()
    app = App(exe, folder, "/startup")
    drawn(app)
    app.wait(lambda: "in the notification area" in app.log(), 20)
    PostMessage(app.tray_window(), WM_COMMAND, FIRST_ENTRY, 0)
    took = app.until("shown", 15)
    check("the window shows", took is not None, f"{took} ms")
    return shell, app


CASES = {name[5:]: f for name, f in list(globals().items()) if name.startswith("case_")}


def on_the_desktop(exe, folder, names):
    # The guard: on this desktop there is no taskbar but the stand-in, so no icon reaches the
    # user's own.
    if FindWindow(TASKBAR, None):
        sys.exit("a taskbar is on this desktop already: nothing started")
    for name in names:
        print(f"{name}: {CASES[name].__doc__.splitlines()[0]}", flush=True)
        shell, app = CASES[name](exe, folder / name)
        ended = app.quit()
        show_log(app)
        check("MDM quit", ended == "quit", ended)
        check("no icon left behind", not shell.icons, sorted(i for _, i in shell.icons))
        if shell.hwnd and user32.IsWindow(shell.hwnd):
            shell.stop()
        user32.UnregisterClassW(TASKBAR, kernel32.GetModuleHandleW(None))
    print("FAILED: " + ", ".join(FAILED) if FAILED else "all passed", flush=True)
    return bool(FAILED)


def main():
    if sys.argv[1:2] == ["--inside"]:
        return on_the_desktop(sys.argv[2], Path(sys.argv[3]), sys.argv[4:])
    if len(sys.argv) < 3 or any(n not in CASES for n in sys.argv[3:]):
        sys.exit(__doc__)
    exe, folder = str(Path(sys.argv[1]).resolve()), Path(sys.argv[2]).resolve()
    names = sys.argv[3:] or list(CASES)
    folder.mkdir(parents=True, exist_ok=True)
    desktop = CreateDesktop(DESKTOP, None, None, 0, 0x10000000, None)
    if not desktop:
        sys.exit(f"no desktop: {ctypes.get_last_error()}")
    out = folder / f"result-{os.getpid()}.txt"
    line = subprocess.list2cmdline([sys.executable, "-I", "-u", __file__, "--inside", exe, str(folder), *names])
    line = f'cmd /d /s /c "{line} > {subprocess.list2cmdline([str(out)])} 2>&1"'
    start = STARTUPINFO(cb=ctypes.sizeof(STARTUPINFO), desktop=f"WinSta0\\{DESKTOP}")
    made = PROCESSINFO()
    if not kernel32.CreateProcessW(None, ctypes.create_unicode_buffer(line), None, None, False,
                                   0x08000000, None, None, ctypes.byref(start), ctypes.byref(made)):
        sys.exit(f"not started: {ctypes.get_last_error()}")
    kernel32.WaitForSingleObject(w.HANDLE(made.process), 0xFFFFFFFF)
    code = w.DWORD()
    kernel32.GetExitCodeProcess(w.HANDLE(made.process), ctypes.byref(code))
    print(out.read_text("utf-8", "replace"))
    return code.value


if __name__ == "__main__":
    sys.exit(main())
