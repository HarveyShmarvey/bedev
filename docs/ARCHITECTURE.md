# Architecture

## What this is

An app that plots tool paths on a part, simulates the tool running them,
checks the material state, and writes G-code. Computed values are facts.
Choices are explicit inputs in text files. There are no hidden defaults.

## Pipeline

Each stage is a pure function of the stages before it.

| Stage | Crate | In | Out |
|---|---|---|---|
| Import | `bedev-import` (+ `sidecar/`) | STEP file | exact surfaces, face graph |
| Surfaces | `bedev-project`, `bedev-surface` | project text | the part's surfaces, each with the side the tool is on |
| Tool | `bedev-tool` | tool text | revolved profile, flutes, limits |
| Plan | `bedev-ops` | surface, tool, the run's choices, stock | `Path` |
| Simulate | `bedev-stock` | stock, tool, `Path` | new stock |
| Verify | `bedev-verify` | target, stock, tool, `Path` | findings |
| Emit | `bedev-machine` | `Path`, machine data | G-code, read back and compared |

Supporting crates: `bedev-math` (portable math), `bedev-geom` (surfaces,
curves, meshes), `bedev-path` (the path type), `bedev-project` (text files),
`bedev-cli` (the binary), `bedev-view` (the window), `bedev-oracle` (reads
the previous engine's programs and compares them with new paths).

## Layers

Dependencies point one way: math, then geom / tool / path, then surface and
stock, then ops and verify, then machine, import and project, then view,
then cli. Nothing below the view depends on the view. `bedev-oracle` stands
to one side: it may depend on any core crate and nothing depends on it.
`cargo xtask layers` enforces the top of this.

## Fixed decisions

- **The path is poses.** A `Path` is a list of tool poses, each with a tip
  point and a tool axis, in a setup frame. Three-axis work is the case where
  the axis never changes. G-code is an output, never an intermediate form.
- **No Z level.** Depth is distance along the tool axis. It comes from the
  surface being cut and the incoming stock, plus at most one named offset,
  stock to leave.
- **Engagement is reported, not entered.** A finishing pass has the radial
  engagement the earlier passes left it. Verify computes it and compares it
  with the tool's stated limits.
- **A machine is a data file.** A kinematic chain, axis limits, and a table
  of words. Emit turns poses into axis values by inverse kinematics, then
  reads its own output back through forward kinematics and compares. Nothing
  upstream is ever corrected in emit.
- **Stock is a distance field.** The display mesh is extracted from it and
  is never the source of truth.
- **OpenCascade stays in the sidecar.** A Python process that exchanges
  files. No kernel type crosses into Rust.
- **The window holds no state.** It reads and writes the same project files
  the terminal does.
- **Output is deterministic.** The same inputs give the same bytes on
  Windows and Linux. `cargo xtask programs` prints the program of every
  case in `crates/bedev-oracle/cases/`, and CI compares what the two print.

## The window

`bedev-view` is the window and `cargo bedev ui [file.part]` opens it.

- **The event loop is ours.** `host.rs` makes the window and its graphics
  surface and hands Iced each frame to lay the widgets out and draw them.
  Iced's own event loop is not used, because it cannot make a window whose
  see-through surface a screen capture shows as the screen does.
- **Widgets are Iced's.** Panes, lists and text are Iced widgets built in
  `Window::view` from the window's own values, and they answer with
  messages that `Window::update` takes.
- **The 3D view is one shader widget.** It draws shapes (`scene.rs`):
  triangles lit by their normals, or lines. Shapes are handed to the
  graphics card once and a frame says which of them it shows, where, and
  from what eye. `part.rs` makes a project's shapes from what
  `bedev-project` planned.
- **What flows in.** `Project::read`, `Project::statements`,
  `Project::plan`, `Project::plan_from`, `Project::check`,
  `Project::program` and `Project::program_lines`. The window calls nothing below `bedev-project` to
  compute anything; it reads the types they return.

## Project text

A project is a `.part` file. `docs/PART.md` says what one holds. It names
its machine's `.machine` file, which `docs/MACHINE.md` describes.

## Testing

- **Invariants first**: no cut past the target beyond tolerance, emitted
  G-code reads back to the same poses, stock never grows, same input gives
  same output.
- **Fast tests** run for affected crates on every change.
- **Slow tests** (`#[ignore = "slow"]`) run nightly.
- **The oracle** (`oracle/`) holds projects and G-code from the previous
  engine. `cargo xtask oracle [name]` compares it by meaning, as poses
  within tolerance, on demand. It is evidence, not a gate: a difference is
  a question, and it never runs in a required check. See `oracle/README.md`.

## Glossary

Seeded here. The transplant brings over the old glossary, pruned.

| Term | Meaning |
|---|---|
| Pose | Tool tip point plus tool axis, in a setup frame. |
| Setup | A frame fixed to the part: how it is held for a group of paths. |
| Contact | Which part of the tool meets the surface: tip, face or flank. |
| Reposition | A move that does not cut. |
| Stock to leave | Material deliberately left on a surface for a later path. |
| Surface | A face of the finished part. A path is pointed at surfaces, and the tool is on the side a surface's normal points to. There are no kinds of feature. |
| Frame | A plane to draw in: a point, the normal a tool stands along, and one direction across. |
| Loop | A closed curve with straight sides, drawn in a frame. |
| Region | The flat surface inside a loop. |
| Run | One path a project asks for, with every choice it is cut with. |
| Spindle swap | Putting a different tool in the spindle during a program. |
| Tool replacement | Retiring a worn tool for a fresh one of the same kind. |
| Tool substitution | Using a different tool definition for the same job. |
