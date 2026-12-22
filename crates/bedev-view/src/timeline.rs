//! The timeline along the window's bottom: the program of the setup shown
//! as it passes, each run a block as wide as the core says it takes,
//! coloured by its tool, with the tool changes between them and one bar
//! across all of it that is dragged to look anywhere in the program.
//!
//! Every time here is the core's, said in the core's words:
//! `bedev_project::Program::times` for a run and their sum for the
//! program. What the core does not time has no width: a run of a machine
//! that states no rapid rate is as wide as its cutting, and a tool change
//! of no stated time is a mark of one fixed width that is drawn hollow
//! and takes none of the program's time.
//!
//! What a run's time counts that is no step of it, the turn of the part
//! before it and the turn that ends the program, is the lead and the tail
//! of its block, which stand lower than the rest: the bar is at the run's
//! first step where the lead ends and at its last where the tail begins.
//!
//! Where checking says a run's longest stretch of cutting that meets no
//! material is, that part of the run's block is drawn washed out,
//! between a line along its top and one along its foot.

use bedev_project::{clock, Line, PathTime, Time, ToolChange};
use bedev_verify::{Air, AirStretch, AirStretches};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::text::{self, Paragraph as _};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::widget::text::Wrapping;
use iced::widget::{container, row, space, text as said, tooltip};
use iced::{
    alignment, Center, Color, Element, Event, Fill, Font, Length, Pixels, Point, Rectangle, Size,
};

use crate::palette::{Palette, SMALL};
use crate::play::{self, Played};
use crate::program::{NoProgram, SetupProgram};
use crate::{facts, outline, Message, Window, STATUS, STRONG, TAB};

/// What the timeline is called, where it is opened and closed and at its
/// own left.
pub const WORD: &str = "timeline";

/// How high the timeline stands, whatever it shows.
const HIGH: f32 = 72.0;

/// How high the blocks are, and the marks under them that count the
/// minutes.
const BLOCKS: f32 = 24.0;
const MARKS: f32 = 13.0;

/// How wide the mark of a tool change is that the machine's file gives no
/// time: it takes none of the program's.
const UNTIMED: f32 = 7.0;

/// The radius of the knob at the bar's top.
const KNOB: f32 = 4.0;

/// The least room between two marks that count the minutes.
const APART: f32 = 72.0;

/// The minutes between two such marks, the least first.
const EVERY: [f64; 12] = [
    0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0,
];

/// How much of its colour a block keeps that the bar has passed, and one
/// it has yet to come to.
const DONE: f32 = 0.92;
const TO_COME: f32 = 0.42;

/// How much of the pane's colour lies over the parts of a block where the
/// run's stretches of cutting in air are, and how high the lines of the
/// block's own colour are that are left along its top and foot.
const AIR: f32 = 0.62;
const AIR_EDGE: f32 = 2.0;

/// The least width the run's longest stretch is drawn with, so that a
/// short one is seen.
const AIR_LEAST: f32 = 2.0;

/// What is done to the timeline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Act {
    /// Open it, or close it.
    Toggle,
    /// The bar was put on this run of the project, where this share of
    /// the time the core counts of it is gone.
    To { run: usize, share: f64 },
    /// The bar was let go of.
    Released,
    /// The cursor is over this run's block, or over none.
    Over(Option<usize>),
}

/// How long a whole program takes: what is known of it, and what that
/// leaves out, in the words `bedev emit` says it in.
pub fn whole_said(time: &Time) -> String {
    let known = clock(time.known());
    match (time.repositioning, time.tool_changing) {
        (Some(_), Some(_)) => known,
        (None, None) => format!("{known}, cutting only"),
        (None, Some(_)) => format!("{known}, less rapid"),
        (Some(_), None) => format!("{known}, less tool changes"),
    }
}

/// The parts of a program's time, in the words `bedev emit` says them in.
pub fn parts_said(time: &Time) -> String {
    let part = |minutes: Option<f64>| minutes.map_or("not known".to_string(), clock);
    format!(
        "cutting {}, rapid {}, {} {}",
        clock(time.cutting),
        part(time.repositioning),
        facts::counted(time.tool_changes, "tool change", "tool changes"),
        part(time.tool_changing),
    )
}

/// What of a program's moves is not timed, in the words `bedev emit` says
/// it in.
pub fn untimed_said(time: &Time) -> String {
    format!(
        "{} from where the machine's own lines leave the tool not timed",
        facts::counted(time.untimed, "move", "moves")
    )
}

/// The minutes of a run the core counts, without the tool change before
/// it.
fn counted(time: &PathTime) -> f64 {
    time.cutting + time.repositioning.unwrap_or(0.0)
}

/// How long the part of a run's cutting takes that meets no material, at
/// its feeds, under the word a setup's sheet heads it with.
pub fn air_said(air: &Air) -> String {
    format!("{} {}", crate::report::IN_AIR, clock(air.air.minutes))
}

