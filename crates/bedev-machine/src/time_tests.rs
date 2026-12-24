//! How long a program takes, from the rates its machine states.

use bedev_path::{Contact, Motion, Path, SetupId, Step, ToolId};

use crate::tests::{tilting, upright, SITS};
use crate::Restate;
use crate::{
    emit_reached_in, read, Machine, MachineError, PathTime, Run, Time, ToolChange, Turning, Unit,
    Writes,
};

/// A machine with these rates for its joints, in their order.
fn rated(mut machine: Machine, rates: &[f64]) -> Machine {
    let words = machine.joints.iter().map(|j| j.word().to_string());
    machine.words.rapid_rates = words.zip(rates.iter().copied()).collect();
    machine
}

/// The tilting mill, given cuts while its table turns.
fn turning() -> Machine {
    let mut machine = tilting();
    machine.words.turning = Some(Turning {
        inverse_time: "G93".to_string(),
        per_minute: "G94".to_string(),
        within: 0.005,
        rates: vec![("A".to_string(), 3600.0)],
    });
    machine
}

/// A path through these joint values, each cut at its feed or not cut.
fn path(machine: &Machine, tool: u32, steps: &[(&[f64], Option<f64>)]) -> Path {
    let step = |(values, feed): &(&[f64], Option<f64>)| Step {
        pose: machine.pose(values, SITS),
        motion: match feed {
            None => Motion::Reposition,
            Some(feed) => Motion::Cut {
                contact: Contact::Face,
                feed: *feed,
            },
        },
    };
    Path {
        setup: SetupId(0),
        tool: ToolId(tool),
        steps: steps.iter().map(step).collect(),
    }
}

/// Down, two cuts of 3 and 70 at these feeds, up 5.5 and across 40.
fn slot(machine: &Machine, tool: u32, feeds: [f64; 2]) -> Path {
    let turn = &[0.0][..machine.joints.len() - 3];
    let at = |x: f64, z: f64| [&[x, 1.0, z], turn].concat();
    let steps = [
        (at(-5.0, 5.0), None),
        (at(-5.0, 2.0), Some(feeds[0])),
        (at(65.0, 2.0), Some(feeds[1])),
        (at(65.0, 7.5), None),
        (at(25.0, 7.5), None),
    ];
    let steps: Vec<(&[f64], Option<f64>)> = steps.iter().map(|(v, f)| (&v[..], *f)).collect();
    path(machine, tool, &steps)
}

fn run(path: &Path) -> Run<'_> {
    Run {
        path,
        speed: 3000.0,
        coolant: false,
        offset: 0,
        origin: SITS,
        cutting: Some(0.0),
        gauge: None,
        restate: Restate::Line,
        dwells: &[],
        pitch: None,
        wear: &[],
    }
}

fn times(machine: &Machine, paths: &[&Path]) -> Vec<PathTime> {
    let runs: Vec<Run> = paths.iter().map(|path| run(path)).collect();
    let emitted = emit_reached_in(machine, &runs, Unit::Mm).expect("written");
    emitted.times
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1.0)
}

#[test]
fn a_cut_takes_its_length_at_its_feed_and_half_as_long_at_twice_the_feed() {
    let machine = upright();
    let of = |feeds: [f64; 2]| times(&machine, &[&slot(&machine, 7, feeds)])[0].cutting;
    assert!(close(of([300.0, 700.0]), 3.0 / 300.0 + 70.0 / 700.0));
    // Twice the feed of one move takes half that move's time and leaves
    // the other's.
    assert!(close(of([600.0, 700.0]), 3.0 / 600.0 + 70.0 / 700.0));
    assert!(close(of([300.0, 1400.0]), 3.0 / 300.0 + 70.0 / 1400.0));
    assert!(close(of([600.0, 1400.0]) * 2.0, of([300.0, 700.0])));
}

