//! A `Side` run with wear compensation said beside its path.

use super::*;

/// Each tall case with nothing more stated, and with stock on its walls
/// taken in several times round and a spring pass.
fn sidings() -> Vec<(Extrude, Stock, Siding)> {
    let [(inside, window), (outside, boss)] = talls();
    let over = |stepover: f64, width: f64| Siding {
        stepover: Some(stepover),
        width: Some(width),
        spring: Some(2),
        ..Siding::ONCE
    };
    vec![
        (inside.clone(), window.clone(), Siding::ONCE),
        (outside.clone(), boss.clone(), Siding::ONCE),
        (inside, window, over(0.2, 0.5)),
        (outside, boss, over(2.0, 5.0)),
    ]
}

/// Nine high in three levels.
const LEVELS: Pass = Pass {
    stepdown: 3.0,
    ..PASS
};

const LEAD: f64 = 2.0;

fn worn(
    walls: &Extrude,
    stock: &Stock,
    more: &Siding,
    lead: Option<f64>,
    direction: Direction,
) -> Result<(Path, Vec<Wear>), OpsError> {
    let (setup, id) = ids();
    let tool = endmill(6.0);
    let chord = Some(CHORD);
    side_worn(
        walls, &tool, stock, &LEVELS, more, chord, lead, direction, setup, id,
    )
}

#[test]
fn the_poses_are_those_of_the_path_with_no_wear_compensation() {
    for (walls, stock, more) in sidings() {
        for direction in [Direction::Climb, Direction::Conventional] {
            let (setup, id) = ids();
            let plain = side_passes(
                &walls,
                &endmill(6.0),
                &stock,
                &LEVELS,
                &more,
                Some(CHORD),
                Some(LEAD),
                direction,
                setup,
                id,
            )
            .expect("path");
            let (path, wear) = worn(&walls, &stock, &more, Some(LEAD), direction).expect("worn");
            assert_eq!(path, plain);
            assert!(!wear.is_empty());
        }
    }
}

#[test]
fn the_shift_is_away_from_the_walls_about_the_tools_axis_and_flips_with_the_direction() {
    for (walls, stock, more) in sidings() {
        assert!(walls.axis().z.abs() < 0.95, "the frame really leans");
        for direction in [Direction::Climb, Direction::Conventional] {
            let (path, wear) = worn(&walls, &stock, &more, Some(LEAD), direction).expect("worn");
            // A cutter turning clockwise climbs with the walls on its
            // right, inside walls and outside them alike.
            let side = match direction {
                Direction::Climb => Shifted::Left,
                Direction::Conventional => Shifted::Right,
            };
            for w in &wear {
                assert_eq!(w.side, side);
                // Every move made with the shift on has the walls on
                // the other side of it: a little to the shift's side of
                // its middle is farther from them.
                for step in w.on + 1..w.off {
                    let (a, b) = (path.steps[step - 1].pose, path.steps[step].pose);
                    let way = b.tip - a.tip;
                    let Some(left) = a.axis.cross(way).unit() else {
                        continue;
                    };
                    let to_side = match w.side {
                        Shifted::Left => left,
                        Shifted::Right => left * -1.0,
                    };
                    let middle = a.tip + way * 0.5;
                    let off = |p: P3| off_the_walls(&walls, walls.locate(p).0);
                    assert!(
                        off(middle + to_side * 0.01) > off(middle + to_side * -0.01),
                        "step {step}"
                    );
                }
            }
        }
    }
}

