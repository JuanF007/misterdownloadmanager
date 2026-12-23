# Adding downloads

[← Back to docs index](README.md)

There are several ways to give MDM something to download. Most of them end in the same window, **Download File Info**, where you choose where the file goes.

## Add URL

1. Copy the file's address (in a browser: right-click the link → **Copy link**).
2. Click **Add URL** on the toolbar, choose **Tasks → Add new download**, or press **Ctrl+N**.
3. **Enter new address to download** opens. If the clipboard holds a web address, it is already filled in. The arrow at the end of **Address** lists the last 20 addresses you entered; pick one to use it again. Right-click the box for **Cut**, **Copy**, **Paste**, **Delete** and **Select all**.
4. If the server needs a user name and password, tick **Use authorization** and type them. On a phone, if a file returns HTTP 401, tap the shield on its failed row. **Sign in** shows the server, asks for the user name and password, and **Retry** resumes the same download.
5. Click **OK**.

MDM takes `http://`, `https://`, `ftp://`, `ftps://`, `ftpes://` and `magnet:` addresses. Anything else gets **Invalid address**.

A `thunder://`, `flashget://` or `qqdl://` link is one of those addresses wrapped in base64, as download pages made for Thunder (Xunlei), FlashGet and QQ's downloader write them. MDM unwraps it and downloads from the address inside, here, from the clipboard and in **Link grabber**; the download is listed under that address. A link that wraps anything else, or that can't be read, gets **Invalid address** too.

![Enter new address to download, with the Address box, Use authorization and OK](images/help/add-url.webp)
*The numbers are the steps above: 3 the address, 4 a login if the server needs one, 5 OK.*

**Add the page's files instead of the page**, under the sign-in, is for a web page that links to files (`https://example.com/downloads/`): MDM reads the page and opens **Link grabber** with the files it links to, all ticked, so you pick the ones you want before any becomes a download. While the page is read, Add URL stays open and says so. A page without files, or an address that isn't a web page, is not added: Add URL says so, and you can untick the box to add the address itself. A sign-in typed in Add URL goes with the page's files on the same site (the same `https://` or `http://`, host and port). MDM keeps the box as you left it. See [Link grabber](link-grabber.md#where-links-come-from).

If the address is a video's page (YouTube, Vimeo, TikTok and others), the video window opens instead. See [Video downloads](video.md). A magnet link opens **Add torrent**; see [Torrents](torrents.md).

## FTP and FTPS

FTP downloads work like web downloads: several connections at once, pause and resume, and the
same progress window.

- `ftp://` — plain FTP.
- `ftpes://` — FTP secured with TLS from the start of the session (explicit FTPS, `AUTH TLS`, usually port 21). Use it when the server says it supports TLS.
- `ftps://` — implicit FTPS, port 990 unless the address gives another.

The server's certificate is checked against Windows' (or the system's) trusted certificates, as
for `https://`, and against Mozilla's, the ones Firefox carries, where the system lacks the root
a server's certificate comes from (an older Windows that hasn't fetched it yet). A Linux system without them (a minimal install without the `ca-certificates`
package) still downloads over plain HTTP and FTP; each secure download then fails at once, saying
to install that package.

An `https://` site whose certificate is refused (expired, self-signed or from an issuer the system doesn't
trust, made for another site name) isn't downloaded from: Download File Info, the progress window
and the list say which of these it is, as a browser warns about the same site. MDM has no way
around it.

**Logging in.** Write the login in the address (`ftp://user:password@server/folder/file.iso`),
tick **Use authorization**, or save it in **Options → Sites Logins**. Without one, MDM logs in as
`anonymous`. The path is relative to the folder the login starts in; to start from the server's
root, write `%2F` after the server (`ftp://server/%2Fpub/file.iso`).

**Resuming.** MDM keeps the file's size and modification time. If either has changed when you
resume, it says the file changed on the server instead of mixing two versions
(**Options → Downloads → Ignore file modification time changes** skips the time check). The
password is not written to the resume file next to the download: MDM gives it again when it
resumes.

