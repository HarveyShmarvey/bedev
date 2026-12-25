//! What is said of what is left out besides why: where it is, the tool
//! that came nearest, and where a tool that touched stood.

use bedev_math::V3;
use bedev_surface::Outline;

use super::*;
use crate::sound::{drill_reaches, fits_loops};

/// A case of the oracle's as its file has it, with none of its tools or
/// runs.
fn bare(case: &str) -> String {
    let mut out = String::new();
    let mut left_out = false;
    for line in case.lines() {
        if line.starts_with("run ") || line.starts_with("tool ") {
            left_out = true;
        } else if !line.starts_with(' ') {
            left_out = false;
        }
        if !left_out {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn left<'a>(proposal: &'a Proposal, name: &str) -> &'a Skipped {
    let found = proposal.skipped.iter().find(|s| s.name == name);
    found.unwrap_or_else(|| panic!("`{name}` is not left out: {}", proposal.text()))
}

/// The library's tool that came nearest, which the library keeps.
fn nearest<'a>(library: &'a Library, skipped: &Skipped) -> &'a Tool {
    let nearest = skipped.nearest.as_ref();
    let nearest = nearest.unwrap_or_else(|| panic!("no tool came nearest: {skipped:?}"));
    assert!(nearest.library, "{nearest:?}");
    let kept = library.tools.iter().find(|t| t.tool.name == nearest.tool);
    &kept.unwrap_or_else(|| panic!("{nearest:?}")).tool.tool
}

fn of_kind(library: &Library, kind: Kind) -> impl Iterator<Item = &Tool> {
    let tools = library.tools.iter().map(|t| &t.tool.tool);
    tools.filter(move |t| t.kind == kind)
}

/// Everything left out is somewhere on what it is: a surface's place is
/// a point of the surface, and a hole's the centre of its mouth, each
/// with the direction its tool stands along.
fn every_place_is_on_what_is_left_out(text: &str, proposal: &Proposal) {
    let project = Project::read(text).unwrap();
    for skipped in &proposal.skipped {
        let surface = project.surfaces.iter().find(|s| s.name == skipped.name);
        match surface {
            Some(surface) => {
                let off = surface.distance_tool_side(skipped.place);
                assert!(off.abs() < 1e-9, "{skipped:?} is {off} off its surface");
                assert_eq!(skipped.axis, surface.axis(), "{skipped:?}");
            }
            None => {
                let curve = project.curves.iter().position(|c| c.name == skipped.name);
                let facts = project.hole_facts(curve.unwrap(), None).unwrap();
                assert_eq!(skipped.place, facts.mouth, "{skipped:?}");
                assert_eq!(skipped.axis, facts.heights.axis, "{skipped:?}");
            }
        }
        assert!((skipped.axis.length() - 1.0).abs() < 1e-12, "{skipped:?}");
    }
}

/// How far a point of a surface is from the loop it is drawn with, and
/// how high it is over the loop's plane.
fn on_loop(project: &Project, surface: &str, place: P3) -> (f64, f64) {
    let surface = project.surfaces.iter().find(|s| s.name == surface).unwrap();
    match &surface.kind {
        SurfaceKind::Region(floor) => {
            let (uv, height) = floor.locate(place);
            let loops = std::iter::once(floor.true_outline()).chain(floor.true_islands());
            let off = loops.map(|l| l.off(uv)).fold(f64::INFINITY, f64::min);
            (off, height)
        }
        SurfaceKind::Extrude(walls) => {
            let (uv, height) = walls.locate(place);
            (walls.true_outline().off(uv), height)
        }
        SurfaceKind::Ruled(_) => panic!("ruled walls have two loops"),
    }
}

