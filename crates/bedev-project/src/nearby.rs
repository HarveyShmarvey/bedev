//! The finished part, asked about many points.

use std::sync::OnceLock;

use bedev_math::P3;

use crate::Project;

/// Cubes along the longest edge of the box round the blank.
const CUBES: f64 = 32.0;

/// How much more than nothing one distance must fall short of another to
/// be passed over, in millimetres: far over what rounding puts into
/// either.
const SLACK: f64 = 1e-6;

/// The finished part, for a check that asks about many points. It answers
/// what [`Project::finished`] does, to the bit.
///
/// A distance changes by no more than the distance moved. So in a cube, a
/// surface whose distance at the centre falls short of the greatest there
/// by more than the cube's diagonal decides nothing in it. The box round
/// the blank is divided into cubes, and each is given the surfaces that
/// may decide in it the first time a point of it is asked about.
pub(crate) struct Nearby<'a> {
    project: &'a Project,
    low: [f64; 3],
    side: f64,
    count: [usize; 3],
    cubes: Vec<OnceLock<Box<[usize]>>>,
}

impl<'a> Nearby<'a> {
    pub(crate) fn new(project: &'a Project) -> Nearby<'a> {
        let (low, high) = project.stock.bounds();
        let wide = [0, 1, 2].map(|a| high[a] - low[a]);
        let side = wide.into_iter().fold(0.0, f64::max) / CUBES;
        // A point on the box's high side is in a cube of its own.
        let count = wide.map(|w| {
            if side > 0.0 && side.is_finite() {
                (w / side) as usize + 1
            } else {
                0
            }
        });
        let cubes = (0..count.iter().product())
            .map(|_| OnceLock::new())
            .collect();
        Nearby {
            project,
            low,
            side,
            count,
            cubes,
        }
    }

    /// The signed distance from a point to the finished part, negative
    /// inside it.
    pub(crate) fn finished(&self, p: P3) -> f64 {
        let q = [p.x, p.y, p.z];
        let mut at = [0; 3];
        for a in 0..3 {
            let along = (q[a] - self.low[a]) / self.side;
            // Not in a cube, a number that is none included.
            if !(along >= 0.0 && along < self.count[a] as f64) {
                return self.project.finished(p);
            }
            at[a] = along as usize;
        }
        let cube = &self.cubes[(at[2] * self.count[1] + at[1]) * self.count[0] + at[0]];
        let surfaces = &self.project.surfaces;
        cube.get_or_init(|| self.deciding(at))
            .iter()
            .fold(self.project.stock.distance(p), |d, &s| {
                d.max(-surfaces[s].distance_tool_side(p))
            })
    }

    /// The surfaces that may decide somewhere in a cube.
    fn deciding(&self, at: [usize; 3]) -> Box<[usize]> {
        let middle = [0, 1, 2].map(|a| self.low[a] + (at[a] as f64 + 0.5) * self.side);
        let centre = P3::new(middle[0], middle[1], middle[2]);
        let diagonal = self.side * 3f64.sqrt();
        let there: Vec<f64> = self
            .project
            .surfaces
            .iter()
            .map(|s| -s.distance_tool_side(centre))
            .collect();
        let most = there
            .iter()
            .fold(self.project.stock.distance(centre), |d, &s| d.max(s));
        (0..there.len())
            .filter(|&s| there[s] + diagonal + SLACK >= most)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::texts;

    #[test]
    fn a_point_is_as_far_from_the_part_as_every_surface_says_it_is() {
        let mut passed_over = 0;
        for text in texts() {
            let project = Project::read(&text).expect("reads");
            let nearby = Nearby::new(&project);
            let (low, high) = project.stock.bounds();
            // Points all through the blank's box and a little past it.
            for n in 0..4000_u64 {
                let part = |by: u64| (n * by % 4001) as f64 / 4000.0 * 1.1 - 0.05;
                let at = |a: usize, by| low[a] + (high[a] - low[a]) * part(by);
                let p = P3::new(at(0, 1453), at(1, 2711), at(2, 911));
                let (asked, whole) = (nearby.finished(p), project.finished(p));
                assert_eq!(asked.to_bits(), whole.to_bits(), "{p:?} of\n{text}");
            }
            let known = nearby.cubes.iter().filter_map(OnceLock::get);
            passed_over += known
                .map(|cube| project.surfaces.len() - cube.len())
                .sum::<usize>();
        }
        assert!(passed_over > 1000, "{passed_over} surfaces passed over");
    }
}
