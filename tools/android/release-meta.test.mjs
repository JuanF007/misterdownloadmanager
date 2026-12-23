import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { ROOT } from "./toolchain.mjs";
import { assemble, assembledChangelog, readFragments, releaseNotes } from "./release-meta.mjs";

// The changelog's fragments (changes/), read as tools/release/changelog.py reads them: the same
// cases, the same results.
const CASES = JSON.parse(fs.readFileSync(path.join(ROOT, "tools", "release", "changelog-cases.json"), "utf8"));

/** The [Unreleased] section of an assembled changelog, as changelog.py's `unreleased` prints it. */
function unreleasedOf(text) {
  const m = /^## \[Unreleased\][\s\S]*?(?=^## |(?![\s\S]))/m.exec(text);
  return `${m[0].replace(/\n+$/, "")}\n`;
}

test("changes/ reads as changelog.py reads it (changelog-cases.json)", () => {
  for (const c of CASES.cases) {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "mdm-changes-"));
    try {
      const log = c.changelog ?? CASES.changelog;
      fs.mkdirSync(path.join(root, "changes"));
      fs.writeFileSync(path.join(root, "CHANGELOG.md"), log);
      for (const [name, text] of Object.entries(c.fragments)) fs.writeFileSync(path.join(root, "changes", name), text);
      if (c.error) {
        assert.throws(() => assemble(log, readFragments(root)), (e) => e.message.includes(c.error), c.name);
      } else {
        assert.equal(unreleasedOf(assembledChangelog(root)), c.unreleased, c.name);
      }
    } finally {
      fs.rmSync(root, { recursive: true, force: true });
    }
  }
});

test("Play notes of a pre-release come from the fragments in changes/", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "mdm-changes-"));
  try {
    fs.mkdirSync(path.join(root, "changes"));
    fs.writeFileSync(path.join(root, "CHANGELOG.md"), CASES.changelog);
    fs.writeFileSync(path.join(root, "changes", "phone.md"), "### Added\n\n- **Android: a new page**: more.\n");
    fs.writeFileSync(path.join(root, "changes", "desk.md"), "### Fixed\n\n- **A desktop fix**\n");
    assert.deepEqual(releaseNotes(assembledChangelog(root), "0.2.0-pre.1"), {
      heading: "Unreleased",
      notes: "- Android: a new page",
    });
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("Play notes omit what the Play edition doesn't do, including wrapped descriptions", () => {
  const changelog = `## [Unreleased]
### Android
- **Improved download notifications**
- **Updated the built-in \`yt-dlp\`** for a supported site
- **Improved video downloads**
  This change applies to YouTube.
- **Updated video link handling** for youtu.be links
- **Updated video streaming** from googlevideo.com
- **Android: Click'n'Load in MDM's own browser**
- **Fixed queue ordering**
`;
  assert.deepEqual(releaseNotes(changelog, "0.6.0-pre.1"), {
    heading: "Unreleased",
    notes: "- Improved download notifications\n- Fixed queue ordering",
  });
});

test("Play notes retain complete entries and skip ones that exceed the limit", () => {
  const first = "An Android change with a detailed title. ".repeat(7).trimEnd();
  const tooLong = "An Android change with more explanation. ".repeat(7).trimEnd();
  const changelog = `## [0.6.0]
### Android
- **${first}**
- **${tooLong}**
- **Fixed queue ordering**
`;
  assert.equal(
    releaseNotes(changelog, "0.6.0").notes,
    `- ${first.replace(/\.$/, "")}\n- Fixed queue ordering`,
  );
});

test("Play notes fall back to a generic line when Android changes are all ineligible", () => {
  const changelog = `## [Unreleased]
### Added
- **Desktop tray menu**
### Android
- **Bundled yt-dlp update**
`;
  assert.equal(releaseNotes(changelog, "0.6.0").notes, "- Fixes and improvements");
});

test("Play notes leave out a release's Highlights, which repeat its entries", () => {
  const changelog = `## [0.6.0] - 2026-12-13

A big release.

### Highlights

- **An Android app**: the summary line
- **Torrents**: more of them

### Added

- **An Android app** ([#838](https://example.com/838)): the entry itself
- **Desktop tray menu**
`;
  assert.equal(releaseNotes(changelog, "0.6.0").notes, "- An Android app");
});
