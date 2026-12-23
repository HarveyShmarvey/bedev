//! Floors and walls with rounds at the foot of the walls, cut with tools
//! whose corners are sharp, tighter than the round, as large and larger.

use bedev_math::{Portable as _, P3};
use bedev_path::{Motion, Path, SetupId, ToolId};
use bedev_stock::{Blank, Stock};
use bedev_surface::{Extrude, Outline, Region, ToolSide};
use bedev_tool::{Kind, Silhouette, Tool};

use crate::curved::depth_within;
use crate::islands::cuts;
use crate::outline::grid;
use crate::rounds::{circle, filleted, floor, floors, walls};
use crate::tests::{endmill, findings, l_shape, leaning, round_blank, HOW};
use crate::{face, pocket_entered, side, side_led, side_under};
use crate::{Cutting, Direction, Entry, OpsError, Pass};

const CHORD: f64 = 0.01;

const PASS: Pass = Pass {
    feed: 800.0,
    plunge: 300.0,
    lift: 5.0,
    stepdown: 10.0,
    leave: None,
};

/// An end mill 6 across with a corner of this radius, sharp at nothing.
fn mill(corner: f64) -> Tool {
    Tool {
        corner_radius: (corner > 0.0).then_some(corner),
        ..endmill(6.0)
    }
}

/// The floor with a round of this radius at the foot of the walls on its
/// outline, and of another at the foot of those on its islands.
fn footed(flat: &Region, outline: f64, islands: f64) -> Region {
    let (origin, u, v) = leaning();
    let mut flat = flat.clone();
    let stands = flat
        .true_islands()
        .iter()
        .map(|i| (i.clone(), ToolSide::Outside, islands));
    let all: Vec<(Outline, ToolSide, f64)> =
        std::iter::once((flat.true_outline().clone(), ToolSide::Inside, outline))
            .chain(stands)
            .collect();
    for (outline, side, foot) in all {
        if foot > 0.0 {
            let walls = Extrude::of(origin, u, v, outline, 0.0, 4.0, side)
                .and_then(|w| w.with_foot(foot))
                .expect("walls");
            flat.keep_foot(&walls).expect("the floor keeps it");
        }
    }
    flat
}

fn cleared(
    flat: &Region,
    tool: &Tool,
    stock: &Stock,
    how: &Cutting,
    entry: Entry,
) -> Result<Path, OpsError> {
    let direction = Direction::Climb;
    let (setup, id) = (SetupId(0), ToolId(1));
    let chord = Some(CHORD);
    pocket_entered(flat, tool, stock, how, direction, chord, entry, setup, id)
}

/// Holds what a path leaves to what a tool leaves that has been to every
/// place its axis may be: no nearer the walls than its radius and `aside`.
/// Gives how many places were taken and how many kept.
fn as_far_as_the_tool_reaches(
    flat: &Region,
    tool: &Tool,
    after: &Stock,
    aside: f64,
    tip: f64,
) -> (usize, usize) {
    const APART: f64 = 0.25;
    /// How much nearer than the nearest of the places looked at one
    /// between them may be, with a little over. Where the places the axis
    /// may be end in a point it is more than that.
    const BETWEEN: f64 = 0.2;
    let solid = Silhouette::of(tool);
    let inside = |uv| depth_within(flat.true_outline(), flat.true_islands(), uv);
    let (lo, hi) = flat.true_outline().bounds();
    let may: Vec<[f64; 2]> = grid(lo, hi, APART)
        .filter(|&uv| inside(uv) >= tool.dia / 2.0 + aside + CHORD)
        .collect();
    let (mut taken, mut kept) = (0, 0);
    for uv in grid(lo, hi, 0.7) {
        let near = may
            .iter()
            .map(|m| (m[0] - uv[0]).phypot(m[1] - uv[1]))
            .fold(f64::INFINITY, f64::min);
        for up in [0.02, 0.1, 0.3, 0.6, 1.0, 1.6, 2.5] {
            let d = after.distance_at(flat.at(uv, tip + up));
            let wide = solid.radius_at(up);
            if near <= wide - BETWEEN {
                assert!(d > -1e-6, "{uv:?} stands {up} up: {d}");
                taken += 1;
            } else if near > wide + 3.5 * BETWEEN {
                assert!(d < 1e-6, "{uv:?} is gone {up} up: {d}");
                kept += 1;
            }
        }
    }
    (taken, kept)
}

