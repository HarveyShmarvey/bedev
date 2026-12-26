//! What a setup's program is warned of: a turned part whose place is
//! not said, and joints taken past their limits.

use super::*;

/// A bevel along one top edge of a block, cut with the tool square to
/// it, so that the table turns the part 30 degrees.
fn bevel(sits: &str, tool: &str) -> String {
    format!(
        "\
units mm
machine \"tilting_mill.machine\"
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0{tool})
setup Top(offset=G54, sits={sits})
frame Bevel(origin=0 0 -3.4641016151, normal=0 -1 1.7320508076, u=1 0 0)
curve Edge Loop(frame=Bevel
    0 0
    60 0
    60 6.9282032303
    0 6.9282032303
)
surface Chamfer Region(loop=Edge)
run Face(setup=Top, tool=T1, on=Chamfer, stepover=6.0, stepdown=3,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
"
    )
}

/// The one program of a project and what it is warned of.
fn written(text: &str, machine: &Machine) -> Program {
    let project = Project::read(text).expect("read");
    let planned = project.plan().expect("planned");
    let mut programs = project.programs(machine, &planned).expect("written");
    assert_eq!(programs.len(), 1);
    programs.remove(0)
}

fn sits(warnings: &[Warning]) -> Vec<&Warning> {
    let sits = |w: &&Warning| matches!(w, Warning::Sits { .. });
    warnings.iter().filter(sits).collect()
}

#[test]
fn a_turned_run_in_a_setup_that_sits_at_nothing_is_warned_of() {
    let program = written(&bevel("0 0 0", ""), &tilting_mill());
    assert_eq!(
        sits(&program.warnings),
        [&Warning::Sits {
            line: 14,
            setup: "Top".to_string(),
            joints: vec!["A".to_string()],
        }]
    );
    // A place that is said is taken at its word, however near nothing.
    for said in ["100 170 -220", "0 0 0.001", "0 -0.5 0"] {
        let program = written(&bevel(said, ""), &tilting_mill());
        assert_eq!(sits(&program.warnings), [] as [&Warning; 0], "{said}");
    }
}

#[test]
fn a_run_that_turns_nothing_is_right_wherever_its_setup_sits() {
    // The same machine with the part cut from above: the table stays
    // at nothing, and nothing written rests on where the setup is.
    let flat = bevel("0 0 0", "").replace(
        "frame Bevel(origin=0 0 -3.4641016151, normal=0 -1 1.7320508076, u=1 0 0)",
        "frame Bevel(origin=0 0 -3, normal=0 0 1, u=1 0 0)",
    );
    let program = written(&flat, &tilting_mill());
    assert_eq!(sits(&program.warnings), [] as [&Warning; 0]);
    // And a machine with no table that turns.
    let program = written(&flat, &mill());
    assert_eq!(sits(&program.warnings), [] as [&Warning; 0]);
}

#[test]
fn a_slide_along_the_spindle_is_not_judged_for_a_tool_of_no_stated_length() {
    let program = written(&bevel("100 170 -220", ""), &tilting_mill());
    assert_eq!(
        program.warnings,
        [Warning::Unjudged {
            setup: "Top".to_string(),
            word: "Z".to_string(),
            tools: vec!["T1".to_string()],
        }]
    );
    // With its length stated every joint is judged, and here kept.
    let program = written(&bevel("100 170 -220", ", gauge_len=120"), &tilting_mill());
    assert_eq!(program.warnings, []);
}

#[test]
fn a_joint_taken_past_its_limit_is_warned_of_with_how_far() {
    // The setup's origin 50 under the top of the third slide's travel
    // with a tool 120 long: the spindle would be above where it stops.
    let machine = tilting_mill();
    let program = written(&bevel("100 170 -50", ", gauge_len=120"), &machine);
    let sections = bedev_machine::read(&machine, &program.text).expect("read back");
    let highest = sections
        .iter()
        .flat_map(|s| &s.moves)
        .map(|m| m.values[2])
        .fold(f64::NEG_INFINITY, f64::max);
    match program.warnings.as_slice() {
        [Warning::Past {
            line: 14,
            setup,
            word,
            turns: false,
            to,
            limit,
        }] => {
            assert_eq!((setup.as_str(), word.as_str(), *limit), ("Top", "Z", 0.0));
            // Where the program's own highest move puts the gauge line.
            assert!((to - (highest - 50.0 + 120.0)).abs() < 1e-3, "{to}");
        }
        other => panic!("{other:?}"),
    }
    // Both ends of a slide are held: the setup far along the first
    // slide, and before its start.
    let past = |sits: &str| {
        let program = written(&bevel(sits, ", gauge_len=120"), &machine);
        let said = |w: &Warning| match w {
            Warning::Past {
                word, to, limit, ..
            } => (word.clone(), *to > *limit, *limit),
            other => panic!("{other:?}"),
        };
        program.warnings.iter().map(said).collect::<Vec<_>>()
    };
    assert_eq!(past("480 170 -220"), [("X".to_string(), true, 500.0)]);
    assert_eq!(past("-20 170 -220"), [("X".to_string(), false, 0.0)]);
}

