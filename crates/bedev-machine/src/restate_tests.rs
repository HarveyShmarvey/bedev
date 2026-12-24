//! Where a program says again what is in force, and what it leaves out
//! between.

use bedev_math::P3;
use bedev_path::{Contact, Dwell, Motion, Path, SetupId, Step, ToolId};

use crate::program::read_plain;
use crate::tests::upright;
use crate::Restate::{Line, Never, Tool};
use crate::{emit, emit_lines, read, Fault, Machine, Restate, Run};

/// The upright mill with a line that stops its program for the part to
/// be moved.
fn stopping() -> Machine {
    let mut machine = upright();
    machine.words.setup_change = vec!["M00".to_string()];
    machine
}

/// Down, a cut along the first slide and up, with a tool in a setup.
fn path(setup: u32, tool: u32) -> Path {
    let step = |x: f64, z: f64, feed: Option<f64>| Step {
        pose: upright().pose(&[x, 1.0, z], P3::ORIGIN),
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
        tool: ToolId(tool),
        steps: vec![
            step(0.0, 5.0, None),
            step(0.0, -0.5, Some(300.0)),
            step(60.0, -0.5, Some(800.0)),
            step(60.0, 5.0, None),
        ],
    }
}

fn run(path: &Path, restate: Restate) -> Run<'_> {
    Run {
        path,
        speed: 3000.0,
        coolant: true,
        offset: 0,
        origin: P3::ORIGIN,
        cutting: Some(0.0),
        gauge: None,
        restate,
        dwells: &[],
        pitch: None,
        wear: &[],
    }
}

/// The same runs, each saying again what is in force at this.
fn saying<'a>(runs: &[Run<'a>], restate: Restate) -> Vec<Run<'a>> {
    runs.iter().map(|run| Run { restate, ..*run }).collect()
}

/// The lines of the program that says everything again at each run that
/// the program of the same runs saying it again at this does not have,
/// having checked that it has every other line, in their order.
fn left_out(machine: &Machine, runs: &[Run], restate: Restate) -> Vec<String> {
    let whole = emit(machine, &saying(runs, Restate::Run)).expect("written whole");
    let less = emit(machine, &saying(runs, restate)).expect("written");
    let mut kept = less.lines().peekable();
    let mut out = Vec::new();
    for line in whole.lines() {
        if kept.peek() == Some(&line) {
            kept.next();
        } else {
            out.push(line.to_string());
        }
    }
    assert_eq!(kept.next(), None, "a line the whole program has not");
    // Both say the same of every path: its tool, its work offset, its
    // spindle and coolant, and every move.
    assert_eq!(read(machine, &less), read(machine, &whole));
    out
}

fn count(text: &str, line: &str) -> usize {
    text.lines().filter(|l| *l == line).count()
}

#[test]
fn a_tool_readied_as_the_path_before_had_it_is_changed_once() {
    let machine = upright();
    let a = path(0, 7);
    let runs = [run(&a, Tool), run(&a, Tool), run(&a, Tool)];
    let text = emit(&machine, &runs).expect("written");
    assert_eq!(count(&text, "M06 T7"), 1);
    assert_eq!(count(&text, "G43 H7"), 1);
    assert_eq!(count(&text, "G54"), 1);
    // The spindle and the coolant are stopped after every path, so they
    // are started for every path, and the tool is taken clear between.
    for (line, times) in [
        ("M03 S3000.000", 3),
        ("M08", 3),
        ("M09", 3),
        ("M05", 3),
        ("G53 G00 Z0", 4),
    ] {
        assert_eq!(count(&text, line), times, "{line}");
    }
    let twice = ["M06 T7", "G54", "G43 H7", "M06 T7", "G54", "G43 H7"];
    assert_eq!(left_out(&machine, &runs, Tool), twice);
    assert_eq!(left_out(&machine, &runs, Never), twice);
    // Said again at every run, or at every line, nothing is left out.
    assert!(left_out(&machine, &runs, Restate::Run).is_empty());
    assert!(emit(&machine, &saying(&runs, Line))
        .expect("written")
        .contains("M06 T7\nG54\nM03 S3000.000\nG43 H7\nM08\nG00 X0.000 Y1.000\n"));
    // Each path leaves out by what it says itself.
    let mixed = [run(&a, Tool), run(&a, Restate::Run), run(&a, Never)];
    let text = emit(&machine, &mixed).expect("written");
    assert_eq!((count(&text, "M06 T7"), count(&text, "G54")), (2, 2));
}

