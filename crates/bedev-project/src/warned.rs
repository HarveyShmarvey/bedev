//! What a program is warned of that no check of its paths says: what
//! rests on where its setup is on the machine.

use std::fmt;

use bedev_machine::{Joint, Machine, Orbit, Reached, Reposition, Repositions, Unit};

use crate::Project;

/// How far past a limit a value may be before it is said to be past it.
const SLACK: f64 = 1e-6;

/// Something a setup's program is warned of. It rests on what the
/// project and the machine's file say of the machine, which may not be
/// so, and stops no program.
#[derive(Debug, Clone, PartialEq)]
pub enum Warning {
    /// A run turns the part in a setup whose `sits` is exactly `0 0 0`,
    /// which is what is written where the place is not known. Where the
    /// tool goes on a turned part rests on where the setup's origin is
    /// from the line the part turns about.
    Sits {
        /// The line of the first such run of the setup.
        line: usize,
        setup: String,
        /// The words of the joints the run turns.
        joints: Vec<String>,
    },
    /// A run takes a joint past one of its limits, if the setup sits
    /// where it says and the joint's limits are as the machine's file
    /// states them.
    Past {
        /// The line of the run of the setup that takes it farthest.
        line: usize,
        setup: String,
        /// The joint's word.
        word: String,
        /// Whether the joint turns: its values are degrees, and a
        /// slide's millimetres.
        turns: bool,
        /// Where the run takes the joint, as the machine counts it.
        to: f64,
        /// The limit it is past.
        limit: f64,
    },
    /// Whether the setup's runs keep a slide within its limits is not
    /// judged, since the slide moves the tool along the spindle and
    /// these tools of its runs state no `gauge_len`.
    Unjudged {
        setup: String,
        /// The joint's word.
        word: String,
        /// The names of the tools.
        tools: Vec<String>,
    },
    /// Whether a tool touches a fixture of the setup while the part
    /// turns between its runs, or to where its program ends, or on its
    /// way to and from where it stands for that, is not judged: the machine does not state `orbit_at`, or these tools
    /// state no `gauge_len`.
    Turns {
        setup: String,
        /// The names of the tools, and none where it is the machine
        /// that does not say.
        tools: Vec<String>,
    },
    /// The same, where no turn goes unjudged, only the moves of the tool
    /// to and from its runs, as on a machine with no joint that turns:
    /// the machine does not state `orbit_at`, or these tools state no
    /// `gauge_len`.
    Moves {
        setup: String,
        /// The names of the tools, and none where it is the machine
        /// that does not say.
        tools: Vec<String>,
    },
    /// Whether a tool touches a fixture of the setup as it is taken
    /// clear of a run is not judged: more than one slide goes to where
    /// the machine states it stands, and which goes first is not known.
    MoveOrder {
        setup: String,
        /// The words of the slides the machine states it for.
        slides: Vec<String>,
    },
    /// Whether a tool touches a fixture of the setup during the turn
    /// that begins its program is not judged: where the joints that
    /// turn stand before it is not known.
    FirstTurn {
        setup: String,
        /// Whether the same is so of the move to the first run after
        /// it, since a slide it moves is not named in `orbit_at`.
        and_move: bool,
    },
    /// Whether a tool touches a fixture of the setup on its way to the
    /// first run of its program is not judged, on a machine with no
    /// joint that turns: a slide that moves is not named in `orbit_at`.
    FirstMove { setup: String },
    /// The machine's `arc_within` is less than the rounding of a
    /// program's numbers alone can put a written point from its pose,
    /// so a stretch that lies on an arc may be written as its chords.
    /// It is said of the first setup's program only.
    ArcWithin {
        /// What the machine states, in millimetres.
        within: f64,
        /// The unit the program is written in.
        unit: Unit,
        /// The decimal places its numbers have.
        decimals: usize,
    },
    /// Lines of the machine's own give these slides a number, and the
    /// machine states no `orbit_at` for them, so nothing says where
    /// those lines leave them and whether that is within their limits
    /// is not judged. It is said of the first setup's program only.
    OwnLines {
        /// The words of the slides.
        slides: Vec<String>,
    },
}

