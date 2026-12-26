//! Programs written in a unit the machine states.

use bedev_math::{Portable, P3};
use bedev_path::{Contact, Motion, Path, SetupId, Step, ToolId};

use crate::tests::{arc_words, tilting, upright, SITS};
use crate::Restate;
use crate::{
    emit, emit_lines, emit_lines_in, read, EmitError, Machine, MachineError, Run, Unit, Writes,
};

fn writes(unit: Unit, word: &str, decimals: usize) -> Writes {
    Writes {
        unit,
        word: word.to_string(),
        decimals,
        speed_decimals: None,
        feed_decimals: None,
    }
}

/// A machine with a control that is told the unit of its program.
fn told(mut machine: Machine) -> Machine {
    machine.words.start[1] = "{units}".to_string();
    machine.words.writes = vec![writes(Unit::Mm, "G21", 3), writes(Unit::Inch, "G20", 4)];
    machine
}

/// Down, a cut and up, with the joints at these values in millimetres.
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
            step(at[1], Some(304.8)),
            step(at[2], Some(812.8)),
            step(at[3], None),
        ],
    }
}

fn run(path: &Path, origin: P3) -> Run<'_> {
    Run {
        path,
        speed: 3000.0,
        coolant: false,
        offset: 0,
        origin,
        cutting: Some(0.0),
        gauge: None,
        restate: Restate::Line,
        dwells: &[],
        pitch: None,
        wear: &[],
    }
}

const FLAT: [&[f64]; 4] = [
    &[-12.7, 25.4, 5.08],
    &[-12.7, 25.4, -0.508],
    &[50.0, 25.4, -0.508],
    &[50.0, 25.4, 5.08],
];

#[test]
fn a_program_in_inches_says_so_and_holds_every_length_and_feed_in_inches() {
    let machine = told(upright());
    let path = path(&machine, &FLAT, P3::ORIGIN);
    let (text, _) =
        emit_lines_in(&machine, &[run(&path, P3::ORIGIN)], Unit::Inch).expect("written");
    let expected = "\
%
G20
G90 G17
G53 G00 Z0
M06 T7
G54
M03 S3000.0000
G43 H7
G00 X-0.5000 Y1.0000
G00 X-0.5000 Y1.0000 Z0.2000
G01 X-0.5000 Y1.0000 Z-0.0200 F12.0000
G01 X1.9685 Y1.0000 Z-0.0200 F32.0000
G00 X1.9685 Y1.0000 Z0.2000
M09
M05
G53 G00 Z0
M30
%
";
    assert_eq!(text, expected);
    // Read back, it is millimetres: what was written, to half of the
    // last place of an inch.
    let sections = read(&machine, &text).expect("read");
    assert_eq!(sections[0].speed, 3000.0);
    for (m, at) in sections[0].moves.iter().zip(FLAT) {
        for (read, written) in m.values.iter().zip(at) {
            assert!((read - written).abs() <= 0.00005 * 25.4 + 1e-9, "{read}");
        }
    }
    assert!((sections[0].moves[3].values[0] - 49.9999).abs() < 1e-9);
    let feeds: Vec<Option<f64>> = sections[0].moves.iter().map(|m| m.feed).collect();
    assert_eq!(feeds[0], None);
    assert!((feeds[1].expect("a feed") - 304.8).abs() < 1e-9);
    assert!((feeds[2].expect("a feed") - 812.8).abs() < 1e-9);
}

#[test]
fn a_program_is_in_the_unit_asked_for_or_the_first_the_machine_states() {
    let plain = upright();
    let machine = told(upright());
    let path = path(&machine, &FLAT, P3::ORIGIN);
    let runs = [run(&path, P3::ORIGIN)];
    // In millimetres it is what a machine that states no unit writes,
    // with its own word where that one's line stands.
    let metric = emit(&machine, &runs).expect("written");
    assert_eq!(emit(&plain, &runs).as_ref(), Ok(&metric));
    assert_eq!(
        emit_lines_in(&machine, &runs, Unit::Mm)
            .map(|w| w.0)
            .as_ref(),
        Ok(&metric)
    );
    // A machine that states no unit writes millimetres whatever is
    // asked.
    assert_eq!(
        emit_lines_in(&plain, &runs, Unit::Inch),
        emit_lines(&plain, &runs)
    );
    // One that states inches alone writes inches whatever is asked.
    let mut only = told(upright());
    only.words.writes.remove(0);
    let inch = emit_lines_in(&machine, &runs, Unit::Inch).expect("written");
    assert_eq!(emit_lines_in(&only, &runs, Unit::Mm).as_ref(), Ok(&inch));
    assert_eq!(emit_lines(&only, &runs).as_ref(), Ok(&inch));
    assert!(inch.0.contains("\nG20\n") && metric.contains("\nG21\n"));
}

