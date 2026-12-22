//! A `Side` run with more than a pass at the walls: several times round,
//! spring passes, a way down other than a plunge, and stock left on the
//! floor.

use super::*;
use crate::tests::steep_in_material;
use bedev_path::Step;

fn passes(
    walls: &Extrude,
    stock: &Stock,
    how: &Pass,
    more: &Siding,
    chord: Option<f64>,
    lead: Option<f64>,
) -> Result<Path, OpsError> {
    let (setup, id) = ids();
    side_passes(
        walls,
        &endmill(6.0),
        stock,
        how,
        more,
        chord,
        lead,
        Direction::Climb,
        setup,
        id,
    )
}

/// The part: the blank less everything on the tool's side of the walls.
fn part<'a>(walls: &'a Extrude, stock: &'a Stock) -> impl Fn(P3) -> f64 + 'a {
    let blank = stock.blank().clone();
    move |p: P3| blank.distance(p).max(-walls.distance_tool_side(p))
}

/// Each case with a width of stock on its walls, a stepover to take it
/// by, and the chord its pass is written with.
fn stepped() -> [(Extrude, Stock, Siding, f64); 2] {
    let [(inside, cleared), (outside, blank)] = cases();
    let over = |stepover: f64, width: f64| Siding {
        stepover: Some(stepover),
        width: Some(width),
        ..Siding::ONCE
    };
    [
        (inside, cleared, over(0.2, 0.5), 0.0),
        (outside, blank, over(2.0, 5.0), CHORD),
    ]
}

/// How far from the walls the tool's centre is at each cutting step of a
/// path with one level, from the step that comes down.
fn offs(walls: &Extrude, path: &Path) -> Vec<f64> {
    path.steps[1..path.steps.len() - 1]
        .iter()
        .map(|s| off_the_walls(walls, walls.locate(s.pose.tip).0))
        .collect()
}

#[test]
fn with_nothing_more_stated_the_path_is_the_one_pass_pose_for_pose() {
    for (walls, stock) in cases() {
        for lead in [None, Some(1.0)] {
            let (setup, id) = ids();
            let tool = endmill(6.0);
            let chord = Some(CHORD);
            let one = side_led(
                &walls,
                &tool,
                &stock,
                &PASS,
                chord,
                lead,
                Direction::Climb,
                setup,
                id,
            )
            .expect("path");
            let plain = passes(&walls, &stock, &PASS, &Siding::ONCE, chord, lead);
            assert_eq!(plain.as_ref(), Ok(&one));
            // Stock no wider than one stepover is taken at the walls.
            let narrow = Siding {
                stepover: Some(2.0),
                width: Some(2.0),
                ..Siding::ONCE
            };
            assert_eq!(passes(&walls, &stock, &PASS, &narrow, chord, lead), Ok(one));
        }
    }
}