/// How far the rounding of a program's numbers alone can put a written
/// point from its pose, in millimetres: half of the least step its
/// decimal places show on each of three slides.
pub(crate) fn rounding(unit: Unit, decimals: usize) -> f64 {
    let step = (0..decimals).fold(unit.mm(), |step, _| step / 10.0);
    step * 0.75f64.sqrt()
}

/// Words joined as a list is said: `a`, `a and b`, `a, b and c`.
fn listed(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Warning::Sits {
                line,
                setup,
                joints,
            } => write!(
                f,
                "line {line}: the run turns {} and setup `{setup}` says `sits=0 0 0`, which is what is written where the place is not known: unless the setup's origin is there on the machine, every move with the part turned is wrong",
                listed(joints)
            ),
            Warning::Past {
                line,
                setup,
                word,
                turns,
                to,
                limit,
            } => {
                let unit = if *turns { "degrees" } else { "mm" };
                write!(
                    f,
                    "line {line}: the run takes {word} to {to:.3} {unit} as the machine counts it, {:.3} {unit} past its limit of {limit:.3}, if setup `{setup}` sits where it says and the limit is the machine's own",
                    bedev_math::Said((to - limit).abs()),
                    to = bedev_math::Said(*to),
                    limit = bedev_math::Said(*limit),
                )
            }
            Warning::Unjudged { setup, word, tools } => {
                let names: Vec<String> = tools.iter().map(|t| format!("`{t}`")).collect();
                let state = if tools.len() == 1 { "does" } else { "do" };
                write!(
                    f,
                    "{} {state} not state `gauge_len`, so whether setup `{setup}` keeps {word} within its limits is not judged",
                    listed(&names)
                )
            }
            Warning::FirstTurn {
                setup,
                and_move: false,
            } => write!(
                f,
                "the turn that begins the program is made from where the joints then stand, which the program does not know, so whether a tool touches a fixture of setup `{setup}` during it is not judged"
            ),
            Warning::FirstTurn {
                setup,
                and_move: true,
            } => write!(
                f,
                "the turn that begins the program and the move to its first run are made from where the joints then stand, which the program does not know, so whether a tool touches a fixture of setup `{setup}` during them is not judged"
            ),
            Warning::FirstMove { setup } => write!(
                f,
                "the move that begins the program is made from where the slides then stand, which the program does not know, so whether a tool touches a fixture of setup `{setup}` during it is not judged"
            ),
            Warning::MoveOrder { setup, slides } => write!(
                f,
                "the machine states `orbit_at` for {} and not which goes first, so whether a tool touches a fixture of setup `{setup}` as it is taken clear of a run is not judged",
                listed(slides)
            ),
            Warning::ArcWithin {
                within,
                unit,
                decimals,
            } => write!(
                f,
                "the machine states `arc_within {within}` and its {} programs have {decimals} decimal places, whose rounding alone can put a point {:.4} mm from where it was planned, so a stretch that lies on an arc may be written as its chords",
                unit.word(),
                bedev_math::Said(rounding(*unit, *decimals)),
            ),
            Warning::OwnLines { slides } => {
                let (it, its) = match slides.len() {
                    1 => ("it", "its"),
                    _ => ("them", "their"),
                };
                write!(
                    f,
                    "the machine's own lines move {} and it states no `orbit_at` for {it}, so whether they keep {it} within {its} limits is not judged",
                    listed(slides)
                )
            }
            Warning::Turns { setup, tools } | Warning::Moves { setup, tools } => {
                let names: Vec<String> = tools.iter().map(|t| format!("`{t}`")).collect();
                match tools.len() {
                    0 => write!(f, "the machine does not state `orbit_at`")?,
                    1 => write!(f, "{} does not state `gauge_len`", listed(&names))?,
                    _ => write!(f, "{} do not state `gauge_len`", listed(&names))?,
                }
                let made = match self {
                    Warning::Turns { .. } => "the part turns or the tool moves",
                    _ => "it moves",
                };
                write!(
                    f,
                    ", so whether a tool touches a fixture of setup `{setup}` while {made} between runs is not judged"
                )
            }
        }
    }
}

