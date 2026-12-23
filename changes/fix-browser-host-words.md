### Fixed

- **Chrome and Edge can't connect while Firefox does: MDM says why**
  ([#3620](https://github.com/anefzaoui/misterdownloadmanager/issues/3620)): on Windows, **Test
  browser integration** now starts MDM's helper program the way Chrome and Edge do, and says what
  to do when that fails, such as a ComSpec environment variable that no longer names Command
  Prompt. The extension's popup shows the browser's own words when the connection fails.
