//! A machine with two joints that turn the part, the second carried by
//! the first.

use bedev_math::{Portable, P3, V3};
use bedev_path::{Contact, Motion, Path, Pose, SetupId, Step, ToolId};

use crate::tests::{tilting, upright, SITS};
use crate::Restate;
use crate::{emit, read, Carried, EmitError, Joint, Machine, MachineError, Run};

fn turn(word: &str, carries: Carried, axis: V3, through: P3, min: f64, max: f64) -> Joint {
    Joint::Rotary {
        word: word.to_string(),
        carries,
        axis,
        through,
        min,
        max,
    }
}

/// The upright mill on a table that tilts the part about a line along
/// its first slide and turns it about a line that, with every joint at
/// nothing, stands up beside the first and does not meet it.
fn trunnion(c_min: f64, c_max: f64) -> Machine {
    let mut machine = upright();
    machine.joints.push(turn(
        "A",
        Carried::Part,
        V3::X,
        P3::new(0.0, 20.0, -60.0),
        -90.0,
        120.0,
    ));
    machine.joints.push(turn(
        "C",
        Carried::Part,
        V3::Z,
        P3::new(3.0, 25.0, -45.0),
        c_min,
        c_max,
    ));
    machine
}

/// A trunnion whose second joint turns many times either way.
fn free() -> Machine {
    trunnion(-3600.0, 3600.0)
}

/// The axis the tool stands along in the part's frame with the two
/// joints that turn at these values.
fn axis(machine: &Machine, a: f64, c: f64) -> V3 {
    machine.pose(&[0.0, 0.0, 0.0, a, c], SITS).axis
}

