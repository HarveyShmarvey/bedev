//! A setup that says `skip=air`: the passes of its runs that meet no
//! material are left out, and what stands is what stood.

use super::*;
use bedev_path::{Motion, Pose, Step};

/// A pit cut 6 deep, and then a floor round it that is 2 wider on every
/// side: of the floor's loops only those along the walls meet material.
const PITTED: &str = "\
units mm
stock Box(w=60, l=40, h=12, x=0, y=0, z=0)
tool T1 Endmill(dia=8.0)
setup Top(offset=G54, sits=0 0 0)
frame Deep(origin=0 0 -6, normal=0 0 1, u=1 0 0)
curve Inner Loop(frame=Deep
    8 8
    52 8
    52 32
    8 32
)
surface Pit Region(loop=Inner)
curve Outer Loop(frame=Deep
    6 6
    54 6
    54 34
    6 34
)
surface Floor Region(loop=Outer)
run Pocket(setup=Top, tool=T1, floor=Pit, stepover=3.0, direction=climb,
           stepdown=3, entry=plunge, feed=800, plunge=300, lift=5, spindle=3000,
           coolant=on)
run Pocket(setup=Top, tool=T1, floor=Floor, stepover=3.0, direction=climb,
           stepdown=3, entry=plunge, feed=800, plunge=300, lift=5, spindle=3000,
           coolant=on)
";

fn skipping() -> String {
    let with = PITTED.replace("sits=0 0 0)", "sits=0 0 0, skip=air)");
    assert_ne!(with, PITTED);
    with
}

/// How far from its start a pose is along a step of a path, where it is
/// on the straight line the step goes.
fn along(path: &Path, step: usize, pose: &Pose) -> Option<f64> {
    let end = path.steps[step].pose;
    let from = path.steps[step.saturating_sub(1)].pose.tip;
    let (way, gone) = (end.tip - from, pose.tip - from);
    let far = way.unit().map_or(0.0, |way| gone.dot(way));
    let off = way.unit().map_or(gone, |way| gone - way * far);
    let on = off.length() < 1e-9 && far > -1e-9 && far < way.length() + 1e-9;
    (on && pose.axis == end.axis).then_some(far)
}

fn planned(text: &str) -> (Project, Vec<Planned>) {
    let project = Project::read(text).expect("read");
    let planned = project.plan().expect("planned");
    (project, planned)
}

/// Whether every step of `less` is a step of `whole`, in the order they
/// have there.
fn kept_in_order(less: &Path, whole: &Path) -> bool {
    let mut rest = whole.steps.iter();
    less.steps
        .iter()
        .all(|step| rest.any(|other| other == step))
}

#[test]
fn a_setup_says_that_its_runs_skip_air_in_one_word() {
    let project = Project::read(PITTED).expect("read");
    assert!(!project.setups[0].skips_air);
    let project = Project::read(&skipping()).expect("read");
    assert!(project.setups[0].skips_air);
    for other in ["skip=chips", "skip=", "skip=air air"] {
        let text = PITTED.replace("sits=0 0 0)", &format!("sits=0 0 0, {other})"));
        let refused = Project::read(&text).expect_err("no such word");
        assert_eq!(refused.fault, Fault::Value("skip"), "{other}");
    }
}

