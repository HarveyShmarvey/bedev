//! The turns of the part between a setup's runs, held against what
//! holds the part.
//!
//! A turn is no step of any path: the machine's own lines take the tool
//! clear, and the part turns under it. Where the machine states where
//! its slides stand then, the tool is followed through the turn as the
//! part sees it, against the setup's fixtures, which turn with the part.

use std::collections::BTreeMap;

use bedev_machine::Orbit;
use bedev_math::{Said, P3};
use bedev_path::{Motion, Path, SetupId, Step, ToolId};
use bedev_tool::Silhouette;
use bedev_verify::{check_fixtures, BodyPart, Touched, VerifyError};

use crate::{Program, Project};

/// A part of a tool in a fixture while the part turns between two runs,
/// or to where the program ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurnTouch {
    /// The run the turn is of, by its place among the project's: the
    /// run it is written before, or the last run of a program that the
    /// turn ends.
    pub run: usize,
    /// Whether it is the turn that ends the program, and not the one
    /// written before the run.
    pub ends: bool,
    pub part: BodyPart,
    /// The fixture, by its place among those of the run's setup.
    pub fixture: usize,
    /// How far inside the fixture the deepest point of the tool's part
    /// goes at any time of the turn, in millimetres.
    pub depth: f64,
    /// That point, in the part's frame, as nearly as it was found.
    pub at: P3,
}

impl Project {
    /// Follows every turn of a setup's program that is no step of a
    /// path, the one written before each run and the one that ends the
    /// program, with every part the turn's tool states, and reports
    /// where one went into a fixture of the setup. At most one is given
    /// for a turn, a part of the tool and a fixture: the deepest.
    /// Nothing shallower than `tolerance`, in millimetres, is reported.
    ///
    /// A turn is followed only where the program gives its poses: where
    /// the machine states `orbit_at`, the tools state `gauge_len` and
    /// the joints are known to turn from somewhere. What could not be
    /// followed is among the program's warnings.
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
        let before = program.runs.clone().zip(&program.orbits);
        let ending = program
            .runs
            .clone()
            .last()
            .map(|run| (run, &program.orbit_ends));
        let turns = before
            .map(|(run, orbit)| (run, false, orbit))
            .chain(ending.map(|(run, orbit)| (run, true, orbit)));
        let mut found = Vec::new();
        for (run, ends, orbit) in turns {
            let Orbit::Followed(poses) = orbit else {
                continue;
            };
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
                        part,
                        fixture,
                        depth,
                        at,
                    }),
            );
        }
        Ok(found)
    }

    /// What a touch made while the part turns says, with the fixture by
    /// its name.
    pub fn turn_touch_said(&self, touch: &TurnTouch) -> String {
        let fixture = self
            .runs
            .get(touch.run)
            .and_then(|run| self.setups[run.setup].fixtures.get(touch.fixture));
        let turn = if touch.ends {
            "the turn that ends the program"
        } else {
            "the turn before the run"
        };
        format!(
            "{turn} takes the tool's {} {:.3} mm into fixture `{}` at ({:.3}, {:.3}, {:.3})",
            touch.part,
            Said(touch.depth),
            fixture.map_or("", |fixture| fixture.name.as_str()),
            Said(touch.at.x),
            Said(touch.at.y),
            Said(touch.at.z)
        )
    }
}
