//! Arcs written, read back and held against the poses they stand for.

use super::*;
use crate::tests::{arc_words, lying, tilting, upright, SITS};
use crate::Restate;
use crate::{Carried, Joint};
use bedev_math::{Portable, V3};
use bedev_path::{Contact, Path, SetupId, Step};

fn cut(feed: f64) -> Motion {
    Motion::Cut {
        contact: Contact::Flank,
        feed,
    }
}

/// The upright mill with words for arcs.
fn arc_mill() -> Machine {
    Machine {
        words: arc_words(),
        ..upright()
    }
}

/// A path from joint values: down onto the first, a cut to each of the
/// rest at one feed, and up.
fn through(machine: &Machine, values: &[[f64; 3]], feed: f64) -> Path {
    let pose = |v: [f64; 3]| machine.pose(&v, P3::ORIGIN);
    let lifted = |v: [f64; 3]| [v[0], v[1], v[2] + 5.0];
    let (first, last) = (values[0], values[values.len() - 1]);
    let mut steps = vec![
        Step {
            pose: pose(lifted(first)),
            motion: Motion::Reposition,
        },
        Step {
            pose: pose(first),
            motion: cut(300.0),
        },
    ];
    steps.extend(values[1..].iter().map(|v| Step {
        pose: pose(*v),
        motion: cut(feed),
    }));
    steps.push(Step {
        pose: pose(lifted(last)),
        motion: Motion::Reposition,
    });
    Path {
        setup: SetupId(0),
        tool: ToolId(7),
        steps,
    }
}

/// Points round a circle about (40, 30) in the first two slides' values,
/// from one angle to another in degrees, with as many chords.
fn circle(radius: f64, from: f64, to: f64, chords: usize) -> Vec<[f64; 3]> {
    (0..=chords)
        .map(|k| {
            let degrees = from + (to - from) * k as f64 / chords as f64;
            let (sin, cos) = degrees.to_radians().psin_cos();
            [40.0 + radius * cos, 30.0 + radius * sin, -2.0]
        })
        .collect()
}

fn run(path: &Path) -> Run<'_> {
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
        wear: &[],
    }
}

/// The lines of a program that go round.
fn arcs_of<'a>(machine: &Machine, text: &'a str) -> Vec<&'a str> {
    text.lines()
        .filter(|l| {
            machine
                .words
                .round(l.split(' ').next().unwrap_or(""))
                .is_some()
        })
        .collect()
}

/// Writes a program and holds it to what every program with arcs must
/// keep: it reads back to its poses, no pose or straight move between
/// two is farther from the arc written for it than the machine's data
/// allows, every arc ends on the written numbers of the pose it ends at,
/// and written again it is the same bytes.
fn written(machine: &Machine, run: Run) -> String {
    let text = emit(machine, &[run]).expect("written");
    assert_eq!(emit(machine, &[run]).as_ref(), Ok(&text));
    let values = solve(machine, &[run]).expect("solved");
    let stands = write(machine, &[run], &values, &[], &crate::Says::default())
        .stands
        .remove(0);
    let section = read(machine, &text).expect("read").remove(0);
    assert_eq!(stands.len(), section.moves.len());
    let within = machine.words.arcs.as_ref().map_or(0.0, |a| a.within);
    let mut step = 0;
    for (i, (m, stand)) in section.moves.iter().zip(&stands).enumerate() {
        let last = step + stand - 1;
        let ends: Vec<f64> = values[0].values[last]
            .iter()
            .map(|v| machine.words.written(*v))
            .collect();
        assert_eq!(m.values, ends, "step {last}");
        match &m.arc {
            None => assert_eq!(*stand, 1),
            Some(arc) => {
                let from = &section.moves[i - 1].values;
                let round = Round::of(machine, from, &m.values, arc).expect("an arc");
                let (by, at) = strays(
                    machine,
                    run.origin,
                    &round,
                    &values[0].values[step - 1..=last],
                )
                .expect("in order");
                assert!(by <= within, "{by} at {at} of the arc to step {last}");
                assert_eq!(m.along(machine, from, 1.0), m.values);
            }
        }
        step = last + 1;
    }
    assert_eq!(step, run.path.steps.len());
    text
}

