//! One program compared with another, run by run.

use super::*;
use crate::{compare, CompareError, Compared, How, Which};
use bedev_machine::{Comment, Fault};

/// Three pockets cut from the top, each a run.
const THREE: &str = "\
units mm
machine \"mill.machine\"
stock Box(w=100, l=40, h=20, x=0, y=0, z=0)
tool T5 Endmill(dia=6.0)
tool T6 Endmill(dia=6.0)
setup Top(offset=G54, sits=0 0 0)
frame Upper(origin=0 0 -5, normal=0 0 1, u=1 0 0)
curve A Loop(frame=Upper
    10 10
    30 10
    30 30
    10 30
)
curve B Loop(frame=Upper
    40 10
    60 10
    60 30
    40 30
)
curve C Loop(frame=Upper
    70 10
    90 10
    90 30
    70 30
)
surface Pit Region(loop=A)
surface Pan Region(loop=B)
surface Pot Region(loop=C)
run Pocket(setup=Top, tool=T5, floor=Pit, stepover=3.0, direction=climb, entry=plunge,
           stepdown=5, feed=800, plunge=300, lift=5, spindle=3000, coolant=off)
run Pocket(setup=Top, tool=T5, floor=Pan, stepover=3.0, direction=climb, entry=plunge,
           stepdown=5, feed=800, plunge=300, lift=5, spindle=3000, coolant=off)
run Pocket(setup=Top, tool=T5, floor=Pot, stepover=3.0, direction=climb, entry=plunge,
           stepdown=5, feed=800, plunge=300, lift=5, spindle=3000, coolant=off)
";

/// The mill, writing comments in round brackets.
fn commenting() -> Machine {
    let mut mill = mill();
    mill.words.comment = Some(Comment {
        opens: "(".to_string(),
        closes: ")".to_string(),
        longest: None,
        capitals: false,
        marks: None,
    });
    mill.fingerprint = Some(0x0123_4567_89ab_cdef);
    mill
}

/// The one program of a text for the mill.
fn program(text: &str) -> String {
    let project = Project::read(text).expect("read").from_file("plate.part");
    let planned = project.plan().expect("planned");
    let mut programs = project.programs(&commenting(), &planned).expect("written");
    assert_eq!(programs.len(), 1);
    programs.remove(0).text
}

/// The text of the run that cuts a floor, to its end.
fn run_of(floor: &str) -> String {
    let at = THREE.find(&format!("floor={floor},")).expect("a run");
    let from = THREE[..at].rfind("run Pocket").expect("its start");
    let to = THREE[at..]
        .find("run Pocket")
        .map_or(THREE.len(), |n| at + n);
    THREE[from..to].to_string()
}

fn compared(old: &str, new: &str) -> Compared {
    compare(&commenting(), old, new).expect("compared")
}

/// How each run of a comparison came out, by what it cuts.
fn hows(compared: &Compared) -> Vec<(String, &How, bool)> {
    let cut = |said: &str| said.split(' ').nth(1).expect("what it cuts").to_string();
    let runs = compared.runs.iter();
    runs.map(|r| (cut(&r.said), &r.how, r.moved)).collect()
}

#[test]
fn a_program_compared_with_itself_is_the_same() {
    let text = program(THREE);
    let same = compared(&text, &text);
    assert!(same.identical && same.same() && !same.comments);
    assert_eq!(same.header, (vec![], vec![]));
    assert_eq!(same.own, None);
    assert_eq!(same.runs.len(), 3);
    for (i, run) in same.runs.iter().enumerate() {
        assert_eq!(run.how, How::Same);
        assert!(!run.moved);
        assert_eq!(run.old, run.new);
        let place = run.new.as_ref().expect("a place");
        assert_eq!((place.number, place.place), (i + 1, i + 1));
        assert!(place.cutting.is_some_and(|minutes| minutes > 0.0));
    }
    assert_eq!(
        same.lines(),
        [
            "the programs are the same, byte for byte",
            "run 1 Pocket Pit T5: the same",
            "run 2 Pocket Pan T5: the same",
            "run 3 Pocket Pot T5: the same",
        ]
    );
}

