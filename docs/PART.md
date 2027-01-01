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
           leave_floor=0.3, leave_wall=0.3, direction=climb, entry=ramp,
           ramp=3, feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
run Pocket(setup=Top, tool=T5, floor=Floor, stepover=4.0, stepdown=5,
           direction=climb, entry=plunge, feed=600, plunge=300, lift=5,
           spindle=3000, coolant=on)
```

The first run clears the pocket in two levels, coming down each by a ramp
of 3 degrees, and leaves 0.3 on its floor and 0.3 on its walls. The second
takes that, in one level.

## How it is written

- A statement is a line, or a line with a bracket that runs on until the
  bracket closes.
- Inside a bracket, fields are `name=value`, with commas or line ends
  between them. A row is a line of numbers with no `=`.
- `#` begins a comment that runs to the end of the line. Lines that hold
  nothing but a comment, right above a statement, are that statement's
  comment; they change nothing it says.
- Lengths are in the unit the `units` line says, and feeds are that unit
  a minute: millimetres, or inches. The spindle's speed is turns a
  minute, and an angle is degrees.
- A name may be used above the statement that declares it. Runs are cut in
  the order they are written.

## The lines

| Line | Says |
|---|---|
| `version 1` | The version of this format the file is written in. It may be left out, and a file without it is of the first version. Once. |
| `units mm` or `units inch` | The unit every length in the file is written in. Once. |
| `machine "file"` | The machine's data file, looked for beside the project's. `docs/MACHINE.md` says what one holds. A project with none still reads, and no program is written for it. |
| `stock Box(w=, l=, h=, x=, y=, z=)` | The blank: a box `w` by `l` from the corner `x y`, hanging `h` down from its top at `z`. Once. |
| `stock Cylinder(dia=, h=, base=x y z, axis=x y z)` | The blank, round: a cylinder `dia` across that stands on the centre of its base and runs `h` along `axis`, a direction of any length. In place of the box. |
| `holder H1(length=, bore_dia=, bore_depth=, grip=, takes=)` | A holder a tool is seated in. `length` is from the spindle's gauge line to the holder's nose face; `bore_dia` and `bore_depth` the bore a shank goes into and how far below the nose face it runs, a stop set in it counted; `grip` the least length of shank it must hold; `takes` the narrowest shank it holds and the widest. Its rows are its outside, going back from the nose face: how far back, and the diameter there, with straight lines between. They begin at 0 and end at `length`. Where the diameter changes along a stretch, the holder is checked as steps a millimetre long at most, each as wide as the stretch's wider end there. A tool is seated in it with `holder=H1` and one of `seated=`, how far its shank is in the bore, and `stickout=`, how far it stands out of the nose face; the other is worked out from its `overall_len`, which it must state, and so is its `gauge_len`, the holder's `length` and how far the tool stands out. Such a tool states no `gauge_len` and none of `holder_nose_dia`, `holder_nose_len` and `holder_body_dia`. It is refused when it is seated deeper than the bore goes or by less than the holder must grip, when its shank is none the holder takes, and when its flutes or its neck reach into the holder. `holder=` with a name between quotes is a name for people, as it was, and nothing is worked out from it. |
| `tool T1 Kind(dia=, ...)` | A tool, named `T` and its number. `Endmill`, `Ballmill`, `Drill`, `TSlotCutter`, `Tap`, `Reamer` and `BoringBar` are read, with `flute_len`, `shank_dia`, `neck_dia`, `neck_len`, `stickout`, `gauge_len`, `overall_len`, `holder`, `seated`, `holder_nose_dia`, `holder_nose_len`, `holder_body_dia` and `flute_count`. `overall_len` is the whole tool from its tip to the end of its shank, out of any holder; it is kept and nothing is worked out from it. An `Endmill` may have `corner_radius` as well, the radius of the round between its flat end and its side, which leaves some of the end flat. A `Drill` may have `point` as well, the angle of its point, and one that drills has it and `flute_len`. A `TSlotCutter` is a disc with teeth on its rim, on a neck narrower than it: `dia` is the disc's diameter, `flute_len` its thickness, and `neck_dia` and `neck_len` the neck above it. It has all four. A `Tap` has `pitch` and `hole_dia` as well, how far it goes along its axis in one turn and the diameter of the hole it goes into, which is less than its `dia`. A `Reamer` and a `BoringBar` leave a hole of their `dia`; a boring bar's `flute_len` is how high its cutting edge is, and the bar above it is its neck. |
| `tool T1 ChamferMill(dia=, angle=, gauge_dia=, gauge_z=, tip_dia=)` | A tool ground with a cone. `dia` is its body's diameter, `angle` the cone's included angle, `gauge_dia` the cone's diameter at the height `gauge_z` above the tip, and `tip_dia` the diameter of the flat at its tip. It may have `angle_error=` as well, what the angle measured less `angle`, and `shank_dia`, `stickout`, `gauge_len`, `holder`, `holder_nose_dia`, `holder_nose_len`, `holder_body_dia` and `flute_count`. Its shank is what stands over the cone, from where the cone stops cutting up to `stickout`, and is `dia` across unless `shank_dia` is wider. |
| `tool T1 CornerRounder(dia=, radius=, effective_dia=, gauge_z=, pilot=)` | A tool ground with a concave quarter-round. `dia` is its body's diameter, `radius` the arc's radius, `effective_dia` the diameter of the cylinder the arc touches, `gauge_z` the height above the tip of the plane the arc touches, and `pilot` the diameter of the pilot under the arc, which is less than `effective_dia`. It may have `radius_error=` as well, what the radius measured less `radius`, `trail_wall=` and `trail_face=`, the degrees the arc stops short of touching the cylinder and the plane, and `shank_dia`, `stickout`, `gauge_len`, `holder`, `holder_nose_dia`, `holder_nose_len`, `holder_body_dia` and `flute_count`. Its shank is what stands over the arc, from where the arc stops cutting up to `stickout`, and is `dia` across unless `shank_dia` is wider. |
| `setup Name(offset=, sits=x y z)` | How the part is held: the machine's word for its work offset, and where the setup's origin sits in the machine's frame. It may have `x=` and `z=` as well, which say how the part is turned, `restate=`, which says where its program says again everything in force, `header=off`, which leaves its program without a header, and `skip=air`, which leaves out of its runs the passes that meet no material, or `skip=stretches`, which leaves out the stretches inside a pass that meet none as well. `feed_height=` says how far above material the plunge feed begins, and `fast_feed=` beside it the feed down to there and of the lift. |
| `fixture Name Box(setup=, w=, l=, h=, x=, y=, z=)` | A solid that holds the part in a setup, or stands by it there: a jaw, a clamp, a plate. It is written as a `Box` of stock is, in the setup's frame. A tool that touches it is found when the run is checked. |
| `fixture Name Cylinder(setup=, dia=, h=, base=x y z, axis=x y z)` | A fixture, round, written as a `Cylinder` of stock is: a pin, a chuck, a bolt's head. |
| `frame Name(origin=x y z, normal=x y z, u=x y z)` | A plane to draw in. The tool stands along `normal`. `u` is one direction across the plane, square to the normal. Both may be of any length. The second direction across is `normal` crossed with `u`. |
| `curve Name Loop(frame=` then rows `u v` and `arc cu cv cw` `)` | A closed curve whose sides are straight lines or arcs. A row `u v` for each corner, measured along the frame's two directions. A row `arc cu cv cw` or `arc cu cv ccw` after a corner makes the side from it to the next corner an arc. |
| `curve Name Circle(frame=, centre=u v, dia=)` | A closed curve that is one circle. It may have `thread=` as well: the diameter and the pitch of the thread of the hole it is, with a space between them. |
| `surface Name Region(loop=)` | The flat inside a loop. The tool is on the side the frame's normal points to. It may have `less=` as well: the islands left out of it. |
| `surface Name Extrude(loop=, low=, high=, side=)` | The walls a loop makes when it is carried along its frame's normal. `low` and `high` are the heights the walls run between, above the frame's plane along its normal. `side` is the side of the walls the tool is on: `inside` the loop or `outside` it. The walls of a `Circle` with the tool inside may have `point=` as well: the cone a drill leaves under them. Walls with no `point` may have `chamfer=` or `round=`, which break the edge at their high end, and `foot_round=`, the radius of the round between them and the floor at their low end. Walls may have `less=` as well, the loops that stand in the space on the tool's side and are kept, and walls with the tool outside them `within=`, the loop they stand inside. |
| `surface Name Ruled(low=, high=, side=)` | Walls ruled between two loops: a straight line joins each point of the `low` loop to the point of the `high` loop in the same place. `side` is the side of the walls the tool is on, as on `Extrude`. A `Side` run cuts them with the tool's side along the straight lines. |
| `run Face(setup=, tool=, on=, stepover=, stepdown=, feed=, plunge=, lift=, spindle=, coolant=)` | A path that cuts a region down to its plane, running past its edges. It may have `leave_floor=` as well. |
| `run Pocket(setup=, tool=, floor=, stepover=, stepdown=, direction=, entry=, feed=, plunge=, lift=, spindle=, coolant=)` | A path that clears a region whose edges are walls, or open where nothing stands beyond them. `entry` is `plunge`, `ramp` or `helix`, and with it go `ramp=` and `helix=`. It may have `leave_floor=` and `leave_wall=` as well, and where the floor's outline turns inward or has an arc, the floor has an island or the tool comes down a helix it has `chord=`. |
| `run Side(setup=, tool=, walls=, stepdown=, direction=, feed=, plunge=, lift=, spindle=, coolant=)` | A path that cuts walls with the tool's flank, in a pass round them at each level, the last with the tool's tip at their low end. It may have `leave_wall=`, or round ruled walls `leave=`, and `lead=` as well, and where the tool goes round a corner or along an arc it has `chord=`. It may have `stepover=`, and with it `width=`, to walk in to the walls in several times round; `spring=`, to go round the last pass again; `entry=`, as a `Pocket` has it, with `ramp=` and `helix=`; `leave_floor=`; and `wear=`, with `lead=`, to have the pass at the walls brought to size at the machine. With a `TSlotCutter` it comes to the walls from beside the stock, under what the part has over them, and of these it may have `stepover=` alone. |
| `run Edge(setup=, tool=, walls=, direction=, feed=, plunge=, lift=, spindle=, coolant=)` | A path that breaks the edge at the high end of walls, as the walls state it, in one pass along it with a `ChamferMill` or a `CornerRounder`. It may have `lead=` as well, and it has `chord=` where a `Side` run round the same walls has it. It has no `stepdown` and no `leave`. |
| `run Drill(setup=, tool=, holes=, depth=, feed=, lift=, spindle=, coolant=)` | A path that drills round holes, each down its own axis. `holes` names one or more `Circle` curves, with spaces between them. It may have `peck=` as well, and with it `back=`. |
| `run Spot(setup=, tool=, holes=, depth=, feed=, lift=, spindle=, coolant=)` | A path that takes the cone of a `Drill` or a `ChamferMill` a little way down each hole's axis: a spot before drilling, or the chamfer of a hole's mouth. In place of `depth=` it may have `mouth=` or `chamfer=`, and it may have `dwell=` as well. |
| `run Tap(setup=, tool=, holes=, depth=, lift=, spindle=, coolant=)` | A path that taps a thread into holes with a `Tap`. It has no `feed`. |
| `run Ream(setup=, tool=, holes=, depth=, feed=, lift=, spindle=, coolant=)` | A path that reams the walls of holes with a `Reamer`, feeding in and feeding out. It may have `out=` and `dwell=` as well. |
| `run Bore(setup=, tool=, holes=, depth=, feed=, lift=, spindle=, coolant=)` | A path that bores the walls of holes with a `BoringBar`, as a `Ream` run reams them, with the same fields. |

