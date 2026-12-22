//! Drilling: a drill fed down the axis of each of a row of round holes.

use bedev_math::{Portable as _, P3, V3};
use bedev_path::{Contact, Dwell, Motion, Path, Pose, SetupId, Step, ToolId};
use bedev_stock::Stock;
use bedev_tool::{Kind, Tool};

use crate::{positive, OpsError, EPS};

/// How far a drill's diameter may be from the diameter of a hole it
/// drills, in millimetres.
pub const DRILL_WITHIN: f64 = 0.001;

/// How many places round each of two circles of a hole the stock's top is
/// read at, besides its centre.
const ROUND: usize = 12;

/// A round hole to drill: a circle drawn on a plane, and the direction
/// out of the material the drill stands along.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hole {
    /// The mouth: the circle's centre, on the plane the hole is drawn on.
    pub mouth: P3,
    /// The unit direction from the mouth out of the material. The drill
    /// stands along it and goes in against it.
    pub axis: V3,
    /// The circle's diameter, in millimetres.
    pub dia: f64,
}

/// How a drill comes out between two bites of one hole.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Peck {
    /// The most the drill goes deeper at a time, in millimetres.
    pub takes: f64,
    /// How far above where it left off the drill comes back down to
    /// before it feeds again, in millimetres.
    pub back: f64,
}

/// The choices holes are drilled with. None has a default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drilling {
    /// How far below the mouth the drill's full diameter goes, along the
    /// hole's axis, in millimetres. The point goes deeper by its length.
    pub depth: f64,
    /// With none the drill feeds to depth in one go.
    pub peck: Option<Peck>,
    /// The feed going down, in millimetres a minute.
    pub feed: f64,
    /// How far above the stock's top, along the tool axis, the drill
    /// travels between holes and comes out to between pecks, in
    /// millimetres.
    pub lift: f64,
}

/// Two directions square to `axis` and to each other.
fn across(axis: V3) -> (V3, V3) {
    // The world axis the direction leans on least is never along it.
    let (ax, ay, az) = (axis.x.abs(), axis.y.abs(), axis.z.abs());
    let world = if ax <= ay && ax <= az {
        V3::X
    } else if ay <= az {
        V3::Y
    } else {
        V3::Z
    };
    let u = (world - axis * world.dot(axis)).unit().unwrap_or(V3::X);
    (u, axis.cross(u))
}

/// A path that drills holes, in the order they are given.
///
/// The drill stands along the holes' axis, which is one direction for
/// them all, with its tip on each hole's own axis. It goes down until
/// its full diameter is `depth` below the mouth, so its tip ends the
/// point's length below that. A through hole is one whose depth takes
/// the full diameter out of the far side.
///
/// How high the stock's top stands is read from the stock: over each
/// hole, which says where its material begins, and over each hole and
/// the straight way from one to the next, which says how high the drill
/// travels, a lift above the highest of them and of the mouths. The
/// drill feeds down from that height.
///
/// With a peck, what stands between a hole's top and where the tip ends
/// is taken in bites, evenly deep and as few as leaves none deeper than
/// the peck. After each bite but the last the drill comes out to the
/// height it travels at and back down to `back` above where it left off,
/// neither move a cut. Where that is no lower than the height it travels
/// at, it feeds on from there.
///
/// A hole is refused when nothing stands where the drill would go, and
/// when what stands there is deeper than the drill's flutes are long:
/// the flutes are what carries the chips out, and a drill's body is as
/// wide as its hole, so checking would not find it.
///
/// Only a drill that states its point is planned for, and only in holes
/// of its own diameter.
pub fn drill(
    holes: &[Hole],
    tool: &Tool,
    stock: &Stock,
    how: &Drilling,
    setup: SetupId,
    id: ToolId,
) -> Result<Path, OpsError> {
    let point_len = sound(holes, tool, how)?;
    let r = tool.dia / 2.0;
    let down = Down {
        r,
        depth: &|_| how.depth,
        past: point_len,
        stands: Stands::Cut {
            rise: &|off| point_len * off / r,
            cuts: tool.flute_len.unwrap_or(point_len),
        },
        peck: how.peck,
        feed: how.feed,
        out: None,
        dwell: None,
        lift: how.lift,
    };
    let (path, _) = down.path(holes, stock, setup, id)?;
    Ok(path)
}

