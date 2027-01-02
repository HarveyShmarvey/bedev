//! What each kind of statement is written with, as a list: for something
//! that offers statements to be written, and knows no name one may hold.
//! The words a field may hold are listed here, and the reader reads them
//! from here.

use bedev_ops::Direction;
use bedev_surface::ToolSide;

use crate::{Line, Restate};

/// The words a run's `direction` holds, and the way each says the cutting
/// edge meets the material.
pub(crate) const DIRECTIONS: [(&str, Direction); 2] = [
    ("climb", Direction::Climb),
    ("conventional", Direction::Conventional),
];

/// The words a run's `entry` holds, one for each way of coming down,
/// and the fields a run that comes down that way has: the steepest it
/// goes, and the diameter of a helix. The first is the way a run comes
/// down that need not say and does not.
pub(crate) const ENTRIES: [(&str, &[&str]); 3] = [
    ("plunge", &[]),
    ("ramp", &["ramp"]),
    ("helix", &["ramp", "helix"]),
];

/// The words walls' `side` holds, and the side of them each puts the tool
/// on.
pub(crate) const SIDES: [(&str, ToolSide); 2] =
    [("inside", ToolSide::Inside), ("outside", ToolSide::Outside)];

/// The words a run's `coolant` holds, and whether each says it flows.
pub(crate) const COOLANTS: [(&str, bool); 2] = [("on", true), ("off", false)];

/// The words a setup's `restate` holds: where its program says again
/// everything in force.
pub(crate) const RESTATES: [(&str, Restate); 4] = [
    ("line", Restate::Line),
    ("run", Restate::Run),
    ("tool", Restate::Tool),
    ("never", Restate::Never),
];

/// The words a setup's `header` holds, and whether each says its program
/// has one.
pub(crate) const HEADERS: [(&str, bool); 2] = [("on", true), ("off", false)];

/// How much of what meets no material a setup's runs leave out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Skips {
    /// Each pass that meets none.
    Passes,
    /// Each such pass, and the stretches inside a pass that meet none.
    Stretches,
}

/// The words a setup's `skip` holds: what its runs leave out.
pub(crate) const SKIPS: [(&str, Skips); 2] =
    [("air", Skips::Passes), ("stretches", Skips::Stretches)];

/// The fields a run says stock to leave with: on what is neither a
/// floor nor walls a floor ends at, on a floor, and on such walls.
pub(crate) const LEAVES: [&str; 3] = ["leave", "leave_floor", "leave_wall"];

/// The words a run's `wear` holds, and whether each says the run is cut
/// with wear compensation.
pub(crate) const WEARS: [(&str, bool); 2] = [("on", true), ("off", false)];

/// The words of a table of words and what each stands for.
const fn words<T, const N: usize>(table: &[(&'static str, T); N]) -> [&'static str; N] {
    let mut out = [""; N];
    let mut i = 0;
    while i < N {
        out[i] = table[i].0;
        i += 1;
    }
    out
}

const DIRECTION_WORDS: [&str; 2] = words(&DIRECTIONS);
const SIDE_WORDS: [&str; 2] = words(&SIDES);
const COOLANT_WORDS: [&str; 2] = words(&COOLANTS);
const ENTRY_WORDS: [&str; 3] = words(&ENTRIES);
const RESTATE_WORDS: [&str; 4] = words(&RESTATES);
const HEADER_WORDS: [&str; 2] = words(&HEADERS);
const SKIP_WORDS: [&str; 2] = words(&SKIPS);
const WEAR_WORDS: [&str; 2] = words(&WEARS);

/// What a word of a table stands for, if it is one of its words.
pub(crate) fn chosen<T: Copy>(table: &[(&str, T)], word: &str) -> Option<T> {
    table
        .iter()
        .find(|(said, _)| *said == word)
        .map(|(_, v)| *v)
}

/// What a field holds, as its value is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holds {
    /// A number.
    Number,
    /// A whole number, nought or more.
    Count,
    /// Two numbers with a space between them: a point drawn in a frame,
    /// or a thread's diameter and its pitch.
    Pair,
    /// Three numbers with spaces between them: a point or a direction.
    Triple,
    /// Text between quotes, with no quote in it.
    Quoted,
    /// The machine's word for a work offset: one word.
    Offset,
    /// One of these words.
    Words(&'static [&'static str]),
    /// The names of things the project declares.
    Names(Names),
}

/// What a field that names things declared may name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Names {
    /// The kind of statement that declares them.
    pub line: Line,
    /// Which of its kinds they may be, by their kind words. Empty when
    /// they may be of any, and for a kind of statement with no kind word.
    pub only: &'static [&'static str],
    /// True when it may name more than one, with spaces between them.
    pub several: bool,
}

