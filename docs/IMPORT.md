# Starting a project from a model

```
cargo bedev import path/to/model.step [--up z-] [--solid 2] [--allowance 2]
```

runs the sidecar on a STEP file and prints the statements of a `.part`
file that say the model's surfaces and the setups they are cut in.
`docs/PART.md` says what each statement means. What the text cannot yet
say is listed on the error stream, a line for each, beginning `not said:`.
Nothing is left out without a line and nothing is approximated.

The sidecar has to be installed (`sidecar/README.md`).

## How the model sits

The model is taken to stand in the part's frame: its x, y and z are the
part's. `--up` says which of the model's axes is the part's z when that is
not its own z, and the model is turned before anything is read. The
part's z is up in the first setup. `--solid` says which solid is the part
in a file with several.

## The blank

`--allowance` says how far the blank stands past the box that bounds the
model, in millimetres. `2` is 2 past each of its six sides. A side may
have its own after it, with commas between: `top=`, `bottom=`, `x-=`,
`x+=`, `y-=` and `y+=`, named in the part's frame, as in
`2,bottom=5,x+=10`. Without the first number a side that is not named has
none. The words are those of the sidecar's own `--allowance`
(`sidecar/CONTRACT.md`), read alike. The sidecar is not told of this one,
and reads the model alike whatever the blank is.

The `stock` is then that much larger, and for each side the blank stands
past there is a region that says what stands past it is gone:

```
# The model's z+ side with F4 in it, out past the blank
frame Outer1Frame(origin=0 0 30, normal=0 0 1, u=1 0 0)
curve Outer1Loop Loop(frame=Outer1Frame
    -3 -3
    83 -3
    83 53
    -3 53
)
surface Outer1 Region(loop=Outer1Loop)
```

Its plane is the side of the model's box, and its loop is drawn 1 past the
blank all round. The whole model lies behind that plane, so the region
takes none of it, and the finished part is what it is without an
allowance. The model's faces that lie in the side are said by it and by no
region of their own.

It is cut in the setup that faces the side. No setup is proposed for it
alone. Where none faces it, it is under `# Cut in no setup proposed here.`,
and the comment names walls that stand in the side and the setup they are
cut in, when there are some:

```
# The model's x- side with F1 in it, out past the blank: `Walls1`, cut in Top, stand in it
```

## What is written

- `version 1`, the first line, and `units mm`.
- `stock Box(...)`: the box that bounds the model, with the allowance past
  it. It is a proposal. The blank is its owner's to say.
- A `setup` for each direction the part is cut from.
- Setup by setup, under `# Cut in Top, the part's z+ up.`:
  - for each surface a `frame`, its `curve`s and a `surface`, under a
    comment naming the model's faces it is (`# F27`);
  - for each hole a `frame` and a `curve ... Circle`, under a comment that
    says what the hole is, and its walls where they can be said;
  - a comment naming the holes one `run Drill` can take together;
  - under `# Edges broken, which no surface here says:`, a comment for
    each chamfer and rounded edge the setup sees that no walls state.
- Last, under `# Cut in no setup proposed here.`, the surfaces no setup
  faces, and walls that lean.

There are no tools and no runs. Those are choices. Each setup's work
offset is the next of `G54`, `G55` and so on, and it sits at `0 0 0`:
both are stand-ins for its owner to change. A setup after the sixth has
`G59` too.

## Setups

The first setup is `Top`, with the part's z up. Another is written for
each other direction along the part's axes that something asks for, the
direction that the most ask for first: `Back` for the part's z down, and
`Side1`, `Side2` and so on for the rest. Its `x=` and `z=` turn the part
a quarter or a half turn, about the part's x where that brings the
direction up and about its y where it does not.

What asks for a setup is a flat face that looks along the direction with
nothing of the part over it, or a hole that is open from it, that no
setup written already reaches. A setup reaches a flat face it faces, and
one that stands along its direction and lies open from it, as the side of
a block does from the top. Two kinds of flat face ask for nothing:

- one that lies in a side of the box that bounds the model, which a blank
  may have already. When no setup reaches it, it is a region under
  `# Cut in no setup proposed here.`;
- one in a chain of walls that go round a round one with the part over
  both their ends, as the walls of a groove in the part's side are.

After those comes a setup for each slope, `Tilt1`, `Tilt2` and so on: the
slope's normal is up, and what of the part's x is square to that points
along the machine's x. For a slope that runs along the part's y or its x
that is a turn about that axis alone.

```
setup Tilt1(offset=G55, sits=0 0 0, x=0.707106781 0 0.707106781, z=-0.707106781 0 0.707106781)
```