#[test]
fn the_cutting_of_the_runs_read_back_is_the_cutting_the_program_is_timed_with() {
    let project = Project::read(THREE).expect("read").from_file("plate.part");
    let planned = project.plan().expect("planned");
    let programs = project.programs(&commenting(), &planned).expect("written");
    let same = compared(&programs[0].text, &programs[0].text);
    for (run, time) in same.runs.iter().zip(&programs[0].times) {
        let read = run.new.as_ref().and_then(|p| p.cutting).expect("known");
        // The lines are written to three decimals, and the time is of
        // the values before they are rounded.
        assert!(
            (read - time.cutting).abs() < 1e-3,
            "{read} {}",
            time.cutting
        );
    }
}

#[test]
fn a_run_whose_feed_is_edited_is_changed_in_its_feeds_only() {
    let slower = THREE
        .replacen("feed=800", "feed=640", 2)
        .replacen("feed=640", "feed=800", 1);
    let (old, new) = (program(THREE), program(&slower));
    let differs = compared(&old, &new);
    assert!(!differs.same() && !differs.identical);
    let hows = hows(&differs);
    assert_eq!(hows[0], ("Pit".to_string(), &How::Same, false));
    assert_eq!(hows[2], ("Pot".to_string(), &How::Same, false));
    let How::Changed(changed) = hows[1].1 else {
        panic!("the second run is changed: {:?}", hows[1]);
    };
    let feeds = changed.feeds.as_ref().expect("feeds");
    assert_eq!((feeds.old, feeds.new), (800.0, 640.0));
    assert!(feeds.moves > 0);
    // The lines named are the first of each program that say the feed.
    let (old_lines, new_lines): (Vec<&str>, Vec<&str>) =
        (old.lines().collect(), new.lines().collect());
    assert!(old_lines[feeds.old_line - 1].ends_with("F800.000"));
    assert!(new_lines[feeds.new_line - 1].ends_with("F640.000"));
    assert_eq!(feeds.old_line, feeds.new_line);
    assert_eq!(
        (
            changed.tool,
            changed.speed,
            changed.offset,
            changed.coolant,
            &changed.moves
        ),
        (None, None, None, None, &None)
    );
    // It takes longer at the lower feed, and has as many lines.
    let run = &differs.runs[1];
    let (was, is) = (run.old.as_ref().unwrap(), run.new.as_ref().unwrap());
    assert!(is.cutting > was.cutting);
    assert_eq!(was.lines, is.lines);
    let lines = differs.lines();
    assert_eq!(lines[0], "the programs differ: 1 run changed");
    assert!(lines[1].starts_with("header: only the old program says `project plate.part "));
    assert!(lines[2].starts_with("header: only the new program says `project plate.part "));
    assert!(
        lines[4].starts_with("run 2 Pocket Pan T5: changed: feeds only: ")
            && lines[4].contains(" with another feed, the first at line ")
            && lines[4].contains(", 800.000 then 640.000; ")
            && lines[4].contains("; cutting "),
        "{}",
        lines[4]
    );
}

#[test]
fn a_run_with_another_speed_or_tool_says_which() {
    let faster = THREE.replacen("floor=Pan, stepover=3.0", "floor=Pan, stepover=3.00", 1);
    let at = faster.find("floor=Pan").expect("a run");
    let faster = format!(
        "{}{}",
        &faster[..at],
        faster[at..].replacen("spindle=3000", "spindle=3500", 1)
    );
    let differs = compared(&program(THREE), &program(&faster));
    let How::Changed(changed) = &differs.runs[1].how else {
        panic!("changed");
    };
    assert_eq!(changed.speed, Some((3000.0, 3500.0)));
    assert_eq!(
        (&changed.feeds, &changed.moves, changed.tool),
        (&None, &None, None)
    );
    assert!(differs.lines()[4]
        .starts_with("run 2 Pocket Pan T5: changed: speed only: speed 3000.000 then 3500.000; "));

    let other = THREE.replacen("tool=T5, floor=Pot", "tool=T6, floor=Pot", 1);
    let differs = compared(&program(THREE), &program(&other));
    let How::Changed(changed) = &differs.runs[2].how else {
        panic!("changed");
    };
    assert_eq!(changed.tool, Some((ToolId(5), ToolId(6))));
    assert_eq!(differs.runs[2].said, "Pocket Pot T6");
    assert!(differs
        .lines()
        .iter()
        .any(|l| l.starts_with("run 3 Pocket Pot T6: changed: tool 5 then 6; ")));
}

