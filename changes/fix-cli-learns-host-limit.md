### Fixed

- **Command line: a server that allows only a few connections is no longer asked for more all
  through the download**: `get` and the other commands now learn a server's limit, as the app
  does, instead of every refused connection asking again until the end.
