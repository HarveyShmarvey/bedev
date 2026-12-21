//! Moves during which the joints that turn move.
//!
//! A control moves every joint evenly from one line's values to the
//! next, so where a joint that turns moves the tool leaves the move a
//! path means between two poses, its tip along the straight line and its
//! axis along the shortest arc: by about `ρ·θ²/8` for a turn of `θ`
//! radians about a line `ρ` from a point of the tool, and by about `θ·d/4`
//! more where the slides move `d` as it turns. Such a move is written as
//! as many lines as keep every point of the tool that cuts, from its tip
//! up its axis, within the machine's `within` of where the path means it
//! to be, each ended at a pose along the way and solved near the line
//! before, so the joints follow the axis and never leap from one way of
//! reaching it to the other.
//!
//! Each such line is fed in inverse time: the inverse of the minutes it
//! takes, which is the time its tip takes at the move's feed, or longer
//! where a joint would turn faster than its most rate.

use bedev_math::{Portable, P3, V3};
use bedev_path::{between, Pose};

use crate::{Machine, DIR_EPS};

/// How many places along a line it is looked at, past its start: the
/// evenly spaced shares `1/LOOKS` to `1`, and its start.
const LOOKS: usize = 16;

/// How many steps a share of a move is brought nearer the pose it is
/// held against, from where the straight lines between the move's ends
/// put it: each about squares how far it is from the nearest.
const NEARER: usize = 4;

/// How far apart, in shares of a move, the two poses are that say which
/// way the move goes at a share.
const NUDGE: f64 = 1.0 / 1_048_576.0;

/// The least share of a step one line is written for. A line that would
/// need to be shorter to follow the axis is one across which the joints
/// leap from one way of reaching it to the other, and shortening it
/// further never brings its axis nearer the arc.
const FINEST: f64 = 1.0 / 1_073_741_824.0;

/// How a move strays from the poses it is written between, its joints
/// moving evenly from one set of values to another.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sweep {
    /// The farthest a point of the tool from its tip to the top of what
    /// cuts goes from where the move between the two poses it is held
    /// against puts it, in the unit of the machine's lengths.
    pub tip: f64,
    /// The farthest the axis goes from the shortest arc between its two
    /// ends' axes, in radians.
    pub off: f64,
    /// The angle between those two axes, in radians.
    pub span: f64,
}

impl Sweep {
    /// Whether the axis follows the arc between its ends: strays from it
    /// by no more than half the angle it turns, with `slack` radians for
    /// the rounding of the values it is read from. A move that follows
    /// the axis strays the less the shorter it is, and by much less than
    /// it turns; one that leaps from one way of reaching the axis to the
    /// other strays however short it is.
    pub(crate) fn follows(&self, slack: f64) -> bool {
        self.off <= self.span / 2.0 + DIR_EPS + slack
    }
}

/// The angle between two directions of unit length, in radians.
fn angle(u: V3, v: V3) -> f64 {
    u.cross(v).length().patan2(u.dot(v))
}

/// How far the line of the tool that cuts, from its tip to `cutting` up
/// its axis, is from where the move from pose `a` to pose `b` puts it.
///
/// It is held against the pose a share of the way from `a` to `b` at
/// which the two ends of that line are nearest its own two ends: first
/// as the straight lines between the two poses' ends would have it, then
/// a few steps nearer along the move itself. As the line moves from where
/// it is to where it is meant to be, the farthest of its points is at an
/// end.
fn off_move(pose: &Pose, (a, b): (&Pose, &Pose), cutting: f64) -> f64 {
    let top = |p: &Pose| p.tip + p.axis * cutting;
    let (tip, up) = (b.tip - a.tip, top(b) - top(a));
    let long = tip.dot(tip) + up.dot(up);
    if long <= 0.0 {
        return (pose.tip - a.tip)
            .length()
            .max((top(pose) - top(a)).length());
    }
    let mut share =
        (((pose.tip - a.tip).dot(tip) + (top(pose) - top(a)).dot(up)) / long).clamp(0.0, 1.0);
    for _ in 0..NEARER {
        let meant = between(a, b, share);
        let (before, after) = if share + NUDGE <= 1.0 {
            (share, share + NUDGE)
        } else {
            (share - NUDGE, share)
        };
        let (from, to) = (between(a, b, before), between(a, b, after));
        let (tip, up) = (
            (to.tip - from.tip) * (1.0 / NUDGE),
            (top(&to) - top(&from)) * (1.0 / NUDGE),
        );
        let long = tip.dot(tip) + up.dot(up);
        if long <= 0.0 {
            break;
        }
        let toward = (pose.tip - meant.tip).dot(tip) + (top(pose) - top(&meant)).dot(up);
        share = (share + toward / long).clamp(0.0, 1.0);
    }
    let meant = between(a, b, share);
    (pose.tip - meant.tip)
        .length()
        .max((top(pose) - top(&meant)).length())
}

