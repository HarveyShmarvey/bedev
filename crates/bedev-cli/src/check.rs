//! What checking says of a project, gathered once and said two ways: as
//! the lines `emit` and `check` print, and as `check --json`'s document.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;

use bedev_math::{snap, P3};
use bedev_project::{
    During, Fineness, Line, PathTime, Program, Project, Report, Stands, Time, ToolChange,
    TurnTouch, Warning, WhyLeft,
};
use bedev_verify::{
    Air, AirStretch, AirStretches, BodyPart, Engagement, Finding, Leftover, Standing, Touch,
    TouchStretch, Touched, VerifyError,
};

use crate::listed;

/// The version `check --json` says its document is written in. It is
/// another whenever a field is taken away, renamed or means something
/// else; a field put in leaves it as it is.
pub const JSON_VERSION: usize = 1;

/// What was found: by a path's cutting and repositioning, by a part of
/// its tool going where it must not, or by a part of a tool going into
/// a fixture between two runs, while the part turns or the tool goes to
/// or from where it stands for that.
#[derive(Debug, Clone, PartialEq)]
pub enum What {
    Path(Finding),
    Body(Touch),
    Turn(TurnTouch),
}

/// Something a run did that no program is written with unless it is
/// asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// The line the run begins on.
    pub line: usize,
    pub what: What,
    /// The name of the fixture touched, where one was.
    pub fixture: Option<String>,
    /// The sentence that says it.
    pub said: String,
    /// What the lines say in its place: a sentence for it and for the
    /// findings after it that are said with it, how many those are
    /// among them, or nothing where an earlier finding's sentence says
    /// it too. `None` where the lines say it as it is.
    pub together: Option<Option<String>>,
}

/// One part of the tool in one fixture on steps that follow one another,
/// as the lines say it.
#[derive(Debug, Clone, PartialEq)]
pub struct TouchStretched {
    /// The line the run begins on.
    pub line: usize,
    pub stretch: TouchStretch,
    /// The name of the fixture touched.
    pub fixture: String,
    /// The sentence that says it.
    pub said: String,
}

/// A place where something is left standing, with what the project says
/// of it by name.
#[derive(Debug, Clone, PartialEq)]
pub struct StandsChecked {
    pub stands: Stands,
    /// The name of the surface it stands on, where it is on one.
    pub surface: Option<String>,
    /// The line of the run that why it was left is said of, where it is
    /// said of one.
    pub line: Option<usize>,
    /// The sentence that says it.
    pub said: String,
}

/// How long one run takes in its setup's program.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunTime {
    pub time: PathTime,
    /// The turn of the part before the run, in minutes, where it is
    /// known.
    pub turn_before: Option<f64>,
    /// The turn that ends the program after its last run, in minutes,
    /// where it is known.
    pub turn_after: Option<f64>,
}

/// Something warned of, which stops no program.
#[derive(Debug, Clone, PartialEq)]
pub struct Warned {
    /// What kind of warning it is, as the document names it.
    pub kind: &'static str,
    /// The line it is said of, where it is said of one.
    pub line: Option<usize>,
    /// The setup whose program it is of, where it is of one.
    pub setup: Option<String>,
    /// Whether it is said of the machine's file and not the project's.
    pub of_machine: bool,
    /// The sentence that says it, without its line.
    pub said: String,
}

/// What checking measured of one run. A part that was not asked for is
/// `None`.
#[derive(Debug, Clone, PartialEq)]
pub struct RunChecked {
    /// The line the run begins on.
    pub line: usize,
    pub setup: String,
    pub tool: String,
    /// The word its kind of run is written with.
    pub kind: &'static str,
    /// The names of what it is pointed at.
    pub cuts: String,
    pub engagement: Option<Engagement>,
    pub air: Option<Air>,
    /// Every stretch of its cutting that meets no material, in the
    /// path's order. `None` where they were not gathered.
    pub stretches: Option<Vec<AirStretch>>,
    /// `None` for a run no program holds.
    pub time: Option<RunTime>,
}

/// A setup's program, as far as it is said without being written.
#[derive(Debug, Clone, PartialEq)]
pub struct SetupChecked {
    pub setup: String,
    pub time: Time,
}