#[test]
fn the_last_time_round_is_the_pass_at_the_walls_and_none_takes_more_than_the_stepover() {
    for (walls, stock, more, slack) in stepped() {
        for leave in [None, Some(0.1)] {
            let how = Pass { leave, ..PASS };
            let (stepover, width) = (more.stepover.unwrap(), more.width.unwrap());
            let path = passes(&walls, &stock, &how, &more, Some(CHORD), None).expect("path");
            assert!(path.steps.iter().all(|s| s.pose.axis == walls.axis()));
            let off = 3.0 + leave.unwrap_or(0.0);
            let offs = offs(&walls, &path);
            // The first time round takes what stands beyond it, and each
            // after it no more than lies between it and the one before.
            let first = offs[0];
            assert!(
                first > off + stepover - 1e-9,
                "it goes round more than once"
            );
            assert!(width + 3.0 - first <= stepover + 1e-9, "{first}");
            for pair in offs.windows(2) {
                assert!(
                    pair[1] <= pair[0] + slack + 1e-9,
                    "never back out: {pair:?}"
                );
                assert!(pair[0] - pair[1] <= stepover + slack + 1e-9, "{pair:?}");
            }
            // The last time round is at the walls, off them by the stock
            // to leave: it closes, and goes through every corner of the
            // one pass a run with no stepover makes.
            let at_walls = |at: &f64| (off - 1e-9..=off + slack + 1e-9).contains(at);
            let round = offs.iter().rev().take_while(|at| at_walls(at)).count();
            let cuts = &path.steps[path.steps.len() - 1 - round..path.steps.len() - 1];
            let apart = |a: &Step, b: &Step| (a.pose.tip - b.pose.tip).length();
            assert!(apart(&cuts[0], &cuts[round - 1]) < 1e-9, "it closes");
            let one = passes(&walls, &stock, &how, &Siding::ONCE, Some(CHORD), None).expect("one");
            assert!(round >= one.steps.len() - 2);
            for corner in &one.steps[1..one.steps.len() - 1] {
                assert!(cuts.iter().any(|cut| apart(cut, corner) < 1e-9));
            }
            assert_eq!(
                findings(&part(&walls, &stock), &endmill(6.0), &stock, &path),
                vec![]
            );
        }
    }
}

#[test]
fn with_no_width_stated_the_tool_goes_round_as_far_out_as_stock_stands() {
    let (walls, stock) = outside_case();
    let more = Siding {
        stepover: Some(3.0),
        ..Siding::ONCE
    };
    let path = passes(&walls, &stock, &PASS, &more, Some(CHORD), None).expect("path");
    // The blank reaches 8 from the walls' long sides: three times round.
    let offs = offs(&walls, &path);
    assert!(
        (9.0 - 1e-9..=9.0 + CHORD + 1e-9).contains(&offs[0]),
        "{}",
        offs[0]
    );
    let tool = endmill(6.0);
    assert_eq!(
        findings(&part(&walls, &stock), &tool, &stock, &path),
        vec![]
    );
    // Nothing is left standing beside the walls.
    let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
    let axis = walls.axis();
    let mut taken = 0;
    for uv in grid([-17.0, -17.0], [17.0, 17.0], 0.25) {
        let base = walls.at(uv, 0.0);
        if distance_outside(walls.outline(), uv) >= 0.05 && stock.top_above(base, axis) > 0.0 {
            assert!((after.top_above(base, axis) - 2.0).abs() < 1e-6, "{uv:?}");
            taken += 1;
        }
    }
    assert!(taken > 1000, "{taken} places were cut down");
}

#[test]
fn stock_read_from_the_stock_is_gone_round_as_far_out_as_the_tool_goes_and_a_width_stated_whole() {
    // A boss 6 across in a pocket 24 by 16, nothing cleared: stock
    // stands from the boss to the pocket's walls, 5 away at the nearest.
    let (around, stands, _, stock) = pocket_and_boss(6.0);
    let tool = endmill(4.0);
    let (setup, id) = ids();
    let with = |walls: &Extrude, width: Option<f64>| {
        let more = Siding {
            stepover: Some(0.9),
            width,
            ..Siding::ONCE
        };
        side_passes(
            walls,
            &tool,
            &stock,
            &PASS,
            &more,
            Some(CHORD),
            None,
            Direction::Climb,
            setup,
            id,
        )
    };
    for walls in [&around, &stands] {
        let path = with(walls, None).expect("as far as the tool goes");
        let offs: Vec<f64> = path.steps[1..path.steps.len() - 1]
            .iter()
            .map(|s| walls.true_outline().off(walls.locate(s.pose.tip).0))
            .collect();
        // Twice round, and not a third time, which would bring the tool
        // nearer the other walls than its radius: 5 less 2 from these.
        assert!(offs[0] > 2.9 - 1e-9 && offs.iter().all(|at| *at <= 2.9 + CHORD + 1e-9));
        let pocket = Outline::polygon(outline());
        let boss = Outline::circle([0.0, 0.0], 3.0);
        for s in &path.steps {
            let uv = walls.locate(s.pose.tip).0;
            assert!(pocket.depth(uv) >= 2.0 - 1e-9 && -boss.depth(uv) >= 2.0 - 1e-9);
        }
        // Stated, a width the tool cannot go round whole is refused.
        assert!(with(walls, Some(1.8)).is_ok());
        assert!(with(walls, Some(4.5)).is_err());
    }
    assert!(matches!(
        with(&stands, Some(4.5)),
        Err(OpsError::Gap { .. })
    ));
    // Inside walls with nothing in them, a width wider than the tool has
    // room for is refused, and read from the stock it is gone round as
    // far in as the tool goes.
    let (walls, stock) = inside_case();
    let wide = Siding {
        stepover: Some(2.0),
        width: Some(12.0),
        ..Siding::ONCE
    };
    assert_eq!(
        passes(&walls, &stock, &PASS, &wide, None, None).err(),
        Some(OpsError::NoRoom)
    );
    let found = Siding {
        width: None,
        ..wide
    };
    assert!(passes(&walls, &stock, &PASS, &found, None, None).is_ok());
}

