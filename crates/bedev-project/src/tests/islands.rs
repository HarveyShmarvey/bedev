//! Regions with islands left out of them, read, planned, checked and
//! written.

use super::*;

/// A floor in a frame, with a post left out of it, and a pocket cut
/// round the post.
fn floored(frame: &str) -> String {
    format!(
        "\
units mm
machine \"tilting_mill.machine\"
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=4.0)
setup Top(offset=G54, sits=100 170 -220)
{frame}
curve Rim Loop(frame=Base
    10 2
    50 2
    50 22
    10 22
)
curve Post Loop(frame=Base
    26 9
    34 9
    34 15
    26 15
)
curve Pin Loop(frame=Base
    14 5
    18 5
    16 9
)
surface Floor Region(loop=Rim, less=Post Pin)
run Pocket(setup=Top, tool=T1, floor=Floor, stepover=2.0, direction=climb,
    entry=plunge, chord=0.01, stepdown=20, feed=600, plunge=300, lift=5, spindle=3000, coolant=on)
"
    )
}

/// The text with one piece of it replaced, and what reading it says.
fn refused(from: &str, to: &str) -> Option<(usize, Fault)> {
    let text = floored(FLAT);
    assert!(text.contains(from), "{from}");
    Project::read(&text.replacen(from, to, 1))
        .err()
        .map(|e| (e.line, e.fault))
}

#[test]
fn a_region_names_the_loops_left_out_of_it() {
    let project = Project::read(&floored(FLAT)).expect("read");
    let floor = &project.surfaces[0];
    assert_eq!((floor.curve, floor.less.as_slice()), (0, &[1, 2][..]));
    let region = floor.region().expect("a region");
    assert_eq!(region.islands().len(), 2);
    assert_eq!(region.islands()[0], project.curves[1].corners);
    assert!(!region.is_convex());
    let at = project.statement(Line::Surface, 0).expect("a surface");
    let said: Vec<(&str, &str)> = project.statements[at]
        .fields
        .iter()
        .map(|f| (f.name.as_str(), f.value.text.as_str()))
        .collect();
    assert_eq!(said, [("loop", "Rim"), ("less", "Post Pin")]);
    // The finished part keeps what stands on an island and nothing over
    // the rest of the floor.
    let frame = &project.frames[0];
    let over = |uv: [f64; 2]| project.finished(frame.at(uv) + frame.normal * 3.0);
    assert!(
        (over([30.0, 12.0]) + 3.0).abs() < 1e-9,
        "{}",
        over([30.0, 12.0])
    );
    assert!((over([16.0, 6.0]) + 1.0).abs() < 1e-9);
    assert!((over([40.0, 12.0]) - 3.0).abs() < 1e-9);
    assert!((over([24.5, 12.0]) - 1.5).abs() < 1e-9);
    // A region with none is what it was.
    let plain = Project::read(
        &floored(FLAT)
            .replace(", less=Post Pin", "")
            .replace("chord=0.01, ", ""),
    )
    .expect("read");
    assert_eq!(plain.surfaces[0].less, Vec::<usize>::new());
    assert!(plain.surfaces[0].region().expect("a region").is_convex());
}

#[test]
fn a_loop_that_cannot_be_left_out_is_refused_by_name_with_its_line() {
    let island = |name: &str, why| {
        Some((
            24,
            Fault::Island {
                name: name.to_string(),
                why,
            },
        ))
    };
    // Drawn in another frame.
    assert_eq!(
        refused(
            "curve Post Loop(frame=Base",
            "frame Other(origin=0 0 -12, normal=0 0 1, u=1 0 0)\ncurve Post Loop(frame=Other"
        )
        .map(|(line, fault)| (line - 1, fault)),
        island("Post", Islanded::OtherFrame)
    );
    // Outside the loop, across it, and touching it.
    assert_eq!(
        refused(
            "26 9\n    34 9\n    34 15\n    26 15",
            "56 9\n    64 9\n    64 15\n    56 15"
        ),
        island("Post", Islanded::Outside)
    );
    assert_eq!(
        refused("    34 9\n    34 15\n", "    54 9\n    54 15\n"),
        island("Post", Islanded::Crosses)
    );
    assert_eq!(
        refused("    34 9\n    34 15\n", "    50 9\n    50 15\n"),
        island("Post", Islanded::Crosses)
    );
    // Across another island, and round it.
    assert_eq!(
        refused(
            "    14 5\n    18 5\n    16 9\n",
            "    14 5\n    28 5\n    28 11\n"
        ),
        island("Pin", Islanded::Meets("Post".to_string()))
    );
    assert_eq!(
        refused(
            "    14 5\n    18 5\n    16 9\n",
            "    24 5\n    36 5\n    30 20\n"
        ),
        island("Pin", Islanded::Meets("Post".to_string()))
    );
    // Bounding nothing.
    assert_eq!(
        refused("    16 9\n", "    22 5\n"),
        island("Pin", Islanded::Loop(bedev_surface::RegionError::NoArea))
    );
    // Not declared, named twice, the region's own loop, and none named.
    assert_eq!(
        refused("less=Post Pin", "less=Post Pit"),
        Some((
            24,
            Fault::NoSuch {
                what: "curve",
                name: "Pit".to_string()
            }
        ))
    );
    assert_eq!(
        refused("less=Post Pin", "less=Post Post"),
        Some((24, Fault::Twice("Post".to_string())))
    );
    assert_eq!(
        refused("less=Post Pin", "less=Rim"),
        island("Rim", Islanded::Crosses)
    );
    assert_eq!(
        refused("less=Post Pin", "less="),
        Some((24, Fault::Value("less")))
    );
    // The line is the one that names them.
    assert_eq!(
        refused("loop=Rim, less=Post Pin", "loop=Rim,\n  less=Pin Post Pit"),
        Some((
            25,
            Fault::NoSuch {
                what: "curve",
                name: "Pit".to_string()
            }
        ))
    );
    // Walls have none.
    assert_eq!(
        refused(
            "Region(loop=Rim, less=Post Pin)",
            "Extrude(loop=Rim, low=0, high=2, side=inside, less=Post)"
        ),
        Some((24, Fault::Field("less".to_string())))
    );
    // A pocket round an island goes round its corners.
    assert_eq!(
        refused("chord=0.01, ", ""),
        Some((25, Fault::Missing("chord")))
    );
    for why in [
        Islanded::OtherFrame,
        Islanded::Outside,
        Islanded::Crosses,
        Islanded::Meets("Pin".to_string()),
    ] {
        let said = ProjectError {
            line: 24,
            fault: Fault::Island {
                name: "Post".to_string(),
                why,
            },
        }
        .to_string();
        assert!(said.starts_with("line 24: `Post` "), "{said}");
    }
}