**Connections.** Passive mode is used by default. **Options → Proxy / Socks → Use FTP in PASV
mode** switches it off for servers that only take active connections. FTP goes through a SOCKS
proxy set in **Options → Proxy / Socks** (passive then, always; `ftps://` can't go through one
yet), and connects to the server directly when the proxy is an HTTP one.

Browsers no longer download `ftp://` links themselves. Right-click one and choose **Download with
Mister Download Manager**, or copy it and use **Add URL**.

## Google Drive links

Paste a Google Drive link as it is, the one **Share → Copy link** gives:

- `https://drive.google.com/file/d/…/view?usp=sharing`, with or without `/view`;
- `https://drive.google.com/uc?id=…&export=download` and `https://drive.google.com/open?id=…`;
- `https://docs.google.com/document/d/…/edit` (and Sheets, Slides, Drawings).

MDM downloads the file itself, as it was uploaded (a video comes in its own format, not the
player's copy), with its real name and size, over several connections, and it can resume. For a
large file, Drive shows a page that says it **can't scan this file for viruses**; MDM goes past
it as **Download anyway** does.

**Google Docs, Sheets and Slides** come as Word (`.docx`), Excel (`.xlsx`) and PowerPoint
(`.pptx`) files, and Drawings as `.png`. These files are made when they are asked for, so their
size is unknown until they arrive and they can't be resumed: a cut-off download starts again.

**Files that aren't shared with everyone.** Right-click the link in the browser and choose
**Download with Mister Download Manager**, or use Drive's own **Download** button: the extension
passes your browser's Google sign-in with the download. MDM never asks for or keeps your
password. Without a sign-in, MDM says the file **needs you to sign in**.

**When Drive won't give a file.** Drive limits how often a file can be downloaded: after many
downloads in a day it answers "too many users have viewed or downloaded this file recently".
MDM shows Drive's own words and writes nothing. Try again later (it can take up to a day), or
sign in to Google in your browser and download from there, which often gets past the limit. MDM
doesn't try to get around it. A file whose owner turned off downloading, or that your account
can't open, gets **no access**.

**The video button over a Drive video** downloads the original file, not one of the player's
smaller copies.

**Folders:** paste a shared folder's link (`https://drive.google.com/drive/folders/…`) in **Add
URL**, or right-click it in the browser and choose **Download with Mister Download Manager**, and
Link grabber lists its files and its subfolders' to download into the same folders. See
[Google Drive folders](link-grabber.md#google-drive-folders).

## WeTransfer links

A WeTransfer transfer downloads through MDM whichever way it comes:

- click **Download** on the transfer's page in the browser, with the add-on on;
- or paste the transfer's link in **Add URL**: its page (`https://wetransfer.com/downloads/…`,
  or its preview, `https://wetransfer.com/previews/…`) or its short link (`https://we.tl/t-…`).

MDM asks WeTransfer's API for the file's address and downloads it over several
connections; a download stopped and started again later goes on from where it was, MDM getting a
fresh address by itself when the old one expired. A transfer of several files comes as the one
ZIP WeTransfer makes of them, or, with a single file picked on the page, as that file.

A transfer that expired or that its sender deleted says **this WeTransfer link has expired or was
deleted**: ask the sender for a new one. An end-to-end encrypted transfer can only be opened by
the browser, so the add-on leaves it there.

## Download File Info

MDM asks the server for the file's name and size, and shows them in **Download File Info**. Drag its edges to make it larger: **URL**, **Save to**, **File name** and **Description** widen with it, the buttons stay at its bottom, and the next one opens at the size you left it (each display scale keeps its own size; a window never opens larger than the screen). Hold the pointer over **Save to** or **File name** to see the whole path.

- **URL** — the address.
- **Category** — chosen from the file's type (Compressed, Documents, Music, Programs, Video or General). Each category has its own folder. **+** beside it makes a new category.
- **Save to** and **File name** — the folder and the file's name, each in a box of its own. Type another folder or name, or a whole path in **File name** (it goes to the two boxes when you leave it), pick one of the last 20 folders you saved to from the arrow at the end of **Save to**, or choose the folder and the file name in the system's Save dialog with **...** (a name typed there without an extension keeps the download's). If you choose a file that is already there and answer **Yes** when the dialog asks whether to replace it, the download replaces it once it is complete; until then the old file stays as it was, so it is kept if the download fails or you cancel it. A name of a file that is already there that you type in **File name** itself is asked about as you press **Start Download** or **Download Later**: **Add the duplicate with a numbered file name** takes the next free name, such as `name (1).zip`; **Add the duplicate and overwrite the existing file** replaces it once the download is complete, as above; **Cancel** goes back to the dialog. A name MDM gave that is taken by the time the download starts is numbered without asking.
- **Remember this path for "…" category** — tick it to make the folder you typed the category's folder from now on. With **Save every download in "General" category's folder** ticked in **Options → Save to**, every download starts in General's folder, and this box names General: the folder you typed becomes the one for every download.
- **Free** — under the file's size, the free space in the folder in **Save to**, as the download counts it when it starts. It follows the folder as you change it, and turns red when the file won't fit there with the room MDM keeps free beyond it (128 MB); **Start Download** then says so and leaves the dialog open, so you can choose another folder, or use **Download Later** and start it once there is room.
- **Description** — a note of your own. It shows in the list's **Description** column and Find can search it.
- **Server** — where the server is: its country's flag and name, and how long a round trip to it takes. See [Where the server is](connections-and-speed.md#where-the-server-is). It stays blank when the browser handed the download over with its name and size, since MDM didn't need to ask the server.

![Download File Info for a ZIP file: its address, the Compressed category, the folder it goes to, its size, and the Download Later, Start Download and Cancel buttons](images/help/download-file-info.webp)
*1 the category, 2 where the file goes, 3 start now, 4 or put it in a queue.*

Then choose:

- **Start Download** (or **Enter**) — download now. The progress window opens.
- **Download Later** — add it to a queue without starting. See below.
- **Cancel** (or **Esc**) — add nothing.

By default MDM starts downloading while this window is open, so no time is lost while you decide. **Cancel** drops what it fetched. You can turn this off in **Options → Downloads → Start downloading immediately while displaying "Download File Info" dialog**.

If the folder doesn't exist yet, MDM asks **Do you want to create it?** before it starts.

### Only some files from inside a ZIP

For a `.zip` on a web server, **Preview** (under the file's size) lists what is inside, so you can download only the files you need instead of the whole archive: two files out of a 20 GB archive take two small downloads.

As the window opens, MDM asks the server for the archive's last bytes, where a ZIP keeps its list of files. Only a server that sends parts of a file can give files one by one, so **Preview** works only there; elsewhere it stays grey, and its tooltip says why (**the server can't send parts of the ZIP...**). The whole archive still downloads as usual.

**Preview** opens **Zip preview**: every file in the archive with its **File Name** (its path inside the ZIP), **Packed** (its size inside the ZIP), **Size** and **Modified**. Tick the ones you want (**Select all** ticks every one) and click **OK**. The number of files picked shows under **Preview**; hover over it to see where they go. Then **Start Download** or **Download Later** adds them as one download, in place of the archive:

![Zip preview listing the files inside a ZIP on its server, with their file name, packed size, size and date, the first three ticked, and OK and Cancel buttons](images/help/zip-preview.webp)
*1 tick every file at once, 2 download the files ticked.*

- They go into a folder named after the archive, in the folder **Save to** shows (`Downloads\Compressed\photos\` for `photos.zip`), each keeping its path from inside the ZIP (`photos\2025\beach.jpg`). A file of the same name already there is kept, and the new one numbered.
- MDM fetches only each file's own bytes, unpacks it, and checks it against the checksum (CRC-32) and size the archive gives for it. A file that doesn't match is not kept, and the download says so.
- A stopped download goes on with the files not fetched yet; one stopped part-way is fetched again.
- **Delete** with **Also delete the files from disk** leaves the folder and its files, as for an image gallery.

Some files can't be taken out on their own and aren't listed (the window counts them under the list): encrypted files, files packed with a method other than the two most ZIPs use (stored and Deflate), links, and names that would put a file outside its folder (`../`, a drive letter, an absolute path). A ZIP split over several files, or one whose list of files doesn't add up (files over each other, a list larger than MDM reads from a server), can't be previewed. For any of these, download the whole archive.

Each link opens a **Download File Info** of its own, so several can be open side by side, to compare their sizes before you choose. Each new one opens a little below and beside the one before and comes to the front; from the second on, its title carries its number: **Download File Info (2)**, **(3)** and so on. **Esc** closes only the window you're in. Up to six are open at once: more links handed over together (a browser passing on several downloads) wait, and open one by one as you close windows; **Cancel** asks whether to cancel the ones still waiting. The same link handed over again brings its open window to the front. If you quit MDM with some still open, their downloads go to the **Main download queue**, as with **Download Later**.

## Download Later

**Download Later** puts the download in a queue instead of starting it. By default MDM asks which one: pick the queue under **Add to queue** (the one you chose last comes first, also after a restart), and tick **Start the queue now** if you want it to run straight away. **Cancel** leaves the download in the list, in no queue.

To skip that question and always use the **Main download queue**, turn off **Options → Downloads → Show queue selection panel on pressing "Download Later" button**.

More about queues in [Queues and the Scheduler](queues-and-scheduler.md).

## From the clipboard

With **Options → General → Offer to download links copied to the clipboard** ticked (it is, unless you turned it off), when you copy a link to a file type in **Options → File types** (ZIP, EXE, MP4, PDF and many more), **Download File Info** opens with it filled in, ready for **Start Download**. Links to other pages are left alone. With **Options → Downloads → Show start download dialog** off, the download starts at once instead. Copying a link on a site or at an address that **Options → File types** leaves to the browser brings nothing up. Only links copied while MDM runs are taken, never one that was already there, and never a link already in the download list, finished or not: copying it again (to share it, say) brings nothing up. To download it again, paste it into **Add URL**: **Options → Downloads → If a duplicate download link is added** decides what happens, as for any duplicate.

Copied several links at once, a list or a whole forum post? Choose **Tasks → Add batch download from clipboard** (**Ctrl+B**, also in the tray icon's menu). MDM reads the clipboard then, and only then, and finds every download link in the text: `http`, `https`, `ftp` and magnet links, one per line or among other words, in Markdown (`[name](link)`) or between `<` and `>`. Each one is listed once in **Link grabber**, ticked and sorted into packages: pick a folder for each package, then **Start** or **Add to queue**. Downloads added together end with one **Downloads complete** summary. Magnet links are added as torrents with all their files once their files are known. `thunder://`, `flashget://` and `qqdl://` links count as the address wrapped in them, here and for a single copied link. A copied address with a number in its name, such as `https://example.com/show/ep01.mp4`, opens Link grabber's **Batch download** tab instead (below). Choose the queue they go to under the list. If the clipboard holds no text, or no link, MDM says so.

## Drag and drop

1. Choose **Tasks → Show drop target**. A small box with the MDM icon appears and stays on top of other windows.
2. Drag a link from your browser onto it. MDM adds it as if you had used **Add URL**.

You can also drop magnet links, `.torrent` files and internet shortcuts on it: Windows' `.url` files and a Linux desktop's links (`.desktop` files of the Link type). A shortcut that points to a file on your computer or a script is not followed; MDM says why. Drag the box to move it, and double-click it to bring the main window back. Right-click it for **Show Mister Download Manager**, **Add new download** and **Hide drop target**.

## Batch download: many numbered files

For files whose names differ only by a number or a letter, such as `photo001.jpg` to `photo150.jpg`:

1. Choose **Tasks → Add batch download**: Link grabber opens on its **Batch download** tab. Copied one address with a number in its file name, such as `https://example.com/show/ep01.mp4`? **Tasks → Add batch download from clipboard** (**Ctrl+B**) puts the asterisk where the number was, sets **From** and **Wildcard size** from it (`ep*.mp4`, from 1, size 2) and waits in **To** for the last number.
2. In **Address**, write the address with one asterisk where the number or letter changes: `https://example.com/photo*.jpg`.
3. Under **Replace asterisk to**, choose **Numbers** or **Letters**, then **From** and **To**.
4. For numbers, set **Wildcard size** to the number of digits. With 3, the files are `photo001.jpg`, `photo002.jpg` and so on.
5. If the server needs a login, tick **Use authorization**.
6. Check **First file**, **Second file** and **Last file**.
7. Left empty, **Save to** puts each file in its category's folder (**Options → Save to**), or in General's folder when every download goes to one folder there. To put every file of the batch in one folder, type it there or choose it with **...**.
8. Choose the queue under the tabs, then click **Add to queue** (or **Start** to start that queue now). **Add to list** puts the addresses in the **Links** tab instead, to have them looked up and tick the ones you want ([Batch download, in the same window](link-grabber.md#batch-download-in-the-same-window)).

The queue row shows while **Options → Downloads → Show queue selection panel on closing batch download dialogs** is on (the default); turned off, the downloads go to the **Main download queue**. On a phone, Batch download keeps its own page and asks which queue after **OK**, as before.

![Batch download: an address with an asterisk, what replaces it, the first, second and last file, and the folder they go to](images/help/batch.webp)
*One asterisk in the address, then numbers or letters from–to.*

## A list of links

To add every link in a text file:

1. Choose **Tasks → Import → From text file**.
2. Pick the file. Import reads UTF-8 lists and recognizes UTF-16 lists by their byte-order mark. **Link grabber** lists every web address MDM found in it, in packages. While MDM reads a long file, the strip under the list of downloads says **Reading** and the file's name; you can go on using MDM meanwhile. Import reads files of up to 64 MB, far more than any list of links holds: a larger file (a video, an archive, a backup picked by mistake) is refused with a message.
3. Untick the addresses you don't want (**Check all** and **Uncheck all** help), then click **Add to queue**.

![Link grabber listing the links of a page in packages, with their names, sizes and whether they are online](images/help/link-grabber.webp)
*Link grabber: untick what you don't want, then Add to queue.*

The downloads join the **Main download queue**, ready to start (**Start** starts it too). **Tasks → Import → From IDM export file** reads an `.ef2` file, with each download's referrer and cookies, and the file name a list gives it in a `filename:` line. **Tasks → Import → From clipboard** reads links or `.ef2` blocks straight from the clipboard into **Link grabber**, without saving a file first.

**Tasks → Link grabber...** opens the same window empty: paste text with links in it (**Ctrl+V**). See [Link grabber and archives](link-grabber.md) for the packages, the archive password and extracting archives when they are downloaded.

To save your own list, use **Tasks → Export → To text file** (one address per line), **To IDM export file**, or **To clipboard** (copies every download address, one per line).

## When the address is already in the list

By default MDM asks what to do when you add an address it already has. When a browser captures two different file names from the same download address, MDM adds each file separately. Capturing the same name again follows your duplicate setting, even if you renamed its local copy. You can choose a fixed answer in **Options → Downloads → If a duplicate download link is added**:

- **Show a dialog and ask what to do.**
- **Add the duplicate with a numbered file name**
- **Add the duplicate and overwrite the existing file**
- **If existing file is complete, show download complete dialog; otherwise resume it.**

## Next steps

- [Send browser downloads to MDM →](browser-integration.md)
- [Watch a download in the progress window →](connections-and-speed.md)
- [Queue downloads for later →](queues-and-scheduler.md)
