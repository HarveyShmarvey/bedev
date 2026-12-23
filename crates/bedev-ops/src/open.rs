//! The open edges of a floor: the edges of its outline with no material
//! beyond them, which are not walls.
//!
//! Which edges are open is read from the stock as it is when the path
//! starts, and never stated.

use bedev_stock::Stock;
use bedev_surface::Region;

use crate::entry::stands_between;
use crate::outline::{bounds, depth_inside, grid, inset, keep, off_edge, tidy};
use crate::{top, EPS};

/// Edges shorter than this are no edge.
const SAME: f64 = 1e-9;

/// A floor with open edges, as the path that clears it sees it.
pub(crate) struct Opened {
    /// The outline the loops are set in from. A wall is where the floor's
    /// outline has it. An open edge is moved to stand a tool's diameter
    /// and what its side keeps off the walls beyond the material, so the loop along it
    /// runs a radius clear of everything there is to cut.
    pub outline: Vec<[f64; 2]>,
    /// Each open edge of that outline: a point on it and the unit
    /// direction square to it that points inward.
    edges: Vec<([f64; 2], [f64; 2])>,
}

/// One edge of an outline that runs counter-clockwise.
struct Edge {
    from: [f64; 2],
    /// The unit direction along it.
    along: [f64; 2],
    /// The unit direction square to it that points inward.
    inward: [f64; 2],
    length: f64,
}

fn edges(outline: &[[f64; 2]]) -> Vec<Edge> {
    let n = outline.len();
    (0..n)
        .filter_map(|i| {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let length = (dx * dx + dy * dy).sqrt();
            (length > SAME).then(|| Edge {
                from: a,
                along: [dx / length, dy / length],
                inward: [-dy / length, dx / length],
                length,
            })
        })
        .collect()
}

impl Edge {
    /// The point this far along the edge and this far inside it.
    fn at(&self, along: f64, inside: f64) -> [f64; 2] {
        [
            self.from[0] + self.along[0] * along + self.inward[0] * inside,
            self.from[1] + self.along[1] * along + self.inward[1] * inside,
        ]
    }
}

/// The middles of as many equal parts of a length as are no longer than
/// `gap`.
fn middles(length: f64, gap: f64) -> impl Iterator<Item = f64> {
    let n = (length / gap).ceil().max(1.0) as usize;
    (0..n).map(move |k| length * (k as f64 + 0.5) / n as f64)
}