fn at(tip: P3, axis: V3) -> Pose {
    Pose { tip, axis }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn a_machine_with_two_turns_that_carry_the_part_is_sound() {
    assert_eq!(free().check(), Ok(()));
    let with = |change: fn(&mut Machine)| {
        let mut m = free();
        change(&mut m);
        m.check()
    };
    // The first turn about the spindle never leans the tool.
    assert_eq!(
        with(|m| m.joints.swap(3, 4)),
        Err(MachineError::Rotary("C".to_string()))
    );
    // The second turns about the first's direction.
    assert_eq!(
        with(|m| m.joints[4] = turn("C", Carried::Part, V3::X, P3::ORIGIN, -90.0, 90.0)),
        Err(MachineError::SameTurn("C".to_string()))
    );
    assert_eq!(
        with(|m| m.joints[4] = turn("C", Carried::Tool, V3::Z, P3::ORIGIN, -90.0, 90.0)),
        Err(MachineError::Rotary("C".to_string()))
    );
    // A slide that carries the part rides on the turns.
    assert_eq!(
        with(|m| {
            m.joints.remove(1);
            m.joints.push(Joint::Linear {
                word: "Y".to_string(),
                carries: Carried::Part,
                direction: V3::Y,
                min: 0.0,
                max: 400.0,
            });
        }),
        Err(MachineError::Rotary("A".to_string()))
    );
    assert_eq!(
        with(|m| m
            .joints
            .push(turn("B", Carried::Part, V3::Y, P3::ORIGIN, -90.0, 90.0))),
        Err(MachineError::Chain)
    );
    // Two turns about lines that are neither the spindle's are sound.
    assert_eq!(
        with(|m| m.joints[4] = turn("B", Carried::Part, V3::Y, P3::ORIGIN, -90.0, 90.0)),
        Ok(())
    );
}

#[test]
fn the_second_turns_line_is_carried_by_the_first() {
    let machine = free();
    // With every joint at nothing the second line is where it is said
    // to be, and a point on it stays where it is however it turns.
    let on = P3::new(3.0, 25.0, -45.0) - SITS;
    for c in [-170.0, 0.0, 33.0, 400.0] {
        let pose = machine.pose(&[on.x, on.y, on.z + 7.0, 0.0, c], SITS);
        assert!((pose.tip - (P3::ORIGIN + on + V3::Z * 7.0)).length() < 1e-9);
    }
    // Tilted by the first, the slides that reach the same point of the
    // part are the second's line turned by the first.
    let (sin, cos) = (-30.0_f64).to_radians().psin_cos();
    let a_line = P3::new(0.0, 20.0, -60.0) - SITS;
    let rel = on - a_line;
    let tilted = a_line + V3::new(rel.x, rel.y * cos - rel.z * sin, rel.y * sin + rel.z * cos);
    for c in [-90.0, 0.0, 250.0] {
        let pose = machine.pose(&[tilted.x, tilted.y, tilted.z, -30.0, c], SITS);
        assert!((pose.tip - (P3::ORIGIN + on)).length() < 1e-9, "{c}");
    }
}

#[test]
fn every_reachable_pose_comes_back_from_its_joint_values() {
    let machine = free();
    let tip = P3::new(12.5, -7.25, 3.125);
    let tilts = [
        -90.0, -89.9999, -60.0, -1e-7, -1e-11, 0.0, 1e-11, 1e-7, 15.0, 90.0, 119.9999, 120.0,
    ];
    let turns = [-170.0, -90.0, 0.0, 45.0, 179.9, 180.0, 359.0, 725.0];
    for a in tilts {
        for c in turns {
            let pose = at(tip, axis(&machine, a, c));
            for near in [vec![], vec![0.0, 0.0, 0.0, -45.0, 300.0]] {
                let values = machine
                    .values_near(&pose, SITS, &near)
                    .unwrap_or_else(|| panic!("A{a} C{c} reached"));
                // Within the limits, to the slack a limit is held to.
                assert!(
                    (-90.0 - 1e-9..=120.0 + 1e-9).contains(&values[3]),
                    "{values:?}"
                );
                let back = machine.pose(&values, SITS);
                assert!(
                    (back.tip - pose.tip).length() < 1e-9,
                    "A{a} C{c} {values:?}"
                );
                assert!(
                    (back.axis - pose.axis).length() < 1e-9,
                    "A{a} C{c} {values:?}"
                );
            }
        }
    }
}

#[test]
fn a_second_line_that_leans_comes_back_from_its_joint_values_too() {
    let mut machine = free();
    machine.joints[4] = turn(
        "C",
        Carried::Part,
        V3::new(0.0, 0.6, 0.8),
        P3::new(3.0, 25.0, -45.0),
        -400.0,
        400.0,
    );
    machine.check().expect("sound");
    let tip = P3::new(-4.0, 9.5, 1.25);
    for a in [-89.0, -36.87, -5.0, 0.0, 1e-9, 20.0, 110.0] {
        for c in [-300.0, -45.0, 0.0, 1e-9, 90.0, 180.0, 333.0] {
            let pose = at(tip, axis(&machine, a, c));
            let values = machine.values(&pose, SITS).expect("reached");
            let back = machine.pose(&values, SITS);
            assert!(
                (back.tip - pose.tip).length() < 1e-9,
                "A{a} C{c} {values:?}"
            );
            assert!(
                (back.axis - pose.axis).length() < 1e-9,
                "A{a} C{c} {values:?}"
            );
        }
    }
}

#[test]
fn an_axis_past_the_tilts_limits_has_no_joint_values() {
    let machine = free();
    let tip = P3::ORIGIN;
    assert_eq!(
        machine.values(&at(tip, V3::new(0.0, 0.0, -1.0)), SITS),
        None
    );
    let (sin, cos) = 150.0_f64.to_radians().psin_cos();
    assert_eq!(machine.values(&at(tip, V3::new(sin, 0.0, cos)), SITS), None);
    // Leaning less than the tilt reaches, any way round, is reached.
    for c in [0.0, 90.0, 200.0] {
        let lean = axis(&machine, 119.0, c);
        assert!(machine.values(&at(tip, lean), SITS).is_some());
    }
}

#[test]
fn a_part_on_its_side_is_turned_to_either_end_of_the_tilt() {
    let machine = free();
    let tip = P3::new(2.0, -3.0, 4.0);
    let side = |a: f64| at(tip, axis(&machine, a, 0.0));
    // From nothing, a quarter turn back is less than a quarter turn on
    // and a half turn of the table.
    let back = machine.values(&side(-90.0), SITS).expect("reached");
    assert!(close(back[3], -90.0) && close(back[4], 0.0), "{back:?}");
    let on = machine.values(&side(90.0), SITS).expect("reached");
    assert!(close(on[3], 90.0) && close(on[4], 0.0), "{on:?}");
    // From one end to the other side, the tilt over and the table's half
    // turn move as far, and the greater tilt is taken.
    let over = machine
        .values_near(&side(90.0), SITS, &back)
        .expect("reached");
    assert!(close(over[3], 90.0) && close(over[4], 0.0), "{over:?}");
    let over = machine
        .values_near(&side(-90.0), SITS, &on)
        .expect("reached");
    assert!(
        close(over[3], 90.0) && close(over[4].abs(), 180.0),
        "{over:?}"
    );
    // A tilt a hair past the limit is reached the other way.
    let past = machine.values(&side(-90.001), SITS).expect("reached");
    assert!(close(past[3], 90.001), "{past:?}");
    for values in [back, on, past] {
        assert!((machine.pose(&values, SITS).tip - tip).length() < 1e-9);
    }
}

#[test]
fn of_the_two_ways_to_an_axis_the_one_that_moves_least_is_taken() {
    let machine = free();
    let pose = at(P3::ORIGIN, axis(&machine, -30.0, 10.0));
    // From nothing, tilting back and turning a half turn moves farther.
    let values = machine.values(&pose, SITS).expect("reached");
    assert!(
        close(values[3], -30.0) && close(values[4], 10.0),
        "{values:?}"
    );
    // From the other way's neighbourhood, that way is taken.
    let near = [0.0, 0.0, 0.0, 20.0, -160.0];
    let values = machine.values_near(&pose, SITS, &near).expect("reached");
    assert!(
        close(values[3], 30.0) && close(values[4], -170.0),
        "{values:?}"
    );
}

#[test]
fn the_turn_is_kept_near_where_it_was_and_not_unwound_to_nothing() {
    let machine = trunnion(-400.0, 400.0);
    let pose = at(P3::ORIGIN, axis(&machine, -30.0, -5.0));
    let values = machine.values(&pose, SITS).expect("reached");
    assert!(close(values[4], -5.0), "{values:?}");
    let near = [0.0, 0.0, 0.0, -30.0, 350.0];
    let values = machine.values_near(&pose, SITS, &near).expect("reached");
    assert!(
        close(values[3], -30.0) && close(values[4], 355.0),
        "{values:?}"
    );
}

#[test]
fn standing_along_the_second_line_keeps_that_turn_where_it_was() {
    let machine = free();
    let up = at(P3::new(4.0, 5.0, 6.0), V3::Z);
    assert_eq!(machine.values(&up, SITS).expect("reached")[3..], [0.0, 0.0]);
    let near = [0.0, 0.0, 0.0, -40.0, 250.0];
    let values = machine.values_near(&up, SITS, &near).expect("reached");
    assert_eq!(values[3..], [0.0, 250.0]);
    let back = machine.pose(&values, SITS);
    assert!((back.tip - up.tip).length() < 1e-9);
    // Kept at the limit nearest where it was, when that is past them.
    let limited = trunnion(-90.0, 90.0);
    let values = limited.values_near(&up, SITS, &near).expect("reached");
    assert_eq!(values[3..], [0.0, 90.0]);
}

#[test]
fn a_turn_that_goes_round_and_round_follows_the_axis_without_jumping() {
    let machine = free();
    let mut near = vec![0.0; 5];
    for k in 0..=30 {
        let c = 30.0 * f64::from(k);
        let pose = at(P3::new(1.0, 2.0, 3.0), axis(&machine, -45.0, c));
        let values = machine.values_near(&pose, SITS, &near).expect("reached");
        assert!(
            close(values[3], -45.0) && close(values[4], c),
            "{k} {values:?}"
        );
        near = values;
    }
}

#[test]
fn one_turn_is_kept_near_where_it_was_too() {
    let mut machine = tilting();
    if let Joint::Rotary { min, max, .. } = &mut machine.joints[3] {
        (*min, *max) = (-720.0, 720.0);
    }
    let pose = at(P3::ORIGIN, axis_of_one(&machine, -30.0));
    assert!(close(
        machine.values(&pose, SITS).expect("reached")[3],
        -30.0
    ));
    let near = [0.0, 0.0, 0.0, 300.0];
    let values = machine.values_near(&pose, SITS, &near).expect("reached");
    assert!(close(values[3], 330.0), "{values:?}");
}

fn axis_of_one(machine: &Machine, a: f64) -> V3 {
    machine.pose(&[0.0, 0.0, 0.0, a], SITS).axis
}

/// Down, a cut and up, the tool along the axis the joints that turn put
/// it at.
fn leaning(machine: &Machine, a: f64, c: f64, setup: u32) -> Path {
    let step = |x: f64, y: f64, z: f64, feed: Option<f64>| Step {
        pose: machine.pose(&[x, y, z, a, c], SITS),
        motion: match feed {
            None => Motion::Reposition,
            Some(feed) => Motion::Cut {
                contact: Contact::Face,
                feed,
            },
        },
    };
    Path {
        setup: SetupId(setup),
        tool: ToolId(7),
        steps: vec![
            step(-5.0, 1.0, 5.0, None),
            step(-5.0, 1.0, -0.5, Some(300.0)),
            step(65.0, 1.0, -0.5, Some(800.0)),
            step(65.0, 1.0, 5.0, None),
        ],
    }
}

fn run(path: &Path) -> Run<'_> {
    Run {
        path,
        speed: 3000.0,
        coolant: false,
        offset: 0,
        origin: SITS,
        cutting: Some(0.0),
        gauge: None,
        restate: Restate::Line,
        dwells: &[],
        pitch: None,
        wear: &[],
    }
}

