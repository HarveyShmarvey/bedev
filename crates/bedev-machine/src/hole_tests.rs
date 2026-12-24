//! What a path down a hole says beside its poses: where the tool waits,
//! and that its tool is a tap.

use bedev_math::{P3, V3};
use bedev_path::{Contact, Dwell, Motion, Path, Pose, SetupId, Step, ToolId};

use crate::program::times_of;
use crate::tests::upright;
use crate::Restate;
use crate::{emit, EmitError, Run};

/// Down a hole at 100 a minute, 10 deep from 5 over it, and out at the
/// same feed.
fn hole() -> Path {
    let step = |z: f64, feed: Option<f64>| Step {
        pose: Pose {
            tip: P3::new(20.0, 30.0, z),
            axis: V3::Z,
        },
        motion: match feed {
            None => Motion::Reposition,
            Some(feed) => Motion::Cut {
                contact: Contact::Tip,
                feed,
            },
        },
    };
    Path {
        setup: SetupId(0),
        tool: ToolId(4),
        steps: vec![
            step(5.0, None),
            step(-10.0, Some(100.0)),
            step(5.0, Some(100.0)),
        ],
    }
}

fn run<'a>(path: &'a Path, dwells: &'a [Dwell]) -> Run<'a> {
    Run {
        path,
        speed: 500.0,
        coolant: false,
        offset: 0,
        origin: P3::ORIGIN,
        cutting: Some(0.0),
        gauge: None,
        restate: Restate::Line,
        dwells,
        pitch: None,
        wear: &[],
    }
}

#[test]
fn a_wait_is_counted_in_the_time_of_its_path() {
    let machine = upright();
    let path = hole();
    let plain = times_of(&machine, &[run(&path, &[])])[0];
    // 15 down and 15 up at 100 a minute.
    assert!((plain.cutting - 0.3).abs() < 1e-12);
    let dwells = [Dwell {
        step: 1,
        seconds: 1.5,
    }];
    let waited = times_of(&machine, &[run(&path, &dwells)])[0];
    assert!((waited.cutting - (0.3 + 1.5 / 60.0)).abs() < 1e-12);
    assert_eq!(waited.repositioning, plain.repositioning);
    assert_eq!(waited.untimed, plain.untimed);
}

#[test]
fn a_wait_or_a_tap_is_refused_and_never_written_as_plain_moves() {
    let machine = upright();
    let path = hole();
    assert!(emit(&machine, &[run(&path, &[])]).is_ok());
    let dwell = |step: usize, seconds: f64| [Dwell { step, seconds }];
    assert_eq!(
        emit(&machine, &[run(&path, &dwell(1, 1.5))]),
        Err(EmitError::NoDwell { path: 0 })
    );
    // A wait at no step of the path, or for no time, is no wait.
    assert_eq!(
        emit(&machine, &[run(&path, &dwell(3, 1.5))]),
        Err(EmitError::Dwell { path: 0, step: 3 })
    );
    assert_eq!(
        emit(&machine, &[run(&path, &dwell(1, 0.0))]),
        Err(EmitError::Dwell { path: 0, step: 1 })
    );
    let tapped = Run {
        pitch: Some(0.2),
        wear: &[],
        ..run(&path, &[])
    };
    assert_eq!(
        emit(&machine, &[run(&path, &[]), tapped]),
        Err(EmitError::NoTapping { path: 1 })
    );
    assert_eq!(
        EmitError::NoTapping { path: 1 }.counted_from(3),
        EmitError::NoTapping { path: 4 }
    );
}