#[test]
fn a_machine_with_no_words_for_arcs_is_given_every_chord() {
    let machine = upright();
    let path = through(&machine, &circle(20.0, 0.0, 90.0, 40), 800.0);
    let text = written(&machine, run(&path));
    assert_eq!(text.lines().filter(|l| l.starts_with("G01")).count(), 41);
    // The words for arcs change nothing where nothing goes round.
    let straight = through(&machine, &[[0.0, 0.0, -1.0], [50.0, 0.0, -1.0]], 800.0);
    assert_eq!(
        written(&arc_mill(), run(&straight)),
        written(&machine, run(&straight))
    );
}

#[test]
fn chords_round_a_quarter_circle_are_one_line_each_way_round() {
    let machine = arc_mill();
    let path = through(&machine, &circle(20.0, 0.0, 90.0, 40), 800.0);
    let text = written(&machine, run(&path));
    let expected = "\
G00 X60.000 Y30.000 Z3.000
G01 X60.000 Y30.000 Z-2.000 F300.000
G17
G03 X40.000 Y50.000 I-20.000 J0.000 F800.000
G00 X40.000 Y50.000 Z3.000
";
    assert!(text.contains(expected), "{text}");
    let back = through(&machine, &circle(20.0, 90.0, 0.0, 40), 800.0);
    let text = written(&machine, run(&back));
    assert!(
        text.contains("G17\nG02 X60.000 Y30.000 I0.000 J-20.000 F800.000\n"),
        "{text}"
    );
}

#[test]
fn an_arc_is_written_in_the_plane_its_slides_span() {
    let machine = arc_mill();
    // The same quarter circle stood up in the first and third slides.
    let stood: Vec<[f64; 3]> = circle(20.0, 0.0, 90.0, 40)
        .iter()
        .map(|v| [v[0], 7.0, v[1] - 80.0])
        .collect();
    let path = through(&machine, &stood, 800.0);
    let text = written(&machine, run(&path));
    // From the first slide's rising values toward the third's is
    // clockwise seen from where the second's take the tool.
    assert!(
        text.contains("G18\nG02 X40.000 Z-30.000 K0.000 I-20.000 F800.000\n"),
        "{text}"
    );
}

/// Whether the tool goes counter-clockwise round the arc of a move, seen
/// from the side the third slide's rising values take the tool to.
fn goes_counter(machine: &Machine, from: &[f64], m: &Move) -> bool {
    let arc = m.arc.as_ref().expect("an arc");
    let span = machine.span(arc.plane).expect("a plane");
    let tip = |t: f64| machine.pose(&m.along(machine, from, t), P3::ORIGIN).tip;
    let (a, b, c) = (tip(0.0), tip(0.05), tip(0.1));
    let mut up = vec![0.0; from.len()];
    up[span.third] = 1.0;
    let seen_from = machine.pose(&up, P3::ORIGIN).tip - P3::ORIGIN;
    (b - a).cross(c - b).dot(seen_from) > 0.0
}

#[test]
fn which_way_round_is_seen_from_where_the_third_slide_takes_the_tool() {
    // A mill whose second slide runs the other way, and one whose slides
    // lie along no axis and carry the part.
    let mut mirrored = arc_mill();
    mirrored.joints[1] = Joint::Linear {
        word: "Y".to_string(),
        carries: Carried::Tool,
        direction: -V3::Y,
        min: 0.0,
        max: 400.0,
    };
    let mut lying = lying();
    for (joint, word) in lying.joints.iter_mut().zip(["X", "Y", "Z"]) {
        if let Joint::Linear { word: named, .. } = joint {
            *named = word.to_string();
        }
    }
    lying.words = arc_words();
    for (machine, rising_is_counter) in [(arc_mill(), true), (mirrored, false), (lying, true)] {
        machine.check().expect("sound");
        for (from, to) in [(0.0, 90.0), (90.0, 0.0)] {
            let path = through(&machine, &circle(20.0, from, to, 40), 800.0);
            let text = written(&machine, run(&path));
            let section = read(&machine, &text).expect("read").remove(0);
            let at = section
                .moves
                .iter()
                .position(|m| m.arc.is_some())
                .expect("an arc");
            let (before, m) = (&section.moves[at - 1], &section.moves[at]);
            let counter = goes_counter(&machine, &before.values, m);
            assert_eq!(m.arc.map(|a| a.clockwise), Some(!counter));
            assert_eq!(counter, (to > from) == rising_is_counter);
        }
    }
}