/// Everything checking says of a planned project and its programs.
#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    pub fineness: Fineness,
    pub found: Vec<Found>,
    /// The touches of fixtures, gathered as the lines say them.
    pub touch_stretches: Vec<TouchStretched>,
    pub warned: Vec<Warned>,
    /// What is left standing. `None` when it was not asked for.
    pub leftover: Option<Leftover>,
    /// Each place the leftover lists, in their order, with the surface
    /// it stands on. `None` when the leftover was not asked for.
    pub stands: Option<Vec<StandsChecked>>,
    pub runs: Vec<RunChecked>,
    /// One for each program, in the programs' order.
    pub setups: Vec<SetupChecked>,
}

impl Checked {
    /// Gathers what a report of a project's runs and the programs
    /// written for them say, with what the turns of the part between
    /// the runs of each program touch, judged as finely as the report.
    pub fn of(
        project: &Project,
        report: &Report,
        programs: &[Program],
    ) -> Result<Checked, VerifyError> {
        let mut found = Vec::new();
        let mut touch_stretches = Vec::new();
        let mut warned = Vec::new();
        // Each run's time, from the program that holds it.
        let mut times: BTreeMap<usize, RunTime> = BTreeMap::new();
        for program in programs {
            let steps = program.times.iter().zip(&program.step_times);
            for (run, (time, steps)) in program.runs.clone().zip(steps) {
                let time = RunTime {
                    time: *time,
                    turn_before: steps.turn_before,
                    turn_after: steps.turn_after,
                };
                times.insert(run, time);
            }
        }
        // What each run's turns touch: the one written before it, and
        // for the last of a program the one that ends it.
        let mut turned: BTreeMap<usize, Vec<TurnTouch>> = BTreeMap::new();
        for program in programs {
            for touch in project.turn_touches(program, report.fineness.tolerance)? {
                turned.entry(touch.run).or_default().push(touch);
            }
        }
        let turn_found = |line: usize, touch: &TurnTouch| {
            let fixtures = &project.setups[project.runs[touch.run].setup].fixtures;
            Found {
                line,
                what: What::Turn(*touch),
                fixture: fixtures.get(touch.fixture).map(|f| f.name.clone()),
                said: project.turn_touch_said(touch),
                together: None,
            }
        };
        let mut runs = Vec::new();
        // The parts of each tool that no run could judge, by the tool's
        // place among the project's.
        let mut unjudged: BTreeMap<usize, BTreeSet<BodyPart>> = BTreeMap::new();
        for (i, (run, checked)) in project.runs.iter().zip(&report.runs).enumerate() {
            let turns = turned.get(&i).map_or(&[][..], |turns| &turns[..]);
            for touch in turns.iter().filter(|touch| !touch.ends) {
                found.push(turn_found(run.line, touch));
            }
            for finding in checked.findings.iter().flatten() {
                found.push(Found {
                    line: run.line,
                    what: What::Path(*finding),
                    fixture: None,
                    said: finding.to_string(),
                    together: None,
                });
            }
            if let Some(body) = &checked.body {
                // A fixture touched on steps that follow one another is
                // said once, where the first of them stands.
                let stretches = body.stretches();
                for stretch in &stretches {
                    let Touched::Fixture(at) = stretch.deepest.into else {
                        continue;
                    };
                    let Some(fixture) = project.setups[run.setup].fixtures.get(at) else {
                        continue;
                    };
                    touch_stretches.push(TouchStretched {
                        line: run.line,
                        stretch: *stretch,
                        fixture: fixture.name.clone(),
                        said: project.touches_said(i, stretch),
                    });
                }
                for touch in &body.touches {
                    let fixture = match touch.into {
                        Touched::Fixture(at) => project.setups[run.setup].fixtures.get(at),
                        Touched::Stock | Touched::FinishedPart => None,
                    };
                    let of = |stretch: &&TouchStretch| {
                        let deepest = &stretch.deepest;
                        (deepest.part, deepest.into) == (touch.part, touch.into)
                            && (stretch.first..=stretch.last).contains(&touch.step)
                    };
                    let stretch = stretches.iter().find(of).filter(|stretch| {
                        matches!(touch.into, Touched::Fixture(_)) && stretch.count() > 1
                    });
                    let together = stretch.map(|stretch| {
                        (stretch.first == touch.step).then(|| project.touches_said(i, stretch))
                    });
                    found.push(Found {
                        line: run.line,
                        what: What::Body(*touch),
                        fixture: fixture.map(|fixture| fixture.name.clone()),
                        said: project.touch_said(i, touch),
                        together,
                    });
                }
                if !body.unjudged.is_empty() {
                    unjudged
                        .entry(run.tool)
                        .or_default()
                        .extend(body.unjudged.iter().copied());
                }
            }
            for touch in turns.iter().filter(|touch| touch.ends) {
                found.push(turn_found(run.line, touch));
            }
            runs.push(RunChecked {
                line: run.line,
                setup: project.setups[run.setup].name.clone(),
                tool: project.tools[run.tool].name.clone(),
                kind: run.cut.word(),
                cuts: project.cut_names(&run.cut),
                engagement: checked.engagement,
                air: report.air.as_ref().and_then(|air| air.get(i)).copied(),
                stretches: None,
                time: times.get(&i).copied(),
            });
        }
        for (tool, parts) in unjudged {
            let line = project
                .statement(Line::Tool, tool)
                .map_or(0, |s| project.statements[s].first);
            let parts: Vec<String> = parts.iter().map(BodyPart::to_string).collect();
            warned.push(Warned {
                kind: "tool_not_judged",
                line: Some(line),
                setup: None,
                of_machine: false,
                said: format!(
                    "`{}` does not state its {}, so whether that touches anything is not judged",
                    project.tools[tool].name,
                    listed(&parts)
                ),
            });
        }
        // Walls the finished part may be drawn open at, over the cells
        // that were checked.
        for unsteady in project.unsteady(report.fineness.cell) {
            let whole = unsteady.to_string();
            let line = unsteady.line;
            let said = whole.strip_prefix(&format!("line {line}: "));
            warned.push(Warned {
                kind: "unsteady_walls",
                line: Some(line),
                setup: None,
                of_machine: false,
                said: said.map_or(whole.clone(), str::to_string),
            });
        }
        // Only what is left standing is warned of: how much, and then
        // each place found, a line each.
        for said in project.left_said(report) {
            warned.push(Warned {
                kind: "leftover",
                line: None,
                setup: None,
                of_machine: false,
                said,
            });
        }
        // What rests on where each setup is on the machine.
        for program in programs {
            for warning in &program.warnings {
                let (kind, line, setup) = match warning {
                    Warning::Sits { line, setup, .. } => ("sits", Some(*line), Some(setup)),
                    Warning::Past { line, setup, .. } => ("past_limit", Some(*line), Some(setup)),
                    Warning::Unjudged { setup, .. } => ("slide_not_judged", None, Some(setup)),
                    Warning::Turns { setup, .. } => ("turns_not_judged", None, Some(setup)),
                    Warning::Moves { setup, .. } | Warning::MoveOrder { setup, .. } => {
                        ("moves_not_judged", None, Some(setup))
                    }
                    Warning::FirstTurn { setup, .. } => {
                        ("first_turn_not_judged", None, Some(setup))
                    }
                    Warning::FirstMove { setup } => ("first_move_not_judged", None, Some(setup)),
                    Warning::ArcWithin { .. } => ("arc_within", None, None),
                    Warning::OwnLines { .. } => ("own_lines_not_judged", None, None),
                };
                let whole = warning.to_string();
                // A warning of a run says the run's line first.
                let said = line
                    .and_then(|line| whole.strip_prefix(&format!("line {line}: ")))
                    .map_or(whole.clone(), str::to_string);
                // What the machine's file does not say is said of it.
                let of_machine = match warning {
                    Warning::Turns { tools, .. } | Warning::Moves { tools, .. } => tools.is_empty(),
                    Warning::MoveOrder { .. }
                    | Warning::ArcWithin { .. }
                    | Warning::OwnLines { .. } => true,
                    _ => false,
                };
                warned.push(Warned {
                    kind,
                    line,
                    setup: setup.cloned(),
                    of_machine,
                    said,
                });
            }
        }
        // A program that cannot hold a comment does not say what it was
        // written from.
        if programs.iter().any(|program| !program.versions) {
            warned.push(Warned {
                kind: "no_comment",
                line: None,
                setup: None,
                of_machine: true,
                said: "the machine does not state `comment`, so no program says what it was written from".to_string(),
            });
        }
        let setups = programs
            .iter()
            .map(|program| SetupChecked {
                setup: project.setups[program.setup].name.clone(),
                time: program.time(),
            })
            .collect();
        let stands = report.stands.as_ref().map(|stands| {
            let named = |stands: &Stands| {
                let run = match stands.why {
                    WhyLeft::Leave { run, .. }
                    | WhyLeft::Plinth { run, .. }
                    | WhyLeft::Corner { run, .. }
                    | WhyLeft::Beyond { run, .. } => Some(run),
                    WhyLeft::NoRun | WhyLeft::NotKnown => None,
                };
                let surface = stands.surface.and_then(|s| project.surfaces.get(s));
                StandsChecked {
                    stands: *stands,
                    surface: surface.map(|surface| surface.name.clone()),
                    line: run
                        .and_then(|run| project.runs.get(run))
                        .map(|run| run.line),
                    said: project.stands_said(stands),
                }
            };
            stands.iter().map(named).collect()
        });
        Ok(Checked {
            fineness: report.fineness,
            found,
            touch_stretches,
            warned,
            leftover: report.leftover.clone(),
            stands,
            runs,
            setups,
        })
    }

