//! Cutting ruled walls with the tool's side laid along their rulings.

use std::f64::consts::PI;

use bedev_math::{Portable as _, P3, V3};
use bedev_path::{Contact, Path, Pose, SetupId, ToolId};
use bedev_stock::Stock;
use bedev_surface::{Edge, Outline, Piece, Ruled, ToolSide};
use bedev_tool::{Kind, Tool};

use crate::curved::clear_between;
use crate::side::holds;
use crate::{flat_end, levels, moves, positive, Direction, End, OpsError, Pass, Steps, EPS};

/// Two directions nearer than this, as the sine of the angle between
/// them, are one: a loop that turns through less at a corner goes
/// straight on there. A loop written to six places turns through as much
/// as a tenth of this where it is meant to go straight on, and a tool
/// that went straight on at a corner that turned through this much
/// would stand off the walls, or into them, by a millionth of its radius.
const SAME: f64 = 1e-6;

/// How many loops between the two an arc's radius is looked at on,
/// where two paired arcs turn through different angles.
const RADIUS_LOOKS: u32 = 32;

/// Two stations whose tips are nearer than this, with axes as near, are
/// one place: where a loop goes straight on from one piece to the next,
/// the end of the one and the start of the other.
const ONE_PLACE: f64 = 1e-6;

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn length(a: [f64; 2]) -> f64 {
    dot(a, a).sqrt()
}

/// One place the tool stands against the walls: laid along a ruling, its
/// axis `off` from it on the tool's side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Station {
    /// The piece of the loops the ruling leaves, and how far along it,
    /// from nought at its start to one at its end.
    pub(crate) piece: usize,
    pub(crate) along: f64,
    /// The ruling's low end.
    pub(crate) low: P3,
    /// The way along the ruling from its low end to its high end, of
    /// unit length: the tool's axis.
    pub(crate) axis: V3,
    /// Square to the ruling, toward the tool, of unit length.
    pub(crate) normal: V3,
    /// How far the tool's axis is from the ruling along `normal`.
    pub(crate) off: f64,
    /// How far the ruling rises above the low loop's plane for each
    /// millimetre along it: the cosine of how far it leans.
    rise: f64,
}

impl Station {
    /// The tool laid along the ruling `along` the way along `piece`,
    /// `off` from it along `normal`.
    fn on(walls: &Ruled, piece: usize, along: f64, normal: V3, off: f64) -> Station {
        let (low, high) = walls.ruling(piece, along);
        let axis = (high - low).unit().unwrap_or(walls.axis());
        Station {
            piece,
            along,
            low,
            axis,
            normal,
            off,
            rise: axis.dot(walls.axis()),
        }
    }

    /// The tool's pose with its end where the ruling is `height` above
    /// the low loop's plane, at that height or beyond either end.
    pub(crate) fn pose(&self, height: f64) -> Pose {
        Pose {
            tip: self.low + self.axis * (height / self.rise) + self.normal * self.off,
            axis: self.axis,
        }
    }

    /// The same station `by` farther from the walls.
    fn farther(&self, by: f64) -> Station {
        Station {
            off: self.off + by,
            ..*self
        }
    }

    /// Whether two stations stand the tool in one place.
    fn same(&self, other: &Station) -> bool {
        let (a, b) = (self.pose(0.0), other.pose(0.0));
        (a.tip - b.tip).length() <= ONE_PLACE && (a.axis - b.axis).length() <= ONE_PLACE
    }
}

/// How many chords an arc of radius `r` that turns through `sweep` is
/// written as, each spanning the same angle and none farther from the arc
/// than `chord`: chords that touch the arc and lie beyond it where
/// `beyond`, and chords that join points of it where not. None spans
/// half a turn or more.
fn chords(r: f64, sweep: f64, chord: f64, beyond: bool) -> u32 {
    let half = if beyond {
        (r / (r + chord)).clamp(-1.0, 1.0).pacos()
    } else if r > chord {
        (1.0 - chord / r).clamp(-1.0, 1.0).pacos()
    } else {
        PI
    };
    let least = (sweep / PI).floor() + 1.0;
    let parts = if half > 0.0 {
        (sweep / (2.0 * half) - 1e-9).ceil().max(least)
    } else {
        least
    };
    parts.min(f64::from(u32::MAX)) as u32
}

