//! What of an earlier plan a changed project may keep.

use bedev_tool::Kind;

use crate::{Cut, Project, Run};

/// Whether a run of one project and a run of another plan the same path
/// through the same stock: the same setup, tool and choices, and a cut of
/// the same kind into a surface, or holes, that are the same.
///
/// Two of a run's choices are in no path and no stock, and a run that
/// differs only in them is the same here. Its coolant is one: planning
/// never reads it. The spindle's speed is the other, for every run but a
/// `Tap`, whose feed at each pose is its tap's pitch for each turn.
/// Both are told to the machine with the path when a program is written,
/// from the run as it now reads.
///
/// A run of a setup that leaves out stretches of a pass is planned with
/// the rates of the machine the project is planned for, and is the same
/// only while they are.
fn run_same(old: &Project, a: &Run, new: &Project, b: &Run) -> bool {
    let fed_by_speed = matches!(a.cut, Cut::Tap { .. });
    if a.setup != b.setup
        || old.setups[a.setup] != new.setups[b.setup]
        || (old.setups[a.setup].trims_air && old.rapid != new.rapid)
        || old.tools[a.tool] != new.tools[b.tool]
        || a.how != b.how
        || (fed_by_speed && a.spindle != b.spindle)
    {
        return false;
    }
    match (a.cut.surface(), b.cut.surface()) {
        (Some(was), Some(is)) if old.surfaces[was] == new.surfaces[is] => {}
        (None, None) => {}
        _ => return false,
    }
    // A hole is its curve and the frame the curve is drawn in.
    let hole = |of: &Project, at: usize| {
        let curve = &of.curves[at];
        let frame = &of.frames[curve.frame];
        (
            curve.corners.clone(),
            curve.edges.clone(),
            (frame.origin, frame.normal, frame.u),
        )
    };
    let same_holes = |ha: &[usize], hb: &[usize]| {
        ha.len() == hb.len()
            && ha
                .iter()
                .zip(hb)
                .all(|(&x, &y)| hole(old, x) == hole(new, y))
    };
    // The surfaces are the same. What is left is the kind of cut and its
    // own choices, wherever each project keeps the surface.
    match (&a.cut, &b.cut) {
        (Cut::Face { stepover: sa, .. }, Cut::Face { stepover: sb, .. }) => sa == sb,
        (
            Cut::Pocket {
                stepover: sa,
                direction: da,
                chord: ca,
                entry: ea,
                leave_wall: wa,
                ..
            },
            Cut::Pocket {
                stepover: sb,
                direction: db,
                chord: cb,
                entry: eb,
                leave_wall: wb,
                ..
            },
        ) => sa == sb && da == db && ca == cb && ea == eb && wa == wb,
        (
            Cut::Side {
                direction: da,
                chord: ca,
                lead: la,
                stepover: sa,
                width: wa,
                spring: pa,
                entry: ea,
                leave_floor: fa,
                wear: ra,
                ..
            },
            Cut::Side {
                direction: db,
                chord: cb,
                lead: lb,
                stepover: sb,
                width: wb,
                spring: pb,
                entry: eb,
                leave_floor: fb,
                wear: rb,
                ..
            },
        ) => {
            // A cutter on a neck is held to the finished part over the
            // walls, which every surface shapes.
            let under = old.tools[a.tool].tool.kind == Kind::TSlotCutter;
            let more = wa == wb && pa == pb && ea == eb && fa == fb && ra == rb;
            da == db
                && ca == cb
                && la == lb
                && sa == sb
                && more
                && (!under || old.surfaces == new.surfaces)
        }
        (
            Cut::Drill {
                holes: ha,
                depth: da,
                peck: pa,
            },
            Cut::Drill {
                holes: hb,
                depth: db,
                peck: pb,
            },
        ) => da == db && pa == pb && same_holes(ha, hb),
        (
            Cut::Spot {
                holes: ha,
                to: ta,
                dwell: wa,
            },
            Cut::Spot {
                holes: hb,
                to: tb,
                dwell: wb,
            },
        ) => ta == tb && wa == wb && same_holes(ha, hb),
        (
            Cut::Tap {
                holes: ha,
                depth: da,
            },
            Cut::Tap {
                holes: hb,
                depth: db,
            },
        ) => da == db && same_holes(ha, hb),
        (
            Cut::Ream {
                holes: ha,
                depth: da,
                out: oa,
                dwell: wa,
            },
            Cut::Ream {
                holes: hb,
                depth: db,
                out: ob,
                dwell: wb,
            },
        )
        | (
            Cut::Bore {
                holes: ha,
                depth: da,
                out: oa,
                dwell: wa,
            },
            Cut::Bore {
                holes: hb,
                depth: db,
                out: ob,
                dwell: wb,
            },
        ) => da == db && oa == ob && wa == wb && same_holes(ha, hb),
        // The tool is set on an edge where it keeps out of the finished
        // part, which every surface shapes.
        (
            Cut::Edge {
                direction: da,
                chord: ca,
                lead: la,
                ..
            },
            Cut::Edge {
                direction: db,
                chord: cb,
                lead: lb,
                ..
            },
        ) => da == db && ca == cb && la == lb && old.surfaces == new.surfaces,
        _ => false,
    }
}