#[test]
fn what_differs_from_the_path_before_is_written() {
    let machine = upright();
    let (a, b) = (path(0, 7), path(0, 8));
    // Another tool is readied whole, and the first again after it: where
    // the tool changes everything is said again, the work offset too,
    // unless it is said again nowhere.
    let tools = [run(&a, Tool), run(&b, Tool), run(&a, Tool)];
    assert!(left_out(&machine, &tools, Tool).is_empty());
    assert_eq!(left_out(&machine, &tools, Never), ["G54", "G54"]);
    // Another work offset is written, with the same tool.
    let offsets = [
        run(&a, Tool),
        Run {
            offset: 1,
            ..run(&a, Tool)
        },
    ];
    for restate in [Tool, Never] {
        assert_eq!(left_out(&machine, &offsets, restate), ["M06 T7", "G43 H7"]);
    }
    let sections = read(&machine, &emit(&machine, &offsets).expect("written")).expect("read");
    assert_eq!((sections[0].offset, sections[1].offset), (0, 1));
    // Another speed is written, with the same tool.
    let speeds = [
        run(&a, Never),
        Run {
            speed: 4500.0,
            ..run(&a, Never)
        },
    ];
    let text = emit(&machine, &speeds).expect("written");
    assert_eq!(count(&text, "M06 T7"), 1);
    assert_eq!(count(&text, "M03 S3000.000"), 1);
    assert_eq!(count(&text, "M03 S4500.000"), 1);
    let sections = read(&machine, &text).expect("read");
    assert_eq!((sections[0].speed, sections[1].speed), (3000.0, 4500.0));
    // Coolant that a path does without is not turned on for it.
    let dry = [
        run(&a, Never),
        Run {
            coolant: false,
            ..run(&a, Never)
        },
    ];
    let text = emit(&machine, &dry).expect("written");
    assert_eq!((count(&text, "M08"), count(&text, "M09")), (1, 2));
}

#[test]
fn a_line_with_a_blank_that_may_not_be_left_out_is_written() {
    // A line that holds the speed beside the tool is written for every
    // path, and so is one with no blank.
    let mut machine = upright();
    machine.words.ready = [
        "G53 G00 Z0",
        "M06 T{tool}",
        "{offset}",
        "G43 H{tool} S{speed}",
        "M03",
    ]
    .map(str::to_string)
    .to_vec();
    let a = path(0, 7);
    let runs = [run(&a, Never), run(&a, Never)];
    assert_eq!(left_out(&machine, &runs, Never), ["M06 T7", "G54"]);
}

#[test]
fn nothing_is_left_out_after_the_part_is_moved() {
    let machine = stopping();
    let (a, b) = (path(0, 7), path(1, 7));
    let runs = [run(&a, Never), run(&b, Never), run(&b, Never)];
    assert_eq!(
        left_out(&machine, &runs, Never),
        ["M06 T7", "G54", "G43 H7"]
    );
    let text = emit(&machine, &runs).expect("written");
    let after: Vec<&str> = text.lines().skip_while(|l| *l != "M00").take(6).collect();
    assert_eq!(
        after,
        [
            "M00",
            "G53 G00 Z0",
            "M06 T7",
            "G54",
            "M03 S3000.000",
            "G43 H7"
        ]
    );
}

