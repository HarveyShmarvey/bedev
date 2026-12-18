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

run Pocket(setup=Top, tool=T5, floor=Floor, stepover=4.0, stepdown=2.5,
           leave=0.3, direction=climb, entry=ramp, ramp=3, feed=800,
           plunge=300, lift=5, spindle=3000, coolant=on)
run Pocket(setup=Top, tool=T5, floor=Floor, stepover=4.0, stepdown=5,
           direction=climb, entry=plunge, feed=600, plunge=300, lift=5,
           spindle=3000, coolant=on)
```

The first run clears the pocket in two levels, coming down each by a ramp
of 3 degrees, and leaves 0.3 on its floor and its walls. The second takes
that, in one level.

## How it is written

- A statement is a line, or a line with a bracket that runs on until the
  bracket closes.
- Inside a bracket, fields are `name=value`, with commas or line ends
  between them. A row is a line of numbers with no `=`.
- `#` begins a comment that runs to the end of the line.
- Lengths are in the unit the `units` line says, and feeds are that unit
  a minute: millimetres, or inches. The spindle's speed is turns a
  minute, and an angle is degrees.
- A name may be used above the statement that declares it. Runs are cut in
  the order they are written.

## The lines

| Line | Says |
|---|---|
| `units mm` or `units inch` | The unit every length in the file is written in. Once. |
| `machine "file"` | The machine's data file, looked for beside the project's. `docs/MACHINE.md` says what one holds. A project with none still reads, and no program is written for it. |
| `stock Box(w=, l=, h=, x=, y=, z=)` | The blank: a box `w` by `l` from the corner `x y`, hanging `h` down from its top at `z`. Once. |
| `stock Cylinder(dia=, h=, base=x y z, axis=x y z)` | The blank, round: a cylinder `dia` across that stands on the centre of its base and runs `h` along `axis`, a direction of any length. In place of the box. |
| `tool T1 Kind(dia=, ...)` | A tool, named `T` and its number. `Endmill`, `Ballmill`, `Drill` and `TSlotCutter` are read, with `flute_len`, `shank_dia`, `neck_dia`, `neck_len`, `stickout`, `gauge_len`, `holder`, `holder_nose_dia`, `holder_nose_len`, `holder_body_dia` and `flute_count`. |
| `setup Name(offset=, sits=x y z)` | How the part is held: the machine's word for its work offset, and where the setup's origin sits in the machine's frame. It may have `x=` and `z=` as well, which say how the part is turned. |
| `frame Name(origin=x y z, normal=x y z, u=x y z)` | A plane to draw in. The tool stands along `normal`. `u` is one direction across the plane, square to the normal. Both may be of any length. The second direction across is `normal` crossed with `u`. |
| `curve Name Loop(frame=` then rows `u v` `)` | A closed curve with straight sides, a row for each corner, measured along the frame's two directions. |
| `surface Name Region(loop=)` | The flat inside a loop. The tool is on the side the frame's normal points to. It may have `less=` as well: the islands left out of it. |
| `surface Name Extrude(loop=, low=, high=, side=)` | The walls a loop makes when it is carried along its frame's normal. `low` and `high` are the heights the walls run between, above the frame's plane along its normal. `side` is the side of the walls the tool is on: `inside` the loop or `outside` it. |
| `run Face(setup=, tool=, on=, stepover=, stepdown=, feed=, plunge=, lift=, spindle=, coolant=)` | A path that cuts a region down to its plane, running past its edges. It may have `leave=` as well. |
| `run Pocket(setup=, tool=, floor=, stepover=, stepdown=, direction=, entry=, feed=, plunge=, lift=, spindle=, coolant=)` | A path that clears a region whose edges are walls, or open where nothing stands beyond them. `entry` is `plunge`, `ramp` or `helix`, and with it go `ramp=` and `helix=`. It may have `leave=` as well, and where the floor's outline turns inward, the floor has an island or the tool comes down a helix it has `chord=`. |
| `run Side(setup=, tool=, walls=, stepdown=, direction=, feed=, plunge=, lift=, spindle=, coolant=)` | A path that cuts walls with the tool's flank, in a pass round them at each level, the last with the tool's tip at their low end. It may have `leave=` and `lead=` as well, and where the tool goes round a corner it has `chord=`. |

`lift` is how far above the stock's top the tool travels between cuts,
along its own axis. `direction` is `climb` or `conventional`. `coolant` is
`on` or `off`.

A `Face` or a `Pocket` run is pointed at a `Region` and a `Side` run at an
`Extrude`. A run pointed at the other kind is refused.

