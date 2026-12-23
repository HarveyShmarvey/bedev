//! Cutting a loop's walls with the tool's flank, in a pass round them at
//! each level.

use bedev_math::Portable;
use bedev_path::{Contact, Path, SetupId, Shifted, ToolId, Wear};
use bedev_stock::Stock;
use bedev_surface::{Extrude, Outline, Piece, ToolSide};
use bedev_tool::{Kind, Tool};

use crate::air::{kept_of, less_air, trimmed, Rapid};
use crate::approach::Approach;
use crate::curved::{clear_between, offset};
use crate::entry::{in_air, Descent, Entry};
use crate::outline::{deepest, from_nearest, grid, off_edge};
use crate::under::{reaches, SKIN};
use crate::{
    flat_end, levels, moves, positive, stands, steps_over, Direction, End, OpsError, Pass, Siding,
    Steps, EPS,
};

/// A path that cuts a loop's walls with the tool's flank.
///
/// A pass goes round the loop with the tool's side on the walls: its
/// centre a radius from them, on the tool's side. What stands above the
/// walls' low end where the tool goes is cut in levels from the top
/// down, evenly deep and none deeper than the stepdown, with one pass at
/// each and the tool's tip at the low end for the last. The path is
/// refused when one level is deeper than the flutes are long, and not
/// because the walls are higher than that: a shank or a holder that then
/// touches something is for checking to find.
///
/// With stock to leave the pass stays that far off the walls, its centre
/// a radius and the stock to leave from them. The tip still goes to the
/// walls' low end.
///
/// The pass runs a radius off each edge of the outline. At a corner that
/// points away from the tool it has a corner of its own. Round a corner
/// that points at the tool it goes on an arc of the tool's radius about
/// the corner, written as chords that lie beyond the arc and no farther
/// from it than `chord`, in millimetres. Every corner points at a tool
/// outside the loop, and the corners where the outline turns inward point
/// at a tool inside it.
///
/// Beside an arc of the outline the pass goes on an arc about the same
/// centre, a radius nearer it or farther from it, written as chords no
/// farther from that arc than `chord` and on the side of it away from
/// the walls. The chords end on one circle about the centre: on the
/// pass's arc where the tool is inside the outline's, and as far beyond
/// it as makes them touch it where the tool is outside. An arc the tool
/// is inside of and wider than is no part of the pass. A pass that goes
/// round no corner and along no arc needs no `chord`.
///
/// Outside an outline with straight edges that never turns inward the
/// pass starts a radius off the outline's first point, square to the
/// edge that leaves it.
/// Otherwise it starts at its corner nearest the outline's first point.
///
/// At each level the tool comes straight down the tool axis onto the
/// start, at the plunge feed, and lifts to its travel height from it
/// once the pass has closed.
///
/// Where the walls stand too near each other for the tool to pass, no
/// one pass follows the whole of them, and none is planned.
///
/// Only a flat-ended tool is planned for, and not a cutter wider than its
/// neck, which comes to walls from beside them: [`crate::side_under`].
#[allow(clippy::too_many_arguments)]
pub fn side(
    walls: &Extrude,
    tool: &Tool,
    stock: &Stock,
    how: &Pass,
    chord: Option<f64>,
    direction: Direction,
    setup: SetupId,
    id: ToolId,
) -> Result<Path, OpsError> {
    side_led(walls, tool, stock, how, chord, None, direction, setup, id)
}

/// Whether a chord tolerance, where one is stated, is one a tool of
/// radius `r` can go round a corner with. One too small to change the
/// radius it is added to is none.
pub(crate) fn holds(chord: Option<f64>, r: f64) -> Result<(), OpsError> {
    if chord.is_some_and(|c| !(positive(c) && r + c > r)) {
        return Err(OpsError::Chord);
    }
    Ok(())
}

/// Whether walls have an outline with straight edges that never turns
/// inward.
fn plain(walls: &Extrude) -> bool {
    walls.is_convex() && !walls.has_arc()
}

/// Whether a pass beside walls goes round no corner and along no arc.
fn sharp(walls: &Extrude) -> bool {
    plain(walls) && walls.tool_side() == ToolSide::Inside
}

/// The closed pass a tool's centre makes round walls, `off` from them on
/// the tool's side, in the direction it is cut and from where it starts.
pub(crate) fn pass_round(
    walls: &Extrude,
    off: f64,
    chord: Option<f64>,
    direction: Direction,
) -> Result<Vec<[f64; 2]>, OpsError> {
    let outline = walls.true_outline();
    if sharp(walls) && deepest(outline.corners()) <= off + EPS {
        return Err(OpsError::NoRoom);
    }
    // Counter-clockwise.
    let mut passes = offset(outline, off, walls.tool_side(), chord)?;
    let mut pass = match (passes.pop(), passes.is_empty()) {
        (None, _) => return Err(OpsError::NoRoom),
        (Some(pass), true) => pass,
        (Some(_), false) => return Err(OpsError::Parted),
    };
    // Set out from an outline that never turns inward, the pass already
    // starts square off the first point.
    if !(plain(walls) && walls.tool_side() == ToolSide::Outside) {
        pass = from_nearest(pass, outline.corners()[0]);
    }
    // A cutter turning clockwise climbs with the material on its right:
    // counter-clockwise inside walls, clockwise outside them.
    let counter_clockwise =
        (direction == Direction::Climb) == (walls.tool_side() == ToolSide::Inside);
    if !counter_clockwise {
        pass[1..].reverse();
    }
    Ok(pass)
}

/// Where a pass's lead stands: `lead` from the pass's start, square to
/// the pass and away from the walls. `left` says whether away from the
/// walls is to the left of the way the pass is cut.
///
/// Where the pass starts at a corner of its own, square to it is midway
/// between square to the move that arrives and square to the move that
/// leaves.
pub(crate) fn lead_from(pass: &[[f64; 2]], lead: f64, left: bool) -> [f64; 2] {
    let n = pass.len();
    // The unit direction square to the move between two points, away
    // from the walls.
    let square = |a: [f64; 2], b: [f64; 2]| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        let way = if left { 1.0 } else { -1.0 };
        [-dy / len * way, dx / len * way]
    };
    let (arrives, leaves) = (square(pass[n - 1], pass[0]), square(pass[0], pass[1]));
    let mid = [arrives[0] + leaves[0], arrives[1] + leaves[1]];
    let len = (mid[0] * mid[0] + mid[1] * mid[1]).sqrt();
    let away = if len > EPS {
        [mid[0] / len, mid[1] / len]
    } else {
        leaves
    };
    [pass[0][0] + away[0] * lead, pass[0][1] + away[1] * lead]
}

/// How far a point is on the side of a bounding loop that the space on
/// the tool's side of walls is on: outside a loop that stands in that
/// space, inside the loop the walls stand inside. Negative on the other
/// side.
fn room(walls: &Extrude, bound: usize, uv: [f64; 2]) -> f64 {
    let standing = walls.less().len();
    match walls.bounding().nth(bound) {
        Some(outline) if bound < standing => -outline.depth(uv),
        Some(outline) => outline.depth(uv),
        None => f64::INFINITY,
    }
}

/// Where along the straight way between two points a tool's axis has
/// the least room from a bounding loop of walls.
fn tightest(walls: &Extrude, bound: usize, a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    /// How many places along the way are looked at first.
    const PLACES: usize = 64;
    /// How many times the stretch about the tightest of them is narrowed.
    const NARROWED: usize = 48;
    let on = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    let at = |t: f64| room(walls, bound, on(t));
    let mut best = 0;
    for k in 1..=PLACES {
        if at(k as f64 / PLACES as f64) < at(best as f64 / PLACES as f64) {
            best = k;
        }
    }
    let (mut lo, mut hi) = (
        best.saturating_sub(1) as f64 / PLACES as f64,
        (best + 1).min(PLACES) as f64 / PLACES as f64,
    );
    for _ in 0..NARROWED {
        let (third, two) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
        if at(third) <= at(two) {
            hi = two;
        } else {
            lo = third;
        }
    }
    on(0.5 * (lo + hi))
}

/// Whether a tool fits between walls and the loops that bound the space
/// on the tool's side of them: those that stand in it and the one the
/// walls stand inside. They are walls of the part as well, so the tool's
/// axis, going round the closed `pass` and along the way in from `led`,
/// may come no nearer any of them than `needs` says for the radius of the
/// round at its foot, which is nothing where it has none: how wide the
/// tool is about its axis where it is widest beside them, and as much
/// more as keeps it out of the round.
///
/// A tool that does not fit is refused for the loop it comes nearest,
/// with the place on its way where that is, at the walls' high end, and
/// how wide the gap is there and would have to be: no more than from the
/// walls to that place and on to the loop, and from the walls to the
/// tool's axis and on by `needs`.
pub(crate) fn fits_between(
    walls: &Extrude,
    pass: &[[f64; 2]],
    led: Option<[f64; 2]>,
    needs: impl Fn(f64) -> f64,
) -> Result<(), OpsError> {
    let own = walls.true_outline();
    // The moves of the pass, and the way in before them.
    let ways = || {
        let round = (0..pass.len()).map(|i| (pass[i], pass[(i + 1) % pass.len()]));
        led.map(|from| (from, pass[0])).into_iter().chain(round)
    };
    // The least room from a bounding loop, with which loop and which
    // way: how near the way comes to it, or less than nothing where the
    // way is beyond it.
    let mut worst: Option<(f64, usize, [f64; 2], [f64; 2])> = None;
    for (bound, (outline, foot)) in walls.bounding_feet().enumerate() {
        let needs = needs(foot);
        for (a, b) in ways() {
            let near = apart(outline, a, b);
            let room = if room(walls, bound, a) < 0.0 || room(walls, bound, b) < 0.0 {
                room(walls, bound, a).min(room(walls, bound, b)).min(-near)
            } else {
                near
            };
            if room < needs - EPS && worst.is_none_or(|(least, ..)| room - needs < least) {
                worst = Some((room - needs, bound, a, b));
            }
        }
    }
    let Some((_, bound, a, b)) = worst else {
        return Ok(());
    };
    let uv = tightest(walls, bound, a, b);
    let from_walls = own.off(uv);
    let needs = walls
        .bounding_feet()
        .nth(bound)
        .map_or(0.0, |(_, f)| needs(f));
    Err(OpsError::Gap {
        bound,
        at: walls.at(uv, walls.high()),
        gap: from_walls + room(walls, bound, uv).max(0.0),
        needs: from_walls + needs,
    })
}

/// How near the straight way between two points comes to an outline:
/// nothing where it crosses or touches it.
fn apart(outline: &Outline, a: [f64; 2], b: [f64; 2]) -> f64 {
    if a == b {
        return outline.off(a);
    }
    let way = Piece::line(a, b);
    outline
        .pieces()
        .map(|piece| piece.apart(&way))
        .fold(f64::INFINITY, f64::min)
}

