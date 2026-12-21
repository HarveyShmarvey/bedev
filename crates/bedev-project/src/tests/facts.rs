//! What is told of surfaces and holes from the text alone, and the
//! comments kept with the statements they stand above.

use super::*;

/// Each case's name, its project and the machine its text names.
fn cases() -> Vec<(String, Project, Machine)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");
    let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .expect("the cases")
        .map(|entry| entry.expect("a case").path())
        .filter(|path| path.extension().is_some_and(|e| e == "part"))
        .collect();
    paths.sort();
    assert!(paths.len() >= 5);
    paths
        .into_iter()
        .map(|path| {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path).expect("a case's text");
            let project = Project::read(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
            let file = project
                .machine
                .clone()
                .expect("every case names its machine");
            let said = std::fs::read_to_string(path.with_file_name(file)).expect("its machine");
            let machine = machine(&said).unwrap_or_else(|e| panic!("{name}: {e}"));
            (name, project, machine)
        })
        .collect()
}

/// The mill with three slides the cases are written for, which holds
/// the tool one way only.
fn mill() -> Machine {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../bedev-oracle/cases/mill.machine"
    );
    machine(&std::fs::read_to_string(file).expect("the mill")).expect("a machine")
}

/// The places of a project's curves that are circles.
fn circles(project: &Project) -> Vec<usize> {
    (0..project.curves.len())
        .filter(|&c| project.curves[c].circle().is_some())
        .collect()
}

#[test]
fn every_surface_and_hole_of_every_text_has_facts_that_hold_together() {
    for text in texts() {
        let project = Project::read(&text).expect("read");
        for (at, surface) in project.surfaces.iter().enumerate() {
            let facts = project.surface_facts(at, None).expect("facts");
            assert_eq!(facts, project.surface_facts(at, None).expect("facts"));
            assert_eq!(facts.setups, None);
            let h = facts.heights;
            assert!(h.low <= h.high, "{}", surface.name);
            assert_eq!(h.below_top, h.top - h.low);
            assert!((h.axis - surface.axis()).length() < 1e-12);
            let (lo, hi) = facts.bounds;
            assert!(lo[0] < hi[0] && lo[1] < hi[1], "{}", surface.name);
            assert_eq!(facts.islands, surface.less.len());
            assert_eq!(facts.walls.is_none(), surface.region().is_some());
            assert_eq!(facts.chord, surface.needs_chord());
            if let Some(radius) = facts.corners.radius {
                assert!(radius > 0.0, "{}", surface.name);
            }
        }
        for c in circles(&project) {
            let facts = project.hole_facts(c, None).expect("facts");
            assert_eq!(facts, project.hole_facts(c, None).expect("facts"));
            let (centre, dia) = project.curves[c].circle().expect("a circle");
            assert_eq!(facts.dia, dia);
            let frame = &project.frames[project.curves[c].frame];
            assert_eq!(facts.mouth, frame.at(centre));
            assert_eq!(facts.heights.axis, frame.normal);
            assert_eq!(facts.depth.is_some(), facts.walls.is_some());
            assert_eq!(facts.bottom.is_some(), facts.walls.is_some());
            if let Some(depth) = facts.depth {
                assert!((facts.heights.high - facts.heights.low - depth).abs() < 1e-9);
            }
            assert!(!facts.alike.contains(&c));
            // Being alike goes both ways.
            for &other in &facts.alike {
                let theirs = project.hole_facts(other, None).expect("facts");
                assert!(theirs.alike.contains(&c));
                assert!((theirs.dia - dia).abs() <= bedev_ops::DRILL_WITHIN);
            }
        }
        // A curve that is no circle is no hole, and what is not there has
        // no facts.
        if let Some(c) = (0..project.curves.len()).find(|&c| project.curves[c].circle().is_none()) {
            let name = project.curves[c].name.clone();
            assert_eq!(
                project.hole_facts(c, None),
                Err(FactsError::NotCircle(name))
            );
        }
        let (surfaces, curves) = (project.surfaces.len(), project.curves.len());
        assert_eq!(
            project.surface_facts(surfaces, None),
            Err(FactsError::NoSurface(surfaces))
        );
        assert_eq!(
            project.hole_facts(curves, None),
            Err(FactsError::NoCurve(curves))
        );
    }
}

