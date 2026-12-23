//! Pocketing: clearing everything over a flat floor inside its walls.

use bedev_path::{Contact, Path, SetupId, ToolId};
use bedev_stock::Stock;
use bedev_surface::{Outline, Region};
use bedev_tool::Tool;

use crate::air::{less_air, trimmed, Rapid};
use crate::approach::Approach;
use crate::curved::{depth_within, offset_within};
use crate::entry::{Descent, Entry};
use crate::open::opened;
use crate::outline::{deepest, depth_inside, from_nearest, grid, inset};
use crate::{
    flat_radius, levels, positive, stands, top, Cutting, Direction, End, OpsError, Steps, EPS,
};

/// How far inside the walls each loop of a pocket path runs, innermost
/// first, for a tool whose end is flat to `r` from its axis in an outline
/// that never turns inward and whose deepest point is `deepest` inside.
///
/// The outermost loop runs `first` inside the walls: the tool's radius,
/// so its side is on them, or farther. The others step in from it by the
/// stepover.
///
/// A loop cuts everything from itself to `r` farther in, and the
/// next loop in cuts everything within `r` of itself. Along the
/// straight sides those meet whatever the stepover. At a corner they may
/// not: the next loop's corner lies farther from this one's than the
/// stepover, the more so the sharper the corner. `clears` says whether
/// two loops, the outer then the inner, leave nothing standing between
/// them. Where a loop a stepover in would not, it is put `r` in
/// instead, which always does, and the stepover is counted on from
/// there.
///
/// The tool must go over the deepest point and not only up to it. If the
/// last of those loops is `r` or more short of it, one more is
/// added half of `r` short of it.
fn loops(
    first: f64,
    r: f64,
    stepover: f64,
    deepest: f64,
    clears: impl Fn(f64, f64) -> bool,
) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    // Whether two loops leave something standing between them. Loops no
    // more than `r` apart never do.
    let parted = |outer: f64, inner: f64| inner - outer > r + EPS && !clears(outer, inner);
    // The loops step in from `from`, and `k` of them have.
    let (mut from, mut k) = (first, 0.0);
    while from + k * stepover < deepest - EPS {
        let at = from + k * stepover;
        match out.last() {
            Some(&outer) if parted(outer, at) => {
                out.push(outer + r);
                (from, k) = (outer + r, 1.0);
            }
            _ => {
                out.push(at);
                k += 1.0;
            }
        }
    }
    if let Some(&last) = out.last() {
        if last <= deepest - r + EPS {
            let middle = deepest - 0.5 * r;
            if parted(last, middle) {
                out.push(last + r);
            }
            out.push(middle);
        }
    }
    out.reverse();
    out
}

/// Whether a tool whose end is flat to `r` from its axis that goes round the loops `outer` and
/// `inner` inside an outline that never turns inward leaves nothing
/// standing between them.
///
/// From the outer loop the tool cuts everything less than `r` farther
/// in. What is left is the outline set in by `outer + r`, and the
/// farthest of it from the inner loop is one of its corners. From the
/// inner loop the tool cuts everything less than `r` from it.
fn clears(outline: &[[f64; 2]], r: f64, outer: f64, inner: f64) -> bool {
    let within = inset(outline, inner);
    inset(outline, outer + r)
        .iter()
        .all(|&corner| -depth_inside(&within, corner) <= r - EPS)
}

/// A path that clears a pocket: everything standing over a flat floor
/// inside its outline.
///
/// As `pocket_round` with no chord tolerance: for a floor whose outline
/// never turns inward, which needs none.
pub fn pocket(
    flat: &Region,
    tool: &Tool,
    stock: &Stock,
    how: &Cutting,
    direction: Direction,
    setup: SetupId,
    id: ToolId,
) -> Result<Path, OpsError> {
    pocket_round(flat, tool, stock, how, direction, None, setup, id)
}

/// A path that clears a pocket: everything standing over a flat floor
/// inside its outline, however the outline turns.
///
/// The outline is a wall. The tool's centre never comes nearer to it than
/// the tool's radius. The pocket is cut in closed loops, the innermost
/// first and the ones along the walls last. Each loop starts at its
/// corner nearest the outline's first point, and the tool comes straight
/// down the tool axis onto it and lifts clear after it.
///
/// What stands over the floor is cut in levels from the top down, evenly
/// deep and none deeper than the stepdown, the last at the floor. Every
/// level is all the loops, and the tool lifts to its travel height
/// between loops and between levels alike. The path is refused when one
/// level is deeper than the flutes are long, and not because the pocket
/// is: in a pocket deeper than the flutes a shank as wide as the cutter
/// rubs the walls, and that is for checking to find.
///
/// With stock to leave on the floor the path stops that far above it:
/// the last level is that high. With stock to leave on the walls it
/// stops that far off them: the loops along the walls run a radius and
/// that stock inside them. Each is stated apart, and either without the
/// other.
///
/// In an outline with straight edges that never turns inward nothing
/// the tool can reach is left standing, whatever the stepover: where two loops a stepover
/// apart would leave material between their corners, the inner one runs
/// a radius from the outer instead, and the innermost loop takes the
/// tool over the middle.
///
/// Where the outline turns inward its corner points at the tool, and a
/// loop goes round it on an arc about the corner. The arc is written as
/// chords that lie beyond it and no farther from it than `chord`, in
/// millimetres, or than the tool's radius if that is less. Such an
/// outline needs a `chord`; one with straight edges that never turns
/// inward does not, and its loops are the same with one or without.
///
/// Beside an arc of the outline a loop goes on an arc about the same
/// centre, written as chords no farther from it than `chord` and on the
/// side of it away from the wall: inside an arc that bulges outward the
/// chords end on the loop's arc, and round one that turns inward they
/// touch it. Either way they end on one circle. An arc set in past its
/// own centre is no part of a loop. An outline with an arc needs a
/// `chord`.
///
/// Inside an outline that turns inward or has an arc the loops lie no
/// farther apart than the tool's radius, whatever the stepover, and a loop is cut
/// wherever one fits: in each part of the floor the tool cannot pass
/// between at that distance from the walls. So everything the tool can
/// reach is cut. Where a part of the floor, or a neck of it the tool
/// passes along, ends between two such distances, with its middle no
/// nearer the outer loops than the tool's radius less `chord`, those
/// loops only come up to it: one more is cut half the radius inside
/// them, so the tool goes over it. The tool travels between loops above
/// the highest stock anywhere in the box round the outline.
///
/// An island of the floor is a wall too, with straight edges or arcs,
/// and the floor is planned as one whose outline turns inward: it needs a `chord`, and the tool's centre
/// never comes nearer an island than the tool's radius, or the radius
/// and the stock to leave. A loop that goes round an island runs the
/// other way round from one that runs along the outline, so that a climb
/// cut is a climb cut on both. Where the tool cannot pass between an
/// island and the outline, or between two islands, what stands there is
/// left and the rest is cut.
///
/// Only a flat-ended tool is planned for. Its corner may be round: then
/// it leaves a floor flat only as far from its axis as the flat inside
/// the corner reaches, so wherever loops would lie too far apart for a
/// tool of that flat's radius they are put as near as one needs, and no
/// cusp is left between them. Along the walls it leaves what its corner
/// does not reach.
///
/// Where walls that stand on the floor have a round at their foot, the
/// tool never cuts into it, and leaves on it no less than the lesser of
/// the stock to leave on the floor and on the walls. With a corner as
/// large as the round, or no smaller than it by more than the stock to
/// leave on the floor, the loops along the walls run where they would
/// without the round. With a smaller one they run as much farther from
/// the walls as keeps the corner inside the round, and what that leaves
/// beside the walls is for another tool: with the same stock to leave on
/// both, as much farther as the round is larger than the corner and that
/// stock together. They do so all round the floor, by what the largest
/// round of its walls needs. A floor the tool fits on only nearer the
/// walls than that is refused.
#[allow(clippy::too_many_arguments)]
pub fn pocket_round(
    flat: &Region,
    tool: &Tool,
    stock: &Stock,
    how: &Cutting,
    direction: Direction,
    chord: Option<f64>,
    setup: SetupId,
    id: ToolId,
) -> Result<Path, OpsError> {
    pocket_entered(
        flat,
        tool,
        stock,
        how,
        direction,
        chord,
        Entry::Plunge,
        setup,
        id,
    )
}