#[test]
fn a_pocket_is_cut_as_near_the_rounds_at_its_foot_as_the_corner_goes_and_its_floor_comes_out_flat()
{
    // Arms wide enough for the tool and what it stays off on both sides.
    let wider = l_shape().into_iter().map(|[x, y]| [1.2 * x, 1.2 * y]);
    let l = floor(Outline::polygon(wider.collect()), vec![]);
    let square = floor(
        Outline::polygon(vec![[-9.0, -7.0], [9.0, -7.0], [9.0, 7.0], [-9.0, 7.0]]),
        vec![],
    );
    let all: Vec<_> = floors().into_iter().chain([l, square]).collect();
    // The foot of the outline's walls and of the islands', the corner and
    // the stock to leave, with how far off the walls the tool's side goes.
    let cases = [
        (1.0, 1.0, 0.0, None, 1.0),
        (1.0, 0.5, 0.4, None, 0.6),
        (1.0, 1.0, 1.0, None, 0.0),
        (1.0, 0.0, 2.0, None, 0.0),
        (1.0, 1.0, 0.5, Some(0.2), 0.5),
        (0.0, 0.0, 1.5, None, 0.0),
    ];
    for (n, (flat, stock)) in all.into_iter().enumerate() {
        for (k, &(foot, island, corner, leave, aside)) in cases.iter().enumerate() {
            if (n + k) % 2 == 1 {
                continue;
            }
            let flat = footed(&flat, foot, island);
            let tool = mill(corner);
            let stepover = if corner > 1.0 { 5.0 } else { 2.5 };
            let how = Cutting {
                leave,
                leave_wall: leave,
                stepover,
                ..HOW
            };
            let path = cleared(&flat, &tool, &stock, &how, Entry::Plunge).expect("path");
            let blank = stock.blank().clone();
            let part = |p: P3| blank.distance(p).max(-flat.distance_above(p));
            assert_eq!(findings(&part, &tool, &stock, &path), vec![], "{n} {k}");
            for (a, b, _) in cuts(&flat, &path) {
                for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
                    let uv = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                    let off = depth_within(flat.true_outline(), flat.true_islands(), uv);
                    assert!(off >= 3.0 + aside - 1e-9, "{n} {k}: {uv:?} is {off} off");
                }
            }
            let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
            let tip = leave.unwrap_or(0.0);
            let (taken, kept) = as_far_as_the_tool_reaches(&flat, &tool, &after, aside, tip);
            assert!(taken > 300 && kept > 100, "{n} {k}: {taken} {kept}");
        }
    }
}