#[test]
fn passes_in_air_are_left_out_and_what_stands_is_what_stood() {
    let (whole_project, whole) = planned(PITTED);
    let (project, less) = planned(&skipping());
    // The pit meets material with every loop, and is cut as it was.
    assert_eq!(less[0].path, whole[0].path);
    // Of the floor, loops are left out: no pose is new, and those kept
    // are in their order.
    let (short, long) = (&less[1].path, &whole[1].path);
    assert!(
        short.steps.len() < long.steps.len() / 2,
        "{}",
        short.steps.len()
    );
    assert!(kept_in_order(short, long));
    // What each run leaves is the same, to the tolerance, in every cell
    // that holds material either way.
    let blank = project.stock().expect("stock");
    for (with, without) in less.iter().zip(&whole) {
        let mut seen = 0;
        without.after.rebuilt_since(&blank, &mut |centre, _, held| {
            let other = with.after.value(centre);
            if held < 0.0 || other < 0.0 {
                seen += 1;
                assert!(
                    f64::from((held - other).abs()) <= TOLERANCE,
                    "{centre:?}: {held} and {other}"
                );
            }
        });
        assert!(seen > 0);
    }
    // Checking finds nothing in either, and the same left standing.
    let said = project
        .report(&less, Checks::ALL, TOLERANCE)
        .expect("report");
    let was = whole_project
        .report(&whole, Checks::ALL, TOLERANCE)
        .expect("report");
    for run in &said.runs {
        assert_eq!(run.findings, Some(Vec::new()));
        assert!(run.body.as_ref().expect("followed").touches.is_empty());
    }
    let (left, stood) = (said.leftover.expect("left"), was.leftover.expect("left"));
    assert_eq!((left.cells, left.volume), (stood.cells, stood.volume));
    let thick = |left: &bedev_verify::Leftover| left.deepest.map_or(0.0, |d| d.thickness);
    assert!((thick(&left) - thick(&stood)).abs() <= TOLERANCE);
    // The floor cuts less air than it did, and as much material.
    let (now, then) = (said.air.expect("air")[1], was.air.expect("air")[1]);
    assert!(now.air.length < 0.5 * then.air.length, "{now:?} {then:?}");
    let met = |air: &bedev_verify::Air| air.cuts.length - air.air.length;
    assert!(
        (met(&now) - met(&then)).abs() < 0.05 * met(&then),
        "{now:?} {then:?}"
    );
}

#[test]
fn a_run_with_nothing_in_air_is_the_same_path_with_the_word_or_without() {
    // The pit alone, and the floor alone through the whole blank.
    for run in ["floor=Pit", "floor=Floor"] {
        let at = PITTED.find("run Pocket").expect("runs");
        let from = PITTED
            .find(&format!("run Pocket(setup=Top, tool=T1, {run}"))
            .expect("run");
        let end = PITTED[from + 1..]
            .find("run Pocket")
            .map_or(PITTED.len(), |e| from + 1 + e);
        let alone = format!("{}{}", &PITTED[..at], &PITTED[from..end]);
        let (_, whole) = planned(&alone);
        let (_, less) = planned(&alone.replace("sits=0 0 0)", "sits=0 0 0, skip=air)"));
        assert_eq!(whole.len(), 1);
        assert_eq!(less[0].path, whole[0].path, "{run}");
    }
}

#[test]
fn a_sheet_says_that_its_setup_skips_air() {
    for (text, says) in [(PITTED.to_string(), false), (skipping(), true)] {
        let (project, planned) = planned(&text);
        let machine = mill();
        let programs = project.programs(&machine, &planned).expect("written");
        let report = project
            .report(&planned, Checks::ALL, TOLERANCE)
            .expect("report");
        let sheets = project
            .sheets(&machine, &programs, &report)
            .expect("sheets");
        assert_eq!(sheets[0].setup.skips_air, says);
        assert_eq!(
            sheets[0].text().contains("\nskips      air\n"),
            says,
            "{}",
            sheets[0].text()
        );
    }
}

/// A boss 40 by 60 and 6 high at one end of a blank as wide as it is:
/// material stands beside one of its walls only, and a pass round it
/// goes along the other three in air.
const ENDED: &str = "\
units mm
stock Box(w=80, l=60, h=12, x=0, y=0, z=0)
tool T1 Endmill(dia=8.0)
setup Top(offset=G54, sits=0 0 0, skip=air)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deck
    40 0
    40 60
    0 60
    0 0
)
surface Walls Extrude(loop=Rim, low=-6, high=0, side=outside)
run Side(setup=Top, tool=T1, walls=Walls, direction=climb, stepdown=3,
         chord=0.01, feed=800, plunge=300, lift=5, spindle=3000,
         coolant=on)
";

fn trimming(text: &str) -> String {
    let with = text.replace("skip=air", "skip=stretches");
    assert_ne!(with, text);
    with
}

