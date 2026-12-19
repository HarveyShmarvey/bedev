//! The outline: every statement of a project in one list, to choose from.

use bedev_project::{Line, Placed, Project, RunReport};
use iced::advanced::widget::Id;
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Element, Fill};

use crate::edit::Act;
use crate::palette::Palette;
use crate::part::Stage;
use crate::Message;

/// One statement as the outline lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The statement, and the lines it stands on.
    pub placed: Placed,
    /// What the outline calls it, after its kind's word: its name, or for a
    /// run what its stage is called. Nothing for a statement with neither.
    pub label: Option<String>,
    /// The stage that choosing the statement shows: the blank for the stock
    /// and its own for a run. Nothing for any other statement.
    pub stage: Option<usize>,
}

impl Entry {
    /// Which of the project's runs the statement is, when it is a run
    /// that is planned.
    pub fn run(&self) -> Option<usize> {
        (self.placed.line == Line::Run && self.stage.is_some()).then_some(self.placed.index)
    }

    /// What a tool is: its kind and its diameter, as they are written. A
    /// tool with no diameter of its own is its kind alone.
    pub fn tool(&self) -> Option<String> {
        let placed = &self.placed;
        let kind = placed.kind.as_ref().filter(|_| placed.line == Line::Tool)?;
        let dia = placed.fields.iter().find(|field| field.name == "dia");
        Some(match dia {
            Some(dia) => format!("{} {}", kind.text, dia.value.text),
            None => kind.text.clone(),
        })
    }

    /// True for a curve that says the plane it is drawn in and nothing
    /// more: what it draws is rows, and it has none.
    pub fn lacks_rows(&self) -> bool {
        let placed = &self.placed;
        placed.line == Line::Curve && placed.rows.is_empty() && placed.fields.len() < 2
    }

    /// The setup a run names.
    fn setup(&self) -> Option<&str> {
        let mut fields = self.placed.fields.iter();
        let setup = fields.find(|field| field.name == "setup")?;
        (self.placed.line == Line::Run).then_some(setup.value.text.as_str())
    }
}

/// The word a statement of each kind begins with.
pub fn word(line: Line) -> &'static str {
    match line {
        Line::Units => "units",
        Line::Machine => "machine",
        Line::Stock => "stock",
        Line::Tool => "tool",
        Line::Setup => "setup",
        Line::Frame => "frame",
        Line::Curve => "curve",
        Line::Surface => "surface",
        Line::Run => "run",
    }
}

/// The outline of a project, in the order its statements are written.
/// `stages` holds the blank and then a stage for each run.
pub fn entries(project: &Project, stages: &[Stage]) -> Vec<Entry> {
    let mut runs = 0;
    project
        .statements
        .iter()
        .map(|placed| {
            let mut entry = Entry {
                placed: placed.clone(),
                label: placed.name.clone(),
                stage: None,
            };
            match placed.line {
                Line::Stock => entry.stage = Some(0),
                Line::Run => {
                    // Statements of one kind are read in the order they are
                    // written, so this is the run its place among them names.
                    let stage = runs + 1;
                    entry.label = stages.get(stage).map(|s| s.label.clone());
                    entry.stage = Some(stage);
                    runs += 1;
                }
                _ => {}
            }
            entry
        })
        .collect()
}

/// The outline of a project that is not planned: no statement has a stage
/// to show, and a run is called what its stage
/// would be.
pub fn unplanned(project: &Project) -> Vec<Entry> {
    project
        .statements
        .iter()
        .map(|placed| {
            let run = (placed.line == Line::Run)
                .then(|| project.runs.get(placed.index))
                .flatten();
            let label = match run {
                Some(run) => Some(format!(
                    "{} {}",
                    run.cut.word(),
                    project.cut_names(&run.cut)
                )),
                None => placed.name.clone(),
            };
            Entry {
                placed: placed.clone(),
                label,
                stage: None,
            }
        })
        .collect()
}