impl Names {
    /// Whether a thing of this kind, by its kind word, may be named.
    pub fn allows(&self, kind: Option<&str>) -> bool {
        self.only.is_empty() || kind.is_some_and(|kind| self.only.contains(&kind))
    }

    /// The kind words of the things that may be named, all of its kinds
    /// where any will do. Empty for a kind of statement with no kind word.
    pub fn kinds(&self) -> Vec<&'static str> {
        TAKES
            .iter()
            .filter(|takes| takes.line == self.line)
            .filter_map(|takes| takes.kind)
            .filter(|kind| self.allows(Some(kind)))
            .collect()
    }
}

/// What one kind of statement is written with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Takes {
    /// The kind of statement it is.
    pub line: Line,
    /// The word that says which of its kind it is, as `Endmill` does of a
    /// tool. Nothing for a statement whose kind has no such word.
    pub kind: Option<&'static str>,
    /// Whether it has a name of its own.
    pub named: bool,
    /// The fields it must have, in the order they are best written.
    pub needs: &'static [&'static str],
    /// The fields it may have. Some go only beside another or only with
    /// what certain others say, which reading the statement tells.
    pub may: &'static [&'static str],
    /// Whether its bracket holds rows.
    pub rows: bool,
}

/// A kind of tool: what it needs past its diameter, and what it may say
/// besides what every tool may: how wide its shank is, how far it sticks
/// out of its holder and how wide that holder is.
macro_rules! tool {
    ($kind:literal, [$($needs:literal),*], [$($may:literal),*]) => {
        Takes {
            line: Line::Tool,
            kind: Some($kind),
            named: true,
            needs: &["dia", $($needs),*],
            may: &[
                $($may,)*
                "holder_nose_dia",
                "holder_nose_len",
                "holder_body_dia",
                "shank_dia",
                "stickout",
                "gauge_len",
                "overall_len",
                "holder",
                "seated",
                "flute_count",
            ],
            rows: false,
        }
    };
}

const fn takes(
    line: Line,
    kind: Option<&'static str>,
    needs: &'static [&'static str],
    may: &'static [&'static str],
) -> Takes {
    Takes {
        line,
        kind,
        named: matches!(
            line,
            Line::Setup | Line::Fixture | Line::Frame | Line::Curve | Line::Surface
        ),
        needs,
        may,
        rows: false,
    }
}

