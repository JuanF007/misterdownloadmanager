### Fixed

- **Deleted files: none left behind, and none taken by mistake** ([#2728](https://github.com/anefzaoui/misterdownloadmanager/issues/2728), [#2732](https://github.com/anefzaoui/misterdownloadmanager/issues/2732)):
  when MDM closes or crashes while it deletes a torrent's files, or while it clears a file to
  download it again, the next start finishes the job. A file that was changed or replaced since,
  or that another download uses, stays. And a file the Recycle Bin refused is no longer deleted
  with a video of a similar name that was deleted together with it.
