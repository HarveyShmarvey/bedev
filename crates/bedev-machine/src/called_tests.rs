//! Cycles that are a line of their own, made where the tool stands or
//! after every move, the cycle that pecks, and a tap told its pitch.

use bedev_path::{Contact, Dwell, Motion, Path, SetupId, Step, ToolId};

use crate::program::{check, stands};
use crate::tests::{lying, tilting, upright, SITS};
use crate::Restate;
use crate::{emit, emit_lines, read, Cycles, Differs, Fault, Machine, MachineError, Run};

/// A machine whose cycles are each called by name on a line of their
/// own, with the feed on a line before, and made where the tool stands
/// or, `modal`, after every move until the call is ended.
fn called(mut machine: Machine, modal: bool) -> Machine {
    let line = |text: &str| Some(text.to_string());
    machine.words.dwell = line("G4 F{seconds}");
    machine.words.cycles = Some(Cycles {
        drill: line("CYCLE81({clear},{clear},0,{bottom})"),
        dwell: line("CYCLE82({clear},{clear},0,{bottom},,{seconds})"),
        tap: line("CYCLE84({clear},{clear},0,{bottom},,0,3,,{pitch},0,{speed},{speed})"),
        peck: line("CYCLE83({clear},{top},{lift},{bottom},,{first},,{peck},0,0,1,1,,,,0,{back})"),
        cancel: modal.then(|| "MCALL".to_string()),
        feed: line("F{feed}"),
        modal: modal.then(|| "MCALL {cycle}".to_string()),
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

/// Two holes 15 deep from 5 over them, each fed in at `feed` and come
/// out of at `out`, or without cutting.
fn two_holes(machine: &Machine, feed: f64, out: Option<f64>) -> Path {
    let hole = |x: f64| {
        [
            ([x, 30.0, 5.0], None),
            ([x, 30.0, -10.0], Some(feed)),
            ([x, 30.0, 5.0], out),
        ]
    };
    through(machine, &[hole(20.0), hole(40.0)].concat())
}

/// One hole at `x` drilled from 5 over it in bites that end at `ends`,
/// the drill out to 5 after each and back down to `back` above where it
/// left off.
fn pecked(x: f64, ends: &[f64], back: f64) -> Vec<([f64; 3], Option<f64>)> {
    let mut rows = vec![([x, 30.0, 5.0], None)];
    for (bite, end) in ends.iter().enumerate() {
        rows.push(([x, 30.0, *end], Some(100.0)));
        rows.push(([x, 30.0, 5.0], None));
        if bite + 1 < ends.len() {
            rows.push(([x, 30.0, end + back], None));
        }
    }
    rows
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

/// The lines of a program between the first that is `from` and the first
/// after it that is `to`, both with them.
fn between<'a>(text: &'a str, from: &str, to: &str) -> Vec<&'a str> {
    let lines: Vec<&str> = text.lines().collect();
    let first = lines.iter().position(|l| *l == from).expect("the first");
    let count = lines[first..]
        .iter()
        .position(|l| *l == to)
        .expect("the last");
    lines[first..=first + count].to_vec()
}

/// What a program of a machine with cycles reads back as is what the
/// same paths read back as written move by move for the machine with
/// none.
fn reads_as_moves(plain: &Machine, machine: &Machine, runs: &[Run], text: &str) {
    let mut long = plain.clone();
    long.words.dwell = machine.words.dwell.clone();
    let by_moves = emit(&long, runs).expect("written");
    let (cycle, moves) = (read(machine, text), read(&long, &by_moves));
    let (cycle, moves) = (cycle.expect("read"), moves.expect("read"));
    assert_eq!(cycle.len(), moves.len());
    for (cycle, moves) in cycle.iter().zip(&moves) {
        assert_eq!(cycle.moves.len(), moves.moves.len(), "{text}\n{by_moves}");
        for (c, m) in cycle.moves.iter().zip(&moves.moves) {
            assert_eq!((c.feed, c.dwell), (m.feed, m.dwell), "{text}\n{by_moves}");
            let near = c.values.iter().zip(&m.values);
            assert!(near.clone().all(|(a, b)| (a - b).abs() < 6e-4), "{text}");
        }
    }
}

#[test]
fn a_cycle_that_says_no_hole_is_a_line_of_its_own_after_the_move_to_the_hole() {
    for plain in machines() {
        let machine = called(plain.clone(), false);
        let path = two_holes(&machine, 100.0, None);
        let waits = [1, 4].map(|step| Dwell { step, seconds: 1.5 });
        for dwells in [&[][..], &waits[..]] {
            let runs = [run(&path, dwells)];
            let (text, wrote) = emit_lines(&machine, &runs).expect("written");
            let call = if dwells.is_empty() {
                "CYCLE81(5.000,5.000,0,-10.000)"
            } else {
                "CYCLE82(5.000,5.000,0,-10.000,,1.500)"
            };
            // The feed once, before the first, each hole its own call,
            // the move to the second hole between them, and no line that
            // ends a cycle.
            let lines = between(&text, "F100.000", call);
            assert_eq!(lines.len(), 2, "{text}");
            let calls: Vec<usize> = text
                .lines()
                .enumerate()
                .filter(|(_, line)| *line == call)
                .map(|(at, _)| at + 1)
                .collect();
            assert_eq!(calls.len(), 2, "{text}");
            assert_eq!(calls[1], calls[0] + 2);
            let across = text.lines().nth(calls[0]).expect("a line");
            assert!(across.starts_with("G00 "), "{text}");
            assert_eq!(text.lines().filter(|l| l.starts_with("F")).count(), 1);
            assert!(!text.lines().any(|l| l.starts_with("G01")), "{text}");
            // The cut and the way out are the call's steps, and the way
            // across the move's.
            let steps = &wrote[0].steps;
            let moved = calls[0] + 1;
            assert_eq!(steps[1..], [calls[0], calls[0], moved, calls[1], calls[1]]);
            assert_eq!(
                check(&machine, &runs, &text, &stands(&machine, &runs)),
                None
            );
            reads_as_moves(&plain, &machine, &runs, &text);
        }
    }
}

#[test]
fn a_cycle_made_after_every_move_is_called_once_and_ended_after_its_last_hole() {
    for plain in machines() {
        let machine = called(plain.clone(), true);
        let path = two_holes(&machine, 100.0, None);
        let runs = [run(&path, &[])];
        let (text, wrote) = emit_lines(&machine, &runs).expect("written");
        // The feed, the call, a move to each hole and the end.
        let lines = between(&text, "F100.000", "MCALL");
        assert_eq!(lines.len(), 5, "{text}");
        assert_eq!(lines[1], "MCALL CYCLE81(5.000,5.000,0,-10.000)");
        assert!(lines[2..4].iter().all(|l| l.starts_with("G00 ")), "{text}");
        assert!(!text.lines().any(|l| l.starts_with("G01")), "{text}");
        // Every step of a hole is the line of the move to it.
        let steps = &wrote[0].steps;
        assert_eq!(steps[0..3], [steps[0]; 3]);
        assert_eq!(steps[3..6], [steps[0] + 1; 3]);
        assert_eq!(
            check(&machine, &runs, &text, &stands(&machine, &runs)),
            None
        );
        reads_as_moves(&plain, &machine, &runs, &text);
        // A move the cycle is not made after ends the call: one to a
        // place between the holes.
        let mut rows = pecked(20.0, &[-10.0], 0.5);
        rows.push(([30.0, 30.0, 8.0], None));
        rows.extend(pecked(40.0, &[-10.0], 0.5));
        let lifted = through(&machine, &rows);
        let runs = [run(&lifted, &[])];
        let text = emit(&machine, &runs).expect("written");
        let ended = text.lines().filter(|l| *l == "MCALL").count();
        let fed = text.lines().filter(|l| *l == "F100.000").count();
        assert_eq!((ended, fed), (2, 2), "{text}");
        reads_as_moves(&plain, &machine, &runs, &text);
        // Read, a call that is not ended, a cut under one and a hole
        // the tool does not stand over are refused.
        let fault = |text: &str| read(&machine, text).expect_err("not read").fault;
        let text = emit(&machine, &[run(&path, &[])]).expect("written");
        assert_eq!(fault(&text.replacen("MCALL\n", "", 1)), Fault::Cycle);
        let cut = text
            .replacen("G00 X40", "G01 X40", 1)
            .replacen("G00 U40", "G01 U40", 1);
        assert_eq!(fault(&cut), Fault::Cycle);
        assert_eq!(fault(&text.replacen("F100.000\n", "", 1)), Fault::NoFeed);
    }
}

#[test]
fn a_drill_that_pecks_is_one_line_of_the_cycle_that_pecks() {
    for modal in [false, true] {
        for plain in machines() {
            let machine = called(plain.clone(), modal);
            // 13 deep under a top at nothing in four bites, and 10 deep
            // in three, whose depth no number shows whole.
            let third = 10.0 / 3.0;
            let mut rows = pecked(20.0, &[-3.25, -6.5, -9.75, -13.0], 0.5);
            rows.extend(pecked(40.0, &[-third, -2.0 * third, -10.0], 0.5));
            let path = through(&machine, &rows);
            let runs = [run(&path, &[])];
            let text = emit(&machine, &runs).expect("written");
            let calls: Vec<&str> = text
                .lines()
                .filter_map(|l| l.strip_prefix("MCALL ").or(Some(l)))
                .filter(|l| l.starts_with("CYCLE83("))
                .collect();
            let said = [
                "CYCLE83(5.000,0.000,5.000,-13.000,,-3.250,,3.250,0,0,1,1,,,,0,0.500)",
                "CYCLE83(5.000,0.000,5.000,-10.000,,-3.333,,3.334,0,0,1,1,,,,0,0.500)",
            ];
            assert_eq!(calls, said, "{text}");
            assert!(!text.lines().any(|l| l.starts_with("G01")), "{text}");
            assert_eq!(
                check(&machine, &runs, &text, &stands(&machine, &runs)),
                None
            );
            reads_as_moves(&plain, &machine, &runs, &text);
            // A machine that states no cycle that pecks, bites that are
            // not evenly deep and a way back that is not one length are
            // written move by move.
            let mut unpecked = machine.clone();
            unpecked.words.cycles.as_mut().expect("cycles").peck = None;
            let by_moves = emit(&unpecked, &runs).expect("written");
            assert!(!by_moves.contains("CYCLE"), "{by_moves}");
            let uneven = through(&machine, &pecked(20.0, &[-3.0, -7.0, -13.0], 0.5));
            let mut rows = pecked(20.0, &[-4.0, -8.0, -12.0], 0.5);
            rows[6].0[2] = -7.0;
            for path in [uneven, through(&machine, &rows)] {
                let text = emit(&machine, &[run(&path, &[])]).expect("written");
                assert!(!text.contains("CYCLE"), "{text}");
                assert_eq!(text.lines().filter(|l| l.starts_with("G01")).count(), 3);
            }
        }
    }
}

#[test]
fn a_pecked_hole_that_reads_back_as_another_is_caught() {
    let machine = called(upright(), false);
    let path = through(&machine, &pecked(20.0, &[-3.25, -6.5, -9.75, -13.0], 0.5));
    let runs = [run(&path, &[])];
    let text = emit(&machine, &runs).expect("written");
    let stands = stands(&machine, &runs);
    let changed = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}: {text}");
        text.replacen(from, to, 1)
    };
    // A way back another length, a first bite another depth, and a peck
    // that makes the bites another number.
    assert!(matches!(
        check(&machine, &runs, &changed(",0.500)", ",0.700)"), &stands),
        Some(Differs::Pose { step: 3, .. })
    ));
    let first = changed(
        "0.000,5.000,-13.000,,-3.250",
        "-0.250,5.250,-13.000,,-3.500",
    );
    assert!(matches!(
        check(&machine, &runs, &first, &stands),
        Some(Differs::Pose { step: 1, .. })
    ));
    let fewer = changed(
        "0.000,5.000,-13.000,,-3.250,,3.250",
        "1.750,3.250,-13.000,,-3.250,,5.000",
    );
    assert!(matches!(
        check(&machine, &runs, &fewer, &stands),
        Some(Differs::Steps { .. })
    ));
    // A plane more than a peck above the first bite's end, or that the
    // tool does not come down from as far above as is said, is no line
    // of the cycle.
    let fault = read(&machine, &changed("5.000,0.000,5.000", "5.000,0.000,4.000"));
    assert!(matches!(
        fault.map_err(|e| e.fault),
        Err(Fault::Expected(_))
    ));
    let fault = read(&machine, &changed("5.000,0.000,5.000", "5.000,1.000,4.000"));
    assert!(matches!(
        fault.map_err(|e| e.fault),
        Err(Fault::Expected(_))
    ));
    assert_eq!(
        check(&machine, &runs, &changed("F100.000", "F120.000"), &stands),
        Some(Differs::Feed { step: 1 })
    );
}

