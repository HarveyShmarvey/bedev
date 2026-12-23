//! The turns of the part between a setup's runs, held against what
//! holds the part, where the machine says where its slides stand while
//! it turns.

use super::*;
use bedev_verify::BodyPart;

/// A block faced from above and then bevelled along one top edge with
/// the tool square to the bevel, so that the table turns the part 30
/// degrees between the two runs.
fn faced_and_bevelled(tool: &str, fixtures: &str) -> String {
    format!(
        "\
units mm
machine \"tilting_mill.machine\"
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0{tool})
setup Top(offset=G54, sits=100 170 -220)
{fixtures}
frame Skim(origin=0 0 -1, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Skim
    0 0
    60 0
    60 60
    0 60
)
surface Deck Region(loop=Rim)
frame Bevel(origin=0 0 -3.4641016151, normal=0 -1 1.7320508076, u=1 0 0)
curve Edge Loop(frame=Bevel
    0 0
    60 0
    60 6.9282032303
    0 6.9282032303
)
surface Chamfer Region(loop=Edge)
run Face(setup=Top, tool=T1, on=Deck, stepover=6.0, stepdown=1,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
run Face(setup=Top, tool=T1, on=Chamfer, stepover=6.0, stepdown=3,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
"
    )
}

const LONG: &str = ", gauge_len=120";

/// The tilting mill with these lines after its own.
fn stating(lines: &str) -> Machine {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../bedev-oracle/cases/tilting_mill.machine"
    );
    let text = std::fs::read_to_string(file).expect("the machine's file");
    let own: String = text
        .lines()
        .filter(|line| !line.starts_with("orbit_at"))
        .map(|line| format!("{line}\n"))
        .collect();
    machine(&format!("{own}{lines}\n")).expect("a machine")
}

/// The one program of a project.
fn written(text: &str, machine: &Machine) -> (Project, Program) {
    let project = Project::read(text).expect("read");
    let planned = project.plan().expect("planned");
    let mut programs = project.programs(machine, &planned).expect("written");
    assert_eq!(programs.len(), 1);
    (project, programs.remove(0))
}

fn touches(text: &str, machine: &Machine) -> (Project, Vec<TurnTouch>) {
    let (project, program) = written(text, machine);
    let found = project.turn_touches(&program, TOLERANCE).expect("followed");
    (project, found)
}

/// The table turns with the spindle well along the first slide from
/// where the runs cut, so that what stands in the way of a turn stands
/// in the way of no run, and 30 under the top of the third.
const LOW: &str = "orbit_at X 400\norbit_at Z -30";

/// The same with the spindle at the top of the third slide.
const HIGH: &str = "orbit_at X 400\norbit_at Z 0";

/// A block 20 on a side about where the tool's tip is half way through
/// the turn between the two runs, on a machine whose slides stand as
/// `LOW` says while its table turns.
fn in_the_way() -> String {
    let machine = stating(LOW);
    let (_, program) = written(&faced_and_bevelled(LONG, ""), &machine);
    assert_eq!(program.orbits[0], Orbit::FromUnknown);
    let Orbit::Followed(poses) = &program.orbits[1] else {
        panic!("{:?}", program.orbits[1]);
    };
    assert_eq!(poses.len(), 61);
    let tip = poses[30].tip;
    format!(
        "fixture Arm Box(setup=Top, w=20, l=20, h=20, x={}, y={}, z={})",
        tip.x - 10.0,
        tip.y - 10.0,
        tip.z + 10.0
    )
}

fn turns(warnings: &[Warning]) -> Vec<&Warning> {
    let turns = |w: &&Warning| matches!(w, Warning::Turns { .. });
    warnings.iter().filter(turns).collect()
}

