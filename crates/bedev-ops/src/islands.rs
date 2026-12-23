//! Regions with islands left out of them, pocketed and faced.

use bedev_math::P3;
use bedev_path::{Contact, Motion, Path, SetupId, ToolId};
use bedev_stock::Stock;
use bedev_surface::Region;
use bedev_tool::Silhouette;

use crate::outline::{bounds, depth_inside, depth_within, distance_outside, grid, offset_within};
use crate::tests::{endmill, findings, leaning, round_blank, HOW};
use crate::{face, pocket_round, Cutting, Direction, OpsError};

/// The chord tolerance the floors are cut with.
const CHORD: f64 = 0.01;

fn block(lo: [f64; 2], hi: [f64; 2]) -> Vec<[f64; 2]> {
    vec![lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]]
}

/// A floor 40 by 28 on a leaning frame, 4 deep in a round blank, with
/// these islands left out of it.
fn floor(islands: Vec<Vec<[f64; 2]>>) -> (Region, Stock) {
    let (origin, u, v) = leaning();
    let flat = Region::new(origin, u, v, block([-20.0, -14.0], [20.0, 14.0]))
        .expect("flat")
        .less(islands)
        .expect("islands");
    let stock = round_blank(&flat, 30.0, 8.0, 4.0);
    (flat, stock)
}

/// A post in the middle the tool passes all round.
fn post() -> Vec<Vec<[f64; 2]>> {
    vec![block([-4.0, -4.0], [4.0, 4.0])]
}

/// A post 4 from one wall, where a tool of 6 does not pass.
fn near() -> Vec<Vec<[f64; 2]>> {
    vec![block([-4.0, 3.0], [4.0, 10.0])]
}

/// Floors with islands: one post, one near a wall, two the tool passes
/// between and a three-sided one, and two it does not pass between.
fn floors() -> Vec<(Region, Stock)> {
    [
        post(),
        near(),
        vec![
            block([-13.0, -8.5], [-6.0, 2.5]),
            vec![[2.0, -6.0], [12.0, -4.0], [5.0, 7.0]],
        ],
        vec![
            block([-9.0, -5.0], [-2.0, 5.0]),
            block([2.0, -5.0], [9.0, 5.0]),
        ],
    ]
    .into_iter()
    .map(floor)
    .collect()
}

fn cut(flat: &Region, stock: &Stock, how: &Cutting, direction: Direction) -> Path {
    pocket_round(
        flat,
        &endmill(6.0),
        stock,
        how,
        direction,
        Some(CHORD),
        SetupId(0),
        ToolId(1),
    )
    .expect("path")
}

/// Each cutting move of a path across a region: where it begins and ends
/// and what it is cut with. The moves that come down onto a loop are
/// left out.
pub(crate) fn cuts(flat: &Region, path: &Path) -> Vec<([f64; 2], [f64; 2], Contact)> {
    let at: Vec<[f64; 2]> = path
        .steps
        .iter()
        .map(|s| flat.locate(s.pose.tip).0)
        .collect();
    (1..at.len())
        .filter_map(|i| match path.steps[i].motion {
            Motion::Cut { contact, .. } if path.steps[i - 1].motion != Motion::Reposition => {
                Some((at[i - 1], at[i], contact))
            }
            _ => None,
        })
        .collect()
}

