#!/usr/bin/env python3
"""Generate sidecar/fixtures/broken_edges.step — the fixture of edges
broken at the high end of walls.

One block cut from its top, with a chamfer or a round on every edge a
tool breaks from there.

  block  60 x 40 x 20 mm, corner at the origin, top at z=20, the four
         edges of its top chamfered by 1
  pocket 32 x 24, x 8..40, y 8..32, corners rounded by 4, floor z=12,
         the edge of its mouth rounded by 1
  boss   dia 10 at (24, 20), standing 12 on the pocket's floor to z=24,
         its top edge chamfered by 1
  hole   dia 4 at (50, 20), through
  hole   dia 3 at (50, 8), 6 deep from the top, drilled: under it the
         cone of a point of 118 degrees

The block's top is one face inside the chamfers, with the pocket's mouth
inside it, inside the round. The boss stands in the pocket and rises
above the block's top.

Expected faces: block 6 + its chamfers 4 + pocket floor 1 + pocket walls
8 + mouth rounds 8 + boss wall 1 + boss chamfer 1 + boss top 1 + through
hole 1 + drilled hole wall 1 + its cone 1 = 33.

Run from the repo root:

  sidecar/.venv/bin/python sidecar/fixtures/make_broken_edges.py
"""

import math
import sys
from pathlib import Path

import cadquery as cq

EXPECTED_FACES = 33
OUT = Path(__file__).resolve().parent / "broken_edges.step"


def build():
    block = cq.Workplane("XY").box(60, 40, 20, centered=False).faces(">Z").edges().chamfer(1)
    pocket = (cq.Workplane("XY", origin=(24, 20, 20))
              .rect(32, 24).extrude(-8).edges("|Z").fillet(4))
    part = block.cut(pocket)
    mouth = cq.selectors.BoxSelector((7, 7, 19.9), (41, 33, 20.1))
    part = part.edges(mouth).fillet(1)
    boss = (cq.Workplane("XY", origin=(24, 20, 12)).circle(5).extrude(12)
            .faces(">Z").edges().chamfer(1))
    through = cq.Workplane("XY", origin=(50, 20, 0)).circle(2).extrude(20)
    tip = 1.5 / math.tan(math.radians(118 / 2))
    drilled = cq.Workplane("XY", origin=(50, 8, 20)).circle(1.5).extrude(-6)
    point = cq.Workplane("XY").add(
        cq.Solid.makeCone(0, 1.5, tip, pnt=cq.Vector(50, 8, 14 - tip), dir=cq.Vector(0, 0, 1)))
    return part.union(boss).cut(through).cut(drilled).cut(point)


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
