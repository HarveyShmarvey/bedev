#!/usr/bin/env python3
"""Generate sidecar/fixtures/foot_rounds.step — pockets whose walls meet
their floors in rounds.

One pocket runs out through a slope, with an island standing in it, and the
foot of every wall in it is rounded alike. The edges of its mouth are
rounded too. The other is round, and a third has a round along only three
of its walls.

  block     80 x 50 x 24, corner at the origin
  slope     45 degrees, 14 across and down, on the top edge at x=0
  pocket    x 0..46, y 9..41, 9 deep from the top, its corners at x=46
            rounded to 5
  island    x 22..32, y 20..30, its corners rounded to 2, to the top
  foot      radius 1.5 round the pocket and round the island
  mouth     radius 0.8 on the pocket's rim, all but at the slope
  round     diameter 14, 6 deep, about x=62, y=13, radius 2 at its foot
  uneven    x 54..74, y 28..42, 5 deep, its corners at y=42 rounded to 4,
            radius 1 at the foot of all but the wall at y=28

Run from the repo root:

  sidecar/.venv/Scripts/python.exe sidecar/fixtures/make_foot_rounds.py
"""

import sys
from pathlib import Path

import cadquery as cq

EXPECTED_FACES = 55
OUT = Path(__file__).resolve().parent / "foot_rounds.step"


def build():
    block = cq.Workplane("XY").box(80, 50, 24, centered=False)
    block = block.edges("|Y and <X and >Z").chamfer(14)
    floor = cq.selectors.BoxSelector((-20, -20, 14.9), (90, 90, 15.1))
    island = (cq.Workplane("XY", origin=(22, 20, 10)).box(10, 10, 20, centered=False)
              .edges("|Z").fillet(2))
    pocket = (cq.Workplane("XY", origin=(-10, 9, 15)).box(56, 32, 12, centered=False)
              .edges("|Z and >X").fillet(5).cut(island))
    pocket = pocket.edges(floor).fillet(1.5)
    part = block.cut(pocket)
    rim = [e for e in part.faces(">Z").edges().vals()
           if 10.5 < e.Center().x < 46.5 and 8.5 < e.Center().y < 41.5
           and not (21 < e.Center().x < 33 and 19 < e.Center().y < 31)]
    part = part.newObject(rim).fillet(0.8)
    bore = (cq.Workplane("XY", origin=(62, 13, 18)).circle(7).extrude(10)
            .faces("<Z").edges().fillet(2))
    part = part.cut(bore)
    uneven = (cq.Workplane("XY", origin=(54, 28, 19)).box(20, 14, 10, centered=False)
              .edges("|Z and >Y").fillet(4))
    foot = [e for e in uneven.faces("<Z").edges().vals() if e.Center().y > 28.5]
    return part.cut(uneven.newObject(foot).fillet(1))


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
