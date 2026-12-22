//! A `Side` run cut with wear compensation: read, planned to the poses
//! it has without, and written with the machine's words for it.

use super::*;
use crate::sound;
use bedev_machine::EmitError;
use bedev_path::Shifted;

/// A case's file.
fn file(name: &str) -> String {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");
    std::fs::read_to_string(format!("{dir}/{name}")).expect("the case")
}

/// The machine whose file states words for wear compensation.
fn wearing_mill() -> Machine {
    machine(&file("arc_mill.machine")).expect("a machine")
}

/// A boss gone round outside its walls and a window in it inside them,
/// both with wear compensation.
fn worn() -> String {
    file("profile_wear.part")
}

/// The text's one program for a machine.
fn program(text: &str, machine: &Machine) -> Program {
    let project = Project::read(text).expect("read");
    let planned = project.plan().expect("planned");
    let mut programs = project.programs(machine, &planned).expect("written");
    assert_eq!(programs.len(), 1);
    programs.remove(0)
}

/// The lines of a program that turn the shift on or off, in order.
fn turns(text: &str) -> Vec<&str> {
    let turns = |l: &&str| [" G41 ", " G42 ", " G40 "].iter().any(|w| l.contains(w));
    text.lines().filter(turns).collect()
}

#[test]
fn the_field_is_read_and_not_stated_or_off_the_run_is_what_it_was() {
    let wear = |text: &str| {
        let project = Project::read(text).expect("read");
        match (&project.runs[0].cut, &project.runs[1].cut) {
            (Cut::Side { wear: a, .. }, Cut::Side { wear: b, .. }) => (*a, *b),
            _ => panic!("two `Side` runs"),
        }
    };
    assert_eq!(wear(&worn()), (true, true));
    let off = worn().replace("wear=on", "wear=off");
    let unsaid = worn().replace(" wear=on,", "");
    assert_eq!(wear(&off), (false, false));
    assert_eq!(wear(&unsaid), (false, false));
    // Off or not stated, the program is the same bytes but for the
    // comment that says which text it was written from.
    let mill = wearing_mill();
    let bare = |text: &str| -> String {
        let written = program(text, &mill).text;
        let kept = written.lines().filter(|l| !l.starts_with("(PROJECT "));
        kept.flat_map(|l| [l, "\n"]).collect()
    };
    assert_eq!(bare(&off), bare(&unsaid));
    assert!(turns(&bare(&off)).is_empty());
    let fault = |text: &str| Project::read(text).err().map(|e| e.fault);
    assert_eq!(
        fault(&worn().replace("wear=on", "wear=left")),
        Some(Fault::Value("wear"))
    );
    // It comes on and goes off during a lead, so it needs one.
    assert_eq!(
        fault(&worn().replace("lead=4, wear=on,", "wear=on,")),
        Some(Fault::Missing("lead"))
    );
    assert!(fault(&worn().replace("lead=4, wear=on,", "wear=off,")).is_none());
}

#[test]
fn what_fills_a_run_in_is_told_that_wear_compensation_needs_a_lead() {
    let project = Project::read(&worn()).expect("read");
    let side = TAKES
        .iter()
        .find(|t| t.line == Line::Run && t.kind == Some("Side"))
        .expect("a `Side` run");
    assert!(side.may.contains(&"wear"));
    assert_eq!(side.needs_given(&project, &[("wear", "on")]), ["lead"]);
    assert!(side.needs_given(&project, &[("wear", "off")]).is_empty());
    assert!(side.needs_given(&project, &[("wear", "")]).is_empty());
}

