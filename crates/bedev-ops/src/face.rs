//! Facing: cutting a flat region down to its plane in straight rows.

use bedev_path::{Contact, Path, SetupId, ToolId};
use bedev_stock::Stock;
use bedev_surface::Region;
use bedev_tool::Tool;

use crate::air::{less_air, trimmed, Rapid};
use crate::approach::Approach;
use crate::curved::spans_in_band;
use crate::outline::{grid, off_edge, reach_in_band};
use crate::{flat_radius, levels, stands, top, Cutting, End, OpsError, Steps, EPS};

/// Where the rows of a facing path lie across a region that reaches from
/// `lo` to `hi`, for a tool with this end.
///
/// The first row takes a strip one stepover wide off the low edge, the
/// last has the far side of the flat of the tool's end on the high edge,
/// and the rows between are evenly apart and no farther than the stepover
/// or the width of that flat. So no row cuts wider than the stepover, and
/// none leaves a cusp beside it.
fn rows(lo: f64, hi: f64, end: End, stepover: f64) -> Vec<f64> {
    let stepover = stepover.min(2.0 * end.flat());
    let (first, last) = (lo - end.r + stepover, hi - end.flat());
    if last - first <= EPS {
        return vec![last];
    }
    let n = ((last - first) / stepover - EPS).ceil().max(1.0) as usize;
    (0..=n)
        .map(|i| {
            if i == n {
                last
            } else {
                first + (last - first) * i as f64 / n as f64
            }
        })
        .collect()
}

/// One straight cut along a row, and whether the tool lifts and comes
/// down onto its start or reaches it at the feed from the cut before.
struct Stroke {
    from: [f64; 2],
    to: [f64; 2],
    lifted: bool,
}

/// A path that cuts a flat region down to its plane, or to the stock to
/// leave above it.
///
/// The outline is an open edge: the tool runs past it by its own radius at
/// both ends of every row, so it enters and leaves each row clear of the
/// region. Rows run along the region's first direction, back and forth,
/// from the low side of its second.
///
/// What stands over the region where the tool goes is cut in levels from
/// the top down, evenly deep and none deeper than the stepdown, the last
/// at the plane or the stock to leave above it. Every level is all the
/// rows, and after each the tool lifts to its travel height and comes
/// down onto the next. The path is refused when one level is deeper than
/// the flutes are long, and not because all that stands is: a shank or a
/// holder that then touches something is for checking to find.
///
/// An island of the region is not an open edge: what stands there is
/// kept. A row whose band meets an island stops with the tool's side on
/// it and begins again beyond it, as on two stretches that stay apart.
/// So what those rows do not reach is left beside an island: a strip
/// along the sides of it that the rows run along, nowhere wider than the
/// tool, and cusps along the others. A pass round the island's walls
/// takes them.
///
/// A row reaches as far as the outline does anywhere in the band the
/// tool covers, an arc of it measured as the arc it is.
///
/// Where the outline turns inward a row may meet the region in more than
/// one stretch. Stretches the tool would run together are cut as one.
/// Those that stay apart are each cut on their own, and the tool lifts
/// from one and comes down onto the next, as it does going to and from
/// such a row, so it cuts nothing between them. Between two rows of one
/// stretch each the tool goes at the feed, at the level's height.
///
/// Only a flat-ended tool is planned for. Its corner may be round: the
/// rows then lie no farther apart than the flat inside the corner is
/// wide, whatever the stepover, and the last covers the high edge with
/// that flat, so the region comes out flat.
///
/// Where the walls of an island have a round at their foot that is larger
/// than the tool's corner, the rows stop as much farther from the island,
/// and never cut into the round. A region whose outline has such walls on
/// it is refused, because the rows run past the outline.
pub fn face(
    flat: &Region,
    tool: &Tool,
    stock: &Stock,
    how: &Cutting,
    setup: SetupId,
    id: ToolId,
) -> Result<Path, OpsError> {
    let (path, _) = face_in_passes(flat, tool, stock, how, setup, id)?;
    Ok(path)
}

/// The path [`face`] gives, without its passes that meet no material in
/// the stock, to within `tolerance`, in millimetres. A pass is what the
/// tool cuts at one level between coming down and lifting: all the
/// level's rows where each is one stretch, and where rows are cut in
/// stretches that stay apart, each of those, with the rows that follow
/// it at the feed. With a pass left out the tool goes at its travel
/// height from where it lifted to where it next comes down, and where
/// that would meet material the pass is kept. A face none of whose
/// passes meets material is given whole.
pub fn face_less_air(
    flat: &Region,
    tool: &Tool,
    stock: &Stock,
    how: &Cutting,
    setup: SetupId,
    id: ToolId,
    tolerance: f64,
) -> Result<Path, OpsError> {
    let (path, passes) = face_in_passes(flat, tool, stock, how, setup, id)?;
    Ok(less_air(stock, tool, path, &passes, tolerance))
}

