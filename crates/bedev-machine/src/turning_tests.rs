//! Paths whose tool axis turns while the tool cuts, on a table that tilts
//! the part and turns it on the tilt.

use bedev_math::{Portable, P3, V3};
use bedev_path::{Contact, Motion, Path, Pose, SetupId, Step, ToolId};

use crate::program::{check, reach, stands};
use crate::tests::upright;
use crate::Restate;
use crate::{
    emit, emit_lines_in, read, Brake, Carried, Differs, EmitError, Held, Joint, Machine,
    MachineError, Move, Run, Turning, Unit, Writes,
};

/// Where the setup's origin is: 20 above where the two lines meet.
const SITS: P3 = P3::new(0.0, 0.0, -80.0);

/// How far the tip may stray, in millimetres.
const WITHIN: f64 = 0.005;

fn turn(word: &str, axis: V3, min: f64, max: f64) -> Joint {
    Joint::Rotary {
        word: word.to_string(),
        carries: Carried::Part,
        axis,
        through: P3::new(0.0, 0.0, -100.0),
        min,
        max,
    }
}

/// The upright mill on a trunnion that tilts the part about a line along
/// X, from -90 to 120 degrees, and turns it on the tilt about a line
/// that stands up with every joint at nothing, the two lines meeting:
/// given cuts that turn in inverse time.
fn trunnion(c_min: f64, c_max: f64) -> Machine {
    let mut machine = upright();
    machine.joints.push(turn("A", V3::X, -90.0, 120.0));
    machine.joints.push(turn("C", V3::Z, c_min, c_max));
    machine.words.turning = Some(Turning {
        inverse_time: "G93".to_string(),
        per_minute: "G94".to_string(),
        within: WITHIN,
        rates: Vec::new(),
    });
    machine
}

fn free() -> Machine {
    trunnion(-3600.0, 3600.0)
}

fn cut(feed: f64) -> Motion {
    Motion::Cut {
        contact: Contact::Flank,
        feed,
    }
}

/// A path through these joint values, each with the motion that comes
/// to it: its poses are where the values put the tool.
fn through(machine: &Machine, values: &[([f64; 5], Motion)]) -> Path {
    Path {
        setup: SetupId(0),
        tool: ToolId(3),
        steps: values
            .iter()
            .map(|(v, motion)| Step {
                pose: machine.pose(v, SITS),
                motion: *motion,
            })
            .collect(),
    }
}

/// Down beside the part, a cut along it as the table turns from `c` by
/// `by` degrees in `steps` steps with the tilt going from `a` to `a_to`,
/// and up.
fn sweep(machine: &Machine, a: f64, a_to: f64, c: f64, by: f64, steps: usize) -> Path {
    let mut values = vec![([30.0, 5.0, 10.0, a, c], Motion::Reposition)];
    values.push(([30.0, 5.0, 0.0, a, c], cut(300.0)));
    for k in 1..=steps {
        let share = k as f64 / steps as f64;
        let v = [
            30.0 + 4.0 * share,
            5.0 - 2.0 * share,
            0.0,
            a + (a_to - a) * share,
            c + by * share,
        ];
        values.push((v, cut(800.0)));
    }
    let (mut last, _) = values[values.len() - 1];
    last[2] = 10.0;
    values.push((last, Motion::Reposition));
    through(machine, &values)
}