/// What every statement a project may hold is written with, the kinds in
/// the order they are read.
pub const TAKES: [Takes; 32] = [
    takes(Line::Units, None, &[], &[]),
    takes(Line::Machine, None, &[], &[]),
    takes(
        Line::Stock,
        Some("Box"),
        &["w", "l", "h", "x", "y", "z"],
        &[],
    ),
    takes(
        Line::Stock,
        Some("Cylinder"),
        &["dia", "h", "base", "axis"],
        &[],
    ),
    Takes {
        line: Line::Holder,
        kind: None,
        named: true,
        needs: &["length", "bore_dia", "bore_depth", "grip", "takes"],
        may: &[],
        rows: true,
    },
    tool!(
        "Endmill",
        [],
        ["corner_radius", "flute_len", "neck_dia", "neck_len"]
    ),
    tool!("Ballmill", [], ["flute_len", "neck_dia", "neck_len"]),
    tool!("Drill", [], ["point", "flute_len", "neck_dia", "neck_len"]),
    tool!("TSlotCutter", ["flute_len", "neck_dia", "neck_len"], []),
    tool!(
        "CornerRounder",
        ["radius", "effective_dia", "gauge_z", "pilot"],
        ["radius_error", "trail_wall", "trail_face"]
    ),
    tool!(
        "ChamferMill",
        ["angle", "gauge_dia", "gauge_z", "tip_dia"],
        ["angle_error"]
    ),
    tool!(
        "Tap",
        ["pitch", "hole_dia"],
        ["flute_len", "neck_dia", "neck_len"]
    ),
    tool!("Reamer", [], ["flute_len", "neck_dia", "neck_len"]),
    tool!("BoringBar", [], ["flute_len", "neck_dia", "neck_len"]),
    takes(
        Line::Setup,
        None,
        &["offset", "sits"],
        &[
            "x",
            "z",
            "restate",
            "header",
            "skip",
            "feed_height",
            "fast_feed",
        ],
    ),
    takes(
        Line::Fixture,
        Some("Box"),
        &["setup", "w", "l", "h", "x", "y", "z"],
        &[],
    ),
    takes(
        Line::Fixture,
        Some("Cylinder"),
        &["setup", "dia", "h", "base", "axis"],
        &[],
    ),
    takes(Line::Frame, None, &["origin", "normal", "u"], &[]),
    Takes {
        rows: true,
        ..takes(Line::Curve, Some("Loop"), &["frame"], &[])
    },
    takes(
        Line::Curve,
        Some("Circle"),
        &["frame", "centre", "dia"],
        &["thread"],
    ),
    takes(Line::Surface, Some("Region"), &["loop"], &["less"]),
    takes(
        Line::Surface,
        Some("Extrude"),
        &["loop", "low", "high", "side"],
        &["less", "within", "point", "chamfer", "round", "foot_round"],
    ),
    takes(Line::Surface, Some("Ruled"), &["low", "high", "side"], &[]),
    takes(
        Line::Run,
        Some("Face"),
        &[
            "setup", "tool", "on", "stepover", "stepdown", "feed", "plunge", "lift", "spindle",
            "coolant",
        ],
        &["leave_floor"],
    ),
    takes(
        Line::Run,
        Some("Pocket"),
        &[
            "setup",
            "tool",
            "floor",
            "stepover",
            "stepdown",
            "direction",
            "entry",
            "feed",
            "plunge",
            "lift",
            "spindle",
            "coolant",
        ],
        &["ramp", "helix", "chord", "leave_floor", "leave_wall"],
    ),
    takes(
        Line::Run,
        Some("Side"),
        &[
            "setup",
            "tool",
            "walls",
            "stepdown",
            "direction",
            "feed",
            "plunge",
            "lift",
            "spindle",
            "coolant",
        ],
        &[
            "chord",
            "lead",
            "leave_wall",
            "leave",
            "stepover",
            "width",
            "spring",
            "entry",
            "ramp",
            "helix",
            "leave_floor",
            "wear",
        ],
    ),
    takes(
        Line::Run,
        Some("Edge"),
        &[
            "setup",
            "tool",
            "walls",
            "direction",
            "feed",
            "plunge",
            "lift",
            "spindle",
            "coolant",
        ],
        &["chord", "lead"],
    ),
    takes(
        Line::Run,
        Some("Drill"),
        &[
            "setup", "tool", "holes", "depth", "feed", "lift", "spindle", "coolant",
        ],
        &["peck", "back"],
    ),
    takes(
        Line::Run,
        Some("Spot"),
        &[
            "setup", "tool", "holes", "feed", "lift", "spindle", "coolant",
        ],
        &["depth", "mouth", "chamfer", "dwell"],
    ),
    takes(
        Line::Run,
        Some("Tap"),
        &[
            "setup", "tool", "holes", "depth", "lift", "spindle", "coolant",
        ],
        &[],
    ),
    takes(
        Line::Run,
        Some("Ream"),
        &[
            "setup", "tool", "holes", "depth", "feed", "lift", "spindle", "coolant",
        ],
        &["out", "dwell"],
    ),
    takes(
        Line::Run,
        Some("Bore"),
        &[
            "setup", "tool", "holes", "depth", "feed", "lift", "spindle", "coolant",
        ],
        &["out", "dwell"],
    ),
];

impl Takes {
    /// The statement begun: its words, and in its bracket each field it
    /// must have with no value yet. `name` is the name it is given, where
    /// it has one. The unit is begun as millimetres.
    pub fn begun(&self, name: &str) -> String {
        match self.line {
            Line::Units => return "units mm".to_string(),
            Line::Machine => return "machine \"\"".to_string(),
            _ => {}
        }
        let mut words = vec![self.line.word()];
        if self.named {
            words.push(name);
        }
        words.extend(self.kind);
        let fields: Vec<String> = self.needs.iter().map(|f| format!("{f}=")).collect();
        format!("{}({})", words.join(" "), fields.join(", "))
    }

