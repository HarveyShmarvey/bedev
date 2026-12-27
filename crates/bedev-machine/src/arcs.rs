//! Arcs: the chords of a path written as the arc they stand for, on a
//! machine whose words have one, and an arc read back as where it goes.
//!
//! An arc is a circle in the values of two slides, which is what a
//! control goes round. How far it lies from a pose is measured where the
//! tool is, through the machine's joints, so nothing here supposes which
//! way a slide moves or what else the machine has.

use bedev_math::{Portable, P3};

use crate::{Joint, Machine, Move};

/// The fewest cuts one arc is written for. Fewer stay straight moves.
pub(crate) const FEWEST: usize = 4;

/// The greatest radius an arc is written with, in millimetres. Chords
/// that bend less than this are as good as straight and stay lines.
pub(crate) const WIDEST: f64 = 10_000.0;

/// How far apart an arc's two ends may be in their distance from its
/// centre on a machine that does not say, in halves of the least step a
/// written number shows: each end and the centre are written to the
/// nearest step along two slides.
const ENDS: f64 = 6.0;

const TURN: f64 = std::f64::consts::TAU;

/// Slack for arithmetic in an angle, in radians.
const ANGLE_EPS: f64 = 1e-9;

/// The arc a move read from a program goes along.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arc {
    /// Which of the machine's planes it lies in, the first being 0.
    pub plane: usize,
    /// The values of the plane's two slides at the centre, in the
    /// plane's order.
    pub centre: [f64; 2],
    /// Whether the line began with the word for a clockwise arc.
    pub clockwise: bool,
}

/// The joints of one of a machine's planes.
pub(crate) struct Span {
    /// The plane's two slides, in its order.
    pub first: usize,
    pub second: usize,
    /// The slide that is not of the plane.
    pub third: usize,
    /// Whether going from the first slide's rising values toward the
    /// second's is counter-clockwise, seen from the side the third
    /// slide's rising values take the tool to.
    pub counter: bool,
}

impl Machine {
    /// The joints of one of the planes the machine's arcs lie in, on a
    /// machine that passes [`Machine::check`].
    pub(crate) fn span(&self, plane: usize) -> Option<Span> {
        let plane = self.words.arcs.as_ref()?.planes.get(plane)?;
        let joint = |word: &String| self.joints.iter().position(|j| j.word() == word);
        let (first, second) = (joint(&plane.slides[0])?, joint(&plane.slides[1])?);
        let third = (0..self.joints.len())
            .find(|j| *j != first && *j != second && !self.joints[*j].turns())?;
        let moves = |j: usize| Joint::tip_moves(&self.joints[j]);
        Some(Span {
            first,
            second,
            third,
            counter: moves(first).cross(moves(second)).dot(moves(third)) > 0.0,
        })
    }
}

/// The angle from one direction in a plane to another, counted from the
/// plane's first slide toward its second.
fn between(u: [f64; 2], v: [f64; 2]) -> f64 {
    (u[0] * v[1] - u[1] * v[0]).patan2(u[0] * v[0] + u[1] * v[1])
}

fn length(v: [f64; 2]) -> f64 {
    (v[0] * v[0] + v[1] * v[1]).sqrt()
}

/// An arc as a control goes round it, from the joints' values where it
/// starts to their values where it ends.
///
/// The tool goes from the start's angle about the centre to the end's,
/// the way the arc's word says, and all the way round when the two are
/// one. Its distance from the centre goes evenly from the start's to the
/// end's, which the written decimals leave a little apart, and every
/// joint that is not of the plane goes evenly from its value at the
/// start to its value at the end.
pub(crate) struct Round<'a> {
    first: usize,
    second: usize,
    from: &'a [f64],
    to: &'a [f64],
    centre: [f64; 2],
    /// 1 when the angle rises from the first slide toward the second,
    /// and -1 when it falls.
    way: f64,
    /// The start's direction from the centre.
    start: [f64; 2],
    /// How far round the arc goes, in radians.
    sweep: f64,
    /// The distance from the centre at the start and at the end.
    radii: [f64; 2],
}

