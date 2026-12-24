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
    // Each is written with every line whole, as a line with those words
    // is wherever a program says things again.
    let whole = |text: &str| text.replacen("setup Top(", "setup Top(restate=line, ", 1);
    assert_ne!(whole(&worn()), worn());
    let unsaid = worn().replace(" wear=on,", "");
    let plain = program(&whole(&unsaid), &mill);
    let bare = |text: &str| -> Vec<String> {
        let moves = text.lines().filter(|l| !l.starts_with('(') && *l != "G17");
        moves
            .map(|l| l.replace(" G41 D5", "").replace(" G40", ""))
            .collect()
    };
    assert_eq!(
        bare(&program(&whole(&worn()), &mill).text),
        bare(&plain.text)
    );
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

/// The mill that is told the unit of its program, taking arcs and wear
/// compensation as `arc_mill.machine` does: its lengths, the least lead
/// among them, are millimetres.
fn inch_wearing_mill(lead: &str) -> Machine {
    let arcs = file("arc_mill.machine");
    let from = arcs.find("arc_clockwise").expect("its arcs");
    let tail = arcs[from..].replace("wear_lead 1\n", &format!("wear_lead {lead}\n"));
    assert!(tail.contains(&format!("wear_lead {lead}\n")));
    machine(&format!("{}\n{tail}", file("inch_mill.machine"))).expect("a machine")
}

/// A boss 3 by 3 gone round outside its walls with wear compensation,
/// led in and out a quarter of an inch, every length in inches.
const INCH_WORN: &str = "\
units inch
machine \"inch_mill.machine\"
stock Box(w=4, l=4, h=1, x=0, y=0, z=0)
tool T5 Endmill(dia=0.375)
setup Top(offset=G54, sits=4 4 -8)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Edge Loop(frame=Deck
    0.5 0.5
    0.5 3.5
    3.5 3.5
    3.5 0.5
)
surface Outline Extrude(loop=Edge, low=-0.125, high=0, side=outside)
run Side(setup=Top, tool=T5, walls=Outline, direction=climb, stepdown=0.125,
         lead=0.25, wear=on, chord=0.0005, feed=30, plunge=12, lift=0.25,
         spindle=3000, coolant=on)
";

#[test]
fn a_project_in_inches_is_written_with_the_shift_in_inches_and_reads_back() {
    let mill = inch_wearing_mill("1");
    let project = Project::read(INCH_WORN).expect("read");
    let planned = project.plan().expect("planned");
    let written = project.programs(&mill, &planned).expect("written");
    let text = &written[0].text;
    assert!(text.starts_with("%\nG20\n"), "{text}");
    // On during the lead in and off during the lead out, each a quarter
    // of an inch long as it is written.
    assert_eq!(
        turns(text),
        [
            "G01 G41 D5 X0.5000 Y0.3125 Z-0.1250 F30.0000",
            "G01 G40 X0.5000 Y0.0625 Z-0.1250"
        ]
    );
    assert_eq!(written[0].worn, vec![vec!["G41 D5".to_string()]]);
    // Read back it is millimetres, where the path is to half of the
    // last place written, with the shift from the step it comes on at
    // to the one before it goes off.
    let read = bedev_machine::read(&mill, text).expect("read back");
    let (steps, wear) = (&planned[0].path.steps, planned[0].wear[0]);
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].moves.len(), steps.len());
    for (at, (m, s)) in read[0].moves.iter().zip(steps).enumerate() {
        let pose = mill.pose(&m.values, project.setups[0].sits);
        assert!((pose.tip - s.pose.tip).length() < 0.0023, "step {at}");
        assert_eq!(m.shift.is_some(), wear.on <= at && at < wear.off, "{at}");
    }
    // But for the words of the shift it is the program with none, each
    // written with every line whole.
    let whole = INCH_WORN.replacen("setup Top(", "setup Top(restate=line, ", 1);
    assert_ne!(whole, INCH_WORN);
    let all = program(&whole, &mill);
    let text = &all.text;
    let plain = program(&whole.replace(" wear=on,", ""), &mill);
    let bare = |text: &str| -> Vec<String> {
        let moves = text.lines().filter(|l| !l.starts_with('(') && *l != "G17");
        moves
            .map(|l| l.replace(" G41 D5", "").replace(" G40", ""))
            .collect()
    };
    assert_eq!(bare(text), bare(&plain.text));
    assert_eq!(written[0].times, plain.times);
}

