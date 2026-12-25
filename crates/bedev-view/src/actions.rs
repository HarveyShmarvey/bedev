//! What can be done to what is chosen, in a strip along the foot of the
//! 3D view: a run of each kind that may cut in it, runs proposed for it,
//! and looking down its axis.

use bedev_project::{Line, Project};
use iced::widget::{button, container, opaque, row};
use iced::{Bottom, Center, Element, Fill, Left};

use crate::kit::small;
use crate::outline::Entry;
use crate::short::{gives_way, short};
use crate::words;
use crate::{adding, facts, hint, properties, proposing, views, Message, Window};

/// What is pressed to begin a run of a kind: `+` and the kind's word.
pub fn begin(kind: &str) -> String {
    format!("+ {kind}")
}

/// What the strip offers for the statements `chosen` of `entries`, the
/// chosen one first, each with what it says and what it does: for one
/// surface or hole a run of each kind that may cut in it, as the project
/// says, and for several holes a run that drills them all and one of
/// each other kind that goes down a hole for which a tool of `project`
/// fits them all. Nothing when what is chosen is none of those.
pub fn offered(
    chosen: &[usize],
    entries: &[Entry],
    project: Option<&Project>,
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
            let label = entry.label.clone().unwrap_or_default();
            // A run in what no setup reaches could not be written, so
            // none is offered, and why is said, with a setup that holds
            // it up to put in.
            if entry.told.unreached() {
                let facing = (
                    words::facing::FACING_THIS.to_string(),
                    adding::Act::SetupFacing(*one),
                );
                return Some((format!("{label}: {}", words::facts::NO_SETUP), vec![facing]));
            }
            let runs = adding::runs_for(line, kind)
                .into_iter()
                .filter_map(|takes| {
                    let act = properties::run_for(*one, entries, Some(takes))?;
                    Some((begin(takes.kind?), act))
                })
                .collect();
            Some((label, runs))
        }
        several => {
            let runs = properties::runs_these(several, entries, project);
            let said = facts::counted(several.len(), words::actions::HOLE, words::actions::HOLES);
            (!runs.is_empty()).then_some((said, runs))
        }
    }
}

