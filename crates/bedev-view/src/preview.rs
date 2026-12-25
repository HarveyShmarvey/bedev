//! A STEP file being imported as the 3D view shows it before it is: one
//! solid as `Sidecar::preview` gives it, turned as the axis that is up
//! says, inside its blank drawn as glass. A face of it that is pressed is
//! lit.

use std::path::Path;
use std::sync::Arc;

use bedev_import::{Bounds, Preview, Sidecar, Up};
use bedev_math::P3;
use iced::widget::shader::{self, Action};
use iced::{mouse, Event, Rectangle};

use crate::drawing;
use crate::file::FileError;
use crate::palette::Palette;
use crate::part::{Camera, Paint, PLACED};
use crate::scene::{Drawn, Matrix, Shape, Shapes};
use crate::viewport::Frame;
use crate::views::Aim;

/// What is shown of one solid of a STEP file.
#[derive(Debug)]
pub struct Looked {
    /// The preview with no triangles of its own: its box and its faces,
    /// in the file's frame, which turn at once.
    pub bare: Preview,
    /// The solid's triangles in the file's frame, each with its own
    /// normal, in the preview's order.
    pub model: Arc<Shape>,
}

/// Has the sidecar in `sidecar` read one solid of a STEP file for it to
/// be looked at, and makes what draws it. It takes as long as the sidecar
/// does, so it is done off the thread that draws.
pub fn look(sidecar: &Path, step: &Path, solid: Option<u32>) -> Result<Looked, FileError> {
    let failed = |e| FileError::Import(step.to_path_buf(), e);
    let preview = Sidecar::at(sidecar)
        .and_then(|sidecar| sidecar.preview(step, solid))
        .map_err(failed)?;
    Ok(Looked::of(preview))
}

impl Looked {
    /// What is shown of a preview.
    pub fn of(mut preview: Preview) -> Looked {
        let model = Arc::new(model(&preview));
        preview.model = Vec::new();
        Looked {
            bare: preview,
            model,
        }
    }
}

fn at(p: P3) -> [f32; 3] {
    [p.x as f32, p.y as f32, p.z as f32]
}

/// A preview's triangles as a shape: three vertices to each triangle, in
/// its order, lit by the triangle's own normal.
fn model(preview: &Preview) -> Shape {
    let mut vertices = Vec::with_capacity(preview.model.len() * 3);
    for tri in &preview.model {
        let [a, b, c] = tri.v;
        let normal = (b - a).cross(c - a);
        let long = normal.length();
        let n = if long > 0.0 {
            let n = normal * long.recip();
            [n.x as f32, n.y as f32, n.z as f32]
        } else {
            [0.0, 0.0, 1.0]
        };
        for p in tri.v {
            let p = at(p);
            vertices.push([p[0], p[1], p[2], n[0], n[1], n[2]]);
        }
    }
    Shape {
        lines: false,
        indices: (0..vertices.len() as u32).collect(),
        vertices,
    }
}

/// The triangles of `model` from the first of `triangles` up to the
/// last, in one flat colour seen from either side.
pub fn lit(model: &Shape, triangles: std::ops::Range<usize>) -> Shape {
    let (from, to) = (triangles.start * 3, triangles.end * 3);
    let vertices: Vec<_> = model
        .vertices
        .get(from..to.min(model.vertices.len()))
        .unwrap_or_default()
        .iter()
        .map(|v| [v[0], v[1], v[2], 0.0, 0.0, 0.0])
        .collect();
    Shape {
        lines: false,
        indices: (0..vertices.len() as u32).collect(),
        vertices,
    }
}

