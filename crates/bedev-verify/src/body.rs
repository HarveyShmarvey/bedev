//! The tool above its flutes: the neck, the shank and the holder, which
//! remove nothing and must meet nothing.
//!
//! Each is a rod on the tool axis, as the tool's silhouette gives it.
//! What a rod sweeps in a step is set against the material that stands
//! at that moment: the stock as it was when the path began, less what
//! the path's cutting has reached by the end of that step.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use bedev_math::{Said, P3};
use bedev_path::Path;
use bedev_stock::{Inside, Stock, Sweep};
use bedev_tool::Silhouette;

use crate::reached::{cells_of, Reached};
use crate::{Target, VerifyError};

/// How many of a step's cells are measured exactly, at least, before the
/// deepest of them is taken.
const EXACT_LOOKS: usize = 8;

/// A part of the tool. What its flutes meet of the stock they cut, so
/// they are judged only against a fixture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BodyPart {
    /// What cuts: from the tip to where the flutes end, and for a rod
    /// that states no flute length as far up as it reaches.
    Flutes,
    /// The relieved neck between the flutes and the shank.
    Neck,
    /// The shank, from the flutes or the neck up to the holder.
    Shank,
    /// The holder, nose and body.
    Holder,
}

impl fmt::Display for BodyPart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            BodyPart::Flutes => "flutes",
            BodyPart::Neck => "neck",
            BodyPart::Shank => "shank",
            BodyPart::Holder => "holder",
        })
    }
}

/// What a part of the tool went into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Touched {
    /// Material that stood at that moment.
    Stock,
    /// The finished part, where the path's own cutting had already
    /// removed it.
    FinishedPart,
    /// A fixture, by its place among those the path was checked
    /// against, from nought.
    Fixture(usize),
}

/// A part of the tool going where it must not.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Touch {
    /// The step of the path, from zero.
    pub step: usize,
    /// Which part of the tool.
    pub part: BodyPart,
    /// What it went into.
    pub into: Touched,
    /// The deepest point found: a cell's centre, or in a fixture the
    /// point of the tool's part deepest in it.
    pub at: P3,
    /// How deep that point is in both: the least of its distances to the
    /// outside of what the tool's part swept and to the outside of what
    /// it went into. In a fixture, how far inside the fixture it is.
    /// Never more than is so.
    pub depth: f64,
}

impl fmt::Display for Touch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let into = match self.into {
            Touched::Stock => "the stock".to_string(),
            Touched::FinishedPart => "the finished part".to_string(),
            Touched::Fixture(at) => format!("fixture {} of its setup", at + 1),
        };
        write!(
            f,
            "step {} takes the tool's {} {:.3} mm into {into} at ({:.3}, {:.3}, {:.3})",
            self.step,
            self.part,
            Said(self.depth),
            Said(self.at.x),
            Said(self.at.y),
            Said(self.at.z)
        )
    }
}

/// A path whose tool has been checked above its flutes.
#[derive(Debug, Clone, PartialEq)]
pub struct BodyChecked {
    /// What was found, in the order of the path's steps. At most one for
    /// a step, a part of the tool and what it went into: the deepest.
    pub touches: Vec<Touch>,
    /// The parts the tool does not state, which could not be judged. A
    /// shank is stated by where the flutes end, and a holder by how far
    /// the tool sticks out of it and how wide its nose is. A neck is
    /// never here: a tool that states none has none.
    pub unjudged: Vec<BodyPart>,
}

impl BodyChecked {
    /// The touches as [`touch_stretches`] gathers them.
    pub fn stretches(&self) -> Vec<TouchStretch> {
        touch_stretches(&self.touches)
    }
}

/// One part of the tool going into one thing on every step from one to
/// another: the touches of those steps said as one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TouchStretch {
    /// The first step of the path, from zero, and the last. Each step
    /// between them touches too.
    pub first: usize,
    pub last: usize,
    /// The deepest touch of them, and the first such where two are as
    /// deep: its step, the part of the tool, what it went into, how
    /// deep and where.
    pub deepest: Touch,
}

impl TouchStretch {
    /// How many touches it stands for: one for each of its steps.
    pub fn count(&self) -> usize {
        self.last - self.first + 1
    }
}

