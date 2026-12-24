//! A setup that says how its tools come down to material and leave it:
//! `feed_height`, and with it `fast_feed`.

use super::*;
use bedev_path::{Motion, Step};

/// A case, with its first setup saying this as well.
fn case(name: &str, says: &str) -> String {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");
    let text = std::fs::read_to_string(format!("{dir}/{name}.part")).expect("the case");
    saying(&text, says)
}

/// The text with each setup saying this as well.
fn saying(text: &str, says: &str) -> String {
    let with: String = text
        .lines()
        .map(|line| match line.strip_prefix("setup ") {
            Some(_) => line.replacen("offset=", &format!("{says}offset="), 1) + "\n",
            None => format!("{line}\n"),
        })
        .collect();
    assert_eq!(with == format!("{}\n", text.trim_end()), says.is_empty());
    with
}

const RAPID: &str = "feed_height=2, ";
const FED: &str = "feed_height=2, fast_feed=3000, ";

fn planned(text: &str) -> (Project, Vec<Planned>) {
    let project = Project::read(text).expect("read");
    let planned = project.plan().expect("planned");
    (project, planned)
}

/// How far each step of a path goes up its own axis, where it goes along
/// that alone and does not turn it.
fn rises(steps: &[Step]) -> Vec<f64> {
    let rise = |i: usize| {
        let (Some(before), step) = (i.checked_sub(1).map(|b| steps[b]), steps[i]) else {
            return 0.0;
        };
        let (axis, way) = (step.pose.axis, step.pose.tip - before.pose.tip);
        let along = before.pose.axis == axis && way.cross(axis).length() < 1e-9;
        if along {
            way.dot(axis)
        } else {
            0.0
        }
    };
    (0..steps.len()).map(rise).collect()
}

#[test]
fn a_setup_says_how_its_tools_come_down_and_lift() {
    let approach = |text: &str| Project::read(text).expect("read").setups[0].approach;
    assert_eq!(approach(&case("profile_boss", "")), None);
    let rapid = Approach {
        feed_height: 2.0,
        fast_feed: None,
    };
    assert_eq!(approach(&case("profile_boss", RAPID)), Some(rapid));
    let fed = Approach {
        fast_feed: Some(3000.0),
        ..rapid
    };
    assert_eq!(approach(&case("profile_boss", FED)), Some(fed));
    // In inches both are lengths of the file's unit.
    let inch = case("pocket_levels_inch", "feed_height=0.125, fast_feed=120, ");
    let Some(said) = approach(&inch) else {
        panic!("it says so");
    };
    assert!((said.feed_height - 3.175).abs() < 1e-12);
    assert!((said.fast_feed.expect("a feed") - 3048.0).abs() < 1e-9);
}

#[test]
fn a_feed_with_no_height_and_a_value_that_is_not_positive_are_refused_by_the_line() {
    let text = case("profile_boss", "");
    let line = 1 + text
        .lines()
        .position(|line| line.starts_with("setup "))
        .expect("a setup");
    let refused = |says: &str| {
        let refused = Project::read(&saying(&text, says)).expect_err("refused");
        assert_eq!(refused.line, line, "{says}");
        refused.fault
    };
    assert_eq!(refused("fast_feed=3000, "), Fault::Missing("feed_height"));
    for value in ["0", "-2", "x", "nan", "2 2"] {
        assert_eq!(
            refused(&format!("feed_height={value}, ")),
            Fault::Value("feed_height")
        );
        assert_eq!(
            refused(&format!("feed_height=2, fast_feed={value}, ")),
            Fault::Value("fast_feed")
        );
    }
}

