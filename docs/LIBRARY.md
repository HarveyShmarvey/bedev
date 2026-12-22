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
| `preset Name Run(...)` | Values for a run's choices, kept to be written into runs of one kind. `Run` is the kind: `Face`, `Pocket`, `Side`, `Edge` or `Drill`. |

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
project's `run` (`docs/PART.md`). The tables are empty: no word has been
renamed yet. Adding to a library writes every old word it holds as the
word that took its place, and no other byte but what is added.

## Presets

A preset's bracket holds what it is for and the values it gives:

- `material="..."`: the material it is for, as the user names it. It may
  be left out.
- `tool=`: the tool it is for, a tool of the library by its name, as
  `T5`, or any tool of a kind, as `Endmill`. A preset with no `tool` is
  for any tool. A `Drill` preset is for a drill.
- Any field its kind of run has that names nothing in a project, with a
  value that field may hold: `stepover`, `stepdown`, `direction`,
  `entry`, `ramp`, `helix`, `chord`, `lead`, `leave`, `feed`, `plunge`,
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

## Proposing runs

```
cargo bedev propose path/to/main.part
cargo bedev propose path/to/main.part --library path/to/library.txt --setup Top --material 6061
cargo bedev propose path/to/main.part --write
```

prints the `tool` and `run` statements that would cut what no run of the
project cuts yet, from what the library keeps, and under them a comment
for each surface or hole it leaves out, with why. With `--write` they are
put into the file as well: the tools after the project's last tool, or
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
- **The order.** A setup's runs are its faces, pockets, walls, holes and
  edges, in that order, the higher of each before the lower. The setups
  come in the project's order.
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
  and the point. An edge takes a `ChamferMill` whose `angle` and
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
  `chord` round a loop with no corner to go round. A drill's `depth` is
  the hole's, whatever the preset says. Where the roughing preset or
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
| ``the part stands over them and no `TSlotCutter` fits them`` | The walls are overhung and no cutter on a neck is thin enough for them. |
| `no end mill has a corner of radius ...` | No end mill's corner is the walls' `foot_round`. |
| ``no `ChamferMill` ...``, ``no `CornerRounder` ...`` | No tool cuts the walls' break. |
| `no preset is for a ... run with ...` | No preset fits the run, its tool and the material. Where presets for other materials would, it names them. |
| `preset ... gives a ... run no ...` | The preset gives no value for a field the run needs. A roughing preset that does leaves the finishing run out too. |
| `the text refuses it as ...`, `it cannot be planned as ...` | It is refused with every tool that fits. What follows is the run that was tried, by its kind, its tool and its preset, and why it was refused; a tool said to be the library's goes by the library's name for it. |
| `it cannot be cut as ...` | It is planned, and the tool above its flutes goes into material with every tool tried. What follows is the run that was tried, whether its flutes do not reach as far down as it goes, the part of the tool, how deep it goes and into what. |