impl Project {
    /// What the program of one setup is warned of: `runs` are the runs
    /// it holds, in their order, `reached` where each takes each of
    /// the machine's joints, `turns` the turn written before each and
    /// then the one that ends the program, and `moves` the moves of the
    /// tool to and from each.
    pub(crate) fn warned(
        &self,
        machine: &Machine,
        runs: std::ops::Range<usize>,
        reached: &[Vec<Reached>],
        turns: &[&Orbit],
        moves: &[Repositions],
    ) -> Vec<Warning> {
        let Some(first) = self.runs.get(runs.start) else {
            return Vec::new();
        };
        let setup = &self.setups[first.setup];
        let held = || self.runs[runs.clone()].iter().zip(reached);
        let mut warnings = Vec::new();
        // The first run that takes a joint that turns away from nothing,
        // where the setup's place is the one written when none is known.
        let nowhere = setup.stand_in();
        let turned = |reached: &[Reached]| -> Vec<String> {
            let away = |(joint, reached): (&Joint, &Reached)| match reached {
                Reached::Between { least, greatest } => {
                    joint.turns() && (least.abs() > SLACK || greatest.abs() > SLACK)
                }
                Reached::NoGauge => false,
            };
            let joints = machine.joints.iter().zip(reached).filter(|j| away(*j));
            joints.map(|(joint, _)| joint.word().to_string()).collect()
        };
        if nowhere {
            let found = held().map(|(run, reached)| (run.line, turned(reached)));
            if let Some((line, joints)) = found.into_iter().find(|(_, j)| !j.is_empty()) {
                warnings.push(Warning::Sits {
                    line,
                    setup: setup.name.clone(),
                    joints,
                });
            }
        }
        for (j, joint) in machine.joints.iter().enumerate() {
            let (min, max) = match joint {
                Joint::Linear { min, max, .. } | Joint::Rotary { min, max, .. } => (*min, *max),
            };
            // The run that goes farthest below the least value and the
            // one that goes farthest above the greatest.
            let mut below: Option<(usize, f64)> = None;
            let mut above: Option<(usize, f64)> = None;
            let mut tools: Vec<usize> = Vec::new();
            for (run, reached) in held() {
                match reached[j] {
                    Reached::Between { least, greatest } => {
                        if least < min - SLACK && below.is_none_or(|(_, b)| least < b) {
                            below = Some((run.line, least));
                        }
                        if greatest > max + SLACK && above.is_none_or(|(_, a)| greatest > a) {
                            above = Some((run.line, greatest));
                        }
                    }
                    Reached::NoGauge => {
                        if !tools.contains(&run.tool) {
                            tools.push(run.tool);
                        }
                    }
                }
            }
            for ((line, to), limit) in below
                .map(|b| (b, min))
                .into_iter()
                .chain(above.map(|a| (a, max)))
            {
                warnings.push(Warning::Past {
                    line,
                    setup: setup.name.clone(),
                    word: joint.word().to_string(),
                    turns: joint.turns(),
                    to,
                    limit,
                });
            }
            if !tools.is_empty() {
                tools.sort_unstable();
                warnings.push(Warning::Unjudged {
                    setup: setup.name.clone(),
                    word: joint.word().to_string(),
                    tools: tools.iter().map(|t| self.tools[*t].name.clone()).collect(),
                });
            }
        }
        // A turn or a move between runs that could not be followed, where
        // something holds the part that a tool could touch.
        if !setup.fixtures.is_empty() {
            let count = runs.len();
            let mut tools: Vec<usize> = Vec::new();
            for (at, _) in turns.iter().enumerate().filter(|t| **t.1 == Orbit::NoGauge) {
                // The turn's own tool, and the one whose path left the
                // slides where they stand: for the turn that ends the
                // program, the last run's alone.
                let own = at.min(count.saturating_sub(1));
                let left = if at < count {
                    own.saturating_sub(1)
                } else {
                    own
                };
                for run in [left, own] {
                    let tool = self.runs[runs.start + run].tool;
                    if self.tools[tool].tool.gauge_len.is_none() && !tools.contains(&tool) {
                        tools.push(tool);
                    }
                }
            }
            // A move's own tool as well, and for one to a run's first pose
            // the one before it.
            for (at, of) in moves.iter().enumerate() {
                let comes = [&of.across, &of.to_first].contains(&&Reposition::NoGauge);
                let left = at.checked_sub(1).filter(|_| comes);
                let own = (comes || of.clear == Reposition::NoGauge).then_some(at);
                for run in [left, own].into_iter().flatten() {
                    let tool = self.runs[runs.start + run].tool;
                    if self.tools[tool].tool.gauge_len.is_none() && !tools.contains(&tool) {
                        tools.push(tool);
                    }
                }
            }
            tools.sort_unstable();
            // A turn made from where the joints are not known to stand
            // cannot be followed, wherever the slides stand for it.
            let any_turns = machine.joints.iter().any(Joint::turns);
            let unknown = any_turns && turns.iter().any(|turn| **turn == Orbit::FromUnknown);
            let no_word = machine.words.orbit_at.is_empty();
            // Nor can a move from where a slide is not known to stand.
            let and_move = moves
                .iter()
                .any(|of| [&of.across, &of.to_first].contains(&&Reposition::FromUnknown));
            if unknown && !no_word {
                warnings.push(Warning::FirstTurn {
                    setup: setup.name.clone(),
                    and_move,
                });
            } else if and_move {
                warnings.push(Warning::FirstMove {
                    setup: setup.name.clone(),
                });
            }
            if moves.iter().any(|of| of.clear == Reposition::NoOrder) {
                let slides = machine.words.orbit_at.iter();
                warnings.push(Warning::MoveOrder {
                    setup: setup.name.clone(),
                    slides: slides.map(|(word, _)| word.clone()).collect(),
                });
            }
            let unstated = moves.iter().any(|of| of.clear == Reposition::Unstated);
            if unstated || !tools.is_empty() {
                let named = tools.iter().map(|t| self.tools[*t].name.clone());
                let tools: Vec<String> = named.filter(|_| !unstated).collect();
                let setup = setup.name.clone();
                let not_followed = [Orbit::NoGauge, Orbit::Unstated];
                let turn =
                    (unknown && no_word) || turns.iter().any(|turn| not_followed.contains(turn));
                warnings.push(if turn {
                    Warning::Turns { setup, tools }
                } else {
                    Warning::Moves { setup, tools }
                });
            }
        }
        warnings
    }

    /// What is warned of the machine's arcs in a program of this
    /// project's unit, if anything is.
    pub(crate) fn arcs_warned(&self, machine: &Machine) -> Option<Warning> {
        let arcs = machine.words.arcs.as_ref()?;
        let (unit, decimals) = match machine.words.writes_in(self.units) {
            Some(writes) => (writes.unit, writes.decimals),
            None => (Unit::Mm, machine.words.decimals),
        };
        (arcs.within < rounding(unit, decimals)).then_some(Warning::ArcWithin {
            within: arcs.within,
            unit,
            decimals,
        })
    }

    /// What is warned of the lines of the machine's own, if anything
    /// is: the slides they name that the machine states no place for.
    pub(crate) fn own_lines_warned(machine: &Machine) -> Option<Warning> {
        let slides = machine.slides_unplaced();
        (!slides.is_empty()).then_some(Warning::OwnLines { slides })
    }
}
