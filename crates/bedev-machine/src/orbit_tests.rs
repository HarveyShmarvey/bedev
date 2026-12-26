//! Where the slides stand while the part turns between paths.

use bedev_math::Portable;
use bedev_path::{Contact, Motion, Path, Pose, SetupId, Step, ToolId};

use crate::tests::{tilting, upright, SITS};
use crate::Restate;
use crate::{
    emit_reached_in, Emitted, Machine, MachineError, Orbit, Reposition, Run, Unit, Writes,
};

/// The tilting mill, which says its third slide stands at nothing while
/// its table turns.
fn orbiting() -> Machine {
    let mut machine = tilting();
    machine.words.orbit_at = vec![("Z".to_string(), 0.0)];
    machine
}

/// Down, a cut and up, on the part turned to an angle.
fn tilted(machine: &Machine, degrees: f64) -> Path {
    let step = |x: f64, z: f64, feed: Option<f64>| Step {
        pose: machine.pose(&[x, 1.0, z, degrees], SITS),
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
            step(-5.0, 5.0, None),
            step(-5.0, -0.5, Some(300.0)),
            step(65.0, -0.5, Some(800.0)),
            step(65.0, 5.0, None),
        ],
    }
}

fn run(path: &Path, gauge: Option<f64>) -> Run<'_> {
    Run {
        path,
        speed: 3000.0,
        coolant: false,
        offset: 0,
        origin: SITS,
        cutting: Some(0.0),
        gauge,
        restate: Restate::Line,
        dwells: &[],
        pitch: None,
        wear: &[],
    }
}

fn written(machine: &Machine, runs: &[Run]) -> Emitted {
    emit_reached_in(machine, runs, Unit::Mm).expect("written")
}

fn near(a: &Pose, b: &Pose) -> bool {
    (a.tip - b.tip).length() < 1e-9 && (a.axis - b.axis).length() < 1e-12
}

#[test]
fn only_a_slide_may_stand_at_a_value_within_its_limits_while_the_part_turns() {
    let with = |orbit_at: &[(&str, f64)]| {
        let mut machine = tilting();
        machine.words.orbit_at = orbit_at.iter().map(|(w, v)| (w.to_string(), *v)).collect();
        machine.check()
    };
    let refused = |word: &str| Err(MachineError::OrbitAt(word.to_string()));
    assert_eq!(with(&[("Z", 0.0)]), Ok(()));
    assert_eq!(with(&[("X", 250.0), ("Y", 400.0), ("Z", -300.0)]), Ok(()));
    assert_eq!(with(&[("Z", 0.5)]), refused("Z"));
    assert_eq!(with(&[("Z", f64::NAN)]), refused("Z"));
    assert_eq!(with(&[("A", 0.0)]), refused("A"));
    assert_eq!(with(&[("W", 0.0)]), refused("W"));
    assert_eq!(with(&[("Z", 0.0), ("Z", -10.0)]), refused("Z"));
    // A machine with no joint that turns may say it, and nothing rests
    // on it.
    let mut flat = upright();
    flat.words.orbit_at = vec![("Z".to_string(), 0.0)];
    assert_eq!(flat.check(), Ok(()));
}

#[test]
fn saying_where_the_slides_stand_writes_no_line() {
    let (plain, stated) = (tilting(), orbiting());
    let (first, second) = (tilted(&plain, 0.0), tilted(&plain, 90.0));
    let runs = [run(&first, Some(100.0)), run(&second, Some(100.0))];
    assert_eq!(written(&plain, &runs).text, written(&stated, &runs).text);
}