/// Where the statement chosen in `old` stands in `new`: the statement of
/// its kind with its name, or for a kind with no names the one as far down
/// its kind. Nothing when `new` has no such statement.
pub fn again(old: &[Entry], chosen: usize, new: &[Entry]) -> Option<usize> {
    let was = &old.get(chosen)?.placed;
    let of_kind = |entries: &[Entry], upto: usize| {
        entries[..upto]
            .iter()
            .filter(|e| e.placed.line == was.line)
            .count()
    };
    match &was.name {
        Some(_) => new
            .iter()
            .position(|e| e.placed.line == was.line && e.placed.name == was.name),
        None => {
            let nth = of_kind(old, chosen);
            new.iter()
                .enumerate()
                .filter(|(_, e)| e.placed.line == was.line)
                .nth(nth)
                .map(|(at, _)| at)
        }
    }
}

/// Which statement stands on a line of the project's text, from one.
/// Nothing for a line between statements.
pub fn at_line(entries: &[Entry], line: usize) -> Option<usize> {
    let at = entries.partition_point(|e| e.placed.last < line);
    entries
        .get(at)
        .filter(|e| e.placed.first <= line)
        .map(|_| at)
}

/// Which statement is the run at this place among the runs.
pub fn run(entries: &[Entry], run: usize) -> Option<usize> {
    entries
        .iter()
        .position(|e| e.placed.line == Line::Run && e.placed.index == run)
}

/// The strip of the list the row of the statement `at` stands on, of
/// `count` rows that are together `high`: how far down its top and its
/// bottom are.
pub fn strip(at: usize, count: usize, high: f32) -> (f32, f32) {
    // Every row but the last has the gap to the next one under it.
    let pitch = (high + GAP) / count.max(1) as f32;
    (at as f32 * pitch, (at + 1) as f32 * pitch - GAP)
}

/// What the buttons that move a run say.
const UP: &str = "\u{2191}";
const DOWN: &str = "\u{2193}";

/// The size of the number of the line a statement begins on.
const NUMBER: f32 = 11.0;

/// The gap between two rows of the list.
pub const GAP: f32 = 2.0;

/// The bar a pane's contents are scrolled by.
pub fn bar() -> scrollable::Scrollbar {
    scrollable::Scrollbar::new()
        .width(6)
        .scroller_width(6)
        .spacing(6)
}

/// What a run's row says checking found on it: how many findings, and how
/// many times the tool above its flutes went into material. Nothing when
/// there is neither, and nothing of what is not checked yet.
pub fn mark(report: &RunReport) -> Option<String> {
    let found = report.findings.as_ref().map_or(0, Vec::len);
    let touches = report.body.as_ref().map_or(0, |body| body.touches.len());
    let counted = |count: usize, one: &str, many: &str| match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    };
    let said: Vec<String> = [
        counted(found, "finding", "findings"),
        counted(touches, "touch", "touches"),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!said.is_empty()).then(|| said.join(", "))
}

/// What the button that takes a statement out says.
const TAKE: &str = "\u{d7}";

/// A small button beside the chosen statement that does one thing to it,
/// or nothing when it cannot.
fn doing<'a>(word: &'a str, act: Option<Act>, palette: Palette) -> Element<'a, Message> {
    let can = act.is_some();
    button(text(word).wrapping(Wrapping::None))
        .on_press_maybe(act.map(Message::Edit))
        .padding([4, 8])
        .style(move |_, status| palette.small(can, status))
        .into()
}

