#!/usr/bin/env python3
"""Generate sidecar/fixtures/footed_bosses.step — two bosses on one
pocket floor, every wall rounded at its foot.

The floor meets the pocket's walls and the walls of both bosses in rounds
of one radius, so each boss stands inside the pocket's loop beside the
other.

  block    60 x 40 x 20, corner at the origin
  pocket   x 5..55, y 5..35, 8 deep from the top, its corners rounded
           to 5
  round    diameter 10 about x=18, y=20, 5 high
  oblong   x 35..45, y 13..27, its corners rounded to 2, 5 high
  foot     radius 1.5 round the pocket and round both bosses

Expected faces: block 6 + pocket 9 (floor, four walls, four corners) +
its foot 8 + round 2 (wall, top) and its foot 1 + oblong 9 (four walls,
four corners, top) and its foot 8 = 43.

Run from the repo root:

  sidecar/.venv/Scripts/python.exe sidecar/fixtures/make_footed_bosses.py
"""

import sys
from pathlib import Path

import cadquery as cq

EXPECTED_FACES = 43
OUT = Path(__file__).resolve().parent / "footed_bosses.step"


def build():
    block = cq.Workplane("XY").box(60, 40, 20, centered=False)
    floor = cq.selectors.BoxSelector((-10, -10, 11.9), (70, 50, 12.1))
    round_boss = cq.Workplane("XY", origin=(18, 20, 10)).circle(5).extrude(7)
    oblong = (cq.Workplane("XY", origin=(40, 20, 10)).rect(10, 14).extrude(7)
              .edges("|Z").fillet(2))
    pocket = (cq.Workplane("XY", origin=(5, 5, 12)).box(50, 30, 10, centered=False)
              .edges("|Z").fillet(5).cut(round_boss).cut(oblong))
    pocket = pocket.edges(floor).fillet(1.5)
    return block.cut(pocket)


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