## Slopes

A flat face that leans along none of the part's axes is a **slope** when
all of this holds:

- the whole model lies behind its plane;
- no walls cut in a setup are it or state it as their break;
- it is wider than 5. The width of a face that leans between two others,
  as a chamfer does, is how far it is across from the one to the other.
  The width of any other is between the two points of its boundary
  farthest apart.

A slope is a region whose loop is drawn past the blank, as the sides of a
larger blank are, with or without an allowance. So all that stands over
its plane is gone, whatever the blank is. Faces in one plane are one
slope.

```
# F9 F10, out past the blank
surface Slope1 Region(loop=Slope1Loop)
```

Where a slope meets a face square to it in a round, and the whole model
lies behind that face's plane, as it does behind a side of the model's
box, walls in the slope's setup state the round:

```
# F44 F47, the slope's edges at F58 F60 rounded, the loop out past the blank elsewhere
frame Walls12Frame(origin=-24.5429 0 24.5429, normal=-0.707106435 0 0.707107128, u=0.707107128 0 0.707106435)
curve Walls12Loop Loop(frame=Walls12Frame
    -16.0815 -35
    19.617 -35
    19.617 35
    -16.0815 35
)
surface Walls12 Extrude(loop=Walls12Loop, low=0, high=1, side=outside, round=1)
```

They are as high as the round, with the slope's plane at their high end
and the tool outside them. Their loop is drawn in the plane of each face
the slope's edge is rounded at, and past the blank on its other sides, by
the round's radius farther than a slope's loop is. So all that is outside
it between the walls' two heights is outside the part or the blank, and
the round goes the whole length of each edge, which takes none of the
part beyond the model's own round when the sidecar says the round runs
out (`sidecar/CONTRACT.md`). Where it does not, or the rounds at a slope
differ in radius at one face, the round is a comment, as below. Rounds of
two radii are two sets of walls. A `run Edge` with a `CornerRounder` in
the slope's setup cuts them.

A face that is no slope for its width alone is listed as a chamfer, where
it is one. A region that looks the way a slope does, and walls that end at
the slope, as those of a pocket in it, are cut in the slope's setup.

## Surfaces

A **region** is written for each flat face a setup faces that has nothing
of the part standing over it and a boundary of lines and arcs of circles.
A loop inside the face that the part stands on is an island, written as
a curve of its own and left out with `less=`. So is the mouth of a
pocket that something rises through, higher than the face. Any other
loop inside it that the part does not stand on, the mouth of a hole or
of a pocket, is not: the space over it is as empty as the space over the
face. A face that leans along none of the part's axes, and is neither a
slope nor a chamfer, is a region in no setup, unless it looks the way a
slope does or walls cut in a setup say it.

A flat face whose edges are broken ends where the chamfer or the round
begins. Its region is drawn past them, out to the walls beyond, where
the part stands over none of what that adds, under a comment that says
so:

```
# F1, out to the walls beyond its broken edges
```

A floor that runs out through a slope ends at the slope in the model, with
nothing of the part beyond that edge. While the slope is not yet cut the
blank stands there, and an edge drawn at the slope would be a wall the
tool stays inside of. So the edge is drawn out past the blank, under a
comment that names the slope's faces. The part stands nowhere over what
that adds, since all of it lies behind the slope's plane:

```
# F12, out past the blank through F2
```

An edge of a floor with straight sides that never turns inward is then
open, as `docs/PART.md` says. In a floor with an arc or an island no edge
is, and the tool leaves its own radius in the corners at the drawn edge:
past the blank, or in what the slope's own setup cuts away, unless the
tool's radius is more than the distance from the model's edge to the drawn
one.

**Walls** (`Extrude`) are written for a loop of a flat face when every
edge of the loop is a line or an arc and the face across each is flat and
square to the face, or a cylinder about a line along its normal: round a
pocket with the tool `inside`, round a boss or the part's outline with
the tool `outside`. A setup must look along them and see every one of
them from its end. The frame is at the walls' low end as that setup sees
them and looks the way it does, so the tool that cuts them stands along
the frame's normal.

`side=inside` says everything inside the loop between `low` and `high` is
gone, and `side=outside` everything outside it. So walls are written over
as much of their height as that is true of: all of it (`low=0`), or the
part of it above whatever stands on the tool's side, with a line that
says so.