#[test]
fn it_is_on_and_off_at_each_level_on_straight_moves_across_the_axis_round_the_pass_at_the_walls() {
    for (walls, stock, more) in sidings() {
        let (path, wear) = worn(&walls, &stock, &more, Some(LEAD), Direction::Climb).expect("worn");
        let (axis, steps) = (walls.axis(), &path.steps);
        assert_eq!(wear.len(), 3, "one at each level");
        let off = |step: usize| off_the_walls(&walls, walls.locate(steps[step].pose.tip).0);
        let height = |step: usize| walls.locate(steps[step].pose.tip).1;
        let mut before = 0;
        for w in &wear {
            assert!(before < w.on && w.on < w.off && w.off < steps.len() - 1);
            before = w.off;
            // Both moves cut, go somewhere, and stay at the level.
            for at in [w.on, w.off] {
                let way = steps[at].pose.tip - steps[at - 1].pose.tip;
                assert!(matches!(steps[at].motion, Motion::Cut { .. }));
                assert!(way.length() > 0.1, "{}", way.length());
                assert!(way.dot(axis).abs() < 1e-9);
            }
            // It goes off along the lead, and the tool lifts next.
            let out = steps[w.off].pose.tip - steps[w.off - 1].pose.tip;
            assert!((out.length() - LEAD).abs() < 1e-9);
            assert_eq!(steps[w.off + 1].motion, Motion::Reposition);
            // Between the two the tool is at the walls and at one
            // height, once round and once more for each spring pass.
            for step in w.on..w.off {
                assert!((off(step) - 3.0).abs() < CHORD + 1e-9, "{}", off(step));
                assert!((height(step) - height(w.on)).abs() < 1e-9);
            }
            let start = steps[w.on].pose.tip;
            let back = (w.on + 1..w.off)
                .filter(|step| (steps[*step].pose.tip - start).length() < 1e-9)
                .count();
            assert_eq!(back, 1 + more.spring.unwrap_or(0));
            // A time round farther from the walls is made before it
            // comes on.
            if more.stepover.is_some() {
                assert!(off(w.on - 1) > 3.0 + CHORD + 1e-6, "{}", off(w.on - 1));
                assert!(matches!(steps[w.on - 1].motion, Motion::Cut { .. }));
            }
        }
    }
}

#[test]
fn with_no_lead_it_is_refused() {
    for (walls, stock, more) in sidings() {
        assert_eq!(
            worn(&walls, &stock, &more, None, Direction::Climb).err(),
            Some(OpsError::WearLead)
        );
        let sound = |lead| worn_sound(&walls, &endmill(6.0), &LEVELS, &more, Some(CHORD), lead);
        assert_eq!(sound(None), Err(OpsError::WearLead));
        assert_eq!(sound(Some(LEAD)), Ok(()));
        assert_eq!(sound(Some(0.0)), Err(OpsError::Lead));
    }
}

#[test]
fn a_level_left_out_takes_its_wear_compensation_with_it_and_the_rest_keep_their_moves() {
    for (walls, stock, more) in sidings() {
        let climb = Direction::Climb;
        let (whole, worn) = worn(&walls, &stock, &more, Some(LEAD), climb).expect("path");
        let (setup, id) = ids();
        let tool = endmill(6.0);
        let chord = Some(CHORD);
        let (path, levels, _, _) = side_in_levels(
            &walls,
            &tool,
            &stock,
            &LEVELS,
            &more,
            chord,
            Some(LEAD),
            climb,
            setup,
            id,
        )
        .expect("path");
        assert_eq!((&path, levels.len(), worn.len()), (&whole, 3, 3));
        let ends = [levels[1], levels[2], path.steps.len()];
        // Every choice of levels to keep.
        for keep in 1..8_usize {
            let chosen: Vec<usize> = (0..3).filter(|k| keep & (1 << k) != 0).collect();
            let kept: Vec<(usize, usize)> = chosen.iter().map(|&k| (levels[k], ends[k])).collect();
            let (less, still) = worn_kept(path.clone(), &worn, &kept);
            let long: usize = kept.iter().map(|(from, to)| to - from).sum();
            assert_eq!((less.steps.len(), still.len()), (long, chosen.len()));
            for (now, &k) in still.iter().zip(&chosen) {
                let then = worn[k];
                assert_eq!(now.side, then.side);
                assert_eq!(now.off - now.on, then.off - then.on);
                // On and off during the moves they were, pose for pose.
                assert_eq!(
                    less.steps[now.on - 1..=now.off],
                    whole.steps[then.on - 1..=then.off]
                );
            }
            // They follow one another, none inside another.
            assert!(still.windows(2).all(|pair| pair[0].off < pair[1].on));
        }
        // In this stock every level meets material, so none is left out.
        let less = side_worn_less_air(
            &walls,
            &tool,
            &stock,
            &LEVELS,
            &more,
            chord,
            Some(LEAD),
            climb,
            setup,
            id,
            0.01,
        );
        assert_eq!(less, Ok((whole, worn)));
        let no_lead = side_worn_less_air(
            &walls, &tool, &stock, &LEVELS, &more, chord, None, climb, setup, id, 0.01,
        );
        assert_eq!(no_lead.err(), Some(OpsError::WearLead));
    }
}
