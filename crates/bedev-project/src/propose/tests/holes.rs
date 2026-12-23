//! What is proposed for holes besides drilling them: a spot before the
//! drill, a pilot and a reamer or a boring bar where the project says a
//! hole is opened narrower, and what is said of a tap.

use super::*;

/// A drill ground to spot with, and the preset it spots with.
const SPOTTER: &str = "\
tool T9 Drill(dia=10, point=90, flute_len=12)
preset Spotting Spot(tool=T9, feed=100, lift=5, spindle=2000, coolant=on)
";

fn spotting() -> String {
    format!("{LIBRARY}{SPOTTER}")
}

fn kinds(proposal: &Proposal) -> Vec<&'static str> {
    proposal.runs.iter().map(|r| r.kind).collect()
}

fn run_of<'a>(proposal: &'a Proposal, kind: &str) -> &'a ProposedRun {
    let found = proposal.runs.iter().find(|r| r.kind == kind);
    found.unwrap_or_else(|| panic!("no `{kind}` run in {:?}", kinds(proposal)))
}

/// Every reason something of this name is left out for.
fn whys<'a>(proposal: &'a Proposal, name: &str) -> Vec<&'a Skip> {
    let named = proposal.skipped.iter().filter(|s| s.name == name);
    named.map(|s| &s.why).collect()
}

#[test]
fn holes_are_spotted_before_they_are_drilled_to_a_mouth_as_wide_as_they_are() {
    let proposal = proposed(PART, &spotting());
    assert_eq!(
        kinds(&proposal),
        ["Face", "Pocket", "Pocket", "Side", "Spot", "Drill"]
    );
    let spot = run_of(&proposal, "Spot");
    assert_eq!(
        spot.text,
        "run Spot(setup=Top, tool=T9, holes=H1 H2, feed=100, lift=5, spindle=2000, coolant=on, mouth=4)"
    );
    assert_eq!(spot.surfaces, ["H1Walls", "H2Walls"]);
    assert_eq!(spot.preset, "Spotting");
    assert!(proposal
        .tools
        .contains(&"tool T9 Drill(dia=10, point=90, flute_len=12)".to_string()));
    // A hole that is not drilled is not spotted, and is left out once,
    // for its drill.
    assert_eq!(whys(&proposal, "H3"), [&Skip::NoDrill { dia: 5.0 }]);
    assert_eq!(proposal.skipped.len(), 1);
    let mill = machine(MILL).unwrap();
    plans_checks_and_fits_its_gaps(PART, &proposal, &mill);
}

#[test]
fn a_spot_is_all_that_a_library_that_spots_adds_to_a_proposal() {
    let (plain, spotted) = (proposed(PART, LIBRARY), proposed(PART, &spotting()));
    let mut less = spotted.clone();
    less.runs.retain(|r| r.kind != "Spot");
    less.tools.retain(|t| !t.starts_with("tool T9 "));
    assert_eq!(less, plain);
    // A library with a tool that could spot and no `Spot` preset spots
    // nothing and says nothing of it.
    let unasked = format!("{LIBRARY}tool T9 Drill(dia=10, point=90, flute_len=12)\n");
    assert_eq!(proposed(PART, &unasked), plain);
}

#[test]
fn how_deep_a_spot_goes_is_the_hole_s_to_say() {
    let deep = spotting().replace("Spot(tool=T9,", "Spot(tool=T9, depth=3,");
    let spot = proposed(PART, &deep);
    let spot = run_of(&spot, "Spot");
    assert!(spot.text.contains("mouth=4"), "{}", spot.text);
    assert!(!spot.text.contains("depth="), "{}", spot.text);
}