#[test]
fn a_corner_no_tool_fits_is_where_what_is_left_out_is_and_the_narrowest_tool_came_nearest() {
    let narrow = LIBRARY.replace("dia=8, flute_len=30", "dia=10.5, flute_len=30");
    let library = Library::read(&narrow).unwrap();
    let proposal = proposed(PART, &narrow);
    every_place_is_on_what_is_left_out(PART, &proposal);
    let project = Project::read(PART).unwrap();
    // The centres of the pocket's four arcs of radius 5.
    let centres = [[15.0, 15.0], [40.0, 15.0], [40.0, 25.0], [15.0, 25.0]];
    for (at, name) in [(1, "Floor"), (2, "Walls")] {
        let skipped = left(&proposal, name);
        assert_eq!(skipped.why, Skip::Corner { radius: 5.0 });
        // It is on the loop, at the height the tool's tip goes to, on an
        // arc of that radius.
        let (off, height) = on_loop(&project, name, skipped.place);
        assert!(off < 1e-9 && height.abs() < 1e-9, "{skipped:?}");
        let (x, y) = (skipped.place.x, skipped.place.y);
        let from_centre = |c: &[f64; 2]| ((x - c[0]).powi(2) + (y - c[1]).powi(2)).sqrt();
        assert!(
            centres.iter().any(|c| (from_centre(c) - 5.0).abs() < 1e-9),
            "{skipped:?}"
        );
        // The tool is refused for the arc, and no end mill is narrower.
        let tool = nearest(&library, skipped);
        let facts = project.surface_facts(at, None).unwrap();
        assert_eq!(fits_loops(tool, &facts), Err(Unfit::Corner { radius: 5.0 }));
        assert!(of_kind(&library, Kind::Endmill).all(|other| other.dia >= tool.dia));
        assert_eq!(tool.dia, 10.5);
    }
}

#[test]
fn a_sharp_corner_is_the_place_and_no_tool_came_nearest_it() {
    // The loop of the region over the part turns toward a tool inside it
    // at every corner, and the first is where it starts.
    let project = Project::read(PART).unwrap();
    let sharp = Skip::Corner { radius: 0.0 };
    let (place, axis) = place::of(&project, 0, &sharp);
    assert_eq!(place, P3::new(-1.0, -1.0, 10.0));
    assert_eq!(axis, V3::new(0.0, 0.0, 1.0));
    // The pocket's loop has an arc at every corner, so it has no such
    // place, and one of its floor's is given.
    let (place, _) = place::of(&project, 1, &sharp);
    assert_eq!(place, place::of(&project, 1, &Skip::NoSetup).0);
    assert_eq!(project.surfaces[1].distance_tool_side(place), 0.0);
}

#[test]
fn a_gap_no_tool_goes_through_is_where_what_is_left_out_is() {
    let text = bosses(6.0);
    let library = Library::read(LIBRARY).unwrap();
    let proposal = proposed(&text, LIBRARY);
    every_place_is_on_what_is_left_out(&text, &proposal);
    let project = Project::read(&text).unwrap();
    let loop_of = |name: &str| -> Outline {
        let curve = project.curves.iter().find(|c| c.name == name).unwrap();
        curve.outline().unwrap()
    };
    for (at, name, own, other) in [
        (0, "Floor", "Left", "Right"),
        (2, "LeftWalls", "Left", "Right"),
        (3, "RightWalls", "Right", "Left"),
    ] {
        let skipped = left(&proposal, name);
        assert_eq!(skipped.why, Skip::Gap { gap: 6.0 });
        // It is on one of the two loops the gap is between, the gap from
        // the other, at the height the tool's tip goes to.
        let (off, height) = on_loop(&project, name, skipped.place);
        assert!(off < 1e-9 && height.abs() < 1e-9, "{skipped:?}");
        let uv = [skipped.place.x, skipped.place.y];
        assert!(loop_of(own).off(uv) < 1e-9, "{skipped:?}");
        assert!((loop_of(other).off(uv) - 6.0).abs() < 1e-9, "{skipped:?}");
        // The tool fits the arcs and is refused for the gap, and no end
        // mill is narrower.
        let tool = nearest(&library, skipped);
        let facts = project.surface_facts(at, None).unwrap();
        assert_eq!(fits_loops(tool, &facts), Err(Unfit::Gap { gap: 6.0 }));
        assert!(of_kind(&library, Kind::Endmill).all(|other| other.dia >= tool.dia));
    }
}

