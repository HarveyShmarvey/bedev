//! Wear compensation written, read back and held against what the path
//! says of it.

use super::*;
use crate::tests::{arc_words, lying, tilting, upright, SITS};
use crate::Restate;
use crate::{Carried, Joint, Wearing};
use bedev_math::{Portable, V3};
use bedev_path::{Contact, SetupId, Shifted, Step};

fn wearing() -> Wearing {
    Wearing {
        left: "G41 D{tool}".to_string(),
        right: "G42 D{tool}".to_string(),
        off: "G40".to_string(),
        lead: None,
        alone: false,
    }
}

/// The upright mill with words for arcs and for wear compensation.
fn mill() -> Machine {
    let mut machine = upright();
    machine.words = arc_words();
    machine.words.wear = Some(wearing());
    machine
}

fn step(machine: &Machine, values: &[f64], feed: Option<f64>, origin: P3) -> Step {
    Step {
        pose: machine.pose(values, origin),
        motion: match feed {
            None => Motion::Reposition,
            Some(feed) => Motion::Cut {
                contact: Contact::Flank,
                feed,
            },
        },
    }
}

/// A path from the values of a machine's three slides: over the first
/// place, down onto it, a cut to each of the rest, and up from the last.
/// The first cut is the way in to the second place and the last the way
/// out, so the shift is on from step 2 to the step before the last.
fn led(machine: &Machine, places: &[[f64; 2]]) -> Path {
    let at = |p: [f64; 2], z: f64, feed| step(machine, &[p[0], p[1], z], feed, P3::ORIGIN);
    let (first, last) = (places[0], places[places.len() - 1]);
    let mut steps = vec![at(first, 3.0, None), at(first, -2.0, Some(300.0))];
    steps.extend(places[1..].iter().map(|p| at(*p, -2.0, Some(800.0))));
    steps.push(at(last, 3.0, None));
    Path {
        setup: SetupId(0),
        tool: ToolId(7),
        steps,
    }
}

/// In from the side to a corner of a rectangle, round it with the
/// rectangle on the left, and out the way the tool came.
fn rectangle() -> Vec<[f64; 2]> {
    vec![
        [20.0, 10.0],
        [20.0, 20.0],
        [70.0, 20.0],
        [70.0, 50.0],
        [20.0, 50.0],
        [20.0, 20.0],
        [10.0, 20.0],
    ]
}

/// The shift a path made by [`led`] is cut with.
fn over(path: &Path, side: Shifted) -> [Wear; 1] {
    [Wear {
        on: 2,
        off: path.steps.len() - 2,
        side,
    }]
}

fn run<'a>(path: &'a Path, wear: &'a [Wear]) -> Run<'a> {
    Run {
        path,
        speed: 3000.0,
        coolant: false,
        offset: 0,
        origin: P3::ORIGIN,
        cutting: Some(0.0),
        gauge: None,
        restate: Restate::Line,
        dwells: &[],
        pitch: None,
        wear,
    }
}

/// A program's lines that move, without what a path with no shift would
/// not have: the words for wear compensation and the line that chooses
/// the plane it is made in.
fn bare(text: &str) -> String {
    text.lines()
        .filter(|l| *l != "G17")
        .map(|l| {
            let l = l.replace(" G41 D7", "").replace(" G42 D7", "");
            l.replace(" G40", "") + "\n"
        })
        .collect()
}

