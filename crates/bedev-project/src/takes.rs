//! What each kind of statement is written with, as a list: for something
//! that offers statements to be written, and knows no name one may hold.

use crate::Line;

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
/// besides what every tool may.
macro_rules! tool {
    ($kind:literal, [$($needs:literal),*], [$($may:literal),*]) => {
        Takes {
            line: Line::Tool,
            kind: Some($kind),
            named: true,
            needs: &["dia", $($needs),*],
            may: &[$($may,)* "shank_dia", "stickout", "gauge_len", "holder", "flute_count"],
            rows: false,
        }
    };
}

/// A kind of tool whose sides stand straight above its cutter, which may
/// say where they step in and how wide its holder is, as one ground to a
/// form may not.
macro_rules! rod {
    ($kind:literal, [$($needs:literal),*], [$($may:literal),*]) => {
        tool!(
            $kind,
            [$($needs),*],
            [$($may,)* "holder_nose_dia", "holder_nose_len", "holder_body_dia"]
        )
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
            Line::Setup | Line::Frame | Line::Curve | Line::Surface
        ),
        needs,
        may,
        rows: false,
    }
}

/// What every statement a project may hold is written with, the kinds in
/// the order they are read.
pub const TAKES: [Takes; 21] = [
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
    rod!(
        "Endmill",
        [],
        ["corner_radius", "flute_len", "neck_dia", "neck_len"]
    ),
    rod!("Ballmill", [], ["flute_len", "neck_dia", "neck_len"]),
    rod!("Drill", [], ["point", "flute_len", "neck_dia", "neck_len"]),
    rod!("TSlotCutter", ["flute_len", "neck_dia", "neck_len"], []),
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
    takes(Line::Setup, None, &["offset", "sits"], &["x", "z"]),
    takes(Line::Frame, None, &["origin", "normal", "u"], &[]),
    Takes {
        rows: true,
        ..takes(Line::Curve, Some("Loop"), &["frame"], &[])
    },
    takes(
        Line::Curve,
        Some("Circle"),
        &["frame", "centre", "dia"],
        &[],
    ),
    takes(Line::Surface, Some("Region"), &["loop"], &["less"]),
    takes(
        Line::Surface,
        Some("Extrude"),
        &["loop", "low", "high", "side"],
        &["less", "within", "point", "chamfer", "round", "foot_round"],
    ),
    takes(
        Line::Run,
        Some("Face"),
        &[
            "setup", "tool", "on", "stepover", "stepdown", "feed", "plunge", "lift", "spindle",
            "coolant",
        ],
        &["leave"],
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
        &["ramp", "helix", "chord", "leave"],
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
        &["chord", "lead", "leave", "stepover"],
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
tool T1 Endmill(dia=6)
tool T2 TSlotCutter(dia=20, flute_len=3, neck_dia=8, neck_len=20)
tool T3 Drill(dia=5, point=118, flute_len=30)
setup Top(offset=G54, sits=0 0 0)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Outer Loop(frame=Deck, 5 5, 35 5, 35 35, 5 35)
curve Inner Circle(frame=Deck, centre=20 20, dia=5)
curve Round Circle(frame=Deck, centre=20 20, dia=10)
surface Floor Region(loop=Outer)
surface Walls Extrude(loop=Outer, low=-5, high=0, side=inside, chamfer=1)
";

    /// A value a field of a statement may have.
    fn value(takes: &Takes, field: &str) -> &'static str {
        match (takes.line, takes.kind.unwrap_or(""), field) {
            (Line::Stock, _, "x" | "y" | "z") => "0",
            (Line::Setup, _, "x") => "1 0 0",
            (Line::Setup, _, "z") => "0 0 1",
            (Line::Tool, "ChamferMill", "dia") => "12",
            (Line::Tool, "ChamferMill", "gauge_z") => "3.75",
            (Line::Tool, "CornerRounder", "dia") => "6",
            (Line::Tool, "TSlotCutter", "dia") => "20",
            (Line::Tool, "TSlotCutter", "flute_len") => "3",
            (Line::Run, "Side", "tool") => "T2",
            (Line::Run, "Drill", "tool") => "T3",
            (_, _, "tool") => "T1",
            (_, _, "holder") => "\"ER20\"",
            (_, _, "base" | "sits" | "origin") => "0 0 0",
            (_, _, "axis" | "normal") => "0 0 1",
            (_, _, "u") => "1 0 0",
            (_, _, "offset") => "G54",
            (_, _, "frame") => "Deck",
            (_, _, "centre") => "20 20",
            (_, _, "loop") => "Outer",
            (_, _, "less" | "holes") => "Inner",
            (_, _, "within") => "Round",
            (_, _, "side") => "inside",
            (_, _, "setup") => "Top",
            (_, _, "on" | "floor") => "Floor",
            (_, _, "walls") => "Walls",
            (_, _, "direction") => "climb",
            (_, _, "entry") => "plunge",
            (_, _, "coolant") => "on",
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
            (_, _, "radius" | "chamfer" | "round" | "foot_round" | "corner_radius") => "1",
            _ => "10",
        }
    }

    /// What reading says of the base with this statement in it, made of
    /// these fields.
    fn reading(takes: &Takes, fields: &[&str]) -> Result<Project, Fault> {
        let begun = Takes {
            needs: &[],
            ..*takes
        }
        .begun(if takes.line == Line::Tool {
            "T9"
        } else {
            "New"
        });
        let mut held: Vec<String> = fields
            .iter()
            .map(|field| format!("{field}={}", value(takes, field)))
            .collect();
        if takes.rows {
            held.extend(["0 0", "9 0", "9 9"].map(String::from));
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
}
