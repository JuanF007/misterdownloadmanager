#!/usr/bin/env node
// A release's name and notes for the Play Console, written beside the release's files:
//
//   release-name.txt   "0.6.0 (1234567)": versionName (versionCode), the Console's release name
//   release-notes.txt  <en-US>…</en-US>: what changed, from CHANGELOG.md, within Play's 500
//                      characters
//
//   node tools/android/release-meta.mjs --out <dir> [--version-name 0.6.0] [--version-code 1234567]
//
// The notes come from CHANGELOG.md, the same notes the desktop's GitHub releases are made of:
// the section of this version (`## [0.6.0]`; a pre-release `0.6.0-pre.1` takes 0.6.0's, then
// `## [Unreleased]`), its Android entries when it has any, else all of them, each as its bold
// title ("- An Android app"). Whole lines only, nothing cut mid-word. CHANGELOG.md is public
// already, so nothing here is more than it says.
//
// Until a release gathers them, the coming release's entries are files of their own in changes/
// (one per change, CONTRIBUTING.md): [Unreleased] is read with them in place, put together as
// tools/release/changelog.py does (Node only here; both are tested against
// tools/release/changelog-cases.json).
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { ROOT, gitVersionCode, workspaceVersion } from "./toolchain.mjs";

/** Play's limit for one language's release notes. */
const PLAY_LIMIT = 500;

// ---- changes/: the coming release's entries, one file each (tools/release/changelog.py) ----

export const SECTIONS = ["Added", "Changed", "Deprecated", "Removed", "Fixed", "Security"];
const NOT_FRAGMENTS = new Set(["README.md"]);
const FRAGMENT_NAME = /^[A-Za-z0-9][A-Za-z0-9._-]*\.md$/;
const HEADING = /^(#{1,6})[ \t]+(.*?)[ \t]*#*[ \t]*$/;
const sectionsHint = () => `one of ${SECTIONS.map((s) => `\`### ${s}\``).join(", ")}`;

/** File names in changelog.py's order: letters' case ignored, then as written. */
export function byName(a, b) {
  const x = a.toLowerCase();
  const y = b.toLowerCase();
  if (x !== y) return x < y ? -1 : 1;
  return a < b ? -1 : a > b ? 1 : 0;
}

/** A fragment's section and entry; throws saying what is wrong and where. */
export function parseFragment(name, text) {
  const where = `changes/${name}`;
  if (NOT_FRAGMENTS.has(name)) throw new Error(`${where}: not a fragment`);
  if (!FRAGMENT_NAME.test(name)) {
    throw new Error(`${where}: a fragment's name is letters, digits, \`.\`, \`_\` and \`-\`, ending in \`.md\``);
  }
  const lines = text.replace(/\r\n?/g, "\n").replace(/^﻿/, "").split("\n");
  const blank = (l) => !l.trim();
  let i = 0;
  while (i < lines.length && blank(lines[i])) i++;
  if (i === lines.length) throw new Error(`${where}: empty; a fragment is its section's heading and the entry under it`);
  const m = lines[i].match(HEADING);
  if (!m) throw new Error(`${where}:${i + 1}: a fragment starts with its section's heading, ${sectionsHint()}`);
  const section = m[2];
  if (m[1].length !== 3 || !SECTIONS.includes(section)) {
    throw new Error(`${where}:${i + 1}: \`${lines[i].trim()}\` isn't a section the changelog has: ${sectionsHint()}`);
  }
  i++;
  while (i < lines.length && blank(lines[i])) i++;
  if (i === lines.length) throw new Error(`${where}: \`### ${section}\` and no entry under it`);
  if (!lines[i].startsWith("- ") || !lines[i].slice(2).trim()) {
    throw new Error(`${where}:${i + 1}: the entry is a line starting with \`- \` and its text`);
  }
  const body = [lines[i]];
  for (let j = i + 1; j < lines.length; j++) {
    const line = lines[j];
    if (blank(line)) body.push("");
    else if (/^[ \t]/.test(line)) body.push(line);
    else if (line.startsWith("- ")) throw new Error(`${where}:${j + 1}: a second entry; one change per file`);
    else if (HEADING.test(line)) throw new Error(`${where}:${j + 1}: a second heading; a fragment has one section and one entry`);
    else throw new Error(`${where}:${j + 1}: text after the entry that isn't indented`);
  }
  while (body.length && !body.at(-1)) body.pop();
  return { name, section, entry: body.join("\n") };
}

