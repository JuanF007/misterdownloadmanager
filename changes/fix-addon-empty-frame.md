### Fixed

- **Browser add-on: a forum's login button did nothing** ([#3638](https://github.com/anefzaoui/misterdownloadmanager/issues/3638)):
  on sites that send a form into a hidden empty frame, such as Discuz forums, the add-on loaded its
  own icon in that frame and the site took this for its server's answer, so the form was never
  sent. The icon is now loaded only when the video button shows.