/// Says a stretch of one step as its touch is said, and a longer one by
/// its first and last steps, how many findings it stands for, and the
/// deepest of them.
impl fmt::Display for TouchStretch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.first == self.last {
            return self.deepest.fmt(f);
        }
        let into = match self.deepest.into {
            Touched::Stock => "the stock".to_string(),
            Touched::FinishedPart => "the finished part".to_string(),
            Touched::Fixture(at) => format!("fixture {} of its setup", at + 1),
        };
        f.write_str(&self.said_into(&into))
    }
}

impl TouchStretch {
    /// What a stretch of more than one step says, with what it went
    /// into as `into` words it.
    pub fn said_into(&self, into: &str) -> String {
        let Touch {
            step,
            part,
            depth,
            at,
            ..
        } = self.deepest;
        format!(
            "steps {} to {} each take the tool's {part} into {into}, {} findings, the deepest {depth:.3} mm at step {step} at ({:.3}, {:.3}, {:.3})",
            self.first,
            self.last,
            self.count(),
            Said(at.x),
            Said(at.y),
            Said(at.z), depth = Said(depth)
        )
    }
}

/// Gathers touches into stretches: those of one part of the tool into
/// one thing on steps that follow one another are one stretch. `touches`
/// holds at most one for a step, a part and what it went into, as
/// [`BodyChecked`] does, in any order. The stretches come in the order
/// of their first steps, then of their parts and of what they went
/// into, and together stand for every touch once.
pub fn touch_stretches(touches: &[Touch]) -> Vec<TouchStretch> {
    let mut sorted: Vec<&Touch> = touches.iter().collect();
    sorted.sort_by_key(|touch| (touch.part, touch.into, touch.step));
    let mut found: Vec<TouchStretch> = Vec::new();
    for touch in sorted {
        let follows = |open: &&mut TouchStretch| {
            let of = &open.deepest;
            (of.part, of.into) == (touch.part, touch.into) && open.last + 1 == touch.step
        };
        match found.last_mut().filter(follows) {
            Some(open) => {
                open.last = touch.step;
                if touch.depth > open.deepest.depth {
                    open.deepest = *touch;
                }
            }
            None => found.push(TouchStretch {
                first: touch.step,
                last: touch.step,
                deepest: *touch,
            }),
        }
    }
    found.sort_by_key(|stretch| (stretch.first, stretch.deepest.part, stretch.deepest.into));
    found
}

