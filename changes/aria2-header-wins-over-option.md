### Fixed

- **aria2 RPC: a `User-Agent` or `Referer` header is the one sent** ([#3278](https://github.com/anefzaoui/misterdownloadmanager/issues/3278); thanks to [@Nahuimi](https://github.com/Nahuimi)):
  when a program gives a `User-Agent` or a `Referer` as a header and also as the `user-agent` or
  `referer` option, MDM sends the header's, as aria2 does. It sent the option's, so a site that
  wanted the User-Agent its script gave as a header answered 403 Forbidden.
