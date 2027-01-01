# The library

A library is one text file of the user's own: the machines, tools and
presets they keep from one project to the next. `bedev_project::Library`
reads it.

A project never names its library, and nothing that reads, plans or
checks a project reads one. What the library holds is given to a project
as text that says it all, a `tool` statement, a `machine` statement or the
fields of a run, and from then on it is the project's, written in it like
anything else. A run still has nothing it is not given.

The file is `bedev/library.txt` where the system keeps a user's settings,
beside the window's `window.txt`. The environment variable
`BEDEV_LIBRARY` names another file in its place.

## An example

```
units mm

machine Mill "mills/vmc.machine"

tool T5 Endmill(dia=10, flute_len=22, stickout=40, note="3 flute carbide")
tool T7 Drill(dia=5, point=118, flute_len=30)

preset Rough Pocket(material="6061", tool=T5, stepover=4, stepdown=2.5,
                    direction=climb, entry=ramp, ramp=3, feed=800, plunge=300,
                    lift=5, spindle=8000, coolant=on)
preset Holes Drill(tool=Drill, feed=200, lift=5, spindle=1500, coolant=on,
                   peck=2, back=0.5)
```

It is written as a `.part` is (`docs/PART.md`): a statement is a line, or
a line with a bracket that runs on until it closes, and `#` begins a
comment.

## The lines

| Line | Says |
|---|---|
| `version 1` | The version of this format the library is written in. It may be left out, and a library without it is of the first version. Once. |
| `units mm` or `units inch` | The unit the library's lengths and feeds are written in. Once. |
| `machine Name "file"` | A machine: a name for it and its `.machine` file, a whole path or one from the folder the library is in. |
| `tool T1 Kind(dia=, ...)` | A tool, written as a project's `tool` line is and read by the same reader. It may have `note="..."` as well, which the library keeps and a project is never given. |
| `preset Name Run(...)` | Values for a run's choices, kept to be written into runs of one kind. `Run` is the kind: `Face`, `Pocket`, `Side`, `Edge`, `Drill`, `Spot`, `Tap`, `Ream` or `Bore`. |

A name is letters, digits, `_` and `-`, and no two machines, tools or
presets share one.

## A line that does not read

A line that does not read does not take the library with it. It is left
out, the rest is read, and `Library::unread` says each line left out
with its line number and why, as

```
line 3: there is no `dai` here
```

A statement that runs over several lines is left out whole. A preset
for a tool that was left out is left out too, and said: it names a tool
the library does not have. `cargo bedev propose` prints each on the
error stream, after the library's file, and proposes from the rest.

The library's text keeps what was left out as it is written, and what
is added goes in beside it.

Three things still refuse the whole library, for with any of them no
length in it is known: no `units` line, a `units` line that says no
unit or is given twice, and a `version` line that does not read or
names a version later than this build reads:

```
line 1: this is written as version 2, and this build reads no later than version 1
```

## The version, and old words

A library may say which version of this format it is written in:
`version` and one whole number, from 1. One that does not say is of
version 1. What is added to a library keeps the line where it has one
and puts none in where it has none. A library newly made begins with
it.

When a word of this format is given a new name, the old one is still
read. `bedev-project` keeps the library's own old words in one table
(`OLD` in `library.rs`); a `tool` line is read with the old words of a
project's `tool` as well, and a preset's fields with those of a
project's `run` (`docs/PART.md`). The library's own table is empty: no
word of its own has been renamed yet. A preset's old `leave` is read as
a run's is: a `Face` preset's as `leave_floor`, and a `Pocket` preset's
as `leave_floor` and `leave_wall` both. A `Side` preset names no walls,
so its `leave` is no old word: it is what the run leaves on its walls,
whichever kind they are. Adding to a library writes every old word it
holds as the word that took its place, and no other byte but what is
added.

## Presets

A preset's bracket holds what it is for and the values it gives:

- `material="..."`: the material it is for, as the user names it. It may
  be left out.
- `tool=`: the tool it is for, a tool of the library by its name, as
  `T5`, or any tool of a kind, as `Endmill`. A preset with no `tool` is
  for any tool. A `Drill` preset is for a drill.