#[test]
fn a_spot_no_tool_makes_is_left_out_and_the_hole_is_still_drilled() {
    // A cone 3 across is narrower than the mouth of a hole 4 across.
    let narrow = spotting().replace("dia=10, point=90", "dia=3, point=90");
    let proposal = proposed(PART, &narrow);
    assert!(!kinds(&proposal).contains(&"Spot"));
    assert!(kinds(&proposal).contains(&"Drill"));
    assert_eq!(whys(&proposal, "H1"), [&Skip::NoSpotTool { mouth: 4.0 }]);
    assert_eq!(whys(&proposal, "H2"), [&Skip::NoSpotTool { mouth: 4.0 }]);
    let said = format!("{}", Skip::NoSpotTool { mouth: 4.0 });
    assert_eq!(
        said,
        "no tool with a `Spot` preset has a cone 4 across at its mouth that stays inside it"
    );
    // A preset for another material is no preset, and that is said.
    let other = spotting().replace("Spot(tool=T9,", "Spot(material=\"steel\", tool=T9,");
    let proposal = proposed(PART, &other);
    assert!(!kinds(&proposal).contains(&"Spot"));
    assert!(matches!(
        whys(&proposal, "H1")[..],
        [Skip::NoPreset { run: "Spot", .. }]
    ));
}

#[test]
fn a_spot_stays_inside_a_hole_that_ends_in_a_point() {
    // Holes 1 deep that end in the point of the library's drill: the tip
    // of that point is 2.2 below the mouth, and a cone of 90 degrees 4
    // across at the mouth has its tip 2 below it.
    let blind = PART
        .replace(
            "loop=H1, low=-12, high=0, side=inside",
            "loop=H1, low=-1, high=0, side=inside, point=118",
        )
        .replace(
            "loop=H2, low=-12, high=0, side=inside",
            "loop=H2, low=-1, high=0, side=inside, point=118",
        );
    let proposal = proposed(&blind, &spotting());
    assert!(kinds(&proposal).contains(&"Spot"), "{:?}", proposal.skipped);
    let mill = machine(MILL).unwrap();
    plans_checks_and_fits_its_gaps(&blind, &proposal, &mill);
    // A cone of 60 degrees as wide there has its tip 3.5 below it, past
    // the hole's own.
    let sharp = spotting().replace("dia=10, point=90", "dia=10, point=60");
    let proposal = proposed(&blind, &sharp);
    assert!(!kinds(&proposal).contains(&"Spot"));
    assert!(kinds(&proposal).contains(&"Drill"));
    assert_eq!(whys(&proposal, "H1"), [&Skip::NoSpotTool { mouth: 4.0 }]);
}

#[test]
fn a_hole_whose_walls_state_a_chamfer_is_spotted_to_it() {
    let broken = PART.replace(
        "loop=H1, low=-12, high=0, side=inside",
        "loop=H1, low=-12, high=0, side=inside, chamfer=0.5",
    );
    let proposal = proposed(&broken, &spotting());
    let spots: Vec<&str> = proposal
        .runs
        .iter()
        .filter(|r| r.kind == "Spot")
        .map(|r| r.text.as_str())
        .collect();
    assert_eq!(
        spots,
        [
            "run Spot(setup=Top, tool=T9, holes=H1, feed=100, lift=5, spindle=2000, coolant=on, chamfer=0.5)",
            "run Spot(setup=Top, tool=T9, holes=H2, feed=100, lift=5, spindle=2000, coolant=on, mouth=4)",
        ]
    );
    let mill = machine(MILL).unwrap();
    plans_checks_and_fits_its_gaps(&broken, &proposal, &mill);
    // A chamfer is cut by a cone of 90 degrees and no other.
    let blunt = spotting().replace("dia=10, point=90", "dia=10, point=118");
    let proposal = proposed(&broken, &blunt);
    assert_eq!(whys(&proposal, "H1"), [&Skip::NoSpotTool { mouth: 5.0 }]);
    assert!(whys(&proposal, "H2").is_empty());
}