#[test]
fn a_setup_says_that_its_runs_skip_stretches_of_a_pass_in_another_word() {
    let project = Project::read(ENDED).expect("read");
    let setup = &project.setups[0];
    assert!(setup.skips_air && !setup.trims_air);
    let project = Project::read(&trimming(ENDED)).expect("read");
    let setup = &project.setups[0];
    assert!(setup.skips_air && setup.trims_air);
    let neither = Project::read(&ENDED.replace(", skip=air", "")).expect("read");
    assert!(!neither.setups[0].skips_air && !neither.setups[0].trims_air);
    // The sheet says which.
    let (project, planned) = planned(&trimming(ENDED));
    let machine = mill();
    let programs = project.programs(&machine, &planned).expect("written");
    let report = project
        .report(&planned, Checks::ALL, TOLERANCE)
        .expect("report");
    let sheets = project
        .sheets(&machine, &programs, &report)
        .expect("sheets");
    assert!(sheets[0].setup.trims_air);
    let text = sheets[0].text();
    assert!(
        text.contains("\nskips      air, and stretches of a pass\n"),
        "{text}"
    );
}

#[test]
fn stretches_in_air_are_left_out_of_a_pass_and_what_stands_is_what_stood() {
    for direction in ["climb", "conventional"] {
        let text = ENDED.replace("direction=climb", &format!("direction={direction}"));
        // Every level meets material, so with `skip=air` the run is
        // whole.
        let (_, bare) = planned(&text.replace(", skip=air", ""));
        let (whole_project, whole) = planned(&text);
        assert_eq!(whole[0].path, bare[0].path);
        let (project, less) = planned(&trimming(&text));
        let (short, long) = (&less[0].path, &whole[0].path);

        // Every pose is on the way the whole path goes, in its order,
        // or one of them moved up the tool's axis to the height the run
        // travels at: a move without cutting.
        let axis = long.steps[0].pose.axis;
        let high = |step: &Step| (step.pose.tip - long.steps[0].pose.tip).dot(axis);
        let mut at = (0, 0.0);
        let mut put_in = 0;
        for (i, step) in short.steps.iter().enumerate() {
            let found = (at.0..long.steps.len()).find_map(|k| {
                let far = along(long, k, &step.pose)?;
                (k > at.0 || far > at.1 - 1e-9).then_some((k, far))
            });
            if let Some(found) = found {
                at = found;
                continue;
            }
            put_in += 1;
            assert_eq!(step.motion, Motion::Reposition, "{direction} step {i}");
            assert!(high(step).abs() < 1e-9, "{direction} step {i}");
            let straight_up = |other: &Step| {
                let rise = step.pose.tip - other.pose.tip;
                rise.cross(axis).length() < 1e-9
                    && (1..long.steps.len()).any(|k| along(long, k, &other.pose).is_some())
            };
            assert!(
                straight_up(&short.steps[i - 1]) || straight_up(&short.steps[i + 1]),
                "{direction} step {i}"
            );
        }
        assert!(put_in > 0, "{direction}");
        let cuts = |path: &Path| -> f64 {
            let moves = path.steps.windows(2);
            moves
                .filter(|pair| matches!(pair[1].motion, Motion::Cut { .. }))
                .map(|pair| (pair[1].pose.tip - pair[0].pose.tip).length())
                .sum()
        };
        assert!(
            cuts(short) < 0.8 * cuts(long),
            "{direction}: {} of {}",
            cuts(short),
            cuts(long)
        );

        // What the run leaves is the same, to the tolerance, in every
        // cell that holds material either way.
        let blank = project.stock().expect("stock");
        let mut seen = 0;
        whole[0]
            .after
            .rebuilt_since(&blank, &mut |centre, _, held| {
                let other = less[0].after.value(centre);
                if held < 0.0 || other < 0.0 {
                    seen += 1;
                    assert!(
                        f64::from((held - other).abs()) <= TOLERANCE,
                        "{centre:?}: {held} and {other}"
                    );
                }
            });
        assert!(seen > 0);

        // Checking finds no more, the tool is no deeper or wider in the
        // cut, the same is left standing, and less of the run is in
        // air.
        let said = project
            .report(&less, Checks::ALL, TOLERANCE)
            .expect("report");
        let was = whole_project
            .report(&whole, Checks::ALL, TOLERANCE)
            .expect("report");
        let (now, then) = (&said.runs[0], &was.runs[0]);
        assert_eq!(now.findings, then.findings);
        assert_eq!(now.findings, Some(Vec::new()));
        let touches = |run: &RunReport| run.body.as_ref().expect("followed").touches.len();
        assert_eq!(touches(now), touches(then));
        let most = |run: &RunReport| {
            let engaged = run.engagement.expect("engaged");
            let most = |worst: Option<bedev_verify::Worst>| worst.map_or(0.0, |w| w.amount);
            (most(engaged.axial), most(engaged.radial))
        };
        let (bites, bit) = (most(now), most(then));
        assert!(bites.0 <= bit.0 + TOLERANCE && bites.1 <= bit.1 + TOLERANCE);
        let (left, stood) = (said.leftover.expect("left"), was.leftover.expect("left"));
        assert_eq!((left.cells, left.volume), (stood.cells, stood.volume));
        let (now, then) = (said.air.expect("air")[0], was.air.expect("air")[0]);
        assert!(now.air.length < 0.75 * then.air.length, "{now:?} {then:?}");
        let met = |air: &bedev_verify::Air| air.cuts.length - air.air.length;
        assert!(
            (met(&now) - met(&then)).abs() < 0.05 * met(&then),
            "{now:?} {then:?}"
        );

        // The same text gives the same program, byte for byte.
        let machine = mill();
        let write = |project: &Project, planned: &[Planned]| {
            project.programs(&machine, planned).expect("written")[0]
                .text
                .clone()
        };
        let (again_project, again) = planned(&trimming(&text));
        assert_eq!(write(&project, &less), write(&again_project, &again));
        assert_ne!(write(&project, &less), write(&whole_project, &whole));
    }
}

