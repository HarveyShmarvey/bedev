//! What checking says of a project: what each run did that it should not
//! have, where its tool above the flutes went into material, how much of
//! the tool it put in the cut, and what is left standing after the last.
//! It is measured after the part is shown, and shown as it becomes known.
//! A place it names is pressed to be marked in the 3D view.
//!
//! What is left standing is said a surface at a time, in words: each
//! place on it as the core says it, with how thick it stands and why,
//! that it is not cut, and what of the tools of its runs could not be
//! judged. Which surface a place is on is what the core says. A
//! surface's row is pressed to look at it, and a place to mark it.

use std::sync::Arc;

use bedev_math::P3;
use bedev_project::{Fineness, Line, Project, RunReport, SheetError, Stands, TurnTouch, WhyLeft};
use bedev_verify::{
    Air, AirStretch, AirStretches, BodyPart, Finding, Leftover, Standing, Touch, Worst,
};
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, scrollable, space, text};
use iced::{Element, Fill};

use crate::lines::Numbered;
use crate::outline::{self, Entry};
use crate::palette::Palette;
use crate::part::Part;
use crate::words;
use crate::Message;

/// What checking says of a part, as far as it is known.
#[derive(Debug)]
pub struct Checked {
    /// The part it is said of.
    pub of: Arc<Part>,
    /// What it says of each run, in the runs' order. A part of it that is
    /// not known yet is nothing.
    pub runs: Vec<RunReport>,
    /// What the stock holds after the last run that the finished part
    /// does not keep. Nothing until it is measured.
    pub leftover: Option<Leftover>,
    /// Each place the leftover lists, in their order, with the surface
    /// it stands on, how thick and why, as the core says it. Nothing
    /// until the leftover is measured.
    pub stands: Option<Vec<Stands>>,
    /// How much of each run's cutting meets no material, and every
    /// stretch of it, in the runs' order. Nothing until it is measured.
    pub air: Option<Arc<Vec<AirStretches>>>,
    /// The setups' sheets, once all they say is known, or why the core
    /// makes none.
    pub sheets: Option<Arc<Sheets>>,
    /// Why no more could be measured, if so.
    pub failed: Option<crate::measure::Unmeasured>,
    /// How finely what is known so far was looked for. Nothing until
    /// some of it is measured.
    pub fineness: Option<Fineness>,
}

/// One setup's sheet, as the core writes it.
#[derive(Debug, Clone, PartialEq)]
pub struct SetupSheet {
    /// Which of the project's setups.
    pub setup: usize,
    /// The setup's name.
    pub name: String,
    /// The sheet's text ([`bedev_project::Sheet::text`]).
    pub text: Numbered,
}

/// The sheets of a project's programs, one for each setup that has runs,
/// in the programs' order, or why the core makes none.
pub type Sheets = Result<Vec<SetupSheet>, SheetError>;

/// How far checking a part has come, and what it found once it has
/// finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tally {
    /// No more could be measured.
    Failed,
    /// Some of it is not known yet.
    Running,
    /// All of it is known.
    Done(Found),
}

/// What finished checking found, counted over every run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) findings: usize,
    pub(crate) touches: usize,
    /// True when material is left standing after the last run.
    pub(crate) leftover: bool,
}

impl Found {
    /// True when nothing was found.
    pub(crate) fn clean(self) -> bool {
        self.findings == 0 && self.touches == 0 && !self.leftover
    }

    /// What was found, one phrase to each kind of it: the findings, the
    /// touches, and `leftover` when material is left standing.
    pub(crate) fn phrases(self, leftover: &str) -> Vec<String> {
        let counted = |n: usize, one: &str, many: &str| match n {
            0 => None,
            1 => Some(format!("1 {one}")),
            n => Some(format!("{n} {many}")),
        };
        let mut phrases = Vec::new();
        phrases.extend(counted(
            self.findings,
            words::report::FINDING,
            words::report::FINDINGS,
        ));
        phrases.extend(counted(
            self.touches,
            words::report::TOUCH,
            words::report::TOUCHES,
        ));
        if self.leftover {
            phrases.push(leftover.to_string());
        }
        phrases
    }
}

impl Checked {
    /// How much of each run's cutting meets no material, as a report
    /// says it.
    #[cfg(test)]
    pub(crate) fn air_said(&self) -> Option<Vec<Air>> {
        let air = self.air.as_ref()?;
        Some(air.iter().map(|run| run.air).collect())
    }

