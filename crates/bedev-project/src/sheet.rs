//! A setup's sheet: what is read at the machine before a setup's program
//! is run. Which tools to load and how long each stands, which work
//! offset to set and where, the blank to hold, each run with how long it
//! takes and the program's line it begins at, and whether the program
//! may be begun again there.
//!
//! Everything on it is the project's, the machine's or the program's
//! own, so the same project gives the same sheet, byte for byte. It says
//! no date and no folder, and names what it was written from as the
//! program does.

use std::fmt;

use bedev_machine::{LeftOut, Machine, PathTime, Reached, Time, ToolChange, Unit};
use bedev_math::{P3, V3};
use bedev_stock::Blank;
use bedev_tool::Kind;
use bedev_verify::{BodyPart, Travel};

use crate::header::{length, WrittenFrom};
use crate::{Approach, Fineness, Fixture, Once, Program, Project, Report, Turned, Warning};

/// The widest a line of a sheet's sentences is written.
const WIDE: usize = 78;

/// How a setup holds the part, as its sheet says it.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetSetup {
    pub name: String,
    /// The machine's word for the work offset the setup is at.
    pub offset: String,
    /// Where the setup's origin sits in the machine's frame, with every
    /// joint at nothing.
    pub sits: P3,
    /// Whether `sits` is exactly `0 0 0`, which is what is written where
    /// the place is not known.
    pub stand_in: bool,
    /// How the part is turned on the machine. With none the part's
    /// directions are the machine's.
    pub turned: Option<Turned>,
    /// The direction from a tool's tip toward the spindle, in the part's
    /// frame, with every joint at nothing.
    pub axis: V3,
    /// What the setup's program says once and not again.
    pub once: Once,
    /// Whether the setup's runs leave out their passes that meet no
    /// material.
    pub skips_air: bool,
    /// Whether they leave out the stretches inside a pass that meet
    /// none as well.
    pub trims_air: bool,
    /// How the tools of its runs come down to material and leave it,
    /// where the setup says.
    pub approach: Option<Approach>,
    /// Whether their paths were planned with the machine's rates, as
    /// [`Project::planned_at_rates`] says.
    pub at_rates: bool,
}

/// A tool a setup's program uses, as its sheet says it. Each length is
/// in millimetres, and `None` where the tool does not state it.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetTool {
    /// The name the project gives it: `T` and its number.
    pub name: String,
    pub number: u32,
    pub kind: Kind,
    pub dia: f64,
    /// How far a tap goes in one turn, and the diameter of the hole it
    /// goes into.
    pub pitch: Option<f64>,
    pub hole_dia: Option<f64>,
    pub flute_len: Option<f64>,
    /// How far it sticks out of its holder.
    pub stickout: Option<f64>,
    /// From its tip to the spindle's gauge line.
    pub gauge_len: Option<f64>,
    pub holder: Option<String>,
    /// The parts of it above its flutes that it does not state, so that
    /// no run of the setup could judge whether they touch anything.
    pub unjudged: Vec<BodyPart>,
}

/// Where a run takes a joint that turns, in degrees.
#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    /// The joint's word.
    pub joint: String,
    pub least: f64,
    pub greatest: f64,
}

/// A run of a setup's program, as its sheet says it.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetRun {
    /// Its place among the project's runs, counted from one, as the
    /// comment where its lines begin says it.
    pub number: usize,
    /// The line of the project's text it is stated on.
    pub line: usize,
    /// Its kind, as the project's text spells it.
    pub kind: &'static str,
    /// The names of what it is pointed at, with spaces between them.
    pub cuts: String,
    /// Its tool's name.
    pub tool: String,
    /// The spindle's speed, in turns a minute.
    pub spindle: f64,
    pub coolant: bool,
    /// Where it takes each joint that turns.
    pub turns: Vec<Turn>,
    /// How long it takes.
    pub time: PathTime,
    /// The program's line its lines begin at, counted from one.
    pub begins: usize,
    /// The program's line its lines end at.
    pub ends: usize,
    /// What its lines leave out that the lines before them said. With
    /// nothing left out the program may be begun again at `begins`.
    pub left_out: LeftOut,
    /// How many things checking found that it should not have done.
    pub findings: usize,
    /// How much of its cutting meets no material, where the report says
    /// it: how far the tip goes, and how long at the path's feeds.
    pub air: Option<Travel>,
    /// The words its lines turn wear compensation on with, the tool's
    /// number in them, as the program holds them: they say which
    /// register of the machine the size it cuts is changed in. None for
    /// a run cut without it.
    pub wear: Vec<String>,
}