#[test]
fn the_least_lead_is_judged_in_millimetres_whatever_unit_the_program_is_in() {
    let project = Project::read(INCH_WORN).expect("read");
    let planned = project.plan().expect("planned");
    // The lead is a quarter of an inch: 6.35 mm. A machine that needs
    // as much writes it, and so does one that needs 0.26 mm, which is
    // more than the 0.25 the program says.
    for least in ["0.26", "6.3", "6.35"] {
        let mill = inch_wearing_mill(least);
        assert!(project.programs(&mill, &planned).is_ok(), "{least}");
    }
    // One that needs more refuses it, and says both in millimetres.
    let refused = project
        .programs(&inch_wearing_mill("6.4"), &planned)
        .expect_err("too short");
    let ProgramError::Emit(EmitError::WearLead {
        path,
        step,
        long,
        least,
    }) = &refused
    else {
        panic!("{refused:?}");
    };
    assert_eq!((*path, *step), (0, planned[0].wear[0].on));
    assert!((long - 6.35).abs() < 1e-9 && (least - 6.4).abs() < 1e-9);
    let said = refused.to_string();
    assert!(
        said.contains("during a move 6.350 mm long") && said.contains("is 6.400 mm or more"),
        "{said}"
    );
    // The same machine with no word for inches, which is written for in
    // millimetres, judges the same lead the same way.
    let metric = |least: &str| {
        let text =
            file("arc_mill.machine").replace("wear_lead 1\n", &format!("wear_lead {least}\n"));
        machine(&text).expect("a machine")
    };
    assert!(project.programs(&metric("6.35"), &planned).is_ok());
    let ProgramError::Emit(EmitError::WearLead {
        long: long_mm,
        least: least_mm,
        ..
    }) = project
        .programs(&metric("6.4"), &planned)
        .expect_err("too short")
    else {
        panic!("refused for its lead");
    };
    assert!((long_mm - long).abs() < 1e-9 && (least_mm - least).abs() < 1e-9);
}

/// A boss whose walls a first run cuts 2 deep and a second run, with
/// wear compensation, cuts 6 deep in levels of 2: the second's first
/// level goes where the first run went.
const TWICE: &str = "\
units mm
machine \"arc_mill.machine\"
stock Box(w=100, l=100, h=20, x=0, y=0, z=0)
tool T5 Endmill(dia=10.0)
setup Top(offset=G54, sits=0 0 0, skip=air)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Edge Loop(frame=Deck
    10 10
    10 90
    90 90
    90 10
)
surface Shallow Extrude(loop=Edge, low=-2, high=0, side=outside)
surface Deep Extrude(loop=Edge, low=-6, high=0, side=outside)
run Side(setup=Top, tool=T5, walls=Shallow, direction=climb, stepdown=2,
         lead=6, chord=0.001, feed=800, plunge=300, lift=5, spindle=3000,
         coolant=on)
run Side(setup=Top, tool=T5, walls=Deep, direction=climb, stepdown=2,
         lead=6, wear=on, chord=0.001, feed=800, plunge=300, lift=5,
         spindle=3000, coolant=on)
";

