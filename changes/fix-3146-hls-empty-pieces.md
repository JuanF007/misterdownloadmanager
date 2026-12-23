### Fixed

- **HLS pieces that hold no media** ([#3146](https://github.com/anefzaoui/misterdownloadmanager/issues/3146)):
  a piece answered with only a picture (or with nothing at all) is asked again, a picture in
  front of a piece is taken off, and a piece that stays empty after its retries is left out of
  the video as a piece gone for good is, the log saying which, instead of being saved as it came.
