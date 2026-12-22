//! What is done to a hole besides drilling it: a spot, which may be the
//! chamfer of its mouth, a thread tapped into it, and its walls reamed or
//! bored.
//!
//! Each is a tool taken down the axis of each of a row of holes and out
//! again, as a drill is, and reads from the stock what a drill reads:
//! how high the tool travels. None of them has to be as wide as its hole
//! is drawn but a reamer and a boring bar, which leave it so.

use bedev_math::Portable as _;
use bedev_path::{Dwell, Path, SetupId, ToolId};
use bedev_stock::Stock;
use bedev_tool::{Kind, Tool};

use crate::drill::{row, Down, Stands};
use crate::edge::ANGLE_WITHIN;
use crate::{positive, Hole, OpsError, DRILL_WITHIN};

/// How deep a spot is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpotTo {
    /// The tool's tip goes this far below each hole's mouth, in
    /// millimetres.
    Depth(f64),
    /// The tool's cone is this wide at each hole's mouth, in
    /// millimetres.
    Mouth(f64),
    /// The tool's cone leaves a chamfer this wide round each hole's
    /// mouth, in millimetres: it is that much wider than the hole on
    /// every side at the mouth.
    Chamfer(f64),
}

/// The choices holes are spotted with. None has a default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spotting {
    pub to: SpotTo,
    /// How long the tool waits at its depth, in seconds. With none it
    /// comes straight out.
    pub dwell: Option<f64>,
    /// The feed going down, in millimetres a minute.
    pub feed: f64,
    /// How far above the stock's top, along the tool axis, the tool
    /// travels between holes, in millimetres.
    pub lift: f64,
}

/// The cone a spot is cut with: a drill's point, or what is ground into
/// a chamfer mill.
struct Cone {
    /// The included angle, in degrees.
    angle: f64,
    /// The radius the cone begins at, at the tool's tip.
    tip_r: f64,
    /// The radius the cone ends at, where the tool's body begins.
    body_r: f64,
    /// How far above the tip the cone ends.
    top: f64,
    /// How much higher the cone is for each millimetre farther from
    /// the axis.
    steep: f64,
}

impl Cone {
    fn of(tool: &Tool) -> Result<Cone, OpsError> {
        match (tool.kind, tool.point, tool.ground_cone()) {
            (Kind::Drill, Some(angle), _) => {
                let body_r = tool.dia / 2.0;
                let steep = 1.0 / (angle / 2.0).to_radians().ptan();
                Ok(Cone {
                    angle,
                    tip_r: 0.0,
                    body_r,
                    top: body_r * steep,
                    steep,
                })
            }
            (Kind::Drill, None, _) => Err(OpsError::NoPoint),
            (Kind::ChamferMill, _, Some(cone)) => Ok(Cone {
                angle: 2.0 * cone.phi_half.to_degrees(),
                tip_r: cone.tip_r,
                body_r: cone.body_r,
                top: cone.flank_top(),
                steep: 1.0 / cone.phi_half.ptan(),
            }),
            _ => Err(OpsError::Tool(tool.kind)),
        }
    }

    /// How far above the tip the cone is this far from the axis.
    fn height_at(&self, r: f64) -> f64 {
        self.top - (self.body_r - r) * self.steep
    }

    /// How far below a hole's mouth the tip goes to make the cone
    /// `mouth` across there.
    fn down_to(&self, mouth: f64) -> Result<f64, OpsError> {
        if !(positive(mouth) && mouth / 2.0 > self.tip_r) {
            return Err(OpsError::Mouth);
        }
        if mouth / 2.0 > self.body_r + crate::EPS {
            return Err(OpsError::SpotTooWide {
                mouth,
                reaches: 2.0 * self.body_r,
            });
        }
        Ok(self.height_at(mouth / 2.0))
    }

