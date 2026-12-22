//! Cutting walls the part stands over, as those of a groove in its sides
//! are, with a cutter wider than its neck.
//!
//! No tool comes down onto such walls. The cutter comes down beside all
//! that stands, feeds in under the part at depth, goes round, feeds out
//! again the same way and only then lifts.

use bedev_math::{Portable, P3};
use bedev_path::{Contact, Path, SetupId, ToolId};
use bedev_stock::{Inside, Stock};
use bedev_surface::{Extrude, ToolSide};
use bedev_tool::{Kind, Silhouette, Tool};

use crate::curved::clear_between;
use crate::outline::{bounds, grid, off_edge};
use crate::side::{fits_between, holds, lead_from, pass_round};
use crate::{flat_end, levels, moves, positive, top, Direction, End, OpsError, Pass, Steps, EPS};

/// What is thinner than this and the chord tolerance, in millimetres, is
/// not counted as standing beside walls: the chords a pass is written as
/// leave a skin as thick as they lie off their arc, and no pass is made
/// for it. The part is found over a tool's neck where it is deeper in it
/// than this.
const SKIN: f64 = 0.01;

/// Half the way through a cell from corner to corner, in cells: no point
/// is farther from the centre of the cell that holds it.
const HALF_CELL: f64 = 0.8661;

/// How many places round the neck are looked at for the part.
const ROUND_NECK: usize = 16;

/// A path that cuts walls the part stands over, with a cutter wider than
/// its neck.
///
/// At each level the tool comes straight down at a place beside all that
/// stands, feeds straight in to the pass, goes round the walls with its
/// side on them as [`crate::side`] does, feeds straight back out to where
/// it came down and lifts from there. Nothing but its cutter goes under
/// the part, and it never lifts there.
///
/// The way in is a `lead` long, in millimetres, and leaves the pass as
/// `side_led`'s does. A lead from whose end the tool cannot come down
/// clear of the stock is refused. With none it is as short as puts the
/// tool its `lift` clear of everything beside it, to within a cell of
/// the stock. Either is where a pass of `side` starts, or where no way in
/// is found there, at the first corner of the pass after it from which
/// one is.
///
/// What stands beside the walls between their two ends may reach farther
/// from them than the tool is to take across at a time. With a
/// `stepover`, in millimetres, the tool goes round that far off the pass,
/// and as far again, as many times as leaves it no more than the stepover
/// to take each time, the farthest first. Each time round begins on the
/// way in. Where the outline turns inward, or the tool is inside it, the
/// times round lie no farther apart than the tool's radius. With no
/// stepover it goes round once, at the walls.
///
/// The walls are cut from their high end to their low in levels, evenly
/// deep and as few as leaves none deeper than the stepdown. The cutter
/// takes its own thickness in the first, so one thicker than the stepdown
/// is refused. So is one thicker than the walls are high, which would cut
/// into the part over them.
///
/// Walls with a round at their foot larger than the stock to leave are
/// refused as [`crate::side_led`] refuses them: such a cutter's corner is
/// sharp.
///
/// `finished` is the signed distance to the finished part, negative
/// inside it. Where the part over the walls stands out from them as far
/// as the tool's neck, the path is refused. What else of the tool above
/// its cutter touches something is for checking to find.
#[allow(clippy::too_many_arguments)]
pub fn side_under(
    walls: &Extrude,
    tool: &Tool,
    stock: &Stock,
    finished: &dyn Fn(P3) -> f64,
    how: &Pass,
    stepover: Option<f64>,
    chord: Option<f64>,
    lead: Option<f64>,
    direction: Direction,
    setup: SetupId,
    id: ToolId,
) -> Result<Path, OpsError> {
    let (end, leave, [cutter, neck_dia, neck_len]) =
        sound(walls, tool, how, stepover, chord, lead)?;
    let r = end.r;
    let (low, high) = (walls.low(), walls.high());
    let tall = high - low;
    let count = levels(tall, how.stepdown, tool)?.len();
    // Where the tip is at each level: the cutter's top at the walls' high
    // end for the first, and the tip at their low end for the last.
    let tips: Vec<f64> = (1..=count)
        .map(|k| {
            if k == count {
                low
            } else {
                low + (tall - cutter) * (count - k) as f64 / (count - 1) as f64
            }
        })
        .collect();

    let off = r + leave;
    let pass = pass_round(walls, off, chord, direction)?;
    let neck = Neck {
        radius: neck_dia / 2.0,
        top: low + cutter + neck_len,
        off,
    };
    neck.clears(walls, &pass, finished, stock.cell(), direction)?;

    let deep = reaches(walls, stock).ok_or(OpsError::NothingStands)?;
    let deep = deep - leave - SKIN - chord.unwrap_or(0.0);
    if deep <= 0.0 {
        return Err(OpsError::NothingStands);
    }
    // The times round, the one at the walls first.
    let mut rounds = vec![pass];
    if let Some(stepover) = stepover {
        let outside = walls.tool_side() == ToolSide::Outside;
        let apart = if outside && walls.is_convex() {
            stepover
        } else {
            stepover.min(r)
        };
        let times = (deep / apart).ceil().max(1.0) as usize;
        for k in 1..times {
            match pass_round(walls, off + k as f64 * apart, chord, direction) {
                Ok(round) => rounds.push(round),
                // Nowhere is so far inside the walls: the rounds nearer
                // them reach all there is.
                Err(OpsError::NoRoom) => break,
                Err(e) => return Err(e),
            }
        }
    }

    let column = Column::of(&Silhouette::of(tool));
    let led = led_in(
        walls,
        stock,
        &column,
        &mut rounds,
        off,
        lead,
        how.lift,
        direction,
    )?;
    let down = led.down;
    for (k, round) in rounds.iter().enumerate() {
        fits_between(walls, round, (k == 0).then_some(led.far), |foot| {
            r + end.clears(foot, 0.0)
        })?;
    }

    // How high the stock stands over everywhere the tool goes.
    let reach = off_farthest(walls, &rounds) + r;
    let outline = walls.true_outline();
    let (lo, hi) = outline.bounds();
    let (lo, hi) = (
        [lo[0].min(led.far[0]) - reach, lo[1].min(led.far[1]) - reach],
        [hi[0].max(led.far[0]) + reach, hi[1].max(led.far[1]) + reach],
    );
    let start = rounds[0][0];
    let over = grid(lo, hi, stock.cell()).filter(|&uv| {
        (side_of(walls, uv) >= 0.0 && outline.off(uv) <= reach) || off_edge(uv, led.far, start) <= r
    });
    let travel = low + top(walls, low, stock, over).max(tall) + how.lift;

    let mut path = Steps {
        on: walls,
        steps: Vec::new(),
    };
    for tip in tips {
        path.go(down, travel);
        path.cut(down, tip, Contact::Face, how.plunge);
        let mut at = down;
        for round in rounds.iter().rev() {
            for &corner in round.iter().chain(&round[..1]) {
                if apart(at, corner) > EPS {
                    path.cut(corner, tip, Contact::Flank, how.feed);
                    at = corner;
                }
            }
        }
        path.cut(down, tip, Contact::Flank, how.feed);
        path.go(down, travel);
    }
    Ok(Path {
        setup,
        tool: id,
        steps: path.steps,
    })
}

