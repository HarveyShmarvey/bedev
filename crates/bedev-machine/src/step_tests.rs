//! What a program says of each step of its paths: how long it takes,
//! and where it takes the joints.

use bedev_math::Portable;
use bedev_path::{Contact, Dwell, Motion, Path, SetupId, Step, ToolId};

use crate::program::stands;
use crate::tests::{arc_words, tilting, upright, SITS};
use crate::Restate;
use crate::{
    emit_reached_in, read, Cycles, Emitted, Machine, Moved, Run, Time, Turning, Unit, Writes,
};

/// A machine with these rates for its joints, in their order.
fn rated(mut machine: Machine, rates: &[f64]) -> Machine {
    let words = machine.joints.iter().map(|j| j.word().to_string());
    machine.words.rapid_rates = words.zip(rates.iter().copied()).collect();
    machine
}

/// The tilting mill, given cuts while its table turns, a line for a
/// wait, and a turn that ends its programs.
fn turning() -> Machine {
    let mut machine = tilting();
    machine.words.turning = Some(Turning {
        inverse_time: "G93".to_string(),
        per_minute: "G94".to_string(),
        within: 0.005,
        rates: vec![("A".to_string(), 3600.0)],
    });
    machine.words.dwell = Some("G04 P{seconds}".to_string());
    machine.words.end_at = vec![("A".to_string(), -30.0)];
    machine
}

/// A path through these joint values, each cut at its feed or not cut.
fn path(machine: &Machine, tool: u32, steps: &[(&[f64], Option<f64>)]) -> Path {
    let step = |(values, feed): &(&[f64], Option<f64>)| Step {
        pose: machine.pose(values, SITS),
        motion: match feed {
            None => Motion::Reposition,
            Some(feed) => Motion::Cut {
                contact: Contact::Face,
                feed: *feed,
            },
        },
    };
    Path {
        setup: SetupId(0),
        tool: ToolId(tool),
        steps: steps.iter().map(step).collect(),
    }
}

/// Down, two cuts of 3 and 70, up 5.5 and across 40, the table turned
/// so far throughout.
fn slot(machine: &Machine, turned: f64) -> Path {
    let turn = &[turned][..machine.joints.len() - 3];
    let at = |x: f64, z: f64| [&[x, 1.0, z], turn].concat();
    let steps = [
        (at(-5.0, 5.0), None),
        (at(-5.0, 2.0), Some(300.0)),
        (at(65.0, 2.0), Some(700.0)),
        (at(65.0, 7.5), None),
        (at(25.0, 7.5), None),
    ];
    let steps: Vec<(&[f64], Option<f64>)> = steps.iter().map(|(v, f)| (&v[..], *f)).collect();
    path(machine, 7, &steps)
}

/// A cut, a move that turns the table without cutting, a cut that turns
/// it, and a move away.
fn swept(machine: &Machine) -> Path {
    path(
        machine,
        7,
        &[
            (&[0.0, 1.0, 30.0, 0.0], None),
            (&[0.0, 1.0, 25.0, 0.0], Some(200.0)),
            (&[0.0, 1.0, 25.0, 20.0], None),
            (&[4.0, 1.0, 25.0, 31.5], Some(150.0)),
            (&[4.0, 1.0, 60.0, 31.5], None),
        ],
    )
}

fn run<'a>(path: &'a Path, dwells: &'a [Dwell]) -> Run<'a> {
    Run {
        path,
        speed: 3000.0,
        coolant: false,
        offset: 0,
        origin: SITS,
        cutting: Some(0.0),
        gauge: None,
        restate: Restate::Line,
        dwells,
        pitch: None,
        wear: &[],
    }
}

fn written(machine: &Machine, runs: &[Run]) -> Emitted {
    emit_reached_in(machine, runs, Unit::Mm).expect("written")
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1.0)
}

#[test]
fn the_steps_of_a_path_take_together_exactly_what_the_path_is_said_to() {
    let rates = [20000.0, 20000.0, 11000.0, 9000.0];
    let waits = [Dwell {
        step: 1,
        seconds: 1.5,
    }];
    for machine in [rated(turning(), &rates), turning()] {
        let (level, quarter, swept) = (slot(&machine, 0.0), slot(&machine, 90.0), swept(&machine));
        let runs = [
            run(&level, &[]),
            run(&quarter, &waits),
            run(&swept, &[]),
            run(&level, &waits),
        ];
        let emitted = written(&machine, &runs);
        assert_eq!(emitted.step_times.len(), runs.len());
        for ((run, time), steps) in runs.iter().zip(&emitted.times).zip(&emitted.step_times) {
            assert_eq!(steps.steps.len(), run.path.steps.len());
            assert_eq!(steps.steps[0].moved, Moved::First);
            // To the last bit: the path's time is these sums.
            assert_eq!(steps.cutting(), time.cutting);
            assert_eq!(steps.repositioning(), time.repositioning);
            // A step cuts where its move does.
            for (timed, step) in steps.steps.iter().zip(&run.path.steps).skip(1) {
                let cuts = matches!(step.motion, Motion::Cut { .. });
                assert_eq!(timed.moved.cuts(), cuts);
            }
        }
        assert!(Time::of(&emitted.times).cutting > 0.0);
    }
}

