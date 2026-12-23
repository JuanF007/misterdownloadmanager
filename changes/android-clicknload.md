### Added

- **Android: Click'n'Load in MDM's own browser** ([#2743](https://github.com/anefzaoui/misterdownloadmanager/issues/2743)):
  a link site's **Click'n'Load** button hands its links to Link grabber on the phone itself, in the
  site's package and with its archive password. Turn it on in **Settings → Link grabber → Accept
  Click'n'Load in MDM's browser** (off by default). MDM asks once for each site and names it, and
  nothing is downloaded before you choose. It works in MDM's browser only, opens no port, and isn't
  in the Google Play version. As on the desktop, a site that first checks for JDownloader may still
  say it isn't installed. See [the browser on Android](docs/android-browser.md#clicknload).