#[test]
fn the_poses_are_those_planned_with_no_wear_compensation() {
    let with = Project::read(&worn()).expect("read").plan().expect("plan");
    let unsaid = worn().replace(" wear=on,", "");
    let without = Project::read(&unsaid).expect("read").plan().expect("plan");
    assert_eq!(with.len(), 2);
    for (with, without) in with.iter().zip(&without) {
        assert_eq!(with.path, without.path);
        assert!(without.wear.is_empty());
        // One level, so one stretch: on after the tool is down, and off
        // on the last cut, before it lifts.
        assert_eq!(with.wear.len(), 1);
        let (wear, last) = (with.wear[0], with.path.steps.len() - 1);
        assert!(wear.on >= 2 && wear.off == last - 1, "{wear:?} of {last}");
        // Both are climb cuts: the walls on the right, the shift left.
        assert_eq!(wear.side, Shifted::Left);
    }
    // The boss is gone round twice, and only the time round at its
    // walls with the shift.
    assert!(with[0].wear[0].on > 2);
    assert_eq!(with[1].wear[0].on, 2);
}

#[test]
fn the_program_turns_it_on_and_off_on_straight_moves_and_reads_back() {
    let mill = wearing_mill();
    let written = program(&worn(), &mill);
    // Each run turns it on once and off once, each on the line of a
    // straight move, with the tool's own register.
    let lines = turns(&written.text);
    assert_eq!(lines.len(), 4);
    for (at, line) in lines.iter().enumerate() {
        let due = if at % 2 == 0 {
            "G01 G41 D5 X"
        } else {
            "G01 G40 X"
        };
        assert!(line.starts_with(due), "{line}");
    }
    assert_eq!(
        written.worn,
        vec![vec!["G41 D5".to_string()], vec!["G41 D5".to_string()]]
    );
    // The arcs of the pass round the boss are still arcs, inside it.
    let on = written.text.find(" G41 ").expect("on");
    let off = written.text.find(" G40 ").expect("off");
    assert!(written.text[on..off].matches("\nG02 ").count() >= 4);

    // But for those words, and the line that chooses the plane they
    // work in, the program is the one with no shift: the same moves,
    // taking as long, and each run begun whole.
    let unsaid = worn().replace(" wear=on,", "");
    let plain = program(&unsaid, &mill);
    let bare = |text: &str| -> Vec<String> {
        let moves = text.lines().filter(|l| !l.starts_with('(') && *l != "G17");
        moves
            .map(|l| l.replace(" G41 D5", "").replace(" G40", ""))
            .collect()
    };
    assert_eq!(bare(&written.text), bare(&plain.text));
    assert_eq!(written.times, plain.times);
    assert!(written.left_out.iter().all(|left| left.nothing()));
    assert_eq!(plain.worn, vec![Vec::<String>::new(); 2]);
    // The read-back check passed, or nothing would have been written,
    // and the moves read are the plain program's.
    let moves = |text: &str| {
        let read = bedev_machine::read(&mill, text).expect("read");
        let values = |s: &bedev_machine::Section| -> Vec<Vec<f64>> {
            s.moves.iter().map(|m| m.values.clone()).collect()
        };
        read.iter().map(values).collect::<Vec<_>>()
    };
    assert_eq!(moves(&written.text), moves(&plain.text));
}

#[test]
fn the_side_follows_the_direction_inside_walls_and_outside_them() {
    let mill = wearing_mill();
    let words = |text: &str| -> Vec<String> {
        let written = program(text, &mill);
        written.worn.into_iter().flatten().collect()
    };
    assert_eq!(words(&worn()), ["G41 D5", "G41 D5"]);
    let conventional = worn().replace("direction=climb", "direction=conventional");
    assert_eq!(words(&conventional), ["G42 D5", "G42 D5"]);
    // The boss one way and the window the other.
    let mixed = worn().replacen("direction=climb", "direction=conventional", 1);
    assert_eq!(words(&mixed), ["G42 D5", "G41 D5"]);
}

#[test]
fn it_is_on_and_off_again_at_every_level_and_through_the_spring_passes() {
    let mill = wearing_mill();
    let deep = worn()
        .replace("low=-2", "low=-6")
        .replace("stepover=4, width=8,", "stepover=4, width=8, spring=1,");
    let project = Project::read(&deep).expect("read");
    let planned = project.plan().expect("planned");
    // Six deep in levels of two.
    for cut in &planned {
        assert_eq!(cut.wear.len(), 3);
    }
    let written = project.programs(&mill, &planned).expect("written");
    let lines = turns(&written[0].text);
    assert_eq!(lines.len(), 12);
    for pair in lines.chunks(2) {
        assert!(pair[0].contains(" G41 D5 ") && pair[1].contains(" G40 "));
    }
}

