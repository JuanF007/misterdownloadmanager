### Fixed

- **Chinese and Japanese paragraphs fill their lines**
  ([#2729](https://github.com/anefzaoui/misterdownloadmanager/issues/2729); thanks to
  [@Jesencloud](https://github.com/Jesencloud)): a line ended early, with half its room empty,
  before a word that starts in Latin letters and runs into the Chinese, such as "XZ；拆分压缩包…" in
  Options → Archives. That word now starts on the line and is cut where the room ends, a file
  type in it such as .part1.rar kept whole.