#[test]
fn a_fixture_in_the_way_of_a_turn_is_found_and_one_the_tool_stands_above_is_not() {
    let arm = in_the_way();
    let text = faced_and_bevelled(LONG, &arm);
    let (project, found) = touches(&text, &stating(LOW));
    let [touch] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!(
        (touch.run, touch.ends, touch.part, touch.fixture),
        (1, false, BodyPart::Flutes, 0)
    );
    // The tip comes to the middle of a block whose sides are 10 from it.
    assert!((touch.depth - 10.0).abs() < 0.05, "{touch:?}");
    let said = project.turn_touch_said(touch);
    assert!(
        said.starts_with("the turn before the run takes the tool's flutes 10.0")
            && said.contains(" mm into fixture `Arm` at ("),
        "{said}"
    );
    // The same turn made with the spindle 30 higher passes over it.
    let (_, found) = touches(&text, &stating(HIGH));
    assert_eq!(found, []);
    // No run's own path touches it, so nothing else says it, and the
    // setup's sheet counts it with the run the turn is written before.
    let planned = project.plan().expect("planned");
    let checks = Checks {
        findings: true,
        body: true,
        ..Checks::NONE
    };
    let report = project
        .report(&planned, checks, TOLERANCE)
        .expect("checked");
    for run in &report.runs {
        assert_eq!(run.findings.as_deref(), Some(&[][..]));
        assert_eq!(run.body.as_ref().expect("asked for").touches, []);
    }
    for (machine, counted) in [(stating(LOW), [0, 1]), (stating(HIGH), [0, 0])] {
        let programs = project.programs(&machine, &planned).expect("written");
        let sheets = project.sheets(&machine, &programs, &report).expect("said");
        let found: Vec<usize> = sheets[0].runs.iter().map(|run| run.findings).collect();
        assert_eq!(found, counted);
    }
}

#[test]
fn the_turn_that_ends_a_program_is_followed_as_well() {
    let arm = in_the_way();
    let text = faced_and_bevelled(LONG, &arm);
    let (project, found) = touches(&text, &stating(&format!("{LOW}\nend_at A 0")));
    let [before, ends] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!((before.run, before.ends), (1, false));
    assert_eq!((ends.run, ends.ends, ends.fixture), (1, true, 0));
    assert!((ends.depth - before.depth).abs() < 0.05, "{found:?}");
    assert!(
        project
            .turn_touch_said(ends)
            .starts_with("the turn that ends the program takes the tool's flutes "),
        "{}",
        project.turn_touch_said(ends)
    );
}

#[test]
fn turns_that_cannot_be_followed_are_warned_of_once_for_a_setup_with_fixtures() {
    let arm = in_the_way();
    // No `orbit_at`, and both the turn between the runs and the one
    // that ends the program go unjudged: said once.
    let bare = stating("end_at A 0");
    let (project, program) = written(&faced_and_bevelled(LONG, &arm), &bare);
    let unstated = Warning::Turns {
        setup: "Top".to_string(),
        tools: Vec::new(),
    };
    assert_eq!(turns(&program.warnings), [&unstated]);
    assert_eq!(
        unstated.to_string(),
        "the machine does not state `orbit_at`, so whether a tool touches a fixture of setup `Top` while the part turns or the tool moves between runs is not judged"
    );
    assert_eq!(project.turn_touches(&program, TOLERANCE), Ok(Vec::new()));
    // Nothing holds the part: nothing to judge.
    let (_, program) = written(&faced_and_bevelled(LONG, ""), &bare);
    assert_eq!(turns(&program.warnings), [] as [&Warning; 0]);
    // The machine says where, and the tool does not say how long it is.
    let (_, program) = written(&faced_and_bevelled("", &arm), &stating(LOW));
    let no_length = Warning::Turns {
        setup: "Top".to_string(),
        tools: vec!["T1".to_string()],
    };
    assert_eq!(turns(&program.warnings), [&no_length]);
    assert_eq!(
        no_length.to_string(),
        "`T1` does not state `gauge_len`, so whether a tool touches a fixture of setup `Top` while the part turns or the tool moves between runs is not judged"
    );
    // Both said, nothing is warned of.
    let stated = stating(LOW);
    let (_, program) = written(&faced_and_bevelled(LONG, &arm), &stated);
    assert_eq!(turns(&program.warnings), [] as [&Warning; 0]);
}