- Any field its kind of run has that names nothing in a project, with a
  value that field may hold: `stepover`, `stepdown`, `direction`,
  `entry`, `ramp`, `helix`, `chord`, `lead`, `leave`, `leave_floor`,
  `leave_wall`, `feed`, `plunge`,
  `lift`, `spindle`, `coolant`, `depth`, `peck` and `back`, as each kind
  of run has them. `setup`, `tool`, `on`, `floor`, `walls` and `holes`
  are the project's to say, and a field the run does not have is
  refused.

A preset need not give every field a run needs. A run written from one is
read as any other run is, and a field it lacks is missing there.

## Giving a project what the library keeps

- A tool is given as its `tool` line, less its note, with its own number
  where the project has no tool of it and otherwise the smallest number
  the project has no tool of.
- A machine is given as a `machine` line whose file is written from the
  project's folder, or whole where the two have no root in common.
- A preset is given as its fields and their values, to be written into a
  run.
- A preset fits a run of its kind with a tool that is its tool: the
  library's tool by its name when the two are the same kind with the same
  numbers, or any tool of its kind.

The library and the project must be written in the same unit. Nothing is
given across units.

## Adding to it

A machine, a tool or a preset put into the library is written as one
line, after the last of its kind that reads or at the end when there is
none, with the text's own line ends. Every other byte stays as it was,
comments and all, and what would not read is not put in.

A library made where there is none yet, to put the first thing into, is
written in the unit of the project it is made for (`Library::empty`):
its `version` line and its `units` line.

A tool a maker sells is put into it from a text of tools from makers
with `cargo bedev tools take` (`docs/MAKERS.md`).

## Proposing runs

```
cargo bedev propose path/to/main.part
cargo bedev propose path/to/main.part --library path/to/library.txt --setup Top --material 6061
cargo bedev propose path/to/main.part --write
```

prints the `tool` and `run` statements that would cut what no run of the
project cuts yet, from what the library keeps, and under them a comment
for each surface or hole it leaves out, with why, and after why the tool
that came nearest where every tool fails one test. With `--write` the
statements are put into the file as well: the tools after the project's last tool, or
after its stock, and each run after the last run of its setup, or at the
end. Nothing else in the file changes, but that an old word in it is
written as the word that took its place (`docs/PART.md`). A file that was changed after
`propose` read it is left as it is, and the command says so.
`bedev_project::propose` gives the
same to the window, and `Proposal::applied` puts it in as one change.

The library is the one among the user's settings unless `--library`
names another. A project that names no machine is given the library's,
as a `machine` line: the one it keeps, or the one `--machine` names.
`--setup` proposes for what that setup is the first to reach and nothing
else. `--material` uses the presets for that material as well as those
for none; without it only those for none are used.

What is proposed is a proposal: text written out in full, to be read
before it is put in and changed like any other. Every value in it is a
fact of the project or a value of a preset. None is made up.

- **The setup.** Each surface and hole is cut in the first of the
  project's setups in which the machine holds a tool along its axis.
  One with nothing of the blank over it, where the blank's top along its
  axis is no higher than it, is not cut at all.
- **The kind of run.** A region is faced where nothing of the part stands
  beyond its edges, from its plane up to the blank's top and as far out
  as the tool reaches past them, and pocketed otherwise. Walls are cut
  with a `Side` run, by a `TSlotCutter` where the part stands over their
  high end. A hole whose walls go through the part or end in a point is
  drilled, and holes of one diameter, axis, depth and bottom in one
  setup are drilled by one run, to the depth their walls go. Walls that
  state a `chamfer` or a `round` have an `Edge` run as well.
- **Spots.** Where the library keeps a `Spot` preset, each hole that is
  drilled is spotted first, with a `Spot` run before the setup's `Drill`
  runs. A library with no `Spot` preset spots nothing, and nothing is
  said of it. A hole whose walls state a `chamfer` is spotted to it, with
  `chamfer=`, which cuts the chamfer; any other to `mouth=` its own
  diameter, the widest a cone goes and stays inside the hole
  (`docs/PART.md`). Holes spotted alike are one run. A hole that is not
  drilled is not spotted.
