//! How long a setup's program takes.

use super::setups::FLIPPED;
use super::*;
use bedev_path::{Motion, Step};

/// The mill with a rate for each slide and a time for a tool change.
fn timed_mill() -> Machine {
    let mut mill = mill();
    let rate = |word: &str, rate: f64| (word.to_string(), rate);
    mill.words.rapid_rates = vec![rate("X", 30000.0), rate("Y", 30000.0), rate("Z", 20000.0)];
    mill.words.tool_change_time = Some(6.0);
    mill
}

fn programs(text: &str, machine: &Machine) -> (Vec<Planned>, Vec<Program>) {
    let project = Project::read(text).expect("read");
    let planned = project.plan().expect("planned");
    let programs = project.programs(machine, &planned).expect("written");
    (planned, programs)
}

/// The minutes a path's cuts take: each its length at its feed.
fn cutting(path: &Path) -> f64 {
    let cut = |pair: &[Step]| match pair[1].motion {
        Motion::Cut { feed, .. } => (pair[1].pose.tip - pair[0].pose.tip).length() / feed,
        Motion::Reposition => 0.0,
    };
    path.steps.windows(2).map(cut).sum()
}

#[test]
fn each_setups_program_says_how_long_each_of_its_runs_takes() {
    let (planned, written) = programs(FLIPPED, &timed_mill());
    assert_eq!(written.len(), 2);
    for program in &written {
        assert_eq!(program.times.len(), program.runs.len());
        for (run, time) in program.runs.clone().zip(&program.times) {
            // A run cuts as long in its setup as its path does in the
            // part's frame.
            let path = cutting(&planned[run].path);
            assert!(path > 0.0);
            assert!((time.cutting - path).abs() < 1e-9 * path, "run {run}");
            assert!(time.repositioning.expect("rated") > 0.0);
        }
        // Each program is a whole one and changes to its first tool,
        // though the setup before it cut with the same.
        assert_eq!(program.times[0].tool_change, ToolChange::Changed(Some(0.1)));
        let whole = program.time();
        let known: f64 = program.times.iter().map(PathTime::known).sum();
        assert!((whole.known() - known).abs() < 1e-12);
        assert_eq!(whole.tool_changes, 1);
    }
}

#[test]
fn a_machine_that_states_no_rates_gives_a_setups_cutting_time_alone() {
    let (_, timed) = programs(FLIPPED, &timed_mill());
    let (_, plain) = programs(FLIPPED, &mill());
    for (timed, plain) in timed.iter().zip(&plain) {
        // The program is the same, and so is how long it cuts.
        assert_eq!(timed.text, plain.text);
        let (timed, plain) = (timed.time(), plain.time());
        assert_eq!(plain.cutting, timed.cutting);
        assert_eq!(plain.repositioning, None);
        assert_eq!(plain.tool_changing, None);
        assert_eq!(plain.known(), plain.cutting);
        assert!(timed.known() > timed.cutting + 0.1);
    }
}

#[test]
fn runs_fed_twice_as_fast_cut_in_half_the_time() {
    let fast = FLIPPED
        .replace("feed=800", "feed=1600")
        .replace("plunge=300", "plunge=600");
    let (_, slow) = programs(FLIPPED, &timed_mill());
    let (_, fast) = programs(&fast, &timed_mill());
    for (slow, fast) in slow.iter().zip(&fast) {
        let (slow, fast) = (slow.time(), fast.time());
        assert!((slow.cutting - 2.0 * fast.cutting).abs() < 1e-9 * slow.cutting);
        // The moves that do not cut take what they took.
        assert_eq!(slow.repositioning, fast.repositioning);
    }
}

/// The names of the cases' files, in order.
fn names() -> Vec<String> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("the cases")
        .map(|entry| entry.expect("a case").file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".part"))
        .collect();
    names.sort();
    assert!(names.len() >= 5);
    names
}