#[test]
fn a_run_cut_with_wear_compensation_is_not_trimmed_inside_a_pass() {
    let worn = ENDED.replace("chord=0.01,", "chord=0.01, lead=6, wear=on,");
    assert_ne!(worn, ENDED);
    let (_, whole) = planned(&worn);
    let (_, less) = planned(&trimming(&worn));
    assert_eq!(whole[0].wear.len(), 2);
    assert_eq!(
        (&less[0].path, &less[0].wear),
        (&whole[0].path, &whole[0].wear)
    );
    // Without the shift the same run is trimmed.
    let (_, led) = planned(&trimming(&worn.replace(" wear=on,", "")));
    assert_ne!(led[0].path, whole[0].path);
}

#[test]
fn an_edge_a_hole_and_a_cutter_on_a_neck_are_cut_whole_whatever_the_setup_says() {
    let case = |name: &str| {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");
        std::fs::read_to_string(format!("{dir}/{name}.part")).expect("the case")
    };
    // The run of each case that is one of those.
    for (name, run) in [("edge_round", 1), ("drilled_plate", 0), ("side_groove", 1)] {
        let text = case(name);
        let with = text.replacen("sits=0 0 0)", "sits=0 0 0, skip=stretches)", 1);
        let with = with.replacen("-220)", "-220, skip=stretches)", 1);
        assert_ne!(with, text, "{name}");
        let (_, whole) = planned(&text);
        let (project, less) = planned(&with);
        assert!(project.setups[0].trims_air);
        assert_eq!(less[run].path, whole[run].path, "{name}");
    }
}

#[test]
fn a_spring_pass_is_gone_round_whole_though_it_meets_no_material() {
    let sprung = ENDED.replace("chord=0.01,", "chord=0.01, spring=1,");
    assert_ne!(sprung, ENDED);
    let (_, whole) = planned(&sprung);
    let (_, less) = planned(&trimming(&sprung));
    let (short, long) = (&less[0].path.steps, &whole[0].path.steps);
    assert!(short.len() < long.len());
    // The tool comes down onto the pass's start and closes the pass
    // there, and closes the spring pass there again, at each of two
    // levels.
    let closes = |level: usize| -> Vec<usize> {
        let down: Vec<usize> = (1..long.len())
            .filter(|&i| {
                long[i - 1].motion == Motion::Reposition && long[i].motion != Motion::Reposition
            })
            .collect();
        assert_eq!(down.len(), 2);
        let start = long[down[level]].pose;
        (0..long.len()).filter(|&i| long[i].pose == start).collect()
    };
    for level in 0..2 {
        let closes = closes(level);
        assert_eq!(closes.len(), 3, "level {level}");
        let spring = &long[closes[1]..=closes[2]];
        assert!(
            short.windows(spring.len()).any(|steps| steps == spring),
            "level {level}"
        );
    }
}