#[test]
fn a_machine_that_states_no_rates_leaves_all_but_the_cutting_not_known() {
    let machine = upright();
    let path = slot(&machine, 7, [300.0, 700.0]);
    let times = times(&machine, &[&path, &path]);
    for time in &times {
        assert_eq!(time.repositioning, None);
        assert_eq!(time.known(), time.cutting);
    }
    assert_eq!(times[0].tool_change, ToolChange::Changed(None));
    let whole = Time::of(&times);
    assert_eq!(whole.repositioning, None);
    assert_eq!(whole.tool_changing, None);
    assert_eq!(whole.known(), whole.cutting);
    assert!(close(whole.cutting, 2.0 * (3.0 / 300.0 + 70.0 / 700.0)));
}

#[test]
fn a_move_that_does_not_cut_takes_as_long_as_its_slowest_joint_at_its_rate() {
    let path = slot(&upright(), 7, [300.0, 700.0]);
    let of = |rates: [f64; 3]| {
        let machine = rated(upright(), &rates);
        times(&machine, &[&path])[0].repositioning.expect("rated")
    };
    // Up 5.5 along Z, then across 40 along X.
    assert!(close(
        of([20000.0, 20000.0, 11000.0]),
        5.5 / 11000.0 + 40.0 / 20000.0
    ));
    assert!(close(
        of([40000.0, 20000.0, 22000.0]) * 2.0,
        of([20000.0, 20000.0, 11000.0])
    ));
    // The rate of a joint that does not move changes nothing.
    assert_eq!(of([20000.0, 1.0, 11000.0]), of([20000.0, 20000.0, 11000.0]));
    // A move of two joints takes the longer of their times.
    let machine = rated(upright(), &[1000.0, 1000.0, 100.0]);
    let both = path_of_one_move(&machine, [30.0, 0.0, 4.0]);
    let took = times(&machine, &[&both])[0].repositioning.expect("rated");
    assert!(close(took, 4.0 / 100.0));
}

/// A path that comes down and then does not cut for one move of these
/// lengths along the slides.
fn path_of_one_move(machine: &Machine, by: [f64; 3]) -> Path {
    path(
        machine,
        7,
        &[
            (&[0.0, 0.0, 5.0], None),
            (&[0.0, 0.0, 0.0], Some(100.0)),
            (&[by[0], by[1], by[2]], None),
        ],
    )
}

#[test]
fn the_rates_change_no_byte_of_the_program() {
    let path = slot(&turning(), 7, [300.0, 700.0]);
    let text = |machine: &Machine| {
        emit_reached_in(machine, &[run(&path), run(&path)], Unit::Mm)
            .expect("written")
            .text
    };
    let mut timed = rated(turning(), &[20000.0, 20000.0, 11000.0, 9000.0]);
    timed.words.tool_change_time = Some(6.0);
    assert_eq!(text(&timed), text(&turning()));
}

#[test]
fn a_tool_change_is_counted_where_the_tool_is_another_and_for_the_first_path() {
    let mut machine = upright();
    machine.words.tool_change_time = Some(6.0);
    let feeds = [300.0, 700.0];
    let (seven, eight) = (slot(&machine, 7, feeds), slot(&machine, 8, feeds));
    let times = times(&machine, &[&seven, &seven, &eight, &seven]);
    let changes: Vec<ToolChange> = times.iter().map(|t| t.tool_change).collect();
    let changed = ToolChange::Changed(Some(0.1));
    assert_eq!(changes, [changed, ToolChange::Kept, changed, changed]);
    let whole = Time::of(&times);
    assert_eq!(whole.tool_changes, 3);
    assert!(close(whole.tool_changing.expect("stated"), 0.3));
    // The moves that do not cut are still not known, and what is known
    // is the cutting and the tool changes.
    assert_eq!(whole.repositioning, None);
    assert!(close(whole.known(), whole.cutting + 0.3));
    assert!(close(times[0].known(), times[0].cutting + 0.1));
    assert_eq!(times[1].known(), times[1].cutting);
}