/// A case's project, its runs' paths and the machine it names, and
/// that machine again with a rate for each joint and a time for a tool
/// change where its file states none.
fn case(name: &str) -> (Project, Vec<Planned>, Vec<Machine>) {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../bedev-oracle/cases");
    let read = |name: &str| std::fs::read_to_string(format!("{dir}/{name}")).expect("a case");
    let project = Project::read(&read(name)).expect("read");
    let planned = project.plan().expect("planned");
    let file = project.machine.clone().expect("a case names its machine");
    let stated = machine(&read(&file)).expect("a machine");
    let mut machines = vec![stated.clone()];
    if stated.words.rapid_rates.is_empty() {
        let mut rated = stated;
        let words = rated.joints.iter().map(|j| j.word().to_string());
        rated.words.rapid_rates = words.map(|word| (word, 9000.0)).collect();
        rated.words.tool_change_time = Some(6.0);
        machines.push(rated);
    }
    (project, planned, machines)
}

/// What a program says of its runs and of their steps.
struct Said<'a> {
    text: &'a str,
    lines: &'a [Lines],
    times: &'a [PathTime],
    step_times: &'a [StepTimes],
    joints: &'a [StepJoints],
}

/// Holds what a program says of each step of each run against the
/// run's time and the program's own lines, and counts the numbers of
/// its lines that were held.
fn held(name: &str, machine: &Machine, paths: &[&Path], said: &Said) -> usize {
    let words = &machine.words;
    let mut moving = vec![&words.rapid, &words.feed];
    if let Some(arcs) = &words.arcs {
        moving.extend([&arcs.clockwise, &arcs.counter]);
    }
    let text: Vec<&str> = said.text.lines().collect();
    assert_eq!(said.times.len(), paths.len(), "{name}");
    assert_eq!(said.step_times.len(), paths.len(), "{name}");
    assert_eq!(said.joints.len(), paths.len(), "{name}");
    let mut numbers = 0;
    for (run, path) in paths.iter().enumerate() {
        // A run's time is the sums of its steps', to the last bit.
        let (time, steps) = (&said.times[run], &said.step_times[run]);
        assert_eq!(steps.steps.len(), path.steps.len(), "{name} run {run}");
        assert_eq!(steps.cutting(), time.cutting, "{name} run {run}");
        let rapid = time.repositioning;
        assert_eq!(steps.repositioning(), rapid, "{name} run {run}");
        assert_eq!(steps.rated, rapid.is_some(), "{name} run {run}");
        for (step, timed) in steps.steps.iter().enumerate() {
            // What no rate times is not known, and is not nothing.
            let known = match timed.moved {
                Moved::Reposition(minutes) => minutes.is_some() == steps.rated,
                Moved::First => step == 0,
                Moved::Cut(_) | Moved::RepositionFed(_) => step > 0,
            };
            assert!(known, "{name} run {run} step {step}");
            let cuts = matches!(path.steps[step].motion, Motion::Cut { .. });
            assert_eq!(timed.moved.cuts(), cuts, "{name} run {run} step {step}");
        }
        // Each step's joints are the numbers the line it ends holds.
        let (joints, lines) = (&said.joints[run], &said.lines[run]);
        assert_eq!(joints.steps(), path.steps.len(), "{name} run {run}");
        for step in 0..joints.steps() {
            let at = lines.line_of(step).expect("a line");
            let mut line = text[at - 1].split_whitespace();
            let first = line.next().expect("a word");
            if lines.step_at(at) != Some(step) || !moving.iter().any(|word| *word == first) {
                continue;
            }
            for word in line {
                let joint = joints.at(step).find(|joint| {
                    let number = word.strip_prefix(joint.word);
                    number.is_some_and(|number| number.parse::<f64>().is_ok())
                });
                if let Some(joint) = joint {
                    assert_eq!(joint.to_string(), word, "{name} run {run} step {step}");
                    numbers += 1;
                }
            }
        }
    }
    numbers
}