- **Reamed and bored holes.** A project says a hole is opened narrower
  and brought to size as `docs/PART.md` does: with a narrower `Circle`
  that no surface is made from, at the hole's centre on its mouth's
  plane. Where a hole that goes through has one and the library keeps a
  `Reamer` or a `BoringBar` of the hole's diameter, the circle is drilled
  with a drill of its own diameter, to the depth the hole's walls go, and
  the hole is reamed, or failing that bored, to the same depth; the spot
  is at the circle. Where the circle is drilled already the hole is
  reamed or bored alone. Where none of that is taken the hole is drilled
  as any other, if a drill is of its diameter, and the circle is left out
  with why. A reamer or a boring bar of the diameter of a hole with no
  such circle is not proposed, and that is said of the hole.
- **Threads.** A hole whose circle states a thread with `thread=` is
  drilled and then tapped: a `Tap` with a tap of the thread's diameter
  and pitch whose `hole_dia` is the hole's diameter, to the depth the
  hole's walls go, at what a `Tap` preset gives. Holes that state one
  thread are tapped together, and drilled apart from holes as wide that
  state none. Where no tap cuts the thread, the one that does goes into
  a hole of another diameter, no preset is for it or its run is refused,
  the hole is drilled all the same and why it is not tapped is said of
  it. A tool states no lead, so a hole that does not go through is
  tapped to where its full diameter ends. No `Tap` run is proposed for a
  hole that states no thread, since a hole as wide as a tap's `hole_dia`
  may be a plain one. Where the library keeps such a tap, that is said
  of each hole it would go into, and the run is the user's to add.
- **The order.** A setup's runs are its faces, pockets, walls, spots,
  holes and edges, in that order, the higher of each before the lower. A
  `Ream`, a `Bore` or a `Tap` comes right after the `Drill` that opens
  its holes.
  The setups come in the project's order.
- **The tool.** For a pocket or walls, the widest end mill whose radius
  fits the narrowest inside arc of what it cuts and that is no wider
  than the narrowest gap between its loops; one with no corner before
  one with a corner as wide. Of those, the ones whose flutes reach as
  far below the blank's top as that goes come before the rest. How long
  flutes must be is planning's to say: as long as one level of the run
  is deep, as `docs/PART.md` says. So a tool with shorter flutes is
  proposed where none that reaches is planned, planning takes it, and
  its neck, shank and holder go into nothing: its run is checked above
  the flutes, and one that goes deeper than checking looks for into
  the stock or the finished part there gives way to the next tool. The
  gap of a region is between any two of its loop and its islands, and of walls between their loop and each loop that
  bounds the space on the tool's side, as `Project::surface_facts` says.
  A wider tool would leave material standing there, so none is chosen
  for speed. Walls with a `foot_round` take one whose corner
  is that round. A `TSlotCutter` is no thicker than the walls are high,
  and one whose flutes and neck reach that far down comes first. A face takes the widest
  end mill that it can run past the region's edges with. A hole takes a
  drill of its diameter whose point leaves the cone the hole ends in to
  within 0.005, and whose flutes reach from the blank's top to its depth
  and the point. A spot takes a tool the library keeps a `Spot` preset
  for, a `Drill` with a `point` or a `ChamferMill`, whose cone is as wide
  as the mouth or the chamfer asks, at 90 degrees for a chamfer, and
  whose tip goes no deeper than the tip of the point a hole ends in: one
  a preset names before one a preset for its kind fits. An edge takes a `ChamferMill` whose `angle` and
  `angle_error` make 90 degrees, or a `CornerRounder` whose `radius` and
  `radius_error` make the round's. Of the tools that fit, the project's
  own come first and then the library's, in their order, and one of the
  library's is given to the project as said above.