/// The project with one of its two runs: the bevel, or the face.
fn one_run(fixtures: &str, bevel: bool) -> String {
    let text = faced_and_bevelled(LONG, fixtures);
    let (first, rest) = text
        .split_once("run Face(setup=Top, tool=T1, on=Deck")
        .expect("two runs");
    let (face, second) = rest.split_once("run Face").expect("the second");
    match bevel {
        true => format!("{first}run Face{second}"),
        false => format!("{first}run Face(setup=Top, tool=T1, on=Deck{face}"),
    }
}

#[test]
fn the_turn_that_begins_a_program_is_said_not_to_be_judged_once() {
    // Where the table stands when a program begins is not known, so
    let arm = in_the_way();
    // the turn to the first run's angle cannot be followed; nor can the
    // move across after it, since nothing says where the second slide
    // stands.
    let begins = Warning::FirstTurn {
        setup: "Top".to_string(),
        and_move: true,
    };
    let firsts = |warnings: &[Warning]| -> Vec<Warning> {
        let first = |w: &&Warning| matches!(w, Warning::FirstTurn { .. });
        warnings.iter().filter(first).cloned().collect()
    };
    let (project, program) = written(&one_run(&arm, true), &stating(LOW));
    assert_eq!(program.orbits, [Orbit::FromUnknown]);
    assert_eq!(program.orbit_ends, Orbit::Still);
    assert_eq!(firsts(&program.warnings), std::slice::from_ref(&begins));
    assert_eq!(turns(&program.warnings), [] as [&Warning; 0]);
    assert_eq!(project.turn_touches(&program, TOLERANCE), Ok(Vec::new()));
    assert_eq!(
        begins.to_string(),
        "the turn that begins the program and the move to its first run are made from where the joints then stand, which the program does not know, so whether a tool touches a fixture of setup `Top` during them is not judged"
    );
    // With every slide named only the turn is made from nowhere known.
    let named = stating(&format!("{LOW}\norbit_at Y 200"));
    let (_, program) = written(&one_run(&arm, true), &named);
    let turn = Warning::FirstTurn {
        setup: "Top".to_string(),
        and_move: false,
    };
    assert_eq!(firsts(&program.warnings), std::slice::from_ref(&turn));
    assert_eq!(
        turn.to_string(),
        "the turn that begins the program is made from where the joints then stand, which the program does not know, so whether a tool touches a fixture of setup `Top` during it is not judged"
    );
    // It is said once, with the turns after it followed, and of a run
    // cut with the table at nothing as well, since the table may stand
    // anywhere before it.
    let (_, program) = written(&faced_and_bevelled(LONG, &arm), &stating(LOW));
    assert_eq!(firsts(&program.warnings), std::slice::from_ref(&begins));
    let (_, program) = written(&one_run(&arm, false), &stating(LOW));
    assert_eq!(firsts(&program.warnings), std::slice::from_ref(&begins));
    // A machine that states no `orbit_at` is said to state none, once,
    // and that says it of this turn too.
    let (_, program) = written(&one_run(&arm, true), &stating(""));
    assert_eq!(firsts(&program.warnings), []);
    assert_eq!(
        turns(&program.warnings),
        [&Warning::Turns {
            setup: "Top".to_string(),
            tools: Vec::new(),
        }]
    );
    // Nothing holds the part, or nothing turns it: nothing to say.
    let (_, program) = written(&one_run("", true), &stating(LOW));
    assert_eq!(firsts(&program.warnings), []);
    let mut flat = mill();
    flat.words.orbit_at = vec![("Z".to_string(), 0.0)];
    for machine in [mill(), flat] {
        let (_, program) = written(&one_run(&arm, false), &machine);
        assert_eq!(firsts(&program.warnings), []);
        assert_eq!(turns(&program.warnings), [] as [&Warning; 0]);
    }
}

