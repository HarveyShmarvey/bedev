//! The pane grid: which panes are shown and hidden, which is in front,
//! and what stands at the top of each.

use crate::hint::{hinted, Side};
use crate::words;
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, pane_grid, row, scrollable, space, stack, text};
use iced::{Center, Element, Fill};

use crate::kit::{dot, INSIDE, STATUS, STRONG, TAB};
use crate::panes::{self, Arrangement, Kind, Tabs};
use crate::{views, Message, Show, Window};

impl Window {
    /// Combined hidden flags: user-hidden panes plus auto-collapsed Properties.
    pub(crate) fn effective_hidden(&self) -> panes::Hidden {
        let mut eff = self.looking.hidden;
        if self.looking.properties_auto_hidden {
            eff.set(Kind::Properties, true);
        }
        eff
    }

    /// Rebuilds the visible `pane_grid` from `self.layout` and hidden state.
    pub(crate) fn rebuild_panes(&mut self) {
        let eff = self.effective_hidden();
        let visible = self
            .looking
            .layout
            .visible(eff)
            .unwrap_or_else(|| Arrangement::first(self.part().is_some()));
        self.looking.panes = visible.state();
        self.looking.pressed = None;
        self.looking.replaced = true;
    }

    /// Ensures `kind` is visible and brought to the front of its tab group.
    /// Returns true when anything changed.
    pub(crate) fn bring_front(&mut self, kind: Kind) -> bool {
        let was_auto = kind == Kind::Properties && self.looking.properties_auto_hidden;
        let was_hidden = self.looking.hidden.is(kind);
        if was_hidden || was_auto {
            self.looking
                .layout
                .sync_from(&self.looking.panes, self.effective_hidden());
            self.looking.hidden.set(kind, false);
            if kind == Kind::Properties {
                self.looking.properties_auto_hidden = false;
            }
            self.looking.layout.set_front(kind);
            self.rebuild_panes();
            self.looking.unrevealed = Kind::LIT.to_vec();
            return true;
        }
        if panes::front(&mut self.looking.panes, kind) {
            self.looking
                .layout
                .sync_from(&self.looking.panes, self.effective_hidden());
            self.looking.replaced = true;
            return true;
        }
        false
    }

    /// Three-state top-bar pane toggle:
    /// - hidden -> unhide and bring to front
    /// - behind a sibling tab -> bring to front
    /// - visible in front -> hide
    pub(crate) fn toggle_pane(&mut self, kind: Kind) {
        if kind == Kind::View {
            return;
        }
        if self.effective_hidden().is(kind) {
            self.bring_front(kind);
            self.looking.changed = true;
        } else if !panes::is_shown(&self.looking.panes, kind) {
            if self.bring_front(kind) {
                self.looking.changed = true;
            }
        } else {
            self.looking
                .layout
                .sync_from(&self.looking.panes, self.effective_hidden());
            self.looking.hidden.set(kind, true);
            if kind == Kind::Properties {
                self.looking.properties_auto_hidden = false;
            }
            self.rebuild_panes();
            self.looking.changed = true;
        }
    }

    /// True when the 3D view is the pane that was last pressed, or none
    /// has been yet.
    pub(crate) fn view_pressed(&self) -> bool {
        match self.looking.pressed {
            Some(pane) => self.looking.panes.get(pane).map(Tabs::shown) == Some(Kind::View),
            None => true,
        }
    }