#[test]
fn a_tap_that_fits_a_hole_is_not_proposed_and_that_is_said() {
    let tapping = format!(
        "{LIBRARY}tool T6 Tap(dia=5, pitch=0.8, hole_dia=4, flute_len=15)\n\
         preset Threads Tap(tool=Tap, lift=5, spindle=400, coolant=on)\n"
    );
    let (plain, proposal) = (proposed(PART, LIBRARY), proposed(PART, &tapping));
    assert_eq!(proposal.runs, plain.runs);
    assert_eq!(proposal.tools, plain.tools);
    let why = Skip::NoThread {
        tool: "T6".to_string(),
        library: true,
    };
    assert_eq!(whys(&proposal, "H1"), [&why]);
    assert_eq!(whys(&proposal, "H2"), [&why]);
    // The hole 5 across is no hole the tap goes into.
    assert_eq!(whys(&proposal, "H3"), [&Skip::NoDrill { dia: 5.0 }]);
    assert_eq!(
        format!("{why}"),
        "nothing says it has a thread, which the library's T6 would cut"
    );
}

/// The part with a circle 3.8 across at the centre of each hole 4
/// across, which no surface is made from.
fn piloted() -> String {
    format!(
        "{PART}curve P1 Circle(frame=Mouth, centre=5 5, dia=3.8)\n\
         curve P2 Circle(frame=Mouth, centre=55 5, dia=3.8)\n"
    )
}

/// The library less its drill 4 across, with a drill 3.8 across and
/// something that brings a hole to 4.
fn finishing(tool: &str, run: &str) -> String {
    let library = LIBRARY.replace("tool T3 Drill(dia=4, point=118, flute_len=30)\n", "");
    format!(
        "{library}tool T4 Drill(dia=3.8, point=118, flute_len=30)\n\
         tool T5 {tool}(dia=4, flute_len=20)\n\
         preset Sizing {run}(tool={tool}, feed=80, lift=5, spindle=600, coolant=on)\n"
    )
}

#[test]
fn a_hole_with_a_narrower_circle_at_its_centre_is_drilled_there_and_reamed() {
    let text = piloted();
    let proposal = proposed(&text, &finishing("Reamer", "Ream"));
    assert_eq!(
        kinds(&proposal),
        ["Face", "Pocket", "Pocket", "Side", "Drill", "Ream"]
    );
    assert_eq!(
        run_of(&proposal, "Drill").text,
        "run Drill(setup=Top, tool=T4, holes=P1 P2, depth=12, feed=150, lift=5, spindle=2500, coolant=on)"
    );
    let ream = run_of(&proposal, "Ream");
    assert_eq!(
        ream.text,
        "run Ream(setup=Top, tool=T5, holes=H1 H2, depth=12, feed=80, lift=5, spindle=600, coolant=on)"
    );
    assert_eq!(ream.surfaces, ["H1Walls", "H2Walls"]);
    // Neither the holes nor the circles they are opened at are left out.
    for name in ["H1", "H2", "P1", "P2"] {
        assert!(whys(&proposal, name).is_empty(), "{name}");
    }
    let mill = machine(MILL).unwrap();
    plans_checks_and_fits_its_gaps(&text, &proposal, &mill);
}

#[test]
fn a_boring_bar_bores_what_no_reamer_reams() {
    let text = piloted();
    let proposal = proposed(&text, &finishing("BoringBar", "Bore"));
    assert_eq!(
        run_of(&proposal, "Bore").text,
        "run Bore(setup=Top, tool=T5, holes=H1 H2, depth=12, feed=80, lift=5, spindle=600, coolant=on)"
    );
    assert!(kinds(&proposal).contains(&"Drill"));
}

#[test]
fn the_circle_a_reamed_hole_is_opened_at_is_spotted() {
    let text = piloted();
    let library = format!("{}{SPOTTER}", finishing("Reamer", "Ream"));
    let proposal = proposed(&text, &library);
    assert_eq!(
        kinds(&proposal),
        ["Face", "Pocket", "Pocket", "Side", "Spot", "Drill", "Ream"]
    );
    let spot = run_of(&proposal, "Spot");
    assert!(spot.text.contains("holes=P1 P2"), "{}", spot.text);
    assert!(spot.text.contains("mouth=3.8"), "{}", spot.text);
    let mill = machine(MILL).unwrap();
    plans_checks_and_fits_its_gaps(&text, &proposal, &mill);
}

