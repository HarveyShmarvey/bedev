//! A part held more than one way: setups that turn it, the stock carried
//! from one to the next, the program that stops between them and the
//! program written for each.

use super::*;
use bedev_machine::EmitError;

/// A block with a pocket cut from its top, then turned over about its x
/// axis and a pocket cut from its back.
pub(super) const FLIPPED: &str = "\
units mm
machine \"mill.machine\"
stock Box(w=60, l=40, h=20, x=0, y=0, z=0)
tool T5 Endmill(dia=6.0)
setup Top(offset=G54, sits=0 0 0)
setup Back(offset=G55, sits=0 0 0, x=1 0 0, z=0 0 -2)
frame Upper(origin=0 0 -5, normal=0 0 1, u=1 0 0)
curve Front Loop(frame=Upper
    10 10
    30 10
    30 30
    10 30
)
surface Pit Region(loop=Front)
frame Lower(origin=0 0 -15, normal=0 0 -1, u=1 0 0)
curve Rear Loop(frame=Lower
    30 -30
    50 -30
    50 -10
    30 -10
)
surface Well Region(loop=Rear)
run Pocket(setup=Top, tool=T5, floor=Pit, stepover=3.0, direction=climb, entry=plunge,
           stepdown=5, feed=800, plunge=300, lift=5, spindle=3000, coolant=off)
run Pocket(setup=Back, tool=T5, floor=Well, stepover=3.0, direction=climb, entry=plunge,
           stepdown=5, feed=800, plunge=300, lift=5, spindle=3000, coolant=off)
";

/// The mill with a line that stops its program for the part to be moved.
fn stopping_mill() -> Machine {
    let mut mill = mill();
    mill.words.setup_change = vec!["M00".to_string()];
    mill
}

fn fault(from: &str, to: &str) -> Option<(usize, Fault)> {
    assert!(FLIPPED.contains(from), "{from}");
    Project::read(&FLIPPED.replacen(from, to, 1))
        .err()
        .map(|e| (e.line, e.fault))
}

#[test]
fn a_setup_says_how_the_part_is_turned_or_says_nothing_of_it() {
    let project = Project::read(FLIPPED).expect("read");
    assert_eq!(project.setups.len(), 2);
    assert_eq!(project.setups[0].turned, None);
    // Directions of any length are unit ones, and the third is square to
    // both.
    assert_eq!(
        project.setups[1].turned,
        Some(Turned {
            x: V3::X,
            y: V3::new(0.0, -1.0, 0.0),
            z: V3::new(0.0, 0.0, -1.0),
        })
    );
    assert_eq!((project.runs[0].setup, project.runs[1].setup), (0, 1));
    // One direction alone does not say how the part is turned.
    assert_eq!(fault(", z=0 0 -2", ""), Some((6, Fault::Missing("z"))));
    assert_eq!(fault(" x=1 0 0,", ""), Some((6, Fault::Missing("x"))));
    assert_eq!(fault("z=0 0 -2", "z=0 0 0"), Some((6, Fault::Turned)));
    assert_eq!(fault("z=0 0 -2", "z=1 0 -2"), Some((6, Fault::Turned)));
    assert_eq!(fault("z=0 0 -2", "z=3 0 0"), Some((6, Fault::Turned)));
    assert_eq!(fault("z=0 0 -2", "z=down"), Some((6, Fault::Value("z"))));
    assert_eq!(
        fault("setup Back", "setup Top"),
        Some((6, Fault::Named("Top".to_string())))
    );
    assert_eq!(
        fault("setup=Back", "setup=Side"),
        Some((
            25,
            Fault::NoSuch {
                what: "setup",
                name: "Side".to_string()
            }
        ))
    );
    // A direction a hair from square is squared up, as a frame's is.
    let near = FLIPPED.replace("x=1 0 0", "x=1 0 0.0000001");
    let turned = Project::read(&near).expect("read").setups[1].turned;
    let turned = turned.expect("turned");
    assert!((turned.x - V3::X).length() < 1e-12);
    assert!(turned.x.dot(turned.z).abs() < 1e-15);
}