/// The open edges of a floor cut down to `leave` above its plane by a
/// tool of radius `r` that keeps its side `aside` from the walls, by the
/// stock to leave on them and what a round at their foot needs, and the
/// outline its loops are set in from. `None`
/// when no edge is open: then every edge is a wall and the outline is the
/// floor's own.
///
/// An edge is open when no material stands above the height the path
/// cuts down to anywhere in the strip a tool's diameter wide beyond it,
/// along the whole of its length. The strip is read at points no farther
/// apart than the stock's cell, none of them on the edge or on the
/// strip's ends. An edge with material beyond any part of it is a wall
/// along all of it.
///
/// Only a floor whose outline has straight edges and never turns inward
/// has open edges. In one that turns inward or has an arc every edge is
/// a wall.
///
/// An open edge may be drawn any distance beyond the material. Where the
/// material begins inside it is found along lines square to the edge, a
/// cell apart, to within a millionth of a millimetre on each line, and
/// the edge is taken to lie there. So the path is the same however far
/// past the stock the outline is drawn: exactly where the stock's side
/// is flat, and to within what a curved side bulges between two lines.
///
/// Beyond open edges the tool's end goes outside the floor's outline.
/// If material stands above the path's height anywhere it would go
/// there, read the same way, no edge is taken as open.
pub(crate) fn opened(
    flat: &Region,
    stock: &Stock,
    r: f64,
    leave: f64,
    aside: f64,
) -> Option<Opened> {
    if !flat.is_convex() || flat.has_arc() {
        return None;
    }
    let outline = flat.outline();
    let (cell, axis) = (stock.cell(), flat.axis());
    let drawn = edges(outline);

    let standing = |uv: [f64; 2]| stock.top_above(flat.at(uv, leave), axis) > EPS;
    let open: Vec<bool> = drawn
        .iter()
        .map(|edge| {
            middles(edge.length, cell)
                .all(|along| middles(2.0 * r, cell).all(|out| !standing(edge.at(along, -out))))
        })
        .collect();
    if !open.contains(&true) {
        return None;
    }

    // The height nothing over the floor stands above.
    let (lo, hi) = bounds(outline);
    let inside = grid(lo, hi, cell).filter(|&uv| depth_inside(outline, uv) >= 0.0);
    let over = top(flat, leave, stock, inside);
    if over <= EPS {
        // Nothing stands over the floor, so no edge is anything.
        return None;
    }
    let ceiling = leave + over;
    let stands = |uv: [f64; 2]| stands_between(flat, stock, uv, ceiling, leave, EPS);

    // How far the loop along an open edge runs beyond the material: the
    // tool's radius, so its side clears it.
    let beyond = 2.0 * r + aside;
    let far = 2.0 * (beyond + (hi[0] - lo[0]) + (hi[1] - lo[1]));
    let mut extended = vec![
        [lo[0] - far, lo[1] - far],
        [hi[0] + far, lo[1] - far],
        [hi[0] + far, hi[1] + far],
        [lo[0] - far, hi[1] + far],
    ];
    let mut lines = Vec::new();
    for (edge, &open) in drawn.iter().zip(&open) {
        let moved = if open {
            material_begins(edge, outline, cell, &stands) - beyond
        } else {
            0.0
        };
        let on = edge.at(0.0, moved);
        let d = on[0] * edge.inward[0] + on[1] * edge.inward[1];
        extended = keep(&extended, edge.inward, d);
        if open {
            lines.push((on, edge.inward));
        }
    }
    let extended = tidy(extended);
    if extended.len() < 3 {
        return None;
    }

    // Everywhere the tool's end goes outside the floor's own outline.
    let (lo, hi) = bounds(&extended);
    let outside = grid(lo, hi, cell).filter(|&uv| {
        depth_inside(&extended, uv) > aside + SAME && depth_inside(outline, uv) < -SAME
    });
    for uv in outside {
        if stands(uv) {
            return None;
        }
    }
    Some(Opened {
        outline: extended,
        edges: lines,
    })
}

/// How far inside an open edge the material over a floor begins: the
/// least distance from the edge, along lines square to it a cell apart,
/// at which material stands. Nothing when it stands at the edge itself,
/// or on none of the lines.
fn material_begins(
    edge: &Edge,
    outline: &[[f64; 2]],
    cell: f64,
    stands: &impl Fn([f64; 2]) -> bool,
) -> f64 {
    // How near the edge a place found on one line must be passed by on
    // another before that line is searched.
    const NEARER: f64 = 1e-6;
    let mut least = f64::INFINITY;
    for along in middles(edge.length, cell) {
        let within = |inside: f64| depth_inside(outline, edge.at(along, inside)) >= -SAME;
        // The last place on this line found in air, and the first found
        // in material.
        let mut air = 0.0;
        let mut found = None;
        let mut inside = 0.0;
        while inside < least && within(inside) {
            if stands(edge.at(along, inside)) {
                found = Some(inside);
                break;
            }
            air = inside;
            inside += cell;
        }
        let short = least - NEARER;
        if found.is_none() && short > air && within(short) && stands(edge.at(along, short)) {
            found = Some(short);
        }
        let Some(mut material) = found else {
            continue;
        };
        while material - air > 1e-10 {
            let middle = 0.5 * (air + material);
            if stands(edge.at(along, middle)) {
                material = middle;
            } else {
                air = middle;
            }
        }
        least = least.min(material);
    }
    if least.is_finite() {
        least
    } else {
        0.0
    }
}

