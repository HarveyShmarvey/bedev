//! Programs that end with a joint that turns at a value the machine
//! states.

use bedev_path::{Contact, Motion, Path, SetupId, Step, ToolId};

use crate::tests::{tilting, upright, SITS};
use crate::Restate;
use crate::{emit, emit_lines, read, Machine, MachineError, Run};

/// The tilting mill, whose programs end with its table at 0.
fn ending() -> Machine {
    let mut machine = tilting();
    machine.words.end_at = vec![("A".to_string(), 0.0)];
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

fn run(path: &Path) -> Run<'_> {
    Run {
        path,
        speed: 3000.0,
        coolant: false,
        offset: 0,
        origin: SITS,
        cutting: Some(0.0),
        gauge: None,
        restate: Restate::Line,
        dwells: &[],
        pitch: None,
        wear: &[],
    }
}

#[test]
fn a_program_ends_with_the_table_where_the_machine_says_once_the_tool_is_clear() {
    let machine = ending();
    let path = tilted(&machine, 90.0);
    let (text, wrote) = emit_lines(&machine, &[run(&path), run(&path)]).expect("written");
    assert!(
        text.ends_with(
            "G00 X65.000 Y1.000 Z5.000 A90.000\nM09\nM05\nG53 G00 Z0\nG00 A0.000\nM30\n%\n"
        ),
        "{text}"
    );
    // It is the machine's own line and no path's.
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[wrote[1].last - 1], "G53 G00 Z0");
    assert_eq!(lines[wrote[1].last], "G00 A0.000");
    assert_eq!(text.matches("G00 A0.000").count(), 1);
    // Read back, it is two paths, and the program is the same as one
    // that states no end but for that line.
    let sections = read(&machine, &text).expect("read");
    assert_eq!(sections.len(), 2);
    let plain = emit(&tilting(), &[run(&path), run(&path)]).expect("written");
    assert_eq!(plain, text.replace("G00 A0.000\n", ""));
    // A program that ends without it, or with the table elsewhere, is
    // not what was written.
    let fault = |text: &str| read(&machine, text).err().map(|e| e.fault);
    assert!(fault(&plain).is_some());
    assert!(fault(&text.replace("G00 A0.000\n", "G00 A1.000\n")).is_some());
    assert!(read(&tilting(), &text).is_err());
}

#[test]
fn a_table_already_where_the_program_ends_is_still_told_so() {
    let machine = ending();
    let path = tilted(&machine, 0.0);
    let text = emit(&machine, &[run(&path)]).expect("written");
    assert!(text.ends_with("G53 G00 Z0\nG00 A0.000\nM30\n%\n"), "{text}");
}

#[test]
fn only_a_joint_that_turns_may_end_at_a_value_within_its_limits() {
    let with = |end_at: &[(&str, f64)]| {
        let mut machine = tilting();
        machine.words.end_at = end_at.iter().map(|(w, v)| (w.to_string(), *v)).collect();
        machine.check()
    };
    let refused = |word: &str| Err(MachineError::EndAt(word.to_string()));
    assert_eq!(with(&[("A", 0.0)]), Ok(()));
    assert_eq!(with(&[("A", -120.0)]), Ok(()));
    assert_eq!(with(&[("A", 120.5)]), refused("A"));
    assert_eq!(with(&[("A", f64::NAN)]), refused("A"));
    assert_eq!(with(&[("X", 0.0)]), refused("X"));
    assert_eq!(with(&[("B", 0.0)]), refused("B"));
    assert_eq!(with(&[("A", 0.0), ("A", 10.0)]), refused("A"));
    let mut flat = upright();
    flat.words.end_at = vec![("Z".to_string(), 0.0)];
    assert_eq!(flat.check(), refused("Z"));
}