/// Takes the file's frame to the setup's, as an import with `up` turns
/// the model.
pub fn turn(up: Up) -> Matrix {
    let column = |p: P3| {
        let p = at(up.turn(p));
        [p[0], p[1], p[2], 0.0]
    };
    [
        column(P3::new(1.0, 0.0, 0.0)),
        column(P3::new(0.0, 1.0, 0.0)),
        column(P3::new(0.0, 0.0, 1.0)),
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// The corners of a face of a box from its least corner `min` to its
/// greatest, `n` the face's normal and `u`, `v` the two ways along it.
const FACES: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
    ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
    ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
    ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
    ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
    ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
];

/// A box as a shape, each face two triangles counter-clockwise from
/// outside with corners of its own, lit by its normal.
pub fn blank(bounds: &Bounds) -> Shape {
    let (min, max) = (at(bounds.min), at(bounds.max));
    let middle: [f32; 3] = std::array::from_fn(|k| (min[k] + max[k]) / 2.0);
    let half: [f32; 3] = std::array::from_fn(|k| (max[k] - min[k]) / 2.0);
    let corners = [
        (-1.0, -1.0),
        (1.0, -1.0),
        (1.0, 1.0),
        (-1.0, -1.0),
        (1.0, 1.0),
        (-1.0, 1.0),
    ];
    let mut vertices = Vec::with_capacity(36);
    for (n, u, v) in FACES {
        for (a, b) in corners {
            let p: [f32; 3] =
                std::array::from_fn(|k| middle[k] + (n[k] + a * u[k] + b * v[k]) * half[k]);
            vertices.push([p[0], p[1], p[2], n[0], n[1], n[2]]);
        }
    }
    Shape {
        lines: false,
        indices: (0..36).collect(),
        vertices,
    }
}

/// Where the eye looks at a blank from: its middle, and how far its
/// corners stand from that.
pub fn seen(bounds: &Bounds) -> ([f32; 3], f32) {
    let (min, max) = (at(bounds.min), at(bounds.max));
    let middle = std::array::from_fn(|k| (min[k] + max[k]) / 2.0);
    let reach = (0..3)
        .map(|k| (max[k] - min[k]) / 2.0)
        .map(|half| half * half)
        .sum::<f32>()
        .sqrt();
    (middle, reach.max(1e-3))
}

/// Which of the shapes a preview draws from each is.
pub const MODEL: usize = 0;
pub const BLANK: usize = 1;
/// The face pressed, when one is.
pub const LIT: usize = 2;

/// The shader program of a view showing a STEP file before it is
/// imported.
pub struct Previewing<'a, Message> {
    /// The model, the blank, and the face pressed if one is.
    pub shapes: &'a Arc<Shapes>,
    /// Takes the model from the file's frame to the setup's.
    pub turn: Matrix,
    /// Where the eye looks, and how far the blank reaches from there.
    pub centre: [f32; 3],
    pub reach: f32,
    pub palette: Palette,
    /// MSAA sample count for the 3D viewport (1 or 4).
    pub samples: u32,
    /// What a press on the view says: the triangle of the model pressed,
    /// or none.
    pub press: fn(Option<usize>) -> Message,
}

/// What the view keeps between frames: where the eye is and what the
/// pointer is doing. A kind of its own, so the view of a project and the
/// view of a preview each keep their own.
#[derive(Debug, Default)]
pub struct Looking(Camera);

impl<Message> Previewing<'_, Message> {
    fn eye(&self, aim: &Aim, bounds: Rectangle) -> crate::scene::Eye {
        let wide = if bounds.height > 0.0 && bounds.width > 0.0 {
            bounds.width / bounds.height
        } else {
            1.0
        };
        aim.eye(self.centre, self.reach, self.reach, wide, PLACED)
    }

    /// The triangle of the model under a point of the window, the view
    /// standing in `bounds`.
    pub fn at(&self, aim: &Aim, bounds: Rectangle, point: iced::Point) -> Option<usize> {
        let model = self.shapes.0.get(MODEL)?;
        drawing::triangle_at(
            model,
            self.turn,
            &self.eye(aim, bounds),
            [bounds.width, bounds.height],
            [point.x - bounds.x, point.y - bounds.y],
        )
    }
}

