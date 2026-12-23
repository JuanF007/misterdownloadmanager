# Use MDM as an aria2 RPC server

[← Back to docs index](README.md)

Many programs know how to hand a download to **aria2** over its JSON-RPC interface: AriaNg and
other web front-ends, browser add-ons made to send downloads to aria2, NAS dashboards, scripts
and userscripts. MDM answers the same calls, so all of them can send their downloads to MDM
with no change on their side: give them MDM's address and secret instead of aria2's.

A download added this way is like any other in MDM: it goes in its category (and its folder),
shows in the list, follows the speed limits and the queues, and tells you when it's done. A
magnet link or a `.torrent` file becomes a torrent of the list.

## Turn it on

**Options → Remote → aria2 RPC...**:

![Options: Remote, aria2 RPC](images/options-aria2.webp)

- **Answer aria2 RPC calls** (off by default).
- **Port** — 6800 by default, aria2's own, the one its programs try first. If aria2 itself runs
  on this computer, choose another port (or stop aria2): the window says when the port is taken.
- **Also from the local network (Remote's Listen on)** — off: only programs on this computer can
  call it (`127.0.0.1`). On: also the devices on your local network, on the addresses chosen in
  **Options → Remote → Listen on** (every private local network address, unless you chose one).
  Never on an address the internet reaches by itself.
- **Let web pages use it (AriaNg in a browser tab)** — off: programs, scripts and browser
  add-ons can call MDM, but a web page of another site can't (as aria2 without its
  `--rpc-allow-origin-all`). Tick it to use AriaNg in a browser tab.
- **Secret** — what every call carries, aria2's "RPC secret token". MDM makes a long random one
  the first time; **Copy secret** copies it, **New secret** makes another (programs then need the
  new one), and you can type your own (at least 16 characters, no spaces).
- **Address** — what to give programs: `http://127.0.0.1:6800/jsonrpc` (or
  `ws://127.0.0.1:6800/jsonrpc` for a WebSocket). From another device, use this computer's local
  network address instead of `127.0.0.1`.

The changes apply when you click **OK** in Options.