`lift` is how far above the stock's top the tool travels between cuts,
along its own axis. `direction` is `climb` or `conventional`. `coolant` is
`on` or `off`.

A `Face` or a `Pocket` run is pointed at a `Region`, a `Side` run at an
`Extrude` or a `Ruled`, and an `Edge` run at an `Extrude`. A run pointed
at another kind is refused. A
`Drill` run is pointed at curves, each a `Circle`, and has no `plunge`
or `stepdown` and leaves no stock. So are a `Spot`, a `Tap`, a `Ream` and
a `Bore` run.

`stepdown` is the most a run takes along the tool's axis in one level.
What stands where the tool goes, over a region or above the
low end of walls, is read from the stock and cut in levels from the top
down. The levels are evenly deep, as few as leaves none deeper than the
stepdown, and the last is at the surface. A stepdown of all that stands,
or more, is one level. Every level is the whole pattern again: all the
rows of a `Face`, all the loops of a `Pocket`, the pass of a `Side`.
Between levels the tool lifts to where it travels and comes down again.
An `Edge` run is one pass at one height and has no levels.

A run is refused when one level is deeper than the tool's flutes are
long. It is not refused because all that stands is: whether the tool
above its flutes then touches anything is found when the run is checked.

The stock to leave is how far short of a surface a run stops, and a run
says it with the word for what it leaves it on, and has only the words
for what it cuts:

- `leave_floor` is the stock to leave on a floor: a flat region the tool
  stands square to. A `Face` stops that far above its plane, and a
  `Pocket` that far above its floor. A `Side` round walls that stand
  square, an `Extrude`, stops its tip that far above their low end,
  where without it the tip goes to the low end.
- `leave_wall` is the stock to leave on walls that stand square to a
  floor. A `Pocket` stays that far off the walls its floor ends at, and
  off its islands, and a `Side` that far off its `Extrude`.
- `leave` is the stock to leave on what is neither: a `Side` along
  `Ruled` walls, whose tool leans with them, stays that far off them.

So a `Face` has `leave_floor`; a `Pocket` and a `Side` round an `Extrude`
have `leave_floor` and `leave_wall`, each without the other or both, with
the same number or not; and a `Side` along `Ruled` walls has `leave`. One
a run has no place for is refused by its name, as a field no run has is.
A run that states none cuts its surface to itself. So a run that roughs
and a run that finishes are two runs pointed at one surface, the first
leaving stock and the second none.

A `Pocket` whose `leave_floor` and `leave_wall` differ leaves each where
it is said: every level and the last height are the floor's, and the
loops along the walls are set in by the walls'. Beside an open edge
there are no walls, and the tool goes a radius clear of the material
there whatever is left on walls.

