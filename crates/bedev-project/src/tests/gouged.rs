//! Paths that cut into the finished part are found as asking the part
//! about every cell finds them.

use std::collections::BTreeMap;

use bedev_math::{Portable as _, V3};
use bedev_path::{Contact, Motion, Pose, SetupId, Step, ToolId};
use bedev_stock::Stock;
use bedev_tool::{Pt, Silhouette};
use bedev_verify::{check_cut, leftover, Finding, Target as _};

use super::*;
use crate::nearby::Nearby;

const TOLERANCE: f64 = 0.01;

/// The gouges between two stocks with the part asked about the centre of
/// every cell that may have changed: the deepest for each step, and where.
fn asking_every_cell(
    part: &dyn Fn(P3) -> f64,
    before: &Stock,
    after: &Stock,
) -> BTreeMap<usize, (f64, P3)> {
    let cell = before.cell();
    let (reach, margin, h) = (cell * 0.75_f64.sqrt(), TOLERANCE * 1e-3, cell * 1e-3);
    let inward = |p: P3| {
        let slope = |d: V3| part(p + d * h) - part(p + d * -h);
        (-V3::new(slope(V3::X), slope(V3::Y), slope(V3::Z))).unit()
    };
    let mut found: BTreeMap<usize, (f64, P3)> = BTreeMap::new();
    after.rebuilt_since(before, &mut |centre, old, new| {
        let mut t = part(centre);
        if t >= reach {
            return;
        }
        let mut q = centre;
        if t > -TOLERANCE {
            for _ in 0..8 {
                let short = t + TOLERANCE + margin;
                if short.abs() <= 0.5 * margin {
                    break;
                }
                let Some(dir) = inward(q) else { return };
                q = q + dir * short;
                t = part(q);
            }
            if t > -TOLERANCE {
                return;
            }
        }
        let moved = (q - centre).length();
        if f64::from(new) + moved <= 0.0 || f64::from(old) - moved >= 0.0 {
            return;
        }
        if !(after.distance_at(q) > 1e-9 && before.distance_at(q) < 0.0) {
            return;
        }
        let Some((_, step)) = after.first_cut_at(q) else {
            return;
        };
        let (mut depth, mut at) = (-t, q);
        if let Some(dir) = inward(q) {
            let mut along = 0.0;
            for _ in 0..10_000 {
                let p = q + dir * along;
                let d = -part(p);
                if d <= 0.0 {
                    break;
                }
                if d > depth {
                    (depth, at) = (d, p);
                }
                let air = after.distance_at(p);
                if air <= 1e-9 {
                    break;
                }
                along += air;
            }
        }
        let entry = found.entry(step).or_insert((depth, at));
        if depth > entry.0 {
            *entry = (depth, at);
        }
    });
    found
}

/// A square cup whose walls lean and twist, ruled between straight lines,
/// round a cavity ruled the same way from a smaller loop at its foot.
const TWISTED: &str = "\
units mm
stock Box(w=40, l=40, h=20, x=-20, y=-20, z=20)
tool T1 Endmill(dia=10, flute_len=25)
setup Top(offset=G54, sits=0 0 0)
frame Base(origin=0 0 0, normal=0 0 1, u=1 0 0)
frame Rim(origin=0 0 20, normal=0 0 1, u=1 0 0)
curve Foot Loop(frame=Base
    -16 -16
    16 -16
    16 16
    -16 16
)
curve Lip Loop(frame=Rim
    -10 -15
    15 -10
    10 15
    -15 10
)
curve Deep Loop(frame=Base
    -5 -5
    5 -5
    5 5
    -5 5
)
curve Mouth Loop(frame=Rim
    -8 -6
    6 -8
    8 6
    -6 8
)
surface Outer Ruled(low=Foot, high=Lip, side=outside)
surface Inner Ruled(low=Deep, high=Mouth, side=inside)
";

/// Numbers in [0, 1), the same each time.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn way(&mut self) -> V3 {
        let way = V3::new(self.next() - 0.5, self.next() - 0.5, self.next() - 0.5);
        way.unit().unwrap_or(V3::Z)
    }
}