fn run(path: &Path) -> Run<'_> {
    Run {
        path,
        speed: 6000.0,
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

/// The values of the joint with this word on each line that moves the
/// tool, in the program's order.
fn written(text: &str, word: &str) -> Vec<f64> {
    text.lines()
        .filter(|l| l.starts_with("G0"))
        .filter_map(|l| {
            l.split(' ')
                .find_map(|w| w.strip_prefix(word).and_then(|v| v.parse().ok()))
        })
        .collect()
}

/// The moves of the one path a program holds.
fn moves(machine: &Machine, text: &str) -> Vec<Move> {
    read(machine, text).expect("read").remove(0).moves
}

#[test]
fn a_cut_that_turns_is_fed_in_inverse_time_and_reads_back() {
    let machine = free();
    let path = sweep(&machine, -60.0, -60.0, 10.0, 40.0, 4);
    let text = emit(&machine, &[run(&path)]).expect("written");
    let lines: Vec<&str> = text.lines().collect();
    let on = lines
        .iter()
        .position(|l| *l == "G93")
        .expect("inverse time");
    let off = lines.iter().position(|l| *l == "G94").expect("per minute");
    assert!(on < off, "{text}");
    // Every cut between gives its own feed, and every line every joint:
    // the tilt too, as the axis goes the short way between two poses.
    for line in &lines[on + 1..off] {
        assert!(line.starts_with("G01 X"), "{line}");
        assert!(
            line.contains(" A-") && line.contains(" C") && line.contains(" F"),
            "{line}"
        );
    }
    // The cut before turns nothing and is fed a length a minute, and the
    // one after the turn, if any, says its feed again.
    assert!(lines[on - 1].ends_with(" F300.000"), "{text}");
    assert!(lines[off + 1].starts_with("G00"), "{text}");
    let read = moves(&machine, &text);
    assert!(
        read.len() > path.steps.len(),
        "lines on the way are written"
    );
    assert_eq!(read.iter().filter(|m| m.inverse).count(), off - on - 1);
    assert!(read
        .iter()
        .all(|m| m.inverse == (m.feed.is_some() && m.values[4] != 10.0)));
}

#[test]
fn the_tip_keeps_near_the_straight_line_between_two_poses() {
    let machine = free();
    let path = sweep(&machine, -60.0, -50.0, 10.0, 40.0, 4);
    // One line for a step strays well past what is allowed.
    let solved = |step: usize| {
        machine
            .values_near(&path.steps[step].pose, SITS, &[])
            .expect("reached")
    };
    let line = |step: usize| (path.steps[step - 1].pose.tip, path.steps[step].pose.tip);
    let meant = (&path.steps[1].pose, &path.steps[2].pose);
    let one = crate::turning::sweep(&machine, SITS, &solved(1), &solved(2), meant, 0.0);
    assert!(one.tip > 10.0 * WITHIN, "{}", one.tip);
    let runs = [run(&path)];
    let text = emit(&machine, &runs).expect("written");
    let read = moves(&machine, &text);
    let stands = stands(&machine, &runs).remove(0);
    assert_eq!(stands.len(), read.len());
    assert!(read.len() > path.steps.len() + 8, "{text}");
    // The moves as the control makes them, every joint moving evenly
    // from one line's values to the next, looked at closely.
    let mut step = 0;
    for (i, stand) in stands.iter().enumerate().skip(1) {
        let (p, q) = (&read[i - 1], &read[i]);
        let slack =
            reach(&machine, &p.values, SITS, 0.0).0 + reach(&machine, &q.values, SITS, 0.0).0;
        for k in 0..=200 {
            let share = f64::from(k) / 200.0;
            let v: Vec<f64> = p
                .values
                .iter()
                .zip(&q.values)
                .map(|(a, b)| a + (b - a) * share)
                .collect();
            let by = off_segment(machine.pose(&v, SITS).tip, line(step + 1));
            assert!(by <= WITHIN + slack, "{by} on the way to step {}", step + 1);
        }
        step += stand;
    }
    assert_eq!(step, path.steps.len() - 1);
}

fn off_segment(p: P3, (a, b): (P3, P3)) -> f64 {
    let along = b - a;
    let share = ((p - a).dot(along) / along.dot(along)).clamp(0.0, 1.0);
    (p - (a + along * share)).length()
}

/// The tip's distance from one move's end to the next's, and how much
/// more or less it may be for the rounding of the values written.
fn tip_moves(machine: &Machine, p: &Move, q: &Move) -> (f64, f64) {
    let tip = (machine.pose(&q.values, SITS).tip - machine.pose(&p.values, SITS).tip).length();
    let slack = reach(machine, &p.values, SITS, 0.0).0 + reach(machine, &q.values, SITS, 0.0).0;
    (tip, slack)
}

#[test]
fn an_inverse_time_feed_is_the_time_the_tip_takes_at_the_cuts_feed() {
    let machine = free();
    let path = sweep(&machine, -60.0, -55.0, 10.0, 40.0, 4);
    let text = emit(&machine, &[run(&path)]).expect("written");
    let read = moves(&machine, &text);
    let mut timed = 0;
    for pair in read.windows(2) {
        let (p, q) = (&pair[0], &pair[1]);
        let Some(inverse) = q.feed.filter(|_| q.inverse) else {
            continue;
        };
        // The tip's distance over the minutes is the feed, to the
        // rounding of the values and of the feed written.
        let (tip, slack) = tip_moves(&machine, p, q);
        let rounding = 0.0005 * tip + 1e-9;
        assert!(
            (tip - slack) * inverse <= 800.0 + rounding,
            "{}",
            tip * inverse
        );
        assert!(
            (tip + slack) * inverse >= 800.0 - rounding,
            "{}",
            tip * inverse
        );
        timed += 1;
    }
    assert!(timed > 4);
}

#[test]
fn a_joint_is_turned_no_faster_than_its_most_rate() {
    let mut machine = free();
    if let Some(turning) = &mut machine.words.turning {
        turning.rates = vec![("C".to_string(), 600.0)];
    }
    let path = sweep(&machine, -60.0, -60.0, 10.0, 40.0, 4);
    let text = emit(&machine, &[run(&path)]).expect("written");
    let read = moves(&machine, &text);
    let mut slowed = 0;
    for pair in read.windows(2) {
        let (p, q) = (&pair[0], &pair[1]);
        let Some(inverse) = q.feed.filter(|_| q.inverse) else {
            continue;
        };
        let rate = (q.values[4] - p.values[4]).abs() * inverse;
        assert!(rate <= 600.0 * 1.01, "{rate}");
        let (tip, _) = tip_moves(&machine, p, q);
        if tip * inverse < 800.0 * 0.9 {
            slowed += 1;
        }
    }
    assert!(slowed > 0, "{text}");
    // Without the rate the same lines are fed faster.
    let fast = emit(&free(), &[run(&path)]).expect("written");
    assert_ne!(fast, text);
}

#[test]
fn the_table_turns_on_past_half_a_turn_without_leaping() {
    let machine = free();
    let path = sweep(&machine, -45.0, -45.0, 0.0, 200.0, 8);
    let text = emit(&machine, &[run(&path)]).expect("written");
    let c = written(&text, "C");
    assert!(
        c.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] < 25.0),
        "{c:?}"
    );
    assert_eq!(c.last(), Some(&200.0));
    // At the end of its turns it turns on to the end.
    let near = trunnion(-3600.0, 200.0);
    assert_eq!(
        written(&emit(&near, &[run(&path)]).expect("written"), "C"),
        c
    );
    // A table that turns half a turn either way would have to leap.
    let short = trunnion(-180.0, 180.0);
    assert!(matches!(
        emit(&short, &[run(&path)]),
        Err(EmitError::Leaps { path: 0, .. })
    ));
}

