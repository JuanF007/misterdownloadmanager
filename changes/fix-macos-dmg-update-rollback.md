### Fixed

- **macOS: Update now could leave no app in Applications**
  ([#3651](https://github.com/anefzaoui/misterdownloadmanager/issues/3651)): an update stopped
  half-way left only `Mister Download Manager.app.old`. The new version now takes the old one's
  place in one step, the old one comes back if that fails, closing MDM before that step keeps the
  version you have, and macOS no longer runs the updated app from a temporary folder.