/// What the stock must hold where a tool goes down a hole.
pub(crate) enum Stands<'a> {
    /// Something stands that the tool's end meets, and no more of it
    /// above where the tip ends than the tool cuts.
    Cut {
        /// How far above its tip the tool's end is, a distance from
        /// its axis.
        rise: &'a dyn Fn(f64) -> f64,
        /// How deep the tool cuts, in millimetres.
        cuts: f64,
    },
    /// Nothing stands on the hole's axis or near it: the hole was
    /// opened by a run before.
    Opened,
    /// Nothing is asked of it.
    Any,
}

/// How a tool goes down each of a row of holes along their axis: what
/// every path down a hole is made of.
pub(crate) struct Down<'a> {
    /// The radius the tool is looked under and travels as wide as, in
    /// millimetres.
    pub r: f64,
    /// How far below its mouth the tool is taken down a hole, before
    /// what is `past`.
    pub depth: &'a dyn Fn(&Hole) -> f64,
    /// How much deeper than that the tip ends, in millimetres.
    pub past: f64,
    pub stands: Stands<'a>,
    /// With none the tool feeds down in one go.
    pub peck: Option<Peck>,
    /// The feed going down, in millimetres a minute.
    pub feed: f64,
    /// The feed coming out of a hole, once the tip is as deep as it
    /// goes. With none the tool comes out as it travels, not at a feed.
    pub out: Option<f64>,
    /// How long the tool waits where its tip is deepest, in seconds.
    pub dwell: Option<f64>,
    /// How far above the stock's top the tool travels, in millimetres.
    pub lift: f64,
}

impl Down<'_> {
    /// The path down these holes, which stand along one direction, in
    /// the order they are given, and where the tool waits in it.
    pub(crate) fn path(
        &self,
        holes: &[Hole],
        stock: &Stock,
        setup: SetupId,
        id: ToolId,
    ) -> Result<(Path, Vec<Dwell>), OpsError> {
        let how = self;
        let r = self.r;
        let Some(first) = holes.first() else {
            return Err(OpsError::NoHoles);
        };
        let axis = first.axis;
        let (u, v) = across(axis);
        // How high a point is along the axis, above the first mouth.
        let height = |p: P3| (p - first.mouth).dot(axis);
        // The lowest any tip goes.
        let low = holes
            .iter()
            .map(|hole| height(hole.mouth) - (how.depth)(hole) - how.past)
            .fold(f64::INFINITY, f64::min);
        // How high the stock's top is over a point, if anything stands over
        // or under it there.
        let top_over = |p: P3| {
            let from = p + axis * (low - height(p));
            let stands = stock.top_above(from, axis);
            (stands > EPS).then_some(low + stands)
        };

        // For each hole, how high its material begins.
        let mut begins = Vec::with_capacity(holes.len());
        // The highest of every top the drill travels over and every mouth.
        let mut highest = f64::NEG_INFINITY;
        for (hole, at) in holes.iter().enumerate() {
            let bottom = height(at.mouth) - (how.depth)(at) - how.past;
            // The stock's top over the hole, whether any of it is above
            // the tool's end where that ends, and its top on the hole's
            // axis and near it.
            let (mut top, mut meets, mut inner) = (f64::NEG_INFINITY, false, f64::NEG_INFINITY);
            let mut look = |off: f64, turn: f64| {
                let p = at.mouth + u * (off * turn.pcos()) + v * (off * turn.psin());
                if let Some(found) = top_over(p) {
                    top = top.max(found);
                    if let Stands::Cut { rise, .. } = how.stands {
                        meets |= found > bottom + rise(off) + EPS;
                    }
                    if off <= 0.5 * r {
                        inner = inner.max(found);
                    }
                }
            };
            look(0.0, 0.0);
            for ring in [0.5 * r, 0.95 * r] {
                for k in 0..ROUND {
                    look(ring, std::f64::consts::TAU * k as f64 / ROUND as f64);
                }
            }
            match how.stands {
                Stands::Cut { cuts, .. } => {
                    if !meets {
                        return Err(OpsError::NothingStands);
                    }
                    if top - bottom > cuts + EPS {
                        return Err(OpsError::TooDeep {
                            level: top - bottom,
                            cuts,
                        });
                    }
                }
                Stands::Opened => {
                    if inner > bottom + EPS {
                        return Err(OpsError::NotOpened {
                            hole,
                            stands: inner - bottom,
                        });
                    }
                }
                Stands::Any => {}
            }
            // Where nothing stands, nothing begins above where the tip ends.
            let top = top.max(bottom);
            begins.push(top);
            highest = highest.max(top).max(height(at.mouth));
            // The straight way to the next hole, under the drill's width.
            if let Some(next) = holes.get(hole + 1) {
                let way = next.mouth - at.mouth;
                let way = way - axis * way.dot(axis);
                let side = axis
                    .cross(way)
                    .unit()
                    .map_or(V3::new(0.0, 0.0, 0.0), |s| s * r);
                let stops = (way.length() / stock.cell()).ceil().max(1.0) as usize;
                for k in 0..=stops {
                    let on = at.mouth + way * (k as f64 / stops as f64);
                    for p in [on, on + side, on + side * -1.0] {
                        highest = highest.max(top_over(p).unwrap_or(f64::NEG_INFINITY));
                    }
                }
            }
        }
        let travel = highest + how.lift;

        let mut steps: Vec<Step> = Vec::new();
        let mut dwells: Vec<Dwell> = Vec::new();
        for (at, top) in holes.iter().zip(begins) {
            let mouth = height(at.mouth);
            let bottom = mouth - (how.depth)(at) - how.past;
            let pose = |h: f64| Pose {
                tip: at.mouth + axis * (h - mouth),
                axis,
            };
            let go = |steps: &mut Vec<Step>, h: f64| {
                steps.push(Step {
                    pose: pose(h),
                    motion: Motion::Reposition,
                })
            };
            let stands = top - bottom;
            let bites = match how.peck {
                Some(peck) => (stands / peck.takes - EPS).ceil().max(1.0) as usize,
                None => 1,
            };
            go(&mut steps, travel);
            for k in 1..=bites {
                let to = if k == bites {
                    bottom
                } else {
                    top - stands * k as f64 / bites as f64
                };
                steps.push(Step {
                    pose: pose(to),
                    motion: Motion::Cut {
                        contact: Contact::Tip,
                        feed: how.feed,
                    },
                });
                if k == bites {
                    if let Some(seconds) = how.dwell {
                        dwells.push(Dwell {
                            step: steps.len() - 1,
                            seconds,
                        });
                    }
                }
                match how.out.filter(|_| k == bites) {
                    Some(feed) => steps.push(Step {
                        pose: pose(travel),
                        motion: Motion::Cut {
                            contact: Contact::Flank,
                            feed,
                        },
                    }),
                    None => go(&mut steps, travel),
                }
                // Back down, unless `back` above where it left off is no
                // lower than where it travels.
                if let Some(peck) = how.peck.filter(|p| k < bites && to + p.back < travel) {
                    go(&mut steps, to + peck.back);
                }
            }
        }
        let path = Path {
            setup,
            tool: id,
            steps,
        };
        Ok((path, dwells))
    }
}

