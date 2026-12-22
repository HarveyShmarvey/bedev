//! Breaking the edge at the high end of a loop's walls, in one pass along
//! it with a chamfer mill or a corner rounder.

use bedev_math::{Portable as _, P3};
use bedev_path::{Contact, Path, SetupId, ToolId};
use bedev_stock::Stock;
use bedev_surface::{Break, Extrude, ToolSide};
use bedev_tool::{Pt, Silhouette, Tool};

use crate::curved::{clear_between, offset};
use crate::outline::{deepest, from_nearest, grid, off_edge};
use crate::side::{fits_between, lead_from};
use crate::{positive, top, Direction, OpsError, Steps, EPS};

/// How far a chamfer mill's included angle may be from 90 degrees, in
/// degrees, and still be the angle a chamfer is cut at.
pub const ANGLE_WITHIN: f64 = 1e-6;

/// How far a corner rounder's arc may be from the radius of the round it
/// cuts, in millimetres.
pub const ROUND_WITHIN: f64 = 0.01;

/// Where along the free part of a chamfer mill's flank the low end of
/// the chamfer is set, in eighths of it from the tip flat's rim, in the
/// order they are tried. The free part is what of the flank the chamfer
/// does not take. The first is the middle of the flank, and none is the
/// rim itself.
const FLANK_EIGHTHS: [f64; 4] = [4.0, 3.0, 2.0, 1.0];

/// How far apart, at most, the places along a pass are at which the tool
/// is held against the finished part, in millimetres.
const PROBE: f64 = 1.0;

/// How many places round the tool's axis each height of it is held
/// against the finished part at.
const ROUND_PROBES: usize = 24;

/// How deep in the finished part a point of the tool may read and still
/// be on its surface, in millimetres.
const TOUCH: f64 = 1e-6;

/// The choices a single pass along an edge is cut with. None has a
/// default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Feeds {
    /// The feed along the pass, in millimetres a minute.
    pub feed: f64,
    /// The feed coming down along the tool axis, in millimetres a minute.
    pub plunge: f64,
    /// How far above the stock's top, along the tool axis, the tool
    /// travels to the pass and from it, in millimetres.
    pub lift: f64,
}

/// How a tool is set on an edge to cut its break.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Setting {
    /// How far from the walls the tool's axis goes, on the tool's side.
    off: f64,
    /// How far below the walls' high end the tool's tip is.
    below: f64,
    /// The heights above the tip between which the tool's form lies on
    /// the break.
    band: (f64, f64),
}

/// The settings a tool may cut walls' broken edge at, the one wanted
/// first.
///
/// A chamfer mill is set with its cone on the chamfer: the cone goes
/// through the middle of the chamfer's flat, so with its flank at 45
/// degrees it lies on all of the flat. That leaves one thing free, where
/// on the flank the chamfer is cut, and with it how far from the walls
/// the axis goes. The flank runs from the tip flat's rim out to the body,
/// and the chamfer takes its own width of that. What is left over is
/// shared evenly below the chamfer and above it, so the chamfer is cut by
/// the middle of the flank. The other settings bring the chamfer down the
/// flank toward the tip, to three eighths, a quarter and an eighth of
/// what is left over, and never to the rim of the tip flat.
///
/// A corner rounder has one setting: its arc on the round. Its axis goes
/// the radius of the cylinder its arc touches from the walls, and its
/// tip is as far below the walls' high end as the plane its arc touches
/// is above the tip. Its pilot is ground under that cylinder, so it
/// clears the walls below the round by its relief.
fn settings(walls: &Extrude, tool: &Tool) -> Result<Vec<Setting>, OpsError> {
    tool.check().map_err(OpsError::BadTool)?;
    let how = walls.broken().ok_or(OpsError::NoBreak)?;
    let wrong = |cuts: &'static str| OpsError::EdgeTool {
        tool: tool.kind,
        cuts,
        edge: how.word(),
    };
    match (tool.ground_cone(), tool.ground_arc()) {
        (Some(cone), _) => {
            let Break::Chamfer(width) = how else {
                return Err(wrong("chamfer"));
            };
            let angle = 2.0 * cone.phi_half.to_degrees();
            if (angle - 90.0).abs() > ANGLE_WITHIN {
                return Err(OpsError::ChamferAngle { angle });
            }
            let reaches = cone.body_r - cone.tip_r;
            let free = reaches - width;
            if free < -EPS {
                return Err(OpsError::ChamferTooWide { width, reaches });
            }
            let free = free.max(0.0);
            let mut found: Vec<Setting> = Vec::new();
            for eighths in FLANK_EIGHTHS {
                let off = cone.tip_r + free * eighths / 8.0;
                let middle = cone.height_at_radius(off + 0.5 * width);
                let setting = Setting {
                    off,
                    below: 0.5 * width + middle,
                    band: (
                        cone.height_at_radius(off),
                        cone.height_at_radius(off + width),
                    ),
                };
                if found.last() != Some(&setting) {
                    found.push(setting);
                }
            }
            Ok(found)
        }
        (None, Some(arc)) => {
            let Break::Round(radius) = how else {
                return Err(wrong("round"));
            };
            if (arc.r - radius).abs() > ROUND_WITHIN {
                return Err(OpsError::RoundRadius {
                    tool: arc.r,
                    edge: radius,
                });
            }
            Ok(vec![Setting {
                off: arc.effective_radius(),
                below: arc.gauge_z(),
                band: (arc.hc, arc.gauge_z()),
            }])
        }
        (None, None) => Err(OpsError::Tool(tool.kind)),
    }
}