#[test]
fn a_pocket_is_trimmed_inside_its_passes_and_what_stands_is_what_stood() {
    // The floor round a boss, finished after its walls were gone round:
    // most of each loop is in air.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");
    let text = std::fs::read_to_string(format!("{dir}/pocket_boss.part")).expect("the case");
    let skipping = text.replace("sits=0 0 0)", "sits=0 0 0, skip=air)");
    assert_ne!(skipping, text);
    let (whole_project, whole) = planned(&skipping);
    let (project, less) = planned(&trimming(&skipping));
    let trimmed: Vec<usize> = (0..whole.len())
        .filter(|&run| less[run].path != whole[run].path)
        .collect();
    assert_eq!(trimmed, [3]);
    assert_eq!(project.runs[3].cut.word(), "Pocket");
    let (short, long) = (&less[3].path, &whole[3].path);
    assert!(short.steps.len() < long.steps.len());
    // No pose that cuts is new but the ones come down onto, which the
    // whole path has.
    for step in &short.steps {
        if step.motion != Motion::Reposition {
            assert!((0..long.steps.len()).any(|k| along(long, k, &step.pose).is_some()));
        }
    }
    let blank = project.stock().expect("stock");
    for (with, without) in less.iter().zip(&whole) {
        let mut seen = 0;
        without.after.rebuilt_since(&blank, &mut |centre, _, held| {
            let other = with.after.value(centre);
            if held < 0.0 || other < 0.0 {
                seen += 1;
                assert!(
                    f64::from((held - other).abs()) <= TOLERANCE,
                    "{centre:?}: {held} and {other}"
                );
            }
        });
        assert!(seen > 0);
    }
    let said = project
        .report(&less, Checks::ALL, TOLERANCE)
        .expect("report");
    let was = whole_project
        .report(&whole, Checks::ALL, TOLERANCE)
        .expect("report");
    for (now, then) in said.runs.iter().zip(&was.runs) {
        assert_eq!(now.findings, then.findings);
        assert_eq!(now.findings, Some(Vec::new()));
        let touches = |run: &RunReport| run.body.as_ref().expect("followed").touches.len();
        assert_eq!(touches(now), touches(then));
        let most = |run: &RunReport| {
            let engaged = run.engagement.expect("engaged");
            let most = |worst: Option<bedev_verify::Worst>| worst.map_or(0.0, |w| w.amount);
            (most(engaged.axial), most(engaged.radial))
        };
        let (bites, bit) = (most(now), most(then));
        assert!(bites.0 <= bit.0 + TOLERANCE && bites.1 <= bit.1 + TOLERANCE);
    }
    let (left, stood) = (said.leftover.expect("left"), was.leftover.expect("left"));
    assert_eq!((left.cells, left.volume), (stood.cells, stood.volume));
    let (now, then) = (said.air.expect("air")[3], was.air.expect("air")[3]);
    assert!(now.cuts.minutes < then.cuts.minutes, "{now:?} {then:?}");
}

/// A boss 6 high with a wall that bows out past the side of its blank,
/// and material beside its other three: a pass round it goes along the
/// bow in air, little farther than the way straight over it.
const SIDED: &str = "\
units mm
stock Box(w=80, l=140, h=12, x=0, y=-20, z=0)
tool T1 Endmill(dia=8.0)
setup Top(offset=G54, sits=0 0 0, skip=stretches)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deck
    40 0
    40 100
    0 100
    -4.3 90
    -8.2 80
    -11.3 70
    -13.3 60
    -14 50
    -13.3 40
    -11.3 30
    -8.2 20
    -4.3 10
    0 0
)
surface Walls Extrude(loop=Rim, low=-6, high=0, side=outside)
run Side(setup=Top, tool=T1, walls=Walls, direction=climb, stepdown=3,
         chord=0.01, feed=800, plunge=300, lift=5, spindle=3000,
         coolant=on)