/// What [`drill`] refuses before it looks at the stock: a tool that is
/// not a sound drill with a point, a feed, a lift, a depth, a peck or a
/// way back that is not positive, no holes, holes along more than one
/// direction, and a hole that is not of the drill's diameter. Gives the
/// length of the drill's point.
pub(crate) fn sound(holes: &[Hole], tool: &Tool, how: &Drilling) -> Result<f64, OpsError> {
    tool.check().map_err(OpsError::BadTool)?;
    if tool.kind != Kind::Drill {
        return Err(OpsError::Tool(tool.kind));
    }
    let Some(point_len) = tool.point_len() else {
        return Err(OpsError::NoPoint);
    };
    if !positive(how.feed) {
        return Err(OpsError::Feed);
    }
    if !positive(how.lift) {
        return Err(OpsError::Lift);
    }
    if !positive(how.depth) {
        return Err(OpsError::Depth);
    }
    if let Some(peck) = how.peck {
        if !positive(peck.takes) {
            return Err(OpsError::Peck);
        }
        if !positive(peck.back) {
            return Err(OpsError::Back);
        }
    }
    row(holes, |hole, at| {
        // A diameter that is no number is not the drill's either.
        let fits = (at.dia - tool.dia).abs() <= DRILL_WITHIN;
        if !fits {
            return Err(OpsError::Diameter {
                hole,
                dia: at.dia,
                drill: tool.dia,
            });
        }
        Ok(())
    })?;
    Ok(point_len)
}

