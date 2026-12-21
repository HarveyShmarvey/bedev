#!/usr/bin/env python3
"""Generate sidecar/fixtures/disc_ribs.step — the owner's ribbed disc: four
things stand on one floor, and no one loop goes round them all.

  disc      r 60, 0..20: the floor at z=20, its edge the disc's own
  rim pads  two, each the ring r 48..60 between lines 20 degrees either
            side of y+ and of y-, 20..30: the disc's side goes on up as
            their outer walls, so they cut into the floor's outer loop
  L bosses  two, mirrored about x, each an L of 32.5 x 12 and 15 x 40 at
            x 5.5..38 and y -20..20, 20..30: islands of the floor, 11 apart

The space over the floor between 20 and 30 holds nothing but the four, so
each stands in what is gone around the others: the bosses within the
floor's loop and the pads in a loop past the blank.

Expected faces: disc 3 (bottom, side, floor) + pads 2 x 4 (top, two
radial walls, inner wall) + bosses 2 x 7 (top, six walls) = 25.

Run from the repo root:

  sidecar/.venv/Scripts/python.exe sidecar/fixtures/make_disc_ribs.py
"""

import math
import sys
from pathlib import Path

import cadquery as cq

EXPECTED_FACES = 25
OUT = Path(__file__).resolve().parent / "disc_ribs.step"


def pad(sign):
    a = math.radians(20)
    pts = [(0, 0), (-100 * math.sin(a), sign * 100 * math.cos(a)),
           (100 * math.sin(a), sign * 100 * math.cos(a))]
    ring = cq.Workplane("XY", origin=(0, 0, 20)).circle(60).circle(48).extrude(10)
    return ring.intersect(cq.Workplane("XY", origin=(0, 0, 20)).polyline(pts).close().extrude(10))


def boss(pts):
    return cq.Workplane("XY", origin=(0, 0, 20)).polyline(pts).close().extrude(10)


def build():
    west = [(-38, -20), (-38, -8), (-20.5, -8), (-20.5, 20), (-5.5, 20), (-5.5, -20)]
    east = [(-x, y) for x, y in west]
    solid = cq.Workplane("XY").circle(60).extrude(20)
    for part in (pad(1), pad(-1), boss(west), boss(east)):
        solid = solid.union(part)
    return solid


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
