//! What each kind of statement may be written with, as the project's
//! reader says it: which of its fields name something declared, and what,
//! and how a value of one is written. The window states none of it. It has
//! a small project with each kind of statement in it, changes one value at
//! a time through `bedev-project`, and takes what the reader says.

use std::sync::LazyLock;

use bedev_project::{EditError, Fault, Line, Placed, Project, Spot, Takes, TAKES};

/// A project that reads, with each kind of statement in it that a project
/// may be given more of, each with the fields it may have that name
/// something or are written in words.
const EXAMPLE: &str = "\
units mm
machine \"mill.machine\"
stock Box(w=60, l=60, h=20, x=0, y=0, z=0)
tool T1 Endmill(dia=6, holder=\"ER20\")
tool T2 Ballmill(dia=6, holder=\"ER20\")
tool T3 Drill(dia=5, point=118, flute_len=30, holder=\"ER20\")
tool T4 TSlotCutter(dia=20, flute_len=3, neck_dia=8, neck_len=20, holder=\"ER20\")
tool T5 CornerRounder(dia=6, radius=1, effective_dia=4, gauge_z=2, pilot=3.9, holder=\"ER20\")
tool T6 ChamferMill(dia=12, angle=90, gauge_dia=8, gauge_z=3.75, tip_dia=0.5, holder=\"ER20\")
setup Top(offset=G54, sits=0 0 0, x=1 0 0, z=0 0 1)
frame Deck(origin=0 0 0, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Deck, 5 5, 55 5, 55 55, 5 55)
curve Boss Circle(frame=Deck, centre=20 20, dia=10)
curve Post Circle(frame=Deck, centre=40 40, dia=10)
surface Floor Region(loop=Rim, less=Boss Post)
surface Walls Extrude(loop=Boss, less=Post, within=Rim, low=-5, high=0, side=outside, chamfer=1)
run Face(setup=Top, tool=T1, on=Floor, stepover=4, stepdown=5, feed=600, plunge=200, lift=5, spindle=3000, coolant=on)
run Pocket(setup=Top, tool=T1, floor=Floor, stepover=4, stepdown=5, direction=climb, entry=plunge, chord=0.01, feed=600, plunge=200, lift=5, spindle=3000, coolant=on)
run Side(setup=Top, tool=T1, walls=Walls, stepdown=5, direction=climb, chord=0.01, feed=600, plunge=200, lift=5, spindle=3000, coolant=on)
run Edge(setup=Top, tool=T6, walls=Walls, direction=climb, chord=0.01, feed=600, plunge=200, lift=5, spindle=3000, coolant=on)
run Drill(setup=Top, tool=T3, holes=Boss Post, depth=5, feed=100, lift=5, spindle=2000, coolant=on)
";

/// The statements of the example, as it is read.
static STATEMENTS: LazyLock<Vec<Placed>> =
    LazyLock::new(|| Project::read(EXAMPLE).map_or(Vec::new(), |read| read.statements));

/// Two names nothing in the example has.
const NOBODY: &str = "?1";
const NOTHING: &str = "?1 ?2";

/// What a field names: things the project declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Names {
    /// The kind of statement that declares them.
    pub line: Line,
    /// Which of its kinds they may be. None where it has no such word.
    pub kinds: Vec<&'static str>,
    /// True when it may name more than one, with spaces between them.
    pub several: bool,
}

/// Where a statement of this kind stands in the example, if one does.
fn example(takes: &Takes) -> Option<usize> {
    STATEMENTS.iter().position(|placed| {
        placed.line == takes.line && placed.kind.as_ref().map(|k| k.text.as_str()) == takes.kind
    })
}

/// What the reader says is wrong with the example once one field of a
/// statement holds this, if anything is.
fn fault(statement: usize, field: &str, value: &str) -> Option<Fault> {
    match bedev_project::set(EXAMPLE, statement, Spot::Field(field), value) {
        Err(EditError::Read(e)) => Some(e.fault),
        _ => None,
    }
}

/// What a field of this kind of statement names, if it names something.
pub fn names(takes: &Takes, field: &str) -> Option<Names> {
    let statement = example(takes)?;
    let Some(Fault::NoSuch { what, name }) = fault(statement, field, NOTHING) else {
        return None;
    };
    let line = Line::of(what)?;
    let kinds = TAKES.iter().filter(|named| named.line == line);
    let kinds = kinds.filter_map(|named| {
        let name = STATEMENTS[example(named)?].name.as_deref()?;
        let other = matches!(
            fault(statement, field, name),
            Some(Fault::WrongKind(_) | Fault::NotDrill { .. } | Fault::NotCircle(_))
        );
        named.kind.filter(|_| !other)
    });
    Some(Names {
        line,
        kinds: kinds.collect(),
        several: name == NOBODY,
    })
}

/// A value a field of this kind of statement may have, when it is more
/// than a number.
pub fn written(takes: &Takes, field: &str) -> Option<&'static str> {
    let placed = &STATEMENTS[example(takes)?];
    let value = &placed.fields.iter().find(|f| f.name == field)?.value.text;
    value.parse::<f64>().is_err().then_some(value.as_str())
}

/// True when a project has no more than one statement of this kind.
fn once(line: Line) -> bool {
    let Some(at) = STATEMENTS.iter().position(|placed| placed.line == line) else {
        return false;
    };
    let said = EXAMPLE.lines().nth(STATEMENTS[at].first - 1);
    let again = bedev_project::insert_after(EXAMPLE, at, said.unwrap_or_default());
    matches!(again, Err(EditError::Read(e)) if matches!(e.fault, Fault::Twice(_)))
}

/// The kinds of statement a project that has these may be given.
pub fn offered(has: impl Fn(Line) -> bool) -> Vec<&'static Takes> {
    let taken = Line::ALL.map(|line| has(line) && once(line));
    TAKES
        .iter()
        .filter(|takes| !taken[takes.line as usize])
        .collect()
}

/// True when a change was not refused for how what was put in is written:
/// that it would not stand as one value.
fn stands(changed: &Result<String, EditError>) -> bool {
    match changed {
        Err(EditError::NotOneValue) => false,
        Err(EditError::Read(e)) => !matches!(
            e.fault,
            Fault::Bracket | Fault::Open { .. } | Fault::Twice(_)
        ),
        _ => true,
    }
}

/// True when this would stand as the value of one field.
pub fn is_value(typed: &str) -> bool {
    let stock = STATEMENTS.iter().position(|p| p.line == Line::Stock);
    stock.is_some_and(|at| stands(&bedev_project::set(EXAMPLE, at, Spot::Field("w"), typed)))
}

/// True when this would stand as one row.
pub fn is_row(typed: &str) -> bool {
    let drawn = STATEMENTS.iter().position(|p| !p.rows.is_empty());
    drawn.is_some_and(|at| stands(&bedev_project::insert_row(EXAMPLE, at, 0, typed)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn takes(line: Line, kind: &str) -> &'static Takes {
        let found = TAKES
            .iter()
            .find(|t| t.line == line && t.kind.unwrap_or("") == kind);
        found.expect("listed")
    }

    #[test]
    fn the_example_has_every_kind_of_statement_that_may_be_added() {
        Project::read(EXAMPLE).expect("the example reads");
        for takes in TAKES.iter().filter(|takes| !once(takes.line)) {
            let placed = &STATEMENTS[example(takes).unwrap_or_else(|| panic!("no {takes:?}"))];
            for field in takes.needs {
                let has = placed.fields.iter().any(|f| f.name == *field);
                assert!(has, "{takes:?} {field}");
            }
        }
    }

    #[test]
    fn a_field_that_names_something_says_what() {
        let said = |line, kind: &str, field| {
            let names = names(takes(line, kind), field)?;
            Some((names.line, names.kinds, names.several))
        };
        let tools = vec![
            "Endmill",
            "Ballmill",
            "Drill",
            "TSlotCutter",
            "CornerRounder",
            "ChamferMill",
        ];
        let some = |line, kinds: &[&'static str], several| Some((line, kinds.to_vec(), several));
        for kind in ["Face", "Pocket", "Side", "Edge", "Drill"] {
            assert_eq!(
                said(Line::Run, kind, "setup"),
                some(Line::Setup, &[], false)
            );
        }
        assert_eq!(
            said(Line::Run, "Side", "tool"),
            some(Line::Tool, &tools, false)
        );
        assert_eq!(
            said(Line::Run, "Drill", "tool"),
            some(Line::Tool, &["Drill"], false)
        );
        for (kind, field, cuts) in [
            ("Face", "on", "Region"),
            ("Pocket", "floor", "Region"),
            ("Side", "walls", "Extrude"),
            ("Edge", "walls", "Extrude"),
        ] {
            assert_eq!(
                said(Line::Run, kind, field),
                some(Line::Surface, &[cuts], false)
            );
        }
        assert_eq!(
            said(Line::Run, "Drill", "holes"),
            some(Line::Curve, &["Circle"], true)
        );
        let curves = ["Loop", "Circle"];
        for kind in ["Region", "Extrude"] {
            assert_eq!(
                said(Line::Surface, kind, "loop"),
                some(Line::Curve, &curves, false)
            );
            assert_eq!(
                said(Line::Surface, kind, "less"),
                some(Line::Curve, &curves, true)
            );
        }
        assert_eq!(
            said(Line::Surface, "Extrude", "within"),
            some(Line::Curve, &curves, false)
        );
        for kind in curves {
            assert_eq!(
                said(Line::Curve, kind, "frame"),
                some(Line::Frame, &[], false)
            );
        }
        for (line, kind, field) in [
            (Line::Run, "Pocket", "direction"),
            (Line::Run, "Pocket", "feed"),
            (Line::Run, "Pocket", "helix"),
            (Line::Setup, "", "offset"),
            (Line::Frame, "", "origin"),
            (Line::Tool, "Endmill", "holder"),
        ] {
            assert_eq!(said(line, kind, field), None, "{field}");
        }
    }

    #[test]
    fn a_value_that_is_more_than_a_number_is_shown_written() {
        let run = takes(Line::Run, "Pocket");
        assert_eq!(written(run, "direction"), Some("climb"));
        assert_eq!(written(run, "feed"), None);
        let frame = takes(Line::Frame, "");
        assert_eq!(written(frame, "normal"), Some("0 0 1"));
        let tool = takes(Line::Tool, "Drill");
        assert_eq!(written(tool, "holder"), Some("\"ER20\""));
    }

    #[test]
    fn what_a_project_has_once_is_offered_only_while_it_lacks_it() {
        let lines = |has: &[Line]| {
            let mut lines: Vec<Line> = offered(|line| has.contains(&line))
                .iter()
                .map(|takes| takes.line)
                .collect();
            lines.dedup();
            lines
        };
        assert_eq!(lines(&Line::ALL), Line::ALL[3..]);
        assert_eq!(lines(&[Line::Units, Line::Stock])[0], Line::Machine);
    }

    #[test]
    fn what_would_not_stand_as_one_value_is_none() {
        for value in ["5", "climb", "0 0 1", "H1 H2", "\"ER20\""] {
            assert!(is_value(value), "{value}");
        }
        for value in ["5, lift=2", "5)", "5 # fast", "(5"] {
            assert!(!is_value(value), "{value}");
        }
        for row in ["20 20", "arc 1 2 ccw", "twenty"] {
            assert!(is_row(row), "{row}");
        }
        for row in ["20 20, 30 30", "20 20)", "frame=Deck", "20 # 20"] {
            assert!(!is_row(row), "{row}");
        }
    }
}
