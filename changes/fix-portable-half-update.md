### Fixed

- **An update of a portable copy that is stopped no longer leaves MDM without its program**
  ([#2728](https://github.com/anefzaoui/misterdownloadmanager/issues/2728)): with the Windows zips
  and the Linux tar.gz, a power cut or a full disk during **Update now** could leave no program to
  start, or files of both versions. The new files are now all brought beside the program first, and
  each takes its place in one step, the program last. The next start finishes the update, or puts
  the old version back.