    /// What a field of it holds. None for a field it does not have.
    pub fn holds(&self, field: &str) -> Option<Holds> {
        if !self.needs.contains(&field) && !self.may.contains(&field) {
            return None;
        }
        let names = |line, only, several| {
            Holds::Names(Names {
                line,
                only,
                several,
            })
        };
        Some(match (self.line, field) {
            (Line::Stock | Line::Fixture, "base" | "axis") => Holds::Triple,
            (Line::Fixture, "setup") => names(Line::Setup, &[], false),
            (Line::Tool, "holder") => names(Line::Holder, &[], false),
            (Line::Holder, "takes") => Holds::Pair,
            (Line::Tool, "flute_count") | (Line::Run, "spring") => Holds::Count,
            (Line::Setup, "offset") => Holds::Offset,
            (Line::Setup, "restate") => Holds::Words(&RESTATE_WORDS),
            (Line::Setup, "header") => Holds::Words(&HEADER_WORDS),
            (Line::Setup, "skip") => Holds::Words(&SKIP_WORDS),
            (Line::Setup, "feed_height" | "fast_feed") => Holds::Number,
            (Line::Setup | Line::Frame, _) => Holds::Triple,
            (Line::Curve, "frame") => names(Line::Frame, &[], false),
            (Line::Curve, "centre" | "thread") => Holds::Pair,
            (Line::Surface, "loop" | "within") => names(Line::Curve, &[], false),
            (Line::Surface, "low" | "high") if self.kind == Some("Ruled") => {
                names(Line::Curve, &[], false)
            }
            (Line::Surface, "less") => names(Line::Curve, &[], true),
            (Line::Surface, "side") => Holds::Words(&SIDE_WORDS),
            (Line::Run, "setup") => names(Line::Setup, &[], false),
            (Line::Run, "tool") if self.kind == Some("Drill") => {
                names(Line::Tool, &["Drill"], false)
            }
            (Line::Run, "tool") if self.kind == Some("Spot") => {
                names(Line::Tool, &["Drill", "ChamferMill"], false)
            }
            (Line::Run, "tool") if self.kind == Some("Tap") => names(Line::Tool, &["Tap"], false),
            (Line::Run, "tool") if self.kind == Some("Ream") => {
                names(Line::Tool, &["Reamer"], false)
            }
            (Line::Run, "tool") if self.kind == Some("Bore") => {
                names(Line::Tool, &["BoringBar"], false)
            }
            (Line::Run, "tool") => names(Line::Tool, &[], false),
            (Line::Run, "on" | "floor") => names(Line::Surface, &["Region"], false),
            (Line::Run, "walls") if self.kind == Some("Side") => {
                names(Line::Surface, &["Extrude", "Ruled"], false)
            }
            (Line::Run, "walls") => names(Line::Surface, &["Extrude"], false),
            (Line::Run, "holes") => names(Line::Curve, &["Circle"], true),
            (Line::Run, "direction") => Holds::Words(&DIRECTION_WORDS),
            (Line::Run, "entry") => Holds::Words(&ENTRY_WORDS),
            (Line::Run, "coolant") => Holds::Words(&COOLANT_WORDS),
            (Line::Run, "wear") => Holds::Words(&WEAR_WORDS),
            _ => Holds::Number,
        })
    }

