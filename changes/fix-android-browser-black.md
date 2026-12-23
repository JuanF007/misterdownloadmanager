### Fixed

- **Android: the browser opens without a black screen or a freeze while it starts** ([#3532](https://github.com/anefzaoui/misterdownloadmanager/issues/3532),
  [#3266](https://github.com/anefzaoui/misterdownloadmanager/issues/3266)): the first time the
  built-in browser opened after the app started, the app waited for Android's browser engine to be
  read from the phone's storage: a black screen, then "isn't responding" on a slow or busy phone.
  And in dark mode the page's area stayed plain black until the site answered. The browser's screen
  now shows at once, with a spinner in the app's colours until the page comes. If a page stays
  black after that on your phone, that is still being looked into.
