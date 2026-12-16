//! Pocketing: clearing everything over a flat floor inside its walls.

use bedev_path::{Contact, Path, SetupId, ToolId};
use bedev_stock::Stock;
use bedev_surface::Region;
use bedev_tool::Tool;

use crate::outline::{bounds, deepest, depth_inside, grid, inset};
use crate::{flat_radius, stands, Cutting, Direction, OpsError, Steps, EPS};

/// How far inside the walls each loop of a pocket path runs, innermost
/// first, for a tool of radius `r` in an outline whose deepest point is
/// `deepest` inside.
///
/// The outermost loop runs a radius inside the walls, so the tool's side
/// is on them. The others step in from it by the stepover. If the last of
/// those would leave the middle out of the tool's reach, one more loop is
/// added a radius short of the deepest point.
fn loops(r: f64, stepover: f64, deepest: f64) -> Vec<f64> {
    let mut out = Vec::new();
    let mut k = 0.0;
    while r + k * stepover < deepest - EPS {
        out.push(r + k * stepover);
        k += 1.0;
    }
    if out.last().is_some_and(|&last| last < deepest - r - EPS) {
        out.push(deepest - r);
    }
    out.reverse();
    out
}

/// A path that clears a pocket: everything standing over a flat floor
/// inside its outline.
///
/// The outline is a wall. The tool's centre never comes nearer to it than
/// the tool's radius. The pocket is cut at the floor in closed loops, the
/// innermost first and the one along the walls last. Each loop starts at
/// the corner nearest the outline's first point, and the tool comes
/// straight down the tool axis onto it and lifts clear after it. The
/// whole of what stands over the floor is taken at once.
///
/// Only a flat-ended tool is planned for, and only an outline that never
/// turns inward.
pub fn pocket(
    flat: &Region,
    tool: &Tool,
    stock: &Stock,
    how: &Cutting,
    direction: Direction,
    setup: SetupId,
    id: ToolId,
) -> Result<Path, OpsError> {
    let r = flat_radius(flat, tool, how)?;
    let outline = flat.outline();
    let deepest = deepest(outline);
    if deepest <= r + EPS {
        return Err(OpsError::NoRoom);
    }

    let (lo, hi) = bounds(outline);
    let inside = grid(lo, hi, stock.cell()).filter(|&uv| depth_inside(outline, uv) >= 0.0);
    let travel = stands(flat, tool, stock, inside)? + how.lift;

    let mut path = Steps {
        flat,
        steps: Vec::new(),
    };
    for by in loops(r, how.stepover, deepest) {
        let mut ring = inset(outline, by);
        // The corner nearest the outline's first point comes first.
        let near = |p: &[f64; 2]| (p[0] - outline[0][0]).powi(2) + (p[1] - outline[0][1]).powi(2);
        let mut first = 0;
        for i in 1..ring.len() {
            if near(&ring[i]) < near(&ring[first]) {
                first = i;
            }
        }
        ring.rotate_left(first);
        // Counter-clockwise seen from the tool puts the material on the
        // right of a cutter turning clockwise: a climb cut inside a wall.
        if direction == Direction::Conventional {
            ring[1..].reverse();
        }
        let contact = if by <= r + EPS {
            Contact::Flank
        } else {
            Contact::Face
        };
        path.go(ring[0], travel);
        path.cut(ring[0], 0.0, Contact::Face, how.plunge);
        for &corner in ring[1..].iter().chain(&ring[..1]) {
            path.cut(corner, 0.0, contact, how.feed);
        }
        path.go(ring[0], travel);
    }
    Ok(Path {
        setup,
        tool: id,
        steps: path.steps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{endmill, findings, leaning, round_blank, HOW};
    use bedev_math::{P3, V3};
    use bedev_path::Motion;
    use bedev_tool::Silhouette;

    fn ids() -> (SetupId, ToolId) {
        (SetupId(0), ToolId(1))
    }

    /// A 24 by 16 pocket, 4 deep, on a leaning frame.
    fn leaning_case() -> (Region, Stock) {
        let (origin, u, v) = leaning();
        let outline = vec![[-12.0, -8.0], [12.0, -8.0], [12.0, 8.0], [-12.0, 8.0]];
        let flat = Region::new(origin, u, v, outline).expect("flat");
        let stock = round_blank(&flat, 30.0, 8.0, 4.0);
        (flat, stock)
    }

    fn cut(flat: &Region, stock: &Stock, direction: Direction) -> Path {
        let (setup, id) = ids();
        pocket(flat, &endmill(6.0), stock, &HOW, direction, setup, id).expect("path")
    }

    #[test]
    fn loops_step_in_from_the_wall_and_reach_the_middle() {
        assert_eq!(
            loops(5.0, 4.0, 30.0),
            [29.0, 25.0, 21.0, 17.0, 13.0, 9.0, 5.0]
        );
        // A stepover wider than the radius would leave the middle
        // standing, so one more loop goes a radius short of it.
        assert_eq!(loops(3.0, 5.0, 12.5), [9.5, 8.0, 3.0]);
        for (r, s, d) in [
            (5.0, 4.0, 30.0),
            (3.0, 5.0, 12.5),
            (3.0, 6.0, 20.0),
            (2.0, 0.7, 9.1),
        ] {
            let l = loops(r, s, d);
            assert_eq!(l[l.len() - 1], r);
            assert!(l[0] >= d - r - 1e-9 && l[0] < d);
            assert!(l.windows(2).all(|w| w[0] > w[1] && w[0] - w[1] <= s + 1e-9));
        }
    }

    #[test]
    fn the_tools_centre_never_comes_nearer_the_wall_than_its_radius() {
        let (flat, stock) = leaning_case();
        for direction in [Direction::Climb, Direction::Conventional] {
            let path = cut(&flat, &stock, direction);
            for s in &path.steps {
                let (uv, h) = flat.locate(s.pose.tip);
                assert!(depth_inside(flat.outline(), uv) >= 3.0 - 1e-9, "{uv:?}");
                assert!(h >= -1e-9, "never below the floor");
                assert_eq!(s.pose.axis, flat.axis());
            }
        }
    }

    #[test]
    fn each_loop_comes_down_onto_its_start_closes_and_lifts_clear() {
        let (flat, stock) = leaning_case();
        let path = cut(&flat, &stock, Direction::Climb);
        let at: Vec<([f64; 2], f64)> = path.steps.iter().map(|s| flat.locate(s.pose.tip)).collect();
        let mut i = 0;
        let mut rings = 0;
        while i < at.len() {
            assert_eq!(path.steps[i].motion, Motion::Reposition);
            assert!((at[i].1 - 9.0).abs() < 1e-6, "a lift above the stock");
            let start = at[i].0;
            assert_eq!(
                path.steps[i + 1].motion,
                Motion::Cut {
                    contact: Contact::Face,
                    feed: HOW.plunge
                }
            );
            let mut j = i + 1;
            while path.steps[j].motion != Motion::Reposition {
                assert!(at[j].1.abs() < 1e-9, "cut at the floor");
                j += 1;
            }
            let apart = |a: [f64; 2]| (a[0] - start[0]).abs().max((a[1] - start[1]).abs());
            assert!(apart(at[j - 1].0) < 1e-9, "the loop closes");
            assert!(apart(at[j].0) < 1e-9, "the lift is straight up");
            rings += 1;
            i = j + 1;
        }
        assert_eq!(rings, loops(3.0, HOW.stepover, 8.0).len());
    }

    #[test]
    fn the_last_loop_runs_the_tools_side_along_the_wall() {
        let (flat, stock) = leaning_case();
        let path = cut(&flat, &stock, Direction::Climb);
        let flank: Vec<f64> = path
            .steps
            .iter()
            .filter(|s| {
                matches!(
                    s.motion,
                    Motion::Cut {
                        contact: Contact::Flank,
                        ..
                    }
                )
            })
            .map(|s| depth_inside(flat.outline(), flat.locate(s.pose.tip).0))
            .collect();
        assert_eq!(flank.len(), 4);
        assert!(flank.iter().all(|d| (d - 3.0).abs() < 1e-9));
        assert!(matches!(
            path.steps[path.steps.len() - 2].motion,
            Motion::Cut {
                contact: Contact::Flank,
                ..
            }
        ));
    }

    /// Twice the area the cutting moves of the first loop go round.
    fn turn(flat: &Region, path: &Path) -> f64 {
        let ring: Vec<[f64; 2]> = path.steps[1..]
            .iter()
            .take_while(|s| s.motion != Motion::Reposition)
            .map(|s| flat.locate(s.pose.tip).0)
            .collect();
        (0..ring.len())
            .map(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum()
    }

    #[test]
    fn a_climb_cut_goes_round_counter_clockwise_and_a_conventional_one_clockwise() {
        let (flat, stock) = leaning_case();
        let climb = cut(&flat, &stock, Direction::Climb);
        let conventional = cut(&flat, &stock, Direction::Conventional);
        assert!(turn(&flat, &climb) > 0.0);
        assert!(turn(&flat, &conventional) < 0.0);
        assert_eq!(climb.steps[0], conventional.steps[0], "from the same start");
    }

    #[test]
    fn the_cut_clears_the_pocket_to_its_floor_and_leaves_the_walls() {
        let (flat, stock) = leaning_case();
        let tool = endmill(6.0);
        let path = cut(&flat, &stock, Direction::Climb);
        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        let axis = flat.axis();
        for uv in grid([-16.0, -12.0], [16.0, 12.0], 1.0) {
            let inside = depth_inside(flat.outline(), uv);
            let top = after.top_above(flat.at(uv, -3.0), axis);
            // A corner keeps what a round tool cannot reach.
            let in_a_corner = uv[0].abs() > 9.0 && uv[1].abs() > 5.0;
            if inside >= 0.05 && !in_a_corner {
                assert!((top - 3.0).abs() < 1e-6, "{uv:?} stands {top}");
            } else if inside <= -0.01 {
                assert!((top - 7.0).abs() < 1e-6, "the wall at {uv:?} stands {top}");
            }
        }
    }

    #[test]
    fn the_path_gouges_nothing_and_travels_through_no_material() {
        let (flat, stock) = leaning_case();
        for direction in [Direction::Climb, Direction::Conventional] {
            let path = cut(&flat, &stock, direction);
            // The part is the blank less everything over the floor.
            let blank = stock.blank().clone();
            let part = |p: P3| blank.distance(p).max(-flat.distance_above(p));
            assert_eq!(findings(&part, &endmill(6.0), &stock, &path), vec![]);
        }
    }

    #[test]
    fn a_pocket_the_tool_does_not_fit_is_refused() {
        let slot = vec![[0.0, 0.0], [20.0, 0.0], [20.0, 6.0], [0.0, 6.0]];
        let flat = Region::new(P3::ORIGIN, V3::X, V3::Y, slot).expect("flat");
        let stock = round_blank(&flat, 30.0, 8.0, 4.0);
        let (setup, id) = ids();
        assert_eq!(
            pocket(
                &flat,
                &endmill(6.0),
                &stock,
                &HOW,
                Direction::Climb,
                setup,
                id
            ),
            Err(OpsError::NoRoom)
        );
        assert!(pocket(
            &flat,
            &endmill(5.0),
            &stock,
            &HOW,
            Direction::Climb,
            setup,
            id
        )
        .is_ok());
    }

    #[test]
    fn a_pocket_deeper_than_the_flutes_is_refused() {
        let (flat, stock) = leaning_case();
        let mut short = endmill(6.0);
        short.flute_len = Some(3.0);
        short.shank_dia = Some(6.0);
        let (setup, id) = ids();
        match pocket(&flat, &short, &stock, &HOW, Direction::Climb, setup, id) {
            Err(OpsError::TooDeep { stands, cuts }) => {
                assert!((stands - 4.0).abs() < 1e-6 && cuts == 3.0)
            }
            other => panic!("{other:?}"),
        }
    }
}