#[test]
fn a_tilt_at_its_limit_is_cut_there_and_one_past_it_the_other_way_up() {
    let machine = free();
    // At the end of the tilt, and coming to it.
    for a in [-90.0, -89.0] {
        let path = sweep(&machine, a, -90.0, 20.0, 6.0, 3);
        let text = emit(&machine, &[run(&path)]).expect("written");
        let tilt = written(&text, "A");
        assert!(tilt.iter().all(|t| (-90.0..=a).contains(t)), "{tilt:?}");
        assert_eq!(tilt.last(), Some(&-90.0));
    }
    // Past it the tilt cannot follow, but the other way up it can.
    let path = sweep(&machine, -88.0, -92.0, 20.0, 6.0, 3);
    let text = emit(&machine, &[run(&path)]).expect("written");
    let (a, c) = (written(&text, "A"), written(&text, "C"));
    assert!(a.iter().all(|a| (88.0..=92.0).contains(a)), "{a:?}");
    assert!(c.iter().all(|c| (-160.0..=-154.0).contains(c)), "{c:?}");
    // Where the table cannot turn to the other way up at the start but
    // can at the end, every pose is reached and the joints would leap
    // between them, and nothing is written.
    let tight = trunnion(-157.0, 100.0);
    let path = sweep(&tight, -88.0, -92.0, 20.0, 6.0, 3);
    assert!(
        matches!(
            emit(&tight, &[run(&path)]),
            Err(EmitError::Leaps { path: 0, .. })
        ),
        "{:?}",
        emit(&tight, &[run(&path)])
    );
}

