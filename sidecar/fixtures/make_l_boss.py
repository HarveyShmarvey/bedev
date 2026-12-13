#!/usr/bin/env python3
"""Generate sidecar/fixtures/l_boss.step — a plate with an L-shaped boss on it.

The wall in the crook of the L faces the cap's centroid although the
material is behind it, as behind every other wall. A test of "material
inside the loop" that asks the centroid refuses the boss as inverted, and
the floor's clearing then cuts it away.

  plate   60 x 40, 0..10
  boss    an L, 10..16: a bar 40 x 8 along x and a leg 8 x 24 up its -x
          end, standing clear of the plate's edges

Expected faces: plate 6 + the L's 6 walls + its top = 13.

Run from the repo root:

  sidecar/.venv/Scripts/python.exe sidecar/fixtures/make_l_boss.py
"""

import sys
from pathlib import Path

import cadquery as cq

EXPECTED_FACES = 13
OUT = Path(__file__).resolve().parent / "l_boss.step"


def build():
    plate = cq.Workplane("XY").box(60, 40, 10, centered=False)
    ell = (cq.Workplane("XY", origin=(0, 0, 10))
           .polyline([(10, 8), (50, 8), (50, 16), (18, 16), (18, 32), (10, 32)]).close()
           .extrude(6))
    return plate.union(ell)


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
