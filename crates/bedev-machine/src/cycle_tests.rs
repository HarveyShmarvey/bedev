//! Holes written as the machine's own cycles, and waits.

use bedev_math::V3;
use bedev_path::{Contact, Dwell, Motion, Path, SetupId, Step, ToolId};

use crate::program::{check, stands};
use crate::tests::{lying, tilting, upright, SITS};
use crate::Restate;
use crate::{
    emit, emit_lines, emit_lines_in, read, Cycles, Differs, EmitError, Fault, Machine,
    MachineError, Run, Unit, Writes,
};

/// A machine with a line for a wait and every cycle, each with the word
/// of the slide along its spindle, which is its third joint.
fn cycled(mut machine: Machine) -> Machine {
    let along = machine.joints[2].word().to_string();
    let line = |word: &str, wait: &str| {
        Some(format!(
            "G98 {word} {{hole}} {along}{{bottom}} R{{clear}}{wait} F{{feed}}"
        ))
    };
    machine.words.dwell = Some("G04 P{seconds}".to_string());
    machine.words.cycles = Some(Cycles {
        drill: line("G81", ""),
        dwell: line("G82", " P{milliseconds}"),
        tap: line("G84", ""),
        peck: None,
        cancel: Some("G80".to_string()),
        feed: None,
        modal: None,
    });
    machine.check().expect("sound");
    machine
}

/// A path through these values of the first three joints, a joint that
/// turns held at 30 degrees, each cut at its feed.
fn through(machine: &Machine, rows: &[([f64; 3], Option<f64>)]) -> Path {
    let steps = rows.iter().map(|(at, feed)| {
        let mut values = at.to_vec();
        values.resize(machine.joints.len(), 30.0);
        Step {
            pose: machine.pose(&values, SITS),
            motion: match feed {
                None => Motion::Reposition,
                Some(feed) => Motion::Cut {
                    contact: Contact::Tip,
                    feed: *feed,
                },
            },
        }
    });
    Path {
        setup: SetupId(0),
        tool: ToolId(4),
        steps: steps.collect(),
    }
}

/// Two holes 15 deep from 5 over them, each fed in at 100 and come out
/// of at `out`, or without cutting.
fn two_holes(machine: &Machine, out: Option<f64>) -> Path {
    let hole = |x: f64| {
        [
            ([x, 30.0, 5.0], None),
            ([x, 30.0, -10.0], Some(100.0)),
            ([x, 30.0, 5.0], out),
        ]
    };
    through(machine, &[hole(20.0), hole(40.0)].concat())
}