/// The list of a project's statements, each a row that chooses it. The
/// chosen statement has beside it the button that takes it out, and a run
/// before that the buttons that move it among the runs. A run's row says
/// what of `reports`, which holds what checking says of each run as far as
/// it is known, was found on it, and in a project with several setups which
/// of them the run is in. The list goes by `id` when it is scrolled.
pub fn view<'a>(
    id: Id,
    entries: &'a [Entry],
    reports: &[RunReport],
    chosen: Option<usize>,
    palette: Palette,
) -> Element<'a, Message> {
    let count = |line: Line| entries.iter().filter(|e| e.placed.line == line).count();
    let (runs, several) = (count(Line::Run), count(Line::Setup) > 1);
    let mut rows = column![].spacing(GAP);
    for (at, entry) in entries.iter().enumerate() {
        let is_chosen = chosen == Some(at);
        // What stands beside a statement's name is quiet, but on the
        // chosen row, where everything is read.
        let beside = if is_chosen {
            palette.text
        } else {
            palette.quiet
        };
        // A row keeps to one line, and a pane too narrow for it cuts it off.
        let mut line = row![text(word(entry.placed.line))
            .color(beside)
            .wrapping(Wrapping::None)]
        .spacing(8)
        .align_y(iced::Center);
        // A name too long for the row is cut off, and not what stands at
        // the row's right.
        let label = text(entry.label.as_deref().unwrap_or("")).wrapping(Wrapping::None);
        let mut name = row![label].spacing(8);
        if let Some(tool) = entry.tool() {
            name = name.push(text(tool).color(beside).wrapping(Wrapping::None));
        }
        line = line.push(container(name).width(Fill).clip(true));
        let report = entry.run().and_then(|run| reports.get(run));
        if let Some(mark) = report.and_then(mark) {
            line = line.push(text(mark).color(palette.fault).wrapping(Wrapping::None));
        }
        // The chosen row has its buttons there, and its properties say it.
        if let Some(setup) = entry.setup().filter(|_| several && !is_chosen) {
            let setup = text(setup).size(NUMBER).color(beside);
            line = line.push(setup.wrapping(Wrapping::None));
        }
        line = line.push(
            text(entry.placed.first)
                .size(NUMBER)
                .color(beside)
                .wrapping(Wrapping::None),
        );
        let chooses = button(line)
            .on_press(Message::Choose(at))
            .padding([4, 10])
            .width(Fill)
            .clip(true)
            .style(move |_, status| palette.row(is_chosen, status));
        if is_chosen {
            let mut line = row![chooses].spacing(4);
            if entry.placed.line == Line::Run {
                let nth = entry.placed.index;
                let up = (nth > 0).then_some(Act::Move { down: false });
                let down = (nth + 1 < runs).then_some(Act::Move { down: true });
                line = line
                    .push(doing(UP, up, palette))
                    .push(doing(DOWN, down, palette));
            }
            rows = rows.push(line.push(doing(TAKE, Some(Act::Remove), palette)));
        } else {
            rows = rows.push(chooses);
        }
    }
    scrollable(rows)
        .id(id)
        .direction(scrollable::Direction::Vertical(bar()))
        .style(move |_, status| palette.scroll(status))
        .height(Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(line: Line, name: Option<&str>) -> Entry {
        Entry {
            placed: Placed {
                line,
                name: name.map(str::to_string),
                first: 1,
                last: 1,
                index: 0,
                kind: None,
                value: None,
                fields: Vec::new(),
                rows: Vec::new(),
            },
            label: name.map(str::to_string),
            stage: None,
        }
    }

    #[test]
    fn a_runs_mark_counts_its_findings_and_its_touches() {
        use bedev_math::P3;
        use bedev_verify::{BodyChecked, BodyPart, Finding, Touch, Touched};
        let at = P3::new(1.0, 2.0, 3.0);
        let touch = Touch {
            step: 3,
            part: BodyPart::Shank,
            into: Touched::Stock,
            at,
            depth: 0.5,
        };
        let report = |found: Option<usize>, touches: Option<usize>| RunReport {
            findings: found.map(|count| vec![Finding::Grew { at }; count]),
            engagement: None,
            body: touches.map(|count| BodyChecked {
                touches: vec![touch; count],
                unjudged: vec![BodyPart::Holder],
            }),
        };
        let said = |found, touches| mark(&report(found, touches));
        // What is not checked yet, and what was checked and found
        // nothing, say nothing.
        assert_eq!(said(None, None), None);
        assert_eq!(said(Some(0), Some(0)), None);
        assert_eq!(said(Some(1), None).as_deref(), Some("1 finding"));
        assert_eq!(said(Some(3), Some(0)).as_deref(), Some("3 findings"));
        assert_eq!(said(None, Some(1)).as_deref(), Some("1 touch"));
        assert_eq!(
            said(Some(2), Some(5)).as_deref(),
            Some("2 findings, 5 touches")
        );
    }

    fn standing(line: Line, first: usize, last: usize, index: usize) -> Entry {
        let mut entry = entry(line, None);
        entry.placed.first = first;
        entry.placed.last = last;
        entry.placed.index = index;
        entry
    }

    #[test]
    fn a_tools_row_says_its_kind_and_its_diameter_as_they_are_written() {
        let text = "units mm
stock Box(w=10, l=10, h=10, x=0, y=0, z=0)
tool T5 Endmill(flute_len=20, dia=10.0)
tool T6 CornerRounder(radius=1.0, effective_dia=4.0, gauge_z=2.0, dia=6.0, pilot=3.9)
setup Top(offset=G54, sits=0 0 0)
";
        let listed = unplanned(&Project::read(text).unwrap());
        let said: Vec<_> = listed.iter().map(Entry::tool).collect();
        let tools = ["Endmill 10.0", "CornerRounder 6.0"].map(|said| Some(said.to_string()));
        assert_eq!(said[2..4], tools);
        assert!(said[..2].iter().chain(&said[4..]).all(Option::is_none));
    }

    #[test]
    fn a_line_is_the_statement_standing_on_it() {
        let entries = [
            standing(Line::Units, 2, 2, 0),
            standing(Line::Run, 4, 6, 0),
            standing(Line::Tool, 7, 7, 0),
            standing(Line::Run, 10, 11, 1),
        ];
        let found: Vec<_> = (0..=12).map(|line| at_line(&entries, line)).collect();
        assert_eq!(
            found,
            [
                None,
                None,
                Some(0),
                None,
                Some(1),
                Some(1),
                Some(1),
                Some(2),
                None,
                None,
                Some(3),
                Some(3),
                None
            ]
        );
        assert_eq!(at_line(&[], 1), None);
    }

    #[test]
    fn rows_stand_one_under_another_with_gaps_between() {
        // Three rows of 30 with two gaps between them.
        let high = 3.0 * 30.0 + 2.0 * GAP;
        assert_eq!(strip(0, 3, high), (0.0, 30.0));
        assert_eq!(strip(1, 3, high), (30.0 + GAP, 60.0 + GAP));
        assert_eq!(strip(2, 3, high), (60.0 + 2.0 * GAP, 90.0 + 2.0 * GAP));
    }

    #[test]
    fn a_run_is_the_statement_at_its_place_among_the_runs() {
        let entries = [
            standing(Line::Run, 1, 1, 0),
            standing(Line::Tool, 2, 2, 0),
            standing(Line::Tool, 3, 3, 1),
            standing(Line::Run, 4, 4, 1),
        ];
        assert_eq!(run(&entries, 0), Some(0));
        assert_eq!(run(&entries, 1), Some(3));
        assert_eq!(run(&entries, 2), None);
    }

    #[test]
    fn a_named_statement_is_found_again_by_its_kind_and_name() {
        let old = [
            entry(Line::Tool, Some("T1")),
            entry(Line::Setup, Some("Top")),
        ];
        let new = [
            entry(Line::Units, None),
            entry(Line::Surface, Some("Top")),
            entry(Line::Setup, Some("Top")),
        ];
        assert_eq!(again(&old, 1, &new), Some(2));
        assert_eq!(again(&old, 0, &new), None);
        assert_eq!(again(&old, 5, &new), None);
    }

    #[test]
    fn a_run_is_found_again_by_how_far_down_the_runs_it_is() {
        let old = [
            entry(Line::Run, None),
            entry(Line::Stock, None),
            entry(Line::Run, None),
        ];
        let new = [
            entry(Line::Stock, None),
            entry(Line::Run, None),
            entry(Line::Tool, Some("T1")),
            entry(Line::Run, None),
        ];
        assert_eq!(again(&old, 2, &new), Some(3));
        assert_eq!(again(&old, 1, &new), Some(0));
        assert_eq!(again(&old, 2, &new[..2]), None);
    }
}