/** Every fragment in `<root>/changes`, in order; throws listing every problem. */
export function readFragments(root = ROOT) {
  const folder = path.join(root, "changes");
  if (!fs.existsSync(folder)) return [];
  const out = [];
  const errors = [];
  const names = fs.readdirSync(folder, { withFileTypes: true }).filter((d) => !NOT_FRAGMENTS.has(d.name));
  for (const d of names.sort((a, b) => byName(a.name, b.name))) {
    if (d.isDirectory()) {
      errors.push(`changes/${d.name}: a folder; fragments sit directly in changes/`);
      continue;
    }
    let text;
    try {
      text = new TextDecoder("utf-8", { fatal: true }).decode(fs.readFileSync(path.join(folder, d.name)));
    } catch {
      errors.push(`changes/${d.name}: not UTF-8 text`);
      continue;
    }
    try {
      out.push(parseFragment(d.name, text));
    } catch (e) {
      errors.push(e.message);
    }
  }
  if (errors.length) throw new Error(errors.join("\n"));
  return out;
}

/** `### Added` and its entries, then the next section's...; "" for none. */
export function sectionsText(fragments) {
  return SECTIONS.map((s) => [s, fragments.filter((f) => f.section === s).sort((a, b) => byName(a.name, b.name))])
    .filter(([, fs]) => fs.length)
    .map(([s, fs]) => `### ${s}\n\n${fs.map((f) => f.entry).join("\n")}`)
    .join("\n\n");
}

/** CHANGELOG.md's text with the fragments' sections at the end of its [Unreleased] section. */
export function assemble(changelog, fragments) {
  const crlf = changelog.includes("\r\n");
  const text = changelog.replace(/\r\n/g, "\n");
  const m = /^## \[Unreleased\][^\n]*$/im.exec(text);
  if (!m) throw new Error("CHANGELOG.md has no `## [Unreleased]` section for the fragments");
  const after = m.index + m[0].length;
  const next = /^## /m.exec(text.slice(after));
  const end = next ? after + next.index : text.length;
  const body = text.slice(after, end).replace(/^\n+|\n+$/g, "");
  const tail = text.slice(end);
  const parts = [body, sectionsText(fragments)].filter(Boolean);
  let out = text.slice(0, after) + (parts.length ? `\n\n${parts.join("\n\n")}\n\n` : "\n\n") + tail;
  if (!tail) out = `${out.replace(/\n+$/, "")}\n`;
  return crlf ? out.replace(/\n/g, "\r\n") : out;
}

/** CHANGELOG.md as it reads with the coming release's entries from changes/. */
export function assembledChangelog(root = ROOT) {
  return assemble(fs.readFileSync(path.join(root, "CHANGELOG.md"), "utf8"), readFragments(root));
}
// The Play edition refuses YouTube and its video hosts (crates/remote/src/edition.rs).
// Its bundled yt-dlp changes are omitted from the store notes as well.
// Click'n'Load isn't in it (crates/app/src/edition.rs).
const PLAY_EXCLUDED = /\b(?:youtube|youtu\.be|googlevideo\.com|click'n'load|(?:built[- ]in|bundled)\s+yt-dlp)\b/i;