#[test]
fn a_turn_is_degrees_in_a_program_of_any_unit() {
    let machine = told(tilting());
    let at: [&[f64]; 4] = [
        &[-12.7, 25.4, 5.08, -30.0],
        &[-12.7, 25.4, -0.508, -30.0],
        &[50.8, 25.4, -0.508, -30.0],
        &[50.8, 25.4, 5.08, -30.0],
    ];
    let path = path(&machine, &at, SITS);
    let (text, _) = emit_lines_in(&machine, &[run(&path, SITS)], Unit::Inch).expect("written");
    assert!(text.contains("\nG00 A-30.0000\n"), "{text}");
    assert!(
        text.contains("\nG01 X2.0000 Y1.0000 Z-0.0200 A-30.0000 F32.0000\n"),
        "{text}"
    );
    let sections = read(&machine, &text).expect("read");
    for (m, s) in sections[0].moves.iter().zip(&path.steps) {
        let pose = machine.pose(&m.values, SITS);
        assert!((pose.tip - s.pose.tip).length() < 1e-6);
        assert!((pose.axis - s.pose.axis).length() < 1e-9);
    }
}

#[test]
fn an_arc_in_inches_reads_back_to_the_poses_in_millimetres() {
    let mut machine = upright();
    machine.words = arc_words();
    let machine = told(machine);
    // A quarter circle of radius 25.4 about the origin, in chords.
    let mut steps = vec![(25.4, 0.0, 5.0, None), (25.4, 0.0, -1.27, Some(304.8))];
    for i in 1..=30 {
        let (sin, cos) = (f64::from(i) * 3.0).to_radians().psin_cos();
        steps.push((25.4 * cos, 25.4 * sin, -1.27, Some(812.8)));
    }
    steps.push((0.0, 25.4, 5.0, None));
    let path = Path {
        setup: SetupId(0),
        tool: ToolId(7),
        steps: steps
            .into_iter()
            .map(|(x, y, z, feed)| Step {
                pose: machine.pose(&[x, y, z], P3::ORIGIN),
                motion: match feed {
                    None => Motion::Reposition,
                    Some(feed) => Motion::Cut {
                        contact: Contact::Flank,
                        feed,
                    },
                },
            })
            .collect(),
    };
    let runs = [run(&path, P3::ORIGIN)];
    let (text, _) = emit_lines_in(&machine, &runs, Unit::Inch).expect("written");
    assert!(
        text.contains("\nG17\nG03 X0.0000 Y1.0000 I-1.0000 J0.0000 F32.0000\n"),
        "{text}"
    );
    let sections = read(&machine, &text).expect("read");
    let arc = sections[0]
        .moves
        .iter()
        .find_map(|m| m.arc)
        .expect("an arc");
    assert!(arc.centre[0].abs() < 1e-9 && arc.centre[1].abs() < 1e-9);
    let last = sections[0].moves.iter().rev().nth(1).expect("a move");
    assert!((last.values[1] - 25.4).abs() < 1e-9);
}