#[test]
fn a_pose_turned_onto_the_machine_and_back_is_the_pose() {
    let text = FLIPPED.replace("x=1 0 0, z=0 0 -2", "x=0.6 0 -0.8, z=0.8 0 0.6");
    let project = Project::read(&text).expect("read");
    let pose = Pose {
        tip: P3::new(12.5, -7.25, 3.125),
        axis: V3::new(0.0, 0.6, 0.8),
    };
    for setup in &project.setups {
        let seen = setup.on_machine(&pose);
        let back = setup.on_part(&seen);
        assert!((back.tip - pose.tip).length() < 1e-12);
        assert!((back.axis - pose.axis).length() < 1e-12);
        assert!((seen.axis.length() - 1.0).abs() < 1e-12);
    }
    assert_eq!(project.setups[0].on_machine(&pose), pose);
    // The part's x axis is where the setup says it is.
    let along_x = Pose {
        tip: P3::new(10.0, 0.0, 0.0),
        axis: V3::X,
    };
    let seen = project.setups[1].on_machine(&along_x);
    assert!((seen.tip - P3::new(6.0, 0.0, -8.0)).length() < 1e-12);
    assert!((seen.axis - V3::new(0.6, 0.0, -0.8)).length() < 1e-12);
}

#[test]
fn a_part_cut_from_the_top_and_turned_over_keeps_its_stock_and_is_checked_whole() {
    let project = Project::read(FLIPPED).expect("read");
    let planned = project.plan().expect("planned");
    assert_eq!(planned.len(), 2);
    // Both paths are in the part's frame: the second stands along the
    // part's own -z, under the block.
    let down = V3::new(0.0, 0.0, -1.0);
    assert!(planned[0].path.steps.iter().all(|s| s.pose.axis == V3::Z));
    assert!(planned[1].path.steps.iter().all(|s| s.pose.axis == down));
    assert_eq!(planned[1].path.setup, SetupId(1));
    let tips = |n: usize| planned[n].path.steps.iter().map(|s| s.pose.tip.z);
    assert!(tips(0).all(|z| z >= -5.0 - 1e-9));
    assert!(tips(1).all(|z| z <= -15.0 + 1e-9));
    // The stock the second run starts from is the stock the first left,
    // and what it leaves shows both cuts.
    let pit = P3::new(20.0, 20.0, -2.5);
    let well = P3::new(40.0, 20.0, -17.5);
    let between = P3::new(30.0, 20.0, -10.0);
    let blank = project.stock().expect("stock");
    assert!(blank.material_at(pit) && blank.material_at(well));
    assert!(!planned[0].after.material_at(pit) && planned[0].after.material_at(well));
    assert!(!planned[1].after.material_at(pit) && !planned[1].after.material_at(well));
    assert!(planned[1].after.material_at(between));
    // Checked against the one finished part, nothing is found, and
    // nothing is left standing.
    let found = project.check(&planned, 0.01).expect("checked");
    assert!(found.iter().all(|f| f.is_empty()), "{found:?}");
    let report = project.report(&planned, Checks::ALL, 0.01).expect("report");
    assert!(report.runs.iter().all(|r| r.findings == Some(Vec::new())));
    assert!(project.finished(pit) > 0.0 && project.finished(well) > 0.0);
    assert!(project.finished(between) < 0.0);
    // The runs after a kept one are planned from the stock it left.
    let again = project
        .plan_from(vec![planned[0].clone()])
        .expect("planned");
    assert_eq!(again[1].path, planned[1].path);
}

