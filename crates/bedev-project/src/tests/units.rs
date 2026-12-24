//! A project written in inches: read into millimetres, planned as its
//! millimetre twin is, and written in inches where the machine says how.

use super::*;
use bedev_machine::{Unit, Writes};

/// A block 4 by 3 by 1 with a pocket half an inch deep and walls cut
/// round an island in it, with every kind of length a project holds, in
/// inches.
pub(super) const DRESSED: &str = "\
units inch
machine \"inch_mill.machine\"
stock Box(w=4, l=3, h=1, x=0, y=0, z=0)
tool T5 Endmill(dia=0.25, flute_len=0.75, shank_dia=0.25,
     stickout=1.5, gauge_len=3, holder_nose_dia=1, holder_nose_len=0.5, holder_body_dia=2)
setup Top(offset=G54, sits=4 8 -16)
frame Deep(origin=0 0 -0.5, normal=0 0 2, u=3 0 0)
curve Rim Loop(frame=Deep
    0.5 0.5
    3.5 0.5
    3.5 2.5
    0.5 2.5
)
curve Post Loop(frame=Deep
    1.5 1
    2.5 1
    2.5 2
    1.5 2
)
surface Floor Region(loop=Rim, less=Post)
surface Sides Extrude(loop=Post, low=0, high=0.5, side=outside)
run Pocket(setup=Top, tool=T5, floor=Floor, stepover=0.125, direction=climb, entry=helix,
           ramp=3, helix=0.1875, chord=0.0005, stepdown=0.25, leave=0.015625, feed=32,
           plunge=12, lift=0.25, spindle=3000, coolant=off)
run Side(setup=Top, tool=T5, walls=Sides, stepdown=0.5, direction=climb, chord=0.0005,
         lead=0.125, feed=24, plunge=12, lift=0.25, spindle=3000, coolant=off)
";

/// A block 2 by 1.5 by 0.5 with a pocket a quarter of an inch deep, every
/// length in inches.
pub(super) const INCH: &str = "\
units inch
machine \"inch_mill.machine\"
stock Box(w=2, l=1.5, h=0.5, x=0, y=0, z=0)
tool T5 Endmill(dia=0.25, flute_len=0.75)
setup Top(offset=G54, sits=4 8 -16)
frame Deep(origin=0 0 -0.25, normal=0 0 2, u=3 0 0)
curve Rim Loop(frame=Deep
    0.25 0.25
    1.75 0.25
    1.75 1.25
    0.25 1.25
)
surface Floor Region(loop=Rim)
run Pocket(setup=Top, tool=T5, floor=Floor, stepover=0.125, direction=climb, entry=ramp,
           ramp=3, stepdown=0.125, leave=0.015625, feed=32, plunge=12, lift=0.25,
           spindle=3000, coolant=off)
run Pocket(setup=Top, tool=T5, floor=Floor, stepover=0.125, direction=climb, entry=plunge,
           stepdown=0.25, feed=24, plunge=12, lift=0.25, spindle=3000, coolant=off)
";

/// The same part with every length and feed in millimetres.
const TWIN: &str = "\
units mm
machine \"inch_mill.machine\"
stock Box(w=50.8, l=38.1, h=12.7, x=0, y=0, z=0)
tool T5 Endmill(dia=6.35, flute_len=19.05)
setup Top(offset=G54, sits=101.6 203.2 -406.4)
frame Deep(origin=0 0 -6.35, normal=0 0 2, u=3 0 0)
curve Rim Loop(frame=Deep
    6.35 6.35
    44.45 6.35
    44.45 31.75
    6.35 31.75
)
surface Floor Region(loop=Rim)
run Pocket(setup=Top, tool=T5, floor=Floor, stepover=3.175, direction=climb, entry=ramp,
           ramp=3, stepdown=3.175, leave=0.396875, feed=812.8, plunge=304.8, lift=6.35,
           spindle=3000, coolant=off)
run Pocket(setup=Top, tool=T5, floor=Floor, stepover=3.175, direction=climb, entry=plunge,
           stepdown=6.35, feed=609.6, plunge=304.8, lift=6.35, spindle=3000, coolant=off)
";

