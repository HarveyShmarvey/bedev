//! Programs whose paths are in more than one setup.

use bedev_math::P3;
use bedev_path::{Contact, Motion, Path, SetupId, Step, ToolId};

use crate::tests::upright;
use crate::Restate;
use crate::{emit, emit_lines, read, Differs, EmitError, Machine, MachineError, Run};

/// The upright mill with a line that stops its program for the part to
/// be moved.
fn stopping() -> Machine {
    let mut machine = upright();
    machine.words.setup_change = vec!["M00".to_string(), "(move the part)".to_string()];
    machine
}

/// Down, a cut along the first slide from `from` and up, in a setup.
fn path(setup: u32, from: f64) -> Path {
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
        tool: ToolId(7),
        steps: vec![
            step(from, 5.0, None),
            step(from, -0.5, Some(300.0)),
            step(from + 60.0, -0.5, Some(800.0)),
            step(from + 60.0, 5.0, None),
        ],
    }
}

fn run(path: &Path) -> Run<'_> {
    Run {
        path,
        speed: 3000.0,
        coolant: false,
        offset: path.setup.0 as usize,
        origin: P3::ORIGIN,
        cutting: Some(0.0),
        gauge: None,
        restate: Restate::Line,
        dwells: &[],
        pitch: None,
        wear: &[],
    }
}

#[test]
fn the_program_stops_where_the_setup_changes_and_nowhere_else() {
    let machine = stopping();
    let (a, b) = (path(0, 0.0), path(1, 0.0));
    let runs = [run(&a), run(&a), run(&b), run(&a)];
    let (text, wrote) = emit_lines(&machine, &runs).expect("written");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.iter().filter(|l| **l == "M00").count(), 2);
    // The lines that stop it stand between two paths' lines and are
    // neither's. Between two paths of one setup, the line that ends the
    // stop and begins the ready is written once, and is both's.
    assert_eq!(wrote[1].first, wrote[0].last);
    assert_eq!(wrote[2].first, wrote[1].last + 3);
    assert_eq!(wrote[3].first, wrote[2].last + 3);
    assert_eq!(
        lines[wrote[1].last..wrote[2].first - 1],
        ["M00", "(move the part)"]
    );
    assert_eq!(wrote[3].last, lines.len() - machine.words.end.len());
    let sections = read(&machine, &text).expect("read");
    let moved: Vec<bool> = sections.iter().map(|s| s.moved).collect();
    assert_eq!(moved, [false, false, true, true]);
    // Paths of one setup are written as they are on a machine that
    // cannot stop.
    let same = [run(&a), run(&a)];
    assert_eq!(emit(&machine, &same), emit(&upright(), &same));
}

#[test]
fn a_change_of_setup_is_refused_on_a_machine_with_no_lines_to_stop_for_it() {
    let (a, b) = (path(0, 0.0), path(1, 0.0));
    assert_eq!(
        emit(&upright(), &[run(&a), run(&a), run(&b)]).err(),
        Some(EmitError::SetupChange { path: 2 })
    );
}

#[test]
fn a_stop_that_is_not_where_the_setup_changes_is_caught() {
    let machine = stopping();
    let (a, b) = (path(0, 0.0), path(1, 0.0));
    let text = emit(&machine, &[run(&a), run(&b)]).expect("written");
    // The same lines read as two paths of one setup differ by the stop.
    let sections = read(&machine, &text).expect("read");
    assert!(sections[1].moved);
    let unstopped = text.replace("M00\n(move the part)\nG53 G00 Z0\n", "");
    assert!(!read(&machine, &unstopped).expect("read")[1].moved);
    // Half a stop is no line of the program.
    let half = text.replace("(move the part)\n", "");
    assert!(read(&machine, &half).is_err());
    assert_eq!(
        format!(
            "{}",
            EmitError::ReadBack {
                path: 1,
                differs: Differs::Moved
            }
        ),
        "path 1 reads back differently: the stop for the part to be moved is not where the setup changes"
    );
}

#[test]
fn each_setups_travel_is_held_against_the_joints_on_its_own() {
    // Two setups whose values lie 450 apart along a slide that travels
    // 500, each within it.
    let machine = stopping();
    let (a, b) = (path(0, 0.0), path(1, 450.0));
    assert!(emit(&machine, &[run(&a), run(&b)]).is_ok());
    let far = path(0, 450.0);
    match emit(&machine, &[run(&a), run(&far)]).err() {
        Some(EmitError::Travel {
            word, needs, has, ..
        }) => {
            assert_eq!((word.as_str(), needs, has), ("X", 510.0, 500.0))
        }
        other => panic!("{other:?}"),
    }
    // A setup come back to is the same setup.
    match emit(&machine, &[run(&a), run(&b), run(&far)]).err() {
        Some(EmitError::Travel { word, .. }) => assert_eq!(word, "X"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_stop_that_could_be_read_as_another_line_is_refused() {
    let mut machine = stopping();
    machine.words.setup_change = vec!["M30".to_string()];
    assert_eq!(
        machine.check(),
        Err(MachineError::SetupChange("M30".to_string()))
    );
}