#[test]
fn a_machine_without_inverse_time_refuses_a_cut_that_turns() {
    let mut machine = free();
    machine.words.turning = None;
    let path = sweep(&machine, -60.0, -60.0, 10.0, 40.0, 4);
    assert_eq!(
        emit(&machine, &[run(&path)]),
        Err(EmitError::Turns { path: 0, step: 2 })
    );
    // Nor a move that does not cut.
    assert_eq!(
        emit(&machine, &[run(&turned_on_the_way(&machine))]),
        Err(EmitError::Turns { path: 0, step: 1 })
    );
}

/// Down beside the part turning it on the way, a cut, and up.
fn turned_on_the_way(machine: &Machine) -> Path {
    let mut values = vec![([30.0, 5.0, 10.0, -60.0, 10.0], Motion::Reposition)];
    values.push(([30.0, 5.0, 2.0, -60.0, 20.0], Motion::Reposition));
    values.push(([30.0, 5.0, 0.0, -60.0, 20.0], cut(300.0)));
    values.push(([40.0, 5.0, 0.0, -60.0, 20.0], cut(500.0)));
    values.push(([40.0, 5.0, 10.0, -60.0, 20.0], Motion::Reposition));
    through(machine, &values)
}

#[test]
fn a_move_that_does_not_cut_and_turns_the_part_is_fed_as_the_path_cuts() {
    let machine = free();
    let path = turned_on_the_way(&machine);
    let text = emit(&machine, &[run(&path)]).expect("written");
    let lines: Vec<&str> = text.lines().collect();
    let on = lines
        .iter()
        .position(|l| *l == "G93")
        .expect("inverse time");
    let off = lines.iter().position(|l| *l == "G94").expect("per minute");
    // Not as a move that does not cut, whose way the control chooses,
    // but a line at a time, each timed at the fastest the path cuts.
    assert!(
        !lines[..on].iter().any(|l| l.contains(" C20.000")),
        "{text}"
    );
    assert!(
        lines[off - 1].starts_with("G01 X30.000 Y5.000 Z2.000 A-60.000 C20.000 F"),
        "{text}"
    );
    assert!(lines[off + 1].ends_with(" F300.000"), "{text}");
    let read = moves(&machine, &text);
    for pair in read.windows(2).take(off - on - 1 + 1).skip(1) {
        let (p, q) = (&pair[0], &pair[1]);
        let Some(inverse) = q.feed.filter(|_| q.inverse) else {
            continue;
        };
        let (tip, slack) = tip_moves(&machine, p, q);
        assert!(
            (tip - slack) * inverse <= 500.0 + 0.0005 * tip + 1e-9,
            "{}",
            tip * inverse
        );
        assert!(
            (tip + slack) * inverse >= 500.0 - 0.0005 * tip - 1e-9,
            "{}",
            tip * inverse
        );
    }
    // A tool whose cutting length is not known cannot be held to it.
    let unknown = Run {
        cutting: None,
        gauge: None,
        restate: Restate::Line,
        dwells: &[],
        pitch: None,
        wear: &[],
        ..run(&path)
    };
    assert_eq!(
        emit(&machine, &[unknown]),
        Err(EmitError::Cutting { path: 0, step: 1 })
    );
}