#[test]
fn each_step_takes_what_its_own_move_takes() {
    let machine = rated(turning(), &[20000.0, 20000.0, 11000.0, 9000.0]);
    let level = slot(&machine, 0.0);
    let emitted = written(&machine, &[run(&level, &[])]);
    let took: Vec<Moved> = emitted.step_times[0]
        .steps
        .iter()
        .map(|s| s.moved)
        .collect();
    let [Moved::First, Moved::Cut(down), Moved::Cut(along), Moved::Reposition(Some(up)), Moved::Reposition(Some(across))] =
        took[..]
    else {
        panic!("{took:?}");
    };
    assert!(close(down, 3.0 / 300.0));
    assert!(close(along, 70.0 / 700.0));
    assert!(close(up, 5.5 / 11000.0));
    assert!(close(across, 40.0 / 20000.0));
}

#[test]
fn the_turns_before_and_after_a_path_are_no_step_of_it() {
    let machine = rated(turning(), &[20000.0, 20000.0, 11000.0, 9000.0]);
    let (level, quarter) = (slot(&machine, 0.0), slot(&machine, 90.0));
    let runs = [run(&level, &[]), run(&quarter, &[]), run(&level, &[])];
    let emitted = written(&machine, &runs);
    let [first, second, last] = &emitted.step_times[..] else {
        panic!("three paths");
    };
    // Where the table stands when a program begins is not known.
    assert_eq!(first.turn_before, None);
    assert!(close(second.turn_before.expect("rated"), 90.0 / 9000.0));
    assert!(close(last.turn_before.expect("rated"), 90.0 / 9000.0));
    // Only the last path has the turn that ends the program.
    assert_eq!(first.turn_after, Some(0.0));
    assert_eq!(second.turn_after, Some(0.0));
    assert!(close(last.turn_after.expect("rated"), 30.0 / 9000.0));
    // The steps of the same moves take the same, whatever turn is made
    // before them and after.
    let within = first.repositioning_steps().expect("rated");
    assert!(close(within, 5.5 / 11000.0 + 40.0 / 20000.0));
    assert!(close(second.repositioning_steps().expect("rated"), within));
    assert!(close(last.repositioning_steps().expect("rated"), within));
    let whole = emitted.times[2].repositioning.expect("rated");
    assert!(close(whole, within + 90.0 / 9000.0 + 30.0 / 9000.0));
    // A machine with no joint that turns makes no turn.
    let flat = rated(upright(), &[20000.0, 20000.0, 11000.0]);
    let cut = slot(&flat, 0.0);
    let steps = &written(&flat, &[run(&cut, &[])]).step_times[0];
    assert_eq!(
        (steps.turn_before, steps.turn_after),
        (Some(0.0), Some(0.0))
    );
}

#[test]
fn a_move_no_rate_times_is_not_known_and_is_not_nothing() {
    let machine = turning();
    let (level, swept) = (slot(&machine, 0.0), swept(&machine));
    let emitted = written(&machine, &[run(&level, &[]), run(&swept, &[])]);
    let [level, swept] = &emitted.step_times[..] else {
        panic!("two paths");
    };
    assert!(!level.rated);
    assert_eq!(level.steps[3].moved, Moved::Reposition(None));
    assert_eq!(level.steps[3].minutes(), None);
    assert_eq!(level.repositioning_steps(), None);
    assert_eq!(level.repositioning(), None);
    assert_eq!((swept.turn_before, swept.turn_after), (None, None));
    // The moves that cut are known all the same.
    assert!(close(level.steps[1].minutes().expect("fed"), 3.0 / 300.0));
    // And so is a move that turns the part without cutting: it is fed,
    // and its lines say how long it takes.
    let Moved::RepositionFed(turned) = swept.steps[2].moved else {
        panic!("{:?}", swept.steps[2]);
    };
    assert!(turned > 0.0);
    assert!(matches!(swept.steps[3].moved, Moved::Cut(m) if m > 0.0));
    assert_eq!(swept.steps[4].moved, Moved::Reposition(None));
}