#[test]
fn a_run_cut_another_way_says_the_line_its_moves_differ_from() {
    let wider = THREE.replacen("floor=Pan, stepover=3.0", "floor=Pan, stepover=2.0", 1);
    let (old, new) = (program(THREE), program(&wider));
    let differs = compared(&old, &new);
    let How::Changed(changed) = &differs.runs[1].how else {
        panic!("changed");
    };
    let moves = changed.moves.as_ref().expect("moves");
    assert!(moves.new > moves.old);
    let (a, b) = (
        moves.old_line.expect("a line"),
        moves.new_line.expect("a line"),
    );
    let (old_lines, new_lines): (Vec<&str>, Vec<&str>) =
        (old.lines().collect(), new.lines().collect());
    // The lines before them in the run are the same, and these are not.
    assert_ne!(old_lines[a - 1], new_lines[b - 1]);
    assert_eq!(old_lines[a - 2], new_lines[b - 2]);
    assert_eq!(changed.feeds, None);
    assert_eq!(differs.runs[0].how, How::Same);
    assert_eq!(differs.runs[2].how, How::Same);
}

#[test]
fn a_run_removed_and_a_run_added_are_said_and_the_others_are_the_same() {
    let without = THREE.replace(&run_of("Pan"), "");
    let (three, two) = (program(THREE), program(&without));
    let removed = compared(&three, &two);
    assert!(!removed.same());
    assert_eq!(
        hows(&removed),
        [
            ("Pit".to_string(), &How::Same, false),
            ("Pot".to_string(), &How::Same, false),
            ("Pan".to_string(), &How::Removed, false),
        ]
    );
    let lines = removed.lines();
    assert_eq!(lines[0], "the programs differ: 1 run removed");
    assert!(lines.contains(&"run 2, was run 3, Pocket Pot T5: the same".to_string()));
    assert!(lines
        .last()
        .unwrap()
        .starts_with("run 2 Pocket Pan T5: removed, "));

    let added = compared(&two, &three);
    assert_eq!(
        hows(&added),
        [
            ("Pit".to_string(), &How::Same, false),
            ("Pan".to_string(), &How::Added, false),
            ("Pot".to_string(), &How::Same, false),
        ]
    );
    assert_eq!(added.lines()[0], "the programs differ: 1 run added");
    assert!(added.runs[1].old.is_none());
}

#[test]
fn runs_that_change_places_are_moved_and_otherwise_the_same() {
    let (pan, pot) = (run_of("Pan"), run_of("Pot"));
    let swapped = THREE.replace(&format!("{pan}{pot}"), &format!("{pot}{pan}"));
    assert_ne!(swapped, THREE);
    let differs = compared(&program(THREE), &program(&swapped));
    assert!(!differs.same());
    assert_eq!(
        hows(&differs),
        [
            ("Pit".to_string(), &How::Same, false),
            ("Pot".to_string(), &How::Same, true),
            ("Pan".to_string(), &How::Same, false),
        ]
    );
    let lines = differs.lines();
    assert_eq!(lines[0], "the programs differ: 1 run moved");
    assert_eq!(
        lines[lines.len() - 2],
        "run 2, was run 3, Pocket Pot T5: the same; moved from place 3 to place 2"
    );
    assert_eq!(
        lines[lines.len() - 1],
        "run 3, was run 2, Pocket Pan T5: the same"
    );
}