A run once said all of this with the one word `leave`. A file that does
still reads, as [Old words](#old-words) says.

A tool goes round a corner that points at it on an arc, and beside an arc
of a loop on an arc about the same centre. An arc in a path is written as
straight moves. `chord` is how far those may lie from the arc, and they lie on the side of it away from the wall: the tool
is never nearer a wall than its radius. Every corner points at a tool
outside walls. Where an outline turns inward, its corner there points at
a tool inside it. So `chord` must be given on a `Side` run when the
walls' `side` is `outside` or their loop turns inward or has an arc, and
on a `Pocket` run when its floor's loop turns inward or has an arc, or
its floor has an island, whose every corner points at the tool. A helix
is an arc too, so `chord` must be given on a `Pocket` run whose `entry`
is `helix`. A tool inside a loop with straight sides that never turns
inward, with no island in it, goes round no corner, and `chord` is
refused there unless it comes down a helix.

The straight moves an arc is written as end on one circle, so a machine
whose file says it takes arcs is given the arc again in its program.

Whatever its `stepover`, a `Pocket` leaves nothing standing that its tool
can reach inside a loop with straight sides that never turns inward. Nor
does it inside one that turns inward or has an arc, or round an island:
there its loops lie no farther apart than the tool's radius. Where two loops a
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

## Arcs

```
curve Slot Loop(frame=Deck
    20 40
    80 40
    arc 80 50 ccw
    80 60
    20 60
    arc 20 50 ccw
)
curve Hole Circle(frame=Deck, centre=50 50, dia=40)
```

A row that begins with `arc` makes the side from the corner above it to
the next corner an arc: the corner on the next corner's row, or the
loop's first corner when the arc's row is the last. `cu cv` is the arc's
centre, measured as a corner is. `cw` and `ccw` say which way round the
centre the arc goes from the one corner to the other, clockwise or
counter-clockwise, seen from the side the frame's normal points to. So
the slot above has a half circle at each end.

Both corners must be the same distance from the centre, to within 0.001
mm, whatever unit the file is written in. An arc's centre, and a
`Circle`'s `centre` and `dia`, are lengths in the file's unit as a corner
is. The arc is then drawn about the point nearest the written centre that
is exactly as far from the one corner as from the other. An arc whose
corners are farther apart than that in their distances is refused, with
the line it is written on and the two distances, in the file's unit. So is an `arc` row with
no corner on the row above it: the first row of a loop, or one after
another `arc` row.

A loop that is one corner and one `arc` row is a whole circle through that
corner. `Circle` says the same in one line: `centre` is its centre and
`dia` its diameter, and it is the loop with the one corner `cu + dia/2,
cv` and the row `arc cu cv ccw`.

A loop with arcs may be written either way round, as one with straight
sides may.

## Open edges

An edge of a `Pocket` run's floor is a wall unless nothing stands beyond
it: no stock above the height the run cuts to, anywhere along the edge,
within the tool's diameter beyond it. Such an edge is open. Nothing in the
text says so; the stock does, as it is when the run starts. An edge with
material beyond any part of it is a wall along all of it, and every edge
of a floor whose loop turns inward or has an arc, or that has an island,
is a wall: only a straight edge is ever open.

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
island's curve with `side=outside` and `within=` the loop of the walls
it stands inside.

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

## Walking in to walls

```
run Side(setup=Top, tool=T5, walls=Outline, stepdown=2, direction=climb,
         stepover=4, width=12, spring=1, entry=ramp, ramp=3, leave_wall=0.3,
         leave_floor=0.2, chord=0.001, feed=800, plunge=300, lift=5,
         spindle=3000, coolant=on)
```

A `Side` run goes once round its walls at each level unless it says
more. None of what follows is needed, and a run with none of it goes once
round, straight down onto its start. Walls ruled between two loops have
none of it, and a
`TSlotCutter` has `stepover` alone: either is refused with the field
that has no place.

`stepover` is the most the tool takes across at a time, and no more than
its diameter. With it the tool goes round as far from the walls as stock
stands first, then that much nearer, and last at the walls, at every
level. Where the walls' loop turns inward, or the tool is inside it, the
times round lie no farther apart than the tool's radius. The tool stays
down from one time round to the next, and steps across on a slant, eight
times as far along as across where that keeps it as far from the walls
as the time round it is going to: straight across it would meet the
stock over nearly its whole width.

`width` is how far from the walls the stock to take stands, measured
from the walls themselves. It goes only with `stepover`. With none, how
far is read from the stock: as far from the walls as anything stands
between the heights of their two ends, in the space on the tool's side of
them, and the tool goes round as far out as it can: nowhere farther
inside walls than it can go, no nearer a loop that bounds the walls'
space than it fits, and no farther out than one time round follows the
whole of the walls. What then still stands beyond is found when the run
is checked. A `width` that is stated is gone round whole, or the run is
refused.

`spring` is a count, one or more: how many times more the tool goes
round the pass at the walls, at the same place, at every level, before
it leaves. It takes nothing further but what the tool sprang away from.

`entry` is what it is for a `Pocket`, with `ramp=` and `helix=` beside
it, and a run with none comes straight down, as `plunge`. Where the whole
end of the tool comes down in air it comes straight down by any entry,
so walls that are open, come to from outside the stock, are come down to
the same by any entry. Elsewhere a `ramp` goes down along the time round the tool is
about to cut and a `helix` down a circle beside its start, no move
steeper than `ramp`. A time round shorter than the tool is wide is
refused for a ramp, and a helix that does not fit for a helix. With
`lead` as well the tool comes straight down at the lead's far end, and
where that is not in air the run is refused: it does not come straight
down into material when another way was stated. With `lead` and
`stepover` the tool comes down a lead off the first time round and
feeds out a lead off the last, where it lifts.

`leave_floor` is the stock to leave on the floor: how far above the
walls' low end the tip stops. `leave_wall` is the stock to leave on the
walls alone, and a run with no `leave_floor` takes its tip to the low
end.

## Walls brought to size at the machine

```
run Side(setup=Top, tool=T5, walls=Outline, stepdown=2, direction=climb,
         lead=6, wear=on, chord=0.001, feed=800, plunge=300, lift=5,
         spindle=3000, coolant=on)
```

`wear` is `on` or `off`, and a run that does not say it is cut as with
`off`. With `wear=on` the pass at the walls is cut with wear
compensation: the machine shifts the tool to one side of its way by the
length the operator has entered in the tool's wear register, so that
walls which measure large or small are brought to size by changing that
number, and the program is not written again.

Nothing of the path changes. It is planned, checked and written where
the tool's axis goes with nothing in the register, a radius and the
`leave_wall` off the walls, and what the program gains is the machine's words
that turn the shift on and off, on two lines it already had. So the
register holds what the walls are to move by, a small length either way,
and never the tool's radius.

- **Which side** is the side away from the walls, so that a length more
  than nothing leaves the walls standing farther out. It follows from
  where the walls stand beside the pass, seen down the tool's axis: a
  `climb` cut keeps the walls on the tool's right and is shifted left,
  inside walls and outside them, and a `conventional` cut the other way.
- **Where it comes on and goes off.** It needs `lead`, and a run with
  `wear=on` and none is refused. The shift comes on during the straight
  move that brings the tool to the start of the pass at the walls: the
  lead in, or with `stepover` the move across from the time round before.
  It goes off during the lead out. Neither of those two moves is ever
  written as part of an arc.
- **What is cut with it.** The pass at the walls and its `spring`
  passes. The times round farther from the walls that a `stepover` adds
  are cut without it.
- **At every level** it comes on and goes off again. The way down to a
  level and the lift from it are out of the plane a control shifts the
  tool in, and are made with no shift.

In a setup that says `skip=air` a level left out takes its shift with
it, and each level that is cut comes on and goes off as it did. A
setup that says `skip=stretches` leaves out no more of such a run than
that: a pass cut with the shift is not trimmed inside.

It has no place on ruled walls, where the tool's axis turns as it goes
round, or with a `TSlotCutter`: either is refused with the field. A
machine whose file states no words for it cannot be given it, and
`emit` refuses the run: see `MACHINE.md`. The setup's sheet lists the
runs cut with it and the words that turn it on, which name the register
where the machine's words name one.

## Ruled walls

```
frame Base(origin=0 0 0, normal=0 0 1, u=1 0 0)
frame Rim(origin=0 0 10, normal=0 0 1, u=1 0 0)
curve Foot Loop(frame=Base
    -7 -10
    7 -10
    arc 7 -7 ccw
    10 -7
    10 7
    arc 7 7 ccw
    7 10
    -7 10
    arc -7 7 ccw
    -10 7
    -10 -7
    arc -7 -7 ccw
)
curve Top Loop(frame=Rim
    -5 -8
    5 -8
    arc 5 -5 ccw
    8 -5
    8 5
    arc 5 5 ccw
    5 8
    -5 8
    arc -5 5 ccw
    -8 5
    -8 -5
    arc -5 -5 ccw
)
surface Boss Ruled(low=Foot, high=Top, side=outside)
```

The walls of a boss 20 across at its foot and 16 across 10 above it, its
upright corners rounded to 3 at both ends. An `Extrude` cannot say them,
and neither could walls that leaned the same all round: their corners
would be rounder at one end than at the other.

The two loops are drawn in frames whose normals are parallel, and the
`high` loop's plane is above the `low` loop's, along the low loop's
normal. Each loop has as many pieces as the other, and the pieces are of
the same kinds in the same order: where one loop has a line the other has
a line, and where one has an arc the other has an arc that turns the same
way. A piece is the side that leaves a corner, so the corners are paired
in the order they are written, from the first. The two loops run the same
way round. Walls whose loops are not so are refused, with the line that
names them.

Each piece of the low loop is joined to its piece of the high loop by
straight lines, the rulings: the point a share of the way along the one,
to the point the same share of the way along the other. Along an arc the
share is of the angle it turns through. A ruling may lean any way, and
the walls are as straight as their rulings: a tool laid along one cuts
them with its side.

The tool's side of ruled walls is all that is inside their loop at each
height between the two loops, or all that is outside it, as `side` says.
They have no `less`, `within`, `chamfer`, `round` or `foot_round`.

```
run Side(setup=Top, tool=T5, walls=Boss, stepdown=12, direction=climb,
         chord=0.01, feed=600, plunge=200, lift=5, spindle=4000, coolant=on)
```

A `Side` run cuts ruled walls with the tool's side laid along their
rulings, in a pass round them at each level. Wherever it stands the tool
leans along the ruling there, its axis the ruling's way from the `low`
loop to the `high` one, and its axis a radius from the ruling, square to
the walls halfway between the way they face at the ruling's two ends, so
that its side lies along the ruling. A
level is a height above the low loop's plane, and the tool's end is where
each ruling is at that height. What stands where the tool goes, up the
rulings, is cut in levels from the top down as on other walls: none
deeper along a ruling than `stepdown`, the last with the tool's end at the
low loop. A run one of whose levels is longer along a ruling than the
tool's flutes are is refused. `leave` stands the tool that much farther
off the walls.

Where both loops have a line, the tool goes from the ruling at one end to
the ruling at the other in one move. Along arcs it goes in chords, by the
angle they turn through, as many as keep every chord within `chord` of
both arcs; two arcs that turn through different angles are gone along by
the same share of each. At a corner that points at the tool, it turns
about the ruling there. So `chord` must be given when the tool is outside
the walls, or either loop turns inward or has an arc, and only then.

The tool's radius and `leave` must fit every inside corner: an arc the
tool is inside of may at no height between the loops have a smaller
radius than they come to, and a sharp corner that points away from the
tool is refused whatever the tool. A corner that points away and hardly
turns, as where a loop's arcs are fitted to a model and meet the pieces
beside them a little out of line, is no sharp corner where the tool,
square to neither side but halfway between, stays off both by standing
no more than `chord` farther off: there it stands, once, between the
two sides. Only an end mill cuts ruled walls.

With `lead` the tool comes down its own axis that far off the start of
the pass, square to the walls, and feeds in and out again as on other
walls.

A ruling may lean along the walls as well as across them, and walls may
lean out over their low loop. Then the tool's end, square to the ruling,
goes below the low loop's plane beside it, by no more than the tool's
diameter times the sine of how far the ruling leans. Walls
that twist, whose rulings do not all lie in one plane with their
neighbours, are cut as nearly as a straight tool can: square to them
halfway between the way they face at a ruling's two ends, it may be
nearer them at either end by its radius times one less the cosine of
half the angle they turn through along it, and inside an arc of the
walls by that times the arc's radius over the arc's radius less the
tool's.

## Walls the part stands over

```
tool T8 TSlotCutter(dia=25, flute_len=4, neck_dia=10, neck_len=20, shank_dia=12)

frame Shelf(origin=0 0 -13, normal=0 0 1, u=1 0 0)
curve Groove Loop(frame=Shelf
    0 6
    74 6
    arc 74 16 ccw
    84 16
    84 40
    arc 74 40 ccw
    74 50
    0 50
)
surface GrooveWalls Extrude(loop=Groove, low=0, high=6, side=outside)

run Side(setup=Top, tool=T8, walls=GrooveWalls, stepover=3, stepdown=4,
         direction=climb, chord=0.001, feed=300, plunge=200, lift=5,
         spindle=1200, coolant=on)
```

The walls of a groove 6 high and 6 deep round three sides of a block 90
by 56, and a cutter that goes round them in two levels. The groove runs
out through the fourth side, and its loop is closed along it: there the
cutter goes round outside the block.

The part stands over both ends of such walls, so no tool comes down to
them. A `Side` run whose tool is a `TSlotCutter` comes to its walls from
beside the stock, and nothing in the text but the tool says so. At every
level the tool comes straight down where all of it is clear of what
stands, feeds straight in to the pass, goes round, feeds straight back
out the same way, and lifts there. It never lifts under the part.

With no `lead` the way in is as short as puts the tool `lift` clear of
the stock beside it, to within a cell of the stock. `lead` states how
long it is instead, from the pass's start, and is refused when the tool
would not come down clear of the stock there. The pass starts where any
`Side` run's does, or where no way in is found there, at the first corner
of the pass after it from which one is.

`stepover` is the most the cutter takes across at a time. What stands
beside the walls between their two ends may reach farther from them than
that: the groove is deep, or the blank is larger than the part. Then the
tool goes round that much farther off the walls first, as many times as
it takes, and each time round begins on the way in. Where the walls'
loop turns inward, or the tool is inside it, the times round lie no
farther apart than the tool's radius. With no `stepover` it goes round
once, at the walls. Each time round begins where the one before it
began, and the cutter steps straight across.

The levels go from the walls' high end to their low. The cutter takes
its own thickness in the first, with its top at the high end, so
`stepdown` is no less than it is thick. Walls higher than that are cut in
more levels, and a level deeper than the cutter is thick is refused. So
is a cutter thicker than the walls are high, with both lengths: it would
cut into the part over them or under them.

The neck goes round beside what the part has over the walls, half of
`dia` less `neck_dia` from them, and the stock to leave more. A part that
stands out that far over the walls is refused, with how far it does,
where, and how far from the walls the neck goes. At a sharp corner of the
part over walls whose corner is round it stands out farther than
anywhere else. A neck that meets stock the part does not keep, or too
short a one, so that the shank or the holder meets something, is found
when the run is checked, as it is for any tool.

## Walls that stand inside other walls

```
curve Pocket Loop(frame=Deck
    20 15
    80 15
    80 65
    20 65
)
curve Boss Circle(frame=Deck, centre=50 40, dia=25)
surface PocketWalls Extrude(loop=Pocket, less=Boss, low=-5, high=0, side=inside)
surface BossWalls Extrude(loop=Boss, within=Pocket, low=-5, high=0, side=outside)

run Side(setup=Top, tool=T1, walls=PocketWalls, stepdown=5, direction=climb,
         feed=600, plunge=300, lift=5, spindle=3000, coolant=on)
run Side(setup=Top, tool=T1, walls=BossWalls, stepdown=5, direction=climb,
         chord=0.01, feed=600, plunge=300, lift=5, spindle=3000, coolant=on)
```

The walls of a pocket 5 deep with a round boss left standing in it, the
walls of the boss, and a pass round each.

Walls take the space on the tool's side of them between their two
heights: all that is inside their loop, or all that is outside it, however
far. `less` and `within` say where that space ends short of that.

`less` names one or more curves, with spaces between them, that stand in
the space and are no part of it: what is inside each is kept. On walls
with the tool inside, each lies wholly inside the walls' loop. `within`
names one curve the walls stand inside, and is given only on walls whose
`side` is `outside`: the space ends at it, and what is beyond it is kept.
Such walls may have `less` as well, for what else stands in the same
space, as a second boss in the same pocket does: each of those lies
inside the `within` curve and outside the walls' loop. Walls whose `side`
is `outside` have `less` only with `within`. Walls with neither mean what
they mean without them.

Every curve named is drawn in the frame of the walls' loop. None touches
or crosses the walls' loop or another named beside it, and none of
`less` holds another. One that does not fit is refused by name, with the
line that names it. Walls that state a `point` are a drilled hole's and
have no `less`.

The walls are still the sides of their own loop and of no other. That
is what a `Side` run goes round and an `Edge` run follows, and what
`chamfer` and `round` break. The other curves' sides are walls too, and
are said by `Extrude` statements of their own, as the two above say each
other's. Two statements may say the same space: the finished part loses
it once.

A tool that goes round such walls must fit between them and every curve
that bounds their space. Along its pass, and along its `lead`, the
centre of a `Side` run's tool comes no nearer one of those curves than
the tool's radius. The stock to leave is left on the walls and not on
the curves that bound them. An `Edge` run's tool keeps its axis as far
from them as the tool is wide at the walls' high end: how far its axis
is set off the walls, and the break's width or radius more. A chamfer
mill that does not fit at one setting is set nearer its tip, as it is
where it would cut into the part. A run whose tool does not fit is
refused with the curve's name, the place on its pass
where the gap is too narrow, how wide the gap is there and how wide the
tool needs it.

## Holes

```
tool T3 Drill(dia=3.4, point=118, flute_len=39)
tool T4 Drill(dia=6.0, point=118, flute_len=28)

frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve H1 Circle(frame=Deck, centre=8 8, dia=3.4)
curve H2 Circle(frame=Deck, centre=72 8, dia=3.4)
curve Middle Circle(frame=Deck, centre=40 30, dia=6)

surface Through1 Extrude(loop=H1, low=-12, high=0, side=inside)
surface Through2 Extrude(loop=H2, low=-12, high=0, side=inside)
surface Blind Extrude(loop=Middle, low=-8, high=0, side=inside, point=118)

run Drill(setup=Top, tool=T3, holes=H1 H2, depth=13, peck=3.4, back=0.5,
          feed=120, lift=5, spindle=4000, coolant=on)
run Drill(setup=Top, tool=T4, holes=Middle, depth=8, feed=150, lift=5,
          spindle=2500, coolant=on)
```

Two holes drilled through a plate 12 thick, in pecks, and one drilled 8
deep that does not go through.

A hole is a `Circle`. Its mouth is the circle, on its frame's plane, and
its axis is the frame's normal through the circle's centre. The drill
stands along that normal and goes in against it, so a hole drawn on a
frame that leans is drilled leaning, by a machine that can hold the drill
so. The holes of one run are drilled in the order they are named. They
may be drawn in more than one frame, and the normals of those frames are
one direction.

`depth` is how far below the mouth the hole is drilled at its full
diameter, along its axis. The drill's point goes deeper by its own
length. There is one way to say a hole that goes through: a depth that
takes the full diameter out of the far side, so that the point is clear
of it. The plate above is 12 thick and its corner holes are 13 deep.

The tool is a `Drill` that states its `point`, the angle between its two
lips in degrees, and its `flute_len`. The point is a cone of that angle,
`dia / 2 / tan(point / 2)` long, and with it the stock loses what a drill
takes: the round of the hole and the cone under it. A hole is as wide as
its drill, so the drill's `dia` and the circle's are the same to within
0.001 mm, whatever unit the file is written in, and a run whose are not
is refused with both names and both diameters. A hole wider than any
drill is opened by a `Pocket` or a `Side` run. A hole is refused when
what stands in it is deeper than the drill's flutes are long, since the
flutes are what brings the chips out, and when nothing stands in it.

Without `peck` the drill feeds from where it travels to its depth in one
go, and comes out. With `peck` it takes what stands in the hole in bites,
evenly deep, as few as leaves none deeper than the peck. After each bite
it comes right out, to where it travels, and goes back down to `back`
above where it left off, neither at a feed, and feeds again. Where that
is no lower than where it travels, it feeds on from where it travels.
`back` goes with `peck` and is refused without it.

`feed` is the feed going down. `lift` is how far above the stock's top
the drill travels between holes and comes out to between bites: the top
over the holes and over the straight way from each to the next, or the
highest mouth where that is higher. Where stock stands over a mouth the
drill starts its bites from the stock's top.

A machine whose file states no cycle is given a straight move for each
of these. One that states its own is given a hole as one line of its
cycle, where the hole's steps are that cycle's: with `cycle_drill` a
hole drilled in one go, and with `cycle_peck` one drilled in bites.
`MACHINE.md` says how a machine states its cycles.

### Spots and chamfered mouths

```
tool T1 Drill(dia=10, point=90, flute_len=12)

surface Broken Extrude(loop=Plain, low=-12, high=0, side=inside, chamfer=0.5)

run Spot(setup=Top, tool=T1, holes=Plain Fit, depth=1.5, feed=100, lift=5,
         spindle=2000, coolant=on)
run Spot(setup=Top, tool=T1, holes=Plain, chamfer=0.5, feed=100, lift=5,
         spindle=2000, coolant=on)
```

Two holes spotted 1.5 deep before they are drilled, and the mouth of one
chamfered 0.5 wide once it is.

A `Spot` run is a kind of its own and no field of a `Drill` run, because
a `Drill` run's two rules are not a spot's: its tool is as wide as its
hole, and its `depth` is how deep the hole is at that width. A spot's
tool is as wide as it likes, and only its cone goes in. So a drill still
makes a hole of its own diameter, with nothing let pass.

The tool is one with a cone at its end: a `Drill` that states its
`point`, or a `ChamferMill`. It stands on each hole's axis, feeds down
from where it travels, and comes out, as a drill does without `peck`.
How deep is said once, one of three ways:

- `depth=` is how far below the hole's mouth the tool's tip goes, along
  the hole's axis.
- `mouth=` is how wide the cone is at the hole's mouth. The tip goes as
  deep as makes it so, which the cone's angle gives: half the mouth for
  a cone of 90 degrees with no flat at its tip.
- `chamfer=` is the width of the chamfer the cone leaves round the
  hole's mouth: the cone is that much wider than the hole on every side
  at the mouth. A chamfer is a flat at 45 degrees, so the tool's cone is
  90 degrees, as an `Edge` run's `ChamferMill` is.

A spot with none of the three is refused as lacking `depth`, and one
with two of them as saying it twice. The tool never goes deeper than
this says. A spot is cut with the cone alone: one deeper than the cone
is long, or wider at the mouth than the cone is, is refused, since the
tool's body would then be drilling a hole of its own.

`dwell=` is how long the tool waits at its depth before it comes out,
in seconds, whatever unit the file is written in.

An `Edge` run breaks the edge of a hole too, where its walls state
`chamfer=`, but by going round the walls with the tool's axis set off
them, so it needs a `ChamferMill` narrower than the hole. A `Spot` run
with `chamfer=` is the one plunge on the hole's axis, with a tool wider
than the hole.

What a spot cuts is checked as any cut is. The cone of a spot narrower
than its hole is inside the hole. A chamfer is the part's where the
hole's walls state `chamfer=` with the same width, and until it is cut
checking says the sharp edge is rest material there. A spot wider than
its hole whose walls state no chamfer, or a narrower one, is found as a
gouge. Walls that state a `point` state no chamfer, so the mouth of a
hole that does not go through cannot yet be said to be chamfered.

Nothing is asked of what stands where a spot goes: the chamfer of a
hole already drilled is a ring thinner than the stock's cells.

### Threads

```
tool T2 Drill(dia=5, point=118, flute_len=30)
tool T4 Tap(dia=6, pitch=1, hole_dia=5, flute_len=15)

curve Thread Circle(frame=Deck, centre=15 20, dia=5, thread=6 1)

run Drill(setup=Top, tool=T2, holes=Thread, depth=14, feed=120, lift=5,
          spindle=3000, coolant=on)
run Tap(setup=Top, tool=T4, holes=Thread, depth=11, lift=5, spindle=400,
        coolant=on)
```

A hole drilled 5 across and tapped M6 by 1, 11 deep.

A `Tap` states its `dia`, the thread's own diameter, its `pitch`, how
far it goes along its axis in one turn, and `hole_dia`, the diameter of
the hole it goes into. A hole's circle is the hole as it is drilled, so
the circle a `Tap` run is pointed at has the tap's `hole_dia`, to
within 0.001 mm, and one that has the tap's `dia` is refused. The thread
is cut into the walls between the two diameters and is no shape of the
part or of the stock: as a solid the tap is `hole_dia` across, so in the
hole it is made for it takes nothing and gouges nothing.

A circle says its hole has a thread with `thread=`: the thread's own
diameter and then its pitch, two lengths in the file's unit with a
space between them, as `thread=6 1` above. The diameter is more than
the circle's `dia`, which stays the hole as it is drilled. A pitch is
written as a length in inches too: a quarter inch with twenty threads
to the inch is `thread=0.25 0.05`, and threads to the inch are not
written. A `Tap` run pointed at a hole that states a thread is cut with
a tap of that `dia` and `pitch`, each to within 0.001 mm, and with any
other it is refused with both threads. A hole that states none takes
any tap that goes into it. The thread changes no path and no shape:
it says what the hole is, so that a tap's run is checked against it
and `cargo bedev propose` taps the hole. Holes are alike only where
they state one thread or none.

`depth` is how far below the mouth the tap's end goes. A `Tap` run
states no `feed`: a tap goes its pitch for each turn of the spindle, so
its feed is `pitch` times `spindle`, 400 mm a minute above, in and out,
and a run that states one is refused. The path is the tap fed down each
hole's axis to its depth and fed out again to where it travels.

A hole is refused when anything stands on its axis or near it above
where the tap's end goes, since a tap does not cut there: the hole is
drilled first, and deeper than it is tapped.

The spindle turns the other way on the way out, which is the machine's
to do, in a cycle of its own that taps. A `Tap` run is written with that
cycle, each hole a line of it or a move it is made after, on a machine
whose file states one with `cycle_tap`. On any other `cargo bedev emit` refuses the project: a tap
is never written as plain moves, which would break it. `docs/MACHINE.md`
says how a machine states its cycles.

### Reamed and bored holes

```
tool T3 Drill(dia=5.8, point=118, flute_len=30)
tool T5 Reamer(dia=6, flute_len=20)

curve Pilot Circle(frame=Deck, centre=45 20, dia=5.8)
curve Fit Circle(frame=Deck, centre=45 20, dia=6)
surface Fitted Extrude(loop=Fit, low=-12, high=0, side=inside)

run Drill(setup=Top, tool=T3, holes=Pilot, depth=14, feed=120, lift=5,
          spindle=3000, coolant=on)
run Ream(setup=Top, tool=T5, holes=Fit, depth=12.5, feed=80, lift=5,
         spindle=600, coolant=on)
```

A hole drilled 5.8 across and reamed to 6.

A `Reamer` and a `BoringBar` leave a hole of their own `dia`, so the
circle a `Ream` or a `Bore` run is pointed at has that diameter, to
within 0.001 mm, and the hole's walls are drawn on it. The drill before
is narrower, and a drill is as wide as its hole: so the hole it drills
is a circle of its own, at the same centre.

The tool feeds down each hole's axis until its end is `depth` below the
mouth, and feeds out again to where it travels, so that it does not mark
the walls it has cut. `out=` is the feed coming out; without it the tool
comes out at `feed`. `dwell=` is how long it waits at its depth, in
seconds. Neither tool comes out any other way: a boring bar taken off
the walls before it comes out is a cycle of the machine's, which is not
read.

A hole is refused when anything stands on its axis or near it above
where the tool's end goes: neither tool cuts at its centre. How much
they take off the walls is not judged.

A wait is written with the machine's own line for one, which its file
states with `dwell`, or in its cycle that drills and waits. A machine
that states no way to write a run's wait is given no program with it:
`cargo bedev emit` refuses the project.

### What the finished part has of a hole

A run does not make a hole part of the finished part. A surface does:
the walls of the hole, an `Extrude` of its circle with `side=inside`.

A hole that goes through is its walls and nothing else, from the mouth
to the far side: `low` at the far side or beyond it, `high` at the
mouth. The drill's point comes out into air, where the part keeps
nothing.

A hole that does not go through ends in the cone the drill's point
leaves, and its walls say so with `point=`, the cone's angle in degrees:
`low` is where the full diameter ends, `depth` below the mouth, and the
cone goes on below `low` to its tip on the hole's axis. `point` is given
only on walls whose loop is a `Circle` and whose `side` is `inside`. On
walls with no `point` the part keeps everything below `low`, so the
drill's point there is found as a gouge, as deep as the point is long.
So is any hole drilled where no walls say one.

## Broken edges

```
surface Rim Extrude(loop=Outer, low=-18, high=0, side=outside, chamfer=1)
surface Wall Extrude(loop=Pocket, low=-5, high=0, side=inside, round=1)

tool T5 ChamferMill(angle=90.0, gauge_dia=8.0, gauge_z=3.75, dia=12.0, tip_dia=0.5)
tool T6 CornerRounder(radius=1.0, effective_dia=4.0, gauge_z=2.0, dia=6.0, pilot=3.9)

run Edge(setup=Top, tool=T5, walls=Rim, direction=climb, chord=0.001,
         feed=400, plunge=150, lift=5, spindle=6000, coolant=on)
run Edge(setup=Top, tool=T6, walls=Wall, direction=climb, chord=0.001,
         feed=400, plunge=150, lift=5, spindle=6000, coolant=on)
```

The top edge of a boss chamfered 1 wide, and the top edge of a pocket
rounded to 1.

The edge that is broken is the one at the walls' high end: the end the
frame's normal points to, where the shank of a tool beside the walls is.
`chamfer` is the width of a flat at 45 degrees to the walls: it leaves
the walls that far below their high end and reaches that far across from
them at it. `round` is the radius of a quarter-round the walls and the
face at their high end both touch. Walls state one or neither, never
both, and neither is more than the walls are high. No other angle of
chamfer is read. Walls that state a `point` are a drilled hole's and
state neither.

The chamfer or the round is part of the finished part. Along a straight
side and along an arc it follows the walls. At a corner that points at
the tool the breaks of the two sides meet in a line, and at a corner that
points away from it the break goes round the corner. Until an `Edge` run
has cut it, checking says the sharp edge is rest material there.

An `Edge` run goes once along the edge, the tool standing along the
frame's normal on its own side of the walls. Its pass follows the walls
as a `Side` run's does, so `direction`, `chord` and `lead` mean what they
mean there, and `chord` is given when a `Side` run round the same walls
would need it. The tool comes down onto the pass's start, or a `lead`
from it, goes round and lifts.

A `ChamferMill` cuts a `chamfer`, and its `angle` and `angle_error` must
make 90 degrees. It is set with its cone on the chamfer. Its flank runs
from the rim of its tip flat out to its body, and the chamfer takes its
own width of that: what is left over is shared evenly below the chamfer
and above it, so the chamfer is cut by the middle of the flank and never
by the tip, which hardly moves, or by where the flank ends. The tool's
axis is then the tip flat's radius and half of what is left over from
the walls. Where the tool set so would cut into the finished part
somewhere else, as its tip would into a floor that lies near under the
chamfer, the chamfer is cut nearer the tip instead: with three eighths
of what is left over below it, then a quarter, then an eighth, the first
of them at which the tool keeps out of the part. A chamfer wider than
the flank reaches across is refused, and so is a tool that goes into the
part however it is set, with where.

A `CornerRounder` cuts a `round`, and its `radius` and `radius_error`
must make the round's radius to within 0.01 mm, whatever unit the file
is written in. It has one setting: its axis half its `effective_dia`
from the walls and its tip `gauge_z` below their high end, so that its
arc touches the walls and the face at their high end. Its pilot is
narrower than `effective_dia`, so it clears the walls below the round.
A rounder that goes into the finished part set so is refused, with
where.

Inside a loop, an arc tighter than the tool's axis is set off the walls
is no part of the pass, and neither tool reaches into a corner that
points away from it: the edge there is left as it was, and checking says
how much stands.

## Rounds at the foot of walls

```
tool T2 Endmill(dia=10, corner_radius=1.5)

surface Wall Extrude(loop=Pocket, less=Post, low=0, high=9, side=inside, foot_round=1.5)
surface PostWall Extrude(loop=Post, within=Pocket, low=0, high=9, side=outside, foot_round=1.5)
surface Floor Region(loop=Pocket, less=Post)
```

A pocket whose floor meets its walls, and those of the post in it, in a
quarter-round of radius 1.5. The walls state it, the round of their own
loop alone. `low` is the floor's plane, and the loops are where the walls
and the floor would meet without the round. The foot round and what the
edge at the high end is broken to are together no more than the walls are
high. Walls that state a `point` state no `foot_round`.

The round is part of the finished part: metal that stands in the corner
between the walls and the plane of their low end. Every surface on that
plane keeps it, so a floor that has the walls' loop for its own loop or
for an island says nothing of it. A surface on that plane that would take
some of the round without having that loop is refused, with the line that
names it, and so are two sets of walls that state different rounds at one
loop. A surface on another plane takes what its own text says.

A tool may have a corner of its own, `corner_radius`. One equal to the
round cuts it exactly. One larger leaves metal there, and checking says
how much. One smaller cannot follow the round and would cut into it, so it
is kept off:

- A `Pocket` keeps its tool farther from every wall of its floor, by the
  largest round less the tool's corner and less the stock to leave. A run with a flat tool then clears the floor, and a run
  with a tool of the right corner cuts the rounds after it. Where what
  it leaves on the floor and on the walls differ, the tool's side stays
  off the walls by what is left on them, or by more where the round
  asks it: as far as keeps its corner from the round by the lesser of
  the two, with its tip as high as the floor's stock. A tip no lower
  than the round is high, and a corner whose middle is no lower than
  the round's, need no more than the walls' stock.
- A `Side` goes along its walls to their low end, where there is no
  keeping off that still cuts the walls, so it is refused with both radii
  unless its `leave_wall` makes up the difference. Walls cut as far as the
  round begins are walls of their own, with `low` that much higher and no
  `foot_round`.
- A `Face` runs past the edges of its region, so a region whose own loop
  has a round at it is refused, and it stops short of the rounds of
  islands.

The flat of a tool with a corner is narrower than the tool. A `Pocket`
lays its loops no farther apart than that flat leaves nothing standing
between them, whatever the `stepover`.

## Inches

```
units inch

stock Box(w=4, l=3, h=1, x=0, y=0, z=0)
tool T5 Endmill(dia=0.25)
```

With `units inch` every length written in the file is inches: the stock,
the tools, where a setup sits, a fixture's sizes and its place, a frame's origin, a curve's corners, a
surface's heights and its `chamfer`, `round` or `foot_round`, and a run's `stepover`,
`width`, `stepdown`, `leave`, `leave_floor`, `leave_wall`, `chord`, `lead`, `helix`, `lift`, `depth`,
`peck`, `back`, `mouth` and `chamfer`, a tap's `pitch` and `hole_dia`, and both numbers of a circle's `thread`. `feed`,
`plunge` and `out` are inches a minute. Directions, `ramp`,
`spring`, `point`, `spindle`, `dwell` and a tool's `angle`, `angle_error`, `trail_wall` and
`trail_face` are what they are in any unit.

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

When the programs are written, each path's poses are turned into its
setup's frame, as the machine sees them. A tool the machine cannot hold
along its axis there is refused, as it is in any setup. Each setup that
has runs has a program of its own, with the machine's first and last
lines, and its runs in the order of the text. The programs come in the
order the setups first appear among the runs. A setup's runs follow one
another: a run in a setup that the runs before it already left is
refused, with its line, since its setup's program would cut it before
the runs between.

The window shows the whole part as one program. Where a run names
another setup than the run before it, that program stops for the part
to be moved, with the lines the machine's file gives as `setup_change`.
A machine that gives none is refused it, with the line of the run that
moves the part.

## What holds the part

```
setup Top(offset=G54, sits=0 0 0)
fixture FixedJaw Box(setup=Top, w=150, l=30, h=40, x=-25, y=-30, z=-8)
fixture MovingJaw Box(setup=Top, w=150, l=30, h=40, x=-25, y=100, z=-8)
fixture Stop Cylinder(setup=Top, dia=12, h=20, base=-12 50 -20, axis=0 0 1)
```

A block held in a vice by its lower 12 mm, the jaws 8 below its top,
against a round stop.

A `fixture` is a solid that holds the part in a setup, or stands by it
there. It has a name, which no other fixture has, and it names its
setup. It is a `Box` or a `Cylinder`, written with the words the stock
is written with: a box `w` by `l` from the corner `x y`, hanging `h`
down from its top at `z`; a cylinder `dia` across that stands on the
centre of its `base` and goes `h` along its `axis`. A setup may have
any number of them, and a shape that is neither is said with several.

It is written in the setup's frame: from the part's origin, along the
machine's directions with every joint at nothing. So a jaw is written
square to the machine however the setup turns the part, and in a setup
that says no `x` and `z` its frame is the part's. Where a joint turns
the part, the fixtures turn with it: they are fixed to the part for as
long as its setup lasts.

A fixture is no stock. No path cuts it, no path is planned round it and
no rest material is counted on it. When a run is checked, every
part of its tool is followed along every move of its path, the moves
that cut and the moves that do not: the flutes, the neck, the shank and
the holder. One that goes deeper than 0.01 mm into a fixture of the
run's setup is a finding, said with the run's line, the step, the part
of the tool, how deep and the fixture's name, and it stops `emit` as any
finding does. The depth is how far inside the fixture the deepest point
of the tool is. Each step is a finding. Where one part of the tool is in
one fixture on steps that follow one another, `emit` and `check` say
them in one line: the first and last of the steps, how many findings
that is, and the deepest of them with its step and its place. The
number of findings said at the end counts each step, and `check --json`
lists each. A part of a tool that the tool does not state is not
judged against a fixture either, and is warned of as it is for
material. A fixture of another setup is not looked at.

A fixture that stands where the part is is a fault of the text, said
with the fixture's line before any run is planned. No fixture may go
into the finished part, in any setup. A fixture of the setup the first
run is in may not go into the blank. One of a later setup may stand
where the blank was, since the runs before it may have cut that away;
whether they have is not judged.

What is not said is not seen. With no fixture a setup hides nothing: no
check finds a tool that meets what holds the part, and the setup's sheet
says so. The table, the vice's body and whatever else stands near are
seen only where a fixture says them.

Between two runs of a setup the part may turn, and it may turn once more
to where the machine's file says a program ends. Those turns are no step
of any run. They are followed against the setup's fixtures where the
machine's file says where its slides stand while the part turns
(`orbit_at` in `docs/MACHINE.md`) and the tool states `gauge_len`: the
tool in the spindle is stood there and the part, with its fixtures, is
turned under it. A part of the tool that goes deeper than 0.01 mm into a
fixture is a finding, said with the line of the run the turn is written
before, or of the last run for the turn that ends the program, with
which turn it is, the part of the tool, how deep at its deepest and the
fixture's name. It is one finding for a turn, a part of the tool and a
fixture, and it stops `emit` as any finding does:

```
finding: plate.part: line 25: the turn before the run takes the tool's holder 3.200 mm into fixture `FixedJaw` at (12.000, -31.500, 40.250)
finding: plate.part: line 25: the turn that ends the program takes the tool's holder 3.200 mm into fixture `FixedJaw` at (12.000, -31.500, 40.250)
```

Where a setup has fixtures and such a turn cannot be followed, one
warning says so and why, once for the setup:

```
warning: mill.machine: the machine does not state `orbit_at`, so whether a tool touches a fixture of setup `Top` while the part turns or the tool moves between runs is not judged
warning: plate.part: `T1` does not state `gauge_len`, so whether a tool touches a fixture of setup `Top` while the part turns or the tool moves between runs is not judged
```

The first turn of a program is never followed, since where the machine's
joints stand when a program begins is not known. On a machine with a
joint that turns, a setup with fixtures is warned of it once:

```
warning: plate.part: the turn that begins the program is made from where the joints then stand, which the program does not know, so whether a tool touches a fixture of setup `Top` during it is not judged
```

The moves of the tool from the end of a run to where the slides stand
for a turn, and from there across and down to the first pose of the next,
are followed against the fixtures as well, on a machine with no joint
that turns too. A touch is a finding with the line of the run the tool is
taken clear of or comes to:

```
finding: plate.part: line 25: the move across before the run takes the tool's flutes 3.200 mm into fixture `FixedJaw` at (12.000, -31.500, 40.250)
finding: plate.part: line 25: the move to the run's first pose takes the tool's flutes 3.200 mm into fixture `FixedJaw` at (12.000, -31.500, 40.250)
finding: plate.part: line 25: the move clear of the run takes the tool's flutes 3.200 mm into fixture `FixedJaw` at (12.000, -31.500, 40.250)
```

Each is taken as straight, as `docs/MACHINE.md` says. One that cannot be
followed is warned of once for the setup and the reason. Where a turn
cannot be followed for the same reason the warning above says it of both,
and a first move that starts from nowhere known is said with the first
turn:

```
warning: plate.part: the turn that begins the program and the move to its first run are made from where the joints then stand, which the program does not know, so whether a tool touches a fixture of setup `Top` during them is not judged
warning: plate.part: the move that begins the program is made from where the slides then stand, which the program does not know, so whether a tool touches a fixture of setup `Top` during it is not judged
warning: plate.part: `T1` does not state `gauge_len`, so whether a tool touches a fixture of setup `Top` while it moves between runs is not judged
warning: mill.machine: the machine does not state `orbit_at`, so whether a tool touches a fixture of setup `Top` while it moves between runs is not judged
warning: mill.machine: the machine states `orbit_at` for X and Z and not which goes first, so whether a tool touches a fixture of setup `Top` as it is taken clear of a run is not judged
```

## Where a program says things again

```
setup Top(offset=G54, sits=0 0 0, restate=tool)
```

A control keeps much of what a line says in force until another line
says otherwise: the tool in the spindle and its length, the work offset,
the word a move is made with, where each joint stands, the feed.
`restate` says where a setup's program says all of it again, whether or
not it has changed. It is one of four words:

| Word | Where everything in force is said again | What is left out between |
|---|---|---|
| `line` | At every line: each move holds its word and every joint, and its feed if it cuts. | Nothing. |
| `run` | Where each run begins: every one of the machine's `ready` lines, and a first move with every joint. | Between two moves, the word where it is the word of the move before, a joint whose number is the same, and the feed where it is the same. |
| `tool` | Where the tool changes. | That, and for a run cut with the tool of the run before it the `ready` lines whose blanks are `{tool}` or `{offset}`, where they would be written exactly as they were: the tool change, the tool's length and the work offset. |
| `never` | Only at the program's top. | That, and such a `ready` line wherever it would be written exactly as it was for the run before, though the tool changes: the work offset is said once while it stays the same. |

A setup that says none is `run`.

The word says where a program can be begun again with nothing missing:
at any line, at any run, at any change of tool, or only at its top. The
setup's sheet says what each run's lines leave out.

Some things are written wherever the word is:

- **The first move after a line that is no move is whole**: its word,
  every joint, and its feed if it cuts. Such lines are the machine's own
  (a wait, a cycle, the plane arcs lie in, the words for wear
  compensation, a brake), and what they leave in force is not known.
  So a run's first move is always whole.
- **An arc** holds its word, the two slides of its plane and its centre.
- **A move that turns the part** holds every joint and its own feed.
- **A move that changes no number** holds every joint.
- **Every run is ended with the machine's `stop` lines**: its spindle
  and coolant are stopped and the tool is taken clear before the next
  run, and the spindle and coolant are started again for that run.
- **Nothing is left out of a setup's first run**, nor of the first run
  after the part is moved in the one program the window shows.

The program reads back to the same poses whichever word it is written
with.

## What a program says of itself

```
%
G21
G90 G17
(BEDEV 0.1.0)
(PROJECT POCKET_BOSS.PART 04E7A116E995FCF6)
(MACHINE MILL.MACHINE 3BF21A3FC05126C3)
(SETUP TOP, 5 RUNS, MM)
(OFFSETS G54)
(T1 ENDMILL DIA=8)
(T3 CHAMFERMILL DIA=12)
(RUN 1 POCKET FLOOR T1)
G53 G00 Z0
M06 T1
```

A program begins with the machine's `start` lines, and then says in
comments what it was written from and what it holds.

The first three comments are what it was written from, and no project
turns them off, nor the one that follows them where paths were planned
with the machine's rates, which "Stretches of a pass that meet no
material" tells of: the version of what wrote it, then the project's file
and the machine's, each by its name and the fingerprint of its text.
Only a file's name is said, without the folders it is in. A fingerprint
is sixteen digits of base sixteen. It is the same for the same text on
any computer, however the file's lines are ended, and another for a text
with any other change, so a program can be held against the files it
is said to come from. It is made to catch a change, not to prove that
nothing was made to match it. No date or time is written: the same
project writes the same program, byte for byte, whenever it is written.

The rest is the header:

- the setup's name, how many runs the program holds, and the unit it is
  written in;
- the work offsets it uses;
- each tool it uses, by its number: its name, its kind, its `dia`, and
  its `stickout`, `gauge_len` and `holder` where the tool states them,
  the lengths in the program's unit;
- where each run's lines begin, the run: its place among the project's
  runs, counted from one, its kind, what it cuts and its tool.

```
setup Top(offset=G54, sits=0 0 0, header=off)
```

`header=off` leaves a setup's program with the first three comments and
no more. `header=on` is what a setup that says nothing has.

### How a tool comes down and lifts

```
setup Top(offset=G54, sits=0 0 0, feed_height=2)
setup Top(offset=G54, sits=0 0 0, feed_height=2, fast_feed=3000)
```

In a setup that says neither word, a tool comes down to each pass at
the plunge feed all the way from the height the run travels at, and
lifts without cutting.

- **`feed_height`** is how far above material the plunge feed begins.
  The tool goes down to there without cutting, then on at the plunge
  feed. It still lifts without cutting. In the program that is rapid,
  cut feed, rapid.
- **`fast_feed`**, beside it, is the feed for the ways down and up
  through air. The tool goes down at it to `feed_height` above
  material, then on at the plunge feed, and lifts at it to the height
  the run travels at. The moves over at that height stay moves that do
  not cut. In the program that is rapid, fast feed, cut feed, fast
  feed, rapid.

Both are positive, in the file's units: a length, and a length a
minute. `fast_feed` without `feed_height` is refused.

```
G00 X10.000 Y5.000 Z5.000            G00 X10.000 Y5.000 Z5.000
G00 X10.000 Y5.000 Z2.000            G01 X10.000 Y5.000 Z2.000 F3000.000
G01 X10.000 Y5.000 Z-2.000 F300.000  G01 X10.000 Y5.000 Z-2.000 F300.000
```

- **Material is where any part of the tool first meets it** on the way
  down, its shank and holder too, in the stock as the steps before
  leave it. The height is measured from there up the tool's own axis,
  whichever way it stands. Where the way down meets no material the
  height is measured from the pose it ends at. The whole way the tool
  goes is asked of the stock, not places on it.
- **It is no less than a cell of the stock**: the stock is known no
  finer, so a smaller `feed_height` begins the plunge feed a cell above
  material.
- **A way down no longer than the height is as it was**, at the plunge
  feed from the height the run travels at.
- **A lift that meets material is not fed.** It stays a move that does
  not cut, and checking finds it as it did.
- **Of a ramp or a helix**, the way straight down in air before it is
  what goes so. The ramp and the helix keep their feed.
- **With `wear=on`** the shift comes on and goes off during the moves
  it did: the ways down and the lifts are made with none.

It holds for each way down and each lift of the setup's `Face`,
`Pocket`, `Side` and `Edge` runs, whatever its `skip` says. The runs
that make holes come down by their own `lift` and cycles, and are what
they are without it. What stands after a run is what stood without it.

With `skip=stretches` the way down and the lift are counted as they
will go, so more stretches of air may be left out. The report counts a
way at `fast_feed` among the cuts that meet no material, since it is
at a feed, and it is no finding. The setup's sheet has `feed height`
and `fast feed` among the setup's lines.

### Passes that meet no material

```
setup Top(offset=G54, sits=0 0 0, skip=air)
```

A run is planned for what its surface asks, and the runs before it may
have left it nothing in places: a `Pocket` that finishes a floor two
`Side` runs have already gone over, loop after loop of it in air.
`skip=air` leaves out of the setup's `Face`, `Pocket` and `Side` runs
each pass that meets no material anywhere in the stock the runs before
left, as `emit --report` measures it: a pass that takes no more than
the tolerance from what any cell of the stock holds. A setup that says
nothing has every pass, and its program is what it was.

Only a whole pass is left out, and only one the run's own path lifts
before and after:

- of a `Pocket` that plunges into a floor walled all round, each loop
  at each level. With a ramp, a helix or an open edge the loops of a
  level are reached from one another, and a level is left out whole or
  not at all;
- of a `Face`, all the rows of a level where each row is one stretch,
  and where rows are cut in stretches that stay apart, each stretch
  with the rows that follow it at the feed;
- of a `Side`, a level: every time round at it and every spring pass,
  through which the tool stays down.

Nothing inside a pass is trimmed, no pose is put in that the whole path
did not have, and the tool goes from where it lifted to where it next
comes down at the height it travels at. Where that move would meet
material the pass is kept. A run none of whose passes meets material is
cut whole: checking and the report say what such a run does. What
stands after the run is what stood with every pass cut, to the
tolerance.

Because a run's levels are counted from what stands, each level meets
material somewhere, and a level is seldom left out whole: what is left
out is mostly the loops of a plunged `Pocket`. A `Side` run of ruled
walls or with a cutter on a neck, an `Edge` and the runs that make
holes are cut whole whatever the setup says. The sheet of a setup that
says it has `skips air` among the setup's lines.

### Stretches of a pass that meet no material

```
setup Top(offset=G54, sits=0 0 0, skip=stretches)
```

A pass may meet material in one place and go on in air for the rest: a
pass round a boss that stands at the end of its blank, with material
beside one wall only. `skip=stretches` leaves out what `skip=air` does,
and inside each pass that is kept the stretches that meet no material:
steps, and parts of straight steps, one after another, none of which
takes more than the tolerance from the stock the steps before left.

Where a stretch is left out the tool lifts along its own axis from a
pose of the pass to the height the run travels at, goes at that height
to over a later pose of the pass, and comes down its axis onto it at
the plunge feed, or as the setup's `feed_height` and `fast_feed` say. A
stretch that begins a pass is left from over the
pass's start, and one that ends it ends where the pass lifts.

- **Every pose kept is on the way of the whole pass**, in its place and
  its order. A pose that is put in is one moved up the tool's axis, or
  one on a straight step.
- **A straight step is divided where a stretch begins or ends inside
  it**, and nowhere else: a wall that is cut for part of its length has
  a pose where the part that is kept ends, with the step's own axis and
  feed. A pass nothing is left out of has not one pose more.
  - To find where, the step is looked at in pieces, no longer than a
    cell of the stock or a quarter of the tool's radius, whichever is
    more, and each is asked of the stock as the whole way the tool goes
    along it. So material however thin that the stock holds is not
    passed over between two places looked at; a longer piece only
    keeps more of the way in air. What is left out is then asked again
    in one.
  - A straight step is a cut square to the tool's axis. A chord of an
    arc is not divided, nor a step that goes down or up as it goes, as
    a ramp does, nor one along the axis: each is cut whole or left out
    whole. Chords are known by one another: two cuts one after the
    other, as long to a hundredth, that turn by no more than 30
    degrees.
- **Beside each stretch that cuts, the way in air is kept** for as
  long as the tool's radius: the tool leaves what it cut, and comes to
  what it will cut, along the pass. So it comes down only onto a place
  it would have come to through air.
- **A move that is put in meets no material**, in the stock as the
  steps before it leave it. A stretch whose lift, way over or way down
  would meet any is cut as it was.
- **A stretch is left out only where that is quicker**: its steps at
  their feeds, against the lift, the way over and the way down at the
  plunge feed, or each as the setup's `feed_height` and `fast_feed`
  have it go.
  - Where the project names a machine whose file states `rapid_rate`,
    the lift and the way over are counted with the machine's rates:
    each a move from rest to rest at the least `rapid_rate` of its
    slides and the least `rapid_acceleration` any of them states, which
    no straight move of the machine is slower than, whichever way the
    part is held. A machine whose slides do not stand square to one
    another is counted as one that states no rates. Then the lift and
    the way over cost little, and a stretch is left out wherever it
    takes longer to cut than the way down takes at the plunge feed.
  - Where it names none, or one that states no rates, no rate is
    known, and a move that does not cut is counted no faster than the
    fastest feed of the run, which every machine is. So a straight
    stretch is never left out, since the way over it is as long, and a
    stretch round a corner or along rows is left out where it is longer
    than the way straight over by more than the lift and the way down
    cost.

  However little it saves, a stretch that is quicker gone round is left
  out: the end of a pass that goes on past its last cut for longer than
  the tool's radius lifts sooner.
- **A spring pass is gone round whole**, with no step divided. It is there for what the tool
  left by bending, which the stock does not show.
- **A `Side` run with `wear=on` is not trimmed inside a pass**, and
  neither is a pass whose poses do not all have one tool axis.

What stands after the run is what stood with every step cut, to the
tolerance, and checking finds what it found. The sheet of such a setup
has `skips air, and stretches of a pass` among the setup's lines.

So the paths of a setup that says `skip=stretches` are of the machine's
file as well as the project's: a change to its `rapid_rate` or
`rapid_acceleration` lines may change them, and the program written
from them. No other setup's paths are. A program that holds such paths
says so after what it was written from, header or no header, in the
comment `paths planned with the machine's rapid rates`, and its sheet
has `planned with the machine's rapid rates` among the setup's lines.
`cargo bedev emit`, `cargo bedev check` and the window plan so, and
the window plans such a project again when those lines change.

How a comment is written, with which letters and how long, is the
machine's, and `docs/MACHINE.md` says how its file states it and what
becomes of what a comment cannot hold. The program above is written for
a machine that writes its comments in capitals. A machine whose file
states no `comment` has programs with no comment at all, and
`cargo bedev emit` then warns that they do not say what they were
written from. A comment changes no other line of a program, and the
program reads back to the same poses with its comments or without.

## Starting from a model

`cargo bedev import model.step` prints the `units`, `stock`, `setup`,
`frame`, `curve` and `surface` statements for a STEP file's surfaces.
`docs/IMPORT.md` says what it writes and what it cannot yet say.
`cargo bedev propose main.part` then proposes the `tool` and `run`
statements that cut them, from the user's library, and `docs/LIBRARY.md`
says how.

## Writing the program

```
cargo bedev emit path/to/main.part
```

reads the project and its machine, plans every run, checks every run and
prints the program of a project with one setup. A gouge or a reposition through material deeper than
0.01 mm is a finding, said with the run's line. So is the tool above its
flutes, its neck, shank or holder, going that deep into material, and
any part of the tool going that deep into a fixture of the run's setup.
With a
finding no program is printed or written, whichever run or setup it is
in, and the command ends with status 3. `--with-findings` writes the
programs all the same, and the findings are still said. A tool that does
not state its shank or its holder is warned of once, with the tool's
line: what that part might touch is not judged. `Ruled` walls two of
whose paired arcs turn through different angles are measured a little
off where they are, and where that comes to a cell of the stock or more
they are warned of, with their line and both lengths: the finished part
may then be drawn with gaps there. What checking finds is not changed by
it. One more warning says how
much rest material is on the finished part, and one for
each place found says how thick it is there, which surface it is
on, and why it was left where the text says: no run is pointed at the
surface, the last run pointed at it states that much stock to leave,
on it or on what it meets, as a pocket beside its walls,
that run's tool does not fit the corner, or every run pointed at the
walls is a `Side` run that goes round them and the place is farther from
them than any of those cuts. How thick is measured along
the surface's normal, as 5 mm standing on a face is 5 mm however near
its edge the place is. In a corner, and wherever what stands along the
normal is nearer another surface, it is the least distance from the
place to air. What stands thinner than 0.01 mm is not counted. Each setup's program is warned of where it rests on the
setup's place on the machine: a run that turns the part in a setup that
says `sits=0 0 0`, which is what is written where the place is not known,
a joint taken past a limit, a slide not judged because a tool states
no `gauge_len`, and the turns between runs not judged against the
setup's fixtures. `docs/MACHINE.md` says how a joint is held to its limits,
and one warning says which slides the machine's own lines move to no
place its file states.
One warning says that the programs do not say what they were written
from, where the machine's file states no `comment`.
A warning stops no program. If the project
or the machine cannot be read, a run cannot be planned or the program
does not read back to its poses, nothing is printed, the line at fault
is named and the command ends with status 1.

```
cargo bedev emit path/to/main.part --setup Top
cargo bedev emit path/to/main.part --out path/to/programs
```

A project with more than one setup has a program for each. `--setup`
names the one to print. With `--out` each program, or the one `--setup`
names, is written to a file of its own in that folder, named for the
project's file and the setup, as `main.Top.nc`, and the files' names are
printed in the order of the setups. A setup whose name is not letters,
digits, `_` and `-` alone is not written to a file, and neither are two
setups whose names differ only in their capitals: `--setup` prints the
program of each. The files are all written or none is: when one cannot
be, the folder holds what it held. With neither, a
project with more than one setup prints nothing and names its setups.
What is asked for that cannot be given, a setup with no runs or a name
that is no file's, is refused before any run is planned.

```
cargo bedev emit path/to/main.part --report
```

says as well, for each run, the most of the tool that was in the cut:
how deep along its axis and how wide across its travel, each with the
step of the path it happened on. On a line of its own it says how much
of the run's cutting meets no material in the stock the runs before
left: how far the tip goes in it and how long that takes at the run's
feeds, each beside that of all the run's cuts, and the longest stretch
of it, by the steps of the path it begins and ends on.

A cut meets no material where it takes no more than the tolerance from
what any cell of the stock holds, after the run's own earlier moves: a
pass gone round again, a spring pass among them, meets none. A cut is
judged in pieces of at most eight cells of travel, each whole, so what
is said to meet none is never more than does; and stock that stands
thinner than a cell may go unseen. The report says the cell and the
tolerance once, after the runs.

## Checking without writing

```
cargo bedev check path/to/main.part
cargo bedev check path/to/main.part --json
```

`check` reads, plans and checks as `emit` does, writes each setup's
program to nowhere, and prints everything `emit --report` says of the
project, in the same lines and the same order: how finely it looked,
each finding, each warning, each run's engagement and how much of its
cutting meets no material, and how long the program of every setup
takes, whichever setups there are. It prints no program and writes no
file. With a finding it still says all the rest, says how many there
are, and ends with status 3, as `emit` does; with none it ends with
status 0. What stops `emit` with status 1 stops `check` the same way,
and then nothing is printed but why.

`--json` prints the same as one JSON document in place of the lines.
Its fields are always all there and always in this order, a part and an
item to a line. A length is millimetres whatever the file's unit, a
time is minutes, a place is `[x, y, z]` in the part's frame, a line is
counted from one and a step of a path from zero. A number is rounded to
nine decimals. What is not known, or is not of the thing said, is
`null`. Every `said` is the sentence the lines say, without the file
and the line before it. The same project and machine give the same
bytes, on any system.

| Field | Holds |
|---|---|
| `version` | `1`. It changes when a field is taken away, renamed or comes to mean something else, and not when one is put in. |
| `project`, `machine` | The names of the two files, without their folders. |
| `checked` | How finely it looked: `cell`, the side of a cell of the stock, `tolerance`, and `said`. |
| `findings` | Each finding, in the runs' order: `line`, the run's; `kind`, one of `gouge`, `reposition_in_material`, `stock_grew`, `touch`, `turn_touch` and `move_touch`; `step`; `depth`; `at`; for a `touch`, `part`, the tool's `flutes`, `neck`, `shank` or `holder`, `into`, one of `stock`, `finished_part` and `fixture`, and `fixture`, its name; for a `turn_touch`, a touch made while the part turns between two runs, and a `move_touch`, one made as the tool goes to a run's first pose or is taken clear of its last, the same with no `step`; and `said`. |
| `touch_stretches` | The touches of fixtures as the lines say them, in the runs' order: one part of the tool in one fixture on steps that follow one another is one. `line`, the run's; `first` and `last`, its steps; `count`, how many findings it stands for; `part`; `fixture`, its name; `deepest`, the deepest of them, by its `step`, `depth` and `at`; and `said`. |
| `warnings` | Each warning, in the order the lines say them: `kind`, one of `tool_not_judged`, `unsteady_walls`, `leftover`, `sits`, `past_limit`, `slide_not_judged`, `turns_not_judged`, `moves_not_judged`, `first_turn_not_judged`, `first_move_not_judged`, `arc_within`, `own_lines_not_judged` and `no_comment`; `line`, where it is said of one; `setup`, where it is of one setup's program; and `said`. |
| `leftover` | The rest material on the finished part, whether or not there is any: `cells`, `volume` in cubic millimetres, `thickest` and `places`, each a `thickness` and where it is `at`, the thickest first, `unprobed`, the cells not looked at closely, and `said`. Then `stands`, each of `places` in their order with the surface it stands on: `at`; `surface`, its name, `null` on a face of the blank that no surface cuts; `thickness`, how thick it stands along that surface's normal; `least`, its least distance to air; `why`, why it was left; and `said`. `why` holds `kind`, one of `no_run`, `leave`, `corner`, `beyond` and `not_known`; `line`, the line of the run it is said of; `leave`, the stock that run leaves, whichever of its words says it; `dia`, how far across that run's tool is; and `reach`, how far from the walls that run clears going round them, its `lead` aside; each is `null` where the kind is another. |
| `air_held_to` | The sentence that says what a cut that meets no material is held to. |
| `runs` | Each run, in the project's order: `line`, `kind`, `cuts`, the names of what it is pointed at, `setup`, `tool`, `engagement`, `air` and `time`. `engagement` holds `axial` and `radial`, each an `amount` and the `step` it happened on, `flute_len` and `said`. `air` holds `cuts`, every cut of the run, and `air`, those that meet no material, each a `length` and its `minutes` at the run's feeds; `longest`, the longest stretch of them, by the steps it is `first` and `last` on with its `length` and `minutes`; `said`; and `stretches`, every stretch of them in the path's order, each as `longest` is. `time` is the run's part of its setup's program, `null` for a run no program holds: `known`, what of it is known, `cutting`, `rapid`, `turn_before` and `turn_after`, the turns of the part before the run and at the program's end that `rapid` counts, as it does the moves to the run's first pose that are timed, `tool_change`, `kept` or `changed`, `tool_changing`, the minutes that change takes, nothing where the tool is kept, and `untimed`, how many of its moves are not timed. |
| `setups` | Each setup that has a program, in the programs' order: `setup`, its name, and `time`: `known`, what of it is known, `cutting`, `rapid`, `tool_changes`, how many, `tool_changing`, `untimed`, how many moves are not timed, and `said`. |

## Comparing two programs

```
cargo bedev compare old/main.Top.nc new/main.Top.nc --machine path/to/mill.machine
cargo bedev compare old/main.Top.nc new/main.Top.nc --machine path/to/mill.machine --json
```

`compare` reads two programs of one setup that `emit` wrote for one
machine, the old one first, and says how the new one differs, run by
run. Both are read back with the machine's words, and a run of one is
paired with the run of the other that says the same of itself in its
comment: its kind and what it cuts, the first such run with the first.
A pair is compared by what its lines mean, the joint values of its
moves and their feeds, and not by its bytes, so a run that is numbered
anew or said in other words is the same run.

The first line says whether the programs differ: they are the same byte
for byte, the same to the machine with only comments that differ, the
same to the machine with lines written another way that mean the same,
or they differ, with how many runs are changed, added, removed and
moved. Then comes what differs outside the runs: each line of the
header that only one of them says, a program whose header names another
text of the machine than the one it is read with here, and the first of
the machine's own lines outside the runs that is not the same in each.
Then a line for each run of the new program, in its order, and one for
each run only the old one has:

```
compared: old/plate.Top.nc and new/plate.Top.nc: the programs differ: 1 run changed
header: only the old program says `PROJECT PLATE.PART 2B2EA04E14AAF61A`
header: only the new program says `PROJECT PLATE.PART ADE4692A178ACA3A`
run 1 DRILL H1 H2 H3 H4 T3: the same
run 2 DRILL MIDDLE T4: changed: feeds only: 1 move with another feed, the first at line 90 of the old program and line 90 of the new program, 150.000 then 125.000; 12 then 12 lines; cutting 0:05.9 then 0:07.1
```

A run is `the same`, `written another way, means the same`, `added`,
`removed` or `changed`. A changed run says each thing that changed, the
old before the new: its `tool`, by its number, its `work offset`, by its
place among the machine's, its `speed`, its `coolant`, and its moves.
Where the moves themselves differ, where they go, how, or how many
there are, it names the line of the first that differs in each program
and how many moves each has. Where they are the same and only feeds
differ, it says how many moves have another feed, the lines of the
first and its two feeds. `feeds only` and `speed only` say that nothing
else changed. Then it says how many lines the run has in each, comments
not counted, and how long its moves that cut take in each, from the
lines as they are written; a run that cuts along an arc does not say
how long. A run whose number changed says `was run` and its old number.
A run that stands elsewhere among the runs both programs have says
`moved from place` and `to place`, its places among each program's
runs; of two that changed places, one is said to have moved.

`compare` ends with status 0 when it compared, whether or not the
programs differ, and with status 1, saying why and nothing else, when a
file is not read, a program is not read with the machine's words, as
one of another machine is not, a program does not say first that bedev
wrote it or does not say what its runs are, as one written with its
setup's header off does not, the two are of two setups, or the machine
states no way to write a comment.

`--json` prints the same as one JSON document in place of the lines, in
the manner of `check --json`: its fields are always all there and always
in this order, a line is counted from one, a time is minutes, a number
is rounded to nine decimals, and what is not known, or is not of the
thing said, is `null`. Every `said` is a line the lines say, the first
without the files before it. The same files give the same bytes, on any
system.

| Field | Holds |
|---|---|
| `version` | `1`. It changes when a field is taken away, renamed or comes to mean something else, and not when one is put in. |
| `old`, `new`, `machine` | The names of the three files, without their folders. |
| `identical` | Whether the two programs are the same bytes. |
| `same` | Whether they are the same to the machine. |
| `comments` | Whether any comment differs. |
| `said` | The first line: whether the programs differ. |
| `header` | Each line of the header that only one program says, the old one's first: `program`, `old` or `new`; `line`, what it says; and `said`. |
| `other_text` | Each program whose header names another text of the machine than the one it is read with here: `program` and `said`. |
| `own` | The first of the machine's own lines outside the runs that is not the same in each, `null` where they are the same: `old_line` and `new_line`, each `null` where that program has no more, and `said`. |
| `runs` | Each run of the new program, in its order, then each only the old one has: `run`, its kind, what it cuts and its tool; `how`, one of `same`, `written`, `changed`, `added` and `removed`; `moved`, whether it stands elsewhere among the runs both have; `old` and `new`, where it stands in each program, `null` in one that has it not; `changed`; and `said`. `old` and `new` hold `number`, the run's number, `place`, its place among the program's runs, `first` and `last`, its lines, `lines`, how many of them are no comment, and `cutting`, the minutes of its moves that cut, `null` where it cuts along an arc. `changed` is `null` but for a changed run, and holds `tool`, by its number, `offset`, by its place among the machine's, `speed` and `coolant`, each an `old` and a `new` or `null` where it is the same; `moves`, with the `old_line` and `new_line` of the first move that differs and how many moves the run has in the `old` and the `new`; and `feeds`, with how many `moves` have another feed, the `old_line` and `new_line` of the first and its feed in the `old` and the `new`. |

## A setup's sheet

```
cargo bedev emit path/to/main.part --sheet
cargo bedev emit path/to/main.part --sheet --out path/to/programs
```

`--sheet` gives each setup's sheet: what is read at the machine before
the setup's program is run. It is printed in the program's place, for
the one setup or the one `--setup` names. With `--out` each sheet is
written beside its program, named as the program is with `.sheet.txt` in
the place of `.nc`, as `main.Top.sheet.txt`, and the programs and sheets
are all written or none is. A sheet is given exactly where its program
is: with a finding neither is, and with `--with-findings` the sheet says
how many were found and in which runs.

A sheet is plain text, in the characters from the space to the tilde,
and holds, in this order:

- what it was written from, as the program's first comments say it: the
  version, and the project's file and the machine's by name and
  fingerprint, so that a sheet and a program can be held against each
  other; how many lines the program has and the unit it is written in,
  which the sheet's lengths are in. It says no date and no folder: the
  same project gives the same sheet, byte for byte;
- the setup: its name, its work offset, where it `sits`, and that this
  is a stand-in where it is exactly `0 0 0`; how the part is turned; the
  direction from a tool's tip toward the spindle in the part's frame,
  with every joint at nothing; and where the setup's program says
  things again (`restate`);
- the blank, in the part's frame: a `Box` by its three sizes and its two
  corners, a `Cylinder` by its diameter, its length, the centre of its
  base and its axis;
- the setup's fixtures, in the setup's frame, each by its name and as
  the blank is said, or that none is stated and so nothing is judged
  against what holds the part;
- each tool the program uses, in the order they are first used: its
  name, its kind, and its `dia`, `flute_len`, `stickout`, `gauge_len`
  and `holder`, each `not stated` where the tool does not state it;
- each run, in the program's order: its number, as the comment where its
  lines begin has it, its kind, what it cuts, its tool, the spindle's
  speed, where it takes each joint that turns, the program's line its
  lines begin at, whether a restart there is whole, and its time: the
  tool change before it, its cutting, its rapid, and their sum; and
  after its cutting how much of it is `in air`, meeting no material as
  `--report` says it, at the run's feeds;
- the program's whole time, as `emit` says it, with what is not known
  and how many moves are not timed;
- what a restart rests on, below;
- where a run is cut with wear compensation, each such run, the
  program's line it begins at and the words that turn the shift on, as
  the program has them: they name the register whose number changes the
  size the run cuts, where the machine's words name one. A program with
  no such run says nothing of it;
- the warnings of the setup's program, and what is not judged: the
  parts above the flutes that a tool does not state;
- how finely checking looked, and what it found.

A time is minutes, seconds and tenths of a second. A time the machine's
file gives no rate for is `not known`, and is never written as nothing.

### Where a program may be begun again

A run's line is the first line the run wrote: the line that takes the
tool clear, where the machine's `stop` lines end with the one its
`ready` lines begin with, then the run's comment, then the `ready`
lines. A restart there is `whole` when the run's lines leave out nothing
that the lines before them said:

- every `ready` line of the machine's file is among them. A setup that
  says `restate=tool` or `restate=never` leaves lines out of a run that
  follows one with the same tool or work offset, and such a run is `not
  whole`: the sheet names the lines it does not say, as they would have
  been written;
- on a machine with a brake, the run lets go of the brake before it
  turns the joint. A run that finds the joint where the run before left
  it says nothing of the brake, and takes it to be as it was left;
- on a machine that feeds in inverse time while the part turns, in a
  program that has such a line, a line that readies the tool says the
  word for a feed in a length a minute. Where none does, a control
  stopped among lines fed in inverse time reads the run's first feed in
  inverse time, and no run of that program is whole.

A run cut with wear compensation turns the shift on in its own lines
and off again before its last, so it is whole like any other: no run
begins or ends with the shift on.

The first run of a program is always whole in the first two. What the
program begins with, the machine's `start` lines and the comments at its
top, is said once and by no run: the sheet says which lines those are.
Whether a control keeps what they said across a stop is the control's.

## The finished part

The finished part is the blank less everything on the tool's side of each
surface. Paths are checked against it. The tool's side of a region is all
that is over it, and nothing over an island of it is. The tool's side of
walls is all that is inside their loop, or all that is outside it, between
their two heights, less what is inside a loop their `less` names and what
is beyond the loop their `within` names; under walls that state a `point`
the cone below their low end, and with walls that state a `chamfer` or a
`round` what it takes off the edge at their high end. The tool's side of
ruled walls is all inside, or all outside, the loop between their two
loops at each height from the low loop's plane to the high loop's.

How far a point is from ruled walls is measured across, in the plane of
the loop at the point's height, and made shorter by the cosine of the most
a ruling leans: never more than the true distance, and short of it by no
more than that share. A gouge into them is found that much shallower at
most. Where two paired arcs turn through different
angles, the loop between them is no arc, and it is measured as the arc
through the two ends of its piece and its middle, as far off as that arc
may be.

## The version

```
version 1
units mm
```

A file may say which version of this format it is written in: `version`
and one whole number, from 1. A file that does not say is of version 1,
so every file written before there was a `version` line reads as it did,
and the fingerprint its programs say is the same.

A file that names a version later than this build reads is refused,
whatever else it holds:

```
line 1: this is written as version 2, and this build reads no later than version 1
```

The `version` line is no statement of the project. A change made to the
file keeps the line where it has one and puts none in where it has none.
A file newly made, by `cargo bedev import` or as the window's new
project, begins with it.

## Old words

When a word of this format is given a new name, the old one is still
read: a file written with it says what it said. `bedev-project` keeps
the old words of a `.part` in one table (`OLD` in `read.rs`), each with
the word that took its place and what it is: the word a line begins
with, the kind word before a bracket of one kind of line, or a field of
one kind of line, of every kind of it or of one, or of one kind only
where the statement names something of a kind. A field the table holds
twice, with two words in its place, is read as both, each with its
value.

The old words are these. A run once said the stock it leaves as `leave`
whatever it cut, and is read so:

| Old | Where | Now |
|---|---|---|
| `leave` | `run Face` | `leave_floor` |
| `leave` | `run Pocket` | `leave_floor` and `leave_wall`, each with its value |
| `leave` | `run Side` whose `walls` are an `Extrude` | `leave_wall` |

Round `Ruled` walls `leave` is no old word: it is the word. So every
file written before reads as it did and plans the same paths.

Whatever says something of the file says it in the new words, a fault
too. A field said under its old name and its new one is given twice. A
pocket's old `leave` is said as its two fields, which stand on the one
number the file holds until a change writes them apart:
`leave=0.3` is written `leave_floor=0.3, leave_wall=0.3`.
Any change made to the file through `bedev-project`, from the window or
by `cargo bedev propose --write`, writes every old word the file holds
as the word that took its place, and no other byte but the change's.
Until then the file keeps the old words as they are written.

## Not read yet

`stock Profile`; the tool `FormTool`; the curve
`Spline`; the surfaces `Revolve`, `Patch` and `Face`.
