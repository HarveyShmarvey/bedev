//! What checking says of a project: what each run did that it should not
//! have, where its tool above the flutes went into material, how much of
//! the tool it put in the cut, and what is left standing after the last.
//! It is measured after the part is shown, and shown as it becomes known.
//! A place it names is pressed to be marked in the 3D view.

use std::sync::Arc;

use bedev_math::P3;
use bedev_project::{Fineness, RunReport};
use bedev_verify::{BodyPart, Finding, Leftover, Touch, Worst};
use iced::widget::text::Wrapping;
use iced::widget::{button, column, row, scrollable, space, text};
use iced::{Element, Fill};

use crate::outline;
use crate::palette::Palette;
use crate::part::Part;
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
    /// Why no more could be measured, if so.
    pub failed: Option<crate::measure::Unmeasured>,
    /// How finely what is known so far was looked for. Nothing until
    /// some of it is measured.
    pub fineness: Option<Fineness>,
}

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
        phrases.extend(counted(self.findings, "finding", "findings"));
        phrases.extend(counted(self.touches, "touch", "touches"));
        if self.leftover {
            phrases.push(leftover.to_string());
        }
        phrases
    }
}

impl Checked {
    /// How finely checking looked, as it is said wherever the window
    /// says what checking found.
    pub(crate) fn how_fine(&self) -> Option<String> {
        self.fineness.map(|fineness| format!("checked: {fineness}"))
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
        Tally::Done(Found {
            findings: self
                .runs
                .iter()
                .filter_map(|r| r.findings.as_ref().map(Vec::len))
                .sum(),
            touches: self
                .runs
                .iter()
                .filter_map(|r| r.body.as_ref().map(|b| b.touches.len()))
                .sum(),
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
pub fn touch(touch: &Touch) -> String {
    Touch {
        step: step(touch.step),
        ..*touch
    }
    .to_string()
}

/// The most of something a run put in the cut, and the step it was at.
pub fn worst(worst: &Worst) -> String {
    format!("{:.3} mm at step {}", worst.amount, step(worst.step))
}

/// Words joined as a list is said: `a`, `a and b`, `a, b and c`.
pub(crate) fn listed(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// What is said of the parts of a tool that it does not state.
pub fn unjudged(parts: &[BodyPart]) -> String {
    let parts: Vec<String> = parts.iter().map(BodyPart::to_string).collect();
    format!(
        "the tool does not state its {}, so whether that touches anything is not judged",
        listed(&parts)
    )
}

/// How much is said to be left standing.
pub fn volume(left: &Leftover) -> String {
    format!("{:.1} cubic mm", left.volume)
}

/// What is said where nothing is left standing.
pub const NOTHING_LEFT: &str = "nothing is left standing that the finished part does not keep";

/// What is said while something is still being measured.
pub const MEASURING: &str = "measuring\u{2026}";

/// What is said while a run is still being checked.
pub const CHECKING: &str = "checking\u{2026}";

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

/// The report pane: what is left standing after the last run, each place
/// pressed to mark it in the 3D view, and under that what an import
/// could not say of the model the project was made from. `measuring` is
/// true while what is not known yet is still to come.
pub fn view<'a>(
    checked: Option<&'a Checked>,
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
                .size(crate::STATUS)
                .color(palette.quiet)
                .wrapping(Wrapping::WordOrGlyph),
        );
    }
    rows = rows.push(heading("left standing", palette));
    let failed = checked.and_then(|checked| checked.failed.as_ref());
    match checked.and_then(|checked| checked.leftover.as_ref()) {
        None if failed.is_some() || !measuring => {}
        None => rows = rows.push(quiet(MEASURING, palette)),
        Some(left) if left.cells == 0 => rows = rows.push(quiet(NOTHING_LEFT, palette)),
        Some(left) => {
            rows = rows.push(text(volume(left)).wrapping(Wrapping::WordOrGlyph));
            for place in &left.places {
                let is_marked = marked == Some(place.at);
                rows = rows.push(
                    button(text(place.to_string()).wrapping(Wrapping::WordOrGlyph))
                        .on_press(Message::Mark(Mark::place(place.at)))
                        .padding([2, 6])
                        .width(Fill)
                        .style(move |_, status| palette.place(is_marked, status)),
                );
            }
            if left.unprobed > 0 {
                rows = rows.push(quiet(
                    "it may be thicker where it was not measured",
                    palette,
                ));
            }
        }
    }
    if let Some(why) = failed {
        rows = rows.push(
            text(why.to_string())
                .color(palette.fault)
                .wrapping(Wrapping::WordOrGlyph),
        );
    }
    if !unsaid.is_empty() {
        // What the import could not say is counted quietly beside its
        // heading.
        let counted = row![
            heading("not said", palette),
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
            touch(&Touch {
                step: 41,
                part: BodyPart::Shank,
                into: Touched::Stock,
                at,
                depth: 0.5,
            }),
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