/// Points of a tool's cutting outline that its form does not put on the
/// edge: the middle of the tip, and on each stretch of the outline below
/// the band and above it, the end away from the band and the middle. A
/// stretch that does not reach the band gives both its ends.
fn off_the_edge(tool: &Tool, band: (f64, f64)) -> Vec<Pt> {
    let solid = Silhouette::of(tool);
    let Some((pts, _)) = solid.body_pts() else {
        return Vec::new();
    };
    let at = |a: Pt, b: Pt, t: f64| Pt {
        r: a.r + (b.r - a.r) * t,
        h: a.h + (b.h - a.h) * t,
    };
    let mut found = vec![Pt { r: 0.0, h: 0.0 }];
    let first = Pt {
        r: pts[0].r,
        h: 0.0,
    };
    let ends = std::iter::once(first).chain(pts.iter().copied());
    for (lo, hi) in ends.clone().zip(ends.skip(1)) {
        let rise = hi.h - lo.h;
        // How far along the stretch a height is, for a stretch that
        // rises.
        let along = |h: f64| ((h - lo.h) / rise).clamp(0.0, 1.0);
        if lo.h < band.0 - EPS {
            let to = if rise > EPS { along(band.0) } else { 1.0 };
            found.push(lo);
            found.push(at(lo, hi, 0.5 * to));
            if hi.h < band.0 - EPS {
                found.push(hi);
            }
        }
        if hi.h > band.1 + EPS {
            let from = if rise > EPS { along(band.1) } else { 0.0 };
            if lo.h > band.1 + EPS {
                found.push(lo);
            }
            found.push(at(lo, hi, 0.5 * (from + 1.0)));
            found.push(hi);
        }
    }
    found.dedup();
    found
}

/// A closed pass, and where the tool comes down to be led in to its
/// start, if it is led.
type Led = (Vec<[f64; 2]>, Option<[f64; 2]>);

/// The deepest any of these points of a tool goes into the finished
/// part, and where, with the tool's axis at `uv` and its tip `tip` above
/// the walls' plane. `None` when none goes deeper than a point on the
/// part's surface reads.
fn touches(
    walls: &Extrude,
    keep: &dyn Fn(P3) -> f64,
    points: &[Pt],
    uv: [f64; 2],
    tip: f64,
) -> Option<(f64, P3)> {
    let mut worst: Option<(f64, P3)> = None;
    for pt in points {
        let round = if pt.r > 0.0 { ROUND_PROBES } else { 1 };
        for k in 0..round {
            let turn = std::f64::consts::TAU * k as f64 / round as f64;
            let (sin, cos) = turn.psin_cos();
            let p = walls.at([uv[0] + pt.r * cos, uv[1] + pt.r * sin], tip + pt.h);
            let depth = -keep(p);
            if depth > TOUCH && worst.is_none_or(|(most, _)| depth > most) {
                worst = Some((depth, p));
            }
        }
    }
    worst
}

/// The places along a closed pass the tool is held against the finished
/// part at: each corner, and along each move as many places between as
/// leave none more than `PROBE` from the next.
fn probes(pass: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut found = Vec::new();
    for (i, &a) in pass.iter().enumerate() {
        let b = pass[(i + 1) % pass.len()];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let parts = (dx.phypot(dy) / PROBE).ceil().max(1.0);
        for k in 0..parts as usize {
            let t = k as f64 / parts;
            found.push([a[0] + dx * t, a[1] + dy * t]);
        }
    }
    found
}