`stepdown` is the most a run takes along the tool's axis in one level.
What stands where the tool goes, over a region or above the
low end of walls, is read from the stock and cut in levels from the top
down. The levels are evenly deep, as few as leaves none deeper than the
stepdown, and the last is at the surface. A stepdown of all that stands,
or more, is one level. Every level is the whole pattern again: all the
rows of a `Face`, all the loops of a `Pocket`, the pass of a `Side`.
Between levels the tool lifts to where it travels and comes down again.

A run is refused when one level is deeper than the tool's flutes are
long. It is not refused because all that stands is: whether the tool
above its flutes then touches anything is found when the run is checked.

`leave` is the stock to leave: how far short of its
surface a run stops. A `Face` stops that far above its plane. A `Pocket`
stops that far above its floor and that far off its walls. A `Side` stays
that far off its walls, and its tip still goes to their low end. A run
with no `leave` cuts its surface to itself. So a run that roughs and a run
that finishes are two runs pointed at one surface, the first with `leave`
and the second without.

A tool goes round a corner that points at it on an arc, which is written
as straight moves. `chord` is how far those may lie from the arc. Every
corner points at a tool outside walls. Where an outline
turns inward, its corner there points at a tool inside it. So `chord`
must be given on a `Side` run when the walls' `side` is `outside` or
their loop turns inward, and on a `Pocket` run when its floor's loop turns
inward or its floor has an island, whose every corner points at the tool.
A helix is an arc too, so `chord` must be given on a `Pocket` run whose
`entry` is `helix`. A tool inside a loop that never turns inward, with no
island in it, goes round no corner, and `chord` is refused there unless
it comes down a helix.

Whatever its `stepover`, a `Pocket` leaves nothing standing that its tool
can reach inside a loop that never turns inward. Nor does it inside one
that does, or round an island: there its loops lie no farther apart than
the tool's radius. Where two loops a
stepover apart would leave material between their corners, the inner one
runs a radius from the outer instead.

## Coming down into a pocket

`entry` says how a `Pocket` run's tool comes down into material, at each
level from that level's top:

| `entry=` | The tool | With it |
|---|---|---|
| `plunge` | comes straight down, at the plunge feed. | |
| `ramp` | goes down along the loop it is about to cut, in whole laps, and then cuts the loop. | `ramp=`, the steepest it may go, in degrees from the floor's plane. |
| `helix` | goes down a circle beside the loop's start, in whole laps, and feeds across to the start. | `ramp=` as for a ramp; `helix=`, the diameter of the circle the tool's centre goes round; `chord=`. |

`ramp=` and `helix=` are refused on an entry that has no use for them. A
ramp or a helix goes down at the plunge feed, and no move of it is steeper
than `ramp`. Where the tool can come straight down in air, it does, by any
entry: the stock is what says, and air is nothing in the way of the whole
end of the tool. With a ramp or a helix the tool stays down between the
loops of a level wherever the straight way from one to the next keeps
clear of the walls and of every island. A helix that would
cut a wall, and a floor with no loop long enough to ramp along, are
refused.

## Open edges

An edge of a `Pocket` run's floor is a wall unless nothing stands beyond
it: no stock above the height the run cuts to, anywhere along the edge,
within the tool's diameter beyond it. Such an edge is open. Nothing in the
text says so; the stock does, as it is when the run starts. An edge with
material beyond any part of it is a wall along all of it, and every edge
of a floor whose loop turns inward, or that has an island, is a wall.

The tool's centre stays a radius inside a wall. At an open edge it goes a
radius beyond where the material ends, so the floor is cleared out to that
edge, and it comes down in the air there and feeds in, by any entry. An
open edge may be drawn any distance past the stock: the path is the same.
The finished part is the same too, since what an open edge is drawn
through is air.

## Islands

```
curve Rim Loop(frame=Deep
    20 20
    80 20
    80 80
    20 80
)
curve Post Loop(frame=Deep
    44 44
    56 44
    56 56
    44 56
)
surface Floor Region(loop=Rim, less=Post)

run Pocket(setup=Top, tool=T5, floor=Floor, stepover=4.0, stepdown=5,
           chord=0.001, direction=climb, entry=plunge, feed=800,
           plunge=300, lift=5, spindle=3000, coolant=on)
```

A floor round a post. `less` names one or more curves, with spaces
between them, and each is an island: a loop left out of the region. An
island is drawn in the frame of the region's loop, lies wholly inside
that loop, and touches neither it nor another island. One that does not
is refused by name, with the line that names it.