#[test]
fn the_program_stops_between_setups_and_reads_back_to_the_poses_the_machine_sees() {
    let project = Project::read(FLIPPED).expect("read");
    let planned = project.plan().expect("planned");
    let mill = stopping_mill();
    let (program, wrote) = project.program_lines(&mill, &planned).expect("written");
    let lines: Vec<&str> = program.lines().collect();
    // The stop stands between the two runs' lines and belongs to
    // neither.
    assert_eq!(wrote.len(), 2);
    assert_eq!(wrote[1].first, wrote[0].last + 2);
    assert_eq!(lines[wrote[0].last - 1], "M05");
    assert_eq!(lines[wrote[0].last], "M00");
    assert_eq!(lines[wrote[1].first - 1], "T5 M06");
    assert_eq!(lines[wrote[1].first], "G55");
    assert_eq!(lines.iter().filter(|l| **l == "M00").count(), 1);
    assert_eq!(lines[wrote[1].last], "M30");
    // Read back section by section, the program puts the tool where each
    // setup shows the machine its path, with the tool along the spindle.
    let sections = bedev_machine::read(&mill, &program).expect("read back");
    assert_eq!(sections.len(), 2);
    assert_eq!((sections[0].moved, sections[1].moved), (false, true));
    assert_eq!((sections[0].offset, sections[1].offset), (0, 1));
    for ((section, cut), run) in sections.iter().zip(&planned).zip(&project.runs) {
        let setup = &project.setups[run.setup];
        assert_eq!(section.moves.len(), cut.path.steps.len());
        for (m, s) in section.moves.iter().zip(&cut.path.steps) {
            let pose = mill.pose(&m.values, setup.sits);
            let seen = setup.on_machine(&s.pose);
            assert!((pose.tip - seen.tip).length() < 2e-3);
            assert_eq!(pose.axis, mill.spindle);
            assert_eq!(seen.axis, mill.spindle);
            let back = setup.on_part(&pose);
            assert!((back.tip - s.pose.tip).length() < 2e-3);
        }
    }
    // Turned over about x, the well is cut at the part's y and z
    // mirrored: the tool goes down to 15 below the back, which is up.
    let deepest = sections[1]
        .moves
        .iter()
        .map(|m| m.values[2])
        .fold(f64::INFINITY, f64::min);
    assert!((deepest - 15.0).abs() < 1e-9, "{deepest}");
    assert!(sections[1].moves.iter().all(|m| m.values[1] <= 0.0));
    // The same text gives the same program.
    assert_eq!(project.program(&mill, &planned).as_ref(), Ok(&program));
}

#[test]
fn each_setup_has_a_program_of_its_own_that_reads_back_to_its_runs_poses() {
    let project = Project::read(FLIPPED).expect("read");
    let planned = project.plan().expect("planned");
    // A machine with no line to stop for the part to be moved writes a
    // program for each setup, and one that has the line writes the same:
    // no program moves the part.
    let programs = project.programs(&mill(), &planned).expect("written");
    assert_eq!(
        project.programs(&stopping_mill(), &planned),
        Ok(programs.clone())
    );
    assert_eq!(programs.len(), 2);
    assert_eq!((programs[0].setup, programs[1].setup), (0, 1));
    assert_eq!(
        (programs[0].runs.clone(), programs[1].runs.clone()),
        (0..1, 1..2)
    );
    let mill = mill();
    for program in &programs {
        let setup = &project.setups[program.setup];
        let lines: Vec<&str> = program.text.lines().collect();
        assert_eq!(lines[0], "%");
        assert_eq!(lines.last(), Some(&"M30"));
        assert!(!lines.contains(&"M00"));
        assert_eq!(program.lines.len(), program.runs.len());
        let sections = bedev_machine::read(&mill, &program.text).expect("read back");
        assert_eq!(sections.len(), program.runs.len());
        for ((section, run), wrote) in sections
            .iter()
            .zip(program.runs.clone())
            .zip(&program.lines)
        {
            assert!(!section.moved);
            assert_eq!(project.setups[project.runs[run].setup].name, setup.name);
            assert_eq!(section.offset, program.setup);
            let steps = &planned[run].path.steps;
            assert_eq!(section.moves.len(), steps.len());
            assert_eq!(wrote.steps.len(), steps.len());
            for ((m, s), at) in section.moves.iter().zip(steps).zip(&wrote.steps) {
                let back = setup.on_part(&mill.pose(&m.values, setup.sits));
                assert!((back.tip - s.pose.tip).length() < 2e-3);
                assert!((back.axis - s.pose.axis).length() < 1e-9);
                // A step's line is a move: a word for one, or a joint.
                let moves = |word: &str| lines[at - 1].starts_with(word);
                assert!(
                    ["G0", "X", "Y", "Z"].into_iter().any(moves),
                    "{}",
                    lines[at - 1]
                );
            }
        }
    }
    // Cut where the one program stops for the part to be moved, the
    // program that holds both setups is the two, each given the
    // machine's first or last lines it lacks.
    let (whole, wrote) = project
        .program_lines(&stopping_mill(), &planned)
        .expect("written");
    let (before, after) = whole.split_once("M00\n").expect("a stop");
    let (start, end) = ("%\n", "M30\n");
    assert_eq!(programs[0].text, format!("{before}{end}"));
    assert_eq!(programs[1].text, format!("{start}{after}"));
    assert_eq!(programs[0].lines[0], wrote[0]);
    assert_eq!(programs[1].lines[0].first, 2);
}

