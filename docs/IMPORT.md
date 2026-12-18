# Starting a project from a model

```
cargo bedev import path/to/model.step [--up z-] [--solid 2]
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

## What is written

- `units mm`.
- `stock Box(...)`: the box that bounds the model. It is a proposal. The
  blank is its owner's to say.
- A `setup` for each direction the part is cut from.
- Setup by setup, under `# Cut in Top, the part's z+ up.`:
  - for each surface a `frame`, its `curve`s and a `surface`, under a
    comment naming the model's faces it is (`# F27`);
  - for each hole a `frame` and a `curve ... Circle`, under a comment that
    says what the hole is;
  - under `# Edges broken, which no surface here says:`, a comment for
    each chamfer and rounded edge the setup sees.
- Last, under `# Cut in no setup proposed here.`, the surfaces no setup
  faces.

There are no tools and no runs. Those are choices. Each setup's work
offset is the next of `G54`, `G55` and so on, and it sits at `0 0 0`:
both are stand-ins for its owner to change.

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

## Surfaces

A **region** is written for each flat face a setup faces that has nothing
of the part standing over it and a boundary of lines and arcs of circles.
A loop inside the face that the part stands on is an island, written as
a curve of its own and left out with `less=`. A loop inside it that the
part does not stand on, the mouth of a hole or of a pocket, is not: the
space over it is as empty as the space over the face. A face that leans
along none of the part's axes is a region in no setup.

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
says so. Walls it is true of nowhere are listed and not written: a
pocket's with a boss in it that reaches the pocket's mouth, and a boss's
that stands in a pocket. The pocket is still said, by its floor: the
region with its islands left out.

One set of wall faces is written once, in the first setup that sees it.

## Holes

A whole cylinder with the part outside it is a hole, unless it rises from
a flat floor of its own. Pieces of one hole that the part is cut away
across are one hole. A hole is written as a `curve ... Circle` and no
surface: the circle is at its mouth, on a frame that looks out of it, in
the first setup it is open from.

```
# F16: a hole of dia 4, 20 deep along 0 0 -1, through
frame Hole1Frame(origin=0 0 20, normal=0 0 1, u=1 0 0)
curve Hole1 Circle(frame=Hole1Frame, centre=50 20, dia=4)
```

The comment gives its diameter, how far it runs from the highest point of
its wall to the lowest, the direction it goes in along, and `through` when
it is open from both ends or `blind` when it is not.

A whole cylinder that rises from a flat floor of its own, a counterbore
or a flat-bottomed hole, is a round pocket: a region on a circle and the
walls the circle makes.

## Chamfers and rounded edges

No surface is written for a chamfer or a rounded edge. Each is a comment
in the setup that first sees it:

```
# F85: a chamfer of 1 at 45 degrees between `Flat2` and `Walls2`
# F63: an edge rounded by 1 between `Flat1` and F58
# F49: an inside corner rounded by 1 between `Floor1` and F48
```

- A **chamfer** is a cone between two faces, or a flat face that leans
  between two flat faces it meets along lines that run side by side. Its
  size is how far it runs along the tool's axis and its angle how far it
  leans from that axis.
- A **rounded edge** is a cylinder or a torus with the part inside it,
  between the two faces whose edge it rounds. An **inside corner** is one
  with the part outside it, as where a floor meets a wall.
- What it lies between is a surface's name between backticks, or a face's
  id where the face is no surface here.

The flat face beside a chamfer or a rounded edge ends where that begins.
So nothing says the space over the chamfer itself is gone, and a region
drawn by hand out to the wall says it if a run must cut there.

## Frames, loops and names

- A frame's `normal` points out of the material.
- Its `u` is the part's x made square to the normal, or the part's y
  where the normal lies within thirty degrees of x.
- Its `origin` is the point of the plane nearest the part's origin, so a
  plane square to one of the part's axes is drawn in the part's own
  coordinates.
- A loop's corners are vertices of the model. They run counter-clockwise
  seen from the tool, from the corner least along `u`, then along `v`. A
  vertex on a straight side, which turns nothing, is not a corner. An
  `arc` row after a corner says the side that leaves it is an arc. A loop
  that is one whole circle is a `Circle`.
- Lengths are written to a tenth of a micron and directions to nine
  decimals, with no more decimals than a number needs.
- A region with the part rising from an edge of its loop is `Floor1`,
  `Floor2` and so on; any other region is `Flat1`...; walls are
  `Walls1`... and holes `Hole1`... Each is counted in the order it is
  written. A surface's frame and loop have its name with `Frame` and
  `Loop` after it, and its islands its name with `Island1`, `Island2`. A
  hole's circle has the hole's name.

## Not said yet

| Line | The faces |
|---|---|
| `the face is not flat (sphere)` | A face that is not a plane and is no wall, hole, chamfer or rounded edge, with the kind it is. |
| `an edge of its boundary is neither a line nor an arc of a circle (ellipse)` | A flat face with another curve in its boundary. |
| `the part stands over it` | A flat face under the part's own material, as a pocket's wall is under the wall opposite. The space over a region there would take some of the part. |
| `the part stands inside these walls, where the tool would be` | The walls of a pocket with something standing in it up to their top. |
| `the part stands outside these walls between their ends, where the tool would be` | The walls of a boss that has more of the part beside it all the way up. |
| `the part stands inside these walls, where the tool would be, but for 5 to 8 above their low end; that much of them is said` | Walls that are written over part of their height. The same line is written for `outside`. |
| `the part stands over both ends of these walls` | Walls that no setup along their direction sees from an end: a groove in the part's side. |
| `these walls go round no loop` | Faces a setup reaches as walls that are in no closed loop of walls: a pocket's sides where a rounded edge lies between them and its floor, or a part's sides that a chamfer cuts across. |
| `no setup proposed here reaches it` | A flat face that looks along one of the part's axes, with nothing over it, that no setup faces. |
| `its boundary encloses no area` | A flat face whose corners lie in a line. |