/// The path [`face_less_air`] gives, without the stretches inside a pass
/// that meet no material either: where the rows would go on in air for
/// longer than lifting, going over and coming down again takes, the tool
/// lifts along its axis from a pose of the pass, goes at its travel
/// height and comes down its axis onto a later pose of it, at the plunge
/// feed. Beside each stretch that cuts, the tool's radius of the way in
/// air is kept. Every pose kept is on the way [`face`] gives, a row
/// divided where a stretch begins or ends, and a move put in
/// that would meet material is not put in. The lift and the way over
/// are counted with `rapid`, or with none at the fastest feed of the
/// path, and the ways down and lifts as `approach` has them go once
/// [`crate::approached`] has divided them.
#[allow(clippy::too_many_arguments)]
pub fn face_trimmed(
    flat: &Region,
    tool: &Tool,
    stock: &Stock,
    how: &Cutting,
    setup: SetupId,
    id: ToolId,
    tolerance: f64,
    rapid: Option<Rapid>,
    approach: Option<Approach>,
) -> Result<Path, OpsError> {
    let (path, passes) = face_in_passes(flat, tool, stock, how, setup, id)?;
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

/// The path [`face`] gives, and the step each of its passes begins at.
fn face_in_passes(
    flat: &Region,
    tool: &Tool,
    stock: &Stock,
    how: &Cutting,
    setup: SetupId,
    id: ToolId,
) -> Result<(Path, Vec<usize>), OpsError> {
    let (end, leave) = sound(flat, tool, how)?;
    let r = end.r;
    let outline = flat.true_outline();
    let (lo, hi) = outline.bounds();
    // Whether every band between the outline's low and high sides
    // crosses it once: it never turns inward, has straight edges and no
    // island in it.
    let plain = flat.is_convex() && !flat.has_arc();

    let mut strokes: Vec<Stroke> = Vec::new();
    // Whether the row before was cut in one stroke.
    let mut whole = false;
    for (i, &row) in rows(lo[1], hi[1], end, how.stepover).iter().enumerate() {
        let mut spans = if plain {
            // An outline that never turns inward is crossed by every
            // band between its low and high sides, and its whole width
            // holds any band.
            vec![reach_in_band(outline.corners(), row - r, row + r).unwrap_or((lo[0], hi[0]))]
        } else {
            let mut apart: Vec<(f64, f64)> = Vec::new();
            for (from, to) in spans_in_band(outline, row - r, row + r) {
                match apart.last_mut() {
                    // The tool runs a radius past each, and so over
                    // both.
                    Some(last) if from - r <= last.1 + r => last.1 = to,
                    _ => apart.push((from, to)),
                }
            }
            if apart.is_empty() {
                apart.push((lo[0], hi[0]));
            }
            // The tool's side comes up to an island the row's band meets
            // and no farther.
            for (island, &foot) in flat.true_islands().iter().zip(flat.island_feet()) {
                // How near the island the tool's centre may come. Its
                // side is on the island, whatever the stock to leave.
                let off = r + end.clears(foot, 0.0);
                for (low, high) in spans_in_band(island, row - off, row + off) {
                    apart = apart
                        .into_iter()
                        .flat_map(|(from, to)| {
                            // Where the tool's centre runs, short of the
                            // island and beyond it.
                            let (start, end) = (from - r, to + r);
                            [(start, end.min(low - off)), (start.max(high + off), end)]
                        })
                        .filter(|(start, end)| end - start > EPS)
                        .map(|(start, end)| (start + r, end - r))
                        .collect();
                }
            }
            apart
        };
        if i % 2 == 1 {
            spans.reverse();
        }
        let lifted = !(whole && spans.len() == 1);
        whole = spans.len() == 1;
        for (from, to) in spans {
            let (mut start, mut end) = ([from - r, row], [to + r, row]);
            if i % 2 == 1 {
                std::mem::swap(&mut start, &mut end);
            }
            strokes.push(Stroke {
                from: start,
                to: end,
                lifted,
            });
        }
    }

    // Everywhere the tool might travel: the region and a radius round it.
    let boxed = || grid([lo[0] - r, lo[1] - r], [hi[0] + r, hi[1] + r], stock.cell());
    // What stands above the height the path is cut down to, and the
    // height the tool travels at.
    let (stands, travel) = if plain {
        let stands = stands(flat, leave, stock, boxed())?;
        (stands, leave + stands + how.lift)
    } else {
        // Everywhere the tool's end goes: within a radius of a cut.
        let mut cuts: Vec<[[f64; 2]; 2]> = Vec::new();
        for (k, stroke) in strokes.iter().enumerate() {
            if !stroke.lifted {
                cuts.push([strokes[k - 1].to, stroke.from]);
            }
            cuts.push([stroke.from, stroke.to]);
        }
        let swept = boxed().filter(|&uv| cuts.iter().any(|c| off_edge(uv, c[0], c[1]) <= r));
        (
            stands(flat, leave, stock, swept)?,
            top(flat, 0.0, stock, boxed()) + how.lift,
        )
    };
    let levels = levels(stands, how.stepdown, tool)?;

    let mut path = Steps {
        on: flat,
        steps: Vec::new(),
    };
    let mut passes = Vec::new();
    for above in levels {
        let height = leave + above;
        for (k, stroke) in strokes.iter().enumerate() {
            if stroke.lifted {
                if k > 0 {
                    path.go(strokes[k - 1].to, travel);
                }
                passes.push(path.steps.len());
                path.go(stroke.from, travel);
                path.cut(stroke.from, height, Contact::Face, how.plunge);
            } else {
                path.cut(stroke.from, height, Contact::Face, how.feed);
            }
            path.cut(stroke.to, height, Contact::Face, how.feed);
        }
        if let Some(last) = strokes.last() {
            path.go(last.to, travel);
        }
    }
    let path = Path {
        setup,
        tool: id,
        steps: path.steps,
    };
    Ok((path, passes))
}

/// What [`face`] refuses before it looks at the stock: a tool that is
/// not sound or has no flat end, choices a tool cannot move with, stock
/// to leave on walls, and a region with a round at its foot. Gives the
/// tool's end and the stock to leave as a length.
pub(crate) fn sound(flat: &Region, tool: &Tool, how: &Cutting) -> Result<(End, f64), OpsError> {
    let found = flat_radius(tool, how)?;
    if how.leave_wall.is_some() {
        return Err(OpsError::LeaveWall);
    }
    if flat.foot() > 0.0 {
        return Err(OpsError::FacedFoot { foot: flat.foot() });
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{
        by_level, deepest_bite, endmill, findings, l_shape, leaning, raised, round_blank, HOW,
    };
    use bedev_math::{P3, V3};
    use bedev_path::Motion;
    use bedev_stock::Blank;
    use bedev_tool::{Kind, Silhouette};

    fn rect(w: f64, l: f64) -> Vec<[f64; 2]> {
        vec![[0.0, 0.0], [w, 0.0], [w, l], [0.0, l]]
    }

    /// The end of a tool of this radius with a sharp corner.
    fn sharp(r: f64) -> End {
        End { r, corner: 0.0 }
    }

    fn ids() -> (SetupId, ToolId) {
        (SetupId(0), ToolId(1))
    }

    /// A 30 by 20 region on a leaning frame, with 1.5 of stock over it.
    fn leaning_case() -> (Region, Stock) {
        let (origin, u, v) = leaning();
        let flat = Region::new(origin, u, v, rect(30.0, 20.0)).expect("flat");
        let stock = round_blank(&flat, 60.0, 10.0, 1.5);
        (flat, stock)
    }

    #[test]
    fn rows_cut_no_wider_than_the_stepover_and_end_flush() {
        for (lo, hi, r, s) in [
            (0.0, 60.0, 5.0, 6.0),
            (0.0, 61.0, 5.0, 6.0),
            (-3.0, 4.0, 5.0, 2.5),
            (0.0, 2.0, 5.0, 6.0),
        ] {
            let rows = rows(lo, hi, sharp(r), s);
            assert!((rows[rows.len() - 1] - (hi - r)).abs() < 1e-12);
            // The first row's low side is no more than a stepover inside.
            assert!(rows[0] + r - lo <= s + 1e-9 || rows.len() == 1);
            assert!(rows[0] - r <= lo + 1e-9, "the low edge is reached");
            for w in rows.windows(2) {
                assert!(w[1] > w[0] && w[1] - w[0] <= s + 1e-9);
            }
        }
        // With a round corner the flats of the rows lie side by side and
        // cover the whole of it.
        for (lo, hi, r, corner, s) in [
            (0.0, 60.0, 5.0, 2.0, 9.0),
            (0.0, 61.0, 5.0, 4.0, 6.0),
            (-3.0, 4.0, 5.0, 1.0, 2.5),
            (0.0, 2.0, 5.0, 2.0, 6.0),
            (0.0, 7.5, 5.0, 2.0, 10.0),
        ] {
            let rows = rows(lo, hi, End { r, corner }, s);
            let flat = r - corner;
            assert!(rows[0] - flat <= lo + 1e-9, "the low edge");
            assert!(rows[rows.len() - 1] + flat >= hi - 1e-9, "the high edge");
            for w in rows.windows(2) {
                assert!(w[1] - w[0] <= s.min(2.0 * flat) + 1e-9, "{w:?}");
            }
        }
        assert_eq!(rows(0.0, 60.0, sharp(5.0), 6.0).len(), 10);
        assert_eq!(rows(0.0, 60.0, sharp(5.0), 6.0)[0], 1.0);
    }

    #[test]
    fn every_pose_stands_along_the_regions_axis_whichever_way_that_is() {
        let (flat, stock) = leaning_case();
        let (setup, id) = ids();
        let path = face(&flat, &endmill(6.0), &stock, &HOW, setup, id).expect("path");
        assert!(path.steps.iter().all(|s| s.pose.axis == flat.axis()));
        assert!(path.has_fixed_axis());
        assert!(flat.axis().z.abs() < 0.95, "the frame really leans");
    }

    #[test]
    fn the_tool_travels_a_lift_above_the_stock_and_cuts_at_the_plane() {
        let (flat, stock) = leaning_case();
        let (setup, id) = ids();
        let path = face(&flat, &endmill(6.0), &stock, &HOW, setup, id).expect("path");
        let heights: Vec<f64> = path
            .steps
            .iter()
            .map(|s| flat.locate(s.pose.tip).1)
            .collect();
        let n = heights.len();
        assert!((heights[0] - 6.5).abs() < 1e-6, "{}", heights[0]);
        assert!((heights[n - 1] - 6.5).abs() < 1e-6);
        assert!(heights[1..n - 1].iter().all(|h| h.abs() < 1e-9));
        assert_eq!(path.steps[0].motion, Motion::Reposition);
        assert_eq!(path.steps[n - 1].motion, Motion::Reposition);
        assert_eq!(
            path.steps[1].motion,
            Motion::Cut {
                contact: Contact::Face,
                feed: HOW.plunge
            }
        );
        assert!(path.steps[2..n - 1].iter().all(|s| s.motion
            == Motion::Cut {
                contact: Contact::Face,
                feed: HOW.feed
            }));
    }

    #[test]
    fn every_row_starts_and_ends_clear_of_the_region() {
        let (flat, stock) = leaning_case();
        let (setup, id) = ids();
        let path = face(&flat, &endmill(6.0), &stock, &HOW, setup, id).expect("path");
        for s in &path.steps {
            let (uv, _) = flat.locate(s.pose.tip);
            assert!(
                (uv[0] + 3.0).abs() < 1e-9 || (uv[0] - 33.0).abs() < 1e-9,
                "{uv:?}"
            );
        }
    }

    #[test]
    fn the_cut_leaves_the_plane_and_nothing_above_it() {
        let (flat, stock) = leaning_case();
        let tool = endmill(6.0);
        let (setup, id) = ids();
        let path = face(&flat, &tool, &stock, &HOW, setup, id).expect("path");
        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        // Just inside the outline: its far edge is where the tool's side ends.
        for uv in grid([0.05, 0.05], [29.95, 19.95], 1.0) {
            let top = after.top_above(flat.at(uv, -5.0), flat.axis());
            assert!((top - 5.0).abs() < 1e-6, "{uv:?}: {top}");
        }
        // Beyond where the tool went the stock still stands.
        let beside = after.top_above(flat.at([15.0, 40.0], -5.0), flat.axis());
        assert!((beside - 6.5).abs() < 1e-6);
    }

    #[test]
    fn the_path_gouges_nothing_and_travels_through_no_material() {
        let (flat, stock) = leaning_case();
        let tool = endmill(6.0);
        let (setup, id) = ids();
        let path = face(&flat, &tool, &stock, &HOW, setup, id).expect("path");
        // The part is the blank with everything above the plane gone:
        // the region's edges are open, and the tool runs past them.
        let blank = stock.blank().clone();
        let part = |above: f64| {
            let (blank, flat) = (blank.clone(), flat.clone());
            move |p: P3| blank.distance(p).max(flat.locate(p).1 - above)
        };
        assert_eq!(findings(&part(0.0), &tool, &stock, &path), vec![]);
        // Against a part a tenth of a millimetre higher it is a gouge.
        let found = findings(&part(0.1), &tool, &stock, &path);
        assert!(!found.is_empty());
        for f in found {
            match f {
                bedev_verify::Finding::Gouge { depth, .. } => {
                    assert!((depth - 0.1).abs() < 1e-6, "{depth}")
                }
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn an_outline_that_is_not_a_rectangle_is_faced_row_by_row_to_its_own_width() {
        let triangle = vec![[0.0, 0.0], [30.0, 0.0], [0.0, 30.0]];
        let flat = Region::new(P3::ORIGIN, V3::X, V3::Y, triangle).expect("flat");
        let stock = round_blank(&flat, 60.0, 10.0, 1.0);
        let tool = endmill(6.0);
        let (setup, id) = ids();
        let path = face(&flat, &tool, &stock, &HOW, setup, id).expect("path");
        let reach = |s: &bedev_path::Step| flat.locate(s.pose.tip).0[0];
        let widest = path.steps.iter().map(reach).fold(0.0, f64::max);
        let last =
            reach(&path.steps[path.steps.len() - 1]).max(reach(&path.steps[path.steps.len() - 3]));
        assert!(widest > 30.0 && last < 12.0, "{widest} {last}");
        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        for uv in grid([0.0, 0.0], [30.0, 30.0], 1.0) {
            if uv[0] + uv[1] <= 29.9 {
                let top = after.top_above(flat.at(uv, -5.0), flat.axis());
                assert!((top - 5.0).abs() < 1e-6, "{uv:?}: {top}");
            }
        }
    }

    #[test]
    fn a_face_with_nothing_over_it_or_too_much_is_refused() {
        let flat = Region::new(P3::ORIGIN, V3::X, V3::Y, rect(20.0, 20.0)).expect("flat");
        let (setup, id) = ids();
        let bare = Stock::new(
            Blank::Box {
                min: P3::new(0.0, 0.0, -10.0),
                max: P3::new(20.0, 20.0, 0.0),
            },
            Some(0.5),
        )
        .expect("stock");
        assert_eq!(
            face(&flat, &endmill(6.0), &bare, &HOW, setup, id),
            Err(OpsError::NothingStands)
        );
        let tall = round_blank(&flat, 40.0, 10.0, 4.0);
        let mut short = endmill(6.0);
        short.flute_len = Some(3.0);
        short.shank_dia = Some(6.0);
        match face(&flat, &short, &tall, &HOW, setup, id) {
            Err(OpsError::TooDeep { level, cuts }) => {
                assert!((level - 4.0).abs() < 1e-6 && cuts == 3.0)
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            face(
                &flat,
                &Tool::new(Kind::Ballmill, 6.0),
                &tall,
                &HOW,
                setup,
                id
            ),
            Err(OpsError::Tool(Kind::Ballmill))
        );
    }

    /// The steps of a path that move without cutting.
    fn repositions(path: &Path) -> usize {
        path.steps
            .iter()
            .filter(|s| s.motion == Motion::Reposition)
            .count()
    }

    #[test]
    fn a_region_that_turns_inward_is_cut_to_its_plane_all_over() {
        let (origin, u, v) = leaning();
        let flat = Region::new(origin, u, v, l_shape()).expect("flat");
        let stock = round_blank(&flat, 30.0, 10.0, 1.5);
        let tool = endmill(6.0);
        let (setup, id) = ids();
        let path = face(&flat, &tool, &stock, &HOW, setup, id).expect("path");
        assert!(path.steps.iter().all(|s| s.pose.axis == flat.axis()));
        // No row of an L meets it twice, so the tool never lifts.
        assert_eq!(repositions(&path), 2);
        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        let mut inside = 0;
        for uv in grid([-8.0, -8.0], [12.0, 12.0], 0.5) {
            if flat.distance_above(flat.at(uv, 1.0)) <= -0.05 {
                let top = after.top_above(flat.at(uv, -5.0), flat.axis());
                assert!((top - 5.0).abs() < 1e-6, "{uv:?}: {top}");
                inside += 1;
            }
        }
        assert!(inside > 800, "{inside}");
        // The part is the blank with everything above the plane gone.
        let blank = stock.blank().clone();
        let level = flat.clone();
        let part = move |p: P3| blank.distance(p).max(level.locate(p).1);
        assert_eq!(findings(&part, &tool, &stock, &path), vec![]);
    }

    /// A U whose arms stand 30 apart, on a leaning frame, and the low
    /// and high corners of a boss that stands between them: 7 clear of
    /// each arm and of the foot.
    fn wide_u() -> (Region, [f64; 2], [f64; 2]) {
        let (origin, u, v) = leaning();
        let outline = vec![
            [-25.0, -10.0],
            [25.0, -10.0],
            [25.0, 14.0],
            [15.0, 14.0],
            [15.0, -2.0],
            [-15.0, -2.0],
            [-15.0, 14.0],
            [-25.0, 14.0],
        ];
        let flat = Region::new(origin, u, v, outline).expect("flat");
        (flat, [-8.0, 5.0], [8.0, 30.0])
    }

    #[test]
    fn a_row_that_meets_the_region_twice_is_cut_in_two_and_nothing_between_is_touched() {
        let (flat, low, high) = wide_u();
        let stock = round_blank(&flat, 40.0, 10.0, 1.5);
        let tool = endmill(6.0);
        let (setup, id) = ids();
        let path = face(&flat, &tool, &stock, &HOW, setup, id).expect("path");

        // Every cut is along a row or from one row to the next, and no
        // cut crosses the space between the arms above the foot.
        let at: Vec<([f64; 2], f64)> = path.steps.iter().map(|s| flat.locate(s.pose.tip)).collect();
        let mut lifts = 0;
        for i in 1..at.len() {
            let ((a, _), (b, h)) = (at[i - 1], at[i]);
            match path.steps[i].motion {
                Motion::Reposition => lifts += 1,
                Motion::Cut { .. } => {
                    assert!(h.abs() < 1e-9, "cut at the plane");
                    let between = |uv: [f64; 2]| uv[0].abs() < 12.0 - 1e-9 && uv[1] > 1.0 + 1e-9;
                    for k in 0..=16 {
                        let t = k as f64 / 16.0;
                        let uv = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                        assert!(!between(uv), "{uv:?}");
                    }
                }
            }
        }
        assert!(lifts > 2, "the tool lifts between the arms");
        // A lift is straight up, a way across, and straight down.
        for i in 1..at.len() - 1 {
            if path.steps[i].motion == Motion::Reposition {
                assert!((at[i].1 - 6.5).abs() < 1e-6, "a lift above the stock");
                let near = if path.steps[i + 1].motion == Motion::Reposition {
                    at[i - 1].0
                } else {
                    at[i + 1].0
                };
                let apart = (at[i].0[0] - near[0])
                    .abs()
                    .max((at[i].0[1] - near[1]).abs());
                assert!(apart < 1e-9, "straight up or down");
            }
        }

        // The part keeps a boss between the arms, as high as the blank.
        let blank = stock.blank().clone();
        let level = flat.clone();
        let part = move |p: P3| {
            let (uv, height) = level.locate(p);
            let boss = (low[0] - uv[0])
                .max(uv[0] - high[0])
                .max(low[1] - uv[1])
                .max(uv[1] - high[1]);
            blank.distance(p).max(height.min(boss))
        };
        assert_eq!(findings(&part, &tool, &stock, &path), vec![]);

        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        for uv in grid([-25.0, -10.0], [25.0, 14.0], 0.5) {
            let top = after.top_above(flat.at(uv, -5.0), flat.axis());
            if flat.distance_above(flat.at(uv, 1.0)) <= -0.05 {
                assert!((top - 5.0).abs() < 1e-6, "{uv:?}: {top}");
            } else if uv[0].abs() <= 8.0 && uv[1] >= 5.0 {
                assert!((top - 6.5).abs() < 1e-6, "the boss at {uv:?}: {top}");
            }
        }
    }

    #[test]
    fn what_stands_where_no_cut_goes_is_travelled_over_and_not_counted_as_depth() {
        // A blank 4 over the plane, faced down to 1 over it and a little
        // way round: between the arms, where no cut went, 4 still stands.
        let (flat, _, _) = wide_u();
        let (_, u, v) = leaning();
        let wider = vec![
            [-26.0, -11.0],
            [26.0, -11.0],
            [26.0, 15.0],
            [14.0, 15.0],
            [14.0, -1.0],
            [-14.0, -1.0],
            [-14.0, 15.0],
            [-26.0, 15.0],
        ];
        let raised = Region::new(flat.at([0.0, 0.0], 1.0), u, v, wider).expect("raised");
        let blank = round_blank(&flat, 40.0, 10.0, 4.0);
        let tool = endmill(6.0);
        let (setup, id) = ids();
        let first = face(&raised, &tool, &blank, &HOW, setup, id).expect("first");
        let stock = blank.cut(&Silhouette::of(&tool), &first).expect("cut");
        assert!((stock.top_above(flat.at([0.0, 8.0], 0.0), flat.axis()) - 4.0).abs() < 1e-6);

        // Flutes 3 long cut the 1 that is left, and the tool travels a
        // lift above the 4.
        let mut short = endmill(6.0);
        short.flute_len = Some(3.0);
        short.shank_dia = Some(6.0);
        let path = face(&flat, &short, &stock, &HOW, setup, id).expect("path");
        for s in &path.steps {
            if s.motion == Motion::Reposition {
                assert!((flat.locate(s.pose.tip).1 - 9.0).abs() < 1e-6);
            }
        }
        let whole = stock.blank().clone();
        let level = flat.clone();
        let part = move |p: P3| {
            let (uv, height) = level.locate(p);
            let between = (uv[0].abs() - 8.0).max(5.0 - uv[1]);
            whole.distance(p).max(height.min(between))
        };
        assert_eq!(findings(&part, &short, &stock, &path), vec![]);
    }

    /// A 30 by 20 region on a leaning frame, with 6 of stock over it.
    fn deep_case() -> (Region, Stock) {
        let (origin, u, v) = leaning();
        let flat = Region::new(origin, u, v, rect(30.0, 20.0)).expect("flat");
        let stock = round_blank(&flat, 60.0, 10.0, 6.0);
        (flat, stock)
    }

    fn plan(flat: &Region, tool: &Tool, stock: &Stock, how: &Cutting) -> Result<Path, OpsError> {
        let (setup, id) = ids();
        face(flat, tool, stock, how, setup, id)
    }

    #[test]
    fn what_stands_is_faced_in_even_levels_from_the_top_down_each_all_the_rows() {
        let (flat, stock) = deep_case();
        let tool = endmill(6.0);
        let one = plan(&flat, &tool, &stock, &HOW).expect("one level");
        assert_eq!(by_level(&one, |p| flat.locate(p).1).len(), 1);
        // A stepdown of all that stands, or anything more, is one level.
        for stepdown in [6.0, 6.5, 1000.0] {
            let how = Cutting { stepdown, ..HOW };
            assert_eq!(plan(&flat, &tool, &stock, &how).as_ref(), Ok(&one));
        }
        for (stepdown, heights) in [
            (5.9, vec![3.0, 0.0]),
            (3.0, vec![3.0, 0.0]),
            (2.5, vec![4.0, 2.0, 0.0]),
            (1.0, vec![5.0, 4.0, 3.0, 2.0, 1.0, 0.0]),
        ] {
            let how = Cutting { stepdown, ..HOW };
            let path = plan(&flat, &tool, &stock, &how).expect("path");
            assert!(path.steps.iter().all(|s| s.pose.axis == flat.axis()));
            let levels = by_level(&path, |p| flat.locate(p).1);
            assert_eq!(levels.len(), heights.len(), "{stepdown}");
            for ((at, level), want) in levels.iter().zip(&heights) {
                assert!((at - want).abs() < 1e-6, "{at} for {want}");
                // Each level is the one level's steps, that much higher.
                assert!(raised(level, &one, *at, |p| flat.locate(p)));
            }
            let blank = stock.blank().clone();
            let level = flat.clone();
            let part = move |p: P3| blank.distance(p).max(level.locate(p).1);
            assert_eq!(findings(&part, &tool, &stock, &path), vec![]);
        }
    }

    #[test]
    fn no_level_of_a_face_takes_more_than_the_stepdown_from_under_the_stocks_top() {
        let (flat, stock) = deep_case();
        let tool = endmill(6.0);
        let over: Vec<P3> = grid([-4.0, -4.0], [34.0, 24.0], 1.0)
            .map(|uv| flat.at(uv, -5.0))
            .collect();
        for stepdown in [2.5, 1.7, 6.0] {
            let how = Cutting { stepdown, ..HOW };
            let path = plan(&flat, &tool, &stock, &how).expect("path");
            let levels = by_level(&path, |p| flat.locate(p).1);
            let (most, after) = deepest_bite(&stock, &tool, &levels, flat.axis(), &over);
            assert!(
                most <= stepdown + 1e-6,
                "{most} at a stepdown of {stepdown}"
            );
            assert!(most > 0.5 * stepdown, "{most}");
            for uv in grid([0.05, 0.05], [29.95, 19.95], 1.0) {
                let top = after.top_above(flat.at(uv, -5.0), flat.axis());
                assert!((top - 5.0).abs() < 1e-6, "{uv:?}: {top}");
            }
        }
    }

    #[test]
    fn a_face_is_refused_for_a_level_deeper_than_the_flutes_and_not_for_its_whole_depth() {
        let (flat, stock) = deep_case();
        let mut short = endmill(6.0);
        short.flute_len = Some(3.0);
        short.shank_dia = Some(6.0);
        let with = |stepdown: f64| plan(&flat, &short, &stock, &Cutting { stepdown, ..HOW });
        assert!(with(3.0).is_ok());
        assert!(with(2.0).is_ok());
        // Six in two levels of three.
        assert!(with(5.0).is_ok());
        match with(6.0) {
            Err(OpsError::TooDeep { level, cuts }) => {
                assert!((level - 6.0).abs() < 1e-6 && cuts == 3.0)
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(with(0.0).err(), Some(OpsError::Stepdown));
        assert_eq!(with(-1.0).err(), Some(OpsError::Stepdown));
        assert_eq!(with(f64::NAN).err(), Some(OpsError::Stepdown));
    }

    #[test]
    fn with_stock_to_leave_a_face_stops_that_far_above_its_plane_and_a_second_takes_it() {
        let tool = endmill(6.0);
        let (origin, u, v) = leaning();
        let l = Region::new(origin, u, v, l_shape()).expect("flat");
        let l_stock = round_blank(&l, 30.0, 10.0, 6.0);
        for (flat, stock) in [deep_case(), (l, l_stock)] {
            let rough = Cutting {
                stepdown: 2.0,
                leave: Some(0.4),
                ..HOW
            };
            let path = plan(&flat, &tool, &stock, &rough).expect("rough");
            // Three levels through the 5.6 above the stock to leave.
            let levels = by_level(&path, |p| flat.locate(p).1);
            assert_eq!(levels.len(), 3);
            assert!((levels[2].0 - 0.4).abs() < 1e-9, "{}", levels[2].0);
            assert!((levels[0].0 - levels[1].0 - 5.6 / 3.0).abs() < 1e-6);
            for s in &path.steps {
                assert!(flat.locate(s.pose.tip).1 >= 0.4 - 1e-9);
            }
            let blank = stock.blank().clone();
            let level = flat.clone();
            let part = move |p: P3| blank.distance(p).max(level.locate(p).1);
            assert_eq!(findings(&part, &tool, &stock, &path), vec![]);

            let inside: Vec<[f64; 2]> = grid([-8.0, -8.0], [30.0, 20.0], 0.5)
                .filter(|&uv| flat.distance_above(flat.at(uv, 1.0)) <= -0.05)
                .collect();
            assert!(inside.len() > 800);
            let left = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
            for &uv in &inside {
                let top = left.top_above(flat.at(uv, -5.0), flat.axis());
                assert!((top - 5.4).abs() < 1e-6, "{uv:?}: {top}");
            }

            // The same region with none takes what was left, in one
            // level.
            let finish = plan(&flat, &tool, &left, &HOW).expect("finish");
            assert_eq!(by_level(&finish, |p| flat.locate(p).1).len(), 1);
            assert_eq!(findings(&part, &tool, &left, &finish), vec![]);
            let done = left.cut(&Silhouette::of(&tool), &finish).expect("cut");
            for &uv in &inside {
                let top = done.top_above(flat.at(uv, -5.0), flat.axis());
                assert!((top - 5.0).abs() < 1e-6, "{uv:?}: {top}");
            }
        }
    }

    #[test]
    fn stock_to_leave_that_is_no_length_or_all_that_stands_is_refused() {
        let (flat, stock) = deep_case();
        let tool = endmill(6.0);
        let with = |leave: f64| {
            let how = Cutting {
                leave: Some(leave),
                ..HOW
            };
            plan(&flat, &tool, &stock, &how)
        };
        assert_eq!(with(-0.1).err(), Some(OpsError::Leave));
        assert_eq!(with(f64::NAN).err(), Some(OpsError::Leave));
        assert_eq!(with(6.0).err(), Some(OpsError::NothingStands));
        assert_eq!(with(7.5).err(), Some(OpsError::NothingStands));
        // None and nothing are the same path.
        assert_eq!(with(0.0), plan(&flat, &tool, &stock, &HOW));
        // A face has no walls to leave stock on.
        let walled = Cutting {
            leave_wall: Some(0.2),
            ..HOW
        };
        assert_eq!(
            plan(&flat, &tool, &stock, &walled).err(),
            Some(OpsError::LeaveWall)
        );
    }

    #[test]
    fn a_pass_of_a_face_begins_and_ends_with_the_tool_lifted_and_none_in_material_is_left_out() {
        let (flat, stock) = deep_case();
        let tool = endmill(6.0);
        let how = Cutting {
            stepdown: 2.5,
            ..HOW
        };
        let (setup, id) = ids();
        let (path, passes) = face_in_passes(&flat, &tool, &stock, &how, setup, id).expect("path");
        assert_eq!(Ok(&path), plan(&flat, &tool, &stock, &how).as_ref());
        // The rows of a rectangle are one stretch each: a pass a level.
        assert_eq!(passes.len(), 3);
        assert_eq!(passes[0], 0);
        for &at in &passes {
            assert_eq!(path.steps[at].motion, Motion::Reposition);
            assert!(at == 0 || path.steps[at - 1].motion == Motion::Reposition);
            assert!(matches!(path.steps[at + 1].motion, Motion::Cut { .. }));
        }
        // Every level meets material, so nothing is left out.
        let less = face_less_air(&flat, &tool, &stock, &how, setup, id, 0.01);
        assert_eq!(less, Ok(path));
    }
}