    /// The tabs at a pane's top, one to each kind of pane merged into it.
    /// One is pressed to bring its pane to the front. Among several, the
    /// one in front has a line under it.
    pub(crate) fn tabs(&self, pane: pane_grid::Pane, tabs: &Tabs) -> Element<'_, Message> {
        let palette = self.looking.palette;
        let several = tabs.kinds.len() > 1;
        let mut strip = row![].spacing(2);
        for (at, kind) in tabs.kinds.iter().enumerate() {
            let front = *kind == tabs.shown();
            let word = text(kind.word().to_uppercase())
                .size(TAB)
                .font(STRONG)
                .wrapping(Wrapping::None);
            // The line lies along the bottom of the tab, as wide as its word.
            let line = container(
                container(space::horizontal().height(2))
                    .style(move |_| palette.under_tab(front && several)),
            )
            .padding([0, 8])
            .height(Fill)
            .align_y(iced::Bottom);
            strip = strip.push(stack![
                button(word)
                    .on_press(Message::Tab(pane, at))
                    .padding([6, 8])
                    .style(move |_, status| palette.tab(front, status)),
                line,
            ]);
        }
        // A pane too narrow for its tabs shows as many as it has room
        // for, and the rest are scrolled to.
        let unseen = scrollable::Scrollbar::new().width(0).scroller_width(0);
        scrollable(strip)
            .direction(scrollable::Direction::Horizontal(unseen))
            .into()
    }

    /// What stands at the right of a pane's top: for the 3D view the stage
    /// it shows, with its setup when there are several, and whether it shows
    /// the drawing; for the program the setup it is of when there are several,
    /// and what writes each setup's to a file; and for a pane with
    /// several tabs what splits the one in front out.
    pub(crate) fn controls(&self, pane: pane_grid::Pane, tabs: &Tabs) -> Element<'_, Message> {
        let palette = self.looking.palette;
        let mut controls = row![].spacing(8).align_y(Center);
        if let (Kind::View, Show::Part(part)) = (tabs.shown(), &self.project.show) {
            // The view says which stage it shows, since the statement
            // chosen in the outline need not be the one that set it.
            if let Some(stage) = part.stages.get(self.looking.stage) {
                let said = match &stage.setup {
                    Some(setup) => format!("{setup}: {}", stage.label),
                    None => stage.label.clone(),
                };
                controls = controls.push(
                    text(said)
                        .size(STATUS)
                        .color(palette.quiet)
                        .wrapping(Wrapping::None),
                );
            }
            let switch = |layer: views::Layer, shown: bool, says: &'static str| {
                let word = row![
                    dot(palette.accent, shown, palette),
                    text(layer.word()).size(STATUS).wrapping(Wrapping::None)
                ]
                .spacing(6)
                .align_y(Center);
                let switch = button(word)
                    .on_press(Message::View(views::Act::Layer(layer)))
                    .padding([2, 8])
                    .style(move |_, status| palette.switch(shown, status));
                hinted(switch, says, Side::Under, palette)
            };
            let layers = self.looking.layers;
            controls = controls.push(switch(
                views::Layer::Drawing,
                layers.drawing,
                words::hint::DRAWING,
            ));
            // What the part is coloured by: one of them at a time, side
            // by side. The stock is coloured only where runs are planned.
            let mut seen = row![].spacing(1).align_y(Center);
            for by in views::Seen::ALL {
                if by == views::Seen::Leftover && part.bare {
                    continue;
                }
                let on = layers.seen == by;
                let says = match by {
                    views::Seen::Plain => words::hint::PLAIN,
                    views::Seen::ToDo => words::hint::TODO,
                    views::Seen::Leftover => words::hint::LEFTOVER,
                };
                let one = button(text(by.word()).size(STATUS).wrapping(Wrapping::None))
                    .on_press(Message::View(views::Act::Seen(by)))
                    .padding([2, 8])
                    .style(move |_, status| palette.switch(on, status));
                seen = seen.push(hinted(one, says, Side::Under, palette));
            }
            controls = controls.push(seen);
            let fit = button(
                text(words::views::FIT)
                    .size(STATUS)
                    .wrapping(Wrapping::None),
            )
            .on_press(Message::View(views::Act::Fit))
            .padding([2, 8])
            .style(move |_, status| palette.small(true, status));
            controls = controls.push(hinted(fit, words::hint::FIT, Side::Under, palette));
            let open = self.looking.views_open;
            let views = button(
                text(words::grid::VIEWS)
                    .size(STATUS)
                    .wrapping(Wrapping::None),
            )
            .on_press(Message::View(views::Act::Panel(!open)))
            .padding([2, 8])
            .style(move |_, status| palette.switch(open, status));
            controls = controls.push(hinted(views, words::hint::VIEWS, Side::Under, palette));
        }
        if tabs.shown() == Kind::Properties && self.part().is_some() {
            let auto = self.looking.auto_properties;
            let switch = button(
                text(words::grid::AUTO)
                    .size(STATUS)
                    .wrapping(Wrapping::None),
            )
            .on_press(Message::ToggleAutoProperties)
            .padding([2, 8])
            .style(move |_, status| palette.switch(auto, status));
            controls = controls.push(hinted(switch, words::hint::AUTO, Side::Under, palette));
        }
        if tabs.shown() == Kind::Text && self.part().is_some() {
            let copy = button(
                text(words::grid::COPY)
                    .size(STATUS)
                    .wrapping(Wrapping::None),
            )
            .on_press(Message::Copy(Kind::Text))
            .padding([2, 8])
            .style(move |_, status| palette.small(true, status));
            controls = controls.push(hinted(copy, words::hint::COPY, Side::Under, palette));
        }
        if let (Kind::Program, Some(program)) = (tabs.shown(), self.part().map(|p| &p.program)) {
            // Of several setups' programs, it says whose it shows.
            let several = program.as_ref().is_ok_and(|p| p.setups.len() > 1);
            if let Some(shown) = self.shown_program().filter(|_| several) {
                controls = controls.push(
                    text(shown.name.clone())
                        .size(STATUS)
                        .color(palette.quiet)
                        .wrapping(Wrapping::None),
                );
            }
            let can_copy = self.shown_program().is_some();
            let copy = button(
                text(words::grid::COPY)
                    .size(STATUS)
                    .wrapping(Wrapping::None),
            )
            .on_press_maybe(can_copy.then_some(Message::Copy(Kind::Program)))
            .padding([2, 8])
            .style(move |_, status| palette.small(can_copy, status));
            controls = controls.push(hinted(copy, words::hint::COPY, Side::Under, palette));
            // A program that is not the one of the text the file holds is
            // not written.
            let can = program.is_ok() && self.stale(Kind::Program).is_none();
            let can = can && self.project.filing.is_none();
            let save = button(
                text(words::grid::SAVE)
                    .size(STATUS)
                    .wrapping(Wrapping::None),
            )
            .on_press_maybe(can.then_some(Message::SaveProgram))
            .padding([2, 8])
            .style(move |_, status| palette.small(can, status));
            controls = controls.push(hinted(save, words::hint::SAVE, Side::Under, palette));
        }
        if let (Kind::Sheet, Some(program)) = (tabs.shown(), self.part().map(|p| &p.program)) {
            // Of several setups' sheets, it says whose it shows.
            let several = program.as_ref().is_ok_and(|p| p.setups.len() > 1);
            if let Some(shown) = self.shown_sheet().filter(|_| several) {
                controls = controls.push(
                    text(shown.name.clone())
                        .size(STATUS)
                        .color(palette.quiet)
                        .wrapping(Wrapping::None),
                );
            }
            let can_copy = self.shown_sheet().is_some();
            let copy = button(
                text(words::grid::COPY)
                    .size(STATUS)
                    .wrapping(Wrapping::None),
            )
            .on_press_maybe(can_copy.then_some(Message::Copy(Kind::Sheet)))
            .padding([2, 8])
            .style(move |_, status| palette.small(can_copy, status));
            controls = controls.push(hinted(copy, words::hint::COPY, Side::Under, palette));
            // A sheet that is not of the text the file holds is not
            // written.
            let can = self.sheets_to_write().is_some() && self.project.filing.is_none();
            let save = button(
                text(words::grid::SAVE)
                    .size(STATUS)
                    .wrapping(Wrapping::None),
            )
            .on_press_maybe(can.then_some(Message::SaveSheet))
            .padding([2, 8])
            .style(move |_, status| palette.small(can, status));
            controls = controls.push(hinted(save, words::hint::SAVE_SHEET, Side::Under, palette));
        }
        if tabs.kinds.len() > 1 {
            let split = button(
                text(words::grid::SPLIT_OUT)
                    .size(STATUS)
                    .wrapping(Wrapping::None),
            )
            .on_press(Message::SplitOut(pane))
            .padding([2, 8])
            .style(move |_, status| palette.small(true, status));
            controls = controls.push(hinted(split, words::hint::SPLIT, Side::Under, palette));
        }
        controls.into()
    }

    /// One pane of the grid: its tabs at the top, which it is dragged by
    /// the rest of, and under them the contents of the kind in front.
    pub(crate) fn pane(
        &self,
        pane: pane_grid::Pane,
        tabs: &Tabs,
    ) -> pane_grid::Content<'_, Message> {
        let palette = self.looking.palette;
        let kind = tabs.shown();
        let active = match self.looking.pressed {
            Some(pressed) => pressed == pane,
            None => kind == Kind::View,
        };
        let body = match kind {
            Kind::Outline => self.outline(),
            Kind::Properties => self.properties(),
            Kind::Text => self.text(),
            Kind::Program => self.program(),
            Kind::Look => self.look(),
            Kind::Report => self.report(),
            Kind::Sheet => self.sheet(),
            Kind::View => self.view_3d(),
        };
        // What is not what the file holds says so: over the 3D view, and
        // under what any other pane shows, which would lose its place if
        // it were moved down the pane. A pane is built alike with
        // the note and without it, so that what it shows keeps its place
        // when a fault comes and goes.
        let note = |around: [u16; 2]| -> Element<'_, Message> {
            let stale = self.stale(kind);
            // That the runs are being planned is no fault.
            let colour = match self.project.planning {
                Some(_) => palette.quiet,
                None => palette.fault,
            };
            let shown = stale.is_some();
            let said = text(stale.unwrap_or_default())
                .size(STATUS)
                .color(colour)
                .wrapping(Wrapping::WordOrGlyph);
            // With nothing to say it is there and takes no room.
            if shown {
                container(said).padding(around)
            } else {
                container(said).height(0).clip(true)
            }
            .into()
        };
        let body: Element<'_, Message> = if kind == Kind::View {
            stack![body, note([6, 10])].into()
        } else {
            column![body, note([2, 0])].into()
        };
        // A pane too narrow for both keeps its tabs and not what stands
        // at their right.
        let bar = pane_grid::TitleBar::new(self.tabs(pane, tabs))
            .controls(pane_grid::Controls::dynamic(
                self.controls(pane, tabs),
                space::horizontal().width(0),
            ))
            .always_show_controls()
            .padding([3, 6]);
        if kind == Kind::View {
            // In solid backdrop mode the 3D view sits in its own bordered
            // frame like any other pane; in glass mode only its title bar
            // stands over the desktop blur.
            if self.looking.look.backdrop == crate::look::Backdrop::Solid {
                pane_grid::Content::new(body)
                    .title_bar(bar)
                    .style(move |_| container::Style {
                        background: Some(palette.behind.into()),
                        border: iced::border::rounded(crate::palette::ROUND)
                            .color(if active {
                                iced::Color {
                                    a: 0.45,
                                    ..palette.accent
                                }
                            } else {
                                palette.edge
                            })
                            .width(1),
                        ..container::Style::default()
                    })
            } else {
                pane_grid::Content::new(body).title_bar(bar.style(move |_| palette.pane(active)))
            }
        } else {
            pane_grid::Content::new(container(body).padding(iced::Padding {
                top: 4.0,
                right: INSIDE,
                bottom: INSIDE,
                left: INSIDE,
            }))
            .title_bar(bar)
            .style(move |_| palette.pane(active))
        }
    }

    /// Puts down a pane that was picked up.
    pub(crate) fn dropped(&mut self, pane: pane_grid::Pane, target: pane_grid::Target) {
        match target {
            // A pane put down on the middle of another is merged
            // into it, and on its edge stands beside it.
            pane_grid::Target::Pane(onto, pane_grid::Region::Center) => {
                panes::merge(&mut self.looking.panes, pane, onto);
            }
            _ => self.looking.panes.drop(pane, target),
        }
        self.looking
            .layout
            .sync_from(&self.looking.panes, self.effective_hidden());
        self.looking.replaced = true;
        self.looking.changed = true;
    }
}