#[test]
fn every_length_and_feed_written_in_inches_is_read_into_millimetres() {
    let project = Project::read(DRESSED).expect("read");
    assert_eq!(project.units, Unit::Inch);
    // Each is the number written, times 25.4.
    let mm = |inches: f64| inches * 25.4;
    assert_eq!(
        project.stock,
        Blank::Box {
            min: P3::new(0.0, 0.0, -25.4),
            max: P3::new(101.6, mm(3.0), 0.0)
        }
    );
    let tool = &project.tools[0].tool;
    assert_eq!((tool.dia, tool.flute_len), (6.35, Some(mm(0.75))));
    assert_eq!((tool.shank_dia, tool.neck_dia), (Some(6.35), None));
    assert_eq!(
        (tool.stickout, tool.gauge_len),
        (Some(mm(1.5)), Some(mm(3.0)))
    );
    assert_eq!(tool.holder_nose_dia, Some(25.4));
    assert_eq!(tool.holder_nose_len, Some(12.7));
    assert_eq!(tool.holder_body_dia, Some(50.8));
    let necked = DRESSED.replace(
        "shank_dia=0.25",
        "shank_dia=0.25, neck_dia=0.125, neck_len=0.5",
    );
    let necked = Project::read(&necked).expect("read");
    let tool = &necked.tools[0].tool;
    assert_eq!((tool.neck_dia, tool.neck_len), (Some(3.175), Some(12.7)));
    assert_eq!(project.setups[0].sits, P3::new(101.6, 203.2, -406.4));
    // A direction has no unit.
    let frame = &project.frames[0];
    assert_eq!(frame.origin, P3::new(0.0, 0.0, -12.7));
    assert_eq!((frame.normal, frame.u), (V3::Z, V3::X));
    assert_eq!(project.curves[0].corners[2], [mm(3.5), 63.5]);
    let walls = project.surfaces[1].extrude().expect("walls");
    assert_eq!((walls.low(), walls.high()), (0.0, 12.7));
    assert_eq!(
        project.runs[0].cut,
        Cut::Pocket {
            floor: 0,
            stepover: 3.175,
            direction: Direction::Climb,
            chord: Some(mm(0.0005)),
            // An angle is degrees whatever the unit.
            entry: Entry::Helix {
                angle: 3.0,
                diameter: mm(0.1875)
            },
            // The one old `leave` is the floor's and the walls' both.
            leave_wall: Some(mm(0.015625)),
        }
    );
    assert_eq!(
        project.runs[0].how,
        Pass {
            feed: 812.8,
            plunge: mm(12.0),
            lift: 6.35,
            stepdown: 6.35,
            leave: Some(0.396875)
        }
    );
    assert_eq!(project.runs[0].spindle, 3000.0);
    assert_eq!(
        project.runs[1].cut,
        Cut::Side {
            walls: 1,
            direction: Direction::Climb,
            chord: Some(mm(0.0005)),
            lead: Some(3.175),
            stepover: None,
            width: None,
            spring: None,
            entry: None,
            leave_floor: None,
            wear: false,
        }
    );
    // A round blank is read so too.
    let round = DRESSED.replace(
        "stock Box(w=4, l=3, h=1, x=0, y=0, z=0)",
        "stock Cylinder(dia=6, h=1, base=2 1.5 -1, axis=0 0 5)",
    );
    assert_eq!(
        Project::read(&round).expect("read").stock,
        Blank::Cylinder {
            base: P3::new(50.8, mm(1.5), -25.4),
            axis: V3::Z,
            radius: mm(6.0) / 2.0,
            height: 25.4
        }
    );
    // What a statement says stays as it is written.
    let stock = &project.statements[project.statement(Line::Stock, 0).expect("placed")];
    assert_eq!(stock.fields[0].value.text, "4");
    // A unit that is neither is refused.
    let fault = Project::read(&DRESSED.replace("units inch", "units foot")).err();
    assert_eq!(
        fault.map(|e| (e.line, e.fault)),
        Some((1, Fault::Written("units mm or units inch")))
    );
}

#[test]
fn a_part_written_in_inches_is_planned_and_checked_as_its_twin_in_millimetres() {
    let inch = Project::read(INCH).expect("read");
    let mm = Project::read(TWIN).expect("read");
    assert_eq!(mm.units, Unit::Mm);
    assert_eq!(inch.runs.len(), mm.runs.len());
    let (a, b) = (inch.plan().expect("planned"), mm.plan().expect("planned"));
    for (a, b) in a.iter().zip(&b) {
        assert_eq!(a.path.steps.len(), b.path.steps.len());
        assert!(a.path.steps.len() > 20);
        for (a, b) in a.path.steps.iter().zip(&b.path.steps) {
            assert!((a.pose.tip - b.pose.tip).length() < 1e-9);
            assert_eq!(a.pose.axis, b.pose.axis);
            match (a.motion, b.motion) {
                (bedev_path::Motion::Reposition, bedev_path::Motion::Reposition) => {}
                (
                    bedev_path::Motion::Cut {
                        feed: fa,
                        contact: ca,
                    },
                    bedev_path::Motion::Cut {
                        feed: fb,
                        contact: cb,
                    },
                ) => assert!(ca == cb && (fa - fb).abs() < 1e-9),
                other => panic!("{other:?}"),
            }
        }
    }
    let found = inch.check(&a, 0.01).expect("checked");
    assert!(found.iter().all(|f| f.is_empty()), "{found:?}");
}

