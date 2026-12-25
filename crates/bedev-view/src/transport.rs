//! Playing the stage's run: the playhead, the ladders of stock it is
//! played against, and the transport under the 3D view.

use std::sync::Arc;

use crate::hint::{hinted, Side};
use crate::words;
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, slider, stack, text};
use iced::{Center, Element, Fill, Font};

use crate::kit::STATUS;
use crate::ladder::Ladder;
use crate::part::Part;
use crate::play::{self, Playhead};
use crate::scene::Shapes;
use crate::travel::{self, Stood};
use crate::{report, Message, Window};

impl Window {
    /// A playhead at the end of a stage's run, if the stage is a run's.
    pub(crate) fn head_of(part: &Part, stage: usize) -> Option<Playhead> {
        let played = part.stages.get(stage)?.played.clone()?;
        Some(Playhead::at_end(played))
    }

    /// The ladder of the run the playhead is on, if any of it is asked
    /// for.
    pub(crate) fn ladder(&self) -> Option<&Ladder> {
        let of = &self.looking.head.as_ref()?.of;
        self.project
            .ladders
            .iter()
            .find(|ladder| Arc::ptr_eq(&ladder.of, of))
    }

    /// How many of the shown ladder's blocks are handed to the graphics
    /// card.
    pub(crate) fn handed(&self) -> usize {
        let before = usize::from(self.project.tinted.is_some() || self.project.painted.is_some())
            + self
                .project
                .stood
                .as_ref()
                .map_or(0, |(tool, _)| tool.0.len());
        match (&self.project.shapes, self.part()) {
            (Some(shapes), Some(part)) => {
                let held = shapes.0.len().saturating_sub(part.shapes.0.len());
                held.saturating_sub(before)
            }
            _ => 0,
        }
    }

    /// Hands the graphics card the part's shapes, then the shown stage's
    /// stock coloured, or the finished part in the order of its surfaces,
    /// when one is shown, then the tool that does not fit, when one is,
    /// and then the first `held` blocks of the shown run's ladder.
    pub(crate) fn hand(&mut self, held: usize) {
        let blocks = self.ladder().map_or(&[][..], |ladder| &ladder.blocks);
        let blocks = &blocks[..held.min(blocks.len())];
        let tinted = self.coloured().cloned();
        // The part is coloured by one thing at a time.
        let painted = self.by_surface().filter(|_| tinted.is_none()).cloned();
        let between = match (&tinted, &painted) {
            (Some(coloured), _) => Some(&coloured.shape),
            (None, Some(faced)) => Some(&faced.shape),
            (None, None) => None,
        };
        let stood = self.misfit();
        let tool = stood.iter().flat_map(|(tool, _)| &tool.0);
        let tool = tool.map(|(shape, _)| shape);
        let shapes = match self.part() {
            Some(part) if !blocks.is_empty() || between.is_some() || stood.is_some() => {
                let all = part.shapes.0.iter().chain(between).chain(tool);
                let all = all.chain(blocks).cloned();
                Some(Arc::new(Shapes(all.collect())))
            }
            _ => None,
        };
        if let Some(gone) = std::mem::replace(&mut self.project.shapes, shapes) {
            crate::away::away(gone);
        }
        self.project.tinted = tinted.filter(|_| self.project.shapes.is_some());
        self.project.painted = painted.filter(|_| self.project.shapes.is_some());
        self.project.stood = stood.filter(|_| self.project.shapes.is_some());
    }

    /// Looks at the stage's run from its end, as it was left, which is
    /// how a run is first looked at.
    pub(crate) fn rewind(&mut self) {
        self.looking.head = self
            .part()
            .and_then(|part| Self::head_of(part, self.looking.stage));
        self.hand(0);
    }

    /// Moves the playhead of the stage's run. The first time a run is
    /// played its ladder is asked for.
    pub(crate) fn play(&mut self, act: play::Act) {
        let Some(head) = &mut self.looking.head else {
            return;
        };
        head.act(act);
        // The eye goes with a tool that is played, and stays no longer at
        // the place it went to see.
        if head.playing {
            self.looking.went = None;
        }
        self.want();
    }

