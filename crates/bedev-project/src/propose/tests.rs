use super::*;
use crate::machine;
use bedev_ops::OpsError;

mod holes;
mod places;

/// A mill with three slides, wide enough for anything here.
const MILL: &str = "\
units mm
spindle 0 0 1
joint X Linear(carries=tool, direction=1 0 0, min=-1000, max=1000)
joint Y Linear(carries=tool, direction=0 1 0, min=-1000, max=1000)
joint Z Linear(carries=tool, direction=0 0 1, min=-1000, max=1000)
decimals 3
rapid G00
feed G01
feed_rate F
offsets G54 G55
start \"%\"
ready \"M06 T{tool}\"
ready \"{offset}\"
ready \"M03 S{speed}\"
coolant \"M08\"
setup_change \"M00\"
stop \"M05\"
end \"%\"
";

/// A block 10 high with its top 2 above the part: a face over all of it,
/// a pocket 4 deep with corners rounded to 5, its walls, and two holes
/// alike through the part and one 5 across that no drill is.
const PART: &str = "\
units mm
stock Box(w=60, l=40, h=12, x=0, y=0, z=12)
setup Top(offset=G54, sits=0 0 0)

frame Over(origin=0 0 10, normal=0 0 1, u=1 0 0)
curve Past Loop(frame=Over
    -1 -1
    61 -1
    61 41
    -1 41
)
surface Top Region(loop=Past)

frame Deep(origin=0 0 6, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deep
    15 10
    40 10
    arc 40 15 ccw
    45 15
    45 25
    arc 40 25 ccw
    40 30
    15 30
    arc 15 25 ccw
    10 25
    10 15
    arc 15 15 ccw
)
surface Floor Region(loop=Rim)
surface Walls Extrude(loop=Rim, low=0, high=4, side=inside)

frame Mouth(origin=0 0 10, normal=0 0 1, u=1 0 0)
curve H1 Circle(frame=Mouth, centre=5 5, dia=4)
curve H2 Circle(frame=Mouth, centre=55 5, dia=4)
curve H3 Circle(frame=Mouth, centre=55 35, dia=5)
surface H1Walls Extrude(loop=H1, low=-12, high=0, side=inside)
surface H2Walls Extrude(loop=H2, low=-12, high=0, side=inside)
surface H3Walls Extrude(loop=H3, low=-12, high=0, side=inside)
";

const LIBRARY: &str = "\
units mm
tool T1 Endmill(dia=12, flute_len=30)
tool T2 Endmill(dia=8, flute_len=30)
tool T3 Drill(dia=4, point=118, flute_len=30)
preset Facing Face(tool=Endmill, stepover=6, stepdown=3, feed=1000, plunge=300, lift=5, spindle=8000, coolant=on)
preset Clearing Pocket(tool=Endmill, stepover=3, stepdown=2, leave=0.2, direction=climb, entry=ramp, ramp=3, chord=0.005, feed=800, plunge=300, lift=5, spindle=8000, coolant=on)
preset Floor Pocket(tool=Endmill, stepover=3, stepdown=4, direction=climb, entry=ramp, ramp=3, chord=0.005, feed=600, plunge=300, lift=5, spindle=8000, coolant=on)
preset Walls Side(tool=Endmill, stepdown=4, direction=climb, chord=0.005, feed=600, plunge=300, lift=5, spindle=8000, coolant=on)
preset Holes Drill(tool=Drill, feed=150, lift=5, spindle=2500, coolant=on)
";

fn asked(scope: Scope) -> Asked {
    Asked {
        scope,
        material: None,
    }
}

fn proposed_with(text: &str, library: &str, asked: &Asked) -> Result<Proposal, ProposeError> {
    let mill = machine(MILL).unwrap();
    propose(text, &mill, &Library::read(library).unwrap(), asked)
}

fn proposed(text: &str, library: &str) -> Proposal {
    proposed_with(text, library, &asked(Scope::Project)).unwrap()
}

/// What is left out, by name.
fn why<'a>(proposal: &'a Proposal, name: &str) -> Option<&'a Skip> {
    proposal
        .skipped
        .iter()
        .find(|s| s.name == name)
        .map(|s| &s.why)
}

#[test]
fn a_part_is_faced_pocketed_walled_and_drilled_with_what_the_library_keeps() {
    let proposal = proposed(PART, LIBRARY);
    assert_eq!(
        proposal.tools,
        [
            "tool T1 Endmill(dia=12, flute_len=30)",
            "tool T2 Endmill(dia=8, flute_len=30)",
            "tool T3 Drill(dia=4, point=118, flute_len=30)",
        ]
    );
    let runs: Vec<(&str, &str, &str)> = proposal
        .runs
        .iter()
        .map(|r| (r.kind, r.preset.as_str(), r.surfaces[0].as_str()))
        .collect();
    assert_eq!(
        runs,
        [
            ("Face", "Facing", "Top"),
            ("Pocket", "Clearing", "Floor"),
            ("Pocket", "Floor", "Floor"),
            ("Side", "Walls", "Walls"),
            ("Drill", "Holes", "H1Walls"),
        ]
    );
    // The widest end mill faces; the pocket's arcs of radius 5 take one
    // no wider than 10.
    assert!(proposal.runs[0].text.contains("tool=T1"));
    assert!(proposal.runs[1].text.contains("tool=T2"));
    // Its floor's arcs need a chord, and the facing has none to need.
    assert!(proposal.runs[1].text.contains("chord=0.005"));
    assert_eq!(
        proposal.runs[4].text,
        "run Drill(setup=Top, tool=T3, holes=H1 H2, depth=12, feed=150, lift=5, spindle=2500, coolant=on)"
    );
    assert_eq!(proposal.runs[4].surfaces, ["H1Walls", "H2Walls"]);
    assert_eq!(why(&proposal, "H3"), Some(&Skip::NoDrill { dia: 5.0 }));
    assert_eq!(proposal.skipped.len(), 1);
}