#[test]
fn a_project_with_one_setup_has_the_one_program_it_had() {
    let project = Project::read(POCKET).expect("read");
    let planned = project.plan().expect("planned");
    let (text, lines) = project.program_lines(&mill(), &planned).expect("written");
    let programs = project.programs(&mill(), &planned).expect("written");
    assert_eq!(programs.len(), 1);
    let one = &programs[0];
    assert_eq!((one.setup, one.runs.clone()), (0, 0..1));
    assert_eq!((&one.text, &one.lines), (&text, &lines));
    assert_eq!(
        project.programs(&mill(), &[]),
        Err(ProgramError::Paths { runs: 1, paths: 0 })
    );
}

#[test]
fn a_setup_the_part_comes_back_to_is_refused_by_the_run_that_comes_back() {
    let back = format!(
        "{FLIPPED}run Pocket(setup=Top, tool=T5, floor=Pit, stepover=3.0, direction=climb, entry=plunge,
           stepdown=5, feed=800, plunge=300, lift=5, spindle=3000, coolant=off)
"
    );
    let project = Project::read(&back).expect("read");
    let planned = project.plan().expect("planned");
    assert_eq!(
        project.programs(&mill(), &planned),
        Err(ProgramError::Returns {
            line: 27,
            setup: "Top".to_string()
        })
    );
    // One program with a stop between setups still cuts them in order.
    assert!(project.program(&stopping_mill(), &planned).is_ok());
}

#[test]
fn a_fault_in_a_setups_program_names_the_run_among_the_projects() {
    let unturned = FLIPPED.replace(", x=1 0 0, z=0 0 -2", "");
    let project = Project::read(&unturned).expect("read");
    let planned = project.plan().expect("planned");
    assert_eq!(
        project.programs(&mill(), &planned),
        Err(ProgramError::Emit(EmitError::Axis { path: 1, step: 0 }))
    );
}

#[test]
fn a_program_that_changes_setups_is_refused_on_a_machine_that_cannot_stop_for_it() {
    let project = Project::read(FLIPPED).expect("read");
    let planned = project.plan().expect("planned");
    assert_eq!(
        project.program(&mill(), &planned),
        Err(ProgramError::SetupChange {
            line: 25,
            setup: "Back".to_string()
        })
    );
    // Runs of one setup need no stop: what is refused then is the tool
    // pointing up from under a part that was never turned over.
    let one = FLIPPED.replace("setup=Back", "setup=Top");
    let one = Project::read(&one).expect("read");
    let planned = one.plan().expect("planned");
    assert_eq!(
        one.program(&mill(), &planned).err(),
        Some(ProgramError::Emit(EmitError::Axis { path: 1, step: 0 }))
    );
}

#[test]
fn a_part_turned_a_way_the_machine_cannot_hold_the_tool_is_refused_by_name() {
    // Not turned over, the second run's tool would point up from under
    // the part.
    let unturned = FLIPPED.replace(", x=1 0 0, z=0 0 -2", "");
    let project = Project::read(&unturned).expect("read");
    let planned = project.plan().expect("planned");
    assert_eq!(
        project.program(&stopping_mill(), &planned),
        Err(ProgramError::Emit(EmitError::Axis { path: 1, step: 0 }))
    );
    // Stood on its side instead, it is no better.
    let side = FLIPPED.replace("x=1 0 0, z=0 0 -2", "x=1 0 0, z=0 1 0");
    let project = Project::read(&side).expect("read");
    assert_eq!(
        project.program(&stopping_mill(), &planned),
        Err(ProgramError::Emit(EmitError::Axis { path: 1, step: 0 }))
    );
}

#[test]
fn a_setup_that_says_the_parts_directions_are_the_machines_writes_what_one_that_says_nothing_does()
{
    let plain = Project::read(POCKET).expect("read");
    let said = POCKET.replace("sits=1 2 3", "sits=1 2 3, x=5 0 0, z=0 0 1");
    let said = Project::read(&said).expect("read");
    assert!(said.setups[0].turned.is_some());
    let planned = plain.plan().expect("planned");
    assert_eq!(said.plan().expect("planned")[0].path, planned[0].path);
    assert_eq!(
        said.program(&mill(), &planned),
        plain.program(&mill(), &planned)
    );
}