    /// Asks for the ladder of the run the playhead is on, once the
    /// playhead is anywhere but the run's end, where the stock is the one
    /// the run left.
    pub(crate) fn want(&mut self) {
        let Some(head) = self.looking.head.as_ref().filter(|head| !head.ended()) else {
            return;
        };
        let of = head.of.clone();
        if self.project.ladders.iter().any(|l| Arc::ptr_eq(&l.of, &of)) {
            return;
        }
        // The ladders of a few runs are kept, and the oldest let go.
        if self.project.ladders.len() >= LADDERS {
            self.project.ladders.remove(0).let_go();
        }
        let ladder = Ladder::of(of);
        self.project.jobs.ask(ladder.job());
        self.project.ladders.push(ladder);
    }

    /// True while the shown ladder has blocks the graphics card has yet
    /// to be handed, a few to a frame.
    pub(crate) fn handing(&self) -> bool {
        let held = self.handed();
        self.ladder()
            .is_some_and(|ladder| ladder.admit(held, HANDED) > 0)
    }

    /// A frame has come `waited` seconds after the one before: what is
    /// playing moves on, and a few more of the shown ladder's blocks are
    /// handed to the graphics card.
    pub(crate) fn played(&mut self, waited: f64) {
        if let Some(head) = &mut self.looking.head {
            // A frame that was long in coming does not throw the tool
            // ahead.
            head.pass(waited.min(LONGEST) * play::SPEEDS[self.looking.speed]);
        }
        let held = self.handed();
        let more = self.ladder().map_or(0, |ladder| ladder.admit(held, HANDED));
        if more > 0 {
            self.hand(held + more);
        }
    }

    /// The line of the program shown that the step the playhead is at or
    /// has last passed wrote, as the program has it, with its number: the
    /// joints' values are what that line says. It has the room of the
    /// program's longest line. Nothing where the program shown is not the
    /// run's.
    pub(crate) fn line_said(&self) -> Option<Said> {
        let number = self.active_program_line()?;
        let text = &self.shown_program()?.text;
        let line = text.line(number)?.trim();
        let numbers = text.len().to_string().len();
        Some(Said {
            said: words::transport::at_line(&number, &line),
            room: "line : ".len() + numbers + text.widest(),
            stood: None,
        })
    }

    /// What the core says each of the machine's joints that turn is at the
    /// step the playhead is at or has last passed, as the program writes
    /// it. Nothing on a machine with no joint that turns, or with no
    /// program.
    pub(crate) fn turned_said(&self) -> Vec<Said> {
        let turned = || {
            let head = self.looking.head.as_ref()?;
            let program = self.part()?.program.as_ref().ok()?;
            Some(program.turned_along(self.stage_run()?, head.at))
        };
        let turned = turned().unwrap_or_default().into_iter();
        turned
            .map(|joint| Said {
                said: joint.said,
                room: joint.room,
                stood: Some(joint.stood),
            })
            .collect()
    }