#[test]
fn the_setup_a_run_is_cut_in_reaches_what_it_cuts() {
    // Every run of every case is written for its machine, which so holds
    // the tool along every pose of its path.
    for (name, project, machine) in cases() {
        for run in &project.runs {
            let reached = match run.cut.surface() {
                Some(at) => {
                    project
                        .surface_facts(at, Some(&machine))
                        .expect("facts")
                        .setups
                }
                None => {
                    let holes = run.cut.holes().iter();
                    let each =
                        holes.map(|&c| project.hole_facts(c, Some(&machine)).expect("facts"));
                    let setups: Vec<Vec<usize>> =
                        each.map(|f| f.setups.expect("a machine")).collect();
                    assert!(setups.iter().all(|s| s == &setups[0]), "{name}");
                    setups.into_iter().next()
                }
            };
            let reached = reached.expect("a machine is given");
            assert!(
                reached.contains(&run.setup),
                "{name}: line {} is cut in setup {} and {:?} reach what it cuts",
                run.line,
                run.setup,
                reached
            );
        }
    }
}

#[test]
fn a_region_on_top_is_reached_by_the_setup_from_the_top_alone() {
    let three = mill();
    let project = Project::read(setups::FLIPPED).expect("read");
    assert!(project.setups.len() >= 2);
    for (at, surface) in project.surfaces.iter().enumerate() {
        let facts = project.surface_facts(at, Some(&three)).expect("facts");
        let reached = facts.setups.expect("a machine is given");
        // A setup reaches a surface on a machine with no turns when the
        // surface's axis, as the setup holds the part, is the spindle's.
        let up: Vec<usize> = (0..project.setups.len())
            .filter(|&s| {
                let pose = bedev_path::Pose {
                    tip: P3::ORIGIN,
                    axis: surface.axis(),
                };
                (project.setups[s].on_machine(&pose).axis - V3::new(0.0, 0.0, 1.0)).length() < 1e-9
            })
            .collect();
        assert_eq!(reached, up, "{}", surface.name);
        if surface.region().is_some() && (surface.axis() - V3::new(0.0, 0.0, 1.0)).length() < 1e-12
        {
            let top = project.setups.iter().position(|s| s.turned.is_none());
            assert_eq!(
                reached,
                top.into_iter().collect::<Vec<_>>(),
                "{}",
                surface.name
            );
        }
    }
}

#[test]
fn drilled_holes_say_how_deep_they_go_what_is_under_them_and_which_are_alike() {
    let project = Project::read(drilled::DRILLED).expect("read");
    let curve = |name: &str| project.curves.iter().position(|c| c.name == name).unwrap();
    let (h1, h2, mid) = (curve("H1"), curve("H2"), curve("Mid"));
    let one = project.hole_facts(h1, None).expect("facts");
    assert_eq!(one.dia, 4.0);
    assert_eq!(one.depth, Some(12.0));
    assert_eq!(one.bottom, Some(Bottom::Through));
    assert_eq!(one.alike, vec![h2]);
    assert_eq!((one.heights.low, one.heights.high), (-12.0, 0.0));
    assert_eq!((one.heights.top, one.heights.below_top), (0.0, 12.0));
    assert_eq!(
        one.walls.map(|s| project.surfaces[s].name.as_str()),
        Some("One")
    );
    let blind = project.hole_facts(mid, None).expect("facts");
    assert_eq!(blind.depth, Some(7.0));
    assert_eq!(blind.bottom, Some(Bottom::Point(90.0)));
    assert!(blind.alike.is_empty());
}