Walls with something standing inside them are written whole, with the
loop of each thing that stands in them drawn in their own frame and left
out with `less=`: a pocket's with a boss in it. Walls that stand inside
such walls are written with that loop as `within=`, as high as the space
between the two loops is empty: a boss's in a pocket. A boss that rises
out of its pocket is written twice, above the pocket as walls of their
own and inside it `within` the pocket's loop.

```
surface Walls2 Extrude(loop=Walls2Loop, less=Walls2Island1, low=0, high=8, side=inside)
surface Walls3 Extrude(loop=Walls3Loop, low=8, high=12, side=outside)
surface Walls4 Extrude(loop=Walls4Loop, within=Walls4Within, low=0, high=8, side=outside)
```

`within=` says one loop. Bosses on one floor or in one pocket are each
written `within=` the floor's or the pocket's loop and with the others
`less=`, when nothing else stands between that loop and theirs.

Walls with the tool outside them that stand in no loop, with other walls
with the tool outside them beside them all the way between their two
heights and nothing else outside all of them, as the ribs on a disc's
top are, are written `within=` a loop drawn past the blank, and with the
others `less=`. The loop is a rectangle in the walls' plane, past the
blank as far again as the blank is across, so a tool that fits over the
blank fits between it and anything on the blank. All that is beyond it is
outside the blank. The comment over them says so:

```
# F5 F10 F3 F1, standing in a loop out past the blank
surface Walls3 Extrude(loop=Walls3Loop, less=Walls3Island1 Walls3Island2 Walls3Island3, within=Walls3Within, low=0, high=10, side=outside)
```

One set of wall faces is written once in the first setup that sees it,
or once for each of those two stretches of it.

### Walls with a broken edge

A chamfer or a round between the high end of walls and the flat face
above them is those walls' break. The walls are written with it, as
`chamfer=` or `round=`, with `high` where the walls would meet the face
if the edge were sharp, and the comment over them names the break's
faces with the walls':

```
# F31 F32
surface Walls3 Extrude(loop=Walls3Loop, low=8, high=12, side=outside, chamfer=1)
```

The walls state the break when all of this holds; when it does not, the
walls are written without it and the break stays a comment, which ends
with the reason:

| The comment ends | When |
|---|---|
| `` the edge of `Walls2` is not broken alike all the way round `` | Some of the walls' edge is sharp, or broken to another size or another way, where the same break would take some of the part. Where it would take none, as along an edge a slope has taken, the walls state the break all the way round. |
| `` `Walls2` can state no chamfer but one at 45 degrees `` | The chamfer goes farther down than across, or the other way. |
| `` `Walls2` have a corner that points away from the tool, which a break they state would go round `` | The loop has a sharp corner the model's break meets in a line at, where the text's would go round. |
| `` it is at the low end of `Walls2` `` | The break is where the walls end farthest from the tool. |
| `` `Walls2` are not said as far as it `` | The walls are written over a part of their height that stops short of the break. |

### Walls with a round at their foot

Where a floor meets its walls in a round of one radius all the way along a
loop of the floor, the walls state it as `foot_round=`. They then run from
the floor's plane, and the floor's loop and theirs are both drawn where
the two would meet without the round. An island in a floor is a loop of
its own and states its own round:

```
# F9, out to the walls beyond the rounds at their foot
surface Floor1 Region(loop=Floor1Loop, less=Floor1Island1)

# F47 F48 F30 F31
surface Walls4 Extrude(loop=Walls4Loop, within=Walls4Within, low=0, high=9, side=outside, foot_round=1.5)
```

Where two or more things stand on one floor, the walls of each stand
`within=` the floor's loop and leave the others out with `less=`, each
drawn where the floor's island is:

```
surface Floor1 Region(loop=Floor1Loop, less=Floor1Island1 Floor1Island2)

# F33 F24
surface Walls3 Extrude(loop=Walls3Loop, less=Walls3Island1, within=Walls3Within, low=0, high=5, side=outside, foot_round=1.5)
```

The edge the floor runs out through, where a slope or the part's side has
taken the wall, has no round and keeps none away: both loops are drawn out
past the blank there. Where any other edge of the loop has no round or
another radius, the floor and the walls are written as the model's own
faces end, with each round a comment, `an inside corner rounded by 1`. So
they are where:

- two rounds meet in a sharp line at a corner that points at the floor,
  which a round in the text would go round;
- the edge at the walls' high end is broken in a way they could state
  without the round and cannot with it.

Walls a face's loop comes back to, as the part's side is where a pocket
runs out through it, close the loop of the walls on either side of them.
The comment says so: `# F48 F69 F84 F74 F52, their loop closed along F21`.

