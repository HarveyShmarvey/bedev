# Starting a project from a model

```
cargo bedev import path/to/model.step [--up z-] [--solid 2]
```

runs the sidecar on a STEP file and prints the statements of a `.part`
file that say the model's surfaces. `docs/PART.md` says what each
statement means. What the text cannot yet say is listed on the error
stream, a line for each, beginning `not said:`. Nothing is left out
without a line and nothing is approximated.

The sidecar has to be installed (`sidecar/README.md`).

## How the model sits

The model is taken to stand in the setup's frame: its x, y and z are the
setup's. `--up` says which of the model's axes points along the setup's z
when that is not its own z, and the model is turned before anything is
read. `--solid` says which solid is the part in a file with several.

## What is written

- `units mm`.
- `stock Box(...)`: the box that bounds the model. It is a proposal. The
  blank is its owner's to say.
- For each surface a `frame`, a `curve ... Loop` and a `surface`, under a
  comment naming the model's faces it is (`# F27`).

There are no tools, setups or runs. Those are choices.

A **region** is written for each flat face that has one straight-sided
loop and nothing of the part standing over it.

**Walls** (`Extrude`) are written for a loop whose every edge has a flat
face square to it that is exactly the rectangle the edge sweeps, all over
one height: round a pocket with the tool `inside`, round a boss or the
part's outline with the tool `outside`. The frame is at the walls' low
end, so `low` is 0 and `high` their height. One set of wall faces is
written once. Where faces with different normals make the same walls, the
frame's normal is the one that points most along the setup's z.

## Frames, loops and names

- A frame's `normal` points out of the material.
- Its `u` is the setup's x made square to the normal, or the setup's y
  where the normal lies within thirty degrees of x.
- Its `origin` is the point of the plane nearest the setup's origin, so a
  plane square to a setup axis is drawn in the setup's own coordinates.
- A loop's corners are vertices of the model. They run counter-clockwise
  seen from the tool, from the corner least along `u`, then along `v`. A
  vertex on a straight side, which turns nothing, is not a corner.
- Lengths are written to a millionth of a millimetre and directions to
  nine decimals, with no more decimals than a number needs.
- A region whose every edge has a wall rising from it is `Floor1`,
  `Floor2` and so on; any other region is `Flat1`...; walls are `Walls1`...
  Each is counted in the order of the model's faces. A surface's frame and
  loop have its name with `Frame` and `Loop` after it.

## Not said yet

| Line | The faces |
|---|---|
| `the face is not flat (cylinder)` | A face that is not a plane, with the kind it is. |
| `an edge of its boundary is not straight (circle)` | A flat face with an arc or another curve in its boundary. Loops have straight sides only. |
| `it has 2 loops inside its boundary` | A flat face with holes in it or things standing on it. The import does not write a region's islands yet. |
| `the part stands over it` | A flat face under the part's own material, as a pocket's wall is under the wall opposite. The space over a region there would take some of the part. A face that is in walls that are written is not listed. |
| `the part stands inside these walls, where the tool would be` | The walls of a pocket with something standing in it. |
| `the part stands outside these walls between their ends, where the tool would be` | The walls of a boss that has more of the part beside it at its own height. |
| `its boundary encloses no area` | A flat face whose corners lie in a line. |