/// The mill with a control that is told the unit of its program.
fn either_mill() -> Machine {
    let mut mill = mill();
    mill.words.start = vec!["%".to_string(), "{units}".to_string()];
    let writes = |unit, word: &str, decimals| Writes {
        unit,
        word: word.to_string(),
        decimals,
        speed_decimals: None,
        feed_decimals: None,
    };
    mill.words.writes = vec![writes(Unit::Mm, "G21", 3), writes(Unit::Inch, "G20", 4)];
    mill
}

#[test]
fn the_program_is_in_the_projects_unit_where_the_machine_says_how_and_reads_back() {
    let inch = Project::read(INCH).expect("read");
    let mm = Project::read(TWIN).expect("read");
    let planned = inch.plan().expect("planned");
    let either = either_mill();
    let (text, wrote) = inch.program_lines(&either, &planned).expect("written");
    assert!(
        text.starts_with("%\nG20\nT5 M06\nG54\nS3000.0000 M03\nG00 "),
        "{text}"
    );
    // Every number has four decimal places, and none more than a block
    // of four inches asks for.
    let numbers = text
        .lines()
        .filter(|l| l.starts_with("G0") || l.starts_with(['X', 'Y', 'Z']))
        .flat_map(|l| l.split(' ').filter(|word| !word.starts_with("G0")))
        .map(|word| word.trim_start_matches(|c: char| c.is_ascii_alphabetic()));
    let mut count = 0;
    for number in numbers {
        let (whole, places) = number.split_once('.').expect("a point");
        assert_eq!(places.len(), 4, "{number}");
        assert!(
            whole.parse::<f64>().expect("a number").abs() < 40.0,
            "{number}"
        );
        count += 1;
    }
    assert!(count > 100);
    assert!(text.contains(" F32.0000"), "{text}");
    assert!(text.contains(" F12.0000"), "{text}");
    assert_eq!(wrote.len(), 2);
    // Read back, it is millimetres again and where the paths are, to
    // half of the last place written: 0.00005 inches a slide.
    let sections = bedev_machine::read(&either, &text).expect("read back");
    for (section, cut) in sections.iter().zip(&planned) {
        assert_eq!(section.moves.len(), cut.path.steps.len());
        for (m, s) in section.moves.iter().zip(&cut.path.steps) {
            let pose = either.pose(&m.values, inch.setups[0].sits);
            assert!((pose.tip - s.pose.tip).length() < 0.0023);
            match (m.feed, s.motion) {
                (Some(read), bedev_path::Motion::Cut { feed, .. }) => {
                    assert!((read - feed).abs() < 0.0013)
                }
                (None, bedev_path::Motion::Reposition) => {}
                other => panic!("{other:?}"),
            }
        }
    }
    // The same text gives the same bytes.
    let again = Project::read(INCH).expect("read");
    let replanned = again.plan().expect("planned");
    assert_eq!(again.program(&either, &replanned).as_ref(), Ok(&text));

    // The twin in millimetres is written in millimetres on the same
    // machine, with the word that says so.
    let metric = mm.program(&either, &planned).expect("written");
    assert!(
        metric.starts_with("%\nG21\nT5 M06\nG54\nS3000.000 M03\nG00 "),
        "{metric}"
    );
    // A machine that states no unit is written for in millimetres, and
    // a project in inches on it is the program its twin is.
    let plain = inch.program(&mill(), &planned).expect("written");
    assert_eq!(plain, metric.replace("%\nG21\n", "%\n"));
    // A machine that takes inches alone is written for in inches, by a
    // project in either unit.
    let mut only = either_mill();
    only.words.writes.remove(0);
    assert_eq!(mm.program(&only, &planned).as_ref(), Ok(&text));
    assert_eq!(inch.program(&only, &planned).as_ref(), Ok(&text));
}
