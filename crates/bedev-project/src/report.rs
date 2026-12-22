//! Everything checking says of a planned project: what each run did that
//! it should not have, how much of the tool each put in the cut, where
//! the tool above its flutes went into material, how much of each run's
//! cutting meets no material, and what the last stock holds that the
//! finished part does not keep.

use bedev_math::P3;
use bedev_stock::side_by_side;
use bedev_tool::Silhouette;
use bedev_verify::{
    air, air_stretches, check_body, check_cut, check_fixtures, engagement, leftover, Air,
    AirStretches, BodyChecked, Engagement, Finding, Leftover, VerifyError,
};

use crate::nearby::Nearby;
use crate::{Fineness, Planned, Project, Stands};

/// The most places of leftover a report lists.
const LEFTOVER_PLACES: usize = 8;

/// Which parts of a report to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Checks {
    /// What [`Project::check`] finds for each run.
    pub findings: bool,
    /// How much of the tool each run puts in the cut. It costs between a
    /// fifth of what the findings cost and nearly as much.
    pub engagement: bool,
    /// Where each run takes the tool above its flutes into material,
    /// and any part of it into a fixture of the run's setup.
    pub body: bool,
    /// What the last stock holds that the finished part does not keep.
    /// It is measured once for the project, in about a twentieth of a
    /// second.
    pub leftover: bool,
    /// How much of each run's cutting meets no material in the stock the
    /// runs before left. It costs about what the engagement costs.
    pub air: bool,
}

impl Checks {
    /// Every part.
    pub const ALL: Checks = Checks {
        findings: true,
        engagement: true,
        body: true,
        leftover: true,
        air: true,
    };

    /// No part. With one or two fields set, the parts a caller wants
    /// first.
    pub const NONE: Checks = Checks {
        findings: false,
        engagement: false,
        body: false,
        leftover: false,
        air: false,
    };
}

/// What checking says of one run. A part that was not asked for is
/// `None`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RunReport {
    /// What the run did that it should not have, as [`Project::check`]
    /// gives it.
    pub findings: Option<Vec<Finding>>,
    /// The most of the tool the run put in the cut, along its axis and
    /// across its travel, each with the step it happened on.
    pub engagement: Option<Engagement>,
    /// Where the tool above its flutes went into material, where any
    /// part of it went into a fixture of the run's setup, by the
    /// fixture's place among the setup's, and the parts of it the tool
    /// does not state, which could not be judged.
    pub body: Option<BodyChecked>,
}

/// What checking says of a planned project.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// How finely it looked: every part of it, kept or made.
    pub fineness: Fineness,
    /// One for each run that has a path, in the runs' order.
    pub runs: Vec<RunReport>,
    /// What the stock holds after the last path that the finished part
    /// does not keep. `None` when it was not asked for.
    pub leftover: Option<Leftover>,
    /// Each place the leftover lists, in their order, with the surface
    /// it stands on, how thick it stands along that surface's normal and
    /// why it was left. `None` when the leftover was not asked for.
    pub stands: Option<Vec<Stands>>,
    /// How much of each run's cutting meets no material, one for each
    /// run that has a path, in the runs' order: the stock is the one the
    /// runs before left, and what meets none is said to within how
    /// finely the report looked. `None` when it was not asked for.
    pub air: Option<Vec<Air>>,
}

/// One part of a report to make, with the run it is of.
enum Work {
    Findings(usize),
    Engagement(usize),
    Body(usize),
    Air(usize),
    Leftover,
}

/// What a piece of [`Work`] gave.
enum Did {
    Findings(usize, Vec<Finding>),
    Engagement(usize, Engagement),
    Body(usize, BodyChecked),
    Air(Air),
    Leftover(Leftover, Vec<Stands>),
}

impl Project {
    /// Checks every run's path and reports the parts `checks` asks for.
    /// Nothing shallower than `tolerance`, in millimetres, is reported.
    pub fn report(
        &self,
        planned: &[Planned],
        checks: Checks,
        tolerance: f64,
    ) -> Result<Report, VerifyError> {
        self.report_from(planned, Vec::new(), checks, tolerance)
    }