    /// How finely checking looked, as it is said wherever the window
    /// says what checking found.
    pub(crate) fn how_fine(&self) -> Option<String> {
        self.fineness
            .map(|fineness| words::report::checked(&fineness))
    }

    /// How far checking has come, and what it found once it has finished.
    pub(crate) fn tally(&self) -> Tally {
        if self.failed.is_some() {
            return Tally::Failed;
        }
        let done = self.leftover.is_some()
            && self
                .runs
                .iter()
                .all(|r| r.findings.is_some() && r.body.is_some());
        if !done {
            return Tally::Running;
        }
        // A tool taken into a fixture while the part turns is a touch as
        // one along a run's path is.
        let turns = self.of.program.as_ref().map_or(0, |p| p.turns.len());
        let along: usize = self
            .runs
            .iter()
            .filter_map(|r| r.body.as_ref().map(|b| b.touches.len()))
            .sum();
        Tally::Done(Found {
            findings: self
                .runs
                .iter()
                .filter_map(|r| r.findings.as_ref().map(Vec::len))
                .sum(),
            touches: along + turns,
            leftover: self.leftover.as_ref().is_some_and(|l| l.cells > 0),
        })
    }
}

/// A place something was found, to show: the statement of the run it was
/// found on, the step of that run's path, and the point. Each only where
/// what was found has one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    pub statement: Option<usize>,
    pub step: Option<usize>,
    pub at: Option<P3>,
}

impl Mark {
    /// A point of the project, on no run.
    pub fn place(at: P3) -> Mark {
        Mark {
            statement: None,
            step: None,
            at: Some(at),
        }
    }
}

/// A step of a path as the window says it: counted from one, as the
/// transport counts. The core counts from zero, and so does [`Mark`].
pub fn step(from_zero: usize) -> usize {
    from_zero + 1
}

/// A finding in the core's words, with its step as the window says it.
pub fn finding(finding: &Finding) -> String {
    match *finding {
        Finding::Gouge {
            step: at_step,
            at,
            depth,
        } => Finding::Gouge {
            step: step(at_step),
            at,
            depth,
        },
        Finding::RepositionInMaterial {
            step: at_step,
            at,
            depth,
        } => Finding::RepositionInMaterial {
            step: step(at_step),
            at,
            depth,
        },
        Finding::Grew { at } => Finding::Grew { at },
    }
    .to_string()
}

/// A touch in the core's words, with its step as the window says it.
/// `of` is the project and which of its runs the touch is of: with them
/// a fixture that is touched is said by its name.
pub fn touch(touch: &Touch, of: Option<(&Project, usize)>) -> String {
    let touch = Touch {
        step: step(touch.step),
        ..*touch
    };
    match of {
        Some((project, run)) => project.touch_said(run, &touch),
        None => touch.to_string(),
    }
}

/// A touch made while the part turns, in the core's words, and where to
/// show it: on the statement of the run the turn is of, at no step of
/// its path.
pub fn turn_touch(touch: &TurnTouch, project: &Project, statement: usize) -> (String, Mark) {
    let mark = Mark {
        statement: Some(statement),
        step: None,
        at: Some(touch.at),
    };
    (project.turn_touch_said(touch), mark)
}

/// The most of something a run put in the cut, and the step it was at.
pub fn worst(worst: &Worst) -> String {
    words::report::amount_at_step(&worst.amount, &step(worst.step))
}

/// How much of a run's cuts meets no material: how far the tip goes in
/// them of how far it goes in all of them, and how long they take of how
/// long all take, at their feeds.
pub fn air_share(air: &Air) -> String {
    words::report::in_air_of(
        &air.air.length,
        &air.cuts.length,
        &bedev_project::clock(air.air.minutes),
        &bedev_project::clock(air.cuts.minutes),
    )
}

/// The longest stretch of a run's cutting that meets no material: how
/// far the tip goes in it, and its steps as the window says them.
pub fn air_stretch(longest: &AirStretch) -> String {
    words::report::mm_from_step_to_step(
        &longest.travel.length,
        &step(longest.first),
        &step(longest.last),
    )
}

/// What the report says of one run some of whose cutting meets no
/// material.
#[derive(Debug, Clone, PartialEq)]
pub struct AirRow {
    /// The run's statement, as the outline lists it, and what it calls
    /// the run.
    pub statement: usize,
    pub name: String,
    /// How long its cuts that meet no material take, of how long all its
    /// cuts take.
    pub said: String,
    /// The step the longest stretch of it begins at, from zero.
    pub step: usize,
}