#[test]
fn a_spring_pass_goes_round_the_last_pass_again_and_takes_nothing_more() {
    let tool = endmill(6.0);
    for (walls, stock, more, _) in stepped() {
        for lead in [None, Some(1.0)] {
            let how = Pass {
                stepdown: 2.0,
                ..PASS
            };
            let sprung = |spring: Option<usize>| {
                let more = Siding { spring, ..more };
                passes(&walls, &stock, &how, &more, Some(CHORD), lead).expect("path")
            };
            let (none, twice) = (sprung(None), sprung(Some(2)));
            let one = passes(&walls, &stock, &how, &Siding::ONCE, Some(CHORD), lead).expect("one");
            let levels = by_level(&one, |p| walls.locate(p).1).len();
            assert_eq!(levels, 2);
            // How many moves go once round the pass at the walls: those
            // of the one pass, and one more where it begins between two
            // of its corners.
            let led = if lead.is_some() { 2 } else { 0 };
            let corners = one.steps.len() / levels - 3 - led;
            let round = (twice.steps.len() - none.steps.len()) / (levels * 2);
            assert!(round == corners || round == corners + 1);
            assert_eq!(twice.steps.len(), none.steps.len() + levels * 2 * round);
            // Each level of the one is that level of the other, with its
            // last time round twice more before it leaves.
            let (per, more_per) = (none.steps.len() / levels, twice.steps.len() / levels);
            for level in 0..levels {
                let was = &none.steps[level * per..(level + 1) * per];
                let is = &twice.steps[level * more_per..(level + 1) * more_per];
                let leaves = 1 + led / 2;
                let last = &was[per - leaves - round..per - leaves];
                assert_eq!(is[..per - leaves], was[..per - leaves]);
                assert_eq!(&is[per - leaves..per - leaves + round], last);
                assert_eq!(&is[per - leaves + round..per - leaves + 2 * round], last);
                assert_eq!(is[more_per - leaves..], was[per - leaves..]);
            }
            let sil = Silhouette::of(&tool);
            let (a, b) = (
                stock.cut(&sil, &none).expect("cut"),
                stock.cut(&sil, &twice).expect("cut"),
            );
            let axis = walls.axis();
            for uv in grid([-20.0, -20.0], [20.0, 20.0], 0.25) {
                let base = walls.at(uv, 0.0);
                assert_eq!(a.top_above(base, axis), b.top_above(base, axis), "{uv:?}");
            }
            assert_eq!(
                findings(&part(&walls, &stock), &tool, &stock, &twice),
                vec![]
            );
        }
    }
}

