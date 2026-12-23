//! Outlines with arcs in them, pocketed, faced and gone round.

use bedev_math::{Portable, P3};
use bedev_path::{Motion, Path, SetupId, ToolId};
use bedev_stock::Stock;
use bedev_surface::{Edge, Extrude, Outline, Region, ToolSide};
use bedev_tool::Silhouette;

use crate::curved::{depth_within, offset_within};
use crate::islands::{away, cuts};
use crate::outline::grid;
use crate::tests::{endmill, findings, leaning, round_blank, HOW};
use crate::{face, pocket_entered, side, Cutting, Direction, Entry, OpsError, Pass};

/// The chord tolerance the paths are planned with.
const CHORD: f64 = 0.01;

const PASS: Pass = Pass {
    feed: 800.0,
    plunge: 300.0,
    lift: 5.0,
    stepdown: 10.0,
    leave: None,
};

fn ccw(centre: [f64; 2]) -> Edge {
    Edge::Arc { centre, ccw: true }
}

/// A circle of radius 12 about the origin.
pub(crate) fn circle() -> Outline {
    Outline::circle([0.0, 0.0], 12.0)
}

/// A slot 14 wide with a half circle at each end, about -8 0 and 8 0.
fn slot() -> Outline {
    Outline::new(
        vec![[-8.0, -7.0], [8.0, -7.0], [8.0, 7.0], [-8.0, 7.0]],
        vec![Edge::Line, ccw([8.0, 0.0]), Edge::Line, ccw([-8.0, 0.0])],
    )
    .expect("a slot")
}

/// A rectangle 30 by 20 about the origin whose corners are rounded to
/// this radius.
pub(crate) fn filleted(r: f64) -> Outline {
    let (x, y) = (15.0, 10.0);
    Outline::new(
        vec![
            [-x + r, -y],
            [x - r, -y],
            [x, -y + r],
            [x, y - r],
            [x - r, y],
            [-x + r, y],
            [-x, y - r],
            [-x, -y + r],
        ],
        vec![
            Edge::Line,
            ccw([x - r, -y + r]),
            Edge::Line,
            ccw([x - r, y - r]),
            Edge::Line,
            ccw([-x + r, y - r]),
            Edge::Line,
            ccw([-x + r, -y + r]),
        ],
    )
    .expect("a rounded rectangle")
}

/// A half circle of radius 11 on its straight side, which lies along the
/// first direction 4 below the origin.
fn d_shape() -> Outline {
    Outline::new(
        vec![[-11.0, -4.0], [11.0, -4.0]],
        vec![Edge::Line, ccw([0.0, -4.0])],
    )
    .expect("a D")
}

/// A rectangle 30 by 20 about the origin with a round bite of radius 6
/// out of the middle of its far side: an arc that turns inward.
fn bitten() -> Outline {
    Outline::new(
        vec![
            [-15.0, -10.0],
            [15.0, -10.0],
            [15.0, 10.0],
            [6.0, 10.0],
            [-6.0, 10.0],
            [-15.0, 10.0],
        ],
        vec![
            Edge::Line,
            Edge::Line,
            Edge::Line,
            Edge::Arc {
                centre: [0.0, 10.0],
                ccw: false,
            },
            Edge::Line,
            Edge::Line,
        ],
    )
    .expect("a bitten rectangle")
}

/// A floor on a leaning frame, 4 deep in a round blank, with these
/// islands left out of it.
pub(crate) fn floor(outline: Outline, islands: Vec<Outline>) -> (Region, Stock) {
    let (origin, u, v) = leaning();
    let flat = Region::of(origin, u, v, outline)
        .expect("flat")
        .without(islands)
        .expect("islands");
    let stock = round_blank(&flat, 30.0, 8.0, 4.0);
    (flat, stock)
}

/// Floors with arcs: a circle, a slot, a D, a rectangle rounded wider
/// than the tool and one rounded narrower, one an arc turns into, a
/// circle with a round post off its middle and a rounded rectangle with
/// a post that has corners.
pub(crate) fn floors() -> Vec<(Region, Stock)> {
    let post = Outline::polygon(vec![[-9.5, -3.0], [-3.5, -3.0], [-3.5, 3.0], [-9.5, 3.0]]);
    vec![
        floor(circle(), vec![]),
        floor(slot(), vec![]),
        floor(d_shape(), vec![]),
        floor(filleted(5.0), vec![]),
        floor(filleted(2.0), vec![]),
        floor(bitten(), vec![]),
        floor(
            Outline::circle([0.0, 0.0], 14.0),
            vec![Outline::circle([2.0, 1.0], 3.0)],
        ),
        floor(filleted(5.0), vec![post]),
    ]
}