#[test]
fn the_shift_comes_on_and_goes_off_on_the_lines_of_the_two_straight_moves() {
    let machine = mill();
    let path = led(&machine, &rectangle());
    let wear = over(&path, Shifted::Left);
    let emitted = emit_reached_in(&machine, &[run(&path, &wear)], Unit::Mm).expect("written");
    let moves = "\
G00 X20.000 Y10.000
G00 X20.000 Y10.000 Z3.000
G01 X20.000 Y10.000 Z-2.000 F300.000
G17
G01 G41 D7 X20.000 Y20.000 Z-2.000 F800.000
G01 X70.000 Y20.000 Z-2.000 F800.000
G01 X70.000 Y50.000 Z-2.000 F800.000
G01 X20.000 Y50.000 Z-2.000 F800.000
G01 X20.000 Y20.000 Z-2.000 F800.000
G01 G40 X10.000 Y20.000 Z-2.000 F800.000
G00 X10.000 Y20.000 Z3.000
";
    assert!(emitted.text.contains(moves), "{}", emitted.text);
    assert_eq!(emitted.worn, vec![vec!["G41 D7".to_string()]]);

    // But for those words and the plane chosen for them, the program is
    // the one written with no shift, byte for byte, and takes as long.
    let plain = emit_reached_in(&machine, &[run(&path, &[])], Unit::Mm).expect("written");
    assert_eq!(bare(&emitted.text), plain.text);
    assert_ne!(emitted.text, plain.text);
    assert_eq!(emitted.times, plain.times);
    assert_eq!(emitted.left_out, plain.left_out);
    assert!(emitted.left_out[0].nothing());
    assert_eq!(plain.worn, vec![Vec::<String>::new()]);

    // Each step's line is still its own: the plane's line is no step's.
    let lines: Vec<&str> = emitted.text.lines().collect();
    let line_of = |step: usize| lines[emitted.lines[0].steps[step] - 1];
    assert!(line_of(2).starts_with("G01 G41 D7 X20.000 Y20.000"));
    assert!(line_of(7).starts_with("G01 G40 X10.000"));
    assert_eq!(line_of(1), "G01 X20.000 Y10.000 Z-2.000 F300.000");
}

#[test]
fn it_reads_back_to_the_poses_of_the_path_with_no_shift_and_says_where_the_shift_is() {
    let machine = mill();
    let path = led(&machine, &rectangle());
    for side in [Shifted::Left, Shifted::Right] {
        let wear = over(&path, side);
        let text = emit(&machine, &[run(&path, &wear)]).expect("written");
        let plain = emit(&machine, &[run(&path, &[])]).expect("written");
        let read = read(&machine, &text).expect("read").remove(0);
        let read_plain = super::read(&machine, &plain).expect("read").remove(0);
        assert_eq!(read.moves.len(), path.steps.len());
        for (step, (m, p)) in read.moves.iter().zip(&read_plain.moves).enumerate() {
            assert_eq!((&m.values, m.feed, m.arc), (&p.values, p.feed, p.arc));
            assert_eq!(p.shift, None);
            let shifted = m
                .shift
                .map(|shift| machine.shifted(shift, &m.values, P3::ORIGIN));
            let meant = (2..7).contains(&step).then_some(Some(side));
            assert_eq!(shifted, meant, "step {step}");
        }
    }
}