/// A path that cuts a loop's walls with the tool's flank as `side` does,
/// led in and out.
///
/// With no `lead` the path is `side`'s. With one, in millimetres, the
/// tool does not come down onto the pass's start. At each level it comes
/// straight down that far from the start, square to the pass and on the
/// side away from the walls, feeds straight in to the start, cuts the
/// pass, feeds straight back out to where it came down, and lifts from
/// there. Where the pass starts at a corner of its own, the lead lies
/// midway between square to the move that arrives and square to the move
/// that leaves.
///
/// The way in must keep the tool's centre its radius and the stock to
/// leave from the walls. A lead that does not, as inside walls nearer
/// each other than the lead is long, is refused.
///
/// Where loops bound the space on the tool's side of the walls, the tool
/// must fit between the walls and each of them, along the pass and along
/// the way in: its centre no nearer one than its radius. Walls it does
/// not fit beside are refused, as [`OpsError::Gap`] says. The stock to
/// leave is left on the walls and not on the loops that bound them.
///
/// Where the walls have a round at their foot, a tool whose corner is as
/// large as the round cuts it to its form, and a larger one leaves what
/// it does not reach. A tool with a sharp or a smaller corner would cut
/// into the round, since a pass goes round at the walls down to their low
/// end. It is refused with the radius of each, unless the stock to leave
/// makes up the difference. A round at the foot of a wall that bounds the
/// space needs a tool with a smaller corner to stay as much farther from
/// that wall.
///
/// What stands where the tool comes down and along the way in is cut in
/// the same levels as the pass, and is counted with what stands along
/// the pass.
#[allow(clippy::too_many_arguments)]
pub fn side_led(
    walls: &Extrude,
    tool: &Tool,
    stock: &Stock,
    how: &Pass,
    chord: Option<f64>,
    lead: Option<f64>,
    direction: Direction,
    setup: SetupId,
    id: ToolId,
) -> Result<Path, OpsError> {
    side_passes(
        walls,
        tool,
        stock,
        how,
        &Siding::ONCE,
        chord,
        lead,
        direction,
        setup,
        id,
    )
}

/// How far apart the times round walls lie when a tool of radius `r`
/// takes no more than `stepover` across at a time: the stepover, and no
/// more than the tool's radius where the outline turns inward or the tool
/// is inside it, since there the times round a corner lie farther apart
/// than they do along its sides.
pub(crate) fn apart_round(walls: &Extrude, stepover: f64, r: f64) -> f64 {
    if walls.tool_side() == ToolSide::Outside && walls.is_convex() {
        stepover
    } else {
        stepover.min(r)
    }
}

/// The times a tool goes round walls to take what stands `deep` beyond
/// the pass at them, no more than `stepover` across at a time: the pass
/// at the walls first, `off` from them, and each after it as far again
/// from them as [`apart_round`] says. Where nowhere is so far inside the
/// walls as a time round would be, those nearer them reach all there is
/// and it is left out with every one beyond it. Where the walls stand too
/// near each other for one time round to follow the whole of them that
/// far out, it is refused, or with `as_far_as_goes` left out with every
/// one beyond it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn times_round(
    walls: &Extrude,
    pass: Vec<[f64; 2]>,
    off: f64,
    r: f64,
    deep: f64,
    stepover: f64,
    chord: Option<f64>,
    direction: Direction,
    as_far_as_goes: bool,
) -> Result<Vec<Vec<[f64; 2]>>, OpsError> {
    let apart = apart_round(walls, stepover, r);
    let times = (deep / apart).ceil().max(1.0) as usize;
    let mut rounds = vec![pass];
    for k in 1..times {
        match pass_round(walls, off + k as f64 * apart, chord, direction) {
            Ok(round) => rounds.push(round),
            Err(OpsError::NoRoom) => break,
            Err(OpsError::Parted) if as_far_as_goes => break,
            Err(e) => return Err(e),
        }
    }
    Ok(rounds)
}

/// How many times as far along a time round as across to it the tool
/// goes on its way there from the one before, where it can. Going
/// straight across, the tool would meet the stock it steps into over
/// nearly its whole width.
const ALONG: f64 = 8.0;

