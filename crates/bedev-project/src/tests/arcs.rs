//! Curves with arcs in them, read, planned, checked and written.

use super::*;
use bedev_math::Portable;
use bedev_path::Motion;
use bedev_surface::Outline;

/// A slot 16 wide with a half circle at each end, drawn in a frame, with
/// a round post left out of its floor: a pocket cut round the post, and
/// a pass round the slot's walls.
pub(super) fn rounded(frame: &str) -> String {
    format!(
        "\
units mm
machine \"tilting_mill.machine\"
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=4.0)
setup Top(offset=G54, sits=100 170 -220)
{frame}
curve Rim Loop(frame=Base
    16 4
    44 4
    arc 44 12 ccw
    44 20
    16 20
    arc 16 12 ccw
)
curve Post Circle(frame=Base, centre=30 12, dia=6)
surface Floor Region(loop=Rim, less=Post)
surface Wall Extrude(loop=Rim, low=0, high=12, side=inside)
run Pocket(setup=Top, tool=T1, floor=Floor, stepover=2.0, direction=climb,
    entry=plunge, chord=0.01, stepdown=20, feed=600, plunge=300, lift=5, spindle=3000, coolant=on)
run Side(setup=Top, tool=T1, walls=Wall, direction=climb, chord=0.01,
    stepdown=20, feed=600, plunge=300, lift=5, spindle=3000, coolant=on)
"
    )
}

/// The text with one piece of it replaced.
fn but(from: &str, to: &str) -> String {
    let text = rounded(FLAT);
    assert!(text.contains(from), "{from}");
    text.replacen(from, to, 1)
}

/// What reading the text with one piece of it replaced says.
fn refused(from: &str, to: &str) -> Option<(usize, Fault)> {
    Project::read(&but(from, to))
        .err()
        .map(|e| (e.line, e.fault))
}

fn ccw(centre: [f64; 2]) -> Edge {
    Edge::Arc { centre, ccw: true }
}

#[test]
fn a_loops_arcs_and_a_circle_are_read_into_what_they_say() {
    let text = rounded(FLAT);
    let project = Project::read(&text).expect("read");
    let rim = &project.curves[0];
    assert_eq!(
        rim.corners,
        [[16.0, 4.0], [44.0, 4.0], [44.0, 20.0], [16.0, 20.0]]
    );
    assert_eq!(
        rim.edges,
        [Edge::Line, ccw([44.0, 12.0]), Edge::Line, ccw([16.0, 12.0])]
    );
    let post = &project.curves[1];
    assert_eq!(post.corners, [[33.0, 12.0]]);
    assert_eq!(post.edges, [ccw([30.0, 12.0])]);
    assert_eq!(post.outline(), Ok(Outline::circle([30.0, 12.0], 3.0)));

    // The surfaces hold the arcs themselves.
    let floor = project.surfaces[0].region().expect("a region");
    assert!(floor.has_arc());
    assert_eq!(floor.true_outline().edges(), rim.edges);
    assert_eq!(floor.outline(), rim.corners);
    assert_eq!(floor.true_islands(), [Outline::circle([30.0, 12.0], 3.0)]);
    let walls = project.surfaces[1].extrude().expect("walls");
    assert!(walls.has_arc() && walls.is_convex());

    // Every row of the loop is placed, an arc's among them, on the
    // bytes that spell it.
    let at = project.statement(Line::Curve, 0).expect("a curve");
    let rows: Vec<&str> = project.statements[at]
        .rows
        .iter()
        .map(|row| row.text.as_str())
        .collect();
    assert_eq!(
        rows,
        [
            "16 4",
            "44 4",
            "arc 44 12 ccw",
            "44 20",
            "16 20",
            "arc 16 12 ccw"
        ]
    );
    for row in &project.statements[at].rows {
        assert_eq!(&text[row.at.clone()], row.text);
    }
    let at = project.statement(Line::Curve, 1).expect("a curve");
    let said: Vec<(&str, &str)> = project.statements[at]
        .fields
        .iter()
        .map(|f| (f.name.as_str(), f.value.text.as_str()))
        .collect();
    assert_eq!(said, [("frame", "Base"), ("centre", "30 12"), ("dia", "6")]);

    // As chords for showing, a curve keeps its corners and adds points
    // of its arcs, none farther from the arc than asked.
    let shown = rim.chords(0.01);
    assert!(shown.len() > 40 && rim.corners.iter().all(|c| shown.contains(c)));
    let round = post.chords(0.01);
    assert!(round.len() >= 16);
    for p in &round {
        assert!(((p[0] - 30.0).phypot(p[1] - 12.0) - 3.0).abs() < 1e-9);
    }
}