    /// Puts with each run every stretch of its cutting that meets no
    /// material: one of `air` for each run, in the runs' order.
    pub fn with_air(mut self, air: &[AirStretches]) -> Checked {
        for (run, air) in self.runs.iter_mut().zip(air) {
            run.stretches = Some(air.stretches.clone());
        }
        self
    }

    /// How finely the check looked, said of the project's file.
    pub fn checked_line(&self, at: &dyn Display) -> String {
        format!("{at}: {}", self.fineness)
    }

    /// The findings, said of the project's file and the run's line:
    /// each in a line, but that a fixture touched by one part of the
    /// tool on steps that follow one another is one line, which says
    /// how many findings it is.
    pub fn finding_lines(&self, at: &dyn Display) -> Vec<String> {
        let line = |found: &Found| {
            let said = match &found.together {
                None => &found.said,
                Some(together) => together.as_ref()?,
            };
            Some(format!("{at}: line {}: {said}", found.line))
        };
        self.found.iter().filter_map(line).collect()
    }

    /// Each warning, said of the project's file, or of the machine's
    /// where it is the machine's.
    pub fn warning_lines(&self, at: &dyn Display, machine: &dyn Display) -> Vec<String> {
        let line = |warned: &Warned| {
            let file = if warned.of_machine { machine } else { at };
            match warned.line {
                Some(line) => format!("{file}: line {line}: {}", warned.said),
                None => format!("{file}: {}", warned.said),
            }
        };
        self.warned.iter().map(line).collect()
    }