#[test]
fn left_and_right_are_the_paths_about_the_tools_axis_whichever_way_the_third_slide_runs() {
    let on_line = |machine: &Machine, side: Shifted| {
        let path = led(machine, &rectangle());
        let wear = over(&path, side);
        let text = emit(machine, &[run(&path, &wear)]).expect("written");
        let on = text.lines().find(|l| l.contains(" D7 ")).expect("on");
        on.split(' ').nth(1).map(str::to_string)
    };
    let machine = mill();
    assert_eq!(on_line(&machine, Shifted::Left).as_deref(), Some("G41"));
    assert_eq!(on_line(&machine, Shifted::Right).as_deref(), Some("G42"));

    // A slide whose rising values take the tool down its own axis: the
    // machine's left is seen from the other side, so it is the path's
    // right.
    let mut hanging = mill();
    hanging.joints[2] = Joint::Linear {
        word: "Z".to_string(),
        carries: Carried::Tool,
        direction: -V3::Z,
        min: 0.0,
        max: 300.0,
    };
    hanging.check().expect("sound");
    assert_eq!(on_line(&hanging, Shifted::Left).as_deref(), Some("G42"));
    assert_eq!(on_line(&hanging, Shifted::Right).as_deref(), Some("G41"));

    // A spindle along no frame axis, over a table that carries the part.
    let mut leaning = lying();
    for (joint, word) in leaning.joints.iter_mut().zip(["X", "Y", "Z"]) {
        if let Joint::Linear { word: named, .. } = joint {
            *named = word.to_string();
        }
    }
    leaning.words = mill().words;
    leaning.check().expect("sound");
    let left = on_line(&leaning, Shifted::Left);
    let right = on_line(&leaning, Shifted::Right);
    assert_ne!(left, right);
    // The path's left there, told with no word of the machine: the tool
    // goes from the second pose of the way in along the first side, and
    // left of that about its axis is where the rectangle is.
    let path = led(&leaning, &rectangle());
    let tip = |step: usize| path.steps[step].pose.tip;
    let to_left = path.steps[2].pose.axis.cross(tip(3) - tip(2));
    let inside = (tip(4) - tip(3)).dot(to_left) > 0.0;
    let third_rises_up_the_axis = {
        let at = |z: f64| leaning.pose(&[0.0, 0.0, z], P3::ORIGIN);
        (at(1.0).tip - at(0.0).tip).dot(at(0.0).axis) > 0.0
    };
    assert!(third_rises_up_the_axis);
    // On this table the slides' rising values are a right-handed frame
    // seen from the spindle, as the upright mill's are, where the
    // rectangle is to the left of the way round it.
    let upright_path = led(&machine, &rectangle());
    let up = |step: usize| upright_path.steps[step].pose.tip;
    let upright_inside = (up(4) - up(3)).dot(V3::Z.cross(up(3) - up(2))) > 0.0;
    assert!(upright_inside);
    assert_eq!(left.as_deref() == Some("G41"), inside == upright_inside);
}

#[test]
fn a_part_turned_and_held_still_is_cut_with_the_shift_in_the_spindles_plane() {
    let mut machine = tilting();
    machine.words.arcs = arc_words().arcs;
    machine.words.wear = Some(wearing());
    let at = |x: f64, y: f64, z: f64, feed| step(&machine, &[x, y, z, -30.0], feed, SITS);
    let path = Path {
        setup: SetupId(0),
        tool: ToolId(7),
        steps: vec![
            at(20.0, 10.0, 3.0, None),
            at(20.0, 10.0, -2.0, Some(300.0)),
            at(20.0, 20.0, -2.0, Some(800.0)),
            at(70.0, 20.0, -2.0, Some(800.0)),
            at(70.0, 10.0, -2.0, Some(800.0)),
            at(70.0, 10.0, 3.0, None),
        ],
    };
    assert!(
        path.steps[0].pose.axis.z < 0.9,
        "the tool leans in the part"
    );
    let wear = [Wear {
        on: 2,
        off: 4,
        side: Shifted::Left,
    }];
    let sitting = Run {
        origin: SITS,
        ..run(&path, &wear)
    };
    let text = emit(&machine, &[sitting]).expect("written");
    assert!(
        text.contains("G17\nG01 G41 D7 X20.000 Y20.000 Z-2.000 A-30.000 F800.000\n"),
        "{text}"
    );
    assert!(text.contains("G01 G40 X70.000 Y10.000 Z-2.000 A-30.000 F800.000\n"));
}

