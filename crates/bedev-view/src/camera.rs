//! The 3D view pane, and how the window moves the eye that looks into it:
//! presets, the normal, saved views, glides, hover and the viewport toast.

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, opaque, row, shader, stack, text};
use iced::{Center, Element, Fill, Padding};

use crate::kit::STATUS;
use crate::words;
use crate::{import, outline, palette, part, viewport, views, Message, Show, Window};

impl Window {
    /// The camera aim we are at, or heading toward if a transition is running.
    pub(crate) fn target_aim(&self) -> views::Aim {
        self.looking
            .glide
            .map_or(self.looking.aim, |glide| glide.to)
    }

    /// Starts a smooth ease-out transition to `to` over `duration` seconds.
    pub(crate) fn glide_to(&mut self, to: views::Aim, duration: f32) {
        self.looking.hovered = None;
        if self.looking.aim == to {
            self.looking.glide = None;
            return;
        }
        self.looking.glide = Some(views::Glide::to(self.looking.aim, to, duration));
    }

    /// Flashes a brief informational toast over the 3D viewport.
    pub(crate) fn show_toast(&mut self, text: impl Into<String>) {
        self.looking.toast = Some(Toast::new(text));
    }

    /// Advances any active camera transition by `dt` seconds.
    pub(crate) fn glided(&mut self, dt: f32) {
        if let Some(toast) = &mut self.looking.toast {
            if toast.step(dt) {
                self.looking.toast = None;
            }
        }
        let Some(mut glide) = self.looking.glide else {
            return;
        };
        let (aim, done) = glide.step(dt);
        self.looking.aim = aim;
        self.looking.aim_epoch = self.looking.aim_epoch.wrapping_add(1);
        self.looking.glide = (!done).then_some(glide);
    }

    /// A frame has come `dt` seconds after the one before: while a run
    /// plays, the eye follows its tool, so that the tool does not leave
    /// the picture. An eye that is being moved, by hand or to a view, is
    /// left to that, and for a moment after a hand let it go. So is one
    /// that went to see a place that is marked.
    pub(crate) fn followed(&mut self, dt: f32) {
        self.looking.eye_held = (self.looking.eye_held - dt.max(0.0)).max(0.0);
        if self.looking.eye_held > 0.0 || self.looking.glide.is_some() || self.seeing() {
            return;
        }
        let Some(tip) = self.playing_tip() else {
            return;
        };
        let to = self.looking.aim.following(tip, dt);
        if to != self.looking.aim {
            self.looking.aim = to;
            self.looking.aim_epoch = self.looking.aim_epoch.wrapping_add(1);
            self.looking.hovered = None;
        }
    }

    /// Where the tip of the tool of the run that is playing is from the
    /// part's centre, in the frame the shown stage holds the part in, as
    /// a share of the part's reach. Nothing while no run plays.
    fn playing_tip(&self) -> Option<[f32; 3]> {
        let head = self.looking.head.as_ref().filter(|head| head.playing)?;
        self.off_centre(head.of.pose(head.at)?.tip)
    }

    /// The tool/surface normal for the chosen statement (or the active
    /// playhead), transformed into the currently shown stage's held frame.
    pub(crate) fn normal_direction(&self) -> Option<[f32; 3]> {
        let part = self.part()?;
        let stage = part.stages.get(self.looking.stage);
        let part_dir = self
            .chosen_drawn()
            .and_then(|chosen| {
                let entry = part.outline.get(chosen)?;
                if entry.stage == Some(self.looking.stage) {
                    if let Some(pose) = self.looking.head.as_ref().and_then(|h| h.of.pose(h.at)) {
                        return Some([pose.axis.x as f32, pose.axis.y as f32, pose.axis.z as f32]);
                    }
                }
                part.normals.get(chosen).copied().flatten()
            })
            .or_else(|| {
                self.looking
                    .head
                    .as_ref()
                    .and_then(|h| h.of.pose(h.at))
                    .map(|p| [p.axis.x as f32, p.axis.y as f32, p.axis.z as f32])
            })?;
        let held = stage.map_or(part::PLACED, |s| s.held);
        Some(std::array::from_fn(|row| {
            (0..3).map(|k| held[k][row] * part_dir[k]).sum()
        }))
    }

    /// What the hover tooltip says for a hovered drawing item.
    pub(crate) fn hover_label(&self, hover: views::Hover) -> Option<String> {
        let part = self.part()?;
        let item = part.drawing.items.get(hover.item)?;
        let entry = part.outline.get(item.statement)?;
        let kind = outline::word(entry.placed.line);
        let named = match entry.label.as_deref().filter(|s| !s.is_empty()) {
            Some(label) => format!("{kind} {label}"),
            None => kind.to_string(),
        };
        // While the part is its to-do list, what is not cut, or has
        // something standing on it, says why under its name.
        let why = self.todo().and_then(|todo| todo.why(item.statement));
        Some(match why {
            Some(why) => format!("{named}\n{why}"),
            None => named,
        })
    }