#[test]
fn the_finished_part_is_measured_from_the_arcs_themselves() {
    // The floor alone: the walls' own space takes in the post.
    let text = rounded(LEANING);
    let (wall, pass) = (
        text.find("surface Wall").expect("walls"),
        text.find("run Side").expect("a pass"),
    );
    let pocket = text.find("run Pocket").expect("a pocket");
    let text = format!("{}{}", &text[..wall], &text[pocket..pass]);
    let project = Project::read(&text).expect("read");
    let frame = &project.frames[0];
    // Low over the floor, where the walls and the post are nearer than
    // anything else.
    let over = |uv: [f64; 2]| project.finished(frame.at(uv) + frame.normal * 0.5);
    // Inside a round end, 3 from the arc about 44 12; and behind it.
    assert!((over([49.0, 12.0]) - 0.5).abs() < 1e-9);
    assert!((over([47.0, 16.0]) - 0.5).abs() < 1e-9);
    assert!((over([51.75, 12.0]) - 0.25).abs() < 1e-9);
    assert!((over([52.5, 12.0]) + 0.5).abs() < 1e-9);
    assert!((over([49.1, 18.8]) + 0.5).abs() < 1e-9, "5.1 6.8 8.5");
    // On the post, and a quarter off it.
    assert!((over([30.0, 12.0]) + 3.0).abs() < 1e-9);
    assert!((over([32.0, 12.0]) + 1.0).abs() < 1e-9);
    assert!((over([33.25, 12.0]) - 0.25).abs() < 1e-9);
    assert!((over([31.95, 14.6]) - 0.25).abs() < 1e-9, "1.95 2.6 3.25");
}

#[test]
fn a_circle_is_the_loop_of_one_corner_and_one_arc_back_to_it() {
    let circle = Project::read(&rounded(LEANING)).expect("read");
    let planned = circle.plan().expect("planned");
    for row in ["arc 30 12 ccw", "arc 30 12 cw"] {
        let text = rounded(LEANING).replacen(
            "curve Post Circle(frame=Base, centre=30 12, dia=6)",
            &format!("curve Post Loop(frame=Base, 33 12, {row})"),
            1,
        );
        let looped = Project::read(&text).expect("read");
        assert_eq!(
            looped.curves[1].edges[0] == circle.curves[1].edges[0],
            row.ends_with("ccw")
        );
        // Whichever way round it is written, the surface is the same,
        // and so are the paths.
        assert_eq!(looped.surfaces, circle.surfaces);
        let again = looped.plan().expect("planned");
        assert_eq!(again.len(), planned.len());
        for (a, b) in again.iter().zip(&planned) {
            assert_eq!(a.path, b.path);
        }
    }
}