    /// How much of the tool each run put in the cut and how much of its
    /// cutting meets no material, where each was measured, and then
    /// what "no material" is held to, said once.
    pub fn report_lines(&self, at: &dyn Display) -> Vec<String> {
        let mut lines = Vec::new();
        for run in &self.runs {
            if let Some(found) = &run.engagement {
                lines.push(format!("{at}: line {}: {found}", run.line));
            }
            if let Some(found) = &run.air {
                lines.push(format!("{at}: line {}: {found}", run.line));
            }
        }
        if self.runs.iter().any(|run| run.air.is_some()) {
            lines.push(format!("{at}: {}: {}", AIR_HELD_TO, self.fineness));
        }
        lines
    }

    /// How long each setup's program takes, of the setups `wanted`.
    pub fn time_lines(&self, at: &dyn Display, wanted: impl Fn(&str) -> bool) -> Vec<String> {
        let wanted = self.setups.iter().filter(|setup| wanted(&setup.setup));
        wanted
            .map(|setup| {
                let time = time_said(&setup.time);
                format!("{at}: setup `{}`: {time}", setup.setup)
            })
            .collect()
    }

    /// Everything, as one document: `project` and `machine` are the
    /// names of the two files, without their folders. Lengths are
    /// millimetres and times minutes, steps count from zero and lines
    /// from one, and what was not measured or is not known is `null`.
    pub fn json(&self, project: &str, machine: &str) -> Json {
        let text = |text: &str| Json::Text(text.to_string());
        let count = |count: Option<usize>| count.map_or(Json::Null, Json::Count);
        let number = |number: Option<f64>| number.map_or(Json::Null, Json::Number);
        let name = |name: &Option<String>| name.as_deref().map_or(Json::Null, text);
        let place = |at: &P3| {
            Json::List(vec![
                Json::Number(at.x),
                Json::Number(at.y),
                Json::Number(at.z),
            ])
        };
        let findings = self.found.iter().map(|found| {
            let (kind, step, depth, at) = match &found.what {
                What::Path(Finding::Gouge { step, at, depth }) => {
                    ("gouge", Some(*step), Some(*depth), at)
                }
                What::Path(Finding::RepositionInMaterial { step, at, depth }) => {
                    ("reposition_in_material", Some(*step), Some(*depth), at)
                }
                What::Path(Finding::Grew { at }) => ("stock_grew", None, None, at),
                What::Body(touch) => ("touch", Some(touch.step), Some(touch.depth), &touch.at),
                What::Turn(touch) => {
                    let kind = match touch.during {
                        During::Turn => "turn_touch",
                        During::Across | During::ToFirst | During::Clear => "move_touch",
                    };
                    (kind, None, Some(touch.depth), &touch.at)
                }
            };
            let (part, into) = match &found.what {
                What::Body(touch) => (
                    Json::Text(touch.part.to_string()),
                    text(match touch.into {
                        Touched::Stock => "stock",
                        Touched::FinishedPart => "finished_part",
                        Touched::Fixture(_) => "fixture",
                    }),
                ),
                What::Turn(touch) => (Json::Text(touch.part.to_string()), text("fixture")),
                What::Path(_) => (Json::Null, Json::Null),
            };
            Json::Fields(vec![
                ("line", Json::Count(found.line)),
                ("kind", text(kind)),
                ("step", count(step)),
                ("depth", number(depth)),
                ("at", place(at)),
                ("part", part),
                ("into", into),
                ("fixture", name(&found.fixture)),
                ("said", text(&found.said)),
            ])
        });
        let touch_stretches = self.touch_stretches.iter().map(|touched| {
            let stretch = &touched.stretch;
            let deepest = &stretch.deepest;
            Json::Fields(vec![
                ("line", Json::Count(touched.line)),
                ("first", Json::Count(stretch.first)),
                ("last", Json::Count(stretch.last)),
                ("count", Json::Count(stretch.count())),
                ("part", Json::Text(deepest.part.to_string())),
                ("fixture", text(&touched.fixture)),
                (
                    "deepest",
                    Json::Fields(vec![
                        ("step", Json::Count(deepest.step)),
                        ("depth", Json::Number(deepest.depth)),
                        ("at", place(&deepest.at)),
                    ]),
                ),
                ("said", text(&touched.said)),
            ])
        });
        let stands = |on: &StandsChecked| {
            let (kind, leave, dia, reach) = match on.stands.why {
                WhyLeft::NoRun => ("no_run", None, None, None),
                WhyLeft::Leave { leave, .. } | WhyLeft::Plinth { leave, .. } => {
                    ("leave", Some(leave), None, None)
                }
                WhyLeft::Corner { dia, .. } => ("corner", None, Some(dia), None),
                WhyLeft::Beyond { reach, .. } => ("beyond", None, None, Some(reach)),
                WhyLeft::NotKnown => ("not_known", None, None, None),
            };
            Json::Fields(vec![
                ("at", place(&on.stands.at)),
                ("surface", name(&on.surface)),
                ("thickness", Json::Number(on.stands.thickness)),
                ("least", Json::Number(on.stands.least)),
                (
                    "why",
                    Json::Fields(vec![
                        ("kind", text(kind)),
                        ("line", count(on.line)),
                        ("leave", number(leave)),
                        ("dia", number(dia)),
                        ("reach", number(reach)),
                    ]),
                ),
                ("said", text(&on.said)),
            ])
        };
        let warnings = self.warned.iter().map(|warned| {
            Json::Fields(vec![
                ("kind", text(warned.kind)),
                ("line", count(warned.line)),
                ("setup", name(&warned.setup)),
                ("said", text(&warned.said)),
            ])
        });
        let standing = |standing: &Standing| {
            Json::Fields(vec![
                ("thickness", Json::Number(standing.thickness)),
                ("at", place(&standing.at)),
            ])
        };
        let leftover = self.leftover.as_ref().map_or(Json::Null, |left| {
            Json::Fields(vec![
                ("cells", Json::Count(left.cells)),
                ("volume", Json::Number(left.volume)),
                (
                    "thickest",
                    left.deepest.as_ref().map_or(Json::Null, standing),
                ),
                (
                    "places",
                    Json::List(left.places.iter().map(standing).collect()),
                ),
                ("unprobed", Json::Count(left.unprobed)),
                ("said", Json::Text(left.to_string())),
                (
                    "stands",
                    Json::List(self.stands.iter().flatten().map(stands).collect()),
                ),
            ])
        });
        let worst = |worst: &Option<bedev_verify::Worst>| {
            worst.as_ref().map_or(Json::Null, |worst| {
                Json::Fields(vec![
                    ("amount", Json::Number(worst.amount)),
                    ("step", Json::Count(worst.step)),
                ])
            })
        };
        let travel = |travel: &bedev_verify::Travel| {
            vec![
                ("length", Json::Number(travel.length)),
                ("minutes", Json::Number(travel.minutes)),
            ]
        };
        let runs = self.runs.iter().map(|run| {
            let engagement = run.engagement.as_ref().map_or(Json::Null, |found| {
                Json::Fields(vec![
                    ("axial", worst(&found.axial)),
                    ("radial", worst(&found.radial)),
                    ("flute_len", number(found.flute_length)),
                    ("said", Json::Text(found.to_string())),
                ])
            });
            let stretch = |stretch: &AirStretch| {
                let mut fields = vec![
                    ("first", Json::Count(stretch.first)),
                    ("last", Json::Count(stretch.last)),
                ];
                fields.extend(travel(&stretch.travel));
                Json::Fields(fields)
            };
            let air = run.air.as_ref().map_or(Json::Null, |found| {
                let stretches = run.stretches.as_ref().map_or(Json::Null, |stretches| {
                    Json::List(stretches.iter().map(stretch).collect())
                });
                Json::Fields(vec![
                    ("cuts", Json::Fields(travel(&found.cuts))),
                    ("air", Json::Fields(travel(&found.air))),
                    (
                        "longest",
                        found.longest.as_ref().map_or(Json::Null, stretch),
                    ),
                    ("said", Json::Text(found.to_string())),
                    ("stretches", stretches),
                ])
            });
            let time = run.time.as_ref().map_or(Json::Null, |run| {
                let (change, changing) = match run.time.tool_change {
                    ToolChange::Kept => ("kept", Some(0.0)),
                    ToolChange::Changed(minutes) => ("changed", minutes),
                };
                Json::Fields(vec![
                    ("known", Json::Number(run.time.known())),
                    ("cutting", Json::Number(run.time.cutting)),
                    ("rapid", number(run.time.repositioning)),
                    ("turn_before", number(run.turn_before)),
                    ("turn_after", number(run.turn_after)),
                    ("tool_change", text(change)),
                    ("tool_changing", number(changing)),
                    ("untimed", Json::Count(run.time.untimed)),
                ])
            });
            Json::Fields(vec![
                ("line", Json::Count(run.line)),
                ("kind", text(run.kind)),
                ("cuts", text(&run.cuts)),
                ("setup", text(&run.setup)),
                ("tool", text(&run.tool)),
                ("engagement", engagement),
                ("air", air),
                ("time", time),
            ])
        });
        let setups = self.setups.iter().map(|setup| {
            let time = &setup.time;
            Json::Fields(vec![
                ("setup", text(&setup.setup)),
                (
                    "time",
                    Json::Fields(vec![
                        ("known", Json::Number(time.known())),
                        ("cutting", Json::Number(time.cutting)),
                        ("rapid", number(time.repositioning)),
                        ("tool_changes", Json::Count(time.tool_changes)),
                        ("tool_changing", number(time.tool_changing)),
                        ("untimed", Json::Count(time.untimed)),
                        ("said", Json::Text(time_said(time))),
                    ]),
                ),
            ])
        });
        Json::Fields(vec![
            ("version", Json::Count(JSON_VERSION)),
            ("project", text(project)),
            ("machine", text(machine)),
            (
                "checked",
                Json::Fields(vec![
                    ("cell", Json::Number(self.fineness.cell)),
                    ("tolerance", Json::Number(self.fineness.tolerance)),
                    ("said", Json::Text(self.fineness.to_string())),
                ]),
            ),
            ("findings", Json::List(findings.collect())),
            ("touch_stretches", Json::List(touch_stretches.collect())),
            ("warnings", Json::List(warnings.collect())),
            ("leftover", leftover),
            ("air_held_to", text(AIR_HELD_TO)),
            ("runs", Json::List(runs.collect())),
            ("setups", Json::List(setups.collect())),
        ])
    }
}