#[test]
fn a_full_circle_is_one_line_and_a_smaller_largest_arc_cuts_it_up() {
    let mut machine = arc_mill();
    let path = through(&machine, &circle(20.0, 0.0, 360.0, 128), 800.0);
    let text = written(&machine, run(&path));
    assert_eq!(
        arcs_of(&machine, &text),
        vec!["G03 X60.000 Y30.000 I-20.000 J0.000 F800.000"]
    );
    let largest = |machine: &mut Machine, degrees: f64| {
        if let Some(arcs) = &mut machine.words.arcs {
            arcs.largest = degrees;
        }
    };
    largest(&mut machine, 180.0);
    let text = written(&machine, run(&path));
    assert_eq!(
        arcs_of(&machine, &text),
        vec![
            "G03 X20.000 Y30.000 I-20.000 J0.000 F800.000",
            "G03 X60.000 Y30.000 I20.000 J0.000 F800.000"
        ]
    );
    largest(&mut machine, 100.0);
    let text = written(&machine, run(&path));
    assert_eq!(arcs_of(&machine, &text).len(), 4, "{text}");
    // Twice round is two lines where a line is a full circle at most.
    largest(&mut machine, 360.0);
    let twice = through(&machine, &circle(20.0, 0.0, 720.0, 256), 800.0);
    let text = written(&machine, run(&twice));
    assert_eq!(
        arcs_of(&machine, &text),
        vec![
            "G03 X60.000 Y30.000 I-20.000 J0.000 F800.000",
            "G03 X60.000 Y30.000 I-20.000 J0.000 F800.000"
        ]
    );
}

#[test]
fn a_helix_is_written_only_where_the_machine_takes_one() {
    let mut machine = arc_mill();
    let down: Vec<[f64; 3]> = circle(20.0, 0.0, 180.0, 80)
        .iter()
        .enumerate()
        .map(|(k, v)| [v[0], v[1], -2.0 - 0.05 * k as f64])
        .collect();
    let path = through(&machine, &down, 800.0);
    let text = written(&machine, run(&path));
    assert!(arcs_of(&machine, &text).is_empty(), "{text}");
    assert_eq!(text.lines().filter(|l| l.starts_with("G01")).count(), 81);
    if let Some(arcs) = &mut machine.words.arcs {
        arcs.helix = true;
    }
    let text = written(&machine, run(&path));
    assert_eq!(
        arcs_of(&machine, &text),
        vec!["G03 X20.000 Y30.000 Z-6.000 I-20.000 J0.000 F800.000"]
    );
    // The third slide must go down evenly with the angle.
    let mut uneven = down.clone();
    for v in &mut uneven[40..] {
        v[2] = -4.0;
    }
    let text = written(&machine, run(&through(&machine, &uneven, 800.0)));
    assert!(!text.contains("X20.000 Y30.000 Z-4.000 I"), "{text}");
}