#[test]
fn a_tool_change_left_out_of_the_program_is_not_counted() {
    let mut machine = upright();
    machine.words.tool_change_time = Some(6.0);
    let feeds = [300.0, 700.0];
    let (seven, eight) = (slot(&machine, 7, feeds), slot(&machine, 8, feeds));
    let once = |path| Run {
        restate: Restate::Never,
        ..run(path)
    };
    let runs = [once(&seven), once(&seven), once(&eight), once(&eight)];
    let emitted = emit_reached_in(&machine, &runs, Unit::Mm).expect("written");
    let whole = Time::of(&emitted.times);
    // As many as the program has lines that change the tool.
    assert_eq!(emitted.text.matches("M06 T").count(), 2);
    assert_eq!(whole.tool_changes, 2);
    // Said again for each path, the same tool is still not changed.
    let again = times(&machine, &[&seven, &seven, &eight, &eight]);
    assert_eq!(again, emitted.times);
}

#[test]
fn a_program_takes_the_sum_of_what_its_paths_take() {
    let mut machine = rated(turning(), &[20000.0, 20000.0, 11000.0, 9000.0]);
    machine.words.tool_change_time = Some(4.5);
    let feeds = [300.0, 700.0];
    let (seven, eight) = (slot(&machine, 7, feeds), slot(&machine, 8, feeds));
    let times = times(&machine, &[&seven, &eight, &eight]);
    let whole = Time::of(&times);
    let sum = |of: &dyn Fn(&PathTime) -> f64| times.iter().map(of).sum::<f64>();
    assert!(close(whole.cutting, sum(&|t| t.cutting)));
    assert!(close(
        whole.repositioning.expect("rated"),
        sum(&|t| t.repositioning.expect("rated"))
    ));
    assert!(close(
        whole.tool_changing.expect("stated"),
        2.0 * 4.5 / 60.0
    ));
    assert_eq!(
        whole.untimed,
        times.iter().map(|t| t.untimed).sum::<usize>()
    );
    assert!(close(whole.known(), sum(&|t| t.known())));
    let parts = whole.cutting + whole.repositioning.unwrap_or(0.0) + 0.15;
    assert!(close(whole.known(), parts));
}

#[test]
fn the_moves_to_a_first_pose_are_counted_and_not_timed() {
    // On three slides: across, and down to the first pose.
    let flat = rated(upright(), &[20000.0, 20000.0, 11000.0]);
    let cut = slot(&flat, 7, [300.0, 700.0]);
    let times_flat = times(&flat, &[&cut, &cut]);
    assert_eq!(times_flat[0].untimed, 2);
    assert_eq!(times_flat[1].untimed, 2);
    assert_eq!(times_flat[0].repositioning, times_flat[1].repositioning);
    // With a table that turns, the first turn of a program starts where
    // nothing says, and each after it where the path before left the
    // table.
    let machine = rated(turning(), &[20000.0, 20000.0, 11000.0, 9000.0]);
    let level = slot(&machine, 7, [300.0, 700.0]);
    let quarter = path(
        &machine,
        7,
        &[
            (&[0.0, 1.0, 5.0, 90.0], None),
            (&[0.0, 1.0, 0.0, 90.0], Some(100.0)),
        ],
    );
    let both = times(&machine, &[&level, &quarter, &level]);
    assert_eq!(both[0].untimed, 3);
    assert_eq!(both[1].untimed, 2);
    assert!(close(both[1].repositioning.expect("rated"), 90.0 / 9000.0));
    let within = both[0].repositioning.expect("rated");
    assert!(close(
        both[2].repositioning.expect("rated"),
        within + 90.0 / 9000.0
    ));
}

