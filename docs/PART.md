# The `.part` file

A project is one text file. It says what the stock is, which tools there
are, what surfaces the part has, and which paths cut which surfaces.
`bedev_project::Project::read` reads it.

Nothing has a default. A number that is needed and not written is an
error, with the line it is missing from. A word the format has but nothing
reads yet is refused by name.

## An example

```
# A pocket 5 deep in a block.
units mm

stock Box(w=100, l=100, h=20, x=0, y=0, z=0)
tool T5 Endmill(dia=10.0)

setup Top(offset=G54, sits=0 0 0)

frame Deep(origin=0 0 -5, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deep
    20 20
    80 20
    80 80
    20 80
)
surface Floor Region(loop=Rim)

run Pocket(setup=Top, tool=T5, floor=Floor, stepover=4.0, direction=climb,
           feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
```

## How it is written

- A statement is a line, or a line with a bracket that runs on until the
  bracket closes.
- Inside a bracket, fields are `name=value`, with commas or line ends
  between them. A row is a line of numbers with no `=`.
- `#` begins a comment that runs to the end of the line.
- Lengths are millimetres. Feeds are millimetres a minute. The spindle's
  speed is turns a minute.
- A name may be used above the statement that declares it. Runs are cut in
  the order they are written.

## The lines

| Line | Says |
|---|---|
| `units mm` | The units. Once, and only `mm` is read. |
| `machine "file"` | The machine's data file, looked for beside the project's. `docs/MACHINE.md` says what one holds. A project with none still reads, and no program is written for it. |
| `stock Box(w=, l=, h=, x=, y=, z=)` | The blank: a box `w` by `l` from the corner `x y`, hanging `h` down from its top at `z`. Once. |
| `tool T1 Kind(dia=, ...)` | A tool, named `T` and its number. `Endmill`, `Ballmill`, `Drill` and `TSlotCutter` are read, with `flute_len`, `shank_dia`, `neck_dia`, `neck_len`, `stickout`, `gauge_len`, `holder`, `holder_nose_dia`, `holder_nose_len`, `holder_body_dia` and `flute_count`. |
| `setup Name(offset=, sits=x y z)` | How the part is held: the machine's word for its work offset, and where the setup's origin sits in the machine's frame. One setup is read. |
| `frame Name(origin=x y z, normal=x y z, u=x y z)` | A plane to draw in. The tool stands along `normal`. `u` is one direction across the plane, square to the normal. Both may be of any length. The second direction across is `normal` crossed with `u`. |
| `curve Name Loop(frame=` then rows `u v` `)` | A closed curve with straight sides, a row for each corner, measured along the frame's two directions. |
| `surface Name Region(loop=)` | The flat inside a loop. The tool is on the side the frame's normal points to. |
| `surface Name Extrude(loop=, low=, high=, side=)` | The walls a loop makes when it is carried along its frame's normal. `low` and `high` are the heights the walls run between, above the frame's plane along its normal. `side` is the side of the walls the tool is on: `inside` the loop or `outside` it. |
| `run Face(setup=, tool=, on=, stepover=, feed=, plunge=, lift=, spindle=, coolant=)` | A path that cuts a region down to its plane, running past its edges. |
| `run Pocket(setup=, tool=, floor=, stepover=, direction=, feed=, plunge=, lift=, spindle=, coolant=)` | A path that clears a region whose edges are walls. |
| `run Side(setup=, tool=, walls=, direction=, feed=, plunge=, lift=, spindle=, coolant=)` | A path that cuts walls with the tool's flank, in one pass round them with the tool's tip at their low end. With the tool outside the walls it has `chord=` as well. |

`lift` is how far above the stock's top the tool travels between cuts,
along its own axis. `direction` is `climb` or `conventional`. `coolant` is
`on` or `off`.

A `Face` or a `Pocket` run is pointed at a `Region` and a `Side` run at an
`Extrude`. A run pointed at the other kind is refused.

A tool outside walls goes round each of their corners on an arc, which is
written as straight moves. `chord` is how far those may lie from the arc,
in millimetres. It must be given when the walls' `side` is `outside`. A
tool inside walls goes round no corner, and `chord` is refused there.

A `Side` run takes everything that stands above the walls' low end where
the tool goes, in the one pass. It is refused when that is deeper than the
tool's flutes are long.

## Walls

```
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Edge Loop(frame=Deck
    10 10
    90 10
    90 90
    10 90
)
surface Outline Extrude(loop=Edge, low=-2, high=0, side=outside)

run Side(setup=Top, tool=T5, walls=Outline, direction=climb, chord=0.001,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
```

The walls of a boss 2 high whose top is the block's, and the pass round
the outside of them.

## Starting from a model

`cargo bedev import model.step` prints the `units`, `stock`, `frame`,
`curve` and `surface` statements for a STEP file's surfaces.
`docs/IMPORT.md` says what it writes and what it cannot yet say.

## Writing the program

```
cargo bedev emit path/to/main.part
```

reads the project and its machine, plans every run, checks every run and
prints the program. A gouge or a reposition through material deeper than
0.01 mm is a warning, with the run's line, and the program is still
printed. If the project or the machine cannot be read, a run cannot be
planned or the program does not read back to its poses, nothing is printed
and the line at fault is named.

## The finished part

The finished part is the blank less everything on the tool's side of each
surface. Paths are checked against it. The tool's side of a region is all
that is over it. The tool's side of walls is all that is inside their loop,
or all that is outside it, between their two heights.

## Not read yet

`units inch`; `stock Cylinder` and `Profile`; the tools `FormTool`,
`CornerRounder` and `ChamferMill`; a second `setup`; the curves `Arc` and
`Spline`; the surfaces `Revolve`, `Patch` and `Face`.