/// How far two points are from each other.
fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    (dx * dx + dy * dy).sqrt()
}

/// How far a point is from the walls' own loop on the tool's side of it,
/// negative on the other.
fn side_of(walls: &Extrude, uv: [f64; 2]) -> f64 {
    let depth = walls.true_outline().depth(uv);
    match walls.tool_side() {
        ToolSide::Inside => depth,
        ToolSide::Outside => -depth,
    }
}

/// The farthest from the walls any corner of these passes is.
fn off_farthest(walls: &Extrude, rounds: &[Vec<[f64; 2]>]) -> f64 {
    let outline = walls.true_outline();
    rounds
        .iter()
        .flatten()
        .map(|&uv| outline.off(uv))
        .fold(0.0, f64::max)
}

/// The box round the blank, seen along the walls' axis.
fn across_blank(walls: &Extrude, stock: &Stock) -> ([f64; 2], [f64; 2]) {
    let (lo, hi) = stock.blank().bounds();
    let corners: Vec<[f64; 2]> = (0..8)
        .map(|corner| {
            let c = [0, 1, 2].map(|a| if corner >> a & 1 == 0 { lo[a] } else { hi[a] });
            walls.locate(P3::new(c[0], c[1], c[2])).0
        })
        .collect();
    bounds(&corners)
}

/// How far from the walls what stands beside them reaches, between their
/// two ends and within the space on the tool's side of them. `None` when
/// nothing stands there.
///
/// The stock's cells say how far to within a cell, and points over that
/// last cell, at most a cell apart, say where between it ends.
fn reaches(walls: &Extrude, stock: &Stock) -> Option<f64> {
    let outline = walls.true_outline();
    let cell = stock.cell();
    let mut farthest: Option<f64> = None;
    let space = |p: P3| walls.distance_tool_side(p);
    stock.material_inside(&space, &mut |inside| {
        let mut take = |p: P3| {
            let off = outline.off(walls.locate(p).0);
            farthest = Some(farthest.map_or(off, |f| f.max(off)));
        };
        match inside {
            Inside::Cell { centre, .. } => take(centre),
            Inside::Cube { min, cells } => {
                for i in 0..cells {
                    for j in 0..cells {
                        for k in 0..cells {
                            take(stock.cell_centre(min[0] + i, min[1] + j, min[2] + k));
                        }
                    }
                }
            }
        }
    });
    let mut farthest = farthest?;
    let (lo, hi) = across_blank(walls, stock);
    let most = farthest + 2.0 * HALF_CELL * cell;
    let middle = 0.5 * (walls.low() + walls.high());
    for uv in grid(lo, hi, cell) {
        let off = outline.off(uv);
        if off > farthest
            && off <= most
            && walls.distance_tool_side(walls.at(uv, middle)) < 0.0
            && stands_beside(walls, stock, uv)
        {
            farthest = off;
        }
    }
    Some(farthest)
}