/// The runs some of whose cutting meets no material, in their order, of
/// the statements `entries` lists. Nothing until that is measured.
pub fn in_air(entries: &[Entry], checked: Option<&Checked>) -> Option<Vec<AirRow>> {
    let air = checked?.air.as_ref()?;
    let row = |(run, air): (usize, &AirStretches)| {
        let air = &air.air;
        let longest = air.longest?;
        let statement = outline::nth(entries, Line::Run, run)?;
        Some(AirRow {
            statement,
            name: entries[statement].label.clone().unwrap_or_default(),
            said: words::report::minutes_of(
                &bedev_project::clock(air.air.minutes),
                &bedev_project::clock(air.cuts.minutes),
            ),
            step: longest.first,
        })
    };
    Some(air.iter().enumerate().filter_map(row).collect())
}

/// Words joined as a list is said: `a`, `a and b`, `a, b and c`.
pub(crate) fn listed(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => words::report::listed_and(&(most.join(", ")), &last),
    }
}

/// What is said of the parts of a tool that it does not state.
pub fn unjudged(parts: &[BodyPart]) -> String {
    let parts: Vec<String> = parts.iter().map(BodyPart::to_string).collect();
    words::report::the_tool_does_not_state_its(&listed(&parts))
}

/// What is said of a tool that does not state parts of itself, by its
/// name, as the core says what it does not judge of a setup.
pub fn unjudged_of(tool: &str, parts: &[BodyPart]) -> String {
    let parts: Vec<String> = parts.iter().map(BodyPart::to_string).collect();
    words::report::does_not_state_its_so_whether(&tool, &listed(&parts))
}

/// A place where material stands on a surface, with the places on that
/// surface left for the same reason.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// What the core says of it ([`Project::stands_said`]): how thick it
    /// stands, on what, where, and why.
    pub said: String,
    pub at: P3,
    /// The other places on the surface that the core gives the same
    /// reason for, the thickest first.
    pub alike: Vec<P3>,
}

impl Place {
    /// Its places, the thickest first.
    fn all(&self) -> impl Iterator<Item = P3> + '_ {
        std::iter::once(self.at).chain(self.alike.iter().copied())
    }

    /// What its line says: what the core says of it, how many more
    /// places are alike, and with one of them marked, which of them it
    /// is.
    pub fn line(&self, marked: Option<P3>) -> String {
        let more = self.alike.len();
        if more == 0 {
            return self.said.clone();
        }
        let said = words::report::and_more(&self.said, more);
        let which = marked.and_then(|marked| self.all().position(|at| at == marked));
        match which {
            Some(which) => words::report::which_of(&said, which + 1, more + 1),
            None => said,
        }
    }

    /// Where a press on its line looks: at the place itself, and with
    /// one of its places marked already, at the one after that. With
    /// the last of them marked it is that one again, which a press
    /// marks no longer.
    pub fn pressed(&self, marked: Option<P3>) -> P3 {
        let which = marked.and_then(|marked| self.all().position(|at| at == marked));
        match which {
            Some(which) => self.all().nth(which + 1).or(marked).unwrap_or(self.at),
            None => self.at,
        }
    }

    /// Whether this is one of its places.
    pub fn holds(&self, at: P3) -> bool {
        self.at == at || self.alike.contains(&at)
    }
}

/// What the report says of one surface or hole.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// Its statement, as the outline lists it.
    pub statement: usize,
    /// The kind of statement it is, and its name.
    pub word: &'static str,
    pub name: String,
    /// The places where material stands on it, the thickest first as
    /// the core lists them.
    pub places: Vec<Place>,
    /// What else is said of it, a line each.
    pub said: Vec<String>,
    /// The thickest place found on it, where one was.
    pub at: Option<P3>,
}

impl Row {
    /// What is said of it first: its thickest place, or else the first
    /// of what else is said.
    pub fn first(&self) -> Option<&str> {
        let place = self.places.first().map(|place| &place.said);
        place.or(self.said.first()).map(String::as_str)
    }
}

/// What is left standing, a surface at a time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Grouped {
    /// The surfaces and holes something is said of: those material was
    /// found standing on, the thickest first, and then the rest as the
    /// outline lists them.
    pub rows: Vec<Row>,
    /// The places found that lie on none of the project's surfaces.
    pub elsewhere: Vec<Standing>,
}

/// Why a surface or a hole is not cut, or what stands on it was left,
/// where what is told of it says: no setup reaches it, or no run is
/// pointed at it.
fn why(entry: &Entry) -> Option<&'static str> {
    if entry.told.unreached() {
        Some(words::facts::NO_SETUP)
    } else if entry.told.runs == Some(0) {
        Some(words::report::NO_RUN)
    } else {
        None
    }
}