/// A path that clears a pocket as `pocket_round` does, with the way the
/// tool comes down into material stated.
///
/// With `Entry::Plunge` in a floor walled all round, the path is
/// `pocket_round`'s: the tool comes straight down onto every loop and
/// lifts after it.
///
/// An edge of the floor's outline with no material beyond it is an open
/// edge and not a wall. Which edges are open is read from the stock: an
/// edge is open when nothing stands above the height the path cuts down
/// to anywhere in the strip a tool's diameter wide beyond it, along all
/// of its length. Only an outline that never turns inward, with no
/// island in it, has open edges. The loops are then set in from an outline whose open edges
/// stand a tool's diameter, and the stock to leave, beyond where the
/// material begins, however far past it the edge is drawn: the loop
/// along an open edge runs the tool a radius clear of the material, and
/// the whole floor is cleared out to its open edges.
///
/// With any other entry, or with an open edge, the tool reaches each
/// loop's start the first of these ways that can be done:
///
/// 1. It stays down and feeds straight across from the loop it has just
///    cut, where that way keeps its radius and the stock to leave from
///    the walls.
/// 2. It comes straight down onto the start, where that is in air.
/// 3. It comes straight down onto the start of an earlier loop of the
///    level, which that loop cut clear, and feeds across from there.
/// 4. It comes straight down in air beyond an open edge, on the loop
///    along that edge, and feeds in square across the edge.
/// 5. It comes down by the entry.
///
/// It lifts only before the last three, and after the level's last loop.
///
/// A descent is in air when no material stands in the way of any of the
/// tool's end, from the height it travels at down to the height it cuts
/// at. That is read from the stock as it is when the path starts, at
/// points of the end no farther apart than the stock's cell and by the
/// stock's exact distance down each. Material the tool's side only
/// touches is not in its way.
///
/// By a ramp the tool comes straight down onto the loop's start as far
/// as the level's top, which is in air, and then goes down along the
/// loop at the plunge feed in whole laps, as many as keep every move no
/// steeper than the angle. The loop is then cut at its height like any
/// other, so no slope is left. A loop shorter round than the tool is
/// wide is no way down: it is cut after the next loop that is one, and
/// reached from that. A floor with no loop long enough is refused.
///
/// By a helix it comes straight down as far as the level's top onto a
/// circle, goes down the circle at the plunge feed in whole laps no
/// steeper than the angle, and feeds across to the loop's start. The
/// circle is centred on the start where it fits there, and otherwise as
/// near the start as it fits, on the line midway between the two moves
/// that meet at the start, away from the walls. It is written as chords within
/// `chord` of it, which a helix therefore needs. A circle that would
/// bring the tool nearer the walls than its radius and the stock to
/// leave wherever it is put on that line is refused.
#[allow(clippy::too_many_arguments)]
pub fn pocket_entered(
    flat: &Region,
    tool: &Tool,
    stock: &Stock,
    how: &Cutting,
    direction: Direction,
    chord: Option<f64>,
    entry: Entry,
    setup: SetupId,
    id: ToolId,
) -> Result<Path, OpsError> {
    let (path, _) = pocket_in_passes(flat, tool, stock, how, direction, chord, entry, setup, id)?;
    Ok(path)
}

/// The path [`pocket_entered`] gives, without its passes that meet no
/// material in the stock, to within `tolerance`, in millimetres. Where
/// every loop is come down onto and lifted from on its own, a plunge
/// into a floor walled all round, each loop at each level is a pass.
/// Otherwise the loops of a level are reached from one another, and a
/// level is one pass. With a pass left out the tool goes at its travel
/// height from where it lifted to where it next comes down, and where
/// that would meet material the pass is kept. A pocket none of whose
/// passes meets material is given whole.
#[allow(clippy::too_many_arguments)]
pub fn pocket_less_air(
    flat: &Region,
    tool: &Tool,
    stock: &Stock,
    how: &Cutting,
    direction: Direction,
    chord: Option<f64>,
    entry: Entry,
    setup: SetupId,
    id: ToolId,
    tolerance: f64,
) -> Result<Path, OpsError> {
    let (path, passes) =
        pocket_in_passes(flat, tool, stock, how, direction, chord, entry, setup, id)?;
    Ok(less_air(stock, tool, path, &passes, tolerance))
}

/// The path [`pocket_less_air`] gives, without the stretches inside a
/// pass that meet no material either: where the loops would go on in air
/// for longer than lifting, going over and coming down again takes, the
/// tool lifts along its axis from a pose of the pass, goes at its travel
/// height and comes down its axis onto a later pose of it, at the plunge
/// feed. Beside each stretch that cuts, the tool's radius of the way in
/// air is kept. Every pose kept is on the way [`pocket_entered`] gives,
/// a straight step divided where a stretch begins or ends, and a
/// move put in that would meet material is not put in: the tool comes
/// straight down only where it stood in air. The lift and the way over
/// are counted with `rapid`, or with none at the fastest feed of the
/// path, and the ways down and lifts as `approach` has them go once
/// [`crate::approached`] has divided them.
#[allow(clippy::too_many_arguments)]
pub fn pocket_trimmed(
    flat: &Region,
    tool: &Tool,
    stock: &Stock,
    how: &Cutting,
    direction: Direction,
    chord: Option<f64>,
    entry: Entry,
    setup: SetupId,
    id: ToolId,
    tolerance: f64,
    rapid: Option<Rapid>,
    approach: Option<Approach>,
) -> Result<Path, OpsError> {
    let (path, passes) =
        pocket_in_passes(flat, tool, stock, how, direction, chord, entry, setup, id)?;
    Ok(trimmed(
        stock,
        tool,
        path,
        &passes,
        &[],
        tolerance,
        how.plunge,
        rapid,
        approach,
    ))
}

/// The path [`pocket_entered`] gives, and the step each of its passes
/// begins at.
#[allow(clippy::too_many_arguments)]
fn pocket_in_passes(
    flat: &Region,
    tool: &Tool,
    stock: &Stock,
    how: &Cutting,
    direction: Direction,
    chord: Option<f64>,
    entry: Entry,
    setup: SetupId,
    id: ToolId,
) -> Result<(Path, Vec<usize>), OpsError> {
    let (end, leave, leave_wall) = sound(tool, how, chord, entry)?;
    let r = end.r;
    // How far off the walls the tool's side stays: the stock to leave on
    // them, and as much more as the rounds at their foot need.
    let foot = flat
        .island_feet()
        .iter()
        .copied()
        .fold(flat.foot(), f64::max);
    let aside = end.aside(foot, leave_wall, leave);
    // What is said of a floor the tool does not fit on.
    let no_room = || {
        if aside > leave_wall {
            let corner = end.corner;
            OpsError::Foot { corner, foot }
        } else {
            OpsError::NoRoom
        }
    };
    let opened = opened(flat, stock, r, leave, aside);
    // The outline the loops are set in from: the floor's own, or the
    // one its open edges give.
    let extended = opened
        .as_ref()
        .map(|open| Outline::polygon(open.outline.clone()));
    let outline = extended.as_ref().unwrap_or(flat.true_outline());
    let islands = flat.true_islands();
    // Whether no loop goes round a corner or along an arc: the outline
    // never turns inward and has straight edges, and no island is in it.
    let sharp = flat.is_convex() && !flat.has_arc();
    // How far inside the walls the loops along them run.
    let first = r + aside;
    // How far from its axis the tool leaves a floor flat.
    let reach = end.flat();

    // How far inside the walls each loop runs, innermost first, and the
    // loops that run there.
    let mut rings: Vec<(f64, Vec<Vec<[f64; 2]>>)> = Vec::new();
    if sharp {
        let corners = outline.corners();
        let deepest = deepest(corners);
        if deepest <= first + EPS {
            return Err(no_room());
        }
        let clears = |outer, inner| clears(corners, reach, outer, inner);
        // No farther apart than the flat of the tool's end is wide.
        let stepover = how.stepover.min(2.0 * reach);
        for by in loops(first, reach, stepover, deepest, clears) {
            rings.push((by, vec![inset(corners, by)]));
        }
    } else {
        // A loop cuts everything from itself to as far in as the tool's
        // end is flat, so loops no farther apart than that leave nothing
        // between them. A chord no farther from its arc than that leaves
        // nothing between the two.
        let (step, chord) = (how.stepover.min(reach), chord.map(|c| c.min(reach)));
        // Loops a step apart that are as far apart as the flat reaches,
        // or nearer that than the chord tolerance, may only come up to a
        // place between them and not over it.
        let graze = chord.filter(|&c| step > reach - c);
        for k in 0.. {
            let by = first + k as f64 * step;
            let at = offset_within(outline, islands, by, chord)?;
            if let (Some(c), Some(&(last, _))) = (graze, rings.last()) {
                // The floor no farther in than the flat reaches from the
                // last loops, less the chord tolerance, is split or ended
                // differently from the floor this far in: some of it ends
                // in between, where the last loops only come up to it.
                if offset_within(outline, islands, last + reach - c, chord)?.len() != at.len() {
                    let middle = last + 0.5 * reach;
                    rings.push((middle, offset_within(outline, islands, middle, chord)?));
                }
            }
            if at.is_empty() {
                break;
            }
            rings.push((by, at));
        }
        if rings.is_empty() {
            return Err(no_room());
        }
        rings.reverse();
    }

    let (lo, hi) = outline.bounds();
    let inside =
        grid(lo, hi, stock.cell()).filter(|&uv| depth_within(outline, islands, uv) >= aside);
    let stands = stands(flat, leave, stock, inside)?;
    let levels = levels(stands, how.stepdown, tool)?;
    let mut clear = leave + stands;
    if !sharp {
        // The straight way from one loop to the next may leave the
        // outline, but not the box round it.
        clear = clear.max(top(flat, 0.0, stock, grid(lo, hi, stock.cell())));
    }
    let travel = clear + how.lift;

    let mut path = Steps {
        on: flat,
        steps: Vec::new(),
    };
    // Each loop from where it starts, the way it is cut, and whether it
    // runs along the walls.
    let mut cuts: Vec<(Vec<[f64; 2]>, Contact)> = Vec::new();
    for (by, at) in rings {
        for ring in at {
            let mut ring = from_nearest(ring, flat.outline()[0]);
            // Counter-clockwise seen from the tool puts the material on
            // the right of a cutter turning clockwise: a climb cut inside
            // a wall.
            if direction == Direction::Conventional {
                ring[1..].reverse();
            }
            let contact = if by <= first + EPS {
                Contact::Flank
            } else {
                Contact::Face
            };
            cuts.push((ring, contact));
        }
    }
    let descent = Descent {
        on: flat,
        stock,
        entry,
        walls: std::iter::once(outline).chain(islands).collect(),
        first,
        r,
        chord,
        travel,
        feed: how.feed,
        plunge: how.plunge,
        open: opened.as_ref(),
    };
    // The height each level cuts down from.
    let mut top = leave + stands;
    let mut passes = Vec::new();
    for above in levels {
        let height = leave + above;
        if !descent.each_alone() {
            passes.push(path.steps.len());
        }
        // The starts of the loops cut at this height, and the loops that
        // wait for a later one to be cut before the tool can reach them.
        let mut before: Vec<[f64; 2]> = Vec::new();
        let mut waiting: Vec<usize> = Vec::new();
        for k in 0..cuts.len() {
            // The loops to cut now, the next of them last.
            let mut next = vec![k];
            while let Some(i) = next.pop() {
                let (ring, contact) = &cuts[i];
                if descent.each_alone() {
                    passes.push(path.steps.len());
                }
                if !descent.arrive(&mut path, &before, ring, top, height)? {
                    waiting.push(i);
                    continue;
                }
                for &corner in ring[1..].iter().chain(&ring[..1]) {
                    path.cut(corner, height, *contact, how.feed);
                }
                if descent.each_alone() {
                    path.go(ring[0], travel);
                } else {
                    before.push(ring[0]);
                    next.extend(waiting.drain(..).rev());
                }
            }
        }
        if !waiting.is_empty() {
            return Err(OpsError::NoRamp);
        }
        if let Some(&last) = before.last() {
            path.go(last, travel);
        }
        top = height;
    }
    let path = Path {
        setup,
        tool: id,
        steps: path.steps,
    };
    Ok((path, passes))
}

