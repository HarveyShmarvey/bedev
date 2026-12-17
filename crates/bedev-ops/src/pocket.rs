//! Pocketing: clearing everything over a flat floor inside its walls.

use bedev_path::{Contact, Path, SetupId, ToolId};
use bedev_stock::Stock;
use bedev_surface::{Region, ToolSide};
use bedev_tool::Tool;

use crate::outline::{bounds, deepest, depth_inside, from_nearest, grid, inset, offset};
use crate::{flat_radius, positive, stands, top, Cutting, Direction, OpsError, Steps, EPS};

/// How far inside the walls each loop of a pocket path runs, innermost
/// first, for a tool of radius `r` in an outline that never turns inward
/// and whose deepest point is `deepest` inside.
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
/// As `pocket_round` with no chord tolerance: for a floor whose outline
/// never turns inward, which needs none.
pub fn pocket(
    flat: &Region,
    tool: &Tool,
    stock: &Stock,
    how: &Cutting,
    direction: Direction,
    setup: SetupId,
    id: ToolId,
) -> Result<Path, OpsError> {
    pocket_round(flat, tool, stock, how, direction, None, setup, id)
}

/// A path that clears a pocket: everything standing over a flat floor
/// inside its outline, however the outline turns.
///
/// The outline is a wall. The tool's centre never comes nearer to it than
/// the tool's radius. The pocket is cut at the floor in closed loops, the
/// innermost first and the ones along the walls last. Each loop starts at
/// its corner nearest the outline's first point, and the tool comes
/// straight down the tool axis onto it and lifts clear after it. The
/// whole of what stands over the floor is taken at once.
///
/// Where the outline turns inward its corner points at the tool, and a
/// loop goes round it on an arc about the corner. The arc is written as
/// chords that lie beyond it and no farther from it than `chord`, in
/// millimetres, or than the tool's radius if that is less. Such an
/// outline needs a `chord`; one that never turns inward does not, and
/// its loops are the same with one or without.
///
/// Inside an outline that turns inward the loops lie no farther apart
/// than the tool's radius, whatever the stepover, and a loop is cut
/// wherever one fits: in each part of the floor the tool cannot pass
/// between at that distance from the walls. So everything the tool can
/// reach is cut. The tool travels between loops above the highest stock
/// anywhere in the box round the outline.
///
/// Only a flat-ended tool is planned for.
#[allow(clippy::too_many_arguments)]
pub fn pocket_round(
    flat: &Region,
    tool: &Tool,
    stock: &Stock,
    how: &Cutting,
    direction: Direction,
    chord: Option<f64>,
    setup: SetupId,
    id: ToolId,
) -> Result<Path, OpsError> {
    let r = flat_radius(tool, how)?;
    // A tolerance too small to change the radius it is added to is none.
    if chord.is_some_and(|c| !(positive(c) && r + c > r)) {
        return Err(OpsError::Chord);
    }
    let outline = flat.outline();

    // How far inside the walls each loop runs, innermost first, and the
    // loops that run there.
    let mut rings: Vec<(f64, Vec<Vec<[f64; 2]>>)> = Vec::new();
    if flat.is_convex() {
        let deepest = deepest(outline);
        if deepest <= r + EPS {
            return Err(OpsError::NoRoom);
        }
        for by in loops(r, how.stepover, deepest) {
            rings.push((by, vec![inset(outline, by)]));
        }
    } else {
        // A loop cuts everything from itself to a radius farther in, so
        // loops a radius apart or less leave nothing between them. A
        // chord no longer than the radius leaves nothing between itself
        // and its arc.
        let (step, chord) = (how.stepover.min(r), chord.map(|c| c.min(r)));
        for k in 0.. {
            let by = r + k as f64 * step;
            let at = offset(outline, by, ToolSide::Inside, chord)?;
            if at.is_empty() {
                break;
            }
            rings.push((by, at));
        }
        if rings.is_empty() {
            return Err(OpsError::NoRoom);
        }
        rings.reverse();
    }

    let (lo, hi) = bounds(outline);
    let inside = grid(lo, hi, stock.cell()).filter(|&uv| depth_inside(outline, uv) >= 0.0);
    let mut clear = stands(flat, 0.0, tool, stock, inside)?;
    if !flat.is_convex() {
        // The straight way from one loop to the next may leave the
        // outline, but not the box round it.
        clear = clear.max(top(flat, 0.0, stock, grid(lo, hi, stock.cell())));
    }
    let travel = clear + how.lift;

    let mut path = Steps {
        on: flat,
        steps: Vec::new(),
    };
    for (by, at) in rings {
        for ring in at {
            let mut ring = from_nearest(ring, outline[0]);
            // Counter-clockwise seen from the tool puts the material on
            // the right of a cutter turning clockwise: a climb cut inside
            // a wall.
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
    use crate::tests::{dumbbell, endmill, findings, l_shape, leaning, round_blank, u_shape, HOW};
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

    /// The chord tolerance the floors that turn inward are cut with.
    const CHORD: f64 = 0.01;

    /// A floor on a leaning frame, 4 deep in a round blank.
    fn leaning_floor(outline: Vec<[f64; 2]>) -> (Region, Stock) {
        let (origin, u, v) = leaning();
        let flat = Region::new(origin, u, v, outline).expect("flat");
        let stock = round_blank(&flat, 30.0, 8.0, 4.0);
        (flat, stock)
    }

    /// Floors that turn inward: an L, a U, two squares joined by a neck
    /// the tool passes, and two joined by one it does not.
    fn floors() -> Vec<(Region, Stock)> {
        [l_shape(), u_shape(), dumbbell(4.0), dumbbell(2.0)]
            .into_iter()
            .map(leaning_floor)
            .collect()
    }

    fn cut_round(flat: &Region, stock: &Stock, how: &Cutting, direction: Direction) -> Path {
        let (setup, id) = ids();
        pocket_round(
            flat,
            &endmill(6.0),
            stock,
            how,
            direction,
            Some(CHORD),
            setup,
            id,
        )
        .expect("path")
    }

    /// Where each loop of a path goes, its start first and last, and
    /// whether it is cut with the tool's flank.
    fn rings(flat: &Region, path: &Path) -> Vec<(Vec<[f64; 2]>, bool)> {
        let mut rings = Vec::new();
        let mut i = 0;
        while i < path.steps.len() {
            assert_eq!(path.steps[i].motion, Motion::Reposition);
            let start = flat.locate(path.steps[i].pose.tip).0;
            let mut j = i + 1;
            let mut ring = Vec::new();
            while path.steps[j].motion != Motion::Reposition {
                let (uv, h) = flat.locate(path.steps[j].pose.tip);
                assert!(h.abs() < 1e-9, "cut at the floor");
                ring.push(uv);
                j += 1;
            }
            let apart = |a: [f64; 2]| (a[0] - start[0]).abs().max((a[1] - start[1]).abs());
            assert!(apart(ring[0]) < 1e-9, "straight down");
            assert!(apart(ring[ring.len() - 1]) < 1e-9, "the loop closes");
            assert!(
                apart(flat.locate(path.steps[j].pose.tip).0) < 1e-9,
                "straight up"
            );
            let flank = matches!(
                path.steps[j - 1].motion,
                Motion::Cut {
                    contact: Contact::Flank,
                    ..
                }
            );
            rings.push((ring, flank));
            i = j + 1;
        }
        rings
    }

    /// Twice the area a loop goes round.
    fn area(ring: &[[f64; 2]]) -> f64 {
        ring.windows(2)
            .map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1])
            .sum()
    }

    #[test]
    fn in_a_floor_that_turns_inward_the_tools_centre_never_comes_nearer_a_wall_than_its_radius() {
        for (flat, stock) in floors() {
            for direction in [Direction::Climb, Direction::Conventional] {
                let path = cut_round(&flat, &stock, &HOW, direction);
                assert!(path.steps.iter().all(|s| s.pose.axis == flat.axis()));
                for (ring, _) in rings(&flat, &path) {
                    for w in ring.windows(2) {
                        // Along each move, not only at its ends.
                        for i in 0..=8 {
                            let t = i as f64 / 8.0;
                            let uv = [
                                w[0][0] + (w[1][0] - w[0][0]) * t,
                                w[0][1] + (w[1][1] - w[0][1]) * t,
                            ];
                            let off = depth_inside(flat.outline(), uv);
                            assert!(off >= 3.0 - 1e-9, "{uv:?} is {off} off");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_cut_clears_all_the_tool_can_reach_of_a_floor_that_turns_inward_and_leaves_the_walls() {
        let tool = endmill(6.0);
        for (flat, stock) in floors() {
            // Where the tool's centre may be: within the loops along the
            // walls.
            let may = offset(flat.outline(), 3.0, ToolSide::Inside, Some(CHORD)).expect("loops");
            // At the radius, and at the widest stepover there is.
            for stepover in [3.0, 6.0] {
                let how = Cutting { stepover, ..HOW };
                let path = cut_round(&flat, &stock, &how, Direction::Climb);
                let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
                let axis = flat.axis();
                let (mut cleared, mut kept) = (0, 0);
                for uv in grid([-26.0, -14.0], [26.0, 16.0], 0.5) {
                    let base = flat.at(uv, -3.0);
                    if stock.top_above(base, axis) < 7.0 - 1e-6 {
                        continue;
                    }
                    let top = after.top_above(base, axis);
                    // How far the nearest place the centre may be is.
                    let away = may
                        .iter()
                        .map(|ring| (-depth_inside(ring, uv)).max(0.0))
                        .fold(f64::INFINITY, f64::min);
                    if away <= 3.0 - 0.05 {
                        assert!((top - 3.0).abs() < 1e-6, "{uv:?} stands {top}");
                        cleared += 1;
                    } else if depth_inside(flat.outline(), uv) <= -0.01 {
                        assert!((top - 7.0).abs() < 1e-6, "the wall at {uv:?} stands {top}");
                    } else if away >= 3.0 + 0.05 {
                        // Inside the walls and out of the tool's reach.
                        assert!((top - 7.0).abs() < 1e-6, "{uv:?} stands {top}");
                        kept += 1;
                    }
                }
                assert!(cleared > 800 && kept > 0, "{cleared} {kept}");
            }
        }
    }

    #[test]
    fn a_path_over_a_floor_that_turns_inward_gouges_nothing_and_travels_through_no_material() {
        for (flat, stock) in floors() {
            for direction in [Direction::Climb, Direction::Conventional] {
                let path = cut_round(&flat, &stock, &HOW, direction);
                // The part is the blank less everything over the floor.
                let blank = stock.blank().clone();
                let part = |p: P3| blank.distance(p).max(-flat.distance_above(p));
                assert_eq!(findings(&part, &endmill(6.0), &stock, &path), vec![]);
            }
        }
    }

    #[test]
    fn every_loop_of_a_climb_cut_goes_counter_clockwise_and_of_a_conventional_one_clockwise() {
        for (flat, stock) in floors() {
            let climb = rings(&flat, &cut_round(&flat, &stock, &HOW, Direction::Climb));
            let conventional = rings(
                &flat,
                &cut_round(&flat, &stock, &HOW, Direction::Conventional),
            );
            assert_eq!(climb.len(), conventional.len());
            for ((a, _), (b, _)) in climb.iter().zip(&conventional) {
                assert!(area(a) > 0.0 && area(b) < 0.0);
                assert_eq!(a[0], b[0], "from the same start");
                assert!((area(a) + area(b)).abs() < 1e-9, "the same loop");
            }
        }
    }

    #[test]
    fn loops_are_cut_wherever_one_fits_the_innermost_first_and_those_along_the_walls_last() {
        // A neck 8 wide lets a tool of 6 through along the walls. A
        // stepover farther in it fits each square and not the neck.
        let (flat, stock) = leaning_floor(dumbbell(4.0));
        let found = rings(&flat, &cut_round(&flat, &stock, &HOW, Direction::Climb));
        let depths: Vec<f64> = found
            .iter()
            .map(|(ring, _)| {
                ring.iter()
                    .map(|&uv| depth_inside(flat.outline(), uv))
                    .fold(f64::INFINITY, f64::min)
            })
            .collect();
        assert_eq!(depths.len(), 3);
        assert!((depths[0] - 6.0).abs() < 1e-9 && (depths[1] - 6.0).abs() < 1e-9);
        assert!((depths[2] - 3.0).abs() < 1e-9);
        assert_eq!(
            found.iter().map(|(_, flank)| *flank).collect::<Vec<_>>(),
            [false, false, true]
        );
        // Which side of the neck a loop is on.
        let side = |ring: &[[f64; 2]]| ring[0][0];
        assert!(side(&found[0].0) < 0.0 && side(&found[1].0) > 0.0);

        // A neck 4 wide parts the squares for it altogether: two loops
        // along the walls, each with its own inside it.
        let (flat, stock) = leaning_floor(dumbbell(2.0));
        let found = rings(&flat, &cut_round(&flat, &stock, &HOW, Direction::Climb));
        assert_eq!(
            found.iter().map(|(_, flank)| *flank).collect::<Vec<_>>(),
            [false, false, true, true]
        );
        assert!(side(&found[2].0) < 0.0 && side(&found[3].0) > 0.0);
    }

    #[test]
    fn inside_an_outline_that_turns_inward_loops_lie_no_farther_apart_than_the_radius() {
        let (flat, stock) = leaning_floor(u_shape());
        let depths = |stepover: f64| -> Vec<f64> {
            let how = Cutting { stepover, ..HOW };
            rings(&flat, &cut_round(&flat, &stock, &how, Direction::Climb))
                .iter()
                .map(|(ring, _)| depth_inside(flat.outline(), ring[0]))
                .collect()
        };
        // The foot is 8 across and the arms 10: one loop at the radius,
        // and with a stepover of 1 another in each arm and the foot.
        assert_eq!(depths(6.0).len(), 1);
        assert_eq!(depths(3.0).len(), 1);
        let fine = depths(1.5);
        assert!(fine.len() > 1);
        assert!(fine.windows(2).all(|w| w[0] >= w[1] - 1e-9));
        assert!((fine[fine.len() - 1] - 3.0).abs() < 1e-9);
    }

    #[test]
    fn the_tool_travels_between_loops_above_what_stands_outside_the_floor() {
        // A blank 10 over the floor, cleared to 2 over it: 10 still
        // stands between the squares, either side of a neck the tool
        // does not pass.
        let (origin, u, v) = leaning();
        let flat = Region::new(origin, u, v, dumbbell(2.0)).expect("flat");
        let raised = Region::new(flat.at([0.0, 0.0], 2.0), u, v, dumbbell(2.0)).expect("raised");
        let blank = round_blank(&flat, 30.0, 8.0, 10.0);
        let tool = endmill(6.0);
        let first = cut_round(&raised, &blank, &HOW, Direction::Climb);
        let stock = blank.cut(&Silhouette::of(&tool), &first).expect("cut");
        let path = cut_round(&flat, &stock, &HOW, Direction::Climb);
        for s in &path.steps {
            if s.motion == Motion::Reposition {
                assert!((flat.locate(s.pose.tip).1 - 15.0).abs() < 1e-6);
            }
        }
        let whole = stock.blank().clone();
        let part = |p: P3| whole.distance(p).max(-flat.distance_above(p));
        assert_eq!(findings(&part, &tool, &stock, &path), vec![]);
    }

    #[test]
    fn a_floor_that_turns_inward_needs_a_chord_tolerance_and_one_that_does_not_needs_none() {
        let (flat, stock) = leaning_floor(l_shape());
        let (setup, id) = ids();
        let tool = endmill(6.0);
        let plan = |flat: &Region, stock: &Stock, chord| {
            pocket_round(flat, &tool, stock, &HOW, Direction::Climb, chord, setup, id)
        };
        assert_eq!(
            pocket(&flat, &tool, &stock, &HOW, Direction::Climb, setup, id),
            Err(OpsError::Chord)
        );
        for chord in [None, Some(0.0), Some(-0.01), Some(f64::NAN), Some(1e-300)] {
            assert_eq!(
                plan(&flat, &stock, chord),
                Err(OpsError::Chord),
                "{chord:?}"
            );
        }
        assert!(plan(&flat, &stock, Some(CHORD)).is_ok());
        // A tighter tolerance goes round the corner in more chords.
        let steps = |chord: f64| plan(&flat, &stock, Some(chord)).expect("path").steps.len();
        assert!(steps(0.001) > steps(0.01) && steps(0.01) > steps(0.1));

        let (flat, stock) = leaning_case();
        assert_eq!(
            plan(&flat, &stock, Some(CHORD)),
            pocket(&flat, &tool, &stock, &HOW, Direction::Climb, setup, id),
            "it changes nothing"
        );
        assert_eq!(plan(&flat, &stock, Some(0.0)), Err(OpsError::Chord));
    }

    #[test]
    fn a_floor_that_turns_inward_and_the_tool_does_not_fit_or_that_crosses_itself_is_refused() {
        let (flat, stock) = leaning_floor(l_shape());
        let (setup, id) = ids();
        let plan = |flat: &Region, dia: f64| {
            pocket_round(
                flat,
                &endmill(dia),
                &stock,
                &HOW,
                Direction::Climb,
                Some(CHORD),
                setup,
                id,
            )
        };
        // The arms are 8 wide. A tool wider than that still fits where
        // they meet, across from the corner that turns inward, until it
        // is as wide as the largest circle there.
        let widest = 16.0 * (2.0 - 2.0_f64.sqrt());
        assert_eq!(plan(&flat, widest + 0.01), Err(OpsError::NoRoom));
        assert!(plan(&flat, widest - 0.01).is_ok());
        assert!(plan(&flat, 7.5).is_ok());
        let (origin, u, v) = leaning();
        let bow = vec![[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 12.0]];
        let crossed = Region::new(origin, u, v, bow).expect("flat");
        assert_eq!(plan(&crossed, 4.0), Err(OpsError::Crosses));
    }
}