#[test]
fn a_line_missing_where_it_may_not_be_left_out_does_not_read() {
    let machine = upright();
    let (a, b) = (path(0, 7), path(0, 8));
    let same = [run(&a, Tool), run(&a, Tool)];
    let text = emit(&machine, &same).expect("written");
    let fault =
        |text: &str, leaves: bool| read_plain(&machine, text, &|_| leaves).map_err(|e| e.fault);
    assert!(fault(&text, true).is_ok());
    // Read as a program that says everything again at each run, it
    // lacks a line.
    assert_eq!(
        fault(&text, false).err(),
        Some(Fault::Expected("M06 T{tool}".to_string()))
    );
    // One line of a tool change left out where the tool differs is not
    // read as the tool before.
    let whole = emit(&machine, &[run(&a, Never), run(&b, Never)]).expect("written");
    assert_eq!(count(&whole, "M06 T8"), 1);
    let half = whole.replace("M06 T8\n", "");
    assert_eq!(
        read(&machine, &half).map_err(|e| e.fault).err(),
        Some(Fault::Filled("tool"))
    );
    // The first path's lines are all there, wherever it says them again.
    let headless = text.replacen("M06 T7\n", "", 1);
    assert!(read(&machine, &headless).is_err());
}

#[test]
fn a_program_says_what_each_path_leaves_out_and_it_is_what_its_lines_lack() {
    let machine = upright();
    let (a, b) = (path(0, 7), path(0, 8));
    let runs = [
        run(&a, Tool),
        run(&a, Tool),
        run(&b, Tool),
        run(&b, Restate::Run),
        run(&a, Never),
    ];
    let emitted = crate::emit_reached_in(&machine, &runs, crate::Unit::Mm).expect("written");
    let left: Vec<Vec<&str>> = emitted
        .left_out
        .iter()
        .map(|left| left.ready.iter().map(String::as_str).collect())
        .collect();
    let none: Vec<&str> = Vec::new();
    assert_eq!(
        left,
        [
            none.clone(),
            vec!["M06 T7", "G54", "G43 H7"],
            none.clone(),
            none,
            vec!["G54"]
        ]
    );
    let lines: Vec<&str> = emitted.text.lines().collect();
    for ((run, wrote), left) in runs.iter().zip(&emitted.lines).zip(&emitted.left_out) {
        // No joint has a brake and no line is fed in inverse time.
        assert_eq!(left.nothing(), left.ready.is_empty());
        let own = &lines[wrote.first - 1..wrote.last];
        let tool = run.path.tool.0;
        for line in [
            format!("M06 T{tool}"),
            "G54".to_string(),
            format!("G43 H{tool}"),
        ] {
            let written = own.contains(&line.as_str());
            assert_eq!(written, !left.ready.contains(&line), "{line}");
        }
        assert!(own.contains(&"M03 S3000.000"));
    }
}

/// The lines the steps of each path were written as, in the steps' order.
fn step_lines(machine: &Machine, runs: &[Run]) -> Vec<Vec<String>> {
    let (text, wrote) = emit_lines(machine, runs).expect("written");
    let lines: Vec<&str> = text.lines().collect();
    let of = |at: &usize| lines[at - 1].to_string();
    wrote
        .iter()
        .map(|path| path.steps.iter().map(of).collect())
        .collect()
}

#[test]
fn between_two_moves_only_what_changes_is_said_unless_every_line_says_all() {
    let machine = upright();
    let a = path(0, 7);
    let whole = [
        "G00 X0.000 Y1.000 Z5.000",
        "G01 X0.000 Y1.000 Z-0.500 F300.000",
        "G01 X60.000 Y1.000 Z-0.500 F800.000",
        "G00 X60.000 Y1.000 Z5.000",
    ];
    assert_eq!(step_lines(&machine, &[run(&a, Line)]), [whole]);
    // The first move of a path is whole, wherever the path says things
    // again: the lines before it are the machine's own. After it a word
    // is said where it is another, a joint where its number is, and the
    // feed where it is.
    let changes = [
        "G00 X0.000 Y1.000 Z5.000",
        "G01 Z-0.500 F300.000",
        "X60.000 F800.000",
        "G00 Z5.000",
    ];
    for restate in [Restate::Run, Tool, Never] {
        let runs = [run(&a, restate), run(&a, restate)];
        assert_eq!(step_lines(&machine, &runs), [changes, changes]);
        // It reads back as the program that says all at every line does.
        let (less, all) = (emit(&machine, &runs), emit(&machine, &saying(&runs, Line)));
        let (less, all) = (less.expect("written"), all.expect("written"));
        assert_eq!(read(&machine, &less), read(&machine, &all));
    }
}

