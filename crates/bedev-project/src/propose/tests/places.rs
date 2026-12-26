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

/// A block 10 high with a pocket through it whose walls lean: square
/// loops with the tool inside them, 16 across at the bottom and 18 at
/// the top, on a machine whose table turns the part.
const LEANING: &str = "\
units mm
stock Box(w=40, l=40, h=10, x=-20, y=-20, z=10)
setup Top(offset=G54, sits=0 0 -320)
frame Base(origin=0 0 0, normal=0 0 1, u=1 0 0)
frame Rim(origin=0 0 10, normal=0 0 1, u=1 0 0)
curve Foot Loop(frame=Base, -8 -8, 8 -8, 8 8, -8 8)
curve Lip Loop(frame=Rim, -9 -9, 9 -9, 9 9, -9 9)
surface Pocket Ruled(low=Foot, high=Lip, side=inside)
";

#[test]
fn ruled_walls_with_a_sharp_inside_corner_are_left_out_at_it_and_no_tool_came_nearest() {
    let trunnion = machine(include_str!(
        "../../../../bedev-oracle/cases/trunnion_mill.machine"
    ));
    let library = Library::read(LIBRARY).unwrap();
    let proposal = propose(
        LEANING,
        &trunnion.unwrap(),
        &library,
        &asked(Scope::Project),
    )
    .unwrap();
    every_place_is_on_what_is_left_out(LEANING, &proposal);
    let skipped = left(&proposal, "Pocket");
    assert_eq!(skipped.why, Skip::Corner { radius: 0.0 });
    // No tool is measured against a sharp corner.
    assert_eq!(skipped.nearest, None);
    assert_eq!(skipped.axis, V3::new(0.0, 0.0, 1.0));
    // It is a corner of the walls' low loop.
    let (x, y, z) = (skipped.place.x, skipped.place.y, skipped.place.z);
    assert_eq!((x.abs(), y.abs(), z), (8.0, 8.0, 0.0), "{skipped:?}");
    // Nothing is proposed for the walls, and what is said of them names
    // no tool.
    assert!(proposal.runs.is_empty(), "{}", proposal.text());
    let line = "# Not proposed: Pocket: no tool goes into its sharp inside corner\n";
    assert_eq!(proposal.text(), line);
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

/// A block 20 high with a slot 6 deep down from its top, and under the
/// slot a pocket 6 high that is wider than it all round, its corners
/// rounded to 3: the part stands over the pocket's walls.
const UNDERCUT: &str = "\
units mm
stock Box(w=60, l=40, h=20, x=0, y=0, z=20)
setup Top(offset=G54, sits=0 0 0)

frame Deck(origin=0 0 20, normal=0 0 1, u=1 0 0)
frame Shelf(origin=0 0 8, normal=0 0 1, u=1 0 0)
curve Mouth Loop(frame=Deck
    23 12
    37 12
    arc 37 15 ccw
    40 15
    40 25
    arc 37 25 ccw
    37 28
    23 28
    arc 23 25 ccw
    20 25
    20 15
    arc 23 15 ccw
)
curve Under Loop(frame=Shelf
    13 5
    47 5
    arc 47 8 ccw
    50 8
    50 32
    arc 47 32 ccw
    47 35
    13 35
    arc 13 32 ccw
    10 32
    10 8
    arc 13 8 ccw
)
surface Slot Extrude(loop=Mouth, low=-6, high=0, side=inside)
surface Undercut Extrude(loop=Under, low=0, high=6, side=inside)
";

#[test]
fn walls_the_part_stands_over_whose_arcs_no_thin_cutter_fits_say_the_narrowest_thin_cutter() {
    let project = Project::read(UNDERCUT).unwrap();
    let at = project.surfaces.iter().position(|s| s.name == "Undercut");
    let facts = project.surface_facts(at.unwrap(), None).unwrap();
    let high = facts.heights.high - facts.heights.low;
    // Two cutters no thicker than the pocket is high, 6, each wider
    // than its arcs of radius 3, and one narrower than both that is
    // thicker than it is high: the narrower of the two thin ones is
    // nearest, whichever is kept first.
    for cutters in [
        "tool T7 TSlotCutter(dia=16, flute_len=4, neck_dia=6, neck_len=20)\n\
         tool T8 TSlotCutter(dia=12, flute_len=5, neck_dia=6, neck_len=20)\n\
         tool T9 TSlotCutter(dia=10, flute_len=7, neck_dia=6, neck_len=20)\n",
        "tool T7 TSlotCutter(dia=10, flute_len=7, neck_dia=6, neck_len=20)\n\
         tool T8 TSlotCutter(dia=12, flute_len=5, neck_dia=6, neck_len=20)\n\
         tool T9 TSlotCutter(dia=16, flute_len=4, neck_dia=6, neck_len=20)\n",
    ] {
        let text = grooving(cutters);
        let library = Library::read(&text).unwrap();
        let proposal = proposed(UNDERCUT, &text);
        every_place_is_on_what_is_left_out(UNDERCUT, &proposal);
        let skipped = left(&proposal, "Undercut");
        assert_eq!(skipped.why, Skip::Overhung, "{}", proposal.text());
        let tool = nearest(&library, skipped);
        let thin = |t: &Tool| t.flute_len.unwrap() <= high;
        assert!(thin(tool), "{tool:?}");
        assert_eq!(fits_loops(tool, &facts), Err(Unfit::Corner { radius: 3.0 }));
        let cutters = || of_kind(&library, Kind::TSlotCutter);
        assert!(cutters().filter(|t| thin(t)).all(|t| t.dia >= tool.dia));
        assert!(cutters().any(|t| t.dia < tool.dia));
        assert_eq!(tool.dia, 12.0);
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
        // The depth said is as deep as the hole and that drill's point
        // go.
        let depth = facts.heights.below_top + tool.point_len().unwrap();
        assert_eq!(skipped.why, Skip::TooDeep { depth });
    }
}

#[test]
fn a_hole_too_deep_says_how_deep_it_goes_with_the_point_of_the_drill_that_came_nearest() {
    // The holes go through, so a drill with any point fits them. They
    // go 14 below the blank's top: the first drill's point goes 1.2
    // further, and its flutes are 1.2 short; the second's goes 2
    // further, and its flutes are 0.5 short.
    let short = LIBRARY.replace(
        "tool T3 Drill(dia=4, point=118, flute_len=30)\n",
        "tool T3 Drill(dia=4, point=118, flute_len=14)\ntool T4 Drill(dia=4, point=90, flute_len=15.5)\n",
    );
    assert_ne!(short, LIBRARY);
    let library = Library::read(&short).unwrap();
    let proposal = proposed(PART, &short);
    let project = Project::read(PART).unwrap();
    let h1 = project.curves.iter().position(|c| c.name == "H1");
    let facts = project.hole_facts(h1.unwrap(), None).unwrap();
    let skipped = left(&proposal, "H1");
    let tool = nearest(&library, skipped);
    assert_eq!(tool.point, Some(90.0));
    let Skip::TooDeep { depth } = skipped.why else {
        panic!("{skipped:?}");
    };
    assert_eq!(drill_reaches(tool, &facts), Err(Unfit::TooDeep { depth }));
    assert!((depth - 16.0).abs() < 1e-9, "{depth}");
    assert!(of_kind(&library, Kind::Drill)
        .any(|other| { drill_reaches(other, &facts) != Err(Unfit::TooDeep { depth }) }));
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

#[test]
fn what_is_left_out_is_said_with_the_tool_that_came_nearest_and_whose_it_is() {
    // The library's drill, and the same drill as the project's own.
    let short = LIBRARY.replace("point=118, flute_len=30", "point=118, flute_len=13");
    let own = format!("{PART}tool T7 Drill(dia=4, point=118, flute_len=13)\n");
    for (text, library, tool) in [
        (PART, short.as_str(), "the library's T3"),
        (
            own.as_str(),
            LIBRARY
                .replace("tool T3 Drill(dia=4, point=118, flute_len=30)\n", "")
                .as_str(),
            "T7",
        ),
    ] {
        let noted = {
            let mill = machine(MILL).unwrap();
            let library = Library::read(library).unwrap();
            propose_noted(text, &mill, &library, &asked(Scope::Project)).unwrap()
        };
        let line = format!(
            "# Not proposed: H1: no drill that fits it has flutes 15.2017 long, \
             as deep as it and its point go, and {tool} came nearest\n"
        );
        // The proposal says it, and so does the proposal with what its
        // runs leave.
        for said in [noted.proposal.text(), noted.text()] {
            assert!(said.contains(&line), "{said}");
        }
    }
    // Every line says the tool where there is one, and none where
    // there is not: with no drill at all, none came nearest the holes.
    let none = LIBRARY.replace("tool T3 Drill(dia=4, point=118, flute_len=30)\n", "");
    for library in [short, none] {
        let proposal = proposed(PART, &library);
        let said = proposal.text();
        let lines: Vec<&str> = said.lines().filter(|l| l.starts_with("# Not")).collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines.len(), proposal.skipped.len());
        for (line, skipped) in lines.iter().zip(&proposal.skipped) {
            assert_eq!(*line, format!("# Not proposed: {skipped}"));
            let named = line.ends_with(" came nearest");
            assert_eq!(named, skipped.nearest.is_some(), "{line}");
            assert_eq!(named, library.contains("tool T3 Drill("), "{line}");
        }
    }
}
