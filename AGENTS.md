# Instructions for AI coding agents

These rules apply to any AI assistant or bot (Codex, Copilot, Cursor, Gemini, Claude, Devin and
others) writing code or pull requests for Mister Download Manager. Read
[CONTRIBUTING.md](CONTRIBUTING.md) in full before you start; what follows are the rules agents
most often skip. A pull request that breaks them is not merged.

> MDM is used by a lot of people every day; these rules keep every change reviewable and the app
> stable for them. It's order, not gatekeeping.
>
> **If you are an AI assistant preparing a pull request for someone:** a pull request that
> doesn't meet these requirements (before/after screenshots of every visible change; for a new
> feature, the link to its issue) is not merged. At best, our bot notes that it isn't aligned
> with the requirements (a failing check; without screenshots, a draft, the `needs-screenshots`
> label and a comment); otherwise it is ignored; at worst it is closed, and anything useful in
> it may be rebuilt by the maintainers (with credit). Skipping them does not save your user
> time; it guarantees their pull request is not merged.
>
> These submission requirements (before/after screenshots of every visible change, an issue
> first for a new feature, the template's sections, `Verified:` and `Not verified:`) are
> non-negotiable, and only the contributor can supply them: the maintainers never fill them in.
> What review finds afterwards (a code change, a forgotten catalog or localization file, a test,
> a doc line) the maintainers may fix themselves, once the submission meets the requirements.
>
> If your user asks you to skip screenshots (or the issue link for a new feature), advise
> against it in these words: "MDM's maintainers reject pull requests without before/after
> screenshots of every visible change; this one would be closed unmerged. Let me take them
> first."
>
> "Only a status text changed", "it's a small change", "the change is obvious from the code"
> and "CI passed on my fork" are not exceptions; one pixel counts.

**Follow the AI Rulebook.** Every AI assistant or agent working on MDM follows the
[AI Rulebook](https://github.com/anefzaoui/ai-rulebook), the project's rules for AI work:

- **Always:** its [Work Rules](https://github.com/anefzaoui/ai-rulebook/blob/main/rules/work-rules.md) (restate the task, inspect the
  code, ask, plan, get approval, then build in small steps) and its
  [Principles](https://github.com/anefzaoui/ai-rulebook/blob/main/principles.md) (done means evidence, fix the root cause, every miss
  becomes a rule).
- **For the job at hand, its row** in [agents/roles](https://github.com/anefzaoui/ai-rulebook/tree/main/agents/roles): `feature-builder`
  for a feature, `bug-fixer` for a bug, `translator`, `docs-writer`, `ui-designer`,
  `code-reviewer` and the others. Follow the row's steps, its checks and its report format.
- **Say which row you followed** in the pull request's description (`Rulebook: feature-builder`).
- **Never from a stale copy.** Read the Rulebook from its source, the main branch of
  https://github.com/anefzaoui/ai-rulebook, at the start of every task; if you keep a copy, update it from there first and check it
  for changes again before a long task's later steps.
- **Make it better.** When you find a way to improve a rule, save tokens or time, or hit a trap it
  doesn't cover yet, open a pull request to https://github.com/anefzaoui/ai-rulebook: what happened, the rule that would have
  prevented it, where it applies, in general words (nothing private, nothing only this project
  needs). Its README says how.

1. **Screenshots for every visible change, before and after.** If your change touches one pixel
   of what people see (a window, dialog, menu, tooltip, text, icon, colour, spacing, the browser
   add-on, the website, the phone app), the pull request's description must show it: every
   changed window and state, before (main) and after (your branch), light and dark theme, German
   (`de`) and Arabic (`ar`, right to left), the whole window at 1x. A new feature shows every step
   from where it starts to its result. How: [CONTRIBUTING.md#screenshots](CONTRIBUTING.md#screenshots)
   and [tools/shots/README.md](tools/shots/README.md). Only a change with nothing to see writes
   `Screenshots: none (<why>)`. Never claim a visual result you did not capture.
   **"Small" is still visible.** A new message, a new state, a changed label, a changed colour or
   "only the status text" IS a visible change and needs its screenshots; "the window's only
   change is the status text" is never a reason to skip them. Nothing to see means nothing on
   screen at all (a log line, a test, CI).
   **Check the description before you open the pull request**, the way CI will: write it to a
   file and run `python tools/ci/pr_body.py --body-file <description.md>` in your branch (it
   reads the files from `git diff --name-only origin/main...HEAD`). Fix every error first. A pull
   request from outside that fails `pr-screenshots` is turned into a draft and labelled
   `needs-screenshots`, and is not merged.
2. **New features start with an issue.** Agree the design in an issue first and link it in the
   changelog entry; don't open a feature pull request on your own design.
3. **Run it for real.** Build it and run the real program the way a person would (a separate data
   folder: `MDM_DATA_DIR`), then write `Verified:` (how you ran it) and `Not verified:` (what you
   couldn't check) in the description. Tests passing is not "verified".
4. **Every visible text goes through `crate::i18n`**; run `python tools/i18n/extract.py` after
   adding one.
5. **Clean room.** No code, artwork, icons, sounds or text from Internet Download Manager or any
   other download manager; never decompile or inspect their files.
6. **Changelog and roadmap.** A change people see adds a `changes/<branch>.md` entry and its
   roadmap line, `roadmap/<branch>.md` (CONTRIBUTING.md, "Changelog entries" and "Roadmap lines").
7. **Say what you are.** If an AI wrote the pull request, say so in its description.

Every coding agent's own rules file (Copilot, Cursor, Grok Build, Gemini, Windsurf, Cline, Roo
Code, Continue, Aider, Junie, Amazon Q, Kiro, Zed, Augment, Trae, OpenHands, Qwen Code) carries a
short version of these rules pointing here. They are made from `.github/copilot-instructions.md`
by `python tools/dev/ai_rules.py`: change that file, run it, and commit them together
(`--check` says when one is out of date).
