### Fixed

- **Windows: a window frozen waiting for the graphics card moves MDM to OpenGL** ([#3345](https://github.com/anefzaoui/misterdownloadmanager/issues/3345)):
  the next start drew with Direct3D 12 again and could freeze the same way. Now it draws with
  OpenGL, as after a freeze inside the graphics driver. MDM recognises such a freeze once the crash
  report window has downloaded the release's symbols.