#[test]
fn what_no_control_could_shift_rightly_is_refused() {
    let machine = mill();
    let path = led(&machine, &rectangle());
    let wear = over(&path, Shifted::Left);
    let last = path.steps.len() - 2;
    assert!(emit(&machine, &[run(&path, &wear)]).is_ok());

    // A machine whose file states no words for it.
    let mut wordless = mill();
    wordless.words.wear = None;
    assert_eq!(
        emit(&wordless, &[run(&path, &[]), run(&path, &wear)]).err(),
        Some(EmitError::NoWear { path: 1 })
    );

    // A stretch that is not steps of the path in their order, or that
    // holds a move that does not cut.
    let with = |wear: &[Wear]| emit(&machine, &[run(&path, wear)]).err();
    let stretch = |on: usize, off: usize| Wear {
        on,
        off,
        side: Shifted::Left,
    };
    let steps = |step: usize| Some(EmitError::WearSteps { path: 0, step });
    assert_eq!(with(&[stretch(0, last)]), steps(0));
    assert_eq!(with(&[stretch(4, 4)]), steps(4));
    assert_eq!(with(&[stretch(5, 3)]), steps(5));
    assert_eq!(with(&[stretch(2, 99)]), steps(2));
    assert_eq!(with(&[stretch(2, 4), stretch(4, last)]), steps(4));
    assert_eq!(with(&[stretch(2, last + 1)]), steps(last + 1));
    assert!(with(&[stretch(2, 4), stretch(5, last)]).is_none());

    // The way down is out of the plane, and so is a cut that goes down
    // as it goes round.
    let plane = |step: usize| Some(EmitError::WearPlane { path: 0, step });
    assert_eq!(with(&[stretch(1, last)]), plane(1));
    let mut ramped = path.clone();
    ramped.steps[4].pose.tip.z -= 0.5;
    assert_eq!(
        emit(&machine, &[run(&ramped, &wear)]).err(),
        Some(EmitError::WearPlane { path: 0, step: 4 })
    );

    // A machine none of whose planes the tool stands square to.
    let mut sideways = mill();
    if let Some(arcs) = &mut sideways.words.arcs {
        arcs.planes.remove(0);
    }
    assert_eq!(
        emit(&sideways, &[run(&path, &wear)]).err(),
        Some(EmitError::WearPlane { path: 0, step: 2 })
    );

    // A move too short to bring the shift on or take it off during, by
    // what the machine's file says, or one that goes nowhere.
    let mut needs = mill();
    if let Some(wear) = &mut needs.words.wear {
        wear.lead = Some(10.5);
    }
    assert_eq!(
        emit(&needs, &[run(&path, &wear)]).err(),
        Some(EmitError::WearLead {
            path: 0,
            step: 2,
            long: 10.0,
            least: 10.5
        })
    );
    if let Some(wear) = &mut needs.words.wear {
        wear.lead = Some(10.0);
    }
    assert!(emit(&needs, &[run(&path, &wear)]).is_ok());
    let mut still = path.clone();
    still.steps[last].pose = still.steps[last - 1].pose;
    still.steps[last + 1].pose.tip.x = still.steps[last].pose.tip.x;
    assert_eq!(
        emit(&machine, &[run(&still, &wear)]).err(),
        Some(EmitError::WearLead {
            path: 0,
            step: last,
            long: 0.0,
            least: 0.0
        })
    );
}

