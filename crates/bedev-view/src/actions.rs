//! What can be done to what is chosen, in a strip along the foot of the
//! 3D view: a run of each kind that may cut in it, and looking down its
//! axis.

use bedev_project::Line;
use iced::widget::text::Wrapping;
use iced::widget::{button, container, row, text};
use iced::{Bottom, Center, Element, Fill, Left};

use crate::outline::Entry;
use crate::{adding, facts, properties, views, Message, Window, STATUS};

/// What is pressed to begin a run of a kind: `+` and the kind's word.
pub fn begin(kind: &str) -> String {
    format!("+ {kind}")
}

/// What the strip offers for the statements `chosen` of `entries`, the
/// chosen one first, each with what it says and what it does: for one
/// surface or hole a run of each kind that may cut in it, as the project
/// says, and for several holes one run that drills them all. Nothing when
/// what is chosen is none of those.
pub fn offered(
    chosen: &[usize],
    entries: &[Entry],
) -> Option<(String, Vec<(String, adding::Act)>)> {
    match chosen {
        [] => None,
        [one] => {
            let entry = entries.get(*one)?;
            let line = entry.placed.line;
            let target = line == Line::Surface || (line == Line::Curve && entry.told.is_hole());
            if !target {
                return None;
            }
            let kind = entry.placed.kind.as_ref()?.text.as_str();
            let runs = adding::runs_for(line, kind)
                .into_iter()
                .filter_map(|takes| {
                    let act = properties::run_for(*one, entries, Some(takes))?;
                    Some((begin(takes.kind?), act))
                })
                .collect();
            Some((entry.label.clone().unwrap_or_default(), runs))
        }
        several => {
            let drill = properties::drill_these(several, entries)?;
            let said = facts::counted(several.len(), "hole", "holes");
            Some((said, vec![(properties::DRILL_THESE.to_string(), drill)]))
        }
    }
}

impl Window {
    /// The strip along the foot of the 3D view, while what is chosen is
    /// something a run may cut in and nothing is being put in or pointed
    /// anew.
    pub(crate) fn actions(&self) -> Option<Element<'_, Message>> {
        if self.adding.is_some() || self.retarget.is_some() || self.part().is_none() {
            return None;
        }
        let (said, runs) = offered(&self.every_chosen(), self.entries())?;
        let palette = self.palette;
        let small = |said: String| text(said).size(STATUS).wrapping(Wrapping::None);
        let mut strip = row![small(said).color(palette.quiet)]
            .spacing(6)
            .align_y(Center);
        for (said, act) in runs {
            strip = strip.push(
                button(small(said))
                    .on_press(Message::Add(act))
                    .padding([1, 7])
                    .style(move |_, status| palette.small(true, status)),
            );
        }
        let normal = self.normal_direction().is_some();
        strip = strip.push(
            button(small("normal".to_string()))
                .on_press_maybe(normal.then_some(Message::View(views::Act::Normal)))
                .padding([1, 7])
                .style(move |_, status| palette.small(normal, status)),
        );
        Some(
            container(
                container(strip)
                    .padding([4, 8])
                    .style(move |_| palette.card()),
            )
            .padding(10)
            .width(Fill)
            .height(Fill)
            .align_x(Left)
            .align_y(Bottom)
            .into(),
        )
    }
}