#[test]
fn a_turn_between_two_paths_is_given_as_the_tool_standing_where_the_machine_says() {
    let machine = orbiting();
    let (first, second) = (tilted(&machine, 0.0), tilted(&machine, 90.0));
    let runs = [
        run(&first, Some(100.0)),
        run(&second, Some(80.0)),
        run(&second, Some(80.0)),
    ];
    let emitted = written(&machine, &runs);
    // Where the table stands when a program begins is not known, and a
    // path at the angle of the one before it turns nothing.
    assert_eq!(emitted.orbits.len(), 3);
    assert_eq!(emitted.orbits[0], Orbit::FromUnknown);
    assert_eq!(emitted.orbits[2], Orbit::Still);
    assert_eq!(emitted.orbit_ends, Orbit::Still);
    let Orbit::Followed(poses) = &emitted.orbits[1] else {
        panic!("{:?}", emitted.orbits[1]);
    };
    // X and Y are where the first path left them. The spindle's gauge
    // line is at the machine's nothing along Z, the setup's origin 25
    // below it and the second path's tool 80 long.
    let at = |degrees: f64| machine.pose(&[65.0, 1.0, 25.0 - 80.0, degrees], SITS);
    assert_eq!(poses.len(), 181);
    assert!(near(&poses[0], &at(0.0)), "{:?}", poses[0]);
    assert!(near(&poses[90], &at(45.0)), "{:?}", poses[90]);
    assert!(near(&poses[180], &at(90.0)), "{:?}", poses[180]);
    for pair in poses.windows(2) {
        let turn = pair[0].axis.dot(pair[1].axis).clamp(-1.0, 1.0).pacos();
        assert!(turn.to_degrees() <= 0.5 + 1e-9, "{pair:?}");
    }
}

#[test]
fn a_slide_the_machine_names_stands_where_it_says_whatever_the_path_left() {
    let mut machine = orbiting();
    machine.words.orbit_at.push(("X".to_string(), 400.0));
    let (first, second) = (tilted(&machine, 0.0), tilted(&machine, -30.0));
    let runs = [run(&first, Some(100.0)), run(&second, Some(100.0))];
    let emitted = written(&machine, &runs);
    let Orbit::Followed(poses) = &emitted.orbits[1] else {
        panic!("{:?}", emitted.orbits[1]);
    };
    // The setup's origin is 100 along X.
    let at = |degrees: f64| machine.pose(&[300.0, 1.0, -75.0, degrees], SITS);
    assert_eq!(poses.len(), 61);
    assert!(near(&poses[0], &at(0.0)));
    assert!(near(&poses[60], &at(-30.0)));
}

#[test]
fn the_turn_that_ends_a_program_is_given_with_the_last_paths_tool() {
    let mut machine = orbiting();
    machine.words.end_at = vec![("A".to_string(), 0.0)];
    let path = tilted(&machine, 90.0);
    let emitted = written(&machine, &[run(&path, Some(100.0))]);
    assert_eq!(emitted.orbits, [Orbit::FromUnknown]);
    let Orbit::Followed(poses) = &emitted.orbit_ends else {
        panic!("{:?}", emitted.orbit_ends);
    };
    let at = |degrees: f64| machine.pose(&[65.0, 1.0, -75.0, degrees], SITS);
    assert_eq!(poses.len(), 181);
    assert!(near(&poses[0], &at(90.0)));
    assert!(near(&poses[180], &at(0.0)));
    // A table already there does not turn.
    let level = tilted(&machine, 0.0);
    let emitted = written(&machine, &[run(&level, Some(100.0))]);
    assert_eq!(emitted.orbit_ends, Orbit::Still);
}

#[test]
fn a_turn_is_not_followed_where_the_machine_or_the_tool_does_not_say_enough() {
    let (first, second) = (tilted(&tilting(), 0.0), tilted(&tilting(), 90.0));
    // No `orbit_at`.
    let runs = [run(&first, Some(100.0)), run(&second, Some(100.0))];
    let emitted = written(&tilting(), &runs);
    assert_eq!(emitted.orbits, [Orbit::FromUnknown, Orbit::Unstated]);
    // A tool whose length is not stated, under a spindle whose place is.
    let runs = [run(&first, Some(100.0)), run(&second, None)];
    let emitted = written(&orbiting(), &runs);
    assert_eq!(emitted.orbits, [Orbit::FromUnknown, Orbit::NoGauge]);
    // A slide along the spindle that is not named is where the path
    // before left it, which rests on that path's tool as well.
    let mut across = tilting();
    across.words.orbit_at = vec![("X".to_string(), 0.0)];
    let runs = [run(&first, None), run(&second, Some(100.0))];
    assert_eq!(written(&across, &runs).orbits[1], Orbit::NoGauge);
    let runs = [run(&first, Some(60.0)), run(&second, Some(100.0))];
    let Orbit::Followed(poses) = &written(&across, &runs).orbits[1] else {
        panic!("not followed");
    };
    // The first path left its tool's tip 5 above the origin, and the
    // second tool is 40 longer.
    assert!(near(
        &poses[0],
        &across.pose(&[-100.0, 1.0, 5.0 - 40.0, 0.0], SITS)
    ));
}