/// What checking says is left standing, a surface at a time. `entries`
/// are the project's statements as the outline lists them, with what is
/// told of each. A place is on the surface the core says it stands on.
pub fn grouped(entries: &[Entry], project: &Project, checked: Option<&Checked>) -> Grouped {
    let stands = checked.and_then(|checked| checked.stands.as_deref());
    let statement_of = |surface: usize| {
        entries
            .iter()
            .position(|e| e.placed.line == Line::Surface && e.placed.index == surface)
    };
    // The places on each statement, the thickest first as they come,
    // those left for one reason said once, by the thickest of them.
    let mut on: Vec<(usize, Vec<(&WhyLeft, Place)>)> = Vec::new();
    let mut elsewhere = Vec::new();
    for stands in stands.unwrap_or_default() {
        let place = || Place {
            said: project.stands_said(stands),
            at: stands.at,
            alike: Vec::new(),
        };
        match stands.surface.and_then(statement_of) {
            Some(statement) => match on.iter_mut().find(|(at, _)| *at == statement) {
                Some((_, places)) => match places.iter_mut().find(|(why, _)| **why == stands.why) {
                    Some((_, first)) => first.alike.push(stands.at),
                    None => places.push((&stands.why, place())),
                },
                None => on.push((statement, vec![(&stands.why, place())])),
            },
            // On no surface, it is said by its least distance to air.
            None => elsewhere.push(Standing {
                at: stands.at,
                thickness: stands.least,
            }),
        }
    }
    let reports = checked.map_or(&[][..], |checked| &checked.runs);
    // What of the tools of the runs pointed at a statement was not judged.
    let unjudged = |entry: &Entry| -> Vec<String> {
        let mut said = Vec::new();
        let index = entry.placed.index;
        for (run, report) in project.runs.iter().zip(reports) {
            let pointed = match entry.placed.line {
                Line::Surface => run.cut.surface() == Some(index),
                Line::Curve => run.cut.holes().contains(&index),
                _ => false,
            };
            let parts = report.body.as_ref().map(|body| &body.unjudged);
            let Some(parts) = parts.filter(|parts| pointed && !parts.is_empty()) else {
                continue;
            };
            if let Some(tool) = project.tools.get(run.tool) {
                let line = unjudged_of(&tool.name, parts);
                if !said.contains(&line) {
                    said.push(line);
                }
            }
        }
        said
    };
    let row = |statement: usize, places: &[Place]| -> Option<Row> {
        let entry = entries.get(statement)?;
        // Only what a run may be pointed at is said anything of.
        entry.told.runs?;
        // Each place says why it was left. With none, why the surface
        // is not cut is said, and with some, that no setup reaches it.
        let mut said = Vec::new();
        said.extend(match why(entry) {
            Some(why) if places.is_empty() => Some(words::report::not_cut(&why)),
            Some(why) if entry.told.unreached() => Some(why.to_string()),
            _ => None,
        });
        said.extend(unjudged(entry));
        (!said.is_empty() || !places.is_empty()).then(|| Row {
            statement,
            word: if entry.told.is_hole() {
                words::report::HOLE
            } else {
                outline::word(entry.placed.line)
            },
            name: entry.placed.name.clone().unwrap_or_default(),
            places: places.to_vec(),
            said,
            at: places.first().map(|place| place.at),
        })
    };
    let mut rows: Vec<Row> = on
        .iter()
        .filter_map(|(statement, places)| {
            let places: Vec<Place> = places.iter().map(|(_, place)| place.clone()).collect();
            row(*statement, &places)
        })
        .collect();
    let rest = (0..entries.len()).filter(|at| on.iter().all(|(on, _)| on != at));
    rows.extend(rest.filter_map(|statement| row(statement, &[])));
    Grouped { rows, elsewhere }
}

/// How much is said to be left standing.
pub fn volume(left: &Leftover) -> String {
    words::report::cubic_mm(&left.volume)
}

/// A heading over a part of a pane.
pub fn heading<'a>(word: &'a str, palette: Palette) -> Element<'a, Message> {
    text(word.to_uppercase())
        .size(HEADING)
        .color(palette.quiet)
        .wrapping(Wrapping::None)
        .into()
}

/// The size of a heading's letters.
pub const HEADING: f32 = 11.0;

fn quiet<'a>(said: impl text::IntoFragment<'a>, palette: Palette) -> Element<'a, Message> {
    text(said)
        .color(palette.quiet)
        .wrapping(Wrapping::WordOrGlyph)
        .into()
}

