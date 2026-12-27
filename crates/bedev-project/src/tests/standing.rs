use super::*;
use crate::report::Checks;
use crate::standing::WhyLeft;

/// What a report says stands on each surface of a text's part.
fn stands(text: &str) -> (Project, Report) {
    let project = Project::read(text).expect("reads");
    let planned = project.plan().expect("plans");
    let asked = Checks {
        leftover: true,
        ..Checks::NONE
    };
    let report = project
        .report(&planned, asked, TOLERANCE)
        .expect("reported");
    (project, report)
}

#[test]
#[ignore = "slow"]
fn whatever_is_left_standing_is_said_with_where_it_stands() {
    // The owner's ribbed disc: a round tool leaves the one sharp corner
    // of each boss, and nothing else stands thicker than the tolerance.
    let (project, report) = stands(include_str!("../../../bedev-oracle/cases/disc_ribs.part"));
    let left = report.leftover.expect("measured");
    assert!(left.volume > 20.0 && left.volume < 45.0, "{left}");
    assert_eq!(left.deepest, left.places.first().copied());
    let sides: Vec<bool> = left.places.iter().map(|p| p.at.x > 0.0).collect();
    assert!(sides.contains(&true) && sides.contains(&false), "{left:?}");
    // A tool of radius 3 in a square corner.
    let corner = 3.0 * (2f64.sqrt() - 1.0);
    for place in &left.places {
        let off = (place.at.x.abs() - 20.5).phypot(place.at.y + 8.0);
        assert!(off < 1.5, "{place}");
        assert!(place.thickness > 0.5 && place.thickness <= corner + 1e-6);
    }
    // Each is on a boss's walls, where the tool that went round them
    // does not fit.
    let on = report.stands.expect("measured");
    assert_eq!(on.len(), left.places.len());
    for (stands, place) in on.iter().zip(&left.places) {
        assert_eq!((stands.at, stands.least), (place.at, place.thickness));
        let surface = &project.surfaces[stands.surface.expect("on a surface")];
        assert!(surface.extrude().is_some(), "{}", surface.name);
        assert!(stands.thickness >= stands.least && stands.thickness <= corner + 0.5);
        match stands.why {
            WhyLeft::Corner { run, dia } => {
                assert_eq!(project.runs[run].cut.surface(), stands.surface);
                assert_eq!(dia, 6.0);
            }
            other => panic!("{other:?}"),
        }
    }
}

#[test]
#[ignore = "slow"]
fn every_case_that_leaves_something_says_where() {
    let cases = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");
    let mut left_something = 0;
    for entry in std::fs::read_dir(cases).expect("the cases") {
        let path = entry.expect("a case").path();
        if path.extension().is_none_or(|e| e != "part") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a case's text");
        let (project, report) = stands(&text);
        let left = report.leftover.expect("measured");
        let on = report.stands.expect("measured");
        assert_eq!(on.len(), left.places.len());
        if left.cells == 0 {
            assert!(left.places.is_empty() && left.deepest.is_none());
            continue;
        }
        left_something += 1;
        assert!(!left.places.is_empty(), "{}: {left}", path.display());
        assert_eq!(left.deepest, left.places.first().copied());
        for stands in &on {
            assert!(stands.thickness >= stands.least && stands.least > TOLERANCE);
            // Nothing stands farther along a normal than the blank is
            // long.
            let (low, high) = project.stock.bounds();
            let long = (0..3).map(|a| high[a] - low[a]).fold(0.0, f64::max);
            assert!(stands.thickness <= long, "{}: {stands:?}", path.display());
        }
    }
    assert!(left_something >= 10);
}

/// A pocket 30 square and 10 deep in a block 36 square, and a face 5
/// down over all of the block that no run is pointed at: a rim 3 wide
/// stands 5 high round the pocket.
const RIM: &str = "\
units mm
stock Box(w=36, l=36, h=12, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)
setup Top(offset=G54, sits=0 0 0)
frame Deep(origin=0 0 -10, normal=0 0 1, u=1 0 0)
curve Mouth Loop(frame=Deep
    3 3
    33 3
    33 33
    3 33
)
surface Floor Region(loop=Mouth)
frame Skim(origin=0 0 -5, normal=0 0 1, u=1 0 0)
curve Past Loop(frame=Skim
    -4 -4
    40 -4
    40 40
    -4 40
)
surface Deck Region(loop=Past)
run Pocket(setup=Top, tool=T1, floor=Floor, stepover=4.0, direction=climb,
           stepdown=5, entry=plunge, feed=800, plunge=300, lift=5, spindle=3000,
           coolant=on)