fn pocketed(flat: &Region, stock: &Stock, how: &Cutting, direction: Direction) -> Path {
    plan(flat, stock, how, direction, Entry::Plunge).expect("path")
}

fn plan(
    flat: &Region,
    stock: &Stock,
    how: &Cutting,
    direction: Direction,
    entry: Entry,
) -> Result<Path, OpsError> {
    pocket_entered(
        flat,
        &endmill(6.0),
        stock,
        how,
        direction,
        Some(CHORD),
        entry,
        SetupId(0),
        ToolId(1),
    )
}

/// How far inside a floor a point is, measured to its true walls.
fn inside(flat: &Region, uv: [f64; 2]) -> f64 {
    depth_within(flat.true_outline(), flat.true_islands(), uv)
}

#[test]
fn a_pockets_tool_never_comes_nearer_a_true_wall_than_its_radius() {
    for (flat, stock) in floors() {
        for (direction, leave) in [
            (Direction::Climb, None),
            (Direction::Conventional, Some(0.5)),
        ] {
            let how = Cutting {
                leave,
                leave_wall: leave,
                ..HOW
            };
            let path = pocketed(&flat, &stock, &how, direction);
            assert!(path.steps.iter().all(|s| s.pose.axis == flat.axis()));
            assert!(flat.axis().z.abs() < 0.95, "the frame really leans");
            let clear = 3.0 + leave.unwrap_or(0.0);
            let moves = cuts(&flat, &path);
            assert!(moves.len() > 8);
            let mut nearest = f64::INFINITY;
            for (a, b, _) in moves {
                // Along each move, not only at its ends.
                for i in 0..=8 {
                    let t = f64::from(i) / 8.0;
                    let uv = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                    let off = inside(&flat, uv);
                    assert!(off >= clear - 1e-9, "{uv:?} is {off} off");
                    nearest = nearest.min(off);
                }
            }
            // The loop along the walls is no farther off them than the
            // chords lie from their arc.
            assert!(nearest <= clear + CHORD + 1e-9, "{nearest}");
            for s in &path.steps {
                assert!(flat.locate(s.pose.tip).1 >= leave.unwrap_or(0.0) - 1e-9);
            }
        }
    }
}

#[test]
fn a_pocket_with_arcs_is_cleared_wherever_its_tool_reaches_and_its_true_walls_stand() {
    let tool = endmill(6.0);
    for (flat, stock) in floors() {
        let may = offset_within(flat.true_outline(), flat.true_islands(), 3.0, Some(CHORD))
            .expect("loops");
        let path = pocketed(&flat, &stock, &HOW, Direction::Climb);
        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        let axis = flat.axis();
        let (mut cleared, mut stands) = (0, 0);
        for uv in grid([-18.0, -18.0], [18.0, 18.0], 0.5) {
            let base = flat.at(uv, -3.0);
            if stock.top_above(base, axis) < 7.0 - 1e-6 {
                continue;
            }
            let top = after.top_above(base, axis);
            let away = away(&may, uv);
            if away <= 3.0 - 0.05 {
                assert!((top - 3.0).abs() < 1e-6, "{uv:?} stands {top}");
                cleared += 1;
            } else if inside(&flat, uv) <= -0.01 {
                // A wall or an island, as high as it stood.
                assert!((top - 7.0).abs() < 1e-6, "{uv:?} stands {top}");
                stands += 1;
            } else if away >= 3.0 + 0.05 {
                // Inside the walls and out of the tool's reach.
                assert!((top - 7.0).abs() < 1e-6, "{uv:?} stands {top}");
            }
        }
        assert!(cleared > 400 && stands > 100, "{cleared} {stands}");
    }
}

#[test]
fn a_floor_rounded_no_tighter_than_the_tool_is_cleared_to_its_true_walls() {
    // Everywhere inside these the tool reaches: nothing is left but
    // what lies between an arc and its chords.
    let tool = endmill(6.0);
    for outline in [circle(), slot(), d_shape(), filleted(5.0)] {
        let rounded = outline.corners().len() != 2;
        let (flat, stock) = floor(outline, vec![]);
        let path = pocketed(&flat, &stock, &HOW, Direction::Climb);
        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        let axis = flat.axis();
        let mut cleared = 0;
        for uv in grid([-18.0, -18.0], [18.0, 18.0], 0.5) {
            // The D's two corners are sharp, and the tool does not
            // reach into them.
            let corner = !rounded && (uv[0].abs() - 11.0).phypot(uv[1] + 4.0) < 4.0;
            if inside(&flat, uv) >= 0.05 && !corner {
                let top = after.top_above(flat.at(uv, -3.0), axis);
                assert!((top - 3.0).abs() < 1e-6, "{uv:?} stands {top}");
                cleared += 1;
            }
        }
        assert!(cleared > 600, "{cleared}");
    }
}

