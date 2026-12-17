# Working in this repo

Read this once. Then read the board. The board is the only place that says
what is happening, what is next, and whether you should wait.

## The board

One pinned GitHub issue, labelled `board`. `cargo xtask board` prints it, and
a session-start hook runs that for you.

- **Baton**: who is working, on which branch, since when.
- **Next**: the ordered queue, in two lists: **Window** and **Core**. The owner
  says which list a session works. Take the top item of yours unless the
  owner says otherwise. There is still one baton: the lists take turns.
- **Needs you**: questions only the owner can answer.
- **Recently done**: a short log, including decisions made without the owner.

## Session rules

1. **Read the board first.** If the baton is held by anyone else, stop and say
   so. Do not start "something small on the side".
2. **Take the baton** by editing the issue: your environment (local or cloud),
   your branch, the time. One branch per baton.
3. **Test locally, and only what you changed.** `cargo xtask test` runs the
   tests for the crates your change affects. Never push to find out whether
   something works. CI confirms what you already know.
4. **Status lives on the board and nowhere else.** Never commit a status
   file, plan, checklist, handoff note or progress log. Docs in this repo
   change only when the thing they describe changes.
5. **Finish cleanly.** Commit everything, push, open the pull request, run
   `gh pr merge --auto --squash`, update the board, release the baton. Leave
   nothing uncommitted and no stray branches. The owner never merges.
6. **Commands for the owner** are always `cargo bedev ...` or `cargo xtask ...`,
   and only after you have run that exact command yourself.

## When to summon the owner

Add the question to **Needs you** and @mention them in a comment. Summon for:

- how something looks or feels in the window
- naming and vocabulary
- a trade-off with no clear winner
- anything that changes a text format or the G-code a project emits

Everything else, decide yourself and log the decision under **Recently done**.
While waiting, move to the next item that does not depend on the answer. If
nothing is independent, release the baton and stop.

## Working on the window

A session on the **Window** list follows every rule here, and these:

- **Stay in the window.** Change only `crates/bedev-view` and the `ui`
  command in `crates/bedev-cli`. Read any crate; change no other.
- **Ask the core, do not grow one.** When the window needs something
  `bedev-project` does not give, add it to the **Core** list and build the
  next item that can do without it. Never plan, cut, check or write G-code
  inside the view, and never read a `.part` or `.machine` file there by hand.
- **The window holds no project state.** What it shows comes from the
  project's text through `bedev-project`. An edit writes new text and the
  window reads it again. What the window may keep is how it is looked at:
  what is selected, where the eye is, which panes are open.
- **Nothing slow on the thread that draws.** Reading, planning and checking
  run off it. The window prints its frames a second and longest wait; a
  change that makes a wait longer than two frames is not finished.
- **Show the owner.** Every item ends with a `cargo bedev ui ...` command
  that shows it, run by you first. Looks and words are the owner's: use what
  the board records, and put anything new under **Needs you**.

## Engineering rules

- **Layers go one way.** See `docs/ARCHITECTURE.md`. No core crate depends on
  `bedev-view` or `bedev-cli`. `cargo xtask layers` checks it.
- **Poses are the path.** `bedev_path::Path` is the source of truth. G-code is
  written from it at the end and never read back as input to another stage.
- **Every pose has a tool axis.** No type or function may assume the tool
  stands along +Z. Depth is measured along the tool axis.
- **A machine is data.** No brand names or controller quirks in code.
- **Errors never skip an operation.** Fail loudly or do the whole thing.
- **Deterministic output.** Portable math only, snap before formatting.
  Windows and Linux must emit identical bytes.
- **Typed errors**, not `Result<_, String>`.
- **Comments describe the code**, never its history. No "Phase N", no
  references to decision logs.
- **Slow tests** are marked `#[ignore = "slow"]`. They run nightly and with
  `cargo xtask test --slow`.
- **Prefer invariants to goldens.** Add a golden only when no invariant can
  say the same thing.
- **Use the glossary** in `docs/ARCHITECTURE.md`. Do not coin new terms
  without the owner.