#[test]
fn an_arc_or_a_circle_that_is_not_written_right_is_refused_with_its_line() {
    let row = |text: &str| Fault::Row(text.to_string());
    assert_eq!(
        refused("arc 44 12 ccw", "arc 44 12 left"),
        Some((10, row("arc 44 12 left")))
    );
    assert_eq!(
        refused("arc 44 12 ccw", "arc 44 12"),
        Some((10, row("arc 44 12")))
    );
    assert_eq!(
        refused("arc 44 12 ccw", "arc 44 twelve ccw"),
        Some((10, row("arc 44 twelve ccw")))
    );
    assert_eq!(
        refused("arc 44 12 ccw", "arc 44 12 5 ccw"),
        Some((10, row("arc 44 12 5 ccw")))
    );
    assert_eq!(
        refused("arc 44 12 ccw", "arcs 44 12 ccw"),
        Some((10, row("arcs 44 12 ccw")))
    );
    // An arc leaves the corner on the row above it.
    let from = |text: &str| Fault::ArcFrom(text.to_string());
    assert_eq!(
        refused("    16 4\n", "    arc 16 12 ccw\n    16 4\n"),
        Some((8, from("arc 16 12 ccw")))
    );
    assert_eq!(
        refused("arc 44 12 ccw", "arc 44 12 ccw\n    arc 44 12 ccw"),
        Some((11, from("arc 44 12 ccw")))
    );
    // Both its ends are as far from its centre as each other.
    let ends = refused("arc 44 12 ccw", "arc 44 13 ccw").expect("refused");
    assert_eq!(
        ends,
        (
            10,
            Fault::ArcEnds {
                above: 9.0,
                below: 7.0,
                within: 0.001
            }
        )
    );
    assert_eq!(
        ProjectError {
            line: ends.0,
            fault: ends.1
        }
        .to_string(),
        "line 10: the arc's centre is 9 from the corner above it and 7 from the corner it goes to, and the two must be within 0.001 of each other and more than nothing"
    );
    assert!(matches!(
        refused("arc 44 12 ccw", "arc 44 12.002 ccw"),
        Some((10, Fault::ArcEnds { .. }))
    ));
    // The last arc goes back to the first corner.
    assert!(matches!(
        refused("arc 16 12 ccw", "arc 16 11 ccw"),
        Some((13, Fault::ArcEnds { .. }))
    ));
    // A centre on a corner is the centre of no arc.
    let on_corner = rounded(FLAT).replacen(
        "curve Post Circle(frame=Base, centre=30 12, dia=6)",
        "curve Post Loop(frame=Base, 33 12, arc 33 12 ccw)",
        1,
    );
    assert!(matches!(
        Project::read(&on_corner).err().map(|e| (e.line, e.fault)),
        Some((15, Fault::ArcEnds { .. }))
    ));
    // Within a thousandth the arc is drawn about the nearest point as
    // far from the one corner as from the other.
    let near = Project::read(&but("arc 44 12 ccw", "arc 44.0003 12.0004 ccw")).expect("read");
    assert_eq!(near.curves[0].edges[1], ccw([44.0003, 12.0]));

    // A circle has a centre and a diameter and no rows.
    let circle = "curve Post Circle(frame=Base, centre=30 12, dia=6)";
    let instead = |to: &str| refused(circle, to);
    assert_eq!(
        instead("curve Post Circle(frame=Base, centre=30 12)"),
        Some((15, Fault::Missing("dia")))
    );
    assert_eq!(
        instead("curve Post Circle(frame=Base, dia=6)"),
        Some((15, Fault::Missing("centre")))
    );
    assert_eq!(
        instead("curve Post Circle(frame=Base, centre=30, dia=6)"),
        Some((15, Fault::Value("centre")))
    );
    assert_eq!(
        instead("curve Post Circle(frame=Base, centre=30 12, dia=0)"),
        Some((15, Fault::Value("dia")))
    );
    assert_eq!(
        instead("curve Post Circle(frame=Base, centre=30 12, dia=6, 33 12)"),
        Some((15, row("33 12")))
    );
    assert_eq!(
        instead("curve Post Circle(frame=Base, centre=30 12, dia=6, radius=3)"),
        Some((15, Fault::Field("radius".to_string())))
    );
    // A loop of one corner and no arc is no outline, and a circle too
    // wide for the slot is no island of it.
    assert!(matches!(
        instead("curve Post Loop(frame=Base, 33 12)"),
        Some((16, Fault::Island { .. }))
    ));
    assert!(matches!(
        instead("curve Post Circle(frame=Base, centre=30 12, dia=16)"),
        Some((16, Fault::Island { .. }))
    ));
}