#[test]
fn a_program_whose_shift_is_missing_or_to_the_other_side_is_caught() {
    let machine = mill();
    let path = led(&machine, &rectangle());
    let wear = over(&path, Shifted::Left);
    let text = emit(&machine, &[run(&path, &wear)]).expect("written");
    let stands = vec![1; path.steps.len()];
    let found = |text: &str, wear: &[Wear]| {
        let sections = read(&machine, text).expect("read");
        differs(&machine, &run(&path, wear), &sections[0], &stands)
    };
    assert_eq!(found(&text, &wear), None);
    // To the other side.
    assert_eq!(
        found(&text.replace("G41", "G42"), &wear),
        Some(Differs::Wear { step: 2 })
    );
    // Not there at all, where the path asks for it; and there, where
    // the path does not.
    let none = text.replace(" G41 D7", "").replace(" G40", "");
    assert_eq!(found(&none, &wear), Some(Differs::Wear { step: 2 }));
    assert_eq!(found(&text, &[]), Some(Differs::Wear { step: 2 }));
    // On a move too late, or off a move too early.
    let late = text
        .replace(" G41 D7", "")
        .replace("G01 X70.000 Y20.000", "G01 G41 D7 X70.000 Y20.000");
    assert_eq!(found(&late, &wear), Some(Differs::Wear { step: 2 }));
    let early = text.replace(" G40", "").replace(
        "G01 X20.000 Y20.000 Z-2.000 F800.000\n",
        "G01 G40 X20.000 Y20.000 Z-2.000 F800.000\n",
    );
    assert_eq!(found(&early, &wear), Some(Differs::Wear { step: 6 }));
    // In another plane than the tool stands square to.
    assert_eq!(
        found(&text.replace("\nG17\n", "\nG18\n"), &wear),
        Some(Differs::Wear { step: 2 })
    );

    // What is not what is written is not read.
    let fault = |text: &str| read(&machine, text).err().map(|e| e.fault);
    assert_eq!(fault(&text), None);
    // Never turned off, turned on twice, or off with nothing on.
    assert_eq!(fault(&text.replace(" G40", "")), Some(Fault::Wear));
    assert_eq!(
        fault(&text.replace("G01 X70.000 Y20.000", "G01 G41 D7 X70.000 Y20.000")),
        Some(Fault::Wear)
    );
    assert_eq!(fault(&text.replace(" G41 D7", "")), Some(Fault::Wear));
    // On a move that does not cut, and on while one is made.
    assert_eq!(
        fault(&text.replace(
            "G00 X20.000 Y10.000 Z3.000",
            "G00 G41 D7 X20.000 Y10.000 Z3.000"
        )),
        Some(Fault::Wear)
    );
    assert_eq!(
        fault(&text.replace(
            "G01 X70.000 Y50.000 Z-2.000 F800.000",
            "G00 X70.000 Y50.000 Z-2.000"
        )),
        Some(Fault::Wear)
    );
    // Another plane chosen while it is on.
    assert_eq!(
        fault(&text.replace("G01 X70.000 Y50.000", "G18\nG01 X70.000 Y50.000")),
        Some(Fault::Wear)
    );
    // Before any plane is chosen.
    assert_eq!(fault(&text.replace("\nG17\n", "\n")), Some(Fault::NoPlane));
    // Another tool's register.
    assert_eq!(
        fault(&text.replace("G41 D7", "G41 D8")),
        Some(Fault::Word("G41".to_string()))
    );
}

/// In along a straight way to a circle about (40, 30), once round it,
/// and out again: the circle's chords, with the way in and the way out.
fn round(chords: usize) -> Vec<[f64; 2]> {
    let on = |k: usize| {
        let (sin, cos) = (std::f64::consts::TAU * k as f64 / chords as f64).psin_cos();
        [40.0 + 20.0 * cos, 30.0 + 20.0 * sin]
    };
    let mut places = vec![[70.0, 30.0]];
    places.extend((0..=chords).map(on));
    places.push([70.0, 30.0]);
    places
}

#[test]
fn arcs_inside_the_stretch_are_written_as_they_are_with_no_shift() {
    let machine = mill();
    let arcs = |text: &str| -> Vec<String> {
        let round = |l: &&str| l.starts_with("G02 ") || l.starts_with("G03 ");
        text.lines().filter(round).map(str::to_string).collect()
    };
    let path = led(&machine, &round(128));
    let wear = over(&path, Shifted::Left);
    let text = emit(&machine, &[run(&path, &wear)]).expect("written");
    let plain = emit(&machine, &[run(&path, &[])]).expect("written");
    assert_eq!(
        arcs(&text),
        vec!["G03 X60.000 Y30.000 I-20.000 J0.000 F800.000".to_string()]
    );
    assert_eq!(arcs(&text), arcs(&plain));
    assert!(text.contains("G17\nG01 G41 D7 X60.000 Y30.000 Z-2.000 F800.000\nG03 "));
    assert!(text.contains("\nG01 G40 X70.000 Y30.000 Z-2.000 F800.000\n"));
    assert_eq!(bare(&text), bare(&plain));
}

