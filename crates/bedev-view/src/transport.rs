//! Playing the stage's run: the playhead, the ladders of stock it is
//! played against, and the transport under the 3D view.

use std::sync::Arc;

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, slider, text};
use iced::{Center, Element, Fill, Font};

use crate::ladder::{self, Ladder};
use crate::part::Part;
use crate::play::{self, Playhead};
use crate::scene::Shapes;
use crate::{report, Message, Window, STATUS};

impl Window {
    /// A playhead at the end of a stage's run, if the stage is a run's.
    pub(crate) fn head_of(part: &Part, stage: usize) -> Option<Playhead> {
        let played = part.stages.get(stage)?.played.clone()?;
        Some(Playhead::at_end(played))
    }

    /// The ladder of the run the playhead is on, if any of it is asked
    /// for.
    pub(crate) fn ladder(&self) -> Option<&Ladder> {
        let of = &self.head.as_ref()?.of;
        self.ladders
            .iter()
            .find(|ladder| Arc::ptr_eq(&ladder.of, of))
    }

    /// How many of the shown ladder's blocks are handed to the graphics
    /// card.
    pub(crate) fn handed(&self) -> usize {
        match (&self.shapes, self.part()) {
            (Some(shapes), Some(part)) => shapes.0.len().saturating_sub(part.shapes.0.len()),
            _ => 0,
        }
    }

    /// Hands the graphics card the part's shapes and the first `held`
    /// blocks of the shown run's ladder.
    pub(crate) fn hand(&mut self, held: usize) {
        let blocks = self.ladder().map_or(&[][..], |ladder| &ladder.blocks);
        let blocks = &blocks[..held.min(blocks.len())];
        let shapes = match self.part() {
            Some(part) if !blocks.is_empty() => {
                let all = part.shapes.0.iter().chain(blocks).cloned();
                Some(Arc::new(Shapes(all.collect())))
            }
            _ => None,
        };
        if let Some(gone) = std::mem::replace(&mut self.shapes, shapes) {
            crate::away::away(gone);
        }
    }

    /// Looks at the stage's run from its end, as it was left, which is
    /// how a run is first looked at.
    pub(crate) fn rewind(&mut self) {
        self.head = self.part().and_then(|part| Self::head_of(part, self.stage));
        self.hand(0);
    }

    /// Moves the playhead of the stage's run. The first time a run is
    /// played its ladder is asked for.
    pub(crate) fn play(&mut self, act: play::Act) {
        let Some(head) = &mut self.head else {
            return;
        };
        head.act(act);
        self.want();
    }

    /// Asks for the ladder of the run the playhead is on, once the
    /// playhead is anywhere but the run's end, where the stock is the one
    /// the run left.
    pub(crate) fn want(&mut self) {
        let Some(head) = self.head.as_ref().filter(|head| !head.ended()) else {
            return;
        };
        let of = head.of.clone();
        if self.ladders.iter().any(|l| Arc::ptr_eq(&l.of, &of)) {
            return;
        }
        // The ladders of a few runs are kept, and the oldest let go.
        if self.ladders.len() >= LADDERS {
            self.ladders.remove(0).let_go();
        }
        let ladder = Ladder::of(of);
        self.asked = Some(ladder.job());
        self.ladders.push(ladder);
    }

    /// The ladder that has been asked for since this was last taken.
    pub(crate) fn take_asked(&mut self) -> Option<ladder::Job> {
        self.asked.take()
    }

    /// A frame has come `waited` seconds after the one before: what is
    /// playing moves on, and a few more of the shown ladder's blocks are
    /// handed to the graphics card.
    pub(crate) fn played(&mut self, waited: f64) {
        if let Some(head) = &mut self.head {
            // A frame that was long in coming does not throw the tool
            // ahead.
            head.pass(waited.min(LONGEST) * play::SPEEDS[self.speed]);
        }
        let held = self.handed();
        let more = self.ladder().map_or(0, |ladder| ladder.admit(held, HANDED));
        if more > 0 {
            self.hand(held + more);
        }
    }

    /// What plays the stage's run, under the 3D view: nothing for a stage
    /// that is no run's.
    pub(crate) fn transport(&self) -> Option<Element<'_, Message>> {
        let head = self.head.as_ref()?;
        let palette = self.palette;
        let small = |word: &'static str, act: play::Act| {
            button(
                text(word)
                    .size(STATUS)
                    .font(Font::MONOSPACE)
                    .wrapping(Wrapping::None),
            )
            .on_press(Message::Play(act))
            .padding([2, 7])
            .style(move |_, status| palette.small(true, status))
        };
        let toggle = if head.playing { "pause" } else { "play" };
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
        let whole = head.of.whole();
        let bar = slider(0.0..=whole, head.of.seconds(head.at), |seconds| {
            Message::Play(play::Act::Seek(seconds))
        })
        .step((whole / 2000.0).max(1e-6))
        .height(14)
        .style(move |_, status| palette.bar(status));
        let speed = button(
            text(format!("{}\u{d7}", play::SPEEDS[self.speed]))
                .size(STATUS)
                .width(24)
                .align_x(Center)
                .wrapping(Wrapping::None),
        )
        .on_press(Message::Faster)
        .padding([2, 7])
        .style(move |_, status| palette.small(true, status));
        let keys = row![
            small("|<", play::Act::Jump { end: false }),
            small("<", play::Act::Step { on: false }),
            toggle,
            small(">", play::Act::Step { on: true }),
            small(">|", play::Act::Jump { end: true }),
        ]
        .spacing(3);

        // The step the tool is at or has last passed, counted from one,
        // the time gone of the run's whole time, and the live tool pose.
        let steps = head.of.path.steps.len();
        let step_said = format!(
            "step {}/{}",
            report::step(head.at.floor() as usize).min(steps),
            steps,
        );
        let clock_said = format!(
            "{}/{}",
            play::clock(head.of.seconds(head.at)),
            play::clock(whole),
        );
        // While the ladder is being made the stock may stand behind the
        // tool, and the transport says so.
        let making = match self.ladder() {
            Some(Ladder {
                failed: Some(why), ..
            }) => Some(why.to_string()),
            Some(ladder) if ladder.left > 0 => Some("cutting the stock\u{2026}".to_string()),
            _ => None,
        };
        let quiet = |said: String| {
            text(said)
                .size(STATUS)
                .font(Font::MONOSPACE)
                .color(palette.quiet)
                .wrapping(Wrapping::None)
        };
        let mut readout = row![quiet(step_said), quiet(clock_said)].spacing(10);
        if let Some(pose) = head.of.pose(head.at) {
            let (tip, axis) = play::pose_readout(pose);
            readout = readout.push(quiet(tip)).push(quiet(axis));
        }
        if let Some(making) = making {
            readout = readout.push(quiet(making));
        }
        // Where nothing says how long the run's moves that do not cut
        // take, what they are played at is said.
        if head.of.assumes() {
            readout = readout.push(quiet(assumed()));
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

/// What the transport says of a run whose moves that do not cut are
/// played at a rate of the window's own.
pub(crate) fn assumed() -> String {
    format!(
        "rapids played at {} mm/min: no rapid rate is stated",
        play::RAPID
    )
}

/// How many runs' ladders are kept at once.
pub(crate) const LADDERS: usize = 4;

/// The most bytes of a ladder's blocks handed to the graphics card in one
/// frame.
pub(crate) const HANDED: usize = 2 << 20;

/// The longest a frame is taken to have waited, in seconds, when what is
/// playing is moved on by it.
pub(crate) const LONGEST: f64 = 0.1;