";

#[test]
fn thickness_is_measured_along_the_surface_and_not_to_the_nearest_air() {
    let (project, report) = stands(RIM);
    let on = report.stands.expect("measured");
    let deck = project.surfaces.iter().position(|s| s.name == "Deck");
    let rim: Vec<_> = on.iter().filter(|s| s.surface == deck).collect();
    assert!(!rim.is_empty(), "{on:?}");
    for stands in &rim {
        // On the face, under a rim 3 wide: 5 stands there, and air is
        // nearer than that, beside it.
        assert!((stands.at.z + 5.0).abs() < 1e-3, "{stands:?}");
        assert!((stands.thickness - 5.0).abs() < 0.01, "{stands:?}");
        assert!(stands.least < 4.5, "{stands:?}");
        assert_eq!(stands.why, WhyLeft::NoRun);
    }
    // The pocket's corners, which its tool is too wide for, stand on
    // the floor's own space.
    let floor = project.surfaces.iter().position(|s| s.name == "Floor");
    let corners: Vec<_> = on.iter().filter(|s| s.surface == floor).collect();
    assert!(!corners.is_empty(), "{on:?}");
    for stands in corners {
        assert_eq!(stands.why, WhyLeft::Corner { run: 0, dia: 10.0 });
    }
}

/// A window 20 wide through a plate's top 2, gone round once by a tool
/// 10 across that leaves half a millimetre on its walls.
const LEFT: &str = "\
units mm
stock Box(w=100, l=100, h=20, x=0, y=0, z=0)
tool T5 Endmill(dia=10.0)
setup Top(offset=G54, sits=0 0 0)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deck
    20 20
    40 20
    40 80
    20 80
)
surface Window Extrude(loop=Rim, low=-2, high=0, side=inside)
run Side(setup=Top, tool=T5, walls=Window, direction=climb, stepdown=2,
         leave=0.5, feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

#[test]
fn what_a_run_leaves_and_what_its_tool_does_not_fit_are_told_apart() {
    let (project, report) = stands(LEFT);
    let on = report.stands.clone().expect("measured");
    assert!(!on.is_empty());
    let (mut left, mut corners) = (0, 0);
    for stands in &on {
        assert_eq!(stands.surface, Some(0), "{stands:?}");
        let (x, y) = (stands.at.x, stands.at.y);
        let nearest = [(20.0, 20.0), (40.0, 20.0), (40.0, 80.0), (20.0, 80.0)]
            .map(|(cx, cy)| (x - cx).phypot(y - cy))
            .into_iter()
            .fold(f64::INFINITY, f64::min);
        match stands.why {
            WhyLeft::Leave { run: 0, leave } => {
                assert_eq!(leave, 0.5);
                assert!((stands.thickness - 0.5).abs() < 0.02, "{stands:?}");
                left += 1;
            }
            WhyLeft::Corner { run: 0, dia } => {
                assert_eq!(dia, 10.0);
                assert!(stands.thickness > 0.52 && nearest < 5.5, "{stands:?}");
                corners += 1;
            }
            other => panic!("{other:?} of {stands:?}"),
        }
    }
    assert!(left > 0 || corners > 0);
    assert!(corners > 0, "{on:?}");
    // Each is said in a line, with the surface by its name.
    let said = project.stands_said(&on[0]);
    assert!(said.contains("of rest material on `Window` at ("), "{said}");
    assert!(said.contains("line 13"), "{said}");
    // What is left is said as how much, and then a place a line, with
    // nothing of the least distance to air.
    let lines = project.left_said(&report);
    let left = report.leftover.as_ref().expect("measured");
    assert_eq!(
        lines[0],
        format!(
            "{:.1} cubic mm of rest material is on the finished part",
            left.volume
        )
    );
    let places: Vec<String> = on.iter().map(|s| project.stands_said(s)).collect();
    assert_eq!(lines[1..], places);
    // Where nothing is left nothing is said.
    let mut none = report.clone();
    none.leftover = None;
    assert!(project.left_said(&none).is_empty());
}

#[test]
fn what_stands_on_another_surface_is_not_measured_as_standing_on_this_one() {
    // A pocket 5 deep that leaves half a millimetre on its floor and
    // round its sides, which no walls are stated for.
    let (_, report) = stands(include_str!(
        "../../../bedev-oracle/cases/profile_pocket_clear_rough.part"
    ));
    let on = report.stands.expect("measured");
    assert!(!on.is_empty());
    for stands in &on {
        assert_eq!(stands.surface, Some(0), "{stands:?}");
        // Nothing stands higher than the pocket is deep, and across the
        // pocket, through what is left on its floor, nothing is
        // measured at all.
        assert!(stands.thickness <= 5.0 + 1e-6, "{stands:?}");
        let corner = (stands.at.x - 50.0).abs() > 29.9 && (stands.at.y - 50.0).abs() > 29.9;
        if corner {
            // On the side of the floor's space there is no surface to
            // measure from.
            assert_eq!(stands.thickness, stands.least, "{stands:?}");
            assert_eq!(stands.why, WhyLeft::Corner { run: 0, dia: 10.0 });
        } else if stands.least <= 0.52 {
            assert_eq!(stands.why, WhyLeft::Leave { run: 0, leave: 0.5 });
        }
    }
}

/// A pocket 30 square and 6 deep with its walls stated, cleared and
/// then gone round, each leaving half a millimetre: on its floor, and
/// on its walls.
const SKINS: &str = "\
units mm
stock Box(w=50, l=50, h=12, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)
setup Top(offset=G54, sits=0 0 0)
frame Deep(origin=0 0 -6, normal=0 0 1, u=1 0 0)
curve Mouth Loop(frame=Deep
    10 10
    40 10
    40 40
    10 40
)
surface Floor Region(loop=Mouth)
surface Sides Extrude(loop=Mouth, low=0, high=6, side=inside)
run Pocket(setup=Top, tool=T1, floor=Floor, stepover=4.0, direction=climb,
           stepdown=6, leave=0.5, entry=plunge, feed=800, plunge=300, lift=5,
           spindle=3000, coolant=on)
";

#[test]
fn what_stands_on_walls_is_not_measured_through_what_stands_on_their_floor() {
    let (project, report) = stands(SKINS);
    let on = report.stands.expect("measured");
    let sides = project.surfaces.iter().position(|s| s.name == "Sides");
    assert!(on.iter().any(|stands| stands.surface == sides), "{on:?}");
    for stands in &on {
        // Half a millimetre on the floor lies all across the pocket,
        // and a tool of radius 5 leaves 2.8 in a corner: nothing is as
        // thick as the pocket is wide.
        assert!(stands.thickness < 6.5, "{stands:?}");
    }
}

#[test]
fn why_something_is_left_is_said_in_plain_words() {
    assert_eq!(WhyLeft::NoRun.to_string(), "no run is pointed at it");
    assert_eq!(WhyLeft::NotKnown.to_string(), "why is not known");
    let left = WhyLeft::Leave { run: 0, leave: 0.5 };
    assert_eq!(
        left.to_string(),
        "the last run pointed at it leaves 0.500 mm"
    );
    let corner = WhyLeft::Corner { run: 0, dia: 10.0 };
    assert_eq!(
        corner.to_string(),
        "the tool of the last run pointed at it is 10.000 mm across and does not fit the corner"
    );
    // With the project, the run is said by its line.
    let project = Project::read(LEFT).expect("reads");
    assert_eq!(
        project.why_said(&left),
        "the run at line 13 leaves 0.500 mm"
    );
    assert_eq!(
        project.why_said(&corner),
        "the tool of the run at line 13 is 10.000 mm across and does not fit the corner"
    );
    assert_eq!(project.why_said(&WhyLeft::NoRun), "no run is pointed at it");
}

#[test]
fn what_stands_between_walls_a_side_run_goes_round_is_said_as_beyond_its_reach() {
    // A 10 mm tool goes once round the inside of a 60 by 60 window and
    // leaves half a millimetre: it cuts no farther than 10.5 from the
    // walls, and the middle of the window stands whole.
    let text = include_str!("../../../bedev-oracle/cases/profile_pocket_rough.part");
    let (project, report) = stands(text);
    let on = report.stands.clone().expect("measured");
    assert!(!on.is_empty());
    let mut middle = 0;
    for stands in &on {
        assert_eq!(stands.surface, Some(0), "{stands:?}");
        let from_walls = [stands.at.x - 20.0, 80.0 - stands.at.x]
            .into_iter()
            .chain([stands.at.y - 20.0, 80.0 - stands.at.y])
            .fold(f64::INFINITY, f64::min);
        match stands.why {
            WhyLeft::Beyond {
                run: 0,
                reach,
                led: false,
            } => {
                assert_eq!(reach, 10.5);
                assert!(from_walls > reach, "{stands:?}");
                middle += 1;
            }
            // Nearer the walls it is what the run leaves, or a corner.
            WhyLeft::Leave { .. } | WhyLeft::Corner { .. } => {
                assert!(from_walls <= 10.5 + 0.1, "{stands:?}");
            }
            other => panic!("{other:?} of {stands:?}"),
        }
    }
    assert!(middle > 0, "{on:?}");
    let beyond = WhyLeft::Beyond {
        run: 0,
        reach: 10.5,
        led: false,
    };
    assert_eq!(
        beyond.to_string(),
        "the last run pointed at it goes round the walls and clears nothing farther than 10.500 mm from them"
    );
    assert_eq!(
        project.why_said(&beyond),
        "the run at line 23 goes round the walls and clears nothing farther than 10.500 mm from them"
    );
    // A run that comes down a helix stands where the text does not say,
    // and so does one that reads the width to take from the stock: of
    // those nothing is said for certain.
    for more in ["entry=helix, ramp=3, helix=6, chord=0.01,", "stepover=4,"] {
        let text = text.replace("direction=climb,", &format!("direction=climb, {more}"));
        let (_, report) = stands(&text);
        for stands in report.stands.expect("measured") {
            assert!(
                !matches!(stands.why, WhyLeft::Beyond { .. }),
                "{more}: {stands:?}"
            );
        }
    }
}

#[test]
fn a_place_a_hair_under_nothing_is_never_said_as_negative_nothing() {
    let project = Project::read(LEFT).expect("reads");
    let stands = Stands {
        at: P3::new(-0.0001, -4.0, -0.0),
        surface: Some(0),
        thickness: 0.25,
        least: 0.25,
        why: WhyLeft::NoRun,
    };
    assert_eq!(
        project.stands_said(&stands),
        "0.250 mm of rest material on `Window` at (0.000, -4.000, 0.000): no run is pointed at it"
    );
    let off = Stands {
        surface: None,
        why: WhyLeft::NotKnown,
        ..stands
    };
    assert_eq!(
        project.stands_said(&off),
        "0.250 mm of rest material on the finished part at (0.000, -4.000, 0.000)"
    );
}

#[test]
fn a_pass_that_leads_in_clears_no_farther_out_but_along_its_lead() {
    // Led 10 in and out, the pass cuts as far as 20 from the walls, at
    // one place of them: everywhere else what stands more than the
    // tool's width from them is what the pass does not clear.
    for text in [
        include_str!("../../../bedev-oracle/cases/profile_pocket_lead.part"),
        include_str!("../../../bedev-oracle/cases/profile_boss_lead.part"),
    ] {
        let (project, report) = stands(text);
        let on = report.stands.expect("measured");
        assert!(!on.is_empty());
        let beyond = WhyLeft::Beyond {
            run: 0,
            reach: 10.0,
            led: true,
        };
        for stands in &on {
            assert_eq!(stands.why, beyond, "{stands:?}");
        }
        assert!(project.why_said(&beyond).ends_with(
            " goes round the walls and clears nothing farther than 10.000 mm from them but where it leads in and out"
        ));
    }
}

#[test]
fn what_a_run_leaves_on_a_floor_and_its_walls_is_what_stands_in_their_corner() {
    let text = include_str!("../../../bedev-oracle/cases/profile_pocket_clear_rough.part");
    let (project, report) = stands(text);
    let left = WhyLeft::Plinth { run: 0, leave: 0.5 };
    let mut foot = 0;
    for stands in &report.stands.expect("measured") {
        // At the foot of a wall air is over the half millimetre on the
        // floor and past the half on the wall.
        if stands.least > 0.52 && stands.why == left {
            assert!(stands.least < 0.5 * 2f64.sqrt() + 0.02, "{stands:?}");
            foot += 1;
        }
        assert_ne!(stands.why, WhyLeft::NotKnown, "{stands:?}");
    }
    assert!(foot > 0);
    let why = |project: &Project, at: P3, least: f64| project.why_left(0, at, least, 0.01);
    let beside = P3::new(20.1, 50.0, -5.0);
    assert_eq!(why(&project, beside, 0.64), left);
    // Farther from air than the two put it, or out of the walls' strip,
    // it is not what the run left.
    assert_ne!(why(&project, beside, 0.7), left);
    assert_ne!(why(&project, P3::new(21.0, 50.0, -5.0), 0.64), left);
    // At an edge of the floor past which nothing stands there are no
    // walls to leave stock on.
    let open = text.replace("x=0, y=0, z=0)\ntool", "x=20, y=0, z=0)\ntool");
    assert_ne!(open, text);
    let open = Project::read(&open).expect("reads");
    assert_ne!(why(&open, beside, 0.64), left);
    assert_eq!(why(&open, P3::new(50.0, 20.1, -5.0), 0.64), left);
}