/// Plans a text whose setups say nothing of it and with each style said,
/// and holds what is cut, checked and written to what it is without.
/// `changes` says of each run whether its path is another.
fn same_but_for_its_ways(name: &str, text: &str, changes: &[bool], machine: &Machine) {
    let (bare_project, bare) = planned(text);
    let tolerance = TOLERANCE;
    let found = |project: &Project, planned: &[Planned]| {
        let report = project.report(planned, Checks::ALL, tolerance);
        let report = report.expect("report");
        let left = report.leftover.expect("left");
        let runs: Vec<(usize, usize)> = report
            .runs
            .iter()
            .map(|run| {
                let touches = run.body.as_ref().expect("followed").touches.len();
                (run.findings.as_ref().expect("checked").len(), touches)
            })
            .collect();
        (runs, left.cells, left.volume)
    };
    let was = found(&bare_project, &bare);
    for says in [RAPID, FED] {
        let (project, made) = planned(&saying(text, says));
        let changed: Vec<bool> = made
            .iter()
            .zip(&bare)
            .map(|(now, was)| now.path != was.path)
            .collect();
        assert_eq!(changed, changes, "{name} {says}");
        assert_eq!(found(&project, &made), was, "{name} {says}");
        for (run, (now, _)) in made.iter().zip(&changed).enumerate() {
            if !changes[run] {
                continue;
            }
            let steps = &now.path.steps;
            let rises = rises(steps);
            for i in 1..steps.len() {
                let from_travel = rises[i] < -1e-9 && steps[i - 1].motion == Motion::Reposition;
                let lifts = rises[i] > 1e-9;
                let feed = match steps[i].motion {
                    Motion::Cut { feed, .. } => Some(feed),
                    Motion::Reposition => None,
                };
                match says {
                    RAPID if lifts => assert_eq!(feed, None, "{name} run {run} step {i}"),
                    FED if lifts => assert_eq!(feed, Some(3000.0), "{name} run {run} step {i}"),
                    // What is left at the plunge feed after a move without
                    // cutting is the stated height, or more where the way
                    // down goes on into material.
                    RAPID if from_travel && feed.is_some() => {
                        assert!(rises[i] < -2.0 + 1e-6, "{name} run {run} step {i}");
                    }
                    FED if from_travel => {
                        assert_eq!(feed, Some(3000.0), "{name} run {run} step {i}");
                    }
                    _ => {}
                }
            }
        }
        // It is written, and the program reads back as the paths.
        project.programs(machine, &made).expect("written");
    }
}

#[test]
fn every_run_with_a_way_down_is_changed_and_a_run_that_makes_holes_is_not() {
    let mill = mill();
    let text = |name: &str| case(name, "");
    same_but_for_its_ways("edge_round", &text("edge_round"), &[true, true], &mill);
    same_but_for_its_ways("side_groove", &text("side_groove"), &[true, true], &mill);
    let drilled = text("drilled_plate");
    let runs = Project::read(&drilled).expect("read").runs.len();
    same_but_for_its_ways("drilled_plate", &drilled, &vec![false; runs], &mill);
}

#[test]
fn a_boss_at_an_edge_of_its_blank_is_left_and_come_to_over_each_stretch_so() {
    let text = case("profile_boss_stretches", "");
    same_but_for_its_ways("profile_boss_stretches", &text, &[true], &mill());
    let passes = text.replace("skip=stretches", "skip=air");
    same_but_for_its_ways("skip=air", &passes, &[true], &mill());
    let whole = text.replace(", skip=stretches", "");
    same_but_for_its_ways("no skip", &whole, &[true], &mill());
}

#[test]
fn a_run_with_wear_compensation_is_written_with_its_shift_and_reads_back() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");
    let machine = std::fs::read_to_string(format!("{dir}/arc_mill.machine")).expect("a file");
    let machine = crate::machine(&machine).expect("a machine");
    let text = case("profile_wear", "");
    same_but_for_its_ways("profile_wear", &text, &[true, true], &machine);
    // The lines that turn the shift on and off are the lines they were.
    let turns = |text: &str| -> Vec<String> {
        let (project, planned) = planned(text);
        let programs = project.programs(&machine, &planned).expect("written");
        let lines = programs[0].text.lines();
        lines
            .filter(|line| line.contains("G41") || line.contains("G40 "))
            .map(|line| line.split(" F").next().unwrap_or(line).to_string())
            .collect()
    };
    let was = turns(&text);
    assert!(was.len() >= 4, "{was:?}");
    for says in [RAPID, FED] {
        assert_eq!(turns(&saying(&text, says)), was);
    }
}

