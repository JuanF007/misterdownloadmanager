### Fixed

- **A portable copy moved to another drive keeps its helpers**
  ([#3273](https://github.com/anefzaoui/misterdownloadmanager/issues/3273); thanks to
  [@chacha125](https://github.com/chacha125)): after its folder was moved, from C: to D: for
  example, MDM counted the yt-dlp, ffmpeg and Node.js inside it as missing and offered to download
  them again. It now finds them where they are. The same goes for gallery-dl and Mesa.
