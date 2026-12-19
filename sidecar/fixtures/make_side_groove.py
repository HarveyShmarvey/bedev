#!/usr/bin/env python3
"""Generate sidecar/fixtures/side_groove.step — a block with a groove round
three of its sides and a pocket that runs out through the fourth.

Nothing that comes down from above or up from below reaches the groove's
walls: the part stands over both of their ends. The groove runs out through
the x=0 face at both ends, so its walls make a loop only when they are
closed along that face. The pocket's walls do as well, from above.

  block   60 x 40 x 30, corner at the origin
  groove  z 10..16, 5 deep in the y=0, x=60 and y=40 faces, the corners of
          its walls rounded to 6
  pocket  x 0..20, y 12..28, 8 deep from the top, the corners of its walls
          at x=20 rounded to 4

Expected faces: block 6 + 3 for the sides the groove cuts in
two + groove 7 (two flats, three walls, two corners) + pocket 6 (floor,
three walls, two corners) = 22.

Run from the repo root:

  sidecar/.venv/Scripts/python.exe sidecar/fixtures/make_side_groove.py
"""

import sys
from pathlib import Path

import cadquery as cq

EXPECTED_FACES = 22
OUT = Path(__file__).resolve().parent / "side_groove.step"


def build():
    block = cq.Workplane("XY").box(60, 40, 30, centered=False)
    kept = (cq.Workplane("XY", origin=(0, 5, 10)).box(55, 30, 6, centered=False)
            .edges("|Z and >X").fillet(6))
    ring = cq.Workplane("XY", origin=(0, 0, 10)).box(60, 40, 6, centered=False).cut(kept)
    pocket = (cq.Workplane("XY", origin=(0, 12, 22)).box(20, 16, 8, centered=False)
              .edges("|Z and >X").fillet(4))
    return block.cut(ring).cut(pocket)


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
