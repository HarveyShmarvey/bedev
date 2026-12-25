//! Where what is left out is, in the part's frame: a point of the surface
//! or the centre of the hole's mouth, chosen by why it is left out, and
//! the direction a tool cutting it stands along.

use bedev_math::{Portable as _, P3, V3};
use bedev_surface::{Edge, Extrude, Outline, Piece, Region, Ruled, ToolSide};

use super::{stands_over, Skip};
use crate::facts::{inside, Inside};
use crate::{Project, SurfaceKind};

/// Where something left out is and the direction a tool cutting it
/// stands along. `key` is the surface's place in the project's list, or
/// for a hole its curve's place counted on from the last surface.
pub(super) fn of(project: &Project, key: usize, why: &Skip) -> (P3, V3) {
    let Some(surface) = project.surfaces.get(key) else {
        let facts = project
            .hole_facts(key - project.surfaces.len(), None)
            .expect("what is left out that is no surface is a circle");
        return (facts.mouth, facts.heights.axis);
    };
    let by_why = match (&surface.kind, why) {
        (kind, Skip::Corner { radius }) => corner(kind, *radius),
        (SurfaceKind::Region(floor), Skip::Gap { .. }) => {
            let loops: Vec<&Outline> = std::iter::once(floor.true_outline())
                .chain(floor.true_islands())
                .collect();
            let pairs = (0..loops.len()).flat_map(|i| (i + 1..loops.len()).map(move |j| (i, j)));
            let pairs = pairs.map(|(i, j)| (loops[i], loops[j]));
            narrowest(pairs).map(|uv| floor.at(uv, 0.0))
        }
        (SurfaceKind::Extrude(walls), Skip::Gap { .. }) => {
            let pairs = walls.bounding().map(|bound| (walls.true_outline(), bound));
            narrowest(pairs).map(|uv| walls.at(uv, walls.low()))
        }
        (SurfaceKind::Extrude(walls), Skip::Overhung) => {
            stands_over(project, walls).map(|uv| walls.at(uv, walls.high()))
        }
        (SurfaceKind::Extrude(walls), Skip::FootRound { radius }) => {
            let start = walls.true_outline().corners().first().copied();
            start.map(|uv| walls.at(uv, walls.low() + radius))
        }
        _ => None,
    };
    let place = by_why.unwrap_or_else(|| match &surface.kind {
        SurfaceKind::Region(floor) => on_floor(floor),
        SurfaceKind::Extrude(walls) => on_walls(walls),
        SurfaceKind::Ruled(walls) => on_ruled(walls),
    });
    (place, surface.axis())
}

/// A point of a region: the middle of the box round its loop where the
/// region holds it, and otherwise the first corner of its loop.
fn on_floor(floor: &Region) -> P3 {
    let outline = floor.true_outline();
    let (low, high) = outline.bounds();
    let middle = [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0];
    let held = outline.holds(middle) && !floor.true_islands().iter().any(|i| i.holds(middle));
    let uv = match (held, outline.corners().first()) {
        (false, Some(&first)) => first,
        _ => middle,
    };
    floor.at(uv, 0.0)
}

/// A point of walls: the first corner of their loop, half way up them.
fn on_walls(walls: &Extrude) -> P3 {
    let first = walls.true_outline().corners().first().copied();
    let half = (walls.low() + walls.high()) / 2.0;
    walls.at(first.unwrap_or([0.0, 0.0]), half)
}

/// A point of ruled walls: half way up the ruling that leaves the first
/// corner of their low loop.
fn on_ruled(walls: &Ruled) -> P3 {
    walls.point(0, 0.0, walls.height() / 2.0)
}