/// How steep each cutting move of a path goes down, as the tangent of
/// its angle from the plane square to `axis`. A move straight down is
/// left out.
fn slopes(path: &Path, axis: V3) -> Vec<f64> {
    let mut slopes = Vec::new();
    for pair in path.steps.windows(2) {
        let moved = pair[1].pose.tip - pair[0].pose.tip;
        let down = -moved.dot(axis);
        let across = (moved + axis * down).length();
        if pair[1].motion != Motion::Reposition && down > 1e-9 && across > 1e-9 {
            slopes.push(down / across);
        }
    }
    slopes
}

#[test]
fn a_ramp_goes_down_along_the_time_round_it_cuts_first_and_never_steeper_than_stated() {
    let tool = endmill(6.0);
    for (walls, stock, more, _) in stepped() {
        for stepover in [None, more.stepover] {
            let how = Pass {
                stepdown: 2.0,
                ..PASS
            };
            let angle = 3.0;
            let with = |entry: Entry| {
                let more = Siding {
                    stepover,
                    width: stepover.and(more.width),
                    entry,
                    ..Siding::ONCE
                };
                passes(&walls, &stock, &how, &more, Some(CHORD), None).expect("path")
            };
            let (plunged, ramped) = (with(Entry::Plunge), with(Entry::Ramp { angle }));
            let axis = walls.axis();
            let part = part(&walls, &stock);
            // The farthest time round the boss starts beyond the blank,
            // where the tool comes down in air by any entry.
            if walls.tool_side() == ToolSide::Outside && stepover.is_some() {
                assert_eq!(ramped, plunged);
                continue;
            }
            assert_ne!(ramped, plunged);
            assert_eq!(
                steep_in_material(&part, &tool, &stock, &ramped, angle, axis),
                vec![]
            );
            let slopes = slopes(&ramped, axis);
            assert!(slopes.len() > 2, "it ramps at both levels");
            let most = angle.to_radians().ptan();
            assert!(
                slopes.iter().all(|s| *s <= most * (1.0 + 1e-9)),
                "{slopes:?}"
            );
            assert_eq!(findings(&part, &tool, &stock, &ramped), vec![]);
            // What it cuts is what the plunge cuts.
            let sil = Silhouette::of(&tool);
            let (a, b) = (
                stock.cut(&sil, &plunged).expect("cut"),
                stock.cut(&sil, &ramped).expect("cut"),
            );
            for uv in grid([-20.0, -20.0], [20.0, 20.0], 0.25) {
                let base = walls.at(uv, 0.0);
                assert!((a.top_above(base, axis) - b.top_above(base, axis)).abs() < 1e-6);
            }
        }
    }
}

#[test]
fn a_helix_goes_down_beside_the_start_and_never_steeper_than_stated() {
    let tool = endmill(6.0);
    for (walls, stock) in cases() {
        let how = Pass {
            stepdown: 2.0,
            ..PASS
        };
        let (angle, diameter) = (3.0, 2.0);
        let more = Siding {
            entry: Entry::Helix { angle, diameter },
            ..Siding::ONCE
        };
        let path = passes(&walls, &stock, &how, &more, Some(CHORD), None).expect("path");
        let axis = walls.axis();
        let part = part(&walls, &stock);
        assert_eq!(
            steep_in_material(&part, &tool, &stock, &path, angle, axis),
            vec![]
        );
        let slopes = slopes(&path, axis);
        assert!(slopes.len() > 6, "it goes down a circle");
        let most = angle.to_radians().ptan();
        assert!(
            slopes.iter().all(|s| *s <= most * (1.0 + 1e-9)),
            "{slopes:?}"
        );
        assert_eq!(findings(&part, &tool, &stock, &path), vec![]);
        // A helix is written as chords.
        if walls.tool_side() == ToolSide::Inside {
            assert_eq!(
                passes(&walls, &stock, &how, &more, None, None).err(),
                Some(OpsError::Chord)
            );
        }
    }
}