#[test]
fn a_path_over_a_floor_with_arcs_gouges_nothing_against_the_true_part() {
    for (flat, stock) in floors() {
        let path = pocketed(&flat, &stock, &HOW, Direction::Conventional);
        // The part is the blank less everything over the floor, measured
        // from the floor's arcs themselves.
        let blank = stock.blank().clone();
        let part = |p: P3| blank.distance(p).max(-flat.distance_above(p));
        assert_eq!(findings(&part, &endmill(6.0), &stock, &path), vec![]);
    }
}

#[test]
fn a_round_bore_is_entered_down_a_helix_and_cleared_to_its_wall() {
    let (flat, stock) = floor(circle(), vec![]);
    let tool = endmill(6.0);
    let helix = Entry::Helix {
        angle: 3.0,
        diameter: 4.0,
    };
    let path = plan(&flat, &stock, &HOW, Direction::Climb, helix).expect("path");
    let mut laps = 0;
    for w in path.steps.windows(2) {
        let (Motion::Cut { .. }, Motion::Cut { .. }) = (w[0].motion, w[1].motion) else {
            continue;
        };
        let (a, ha) = flat.locate(w[0].pose.tip);
        let (b, hb) = flat.locate(w[1].pose.tip);
        laps += usize::from(hb < ha - 1e-9 && a != b);
        for i in 0..=8 {
            let t = f64::from(i) / 8.0;
            let uv = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            assert!(uv[0].phypot(uv[1]) <= 9.0 + 1e-9, "{uv:?}");
        }
    }
    assert!(laps > 20, "the tool comes down a slope: {laps}");
    let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
    for uv in grid([-13.0, -13.0], [13.0, 13.0], 0.5) {
        let far = uv[0].phypot(uv[1]);
        let top = after.top_above(flat.at(uv, -3.0), flat.axis());
        if far <= 12.0 - 0.05 {
            assert!((top - 3.0).abs() < 1e-6, "{uv:?} stands {top}");
        } else if far >= 12.0 + 0.01 {
            assert!((top - 7.0).abs() < 1e-6, "{uv:?} stands {top}");
        }
    }
    let blank = stock.blank().clone();
    let part = |p: P3| blank.distance(p).max(-flat.distance_above(p));
    assert_eq!(findings(&part, &tool, &stock, &path), vec![]);
}

#[test]
fn a_floor_with_an_arc_needs_a_chord_and_room_for_the_tool() {
    let (flat, stock) = floor(circle(), vec![]);
    let plan = |dia: f64, chord| {
        pocket_entered(
            &flat,
            &endmill(dia),
            &stock,
            &HOW,
            Direction::Climb,
            chord,
            Entry::Plunge,
            SetupId(0),
            ToolId(1),
        )
        .map(|_| ())
    };
    assert_eq!(plan(6.0, Some(CHORD)), Ok(()));
    assert_eq!(plan(6.0, None), Err(OpsError::Chord));
    assert_eq!(plan(24.0, Some(CHORD)), Err(OpsError::NoRoom));
    assert_eq!(plan(30.0, Some(CHORD)), Err(OpsError::NoRoom));
}

/// The walls of an outline on a leaning frame, from 2 to 6 above its
/// plane, and a round blank whose top is the walls' high end.
pub(crate) fn walls(outline: Outline, tool_side: ToolSide, reach: f64) -> (Extrude, Stock) {
    let (origin, u, v) = leaning();
    let walls = Extrude::of(origin, u, v, outline.clone(), 2.0, 6.0, tool_side).expect("walls");
    let floor = Region::of(walls.at([0.0, 0.0], 2.0), u, v, outline).expect("floor");
    (walls, round_blank(&floor, reach, 8.0, 4.0))
}

fn gone_round(walls: &Extrude, stock: &Stock, direction: Direction) -> Path {
    side(
        walls,
        &endmill(6.0),
        stock,
        &PASS,
        Some(CHORD),
        direction,
        SetupId(0),
        ToolId(1),
    )
    .expect("path")
}