#[test]
fn a_hole_whose_walls_stop_short_with_no_point_is_flat_and_one_without_walls_says_nothing() {
    let text = drilled::DRILLED
        .replace(
            "low=-12, high=0, side=inside)\nsurface Two",
            "low=-5, high=0, side=inside)\nsurface Two",
        )
        .replace(
            "surface Two Extrude(loop=H2, low=-12, high=0, side=inside)\n",
            "",
        );
    let project = Project::read(&text).expect("read");
    let curve = |name: &str| project.curves.iter().position(|c| c.name == name).unwrap();
    let one = project.hole_facts(curve("H1"), None).expect("facts");
    assert_eq!((one.depth, one.bottom), (Some(5.0), Some(Bottom::Flat)));
    let two = project.hole_facts(curve("H2"), None).expect("facts");
    assert_eq!((two.walls, two.depth, two.bottom), (None, None, None));
    assert_eq!(two.heights.low, two.heights.high);
    // Holes of one diameter and axis are not alike when one is deeper.
    assert!(one.alike.is_empty() && two.alike.is_empty());
}

/// A project with one surface written in place of `SURFACE`, its loop
/// `Rim` and an island `Post` drawn in the frame `Deck` at nought.
fn one_surface(curves: &str, surface: &str) -> Project {
    let text = format!(
        "\
units mm
stock Box(w=100, l=100, h=20, x=0, y=0, z=0)
setup Top(offset=G54, sits=0 0 0)
frame Deck(origin=0 0 -5, normal=0 0 1, u=1 0 0)
{curves}
{surface}
"
    );
    Project::read(&text).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

const SQUARE: &str = "curve Rim Loop(frame=Deck, 20 20, 80 20, 80 80, 20 80)";
const ELL: &str = "curve Rim Loop(frame=Deck, 20 20, 80 20, 80 50, 50 50, 50 80, 20 80)";
const ROUNDED: &str = "\
curve Rim Loop(frame=Deck
    30 20, 70 20, arc 70 30 ccw, 80 30, 80 70, arc 70 70 ccw, 70 80
    30 80, arc 30 70 ccw, 20 70, 20 30, arc 30 30 ccw
)";

#[test]
fn inside_corners_are_those_that_turn_toward_the_tool() {
    let corners = |curves: &str, surface: &str| {
        let project = one_surface(curves, surface);
        project.surface_facts(0, None).expect("facts").corners
    };
    let floor = "surface Floor Region(loop=Rim)";
    let pocket = "surface Walls Extrude(loop=Rim, low=0, high=5, side=inside)";
    let boss = "surface Walls Extrude(loop=Rim, low=0, high=5, side=outside)";
    let sharp = |n| InsideCorners {
        radius: None,
        sharp: n,
    };
    assert_eq!(corners(SQUARE, floor), sharp(4));
    assert_eq!(corners(SQUARE, pocket), sharp(4));
    assert_eq!(corners(SQUARE, boss), sharp(0));
    // An ell has five corners that turn one way and one the other.
    assert_eq!(corners(ELL, pocket), sharp(5));
    assert_eq!(corners(ELL, boss), sharp(1));
    let round = InsideCorners {
        radius: Some(10.0),
        sharp: 0,
    };
    assert_eq!(corners(ROUNDED, pocket), round);
    assert_eq!(corners(ROUNDED, boss), sharp(0));
    // An island's corners turn toward a tool outside it.
    let post = format!("{SQUARE}\ncurve Post Circle(frame=Deck, centre=50 50, dia=10)");
    let islanded = "surface Floor Region(loop=Rim, less=Post)";
    assert_eq!(corners(&post, islanded), sharp(4));
    let ell_post =
        format!("{ROUNDED}\ncurve Post Loop(frame=Deck, 40 40, 60 40, 60 50, 50 50, 50 60, 40 60)");
    let facts = one_surface(&ell_post, islanded)
        .surface_facts(0, None)
        .expect("facts");
    assert_eq!(
        facts.corners,
        InsideCorners {
            radius: Some(10.0),
            sharp: 1
        }
    );
    assert_eq!(facts.islands, 1);
    assert_eq!(facts.bounds, ([20.0, 20.0], [80.0, 80.0]));
    assert_eq!(
        (
            facts.heights.low,
            facts.heights.top,
            facts.heights.below_top
        ),
        (-5.0, 0.0, 5.0)
    );
}