/// What a cut that meets no material is held to.
const AIR_HELD_TO: &str = "a cut meets no material where it takes no more than the tolerance from any cell of the stock the runs before left, and stock thinner than a cell may go unseen";

/// How long a program takes, as the core says it.
pub fn time_said(time: &Time) -> String {
    time.to_string()
}

/// A JSON value whose fields keep the order they are given in.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Count(usize),
    /// Written `true` or `false`.
    Flag(bool),
    /// Written snapped. One that is no number is written `null`.
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Fields(Vec<(&'static str, Json)>),
}

impl Json {
    /// The value as text: a field or an item to a line, two spaces
    /// deeper for each thing it is inside, and a line's end after it.
    pub fn text(&self) -> String {
        let mut text = String::new();
        self.write(&mut text, 0);
        text.push('\n');
        text
    }

    fn write(&self, text: &mut String, depth: usize) {
        let indent = |text: &mut String, depth: usize| {
            text.push('\n');
            text.push_str(&"  ".repeat(depth));
        };
        match self {
            Json::Null => text.push_str("null"),
            Json::Count(count) => text.push_str(&count.to_string()),
            Json::Flag(flag) => text.push_str(if *flag { "true" } else { "false" }),
            Json::Number(number) => {
                let number = snap(*number);
                if !number.is_finite() {
                    text.push_str("null");
                } else if number == 0.0 {
                    // Nothing has no sign.
                    text.push('0');
                } else {
                    text.push_str(&number.to_string());
                }
            }
            Json::Text(said) => quoted(text, said),
            Json::List(items) if items.is_empty() => text.push_str("[]"),
            Json::List(items) => {
                text.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        text.push(',');
                    }
                    indent(text, depth + 1);
                    item.write(text, depth + 1);
                }
                indent(text, depth);
                text.push(']');
            }
            Json::Fields(fields) if fields.is_empty() => text.push_str("{}"),
            Json::Fields(fields) => {
                text.push('{');
                for (i, (name, value)) in fields.iter().enumerate() {
                    if i > 0 {
                        text.push(',');
                    }
                    indent(text, depth + 1);
                    quoted(text, name);
                    text.push_str(": ");
                    value.write(text, depth + 1);
                }
                indent(text, depth);
                text.push('}');
            }
        }
    }
}