impl Window {
    /// The strip along the foot of the 3D view, while what is chosen is
    /// something a run may cut in and nothing is being put in, pointed
    /// anew or proposed.
    pub(crate) fn actions(&self) -> Option<Element<'_, Message>> {
        let busy = self.project.adding.is_some()
            || self.mode.retarget().is_some()
            || self.project.proposing.is_some()
            || self.mode.facing();
        if busy || self.part().is_none() {
            return None;
        }
        let chosen = self.every_chosen();
        let scope = proposing::named_scope(&chosen, self.entries());
        let (said, mut runs) = match offered(&chosen, self.entries(), self.project()) {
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
                    true => facts::counted(
                        chosen.len(),
                        words::actions::SURFACE,
                        words::actions::SURFACES,
                    ),
                    false => facts::counted(
                        chosen.len(),
                        words::actions::SURFACE_OR_HOLE,
                        words::actions::SURFACES_AND_HOLES,
                    ),
                };
                (said, Vec::new())
            }
        };
        // While the part is its to-do list, what is not cut, or has
        // something standing on it, says why beside its name, as the
        // report does. What no setup reaches says so already.
        let why = match (&chosen[..], self.todo()) {
            ([one], Some(todo)) if !said.contains(words::facts::NO_SETUP) => todo.why(*one),
            _ => None,
        };
        // Said of a place, it is pressed to mark the place.
        let place = match (&chosen[..], self.todo()) {
            ([one], Some(todo)) if why.is_some() => todo.place(*one).map(|at| (*one, at)),
            _ => None,
        };
        // What is said why is said whole under the pointer, for in the
        // strip it gives way to what is pressed.
        let (said, why, mark) = match (why, place) {
            (Some(why), Some((statement, at))) => (
                format!("{said}:"),
                Some(why.to_string()),
                Some(Message::Surface(statement, Some(at))),
            ),
            (Some(why), None) => (format!("{said}:"), Some(why.to_string()), None),
            (None, _) => (said, None, None),
        };
        // What no setup reaches is said to be so, with nothing to press.
        let unreached = chosen.len() == 1
            && self
                .entries()
                .get(chosen[0])
                .is_some_and(|entry| entry.told.unreached());
        match scope {
            Some(scope) => runs.push((
                words::proposing::PROPOSE.to_string(),
                Message::Propose(proposing::Act::Ask(scope)),
            )),
            None if runs.is_empty() && !unreached => return None,
            None => {}
        }
        let palette = self.looking.palette;
        let mut says = row![small(said).color(palette.quiet)]
            .spacing(6)
            .align_y(Center);
        if let Some(why) = why {
            // Said of a place it is pressed, and else it is only said.
            let shown: Element<'_, Message> = match mark {
                Some(mark) => button(short(why.clone(), None))
                    .on_press(mark)
                    .padding([1, 7])
                    .style(move |_, status| palette.place(false, status))
                    .into(),
                None => short(why.clone(), Some(palette.quiet)).into(),
            };
            says = says.push(hint::saying(shown, why, hint::Side::Over, palette));
        }
        let mut pressed = row![].spacing(6).align_y(Center);
        for (said, act) in runs {
            pressed = pressed.push(
                button(small(said))
                    .on_press(act)
                    .padding([1, 7])
                    .style(move |_, status| palette.small(true, status)),
            );
        }
        let normal = self.normal_direction().is_some();
        pressed = pressed.push(
            button(small(words::actions::NORMAL.to_string()))
                .on_press_maybe(normal.then_some(Message::View(views::Act::Normal)))
                .padding([1, 7])
                .style(move |_, status| palette.small(normal, status)),
        );
        // What is said gives way to what is pressed, which is whole
        // however narrow the 3D view is.
        let strip = gives_way(says, pressed, 6.0);
        Some(
            container(opaque(
                container(strip)
                    .padding([5, 9])
                    .style(move |_| palette.overlay()),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::tests::{told_on_mill, UNDERSIDE};
    use bedev_project::TAKES;

    fn at(entries: &[Entry], name: &str) -> usize {
        let named = |e: &Entry| e.placed.name.as_deref() == Some(name);
        entries.iter().position(named).unwrap()
    }

    /// The part with the setup that is turned over taken out.
    fn one_setup() -> String {
        UNDERSIDE.replace(
            "setup Under(offset=G55, sits=0 0 0, x=1 0 0, z=0 0 -1)\n",
            "",
        )
    }

    #[test]
    fn a_surface_no_setup_reaches_is_offered_no_run_and_says_so() {
        let entries = told_on_mill(&one_setup());
        let belly = at(&entries, "Belly");
        let (said, runs) = offered(&[belly], &entries, None).unwrap();
        assert_eq!(said, "Belly: no setup reaches it");
        // What it is offered is a setup that holds it up.
        let [(offer, adding::Act::SetupFacing(facing))] = &runs[..] else {
            panic!("{runs:?}");
        };
        assert_eq!(
            (offer.as_str(), *facing),
            ("add a setup facing this", belly)
        );
        let (said, runs) = offered(&[at(&entries, "Deck")], &entries, None).unwrap();
        assert_eq!(said, "Deck");
        assert!(runs.iter().any(|(said, _)| said == "+ Face"), "{runs:?}");
        // With a setup that reaches it, it is offered what cuts it.
        let entries = told_on_mill(UNDERSIDE);
        let (said, runs) = offered(&[at(&entries, "Belly")], &entries, None).unwrap();
        assert_eq!(said, "Belly");
        assert!(!runs.is_empty());
    }

    #[test]
    fn a_run_is_offered_only_the_setups_that_reach_what_it_is_pointed_at() {
        let face = TAKES
            .iter()
            .find(|takes| takes.line == Line::Run && takes.kind == Some("Face"))
            .unwrap();
        let holds = face.holds("setup").unwrap();
        let offered = |entries: &[Entry], on: Option<&str>| {
            let offers = adding::offers_for(face, "setup", holds, entries, &[]);
            let says = |field: &str| on.filter(|_| field == "on").map(str::to_string);
            let (offers, none) = adding::reached_offers(face, holds, offers, entries, &says);
            let names: Vec<String> = offers.into_iter().map(|offer| offer.text).collect();
            (names, none)
        };
        let entries = told_on_mill(UNDERSIDE);
        let names = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
        let some = Some(false);
        assert_eq!(offered(&entries, Some("Belly")), (names(&["Under"]), some));
        assert_eq!(offered(&entries, Some("Deck")), (names(&["Top"]), some));
        // Pointed at nothing yet, or at what is not there, every setup
        // is offered.
        assert_eq!(offered(&entries, None), (names(&["Top", "Under"]), None));
        assert_eq!(
            offered(&entries, Some("Nowhere")),
            (names(&["Top", "Under"]), None)
        );
        // Where no setup reaches, none is offered, and that is said.
        let entries = told_on_mill(&one_setup());
        assert_eq!(offered(&entries, Some("Belly")), (Vec::new(), Some(true)));
        // A field that names no setup is offered what it was.
        let tool = face.holds("tool").unwrap();
        let offers = adding::offers_for(face, "tool", tool, &entries, &[]);
        let says = |_: &str| Some("Belly".to_string());
        let (kept, none) = adding::reached_offers(face, tool, offers.clone(), &entries, &says);
        assert_eq!((kept, none), (offers, None));
    }
}
