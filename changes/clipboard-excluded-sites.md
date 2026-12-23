### Fixed

- **Clipboard: a copied link on a site left to the browser isn't offered**
  ([#3245](https://github.com/anefzaoui/misterdownloadmanager/issues/3245); thanks to
  [@eduardomozart](https://github.com/eduardomozart)): MDM no longer offers to download a link
  you copy when its site is in **Don't start downloading automatically from the following
  sites**, or its address in **Don't start downloading automatically from the following
  addresses** (Options → File types). It looked at the link's file type only.
