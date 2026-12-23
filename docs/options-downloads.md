# Options: Downloads

[← Back to Options](options.md)

The **Downloads** page of **Options** says which windows a download opens, when it starts, what a link that is already in the list does, and how MDM names itself to servers. Open **Downloads → Options** and click the **Downloads** tab. These settings are for downloads you start; a queue starts its downloads by its own settings ([Queues and the Scheduler](queues-and-scheduler.md)).

![Options on its Downloads page: the start download dialog, Download complete and duplicate links](images/help/options-downloads.webp)
*Downloads: which windows show, and what a duplicate link does.*

## Hide the progress window when a download starts {#progress-window}

**Customize "Download progress" dialog → Edit...** opens the progress window's settings:

- **Show download progress dialog when a download starts**: **Show normally** (the default) opens a download's progress window when it starts; **Show minimized** starts it minimized on the taskbar, without taking the focus from the program you are in; **Don't show** opens none. With **Don't show**, downloads from the browser, a link you add, a video or a queue go on in the main window's list, where a double-click opens a download's progress window. **Download complete** still shows when one finishes, as [below](#download-complete-dialog) says.
- **When several download windows are open** says how the progress windows and the **Download complete** windows of several downloads open:
  - **Over each other, a step apart** (the default): the first opens over the main window, and each next one a small step further down and to the right (to the left in right-to-left languages), in front of the others, so every title bar can be seen and clicked. At the edge of the screen they begin again beside the first one.
  - **Side by side in a corner of the screen**: they line up in the bottom right corner of the screen the main window is on (bottom left in right-to-left languages), above the taskbar, none over another while there is room.

  Either way, a download's **Download complete** takes the place of its progress window, a window you move stays where you put it and the next one of its kind opens there, and a window that closes leaves its place to the next one. Choosing the other way forgets the places you moved windows to. On macOS they always open over each other. On Linux in a Wayland session with MDM's own Wayland windows (**View → Window system**), the desktop decides where windows open. The choice is greyed in both.

The progress window's Minimize hides it next to the clock while **Options → General → Minimize to the notification area** is on (the default); untick that to keep it on the taskbar ([more](guide-skip-download-windows.md#progress-on-taskbar)).

![The Download progress window's settings: Show normally, Show minimized or Don't show, and how several download windows open](images/help/options-progress-dialog.webp)
*Customize "Download progress" dialog: show it, start it minimized or not at all.*

## Start downloads without the Download File Info window {#start-download-dialog}

**Show start download dialog** shows **Download File Info** for each new download, where you choose its folder, its category and **Start Download** or **Download Later**. On by default.

Untick it and downloads start at once, into their category's folder. Tick **Do not start downloading, only add files to the queue** below it as well, and they join the **Main download queue** instead of starting, for the [Scheduler](queues-and-scheduler.md) to start later.

![Options, Downloads: Show start download dialog, and Do not start downloading, only add files to the queue](images/help/downloads-start-dialog.webp)
*Untick Show start download dialog to start downloads at once.*

## Turn off the Download complete window {#download-complete-dialog}