/** The lines of CHANGELOG.md's section for `version`, and which heading it was. */
export function changelogSection(text, version) {
  const base = version.replace(/-.*$/, "");
  const lines = text.split(/\r?\n/);
  for (const name of [...new Set([version, base]), "Unreleased"]) {
    const start = lines.findIndex((l) => l.trim().toLowerCase().startsWith(`## [${name.toLowerCase()}]`));
    if (start < 0) continue;
    let end = lines.findIndex((l, i) => i > start && /^## /.test(l));
    if (end < 0) end = lines.length;
    return { heading: name, lines: lines.slice(start + 1, end) };
  }
  return null;
}

/** A changelog entry as one plain line: its bold title, or its first sentence. */
export function entryTitle(entry) {
  const plain = (s) =>
    s
      .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1") // links → their text
      .replace(/[*_`]/g, "")
      .replace(/\s*\((?:#\d+|[^()]*#\d+[^()]*)\)/g, "") // (#123), ([#1](…), [#2](…))
      .replace(/\s+/g, " ")
      .trim();
  const bold = entry.match(/^\*\*(.+?)\*\*/);
  const title = bold ? plain(bold[1]) : plain(entry).split(/(?<=[.!?])\s/)[0];
  return title.replace(/[:.]\s*$/, "");
}

/** The section's top-level entries (`- ` at the start of a line, with their wrapped lines).
 * A release's `### Highlights` (a summary of the entries below it, for its GitHub page) is left
 * out: its lines would repeat the entries. */
export function entries(sectionLines) {
  const out = [];
  let android = false;
  let highlights = false;
  for (const line of sectionLines) {
    if (/^###\s/.test(line)) {
      android = /android/i.test(line);
      highlights = /^###\s+highlights\s*$/i.test(line);
      continue;
    }
    if (highlights) continue;
    if (/^- /.test(line)) out.push({ text: line.slice(2), android });
    else if (/^\s+\S/.test(line) && out.length) out.at(-1).text += ` ${line.trim()}`;
  }
  return out;
}

/** The notes' text (bullets, at most PLAY_LIMIT characters) for `version`. */
export function releaseNotes(changelog, version) {
  const section = changelogSection(changelog, version);
  if (!section) return { heading: null, notes: "- Fixes and improvements" };
  const all = entries(section.lines);
  const androidOnes = all.filter((e) => e.android || /\bandroid\b/i.test(e.text));
  const kept = [];
  for (const { text } of androidOnes.length ? androidOnes : all) {
    if (PLAY_EXCLUDED.test(text.replace(/[*_`]/g, ""))) continue;
    const line = `- ${entryTitle(text)}`;
    if ([...kept, line].join("\n").length <= PLAY_LIMIT) kept.push(line);
  }
  return { heading: section.heading, notes: kept.length ? kept.join("\n") : "- Fixes and improvements" };
}

export function writeReleaseMeta({ out, versionName, versionCode }) {
  const changelog = assembledChangelog();
  const { heading, notes } = releaseNotes(changelog, versionName);
  fs.mkdirSync(out, { recursive: true });
  const name = `${versionName} (${versionCode})`;
  fs.writeFileSync(path.join(out, "release-name.txt"), `${name}\n`);
  fs.writeFileSync(path.join(out, "release-notes.txt"), `<en-US>\n${notes}\n</en-US>\n`);
  console.log(`release-name.txt: ${name}`);
  console.log(`release-notes.txt: ${notes.length} characters, from CHANGELOG.md's ${heading ? `[${heading}]` : "(no section)"}`);
  return { name, notes };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const argv = process.argv.slice(2);
  const arg = (name) => {
    const i = argv.indexOf(name);
    return i >= 0 ? argv[i + 1] : undefined;
  };
  const out = arg("--out");
  if (!out) {
    console.error("usage: node tools/android/release-meta.mjs --out <dir> [--version-name X] [--version-code N]");
    process.exit(2);
  }
  const versionCode = Number(arg("--version-code") ?? gitVersionCode());
  if (!versionCode) {
    console.error("no versionCode: no git history, and no --version-code");
    process.exit(1);
  }
  writeReleaseMeta({ out: path.resolve(out), versionName: arg("--version-name") ?? workspaceVersion(), versionCode });
}
