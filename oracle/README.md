# The oracle

What the previous engine did on 128 projects, kept as evidence for the new
pipeline. It is not a test suite and nothing here gates a change.

## What is here

One folder for each project, named `<name>.cam`:

- `main.part`, and any file it names beside it: the project as the previous
  engine read it. The text format is the previous engine's. Nothing in this
  repo reads it yet. A few projects name a sibling folder (`../other.cam`),
  which is why the folders keep their old names.
- `old.gcode`: the program the previous engine wrote, byte for byte. Two
  projects have none, because the previous engine refused them:
  `spline_funnel_holder` and `spline_funnel_shank`.

The comments in the project files say what each part is for. The programs
are for a three-axis mill, so every pose read from them has its tool axis
along +Z of the program's frame.

## Running it

```
cargo xtask oracle            # every project, one line each
cargo xtask oracle plate      # one project, operation by operation
cargo xtask oracle floor_work_offset --gcode   # the program the new pipeline writes
```

For each project it reads the old program into poses, takes the new
pipeline's paths for the same project when there are any, and compares
where the two cut. Nothing reads the previous engine's project text. A
project the new pipeline is compared on is written again by hand in this
repo's own format, as `crates/bedev-oracle/cases/<name>.part`, when
something can plan it.

- Arcs in the old program are read as chords within 0.001 mm.
- Each side's cuts are sampled every 1 mm and at both ends of every move,
  and each sample is measured to the nearest cut on the other side.
- The two agree when no sample is more than 0.01 mm from the other side
  and no tool axis differs by more than 0.01 degrees.
- Moves that do not cut are not compared.
- Bytes are never compared.

Where the old program left the tool's radius to the control (`G41`, `G42`),
its poses are the programmed edge and not the tool's centre. The report
says how many cuts that covers.

The report on one project also cuts the new pipeline's paths through the
stock and checks them with `bedev-verify` against the finished part, which
is the blank less everything on the tool's side of the project's surfaces.
It lists any gouge deeper than 0.01 mm and any reposition that goes through
material. The old program is not checked.

It then writes the new paths as a program with `bedev-machine`, which gives
a program only when it reads back to the poses it was written from. The
machine is a three-axis mill written out by hand beside the cases, as
`mill.machine`, with words like the old programs'. `--gcode` prints that program and nothing else. It
is not compared with the old program's text.

## A case with no old program

`tilted_face` is not one of the 128 projects. It is a bevel along the edge
of a block, cut by a tool that stands square to the bevel and so along no
axis of the frame, on the same mill with a table that turns. It goes
through the same stages to show that none of them assumes an upright tool.
There is nothing of the previous engine's to compare it with.

```
cargo xtask oracle tilted_face           # the path, the check and the program
cargo xtask oracle tilted_face --gcode   # the program
```

## A part held more than one way

The previous engine cut a part held two ways as two projects, the second
told what the first had cut and how the part was turned. Here that is one
project with a setup for each way. `side_slot_setups` is `side_slot` and
`side_slot_side` written so: a step cut from the top, and a slot cut in
the block's side once it is stood on that side.

```
cargo xtask oracle side_slot_setups
```

compares each setup's paths with the old program that cut the part held
that way. The new poses are turned as the setup turns the part, which is
how the machine sees them, and measured from the old program's zero.

## A part written in inches

`pocket_levels_inch` is the case `pocket_levels` with every length in
inches, for `inch_mill.machine`, whose control takes a program in inches
or in millimetres and is told which. Its paths are the millimetre
case's, so it is compared with the same old program, and its program is
in inches.

```
cargo xtask oracle pocket_levels_inch
cargo xtask oracle pocket_levels_inch --gcode
```

## Reading a difference

A difference is a question, not a bug. The previous engine's choice may be
the one that was wrong. The command reports differences and succeeds. It
fails only when an old program cannot be read, which is the reader's fault.
