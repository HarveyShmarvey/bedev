use super::*;
use crate::machine;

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
    let short = LIBRARY.replace("dia=8, flute_len=30", "dia=8, flute_len=5");
    let proposal = proposed(PART, &short);
    // The floor is 6 below the blank's top.
    assert_eq!(why(&proposal, "Floor"), Some(&Skip::TooDeep { depth: 6.0 }));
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
