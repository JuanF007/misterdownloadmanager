### Fixed

- **A broken ffmpeg no longer holds a video download**
  ([#3540](https://github.com/anefzaoui/misterdownloadmanager/issues/3540)): on Windows, a missing
  file of ffmpeg or yt-dlp opened Windows' own "DLL was not found" box, and the download stood
  still until someone answered it. MDM's helper programs now start without that box, so the
  download goes on or says what is wrong.