#[test]
fn both_turns_are_written_before_the_tool_comes_and_on_every_move() {
    let machine = free();
    let mut paths: Vec<Path> = [10.0, 100.0, 190.0, 280.0, 370.0]
        .into_iter()
        .map(|c| leaning(&machine, -30.0, c, 0))
        .collect();
    paths.push(leaning(&machine, 0.0, 0.0, 0));
    let runs: Vec<Run> = paths.iter().map(run).collect();
    let text = emit(&machine, &runs).expect("written");
    let turns: Vec<&str> = text.lines().filter(|l| l.starts_with("G00 A")).collect();
    // Each path is kept near the one before, past a whole turn, and the
    // last stands along the second line and so keeps it.
    assert_eq!(
        turns,
        [
            "G00 A-30.000 C10.000",
            "G00 A-30.000 C100.000",
            "G00 A-30.000 C190.000",
            "G00 A-30.000 C280.000",
            "G00 A-30.000 C370.000",
            "G00 A0.000 C370.000",
        ],
        "{text}"
    );
    for line in text.lines().filter(|l| l.starts_with("G01")) {
        assert!(line.contains(" A") && line.contains(" C"), "{line}");
    }
    let sections = read(&machine, &text).expect("read");
    for (section, path) in sections.iter().zip(&paths) {
        for (m, s) in section.moves.iter().zip(&path.steps) {
            let pose = machine.pose(&m.values, SITS);
            assert!((pose.tip - s.pose.tip).length() < 2e-3);
            assert!((pose.axis - s.pose.axis).length() < 1e-5);
        }
    }
}