/// How long the flutes are in the cut along a wall, in millimetres.
const FLUTES: f64 = 30.0;

/// A cut with the tool's side along a wall that leans 2 degrees outward
/// from the part's Y, round a corner of radius 4 in the part's X and Z,
/// the tool's 10 mm across, and the tool coming down to it and going up.
fn round_the_corner() -> Path {
    let on_wall = |angle: f64, along: (f64, f64)| {
        let (sin, cos) = angle.to_radians().psin_cos();
        let normal = V3::new(cos, 0.0, sin);
        let (lean_sin, lean_cos) = 2.0_f64.to_radians().psin_cos();
        Pose {
            tip: P3::new(
                20.0 + along.0 + normal.x * 9.0,
                0.0,
                10.0 + along.1 + normal.z * 9.0,
            ),
            axis: V3::Y * lean_cos + normal * lean_sin,
        }
    };
    let up = |pose: Pose| Step {
        pose: Pose {
            tip: pose.tip + pose.axis * 40.0,
            ..pose
        },
        motion: Motion::Reposition,
    };
    let start = on_wall(0.0, (0.0, -20.0));
    let mut steps = vec![
        up(start),
        Step {
            pose: start,
            motion: Motion::Reposition,
        },
    ];
    steps.push(Step {
        pose: on_wall(0.0, (0.0, 0.0)),
        motion: cut(1000.0),
    });
    for k in 1..=6 {
        let pose = on_wall(15.0 * f64::from(k), (0.0, 0.0));
        steps.push(Step {
            pose,
            motion: cut(1000.0),
        });
    }
    let end = on_wall(90.0, (-30.0, 0.0));
    steps.push(Step {
        pose: end,
        motion: cut(1000.0),
    });
    steps.push(up(end));
    Path {
        setup: SetupId(0),
        tool: ToolId(3),
        steps,
    }
}

/// The farthest a point `up` its axis from the tool's tip goes, as the
/// control moves every joint evenly from line to line of a program, from
/// the surface the line of the tool sweeps as the path means it to move.
fn flutes_stray(machine: &Machine, path: &Path, text: &str, cutting: f64, up: f64) -> f64 {
    let runs = [Run {
        cutting: Some(cutting),
        gauge: None,
        restate: Restate::Line,
        dwells: &[],
        pitch: None,
        wear: &[],
        ..run(path)
    }];
    let read = moves(machine, text);
    let stands = stands(machine, &runs).remove(0);
    let mut step = 0;
    let mut most = 0.0_f64;
    for (i, stand) in stands.iter().enumerate().skip(1) {
        let (p, q) = (&read[i - 1], &read[i]);
        let (a, b) = (&path.steps[step].pose, &path.steps[step + 1].pose);
        // Where the path means the point to be a share of the way.
        let meant = |share: f64| {
            let pose = bedev_path::between(a, b, share);
            pose.tip + pose.axis * up
        };
        let slack = reach(machine, &p.values, SITS, up).0 + reach(machine, &q.values, SITS, up).0;
        for k in 0..=100 {
            let share = f64::from(k) / 100.0;
            let v: Vec<f64> = p
                .values
                .iter()
                .zip(&q.values)
                .map(|(a, b)| a + (b - a) * share)
                .collect();
            let pose = machine.pose(&v, SITS);
            let point = pose.tip + pose.axis * up;
            // The nearest of 400 places along the move, then nearer
            // between its two neighbours.
            let off = |share: f64| (point - meant(share)).length();
            let nearest = (0..=400)
                .min_by(|i, j| off(f64::from(*i) / 400.0).total_cmp(&off(f64::from(*j) / 400.0)))
                .map_or(0.0, |k| f64::from(k) / 400.0);
            let (mut low, mut high) = (
                (nearest - 1.0 / 400.0).max(0.0),
                (nearest + 1.0 / 400.0).min(1.0),
            );
            for _ in 0..60 {
                let (one, two) = (low + (high - low) / 3.0, high - (high - low) / 3.0);
                if off(one) < off(two) {
                    high = two;
                } else {
                    low = one;
                }
            }
            let by = off((low + high) / 2.0);
            most = most.max(by - slack);
        }
        step += stand;
    }
    most
}