/// Follows `path` with what `tool` has above its flutes and reports
/// where that went into material, measured against `before`, the stock
/// as it is when the path begins, and into the finished part, `target`.
/// Every step is followed, cut or reposition. Nothing shallower than
/// `tolerance`, in millimetres, is reported.
///
/// The material that stands at a step is what `before` holds less what
/// the cutting part has swept up to the end of that step. The flutes of
/// a step clear the way for what follows them down a plunge, so their
/// sweep counts for the whole step; a place the body meets early in a
/// step that the flutes reach later in the same step is not found.
///
/// The stock's cells say where to look: a touch is a cell whose centre
/// the body's sweep holds and that held material. So a touch that holds
/// no cell centre can pass unseen, and anything that holds a ball of
/// 0.87 cells is seen. Of a step's cells, those the stored distances
/// promise the deepest are measured exactly, eight at least, and the
/// depth given is the deepest of those: never more than is there.
///
/// The finished part is looked for only where `before` held material
/// that the path's cutting had removed by then, which is a gouge of this
/// path. Where an earlier path gouged, the body passes through air and
/// nothing is reported.
///
/// The last part of the tool goes on up without end, as its silhouette
/// has it. A drawn tool's silhouette has no holder, so its holder is
/// never judged.
pub fn check_body(
    target: &dyn Target,
    before: &Stock,
    tool: &Silhouette,
    path: &Path,
    tolerance: f64,
) -> Result<BodyChecked, VerifyError> {
    if !(tolerance.is_finite() && tolerance > 0.0) {
        return Err(VerifyError::Tolerance);
    }
    let (rungs, unjudged) = rungs_of(tool);
    let mut reached = Reached::new(before, tool, path)?;
    let mut swept: Vec<(BodyPart, Vec<Sweep>)> = Vec::with_capacity(rungs.len());
    for rung in &rungs {
        let sweeps = before
            .rod_sweeps(rung.radius, rung.bottom, rung.top, path)
            .map_err(VerifyError::Stock)?;
        swept.push((rung.part, sweeps));
    }

    let band = before.band() as f32;
    // How far inside the finished part a cell's centre is, kept from one
    // step to the next.
    let mut in_part: HashMap<[usize; 3], f64> = HashMap::new();
    let mut found: BTreeMap<(usize, BodyPart, Touched), (f64, P3)> = BTreeMap::new();
    let mut keep = |step: usize, part: BodyPart, into: Touched, depth: f64, at: P3| {
        let entry = found.entry((step, part, into)).or_insert((depth, at));
        if depth > entry.0 {
            *entry = (depth, at);
        }
    };
    for step in 0..path.steps.len() {
        for (part, sweeps) in &swept {
            let sweep = &sweeps[step];
            // Each cell of material the body's sweep holds: its index,
            // its centre, its stored distance and how deep in the sweep.
            let mut cells: Vec<([usize; 3], P3, f32, f64)> = Vec::new();
            before.material_inside(&|p| sweep.distance(p), &mut |inside| match inside {
                Inside::Cell {
                    at,
                    centre,
                    value,
                    solid,
                } => cells.push((at, centre, value, -solid)),
                Inside::Cube { min, cells: side } => {
                    for at in cells_of(min, side) {
                        let centre = before.cell_centre(at[0], at[1], at[2]);
                        cells.push((at, centre, -band, -sweep.distance(centre)));
                    }
                }
            });
            if cells.is_empty() {
                continue;
            }
            reached.through(step + 1);

            // What still stands, with the most its depth can be: the
            // stock was no shallower when the path began.
            let mut standing: Vec<(f64, P3, f32, f64)> = Vec::new();
            for (at, centre, value, inside) in cells {
                if reached.holds(at) {
                    let part_depth = *in_part
                        .entry(at)
                        .or_insert_with(|| -target.distance(centre));
                    let depth = inside.min(part_depth);
                    if depth > tolerance {
                        keep(step, *part, Touched::FinishedPart, depth, centre);
                    }
                    continue;
                }
                let most = if value > -band {
                    inside.min(-f64::from(value))
                } else {
                    inside
                };
                standing.push((most, centre, value, inside));
            }
            standing.sort_by(|a, b| b.0.total_cmp(&a.0));
            let mut deepest = 0.0_f64;
            for (looks, &(most, centre, value, inside)) in standing.iter().enumerate() {
                if most <= deepest.max(tolerance) || (looks >= EXACT_LOOKS && deepest > tolerance) {
                    break;
                }
                // Within the band the stored distance is the stock's own
                // at the centre.
                let mut depth = inside.min(if value > -band {
                    -f64::from(value)
                } else {
                    -before.distance_at(centre)
                });
                for cut in reached.sweeps() {
                    if depth <= tolerance {
                        break;
                    }
                    if cut.near(centre, depth) {
                        depth = depth.min(cut.distance(centre));
                    }
                }
                if depth > tolerance {
                    keep(step, *part, Touched::Stock, depth, centre);
                    deepest = deepest.max(depth);
                }
            }
        }
    }
    let touches = found
        .into_iter()
        .map(|((step, part, into), (depth, at))| Touch {
            step,
            part,
            into,
            at,
            depth,
        })
        .collect();
    Ok(BodyChecked { touches, unjudged })
}

/// A rod of the tool's body: from `bottom` above the tip to `top` above
/// it, or without end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rung {
    pub part: BodyPart,
    pub radius: f64,
    pub bottom: f64,
    pub top: Option<f64>,
}

