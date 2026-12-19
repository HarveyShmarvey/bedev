#!/usr/bin/env python3
"""Generate sidecar/fixtures/sloped_rim.step — rounded edges that stop at a
slope.

The top's edges and the rim of a pocket that runs out through the slope are
rounded, all but the edge the slope has taken. Along that one a round would
take nothing, so the walls under both can state the round all the way.

  block   60 x 40 x 20, corner at the origin
  slope   45 degrees, 10 across and down, on the top edge at x=0
  pocket  x 0..40, y 10..30, 6 deep from the top, its corners at x=40
          rounded to 5
  rounds  radius 1 on the top's other three edges and on the pocket's rim

Expected faces: block 6 + slope 1 + pocket 6 (floor, three walls, two
corners) + rounds 8 (three outside, five on the rim) = 21.

Run from the repo root:

  sidecar/.venv/Scripts/python.exe sidecar/fixtures/make_sloped_rim.py
"""

import sys
from pathlib import Path

import cadquery as cq

EXPECTED_FACES = 21
OUT = Path(__file__).resolve().parent / "sloped_rim.step"


def build():
    block = cq.Workplane("XY").box(60, 40, 20, centered=False)
    block = block.edges("|Y and <X and >Z").chamfer(10)
    pocket = (cq.Workplane("XY", origin=(-1, 10, 14)).box(41, 20, 10, centered=False)
              .edges("|Z and >X").fillet(5))
    part = block.cut(pocket)
    rim = [e for e in part.faces(">Z").edges().vals()
           if not (e.geomType() == "LINE" and abs(e.Center().x - 10.0) < 1e-6)]
    return part.newObject(rim).fillet(1)


def main():
    solid = build()
    n = len(solid.val().Faces())
    if n != EXPECTED_FACES:
        sys.exit(f"error: fixture has {n} faces, expected {EXPECTED_FACES} — "
                 "the geometry (or the kernel's face merging) changed")
    OUT.parent.mkdir(parents=True, exist_ok=True)
    cq.exporters.export(solid, str(OUT))
    print(f"wrote {OUT} ({n} faces)")


if __name__ == "__main__":
    main()