impl<'a> Round<'a> {
    /// `None` when the plane is none of the machine's or the arc starts
    /// or ends at its centre.
    pub(crate) fn of(
        machine: &Machine,
        from: &'a [f64],
        to: &'a [f64],
        arc: &Arc,
    ) -> Option<Round<'a>> {
        let span = machine.span(arc.plane)?;
        let (first, second) = (span.first, span.second);
        let about = |v: &[f64]| [v[first] - arc.centre[0], v[second] - arc.centre[1]];
        let (start, end) = (about(from), about(to));
        let radii = [length(start), length(end)];
        if !(radii[0] > 0.0 && radii[1] > 0.0) {
            return None;
        }
        let way = if arc.clockwise == span.counter {
            -1.0
        } else {
            1.0
        };
        let mut sweep = way * between(start, end);
        if sweep <= 1e-12 {
            sweep += TURN;
        }
        Some(Round {
            first,
            second,
            from,
            to,
            centre: arc.centre,
            way,
            start,
            sweep,
            radii,
        })
    }

    /// The joints' values where the tool is once it has gone this angle
    /// round, in radians, from nothing to the arc's whole sweep.
    pub(crate) fn at(&self, angle: f64) -> Vec<f64> {
        // The ends are the written numbers themselves.
        if angle <= 0.0 {
            return self.from.to_vec();
        }
        if angle >= self.sweep {
            return self.to.to_vec();
        }
        let t = angle / self.sweep;
        let mut values: Vec<f64> = self
            .from
            .iter()
            .zip(self.to)
            .map(|(a, b)| a + (b - a) * t)
            .collect();
        let radius = self.radii[0] + (self.radii[1] - self.radii[0]) * t;
        let (sin, cos) = (self.way * angle).psin_cos();
        let unit = [self.start[0] / self.radii[0], self.start[1] / self.radii[0]];
        values[self.first] = self.centre[0] + radius * (unit[0] * cos - unit[1] * sin);
        values[self.second] = self.centre[1] + radius * (unit[0] * sin + unit[1] * cos);
        values
    }

    /// How far the tool is, with the joints at these values, from where
    /// the arc has it at an angle, in millimetres.
    fn off(&self, machine: &Machine, origin: P3, values: &[f64], angle: f64) -> f64 {
        let on = self.at(angle.clamp(0.0, self.sweep));
        (machine.pose(values, origin).tip - machine.pose(&on, origin).tip).length()
    }
}

/// How far a chain of straight moves lies from an arc, in millimetres,
/// and the point of the chain that is farthest: the greatest distance of
/// any point, or of the place between two points that comes nearest the
/// centre, from where the arc is at the angle that point or place stands
/// at. `points` are the joints' values at the chain's start and at the
/// end of each move.
///
/// `Err` holds the first point that goes back the way the chain came, or
/// the last when the chain does not go as far round as the arc does.
pub(crate) fn strays(
    machine: &Machine,
    origin: P3,
    round: &Round,
    points: &[Vec<f64>],
) -> Result<(f64, usize), usize> {
    let about = |v: &[f64]| {
        [
            v[round.first] - round.centre[0],
            v[round.second] - round.centre[1],
        ]
    };
    let Some(first) = points.first() else {
        return Err(0);
    };
    let mut angle = round.way * between(round.start, about(first));
    let mut worst = (round.off(machine, origin, first, angle), 0);
    for (k, pair) in points.windows(2).enumerate() {
        let (p, q) = (&pair[0], &pair[1]);
        let (u, v) = (about(p), about(q));
        let step = round.way * between(u, v);
        if step < 0.0 {
            return Err(k + 1);
        }
        // A straight move is nearest the centre, and so farthest inside
        // the arc, at the foot of the line from the centre square to it.
        let along = [v[0] - u[0], v[1] - u[1]];
        let foot =
            -(u[0] * along[0] + u[1] * along[1]) / (along[0] * along[0] + along[1] * along[1]);
        if foot > 0.0 && foot < 1.0 {
            let there: Vec<f64> = p.iter().zip(q).map(|(a, b)| a + (b - a) * foot).collect();
            let at = angle + round.way * between(u, about(&there));
            let by = round.off(machine, origin, &there, at);
            if by > worst.0 {
                worst = (by, k + 1);
            }
        }
        angle += step;
        let by = round.off(machine, origin, q, angle);
        if by > worst.0 {
            worst = (by, k + 1);
        }
    }
    // A chain that ends a turn short of the arc, or a turn past it, is
    // not this arc however near its points lie.
    if (angle - round.sweep).abs() > TURN / 2.0 {
        return Err(points.len() - 1);
    }
    Ok(worst)
}