/// The rods a tool has above its flutes, from the lowest up, and the
/// parts it does not state.
pub(crate) fn rungs_of(tool: &Silhouette) -> (Vec<Rung>, Vec<BodyPart>) {
    let mut rungs = Vec::new();
    let mut unjudged = Vec::new();
    let mut add = |part: BodyPart, radius: f64, bottom: f64, top: Option<f64>| {
        if radius > 0.0 && top.is_none_or(|top| top > bottom) {
            rungs.push(Rung {
                part,
                radius,
                bottom,
                top,
            });
        }
    };
    // The shank and neck, by kind, and the holder over them.
    let holder = match tool {
        Silhouette::Flat { body, .. }
        | Silhouette::Cornered { body, .. }
        | Silhouette::Ball { body, .. }
        | Silhouette::Pointed { body, .. } => {
            let holder = body.as_ref().and_then(|b| b.holder.as_ref());
            // From the holder's nose face up, the holder covers the tool.
            let face = holder.map(|h| h.nose_face);
            let under = |top: f64| face.map_or(top, |face| face.min(top));
            match body.as_ref().and_then(|b| b.shank) {
                Some(s) => {
                    let mut from = s.flute_top;
                    if let Some((neck_top, neck_r)) = s.neck {
                        add(BodyPart::Neck, neck_r, from, Some(under(neck_top)));
                        from = neck_top;
                    }
                    add(BodyPart::Shank, s.shank_r, from, face);
                }
                None => unjudged.push(BodyPart::Shank),
            }
            holder
        }
        // What stands over a ground form, from where it stops cutting up
        // to the holder, is its shank.
        Silhouette::Rounder {
            shank_r,
            cut_top,
            holder,
            ..
        }
        | Silhouette::Chamfer {
            shank_r,
            cut_top,
            holder,
            ..
        } => {
            let face = holder.as_ref().map(|h| h.nose_face);
            add(BodyPart::Shank, *shank_r, *cut_top, face);
            holder.as_ref()
        }
        Silhouette::Profile { shank_r, .. } => {
            match tool.cutting_top() {
                Some(top) => add(BodyPart::Shank, *shank_r, top, None),
                None => unjudged.push(BodyPart::Shank),
            }
            None
        }
    };
    match holder {
        Some(h) => {
            // Each step up to the next one's bottom, and the last without
            // end.
            for (at, (bottom, r)) in h.steps.iter().enumerate() {
                let top = h.steps.get(at + 1).map(|(next, _)| *next);
                add(BodyPart::Holder, *r, *bottom, top);
            }
        }
        None => unjudged.push(BodyPart::Holder),
    }
    (rungs, unjudged)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Bench;
    use bedev_path::Motion;
    use bedev_tool::{Chamfer, Kind, Rounder, Tool};

    #[test]
    fn touches_of_steps_that_follow_one_another_are_one_stretch() {
        let touch = |step: usize, part: BodyPart, into: Touched, depth: f64| Touch {
            step,
            part,
            into,
            at: P3::new(step as f64, 2.0, -3.0),
            depth,
        };
        let jaw = Touched::Fixture(0);
        let stop = Touched::Fixture(1);
        let touches = [
            touch(4, BodyPart::Holder, jaw, 0.5),
            touch(5, BodyPart::Shank, jaw, 0.1),
            touch(5, BodyPart::Holder, jaw, 2.25),
            touch(6, BodyPart::Holder, jaw, 2.25),
            touch(6, BodyPart::Holder, stop, 1.0),
            touch(8, BodyPart::Holder, jaw, 3.0),
            touch(9, BodyPart::Holder, Touched::Stock, 0.2),
            touch(10, BodyPart::Holder, Touched::Stock, 0.1),
        ];
        let checked = BodyChecked {
            touches: touches.to_vec(),
            unjudged: Vec::new(),
        };
        let found = checked.stretches();
        let steps: Vec<(usize, usize, usize)> = found
            .iter()
            .map(|s| (s.first, s.last, s.deepest.step))
            .collect();
        assert_eq!(
            steps,
            [(4, 6, 5), (5, 5, 5), (6, 6, 6), (8, 8, 8), (9, 10, 9)]
        );
        // Every touch is in one stretch, of its part and what it went
        // into, and none is deeper than its stretch's deepest.
        assert_eq!(
            found.iter().map(TouchStretch::count).sum::<usize>(),
            touches.len()
        );
        for touch in &touches {
            let of: Vec<&TouchStretch> = found
                .iter()
                .filter(|s| (s.first..=s.last).contains(&touch.step))
                .filter(|s| (s.deepest.part, s.deepest.into) == (touch.part, touch.into))
                .collect();
            assert_eq!(of.len(), 1, "{touch}");
            assert!(touch.depth <= of[0].deepest.depth);
        }
        // The order they are given in is not asked.
        let mut back = touches.to_vec();
        back.reverse();
        assert_eq!(touch_stretches(&back), found);
        assert_eq!(touch_stretches(&[]), []);
        // One step is said as its touch is, and more by their ends.
        assert_eq!(found[1].to_string(), touches[1].to_string());
        assert_eq!(
            found[0].to_string(),
            "steps 4 to 6 each take the tool's holder into fixture 1 of its setup, 3 findings, the deepest 2.250 mm at step 5 at (5.000, 2.000, -3.000)"
        );
        assert_eq!(
            found[4].to_string(),
            "steps 9 to 10 each take the tool's holder into the stock, 2 findings, the deepest 0.200 mm at step 9 at (9.000, 2.000, -3.000)"
        );
    }

    /// A blank with a slot six wide cut five deep across it, and a pass
    /// beside the slot at the same depth that takes two more.
    fn beside_a_slot() -> (Bench, Stock, Path) {
        let bench = Bench::new(20.0);
        let slot = bench.cuts(&[(-26.0, 0.0, -3.0), (26.0, 0.0, -3.0)]);
        let cut = bench.stock.cut(&bench.rod(6.0), &slot).expect("cut");
        let beside = bench.cuts(&[(26.0, 2.0, -3.0), (-26.0, 2.0, -3.0)]);
        (bench, cut, beside)
    }

    fn check(bench: &Bench, stock: &Stock, tool: &Tool, path: &Path) -> BodyChecked {
        let blank = bench.stock.blank().clone();
        let nothing_kept = move |p: P3| blank.distance(p).max(bench.local(p).2 + 9.0);
        check_body(&nothing_kept, stock, &Silhouette::of(tool), path, 0.01).expect("checked")
    }

    #[test]
    fn a_shank_as_wide_as_the_cutter_is_found_below_the_stock_top() {
        let (bench, cut, beside) = beside_a_slot();
        // Flutes three long, five deep: two of shank against the wall.
        let stubby = Tool {
            flute_len: Some(3.0),
            ..Tool::new(Kind::Endmill, 6.0)
        };
        let found = check(&bench, &cut, &stubby, &beside);
        assert_eq!(found.unjudged, vec![BodyPart::Holder]);
        let [touch] = found.touches[..] else {
            panic!("{:?}", found.touches);
        };
        assert_eq!(
            (touch.step, touch.part, touch.into),
            (1, BodyPart::Shank, Touched::Stock)
        );
        // The wall left above the flutes is two wide and two high, so
        // nothing in it is deeper than one.
        assert!(touch.depth > 0.5 && touch.depth <= 1.0 + 1e-9, "{touch:?}");
        let (_, b, h) = bench.local(touch.at);
        assert!(b > 3.0 && b < 5.0 && h > 0.0 && h < 2.0, "{touch:?}");

        // Flutes as long as the cut is deep keep the shank out of it.
        let long = Tool {
            flute_len: Some(5.0),
            ..Tool::new(Kind::Endmill, 6.0)
        };
        assert_eq!(check(&bench, &cut, &long, &beside).touches, vec![]);
    }

    #[test]
    fn a_neck_that_clears_the_wall_is_not_found_and_one_that_does_not_is() {
        let (bench, cut, beside) = beside_a_slot();
        let necked = |neck_dia: f64| Tool {
            flute_len: Some(3.0),
            neck_dia: Some(neck_dia),
            neck_len: Some(10.0),
            ..Tool::new(Kind::Endmill, 6.0)
        };
        // The wall stands a millimetre inside the cutter's side.
        let found = check(&bench, &cut, &necked(1.6), &beside);
        assert_eq!(found.touches, vec![]);
        assert_eq!(found.unjudged, vec![BodyPart::Holder]);
        let found = check(&bench, &cut, &necked(5.0), &beside);
        let [touch] = found.touches[..] else {
            panic!("{:?}", found.touches);
        };
        assert_eq!((touch.step, touch.part), (1, BodyPart::Neck));
        assert!(
            touch.depth > 0.25 && touch.depth <= 0.75 + 1e-9,
            "{touch:?}"
        );
    }

    #[test]
    fn a_holder_that_comes_down_on_the_stock_beside_a_pocket_is_found() {
        let bench = Bench::new(20.0);
        let held = Tool {
            stickout: Some(13.0),
            holder_nose_dia: Some(20.0),
            ..Tool::new(Kind::Endmill, 6.0)
        };
        // The nose face a millimetre over the blank's top, and then a
        // millimetre under it.
        let over = bench.cuts(&[(-34.0, 0.0, -10.0), (34.0, 0.0, -10.0)]);
        let found = check(&bench, &bench.stock, &held, &over);
        assert_eq!(found.touches, vec![]);
        assert_eq!(found.unjudged, vec![BodyPart::Shank]);
        let mut under = bench.cuts(&[(-34.0, 0.0, -12.0), (34.0, 0.0, -12.0)]);
        for reposition in [false, true] {
            if reposition {
                under.steps[1].motion = Motion::Reposition;
            }
            let found = check(&bench, &bench.stock, &held, &under);
            let [touch] = found.touches[..] else {
                panic!("{:?}", found.touches);
            };
            assert_eq!(
                (touch.step, touch.part, touch.into),
                (1, BodyPart::Holder, Touched::Stock)
            );
            assert!(touch.depth > 0.05 && touch.depth <= 0.5 + 1e-9, "{touch:?}");
            let (_, b, h) = bench.local(touch.at);
            assert!(b.abs() > 3.0 && b.abs() < 10.0 && h > 1.0 && h < 2.0);
        }
    }

    #[test]
    fn a_tool_that_states_no_shank_and_no_holder_is_not_judged() {
        let (bench, cut, beside) = beside_a_slot();
        let bare = Tool::new(Kind::Endmill, 6.0);
        let found = check(&bench, &cut, &bare, &beside);
        assert_eq!(found.touches, vec![]);
        assert_eq!(found.unjudged, vec![BodyPart::Shank, BodyPart::Holder]);
        let blank = |p: P3| bench.stock.blank().distance(p);
        assert_eq!(
            check_body(&blank, &cut, &Silhouette::of(&bare), &beside, 0.0).err(),
            Some(VerifyError::Tolerance)
        );
    }

    /// A 90° chamfer mill 12 across whose flank runs out 5.75 above its
    /// tip, and a corner rounder 6 across whose arc runs out 2 above it,
    /// each with a shank as wide as its body.
    fn ground_tools() -> [Tool; 2] {
        let chamfer_mill = Tool {
            chamfer: Some(Chamfer {
                angle: 90.0,
                angle_error: 0.0,
                gauge_dia: 8.0,
                gauge_z: 3.75,
                tip_dia: 0.5,
                measured: false,
            }),
            shank_dia: Some(12.0),
            ..Tool::new(Kind::ChamferMill, 12.0)
        };
        let rounder = Tool {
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
            shank_dia: Some(6.0),
            ..Tool::new(Kind::CornerRounder, 6.0)
        };
        [chamfer_mill, rounder]
    }

    /// A blank with a slot fourteen wide cut through it, and a pass along
    /// the slot whose tip is `tip` along the axis, under the blank.
    fn in_a_slot(tip: f64) -> (Bench, Stock, Path) {
        let bench = Bench::new(20.0);
        let slot = bench.cuts(&[(-34.0, 0.0, -12.0), (34.0, 0.0, -12.0)]);
        let cut = bench.stock.cut(&bench.rod(14.0), &slot).expect("cut");
        let along = bench.cuts(&[(-34.0, 0.0, tip), (34.0, 0.0, tip)]);
        (bench, cut, along)
    }

    #[test]
    fn a_ground_tools_holder_that_comes_down_on_the_stock_beside_a_slot_is_found() {
        for tool in ground_tools() {
            let held = Tool {
                stickout: Some(20.0),
                holder_nose_dia: Some(30.0),
                ..tool
            };
            assert_eq!(held.check(), Ok(()));
            // The shank stays in the slot. The nose face a millimetre over
            // the blank's top clears it.
            let (bench, cut, over) = in_a_slot(-17.0);
            let found = check(&bench, &cut, &held, &over);
            assert_eq!(found.touches, vec![], "{held:?}");
            assert_eq!(found.unjudged, vec![]);
            // A millimetre under the top, it goes into what stands beside
            // the slot.
            let (bench, cut, under) = in_a_slot(-19.0);
            let found = check(&bench, &cut, &held, &under);
            let [touch] = found.touches[..] else {
                panic!("{held:?}: {:?}", found.touches);
            };
            assert_eq!(
                (touch.step, touch.part, touch.into),
                (1, BodyPart::Holder, Touched::Stock)
            );
            assert!(touch.depth > 0.05 && touch.depth <= 0.5 + 1e-9, "{touch:?}");
            let (_, b, h) = bench.local(touch.at);
            assert!(b.abs() > 7.0 && b.abs() < 15.0 && h > 1.0 && h < 2.0);
        }
    }

    #[test]
    fn a_ground_tools_shank_that_comes_out_of_the_slot_is_found() {
        for tool in ground_tools() {
            // A shank wider than the slot, under a holder that clears.
            let held = Tool {
                shank_dia: Some(16.0),
                stickout: Some(20.0),
                holder_nose_dia: Some(30.0),
                ..tool
            };
            let (bench, cut, along) = in_a_slot(-17.0);
            let found = check(&bench, &cut, &held, &along);
            assert!(!found.touches.is_empty(), "{held:?}");
            assert!(found
                .touches
                .iter()
                .all(|t| t.part == BodyPart::Shank && t.into == Touched::Stock));
        }
    }

    #[test]
    fn a_ground_tool_that_states_no_holder_leaves_it_unjudged() {
        for tool in ground_tools() {
            let (bench, cut, along) = in_a_slot(-19.0);
            let found = check(&bench, &cut, &tool, &along);
            assert_eq!(found.touches, vec![]);
            assert_eq!(found.unjudged, vec![BodyPart::Holder]);
            // A stickout alone is no holder.
            let out = Tool {
                stickout: Some(20.0),
                ..tool
            };
            assert_eq!(
                check(&bench, &cut, &out, &along).unjudged,
                vec![BodyPart::Holder]
            );
        }
    }

    #[test]
    fn a_holder_in_the_place_of_a_gouge_is_in_the_finished_part() {
        let bench = Bench::new(20.0);
        let held = Tool {
            stickout: Some(13.0),
            holder_nose_dia: Some(8.0),
            ..Tool::new(Kind::Endmill, 6.0)
        };
        // The part keeps the whole blank, the slot gouges it, and the
        // holder's nose follows a millimetre under the top: half of it
        // in the slot's own width, the rest in what stands beside.
        let blank = bench.stock.blank().clone();
        let part = move |p: P3| blank.distance(p);
        let slot = bench.cuts(&[(-34.0, 0.0, -12.0), (34.0, 0.0, -12.0)]);
        let found = check_body(&part, &bench.stock, &Silhouette::of(&held), &slot, 0.01)
            .expect("checked")
            .touches;
        let into: Vec<Touched> = found.iter().map(|t| t.into).collect();
        assert_eq!(into, vec![Touched::Stock, Touched::FinishedPart]);
        assert!(found
            .iter()
            .all(|t| t.step == 1 && t.part == BodyPart::Holder));
    }

    #[test]
    fn the_parts_of_a_tool_stand_one_on_another() {
        let tool = Tool {
            flute_len: Some(10.0),
            neck_dia: Some(5.0),
            neck_len: Some(8.0),
            shank_dia: Some(8.0),
            stickout: Some(30.0),
            holder_nose_dia: Some(20.0),
            holder_nose_len: Some(15.0),
            holder_body_dia: Some(40.0),
            ..Tool::new(Kind::Ballmill, 6.0)
        };
        let (rungs, unjudged) = rungs_of(&Silhouette::of(&tool));
        assert_eq!(unjudged, vec![]);
        let rung = |part, radius, bottom, top| Rung {
            part,
            radius,
            bottom,
            top,
        };
        assert_eq!(
            rungs,
            vec![
                rung(BodyPart::Neck, 2.5, 10.0, Some(18.0)),
                rung(BodyPart::Shank, 4.0, 18.0, Some(30.0)),
                rung(BodyPart::Holder, 10.0, 30.0, Some(45.0)),
                rung(BodyPart::Holder, 20.0, 45.0, None),
            ]
        );
        // A drawn tool has a shank over its outline and no holder.
        let drawn = Silhouette::Profile {
            pts: vec![
                bedev_tool::Pt { r: 2.0, h: 0.0 },
                bedev_tool::Pt { r: 2.0, h: 6.0 },
            ],
            shank_r: 3.0,
        };
        let (rungs, unjudged) = rungs_of(&drawn);
        assert_eq!(rungs, vec![rung(BodyPart::Shank, 3.0, 6.0, None)]);
        assert_eq!(unjudged, vec![BodyPart::Holder]);
        // A ground tool's shank stands from where its form stops cutting
        // up to the holder's nose face.
        let [chamfer_mill, _] = ground_tools();
        let held = Tool {
            stickout: Some(20.0),
            holder_nose_dia: Some(30.0),
            holder_nose_len: Some(15.0),
            holder_body_dia: Some(50.0),
            ..chamfer_mill
        };
        let (rungs, unjudged) = rungs_of(&Silhouette::of(&held));
        assert_eq!(unjudged, vec![]);
        assert_eq!(
            rungs,
            vec![
                rung(BodyPart::Shank, 6.0, 5.75, Some(20.0)),
                rung(BodyPart::Holder, 15.0, 20.0, Some(35.0)),
                rung(BodyPart::Holder, 25.0, 35.0, None),
            ]
        );
    }
}
