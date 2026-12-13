# Transplant

Instructions for the session that moves code from the old repo into this
scaffold. Delete this file in the pull request that completes step 6.

Read `AGENTS.md` first. Its rules apply from step 1 onward.

## Ground rules

- **No history comes across.** Copy files, not commits. The old repo stays
  archived and read-only, as a reference.
- **One step, one pull request.** Each must pass `cargo xtask test` locally
  before it is pushed.
- **Clean as you carry.** For every file moved:
  - remove comments that cite `DECISIONS.md`, "Phase N", or any history
  - replace `Result<_, String>` with typed errors
  - remove imports of anything on the leave-behind list; if a file cannot
    stand without one, stop and put the question under **Needs you**
- **Do not port the old tests wholesale.** Bring a test only if it states an
  invariant or covers the code being carried. The old byte-exact goldens go
  to the oracle (step 6), not into the test suite.
- **External dependencies** each get a one-line reason in the crate's
  `Cargo.toml`, as the old repo did.

## Step 0: set up the repository (owner or first session)

1. Create the public repo and push this scaffold to `main`.
2. Run `cargo build` once and commit nothing: `Cargo.lock` is already here.
   If the pinned toolchain in `rust-toolchain.toml` is not the one you want,
   change it now, in its own pull request.
3. Create the label `board`. Create an issue titled `Board` with that label,
   using `docs/board-template.md` as the body. Pin it. Delete the template
   file in the step 1 pull request.
4. Branch protection on `main`:
   - require a pull request
   - require the status check `gate`, and no other
   - require branches to be up to date before merging
   - allow auto-merge (repository setting), squash only
   - automatically delete head branches
5. Confirm with a docs-only pull request: `gate` should pass with `linux`
   and `windows` skipped, and the pull request should merge itself.

## Carry list

| Step | From (old repo) | To | Notes |
|---|---|---|---|
| 1 | `src/math.rs` | `bedev-math` | Portable functions and `snap`. Reconcile with the placeholder `P3`/`V3`. |
| 2 | `src/nurbs.rs`, `src/mesh.rs`, `src/tie.rs` | `bedev-geom` | Depend on math only. |
| 3 | `src/parse/tool.rs` | `bedev-tool`, `bedev-project` | Split it: the tool, holder and silhouette model goes to `bedev-tool`; text parsing goes to `bedev-project`. |
| 4 | `sidecar/`, `CONTRACT.md`, `tests/fixtures/*.step` and their golden reports | `sidecar/`, `bedev-import` | Carry the sidecar unchanged, with its pinned environment. `bedev-import` only runs it and reads its files. Recognition stays in Python for now. |
| 5 | `src/vox.rs` | `bedev-stock` | The distance-field octree and surface extraction. Change the stamp input from parsed text moves to `bedev_path::Step`, with a tool axis. Cut its imports of `gcode`, `parse` and `stock`. |
| 6 | the `*.cam/` projects and golden G-code | `oracle/` | See "The oracle" below. |
| 7 | the cross-platform `agree` job | `.github/workflows/ci.yml` | Port once `cargo bedev emit` exists. Run it only when a crate that can change output changes, and nightly. |
| 8 | the `.part` text format | `bedev-project` | Carry the design. Rewrite the code. Propose changes to the owner before making them. |
| 9 | wgpu pipelines in `src/frontend.rs` | `bedev-view` | Not yet reviewed. Review before carrying. Wait for the owner's UI direction. |
| 10 | the glossary in `AGENTS.md` | `docs/ARCHITECTURE.md` | Prune. Bring only terms the new code uses. Ask the owner about any you would rename. |

## Leave behind

- `src/gcode.rs`, `src/ops/*`, `src/stock.rs`, `src/region.rs`,
  `src/view.rs`, `src/assembly.rs`, `src/parse/grammar.rs`
- `nacs.py`, `check.sh`, `lock.sh`, `lock.yml`
- `ROADMAP.md`, `CHECKLIST.md`, `DECISIONS.md`, `AGENT.md`, the old
  `AGENTS.md`, and every board or epic artefact
- the column stock model (`RemainingStock`), the text move types
  (`OpEmission`, `Motion`, `apply_move`), and the dialect-record `Machine`

The five emitters in `src/ops/` are worth **reading** when writing the new
path generators: they hold the cutting-order and entry judgment. They are
not worth copying, because they produce text and assume a vertical tool.

## The oracle

The old projects and their G-code record what the previous engine did on
128 parts. Use them as evidence for the new pipeline, not as a gate.

- Put them under `oracle/`, one folder per project.
- Build `cargo xtask oracle [name]`: read the old G-code into poses (all
  with a +Z axis), run the new pipeline on the same project, and compare
  the two as poses within a stated tolerance. Report differences; do not
  fail the build on them.
- Never compare bytes. Never run the oracle in the required check.
- A difference is a question, not a bug. The old engine's choice may be the
  one that was wrong. Unclear cases go under **Needs you**.

## First slice, after step 6

Prove the new spine end to end on the simplest possible work, before
writing any more path generators:

1. One facing path and one pocket path, generated as `bedev_path::Path`.
2. Run both through `bedev-stock`.
3. Check both with `bedev-verify`: no gouge, stock never grows.
4. Describe a three-axis machine as a kinematic chain. Emit G-code from the
   poses. Read it back and compare with the poses.
5. Compare with the oracle for the matching projects.
6. Show the owner the result in the window.

Then add one deliberately tilted path through the same stages, with a
machine that has one rotary joint. It need not be useful. It proves that
nothing in the spine assumed +Z.
