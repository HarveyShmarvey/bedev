//! Interactive 3D orientation triad anchored in the corner of the viewport.
//! Shows the active held-frame X, Y, Z axes and snaps the camera to the
//! corresponding orthographic preset when an axis handle is clicked.

use std::f32::consts::FRAC_PI_2;

use iced::advanced::graphics::color;
use iced::advanced::graphics::mesh::{Indexed, Mesh, Renderer as _, SolidVertex2D};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad, Renderer as _};
use iced::advanced::text::{self, Renderer as _};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::widget::text::{Alignment, LineHeight, Shaping, Wrapping};
use iced::{
    mouse, Background, Border, Color, Element, Event, Font, Length, Pixels, Point, Rectangle,
    Shadow, Size, Transformation,
};

use crate::palette::Palette;
use crate::views::{self, Aim, Preset};
use crate::Message;

/// Overall square size of the triad widget in logical pixels.
const SIZE: f32 = 84.0;

/// Length of each unit axis arm from the center of the triad.
const ARM: f32 = 27.0;

/// Visual radius of positive (`+X`, `+Y`, `+Z`) and negative axis handles.
const POS_RADIUS: f32 = 9.0;
const NEG_RADIUS: f32 = 6.0;
const HUB_RADIUS: f32 = 4.5;

/// Hit-test radius around each axis endpoint.
const HIT_RADIUS: f32 = 11.5;

/// Thickness of each axis stem line in logical pixels.
const STEM_WIDTH: f32 = 2.0;

/// Standard CAD axis colors (X = red, Y = green, Z = blue).
const AXIS_X: Color = Color::from_rgb(0.88, 0.36, 0.40);
const AXIS_Y: Color = Color::from_rgb(0.42, 0.76, 0.45);
const AXIS_Z: Color = Color::from_rgb(0.36, 0.65, 0.94);

/// Clickable target on the triad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    PosX,
    NegX,
    PosY,
    NegY,
    PosZ,
    NegZ,
    Iso,
}

impl Handle {
    const AXES: [Handle; 6] = [
        Handle::PosX,
        Handle::NegX,
        Handle::PosY,
        Handle::NegY,
        Handle::PosZ,
        Handle::NegZ,
    ];

    fn dir(self) -> [f32; 3] {
        match self {
            Handle::PosX => [1.0, 0.0, 0.0],
            Handle::NegX => [-1.0, 0.0, 0.0],
            Handle::PosY => [0.0, 1.0, 0.0],
            Handle::NegY => [0.0, -1.0, 0.0],
            Handle::PosZ => [0.0, 0.0, 1.0],
            Handle::NegZ => [0.0, 0.0, -1.0],
            Handle::Iso => [0.0, 0.0, 0.0],
        }
    }

    fn positive(self) -> bool {
        matches!(self, Handle::PosX | Handle::PosY | Handle::PosZ)
    }

    fn label(self) -> &'static str {
        match self {
            Handle::PosX => "X",
            Handle::NegX => "-X",
            Handle::PosY => "Y",
            Handle::NegY => "-Y",
            Handle::PosZ => "Z",
            Handle::NegZ => "-Z",
            Handle::Iso => "",
        }
    }

    fn color(self) -> Color {
        match self {
            Handle::PosX | Handle::NegX => AXIS_X,
            Handle::PosY | Handle::NegY => AXIS_Y,
            Handle::PosZ | Handle::NegZ => AXIS_Z,
            Handle::Iso => Color::WHITE,
        }
    }

    /// The camera preset reached when this handle is clicked.
    pub fn preset(self) -> Preset {
        match self {
            Handle::PosX => Preset::Right,
            Handle::NegX => Preset::Left,
            Handle::PosY => Preset::Back,
            Handle::NegY => Preset::Front,
            Handle::PosZ => Preset::Top,
            Handle::NegZ => Preset::Bottom,
            Handle::Iso => Preset::Iso,
        }
    }
}

/// Projects a unit direction in the held frame into camera space `(right, up, depth)`,
/// matching [`Aim::eye`]. Larger `depth` is closer to the viewer.
pub fn project(aim: Aim, dir: [f32; 3]) -> [f32; 3] {
    let (ca, sa) = (-aim.around).sin_cos();
    // sin_cos returns (sin, cos)
    let (s, c) = (ca, sa);
    let x1 = c * dir[0] - s * dir[1];
    let y1 = s * dir[0] + c * dir[1];
    let z1 = dir[2];

    let (st, ct) = (aim.above - FRAC_PI_2).sin_cos();
    let cx = x1;
    let cy = ct * y1 - st * z1;
    let cz = st * y1 + ct * z1;
    [cx, cy, cz]
}

/// One projected axis tip in widget-local coordinates.
#[derive(Debug, Clone, Copy)]
struct Tip {
    handle: Handle,
    at: Point,
    depth: f32,
}