    /// The field a run names what it cuts in, and what it may name there.
    /// None for a statement that is no run.
    pub fn target(&self) -> Option<(&'static str, Names)> {
        if self.line != Line::Run {
            return None;
        }
        self.needs
            .iter()
            .find_map(|field| match self.holds(field)? {
                Holds::Names(names) if matches!(names.line, Line::Surface | Line::Curve) => {
                    Some((*field, names))
                }
                _ => None,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Fault, Project};
    use bedev_tool::ToolError;

    /// A project with something of everything a statement may name.
    const BASE: &str = "\
units mm
stock Box(w=40, l=40, h=10, x=0, y=0, z=0)
holder Chuck(length=10, bore_dia=10, bore_depth=10, grip=5, takes=3 10, 0 20, 10 20)
tool T1 Endmill(dia=6)
tool T2 TSlotCutter(dia=20, flute_len=3, neck_dia=8, neck_len=20)
tool T3 Drill(dia=5, point=118, flute_len=30)
tool T4 Tap(dia=6, pitch=1, hole_dia=5)
tool T5 Reamer(dia=5)
tool T6 BoringBar(dia=5)
setup Top(offset=G54, sits=0 0 0)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Outer Loop(frame=Deck, 5 5, 35 5, 35 35, 5 35)
curve Inner Circle(frame=Deck, centre=20 20, dia=5)
curve Round Circle(frame=Deck, centre=20 20, dia=10)
frame Lid(origin=0 0 5, normal=0 0 1, u=1 0 0)
curve Upper Loop(frame=Lid, 6 6, 34 6, 34 34, 6 34)
surface Floor Region(loop=Outer)
surface Walls Extrude(loop=Outer, low=-5, high=0, side=inside, chamfer=1)
surface Lean Ruled(low=Outer, high=Upper, side=inside)
";

    /// A value a field of a statement may have.
    fn value(takes: &Takes, field: &str) -> &'static str {
        match (takes.line, takes.kind.unwrap_or(""), field) {
            (Line::Stock | Line::Fixture, _, "x" | "y" | "z") => "0",
            (Line::Setup, _, "x") => "1 0 0",
            (Line::Holder, _, "takes") => "3 10",
            (Line::Holder, _, "grip") => "5",
            (Line::Setup, _, "z") => "0 0 1",
            (Line::Tool, "ChamferMill", "dia") => "12",
            (Line::Tool, "ChamferMill", "gauge_z") => "3.75",
            (Line::Tool, "CornerRounder", "dia") => "6",
            (Line::Tool, "TSlotCutter", "dia") => "20",
            (Line::Tool, "TSlotCutter", "flute_len") => "3",
            (Line::Run, "Side", "tool") => "T2",
            (Line::Run, "Drill" | "Spot", "tool") => "T3",
            (Line::Run, "Tap", "tool") => "T4",
            (Line::Run, "Ream", "tool") => "T5",
            (Line::Run, "Bore", "tool") => "T6",
            (Line::Tool, "Tap", "hole_dia") => "8",
            (_, _, "tool") => "T1",
            (_, _, "holder") => "\"ER20\"",
            (_, _, "base" | "sits" | "origin") => "0 0 0",
            (_, _, "axis" | "normal") => "0 0 1",
            (_, _, "u") => "1 0 0",
            (_, _, "offset") => "G54",
            (_, _, "frame") => "Deck",
            (_, _, "centre") => "20 20",
            (_, _, "thread") => "12 1.75",
            (_, _, "loop") => "Outer",
            (_, _, "less" | "holes") => "Inner",
            (_, _, "within") => "Round",
            (_, _, "side") => "inside",
            (_, _, "setup") => "Top",
            (_, _, "on" | "floor") => "Floor",
            (_, _, "walls") => "Walls",
            (_, _, "direction") => "climb",
            (_, _, "entry") => "plunge",
            (_, _, "coolant" | "wear") => "on",
            (Line::Surface, "Ruled", "low") => "Outer",
            (Line::Surface, "Ruled", "high") => "Upper",
            (_, _, "low") => "-5",
            (_, _, "high") => "0",
            (_, _, "angle") => "90",
            (_, _, "point") => "118",
            (_, _, "gauge_dia" | "neck_dia") => "8",
            (_, _, "tip_dia") => "0.5",
            (_, _, "effective_dia") => "4",
            (_, _, "gauge_z") => "2",
            (_, _, "pilot") => "3.9",
            (_, _, "flute_count") => "2",
            (_, _, "angle_error" | "radius_error" | "trail_wall" | "trail_face") => "0",
            (_, _, "neck_len" | "stickout" | "gauge_len") => "30",
            (_, _, "overall_len") => "75",
            (_, _, "radius" | "chamfer" | "round" | "foot_round" | "corner_radius") => "1",
            _ => "10",
        }
    }

    /// What reading says of the base with this statement in it, made of
    /// these fields.
    fn reading(takes: &Takes, fields: &[&str]) -> Result<Project, Fault> {
        reading_as(takes, fields, &[])
    }

    /// What reading says of the base with this statement in it, made of
    /// these fields and those given, which hold the values given.
    fn reading_as(
        takes: &Takes,
        fields: &[&str],
        given: &[(&str, &str)],
    ) -> Result<Project, Fault> {
        let begun = Takes {
            needs: &[],
            ..*takes
        }
        .begun(if takes.line == Line::Tool {
            "T9"
        } else {
            "New"
        });
        // A run is read with what it needs given what it says, as a
        // spot is with its depth where nothing else says how deep.
        let mut fields = fields.to_vec();
        if takes.line == Line::Run {
            let base = Project::read(BASE).expect("the base reads");
            let mut said: Vec<(&str, &str)> =
                fields.iter().map(|f| (*f, value(takes, f))).collect();
            said.extend(given);
            let needed = takes.needs_given(&base, &said);
            fields.extend(
                needed
                    .into_iter()
                    .filter(|f| !said.iter().any(|(s, _)| s == f)),
            );
        }
        let given_as = |field: &str| given.iter().find(|(name, _)| *name == field);
        let mut held: Vec<String> = fields
            .iter()
            .filter(|field| given_as(field).is_none())
            .map(|field| format!("{field}={}", value(takes, field)))
            .collect();
        held.extend(given.iter().map(|(field, said)| format!("{field}={said}")));
        match (takes.rows, takes.line) {
            (true, Line::Holder) => held.extend(["0 20", "10 20"].map(String::from)),
            (true, _) => held.extend(["0 0", "9 0", "9 9"].map(String::from)),
            (false, _) => {}
        }
        let said = match begun.strip_suffix("()") {
            Some(words) => format!("{words}({})", held.join(", ")),
            None => begun.replace("\"\"", "\"mill.machine\""),
        };
        // A statement there is one of takes the place of the base's.
        let base: String = BASE
            .lines()
            .filter(|line| !(takes.line <= Line::Stock && line.starts_with(takes.line.word())))
            .map(|line| format!("{line}\n"))
            .collect();
        Project::read(&format!("{base}{said}\n")).map_err(|e| e.fault)
    }

    #[test]
    fn a_statement_with_what_it_needs_reads_and_without_any_of_it_does_not() {
        for takes in &TAKES {
            let read = reading(takes, takes.needs);
            assert!(read.is_ok(), "{takes:?}: {read:?}");
            for left_out in takes.needs {
                let rest: Vec<&str> = takes
                    .needs
                    .iter()
                    .copied()
                    .filter(|f| f != left_out)
                    .collect();
                assert!(reading(takes, &rest).is_err(), "{takes:?} {left_out}");
            }
        }
    }

    #[test]
    fn the_fields_listed_are_the_ones_there_are() {
        let mut all: Vec<&str> = TAKES
            .iter()
            .flat_map(|takes| takes.needs.iter().chain(takes.may))
            .copied()
            .collect();
        all.sort_unstable();
        all.dedup();
        for takes in TAKES.iter().filter(|takes| takes.line > Line::Machine) {
            for field in &all {
                if takes.needs.contains(field) {
                    assert!(!takes.may.contains(field), "{takes:?} {field}");
                    continue;
                }
                // An old word of it is read, as the word that took its
                // place, and is none of its fields.
                let old = crate::read::OLD.iter().any(|old| {
                    old.was == *field
                        && matches!(old.of, crate::text::Of::Field { line, kind }
                            if line == takes.line.word() && kind.is_none_or(|k| Some(k) == takes.kind))
                });
                if old {
                    assert!(!takes.may.contains(field), "{takes:?} {field}");
                    continue;
                }
                let mut fields = takes.needs.to_vec();
                fields.push(field);
                // A field no such statement has, or a tool's that tools of
                // another kind have.
                let mut read = reading(takes, &fields);
                // What it goes only beside is put beside it.
                while let Err(Fault::Tool(ToolError::Needs { field: beside, .. })) = read {
                    if fields.contains(&beside) {
                        break;
                    }
                    fields.push(beside);
                    read = reading(takes, &fields);
                }
                let unknown = match read {
                    Err(Fault::Field(name)) => name == *field,
                    Err(Fault::Tool(ToolError::Conflicts { field: name, with })) => {
                        fields.contains(&name) && Some(with) == takes.kind
                    }
                    _ => false,
                };
                assert_eq!(unknown, !takes.may.contains(field), "{takes:?} {field}");
            }
        }
    }

    #[test]
    fn the_kinds_listed_are_the_ones_there_are() {
        for line in Line::ALL {
            let kinds: Vec<&str> = TAKES
                .iter()
                .filter(|takes| takes.line == line)
                .filter_map(|takes| takes.kind)
                .collect();
            let Some(known) = TAKES.iter().find(|t| t.line == line && t.kind.is_some()) else {
                assert_eq!(TAKES.iter().filter(|t| t.line == line).count(), 1);
                continue;
            };
            let none = Takes {
                kind: Some("None"),
                ..*known
            };
            let Err(Fault::Kind { kinds: said, .. }) = reading(&none, none.needs) else {
                panic!("{line:?} has a kind `None`");
            };
            let said: Vec<&str> = said.split('`').skip(1).step_by(2).collect();
            let (mut kinds, mut said) = (kinds, said);
            kinds.sort_unstable();
            said.sort_unstable();
            assert_eq!(kinds, said);
        }
    }

    #[test]
    fn a_statement_is_begun_with_its_name_and_what_it_needs() {
        let begun = |line: Line, kind: Option<&str>| {
            let found = TAKES.iter().find(|t| t.line == line && t.kind == kind);
            found.expect("listed").begun("T4")
        };
        assert_eq!(begun(Line::Tool, Some("Endmill")), "tool T4 Endmill(dia=)");
        assert_eq!(begun(Line::Setup, None), "setup T4(offset=, sits=)");
        assert_eq!(
            begun(Line::Run, Some("Drill")),
            "run Drill(setup=, tool=, holes=, depth=, feed=, lift=, spindle=, coolant=)"
        );
        assert_eq!(begun(Line::Units, None), "units mm");
    }

    /// Every field a statement of this kind has, those it needs first.
    fn fields(takes: &Takes) -> impl Iterator<Item = &'static str> {
        takes.needs.iter().chain(takes.may).copied()
    }