#[test]
fn where_the_tool_comes_down_in_air_the_entry_changes_nothing() {
    // A boss in a blank narrower than it is long: the pass starts beyond
    // the blank.
    let (walls, floor) = leaning_walls(ToolSide::Outside);
    let stock = round_blank(&floor, 9.0, 8.0, 4.0);
    let with = |entry: Entry, lead: Option<f64>| {
        let more = Siding {
            entry,
            ..Siding::ONCE
        };
        passes(&walls, &stock, &PASS, &more, Some(CHORD), lead)
    };
    let ramp = Entry::Ramp { angle: 3.0 };
    for lead in [None, Some(2.0)] {
        let plunged = with(Entry::Plunge, lead).expect("path");
        assert_eq!(with(ramp, lead), Ok(plunged));
    }
}

#[test]
fn a_lead_that_ends_in_material_is_refused_when_a_way_down_is_stated() {
    let (walls, stock) = outside_case();
    let with = |entry: Entry, lead: f64| {
        let more = Siding {
            entry,
            ..Siding::ONCE
        };
        passes(&walls, &stock, &PASS, &more, Some(CHORD), Some(lead))
    };
    let ramp = Entry::Ramp { angle: 3.0 };
    // The blank is 16 about the middle, and the pass starts at its rim.
    assert!(with(Entry::Plunge, 2.0).is_ok());
    assert_eq!(
        with(ramp, 2.0).err(),
        Some(OpsError::NoWayDown { lead: Some(2.0) })
    );
    assert_eq!(with(ramp, 8.0), with(Entry::Plunge, 8.0));
    assert!(with(ramp, 8.0).is_ok());
}

#[test]
fn a_time_round_too_short_to_ramp_along_is_refused() {
    let square = vec![[-3.5, -3.5], [3.5, -3.5], [3.5, 3.5], [-3.5, 3.5]];
    let (walls, stock) = walls_of(square, ToolSide::Inside, 12.0);
    let with = |entry: Entry| {
        let more = Siding {
            entry,
            ..Siding::ONCE
        };
        passes(&walls, &stock, &PASS, &more, None, None)
    };
    assert!(with(Entry::Plunge).is_ok());
    assert_eq!(
        with(Entry::Ramp { angle: 3.0 }).err(),
        Some(OpsError::NoRamp)
    );
}

#[test]
fn stock_left_on_the_floor_stops_the_tip_that_far_above_the_walls_low_end() {
    let tool = endmill(6.0);
    for (walls, stock) in cases() {
        let how = Pass {
            stepdown: 2.0,
            leave: Some(0.3),
            ..PASS
        };
        let more = Siding {
            leave_floor: Some(0.5),
            ..Siding::ONCE
        };
        let path = passes(&walls, &stock, &how, &more, Some(CHORD), None).expect("path");
        let heights: Vec<f64> = by_level(&path, |p| walls.locate(p).1)
            .iter()
            .map(|(h, _)| *h)
            .collect();
        // What stands, 4 less the half millimetre, in two even levels.
        assert_eq!(heights.len(), 2);
        assert!((heights[0] - 4.25).abs() < 1e-9 && (heights[1] - 2.5).abs() < 1e-9);
        for s in &path.steps {
            let (uv, h) = walls.locate(s.pose.tip);
            assert!(h >= 2.5 - 1e-9, "never nearer the floor");
            assert!(off_the_walls(&walls, uv) >= 3.3 - 1e-9, "nor the walls");
        }
        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        let axis = walls.axis();
        for uv in grid([-16.0, -12.0], [16.0, 12.0], 0.25) {
            let base = walls.at(uv, 0.0);
            let was = stock.top_above(base, axis);
            assert!(after.top_above(base, axis) >= was.min(2.5) - 1e-6, "{uv:?}");
        }
        // None to leave is the same as none stated.
        let none = Siding {
            leave_floor: Some(0.0),
            ..Siding::ONCE
        };
        assert_eq!(
            passes(&walls, &stock, &how, &none, Some(CHORD), None),
            passes(&walls, &stock, &how, &Siding::ONCE, Some(CHORD), None)
        );
    }
}