**Show download complete dialog** shows **Download complete** when a file finishes, with **Open**, **Open with...** and **Open folder**. On by default. Untick it and finished downloads only change their status in the list. Downloads added together (a playlist, a batch, Link grabber's links) show one **Downloads complete** window when all are done instead of one each ([more](guide-skip-download-windows.md#download-complete)).

To keep it away for a while instead, use **Snooze** in the Download complete window: **For 30 minutes**, **For 1 hour**, **For 8 hours** or **Until MDM restarts**. While it is snoozed, the line under this box says until when, and **Resume now** brings it back.

## No pop-ups during games and presentations {#full-screen}

**Don't show pop-ups while a full-screen app or presentation is running** is on by default. While a full-screen game, app or video, a presentation or the locked screen is on, **Download complete** and the other windows MDM opens by itself wait, and show when you're back, one after the other in the order they came: Download complete, a new version found by the weekly check, the download limit's warning, an archive's test result, its password question or its call for 7-Zip, the browser extension's offer, a link copied to the clipboard, and the crash report. The downloads carry on as usual, and the tray icon's tip says how many windows wait.

The windows you open yourself, links you click in the browser and the **Turn off computer** countdown (so you can still cancel it) show at once. On Windows MDM goes by the state Windows holds its own notifications by (games, presentation mode, full-screen apps and videos), by a frameless window that fills its whole screen in front (on any of your screens), and by the screen's lock; on Linux by the session's lock, and by a full-screen window under X11 or XWayland (on Wayland, a native program's full screen can't be seen). On macOS a full-screen app has a Space of its own, which MDM's windows never open over. Untick it and the windows show at once.

## Start downloading while Download File Info is open {#start-immediately}

**Start downloading immediately while displaying "Download File Info" dialog** starts the download while the window is still open, so it is already under way while you choose a folder. On by default. That is why a download can seem to start before you click **Start Download**: **Cancel** stops it and deletes what it fetched. Untick it if a slow or metered connection should download nothing until you confirm. See [Why does a download start before I click Start Download?](guide-skip-download-windows.md#starts-before-start)

## Choose a queue for Download Later {#queue-panel}

**Show queue selection panel on pressing "Download Later" button** asks which queue a download goes to when you click **Download Later**, with the queue you chose last already picked. On by default; off, it goes to the **Main download queue**.

**Show queue selection panel on closing batch download dialogs** does the same for many downloads at once: Link grabber (and its Batch download tab) shows its **Queue** row while this is on; off, their downloads go to the Main download queue. On a phone, Batch download asks after **OK**.

![Options, Downloads: the two queue selection panel settings, for Download Later and for batch downloads](images/help/downloads-queue.webp)
*Which queue Download Later and the batch windows put downloads in.*

## A server that changes the file's date breaks resuming {#ignore-modification-time}

**Ignore file modification time changes when resuming a download** is off by default. A resumed download normally starts over when the server reports a new date for the file, since the file may have changed. Some servers report a new date every time for the same file: tick this for them, or every resume starts over. See [Resume a broken download](guide-resume-broken-download.md).

## Quit MDM when everything is downloaded {#exit-when-done}

**Exit MDM when all downloads finish** is off by default. Once a download finishes and nothing else is downloading, waiting in a running queue or waiting for a queue's start time (and no archive is still being extracted, and no failed download is about to be tried again), MDM exits, as a queue's **Exit Mister Download Manager when done** does. A window counts down 10 seconds first, with **Exit now** and **Cancel**; Cancel keeps MDM open. Torrents that are only sharing after they finish don't keep it open, and exiting stops their sharing. To turn the computer off instead, use the Scheduler ([Download overnight](guide-download-overnight.md)).

## When the same link is added twice {#duplicates}

**If a duplicate download link is added** decides what a link already in the list does:

- **Show a dialog and ask what to do.** (the default)
- **Add the duplicate with a numbered file name**: a second download, saved under a numbered name, such as `report (1).pdf`.
- **Add the duplicate and overwrite the existing file**.
- **If existing file is complete, show download complete dialog; otherwise resume it.**

![Options, Downloads: If a duplicate download link is added, and its choice](images/help/downloads-duplicates.webp)
*What a link already in the list does.*

## Virus checking (greyed) {#virus-checking}

**Virus checking settings → Edit...** is greyed. MDM doesn't run a virus scanner after a download. Your system's own protection still checks the files: with **Mark downloaded files as coming from the internet** on ([Save to](options-save-to.md#mark-of-the-web)), Windows checks a program with SmartScreen before it first runs, as it does for a browser's downloads.

## Change the User-Agent MDM sends {#user-agent}

**User-Agent for manually added downloads** is how MDM names itself to servers for the downloads you add yourself (**Add URL**, the clipboard, a batch, Link grabber). With **Automatic** ticked (the default), MDM introduces itself as your default browser: the User-Agent that browser sends, at the version you have installed (Chrome, Edge, Brave, Opera, Vivaldi, Firefox or Safari). The box shows it, and pointing at it names the browser. When MDM doesn't recognise your default browser, it sends a current Chrome's.

To send your own:

1. Untick **Automatic**.
2. Type the User-Agent in the box.
3. Click **OK**. Tick **Automatic** again to go back.

Downloads from the browser use that browser's own User-Agent, the one your sign-in and the site's checks know; the one typed here doesn't replace it. If a site turns a browser's User-Agent away, MDM asks once more with the one typed here (with **Automatic**, with Internet Explorer's). If a site's bot check refuses it, and the way a browser connects too, MDM asks once more under its own name, `MisterDownloadManager/` and its version (or the one typed here), and remembers that site until MDM closes. One site only? Give it a User-Agent of its own with [Site rules](options-connection.md#site-rules).

![Options, Downloads: User-Agent for manually added downloads, with Automatic ticked and your default browser's User-Agent](images/help/downloads-user-agent.webp)
*Untick Automatic to type a User-Agent of your own.*

## Next

- [Options: Connection →](options-connection.md)
- [All the Options pages](options.md)
