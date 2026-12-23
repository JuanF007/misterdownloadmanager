### Fixed

- **Browser add-on, Firefox: a download answering a very large form could be the wrong file**
  ([#2730](https://github.com/anefzaoui/misterdownloadmanager/issues/2730)): Firefox doesn't show
  the add-on what a form over about 1 MB holds, and MDM asked for the file with an empty form. Such
  a download now stays with Firefox.
