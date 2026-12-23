//! The turns of the part between a setup's runs, held against what
//! holds the part.
//!
//! A turn is no step of any path: the machine's own lines take the tool
//! clear, and the part turns under it. Where the machine states where
//! its slides stand then, the tool is followed through the turn as the
//! part sees it, against the setup's fixtures, which turn with the part.
//!
//! So are the moves of the tool to there from the end of a run, and from
//! there to the first pose of the next: they are no step of a path
//! either, and may take the tool through what holds the part.

use std::collections::BTreeMap;

use bedev_machine::{Orbit, Reposition};
use bedev_math::{Said, P3};
use bedev_path::{Motion, Path, Pose, SetupId, Step, ToolId};
use bedev_tool::Silhouette;
use bedev_verify::{check_fixtures, BodyPart, Touched, VerifyError};

use crate::{Program, Project};

/// What is made while a tool is between the paths of two runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum During {
    /// The part turns, and the tool stands where the machine says.
    Turn,
    /// The tool goes across to the run's first pose, before it comes to
    /// it.
    Across,
    /// The tool comes to the run's first pose.
    ToFirst,
    /// The tool is taken clear of the run's last pose.
    Clear,
}

/// A part of a tool in a fixture between the paths of two runs, or
/// before a program's first or after its last: while the part turns, or
/// while the tool goes to or from where it stands for a turn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurnTouch {
    /// The run the turn or the move is of, by its place among the
    /// project's: the run it is made before, the run the tool is taken
    /// clear of, or the last run of a program that the turn ends.
    pub run: usize,
    /// Whether it is made after the run's path, as the turn that ends
    /// the program is and the move that takes the tool clear, and not
    /// before it.
    pub ends: bool,
    /// What is made as the tool touches.
    pub during: During,
    pub part: BodyPart,
    /// The fixture, by its place among those of the run's setup.
    pub fixture: usize,
    /// How far inside the fixture the deepest point of the tool's part
    /// goes at any time of the turn or the move, in millimetres.
    pub depth: f64,
    /// That point, in the part's frame, as nearly as it was found.
    pub at: P3,
}

impl Project {
    /// Follows every turn of a setup's program that is no step of a
    /// path, the one written before each run and the one that ends the
    /// program, with every part the turn's tool states, and reports
    /// where one went into a fixture of the setup; and with them the
    /// moves of the tool to each run's first pose and from its last. At
    /// most one is given for a turn or a move, a part of the tool and a
    /// fixture: the deepest. Nothing shallower than `tolerance`, in
    /// millimetres, is reported. They are given run by run, each run's
    /// in the order they are made.
    ///
    /// A turn or a move is followed only where the program gives its
    /// poses: where the machine states `orbit_at`, the tools state
    /// `gauge_len` and where it begins is known. What could not be
    /// followed is among the program's warnings, but on a machine with
    /// no joint that turns and no `orbit_at`, where nothing is.
    pub fn turn_touches(
        &self,
        program: &Program,
        tolerance: f64,
    ) -> Result<Vec<TurnTouch>, VerifyError> {
        if !(tolerance.is_finite() && tolerance > 0.0) {
            return Err(VerifyError::Tolerance);
        }
        let setup = &self.setups[program.setup];
        let fixtures = setup.solids();
        if fixtures.is_empty() {
            return Ok(Vec::new());
        }
        fn turned(orbit: &Orbit) -> &[Pose] {
            match orbit {
                Orbit::Followed(poses) => poses,
                _ => &[],
            }
        }
        fn gone(made: &Reposition) -> &[Pose] {
            match made {
                Reposition::Followed(poses) => poses,
                _ => &[],
            }
        }
        let last = program.runs.clone().last();
        let each = program.runs.clone().zip(&program.orbits);
        let made = each
            .zip(&program.repositions)
            .flat_map(|((run, orbit), of)| {
                let ending = (Some(run) == last).then_some(&program.orbit_ends);
                [
                    (run, false, During::Turn, turned(orbit)),
                    (run, false, During::Across, gone(&of.across)),
                    (run, false, During::ToFirst, gone(&of.to_first)),
                    (run, true, During::Clear, gone(&of.clear)),
                    (run, true, During::Turn, ending.map_or(&[][..], turned)),
                ]
            });
        let mut found = Vec::new();
        for (run, ends, during, poses) in made.filter(|made| !made.3.is_empty()) {
            let told = &self.runs[run];
            let tool = Silhouette::of(&self.tools[told.tool].tool);
            let path = Path {
                setup: SetupId(told.setup as u32),
                tool: ToolId(told.tool as u32),
                steps: poses
                    .iter()
                    .map(|pose| Step {
                        pose: setup.on_part(pose),
                        motion: Motion::Reposition,
                    })
                    .collect(),
            };
            let mut deepest: BTreeMap<(BodyPart, usize), (f64, P3)> = BTreeMap::new();
            for touch in check_fixtures(&fixtures, &tool, &path, tolerance)? {
                let Touched::Fixture(fixture) = touch.into else {
                    continue;
                };
                let kept = deepest
                    .entry((touch.part, fixture))
                    .or_insert((touch.depth, touch.at));
                if touch.depth > kept.0 {
                    *kept = (touch.depth, touch.at);
                }
            }
            found.extend(
                deepest
                    .into_iter()
                    .map(|((part, fixture), (depth, at))| TurnTouch {
                        run,
                        ends,
                        during,
                        part,
                        fixture,
                        depth,
                        at,
                    }),
            );
        }
        Ok(found)
    }

    /// What a touch made while the part turns, or on the way to or from
    /// where the tool stands for it, says, with the fixture by its name.
    pub fn turn_touch_said(&self, touch: &TurnTouch) -> String {
        let fixture = self
            .runs
            .get(touch.run)
            .and_then(|run| self.setups[run.setup].fixtures.get(touch.fixture));
        let made = match (touch.during, touch.ends) {
            (During::Turn, true) => "the turn that ends the program",
            (During::Turn, false) => "the turn before the run",
            (During::Across, _) => "the move across before the run",
            (During::ToFirst, _) => "the move to the run's first pose",
            (During::Clear, _) => "the move clear of the run",
        };
        format!(
            "{made} takes the tool's {} {:.3} mm into fixture `{}` at ({:.3}, {:.3}, {:.3})",
            touch.part,
            Said(touch.depth),
            fixture.map_or("", |fixture| fixture.name.as_str()),
            Said(touch.at.x),
            Said(touch.at.y),
            Said(touch.at.z)
        )
    }
}