#[test]
fn where_two_loops_come_nearest_is_found_between_arcs_and_lines() {
    // A circle of radius 5 about (20, 0) is 3 from the line x = 12, at
    // (15, 0), and 4 from a circle of radius 2 about (9, 0) inside a
    // square whose side is that line.
    let round = Outline::circle([20.0, 0.0], 5.0);
    let square = Outline::polygon(vec![[2.0, -10.0], [12.0, -10.0], [12.0, 10.0], [2.0, 10.0]]);
    let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9;
    let at = place::narrowest([(&round, &square)].into_iter()).unwrap();
    assert!(near(at, [15.0, 0.0]), "{at:?}");
    let at = place::narrowest([(&square, &round)].into_iter()).unwrap();
    assert!(near(at, [12.0, 0.0]), "{at:?}");
    let small = Outline::circle([9.0, 0.0], 2.0);
    let at = place::narrowest([(&small, &round)].into_iter()).unwrap();
    assert!(near(at, [11.0, 0.0]), "{at:?}");
    // One circle within another: 1 apart where they come nearest.
    let within = Outline::circle([22.0, 0.0], 2.0);
    let at = place::narrowest([(&round, &within)].into_iter()).unwrap();
    assert!(near(at, [25.0, 0.0]), "{at:?}");
    let at = place::narrowest([(&within, &round)].into_iter()).unwrap();
    assert!(near(at, [24.0, 0.0]), "{at:?}");
    // The nearest of several pairs is the one given.
    let pairs = [(&round, &square), (&round, &within)];
    let at = place::narrowest(pairs.into_iter()).unwrap();
    assert!(near(at, [25.0, 0.0]), "{at:?}");
}

/// End mills for the grooved block, a preset for their `Side` runs, and
/// whatever cutters on a neck are asked for.
fn grooving(cutters: &str) -> String {
    format!(
        "\
units mm
tool T1 Endmill(dia=16, flute_len=30)
{cutters}preset Walls Side(stepdown=4, direction=climb, chord=0.005, feed=600, plunge=300, lift=5, spindle=8000, coolant=on)
"
    )
}

#[test]
fn walls_the_part_stands_over_are_left_out_where_it_does_with_the_cutter_that_came_nearest() {
    let text = bare(include_str!(
        "../../../../bedev-oracle/cases/side_groove.part"
    ));
    let project = Project::read(&text).unwrap();
    let walls = project.surfaces[1].extrude().unwrap();
    let overhung = |cutters: &str| {
        let library = grooving(cutters);
        let proposal = proposed(&text, &library);
        every_place_is_on_what_is_left_out(&text, &proposal);
        let skipped = left(&proposal, "GrooveWalls").clone();
        assert_eq!(skipped.why, Skip::Overhung, "{}", proposal.text());
        // It is on the walls' loop at their high end, and the part
        // stands just over it, no more than 1 to the tool's side.
        let (off, height) = on_loop(&project, "GrooveWalls", skipped.place);
        assert!(off < 1e-9 && (height - walls.high()).abs() < 1e-9);
        let (uv, _) = walls.locate(skipped.place);
        let stands = (0..360).step_by(5).any(|degrees| {
            let (sin, cos) = (degrees as f64).to_radians().psin_cos();
            [NEAR, 1.0].iter().any(|d| {
                let beside = [uv[0] + d * cos, uv[1] + d * sin];
                project.finished(walls.at(beside, walls.high() + NEAR)) < 0.0
            })
        });
        assert!(stands, "{skipped:?}");
        (Library::read(&library).unwrap(), skipped)
    };
    // There is no cutter on a neck, so none came nearest.
    let (_, skipped) = overhung("");
    assert_eq!(skipped.nearest, None);
    // Both are thicker than the groove is high, 6: the thinner is
    // nearer, whichever is kept first.
    for cutters in [
        "tool T7 TSlotCutter(dia=25, flute_len=8, neck_dia=10, neck_len=20)\n\
         tool T8 TSlotCutter(dia=20, flute_len=7, neck_dia=10, neck_len=20)\n",
        "tool T7 TSlotCutter(dia=20, flute_len=7, neck_dia=10, neck_len=20)\n\
         tool T8 TSlotCutter(dia=25, flute_len=8, neck_dia=10, neck_len=20)\n",
    ] {
        let (library, skipped) = overhung(cutters);
        let tool = nearest(&library, &skipped);
        assert_eq!(tool.flute_len, Some(7.0));
        let thick = |t: &Tool| t.flute_len.unwrap();
        assert!(thick(tool) > walls.high() - walls.low());
        assert!(of_kind(&library, Kind::TSlotCutter).all(|other| thick(other) >= thick(tool)));
    }
}