    /// The fields a statement goes only with beside this one, as it needs
    /// them to be read at all, with their values: what it goes together
    /// with, and what it goes only with what others say.
    fn beside(takes: &Takes, field: &str) -> Vec<(&'static str, &'static str)> {
        let mut beside: Vec<(&str, &str)> = match (takes.line, field) {
            // What is left on walls is said so only of walls that lean.
            (Line::Run, "leave") => vec![("walls", "Lean")],
            // A tool is seated in a holder it names, from its own length.
            (Line::Tool, "holder") => vec![("seated", "10"), ("overall_len", "75")],
            (Line::Tool, "seated") => vec![("holder", "Chuck"), ("overall_len", "75")],
            (Line::Setup, "fast_feed") => vec![("feed_height", "2")],
            (Line::Run, "ramp") => vec![("entry", "ramp")],
            (Line::Run, "helix") => vec![("entry", "helix"), ("ramp", "5")],
            (Line::Surface, "within") => vec![("side", "outside")],
            _ => vec![],
        };
        let together = takes.together(field).iter().filter(|f| **f != field);
        beside.extend(together.map(|f| (*f, value(takes, f))));
        beside
    }

    /// What reading says of a statement made of what it needs, with this
    /// field holding this value.
    fn reading_field(takes: &Takes, field: &'static str, said: &str) -> Result<Project, Fault> {
        let mut fields = takes.needs.to_vec();
        let mut given: Vec<(&str, &str)> = beside(takes, field);
        given.push((field, said));
        let mut read = reading_as(takes, &fields, &given);
        // What a tool's field goes only beside is put beside it.
        while let Err(Fault::Tool(ToolError::Needs { field: with, .. })) = read {
            if fields.contains(&with) || with == field {
                break;
            }
            fields.push(with);
            read = reading_as(takes, &fields, &given);
        }
        read
    }

