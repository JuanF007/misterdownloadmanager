### Fixed

- **Windows: the notification area icon comes back by itself, and never holds the window up** ([#2728](https://github.com/anefzaoui/misterdownloadmanager/issues/2728), [#3183](https://github.com/anefzaoui/misterdownloadmanager/issues/3183), [#3409](https://github.com/anefzaoui/misterdownloadmanager/issues/3409)):
  adding MDM's icon waited for Windows Explorer on the window's own thread, so a busy Explorer froze
  MDM for seconds as it started, and again when Explorer restarted. MDM also asked Explorer whether
  pop-ups should wait for a full-screen program, and that held the window for 7 seconds at a time while
  Explorer didn't answer; it is asked beside the window now. An icon Windows refused was
  never offered again until Explorer was restarted, and the window stayed on the taskbar with no
  word why. Now the icon is added beside the window and offered again until Windows takes it. The
  line under the list says so meanwhile. A window that was closed, or started with Windows, while
  there was no icon goes to the notification area once the icon is there.
