### Fixed

- **A server that hangs up on browsers no longer fails the download**
  ([#3470](https://github.com/anefzaoui/misterdownloadmanager/issues/3470)): Hetzner's speed test
  files close the connection, without any answer, on whatever says it is a browser, as MDM does.
  When that happens twice, MDM now asks once under its own name, and remembers the site for the
  session. If the site later turns that name away, MDM asks as before again. A User-Agent you
  chose yourself is never replaced.