#[test]
fn the_turn_that_ends_a_program_is_its_last_paths() {
    let mut machine = rated(turning(), &[20000.0, 20000.0, 11000.0, 9000.0]);
    let quarter = path(
        &machine,
        7,
        &[
            (&[0.0, 1.0, 5.0, 90.0], None),
            (&[0.0, 1.0, 0.0, 90.0], Some(100.0)),
        ],
    );
    let plain = times(&machine, &[&quarter, &quarter]);
    machine.words.end_at = vec![("A".to_string(), -30.0)];
    let ended = times(&machine, &[&quarter, &quarter]);
    assert_eq!(ended[0], plain[0]);
    let (was, is) = (plain[1].repositioning, ended[1].repositioning);
    assert!(close(
        is.expect("rated"),
        was.expect("rated") + 120.0 / 9000.0
    ));
}

/// How long the moves of a program read back take after each path's
/// first pose, cutting and not: each line's length at its feed, the
/// inverse of a feed in inverse time, and the slowest joint at its rate.
fn read_back(machine: &Machine, text: &str, rates: &[f64]) -> Vec<(f64, f64)> {
    let sections = read(machine, text).expect("read");
    let took = |section: &crate::Section| {
        let (mut fed, mut rapid) = (0.0, 0.0);
        for pair in section.moves.windows(2) {
            let (from, to) = (&pair[0].values, &pair[1].values);
            let far = (machine.pose(to, SITS).tip - machine.pose(from, SITS).tip).length();
            let slowest = (0..rates.len())
                .map(|j| (to[j] - from[j]).abs() / rates[j])
                .fold(0.0, f64::max);
            match pair[1].feed {
                Some(feed) if pair[1].inverse => fed += 1.0 / feed,
                Some(feed) => fed += far / feed,
                None => rapid += slowest,
            }
        }
        (fed, rapid)
    };
    sections.iter().map(took).collect()
}

#[test]
fn the_time_is_that_of_the_lines_the_program_is_written_with() {
    let rates = [20000.0, 20000.0, 11000.0, 9000.0];
    let machine = rated(turning(), &rates);
    // A cut that turns the table, a move that does not cut and turns it
    // back, and moves that hold it.
    let leaning = path(
        &machine,
        7,
        &[
            (&[-5.0, 1.0, 5.0, 10.0], None),
            (&[-5.0, 1.0, -0.5, 10.0], Some(300.0)),
            (&[40.0, 1.0, -0.5, 25.0], Some(800.0)),
            (&[40.0, 1.0, 6.0, 25.0], None),
            (&[10.0, 4.0, 6.0, 10.0], None),
            (&[10.0, 4.0, -0.5, 10.0], Some(300.0)),
            (&[10.0, 4.0, 6.0, 10.0], None),
        ],
    );
    let runs = [run(&leaning), run(&leaning)];
    let emitted = emit_reached_in(&machine, &runs, Unit::Mm).expect("written");
    assert!(emitted.text.contains("G93\n"), "{}", emitted.text);
    let read = read_back(&machine, &emitted.text, &rates);
    assert_eq!(read.len(), 2);
    for (path, (time, (fed, rapid))) in emitted.times.iter().zip(read).enumerate() {
        // The second path's turn before it is the one move outside its
        // lines that is timed, and it turns the table nowhere.
        let moves = time.repositioning.expect("rated");
        let whole = time.cutting + moves;
        assert!((whole - (fed + rapid)).abs() < 1e-3 * whole, "path {path}");
        // The move that turns the table back is fed, and is not cutting.
        assert!(moves > rapid + 1e-6, "path {path}");
    }
}

