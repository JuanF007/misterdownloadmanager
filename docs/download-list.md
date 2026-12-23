# The download list

[← Back to docs index](README.md)

Every download, finished or not, has a row in the list. The categories on the left choose which rows you see.

The strip under the list says how many downloads it shows and how many are selected, and while
downloads run, how many and how fast in all (the tray icon's tip says the same). When the list
is empty it says why: nothing in this category or queue, or the column filters hide everything
(with **Clear all filters**).

MDM opens where you left it: the window's place and size, the Categories pane, its open
branches and the category or queue you were looking at.

## Columns

![The download list with its columns: Source, File Name, Q, Size, Status, Time left, Transfer rate and more](images/help/list-columns.webp)
*Click a column title to sort; its funnel filters.*

| Column | What it shows |
|---|---|
| **No.** | The row's place in the list as it is shown now: 1, 2, 3 from the top. The numbers follow the sorting, the category and the filters, so they always count what you see. It can't be sorted or filtered by. Hidden by default; enable it from the column header menu or **Columns...**. |
| **Source** | **Web** (a web server) or **Torrent**. |
| **File Name** | The file's name, after its type's icon: your system's own (Windows Explorer's, macOS Finder's, your Linux desktop's icon theme), or MDM's where the system has none. |
| **Q** | The icon of the queue the download is in, the same as under **Queues** in the Categories pane: yellow sheets with an arrow for the **Main download queue**, green ones with two arrows for the **Synchronization queue**, and a shape and colour of its own for each queue you make. Point at it for the queue's name; sort by it to see the list queue by queue. |
| **Size** | The file's size, when the server told it. |
| **Status** | How far it is, or **Complete**, **Error** and so on. |
| **Time left** | While it downloads. |
| **Download duration** | How long the download was active (`MM:SS` or `HH:MM:SS`): only while it ran and wasn't waiting to retry, so paused, queued and stopped time, the time MDM was closed and torrent seeding don't count. Blank for a download that began before MDM kept this time. Hidden by default; enable it from the column header menu or **Columns...**. |
| **Average speed** | What came in over that active time (its size so far divided by its **Download duration**), so a download that was paused or waited isn't counted slower. Blank until it has active time. Hidden by default, like **Download duration**. |
| **Transfer rate** | The current speed. |
| **Upload speed** | A torrent: what it sends to peers, while it runs. |
| **Peers** | A torrent's connected peers while it runs, seeders and leechers alike. |
| **Share ratio** | A torrent: what it has sent to peers against what it took. |
| **Last Try Date** | When it last ran. |
| **Added** | When you added it. |
| **Description** | Your note from **Download File Info** or **Properties**. |
| **Save To** | The folder the download is saved in (a torrent's or a gallery's own folder is in it). |