/// Whether anything stands at a place between the heights of the walls'
/// two ends, a skin's thickness short of each.
fn stands_beside(walls: &Extrude, stock: &Stock, uv: [f64; 2]) -> bool {
    let short = SKIN.min(0.25 * (walls.high() - walls.low()));
    let mut h = walls.high() - short;
    while h >= walls.low() + short {
        let d = stock.distance_at(walls.at(uv, h));
        if d <= EPS {
            return true;
        }
        h -= d.max(short);
    }
    false
}

/// A tool's neck beside walls: its radius, how high its top is over the
/// walls' plane at the lowest level, and how far from the walls the
/// tool's axis goes.
struct Neck {
    radius: f64,
    top: f64,
    off: f64,
}

impl Neck {
    /// Whether the part over the walls keeps clear of the neck all along
    /// a pass. Refused where it does not, at the place it stands out from
    /// the walls the farthest of those found.
    fn clears(
        &self,
        walls: &Extrude,
        pass: &[[f64; 2]],
        finished: &dyn Fn(P3) -> f64,
        cell: f64,
        direction: Direction,
    ) -> Result<(), OpsError> {
        let (from, to) = (walls.high() + 5.0 * SKIN, self.top - 5.0 * SKIN);
        if from > to {
            return Ok(());
        }
        let heights = [from, 0.5 * (from + to), to];
        // How far from the walls the part over them reaches through a
        // point in it, along the direction away from them.
        let depth = |uv: [f64; 2], away: [f64; 2], h: f64| {
            let in_part =
                |t: f64| finished(walls.at([uv[0] + away[0] * t, uv[1] + away[1] * t], h)) < 0.0;
            let (mut inside, mut outside) = (0.0, cell);
            while in_part(outside) && outside < 4.0 * self.off {
                inside = outside;
                outside += cell;
            }
            for _ in 0..48 {
                let mid = 0.5 * (inside + outside);
                if in_part(mid) {
                    inside = mid;
                } else {
                    outside = mid;
                }
            }
            let at = [uv[0] + away[0] * inside, uv[1] + away[1] * inside];
            (walls.true_outline().off(at), walls.at(at, h))
        };
        let mut worst: Option<(f64, P3)> = None;
        for i in 0..pass.len() {
            let (a, b) = (pass[i], pass[(i + 1) % pass.len()]);
            let length = apart(a, b);
            if length <= EPS {
                continue;
            }
            // Away from the walls, which a climb cut keeps on its right.
            let way = if direction == Direction::Climb {
                1.0
            } else {
                -1.0
            };
            let away = [-(b[1] - a[1]) / length * way, (b[0] - a[0]) / length * way];
            let places = (length / cell).ceil().max(1.0) as usize;
            for k in 0..places {
                let t = k as f64 / places as f64;
                let c = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                for turn in 0..ROUND_NECK {
                    let angle = std::f64::consts::TAU * turn as f64 / ROUND_NECK as f64;
                    let (s, o) = angle.psin_cos();
                    // The first of them straight towards the walls.
                    let to = [-away[0] * o + away[1] * s, -away[1] * o - away[0] * s];
                    let rim = [c[0] + to[0] * self.radius, c[1] + to[1] * self.radius];
                    for h in heights {
                        if finished(walls.at(rim, h)) >= -SKIN {
                            continue;
                        }
                        let (deep, at) = depth(rim, away, h);
                        if worst.is_none_or(|(most, _)| deep > most) {
                            worst = Some((deep, at));
                        }
                    }
                }
            }
        }
        match worst {
            None => Ok(()),
            Some((depth, at)) => Err(OpsError::Overhang {
                depth,
                clears: self.off - self.radius,
                at,
            }),
        }
    }
}

/// The room a tool needs to come straight down to a place: at each height
/// above where its tip ends, as wide as the widest of it that passes
/// there.
struct Column {
    /// How far above the tip, and the radius from there up.
    rungs: Vec<(f64, f64)>,
}

impl Column {
    fn of(tool: &Silhouette) -> Column {
        let mut heights = tool.rung_heights();
        heights.push(0.0);
        heights.sort_by(f64::total_cmp);
        let mut widest: f64 = 0.0;
        let rungs = heights
            .into_iter()
            .map(|h| {
                widest = widest.max(tool.radius_at(h));
                (h, widest)
            })
            .collect();
        Column { rungs }
    }

    /// The widest of it.
    fn radius(&self) -> f64 {
        self.rungs.last().map_or(0.0, |&(_, r)| r)
    }

    /// Whether nothing stands within `by` of the tool's way down to a
    /// place, its tip ending at the walls' low end.
    fn clear(&self, walls: &Extrude, stock: &Stock, at: [f64; 2], by: f64) -> bool {
        let solid = |p: P3| {
            let (uv, h) = walls.locate(p);
            let (rho, above) = (apart(uv, at), h - walls.low());
            self.rungs
                .iter()
                .map(|&(from, r)| (rho - r - by).max(from - above))
                .fold(f64::INFINITY, f64::min)
        };
        let mut clear = true;
        stock.material_inside(&solid, &mut |_| clear = false);
        clear
    }
}

