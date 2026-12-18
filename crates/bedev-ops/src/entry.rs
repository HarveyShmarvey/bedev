//! How a tool comes down to the height it cuts a loop at.
//!
//! A flat-ended tool cuts with its side. Brought straight down into
//! material it must cut with its end, which most cannot. So a path that
//! clears a pocket states its entry: the way the tool comes down where
//! material stands under it. Where nothing stands under any of the tool's
//! end it comes straight down whatever the entry, because there the entry
//! has nothing to say.

use bedev_math::Portable;
use bedev_path::Contact;
use bedev_stock::Stock;

use crate::open::Opened;
use crate::outline::{grid, off_edge};
use crate::{positive, Framed, OpsError, Steps, EPS};

/// How a tool comes down into material. None is a default: a run states
/// one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Entry {
    /// Straight down the tool axis onto the loop's start.
    Plunge,
    /// Down along the loop it is about to cut, in whole laps, no steeper
    /// than `angle`, in degrees from the surface's plane. The loop is
    /// then cut at its height, so no slope is left. A loop shorter round
    /// than the tool is wide is cut after one that is not, and reached
    /// from it.
    Ramp { angle: f64 },
    /// Down a circle of `diameter`, in millimetres, at the loop's start
    /// or as near it as the circle fits, in whole laps, no steeper than
    /// `angle`, in degrees from the surface's plane. The circle is
    /// written as chords within the run's chord tolerance.
    Helix { angle: f64, diameter: f64 },
}

/// How far inside material a point may read and still be at its surface.
/// A tool whose side stands on a wall touches it and is not in it.
const TOUCH: f64 = 1e-6;

impl Entry {
    /// Whether the entry's own numbers are ones a tool can come down by.
    /// A helix is written as chords, so it needs the chord tolerance.
    pub(crate) fn check(&self, chord: Option<f64>) -> Result<(), OpsError> {
        let slopes = |angle: f64| positive(angle) && angle < 90.0;
        match *self {
            Entry::Plunge => Ok(()),
            Entry::Ramp { angle } if slopes(angle) => Ok(()),
            Entry::Helix { angle, diameter } if slopes(angle) => {
                if !positive(diameter) {
                    return Err(OpsError::Helix);
                }
                chord.map(|_| ()).ok_or(OpsError::Chord)
            }
            Entry::Ramp { .. } | Entry::Helix { .. } => Err(OpsError::Ramp),
        }
    }
}

/// Whether material stands anywhere in the line from one height to a
/// lower one over a point of a surface, deeper inside it than `touch`.
///
/// The line is gone down by the stock's exact distance at each stop, and
/// by a quarter of a cell where that is less, so nothing a quarter of a
/// cell thick is passed over, and the lower end is always read.
pub(crate) fn stands_between(
    on: &dyn Framed,
    stock: &Stock,
    uv: [f64; 2],
    from: f64,
    to: f64,
    touch: f64,
) -> bool {
    let least = 0.25 * stock.cell();
    let mut h = from;
    while h > to {
        let d = stock.distance_at(on.at(uv, h));
        if d < -touch {
            return true;
        }
        h -= d.max(least);
    }
    stock.distance_at(on.at(uv, to)) < -touch
}

/// Whether a tool of radius `r` that comes straight down over a point,
/// from one height to a lower one, comes down in air: no material stands
/// in the way of any of its end.
///
/// The end is judged at points no farther apart than the stock's cell,
/// over the whole disc and not its centre alone, each down the whole
/// descent by the stock's exact distance. Material that only touches the
/// tool's side is not in its way.
pub(crate) fn in_air(
    on: &dyn Framed,
    stock: &Stock,
    r: f64,
    at: [f64; 2],
    from: f64,
    to: f64,
) -> bool {
    grid([at[0] - r, at[1] - r], [at[0] + r, at[1] + r], stock.cell())
        .filter(|uv| (uv[0] - at[0]).phypot(uv[1] - at[1]) <= r)
        .all(|uv| !stands_between(on, stock, uv, from, to, TOUCH))
}

/// How far a point is from the nearest point of any of these outlines.
fn apart(walls: &[&[[f64; 2]]], p: [f64; 2]) -> f64 {
    walls
        .iter()
        .flat_map(|wall| (0..wall.len()).map(move |i| (wall[i], wall[(i + 1) % wall.len()])))
        .map(|(a, b)| off_edge(p, a, b))
        .fold(f64::INFINITY, f64::min)
}

/// Whether the straight way between two points, neither of them nearer
/// than `by` to any of these outlines, comes nowhere nearer than `by` to
/// one.
pub(crate) fn clear_between(walls: &[&[[f64; 2]]], a: [f64; 2], b: [f64; 2], by: f64) -> bool {
    let cross = |o: [f64; 2], p: [f64; 2], q: [f64; 2]| {
        (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0])
    };
    walls.iter().all(|wall| {
        (0..wall.len()).all(|i| {
            let (c, d) = (wall[i], wall[(i + 1) % wall.len()]);
            let crosses = (cross(a, b, c) > 0.0) != (cross(a, b, d) > 0.0)
                && (cross(c, d, a) > 0.0) != (cross(c, d, b) > 0.0);
            let nearest = off_edge(a, c, d)
                .min(off_edge(b, c, d))
                .min(off_edge(c, a, b))
                .min(off_edge(d, a, b));
            !crosses && nearest >= by - EPS
        })
    })
}