#[test]
fn a_pocket_with_stock_to_leave_on_its_floor_and_other_on_its_walls_keeps_both_off_the_rounds() {
    let square = floor(
        Outline::polygon(vec![[-9.0, -7.0], [9.0, -7.0], [9.0, 7.0], [-9.0, 7.0]]),
        vec![],
    );
    let all: Vec<_> = floors().into_iter().chain([square]).collect();
    // The foot of the walls, the corner, the stock to leave on the floor
    // and on the walls, with how far off the walls the tool's side goes.
    let cases = [
        // The tip stops as high as the round: the walls' stock alone.
        (1.0, 0.0, Some(1.0), None, 0.0),
        (1.0, 0.0, Some(1.5), Some(0.25), 0.25),
        // A corner whose middle is no lower than the round's.
        (1.0, 0.5, Some(0.5), Some(0.1), 0.1),
        // A sharp corner under the round, on the round grown by the
        // lesser stock: 1 less the root of 1 less 0.6 squared.
        (1.0, 0.0, Some(0.4), None, 0.2),
        (1.0, 0.0, None, Some(0.5), 1.0),
        // More on the walls than the round asks.
        (1.0, 0.0, Some(0.4), Some(1.2), 1.2),
        (1.0, 0.4, Some(0.1), Some(0.8), 0.8),
    ];
    for (n, (flat, stock)) in all.into_iter().enumerate() {
        for (k, &(foot, corner, leave, leave_wall, aside)) in cases.iter().enumerate() {
            if (n + k) % 2 == 1 {
                continue;
            }
            let flat = footed(&flat, foot, foot);
            let tool = mill(corner);
            let how = Cutting {
                leave,
                leave_wall,
                stepover: 2.5,
                ..HOW
            };
            let path = cleared(&flat, &tool, &stock, &how, Entry::Plunge).expect("path");
            let blank = stock.blank().clone();
            let part = |p: P3| blank.distance(p).max(-flat.distance_above(p));
            assert_eq!(findings(&part, &tool, &stock, &path), vec![], "{n} {k}");
            let (floor, wall) = (leave.unwrap_or(0.0), leave_wall.unwrap_or(0.0));
            let mut nearest = f64::INFINITY;
            for (a, b, _) in cuts(&flat, &path) {
                for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
                    let uv = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                    let off = depth_within(flat.true_outline(), flat.true_islands(), uv);
                    assert!(off >= 3.0 + aside - 1e-9, "{n} {k}: {uv:?} is {off} off");
                    nearest = nearest.min(off);
                }
            }
            assert!((nearest - 3.0 - aside).abs() < 1e-6, "{n} {k}: {nearest}");
            for step in &path.steps {
                let up = flat.locate(step.pose.tip).1;
                assert!(up >= floor - 1e-9, "{n} {k}: the tip is {up} up");
            }
            // What stands after is no nearer the part than the lesser
            // stock anywhere, the floor's stock over the floor and the
            // walls' on the walls: nowhere is the stock's own surface
            // nearer the part than that, but where the blank's was.
            let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
            let least = wall.min(floor);
            let fine = 0.5 * stock.cell();
            let (lo, hi) = flat.true_outline().bounds();
            let mut looked = 0;
            for uv in grid(lo, hi, 0.35) {
                let inside = depth_within(flat.true_outline(), flat.true_islands(), uv);
                if inside < 0.05 {
                    continue;
                }
                for up in [0.05, 0.15, 0.3, 0.5, 0.8, 1.2, 1.8, 2.6] {
                    let p = flat.at(uv, up);
                    if after.distance_at(p) <= 1e-6 {
                        continue;
                    }
                    // In air: the part is no nearer than its stock.
                    let off = part(p);
                    assert!(off >= least - fine, "{n} {k}: {uv:?} {up}: {off}");
                    assert!(up >= floor - fine, "{n} {k}: air {up} over the floor");
                    assert!(inside >= wall - fine, "{n} {k}: air {inside} off the walls");
                    looked += 1;
                }
            }
            assert!(looked > 300, "{n} {k}: {looked}");
        }
    }
}

#[test]
fn a_corner_as_large_as_the_round_leaves_nothing_of_the_pocket() {
    for (n, (flat, stock)) in floors().into_iter().enumerate().take(3) {
        let flat = footed(&flat, 1.0, 1.0);
        let left = |corner: f64| {
            let tool = mill(corner);
            let path = cleared(&flat, &tool, &stock, &HOW, Entry::Plunge).expect("path");
            let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
            let (lo, hi) = flat.true_outline().bounds();
            let mut most: f64 = 0.0;
            for uv in grid(lo, hi, 0.45) {
                // Not in a corner of the outline, which no round tool
                // cuts sharp.
                let near = flat
                    .outline()
                    .iter()
                    .any(|c| n == 2 && (c[0] - uv[0]).phypot(c[1] - uv[1]) < 4.0);
                for k in 0..12 {
                    let p = flat.at(uv, 0.01 + 0.13 * f64::from(k));
                    if !near && after.distance_at(p) < -1e-9 {
                        most = most.max(-flat.distance_above(p));
                    }
                }
            }
            most
        };
        assert!(left(1.0) <= CHORD + 1e-6, "{n}: {}", left(1.0));
        // One larger leaves what it does not reach: at most what its own
        // corner and the round lie apart, and that where they do.
        let apart = (2.0 - 1.0) * (2f64.sqrt() - 1.0);
        let most = left(2.0);
        assert!(most > 0.7 * apart && most < apart + 0.02, "{n}: {most}");
    }
}

