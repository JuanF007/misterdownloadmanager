### Fixed

- **Videos sent from the browser to MDM running without a window**
  ([discussion 3513](https://github.com/anefzaoui/misterdownloadmanager/discussions/3513)): with
  `--headless`, the **Download video** button said "Sent to Mister Download Manager" and nothing
  downloaded. Its menu now lists the video's qualities there too, and the one you pick downloads by
  itself. A video sent without a quality is downloaded in the best one, and if that fails, its line
  in the list says why.