#[test]
fn what_is_proposed_reads_plans_and_keeps_every_line_of_the_text() {
    let proposal = proposed(PART, LIBRARY);
    let written = proposal.applied(PART).unwrap();
    let project = Project::read(&written).unwrap();
    assert_eq!(project.runs.len(), proposal.runs.len());
    project.plan().unwrap();
    let mut kept = written.lines();
    for line in PART.lines() {
        assert!(kept.any(|l| l == line), "{line} is not kept in order");
    }
    // The tools stand after the stock, and the runs at the end.
    let tool = written.find("tool T1").unwrap();
    assert!(written.find("stock").unwrap() < tool && tool < written.find("setup").unwrap());
    assert!(written
        .trim_end()
        .ends_with(&proposal.runs.last().unwrap().text));
}

#[test]
fn the_same_text_and_library_give_the_same_proposal() {
    let (one, two) = (proposed(PART, LIBRARY), proposed(PART, LIBRARY));
    assert_eq!(one, two);
    assert_eq!(one.applied(PART).unwrap(), two.applied(PART).unwrap());
}

#[test]
fn a_tool_the_project_has_is_used_and_a_library_tool_takes_a_free_number() {
    let own = PART.replace(
        "setup Top",
        "tool T1 Endmill(dia=8, flute_len=30)\ntool T3 Endmill(dia=2, flute_len=6)\nsetup Top",
    );
    let proposal = proposed(&own, LIBRARY);
    // The project's 8 is the library's T2; the library's T1 and T3 find
    // their numbers taken and are given the smallest free.
    assert_eq!(
        proposal.tools,
        [
            "tool T2 Endmill(dia=12, flute_len=30)",
            "tool T4 Drill(dia=4, point=118, flute_len=30)",
        ]
    );
    assert!(proposal.runs[1].text.contains("tool=T1"));
    assert!(proposal.runs[0].text.contains("tool=T2"));
    assert!(proposal.runs.last().unwrap().text.contains("tool=T4"));
    Project::read(&proposal.applied(&own).unwrap()).unwrap();
}

#[test]
fn what_no_tool_fits_or_reaches_is_left_out_with_why() {
    let narrow = LIBRARY.replace("dia=8, flute_len=30", "dia=10.5, flute_len=30");
    let proposal = proposed(PART, &narrow);
    assert_eq!(why(&proposal, "Floor"), Some(&Skip::Corner { radius: 5.0 }));
    assert_eq!(why(&proposal, "Walls"), Some(&Skip::Corner { radius: 5.0 }));
    // The holes go 12 below the blank's top, and a point further.
    let short = LIBRARY.replace("point=118, flute_len=30", "point=118, flute_len=12");
    let proposal = proposed(PART, &short);
    assert!(matches!(why(&proposal, "H1"), Some(Skip::TooDeep { depth }) if *depth > 13.0));
    let drills = LIBRARY.replace("tool T3 Drill(dia=4, point=118, flute_len=30)\n", "");
    let proposal = proposed(PART, &drills);
    assert_eq!(why(&proposal, "H1"), Some(&Skip::NoTool("Drill")));
    assert_eq!(why(&proposal, "H2"), Some(&Skip::NoTool("Drill")));
    let skipped = proposal.skipped.iter().find(|s| s.name == "H1").unwrap();
    assert_eq!(skipped.surfaces, ["H1Walls"]);
}

#[test]
fn a_preset_is_for_its_material_and_gives_every_field_the_run_needs() {
    let material = LIBRARY.replace(
        "preset Walls Side(",
        "preset Walls Side(material=\"6061\", ",
    );
    let proposal = proposed(PART, &material);
    assert_eq!(
        why(&proposal, "Walls"),
        Some(&Skip::NoPreset {
            run: "Side",
            tool: "T2".to_string(),
            materials: vec!["6061".to_string()],
        })
    );
    let asked = Asked {
        scope: Scope::Project,
        material: Some("6061".to_string()),
    };
    let proposal = proposed_with(PART, &material, &asked).unwrap();
    assert!(proposal.runs.iter().any(|r| r.kind == "Side"));
    let chordless = LIBRARY.replace("direction=climb, chord=0.005, feed=600, plunge=300, lift=5, spindle=8000, coolant=on)\npreset Holes", "direction=climb, feed=600, plunge=300, lift=5, spindle=8000, coolant=on)\npreset Holes");
    let proposal = proposed(PART, &chordless);
    assert_eq!(
        why(&proposal, "Walls"),
        Some(&Skip::PresetLacks {
            run: "Side",
            preset: "Walls".to_string(),
            fields: vec!["chord"],
        })
    );
}

#[test]
fn what_a_run_cuts_already_and_what_the_scope_leaves_out_are_not_proposed_again() {
    let cut = format!(
        "{PART}run Face(setup=Top, tool=T9, on=Top, stepover=6, stepdown=3, feed=1000, plunge=300, lift=5, spindle=8000, coolant=on)\ntool T9 Endmill(dia=12, flute_len=30)\n"
    );
    let proposal = proposed(&cut, LIBRARY);
    assert_eq!(why(&proposal, "Top"), Some(&Skip::Cut));
    assert!(proposal.runs.iter().all(|r| r.kind != "Face"));
    // The pocket goes after the run the project has.
    let written = proposal.applied(&cut).unwrap();
    assert!(written.find("run Face").unwrap() < written.find("run Pocket").unwrap());
    let named = asked(Scope::Named(vec!["Walls".to_string(), "H2".to_string()]));
    let proposal = proposed_with(PART, LIBRARY, &named).unwrap();
    let kinds: Vec<&str> = proposal.runs.iter().map(|r| r.kind).collect();
    assert_eq!(kinds, ["Side", "Drill"]);
    assert!(
        proposal.runs[1].text.contains("holes=H2,") || proposal.runs[1].text.contains("holes=H2 ")
    );
    let elsewhere = asked(Scope::Setup("Back".to_string()));
    assert_eq!(
        proposed_with(PART, LIBRARY, &elsewhere),
        Err(ProposeError::NoSetup("Back".to_string()))
    );
}