#[test]
fn walls_with_a_round_at_their_foot_no_tool_has_are_left_out_at_the_round() {
    let text = bare(include_str!(
        "../../../../bedev-oracle/cases/pocket_foot.part"
    ));
    let library = "\
units mm
tool T1 Endmill(dia=10, flute_len=30)
tool T2 Endmill(dia=8, flute_len=30, corner_radius=0.5)
tool T3 Endmill(dia=6, flute_len=30, corner_radius=2)
tool T4 Endmill(dia=4, flute_len=30, corner_radius=1)
preset Walls Side(tool=Endmill, stepdown=4, direction=climb, chord=0.005, feed=600, plunge=300, lift=5, spindle=8000, coolant=on)
";
    let proposal = proposed(&text, library);
    let library = Library::read(library).unwrap();
    let project = Project::read(&text).unwrap();
    for name in ["PocketWalls", "BossWalls"] {
        let skipped = left(&proposal, name);
        assert_eq!(skipped.why, Skip::FootRound { radius: 1.5 });
        // It is on the walls' loop, where the round meets them.
        let (off, height) = on_loop(&project, name, skipped.place);
        assert!(off < 1e-9 && (height - 1.5).abs() < 1e-9, "{skipped:?}");
        assert_eq!(skipped.axis, V3::new(0.0, 0.0, 1.0));
        // No end mill has a corner nearer the round's radius: of the two
        // that are 0.5 from it, the wider is tried first.
        let tool = nearest(&library, skipped);
        let off = |t: &Tool| (t.corner_radius.unwrap_or(0.0) - 1.5).abs();
        assert!(off(tool) > SAME);
        assert!(of_kind(&library, Kind::Endmill).all(|other| off(other) >= off(tool)));
        assert_eq!(tool.dia, 6.0);
    }
}

#[test]
fn a_hole_too_deep_for_every_drill_says_the_one_whose_flutes_fall_short_by_least() {
    // The holes go 12 below the blank's top and a point of 1.2 further.
    for drills in [
        "tool T3 Drill(dia=4, point=118, flute_len=12)\ntool T4 Drill(dia=4, point=118, flute_len=13)\n",
        "tool T3 Drill(dia=4, point=118, flute_len=13)\ntool T4 Drill(dia=4, point=118, flute_len=12)\n",
        "tool T3 Drill(dia=4, point=118)\ntool T4 Drill(dia=4, point=118, flute_len=13)\n",
    ] {
        let short = LIBRARY.replace("tool T3 Drill(dia=4, point=118, flute_len=30)\n", drills);
        assert_ne!(short, LIBRARY);
        let library = Library::read(&short).unwrap();
        let proposal = proposed(PART, &short);
        every_place_is_on_what_is_left_out(PART, &proposal);
        let project = Project::read(PART).unwrap();
        let skipped = left(&proposal, "H1");
        assert!(matches!(skipped.why, Skip::TooDeep { .. }), "{skipped:?}");
        assert_eq!(skipped.place, P3::new(5.0, 5.0, 10.0));
        assert_eq!(skipped.axis, V3::new(0.0, 0.0, 1.0));
        let tool = nearest(&library, skipped);
        let h1 = project.curves.iter().position(|c| c.name == "H1");
        let facts = project.hole_facts(h1.unwrap(), None).unwrap();
        let short_by = |t: &Tool| match (drill_reaches(t, &facts), t.flute_len) {
            (Err(Unfit::TooDeep { depth }), Some(flutes)) => depth - flutes,
            (Err(_), None) => f64::INFINITY,
            other => panic!("{other:?}"),
        };
        assert!(of_kind(&library, Kind::Drill).all(|other| short_by(other) >= short_by(tool)));
        assert_eq!(tool.flute_len, Some(13.0));
    }
}

#[test]
fn a_hole_no_drill_is_as_wide_as_says_the_drill_nearest_its_width() {
    let drills = LIBRARY.replace(
        "tool T3 Drill",
        "tool T5 Drill(dia=5.5, flute_len=30)\n\
         tool T6 Drill(dia=4.8, flute_len=30)\n\
         tool T7 Drill(dia=4.8, point=118, flute_len=30)\n\
         tool T3 Drill",
    );
    let library = Library::read(&drills).unwrap();
    let proposal = proposed(PART, &drills);
    every_place_is_on_what_is_left_out(PART, &proposal);
    let skipped = left(&proposal, "H3");
    assert_eq!(skipped.why, Skip::NoDrill { dia: 5.0 });
    assert_eq!(skipped.place, P3::new(55.0, 35.0, 10.0));
    // No drill is nearer its width, and of the two nearest the one that
    // states a point is nearer than the one that states none.
    let tool = nearest(&library, skipped);
    let off = |t: &Tool| (t.dia - 5.0).abs();
    assert!(off(tool) > SAME);
    assert!(of_kind(&library, Kind::Drill).all(|other| off(other) >= off(tool)));
    assert_eq!((tool.dia, tool.point), (4.8, Some(118.0)));
}

