# Roadmap lines for the next release

Each file here is one line of [ROADMAP.md](../ROADMAP.md) that isn't in it yet: what a change
finished, started or planned. A release puts the lines into ROADMAP.md and deletes the files. Two
pull requests then never touch the same lines.

```markdown
### Done

- Videos saved from a page are named after the page's title
  ([#123](https://github.com/anefzaoui/misterdownloadmanager/issues/123))
```

One line per file, named after the pull request's branch, `/` written `-` (`fix-video-names.md`).
The entry is what ROADMAP.md will show, without its sign: the heading gives it.

| Heading | Sign | Goes to |
|---|---|---|
| `### Done` | ✅ | Done since the last release |
| `### Being built` | 🔄 | Being worked on |
| `### Bugs being looked into` | 🔍 | Being worked on |
| `### Planned: Downloads`, `### Planned: Look and performance` | 📋 | Planned |

The entry ends with a link to its issue, or to its area's issue when it has none of its own.

## An item that is in ROADMAP.md already

`Replaces:` and the item's first words, enough to name one item, go above the entry. The item
leaves its place, and the entry goes where its heading says:

```markdown
### Done

Replaces: Mirrors found by themselves

- Mirrors found by themselves, from Metalink files
  ([#2066](https://github.com/anefzaoui/misterdownloadmanager/issues/2066))
```

- An item whose line is still a file here: change that file, its heading included.
- An item to drop, or a line of a released version to correct: edit ROADMAP.md itself.

The tool: `python tools/release/roadmap.py` (`new`, `check`, `show`, `assemble`). `show` prints
ROADMAP.md as it reads with these lines in place.
