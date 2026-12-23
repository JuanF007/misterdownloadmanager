### Fixed

- **Linux (KDE Plasma):** "Show only in popup" for MDM's tray icon is kept across restarts. The icon's id had MDM's process number in it, so Plasma saw a new icon at every start and put it back in the panel (#3150).