- **The values.** A face, a pocket and walls are roughed with the first
  preset that fits and leaves stock, where there is one, and finished
  with the first that fits and leaves none. An edge and a hole take the
  first that fits. Presets for the material come before those for none,
  and of each those for the tool by its name, then its kind, then any. A
  field the run has no place for, given its others, is left out of it: a
  `chord` round a loop with no corner to go round. What a `Side` preset
  leaves on walls, said as `leave` or as `leave_wall`, is written as the
  walls it is given say it: `leave_wall` on an `Extrude`. A drill's `depth` is
  the hole's, whatever the preset says, and so are a reamer's and a
  boring bar's, and a spot's `mouth` or `chamfer`: what a `Spot` preset
  says of `depth`, `mouth` or `chamfer` is not used. Where the roughing preset or
  the finishing one gives no value for a field its run needs, neither
  run is proposed with that tool: a finishing run is never proposed
  without the roughing run it was to follow.
- **Read and planned.** What is proposed is read and planned with the
  project's own runs, in the order the text will cut them. A run the text
  or the planner refuses is proposed with the next tool that fits, and
  with none left it is left out with the refusal of the first tool it was
  tried with: the one that would have been proposed. A narrower tool is
  as often refused only because a preset's values do not suit it.
- **Followed above the flutes.** Every run proposed is followed, as soon
  as it is planned, with what its tool has above its flutes, against the
  stock the runs before it leave. One whose neck, shank or holder goes
  into material is refused like one the planner refuses, and the next
  tool is tried. Where a tool was refused for what it touches, that is
  said first: its run was planned, the nearest to being proposed.

What is left out, and why:

| The comment says | When |
|---|---|
| `a run already cuts it` | A run of the project is pointed at it. |
| `no setup holds a tool along its axis on the machine` | No setup reaches it. |
| `nothing of the blank stands over it` | The blank's top along its axis is no higher than it. |
| ``there is no `Endmill` `` | Neither the library nor the project has a tool of the kind that cuts it. |
| `every tool that would cut it is wider than its inside arc` | No end mill's radius fits its narrowest inside arc. Ruled walls with a sharp inside corner say that no tool goes into it. |
| `every tool that would cut it is wider than the gap of ... between its loops` | No end mill that fits its inside arcs is as narrow as the narrowest gap between its loops. |
| `no drill that fits it has flutes ... long` | The hole and its point go deeper below the blank's top than the flutes of any drill that fits it reach. |
| `no drill is ... across with a point that leaves its bottom` | No drill is the hole's diameter, or its point does not leave the cone the hole ends in. |
| `no walls say how deep the hole goes` | A `Circle` no surface is made from. |
| ``no tool with a `Spot` preset has a cone ... across at its mouth that stays inside it`` | The hole is drilled and not spotted: no tool a `Spot` preset is for makes the mouth or the chamfer with its cone, or its tip would go deeper than the hole's point. |
| `nothing says it has a thread, which ... would cut` | The hole is drilled. A tap of the project's or the library's goes into a hole of its diameter, and no `Tap` run is proposed. |
| ``no `Tap` cuts its thread ... across with a pitch of ...`` | The hole is drilled. It states a thread, and neither the library nor the project has a tap of that diameter and pitch. |
| `... cuts its thread and goes into a hole ... across, which it is not` | The hole is drilled. A tap is of the thread it states, and the hole is not as wide as that tap's `hole_dia`. |
| ``no narrower `Circle` at its centre says it is opened for ...`` | The hole is drilled. A reamer or a boring bar is of its diameter, and nothing says it is opened narrower first. |
| ``the part stands over them and no `TSlotCutter` fits them`` | The walls are overhung and no cutter on a neck is thin enough for them. |
| `no end mill has a corner of radius ...` | No end mill's corner is the walls' `foot_round`. |
| ``no `ChamferMill` ...``, ``no `CornerRounder` ...`` | No tool cuts the walls' break. |
| `no preset is for a ... run with ...` | No preset fits the run, its tool and the material. Where presets for other materials would, it names them. |
| `preset ... gives a ... run no ...` | The preset gives no value for a field the run needs. A roughing preset that does leaves the finishing run out too. |
| `the text refuses it as ...`, `it cannot be planned as ...` | It is refused with every tool that fits. What follows is the run that was tried, by its kind, its tool and its preset, and why it was refused; a tool said to be the library's goes by the library's name for it. |
| `it cannot be cut as ...` | It is planned, and the tool above its flutes goes into material with every tool tried. What follows is the run that was tried, whether its flutes do not reach as far down as it goes, the part of the tool, how deep it goes and into what. |
