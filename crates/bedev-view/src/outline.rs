//! The outline: every statement of a project in one list, to choose from.

use bedev_project::{Line, Placed, Project};
use bedev_verify::Finding;
use iced::advanced::widget::Id;
use iced::widget::text::Wrapping;
use iced::widget::{button, column, row, scrollable, text};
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
    /// What checking found on the statement's run.
    pub found: Vec<Finding>,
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
/// `stages` holds the blank and then a stage for each run, and `found` what
/// checking found on each run.
pub fn entries(project: &Project, stages: &[Stage], found: &[Vec<Finding>]) -> Vec<Entry> {
    let mut runs = 0;
    project
        .statements
        .iter()
        .map(|placed| {
            let mut entry = Entry {
                placed: placed.clone(),
                label: placed.name.clone(),
                stage: None,
                found: Vec::new(),
            };
            match placed.line {
                Line::Stock => entry.stage = Some(0),
                Line::Run => {
                    // Statements of one kind are read in the order they are
                    // written, so this is the run its place among them names.
                    let stage = runs + 1;
                    entry.label = stages.get(stage).map(|s| s.label.clone());
                    entry.stage = Some(stage);
                    entry.found = found.get(runs).cloned().unwrap_or_default();
                    runs += 1;
                }
                _ => {}
            }
            entry
        })
        .collect()
}

/// The outline of a project that is not planned: no statement has a stage
/// to show or anything found on it, and a run is called what its stage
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
                Some(run) => project
                    .surfaces
                    .get(run.cut.surface())
                    .map(|surface| format!("{} {}", run.cut.word(), surface.name)),
                None => placed.name.clone(),
            };
            Entry {
                placed: placed.clone(),
                label,
                stage: None,
                found: Vec::new(),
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

/// How many findings a run's row says it has.
fn mark(found: usize) -> String {
    match found {
        1 => "1 finding".to_string(),
        n => format!("{n} findings"),
    }
}

/// A small button beside the chosen run that moves it one place among the
/// runs, or that does nothing when there is no place that way.
fn mover<'a>(word: &'a str, down: bool, can: bool, palette: Palette) -> Element<'a, Message> {
    button(text(word).wrapping(Wrapping::None))
        .on_press_maybe(can.then_some(Message::Edit(Act::Move { down })))
        .padding([4, 8])
        .style(move |_, status| palette.small(can, status))
        .into()
}

/// The list of a project's statements, each a row that chooses it. The
/// chosen run has beside it the buttons that move it among the runs. The
/// list goes by `id` when it is scrolled.
pub fn view<'a>(
    id: Id,
    entries: &'a [Entry],
    chosen: Option<usize>,
    palette: Palette,
) -> Element<'a, Message> {
    let runs = entries
        .iter()
        .filter(|e| e.placed.line == Line::Run)
        .count();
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
        if let Some(label) = &entry.label {
            line = line.push(text(label.as_str()).wrapping(Wrapping::None));
        }
        line = line.push(iced::widget::space::horizontal());
        if !entry.found.is_empty() {
            line = line.push(
                text(mark(entry.found.len()))
                    .color(palette.fault)
                    .wrapping(Wrapping::None),
            );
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
        if is_chosen && entry.placed.line == Line::Run {
            let nth = entry.placed.index;
            rows = rows.push(
                row![
                    chooses,
                    mover(UP, false, nth > 0, palette),
                    mover(DOWN, true, nth + 1 < runs, palette),
                ]
                .spacing(4),
            );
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
            found: Vec::new(),
        }
    }

    fn standing(line: Line, first: usize, last: usize, index: usize) -> Entry {
        let mut entry = entry(line, None);
        entry.placed.first = first;
        entry.placed.last = last;
        entry.placed.index = index;
        entry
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