    /// Reports as [`Project::report`] does, keeping what is already
    /// known. `kept` is what a report gave, at the same tolerance, for
    /// the first runs of a project whose stock, surfaces and first runs
    /// are still what they were: as many as [`crate::kept_findings`]
    /// counts, or fewer. A part of a kept run that is there is kept as it
    /// is, and one that is not there is made if `checks` asks for it. So
    /// a report made of some parts is completed by giving all of it back
    /// with the parts still wanted. The leftover is of the whole project
    /// and is never kept, and neither is what cuts air.
    pub fn report_from(
        &self,
        planned: &[Planned],
        mut kept: Vec<RunReport>,
        checks: Checks,
        tolerance: f64,
    ) -> Result<Report, VerifyError> {
        if !(tolerance.is_finite() && tolerance > 0.0) {
            return Err(VerifyError::Tolerance);
        }
        let nearby = Nearby::new(self);
        let part = |p: P3| nearby.finished(p);
        let count = self.runs.len().min(planned.len());
        kept.truncate(count);
        kept.resize_with(count, RunReport::default);
        let blank = self.stock().map_err(VerifyError::Stock)?;
        // Each part of each run still wanted is a piece of work of its
        // own: what one finds does not depend on another.
        let mut work = Vec::new();
        for (i, report) in kept.iter().enumerate() {
            if checks.findings && report.findings.is_none() {
                work.push(Work::Findings(i));
            }
            if checks.engagement && report.engagement.is_none() {
                work.push(Work::Engagement(i));
            }
            if checks.body && report.body.is_none() {
                work.push(Work::Body(i));
            }
        }
        if checks.air {
            work.extend((0..count).map(Work::Air));
        }
        if checks.leftover {
            work.push(Work::Leftover);
        }
        let did = side_by_side(work.len(), |n| {
            let of = |i: usize| {
                let before = i.checked_sub(1).map_or(&blank, |last| &planned[last].after);
                let tool = Silhouette::of(&self.tools[self.runs[i].tool].tool);
                (before, &planned[i], tool)
            };
            Ok(match work[n] {
                Work::Findings(i) => {
                    let (before, cut, tool) = of(i);
                    let (after, path) = (&cut.after, &cut.path);
                    Did::Findings(i, check_cut(&part, before, after, &tool, path, tolerance)?)
                }
                Work::Engagement(i) => {
                    let (before, cut, tool) = of(i);
                    Did::Engagement(i, engagement(before, &tool, &cut.path)?)
                }
                Work::Body(i) => {
                    let (before, cut, tool) = of(i);
                    let mut body = check_body(&part, before, &tool, &cut.path, tolerance)?;
                    let fixtures = self.setups[self.runs[i].setup].solids();
                    let held = check_fixtures(&fixtures, &tool, &cut.path, tolerance)?;
                    if !held.is_empty() {
                        body.touches.extend(held);
                        body.touches
                            .sort_by_key(|touch| (touch.step, touch.part, touch.into));
                    }
                    Did::Body(i, body)
                }
                Work::Air(i) => {
                    let (before, cut, tool) = of(i);
                    Did::Air(air(before, &tool, &cut.path, tolerance)?)
                }
                Work::Leftover => {
                    let last = planned.last().map_or(&blank, |last| &last.after);
                    let left = leftover(&part, last, tolerance, LEFTOVER_PLACES)?;
                    let stands = left.places.iter();
                    let stands = stands.map(|place| self.stands(last, place, tolerance));
                    Did::Leftover(left.clone(), stands.collect())
                }
            })
        });
        // The first that went wrong, in the runs' order, is what is said.
        let (mut left, mut stands) = (None, None);
        let mut in_air = Vec::with_capacity(count);
        for did in did {
            match did? {
                Did::Findings(i, found) => kept[i].findings = Some(found),
                Did::Engagement(i, found) => kept[i].engagement = Some(found),
                Did::Body(i, found) => kept[i].body = Some(found),
                // Asked for in the runs' order, and given in it.
                Did::Air(found) => in_air.push(found),
                Did::Leftover(found, on) => (left, stands) = (Some(found), Some(on)),
            }
        }
        Ok(Report {
            fineness: Fineness::of(&blank, tolerance),
            runs: kept,
            leftover: left,
            stands,
            air: checks.air.then_some(in_air),
        })
    }