#[test]
fn a_run_is_not_kept_when_its_setup_is_another_or_holds_the_part_another_way() {
    let old = Project::read(FLIPPED).expect("read");
    let same = |text: &str| kept_runs(&old, &Project::read(text).expect("read"));
    assert_eq!(same(FLIPPED), 2);
    assert_eq!(same(&FLIPPED.replace("z=0 0 -2", "z=0 0 -1")), 2);
    assert_eq!(
        same(&FLIPPED.replace("x=1 0 0, z=0 0 -2", "x=-1 0 0, z=0 0 -1")),
        1
    );
    assert_eq!(same(&FLIPPED.replace(", x=1 0 0, z=0 0 -2", "")), 1);
    assert_eq!(same(&FLIPPED.replace("offset=G55", "offset=G56")), 1);
    assert_eq!(same(&FLIPPED.replace("offset=G54", "offset=G56")), 0);
    assert_eq!(same(&FLIPPED.replace("setup=Back", "setup=Top")), 1);
}

#[test]
fn a_setup_says_where_its_program_says_again_what_is_in_force() {
    use crate::Restate;
    // Two runs in one setup with one tool.
    let run = "run Pocket(setup=Top, tool=T5, floor=Pit, stepover=3.0, direction=climb, \
               entry=plunge, stepdown=5, feed=800, plunge=300, lift=5, spindle=3000, coolant=off)\n";
    let head = FLIPPED.split("run Pocket").next().expect("a head");
    let twice = format!("{head}{run}{run}");
    let with = |more: &str| twice.replacen("sits=0 0 0)", &format!("sits=0 0 0{more})"), 1);
    let said = |more: &str| {
        Project::read(&with(more))
            .map(|project| (project.setups[0].restate, project.setups[1].restate))
            .map_err(|e| (e.line, e.fault))
    };
    // A setup that does not say has everything said again at each run.
    assert_eq!(said(""), Ok((Restate::Run, Restate::Run)));
    for (word, restate) in [
        ("line", Restate::Line),
        ("run", Restate::Run),
        ("tool", Restate::Tool),
        ("never", Restate::Never),
    ] {
        let read = said(&format!(", restate={word}"));
        assert_eq!(read, Ok((restate, Restate::Run)), "{word}");
    }
    for wrong in ["", "tool run", "always", "offset", "on"] {
        let read = said(&format!(", restate={wrong}"));
        assert_eq!(read, Err((5, Fault::Value("restate"))), "{wrong}");
    }
    let mill = mill();
    let program = |more: &str| {
        let project = Project::read(&with(more)).expect("read");
        let planned = project.plan().expect("planned");
        project.program(&mill, &planned).expect("written")
    };
    let count = |text: &str, line: &str| text.lines().filter(|l| *l == line).count();
    let moves = |text: &str| text.lines().filter(|l| l.starts_with("G01 ")).count();
    let whole = program("");
    assert_eq!(whole, program(", restate=run"));
    assert_eq!((count(&whole, "T5 M06"), count(&whole, "G54")), (2, 2));
    for less in [", restate=tool", ", restate=never"] {
        let less = program(less);
        assert_eq!((count(&less, "T5 M06"), count(&less, "G54")), (1, 1));
        // The spindle is started for each run, and the tool is taken
        // clear between them.
        assert_eq!(count(&less, "S3000 M03"), count(&whole, "S3000 M03"));
        assert_eq!(count(&less, "G53 G00 Z0"), count(&whole, "G53 G00 Z0"));
    }
    // Said again at every line, every cut holds its word; said again at
    // every run, only the cut after a move that does not cut does.
    let every = program(", restate=line");
    assert_eq!((count(&every, "T5 M06"), count(&every, "G54")), (2, 2));
    assert!(moves(&whole) < moves(&every), "{whole}");
    assert!(whole.len() < every.len());
    // Each reads back to the same tools, work offsets and moves.
    let read = |text: &str| bedev_machine::read(&mill, text).expect("read back");
    for more in [", restate=line", ", restate=tool", ", restate=never"] {
        assert_eq!(read(&program(more)), read(&whole), "{more}");
    }
}