#[test]
fn a_header_or_a_comment_that_differs_leaves_the_programs_the_same_to_the_machine() {
    let old = program(THREE);
    let new = old
        .replace("(project plate.part", "(project other.part")
        .replace("(run 2 Pocket", "(run 7 Pocket");
    assert_ne!(old, new);
    let same = compared(&old, &new);
    assert!(same.same() && !same.identical && same.comments);
    assert!(same.runs.iter().all(|run| run.how == How::Same));
    assert_eq!(same.header.0.len(), 1);
    assert!(same.header.1[0].starts_with("project other.part "));
    let lines = same.lines();
    assert_eq!(
        lines[0],
        "the programs are the same to the machine: only comments differ"
    );
    assert!(lines[2].starts_with("header: only the new program says `project other.part "));
    assert_eq!(lines[4], "run 7, was run 2, Pocket Pan T5: the same");
}

#[test]
fn a_program_written_from_another_text_of_the_machine_says_so() {
    let old = program(THREE);
    let new = old.replace("0123456789ABCDEF", "0123456789ABCDEE");
    let said = compared(&old, &new);
    assert_eq!(said.other_text, [Which::New]);
    assert!(said.same());
    assert!(said.lines().contains(
        &"header: the new program was written from another text of the machine than the one it is read with here"
            .to_string()
    ));
}

#[test]
fn a_program_of_another_machine_or_not_written_here_is_refused() {
    let text = program(THREE);
    let machine = commenting();
    // Another machine begins its programs with other lines.
    let mut other = commenting();
    other.words.start.insert(0, "O0001".to_string());
    let refused = compare(&other, &text, &text).expect_err("refused");
    let CompareError::Unread { which, error } = &refused else {
        panic!("not read: {refused:?}");
    };
    assert_eq!(*which, Which::Old);
    assert!(matches!(error.fault, Fault::Expected(_)));
    assert!(refused
        .to_string()
        .starts_with("the old program is not read with this machine's words: line 1: "));
    // A program with no comments says nothing of who wrote it.
    let bare: String = text
        .lines()
        .filter(|line| !line.starts_with('('))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(
        compare(&machine, &text, &bare),
        Err(CompareError::NotOurs { which: Which::New })
    );
    // One that says what wrote it and not what its runs are.
    let unnamed: String = text
        .lines()
        .filter(|line| !line.starts_with("(run "))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(
        compare(&machine, &unnamed, &text),
        Err(CompareError::Unnamed { which: Which::Old })
    );
    // A program of another setup.
    let back = text.replace("(setup Top,", "(setup Back,");
    assert_eq!(
        compare(&machine, &text, &back),
        Err(CompareError::Setups {
            old: "Top".to_string(),
            new: "Back".to_string()
        })
    );
    // A machine that writes no comments.
    assert_eq!(compare(&mill(), &bare, &bare), Err(CompareError::NoComment));
}

/// A case's file.
fn case(name: &str) -> String {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");
    std::fs::read_to_string(format!("{dir}/{name}")).expect("the case")
}

/// A case's machine.
fn case_machine(name: &str) -> Machine {
    machine(&case(name)).expect("a machine")
}

/// The one program of a text for a machine.
fn written(machine: &Machine, text: &str) -> String {
    let project = Project::read(text).expect("read").from_file("case.part");
    let planned = project.plan().expect("planned");
    let mut programs = project.programs(machine, &planned).expect("written");
    assert_eq!(programs.len(), 1);
    programs.remove(0).text
}

/// What of a run is changed.
fn changed_of(compared: &Compared, run: usize) -> &crate::Changed {
    match &compared.runs[run].how {
        How::Changed(changed) => changed,
        other => panic!("run {run} is changed: {other:?}"),
    }
}

