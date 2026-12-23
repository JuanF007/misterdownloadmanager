### Fixed

- **Click'n'Load: the last link of some sites' packages came with stray characters at its end**
  ([#2743](https://github.com/anefzaoui/misterdownloadmanager/issues/2743)): from sites that pad
  their encrypted list the way common libraries do, not with zeros. The link is read clean now, on
  the desktop and on Android.