#[test]
fn a_pocket_round_islands_goes_through_every_stage_in_a_frame_that_leans() {
    let mill = tilting_mill();
    for frame in [FLAT, LEANING] {
        let text = floored(frame);
        let project = Project::read(&text).expect("read");
        let planned = project.plan().expect("planned");
        let found = project.check(&planned, 0.01).expect("checked");
        assert!(found.iter().all(|f| f.is_empty()), "{found:?}");
        let floor = project.surfaces[0].region().expect("a region");
        let base = &project.frames[0];
        let axis = floor.axis();
        assert_eq!(axis.z < 0.9, frame == LEANING);
        // No cut brings the tool's centre nearer than its radius to the
        // wall or to an island.
        let near = |uv: [f64; 2]| {
            let p = base.at(uv);
            floor.distance_above(p + axis * 50.0)
        };
        for s in &planned[0].path.steps {
            assert_eq!(s.pose.axis, axis);
            if s.motion != bedev_path::Motion::Reposition {
                let (uv, _) = floor.locate(s.pose.tip);
                assert!(near(uv) <= -2.0 + 1e-9, "{uv:?}: {}", near(uv));
            }
        }
        // The floor is cut beside the post and the post stands.
        let after = &planned[0].after;
        assert!(after.distance_at(base.at([22.0, 12.0]) + axis * 0.5) > 0.2);
        assert!(after.distance_at(base.at([30.0, 5.0]) + axis * 0.5) > 0.2);
        assert!(after.distance_at(base.at([30.0, 12.0]) + axis * 0.5) < -0.2);
        assert!(after.distance_at(base.at([16.0, 6.0]) + axis * 0.5) < -0.2);
        // The pin stands 3 from the wall, where a tool of 4 does not
        // pass: what is left there is reported, as thick as half the
        // pin's length less what the tool's round side takes.
        let report = project
            .report(&planned, Checks::ALL, 0.01)
            .expect("reported");
        let left = report.leftover.expect("measured");
        let thickest = left.deepest.expect("the neck");
        let (uv, _) = floor.locate(thickest.at);
        assert!(uv[0] > 14.0 && uv[0] < 18.0 && uv[1] < 5.0, "{uv:?}");
        assert!(
            thickest.thickness > 1.5 && thickest.thickness < 2.5,
            "{thickest}"
        );

        let (program, wrote) = project.program_lines(&mill, &planned).expect("written");
        assert_eq!(wrote.len(), 1);
        let sections = bedev_machine::read(&mill, &program).expect("read back");
        assert_eq!(sections[0].moves.len(), planned[0].path.steps.len());
        for (m, s) in sections[0].moves.iter().zip(&planned[0].path.steps) {
            let pose = mill.pose(&m.values, project.setups[0].sits);
            assert!((pose.tip - s.pose.tip).length() < 2e-3);
            assert!((pose.axis - s.pose.axis).length() < 1e-5);
        }
    }
}

#[test]
fn an_island_that_changes_keeps_no_findings_and_only_the_runs_above_its_region() {
    let text = floored(FLAT).replace(
        "run Pocket",
        "curve Edge Loop(frame=Base
    0 0
    60 0
    60 60
    0 60
)
frame Skim(origin=0 0 -1, normal=0 0 1, u=1 0 0)
curve Top Loop(frame=Skim
    0 0
    60 0
    60 60
    0 60
)
surface Deck Region(loop=Top)
run Face(setup=Top, tool=T1, on=Deck, stepover=3.0, stepdown=2,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
run Pocket",
    );
    let old = Project::read(&text).expect("read");
    let moved = Project::read(&text.replace("    34 15\n", "    34 16\n")).expect("read");
    assert_eq!(
        (kept_runs(&old, &moved), kept_findings(&old, &moved)),
        (1, 0)
    );
    let fewer = Project::read(&text.replace("less=Post Pin", "less=Post")).expect("read");
    assert_eq!(
        (kept_runs(&old, &fewer), kept_findings(&old, &fewer)),
        (1, 0)
    );
    assert_eq!((kept_runs(&old, &old), kept_findings(&old, &old)), (2, 2));
    // An island is put in and taken out as a field of its region.
    let at = old.statement(Line::Surface, 0).expect("a surface");
    let none = remove_field(&text, at, "less").expect_err("the chord is still stated");
    assert!(matches!(
        none,
        EditError::Read(ProjectError {
            fault: Fault::NoCorner,
            ..
        })
    ));
    let one = set(&text, at, Spot::Field("less"), "Post").expect("set");
    assert_eq!(one, text.replace("less=Post Pin", "less=Post"));
}