    /// What plays the stage's run, under the 3D view: nothing for a stage
    /// that is no run's.
    pub(crate) fn transport(&self) -> Option<Element<'_, Message>> {
        let head = self.looking.head.as_ref()?;
        let palette = self.looking.palette;
        let small = |word: &'static str, act: play::Act, says: &'static str| {
            let key = button(
                text(word)
                    .size(STATUS)
                    .font(Font::MONOSPACE)
                    .wrapping(Wrapping::None),
            )
            .on_press(Message::Play(act))
            .padding([2, 7])
            .style(move |_, status| palette.small(true, status));
            hinted(key, says, Side::Over, palette)
        };
        let toggle = if head.playing {
            words::transport::PAUSE
        } else {
            words::transport::PLAY
        };
        let toggle = button(
            text(toggle)
                .size(STATUS)
                .width(38)
                .align_x(Center)
                .wrapping(Wrapping::None),
        )
        .on_press(Message::Play(play::Act::Toggle))
        .padding([2, 7])
        .style(move |_, status| palette.switch(head.playing, status));
        let toggle = hinted(toggle, words::hint::PLAY, Side::Over, palette);
        let whole = head.of.whole();
        let bar = slider(0.0..=whole, head.of.seconds(head.at), |seconds| {
            Message::Play(play::Act::Seek(seconds))
        })
        .step((whole / 2000.0).max(1e-6))
        .height(14)
        .style(move |_, status| palette.bar(status));
        let speed = button(
            text(format!("{}\u{d7}", play::SPEEDS[self.looking.speed]))
                .size(STATUS)
                .width(24)
                .align_x(Center)
                .wrapping(Wrapping::None),
        )
        .on_press(Message::Faster)
        .padding([2, 7])
        .style(move |_, status| palette.small(true, status));
        let speed = hinted(speed, words::hint::SPEED, Side::Over, palette);
        let keys = row![
            small(
                words::transport::FIRST,
                play::Act::Jump { end: false },
                words::hint::FIRST
            ),
            small(
                words::transport::BACK,
                play::Act::Step { on: false },
                words::hint::BACK
            ),
            toggle,
            small(
                words::transport::ON,
                play::Act::Step { on: true },
                words::hint::ON
            ),
            small(
                words::transport::LAST,
                play::Act::Jump { end: true },
                words::hint::LAST
            ),
        ]
        .spacing(3);

        // While the ladder is being made the stock may stand behind the
        // tool, and the transport says so.
        let making = match self.ladder() {
            Some(Ladder {
                failed: Some(why), ..
            }) => Some(why.to_string()),
            Some(ladder) if ladder.left > 0 => Some(words::transport::MAKING.to_string()),
            _ => None,
        };
        // Each thing said stands in as much room as the longest it says
        // anywhere along the run, so that the line breaks where it does
        // wherever the playhead is, and the keys over it stay where they
        // are while the run plays.
        let mut readout = row![].spacing(10);
        for Said { said, room, stood } in
            readout_of(head, self.turned_said(), self.line_said(), making)
        {
            let unseen = text(words::transport::ZERO.repeat(room))
                .size(STATUS)
                .font(Font::MONOSPACE)
                .color(iced::Color::TRANSPARENT)
                .wrapping(Wrapping::None);
            let said = text(said)
                .size(STATUS)
                .font(Font::MONOSPACE)
                .color(palette.quiet)
                .wrapping(Wrapping::None);
            let bar = stood.map(|stood| travel::bar(stood, palette));
            let said = row![stack![unseen, said]].push(bar);
            readout = readout.push(said.spacing(4).align_y(Center));
        }
        let strip = column![
            row![keys, bar, speed].spacing(8).align_y(Center),
            readout.wrap().vertical_spacing(2),
        ]
        .spacing(3);
        Some(
            container(strip)
                .padding([5, 8])
                .width(Fill)
                .clip(true)
                .style(move |_| palette.status())
                .into(),
        )
    }
}

/// One thing the transport says under its keys, and how many letters of
/// room it stands in: as many as the longest it says anywhere along the
/// run.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Said {
    pub said: String,
    pub room: usize,
    /// Where along its travel the joint it says stands, drawn after it,
    /// when it says a joint's.
    pub stood: Option<Stood>,
}

