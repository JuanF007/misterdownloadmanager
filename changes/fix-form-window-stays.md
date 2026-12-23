### Fixed

- **Browser add-on: a page's own window closed with a download**
  ([#3601](https://github.com/anefzaoui/misterdownloadmanager/issues/3601)): when MDM took a file
  from a window opened a moment before, the add-on could close that window although the page was
  using it, such as a page whose form posts to its own address. Such a window now stays open. In
  Firefox, an empty tab opened only for the download closes again.
