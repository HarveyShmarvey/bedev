//! What holds the part in a setup: solids a tool must not touch, which
//! nothing cuts.

use bedev_math::{Said, P3, V3};
use bedev_stock::{Blank, Inside};
use bedev_verify::{Solid, Touch, TouchStretch, Touched};

use crate::nearby::Nearby;
use crate::sound::SAME;
use crate::{PlanError, Project, Setup, Why};

/// A solid that holds the part in a setup, or stands by it there: a jaw
/// of a vice, a chuck, a clamp, a plate, the table. It is no part of the
/// stock: no path cuts it and no path is planned round it. Checking
/// finds a tool that touches it.
#[derive(Debug, Clone, PartialEq)]
pub struct Fixture {
    pub name: String,
    /// The line it is declared on, from one.
    pub line: usize,
    /// Its shape, written as a blank's is, in its setup's frame: the
    /// part's origin and the machine's directions with every joint at
    /// nothing. So it stands square to the machine however the setup
    /// turns the part, and where a joint turns the part it turns with
    /// it.
    pub shape: Blank,
}

impl Setup {
    /// A fixture's solid in the part's frame.
    fn solid(&self, fixture: &Fixture) -> Solid {
        // The machine's three directions, in the part's frame.
        let axes = match &self.turned {
            None => [V3::X, V3::Y, V3::Z],
            Some(turned) => [V3::X, V3::Y, V3::Z].map(|v| turned.on_part(v)),
        };
        Solid::placed(&fixture.shape, axes)
    }

    /// The setup's fixtures as solids in the part's frame, in their
    /// order.
    pub fn solids(&self) -> Vec<Solid> {
        self.fixtures.iter().map(|f| self.solid(f)).collect()
    }
}

impl Project {
    /// The `index`th fixture the text declares, counted down the text
    /// from nought, with the place of its setup among the project's.
    pub fn fixture(&self, index: usize) -> Option<(usize, &Fixture)> {
        let setups = self.setups.iter().enumerate();
        let mut all: Vec<(usize, &Fixture)> = setups
            .flat_map(|(at, setup)| setup.fixtures.iter().map(move |f| (at, f)))
            .collect();
        all.sort_by_key(|(_, fixture)| fixture.line);
        all.get(index).copied()
    }

    /// Refuses a fixture that stands where the part is, by the
    /// fixture's line: one that goes into the finished part, in any
    /// setup, and one of the setup the first run is cut in that goes
    /// into the blank, which is the stock that setup begins with. A
    /// fixture of a later setup may stand where the blank was and
    /// earlier runs cut it away, and what the stock holds there then is
    /// not asked.
    ///
    /// The blank is asked exactly. The finished part is asked at the
    /// centres of the stock's cells, so a fixture that goes less than a
    /// cell into it can pass.
    pub(crate) fn fixtures_stand_clear(&self) -> Result<(), PlanError> {
        if self.setups.iter().all(|setup| setup.fixtures.is_empty()) {
            return Ok(());
        }
        let fail = |fixture: &Fixture, why: Why| PlanError {
            line: fixture.line,
            why,
        };
        let begins = self.runs.first().map(|run| run.setup);
        let blank = Solid::placed(&self.stock, [V3::X, V3::Y, V3::Z]);
        let stock = self.stock().map_err(|e| PlanError {
            line: 0,
            why: Why::Stock(e),
        })?;
        let part = Nearby::new(self);
        for (at, setup) in self.setups.iter().enumerate() {
            for fixture in &setup.fixtures {
                let solid = setup.solid(fixture);
                if begins == Some(at) {
                    if let Some((depth, at)) = blank.depth_of(&solid, SAME) {
                        let why = Why::FixtureInBlank {
                            fixture: fixture.name.clone(),
                            setup: setup.name.clone(),
                            depth,
                            at,
                        };
                        return Err(fail(fixture, why));
                    }
                }
                // The deepest cell centre that is inside both.
                let mut deepest: Option<(f64, P3)> = None;
                let mut keep = |centre: P3, in_fixture: f64| {
                    let depth = in_fixture.min(-part.finished(centre));
                    if depth > SAME && deepest.is_none_or(|(most, _)| depth > most) {
                        deepest = Some((depth, centre));
                    }
                };
                stock.material_inside(&|p| solid.distance(p), &mut |inside| match inside {
                    Inside::Cell { centre, solid, .. } => keep(centre, -solid),
                    Inside::Cube { min, cells } => {
                        // One cell of the cube says that it is there.
                        let middle = min.map(|m| m + cells / 2);
                        let centre = stock.cell_centre(middle[0], middle[1], middle[2]);
                        keep(centre, -solid.distance(centre));
                    }
                });
                if let Some((depth, at)) = deepest {
                    let why = Why::FixtureInPart {
                        fixture: fixture.name.clone(),
                        depth,
                        at,
                    };
                    return Err(fail(fixture, why));
                }
            }
        }
        Ok(())
    }

    /// What a touch of a run says, as [`Touch`] says it, with a fixture
    /// by its name. `run` is the run's place among the project's.
    pub fn touch_said(&self, run: usize, touch: &Touch) -> String {
        let fixture = match touch.into {
            Touched::Fixture(at) => self
                .runs
                .get(run)
                .and_then(|run| self.setups[run.setup].fixtures.get(at)),
            _ => None,
        };
        match fixture {
            Some(fixture) => format!(
                "step {} takes the tool's {} {:.3} mm into fixture `{}` at ({:.3}, {:.3}, {:.3})",
                touch.step,
                touch.part,
                Said(touch.depth),
                fixture.name,
                Said(touch.at.x),
                Said(touch.at.y),
                Said(touch.at.z)
            ),
            None => touch.to_string(),
        }
    }

    /// What a stretch of a run's touches says, as [`TouchStretch`] says
    /// it, with a fixture by its name: one step as
    /// [`Project::touch_said`] says its touch. `run` is the run's place
    /// among the project's.
    pub fn touches_said(&self, run: usize, stretch: &TouchStretch) -> String {
        if stretch.first == stretch.last {
            return self.touch_said(run, &stretch.deepest);
        }
        let fixture = match stretch.deepest.into {
            Touched::Fixture(at) => self
                .runs
                .get(run)
                .and_then(|run| self.setups[run.setup].fixtures.get(at)),
            _ => None,
        };
        match fixture {
            Some(fixture) => stretch.said_into(&format!("fixture `{}`", fixture.name)),
            None => stretch.to_string(),
        }
    }
}