/// Where one run stands along a timeline so wide: its block, and before
/// it the mark of its tool change, if its tool is changed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    /// Which of the project's runs.
    pub run: usize,
    /// Which of the project's tools it is cut with.
    pub tool: usize,
    /// Where the tool change before it begins and how wide it is, and
    /// whether that width is its time. Nothing where the tool is kept.
    pub change: Option<(f32, f32, bool)>,
    /// Where its block begins, and how wide it is.
    pub from: f32,
    pub wide: f32,
    /// How wide the parts of its block are that are no step of it: the
    /// turn of the part before its first step, and the turn that ends
    /// the program after its last.
    pub lead: f32,
    pub tail: f32,
    /// The minutes of the program gone where its block begins, and the
    /// minutes it takes.
    pub began: f64,
    pub took: f64,
}

/// Where the runs of a program stand along a timeline `wide` across. What
/// the core times is as wide as its share of the time the core knows of
/// the program; the tool changes it does not time are given their marks'
/// room first.
pub fn spans(program: &SetupProgram, wide: f32) -> Vec<Span> {
    let known = program.time().known();
    let untimed = |time: &&PathTime| time.tool_change == ToolChange::Changed(None);
    let marks = program.times.iter().filter(untimed).count() as f32 * UNTIMED;
    let room = (wide - marks).max(0.0);
    let scale = if known > 0.0 {
        f64::from(room) / known
    } else {
        0.0
    };
    let mut spans = Vec::with_capacity(program.times.len());
    let (mut at, mut gone) = (0.0_f32, 0.0_f64);
    for (nth, time) in program.times.iter().enumerate() {
        let change = match time.tool_change {
            ToolChange::Kept => None,
            ToolChange::Changed(Some(minutes)) => {
                gone += minutes;
                Some(((minutes * scale) as f32, true))
            }
            ToolChange::Changed(None) => Some((UNTIMED, false)),
        };
        let change = change.map(|(across, timed)| {
            let from = at;
            at += across;
            (from, across, timed)
        });
        let took = counted(time);
        let across = (took * scale) as f32;
        let steps = program.step_times.get(nth);
        let part = |minutes: f64| (minutes * scale) as f32;
        spans.push(Span {
            lead: steps.map_or(0.0, |steps| part(play::lead(steps)).min(across)),
            tail: steps.map_or(0.0, |steps| part(play::tail(steps)).min(across)),
            run: program.held.start + nth,
            tool: program.tools.get(nth).copied().unwrap_or(0),
            change,
            from: at,
            wide: across,
            began: gone,
            took,
        });
        at += across;
        gone += took;
    }
    spans
}

/// The run a place `x` along a timeline is on, and the share of its
/// block that lies before the place. On a tool change it is the start of
/// the run the tool is changed for, and past either end it is that end.
pub fn under(spans: &[Span], x: f32) -> Option<(usize, f64)> {
    let last = spans.last()?;
    for span in spans {
        if x < span.from {
            return Some((span.run, 0.0));
        }
        if x < span.from + span.wide {
            return Some((span.run, f64::from((x - span.from) / span.wide)));
        }
    }
    Some((last.run, 1.0))
}

/// The run whose block or tool change the cursor at `x` is over.
fn over(spans: &[Span], x: f32) -> Option<usize> {
    let within = |span: &&Span| {
        let from = span.change.map_or(span.from, |(from, ..)| from);
        from <= x && x < span.from + span.wide
    };
    spans.iter().find(within).map(|span| span.run)
}

/// Where along a timeline the bar stands that is on this run with this
/// share of its counted time gone.
pub fn bar_at(spans: &[Span], run: usize, share: f64) -> Option<f32> {
    let span = spans.iter().find(|span| span.run == run)?;
    Some(span.from + span.wide * share.clamp(0.0, 1.0) as f32)
}

/// The shares of a run's counted time between which a stretch of its
/// cutting that meets no material lies, as the run is played: from
/// where the cut that arrives at the stretch's first step begins to its
/// last step. Nothing for a stretch that takes none of that time.
pub fn air_shares(played: &Played, stretch: &AirStretch) -> Option<(f64, f64)> {
    let from = played.share(stretch.first.saturating_sub(1) as f64);
    let to = played.share(stretch.last as f64);
    (to > from).then_some((from, to))
}

/// Where a run's cutting meets no material, as its block shows it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AirShares {
    /// The shares of the run's counted time between which each stretch
    /// lies, in the run's order, with those that meet or overlap made
    /// one.
    pub every: Vec<(f64, f64)>,
    /// Those of the longest stretch.
    pub longest: Option<(f64, f64)>,
}

/// Where every stretch of a run's cutting that meets no material lies
/// in the run's counted time, as the run is played.
pub fn every_air(played: &Played, air: &AirStretches) -> AirShares {
    let mut every: Vec<(f64, f64)> = Vec::with_capacity(air.stretches.len());
    for shares in air.stretches.iter().filter_map(|s| air_shares(played, s)) {
        match every.last_mut() {
            // The stretches come in the run's order: one that begins
            // before the last ends goes on from it.
            Some(last) if shares.0 <= last.1 => last.1 = last.1.max(shares.1),
            _ => every.push(shares),
        }
    }
    let longest = air.air.longest.and_then(|s| air_shares(played, &s));
    AirShares { every, longest }
}

