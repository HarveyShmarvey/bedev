#!/usr/bin/env python3
"""Generate sidecar/fixtures/drafted_tube.step — walls that lean, ruled
between a loop at their foot and a loop at their top.

A tube 10 high, open at both ends, whose walls lean in 3 degrees as they
rise and are 2 thick square to them. Its outline is a square front 16
across with a back that is an arc of 16 about a point 6 behind the
front's middle, so the back rises 10 past it. The outline's corners are
rounded to 3 outside and to 2 inside, at the foot and at the top alike:
the top's loop is the foot's drawn smaller with corners of the same
round, not the foot's carried in.

Each round corner is drawn as a spline through points of its arc, as the
model that this stands for has it, and each wall is ruled between the
two loops: the kernel joins each piece of the one to the same piece of
the other with straight lines.

  outside  foot y -8..10 at z=0, top 10 * tan(3) in from it at z=10
  inside   2 / cos(3) in from the outside at each height

Expected faces: foot 1 + top 1 + outside walls 8 (three flat, the back,
four corners) + inside walls 8 = 18.

Run from the repo root:

  sidecar/.venv/bin/python sidecar/fixtures/make_drafted_tube.py
"""

import math
import sys
from pathlib import Path

import cadquery as cq
from OCP.BRepAlgoAPI import BRepAlgoAPI_Cut
from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeEdge, BRepBuilderAPI_MakeWire
from OCP.BRepOffsetAPI import BRepOffsetAPI_ThruSections
from OCP.GC import GC_MakeArcOfCircle, GC_MakeSegment
from OCP.GeomAPI import GeomAPI_Interpolate
from OCP.gp import gp_Pnt
from OCP.TColgp import TColgp_HArray1OfPnt

EXPECTED_FACES = 18
OUT = Path(__file__).resolve().parent / "drafted_tube.step"

HIGH = 10.0
LEAN = math.tan(math.radians(3.0))
THICK = 2.0 / math.cos(math.radians(3.0))
HALF, BACK, BEHIND = 8.0, 16.0, -6.0
# How many points of each round corner its spline goes through.
SPLINE_POINTS = 9


def line(a, b):
    return BRepBuilderAPI_MakeEdge(GC_MakeSegment(a, b).Value()).Edge()


def spline(centre, r, a0, a1, z):
    """A spline through points of the arc of `r` about `centre` from the
    angle `a0` to `a1`, at the height `z`."""
    pts = TColgp_HArray1OfPnt(1, SPLINE_POINTS)
    for k in range(SPLINE_POINTS):
        a = a0 + (a1 - a0) * k / (SPLINE_POINTS - 1)
        pts.SetValue(k + 1, gp_Pnt(centre[0] + r * math.cos(a), centre[1] + r * math.sin(a), z))
    fit = GeomAPI_Interpolate(pts, False, 1e-9)
    fit.Perform()
    return BRepBuilderAPI_MakeEdge(fit.Curve()).Edge()


def loop(d, z, r):
    """The outline drawn `d` in from the outside's foot, at the height `z`,
    its corners rounded to `r`: lines along the front and the two sides,
    the back an arc, each corner a spline."""
    a, big = HALF - d, BACK - d
    # The front corners' centres, and the back corners': on the side lines
    # moved in by `r`, `r` in from the back's arc.
    front = a - r
    yb = BEHIND + math.sqrt((big - r) ** 2 - front ** 2)
    # Where each back corner meets the back's arc: on the line from the
    # back's centre through the corner's centre.
    reach = big / (big - r)
    xm, ym = front * reach, BEHIND + (yb - BEHIND) * reach
    P = lambda x, y: gp_Pnt(x, y, z)
    up = math.atan2(ym - yb, xm - front)
    edges = [
        line(P(-front, -a), P(front, -a)),
        spline((front, -front), r, -math.pi / 2.0, 0.0, z),
        line(P(a, -front), P(a, yb)),
        spline((front, yb), r, 0.0, up, z),
        BRepBuilderAPI_MakeEdge(
            GC_MakeArcOfCircle(P(xm, ym), P(0.0, BEHIND + big), P(-xm, ym)).Value()).Edge(),
        spline((-front, yb), r, math.pi - up, math.pi, z),
        line(P(-a, yb), P(-a, -front)),
        spline((-front, -front), r, math.pi, 1.5 * math.pi, z),
    ]
    wire = BRepBuilderAPI_MakeWire()
    for e in edges:
        wire.Add(e)
    return wire.Wire()


def ruled(d, r):
    """The solid inside the walls ruled from the loop `d` in at the foot to
    the loop drawn `HIGH * LEAN` farther in at the top, corners `r`."""
    walls = BRepOffsetAPI_ThruSections(True, True)
    walls.AddWire(loop(d, 0.0, r))
    walls.AddWire(loop(d + HIGH * LEAN, HIGH, r))
    walls.Build()
    return walls.Shape()


def build():
    cut = BRepAlgoAPI_Cut(ruled(0.0, 3.0), ruled(THICK, 2.0))
    cut.Build()
    return cq.Workplane("XY").newObject([cq.Shape.cast(cut.Shape())])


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