#[test]
fn a_program_in_inches_takes_as_long_as_the_same_in_millimetres() {
    let rates = [20000.0, 20000.0, 11000.0, 9000.0];
    let mut machine = rated(turning(), &rates);
    machine.words.tool_change_time = Some(6.0);
    let unit = |unit: Unit, word: &str, decimals: usize| Writes {
        unit,
        word: word.to_string(),
        decimals,
        speed_decimals: None,
        feed_decimals: None,
    };
    machine.words.writes = vec![unit(Unit::Mm, "G21", 3), unit(Unit::Inch, "G20", 4)];
    machine.words.start[1] = "{units}".to_string();
    let leaning = path(
        &machine,
        7,
        &[
            (&[-5.0, 1.0, 5.0, 10.0], None),
            (&[-5.0, 1.0, -0.5, 10.0], Some(300.0)),
            (&[40.0, 1.0, -0.5, 25.0], Some(800.0)),
            (&[40.0, 1.0, 6.0, 25.0], None),
            (&[10.0, 4.0, 6.0, 10.0], None),
        ],
    );
    let of = |unit: Unit| {
        let emitted = emit_reached_in(&machine, &[run(&leaning)], unit).expect("written");
        Time::of(&emitted.times)
    };
    let (mm, inch) = (of(Unit::Mm), of(Unit::Inch));
    assert!((mm.cutting - inch.cutting).abs() < 1e-9 * mm.cutting);
    let (a, b) = (
        mm.repositioning.expect("rated"),
        inch.repositioning.expect("rated"),
    );
    assert!((a - b).abs() < 1e-9 * a);
    assert_eq!(mm.tool_changing, inch.tool_changing);
}

#[test]
fn a_rate_is_stated_for_every_joint_once_and_above_nothing_or_for_none() {
    let with = |rates: &[(&str, f64)]| {
        let mut machine = tilting();
        machine.words.rapid_rates = rates.iter().map(|(w, r)| (w.to_string(), *r)).collect();
        machine.check()
    };
    let refused = |word: &str| Err(MachineError::RapidRate(word.to_string()));
    let all = [
        ("X", 20000.0),
        ("Y", 20000.0),
        ("Z", 11000.0),
        ("A", 9000.0),
    ];
    assert_eq!(with(&[]), Ok(()));
    assert_eq!(with(&all), Ok(()));
    assert_eq!(with(&all[..3]), refused("A"));
    assert_eq!(with(&all[1..]), refused("X"));
    assert_eq!(
        with(&[all[0], all[1], all[2], all[3], ("B", 100.0)]),
        refused("B")
    );
    assert_eq!(
        with(&[all[0], all[1], all[2], all[3], all[0]]),
        refused("X")
    );
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(with(&[all[0], all[1], ("Z", bad), all[3]]), refused("Z"));
    }
    let timed = |seconds: f64| {
        let mut machine = upright();
        machine.words.tool_change_time = Some(seconds);
        machine.check()
    };
    assert_eq!(timed(0.0), Ok(()));
    assert_eq!(timed(6.5), Ok(()));
    for bad in [-1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(timed(bad), Err(MachineError::ToolChangeTime));
    }
}

#[test]
fn a_time_says_its_three_pieces_and_their_join_is_the_whole_sentence() {
    let minutes = [None, Some(1.25)];
    for repositioning in minutes {
        for tool_changing in minutes {
            for count in [0, 1, 2] {
                let time = Time {
                    cutting: 4.0,
                    repositioning,
                    tool_changes: count,
                    tool_changing,
                    untimed: count,
                };
                let joined = format!(
                    "{}: {}; {}",
                    time.whole_said(),
                    time.parts_said(),
                    time.untimed_said()
                );
                assert_eq!(joined, time.to_string());
            }
        }
    }
    let time = Time {
        cutting: 4.0,
        repositioning: None,
        tool_changes: 1,
        tool_changing: Some(0.5),
        untimed: 1,
    };
    assert_eq!(time.whole_said(), "4:30.0, less rapid");
    assert_eq!(
        time.parts_said(),
        "cutting 4:00.0, rapid not known, 1 tool change 0:30.0"
    );
    assert_eq!(
        time.untimed_said(),
        "1 move from where the machine's own lines leave the tool not timed"
    );
}

/// The same machine with these accelerations for its first joints, in
/// their order.
fn gaining(mut machine: Machine, gains: &[f64]) -> Machine {
    let words = machine.joints.iter().map(|j| j.word().to_string());
    machine.words.rapid_accelerations = words.zip(gains.iter().copied()).collect();
    machine
}

