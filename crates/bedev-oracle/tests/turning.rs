//! A cut with the tool's side along a wall that leans, round a corner, on
//! the trunnion: the tool's axis turns from pose to pose as the wall's
//! lean turns with it, so the table tilts and turns while the tool cuts.
//!
//! `cargo test -p bedev-oracle --test turning -- --nocapture` prints the
//! program.

use bedev_machine::{emit, read, Restate, Run};
use bedev_math::{Portable, P3, V3};
use bedev_oracle::cases::trunnion_machine;
use bedev_path::{Contact, Motion, Path, Pose, SetupId, Step, ToolId};

/// How far the wall leans from the part's Y, in degrees.
const LEAN: f64 = 2.0;

/// The corner of the wall's outline, in the part's X and Z, and the
/// corner's radius and the tool's.
const CORNER: (f64, f64) = (20.0, 10.0);
const RADIUS: f64 = 4.0;
const TOOL: f64 = 5.0;

/// How far up the tool's flutes go, along the whole wall.
const FLUTES: f64 = 30.0;

/// The pose that puts the tool's side on the wall where its outline's
/// outward normal is `angle` degrees from the part's X toward its Z,
/// with the outline's centre `at` along it from the corner's.
fn on_wall(angle: f64, along: (f64, f64)) -> Pose {
    let (sin, cos) = angle.to_radians().psin_cos();
    let normal = V3::new(cos, 0.0, sin);
    let (lean_sin, lean_cos) = LEAN.to_radians().psin_cos();
    let reach = RADIUS + TOOL;
    Pose {
        tip: P3::new(
            CORNER.0 + along.0 + normal.x * reach,
            0.0,
            CORNER.1 + along.1 + normal.z * reach,
        ),
        axis: V3::Y * lean_cos + normal * lean_sin,
    }
}

fn wall_path() -> Path {
    let cut = |pose: Pose| Step {
        pose,
        motion: Motion::Cut {
            contact: Contact::Flank,
            feed: 1000.0,
        },
    };
    let clear = |pose: Pose| Step {
        pose: Pose {
            tip: pose.tip + pose.axis * 40.0,
            ..pose
        },
        motion: Motion::Reposition,
    };
    let start = on_wall(0.0, (0.0, -20.0));
    let mut steps = vec![
        clear(start),
        Step {
            pose: start,
            motion: Motion::Reposition,
        },
    ];
    steps.push(cut(on_wall(0.0, (0.0, 0.0))));
    for k in 1..=6 {
        steps.push(cut(on_wall(15.0 * f64::from(k), (0.0, 0.0))));
    }
    let end = on_wall(90.0, (-30.0, 0.0));
    steps.push(cut(end));
    steps.push(clear(end));
    Path {
        setup: SetupId(0),
        tool: ToolId(1),
        steps,
    }
}

#[test]
fn a_wall_cut_with_the_tools_side_turns_the_trunnion_as_it_cuts() {
    let machine = trunnion_machine();
    let path = wall_path();
    let run = Run {
        path: &path,
        speed: 8000.0,
        coolant: true,
        offset: 0,
        origin: P3::new(0.0, 0.0, -330.0),
        cutting: Some(FLUTES),
        gauge: None,
        restate: Restate::default(),
        dwells: &[],
        pitch: None,
        wear: &[],
    };
    let text = emit(&machine, &[run]).expect("written");
    println!("{text}");
    let lines: Vec<&str> = text.lines().collect();
    let on = lines
        .iter()
        .position(|l| *l == "G93")
        .expect("inverse time");
    let off = lines.iter().position(|l| *l == "G94").expect("per minute");
    // Round the corner the table tilts and turns a few degrees, each line
    // fed in inverse time.
    let moves = read(&machine, &text).expect("read").remove(0).moves;
    let (a, c): (Vec<f64>, Vec<f64>) = moves.iter().map(|m| (m.values[3], m.values[4])).unzip();
    let spread = |v: &[f64]| {
        v.iter().fold(f64::NEG_INFINITY, |m, x| m.max(*x))
            - v.iter().fold(f64::INFINITY, |m, x| m.min(*x))
    };
    assert!(spread(&a) > 1.0 && spread(&a) < 2.0 * LEAN + 0.1, "{a:?}");
    assert!(spread(&c) > 1.0 && spread(&c) < 10.0, "{c:?}");
    assert!(lines[on + 1..off]
        .iter()
        .all(|l| l.starts_with("G01 ") && l.contains(" F")));
    assert!(off - on > 6, "{text}");
}