#[test]
fn every_way_down_keeps_out_of_the_rounds() {
    let entries = [
        Entry::Ramp { angle: 4.0 },
        Entry::Helix {
            angle: 4.0,
            diameter: 2.0,
        },
    ];
    let (flat, stock) = &floors()[6];
    for (corner, entry) in [0.0, 0.5, 1.0].into_iter().zip(entries.iter().cycle()) {
        let flat = footed(flat, 1.0, 1.0);
        let tool = mill(corner);
        let path = cleared(&flat, &tool, stock, &HOW, *entry).expect("path");
        let blank = stock.blank().clone();
        let part = |p: P3| blank.distance(p).max(-flat.distance_above(p));
        assert_eq!(findings(&part, &tool, stock, &path), vec![]);
    }
}

/// A floor 24 by 12 cut across a box from side to side, 4 deep, so that
/// two of its edges are open.
fn across_a_box(foot: f64) -> (Region, Stock) {
    let blank = Blank::Box {
        min: P3::new(-8.0, -12.0, -10.0),
        max: P3::new(8.0, 12.0, 0.0),
    };
    let stock = Stock::new(blank, Some(0.5)).expect("stock");
    let origin = P3::new(0.0, 0.0, -4.0);
    let (x, y) = (bedev_math::V3::X, bedev_math::V3::Y);
    let outline = vec![[-12.0, -6.0], [12.0, -6.0], [12.0, 6.0], [-12.0, 6.0]];
    let mut flat = Region::new(origin, x, y, outline.clone()).expect("flat");
    let walls = Extrude::new(origin, x, y, outline, 0.0, 4.0, ToolSide::Inside)
        .and_then(|w| w.with_foot(foot))
        .expect("walls");
    flat.keep_foot(&walls).expect("kept");
    (flat, stock)
}

#[test]
fn a_floor_open_at_its_ends_is_cleared_out_to_them_and_keeps_its_rounds() {
    for corner in [0.0, 1.0] {
        let (flat, stock) = across_a_box(1.0);
        let tool = mill(corner);
        let path = cleared(&flat, &tool, &stock, &HOW, Entry::Plunge).expect("path");
        let blank = stock.blank().clone();
        let part = |p: P3| blank.distance(p).max(-flat.distance_above(p));
        assert_eq!(findings(&part, &tool, &stock, &path), vec![]);
        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        // Right out to the open ends: the floor, and the walls at the
        // round's height.
        let off = 1.0 - corner;
        for k in 0..=40 {
            let x = -7.95 + 15.9 * f64::from(k) / 40.0;
            for y in [-4.9, -2.0, 0.0, 3.0, 4.9] {
                let d = after.distance_at(flat.at([x, y], 0.01));
                assert!(d > 0.0, "{x} {y} stands");
            }
            let d = after.distance_at(flat.at([x, 6.0 - off - 0.02], 1.2));
            assert!(d > 0.0, "{x} stands beside the wall");
            // In the round, and on the wall.
            let d = after.distance_at(flat.at([x, 5.9], 0.1));
            assert!(d < 0.0, "{x}: the round is cut");
        }
    }
}

#[test]
fn a_floor_the_tool_fits_on_only_by_cutting_the_round_is_refused_with_both_radii() {
    let outline = vec![[-10.0, -3.5], [10.0, -3.5], [10.0, 3.5], [-10.0, 3.5]];
    for (outline, whole) in [
        (Outline::polygon(outline), true),
        (Outline::circle([0.0, 0.0], 3.6), false),
    ] {
        let (flat, stock) = floor(outline, vec![]);
        let flat = footed(&flat, 1.0, 0.0);
        let plan = |corner| cleared(&flat, &mill(corner), &stock, &HOW, Entry::Plunge).map(|_| ());
        assert_eq!(plan(1.0), Ok(()), "{whole}");
        assert_eq!(plan(0.75), Ok(()));
        for corner in [0.0, 0.25] {
            assert_eq!(plan(corner), Err(OpsError::Foot { corner, foot: 1.0 }));
        }
    }
}