#[test]
fn a_reamer_with_no_circle_to_open_its_hole_at_is_not_proposed_and_that_is_said() {
    // The library that drills the holes 4 across, with a reamer as wide.
    let reaming = format!(
        "{LIBRARY}tool T5 Reamer(dia=4, flute_len=20)\n\
         preset Sizing Ream(tool=Reamer, feed=80, lift=5, spindle=600, coolant=on)\n"
    );
    let (plain, proposal) = (proposed(PART, LIBRARY), proposed(PART, &reaming));
    assert_eq!(proposal.runs, plain.runs);
    assert_eq!(proposal.tools, plain.tools);
    let why = Skip::NoNarrower {
        tool: "T5".to_string(),
        library: true,
    };
    assert_eq!(whys(&proposal, "H1"), [&why]);
    assert_eq!(
        format!("{why}"),
        "no narrower `Circle` at its centre says it is opened for the library's T5"
    );
}

#[test]
fn a_circle_no_drill_opens_is_left_out_for_its_drill_and_the_hole_is_drilled_as_it_was() {
    let text = piloted();
    // A reamer, and no drill 3.8 across.
    let reaming = format!(
        "{LIBRARY}tool T5 Reamer(dia=4, flute_len=20)\n\
         preset Sizing Ream(tool=Reamer, feed=80, lift=5, spindle=600, coolant=on)\n"
    );
    let proposal = proposed(&text, &reaming);
    assert_eq!(
        kinds(&proposal),
        ["Face", "Pocket", "Pocket", "Side", "Drill"]
    );
    assert!(run_of(&proposal, "Drill").text.contains("holes=H1 H2"));
    assert!(matches!(
        whys(&proposal, "P1")[..],
        [Skip::NoDrill { dia }] if (dia - 3.8).abs() < 1e-9
    ));
    // With nothing that brings a hole to size, a circle with no walls
    // is what it was.
    let proposal = proposed(&text, LIBRARY);
    assert_eq!(whys(&proposal, "P1"), [&Skip::NoWalls]);
    assert_eq!(whys(&proposal, "P2"), [&Skip::NoWalls]);
    assert!(run_of(&proposal, "Drill").text.contains("holes=H1 H2"));
}

#[test]
fn a_hole_whose_drill_is_refused_is_not_spotted() {
    // A drill with no feed is refused.
    let refused = spotting().replace("Drill(tool=Drill, feed=150,", "Drill(tool=Drill, feed=0,");
    let proposal = proposed(PART, &refused);
    assert!(!kinds(&proposal).contains(&"Drill"));
    assert!(!kinds(&proposal).contains(&"Spot"));
    assert!(proposal.tools.iter().all(|t| !t.starts_with("tool T9 ")));
    // The hole is left out once, for its drill.
    assert!(matches!(whys(&proposal, "H1")[..], [Skip::Refused(_)]));
    // What is left is what a library that does not spot is given.
    let unspotted = LIBRARY.replace("Drill(tool=Drill, feed=150,", "Drill(tool=Drill, feed=0,");
    assert_eq!(proposal, proposed(PART, &unspotted));
}

#[test]
fn a_hole_whose_narrower_circle_is_drilled_already_is_reamed_alone() {
    let text = piloted().replace(
        "setup Top",
        "tool T7 Drill(dia=3.8, point=118, flute_len=30)\nsetup Top",
    ) + "run Drill(setup=Top, tool=T7, holes=P1 P2, depth=12, feed=150, lift=5, spindle=2500, coolant=on)\n";
    let proposal = proposed(&text, &finishing("Reamer", "Ream"));
    assert_eq!(
        kinds(&proposal),
        ["Face", "Pocket", "Pocket", "Side", "Ream"]
    );
    assert_eq!(whys(&proposal, "P1"), [&Skip::Cut]);
    assert!(whys(&proposal, "H1").is_empty());
    let mill = machine(MILL).unwrap();
    plans_checks_and_fits_its_gaps(&text, &proposal, &mill);
}

/// The library with a tap 5 across of pitch 0.8 that goes into a hole 4
/// across, and a preset it taps with.
fn tapping() -> String {
    format!(
        "{LIBRARY}tool T6 Tap(dia=5, pitch=0.8, hole_dia=4, flute_len=15)\n\
         preset Threads Tap(tool=Tap, lift=5, spindle=400, coolant=on)\n"
    )
}

