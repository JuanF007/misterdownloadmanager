### Fixed

- **Files left behind when MDM closes in the middle of a delete**: closing MDM, shutting Windows
  down or a crash while the files of many deleted downloads were still going left the rest of them
  on the disk, off the list and without a word. MDM now writes down what is still to be deleted, and
  its next start finishes it in the background, to the Recycle Bin or for good as you chose. A file
  that was changed or replaced meanwhile, or that is in the list again, is kept. Deleting thousands
  of videos at once is also faster.