#[test]
fn a_joint_that_states_its_acceleration_goes_from_rest_to_rest() {
    let path = slot(&upright(), 7, [300.0, 700.0]);
    let rates = [20000.0, 20000.0, 11000.0];
    let of = |gains: &[f64]| {
        let machine = gaining(rated(upright(), &rates), gains);
        times(&machine, &[&path])[0].repositioning.expect("rated")
    };
    // Up 5.5 along Z, then across 40 along X. At 2000 a second squared X
    // comes to its rate in 27.8 and Z in 8.4, so neither move does: each
    // gains speed for half its way and loses it for the rest.
    let short = |far: f64| 2.0 * (far / (2000.0 * 3600.0)).sqrt();
    assert!(close(
        of(&[2000.0, 2000.0, 2000.0]),
        short(5.5) + short(40.0)
    ));
    // At 20000 X comes to its rate in 2.8, and takes one ramp more than
    // its way at the rate; Z, in 0.84, as much more than its own.
    let long = |far: f64, rate: f64| far / rate + rate / (20000.0 * 3600.0);
    assert!(close(
        of(&[20000.0, 20000.0, 20000.0]),
        long(5.5, 11000.0) + long(40.0, 20000.0)
    ));
    // A joint with none stated is at its rate from end to end, and with
    // none stated at all every time is what it was to the last bit.
    assert!(close(of(&[2000.0, 2000.0]), 5.5 / 11000.0 + short(40.0)));
    assert_eq!(of(&[]), 5.5 / 11000.0 + 40.0 / 20000.0);
    // The acceleration of a joint that does not move changes nothing.
    assert_eq!(of(&[2000.0, 1.0, 2000.0]), of(&[2000.0, 2000.0, 2000.0]));
    // It never makes a move quicker.
    assert!(of(&[2000.0, 2000.0, 2000.0]) > of(&[20000.0, 20000.0, 20000.0]));
    assert!(of(&[20000.0, 20000.0, 20000.0]) > of(&[]));
    // A move of two joints takes the longer of their times: X goes 30
    // at a rate it comes to at once, and Z 4 that it never comes to.
    let machine = gaining(
        rated(upright(), &[1000.0, 1000.0, 1000.0]),
        &[1e9, 1e9, 1.0],
    );
    let both = path_of_one_move(&machine, [30.0, 0.0, 4.0]);
    let took = times(&machine, &[&both])[0].repositioning.expect("rated");
    assert!(close(took, 2.0 * (4.0f64 / 3600.0).sqrt()));
}

#[test]
fn the_turns_before_and_after_a_path_gain_and_lose_speed_too() {
    let rates = [20000.0, 20000.0, 11000.0, 9000.0];
    let turned = |machine: &Machine| {
        let at = |a: f64| -> Path {
            path(
                machine,
                7,
                &[
                    (&[0.0, 1.0, 5.0, a], None),
                    (&[0.0, 1.0, 0.0, a], Some(100.0)),
                ],
            )
        };
        let (first, second) = (at(0.0), at(90.0));
        times(machine, &[&first, &second])[1]
            .repositioning
            .expect("rated")
    };
    let mut plain = rated(tilting(), &rates);
    plain.words.end_at = vec![("A".to_string(), 0.0)];
    assert!(close(turned(&plain), 2.0 * 90.0 / 9000.0));
    // At 100 degrees a second squared A comes to its rate in 225
    // degrees, so a quarter turn never does, there or back.
    let mut slow = plain.clone();
    slow.words.rapid_accelerations = vec![("A".to_string(), 100.0)];
    assert!(close(
        turned(&slow),
        2.0 * 2.0 * (90.0f64 / (100.0 * 3600.0)).sqrt()
    ));
}