#[test]
fn a_pass_round_walls_cuts_the_round_at_their_foot_with_a_corner_as_large() {
    for (outline, tool_side, reach) in [
        (circle(), ToolSide::Outside, 14.0),
        (circle(), ToolSide::Inside, 30.0),
        (filleted(5.0), ToolSide::Outside, 20.0),
        (filleted(5.0), ToolSide::Inside, 30.0),
        (Outline::polygon(l_shape()), ToolSide::Outside, 18.0),
    ] {
        let (walls, stock) = walls(outline, tool_side, reach);
        let walls = walls.with_foot(1.0).expect("a foot");
        let plan = |tool: &Tool, leave: Option<f64>| {
            let how = Pass { leave, ..PASS };
            let (setup, id) = (SetupId(0), ToolId(1));
            side(
                &walls,
                tool,
                &stock,
                &how,
                Some(CHORD),
                Direction::Climb,
                setup,
                id,
            )
        };
        // A tighter corner is refused, unless what is left makes it up.
        for (corner, leave) in [(0.0, None), (0.5, None), (0.5, Some(0.4))] {
            assert_eq!(
                plan(&mill(corner), leave).err(),
                Some(OpsError::Foot { corner, foot: 1.0 })
            );
        }
        let blank = stock.blank().clone();
        let part = |p: P3| blank.distance(p).max(-walls.distance_tool_side(p));
        for (corner, leave) in [(0.0, Some(1.0)), (0.5, Some(0.5)), (1.0, None), (2.0, None)] {
            let tool = mill(corner);
            let path = plan(&tool, leave).expect("path");
            assert_eq!(findings(&part, &tool, &stock, &path), vec![]);
            let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
            let mut most: f64 = 0.0;
            for step in path.steps.windows(2) {
                let (a, b) = (step[0].pose.tip, step[1].pose.tip);
                let level = (a - b).dot(walls.axis()).abs() < 1e-9;
                if !level || step[1].motion == Motion::Reposition {
                    continue;
                }
                // Square to the walls from the middle of the move.
                let (uv, h) = walls.locate(a + (b - a) * 0.5);
                let way = {
                    let d = walls.locate(b).0;
                    let w = [d[0] - uv[0], d[1] - uv[1]];
                    let len = w[0].phypot(w[1]);
                    // A climb cut keeps the walls on its right.
                    [w[1] / len, -w[0] / len]
                };
                for across in 0..45 {
                    let far = 0.1 * f64::from(across);
                    let at = [uv[0] + way[0] * far, uv[1] + way[1] * far];
                    for up in 0..15 {
                        let p = walls.at(at, h + 0.005 + 0.1 * f64::from(up));
                        if after.distance_at(p) < -1e-9 {
                            most = most.max(-walls.distance_tool_side(p));
                        }
                    }
                }
            }
            let left = corner == 1.0;
            assert_eq!(
                most <= 2.0 * CHORD,
                left,
                "{corner} {leave:?} leaves {most}"
            );
        }
    }
}