#[test]
fn saying_where_the_slides_stand_changes_no_line_of_a_program_but_its_fingerprint() {
    let text = faced_and_bevelled(LONG, "");
    let (_, plain) = written(&text, &stating(""));
    let (_, stated) = written(&text, &stating(LOW));
    let lines = |text: &str| -> Vec<String> {
        let kept = text.lines().filter(|line| !line.starts_with('('));
        kept.map(str::to_string).collect()
    };
    assert_eq!(lines(&plain.text), lines(&stated.text));
    assert_ne!(plain.text, stated.text);
}

/// The tilting mill as its file has it: the spindle at the top of the
/// third slide while the table turns, and the other two slides where the
/// run before left them.
const TOP: &str = "orbit_at Z 0";

/// The poses a move is followed between.
fn followed(made: &Reposition) -> [Pose; 2] {
    match made {
        Reposition::Followed(poses) => *poses,
        other => panic!("{other:?}"),
    }
}

/// A block 8 on a side, in setup `Top`, about a point.
fn block(at: P3) -> String {
    format!(
        "fixture Clamp Box(setup=Top, w=8, l=8, h=8, x={}, y={}, z={})",
        at.x - 4.0,
        at.y - 4.0,
        at.z + 4.0
    )
}

#[test]
fn a_fixture_in_the_way_of_a_move_to_or_from_a_run_is_found_and_one_beside_it_is_not() {
    let machine = stating(TOP);
    let (_, bare) = written(&faced_and_bevelled(LONG, ""), &machine);
    let [first, second] = &bare.repositions[..] else {
        panic!("{:?}", bare.repositions);
    };
    for (made, of) in [
        (&first.clear, (0, true, During::Clear)),
        (&second.across, (1, false, During::Across)),
        (&second.to_first, (1, false, During::ToFirst)),
        (&second.clear, (1, true, During::Clear)),
    ] {
        let [from, to] = followed(made);
        let middle = from.tip + (to.tip - from.tip) * 0.5;
        let text = faced_and_bevelled(LONG, &block(middle));
        let (project, found) = touches(&text, &machine);
        let is = |touch: &&TurnTouch| (touch.run, touch.ends, touch.during) == of;
        let touch = found.iter().find(is);
        let touch = touch.unwrap_or_else(|| panic!("{of:?}: {found:?}"));
        // The tip goes through the middle of a block, whose sides are 4
        // from it.
        assert_eq!((touch.part, touch.fixture), (BodyPart::Flutes, 0));
        assert!((touch.depth - 4.0).abs() < 0.05, "{touch:?}");
        let said = project.turn_touch_said(touch);
        let begins = match of.2 {
            During::Clear => "the move clear of the run takes the tool's flutes ",
            During::Across => "the move across before the run takes the tool's flutes ",
            During::ToFirst => "the move to the run's first pose takes the tool's flutes ",
            During::Turn => unreachable!(),
        };
        assert!(said.starts_with(begins), "{said}");
        // Beside the block by more than its half and the tool's radius
        // the move is clear of it.
        let beside = from.axis.cross(to.tip - from.tip);
        let across = beside.unit().unwrap_or(V3::X);
        let text = faced_and_bevelled(LONG, &block(middle + across * 15.0));
        let (_, found) = touches(&text, &machine);
        assert_eq!(found.iter().find(is), None, "{of:?}");
    }
}

#[test]
fn a_part_gripped_low_is_turned_and_come_to_with_nothing_found() {
    let jaws = "\
fixture Front Box(setup=Top, w=60, l=20, h=20, x=0, y=-20, z=-12)
fixture Behind Box(setup=Top, w=60, l=20, h=20, x=0, y=60, z=-12)";
    let (_, found) = touches(&faced_and_bevelled(LONG, jaws), &stating(TOP));
    assert_eq!(found, []);
}