#[test]
fn a_change_of_feed_or_a_reposition_ends_an_arc() {
    let machine = arc_mill();
    let mut path = through(&machine, &circle(20.0, 0.0, 180.0, 80), 800.0);
    // The first forty chords are steps 2 to 41.
    for step in &mut path.steps[42..82] {
        step.motion = cut(400.0);
    }
    let text = written(&machine, run(&path));
    assert_eq!(
        arcs_of(&machine, &text),
        vec![
            "G03 X40.000 Y50.000 I-20.000 J0.000 F800.000",
            "G03 X20.000 Y30.000 I0.000 J-20.000 F400.000"
        ]
    );
    path.steps[42].motion = Motion::Reposition;
    let text = written(&machine, run(&path));
    let moving: Vec<&str> = text
        .lines()
        .filter(|l| machine.words.moves(l))
        .skip(4)
        .take(4)
        .collect();
    assert_eq!(moving[0], "G03 X40.000 Y50.000 I-20.000 J0.000 F800.000");
    assert!(moving[1].starts_with("G00 "), "{text}");
    assert!(moving[2].starts_with("G03 ") && moving[2].ends_with(" F400.000"));
    assert!(moving[3].starts_with("G00 "), "{text}");
}

#[test]
fn too_few_chords_or_chords_as_good_as_straight_stay_lines() {
    let machine = arc_mill();
    let none = |values: &[[f64; 3]]| {
        let text = written(&machine, run(&through(&machine, values, 800.0)));
        assert!(arcs_of(&machine, &text).is_empty(), "{text}");
    };
    let some = |values: &[[f64; 3]]| {
        let text = written(&machine, run(&through(&machine, values, 800.0)));
        assert_eq!(arcs_of(&machine, &text).len(), 1, "{text}");
    };
    // Three chords are not an arc, and four are.
    none(&circle(20.0, 0.0, 6.0, 3));
    some(&circle(20.0, 0.0, 8.0, 4));
    // Past the greatest radius, however far the chords bend.
    some(&circle(9_000.0, 0.0, 0.5, 40));
    none(&circle(11_000.0, 0.0, 0.5, 40));
    // Chords no farther from the line between their ends than an arc may
    // lie from them: 0.007 mm at the middle of 2 mm of an 80 mm radius.
    none(&circle(80.0, 0.0, 1.5, 8));
    some(&circle(80.0, 0.0, 2.5, 8));
}

#[test]
fn a_pose_farther_from_the_circle_than_the_machine_allows_is_in_no_arc() {
    let machine = arc_mill();
    let moved = |by: f64| {
        let mut values = circle(20.0, 0.0, 90.0, 40);
        // The twentieth point, half way round, pushed out from the centre.
        let (sin, cos) = 45.0_f64.to_radians().psin_cos();
        values[20][0] += by * cos;
        values[20][1] += by * sin;
        let text = written(&machine, run(&through(&machine, &values, 800.0)));
        let line = format!(
            "G01 X{} Y{}",
            machine.words.number(values[20][0]),
            machine.words.number(values[20][1])
        );
        (text, line)
    };
    // Within what the machine allows, with room for the written
    // decimals and the chords, the arc is still one.
    assert_eq!(arcs_of(&machine, &moved(0.004).0).len(), 1);
    // Just past it no one arc goes by the pose: what is written ends at
    // it, and what follows starts from it.
    let (text, line) = moved(0.012);
    let ends = line.strip_prefix("G01").expect("a straight move");
    assert!(text.lines().any(|l| l.contains(ends)), "{text}");
    assert!(arcs_of(&machine, &text).len() >= 2, "{text}");
}

/// How far apart in their distance from the written centre the two ends
/// of each arc in a program in the first plane are, the most of them,
/// with how many arcs there are.
fn ends_apart(machine: &Machine, text: &str) -> (usize, f64) {
    let word = |line: &str, letter: char| {
        line.split(' ')
            .find_map(|w| w.strip_prefix(letter))
            .and_then(|v| v.parse::<f64>().ok())
    };
    let arcs = arcs_of(machine, text);
    let (mut at, mut most) = ([0.0, 0.0], 0.0_f64);
    for line in text.lines() {
        let Some(to) = word(line, 'X').zip(word(line, 'Y')) else {
            continue;
        };
        if arcs.contains(&line) {
            let (i, j) = word(line, 'I').zip(word(line, 'J')).expect("a centre");
            let centre = [at[0] + i, at[1] + j];
            let start = i.phypot(j);
            let end = (to.0 - centre[0]).phypot(to.1 - centre[1]);
            most = most.max((end - start).abs());
        }
        at = [to.0, to.1];
    }
    (arcs.len(), most)
}

