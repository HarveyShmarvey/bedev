//! Programs for a machine whose joint that turns has a brake.

use super::*;
use crate::tests::{tilting, SITS};
use crate::Restate;
use crate::{Brake, Unit, Writes};
use bedev_path::{Contact, SetupId, Step};

/// The tilting mill, with a brake on its table.
fn braked() -> Machine {
    let mut machine = tilting();
    machine.words.brakes = vec![Brake {
        joint: "A".to_string(),
        clamp: vec!["M10".to_string()],
        release: vec!["M11".to_string()],
    }];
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
fn the_brake_lets_go_for_a_turn_and_holds_for_every_cut() {
    let machine = braked();
    let (a, b) = (tilted(&machine, -30.0), tilted(&machine, 0.0));
    let runs = [run(&a), run(&a), run(&b)];
    let text = emit(&machine, &runs).expect("written");
    // Where the program begins, where the table is is not known.
    assert!(
        text.contains("G43 H7\nM11\nG00 A-30.000\nM10\nG00 X-5.000 Y1.000\n"),
        "{text}"
    );
    // A path at the angle the table stands at is cut as it is held.
    assert!(
        text.contains("G43 H7\nG00 A-30.000\nG00 X-5.000 Y1.000\n"),
        "{text}"
    );
    assert!(
        text.contains("G43 H7\nM11\nG00 A0.000\nM10\nG00 X-5.000 Y1.000\n"),
        "{text}"
    );
    assert_eq!(text.matches("M11\n").count(), 2);
    assert_eq!(text.matches("M10\n").count(), 2);
    // Read back, every move is made with the table held.
    let sections = read(&machine, &text).expect("read");
    assert_eq!(sections.len(), 3);
    for m in sections.iter().flat_map(|s| &s.moves) {
        assert_eq!(
            m.held,
            [Held::Unsaid, Held::Unsaid, Held::Unsaid, Held::Clamped]
        );
    }
    // Without its lines it is the program of a machine with no brake,
    // whose moves say nothing of one.
    let plain = emit(&tilting(), &runs).expect("written");
    assert_eq!(text.replace("M11\n", "").replace("M10\n", ""), plain);
    for m in read(&tilting(), &plain)
        .expect("read")
        .iter()
        .flat_map(|s| &s.moves)
    {
        assert_eq!(m.held, [Held::Unsaid; 4]);
    }
}

#[test]
fn the_brake_lets_go_before_the_turn_that_ends_the_program_and_only_then() {
    let mut machine = braked();
    machine.words.end_at = vec![("A".to_string(), 0.0)];
    let turned = tilted(&machine, -30.0);
    let text = emit(&machine, &[run(&turned)]).expect("written");
    assert!(
        text.ends_with("G53 G00 Z0\nM11\nG00 A0.000\nM30\n%\n"),
        "{text}"
    );
    assert!(read(&machine, &text).is_ok());
    let level = tilted(&machine, 0.0);
    let text = emit(&machine, &[run(&level)]).expect("written");
    assert!(text.ends_with("G53 G00 Z0\nG00 A0.000\nM30\n%\n"), "{text}");
    assert!(read(&machine, &text).is_ok());
}

#[test]
fn a_move_made_with_the_brake_not_as_its_path_needs_is_caught() {
    let machine = braked();
    let path = tilted(&machine, -30.0);
    let text = emit(&machine, &[run(&path)]).expect("written");
    let found = |text: &str| {
        let sections = read(&machine, text).expect("read");
        differs(&machine, &run(&path), &sections[0], &[1; 4])
    };
    assert_eq!(found(&text), None);
    // Never clamped.
    assert_eq!(
        found(&text.replacen("M10\n", "", 1)),
        Some(Differs::Brake { step: 0 })
    );
    // Let go before a cut.
    assert_eq!(
        found(&text.replacen("G01 X65.000", "M11\nG01 X65.000", 1)),
        Some(Differs::Brake { step: 2 })
    );
    // Lines of a brake the machine does not state are not its program.
    assert!(read(&tilting(), &text).is_err());
}

#[test]
fn a_path_that_turns_its_table_is_cut_with_the_brake_let_go() {
    let held = Held::Clamped;
    assert_eq!(held.for_path(false), Some(Held::Released));
    assert_eq!(Held::Released.for_path(false), None);
    assert_eq!(Held::Unsaid.for_path(true), Some(Held::Clamped));
    assert_eq!(held.for_path(true), None);
    // A turn lets go of a brake that may hold, and only a turn does.
    assert_eq!(held.before(true), Some(Held::Released));
    assert_eq!(Held::Unsaid.before(true), Some(Held::Released));
    assert_eq!(Held::Released.before(true), None);
    assert_eq!(held.before(false), None);
}

#[test]
fn a_braked_program_in_inches_reads_back() {
    let mut machine = braked();
    machine.words.start[1] = "{units}".to_string();
    let writes = |unit, word: &str, decimals| Writes {
        unit,
        word: word.to_string(),
        decimals,
        speed_decimals: Some(0),
        feed_decimals: None,
    };
    machine.words.writes = vec![writes(Unit::Mm, "G21", 3), writes(Unit::Inch, "G20", 4)];
    let path = tilted(&machine, -30.0);
    let (text, _) = emit_lines_in(&machine, &[run(&path)], Unit::Inch).expect("written");
    assert!(text.contains("\nM11\nG00 A-30.0000\nM10\n"), "{text}");
    assert!(text.contains("\nM03 S3000\n"), "{text}");
    let sections = read(&machine, &text).expect("read");
    assert!(sections[0].moves.iter().all(|m| m.held[3] == Held::Clamped));
}

#[test]
fn a_brake_that_could_not_be_written_or_read_back_is_refused() {
    let with = |change: fn(&mut Brake)| {
        let mut machine = braked();
        change(&mut machine.words.brakes[0]);
        machine.check()
    };
    let line = |l: &str| Err(MachineError::BrakeLine(l.to_string()));
    assert_eq!(with(|_| {}), Ok(()));
    assert_eq!(
        with(|b| b.joint = "X".to_string()),
        Err(MachineError::Brake("X".to_string()))
    );
    assert_eq!(
        with(|b| b.joint = "B".to_string()),
        Err(MachineError::Brake("B".to_string()))
    );
    assert_eq!(
        with(|b| b.clamp.clear()),
        Err(MachineError::Brake("A".to_string()))
    );
    assert_eq!(
        with(|b| b.release.clear()),
        Err(MachineError::Brake("A".to_string()))
    );
    assert_eq!(with(|b| b.release = vec!["M10".to_string()]), line("M10"));
    // The first line of what stops a tool, of what readies one, of the
    // coolant and of the end.
    assert_eq!(with(|b| b.clamp = vec!["M09".to_string()]), line("M09"));
    assert_eq!(
        with(|b| b.clamp = vec!["M06 T{tool}".to_string()]),
        line("M06 T{tool}")
    );
    assert_eq!(with(|b| b.release = vec!["M08".to_string()]), line("M08"));
    assert_eq!(with(|b| b.release = vec!["M30".to_string()]), line("M30"));
    // A brake is stated once for a joint.
    let mut twice = braked();
    let again = twice.words.brakes[0].clone();
    twice.words.brakes.push(Brake {
        clamp: vec!["M12".to_string()],
        release: vec!["M13".to_string()],
        ..again
    });
    assert_eq!(twice.check(), Err(MachineError::Brake("A".to_string())));
    // A line that follows another of the brake's may be anything else.
    assert_eq!(
        with(|b| b.release = vec!["M11".to_string(), "M09".to_string()]),
        Ok(())
    );
    assert_eq!(
        with(|b| b.clamp = vec!["G00 A0".to_string()]),
        Err(MachineError::LineMoves("G00 A0".to_string()))
    );
    assert_eq!(
        with(|b| b.clamp = vec!["M10 {tool}".to_string()]),
        Err(MachineError::Blank("M10 {tool}".to_string()))
    );
}

#[test]
fn a_path_that_does_not_let_go_of_the_brake_says_it_takes_it_as_it_was_left() {
    let machine = braked();
    let (a, b) = (tilted(&machine, -30.0), tilted(&machine, 0.0));
    let runs = [run(&a), run(&a), run(&b)];
    let emitted = emit_reached_in(&machine, &runs, Unit::Mm).expect("written");
    let lines: Vec<&str> = emitted.text.lines().collect();
    let taken: Vec<&[String]> = emitted.left_out.iter().map(|l| &l.brakes[..]).collect();
    assert_eq!(taken, [&[][..], &["A".to_string()][..], &[][..]]);
    for (wrote, left) in emitted.lines.iter().zip(&emitted.left_out) {
        // A path that leaves nothing out lets go before it turns.
        let own = &lines[wrote.first - 1..wrote.last];
        assert_eq!(own.contains(&"M11"), left.nothing());
    }
}