/// A path that breaks the edge at the high end of a loop's walls: one
/// pass along it with a chamfer mill, where the walls state a chamfer, or
/// with a corner rounder, where they state a round.
///
/// The tool stands along the walls' axis, on the tool's side of them,
/// and is set on the edge as [`settings`] says. The pass follows the
/// walls with the tool's axis that far from them, as a pass of `side`
/// follows them a radius off: with a corner of its own where a corner
/// points away from the tool, on an arc about a corner that points at it,
/// and on an arc about the same centre beside an arc of the outline, each
/// arc written as chords no farther from it than `chord` and on the side
/// of it away from the walls. So the break is never cut deeper than the
/// tool's form makes it. An arc of the outline the tool is inside of and
/// that is tighter than the tool is set off the walls is no part of the
/// pass, and the edge there is left as it was.
///
/// `keep` is the finished part: the signed distance to it from a point,
/// negative inside it. At each setting the tool is held against it along
/// the pass, at places no more than a millimetre apart: the points of
/// its cutting outline that its form does not put on the edge, round its
/// axis. The first setting at which the tool can go round the walls and
/// none of those points is in the finished part is the one the path is
/// planned at. So the tip of a chamfer mill is kept out of a floor that
/// lies near under the chamfer by cutting the chamfer nearer the tip.
/// A tool that fits at no setting is refused for what stops it at the
/// last, the one nearest its tip: where it goes into the part, the place
/// it goes deepest. What the tool has above its cutting outline is not
/// held against anything here: that is for checking to find.
///
/// Where loops bound the space on the tool's side of the walls, the tool
/// must fit between the walls and each of them at a setting, as a tool of
/// `side_led` must: its axis no nearer one than the tool is wide about it
/// at the walls' high end, which is how far its axis is set off the walls
/// and the break's size more. A setting it does not fit at is passed over
/// for the next.
///
/// The pass starts where a pass of `side` does and runs the way
/// `direction` says. The tool travels to it `lift` above the top of the
/// stock under it, comes straight down at the plunge feed, goes round
/// once and lifts. With a `lead` it comes down that far from the start,
/// on its own side of the walls, feeds in, and feeds back out after the
/// pass, as `side_led` does.
#[allow(clippy::too_many_arguments)]
pub fn edge(
    walls: &Extrude,
    tool: &Tool,
    stock: &Stock,
    keep: &dyn Fn(P3) -> f64,
    how: &Feeds,
    chord: Option<f64>,
    lead: Option<f64>,
    direction: Direction,
    setup: SetupId,
    id: ToolId,
) -> Result<Path, OpsError> {
    let (settings, how_broken) = sound(walls, tool, how, lead)?;
    let outline = walls.true_outline();
    let plain = walls.is_convex() && !walls.has_arc();
    let sharp = plain && walls.tool_side() == ToolSide::Inside;
    // A cutter turning clockwise climbs with the material on its right:
    // counter-clockwise inside walls, clockwise outside them.
    let counter_clockwise =
        (direction == Direction::Climb) == (walls.tool_side() == ToolSide::Inside);

    // The pass at a setting and where it is led in from, if the tool
    // can go round at that setting and touches nothing it should not.
    let fits = |setting: &Setting| -> Result<Led, OpsError> {
        let off = setting.off;
        if sharp && deepest(outline.corners()) <= off + EPS {
            return Err(OpsError::NoRoom);
        }
        let mut passes = offset(outline, off, walls.tool_side(), chord)?;
        let mut pass = match (passes.pop(), passes.is_empty()) {
            (None, _) => return Err(OpsError::NoRoom),
            (Some(pass), true) => pass,
            (Some(_), false) => return Err(OpsError::Parted),
        };
        if !(plain && walls.tool_side() == ToolSide::Outside) {
            pass = from_nearest(pass, outline.corners()[0]);
        }
        if !counter_clockwise {
            pass[1..].reverse();
        }
        let led = match lead {
            None => None,
            Some(lead) => {
                let from = lead_from(&pass, lead, direction == Direction::Climb);
                if !clear_between(&[outline], from, pass[0], off) {
                    return Err(OpsError::NoLead);
                }
                Some(from)
            }
        };
        // Beside the walls the tool is widest at their high end, where
        // its form reaches across the break.
        fits_between(walls, &pass, led, |_| off + how_broken.size())?;
        let tip = walls.high() - setting.below;
        let points = off_the_edge(tool, setting.band);
        let deepest = probes(&pass)
            .into_iter()
            .chain(led)
            .filter_map(|uv| touches(walls, keep, &points, uv, tip))
            .fold(None, |worst: Option<(f64, P3)>, (depth, at)| match worst {
                Some((most, _)) if most >= depth => worst,
                _ => Some((depth, at)),
            });
        match deepest {
            Some((depth, at)) => Err(OpsError::Touches { depth, at }),
            None => Ok((pass, led)),
        }
    };
    let mut set = Err(OpsError::NoRoom);
    for setting in settings {
        // A tolerance too small to change the distance it is added to is
        // none.
        if chord.is_some_and(|c| !(positive(c) && setting.off + c > setting.off)) {
            return Err(OpsError::Chord);
        }
        set = match fits(&setting) {
            Ok((pass, led)) => Ok((setting, pass, led)),
            Err(OpsError::Chord) => return Err(OpsError::Chord),
            Err(e) => Err(e),
        };
        if set.is_ok() {
            break;
        }
    }
    // Where no setting does, the reason is that of the last tried: the
    // one nearest the tip.
    let (setting, pass, led) = set?;

    // Everywhere the tool is over: within its widest of the pass, and of
    // the way in.
    let widest = Silhouette::of(tool).max_radius();
    let start = pass[0];
    let reach = setting.off + widest + lead.unwrap_or(0.0);
    let (lo, hi) = outline.bounds();
    let over = grid(
        [lo[0] - reach, lo[1] - reach],
        [hi[0] + reach, hi[1] + reach],
        stock.cell(),
    )
    .filter(|&uv| {
        let from_walls = match walls.tool_side() {
            ToolSide::Inside => outline.depth(uv),
            ToolSide::Outside => -outline.depth(uv),
        };
        (setting.off - widest..=setting.off + widest).contains(&from_walls)
            || led.is_some_and(|from| off_edge(uv, from, start) <= widest)
    });
    let high = walls.high();
    let travel = high + top(walls, high, stock, over) + how.lift;
    let height = high - setting.below;

    let mut path = Steps {
        on: walls,
        steps: Vec::new(),
    };
    let down = led.unwrap_or(pass[0]);
    path.go(down, travel);
    path.cut(down, height, Contact::Face, how.plunge);
    if led.is_some() {
        path.cut(pass[0], height, Contact::Flank, how.feed);
    }
    for &corner in pass[1..].iter().chain(&pass[..1]) {
        path.cut(corner, height, Contact::Flank, how.feed);
    }
    if led.is_some() {
        path.cut(down, height, Contact::Flank, how.feed);
    }
    path.go(down, travel);
    Ok(Path {
        setup,
        tool: id,
        steps: path.steps,
    })
}