#[test]
fn accelerations_change_no_byte_of_the_program_and_no_cutting_time() {
    let rates = [20000.0, 20000.0, 11000.0, 9000.0];
    let plain = rated(turning(), &rates);
    let gains = gaining(plain.clone(), &[2000.0, 2000.0, 2000.0, 100.0]);
    let path = slot(&plain, 7, [300.0, 700.0]);
    let of = |machine: &Machine| {
        emit_reached_in(machine, &[run(&path), run(&path)], Unit::Mm).expect("written")
    };
    let (a, b) = (of(&plain), of(&gains));
    assert_eq!(a.text, b.text);
    for (a, b) in a.times.iter().zip(&b.times) {
        assert_eq!(a.cutting, b.cutting);
        assert!(b.repositioning > a.repositioning);
    }
}

#[test]
fn a_program_in_inches_takes_as_long_with_accelerations_as_in_millimetres() {
    let rates = [20000.0, 20000.0, 11000.0, 9000.0];
    let mut machine = gaining(rated(tilting(), &rates), &[2000.0, 2000.0, 2000.0, 100.0]);
    let unit = |unit: Unit, word: &str, decimals: usize| Writes {
        unit,
        word: word.to_string(),
        decimals,
        speed_decimals: None,
        feed_decimals: None,
    };
    machine.words.writes = vec![unit(Unit::Mm, "G21", 3), unit(Unit::Inch, "G20", 4)];
    machine.words.start[1] = "{units}".to_string();
    let path = slot(&machine, 7, [300.0, 700.0]);
    let of = |unit: Unit| {
        let emitted = emit_reached_in(&machine, &[run(&path)], unit).expect("written");
        Time::of(&emitted.times).repositioning.expect("rated")
    };
    let (mm, inch) = (of(Unit::Mm), of(Unit::Inch));
    assert!((mm - inch).abs() < 1e-9 * mm, "{mm} {inch}");
    assert!(mm > 5.5 / 11000.0 + 40.0 / 20000.0);
}

#[test]
fn an_acceleration_is_stated_once_for_a_joint_above_nothing_and_with_the_rates() {
    let all = [20000.0, 20000.0, 11000.0, 9000.0];
    let with = |rates: &[f64], gains: &[(&str, f64)]| {
        let mut machine = rated(tilting(), rates);
        machine.words.rapid_accelerations =
            gains.iter().map(|(w, g)| (w.to_string(), *g)).collect();
        machine.check()
    };
    let refused = |word: &str| Err(MachineError::RapidAcceleration(word.to_string()));
    assert_eq!(with(&all, &[]), Ok(()));
    // For any of the joints, in any order.
    assert_eq!(with(&all, &[("Z", 5000.0)]), Ok(()));
    assert_eq!(with(&all, &[("A", 500.0), ("X", 5000.0)]), Ok(()));
    assert_eq!(with(&all, &[("B", 500.0)]), refused("B"));
    assert_eq!(with(&all, &[("X", 5000.0), ("X", 5000.0)]), refused("X"));
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(with(&all, &[("Y", bad)]), refused("Y"));
    }
    // Not on a machine that states no rates.
    assert_eq!(with(&[], &[("X", 5000.0)]), refused("X"));
}

#[test]
fn the_slowest_slide_is_one_no_straight_move_is_slower_than() {
    let rates = [30000.0, 24000.0, 20000.0, 9000.0];
    assert_eq!(tilting().slowest_slide(), None);
    let plain = rated(tilting(), &rates);
    let slowest = plain.slowest_slide().expect("rated");
    // A joint that turns is no slide.
    assert_eq!((slowest.rate, slowest.acceleration), (20000.0, None));
    let gains = gaining(plain.clone(), &[9000.0, 4000.0]);
    let slowest = gains.slowest_slide().expect("rated");
    assert_eq!(
        (slowest.rate, slowest.acceleration),
        (20000.0, Some(4000.0))
    );
    // A straight move of any way takes no longer than its length does
    // on that slide.
    for by in [
        [30.0f64, 0.0, 0.0],
        [3.0, -4.0, 12.0],
        [0.2, 0.1, -0.3],
        [-80.0, 60.0, 1.0],
    ] {
        let far = (by[0] * by[0] + by[1] * by[1] + by[2] * by[2]).sqrt();
        let turn = &[0.0][..gains.joints.len() - 3];
        let at = |v: [f64; 3]| [&v[..], turn].concat();
        let (from, down, to) = (at([0.0, 0.0, 5.0]), at([0.0, 0.0, 0.0]), at(by));
        let moved = path(
            &gains,
            7,
            &[(&from, None), (&down, Some(100.0)), (&to, None)],
        );
        let took = times(&gains, &[&moved])[0].repositioning.expect("rated");
        assert!(took <= slowest.minutes(far) * (1.0 + 1e-12), "{by:?}");
    }
    // Slides that do not stand square to one another give none.
    let mut skew = gains.clone();
    if let crate::Joint::Linear { direction, .. } = &mut skew.joints[1] {
        *direction = bedev_math::V3::new(0.6, 0.8, 0.0);
    }
    assert_eq!(skew.slowest_slide(), None);
}

