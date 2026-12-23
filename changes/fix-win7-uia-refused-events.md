### Fixed

- **Windows 7: MDM no longer closes when Options opens while a screen reader or another
  accessibility tool is running** ([#3656](https://github.com/anefzaoui/misterdownloadmanager/issues/3656)):
  Windows can run such a tool with nothing on the screen to show it. MDM tells it, through
  Windows, of each change in its windows, and closed when Windows refused one, as a Windows 7
  without later updates did when **Options** opened. MDM now leaves out a change Windows refuses
  and notes it once in its log; the tool still gets the others.