/// Where along a timeline the part of a run's block lies that is between
/// two shares of its counted time: where it begins, and how wide it is,
/// never narrower than `least` nor wider than the block.
pub fn air_at(span: &Span, shares: (f64, f64), least: f32) -> (f32, f32) {
    let wide = (span.wide * (shares.1 - shares.0) as f32).max(least.min(span.wide));
    let from = span.from + span.wide * shares.0 as f32;
    (from.min(span.from + span.wide - wide).max(span.from), wide)
}

/// Where along a timeline a run's block is washed for its cutting that
/// meets no material: where each part begins and how wide it is, in
/// order, none over another. The longest stretch is never narrower than
/// can be seen, and parts less than half a pixel apart are one.
pub fn air_washes(span: &Span, air: &AirShares) -> Vec<(f32, f32)> {
    let longest = air.longest.map(|shares| air_at(span, shares, AIR_LEAST));
    let every = air.every.iter().map(|shares| air_at(span, *shares, 0.0));
    let mut parts: Vec<(f32, f32)> = every.chain(longest).collect();
    parts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut washes: Vec<(f32, f32)> = Vec::with_capacity(parts.len());
    for (at, wide) in parts {
        match washes.last_mut() {
            Some((from, was)) if at <= *from + *was + 0.5 => {
                *was = (at + wide - *from).max(*was);
            }
            _ => washes.push((at, wide)),
        }
    }
    washes
}

/// The colour a tool's runs have: one of the colours the texts are
/// written in, by which of the project's tools it is.
pub fn tool_colour(palette: &Palette, tool: usize) -> Color {
    let syntax = &palette.syntax;
    let colours = [
        syntax.kind,
        syntax.number,
        syntax.keyword,
        syntax.string,
        syntax.field,
        syntax.cut,
    ];
    colours[tool % colours.len()]
}

/// The blocks themselves, the bar, and the marks that count the minutes.
struct Track<'a> {
    program: &'a SetupProgram,
    /// What each run's block says when there is room: its tool's name.
    names: Vec<&'a str>,
    /// For each run, where its cutting that meets no material lies in
    /// its counted time, as far as checking has said.
    air: Vec<AirShares>,
    /// The run the bar is on, and the share of its counted time gone.
    bar: Option<(usize, f64)>,
    /// The run chosen, and the one the cursor was last said to be over.
    chosen: Option<usize>,
    over: Option<usize>,
    /// False while the program is not that of the text the file holds:
    /// then nothing of it is pressed.
    live: bool,
    palette: Palette,
}

/// What the track keeps between frames.
#[derive(Debug, Default)]
struct Held {
    /// How wide one letter is. Nothing until the first layout measures it.
    letter: Option<f32>,
    /// True while the bar is dragged.
    dragging: bool,
}

fn written<C>(content: C, wide: f32, align_x: text::Alignment) -> text::Text<C, Font> {
    text::Text {
        content,
        bounds: Size::new(wide, MARKS),
        size: Pixels(STATUS),
        line_height: text::LineHeight::Absolute(Pixels(MARKS)),
        font: Font::MONOSPACE,
        align_x,
        align_y: alignment::Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::None,
    }
}

fn quad(x: f32, y: f32, width: f32, height: f32, round: f32) -> Quad {
    Quad {
        bounds: Rectangle {
            x,
            y,
            width,
            height,
        },
        border: iced::border::rounded(round),
        ..Quad::default()
    }
}

fn faded(colour: Color, cover: f32) -> Color {
    Color {
        a: colour.a * cover,
        ..colour
    }
}

impl Track<'_> {
    /// The blocks' strip of the widget.
    fn blocks(bounds: Rectangle) -> Rectangle {
        Rectangle {
            height: BLOCKS,
            ..bounds
        }
    }

    /// Where the timeline itself lies in the widget: a little in from
    /// its ends, so that the bar's knob is whole at either.
    fn within(bounds: Rectangle) -> Rectangle {
        Rectangle {
            x: bounds.x + KNOB,
            width: (bounds.width - 2.0 * KNOB).max(0.0),
            ..bounds
        }
    }
}