fn tips(aim: Aim, center: Point) -> [Tip; 6] {
    let mut out = Handle::AXES.map(|handle| {
        let [cx, cy, cz] = project(aim, handle.dir());
        Tip {
            handle,
            at: Point::new(center.x + cx * ARM, center.y - cy * ARM),
            depth: cz,
        }
    });
    // Sort back-to-front so nearer handles draw over farther ones.
    out.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    out
}

/// Returns which handle, if any, lies under `point` inside `bounds`.
pub fn hit(aim: Aim, bounds: Rectangle, point: Point) -> Option<Handle> {
    let center = bounds.center();
    let all = tips(aim, center);
    // Check front-to-back so the closest overlapping handle wins.
    for tip in all.iter().rev() {
        let radius = if tip.handle.positive() {
            HIT_RADIUS
        } else {
            HIT_RADIUS - 2.0
        };
        if tip.at.distance(point) <= radius {
            return Some(tip.handle);
        }
    }
    if center.distance(point) <= 9.0 {
        return Some(Handle::Iso);
    }
    None
}

/// High-contrast ink color (`black` or `white`) over a filled handle circle.
fn ink_over(bg: Color) -> Color {
    let lum = 0.2126 * bg.r + 0.7152 * bg.g + 0.0722 * bg.b;
    if lum > 0.45 {
        Color::from_rgb(0.08, 0.09, 0.11)
    } else {
        Color::from_rgb(0.97, 0.98, 1.0)
    }
}

/// Builds the orientation triad widget for the current camera `aim`.
pub fn view<'a>(aim: Aim, palette: Palette) -> Element<'a, Message> {
    Element::new(Triad { aim, palette })
}

struct Triad {
    aim: Aim,
    palette: Palette,
}

#[derive(Default)]
struct State {
    hovered: Option<Handle>,
    inside: bool,
}