/// Writes a string as JSON holds one.
fn quoted(text: &mut String, said: &str) {
    text.push('"');
    for c in said.chars() {
        match c {
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            '\n' => text.push_str("\\n"),
            '\r' => text.push_str("\\r"),
            '\t' => text.push_str("\\t"),
            c if (c as u32) < 0x20 => text.push_str(&format!("\\u{:04x}", c as u32)),
            c => text.push(c),
        }
    }
    text.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_keeps_its_fields_in_order_and_snaps_its_numbers() {
        let json = Json::Fields(vec![
            ("b", Json::Number(0.1 + 0.2)),
            ("a", Json::List(vec![Json::Count(3), Json::Null])),
            ("none", Json::List(Vec::new())),
            ("zero", Json::Number(-0.0)),
            ("flag", Json::Flag(true)),
            ("no number", Json::Number(f64::NAN)),
            ("said", Json::Text("a \"b\" c\\d\n\u{1}".to_string())),
        ]);
        assert_eq!(
            json.text(),
            "{\n  \"b\": 0.3,\n  \"a\": [\n    3,\n    null\n  ],\n  \"none\": [],\n  \"zero\": 0,\n  \"flag\": true,\n  \"no number\": null,\n  \"said\": \"a \\\"b\\\" c\\\\d\\n\\u0001\"\n}\n"
        );
        // What a snap rounds to nothing has no sign either.
        assert_eq!(Json::Number(-1e-12).text(), "0\n");
    }

    #[test]
    fn a_time_is_said_with_what_it_leaves_out() {
        let time = Time {
            cutting: 1.5,
            repositioning: None,
            tool_changes: 1,
            tool_changing: Some(0.1),
            untimed: 2,
        };
        assert_eq!(
            time_said(&time),
            "1:36.0, less rapid: cutting 1:30.0, rapid not known, 1 tool change 0:06.0; 2 moves from where the machine's own lines leave the tool not timed"
        );
    }
}