#[test]
fn what_a_program_is_warned_of_changes_none_of_its_text() {
    let machine = tilting_mill();
    let plain = written(&bevel("100 170 -50", ""), &machine);
    let long = written(&bevel("100 170 -50", ", gauge_len=120"), &machine);
    assert_ne!(plain.warnings, long.warnings);
    // What each says of itself in comments is its own: the tool's
    // `gauge_len`, and the fingerprint of a text that states it.
    let lines = |text: &str| -> Vec<String> {
        let kept = text.lines().filter(|line| !line.starts_with('('));
        kept.map(str::to_string).collect()
    };
    assert_ne!(plain.text, long.text);
    assert_eq!(lines(&plain.text), lines(&long.text));
}

#[test]
fn a_slide_the_machines_own_lines_move_to_no_stated_place_is_warned_of_once() {
    let text = bevel("100 170 -220", ", gauge_len=120");
    let own = |machine: &Machine, text: &str| -> Vec<Vec<Warning>> {
        let project = Project::read(text).expect("read");
        let planned = project.plan().expect("planned");
        let programs = project.programs(machine, &planned).expect("written");
        programs.into_iter().map(|p| p.warnings).collect()
    };
    // The machine says where its lines leave the slide they move, and
    // that place is held to the slide's limits where the file is read.
    let stated = tilting_mill();
    assert!(stated.words.stop.contains(&"G53 G00 Z0".to_string()));
    assert_eq!(stated.words.orbit_at, [("Z".to_string(), 0.0)]);
    assert_eq!(own(&stated, &text), [[]]);
    // One that does not is warned of it.
    let mut unstated = stated.clone();
    unstated.words.orbit_at.clear();
    let warned = Warning::OwnLines {
        slides: vec!["Z".to_string()],
    };
    assert_eq!(own(&unstated, &text), [[warned.clone()]]);
    // And one none of whose lines names a slide has nothing to say.
    let mut still = unstated.clone();
    still.words.stop.retain(|line| line != "G53 G00 Z0");
    still.words.ready.retain(|line| line != "G53 G00 Z0");
    assert_eq!(own(&still, &text), [[]]);
    // It is of the machine's file, so it is said with the first setup's
    // program and not again.
    let run = text.find("run Face(").expect("the run");
    let two = format!(
        "{}setup Back(offset=G55, sits=100 170 -220)
frame Flat(origin=0 0 -1, normal=0 0 1, u=1 0 0)
curve Square Loop(frame=Flat
    0 0
    60 0
    60 60
    0 60
)
surface Deck Region(loop=Square)
{}{}",
        &text[..run],
        &text[run..],
        text[run..]
            .replace("setup=Top", "setup=Back")
            .replace("on=Chamfer", "on=Deck")
    );
    assert_eq!(own(&unstated, &two), [vec![warned], vec![]]);
    assert_eq!(own(&stated, &two), [[], []]);
}

#[test]
fn a_warning_says_what_it_rests_on() {
    let sits = Warning::Sits {
        line: 14,
        setup: "Top".to_string(),
        joints: vec!["A".to_string(), "C".to_string()],
    };
    assert_eq!(
        sits.to_string(),
        "line 14: the run turns A and C and setup `Top` says `sits=0 0 0`, which is what is written where the place is not known: unless the setup's origin is there on the machine, every move with the part turned is wrong"
    );
    let past = Warning::Past {
        line: 14,
        setup: "Top".to_string(),
        word: "Z".to_string(),
        turns: false,
        to: 75.25,
        limit: 0.0,
    };
    assert_eq!(
        past.to_string(),
        "line 14: the run takes Z to 75.250 mm as the machine counts it, 75.250 mm past its limit of 0.000, if setup `Top` sits where it says and the limit is the machine's own"
    );
    let own = |slides: &[&str]| Warning::OwnLines {
        slides: slides.iter().map(|s| s.to_string()).collect(),
    };
    assert_eq!(
        own(&["Z"]).to_string(),
        "the machine's own lines move Z and it states no `orbit_at` for it, so whether they keep it within its limits is not judged"
    );
    assert_eq!(
        own(&["X", "Z"]).to_string(),
        "the machine's own lines move X and Z and it states no `orbit_at` for them, so whether they keep them within their limits is not judged"
    );
    let unjudged = Warning::Unjudged {
        setup: "Top".to_string(),
        word: "Z".to_string(),
        tools: vec!["T1".to_string(), "T3".to_string()],
    };
    assert_eq!(
        unjudged.to_string(),
        "`T1` and `T3` do not state `gauge_len`, so whether setup `Top` keeps Z within its limits is not judged"
    );
}