impl Triad {
    fn line_mesh(
        from: Point,
        to: Point,
        width: f32,
        colour: Color,
        clip_bounds: Rectangle,
    ) -> Option<Mesh> {
        let dx = to.x - from.x;
        let dy = to.y - from.y;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1.0 {
            return None;
        }
        let nx = -dy / len * (width * 0.5);
        let ny = dx / len * (width * 0.5);
        let packed = color::pack(colour);
        let vertices = vec![
            SolidVertex2D {
                position: [from.x + nx, from.y + ny],
                color: packed,
            },
            SolidVertex2D {
                position: [from.x - nx, from.y - ny],
                color: packed,
            },
            SolidVertex2D {
                position: [to.x - nx, to.y - ny],
                color: packed,
            },
            SolidVertex2D {
                position: [to.x + nx, to.y + ny],
                color: packed,
            },
        ];
        Some(Mesh::Solid {
            buffers: Indexed {
                vertices,
                indices: vec![0, 1, 2, 0, 2, 3],
            },
            transformation: Transformation::IDENTITY,
            clip_bounds,
        })
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for Triad {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(SIZE), Length::Fixed(SIZE))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, SIZE, SIZE)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let center = bounds.center();
        let disc_r = SIZE * 0.48;
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let inside = cursor
                    .position()
                    .is_some_and(|p| p.distance(center) <= disc_r);
                let next = cursor
                    .position()
                    .filter(|_| inside)
                    .and_then(|p| hit(self.aim, bounds, p));
                if state.inside != inside || state.hovered != next {
                    state.inside = inside;
                    state.hovered = next;
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                if state.inside || state.hovered.is_some() {
                    state.inside = false;
                    state.hovered = None;
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(point) = cursor.position() {
                    if let Some(handle) = hit(self.aim, bounds, point) {
                        shell.publish(Message::View(views::Act::Preset(handle.preset())));
                        shell.capture_event();
                    } else if point.distance(center) <= disc_r {
                        shell.capture_event();
                    }
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if state.hovered.is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let center = bounds.center();
        let palette = self.palette;

        // Subtle circular backing disc: faint at rest, clearer when hovered.
        let disc_alpha = if state.inside { 0.86 } else { 0.48 };
        let disc_size = SIZE - 4.0;
        renderer.fill_quad(
            Quad {
                bounds: Rectangle {
                    x: center.x - disc_size * 0.5,
                    y: center.y - disc_size * 0.5,
                    width: disc_size,
                    height: disc_size,
                },
                border: Border {
                    color: Color {
                        a: if state.inside { 0.55 } else { 0.25 },
                        ..palette.edge
                    },
                    width: 1.0,
                    radius: (disc_size * 0.5).into(),
                },
                shadow: Shadow::default(),
                snap: true,
            },
            Background::Color(Color {
                a: disc_alpha,
                ..palette.pane
            }),
        );

        let all = tips(self.aim, center);

        // Draw stems for the three positive axes (and hovered negative axis)
        // in back-to-front depth order, then each handle circle and label.
        for tip in &all {
            let hovered = state.hovered == Some(tip.handle);
            let base = tip.handle.color();
            let depth_fade = if tip.depth < -0.15 { 0.55 } else { 1.0 };

            if tip.handle.positive() || hovered {
                let stem_color = Color {
                    a: if tip.handle.positive() {
                        0.85 * depth_fade
                    } else {
                        0.45
                    },
                    ..base
                };
                if let Some(stem) =
                    Self::line_mesh(center, tip.at, STEM_WIDTH, stem_color, *viewport)
                {
                    renderer.draw_mesh(stem);
                }
            }

            let radius = if tip.handle.positive() {
                if hovered {
                    POS_RADIUS + 1.2
                } else {
                    POS_RADIUS
                }
            } else if hovered {
                POS_RADIUS
            } else {
                NEG_RADIUS
            };

            let fill = if tip.handle.positive() || hovered {
                Color {
                    a: depth_fade,
                    ..base
                }
            } else {
                Color {
                    a: 0.72,
                    ..palette.pane
                }
            };
            let ring_color = if hovered {
                palette.text
            } else if tip.handle.positive() {
                Color::TRANSPARENT
            } else {
                Color {
                    a: 0.75 * depth_fade,
                    ..base
                }
            };
            let ring_width = if hovered {
                1.5
            } else if tip.handle.positive() {
                0.0
            } else {
                1.4
            };

            renderer.fill_quad(
                Quad {
                    bounds: Rectangle {
                        x: tip.at.x - radius,
                        y: tip.at.y - radius,
                        width: radius * 2.0,
                        height: radius * 2.0,
                    },
                    border: Border {
                        color: ring_color,
                        width: ring_width,
                        radius: radius.into(),
                    },
                    shadow: Shadow::default(),
                    snap: false,
                },
                Background::Color(fill),
            );

            if tip.handle.positive() || hovered {
                let label = tip.handle.label();
                let font_size = if label.len() > 1 { 9.5 } else { 10.5 };
                renderer.fill_text(
                    text::Text {
                        content: label.to_string(),
                        bounds: Size::new(radius * 2.0, radius * 2.0),
                        size: Pixels(font_size),
                        line_height: LineHeight::default(),
                        font: Font {
                            weight: iced::font::Weight::Bold,
                            ..Font::MONOSPACE
                        },
                        align_x: Alignment::Center,
                        align_y: iced::alignment::Vertical::Center,
                        shaping: Shaping::Basic,
                        wrapping: Wrapping::None,
                    },
                    tip.at,
                    ink_over(fill),
                    *viewport,
                );
            }
        }

        // Small center hub (click to reset to Iso).
        let hub_hovered = state.hovered == Some(Handle::Iso);
        let hub_r = if hub_hovered {
            HUB_RADIUS + 1.5
        } else {
            HUB_RADIUS
        };
        renderer.fill_quad(
            Quad {
                bounds: Rectangle {
                    x: center.x - hub_r,
                    y: center.y - hub_r,
                    width: hub_r * 2.0,
                    height: hub_r * 2.0,
                },
                border: Border {
                    color: if hub_hovered {
                        palette.accent
                    } else {
                        palette.edge
                    },
                    width: 1.0,
                    radius: hub_r.into(),
                },
                shadow: Shadow::default(),
                snap: false,
            },
            Background::Color(if hub_hovered {
                palette.accent
            } else {
                palette.surface
            }),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: [f32; 3], b: [f32; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-4)
    }

    #[test]
    fn axis_projections_match_camera_presets() {
        // Top view: +X right, +Y up, +Z toward viewer.
        let top = Preset::Top.aim();
        assert!(approx(project(top, [1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]));
        assert!(approx(project(top, [0.0, 1.0, 0.0]), [0.0, 1.0, 0.0]));
        assert!(approx(project(top, [0.0, 0.0, 1.0]), [0.0, 0.0, 1.0]));

        // Front view: +X right, +Z up, -Y toward viewer.
        let front = Preset::Front.aim();
        assert!(approx(project(front, [1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]));
        assert!(approx(project(front, [0.0, 0.0, 1.0]), [0.0, 1.0, 0.0]));
        assert!(approx(project(front, [0.0, -1.0, 0.0]), [0.0, 0.0, 1.0]));

        // Right view: +Y right, +Z up, +X toward viewer.
        let right = Preset::Right.aim();
        assert!(approx(project(right, [0.0, 1.0, 0.0]), [1.0, 0.0, 0.0]));
        assert!(approx(project(right, [0.0, 0.0, 1.0]), [0.0, 1.0, 0.0]));
        assert!(approx(project(right, [1.0, 0.0, 0.0]), [0.0, 0.0, 1.0]));
    }

    #[test]
    fn clicking_projected_axis_handles_hits_the_expected_preset() {
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(SIZE, SIZE));
        let center = bounds.center();
        let aim = Preset::Iso.aim();

        for handle in Handle::AXES {
            let [cx, cy, _] = project(aim, handle.dir());
            let pt = Point::new(center.x + cx * ARM, center.y - cy * ARM);
            assert_eq!(hit(aim, bounds, pt), Some(handle));
        }
        assert_eq!(hit(aim, bounds, center), Some(Handle::Iso));
        assert_eq!(hit(aim, bounds, Point::new(2.0, 2.0)), None);
    }
}