#[test]
#[ignore = "slow"]
fn walls_the_tool_leans_along_are_come_down_to_so_along_its_own_axis() {
    let text = format!(
        "{}run Side(setup=Top, tool=T1, walls=Outer, direction=climb, stepdown=20, chord=0.05,\n         lead=8, feed=600, plunge=200, lift=5, spindle=3000, coolant=on)\n",
        super::ruled::CUP
    );
    let (_, bare) = planned(&text);
    let leans = |step: &Step| step.pose.axis.z < 0.9999;
    assert!(bare[1].path.steps.iter().all(leans));
    for says in [RAPID, FED] {
        let (project, made) = planned(&saying(&text, says));
        let (now, was) = (&made[1].path.steps, &bare[1].path.steps);
        let put_in = now.len() - was.len();
        assert!(put_in > 0);
        let own = |step: &Step| was.iter().any(|other| other.pose == step.pose);
        assert_eq!(now.iter().filter(|step| !own(step)).count(), put_in);
        let rises = rises(now);
        for i in (0..now.len()).filter(|&i| !own(&now[i])) {
            assert!(rises[i] < 0.0 && rises[i + 1] <= -2.0 + 1e-6, "{i}");
        }
        let found = project.check(&made, TOLERANCE).expect("checked");
        let had = Project::read(&text)
            .expect("read")
            .check(&bare, TOLERANCE)
            .expect("checked");
        assert_eq!(found[1].len(), had[1].len());
    }
}

#[test]
fn a_changed_height_or_feed_plans_the_setups_runs_again() {
    let read = |says: &str| Project::read(&case("profile_boss", says)).expect("read");
    let said = [
        "",
        RAPID,
        "feed_height=3, ",
        FED,
        "feed_height=2, fast_feed=2000, ",
    ];
    for (i, a) in said.iter().enumerate() {
        for (j, b) in said.iter().enumerate() {
            let kept = crate::kept_runs(&read(a), &read(b));
            assert_eq!(kept > 0, i == j, "{a} and {b}");
        }
    }
}

#[test]
fn a_sheet_says_how_the_tools_of_its_setup_come_down_and_lift() {
    for (says, lines) in [
        ("", vec![]),
        (RAPID, vec!["\nfeed height  2 above material\n"]),
        (
            FED,
            vec![
                "\nfeed height  2 above material\n",
                "\nfast feed    3000 a minute\n",
            ],
        ),
    ] {
        let (project, planned) = planned(&case("profile_boss", says));
        let machine = mill();
        let programs = project.programs(&machine, &planned).expect("written");
        let report = project
            .report(&planned, Checks::ALL, TOLERANCE)
            .expect("report");
        let sheets = project
            .sheets(&machine, &programs, &report)
            .expect("sheets");
        let text = sheets[0].text();
        for line in ["feed height", "fast feed"] {
            let there = lines.iter().any(|said| said.contains(line));
            assert_eq!(text.contains(&format!("\n{line}")), there, "{text}");
        }
        for line in lines {
            assert!(text.contains(line), "{text}");
        }
    }
}

#[test]
fn the_program_says_each_way_down_and_lift_in_the_style_the_setup_says() {
    // Each line says its word, so each move's can be read off it.
    let moves = |says: &str| -> Vec<String> {
        let says = format!("restate=line, {says}");
        let (project, planned) = planned(&case("profile_boss", &says));
        let programs = project.programs(&mill(), &planned).expect("written");
        let lines = programs[0].text.lines();
        lines
            .filter(|line| line.starts_with("G00 X") || line.starts_with("G01 X"))
            .map(str::to_string)
            .collect()
    };
    let (bare, rapid, fed) = (moves(""), moves(RAPID), moves(FED));
    // Over the start twice, across and then down to the height travelled
    // at, down onto the pass and along it, and the last lift.
    let begins = |lines: &[String]| -> Vec<&'static str> {
        let word = |line: &String| {
            if line.starts_with("G00") {
                "G00"
            } else {
                "G01"
            }
        };
        lines[1..4].iter().chain(lines.last()).map(word).collect()
    };
    assert_eq!(begins(&bare), ["G00", "G01", "G01", "G00"]);
    assert_eq!(begins(&rapid), ["G00", "G00", "G01", "G00"]);
    assert_eq!(begins(&fed), ["G00", "G01", "G01", "G01"]);
    assert!(
        fed[2].ends_with("F3000.0") || fed[2].contains("F3000"),
        "{}",
        fed[2]
    );
    // The pose put in is the same in both.
    let place = |line: &str| {
        let words = line.split(' ').filter(|w| w.starts_with(['X', 'Y', 'Z']));
        words.map(str::to_string).collect::<Vec<_>>()
    };
    assert_eq!(place(&rapid[2]), place(&fed[2]));
}
