### Fixed

- **Windows: a crash inside the graphics driver moves MDM to OpenGL by itself** ([#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729)):
  after MDM crashed inside the graphics card's Direct3D 12 driver, the next start drew the same way
  and could crash again. Now it draws with OpenGL, as after a freeze inside the driver,
  and tries Direct3D 12 again after a driver update or a month. **View → Draw with** says why, and
  choosing **Direct3D** there tries it at the next start.
  When OpenGL failed too and only software drawing is left, MDM tries the graphics card once more
  6 hours later, so one display failure no longer leaves a good card unused for weeks.
