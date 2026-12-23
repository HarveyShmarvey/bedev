//! The finished part, asked about many points.

use std::sync::OnceLock;

use bedev_math::P3;
use bedev_verify::Target;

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
/// A steady surface's distance changes by no more than the distance moved.
/// So in a cube, one whose distance at the centre falls short of the
/// greatest there of the steady ones by more than the cube's diagonal
/// decides nothing in it. A surface that is not steady may decide in any
/// cube. The box round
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
        // Nothing for a surface that is not steady.
        let there: Vec<Option<f64>> = self
            .project
            .surfaces
            .iter()
            .map(|s| s.steady().then(|| -s.distance_tool_side(centre)))
            .collect();
        let most = there
            .iter()
            .flatten()
            .fold(self.project.stock.distance(centre), |d, &s| d.max(s));
        (0..there.len())
            .filter(|&s| there[s].is_none_or(|there| there + diagonal + SLACK >= most))
            .collect()
    }
}

impl Target for Nearby<'_> {
    fn distance(&self, p: P3) -> f64 {
        self.finished(p)
    }

    fn steady(&self) -> bool {
        self.project.surfaces.iter().all(|s| s.steady())
    }
}

/// How many points one thread is given at a time of the many asked at
/// once.
const SHARE: usize = 4096;

impl Project {
    /// How far each of many points stands off the finished part: what
    /// [`Project::finished`] says of each, to the bit, in their order.
    /// `at` says where each thing given is, as the vertices a stock is
    /// drawn with are.
    ///
    /// They are asked side by side, a share at a time, and near each
    /// only the surfaces that may decide there are measured: so a
    /// stock's every vertex costs a fraction of asking them one by one.
    pub fn finished_each<T: Sync>(&self, of: &[T], at: impl Fn(&T) -> P3 + Sync) -> Vec<f64> {
        let nearby = Nearby::new(self);
        let shares = bedev_stock::side_by_side(of.len().div_ceil(SHARE), |share| {
            let from = share * SHARE;
            let share = &of[from..of.len().min(from + SHARE)];
            let off = |thing: &T| nearby.finished(at(thing));
            share.iter().map(off).collect::<Vec<f64>>()
        });
        shares.into_iter().flatten().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::texts;
    use bedev_math::{Portable as _, V3};

    /// The vertices a stock's surface is drawn with, as single numbers.
    fn drawn(stock: &bedev_stock::Stock) -> Vec<[f32; 3]> {
        let surface = stock.surface();
        let single = |p: &P3| [p.x as f32, p.y as f32, p.z as f32];
        surface.verts.iter().map(single).collect()
    }

    fn point(v: &[f32; 3]) -> P3 {
        P3::new(v[0].into(), v[1].into(), v[2].into())
    }

    #[test]
    fn many_points_asked_at_once_are_each_what_one_asked_alone_is() {
        for text in texts().into_iter().take(12) {
            let project = Project::read(&text).expect("reads");
            let Ok(blank) = project.stock() else { continue };
            let vertices = drawn(&blank);
            assert!(!vertices.is_empty());
            let at_once = project.finished_each(&vertices, point);
            assert_eq!(at_once.len(), vertices.len());
            for (vertex, off) in vertices.iter().zip(at_once) {
                let alone = project.finished(point(vertex));
                assert_eq!(off.to_bits(), alone.to_bits(), "{vertex:?} of\n{text}");
            }
        }
        // Nothing asked, nothing said.
        let project = Project::read(&texts()[0]).expect("reads");
        assert!(project.finished_each(&[] as &[[f32; 3]], point).is_empty());
    }

    #[test]
    #[ignore = "slow"]
    fn the_vertices_of_a_cut_stock_are_asked_at_once_as_they_are_alone() {
        let text = include_str!("../../bedev-oracle/cases/disc_ribs.part");
        let project = Project::read(text).expect("reads");
        let planned = project.plan().expect("plans");
        let vertices = drawn(&planned.last().expect("a run").after);
        let at_once = project.finished_each(&vertices, point);
        let alone: Vec<f64> = vertices
            .iter()
            .map(|v| project.finished(point(v)))
            .collect();
        let bits = |all: &[f64]| all.iter().map(|d| d.to_bits()).collect::<Vec<u64>>();
        assert_eq!(bits(&at_once), bits(&alone));
    }

    #[test]
    fn a_distance_from_the_part_changes_by_no_more_than_the_way_gone() {
        let mut state = 3_u64;
        let mut rng = move || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut said = std::collections::BTreeMap::new();
        for text in texts() {
            let project = Project::read(&text).expect("reads");
            let (low, high) = project.stock.bounds();
            let longest = (0..3).map(|a| high[a] - low[a]).fold(0.0, f64::max);
            let steady = Nearby::new(&project).steady();
            for _ in 0..4000 {
                let at = [0, 1, 2].map(|a| low[a] + (high[a] - low[a]) * (rng() * 1.2 - 0.1));
                let mut p = P3::new(at[0], at[1], at[2]);
                if rng() < 0.5 && !project.surfaces.is_empty() {
                    // Beside one of the surfaces, or on it.
                    let s = &project.surfaces[(rng() * project.surfaces.len() as f64) as usize];
                    let by = |d: V3| s.distance_tool_side(p + d) - s.distance_tool_side(p + -d);
                    let out = V3::new(by(V3::X * 1e-4), by(V3::Y * 1e-4), by(V3::Z * 1e-4));
                    if let Some(out) = out.unit() {
                        p = p + out * (0.02 * (rng() - 0.5) - s.distance_tool_side(p));
                    }
                }
                let way = V3::new(rng() - 0.5, rng() - 0.5, rng() - 0.5);
                let Some(way) = way.unit() else { continue };
                let q = p + way * (longest * 10f64.ppowf(rng() * 5.0 - 5.0));
                let gone = (q - p).length() + 1e-9;
                let each = project.surfaces.iter().enumerate();
                for (s, surface) in each.filter(|(_, s)| s.steady()) {
                    let (a, b) = (surface.distance_tool_side(p), surface.distance_tool_side(q));
                    if (a - b).abs() > gone {
                        let most = said.entry(format!("{s} of\n{text}")).or_insert(0.0_f64);
                        *most = most.max((a - b).abs() - gone);
                    }
                }
                let (a, b) = (project.finished(p), project.finished(q));
                assert!(
                    !steady || (a - b).abs() <= gone || !said.is_empty(),
                    "{p:?} {q:?} of\n{text}"
                );
            }
        }
        assert!(said.is_empty(), "{said:#?}");
    }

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