/// The way in to the passes round walls.
struct Led {
    /// Where the tool comes down and lifts.
    down: [f64; 2],
    /// The farthest place on the way in from the walls: where the tool
    /// comes down, or where a time round begins beyond it.
    far: [f64; 2],
}

/// Finds the way in, and begins each time round on it: `rounds` are given
/// the one at the walls first and each closed, and come back begun where
/// the way in meets them.
#[allow(clippy::too_many_arguments)]
fn led_in(
    walls: &Extrude,
    stock: &Stock,
    column: &Column,
    rounds: &mut [Vec<[f64; 2]>],
    off: f64,
    lead: Option<f64>,
    lift: f64,
    direction: Direction,
) -> Result<Led, OpsError> {
    let outline = walls.true_outline();
    let cell = stock.cell();
    // The stock's cells are looked at by their centres, so within this of
    // the tool anything that touches it is seen.
    let seen = HALF_CELL * cell;
    let (lo, hi) = across_blank(walls, stock);
    let farthest = apart(lo, hi) + column.radius() + lift + seen;
    let wide = column.rungs[0].1;
    let pass = rounds[0].clone();
    let mut tried: Option<[f64; 2]> = None;
    for first in 0..pass.len() {
        if tried.is_some_and(|t| apart(t, pass[first]) < wide) {
            continue;
        }
        tried = Some(pass[first]);
        let mut begun = pass.clone();
        begun.rotate_left(first);
        let start = begun[0];
        let one = lead_from(&begun, 1.0, direction == Direction::Climb);
        let away = [one[0] - start[0], one[1] - start[1]];
        let on = |far: f64| [start[0] + away[0] * far, start[1] + away[1] * far];
        // Where the way in meets each other time round.
        let met: Option<Vec<(f64, Vec<[f64; 2]>)>> = rounds[1..]
            .iter()
            .map(|round| begun_on(round, start, away))
            .collect();
        let Some(met) = met else {
            continue;
        };
        let beyond = met.iter().map(|m| m.0).fold(0.0, f64::max);
        let open = |far: f64| clear_between(&[outline], on(far), start, off);
        let down = match lead {
            Some(lead) => {
                let fits = open(lead.max(beyond)) && column.clear(walls, stock, on(lead), seen);
                fits.then_some(lead)
            }
            None => (1..)
                .map(|k| k as f64 * cell)
                .take_while(|&far| far <= farthest + cell && open(far.max(beyond)))
                .find(|&far| far >= beyond && column.clear(walls, stock, on(far), lift.max(seen))),
        };
        let Some(down) = down else {
            continue;
        };
        rounds[0] = begun;
        for (round, (_, begun)) in rounds[1..].iter_mut().zip(met) {
            *round = begun;
        }
        return Ok(Led {
            down: on(down),
            far: on(down.max(beyond)),
        });
    }
    Err(OpsError::NoWayDown { lead })
}

/// A closed pass begun where the way from `start` along `away` first
/// meets it, with how far along that way that is. `None` when it does
/// not.
fn begun_on(round: &[[f64; 2]], start: [f64; 2], away: [f64; 2]) -> Option<(f64, Vec<[f64; 2]>)> {
    // How far along the way a point is, and how far to its left.
    let along = |p: [f64; 2]| (p[0] - start[0]) * away[0] + (p[1] - start[1]) * away[1];
    let left = |p: [f64; 2]| (p[1] - start[1]) * away[0] - (p[0] - start[0]) * away[1];
    let n = round.len();
    let mut nearest: Option<(f64, usize)> = None;
    for i in 0..n {
        let (a, b) = (round[i], round[(i + 1) % n]);
        let (la, lb) = (left(a), left(b));
        // Where the edge meets the way, if it crosses it or ends on it.
        let far = if la.abs() <= EPS {
            along(a)
        } else if lb.abs() > EPS && (la > 0.0) != (lb > 0.0) {
            along(a) + (along(b) - along(a)) * la / (la - lb)
        } else {
            continue;
        };
        if far > EPS && nearest.is_none_or(|(least, _)| far < least) {
            nearest = Some((far, i));
        }
    }
    let (far, i) = nearest?;
    let mut begun = round.to_vec();
    begun.rotate_left(i);
    if left(begun[0]).abs() > EPS {
        // Between two corners: the pass gains one there.
        begun.rotate_left(1);
        let at = [start[0] + away[0] * far, start[1] + away[1] * far];
        begun.insert(0, at);
    }
    Some((far, begun))
}