/// Refuses a row of no holes, a hole that does not stand along the
/// direction the first does, and a hole that is not `sound`, which is
/// asked of each with its number, from zero.
pub(crate) fn row(
    holes: &[Hole],
    sound: impl Fn(usize, &Hole) -> Result<(), OpsError>,
) -> Result<(), OpsError> {
    let Some(first) = holes.first() else {
        return Err(OpsError::NoHoles);
    };
    let axis = first.axis;
    for (hole, at) in holes.iter().enumerate() {
        if (at.axis - axis).length() > EPS || (axis.length() - 1.0).abs() > EPS {
            return Err(OpsError::Axes { hole });
        }
        sound(hole, at)?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tests::{findings, leaning};
    use bedev_stock::Blank;
    use bedev_tool::Silhouette;

    pub(crate) fn ids() -> (SetupId, ToolId) {
        (SetupId(0), ToolId(3))
    }

    /// A drill with a 118 degree point and flutes 40 long.
    pub(crate) fn bit(dia: f64) -> Tool {
        Tool {
            point: Some(118.0),
            flute_len: Some(40.0),
            ..Tool::new(Kind::Drill, dia)
        }
    }

    const HOW: Drilling = Drilling {
        depth: 8.0,
        peck: None,
        feed: 120.0,
        lift: 5.0,
    };

    const PECKED: Drilling = Drilling {
        peck: Some(Peck {
            takes: 3.0,
            back: 0.5,
        }),
        ..HOW
    };

    /// A plate on a frame that stands along nothing in particular: round,
    /// 40 across, from `under` below the frame's plane to `over` above
    /// it. With it, a hole of a diameter at two distances across the
    /// frame.
    pub(crate) struct Plate {
        pub(crate) origin: P3,
        pub(crate) u: V3,
        pub(crate) v: V3,
        pub(crate) axis: V3,
        pub(crate) stock: Stock,
    }

    impl Plate {
        pub(crate) fn new(under: f64, over: f64) -> Plate {
            let (origin, u, v) = leaning();
            let axis = u.cross(v);
            let blank = Blank::Cylinder {
                base: origin + axis * -under,
                axis,
                radius: 20.0,
                height: under + over,
            };
            Plate {
                origin,
                u,
                v,
                axis,
                stock: Stock::new(blank, Some(0.25)).expect("stock"),
            }
        }

        pub(crate) fn at(&self, a: f64, b: f64, h: f64) -> P3 {
            self.origin + self.u * a + self.v * b + self.axis * h
        }

        pub(crate) fn hole(&self, a: f64, b: f64, dia: f64) -> Hole {
            Hole {
                mouth: self.at(a, b, 0.0),
                axis: self.axis,
                dia,
            }
        }

        /// How high a point is above the frame's plane.
        pub(crate) fn height(&self, p: P3) -> f64 {
            (p - self.origin).dot(self.axis)
        }

        /// How far a point is from a hole's axis.
        pub(crate) fn off(&self, hole: &Hole, p: P3) -> f64 {
            let d = p - hole.mouth;
            (d - self.axis * d.dot(self.axis)).length()
        }
    }

    /// The signed distance to what a drill takes out of a hole drilled
    /// `depth` deep from a mouth with nothing above it: the round of the
    /// hole down to its depth and the cone of the point under that.
    /// Never farther than is so.
    pub(crate) fn drilled(hole: &Hole, depth: f64, point_len: f64, p: P3) -> f64 {
        let d = p - hole.mouth;
        let down = -d.dot(hole.axis);
        let off = (d + hole.axis * down).length();
        let r = hole.dia / 2.0;
        // Three flat sides in the plane of `off` and `down`: the wall,
        // the mouth, and the flank of the cone from the rim at `depth` to
        // the tip. What they hold between them has no hollow, so the
        // greatest of the three is never farther than is so.
        let flank = ((off - r) * point_len + (down - depth) * r) / point_len.phypot(r);
        flank.max(off - r).max(-down)
    }

    fn part<'a>(
        plate: &'a Plate,
        holes: &'a [Hole],
        depth: f64,
        tool: &'a Tool,
    ) -> impl Fn(P3) -> f64 + 'a {
        let point_len = tool.point_len().expect("a point");
        move |p: P3| {
            holes.iter().fold(plate.stock.blank().distance(p), |d, h| {
                d.max(-drilled(h, depth, point_len, p))
            })
        }
    }

    #[test]
    fn the_tip_stays_on_the_holes_axis_and_ends_the_points_length_past_the_depth() {
        let plate = Plate::new(20.0, 0.0);
        let holes = [plate.hole(4.0, -3.0, 6.0), plate.hole(-7.0, 5.0, 6.0)];
        let (setup, id) = ids();
        let tool = bit(6.0);
        let path = drill(&holes, &tool, &plate.stock, &HOW, setup, id).expect("path");
        assert!(plate.axis.z.abs() < 0.95, "the frame really leans");
        assert!(path.steps.iter().all(|s| s.pose.axis == plate.axis));
        let point_len = tool.point_len().unwrap();
        // Each hole is a reposition over it, one feed down and a
        // reposition out.
        assert_eq!(path.steps.len(), 6);
        for (hole, steps) in holes.iter().zip(path.steps.chunks(3)) {
            for s in steps {
                assert!(plate.off(hole, s.pose.tip) < 1e-9);
            }
            let heights: Vec<f64> = steps.iter().map(|s| plate.height(s.pose.tip)).collect();
            assert!((heights[0] - 5.0).abs() < 1e-6, "{}", heights[0]);
            assert!((heights[1] + 8.0 + point_len).abs() < 1e-9);
            assert!((heights[2] - 5.0).abs() < 1e-6);
            assert_eq!(steps[0].motion, Motion::Reposition);
            assert_eq!(
                steps[1].motion,
                Motion::Cut {
                    contact: Contact::Tip,
                    feed: 120.0
                }
            );
            assert_eq!(steps[2].motion, Motion::Reposition);
        }
    }

    #[test]
    fn a_peck_takes_no_more_than_it_says_and_comes_right_out_between() {
        let plate = Plate::new(20.0, 0.0);
        let hole = plate.hole(2.0, 1.0, 6.0);
        let (setup, id) = ids();
        let tool = bit(6.0);
        let path = drill(&[hole], &tool, &plate.stock, &PECKED, setup, id).expect("path");
        let total = 8.0 + tool.point_len().unwrap();
        let bites = (total / 3.0).ceil() as usize;
        let cuts: Vec<usize> = (0..path.steps.len())
            .filter(|&i| path.steps[i].motion != Motion::Reposition)
            .collect();
        assert_eq!(cuts.len(), bites);
        let mut reached = 0.0;
        for (k, &i) in cuts.iter().enumerate() {
            let s = &path.steps[i];
            assert!(plate.off(&hole, s.pose.tip) < 1e-9);
            let depth = -plate.height(s.pose.tip);
            assert!(depth > reached && depth - reached <= 3.0 + 1e-9);
            // The drill came down to the bite from the height it travels
            // at, or from `back` above where it left off.
            let from = plate.height(path.steps[i - 1].pose.tip);
            assert_eq!(path.steps[i - 1].motion, Motion::Reposition);
            if k == 0 {
                assert!((from - 5.0).abs() < 1e-6);
            } else {
                assert!((from - (0.5 - reached)).abs() < 1e-9);
                let out = plate.height(path.steps[i - 2].pose.tip);
                assert!((out - 5.0).abs() < 1e-6, "right out: {out}");
            }
            reached = depth;
        }
        assert!((reached - total).abs() < 1e-9);
        let last = path.steps.last().expect("steps");
        assert_eq!(last.motion, Motion::Reposition);
        assert!((plate.height(last.pose.tip) - 5.0).abs() < 1e-6);
    }

    #[test]
    fn a_drill_that_would_come_back_above_where_it_travels_feeds_on_from_there() {
        let plate = Plate::new(20.0, 0.0);
        let hole = plate.hole(2.0, 1.0, 6.0);
        let (setup, id) = ids();
        let how = Drilling {
            peck: Some(Peck {
                takes: 3.0,
                back: 9.0,
            }),
            ..HOW
        };
        let path = drill(&[hole], &bit(6.0), &plate.stock, &how, setup, id).expect("path");
        for pair in path.steps.windows(2) {
            assert_ne!(pair[0].pose, pair[1].pose, "no move of no length");
            let up = plate.height(pair[1].pose.tip);
            assert!(up <= 5.0 + 1e-6, "{up}");
        }
        // The second bite starts from where the drill travels: nine
        // above the first bite's end is above that.
        let second = path
            .steps
            .iter()
            .enumerate()
            .filter(|(_, s)| s.motion != Motion::Reposition)
            .nth(1)
            .expect("a second bite")
            .0;
        let from = plate.height(path.steps[second - 1].pose.tip);
        assert!((from - 5.0).abs() < 1e-6, "{from}");
    }

    #[test]
    fn the_stock_loses_the_hole_and_its_point_and_what_stands_beside_it_stays() {
        let plate = Plate::new(20.0, 0.0);
        let hole = plate.hole(4.0, -3.0, 6.0);
        let (setup, id) = ids();
        let tool = bit(6.0);
        let point_len = tool.point_len().unwrap();
        for how in [HOW, PECKED] {
            let path = drill(&[hole], &tool, &plate.stock, &how, setup, id).expect("path");
            let after = plate.stock.cut(&Silhouette::of(&tool), &path).expect("cut");
            let probe = |off: f64, down: f64| after.distance_at(plate.at(4.0 + off, -3.0, -down));
            // Open across the full diameter down to the depth.
            for down in [0.5, 4.0, 7.7] {
                for off in [0.0, 1.5, 2.7] {
                    assert!(probe(off, down) > 0.0, "{off} off, {down} down");
                }
                assert!(probe(3.3, down) < 0.0, "the wall stands at {down}");
            }
            // The point's cone under it, and the stock round the cone.
            assert!(probe(0.0, 8.0 + point_len - 0.2) > 0.0);
            assert!(probe(0.0, 8.0 + point_len + 0.2) < 0.0);
            assert!(probe(2.7, 8.0 + 0.5) < 0.0, "beside the cone");
            // Nothing the finished part keeps went, and no move that is
            // not a cut met material.
            let holes = [hole];
            let kept = part(&plate, &holes, 8.0, &tool);
            let found = findings(&kept, &tool, &plate.stock, &path);
            assert!(found.is_empty(), "{found:?}");
        }
    }

    #[test]
    fn a_hole_deeper_than_the_plate_breaks_out_of_the_far_side() {
        let plate = Plate::new(6.0, 0.0);
        let hole = plate.hole(-5.0, 2.0, 4.0);
        let (setup, id) = ids();
        let tool = bit(4.0);
        let how = Drilling { depth: 6.5, ..HOW };
        let path = drill(&[hole], &tool, &plate.stock, &how, setup, id).expect("path");
        let after = plate.stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        for off in [0.0, 1.0, 1.8] {
            for down in [0.2, 3.0, 5.9] {
                let p = plate.at(-5.0 + off, 2.0, -down);
                assert!(after.distance_at(p) > 0.0, "{off} off, {down} down");
            }
        }
        assert!(after.distance_at(plate.at(-5.0 + 2.3, 2.0, -5.9)) < 0.0);
    }

    #[test]
    fn the_drill_starts_from_the_stocks_top_where_that_is_above_the_mouth() {
        let plate = Plate::new(20.0, 1.5);
        let hole = plate.hole(0.0, 0.0, 6.0);
        let (setup, id) = ids();
        let tool = bit(6.0);
        let path = drill(&[hole], &tool, &plate.stock, &PECKED, setup, id).expect("path");
        let first = plate.height(path.steps[0].pose.tip);
        assert!((first - 6.5).abs() < 1e-6, "{first}");
        // The bites are of what stands, from the stock's top.
        let total = 1.5 + 8.0 + tool.point_len().unwrap();
        let bites = (total / 3.0).ceil();
        let down = 1.5 - plate.height(path.steps[1].pose.tip);
        assert!((down - total / bites).abs() < 1e-6, "{down}");
    }

    #[test]
    fn choices_and_holes_that_make_no_sense_are_refused() {
        let plate = Plate::new(20.0, 0.0);
        let hole = plate.hole(0.0, 0.0, 6.0);
        let (setup, id) = ids();
        let plan = |holes: &[Hole], tool: &Tool, how: &Drilling| {
            drill(holes, tool, &plate.stock, how, setup, id)
        };
        let with = |change: fn(&mut Drilling)| {
            let mut how = PECKED;
            change(&mut how);
            plan(&[hole], &bit(6.0), &how).expect_err("refused")
        };
        assert_eq!(with(|h| h.depth = 0.0), OpsError::Depth);
        assert_eq!(with(|h| h.depth = f64::NAN), OpsError::Depth);
        assert_eq!(with(|h| h.feed = -1.0), OpsError::Feed);
        assert_eq!(with(|h| h.lift = 0.0), OpsError::Lift);
        assert_eq!(
            with(|h| h.peck = Some(Peck {
                takes: 0.0,
                back: 0.5
            })),
            OpsError::Peck
        );
        assert_eq!(
            with(|h| h.peck = Some(Peck {
                takes: 3.0,
                back: -1.0
            })),
            OpsError::Back
        );
        assert_eq!(
            plan(&[hole], &Tool::new(Kind::Endmill, 6.0), &HOW),
            Err(OpsError::Tool(Kind::Endmill))
        );
        assert_eq!(
            plan(&[hole], &Tool::new(Kind::Drill, 6.0), &HOW),
            Err(OpsError::NoPoint)
        );
        assert_eq!(
            plan(&[hole], &bit(5.0), &HOW),
            Err(OpsError::Diameter {
                hole: 0,
                dia: 6.0,
                drill: 5.0
            })
        );
        assert_eq!(plan(&[], &bit(6.0), &HOW), Err(OpsError::NoHoles));
        let mut turned = plate.hole(8.0, 0.0, 6.0);
        turned.axis = plate.u;
        assert_eq!(
            plan(&[hole, turned], &bit(6.0), &HOW),
            Err(OpsError::Axes { hole: 1 })
        );
        // A hole off the plate, where nothing stands.
        assert_eq!(
            plan(&[plate.hole(30.0, 0.0, 6.0)], &bit(6.0), &HOW),
            Err(OpsError::NothingStands)
        );
        // Flutes shorter than the hole is deep.
        let mut short = bit(6.0);
        short.flute_len = Some(5.0);
        assert!(matches!(
            plan(&[hole], &short, &HOW),
            Err(OpsError::TooDeep { cuts, .. }) if cuts == 5.0
        ));
    }

    #[test]
    fn a_hole_already_drilled_has_nothing_standing_in_it() {
        let plate = Plate::new(20.0, 0.0);
        let hole = plate.hole(0.0, 0.0, 6.0);
        let (setup, id) = ids();
        let tool = bit(6.0);
        let path = drill(&[hole], &tool, &plate.stock, &HOW, setup, id).expect("path");
        let after = plate.stock.cut(&Silhouette::of(&tool), &path).expect("cut");
        assert_eq!(
            drill(&[hole], &tool, &after, &HOW, setup, id),
            Err(OpsError::NothingStands)
        );
        // A wider drill down the same hole has the rest of it to cut.
        let wider = Hole { dia: 8.0, ..hole };
        assert!(drill(&[wider], &bit(8.0), &after, &HOW, setup, id).is_ok());
    }

    #[test]
    fn the_drill_travels_over_what_stands_between_two_holes() {
        // Two holes drilled into the floor of a slot, with the plate's
        // top standing between them: the way from one to the other is a
        // lift above that top, not above the holes' own.
        let plate = Plate::new(20.0, 0.0);
        let (setup, id) = ids();
        let mill = Silhouette::of(&Tool::new(Kind::Endmill, 8.0));
        let sink = |a: f64| Path {
            setup,
            tool: ToolId(1),
            steps: vec![Step {
                pose: Pose {
                    tip: plate.at(a, 0.0, -4.0),
                    axis: plate.axis,
                },
                motion: Motion::Reposition,
            }],
        };
        let sunk = plate.stock.cut(&mill, &sink(-9.0)).expect("cut");
        let sunk = sunk.cut(&mill, &sink(9.0)).expect("cut");
        let holes = [
            Hole {
                mouth: plate.at(-9.0, 0.0, -4.0),
                axis: plate.axis,
                dia: 3.0,
            },
            Hole {
                mouth: plate.at(9.0, 0.0, -4.0),
                axis: plate.axis,
                dia: 3.0,
            },
        ];
        let tool = bit(3.0);
        let path = drill(&holes, &tool, &sunk, &HOW, setup, id).expect("path");
        for s in path.steps.iter().filter(|s| s.motion == Motion::Reposition) {
            let h = plate.height(s.pose.tip);
            assert!((h - 5.0).abs() < 1e-6, "{h}");
        }
        let deepest = path
            .steps
            .iter()
            .map(|s| plate.height(s.pose.tip))
            .fold(f64::INFINITY, f64::min);
        assert!((deepest + 4.0 + 8.0 + tool.point_len().unwrap()).abs() < 1e-9);
    }
}