#[test]
fn a_case_with_fixtures_in_two_setups_has_no_touch_between_its_runs() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");
    let read = |name: &str| std::fs::read_to_string(format!("{dir}/{name}")).expect("a case");
    let text = read("side_slot_fixtures.part")
        .replace("dia=6.0)", "dia=6.0, gauge_len=100)")
        .replace("dia=3.0)", "dia=3.0, gauge_len=80)")
        .replace("sits=0 0 0", "sits=300 200 -300");
    let project = Project::read(&text).expect("read");
    let planned = project.plan().expect("planned");
    let mut flat = mill();
    flat.words.orbit_at = vec![("Z".to_string(), 0.0)];
    for machine in [
        flat,
        machine(&read("vmc_a.machine")).expect("a machine"),
        stating(TOP),
    ] {
        let programs = project.programs(&machine, &planned).expect("written");
        assert_eq!(programs.len(), 2);
        for program in &programs {
            for of in &program.repositions {
                assert!(matches!(of.to_first, Reposition::Followed(_)), "{of:?}");
                assert!(matches!(of.clear, Reposition::Followed(_)), "{of:?}");
            }
            let found = project.turn_touches(program, TOLERANCE).expect("followed");
            assert_eq!(found, []);
        }
    }
}

/// What a program is warned of its moves and turns between runs.
fn between_runs(warnings: &[Warning]) -> Vec<String> {
    let between = |w: &&Warning| !matches!(w, Warning::Past { .. } | Warning::Unjudged { .. });
    let said = warnings.iter().filter(between);
    said.map(ToString::to_string).collect()
}

#[test]
fn moves_that_cannot_be_followed_are_warned_of_once_for_each_reason() {
    let arm = in_the_way();
    let both = faced_and_bevelled(LONG, &arm);
    // Two slides go to where they stand, in an order nothing says.
    let (_, program) = written(&both, &stating(LOW));
    for of in &program.repositions {
        assert_eq!(of.clear, Reposition::NoOrder);
    }
    let order = |said: &String| said.contains("which goes first");
    let warned = between_runs(&program.warnings);
    assert_eq!(warned.len(), 2, "{warned:?}");
    assert_eq!(
        warned.iter().filter(|said| order(said)).collect::<Vec<_>>(),
        ["the machine states `orbit_at` for X and Z and not which goes first, so whether a tool touches a fixture of setup `Top` as it is taken clear of a run is not judged"]
    );
    // One slide does: only what begins the program is not judged.
    let (_, program) = written(&both, &stating(TOP));
    let warned = between_runs(&program.warnings);
    assert_eq!(warned.len(), 1, "{warned:?}");
    assert!(warned[0].starts_with("the turn that begins the program and the move"));
    // A tool of no stated length, on a table that turns between no runs.
    let short = one_run(&arm, false).replace(LONG, "");
    let (_, program) = written(&short, &stating(TOP));
    let warned = between_runs(&program.warnings);
    assert_eq!(warned.len(), 2, "{warned:?}");
    assert_eq!(
        warned[1],
        "`T1` does not state `gauge_len`, so whether a tool touches a fixture of setup `Top` while it moves between runs is not judged"
    );
    // With nothing that turns there is no first turn, and still a first
    // move, from where the first two slides are not known to stand.
    let mut flat = mill();
    flat.words.orbit_at = vec![("Z".to_string(), 0.0)];
    let (_, program) = written(&one_run(&arm, false), &flat);
    assert_eq!(
        between_runs(&program.warnings),
        ["the move that begins the program is made from where the slides then stand, which the program does not know, so whether a tool touches a fixture of setup `Top` during it is not judged"]
    );
    // One that does not say where its slides stand is said not to, once
    // for all the moves, and of no turn.
    let (project, program) = written(&one_run(&arm, false), &mill());
    let unstated = Warning::Moves {
        setup: "Top".to_string(),
        tools: Vec::new(),
    };
    assert_eq!(program.warnings, std::slice::from_ref(&unstated));
    assert_eq!(
        unstated.to_string(),
        "the machine does not state `orbit_at`, so whether a tool touches a fixture of setup `Top` while it moves between runs is not judged"
    );
    assert_eq!(project.turn_touches(&program, TOLERANCE), Ok(Vec::new()));
    // Nothing holds the part: nothing to judge.
    for machine in [stating(LOW), stating(TOP), flat, mill()] {
        let (_, program) = written(&one_run("", false), &machine);
        assert_eq!(between_runs(&program.warnings), [] as [String; 0]);
    }
}
