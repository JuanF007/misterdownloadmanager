# Command line and automation

[← Back to docs index](README.md)

MDM can be driven without its window in three ways:

- **The app's own command line**, the same switches as IDM's: hand a download to the running app from a script, a batch file or another program.
- **`misterdownloadmanager-cli`**, a separate command-line tool: download files, videos and torrents in a terminal, with progress, without the app.
- **The automation API**: other programs list the running app's downloads (as JSON) and pause, start, remove or delete them, over a local, token-protected channel. AI assistants use it through MDM's MCP server: see [AI assistants](ai-assistants.md).
- **aria2's RPC**: programs made for aria2 (AriaNg, browser add-ons, NAS tools, scripts) send their downloads to MDM with aria2's own JSON-RPC calls: see [Use MDM as an aria2 RPC server](aria2-rpc.md).

To run the whole app without a window, on a home server or a NAS, see [Run MDM on a server](server.md) (`misterdownloadmanager --headless`); to control it from a phone, [Control MDM from your phone](remote-control.md).

The examples use Windows' paths; on macOS and Linux the programs have the same names without `.exe`.

## The app's command line

```
misterdownloadmanager.exe /d URL [/p folder] [/f name] [/a] [/n] [/s]
```

| Switch | What it does |
|---|---|
| `/d URL` | The address to download. |
| `/p folder` | Save it in this folder (else the category's folder from **Options → Save to**). |
| `/f name` | Save it under this name. |
| `/a` | Add it to the main download queue without starting it. |
| `/n` | Silent: no **Download File Info** window, the download starts (or is queued, with `/a`) at once. |
| `/s` | Start the main download queue. |
| `/exit` | Save and close the running app (the installer uses it before an upgrade). |
| `/startup` | Start in the notification area, the window hidden: what **Launch Mister Download Manager on startup** starts MDM with when you sign in. Where no notification area shows MDM's icon (some Linux desktops), MDM starts minimized; with the icon turned off in **Options → General**, it starts with no window and no icon. A running MDM stays as it is. |
| *a `.torrent` file or `magnet:` link* | Open it in **Add torrent** (what Windows passes when MDM opens torrents). |

Switches can start with `/` or `-`, in any case. If MDM is running, the command goes to it; if not, MDM starts and carries it out. For example:

```
misterdownloadmanager.exe /d https://example.com/files/report.pdf /p D:\Reports /n
misterdownloadmanager.exe /d https://example.com/big.iso /a
misterdownloadmanager.exe /s
```

### Check that MDM can run here

```
misterdownloadmanager.exe --self-check
```

Checks what MDM needs to run on this computer, without opening a window and without reading or
writing MDM's data folder; the setup runs it as its last step. It prints one line for programs,
then a line per check in words, and ends with a code:

```
mdm-self-check/1 code=0 missing= runtime=ok libraries=skipped renderer=ok helpers=skipped
```

| Code | Meaning |
|---|---|
| `0` | Everything MDM needs is there. |
| `10` | `runtime`: Microsoft's Visual C++ runtime is missing (Windows). |
| `11` | `libraries`: a library MDM's window needs is missing (Linux; the line on the error output names it). |
| `12` | `renderer`: MDM found no way to draw its windows (Windows: Direct3D 12, on a graphics card or on Microsoft's software renderer). |
| `13` | `helpers`: MDM's helpers' folder can't be used. Checked only when MDM starts (it says so in its own window), so `--self-check` always says `skipped`. |
| `20` | A check couldn't finish in time; nothing is known to be missing. |

When several are missing, the code is the first one's in this order, and the line lists them all
(`missing=runtime,renderer`). Each check says `ok`, `missing`, `unknown` or `skipped` (not
needed, or not something it can check on this system). A program that can't start at all can't
answer: Windows then ends it with its own code, such as `0xC0000135` (a library not found) or
`0xC000007B` (the wrong library), which the setup reads as a missing runtime.

MDM's window is a windowed program: in PowerShell, `.\misterdownloadmanager.exe --self-check |
Out-Host; $LASTEXITCODE` waits for it and shows the code. For testing, `MDM_SELF_CHECK_TEST=renderer`
(any of the names above, comma-separated) makes those checks report missing, and
`MDM_SELF_CHECK_TEST=cannot-start` makes the program end as Windows' loader ends one that can't
start; only `--self-check` reads it.

## misterdownloadmanager-cli

It comes with every download of MDM, next to the app (the installer puts it in MDM's folder). It works on its own: the app needn't run, except for `status` and `api`.

Its downloads leave the way the app's do: through **Options → Proxy / Socks** (no proxy, **Use system settings** (Windows' own settings on Windows; elsewhere the `HTTPS_PROXY` / `HTTP_PROXY` / `ALL_PROXY` variables too) and the system's automatic configuration script, an automatic configuration script, fetched before the command starts, or a manual proxy with its login) and its **Network adapter**, with the DNS of **Options → Connection**. That covers `get`, `resume`, the video, playlist and gallery commands (yt-dlp and gallery-dl too), the `install-*` commands, and torrents when Torrent settings' **Use the proxy** is on. For one run, `--proxy` takes the place of Options' proxy: `none` (direct, yt-dlp and gallery-dl too, whatever the system's proxy), `system`, or a proxy's address, `http://127.0.0.1:7890`, `https://…`, `socks5://…`, `socks5h://…` (the proxy looks the sites' names up), `socks4://…`, `socks4a://…`. A password is never taken on the command line, where other programs can read it: write the user name in the address (`socks5://ann@127.0.0.1:1080`) and put the password in the `MDM_PROXY_PASSWORD` environment variable. `get` and `resume` also have `--dns` and `--adapter`, and `video-get` and `gallery-get` `--adapter` (`any` for none), for the same.

| Command | What it does |
|---|---|
| `get URL [-o folder\|file] [-c connections] [-H "Header: value"]... [-r referer] [--user-agent agent] [--cookie cookie] [--checksum hash] [--dns choice] [--adapter name] [--proxy proxy] [--mirror URL]...` | Download a file with up to 8 connections (`-c`, 1 to 128), showing progress. `Ctrl+C` pauses it; `resume` continues. `-r` sets the referring page address (Referer header), `--user-agent` sets the request's User-Agent (then the only one sent; without it, MDM speaks as your default browser, and, when a site's bot check refuses that and the way a browser connects too, once more under its own name), `--cookie` sets the Cookie header (a cookie on the command line ends up in the shell's history; `-` reads it from standard input instead). `--checksum` checks the finished file: hex MD5, SHA-1, SHA-256, SHA-512 or CRC32, optionally named (`sha256:…`); a file that doesn't match fails. Without it, a checksum the server sends is checked, and a file that doesn't match it is kept with a `warning:` line (see [Verify checksum](download-list.md#verify-checksum)). `--dns` picks the DNS instead of Options': `system`; a service and how to ask it, `cloudflare-https`, `quad9-tls`, `google-plain`, `adguard-https`, `nextdns-tls`; DNS servers' addresses, `9.9.9.9,149.112.112.112`; or a DNS-over-HTTPS address. It never falls back to the system's DNS. `--adapter` sends every connection through one network adapter instead of Options' (`any` for none), by its name (`Ethernet`, `wg0`) or one of its addresses; when it isn't connected, nothing is sent and the download fails. `--proxy` takes the place of Options' proxy for this run (see above). `--mirror` gives another address of the same file (as many as you like): parts come from it too once it is shown to be the same file, it gets none of the download's cookies, Referer or headers, and one that fails is dropped while the download goes on ([Mirrors](connections-and-speed.md#mirrors)); the lines starting `Mirror` say what each does, and at the end `get` says how much came from each. The app's [site rules](connections-and-speed.md#site-rules) for the address apply too (their headers, User-Agent, browser-like connection, number of connections and proxy), where the command line gives none of the same: `--proxy` goes before every rule's proxy. A link from a file host that one of your debrid accounts (**Options → Accounts**) supports goes through that account, as in the app, and `get` says `through Real-Debrid`; `--direct` downloads the address itself ([Debrid service accounts](debrid.md)). |
| `resume file.mdm.json [-c connections] [-H ...] [-r referer] [--user-agent agent] [--cookie cookie] [--checksum hash] [--dns choice] [--adapter name] [--proxy proxy] [--direct]` | Continue a paused or broken download from the `.mdm.json` file next to it. `-r`, `--user-agent` and `--cookie` set extra headers (`-` reads the cookie from standard input). `--checksum` verifies the finished file for that run. `--dns`, `--adapter` and `--proxy` set the connection's DNS, network adapter and proxy, as for `get`, and the app's site rules apply as for `get`. Through a debrid account, as `get`: the service gives a new link when the old one expired; `--direct` continues from the address itself. |
| `install-gallery-dl` | Install or update gallery-dl, for image galleries: its checksum list is checked against its author's signing key, the program against that list (Windows and Linux x86-64; elsewhere install it yourself). |
| `gallery-get URL [-o folder] [--limit N] [--adapter name]` | Download a gallery's pictures (a Wikimedia Commons category, a Flickr album, ...) into a folder named after it inside `-o`; `--limit` takes at most that many, the first the site lists. Started again, it fetches only the new ones. MDM's own downloader brings the pictures gallery-dl lists, 4 at a time. `--adapter` sends the connections, MDM's and gallery-dl's, through one network adapter, as for `get`. |
| `video-info URL` | What video a page holds (YouTube, Vimeo, ...), and the qualities to choose from. |
| `playlist-info URL [--from N] [--count N]` | A playlist's or channel's videos, one line each as they're listed: its place, length, title and address. Then how many were listed, and yt-dlp's last warning when it gave one (a list that came short says why there: yt-dlp gave up on the site's next page). |
| `playlist-get URL [-f selector] [-o folder] [-c pieces] [--split-chapters] [--subs langs] [--auto-subs] [--embed-subs] [--container mp4\|mkv] [--from N] [--count N] [--name-template T]` | Download a playlist's or channel's videos one after another, into a folder named after the list inside `-o`. `-f` is one quality for all, as for `video-get` (by default each video's best; `bv*[height<=720]+ba/b[height<=720]` = up to 720p; `bv[vcodec^=avc]+ba[acodec^=mp4a]/b[vcodec^=avc][acodec^=mp4a]` = the most compatible, H.264 with AAC; `ba` = the original sound; `mp3:320`, `opus:`, `flac:` as for `video-get`). `-c`, `--split-chapters`, `--subs`, `--auto-subs`, `--embed-subs` and `--container` as for `video-get`, for every video (a video without the language asked is saved without subtitles; a sound alone has none). `--name-template "{number} - {title}"` names each video from a template, as the window's **File names** does ([A playlist's file names](video.md#playlist-file-names)); by default its title. |
| `video-get URL [-f selector \| -q height\|compatible] [-o folder] [-c pieces] [--subs langs] [--auto-subs] [--embed-subs] [--split-chapters] [--container mp4\|mkv] [--adapter name]` | Download a video. Without `-f` or `-q`, the best quality, the one the Download video window starts on: with ffmpeg the best picture with the best sound joined to it (a site whose pictures and sounds come apart, such as Bilibili, needs ffmpeg for a video), else the best file with both. `-q 1080` (or `720p`) takes that height, or the nearest below it the page offers (else the nearest above), and says so. `-q compatible` takes the most compatible quality, as the window's **Most compatible (H.264 + AAC)**: the best H.264 picture with AAC sound, in an MP4 that plays in every editor, TV and phone; a page without one says so (nothing is converted). `-f` takes a quality's selector from `video-info` (`b` = the best single file; `ba` = the sound alone as the site has it, not converted; `mp3:320`, `mp3:256`, `mp3:192` or `mp3:128` = the sound as an MP3 at that bitrate, `mp3:0` at its best variable one; `opus:` = as Opus; `flac:` = as FLAC, lossless but no better than the site's sound; conversions need ffmpeg; `subs:` = the subtitles alone, those `--subs` names, without the video, as the window's **Subtitles only**; `thumb:` = the video's thumbnail alone, the largest picture the site has, saved as a `.jpg`, as the window's **Thumbnail only**). `-c`: MDM's own downloader brings each stream yt-dlp finds over this many connections (8 by default, 1 to 128), a stream in pieces (HLS, DASH) this many pieces at once. `--subs` saves subtitles beside it: language codes from `video-info` (`en,fr`), or `all` for every one the uploader gave; `--auto-subs` takes the site's automatic captions instead; `--embed-subs` puts them into the video (needs ffmpeg, MP4 or MKV). With ffmpeg, the video's chapters go into the file too, as Download video's **Embed chapters** does. `--split-chapters` splits the video into numbered chapter files without re-encoding, beside the main video. `--container mkv` saves the video as an MKV, as the window's file type does: every stream copied into it as it comes, its sound and subtitle tracks kept, nothing encoded again (needs ffmpeg; without it the command stops and says so); `mp4`, the default, as before. A sound alone, the subtitles alone and the thumbnail alone keep their own files. `--adapter` sends the downloads' connections, and yt-dlp's (and ffmpeg's), through one network adapter, as for `get`; when it isn't connected, nothing starts. When no format of the page matches, the error lists the ones it offers, as `video-info` does. |
| `update-helpers` | Check MDM's own helpers (yt-dlp, ffmpeg, gallery-dl, Node.js) for newer versions now, install them (each checked as its first install was), and print their versions. A helper a download is using switches to its new version once that download ends. Programs you chose in Helpers, and your system's, are yours to update. |
| `install-ytdlp`, `install-ffmpeg`, `install-js-runtime` | Install or update the helpers videos need: yt-dlp (checked against its signing key), ffmpeg (MDM's own slim build for x64, ARM64 and 32-bit Windows, and for Linux and macOS on x64 and ARM64, named in MDM's signed list of checked builds; on Windows the copy MDM's installer or zip brought is put in place first, with no download; in a Flatpak MDM uses its runtime's) and MDM's own JavaScript runtime, which yt-dlp needs for YouTube's qualities: Node.js's newest LTS build (its checksum list checked against Node.js's releasers' keys; Windows, Linux and macOS). A runtime already on your computer, or one chosen in Helpers, is still used first, and the command says so. `install-deno`, its earlier name, does the same. |
| `torrent-info SOURCE` | A torrent's name, files (numbered) and size; `SOURCE` is a magnet link or a `.torrent` file. |
| `torrent-get SOURCE [-o folder] [--files 0,2] [--use-existing]` | Download a torrent, or only some of its files. If some of its files are already in the folder, it stops and names them; `--use-existing` uses them instead (what matches is kept, the rest downloaded). With Torrent settings' **Add the trackers of this public list to public torrents** on, a public torrent gets the list's trackers too, as in the app. Any trackers you listed in Torrent settings' **Own trackers...** window are added to new public torrents the same way. |
| `torrent-create PATH -o file.torrent` | Make a `.torrent` of a file or folder, a folder's files listed by name (peers find it through the DHT). |
| `status [--id N] [-s status] [--search text] [-c category] [-q queue] [-l limit]` (or `list`) | The running app's downloads, as JSON, with their ids (the automation API must be on). Optional flags filter by id, status, search string, category or queue, or limit the count. |
| `pause ID...`, `start ID...` | Pause running downloads, or start (resume) stopped, queued or failed ones, in the running app. |
| `remove ID...`, `delete ID...` | Take downloads off the running app's list: `remove` keeps their files, `delete` deletes them too. A running download is paused first (`pause`). |
| `add URL [-o folder] [-f name] [-c category] [-q queue] [--checksum hash] [-r referer] [--user-agent agent] [--cookie cookie] [--private] [-l] [-s]` | Hand a download to the running app. `-o` sets the folder, `-f` the file name, `-c` the category, `-q` the queue, `--checksum` sets the required hash, `-r` the referring page address (Referer header), `--user-agent` sets the request's User-Agent, `--cookie` sets the Cookie header (a cookie on the command line ends up in the shell's history; `-` reads it from standard input instead), `--private` marks it as a private window's download (kept apart from normal windows' downloads, saved in the list only while **Options → General → Keep private-window downloads in the list** is on, as it is by default), `-l` queues it without starting, and `-s` skips the Download File Info dialog. Prints `{"id": N}` on success. |
| `start-queue [name] [-q name]`, `stop-queue [name] [-q name]` | Start or stop a download queue in the running app (automation API). Starts or stops the main queue if omitted. |
| `pair` | Show a new code to pair a phone or remote browser with the running app's remote control: its web addresses, pairing code and a QR code. |
| `devices`, `pair-with ADDRESS CODE`, `send DEVICE [ID...] [--url URL]`, `unpair DEVICE` | Send to device (automation API): the MDMs the running app sends to and those found on the network; pair with another MDM's remote control with the code it shows; send it downloads of the list (a finished one as its file) or an address; unpair, on both sides. See [Send downloads to a phone or another computer](remote-control.md#send-downloads-to-a-phone-or-another-computer). |
| `api on`, `api off` | Turn the running app's automation API on or off. |

`misterdownloadmanager-cli help <command>` shows every option. A command that fails (the app isn't running, it answers with an error, a download breaks) exits with code 1. For example:

```
misterdownloadmanager-cli get https://example.com/big.iso -o D:\Downloads -c 16 --checksum sha256:9f86d0…
misterdownloadmanager-cli video-get "https://www.youtube.com/watch?v=aqz-KE-bpKQ" -q 720
misterdownloadmanager-cli torrent-get "magnet:?xt=urn:btih:…" --files 0
```

### JSON for scripts and programs

With `--json` (before or after the command), every command prints JSON instead of text, one object per line, for scripts and AI agents to read:

| Command | Prints |
|---|---|
| `get`, `resume` | `{"event": "through", "service"}` first when the download goes through a debrid account, then a `{"event": "progress", "downloaded", "size", "speed", "connections", "segments"}` line every half second, then `{"event": "done", "path", "size", "seconds"}` (with `"warning"` when the file didn't match the checksum its server sent, and was kept; with `"size_unchecked"` when the server never said the file's size, not even when asked again, so whether all of it arrived couldn't be checked); with `--mirror`, `{"event": "mirror", "text"}` lines as the mirrors are checked, used or dropped, and `{"event": "sources", "own", "mirrors": [{"url", "bytes", "state"}]}` before `done`; or `{"event": "paused", "state"}` after `Ctrl+C` (`state` is the file `resume` takes). |
| `video-get` | Without `-f`, `{"event": "quality", "label", "format", "height", "asked", "nearest"}` first: the quality taken, `asked` the height of `-q` (`"compatible"` for `-q compatible`, else `null`) and `nearest` whether that height wasn't offered. Then `{"event": "progress", "downloaded", "size", "speed"}` lines, `{"event": "note", "text"}` for what the download's log says (a quality the servers don't give, taken at the nearest below), then `{"event": "done", "path", "subtitles", "subtitle_problems"}`: the subtitle files saved beside it, and the languages the site refused (`{"code", "name", "reason", "beside"}`; `beside`: they came on a second try, beside the video instead of in it). |
| `torrent-get` | `{"event": "progress", "phase", "downloaded", "size", "speed", "peers", "peers_seen"}` lines, then `{"event": "done", "path", "size"}`, or `{"event": "stopped", "downloaded", "seconds"}` with `--seconds`. |
| `video-info` | `{"title", "choices": [{"label", "format", "size", "approx", "height", "fps", "codec", "range"}], "subtitles": [{"code", "name", "automatic"}], "declared"}`; `declared` is the address of the video the page says it is about, when that one was looked up instead of the first player in its HTML (on a site yt-dlp has no reader of its own for), else `null`; a choice's `format` is what `video-get -f` takes (the very formats it was sized from, as `401+251`, then the nearest of the same codec and height should those be gone, then of any codec), `approx` says its `size` is an estimate, `codec` is `AV1`, `VP9`, `H.264`…, `range` is `HDR` (or `SDR` beside an HDR choice); a subtitle's `code` is what `--subs` takes. |
| `torrent-info` | `{"name", "info_hash", "size", "files": [{"index", "size", "path"}]}`. |
| `torrent-create` | `{"info_hash", "path"}`. |
| `install-ytdlp`, `install-ffmpeg`, `install-js-runtime` | `{"tool", "version", "path"}`; `install-js-runtime` adds `used`, the runtime yt-dlp uses (`{"runtime", "version", "path"}`). |
| `update-helpers` | One `{"tool", "status", "version"}` per helper; `status` is `up-to-date`, `updated`, `ready` (in use once its downloads end), `skipped` (you went back from the newest), `not-ours`, `busy` or `failed` (with `error`). |
| `status`, `pause`, `start`, `remove`, `delete`, `start-queue`, `stop-queue`, `add`, `pair`, `devices`, `pair-with`, `send`, `unpair`, `api` | The app's answer, which is JSON already (see below). |

Sizes are in bytes (`null` while unknown), speeds in bytes per second. A failure prints `{"error": "…"}` and exits with code 1; when `video-get` finds no format of the page to download, the error comes with `"choices"` (as `video-info`'s) and `"formats"` (yt-dlp's own: `{"id", "ext", "height", "video", "audio"}`). For example:

```
misterdownloadmanager-cli --json get https://example.com/big.iso -o D:\Downloads
{"event":"progress","downloaded":4194304,"size":1073741824,"speed":52428800,"connections":8,"segments":8}
…
{"event":"done","path":"D:\\Downloads\\big.iso","size":1073741824,"seconds":20.4}
```

## The automation API

Other programs can ask the running app what it is downloading, and pause, start, remove or delete downloads. The API is **off by default**; turn it on with `misterdownloadmanager-cli api on` (and off with `api off`).

### How a program talks to MDM

1. While it runs, MDM listens on a port of `127.0.0.1` (this computer only) and writes the port and a secret token to `ipc.json` in its data folder:
   - Windows: `%APPDATA%\misterdownloadmanager\ipc.json`
   - macOS: `~/Library/Application Support/misterdownloadmanager/ipc.json`
   - Linux: `~/.local/share/misterdownloadmanager/ipc.json`
   - A [portable copy](portable.md): `data\ipc.json` next to the program.

   The token changes at every start; only programs that can read your data folder (yours) can use it.
2. Connect to that port and send one line of JSON: the token and the command's fields, e.g. `{"token": "<token>", "query": "list"}`.
3. MDM answers with one line: `ok` for a command, or a JSON object for a question.

### What it understands

| Fields (besides `token`) | Answer |
|---|---|
| `{"query": "list"}` | Every download and the total speed: `{"downloads": [{"id", "file", "url", "path", "status", "size", "downloaded", "speed", "added", "category", "error"}], "speed": bytes per second, "queues": [{"name", "running", "ids"}], "categories": [{"key", "name"}], "free": bytes}`. `status` is `Queued`, `Downloading`, `Stopped`, `Complete` or `Error`; `size` is `null` while unknown; `error` (why it failed) is there only for a download in `Error`; `category` is a category's `key`; `free` is the free space where downloads go (`null` when unknown). Only while the API is on. |
| `{"action": "pause", "ids": [3, 4]}` | Acts on downloads by id: `"pause"`, `"start"`, `"remove"` (file kept) or `"delete"` (file deleted too). Answers `{"done": [3], "skipped": [{"id": 4, "why": "not running"}]}`; a running download must be paused before it is removed or deleted. `"pause"` on a finished torrent being shared stops its sharing, as **Stop** does. Only while the API is on. |
| `{"action": "start_queue", "queue": "Main download queue"}` | Starts (or with `"stop_queue"`, stops) the queue of that name (a name from the list's `queues`; default: the main download queue). Answers `{"done": [], "skipped": []}`, or `{"error": …, "code": "unknown-queue"}`. Only while the API is on. |
| `{"api": true}` / `{"api": false}` | Turns the API on or off: `{"api": true}`. |
| `{"url": "https://…", "dir": "D:\\Files", "name": "a.zip", "silent": true}` | Adds a download, as the command line's `/d /p /f /n` do (`"later": true` is `/a`); `ok`. `"category"` (a key from the list's `categories`) puts it in that category's folder instead of the one its type picks; `"queue"` (a queue's name) is the queue it waits in with `"later"`. Also with the API off, like the command line. |
| `{"start_queue": true}` | Starts the main download queue; `ok`. |

An unknown question or action is answered `{"error": "…"}`, as is a question while the API is off (then with `"code": "api-off"`, for programs to check: the error text may change). A wrong token is answered `denied`. When MDM is already handling as many requests as it takes at once, it answers `busy`: nothing was done, and the line can be sent again a moment later.

A command (answered `ok`) may carry an `"id"` of your own: letters, digits and `-`, at most 64, different for each command. If its answer doesn't come back (the line closed, or a wait ran out), send the same line again with the same `id`: MDM does it once, however many of those lines reach it, and answers `ok` to each. Without an `id`, each line is a new command. A second launch of the program (`misterdownloadmanager.exe /d …`, `/exit`) does this by itself.

Every request and answer is described, field by field, in a JSON Schema: [automation-api.schema.json](automation-api.schema.json) (also at `https://misterdownloadmanager.com/automation-api.schema.json`). It is made from the code the app answers with, so it stays exact; programs can check what they send and read against it, or generate their types from it.

### Examples

PowerShell (Windows):

```powershell
$ep = Get-Content "$env:APPDATA\misterdownloadmanager\ipc.json" | ConvertFrom-Json
$client = New-Object Net.Sockets.TcpClient("127.0.0.1", $ep.port)
$stream = $client.GetStream()
$writer = New-Object IO.StreamWriter($stream); $reader = New-Object IO.StreamReader($stream)
$writer.WriteLine((@{ token = $ep.token; query = "list" } | ConvertTo-Json -Compress))
$writer.Flush()
$reader.ReadLine() | ConvertFrom-Json | Select-Object -ExpandProperty downloads | Format-Table file, status, downloaded, size
$client.Close()
```

Python:

```python
import json, os, socket

ipc = os.path.join(os.environ["APPDATA"], "misterdownloadmanager", "ipc.json")  # see above elsewhere
ep = json.load(open(ipc))
with socket.create_connection(("127.0.0.1", ep["port"])) as s:
    s.sendall((json.dumps({"token": ep["token"], "query": "list"}) + "\n").encode())
    answer = json.loads(s.makefile().readline())
for d in answer["downloads"]:
    print(d["file"], d["status"], d["downloaded"], d["size"])
```

To add a download instead, send `{"token": "…", "url": "https://example.com/a.zip", "silent": true}`.
