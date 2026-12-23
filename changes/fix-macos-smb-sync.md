### Fixed

- **Downloads to a network share on a Mac stopped after a few seconds with "Operation not supported"** ([#3252](https://github.com/anefzaoui/misterdownloadmanager/issues/3252)):
  saving the progress asked the share for a kind of flush that SMB shares don't have. MDM now uses
  the share's own flush there, for progress, for the finished file, for a move to the share and for
  torrents. A disk that is full or failing still stops the download, as before.