    #[test]
    fn every_field_says_what_it_holds() {
        let all: Vec<&str> = TAKES.iter().flat_map(fields).collect();
        for takes in &TAKES {
            for field in &all {
                let has = takes.needs.contains(field) || takes.may.contains(field);
                assert_eq!(takes.holds(field).is_some(), has, "{takes:?} {field}");
            }
        }
    }

    #[test]
    fn what_a_field_holds_is_what_reading_takes() {
        for takes in TAKES.iter().filter(|takes| takes.line > Line::Machine) {
            for field in fields(takes) {
                let holds = takes.holds(field).expect("described");
                let wrong = match holds {
                    Holds::Number => "x",
                    Holds::Count => "1.5",
                    Holds::Pair => "1",
                    Holds::Triple => "1 2",
                    Holds::Quoted => "ER20",
                    Holds::Offset => "G 54",
                    Holds::Words(_) => "x",
                    Holds::Names(_) => continue,
                };
                let read = reading_field(takes, field, wrong);
                assert_eq!(read.err(), Some(Fault::Value(field)), "{takes:?} {field}");
                let right = match holds {
                    Holds::Words(words) => words.to_vec(),
                    _ => vec![value(takes, field)],
                };
                for said in right {
                    let read = reading_field(takes, field, said);
                    let refused = read.err().filter(|fault| *fault == Fault::Value(field));
                    assert_eq!(refused, None, "{takes:?} {field}={said}");
                }
            }
        }
    }

    #[test]
    fn a_field_that_names_things_names_what_reading_takes() {
        // What the base declares, by the kind of statement, with each
        // one's kind word.
        let project = Project::read(BASE).expect("the base reads");
        let declared = |line: Line| -> Vec<(String, Option<String>)> {
            let placed = project.statements.iter().filter(|s| s.line == line);
            placed
                .map(|s| {
                    (
                        s.name.clone().unwrap_or_default(),
                        s.kind.as_ref().map(|k| k.text.clone()),
                    )
                })
                .collect()
        };
        let mut seen = 0;
        for takes in TAKES.iter().filter(|takes| takes.line > Line::Machine) {
            for field in fields(takes) {
                let Some(Holds::Names(names)) = takes.holds(field) else {
                    continue;
                };
                seen += 1;
                match reading_field(takes, field, "?1 ?2") {
                    Err(Fault::NoSuch { what, name }) => {
                        assert_eq!(Line::of(what), Some(names.line), "{takes:?} {field}");
                        assert_eq!(name == "?1", names.several, "{takes:?} {field}");
                    }
                    other => panic!("{takes:?} {field}: {other:?}"),
                }
                let all = declared(names.line);
                assert!(!all.is_empty(), "{takes:?} {field}");
                for (name, kind) in all {
                    let read = reading_field(takes, field, &name);
                    let refused = matches!(
                        read,
                        Err(Fault::WrongKind(_)
                            | Fault::NotDrill { .. }
                            | Fault::NotTool { .. }
                            | Fault::NotCircle(_))
                    );
                    let allowed = names.allows(kind.as_deref());
                    assert_eq!(refused, !allowed, "{takes:?} {field}={name}: {read:?}");
                }
            }
        }
        assert!(seen > 10);
    }