#[test]
fn a_level_that_meets_no_material_is_left_out_with_its_shift_and_the_rest_reads_back() {
    let mill = wearing_mill();
    let plan = |text: &str| {
        let project = Project::read(text).expect("read");
        let planned = project.plan().expect("planned");
        (project, planned)
    };
    let (_, whole) = plan(&TWICE.replace(", skip=air", ""));
    let (project, less) = plan(TWICE);
    assert!(project.setups[0].skips_air);
    // Without the word the second run has three levels, and with it the
    // two the first run did not cut: every step kept, in its order.
    assert_eq!(less[0].path, whole[0].path);
    assert_eq!((whole[1].wear.len(), less[1].wear.len()), (3, 2));
    let (short, long) = (&less[1].path.steps, &whole[1].path.steps);
    let dropped = long.len() - short.len();
    assert_eq!(&short[2..], &long[dropped + 2..]);
    for (kept, was) in less[1].wear.iter().zip(&whole[1].wear[1..]) {
        assert_eq!(
            (kept.on + dropped, kept.off + dropped, kept.side),
            (was.on, was.off, was.side)
        );
    }
    // Each stretch comes on during the lead in, the first cut after the
    // way down, and goes off during the lead out, the last before the
    // tool lifts: each as long as the lead and at the level's depth.
    for (wear, depth) in less[1].wear.iter().zip([-4.0, -6.0]) {
        let tip = |step: usize| short[step].pose.tip;
        for step in [wear.on, wear.off] {
            assert_ne!(short[step].motion, bedev_path::Motion::Reposition);
            assert!(((tip(step) - tip(step - 1)).length() - 6.0).abs() < 1e-9);
            assert_eq!((tip(step).z, tip(step - 1).z), (depth, depth));
        }
        assert!(tip(wear.on - 2).z > depth);
        assert_eq!(short[wear.off + 1].motion, bedev_path::Motion::Reposition);
    }
    // Written, the shift is on and off once a level kept, on the lines
    // of those moves, and none of it at the level left out.
    let written = project.programs(&mill, &less).expect("written");
    assert_eq!(
        turns(&written[0].text),
        [
            "G01 G41 D5 X10.000 Y5.000 Z-4.000 F800.000",
            "G01 G40 X10.000 Y-1.000 Z-4.000",
            "G01 G41 D5 X10.000 Y5.000 Z-6.000 F800.000",
            "G01 G40 X10.000 Y-1.000 Z-6.000",
        ]
    );
    assert_eq!(
        written[0].worn,
        vec![Vec::<String>::new(), vec!["G41 D5".to_string()]]
    );
    // It reads back as the program with no shift does, move for move,
    // with the shift from each lead in to the move before its lead out.
    let read = bedev_machine::read(&mill, &written[0].text).expect("read back");
    let (unworn, plain) = plan(&TWICE.replace(" wear=on,", ""));
    let plain = unworn.programs(&mill, &plain).expect("written");
    let plain = bedev_machine::read(&mill, &plain[0].text).expect("read back");
    assert_eq!(read.len(), 2);
    assert!(read[0].moves.iter().all(|m| m.shift.is_none()));
    let moves = &read[1].moves;
    assert_eq!(moves.len(), plain[1].moves.len());
    for (m, p) in moves.iter().zip(&plain[1].moves) {
        assert_eq!((&m.values, m.feed, &m.arc), (&p.values, p.feed, &p.arc));
    }
    let comes_on: Vec<usize> = (1..moves.len())
        .filter(|&i| moves[i].shift.is_some() && moves[i - 1].shift.is_none())
        .collect();
    let goes_off: Vec<usize> = (1..moves.len())
        .filter(|&i| moves[i].shift.is_none() && moves[i - 1].shift.is_some())
        .collect();
    assert_eq!((comes_on.len(), goes_off.len()), (2, 2));
    for ((on, off), depth) in comes_on.iter().zip(&goes_off).zip([-4.0, -6.0]) {
        assert_eq!(moves[*on].values, [10.0, 5.0, depth]);
        assert_eq!(moves[*off].values, [10.0, -1.0, depth]);
        assert!(moves[*on].arc.is_none() && moves[*off].arc.is_none());
    }
}

#[test]
fn arcs_closer_than_a_programs_rounding_are_warned_of_once() {
    let of = |machine: &Machine, text: &str| -> Vec<Warning> {
        let project = Project::read(text).expect("read");
        let planned = project.plan().expect("planned");
        let written = project.programs(machine, &planned).expect("written");
        let arcs = |w: &&Warning| matches!(w, Warning::ArcWithin { .. });
        let later = written[1..].iter().flat_map(|p| &p.warnings);
        assert_eq!(later.filter(arcs).count(), 0);
        written[0].warnings.iter().filter(arcs).cloned().collect()
    };
    // Four places of an inch round a point by up to 0.0022 mm, more than
    // the 0.002 the machine allows an arc.
    let mill = inch_wearing_mill("1");
    let warned = of(&mill, INCH_WORN);
    let [Warning::ArcWithin {
        within,
        unit,
        decimals,
    }] = warned[..]
    else {
        panic!("{warned:?}");
    };
    assert_eq!((within, unit, decimals), (0.002, Unit::Inch, 4));
    let said = warned[0].to_string();
    assert!(said.contains("`arc_within 0.002`"), "{said}");
    assert!(
        said.contains("its inch programs have 4 decimal places"),
        "{said}"
    );
    assert!(said.contains("0.0022 mm"), "{said}");
    // The same machine writes millimetres to three places, which round by
    // less, and nothing is said.
    let mm = INCH_WORN.replace("units inch", "units mm");
    assert_eq!(of(&inch_wearing_mill("0.1"), &mm), []);
    // Nor with an arc allowed as far as the rounding comes to.
    let arcs = file("arc_mill.machine");
    let tail = &arcs[arcs.find("arc_clockwise").expect("its arcs")..];
    let tail = tail.replace("arc_within 0.002", "arc_within 0.0025");
    let wide = machine(&format!("{}\n{tail}", file("inch_mill.machine"))).expect("a machine");
    assert_eq!(of(&wide, INCH_WORN), []);
}