/// What [`pocket_entered`] refuses before it looks at the floor or the
/// stock: a tool that is not sound or has no flat end, choices a tool
/// cannot move with, a chord tolerance that is none, and a way down
/// whose own numbers are not ones a tool can come down by. Gives the
/// tool's end and the stock to leave, on the floor and on the walls, as
/// lengths.
pub(crate) fn sound(
    tool: &Tool,
    how: &Cutting,
    chord: Option<f64>,
    entry: Entry,
) -> Result<(End, f64, f64), OpsError> {
    let (end, leave) = flat_radius(tool, how)?;
    let leave_wall = crate::left(how.leave_wall)?;
    let r = end.r;
    // A tolerance too small to change the radius it is added to is none.
    if chord.is_some_and(|c| !(positive(c) && r + c > r)) {
        return Err(OpsError::Chord);
    }
    entry.check(chord)?;
    Ok((end, leave, leave_wall))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outline::{bounds, offset};
    use crate::tests::{
        by_level, deepest_bite, dumbbell, endmill, findings, l_shape, leaning, raised, round_blank,
        u_shape, HOW,
    };
    use bedev_math::{P3, V3};
    use bedev_path::Motion;
    use bedev_surface::ToolSide;
    use bedev_tool::Silhouette;

    fn ids() -> (SetupId, ToolId) {
        (SetupId(0), ToolId(1))
    }

    /// A 24 by 16 pocket, 4 deep, on a leaning frame.
    fn leaning_case() -> (Region, Stock) {
        let (origin, u, v) = leaning();
        let outline = vec![[-12.0, -8.0], [12.0, -8.0], [12.0, 8.0], [-12.0, 8.0]];
        let flat = Region::new(origin, u, v, outline).expect("flat");
        let stock = round_blank(&flat, 30.0, 8.0, 4.0);
        (flat, stock)
    }

    fn cut(flat: &Region, stock: &Stock, direction: Direction) -> Path {
        let (setup, id) = ids();
        pocket(flat, &endmill(6.0), stock, &HOW, direction, setup, id).expect("path")
    }

    #[test]
    fn loops_step_in_from_the_wall_and_reach_the_middle() {
        let loops = |r: f64, s: f64, d: f64| loops(r, r, s, d, |_, _| true);
        assert_eq!(
            loops(5.0, 4.0, 30.0),
            [29.0, 25.0, 21.0, 17.0, 13.0, 9.0, 5.0]
        );
        // A stepover wider than the radius would leave the middle
        // standing, so one more loop goes half a radius short of it.
        assert_eq!(loops(3.0, 5.0, 12.5), [11.0, 8.0, 3.0]);
        // So does a loop that only comes up to the middle.
        assert_eq!(loops(3.0, 3.0, 9.0), [7.5, 6.0, 3.0]);
        for (r, s, d) in [
            (5.0, 4.0, 30.0),
            (3.0, 5.0, 12.5),
            (3.0, 6.0, 20.0),
            (2.0, 0.7, 9.1),
        ] {
            let l = loops(r, s, d);
            assert_eq!(l[l.len() - 1], r);
            assert!(l[0] >= d - r - 1e-9 && l[0] < d);
            assert!(l.windows(2).all(|w| w[0] > w[1] && w[0] - w[1] <= s + 1e-9));
        }
    }

    #[test]
    fn the_tools_centre_never_comes_nearer_the_wall_than_its_radius() {
        let (flat, stock) = leaning_case();
        for direction in [Direction::Climb, Direction::Conventional] {
            let path = cut(&flat, &stock, direction);
            for s in &path.steps {
                let (uv, h) = flat.locate(s.pose.tip);
                assert!(depth_inside(flat.outline(), uv) >= 3.0 - 1e-9, "{uv:?}");
                assert!(h >= -1e-9, "never below the floor");
                assert_eq!(s.pose.axis, flat.axis());
            }
        }
    }

    #[test]
    fn each_loop_comes_down_onto_its_start_closes_and_lifts_clear() {
        let (flat, stock) = leaning_case();
        let path = cut(&flat, &stock, Direction::Climb);
        let at: Vec<([f64; 2], f64)> = path.steps.iter().map(|s| flat.locate(s.pose.tip)).collect();
        let mut i = 0;
        let mut rings = 0;
        while i < at.len() {
            assert_eq!(path.steps[i].motion, Motion::Reposition);
            assert!((at[i].1 - 9.0).abs() < 1e-6, "a lift above the stock");
            let start = at[i].0;
            assert_eq!(
                path.steps[i + 1].motion,
                Motion::Cut {
                    contact: Contact::Face,
                    feed: HOW.plunge
                }
            );
            let mut j = i + 1;
            while path.steps[j].motion != Motion::Reposition {
                assert!(at[j].1.abs() < 1e-9, "cut at the floor");
                j += 1;
            }
            let apart = |a: [f64; 2]| (a[0] - start[0]).abs().max((a[1] - start[1]).abs());
            assert!(apart(at[j - 1].0) < 1e-9, "the loop closes");
            assert!(apart(at[j].0) < 1e-9, "the lift is straight up");
            rings += 1;
            i = j + 1;
        }
        assert_eq!(rings, loops(3.0, 3.0, HOW.stepover, 8.0, |_, _| true).len());
    }

    #[test]
    fn the_last_loop_runs_the_tools_side_along_the_wall() {
        let (flat, stock) = leaning_case();
        let path = cut(&flat, &stock, Direction::Climb);
        let flank: Vec<f64> = path
            .steps
            .iter()
            .filter(|s| {
                matches!(
                    s.motion,
                    Motion::Cut {
                        contact: Contact::Flank,
                        ..
                    }
                )
            })
            .map(|s| depth_inside(flat.outline(), flat.locate(s.pose.tip).0))
            .collect();
        assert_eq!(flank.len(), 4);
        assert!(flank.iter().all(|d| (d - 3.0).abs() < 1e-9));
        assert!(matches!(
            path.steps[path.steps.len() - 2].motion,
            Motion::Cut {
                contact: Contact::Flank,
                ..
            }
        ));
    }

    /// Twice the area the cutting moves of the first loop go round.
    fn turn(flat: &Region, path: &Path) -> f64 {
        let ring: Vec<[f64; 2]> = path.steps[1..]
            .iter()
            .take_while(|s| s.motion != Motion::Reposition)
            .map(|s| flat.locate(s.pose.tip).0)
            .collect();
        (0..ring.len())
            .map(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum()
    }

    #[test]
    fn a_climb_cut_goes_round_counter_clockwise_and_a_conventional_one_clockwise() {
        let (flat, stock) = leaning_case();
        let climb = cut(&flat, &stock, Direction::Climb);
        let conventional = cut(&flat, &stock, Direction::Conventional);
        assert!(turn(&flat, &climb) > 0.0);
        assert!(turn(&flat, &conventional) < 0.0);
        assert_eq!(climb.steps[0], conventional.steps[0], "from the same start");
    }

    #[test]
    fn the_cut_clears_the_pocket_to_its_floor_and_leaves_the_walls() {
        let (flat, stock) = leaning_case();
        let tool = endmill(6.0);
        let path = cut(&flat, &stock, Direction::Climb);
        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        let axis = flat.axis();
        for uv in grid([-16.0, -12.0], [16.0, 12.0], 1.0) {
            let inside = depth_inside(flat.outline(), uv);
            let top = after.top_above(flat.at(uv, -3.0), axis);
            // A corner keeps what a round tool cannot reach.
            let in_a_corner = uv[0].abs() > 9.0 && uv[1].abs() > 5.0;
            if inside >= 0.05 && !in_a_corner {
                assert!((top - 3.0).abs() < 1e-6, "{uv:?} stands {top}");
            } else if inside <= -0.01 {
                assert!((top - 7.0).abs() < 1e-6, "the wall at {uv:?} stands {top}");
            }
        }
    }

    #[test]
    fn the_path_gouges_nothing_and_travels_through_no_material() {
        let (flat, stock) = leaning_case();
        for direction in [Direction::Climb, Direction::Conventional] {
            let path = cut(&flat, &stock, direction);
            // The part is the blank less everything over the floor.
            let blank = stock.blank().clone();
            let part = |p: P3| blank.distance(p).max(-flat.distance_above(p));
            assert_eq!(findings(&part, &endmill(6.0), &stock, &path), vec![]);
        }
    }

    #[test]
    fn a_pocket_the_tool_does_not_fit_is_refused() {
        let slot = vec![[0.0, 0.0], [20.0, 0.0], [20.0, 6.0], [0.0, 6.0]];
        let flat = Region::new(P3::ORIGIN, V3::X, V3::Y, slot).expect("flat");
        let stock = round_blank(&flat, 30.0, 8.0, 4.0);
        let (setup, id) = ids();
        assert_eq!(
            pocket(
                &flat,
                &endmill(6.0),
                &stock,
                &HOW,
                Direction::Climb,
                setup,
                id
            ),
            Err(OpsError::NoRoom)
        );
        assert!(pocket(
            &flat,
            &endmill(5.0),
            &stock,
            &HOW,
            Direction::Climb,
            setup,
            id
        )
        .is_ok());
    }

    #[test]
    fn a_pocket_deeper_than_the_flutes_is_refused() {
        let (flat, stock) = leaning_case();
        let mut short = endmill(6.0);
        short.flute_len = Some(3.0);
        short.shank_dia = Some(6.0);
        let (setup, id) = ids();
        match pocket(&flat, &short, &stock, &HOW, Direction::Climb, setup, id) {
            Err(OpsError::TooDeep { level, cuts }) => {
                assert!((level - 4.0).abs() < 1e-6 && cuts == 3.0)
            }
            other => panic!("{other:?}"),
        }
    }

    /// The chord tolerance the floors that turn inward are cut with.
    const CHORD: f64 = 0.01;

    /// A floor on a leaning frame, 4 deep in a round blank.
    fn leaning_floor(outline: Vec<[f64; 2]>) -> (Region, Stock) {
        let (origin, u, v) = leaning();
        let flat = Region::new(origin, u, v, outline).expect("flat");
        let stock = round_blank(&flat, 30.0, 8.0, 4.0);
        (flat, stock)
    }

    /// Floors that turn inward: an L, a U, two squares joined by a neck
    /// the tool passes, and two joined by one it does not.
    fn floors() -> Vec<(Region, Stock)> {
        [l_shape(), u_shape(), dumbbell(4.0), dumbbell(2.0)]
            .into_iter()
            .map(leaning_floor)
            .collect()
    }

    fn cut_round(flat: &Region, stock: &Stock, how: &Cutting, direction: Direction) -> Path {
        let (setup, id) = ids();
        pocket_round(
            flat,
            &endmill(6.0),
            stock,
            how,
            direction,
            Some(CHORD),
            setup,
            id,
        )
        .expect("path")
    }

    /// Where each loop of a path goes, its start first and last, and
    /// whether it is cut with the tool's flank.
    fn rings(flat: &Region, path: &Path) -> Vec<(Vec<[f64; 2]>, bool)> {
        let mut rings = Vec::new();
        let mut i = 0;
        while i < path.steps.len() {
            assert_eq!(path.steps[i].motion, Motion::Reposition);
            let start = flat.locate(path.steps[i].pose.tip).0;
            let mut j = i + 1;
            let mut ring = Vec::new();
            while path.steps[j].motion != Motion::Reposition {
                let (uv, h) = flat.locate(path.steps[j].pose.tip);
                assert!(h.abs() < 1e-9, "cut at the floor");
                ring.push(uv);
                j += 1;
            }
            let apart = |a: [f64; 2]| (a[0] - start[0]).abs().max((a[1] - start[1]).abs());
            assert!(apart(ring[0]) < 1e-9, "straight down");
            assert!(apart(ring[ring.len() - 1]) < 1e-9, "the loop closes");
            assert!(
                apart(flat.locate(path.steps[j].pose.tip).0) < 1e-9,
                "straight up"
            );
            let flank = matches!(
                path.steps[j - 1].motion,
                Motion::Cut {
                    contact: Contact::Flank,
                    ..
                }
            );
            rings.push((ring, flank));
            i = j + 1;
        }
        rings
    }

    /// Twice the area a loop goes round.
    fn area(ring: &[[f64; 2]]) -> f64 {
        ring.windows(2)
            .map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1])
            .sum()
    }

    #[test]
    fn in_a_floor_that_turns_inward_the_tools_centre_never_comes_nearer_a_wall_than_its_radius() {
        for (flat, stock) in floors() {
            for direction in [Direction::Climb, Direction::Conventional] {
                let path = cut_round(&flat, &stock, &HOW, direction);
                assert!(path.steps.iter().all(|s| s.pose.axis == flat.axis()));
                for (ring, _) in rings(&flat, &path) {
                    for w in ring.windows(2) {
                        // Along each move, not only at its ends.
                        for i in 0..=8 {
                            let t = i as f64 / 8.0;
                            let uv = [
                                w[0][0] + (w[1][0] - w[0][0]) * t,
                                w[0][1] + (w[1][1] - w[0][1]) * t,
                            ];
                            let off = depth_inside(flat.outline(), uv);
                            assert!(off >= 3.0 - 1e-9, "{uv:?} is {off} off");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_cut_clears_all_the_tool_can_reach_of_a_floor_that_turns_inward_and_leaves_the_walls() {
        let tool = endmill(6.0);
        for (flat, stock) in floors() {
            // Where the tool's centre may be: within the loops along the
            // walls.
            let may = offset(flat.outline(), 3.0, ToolSide::Inside, Some(CHORD)).expect("loops");
            // At the radius, and at the widest stepover there is.
            for stepover in [3.0, 6.0] {
                let how = Cutting { stepover, ..HOW };
                let path = cut_round(&flat, &stock, &how, Direction::Climb);
                let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
                let axis = flat.axis();
                let (mut cleared, mut kept) = (0, 0);
                for uv in grid([-26.0, -14.0], [26.0, 16.0], 0.5) {
                    let base = flat.at(uv, -3.0);
                    if stock.top_above(base, axis) < 7.0 - 1e-6 {
                        continue;
                    }
                    let top = after.top_above(base, axis);
                    // How far the nearest place the centre may be is.
                    let away = may
                        .iter()
                        .map(|ring| (-depth_inside(ring, uv)).max(0.0))
                        .fold(f64::INFINITY, f64::min);
                    if away <= 3.0 - 0.05 {
                        assert!((top - 3.0).abs() < 1e-6, "{uv:?} stands {top}");
                        cleared += 1;
                    } else if depth_inside(flat.outline(), uv) <= -0.01 {
                        assert!((top - 7.0).abs() < 1e-6, "the wall at {uv:?} stands {top}");
                    } else if away >= 3.0 + 0.05 {
                        // Inside the walls and out of the tool's reach.
                        assert!((top - 7.0).abs() < 1e-6, "{uv:?} stands {top}");
                        kept += 1;
                    }
                }
                assert!(cleared > 800 && kept > 0, "{cleared} {kept}");
            }
        }
    }

    #[test]
    fn a_path_over_a_floor_that_turns_inward_gouges_nothing_and_travels_through_no_material() {
        for (flat, stock) in floors() {
            for direction in [Direction::Climb, Direction::Conventional] {
                let path = cut_round(&flat, &stock, &HOW, direction);
                // The part is the blank less everything over the floor.
                let blank = stock.blank().clone();
                let part = |p: P3| blank.distance(p).max(-flat.distance_above(p));
                assert_eq!(findings(&part, &endmill(6.0), &stock, &path), vec![]);
            }
        }
    }

    #[test]
    fn every_loop_of_a_climb_cut_goes_counter_clockwise_and_of_a_conventional_one_clockwise() {
        for (flat, stock) in floors() {
            let climb = rings(&flat, &cut_round(&flat, &stock, &HOW, Direction::Climb));
            let conventional = rings(
                &flat,
                &cut_round(&flat, &stock, &HOW, Direction::Conventional),
            );
            assert_eq!(climb.len(), conventional.len());
            for ((a, _), (b, _)) in climb.iter().zip(&conventional) {
                assert!(area(a) > 0.0 && area(b) < 0.0);
                assert_eq!(a[0], b[0], "from the same start");
                assert!((area(a) + area(b)).abs() < 1e-9, "the same loop");
            }
        }
    }

    #[test]
    fn loops_are_cut_wherever_one_fits_the_innermost_first_and_those_along_the_walls_last() {
        // A neck 8 wide lets a tool of 6 through along the walls. A
        // stepover farther in it fits each square and not the neck.
        let (flat, stock) = leaning_floor(dumbbell(4.0));
        let found = rings(&flat, &cut_round(&flat, &stock, &HOW, Direction::Climb));
        let depths: Vec<f64> = found
            .iter()
            .map(|(ring, _)| {
                ring.iter()
                    .map(|&uv| depth_inside(flat.outline(), uv))
                    .fold(f64::INFINITY, f64::min)
            })
            .collect();
        assert_eq!(depths.len(), 3);
        assert!((depths[0] - 6.0).abs() < 1e-9 && (depths[1] - 6.0).abs() < 1e-9);
        assert!((depths[2] - 3.0).abs() < 1e-9);
        assert_eq!(
            found.iter().map(|(_, flank)| *flank).collect::<Vec<_>>(),
            [false, false, true]
        );
        // Which side of the neck a loop is on.
        let side = |ring: &[[f64; 2]]| ring[0][0];
        assert!(side(&found[0].0) < 0.0 && side(&found[1].0) > 0.0);

        // A neck 4 wide parts the squares for it altogether: two loops
        // along the walls, each with its own inside it.
        let (flat, stock) = leaning_floor(dumbbell(2.0));
        let found = rings(&flat, &cut_round(&flat, &stock, &HOW, Direction::Climb));
        assert_eq!(
            found.iter().map(|(_, flank)| *flank).collect::<Vec<_>>(),
            [false, false, true, true]
        );
        assert!(side(&found[2].0) < 0.0 && side(&found[3].0) > 0.0);
    }

    #[test]
    fn inside_an_outline_that_turns_inward_loops_lie_no_farther_apart_than_the_radius() {
        let (flat, stock) = leaning_floor(u_shape());
        let depths = |stepover: f64| -> Vec<f64> {
            let how = Cutting { stepover, ..HOW };
            rings(&flat, &cut_round(&flat, &stock, &how, Direction::Climb))
                .iter()
                .map(|(ring, _)| depth_inside(flat.outline(), ring[0]))
                .collect()
        };
        // The foot is 8 across and the arms 10: one loop at the radius,
        // and with a stepover of 1 another in each arm and the foot.
        assert_eq!(depths(6.0).len(), 1);
        assert_eq!(depths(3.0).len(), 1);
        let fine = depths(1.5);
        assert!(fine.len() > 1);
        assert!(fine.windows(2).all(|w| w[0] >= w[1] - 1e-9));
        assert!((fine[fine.len() - 1] - 3.0).abs() < 1e-9);
    }

    #[test]
    fn the_tool_travels_between_loops_above_what_stands_outside_the_floor() {
        // A blank 10 over the floor, cleared to 2 over it: 10 still
        // stands between the squares, either side of a neck the tool
        // does not pass.
        let (origin, u, v) = leaning();
        let flat = Region::new(origin, u, v, dumbbell(2.0)).expect("flat");
        let raised = Region::new(flat.at([0.0, 0.0], 2.0), u, v, dumbbell(2.0)).expect("raised");
        let blank = round_blank(&flat, 30.0, 8.0, 10.0);
        let tool = endmill(6.0);
        let first = cut_round(&raised, &blank, &HOW, Direction::Climb);
        let stock = blank.cut(&Silhouette::of(&tool), &first).expect("cut");
        let path = cut_round(&flat, &stock, &HOW, Direction::Climb);
        for s in &path.steps {
            if s.motion == Motion::Reposition {
                assert!((flat.locate(s.pose.tip).1 - 15.0).abs() < 1e-6);
            }
        }
        let whole = stock.blank().clone();
        let part = |p: P3| whole.distance(p).max(-flat.distance_above(p));
        assert_eq!(findings(&part, &tool, &stock, &path), vec![]);
    }

    #[test]
    fn a_floor_that_turns_inward_needs_a_chord_tolerance_and_one_that_does_not_needs_none() {
        let (flat, stock) = leaning_floor(l_shape());
        let (setup, id) = ids();
        let tool = endmill(6.0);
        let plan = |flat: &Region, stock: &Stock, chord| {
            pocket_round(flat, &tool, stock, &HOW, Direction::Climb, chord, setup, id)
        };
        assert_eq!(
            pocket(&flat, &tool, &stock, &HOW, Direction::Climb, setup, id),
            Err(OpsError::Chord)
        );
        for chord in [None, Some(0.0), Some(-0.01), Some(f64::NAN), Some(1e-300)] {
            assert_eq!(
                plan(&flat, &stock, chord),
                Err(OpsError::Chord),
                "{chord:?}"
            );
        }
        assert!(plan(&flat, &stock, Some(CHORD)).is_ok());
        // A tighter tolerance goes round the corner in more chords.
        let steps = |chord: f64| plan(&flat, &stock, Some(chord)).expect("path").steps.len();
        assert!(steps(0.001) > steps(0.01) && steps(0.01) > steps(0.1));

        let (flat, stock) = leaning_case();
        assert_eq!(
            plan(&flat, &stock, Some(CHORD)),
            pocket(&flat, &tool, &stock, &HOW, Direction::Climb, setup, id),
            "it changes nothing"
        );
        assert_eq!(plan(&flat, &stock, Some(0.0)), Err(OpsError::Chord));
    }

    #[test]
    fn a_floor_that_turns_inward_and_the_tool_does_not_fit_or_that_crosses_itself_is_refused() {
        let (flat, stock) = leaning_floor(l_shape());
        let (setup, id) = ids();
        let plan = |flat: &Region, dia: f64| {
            pocket_round(
                flat,
                &endmill(dia),
                &stock,
                &HOW,
                Direction::Climb,
                Some(CHORD),
                setup,
                id,
            )
        };
        // The arms are 8 wide. A tool wider than that still fits where
        // they meet, across from the corner that turns inward, until it
        // is as wide as the largest circle there.
        let widest = 16.0 * (2.0 - 2.0_f64.sqrt());
        assert_eq!(plan(&flat, widest + 0.01), Err(OpsError::NoRoom));
        assert!(plan(&flat, widest - 0.01).is_ok());
        assert!(plan(&flat, 7.5).is_ok());
        let (origin, u, v) = leaning();
        let bow = vec![[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 12.0]];
        let crossed = Region::new(origin, u, v, bow).expect("flat");
        assert_eq!(plan(&crossed, 4.0), Err(OpsError::Crosses));
    }

    /// A 24 by 16 pocket, 9 deep, on a leaning frame.
    fn deep_case() -> (Region, Stock) {
        let (flat, _) = leaning_case();
        let stock = round_blank(&flat, 30.0, 8.0, 9.0);
        (flat, stock)
    }

    fn plan(
        flat: &Region,
        tool: &Tool,
        stock: &Stock,
        how: &Cutting,
        chord: Option<f64>,
    ) -> Result<Path, OpsError> {
        let (setup, id) = ids();
        pocket_round(flat, tool, stock, how, Direction::Climb, chord, setup, id)
    }

    #[test]
    fn what_stands_in_a_pocket_is_cut_in_even_levels_from_the_top_down_each_all_the_loops() {
        let tool = endmill(6.0);
        let (l, _) = leaning_floor(l_shape());
        let l_stock = round_blank(&l, 30.0, 8.0, 9.0);
        let (flat, stock) = deep_case();
        for (flat, stock, chord) in [(flat, stock, None), (l, l_stock, Some(CHORD))] {
            let one = plan(&flat, &tool, &stock, &HOW, chord).expect("one level");
            assert_eq!(by_level(&one, |p| flat.locate(p).1).len(), 1);
            // A stepdown of all that stands, or anything more, is one
            // level.
            for stepdown in [9.0, 9.5, 1000.0] {
                let how = Cutting { stepdown, ..HOW };
                assert_eq!(plan(&flat, &tool, &stock, &how, chord).as_ref(), Ok(&one));
            }
            for (stepdown, heights) in [
                (8.9, vec![4.5, 0.0]),
                (4.0, vec![6.0, 3.0, 0.0]),
                (3.0, vec![6.0, 3.0, 0.0]),
                (2.0, vec![7.2, 5.4, 3.6, 1.8, 0.0]),
            ] {
                let how = Cutting { stepdown, ..HOW };
                let path = plan(&flat, &tool, &stock, &how, chord).expect("path");
                let levels = by_level(&path, |p| flat.locate(p).1);
                assert_eq!(levels.len(), heights.len(), "{stepdown}");
                for ((at, level), want) in levels.iter().zip(&heights) {
                    assert!((at - want).abs() < 1e-6, "{at} for {want}");
                    assert!(raised(level, &one, *at, |p| flat.locate(p)));
                }
                // The part is the blank less everything over the floor.
                let blank = stock.blank().clone();
                let part = |p: P3| blank.distance(p).max(-flat.distance_above(p));
                assert_eq!(findings(&part, &tool, &stock, &path), vec![]);
            }
        }
    }

    #[test]
    fn no_level_of_a_pocket_takes_more_than_the_stepdown_from_under_the_stocks_top() {
        let (flat, stock) = deep_case();
        let tool = endmill(6.0);
        let axis = flat.axis();
        let over: Vec<P3> = grid([-13.0, -9.0], [13.0, 9.0], 0.5)
            .map(|uv| flat.at(uv, -3.0))
            .collect();
        for stepdown in [4.0, 2.5, 9.0] {
            let how = Cutting { stepdown, ..HOW };
            let path = plan(&flat, &tool, &stock, &how, None).expect("path");
            let levels = by_level(&path, |p| flat.locate(p).1);
            let (most, after) = deepest_bite(&stock, &tool, &levels, axis, &over);
            assert!(
                most <= stepdown + 1e-6,
                "{most} at a stepdown of {stepdown}"
            );
            assert!(most > 0.5 * stepdown, "{most}");
            let whole = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
            for &p in &over {
                let (top, same) = (after.top_above(p, axis), whole.top_above(p, axis));
                assert!((top - same).abs() < 1e-6);
                let uv = flat.locate(p).0;
                let in_a_corner = uv[0].abs() > 9.0 && uv[1].abs() > 5.0;
                if depth_inside(flat.outline(), uv) >= 0.05 && !in_a_corner {
                    assert!((top - 3.0).abs() < 1e-6, "{uv:?} stands {top}");
                }
            }
        }
    }

    #[test]
    fn a_pocket_is_refused_for_a_level_deeper_than_the_flutes_and_not_for_its_whole_depth() {
        let (flat, stock) = deep_case();
        let mut short = endmill(6.0);
        short.flute_len = Some(3.0);
        short.shank_dia = Some(6.0);
        let with = |stepdown: f64| plan(&flat, &short, &stock, &Cutting { stepdown, ..HOW }, None);
        // Nine deep in three levels of three, with flutes three long.
        assert!(with(3.0).is_ok());
        assert!(with(4.0).is_ok());
        assert!(with(1.0).is_ok());
        match with(5.0) {
            Err(OpsError::TooDeep { level, cuts }) => {
                assert!((level - 4.5).abs() < 1e-6 && cuts == 3.0)
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(with(0.0).err(), Some(OpsError::Stepdown));
        assert_eq!(with(f64::NAN).err(), Some(OpsError::Stepdown));
    }

    /// How far a point is from the nearest place a tool's centre may be,
    /// when that is anywhere within these loops.
    fn away(may: &[Vec<[f64; 2]>], uv: [f64; 2]) -> f64 {
        may.iter()
            .map(|ring| (-depth_inside(ring, uv)).max(0.0))
            .fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn with_stock_to_leave_a_pocket_stops_that_far_above_its_floor_and_off_its_walls() {
        let tool = endmill(6.0);
        let (flat, stock) = leaning_case();
        let (l, l_stock) = leaning_floor(l_shape());
        let (u, u_stock) = leaning_floor(u_shape());
        for (flat, stock, chord) in [
            (flat, stock, None),
            (l, l_stock, Some(CHORD)),
            (u, u_stock, Some(CHORD)),
        ] {
            let axis = flat.axis();
            let outline = flat.outline();
            let rough = Cutting {
                stepdown: 1.5,
                leave: Some(0.5),
                leave_wall: Some(0.5),
                ..HOW
            };
            let path = plan(&flat, &tool, &stock, &rough, chord).expect("rough");
            // Three levels through the 3.5 above the stock to leave.
            let levels = by_level(&path, |p| flat.locate(p).1);
            assert_eq!(levels.len(), 3);
            assert!((levels[2].0 - 0.5).abs() < 1e-9, "{}", levels[2].0);
            assert!((levels[0].0 - levels[1].0 - 3.5 / 3.0).abs() < 1e-6);
            let at: Vec<([f64; 2], f64)> =
                path.steps.iter().map(|s| flat.locate(s.pose.tip)).collect();
            for (i, w) in at.windows(2).enumerate() {
                assert!(w[1].1 >= 0.5 - 1e-9, "never into the stock to leave");
                if path.steps[i + 1].motion == Motion::Reposition {
                    continue;
                }
                // Along each cut, not only at its ends.
                for k in 0..=8 {
                    let t = k as f64 / 8.0;
                    let uv = [
                        w[0].0[0] + (w[1].0[0] - w[0].0[0]) * t,
                        w[0].0[1] + (w[1].0[1] - w[0].0[1]) * t,
                    ];
                    let off = depth_inside(outline, uv);
                    assert!(off >= 3.5 - 1e-9, "{uv:?} is {off} off");
                }
            }
            // The part is the blank less everything over the floor.
            let blank = stock.blank().clone();
            let part = |p: P3| blank.distance(p).max(-flat.distance_above(p));
            assert_eq!(findings(&part, &tool, &stock, &path), vec![]);

            // What the tool could reach carries the stock to leave, and
            // the walls carry it too, as high as they stood.
            let left = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
            let may = offset(outline, 3.5, ToolSide::Inside, chord).expect("loops");
            let (mut carries, mut skin) = (0, 0);
            for uv in grid([-26.0, -14.0], [26.0, 16.0], 0.25) {
                let base = flat.at(uv, -3.0);
                if stock.top_above(base, axis) < 7.0 - 1e-6 {
                    continue;
                }
                let top = left.top_above(base, axis);
                let inside = depth_inside(outline, uv);
                if away(&may, uv) <= 3.0 - 0.05 {
                    assert!((top - 3.5).abs() < 1e-6, "{uv:?} stands {top}");
                    carries += 1;
                } else if inside <= 0.5 - 0.05 {
                    assert!((top - 7.0).abs() < 1e-6, "the wall at {uv:?} stands {top}");
                    skin += usize::from(inside >= 0.05);
                }
            }
            assert!(carries > 800 && skin > 100, "{carries} {skin}");

            // The same floor with none takes what was left on the floor
            // and the walls, and leaves nothing the tool can reach.
            let finish = plan(&flat, &tool, &left, &HOW, chord).expect("finish");
            assert_eq!(findings(&part, &tool, &left, &finish), vec![]);
            let done = left.cut(&Silhouette::of(&tool), &finish).expect("cut");
            let may = offset(outline, 3.0, ToolSide::Inside, chord).expect("loops");
            let mut cleared = 0;
            for uv in grid([-26.0, -14.0], [26.0, 16.0], 0.25) {
                let base = flat.at(uv, -3.0);
                if stock.top_above(base, axis) < 7.0 - 1e-6 {
                    continue;
                }
                let top = done.top_above(base, axis);
                if away(&may, uv) <= 3.0 - 0.05 {
                    assert!((top - 3.0).abs() < 1e-6, "{uv:?} stands {top}");
                    cleared += 1;
                } else if depth_inside(outline, uv) <= -0.01 {
                    assert!((top - 7.0).abs() < 1e-6, "the wall at {uv:?} stands {top}");
                }
            }
            assert!(cleared > carries, "{cleared}");
        }
    }

    #[test]
    fn stock_to_leave_on_a_pockets_floor_and_on_its_walls_is_each_its_own() {
        let tool = endmill(6.0);
        let (flat, stock) = leaning_case();
        let (l, l_stock) = leaning_floor(l_shape());
        let cases = [(flat, stock, None), (l, l_stock, Some(CHORD))];
        for (flat, stock, chord) in cases {
            let axis = flat.axis();
            let outline = flat.outline();
            for (leave, leave_wall) in [
                (Some(0.2), Some(0.6)),
                (Some(0.6), Some(0.2)),
                (None, Some(0.5)),
                (Some(0.5), None),
            ] {
                let (floor, wall) = (leave.unwrap_or(0.0), leave_wall.unwrap_or(0.0));
                let how = Cutting {
                    stepdown: 1.5,
                    leave,
                    leave_wall,
                    ..HOW
                };
                let path = plan(&flat, &tool, &stock, &how, chord).expect("path");
                // The last level is the floor's stock above the floor.
                let levels = by_level(&path, |p| flat.locate(p).1);
                let last = levels[levels.len() - 1].0;
                assert!((last - floor).abs() < 1e-9, "{last}");
                let at: Vec<([f64; 2], f64)> =
                    path.steps.iter().map(|s| flat.locate(s.pose.tip)).collect();
                // The tool's side comes to the walls' stock and no
                // nearer, along each cut.
                let mut nearest = f64::INFINITY;
                for (i, w) in at.windows(2).enumerate() {
                    assert!(w[1].1 >= floor - 1e-9, "never into the floor's stock");
                    if path.steps[i + 1].motion == Motion::Reposition {
                        continue;
                    }
                    for k in 0..=8 {
                        let t = k as f64 / 8.0;
                        let uv = [
                            w[0].0[0] + (w[1].0[0] - w[0].0[0]) * t,
                            w[0].0[1] + (w[1].0[1] - w[0].0[1]) * t,
                        ];
                        let off = depth_inside(outline, uv);
                        assert!(off >= 3.0 + wall - 1e-9, "{uv:?} is {off} off");
                        nearest = nearest.min(off);
                    }
                }
                assert!((nearest - 3.0 - wall).abs() < 1e-6, "{nearest}");
                let blank = stock.blank().clone();
                let part = |p: P3| blank.distance(p).max(-flat.distance_above(p));
                assert_eq!(findings(&part, &tool, &stock, &path), vec![]);

                // No less than the floor's stock stands anywhere over
                // the floor, and just that where the tool could reach;
                // and the walls' stock stands on the walls as high as
                // they stood.
                let left = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
                let may = offset(outline, 3.0 + wall, ToolSide::Inside, chord).expect("loops");
                let (mut carries, mut skin) = (0, 0);
                for uv in grid([-26.0, -14.0], [26.0, 16.0], 0.25) {
                    let base = flat.at(uv, -3.0);
                    if stock.top_above(base, axis) < 7.0 - 1e-6 {
                        continue;
                    }
                    let top = left.top_above(base, axis);
                    assert!(top >= 3.0 + floor - 1e-6, "{uv:?} stands {top}");
                    let inside = depth_inside(outline, uv);
                    if away(&may, uv) <= 3.0 - 0.05 {
                        assert!((top - 3.0 - floor).abs() < 1e-6, "{uv:?} stands {top}");
                        carries += 1;
                    } else if inside <= wall - 0.05 {
                        assert!((top - 7.0).abs() < 1e-6, "the wall at {uv:?} stands {top}");
                        skin += usize::from(inside >= 0.05);
                    }
                }
                assert!(carries > 800, "{carries}");
                assert!(skin > 100 || wall < 0.5, "{skin}");
            }
        }
    }

    #[test]
    fn stock_to_leave_that_fills_a_pocket_or_is_no_length_is_refused() {
        let (flat, stock) = leaning_case();
        let tool = endmill(6.0);
        let with = |leave: f64| {
            let how = Cutting {
                leave: Some(leave),
                leave_wall: Some(leave),
                ..HOW
            };
            plan(&flat, &tool, &stock, &how, None)
        };
        assert_eq!(with(-0.5).err(), Some(OpsError::Leave));
        assert_eq!(with(f64::INFINITY).err(), Some(OpsError::Leave));
        // The pocket is 16 across: a tool of 6 and 5 left on each wall
        // has no room, and 4 is all that stands over the floor.
        assert_eq!(with(5.0).err(), Some(OpsError::NoRoom));
        assert_eq!(with(4.0).err(), Some(OpsError::NothingStands));
        assert!(with(3.9).is_ok());
        assert_eq!(with(0.0), plan(&flat, &tool, &stock, &HOW, None));
        // Each is refused alone, and each alone fills the pocket its
        // own way.
        let apart = |leave: Option<f64>, leave_wall: Option<f64>| {
            let how = Cutting {
                leave,
                leave_wall,
                ..HOW
            };
            plan(&flat, &tool, &stock, &how, None).err()
        };
        assert_eq!(apart(None, Some(-0.5)), Some(OpsError::Leave));
        assert_eq!(apart(None, Some(f64::NAN)), Some(OpsError::Leave));
        assert_eq!(apart(Some(-0.5), None), Some(OpsError::Leave));
        assert_eq!(apart(None, Some(5.0)), Some(OpsError::NoRoom));
        assert_eq!(apart(Some(5.0), None), Some(OpsError::NothingStands));
        assert_eq!(apart(Some(3.9), Some(4.9)), None);
    }

    /// Outlines that never turn inward: a square of 30, an oblong, a
    /// triangle, a five-sided one and a kite with two sharp corners.
    fn shapes() -> Vec<Vec<[f64; 2]>> {
        vec![
            vec![[-15.0, -15.0], [15.0, -15.0], [15.0, 15.0], [-15.0, 15.0]],
            vec![[-12.0, -8.0], [12.0, -8.0], [12.0, 8.0], [-12.0, 8.0]],
            vec![[-14.0, -14.0], [26.0, -14.0], [-14.0, 26.0]],
            vec![
                [-15.0, -10.0],
                [20.0, -10.0],
                [24.0, 0.0],
                [0.0, 14.0],
                [-15.0, 6.0],
            ],
            vec![[-40.0, 0.0], [20.0, -12.0], [40.0, 0.0], [20.0, 12.0]],
        ]
    }

    #[test]
    fn loops_a_stepover_apart_that_would_leave_a_corner_standing_are_put_a_radius_apart() {
        let square = &shapes()[0];
        let fits = |outer: f64, inner: f64| clears(square, 3.0, outer, inner);
        // Square corners part by root two for every step in: a tool of
        // radius 3 covers the way between them up to a step of 5.12.
        let widest = 3.0 * (1.0 + 0.5_f64.sqrt());
        assert!(fits(3.0, 8.0) && fits(3.0, 3.0 + widest - 1e-6));
        assert!(!fits(3.0, 3.0 + widest + 1e-6) && !fits(3.0, 8.8));
        // A stepover that leaves nothing gives the loops it always gave.
        assert_eq!(
            loops(3.0, 3.0, 5.0, 15.0, fits),
            loops(3.0, 3.0, 5.0, 15.0, |_, _| true)
        );
        assert_eq!(loops(3.0, 3.0, 5.0, 15.0, fits), [13.0, 8.0, 3.0]);
        // One that would not gives loops a radius apart, and one over
        // the middle.
        assert_eq!(
            loops(3.0, 3.0, 5.8, 15.0, fits),
            [13.5, 12.0, 9.0, 6.0, 3.0]
        );

        for outline in shapes() {
            let deepest = deepest(&outline);
            for leave in [0.0, 0.3] {
                for k in 0..=12 {
                    let stepover = 3.0 + 0.25 * k as f64;
                    let fits = |outer: f64, inner: f64| clears(&outline, 3.0, outer, inner);
                    let found = loops(3.0 + leave, 3.0, stepover, deepest, fits);
                    assert!((found[found.len() - 1] - 3.0 - leave).abs() < 1e-12);
                    // The tool goes over the middle.
                    assert!(found[0] > deepest - 3.0 + 1e-9 && found[0] < deepest);
                    for w in found.windows(2) {
                        assert!(w[0] > w[1] && w[0] - w[1] <= stepover + 1e-9);
                        assert!(w[0] - w[1] <= 3.0 + 1e-9 || fits(w[1], w[0]), "{found:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_pocket_leaves_nothing_the_tool_can_reach_standing_whatever_the_stepover() {
        let tool = endmill(6.0);
        let (origin, u, v) = leaning();
        for (shape, outline) in shapes().into_iter().enumerate() {
            let flat = Region::new(origin, u, v, outline).expect("flat");
            let stock = round_blank(&flat, 45.0, 8.0, 2.0);
            let axis = flat.axis();
            let (lo, hi) = bounds(flat.outline());
            for (stepover, leave) in [
                (3.0, None),
                (4.5, None),
                (5.2, None),
                (5.5, None),
                (5.8, None),
                (6.0, None),
                (5.8, Some(0.3)),
                (6.0, Some(0.3)),
            ] {
                let how = Cutting {
                    stepover,
                    leave,
                    leave_wall: leave,
                    ..HOW
                };
                let path = plan(&flat, &tool, &stock, &how, None).expect("path");
                let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
                let left = leave.unwrap_or(0.0);
                // Where the tool's centre may be.
                let may = [inset(flat.outline(), 3.0 + left)];
                let mut reached = 0;
                for uv in grid(lo, hi, 0.25) {
                    if away(&may, uv) <= 3.0 - 0.05 {
                        let top = after.top_above(flat.at(uv, -3.0), axis);
                        assert!(
                            (top - 3.0 - left).abs() < 1e-6,
                            "shape {shape}, stepover {stepover}: {uv:?} stands {top}"
                        );
                        reached += 1;
                    }
                }
                assert!(reached > 3000, "{reached}");
            }
        }
    }

    #[test]
    fn a_pocket_whose_deepest_place_is_a_whole_number_of_loops_in_is_cut_there() {
        use bedev_surface::Edge;
        let ccw = |centre| Edge::Arc { centre, ccw: true };
        let block = |x: f64, y: f64| vec![[-x, -y], [x, -y], [x, y], [-x, y]];
        // Each floor is 18 across or its neck 12, so its deepest place is
        // a line 9 or 6 in: the loops along the walls run 3 in, and every
        // other loop a stepover of 3 farther. Along each the middle of
        // that line is looked at.
        let slot = Outline::new(
            block(8.0, 9.0),
            vec![Edge::Line, ccw([8.0, 0.0]), Edge::Line, ccw([-8.0, 0.0])],
        )
        .expect("a slot");
        let rounded = Outline::new(
            vec![
                [-10.0, -9.0],
                [10.0, -9.0],
                [15.0, -4.0],
                [15.0, 4.0],
                [10.0, 9.0],
                [-10.0, 9.0],
                [-15.0, 4.0],
                [-15.0, -4.0],
            ],
            vec![
                Edge::Line,
                ccw([10.0, -4.0]),
                Edge::Line,
                ccw([10.0, 4.0]),
                Edge::Line,
                ccw([-10.0, 4.0]),
                Edge::Line,
                ccw([-10.0, -4.0]),
            ],
        )
        .expect("a rounded rectangle");
        let post = Outline::polygon(vec![[10.0, -1.0], [12.0, -1.0], [12.0, 1.0], [10.0, 1.0]]);
        let floors = [
            ("a slot", slot, vec![], 8.0),
            ("a rounded rectangle", rounded, vec![], 6.0),
            (
                "a rectangle with a post",
                Outline::polygon(block(15.0, 9.0)),
                vec![post],
                6.0,
            ),
            (
                "two squares and a neck",
                Outline::polygon(dumbbell(6.0)),
                vec![],
                6.0,
            ),
            (
                "a rectangle",
                Outline::polygon(block(15.0, 9.0)),
                vec![],
                6.0,
            ),
        ];
        let tool = endmill(6.0);
        for (name, outline, islands, long) in floors {
            let (flat, stock) = crate::rounds::floor(outline, islands);
            let (setup, id) = ids();
            let path = pocket_entered(
                &flat,
                &tool,
                &stock,
                &HOW,
                Direction::Climb,
                Some(CHORD),
                Entry::Plunge,
                setup,
                id,
            )
            .expect("path");
            let blank = stock.blank().clone();
            let part = |p: P3| blank.distance(p).max(-flat.distance_above(p));
            assert_eq!(findings(&part, &tool, &stock, &path), vec![], "{name}");
            let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
            let axis = flat.axis();
            for i in 0..=200 {
                let x = long * (f64::from(i) / 100.0 - 1.0);
                for y in [0.0, 1e-6, -1e-6] {
                    let top = after.top_above(flat.at([x, y], -3.0), axis);
                    assert!((top - 3.0).abs() < 1e-6, "{name}: [{x}, {y}] stands {top}");
                }
            }
            // What checking finds left standing is in the corners the
            // tool cannot reach, and none of it on that line.
            let left = bedev_verify::leftover(&part, &after, 0.01, 64).expect("measured");
            for standing in &left.places {
                let (uv, _) = flat.locate(standing.at);
                assert!(
                    uv[1].abs() > 1.0 || uv[0].abs() > long,
                    "{name}: {standing}"
                );
            }
        }
    }

    #[test]
    fn the_loops_of_a_plunged_pocket_that_meet_no_material_are_left_out() {
        let (flat, stock) = leaning_case();
        let tool = endmill(6.0);
        let (setup, id) = ids();
        let how = Cutting {
            stepdown: 2.0,
            ..HOW
        };
        let planned = |flat: &Region, stock: &Stock| {
            let plunge = Entry::Plunge;
            pocket_in_passes(
                flat,
                &tool,
                stock,
                &how,
                Direction::Climb,
                None,
                plunge,
                setup,
                id,
            )
            .expect("path")
        };
        let (path, passes) = planned(&flat, &stock);
        // Each loop at each level is a pass: over its start, down, round
        // and up.
        let downs = path.steps.windows(2).filter(|pair| {
            pair[0].motion == Motion::Reposition && pair[1].motion != Motion::Reposition
        });
        assert_eq!(passes.len(), downs.count());
        assert!(passes.len() > 2 && passes[0] == 0);
        for &at in &passes {
            assert_eq!(path.steps[at].motion, Motion::Reposition);
            assert!(at == 0 || path.steps[at - 1].motion == Motion::Reposition);
        }
        // Through the whole blank every loop meets material.
        let less = |flat: &Region, stock: &Stock| {
            let plunge = Entry::Plunge;
            pocket_less_air(
                flat,
                &tool,
                stock,
                &how,
                Direction::Climb,
                None,
                plunge,
                setup,
                id,
                0.01,
            )
            .expect("path")
        };
        assert_eq!(less(&flat, &stock), path);

        // With a floor 2 narrower on every side cut first, only the
        // loops along the walls meet any.
        let (origin, u, v) = leaning();
        let inner = vec![[-10.0, -6.0], [10.0, -6.0], [10.0, 6.0], [-10.0, 6.0]];
        let pit = Region::new(origin, u, v, inner).expect("flat");
        let (first, _) = planned(&pit, &stock);
        let cutter = Silhouette::of(&tool);
        let pitted = stock.cut(&cutter, &first).expect("cut");
        let (whole, _) = planned(&flat, &pitted);
        let short = less(&flat, &pitted);
        assert!(short.steps.len() < whole.steps.len());
        let mut rest = whole.steps.iter();
        assert!(short
            .steps
            .iter()
            .all(|step| rest.any(|other| other == step)));
        // It cuts nothing it should not, goes through nothing, and
        // leaves what the whole path leaves.
        let blank = stock.blank().clone();
        let floor = flat.clone();
        let part = move |p: P3| blank.distance(p).max(-floor.distance_above(p));
        assert_eq!(findings(&part, &tool, &pitted, &short), vec![]);
        let (with, without) = (
            pitted.cut(&cutter, &whole).expect("cut"),
            pitted.cut(&cutter, &short).expect("cut"),
        );
        let mut seen = 0;
        with.rebuilt_since(&stock, &mut |centre, _, held| {
            let other = without.value(centre);
            if held < 0.0 || other < 0.0 {
                seen += 1;
                assert!(f64::from((held - other).abs()) <= 0.01, "{centre:?}");
            }
        });
        assert!(seen > 0);
    }
}