#[test]
fn a_library_in_another_unit_gives_nothing() {
    let inches = LIBRARY.replace("units mm", "units inch");
    assert!(matches!(
        proposed_with(PART, &inches, &asked(Scope::Project)),
        Err(ProposeError::Units(_))
    ));
}

/// What is proposed, put into the text: it reads, plans, and no run of it
/// takes what the finished part keeps. Every pocket and every pass round
/// walls is cut by a tool no wider than the narrowest gap between the
/// loops of what it cuts.
fn plans_checks_and_fits_its_gaps(text: &str, proposal: &Proposal, machine: &Machine) {
    let written = proposal.applied(text).unwrap();
    let project = Project::read(&written).unwrap();
    for run in &project.runs {
        let Some(surface) = run.cut.surface() else {
            continue;
        };
        let facts = project.surface_facts(surface, Some(machine)).unwrap();
        if let Some(gap) = facts.gap {
            let dia = project.tools[run.tool].tool.dia;
            assert!(
                dia <= gap + SAME,
                "a tool {dia} across cuts {}, whose narrowest gap is {gap}",
                project.surfaces[surface].name
            );
        }
    }
    let planned = project.plan().unwrap();
    let found = project.check(&planned, 0.01).unwrap();
    for (run, found) in found.iter().enumerate() {
        assert!(
            !found
                .iter()
                .any(|f| matches!(f, bedev_verify::Finding::Gouge { .. })),
            "run {run} gouges: {found:?}"
        );
    }
}

/// A block with a pocket 6 deep, 80 by 40, and on its floor two bosses
/// 16 high, `apart` from each other and 12 from the pocket's walls, each
/// with walls of its own; and a region at the blank's top, with nothing
/// over it.
fn bosses(apart: f64) -> String {
    let (left, right) = (50.0 - apart / 2.0, 50.0 + apart / 2.0);
    format!(
        "\
units mm
stock Box(w=100, l=60, h=12, x=0, y=0, z=12)
setup Top(offset=G54, sits=0 0 0)

frame Deep(origin=0 0 6, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deep
    10 10
    90 10
    90 50
    10 50
)
curve Left Loop(frame=Deep
    30 22
    {left} 22
    {left} 38
    30 38
)
curve Right Loop(frame=Deep
    {right} 22
    70 22
    70 38
    {right} 38
)
surface Floor Region(loop=Rim, less=Left Right)
surface RimWalls Extrude(loop=Rim, less=Left Right, low=0, high=6, side=inside)
surface LeftWalls Extrude(loop=Left, less=Right, within=Rim, low=0, high=6, side=outside)
surface RightWalls Extrude(loop=Right, less=Left, within=Rim, low=0, high=6, side=outside)

frame Blank(origin=0 0 12, normal=0 0 1, u=1 0 0)
curve Over Loop(frame=Blank
    -1 -1
    101 -1
    101 61
    -1 61
)
surface Above Region(loop=Over)
"
    )
}

/// The tool a proposed run of a kind on a surface is cut with.
fn tool_of(proposal: &Proposal, kind: &str, on: &str) -> String {
    let run = proposal
        .runs
        .iter()
        .find(|r| r.kind == kind && r.surfaces[0] == on)
        .unwrap_or_else(|| panic!("no {kind} on {on}: {proposal:?}"));
    run.text
        .trim_end_matches(')')
        .split(", ")
        .find_map(|f| f.strip_prefix("tool="))
        .unwrap()
        .to_string()
}

#[test]
fn a_pocket_s_tool_goes_between_what_stands_on_its_floor() {
    let mill = machine(MILL).unwrap();
    // The bosses stand 9 apart: the 12 is too wide to go between them.
    let text = bosses(9.0);
    let project = Project::read(&text).unwrap();
    let gap = |name: &str| {
        let at = project
            .surfaces
            .iter()
            .position(|s| s.name == name)
            .unwrap();
        project.surface_facts(at, Some(&mill)).unwrap().gap
    };
    assert_eq!(gap("Floor"), Some(9.0));
    assert_eq!(gap("LeftWalls"), Some(9.0));
    assert_eq!(gap("RimWalls"), Some(12.0));
    assert_eq!(gap("Above"), None);
    let proposal = proposed(&text, LIBRARY);
    assert_eq!(tool_of(&proposal, "Pocket", "Floor"), "T2");
    assert_eq!(tool_of(&proposal, "Side", "RimWalls"), "T1");
    // Nothing of the blank stands over its top.
    assert_eq!(why(&proposal, "Above"), Some(&Skip::NothingStands));
    assert_eq!(
        Skip::NothingStands.to_string(),
        "nothing of the blank stands over it"
    );
    plans_checks_and_fits_its_gaps(&text, &proposal, &mill);
    // The pocket leaves nothing beside the bosses, so their walls are
    // asked for alone: a pass round each goes between them too.
    let walls = asked(Scope::Named(vec![
        "LeftWalls".to_string(),
        "RightWalls".to_string(),
    ]));
    let proposal = proposed_with(&text, LIBRARY, &walls).unwrap();
    assert_eq!(tool_of(&proposal, "Side", "LeftWalls"), "T2");
    assert_eq!(tool_of(&proposal, "Side", "RightWalls"), "T2");
    plans_checks_and_fits_its_gaps(&text, &proposal, &mill);

    // Bosses 6 apart leave no end mill of the library a way between them.
    let proposal = proposed(&bosses(6.0), LIBRARY);
    assert_eq!(why(&proposal, "Floor"), Some(&Skip::Gap { gap: 6.0 }));
    assert_eq!(why(&proposal, "LeftWalls"), Some(&Skip::Gap { gap: 6.0 }));
    assert_eq!(tool_of(&proposal, "Side", "RimWalls"), "T1");
    assert_eq!(
        Skip::Gap { gap: 6.0 }.to_string(),
        "every tool that would cut it is wider than the gap of 6 between its loops"
    );
}

