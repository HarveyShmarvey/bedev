//! Whether a place is in sight in the 3D view, and where the eye goes to
//! see one that is not: a place that is pressed is always seen.

use std::sync::Arc;

use bedev_math::{P3, V3};
use bedev_project::Project;
use iced::Size;

use crate::caught::Panicked;
use crate::jobs::{Job, Order, To};
use crate::scene::Matrix;
use crate::views::{Aim, FOV, VIEW_GLIDE};
use crate::{part, Window};

/// How near the edge of the 3D view a place may be and still be in
/// sight, in pixels: what marks it is then whole.
const EDGE: f32 = 14.0;

/// How much round a place is brought into view with it, as a share of the
/// part's reach.
const ROUND: f32 = 0.06;

/// How far off a place its way to the eye is first asked of the finished
/// part, as a share of the part's reach: a place found on a surface may be
/// a little inside it.
const OFF: f32 = 0.02;

/// The least a way to the eye is followed at once, as a share of the
/// part's reach. What is thinner may be seen past.
const STEP: f32 = 0.01;

/// How far the ways the eye may look from are apart, in degrees.
const APART: f32 = 15.0;

/// How far to each side of a way is near it, in radians: a way the eye may
/// look from is free there too, where one so free is found, and what is
/// seen from there is as good as in sight, as what stands at the foot of a
/// wall is from over it.
const ASIDE: f32 = 0.15;

/// How much more than a surface the picture holds when the surface is
/// seen whole, as a multiple of the surface's own reach.
const WHOLE: f32 = 1.25;

/// Where the eye was before it went to see a place, and where it went.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Went {
    from: Aim,
    to: Aim,
}

impl Aim {
    /// The way from what is looked at toward the eye, one long, in the
    /// held frame.
    fn toward(&self) -> [f32; 3] {
        let (c, s) = (self.around.cos(), self.around.sin());
        let (ca, sa) = (self.above.cos(), self.above.sin());
        [ca * s, -ca * c, sa]
    }

    /// Whether a place is in the picture of `size` pixels, `edge` pixels
    /// or more from its edges and no farther than is drawn. The place is
    /// where it is from the part's centre in the held frame, and `hold`
    /// the radius of the ball everything drawn is in, both as shares of
    /// the part's reach.
    pub fn frames(&self, place: [f32; 3], hold: f32, size: Size, edge: f32) -> bool {
        let wide = size.width / size.height;
        let eye = self.eye([0.0; 3], 1.0, hold, wide, part::PLACED);
        let [across, up, deep] = std::array::from_fn(|row| {
            (0..3).map(|k| eye.seen[k][row] * place[k]).sum::<f32>() + eye.seen[3][row]
        });
        let deep = -deep;
        let high = deep * (FOV / 2.0).tan();
        let within = |off: f32, half: f32, pixels: f32| {
            off.abs() <= half * (1.0 - 2.0 * edge / pixels).max(0.0)
        };
        (eye.near..=eye.far).contains(&deep)
            && within(across, high * wide, size.width)
            && within(up, high, size.height)
    }

    /// The eye looking the same way from where both the whole part and a
    /// place are in view.
    pub fn framing(self, place: [f32; 3]) -> Self {
        let far = place.iter().map(|c| c * c).sum::<f32>().sqrt();
        // How far past the ball the part is in the place's own goes.
        let past = far + ROUND - 1.0;
        if !past.is_finite() || past <= 0.0 {
            return self.fitted();
        }
        Self {
            back: 1.0 + past / 2.0,
            pan: place.map(|c| c / far * past / 2.0),
            ..self
        }
        .clamped()
    }

    /// The eye looking down `axis` at a ball, from where the whole ball
    /// is in view and little else. The ball's centre is where it is from
    /// the part's centre and `radius` how large it is, in the held frame,
    /// as shares of the part's reach. Nothing when `axis` has no
    /// direction.
    pub fn onto(axis: [f32; 3], centre: [f32; 3], radius: f32) -> Option<Self> {
        let onto = Self {
            back: radius * WHOLE,
            pan: centre,
            ..Self::along(axis)?
        };
        Some(onto.clamped())
    }