/// The angle from a direction to the shortest arc between two others,
/// all of unit length.
fn off_arc(x: V3, a: V3, b: V3) -> f64 {
    let normal = a.cross(b);
    let len = normal.length();
    let nearer_end = || angle(x, a).min(angle(x, b));
    if len <= DIR_EPS {
        return nearer_end();
    }
    let n = normal * (1.0 / len);
    let flat = x - n * n.dot(x);
    let inside = n.dot(a.cross(flat)) >= 0.0 && n.dot(flat.cross(b)) >= 0.0;
    if inside {
        n.dot(x).abs().patan2(flat.length())
    } else {
        nearer_end()
    }
}

/// How the tool goes from one set of joint values to another, every
/// joint moving evenly, in the frame of a setup whose origin is at
/// `origin`: what of it cuts, from its tip to `cutting` up its axis, held
/// against the move between the two poses `meant`.
pub(crate) fn sweep(
    machine: &Machine,
    origin: P3,
    from: &[f64],
    to: &[f64],
    meant: (&Pose, &Pose),
    cutting: f64,
) -> Sweep {
    let ends = (
        machine.pose(from, origin).axis,
        machine.pose(to, origin).axis,
    );
    let (mut tip, mut off) = (0.0_f64, 0.0_f64);
    let mut values = from.to_vec();
    for k in 0..=LOOKS {
        let share = k as f64 / LOOKS as f64;
        for (v, (a, b)) in values.iter_mut().zip(from.iter().zip(to)) {
            *v = a + (b - a) * share;
        }
        let pose = machine.pose(&values, origin);
        tip = tip.max(off_move(&pose, meant, cutting));
        off = off.max(off_arc(pose.axis, ends.0, ends.1));
    }
    Sweep {
        tip,
        off,
        span: angle(ends.0, ends.1),
    }
}

/// The values of the lines a move that turns the joints is written as,
/// from the pose `a`, where the joints are at `from`, to the pose `b`:
/// each line's values where it ends, the last the values at `b`.
///
/// A line ends at a pose a share of the way from `a` to `b`, as
/// [`between`] gives it, with the joints the nearest they can be to
/// where the line before left them. It is as long as it may be while its
/// axis follows the arc between its ends and every point of the tool
/// from its tip to `cutting` up its axis keeps within `within` of where
/// the move from `a` to `b` puts it. `None` where there are no such
/// lines: a pose along the way is out of reach, or the joints would leap.
pub(crate) fn follow(
    machine: &Machine,
    origin: P3,
    (a, b): (&Pose, &Pose),
    from: &[f64],
    within: f64,
    cutting: f64,
) -> Option<Vec<Vec<f64>>> {
    let mut lines = Vec::new();
    let mut at = from.to_vec();
    let (mut done, mut share) = (0.0_f64, 1.0_f64);
    while done < 1.0 {
        let to = (done + share).min(1.0);
        let pose = if to >= 1.0 { *b } else { between(a, b, to) };
        let next = machine.values_near(&pose, origin, &at)?;
        let swept = sweep(machine, origin, &at, &next, (a, b), cutting);
        if swept.follows(0.0) && swept.tip <= within {
            share = (to - done) * 2.0;
            done = to;
            lines.push(next.clone());
            at = next;
        } else {
            share = (to - done) / 2.0;
            if share < FINEST {
                return None;
            }
        }
    }
    Some(lines)
}

/// The most degrees a minute each joint that turns is turned at, for
/// those the machine states one for: the joint and its rate.
pub(crate) fn rates(machine: &Machine) -> Vec<(usize, f64)> {
    let Some(turning) = &machine.words.turning else {
        return Vec::new();
    };
    turning
        .rates
        .iter()
        .filter_map(|(word, rate)| {
            let j = machine.joints.iter().position(|j| j.word() == word)?;
            Some((j, *rate))
        })
        .collect()
}

/// The minutes a move from one set of joint values to another takes at
/// `feed`, a length a minute: the tip's distance in the part's frame at
/// that feed, or longer where a joint would turn faster than its most
/// rate. `distance` is how much longer or shorter the tip's distance
/// may be, and `turn` how much more or less each joint's turn may be,
/// for a bound on what values read back may stand for.
pub(crate) fn minutes(
    machine: &Machine,
    origin: P3,
    from: &[f64],
    to: &[f64],
    feed: f64,
    distance: f64,
    turn: f64,
) -> f64 {
    let tip = (machine.pose(to, origin).tip - machine.pose(from, origin).tip).length();
    let mut minutes = (tip + distance).max(0.0) / feed;
    for (j, rate) in rates(machine) {
        let turned = ((to[j] - from[j]).abs() + turn).max(0.0);
        minutes = minutes.max(turned / rate);
    }
    minutes
}