#[test]
fn the_moves_the_shift_comes_on_and_goes_off_during_are_never_part_of_an_arc() {
    // The way in and the way out are chords of the circle themselves,
    // which an arc would be written for with no shift.
    let machine = mill();
    let all = round(128);
    let places = &all[1..all.len() - 1];
    let path = led(&machine, places);
    let wear = over(&path, Shifted::Left);
    let plain = emit(&machine, &[run(&path, &[])]).expect("written");
    assert!(plain.contains("Z-2.000 F300.000\nG17\nG03 X60.000 Y30.000 I-20.000 J0.000 F800.000\n"));
    let text = emit(&machine, &[run(&path, &wear)]).expect("written");
    let lines: Vec<&str> = text.lines().collect();
    let on = lines.iter().position(|l| l.contains(" G41 ")).expect("on");
    let off = lines.iter().position(|l| l.contains(" G40 ")).expect("off");
    assert!(lines[on].starts_with("G01 G41 D7 X") && lines[off].starts_with("G01 G40 X"));
    // What lies between them is still one arc, a chord short at each
    // end.
    assert_eq!(off, on + 2);
    assert!(lines[on + 1].starts_with("G03 X"), "{}", lines[on + 1]);
    let sections = read(&machine, &text).expect("read");
    let last = path.steps.len() - 2;
    assert_eq!(sections[0].moves.len(), 6);
    assert_eq!(
        stands(&machine, &[run(&path, &wear)])[0],
        [1, 1, 1, last - 3, 1, 1]
    );
}

#[test]
fn words_for_it_that_could_not_be_read_back_are_refused() {
    let with = |change: fn(&mut Wearing)| {
        let mut machine = mill();
        if let Some(wear) = &mut machine.words.wear {
            change(wear);
        }
        machine.check()
    };
    let wrong = |text: &str| Err(MachineError::Wear(text.to_string()));
    assert_eq!(with(|_| {}), Ok(()));
    assert_eq!(with(|w| w.off = String::new()), wrong(""));
    assert_eq!(with(|w| w.off = "G40 ".to_string()), wrong("G40 "));
    assert_eq!(
        with(|w| w.right = "G41 E{tool}".to_string()),
        wrong("G41 E{tool}")
    );
    assert_eq!(with(|w| w.off = "G01".to_string()), wrong("G01"));
    assert_eq!(with(|w| w.off = "G17".to_string()), wrong("G17"));
    assert_eq!(with(|w| w.off = "X0".to_string()), wrong("X0"));
    assert_eq!(with(|w| w.left = "D{speed}".to_string()), wrong("D{speed}"));
    assert_eq!(
        with(|w| w.left = "{tool} G41".to_string()),
        wrong("{tool} G41")
    );
    assert_eq!(with(|w| w.left = "G41".to_string()), Ok(()));
    assert_eq!(with(|w| w.lead = Some(0.0)), Err(MachineError::WearLead));
    assert_eq!(
        with(|w| w.lead = Some(f64::NAN)),
        Err(MachineError::WearLead)
    );
    assert_eq!(with(|w| w.lead = Some(0.5)), Ok(()));
    // The plane it is made in is one of those stated for arcs.
    let mut planeless = mill();
    planeless.words.arcs = None;
    assert_eq!(planeless.check(), Err(MachineError::WearPlane));
}