#[test]
fn a_move_to_a_first_pose_is_timed_where_the_machine_says_where_it_starts() {
    let rates = [20000.0, 20000.0, 11000.0, 9000.0];
    for (plain, turns) in [(upright(), 0), (tilting(), 1)] {
        let plain = rated(plain, &rates);
        let mut stated = plain.clone();
        stated.words.orbit_at = vec![("Z".to_string(), 0.0)];
        let cut = slot(&plain, 7, [300.0, 700.0]);
        let long = Run {
            gauge: Some(100.0),
            ..run(&cut)
        };
        let of = |machine: &Machine, run: Run| {
            emit_reached_in(machine, &[run, run], Unit::Mm).expect("written")
        };
        let (was, is) = (of(&plain, long), of(&stated, long));
        assert_eq!(was.text, is.text);
        // The spindle's gauge line at the machine's nothing puts the tip
        // of a tool 100 long 75 under the setup's origin, and the first
        // pose is 5 above it: down is timed for both paths. Across, the
        // second path starts 30 from where the first ended, and where
        // the first starts nothing says.
        let down = 80.0 / 11000.0;
        let across = 30.0 / 20000.0;
        for (path, (took, untimed)) in [(down, 1 + turns), (down + across, 0)].iter().enumerate() {
            let (was, is) = (&was.times[path], &is.times[path]);
            assert_eq!(is.untimed, *untimed);
            assert_eq!(is.cutting, was.cutting);
            let more = is.repositioning.expect("rated") - was.repositioning.expect("rated");
            assert!(close(more, *took), "{more} {took}");
        }
        for (steps, time) in is.step_times.iter().zip(&is.times) {
            assert_eq!(steps.repositioning(), time.repositioning);
            assert_eq!(steps.cutting(), time.cutting);
        }
        assert!(close(
            is.step_times[1].to_first.expect("timed"),
            down + across
        ));
        assert_eq!(was.step_times[1].to_first, None);
        // A tool of no stated length: how far down is not known.
        let short = of(&stated, run(&cut));
        assert_eq!(short.times[0].untimed, 2 + turns);
        assert_eq!(short.times[1].untimed, 1);
        assert!(close(short.step_times[1].to_first.expect("timed"), across));
        // A slide that states how fast it gains speed starts and ends the
        // move at rest.
        let mut gains = stated.clone();
        gains.words.rapid_accelerations = vec![("Z".to_string(), 5000.0)];
        let gained = of(&gains, long).step_times[0].to_first.expect("timed");
        assert!(
            close(gained, down + 11000.0 / (5000.0 * 3600.0)),
            "{gained}"
        );
        // No rates: nothing is timed, and all of it is counted.
        let mut unrated = stated.clone();
        unrated.words.rapid_rates = Vec::new();
        let (unrated, was) = (of(&unrated, long), of(&plain, long));
        for (unrated, was) in unrated.times.iter().zip(&was.times) {
            assert_eq!(unrated.repositioning, None);
            assert_eq!(unrated.untimed, was.untimed);
        }
    }
}