#[test]
fn a_wait_is_at_its_step() {
    let machine = rated(turning(), &[20000.0, 20000.0, 11000.0, 9000.0]);
    let level = slot(&machine, 0.0);
    let waits = [Dwell {
        step: 2,
        seconds: 1.5,
    }];
    let plain = &written(&machine, &[run(&level, &[])]).step_times[0];
    let waited = &written(&machine, &[run(&level, &waits)]).step_times[0];
    for (step, (plain, waited)) in plain.steps.iter().zip(&waited.steps).enumerate() {
        assert_eq!(plain.moved, waited.moved);
        assert_eq!(plain.waited, 0.0);
        assert_eq!(waited.waited, if step == 2 { 0.025 } else { 0.0 });
    }
    let along = waited.steps[2];
    assert!(close(along.minutes().expect("fed"), 70.0 / 700.0 + 0.025));
}

/// Holds each step's joints, as `emitted` gives them, against the moves
/// its program reads back as: where a move ends is the last of the
/// steps it stands for.
fn held_against_the_program(machine: &Machine, runs: &[Run], emitted: &Emitted) {
    let sections = read(machine, &emitted.text).expect("read");
    let stands = stands(machine, runs);
    assert_eq!(emitted.joints.len(), runs.len());
    for (((run, joints), section), stands) in
        runs.iter().zip(&emitted.joints).zip(&sections).zip(&stands)
    {
        assert_eq!(joints.steps(), run.path.steps.len());
        let words: Vec<&str> = machine.joints.iter().map(|j| j.word()).collect();
        assert_eq!(joints.words(), words);
        let mut steps = 0;
        for (read, stand) in section.moves.iter().zip(stands) {
            steps += stand;
            if *stand == 0 {
                continue;
            }
            let said: Vec<f64> = joints.at(steps - 1).map(|joint| joint.value).collect();
            assert_eq!(said, read.values, "step {}", steps - 1);
        }
        assert_eq!(steps, joints.steps());
        assert_eq!(joints.at(steps).count(), 0);
    }
}

/// The lines of a program that move the tool through every joint, each
/// with its words in order after the word that moves.
fn moves_said(machine: &Machine, text: &str) -> Vec<String> {
    let words = &machine.words;
    let moves = text.lines().filter_map(|line| {
        let rest = [&words.rapid, &words.feed]
            .iter()
            .find_map(|word| line.strip_prefix(word.as_str()))?;
        let said: Vec<&str> = rest.split_whitespace().collect();
        let joints = machine.joints.len();
        let whole = said.len() >= joints
            && said
                .iter()
                .zip(&machine.joints)
                .all(|(s, j)| s.starts_with(j.word()));
        whole.then(|| said[..joints].join(" "))
    });
    moves.collect()
}

#[test]
fn each_steps_joints_are_the_numbers_its_line_of_the_program_holds() {
    let machine = rated(turning(), &[20000.0, 20000.0, 11000.0, 9000.0]);
    let (level, quarter, swept) = (slot(&machine, 0.0), slot(&machine, 90.0), swept(&machine));
    let runs = [run(&level, &[]), run(&quarter, &[]), run(&swept, &[])];
    let emitted = written(&machine, &runs);
    held_against_the_program(&machine, &runs, &emitted);
    // Said, a joint is its word and its number as the line holds them.
    let said = |path: usize, step: usize| {
        let all: Vec<String> = emitted.joints[path]
            .at(step)
            .map(|j| j.to_string())
            .collect();
        all.join(" ")
    };
    assert_eq!(said(1, 2), "X65.000 Y1.000 Z2.000 A90.000");
    assert!(emitted
        .text
        .contains("G01 X65.000 Y1.000 Z2.000 A90.000 F700.000\n"));
    // Each line that moves through every joint is a step's, in order.
    let lines = moves_said(&machine, &emitted.text);
    let mut left = lines.iter().peekable();
    for (path, joints) in emitted.joints.iter().enumerate() {
        for step in 0..joints.steps() {
            let said = said(path, step);
            while left.next_if(|line| **line != said).is_some() {}
            assert_eq!(left.next(), Some(&said), "path {path} step {step}");
        }
    }
    // The joints that turn alone, for what says where the part is turned.
    assert_eq!(emitted.joints[1].turned_at(2), "A90.000");
    assert_eq!(emitted.joints[2].turned_at(3), "A31.500");
    let turned: Vec<bool> = emitted.joints[0].at(0).map(|joint| joint.turns).collect();
    assert_eq!(turned, [false, false, false, true]);
}

