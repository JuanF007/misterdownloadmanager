### Added

- **Android: MDM from GitHub updates itself** ([#2743](https://github.com/anefzaoui/misterdownloadmanager/issues/2743)):
  when a newer version is out, the app says so over your downloads, and **Update now** downloads
  it, checks it and hands it to Android, which asks you before it installs. The first time, MDM
  asks whether it may update from GitHub; on mobile data it asks first and says the size. Running
  downloads aren't cut off: the update waits for them, or pauses them and resumes them after. Your
  list and settings stay. The Google Play version has none of this: Google Play updates it. This
  works from the first version that has it: that one is still installed by hand. See
  [MDM on Android](docs/android.md#update-it).
