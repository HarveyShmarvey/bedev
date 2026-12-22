//! Programs whose paths leave out what the path before them said.

use bedev_math::P3;
use bedev_path::{Contact, Motion, Path, SetupId, Step, ToolId};

use crate::program::read_plain;
use crate::tests::upright;
use crate::{emit, read, Fault, Machine, Once, Run};

const TOOL: Once = Once {
    tool: true,
    offset: false,
};
const OFFSET: Once = Once {
    tool: false,
    offset: true,
};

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

fn run(path: &Path, once: Once) -> Run<'_> {
    Run {
        path,
        speed: 3000.0,
        coolant: true,
        offset: 0,
        origin: P3::ORIGIN,
        cutting: Some(0.0),
        gauge: None,
        once,
        dwells: &[],
        pitch: None,
        wear: &[],
    }
}

/// The same runs, each saying this once.
fn saying<'a>(runs: &[Run<'a>], once: Once) -> Vec<Run<'a>> {
    runs.iter().map(|run| Run { once, ..*run }).collect()
}

/// The lines of the program that says everything again that the program
/// of the same runs saying this once does not have, having checked that
/// it has every other line, in their order.
fn left_out(machine: &Machine, runs: &[Run], once: Once) -> Vec<String> {
    let whole = emit(machine, &saying(runs, Once::default())).expect("written whole");
    let less = emit(machine, &saying(runs, once)).expect("written");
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
    let runs = [run(&a, Once::ALL), run(&a, Once::ALL), run(&a, Once::ALL)];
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
    assert_eq!(
        left_out(&machine, &runs, Once::ALL),
        ["M06 T7", "G54", "G43 H7", "M06 T7", "G54", "G43 H7"]
    );
}

#[test]
fn only_what_a_path_says_once_is_left_out() {
    let machine = upright();
    let a = path(0, 7);
    let runs = [run(&a, Once::ALL), run(&a, Once::ALL)];
    assert_eq!(left_out(&machine, &runs, TOOL), ["M06 T7", "G43 H7"]);
    assert_eq!(left_out(&machine, &runs, OFFSET), ["G54"]);
    assert!(left_out(&machine, &runs, Once::default()).is_empty());
    // Each path leaves out by what it says itself.
    let mixed = [run(&a, Once::ALL), run(&a, OFFSET), run(&a, TOOL)];
    let text = emit(&machine, &mixed).expect("written");
    assert_eq!((count(&text, "M06 T7"), count(&text, "G54")), (2, 2));
}

#[test]
fn what_differs_from_the_path_before_is_written() {
    let machine = upright();
    let (a, b) = (path(0, 7), path(0, 8));
    // Another tool is readied whole, and the first again after it.
    let tools = [run(&a, Once::ALL), run(&b, Once::ALL), run(&a, Once::ALL)];
    assert_eq!(left_out(&machine, &tools, Once::ALL), ["G54", "G54"]);
    // Another work offset is written, with the same tool.
    let offsets = [
        run(&a, Once::ALL),
        Run {
            offset: 1,
            ..run(&a, Once::ALL)
        },
    ];
    assert_eq!(
        left_out(&machine, &offsets, Once::ALL),
        ["M06 T7", "G43 H7"]
    );
    let sections = read(&machine, &emit(&machine, &offsets).expect("written")).expect("read");
    assert_eq!((sections[0].offset, sections[1].offset), (0, 1));
    // Another speed is written, with the same tool.
    let speeds = [
        run(&a, Once::ALL),
        Run {
            speed: 4500.0,
            ..run(&a, Once::ALL)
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
        run(&a, Once::ALL),
        Run {
            coolant: false,
            ..run(&a, Once::ALL)
        },
    ];
    let text = emit(&machine, &dry).expect("written");
    assert_eq!((count(&text, "M08"), count(&text, "M09")), (1, 2));
}

#[test]
fn a_line_with_a_blank_that_is_not_said_once_is_written() {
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
    let runs = [run(&a, Once::ALL), run(&a, Once::ALL)];
    assert_eq!(left_out(&machine, &runs, Once::ALL), ["M06 T7", "G54"]);
}

#[test]
fn nothing_is_left_out_after_the_part_is_moved() {
    let machine = stopping();
    let (a, b) = (path(0, 7), path(1, 7));
    let runs = [run(&a, Once::ALL), run(&b, Once::ALL), run(&b, Once::ALL)];
    assert_eq!(
        left_out(&machine, &runs, Once::ALL),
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
    let same = [run(&a, Once::ALL), run(&a, Once::ALL)];
    let text = emit(&machine, &same).expect("written");
    let fault = |text: &str, once: Once| read_plain(&machine, text, &|_| once).map_err(|e| e.fault);
    assert!(fault(&text, Once::ALL).is_ok());
    // Read as a program that says everything again, or the tool again,
    // it lacks a line.
    for once in [Once::default(), OFFSET] {
        assert_eq!(
            fault(&text, once).err(),
            Some(Fault::Expected("M06 T{tool}".to_string()))
        );
    }
    assert_eq!(fault(&text, TOOL).err(), Some(Fault::Filled("offset")));
    // One line of a tool change left out where the tool differs is not
    // read as the tool before.
    let whole = emit(&machine, &[run(&a, Once::ALL), run(&b, Once::ALL)]).expect("written");
    assert_eq!(count(&whole, "M06 T8"), 1);
    let half = whole.replace("M06 T8\n", "");
    assert_eq!(
        read(&machine, &half).map_err(|e| e.fault).err(),
        Some(Fault::Filled("tool"))
    );
    // The first path's lines are all there, whatever it says once.
    let headless = text.replacen("M06 T7\n", "", 1);
    assert!(read(&machine, &headless).is_err());
}

#[test]
fn a_program_says_what_each_path_leaves_out_and_it_is_what_its_lines_lack() {
    let machine = upright();
    let (a, b) = (path(0, 7), path(0, 8));
    let runs = [
        run(&a, Once::ALL),
        run(&a, Once::ALL),
        run(&b, TOOL),
        run(&b, Once::default()),
        run(&b, OFFSET),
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