impl Opened {
    /// Where a tool may come straight down beyond an open edge and feed
    /// in, straight and clear of the walls, to a place its centre may
    /// be: one for each open edge, the nearest first. `first` is how far
    /// inside the outline the loops along it run.
    ///
    /// Each is on the loop along its edge, square across the edge from
    /// the place, or as near that as the loop comes.
    pub(crate) fn over_open(&self, first: f64, to: [f64; 2]) -> Vec<[f64; 2]> {
        let along = inset(&self.outline, first);
        if along.len() < 3 {
            return Vec::new();
        }
        let mut found: Vec<(f64, [f64; 2])> = self
            .edges
            .iter()
            .map(|&(on, inward)| {
                let inside = (to[0] - on[0]) * inward[0] + (to[1] - on[1]) * inward[1];
                let out = inside - first;
                let at = nearest_within(&along, [to[0] - inward[0] * out, to[1] - inward[1] * out]);
                (off_edge(to, at, at), at)
            })
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.into_iter().map(|(_, at)| at).collect()
    }
}

/// The point of an outline that never turns inward, or within it, that is
/// nearest a point.
fn nearest_within(outline: &[[f64; 2]], p: [f64; 2]) -> [f64; 2] {
    if depth_inside(outline, p) >= 0.0 {
        return p;
    }
    let n = outline.len();
    let mut nearest = (f64::INFINITY, p);
    for i in 0..n {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        let (e, w) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
        let len2 = e[0] * e[0] + e[1] * e[1];
        let t = if len2 > 0.0 {
            ((w[0] * e[0] + w[1] * e[1]) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let on = [a[0] + e[0] * t, a[1] + e[1] * t];
        let away = off_edge(p, on, on);
        if away < nearest.0 {
            nearest = (away, on);
        }
    }
    nearest.1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{endmill, findings, leaning, round_blank, steep_in_material, HOW};
    use crate::{pocket_entered, Cutting, Direction, Entry};
    use bedev_math::P3;
    use bedev_path::{Motion, Path, SetupId, ToolId};
    use bedev_tool::Silhouette;

    /// A shoulder 4 deep across a round blank 20 in radius, on a leaning
    /// frame. Its one wall crosses the blank at `wall` along the first
    /// direction. Its other edges lie `past` from the blank's middle.
    fn shoulder(past: f64, wall: f64) -> (Region, Stock) {
        let (origin, u, v) = leaning();
        let outline = vec![[-past, -past], [wall, -past], [wall, past], [-past, past]];
        let flat = Region::new(origin, u, v, outline).expect("flat");
        let stock = round_blank(&flat, 20.0, 8.0, 4.0);
        (flat, stock)
    }

    fn plan(flat: &Region, stock: &Stock, how: &Cutting, entry: Entry) -> Path {
        pocket_entered(
            flat,
            &endmill(6.0),
            stock,
            how,
            Direction::Climb,
            None,
            entry,
            SetupId(0),
            ToolId(1),
        )
        .expect("path")
    }

    #[test]
    fn an_edge_with_nothing_beyond_it_is_open_and_one_with_material_beyond_any_of_it_is_a_wall() {
        // Three edges beyond the blank. The fourth crosses it: material
        // stands beyond its middle and none beyond its ends.
        let (flat, stock) = shoulder(30.0, 5.0);
        let open = opened(&flat, &stock, 3.0, 0.0, 0.0).expect("open edges");
        assert_eq!(open.edges.len(), 3);
        // The open edges are taken to lie where the material begins, the
        // blank's rim, and stand a tool's diameter beyond it.
        let (lo, hi) = bounds(&open.outline);
        assert!((lo[0] + 26.0).abs() < 0.01 && (lo[1] + 26.0).abs() < 0.01);
        assert!((hi[0] - 5.0).abs() < 1e-9 && (hi[1] - 26.0).abs() < 0.01);
        // And the stock to leave beyond that.
        let open = opened(&flat, &stock, 3.0, 0.5, 0.5).expect("open edges");
        let (lo, _) = bounds(&open.outline);
        assert!((lo[0] + 26.5).abs() < 0.01 && (lo[1] + 26.5).abs() < 0.01);

        // An edge inside the blank is a wall, and so is each edge of a
        // floor in the blank's middle.
        let (origin, u, v) = leaning();
        let strip = vec![[-10.0, -30.0], [5.0, -30.0], [5.0, 30.0], [-10.0, 30.0]];
        let across = Region::new(origin, u, v, strip).expect("flat");
        assert_eq!(
            opened(&across, &stock, 3.0, 0.0, 0.0)
                .expect("open")
                .edges
                .len(),
            2
        );
        let pit = vec![[-8.0, -6.0], [8.0, -6.0], [8.0, 6.0], [-8.0, 6.0]];
        let closed = Region::new(origin, u, v, pit).expect("flat");
        assert!(opened(&closed, &stock, 3.0, 0.0, 0.0).is_none());
        // So is an edge a little short of the rim: material stands
        // beyond it.
        let near = vec![[-8.0, -15.0], [8.0, -15.0], [8.0, 6.0], [-8.0, 6.0]];
        let near = Region::new(origin, u, v, near).expect("flat");
        assert!(opened(&near, &stock, 3.0, 0.0, 0.0).is_none());
    }

    #[test]
    fn a_floor_that_turns_inward_has_no_open_edge() {
        let (origin, u, v) = leaning();
        let l = vec![
            [-30.0, -30.0],
            [5.0, -30.0],
            [5.0, 0.0],
            [0.0, 0.0],
            [0.0, 30.0],
            [-30.0, 30.0],
        ];
        let flat = Region::new(origin, u, v, l).expect("flat");
        let stock = round_blank(&flat, 20.0, 8.0, 4.0);
        assert!(opened(&flat, &stock, 3.0, 0.0, 0.0).is_none());
    }

    #[test]
    fn a_shoulder_is_entered_from_the_air_cleared_to_its_open_edges_and_its_wall_is_kept() {
        let (flat, stock) = shoulder(30.0, 5.0);
        let tool = endmill(6.0);
        let blank = stock.blank().clone();
        let part = |p: P3| blank.distance(p).max(-flat.distance_above(p));
        for stepdown in [10.0, 2.0] {
            let how = Cutting { stepdown, ..HOW };
            let path = plan(&flat, &stock, &how, Entry::Plunge);
            // No cut that goes down meets material, and nothing else is
            // found.
            assert_eq!(
                steep_in_material(&part, &tool, &stock, &path, 3.0, flat.axis()),
                vec![]
            );
            assert_eq!(findings(&part, &tool, &stock, &path), vec![]);
            let at: Vec<([f64; 2], f64)> =
                path.steps.iter().map(|s| flat.locate(s.pose.tip)).collect();
            // The tool comes down a radius clear of the blank's rim, and
            // lifts once for each level.
            let from_middle = |uv: [f64; 2]| (uv[0] * uv[0] + uv[1] * uv[1]).sqrt();
            let mut levels = 0;
            for (i, step) in path.steps.iter().enumerate().skip(1) {
                if path.steps[i - 1].motion == Motion::Reposition
                    && step.motion != Motion::Reposition
                {
                    assert!(from_middle(at[i].0) >= 23.0 - 0.01, "{:?}", at[i].0);
                    levels += 1;
                }
            }
            assert_eq!(levels, if stepdown < 4.0 { 2 } else { 1 });
            // Its centre stays a radius from the wall, and goes no
            // farther past the material than a radius.
            for (uv, _) in &at {
                assert!(uv[0] <= 2.0 + 1e-9, "{uv:?}");
                assert!(
                    uv[0] >= -23.0 - 0.01 && uv[1].abs() <= 23.0 + 0.01,
                    "{uv:?}"
                );
            }
            // The whole floor is cleared, out to the rim on three sides,
            // and what stands beyond the wall is left.
            let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
            let (mut cleared, mut kept) = (0, 0);
            for uv in grid([-20.0, -20.0], [20.0, 20.0], 0.25) {
                if from_middle(uv) > 20.0 - 0.05 {
                    continue;
                }
                let top = after.top_above(flat.at(uv, -3.0), flat.axis());
                if uv[0] <= 5.0 - 0.05 {
                    assert!((top - 3.0).abs() < 1e-6, "{uv:?} stands {top}");
                    cleared += 1;
                } else if uv[0] >= 5.0 + 0.01 {
                    assert!((top - 7.0).abs() < 1e-6, "the wall at {uv:?} stands {top}");
                    kept += 1;
                }
            }
            assert!(cleared > 10_000 && kept > 5_000, "{cleared} {kept}");
            // With a way in from the air the entry has nothing to say.
            let ramped = plan(&flat, &stock, &how, Entry::Ramp { angle: 3.0 });
            assert_eq!(ramped, path);
        }
    }

    #[test]
    fn the_path_is_the_same_however_far_past_the_stock_an_open_edge_is_drawn() {
        let (near, stock) = shoulder(21.0, 5.0);
        let (far, _) = shoulder(45.0, 5.0);
        let (a, b) = (
            plan(&near, &stock, &HOW, Entry::Plunge),
            plan(&far, &stock, &HOW, Entry::Plunge),
        );
        assert_eq!(a.steps.len(), b.steps.len());
        for (a, b) in a.steps.iter().zip(&b.steps) {
            assert_eq!(a.motion, b.motion);
            // The blank is round, and bulges a little between the lines
            // it is found along.
            assert!((a.pose.tip - b.pose.tip).length() < 0.01);
        }
        // A side that is flat is found exactly: a shoulder 5 deep along
        // one side of a block 100 by 80.
        let block = bedev_stock::Blank::Box {
            min: P3::new(0.0, 0.0, -20.0),
            max: P3::new(100.0, 80.0, 0.0),
        };
        let stock = Stock::new(block, Some(0.5)).expect("stock");
        let drawn = |past: f64| {
            let outline = vec![
                [60.0, -past],
                [100.0 + past, -past],
                [100.0 + past, 80.0 + past],
                [60.0, 80.0 + past],
            ];
            let (x, y) = (bedev_math::V3::X, bedev_math::V3::Y);
            let flat = Region::new(P3::new(0.0, 0.0, -5.0), x, y, outline).expect("flat");
            plan(&flat, &stock, &HOW, Entry::Plunge)
        };
        let (on, near, far) = (drawn(0.0), drawn(12.0), drawn(40.0));
        assert_eq!(on.steps.len(), far.steps.len());
        for ((a, b), c) in on.steps.iter().zip(&near.steps).zip(&far.steps) {
            assert!((a.pose.tip - c.pose.tip).length() < 1e-6);
            assert!((b.pose.tip - c.pose.tip).length() < 1e-6);
        }
        // The loop along the open edges runs a radius beyond the block.
        let reach = |k: usize, most: bool| {
            let all = far.steps.iter().map(|s| [s.pose.tip.x, s.pose.tip.y][k]);
            if most {
                all.fold(f64::NEG_INFINITY, f64::max)
            } else {
                all.fold(f64::INFINITY, f64::min)
            }
        };
        assert!((reach(0, true) - 103.0).abs() < 1e-6 && (reach(0, false) - 63.0).abs() < 1e-9);
        assert!((reach(1, true) - 83.0).abs() < 1e-6 && (reach(1, false) + 3.0).abs() < 1e-6);
    }

    #[test]
    fn in_a_floor_walled_all_round_every_loop_is_come_down_onto_and_lifted_from() {
        let (origin, u, v) = leaning();
        let pit = vec![[-8.0, -6.0], [8.0, -6.0], [8.0, 6.0], [-8.0, 6.0]];
        let flat = Region::new(origin, u, v, pit).expect("flat");
        let stock = round_blank(&flat, 20.0, 8.0, 4.0);
        let path = plan(&flat, &stock, &HOW, Entry::Plunge);
        let at: Vec<([f64; 2], f64)> = path.steps.iter().map(|s| flat.locate(s.pose.tip)).collect();
        let mut loops = 0;
        for (i, step) in path.steps.iter().enumerate() {
            if step.motion != Motion::Reposition {
                continue;
            }
            // Each lift is straight over the cut beside it.
            let beside = if i + 1 < at.len() && path.steps[i + 1].motion != Motion::Reposition {
                at[i + 1].0
            } else {
                at[i - 1].0
            };
            assert!((at[i].0[0] - beside[0]).abs() < 1e-9 && (at[i].0[1] - beside[1]).abs() < 1e-9);
            loops += 1;
        }
        assert_eq!(loops, 4, "two loops, each come down onto and lifted from");
        for (uv, _) in at {
            assert!(depth_inside(flat.outline(), uv) >= 3.0 - 1e-9);
        }
    }
}