/// The part with these of its holes 4 across stating a thread.
fn threaded(holes: &[&str], thread: &str) -> String {
    let mut text = PART.to_string();
    for hole in holes {
        let plain = format!("curve {hole} Circle(frame=Mouth, centre=5{} 5, dia=4)", {
            if *hole == "H1" {
                ""
            } else {
                "5"
            }
        });
        assert!(text.contains(&plain), "{plain}");
        let stated = plain.replace("dia=4)", &format!("dia=4, thread={thread})"));
        text = text.replace(&plain, &stated);
    }
    text
}

#[test]
fn a_hole_that_states_a_thread_is_drilled_and_tapped() {
    let text = threaded(&["H1", "H2"], "5 0.8");
    let proposal = proposed(&text, &tapping());
    assert_eq!(
        kinds(&proposal),
        ["Face", "Pocket", "Pocket", "Side", "Drill", "Tap"]
    );
    let tap = run_of(&proposal, "Tap");
    assert_eq!(
        tap.text,
        "run Tap(setup=Top, tool=T6, holes=H1 H2, depth=12, lift=5, spindle=400, coolant=on)"
    );
    assert_eq!(tap.surfaces, ["H1Walls", "H2Walls"]);
    assert_eq!(tap.preset, "Threads");
    assert!(run_of(&proposal, "Drill").text.contains("holes=H1 H2"));
    assert!(proposal
        .tools
        .contains(&"tool T6 Tap(dia=5, pitch=0.8, hole_dia=4, flute_len=15)".to_string()));
    assert!(whys(&proposal, "H1").is_empty());
    assert!(whys(&proposal, "H2").is_empty());
    let mill = machine(MILL).unwrap();
    plans_checks_and_fits_its_gaps(&text, &proposal, &mill);
    // What is proposed is sound: the tap is the one the holes state.
    let written = proposal.applied(&text).unwrap();
    assert!(crate::sound(&written, Some(&mill)).is_ok());
}

#[test]
fn a_hole_that_states_a_thread_is_spotted_before_it_is_drilled_and_tapped() {
    let text = threaded(&["H1", "H2"], "5 0.8");
    let proposal = proposed(&text, &format!("{}{SPOTTER}", tapping()));
    assert_eq!(
        kinds(&proposal),
        ["Face", "Pocket", "Pocket", "Side", "Spot", "Drill", "Tap"]
    );
    assert!(run_of(&proposal, "Spot").text.contains("holes=H1 H2"));
}

#[test]
fn only_the_holes_that_state_a_thread_are_tapped() {
    let text = threaded(&["H1"], "5 0.8");
    let proposal = proposed(&text, &tapping());
    assert_eq!(
        kinds(&proposal),
        ["Face", "Pocket", "Pocket", "Side", "Drill", "Tap", "Drill"]
    );
    assert!(run_of(&proposal, "Tap").text.contains("holes=H1,"));
    assert!(whys(&proposal, "H1").is_empty());
    // The hole as wide that states none is drilled, and what the tap
    // would do is said of it.
    let why = Skip::NoThread {
        tool: "T6".to_string(),
        library: true,
    };
    assert_eq!(whys(&proposal, "H2"), [&why]);
}

#[test]
fn a_thread_no_tap_cuts_is_said_and_the_hole_is_still_drilled() {
    let plain = proposed(PART, LIBRARY);
    // A tap of another pitch.
    let text = threaded(&["H1", "H2"], "5 0.5");
    let proposal = proposed(&text, &tapping());
    assert_eq!(proposal.runs, plain.runs);
    assert_eq!(proposal.tools, plain.tools);
    let why = Skip::NoTap {
        dia: 5.0,
        pitch: 0.5,
    };
    assert_eq!(whys(&proposal, "H1"), [&why]);
    assert_eq!(whys(&proposal, "H2"), [&why]);
    assert_eq!(
        format!("{why}"),
        "no `Tap` cuts its thread 5 across with a pitch of 0.5"
    );
    // No tap at all.
    let text = threaded(&["H1", "H2"], "5 0.8");
    let proposal = proposed(&text, LIBRARY);
    assert_eq!(proposal.runs, plain.runs);
    assert!(matches!(whys(&proposal, "H1")[..], [Skip::NoTap { .. }]));
}