Walls with the part over both of their ends, as a groove in the part's
sides has, are written too, so that the finished part is without the
groove, and the comment ends `with the part over both of their ends: no
tool comes down to them`. A `Side` run with a `TSlotCutter` comes to them
from beside the stock, as `docs/PART.md` says.

### Walls that lean

Faces that go round between a loop of one flat face and a loop of
another in a plane parallel to it, each face from an edge of the one
loop to an edge of the other, are walls that lean when they are not all
square to the two planes. They are written as `Ruled` walls
(`docs/PART.md`) between the two loops when, to within the sidecar's
tolerance of 0.01 (`sidecar/CONTRACT.md`), each face's two edges are a
line, or an arc that turns the same way, and the faces lie on the walls
ruled between the loops those edges make:

```
# F4 F7 F9 F10 F8 F6 F3 F1, ruled from F2 to F5, to within 0.0031: they lean, and no setup proposed here turns the tool along their rulings
frame Walls1LowFrame(origin=0 0 0, normal=0 0 1, u=1 0 0)
frame Walls1HighFrame(origin=0 0 30, normal=0 0 1, u=1 0 0)
curve Walls1Low Loop(frame=Walls1LowFrame
    -12.5 -8.5024
    arc -8.5033 -8.5033 ccw
    -8.5024 -12.5
    ...
)
curve Walls1High Loop(frame=Walls1HighFrame
    -11.4524 -7.4548
    arc -7.4556 -7.4556 ccw
    -7.4548 -11.4524
    ...
)
surface Walls1 Ruled(low=Walls1Low, high=Walls1High, side=outside)
```

- A model often has the rounded corners of such walls as splines or
  ellipses a few microns off the arcs they stand for. An edge that is no
  line or circle is drawn as the arc
  through its two ends whose circle it lies nearest. The comment says
  how far the faces lie from the walls that are written, unless that is
  nothing to a tenth of a micron.
- The rounded corners are arcs of the loops, so no comment says them.
- The low loop is the one the walls rise from along the part's z, or
  failing that its y or its x. Both frames look the way they rise. The
  low loop runs counter-clockwise from its least corner, as every loop
  does, and the high loop the same way round from the corner paired with
  that one.
- They are cut in no setup proposed here: they lean, and a tool cuts
  them laid along their rulings, with an axis that turns it.
- Where the part stands on the tool's side of them between the two
  planes, they are not written, and their faces are read as they would be
  without them.

Faces that lean between two flat loops and are ruled walls only farther
off than the tolerance are not said, and the line says how near they
are.

## Holes

A whole cylinder with the part outside it is a hole, unless it rises from
a flat floor of its own. Pieces of one hole that the part is cut away
across are one hole. A hole is written as a `curve ... Circle`: the
circle is at its mouth, on a frame that looks out of it, in the first
setup it is open from.

A model's file says nothing of threads, so no circle is written with
`thread=`: a hole that is tapped is written as the hole it is drilled
as, where the model has it so, and its thread is the user's to state.

```
# F16: a hole of dia 4, 20 deep along 0 0 -1, through
frame Hole1Frame(origin=0 0 20, normal=0 0 1, u=1 0 0)
curve Hole1 Circle(frame=Hole1Frame, centre=50 20, dia=4)
surface Hole1Walls Extrude(loop=Hole1, low=-20, high=0, side=inside)
```

The comment gives its diameter, how far it runs from the highest point of
its wall to the lowest, the direction it goes in along, and `through` when
it is open from both ends or `blind` when it is not.

Its walls are written, named for it, when the hole lies along one of the
part's axes and goes through, or ends in a cone on its axis: the point a
drill leaves. They run from the mouth down to where the hole's full
diameter ends. A hole that ends in a point states it, the angle between
the cone's sides, and its comment does too:

```
# F6 F20: a hole of dia 3, 6 deep along 0 0 -1, blind, to a point of 118 degrees
surface Hole1Walls Extrude(loop=Hole1, low=-6, high=0, side=inside, point=118)
```

A hole that goes through, with the edge of its mouth broken, states the
break as other walls do, and its circle is then in the plane of the face
the break runs up to. A break at its far end stays a comment. A hole
that is neither through nor pointed has no walls written.

Holes of one diameter in one setup, all through or all as deep as each
other, are named in one more comment, in the words a run takes them
with:

```
# Hole1 Hole2: holes of dia 4, through, the deepest 20 deep, that one `run Drill` takes with `holes=Hole1 Hole2`
```

A whole cylinder that rises from a flat floor of its own, a counterbore
or a flat-bottomed hole, is a round pocket: a region on a circle and the
walls the circle makes.

