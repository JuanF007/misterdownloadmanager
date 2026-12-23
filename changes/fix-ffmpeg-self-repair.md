### Fixed

- **MDM's own ffmpeg repairs itself**
  ([#3540](https://github.com/anefzaoui/misterdownloadmanager/issues/3540)): when the ffmpeg that
  MDM installed can't start, for example because a security program removed one of its files, a
  video download now installs it again, checked like the first time, and goes on to join the
  picture and the sound. If the new copy can't start either, the download says so and names the
  folder to allow in the security program. An ffmpeg you chose yourself is never replaced.