    /// The 3D view pane.
    pub(crate) fn view_3d(&self) -> Element<'_, Message> {
        let samples = self.looking.look.aa.samples();
        // A STEP file being imported is shown in the place of the project.
        if let Some(scene) = self
            .project
            .importing
            .as_ref()
            .and_then(|importing| import::scene(importing, self.looking.palette, samples))
        {
            return scene;
        }
        match &self.project.show {
            Show::Solids(shapes) => {
                let turning = shader(viewport::Turning {
                    shapes: shapes.clone(),
                    seconds: self
                        .frame
                        .last
                        .duration_since(self.frame.opened)
                        .as_secs_f32(),
                    colours: self.looking.palette.solids.map(palette::floats),
                    samples,
                })
                .width(Fill)
                .height(Fill);
                // With no project the window says how to come by one.
                iced::widget::stack![turning, self.invite()].into()
            }
            Show::Part(part) => {
                let view = shader(part::Showing {
                    part,
                    shapes: self.project.shapes.as_ref().unwrap_or(&part.shapes),
                    leftover: self.project.tinted.as_deref().map(|tinted| {
                        let shown = self.coloured().map(|coloured| &**coloured);
                        (
                            tinted,
                            shown.is_some_and(|shown| std::ptr::eq(shown, tinted)),
                        )
                    }),
                    todo: self.todo().map(|todo| &**todo),
                    faced: self.project.painted.as_deref().filter(|painted| {
                        let shown = self.by_surface().map(|faced| &**faced);
                        shown.is_some_and(|shown| std::ptr::eq(shown, *painted))
                    }),
                    misfit: self.project.stood.as_ref(),
                    stage: self.looking.stage,
                    head: self.looking.head.as_ref(),
                    ladder: self.ladder(),
                    chosen: self.chosen_drawn(),
                    also: self.also_drawn(),
                    aim: self.looking.aim,
                    aim_epoch: self.looking.aim_epoch,
                    layers: self.shown_layers(),
                    geometry: !self.looking.collapsed.is(outline::Group::Geometry),
                    marked: self.looking.marked,
                    palette: self.looking.palette,
                    samples,
                    choose: Message::Pick,
                    choose_also: Message::Also,
                    view: Message::View,
                })
                .width(Fill)
                .height(Fill);
                let tip = self.looking.hovered.and_then(|hover| {
                    let label = self.hover_label(hover)?;
                    Some(views::tooltip(label, hover, self.looking.palette))
                });
                let card = self.looking.views_open.then(|| {
                    views::overlay(
                        self.shown_layers(),
                        &self.looking.saved_views,
                        &self.looking.view_draft,
                        self.looking.nudge,
                        self.looking.nudge_draft.as_deref(),
                        self.normal_direction().is_some(),
                        self.looking.palette,
                    )
                });
                let actions = self.actions();
                let has_actions = actions.is_some();
                let banner = self.mode.retarget().map(|retarget| {
                    let palette = self.looking.palette;
                    let kinds: Vec<&str> = retarget.names.kinds();
                    let kinds: Vec<&str> = kinds.into_iter().map(words::shop::kind).collect();
                    let kinds = kinds.join(" / ");
                    let bar = row![
                        text(words::camera::click_a_surface_to_retarget(
                            &kinds,
                            &words::shop::field(retarget.field)
                        ))
                        .size(STATUS)
                        .wrapping(Wrapping::None),
                        button(
                            text(words::camera::CANCEL)
                                .size(STATUS)
                                .wrapping(Wrapping::None)
                        )
                        .on_press(Message::Retarget(None))
                        .padding([1, 7])
                        .style(move |_, status| palette.small(true, status)),
                    ]
                    .spacing(8)
                    .align_y(Center);
                    opaque(
                        container(bar)
                            .padding([5, 10])
                            .style(move |_| palette.overlay()),
                    )
                });
                // What is said over the view stands at its top, over the
                // picture and nothing that is pressed, and takes no room:
                // nothing in the window moves when it comes or goes.
                let landed = self.landed_view();
                let facing = self.facing_banner();
                let said = banner.is_some() || landed.is_some() || facing.is_some();
                let notices = said.then(|| {
                    let notices = column![].push(banner).push(facing).push(landed);
                    container(notices.spacing(6).align_x(Center))
                        .padding(10)
                        .width(Fill)
                        .align_x(Center)
                });
                let toast = self.looking.toast.as_ref().map(|toast| {
                    let palette = self.looking.palette;
                    let alpha = toast.alpha();
                    container(
                        container(text(&toast.text).size(STATUS).wrapping(Wrapping::None))
                            .padding([4, 10])
                            .style(move |_| palette.toast(alpha)),
                    )
                    .padding(Padding {
                        top: 12.0,
                        right: 12.0,
                        bottom: if has_actions { 48.0 } else { 12.0 },
                        left: 12.0,
                    })
                    .width(Fill)
                    .height(Fill)
                    .align_x(Center)
                    .align_y(iced::Bottom)
                });
                let triad = container(crate::triad::view(self.looking.aim, self.looking.palette))
                    .padding(10)
                    .width(Fill)
                    .height(Fill)
                    .align_x(iced::Right)
                    .align_y(iced::Bottom);
                let mut scene = stack![view, triad];
                if let Some(actions) = actions {
                    scene = scene.push(actions);
                }
                if let Some(notices) = notices {
                    scene = scene.push(notices);
                }
                if let Some(toast) = toast {
                    scene = scene.push(toast);
                }
                if let Some(tip) = tip {
                    scene = scene.push(tip);
                }
                if let Some(legend) = self.legend() {
                    scene = scene.push(legend);
                }
                if let Some(card) = self.todo_card() {
                    scene = scene.push(card);
                }
                if let Some(card) = card {
                    scene = scene.push(card);
                }
                // The view is the first of the two whether there is a
                // transport or not, so the eye stays where it is.
                column![scene].push(self.transport()).into()
            }
        }
    }

    /// Moves the eye, names or applies a saved view, shows or hides a layer,
    /// or takes in what is hovered.
    pub(crate) fn camera(&mut self, act: views::Act) {
        match act {
            views::Act::Panel(open) => {
                self.looking.views_open = open;
                if open {
                    self.looking.hovered = None;
                } else {
                    self.looking.nudge_draft = None;
                }
            }
            views::Act::Preset(preset) => self.glide_to(preset.aim(), views::VIEW_GLIDE),
            views::Act::Normal => {
                if let Some(aim) = self.normal_direction().and_then(views::Aim::along) {
                    self.glide_to(aim, views::VIEW_GLIDE);
                }
            }
            views::Act::Fit => {
                let whole = self.target_aim().fitted();
                self.glide_to(whole, views::VIEW_GLIDE);
            }
            views::Act::Nudge(dir) => {
                let target = self.target_aim().nudged(dir, self.looking.nudge);
                self.glide_to(target, views::NUDGE_GLIDE);
            }
            views::Act::NudgeTyped(typed) => {
                if let Some(deg) = views::parse_nudge(&typed) {
                    if (self.looking.nudge - deg).abs() > 1e-4 {
                        self.looking.nudge = deg;
                        self.looking.changed = true;
                    }
                }
                self.looking.nudge_draft = Some(typed);
            }
            views::Act::Moved(aim) => {
                self.looking.aim = aim;
                self.looking.glide = None;
                self.looking.hovered = None;
                self.looking.eye_held = views::HELD;
            }
            views::Act::Layer(layer) => {
                let runs = self.part().is_some_and(|part| part.runs > 0);
                self.looking.layers.toggle(layer, runs);
                if layer == views::Layer::Drawing && !self.looking.layers.drawing {
                    self.looking.hovered = None;
                }
                self.looking.changed = true;
            }
            // What the part is coloured by is not remembered.
            views::Act::Seen(seen) => self.looking.layers.seen = seen,
            views::Act::Typed(typed) => self.looking.view_draft = typed,
            views::Act::Save => {
                if self.looking.saved_views.len() < views::MAX_SAVED {
                    let name =
                        views::clean_name(&self.looking.view_draft, &self.looking.saved_views);
                    self.looking.saved_views.push(views::Saved {
                        name,
                        aim: self.target_aim(),
                    });
                    self.looking.view_draft.clear();
                    self.looking.changed = true;
                }
            }
            views::Act::Apply(index) => {
                if let Some(saved) = self.looking.saved_views.get(index) {
                    self.glide_to(saved.aim, views::VIEW_GLIDE);
                }
            }
            views::Act::Remove(index) => {
                if index < self.looking.saved_views.len() {
                    self.looking.saved_views.remove(index);
                    self.looking.changed = true;
                }
            }
            views::Act::Sized(size) => self.looking.sight = size,
            views::Act::Hover(hover) => self.looking.hovered = hover,
        }
    }
}

/// Duration a viewport toast stays at full opacity, in seconds.
pub(crate) const TOAST_HOLD: f32 = 1.0;

/// Duration a viewport toast takes to fade out, in seconds.
pub(crate) const TOAST_FADE: f32 = 0.6;

/// A brief informational pill flashed over the 3D viewport.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Toast {
    pub(crate) text: String,
    pub(crate) elapsed: f32,
}

impl Toast {
    pub(crate) fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            elapsed: 0.0,
        }
    }

    /// Current opacity in `[0, 1]`: full during [`TOAST_HOLD`], then smooth
    /// quadratic ease-out over [`TOAST_FADE`].
    pub(crate) fn alpha(&self) -> f32 {
        if self.elapsed <= TOAST_HOLD {
            1.0
        } else {
            let u = ((self.elapsed - TOAST_HOLD) / TOAST_FADE).clamp(0.0, 1.0);
            (1.0 - u) * (1.0 - u)
        }
    }

    /// Advances the toast by `dt` seconds. Returns true once fully faded.
    pub(crate) fn step(&mut self, dt: f32) -> bool {
        self.elapsed += dt.max(0.0);
        self.elapsed >= TOAST_HOLD + TOAST_FADE
    }
}