    /// The ways [`ASIDE`] of a way toward the eye: across the picture, up
    /// it, and between.
    fn beside(&self, way: [f32; 3]) -> [[f32; 3]; 8] {
        let (right, up) = self.axes();
        let long = way.iter().map(|c| c * c).sum::<f32>().sqrt() * ASIDE;
        std::array::from_fn(|n| {
            let (sin, cos) = (n as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            std::array::from_fn(|k| way[k] + (right[k] * cos + up[k] * sin) * long)
        })
    }

    /// The nearest way to look, from the way it looks, that `free` says
    /// nothing stands in: one that is free a little to each side too,
    /// where there is one. Nothing where no way is free.
    fn freed(self, free: impl Fn([f32; 3]) -> bool) -> Option<Self> {
        let now = self.toward();
        let near = |aim: &Aim| -> f32 {
            let way = aim.toward();
            (0..3).map(|k| way[k] * now[k]).sum()
        };
        let quarter = (90.0 / APART) as i32;
        let mut ways: Vec<Aim> = (-quarter..=quarter)
            .flat_map(|above| (0..4 * quarter).map(move |around| (above, around)))
            .map(|(above, around)| Aim {
                around: self.around + (around as f32 * APART).to_radians(),
                above: (above as f32 * APART).to_radians(),
                ..self
            })
            .collect();
        ways.sort_by(|a, b| near(b).total_cmp(&near(a)));
        let aside = |aim: &Aim| aim.beside(aim.toward()).into_iter().all(&free);
        let mut first = None;
        for aim in ways {
            if !free(aim.toward()) {
                continue;
            }
            if aside(&aim) {
                return Some(aim);
            }
            first = first.or(Some(aim));
        }
        first
    }
}

/// Whether the finished part stands in the way from a place in a
/// direction, both in the part's frame, before the way is `until` long.
/// The part is in the ball of radius `reach` about `centre`, and
/// `finished` says how far a point is from it, less than nothing inside.
fn hidden(
    (place, way, until): (P3, [f32; 3], f64),
    (centre, reach): ([f32; 3], f32),
    finished: impl Fn(P3) -> f64,
) -> bool {
    let long = way.iter().map(|c| c * c).sum::<f32>().sqrt();
    let [x, y, z] = way.map(|c| f64::from(c / long));
    let way = V3::new(x, y, z);
    let [x, y, z] = centre.map(f64::from);
    let (centre, reach) = (P3::new(x, y, z), f64::from(reach));
    let mut far = f64::from(OFF) * reach;
    while far < until {
        let at = place + way * far;
        // Out of the ball and leaving it, the way comes to no part.
        let from = at - centre;
        if from.length() > reach && from.dot(way) > 0.0 {
            return false;
        }
        let off = finished(at);
        if off < 0.0 {
            return true;
        }
        far += off.max(f64::from(STEP) * reach);
    }
    false
}

/// Looks for the nearest way to look at a place from which the finished
/// part does not hide it.
#[derive(Debug)]
struct Frees {
    project: Arc<Project>,
    /// The ball the part is in: its centre and its radius.
    ball: ([f32; 3], f32),
    /// The turn the part is held with.
    held: Matrix,
    place: P3,
    /// How the eye looks now.
    aim: Aim,
    /// The way from the place to it, and how far it is.
    to_eye: [f32; 3],
    far: f64,
}

impl Frees {
    /// Whether the part leaves the way from the place in a direction of
    /// the held frame free, as far as `until`.
    fn free(&self, way: [f32; 3], until: f64) -> bool {
        let way = std::array::from_fn(|k| (0..3).map(|row| self.held[k][row] * way[row]).sum());
        let finished = |p: P3| self.project.finished(p);
        !hidden((self.place, way, until), self.ball, finished)
    }
}

/// A place, how the eye looked when it was not in sight, and how it is to
/// look to see it.
struct Freed {
    place: P3,
    from: Aim,
    to: Aim,
}

impl Job for Frees {
    const NAME: &'static str = "freed";
    const ORDER: Order = Order::Newest;
    type Made = Freed;

    fn work(self, to: &mut To<'_, Self>) {
        // A place all but in sight is as good as seen, and one no way is
        // free to is inside the part: it is seen through it from anywhere.
        let mut beside = self.aim.beside(self.to_eye).into_iter();
        let freed = match beside.any(|way| self.free(way, self.far)) {
            true => None,
            false => self.aim.freed(|way| self.free(way, f64::INFINITY)),
        };
        to.give(Freed {
            place: self.place,
            from: self.aim,
            to: freed.unwrap_or(self.aim),
        });
    }

    fn take(window: &mut Window, made: Result<Freed, Panicked>) {
        let Ok(freed) = made else { return };
        // The eye may have been moved since, or another place marked.
        if window.looking.marked != Some(freed.place) || window.target_aim() != freed.from {
            return;
        }
        let Some(at) = window.off_centre(freed.place) else {
            return;
        };
        let Some(part) = window.part() else { return };
        let framed = freed
            .from
            .frames(at, part.hold / part.reach, window.looking.sight, EDGE);
        // One in the picture that is hidden from everywhere is left.
        if freed.to != freed.from || !framed {
            window.go(freed.to.framing(at));
        }
    }
}

impl Window {
    /// The turn the shown stage holds the part with.
    fn standing(&self) -> Matrix {
        let stage = self
            .part()
            .and_then(|part| part.stages.get(self.looking.stage));
        stage.map_or(part::PLACED, |stage| stage.held)
    }

    /// Where a point of the part is from its centre, in the frame the
    /// shown stage holds the part in, as a share of the part's reach.
    pub(crate) fn off_centre(&self, point: P3) -> Option<[f32; 3]> {
        let (part, held) = (self.part()?, self.standing());
        let from = [point.x as f32, point.y as f32, point.z as f32];
        let from: [f32; 3] = std::array::from_fn(|a| from[a] - part.centre[a]);
        Some(std::array::from_fn(|row| {
            (0..3).map(|k| held[k][row] * from[k]).sum::<f32>() / part.reach
        }))
    }