#[test]
fn a_program_in_inches_gives_its_turns_in_millimetres() {
    let mut machine = orbiting();
    machine.words.start[1] = "{units}".to_string();
    let writes = |unit: Unit, word: &str, decimals: usize| Writes {
        unit,
        word: word.to_string(),
        decimals,
        speed_decimals: None,
        feed_decimals: None,
    };
    machine.words.writes = vec![writes(Unit::Mm, "G21", 3), writes(Unit::Inch, "G20", 4)];
    let (first, second) = (tilted(&machine, 0.0), tilted(&machine, 90.0));
    let runs = [run(&first, Some(100.0)), run(&second, Some(80.0))];
    let mm = emit_reached_in(&machine, &runs, Unit::Mm).expect("written");
    let inch = emit_reached_in(&machine, &runs, Unit::Inch).expect("written");
    let (of_mm, of_inch) = (mm.repositions.clone(), inch.repositions.clone());
    let (Orbit::Followed(mm), Orbit::Followed(inch)) = (&mm.orbits[1], &inch.orbits[1]) else {
        panic!("not followed");
    };
    assert_eq!(mm.len(), inch.len());
    for (a, b) in mm.iter().zip(inch) {
        assert!((a.tip - b.tip).length() < 1e-9 && (a.axis - b.axis).length() < 1e-12);
    }
    let moves = [&of_mm, &of_inch].map(|of| [&of[1].across, &of[1].to_first, &of[1].clear]);
    for (mm, inch) in moves[0].iter().zip(moves[1]) {
        let Reposition::Followed([from, to]) = inch else {
            panic!("not followed");
        };
        assert!(goes(mm, *from, *to), "{mm:?} {inch:?}");
    }
}

/// Whether a move is followed from one pose to another.
fn goes(made: &Reposition, from: Pose, to: Pose) -> bool {
    matches!(made, Reposition::Followed([a, b]) if near(a, &from) && near(b, &to))
}

#[test]
fn the_moves_round_a_turn_are_given_as_the_programs_lines_make_them() {
    let machine = orbiting();
    let (first, second) = (tilted(&machine, 0.0), tilted(&machine, 90.0));
    let runs = [run(&first, Some(100.0)), run(&second, Some(80.0))];
    let emitted = written(&machine, &runs);
    let [one, two] = &emitted.repositions[..] else {
        panic!("{:?}", emitted.repositions);
    };
    let at = |x: f64, z: f64, a: f64| machine.pose(&[x, 1.0, z, a], SITS);
    // Where the first two slides stand when a program begins is not
    // known, and the line that comes down after they are named is.
    assert_eq!(one.across, Reposition::FromUnknown);
    let (long, short) = (25.0 - 100.0, 25.0 - 80.0);
    assert!(goes(&one.to_first, at(-5.0, long, 0.0), at(-5.0, 5.0, 0.0)));
    // Each path's own tool is taken clear of it, and the next path's
    // comes to the next: across first, and then along the spindle, with
    // the table where that path has it.
    assert!(goes(&one.clear, at(65.0, 5.0, 0.0), at(65.0, long, 0.0)));
    assert!(goes(
        &two.across,
        at(65.0, short, 90.0),
        at(-5.0, short, 90.0)
    ));
    assert!(goes(
        &two.to_first,
        at(-5.0, short, 90.0),
        at(-5.0, 5.0, 90.0)
    ));
    assert!(goes(&two.clear, at(65.0, 5.0, 90.0), at(65.0, short, 90.0)));
}