Nothing over an island is on the tool's side of the region, so what
stands there is kept. To a `Pocket` an island is a wall like the floor's
own: the tool's centre stays a radius from it, or a radius and the stock
to leave, the loops beside it run the other way round from those beside
the floor's loop so that `direction` means the same on both, and the tool
travels over it. Where the tool cannot pass between an island and the
floor's loop, or between two islands, what stands there is left and the
rest is cut. A `Face` stops each row with the tool's side on an island
and begins it again beyond, so it leaves a strip along the sides of the
island that its rows run along, nowhere wider than the tool. The walls
of an island are cut by a `Side` run, pointed at an `Extrude` of the
island's curve with `side=outside`.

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

run Side(setup=Top, tool=T5, walls=Outline, stepdown=1, direction=climb,
         chord=0.001, feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
```

The walls of a boss 2 high whose top is the block's, and a pass round the
outside of them at each of two levels.

`lead` is a length. With it the tool comes down that far
from where the pass starts, on its own side of the walls, feeds in to the
start, and after the pass feeds back out the same way before it lifts, at
every level. The lead leaves the pass square to it, or at a corner midway
between square to the two moves that meet there. A lead the tool cannot
come in from without cutting the walls is refused. With no `lead` the tool
comes down onto the pass's start.

## Inches

```
units inch

stock Box(w=4, l=3, h=1, x=0, y=0, z=0)
tool T5 Endmill(dia=0.25)
```

With `units inch` every length written in the file is inches: the stock,
the tools, where a setup sits, a frame's origin, a curve's corners, a
surface's heights, and a run's `stepover`, `stepdown`, `leave`, `chord`,
`lead`, `helix` and `lift`. `feed` and `plunge` are inches a minute.
Directions, `ramp` and `spindle` are what they are in any unit.

Each of them is turned into millimetres once, where the file is read, by
25.4 exactly. Paths, the stock and every check are in millimetres
whatever the file's unit, and so is what `cargo bedev emit` warns of. A
part written in inches is planned as the same part written in
millimetres is.

The program is written in the file's unit when the machine's file says
how, with a `writes` line for that unit. On a machine that states
another unit alone the program is in that one, and on a machine that
states none it is in millimetres. `docs/MACHINE.md` says how a machine
states them.

## Holding the part more than one way

```
setup Top(offset=G54, sits=0 0 0)
setup Back(offset=G55, sits=0 0 0, x=1 0 0, z=0 0 -1)

frame Lower(origin=0 0 -15, normal=0 0 -1, u=1 0 0)
```

A part cut from its top, then turned over and cut from its back.

Everything a project draws is in one frame, the part's: the stock, every
frame, curve and surface, and every path, whichever setup its run names.
A setup does not move any of it. It says how the part is held on the
machine while its runs are cut.

`x` and `z` are the directions the part's x and z axes point along on the
machine, in the machine's frame with every joint at nothing. Both may be
of any length, and `z` is square to `x`. They are given together or not
at all, and with neither the part's axes are the machine's. The part's y
is `z` crossed with `x`. A setup's origin is the part's, so `sits` is
where the part's origin is on the machine in that setup, and the work
offset is set there.

So a surface on the back of the part is drawn where it is, in a frame
whose normal points out of the back, and the run that cuts it names a
setup that turns the back toward the spindle. The run is planned and
checked in the part's frame, against the stock the runs before it left,
whatever setups those were in: the stock is the part's and is carried
from one setup to the next as it is. The finished part is one, and every
run is checked against it.

When the program is written, each path's poses are turned into its
setup's frame, as the machine sees them. A tool the machine cannot hold
along its axis there is refused, as it is in any setup. The runs are
written in the order of the text. Where a run names another setup than
the run before it, the program stops for the part to be moved, with the
lines the machine's file gives as `setup_change`. A machine that gives
none is refused such a project, with the line of the run that moves the
part.

A setup hides nothing. What holds the part, a vice or clamps, is not
said, so no path is kept clear of it and no check finds a tool that
meets it.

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
printed. So is the tool above its flutes, its neck, shank or holder,
going that deep into material. A tool that does not state its shank or
its holder is warned of once, with the tool's line: what that part might
touch is not judged. One more warning says how much is left standing that
the finished part does not keep, and where it is thickest. If the project
or the machine cannot be read, a run cannot be planned or the program
does not read back to its poses, nothing is printed and the line at fault
is named.

```
cargo bedev emit path/to/main.part --report
```

says as well, for each run, the most of the tool that was in the cut:
how deep along its axis and how wide across its travel, each with the
step of the path it happened on.

## The finished part

The finished part is the blank less everything on the tool's side of each
surface. Paths are checked against it. The tool's side of a region is all
that is over it, and nothing over an island of it is. The tool's side of
walls is all that is inside their loop, or all that is outside it, between
their two heights.

## Not read yet

`stock Profile`; the tools `FormTool`,
`CornerRounder` and `ChamferMill`; the curves `Arc` and
`Spline`; the surfaces `Revolve`, `Patch` and `Face`.