fn run<'a>(path: &'a Path, dwells: &'a [Dwell]) -> Run<'a> {
    Run {
        path,
        speed: 500.0,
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

fn machines() -> [Machine; 3] {
    [upright(), lying(), tilting()]
}

#[test]
fn a_cycle_reads_back_to_the_moves_the_same_path_is_written_as_move_by_move() {
    for plain in machines() {
        let machine = cycled(plain.clone());
        let path = two_holes(&machine, None);
        let waits = [1, 4].map(|step| Dwell { step, seconds: 1.5 });
        for dwells in [&[][..], &waits[..]] {
            let runs = [run(&path, dwells)];
            let (text, wrote) = emit_lines(&machine, &runs).expect("written");
            let word = if dwells.is_empty() {
                "G98 G81 "
            } else {
                "G98 G82 "
            };
            let holes: Vec<usize> = text
                .lines()
                .enumerate()
                .filter(|(_, line)| line.starts_with(word))
                .map(|(at, _)| at + 1)
                .collect();
            // A line for each hole, the cycle ended once after the last,
            // and no cut written as a move.
            assert_eq!(holes.len(), 2, "{text}");
            assert_eq!(text.lines().filter(|line| *line == "G80").count(), 1);
            assert_eq!(text.lines().nth(holes[1]), Some("G80"));
            assert!(!text.lines().any(|line| line.starts_with("G01")));
            // The steps of a hole are its line's: the cut and the way
            // out of the first, and the way across as well of the second.
            let steps = &wrote[0].steps;
            assert_eq!(
                steps[1..],
                [holes[0], holes[0], holes[1], holes[1], holes[1]]
            );
            assert!(steps[0] < holes[0]);
            assert_eq!(wrote[0].step_at(holes[0]), Some(2));
            assert_eq!(wrote[0].step_at(holes[1]), Some(5));
            assert_eq!(wrote[0].line_of(3), Some(holes[1]));
            // Read, it is the moves of the program a machine with no
            // cycle is given, wait for wait.
            let cycle = &read(&machine, &text).expect("read")[0];
            let mut long = plain.clone();
            long.words.dwell = machine.words.dwell.clone();
            let by_moves = emit(&long, &runs).expect("written");
            assert!(!by_moves.contains("G8"));
            let moves = &read(&long, &by_moves).expect("read")[0];
            assert_eq!(cycle.moves, moves.moves, "{text}\n{by_moves}");
            assert_eq!(cycle.moves.len(), path.steps.len());
            for (step, m) in cycle.moves.iter().enumerate() {
                let waited = dwells.iter().find(|d| d.step == step).map(|d| d.seconds);
                assert_eq!(m.dwell, waited);
                let pose = machine.pose(&m.values, SITS);
                assert!((pose.tip - path.steps[step].pose.tip).length() < 2e-3);
            }
        }
    }
}

#[test]
fn a_machine_is_given_move_by_move_what_it_states_no_cycle_for() {
    for plain in machines() {
        let path = two_holes(&plain, None);
        let by_moves = emit(&plain, &[run(&path, &[])]).expect("written");
        assert!(!by_moves.contains("G8"));
        // A machine that states cycles, and none for these steps, writes
        // the same bytes.
        let mut taps = cycled(plain.clone());
        let cycles = taps.words.cycles.as_mut().expect("cycles");
        (cycles.drill, cycles.dwell) = (None, None);
        taps.words.dwell = None;
        assert_eq!(emit(&taps, &[run(&path, &[])]), Ok(by_moves.clone()));
        // A drill that comes out and goes in again is no hole of a cycle:
        // each bite is written move by move.
        let machine = cycled(plain.clone());
        let pecked = through(
            &machine,
            &[
                ([20.0, 30.0, 5.0], None),
                ([20.0, 30.0, -4.0], Some(100.0)),
                ([20.0, 30.0, 5.0], None),
                ([20.0, 30.0, -3.5], None),
                ([20.0, 30.0, -10.0], Some(100.0)),
                ([20.0, 30.0, 5.0], None),
            ],
        );
        let text = emit(&machine, &[run(&pecked, &[])]).expect("written");
        assert!(!text.contains("G8"), "{text}");
        assert_eq!(emit(&plain, &[run(&pecked, &[])]), Ok(text));
    }
}

#[test]
fn a_tap_is_written_with_the_cycle_that_taps_and_never_without() {
    for plain in machines() {
        let machine = cycled(plain.clone());
        let path = two_holes(&machine, Some(100.0));
        let tapped = |path| Run {
            pitch: Some(0.2),
            wear: &[],
            ..run(path, &[])
        };
        let text = emit(&machine, &[tapped(&path)]).expect("written");
        let taps = text.lines().filter(|line| line.starts_with("G98 G84 "));
        assert_eq!(taps.count(), 2, "{text}");
        assert!(!text.lines().any(|line| line.starts_with("G01")));
        // Read, the tap is fed in and fed out.
        let section = &read(&machine, &text).expect("read")[0];
        let feeds: Vec<Option<f64>> = section.moves.iter().map(|m| m.feed).collect();
        let fed = Some(100.0);
        assert_eq!(feeds, [None, fed, fed, None, fed, fed]);
        // A machine that states no cycle that taps is given no tap, and
        // neither is one whose cycle the tap's steps are not: fed out
        // faster than in.
        let refused = Err(EmitError::NoTapping { path: 0 });
        assert_eq!(emit(&plain, &[tapped(&path)]), refused);
        let mut untapped = machine.clone();
        untapped.words.cycles.as_mut().expect("cycles").tap = None;
        assert_eq!(emit(&untapped, &[tapped(&path)]), refused);
        let hurried = two_holes(&machine, Some(200.0));
        assert_eq!(emit(&machine, &[tapped(&hurried)]), refused);
        // The same steps with no tap are a reamer's, written move by
        // move.
        let reamed = emit(&machine, &[run(&path, &[])]).expect("written");
        assert!(!reamed.contains("G8"));
    }
}

#[test]
fn a_wait_is_written_where_the_machine_has_a_line_or_a_cycle_for_it() {
    for plain in machines() {
        let machine = cycled(plain.clone());
        let wait = [Dwell {
            step: 1,
            seconds: 0.25,
        }];
        // In a cycle that waits, in thousandths of a second.
        let drilled = two_holes(&machine, None);
        let text = emit(&machine, &[run(&drilled, &wait)]).expect("written");
        let waited: Vec<&str> = text.lines().filter(|l| l.starts_with("G98 G82 ")).collect();
        assert_eq!(waited.len(), 1, "{text}");
        assert!(waited[0].contains(" P250 "), "{text}");
        assert_eq!(
            text.lines().filter(|l| l.starts_with("G98 G81 ")).count(),
            1
        );
        // On a line of its own after the move it follows, where the
        // steps are no hole of a cycle.
        let reamed = two_holes(&machine, Some(100.0));
        let text = emit(&machine, &[run(&reamed, &wait)]).expect("written");
        let lines: Vec<&str> = text.lines().collect();
        let at = lines
            .iter()
            .position(|l| *l == "G04 P0.250")
            .expect("a wait");
        assert!(lines[at - 1].starts_with("G01 ") && lines[at + 1].starts_with("G01 "));
        let section = &read(&machine, &text).expect("read")[0];
        let waits: Vec<Option<f64>> = section.moves.iter().map(|m| m.dwell).collect();
        assert_eq!(waits, [None, Some(0.25), None, None, None, None]);
        // A machine with neither is given no path that waits, and one
        // with the cycle alone none whose wait is not a hole's.
        let refused = Err(EmitError::NoDwell { path: 0 });
        assert_eq!(emit(&plain, &[run(&drilled, &wait)]), refused);
        let mut cycle_only = machine.clone();
        cycle_only.words.dwell = None;
        assert!(emit(&cycle_only, &[run(&drilled, &wait)]).is_ok());
        assert_eq!(emit(&cycle_only, &[run(&reamed, &wait)]), refused);
    }
}

#[test]
fn a_cycle_or_a_wait_that_reads_back_as_another_is_caught() {
    let machine = cycled(upright());
    let path = two_holes(&machine, None);
    let wait = [Dwell {
        step: 1,
        seconds: 0.25,
    }];
    let runs = [run(&path, &wait)];
    let text = emit(&machine, &runs).expect("written");
    let stands = stands(&machine, &runs);
    assert_eq!(check(&machine, &runs, &text, &stands), None);
    let changed = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}: {text}");
        text.replacen(from, to, 1)
    };
    // A hole another depth, a wait another length, and a wait where the
    // path has none.
    let shallow = changed("Z-10.000 R5.000 P250", "Z-9.000 R5.000 P250");
    assert!(matches!(
        check(&machine, &runs, &shallow, &stands),
        Some(Differs::Pose { step: 1, .. })
    ));
    let longer = changed(" P250 ", " P300 ");
    assert_eq!(
        check(&machine, &runs, &longer, &stands),
        Some(Differs::Dwell { step: 1 })
    );
    let twice = changed("G98 G81 ", "G98 G82 ").replacen("R5.000 F", "R5.000 P250 F", 1);
    assert_eq!(
        check(&machine, &runs, &twice, &stands),
        Some(Differs::Dwell { step: 4 })
    );
    // A cycle that is not ended, one that comes down from where the tool
    // is not, an end with nothing to end and a wait after nothing do not
    // read.
    let fault = |text: &str| read(&machine, text).expect_err("not read").fault;
    assert_eq!(fault(&changed("G80\n", "")), Fault::Cycle);
    assert_eq!(fault(&changed("R5.000", "R6.000")), Fault::Cycle);
    assert_eq!(fault(&changed("G80\n", "G80\nG80\n")), Fault::Cycle);
    assert_eq!(
        fault(&changed("G80\n", "G80\nG04 P1.000\nG04 P1.000\n")),
        Fault::Cycle
    );
    let first = text
        .lines()
        .position(|l| l.starts_with("G00 "))
        .expect("a move");
    let mut lines: Vec<&str> = text.lines().collect();
    lines.insert(first, "G04 P1.000");
    assert_eq!(fault(&lines.join("\n")), Fault::Cycle);
}