#[test]
fn no_arc_is_written_whose_ends_are_farther_apart_from_its_centre_than_the_machine_takes() {
    let taking = |ends: Option<f64>| {
        let mut machine = arc_mill();
        if let Some(arcs) = &mut machine.words.arcs {
            arcs.ends = ends;
        }
        machine
    };
    // Parts of circles whose ends and centres fall between the steps
    // three decimals show.
    let rounds: Vec<Vec<[f64; 3]>> = (0..12)
        .map(|k| {
            let k = f64::from(k);
            circle(7.3137 + 1.2719 * k, 3.1 * k, 41.7 + 17.3 * k, 60)
        })
        .collect();
    let written_for = |machine: &Machine| {
        rounds.iter().fold((0, 0.0_f64), |(count, most), values| {
            let text = written(machine, run(&through(machine, values, 800.0)));
            let (arcs, apart) = ends_apart(machine, &text);
            (count + arcs, most.max(apart))
        })
    };
    // A machine that does not say is given arcs whose ends are as far
    // apart as three decimals can put them, and no farther.
    let (unsaid, apart) = written_for(&taking(None));
    assert!(unsaid >= rounds.len(), "{unsaid}");
    assert!(apart > 0.0 && apart <= 0.003 + 1e-9, "{apart}");
    // One that says is given none whose ends are farther apart than it
    // takes: where there would be one, shorter arcs or chords.
    for takes in [0.0005, 0.0002, 0.0] {
        let (count, apart) = written_for(&taking(Some(takes)));
        assert!(apart <= takes + 1e-9, "{takes}: {apart}");
        assert_ne!(count, unsaid, "{takes}");
    }
    // One that takes more than the decimals make is given the same arcs.
    assert_eq!(written_for(&taking(Some(0.01))).0, unsaid);
}

#[test]
fn chords_that_cross_the_circle_are_not_its_arc() {
    let machine = arc_mill();
    // Every point is on the circle, and the moves between them cut
    // straight across it.
    let star: Vec<[f64; 3]> = circle(20.0, 0.0, 720.0, 5);
    let text = written(&machine, run(&through(&machine, &star, 800.0)));
    assert!(arcs_of(&machine, &text).is_empty(), "{text}");
}

/// A circle about the tool's axis in a setup the tool leans in, and one
/// in the setup's own plane, which the tool leans across.
fn leaning(machine: &Machine, about_axis: bool) -> Path {
    let axis = machine.pose(&[0.0, 0.0, 0.0, -30.0], SITS).axis;
    let (across, centre) = (V3::X, P3::new(30.0, 5.0, 4.0));
    let other = if about_axis {
        axis.cross(across)
    } else {
        V3::Y
    };
    let at = |k: usize| {
        let (sin, cos) = (k as f64 * 2.25).to_radians().psin_cos();
        centre + across * (12.0 * cos) + other * (12.0 * sin)
    };
    let step = |tip: P3, motion: Motion| Step {
        pose: bedev_path::Pose { tip, axis },
        motion,
    };
    let mut steps = vec![step(at(0) + axis * 5.0, Motion::Reposition)];
    steps.push(step(at(0), cut(300.0)));
    steps.extend((1..=40).map(|k| step(at(k), cut(800.0))));
    steps.push(step(at(40) + axis * 5.0, Motion::Reposition));
    Path {
        setup: SetupId(0),
        tool: ToolId(7),
        steps,
    }
}

