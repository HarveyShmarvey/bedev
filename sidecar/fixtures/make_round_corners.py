#!/usr/bin/env python3
"""Generate sidecar/fixtures/round_corners.step — the round-edged fixture.

One block cut from its top and from its back, with arcs in every loop.

  block  60 x 40 x 20 mm, corner at the origin, top at z=20
  pocket 32 x 24, x 8..40, y 8..32, corners rounded by 4, floor z=12
  boss   dia 10 at (24, 20), standing 5 on the pocket's floor
  recess 20 x 20 in the back, x 10..30, y 10..30, corners rounded by 3,
         3 deep: its floor at z=3 looks down
  hole   dia 4 at (50, 20), through
  hole   dia 3 at (50, 8), 6 deep from the top, flat-bottomed

The pocket's floor is one face with a loop of four lines and four arcs and
a whole circle inside it. Its walls have the boss inside them; the
recess's walls have nothing inside them.

Expected faces: block 6 + pocket floor 1 + pocket walls 8 + boss wall 1 +
boss top 1 + recess floor 1 + recess walls 8 + through hole 1 + blind hole
wall 1 + blind hole floor 1 = 29.

Run from the repo root:

  sidecar/.venv/bin/python sidecar/fixtures/make_round_corners.py
"""

import sys
from pathlib import Path

import cadquery as cq

EXPECTED_FACES = 29
OUT = Path(__file__).resolve().parent / "round_corners.step"


def build():
    block = cq.Workplane("XY").box(60, 40, 20, centered=False)
    pocket = (cq.Workplane("XY", origin=(24, 20, 20))
              .rect(32, 24).extrude(-8).edges("|Z").fillet(4))
    boss = cq.Workplane("XY", origin=(24, 20, 12)).circle(5).extrude(5)
    recess = (cq.Workplane("XY", origin=(20, 20, 0))
              .rect(20, 20).extrude(3).edges("|Z").fillet(3))
    through = cq.Workplane("XY", origin=(50, 20, 0)).circle(2).extrude(20)
    blind = cq.Workplane("XY", origin=(50, 8, 20)).circle(1.5).extrude(-6)
    return block.cut(pocket).union(boss).cut(recess).cut(through).cut(blind)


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