/// Where the cutting moves that follow walls go, the start first and
/// last.
fn pass(walls: &Extrude, path: &Path) -> Vec<[f64; 2]> {
    path.steps[1..path.steps.len() - 1]
        .iter()
        .map(|s| walls.locate(s.pose.tip).0)
        .collect()
}

/// Walls with arcs and the tool on either side of them. Outside, the
/// blank is a little wider than the walls.
fn standing() -> Vec<(Extrude, Stock)> {
    vec![
        walls(circle(), ToolSide::Outside, 14.0),
        walls(circle(), ToolSide::Inside, 30.0),
        walls(slot(), ToolSide::Outside, 17.0),
        walls(slot(), ToolSide::Inside, 30.0),
        walls(filleted(5.0), ToolSide::Outside, 19.0),
        walls(filleted(2.0), ToolSide::Inside, 30.0),
        walls(bitten(), ToolSide::Outside, 19.0),
        walls(bitten(), ToolSide::Inside, 30.0),
        walls(d_shape(), ToolSide::Outside, 13.0),
    ]
}

#[test]
fn a_pass_round_walls_with_arcs_is_a_radius_from_the_true_walls_and_never_nearer() {
    for (walls, stock) in standing() {
        for direction in [Direction::Climb, Direction::Conventional] {
            let path = gone_round(&walls, &stock, direction);
            assert!(path.steps.iter().all(|s| s.pose.axis == walls.axis()));
            let outline = walls.true_outline();
            let at = pass(&walls, &path);
            assert!(at.len() > 4);
            for w in at.windows(2) {
                for i in 0..=8 {
                    let t = f64::from(i) / 8.0;
                    let uv = [
                        w[0][0] + (w[1][0] - w[0][0]) * t,
                        w[0][1] + (w[1][1] - w[0][1]) * t,
                    ];
                    let off = match walls.tool_side() {
                        ToolSide::Inside => outline.depth(uv),
                        ToolSide::Outside => -outline.depth(uv),
                    };
                    assert!(off >= 3.0 - 1e-9, "{uv:?} is {off} off");
                    assert!(off <= 3.0 + CHORD + 1e-9, "{uv:?} is {off} off");
                }
            }
        }
    }
}

#[test]
fn a_pass_round_a_circle_ends_every_move_on_one_circle_about_its_centre() {
    for (side, reach) in [(ToolSide::Outside, 14.0), (ToolSide::Inside, 30.0)] {
        let (walls, stock) = walls(Outline::circle([1.5, -2.0], 12.0), side, reach);
        let path = gone_round(&walls, &stock, Direction::Climb);
        let at = pass(&walls, &path);
        let far: Vec<f64> = at.iter().map(|p| (p[0] - 1.5).phypot(p[1] + 2.0)).collect();
        let (least, most) = far.iter().fold((f64::INFINITY, 0.0_f64), |(lo, hi), &d| {
            (lo.min(d), hi.max(d))
        });
        assert!(most - least < 1e-9, "{least} {most}");
        // Inside, the moves end a radius off the wall and bow away from
        // it between; outside they end off it by what keeps their
        // middles a radius from it.
        match side {
            ToolSide::Inside => assert!((least - 9.0).abs() < 1e-9, "{least}"),
            ToolSide::Outside => assert!(least > 15.0 && least <= 15.0 + CHORD, "{least}"),
        }
        // Every move is as long as every other, so the circle is one
        // arc to a machine that takes arcs.
        let step: Vec<f64> = at
            .windows(2)
            .map(|w| (w[1][0] - w[0][0]).phypot(w[1][1] - w[0][1]))
            .collect();
        for s in &step[1..step.len() - 1] {
            assert!((s - step[1]).abs() < 1e-9, "{s} {}", step[1]);
        }
        // All the way round, once.
        let mut turned = 0.0;
        for w in at.windows(2) {
            let (a, b) = (
                [w[0][0] - 1.5, w[0][1] + 2.0],
                [w[1][0] - 1.5, w[1][1] + 2.0],
            );
            turned += (a[0] * b[1] - a[1] * b[0]).patan2(a[0] * b[0] + a[1] * b[1]);
        }
        assert!((turned.abs() - 2.0 * std::f64::consts::PI).abs() < 1e-9);
    }
}