#[test]
fn on_a_turned_table_an_arc_is_written_where_the_slides_make_one() {
    let machine = Machine {
        words: arc_words(),
        ..tilting()
    };
    machine.check().expect("sound");
    let sits = |path| Run {
        origin: SITS,
        cutting: Some(0.0),
        gauge: None,
        restate: Restate::Line,
        dwells: &[],
        pitch: None,
        wear: &[],
        ..run(path)
    };
    // About the tool's axis the tool goes round in the plane square to
    // the spindle, which two slides span while the third and the table
    // stay.
    let path = leaning(&machine, true);
    let text = written(&machine, sits(&path));
    let arcs = arcs_of(&machine, &text);
    assert_eq!(arcs.len(), 1, "{text}");
    assert!(arcs[0].starts_with("G03 X") && !arcs[0].contains('A'));
    assert!(!arcs[0].contains('Z'), "{text}");
    assert!(text.contains("\nG17\nG03 "), "{text}");
    // In the setup's own plane all three slides move as the tool goes
    // round, and the chords stay.
    let path = leaning(&machine, false);
    let text = written(&machine, sits(&path));
    assert!(arcs_of(&machine, &text).is_empty(), "{text}");
    assert_eq!(text.lines().filter(|l| l.starts_with("G01")).count(), 41);
}

#[test]
fn the_lines_of_a_path_with_arcs_are_its_own_section() {
    let machine = arc_mill();
    let round = through(&machine, &circle(20.0, 0.0, 360.0, 128), 800.0);
    let stood: Vec<[f64; 3]> = circle(20.0, 0.0, 90.0, 40)
        .iter()
        .map(|v| [v[0], 7.0, v[1] - 80.0])
        .collect();
    let stood = through(&machine, &stood, 800.0);
    let (text, wrote) =
        emit_lines(&machine, &[run(&round), run(&stood), run(&round)]).expect("written");
    let lines: Vec<&str> = text.lines().collect();
    let (start, end) = (&machine.words.start, &machine.words.end);
    assert_eq!(wrote[0].first, start.len() + 1);
    assert_eq!(wrote[2].last, lines.len() - end.len());
    let sections = read(&machine, &text).expect("read");
    for (wrote, section) in wrote.iter().zip(&sections) {
        // Each path chooses its own plane, so its lines alone read.
        let own = lines[wrote.first - 1..wrote.last].iter().copied();
        assert_eq!(own.clone().filter(|l| l.starts_with("G1")).count(), 1);
        let alone: String = start
            .iter()
            .map(String::as_str)
            .chain(own)
            .chain(end.iter().map(String::as_str))
            .flat_map(|line| [line, "\n"])
            .collect();
        assert_eq!(read(&machine, &alone).as_ref(), Ok(&vec![section.clone()]));
    }
}

#[test]
fn an_arc_that_reads_back_as_another_is_caught() {
    let machine = arc_mill();
    let path = through(&machine, &circle(20.0, 0.0, 90.0, 40), 800.0);
    let text = written(&machine, run(&path));
    let arc = "G03 X40.000 Y50.000 I-20.000 J0.000 F800.000";
    assert!(text.contains(arc));
    let found = |to: &str| {
        let sections = read(&machine, &text.replace(arc, to)).expect("read");
        differs(&machine, &run(&path), &sections[0], &[1, 1, 40, 1])
    };
    assert_eq!(found(arc), None);
    // A centre a little nearer both ends leaves the middle of the arc off
    // the poses.
    match found("G03 X40.000 Y50.000 I-19.950 J0.050 F800.000") {
        Some(Differs::Arc { step, by }) => {
            assert!((2..42).contains(&step) && by > 0.012 && by < 0.1, "{by}")
        }
        other => panic!("{other:?}"),
    }
    // The other way round goes three quarters of a circle.
    assert!(matches!(
        found("G02 X40.000 Y50.000 I-20.000 J0.000 F800.000"),
        Some(Differs::Order { .. })
    ));
    assert!(matches!(
        found("G03 X40.000 Y50.010 I-20.000 J0.000 F800.000"),
        Some(Differs::Pose { step: 41, .. })
    ));
    assert_eq!(
        found("G03 X40.000 Y50.000 I-20.000 J0.000 F810.000"),
        Some(Differs::Feed { step: 2 })
    );
    assert_eq!(
        found("G01 X40.000 Y50.000 Z-2.000 F800.000"),
        Some(Differs::Motion { step: 2 })
    );
}