    /// How far below its mouth the tip goes in a hole.
    fn depth(&self, to: SpotTo, hole: &Hole) -> Result<f64, OpsError> {
        match to {
            SpotTo::Depth(depth) if !positive(depth) => Err(OpsError::Depth),
            SpotTo::Depth(depth) if depth > self.top + crate::EPS => Err(OpsError::SpotPastCone {
                depth,
                cone: self.top,
            }),
            SpotTo::Depth(depth) => Ok(depth),
            SpotTo::Mouth(mouth) => self.down_to(mouth),
            SpotTo::Chamfer(width) => {
                if !positive(width) {
                    return Err(OpsError::Mouth);
                }
                if (self.angle - 90.0).abs() > ANGLE_WITHIN {
                    return Err(OpsError::ChamferAngle { angle: self.angle });
                }
                self.down_to(hole.dia + 2.0 * width)
            }
        }
    }
}

/// What [`spot`] refuses before it looks at the stock: a tool with no
/// cone, a feed, a lift or a dwell that is not positive, no holes, holes
/// along more than one direction, and a depth the tool's cone does not
/// make. Gives the tool's cone.
fn spot_checked(holes: &[Hole], tool: &Tool, how: &Spotting) -> Result<Cone, OpsError> {
    tool.check().map_err(OpsError::BadTool)?;
    let cone = Cone::of(tool)?;
    if !positive(how.feed) {
        return Err(OpsError::Feed);
    }
    if !positive(how.lift) {
        return Err(OpsError::Lift);
    }
    if how.dwell.is_some_and(|seconds| !positive(seconds)) {
        return Err(OpsError::Dwell);
    }
    row(holes, |_, hole| cone.depth(how.to, hole).map(drop))?;
    Ok(cone)
}

/// What [`spot`] refuses before it looks at the stock.
pub(crate) fn spot_sound(holes: &[Hole], tool: &Tool, how: &Spotting) -> Result<(), OpsError> {
    spot_checked(holes, tool, how).map(drop)
}

/// How far below a hole's mouth the tip of a tool goes in a spot there,
/// as [`spot`] takes it: the depth itself, or the depth at which the
/// tool's cone is as wide at the mouth as the spot says. Refused as
/// [`spot`] refuses it: for a tool with no cone, and for a depth the
/// cone does not make.
pub fn spot_depth(hole: &Hole, tool: &Tool, to: SpotTo) -> Result<f64, OpsError> {
    Cone::of(tool)?.depth(to, hole)
}

/// A path that spots holes, in the order they are given, and where the
/// tool waits in it.
///
/// The tool is one with a cone at its end, a drill that states its point
/// or a chamfer mill, and it need not be as wide as any hole. It stands
/// along the holes' axis with its tip on each hole's own, feeds down
/// from where it travels until its tip is as deep as the spot is, and
/// comes out. Never deeper: a depth is the tip's, and a mouth or a
/// chamfer is the depth at which the cone is that wide at the hole's
/// mouth, which the cone's angle gives. A spot is cut with the cone
/// alone, so one that would take the tool's body into the hole is
/// refused.
///
/// How high the tool travels is read from the stock as [`crate::drill`]
/// reads it. Nothing is asked of what stands in the hole: the chamfer of
/// a hole already drilled is a thin ring of material, and a spot before
/// drilling is all of it.
pub fn spot(
    holes: &[Hole],
    tool: &Tool,
    stock: &Stock,
    how: &Spotting,
    setup: SetupId,
    id: ToolId,
) -> Result<(Path, Vec<Dwell>), OpsError> {
    let cone = spot_checked(holes, tool, how)?;
    let down = Down {
        r: tool.dia / 2.0,
        // Each was found to have one when the holes were checked.
        depth: &|hole| cone.depth(how.to, hole).unwrap_or(0.0),
        past: 0.0,
        stands: Stands::Any,
        peck: None,
        feed: how.feed,
        out: None,
        dwell: how.dwell,
        lift: how.lift,
    };
    down.path(holes, stock, setup, id)
}

/// The choices holes are tapped with. None has a default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tapping {
    /// How far below the mouth the tap's end goes, along the hole's
    /// axis, in millimetres.
    pub depth: f64,
    /// The spindle's speed, in turns a minute. A tap goes its pitch
    /// along its axis for each turn, so this and the pitch are its feed.
    pub speed: f64,
    /// How far above the stock's top, along the tool axis, the tap
    /// travels between holes, in millimetres.
    pub lift: f64,
}

/// The feed a tap of a pitch is fed at while the spindle turns at a
/// speed, in millimetres a minute: its pitch for each turn.
pub fn tap_feed(pitch: f64, speed: f64) -> f64 {
    pitch * speed
}