    /// Glides the eye to where a place and the part are both seen, when
    /// the place is not in sight from where the eye is or is going: out of
    /// the picture, or behind the finished part. The eye looks the way it
    /// did, or the nearest way to it that the part does not stand in,
    /// which is looked for off this thread. A place in sight leaves the
    /// eye alone.
    pub(crate) fn see(&mut self, place: P3) {
        self.project.jobs.forget::<Frees>();
        let (Some(part), Some(at)) = (self.part(), self.off_centre(place)) else {
            return;
        };
        let aim = self.target_aim();
        let framed = aim.frames(at, part.hold / part.reach, self.looking.sight, EDGE);
        // From the place to the eye itself, for what is nearer the edge of
        // the picture is seen the more aslant.
        let (way, away) = (aim.toward(), aim.away(self.looking.sight));
        let to_eye: [f32; 3] = std::array::from_fn(|k| aim.pan[k] + way[k] * away - at[k]);
        let far = to_eye.iter().map(|c| c * c).sum::<f32>().sqrt() * part.reach;
        let far = f64::from(far);
        let frees = Frees {
            project: part.project.clone(),
            ball: (part.centre, part.reach),
            held: self.standing(),
            place,
            aim,
            to_eye,
            far,
        };
        match (frees.free(to_eye, far), framed) {
            (true, true) => {}
            (true, false) => self.go(aim.framing(at)),
            (false, _) => {
                // The eye stays here until a way is found.
                self.go(aim);
                self.project.jobs.ask(frees);
            }
        }
    }

    /// The ball round what the 3D view draws of the chosen statement, in
    /// the part's frame: its centre and its radius. Nothing where it
    /// draws nothing of it.
    fn drawn_ball(&self) -> Option<(P3, f32)> {
        let part = self.part()?;
        let items = part.drawing.lit.get(self.chosen_drawn()?)?;
        let items = items
            .iter()
            .filter_map(|item| part.drawing.items.get(*item));
        let shapes = items.flat_map(|item| std::iter::once(item.lines).chain(item.faces));
        let shapes = shapes.filter_map(|shape| part.shapes.0.get(shape));
        let mut corners: Option<([f32; 3], [f32; 3])> = None;
        for vertex in shapes.flat_map(|shape| &shape.vertices) {
            let at = [vertex[0], vertex[1], vertex[2]];
            let (low, high) = corners.get_or_insert((at, at));
            for k in 0..3 {
                (low[k], high[k]) = (low[k].min(at[k]), high[k].max(at[k]));
            }
        }
        let (low, high) = corners?;
        let [x, y, z] = std::array::from_fn(|k| f64::from((low[k] + high[k]) / 2.0));
        let across = (0..3).map(|k| (high[k] - low[k]).powi(2)).sum::<f32>();
        Some((P3::new(x, y, z), across.sqrt() / 2.0))
    }

    /// Glides the eye to where the chosen statement is seen whole, as the
    /// 3D view draws it, looking down `axis`, a direction of the part's
    /// frame. No place is marked by it. Returns whether the eye has
    /// somewhere to go: the view draws something of the statement, and
    /// the axis has a direction.
    pub(crate) fn see_whole(&mut self, axis: V3) -> bool {
        self.project.jobs.forget::<Frees>();
        self.looking.marked = None;
        let held = self.standing();
        let axis = [axis.x as f32, axis.y as f32, axis.z as f32];
        let axis = std::array::from_fn(|row| (0..3).map(|k| held[k][row] * axis[k]).sum());
        let ball = self.drawn_ball().and_then(|(centre, radius)| {
            let reach = self.part()?.reach;
            Aim::onto(axis, self.off_centre(centre)?, radius / reach)
        });
        match ball {
            Some(to) => self.go(to),
            None => self.unsee(),
        }
        ball.is_some()
    }

    /// Glides the eye to where a place is seen from, and keeps where it
    /// was before it went to see one.
    pub(crate) fn go(&mut self, to: Aim) {
        let aim = self.target_aim();
        let from = match self.looking.went {
            Some(went) if went.to == aim => went.from,
            _ => aim,
        };
        self.looking.went = Some(Went { from, to });
        if to != aim {
            self.glide_to(to, VIEW_GLIDE);
        }
    }

    /// Glides the eye back to where it was before it went to see a place,
    /// unless it has been moved since.
    pub(crate) fn unsee(&mut self) {
        self.project.jobs.forget::<Frees>();
        if let Some(went) = self
            .looking
            .went
            .take()
            .filter(|went| went.to == self.target_aim())
        {
            self.glide_to(went.from, VIEW_GLIDE);
        }
    }

    /// Whether the eye is where it went to see a place that is marked
    /// still.
    pub(crate) fn seeing(&self) -> bool {
        let there = self
            .looking
            .went
            .is_some_and(|went| went.to == self.target_aim());
        there && self.looking.marked.is_some()
    }
}

#[cfg(test)]
mod tests;