/// How many leading runs of `new` are still what they were in `old`, with
/// the stock they start from: the runs whose paths, as planned for `old`,
/// [`Project::plan_from`] may keep for `new`. A run counts while the
/// blank, its setup, its tool, its surface and every choice it is cut with
/// are unchanged. The line it stands on may change, and so may its
/// coolant and, unless it is a `Tap`, its spindle's speed: a program
/// says those of the run it is written for, not of the path kept.
pub fn kept_runs(old: &Project, new: &Project) -> usize {
    if old.stock != new.stock {
        return 0;
    }
    old.runs
        .iter()
        .zip(&new.runs)
        .take_while(|(a, b)| run_same(old, a, new, b))
        .count()
}

/// How many leading runs of `new` keep what checking them found for
/// `old`: the findings [`Project::check_from`] may keep. Findings are
/// measured against the finished part, which every surface shapes, so
/// none are kept unless all the surfaces are what they were.
pub fn kept_findings(old: &Project, new: &Project) -> usize {
    if old.surfaces != new.surfaces {
        return 0;
    }
    kept_runs(old, new)
}

#[cfg(test)]
mod tests {
    use super::*;

    const THREE_RUNS: &str = "units mm
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)
setup Top(offset=G54, sits=0 0 0)
frame Skim(origin=0 0 -2, normal=0 0 1, u=1 0 0)
curve Outer Loop(frame=Skim
    0 0
    60 0
    60 60
    0 60
)
surface Deck Region(loop=Outer)
frame Floor(origin=0 0 -5, normal=0 0 1, u=1 0 0)
curve Inner Loop(frame=Floor
    15 15
    45 15
    45 45
    15 45
)
surface Pit Region(loop=Inner)
curve Edge Loop(frame=Floor
    14 14
    46 14
    46 46
    14 46
)
surface Wall Extrude(loop=Edge, low=0, high=3, side=inside)
run Face(setup=Top, tool=T1, on=Deck, stepover=6.0, stepdown=2,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
run Pocket(setup=Top, tool=T1, floor=Pit, stepover=4.0, direction=climb,
           entry=plunge, stepdown=3, feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
run Side(setup=Top, tool=T1, walls=Wall, stepdown=3, direction=climb,
         feed=700, plunge=300, lift=5, spindle=3000, coolant=on)
";

    /// How many runs, and how many runs' findings, are kept when one
    /// piece of the text is replaced.
    fn kept(from: &str, to: &str) -> (usize, usize) {
        assert!(THREE_RUNS.contains(from), "{from}");
        let old = Project::read(THREE_RUNS).expect("read");
        let new = Project::read(&THREE_RUNS.replacen(from, to, 1)).expect("read");
        (kept_runs(&old, &new), kept_findings(&old, &new))
    }

    #[test]
    fn runs_above_the_first_change_are_kept_and_the_rest_are_not() {
        // Nothing changed.
        assert_eq!(kept("units mm", "units mm"), (3, 3));
        // The second run's stepover keeps the first run.
        assert_eq!(kept("stepover=4.0", "stepover=5.0"), (1, 1));
        // A surface only the second run cuts keeps the first run's path,
        // and no findings: the finished part is another.
        assert_eq!(kept("origin=0 0 -5", "origin=0 0 -6"), (1, 0));
        // The first run's stepover keeps nothing.
        assert_eq!(kept("stepover=6.0", "stepover=7.0"), (0, 0));
        // Nor does the stock.
        assert_eq!(kept("h=20", "h=25"), (0, 0));
        // Nor a tool the first run uses, wherever it is declared.
        assert_eq!(kept("dia=10.0", "dia=8.0"), (0, 0));
        // A comment moves every line and changes no run.
        assert_eq!(kept("units mm", "# note\nunits mm"), (3, 3));
        // A run's stepdown or its stock to leave is the run's own.
        assert_eq!(kept("stepdown=2,", "stepdown=1,"), (0, 0));
        assert_eq!(kept("stepdown=2,", "stepdown=2, leave=0.5,"), (0, 0));
        assert_eq!(
            kept("stepdown=3, feed=800", "stepdown=1.5, feed=800"),
            (1, 1)
        );
        assert_eq!(
            kept("stepdown=3, feed=800", "stepdown=3, leave=0.2, feed=800"),
            (1, 1)
        );
        assert_eq!(
            kept("stepdown=3, direction", "stepdown=3, leave=0.2, direction"),
            (2, 2)
        );
        // So is what a pocket leaves on its walls alone.
        assert_eq!(
            kept(
                "stepdown=3, feed=800",
                "stepdown=3, leave_wall=0.2, feed=800"
            ),
            (1, 1)
        );
    }

    #[test]
    fn a_pass_round_walls_is_kept_until_it_or_its_walls_change() {
        assert_eq!(kept("feed=700", "feed=650"), (2, 2));
        assert_eq!(
            kept(
                "direction=climb,\n         feed=700",
                "direction=conventional,\n         feed=700"
            ),
            (2, 2)
        );
        assert_eq!(kept("high=3", "high=3.5"), (2, 0));
        assert_eq!(kept("    46 46\n", "    46 46.5\n"), (2, 0));
        // A run of another kind in a run's place is another run.
        let old = Project::read(THREE_RUNS).expect("read");
        let mut new = old.clone();
        new.runs.swap(1, 2);
        assert_eq!(kept_runs(&old, &new), 1);
        // Walls with the tool outside them and a chord tolerance: only
        // the tolerance changes.
        let outside = THREE_RUNS
            .replace("side=inside", "side=outside")
            .replace("feed=700", "chord=0.01, feed=700");
        let old = Project::read(&outside).expect("read");
        let new = Project::read(&outside.replace("chord=0.01", "chord=0.02")).expect("read");
        assert_eq!((kept_runs(&old, &new), kept_findings(&old, &new)), (2, 2));
        assert_eq!(kept_runs(&old, &old), 3);
    }

    #[test]
    fn what_is_kept_plans_and_checks_as_the_whole_project_does() {
        let old = Project::read(THREE_RUNS).expect("read");
        let planned = old.plan().expect("planned");
        let found = old.check(&planned, 0.01).expect("checked");
        let new = Project::read(&THREE_RUNS.replace("feed=700", "feed=650")).expect("read");
        let whole = new.plan().expect("planned");
        let runs = kept_runs(&old, &new);
        let resumed = new.plan_from(planned[..runs].to_vec()).expect("planned");
        assert_eq!(resumed.len(), whole.len());
        for (a, b) in resumed.iter().zip(&whole) {
            assert_eq!(a.path, b.path);
        }
        let findings = kept_findings(&old, &new);
        assert_eq!(
            new.check_from(&resumed, found[..findings].to_vec(), 0.01),
            new.check(&whole, 0.01)
        );
    }
}
