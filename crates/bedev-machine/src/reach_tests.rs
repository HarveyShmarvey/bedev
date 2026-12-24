//! Where a program takes the joints, as the machine counts them.

use bedev_math::{P3, V3};
use bedev_path::{Contact, Motion, Path, SetupId, Step, ToolId};

use crate::tests::{lying, tilting, upright};
use crate::Restate;
use crate::{emit_reached_in, Machine, Reached, Run, Unit, Writes};

/// Down, a cut and up, with the joints at these values.
fn path(machine: &Machine, at: &[&[f64]], origin: P3) -> Path {
    let step = |values: &[f64], feed: Option<f64>| Step {
        pose: machine.pose(values, origin),
        motion: match feed {
            None => Motion::Reposition,
            Some(feed) => Motion::Cut {
                contact: Contact::Face,
                feed,
            },
        },
    };
    Path {
        setup: SetupId(0),
        tool: ToolId(7),
        steps: vec![
            step(at[0], None),
            step(at[1], Some(300.0)),
            step(at[2], Some(800.0)),
            step(at[3], None),
        ],
    }
}

fn run(path: &Path, origin: P3, gauge: Option<f64>) -> Run<'_> {
    Run {
        path,
        speed: 3000.0,
        coolant: false,
        offset: 0,
        origin,
        cutting: Some(0.0),
        gauge,
        restate: Restate::Line,
        dwells: &[],
        pitch: None,
        wear: &[],
    }
}

fn reached(machine: &Machine, run: Run, unit: Unit) -> Vec<Reached> {
    let emitted = emit_reached_in(machine, &[run], unit).expect("written");
    assert_eq!(emitted.reached.len(), 1);
    emitted.reached[0].clone()
}

fn close(reached: Reached, least: f64, greatest: f64) {
    match reached {
        Reached::Between {
            least: l,
            greatest: g,
        } => assert!(
            (l - least).abs() < 1e-9 && (g - greatest).abs() < 1e-9,
            "{l} to {g}, not {least} to {greatest}"
        ),
        Reached::NoGauge => panic!("not known, and not {least} to {greatest}"),
    }
}

const FLAT: [&[f64]; 4] = [
    &[-12.7, 25.4, 5.08],
    &[-12.7, 25.4, -0.508],
    &[50.0, 25.4, -0.508],
    &[50.0, 25.4, 5.08],
];

#[test]
fn a_slide_is_where_the_setup_and_the_tools_length_put_it() {
    // The same values are written wherever the setup is, and take the
    // slides to different places.
    let machine = upright();
    let origin = P3::new(100.0, 170.0, -220.0);
    let path = path(&machine, &FLAT, origin);
    let reached = reached(&machine, run(&path, origin, Some(120.0)), Unit::Mm);
    close(reached[0], 87.3, 150.0);
    close(reached[1], 195.4, 195.4);
    // The spindle's gauge line is the tool's length above its tip.
    close(reached[2], -220.0 - 0.508 + 120.0, -220.0 + 5.08 + 120.0);
}

#[test]
fn a_slide_along_the_spindle_is_not_known_without_the_tools_length() {
    let machine = upright();
    let origin = P3::new(100.0, 170.0, -220.0);
    let path = path(&machine, &FLAT, origin);
    let reached = reached(&machine, run(&path, origin, None), Unit::Mm);
    close(reached[0], 87.3, 150.0);
    close(reached[1], 195.4, 195.4);
    assert_eq!(reached[2], Reached::NoGauge);
}

#[test]
fn the_machines_count_puts_the_gauge_line_over_the_tip_whichever_way_the_spindle_points() {
    // With every slide at its value as the machine counts it, the
    // gauge line is the tool's length from the tip along the spindle,
    // on a machine whose spindle is along no axis and whose table moves.
    let machine = lying();
    let origin = P3::new(30.0, -40.0, 55.0);
    let gauge = 90.0;
    let shifts = machine.past_offset(origin, Some(gauge));
    let gauge_line = machine
        .joints
        .iter()
        .zip(&shifts)
        .fold(V3::new(0.0, 0.0, 0.0), |at, (joint, shift)| {
            at + joint.tip_moves() * shift.expect("known")
        });
    let meant = (origin - P3::ORIGIN) + machine.spindle * gauge;
    assert!((gauge_line - meant).length() < 1e-9);
    // Only the slide along the spindle needs the length.
    let unknown = machine.past_offset(origin, None);
    assert_eq!(unknown[0], shifts[0]);
    assert_eq!(unknown[1], shifts[1]);
    assert_eq!(unknown[2], None);
}