- **Sort:** click a column title (any but **No.**). Click again to reverse the order, and a third time to go back to the order of addition. **View → Arrange files** does the same from the menu (**By Save Path** sorts by the **Save To** column's folder).
- **Move a column:** drag its title sideways.
- **Resize a column:** drag the line between two titles; double-click it to fit the column to
  its contents. Every other list with columns in MDM (the Scheduler's files, Options' lists, the
  progress window's tables, Link grabber, Add torrent) resizes the same way, and MDM remembers
  each list's widths for the next start.
- **Choose columns:** right-click any column title and tick the ones you want. **Reset columns**
  in the same menu puts them back as they first were.
- **The Columns window:** right-click a column title → **Columns...**, or **View → Customize URL
  List...**. Tick the columns to show and put them in order with **Move up** and **Move down**;
  **Reset** puts them back as they first were (widths too, on **OK**). From the keyboard: **Up**,
  **Down**, **Home**, **End** or typing a name picks a column, **Space** shows or hides it,
  **Alt+Up** and **Alt+Down** move it, **Enter** is **OK**. **File Name** always shows.

MDM remembers the columns, their widths and the sort order. A list from an earlier version gets
**Save To** at its end (shown), and **Download duration** after **Time left** and **Average speed** after it (both hidden by default), and **No.** first (hidden too);
right-click any column title or open **Columns...** to show or hide them.

## Filters

Each column title but **No.** has a faint funnel. Click it to filter the list by that column:

- **Source**, **Q** and **Status** offer a few values to tick, such as only **Error** under **Status**, or only **Not in a queue** under **Q**.
- The other columns take text: type a word, and only rows whose cell contains it stay.

A filtered column's funnel turns blue. To remove every filter, right-click a column title and choose **Clear all filters**. Filters last until you close MDM.

## Categories

The pane on the left has four branches:

![The Categories pane: All Downloads with a category per file type, Unfinished, Finished and Queues](images/help/list-categories.webp)
*All Downloads, Unfinished, Finished and Queues, each by category.*

- **All Downloads** — everything, with a node per category below it.
- **Unfinished** — downloads that aren't complete yet, by category.
- **Finished** — complete downloads, by category.
- **Queues** — each queue; select one to see only its downloads.

Each download falls into a category by its file type: **General**, **Compressed**, **Documents**, **Music**, **Programs** or **Video**. Torrents have their own **Torrents** category. **Programs** takes programs, installers and app packages (EXE, MSI, APK, IPA, DMG, PKG, DEB, RPM, AppImage, MSIX…), **Compressed** archives and disc images (ZIP, RAR, 7Z, TAR, XZ, ISO, IMG, VHD…), **Documents** text documents, spreadsheets and e-books (PDF, DOCX, XLSX, ODT, EPUB, MOBI…), **Music** audio (MP3, FLAC, OPUS, M4A…) and **Video** videos (MP4, MKV, WEBM…); every other file goes to General. Your own categories come before the built-in ones. Each category has its own folder, by default inside your Downloads folder (`Downloads\Compressed`, `Downloads\Video` and so on; General uses `Downloads` itself).

Right-click a category for:

- **Browse** — open its folder in Explorer.
- **Properties** — change its name, its file types and its folder. General and Torrents only change their folder. A renamed category keeps its folder; a built-in one keeps its name in your language until you rename it.
- **Add category** — make your own, for example **Books** for `EPUB MOBI` (they then go to Books, not Documents). Give it a name, the file types (separated by spaces, `*` allowed) and a folder.
- **Delete** — remove a category, your own or a built-in one (not General or Torrents). MDM asks what happens to its downloads: **Move its downloads to General**, or **Remove its downloads from the list** (a download that is running moves to General instead). Their files stay where they are either way. From then on, files of its types go to another category that has them, or to General.

![A category's properties: its name, file types and folder](images/help/category-properties.webp)
*Right-click a category → Properties: its name, file types and folder.*

To bring the built-in categories back as they came, with their names, file types and folders, use **Options → Save to → Restore the built-in categories**. Your own categories, General and Torrents stay as they are.

The top branches show how many downloads they hold. **View → Hide categories** gives the list
the whole window.

## The preview pane

**View → Show preview pane**, the **Preview** button at the toolbar's end, or **Alt+P** opens a
pane beside the list (on its left in right-to-left languages) with the selected download:

- its picture: the one your file manager shows (Windows' thumbnail of a photo, a video, a PDF or
  a document, a program's own icon; on Linux your desktop's thumbnail, or one MDM makes of a
  photo or a video's frame), else its file type's large icon. Only a finished file has one;
- its name and type, its size (how much has come while it downloads, with its progress bar) and
  its status;
- **File:** whether the finished file is **still there**, or was **moved or deleted** (MDM looks
  again every few seconds while it is shown), or its folder can't be reached now (a drive that
  isn't plugged in);
- where it was saved, its address and the web page it came from (right-click one to copy it),
  when it was added and when it finished.

With several downloads selected it says how many, how many are finished and their total size.
Drag the pane's edge to make it wider or narrower; its **x**, the button or Alt+P again hide it.
MDM remembers it shown or hidden, and its width. In a language whose menu bar has P for a
menu's letter (Polish, Croatian...), Alt+P opens that menu instead, as Windows' menus do.

## Progress on the taskbar and the dock

While downloads run, MDM's button on the Windows taskbar fills with their progress, all of them
as one bar: how much has come of every running download whose size is known. A download's
progress window shows its own on its taskbar button. On Linux the same bar is drawn on MDM's
icon in docks that show apps' progress (Ubuntu Dock, Dash to Dock, KDE Plasma's task manager and
others), and on macOS along the bottom of MDM's icon in the Dock. It goes away when nothing is
downloading; paused and failed downloads aren't counted. Where the dock can't show progress,
nothing changes.

## Dropping links and files

Drag a link from a browser (or a page's text with links in it) onto the list to add it: one
link opens **Download File Info**, several open **Link grabber** to choose which to add. Drop a
`.torrent` file to add the torrent, an internet shortcut to add the address it holds (a Windows
`.url` file, or a Linux desktop's link, a `.desktop` file of the Link type), or a list of addresses
(`.txt`, `.ef2`) to import it. A shortcut that points somewhere MDM doesn't download (a file on
your computer, a script) is not added, and MDM says why. The list is outlined while
something you can drop is over it. On macOS and Linux, files can be dropped (links from a
browser only on Windows).

Right-click the list's blank space for **Add new download**, **Select all**, **Arrange files**,
**Clear all filters**, **Delete All Completed** and **Delete Missing**.

## Opening a download

- **Double-click** or press **Enter** on an unfinished download to see its progress window.
- On a finished download, double-click shows its **Properties**. To open the file instead, right-click any download and choose **On Double click → Open**.
- **Alt+Enter** always opens **Properties**.
- **Preview** (right-click an unfinished video or sound file) opens it in its player while it
  downloads ([#2369](https://github.com/anefzaoui/misterdownloadmanager/issues/2369)). MDM then downloads it in order from the start, so the part you watch
  first is there first; a torrent's Preview opens its largest chosen video or sound file and
  switches on **Download in order** until it finishes. It needs some of the file already
  downloaded, and stays greyed for other files, which can't be opened before they're complete.
  To open it under its own name, Preview makes a second name for the unfinished file in a
  `.mdm-preview` folder beside it; MDM removes that, and only that, once the preview is over
  (after a crash, at the next start). On Linux and macOS, Preview needs a drive that can give a
  file a second name (not FAT32 or exFAT).
- **Preview of a video from a page** ([#2541](https://github.com/anefzaoui/misterdownloadmanager/issues/2541)):
  a video that comes in pieces (an HLS `.m3u8` stream, or DASH) plays while it downloads too.
  MDM joins its pieces in order into one file as they arrive, so the start is there first and
  the disk holds each piece once; encrypted (AES-128) pieces are decrypted as they come. The
  player opens it by what the pieces hold (`.ts` for MPEG-TS, `.mp4` for fMP4). A video whose
  sound comes as a stream of its own plays without sound until its download ends, when MDM
  joins the two. Preview says why when it can't play one: a live stream being recorded, a
  protected stream, a video that comes as one file rather than in pieces, or nothing of it here
  yet. The finished file is the same as without Preview.

## Dragging files out of the list

To put downloads in a queue, drag them onto the queue in the categories pane
([how](queues-and-scheduler.md#put-downloads-in-a-queue)). Drag them out of MDM's window to drop
their files elsewhere: drag a finished download from the list onto a folder, the desktop, a program (a player, an
archive tool) or a chat to drop its file there. Select several to drag them all; downloads that
haven't finished stay behind.

- **Windows**: as when you drag files in Explorer, a folder on the same drive gets them moved and
  another drive gets copies (hold **Shift** to move them, **Ctrl** to copy them, **Alt** for
  shortcuts). A download follows its moved file: the list and **Open** find it in its new place.
- **Linux and macOS**: the files are copied where you drop them, and the downloads keep theirs.
  Press **Escape** before you let go to cancel the drag. On Linux this works in X11 sessions and
  in Wayland sessions where MDM's windows run through XWayland (MDM's choice on GNOME, KDE Plasma
  and unscaled screens, see [Getting started](getting-started.md)). Where MDM's windows are
  Wayland's own (**View → Window system → Wayland**, or a scaled screen on Hyprland, labwc or
  sway) there is no drag out yet, because the window library MDM uses can't start one there: use
  **Open folder** and drag the file from your file manager.

The right-click menu has everything you can do with a download: **Open**, **Open with...**, **Preview**, **Open folder**, **Move/Rename**, **Redownload**, **Resume Download**, **Stop Download**, **Refresh download address**, **Verify checksum...**, **Remove**, **Add to queue** and **Properties**.

**Open folder** shows the file selected in your file manager. On Windows, when the folder is already open in Explorer, that window comes to the front with the file selected; when it is only open in a tab behind another one, a new window opens. On Linux, if you chose another file manager for folders than the one your desktop asks to show a file (Nemo or Thunar on GNOME, Nautilus on KDE Plasma), MDM opens the folder in the one you chose, without the file selected: there is no way to ask for that which every file manager understands.

## Properties

**File Properties** shows a download's type, status, size and folder, its address, your description, the page it came from (**Referer**), where its server is ([country and round trip](connections-and-speed.md#where-the-server-is), as its last run saw them) and a login for the site. **Last try** and **Result** tell you how its last attempt went. A finished download shows instead how long it took and its average speed ([Time taken](#time-taken-and-average-speed)).

- **Move** — move a finished file to another folder, or choose another folder for a download that hasn't started.
- **Address** — for an unfinished download, you can paste a new address here. See [Resume a broken download](guide-resume-broken-download.md).
- **Connection...** — for a stopped download: its own User-Agent, request headers, proxy, number of connections and mirrors (other addresses of the same file), for when it goes on. MDM still checks it is the same file before it writes anything. See [One download's settings](connections-and-speed.md#one-downloads-settings).
- **Open** — open the file.

Every value it shows can be selected and copied, the address and the page it came from too:
double-click one to select all of it, then **Ctrl+C**, or right-click → **Copy**. A long address
cut with "..." shows whole once you click it, and copies whole. On the phone, hold a word (or
tap it twice) in a value or in any text field to select it, drag the handles, and use Android's own
toolbar over it: **Copy** and **Select all**, **Cut** and **Paste** in a field, **Share** and the
apps that work on text, such as Translate.

![File Properties: the file's name, address, folder, size, status and description](images/help/properties.webp)
*File Properties: change the address or the folder of a download.*

**Move/Rename** (**Ctrl+M**) moves or renames the file of a finished download, or of one that hasn't started yet. With several downloads selected it asks for a folder and moves them all there, each under its own name.

**Redownload** downloads a file again from the start, one download at a time. A finished file stays as it is while the new copy comes in, and the new copy takes its place, under the same name, only once it is complete: if the new download fails or you stop it, you still have your file. If another program has the file open at that moment (on Windows), MDM keeps both, saves the new copy beside it with a number (`name (1).ext`) and tells you. Torrents, videos and image galleries don't have it: a torrent's **Recheck files** finds and fetches its damaged pieces, and a finished gallery's **Resume Download** fetches the files it is missing.

## Verify checksum

Many sites publish a checksum next to the download. Right-click the download, choose **Verify checksum...** and paste it. MDM reads MD5, SHA-1, SHA-256, SHA-512 and CRC32. A finished file is checked at once; an unfinished one is checked when its download ends. MDM then says **The file matches** or **The file does NOT match**.

A checksum you give this way (or with the command line's `--checksum`), or one the site publishes and MDM reads itself (Hugging Face's and GitHub's, in [Link grabber](link-grabber.md)), must match: a file that doesn't stays unfinished, says **the file's SHA-256 checksum doesn't match**, and **Redownload** fetches it again.

Without one, MDM checks the file against the checksum its server sends with it, if any (`Content-MD5`, `Digest`, `Repr-Digest`, Google Cloud Storage's `x-goog-hash`). Servers sometimes send the checksum of the file as they store it rather than of what they send, so a file that doesn't match is still kept: its status says **Checksum warning**, and its tip, its log, **Properties** and **Download complete** say *Downloaded, but the server's MD5 checksum didn't match; the file may still be fine*. If it matters, check it with **Verify checksum...** and the checksum its site publishes: when it matches, the warning goes. A server's checksum isn't used at all when the server says it changed the file on the way (a compressed answer, or a file stored encoded, as PikPak's are).

## Selecting several downloads

- **Ctrl+click** adds or removes one download.
- **Shift+click** selects every download up to the one you click.
- **Drag on blank space** to draw a box around downloads.
- **Ctrl+A** selects all.
- **Shift+Up / Shift+Down** makes the selection longer or shorter.

**Resume**, **Stop**, **Remove** and the queue commands then act on all the selected downloads. The other commands need one download. The full list of keys is in [Keyboard shortcuts](keyboard-shortcuts.md).

## Finding a download

Press **Ctrl+F** (or **Downloads → Find**), type part of the name and click **Find**. **F3** jumps to the next match. You can also search descriptions and addresses. Step by step in [Find a download in a long list](guide-find-in-long-list.md).

Typing the start of a name while the list has the focus jumps to the first download whose name starts with it.

![Find file: a name to look for, with where to look](images/help/find.webp)
*Downloads → Find (Ctrl+F).*

## Deleting downloads

Select one or more downloads and press **Delete**, click **Delete** on the toolbar, or choose **File → Remove**. MDM asks first:

- **Also delete the file from disk** — for a selection of unfinished downloads, the question remembers the last choice confirmed with **Yes**. Ticking it deletes the part downloaded so far. A selection with any finished downloads starts unticked. When finished downloads are among the ones you delete, the question says how many finished files go with them. Leave it unticked to take the downloads off the list and keep the files.
- **Don't show this dialog again** — MDM stops asking: **Delete** then only takes downloads off the list and keeps their files. To be asked again, tick **Options → General → Confirm before deleting downloads**.

Click **Yes** to delete, or **No** to keep everything.

A finished file deleted this way goes to the **Recycle Bin** on Windows (the **Trash** on macOS and Linux), so you can restore it from there. A drive with no bin (a network share, a USB stick on Windows, a Linux drive other than your home folder's, a network volume on macOS) deletes it for good, and so does a Recycle Bin turned off for that drive or too small for the file (its **Properties** on Windows; a file near the bin's size counts as too big, to be safe); the question says so before anything is deleted: it counts the files that go to the bin and the ones deleted for good, and says the bin can't take those. To delete files for good every time, tick **Options → General → Delete files for good, without the Recycle Bin** (**...without the Trash**); the question then says they are deleted for good. What the question says is what happens: a file it said goes to the bin that the bin turns down after all stays where it is and MDM tells you, so nothing promised to the bin is ever deleted for good by MDM; if Windows does, MDM says so. What an unfinished download had downloaded so far is always deleted for good, and a torrent's files are deleted by the torrent itself, as before.

**Shift+Delete** (or **Remove with files**) opens the same question with **Also delete the file from disk** already ticked, for that time only. It always asks, even after **Don't show this dialog again**: MDM never deletes a file from the disk without asking. The shortcut leaves the ordinary **Delete** preference for unfinished downloads alone.

After deleting, the next download in the list is selected, so you can press **Delete** again.

A download that is running isn't deleted. Stop it first.

**Delete Completed** on the toolbar (or **Downloads → Delete All Completed**) removes every finished download from the list, with the same question. Their files stay unless you tick **Also delete the files from disk** in that question.

![Confirm deletion of downloads, with Also delete the file from disk](images/help/delete-confirm.webp)
*Tick Also delete the file from disk only if you want the file gone too.*

### Downloads whose file is gone

A finished download whose file was moved or deleted outside MDM shows greyed out in the list,
and its tip (and a screen reader) says **File is missing**. A file only counts as missing when
its folder is still there: a download on an unplugged drive or a network share that is offline
isn't greyed out, since its file may come back. MDM looks only at the rows you see, without
holding up the window, and again each time you come back to the window.

While the file is missing, what needs it is greyed in the right-click menu: **Open**, **Open
with...**, **Move/Rename**, **Verify checksum...**, **Extract**, **Test archive** and the devices
under **Send to**. Opening the menu looks for the file again, so they work as soon as it is back.
**Open folder** still shows where the file was, and **Redownload** gets it again.

**Delete Missing** takes these downloads off the list: on the toolbar next to **Delete
Completed**, in the **Downloads** menu, in the list's right-click menu, and in the phone's ⋮
menu. It always asks first, saying how many entries will be removed; **No** is the default, so
pressing Enter keeps everything. On **Yes**, MDM looks at the files once more and removes only
the entries whose file is still gone. Only the list entries go: Delete Missing never deletes a
file.

## Backing up the list

**Tasks → Export → Download list backup...** saves the whole list in one file
(`mdm-download-list.json`): every download with its address, folder, file name, category, queue,
state and sizes, your queues and their schedules, your own categories, and your settings. Keep it
as a backup, or take it to another computer.

**Tasks → Import → Download list backup...** reads such a file. Before anything changes, the
**Import download list** window says how many downloads the file holds, how many it adds, and how
many are in your list already (the same address saved to the same file): those are never added
twice. **Import** adds the others at the end of the list. Queues and categories your list
doesn't have yet are added by name, and the downloads join their queues. Nothing already in your
list is changed or removed, a running download least of all.

Nothing imported starts by itself, since a backup may come from someone else: unfinished
downloads come in stopped, and new queues come with their schedule off (and nothing set to happen
when they finish). Start a download or a queue yourself, or turn its schedule on again in
**Scheduler**. Imported downloads don't join a queue of yours that starts on a schedule.

Each download keeps its file name, and its folder when that folder is on this computer: finished
downloads point at their files there. A download whose folder isn't on this computer saves to its
category's folder here instead (put finished files there to find them again). So does one whose
folder in the file isn't one downloads may go to: a system folder, a startup folder, a network
share, a name Windows keeps for devices such as `CON`, or a path with `..` in it. The import
window says how many go to their category's folder. The backup holds the list, not the downloaded
data.

Settings come in only if you tick **Also import the settings**. Then **Options → Export /
Import** opens with the [import review](options.md#export-and-import-settings): you see each
change and choose what to apply.

Passwords and sign-ins are never in the file: the proxy's, the sites' logins and the debrid
accounts stay in the system's keychain, and a sign-in written in an address
(`user:password@host`) or a download's own Cookie or Authorization header is left out. A file
saved by a newer MDM is read as far as this version understands it; if it can't read the
downloads at all, it says so and names the version to update to.

To save only the addresses, use **Tasks → Export → To text file** or **To IDM export file**
([A list of links](adding-downloads.md#a-list-of-links)).

## Time taken and average speed

Every download keeps how long it took: the time it was actually downloading, added up over every
run. Paused, queued or stopped time doesn't count, nor the time MDM was closed, the time it
waited to retry after a lost connection, or a torrent's seeding. Its average speed is what came
in over that time, so a download paused overnight isn't counted slow. Both are saved with the
download and stay after a restart.

- **Download complete** says it under the size: *Time taken: 6 min 12 sec, average speed: 11.300
  MB/sec*.
- **Properties** of a finished download shows **Time taken** and **Average speed** where an
  unfinished one shows **Last try** and **Result**.
- The list's **Download duration** and **Average speed** columns show them for every download,
  running ones too (both hidden by default; turn them on in **Columns...** or the column header's
  menu).
- **Statistics** adds them up over the period you choose (below).

Speeds follow your choice of bytes or bits a second. A download that began before MDM kept this
time (an older version) shows none rather than a wrong one, even when it is resumed and finished
now.

## Moving an unfinished download to another computer

A download stopped part-way can go on on another computer, from where it stopped, with the data
it already has: handy when a big file is half done on a laptop that has to leave, or when another
computer has the faster connection.

1. Stop the download, then right-click it → **Export unfinished download...** (or **Tasks →
   Export → Unfinished download...** with it selected).
2. The **Export unfinished download** window says how much of it is downloaded. **Export...**
   saves one file, `<file name>.mdmpart`, wherever you choose: a USB drive, a shared folder. It
   holds the data downloaded so far (only that: a 6 GB file stopped at 1 GB makes a file of about
   1 GB), its address, referrer and file name.
3. On the other computer, **Tasks → Import → Unfinished download...** and pick the file. The
   **Import unfinished download** window says what it holds; choose the folder to save it to
   (its category's folder at first) and click **Import**. Nothing already there is replaced: a
   name in use gets a number, as a new download's does.
4. The download comes into the list stopped, at the same percentage. **Resume** goes on from
   there.

Request headers and cookies hold your sign-ins on the site, so they stay out of the file unless
you tick **Include request headers and cookies** in the export window (a sign-in written in an
address, `user:password@host`, stays out too unless you tick it). A "Use authorization" password
never goes in the file. Without the cookies, a site that needs you signed in may refuse the
download on the other computer: download it once from the browser there, or tick the box.

If the file changed on the server since you exported it (a new version under the same address),
MDM finds it when the download resumes, says so, and downloads it again from the beginning
instead of mixing two versions.

A file that isn't an unfinished download from MDM, one cut short while it was copied, or one
whose contents don't add up is refused with the reason, and nothing of it is kept. Only web and
FTP downloads of MDM's own engine can be moved this way: torrents (copy their folder and add the
same torrent there: MDM checks what is already downloaded), videos and galleries can't. The file
system of a USB drive formatted as FAT32 takes files of at most 4 GB; use exFAT or NTFS for more.

## Statistics

**Downloads → Statistics...** (also in the **Help** menu) shows what MDM has downloaded for you:
how much, how fast, from where and how reliably. Choose a period at the top: **Today**, **Last 7
days**, **Last 30 days**, **This year** or **All time**.

- **Summary**: the data downloaded, the files finished, the time spent downloading (only while
  data came in: paused, queued or waiting doesn't count) and the average speed, with a chart of
  the data per day (per month for a year or all time). Point at a bar for its day and size.
- **Where from**: data and files by category and by kind of download (files, videos, torrents,
  FTP, galleries), and the five sites you downloaded the most from, with their average speed.
- **Reliability**: how many downloads finished, failed or were removed before finishing, the most
  common reasons downloads failed, and the records: the largest file, the fastest download and
  the busiest day.

MDM keeps its own record for this, one line for each download that finishes, fails or is removed
before finishing, in `statistics.jsonl` in its data folder. Removing downloads from the list
doesn't remove them from the statistics. The record keeps only a download's site name (never
its address), and none for a torrent or a download from a private browser window. It stays on
your computer: MDM never sends it anywhere. Downloads that ended before this version aren't in
it.

To empty it, press **Reset statistics...** at the foot of the Statistics window and answer
**Yes**: every download counted so far is deleted from the statistics, for all periods. The
downloads in the list and their files stay as they are.

To stop the record, untick **Keep download statistics** in **Options → General**. MDM asks
whether to delete the statistics kept so far as well (**Yes** deletes them when you press
**OK**; **No** keeps them). While it is off, nothing is added to the record, and the Statistics
window says so, with a **Turn on** button.

## Next steps

- [Watch a download's connections →](connections-and-speed.md)
- [Put downloads in a queue →](queues-and-scheduler.md)
- [Find a download in a long list →](guide-find-in-long-list.md)