#[test]
fn a_pass_round_walls_with_arcs_cuts_to_them_and_gouges_nothing() {
    let tool = endmill(6.0);
    for (walls, stock) in standing() {
        let path = gone_round(&walls, &stock, Direction::Climb);
        let blank = stock.blank().clone();
        let part = |p: P3| blank.distance(p).max(-walls.distance_tool_side(p));
        assert_eq!(findings(&part, &tool, &stock, &path), vec![]);
        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        let outline = walls.true_outline();
        let (mut cut, mut kept) = (0, 0);
        for uv in grid([-22.0, -22.0], [22.0, 22.0], 0.5) {
            // From below the walls' low end, which is 2 above the plane.
            let base = walls.at(uv, 1.0);
            if stock.top_above(base, walls.axis()) < 5.0 - 1e-6 {
                continue;
            }
            let top = after.top_above(base, walls.axis());
            let off = match walls.tool_side() {
                ToolSide::Inside => outline.depth(uv),
                ToolSide::Outside => -outline.depth(uv),
            };
            if off <= -0.01 {
                // Behind the walls nothing is taken.
                assert!((top - 5.0).abs() < 1e-6, "{uv:?} stands {top}");
                kept += 1;
            } else if (0.05..=5.9).contains(&off) && near_the_pass(&walls, &path, uv) {
                assert!((top - 1.0).abs() < 1e-6, "{uv:?} stands {top}");
                cut += 1;
            }
        }
        assert!(cut > 100 && kept > 100, "{cut} {kept}");
    }
}

/// Whether a point is within the tool's radius, less a little, of where
/// its centre goes.
fn near_the_pass(walls: &Extrude, path: &Path, uv: [f64; 2]) -> bool {
    let at = pass(walls, path);
    at.windows(2)
        .any(|w| crate::outline::off_edge(uv, w[0], w[1]) <= 3.0 - 0.05)
}

#[test]
fn walls_with_an_arc_need_a_chord_whichever_side_the_tool_is_on() {
    for tool_side in [ToolSide::Inside, ToolSide::Outside] {
        let (walls, stock) = walls(slot(), tool_side, 30.0);
        let plan = |chord| {
            side(
                &walls,
                &endmill(6.0),
                &stock,
                &PASS,
                chord,
                Direction::Climb,
                SetupId(0),
                ToolId(1),
            )
            .map(|_| ())
        };
        assert_eq!(plan(None), Err(OpsError::Chord));
        assert_eq!(plan(Some(CHORD)), Ok(()));
    }
    // A slot too narrow for the tool has no pass inside it.
    let (walls, stock) = walls(slot(), ToolSide::Inside, 30.0);
    let wide = side(
        &walls,
        &endmill(14.0),
        &stock,
        &PASS,
        Some(CHORD),
        Direction::Climb,
        SetupId(0),
        ToolId(1),
    );
    assert_eq!(wide.err(), Some(OpsError::NoRoom));
}

#[test]
fn a_round_region_is_faced_in_rows_that_end_past_its_arcs_and_stop_at_its_island() {
    let tool = endmill(6.0);
    for islands in [vec![], vec![Outline::circle([2.0, 1.0], 3.0)]] {
        let posted = !islands.is_empty();
        let (flat, stock) = floor(Outline::circle([0.0, 0.0], 14.0), islands);
        let path = face(&flat, &tool, &stock, &HOW, SetupId(0), ToolId(1)).expect("path");
        // No cut goes nearer the island than the tool's radius.
        for (a, b, _) in cuts(&flat, &path) {
            for i in 0..=8 {
                let t = f64::from(i) / 8.0;
                let uv = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                for island in flat.true_islands() {
                    assert!(-island.depth(uv) >= 3.0 - 1e-9, "{uv:?}");
                }
            }
        }
        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        let (mut faced, mut kept) = (0, 0);
        for uv in grid([-15.0, -15.0], [15.0, 15.0], 0.5) {
            let top = after.top_above(flat.at(uv, -3.0), flat.axis());
            let post = flat
                .true_islands()
                .iter()
                .map(|island| island.depth(uv))
                .fold(f64::NEG_INFINITY, f64::max);
            if post >= 0.01 {
                assert!((top - 7.0).abs() < 1e-6, "the post at {uv:?} stands {top}");
                kept += 1;
            } else if flat.true_outline().depth(uv) >= 0.05 && post <= -3.5 {
                // Clear of what the tool leaves round the post.
                assert!((top - 3.0).abs() < 1e-6, "{uv:?} stands {top}");
                faced += 1;
            }
        }
        assert!(faced > 1500 && (kept > 50) == posted, "{faced} {kept}");
    }
}