    #[test]
    fn the_kinds_a_field_may_name_are_listed_whole() {
        let run = |kind| {
            TAKES
                .iter()
                .find(|t| t.line == Line::Run && t.kind == Some(kind))
        };
        let drill = run("Drill").expect("listed");
        let Some(Holds::Names(tools)) = drill.holds("tool") else {
            panic!("a drill names its tool");
        };
        assert_eq!(tools.kinds(), ["Drill"]);
        let side = run("Side").expect("listed");
        let Some(Holds::Names(tools)) = side.holds("tool") else {
            panic!("a run names its tool");
        };
        assert_eq!(tools.kinds().len(), 9);
        let spot = run("Spot").expect("listed");
        let Some(Holds::Names(tools)) = spot.holds("tool") else {
            panic!("a spot names its tool");
        };
        assert_eq!(tools.kinds(), ["Drill", "ChamferMill"]);
        for (kind, tool) in [("Tap", "Tap"), ("Ream", "Reamer"), ("Bore", "BoringBar")] {
            let Some(Holds::Names(tools)) = run(kind).expect("listed").holds("tool") else {
                panic!("a run names its tool");
            };
            assert_eq!(tools.kinds(), [tool]);
        }
        let Some(Holds::Names(setups)) = side.holds("setup") else {
            panic!("a run names its setup");
        };
        assert!(setups.kinds().is_empty() && setups.allows(None));
    }

    #[test]
    fn a_run_names_what_it_cuts_in_one_field() {
        let targets: Vec<(&str, &str, Line, Vec<&str>, bool)> = TAKES
            .iter()
            .filter_map(|takes| {
                let (field, names) = takes.target()?;
                let kind = takes.kind.expect("a run has a kind");
                Some((kind, field, names.line, names.kinds(), names.several))
            })
            .collect();
        assert_eq!(
            targets,
            [
                ("Face", "on", Line::Surface, vec!["Region"], false),
                ("Pocket", "floor", Line::Surface, vec!["Region"], false),
                (
                    "Side",
                    "walls",
                    Line::Surface,
                    vec!["Extrude", "Ruled"],
                    false
                ),
                ("Edge", "walls", Line::Surface, vec!["Extrude"], false),
                ("Drill", "holes", Line::Curve, vec!["Circle"], true),
                ("Spot", "holes", Line::Curve, vec!["Circle"], true),
                ("Tap", "holes", Line::Curve, vec!["Circle"], true),
                ("Ream", "holes", Line::Curve, vec!["Circle"], true),
                ("Bore", "holes", Line::Curve, vec!["Circle"], true),
            ]
        );
    }

    #[test]
    fn what_a_project_has_one_of_is_refused_twice() {
        for takes in TAKES.iter().filter(|takes| takes.line > Line::Machine) {
            let base = takes.line <= Line::Stock;
            let doubled = |text: &str| {
                let first = text.lines().find(|l| l.starts_with(takes.line.word()));
                format!("{text}{}\n", first.unwrap_or_default())
            };
            if base {
                let read = Project::read(&doubled(BASE)).map_err(|e| e.fault);
                assert!(matches!(read, Err(Fault::Twice(_))), "{takes:?}");
            }
            assert_eq!(takes.line.once(), base, "{takes:?}");
        }
        for line in [Line::Units, Line::Machine] {
            assert!(line.once());
            let said = if line == Line::Units {
                "units mm"
            } else {
                "machine \"mill.machine\""
            };
            let read = Project::read(&format!("{BASE}{said}\n{said}\n")).map_err(|e| e.fault);
            assert!(matches!(read, Err(Fault::Twice(_))), "{line:?}");
        }
        assert!(!Line::Tool.once() && !Line::Run.once());
    }
}