## Chamfers and rounded edges

No surface is written for a chamfer or a rounded edge. One at the high
end of walls, and a round at their foot, is stated by the walls, as above,
and so is the round of a slope's edge, as under Slopes. Each other is a comment
in the setup that first sees it:

```
# F85: a chamfer of 1 at 45 degrees between `Flat2` and `Walls2`
# F63: an edge rounded by 1 between `Flat1` and F58
# F49: an inside corner rounded by 1 between `Floor1` and F48
```

- A **chamfer** is a cone between two faces, or a flat face that is no
  slope and leans between two flat faces it meets along lines that run
  side by side. Its
  size is how far it runs along the tool's axis and its angle how far it
  leans from that axis.
- A **rounded edge** is a cylinder or a torus with the part inside it,
  between the two faces whose edge it rounds. An **inside corner** is one
  with the part outside it, as where a floor meets a wall that does not
  state the round.
- What it lies between is a surface's name between backticks, or a face's
  id where the face is no surface here.

The flat face beside a chamfer or a rounded edge ends where that begins.
Where its region is not drawn out to the walls beyond, nothing says the
space over the chamfer itself is gone, and a region drawn by hand out to
the wall says it if a run must cut there.

## Frames, loops and names

- A frame's `normal` points out of the material.
- Its `u` is the part's x made square to the normal, or the part's y
  where the normal lies within thirty degrees of x.
- Its `origin` is the point of the plane nearest the part's origin, so a
  plane square to one of the part's axes is drawn in the part's own
  coordinates.
- A loop's corners are vertices of the model, or where its faces would
  meet without the breaks and rounds between them. They run counter-clockwise
  seen from the tool, from the corner least along `u`, then along `v`. A
  vertex on a straight side, which turns nothing, is not a corner. An
  `arc` row after a corner says the side that leaves it is an arc. A loop
  that is one whole circle is a `Circle`.
- Lengths are written to a tenth of a micron and directions to nine
  decimals, with no more decimals than a number needs.
- A region with the part rising from an edge of its loop is `Floor1`,
  `Floor2` and so on; a side the blank stands past is `Outer1`... and a
  slope `Slope1`...; any other region is `Flat1`...; walls are
  `Walls1`... and holes `Hole1`... Each is counted in the order it is
  written. A surface's frame and loop have its name with `Frame` and
  `Loop` after it, its islands its name with `Island1`, `Island2`, and
  the loop walls stand in their name with `Within`. Walls that lean
  have two loops, their name with `Low` and `High` after it, each in a
  frame of its own, the loop's name with `Frame` after it. A hole's
  circle has the hole's name, and its walls that name with `Walls`.

## Not said yet

| Line | The faces |
|---|---|
| `the face is not flat (sphere)` | A face that is not a plane and is no wall, hole, chamfer or rounded edge, with the kind it is. |
| `an edge of its boundary is neither a line nor an arc of a circle (ellipse)` | A flat face with another curve in its boundary. |
| `the part stands over it` | A flat face under the part's own material, as a pocket's wall is under the wall opposite. The space over a region there would take some of the part. |
| `the part stands inside these walls, where the tool would be` | Walls with something inside them up to their top that is no loop they can leave out. |
| `the part stands outside these walls between their ends, where the tool would be` | The walls of a boss that has more of the part beside it all the way up that no walls with the tool outside them say, as a cap that stands over its neck is, and no one loop round it that the space inside is empty up to. |
| `the part stands inside these walls, where the tool would be, but for 5 to 8 above their low end; that much of them is said` | Walls that are written over part of their height. The same line is written for `outside`. |
| `the part stands over both ends of these walls, which go round no loop` | Walls that no setup along their direction sees from an end, whose two ends come out at no one flat side of the part. |
| `these walls go round no loop` | Faces a setup reaches as walls that are in no closed loop of walls, at a flat face or beyond the broken edges of one. |
| `no setup proposed here reaches it` | A flat face that looks along one of the part's axes, with nothing over it, that no setup faces. |
| `its boundary encloses no area` | A flat face whose corners lie in a line. |
| `these faces lean between two flat loops, and their edges are lines and arcs only to within 0.05, more than 0.01` | Walls that lean, an edge of which is neither a line nor an arc to within the tolerance, or one of whose faces has a line for one edge and an arc for the other. |
| `these faces lean between two flat loops, and are walls ruled between them only to within 0.0213, more than 0.01` | Walls that lean, whose faces lie farther than the tolerance from the walls ruled between their two loops. |