#[test]
fn an_arc_that_is_not_what_is_written_is_not_read() {
    let machine = arc_mill();
    let path = through(&machine, &circle(20.0, 0.0, 90.0, 40), 800.0);
    let text = written(&machine, run(&path));
    let fault = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        read(&machine, &text.replace(from, to))
            .err()
            .map(|e| (e.line, e.fault))
    };
    assert_eq!(fault("G17\n", "G17\n"), None);
    assert_eq!(fault("G17\nG03", "G03"), Some((12, Fault::NoPlane)));
    assert_eq!(fault(" J0.000", ""), Some((13, Fault::Centre)));
    assert_eq!(fault("I-20.000", "I0.000"), Some((13, Fault::Centre)));
    assert_eq!(
        fault("Y50.000 I", "Y50.000 Z-2.000 I"),
        Some((13, Fault::ArcMoves("Z-2.000".to_string())))
    );
    assert_eq!(
        fault("I-20.000 J0.000", "I-20.000 K0.000"),
        Some((13, Fault::Word("K0.000".to_string())))
    );
    assert_eq!(
        fault("I-20.000 J0.000", "I-20.000 I0.000 J0.000"),
        Some((13, Fault::Twice("I0.000".to_string())))
    );
    // A word for a centre is no word of a straight move.
    assert_eq!(
        fault("Z-2.000 F300.000", "Z-2.000 I1.000 F300.000"),
        Some((11, Fault::Word("I1.000".to_string())))
    );
    // An arc cannot be the first move: it starts from somewhere.
    assert_eq!(
        fault(
            "G00 X60.000 Y30.000 Z3.000\nG01 X60.000 Y30.000 Z-2.000 F300.000\n",
            ""
        ),
        Some((11, Fault::CutFromNowhere))
    );
}

#[test]
fn a_machine_that_needs_no_line_to_choose_its_one_plane_writes_none() {
    let mut machine = arc_mill();
    if let Some(arcs) = &mut machine.words.arcs {
        arcs.planes.truncate(1);
        arcs.planes[0].select = None;
    }
    let path = through(&machine, &circle(20.0, 0.0, 90.0, 40), 800.0);
    let text = written(&machine, run(&path));
    assert!(
        text.contains("F300.000\nG03 X40.000 Y50.000 I-20.000 J0.000 F800.000\n"),
        "{text}"
    );
}

#[test]
fn a_move_is_followed_from_its_start_to_its_end() {
    let machine = arc_mill();
    let arc = Move {
        dwell: None,
        values: vec![40.0, 50.0, -2.0],
        feed: Some(800.0),
        arc: Some(Arc {
            plane: 0,
            centre: [40.0, 30.0],
            clockwise: false,
        }),
        held: vec![Held::Unsaid; 3],
        inverse: false,
        shift: None,
    };
    let from = [60.0, 30.0, -2.0];
    let half = arc.along(&machine, &from, 0.5);
    let root = 200.0_f64.sqrt();
    assert!((half[0] - 40.0 - root).abs() < 1e-12 && (half[1] - 30.0 - root).abs() < 1e-12);
    let straight = Move { arc: None, ..arc };
    assert_eq!(straight.along(&machine, &from, 0.5), vec![50.0, 40.0, -2.0]);
}

#[test]
fn arc_steps_map_to_their_arc_line_and_step_at_returns_arc_endpoint() {
    let machine = arc_mill();
    let path = through(&machine, &circle(20.0, 0.0, 90.0, 40), 800.0);
    let (text, lines) = emit_lines(&machine, &[run(&path)]).expect("written");
    let wrote = &lines[0];
    assert_eq!(wrote.steps.len(), path.steps.len());
    let arc_line = text
        .lines()
        .position(|l| l.starts_with("G03 "))
        .expect("an arc line")
        + 1;
    // All 40 chords of the 90-degree arc map to the same G03 line.
    let matching: Vec<usize> = wrote
        .steps
        .iter()
        .enumerate()
        .filter_map(|(step, &l)| (l == arc_line).then_some(step))
        .collect();
    assert_eq!(matching.len(), 40);
    assert_eq!(wrote.step_at(arc_line), matching.last().copied());
}