/// A time round walls begun where the way to it from `from`, a place on
/// the time round before, ends: `ALONG` times `apart` along it past its
/// point nearest `from`, in the direction it is cut, so that the tool
/// steps across on a slant. Where that way would bring the tool nearer
/// the walls than `near`, as far from them as this time round goes, it
/// ends half as far along, and half as far again, and at last straight
/// across. A way straight across that brings the tool nearer the walls
/// than `off`, where the pass at them goes, is refused.
fn stepped_to(
    outline: &Outline,
    round: &[[f64; 2]],
    from: [f64; 2],
    apart: f64,
    near: f64,
    off: f64,
) -> Result<Vec<[f64; 2]>, OpsError> {
    let n = round.len();
    let side = |i: usize| (round[i], round[(i + 1) % n]);
    let long = |i: usize| {
        let (a, b) = side(i);
        (b[0] - a[0]).phypot(b[1] - a[1])
    };
    let whole: f64 = (0..n).map(long).sum();
    // The side nearest `from`, and how far along it its nearest point is.
    let mut nearest = (f64::INFINITY, 0, 0.0);
    for i in 0..n {
        let (a, b) = side(i);
        let (e, w) = ([b[0] - a[0], b[1] - a[1]], [from[0] - a[0], from[1] - a[1]]);
        let len2 = e[0] * e[0] + e[1] * e[1];
        let t = if len2 > 0.0 {
            ((w[0] * e[0] + w[1] * e[1]) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let away = (w[0] - e[0] * t).phypot(w[1] - e[1] * t);
        if away < nearest.0 {
            nearest = (away, i, t * long(i));
        }
    }
    let (_, first, gone) = nearest;
    // The time round begun `ahead` along it past that point.
    let begun = |ahead: f64| {
        let (mut i, mut left) = (first, gone + ahead);
        while left > long(i) {
            left -= long(i);
            i = (i + 1) % n;
        }
        let (a, b) = side(i);
        let t = if long(i) > 0.0 { left / long(i) } else { 0.0 };
        let at = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        let apart_from = |p: [f64; 2]| (p[0] - at[0]).phypot(p[1] - at[1]);
        let mut begun = Vec::with_capacity(n + 1);
        if apart_from(b) > EPS {
            begun.push(at);
        }
        begun.extend((1..=n).map(|k| round[(i + k) % n]));
        if apart_from(a) <= EPS {
            begun.pop();
        }
        begun
    };
    let mut ahead = (ALONG * apart).min(0.25 * whole);
    while ahead > 0.5 * apart {
        let round = begun(ahead);
        if clear_between(&[outline], from, round[0], near) {
            return Ok(round);
        }
        ahead *= 0.5;
    }
    let round = begun(0.0);
    if clear_between(&[outline], from, round[0], off) {
        Ok(round)
    } else {
        Err(OpsError::NoWayAcross)
    }
}

/// A path that cuts a loop's walls with the tool's flank as [`side_led`]
/// does, and with what `more` states: in several times round at each
/// level, with spring passes, by a way down other than a plunge, and
/// short of the floor. With nothing stated there the path is `side_led`'s,
/// pose for pose.
///
/// With a `stepover` the tool takes what stands beside the walls in
/// several times round at each level, the farthest from the walls first
/// and the last at the walls, [`apart_round`] apart, so that none takes
/// more across than the stepover. How far from the walls that stock
/// stands is the `width` stated. With none it is read from the stock, as
/// far from the walls as anything stands between the heights of their two
/// ends within the space on the tool's side of them, and the tool goes
/// round as far out as it can: no farther than it fits beside a loop that
/// bounds that space, or than one time round follows the whole of the
/// walls. The tool feeds
/// from where one time round closes to where the next starts, on a slant
/// where it can, as [`stepped_to`] says, and a way there that would cut
/// the walls is refused.
///
/// With `spring` the pass at the walls is gone round that many times more
/// at each level, at the same place, before the tool leaves it.
///
/// With an `entry` other than a plunge and no `lead`, the tool comes
/// down to each level as a pocket's does: straight down where all of its
/// end comes down in air, as the stock is when the path starts, and
/// otherwise by a ramp along the time round it is about to cut or down a
/// helix beside its start. A time round too short to ramp along is
/// refused, and so is a helix that does not fit. With a `lead` as well
/// the tool comes straight down at the lead's far end, and where that is
/// not in air the path is refused: it never comes straight down into
/// material when another way down was stated.
///
/// With a `lead` and several times round, the tool comes down a lead off
/// the start of the farthest, and feeds out a lead off the start of the
/// pass at the walls, where it lifts.
///
/// With stock to leave on the floor the tip stops that far above the
/// walls' low end, and what stands is counted and cut in levels from
/// there.
#[allow(clippy::too_many_arguments)]
pub fn side_passes(
    walls: &Extrude,
    tool: &Tool,
    stock: &Stock,
    how: &Pass,
    more: &Siding,
    chord: Option<f64>,
    lead: Option<f64>,
    direction: Direction,
    setup: SetupId,
    id: ToolId,
) -> Result<Path, OpsError> {
    let (path, _, _, _) = side_in_levels(
        walls, tool, stock, how, more, chord, lead, direction, setup, id,
    )?;
    Ok(path)
}

/// The path [`side_passes`] gives, without its levels that meet no
/// material in the stock, to within `tolerance`, in millimetres. The
/// tool stays down through all it goes round at a level, every time
/// round and every spring pass, so a level is left out whole or not at
/// all. With one left out the tool goes at its travel height from where
/// it lifted to where it next comes down, and where that would meet
/// material the level is kept. A path none of whose levels meets
/// material is given whole.
#[allow(clippy::too_many_arguments)]
pub fn side_less_air(
    walls: &Extrude,
    tool: &Tool,
    stock: &Stock,
    how: &Pass,
    more: &Siding,
    chord: Option<f64>,
    lead: Option<f64>,
    direction: Direction,
    setup: SetupId,
    id: ToolId,
    tolerance: f64,
) -> Result<Path, OpsError> {
    let (path, levels, _, _) = side_in_levels(
        walls, tool, stock, how, more, chord, lead, direction, setup, id,
    )?;
    Ok(less_air(stock, tool, path, &levels, tolerance))
}

/// The path [`side_less_air`] gives, without the stretches inside a
/// level that meet no material either: where the tool would go round in
/// air for longer than lifting, going over and coming down again takes,
/// it lifts along its axis from a pose of the level, goes at its travel
/// height and comes down its axis onto a later pose of it, at the plunge
/// feed. Beside each stretch that cuts, the tool's radius of the way
/// round in air is kept. Every pose kept is on the way [`side_passes`]
/// gives, a straight wall divided where a stretch begins or ends, and a move put in that would meet material is not put in. A spring
/// pass is gone round whole: it is there for what the tool left by
/// bending, which the stock does not show. The lift and the way over
/// are counted with `rapid`, or with none at the fastest feed of the
/// path, and the ways down and lifts as `approach` has them go once
/// [`crate::approached`] has divided them.
#[allow(clippy::too_many_arguments)]
pub fn side_trimmed(
    walls: &Extrude,
    tool: &Tool,
    stock: &Stock,
    how: &Pass,
    more: &Siding,
    chord: Option<f64>,
    lead: Option<f64>,
    direction: Direction,
    setup: SetupId,
    id: ToolId,
    tolerance: f64,
    rapid: Option<Rapid>,
    approach: Option<Approach>,
) -> Result<Path, OpsError> {
    let (path, levels, _, sprung) = side_in_levels(
        walls, tool, stock, how, more, chord, lead, direction, setup, id,
    )?;
    Ok(trimmed(
        stock, tool, path, &levels, &sprung, tolerance, how.plunge, rapid, approach,
    ))
}

/// A path that cuts a loop's walls as [`side_passes`] does, pose for
/// pose, with wear compensation said beside it for the pass at the walls
/// at each level, and its spring passes with it.
///
/// The shift comes on during the straight move that brings the tool to
/// that pass's start: the lead in, or with several times round the move
/// across from the time round before. It goes off during the lead out.
/// So it is on and off again at each level, and the times round farther
/// from the walls, the way down and the lift are made without it: a
/// control shifts the tool in one plane, and takes a move out of that
/// plane with the shift on badly or not at all.
///
/// The side is the one away from the walls, found from where the walls
/// stand beside the pass's first move, about the tool's axis there.
///
/// With no `lead` there is no straight move off the walls for the shift
/// to go off during, and the path is refused.
#[allow(clippy::too_many_arguments)]
pub fn side_worn(
    walls: &Extrude,
    tool: &Tool,
    stock: &Stock,
    how: &Pass,
    more: &Siding,
    chord: Option<f64>,
    lead: Option<f64>,
    direction: Direction,
    setup: SetupId,
    id: ToolId,
) -> Result<(Path, Vec<Wear>), OpsError> {
    worn_sound(walls, tool, how, more, chord, lead)?;
    let (path, _, at_walls, _) = side_in_levels(
        walls, tool, stock, how, more, chord, lead, direction, setup, id,
    )?;
    let worn = worn_at(walls, &path, &at_walls)?;
    Ok((path, worn))
}

/// The path [`side_worn`] gives, without its levels that meet no
/// material, as [`side_less_air`] leaves them out. A level left out
/// takes its wear compensation with it, and each that is kept has its
/// own, on and off during the same two moves, counted in the path as it
/// then is.
#[allow(clippy::too_many_arguments)]
pub fn side_worn_less_air(
    walls: &Extrude,
    tool: &Tool,
    stock: &Stock,
    how: &Pass,
    more: &Siding,
    chord: Option<f64>,
    lead: Option<f64>,
    direction: Direction,
    setup: SetupId,
    id: ToolId,
    tolerance: f64,
) -> Result<(Path, Vec<Wear>), OpsError> {
    worn_sound(walls, tool, how, more, chord, lead)?;
    let (path, levels, at_walls, _) = side_in_levels(
        walls, tool, stock, how, more, chord, lead, direction, setup, id,
    )?;
    let worn = worn_at(walls, &path, &at_walls)?;
    let kept = kept_of(stock, tool, &path, &levels, tolerance);
    Ok(worn_kept(path, &worn, &kept))
}

/// The stretches of a path that are kept, one after another, each from
/// its first step to past its last, with the wear compensation that
/// lies whole within one of them, counted in the path as it then is.
fn worn_kept(path: Path, worn: &[Wear], kept: &[(usize, usize)]) -> (Path, Vec<Wear>) {
    let mut steps = Vec::with_capacity(path.steps.len());
    let mut still = Vec::with_capacity(worn.len());
    for &(from, to) in kept {
        // A stretch's steps move together, so what was said of two of
        // them is said of the same two.
        let moved = |step: usize| step - from + steps.len();
        let within = worn.iter().filter(|w| from < w.on && w.off < to);
        still.extend(within.map(|w| Wear {
            on: moved(w.on),
            off: moved(w.off),
            side: w.side,
        }));
        steps.extend_from_slice(&path.steps[from..to]);
    }
    (Path { steps, ..path }, still)
}

/// Wear compensation for the pass at the walls at each level of a path:
/// on and off during the steps given for it, to the side away from the
/// walls.
fn worn_at(
    walls: &Extrude,
    path: &Path,
    at_walls: &[(usize, usize)],
) -> Result<Vec<Wear>, OpsError> {
    let mut worn = Vec::with_capacity(at_walls.len());
    for &(on, off) in at_walls {
        let side = away(walls, path, on).ok_or(OpsError::WearLead)?;
        worn.push(Wear { on, off, side });
    }
    Ok(worn)
}

/// What [`side_worn`] refuses before it goes round the walls or looks at
/// the stock: what [`side_passes`] does, and no lead.
pub(crate) fn worn_sound(
    walls: &Extrude,
    tool: &Tool,
    how: &Pass,
    more: &Siding,
    chord: Option<f64>,
    lead: Option<f64>,
) -> Result<(), OpsError> {
    sound(walls, tool, how, more, chord, lead)?;
    if lead.is_none() {
        return Err(OpsError::WearLead);
    }
    Ok(())
}

/// The side of the move from step `on` of a path to the step after it
/// that is away from walls the move cuts: the walls stand on the other.
/// Sides are told about the tool's axis at the step, seen from where it
/// points to. `None` where the path has no such move or it goes nowhere
/// across the axis.
fn away(walls: &Extrude, path: &Path, on: usize) -> Option<Shifted> {
    let (from, to) = (path.steps.get(on)?.pose, path.steps.get(on + 1)?.pose);
    let way = to.tip - from.tip;
    let left = from.axis.cross(way).unit()?;
    // A place a little to each side of the move's middle, nearer than
    // the walls are: the one nearer the walls is on their side.
    let middle = from.tip + way * 0.5;
    let outline = walls.true_outline();
    let beside = outline.off(walls.locate(middle).0);
    let off = |side: f64| outline.off(walls.locate(middle + left * (side * 0.5 * beside)).0);
    let (on_left, on_right) = (off(1.0), off(-1.0));
    if on_left == on_right {
        return None;
    }
    Some(if on_left < on_right {
        Shifted::Right
    } else {
        Shifted::Left
    })
}

/// A path in levels: the path, the step each level begins at, the two
/// steps the pass at the walls stands between at each level, and each
/// spring pass, from its first step to past its last.
type InLevels = (Path, Vec<usize>, Vec<(usize, usize)>, Vec<(usize, usize)>);

/// The path [`side_passes`] gives, the step each of its levels begins
/// at, and the steps the pass at the walls stands between at each level
/// where the tool is led: the step whose move brings the tool to that
/// pass's start, and the step whose move leads it out. With them, the
/// steps of each spring pass.
#[allow(clippy::too_many_arguments)]
fn side_in_levels(
    walls: &Extrude,
    tool: &Tool,
    stock: &Stock,
    how: &Pass,
    more: &Siding,
    chord: Option<f64>,
    lead: Option<f64>,
    direction: Direction,
    setup: SetupId,
    id: ToolId,
) -> Result<InLevels, OpsError> {
    let (end, leave) = sound(walls, tool, how, more, chord, lead)?;
    let r = end.r;
    // How far from the walls the tool's centre goes.
    let off = r + leave;
    let outline = walls.true_outline();
    let (lo, hi) = outline.bounds();
    let pass = pass_round(walls, off, chord, direction)?;
    // How far from the walls the tool's far side reaches along it.
    let chords = if sharp(walls) {
        0.0
    } else {
        chord.unwrap_or(0.0)
    };
    // The times round, the one at the walls first, and how far from it
    // the farthest is.
    let (rounds, wide) = match more.stepover {
        None => (vec![pass], 0.0),
        Some(stepover) => {
            let deep = match more.width {
                Some(width) => width - leave,
                None => reaches(walls, stock)
                    .map_or(0.0, |far| far - leave - SKIN - chord.unwrap_or(0.0)),
            };
            let apart = apart_round(walls, stepover, r);
            // Stock read from the stock is gone round as far out as the
            // tool can go: a time round it cannot go whole, or does not
            // fit beside a loop that bounds the walls' space, is left out
            // with every one beyond it. A width that is stated is gone
            // round whole or refused.
            let found = more.width.is_none();
            let mut rounds =
                times_round(walls, pass, off, r, deep, stepover, chord, direction, found)?;
            if found {
                let fits = |round: &Vec<[f64; 2]>| {
                    fits_between(walls, round, None, |foot| r + end.clears(foot, 0.0)).is_ok()
                };
                let fitting = 1 + rounds[1..].iter().take_while(|round| fits(round)).count();
                rounds.truncate(fitting);
            } else if (rounds.len() as f64) < (deep / apart).ceil() {
                return Err(OpsError::NoRoom);
            }
            // Each time round but the farthest begins where the way to
            // it from the one before ends.
            for k in (0..rounds.len() - 1).rev() {
                let near = off + k as f64 * apart;
                let from = rounds[k + 1][0];
                rounds[k] = stepped_to(outline, &rounds[k], from, apart, near, off)?;
            }
            let wide = (rounds.len() - 1) as f64 * apart;
            (rounds, wide)
        }
    };
    let pass = &rounds[0];
    let farthest = &rounds[rounds.len() - 1];
    let reach = leave + 2.0 * r + chords + wide;

    // Where the tool comes down, when it is led in, and where it lifts:
    // a lead off the start of the farthest time round, and a lead off the
    // start of the pass at the walls. A climb cut keeps the walls on the
    // tool's right, so away from them is to its left.
    let led = match lead {
        None => None,
        Some(lead) => {
            let left = direction == Direction::Climb;
            let (from, out) = (lead_from(farthest, lead, left), lead_from(pass, lead, left));
            if !clear_between(&[outline], from, farthest[0], off)
                || !clear_between(&[outline], out, pass[0], off)
            {
                return Err(OpsError::NoLead);
            }
            Some((from, out))
        }
    };
    let needs = |foot: f64| r + end.clears(foot, 0.0);
    fits_between(walls, pass, led.map(|(_, out)| out), needs)?;
    for k in 1..rounds.len() {
        // The time round, and the way from it to the next.
        fits_between(walls, &rounds[k], None, needs)?;
        fits_between(walls, &rounds[k - 1], Some(rounds[k][0]), needs)?;
    }
    if rounds.len() > 1 {
        fits_between(walls, farthest, led.map(|(from, _)| from), needs)?;
    }
    // How far from the walls the tool's end reaches on the way in.
    let led_reach = lead.map_or(0.0, |lead| off + wide + lead + r);
    let (start, last) = (farthest[0], pass[0]);
    let on_the_way_in = move |uv: [f64; 2]| {
        led.is_some_and(|(from, out)| {
            off_edge(uv, from, start) <= r || off_edge(uv, out, last) <= r
        })
    };

    // Everywhere the tool's end goes: the band from its near side, on
    // the walls or the stock to leave off them, to its far side, and
    // within a radius of the way in.
    let swept: Box<dyn Iterator<Item = [f64; 2]>> =
        match walls.tool_side() {
            ToolSide::Inside => Box::new(grid(lo, hi, stock.cell()).filter(move |&uv| {
                (leave..=reach).contains(&outline.depth(uv)) || on_the_way_in(uv)
            })),
            ToolSide::Outside => {
                let out = reach.max(led_reach);
                Box::new(
                    grid(
                        [lo[0] - out, lo[1] - out],
                        [hi[0] + out, hi[1] + out],
                        stock.cell(),
                    )
                    .filter(move |&uv| {
                        (leave..=reach).contains(&-outline.depth(uv)) || on_the_way_in(uv)
                    }),
                )
            }
        };
    // The height the tip goes down to.
    let low = match more.leave_floor {
        None => walls.low(),
        Some(above) => walls.low() + above,
    };
    let stands = stands(walls, low, stock, swept)?;
    let levels = levels(stands, how.stepdown, tool)?;
    let travel = low + stands + how.lift;

    let descent = Descent {
        on: walls,
        stock,
        entry: more.entry,
        walls: std::iter::once(outline).chain(walls.bounding()).collect(),
        first: off,
        r,
        chord,
        travel,
        feed: how.feed,
        plunge: how.plunge,
        open: None,
    };
    let spring = more.spring.unwrap_or(0);
    let mut path = Steps {
        on: walls,
        steps: Vec::new(),
    };
    // The height each level cuts down from.
    let mut top = low + stands;
    let mut begun = Vec::new();
    let mut at_walls = Vec::new();
    let mut sprung = Vec::new();
    for above in levels {
        let height = low + above;
        begun.push(path.steps.len());
        // Where the tool lifts.
        let up = led.map_or(pass[0], |(_, out)| out);
        match led {
            Some((from, _)) => {
                if more.entry != Entry::Plunge && !in_air(walls, stock, r, from, travel, height) {
                    return Err(OpsError::NoWayDown { lead });
                }
                path.go(from, travel);
                path.cut(from, height, Contact::Face, how.plunge);
                path.cut(farthest[0], height, Contact::Flank, how.feed);
            }
            None => {
                if !descent.arrive(&mut path, &[], farthest, top, height)? {
                    return Err(OpsError::NoRamp);
                }
            }
        }
        // The step that arrives at the start of the pass at the walls.
        let mut arrives = path.steps.len() - 1;
        for (k, round) in rounds.iter().enumerate().rev() {
            if k + 1 < rounds.len() {
                path.cut(round[0], height, Contact::Flank, how.feed);
            }
            if k == 0 {
                arrives = path.steps.len() - 1;
            }
            let times = if k == 0 { 1 + spring } else { 1 };
            for time in 0..times {
                let first = path.steps.len();
                for &corner in round[1..].iter().chain(&round[..1]) {
                    path.cut(corner, height, Contact::Flank, how.feed);
                }
                if time > 0 {
                    sprung.push((first, path.steps.len()));
                }
            }
        }
        if led.is_some() {
            path.cut(up, height, Contact::Flank, how.feed);
            at_walls.push((arrives, path.steps.len() - 1));
        }
        path.go(up, travel);
        top = height;
    }
    let path = Path {
        setup,
        tool: id,
        steps: path.steps,
    };
    Ok((path, begun, at_walls, sprung))
}

/// What [`side_passes`] refuses before it goes round the walls or looks
/// at the stock: a tool that is not sound, has no flat end or is a cutter
/// on a neck, choices a tool cannot move with, a corner tighter than the
/// round at the walls' foot, a chord tolerance that is none, a lead that
/// is not positive, a stepover that is not more than nothing or is wider
/// than the tool, a width that is not positive or has no stepover to be
/// taken by, no spring passes stated as a count, a way down whose own
/// numbers are not ones a tool can come down by, and stock to leave on
/// the floor that is less than nothing. Gives the tool's end and the
/// stock to leave on the walls as a length.
pub(crate) fn sound(
    walls: &Extrude,
    tool: &Tool,
    how: &Pass,
    more: &Siding,
    chord: Option<f64>,
    lead: Option<f64>,
) -> Result<(End, f64), OpsError> {
    let end = flat_end(tool)?;
    // A disc with teeth on its rim alone cannot come down onto the walls.
    if tool.kind == Kind::TSlotCutter {
        return Err(OpsError::Tool(tool.kind));
    }
    let leave = moves(how.feed, how.plunge, how.lift, how.stepdown, how.leave)?;
    if end.clears(walls.foot(), leave) > 0.0 {
        let (corner, foot) = (end.corner, walls.foot());
        return Err(OpsError::Foot { corner, foot });
    }
    holds(chord, end.r)?;
    if lead.is_some_and(|lead| !positive(lead)) {
        return Err(OpsError::Lead);
    }
    if more
        .stepover
        .is_some_and(|stepover| !steps_over(stepover, end))
    {
        return Err(OpsError::Stepover);
    }
    if more
        .width
        .is_some_and(|width| !positive(width) || more.stepover.is_none())
    {
        return Err(OpsError::Width);
    }
    if more.spring == Some(0) {
        return Err(OpsError::Spring);
    }
    more.entry.check(chord)?;
    if more
        .leave_floor
        .is_some_and(|leave| !(leave.is_finite() && leave >= 0.0))
    {
        return Err(OpsError::Leave);
    }
    Ok((end, leave))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outline::{depth_inside, distance_outside};
    use crate::tests::{
        by_level, deepest_bite, dumbbell, endmill, findings, l_shape, leaning, raised, round_blank,
        HOW,
    };
    use crate::{pocket, Cutting};
    use bedev_math::{Portable, P3, V3};
    use bedev_path::Motion;
    use bedev_surface::{Outline, Region};
    use bedev_tool::Silhouette;

    mod passes;
    mod worn;

    const PASS: Pass = Pass {
        feed: 800.0,
        plunge: 300.0,
        lift: 5.0,
        stepdown: 10.0,
        leave: None,
    };

    /// The chord tolerance the outside cases are cut with.
    const CHORD: f64 = 0.01;

    fn ids() -> (SetupId, ToolId) {
        (SetupId(0), ToolId(1))
    }

    fn outline() -> Vec<[f64; 2]> {
        vec![[-12.0, -8.0], [12.0, -8.0], [12.0, 8.0], [-12.0, 8.0]]
    }

    /// The walls of a 24 by 16 loop on a leaning frame, from 2 to 6 above
    /// its plane, and the floor at their low end.
    fn leaning_walls(tool_side: ToolSide) -> (Extrude, Region) {
        let (origin, u, v) = leaning();
        let walls = Extrude::new(origin, u, v, outline(), 2.0, 6.0, tool_side).expect("walls");
        let floor = Region::new(walls.at([0.0, 0.0], 2.0), u, v, outline()).expect("floor");
        (walls, floor)
    }

    /// The walls of a pocket 4 deep, in a blank the pocket has been
    /// cleared from to within half a millimetre of them.
    fn inside_case() -> (Extrude, Stock) {
        let (walls, floor) = leaning_walls(ToolSide::Inside);
        let (origin, u, v) = leaning();
        let short = vec![[-11.5, -7.5], [11.5, -7.5], [11.5, 7.5], [-11.5, 7.5]];
        let rough = Region::new(floor.at([0.0, 0.0], 0.0), u, v, short).expect("rough");
        assert_eq!(origin, walls.at([0.0, 0.0], 0.0));
        let blank = round_blank(&floor, 30.0, 8.0, 4.0);
        let tool = endmill(6.0);
        let (setup, id) = ids();
        let how = Cutting {
            stepover: HOW.stepover,
            feed: PASS.feed,
            plunge: PASS.plunge,
            lift: PASS.lift,
            stepdown: PASS.stepdown,
            leave: None,
            leave_wall: None,
        };
        let path = pocket(&rough, &tool, &blank, &how, Direction::Climb, setup, id).expect("rough");
        let stock = blank.cut(&Silhouette::of(&tool), &path).expect("cut");
        (walls, stock)
    }

    /// The walls of a boss 4 high, in a round blank a little wider than
    /// the boss, whose top is the boss's.
    fn outside_case() -> (Extrude, Stock) {
        let (walls, floor) = leaning_walls(ToolSide::Outside);
        (walls, round_blank(&floor, 16.0, 8.0, 4.0))
    }

    fn cases() -> [(Extrude, Stock); 2] {
        [inside_case(), outside_case()]
    }

    fn cut(walls: &Extrude, stock: &Stock, direction: Direction) -> Path {
        let (setup, id) = ids();
        side(
            walls,
            &endmill(6.0),
            stock,
            &PASS,
            Some(CHORD),
            direction,
            setup,
            id,
        )
        .expect("path")
    }

    /// How far a point is from the walls, on the tool's side of them.
    fn off_the_walls(walls: &Extrude, uv: [f64; 2]) -> f64 {
        match walls.tool_side() {
            ToolSide::Inside => depth_inside(walls.outline(), uv),
            ToolSide::Outside => distance_outside(walls.outline(), uv),
        }
    }

    /// Where the cutting moves that follow the walls go, the start first
    /// and last.
    fn round(walls: &Extrude, path: &Path) -> Vec<[f64; 2]> {
        path.steps[1..path.steps.len() - 1]
            .iter()
            .map(|s| walls.locate(s.pose.tip).0)
            .collect()
    }

    #[test]
    fn the_tools_centre_is_a_radius_from_the_walls_and_never_nearer() {
        for (walls, stock) in cases() {
            for direction in [Direction::Climb, Direction::Conventional] {
                let path = cut(&walls, &stock, direction);
                assert!(path.steps.iter().all(|s| s.pose.axis == walls.axis()));
                assert!(walls.axis().z.abs() < 0.95, "the frame really leans");
                let slack = match walls.tool_side() {
                    ToolSide::Inside => 1e-9,
                    ToolSide::Outside => CHORD + 1e-9,
                };
                let at = round(&walls, &path);
                for w in at.windows(2) {
                    // Along each move, not only at its ends.
                    for i in 0..=8 {
                        let t = i as f64 / 8.0;
                        let uv = [
                            w[0][0] + (w[1][0] - w[0][0]) * t,
                            w[0][1] + (w[1][1] - w[0][1]) * t,
                        ];
                        let off = off_the_walls(&walls, uv);
                        assert!(off >= 3.0 - 1e-9, "{uv:?} is {off} off");
                        assert!(off <= 3.0 + slack, "{uv:?} is {off} off");
                    }
                }
                for s in &path.steps {
                    let (uv, h) = walls.locate(s.pose.tip);
                    assert!(off_the_walls(&walls, uv) >= 3.0 - 1e-9);
                    assert!(h >= 2.0 - 1e-9, "never below the low end");
                }
            }
        }
    }

    #[test]
    fn the_pass_comes_down_onto_its_start_closes_and_lifts_clear() {
        for (walls, stock) in cases() {
            let path = cut(&walls, &stock, Direction::Climb);
            let at: Vec<([f64; 2], f64)> = path
                .steps
                .iter()
                .map(|s| walls.locate(s.pose.tip))
                .collect();
            let n = at.len();
            // The stock's top is 4 above the low end, which is 2 above
            // the plane.
            for i in [0, n - 1] {
                assert_eq!(path.steps[i].motion, Motion::Reposition);
                assert!((at[i].1 - 11.0).abs() < 1e-6, "{}", at[i].1);
            }
            assert_eq!(
                path.steps[1].motion,
                Motion::Cut {
                    contact: Contact::Face,
                    feed: PASS.plunge
                }
            );
            for i in 2..n - 1 {
                assert_eq!(
                    path.steps[i].motion,
                    Motion::Cut {
                        contact: Contact::Flank,
                        feed: PASS.feed
                    }
                );
            }
            assert!(at[1..n - 1].iter().all(|a| (a.1 - 2.0).abs() < 1e-9));
            let start = at[0].0;
            let apart = |a: [f64; 2]| (a[0] - start[0]).abs().max((a[1] - start[1]).abs());
            assert!(apart(at[1].0) < 1e-9, "straight down");
            assert!(apart(at[n - 2].0) < 1e-9, "the pass closes");
            assert!(apart(at[n - 1].0) < 1e-9, "straight up");
        }
    }

    #[test]
    fn the_pass_starts_beside_the_outlines_first_point() {
        let (walls, stock) = inside_case();
        let start = round(&walls, &cut(&walls, &stock, Direction::Climb))[0];
        assert!((start[0] + 9.0).abs() < 1e-9 && (start[1] + 5.0).abs() < 1e-9);
        // Outside, square off the edge that leaves the first point.
        let (walls, stock) = outside_case();
        let start = round(&walls, &cut(&walls, &stock, Direction::Climb))[0];
        assert!((start[0] + 12.0).abs() < 1e-9 && (start[1] + 11.0).abs() < 1e-9);
    }

    /// Twice the area the pass goes round.
    fn turn(walls: &Extrude, path: &Path) -> f64 {
        let ring = round(walls, path);
        (0..ring.len())
            .map(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum()
    }

    #[test]
    fn a_climb_cut_keeps_the_walls_on_the_tools_right() {
        // Inside the walls that is counter-clockwise, as a pocket's last
        // loop goes, and outside them clockwise.
        let (walls, stock) = inside_case();
        let climb = cut(&walls, &stock, Direction::Climb);
        let conventional = cut(&walls, &stock, Direction::Conventional);
        assert!(turn(&walls, &climb) > 0.0);
        assert!(turn(&walls, &conventional) < 0.0);
        assert_eq!(climb.steps[0], conventional.steps[0], "from the same start");

        let (walls, stock) = outside_case();
        let climb = cut(&walls, &stock, Direction::Climb);
        let conventional = cut(&walls, &stock, Direction::Conventional);
        assert!(turn(&walls, &climb) < 0.0);
        assert!(turn(&walls, &conventional) > 0.0);
        assert_eq!(climb.steps[0], conventional.steps[0], "from the same start");

        // On the right: the way to the walls is the way of travel turned
        // clockwise, seen from the shank.
        for (walls, stock) in cases() {
            let at = round(&walls, &cut(&walls, &stock, Direction::Climb));
            let (a, b) = (at[0], at[1]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len = (dx * dx + dy * dy).sqrt();
            let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
            let right = [mid[0] + dy / len, mid[1] - dx / len];
            assert!(off_the_walls(&walls, right) < off_the_walls(&walls, mid));
        }
    }

    #[test]
    fn a_tighter_chord_tolerance_goes_round_a_corner_in_more_chords() {
        let (walls, stock) = outside_case();
        let (setup, id) = ids();
        let steps = |chord: f64| {
            side(
                &walls,
                &endmill(6.0),
                &stock,
                &PASS,
                Some(chord),
                Direction::Climb,
                setup,
                id,
            )
            .expect("path")
            .steps
            .len()
        };
        // A tolerance as wide as the corner of the square about the arc
        // lets one point stand for the whole arc: down, the start, four
        // corners, the start again, up.
        assert_eq!(steps(3.0 * (2.0_f64.sqrt() - 1.0) + 1e-9), 8);
        assert!(steps(0.1) > 8);
        assert!(steps(0.01) > steps(0.1));
        assert!(steps(0.001) > steps(0.01));
    }

    #[test]
    fn the_cut_inside_takes_what_was_left_on_the_walls_and_leaves_them() {
        let (walls, stock) = inside_case();
        let tool = endmill(6.0);
        let path = cut(&walls, &stock, Direction::Climb);
        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        let axis = walls.axis();
        let mut taken = 0;
        for uv in grid([-16.0, -12.0], [16.0, 12.0], 0.25) {
            let inside = depth_inside(walls.outline(), uv);
            let base = walls.at(uv, 0.0);
            let (was, top) = (stock.top_above(base, axis), after.top_above(base, axis));
            // A corner keeps what a round tool cannot reach.
            let in_a_corner = uv[0].abs() > 9.0 && uv[1].abs() > 5.0;
            if inside >= 0.05 && !in_a_corner {
                assert!((top - 2.0).abs() < 1e-6, "{uv:?} stands {top}");
                if was > 5.0 {
                    taken += 1;
                }
            } else if inside <= -0.01 {
                assert!((top - 6.0).abs() < 1e-6, "the wall at {uv:?} stands {top}");
            }
        }
        assert!(taken > 100, "{taken} places were cut down");
    }

    #[test]
    fn the_cut_outside_clears_a_tools_width_round_the_boss_and_leaves_it() {
        let (walls, stock) = outside_case();
        let tool = endmill(6.0);
        let path = cut(&walls, &stock, Direction::Climb);
        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        let axis = walls.axis();
        let mut taken = 0;
        for uv in grid([-15.0, -15.0], [15.0, 15.0], 0.25) {
            let off = distance_outside(walls.outline(), uv);
            let base = walls.at(uv, 0.0);
            let (was, top) = (stock.top_above(base, axis), after.top_above(base, axis));
            if (0.05..=5.95).contains(&off) && was > 0.0 {
                assert!((top - 2.0).abs() < 1e-6, "{uv:?} stands {top}");
                taken += 1;
            } else if off <= -0.01 {
                assert!((top - 6.0).abs() < 1e-6, "the boss at {uv:?} stands {top}");
            }
        }
        assert!(taken > 100, "{taken} places were cut down");
    }

    #[test]
    fn the_path_gouges_nothing_and_travels_through_no_material() {
        for (walls, stock) in cases() {
            for direction in [Direction::Climb, Direction::Conventional] {
                let path = cut(&walls, &stock, direction);
                // The part is the blank less everything on the tool's
                // side of the walls.
                let blank = stock.blank().clone();
                let part = |p: P3| blank.distance(p).max(-walls.distance_tool_side(p));
                assert_eq!(findings(&part, &endmill(6.0), &stock, &path), vec![]);
            }
        }
    }

    #[test]
    fn against_walls_a_tenth_of_a_millimetre_nearer_the_tool_it_is_a_gouge() {
        for (walls, stock) in cases() {
            let grow = match walls.tool_side() {
                ToolSide::Inside => -0.1,
                ToolSide::Outside => 0.1,
            };
            let (origin, u, v) = leaning();
            let nearer: Vec<[f64; 2]> = outline()
                .iter()
                .map(|p| [p[0] + grow * p[0].signum(), p[1] + grow * p[1].signum()])
                .collect();
            let moved =
                Extrude::new(origin, u, v, nearer, 2.0, 6.0, walls.tool_side()).expect("walls");
            let path = cut(&walls, &stock, Direction::Climb);
            let blank = stock.blank().clone();
            let part = |p: P3| blank.distance(p).max(-moved.distance_tool_side(p));
            let found = findings(&part, &endmill(6.0), &stock, &path);
            assert!(!found.is_empty());
            for f in found {
                match f {
                    bedev_verify::Finding::Gouge { depth, .. } => {
                        assert!(depth > 0.01 && depth < 0.1 + 1e-6, "{depth}")
                    }
                    other => panic!("{other:?}"),
                }
            }
        }
    }

    fn refused(
        walls: &Extrude,
        tool: &Tool,
        stock: &Stock,
        how: &Pass,
        chord: Option<f64>,
    ) -> Option<OpsError> {
        let (setup, id) = ids();
        side(walls, tool, stock, how, chord, Direction::Climb, setup, id).err()
    }

    #[test]
    fn a_tool_that_is_not_flat_ended_is_refused() {
        let (walls, stock) = outside_case();
        assert_eq!(
            refused(
                &walls,
                &Tool::new(Kind::Ballmill, 6.0),
                &stock,
                &PASS,
                Some(CHORD)
            ),
            Some(OpsError::Tool(Kind::Ballmill))
        );
        assert!(matches!(
            refused(&walls, &endmill(-6.0), &stock, &PASS, Some(CHORD)),
            Some(OpsError::BadTool(_))
        ));
    }

    #[test]
    fn choices_that_make_no_sense_are_refused() {
        let (walls, stock) = outside_case();
        let with = |change: fn(&mut Pass)| {
            let mut how = PASS;
            change(&mut how);
            refused(&walls, &endmill(6.0), &stock, &how, Some(CHORD))
        };
        assert_eq!(with(|_| {}), None);
        assert_eq!(with(|h| h.feed = 0.0), Some(OpsError::Feed));
        assert_eq!(with(|h| h.plunge = f64::NAN), Some(OpsError::Feed));
        assert_eq!(with(|h| h.lift = -1.0), Some(OpsError::Lift));
    }

    #[test]
    fn a_tool_outside_needs_a_chord_tolerance_and_a_tool_inside_does_not() {
        let (walls, stock) = outside_case();
        let tool = endmill(6.0);
        for chord in [None, Some(0.0), Some(-0.01), Some(f64::NAN), Some(1e-300)] {
            assert_eq!(
                refused(&walls, &tool, &stock, &PASS, chord),
                Some(OpsError::Chord),
                "{chord:?}"
            );
        }
        let (walls, stock) = inside_case();
        assert_eq!(refused(&walls, &tool, &stock, &PASS, None), None);
        assert_eq!(
            refused(&walls, &tool, &stock, &PASS, Some(0.0)),
            Some(OpsError::Chord)
        );
        let (setup, id) = ids();
        let plan = |chord| {
            side(
                &walls,
                &tool,
                &stock,
                &PASS,
                chord,
                Direction::Climb,
                setup,
                id,
            )
        };
        assert_eq!(plan(None), plan(Some(CHORD)), "it changes nothing inside");
    }

    /// The walls of the 24 by 16 pocket with a round boss this wide left
    /// standing at its middle, the boss's walls inside the pocket, and
    /// the floor between them, in a blank nothing has been cut from.
    fn pocket_and_boss(boss_dia: f64) -> (Extrude, Extrude, Region, Stock) {
        let (walls, floor) = leaning_walls(ToolSide::Inside);
        let (origin, u, v) = leaning();
        let boss = || Outline::circle([0.0, 0.0], 0.5 * boss_dia);
        let stock = round_blank(&floor, 30.0, 8.0, 4.0);
        let around = walls.bounded(None, vec![boss()]).expect("a pocket");
        let stands = Extrude::of(origin, u, v, boss(), 2.0, 6.0, ToolSide::Outside)
            .and_then(|w| w.bounded(Some(Outline::polygon(outline())), vec![]))
            .expect("a boss");
        let floor = floor.without(vec![boss()]).expect("a floor");
        (around, stands, floor, stock)
    }

    fn between(
        walls: &Extrude,
        stock: &Stock,
        dia: f64,
        lead: Option<f64>,
        leave: Option<f64>,
    ) -> Result<Path, OpsError> {
        let (setup, id) = ids();
        let how = Pass { leave, ..PASS };
        side_led(
            walls,
            &endmill(dia),
            stock,
            &how,
            Some(CHORD),
            lead,
            Direction::Climb,
            setup,
            id,
        )
    }

    #[test]
    fn between_walls_and_the_loops_that_bound_them_the_tools_centre_keeps_its_radius_from_all() {
        let (around, stands, _, stock) = pocket_and_boss(6.0);
        let pocket = Outline::polygon(outline());
        let boss = Outline::circle([0.0, 0.0], 3.0);
        // The gap is 5 at its narrowest, and 9 beside the boss's ends.
        for (walls, lead) in [
            (&around, None),
            (&around, Some(1.5)),
            (&stands, None),
            (&stands, Some(0.9)),
        ] {
            let path = between(walls, &stock, 4.0, lead, None).expect("path");
            let at: Vec<[f64; 2]> = path
                .steps
                .iter()
                .map(|s| walls.locate(s.pose.tip).0)
                .collect();
            for w in at.windows(2) {
                for i in 0..=8 {
                    let t = i as f64 / 8.0;
                    let uv = [
                        w[0][0] + (w[1][0] - w[0][0]) * t,
                        w[0][1] + (w[1][1] - w[0][1]) * t,
                    ];
                    assert!(pocket.depth(uv) >= 2.0 - 1e-9, "{uv:?} is near the pocket");
                    assert!(-boss.depth(uv) >= 2.0 - 1e-9, "{uv:?} is near the boss");
                }
            }
            // Bounds change nothing of a pass that fits.
            let free = match walls.tool_side() {
                ToolSide::Inside => leaning_walls(ToolSide::Inside).0,
                ToolSide::Outside => {
                    let (origin, u, v) = leaning();
                    Extrude::of(origin, u, v, boss.clone(), 2.0, 6.0, ToolSide::Outside)
                        .expect("a boss")
                }
            };
            assert_eq!(Ok(path), between(&free, &stock, 4.0, lead, None));
        }
    }

    #[test]
    fn a_gap_narrower_than_the_tool_is_refused_with_where_and_how_wide() {
        let (around, stands, _, stock) = pocket_and_boss(6.0);
        // 5 wide at the boss's sides, where a tool of 6 cannot pass.
        for walls in [&around, &stands] {
            let Err(OpsError::Gap {
                bound,
                at,
                gap,
                needs,
            }) = between(walls, &stock, 6.0, None, None)
            else {
                panic!("a tool of 6 in a gap of 5");
            };
            assert_eq!(bound, 0);
            let (uv, h) = walls.locate(at);
            // On the pass, 3 from the walls it follows, to a chord.
            let from_middle = match walls.tool_side() {
                ToolSide::Inside => 5.0,
                ToolSide::Outside => 6.0,
            };
            assert!(uv[0].abs() < 0.5, "beside the boss's middle: {uv:?}");
            assert!((uv[1].abs() - from_middle).abs() < CHORD + 1e-6, "{uv:?}");
            assert!((h - 6.0).abs() < 1e-9, "at the high end");
            // No wider than the gap is, to a chord: what the tool was
            // refused for is true.
            assert!((5.0 - 1e-6..5.0 + CHORD + 1e-6).contains(&gap), "{gap}");
            assert!((6.0 - 1e-6..6.0 + CHORD + 1e-6).contains(&needs), "{needs}");
            assert!(gap < needs);
            // A tool as wide as the gap fits, and a hair wider does not.
            assert!(between(walls, &stock, 5.0 - 2.0 * CHORD, None, None).is_ok());
            assert!(matches!(
                between(walls, &stock, 5.01, None, None),
                Err(OpsError::Gap { .. })
            ));
        }
        // The stock to leave is left on the walls, so it takes from the
        // room, and the tool is told what it needs with it.
        assert!(between(&around, &stock, 4.0, None, Some(0.9)).is_ok());
        let Err(OpsError::Gap { gap, needs, .. }) = between(&around, &stock, 4.0, None, Some(1.5))
        else {
            panic!("a tool of 4 and 1.5 to leave in a gap of 5");
        };
        assert!((gap - 5.0).abs() < 1e-6 && (needs - 5.5).abs() < 1e-6);
        // A boss that fills the pocket from side to side but for a hair
        // leaves no room at all, whichever walls are cut.
        let (around, stands, _, stock) = pocket_and_boss(15.0);
        for walls in [&around, &stands] {
            let Err(OpsError::Gap { gap, needs, .. }) = between(walls, &stock, 4.0, None, None)
            else {
                panic!("a tool of 4 in a gap of a half");
            };
            assert!(gap < needs && gap >= 0.0, "{gap} {needs}");
        }
    }

    #[test]
    fn a_lead_that_leaves_the_bounded_space_is_refused() {
        let (around, stands, _, stock) = pocket_and_boss(6.0);
        // From the pocket's corner the way in points at the boss.
        assert!(between(&around, &stock, 4.0, Some(5.0), None).is_ok());
        let Err(OpsError::Gap { bound, at, .. }) = between(&around, &stock, 4.0, Some(9.0), None)
        else {
            panic!("a lead into the boss");
        };
        assert_eq!(bound, 0);
        let (uv, _) = around.locate(at);
        assert!((uv[0] - uv[1]).abs() < 4.0 + 1e-9 && uv[0] > -6.0, "{uv:?}");
        // From the boss the way in points at the pocket's walls.
        assert!(between(&stands, &stock, 4.0, Some(1.0), None).is_ok());
        assert!(matches!(
            between(&stands, &stock, 4.0, Some(5.5), None),
            Err(OpsError::Gap { bound: 0, .. })
        ));
        // Without bounds the same lead is taken.
        let (origin, u, v) = leaning();
        let free = Extrude::of(
            origin,
            u,
            v,
            Outline::circle([0.0, 0.0], 3.0),
            2.0,
            6.0,
            ToolSide::Outside,
        )
        .expect("a boss");
        assert!(between(&free, &stock, 4.0, Some(5.5), None).is_ok());
    }

    #[test]
    fn a_pocket_cleared_and_both_walls_cut_leaves_nothing_standing_and_gouges_nothing() {
        let (around, stands, floor, blank) = pocket_and_boss(6.0);
        let tool = endmill(4.0);
        let (setup, id) = ids();
        let rough = Cutting {
            stepover: 1.6,
            feed: PASS.feed,
            plunge: PASS.plunge,
            lift: PASS.lift,
            stepdown: PASS.stepdown,
            leave: Some(0.3),
            leave_wall: Some(0.3),
        };
        let whole = blank.blank().clone();
        // Each surface says the whole of the same space, and the part is
        // what is left of the blank.
        let part = |p: P3| {
            whole
                .distance(p)
                .max(-around.distance_tool_side(p))
                .max(-stands.distance_tool_side(p))
                .max(-floor.distance_above(p))
        };
        let mut stock = blank.clone();
        let roughed = crate::pocket_round(
            &floor,
            &tool,
            &stock,
            &rough,
            Direction::Climb,
            Some(CHORD),
            setup,
            id,
        )
        .expect("rough");
        let finish = Cutting {
            leave: None,
            ..rough
        };
        // The floor and both walls are roughed, each of the walls is cut
        // to itself, and the floor last.
        let mut path = roughed;
        for step in 0..3 {
            assert_eq!(findings(&part, &tool, &stock, &path), vec![]);
            stock = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
            path = match step {
                0 => between(&around, &stock, 4.0, None, None).expect("the pocket's walls"),
                1 => between(&stands, &stock, 4.0, None, None).expect("the boss's walls"),
                _ => crate::pocket_round(
                    &floor,
                    &tool,
                    &stock,
                    &finish,
                    Direction::Climb,
                    Some(CHORD),
                    setup,
                    id,
                )
                .expect("floor"),
            };
        }
        assert_eq!(findings(&part, &tool, &stock, &path), vec![]);
        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        // Between the boss and the walls the floor is bare, but for the
        // corners a round tool leaves; the boss and the surround stand.
        let axis = around.axis();
        let (pocket, boss) = (
            Outline::polygon(outline()),
            Outline::circle([0.0, 0.0], 3.0),
        );
        let mut bare = 0;
        for uv in grid([-14.0, -10.0], [14.0, 10.0], 0.25) {
            let top = after.top_above(around.at(uv, 0.0), axis);
            let in_a_corner = uv[0].abs() > 10.0 && uv[1].abs() > 6.0;
            if pocket.depth(uv) >= 0.05 && boss.depth(uv) <= -0.05 - CHORD && !in_a_corner {
                assert!((top - 2.0).abs() < 1e-6, "{uv:?} stands {top}");
                bare += 1;
            } else if pocket.depth(uv) <= -0.01 || boss.depth(uv) >= 0.01 {
                assert!((top - 6.0).abs() < 1e-6, "{uv:?} stands {top}");
            }
        }
        assert!(bare > 1000, "{bare} places are bare");
    }

    /// The walls of a loop on a leaning frame, from 2 to 6 above its
    /// plane, in a round blank whose top is theirs.
    fn walls_of(outline: Vec<[f64; 2]>, tool_side: ToolSide, reach: f64) -> (Extrude, Stock) {
        let (origin, u, v) = leaning();
        let walls =
            Extrude::new(origin, u, v, outline.clone(), 2.0, 6.0, tool_side).expect("walls");
        let floor = Region::new(walls.at([0.0, 0.0], 2.0), u, v, outline).expect("floor");
        (walls, round_blank(&floor, reach, 8.0, 4.0))
    }

    /// An L as a pocket in a wide blank and as a boss in a narrow one.
    fn l_cases() -> [(Extrude, Stock); 2] {
        [
            walls_of(l_shape(), ToolSide::Inside, 24.0),
            walls_of(l_shape(), ToolSide::Outside, 18.0),
        ]
    }

    #[test]
    fn round_walls_that_turn_inward_the_tools_centre_is_a_radius_from_them_and_never_nearer() {
        for (walls, stock) in l_cases() {
            for direction in [Direction::Climb, Direction::Conventional] {
                let path = cut(&walls, &stock, direction);
                assert!(path.steps.iter().all(|s| s.pose.axis == walls.axis()));
                let at = round(&walls, &path);
                assert_eq!(at[0], at[at.len() - 1], "the pass closes");
                for w in at.windows(2) {
                    for i in 0..=8 {
                        let t = i as f64 / 8.0;
                        let uv = [
                            w[0][0] + (w[1][0] - w[0][0]) * t,
                            w[0][1] + (w[1][1] - w[0][1]) * t,
                        ];
                        let off = off_the_walls(&walls, uv);
                        assert!(off >= 3.0 - 1e-9, "{uv:?} is {off} off");
                        assert!(off <= 3.0 + CHORD + 1e-9, "{uv:?} is {off} off");
                    }
                }
                // The part is the blank less everything on the tool's
                // side of the walls.
                let blank = stock.blank().clone();
                let part = |p: P3| blank.distance(p).max(-walls.distance_tool_side(p));
                assert_eq!(findings(&part, &endmill(6.0), &stock, &path), vec![]);
            }
        }
    }

    #[test]
    fn round_walls_that_turn_inward_the_pass_starts_nearest_the_outlines_first_point() {
        // Inside, at the corner a radius in from it.
        let [(inside, within), (outside, about)] = l_cases();
        let start = round(&inside, &cut(&inside, &within, Direction::Climb))[0];
        assert!((start[0] + 5.0).abs() < 1e-9 && (start[1] + 5.0).abs() < 1e-9);
        // Outside, on the way round it.
        let start = round(&outside, &cut(&outside, &about, Direction::Climb))[0];
        let from = (start[0] + 8.0).phypot(start[1] + 8.0);
        assert!((3.0..=3.0 + CHORD + 1e-9).contains(&from), "{from}");
    }

    #[test]
    fn round_walls_that_turn_inward_a_climb_cut_keeps_them_on_the_tools_right() {
        let [(inside, within), (outside, about)] = l_cases();
        let climb = cut(&inside, &within, Direction::Climb);
        let conventional = cut(&inside, &within, Direction::Conventional);
        assert!(turn(&inside, &climb) > 0.0);
        assert!(turn(&inside, &conventional) < 0.0);
        assert_eq!(climb.steps[0], conventional.steps[0], "from the same start");
        let climb = cut(&outside, &about, Direction::Climb);
        let conventional = cut(&outside, &about, Direction::Conventional);
        assert!(turn(&outside, &climb) < 0.0);
        assert!(turn(&outside, &conventional) > 0.0);
        assert_eq!(climb.steps[0], conventional.steps[0], "from the same start");
    }

    #[test]
    fn the_cut_round_walls_that_turn_inward_clears_a_tools_width_along_them_and_leaves_them() {
        for (walls, stock) in l_cases() {
            let tool = endmill(6.0);
            let path = cut(&walls, &stock, Direction::Climb);
            let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
            let axis = walls.axis();
            let mut taken = 0;
            for uv in grid([-15.0, -15.0], [19.0, 19.0], 0.25) {
                let off = off_the_walls(&walls, uv);
                let base = walls.at(uv, 0.0);
                let (was, top) = (stock.top_above(base, axis), after.top_above(base, axis));
                // A corner that points away from the tool keeps what a
                // round tool cannot reach: all but the one where the L
                // turns inward for a tool inside, and that one for a
                // tool outside.
                let in_a_corner = match walls.tool_side() {
                    ToolSide::Inside => {
                        off < 3.0
                            && depth_inside(
                                &[[-5.0, -5.0], [9.0, -5.0], [9.0, 9.0], [-5.0, 9.0]],
                                uv,
                            ) < 0.0
                    }
                    ToolSide::Outside => uv[0] < 3.0 && uv[1] < 3.0 && off < 3.0,
                };
                if (0.05..=5.95).contains(&off) && was > 0.0 && !in_a_corner {
                    assert!((top - 2.0).abs() < 1e-6, "{uv:?} stands {top}");
                    taken += 1;
                } else if off <= -0.01 && was > 0.0 {
                    assert!((top - 6.0).abs() < 1e-6, "the wall at {uv:?} stands {top}");
                }
            }
            assert!(taken > 100, "{taken} places were cut down");
        }
    }

    #[test]
    fn a_tool_inside_walls_that_turn_inward_needs_a_chord_tolerance() {
        let (walls, stock) = walls_of(l_shape(), ToolSide::Inside, 24.0);
        let tool = endmill(6.0);
        for chord in [None, Some(0.0), Some(f64::NAN), Some(1e-300)] {
            assert_eq!(
                refused(&walls, &tool, &stock, &PASS, chord),
                Some(OpsError::Chord),
                "{chord:?}"
            );
        }
        assert_eq!(refused(&walls, &tool, &stock, &PASS, Some(CHORD)), None);
    }

    #[test]
    fn walls_the_tool_cannot_pass_between_are_refused_and_not_cut_in_part() {
        // Two squares joined by a neck 4 wide.
        let (walls, stock) = walls_of(dumbbell(2.0), ToolSide::Inside, 30.0);
        assert_eq!(
            refused(&walls, &endmill(6.0), &stock, &PASS, Some(CHORD)),
            Some(OpsError::Parted)
        );
        assert_eq!(
            refused(&walls, &endmill(3.0), &stock, &PASS, Some(CHORD)),
            None
        );
        // A tool that fits neither square has no room at all.
        assert_eq!(
            refused(&walls, &endmill(16.5), &stock, &PASS, Some(CHORD)),
            Some(OpsError::NoRoom)
        );
        // A boss with a hollow that opens through a mouth 4 wide.
        let keyhole = vec![
            [-15.0, -15.0],
            [15.0, -15.0],
            [15.0, 15.0],
            [-15.0, 15.0],
            [-15.0, 2.0],
            [-7.0, 2.0],
            [-7.0, 6.0],
            [7.0, 6.0],
            [7.0, -6.0],
            [-7.0, -6.0],
            [-7.0, -2.0],
            [-15.0, -2.0],
        ];
        let (walls, stock) = walls_of(keyhole, ToolSide::Outside, 24.0);
        assert_eq!(
            refused(&walls, &endmill(6.0), &stock, &PASS, Some(CHORD)),
            Some(OpsError::Parted)
        );
        assert_eq!(
            refused(&walls, &endmill(3.0), &stock, &PASS, Some(CHORD)),
            None
        );
    }

    #[test]
    fn walls_that_cross_themselves_are_refused() {
        let bow = vec![[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 12.0]];
        for tool_side in [ToolSide::Inside, ToolSide::Outside] {
            let (walls, stock) = walls_of(bow.clone(), tool_side, 24.0);
            assert_eq!(
                refused(&walls, &endmill(2.0), &stock, &PASS, Some(CHORD)),
                Some(OpsError::Crosses)
            );
        }
    }

    #[test]
    fn walls_the_tool_does_not_fit_inside_are_refused() {
        let slot = vec![[0.0, 0.0], [20.0, 0.0], [20.0, 6.0], [0.0, 6.0]];
        let floor = Region::new(P3::ORIGIN, V3::X, V3::Y, slot.clone()).expect("floor");
        let stock = round_blank(&floor, 30.0, 8.0, 4.0);
        let walls = |tool_side| {
            Extrude::new(P3::ORIGIN, V3::X, V3::Y, slot.clone(), 0.0, 4.0, tool_side)
                .expect("walls")
        };
        let inside = walls(ToolSide::Inside);
        assert_eq!(
            refused(&inside, &endmill(6.0), &stock, &PASS, None),
            Some(OpsError::NoRoom)
        );
        assert_eq!(refused(&inside, &endmill(5.0), &stock, &PASS, None), None);
        // Outside there is always room.
        assert_eq!(
            refused(
                &walls(ToolSide::Outside),
                &endmill(6.0),
                &stock,
                &PASS,
                Some(CHORD)
            ),
            None
        );
    }

    #[test]
    fn more_standing_along_the_pass_than_the_flutes_are_long_is_refused() {
        let mut short = endmill(6.0);
        short.flute_len = Some(3.0);
        short.shank_dia = Some(6.0);
        for (walls, stock) in cases() {
            match refused(&walls, &short, &stock, &PASS, Some(CHORD)) {
                Some(OpsError::TooDeep { level, cuts }) => {
                    assert!((level - 4.0).abs() < 1e-6 && cuts == 3.0)
                }
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn walls_with_nothing_standing_along_them_are_refused() {
        // Walls that begin where the stock's top is.
        let (origin, u, v) = leaning();
        for tool_side in [ToolSide::Inside, ToolSide::Outside] {
            let walls = Extrude::new(origin, u, v, outline(), 6.0, 9.0, tool_side).expect("walls");
            let (_, floor) = leaning_walls(tool_side);
            let stock = round_blank(&floor, 30.0, 8.0, 4.0);
            assert_eq!(
                refused(&walls, &endmill(6.0), &stock, &PASS, Some(CHORD)),
                Some(OpsError::NothingStands)
            );
        }
        // A boss whose walls the stock does not reach out to.
        let (walls, floor) = leaning_walls(ToolSide::Outside);
        let wide: Vec<[f64; 2]> = outline().iter().map(|p| [p[0] * 4.0, p[1] * 4.0]).collect();
        let far = Extrude::new(
            origin,
            u,
            v,
            wide,
            walls.low(),
            walls.high(),
            ToolSide::Outside,
        )
        .expect("walls");
        let stock = round_blank(&floor, 16.0, 8.0, 4.0);
        assert_eq!(
            refused(&far, &endmill(6.0), &stock, &PASS, Some(CHORD)),
            Some(OpsError::NothingStands)
        );
    }

    /// The walls of the 24 by 16 loop from 2 to 11 above its plane, in a
    /// round blank nothing has been cut from whose top is theirs: a boss
    /// in a narrow blank, or a window in a wide one.
    fn tall(tool_side: ToolSide) -> (Extrude, Stock) {
        let (origin, u, v) = leaning();
        let walls = Extrude::new(origin, u, v, outline(), 2.0, 11.0, tool_side).expect("walls");
        let floor = Region::new(walls.at([0.0, 0.0], 2.0), u, v, outline()).expect("floor");
        let reach = match tool_side {
            ToolSide::Inside => 30.0,
            ToolSide::Outside => 16.0,
        };
        (walls, round_blank(&floor, reach, 8.0, 9.0))
    }

    fn talls() -> [(Extrude, Stock); 2] {
        [tall(ToolSide::Inside), tall(ToolSide::Outside)]
    }

    fn plan(walls: &Extrude, tool: &Tool, stock: &Stock, how: &Pass) -> Result<Path, OpsError> {
        let (setup, id) = ids();
        side(
            walls,
            tool,
            stock,
            how,
            Some(CHORD),
            Direction::Climb,
            setup,
            id,
        )
    }

    #[test]
    fn what_stands_along_walls_is_cut_in_even_levels_from_the_top_down_with_a_pass_at_each() {
        let tool = endmill(6.0);
        for (walls, stock) in talls() {
            let one = plan(&walls, &tool, &stock, &PASS).expect("one level");
            assert_eq!(by_level(&one, |p| walls.locate(p).1).len(), 1);
            // A stepdown of all that stands, or anything more, is one
            // level.
            for stepdown in [9.0, 9.5, 1000.0] {
                let how = Pass { stepdown, ..PASS };
                assert_eq!(plan(&walls, &tool, &stock, &how).as_ref(), Ok(&one));
            }
            for (stepdown, heights) in [
                (8.9, vec![6.5, 2.0]),
                (4.0, vec![8.0, 5.0, 2.0]),
                (3.0, vec![8.0, 5.0, 2.0]),
                (2.0, vec![9.2, 7.4, 5.6, 3.8, 2.0]),
            ] {
                let how = Pass { stepdown, ..PASS };
                let path = plan(&walls, &tool, &stock, &how).expect("path");
                assert!(path.steps.iter().all(|s| s.pose.axis == walls.axis()));
                let levels = by_level(&path, |p| walls.locate(p).1);
                assert_eq!(levels.len(), heights.len(), "{stepdown}");
                for ((at, level), want) in levels.iter().zip(&heights) {
                    assert!((at - want).abs() < 1e-6, "{at} for {want}");
                    assert!(raised(level, &one, at - 2.0, |p| walls.locate(p)));
                }
                // The part is the blank less everything on the tool's
                // side of the walls.
                let blank = stock.blank().clone();
                let part = |p: P3| blank.distance(p).max(-walls.distance_tool_side(p));
                assert_eq!(findings(&part, &tool, &stock, &path), vec![]);
            }
        }
    }

    #[test]
    fn no_level_of_a_pass_takes_more_than_the_stepdown_from_under_the_stocks_top() {
        let tool = endmill(6.0);
        for (walls, stock) in talls() {
            let axis = walls.axis();
            let over: Vec<P3> = grid([-19.0, -15.0], [19.0, 15.0], 0.5)
                .map(|uv| walls.at(uv, 0.0))
                .collect();
            for stepdown in [4.0, 2.5, 9.0] {
                let how = Pass { stepdown, ..PASS };
                let path = plan(&walls, &tool, &stock, &how).expect("path");
                let levels = by_level(&path, |p| walls.locate(p).1);
                let (most, after) = deepest_bite(&stock, &tool, &levels, axis, &over);
                assert!(
                    most <= stepdown + 1e-6,
                    "{most} at a stepdown of {stepdown}"
                );
                assert!(most > 0.5 * stepdown, "{most}");
                let whole = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
                for &p in &over {
                    assert!((after.top_above(p, axis) - whole.top_above(p, axis)).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn a_pass_is_refused_for_a_level_deeper_than_the_flutes_and_not_for_the_walls_height() {
        let mut short = endmill(6.0);
        short.flute_len = Some(3.0);
        short.shank_dia = Some(6.0);
        for (walls, stock) in talls() {
            let with = |stepdown: f64| plan(&walls, &short, &stock, &Pass { stepdown, ..PASS });
            // Nine high in three levels of three, with flutes three long.
            assert!(with(3.0).is_ok());
            assert!(with(4.0).is_ok());
            match with(5.0) {
                Err(OpsError::TooDeep { level, cuts }) => {
                    assert!((level - 4.5).abs() < 1e-6 && cuts == 3.0)
                }
                other => panic!("{other:?}"),
            }
            assert_eq!(with(0.0).err(), Some(OpsError::Stepdown));
            assert_eq!(with(f64::NAN).err(), Some(OpsError::Stepdown));
        }
    }

    #[test]
    fn with_stock_to_leave_a_pass_stays_that_far_off_the_walls_and_a_second_takes_it() {
        let tool = endmill(6.0);
        for (walls, stock) in talls() {
            let axis = walls.axis();
            let rough = Pass {
                stepdown: 4.0,
                leave: Some(0.5),
                ..PASS
            };
            let path = plan(&walls, &tool, &stock, &rough).expect("rough");
            let slack = match walls.tool_side() {
                ToolSide::Inside => 1e-9,
                ToolSide::Outside => CHORD + 1e-9,
            };
            let levels = by_level(&path, |p| walls.locate(p).1);
            assert_eq!(levels.len(), 3);
            // The tip still goes to the walls' low end.
            assert!((levels[2].0 - 2.0).abs() < 1e-9);
            for (_, level) in &levels {
                let at = round(&walls, level);
                for w in at.windows(2) {
                    // Along each move, not only at its ends.
                    for i in 0..=8 {
                        let t = i as f64 / 8.0;
                        let uv = [
                            w[0][0] + (w[1][0] - w[0][0]) * t,
                            w[0][1] + (w[1][1] - w[0][1]) * t,
                        ];
                        let off = off_the_walls(&walls, uv);
                        assert!(off >= 3.5 - 1e-9, "{uv:?} is {off} off");
                        assert!(off <= 3.5 + slack, "{uv:?} is {off} off");
                    }
                }
            }
            let blank = stock.blank().clone();
            let part = |p: P3| blank.distance(p).max(-walls.distance_tool_side(p));
            assert_eq!(findings(&part, &tool, &stock, &path), vec![]);

            // A corner that points away from the tool keeps what a round
            // tool cannot reach.
            let in_a_corner = |uv: [f64; 2], left: f64| {
                walls.tool_side() == ToolSide::Inside
                    && uv[0].abs() > 9.0 - left
                    && uv[1].abs() > 5.0 - left
            };
            // The walls carry the stock to leave, as high as they stood,
            // and a tool's width beyond it is cut to their low end.
            let left = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
            let (mut taken, mut skin) = (0, 0);
            for uv in grid([-19.0, -15.0], [19.0, 15.0], 0.25) {
                let off = off_the_walls(&walls, uv);
                let base = walls.at(uv, 0.0);
                if stock.top_above(base, axis) < 11.0 - 1e-6 {
                    continue;
                }
                let top = left.top_above(base, axis);
                if (0.55..=6.45).contains(&off) && !in_a_corner(uv, 0.5) {
                    assert!((top - 2.0).abs() < 1e-6, "{uv:?} stands {top}");
                    taken += 1;
                } else if off <= 0.45 {
                    assert!((top - 11.0).abs() < 1e-6, "the wall at {uv:?} stands {top}");
                    skin += usize::from(off >= 0.05);
                }
            }
            assert!(taken > 1000 && skin > 100, "{taken} {skin}");

            // The same walls with none: the pass takes what was left on
            // them.
            let finish = plan(&walls, &tool, &left, &PASS).expect("finish");
            assert_eq!(findings(&part, &tool, &left, &finish), vec![]);
            let done = left.cut(&Silhouette::of(&tool), &finish).expect("cut");
            for uv in grid([-19.0, -15.0], [19.0, 15.0], 0.25) {
                let off = off_the_walls(&walls, uv);
                let base = walls.at(uv, 0.0);
                if stock.top_above(base, axis) < 11.0 - 1e-6 {
                    continue;
                }
                let top = done.top_above(base, axis);
                if (0.05..=6.45).contains(&off) && !in_a_corner(uv, 0.0) {
                    assert!((top - 2.0).abs() < 1e-6, "{uv:?} stands {top}");
                } else if off <= -0.01 {
                    assert!((top - 11.0).abs() < 1e-6, "the wall at {uv:?} stands {top}");
                }
            }
        }
    }

    fn led(walls: &Extrude, stock: &Stock, how: &Pass, lead: f64) -> Result<Path, OpsError> {
        let (setup, id) = ids();
        side_led(
            walls,
            &endmill(6.0),
            stock,
            how,
            Some(CHORD),
            Some(lead),
            Direction::Climb,
            setup,
            id,
        )
    }

    #[test]
    fn a_led_pass_comes_down_a_lead_off_its_start_feeds_in_and_leaves_the_way_it_came() {
        for (walls, stock) in talls() {
            let lead = 2.0;
            let plain = plan(&walls, &endmill(6.0), &stock, &PASS).expect("path");
            let path = led(&walls, &stock, &PASS, lead).expect("path");
            let n = path.steps.len();
            // The pass itself is the one with no lead.
            assert_eq!(n, plain.steps.len() + 2);
            assert_eq!(path.steps[2].pose, plain.steps[1].pose);
            assert_eq!(path.steps[3..n - 2], plain.steps[2..plain.steps.len() - 1]);
            let at: Vec<([f64; 2], f64)> = path
                .steps
                .iter()
                .map(|s| walls.locate(s.pose.tip))
                .collect();
            let (down, start) = (at[1].0, at[2].0);
            // Down and up are over one place, the lead from the start,
            // and farther from the walls than the pass by all of it at
            // a start between corners, and by less at a corner.
            for i in [0, 1, n - 2, n - 1] {
                assert!((at[i].0[0] - down[0]).abs() < 1e-9 && (at[i].0[1] - down[1]).abs() < 1e-9);
            }
            let long = (down[0] - start[0]).phypot(down[1] - start[1]);
            assert!((long - lead).abs() < 1e-9, "{long}");
            let farther = off_the_walls(&walls, down) - off_the_walls(&walls, start);
            match walls.tool_side() {
                // Midway between square to the two walls that meet at
                // the corner the pass starts in.
                ToolSide::Inside => {
                    assert!((farther - lead * 0.5_f64.sqrt()).abs() < 1e-9, "{farther}");
                    assert!((down[0] - start[0] - (down[1] - start[1])).abs() < 1e-9);
                }
                ToolSide::Outside => assert!((farther - lead).abs() < 1e-9, "{farther}"),
            }
            assert_eq!(path.steps[0].motion, Motion::Reposition);
            assert_eq!(path.steps[n - 1].motion, Motion::Reposition);
            assert_eq!(
                path.steps[1].motion,
                Motion::Cut {
                    contact: Contact::Face,
                    feed: PASS.plunge
                }
            );
            for i in [2, n - 2] {
                assert_eq!(
                    path.steps[i].motion,
                    Motion::Cut {
                        contact: Contact::Flank,
                        feed: PASS.feed
                    }
                );
            }
            // The tool's centre is never nearer the walls than on the
            // pass, and nothing the part keeps is cut.
            for (uv, _) in &at {
                assert!(off_the_walls(&walls, *uv) >= 3.0 - 1e-9);
            }
            let blank = stock.blank().clone();
            let part = |p: P3| blank.distance(p).max(-walls.distance_tool_side(p));
            assert_eq!(findings(&part, &endmill(6.0), &stock, &path), vec![]);
            // Every level is led in and out.
            let how = Pass {
                stepdown: 3.0,
                ..PASS
            };
            let deep = led(&walls, &stock, &how, lead).expect("path");
            assert_eq!(deep.steps.len(), 3 * n);
            let levels = by_level(&deep, |p| walls.locate(p).1);
            assert_eq!(levels.len(), 3);
            for (at, level) in &levels {
                assert!(raised(level, &path, at - 2.0, |p| walls.locate(p)));
            }
            assert_eq!(findings(&part, &endmill(6.0), &stock, &deep), vec![]);
        }
    }

    #[test]
    fn a_lead_that_is_no_length_or_cannot_be_come_in_from_without_cutting_the_walls_is_refused() {
        for (walls, stock) in talls() {
            for lead in [0.0, -2.0, f64::NAN, f64::INFINITY] {
                assert_eq!(
                    led(&walls, &stock, &PASS, lead).err(),
                    Some(OpsError::Lead),
                    "{lead}"
                );
            }
            // Inside walls 16 apart the pass starts in a corner, and a
            // lead from it has 10 to the far wall along its own way,
            // across the corner: 14.1 less nothing. Outside there is
            // always room.
            let longest = 10.0 * 2.0_f64.sqrt();
            match walls.tool_side() {
                ToolSide::Inside => {
                    assert!(led(&walls, &stock, &PASS, longest - 0.01).is_ok());
                    assert_eq!(
                        led(&walls, &stock, &PASS, longest + 0.01).err(),
                        Some(OpsError::NoLead)
                    );
                }
                ToolSide::Outside => assert!(led(&walls, &stock, &PASS, 40.0).is_ok()),
            }
        }
    }

    #[test]
    fn what_stands_where_a_lead_comes_down_is_counted_with_what_stands_along_the_pass() {
        // A boss 4 high whose top is 5 below the top of a wide blank
        // that has been cut down to it only beside the boss.
        let (walls, floor) = leaning_walls(ToolSide::Outside);
        let blank = round_blank(&floor, 40.0, 8.0, 9.0);
        let (origin, u, v) = leaning();
        let moat: Vec<[f64; 2]> = outline().iter().map(|p| [p[0] * 1.6, p[1] * 2.5]).collect();
        let top = Region::new(walls.at([0.0, 0.0], 6.0), u, v, moat).expect("top");
        assert_eq!(origin, walls.at([0.0, 0.0], 0.0));
        let tool = endmill(6.0);
        let (setup, id) = ids();
        let how = Cutting {
            stepover: HOW.stepover,
            feed: PASS.feed,
            plunge: PASS.plunge,
            lift: PASS.lift,
            stepdown: PASS.stepdown,
            leave: None,
            leave_wall: None,
        };
        let path = pocket(&top, &tool, &blank, &how, Direction::Climb, setup, id).expect("top");
        let stock = blank.cut(&Silhouette::of(&tool), &path).expect("cut");
        // The pass stays where the blank was cut down, and 4 stands
        // along it. A lead of 12 comes down where 9 does.
        let height = |path: &Path| walls.locate(path.steps[0].pose.tip).1;
        let near = led(&walls, &stock, &PASS, 2.0).expect("path");
        assert!((height(&near) - 11.0).abs() < 1e-6, "{}", height(&near));
        let far = led(&walls, &stock, &PASS, 12.0).expect("path");
        assert!((height(&far) - 16.0).abs() < 1e-6, "{}", height(&far));
        // So it travels over all that stands, and never through it.
        let whole = stock.blank().clone();
        let part = |p: P3| whole.distance(p).max(-walls.distance_tool_side(p));
        let found = findings(&part, &tool, &stock, &far);
        assert!(found
            .iter()
            .all(|f| !matches!(f, bedev_verify::Finding::RepositionInMaterial { .. })));
    }

    #[test]
    fn stock_to_leave_that_is_no_length_or_leaves_the_tool_no_room_is_refused() {
        let tool = endmill(6.0);
        for (walls, stock) in talls() {
            let with = |leave: f64| {
                let how = Pass {
                    leave: Some(leave),
                    ..PASS
                };
                plan(&walls, &tool, &stock, &how)
            };
            assert_eq!(with(-0.5).err(), Some(OpsError::Leave));
            assert_eq!(with(f64::NAN).err(), Some(OpsError::Leave));
            assert_eq!(with(0.0), plan(&walls, &tool, &stock, &PASS));
            // The loop is 16 across: 5 left on each wall leaves a tool
            // of 6 no room inside. Outside there is always room.
            match walls.tool_side() {
                ToolSide::Inside => assert_eq!(with(5.0).err(), Some(OpsError::NoRoom)),
                ToolSide::Outside => assert!(with(1.0).is_ok()),
            }
        }
    }
}