#[test]
fn a_pass_keeps_out_of_the_rounds_of_the_walls_beside_it() {
    // A boss of radius 4 in a round pocket of 12, whose walls have a round
    // of 2 at their foot: a tool 5.9 across goes round the boss clear of
    // it, and one 7 across only with a corner that takes up the rest.
    let (origin, u, v) = leaning();
    let boss = Outline::circle([0.0, 0.0], 4.0);
    let make = |outline, side| Extrude::of(origin, u, v, outline, 0.0, 4.0, side).expect("walls");
    let around = make(circle(), ToolSide::Inside)
        .with_foot(2.0)
        .expect("a foot");
    let mut stands = make(boss, ToolSide::Outside)
        .bounded(Some(circle()), vec![])
        .expect("bounded");
    let flat = Region::of(origin, u, v, circle()).expect("flat");
    let stock = round_blank(&flat, 30.0, 8.0, 4.0);
    let plan = |walls: &Extrude, dia: f64, corner: Option<f64>| {
        let tool = Tool {
            corner_radius: corner,
            ..endmill(dia)
        };
        let (setup, id) = (SetupId(0), ToolId(1));
        let (chord, way) = (Some(CHORD), Direction::Climb);
        let path = side_led(walls, &tool, &stock, &PASS, chord, None, way, setup, id)?;
        let blank = stock.blank().clone();
        let part = |p: P3| blank.distance(p).max(-walls.distance_tool_side(p));
        assert_eq!(findings(&part, &tool, &stock, &path), vec![]);
        Ok(())
    };
    assert_eq!(plan(&stands, 7.0, None), Ok(()));
    stands.keep_foot(&around).expect("kept");
    assert_eq!(plan(&stands, 5.9, None), Ok(()));
    assert_eq!(plan(&stands, 7.0, Some(1.1)), Ok(()));
    let refused = plan(&stands, 7.0, None).expect_err("into the round");
    assert!(matches!(refused, OpsError::Gap { needs, .. } if (needs - 9.0).abs() < 0.02));
}

#[test]
fn facing_stops_short_of_an_islands_round_and_comes_out_flat() {
    let (flat, stock) = floor(
        Outline::circle([0.0, 0.0], 14.0),
        vec![Outline::circle([2.0, 1.0], 3.0)],
    );
    let (setup, id) = (SetupId(0), ToolId(1));
    for (foot, corner, stepover) in [(1.5, 0.0, 4.0), (1.5, 1.5, 5.5), (1.0, 2.0, 5.0)] {
        let flat = footed(&flat, 0.0, foot);
        let tool = mill(corner);
        let how = Cutting { stepover, ..HOW };
        let path = face(&flat, &tool, &stock, &how, setup, id).expect("path");
        let post = &flat.true_islands()[0];
        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        let mut faced = 0;
        for uv in grid([-14.0, -14.0], [14.0, 14.0], 0.4) {
            let (off, inside) = (-post.depth(uv), flat.true_outline().depth(uv));
            for up in [0.02, 0.2, 0.5, 1.0, 1.4] {
                let p = flat.at(uv, up);
                if off > 0.0 && inside > 0.0 && flat.distance_above(p) > 0.01 {
                    assert!(after.distance_at(p) < 0.0, "{uv:?} {up}: into the round");
                }
            }
            // Clear of the strip rows leave beside an island.
            if off > 6.5 && inside > 0.1 {
                let d = after.distance_at(flat.at(uv, 0.005));
                assert!(d > 0.0, "{uv:?} is not flat");
                faced += 1;
            }
        }
        assert!(faced > 200, "{faced}");
    }
    let walled = footed(&flat, 1.0, 0.0);
    assert_eq!(
        face(&walled, &mill(1.0), &stock, &HOW, setup, id).err(),
        Some(OpsError::FacedFoot { foot: 1.0 })
    );
}

#[test]
fn a_cutter_on_a_neck_is_refused_at_a_round_larger_than_what_it_leaves() {
    let (walls, stock) = walls(circle(), ToolSide::Outside, 14.0);
    let walls = walls.with_foot(0.5).expect("a foot");
    let cutter = Tool {
        flute_len: Some(2.0),
        neck_dia: Some(4.0),
        neck_len: Some(20.0),
        ..Tool::new(Kind::TSlotCutter, 12.0)
    };
    let plan = |leave| {
        let how = Pass {
            leave,
            stepdown: 2.0,
            ..PASS
        };
        let chord = Some(CHORD);
        let (setup, id) = (SetupId(0), ToolId(1));
        let way = Direction::Climb;
        let part = |_: P3| f64::INFINITY;
        side_under(
            &walls, &cutter, &stock, &part, &how, None, chord, None, way, setup, id,
        )
        .map(|_| ())
    };
    let refused = OpsError::Foot {
        corner: 0.0,
        foot: 0.5,
    };
    assert_eq!(plan(None), Err(refused));
    assert_eq!(plan(Some(0.5)), Ok(()));
}
