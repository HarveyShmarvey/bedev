//! Walls with a round at their foot: read, kept by every surface that
//! stands there, planned and checked.

use super::*;
use bedev_surface::{ExtrudeError, FootError};
use bedev_tool::ToolError;

/// A pocket 32 by 24 and 5 deep, its corners rounded to 5, in a round
/// blank that stands along an axis leaning 30 degrees, with a round boss
/// 8 across left standing in its middle. Rounds of 1 go along the foot of
/// the walls of both. An end mill with a sharp corner clears the floor
/// round the boss, and one with a corner of 1 goes round both walls and
/// takes what is left on the floor.
pub(super) const FOOTED: &str = "\
units mm
stock Cylinder(dia=50, h=10, base=0 5 -8.6602540378, axis=0 -1 1.7320508076)
tool T1 Endmill(dia=6.0)
tool T2 Endmill(dia=6.0, corner_radius=1)
setup Top(offset=G54, sits=0 0 0)
frame Deck(origin=0 0 0, normal=0 -1 1.7320508076, u=1 0 0)
frame Deep(origin=0 2.5 -4.3301270189, normal=0 -1 1.7320508076, u=1 0 0)
curve Pocket Loop(frame=Deck
    -11 -12
    11 -12
    arc 11 -7 ccw
    16 -7
    16 7
    arc 11 7 ccw
    11 12
    -11 12
    arc -11 7 ccw
    -16 7
    -16 -7
    arc -11 -7 ccw
)
curve Boss Circle(frame=Deck, centre=0 0, dia=8)
curve Rim Loop(frame=Deep
    -11 -12
    11 -12
    arc 11 -7 ccw
    16 -7
    16 7
    arc 11 7 ccw
    11 12
    -11 12
    arc -11 7 ccw
    -16 7
    -16 -7
    arc -11 -7 ccw
)
curve Foot Circle(frame=Deep, centre=0 0, dia=8)
curve Pad Circle(frame=Deep, centre=14 0, dia=6)
surface Floor Region(loop=Rim, less=Foot)
surface PocketWalls Extrude(loop=Pocket, less=Boss, low=-5, high=0, side=inside, foot_round=1)
surface BossWalls Extrude(loop=Boss, within=Pocket, low=-5, high=0, side=outside, foot_round=1)
run Pocket(setup=Top, tool=T1, floor=Floor, stepover=2.4, stepdown=5, leave=0.3,
           chord=0.01, direction=climb, entry=plunge, feed=800, plunge=300, lift=5,
           spindle=3000, coolant=on)
run Side(setup=Top, tool=T2, walls=PocketWalls, stepdown=5, direction=climb,
         chord=0.01, feed=600, plunge=300, lift=5, spindle=3000, coolant=on)
run Side(setup=Top, tool=T2, walls=BossWalls, stepdown=5, direction=climb,
         chord=0.01, feed=600, plunge=300, lift=5, spindle=3000, coolant=on)
run Pocket(setup=Top, tool=T2, floor=Floor, stepover=4, stepdown=5,
           chord=0.01, direction=climb, entry=plunge, feed=600, plunge=300, lift=5,
           spindle=3000, coolant=on)
";

/// The line a piece of the text stands on, from one.
fn line_of(piece: &str) -> usize {
    let at = FOOTED.find(piece).expect(piece);
    FOOTED[..at].lines().count() + 1
}

/// What reading the text with one piece of it replaced says.
fn fault(from: &str, to: &str) -> Option<(usize, Fault)> {
    assert!(FOOTED.contains(from), "{from}");
    Project::read(&FOOTED.replacen(from, to, 1))
        .err()
        .map(|e| (e.line, e.fault))
}

#[test]
fn a_round_stated_on_walls_is_kept_by_the_floor_and_the_other_walls_wherever_they_are_drawn() {
    let project = Project::read(FOOTED).expect("read");
    let Some(floor) = project.surfaces[0].region() else {
        panic!("a floor");
    };
    assert_eq!((floor.foot(), floor.island_feet()), (1.0, &[1.0][..]));
    for walls in &project.surfaces[1..] {
        let walls = walls.extrude().expect("walls");
        assert_eq!(walls.foot(), 1.0);
        assert_eq!(walls.bounding_feet().map(|(_, f)| f).sum::<f64>(), 1.0);
    }
    assert_eq!(project.tools[1].tool.corner_radius, Some(1.0));
    // The order the surfaces are written in says nothing.
    let lines: Vec<&str> = FOOTED.lines().collect();
    let (from, to) = (line_of("surface Floor") - 1, line_of("run Pocket") - 1);
    let mut turned = lines.clone();
    turned[from..to].reverse();
    let turned = Project::read(&(turned.join("\n") + "\n")).expect("read");
    let deep = &project.frames[1];
    let beside = |x: f64, y: f64, h: f64| deep.at([x, y]) + deep.normal * h;
    // In the round beside the pocket's wall, clear of it, and the same
    // beside the boss.
    for (x, h, stands) in [
        (15.8, 0.2, true),
        (15.5, 0.5, false),
        (4.2, 0.2, true),
        (4.5, 0.5, false),
        (10.0, 0.01, false),
        (10.0, -0.01, true),
    ] {
        for of in [&project, &turned] {
            assert_eq!(of.finished(beside(x, 0.0, h)) < 0.0, stands, "{x} {h}");
        }
    }
}