/// A path of a few steps into the part. A skim goes along the part's
/// surface a little under it, and any other goes anywhere in the blank.
fn path_into(project: &Project, n: &mut Numbers, skim: bool) -> Path {
    let (low, high) = project.stock.bounds();
    let slope = |p: P3| {
        let by = |d: V3| project.finished(p + d * 1e-4) - project.finished(p + d * -1e-4);
        V3::new(by(V3::X), by(V3::Y), by(V3::Z)).unit()
    };
    let mut p = P3::new(0.0, 0.0, 0.0);
    let mut axis = n.way();
    let mut steps = Vec::new();
    let deep = 10f64.ppowf(n.next() * 1.6 - 2.2);
    for k in 0..6 {
        if k == 0 || !skim {
            let at = [0, 1, 2].map(|a| low[a] + (high[a] - low[a]) * n.next());
            p = P3::new(at[0], at[1], at[2]);
        } else {
            p = p + n.way() * (4.0 * n.next());
        }
        if skim {
            for _ in 0..6 {
                if let Some(out) = slope(p) {
                    p = p + out * (-deep - project.finished(p));
                }
            }
            if k == 0 {
                axis = slope(p).unwrap_or(axis);
            }
        }
        if n.next() < 0.5 {
            axis = (axis + n.way() * 0.15).unit().unwrap_or(axis);
        }
        let motion = if n.next() < 0.25 {
            Motion::Reposition
        } else {
            Motion::Cut {
                contact: Contact::Face,
                feed: 300.0,
            }
        };
        let pose = Pose { tip: p, axis };
        steps.push(Step { pose, motion });
    }
    Path {
        setup: SetupId(0),
        tool: ToolId(1),
        steps,
    }
}

#[test]
fn every_gouge_is_found_that_asking_about_every_cell_finds() {
    let cone = [(0.0, 0.0), (2.5, 2.5), (2.5, 9.0)].map(|(r, h)| Pt { r, h });
    let head = [(3.0, 0.0), (3.0, 2.0), (1.2, 2.0), (1.2, 9.0)].map(|(r, h)| Pt { r, h });
    let drawn = |pts: [Pt; 3]| Silhouette::Profile {
        pts: pts.to_vec(),
        shank_r: 1.0,
    };
    let tools = [
        Silhouette::Flat { r: 2.0, body: None },
        Silhouette::Ball { r: 2.0, body: None },
        Silhouette::Cornered {
            r: 3.0,
            corner: 1.0,
            body: None,
        },
        drawn(cone),
        Silhouette::Profile {
            pts: head.to_vec(),
            shank_r: 1.0,
        },
    ];
    // The second half is the first with other line ends.
    let mut half = texts();
    half.truncate(half.len() / 2);
    half.extend([(); 4].map(|()| TWISTED.to_string()));
    let counts = bedev_stock::side_by_side(half.len(), |at| {
        let text = &half[at];
        let mut n = Numbers(11 + at as u64);
        let (mut gouges, mut shallow) = (0, 0);
        let project = Project::read(text).expect("reads");
        let part = |p: P3| project.finished(p);
        let nearby = Nearby::new(&project);
        if text == TWISTED {
            assert!(nearby.steady(), "ruled between straight lines");
        }
        let (low, high) = project.stock.bounds();
        let longest = (0..3).map(|a| high[a] - low[a]).fold(0.0, f64::max);
        let blank = Stock::new(project.stock.clone(), Some(longest / 60.0)).expect("a stock");
        // Two of the tools for each part, and each tool for many parts.
        for k in [at % tools.len(), (at + 2) % tools.len()] {
            let tool = &tools[k];
            let path = path_into(&project, &mut n, k % 4 != 3);
            let Ok(after) = blank.cut(tool, &path) else {
                continue;
            };
            let said = check_cut(&nearby, &blank, &after, tool, &path, TOLERANCE).expect("checks");
            let found: BTreeMap<usize, (f64, P3)> = said
                .iter()
                .filter_map(|finding| match *finding {
                    Finding::Gouge { step, at, depth } => Some((step, (depth, at))),
                    _ => None,
                })
                .collect();
            let bits = |found: &BTreeMap<usize, (f64, P3)>| -> Vec<(usize, [u64; 4])> {
                let one = |(step, (d, p)): (&usize, &(f64, P3))| {
                    (*step, [*d, p.x, p.y, p.z].map(f64::to_bits))
                };
                found.iter().map(one).collect()
            };
            let every = asking_every_cell(&part, &blank, &after);
            assert_eq!(bits(&found), bits(&every), "{path:?} into\n{text}");
            gouges += found.len();
            shallow += found.values().filter(|(d, _)| *d < 0.1).count();
            if std::env::var_os("BEDEV_SAY_GOUGES").is_some() {
                let left = leftover(&nearby, &after, TOLERANCE, 5);
                println!("SAID {at} {k} {said:?} {left:?}");
            }
        }
        (gouges, shallow)
    });
    let gouges: usize = counts.iter().map(|c| c.0).sum();
    let shallow: usize = counts.iter().map(|c| c.1).sum();
    assert!(gouges > 400, "{gouges} gouges");
    assert!(shallow > 30, "{shallow} shallow of {gouges} gouges");
}