#[test]
fn what_is_proposed_for_the_part_checks_with_nothing_gouged() {
    let mill = machine(MILL).unwrap();
    let proposal = proposed(PART, LIBRARY);
    plans_checks_and_fits_its_gaps(PART, &proposal, &mill);
}

#[test]
fn a_run_refused_with_every_tool_is_left_out_with_the_first_tool_s_refusal() {
    // A shelf over the top the project's own run faces: nothing of the
    // stock stands over it once that run is cut, which is why the 12 and
    // the 8 are refused. The 4 is refused as well, and only because the
    // facing's stepover is wider than it.
    let text = format!(
        "{PART}tool T9 Endmill(dia=12, flute_len=30)\n\
         frame Shelf(origin=0 0 11, normal=0 0 1, u=1 0 0)\n\
         curve ShelfLoop Loop(frame=Shelf\n    -1 -1\n    61 -1\n    61 41\n    -1 41\n)\n\
         surface Ledge Region(loop=ShelfLoop)\n\
         run Face(setup=Top, tool=T9, on=Top, stepover=6, stepdown=3, feed=1000, plunge=300, lift=5, spindle=8000, coolant=on)\n"
    );
    let library = LIBRARY.replace(
        "tool T3 Drill",
        "tool T4 Endmill(dia=4, flute_len=30)\ntool T3 Drill",
    );
    let proposal = proposed(&text, &library);
    match why(&proposal, "Ledge") {
        Some(Skip::Refused(Refusal::Plan(tried))) => {
            assert_eq!(
                (tried.run, tried.tool.as_str(), tried.preset.as_str()),
                ("Face", "T9", "Facing")
            );
            assert!(!tried.library);
            assert_eq!(tried.why, Why::Plan(OpsError::NothingStands));
        }
        other => panic!("{other:?}"),
    }
    // What says so names the run that was tried, and no line: the line a
    // refusal has is one of the text proposing wrote, not of the file's.
    assert_eq!(
        why(&proposal, "Ledge").unwrap().to_string(),
        "it cannot be planned as a `Face` run with T9 and preset Facing: no material stands over the surface"
    );
}

#[test]
fn a_roughing_preset_that_lacks_a_field_leaves_the_finishing_run_out_with_it() {
    let chordless = LIBRARY.replace(
        "leave=0.2, direction=climb, entry=ramp, ramp=3, chord=0.005,",
        "leave=0.2, direction=climb, entry=ramp, ramp=3,",
    );
    assert_ne!(chordless, LIBRARY);
    let proposal = proposed(PART, &chordless);
    // No finishing run is left to cut all that the roughing run would
    // have taken.
    assert!(
        proposal.runs.iter().all(|r| r.surfaces != ["Floor"]),
        "{}",
        proposal.text()
    );
    assert_eq!(
        why(&proposal, "Floor"),
        Some(&Skip::PresetLacks {
            run: "Pocket",
            preset: "Clearing".to_string(),
            fields: vec!["chord"],
        })
    );
    // What is still proposed is as it was.
    let whole = proposed(PART, LIBRARY);
    let others = |p: &Proposal| -> Vec<String> {
        let runs = p.runs.iter().filter(|r| r.surfaces != ["Floor"]);
        runs.map(|r| r.text.clone()).collect()
    };
    assert_eq!(others(&proposal), others(&whole));
}

#[test]
fn a_preset_that_leaves_stock_roughs_whichever_word_it_says_it_with() {
    let leaves = |proposal: &Proposal, preset: &str| -> String {
        let run = proposal.runs.iter().find(|r| r.preset == preset);
        let text = &run.expect("proposed").text;
        let fields = text.split([',', '(', ')']).map(str::trim);
        let said: Vec<&str> = fields.filter(|f| f.starts_with("leave")).collect();
        said.join(", ")
    };
    // The library's old `leave` on a pocket is its floor's and its
    // walls' both, and is written so.
    let whole = proposed(PART, LIBRARY);
    assert_eq!(
        leaves(&whole, "Clearing"),
        "leave_floor=0.2, leave_wall=0.2"
    );
    // Each alone roughs too, and is written as it is said.
    for said in [
        "leave_wall=0.3",
        "leave_floor=0.1",
        "leave_floor=0.1, leave_wall=0.3",
    ] {
        let library = LIBRARY.replace("leave=0.2", said);
        let proposal = proposed(PART, &library);
        let runs = |p: &Proposal| -> Vec<(&'static str, String)> {
            p.runs.iter().map(|r| (r.kind, r.preset.clone())).collect()
        };
        assert_eq!(runs(&proposal), runs(&whole), "{said}");
        assert_eq!(leaves(&proposal, "Clearing"), said);
        assert_eq!(leaves(&proposal, "Floor"), "");
        let written = proposal.applied(PART).unwrap();
        let project = Project::read(&written).unwrap();
        project.plan().unwrap();
    }
    // A preset for a pass round walls says what it leaves on them as
    // `leave`, which is the word for walls that lean, or as
    // `leave_wall`: either roughs walls that stand square, and is
    // written there as what is left on them.
    for said in ["leave=0.25", "leave_wall=0.25"] {
        let rough = format!(
            "preset Rough Side(tool=Endmill, stepdown=4, {said}, direction=climb, chord=0.005, \
             feed=600, plunge=300, lift=5, spindle=8000, coolant=on)\n"
        );
        let library = LIBRARY.replace("preset Walls Side", &format!("{rough}preset Walls Side"));
        // Round the walls alone, with no pocket cleared between them
        // first.
        let named = asked(Scope::Named(vec!["Walls".to_string()]));
        let proposal = proposed_with(PART, &library, &named).unwrap();
        assert_eq!(leaves(&proposal, "Rough"), "leave_wall=0.25", "{said}");
        assert_eq!(leaves(&proposal, "Walls"), "");
        let written = proposal.applied(PART).unwrap();
        assert_eq!(crate::read::modern(&written), written);
        let project = Project::read(&written).unwrap();
        let rough = project.runs.iter().find(|r| r.how.leave == Some(0.25));
        assert!(matches!(rough.expect("a run").cut, crate::Cut::Side { .. }));
        project.plan().unwrap();
    }
}

