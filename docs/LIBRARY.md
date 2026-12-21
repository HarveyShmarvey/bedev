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
| `units mm` or `units inch` | The unit the library's lengths and feeds are written in. Once. |
| `machine Name "file"` | A machine: a name for it and its `.machine` file, a whole path or one from the folder the library is in. |
| `tool T1 Kind(dia=, ...)` | A tool, written as a project's `tool` line is and read by the same reader. It may have `note="..."` as well, which the library keeps and a project is never given. |
| `preset Name Run(...)` | Values for a run's choices, kept to be written into runs of one kind. `Run` is the kind: `Face`, `Pocket`, `Side`, `Edge` or `Drill`. |

A name is letters, digits, `_` and `-`, and no two machines, tools or
presets share one.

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
line, after the last of its kind or at the end when there is none, with
the text's own line ends. Every other byte stays as it was, comments and
all, and what would not read is not put in.