#[test]
fn choices_of_more_that_make_no_sense_are_refused_before_the_stock_is_looked_at() {
    let (walls, stock) = inside_case();
    let tool = endmill(6.0);
    let with = |more: Siding| {
        let planned = passes(&walls, &stock, &PASS, &more, None, None).err();
        let asked = sound(&walls, &tool, &PASS, &more, None, None).err();
        assert_eq!(planned, asked);
        planned
    };
    const ONCE: Siding = Siding::ONCE;
    let over = |stepover: f64| Siding {
        stepover: Some(stepover),
        ..ONCE
    };
    let wide = |width: f64| Siding {
        width: Some(width),
        ..over(1.0)
    };
    let spring = |spring: usize| Siding {
        spring: Some(spring),
        ..ONCE
    };
    let floor = |leave: f64| Siding {
        leave_floor: Some(leave),
        ..ONCE
    };
    let entry = |entry: Entry| Siding { entry, ..ONCE };
    assert_eq!(with(ONCE), None);
    assert_eq!(with(over(0.0)), Some(OpsError::Stepover));
    assert_eq!(with(over(f64::NAN)), Some(OpsError::Stepover));
    assert_eq!(with(over(6.5)), Some(OpsError::Stepover));
    assert_eq!(with(over(6.0)), None);
    let alone = Siding {
        width: Some(2.0),
        ..ONCE
    };
    assert_eq!(with(alone), Some(OpsError::Width));
    assert_eq!(with(wide(0.0)), Some(OpsError::Width));
    assert_eq!(with(wide(-1.0)), Some(OpsError::Width));
    assert_eq!(with(wide(f64::INFINITY)), Some(OpsError::Width));
    assert_eq!(with(wide(0.4)), None);
    assert_eq!(with(spring(0)), Some(OpsError::Spring));
    assert_eq!(with(spring(1)), None);
    assert_eq!(with(floor(-0.1)), Some(OpsError::Leave));
    assert_eq!(with(floor(f64::NAN)), Some(OpsError::Leave));
    for angle in [0.0, 90.0] {
        assert_eq!(with(entry(Entry::Ramp { angle })), Some(OpsError::Ramp));
    }
    let helix = Entry::Helix {
        angle: 3.0,
        diameter: 2.0,
    };
    assert_eq!(with(entry(helix)), Some(OpsError::Chord));
}

#[test]
fn a_level_of_a_side_begins_and_ends_with_the_tool_lifted_and_none_in_material_is_left_out() {
    for (walls, stock) in cases() {
        let how = Pass {
            stepdown: 1.5,
            ..PASS
        };
        let (setup, id) = ids();
        let tool = endmill(6.0);
        let climb = Direction::Climb;
        let (path, levels, _, _) = side_in_levels(
            &walls,
            &tool,
            &stock,
            &how,
            &Siding::ONCE,
            Some(CHORD),
            None,
            climb,
            setup,
            id,
        )
        .expect("path");
        let whole = passes(&walls, &stock, &how, &Siding::ONCE, Some(CHORD), None);
        assert_eq!(Ok(&path), whole.as_ref());
        assert!(levels.len() > 1 && levels[0] == 0);
        for &at in &levels {
            assert_eq!(path.steps[at].motion, Motion::Reposition);
            assert!(at == 0 || path.steps[at - 1].motion == Motion::Reposition);
        }
        // Every level meets material, so nothing is left out.
        let less = side_less_air(
            &walls,
            &tool,
            &stock,
            &how,
            &Siding::ONCE,
            Some(CHORD),
            None,
            climb,
            setup,
            id,
            0.01,
        );
        assert_eq!(less, Ok(path));
    }
}