#[test]
fn a_spot_no_tool_makes_says_the_tool_whose_cone_came_nearest() {
    let spotting = |tools: &str| {
        let preset = |tool: &str| {
            format!("preset {tool}Spots Spot(tool={tool}, feed=100, lift=5, spindle=2000, coolant=on)\n")
        };
        format!("{LIBRARY}{tools}{}{}", preset("T8"), preset("T9"))
    };
    // Cones 3 and 3.5 across are narrower than the mouth of a hole 4
    // across: the wider is nearer, whichever is kept first.
    for tools in [
        "tool T8 Drill(dia=3, point=90, flute_len=12)\ntool T9 Drill(dia=3.5, point=90, flute_len=12)\n",
        "tool T8 Drill(dia=3.5, point=90, flute_len=12)\ntool T9 Drill(dia=3, point=90, flute_len=12)\n",
    ] {
        let narrow = spotting(tools);
        let library = Library::read(&narrow).unwrap();
        let proposal = proposed(PART, &narrow);
        every_place_is_on_what_is_left_out(PART, &proposal);
        let skipped = left(&proposal, "H1");
        assert_eq!(skipped.why, Skip::NoSpotTool { mouth: 4.0 });
        assert_eq!(skipped.place, P3::new(5.0, 5.0, 10.0));
        assert_eq!(nearest(&library, skipped).dia, 3.5);
    }
    // Holes 1 deep that end in a point whose tip is 2.2 below the mouth:
    // a cone of 60 degrees as wide as the mouth has its tip 3.46 below
    // it, and one of 80 degrees 2.38, which is nearer.
    let blind = PART
        .replace(
            "loop=H1, low=-12, high=0, side=inside",
            "loop=H1, low=-1, high=0, side=inside, point=118",
        )
        .replace(
            "loop=H2, low=-12, high=0, side=inside",
            "loop=H2, low=-1, high=0, side=inside, point=118",
        );
    let sharp = spotting(
        "tool T8 Drill(dia=10, point=60, flute_len=12)\ntool T9 Drill(dia=10, point=80, flute_len=12)\n",
    );
    let library = Library::read(&sharp).unwrap();
    let proposal = proposed(&blind, &sharp);
    let skipped = left(&proposal, "H1");
    assert_eq!(skipped.why, Skip::NoSpotTool { mouth: 4.0 });
    let tool = nearest(&library, skipped);
    assert_eq!(tool.point, Some(80.0));
}

#[test]
fn a_tool_that_touched_says_where_it_stood_and_where_it_went_deepest() {
    let wide = LIBRARY
        .replace("dia=8, flute_len=30", "dia=8, flute_len=3, shank_dia=10")
        .replace("stepover=3, stepdown=4,", "stepover=3, stepdown=2,");
    let proposal = proposed(PART, &wide);
    every_place_is_on_what_is_left_out(PART, &proposal);
    let project = Project::read(PART).unwrap();
    let skipped = left(&proposal, "Floor");
    let Skip::Refused(Refusal::Touches(tried)) = &skipped.why else {
        panic!("{skipped:?}");
    };
    let (at, stood) = (tried.why.at, tried.why.stood);
    // The tool stood along the floor's axis with its tip down in the
    // blank, no lower than the floor.
    assert_eq!(stood.axis, project.surfaces[1].axis());
    assert!((6.0 - 1e-9..12.0).contains(&stood.tip.z), "{stood:?}");
    // Where it went deepest is in the blank, and above the flutes of the
    // tool as it stood, which is where the step took it lowest: no
    // nearer the tip's height than the flutes are long, less the cell
    // the stock is looked at by.
    assert!(project.stock.distance(at) < 0.0, "{at:?}");
    let cell = project.fineness(TOLERANCE).unwrap().cell;
    let above = (at - stood.tip).dot(stood.axis);
    assert!(above >= 3.0 - cell, "{above} above the tip: {tried:?}");
}
