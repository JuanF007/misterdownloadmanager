### Fixed

- **Site rules for a video's pieces** ([#3285](https://github.com/anefzaoui/misterdownloadmanager/issues/3285)): a site rule's headers and User-Agent (Options → Connection → Site rules) now reach a video's pieces and its playlist on the host the rule names, each header replacing the video's own of that name. A video from the browser failed on its first piece with 403 when the pieces' host refused the page's address as Referer, whatever a rule for that host said; a rule that sets the Referer the host takes now downloads it. The same goes for a gallery's files.