/// How far a point is from the nearest place a tool's centre may be,
/// when the paths that bound those places are these.
pub(crate) fn away(may: &[Vec<[f64; 2]>], uv: [f64; 2]) -> f64 {
    let area = |ring: &[[f64; 2]]| -> f64 {
        (0..ring.len())
            .map(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum()
    };
    let round = |ccw: bool| {
        may.iter()
            .filter(|ring| (area(ring) > 0.0) == ccw && depth_inside(ring, uv) > 0.0)
            .count()
    };
    if round(true) == round(false) + 1 {
        return 0.0;
    }
    may.iter()
        .map(|ring| depth_inside(ring, uv).abs())
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn the_tools_centre_never_comes_nearer_a_wall_or_an_island_than_its_radius() {
    for (flat, stock) in floors() {
        for (direction, leave) in [
            (Direction::Climb, None),
            (Direction::Conventional, None),
            (Direction::Climb, Some(0.5)),
        ] {
            let how = Cutting {
                leave,
                leave_wall: leave,
                ..HOW
            };
            let path = cut(&flat, &stock, &how, direction);
            assert!(path.steps.iter().all(|s| s.pose.axis == flat.axis()));
            let clear = 3.0 + leave.unwrap_or(0.0);
            let moves = cuts(&flat, &path);
            assert!(moves.len() > 20);
            for (a, b, _) in moves {
                // Along each move, not only at its ends.
                for i in 0..=8 {
                    let t = i as f64 / 8.0;
                    let uv = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                    let off = depth_within(flat.outline(), flat.islands(), uv);
                    assert!(off >= clear - 1e-9, "{uv:?} is {off} off");
                }
            }
            for s in &path.steps {
                assert!(flat.locate(s.pose.tip).1 >= leave.unwrap_or(0.0) - 1e-9);
            }
        }
    }
}

#[test]
fn the_cut_clears_all_the_tool_can_reach_and_leaves_the_islands_and_the_walls_standing() {
    let tool = endmill(6.0);
    for (flat, stock) in floors() {
        let may = offset_within(flat.outline(), flat.islands(), 3.0, Some(CHORD)).expect("loops");
        for stepover in [3.0, 6.0] {
            let how = Cutting { stepover, ..HOW };
            let path = cut(&flat, &stock, &how, Direction::Climb);
            let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
            let axis = flat.axis();
            let (mut cleared, mut island, mut kept) = (0, 0, 0);
            for uv in grid([-24.0, -18.0], [24.0, 18.0], 0.5) {
                let base = flat.at(uv, -3.0);
                if stock.top_above(base, axis) < 7.0 - 1e-6 {
                    continue;
                }
                let top = after.top_above(base, axis);
                let inside = depth_within(flat.outline(), flat.islands(), uv);
                let away = away(&may, uv);
                if away <= 3.0 - 0.05 {
                    assert!((top - 3.0).abs() < 1e-6, "{uv:?} stands {top}");
                    cleared += 1;
                } else if inside <= -0.01 {
                    // An island or the wall, as high as it stood.
                    assert!((top - 7.0).abs() < 1e-6, "{uv:?} stands {top}");
                    island += usize::from(depth_inside(flat.outline(), uv) > 0.0);
                } else if away >= 3.0 + 0.05 {
                    // Inside the walls and out of the tool's reach.
                    assert!((top - 7.0).abs() < 1e-6, "{uv:?} stands {top}");
                    kept += 1;
                }
            }
            assert!(
                cleared > 2000 && island > 100 && kept > 0,
                "{cleared} {island} {kept}"
            );
        }
    }
}

#[test]
fn a_path_over_a_floor_with_islands_gouges_nothing_and_travels_through_no_material() {
    for (flat, stock) in floors() {
        for direction in [Direction::Climb, Direction::Conventional] {
            let path = cut(&flat, &stock, &HOW, direction);
            // The part is the blank less everything over the floor, and
            // nothing is over an island.
            let blank = stock.blank().clone();
            let part = |p: P3| blank.distance(p).max(-flat.distance_above(p));
            assert_eq!(findings(&part, &endmill(6.0), &stock, &path), vec![]);
            // The tool travels over the islands, not through them.
            for s in &path.steps {
                if s.motion == Motion::Reposition {
                    assert!((flat.locate(s.pose.tip).1 - 9.0).abs() < 1e-6);
                }
            }
        }
    }
}

#[test]
fn a_climb_cut_has_the_wall_on_its_right_round_an_island_as_along_the_outline() {
    for (flat, stock) in floors() {
        for direction in [Direction::Climb, Direction::Conventional] {
            let path = cut(&flat, &stock, &HOW, direction);
            // The moves with the tool's side on a wall. Seen from the
            // tool, a climb cut has the wall on the right of the way it
            // goes.
            let side = match direction {
                Direction::Climb => 1.0,
                Direction::Conventional => -1.0,
            };
            let (mut along_outline, mut round_island) = (0, 0);
            for (a, b, contact) in cuts(&flat, &path) {
                if contact != Contact::Flank {
                    continue;
                }
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let len = (dx * dx + dy * dy).sqrt();
                // Too short a move to say which way it goes.
                if len < 0.05 {
                    continue;
                }
                let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
                let right = [dy / len * side, -dx / len * side];
                let touch = [mid[0] + right[0] * 3.0, mid[1] + right[1] * 3.0];
                // A chord cut short where two loops meet touches some
                // way along from its middle, and no chord here is as
                // long as half a millimetre.
                let off = depth_within(flat.outline(), flat.islands(), touch);
                assert!(off.abs() <= 0.5, "{mid:?}: {off}");
                if depth_inside(flat.outline(), touch).abs() <= 0.5 {
                    along_outline += 1;
                } else {
                    round_island += 1;
                }
            }
            assert!(along_outline >= 4 && round_island >= 3);
        }
    }
    // Round a post the tool passes all round, a climb cut goes
    // clockwise, and counter-clockwise along the outline.
    let (flat, stock) = floor(post());
    let path = cut(&flat, &stock, &HOW, Direction::Climb);
    let (mut outline, mut island) = (0.0, 0.0);
    for (a, b, contact) in cuts(&flat, &path) {
        if contact == Contact::Flank {
            let turn = a[0] * b[1] - b[0] * a[1];
            if a[0].abs().max(a[1].abs()) < 8.0 {
                island += turn;
            } else {
                outline += turn;
            }
        }
    }
    assert!(outline > 0.0 && island < 0.0, "{outline} {island}");
}

#[test]
fn what_stands_between_an_island_and_a_wall_the_tool_cannot_pass_is_left_and_the_rest_is_cut() {
    let (flat, stock) = floor(near());
    let tool = endmill(6.0);
    let path = cut(&flat, &stock, &HOW, Direction::Climb);
    let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
    let axis = flat.axis();
    // The neck is 4 wide, from the island's top at 10 to the wall at 14,
    // and the island 8 long. Its middle stands as high as the blank.
    for uv in grid([-0.5, 10.25], [0.5, 13.75], 0.25) {
        let top = after.top_above(flat.at(uv, -3.0), axis);
        assert!((top - 7.0).abs() < 1e-6, "{uv:?} stands {top}");
    }
    // Either side of the island and under it the floor is cut.
    for uv in [
        [-12.0, 6.0],
        [12.0, 6.0],
        [0.0, -2.0],
        [-8.0, 11.0],
        [8.0, 11.0],
    ] {
        let top = after.top_above(flat.at(uv, -3.0), axis);
        assert!((top - 3.0).abs() < 1e-6, "{uv:?} stands {top}");
    }
    let blank = stock.blank().clone();
    let part = |p: P3| blank.distance(p).max(-flat.distance_above(p));
    assert_eq!(findings(&part, &tool, &stock, &path), vec![]);
    // What is left is found as leftover: the neck, which stands 4 from
    // the floor to the blank's top between the island and the wall, and
    // the floor's four corners.
    let left = bedev_verify::leftover(&part, &after, 0.01, 4).expect("measured");
    let deepest = left.deepest.expect("something stands");
    let (uv, _) = flat.locate(deepest.at);
    assert!(uv[0].abs() < 4.5 && uv[1] > 9.5, "{uv:?}");
    assert!(
        deepest.thickness > 3.9 && deepest.thickness <= 4.0 + 1e-6,
        "{deepest}"
    );
    // The neck is 8 by 4 by 4, and each corner holds what a round tool
    // leaves of a square of its radius.
    let neck = 8.0 * 4.0 * 4.0;
    let corners = 4.0 * 4.0 * (9.0 - 2.25 * std::f64::consts::PI);
    assert!(
        (left.volume - neck - corners).abs() < 0.15 * (neck + corners),
        "{} for {}",
        left.volume,
        neck + corners
    );
    println!(
        "leftover: {} cells, {:.1} cubic mm, {deepest}",
        left.cells, left.volume
    );
}

#[test]
fn a_floor_with_islands_needs_a_chord_and_room_for_the_tool() {
    let (flat, stock) = floor(post());
    let plan = |flat: &Region, dia: f64, chord| {
        pocket_round(
            flat,
            &endmill(dia),
            &stock,
            &HOW,
            Direction::Climb,
            chord,
            SetupId(0),
            ToolId(1),
        )
    };
    assert_eq!(plan(&flat, 6.0, None), Err(OpsError::Chord));
    assert!(plan(&flat, 6.0, Some(CHORD)).is_ok());
    // 10 stands between the post and the nearer walls.
    assert!(plan(&flat, 9.9, Some(CHORD)).is_ok());
    assert_eq!(plan(&flat, 16.5, Some(CHORD)), Err(OpsError::NoRoom));
}

/// The path that faces a region, with the HOW choices.
fn faced(flat: &Region, stock: &Stock, how: &Cutting) -> Path {
    face(flat, &endmill(6.0), stock, how, SetupId(0), ToolId(1)).expect("path")
}

#[test]
fn a_face_stops_with_the_tools_side_on_an_island_lifts_over_it_and_leaves_it_standing() {
    let tool = endmill(6.0);
    let (origin, u, v) = leaning();
    for islands in [
        post(),
        near(),
        vec![vec![[2.0, -6.0], [12.0, -4.0], [5.0, 7.0]]],
    ] {
        let flat = Region::new(origin, u, v, block([-20.0, -14.0], [20.0, 14.0]))
            .expect("flat")
            .less(islands)
            .expect("islands");
        let stock = round_blank(&flat, 34.0, 10.0, 1.5);
        for stepover in [3.0, 5.0] {
            let how = Cutting { stepover, ..HOW };
            let path = faced(&flat, &stock, &how);
            assert!(path.steps.iter().all(|s| s.pose.axis == flat.axis()));
            // No cut brings the tool's side into an island.
            let at: Vec<([f64; 2], f64)> =
                path.steps.iter().map(|s| flat.locate(s.pose.tip)).collect();
            let mut lifts = 0;
            for i in 1..at.len() {
                let ((a, _), (b, h)) = (at[i - 1], at[i]);
                match path.steps[i].motion {
                    Motion::Reposition => {
                        lifts += 1;
                        assert!((h - 6.5).abs() < 1e-6, "a lift above the stock");
                    }
                    Motion::Cut { .. } => {
                        assert!(h.abs() < 1e-9, "cut at the plane");
                        for k in 0..=16 {
                            let t = k as f64 / 16.0;
                            let uv = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                            for island in flat.islands() {
                                let off = distance_outside(island, uv);
                                assert!(off >= 3.0 - 1e-9, "{uv:?} is {off} off");
                            }
                        }
                    }
                }
            }
            assert!(lifts > 6, "the tool lifts over the island");

            // The part keeps what stands on the island, as high as the
            // blank, and nothing else above the plane.
            let blank = stock.blank().clone();
            let level = flat.clone();
            let part = move |p: P3| {
                let (uv, height) = level.locate(p);
                let island = level
                    .islands()
                    .iter()
                    .map(|island| distance_outside(island, uv))
                    .fold(f64::INFINITY, f64::min);
                blank.distance(p).max(height.min(island))
            };
            assert_eq!(findings(&part, &tool, &stock, &path), vec![]);

            // Every row that passes the island is cut up to it, so all
            // that is a radius or more beside it is at the plane, and so
            // is all that is the tool's width or more above or below it,
            // where no row that reaches it meets the island.
            let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
            let (mut cleared, mut stands) = (0, 0);
            for uv in grid([-19.95, -13.95], [19.95, 13.95], 0.5) {
                let top = after.top_above(flat.at(uv, -5.0), flat.axis());
                let (mut beside, mut beyond) = (f64::INFINITY, f64::INFINITY);
                let mut inside = f64::INFINITY;
                for island in flat.islands() {
                    let (lo, hi) = bounds(island);
                    beside = beside.min((lo[0] - uv[0]).max(uv[0] - hi[0]));
                    beyond = beyond.min((lo[1] - uv[1]).max(uv[1] - hi[1]));
                    inside = inside.min(distance_outside(island, uv));
                }
                if inside <= -0.05 {
                    assert!((top - 6.5).abs() < 1e-6, "the island at {uv:?}: {top}");
                    stands += 1;
                } else if beside >= 3.0 + 0.05 || beyond >= 6.0 + 0.05 {
                    assert!((top - 5.0).abs() < 1e-6, "{uv:?}: {top}");
                    cleared += 1;
                }
            }
            assert!(cleared > 2000 && stands > 80, "{cleared} {stands}");
        }
    }
}