/// One line of an arc that is written.
pub(crate) struct Piece {
    /// The step the line ends at.
    pub last: usize,
    /// How far the centre is from the written start along the plane's
    /// two slides.
    pub offsets: [f64; 2],
}

/// The arc that stands for a stretch of a path's steps.
pub(crate) struct Fit {
    pub plane: usize,
    pub clockwise: bool,
    /// Whether it lies farther from the straight line between its ends
    /// than an arc may lie from the poses. One that does not is as good
    /// as that line and is not written.
    pub bends: bool,
    /// The lines it is written as, one after another: more than one
    /// when it goes farther round than the machine takes in one line.
    pub pieces: Vec<Piece>,
}

/// The steps of one path as the fitting sees them: the joints' values at
/// every step, and those values as they read once written.
pub(crate) struct Chain<'a> {
    pub machine: &'a Machine,
    pub origin: P3,
    pub values: &'a [Vec<f64>],
    pub written: &'a [Vec<f64>],
}

impl Chain<'_> {
    /// The arc in one plane that the steps from `start` to `last` are
    /// written as, if they lie on one.
    fn fit(&self, plane: usize, start: usize, last: usize) -> Option<Fit> {
        let machine = self.machine;
        let arcs = machine.words.arcs.as_ref()?;
        let span = machine.span(plane)?;
        let (a, b) = (span.first, span.second);
        // Every joint that is not of the plane is written the same from
        // end to end, but for the third slide where a helix is taken.
        let stretch = &self.written[start..=last];
        for j in 0..machine.joints.len() {
            let free = j == a || j == b || (j == span.third && arcs.helix);
            if !free && stretch.iter().any(|w| w[j] != stretch[0][j]) {
                return None;
            }
        }
        // The circle through three of the steps: the first, the one
        // farthest from it, and the one that stands farthest off the line
        // between those two. Of steps as far, the earliest.
        let n = last - start;
        let from = |i: usize, o: [f64; 2]| [self.values[i][a] - o[0], self.values[i][b] - o[1]];
        let s = from(start, [0.0, 0.0]);
        let most = |size: &dyn Fn([f64; 2]) -> f64| {
            (start + 1..=last).fold([0.0, 0.0], |best, i| {
                let at = from(i, s);
                if size(at) > size(best) {
                    at
                } else {
                    best
                }
            })
        };
        let p = most(&length);
        let q = most(&|at| (p[0] * at[1] - p[1] * at[0]).abs());
        let cross = p[0] * q[1] - p[1] * q[0];
        let (pp, qq) = (p[0] * p[0] + p[1] * p[1], q[0] * q[0] + q[1] * q[1]);
        let to_centre = [
            (q[1] * pp - p[1] * qq) / (2.0 * cross),
            (p[0] * qq - q[0] * pp) / (2.0 * cross),
        ];
        let radius = length(to_centre);
        if !(radius.is_finite() && radius <= WIDEST) {
            return None;
        }
        let centre = [s[0] + to_centre[0], s[1] + to_centre[1]];
        // How far round each step is from the first, the way the steps
        // go: every one the same way.
        let turns: Vec<f64> = (start..last)
            .map(|i| between(from(i, centre), from(i + 1, centre)))
            .collect();
        let way = if turns.iter().sum::<f64>() > 0.0 {
            1.0
        } else {
            -1.0
        };
        let mut angles = Vec::with_capacity(n + 1);
        angles.push(0.0);
        for (k, turn) in turns.iter().enumerate() {
            if way * turn < 0.0 {
                return None;
            }
            angles.push(angles[k] + way * turn);
        }
        // An arc no farther from the straight line between its ends than
        // an arc may lie from the poses says nothing a line does not.
        let total = angles[n];
        let bends = total >= TURN / 2.0 || radius * (1.0 - (total / 2.0).pcos()) > arcs.within;
        let most = arcs.largest.to_radians() + ANGLE_EPS;
        let clockwise = (way > 0.0) != span.counter;
        let mut pieces = Vec::new();
        let mut begin = start;
        while begin < last {
            let round_from = |i: usize| angles[i - start] - angles[begin - start];
            let mut to = begin + 1;
            if round_from(to) > most {
                return None;
            }
            while to < last && round_from(to + 1) <= most {
                to += 1;
            }
            // The line is held against the poses as it will be read: from
            // the written start, about the centre its written offsets
            // give, to the written end.
            let at = &self.written[begin];
            let offsets = [centre[0] - at[a], centre[1] - at[b]];
            let arc = Arc {
                plane,
                centre: [
                    at[a] + machine.words.written(offsets[0]),
                    at[b] + machine.words.written(offsets[1]),
                ],
                clockwise,
            };
            let round = Round::of(machine, at, &self.written[to], &arc)?;
            // The written decimals leave the two ends a little apart in
            // their distance from the centre. Ends farther apart than
            // that, or than the machine says it takes, are not ends of
            // one arc.
            let ends = arcs.ends.unwrap_or(ENDS * machine.words.half_step());
            if (round.radii[1] - round.radii[0]).abs() > ends {
                return None;
            }
            match strays(machine, self.origin, &round, &self.values[begin..=to]) {
                Ok((by, _)) if by <= arcs.within => {}
                _ => return None,
            }
            pieces.push(Piece { last: to, offsets });
            begin = to;
        }
        Some(Fit {
            plane,
            clockwise,
            bends,
            pieces,
        })
    }

    /// The arc that stands for the most steps after `start`, where the
    /// steps from the one after `start` to `stop` cut at one feed. The
    /// stretch is doubled while it is an arc and then halved between the
    /// last that was and the first that was not. Of two planes that take
    /// as many steps, the one the machine lists first. Nothing when the
    /// longest stretch is as good as a straight line.
    pub(crate) fn longest(&self, start: usize, stop: usize) -> Option<Fit> {
        let planes = self.machine.words.arcs.as_ref()?.planes.len();
        let mut best: Option<(usize, Fit)> = None;
        for plane in 0..planes {
            let mut reach = start + FEWEST;
            if reach > stop {
                break;
            }
            let Some(mut found) = self.fit(plane, start, reach) else {
                continue;
            };
            let mut past = None;
            while reach < stop {
                let next = (start + 2 * (reach - start)).min(stop);
                match self.fit(plane, start, next) {
                    Some(fit) => (found, reach) = (fit, next),
                    None => {
                        past = Some(next);
                        break;
                    }
                }
            }
            while let Some(over) = past.filter(|over| over - reach > 1) {
                let middle = reach + (over - reach) / 2;
                match self.fit(plane, start, middle) {
                    Some(fit) => (found, reach) = (fit, middle),
                    None => past = Some(middle),
                }
            }
            if found.bends && best.as_ref().is_none_or(|(most, _)| reach > *most) {
                best = Some((reach, found));
            }
        }
        best.map(|(_, fit)| fit)
    }
}

impl Move {
    /// The joints' values part of the way through the move, from their
    /// values where it starts: `t` is nothing at the start and one at
    /// the end. A straight move goes evenly, and an arc goes round. On a
    /// machine that passes [`Machine::check`].
    pub fn along(&self, machine: &Machine, from: &[f64], t: f64) -> Vec<f64> {
        let round = self
            .arc
            .as_ref()
            .and_then(|arc| Round::of(machine, from, &self.values, arc));
        match round {
            Some(round) => round.at(round.sweep * t),
            None => from
                .iter()
                .zip(&self.values)
                .map(|(a, b)| a + (b - a) * t)
                .collect(),
        }
    }
}