";

/// The mill, stating how fast its slides go where they do not cut and
/// how fast they come to that.
fn rated_mill() -> Machine {
    let mut mill = mill();
    let each = |value: f64| {
        ["X", "Y", "Z"]
            .map(|word| (word.to_string(), value))
            .to_vec()
    };
    mill.words.rapid_rates = each(60000.0);
    mill.words.rapid_accelerations = each(19613.3);
    mill
}

#[test]
fn a_wall_part_of_which_is_in_air_is_divided_where_what_is_left_out_of_it_ends() {
    // The boss at the end of its blank, begun from a corner in air: its
    // wall beside material runs on past the blank at both its ends.
    let text = trimming(ENDED);
    let read = Project::read(&text).expect("read");
    let whole = Project::read(ENDED).expect("read").plan().expect("planned");
    let rated = read.planned_for(&rated_mill());
    let less = rated.plan().expect("planned");
    let (short, long) = (&less[0].path, &whole[0].path);
    // The other three walls are 40, 60 and 40 long, and are gone round
    // at each of two levels, but for the way beside the one that cuts.
    let gone = cut_length(long) - cut_length(short);
    assert!(gone > 200.0, "{gone}");
    let own = |step: &Step| long.steps.iter().any(|had| had.pose == step.pose);
    let cuts = short.steps.iter().enumerate();
    let divided: Vec<usize> = cuts
        .filter(|(_, step)| step.motion != Motion::Reposition && !own(step))
        .map(|(i, _)| i)
        .collect();
    assert!(!divided.is_empty());
    for i in divided {
        // It lifts from there, or has come down there.
        let beside = [i - 1, i + 1].map(|k| short.steps[k].motion);
        assert!(beside.contains(&Motion::Reposition), "{i}");
    }
    let report = |planned: &[Planned]| {
        let report = rated.report(planned, Checks::ALL, TOLERANCE);
        let report = report.expect("report");
        let left = report.leftover.expect("left");
        (report.runs[0].findings.clone(), left.cells, left.volume)
    };
    assert_eq!(report(&less), report(&whole));
}

/// How far a path goes cutting.
fn cut_length(path: &Path) -> f64 {
    let moves = path.steps.windows(2);
    moves
        .filter(|pair| matches!(pair[1].motion, Motion::Cut { .. }))
        .map(|pair| (pair[1].pose.tip - pair[0].pose.tip).length())
        .sum()
}

#[test]
fn a_project_planned_for_a_machine_that_states_its_rates_leaves_out_more_stretches() {
    let read = Project::read(SIDED).expect("read");
    assert_eq!(read.rapid, None);
    let unrated = read.clone().planned_for(&mill());
    assert_eq!(unrated.rapid, None);
    let rated = read.clone().planned_for(&rated_mill());
    assert_eq!(
        rated.rapid,
        Some(Rapid {
            rate: 60000.0,
            acceleration: Some(19613.3)
        })
    );
    let whole = read.plan().expect("planned");
    // A machine that states no rates plans as no machine does.
    let same = unrated.plan().expect("planned");
    for (a, b) in whole.iter().zip(&same) {
        assert_eq!(a.path, b.path);
    }
    // With no rate known the pass goes along the bow in air: the way
    // over is little shorter, and the way down is slow. With the
    // machine's, the tool lifts over it.
    let less = rated.plan().expect("planned");
    let (short, long) = (&less[0].path, &whole[0].path);
    assert!(
        cut_length(short) < 0.9 * cut_length(long),
        "{} of {}",
        cut_length(short),
        cut_length(long)
    );
    // What stands is what stood, to the tolerance, and checking finds
    // nothing either way.
    let blank = read.stock().expect("stock");
    let mut seen = 0;
    whole[0]
        .after
        .rebuilt_since(&blank, &mut |centre, _, held| {
            let other = less[0].after.value(centre);
            if held < 0.0 || other < 0.0 {
                seen += 1;
                assert!(
                    f64::from((held - other).abs()) <= TOLERANCE,
                    "{centre:?}: {held} and {other}"
                );
            }
        });
    assert!(seen > 0);
    let found = |project: &Project, planned: &[Planned]| {
        let found = project.check(planned, TOLERANCE).expect("checked");
        found.iter().map(Vec::len).sum::<usize>()
    };
    assert_eq!((found(&read, &whole), found(&rated, &less)), (0, 0));
    // The same project planned for the same machine again is planned the
    // same.
    let again = read
        .clone()
        .planned_for(&rated_mill())
        .plan()
        .expect("planned");
    assert_eq!(again[0].path, less[0].path);
}