#[test]
fn a_joint_that_turns_is_where_the_program_says() {
    let machine = tilting();
    let origin = P3::new(100.0, 170.0, -220.0);
    let at: [&[f64]; 4] = [
        &[10.0, 20.0, 5.0, 90.0],
        &[10.0, 20.0, -1.0, 90.0],
        &[60.0, 20.0, -1.0, 90.0],
        &[60.0, 20.0, 5.0, 90.0],
    ];
    let path = path(&machine, &at, origin);
    let reached = reached(&machine, run(&path, origin, Some(100.0)), Unit::Mm);
    // The slides are where they are written from the setup's origin,
    // however the part is turned.
    close(reached[0], 110.0, 160.0);
    close(reached[1], 190.0, 190.0);
    close(reached[2], -121.0, -115.0);
    close(reached[3], 90.0, 90.0);
}

#[test]
fn a_program_in_inches_takes_the_slides_to_the_same_millimetres() {
    let mut machine = tilting();
    machine.words.start[1] = "{units}".to_string();
    let writes = |unit, word: &str, decimals| Writes {
        unit,
        word: word.to_string(),
        decimals,
        speed_decimals: None,
        feed_decimals: None,
    };
    machine.words.writes = vec![writes(Unit::Mm, "G21", 3), writes(Unit::Inch, "G20", 4)];
    let origin = P3::new(100.0, 170.0, -220.0);
    let at: [&[f64]; 4] = [
        &[10.0, 20.0, 5.0, 90.0],
        &[10.0, 20.0, -1.0, 90.0],
        &[60.0, 20.0, -1.0, 90.0],
        &[60.0, 20.0, 5.0, 90.0],
    ];
    let path = path(&machine, &at, origin);
    let reached = reached(&machine, run(&path, origin, Some(100.0)), Unit::Inch);
    close(reached[0], 110.0, 160.0);
    close(reached[1], 190.0, 190.0);
    close(reached[2], -121.0, -115.0);
    close(reached[3], 90.0, 90.0);
}

#[test]
fn each_step_stands_between_the_least_and_greatest_the_machine_counts() {
    let mut machine = tilting();
    machine.words.start[1] = "{units}".to_string();
    let writes = |unit, word: &str, decimals| Writes {
        unit,
        word: word.to_string(),
        decimals,
        speed_decimals: None,
        feed_decimals: None,
    };
    machine.words.writes = vec![writes(Unit::Mm, "G21", 3), writes(Unit::Inch, "G20", 4)];
    let origin = P3::new(100.0, 170.0, -220.0);
    let at: [&[f64]; 4] = [
        &[10.0, 20.0, 5.0, 90.0],
        &[10.0, 20.0, -1.0, 90.0],
        &[60.0, 20.0, -1.0, 90.0],
        &[60.0, 20.0, 5.0, 90.0],
    ];
    let path = path(&machine, &at, origin);
    // Half of the last place each unit writes, in millimetres.
    for (unit, half) in [(Unit::Mm, 0.0005), (Unit::Inch, 0.00127)] {
        let emitted =
            emit_reached_in(&machine, &[run(&path, origin, Some(100.0))], unit).expect("written");
        let joints = &emitted.joints[0];
        assert_eq!(joints.steps(), 4);
        let counted: Vec<Vec<f64>> = (0..joints.steps())
            .map(|step| joints.counted_at(step).map(|c| c.expect("known")).collect())
            .collect();
        for (j, reached) in emitted.reached[0].iter().enumerate() {
            let Reached::Between { least, greatest } = *reached else {
                panic!("{reached:?}");
            };
            let of_joint = || counted.iter().map(|step| step[j]);
            let (low, high) = (
                of_joint().fold(f64::INFINITY, f64::min),
                of_joint().fold(f64::NEG_INFINITY, f64::max),
            );
            assert!(
                (low - least).abs() <= half + 1e-9,
                "{unit:?} {j}: {low} {least}"
            );
            assert!(
                (high - greatest).abs() <= half + 1e-9,
                "{unit:?} {j}: {high} {greatest}"
            );
        }
        // The first step, as the machine counts it, whatever the unit.
        for (c, known) in counted[0].iter().zip([110.0, 190.0, -115.0, 90.0]) {
            assert!((c - known).abs() <= half + 1e-9, "{unit:?}: {c} {known}");
        }
        assert_eq!(joints.counted_at(4).count(), 0);
    }
}

#[test]
fn a_slide_along_the_spindle_is_not_counted_without_a_gauge_length() {
    let machine = upright();
    let origin = P3::new(100.0, 170.0, -220.0);
    let at: [&[f64]; 4] = [
        &[10.0, 20.0, 5.0],
        &[10.0, 20.0, -1.0],
        &[60.0, 20.0, -1.0],
        &[60.0, 20.0, 5.0],
    ];
    let path = path(&machine, &at, origin);
    let emitted =
        emit_reached_in(&machine, &[run(&path, origin, None)], Unit::Mm).expect("written");
    for (step, x) in [110.0, 110.0, 160.0, 160.0].into_iter().enumerate() {
        let counted: Vec<Option<f64>> = emitted.joints[0].counted_at(step).collect();
        assert_eq!(counted, [Some(x), Some(190.0), None]);
        let known = emitted.reached[0].iter().map(|r| *r != Reached::NoGauge);
        assert!(known.eq(counted.iter().map(Option::is_some)));
    }
}