#[test]
fn every_point_of_the_flutes_keeps_near_where_the_path_means_it() {
    let machine = free();
    let path = round_the_corner();
    let flutes = Run {
        cutting: Some(FLUTES),
        gauge: None,
        restate: Restate::Line,
        dwells: &[],
        pitch: None,
        wear: &[],
        ..run(&path)
    };
    let text = emit(&machine, &[flutes]).expect("written");
    for up in [0.0, 10.0, 20.0, FLUTES] {
        let by = flutes_stray(&machine, &path, &text, FLUTES, up);
        assert!(by <= WITHIN, "{by} at {up} up the flutes");
    }
    // Where the tip stands where the two lines meet, turning the part
    // never moves it, and held at its tip alone the tool's flutes would
    // swing wide of where the path means them.
    let mut machine = free();
    if let Some(turning) = &mut machine.words.turning {
        turning.rates = vec![("A".to_string(), 3600.0), ("C".to_string(), 3600.0)];
    }
    let meet = P3::new(0.0, 0.0, -20.0);
    let along = |c: f64| machine.pose(&[0.0, 0.0, 0.0, -30.0, c], SITS).axis;
    let at = |c: f64, up: f64, motion: Motion| Step {
        pose: Pose {
            tip: meet + along(c) * up,
            axis: along(c),
        },
        motion,
    };
    let path = Path {
        setup: SetupId(0),
        tool: ToolId(3),
        steps: vec![
            at(0.0, 10.0, Motion::Reposition),
            at(0.0, 0.0, Motion::Reposition),
            at(60.0, 0.0, cut(500.0)),
            at(60.0, 10.0, Motion::Reposition),
        ],
    };
    let held = |cutting: f64| {
        let text = emit(
            &machine,
            &[Run {
                cutting: Some(cutting),
                gauge: None,
                restate: Restate::Line,
                dwells: &[],
                pitch: None,
                wear: &[],
                ..run(&path)
            }],
        )
        .expect("written");
        let top = flutes_stray(&machine, &path, &text, cutting, FLUTES);
        (text.lines().count(), top)
    };
    let ((tip_lines, tip_top), (lines, top)) = (held(0.0), held(FLUTES));
    assert!(tip_top > 10.0 * WITHIN, "{tip_top}");
    assert!(
        top <= WITHIN && lines > tip_lines + 4,
        "{top} in {lines} lines"
    );
}

#[test]
fn a_cut_that_turns_about_the_tip_is_timed_by_the_rate() {
    let machine = free();
    // The tip stays where it is while the axis turns.
    let mut path = sweep(&machine, -60.0, -60.0, 10.0, 0.0, 1);
    let tip = path.steps[1].pose.tip;
    path.steps[2].pose = Pose {
        tip,
        axis: machine.pose(&[0.0, 0.0, 0.0, -60.0, 15.0], SITS).axis,
    };
    path.steps[3].pose.tip = tip + path.steps[2].pose.axis * 10.0;
    path.steps[3].pose.axis = path.steps[2].pose.axis;
    assert_eq!(
        emit(&machine, &[run(&path)]),
        Err(EmitError::Untimed { path: 0, step: 2 })
    );
    let mut rated = free();
    if let Some(turning) = &mut rated.words.turning {
        turning.rates = vec![("A".to_string(), 3600.0), ("C".to_string(), 1500.0)];
    }
    let text = emit(&rated, &[run(&path)]).expect("written");
    // Each line turns the table at its most rate.
    let read = moves(&rated, &text);
    let mut timed = 0;
    for pair in read.windows(2) {
        let (p, q) = (&pair[0], &pair[1]);
        if let Some(inverse) = q.feed.filter(|_| q.inverse) {
            let rate = (q.values[4] - p.values[4]).abs() * inverse;
            assert!((rate - 1500.0).abs() < 15.0, "{rate}");
            timed += 1;
        }
    }
    assert!(timed > 0, "{text}");
}