/// What [`tap`] refuses before it looks at the stock: a tool that is not
/// a sound tap, a speed, a lift or a depth that is not positive, no
/// holes, holes along more than one direction, and a hole that is not as
/// wide as the hole the tap goes into. Gives the tap's feed.
pub(crate) fn tap_sound(holes: &[Hole], tool: &Tool, how: &Tapping) -> Result<f64, OpsError> {
    tool.check().map_err(OpsError::BadTool)?;
    let (Kind::Tap, Some(pitch), Some(into)) = (tool.kind, tool.pitch, tool.hole_dia) else {
        return Err(OpsError::Tool(tool.kind));
    };
    if !positive(how.speed) {
        return Err(OpsError::Speed);
    }
    if !positive(how.lift) {
        return Err(OpsError::Lift);
    }
    if !positive(how.depth) {
        return Err(OpsError::Depth);
    }
    row(holes, |hole, at| fits(hole, at, into))?;
    Ok(tap_feed(pitch, how.speed))
}

/// Refuses a hole that is not as wide as the tool that goes into it
/// needs it.
fn fits(hole: usize, at: &Hole, needs: f64) -> Result<(), OpsError> {
    // A diameter that is no number is not the tool's either.
    let fits = (at.dia - needs).abs() <= DRILL_WITHIN;
    if fits {
        Ok(())
    } else {
        Err(OpsError::Fits {
            hole,
            dia: at.dia,
            needs,
        })
    }
}

/// A path that taps holes, in the order they are given.
///
/// The tap stands along the holes' axis with its tip on each hole's own.
/// It feeds down from where it travels until its end is `depth` below
/// the mouth, and feeds out again to where it travels, both at its pitch
/// for each turn of the spindle. The path says no more than that: which
/// way the spindle turns on the way out is the machine's to say where
/// the program is written.
///
/// A hole is as wide as the hole its tap states it goes into, and is
/// refused when it is not, and when anything stands on its axis or near
/// it, since a tap does not cut at its end. As a solid the tap is as
/// wide as that hole, so it takes nothing from the stock: a thread is
/// no shape of the part.
pub fn tap(
    holes: &[Hole],
    tool: &Tool,
    stock: &Stock,
    how: &Tapping,
    setup: SetupId,
    id: ToolId,
) -> Result<Path, OpsError> {
    let feed = tap_sound(holes, tool, how)?;
    let down = Down {
        r: tool.solid_dia() / 2.0,
        depth: &|_| how.depth,
        past: 0.0,
        stands: Stands::Opened,
        peck: None,
        feed,
        out: Some(feed),
        dwell: None,
        lift: how.lift,
    };
    let (path, _) = down.path(holes, stock, setup, id)?;
    Ok(path)
}

/// The choices the walls of holes are reamed or bored with. None has a
/// default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Boring {
    /// How far below the mouth the tool's end goes, along the hole's
    /// axis, in millimetres.
    pub depth: f64,
    /// The feed going down, in millimetres a minute.
    pub feed: f64,
    /// The feed coming out, in millimetres a minute. With none the tool
    /// comes out at the feed it went down at.
    pub out: Option<f64>,
    /// How long the tool waits at its depth, in seconds. With none it
    /// comes straight out.
    pub dwell: Option<f64>,
    /// How far above the stock's top, along the tool axis, the tool
    /// travels between holes, in millimetres.
    pub lift: f64,
}

/// What [`bore`] refuses before it looks at the stock: a tool that is
/// not a sound one of the kind asked for, a feed, a lift, a depth or a
/// dwell that is not positive, no holes, holes along more than one
/// direction, and a hole that is not of the tool's diameter.
pub(crate) fn bore_sound(
    holes: &[Hole],
    tool: &Tool,
    with: Kind,
    how: &Boring,
) -> Result<(), OpsError> {
    tool.check().map_err(OpsError::BadTool)?;
    let bores = matches!(with, Kind::Reamer | Kind::BoringBar);
    if tool.kind != with || !bores {
        return Err(OpsError::Tool(tool.kind));
    }
    if !(positive(how.feed) && how.out.is_none_or(positive)) {
        return Err(OpsError::Feed);
    }
    if !positive(how.lift) {
        return Err(OpsError::Lift);
    }
    if !positive(how.depth) {
        return Err(OpsError::Depth);
    }
    if how.dwell.is_some_and(|seconds| !positive(seconds)) {
        return Err(OpsError::Dwell);
    }
    row(holes, |hole, at| fits(hole, at, tool.dia))
}