#[test]
fn lines_no_cycle_can_be_written_with_and_told_apart_by_are_refused() {
    let sound = cycled(upright());
    let with = |change: &dyn Fn(&mut Machine)| {
        let mut machine = sound.clone();
        change(&mut machine);
        machine.check()
    };
    let cycle = |line: &str| Err(MachineError::Cycle(line.to_string()));
    // A blank missing, one it has no place for, a brace that is no
    // blank, and a line that begins with a blank.
    for line in [
        "G81 {hole} Z{bottom} R{clear}",
        "G81 {hole} Z{bottom} R{clear} P{seconds} F{feed}",
        "G81 {hole} Z{bottom} R{clear} F{feed} Q{peck}",
        "G81 {hole} Z{bottom} R{clear} F{feed} {tool}",
        "{hole} Z{bottom} R{clear} F{feed}",
        "G01 {hole} Z{bottom} R{clear} F{feed}",
    ] {
        let said = with(&|m| m.words.cycles.as_mut().expect("cycles").drill = Some(line.into()));
        assert_eq!(said, cycle(line));
    }
    let unwaited = "G82 {hole} Z{bottom} R{clear} F{feed}";
    let said = with(&|m| m.words.cycles.as_mut().expect("cycles").dwell = Some(unwaited.into()));
    assert_eq!(said, cycle(unwaited));
    // Two lines that begin alike, and an end that is a move or nothing.
    let said = with(&|m| {
        let cycles = m.words.cycles.as_mut().expect("cycles");
        cycles.tap = cycles.drill.clone();
    });
    assert_eq!(said, cycle("G98 G81 "));
    for end in ["", "G00", "G8{feed}"] {
        let said = with(&|m| m.words.cycles.as_mut().expect("cycles").cancel = Some(end.into()));
        assert_eq!(said, cycle(end));
    }
    // A wait holds how long once, after something.
    for line in [
        "G04",
        "{seconds}",
        "G04 P{seconds} {milliseconds}",
        "G04 F{feed}",
    ] {
        let said = with(&|m| m.words.dwell = Some(line.to_string()));
        assert_eq!(said, Err(MachineError::Dwell));
    }
    // Cycles go down one slide along the spindle.
    let mut slanted = sound.clone();
    slanted.spindle = V3::new(0.6, 0.0, 0.8);
    assert_eq!(slanted.check(), Err(MachineError::CycleSlide));
}