On a server without a window ([Run MDM on a server](server.md)), the same settings come from the
environment: `MDM_ARIA2=on`, `MDM_ARIA2_PORT=6800`, `MDM_ARIA2_SECRET=…`,
`MDM_ARIA2_NETWORK=on` and `MDM_ARIA2_PAGES=on` (or `--aria2 on`, `--aria2-port`,
`--aria2-network on`, `--aria2-pages on`). Without `MDM_ARIA2_SECRET`, MDM makes a secret (or
keeps the one it made before) and writes it to the file `aria2-secret` in its data folder,
readable by that user only; at start it says where that file is, never the secret itself (a
server's output often ends up in logs other people can read). In Docker, publish the port (`-p 6800:6800`) and set `MDM_ARIA2_NETWORK=on`:
the container's own address is a local network address.

## AriaNg

[AriaNg](https://github.com/mayswind/AriaNg) is a web page that controls aria2. To point it at
MDM:

1. In MDM, tick **Answer aria2 RPC calls** and **Let web pages use it**, and click **OK**.
2. In AriaNg, open **AriaNg Settings**, then the **RPC** tab (`127.0.0.1` at the top), and set:
   - **Aria2 RPC Address**: `127.0.0.1`, port `6800` (MDM's), path `jsonrpc`
   - **Aria2 RPC Protocol**: `WebSocket` (or `HTTP`)
   - **Aria2 RPC Secret Token**: MDM's secret (**Copy secret**)
3. Reload the page. AriaNg shows MDM's downloads, and its **New** adds to MDM.

AriaNg shows MDM's list: what is downloading, waiting and paused, and what finished, failed or
was removed. Pause, resume and remove work on MDM's downloads, and MDM's speed limit for all
downloads and its main queue's downloads at once are AriaNg's **Global Download Speed Limit**
and **Max Concurrent Downloads**. Its **Aria2 Status** page says the version is 1.37.0, and among
the features, **Mister Download Manager** and its version.

## Browser add-ons made for aria2

Add-ons that send the browser's downloads to aria2 (such as Aria2 Explorer for Chrome and Edge)
send them to MDM the same way: in the add-on's settings, set the RPC address to
`http://127.0.0.1:6800/jsonrpc` and its secret to MDM's. An add-on calls from its own extension
origin, so **Let web pages use it** isn't needed.

MDM's own browser add-on does more for MDM than these can: it hands over the cookies and page a
download needs, the browser's own download once MDM has it, and videos and link lists. See
[Browser integration](browser-integration.md).

## Scripts

Every call is a JSON-RPC 2.0 request posted to the address, its secret first, as
`token:<secret>`:

```sh
curl -s http://127.0.0.1:6800/jsonrpc -d '{"jsonrpc":"2.0","id":"1","method":"aria2.addUri",
  "params":["token:YOUR-SECRET",["https://example.com/big.iso"],{"dir":"D:\\ISO","split":"8"}]}'
```

```python
import json, urllib.request

def aria2(method, *params):
    body = {"jsonrpc": "2.0", "id": "1", "method": method,
            "params": ["token:YOUR-SECRET", *params]}
    req = urllib.request.Request("http://127.0.0.1:6800/jsonrpc", json.dumps(body).encode())
    return json.load(urllib.request.urlopen(req))["result"]

gid = aria2("aria2.addUri", ["https://example.com/big.iso"])
print(aria2("aria2.tellStatus", gid, ["status", "completedLength", "totalLength"]))
```

A batch (an array of requests) and `system.multicall` work as with aria2; so does the GET form
(`/jsonrpc?method=…&id=…&params=<Base64>`), but not JSONP (`jsoncallback`).

## What MDM answers

| Methods | What MDM does |
|---|---|
| `aria2.addUri` | Adds a download (http, https, ftp, ftps) or a magnet link; with several addresses, MDM downloads from the first. |
| `aria2.addTorrent` | Adds a `.torrent` file (Base64), up to 10 MB. |
| `aria2.pause`, `forcePause`, `pauseAll`, `forcePauseAll` | Pauses a running download; a waiting one leaves its queue until it is resumed. |
| `aria2.unpause`, `unpauseAll` | Starts a paused download again. |
| `aria2.remove`, `forceRemove` | Takes a download off MDM's list, its file kept (a running one is stopped first). Its result stays, `removed`, until cleared. |
| `aria2.tellStatus`, `tellActive`, `tellWaiting`, `tellStopped`, `getFiles`, `getUris`, `getServers`, `getPeers`, `getGlobalStat` | MDM's downloads and numbers, in aria2's shapes (`keys` and the pages of `tellWaiting` / `tellStopped` as aria2 takes them). `getPeers` answers an empty list. |
| `aria2.getOption`, `changeOption` | A download's folder, name, connections and speed limit; changing its connections takes effect at its next start, its speed limit at once. |
| `aria2.getGlobalOption`, `changeGlobalOption` | MDM's folder for new downloads, connections, speed limit for all downloads, and the main queue's downloads at once (the last two can be changed). |
| `aria2.purgeDownloadResult`, `removeDownloadResult` | Clears finished, failed and removed downloads from aria2's view; MDM's list keeps the finished and failed ones. |
| `aria2.getVersion`, `getSessionInfo`, `saveSession`, `system.listMethods`, `system.listNotifications` | As aria2 (MDM saves its list by itself). |

Over a WebSocket, MDM sends aria2's notifications: `aria2.onDownloadStart`, `onDownloadPause`,
`onDownloadStop`, `onDownloadComplete`, `onDownloadError` and `onBtDownloadComplete` (a torrent
that finished and goes on sharing), within a second of the change.

The options an add takes, as aria2 writes them:

| Option | In MDM |
|---|---|
| `dir`, `out` | The folder (a whole path) and the file's name (a plain name: a folder in it is left out). |
| `header` | Headers sent with the download's requests (`Cookie: …` among them); a `Referer` or `User-Agent` header goes as those, in the option's place when both are given. |
| `referer`, `user-agent` | Sent with its requests (`referer` `*`: the address itself). |
| `split`, `max-connection-per-server` | Its number of connections (the smaller of the two), within MDM's limit (32, or 128 when Options allow more). |
| `all-proxy`, `http-proxy`, `https-proxy` | Its own HTTP proxy, instead of Options'. |
| `max-download-limit` | Its own speed limit. |
| `pause` | Added paused. |
| `select-file` | A torrent's files to download (`1,3-5`). |
| `checksum` | The checksum the finished file must have (`sha-256=…`, `sha-1`, `sha-512`, `md5`). |
| `gid` | The GID it gets. |

Every other option of aria2's own is accepted and left to MDM's settings; a name aria2 doesn't
know is refused, as aria2 refuses it.

## How it differs from aria2

- **GIDs.** A download added this way keeps the GID it was given (MDM saves it with the list, so
  it is the same after a restart). MDM's other downloads have GIDs too, made from their place in
  the list (`6d646d…`). A GID's first digits are enough when only one download starts with them.
- **Statuses.** Downloading (and a torrent sharing) is `active`; waiting in a queue or added for
  later is `waiting`; stopped is `paused`; then `complete`, `error`, and `removed`.
- **Not answered:** `aria2.addMetalink`, `changePosition`, `changeUri`, `shutdown` and
  `forceShutdown` (MDM isn't shut down over RPC). Programs that call them get aria2's "method not
  found".
- **Clearing results** hides them from aria2's programs only, and the hidden ones stay hidden
  after a restart; a finished or failed download stays in MDM's list until you remove it there.
- **Global options** MDM has no use for (aria2's log, its session file, a new folder for every
  download) are accepted and ignored.
- **Downloads from a private window** aren't shown to aria2's programs.
- **The Google Play edition** of the Android app doesn't download from YouTube, whoever sends the
  address: such an add is refused.

## Security

**The secret is full control of your downloads.** Whoever has it can add downloads (to MDM's
folders, or, for a program on this computer, any folder), pause and remove them, change the
speed limit and how many run at once, and see every download in the list, with its address
whole: a signed link's query (its token, its signature) included. Only downloads from a private
window are never shown. Give it only to programs you trust, as you would a password, and make
a new one (**New secret**) if one may have leaked.

- **Off by default.** Nothing listens until you tick **Answer aria2 RPC calls**.
- **A secret on every call.** Each call must carry the secret (`token:<secret>`), each one inside
  `system.multicall` too; only `system.listMethods` and `system.listNotifications`, which say
  nothing about you, don't need it. A wrong or missing secret is answered `Unauthorized`, and no
  other secret in the same request is read (a batch or a multicall tries one secret, not
  hundreds). After a wrong one, nothing from that address is read for a second; a web page on
  this computer is counted apart, so a page that guesses slows only itself. All callers together
  get ten wrong secrets a second at most. A secret you type needs at least 16 characters.
- **This computer only, unless you allow the network.** It listens on `127.0.0.1`; with the local
  network allowed, on the remote control's local network addresses too, never on every address
  at once, so an adapter the internet reaches is never opened by surprise. Don't forward its port
  on your router: use a VPN to reach it from outside.
- **Web pages kept out.** A request must be sent to one of this computer's names or addresses, so a
  web page that points its own name at your computer (DNS rebinding) is refused. A web page of
  another site can't call it, nor read its answers, unless you tick **Let web pages use it**; even
  then, only with the secret. JSONP isn't answered. A WebSocket must send a call with the secret
  within 10 seconds or it is closed, and it is told of downloads only after it has.
- **Folders.** A program on this computer may choose any folder, as MDM's command line can, but
  a network share (`\\server\share`) only when it is one of MDM's download folders. Everyone else
  (a web page, a browser add-on, a device on the local network) may only choose one of MDM's
  download folders or a folder inside one, never a network share or a `\\?\` path. A file's name
  is always a plain name.
- **Nothing runs.** aria2's options that run a command when a download starts or ends
  (`on-download-complete` and the others) are accepted and never run; its options that write
  files (`log`, `save-session`) are ignored.
- **Nothing private in the answers.** Answers never include a download's headers or cookies, and
  an address's password is left out (its query isn't: see above).
- **Limits.** A request is at most 16 MB from this computer and 4 MB from the local network,
  refused by its length before it is read; a few are read at once, each within 30 seconds; a
  request holding too many JSON values (or a batch of more than 256 calls) is refused before it is
  parsed; a WebSocket message is at most 2 MB (a larger `.torrent` file goes over HTTP), and at
  most 16 WebSockets are open at once; a connection idle for 30 seconds is closed. Anything that
  isn't proper JSON-RPC is answered with an error, never taken.
- **The secret on disk** is kept in the system's keychain (Windows Credential Manager, the
  Secret Service, the macOS keychain), as MDM's other passwords. A server without a window that
  made its own keeps it in `aria2-secret` in its data folder, readable by its user only.

See also: [Command line and automation](command-line.md) for MDM's own automation API, and
[Control MDM from your phone](remote-control.md).