/// A path that reams or bores the walls of holes, in the order they are
/// given, and where the tool waits in it.
///
/// The tool is a reamer or a boring bar, whichever `with` says, as wide
/// as each hole is. It stands along the holes' axis with its tip on each
/// hole's own, feeds down from where it travels until its end is `depth`
/// below the mouth, waits there where a dwell is stated, and feeds out
/// to where it travels, so that it does not mark the walls it has just
/// cut.
///
/// A hole is refused when anything stands on its axis or near it:
/// neither tool cuts at its centre, so the hole is opened first, by a
/// drill that is narrower, in a circle of its own.
pub fn bore(
    holes: &[Hole],
    tool: &Tool,
    with: Kind,
    stock: &Stock,
    how: &Boring,
    setup: SetupId,
    id: ToolId,
) -> Result<(Path, Vec<Dwell>), OpsError> {
    bore_sound(holes, tool, with, how)?;
    let down = Down {
        r: tool.dia / 2.0,
        depth: &|_| how.depth,
        past: 0.0,
        stands: Stands::Opened,
        peck: None,
        feed: how.feed,
        out: Some(how.out.unwrap_or(how.feed)),
        dwell: how.dwell,
        lift: how.lift,
    };
    down.path(holes, stock, setup, id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drill::tests::{bit, drilled, ids, Plate};
    use crate::tests::findings;
    use crate::{drill, Drilling};
    use bedev_math::P3;
    use bedev_path::{Contact, Motion};
    use bedev_tool::{Chamfer, Silhouette};

    /// A drill ground to spot with: 10 across with a 90 degree point,
    /// which is 5 long.
    fn spotter() -> Tool {
        Tool {
            point: Some(90.0),
            flute_len: Some(12.0),
            ..Tool::new(Kind::Drill, 10.0)
        }
    }

    /// A chamfer mill of 90 degrees, 12 across, with a flat 1 across at
    /// its tip.
    fn mill() -> Tool {
        Tool {
            chamfer: Some(Chamfer {
                angle: 90.0,
                angle_error: 0.0,
                gauge_dia: 8.0,
                gauge_z: 3.5,
                tip_dia: 1.0,
                measured: false,
            }),
            ..Tool::new(Kind::ChamferMill, 12.0)
        }
    }

    fn tap_tool() -> Tool {
        Tool {
            pitch: Some(1.0),
            hole_dia: Some(5.0),
            flute_len: Some(15.0),
            ..Tool::new(Kind::Tap, 6.0)
        }
    }

    fn reamer(dia: f64) -> Tool {
        Tool {
            flute_len: Some(20.0),
            ..Tool::new(Kind::Reamer, dia)
        }
    }

    fn spotting(to: SpotTo) -> Spotting {
        Spotting {
            to,
            dwell: None,
            feed: 100.0,
            lift: 5.0,
        }
    }

    const DRILLING: Drilling = Drilling {
        depth: 12.0,
        peck: None,
        feed: 120.0,
        lift: 5.0,
    };

    /// The plate with these holes drilled 12 deep by drills of their
    /// own diameters.
    fn opened(plate: &Plate, holes: &[Hole]) -> Stock {
        let (setup, id) = ids();
        holes.iter().fold(plate.stock.clone(), |stock, hole| {
            let tool = bit(hole.dia);
            let path = drill(&[*hole], &tool, &stock, &DRILLING, setup, id).expect("drilled");
            stock.cut(&Silhouette::of(&tool), &path).expect("cut")
        })
    }

    /// How deep below the plate's top the lowest tip of a path goes.
    fn deepest(plate: &Plate, path: &Path) -> f64 {
        path.steps
            .iter()
            .map(|s| -plate.height(s.pose.tip))
            .fold(f64::NEG_INFINITY, f64::max)
    }

    #[test]
    fn a_spot_goes_as_deep_as_it_says_and_never_deeper_along_a_leaning_axis() {
        let plate = Plate::new(20.0, 0.0);
        assert!(plate.axis.z.abs() < 0.95, "the frame really leans");
        // The holes are 6 across and the tool 10: a spot's tool is not
        // its hole's.
        let holes = [plate.hole(4.0, -3.0, 6.0), plate.hole(-7.0, 5.0, 6.0)];
        let (setup, id) = ids();
        for (tool, to, deep) in [
            (spotter(), SpotTo::Depth(1.5), 1.5),
            // A cone of 90 degrees is as deep as half its width.
            (spotter(), SpotTo::Mouth(4.0), 2.0),
            (spotter(), SpotTo::Chamfer(0.5), 3.5),
            // The mill's flat is 1 across, so it is that much less deep.
            (mill(), SpotTo::Mouth(4.0), 1.5),
            (mill(), SpotTo::Chamfer(0.5), 3.0),
        ] {
            let (path, dwells) =
                spot(&holes, &tool, &plate.stock, &spotting(to), setup, id).expect("path");
            assert!(dwells.is_empty());
            assert!(path.steps.iter().all(|s| s.pose.axis == plate.axis));
            assert!((deepest(&plate, &path) - deep).abs() < 1e-9, "{to:?}");
            // Each hole is a reposition over it, one feed down and a
            // reposition out, on the hole's own axis.
            assert_eq!(path.steps.len(), 6);
            for (hole, steps) in holes.iter().zip(path.steps.chunks(3)) {
                assert!(steps.iter().all(|s| plate.off(hole, s.pose.tip) < 1e-9));
                assert_eq!(steps[0].motion, Motion::Reposition);
                assert_eq!(
                    steps[1].motion,
                    Motion::Cut {
                        contact: Contact::Tip,
                        feed: 100.0
                    }
                );
                assert_eq!(steps[2].motion, Motion::Reposition);
                assert!((plate.height(steps[0].pose.tip) - 5.0).abs() < 1e-6);
                assert!((plate.height(steps[1].pose.tip) + deep).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn a_spot_to_a_mouth_leaves_the_stock_that_wide_at_the_mouth() {
        let plate = Plate::new(20.0, 0.0);
        let hole = plate.hole(2.0, 1.0, 6.0);
        let (setup, id) = ids();
        for tool in [spotter(), mill()] {
            let how = spotting(SpotTo::Mouth(4.0));
            let (path, _) = spot(&[hole], &tool, &plate.stock, &how, setup, id).expect("path");
            let after = plate.stock.cut(&Silhouette::of(&tool), &path).expect("cut");
            // Just under the plate's top, open inside the mouth's
            // radius and standing outside it.
            let probe = |off: f64| after.distance_at(plate.at(2.0 + off, 1.0, -0.05));
            assert!(probe(1.6) > 0.0);
            assert!(probe(2.4) < 0.0);
        }
    }

    #[test]
    fn a_chamfer_spotted_on_a_drilled_hole_is_the_width_stated_and_cuts_nothing_else() {
        let plate = Plate::new(20.0, 0.0);
        let hole = plate.hole(2.0, 1.0, 6.0);
        let stock = opened(&plate, &[hole]);
        let (setup, id) = ids();
        let tool = spotter();
        let how = spotting(SpotTo::Chamfer(1.0));
        let (path, _) = spot(&[hole], &tool, &stock, &how, setup, id).expect("path");
        // A hole 6 across chamfered 1 wide is 8 across at its mouth, and
        // a cone of 90 degrees is 4 deep there.
        assert!((deepest(&plate, &path) - 4.0).abs() < 1e-9);
        // The part keeps what is outside the drilled hole and its
        // chamfer: a flat at 45 degrees from 1 below the mouth on the
        // walls to 1 outside them at it.
        let point_len = bit(6.0).point_len().expect("a point");
        let kept = |p: P3| {
            let d = p - hole.mouth;
            let down = -d.dot(hole.axis);
            let off = (d + hole.axis * down).length();
            let flat = (off - 3.0 - 1.0 + down) / std::f64::consts::SQRT_2;
            let chamfer = flat.max(-down);
            plate
                .stock
                .blank()
                .distance(p)
                .max(-drilled(&hole, 12.0, point_len, p))
                .max(-chamfer)
        };
        let found = findings(&kept, &tool, &stock, &path);
        assert!(found.is_empty(), "{found:?}");
        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        let probe = |off: f64, down: f64| after.distance_at(plate.at(2.0 + off, 1.0, -down));
        assert!(probe(3.6, 0.1) > 0.0, "the chamfer is open");
        assert!(probe(3.4, 1.4) < 0.0, "the walls below it stand");
    }

    #[test]
    fn a_spot_the_cone_does_not_make_is_refused() {
        let plate = Plate::new(20.0, 0.0);
        let hole = plate.hole(0.0, 0.0, 6.0);
        let (setup, id) = ids();
        let plan = |tool: &Tool, how: Spotting| {
            spot(&[hole], tool, &plate.stock, &how, setup, id).expect_err("refused")
        };
        // Deeper than the cone is long, the body would drill the hole.
        assert!(matches!(
            plan(&spotter(), spotting(SpotTo::Depth(5.5))),
            OpsError::SpotPastCone { depth, cone } if depth == 5.5 && (cone - 5.0).abs() < 1e-9
        ));
        assert_eq!(
            plan(&spotter(), spotting(SpotTo::Mouth(11.0))),
            OpsError::SpotTooWide {
                mouth: 11.0,
                reaches: 10.0
            }
        );
        // A hole 6 across chamfered 2.5 wide is 11 at its mouth.
        assert!(matches!(
            plan(&spotter(), spotting(SpotTo::Chamfer(2.5))),
            OpsError::SpotTooWide { .. }
        ));
        assert_eq!(
            plan(&spotter(), spotting(SpotTo::Depth(0.0))),
            OpsError::Depth
        );
        assert_eq!(
            plan(&spotter(), spotting(SpotTo::Mouth(-1.0))),
            OpsError::Mouth
        );
        // No wider than the mill's own flat.
        assert_eq!(plan(&mill(), spotting(SpotTo::Mouth(1.0))), OpsError::Mouth);
        // A chamfer is a flat at 45 degrees, which a 118 degree point
        // does not leave.
        assert_eq!(
            plan(&bit(10.0), spotting(SpotTo::Chamfer(0.5))),
            OpsError::ChamferAngle { angle: 118.0 }
        );
        assert_eq!(
            plan(&Tool::new(Kind::Drill, 10.0), spotting(SpotTo::Depth(1.0))),
            OpsError::NoPoint
        );
        assert_eq!(
            plan(
                &Tool::new(Kind::Endmill, 10.0),
                spotting(SpotTo::Depth(1.0))
            ),
            OpsError::Tool(Kind::Endmill)
        );
        let mut how = spotting(SpotTo::Depth(1.0));
        how.dwell = Some(0.0);
        assert_eq!(plan(&spotter(), how), OpsError::Dwell);
        how.dwell = None;
        how.feed = 0.0;
        assert_eq!(plan(&spotter(), how), OpsError::Feed);
    }

    #[test]
    fn a_spot_waits_at_its_depth_where_a_dwell_is_stated() {
        let plate = Plate::new(20.0, 0.0);
        let holes = [plate.hole(4.0, -3.0, 6.0), plate.hole(-7.0, 5.0, 6.0)];
        let (setup, id) = ids();
        let mut how = spotting(SpotTo::Depth(2.0));
        how.dwell = Some(0.5);
        let (path, dwells) = spot(&holes, &spotter(), &plate.stock, &how, setup, id).expect("path");
        assert_eq!(dwells.len(), 2);
        for dwell in dwells {
            assert_eq!(dwell.seconds, 0.5);
            let at = plate.height(path.steps[dwell.step].pose.tip);
            assert!((at + 2.0).abs() < 1e-9, "at its depth: {at}");
        }
    }

    #[test]
    fn a_tap_goes_in_and_out_along_the_axis_at_its_pitch_for_each_turn() {
        let plate = Plate::new(20.0, 0.0);
        let holes = [plate.hole(4.0, -3.0, 5.0), plate.hole(-7.0, 5.0, 5.0)];
        let stock = opened(&plate, &holes);
        let (setup, id) = ids();
        let tool = tap_tool();
        let how = Tapping {
            depth: 9.0,
            speed: 400.0,
            lift: 5.0,
        };
        let path = tap(&holes, &tool, &stock, &how, setup, id).expect("path");
        assert!(path.steps.iter().all(|s| s.pose.axis == plate.axis));
        assert_eq!(path.steps.len(), 6);
        for (hole, steps) in holes.iter().zip(path.steps.chunks(3)) {
            assert!(steps.iter().all(|s| plate.off(hole, s.pose.tip) < 1e-9));
            assert_eq!(steps[0].motion, Motion::Reposition);
            // In and out are both fed, at a pitch of 1 for each of 400
            // turns a minute.
            for step in &steps[1..] {
                let Motion::Cut { feed, .. } = step.motion else {
                    panic!("a tap is fed both ways");
                };
                assert_eq!(feed, 400.0);
                assert_eq!(feed, tool.pitch.unwrap() * how.speed);
            }
            assert!((plate.height(steps[1].pose.tip) + 9.0).abs() < 1e-9);
            assert!((plate.height(steps[2].pose.tip) - 5.0).abs() < 1e-6);
        }
        // A thread is no shape of the stock: the tap takes nothing from
        // a hole of the diameter it goes into, and nothing is found.
        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        for (off, down) in [(2.4, 3.0), (2.6, 3.0), (2.9, 8.0), (0.0, 13.0)] {
            let p = plate.at(4.0 + off, -3.0, -down);
            assert!((after.distance_at(p) - stock.distance_at(p)).abs() < 1e-9);
        }
        let point_len = bit(5.0).point_len().expect("a point");
        let kept = |p: P3| {
            holes.iter().fold(plate.stock.blank().distance(p), |d, h| {
                d.max(-drilled(h, 12.0, point_len, p))
            })
        };
        let found = findings(&kept, &tool, &stock, &path);
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn a_tap_is_refused_a_hole_that_is_not_the_one_it_goes_into_or_is_not_opened() {
        let plate = Plate::new(20.0, 0.0);
        let hole = plate.hole(2.0, 1.0, 5.0);
        let (setup, id) = ids();
        let how = Tapping {
            depth: 9.0,
            speed: 400.0,
            lift: 5.0,
        };
        // Not drilled yet.
        assert!(matches!(
            tap(&[hole], &tap_tool(), &plate.stock, &how, setup, id),
            Err(OpsError::NotOpened { hole: 0, stands }) if (stands - 9.0).abs() < 1e-6
        ));
        let stock = opened(&plate, &[hole]);
        // The circle is the hole the tap goes into, not the thread's
        // own diameter.
        let major = Hole { dia: 6.0, ..hole };
        assert_eq!(
            tap(&[major], &tap_tool(), &stock, &how, setup, id),
            Err(OpsError::Fits {
                hole: 0,
                dia: 6.0,
                needs: 5.0
            })
        );
        let with = |change: fn(&mut Tapping)| {
            let mut how = how;
            change(&mut how);
            tap(&[hole], &tap_tool(), &stock, &how, setup, id).expect_err("refused")
        };
        assert_eq!(with(|h| h.speed = 0.0), OpsError::Speed);
        assert_eq!(with(|h| h.depth = -1.0), OpsError::Depth);
        assert_eq!(with(|h| h.lift = 0.0), OpsError::Lift);
        assert_eq!(
            tap(&[hole], &bit(5.0), &stock, &how, setup, id),
            Err(OpsError::Tool(Kind::Drill))
        );
        // Deeper than the hole is drilled, the tap's end meets its
        // bottom.
        assert!(matches!(
            with(|h| h.depth = 16.0),
            OpsError::NotOpened { hole: 0, .. }
        ));
    }

    #[test]
    fn a_reamer_feeds_in_waits_and_feeds_out_and_leaves_the_hole_its_own_diameter() {
        let plate = Plate::new(20.0, 0.0);
        // Drilled 5.8 across in a circle of its own, reamed to 6.
        let drilled_at = plate.hole(2.0, 1.0, 5.8);
        let hole = Hole {
            dia: 6.0,
            ..drilled_at
        };
        let stock = opened(&plate, &[drilled_at]);
        let (setup, id) = ids();
        let tool = reamer(6.0);
        let how = Boring {
            depth: 10.0,
            feed: 80.0,
            out: Some(200.0),
            dwell: Some(0.25),
            lift: 5.0,
        };
        let (path, dwells) =
            bore(&[hole], &tool, Kind::Reamer, &stock, &how, setup, id).expect("path");
        assert_eq!(path.steps.len(), 3);
        assert!(path
            .steps
            .iter()
            .all(|s| s.pose.axis == plate.axis && plate.off(&hole, s.pose.tip) < 1e-9));
        assert_eq!(path.steps[0].motion, Motion::Reposition);
        assert!(matches!(path.steps[1].motion, Motion::Cut { feed, .. } if feed == 80.0));
        assert!(matches!(path.steps[2].motion, Motion::Cut { feed, .. } if feed == 200.0));
        assert!((plate.height(path.steps[1].pose.tip) + 10.0).abs() < 1e-9);
        assert!((plate.height(path.steps[2].pose.tip) - 5.0).abs() < 1e-6);
        assert_eq!(
            dwells,
            vec![Dwell {
                step: 1,
                seconds: 0.25
            }]
        );
        // With no feed out stated it comes out at the feed it went in at.
        let plain = Boring {
            out: None,
            dwell: None,
            ..how
        };
        let (path, dwells) =
            bore(&[hole], &tool, Kind::Reamer, &stock, &plain, setup, id).expect("path");
        assert!(dwells.is_empty());
        assert!(matches!(path.steps[2].motion, Motion::Cut { feed, .. } if feed == 80.0));
        // The ring between the two diameters is gone down to the depth.
        let after = stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        let probe = |off: f64, down: f64| after.distance_at(plate.at(2.0 + off, 1.0, -down));
        assert!(stock.distance_at(plate.at(2.0 + 2.97, 1.0, -5.0)) < 0.0);
        assert!(probe(2.97, 5.0) > 0.0);
        assert!(probe(3.1, 5.0) < 0.0);
    }

    #[test]
    fn a_hole_is_reamed_or_bored_only_by_its_own_kind_of_tool_at_its_own_diameter_once_opened() {
        let plate = Plate::new(20.0, 0.0);
        let hole = plate.hole(2.0, 1.0, 6.0);
        let (setup, id) = ids();
        let how = Boring {
            depth: 10.0,
            feed: 80.0,
            out: None,
            dwell: None,
            lift: 5.0,
        };
        let plan = |tool: &Tool, with: Kind, stock: &Stock, how: &Boring| {
            bore(&[hole], tool, with, stock, how, setup, id).map(drop)
        };
        assert!(matches!(
            plan(&reamer(6.0), Kind::Reamer, &plate.stock, &how),
            Err(OpsError::NotOpened { hole: 0, .. })
        ));
        let narrower = Hole { dia: 5.8, ..hole };
        let stock = opened(&plate, &[narrower]);
        assert_eq!(plan(&reamer(6.0), Kind::Reamer, &stock, &how), Ok(()));
        assert_eq!(
            plan(&reamer(6.0), Kind::BoringBar, &stock, &how),
            Err(OpsError::Tool(Kind::Reamer))
        );
        let bar = Tool {
            flute_len: Some(3.0),
            neck_dia: Some(4.5),
            neck_len: Some(20.0),
            ..Tool::new(Kind::BoringBar, 6.0)
        };
        assert_eq!(plan(&bar, Kind::BoringBar, &stock, &how), Ok(()));
        assert_eq!(
            plan(&reamer(6.1), Kind::Reamer, &stock, &how),
            Err(OpsError::Fits {
                hole: 0,
                dia: 6.0,
                needs: 6.1
            })
        );
        assert_eq!(
            plan(&bit(6.0), Kind::Drill, &stock, &how),
            Err(OpsError::Tool(Kind::Drill))
        );
        let with = |change: fn(&mut Boring)| {
            let mut how = how;
            change(&mut how);
            plan(&reamer(6.0), Kind::Reamer, &stock, &how).expect_err("refused")
        };
        assert_eq!(with(|h| h.out = Some(0.0)), OpsError::Feed);
        assert_eq!(with(|h| h.dwell = Some(f64::NAN)), OpsError::Dwell);
        assert_eq!(with(|h| h.depth = 0.0), OpsError::Depth);
    }
}