#[test]
fn a_move_whose_ends_or_order_are_not_known_is_given_as_none() {
    let level = tilted(&orbiting(), 0.0);
    let two = |machine: &Machine, gauges: [Option<f64>; 2]| {
        let runs = gauges.map(|gauge| run(&level, gauge));
        written(machine, &runs).repositions
    };
    // No `orbit_at`.
    for of in two(&tilting(), [Some(100.0); 2]) {
        for made in [of.across, of.to_first, of.clear] {
            assert_eq!(made, Reposition::Unstated);
        }
    }
    // Tools of no stated length under a spindle whose place is.
    let of = two(&orbiting(), [None, Some(80.0)]);
    assert_eq!(of[0].across, Reposition::FromUnknown);
    assert_eq!(of[0].to_first, Reposition::NoGauge);
    assert_eq!(of[0].clear, Reposition::NoGauge);
    // The next tool's own moves rest on its own length.
    assert!(matches!(of[1].across, Reposition::Followed(_)));
    assert!(matches!(of[1].to_first, Reposition::Followed(_)));
    // Two slides go to where they are said to stand, in no known order;
    // from there the program's own lines say which goes first.
    let mut named = orbiting();
    named.words.orbit_at.push(("X".to_string(), 400.0));
    let of = two(&named, [Some(100.0); 2]);
    assert_eq!(of[0].clear, Reposition::NoOrder);
    assert!(matches!(of[1].across, Reposition::Followed(_)));
    // The one that stands there already does not go.
    named.words.orbit_at[1].1 = 165.0;
    let of = two(&named, [Some(100.0); 2]);
    assert!(matches!(of[0].clear, Reposition::Followed(_)));
    // With every slide named the first move across is known as well.
    named.words.orbit_at.push(("Y".to_string(), 200.0));
    let of = two(&named, [Some(100.0); 2]);
    assert!(matches!(of[0].across, Reposition::Followed(_)));
}

#[test]
fn a_slide_the_machines_own_lines_name_and_orbit_at_does_not_is_unplaced() {
    // The lines that stop a tool send the third slide somewhere.
    let machine = tilting();
    assert!(machine.words.stop.contains(&"G53 G00 Z0".to_string()));
    assert_eq!(machine.slides_unplaced(), ["Z"]);
    // Said where, the place is held to the joint's limits.
    assert_eq!(orbiting().slides_unplaced(), [] as [&str; 0]);
    let mut out = orbiting();
    out.words.orbit_at[0].1 = 0.5;
    assert_eq!(out.check(), Err(MachineError::OrbitAt("Z".to_string())));
    // Naming another slide does not say it of this one.
    let mut other = tilting();
    other.words.orbit_at = vec![("X".to_string(), 0.0)];
    assert_eq!(other.slides_unplaced(), ["Z"]);

    // A machine none of whose lines names a slide has nothing unplaced.
    let rid = |lines: &mut Vec<String>| lines.retain(|line| line != "G53 G00 Z0");
    let mut still = tilting();
    rid(&mut still.words.stop);
    rid(&mut still.words.ready);
    assert_eq!(still.slides_unplaced(), [] as [&str; 0]);
    // Whichever of its lines names one, and however the number is
    // written, in the joints' order and each once.
    for (line, slides) in [
        ("G28 Z0.", vec!["Z"]),
        ("G00 Y-12.5 X+3", vec!["X", "Y"]),
        ("G53 Z.0 Z1", vec!["Z"]),
    ] {
        let put: [fn(&mut Machine) -> &mut Vec<String>; 6] = [
            |m| &mut m.words.start,
            |m| &mut m.words.ready,
            |m| &mut m.words.coolant,
            |m| &mut m.words.setup_change,
            |m| &mut m.words.stop,
            |m| &mut m.words.end,
        ];
        for lines in put {
            let mut machine = still.clone();
            lines(&mut machine).push(line.to_string());
            assert_eq!(machine.slides_unplaced(), slides, "{line}");
        }
    }
    // A joint that turns is not a slide, and a word that only begins as
    // a slide's does, or has no number after it, names none.
    for line in [
        "G00 A90",
        "M06 T{tool}",
        "ZERO",
        "Z",
        "Z{tool}",
        "G4 P1 (Z0)",
        "Zinf",
        "Z-",
    ] {
        let mut machine = still.clone();
        machine.words.stop.push(line.to_string());
        assert_eq!(machine.slides_unplaced(), [] as [&str; 0], "{line}");
    }
    // A brake's lines are the machine's own too.
    let mut braked = still.clone();
    braked.words.brakes = vec![crate::Brake {
        joint: "A".to_string(),
        clamp: vec!["M10".to_string()],
        release: vec!["M11 X1".to_string()],
    }];
    assert_eq!(braked.slides_unplaced(), ["X"]);
}