/// What the transport says under its keys with the playhead at `head`:
/// the step the tool is at or has last passed, counted from one, the time
/// gone of the run's whole time, where the tool is, where each of the
/// machine's joints that turn is, `turned`, on a machine that has them, the
/// program's `line` for the step where there is one, what is said while
/// the run's ladder is being made, `making`, which has its room whether
/// or not anything is said, and what the run's moves that do not cut are
/// played at where nothing says how long they take.
pub(crate) fn readout_of(
    head: &Playhead,
    turned: Vec<Said>,
    line: Option<Said>,
    making: Option<String>,
) -> Vec<Said> {
    let whole = head.of.whole();
    let steps = head.of.path.steps.len();
    let step = report::step(head.at.floor() as usize).min(steps);
    let count = steps.to_string();
    let clock = |seconds: f64| bedev_project::clock(seconds / 60.0);
    let (now, all) = (clock(head.of.seconds(head.at)), clock(whole));
    let mut said = vec![
        Said {
            room: "step /".len() + 2 * count.len(),
            said: words::transport::at_step(&step, &count),
            stood: None,
        },
        Said {
            room: 1 + 2 * all.len(),
            said: format!("{now}/{all}"),
            stood: None,
        },
    ];
    if let Some(pose) = head.of.pose(head.at) {
        let (tip, axis) = play::pose_readout(pose);
        let [tip_room, axis_room] = head.of.room();
        said.push(Said {
            said: tip,
            room: tip_room,
            stood: None,
        });
        said.push(Said {
            said: axis,
            room: axis_room,
            stood: None,
        });
    }
    said.extend(turned);
    said.extend(line);
    let making = making.unwrap_or_default();
    said.push(Said {
        room: making
            .chars()
            .count()
            .max(words::transport::MAKING.chars().count()),
        said: making,
        stood: None,
    });
    if head.of.assumes() {
        let assumed = assumed();
        said.push(Said {
            room: assumed.chars().count(),
            said: assumed,
            stood: None,
        });
    }
    said
}

/// What the transport says of a run whose moves that do not cut are
/// played at a rate of the window's own.
pub(crate) fn assumed() -> String {
    words::transport::rapids_played_at_mm_min_no(&(play::RAPID))
}

/// How many runs' ladders are kept at once.
pub(crate) const LADDERS: usize = 4;

/// The most bytes of a ladder's blocks handed to the graphics card in one
/// frame.
pub(crate) const HANDED: usize = 2 << 20;

/// The longest a frame is taken to have waited, in seconds, when what is
/// playing is moved on by it.
pub(crate) const LONGEST: f64 = 0.1;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::play::tests::run;

    #[test]
    fn what_the_transport_says_keeps_its_room_as_a_run_plays_and_its_ladder_is_made() {
        let run = run();
        let rooms = |said: &[Said]| said.iter().map(|said| said.room).collect::<Vec<_>>();
        let mut head = Playhead::at_end(run.clone());
        let ended = rooms(&readout_of(&head, Vec::new(), None, None));
        for hundredth in 0..=(run.end() * 100.0) as usize {
            head.at = hundredth as f64 / 100.0;
            for making in [None, Some(words::transport::MAKING.to_string())] {
                let said = readout_of(&head, Vec::new(), None, making);
                assert_eq!(rooms(&said), ended, "{}", head.at);
                for one in &said {
                    assert!(one.said.chars().count() <= one.room, "{}", one.said);
                }
            }
        }
        // What is said while the ladder is made has its place when
        // nothing is said there.
        let quiet = readout_of(&head, Vec::new(), None, None);
        let making = readout_of(
            &head,
            Vec::new(),
            None,
            Some(words::transport::MAKING.to_string()),
        );
        assert_eq!(quiet.len(), making.len());
        let at = making
            .iter()
            .position(|said| said.said == words::transport::MAKING)
            .unwrap();
        assert_eq!(quiet[at].said, "");
        // Where the joints that turn are is said after where the tool
        // is, in the words it is given in.
        let turned = Said {
            said: "A88.417 C-2.000".to_string(),
            room: 16,
            stood: None,
        };
        let said = readout_of(&head, vec![turned.clone()], None, None);
        assert_eq!(said.len(), quiet.len() + 1);
        let axis = said
            .iter()
            .position(|s| s.said.starts_with("axis"))
            .unwrap();
        assert_eq!(said[axis + 1], turned);
        // The time gone is said as the core says a time.
        assert_eq!(said[1].said, "0:11.6/0:11.6");
    }
}