#[test]
fn a_machine_that_states_no_words_for_it_is_refused_at_the_run() {
    let project = Project::read(&worn()).expect("read");
    let planned = project.plan().expect("planned");
    let wordless = machine(&file("mill.machine")).expect("a machine");
    assert_eq!(
        project.programs(&wordless, &planned).err(),
        Some(ProgramError::Emit(EmitError::NoWear { path: 0 }))
    );
    // Asked without it, the same machine writes the part.
    let unsaid = worn().replace(" wear=on,", "");
    let project = Project::read(&unsaid).expect("read");
    let planned = project.plan().expect("planned");
    assert!(project.programs(&wordless, &planned).is_ok());
}

#[test]
fn a_run_that_states_it_is_planned_again_and_is_sound() {
    assert!(sound(&worn(), None).is_ok());
    assert!(sound(&worn(), Some(&wearing_mill())).is_ok());
    let old = Project::read(&worn().replace(" wear=on,", "")).expect("read");
    let new = Project::read(&worn()).expect("read");
    assert_eq!(crate::kept_runs(&old, &new), 0);
    assert_eq!(crate::kept_runs(&new, &new), 2);
}

#[test]
fn the_sheet_says_which_runs_are_cut_with_it_and_in_which_register() {
    let mill = wearing_mill();
    let sheet = |text: &str| {
        let project = Project::read(text)
            .expect("read")
            .from_file("profile_wear.part");
        let planned = project.plan().expect("planned");
        let programs = project.programs(&mill, &planned).expect("written");
        let checks = Checks {
            engagement: false,
            ..Checks::ALL
        };
        let report = project
            .report(&planned, checks, TOLERANCE)
            .expect("checked");
        let mut sheets = project.sheets(&mill, &programs, &report).expect("sheets");
        sheets.remove(0)
    };
    let with = sheet(&worn());
    assert_eq!(with.runs[0].wear, ["G41 D5"]);
    assert_eq!(with.runs[1].wear, ["G41 D5"]);
    assert!(with.runs.iter().all(|run| run.whole()));
    let text = with.text();
    assert!(text.contains("\nWEAR\n"), "{text}");
    let first = format!("run 1 at line {}: `G41 D5`\n", with.runs[0].begins);
    let second = format!("run 2 at line {}: `G41 D5`\n", with.runs[1].begins);
    assert!(text.contains(&first) && text.contains(&second), "{text}");
    // A program with no such run says nothing of it.
    let one = sheet(&worn().replacen(" wear=on,", "", 1));
    assert!(one.runs[0].wear.is_empty());
    assert!(one.text().contains("\nWEAR\n") && !one.text().contains("run 1 at line"));
    let none = sheet(&worn().replace(" wear=on,", ""));
    assert!(!none.text().contains("WEAR"));
}

#[test]
fn a_setup_that_skips_air_cuts_what_meets_material_with_the_shift_it_had() {
    // Three levels, and every one meets material: nothing is left out,
    // and the run is planned and written as it is without the word.
    let deep = worn().replace("low=-2", "low=-6");
    let skipping = deep.replace("sits=0 0 0)", "sits=0 0 0, skip=air)");
    assert_ne!(skipping, deep);
    let plan = |text: &str| {
        let project = Project::read(text).expect("read");
        let planned = project.plan().expect("planned");
        (project, planned)
    };
    let (_, whole) = plan(&deep);
    let (project, less) = plan(&skipping);
    for (less, whole) in less.iter().zip(&whole) {
        assert_eq!(less.wear.len(), 3);
        assert_eq!((&less.path, &less.wear), (&whole.path, &whole.wear));
    }
    let written = project.programs(&wearing_mill(), &less).expect("written");
    assert_eq!(turns(&written[0].text).len(), 12);
    // The word plans the runs again.
    let old = Project::read(&deep).expect("read");
    assert_eq!(crate::kept_runs(&old, &project), 0);
}