/// How much farther than `r` from an arc's centre the corners of its
/// chords that lie beyond it stand, when `parts` of them span `sweep`.
fn beyond(r: f64, sweep: f64, parts: u32) -> f64 {
    r * (1.0 / (sweep / (2.0 * f64::from(parts))).pcos() - 1.0)
}

/// The direction `share` of the way round from `from` to `to`, two
/// directions of unit length that turn through `angle` between them.
fn turned(from: V3, to: V3, angle: f64, share: f64) -> V3 {
    let sin = angle.psin();
    let (a, b) = (
        ((1.0 - share) * angle).psin() / sin,
        (share * angle).psin() / sin,
    );
    (from * a + to * b).unit().unwrap_or(to)
}

/// The radius of the circle through three points, without end where they
/// stand in a line.
fn through(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    let twice = cross(sub(b, a), sub(c, a)).abs();
    if twice == 0.0 {
        return f64::INFINITY;
    }
    length(sub(b, a)) * length(sub(c, b)) * length(sub(a, c)) / (2.0 * twice)
}

/// Where a pair of arcs is tightest between the two loops: the radius of
/// the arc of the loop between them there, and how high that loop is.
///
/// Where the two turn through the same angle, every loop between them
/// has an arc whose spoke is the share of the way between the two arcs'
/// spokes, so its radius is how far the straight line between those
/// spokes comes to nothing. Elsewhere the loop between is measured as
/// the walls measure it, by the arc through its piece's two ends and
/// middle, at many heights.
fn tightest(walls: &Ruled, piece: usize, low: &Piece, high: &Piece) -> (f64, f64) {
    let (Edge::Arc { centre: cl, .. }, Edge::Arc { centre: ch, .. }) = (low.edge, high.edge) else {
        return (f64::INFINITY, 0.0);
    };
    if (low.sweep() - high.sweep()).abs() <= 1e-12 {
        let (a, b) = (sub(low.from, cl), sub(high.from, ch));
        let e = sub(b, a);
        let ee = dot(e, e);
        let s = if ee > 0.0 {
            (-dot(a, e) / ee).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let near = [a[0] + e[0] * s, a[1] + e[1] * s];
        return (length(near), s * walls.height());
    }
    let mut least = (f64::INFINITY, 0.0);
    for k in 0..=RADIUS_LOOKS {
        let height = walls.height() * f64::from(k) / f64::from(RADIUS_LOOKS);
        let at = |along| walls.locate(walls.point(piece, along, height)).0;
        let r = through(at(0.0), at(0.5), at(1.0));
        if r < least.0 {
            least = (r, height);
        }
    }
    least
}

/// Whether the loops turn toward the tool at the corner where a piece
/// ends and the next begins, in both loops: `Some(true)` where the
/// corner points at the tool and the tool goes round it, `Some(false)`
/// where it points away and the tool cannot reach into it, and `None`
/// where the loops go straight on.
fn corner(walls: &Ruled, piece: usize) -> Option<bool> {
    let n = walls.pieces();
    let outside = walls.tool_side() == ToolSide::Outside;
    let mut points = None;
    for outline in [walls.low(), walls.high()] {
        let (arrives, leaves) = (
            outline.piece(piece).arrives(),
            outline.piece((piece + 1) % n).leaves(),
        );
        let turn = cross(arrives, leaves);
        if turn.abs() <= SAME && dot(arrives, leaves) > 0.0 {
            continue;
        }
        // A loop that runs counter-clockwise turns left at a corner that
        // points out of what it encloses.
        let at_tool = (turn > 0.0) == outside;
        points = Some(points.unwrap_or(true) && at_tool);
    }
    points
}

/// The way the tool stands off the ruling `along` the way along `piece`:
/// square to it, halfway between the way the walls face at its low end
/// and at its high end. Where the walls twist about the ruling the tool,
/// whose side lies along all of it, cannot be square to them at every
/// height; halfway, it turns from them by no more than half the twist at
/// either end.
fn facing(walls: &Ruled, piece: usize, along: f64) -> Option<V3> {
    let low = walls.normal(piece, along, 0.0)?;
    let high = walls.normal(piece, along, walls.height())?;
    (low + high).unit()
}

/// How much farther than `off` from the walls the tool stands at a corner
/// that points away from it, where `piece` ends and the next begins,
/// square to neither piece but halfway between, so that it is `off` from
/// both: `off` over the cosine of half the angle their normals turn
/// through there, less `off`, at whichever loop they turn through more.
/// Without end where they turn through half a turn.
fn away(walls: &Ruled, piece: usize, off: f64) -> f64 {
    let next = (piece + 1) % walls.pieces();
    [0.0, walls.height()]
        .into_iter()
        .map(|height| {
            match (
                walls.normal(piece, 1.0, height),
                walls.normal(next, 0.0, height),
            ) {
                (Some(from), Some(to)) if from.dot(to) > -1.0 => {
                    off * (1.0 / ((1.0 + from.dot(to)) / 2.0).sqrt() - 1.0)
                }
                _ => f64::INFINITY,
            }
        })
        .fold(0.0, f64::max)
}

/// The stations of one pass round the walls, `off` from them,
/// counter-clockwise seen along the walls' axis from the start of their
/// first piece. It does not come back to the first: the pass closes on
/// it.
///
/// Along a line the tool goes from the ruling at its start to the ruling
/// at its end in one move. Along an arc it goes in chords no farther from
/// it than `chord`, at the low loop and at the high loop. Beside an arc
/// that bulges toward the tool the chords touch the arc and lie beyond
/// it, the first carrying on from its start along the line that touches
/// it there and the last coming to its end: the corners between them
/// stand farther off by as much as keeps both ends' chords off the
/// walls. Beside an arc the tool is inside of, the chords join places
/// `off` from it. At a corner that points at the tool, the tool turns
/// about the ruling there, in chords that lie beyond the circle it turns
/// on in the same way.
fn stations(walls: &Ruled, off: f64, chord: Option<f64>) -> Result<Vec<Station>, OpsError> {
    let n = walls.pieces();
    let inside = walls.tool_side() == ToolSide::Inside;
    let normal = |piece: usize, along: f64| {
        // Walls that read have no piece without length.
        facing(walls, piece, along).ok_or(OpsError::NoRoom)
    };
    let station = |piece: usize, along: f64, push: f64| {
        Ok::<_, OpsError>(Station::on(
            walls,
            piece,
            along,
            normal(piece, along)?,
            off + push,
        ))
    };
    let mut out: Vec<Station> = Vec::new();
    let keep = |out: &mut Vec<Station>, s: Station| {
        if !out.last().is_some_and(|last| last.same(&s)) {
            out.push(s);
        }
    };
    // Whether the piece about to be gone along starts at a corner that
    // points away from the tool, where the tool already stands.
    let mut met = false;
    for i in 0..n {
        let start = out.len();
        let (low, high) = (walls.low().piece(i), walls.high().piece(i));
        match low.edge {
            Edge::Line => {
                keep(&mut out, station(i, 0.0, 0.0)?);
                keep(&mut out, station(i, 1.0, 0.0)?);
            }
            Edge::Arc { ccw, .. } => {
                // Seen along a ruling that leans, an arc is tighter and
                // shorter than it is in its loop's plane, and its chords
                // stand off it by as much as the square of the cosine
                // of the lean more.
                let lean = [0.0, 0.5, 1.0]
                    .map(|along| Station::on(walls, i, along, walls.axis(), 0.0).rise)
                    .into_iter()
                    .fold(1.0, f64::min);
                let seen = lean * lean;
                let chord = chord.ok_or(OpsError::Chord)? * seen;
                let (rl, rh) = (low.radius(), high.radius());
                let (sl, sh) = (low.sweep(), high.sweep());
                if ccw == inside {
                    // The tool is inside the arc.
                    let (least, height) = tightest(walls, i, &low, &high);
                    if off > least + EPS {
                        return Err(OpsError::InsideCorner {
                            radius: least,
                            needs: off,
                            at: walls.point(i, 0.5, height),
                        });
                    }
                    let (al, ah) = ((rl - off).max(0.0), (rh - off).max(0.0));
                    let parts = chords(al, sl, chord, false).max(chords(ah, sh, chord, false));
                    for k in 0..=parts {
                        keep(&mut out, station(i, f64::from(k) / f64::from(parts), 0.0)?);
                    }
                } else {
                    let (al, ah) = (rl + off, rh + off);
                    let parts = chords(al, sl, chord, true).max(chords(ah, sh, chord, true));
                    let push = beyond(al, sl, parts).max(beyond(ah, sh, parts)) / seen;
                    keep(&mut out, station(i, 0.0, 0.0)?);
                    for k in 0..parts {
                        let along = (f64::from(k) + 0.5) / f64::from(parts);
                        keep(&mut out, station(i, along, push)?);
                    }
                    keep(&mut out, station(i, 1.0, 0.0)?);
                }
            }
        }
        if met && out.len() > start {
            out.remove(start);
        }
        met = false;
        let next = (i + 1) % n;
        match corner(walls, i) {
            None => {}
            Some(false) => {
                // A corner that hardly turns, as where an arc fitted to a
                // model meets the piece beside it a little out of line,
                // is gone past standing off both pieces.
                let push = away(walls, i, off);
                if !chord.is_some_and(|chord| push <= chord) {
                    return Err(OpsError::InsideCorner {
                        radius: 0.0,
                        needs: off,
                        at: walls.ruling(next, 0.0).0,
                    });
                }
                let (from, to) = (normal(i, 1.0)?, normal(next, 0.0)?);
                let corner = Station::on(
                    walls,
                    i,
                    1.0,
                    (from + to).unit().unwrap_or(from),
                    off + push,
                );
                if next == 0 {
                    out.pop();
                    out[0] = corner;
                } else {
                    if let Some(end) = out.last_mut() {
                        *end = corner;
                    }
                    met = true;
                }
            }
            Some(true) => {
                let chord = chord.ok_or(OpsError::Chord)?;
                let (from, to) = (normal(i, 1.0)?, normal(next, 0.0)?);
                let angle = from.cross(to).length().patan2(from.dot(to));
                if angle > SAME {
                    let parts = chords(off, angle, chord, true);
                    let push = beyond(off, angle, parts);
                    let at = Station::on(walls, i, 1.0, from, off + push);
                    for k in 0..parts {
                        let share = (f64::from(k) + 0.5) / f64::from(parts);
                        keep(
                            &mut out,
                            Station {
                                normal: turned(from, to, angle, share),
                                ..at
                            },
                        );
                    }
                }
            }
        }
    }
    if out.len() > 1 && out[out.len() - 1].same(&out[0]) {
        out.pop();
    }
    Ok(out)
}

/// The closed pass round ruled walls, in the direction it is cut, from
/// the start of their first piece.
pub(crate) fn pass_along(
    walls: &Ruled,
    off: f64,
    chord: Option<f64>,
    direction: Direction,
) -> Result<Vec<Station>, OpsError> {
    let mut pass = stations(walls, off, chord)?;
    // A cutter turning clockwise climbs with the material on its right:
    // counter-clockwise inside walls, clockwise outside them.
    let counter_clockwise =
        (direction == Direction::Climb) == (walls.tool_side() == ToolSide::Inside);
    if !counter_clockwise {
        pass[1..].reverse();
    }
    Ok(pass)
}

/// Where a tool's axis, as a pose stands it, crosses the plane of the
/// loop `height` above the low loop's: its place in the low loop's frame.
fn crossing(walls: &Ruled, pose: &Pose, height: f64) -> [f64; 2] {
    let (_, at) = walls.locate(pose.tip);
    let rise = pose.axis.dot(walls.axis());
    walls
        .locate(pose.tip + pose.axis * ((height - at) / rise))
        .0
}

/// Whether the way in from `from` to `to`, two poses along one axis,
/// comes no nearer the walls at either loop than `to` is.
fn clear_way(walls: &Ruled, from: &Pose, to: &Pose) -> bool {
    [(walls.low(), 0.0), (walls.high(), walls.height())]
        .iter()
        .all(|(outline, height): &(&Outline, f64)| {
            let (a, b) = (crossing(walls, from, *height), crossing(walls, to, *height));
            clear_between(&[outline], a, b, outline.off(b))
        })
}

/// A path that cuts ruled walls with the tool's side laid along their
/// rulings.
///
/// The tool goes round the walls in one pass at each level. At each
/// place it stands along the ruling there, its axis the ruling's way from
/// the low loop to the high one, and its axis a radius from the ruling on
/// the tool's side, square to the walls halfway between the way they
/// face at the ruling's two ends: so its side lies along the ruling. With stock to leave it stands that much
/// farther off. A level is a height above the low loop's plane, and the
/// tool's end is where each ruling is at that height. The levels are
/// those of `side`: what stands where the tool goes, along the rulings
/// above their low ends, is cut from the top down, evenly, none deeper
/// along any ruling than the stepdown, the last with the tool's end at
/// the low loop. A path one of whose levels is longer along a ruling
/// than the tool's flutes are is refused.
///
/// Along a piece that is a line in both loops the tool goes from the
/// ruling at its start to the one at its end in one move. Along arcs it
/// goes in chords, by the angle the arcs turn through, as many as keep
/// every chord within `chord`, in millimetres, of the arc at both loops;
/// paired arcs that turn through different angles are gone along by the
/// same share of each. Chords beside an arc that bulges toward the tool
/// touch it and lie beyond it, and the corners between them stand off as
/// far as that takes. At a corner that points at the tool it turns about
/// the ruling there in the same way. A pass that goes round no corner
/// and along no arc needs no `chord`.
///
/// The tool's radius and the stock to leave must fit every inside corner
/// of the walls: an arc the tool is inside of may at no height between
/// the loops have a radius less than they come to, and a sharp corner
/// that points away from the tool is refused whatever the tool. A corner
/// that points away and turns so little that the tool, standing halfway
/// between square to the one side and to the other, is off both where it
/// stands no more than `chord` farther off is no sharp corner: the tool
/// stands there, once, between the two sides.
///
/// The tool comes down its own axis onto the start of the pass at the
/// plunge feed, and lifts from it to its travel height once the pass has
/// closed. With a `lead` it comes down and lifts that far from the start
/// instead, square to the walls on the tool's side, and feeds in to the
/// start and back out again. A lead the tool cannot come in from without
/// coming nearer the walls than at the start is refused.
///
/// Where a ruling leans along the walls as well as across them, the
/// tool's end, square to it, goes below the low loop's plane beside it.
/// Where the walls twist about a ruling between its ends, the tool, square
/// to them at neither end, is nearer them at both. Both are for checking
/// to find.
///
/// Only a flat-ended tool is planned for, and not a cutter on a neck.
#[allow(clippy::too_many_arguments)]
pub fn side_ruled(
    walls: &Ruled,
    tool: &Tool,
    stock: &Stock,
    how: &Pass,
    chord: Option<f64>,
    lead: Option<f64>,
    direction: Direction,
    setup: SetupId,
    id: ToolId,
) -> Result<Path, OpsError> {
    let (end, leave) = sound(tool, how, chord, lead)?;
    let r = end.r;
    let off = r + leave;
    let pass = pass_along(walls, off, chord, direction)?;
    let start = pass[0];
    let led = lead.map(|lead| start.farther(lead));
    if let Some(led) = led {
        if !clear_way(walls, &led.pose(0.0), &start.pose(0.0)) {
            return Err(OpsError::NoLead);
        }
    }

    let (stands, rise) = standing(walls, stock, &pass, led.as_ref(), r, chord.unwrap_or(0.0));
    if stands <= EPS {
        return Err(OpsError::NothingStands);
    }
    // The levels along the steepest ruling, which is the longest.
    let levels = levels(stands / rise, how.stepdown, tool)?;
    let travel = stands + how.lift;

    let mut path = Steps {
        on: walls,
        steps: Vec::new(),
    };
    for above in levels {
        let height = above * rise;
        let down = led.unwrap_or(start);
        path.go_to(down.pose(travel));
        path.cut_to(down.pose(height), Contact::Face, how.plunge);
        if led.is_some() {
            path.cut_to(start.pose(height), Contact::Flank, how.feed);
        }
        for station in pass[1..].iter().chain(&pass[..1]) {
            path.cut_to(station.pose(height), Contact::Flank, how.feed);
        }
        if led.is_some() {
            path.cut_to(down.pose(height), Contact::Flank, how.feed);
        }
        path.go_to(down.pose(travel));
    }
    Ok(Path {
        setup,
        tool: id,
        steps: path.steps,
    })
}

/// How high above the low loop's plane the stock stands where the tool
/// goes, measured up the rulings, and the least any ruling looked at
/// rises for each millimetre along it.
///
/// What stands is looked for over the band the tool's end sweeps beside
/// the walls: from the stock to leave out to the tool's far side, and as
/// far again as chords that lie beyond an arc stand off, at places no
/// farther apart than the stock's cells along both loops and round each
/// corner the tool turns about; and along the way in, a radius either
/// side of it. At each place the stock's top is found up the ruling
/// there.
fn standing(
    walls: &Ruled,
    stock: &Stock,
    pass: &[Station],
    led: Option<&Station>,
    r: f64,
    chord: f64,
) -> (f64, f64) {
    let cell = stock.cell();
    let mut most: f64 = 0.0;
    let mut rise: f64 = 1.0;
    let mut look = |low: P3, axis: V3, across: V3, from: f64, width: f64| {
        let up = axis.dot(walls.axis());
        rise = rise.min(up);
        let count = (width / cell).ceil().max(1.0) as usize;
        for j in 0..count {
            let p = low + across * (from + width * (j as f64 + 0.5) / count as f64);
            let top = stock.top_above(p, axis);
            if top > 0.0 {
                most = most.max(walls.locate(p).1 + top * up);
            }
        }
    };
    let leave = pass[0].off - r;
    let width = 2.0 * r + chord;
    for i in 0..walls.pieces() {
        let (low, high) = (walls.low().piece(i), walls.high().piece(i));
        let count = (low.length().max(high.length()) / cell).ceil().max(1.0) as usize;
        for k in 0..=count {
            let along = k as f64 / count as f64;
            let Some(normal) = facing(walls, i, along) else {
                continue;
            };
            let s = Station::on(walls, i, along, normal, 0.0);
            look(s.low, s.axis, s.normal, leave, width);
        }
    }
    // Round the corners the tool turns about: between two stations on
    // one ruling.
    for (a, b) in pass.iter().zip(pass.iter().skip(1).chain(&pass[..1])) {
        if (a.low - b.low).length() > ONE_PLACE {
            continue;
        }
        let angle = a
            .normal
            .cross(b.normal)
            .length()
            .patan2(a.normal.dot(b.normal));
        let count = (angle * (leave + width) / cell).ceil().max(1.0) as usize;
        for k in 0..=count {
            let normal = turned(a.normal, b.normal, angle, k as f64 / count as f64);
            look(a.low, a.axis, normal, leave, width);
        }
    }
    if let Some(led) = led {
        let start = pass[0];
        let side = start.normal.cross(start.axis);
        let count = ((led.off - start.off) / cell).ceil().max(1.0) as usize;
        for k in 0..=count {
            let out = start.off + (led.off - start.off) * k as f64 / count as f64;
            let low = start.low + start.normal * out + side * -r;
            look(low, start.axis, side, 0.0, 2.0 * r);
        }
    }
    (most, rise)
}

/// What [`side_ruled`] refuses before it goes along the walls or looks
/// at the stock: a tool that is not sound, has no flat end or is a
/// cutter on a neck, choices a tool cannot move with, a chord tolerance
/// that is none and a lead that is not positive. Gives the tool's end
/// and the stock to leave as a length.
pub(crate) fn sound(
    tool: &Tool,
    how: &Pass,
    chord: Option<f64>,
    lead: Option<f64>,
) -> Result<(End, f64), OpsError> {
    let end = flat_end(tool)?;
    if tool.kind == Kind::TSlotCutter {
        return Err(OpsError::Tool(tool.kind));
    }
    let leave = moves(how.feed, how.plunge, how.lift, how.stepdown, how.leave)?;
    holds(chord, end.r)?;
    if lead.is_some_and(|lead| !positive(lead)) {
        return Err(OpsError::Lead);
    }
    Ok((end, leave))
}

#[cfg(test)]
mod tests;