#[test]
fn a_round_that_cannot_be_kept_is_refused_on_the_line_that_would_take_it() {
    // A floor that covers the boss, and one drawn over the pocket's foot.
    let floor = line_of("surface Floor");
    let takes = |walls: &str, surface: &str| Fault::Foot {
        walls: walls.to_string(),
        surface: surface.to_string(),
        why: FootError::Takes,
    };
    assert_eq!(
        fault("loop=Rim, less=Foot", "loop=Rim"),
        Some((floor, takes("BossWalls", "Floor")))
    );
    assert_eq!(
        fault(
            "surface PocketWalls",
            "surface Low Region(loop=Pad)\nsurface PocketWalls"
        ),
        Some((floor + 1, takes("PocketWalls", "Low")))
    );
    // Two rounds for one loop.
    let again =
        "surface Again Extrude(loop=Rim, less=Foot, low=0, high=5, side=inside, foot_round=0.5)";
    let found = fault("run Pocket", &format!("{again}\nrun Pocket"));
    let Some((at, Fault::Foot { why, .. })) = found else {
        panic!("{found:?}");
    };
    assert_eq!((at, why), (floor + 3, FootError::Differs(0.5)));
    let walls = line_of("surface PocketWalls");
    for bad in ["0", "-1", "5.5"] {
        assert_eq!(
            fault("foot_round=1", &format!("foot_round={bad}")),
            Some((walls, Fault::Extrude(ExtrudeError::Foot)))
        );
    }
    assert_eq!(
        fault("foot_round=1", "foot_round=1, round=4.5").map(|f| f.1),
        Some(Fault::Extrude(ExtrudeError::Foot))
    );
    assert_eq!(
        fault("foot_round=1", "foot_round=wide"),
        Some((walls, Fault::Value("foot_round")))
    );
    assert_eq!(
        fault(
            "surface PocketWalls",
            "surface Hole Extrude(loop=Boss, low=-3, high=0, side=inside, point=118, foot_round=1)\nsurface PocketWalls"
        ),
        Some((walls, Fault::PointedFoot))
    );
    // A tool's corner.
    assert_eq!(
        fault("corner_radius=1", "corner_radius=3").map(|f| f.1),
        Some(Fault::Tool(ToolError::NoFlatLeft {
            corner_radius: 3.0,
            dia: 6.0
        }))
    );
}

#[test]
fn a_tool_whose_corner_is_tighter_than_the_round_is_refused_beside_the_walls_by_both_radii() {
    let sharp = FOOTED.replace("corner_radius=1", "corner_radius=0.4");
    let error = Project::read(&sharp)
        .expect("read")
        .plan()
        .expect_err("into the round");
    let said = error.to_string();
    assert!(
        said.contains("1.000 mm") && said.contains("0.400 mm"),
        "{said}"
    );
}

#[test]
fn the_runs_cut_the_rounds_and_a_sharp_corner_alone_leaves_what_checking_reports() {
    let checks = Checks {
        engagement: false,
        ..Checks::ALL
    };
    let left = |text: &str| {
        let project = Project::read(text).expect("read");
        let planned = project.plan().expect("planned");
        let report = project.report(&planned, checks, 0.01).expect("checked");
        for run in &report.runs {
            assert_eq!(run.findings.as_deref(), Some(&[][..]));
        }
        report.leftover.expect("the leftover").cells
    };
    assert_eq!(left(FOOTED), 0);
    let rough = &FOOTED[..FOOTED.find("run Side").expect("a side")];
    assert!(left(&rough.replace("leave=0.3,", "")) > 0);
}

#[test]
fn a_round_or_a_corner_that_changes_keeps_only_the_runs_before_it() {
    let old = Project::read(FOOTED).expect("read");
    assert_eq!((kept_runs(&old, &old), kept_findings(&old, &old)), (4, 4));
    // The floor keeps the round of the walls on it, so it is planned
    // again though its own statement says what it did.
    let tighter = Project::read(&FOOTED.replace("foot_round=1", "foot_round=0.5")).expect("read");
    assert_eq!(
        (kept_runs(&old, &tighter), kept_findings(&old, &tighter)),
        (0, 0)
    );
    let corner = Project::read(&FOOTED.replace("corner_radius=1", "corner_radius=1.2"));
    let corner = corner.expect("read");
    assert_eq!(
        (kept_runs(&old, &corner), kept_findings(&old, &corner)),
        (1, 1)
    );
}

#[test]
fn a_round_and_a_corner_written_in_inches_are_read_into_millimetres() {
    let text = units::DRESSED
        .replace("dia=0.25, flute", "dia=0.25, corner_radius=0.0625, flute")
        .replace("side=outside)", "side=outside, foot_round=0.0625)");
    let project = Project::read(&text).expect("read");
    assert_eq!(project.tools[0].tool.corner_radius, Some(1.5875));
    assert_eq!(project.surfaces[1].extrude().expect("walls").foot(), 1.5875);
    assert_eq!(
        project.surfaces[0].region().expect("a floor").island_feet(),
        [1.5875]
    );
}
