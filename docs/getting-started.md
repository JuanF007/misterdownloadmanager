# Getting started

[← Back to docs index](README.md)

MDM runs on Windows 10 and Windows 11 (x64, ARM64 and 32-bit), and on 64-bit Linux (x86-64 and
ARM64): see [On Linux](#on-linux). Builds for macOS are new: see
[On a Mac](#on-a-mac).

## Choose a download

Every version is on the [Releases](https://github.com/anefzaoui/misterdownloadmanager/releases) page. For Windows there are three files:

| File | What it is |
|---|---|
| `MisterDownloadManager-<version>-setup.exe` | The installer. Pick this one unless you have a reason not to. It can set up browser integration and open `.torrent` files and magnet links with MDM. |
| `MisterDownloadManager-<version>-portable.zip` | A portable copy. The download list and settings stay in a `data` folder next to the program, and nothing is written to the registry. Browser integration needs the installer. See [Portable mode](portable.md). |
| `MisterDownloadManager-<version>-x64.zip` | The same programs without an installer. It keeps its data in `%APPDATA%\misterdownloadmanager`, like an installed copy. |

These three are for 64-bit Windows on an Intel or AMD processor (x64), the usual PC. From
version 0.6.0, each comes for two more kinds of PC too, with the processor in its name:

| Files | For |
|---|---|
| `...-setup-arm64.exe`, `...-portable-arm64.zip`, `...-arm64.zip` | **Windows on ARM** (PCs with a Snapdragon or another ARM processor). On Windows 11 the x64 files run there too, translated by Windows, more slowly. The ARM64 setup installed over the x64 one replaces it; your list and settings stay, as they are kept in your profile, not with the program. |
| `...-setup-x86.exe`, `...-portable-x86.zip`, `...-x86.zip` | **32-bit Windows 10.** Not sure which you have? **Settings → System → About → System type** says it. MDM's own ffmpeg comes with it there too, as on 64-bit Windows ([Video](video.md#yt-dlp-and-ffmpeg)). |
| `...-setup-win7-x64.exe`, `...-setup-win7-x86.exe` and their zips | **Windows 7 SP1**, 64-bit and 32-bit, from version 0.6.0 (none in 0.5.2): a build of its own, tried on Windows 7 virtual machines, not yet on a real Windows 7 PC. See [Windows 7](windows-7.md) for what it needs and what differs there. |

**Help → Check for updates** updates each copy to the files for its own processor.

As its last step, the setup checks that MDM can run on this PC. If a Microsoft component MDM needs
is missing (the Visual C++ Redistributable), it says so and offers to download it from Microsoft
and install it, then checks again; you can also go on without it. If MDM can't find a way to draw
its windows (a graphics driver missing or too old), the setup explains what to do. See
[The setup or MDM won't start](troubleshooting.md#the-setup-or-mdm-wont-start).

### With WinGet

MDM is also in [WinGet](https://learn.microsoft.com/windows/package-manager/winget/), Windows' package manager. In a terminal, the first line installs MDM and the second updates it to the latest version:

```
winget install AhmedNefzaoui.MisterDownloadManager
winget upgrade AhmedNefzaoui.MisterDownloadManager
```

WinGet downloads the setup and installs MDM without the setup's questions.

### On Linux

Step by step for your distribution, with connecting your browser: [Install MDM on Linux](linux.md) ([Ubuntu, Mint and Debian](linux-ubuntu-debian.md), [Fedora and openSUSE](linux-fedora-opensuse.md), [Arch](linux-arch.md), [the AppImage](linux-appimage.md)).

MDM runs on 64-bit Linux with a desktop session. It is tested on Ubuntu 24.04, Debian 12 and
Fedora, with GNOME, KDE Plasma, Xfce and Cinnamon, on X11 and in Wayland sessions. Pick one
of these files (up to version 0.2.4, their names end in `-experimental`, as in
`...-linux-x86_64-experimental.deb`). From version 0.6.0, each also comes for 64-bit
ARM computers, with `arm64` in place of `x86_64` (`...-linux-arm64.deb`); they are built and
tested on GitHub's ARM machines. On ARM, MDM doesn't download gallery-dl itself (its author
builds none for it): install it with your system's packages or pip.

| File | What it is |
|---|---|
| `...-linux-x86_64.deb` | For Ubuntu, Debian, Mint and Pop!_OS: `sudo apt install ./<file>.deb`. It brings the libraries MDM needs. |
| `...-linux-x86_64.rpm` | For Fedora, openSUSE and RHEL: `sudo dnf install ./<file>.rpm`. It brings the libraries MDM needs. |
| `...-linux-x86_64.AppImage` | Runs on most distributions: make it executable (`chmod +x`) and run it. It updates itself in place (**Help → Check for updates**). |
| `...-linux-x86_64.tar.gz` | The plain programs, for any distribution. |

![MDM's main window on Ubuntu 24.04's GNOME desktop: the categories and a list of downloads, each with the desktop's icon for its type](images/main-linux.webp)
*MDM on Ubuntu's GNOME desktop, with the desktop's own file icons.*

Browser integration is set up by MDM itself at each start (the browsers installed then are found); add the extension as in [Browser integration](browser-integration.md). Firefox installed as a Snap (Ubuntu's) reaches MDM once you allow it; other Snap and Flatpak browsers can't (see [Flatpak and Snap browsers](browser-help.md#linux-sandbox)). The tray icon, Dark Mode support and Launch on startup work on GNOME (Ubuntu's), KDE Plasma, Xfce and Cinnamon. Running downloads show their progress on MDM's icon in docks that can show it, such as Ubuntu Dock and KDE Plasma's task manager, as on the Windows taskbar ([more](download-list.md#progress-on-the-taskbar-and-the-dock)).

![The window that offers the browser extension on Linux: Google Chrome and Mozilla Firefox, each with Add the extension](images/browser-offer-linux.webp)
*MDM finds the browsers installed and offers each one its extension.*

In a Wayland session the windows go through XWayland or Wayland (below). Not there yet on Linux: screen
readers (Orca) don't read MDM's windows; browsers installed as a Flatpak can't reach MDM (Firefox
from Flathub may, through the desktop as the Snap does, but that isn't checked yet); and **View →
Draw with → Vulkan** is a choice, OpenGL stays the default.

In a Wayland session, MDM chooses its windows' system as it starts, the same way however it was started (its menu entry, the browser's helper, the session's autostart). Its windows run through XWayland where X11 programs look right: X11 is what lets MDM hide its window in the notification area, and there a menu or drop-down list is a window of its own, free to open past MDM's window (on Wayland they are drawn in the window, at the click, though one taller than the window is cut at its edge). That is GNOME and KDE Plasma, which tell X11 programs the screen's scale, and any desktop whose screens aren't scaled. On a scaled screen where nothing tells X11 programs the scale (Hyprland, labwc, sway and other wlroots compositors), the compositor would scale MDM's windows up, blurry, so MDM uses Wayland's own windows there. **View → Window system** picks **X11 (XWayland)** or **Wayland** instead, from the next start, for every way MDM starts (**Automatic** goes back to MDM's choice); `MDM_WAYLAND=1` or `MDM_WAYLAND=0` decides for one start. If the system lacks a library X11 windows need (such as libxkbcommon-x11, which the .deb and .rpm bring but the AppImage and the tar.gz can't), MDM opens on Wayland instead; with no window system it can use, it names what's missing and the command that installs it.

The windows are the ones described in this help, with the desktop's fonts, file icons and title
bars:

<!-- pictures -->

- ![Add URL on Linux, with its address box](images/add-url-linux.webp)
  *Add URL.*
- ![A download's progress window on Linux: its speed, time left and connections](images/progress-linux.webp)
  *A download's progress.*
- ![Add torrent on Linux, with the torrent's files](images/add-torrent-linux.webp)
  *Add torrent.*
- ![The Scheduler on Linux](images/scheduler-linux.webp)
  *The Scheduler.*
- ![Options on its Connection page, on Linux](images/options-linux.webp)
  *Options.*

And on the other desktops it was checked on:

<!-- pictures -->

- ![MDM's main window on KDE Plasma](images/kde-main-linux.webp)
  *KDE Plasma.*
- ![MDM's main window on Cinnamon](images/cinnamon-main-linux.webp)
  *Cinnamon.*
- ![MDM's main window on Xfce](images/xfce-main-linux.webp)
  *Xfce.*

#### Uninstall on Linux {#uninstall-linux}

`sudo apt remove misterdownloadmanager` (or `sudo dnf remove misterdownloadmanager`) removes the
programs, and the small files that tell your browsers where MDM's helper is: the .deb and .rpm
install those for everyone (in `/etc` and `/usr/lib`), for Chrome, Chromium, Edge, Brave, Vivaldi,
Helium and Firefox (the Snap too), so MDM doesn't write them in your home folder. For the AppImage
or the tar.gz, delete the file or the folder.

What MDM keeps in your home folder stays, as with any package: your list and settings
(`~/.local/share/misterdownloadmanager`), the AppImage's and the tar.gz's browser files, and
those of the browsers that read them only there (Opera, Helium, Thorium, and Firefox's forks:
Zen, LibreWolf, Floorp, Waterfox). A package can't remove those: it never touches
home folders. Without MDM they lead nowhere, so the extension says it can't reach MDM. To remove
them as well, run this as each user who used MDM, **before** uninstalling:

```sh
misterdownloadmanager-nmhost --unregister
```

(From the AppImage: `~/.local/share/misterdownloadmanager/browser-host/misterdownloadmanager-nmhost --unregister`.)
Already uninstalled? This removes the same files:

```sh
find ~/.mozilla ~/.librewolf ~/.config -name com.misterdownloadmanager.host.json -delete 2>/dev/null
```

### On a Mac

The macOS builds are fresh: I haven't tried them on a Mac myself yet,
so you'd be among the first. Please
[tell me how it went](https://github.com/anefzaoui/misterdownloadmanager/issues/new/choose), good or bad.

| File | What it is |
|---|---|
| `...-macos-arm64.dmg` | For a Mac with Apple Silicon (M1 or later: **Apple menu → About This Mac** shows a *Chip*). Open it and drag Mister Download Manager to Applications. macOS asks before its first start, because the app isn't notarized by Apple: right-click it and choose **Open** (on macOS 15 and later: **System Settings → Privacy & Security → Open Anyway**). |
| `...-macos-x86_64.dmg` | The same, for a Mac with an Intel processor (About This Mac shows a *Processor*). |

Up to version 0.5.2, their names end in `-experimental`.

Step by step, with pictures of each message macOS shows: [How do I install MDM on a Mac and start it the first time?](guide-install-mac.md)

Browser integration is set up by MDM itself at each start (the browsers installed then are found); add the extension as in [Browser integration](browser-integration.md).

## Install with the setup

1. Run `MisterDownloadManager-<version>-setup.exe`.
2. Choose the language. Windows' display language is already selected. The setup offers every language MDM has, and MDM starts in the one you pick.
3. Choose whether to install for you only or for everyone on the computer. For you only needs no administrator rights and goes to `%LOCALAPPDATA%\Programs\Mister Download Manager`. For everyone goes to `Program Files`.
4. Pick what the setup should do:
   - **Set up browser integration (Chrome, Edge, Brave, Firefox)**
   - **Open .torrent files and magnet links with Mister Download Manager**
   - **Start Mister Download Manager when Windows starts**
   - **Create a desktop shortcut** (off unless you tick it)
5. Click **Install**, then **Finish** to start MDM.

If MDM is already running, the setup asks it to save and close first. To update, use **Help → Check for updates → Update now**, or run the setup of the new version (or update with [WinGet](#with-winget)); your list and settings stay.

Browser integration needs one more step in each browser: adding the extension. In Firefox, click **Add to Firefox** on [its page on addons.mozilla.org](https://addons.mozilla.org/firefox/addon/mister-download-manager/); in Chrome, Edge, Brave, Opera and Vivaldi, **Add to Chrome** on [its page in the Chrome Web Store](https://chromewebstore.google.com/detail/mister-download-manager/ejoleppdfgjdndddcjoehopknmlglojp). [Browser integration](browser-integration.md) shows how.

### Uninstall

Uninstall MDM from Windows **Settings → Apps**. The uninstaller asks whether to delete your download list and settings too. Your downloaded files are never touched.

## Use a zip copy

1. Unzip the file to a folder you can write to (not straight into `Program Files`).
2. Run `misterdownloadmanager.exe`.

The zips hold the same programs as the setup: the app, `misterdownloadmanager-cli.exe` (downloads from the command line; see [Command line and automation](command-line.md)) and the `extension` folder.

## First start and the language

On its first start MDM opens one **Welcome to Mister Download Manager** window that walks you
through what it needs, a step at a time: the steps are named on top, **Back** and **Next** move
between them, and **Finish** on the last one closes it. Each step can be passed with **Next**
without doing anything, **Close** or the window's × ends the setup at any step, and once it is
finished or closed it doesn't come back: everything in it stays in the menus. Steps that aren't
needed are left out.

1. **Language.**
   - **Installed with the setup:** MDM starts in the language you chose in the setup, and this
     step is left out.
   - **Otherwise:** the list of languages, each with its flag and its own name. Click yours: the
     window switches to it at once, right to left for Arabic, Hebrew, Persian and Urdu.

   You can change it at any time in **View → Language**. More in [Languages](languages.md).

   ![The first start's setup at its Language step: every language with its flag, its own name and its English name](images/help/first-language.webp)
   *Pick your language. View → Language changes it later.*

2. **Video helpers** (below).
3. **Browser extension**: each browser MDM found, with **Add the extension** for it, as in
   [Browser integration](browser-integration.md#set-it-up). Left out when a browser's extension
   already reached MDM, or in a portable copy.

## The video helpers

The setup's second step offers MDM's free video helpers: **yt-dlp**, which finds the video on a
page, **ffmpeg**, which joins its picture and sound (MDM's own build on Windows, Linux and macOS; on Windows it comes with MDM and is already there; your system's counts),
and **Node.js**, which YouTube needs, when your computer has no JavaScript runtime. Each says
whether it is already there; one that isn't has its own **Install** button, and **Yes, download
them (recommended)** gets every one that is missing. They download in the background, about
100 MB, once, each with its progress in its row, and go on if you close the window. Nothing is
downloaded until you press one. **Next** leaves them for later: the video window offers them when
you first need them. The step is left out when they are all there. More in [Videos](video.md).

![The setup's Video helpers step: yt-dlp and ffmpeg, each with its Install button, and Yes, download them (recommended)](images/help/first-helpers.webp)
*Install one, or download them all at once; Next leaves them for later.*

## The main window

![The main window: the menu bar, the toolbar, the categories on the left and the download list on the right](images/help/main-window.webp)
*1 the menu bar, 2 the toolbar, 3 the categories, 4 the download list.*

From top to bottom:

- **Menu bar.**
  - **Tasks** — add downloads, torrents, magnet links, batch downloads and videos from a page; **Torrent settings**; **Link grabber**; **RSS feeds**; show the drop target; import and export the list; exit.
  - **File** — the selected download: **Stop Download**, **Remove**, **Download Now**, **Redownload**.
  - **Downloads** — **Pause All**, **Stop All**, **Delete All Completed**, **Delete Missing**, **Find**, the **Scheduler**, queues, the **Speed Limiter** and **Options**.
  - **View** — show or hide the categories, **Mini mode** ([a small window of the running downloads](#mini-mode)), sort the list (**Arrange files**), **Dark Mode support**, **Always dark**, **Theme**, **Interface size** (every window larger, 100 % to 200 %; **Ctrl +**, **Ctrl −** and **Ctrl 0** too), **Font** (the interface's own font file and text size, apart from **Interface size**), **Text** (Windows: smooth or classic letters), **Draw with** (OpenGL, or Direct3D on Windows, Vulkan on Linux, Metal on macOS; **Software** on Windows and Linux, for a graphics driver that draws MDM wrongly) and **Language**.
  - **Help** — help pages and tutorials (on the website, in your language when it has it), **Keyboard shortcuts**, **Report a problem**, **Check for updates**, **About**, **Tell a friend** and **Support MDM** (its creator's GitHub Sponsors page: optional, nothing in MDM changes).
- **Toolbar.** **Add URL**, **Add Torrent**, **Resume**, **Stop**, **Stop All**, **Delete**, **Delete Completed**, **Delete Missing**, **Options**, **Scheduler**, **Start Queue**, **Stop Queue**. The small arrow next to **Add Torrent**, **Start Queue** and **Stop Queue** opens more choices.
- **Categories** (left). Choose what the list shows: **All Downloads**, **Unfinished**, **Finished** and **Queues**, each with its categories. Drag the gap between the pane and the list to make it wider.
- **Download list** (right). One row per download. See [The download list](download-list.md).

## Dark mode

MDM follows your system: when Windows (or your desktop's light/dark preference on Linux and macOS) is set to dark mode, so is MDM. To keep MDM light whatever the system does, turn off **View → Dark Mode support**. To keep it dark whatever the system does, for example on a desktop that reports no preference, turn on **View → Always dark**.

![The View menu open, with Dark Mode support and Always dark](images/help/view-dark-mode.webp)
*1 Dark Mode support follows the system; 2 Always dark keeps MDM dark.*

## Themes

**View → Theme** changes MDM's look at once, keeping its layout:

- **Classic**: MDM's own look, the default.
- **Native**: your system's colours. Windows' accent colour (Settings → Personalization →
  Colors) and, when it is on, its contrast theme; the desktop's accent colour and its higher
  contrast setting on Linux (GNOME 47 and later, KDE Plasma); the accent colour on macOS. It
  follows them when you change them.
- **High contrast**: black and white, a bright accent, every edge drawn, text at 7:1 or more.
- **Metro**: Windows 8's flat look: square corners, flat buttons and boxes, a coloured title bar
  with the title centred (on Windows, where MDM draws it), and one-colour icons (Microsoft's
  Fluent UI System Icons).
- **Adwaita**: GNOME's look: round corners, flat grey buttons, a rounded focus ring, GNOME's
  check boxes, a header bar with the title in bold and round buttons (on Windows, where MDM
  draws it), and GNOME's Adwaita icons, in colour for files and categories, one colour in the
  toolbar.
- **Breeze**: KDE Plasma's look: rounded corners, buttons and boxes that take the accent's edge
  under the pointer or when focused, KDE's check boxes and focus frame, KDE's title bar with the
  title centred and round buttons (on Windows, where MDM draws it), and KDE's Breeze icons.
- **Luna**: Windows XP's look: buttons shaded from white with an orange glow under the pointer,
  green ticks, square text boxes, progress in green blocks, a deep blue title bar with the title
  in bold (on Windows, where MDM draws it), and colourful icons drawn for MDM in that manner.
- **Aero**: Windows 7's look: glossy buttons that turn light blue under the pointer, quiet check
  boxes, a glossy green progress bar, a glassy title bar with the title on a soft glow (on
  Windows), and glossy icons drawn for MDM in that manner.
- **Aqua**: Mac OS X's look: gel buttons round at the ends (the default one blue), glossy check
  boxes, a blue focus ring, a blue gel progress bar, a grey title bar with small round buttons
  (on Windows), and icons drawn for MDM in that manner.
- **Emerald**: a white canvas with one near-black ink and a ladder of
  neutral greys for structure, emerald fills that always carry near-black text rather than white,
  6-point corners on every control, and Metro's one-colour icons.

![View → Theme open: Classic, Native, High contrast, Metro, Adwaita, Breeze, Luna, Aero, Aqua and Emerald, and Open themes folder](images/help/view-theme.webp)
*View → Theme switches at once, keeping the layout.*

<!-- pictures -->

- ![The main window's toolbar and categories in the Classic theme](images/help/theme-classic.webp)
  *Classic*
- ![The main window's toolbar and categories in the High contrast theme](images/help/theme-high-contrast.webp)
  *High contrast*
- ![The main window's toolbar and categories in the Adwaita theme](images/help/theme-adwaita.webp)
  *Adwaita*
- ![The main window's toolbar and categories in the Breeze theme](images/help/theme-breeze.webp)
  *Breeze*

Each has a light and a dark side: **Dark Mode support** and **Always dark** choose between
them as before. Theme files you put in the themes folder (**View → Theme → Open themes folder**)
are listed there too, and so are Base16 and pywal colour schemes (**View → Theme → Add a theme
file…**; **pywal** follows `wal` as it runs): [Themes](themes.md) says where that folder is, what
a theme file holds (`inherits`, colours, sizes, control shapes, icons), how a scheme's colours are
used, and how to make and share one.

## The tray icon

Closing the main window doesn't quit MDM. It hides in the notification area, and downloads, queues and schedules carry on. To make closing quit (a portable copy's folder can then be deleted), untick **Options → General → Keep running when closing the window**. If there is no icon for MDM at all — not in the notification area, nor behind the ^ hidden icons — the window minimizes to the taskbar instead, so downloads continue and there is a way back. An icon behind ^ can be clicked to bring the window back, and starting MDM again always does. On macOS the Dock icon stays visible by default. To hide it as well, enable **Options → General → Hide the Dock icon when closing the main window**. Reopening the main window restores the Dock icon. If macOS cannot place the menu bar icon, the Dock provides a way back. **Cmd+Q** quits MDM.

On macOS, **Options → General → Launch Mister Download Manager on startup** starts MDM in the menu bar when you sign in, with its main window hidden. Turn the option off to skip the login launch.

On macOS, right-click the menu bar icon and choose **Open Mister Download Manager** or a running download. Each download shows its file name and, when the total size is known, its percentage. Choosing a download opens its progress window and keeps the main window hidden if you closed it. Download complete can appear there too, according to your completion dialog and snooze settings.

On Linux this needs a tray, which most desktops have (KDE Plasma, Xfce, Cinnamon, Ubuntu's GNOME or GNOME with the AppIndicator extension, waybar's tray). On a desktop without one (some tiling window managers), closing the window quits MDM, since there would be nowhere to bring it back from.

On KDE Plasma and GNOME the icon takes the panel's colour, light on a dark panel and dark on a light one, like the other icons there. It comes with the .deb and .rpm packages. The AppImage, the tar.gz (until you copy its `misterdownloadmanager-symbolic.svg` into `~/.local/share/icons/hicolor/scalable/apps/`), a Flatpak and other desktops show MDM's colour icon.

![MDM's icon in the top bar of Ubuntu's GNOME, its menu open: Open Mister Download Manager, Add new download, Add batch download, Downloads in progress, Speed Limiter, Scheduler, the main queue, Options and Exit](images/tray-linux.webp)
*The tray icon's menu on Ubuntu's GNOME.*

- Click the tray icon to see what is downloading: a small panel over the icon lists each running download with its progress bar, how far it is (its share, how much has come of how much), its speed and the time left, and the progress window's **Pause** (then **Resume**; **Stop and save** for a live stream being recorded) and **Cancel** beside it. **Open Mister Download Manager** at its bottom brings the window back. Its **×**, **Esc**, a click elsewhere or another click on the icon closes it.
- Double-click the tray icon to bring the window back straight away (Windows).
- Right-click it for **Mini mode** (below), **Add new download**, **Add batch download**, **Downloads in progress**, **Speed Limiter**, **Scheduler**, the main download queue, **Options** and **Exit**.
- On Windows and Linux, **Downloads in progress** lists the running downloads. On macOS they are at the top of the menu. Choose one to see its progress window.
- **Options → General → Show downloads when the notification area icon is clicked** is ticked in a new copy of MDM. Untick it and a click on the icon brings the window back (or hides it there while it is in front), as it did before the panel. An MDM that was set up before the panel keeps that click: tick it to have the panel.
- On Linux the panel depends on the desktop's tray. KDE Plasma and Xfce send MDM the click, so the panel opens beside the icon. GNOME's AppIndicator extension may open the icon's menu on a left click instead, or send no place for the click: the panel then opens at the top right of the screen, under GNOME's top bar. In a native Wayland session the compositor decides where the panel goes and may not give it the focus, so a click elsewhere doesn't close it there: use its **×** or click the icon again. If the panel doesn't suit your desktop, untick the option above.

Minimize hides the main window there too, while **Minimize to the notification area** is on in **Options → General**. It is on by default; where the tray has no icon, Minimize sends the window to the taskbar instead.

A download's progress window can go there as well, with its Minimize or with its **Hide to the notification area** button: a short dash with an arrow down to the corner.

On Windows that button is in the window's title bar, left of Minimize, and in the title bar's menu (Alt+Space). On Linux and macOS it's at the end of the tab row.

To bring the window back, double-click the download in the list, choose its name in the macOS menu bar, or choose it under **Downloads in progress** on Windows and Linux.

To quit, choose **Tasks → Exit**, press **Cmd+Q** on macOS, or choose **Exit** in the tray menu.

To have no icon at all, untick **View → Tray icon**: MDM runs on without it, and starting MDM again brings back a window you closed ([more](options-general.md#tray-icon)).

## Mini mode

Mini mode is a small window of the running downloads that stays open while the main window is hidden in the notification area. Open it with **View → Mini mode** or **Mini mode** in the tray icon's menu (the menu bar icon's on macOS). It doesn't replace the main window: both can be open, and mini mode stays when you hide the main window.

- Each running download has a row with its name, its progress bar, how far it is (its share, how much has come of how much), its speed and the time left, with **Pause** (then **Resume**) and **Cancel** beside it. A download paused there stays in the list, with **Resume**, until it is resumed, cancelled or finished. Rows are added and removed as downloads start and stop; when more run than the window has room for, the line under them says how many more.
- **Open Mister Download Manager** at its bottom brings the main window back. Mini mode stays open.
- Drag its title to move it, and its bottom-right corner to make it larger or smaller. MDM remembers where it was, its size and whether it was open, for the next start.
- It stays on top of other windows. To let other windows cover it, untick **Stay on top** in its menu: right-click it, or click its **⋯** button. **Mini mode** in the tray icon's menu then brings it to the front.
- Its **×**, or **Close mini mode** in its menu, closes it. MDM keeps running where it was (in the notification area while the main window is hidden there). **View → Mini mode** closes it too.

The tray icon's panel (a click on the icon) and mini mode list the same rows. The panel opens over the icon and closes again as soon as you click elsewhere; mini mode is a window that stays until you close it.

On Linux in a native Wayland session the compositor decides where windows go, so mini mode opens where the compositor puts it rather than where you left it (its size is remembered). Mini mode isn't part of the Android app.

## The Help menu {#help-menu}

- **Help contents** opens these help pages on the website, in MDM's language when the website has it; **Tutorials**, **Scheduler and queues** and **Video downloads** open those pages.
- **Keyboard shortcuts** lists every key the main window answers ([Keyboard shortcuts](keyboard-shortcuts.md)).
- **Mister Download Manager Home Page** opens the website.
- **Report a problem** opens a new issue on GitHub with your version, system and how MDM was installed filled in.
- **Check for updates...** checks now; **Check for updates at every start** is in that window ([Updates](troubleshooting.md#updates)).
- **Statistics...** shows what MDM has downloaded for you ([Statistics](download-list.md#statistics)).
- **About Mister Download Manager** shows the version you have.
- **Tell a friend** gives you a few lines about MDM to send to someone; **Support MDM** opens its maker's GitHub Sponsors page.

## Where MDM keeps its data

The download list and settings are in `%APPDATA%\misterdownloadmanager` (`downloads.json`); on Linux in `~/.local/share/misterdownloadmanager`, on a Mac in `~/Library/Application Support/misterdownloadmanager`. A portable copy keeps them in its `data` folder instead. Downloaded files go to your **Downloads** folder, sorted into a folder per category; you can change that in **Options → Save to**.

The installed desktop app prepares missing category folders on its first start and when you add
a category, without waiting for a download. It follows the folders configured in **Options → Save
to**, including custom categories, and skips deleted categories. Existing files are kept. If a
folder cannot be created, MDM reports the error once (a drive that isn't connected, say) and not again at every start; other
categories are still prepared, and a download makes its folder when it saves there. Updating from
an earlier version creates nothing: only a first start does. Portable copies, headless runs and Android keep creating folders when their
downloads need them.

## Next steps

- [Download your first file →](guide-first-download.md)
- [Send browser downloads to MDM →](browser-integration.md)
- [Learn the download list →](download-list.md)