#[test]
fn a_path_that_turns_the_table_is_cut_with_its_brake_let_go() {
    let mut machine = free();
    machine.words.brakes = ["A", "C"]
        .map(|joint| Brake {
            joint: joint.to_string(),
            clamp: vec![format!("M10 ({joint})")],
            release: vec![format!("M11 ({joint})")],
        })
        .to_vec();
    let path = sweep(&machine, -60.0, -60.0, 10.0, 40.0, 4);
    let text = emit(&machine, &[run(&path)]).expect("written");
    let read = moves(&machine, &text);
    // The tilt moves too on the way between two poses, as the axis goes
    // the short way between them.
    assert!(read
        .iter()
        .all(|m| m.held[3] == Held::Released && m.held[4] == Held::Released));
    assert!(
        text.contains("M11 (A)\nM11 (C)\nG00 A-60.000 C10.000\nG00 X"),
        "{text}"
    );
    // Where the axis stands still, so does every joint that turns, and
    // the brakes hold through the path.
    let still = sweep(&machine, 0.0, 0.0, 10.0, 40.0, 4);
    let text = emit(&machine, &[run(&still)]).expect("written");
    let read = moves(&machine, &text);
    assert!(
        read.iter()
            .all(|m| m.held[3] == Held::Clamped && m.held[4] == Held::Clamped),
        "{text}"
    );
}

#[test]
fn a_cut_that_turns_is_fed_in_inverse_time_whatever_the_unit() {
    let mut machine = free();
    machine.words.start[1] = "{units}".to_string();
    machine.words.writes = vec![
        Writes {
            unit: Unit::Inch,
            word: "G20".to_string(),
            decimals: 4,
            speed_decimals: None,
            feed_decimals: None,
        },
        Writes {
            unit: Unit::Mm,
            word: "G21".to_string(),
            decimals: 3,
            speed_decimals: None,
            feed_decimals: None,
        },
    ];
    let path = sweep(&machine, -60.0, -60.0, 10.0, 40.0, 4);
    let feeds = |unit: Unit| -> Vec<f64> {
        let (text, _) = emit_lines_in(&machine, &[run(&path)], unit).expect("written");
        let read = moves(&machine, &text);
        read.iter()
            .filter(|m| m.inverse)
            .filter_map(|m| m.feed)
            .collect()
    };
    let (inch, mm) = (feeds(Unit::Inch), feeds(Unit::Mm));
    // The same lines take the same minutes.
    assert_eq!(inch.len(), mm.len());
    for (a, b) in inch.iter().zip(&mm) {
        assert!((a - b).abs() < 1e-3, "{a} {b}");
    }
}