#[test]
fn travel_is_held_against_the_joints_in_millimetres_whatever_the_unit() {
    let machine = told(upright());
    let far: [&[f64]; 4] = [
        &[-12.7, 25.4, 5.08],
        &[-12.7, 25.4, -0.508],
        &[600.0, 25.4, -0.508],
        &[600.0, 25.4, 5.08],
    ];
    let path = path(&machine, &far, P3::ORIGIN);
    match emit_lines_in(&machine, &[run(&path, P3::ORIGIN)], Unit::Inch).err() {
        Some(EmitError::Travel {
            word, needs, has, ..
        }) => {
            assert_eq!(word, "X");
            assert!((needs - 612.7).abs() < 1e-9 && (has - 500.0).abs() < 1e-9);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn units_that_could_not_be_written_or_told_apart_are_refused() {
    let with = |change: fn(&mut Machine)| {
        let mut machine = told(upright());
        change(&mut machine);
        machine.check()
    };
    assert_eq!(with(|_| {}), Ok(()));
    assert_eq!(
        with(|m| m.words.start[1] = "G21".to_string()),
        Err(MachineError::Units)
    );
    assert_eq!(
        with(|m| m.words.writes[1].unit = Unit::Mm),
        Err(MachineError::Units)
    );
    assert_eq!(
        with(|m| m.words.writes[1].word = "G21".to_string()),
        Err(MachineError::Units)
    );
    assert_eq!(
        with(|m| m.words.writes[1].word = String::new()),
        Err(MachineError::Units)
    );
    assert_eq!(
        with(|m| m.words.writes[1].word = "{units}".to_string()),
        Err(MachineError::Units)
    );
    assert_eq!(
        with(|m| m.words.writes[1].decimals = 10),
        Err(MachineError::Decimals)
    );
    // A unit's word is a line like any other: it may not move the tool.
    assert_eq!(
        with(|m| m.words.writes[0].word = "G00".to_string()),
        Err(MachineError::LineMoves("G00".to_string()))
    );
    // Without a unit stated there is nothing to stand where one goes.
    assert_eq!(
        with(|m| m.words.writes.clear()),
        Err(MachineError::Blank("{units}".to_string()))
    );
}

#[test]
fn a_speed_and_a_feed_are_written_with_the_places_stated_for_them() {
    let mut machine = upright();
    machine.words.speed_decimals = Some(0);
    machine.words.feed_decimals = Some(1);
    let path = path(&machine, &FLAT, P3::ORIGIN);
    let spun = |speed: f64| Run {
        speed,
        ..run(&path, P3::ORIGIN)
    };
    let text = emit(&machine, &[spun(3000.4)]).expect("written");
    assert!(text.contains("\nM03 S3000\n"), "{text}");
    assert!(
        text.contains("\nG01 X-12.700 Y25.400 Z-0.508 F304.8\n"),
        "{text}"
    );
    assert!(text.contains("\nG01 X50.000 Y25.400 Z-0.508 F812.8\n"));
    // A whole number reads back, to half of the last place it shows.
    let sections = read(&machine, &text).expect("read");
    assert_eq!(sections[0].speed, 3000.0);
    // A speed the places cannot show to within half a turn is another.
    let mut fine = machine.clone();
    fine.words.speed_decimals = Some(1);
    let other = text.replace("S3000", "S3000.0");
    assert!(read(&fine, &other).is_ok());
    // What states no places of its own writes them with the rest.
    let plain = emit(&upright(), &[spun(3000.0)]).expect("written");
    assert!(plain.contains("\nM03 S3000.000\n"));
    assert!(plain.contains(" F304.800\n"));
}

#[test]
fn a_unit_states_the_places_of_a_speed_and_a_feed_of_its_own() {
    let mut machine = told(upright());
    machine.words.writes[1].speed_decimals = Some(0);
    machine.words.writes[1].feed_decimals = Some(2);
    let path = path(&machine, &FLAT, P3::ORIGIN);
    let runs = [run(&path, P3::ORIGIN)];
    let (inch, _) = emit_lines_in(&machine, &runs, Unit::Inch).expect("written");
    assert!(inch.contains("\nM03 S3000\n"), "{inch}");
    assert!(
        inch.contains("\nG01 X-0.5000 Y1.0000 Z-0.0200 F12.00\n"),
        "{inch}"
    );
    let sections = read(&machine, &inch).expect("read");
    assert!((sections[0].moves[2].feed.expect("a feed") - 812.8).abs() < 1e-9);
    // The other unit keeps its own.
    let (metric, _) = emit_lines_in(&machine, &runs, Unit::Mm).expect("written");
    assert!(metric.contains("\nM03 S3000.000\n") && metric.contains(" F304.800\n"));
    assert_eq!(
        emit(&told(upright()), &runs).as_ref(),
        Ok(&metric),
        "a unit's places are its own"
    );
    let with = |change: fn(&mut Machine)| {
        let mut machine = told(upright());
        change(&mut machine);
        machine.check()
    };
    assert_eq!(
        with(|m| m.words.writes[0].speed_decimals = Some(10)),
        Err(MachineError::Decimals)
    );
    assert_eq!(
        with(|m| m.words.writes[1].feed_decimals = Some(10)),
        Err(MachineError::Decimals)
    );
    let mut plain = upright();
    plain.words.feed_decimals = Some(10);
    assert_eq!(plain.check(), Err(MachineError::Decimals));
}