#[test]
fn a_cycle_is_written_in_the_programs_unit_and_its_wait_in_seconds() {
    let mut machine = cycled(upright());
    machine.words.start[1] = "{units}".to_string();
    let writes = |unit: Unit, word: &str, decimals: usize| Writes {
        unit,
        word: word.to_string(),
        decimals,
        speed_decimals: None,
        feed_decimals: None,
    };
    machine.words.writes = vec![writes(Unit::Mm, "G21", 3), writes(Unit::Inch, "G20", 4)];
    machine.check().expect("sound");
    let path = two_holes(&machine, None);
    let wait = [Dwell {
        step: 1,
        seconds: 0.25,
    }];
    let runs = [run(&path, &wait)];
    let (text, _) = emit_lines_in(&machine, &runs, Unit::Inch).expect("written");
    // 10 mm deep from 5 over, at 100 mm a minute, a quarter of a second.
    let hole = text.lines().find(|line| line.starts_with("G98 G82 "));
    let said = "G98 G82 X0.7874 Y1.1811 Z-0.3937 R0.1969 P250 F3.9370";
    assert_eq!(hole.map(|line| line.trim_end()), Some(said), "{text}");
    // Read, it is the path in millimetres and the wait in seconds.
    let section = &read(&machine, &text).expect("read")[0];
    assert_eq!(section.moves.len(), path.steps.len());
    for (m, step) in section.moves.iter().zip(&path.steps) {
        let pose = machine.pose(&m.values, SITS);
        assert!((pose.tip - step.pose.tip).length() < 3e-3);
    }
    assert_eq!(section.moves[1].dwell, Some(0.25));
    assert!(section.moves[1]
        .feed
        .is_some_and(|feed| (feed - 100.0).abs() < 2e-3));
}
