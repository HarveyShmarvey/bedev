//! Facing: cutting a flat region down to its plane in straight rows.

use bedev_path::{Contact, Path, SetupId, ToolId};
use bedev_stock::Stock;
use bedev_surface::Region;
use bedev_tool::Tool;

use crate::outline::{bounds, grid, reach_in_band};
use crate::{flat_radius, stands, Cutting, OpsError, Steps, EPS};

/// Where the rows of a facing path lie across a region that reaches from
/// `lo` to `hi`, for a tool of radius `r`.
///
/// The first row takes a strip one stepover wide off the low edge, the
/// last has the tool's far side on the high edge, and the rows between
/// are evenly apart and no farther than the stepover. So no row cuts
/// wider than the stepover.
fn rows(lo: f64, hi: f64, r: f64, stepover: f64) -> Vec<f64> {
    let (first, last) = (lo - r + stepover, hi - r);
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

/// A path that cuts a flat region down to its plane.
///
/// The outline is an open edge: the tool runs past it by its own radius at
/// both ends of every row, so it enters and leaves each row clear of the
/// region. Rows run along the region's first direction, back and forth,
/// from the low side of its second. The whole of what stands over the
/// region is taken in one pass at the plane.
///
/// Only a flat-ended tool is planned for, and only an outline that never
/// turns inward.
pub fn face(
    flat: &Region,
    tool: &Tool,
    stock: &Stock,
    how: &Cutting,
    setup: SetupId,
    id: ToolId,
) -> Result<Path, OpsError> {
    let r = flat_radius(flat, tool, how)?;
    let outline = flat.outline();
    let (lo, hi) = bounds(outline);

    // Everywhere the tool's end goes: the region and a radius round it.
    let swept = grid([lo[0] - r, lo[1] - r], [hi[0] + r, hi[1] + r], stock.cell());
    let travel = stands(flat, 0.0, tool, stock, swept)? + how.lift;

    let mut path = Steps {
        on: flat,
        steps: Vec::new(),
    };
    let rows = rows(lo[1], hi[1], r, how.stepover);
    for (i, &row) in rows.iter().enumerate() {
        // A convex outline is crossed by every band between its low and
        // high sides, and its whole width holds any band.
        let (from, to) = reach_in_band(outline, row - r, row + r).unwrap_or((lo[0], hi[0]));
        let (mut start, mut end) = ([from - r, row], [to + r, row]);
        if i % 2 == 1 {
            std::mem::swap(&mut start, &mut end);
        }
        if i == 0 {
            path.go(start, travel);
            path.cut(start, 0.0, Contact::Face, how.plunge);
        } else {
            path.cut(start, 0.0, Contact::Face, how.feed);
        }
        path.cut(end, 0.0, Contact::Face, how.feed);
        if i + 1 == rows.len() {
            path.go(end, travel);
        }
    }
    Ok(Path {
        setup,
        tool: id,
        steps: path.steps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{endmill, findings, leaning, round_blank, HOW};
    use bedev_math::{P3, V3};
    use bedev_path::Motion;
    use bedev_stock::Blank;
    use bedev_tool::{Kind, Silhouette};

    fn rect(w: f64, l: f64) -> Vec<[f64; 2]> {
        vec![[0.0, 0.0], [w, 0.0], [w, l], [0.0, l]]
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
            let rows = rows(lo, hi, r, s);
            assert!((rows[rows.len() - 1] - (hi - r)).abs() < 1e-12);
            // The first row's low side is no more than a stepover inside.
            assert!(rows[0] + r - lo <= s + 1e-9 || rows.len() == 1);
            assert!(rows[0] - r <= lo + 1e-9, "the low edge is reached");
            for w in rows.windows(2) {
                assert!(w[1] > w[0] && w[1] - w[0] <= s + 1e-9);
            }
        }
        assert_eq!(rows(0.0, 60.0, 5.0, 6.0).len(), 10);
        assert_eq!(rows(0.0, 60.0, 5.0, 6.0)[0], 1.0);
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
            Err(OpsError::TooDeep { stands, cuts }) => {
                assert!((stands - 4.0).abs() < 1e-6 && cuts == 3.0)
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

    #[test]
    fn an_outline_that_turns_inward_is_refused() {
        let l = vec![
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 8.0],
            [8.0, 8.0],
            [8.0, 20.0],
            [0.0, 20.0],
        ];
        let flat = Region::new(P3::ORIGIN, V3::X, V3::Y, l).expect("flat");
        let stock = round_blank(&flat, 40.0, 10.0, 1.0);
        let (setup, id) = ids();
        assert_eq!(
            face(&flat, &endmill(6.0), &stock, &HOW, setup, id),
            Err(OpsError::NotConvex)
        );
    }
}
