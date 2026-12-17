//! The outline: every statement of a project in one list, to choose from.

use bedev_project::{Line, Placed, Project};
use bedev_verify::Finding;
use iced::widget::text::Wrapping;
use iced::widget::{button, column, row, scrollable, text};
use iced::{Element, Fill};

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

/// How many findings a run's row says it has.
fn mark(found: usize) -> String {
    match found {
        1 => "1 finding".to_string(),
        n => format!("{n} findings"),
    }
}

/// The list of a project's statements, each a row that chooses it.
pub fn view<'a>(
    entries: &'a [Entry],
    chosen: Option<usize>,
    palette: Palette,
) -> Element<'a, Message> {
    let mut rows = column![].spacing(6);
    for (at, entry) in entries.iter().enumerate() {
        // A row keeps to one line, and a pane too narrow for it cuts it off.
        let mut line = row![text(word(entry.placed.line)).wrapping(Wrapping::None)].spacing(8);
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
        line = line.push(text(entry.placed.first).wrapping(Wrapping::None));
        let is_chosen = chosen == Some(at);
        rows = rows.push(
            button(line)
                .on_press(Message::Choose(at))
                .padding([4, 10])
                .width(Fill)
                .clip(true)
                .style(move |_, status| palette.row(is_chosen, status)),
        );
    }
    scrollable(rows)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(4)
                .scroller_width(4)
                .spacing(6),
        ))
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