impl SheetRun {
    /// Whether the program may be begun again at the run's first line
    /// and say there all that its `ready` lines and its brakes say for
    /// the run: the tool change, the work offset, the spindle's speed
    /// and the tool's length, whichever the machine's file states.
    pub fn whole(&self) -> bool {
        self.left_out.nothing()
    }
}

/// The sheet of one setup's program.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    /// What the program was written from, which the program says in its
    /// first comments where `matched`.
    pub from: WrittenFrom,
    /// Whether the program says what it was written from, so that the
    /// two can be held against each other. A program of a machine that
    /// states no way to write a comment does not.
    pub matched: bool,
    /// The unit the program is written in, which the sheet's lengths are
    /// said in.
    pub unit: Unit,
    pub setup: SheetSetup,
    /// The blank, in the part's frame, in millimetres.
    pub blank: Blank,
    /// What holds the part in the setup, each in the setup's frame, in
    /// millimetres.
    pub fixtures: Vec<Fixture>,
    /// The tools the program uses, in the order they are first used.
    pub tools: Vec<SheetTool>,
    /// The program's runs, in their order.
    pub runs: Vec<SheetRun>,
    /// How many lines the program begins with before its first run's:
    /// the machine's own and the comments at its top. They are said
    /// once and no run says them again.
    pub top: usize,
    /// How many lines the program has.
    pub lines: usize,
    /// How long the whole program takes.
    pub time: Time,
    /// What the program is warned of.
    pub warnings: Vec<Warning>,
    /// How finely checking looked.
    pub fineness: Fineness,
}

/// Why a sheet was not made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SheetError {
    /// The report does not say what checking found of the run on this
    /// line, or whether its tool above the flutes touched anything, and
    /// a sheet says both.
    Unchecked { line: usize },
}

impl fmt::Display for SheetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SheetError::Unchecked { line } => write!(
                f,
                "line {line}: the run was not checked, and a setup's sheet says what checking found"
            ),
        }
    }
}

impl std::error::Error for SheetError {}

impl Project {
    /// The sheet of each of these programs, as [`Project::programs`]
    /// wrote them for this machine, with what `report` says of their
    /// runs. The report holds what was found and what the tool above
    /// its flutes touched for every run of the programs.
    pub fn sheets(
        &self,
        machine: &Machine,
        programs: &[Program],
        report: &Report,
    ) -> Result<Vec<Sheet>, SheetError> {
        let sheet = |program: &Program| self.sheet(machine, program, report);
        programs.iter().map(sheet).collect()
    }