#[test]
fn each_setup_starts_its_turns_from_nothing() {
    let mut machine = free();
    machine.words.setup_change = vec!["M00".to_string()];
    // The first setup leaves the second joint a whole turn on.
    let mut paths: Vec<Path> = [10.0, 100.0, 190.0, 280.0, 370.0]
        .into_iter()
        .map(|c| leaning(&machine, -30.0, c, 0))
        .collect();
    paths.push(leaning(&machine, -30.0, 10.0, 1));
    let runs: Vec<Run> = paths.iter().map(run).collect();
    let both = emit(&machine, &runs).expect("written");
    let alone = emit(&machine, &runs[5..]).expect("written");
    let turn = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|l| l.starts_with("G00 A"))
            .map(str::to_string)
            .collect()
    };
    assert_eq!(turn(&both)[4], "G00 A-30.000 C370.000");
    assert_eq!(turn(&both)[5], "G00 A-30.000 C10.000");
    assert_eq!(turn(&alone), ["G00 A-30.000 C10.000"]);
}

#[test]
fn a_cut_that_turns_the_tool_is_refused_where_the_words_have_no_inverse_time() {
    let machine = free();
    let mut path = leaning(&machine, -30.0, 10.0, 0);
    path.steps[2].pose.axis = axis(&machine, -30.0, 11.0);
    assert_eq!(
        emit(&machine, &[run(&path)]).err(),
        Some(EmitError::Turns { path: 0, step: 2 })
    );
}
