# Troubleshooting

[← Back to docs index](README.md)

## First, look at what happened

Every download keeps a log of its recent events: retries, redirects, the server's answers and errors.

- Hover over the download's **Status** in the list to see them.
- Or open its progress window (double-click an unfinished download). The connection table shows what each connection is doing, and **Retrying** with the reason when one fails.
- **File Properties** (**Alt+Enter**) shows **Last try** and its **Result**.

## A download says Error

1. Read the reason (hover over **Status**). [What does a download's error mean?](guide-download-error-messages.md) explains the common ones: 403 Forbidden, 404 Not Found, the link expired, the server is busy, a missing drive.
2. Select the download and click **Resume**. Many errors are a server or connection having a bad moment.
3. If the link has expired (common for links from sites you sign in to, or links with a time limit in them), get a new one: right-click → **Refresh download address**, then start the download again in the browser, and MDM gives its new address to the download that waits for it, which continues (a Rapidgator download waits by itself: starting it again in the browser is enough). See [Resume a broken download](guide-resume-broken-download.md).
4. If it says **the file changed on the server**, the file isn't the one MDM started with. Right-click → **Redownload** to start again from the beginning.
5. If it says **Google Drive won't give this file now**, Drive's download limit for that file was reached. See [Google Drive links](adding-downloads.md#google-drive-links).
6. If it says **this site lets only browsers through**, the site's bot check (Cloudflare's, for one) turned MDM away. MDM has already asked once more connecting the way your browser does, with your browser's cookies for that site, and once under its own name (some checks let a program that says what it is through), and the site still wants its check answered in a browser. Hold the key MDM names (**Alt**, or **Option** on a Mac, by default; chosen in **Options → General → Keys...**) as you click the link: the browser opens it in the tab, runs the site's check there ("Just a moment...", sometimes a box to tick), and keeps the download that comes after it. MDM leaves that download alone for a minute after your click. See [Browser integration](browser-integration.md#keys-to-force-or-prevent-capture).
7. If it says **the site sent a web page instead of the file**, the link led to the site's own page: a file host's countdown, a captcha, a **Download** button to press, or a sign-in. MDM never saves that page as your file. Click **Open in browser** in the download's progress window (or open the link yourself), finish there, and when the browser starts the real download, MDM's extension hands it to MDM. Without the extension, let the browser download it.

## MDM can't connect, but the browser can {#cant-connect}

When downloads fail with **cannot connect to the server** (or the server doesn't answer) while web pages open fine, something on your computer is usually stopping MDM, a program new to it. MDM works out what on its own and tells you once, in a window called **Why MDM can't connect**, with the steps for that program; the failed download's reason says it in a few words too. It looks only at your own computer and sends nothing anywhere:

- **A security program or firewall blocks MDM.** When the system itself refused MDM's connection, MDM says so for sure; when servers simply don't answer, it names the security program that filters outgoing connections as the likely cause. It knows the steps for Windows Security, Avast, AVG, Kaspersky, ESET, Norton, Bitdefender and McAfee on Windows, Little Snitch and LuLu on macOS, and OpenSnitch and ufw on Linux; for any other it tells you where to look. macOS's own firewall only filters incoming connections, so it never blocks MDM's.
- **A Windows Firewall rule blocks MDM.** Click **Unblock**: after Windows asks for your permission, MDM turns off just the rules that block its own program, nothing else (they stay listed, turned off, in Windows Defender Firewall → Advanced settings → Outbound Rules). **Firewall settings** opens Windows' **Allow an app through firewall** page.
- **The proxy doesn't answer**: the one set in **Options → Proxy / Socks**, or the system's.
- **The DNS chosen in Options → Connection → DNS doesn't answer** while the system's does.
- **A VPN is connected** and servers stop answering: turn it off once to see if it is the cause.
- **Secure connections fail** because an antivirus reads HTTPS connections: add MDM to the exceptions of its web or HTTPS scanning.

So that one dead server never blames your antivirus, MDM waits for a second server to fail too (or its own update check) before it names a likely cause; a refusal by the system itself is named at once. Once it's fixed, select the downloads that failed and click **Resume**.

## A download says Damaged

Its archive's test found files in it that don't read back whole ([Testing archives](link-grabber.md#testing-archives)): hover over **Status** to see which.

1. Right-click → **Redownload** (or the **Damaged archive** window's **Redownload**) downloads it again from the start.
2. A ZIP whose damaged parts MDM downloaded again and still came damaged, or a 7z or RAR that is damaged again after a **Redownload**, is probably damaged on the server itself: ask the site for another copy.
3. To test it again by hand, right-click → **Test archive**.

## A download starts over instead of resuming

- Look at **Resume capability** in the progress window. **No** means the server can't send a file in parts, so MDM can't continue it later.
- Some servers report a new date for the same file every time. Tick **Options → Downloads → Ignore file modification time changes when resuming a download**.

## Downloads are slow

- Check that the Speed Limiter is off: **Downloads → Speed Limiter → Turn off**. Also look at **Downloads → Speed Limiter → Settings... → Limit all downloads together to**, which applies even with the limiter off.
- Check the download's own **Speed Limiter** tab in its progress window.
- Check **Options → Connection**. A low **Default max. conn. number**, or an exception for the server, means fewer connections. Rows marked **(auto)** are servers that refused more connections; MDM can't do more there.
- Check **Download limits** in the Scheduler. When the limit is reached, downloads wait with **Waiting: the download limit is reached (Scheduler)**.

## The browser doesn't send downloads to MDM

1. Was MDM installed with the setup, with **Set up browser integration** ticked? A portable copy can't take browser downloads. Run the setup again to add it.
2. Is the extension loaded and turned on? Look for **Mister Download Manager** on the browser's extensions page. In Firefox, install it from addons.mozilla.org: a temporary add-on is gone after a restart. See [Browser integration](browser-integration.md).
3. Is **Options → General → Use advanced browser integration** on, and your browser ticked under **Capture downloads from the following browsers**?
4. Is the file's type in **Options → File types**? Only listed types are taken automatically. **Download with Mister Download Manager** on the right-click menu takes any link.
5. Is the site in **Don't start downloading automatically from the following sites**?
6. May the extension read the site, and run in that window? A site it may not read, or a private window it isn't allowed in, keeps its downloads in the browser. See [Let the extension work on every site and in private windows](guide-browser-extension-permissions.md).

When none of this helps, the browser keeps the download, so nothing is lost. The extension's toolbar button says why it couldn't reach MDM; see [The browser and MDM aren't connected](browser-help.md).

## The Scheduler didn't start the queue

- MDM must be running at that time. Closing the window is fine (it stays in the tray); **Tasks → Exit** is not.
- Did you click **Apply** after setting the time?
- **Daily** starts only on the ticked days. **Once at** starts only on that date.
- A computer that is asleep doesn't run anything until it wakes, unless the queue has **Wake the computer to run this queue** ticked (on Windows it needs **Allow wake timers** in the power plan; the Scheduler says when it's off). See [Wake the computer to run a queue](queues-and-scheduler.md#wake-the-computer-to-run-a-queue).

## A video won't download

See [If a video won't download](video.md#if-a-video-wont-download).

## MDM saved something in another folder {#helpers-folder}

When MDM can't write where it wants to, it doesn't stop with an error. It tries a short list of places that are usually writable, in order, checks each one with a real test write, uses the first that works, and tells you where things went:

- **Its helpers** (yt-dlp, ffmpeg and the others, normally `tools` in [its data folder](#where-your-data-is)): your user's own application folders (on Windows `%LOCALAPPDATA%\misterdownloadmanager\tools`, then `%APPDATA%`; on Linux `~/.local/share/misterdownloadmanager/tools`; on a Mac `~/Library/Application Support/misterdownloadmanager/tools`), then the system's temporary folder. MDM remembers the folder that worked and keeps using it. At every start it tries its own folder first, and goes back to it as soon as it can write there again.
- **A download** whose folder can't be written (no permission, a read-only drive), before any of it was saved: `Downloads\Mister Download Manager`, then `Documents`. Only that download moves. The window that says so offers **Use this folder from now on** (the download's category saves there from then on), **Change...** (pick another folder for this download) and **Open folder**. A drive or network share that is gone isn't a folder that can't be written: that download waits for it, as before.
- **A portable copy** whose `data` folder is read-only (a write-protected USB stick, or a copy inside Program Files): its list and settings go to the installed copy's place (`%APPDATA%\misterdownloadmanager`), and MDM says so at every start until the folder can be written again. Move the copy to a folder you can write to, or turn off the stick's write protection.

The log says, each time, which folder couldn't be written and why.

### When no place works

Only if every place failed for the helpers does MDM show a window saying why, with **Check again**, **Open folder** and **Help**:

- **It can't save files there:** the folder is read-only, belongs to another user, or its drive is full or gone. Give your user the right to write there (on Windows: the folder's **Properties → Security**; on Linux or macOS: `chmod u+w`) or free some space, then choose **Check again**.
- **Programs can't run there (Linux, macOS):** the drive is mounted `noexec`. Mount it without `noexec`, or start MDM with its data folder on another drive (`MDM_DATA_DIR=/path/to/folder`).
- **MDM found no data folder:** the system names no folder for programs' data (your user folder is missing or not writable).

**Don't show this again** stops the window for that problem; MDM still checks and writes what it found to its log, and the window comes back if the folder works again and later breaks.

## A magnet link takes a long time

A magnet link has to get the torrent's file list from other peers first. That can take a minute or two, and longer for torrents with few peers. If nobody answers in about three minutes, MDM gives up; try again later, or use the `.torrent` file if the site offers one.

## MDM uses a lot of memory

Task Manager shows several figures, and they mean different things:

- **Memory** (on the Processes tab) is what MDM holds for itself alone, its *private working set*. With the window open and nothing downloading, that is about 70 MB.
- **Working set** (Details tab, add the column) adds memory shared with other programs. MDM draws its windows with the graphics card, so the graphics driver's memory counts here too, about 120 MB in all.
- **Commit size** is memory MDM has reserved, whether in use or not.

Closed to the notification area, MDM gives its memory back to Windows: **Memory** drops to under 10 MB within seconds and stays low while it waits. Downloads, queues and the scheduler go on as before. The list of every language (**View → Language**) loads fonts for every script while it's open; MDM lets them go when it closes.

## The text is too small or blurry

MDM keeps Internet Download Manager's compact sizes. On a large or high-resolution screen, choose **View → Interface size** (110 %, 115 %, 120 %, 125 %, 150 %, 175 % or 200 %), or press **Ctrl +** and **Ctrl −** in any MDM window, as in a browser; **Ctrl 0** goes back to 100 %. Every window follows at once, and MDM starts at that size next time. It comes on top of Windows' own display scale (**Settings → System → Display → Scale**).

Where only the letters are too small, the sizes under **View → Font** draw the interface's text larger (or smaller) on its own: from 75 % to 150 % of the theme's sizes. The windows keep their compact layout, so nothing is pushed off the screen; the text is simply larger in the same place. **View → Font** also draws every window's text in a font file of your own (**Choose a font file...**, a TrueType, OpenType or collection file), and **System font** goes back to Segoe UI (Windows) or the computer's own font. While a file is in use, its own name sits checked in the menu, so what is on is always said. Both choices are saved for the next start. If the chosen file is moved or deleted, MDM draws with the system font until another one is chosen.

A window larger than the screen at that size (Options at 200 % on a 1366 × 768 screen) opens as large as the screen allows, and the rest scrolls: with the scroll bars, the mouse wheel, or **Tab** to the next control.

MDM tells Windows it draws for each monitor's own scale, so Windows never stretches its windows into blur, and it draws Windows' fonts grid-fitted to whole pixels. If the text still looks blurred, tell us your screen's resolution and Windows' display scale when you [report it](https://github.com/anefzaoui/misterdownloadmanager/issues).

## The window freezes or draws wrongly

On Windows, MDM draws its windows with Direct3D 12; on Linux and macOS, with OpenGL, or with Vulkan (Linux) or Metal (macOS) when you choose them. A graphics driver can still misbehave: a window that holds still for seconds, stays black or blank, flickers, or shows wrong colours or blocks. Try the other one: choose **View → Draw with → OpenGL** (or **Direct3D**, **Vulkan**, **Metal**), then quit MDM (**Tasks → Exit**) and start it again. Choosing the first one goes back the same way.

![View → Draw with open: OpenGL and Direct3D](images/help/draw-with.webp)
*View → Draw with: the other way of drawing.*

- If Direct3D, Vulkan or Metal can't start on your graphics card (no driver for it, some virtual machines), or its first window doesn't show within 10 seconds of its own (the time MDM spends loading your list and its icons doesn't count, however slow the computer is just after it starts), MDM draws with OpenGL, and **View → Draw with** says so and why. Choosing it again tries it again at the next start.
- On Linux, Vulkan needs your graphics card's Vulkan driver: Mesa's (`mesa-vulkan-drivers` on Ubuntu and Debian, `vulkan-radeon` or `vulkan-intel` on Arch) for AMD and Intel, NVIDIA's own driver for NVIDIA.
- If neither can start, MDM draws with a software renderer (Microsoft's on Windows, Mesa's on Linux), so the window still opens (Remote Desktop, a virtual machine without a graphics driver). It works, but keeps the processor busier while a window changes.
- **Software drawing, chosen.** The same software renderer draws when you ask for it. If MDM's windows show **stretched coloured triangles, icons as flat squares or text as black blocks**, the graphics driver draws them wrongly without failing, and MDM can't see that. Choose **View → Draw with → Software**, quit MDM (**Tasks → Exit**) and start it again: the processor draws the windows instead of the graphics card. On Windows that is Mesa's llvmpipe once you downloaded it (below), else Microsoft's WARP; on Linux, Mesa's lavapipe (`mesa-vulkan-drivers` on Ubuntu and Debian, `vulkan-swrast` on Arch). It keeps the processor busier, so choose **OpenGL** or **Direct3D** again after a graphics driver update. A software start that fails or crashes is remembered, and the next start draws the usual way (**No software renderer started here: the graphics card draws**); choosing **Software** again tries it again. macOS has no software choice: its windows always draw with the Mac's own graphics.
- If the window can't be read well enough to reach that menu, start MDM once with `--software-drawing`: on Windows, press **Win+R** and run `"%LOCALAPPDATA%\Programs\Mister Download Manager\misterdownloadmanager.exe" --software-drawing` (the installer's folder; a portable copy's own `misterdownloadmanager.exe` otherwise); on Linux, run `misterdownloadmanager --software-drawing` in a terminal. That start draws as **Software** does, and then **View → Draw with → Software** keeps it so. Quit MDM first if it is in the notification area.
- On Windows, Microsoft's software renderer (WARP) keeps the processor much busier than Mesa's (llvmpipe), the more so the larger the window. Wherever WARP draws, for want of a graphics driver or because you chose **Software**, MDM offers once to download llvmpipe (about 15 MB on 64-bit Windows and 13 MB on 32-bit, MDM's own build of Mesa on GitHub, made from pal1000's mesa-dist-win), and **View → Draw with → Download Mesa's software renderer (llvmpipe)...** offers it at any time. Nothing downloads until you press **Download**; it is checked against MDM's signed list of checked builds, as ffmpeg is, and kept in MDM's data folder (`tools\mesa`). MDM draws with it from its next start, before WARP, and **View → Draw with** says **Software (llvmpipe)** (with **Software** chosen: **Software (llvmpipe) draws**). If it can't start or draw there, MDM remembers that and draws with WARP again (**Software (llvmpipe) didn't start here: WARP draws**); a newer llvmpipe is tried again. To stop using it, quit MDM and delete the `tools\mesa` folder.
- On Windows, when OpenGL fails on a card without Direct3D 12, MDM draws with Direct3D on Microsoft's software renderer (WARP) from the next start, and **View → Draw with** says why: OpenGL couldn't start, it is too old to draw MDM (older than 3.0, such as Intel's first HD Graphics, whose OpenGL 2.1 drew MDM's windows as garbage), its first window didn't show within 10 seconds, MDM froze inside the graphics driver while OpenGL showed a frame (the older Intel HD Graphics and AMD Radeon cards' drivers did), or MDM crashed inside it (**OpenGL crashed inside its driver here**). Choosing **OpenGL** there tries it again; so does a graphics driver update.
- If the graphics card is reset while MDM runs (a driver update, or a driver that resets by itself, as some older Radeon cards' do with Direct3D 12), MDM starts again by itself. Lost twice in 10 minutes, it goes back to OpenGL, and **View → Draw with** says why. If the card isn't back yet when MDM starts again, that start draws another way (OpenGL, or WARP), and the next start tries the card again.
- Updating the graphics driver from the card maker's site (Intel, AMD or NVIDIA) fixes many of these problems.
- A freeze whose report shows the window thread inside the graphics driver as it shows a frame (`ig4icd64.dll` or `ig9icd64.dll` for Intel, `nvoglv64.dll` for NVIDIA, `atio6axx.dll` for AMD, under `opengl32.dll`) is the driver's OpenGL stuck, not MDM: on Windows, choose **View → Draw with → Direct3D** (the default) and restart MDM, and update the graphics driver. If **Draw with** says Direct3D didn't start there, the line under it says why; MDM then remembers the freeze and draws with WARP from the next start.
- A crash report whose crashed thread is inside the graphics driver while MDM drew with OpenGL is the same: the driver's names above, or `d3d11.dll` alone with nothing of MDM's on the thread (NVIDIA's driver on a laptop with two graphics chips shows OpenGL's frames through Direct3D 11). On Windows, MDM remembers it and draws with Direct3D 12 from the next start, on WARP if the card can't; updating the graphics driver is still the real fix.
- On Windows, the same goes for Direct3D 12 on a graphics card: after MDM crashed inside the card's driver (`nvwgf2umx.dll` for NVIDIA, `amdxc64.dll` for AMD, `igd12um…` for Intel), or its window froze there or while waiting for the card, MDM draws with OpenGL from the next start, and **View → Draw with** says why. It tries Direct3D 12 again after a graphics driver update or a month; choosing **Direct3D** there tries it at the next start. If OpenGL failed too (a display failure can make both fail on a good card), MDM draws with a software renderer, which keeps the processor busier; the first start 6 hours or more later tries the card once more by itself. A freeze waiting for the card is recognised only once the crash report window has downloaded the release's symbols, so leave that window open until it shows the report. A crash in another program's overlay or recorder (Bandicam, RivaTuner) doesn't change how MDM draws: close or update that program.
- A freeze or crash report says which one was drawing, on which graphics card and driver, and why that one (chosen, the default, or the other one failing), on its `Drawing with:` line near the top: include it when you report a problem. A freeze report also says whether MDM was busy, waiting, or hardly ran at all (a computer too busy to run it); see [Crash reports](crash-reports.md).

## The setup or MDM won't start

- If Windows says **Windows protected your PC**, click **More info**, check that the file is `MisterDownloadManager-<version>-setup.exe` from the [Releases](https://github.com/anefzaoui/misterdownloadmanager/releases) page, then click **Run anyway**.
- **The setup says a Microsoft component is missing:** MDM needs Microsoft's Visual C++ Redistributable, and Windows couldn't load it (it is missing, or damaged, such as a 32-bit copy where the 64-bit one should be). Choose **Download and install**: the setup downloads it from Microsoft, checks that the file is signed by Microsoft, runs it (Windows asks for your permission) and checks again. Offline, install it yourself from Microsoft ([x64](https://aka.ms/vc14/vc_redist.x64.exe), [ARM64](https://aka.ms/vc14/vc_redist.arm64.exe), [32-bit](https://aka.ms/vc14/vc_redist.x86.exe)); if it says it is installed already, choose **Repair**. MDM's own programs carry this runtime inside from version 0.6.0, so this is rare.
- **The setup says your graphics driver may be missing or too old:** MDM found no way to draw its windows with Direct3D 12. It still tries OpenGL when it starts. Update the graphics driver through Windows Update or from your PC's or graphics card's maker (Intel, AMD or NVIDIA); see [The window freezes or draws wrongly](#the-window-freezes-or-draws-wrongly).
- To run the same check yourself, see [Check that MDM can run here](command-line.md#check-that-mdm-can-run-here).
- MDM runs only once. Starting it again brings the running copy's window to the front. If nothing appears, look for MDM's icon in the notification area.
- **Linux, from the AppImage or the tar.gz:** if the system lacks a library MDM's window needs (such as `libxkbcommon-x11`), MDM names it on the terminal and in a message box, with the command that installs it (`sudo apt install libxkbcommon-x11-0`, or your distribution's). The .deb and .rpm bring these libraries themselves. In a Wayland session MDM opens its window on Wayland instead.
- **Linux, the first start is slow:** MDM looks up the system's fonts for every script once, all together, while it starts (fontconfig); a first start on a busy computer can take a few seconds more. Install your distribution's Noto fonts if some scripts or symbols show as boxes.

## My antivirus or VirusTotal flags MDM {#antivirus}

It is most likely a false alarm: some antivirus programs judge a program they don't know by an educated guess (detection names such as `Malware.AI`, `Gen:`, `ML`, `HEUR:` or Kaspersky's `UDS:`), and a new download from a small project, without a publisher's signature, is what they flag most. Check that your copy is ours by its SHA-256 checksum, then report the false alarm to your antivirus and tell us on GitHub. The steps, the commands for Windows, Linux and macOS, and the antivirus makers' report pages are on one page: [Is Mister Download Manager safe?](https://misterdownloadmanager.com/safety.html#antivirus)

If the checksum doesn't match, or the copy came from anywhere else, don't run it: delete it and [tell us](https://github.com/anefzaoui/misterdownloadmanager/issues).

## HTTPS downloads fail with "no certificates" (Linux)

A minimal Linux system (often with the AppImage, the tar.gz or a build from source) may have no CA certificates, which MDM needs to check a secure server. Plain `http://` and `ftp://` downloads still work; each `https://` or `ftps://` one stops at once saying the computer has no certificates to check the server with. Install the `ca-certificates` package (`sudo apt install ca-certificates`, `sudo dnf install ca-certificates`), then resume the download. The .deb and .rpm bring it.

## HTTPS downloads fail with "not trusted" or "unknown issuer"

MDM checks a secure server's certificate the way your browser does: with your system's trusted certificates (Windows', macOS's, or the Linux CA bundle), and with Mozilla's, the ones Firefox carries. On Windows, Mozilla's are used only when Windows' own don't complete the chain; on macOS and Linux they are added to the system's. A Windows 10 or 11 that hasn't been updated for a while fetches the roots it trusts from Windows Update only when a site first needs one, and behind a proxy that can fail: MDM then goes by Firefox's list, so such a site still downloads. One consequence: a root you removed from the system's store, or marked as not trusted, is still trusted by MDM when Mozilla's list has it, as Firefox trusts it.

If a site still says *not trusted (self-signed or from an unknown issuer)*, its certificate isn't from an issuer any browser trusts. On a company or school network, a proxy or an antivirus that inspects HTTPS shows its own certificate instead of the site's: MDM trusts it when it is installed in the system's store, as Edge and Chrome do (Firefox has its own setting for it). Opening the site in Edge (on Windows) shows the same certificate MDM sees.

## Where your data is

- Installed or the plain zip: `%APPDATA%\misterdownloadmanager`. The list and settings are in `downloads.json`.
- Portable: the `data` folder next to `misterdownloadmanager.exe`.
- Linux: `~/.local/share/misterdownloadmanager`; a Mac: `~/Library/Application Support/misterdownloadmanager`.
- Passwords (Sites Logins, the proxy, debrid accounts) are in the system's keychain, not in `downloads.json`; see [Options → Sites Logins](options-sites-logins.md#where-passwords-are-kept).

To back up your list, quit MDM (**Tasks → Exit**) and copy `downloads.json`.

Going back to an older version: MDM 0.5.2 and older can't read a list that holds something added after them (a debrid account of a service they don't know, for one). They put it aside (`downloads.json.corrupt-<number>.bak`) and start an empty list. This version keeps a copy of its own list that older versions never touch (`downloads.json.newest.bak`). When it starts again after an older one that couldn't read its list, it brings that list back, settings included (or, if a version in between such as 0.6.0 went on with the list after that, the list that version left), adds the downloads the older version added meanwhile, and keeps the older version's list beside it (`downloads.json.older-<number>.bak`, the newest three). If the older version went on from an earlier copy of the list it could read, the downloads you removed there stay removed. A list from 0.6.0 had no such copy: its downloads come back from the copy the older version put aside, if that was in the last 30 days (the settings stay as they are now). A list the older version could read and went on with is kept as that version left it, with the downloads it removed still gone.

The older version removes from the system's keychain the passwords and keys its own list doesn't name, so after going back to it, the passwords of Sites Logins, the proxy and debrid accounts may need typing again.

To start over with an empty list, quit MDM and remove `downloads.json` and every `downloads.json.*.bak` beside it, `downloads.json.newest.bak` included: with any of them there, MDM brings the list back from it.

## Updates

**Help → Check for updates...** tells you whether a newer version is out, and what is new in it. **Check for updates at every start** in that window lets MDM look by itself: a few seconds after it starts, and once a day while it stays open. When there's a new version, its window opens in front.

When there is one, **Update now** downloads it, checks it, puts it in place and restarts MDM; your list, settings and downloads stay as they are:

| You installed | What Update now does |
|---|---|
| Windows, the setup | Runs the new setup without its windows. An installation for all users asks for the administrator's permission. |
| Windows, the portable or plain zip | Replaces the programs in their folder (a portable copy's `data` folder is kept). |
| Mac | Replaces the app in Applications. |
| Linux, the AppImage or the .tar.gz | Replaces the AppImage, or the programs in their folder. |
| Linux, the .deb or .rpm | Opens the checked package in your system's package installer, which asks for your password. |
| Android, the APK from GitHub (after 0.6.1) | Downloads the new APK, checks it and asks Android to install it; Android asks you to confirm. It must be signed by the same publisher as your copy ([MDM on Android](android.md#update-it)). |
| Linux, another package manager's package (pacman, ...) | Nothing: the window says so, and your system's updates bring the new version. |

On a computer, MDM installs an update only when the release's list of checksums is signed by MDM's release key and the file matches it; anything else is refused, and **Download** opens the [Releases](https://github.com/anefzaoui/misterdownloadmanager/releases) page instead. Updating this way starts with version 0.2.1: earlier versions open the Releases page.

MDM asks GitHub's API for the newest version (of MDM, and of yt-dlp). GitHub answers 60 such questions an hour for each internet address, so on a network many people share (a mobile or home internet provider that puts many customers behind one address, a campus, an office) others can use them up. MDM then reads GitHub's ordinary release pages instead, with the same checks of what it downloads. If GitHub refuses those too, the window says **api.github.com refused the request (403 Forbidden): too many requests from your network for now**: try again in an hour, or from another network.

The AppImage can also be updated by AppImage tools (AppImageLauncher, Gear Lever, AppImageUpdate): it carries the address of its updates, and each release has its `.AppImage.zsync` file, so those tools download only the parts that changed. This starts with the AppImage of the version after 0.2.4.

**Help → About Mister Download Manager** shows the version you have.

![About Mister Download Manager: its version, licence and links](images/help/about-updates.webp)
*Help → About: the version you have.*

## Reporting a problem

Choose **Help → Report a problem**. It opens the bug report form on GitHub with your MDM version, your system and its version, how MDM was installed and its interface language already filled in. Describe what happened, what you expected and the steps that make it happen. For a download, include the address if you can share it, and the reason shown under **Status**.

You can also [open the form yourself](https://github.com/anefzaoui/misterdownloadmanager/issues/new?template=bug.yml); it asks for the same details.

## Next steps

- [Resume a broken download →](guide-resume-broken-download.md)
- [Browser integration →](browser-integration.md)
- [Back to the docs index →](README.md)