#[test]
fn a_tap_is_told_its_pitch_and_the_spindles_speed() {
    for modal in [false, true] {
        for plain in machines() {
            let machine = called(plain.clone(), modal);
            // 0.8 for each of 500 turns a minute.
            let path = two_holes(&machine, 400.0, Some(400.0));
            let tapped = Run {
                pitch: Some(0.8),
                ..run(&path, &[])
            };
            let text = emit(&machine, &[tapped]).expect("written");
            let call = "CYCLE84(5.000,5.000,0,-10.000,,0,3,,0.800,0,500.000,500.000)";
            let calls = text.lines().filter(|l| l.ends_with(call)).count();
            assert_eq!(calls, if modal { 1 } else { 2 }, "{text}");
            // No feed is said: the pitch and the speed are the feed.
            assert!(!text.lines().any(|l| l.starts_with("F")), "{text}");
            let section = &read(&machine, &text).expect("read")[0];
            let feeds: Vec<Option<f64>> = section.moves.iter().map(|m| m.feed).collect();
            let fed = Some(400.0);
            assert_eq!(feeds, [None, fed, fed, None, fed, fed]);
            // A speed that is not the one the tool was readied with is
            // not read.
            let other = text.replace(",500.000,500.000)", ",600.000,600.000)");
            let fault = read(&machine, &other).expect_err("not read").fault;
            assert_eq!(fault, Fault::Filled("speed"));
        }
    }
}