/// What is said of one surface or hole, pressed to look at it: its name,
/// and under it each thing said of it. Under that, each place where
/// material stands on it, pressed to look at the surface with that
/// place marked, pressed again to mark the next of the places like it,
/// and after the last of them to mark none.
fn surface<'a>(row: Row, marked: Option<P3>, palette: Palette) -> Element<'a, Message> {
    let name = iced::widget::row![
        text(row.word).color(palette.quiet).wrapping(Wrapping::None),
        text(row.name)
            .font(crate::kit::STRONG)
            .wrapping(Wrapping::None),
    ]
    .spacing(6);
    let mut lines = column![name].spacing(2);
    for said in row.said {
        lines = lines.push(text(said).wrapping(Wrapping::WordOrGlyph));
    }
    // With no place on it the row alone is what may be marked.
    let is_marked = row.places.is_empty() && row.at.is_some() && marked == row.at;
    let head = button(lines)
        .on_press(Message::Surface(row.statement, row.at))
        .padding([3, 6])
        .width(Fill)
        .clip(true)
        .style(move |_, status| palette.place(is_marked, status));
    let mut all = column![head].spacing(1);
    for place in row.places {
        let is_marked = marked.is_some_and(|marked| place.holds(marked));
        all = all.push(
            button(text(place.line(marked)).wrapping(Wrapping::WordOrGlyph))
                .on_press(Message::Surface(row.statement, Some(place.pressed(marked))))
                .padding([2, 6])
                .width(Fill)
                .style(move |_, status| palette.place(is_marked, status)),
        );
    }
    all.into()
}