#[test]
fn the_words_are_each_a_line_of_their_own_where_the_machine_says_so() {
    let mut machine = mill();
    machine.words.wear.as_mut().expect("the words").alone = true;
    machine.check().expect("sound");
    let path = led(&machine, &rectangle());
    let wear = over(&path, Shifted::Left);
    let runs = [run(&path, &wear)];
    let emitted = emit_reached_in(&machine, &runs, Unit::Mm).expect("written");
    let moves = "\
G01 X20.000 Y10.000 Z-2.000 F300.000
G17
G41 D7
G01 X20.000 Y20.000 Z-2.000 F800.000
G01 X70.000 Y20.000 Z-2.000 F800.000
G01 X70.000 Y50.000 Z-2.000 F800.000
G01 X20.000 Y50.000 Z-2.000 F800.000
G01 X20.000 Y20.000 Z-2.000 F800.000
G40
G01 X10.000 Y20.000 Z-2.000 F800.000
G00 X10.000 Y20.000 Z3.000
";
    assert!(emitted.text.contains(moves), "{}", emitted.text);
    assert_eq!(emitted.worn, vec![vec!["G41 D7".to_string()]]);
    // Read, the shift is where it is on the machine whose words stand
    // on the moves' own lines, and each step's line is still its move's.
    let on_moves = emit_reached_in(&mill(), &runs, Unit::Mm).expect("written");
    let read_alone = read(&machine, &emitted.text).expect("read");
    let read_on = read(&mill(), &on_moves.text).expect("read");
    assert_eq!(read_alone, read_on);
    let lines: Vec<&str> = emitted.text.lines().collect();
    let line_of = |step: usize| lines[emitted.lines[0].steps[step] - 1];
    assert!(line_of(2).starts_with("G01 X20.000 Y20.000"));
    assert!(line_of(7).starts_with("G01 X10.000 Y20.000"));
    // The words where they cannot stand are not read: before a move
    // that does not cut, twice, with nothing after, and on a move's
    // line.
    let fault = |text: &str| read(&machine, text).expect_err("not read").fault;
    let text = &emitted.text;
    assert_eq!(
        fault(&text.replacen("G40\nG01", "G40\nG00", 1)),
        Fault::Wear
    );
    assert_eq!(
        fault(&text.replacen("G41 D7\n", "G41 D7\nG41 D7\n", 1)),
        Fault::Wear
    );
    assert_eq!(fault(&text.replacen("G40\n", "", 1)), Fault::Wear);
    assert!(read(&machine, &on_moves.text).is_err());
    // A line of the table that begins as one of them could not be told
    // from it.
    machine.words.stop.insert(0, "G40 G49".to_string());
    let off = MachineError::Wear("G40".to_string());
    assert_eq!(machine.check(), Err(off));
}

#[test]
fn a_register_kept_for_each_edge_of_the_tool_is_said_by_the_edges_number() {
    let mut machine = mill();
    let words = &mut machine.words;
    words.wear = Some(Wearing {
        left: "G41 D{edge}".to_string(),
        right: "G42 D{edge}".to_string(),
        ..wearing()
    });
    // The edge is chosen where the tool is readied, in a line that is
    // written for every path.
    let length = words.ready.iter().position(|l| l == "G43 H{tool}");
    words.ready[length.expect("the line")] = "D{edge}".to_string();
    machine.check().expect("sound");
    let path = led(&machine, &rectangle());
    let wear = over(&path, Shifted::Left);
    let once = |path| Run {
        restate: Restate::Never,
        ..run(path, &wear)
    };
    let runs = [once(&path), once(&path)];
    let emitted = emit_reached_in(&machine, &runs, Unit::Mm).expect("written");
    let text = &emitted.text;
    assert_eq!(text.lines().filter(|l| *l == "D1").count(), 2, "{text}");
    assert_eq!(text.lines().filter(|l| *l == "M06 T7").count(), 1, "{text}");
    assert!(text.contains("G01 G41 D1 X20.000 Y20.000 Z-2.000 F800.000\n"));
    assert_eq!(emitted.worn[0], ["G41 D1".to_string()]);
    assert_eq!(read(&machine, text).expect("read").len(), 2);
    // An edge that is not the tool's is not read.
    let other = read(&machine, &text.replacen("\nD1\n", "\nD2\n", 1));
    assert_eq!(other.expect_err("not read").fault, Fault::Filled("edge"));
}