    /// How much of one run's cutting meets no material, as a report's
    /// `air` says it, with every stretch of it. `run` is the run's place
    /// among the project's, and the stock is the one the paths before
    /// its own left. Nothing where the run has no path.
    pub fn air_of(
        &self,
        planned: &[Planned],
        run: usize,
        tolerance: f64,
    ) -> Result<Option<AirStretches>, VerifyError> {
        if !(tolerance.is_finite() && tolerance > 0.0) {
            return Err(VerifyError::Tolerance);
        }
        if run >= self.runs.len().min(planned.len()) {
            return Ok(None);
        }
        let blank;
        let before = match run.checked_sub(1) {
            Some(last) => &planned[last].after,
            None => {
                blank = self.stock().map_err(VerifyError::Stock)?;
                &blank
            }
        };
        let tool = Silhouette::of(&self.tools[self.runs[run].tool].tool);
        air_stretches(before, &tool, &planned[run].path, tolerance).map(Some)
    }

    /// How much of each run's cutting meets no material, with every
    /// stretch of it: one for each run that has a path, in the runs'
    /// order, each what [`Project::air_of`] gives. `kept` is what this
    /// gave, at the same tolerance, for the first runs of a project
    /// whose stock and first runs are still what they were: as many as
    /// [`crate::kept_runs`] counts, or fewer. Those are kept as they
    /// are, and only the rest are made.
    pub fn air_from(
        &self,
        planned: &[Planned],
        mut kept: Vec<AirStretches>,
        tolerance: f64,
    ) -> Result<Vec<AirStretches>, VerifyError> {
        if !(tolerance.is_finite() && tolerance > 0.0) {
            return Err(VerifyError::Tolerance);
        }
        let count = self.runs.len().min(planned.len());
        kept.truncate(count);
        let from = kept.len();
        let made = side_by_side(count - from, |n| self.air_of(planned, from + n, tolerance));
        for made in made {
            // Each of these runs has a path.
            kept.extend(made?);
        }
        Ok(kept)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedev_verify::{BodyPart, Touched};

    /// A pocket 6 deep cut in two levels and then a face over the block,
    /// with a tool whose flutes are 4 long under a shank 2 wider.
    const DEEP: &str = "\
units mm
stock Box(w=36, l=36, h=12, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0, flute_len=4, shank_dia=12)
tool T2 Endmill(dia=10.0)
setup Top(offset=G54, sits=0 0 0)
frame Deep(origin=0 0 -6, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deep
    10 10
    26 10
    26 26
    10 26
)
surface Floor Region(loop=Rim)
frame Skim(origin=0 0 -1, normal=0 0 1, u=1 0 0)
curve Edge Loop(frame=Skim
    0 0
    36 0
    36 36
    0 36
)
surface Deck Region(loop=Edge)
run Pocket(setup=Top, tool=T1, floor=Floor, stepover=4.0, direction=climb,
           stepdown=3, entry=plunge, feed=800, plunge=300, lift=5, spindle=3000,
           coolant=on)
run Face(setup=Top, tool=T2, on=Deck, stepover=8.0, stepdown=1,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

    fn planned() -> (Project, Vec<Planned>) {
        let project = Project::read(DEEP).expect("read");
        let planned = project.plan().expect("planned");
        (project, planned)
    }

    #[test]
    fn a_report_holds_the_parts_asked_for_and_no_other() {
        let (project, planned) = planned();
        let none = project
            .report(&planned, Checks::NONE, 0.01)
            .expect("reported");
        assert_eq!(none.runs, vec![RunReport::default(); 2]);
        assert_eq!(none.leftover, None);
        assert_eq!(none.air, None);
        let all = project
            .report(&planned, Checks::ALL, 0.01)
            .expect("reported");
        assert_eq!(all.runs.len(), 2);
        // The findings are the ones checking gives.
        let found = project.check(&planned, 0.01).expect("checked");
        for (run, found) in all.runs.iter().zip(found) {
            assert_eq!(run.findings, Some(found));
        }
        for part in [
            Checks {
                findings: true,
                ..Checks::NONE
            },
            Checks {
                engagement: true,
                ..Checks::NONE
            },
            Checks {
                body: true,
                ..Checks::NONE
            },
            Checks {
                leftover: true,
                ..Checks::NONE
            },
            Checks {
                air: true,
                ..Checks::NONE
            },
        ] {
            let one = project.report(&planned, part, 0.01).expect("reported");
            assert_eq!(one.leftover.is_some(), part.leftover);
            for (run, whole) in one.runs.iter().zip(&all.runs) {
                assert_eq!(
                    run.findings,
                    whole.findings.clone().filter(|_| part.findings)
                );
                assert_eq!(run.engagement, whole.engagement.filter(|_| part.engagement));
                assert_eq!(run.body, whole.body.clone().filter(|_| part.body));
            }
            assert_eq!(one.leftover, all.leftover.clone().filter(|_| part.leftover));
            assert_eq!(one.stands, all.stands.clone().filter(|_| part.leftover));
            assert_eq!(one.air, all.air.clone().filter(|_| part.air));
        }
        assert_eq!(
            project.report(&planned, Checks::ALL, 0.0),
            Err(VerifyError::Tolerance)
        );
    }

    #[test]
    fn a_report_says_what_the_tool_met_what_its_shank_touched_and_what_is_left() {
        let (project, planned) = planned();
        let all = project
            .report(&planned, Checks::ALL, 0.01)
            .expect("reported");
        let (pocket, face) = (&all.runs[0], &all.runs[1]);
        // Two levels of 3 with flutes 4 long, and the tool's whole width
        // coming down.
        let met = pocket.engagement.expect("measured");
        let (axial, radial) = (met.axial.expect("met"), met.radial.expect("met"));
        assert!(axial.amount > 2.0 && axial.amount <= 4.0, "{axial:?}");
        assert!((radial.amount - 10.0).abs() < 1e-9, "{radial:?}");
        assert_eq!(met.flute_length, Some(4.0));
        // On the second level the shank, 1 proud of the flutes, goes
        // into the walls the first level left.
        let body = pocket.body.as_ref().expect("checked");
        assert!(!body.touches.is_empty());
        for touch in &body.touches {
            assert_eq!(touch.part, BodyPart::Shank);
            assert!(touch.depth > 0.01 && touch.depth <= 1.0 + 1e-9, "{touch}");
            assert!(touch.step < planned[0].path.steps.len());
        }
        assert!(body.touches.iter().any(|t| t.into == Touched::Stock));
        assert_eq!(body.unjudged, [BodyPart::Holder]);
        // The other tool states neither, and touches nothing it states.
        let body = face.body.as_ref().expect("checked");
        assert_eq!(body.touches, []);
        assert_eq!(body.unjudged, [BodyPart::Shank, BodyPart::Holder]);
        // A round tool leaves the pocket's four corners.
        let left = all.leftover.expect("measured");
        assert!(left.cells > 0 && left.volume > 0.0);
        let deepest = left.deepest.expect("something stands");
        let corner = 5.0 * (2.0_f64.sqrt() - 1.0);
        assert!((deepest.thickness - corner).abs() < 0.05, "{deepest}");
    }

    #[test]
    fn a_report_says_how_much_of_each_run_cuts_air() {
        let (project, planned) = planned();
        let asked = Checks {
            air: true,
            ..Checks::NONE
        };
        let report = project.report(&planned, asked, 0.01).expect("reported");
        let air = report.air.expect("measured");
        let (pocket, face) = (air[0], air[1]);
        // The pocket comes down to the blank from its lift at each
        // level, and cuts air nowhere else.
        assert!(pocket.cuts.length > 50.0, "{pocket:?}");
        assert!(pocket.air.length > 0.0 && pocket.air.length < 0.25 * pocket.cuts.length);
        // The face goes over the pocket, which is 16 across of the
        // blank's 36, and out past the blank's edges.
        assert!(face.air.length > 0.2 * face.cuts.length, "{face:?}");
        assert!(face.air.length < 0.8 * face.cuts.length, "{face:?}");
        let longest = face.longest.expect("some air");
        assert!(longest.first <= longest.last && longest.last < planned[1].path.steps.len());
        assert!(longest.travel.length <= face.air.length);
        for found in [pocket, face] {
            assert!(found.air.minutes <= found.cuts.minutes);
        }
        // Every stretch of each is given, the report's longest among
        // them, one run at a time or all together.
        let all = project.air_from(&planned, Vec::new(), 0.01).expect("air");
        assert_eq!(all.len(), 2);
        for (i, (found, said)) in all.iter().zip(&air).enumerate() {
            assert_eq!(found.air, *said);
            assert_eq!(project.air_of(&planned, i, 0.01), Ok(Some(found.clone())));
            let longest = said.longest.expect("some air");
            assert!(found.stretches.contains(&longest));
            let length: f64 = found.stretches.iter().map(|s| s.travel.length).sum();
            assert!((length - said.air.length).abs() < 1e-9);
            for pair in found.stretches.windows(2) {
                assert!(pair[0].last <= pair[1].first, "{pair:?}");
            }
        }
        assert!(all[1].stretches.len() > 1, "{:?}", all[1]);
        assert_eq!(project.air_of(&planned, 2, 0.01), Ok(None));
        assert_eq!(project.air_of(&planned[..1], 1, 0.01), Ok(None));
        assert_eq!(
            project.air_of(&planned, 0, 0.0),
            Err(VerifyError::Tolerance)
        );
        // What is kept is kept as it is given, and the rest made.
        let mut marked = all[..1].to_vec();
        marked[0].stretches.clear();
        let from = project
            .air_from(&planned, marked.clone(), 0.01)
            .expect("air");
        assert_eq!(from, [marked[0].clone(), all[1].clone()]);
        let fewer = project
            .air_from(&planned[..1], all.clone(), 0.01)
            .expect("air");
        assert_eq!(fewer, all[..1]);
        // The same paths through the stock they left cut nothing but air.
        let after = &planned[1].after;
        let tool = Silhouette::of(&project.tools[project.runs[1].tool].tool);
        let again = bedev_verify::air(after, &tool, &planned[1].path, 0.01).expect("air");
        assert_eq!(again.air, again.cuts);
    }

    #[test]
    fn a_report_from_what_was_kept_is_the_report_from_nothing() {
        let (project, planned) = planned();
        let all = project
            .report(&planned, Checks::ALL, 0.01)
            .expect("reported");
        let from = project
            .report_from(&planned, all.runs[..1].to_vec(), Checks::ALL, 0.01)
            .expect("reported");
        assert_eq!(from, all);
        // The parts made first are kept and the rest are made.
        let first = Checks {
            findings: true,
            body: true,
            ..Checks::NONE
        };
        let cheap = project.report(&planned, first, 0.01).expect("reported");
        let whole = project
            .report_from(&planned, cheap.runs.clone(), Checks::ALL, 0.01)
            .expect("reported");
        assert_eq!(whole, all);
        // What is kept is kept as it is given, asked for again or not.
        let mut marked = cheap.runs.clone();
        marked[0].findings = Some(vec![Finding::Grew {
            at: P3::new(1.0, 2.0, 3.0),
        }]);
        let asked = Checks {
            findings: true,
            ..Checks::NONE
        };
        let from = project
            .report_from(&planned, marked.clone(), asked, 0.01)
            .expect("reported");
        assert_eq!(from.runs, marked);
        // No more is kept than there are paths, and fewer paths than
        // runs are reported as far as they go.
        let from = project
            .report_from(&planned[..1], all.runs.clone(), Checks::ALL, 0.01)
            .expect("reported");
        assert_eq!(from.runs, all.runs[..1]);
        assert_ne!(from.leftover, all.leftover);
    }
}
