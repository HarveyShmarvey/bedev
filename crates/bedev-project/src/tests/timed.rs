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
