### Fixed

- **A trick-play preview playlist is no longer taken for the video**: the browser add-on leaves a player's hover preview (`#EXT-X-I-FRAMES-ONLY`) out when a page loaded other streams too, both when the button over a video sends its stream and when it asks what the tab played. A master playlist stands for its own variants and sound playlists; with two players on one page, MDM still asks.