fn length(a: [f64; 2], b: [f64; 2]) -> f64 {
    (b[0] - a[0]).phypot(b[1] - a[1])
}

/// How many whole laps of a way `round` long take a tool down `drop` no
/// steeper than `angle`, in degrees.
fn laps(drop: f64, round: f64, angle: f64) -> f64 {
    (drop / (round * angle.to_radians().ptan()) - EPS)
        .ceil()
        .max(1.0)
}

/// Everything that decides how the tool reaches each loop of a pocket.
pub(crate) struct Descent<'a> {
    pub on: &'a dyn Framed,
    /// The stock as it is when the path starts.
    pub stock: &'a Stock,
    pub entry: Entry,
    /// The outlines the tool's centre stays `first` from.
    pub walls: Vec<&'a [[f64; 2]]>,
    pub first: f64,
    /// The tool's radius.
    pub r: f64,
    pub chord: Option<f64>,
    /// The height the tool travels at.
    pub travel: f64,
    pub feed: f64,
    pub plunge: f64,
    /// The floor's open edges, if it has any.
    pub open: Option<&'a Opened>,
}

impl Descent<'_> {
    /// Whether every loop is come down onto and lifted from on its own,
    /// with nothing read from the stock: a plunge into a floor walled all
    /// round.
    pub(crate) fn each_alone(&self) -> bool {
        self.entry == Entry::Plunge && self.open.is_none()
    }

    /// Brings the tool to the start of a loop at the height the loop is
    /// cut at, or says that it cannot yet. `before` holds the starts of
    /// the loops already cut at this height, in their order, and the tool
    /// stands on the last of them at that height; with none it is
    /// wherever the level before left it, lifted. `top` is the height
    /// this level cuts down from.
    ///
    /// The first of these that can be done is:
    ///
    /// 1. The tool stays down and feeds straight across from the loop it
    ///    has just cut, where that way keeps clear of the walls.
    /// 2. It comes straight down onto the start, where that is in air.
    /// 3. It comes straight down onto the start of an earlier loop of
    ///    this level, which that loop cut clear, and feeds across from
    ///    there.
    /// 4. It comes straight down in air beyond an open edge and feeds in
    ///    across the edge.
    /// 5. It comes down by the stated entry.
    ///
    /// A loop shorter round than the tool is wide is no way down for a
    /// ramp. When only a ramp would bring the tool to such a loop,
    /// nothing is done and `false` is given: the loop waits until a
    /// later one has been cut, and is reached from that.
    pub(crate) fn arrive(
        &self,
        path: &mut Steps,
        before: &[[f64; 2]],
        ring: &[[f64; 2]],
        top: f64,
        height: f64,
    ) -> Result<bool, OpsError> {
        let start = ring[0];
        if self.each_alone() {
            path.go(start, self.travel);
            path.cut(start, height, Contact::Face, self.plunge);
            return Ok(true);
        }
        let clear = |from: [f64; 2]| clear_between(&self.walls, from, start, self.first);
        if before.last().is_some_and(|&last| clear(last)) {
            path.cut(start, height, Contact::Face, self.feed);
            return Ok(true);
        }
        let air = |at: [f64; 2]| in_air(self.on, self.stock, self.r, at, self.travel, height);
        // Where the tool comes straight down, if not by the entry.
        let down = if air(start) {
            Some(start)
        } else {
            let cut_clear = before.iter().rev().copied().find(|&from| clear(from));
            let from_air = || {
                let open = self.open?;
                open.over_open(self.first, start)
                    .into_iter()
                    .find(|&at| air(at))
            };
            cut_clear.or_else(from_air)
        };
        if down.is_none() && matches!(self.entry, Entry::Ramp { .. }) && self.too_short(ring) {
            return Ok(false);
        }
        if let Some(&last) = before.last() {
            path.go(last, self.travel);
        }
        if let Some(from) = down {
            path.go(from, self.travel);
            path.cut(from, height, Contact::Face, self.plunge);
            if from != start {
                path.cut(start, height, Contact::Face, self.feed);
            }
            return Ok(true);
        }
        match self.entry {
            Entry::Plunge => {
                path.go(start, self.travel);
                path.cut(start, height, Contact::Face, self.plunge);
            }
            Entry::Ramp { angle } => self.ramp(path, ring, top, height, angle),
            Entry::Helix { angle, diameter } => {
                self.helix(path, ring, top, height, angle, 0.5 * diameter)?
            }
        }
        Ok(true)
    }

    /// Whether a loop is shorter round than the tool is wide: no way
    /// down for a ramp, which would turn the tool on the spot.
    fn too_short(&self, ring: &[[f64; 2]]) -> bool {
        let n = ring.len();
        let round: f64 = (0..n).map(|i| length(ring[i], ring[(i + 1) % n])).sum();
        round < 2.0 * self.r
    }

    /// Straight down onto the loop's start as far as the level's top,
    /// then down along the loop to its height in whole laps, each move as
    /// steep as every other and none steeper than the angle.
    fn ramp(&self, path: &mut Steps, ring: &[[f64; 2]], top: f64, height: f64, angle: f64) {
        let n = ring.len();
        let round: f64 = (0..n).map(|i| length(ring[i], ring[(i + 1) % n])).sum();
        path.go(ring[0], self.travel);
        path.cut(ring[0], top, Contact::Face, self.plunge);
        let drop = top - height;
        if drop <= EPS {
            return;
        }
        let laps = laps(drop, round, angle) as usize;
        let whole = laps as f64 * round;
        let mut gone = 0.0;
        for lap in 0..laps {
            for i in 1..=n {
                gone += length(ring[i - 1], ring[i % n]);
                let at = if lap + 1 == laps && i == n {
                    height
                } else {
                    top - drop * gone / whole
                };
                path.cut(ring[i % n], at, Contact::Face, self.plunge);
            }
        }
    }

    /// Straight down onto a circle as far as the level's top, down the
    /// circle to the loop's height in whole laps, and across to the
    /// loop's start.
    ///
    /// The circle is centred on the loop's start where it fits there:
    /// where that brings the tool no nearer the walls than the loops
    /// along them run. Otherwise it is centred as near the start as it
    /// fits, on the line midway between the two moves that meet at the
    /// start, away from the walls. Refused where it fits nowhere on
    /// that line, or the straight way from it to the start is not clear
    /// of the walls.
    ///
    /// The circle is written as chords between points on it, as many as
    /// keep each within the chord tolerance of its arc and never fewer
    /// than three. It begins behind its centre, on the line of the loop's
    /// first move, and turns the way the loop does.
    fn helix(
        &self,
        path: &mut Steps,
        ring: &[[f64; 2]],
        top: f64,
        height: f64,
        angle: f64,
        radius: f64,
    ) -> Result<(), OpsError> {
        let n = ring.len();
        let area: f64 = (0..n)
            .map(|i| ring[i][0] * ring[(i + 1) % n][1] - ring[(i + 1) % n][0] * ring[i][1])
            .sum();
        let centre = self.helix_centre(ring, area.signum(), radius)?;
        let chord = self.chord.ok_or(OpsError::Chord)?;
        // Half the angle a chord may span and stay within the tolerance.
        let half = (1.0 - chord / radius).max(-1.0).pacos();
        let chords = (std::f64::consts::PI / half - EPS).ceil().max(3.0) as usize;
        let ahead = length(ring[0], ring[1]);
        let back = [
            (ring[0][0] - ring[1][0]) / ahead,
            (ring[0][1] - ring[1][1]) / ahead,
        ];
        let turn = area.signum() * std::f64::consts::TAU / chords as f64;
        let point = |k: usize| {
            let (s, c) = ((k % chords) as f64 * turn).psin_cos();
            [
                centre[0] + radius * (back[0] * c - back[1] * s),
                centre[1] + radius * (back[0] * s + back[1] * c),
            ]
        };
        if !clear_between(&self.walls, point(0), ring[0], self.first) {
            return Err(OpsError::NoHelix);
        }
        path.go(point(0), self.travel);
        path.cut(point(0), top, Contact::Face, self.plunge);
        let drop = top - height;
        if drop > EPS {
            let round = chords as f64 * length(point(0), point(1));
            let moves = laps(drop, round, angle) as usize * chords;
            for k in 1..=moves {
                let at = if k == moves {
                    height
                } else {
                    top - drop * k as f64 / moves as f64
                };
                path.cut(point(k), at, Contact::Face, self.plunge);
            }
        }
        path.cut(ring[0], height, Contact::Face, self.feed);
        Ok(())
    }

    /// Where a circle of this radius is centred to bring the tool down
    /// to a loop: the loop's start, or the nearest place to it, on the
    /// line midway between its two moves there and away from the walls, at which
    /// the circle keeps the tool as far from the walls as the loops along
    /// them run. `way` is positive for a loop that runs counter-clockwise.
    fn helix_centre(&self, ring: &[[f64; 2]], way: f64, radius: f64) -> Result<[f64; 2], OpsError> {
        let n = ring.len();
        // The unit direction square to a move, into the loop.
        let square = |a: [f64; 2], b: [f64; 2]| {
            let len = length(a, b);
            [-(b[1] - a[1]) / len * way, (b[0] - a[0]) / len * way]
        };
        let (arrives, leaves) = (square(ring[n - 1], ring[0]), square(ring[0], ring[1]));
        let mid = [arrives[0] + leaves[0], arrives[1] + leaves[1]];
        let len = length([0.0, 0.0], mid);
        let into = if len > EPS {
            [mid[0] / len, mid[1] / len]
        } else {
            leaves
        };
        let stride = 0.25 * self.r;
        // A loop that goes round an island has the island inside it, and
        // the room is the other way.
        let off = |t: f64| {
            apart(
                &self.walls,
                [ring[0][0] + into[0] * t, ring[0][1] + into[1] * t],
            )
        };
        let into = if off(stride) >= off(-stride) {
            into
        } else {
            [-into[0], -into[1]]
        };
        let at = |t: f64| [ring[0][0] + into[0] * t, ring[0][1] + into[1] * t];
        // How much room the circle has to spare at a place.
        let spare = |t: f64| apart(&self.walls, at(t)) - self.first - radius;
        if spare(0.0) >= -EPS {
            return Ok(ring[0]);
        }
        // The first place between one with too little room and one with
        // enough, when the room only grows from the one to the other.
        let first = |mut short: f64, mut enough: f64| {
            while enough - short > 1e-10 {
                let middle = 0.5 * (short + enough);
                if spare(middle) >= -EPS {
                    enough = middle;
                } else {
                    short = middle;
                }
            }
            at(enough)
        };
        // Along the line the room grows until the far walls are nearer
        // than the near ones, and is gone through a stride at a time.
        let (mut before, mut short, mut most) = (0.0, 0.0, spare(0.0));
        loop {
            let next = short + stride;
            let room = spare(next);
            if room >= -EPS {
                return Ok(first(short, next));
            }
            if room > most {
                (before, short, most) = (short, next, room);
                continue;
            }
            // The room is at its most somewhere in the last two strides.
            let (mut lo, mut hi) = (before, next);
            while hi - lo > 1e-10 {
                let third = (hi - lo) / 3.0;
                if spare(lo + third) < spare(hi - third) {
                    lo += third;
                } else {
                    hi -= third;
                }
            }
            let peak = 0.5 * (lo + hi);
            if spare(peak) < -EPS {
                return Err(OpsError::NoHelix);
            }
            return Ok(first(if peak >= short { short } else { before }, peak));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outline::depth_inside;
    use crate::tests::{
        dumbbell, endmill, findings, l_shape, leaning, round_blank, steep_in_material, HOW,
    };
    use crate::{pocket_entered, pocket_round, Cutting, Direction};
    use bedev_math::P3;
    use bedev_path::{Motion, Path, SetupId, ToolId};
    use bedev_surface::Region;
    use bedev_tool::Silhouette;

    const CHORD: f64 = 0.01;
    const RAMP: Entry = Entry::Ramp { angle: 3.0 };
    const HELIX: Entry = Entry::Helix {
        angle: 3.0,
        diameter: 3.0,
    };

    /// A floor on a leaning frame under `over` of a round blank.
    fn floor(outline: Vec<[f64; 2]>, over: f64) -> (Region, Stock) {
        let (origin, u, v) = leaning();
        let flat = Region::new(origin, u, v, outline).expect("flat");
        let stock = round_blank(&flat, 30.0, 8.0, over);
        (flat, stock)
    }

    /// A 24 by 16 floor.
    fn oblong() -> Vec<[f64; 2]> {
        vec![[-12.0, -8.0], [12.0, -8.0], [12.0, 8.0], [-12.0, 8.0]]
    }

    fn plan(
        flat: &Region,
        stock: &Stock,
        how: &Cutting,
        chord: Option<f64>,
        entry: Entry,
    ) -> Result<Path, OpsError> {
        pocket_entered(
            flat,
            &endmill(6.0),
            stock,
            how,
            Direction::Climb,
            chord,
            entry,
            SetupId(0),
            ToolId(1),
        )
    }

    /// The finished part of a floor in a blank: the blank less
    /// everything over the floor.
    fn part<'a>(flat: &'a Region, stock: &Stock) -> impl Fn(P3) -> f64 + 'a {
        let blank = stock.blank().clone();
        move |p: P3| blank.distance(p).max(-flat.distance_above(p))
    }

    /// How steep each cut of a path that goes down is, as the tangent of
    /// its angle from the floor's plane. A cut straight down is as steep
    /// as can be.
    fn slopes(flat: &Region, path: &Path) -> Vec<f64> {
        let at: Vec<([f64; 2], f64)> = path.steps.iter().map(|s| flat.locate(s.pose.tip)).collect();
        (1..at.len())
            .filter(|&i| path.steps[i].motion != Motion::Reposition)
            .filter(|&i| at[i - 1].1 - at[i].1 > 1e-9)
            .map(|i| {
                let across = length(at[i - 1].0, at[i].0);
                if across < 1e-9 {
                    f64::INFINITY
                } else {
                    (at[i - 1].1 - at[i].1) / across
                }
            })
            .collect()
    }

    /// Whether two places are one.
    fn same(a: [f64; 2], b: [f64; 2]) -> bool {
        length(a, b) < 1e-9
    }

    /// Whether everything a tool of 6 can reach over a floor stands at
    /// the floor's plane, once a path is cut.
    fn cleared(flat: &Region, stock: &Stock, path: &Path, chord: Option<f64>) -> usize {
        use crate::outline::{bounds, offset};
        use bedev_surface::ToolSide;
        let after = stock
            .cut(&Silhouette::of(&endmill(6.0)), path)
            .expect("cut");
        let may = offset(flat.outline(), 3.0, ToolSide::Inside, chord).expect("loops");
        let (lo, hi) = bounds(flat.outline());
        let mut reached = 0;
        for uv in grid(lo, hi, 0.25) {
            let away = may
                .iter()
                .map(|ring| (-depth_inside(ring, uv)).max(0.0))
                .fold(f64::INFINITY, f64::min);
            if away <= 3.0 - 0.05 {
                let top = after.top_above(flat.at(uv, -3.0), flat.axis());
                assert!((top - 3.0).abs() < 1e-6, "{uv:?} stands {top}");
                reached += 1;
            }
        }
        reached
    }

    #[test]
    fn with_a_plunge_into_a_floor_walled_all_round_the_path_is_step_for_step_what_it_was() {
        let shapes = [(oblong(), None), (l_shape(), Some(CHORD))];
        for (outline, chord) in shapes {
            let (flat, stock) = floor(outline, 9.0);
            let how = Cutting {
                stepdown: 4.0,
                ..HOW
            };
            let was = pocket_round(
                &flat,
                &endmill(6.0),
                &stock,
                &how,
                Direction::Climb,
                chord,
                SetupId(0),
                ToolId(1),
            );
            assert_eq!(plan(&flat, &stock, &how, chord, Entry::Plunge), was);
            // Onto every loop straight down, and straight up after it.
            let path = was.expect("path");
            assert!(slopes(&flat, &path).iter().all(|s| s.is_infinite()));
        }
    }

    /// Plans a floor of each shape by a ramp and by a helix no steeper
    /// than `angle`, at one level and at several, and holds each path to
    /// what an entry promises.
    fn never_steeper_in_material(shapes: Vec<Vec<[f64; 2]>>, angle: f64, chord: f64) {
        for (shape, outline) in shapes.into_iter().enumerate() {
            let (flat, stock) = floor(outline, 9.0);
            let helix = Entry::Helix {
                angle,
                diameter: 3.0,
            };
            for entry in [Entry::Ramp { angle }, helix] {
                let needs = !flat.is_convex() || entry == helix;
                let chord = needs.then_some(chord);
                for stepdown in [10.0, 4.0] {
                    let how = Cutting { stepdown, ..HOW };
                    let path = plan(&flat, &stock, &how, chord, entry).expect("path");
                    let part = part(&flat, &stock);
                    let tool = endmill(6.0);
                    // No cut steeper than the angle meets material, as
                    // the stock is when that cut begins.
                    assert_eq!(
                        steep_in_material(&part, &tool, &stock, &path, angle, flat.axis()),
                        vec![],
                        "shape {shape}, {entry:?}, stepdown {stepdown}"
                    );
                    assert_eq!(findings(&part, &tool, &stock, &path), vec![]);
                    // It does go down a slope.
                    let slopes = slopes(&flat, &path);
                    let most = angle.to_radians().ptan() * (1.0 + 1e-9);
                    assert!(slopes.iter().any(|&s| s <= most), "{slopes:?}");
                    // Nothing the tool can reach is left standing, and
                    // no slope with it.
                    let chord = chord.filter(|_| !flat.is_convex());
                    assert!(cleared(&flat, &stock, &path, chord) > 800);
                    for s in &path.steps {
                        let (uv, h) = flat.locate(s.pose.tip);
                        assert!(depth_inside(flat.outline(), uv) >= 3.0 - 1e-9, "{uv:?}");
                        assert!(h >= -1e-9);
                        assert_eq!(s.pose.axis, flat.axis());
                    }
                }
            }
        }
    }

    #[test]
    fn a_ramp_or_a_helix_never_goes_down_into_material_steeper_than_its_angle() {
        never_steeper_in_material(vec![oblong(), dumbbell(2.0)], 20.0, 0.1);
    }

    #[test]
    fn round_an_island_a_ramp_or_a_helix_keeps_its_angle_and_the_tool_off_the_island() {
        use crate::outline::depth_within;
        // A floor 40 by 28 with a post 8 square left out of its middle.
        let (origin, u, v) = leaning();
        let outline = vec![[-20.0, -14.0], [20.0, -14.0], [20.0, 14.0], [-20.0, 14.0]];
        let post = vec![[-4.0, -4.0], [4.0, -4.0], [4.0, 4.0], [-4.0, 4.0]];
        let flat = Region::new(origin, u, v, outline)
            .expect("flat")
            .less(vec![post])
            .expect("island");
        let stock = round_blank(&flat, 30.0, 8.0, 4.0);
        let helix = Entry::Helix {
            angle: 20.0,
            diameter: 3.0,
        };
        for entry in [Entry::Ramp { angle: 20.0 }, helix] {
            let path = plan(&flat, &stock, &HOW, Some(0.1), entry).expect("path");
            let part = part(&flat, &stock);
            let tool = endmill(6.0);
            assert_eq!(
                steep_in_material(&part, &tool, &stock, &path, 20.0, flat.axis()),
                vec![],
                "{entry:?}"
            );
            assert_eq!(findings(&part, &tool, &stock, &path), vec![], "{entry:?}");
            // Every cut keeps the tool's centre a radius from the walls
            // and from the island, the ways between loops with them.
            for pair in path.steps.windows(2) {
                if pair[1].motion == Motion::Reposition {
                    continue;
                }
                let (a, b) = (
                    flat.locate(pair[0].pose.tip).0,
                    flat.locate(pair[1].pose.tip).0,
                );
                for k in 0..=8 {
                    let t = k as f64 / 8.0;
                    let uv = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                    let deep = depth_within(flat.outline(), flat.islands(), uv);
                    assert!(deep >= 3.0 - 1e-6, "{entry:?} at {uv:?}: {deep}");
                }
            }
            // The same is cut as by a plunge.
            let plunged = plan(&flat, &stock, &HOW, Some(0.1), Entry::Plunge).expect("path");
            let silhouette = Silhouette::of(&tool);
            let (one, other) = (
                stock.cut(&silhouette, &path).expect("cut"),
                stock.cut(&silhouette, &plunged).expect("cut"),
            );
            for uv in grid([-20.0, -14.0], [20.0, 14.0], 0.5) {
                let at = flat.at(uv, -1.0);
                let (a, b) = (
                    one.top_above(at, flat.axis()),
                    other.top_above(at, flat.axis()),
                );
                assert!((a - b).abs() < 1e-6, "{entry:?} at {uv:?}: {a} {b}");
            }
        }
    }

    #[test]
    #[ignore = "slow"]
    fn a_shallow_ramp_or_helix_never_goes_down_into_material_steeper_than_its_angle() {
        let shapes = vec![oblong(), l_shape(), dumbbell(4.0), dumbbell(2.0)];
        never_steeper_in_material(shapes, 3.0, CHORD);
    }

    #[test]
    fn a_ramp_goes_round_the_first_loop_in_whole_laps_and_the_loop_is_then_cut_at_its_height() {
        let (flat, stock) = floor(oblong(), 9.0);
        let how = Cutting {
            stepdown: 3.0,
            ..HOW
        };
        let path = plan(&flat, &stock, &how, None, RAMP).expect("path");
        let at: Vec<([f64; 2], f64)> = path.steps.iter().map(|s| flat.locate(s.pose.tip)).collect();
        // The innermost loop is 12 by 4: 32 round. Three down at three
        // degrees is 57.2 long, so two laps of four moves.
        let level: Vec<&([f64; 2], f64)> = at.iter().skip(1).take(14).collect();
        assert!((level[0].1 - 9.0).abs() < 1e-9, "down to the level's top");
        assert!(same(level[0].0, [-6.0, -2.0]));
        for (k, here) in level[1..9].iter().enumerate() {
            assert!(here.1 < level[k].1, "every move of the ramp goes down");
        }
        assert!((level[4].1 - 7.5).abs() < 1e-9 && (level[8].1 - 6.0).abs() < 1e-9);
        assert!(same(level[4].0, level[0].0) && same(level[8].0, level[0].0));
        // Then the loop at its height, back to its start.
        assert!(level[9..13]
            .iter()
            .all(|here| (here.1 - level[8].1).abs() < 1e-9));
        assert!(same(level[12].0, level[0].0));
        // And straight across to the next loop, without lifting.
        assert!(same(level[13].0, [-9.0, -5.0]));
        assert!((level[13].1 - level[8].1).abs() < 1e-9);
        let slopes = slopes(&flat, &path);
        let even = 3.0 / 64.0;
        let ramped: Vec<&f64> = slopes.iter().filter(|s| s.is_finite()).collect();
        assert_eq!(ramped.len(), 24, "eight moves at each of three levels");
        assert!(ramped.iter().all(|&&s| (s - even).abs() < 1e-9));
        // The tool lifts once for each level.
        let lifts = path
            .steps
            .iter()
            .filter(|s| s.motion == Motion::Reposition)
            .count();
        assert_eq!(lifts, 6);
        // The ramp is cut at the plunge feed.
        assert_eq!(
            path.steps[2].motion,
            Motion::Cut {
                contact: Contact::Face,
                feed: HOW.plunge
            }
        );
    }

    #[test]
    fn a_helix_goes_down_a_circle_about_the_loops_start_within_its_chord_tolerance() {
        let (flat, stock) = floor(oblong(), 9.0);
        let steps = |chord: f64, diameter: f64| {
            let entry = Entry::Helix {
                angle: 3.0,
                diameter,
            };
            plan(&flat, &stock, &HOW, Some(chord), entry)
        };
        let path = steps(CHORD, 4.0).expect("path");
        let at: Vec<([f64; 2], f64)> = path.steps.iter().map(|s| flat.locate(s.pose.tip)).collect();
        // The circle is about the innermost loop's start.
        let centre = [-6.0, -2.0];
        let on_it: Vec<&([f64; 2], f64)> = at[1..]
            .iter()
            .take_while(|here| !same(here.0, centre))
            .collect();
        assert!(on_it.len() > 100);
        for pair in on_it.windows(2) {
            assert!((length(pair[0].0, centre) - 2.0).abs() < 1e-9);
            // No chord lies farther inside its arc than the tolerance.
            let chord = length(pair[0].0, pair[1].0);
            let sag = 2.0 - (4.0 - 0.25 * chord * chord).sqrt();
            assert!(sag <= CHORD + 1e-9, "{sag}");
            assert!(pair[1].1 < pair[0].1);
        }
        assert!(on_it[on_it.len() - 1].1.abs() < 1e-9, "down to the floor");
        assert!(same(on_it[0].0, on_it[on_it.len() - 1].0), "in whole laps");
        let most = 3.0_f64.to_radians().ptan() * (1.0 + 1e-9);
        let slopes = slopes(&flat, &path);
        assert!(slopes.iter().filter(|s| s.is_finite()).all(|&s| s <= most));
        // A tighter tolerance is more chords, and a looser one never
        // fewer than three to a lap.
        let count = |chord: f64| steps(chord, 4.0).expect("path").steps.len();
        assert!(count(0.001) > count(0.01) && count(0.01) > count(0.1));
        let loose = steps(50.0, 4.0).expect("path");
        let centred: Vec<[f64; 2]> = loose.steps[1..]
            .iter()
            .map(|s| flat.locate(s.pose.tip).0)
            .take_while(|&uv| !same(uv, centre))
            .collect();
        assert_eq!((centred.len() - 1) % 3, 0);
        assert!(!same(centred[0], centred[1]) && same(centred[0], centred[3]));
    }

    #[test]
    fn an_entry_that_is_no_entry_or_does_not_fit_is_refused_by_name() {
        let (flat, stock) = floor(oblong(), 9.0);
        let with = |entry: Entry, chord: Option<f64>| plan(&flat, &stock, &HOW, chord, entry).err();
        for angle in [0.0, -3.0, 90.0, 120.0, f64::NAN, f64::INFINITY] {
            assert_eq!(with(Entry::Ramp { angle }, None), Some(OpsError::Ramp));
            let helix = Entry::Helix {
                angle,
                diameter: 4.0,
            };
            assert_eq!(with(helix, Some(CHORD)), Some(OpsError::Ramp));
        }
        for diameter in [0.0, -4.0, f64::NAN] {
            let helix = Entry::Helix {
                angle: 3.0,
                diameter,
            };
            assert_eq!(with(helix, Some(CHORD)), Some(OpsError::Helix));
        }
        // A helix is chords, and needs the tolerance they are held to.
        assert_eq!(with(HELIX, None), Some(OpsError::Chord));
        assert_eq!(with(HELIX, Some(0.0)), Some(OpsError::Chord));
        // The innermost loop runs 6 inside walls the tool stays 3 from:
        // a circle about its start has room to be 6 across. The middle
        // of the floor is 8 inside them: a circle about a place on the
        // way there has room to be 10 across and no more.
        let across = |diameter: f64| {
            let helix = Entry::Helix {
                angle: 30.0,
                diameter,
            };
            plan(&flat, &stock, &HOW, Some(0.1), helix)
        };
        let centre = |path: &Path| flat.locate(path.steps[path.steps.len() / 8].pose.tip).0;
        let about = |path: &Path, radius: f64| {
            let on = centre(path);
            let fits = |c: [f64; 2]| (length(on, c) - radius).abs() < 1e-6;
            // Somewhere on the line from the start into the loop.
            (0..=2000)
                .map(|k| k as f64 * 0.001)
                .map(|t| [-6.0 + t, -2.0 + t])
                .find(|&c| fits(c) && depth_inside(flat.outline(), c) >= 3.0 + radius - 1e-6)
        };
        let fits = across(6.0).expect("path");
        assert!(same(about(&fits, 3.0).expect("a centre"), [-6.0, -2.0]));
        let moved = across(8.0).expect("path");
        assert!(same(about(&moved, 4.0).expect("a centre"), [-5.0, -1.0]));
        assert!(across(9.99).is_ok());
        assert_eq!(across(10.01).err(), Some(OpsError::NoHelix));
        // An L whose arms are 8 wide has room for a circle 3.37 across
        // where they meet, and for none in an arm.
        let (l, l_stock) = floor(l_shape(), 9.0);
        let l_across = |diameter: f64| {
            let helix = Entry::Helix {
                angle: 30.0,
                diameter,
            };
            plan(&l, &l_stock, &HOW, Some(0.1), helix).err()
        };
        let widest = 2.0 * (8.0 * (2.0 - 2.0_f64.sqrt()) - 3.0);
        assert_eq!(l_across(widest - 0.01), None);
        assert_eq!(l_across(widest + 0.01), Some(OpsError::NoHelix));
        // A floor half a millimetre wider than the tool has one loop,
        // 2 round: no way down for a ramp, and none after it to wait
        // for.
        let tight = vec![[-3.25, -3.25], [3.25, -3.25], [3.25, 3.25], [-3.25, 3.25]];
        let (tight, tight_stock) = floor(tight, 9.0);
        assert_eq!(
            plan(&tight, &tight_stock, &HOW, None, RAMP).err(),
            Some(OpsError::NoRamp)
        );
        assert!(plan(&tight, &tight_stock, &HOW, None, Entry::Plunge).is_ok());
    }

    #[test]
    fn a_loop_too_short_to_ramp_down_is_cut_after_one_that_is_not_and_reached_from_it() {
        // In an L whose arms are 8 wide, loops 0.8 apart end in one
        // about the place farthest from the walls that is far shorter
        // round than the tool is wide.
        let (flat, stock) = floor(l_shape(), 4.0);
        let fine = Cutting {
            stepover: 0.8,
            ..HOW
        };
        let plunged = plan(&flat, &stock, &fine, Some(0.1), Entry::Plunge).expect("path");
        let ramped = plan(&flat, &stock, &fine, Some(0.1), Entry::Ramp { angle: 20.0 });
        let ramped = ramped.expect("path");
        let starts = |path: &Path| -> Vec<[f64; 2]> {
            let at: Vec<[f64; 2]> = path
                .steps
                .iter()
                .map(|s| flat.locate(s.pose.tip).0)
                .collect();
            (1..at.len())
                .filter(|&i| path.steps[i - 1].motion == Motion::Reposition)
                .filter(|&i| path.steps[i].motion != Motion::Reposition)
                .map(|i| at[i])
                .collect()
        };
        // Plunged, the short loop is the first come down onto. Ramped,
        // the tool comes down onto the loop after it and nowhere else.
        let (first, onto) = (starts(&plunged), starts(&ramped));
        assert!(first.len() > 2 && onto.len() == 1);
        assert!(same(onto[0], first[1]), "{onto:?} {first:?}");
        let visits = |path: &Path, at: [f64; 2]| {
            path.steps
                .iter()
                .filter(|s| same(flat.locate(s.pose.tip).0, at))
                .count()
        };
        assert!(
            visits(&ramped, first[0]) >= 2,
            "the short loop is still cut"
        );
        let part = part(&flat, &stock);
        let tool = endmill(6.0);
        assert_eq!(
            steep_in_material(&part, &tool, &stock, &ramped, 20.0, flat.axis()),
            vec![]
        );
        assert_eq!(findings(&part, &tool, &stock, &ramped), vec![]);
        assert!(cleared(&flat, &stock, &ramped, Some(0.1)) > 800);
    }

    #[test]
    fn where_nothing_stands_under_the_tools_end_it_comes_straight_down_whatever_the_entry() {
        let (flat, blank) = floor(oblong(), 4.0);
        let (origin, u, v) = leaning();
        // The middle of the pocket is cleared first, 20 by 12.
        let middle = vec![[-10.0, -6.0], [10.0, -6.0], [10.0, 6.0], [-10.0, 6.0]];
        let within = Region::new(origin, u, v, middle).expect("flat");
        let first = plan(&within, &blank, &HOW, None, RAMP).expect("path");
        assert!(slopes(&within, &first).iter().any(|s| s.is_finite()));
        let tool = endmill(6.0);
        let stock = blank.cut(&Silhouette::of(&tool), &first).expect("cut");
        // The whole pocket's innermost loop starts where that left air
        // under all of the tool's end.
        let start = [-6.0, -2.0];
        assert!(in_air(&flat, &stock, 3.0, start, 9.0, 0.0));
        assert!(!in_air(&flat, &blank, 3.0, start, 9.0, 0.0));
        // Its centre alone being over air is not enough.
        assert!(!in_air(&flat, &stock, 3.0, [-9.0, 0.0], 9.0, 0.0));
        assert!(in_air(&flat, &stock, 1.0, [-9.0, 0.0], 9.0, 0.0));
        for entry in [RAMP, HELIX] {
            let chord = (entry == HELIX).then_some(CHORD);
            let path = plan(&flat, &stock, &HOW, chord, entry).expect("path");
            assert!(slopes(&flat, &path).iter().all(|s| s.is_infinite()));
            let (onto, at) = flat.locate(path.steps[1].pose.tip);
            assert!(same(onto, start) && at.abs() < 1e-9);
            let part = part(&flat, &blank);
            assert_eq!(
                steep_in_material(&part, &tool, &stock, &path, 3.0, flat.axis()),
                vec![]
            );
        }
        // A helix that would not fit is not refused where none is gone
        // down.
        let wide = Entry::Helix {
            angle: 30.0,
            diameter: 20.0,
        };
        assert!(plan(&flat, &stock, &HOW, Some(CHORD), wide).is_ok());
        assert_eq!(
            plan(&flat, &blank, &HOW, Some(CHORD), wide).err(),
            Some(OpsError::NoHelix)
        );
    }

    #[test]
    fn the_way_between_two_places_is_clear_when_it_keeps_its_distance_from_every_wall() {
        let square: &[[f64; 2]] = &[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let post: &[[f64; 2]] = &[[4.0, 4.0], [6.0, 4.0], [6.0, 6.0], [4.0, 6.0]];
        assert!(clear_between(&[square], [2.0, 2.0], [8.0, 8.0], 2.0));
        assert!(!clear_between(&[square], [2.0, 2.0], [8.0, 8.0], 2.1));
        assert!(!clear_between(&[square, post], [2.0, 2.0], [8.0, 8.0], 1.0));
        assert!(clear_between(&[square, post], [2.0, 2.0], [8.0, 2.0], 2.0));
        assert!(!clear_between(&[square], [2.0, 2.0], [12.0, 2.0], 0.0));
    }
}