    fn sheet(
        &self,
        machine: &Machine,
        program: &Program,
        report: &Report,
    ) -> Result<Sheet, SheetError> {
        let setup = &self.setups[program.setup];
        let axis = match &setup.turned {
            Some(turned) => turned.on_part(machine.spindle),
            None => machine.spindle,
        };
        // What the turns between the runs touch is found as finely as
        // the report looked, and counted with the run each is of.
        let turned = self
            .turn_touches(program, report.fineness.tolerance)
            .map_err(|_| SheetError::Unchecked {
                line: self.runs[program.runs.start].line,
            })?;
        let mut tools: Vec<(usize, SheetTool)> = Vec::new();
        let mut runs = Vec::with_capacity(program.runs.len());
        for (at, i) in program.runs.clone().enumerate() {
            let run = &self.runs[i];
            let unchecked = SheetError::Unchecked { line: run.line };
            let checked = report.runs.get(i).ok_or(unchecked.clone())?;
            let found = checked.findings.as_ref().ok_or(unchecked.clone())?;
            let body = checked.body.as_ref().ok_or(unchecked)?;
            let named = &self.tools[run.tool];
            let used = match tools.iter().position(|(tool, _)| *tool == run.tool) {
                Some(used) => used,
                None => {
                    let tool = &named.tool;
                    let said = SheetTool {
                        name: named.name.clone(),
                        number: named.id.0,
                        kind: tool.kind,
                        dia: tool.dia,
                        pitch: tool.pitch,
                        hole_dia: tool.hole_dia,
                        flute_len: tool.flute_len,
                        stickout: tool.stickout,
                        gauge_len: tool.gauge_len,
                        holder: tool.holder.clone(),
                        unjudged: Vec::new(),
                    };
                    tools.push((run.tool, said));
                    tools.len() - 1
                }
            };
            let unjudged = &mut tools[used].1.unjudged;
            for part in &body.unjudged {
                if !unjudged.contains(part) {
                    unjudged.push(*part);
                }
            }
            unjudged.sort_unstable();
            let turns = machine.joints.iter().zip(&program.reached[at]);
            let turns = turns.filter_map(|(joint, reached)| match reached {
                Reached::Between { least, greatest } if joint.turns() => Some(Turn {
                    joint: joint.word().to_string(),
                    least: *least,
                    greatest: *greatest,
                }),
                _ => None,
            });
            runs.push(SheetRun {
                number: i + 1,
                line: run.line,
                kind: run.cut.word(),
                cuts: self.cut_names(&run.cut),
                tool: named.name.clone(),
                spindle: run.spindle,
                coolant: run.coolant,
                turns: turns.collect(),
                time: program.times[at],
                begins: program.lines[at].first,
                ends: program.lines[at].last,
                left_out: program.left_out[at].clone(),
                findings: found.len()
                    + body.touches.len()
                    + turned.iter().filter(|touch| touch.run == i).count(),
                air: report.air.as_ref().and_then(|air| Some(air.get(i)?.air)),
                wear: program.worn[at].clone(),
            });
        }
        let unit = machine
            .words
            .writes_in(self.units)
            .map_or(Unit::Mm, |writes| writes.unit);
        Ok(Sheet {
            from: self.written_from(machine),
            matched: program.versions,
            unit,
            setup: SheetSetup {
                name: setup.name.clone(),
                offset: setup.offset.clone(),
                sits: setup.sits,
                stand_in: setup.sits.x == 0.0 && setup.sits.y == 0.0 && setup.sits.z == 0.0,
                turned: setup.turned,
                axis,
                once: setup.once,
                skips_air: setup.skips_air,
                trims_air: setup.trims_air,
                approach: setup.approach,
                at_rates: self.planned_at_rates(program.setup),
            },
            blank: self.stock.clone(),
            fixtures: setup.fixtures.clone(),
            tools: tools.into_iter().map(|(_, tool)| tool).collect(),
            top: program.lines.first().map_or(0, |lines| lines.first - 1),
            lines: program.text.lines().count(),
            runs,
            time: program.time(),
            warnings: program.warnings.clone(),
            fineness: report.fineness,
        })
    }
}