#[test]
fn a_run_beside_an_arc_states_its_chord() {
    // With no post the slot's floor never turns inward, and its loop
    // has arcs: the pocket and the pass each need a chord.
    let plain = rounded(FLAT).replacen(", less=Post", "", 1);
    assert!(Project::read(&plain).is_ok());
    for (from, line) in [
        ("entry=plunge, chord=0.01,", 18),
        ("direction=climb, chord=0.01,", 20),
    ] {
        assert!(plain.contains(from));
        let cut = from.replace(" chord=0.01,", "");
        assert_eq!(
            Project::read(&plain.replacen(from, &cut, 1))
                .err()
                .map(|e| (e.line, e.fault)),
            Some((line, Fault::Missing("chord")))
        );
    }
}

/// Where a step's tool centre is in the floor's plane, and how far off
/// the true walls and the post that is.
fn off_the_walls(project: &Project, p: P3) -> f64 {
    let floor = project.surfaces[0].region().expect("a region");
    let (uv, _) = floor.locate(p);
    floor
        .true_islands()
        .iter()
        .fold(floor.true_outline().depth(uv), |d, island| {
            d.min(-island.depth(uv))
        })
}

#[test]
fn runs_beside_arcs_are_planned_checked_and_written_in_a_frame_that_lies_flat_and_one_that_leans() {
    let mill = tilting_mill();
    for frame in [FLAT, LEANING] {
        let text = rounded(frame);
        let project = Project::read(&text).expect("read");
        let planned = project.plan().expect("planned");
        assert_eq!(planned.len(), 2);
        // Checked against the finished part, which is measured from
        // the arcs themselves, nothing is found.
        let found = project.check(&planned, 0.01).expect("checked");
        assert!(found.iter().all(|f| f.is_empty()), "{found:?}");

        // Every pose stands along the frame's normal, and no cut brings
        // the tool's centre nearer a true wall or the post than its
        // radius.
        let axis = project.surfaces[0].axis();
        let mut nearest = f64::INFINITY;
        for cut in &planned {
            assert!(cut.path.steps.iter().all(|s| s.pose.axis == axis));
            for w in cut.path.steps.windows(2) {
                if w[1].motion == Motion::Reposition {
                    continue;
                }
                for i in 0..=8 {
                    let t = f64::from(i) / 8.0;
                    let p = w[0].pose.tip + (w[1].pose.tip - w[0].pose.tip) * t;
                    let off = off_the_walls(&project, p);
                    assert!(off >= 2.0 - 1e-9, "{off}");
                    nearest = nearest.min(off);
                }
            }
        }
        assert!(nearest <= 2.0 + 0.01 + 1e-9, "{nearest}");

        // The pass round the walls ends every move in a round end on
        // one circle about the end's centre.
        let floor = project.surfaces[0].region().expect("a region");
        let on_the_end: Vec<f64> = planned[1]
            .path
            .steps
            .iter()
            .filter(|s| s.motion != Motion::Reposition)
            .map(|s| floor.locate(s.pose.tip).0)
            .filter(|uv| uv[0] > 44.0 + 1e-6)
            .map(|uv| (uv[0] - 44.0).phypot(uv[1] - 12.0))
            .collect();
        assert!(on_the_end.len() > 20, "{}", on_the_end.len());
        for far in &on_the_end {
            assert!((far - 6.0).abs() < 1e-9, "{far}");
        }

        // The floor is cut to and the post stands.
        let at = |uv: [f64; 2], up: f64| project.frames[0].at(uv) + project.frames[0].normal * up;
        let after = &planned[1].after;
        for uv in [
            [10.0, 12.0],
            [50.0, 12.0],
            [25.0, 6.0],
            [36.0, 17.0],
            [44.0, 12.0],
        ] {
            assert!(!after.material_at(at(uv, 0.25)), "{uv:?}");
            assert!(after.material_at(at(uv, -0.25)), "{uv:?}");
        }
        for uv in [
            [30.0, 12.0],
            [31.5, 13.5],
            [7.5, 12.0],
            [52.5, 12.0],
            [30.0, 3.5],
        ] {
            assert!(after.material_at(at(uv, 0.25)), "{uv:?}");
        }

        // The program read back puts the tool where the paths do.
        let program = project.program(&mill, &planned).expect("written");
        let sections = bedev_machine::read(&mill, &program).expect("read back");
        assert_eq!(sections.len(), planned.len());
        for (section, cut) in sections.iter().zip(&planned) {
            assert_eq!(section.moves.len(), cut.path.steps.len());
            for (m, s) in section.moves.iter().zip(&cut.path.steps) {
                let pose = mill.pose(&m.values, project.setups[0].sits);
                assert!((pose.tip - s.pose.tip).length() < 2e-3);
                assert!((pose.axis - s.pose.axis).length() < 1e-5);
            }
        }
        // The same text gives the same program.
        let again = Project::read(&text).expect("read");
        let replanned = again.plan().expect("planned");
        assert_eq!(again.program(&mill, &replanned).as_ref(), Ok(&program));
    }
}

