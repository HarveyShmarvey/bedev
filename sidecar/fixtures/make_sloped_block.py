#!/usr/bin/env python3
"""Generate sidecar/fixtures/sloped_block.step — a block with a slope across
one edge and another off a corner, and a chamfer under it.

The whole block lies behind the plane of either slope, so each is cut by a
tool that stands square to it, whatever the blank is. The slot down the first
cuts it in two faces of one plane, and the pocket in it is cut the same way.
The chamfer is one more plane the whole block lies behind, and a chamfer
mill's.

  block    80 x 50 x 30, corner at the origin
  slope    45 degrees across the top edge at x=80, 14 along x and 14 along z
  slot     down the slope, y 30..38, 3 deep square to it
  pocket   in the middle of the slope's width, 10 long and y 10..22, 4 deep
  corner   off the top corner at x=0, y=0: 12 along x, 9 along y, 6 along z
  chamfer  1 at 45 degrees along the bottom edge at y=50

Expected faces: block 6 + slope 2 (the slot cuts it in two) + slot 3 +
pocket 5 + corner 1 + chamfer 1 = 18.

Run from the repo root:

  sidecar/.venv/Scripts/python.exe sidecar/fixtures/make_sloped_block.py
"""

import sys
from pathlib import Path

import cadquery as cq

EXPECTED_FACES = 18
OUT = Path(__file__).resolve().parent / "sloped_block.step"


def beyond(origin, across, normal, length, width):
    """The space beyond a plane: a box `length` by `width` on it, about the
    point `origin`, that runs 60 along the plane's normal."""
    plane = cq.Plane(origin=origin, xDir=across, normal=normal)
    return cq.Workplane(plane).rect(length, width).extrude(60)


def build():
    block = cq.Workplane("XY").box(80, 50, 30, centered=False)
    down = (1, 0, -1)

    def under(y, deep):
        """The point midway down the slope at `y`, and `deep` under it."""
        return (73 - deep * 0.5 ** 0.5, y, 23 - deep * 0.5 ** 0.5)

    slope = beyond(under(25, 0), down, (1, 0, 1), 80, 80)
    slot = beyond(under(34, 3), down, (1, 0, 1), 80, 8)
    pocket = beyond(under(16, 4), down, (1, 0, 1), 10, 12)
    # Through (12, 0, 30), (0, 9, 30) and (0, 0, 24).
    corner = beyond((12, 0, 30), (-12, 9, 0), (-1 / 12, -1 / 9, 1 / 6), 80, 80)
    chamfer = beyond((40, 49.5, 0.5), (1, 0, 0), (0, 1, -1), 100, 10)
    return block.cut(slope).cut(slot).cut(pocket).cut(corner).cut(chamfer)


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
