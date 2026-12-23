### Fixed

- **A torrent's speed follows its data as it arrives** ([#3670](https://github.com/anefzaoui/misterdownloadmanager/issues/3670), thanks to [@hamodkeddo](https://github.com/hamodkeddo)):
  the speed was worked out from whole checked pieces, so with large pieces it said 0 and
  "Connecting..." for seconds, then double the connection's speed. The speed, the time left and
  the status now follow every block received, in the progress window, the list, the notification
  area, the browser add-on, the phone app and its notifications. Downloaded and the percentage
  still count checked pieces only. While MDM checks a torrent's files, it no longer shows how fast
  it reads them as a download speed.