#[test]
fn the_steps_an_arc_or_a_cycle_stands_for_have_their_joints_too() {
    // A quarter circle in chords, which the machine writes as one arc.
    let mut machine = upright();
    machine.words = arc_words();
    let mut steps: Vec<([f64; 3], Option<f64>)> = vec![([30.0, 10.0, 5.0], None)];
    steps.push(([30.0, 10.0, -1.0], Some(100.0)));
    for k in 1..=64 {
        let angle = (k as f64) * std::f64::consts::FRAC_PI_2 / 64.0;
        let (sin, cos) = angle.psin_cos();
        steps.push(([10.0 + 20.0 * cos, 10.0 + 20.0 * sin, -1.0], Some(400.0)));
    }
    steps.push(([10.0, 30.0, 5.0], None));
    let rows: Vec<Vec<f64>> = steps.iter().map(|(at, _)| at.to_vec()).collect();
    let rows: Vec<(&[f64], Option<f64>)> = rows
        .iter()
        .zip(&steps)
        .map(|(v, s)| (&v[..], s.1))
        .collect();
    let round = path(&machine, 3, &rows);
    let runs = [run(&round, &[])];
    let emitted = written(&machine, &runs);
    assert!(emitted.text.contains("G03 "), "{}", emitted.text);
    held_against_the_program(&machine, &runs, &emitted);
    // A step part of the way round is on no line, and is said as a
    // line would say it.
    let midway: Vec<String> = emitted.joints[0].at(33).map(|j| j.to_string()).collect();
    assert_eq!(midway, ["X24.142", "Y24.142", "Z-1.000"]);

    // Two holes, each one line of a cycle.
    let mut machine = upright();
    machine.words.cycles = Some(Cycles {
        drill: Some("G98 G81 {hole} Z{bottom} R{clear} F{feed}".to_string()),
        dwell: None,
        tap: None,
        peck: None,
        cancel: Some("G80".to_string()),
        feed: None,
        modal: None,
    });
    let hole = |x: f64| {
        [
            ([x, 10.0, 5.0], None),
            ([x, 10.0, -15.0], Some(100.0)),
            ([x, 10.0, 5.0], None),
        ]
    };
    let rows: Vec<([f64; 3], Option<f64>)> = [hole(10.0), hole(40.0)].concat();
    let values: Vec<Vec<f64>> = rows.iter().map(|(at, _)| at.to_vec()).collect();
    let rows: Vec<(&[f64], Option<f64>)> = values
        .iter()
        .zip(&rows)
        .map(|(v, s)| (&v[..], s.1))
        .collect();
    let holes = path(&machine, 4, &rows);
    let runs = [run(&holes, &[])];
    let emitted = written(&machine, &runs);
    assert!(emitted.text.contains("G81 "), "{}", emitted.text);
    held_against_the_program(&machine, &runs, &emitted);
}

#[test]
fn a_program_in_inches_says_its_joints_in_inches() {
    let mut machine = rated(turning(), &[20000.0, 20000.0, 11000.0, 9000.0]);
    let unit = |unit: Unit, word: &str, decimals: usize| Writes {
        unit,
        word: word.to_string(),
        decimals,
        speed_decimals: None,
        feed_decimals: None,
    };
    machine.words.writes = vec![unit(Unit::Mm, "G21", 3), unit(Unit::Inch, "G20", 4)];
    machine.words.start[1] = "{units}".to_string();
    let quarter = slot(&machine, 90.0);
    let runs = [run(&quarter, &[])];
    let emitted = emit_reached_in(&machine, &runs, Unit::Inch).expect("written");
    let said: Vec<String> = emitted.joints[0].at(2).map(|j| j.to_string()).collect();
    // 65 mm, 1 mm and 2 mm in inches to four places, and degrees.
    assert_eq!(said.join(" "), "X2.5591 Y0.0394 Z0.0787 A90.0000");
    assert!(
        emitted.text.contains(&format!("G01 {} F", said.join(" "))),
        "{}",
        emitted.text
    );
    // The time of a step is in minutes whatever the program is written in.
    let mm = emit_reached_in(&machine, &runs, Unit::Mm).expect("written");
    for (inch, mm) in emitted.step_times[0]
        .steps
        .iter()
        .zip(&mm.step_times[0].steps)
    {
        let (inch, mm) = (inch.minutes().expect("rated"), mm.minutes().expect("rated"));
        assert!((inch - mm).abs() < 1e-9, "{inch} {mm}");
    }
}