#[test]
fn a_machine_that_takes_arcs_is_given_the_arcs_of_the_pass_again() {
    let file = |name: &str| {
        let path = format!(
            "{}/../bedev-oracle/cases/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        machine(&std::fs::read_to_string(path).expect("the machine's file")).expect("a machine")
    };
    let (chords, arcs) = (file("mill.machine"), file("arc_mill.machine"));
    // The pass alone, inside the slot's walls and round the outside of
    // a round boss, where the block's top is.
    let inside = rounded("frame Base(origin=0 0 -12, normal=0 0 1, u=1 0 0)")
        .replacen("sits=100 170 -220", "sits=0 0 0", 1)
        .replacen(", less=Post", "", 1)
        .replace("chord=0.01", "chord=0.001");
    let pocket = inside.find("run Pocket").expect("a pocket");
    let pass = inside.find("run Side").expect("a pass");
    let inside = format!("{}{}", &inside[..pocket], &inside[pass..]);
    let outside = inside.replacen("side=inside", "side=outside", 1).replacen(
        "surface Wall Extrude(loop=Rim",
        "surface Wall Extrude(loop=Post",
        1,
    );
    for (text, on_arcs) in [(inside, 2), (outside, 1)] {
        let project = Project::read(&text).expect("read");
        let planned = project.plan().expect("planned");
        let steps = &planned[0].path.steps;
        let long = project.program(&chords, &planned).expect("written");
        let short = project.program(&arcs, &planned).expect("written");
        let turns = |text: &str| {
            text.lines()
                .filter(|l| l.starts_with("G02 ") || l.starts_with("G03 "))
                .count()
        };
        assert_eq!(turns(&long), 0);
        assert_eq!(turns(&short), on_arcs, "{short}");
        assert!(short.lines().count() * 4 < long.lines().count());
        // In chords the program has a move for each step, and read back
        // each is where its step is.
        let read = bedev_machine::read(&chords, &long).expect("read back");
        assert_eq!(read[0].moves.len(), steps.len());
        for (m, s) in read[0].moves.iter().zip(steps) {
            let pose = chords.pose(&m.values, project.setups[0].sits);
            assert!((pose.tip - s.pose.tip).length() < 2e-3);
        }
        // In arcs each move ends on a step, in the path's order, and
        // the last on the last.
        let read = bedev_machine::read(&arcs, &short).expect("read back");
        assert_eq!(
            read[0].moves.iter().filter(|m| m.arc.is_some()).count(),
            on_arcs
        );
        let mut at = 0;
        for m in &read[0].moves {
            let pose = arcs.pose(&m.values, project.setups[0].sits);
            let near = |s: &bedev_path::Step| (pose.tip - s.pose.tip).length() < 2e-3;
            at += steps[at..].iter().position(near).expect("a step") + 1;
        }
        assert_eq!(at, steps.len());
    }
}

/// A slot with a round post in its floor, a pocket round the post and a
/// pass round the post's walls, with every length multiplied by `per`
/// and written in `units`.
fn slotted(units: &str, per: f64) -> String {
    let n = |inches: f64| format!("{}", inches * per);
    format!(
        "\
units {units}
stock Box(w={two}, l={two}, h={half}, x=0, y=0, z=0)
tool T5 Endmill(dia={quarter})
setup Top(offset=G54, sits=0 0 0)
frame Deep(origin=0 0 -{quarter}, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deep
    {half} {half}
    {far} {half}
    arc {far} {one} ccw
    {far} {far}
    {half} {far}
    arc {half} {one} ccw
)
curve Post Circle(frame=Deep, centre={one} {one}, dia={quarter})
surface Floor Region(loop=Rim, less=Post)
surface Sides Extrude(loop=Post, low=0, high={quarter}, side=outside)
run Pocket(setup=Top, tool=T5, floor=Floor, stepover={step}, direction=climb, entry=plunge,
           chord={chord}, stepdown={quarter}, leave={leave}, feed={feed}, plunge={plunge},
           lift={quarter}, spindle=3000, coolant=off)
run Side(setup=Top, tool=T5, walls=Sides, stepdown={quarter}, direction=climb, chord={chord},
         feed={feed}, plunge={plunge}, lift={quarter}, spindle=3000, coolant=off)
",
        two = n(2.0),
        half = n(0.5),
        quarter = n(0.25),
        one = n(1.0),
        far = n(1.5),
        step = n(0.0625),
        leave = n(0.015625),
        chord = n(0.0005),
        feed = n(32.0),
        plunge = n(12.0),
    )
}

#[test]
fn arcs_and_a_circle_written_in_inches_are_planned_as_their_twin_in_millimetres() {
    let inch = Project::read(&slotted("inch", 1.0)).expect("read");
    let mm = Project::read(&slotted("mm", 25.4)).expect("read");
    // Corners, centres and the diameter are all millimetres once read.
    let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9;
    let centre = |edge: Edge| match edge {
        Edge::Arc { centre, ccw: true } => centre,
        other => panic!("{other:?}"),
    };
    assert!(near(centre(inch.curves[0].edges[1]), [38.1, 25.4]));
    assert!(near(inch.curves[1].corners[0], [28.575, 25.4]));
    assert!(near(centre(inch.curves[1].edges[0]), [25.4, 25.4]));
    for (a, b) in inch.curves.iter().zip(&mm.curves) {
        assert_eq!(a.edges.len(), b.edges.len());
        assert!(a.corners.iter().zip(&b.corners).all(|(a, b)| near(*a, *b)));
    }
    let (a, b) = (inch.plan().expect("planned"), mm.plan().expect("planned"));
    assert_eq!(a.len(), 2);
    for (a, b) in a.iter().zip(&b) {
        assert_eq!(a.path.steps.len(), b.path.steps.len());
        assert!(a.path.steps.len() > 40);
        for (a, b) in a.path.steps.iter().zip(&b.path.steps) {
            assert!((a.pose.tip - b.pose.tip).length() < 1e-9);
            assert_eq!(a.pose.axis, b.pose.axis);
        }
    }
    let found = inch.check(&a, 0.01).expect("checked");
    assert!(found.iter().all(|f| f.is_empty()), "{found:?}");

    // An arc's ends are held to a thousandth of a millimetre whatever
    // the unit, and what is said of them is in the text's unit.
    let text = slotted("inch", 1.0);
    let off = |by: &str| text.replacen("arc 1.5 1 ccw", &format!("arc 1.5 {by} ccw"), 1);
    assert!(Project::read(&off("1.00001")).is_ok());
    assert!(Project::read(&off("1.00003")).is_err());
    let refused = Project::read(&off("1.25")).expect_err("refused");
    let Fault::ArcEnds {
        above,
        below,
        within,
    } = refused.fault
    else {
        panic!("{refused}");
    };
    assert_eq!(refused.line, 9);
    assert!((above - 0.75).abs() < 1e-12 && (below - 0.25).abs() < 1e-12);
    assert!((within - 0.001 / 25.4).abs() < 1e-15);
}