/// The report pane: what is left standing after the last run, a surface
/// at a time, each pressed to look at it in the 3D view, under that the
/// runs some of whose cutting meets no material, each pressed to look at
/// the run from where the longest stretch of it begins, and under that
/// what an import could not say of the model the project was made from.
/// `measuring` is true while what is not known yet is still to come.
pub fn view<'a>(
    checked: Option<&'a Checked>,
    grouped: Grouped,
    air: Option<Vec<AirRow>>,
    unsaid: &'a [String],
    marked: Option<P3>,
    measuring: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let mut rows = column![].spacing(6);
    // How finely it looked is said before anything it found or did not.
    if let Some(looked) = checked.and_then(Checked::how_fine) {
        rows = rows.push(
            text(looked)
                .size(crate::kit::STATUS)
                .color(palette.quiet)
                .wrapping(Wrapping::WordOrGlyph),
        );
    }
    rows = rows.push(heading(words::report::REST_MATERIAL, palette));
    let failed = checked.and_then(|checked| checked.failed.as_ref());
    match checked.and_then(|checked| checked.leftover.as_ref()) {
        None if failed.is_some() || !measuring => {}
        None => rows = rows.push(quiet(words::report::MEASURING, palette)),
        Some(left) if left.cells == 0 => {
            rows = rows.push(quiet(words::report::NOTHING_LEFT, palette))
        }
        Some(left) => rows = rows.push(text(volume(left)).wrapping(Wrapping::WordOrGlyph)),
    }
    // What is said of each surface stands whether or not anything is left
    // standing: one that is not cut, and what was not judged.
    for row in grouped.rows {
        rows = rows.push(surface(row, marked, palette));
    }
    if let Some(left) = checked.and_then(|checked| checked.leftover.as_ref()) {
        // A place on no surface is said by where it is.
        for place in grouped.elsewhere {
            let is_marked = marked == Some(place.at);
            rows = rows.push(
                button(text(place.to_string()).wrapping(Wrapping::WordOrGlyph))
                    .on_press(Message::Mark(Mark::place(place.at)))
                    .padding([2, 6])
                    .width(Fill)
                    .style(move |_, status| palette.place(is_marked, status)),
            );
        }
        if left.cells > 0 && left.places.is_empty() {
            rows = rows.push(quiet(words::report::NO_PLACE, palette));
        }
        if left.unprobed > 0 {
            rows = rows.push(quiet(words::report::IT_MAY_BE_THICKER_WHERE_IT, palette));
        }
    }
    if let Some(why) = failed {
        rows = rows.push(
            text(why.to_string())
                .color(palette.fault)
                .wrapping(Wrapping::WordOrGlyph),
        );
    }
    // How much of the cutting is in air is said of a project with runs.
    let runs = checked.is_some_and(|checked| !checked.runs.is_empty());
    if runs && (air.is_some() || (measuring && failed.is_none())) {
        rows = rows
            .push(space::vertical().height(6))
            .push(heading(words::report::IN_AIR, palette));
        match air {
            None => rows = rows.push(quiet(words::report::MEASURING, palette)),
            Some(air) if air.is_empty() => rows = rows.push(quiet(words::report::NO_AIR, palette)),
            Some(air) => {
                for run in air {
                    let line = row![
                        text(words::report::RUN)
                            .color(palette.quiet)
                            .wrapping(Wrapping::None),
                        container(
                            text(run.name)
                                .font(crate::kit::STRONG)
                                .wrapping(Wrapping::None)
                        )
                        .width(Fill)
                        .clip(true),
                        text(run.said)
                            .font(iced::Font::MONOSPACE)
                            .size(crate::kit::STATUS)
                            .wrapping(Wrapping::None),
                    ]
                    .spacing(6)
                    .align_y(iced::Center);
                    let mark = Mark {
                        statement: Some(run.statement),
                        step: Some(run.step),
                        at: None,
                    };
                    rows = rows.push(
                        button(line)
                            .on_press(Message::Mark(mark))
                            .padding([3, 6])
                            .width(Fill)
                            .clip(true)
                            .style(move |_, status| palette.place(false, status)),
                    );
                }
            }
        }
    }
    if !unsaid.is_empty() {
        // What the import could not say is counted quietly beside its
        // heading.
        let counted = row![
            heading(words::report::NOT_SAID, palette),
            text(unsaid.len().to_string())
                .size(HEADING)
                .color(palette.quiet)
                .wrapping(Wrapping::None),
        ]
        .spacing(6);
        rows = rows.push(space::vertical().height(6)).push(counted);
        for line in unsaid {
            rows = rows.push(text(line.as_str()).wrapping(Wrapping::WordOrGlyph));
        }
    }
    scrollable(rows)
        .id(crate::scrolled(crate::Kind::Report))
        .direction(scrollable::Direction::Vertical(outline::bar()))
        .style(move |_, status| palette.scroll(status))
        .width(Fill)
        .height(Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part::Part;

    #[test]
    fn a_step_is_said_from_one_wherever_it_is_said() {
        use bedev_verify::Touched;
        let at = P3::new(1.0, 2.0, 3.0);
        let said = [
            finding(&Finding::Gouge {
                step: 41,
                at,
                depth: 0.5,
            }),
            finding(&Finding::RepositionInMaterial {
                step: 41,
                at,
                depth: 0.5,
            }),
            touch(
                &Touch {
                    step: 41,
                    part: BodyPart::Shank,
                    into: Touched::Stock,
                    at,
                    depth: 0.5,
                },
                None,
            ),
            worst(&Worst {
                step: 41,
                amount: 2.0,
            }),
        ];
        for said in said {
            assert!(said.contains("step 42"), "{said}");
            assert!(!said.contains("41"), "{said}");
        }
        // The playhead sent to the step shows the same number: it counts
        // the step it stands at from one.
        assert_eq!(step(41), 41.0_f64.floor() as usize + 1);
        // What has no step is said as the core says it.
        let grew = Finding::Grew { at };
        assert_eq!(finding(&grew), grew.to_string());
    }

    const TEXT: &str = "units mm
stock Box(w=40, l=30, h=10, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)
setup Top(offset=G54, sits=0 0 0)
frame Low(origin=0 0 -2, normal=0 0 1, u=1 0 0)
frame Lower(origin=0 0 -4, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Low
    0 0
    20 0
    20 30
    0 30
)
curve Step Loop(frame=Lower
    20 0
    40 0
    40 30
    20 30
)
surface Top Region(loop=Rim)
surface Shelf Region(loop=Step)
run Face(setup=Top, tool=T1, on=Top, stepover=6.0, stepdown=5,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

    /// What checking says of [`TEXT`]'s part, with these places left
    /// standing and the one run's tool stating no holder.
    fn found(places: Vec<Standing>) -> (Arc<Part>, Checked) {
        let project = Project::read(TEXT).unwrap();
        let blank = project.stock().unwrap();
        let part = Arc::new(Part::bare(
            "a.part".to_string(),
            TEXT,
            &project,
            Some(&blank),
        ));
        let body = bedev_verify::BodyChecked {
            touches: Vec::new(),
            unjudged: vec![BodyPart::Holder],
        };
        let checked = Checked {
            of: part.clone(),
            runs: vec![RunReport {
                body: Some(body),
                ..RunReport::default()
            }],
            // Each place as the core says it stands in the blank.
            stands: Some(
                places
                    .iter()
                    .map(|place| project.stands(&blank, place, 0.01))
                    .collect(),
            ),
            leftover: Some(Leftover {
                cells: places.len(),
                volume: places.len() as f64,
                deepest: places.first().copied(),
                places,
                unprobed: 0,
            }),
            air: None,
            sheets: None,
            failed: None,
            fineness: Some(Fineness {
                cell: 0.25,
                tolerance: 0.01,
            }),
        };
        (part, checked)
    }

    fn standing(x: f64, y: f64, z: f64, thickness: f64) -> Standing {
        Standing {
            at: P3::new(x, y, z),
            thickness,
        }
    }

    #[test]
    fn what_is_left_is_said_of_the_surface_it_stands_on_with_why() {
        // Two places on the shelf no run is pointed at, one on the
        // surface that is cut, and one on the blank's underside.
        let under = standing(10.0, 10.0, -10.0, 0.5);
        let (part, checked) = found(vec![
            standing(30.0, 10.0, -4.0, 2.0),
            standing(35.0, 20.0, -4.0, 1.25),
            standing(5.0, 5.0, -2.0, 0.3),
            under,
        ]);
        let grouped = grouped(&part.outline, &part.project, Some(&checked));
        let rows: Vec<(&str, &str, Vec<&str>)> = grouped
            .rows
            .iter()
            .map(|row| {
                let said = row.said.iter().map(String::as_str).collect();
                (row.word, row.name.as_str(), said)
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("surface", "Shelf", vec![]),
                (
                    "surface",
                    "Top",
                    vec![
                        "`T1` does not state its holder, so whether that touches anything is not judged"
                    ]
                ),
            ]
        );
        // Each place is said as the core says it, under the surface the
        // core says it stands on, and is where pressing it marks.
        let stands = checked.stands.as_ref().unwrap();
        let core = |at: usize, alike: &[usize]| Place {
            said: part.project.stands_said(&stands[at]),
            at: stands[at].at,
            alike: alike.iter().map(|&at| stands[at].at).collect(),
        };
        // The shelf's two places are left for one reason, so they are
        // one line, the thicker's, that says there is one more.
        assert_eq!(grouped.rows[0].places, [core(0, &[1])]);
        assert_eq!(grouped.rows[1].places, [core(2, &[])]);
        let both = &grouped.rows[0].places[0];
        assert_eq!(both.line(None), format!("{}, and 1 more place", both.said));
        assert_eq!(grouped.rows[1].places[0].line(None), core(2, &[]).said);
        // Pressed, the line looks at the thicker, pressed again at the
        // other, and then at the other again, which marks it no longer.
        // Its line says which of them is marked.
        let (thicker, other) = (stands[0].at, stands[1].at);
        assert_eq!(both.pressed(None), thicker);
        assert_eq!(both.pressed(Some(stands[2].at)), thicker);
        assert_eq!(both.pressed(Some(thicker)), other);
        assert_eq!(both.pressed(Some(other)), other);
        assert_eq!(
            both.line(Some(other)),
            format!("{}, and 1 more place (2 of 2)", both.said)
        );
        assert_eq!(both.line(Some(stands[2].at)), both.line(None));
        assert!(both.holds(other) && !both.holds(stands[2].at));
        for (row, name) in grouped.rows.iter().zip(["Shelf", "Top"]) {
            for place in &row.places {
                assert!(place
                    .said
                    .contains(&format!("of rest material on `{name}` at")));
            }
        }
        // The shelf has no run, and that is why, as the core says it.
        let why = part.project.why_said(&bedev_project::WhyLeft::NoRun);
        assert!(grouped.rows[0].places[0].said.ends_with(&why));
        assert_eq!(grouped.rows[0].first(), Some(core(0, &[]).said.as_str()));
        // A row is pressed to look at its statement, with the thickest
        // place on it marked.
        let shelf = &grouped.rows[0];
        assert_eq!(
            part.outline[shelf.statement].placed.name.as_deref(),
            Some("Shelf")
        );
        assert_eq!(shelf.at, Some(P3::new(30.0, 10.0, -4.0)));
        // What stands on no surface is said by where it is.
        assert_eq!(grouped.elsewhere, [under]);
    }

    #[test]
    fn a_surface_that_is_not_cut_is_listed_with_why_though_no_place_is_known() {
        let (part, checked) = found(Vec::new());
        let mut entries = part.outline.clone();
        let said = |entries: &[Entry]| -> Vec<String> {
            let grouped = grouped(entries, &part.project, Some(&checked));
            assert!(grouped.elsewhere.is_empty());
            let shelf = grouped.rows.iter().find(|row| row.name == "Shelf");
            let shelf = shelf.expect("the shelf is listed");
            assert_eq!(shelf.at, None);
            shelf.said.clone()
        };
        assert_eq!(said(&entries), ["not cut: no run is pointed at it"]);
        // With a machine read, and no setup that reaches it, that is why.
        let shelf = entries
            .iter_mut()
            .find(|entry| entry.placed.name.as_deref() == Some("Shelf"))
            .unwrap();
        let Some(crate::facts::Facts::Surface(facts)) = &mut shelf.told.facts else {
            panic!("a surface has facts");
        };
        facts.setups = Some(Vec::new());
        assert_eq!(said(&entries), ["not cut: no setup reaches it"]);
        // Before anything is measured only that is said, and of a
        // surface that is cut nothing.
        let grouped = grouped(&entries, &part.project, None);
        let names: Vec<&str> = grouped.rows.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, ["Shelf"]);
    }

    #[test]
    fn the_runs_that_cut_air_are_listed_with_how_long_and_where_the_longest_stretch_begins() {
        use bedev_verify::Travel;
        let (part, mut checked) = found(Vec::new());
        // Not measured yet, nothing is listed.
        assert_eq!(in_air(&part.outline, Some(&checked)), None);
        assert_eq!(in_air(&part.outline, None), None);
        let travel = |length: f64, minutes: f64| Travel { length, minutes };
        let mut air = Air {
            cuts: travel(400.0, 2.0),
            air: travel(100.0, 0.5),
            longest: Some(AirStretch {
                first: 41,
                last: 45,
                travel: travel(60.0, 0.3),
            }),
        };
        let all = |air: Air| AirStretches {
            air,
            stretches: air.longest.into_iter().collect(),
        };
        checked.air = Some(Arc::new(vec![all(air)]));
        let rows = in_air(&part.outline, Some(&checked)).unwrap();
        let run = outline::nth(&part.outline, Line::Run, 0).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].statement, rows[0].step), (run, 41));
        assert_eq!(rows[0].said, "0:30.0 of 2:00.0");
        assert_eq!(Some(&rows[0].name), part.outline[run].label.as_ref());
        // What is said of it in full says its steps from one.
        assert_eq!(air_share(&air), "100.000 of 400.000 mm, 0:30.0 of 2:00.0");
        let longest = air.longest.unwrap();
        assert_eq!(air_stretch(&longest), "60.000 mm, from step 42 to step 46");
        // A run all of whose cuts meet material is not listed.
        air.longest = None;
        checked.air = Some(Arc::new(vec![all(air)]));
        assert_eq!(in_air(&part.outline, Some(&checked)), Some(Vec::new()));
    }

    #[test]
    fn a_touch_of_a_fixture_names_it_and_says_its_step_from_one() {
        let text = "units mm
stock Box(w=100, l=60, h=20, x=0, y=0, z=-20)
tool T1 Endmill(flute_len=20, dia=10.0)
setup Top(offset=G54, sits=0 0 0)
fixture Jaw Box(setup=Top, w=150, l=30, h=40, x=-25, y=-30, z=-48)
frame Low(origin=0 0 -2, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Low
    0 0
    100 0
    100 60
    0 60
)
surface Floor Region(loop=Rim)
run Face(setup=Top, tool=T1, on=Floor, stepover=6.0, stepdown=5,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";
        let project = Project::read(text).unwrap();
        let into = Touch {
            step: 41,
            part: BodyPart::Holder,
            into: bedev_verify::Touched::Fixture(0),
            at: P3::new(1.0, 2.0, 3.0),
            depth: 0.5,
        };
        assert_eq!(
            touch(&into, Some((&project, 0))),
            "step 42 takes the tool's holder 0.500 mm into fixture `Jaw` at (1.000, 2.000, 3.000)"
        );
        // Without the project it is said by its place in its setup.
        assert!(touch(&into, None).contains("into fixture 1 of its setup"));
    }

    #[test]
    fn the_parts_a_tool_does_not_state_are_said_as_a_list() {
        assert_eq!(
            unjudged(&[BodyPart::Shank]),
            "the tool does not state its shank, so whether that touches anything is not judged"
        );
        assert!(unjudged(&[BodyPart::Shank, BodyPart::Holder]).contains("its shank and holder,"));
        let all = [BodyPart::Neck, BodyPart::Shank, BodyPart::Holder];
        assert!(unjudged(&all).contains("its neck, shank and holder,"));
    }
}