#[test]
fn a_program_written_with_more_decimals_is_written_another_way_and_means_the_same() {
    let mut finer = commenting();
    finer.words.decimals = 4;
    let (old, new) = (program(THREE), written(&finer, THREE));
    assert!(new.contains(".0000 ") && !old.contains(".0000"));
    // Either machine reads both, and reads the same moves.
    for machine in [commenting(), finer] {
        let said = compare(&machine, &old, &new).expect("compared");
        assert!(said.same() && !said.identical);
        assert_eq!(said.own, None);
        for run in &said.runs {
            assert_eq!(run.how, How::Written);
            assert!(!run.moved);
            let (was, is) = (run.old.as_ref().unwrap(), run.new.as_ref().unwrap());
            assert_eq!((was.lines, was.cutting), (is.lines, is.cutting));
        }
        let lines = said.lines();
        assert_eq!(
            lines[0],
            "the programs are the same to the machine: lines are written another way and mean the same"
        );
        assert_eq!(
            lines[lines.len() - 3..],
            [
                "run 1 Pocket Pit T5: written another way, means the same",
                "run 2 Pocket Pan T5: written another way, means the same",
                "run 3 Pocket Pot T5: written another way, means the same",
            ]
        );
    }
    // One run written another way among runs that are not.
    let at = old.find("(run 2 ").expect("the second run");
    let to = old.find("(run 3 ").expect("the third run");
    let mixed = format!(
        "{}{}{}",
        &old[..at],
        old[at..to].replace(".000", ".0000"),
        &old[to..]
    );
    assert_ne!(mixed, old);
    let said = compared(&old, &mixed);
    assert!(said.same() && !said.identical && !said.comments);
    let hows: Vec<&How> = said.runs.iter().map(|run| &run.how).collect();
    assert_eq!(hows, [&How::Same, &How::Written, &How::Same]);
}

#[test]
fn the_word_that_says_a_programs_unit_is_one_of_the_machines_own_lines() {
    let either = case_machine("inch_mill.machine");
    let inch = written(&either, &case("pocket_levels_inch.part"));
    let mm = written(&either, &case("pocket_levels.part"));
    assert!(inch.starts_with("%\nG20\n") && mm.starts_with("%\nG21\n"));
    let said = compare(&either, &inch, &mm).expect("compared");
    // The second line of each, and it alone, is the machine's own and
    // differs.
    assert_eq!(said.own, Some((Some(2), Some(2))));
    assert!(!said.same());
    let lines = said.lines();
    assert!(lines[0].starts_with("the programs differ: "));
    assert!(lines[0].ends_with("the machine's own lines differ"));
    assert!(lines.contains(
        &"outside the runs: the machine's own lines differ from line 2 of the old program and line 2 of the new program"
            .to_string()
    ));
    // The same lines the other way round.
    let back = compare(&either, &mm, &inch).expect("compared");
    assert_eq!(back.own, Some((Some(2), Some(2))));
    // Each with itself has none that differ.
    for text in [&inch, &mm] {
        let same = compare(&either, text, text).expect("compared");
        assert!(same.identical && same.same());
        assert_eq!(same.own, None);
    }
}

#[test]
fn a_program_in_inches_is_compared_in_millimetres() {
    let either = case_machine("inch_mill.machine");
    let text = case("pocket_levels_inch.part");
    let slower = text.replace("feed=31.496062992125985,", "feed=20,");
    assert_ne!(slower, text);
    let (old, new) = (written(&either, &text), written(&either, &slower));
    assert!(old.contains(" F31.4961\n") && new.contains(" F20.0000\n"));
    let said = compare(&either, &old, &new).expect("compared");
    assert!(!said.same());
    let changed = changed_of(&said, 0);
    assert_eq!(changed.moves, None);
    let feeds = changed.feeds.as_ref().expect("feeds");
    // Inches a minute as they are written, to the last place of them,
    // and millimetres a minute as they are said.
    assert!((feeds.old - 800.0).abs() < 0.0013, "{}", feeds.old);
    assert!((feeds.new - 508.0).abs() < 1e-9, "{}", feeds.new);
    let (old_lines, new_lines): (Vec<&str>, Vec<&str>) =
        (old.lines().collect(), new.lines().collect());
    assert!(old_lines[feeds.old_line - 1].ends_with(" F31.4961"));
    assert!(new_lines[feeds.new_line - 1].ends_with(" F20.0000"));
    let run = &said.runs[0];
    let (was, is) = (run.old.as_ref().unwrap(), run.new.as_ref().unwrap());
    assert!(is.cutting > was.cutting);
    // The cutting read back is the cutting the program is timed with.
    let project = Project::read(&text).expect("read");
    let planned = project.plan().expect("planned");
    let programs = project.programs(&either, &planned).expect("written");
    let read = was.cutting.expect("known");
    assert!((read - programs[0].times[0].cutting).abs() < 1e-3, "{read}");
}