#[test]
fn lines_of_cycles_called_by_name_that_cannot_be_told_apart_are_refused() {
    let with = |modal: bool, change: &dyn Fn(&mut Cycles)| {
        let mut machine = called(upright(), modal);
        change(machine.words.cycles.as_mut().expect("cycles"));
        machine.check()
    };
    let cycle = |line: &str| Err(MachineError::Cycle(line.to_string()));
    assert_eq!(with(false, &|_| {}), Ok(()));
    // A cycle with no feed of its own and no line that says one.
    assert_eq!(
        with(false, &|c| c.feed = None),
        cycle("CYCLE81({clear},{clear},0,{bottom})")
    );
    // A cycle that pecks and does not say its first bite, and a cycle
    // that holds what is another's.
    let short = "CYCLE83({clear},{bottom},{peck},{back})";
    assert_eq!(
        with(false, &|c| c.peck = Some(short.to_string())),
        cycle(short)
    );
    let pitched = "CYCLE81({clear},{bottom},{pitch})";
    assert_eq!(
        with(false, &|c| c.drill = Some(pitched.to_string())),
        cycle(pitched)
    );
    // A cycle that says where its hole is goes on until it is ended,
    // and cannot be made after every move.
    let placed = "CYCLE81({hole},{clear},{bottom})";
    assert_eq!(
        with(false, &|c| c.drill = Some(placed.to_string())),
        cycle(placed)
    );
    assert_eq!(
        with(true, &|c| c.drill = Some(placed.to_string())),
        cycle(placed)
    );
    assert_eq!(with(true, &|c| c.cancel = None), cycle("MCALL {cycle}"));
    // The line that calls holds the cycle's line once, after something
    // no other line begins with, and the feed's line the feed.
    for modal in ["{cycle}", "MCALL", "CYCLE8{cycle}", "MCALL {cycle} {cycle}"] {
        assert_eq!(
            with(true, &|c| c.modal = Some(modal.to_string())),
            cycle(modal)
        );
    }
    for feed in ["F", "G01 F{feed}", "F{feed} S{speed}"] {
        assert_eq!(
            with(false, &|c| c.feed = Some(feed.to_string())),
            cycle(feed)
        );
    }
}