/// Where the corner a surface is left out for is: for a radius, the
/// middle of the first arc of that radius that curves round the tool,
/// and for none, the first corner that turns toward the tool with no arc
/// between its sides. The loops are gone round as the surface's facts
/// count their corners: a region's loop and then its islands, walls'
/// loop at their low end, and ruled walls' low loop and then their high
/// one. None where the surface has no such corner.
fn corner(kind: &SurfaceKind, radius: f64) -> Option<P3> {
    let sharp = radius <= 0.0;
    let wanted = |outline: &Outline, tool: ToolSide| {
        let found = inside(outline, tool).into_iter();
        let mut found = found.filter_map(|corner| match corner {
            Inside::Arc { radius: r, middle } if !sharp && r <= radius => Some(middle),
            Inside::Sharp { at } if sharp => Some(at),
            _ => None,
        });
        found.next()
    };
    match kind {
        SurfaceKind::Region(floor) => {
            let own = wanted(floor.true_outline(), ToolSide::Inside);
            let islands = floor.true_islands().iter();
            let uv = own.or_else(|| islands.filter_map(|i| wanted(i, ToolSide::Outside)).next());
            uv.map(|uv| floor.at(uv, 0.0))
        }
        SurfaceKind::Extrude(walls) => {
            let uv = wanted(walls.true_outline(), walls.tool_side());
            uv.map(|uv| walls.at(uv, walls.low()))
        }
        SurfaceKind::Ruled(walls) => {
            let low = wanted(walls.low(), walls.tool_side()).map(|uv| walls.at(uv, 0.0));
            let high = || wanted(walls.high(), walls.tool_side());
            low.or_else(|| high().map(|uv| walls.at(uv, walls.height())))
        }
    }
}

/// The point of the first loop of a pair at which the two loops of the
/// pair come nearest, for the pair that comes nearest of all: the first
/// such point found, going through the pairs in order and round each
/// loop in its own. None where there is no pair.
pub(super) fn narrowest<'a>(
    pairs: impl Iterator<Item = (&'a Outline, &'a Outline)>,
) -> Option<[f64; 2]> {
    let mut least: Option<(f64, [f64; 2])> = None;
    for (own, other) in pairs {
        for a in own.pieces() {
            for b in other.pieces() {
                for q in nearest_of(&a, &b) {
                    let apart = b.off(q);
                    if least.is_none_or(|(d, _)| apart < d) {
                        least = Some((apart, q));
                    }
                }
            }
        }
    }
    least.map(|(_, q)| q)
}

/// The points of one piece among which is one as near another piece as
/// any point of it is, where the two do not cross: its ends, its points
/// nearest the other's ends, and where either is an arc, its points on
/// the line through the arc's centre that the two are nearest along.
fn nearest_of(a: &Piece, b: &Piece) -> Vec<[f64; 2]> {
    let mut found = vec![a.from, a.to, nearest(a, b.from), nearest(a, b.to)];
    if let Edge::Arc { centre, .. } = b.edge {
        found.push(nearest(a, centre));
    }
    if let Edge::Arc { centre, .. } = a.edge {
        // The arc's point toward the other piece, and where the other
        // is an arc, its point away from that arc's centre: one circle
        // may lie within the other.
        let toward = match b.edge {
            Edge::Line => nearest(b, centre),
            Edge::Arc { centre: other, .. } => other,
        };
        let away = [2.0 * centre[0] - toward[0], 2.0 * centre[1] - toward[1]];
        found.push(nearest(a, toward));
        found.push(nearest(a, away));
    }
    found
}

/// The point of a piece nearest a point: of an arc, where the line from
/// its centre through the point meets it, or its nearer end where that
/// line misses it.
fn nearest(piece: &Piece, p: [f64; 2]) -> [f64; 2] {
    let sub = |a: [f64; 2], b: [f64; 2]| [a[0] - b[0], a[1] - b[1]];
    let dot = |a: [f64; 2], b: [f64; 2]| a[0] * b[0] + a[1] * b[1];
    match piece.edge {
        Edge::Line => {
            let (e, w) = (sub(piece.to, piece.from), sub(p, piece.from));
            let len2 = dot(e, e);
            let along = match len2 > 0.0 {
                true => (dot(w, e) / len2).clamp(0.0, 1.0),
                false => 0.0,
            };
            [piece.from[0] + e[0] * along, piece.from[1] + e[1] * along]
        }
        Edge::Arc { centre, .. } => {
            let d = sub(p, centre);
            let far = d[0].phypot(d[1]);
            if far > 0.0 && piece.passes(d) {
                let r = piece.radius();
                return [centre[0] + d[0] * r / far, centre[1] + d[1] * r / far];
            }
            let (from, to) = (sub(p, piece.from), sub(p, piece.to));
            match dot(from, from) <= dot(to, to) {
                true => piece.from,
                false => piece.to,
            }
        }
    }
}
