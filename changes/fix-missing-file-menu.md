### Fixed

- **A download whose file is gone no longer offers what needs the file** ([#3674](https://github.com/anefzaoui/misterdownloadmanager/issues/3674), thanks to @eduardomozart):
  in its right-click menu, **Open**, **Open with...**, **Move/Rename**, **Verify checksum...**,
  **Extract**, **Test archive** and the devices under **Send to** are greyed, and they come back
  with the file, without restarting MDM. **Open folder**, **Redownload** and **Remove** stay.
  **Ctrl+M** and **F2** say the file is missing instead of asking where to move it. On Android,
  **Open** and **Share** are greyed too.
