---
name: Notification area
title: Run in the notification area: start hidden, hide progress windows
headline: Out of the way. Still downloading.
line: Starts with the computer in the notification area, and hides progress windows there while they run.
lede: MDM can start with your computer and wait in the notification area, its window closed and its downloads running. A download's progress window can go there too, with one click.
description: Mister Download Manager starts with your computer in the notification area, hides progress windows there in one click, and uses little memory there.
group: app
order: 310
since: 0.5
shot: images/help/options-general.webp
shot_alt: Options on its General page: start with the system, the clipboard, browser integration and the browsers MDM takes downloads from
where: Options → General
help: getting-started.md#the-tray-icon
---

## Starts with the computer, without getting in front

Tick **Launch Mister Download Manager on startup** in **Options → General** and MDM starts
when you sign in, hidden, its icon in the notification area. Its downloads, queues, the
**Scheduler** and downloads from the browser all run from there. Click the icon, or start MDM
again, and the window opens as usual.

The option is off until you tick it. On Linux and macOS MDM starts with your session the same
way. A [portable copy](portable.md) can't start with Windows, since that needs the registry, so
the option is greyed there.

## One click hides a download's window

A download's progress window has a **Hide to the notification area** button: a short dash with
an arrow down to the corner. On Windows it sits in the title bar, left of Minimize, and in the
title bar's menu (Alt+Space). On Linux and macOS it is at the end of the tab row. The download
carries on.

On macOS, right-click the menu bar icon and choose the file name to open its progress window. Each
running download shows its percentage when available. **Open Mister Download Manager** opens the
main window. On Windows and Linux, right-click the tray icon and choose the download under
**Downloads in progress**. Double-clicking the download in the list brings its window back
too.

## Minimize sends windows to the tray as well

With **Minimize to the notification area** on in **Options → General** (it is on by default),
Minimize hides the main window, and a progress window, in the notification area instead of
leaving them on the taskbar. Closing the main window does the same: MDM keeps running until you
choose **Tasks → Exit**, press **Cmd+Q** on macOS, or choose **Exit** in the tray menu.

The tray menu also has **Add new download**, **Add batch download**, **Add batch download from
clipboard**, the **Speed Limiter**, the
**Scheduler**, the main download queue and **Options**.

## No icon, if you'd rather

The version after 0.6.1 can run without its icon: untick **View → Tray icon**, or **Show the icon in
the notification area** in **Options → General**. Closing the window still keeps MDM running if you
chose that, with nothing to click: start MDM again and its window is back.

## Never over your game or your slides

While a full-screen game, a film or a presentation is on, or the screen is locked,
**Download complete** and MDM's other windows that come up by themselves wait. The download
finishes as usual; its window shows when you're back, and several show one after the other, in
the order they came. The tray icon's tip says how many wait. A link you click in the browser
still opens at once. To have them show at once anyway, untick **Don't show pop-ups while a
full-screen app or presentation is running** in **Options → Downloads**.

## Light while it waits

Hidden in the notification area, MDM hands the memory it isn't using back to the system.
Task Manager's **Memory** for MDM drops from about 50 MB to under 10 MB there, and MDM gives
memory back again every 10 minutes while it stays hidden. On Linux it does the same with its
free memory.

## Where there is no tray

All of this needs a notification area that shows MDM's icon. Windows and macOS have one, and so
do most Linux desktops (KDE, GNOME with its AppIndicator extension, waybar's tray). On a desktop
without one, MDM starts minimized instead, closing the window quits MDM, and **Minimize to the
notification area** is greyed. In a Wayland session the main window stays minimized in the dock,
because Wayland can't hide a window.

<!--@coming 0.6.0-->

## See and pause from the tray

Click the tray icon and it lists every running download with its speed and time left, with
**Pause** and **Cancel** on each.

<!-- slot tray/F47: shot tray-panel.webp, light and dark (the Downloads in progress panel, with downloads running in it; the first capture showed it empty and is not used). Alt: "The main window with the Downloads in progress panel open over it" -->

## Mini mode: your downloads in a small window

**View → Mini mode**, or **Mini mode** in the tray menu, opens a small window that lists the
running downloads with their progress, speed and time left, and **Pause**, **Resume** and
**Cancel** on each. It stays open while the main window waits in the notification area, on top
of other windows unless you untick **Stay on top** in its menu, and opens again where you left
it, at its size. **Open Mister Download Manager** at its bottom brings the main window back
([how](getting-started.md#mini-mode)).

## One summary, not twenty pop-ups

Downloads you add together end with one **Downloads complete** window, and **Snooze** silences
it for a while. Progress windows can also open minimized, or not at all, and Windows'
animation setting is followed.

## A shortcut to show or hide MDM

Press a key combination to bring MDM to the front or hide it. It works on Windows and the
Mac, not on Linux.

## Drag finished files out

On Windows, drag finished downloads from the list into a folder, a player or a chat.