impl<Theme, Renderer> Widget<Message, Theme, Renderer> for Track<'_>
where
    Renderer: text::Renderer<Font = Font>,
{
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(BLOCKS + MARKS))
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Held>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Held::default())
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let held = tree.state.downcast_mut::<Held>();
        held.letter.get_or_insert_with(|| {
            let one = written("0", f32::INFINITY, text::Alignment::Left);
            Renderer::Paragraph::with_text(one).min_width()
        });
        layout::Node::new(Size::new(limits.max().width, BLOCKS + MARKS))
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = Self::within(layout.bounds());
        let palette = &self.palette;
        let Some(letter) = tree.state.downcast_ref::<Held>().letter else {
            return;
        };
        let spans = spans(self.program, bounds.width);
        let (left, top) = (bounds.x, bounds.y);
        renderer.fill_quad(
            quad(left, top, bounds.width, BLOCKS, SMALL as f32),
            palette.row,
        );
        let bar = self.bar.and_then(|(run, share)| bar_at(&spans, run, share));
        let cover = if self.live { 1.0 } else { 0.5 };
        for span in &spans {
            // A tool change stands lower than the runs, and one of no
            // stated time is hollow.
            if let Some((from, across, timed)) = span.change {
                let (y, high) = (top + BLOCKS / 3.0, BLOCKS / 3.0);
                if timed {
                    if across >= 1.0 {
                        renderer.fill_quad(
                            quad(left + from, y, across, high, 0.0),
                            faded(palette.quiet, 0.55 * cover),
                        );
                    }
                } else {
                    let mut hollow = quad(left + from + 1.0, y, across - 2.0, high, 0.0);
                    hollow.border = hollow.border.color(faded(palette.quiet, cover)).width(1);
                    renderer.fill_quad(hollow, Color::TRANSPARENT);
                }
            }
            if span.wide <= 0.0 {
                continue;
            }
            // A block wide enough stands a little apart from its
            // neighbours.
            let gap = if span.wide > 3.0 { 0.5 } else { 0.0 };
            let (from, to) = (left + span.from + gap, left + span.from + span.wide - gap);
            let colour = tool_colour(palette, span.tool);
            let passed = bar.map_or(from, |bar| (left + bar).clamp(from, to));
            // Its lead and its tail, which are no step of it, stand as
            // low as a tool change does.
            let first = (left + span.from + span.lead).clamp(from, to);
            let last = (left + span.from + span.wide - span.tail).clamp(first, to);
            let low = (top + BLOCKS / 3.0, BLOCKS / 3.0);
            let parts = [
                (from, first, low),
                (first, last, (top, BLOCKS)),
                (last, to, low),
            ];
            for (begins, ends, colour) in [
                (from, passed, faded(colour, DONE * cover)),
                (passed, to, faded(colour, TO_COME * cover)),
            ] {
                for (part_from, part_to, (y, high)) in parts {
                    let (begins, ends) = (begins.max(part_from), ends.min(part_to));
                    if ends > begins {
                        renderer.fill_quad(quad(begins, y, ends - begins, high, 0.0), colour);
                    }
                }
            }
            // Every stretch of its cutting that meets no material is
            // washed out, between a line along the block's top and one
            // along its foot.
            let air = self.air.get(span.run - self.program.held.start);
            let wash = Color {
                a: AIR * cover,
                ..palette.pane
            };
            for (at, wide) in air.map(|air| air_washes(span, air)).unwrap_or_default() {
                renderer.fill_quad(
                    quad(
                        left + at,
                        top + AIR_EDGE,
                        wide,
                        BLOCKS - 2.0 * AIR_EDGE,
                        0.0,
                    ),
                    wash,
                );
            }
            if self.over == Some(span.run) && self.live {
                renderer.fill_quad(quad(from, top, to - from, BLOCKS, 0.0), palette.hovered);
            }
            if self.chosen == Some(span.run) {
                let mut round = quad(from, top, to - from, BLOCKS, 0.0);
                round.border = round.border.color(palette.accent).width(1);
                renderer.fill_quad(round, Color::TRANSPARENT);
                renderer.fill_quad(
                    quad(from, top + BLOCKS - 3.0, to - from, 3.0, 0.0),
                    palette.accent,
                );
            }
            // Its tool's name, where there is room for it.
            let name = self.names.get(span.run - self.program.held.start);
            let (from, to) = (first, last);
            if let Some(name) =
                name.filter(|name| name.chars().count() as f32 * letter + 10.0 <= to - from)
            {
                let done = passed - from > (to - from) / 2.0;
                let colour = if done {
                    Color {
                        a: 1.0,
                        ..palette.pane
                    }
                } else {
                    palette.text
                };
                let clip = Rectangle {
                    x: from,
                    y: top,
                    width: to - from,
                    height: BLOCKS,
                };
                renderer.fill_text(
                    written(name.to_string(), to - from, text::Alignment::Left),
                    Point::new(from + 5.0, top + (BLOCKS - MARKS) / 2.0 - 1.0),
                    faded(colour, cover),
                    clip,
                );
            }
        }
        // The marks that count the minutes, as far apart as leaves each
        // its room.
        let known = self.program.time().known();
        let scale = spans
            .iter()
            .find(|span| span.took > 0.0 && span.wide > 0.0)
            .map(|span| f64::from(span.wide) / span.took);
        if let Some(scale) = scale {
            let every = EVERY
                .iter()
                .copied()
                .find(|every| every * scale >= f64::from(APART))
                .unwrap_or(EVERY[EVERY.len() - 1]);
            let mut minute = 0.0;
            let mut spans = spans.iter().peekable();
            while minute <= known {
                // The run the minute falls in, or the tool change before
                // the next.
                while spans
                    .peek()
                    .is_some_and(|span| span.began + span.took < minute)
                {
                    spans.next();
                }
                let Some(span) = spans.peek() else {
                    break;
                };
                let x = if minute >= span.began {
                    span.from + ((minute - span.began) * scale) as f32
                } else {
                    span.from - ((span.began - minute) * scale) as f32
                };
                renderer.fill_quad(
                    quad(left + x, top + BLOCKS, 1.0, 3.0, 0.0),
                    faded(palette.quiet, cover),
                );
                let label = clock(minute);
                let label = label.split('.').next().unwrap_or_default().to_string();
                if x + label.len() as f32 * letter + 4.0 <= bounds.width {
                    renderer.fill_text(
                        written(label, APART, text::Alignment::Left),
                        Point::new(left + x + 3.0, top + BLOCKS + 1.0),
                        faded(palette.quiet, cover),
                        bounds,
                    );
                }
                minute += every;
            }
        }
        if let Some(bar) = bar {
            let x = left + bar;
            renderer.fill_quad(
                quad(x - 1.0, top - 2.0, 2.0, BLOCKS + 4.0, 1.0),
                palette.text,
            );
            let mut knob = quad(x - KNOB, top - KNOB - 1.0, 2.0 * KNOB, 2.0 * KNOB, KNOB);
            knob.border = knob.border.color(palette.edge).width(1);
            renderer.fill_quad(knob, palette.accent);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let held = tree.state.downcast_mut::<Held>();
        let bounds = Self::within(layout.bounds());
        let Event::Mouse(event) = event else {
            return;
        };
        let to = |x: f32| {
            let spans = spans(self.program, bounds.width);
            under(&spans, x - bounds.x)
                .map(|(run, share)| Message::Timeline(Act::To { run, share }))
        };
        let on = cursor.position_over(Self::blocks(bounds));
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) if self.live => {
                if shell.is_event_captured() {
                    return;
                }
                if let Some(message) = on.and_then(|at| to(at.x)) {
                    held.dragging = true;
                    shell.publish(message);
                    shell.capture_event();
                }
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => {
                if std::mem::take(&mut held.dragging) {
                    shell.publish(Message::Timeline(Act::Released));
                }
            }
            mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft => {
                if held.dragging {
                    if let Some(message) = cursor.position().and_then(|at| to(at.x)) {
                        shell.publish(message);
                    }
                    return;
                }
                let spans = spans(self.program, bounds.width);
                let over = on.and_then(|at| over(&spans, at.x - bounds.x));
                if over != self.over {
                    shell.publish(Message::Timeline(Act::Over(over)));
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let held = tree.state.downcast_ref::<Held>();
        let on = cursor.is_over(Self::blocks(Self::within(layout.bounds())));
        match (held.dragging, on && self.live) {
            (true, _) => mouse::Interaction::Grabbing,
            (false, true) => mouse::Interaction::Pointer,
            (false, false) => mouse::Interaction::None,
        }
    }
}

impl Window {
    /// True when the timeline is open on a project.
    pub(crate) fn timeline_open(&self) -> bool {
        !self.timeline_closed && self.part().is_some()
    }

    /// The run the bar is on: the one whose stage is shown, with the
    /// share of its counted time gone at the playhead.
    fn timeline_bar(&self) -> Option<(usize, f64)> {
        let head = self.head.as_ref()?;
        Some((self.stage_run()?, head.of.share(head.at)))
    }

    /// What a run is called on the timeline: which it is of the project's
    /// runs, from one, what its stage is called, and its tool's name.
    fn run_named(&self, run: usize) -> Option<String> {
        let part = self.part()?;
        let label = &part.stages.get(run + 1)?.label;
        let tool = &part
            .project
            .tools
            .get(part.project.runs.get(run)?.tool)?
            .name;
        Some(format!("{}. {label} \u{b7} {tool}", run + 1))
    }

    /// The timeline: the program of the setup the program pane shows.
    /// Nothing while it is closed, or on no project. It is as high
    /// whatever it shows, so that nothing moves when a program comes.
    pub(crate) fn timeline(&self) -> Option<Element<'_, Message>> {
        if !self.timeline_open() {
            return None;
        }
        let part = self.part()?;
        let palette = self.palette;
        let quiet = |words: String| {
            said(words)
                .size(STATUS)
                .font(Font::MONOSPACE)
                .color(palette.quiet)
                .wrapping(Wrapping::None)
        };
        let word = said(WORD.to_uppercase())
            .size(TAB)
            .font(STRONG)
            .wrapping(Wrapping::None);
        let mut head = row![word].spacing(10).align_y(Center);
        let shown = part.program.as_ref().map(|_| self.shown_program());
        let body: Element<'_, Message> = match shown {
            Ok(Some(program)) => {
                let several = part.program.as_ref().is_ok_and(|p| p.setups.len() > 1);
                if several {
                    head = head.push(quiet(program.name.clone()));
                }
                // It says the run the cursor is over, or else the one
                // chosen.
                let live = self.unplanned.is_none() && self.stale(crate::Kind::Program).is_none();
                let chosen = self.entry().and_then(outline::Entry::run);
                let chosen = chosen.or_else(|| self.stage_run());
                let chosen = chosen.filter(|run| program.held.contains(run));
                let over = self.timeline_over.filter(|run| program.held.contains(run));
                // How much of its cutting is in air is said with a
                // run's time once it is measured.
                let air = self.checked().and_then(|checked| checked.air.as_ref());
                let told = over.or(chosen).and_then(|run| {
                    let time = program.time_of(run)?;
                    let said = format!("{} \u{b7} {}", self.run_named(run)?, time);
                    Some(match air.and_then(|air| air.get(run)) {
                        Some(air) => format!("{said}, {}", air_said(&air.air)),
                        None => said,
                    })
                });
                let stretch = |run: usize| {
                    let air = air.and_then(|air| air.get(run));
                    let played = part.stages.get(run + 1).and_then(|s| s.played.as_ref());
                    let shares = air.zip(played).map(|(air, played)| every_air(played, air));
                    shares.unwrap_or_default()
                };
                head = head.push(
                    container(quiet(told.unwrap_or_default()))
                        .width(Fill)
                        .clip(true),
                );
                let time = program.time();
                let whole = said(whole_said(&time))
                    .size(STATUS)
                    .font(Font::MONOSPACE)
                    .wrapping(Wrapping::None);
                let total = row![whole, quiet(parts_said(&time))]
                    .spacing(10)
                    .align_y(Center);
                // Under the cursor it says what of the program is not
                // timed.
                head = head.push(
                    tooltip(
                        total,
                        container(
                            said(untimed_said(&time))
                                .size(STATUS)
                                .wrapping(Wrapping::None),
                        )
                        .padding([3, 8])
                        .style(move |_| palette.tooltip()),
                        tooltip::Position::Top,
                    )
                    .gap(4),
                );
                let names = program.tools.iter().map(|tool| {
                    let tool = part.project.tools.get(*tool);
                    tool.map_or("", |tool| tool.name.as_str())
                });
                Element::new(Track {
                    program,
                    names: names.collect(),
                    air: program.held.clone().map(stretch).collect(),
                    bar: self
                        .timeline_bar()
                        .filter(|(run, _)| program.held.contains(run)),
                    chosen,
                    over,
                    live,
                    palette,
                })
            }
            // Why there is no program is said as the program pane says
            // it.
            Ok(None) => space::horizontal().into(),
            Err(NoProgram::Unplanned) if self.planning.is_some() => space::horizontal().into(),
            Err(NoProgram::Written(_)) if part.runs == 0 => {
                said("no program yet: the project has no runs")
                    .size(STATUS)
                    .color(palette.quiet)
                    .wrapping(Wrapping::None)
                    .into()
            }
            Err(why) => {
                let colour = if why.quiet() {
                    palette.quiet
                } else {
                    palette.fault
                };
                said(why.to_string())
                    .size(STATUS)
                    .color(colour)
                    .wrapping(Wrapping::None)
                    .into()
            }
        };
        let strip = iced::widget::column![head.height(16), body].spacing(8);
        Some(
            container(strip)
                .padding([6, 10])
                .width(Fill)
                .height(HIGH)
                .clip(true)
                .style(move |_| palette.status())
                .into(),
        )
    }

    /// Opens or closes the timeline, moves its bar, or takes in what the
    /// cursor is over.
    pub(crate) fn timeline_act(&mut self, act: Act) {
        match act {
            Act::Toggle => {
                self.timeline_closed = !self.timeline_closed;
                self.timeline_over = None;
                self.changed = true;
            }
            Act::Over(run) => self.timeline_over = run,
            Act::Released => self.want(),
            Act::To { run, share } => {
                // The program shown is not that of a text that could not
                // be planned.
                if self.unplanned.is_some() {
                    return;
                }
                let statement = self
                    .part()
                    .and_then(|part| outline::nth(&part.outline, Line::Run, run));
                let Some(statement) = statement else {
                    return;
                };
                let same = self.stage_run() == Some(run);
                if self.chosen != Some(statement) || !same {
                    self.choose(statement);
                }
                if let Some(head) = &mut self.head {
                    head.playing = false;
                    head.at = head.of.at_share(share);
                }
                // The stock of a run the bar only passes over is not
                // asked for: it is when the bar is let go of.
                if same {
                    self.want();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lines::Numbered;

    fn time(change: ToolChange, cutting: f64, rapid: Option<f64>) -> PathTime {
        PathTime {
            tool_change: change,
            cutting,
            repositioning: rapid,
            untimed: 2,
        }
    }

    fn program(times: Vec<PathTime>) -> SetupProgram {
        SetupProgram {
            setup: 0,
            name: "Top".to_string(),
            held: 3..3 + times.len(),
            text: Numbered::default(),
            runs: Vec::new(),
            warnings: Vec::new(),
            step_times: Vec::new(),
            joints: Vec::new(),
            turned_room: Vec::new(),
            tools: (0..times.len()).collect(),
            versions: true,
            times,
        }
    }

    #[test]
    fn every_stretch_in_air_is_washed_in_its_runs_block_and_none_twice() {
        use bedev_verify::Travel;
        // Down in 2 seconds, along in 6 and in 3, of the 11 the core
        // counts.
        let played = crate::play::tests::run();
        let stretch = |first: usize, last: usize| AirStretch {
            first,
            last,
            travel: Travel::default(),
        };
        let air = |stretches: Vec<AirStretch>, longest: usize| AirStretches {
            air: Air {
                cuts: Travel::default(),
                air: Travel::default(),
                longest: stretches.get(longest).copied(),
            },
            stretches,
        };
        // Two stretches apart are two parts of the block, the longest
        // among them.
        let apart = every_air(&played, &air(vec![stretch(1, 1), stretch(3, 3)], 1));
        assert_eq!(apart.every.len(), 2);
        assert_eq!(apart.longest, Some(apart.every[1]));
        let program = program(vec![time(ToolChange::Kept, 1.0, None); 2]);
        let spans = spans(&program, 220.0);
        let washes = air_washes(&spans[1], &apart);
        assert_eq!(washes.len(), 2);
        // No part lies over another, and all lie in the block.
        let (from, to) = (spans[1].from, spans[1].from + spans[1].wide);
        assert!(washes[0].0 >= from && washes[1].0 + washes[1].1 <= to + 1e-3);
        assert!(washes[0].0 + washes[0].1 <= washes[1].0);
        // A step that ends one stretch and begins the next is washed
        // once: the two are one part.
        let met = every_air(&played, &air(vec![stretch(1, 2), stretch(2, 3)], 0));
        assert_eq!(met.every, vec![(0.0, 1.0)]);
        assert_eq!(air_washes(&spans[1], &met), vec![(from, spans[1].wide)]);
        // One that takes none of the time has no part, and a run with
        // none measured is not washed.
        let none = every_air(&played, &air(vec![stretch(4, 4)], 0));
        assert_eq!(none, AirShares::default());
        assert!(air_washes(&spans[1], &none).is_empty());
    }

    #[test]
    fn the_longest_stretch_in_air_lies_in_its_runs_block_where_it_is_played() {
        use bedev_verify::Travel;
        // Down in 2 seconds, along in 6 and in 3: the cut that arrives
        // at the third step takes from 2 to 8 of the 11 the core counts.
        let played = crate::play::tests::run();
        let stretch = |first: usize, last: usize| AirStretch {
            first,
            last,
            travel: Travel::default(),
        };
        let (from, to) = air_shares(&played, &stretch(2, 2)).unwrap();
        assert!((from - 2.0 / 11.0).abs() < 1e-9 && (to - 8.0 / 11.0).abs() < 1e-9);
        let (from, to) = air_shares(&played, &stretch(1, 3)).unwrap();
        assert!(from == 0.0 && (to - 1.0).abs() < 1e-9);
        // A stretch that takes none of the time has no part of the block.
        assert_eq!(air_shares(&played, &stretch(4, 4)), None);

        // It lies in the block by those shares, and one too short to see
        // is drawn as wide as can be seen, inside the block.
        let program = program(vec![time(ToolChange::Kept, 1.0, None); 2]);
        let spans = spans(&program, 220.0);
        assert_eq!(air_at(&spans[1], (0.25, 0.75), AIR_LEAST), (137.5, 55.0));
        assert_eq!(air_at(&spans[1], (0.5, 0.5001), AIR_LEAST).1, AIR_LEAST);
        let (at, wide) = air_at(&spans[1], (0.9999, 1.0), AIR_LEAST);
        assert_eq!((at + wide, wide), (220.0, AIR_LEAST));

        // What is said with a run's time is how long its cuts in air
        // take, under the sheet's word for it.
        let air = Air {
            cuts: Travel {
                length: 100.0,
                minutes: 2.0,
            },
            air: Travel {
                length: 25.0,
                minutes: 0.5,
            },
            longest: Some(stretch(2, 2)),
        };
        assert_eq!(air_said(&air), "in air 0:30.0");
    }

    #[test]
    fn a_block_is_as_wide_as_its_share_of_the_time_the_core_knows() {
        let timed = program(vec![
            time(ToolChange::Changed(Some(0.5)), 2.0, Some(0.5)),
            time(ToolChange::Kept, 1.0, Some(0.0)),
            time(ToolChange::Changed(Some(0.5)), 5.0, Some(0.5)),
        ]);
        let known = timed.time().known();
        assert_eq!(known, 10.0);
        let spans = spans(&timed, 1000.0);
        let wide: Vec<f32> = spans.iter().map(|span| span.wide).collect();
        assert_eq!(wide, [250.0, 100.0, 550.0]);
        // A tool change of a stated time is as wide as its time, and the
        // whole is as wide as the timeline.
        assert_eq!(spans[0].change, Some((0.0, 50.0, true)));
        assert_eq!(spans[1].change, None);
        assert_eq!(spans[2].change, Some((400.0, 50.0, true)));
        assert_eq!(spans[2].from + spans[2].wide, 1000.0);
        assert_eq!(spans[2].run, 5);
        // Each begins where the minutes before it end.
        let began: Vec<f64> = spans.iter().map(|span| span.began).collect();
        assert_eq!(began, [0.5, 3.0, 4.5]);
    }

    #[test]
    fn the_turns_a_runs_time_counts_are_the_lead_and_tail_of_its_block_and_no_step() {
        // Three seconds to turn the part before the run, 29 of steps,
        // and four to turn it after: 36 the core counts.
        let steps = play::tests::times(true);
        let took = time(ToolChange::Kept, steps.cutting(), steps.repositioning());
        let mut turned = program(vec![took, time(ToolChange::Kept, 0.6, Some(0.0))]);
        turned.step_times = vec![steps.clone()];
        let spans = spans(&turned, 720.0);
        let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
        assert!(near(spans[0].wide, 360.0), "{spans:?}");
        assert!(near(spans[0].lead, 30.0) && near(spans[0].tail, 40.0));
        // A run the core says no steps of has neither.
        assert_eq!((spans[1].lead, spans[1].tail), (0.0, 0.0));
        // The bar is at the first step where the lead ends, at the last
        // where the tail begins, and anywhere on either it is at that
        // step.
        let run = play::tests::run().path.steps.clone();
        let played = play::tests::timed(run, Some(&steps));
        let bar = |at: f64| bar_at(&spans, 3, played.share(at)).unwrap();
        assert!(near(bar(0.0), 30.0) && near(bar(5.0), 320.0));
        assert!(near(bar(1.0), 70.0) && near(bar(2.0), 200.0));
        for (x, at) in [(0.0, 0.0), (29.0, 0.0), (321.0, 5.0), (359.0, 5.0)] {
            let (run, share) = under(&spans, x).unwrap();
            assert_eq!((run, played.at_share(share)), (3, at), "{x}");
        }
        let (_, share) = under(&spans, 70.0).unwrap();
        assert!((played.at_share(share) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn what_the_core_does_not_time_is_given_no_width_of_its_own() {
        // No rapid rate and no tool change time: the blocks are as wide
        // as their cutting, and a tool change is a mark of one width
        // whatever the program takes.
        let cutting = program(vec![
            time(ToolChange::Changed(None), 1.0, None),
            time(ToolChange::Changed(None), 3.0, None),
        ]);
        for wide in [400.0, 1000.0] {
            let spans = spans(&cutting, wide);
            let room = wide - 2.0 * UNTIMED;
            assert_eq!(spans[0].change, Some((0.0, UNTIMED, false)));
            assert_eq!(spans[0].wide, room / 4.0);
            assert_eq!(spans[1].wide, room * 3.0 / 4.0);
            assert_eq!(spans[1].change.map(|c| c.1), Some(UNTIMED));
            assert!((spans[1].from + spans[1].wide - wide).abs() < 1e-3);
        }
        assert_eq!(whole_said(&cutting.time()), "4:00.0, cutting only");
        assert_eq!(
            cutting.times[0].to_string(),
            "1:00.0, cutting only, tool change not timed"
        );
        // A program none of which is timed has no blocks to press.
        let none = program(vec![time(ToolChange::Kept, 0.0, None)]);
        assert_eq!(spans(&none, 500.0)[0].wide, 0.0);
    }

    #[test]
    fn a_place_on_the_timeline_is_a_run_and_a_share_of_it() {
        let timed = program(vec![
            time(ToolChange::Changed(Some(1.0)), 4.0, Some(0.0)),
            time(ToolChange::Changed(Some(1.0)), 4.0, Some(0.0)),
        ]);
        let spans = spans(&timed, 1000.0);
        assert_eq!(under(&spans, 300.0), Some((3, 0.5)));
        // On a tool change it is the start of the run it is changed for,
        // and past an end it is that end.
        assert_eq!(under(&spans, 20.0), Some((3, 0.0)));
        assert_eq!(under(&spans, 550.0), Some((4, 0.0)));
        assert_eq!(under(&spans, -5.0), Some((3, 0.0)));
        assert_eq!(under(&spans, 2000.0), Some((4, 1.0)));
        assert_eq!(under(&[], 10.0), None);
        // The bar stands where the place it was put is.
        for x in [100.0, 300.0, 499.0, 600.0, 999.0] {
            let (run, share) = under(&spans, x).unwrap();
            assert!((bar_at(&spans, run, share).unwrap() - x).abs() < 1e-3);
        }
        // The cursor is over a run on its block and on its tool change.
        assert_eq!(over(&spans, 20.0), Some(3));
        assert_eq!(over(&spans, 550.0), Some(4));
        assert_eq!(over(&spans, 1000.0), None);
    }

    #[test]
    fn times_are_said_in_the_words_emit_says_them_in() {
        let timed = program(vec![
            time(ToolChange::Changed(Some(0.1)), 15.0, Some(0.07)),
            time(ToolChange::Kept, 0.5, Some(0.0)),
        ]);
        let whole = timed.time();
        assert_eq!(whole_said(&whole), "15:40.2");
        assert_eq!(
            parts_said(&whole),
            "cutting 15:30.0, rapid 0:04.2, 1 tool change 0:06.0"
        );
        assert_eq!(
            untimed_said(&whole),
            "4 moves from where the machine's own lines leave the tool not timed"
        );
        // The three pieces of a program's time are the core's sentence.
        assert_eq!(
            whole.to_string(),
            format!(
                "{}: {}; {}",
                whole_said(&whole),
                parts_said(&whole),
                untimed_said(&whole)
            )
        );
        let less = program(vec![time(ToolChange::Changed(None), 1.0, Some(0.5))]);
        assert_eq!(whole_said(&less.time()), "1:30.0, less tool changes");
        assert_eq!(
            parts_said(&less.time()),
            "cutting 1:00.0, rapid 0:30.0, 1 tool change not known"
        );
    }
}