#[test]
fn a_surface_needs_a_chord_where_a_run_round_it_states_one() {
    let chord = |curves: &str, surface: &str| {
        one_surface(curves, surface)
            .surface_facts(0, None)
            .expect("facts")
            .chord
    };
    let floor = "surface Floor Region(loop=Rim)";
    let pocket = "surface Walls Extrude(loop=Rim, low=0, high=5, side=inside)";
    let boss = "surface Walls Extrude(loop=Rim, low=0, high=5, side=outside)";
    assert!(!chord(SQUARE, floor) && !chord(SQUARE, pocket) && chord(SQUARE, boss));
    assert!(chord(ELL, floor) && chord(ELL, pocket));
    assert!(chord(ROUNDED, floor) && chord(ROUNDED, pocket));
}

#[test]
fn walls_say_their_side_and_how_their_ends_are_finished() {
    let walls = |surface: &str| {
        one_surface(SQUARE, surface)
            .surface_facts(0, None)
            .expect("facts")
            .walls
    };
    assert_eq!(
        walls(
            "surface Walls Extrude(loop=Rim, low=0, high=5, side=outside, chamfer=1, foot_round=2)"
        ),
        Some(WallFacts {
            side: ToolSide::Outside,
            broken: Some(Break::Chamfer(1.0)),
            foot_round: Some(2.0),
        })
    );
    assert_eq!(
        walls("surface Walls Extrude(loop=Rim, low=-3, high=5, side=inside, round=0.5)"),
        Some(WallFacts {
            side: ToolSide::Inside,
            broken: Some(Break::Round(0.5)),
            foot_round: None,
        })
    );
    let project = one_surface(
        SQUARE,
        "surface Walls Extrude(loop=Rim, low=-3, high=5, side=inside)",
    );
    let h = project.surface_facts(0, None).expect("facts").heights;
    // The frame is 5 down: the walls run from 8 down to the blank's top.
    assert_eq!((h.low, h.high, h.top, h.below_top), (-8.0, 0.0, 0.0, 8.0));
}

#[test]
fn ruled_walls_are_reached_where_the_machine_holds_the_tool_along_their_rulings() {
    let project = Project::read(ruled::CUP).expect("read");
    let at = project
        .surfaces
        .iter()
        .position(|s| s.ruled().is_some())
        .expect("ruled walls");
    let facts = project.surface_facts(at, Some(&mill())).expect("facts");
    let walls = facts.walls.expect("walls");
    assert_eq!((walls.broken, walls.foot_round), (None, None));
    // Walls that lean are reached on no machine that holds the tool one
    // way only.
    let ruled = project.surfaces[at].ruled().expect("ruled");
    let (low, high) = ruled.ruling(0, 0.0);
    let leans = ((high - low).unit().expect("a ruling") - ruled.axis()).length() > 1e-9;
    assert_eq!(facts.setups.expect("a machine").is_empty(), leans);
}

#[test]
fn the_comment_just_above_a_statement_is_kept_with_it() {
    let text = "\
# The project's own words.

# Millimetres,
#   all of it.
units mm
stock Box(w=100, l=100, h=20, x=0, y=0, z=0)   # not above anything
# A frame.
frame Deck(origin=0 0 0, normal=0 0 1,
    # inside a bracket
    u=1 0 0)
#
curve Rim Loop(frame=Deck, 20 20, 80 20, 80 80)
";
    let project = Project::read(text).expect("read");
    let said: Vec<Vec<&str>> = project
        .comments
        .iter()
        .map(|lines| lines.iter().map(String::as_str).collect())
        .collect();
    assert_eq!(project.comments.len(), project.statements.len());
    assert_eq!(
        said,
        vec![
            vec!["Millimetres,", "all of it."],
            vec![],
            vec!["A frame."],
            vec![""],
        ]
    );
    // The same with the other line end, and with a mark before the
    // first line.
    let dos = format!("\u{feff}{}", text.replace('\n', "\r\n"));
    assert_eq!(
        Project::read(&dos).expect("read").comments,
        project.comments
    );
    // What the text says is the same without its comments.
    let bare: String = text
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .map(|line| format!("{line}\n"))
        .collect();
    let plain = Project::read(&bare).expect("read");
    assert_eq!(plain.surfaces, project.surfaces);
    assert_eq!(plain.frames, project.frames);
    assert!(plain.comments.iter().all(Vec::is_empty));
}