impl<Message> shader::Program<Message> for Previewing<'_, Message> {
    type State = Looking;
    type Primitive = Frame;

    fn update(
        &self,
        Looking(camera): &mut Looking,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let over = cursor.position_over(bounds)?;
                camera.press(Some(over));
                Some(Action::capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Middle | mouse::Button::Right,
            )) => {
                let over = cursor.position_over(bounds)?;
                camera.start_pan(Some(over));
                Some(Action::capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let pressed = camera.release()?;
                let triangle = self.at(&camera.aim, bounds, pressed);
                Some(Action::publish((self.press)(triangle)))
            }
            Event::Mouse(mouse::Event::ButtonReleased(
                mouse::Button::Middle | mouse::Button::Right,
            )) => {
                camera.stop_pan();
                None
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                camera.moved(*position, bounds.size()).then(Action::capture)
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                camera.aim.wheel(match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 40.0,
                });
                Some(Action::capture())
            }
            _ => None,
        }
    }

    fn draw(&self, Looking(camera): &Looking, _cursor: mouse::Cursor, bounds: Rectangle) -> Frame {
        let one = |shape: usize, placed: Matrix, paint: Paint| Drawn {
            shape,
            placed,
            colour: paint.colour(&self.palette),
            through: false,
            width: 1.0,
            some: None,
        };
        // The model is drawn before the blank it shows through, as the
        // finished part is, and the face pressed over both.
        let mut drawn = vec![
            one(MODEL, self.turn, Paint::Finished),
            one(BLANK, PLACED, Paint::Glass),
        ];
        if self.shapes.0.len() > LIT {
            let lit = Paint::Faces(crate::part::Regard::Chosen);
            drawn.push(one(LIT, self.turn, lit));
        }
        Frame {
            shapes: self.shapes.clone(),
            blocks: None,
            drawn,
            eye: self.eye(&camera.aim, bounds),
            samples: self.samples,
        }
    }

    fn mouse_interaction(
        &self,
        Looking(camera): &Looking,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if camera.dragging() {
            mouse::Interaction::Grabbing
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bedev_geom::mesh::Tri;
    use bedev_import::{PreviewFace, Surface};
    use bedev_math::V3;

    /// A preview of a box from the origin to (10, 20, 30), its six faces
    /// each two triangles, and a seventh face that leans, of no
    /// triangles.
    pub(crate) fn boxed() -> Preview {
        let bounds = Bounds {
            min: P3::new(0.0, 0.0, 0.0),
            max: P3::new(10.0, 20.0, 30.0),
        };
        let shape = blank(&bounds);
        let corner = |v: &[f32; 6]| P3::new(v[0].into(), v[1].into(), v[2].into());
        let model: Vec<Tri> = shape
            .vertices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|[a, b, c]| Tri {
                v: [corner(a), corner(b), corner(c)],
            })
            .collect();
        let mut faces: Vec<PreviewFace> = FACES
            .iter()
            .enumerate()
            .map(|(i, (n, _, _))| PreviewFace {
                id: format!("F{}", i + 1),
                surface: Surface::Plane,
                triangles: i * 2..i * 2 + 2,
                normal: Some(V3::new(n[0].into(), n[1].into(), n[2].into())),
            })
            .collect();
        faces.push(PreviewFace {
            id: "F7".to_string(),
            surface: Surface::Plane,
            triangles: 12..12,
            normal: Some(V3::new(0.6, 0.0, 0.8)),
        });
        Preview {
            source: "box.step".to_string(),
            solid: 1,
            solids: 1,
            bounds,
            model,
            faces,
        }
    }

    fn apply(m: Matrix, p: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|row| (0..3).map(|k| m[k][row] * p[k]).sum::<f32>() + m[3][row])
    }

    #[test]
    fn the_turn_drawn_is_the_turn_an_import_makes() {
        for up in Up::ALL {
            let m = turn(up);
            for p in [[1.0, 2.0, 3.0], [-4.0, 0.5, 7.0]] {
                let turned = at(up.turn(P3::new(p[0].into(), p[1].into(), p[2].into())));
                assert_eq!(apply(m, p), turned, "{up:?}");
            }
            // The axis that is up points up once turned.
            let d = up.direction();
            let pointed = apply(m, [d.x as f32, d.y as f32, d.z as f32]);
            assert_eq!(pointed, [0.0, 0.0, 1.0], "{up:?}");
        }
    }

    #[test]
    fn the_model_keeps_the_previews_triangles_in_order_and_its_faces_without_them() {
        let preview = boxed();
        let looked = Looked::of(preview.clone());
        assert!(looked.bare.model.is_empty());
        assert_eq!(looked.bare.faces, preview.faces);
        assert_eq!(looked.model.vertices.len(), preview.model.len() * 3);
        for (tri, vertices) in preview.model.iter().zip(looked.model.vertices.chunks(3)) {
            for (p, v) in tri.v.iter().zip(vertices) {
                assert_eq!(at(*p), [v[0], v[1], v[2]]);
            }
            // Each triangle is lit from outside the box.
            let face = &looked.bare.faces[preview.model.iter().position(|t| t == tri).unwrap() / 2];
            let n = face.normal.unwrap();
            assert_eq!(
                [vertices[0][3], vertices[0][4], vertices[0][5]],
                at(P3::new(n.x, n.y, n.z))
            );
        }
        let lit = lit(&looked.model, 2..4);
        assert_eq!(lit.vertices.len(), 6);
        assert!(lit.vertices.iter().all(|v| v[3..] == [0.0; 3]));
        assert_eq!(&lit.vertices[0][..3], &looked.model.vertices[6][..3]);
    }

    #[test]
    fn the_blank_drawn_is_the_box_it_is_made_from() {
        let bounds = Bounds {
            min: P3::new(-2.0, 1.0, -5.0),
            max: P3::new(12.0, 3.0, 0.5),
        };
        let shape = blank(&bounds);
        let low: [f32; 3] =
            std::array::from_fn(|k| shape.vertices.iter().map(|v| v[k]).fold(f32::MAX, f32::min));
        let high: [f32; 3] =
            std::array::from_fn(|k| shape.vertices.iter().map(|v| v[k]).fold(f32::MIN, f32::max));
        assert_eq!((low, high), (at(bounds.min), at(bounds.max)));
        let (middle, reach) = seen(&bounds);
        assert_eq!(middle, [5.0, 2.0, -2.25]);
        assert!((reach - (49.0f32 + 1.0 + 7.5625).sqrt()).abs() < 1e-5);
    }

    #[test]
    fn a_press_finds_the_nearest_triangle_of_the_model_as_it_is_turned() {
        let looked = Looked::of(boxed());
        let (centre, reach) = seen(&looked.bare.bounds);
        let shapes = vec![looked.model.clone(), Arc::new(blank(&looked.bare.bounds))];
        let shapes = Arc::new(Shapes(shapes));
        let view = Previewing {
            shapes: &shapes,
            turn: turn(Up::ZPlus),
            centre,
            reach,
            palette: Palette::default(),
            samples: 4,
            press: |_| (),
        };
        let bounds = Rectangle::new(iced::Point::new(10.0, 20.0), iced::Size::new(400.0, 300.0));
        let middle = iced::Point::new(210.0, 170.0);
        // Seen from straight above, the middle is on the top face.
        let above = Aim::along([0.0, 0.0, 1.0]).unwrap();
        let top = view.at(&above, bounds, middle).unwrap();
        assert_eq!(looked.bare.face_of(top).unwrap().id, "F5");
        // Seen from below it is on the bottom.
        let below = Aim::along([0.0, 0.0, -1.0]).unwrap();
        let bottom = view.at(&below, bounds, middle).unwrap();
        assert_eq!(looked.bare.face_of(bottom).unwrap().id, "F6");
        // Nothing is under a press beside it.
        let beside = iced::Point::new(12.0, 22.0);
        assert_eq!(view.at(&above, bounds, beside), None);
        // Turned so its y+ is up, what is seen from above is its y+ face.
        let (centre, reach) = seen(&looked.bare.turned(Up::YPlus).bounds);
        let turned = Previewing {
            turn: turn(Up::YPlus),
            centre,
            reach,
            ..view
        };
        let top = turned.at(&above, bounds, middle).unwrap();
        assert_eq!(looked.bare.face_of(top).unwrap().id, "F3");
    }

    #[test]
    #[ignore = "slow"]
    fn a_fixture_is_looked_at_as_the_sidecar_sees_it() {
        let sidecar = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sidecar");
        let step = sidecar.join("fixtures/sloped_block.step");
        let looked = look(&sidecar, &step, None).unwrap();
        let preview = Sidecar::at(&sidecar).unwrap().preview(&step, None).unwrap();
        assert_eq!(looked.bare.faces, preview.faces);
        assert_eq!(looked.model.vertices.len(), preview.model.len() * 3);
        // Of two solids, the one asked for.
        let pair = sidecar.join("fixtures/assembly_pair.step");
        let second = look(&sidecar, &pair, Some(2)).unwrap();
        assert_eq!((second.bare.solid, second.bare.solids), (2, 2));
        let none = look(&sidecar, &pair, None).unwrap_err();
        assert!(matches!(
            none,
            FileError::Import(
                _,
                bedev_import::ImportError::Solid {
                    asked: None,
                    solids: 2,
                    ..
                }
            )
        ));
    }
}