#[test]
fn only_a_setup_that_skips_stretches_is_planned_with_the_machines_rates() {
    for skip in ["", ", skip=air"] {
        let text = SIDED.replace(", skip=stretches", skip);
        assert_ne!(text, SIDED);
        let read = Project::read(&text).expect("read");
        let rated = read.clone().planned_for(&rated_mill());
        assert!(!rated.planned_at_rates(0));
        let (a, b) = (
            read.plan().expect("planned"),
            rated.plan().expect("planned"),
        );
        for (a, b) in a.iter().zip(&b) {
            assert_eq!(a.path, b.path, "{skip}");
        }
        // Its program says nothing of the rates, and its runs are kept
        // whatever they are.
        let said = rated.said(&rated_mill(), 0..1);
        assert!(!said
            .first
            .iter()
            .any(|line| line == crate::header::AT_RATES));
        assert_eq!(crate::kept_runs(&read, &rated), 1);
    }
}

#[test]
fn a_program_and_its_sheet_say_that_paths_were_planned_with_the_machines_rates() {
    let machine = rated_mill();
    let read = Project::read(SIDED).expect("read");
    let rated = read.clone().planned_for(&machine);
    assert!(rated.planned_at_rates(0) && !read.planned_at_rates(0));
    for (project, says) in [(&read, false), (&rated, true)] {
        let said = project.said(&machine, 0..1);
        let line = said
            .first
            .iter()
            .any(|line| line == crate::header::AT_RATES);
        assert_eq!(line, says);
        let planned = project.plan().expect("planned");
        let programs = project.programs(&machine, &planned).expect("written");
        let report = project
            .report(&planned, Checks::ALL, TOLERANCE)
            .expect("report");
        let sheets = project
            .sheets(&machine, &programs, &report)
            .expect("sheets");
        assert_eq!(sheets[0].setup.at_rates, says);
        let text = sheets[0].text();
        assert_eq!(
            text.contains("\nplanned    with the machine's rapid rates\n"),
            says,
            "{text}"
        );
    }
    // It is said with the header off too: it is of what the program was
    // written from.
    let off = SIDED.replace("skip=stretches", "skip=stretches, header=off");
    let off = Project::read(&off).expect("read").planned_for(&machine);
    let said = off.said(&machine, 0..1);
    assert!(said
        .first
        .iter()
        .any(|line| line == crate::header::AT_RATES));
}

#[test]
fn runs_planned_with_a_machines_rates_are_kept_only_while_the_rates_are_what_they_were() {
    let read = Project::read(SIDED).expect("read");
    let rated = read.clone().planned_for(&rated_mill());
    assert_eq!(crate::kept_runs(&rated, &rated), 1);
    // Rates come, go or change: no run of the setup is kept.
    assert_eq!(crate::kept_runs(&read, &rated), 0);
    assert_eq!(crate::kept_runs(&rated, &read), 0);
    let mut slower = rated_mill();
    slower.words.rapid_rates[2].1 = 20000.0;
    let slower = read.clone().planned_for(&slower);
    assert_eq!(crate::kept_runs(&rated, &slower), 0);
    // A rate that is not the slowest slide's changes nothing planned.
    let mut other = rated_mill();
    other.words.rapid_rates[0].1 = 90000.0;
    let other = read.clone().planned_for(&other);
    assert_eq!(crate::kept_runs(&rated, &other), 1);
    // What is kept plans as the whole project does.
    let planned = rated.plan().expect("planned");
    let resumed = slower.plan_from(Vec::new()).expect("planned");
    let whole = slower.plan().expect("planned");
    assert_eq!(planned.len(), resumed.len());
    for (a, b) in resumed.iter().zip(&whole) {
        assert_eq!(a.path, b.path);
    }
}