#[test]
fn programs_with_arcs_and_a_shift_are_compared_move_by_move() {
    let mill = case_machine("arc_mill.machine");
    let text = case("profile_wear.part");
    let old = written(&mill, &text);
    assert!(old.contains("\nG02 ") && old.contains(" G41 D5 "));
    let same = compare(&mill, &old, &old).expect("compared");
    assert!(same.identical && same.same());
    assert_eq!(
        same.lines()[1..],
        [
            "run 1 SIDE OUTLINE T5: the same",
            "run 2 SIDE WINDOW T5: the same"
        ]
    );
    // Another feed round the boss: its arcs and lines are the moves
    // they were, with another feed, and the window is the same.
    let slower = written(&mill, &text.replacen("feed=800", "feed=640", 1));
    let said = compare(&mill, &old, &slower).expect("compared");
    let changed = changed_of(&said, 0);
    assert_eq!(changed.moves, None);
    let feeds = changed.feeds.as_ref().expect("feeds");
    assert_eq!((feeds.old, feeds.new), (800.0, 640.0));
    assert_eq!(said.runs[1].how, How::Same);
    // The boss with no shift: as many moves, to the same places, and
    // the first that differs is the one the shift came on during.
    let unworn = written(&mill, &text.replacen(" wear=on,", "", 1));
    let said = compare(&mill, &old, &unworn).expect("compared");
    let changed = changed_of(&said, 0);
    assert_eq!(changed.feeds, None);
    let moves = changed.moves.as_ref().expect("moves");
    assert_eq!(moves.old, moves.new);
    let line = old.lines().nth(moves.old_line.expect("a line") - 1);
    assert!(
        line.is_some_and(|l| l.starts_with("G01 G41 D5 X")),
        "{line:?}"
    );
    assert_eq!(said.runs[1].how, How::Same);
    // An arc that turns the other way is another move.
    let at = old.find("\nG02 ").expect("an arc") + 1;
    let turned = format!("{}G03{}", &old[..at], &old[at + 3..]);
    let said = compare(&mill, &old, &turned).expect("compared");
    let moves = changed_of(&said, 0).moves.as_ref().expect("moves");
    assert_eq!(moves.old_line, moves.new_line);
    assert_eq!(moves.old_line, Some(old[..at].lines().count() + 1));
}

#[test]
fn a_program_that_turns_the_part_is_compared_as_any_other() {
    let mill = case_machine("tilting_mill.machine");
    let text = case("tilted_face.part");
    let old = written(&mill, &text);
    let same = compare(&mill, &old, &old).expect("compared");
    assert!(same.identical && same.same());
    assert!(same.runs.iter().all(|run| run.how == How::Same));
    let at = text.find("feed=").expect("a feed");
    let end = at + text[at..].find(',').expect("its end");
    let slower = format!("{}feed=100{}", &text[..at], &text[end..]);
    let new = written(&mill, &slower);
    let said = compare(&mill, &old, &new).expect("compared");
    assert!(!said.same());
    let changed = changed_of(&said, 0);
    assert_eq!(changed.moves, None);
    let feeds = changed.feeds.as_ref().expect("feeds");
    assert!(feeds.moves > 0 && feeds.new == 100.0 && feeds.old != 100.0);
}
