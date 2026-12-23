### Fixed

- **A stream's last pieces no longer crawl at 99 %**: when a piece server answers 429 or 503, the connections it turned away wait out the pause it asks for and go on in parallel, instead of closing down to a single one. Each time it is busy again after a pause, half of the connections go on, never fewer than two, so a server that takes two at a time isn't asked by eight again and again. A busy moment counts as one pause however many connections were turned away in it.