#[test]
fn flutes_need_be_as_long_as_a_level_is_deep_and_no_longer() {
    // The floor is 6 below the blank's top, and no run that cuts it or
    // its walls has a level deeper than 4.
    let short = LIBRARY.replace("dia=8, flute_len=30", "dia=8, flute_len=5");
    let proposal = proposed(PART, &short);
    assert_eq!(tool_of(&proposal, "Pocket", "Floor"), "T2");
    assert_eq!(tool_of(&proposal, "Side", "Walls"), "T2");
    let written = proposal.applied(PART).unwrap();
    Project::read(&written).unwrap().plan().unwrap();
    // A narrower tool whose flutes reach all the way down comes before
    // it, where planning takes both.
    let either = short.replace(
        "tool T3 Drill",
        "tool T4 Endmill(dia=6, flute_len=30)\ntool T3 Drill",
    );
    let proposal = proposed(PART, &either);
    assert_eq!(tool_of(&proposal, "Pocket", "Floor"), "T4");
    assert_eq!(tool_of(&proposal, "Side", "Walls"), "T4");
    // The roughing run's two levels are each 1.9 deep.
    let shorter = LIBRARY.replace("dia=8, flute_len=30", "dia=8, flute_len=1.5");
    let proposal = proposed(PART, &shorter);
    assert!(proposal.runs.iter().all(|r| r.surfaces != ["Floor"]));
    match why(&proposal, "Floor") {
        Some(Skip::Refused(Refusal::Plan(tried))) => {
            assert!(tried.library);
            assert!(
                matches!(tried.why, Why::Plan(OpsError::TooDeep { cuts, .. }) if cuts == 1.5),
                "{tried:?}"
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        why(&proposal, "Floor").unwrap().to_string(),
        "it cannot be planned as a `Pocket` run with the library's T2 and preset Clearing: one level of the path is 1.900 mm deep and the tool cuts 1.500 mm deep"
    );
}

#[test]
fn a_run_whose_tool_goes_into_material_above_its_flutes_is_not_proposed() {
    // The floor is 4 below the face over it. Flutes 3 long cut it in
    // levels no deeper than 2, and the shank above them, wider than they
    // are, then goes into the pocket's walls.
    let wide = LIBRARY
        .replace("dia=8, flute_len=30", "dia=8, flute_len=3, shank_dia=10")
        .replace("stepover=3, stepdown=4,", "stepover=3, stepdown=2,");
    assert_ne!(wide, LIBRARY);
    let proposal = proposed(PART, &wide);
    assert!(
        proposal.runs.iter().all(|r| r.surfaces != ["Floor"]),
        "{}",
        proposal.text()
    );
    match why(&proposal, "Floor") {
        Some(Skip::Refused(Refusal::Touches(tried))) => {
            assert_eq!(
                (tried.run, tried.tool.as_str(), tried.preset.as_str()),
                ("Pocket", "T2", "Clearing")
            );
            assert!(tried.library);
            assert_eq!(tried.why.part, bedev_verify::BodyPart::Shank);
            assert_eq!(tried.why.into, bedev_verify::Touched::Stock);
            assert!(tried.why.depth > TOLERANCE, "{tried:?}");
            assert!(!tried.why.flutes_reach);
        }
        other => panic!("{other:?}"),
    }
    let said = why(&proposal, "Floor").unwrap().to_string();
    assert!(
        said.starts_with(
            "it cannot be cut as a `Pocket` run with the library's T2 and preset Clearing: its flutes do not reach all the way down, and the tool's shank goes "
        ) && said.ends_with(" mm into the stock"),
        "{said}"
    );
    // The next tool that fits is tried, and what is proposed with it
    // touches nothing above its flutes.
    let next = wide.replace(
        "tool T3 Drill",
        "tool T4 Endmill(dia=6, flute_len=3, shank_dia=6)\ntool T3 Drill",
    );
    let proposal = proposed(PART, &next);
    assert_eq!(tool_of(&proposal, "Pocket", "Floor"), "T4");
    let project = Project::read(&proposal.applied(PART).unwrap()).unwrap();
    let planned = project.plan().unwrap();
    let report = project.report(&planned, Checks::ALL, TOLERANCE).unwrap();
    for (run, said) in proposal.runs.iter().zip(&report.runs) {
        let body = said.body.as_ref().unwrap();
        assert!(body.touches.is_empty(), "{}: {body:?}", run.text);
    }
}

/// A block 10 high in a blank that stands 2 over it and 3 past it all
/// round: its top, and walls round it whose high edge is rounded to 1.
const ROUNDED: &str = "\
units mm
stock Box(w=66, l=46, h=12, x=-3, y=-3, z=12)
setup Top(offset=G54, sits=0 0 0)

frame Base(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Base
    0 0
    60 0
    60 40
    0 40
)
surface Walls Extrude(loop=Rim, low=0, high=10, side=outside, round=1)

frame Over(origin=0 0 10, normal=0 0 1, u=1 0 0)
curve Past Loop(frame=Over
    -4 -4
    64 -4
    64 44
    -4 44
)
surface Top Region(loop=Past)
";

#[test]
fn an_edge_whose_tool_goes_into_what_stands_over_it_is_not_proposed() {
    let library = format!(
        "{LIBRARY}\
tool T5 CornerRounder(radius=1, effective_dia=4, gauge_z=2, dia=6, pilot=3.9)
preset Break Edge(direction=climb, chord=0.005, feed=400, plunge=150, lift=5, spindle=6000, coolant=on)
"
    );
    // Asked for the walls alone, nothing takes the 2 of blank over the
    // block, and the tool that rounds the edge would go round with its
    // shank in it.
    let walls = asked(Scope::Named(vec!["Walls".to_string()]));
    let proposal = proposed_with(ROUNDED, &library, &walls).unwrap();
    assert_eq!(tool_of(&proposal, "Side", "Walls"), "T1");
    assert!(
        proposal.runs.iter().all(|r| r.kind != "Edge"),
        "{}",
        proposal.text()
    );
    let touches = proposal
        .skipped
        .iter()
        .find_map(|s| match &s.why {
            Skip::Refused(Refusal::Touches(tried)) if s.name == "Walls" => Some(tried),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{}", proposal.text()));
    assert_eq!(
        (touches.run, touches.tool.as_str(), touches.preset.as_str()),
        ("Edge", "T5", "Break")
    );
    assert_eq!(touches.why.part, bedev_verify::BodyPart::Shank);
    assert_eq!(touches.why.into, bedev_verify::Touched::Stock);
    assert!(touches.why.flutes_reach);
    assert!(touches.why.depth > TOLERANCE, "{touches:?}");
    // It is not said of flutes that they do not reach.
    let said = Skip::Refused(Refusal::Touches(touches.clone())).to_string();
    assert!(
        said.starts_with(
            "it cannot be cut as an `Edge` run with the library's T5 and preset Break: the tool's shank goes "
        ) && said.ends_with(" mm into the stock"),
        "{said}"
    );
    // Asked for all of it, the block is faced first and the same edge
    // is rounded.
    let proposal = proposed(ROUNDED, &library);
    assert_eq!(tool_of(&proposal, "Face", "Top"), "T1");
    assert_eq!(tool_of(&proposal, "Edge", "Walls"), "T5");
    let project = Project::read(&proposal.applied(ROUNDED).unwrap()).unwrap();
    let planned = project.plan().unwrap();
    let report = project.report(&planned, Checks::ALL, TOLERANCE).unwrap();
    for (run, said) in proposal.runs.iter().zip(&report.runs) {
        let body = said.body.as_ref().unwrap();
        assert!(body.touches.is_empty(), "{}: {body:?}", run.text);
    }
}

#[test]
fn a_tool_that_stays_over_the_blank_above_its_flutes_is_not_followed() {
    use bedev_path::{Motion, Pose, SetupId, Step, ToolId};
    let project = Project::read(PART).unwrap();
    let path = |tips: &[(f64, f64, f64)], axis: bedev_math::V3| Path {
        setup: SetupId(0),
        tool: ToolId(1),
        steps: tips
            .iter()
            .map(|&(x, y, z)| Step {
                pose: Pose {
                    tip: P3::new(x, y, z),
                    axis,
                },
                motion: Motion::Reposition,
            })
            .collect(),
    };
    let up = bedev_math::V3::new(0.0, 0.0, 1.0);
    let flutes = |long: f64| Tool {
        flute_len: Some(long),
        ..Tool::new(Kind::Endmill, 8.0)
    };
    // The blank's top is at 12: flutes 6 long with their tip at 6 end
    // there, and with it at 5 they end 1 under it.
    let level = path(&[(5.0, 5.0, 20.0), (5.0, 5.0, 6.0), (30.0, 5.0, 6.0)], up);
    let deeper = path(&[(5.0, 5.0, 20.0), (5.0, 5.0, 5.0)], up);
    assert!(stays_over(&project.stock, &flutes(6.0), &level));
    assert!(!stays_over(&project.stock, &flutes(6.0), &deeper));
    assert!(stays_over(&project.stock, &flutes(7.0), &deeper));
    // A tool that states nothing above its flutes has nothing to follow.
    assert!(stays_over(
        &project.stock,
        &Tool::new(Kind::Endmill, 8.0),
        &deeper
    ));
    // A neck begins where the flutes end, however far up the shank is.
    let necked = Tool {
        neck_dia: Some(4.0),
        neck_len: Some(40.0),
        ..flutes(3.0)
    };
    assert!(!stays_over(&project.stock, &necked, &level));
    // Lying over, the tool is measured along its own axis: the blank is
    // 60 long, and its far end is its top.
    let along = bedev_math::V3::new(1.0, 0.0, 0.0);
    let side = path(&[(70.0, 5.0, 6.0), (54.0, 5.0, 6.0)], along);
    assert!(stays_over(&project.stock, &flutes(6.0), &side));
    assert!(!stays_over(&project.stock, &flutes(5.0), &side));
    // A tool that turns as it goes is followed.
    let mut turning = path(&[(5.0, 5.0, 20.0), (5.0, 5.0, 19.0)], up);
    turning.steps[1].pose.axis = along;
    assert!(!stays_over(&project.stock, &flutes(6.0), &turning));
}

#[test]
fn a_proposed_run_names_its_tool_as_its_text_does() {
    let own = PART.replace(
        "setup Top",
        "tool T1 Endmill(dia=8, flute_len=30)\ntool T3 Endmill(dia=2, flute_len=6)\nsetup Top",
    );
    for (text, tools) in [
        (PART, ["T1", "T2", "T2", "T2", "T3"]),
        (own.as_str(), ["T2", "T1", "T1", "T1", "T4"]),
    ] {
        let proposal = proposed(text, LIBRARY);
        let named: Vec<&str> = proposal.runs.iter().map(|r| r.tool.as_str()).collect();
        assert_eq!(named, tools);
        for run in &proposal.runs {
            assert!(
                run.text.contains(&format!("tool={},", run.tool)),
                "{} is not said to be cut with {}",
                run.text,
                run.tool
            );
        }
    }
}

#[test]
fn what_is_said_of_a_run_has_the_article_its_word_takes() {
    let lacks = Skip::PresetLacks {
        run: "Edge",
        preset: "Break".to_string(),
        fields: vec!["chord"],
    };
    assert_eq!(
        lacks.to_string(),
        "preset Break gives an `Edge` run no `chord`"
    );
    let none = Skip::NoPreset {
        run: "Edge",
        tool: "T20".to_string(),
        materials: Vec::new(),
    };
    assert_eq!(none.to_string(), "no preset is for an `Edge` run with T20");
    let none = Skip::NoPreset {
        run: "Side",
        tool: "T2".to_string(),
        materials: Vec::new(),
    };
    assert_eq!(none.to_string(), "no preset is for a `Side` run with T2");
    let refused = Skip::Refused(Refusal::Read(Tried {
        run: "Edge",
        tool: "T20".to_string(),
        library: false,
        preset: "Break".to_string(),
        why: Fault::Bracket,
    }));
    assert_eq!(
        refused.to_string(),
        "the text refuses it as an `Edge` run with T20 and preset Break: a bracket must open once, close once and end its statement"
    );
}

/// The ribbed disc as its case has it, with none of its runs.
fn disc_ribs() -> String {
    let case = include_str!("../../../bedev-oracle/cases/disc_ribs.part");
    let mut out = String::new();
    let mut in_run = false;
    for line in case.lines() {
        if line.starts_with("run ") {
            in_run = true;
        } else if !line.starts_with(' ') {
            in_run = false;
        }
        if !in_run {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The ribbed disc's tools as a library keeps them, and a preset for
/// each kind of run it takes.
const DISC_LIBRARY: &str = "\
units mm
tool T1 Endmill(dia=16, flute_len=30, shank_dia=16, stickout=45, holder=\"CAT40 ER25\", holder_nose_dia=42, holder_nose_len=48, holder_body_dia=63.5)
tool T2 Endmill(dia=10, flute_len=22, shank_dia=10, stickout=35, holder=\"CAT40 ER16\", holder_nose_dia=32, holder_nose_len=44, holder_body_dia=63.5)
tool T3 Endmill(dia=6, flute_len=16, shank_dia=6, stickout=25, holder=\"CAT40 ER16\", holder_nose_dia=32, holder_nose_len=44, holder_body_dia=63.5)
preset Facing Face(tool=Endmill, stepover=10, stepdown=1, feed=1200, plunge=400, lift=5, spindle=6000, coolant=on)
preset Clearing Pocket(tool=Endmill, stepover=4, stepdown=2.5, leave=0.2, direction=climb, entry=helix, ramp=3, helix=6, chord=0.01, feed=1000, plunge=300, lift=5, spindle=8000, coolant=on)
preset Floor Pocket(tool=Endmill, stepover=4, stepdown=5, direction=climb, entry=helix, ramp=3, helix=6, chord=0.01, feed=800, plunge=300, lift=5, spindle=8000, coolant=on)
preset Walls Side(tool=Endmill, stepdown=5, direction=climb, chord=0.01, lead=1, feed=600, plunge=200, lift=5, spindle=10000, coolant=on)
";

#[test]
#[ignore = "slow"]
fn the_ribbed_disc_s_floor_is_cleared_between_its_bosses_and_its_bottom_is_left() {
    let vmc = machine(include_str!("../../../bedev-oracle/cases/vmc_a.machine")).unwrap();
    let text = disc_ribs();
    let library = Library::read(DISC_LIBRARY).unwrap();
    let proposal = propose(&text, &vmc, &library, &asked(Scope::Project)).unwrap();
    // The two bosses stand 11 apart on the floor.
    let project = Project::read(&text).unwrap();
    let floor = project
        .surfaces
        .iter()
        .position(|s| s.name == "Floor1")
        .unwrap();
    let gap = project
        .surface_facts(floor, Some(&vmc))
        .unwrap()
        .gap
        .unwrap();
    assert!((gap - 11.0).abs() < 1e-6, "{gap}");
    let pockets: Vec<&ProposedRun> = proposal
        .runs
        .iter()
        .filter(|r| r.kind == "Pocket")
        .collect();
    assert!(!pockets.is_empty(), "{proposal:?}");
    for pocket in pockets {
        assert!(pocket.text.contains("tool=T2"), "{}", pocket.text);
    }
    // The disc's bottom faces down, half a turn from the spindle, and
    // the machine's table turns from -100 to 120: its one setup does not
    // reach it, and that is why it is left.
    assert_eq!(why(&proposal, "Flat1"), Some(&Skip::NoSetup));
    plans_checks_and_fits_its_gaps(&text, &proposal, &vmc);
    // On the same machine with a table free to turn a whole turn each
    // way the setup reaches it, and it is left because nothing of the
    // blank stands under the disc. The same runs are proposed.
    let file = include_str!("../../../bedev-oracle/cases/vmc_a.machine");
    let free = file.replace("min=-100, max=120", "min=-360, max=360");
    assert_ne!(free, file);
    let free = machine(&free).unwrap();
    let turned = propose(&text, &free, &library, &asked(Scope::Project)).unwrap();
    assert_eq!(why(&turned, "Flat1"), Some(&Skip::NothingStands));
    assert_eq!(turned.runs, proposal.runs);
}

/// The part with an arm 6 wide and 10 long off its pocket's far side,
/// which neither end mill of the library enters.
fn armed() -> String {
    let armed = PART.replace(
        "    45 15\n    45 25\n",
        "    45 15\n    45 17\n    55 17\n    55 23\n    45 23\n    45 25\n",
    );
    assert_ne!(armed, PART);
    armed
        .replace("curve H2 Circle(frame=Mouth, centre=55 5, dia=4)\n", "")
        .replace(
            "surface H2Walls Extrude(loop=H2, low=-12, high=0, side=inside)\n",
            "",
        )
}

fn noted(text: &str, library: &str) -> Noted {
    let mill = machine(MILL).unwrap();
    let library = Library::read(library).unwrap();
    propose_noted(text, &mill, &library, &asked(Scope::Project)).unwrap()
}

#[test]
fn what_a_pocket_leaves_standing_over_its_floor_is_said_under_its_run() {
    let text = armed();
    let noted = noted(&text, LIBRARY);
    // The same runs are proposed, noted or not.
    assert_eq!(noted.proposal, proposed(&text, LIBRARY));
    let runs = &noted.proposal.runs;
    let finish = runs
        .iter()
        .rposition(|r| r.kind == "Pocket" && r.surfaces == ["Floor"])
        .expect("the floor is pocketed");
    let left = noted
        .left
        .iter()
        .find(|left| left.surface == "Floor")
        .expect("the arm stands");
    // It is said of the run that finishes the floor, not of the one
    // that leaves stock on it for that run.
    assert_eq!(left.run, finish);
    assert!(runs[..finish].iter().any(|r| r.surfaces == ["Floor"]));
    // The arm is 6 by 10 and 4 deep, less what the tool's round end
    // takes of its mouth, and it stands its whole depth.
    let standing = &left.standing;
    assert!(
        standing.volume > 150.0 && standing.volume < 260.0,
        "{standing:?}"
    );
    let deepest = standing.deepest.expect("something stands");
    assert!((deepest.thickness - 4.0).abs() < 0.5, "{deepest}");
    assert!(deepest.at.x > 45.0 && deepest.at.x < 55.0, "{deepest}");
    assert!(deepest.at.y > 17.0 && deepest.at.y < 23.0, "{deepest}");
    // How thick is said along the floor's normal: the arm's whole depth,
    // and never less than the least distance to air, which the place
    // listed keeps.
    let least = standing.places[0];
    assert_eq!(least.at, deepest.at);
    assert!(deepest.thickness >= least.thickness && (deepest.thickness - 4.0).abs() < 0.01);
    // The comment stands right under the run's line.
    let said = noted.text();
    let lines: Vec<&str> = said.lines().collect();
    let at = lines
        .iter()
        .position(|line| *line == runs[finish].text)
        .expect("the run is written");
    assert_eq!(lines[at + 1], format!("# Leaves: {left}"));
    assert!(lines[at + 1].starts_with("# Leaves: ") && lines[at + 1].contains("over `Floor`"));
    // Without the comments it is the proposal's own text.
    let plain: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|line| !line.starts_with("# Leaves: "))
        .collect();
    assert_eq!(plain.join("\n") + "\n", noted.proposal.text());
    // A note is of a run that is a pocket or a side, and names a
    // surface that run cuts.
    for left in &noted.left {
        let run = &runs[left.run];
        assert!(matches!(run.kind, "Pocket" | "Side"), "{}", run.text);
        assert!(run.surfaces.contains(&left.surface));
        assert!(left.standing.cells > 0);
    }
}

#[test]
fn a_pocket_its_tool_clears_has_no_note() {
    let noted = noted(PART, LIBRARY);
    assert_eq!(noted.proposal, proposed(PART, LIBRARY));
    assert!(
        noted.left.iter().all(|left| left.surface != "Floor"),
        "{}",
        noted.text()
    );
}

/// Walls whose west side bows out from the blank's edge to well past it,
/// so a pass round them goes a long way in air, in a setup that leaves
/// out the stretches of a pass that meet no material.
const BOWED: &str = "\
units mm
stock Box(w=80, l=140, h=12, x=0, y=-20, z=0)
setup Top(offset=G54, sits=0 0 0, skip=stretches)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deck
    40 0
    40 100
    0 100
    -4.3 90
    -8.2 80
    -11.3 70
    -13.3 60
    -14 50
    -13.3 40
    -11.3 30
    -8.2 20
    -4.3 10
    0 0
)
surface Walls Extrude(loop=Rim, low=-6, high=0, side=outside)
";

/// The mill, stating how fast its slides go where they do not cut and
/// how fast they come to that.
fn rated_mill() -> Machine {
    let rates = "rapid_rate X 60000\nrapid_rate Y 60000\nrapid_rate Z 60000\n";
    machine(&format!("{MILL}{rates}")).unwrap()
}

#[test]
fn what_is_tried_is_planned_with_the_machine_s_rates_as_the_program_is() {
    let library = Library::read(LIBRARY).unwrap();
    let mut paths = Vec::new();
    for mill in [machine(MILL).unwrap(), rated_mill()] {
        let (proposal, ends) =
            super::proposed(BOWED, &mill, &library, &asked(Scope::Project)).unwrap();
        let text = proposal.applied(BOWED).unwrap();
        let project = Project::read(&text).unwrap().planned_for(&mill);
        let written = project.plan().unwrap();
        assert_eq!(written.len(), ends.len());
        // The text asked whether it is sound is the project planned so.
        assert_eq!(crate::sound(&text, Some(&mill)).unwrap(), project);
        let tried = ends.last().unwrap().as_ref().expect("planned");
        assert!(tried.path == written.last().unwrap().path);
        paths.push(tried.path.clone());
    }
    // The two mills' passes are not one: else this says nothing.
    assert!(paths[0] != paths[1]);
}