#[test]
fn a_feed_is_said_at_every_line_only_where_every_line_says_all() {
    let machine = upright();
    let mut long = path(0, 7);
    let (cut, lift) = (long.steps[2], long.steps[3]);
    long.steps.truncate(3);
    for x in [70.0, 80.0] {
        let mut on = cut;
        on.pose = upright().pose(&[x, 1.0, -0.5], P3::ORIGIN);
        long.steps.push(on);
    }
    long.steps.push(lift);
    assert_eq!(
        step_lines(&machine, &[run(&long, Line)])[0][2..5],
        [
            "G01 X60.000 Y1.000 Z-0.500 F800.000",
            "G01 X70.000 Y1.000 Z-0.500 F800.000",
            "G01 X80.000 Y1.000 Z-0.500 F800.000"
        ]
    );
    assert_eq!(
        step_lines(&machine, &[run(&long, Restate::Run)])[0][2..5],
        ["X60.000 F800.000", "X70.000", "X80.000"]
    );
}

#[test]
fn a_move_after_a_line_that_is_no_move_is_said_whole() {
    let mut machine = upright();
    machine.words.dwell = Some("G04 P{seconds}".to_string());
    let mut waits = path(0, 7);
    let mut on = waits.steps[2];
    on.pose = upright().pose(&[70.0, 1.0, -0.5], P3::ORIGIN);
    waits.steps.insert(3, on);
    let wait = [Dwell {
        step: 2,
        seconds: 1.5,
    }];
    let waiting = Run {
        dwells: &wait,
        ..run(&waits, Restate::Run)
    };
    let (text, _) = emit_lines(&machine, &[waiting]).expect("written");
    // What the wait leaves in force is not known, so the cut after it
    // says its word, every joint and its feed, though none is another.
    let at = text.find("X60.000 F800.000\n").expect("the cut before");
    let after: Vec<&str> = text[at..].lines().take(4).collect();
    assert_eq!(after[0], "X60.000 F800.000");
    assert!(after[1].starts_with("G04 P"), "{text}");
    assert_eq!(after[2], "G01 X70.000 Y1.000 Z-0.500 F800.000");
    assert_eq!(after[3], "G00 X60.000 Z5.000");
}

#[test]
fn a_move_that_changes_no_number_says_every_joint() {
    let machine = upright();
    let mut stays = path(0, 7);
    let again = stays.steps[2];
    stays.steps.insert(3, again);
    let lines = step_lines(&machine, &[run(&stays, Restate::Run)]);
    assert_eq!(
        lines[0][2..4],
        ["X60.000 F800.000", "X60.000 Y1.000 Z-0.500"]
    );
    let text = emit(&machine, &[run(&stays, Restate::Run)]).expect("written");
    assert_eq!(read(&machine, &text).expect("read")[0].moves.len(), 5);
}

#[test]
fn a_move_with_no_word_of_its_own_is_not_read_after_a_line_that_is_no_move() {
    let mut machine = upright();
    machine.words.dwell = Some("G04 P{seconds}".to_string());
    let a = path(0, 7);
    let text = emit(&machine, &[run(&a, Restate::Run)]).expect("written");
    assert!(read(&machine, &text).is_ok());
    // A wait put before the move that lacks its word leaves it without
    // one.
    let broken = text.replacen("X60.000 F800.000\n", "G04 P1.500\nX60.000 F800.000\n", 1);
    assert_ne!(broken, text);
    assert!(read(&machine, &broken).is_err());
}