#[test]
fn a_program_whose_turning_cuts_are_not_as_written_is_caught() {
    let machine = free();
    let path = sweep(&machine, -60.0, -60.0, 10.0, 40.0, 4);
    let runs = [run(&path)];
    let text = emit(&machine, &runs).expect("written");
    let stands = stands(&machine, &runs);
    let lines: Vec<&str> = text.lines().collect();
    let on = lines
        .iter()
        .position(|l| *l == "G93")
        .expect("inverse time");
    let timed = lines[on + 2];
    // A feed given no time of its own is not read.
    let bare = timed.split(" F").next().expect("a line");
    let fault = read(&machine, &text.replace(timed, bare)).expect_err("no feed");
    assert_eq!(fault.line, on + 3);
    assert_eq!(check(&machine, &runs, &text, &stands), None);
    // A feed twice as fast.
    let (head, feed) = timed.split_once(" F").expect("a feed");
    let doubled = format!(
        "{head} F{:.3}",
        2.0 * feed.parse::<f64>().expect("a number")
    );
    assert_eq!(
        check(&machine, &runs, &text.replace(timed, &doubled), &stands),
        Some(Differs::Feed { step: 2 })
    );
    // The table turned the long way round to the same place.
    let (before, c) = head.split_once(" C").expect("a turn");
    let round = format!(
        "{before} C{:.3} F{feed}",
        c.parse::<f64>().expect("a number") + 360.0
    );
    assert!(matches!(
        check(&machine, &runs, &text.replace(timed, &round), &stands),
        Some(Differs::Stray { step: 2, .. })
    ));
}

#[test]
fn words_for_cuts_that_turn_that_could_not_be_read_back_are_refused() {
    let with = |change: fn(&mut Machine)| {
        let mut m = free();
        change(&mut m);
        m.check()
    };
    fn turning(m: &mut Machine) -> &mut Turning {
        m.words.turning.as_mut().expect("turning")
    }
    assert_eq!(with(|_| {}), Ok(()));
    assert_eq!(
        with(|m| turning(m).within = 0.0),
        Err(MachineError::TurnWithin)
    );
    assert_eq!(
        with(|m| turning(m).inverse_time = "G01".to_string()),
        Err(MachineError::Words("G01".to_string(), "G01".to_string()))
    );
    assert_eq!(
        with(|m| turning(m).per_minute = "G93".to_string()),
        Err(MachineError::Words("G93".to_string(), "G93".to_string()))
    );
    assert_eq!(
        with(|m| m.words.start[2] = "G94".to_string()),
        Err(MachineError::LineMoves("G94".to_string()))
    );
    assert_eq!(
        with(|m| turning(m).rates = vec![("X".to_string(), 100.0)]),
        Err(MachineError::TurnRate("X".to_string()))
    );
    assert_eq!(
        with(|m| turning(m).rates = vec![("C".to_string(), 0.0)]),
        Err(MachineError::TurnRate("C".to_string()))
    );
    assert_eq!(
        with(|m| turning(m).rates = vec![("C".to_string(), 1.0), ("C".to_string(), 2.0)]),
        Err(MachineError::TurnRate("C".to_string()))
    );
}

#[test]
fn a_program_fed_in_inverse_time_says_no_path_begins_by_saying_how_feeds_are_read() {
    let machine = free();
    let turned = sweep(&machine, -60.0, -60.0, 10.0, 40.0, 4);
    let still = sweep(&machine, -60.0, -60.0, 10.0, 0.0, 1);
    let emitted = |runs: &[Run]| crate::emit_reached_in(&machine, runs, Unit::Mm).expect("written");
    // A control stopped among the lines fed in inverse time reads a feed
    // so until a line says otherwise, and no path's first lines do.
    for left in &emitted(&[run(&still), run(&turned)]).left_out {
        assert_eq!(left.feed_mode.as_deref(), Some("G94"));
        assert!(!left.nothing());
    }
    // A program with no such line leaves a control as it found it.
    for left in &emitted(&[run(&still), run(&still)]).left_out {
        assert!(left.nothing());
    }
    // Where a line that readies each tool says the word, every path
    // begins by saying it.
    let mut saying = free();
    saying.words.ready.push("G90 G94".to_string());
    let emitted = crate::emit_reached_in(&saying, &[run(&still), run(&turned)], Unit::Mm);
    for left in &emitted.expect("written").left_out {
        assert!(left.nothing());
    }
}