/// Minutes as they are said: minutes, seconds and tenths of a second.
fn clock(minutes: f64) -> String {
    let tenths = (minutes.max(0.0) * 600.0).round() as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

/// Words joined as a list is said: `a`, `a and b`, `a, b and c`.
fn listed(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// A text with every character a sheet does not hold made a `?`: a sheet
/// is the characters from the space to the tilde.
fn plain(text: &str) -> String {
    let keep = |c: char| if (' '..='~').contains(&c) { c } else { '?' };
    text.chars().map(keep).collect()
}

/// A sentence in lines no wider than [`WIDE`], broken between words, the
/// lines after the first begun with `indent` spaces.
fn wrapped(out: &mut String, sentence: &str, indent: usize) {
    let mut wide = 0;
    for word in sentence.split_whitespace() {
        let word = plain(word);
        if wide > 0 && wide + 1 + word.len() > WIDE {
            out.push('\n');
            out.push_str(&" ".repeat(indent));
            wide = indent;
        } else if wide > 0 {
            out.push(' ');
            wide += 1;
        }
        wide += word.len();
        out.push_str(&word);
    }
    out.push('\n');
}

/// Rows as columns, each as wide as its widest cell, two spaces between
/// them. The columns `right` names are set against their right edge.
fn table(out: &mut String, rows: &[Vec<String>], right: &[usize]) {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let wide = |column: usize| {
        let cells = rows.iter().filter_map(|row| row.get(column));
        cells.map(String::len).max().unwrap_or(0)
    };
    let widths: Vec<usize> = (0..columns).map(wide).collect();
    for row in rows {
        let mut line = String::new();
        for (column, cell) in row.iter().enumerate() {
            if column > 0 {
                line.push_str("  ");
            }
            let wide = widths[column];
            if right.contains(&column) {
                line.push_str(&format!("{cell:>wide$}"));
            } else {
                line.push_str(&format!("{cell:<wide$}"));
            }
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
}

impl Sheet {
    /// A length as the sheet says it, in the program's unit.
    fn length(&self, mm: f64) -> String {
        length(mm, self.unit.mm())
    }

    /// Three lengths with spaces between them.
    fn lengths(&self, of: [f64; 3]) -> String {
        let of: Vec<String> = of.iter().map(|mm| self.length(*mm)).collect();
        of.join(" ")
    }

    /// What a run's lines leave out, as it is said after the run and the
    /// line it begins at.
    fn left_out_said(&self, run: &SheetRun) -> String {
        let left = &run.left_out;
        let mut said = Vec::new();
        if !left.ready.is_empty() {
            let lines: Vec<String> = left.ready.iter().map(|line| format!("`{line}`")).collect();
            said.push(format!("does not say {}", listed(&lines)));
        }
        if !left.brakes.is_empty() {
            said.push(format!(
                "takes the brake of {} to be as the lines before left it",
                listed(&left.brakes)
            ));
        }
        if let Some(word) = &left.feed_mode {
            said.push(format!(
                "does not say `{word}`, which its feeds are read by"
            ));
        }
        format!(
            "run {} at line {} {}",
            run.number,
            run.begins,
            listed(&said)
        )
    }

    /// The sheet as text: the characters from the space to the tilde, in
    /// columns of one width, every line ended by a line feed. Lengths
    /// are in the program's unit and times in minutes, seconds and
    /// tenths of a second.
    pub fn text(&self) -> String {
        let mut out = String::new();
        let unit = self.unit.word();
        let not_stated = || "not stated".to_string();
        let cell = |text: &str| plain(text);
        let known = |source: &crate::Source| {
            let words: Vec<String> = source.words().collect();
            words.join("  ")
        };

        out.push_str("SETUP SHEET\n\n");
        let mut rows = vec![
            vec![cell("written by"), format!("bedev {}", self.from.version)],
            vec![cell("project"), plain(&known(&self.from.project))],
        ];
        if let Some(machine) = &self.from.machine {
            rows.push(vec![cell("machine"), plain(&known(machine))]);
        }
        let lines = match self.lines {
            1 => "1 line".to_string(),
            many => format!("{many} lines"),
        };
        let says = if self.matched {
            "its first comments say the same"
        } else {
            "it does not say what it was written from"
        };
        rows.push(vec![cell("program"), format!("{lines}, in {unit}; {says}")]);
        table(&mut out, &rows, &[]);

        out.push_str("\nSETUP\n");
        let setup = &self.setup;
        let sits = self.lengths([setup.sits.x, setup.sits.y, setup.sits.z]);
        let sits = if setup.stand_in {
            format!("{sits}  a stand-in: the place is not known")
        } else {
            sits
        };
        let direction = |v: V3| {
            let of: Vec<String> = [v.x, v.y, v.z].iter().map(|x| length(*x, 1.0)).collect();
            of.join(" ")
        };
        let once = match (setup.once.tool, setup.once.offset) {
            (false, false) => "nothing",
            (true, false) => "tool",
            (false, true) => "offset",
            (true, true) => "tool offset",
        };
        let mut rows = vec![
            vec![cell("name"), plain(&setup.name)],
            vec![cell("offset"), plain(&setup.offset)],
            vec![cell("sits"), sits],
        ];
        match &setup.turned {
            None => rows.push(vec![cell("turned"), cell("no")]),
            Some(turned) => {
                rows.push(vec![cell("turned"), format!("x {}", direction(turned.x))]);
                rows.push(vec![String::new(), format!("z {}", direction(turned.z))]);
            }
        }
        rows.push(vec![
            cell("tool axis"),
            format!(
                "{}  in the part's frame, every joint at nothing",
                direction(setup.axis)
            ),
        ]);
        rows.push(vec![cell("says once"), cell(once)]);
        if setup.trims_air {
            rows.push(vec![cell("skips"), cell("air, and stretches of a pass")]);
            if setup.at_rates {
                rows.push(vec![
                    cell("planned"),
                    cell("with the machine's rapid rates"),
                ]);
            }
        } else if setup.skips_air {
            rows.push(vec![cell("skips"), cell("air")]);
        }
        if let Some(approach) = &setup.approach {
            rows.push(vec![
                cell("feed height"),
                format!("{} above material", self.length(approach.feed_height)),
            ]);
            if let Some(feed) = approach.fast_feed {
                rows.push(vec![
                    cell("fast feed"),
                    format!("{} a minute", self.length(feed)),
                ]);
            }
        }
        table(&mut out, &rows, &[]);

        out.push_str(&format!("\nBLANK, in the part's frame, {unit}\n"));
        let point = |p: P3| self.lengths([p.x, p.y, p.z]);
        let rows = match &self.blank {
            Blank::Box { min, max } => vec![
                vec![
                    cell("Box"),
                    self.lengths([max.x - min.x, max.y - min.y, max.z - min.z]),
                ],
                vec![cell("from"), point(*min)],
                vec![cell("to"), point(*max)],
            ],
            Blank::Cylinder {
                base,
                axis,
                radius,
                height,
            } => vec![
                vec![
                    cell("Cylinder"),
                    format!(
                        "dia {}, {} long",
                        self.length(radius * 2.0),
                        self.length(*height)
                    ),
                ],
                vec![cell("base"), point(*base)],
                vec![cell("axis"), direction(*axis)],
            ],
        };
        table(&mut out, &rows, &[]);

        out.push_str(&format!("\nFIXTURES, in the setup's frame, {unit}\n"));
        if self.fixtures.is_empty() {
            wrapped(
                &mut out,
                "none stated, so whether a tool touches what holds the part is not judged",
                2,
            );
        }
        let rows: Vec<Vec<String>> = self
            .fixtures
            .iter()
            .map(|fixture| {
                let name = plain(&fixture.name);
                match &fixture.shape {
                    Blank::Box { min, max } => vec![
                        name,
                        cell("Box"),
                        self.lengths([max.x - min.x, max.y - min.y, max.z - min.z]),
                        format!("from {}", point(*min)),
                        format!("to {}", point(*max)),
                    ],
                    Blank::Cylinder {
                        base,
                        axis,
                        radius,
                        height,
                    } => vec![
                        name,
                        cell("Cylinder"),
                        format!(
                            "dia {}, {} long",
                            self.length(radius * 2.0),
                            self.length(*height)
                        ),
                        format!("base {}", point(*base)),
                        format!("axis {}", direction(*axis)),
                    ],
                }
            })
            .collect();
        table(&mut out, &rows, &[]);

        out.push_str(&format!(
            "\nTOOLS, in the order they are first used, {unit}\n"
        ));
        // A thread has columns where a tool of the setup is a tap.
        let threaded = self.tools.iter().any(|tool| tool.pitch.is_some());
        let thread: &[&str] = if threaded {
            &["pitch", "hole_dia"]
        } else {
            &[]
        };
        let head = ["tool", "kind", "dia"].into_iter();
        let head = head.chain(thread.iter().copied());
        let head = head.chain(["flute_len", "stickout", "gauge_len", "holder"]);
        let mut rows = vec![head.map(cell).collect::<Vec<_>>()];
        let stated = |mm: Option<f64>| mm.map_or_else(not_stated, |mm| self.length(mm));
        let none = || cell("");
        for tool in &self.tools {
            let mut row = vec![
                plain(&tool.name),
                cell(tool.kind.name()),
                self.length(tool.dia),
            ];
            if threaded {
                row.push(tool.pitch.map_or_else(none, |mm| self.length(mm)));
                row.push(tool.hole_dia.map_or_else(none, |mm| self.length(mm)));
            }
            row.extend([
                stated(tool.flute_len),
                stated(tool.stickout),
                stated(tool.gauge_len),
                tool.holder.as_deref().map_or_else(not_stated, plain),
            ]);
            rows.push(row);
        }
        table(&mut out, &rows, &[]);

        out.push_str("\nRUNS\n");
        let turning: Vec<&str> = match self.runs.first() {
            Some(run) => run.turns.iter().map(|turn| turn.joint.as_str()).collect(),
            None => Vec::new(),
        };
        let mut head: Vec<String> = ["run", "kind", "cuts", "tool", "speed"].map(cell).to_vec();
        head.extend(turning.iter().map(|word| plain(word)));
        // How much of the cutting is in air is said where it is known of
        // every run.
        let air = !self.runs.is_empty() && self.runs.iter().all(|run| run.air.is_some());
        head.extend(["line", "restart", "tool change", "cutting"].map(cell));
        if air {
            head.push(cell("in air"));
        }
        head.extend(["rapid", "time"].map(cell));
        let right: Vec<usize> = [0]
            .into_iter()
            .chain(4..head.len())
            .filter(|column| *column != 6 + turning.len())
            .collect();
        let mut rows = vec![head];
        let part = |minutes: Option<f64>| minutes.map_or("not known".to_string(), clock);
        for run in &self.runs {
            let mut row = vec![
                run.number.to_string(),
                cell(run.kind),
                plain(&run.cuts),
                plain(&run.tool),
                length(run.spindle, 1.0),
            ];
            for turn in &run.turns {
                let (least, greatest) = (length(turn.least, 1.0), length(turn.greatest, 1.0));
                row.push(if least == greatest {
                    least
                } else {
                    format!("{least} to {greatest}")
                });
            }
            row.push(run.begins.to_string());
            row.push(cell(if run.whole() { "whole" } else { "not whole" }));
            row.push(match run.time.tool_change {
                ToolChange::Kept => cell("none"),
                ToolChange::Changed(minutes) => part(minutes),
            });
            row.push(clock(run.time.cutting));
            if let Some(found) = run.air.filter(|_| air) {
                row.push(clock(found.minutes));
            }
            row.push(part(run.time.repositioning));
            row.push(clock(run.time.known()));
            rows.push(row);
        }
        table(&mut out, &rows, &right);

        out.push_str("\nTIME\n");
        let time = &self.time;
        let whole = match (time.repositioning, time.tool_changing) {
            (Some(_), Some(_)) => clock(time.known()),
            (None, None) => format!("{}, cutting only", clock(time.known())),
            (None, Some(_)) => format!("{}, less rapid", clock(time.known())),
            (Some(_), None) => format!("{}, less tool changes", clock(time.known())),
        };
        let changes = match time.tool_changes {
            1 => "1 tool change".to_string(),
            n => format!("{n} tool changes"),
        };
        let moves = match time.untimed {
            1 => "1 move".to_string(),
            n => format!("{n} moves"),
        };
        let rows = vec![
            vec![cell("whole"), whole],
            vec![cell("cutting"), clock(time.cutting)],
            vec![cell("rapid"), part(time.repositioning)],
            vec![changes, part(time.tool_changing)],
            vec![
                cell("not timed"),
                format!("{moves} from where the machine's own lines leave the tool"),
            ],
        ];
        table(&mut out, &rows, &[]);

        out.push_str("\nRESTART\n");
        let top = match self.top {
            0 => "No line stands before the first run's.".to_string(),
            1 => "Line 1 is said once, at the program's top, and no run says it again.".to_string(),
            top => format!(
                "Lines 1 to {top} are said once, at the program's top, and no run says them again."
            ),
        };
        wrapped(
            &mut out,
            &format!(
                "A run marked whole says, from its line, every line the machine's file gives to ready a tool. {top}"
            ),
            0,
        );
        for run in self.runs.iter().filter(|run| !run.whole()) {
            wrapped(&mut out, &format!("{}.", self.left_out_said(run)), 2);
        }

        // Said only of a program that has such a run.
        if self.runs.iter().any(|run| !run.wear.is_empty()) {
            out.push_str("\nWEAR\n");
            wrapped(
                &mut out,
                "These runs are cut with wear compensation: the size they cut is changed at the machine, in the register their words name, and is as planned while that holds nothing.",
                0,
            );
            for run in self.runs.iter().filter(|run| !run.wear.is_empty()) {
                let words: Vec<String> = run.wear.iter().map(|w| format!("`{w}`")).collect();
                let said = format!(
                    "run {} at line {}: {}",
                    run.number,
                    run.begins,
                    listed(&words)
                );
                wrapped(&mut out, &said, 2);
            }
        }

        out.push_str("\nWARNINGS\n");
        if self.warnings.is_empty() {
            out.push_str("none\n");
        }
        for warning in &self.warnings {
            wrapped(&mut out, &warning.to_string(), 2);
        }

        out.push_str("\nNOT JUDGED\n");
        let unjudged: Vec<&SheetTool> = self
            .tools
            .iter()
            .filter(|tool| !tool.unjudged.is_empty())
            .collect();
        if unjudged.is_empty() {
            out.push_str("nothing\n");
        }
        for tool in unjudged {
            let parts: Vec<String> = tool.unjudged.iter().map(BodyPart::to_string).collect();
            wrapped(
                &mut out,
                &format!(
                    "`{}` does not state its {}, so whether that touches anything is not judged",
                    tool.name,
                    listed(&parts)
                ),
                2,
            );
        }

        out.push_str("\nCHECKED\n");
        wrapped(&mut out, &self.fineness.to_string(), 2);
        if air {
            wrapped(
                &mut out,
                "in air: the part of a run's cutting, at its feeds, that takes no more than the tolerance from any cell of the stock the runs before left. Stock thinner than a cell may go unseen.",
                2,
            );
        }
        let found: usize = self.runs.iter().map(|run| run.findings).sum();
        match found {
            0 => out.push_str("findings: none\n"),
            found => {
                let runs: Vec<String> = self
                    .runs
                    .iter()
                    .filter(|run| run.findings > 0)
                    .map(|run| run.number.to_string())
                    .collect();
                let count = match found {
                    1 => "1 finding".to_string(),
                    many => format!("{many} findings"),
                };
                let word = if runs.len() == 1 { "run" } else { "runs" };
                let runs = format!("{word} {}", listed(&runs));
                wrapped(
                    &mut out,
                    &format!(
                        "FINDINGS: {count}, in {runs}. The program was written with them all the same."
                    ),
                    2,
                );
            }
        }
        out
    }
}
