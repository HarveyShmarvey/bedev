//! What can be done to what is chosen, in a strip along the foot of the
//! 3D view: a run of each kind that may cut in it, runs proposed for it,
//! and looking down its axis.

use bedev_project::Line;
use iced::widget::text::Wrapping;
use iced::widget::{button, container, opaque, row, text};
use iced::{Bottom, Center, Element, Fill, Left};

use crate::outline::Entry;
use crate::{adding, facts, properties, proposing, views, Message, Window, STATUS};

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
    /// something a run may cut in and nothing is being put in, pointed
    /// anew or proposed.
    pub(crate) fn actions(&self) -> Option<Element<'_, Message>> {
        let busy = self.adding.is_some() || self.retarget.is_some() || self.proposing.is_some();
        if busy || self.part().is_none() {
            return None;
        }
        let chosen = self.every_chosen();
        let scope = proposing::named_scope(&chosen, self.entries());
        let (said, mut runs) = match offered(&chosen, self.entries()) {
            Some((said, runs)) => (
                said,
                runs.into_iter()
                    .map(|(s, a)| (s, Message::Add(a)))
                    .collect(),
            ),
            None => {
                let entries = self.entries();
                let surface =
                    |at: &usize| entries.get(*at).map(|e| e.placed.line) == Some(Line::Surface);
                let said = match chosen.iter().all(surface) {
                    true => facts::counted(chosen.len(), "surface", "surfaces"),
                    false => facts::counted(chosen.len(), "surface or hole", "surfaces and holes"),
                };
                (said, Vec::new())
            }
        };
        match scope {
            Some(scope) => runs.push((
                proposing::PROPOSE.to_string(),
                Message::Propose(proposing::Act::Ask(scope)),
            )),
            None if runs.is_empty() => return None,
            None => {}
        }
        let palette = self.palette;
        let small = |said: String| text(said).size(STATUS).wrapping(Wrapping::None);
        let mut strip = row![small(said).color(palette.quiet)]
            .spacing(6)
            .align_y(Center);
        for (said, act) in runs {
            strip = strip.push(
                button(small(said))
                    .on_press(act)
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
            container(opaque(
                container(strip)
                    .padding([4, 8])
                    .style(move |_| palette.card()),
            ))
            .padding(10)
            .width(Fill)
            .height(Fill)
            .align_x(Left)
            .align_y(Bottom)
            .into(),
        )
    }
}