/// What [`side_under`] refuses before it goes round the walls or looks
/// at the stock: a tool that is not a sound cutter on a neck, choices a
/// tool cannot move with, a round at the walls' foot, a chord tolerance
/// that is none, a stepover or a lead that is not one, and a cutter
/// thicker than the walls are high or than the stepdown. Gives the
/// tool's end, the stock to leave as a length, and the cutter's
/// thickness with its neck's diameter and length.
pub(crate) fn sound(
    walls: &Extrude,
    tool: &Tool,
    how: &Pass,
    stepover: Option<f64>,
    chord: Option<f64>,
    lead: Option<f64>,
) -> Result<(End, f64, [f64; 3]), OpsError> {
    let end = flat_end(tool)?;
    let r = end.r;
    let (Kind::TSlotCutter, Some(cutter), Some(neck_dia), Some(neck_len)) =
        (tool.kind, tool.flute_len, tool.neck_dia, tool.neck_len)
    else {
        return Err(OpsError::Tool(tool.kind));
    };
    let leave = moves(how.feed, how.plunge, how.lift, how.stepdown, how.leave)?;
    if end.clears(walls.foot(), leave) > 0.0 {
        let (corner, foot) = (end.corner, walls.foot());
        return Err(OpsError::Foot { corner, foot });
    }
    holds(chord, r)?;
    if stepover.is_some_and(|s| !(positive(s) && s <= 2.0 * r + EPS)) {
        return Err(OpsError::Stepover);
    }
    if lead.is_some_and(|lead| !positive(lead)) {
        return Err(OpsError::Lead);
    }
    let tall = walls.high() - walls.low();
    if cutter > tall + EPS {
        return Err(OpsError::Thick {
            cutter,
            walls: tall,
        });
    }
    if cutter > how.stepdown + EPS {
        return Err(OpsError::Bite {
            cutter,
            stepdown: how.stepdown,
        });
    }
    Ok((end, leave, [cutter, neck_dia, neck_len]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::side;
    use crate::tests::{by_level, endmill, findings, l_shape, leaning};
    use bedev_path::Motion;
    use bedev_stock::Blank;
    use bedev_surface::{Edge, Outline};

    const CHORD: f64 = 0.05;

    const HOW: Pass = Pass {
        feed: 300.0,
        plunge: 200.0,
        lift: 3.0,
        stepdown: 4.0,
        leave: None,
    };

    /// A cutter 24 across and 4 thick on a neck 8 across and 20 long: its
    /// neck is 8 from the walls it cuts.
    fn cutter() -> Tool {
        Tool {
            flute_len: Some(4.0),
            neck_dia: Some(8.0),
            neck_len: Some(20.0),
            shank_dia: Some(10.0),
            ..Tool::new(Kind::TSlotCutter, 24.0)
        }
    }

    /// A 40 by 28 outline about the origin, its corners rounded to 6.
    fn rounded() -> Outline {
        let ccw = |centre| Edge::Arc { centre, ccw: true };
        Outline::new(
            vec![
                [-14.0, -14.0],
                [14.0, -14.0],
                [20.0, -8.0],
                [20.0, 8.0],
                [14.0, 14.0],
                [-14.0, 14.0],
                [-20.0, 8.0],
                [-20.0, -8.0],
            ],
            vec![
                Edge::Line,
                ccw([14.0, -8.0]),
                Edge::Line,
                ccw([14.0, 8.0]),
                Edge::Line,
                ccw([-14.0, 8.0]),
                Edge::Line,
                ccw([-14.0, -8.0]),
            ],
        )
        .expect("an outline")
    }

    /// Walls on a frame that leans, from 0 to `high` above its plane.
    fn walls(outline: Outline, high: f64, side: ToolSide) -> Extrude {
        let (origin, u, v) = leaning();
        Extrude::of(origin, u, v, outline, 0.0, high, side).expect("walls")
    }

    /// A round blank about the walls' axis, from 6 under the walls to 6
    /// over them, so that it stands over both of their ends.
    fn blank(walls: &Extrude, radius: f64) -> Stock {
        let blank = Blank::Cylinder {
            base: walls.at([0.0, 0.0], -6.0),
            axis: walls.axis(),
            radius,
            height: walls.high() + 12.0,
        };
        Stock::new(blank, Some(0.5)).expect("stock")
    }

    /// The blank less the space beside the walls.
    fn part(walls: &Extrude, stock: &Stock) -> impl Fn(P3) -> f64 {
        let (walls, blank) = (walls.clone(), stock.blank().clone());
        move |p| blank.distance(p).max(-walls.distance_tool_side(p))
    }

    /// The choices of one path that differ from case to case.
    #[derive(Clone, Copy)]
    struct Asked {
        how: Pass,
        stepover: Option<f64>,
        lead: Option<f64>,
        direction: Direction,
    }

    const ASKED: Asked = Asked {
        how: HOW,
        stepover: None,
        lead: None,
        direction: Direction::Climb,
    };

    fn cut(walls: &Extrude, tool: &Tool, stock: &Stock, asked: Asked) -> Result<Path, OpsError> {
        side_under(
            walls,
            tool,
            stock,
            &part(walls, stock),
            &asked.how,
            asked.stepover,
            Some(CHORD),
            asked.lead,
            asked.direction,
            SetupId(0),
            ToolId(8),
        )
    }

    /// Checks a path against the part and gives the stock it leaves: it
    /// gouges nothing, moves through no material without cutting, takes
    /// its neck and its shank through none, and comes down and lifts only
    /// where nothing stood beside it.
    fn sound(walls: &Extrude, tool: &Tool, stock: &Stock, path: &Path) -> Stock {
        let sil = Silhouette::of(tool);
        let part = part(walls, stock);
        assert_eq!(findings(&part, tool, stock, path), vec![]);
        let body = bedev_verify::check_body(&part, stock, &sil, path, 0.01).expect("checked");
        assert_eq!(body.touches, vec![]);
        assert!(walls.axis().z < 0.95, "the frame leans");
        let column = Column::of(&sil);
        let mut down = None;
        for pair in path.steps.windows(2) {
            let (a, b) = (
                walls.locate(pair[0].pose.tip),
                walls.locate(pair[1].pose.tip),
            );
            assert_eq!(pair[1].pose.axis, walls.axis());
            if (a.1 - b.1).abs() > 1e-9 {
                assert!(apart(a.0, b.0) < 1e-9, "up and down the axis alone");
                assert!(column.clear(walls, stock, a.0, 0.0), "beside the stock");
                assert!(*down.get_or_insert(a.0) == a.0 || apart(down.unwrap(), a.0) < 1e-9);
            } else if b.1 > walls.high() {
                assert!(apart(a.0, b.0) < 1e-9, "travel is over one place");
            } else {
                assert!(matches!(pair[1].motion, Motion::Cut { .. }));
            }
        }
        stock.cut(&sil, path).expect("cut")
    }

    /// How many of the places a hair inside the space beside the walls
    /// still hold material, of those `reached` says the tool gets to.
    fn left(walls: &Extrude, stock: &Stock, reached: impl Fn([f64; 2]) -> bool) -> usize {
        let (lo, hi) = across_blank(walls, stock);
        let mut left = 0;
        for uv in grid(lo, hi, 0.4) {
            if side_of(walls, uv) < CHORD + 0.02 || !reached(uv) {
                continue;
            }
            for k in 0..=12 {
                let h = 0.02 + (walls.high() - 0.04) * f64::from(k) / 12.0;
                left += usize::from(stock.distance_at(walls.at(uv, h)) < -1e-6);
            }
        }
        left
    }

    #[test]
    fn a_groove_is_cut_whole_under_the_part_and_nothing_else_is() {
        let walls = walls(rounded(), 6.0, ToolSide::Outside);
        // The blank's round is 4 to 12 from the walls where the pass
        // goes, so the neck is clear of it nowhere the part stands out 8.
        let stock = blank(&walls, 27.0);
        let ways = [
            (Direction::Climb, Some(5.0)),
            (Direction::Conventional, None),
        ];
        for (direction, stepover) in ways {
            let asked = Asked {
                stepover,
                direction,
                ..ASKED
            };
            let narrow = Tool {
                neck_dia: Some(3.0),
                shank_dia: Some(3.0),
                dia: 30.0,
                ..cutter()
            };
            let path = cut(&walls, &narrow, &stock, asked).expect("path");
            let after = sound(&walls, &narrow, &stock, &path);
            assert_eq!(left(&walls, &after, |_| true), 0);
            // Over the walls and under them the blank is whole.
            for uv in grid([-18.0, -18.0], [18.0, 18.0], 1.5) {
                for h in [-0.05, 6.05] {
                    assert!(after.distance_at(walls.at(uv, h)) < -0.01);
                }
            }
            let heights: Vec<f64> = by_level(&path, |p| walls.locate(p).1)
                .iter()
                .map(|l| l.0)
                .collect();
            // The cutter's top at the high end, then its tip at the
            // low: 4 and then no more than the 2 that are left.
            assert_eq!(heights.len(), 2);
            assert!((heights[0] - 2.0).abs() < 1e-9 && heights[1].abs() < 1e-9);
        }
    }

    #[test]
    fn walls_that_turn_inward_are_cut_to_the_corner_the_tool_cannot_reach() {
        let walls = walls(Outline::polygon(l_shape()), 6.0, ToolSide::Outside);
        let stock = blank(&walls, 19.0);
        let tool = Tool {
            dia: 40.0,
            neck_dia: Some(6.0),
            shank_dia: Some(6.0),
            ..cutter()
        };
        for stepover in [None, Some(4.0)] {
            let path = cut(&walls, &tool, &stock, Asked { stepover, ..ASKED }).expect("path");
            let after = sound(&walls, &tool, &stock, &path);
            // The L turns inward at the origin, and the round tool leaves
            // what is in the corner there.
            let open = |uv: [f64; 2]| uv[0] < 0.0 || uv[1] < 0.0;
            assert_eq!(left(&walls, &after, open), 0);
            assert!(left(&walls, &after, |_| true) > 0);
        }
    }

    #[test]
    fn with_a_stepover_the_tool_goes_round_from_the_outside_in() {
        let walls = walls(rounded(), 4.0, ToolSide::Outside);
        let stock = blank(&walls, 26.0);
        let tool = Tool {
            dia: 30.0,
            neck_dia: Some(3.0),
            shank_dia: Some(3.0),
            ..cutter()
        };
        let deep = reaches(&walls, &stock).expect("stands");
        // Over the middle of the long sides the blank's round is 26 out
        // and the walls 14.
        assert!((11.9..=12.0 + 1e-9).contains(&deep), "{deep}");
        let offs = |stepover: Option<f64>| {
            let path = cut(&walls, &tool, &stock, Asked { stepover, ..ASKED }).expect("path");
            // Every distance from the walls the tool goes round at: each
            // has many steps at it, and the way in has one or two.
            let mut at: Vec<(i64, usize)> = Vec::new();
            for step in &path.steps {
                let off = walls.true_outline().off(walls.locate(step.pose.tip).0);
                let key = (off * 5.0).round() as i64;
                match at.last_mut() {
                    Some((last, n)) if *last == key => *n += 1,
                    _ => at.push((key, 1)),
                }
            }
            at.retain(|&(_, n)| n > 5);
            at.iter().map(|a| a.0 as f64 / 5.0).collect::<Vec<f64>>()
        };
        assert_eq!(offs(None), [15.0]);
        assert_eq!(offs(Some(12.0)), [15.0]);
        assert_eq!(offs(Some(6.0)), [21.0, 15.0]);
        assert_eq!(offs(Some(5.0)), [25.0, 20.0, 15.0]);
        assert_eq!(offs(Some(4.0)), [23.0, 19.0, 15.0]);
    }

    #[test]
    fn the_levels_take_no_more_than_the_stepdown_and_no_more_than_the_cutter() {
        let tool = Tool {
            dia: 30.0,
            neck_dia: Some(3.0),
            shank_dia: Some(3.0),
            ..cutter()
        };
        for (high, stepdown, count) in [(4.0, 4.0, 1), (4.0, 9.0, 1), (6.0, 5.0, 2), (11.0, 4.0, 3)]
        {
            let walls = walls(rounded(), high, ToolSide::Outside);
            let stock = blank(&walls, 24.0);
            let how = Pass { stepdown, ..HOW };
            let path = cut(&walls, &tool, &stock, Asked { how, ..ASKED }).expect("path");
            let heights: Vec<f64> = by_level(&path, |p| walls.locate(p).1)
                .iter()
                .map(|l| l.0)
                .collect();
            assert_eq!(heights.len(), count);
            assert!((heights[0] + 4.0 - high).abs() < 1e-9, "under the high end");
            assert!(heights[count - 1].abs() < 1e-9, "at the low end");
            for pair in heights.windows(2) {
                let takes = pair[0] - pair[1];
                assert!(takes > 0.0 && takes <= stepdown.min(4.0) + 1e-9);
            }
        }
    }

    #[test]
    fn a_groove_in_the_wall_of_a_bore_is_cut_from_inside_it() {
        let (origin, u, v) = leaning();
        let bore = Extrude::of(
            origin,
            u,
            v,
            Outline::circle([0.0, 0.0], 18.0),
            -7.0,
            13.0,
            ToolSide::Inside,
        )
        .expect("a bore");
        let groove = walls(Outline::circle([0.0, 0.0], 22.0), 6.0, ToolSide::Inside);
        let whole = blank(&groove, 30.0);
        let mill = endmill(20.0);
        let opened = side(
            &bore,
            &mill,
            &whole,
            &Pass {
                stepdown: 30.0,
                ..HOW
            },
            Some(CHORD),
            Direction::Climb,
            SetupId(0),
            ToolId(1),
        )
        .expect("opened");
        let stock = whole.cut(&Silhouette::of(&mill), &opened).expect("cut");
        let finished = |p: P3| {
            whole
                .blank()
                .distance(p)
                .max(-groove.distance_tool_side(p))
                .max(-bore.distance_tool_side(p))
        };
        let plan = |lead: Option<f64>| {
            side_under(
                &groove,
                &cutter(),
                &stock,
                &finished,
                &HOW,
                Some(2.5),
                Some(CHORD),
                lead,
                Direction::Climb,
                SetupId(0),
                ToolId(8),
            )
        };
        for lead in [None, Some(10.0)] {
            let path = plan(lead).expect("path");
            assert_eq!(findings(&finished, &cutter(), &stock, &path), vec![]);
            let sil = Silhouette::of(&cutter());
            let body = bedev_verify::check_body(&finished, &stock, &sil, &path, 0.01);
            assert_eq!(body.expect("checked").touches, vec![]);
            let after = stock.cut(&sil, &path).expect("cut");
            assert_eq!(left(&groove, &after, |_| true), 0);
        }
        // Four off the groove's wall is the bore's, and the cutter's rim
        // would come down on it.
        assert_eq!(
            plan(Some(3.0)),
            Err(OpsError::NoWayDown { lead: Some(3.0) })
        );
    }

    #[test]
    fn the_tool_comes_down_its_lift_clear_of_the_stock_or_a_stated_lead_away() {
        let walls = walls(rounded(), 4.0, ToolSide::Outside);
        let stock = blank(&walls, 21.0);
        let deep = |path: &Path| {
            let (uv, _) = walls.locate(path.steps[0].pose.tip);
            apart(uv, [0.0, 0.0]) - 12.0 - 21.0
        };
        let far = |path: &Path| {
            apart(walls.locate(path.steps[0].pose.tip).0, {
                let cuts = path.steps[2].pose.tip;
                walls.locate(cuts).0
            })
        };
        for lift in [1.0, 3.0, 8.0] {
            let how = Pass { lift, ..HOW };
            let path = cut(&walls, &cutter(), &stock, Asked { how, ..ASKED }).expect("path");
            let clear = deep(&path);
            let cell = stock.cell();
            assert!(
                clear >= lift - cell && clear <= lift + 3.0 * cell,
                "{clear}"
            );
        }
        let lead = Some(17.5);
        let path = cut(&walls, &cutter(), &stock, Asked { lead, ..ASKED }).expect("path");
        assert!((far(&path) - 17.5).abs() < 1e-9);
        // A blank that stands out 2 and more all the way round.
        let wide = blank(&walls, 23.0);
        let lead = Some(1.0);
        let narrow = Tool {
            neck_dia: Some(3.0),
            shank_dia: Some(3.0),
            ..cutter()
        };
        assert_eq!(
            cut(&walls, &narrow, &wide, Asked { lead, ..ASKED }),
            Err(OpsError::NoWayDown { lead })
        );
    }

    #[test]
    fn stock_to_leave_is_left_on_the_walls_and_nothing_is_then_left_to_come_to() {
        let walls = walls(rounded(), 6.0, ToolSide::Outside);
        let stock = blank(&walls, 21.0);
        let how = Pass {
            leave: Some(0.5),
            ..HOW
        };
        let path = cut(&walls, &cutter(), &stock, Asked { how, ..ASKED }).expect("path");
        let after = sound(&walls, &cutter(), &stock, &path);
        // Beside the middle of the long side, where the blank is 7 out.
        for (off, stands) in [(0.45, true), (0.55, false), (6.5, false)] {
            let p = walls.at([0.0, -14.0 - off], 3.0);
            assert_eq!(after.distance_at(p) < 0.0, stands, "{off}");
        }
        assert_eq!(
            cut(&walls, &cutter(), &after, Asked { how, ..ASKED }),
            Err(OpsError::NothingStands)
        );
        let path = cut(&walls, &cutter(), &after, ASKED).expect("path");
        let bare = sound(&walls, &cutter(), &after, &path);
        assert_eq!(left(&walls, &bare, |_| true), 0);
    }

    #[test]
    fn a_tool_that_cannot_do_it_is_refused_with_why() {
        let grooved = walls(rounded(), 6.0, ToolSide::Outside);
        let stock = blank(&grooved, 21.0);
        let refused =
            |tool: &Tool, asked: Asked| cut(&grooved, tool, &stock, asked).expect_err("refused");
        let with = |how: Pass| Asked { how, ..ASKED };
        let thick = Tool {
            flute_len: Some(6.5),
            ..cutter()
        };
        let how = Pass {
            stepdown: 8.0,
            ..HOW
        };
        let e = refused(&thick, with(how));
        assert_eq!(
            e,
            OpsError::Thick {
                cutter: 6.5,
                walls: 6.0
            }
        );
        assert!(e.to_string().contains("6.500") && e.to_string().contains("6.000"));
        let how = Pass {
            stepdown: 3.0,
            ..HOW
        };
        assert_eq!(
            refused(&cutter(), with(how)),
            OpsError::Bite {
                cutter: 4.0,
                stepdown: 3.0
            }
        );
        // A level deeper than the cutter is thick would leave a rib.
        let how = Pass {
            stepdown: 6.0,
            ..HOW
        };
        assert_eq!(
            refused(&cutter(), with(how)),
            OpsError::TooDeep {
                level: 6.0,
                cuts: 4.0
            }
        );
        for stepover in [0.0, -1.0, 24.5, f64::NAN] {
            let stepover = Some(stepover);
            assert_eq!(
                refused(&cutter(), Asked { stepover, ..ASKED }),
                OpsError::Stepover
            );
        }
        assert_eq!(
            refused(&endmill(10.0), ASKED),
            OpsError::Tool(Kind::Endmill)
        );
        // Such a cutter is never brought straight down onto walls.
        assert_eq!(
            side(
                &grooved,
                &cutter(),
                &stock,
                &HOW,
                Some(CHORD),
                Direction::Climb,
                SetupId(0),
                ToolId(8),
            ),
            Err(OpsError::Tool(Kind::TSlotCutter))
        );
    }

    #[test]
    fn a_part_that_stands_out_as_far_as_the_neck_is_refused_and_no_nearer_one_is() {
        let grooved = walls(rounded(), 6.0, ToolSide::Outside);
        // The blank's round stands out 7 over the middle of the long
        // sides, and that is the farthest.
        let stock = blank(&grooved, 21.0);
        let necked = |clears: f64| Tool {
            neck_dia: Some(24.0 - 2.0 * clears),
            shank_dia: Some(24.0 - 2.0 * clears),
            ..cutter()
        };
        assert!(cut(&grooved, &necked(7.05), &stock, ASKED).is_ok());
        let e = cut(&grooved, &necked(6.5), &stock, ASKED).expect_err("refused");
        let OpsError::Overhang { depth, clears, at } = e else {
            panic!("{e}");
        };
        assert!((depth - 7.0).abs() < 0.02, "{depth}");
        assert!((clears - 6.5).abs() < 1e-9);
        let (uv, h) = grooved.locate(at);
        assert!((grooved.true_outline().off(uv) - depth).abs() < 1e-9 && h > 6.0);
    }
}
