//! Programs that say something of themselves in comments.

use bedev_math::P3;
use bedev_path::{Contact, Motion, Path, SetupId, Step, ToolId};

use crate::tests::upright;
use crate::Restate;
use crate::{
    emit_reached_in, emit_said_in, read, read_lines, Comment, Emitted, Fault, Machine, MachineError,
};
use crate::{Run, Says, Unit, Writes};

/// A comment in round brackets, of any length, that holds anything.
fn brackets() -> Comment {
    Comment {
        opens: "(".to_string(),
        closes: ")".to_string(),
        longest: None,
        capitals: false,
        marks: None,
    }
}

/// The upright mill, writing comments this way, with a line that stops
/// its program for the part to be moved.
fn commenting(comment: Comment) -> Machine {
    let mut machine = upright();
    machine.words.setup_change = vec!["M00".to_string()];
    machine.words.comment = Some(comment);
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

fn run(path: &Path) -> Run<'_> {
    Run {
        path,
        speed: 3000.0,
        coolant: true,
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

fn texts(said: &[&str]) -> Vec<String> {
    said.iter().map(|s| s.to_string()).collect()
}

fn said(machine: &Machine, runs: &[Run], first: &[&str], paths: &[&str]) -> Emitted {
    let (first, paths) = (texts(first), texts(paths));
    let says = Says {
        first: &first,
        paths: &paths,
    };
    emit_said_in(machine, runs, Unit::Mm, &says).expect("written")
}

/// A program without the lines that are comments.
fn bare(machine: &Machine, text: &str) -> String {
    let comment = machine.words.comment.as_ref().expect("a comment");
    text.lines()
        .filter(|line| !comment.is(line))
        .map(|line| format!("{line}\n"))
        .collect()
}

#[test]
fn comments_add_lines_and_change_no_other() {
    let machine = commenting(brackets());
    let (a, b, c) = (path(0, 7), path(0, 8), path(1, 8));
    // Paths that share the lines between them, and one after the part
    // is moved, some saying what the path before said once.
    let runs = [
        run(&a),
        Run {
            restate: Restate::Never,
            ..run(&a)
        },
        run(&b),
        run(&c),
    ];
    let plain = emit_reached_in(&machine, &runs, Unit::Mm).expect("written");
    let with = said(
        &machine,
        &runs,
        &["made by hand", "two tools"],
        &["first", "", "third", "fourth"],
    );
    assert_eq!(bare(&machine, &with.text), plain.text);
    assert_eq!(with.reached, plain.reached);
    // Read, it is the same program: comments are left out.
    assert_eq!(read(&machine, &with.text), read(&machine, &plain.text));
    let lines: Vec<&str> = with.text.lines().collect();
    // What is said first follows the lines every program begins with.
    let start = machine.words.start.len();
    assert_eq!(lines[start..start + 2], ["(made by hand)", "(two tools)"]);
    // Each path's comment is among its own lines, before any line that
    // readies its tool but those it shares with the path before, and a
    // path that says nothing has none.
    let at = |text: &str| 1 + lines.iter().position(|l| *l == text).expect(text);
    for (path, text) in [(0, "(first)"), (2, "(third)"), (3, "(fourth)")] {
        let wrote = &with.lines[path];
        let comment = at(text);
        assert!(wrote.first <= comment && comment <= wrote.last, "{text}");
        assert!(
            path == 0 || comment > with.lines[path - 1].last,
            "{text} is the path before's"
        );
        assert!(comment < at_after(&lines, comment, "M03 S3000.000"));
    }
    assert_eq!(lines.iter().filter(|l| l.starts_with('(')).count(), 5);
    // Every step is still on the line that was written for it.
    for (wrote, bare) in with.lines.iter().zip(&plain.lines) {
        assert_eq!(wrote.steps.len(), bare.steps.len());
        for (with_at, plain_at) in wrote.steps.iter().zip(&bare.steps) {
            let plain_line = plain.text.lines().nth(plain_at - 1);
            assert_eq!(Some(lines[with_at - 1]), plain_line);
        }
    }
}

/// The first line at or after a place, from one, that is this text.
fn at_after(lines: &[&str], from: usize, text: &str) -> usize {
    from + lines[from - 1..]
        .iter()
        .position(|l| *l == text)
        .expect(text)
}

#[test]
fn a_machine_that_states_no_comment_writes_none() {
    let mut machine = commenting(brackets());
    machine.words.comment = None;
    let a = path(0, 7);
    let runs = [run(&a), run(&a)];
    let plain = emit_reached_in(&machine, &runs, Unit::Mm).expect("written");
    let with = said(&machine, &runs, &["made by hand"], &["first", "second"]);
    assert_eq!(with, plain);
}

#[test]
fn the_same_is_said_in_the_same_bytes() {
    let machine = commenting(brackets());
    let a = path(0, 7);
    let once = said(&machine, &[run(&a)], &["made by hand"], &["first"]);
    let again = said(&machine, &[run(&a)], &["made by hand"], &["first"]);
    assert_eq!(once, again);
}

#[test]
fn a_program_in_either_unit_holds_its_comments_and_reads_back() {
    let mut machine = commenting(brackets());
    machine.words.start = vec!["%".to_string(), "{units}".to_string()];
    let writes = |unit: Unit, word: &str| Writes {
        unit,
        word: word.to_string(),
        decimals: 4,
        speed_decimals: None,
        feed_decimals: None,
    };
    machine.words.writes = vec![writes(Unit::Mm, "G21"), writes(Unit::Inch, "G20")];
    let a = path(0, 7);
    for unit in Unit::ALL {
        let first = texts(&["made by hand"]);
        let says = Says {
            first: &first,
            paths: &[],
        };
        let with = emit_said_in(&machine, &[run(&a)], unit, &says).expect("written");
        let plain = emit_reached_in(&machine, &[run(&a)], unit).expect("written");
        assert_eq!(bare(&machine, &with.text), plain.text);
        assert_eq!(with.text.lines().nth(2), Some("(made by hand)"));
        assert_eq!(read(&machine, &with.text), read(&machine, &plain.text));
    }
}

#[test]
fn what_a_comment_cannot_hold_is_changed_by_rule_and_never_left_out() {
    // Capitals only: a letter is written as its capital.
    let capitals = Comment {
        capitals: true,
        ..brackets()
    };
    assert_eq!(capitals.lines("Top, 2 runs"), ["(TOP, 2 RUNS)"]);
    assert_eq!(brackets().lines("Top, 2 runs"), ["(Top, 2 runs)"]);
    // The comment's own brackets, and what is not printed or not of
    // ASCII, are each a space.
    assert_eq!(brackets().lines("a(b)c"), ["(a b c)"]);
    assert_eq!(brackets().lines("caf\u{e9}\tbar"), ["(caf  bar)"]);
    // Only the marks the machine lists are held, with letters, digits
    // and the space.
    let marked = Comment {
        marks: Some("._".to_string()),
        ..brackets()
    };
    assert_eq!(
        marked.lines("pocket_boss.part 1A2B, dia=8"),
        ["(pocket_boss.part 1A2B  dia 8)"]
    );
    // A mark the comment begins or ends with is never held, listed or
    // not, but a space or a letter it begins with is.
    let own = Comment {
        opens: "; N ".to_string(),
        closes: String::new(),
        marks: Some(";.".to_string()),
        ..brackets()
    };
    assert_eq!(own.lines("No. 1; N2"), ["; N No. 1  N2"]);
}

#[test]
fn a_comment_too_long_for_a_line_goes_on_in_the_next() {
    let short = Comment {
        longest: Some(12),
        ..brackets()
    };
    let text = "T1 Endmill dia=8 gauge_len=120 holder=A_very_long_holder";
    let lines = short.lines(text);
    assert_eq!(
        lines,
        [
            "(T1 Endmill)",
            "(dia=8)",
            "(gauge_len=)",
            "(120)",
            "(holder=A_v)",
            "(ery_long_h)",
            "(older)",
        ]
    );
    assert!(lines.iter().all(|line| line.chars().count() <= 12));
    assert!(lines.iter().all(|line| short.is(line)));
    // Nothing but the spaces it was broken at is gone.
    let inside: String = lines.iter().map(|l| &l[1..l.len() - 1]).collect();
    assert_eq!(inside.replace(' ', ""), text.replace(' ', ""));
    // What fits is one line, to the last character.
    assert_eq!(short.lines("0123456789"), ["(0123456789)"]);
    assert_eq!(short.lines("0123456789A"), ["(0123456789)", "(A)"]);
    assert_eq!(short.lines(""), ["()"]);
    // In a program, each line of one is a line of its own.
    let machine = commenting(short);
    let a = path(0, 7);
    let with = said(&machine, &[run(&a)], &[text], &["a run with a long name"]);
    let plain = emit_reached_in(&machine, &[run(&a)], Unit::Mm).expect("written");
    assert_eq!(bare(&machine, &with.text), plain.text);
    assert_eq!(with.text.lines().count(), plain.text.lines().count() + 10);
}

#[test]
fn a_comment_that_cannot_be_written_or_told_apart_is_refused() {
    let refused = |comment: Comment| commenting(comment).check().err();
    for (opens, closes) in [("", ")"), (" ", ""), ("({", ")"), ("(", "}"), ("(\n", ")")] {
        let unsound = Comment {
            opens: opens.to_string(),
            closes: closes.to_string(),
            ..brackets()
        };
        assert_eq!(refused(unsound), Some(MachineError::Comment), "{opens:?}");
    }
    let room = |longest: usize| Comment {
        longest: Some(longest),
        ..brackets()
    };
    assert_eq!(refused(room(2)), Some(MachineError::Comment));
    assert_eq!(refused(room(3)), None);
    // A line the program must hold may not be written as a comment is,
    // since a comment is left out when the program is read.
    let mut machine = commenting(brackets());
    machine.words.ready[1] = "(TOOL {tool})".to_string();
    assert_eq!(
        machine.check(),
        Err(MachineError::CommentLine("(TOOL {tool})".to_string()))
    );
    machine.words.ready[1] = "M06 T{tool} (TOOL)".to_string();
    assert_eq!(machine.check(), Ok(()));
}

#[test]
fn a_line_at_fault_is_named_by_its_place_among_them_all() {
    let machine = commenting(brackets());
    let a = path(0, 7);
    let with = said(&machine, &[run(&a)], &["one", "two"], &["first"]);
    let lines: Vec<&str> = with.text.lines().collect();
    let at = lines.iter().position(|l| *l == "M05").expect("a stop");
    let broken = with.text.replacen("\nM05\n", "\nM04\n", 1);
    let error = read(&machine, &broken).expect_err("not what is written");
    assert_eq!(error.line, at + 1);
    assert_eq!(error.fault, Fault::Expected("M05".to_string()));
    // A program that ends early is at fault after its last line, a
    // comment or not.
    let held = machine.words.start.len() + 2;
    let cut: String = lines[..held].iter().map(|l| format!("{l}\n")).collect();
    let error = read(&machine, &cut).expect_err("ends early");
    assert_eq!(error.line, held + 1);
    assert_eq!(error.fault, Fault::Ends("G53 G00 Z0".to_string()));
}

#[test]
fn a_program_read_says_where_each_section_and_each_move_stands() {
    let machine = commenting(brackets());
    let (a, b) = (path(0, 7), path(1, 8));
    let with = said(
        &machine,
        &[run(&a), run(&b)],
        &["by hand"],
        &["first", "second"],
    );
    let (sections, stand) = read_lines(&machine, &with.text).expect("read");
    assert_eq!(Ok(sections.clone()), read(&machine, &with.text));
    assert_eq!(stand.len(), sections.len());
    let lines: Vec<&str> = with.text.lines().collect();
    let comment = machine.words.comment.as_ref().expect("a comment");
    let mut after = 0;
    for (section, stands) in sections.iter().zip(&stand) {
        // A section's lines follow the one before's, and none is a
        // comment at either end.
        assert!(after < stands.first && stands.first < stands.last);
        assert!(!comment.is(lines[stands.first - 1]));
        assert!(!comment.is(lines[stands.last - 1]));
        assert_eq!(lines[stands.last - 1], machine.words.stop.last().unwrap());
        // Each move has its own line here, in order, within the section.
        assert_eq!(stands.moves.len(), section.moves.len());
        assert!(stands.moves.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(stands
            .moves
            .iter()
            .all(|at| stands.first < *at && *at < stands.last));
        after = stands.last;
    }
    // The first section's last move is the line that lifts the tool.
    let lift = stand[0].moves[3];
    assert!(lines[lift - 1].contains("Z5"), "{}", lines[lift - 1]);
    // What says a section stands before the lines that ready its tool:
    // after the line that stops the program for the part to be moved.
    assert_eq!(comment.says(lines[stand[0].first - 2]), Some("first"));
    assert_eq!(lines[stand[1].first - 1], "M00");
    assert_eq!(comment.says(lines[stand[1].first]), Some("second"));
    assert_eq!(comment.says(lines[stand[0].first - 1]), None);
}