/// What [`edge`] refuses before it goes round the walls or looks at the
/// stock: walls with no break, a tool that is not sound or does not cut
/// their break, a feed or a lift that is not positive and a lead that is
/// not. Gives where the tool may be set on the edge and the break.
pub(crate) fn sound(
    walls: &Extrude,
    tool: &Tool,
    how: &Feeds,
    lead: Option<f64>,
) -> Result<(Vec<Setting>, Break), OpsError> {
    let settings = settings(walls, tool)?;
    let how_broken = walls.broken().ok_or(OpsError::NoBreak)?;
    if !(positive(how.feed) && positive(how.plunge)) {
        return Err(OpsError::Feed);
    }
    if !positive(how.lift) {
        return Err(OpsError::Lift);
    }
    if lead.is_some_and(|lead| !positive(lead)) {
        return Err(OpsError::Lead);
    }
    Ok((settings, how_broken))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rounds::{circle, filleted, walls};
    use crate::tests::{endmill, findings, l_shape};
    use crate::{side, Pass};
    use bedev_path::Motion;
    use bedev_surface::Outline;
    use bedev_tool::{Chamfer, Kind, Rounder};

    /// The chord tolerance the paths are planned with.
    const CHORD: f64 = 0.01;

    /// How far the stock may be found from a broken edge once it is cut:
    /// the chords of the pass, the chords the stock holds a rounder's arc
    /// as, and a little.
    const CLOSE: f64 = CHORD + bedev_tool::CHORD_TOL + 1e-6;

    const FEEDS: Feeds = Feeds {
        feed: 400.0,
        plunge: 150.0,
        lift: 5.0,
    };

    /// A mill of 90 degrees included, 8 across at 3.75 above a tip flat
    /// 0.5 across, in a body of 12: its flank reaches 5.75 across.
    fn chamfer_mill() -> Tool {
        Tool {
            chamfer: Some(Chamfer {
                angle: 90.0,
                angle_error: 0.0,
                gauge_dia: 8.0,
                gauge_z: 3.75,
                tip_dia: 0.5,
                measured: false,
            }),
            ..Tool::new(Kind::ChamferMill, 12.0)
        }
    }

    /// A rounder of radius 1 whose arc touches a cylinder 4 across and a
    /// plane 2 above the tip, over a pilot of 3.9.
    fn rounder() -> Tool {
        Tool {
            rounder: Some(Rounder {
                radius: 1.0,
                effective_dia: 4.0,
                gauge_z: 2.0,
                pilot: 3.9,
                radius_error: 0.0,
                trail_wall: 0.0,
                trail_face: 0.0,
                measured: false,
            }),
            ..Tool::new(Kind::CornerRounder, 6.0)
        }
    }

    /// The two tools, each with the break it cuts.
    fn tools() -> [(Tool, Break); 2] {
        [
            (chamfer_mill(), Break::Chamfer(1.0)),
            (rounder(), Break::Round(1.0)),
        ]
    }

    /// A rectangle 20 by 14 about the origin.
    fn block() -> Outline {
        Outline::polygon(vec![[-10.0, -7.0], [10.0, -7.0], [10.0, 7.0], [-10.0, 7.0]])
    }

    /// Walls on a leaning frame, from 2 to 6 above its plane, in a round
    /// blank whose top is their high end: bosses, a bore, a pocket with
    /// round corners, and an L whose inside corner points away from the
    /// tool.
    fn standing() -> Vec<(Extrude, Stock)> {
        vec![
            walls(block(), ToolSide::Outside, 16.0),
            walls(circle(), ToolSide::Outside, 16.0),
            walls(circle(), ToolSide::Inside, 30.0),
            walls(filleted(5.0), ToolSide::Outside, 22.0),
            walls(filleted(5.0), ToolSide::Inside, 30.0),
            walls(Outline::polygon(l_shape()), ToolSide::Outside, 18.0),
        ]
    }

    /// The finished part of walls alone in a blank.
    fn part<'a>(walls: &'a Extrude, stock: &'a Stock) -> impl Fn(P3) -> f64 + 'a {
        let blank = stock.blank().clone();
        move |p: P3| blank.distance(p).max(-walls.distance_tool_side(p))
    }

    /// The stock once a 6 mm end mill has gone round the walls.
    fn roughed(walls: &Extrude, stock: &Stock) -> Stock {
        let how = Pass {
            feed: 800.0,
            plunge: 300.0,
            lift: 5.0,
            stepdown: 10.0,
            leave: None,
        };
        let tool = endmill(6.0);
        let path = side(
            walls,
            &tool,
            stock,
            &how,
            Some(CHORD),
            Direction::Climb,
            SetupId(0),
            ToolId(1),
        )
        .expect("a pass round the walls");
        stock.cut(&Silhouette::of(&tool), &path).expect("cut")
    }

    fn broken(
        walls: &Extrude,
        tool: &Tool,
        stock: &Stock,
        lead: Option<f64>,
    ) -> Result<Path, OpsError> {
        edge(
            walls,
            tool,
            stock,
            &part(walls, stock),
            &FEEDS,
            Some(CHORD),
            lead,
            Direction::Climb,
            SetupId(0),
            ToolId(2),
        )
    }

    /// How far on the tool's side of walls a point is.
    fn off_walls(walls: &Extrude, uv: [f64; 2]) -> f64 {
        match walls.tool_side() {
            ToolSide::Inside => walls.true_outline().depth(uv),
            ToolSide::Outside => -walls.true_outline().depth(uv),
        }
    }

    fn near(got: f64, want: f64) {
        assert!((got - want).abs() < 1e-9, "{got} is not {want}");
    }

    #[test]
    fn a_chamfer_mill_is_set_with_the_chamfer_on_the_middle_of_its_flank() {
        let (walls, _) = walls(block(), ToolSide::Outside, 16.0);
        let walls = walls.with_break(Break::Chamfer(1.0)).expect("broken");
        let tool = chamfer_mill();
        let found = settings(&walls, &tool).expect("settings");
        assert_eq!(found.len(), 4);
        // The flank is 5.75 across and the chamfer takes 1 of it: 2.375
        // of flank is left below the chamfer and as much above.
        let cone = tool.ground_cone().expect("a cone");
        let first = found[0];
        near(first.off, 0.25 + 2.375);
        near(cone.radius_at(first.band.0) - cone.tip_r, 2.375);
        near(cone.body_r - cone.radius_at(first.band.1), 2.375);
        // The cone's radius where the chamfer leaves the walls is how far
        // the axis is from them, and the chamfer's top is its own width
        // farther out and higher.
        for set in &found {
            near(cone.radius_at(set.band.0), set.off);
            near(cone.radius_at(set.band.1), set.off + 1.0);
            near(set.below - set.band.0, 1.0);
            near(set.below - set.band.1, 0.0);
        }
        // Each other setting is nearer the tip, and none is at the rim
        // of the tip flat.
        for pair in found.windows(2) {
            assert!(pair[1].off < pair[0].off && pair[1].below < pair[0].below);
        }
        assert!(found[3].off > cone.tip_r + 0.5);
        // A chamfer as wide as the flank has the one setting.
        let wide = Tool {
            dia: 8.0,
            ..chamfer_mill()
        };
        let all = walls
            .clone()
            .with_break(Break::Chamfer(3.75))
            .expect("wide");
        let found = settings(&all, &wide).expect("settings");
        assert_eq!(found.len(), 1);
        near(found[0].off, 0.25);
    }

    #[test]
    fn a_rounder_is_set_with_its_arc_touching_the_walls_and_their_high_end() {
        let (walls, _) = walls(block(), ToolSide::Outside, 16.0);
        let walls = walls.with_break(Break::Round(1.0)).expect("broken");
        let found = settings(&walls, &rounder()).expect("settings");
        assert_eq!(found.len(), 1);
        near(found[0].off, 2.0);
        near(found[0].below, 2.0);
        assert_eq!(found[0].band, (1.0, 2.0));
        // Within the stated closeness of the round's radius the tool is
        // taken, set by its own numbers.
        let mut near_enough = rounder();
        near_enough
            .rounder
            .as_mut()
            .expect("a rounder")
            .radius_error = -0.008;
        assert!(settings(&walls, &near_enough).is_ok());
    }

    #[test]
    fn the_points_held_against_the_part_are_off_the_form_that_cuts_the_edge() {
        for (tool, _) in tools() {
            let solid = Silhouette::of(&tool);
            let top = solid.cutting_top().expect("a top");
            let band = (0.4 * top, 0.6 * top);
            let points = off_the_edge(&tool, band);
            assert!(points.contains(&Pt { r: 0.0, h: 0.0 }));
            assert!(points.iter().any(|p| p.h == 0.0 && p.r > 0.0), "the rim");
            assert!(points.iter().any(|p| p.h > band.1), "above the band");
            assert!(points.iter().any(|p| p.h > 0.0 && p.h < band.0));
            for p in &points {
                assert!(p.h < band.0 - 1e-9 || p.h > band.1 + 1e-9, "{p:?}");
                assert!(p.r <= solid.radius_at(p.h) + 1e-9, "{p:?} is off the tool");
            }
        }
    }

    #[test]
    fn the_pass_goes_once_round_at_one_height_as_far_from_the_walls_as_the_tool_is_set() {
        for (walls, stock) in standing() {
            for (tool, how) in tools() {
                let walls = walls.clone().with_break(how).expect("broken");
                let set = settings(&walls, &tool).expect("settings")[0];
                let path = broken(&walls, &tool, &stock, None).expect("path");
                assert!(path.steps.iter().all(|s| s.pose.axis == walls.axis()));
                let n = path.steps.len();
                assert!(n > 6);
                let at: Vec<([f64; 2], f64)> = path
                    .steps
                    .iter()
                    .map(|s| walls.locate(s.pose.tip))
                    .collect();
                // It comes over the start, comes down, goes round and
                // lifts from where it came down.
                assert_eq!(path.steps[0].motion, Motion::Reposition);
                assert_eq!(path.steps[n - 1].motion, Motion::Reposition);
                let travel = at[0].1;
                assert!(travel >= 6.0 + FEEDS.lift - 1e-9);
                near(at[n - 1].1, travel);
                for k in [0, 1] {
                    near(at[n - 1].0[k], at[0].0[k]);
                    near(at[1].0[k], at[0].0[k]);
                    near(at[n - 2].0[k], at[1].0[k]);
                }
                for (i, step) in path.steps.iter().enumerate().take(n - 1).skip(1) {
                    let feed = if i == 1 { FEEDS.plunge } else { FEEDS.feed };
                    assert!(matches!(step.motion, Motion::Cut { feed: f, .. } if f == feed));
                    near(at[i].1, 6.0 - set.below);
                }
                for w in at[1..n - 1].windows(2) {
                    for i in 0..=8 {
                        let t = f64::from(i) / 8.0;
                        let uv = [
                            w[0].0[0] + (w[1].0[0] - w[0].0[0]) * t,
                            w[0].0[1] + (w[1].0[1] - w[0].0[1]) * t,
                        ];
                        let off = off_walls(&walls, uv);
                        assert!(off >= set.off - 1e-9, "{uv:?} is {off} off");
                        assert!(off <= set.off + CHORD + 1e-9, "{uv:?} is {off} off");
                    }
                }
            }
        }
    }

    /// Points of a broken edge's surface: on the chamfer's flat or the
    /// round's arc, over the places of a grid that are within the break's
    /// reach of the walls on the material's side and not near the L's
    /// inside corner, which no round tool reaches into.
    fn on_the_break(walls: &Extrude, how: Break) -> Vec<P3> {
        let size = how.size();
        let mut found = Vec::new();
        for uv in grid([-24.0, -24.0], [24.0, 24.0], 0.37) {
            let into = -off_walls(walls, uv);
            if !(0.1 * size..=0.9 * size).contains(&into) {
                continue;
            }
            if uv[0].phypot(uv[1]) < 7.0 && !walls.is_convex() && !walls.has_arc() {
                continue;
            }
            let under = match how {
                Break::Chamfer(_) => size - into,
                Break::Round(_) => size - (size * size - (size - into).powi(2)).sqrt(),
            };
            found.push(walls.at(uv, walls.high() - under));
        }
        found
    }

    #[test]
    fn the_edge_is_left_at_the_finished_shape_and_nothing_else_is_cut() {
        for (which, (walls, stock)) in standing().into_iter().enumerate() {
            let before = roughed(&walls, &stock);
            for (tool, how) in tools() {
                let walls = walls.clone().with_break(how).expect("broken");
                let finished = part(&walls, &stock);
                let path = broken(&walls, &tool, &before, None).expect("path");
                // A straight side, an arc the tool is outside of and one
                // it is inside of are checked whole. The rest are held
                // to the finished shape at the edge alone.
                if which < 3 {
                    assert_eq!(findings(&finished, &tool, &before, &path), vec![]);
                    let body = bedev_verify::check_body(
                        &finished,
                        &before,
                        &Silhouette::of(&tool),
                        &path,
                        0.01,
                    )
                    .expect("checked");
                    assert_eq!(body.touches, vec![]);
                }
                let after = before.cut(&Silhouette::of(&tool), &path).expect("cut");
                let points = on_the_break(&walls, how);
                assert!(points.len() > 150, "{} points", points.len());
                for p in points {
                    assert!(finished(p).abs() < 1e-9, "{p:?} is not on the break");
                    // Before the pass the sharp edge stands over it.
                    assert!(
                        before.distance_at(p) < -1e-3,
                        "{:?} {:?} {how:?} is {} from air",
                        walls.locate(p),
                        walls.tool_side(),
                        before.distance_at(p)
                    );
                    let left = after.distance_at(p);
                    assert!(left.abs() <= CLOSE, "{how:?} is left {left} from {p:?}");
                }
            }
        }
    }

    #[test]
    fn a_chamfer_is_cut_nearer_the_tip_where_a_floor_is_near_under_it() {
        let (origin, u, v) = crate::tests::leaning();
        let boss = |low: f64| {
            Extrude::of(origin, u, v, block(), low, 6.0, ToolSide::Outside)
                .and_then(|walls| walls.with_break(Break::Chamfer(1.0)))
                .expect("walls")
        };
        let (_, stock) = walls(block(), ToolSide::Outside, 16.0);
        let tool = chamfer_mill();
        let height = |walls: &Extrude| {
            let path = broken(walls, &tool, &stock, None).expect("path");
            walls.locate(path.steps[1].pose.tip).1
        };
        // With room under it the tip is 3.375 below the high end: the
        // chamfer is cut by the middle of the flank.
        near(height(&boss(2.0)), 6.0 - 3.375);
        // A floor 3 below the high end is in the way of that and not of
        // the next setting, and one 2.5 below is in the way of both.
        let set = settings(&boss(3.0), &tool).expect("settings");
        assert!(set[0].below > 3.0 && set[1].below < 3.0);
        near(height(&boss(3.0)), 6.0 - set[1].below);
        assert!(set[1].below > 2.5 && set[2].below < 2.5);
        near(height(&boss(3.5)), 6.0 - set[2].below);
        near(height(&boss(4.3)), 6.0 - set[3].below);
        // A floor nearer than the last setting's tip refuses the tool,
        // with how far into the floor that tip goes.
        let low = 6.0 - set[3].below + 0.05;
        match broken(&boss(low), &tool, &stock, None) {
            Err(OpsError::Touches { depth, at }) => {
                assert!((depth - 0.05).abs() < 1e-9, "{depth}");
                near(boss(low).locate(at).1, 6.0 - set[3].below);
            }
            other => panic!("{other:?}"),
        }
    }

    /// The round boss of radius 12 with a chamfer of 1, standing inside
    /// a round pocket this much wider all round, in a blank nothing has
    /// been cut from.
    fn boss_in_a_pocket(gap: f64) -> (Extrude, Stock) {
        let (walls, stock) = walls(circle(), ToolSide::Outside, 30.0);
        let walls = walls
            .with_break(Break::Chamfer(1.0))
            .and_then(|w| w.bounded(Some(Outline::circle([0.0, 0.0], 12.0 + gap)), vec![]))
            .expect("a boss in a pocket");
        (walls, stock)
    }

    #[test]
    fn between_walls_and_a_loop_that_bounds_them_the_tool_is_set_where_it_fits() {
        let tool = chamfer_mill();
        let cone = tool.ground_cone().expect("a cone");
        // How far the axis is from the walls along a path, at least.
        let set_off = |walls: &Extrude, path: &Path| {
            let off = |s: &bedev_path::Step| off_walls(walls, walls.locate(s.pose.tip).0);
            let cut = &path.steps[1..path.steps.len() - 1];
            cut.iter().map(off).fold(f64::INFINITY, f64::min)
        };
        // With room for the whole tool the chamfer is on the middle of
        // the flank, as it is with no pocket round the boss. The tool is
        // 1 wider about its axis at the walls' high end than its axis is
        // off them, so that is a gap of twice 2.625 and 1.
        let (free, stock) = walls(circle(), ToolSide::Outside, 30.0);
        let free = free.with_break(Break::Chamfer(1.0)).expect("broken");
        let unbounded = broken(&free, &tool, &stock, None).expect("path");
        let (wide, _) = boss_in_a_pocket(6.25 + 2.0 * CHORD);
        assert_eq!(broken(&wide, &tool, &stock, None).as_ref(), Ok(&unbounded));
        assert!((set_off(&wide, &unbounded) - 2.625).abs() < CHORD + 1e-9);
        // In a gap of 4 it is set at a quarter of what is left over of
        // its flank, 1.4375 off the walls: the first setting at which it
        // keeps its width from the pocket.
        let (narrow, _) = boss_in_a_pocket(4.0);
        let path = broken(&narrow, &tool, &stock, None).expect("path");
        assert!((set_off(&narrow, &path) - 1.4375).abs() < CHORD + 1e-9);
        let within = narrow.within().expect("a pocket");
        for step in &path.steps {
            let (uv, h) = narrow.locate(step.pose.tip);
            // As wide as the tool is at the walls' high end.
            let wide = cone.radius_at(6.0 - h.min(6.0));
            assert!(within.depth(uv) >= wide - 1e-9, "{uv:?}");
        }
        assert_eq!(
            findings(&part(&narrow, &stock), &tool, &stock, &path),
            vec![]
        );
        // The path planned with no pocket would cut the pocket's rim.
        assert!(!findings(&part(&narrow, &stock), &tool, &stock, &unbounded).is_empty());
        // In a gap of 2 it fits at no setting, and is refused for the
        // one nearest its tip: 0.84375 off the walls and 1 wider.
        let (tight, _) = boss_in_a_pocket(2.0);
        let Err(OpsError::Gap {
            bound,
            at,
            gap,
            needs,
        }) = broken(&tight, &tool, &stock, None)
        else {
            panic!("a chamfer mill in a gap of 2");
        };
        assert_eq!(bound, 0);
        let (uv, h) = tight.locate(at);
        near(h, 6.0);
        assert!((off_walls(&tight, uv) - 0.84375).abs() < CHORD + 1e-9);
        assert!((gap - 2.0).abs() < 1e-6, "{gap}");
        assert!((needs - 2.6875).abs() < CHORD + 1e-6, "{needs}");
        // A lead must fit as well.
        assert!(broken(&narrow, &tool, &stock, Some(0.1)).is_ok());
        assert!(matches!(
            broken(&narrow, &tool, &stock, Some(2.0)),
            Err(OpsError::Gap { .. })
        ));
        // A rounder is as wide at the high end as its arc reaches: the
        // cylinder its arc touches and the round's radius more.
        let rounded = |gap: f64| {
            let (walls, _) = walls(circle(), ToolSide::Inside, 30.0);
            walls
                .with_break(Break::Round(1.0))
                .and_then(|w| w.bounded(None, vec![Outline::circle([0.0, 0.0], 12.0 - gap)]))
                .expect("a bore round a boss")
        };
        assert!(broken(&rounded(5.0 + 2.0 * CHORD), &rounder(), &stock, None).is_ok());
        let Err(OpsError::Gap { gap, needs, .. }) = broken(&rounded(4.9), &rounder(), &stock, None)
        else {
            panic!("a rounder in a gap of 4.9");
        };
        assert!((gap - 4.9).abs() < 1e-6 && (needs - 5.0).abs() < CHORD + 1e-6);
    }

    #[test]
    fn a_lead_brings_the_tool_in_from_its_own_side_of_the_walls() {
        for (walls, stock) in standing() {
            for (tool, how) in tools() {
                let walls = walls.clone().with_break(how).expect("broken");
                let set = settings(&walls, &tool).expect("settings")[0];
                let plain = broken(&walls, &tool, &stock, None).expect("path");
                let led = broken(&walls, &tool, &stock, Some(1.5)).expect("led");
                assert_eq!(led.steps.len(), plain.steps.len() + 2);
                let at = |path: &Path, i: usize| walls.locate(path.steps[i].pose.tip).0;
                let (from, start) = (at(&led, 1), at(&led, 2));
                near((from[0] - start[0]).phypot(from[1] - start[1]), 1.5);
                assert!(off_walls(&walls, from) > set.off + 0.5);
                let n = led.steps.len();
                assert_eq!(at(&led, n - 2), from);
                assert_eq!(at(&led, n - 3), start);
                assert_eq!(start, at(&plain, 1));
            }
        }
        let (walls, stock) = walls(block(), ToolSide::Outside, 16.0);
        let walls = walls.with_break(Break::Chamfer(1.0)).expect("broken");
        assert_eq!(
            broken(&walls, &chamfer_mill(), &stock, Some(0.0)),
            Err(OpsError::Lead)
        );
    }

    #[test]
    fn a_tool_that_cannot_break_the_edge_is_refused_by_name() {
        let (sharp, stock) = walls(block(), ToolSide::Outside, 16.0);
        let chamfered = sharp.clone().with_break(Break::Chamfer(1.0)).expect("ok");
        let rounded = sharp.clone().with_break(Break::Round(1.0)).expect("ok");
        let refused =
            |walls: &Extrude, tool: &Tool| broken(walls, tool, &stock, None).expect_err("refused");
        assert_eq!(refused(&sharp, &chamfer_mill()), OpsError::NoBreak);
        assert_eq!(
            refused(&chamfered, &endmill(6.0)),
            OpsError::Tool(Kind::Endmill)
        );
        assert_eq!(
            refused(&chamfered, &rounder()),
            OpsError::EdgeTool {
                tool: Kind::CornerRounder,
                cuts: "round",
                edge: "chamfer"
            }
        );
        assert_eq!(
            refused(&rounded, &chamfer_mill()),
            OpsError::EdgeTool {
                tool: Kind::ChamferMill,
                cuts: "chamfer",
                edge: "round"
            }
        );
        // A flank 3.75 across does not reach across a chamfer of 3.8.
        let narrow = Tool {
            dia: 8.0,
            ..chamfer_mill()
        };
        let wide = sharp.clone().with_break(Break::Chamfer(3.8)).expect("ok");
        match refused(&wide, &narrow) {
            OpsError::ChamferTooWide { width, reaches } => {
                near(width, 3.8);
                near(reaches, 3.75);
            }
            other => panic!("{other:?}"),
        }
        // A mill of 60 degrees cuts no chamfer of 45.
        let mut steep = chamfer_mill();
        let ch = steep.chamfer.as_mut().expect("a chamfer mill");
        ch.angle = 60.0;
        ch.gauge_z = Chamfer::gauge_z_at_flat(60.0, 8.0, 0.5).expect("a cone");
        match refused(&chamfered, &steep) {
            OpsError::ChamferAngle { angle } => near(angle, 60.0),
            other => panic!("{other:?}"),
        }
        // An arc of 1 is not a round of 1.5.
        let other = sharp.clone().with_break(Break::Round(1.5)).expect("ok");
        assert_eq!(
            refused(&other, &rounder()),
            OpsError::RoundRadius {
                tool: 1.0,
                edge: 1.5
            }
        );
        // The choices are held to what a pass is held to.
        let with = |change: fn(&mut Feeds), chord: Option<f64>| {
            let mut how = FEEDS;
            change(&mut how);
            edge(
                &chamfered,
                &chamfer_mill(),
                &stock,
                &part(&chamfered, &stock),
                &how,
                chord,
                None,
                Direction::Climb,
                SetupId(0),
                ToolId(2),
            )
        };
        assert_eq!(with(|h| h.feed = 0.0, Some(CHORD)), Err(OpsError::Feed));
        assert_eq!(with(|h| h.plunge = -1.0, Some(CHORD)), Err(OpsError::Feed));
        assert_eq!(with(|h| h.lift = 0.0, Some(CHORD)), Err(OpsError::Lift));
        assert_eq!(with(|_| {}, None), Err(OpsError::Chord));
        assert_eq!(with(|_| {}, Some(0.0)), Err(OpsError::Chord));
    }
}