#[test]
fn every_case_keeps_each_comment_line_that_stands_right_above_a_statement() {
    for (name, project, _) in cases() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");
        let text = std::fs::read_to_string(format!("{dir}/{name}.part")).expect("its text");
        let lines: Vec<&str> = text.lines().collect();
        for (placed, comment) in project.statements.iter().zip(&project.comments) {
            let above = &lines[placed.first - 1 - comment.len()..placed.first - 1];
            for (line, said) in above.iter().zip(comment) {
                let line = line.trim_start().strip_prefix('#').expect("a comment");
                assert_eq!(line.trim(), said, "{name}");
            }
            let before = placed.first - 1 - comment.len();
            if before > 0 {
                assert!(!lines[before - 1].trim_start().starts_with('#'), "{name}");
            }
        }
    }
}

/// A case's text, read.
fn case(name: &str) -> String {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");
    std::fs::read_to_string(format!("{dir}/{name}.part")).expect("the case")
}

/// The bottom of each of a project's holes with walls, by the circle's
/// name.
fn bottoms(project: &Project) -> Vec<(String, Bottom)> {
    circles(project)
        .into_iter()
        .filter_map(|c| {
            let facts = project.hole_facts(c, None).expect("facts");
            Some((project.curves[c].name.clone(), facts.bottom?))
        })
        .collect()
}

/// A case's text with 5 more of the blank under its part, and the part's
/// face there a region that leaves all under it out.
fn with_more_under(text: &str, blank: &str, more: &str, bottom: &str) -> String {
    let grown = text.replace(blank, more);
    format!(
        "{grown}
frame Under(origin=0 0 {bottom}, normal=0 0 -1, u=1 0 0)
curve UnderLoop Loop(frame=Under, -500 -500, 500 -500, 500 500, -500 500)
surface Underside Region(loop=UnderLoop)
"
    )
}

#[test]
fn a_hole_goes_through_the_part_whatever_of_the_blank_is_under_it() {
    let point = |name: &str| (name.to_string(), Bottom::Point(118.0));
    let through = |name: &str| (name.to_string(), Bottom::Through);
    let plate = case("drilled_plate");
    let said = vec![
        through("H1"),
        through("H2"),
        through("H3"),
        through("H4"),
        point("Middle"),
    ];
    assert_eq!(bottoms(&Project::read(&plate).expect("read")), said);
    let blank = "stock Box(w=80, l=60, h=12, x=0, y=0, z=0)";
    let more = with_more_under(
        &plate,
        blank,
        "stock Box(w=80, l=60, h=17, x=0, y=0, z=0)",
        "-12",
    );
    assert_eq!(bottoms(&Project::read(&more).expect("read")), said);
    // With the blank under the part kept, the part is the blank's, and
    // the holes stop in it.
    let kept = plate.replace(blank, "stock Box(w=80, l=60, h=17, x=0, y=0, z=0)");
    let flat = |name: &str| (name.to_string(), Bottom::Flat);
    assert_eq!(
        bottoms(&Project::read(&kept).expect("read")),
        vec![
            flat("H1"),
            flat("H2"),
            flat("H3"),
            flat("H4"),
            point("Middle")
        ]
    );
    // Holes that stop short of the part's far side are blind, with the
    // blank under the part or without it.
    let cbore = case("cbore");
    assert_eq!(
        bottoms(&Project::read(&cbore).expect("read")),
        vec![point("Hole1"), point("Hole2")]
    );
    let bore = case("cylinder_bore");
    assert_eq!(
        bottoms(&Project::read(&bore).expect("read")),
        vec![flat("Round")]
    );
    let blank = "stock Box(w=100, l=100, h=20, x=0, y=0, z=0)";
    let more = with_more_under(
        &bore,
        blank,
        "stock Box(w=100, l=100, h=25, x=0, y=0, z=0)",
        "-20",
    );
    assert_eq!(
        bottoms(&Project::read(&more).expect("read")),
        vec![flat("Round")]
    );
}