/// Holds every program of a case, on each of its machines, as [`held`]
/// does.
fn case_held(name: &str) {
    let (project, planned, machines) = case(name);
    for machine in &machines {
        let programs = project.programs(machine, &planned).expect("written");
        for program in &programs {
            let paths: Vec<Path> = program
                .runs
                .clone()
                .map(|run| {
                    let path = &planned[run].path;
                    let setup = &project.setups[project.runs[run].setup];
                    setup.path_on_machine(path).unwrap_or_else(|| path.clone())
                })
                .collect();
            let paths: Vec<&Path> = paths.iter().collect();
            let said = Said {
                text: &program.text,
                lines: &program.lines,
                times: &program.times,
                step_times: &program.step_times,
                joints: &program.joints,
            };
            assert!(held(name, machine, &paths, &said) > 0, "{name}");
        }
        // The program of the whole part says the same of itself, and a
        // project of one setup has the one program.
        if programs.len() > 1 && machine.words.setup_change.is_empty() {
            continue;
        }
        let whole = project.program_whole(machine, &planned).expect("written");
        let lines = project.program_lines(machine, &planned).expect("written");
        assert_eq!((&whole.text, &whole.lines), (&lines.0, &lines.1), "{name}");
        let paths: Vec<Path> = project
            .runs
            .iter()
            .zip(&planned)
            .map(|(run, cut)| {
                let setup = &project.setups[run.setup];
                let seen = setup.path_on_machine(&cut.path);
                seen.unwrap_or_else(|| cut.path.clone())
            })
            .collect();
        let paths: Vec<&Path> = paths.iter().collect();
        let said = Said {
            text: &whole.text,
            lines: &whole.lines,
            times: &whole.times,
            step_times: &whole.step_times,
            joints: &whole.joints,
        };
        assert!(held(name, machine, &paths, &said) > 0, "{name}");
        if let [one] = &programs[..] {
            assert_eq!(whole.text, one.text, "{name}");
            assert_eq!(whole.times, one.times, "{name}");
            assert_eq!(whole.step_times, one.step_times, "{name}");
            assert_eq!(whole.joints, one.joints, "{name}");
            assert_eq!(whole.time(), one.time(), "{name}");
        }
    }
}

/// Cases that are quick to plan: three slides, a part turned and held
/// there, a part turned as it is cut, arcs, cycles, inches, wear
/// compensation and two setups.
const QUICK: [&str; 8] = [
    "pocket_boss.part",
    "tilted_face.part",
    "tilted_drill.part",
    "profile_boss_arcs.part",
    "drilled_plate.part",
    "pocket_levels_inch.part",
    "profile_wear.part",
    "side_slot_setups.part",
];

#[test]
fn a_cases_steps_take_what_its_runs_do_and_stand_where_its_lines_say() {
    let names = names();
    for name in QUICK {
        assert!(names.iter().any(|case| case == name), "{name}");
        case_held(name);
    }
}

#[test]
#[ignore = "slow"]
fn every_cases_steps_take_what_its_runs_do_and_stand_where_its_lines_say() {
    for name in names() {
        case_held(&name);
    }
}

#[test]
fn a_time_is_said_as_the_terminal_says_it() {
    let (_, timed) = programs(FLIPPED, &timed_mill());
    let (_, plain) = programs(FLIPPED, &mill());
    let said = timed[0].time().to_string();
    let parts: Vec<&str> = said.split(": cutting ").collect();
    assert_eq!(parts.len(), 2, "{said}");
    assert!(parts[1].contains(", rapid 0:"), "{said}");
    assert!(parts[1].contains(", 1 tool change 0:06.0; "), "{said}");
    assert!(
        said.ends_with(" moves from where the machine's own lines leave the tool not timed"),
        "{said}"
    );
    let said = plain[0].time().to_string();
    assert!(said.contains(", cutting only: cutting "), "{said}");
    assert!(
        said.contains(", rapid not known, 1 tool change not known; "),
        "{said}"
    );
    // A run says its own moves, and then the tool change before it.
    let run = timed[0].times[0];
    let known = clock(run.cutting + run.repositioning.expect("rated"));
    let said = run.to_string();
    assert!(
        said.starts_with(&format!("{known}: cutting {}, rapid ", clock(run.cutting))),
        "{said}"
    );
    assert!(said.ends_with(", tool change 0:06.0"), "{said}");
    let run = plain[0].times[0];
    let said = format!(
        "{}, cutting only, tool change not timed",
        clock(run.cutting)
    );
    assert_eq!(run.to_string(), said);
    assert_eq!(clock(61.26), "61:15.6");
}