#[test]
fn a_hole_that_is_not_its_tap_s_drill_size_is_said_and_still_drilled() {
    let plain = proposed(PART, LIBRARY);
    let text = threaded(&["H1", "H2"], "5 0.8");
    let library = tapping().replace("hole_dia=4,", "hole_dia=4.2,");
    let proposal = proposed(&text, &library);
    assert_eq!(proposal.runs, plain.runs);
    let why = Skip::TapHole {
        tool: "T6".to_string(),
        library: true,
        into: 4.2,
    };
    assert_eq!(whys(&proposal, "H1"), [&why]);
    assert_eq!(
        format!("{why}"),
        "the library's T6 cuts its thread and goes into a hole 4.2 across, which it is not"
    );
}

#[test]
fn a_tap_with_no_preset_or_one_that_is_refused_is_said_and_the_hole_is_still_drilled() {
    let plain = proposed(PART, LIBRARY);
    let text = threaded(&["H1", "H2"], "5 0.8");
    let unset = tapping().replace(
        "preset Threads Tap(tool=Tap, lift=5, spindle=400, coolant=on)\n",
        "",
    );
    let proposal = proposed(&text, &unset);
    assert_eq!(proposal.runs, plain.runs);
    assert!(matches!(
        whys(&proposal, "H1")[..],
        [Skip::NoPreset { run: "Tap", .. }]
    ));
    // A tap that turns at no speed is refused.
    let still = tapping().replace("spindle=400", "spindle=0");
    let proposal = proposed(&text, &still);
    assert_eq!(proposal.runs, plain.runs);
    assert!(matches!(whys(&proposal, "H1")[..], [Skip::Refused(_)]));
    assert!(matches!(whys(&proposal, "H2")[..], [Skip::Refused(_)]));
}

#[test]
fn a_hole_that_states_a_thread_is_not_opened_for_a_reamer() {
    // A reamer as wide as the hole and a narrower circle at its centre:
    // the thread says what the hole is.
    let text = threaded(&["H1", "H2"], "5 0.8")
        + "curve P1 Circle(frame=Mouth, centre=5 5, dia=3.8)\n\
           curve P2 Circle(frame=Mouth, centre=55 5, dia=3.8)\n";
    let library = format!(
        "{}tool T4 Drill(dia=3.8, point=118, flute_len=30)\n\
         tool T5 Reamer(dia=4, flute_len=20)\n\
         preset Sizing Ream(tool=Reamer, feed=80, lift=5, spindle=600, coolant=on)\n",
        tapping()
    );
    let proposal = proposed(&text, &library);
    assert_eq!(
        kinds(&proposal),
        ["Face", "Pocket", "Pocket", "Side", "Drill", "Tap"]
    );
    assert!(whys(&proposal, "H1").is_empty());
}

#[test]
fn a_hole_that_ends_in_a_point_is_tapped_to_where_its_full_diameter_ends() {
    let mut text = threaded(&["H1", "H2"], "5 0.8");
    for hole in ["H1", "H2"] {
        let through = format!("loop={hole}, low=-12, high=0, side=inside)");
        assert!(text.contains(&through));
        let blind = format!("loop={hole}, low=-6, high=0, side=inside, point=118)");
        text = text.replace(&through, &blind);
    }
    let proposal = proposed(&text, &tapping());
    assert_eq!(
        kinds(&proposal),
        ["Face", "Pocket", "Pocket", "Side", "Drill", "Tap"]
    );
    assert!(run_of(&proposal, "Drill").text.contains("depth=6,"));
    assert!(run_of(&proposal, "Tap").text.contains("depth=6,"));
    assert!(whys(&proposal, "H1").is_empty());
    let mill = machine(MILL).unwrap();
    plans_checks_and_fits_its_gaps(&text, &proposal, &mill);
}
