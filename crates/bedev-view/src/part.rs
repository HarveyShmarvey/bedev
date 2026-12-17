//! A project as the 3D view shows it: the stock before any run and after
//! each, with the path that cut it, seen from an eye the mouse turns.

use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

use bedev_math::P3;
use bedev_path::{Motion, Path};
use bedev_project::{Planned, Project};
use bedev_stock::Stock;
use bedev_verify::Finding;
use iced::widget::shader::{self, Action};
use iced::{mouse, Event, Point, Rectangle};

use crate::lines::Numbered;
use crate::outline::{self, Entry};
use crate::palette::{floats, Palette};
use crate::program::{NoProgram, Program};
use crate::scene::{Drawn, Eye, Matrix, Shape, Shapes};
use crate::viewport::{multiply, translation, turn, Frame};

/// What a shape of a stage is, which says the colour it is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paint {
    Stock,
    /// The moves of a path that cut.
    Cuts,
    /// The moves of a path that reposition.
    Repositions,
}

impl Paint {
    fn colour(self, palette: &Palette) -> [f32; 4] {
        floats(match self {
            Paint::Stock => palette.stock,
            Paint::Cuts => palette.cuts,
            Paint::Repositions => palette.repositions,
        })
    }
}

const PLACED: Matrix = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// The stock at one moment: before any run, or once a run has cut it.
#[derive(Debug, Clone, PartialEq)]
pub struct Stage {
    /// What the window calls the moment.
    pub label: String,
    /// The stock, and the path of the run that left it so: which of the
    /// part's shapes each is, and what it is.
    pub drawn: Vec<(usize, Paint)>,
}

/// Everything the window shows of a project.
#[derive(Debug)]
pub struct Part {
    /// The project's file, as it was asked for.
    pub name: String,
    /// The project's text, as it was read.
    pub text: Numbered,
    /// The project's program for the machine it names, or why it has none.
    pub program: Result<Program, NoProgram>,
    pub shapes: Arc<Shapes>,
    /// The blank, then the stock after each run, in the runs' order.
    pub stages: Vec<Stage>,
    /// The project's statements, as the outline lists them.
    pub outline: Vec<Entry>,
    /// A ball that holds every shape: its centre and its radius.
    pub centre: [f32; 3],
    pub reach: f32,
}

fn at(p: P3) -> [f32; 3] {
    [p.x as f32, p.y as f32, p.z as f32]
}

/// The stock's surface as a shape.
fn surface(stock: &Stock) -> Shape {
    let surface = stock.surface();
    let vertices = surface
        .verts
        .iter()
        .zip(&surface.normals)
        .map(|(v, n)| {
            let (v, n) = (at(*v), [n.x as f32, n.y as f32, n.z as f32]);
            [v[0], v[1], v[2], n[0], n[1], n[2]]
        })
        .collect();
    Shape {
        lines: false,
        vertices,
        indices: surface.tris.into_iter().flatten().collect(),
    }
}

/// The moves of a path as line segments from tip to tip: those that cut
/// when `cuts`, and those that reposition otherwise.
fn moves(path: &Path, cuts: bool) -> Shape {
    let mut shape = Shape {
        lines: true,
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    for pair in path.steps.windows(2) {
        if matches!(pair[1].motion, Motion::Cut { .. }) != cuts {
            continue;
        }
        for step in pair {
            let tip = at(step.pose.tip);
            shape.indices.push(shape.vertices.len() as u32);
            shape.vertices.push([tip[0], tip[1], tip[2], 0.0, 0.0, 0.0]);
        }
    }
    shape
}

/// The part a project showed before it changed, and what of it the
/// changed project keeps.
#[derive(Debug, Clone, Copy)]
pub struct Prior<'a> {
    pub part: &'a Part,
    /// True when the stock is what it was.
    pub same_stock: bool,
    /// How many of the first runs left the stock they did before.
    pub kept_runs: usize,
}

impl Part {
    /// The view of a project whose runs are planned: `blank` is its stock
    /// before any run, `planned` holds one path for each run and `found`
    /// what checking found on each. `text` is what the project was read
    /// from.
    pub fn of(
        name: String,
        text: &str,
        project: &Project,
        blank: &Stock,
        planned: &[Planned],
        found: &[Vec<Finding>],
    ) -> Part {
        Self::update(name, text, project, blank, planned, found, None)
    }

    /// Like [`Part::of`], reusing the shapes `prior` says are still what
    /// they were, so unchanged meshes are neither extracted nor sent to the
    /// graphics card again.
    pub fn update(
        name: String,
        text: &str,
        project: &Project,
        blank: &Stock,
        planned: &[Planned],
        found: &[Vec<Finding>],
        prior: Option<Prior<'_>>,
    ) -> Part {
        let blank_shape = prior
            .filter(|p| p.same_stock)
            .and_then(|p| p.part.shapes.0.first().cloned())
            .unwrap_or_else(|| Arc::new(surface(blank)));
        let mut shapes = vec![blank_shape];
        let mut stages = vec![Stage {
            label: "blank".to_string(),
            drawn: vec![(0, Paint::Stock)],
        }];
        for (index, (run, planned)) in project.runs.iter().zip(planned).enumerate() {
            let (word, surface_at) = (run.cut.word(), run.cut.surface());
            let first = shapes.len();
            let reused = prior
                .filter(|p| index < p.kept_runs)
                .and_then(|p| p.part.shapes.0.get(first..first + 3));
            if let Some(kept) = reused {
                shapes.extend(kept.iter().cloned());
            } else {
                shapes.push(Arc::new(surface(&planned.after)));
                shapes.push(Arc::new(moves(&planned.path, true)));
                shapes.push(Arc::new(moves(&planned.path, false)));
            }
            stages.push(Stage {
                label: format!("{word} {}", project.surfaces[surface_at].name),
                drawn: vec![
                    (first, Paint::Stock),
                    (first + 1, Paint::Cuts),
                    (first + 2, Paint::Repositions),
                ],
            });
        }

        let every = || shapes.iter().flat_map(|s| &s.vertices);
        let mut least = [f32::INFINITY; 3];
        let mut most = [f32::NEG_INFINITY; 3];
        for vertex in every() {
            for a in 0..3 {
                least[a] = least[a].min(vertex[a]);
                most[a] = most[a].max(vertex[a]);
            }
        }
        let centre: [f32; 3] = std::array::from_fn(|a| (least[a] + most[a]) / 2.0);
        let reach = every()
            .map(|v| (0..3).map(|a| (v[a] - centre[a]).powi(2)).sum::<f32>())
            .fold(0.0, f32::max)
            .sqrt();
        Part {
            program: Program::of(std::path::Path::new(&name), project, planned),
            text: Numbered::of(text.to_string()),
            name,
            shapes: Arc::new(Shapes(shapes)),
            outline: outline::entries(project, &stages, found),
            stages,
            centre,
            reach,
        }
    }
}

/// Radians from the top of the picture to the bottom.
const FOV: f32 = 0.7;

/// Radians the eye goes round for each pixel the mouse is dragged.
const DRAG: f32 = 0.008;

/// Where the eye is, about the part.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// Radians round the frame's Z axis, from looking along +Y.
    around: f32,
    /// Radians above the frame's XY plane.
    above: f32,
    /// How far back the eye stands, as a share of the distance from which
    /// the whole part is in view.
    back: f32,
    /// Where the cursor was when it last dragged the eye.
    held: Option<Point>,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            around: -0.6,
            above: 0.6,
            back: 1.0,
            held: None,
        }
    }
}

impl Camera {
    /// The eye looking at the middle of a ball with the frame's Z axis up
    /// the picture, which is `wide` times as wide as it is high.
    fn eye(&self, centre: [f32; 3], reach: f32, wide: f32) -> Eye {
        // From this far the ball just fits between the top of the picture
        // and the bottom, or between its sides when they are nearer.
        let half = (FOV / 2.0).min(((FOV / 2.0).tan() * wide).atan());
        let whole = reach / half.sin();
        let away = whole * self.back;
        let seen = [
            translation([0.0, 0.0, -away]),
            turn([1.0, 0.0, 0.0], self.above - FRAC_PI_2),
            turn([0.0, 0.0, 1.0], -self.around),
            translation(centre.map(|c| -c)),
        ]
        .into_iter()
        .reduce(multiply)
        .unwrap_or(PLACED);
        Eye {
            seen,
            fov: FOV,
            near: (away - reach).max(away / 50.0),
            far: away + reach,
        }
    }

    fn drag(&mut self, from: Point, to: Point) {
        self.around -= (to.x - from.x) * DRAG;
        self.above = (self.above + (to.y - from.y) * DRAG).clamp(-FRAC_PI_2, FRAC_PI_2);
    }

    /// Brings the eye nearer for `notches` of the wheel away from the user,
    /// and takes it back for notches toward them.
    fn wheel(&mut self, notches: f32) {
        self.back = (self.back * 0.9_f32.powf(notches)).clamp(0.05, 4.0);
    }
}

/// The shader program of a view showing one stage of a part.
pub struct Showing<'a> {
    pub part: &'a Part,
    /// Which of the part's stages.
    pub stage: usize,
    pub palette: Palette,
}

impl<Message> shader::Program<Message> for Showing<'_> {
    type State = Camera;
    type Primitive = Frame;

    fn update(
        &self,
        camera: &mut Camera,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let Event::Mouse(event) = event else {
            return None;
        };
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                camera.held = cursor.position_over(bounds);
                camera.held.map(|_| Action::capture())
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => {
                camera.held = None;
                None
            }
            mouse::Event::CursorMoved { position } => {
                let from = camera.held?;
                camera.drag(from, *position);
                camera.held = Some(*position);
                Some(Action::request_redraw().and_capture())
            }
            mouse::Event::WheelScrolled { delta } if cursor.is_over(bounds) => {
                camera.wheel(match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 40.0,
                });
                Some(Action::request_redraw().and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, camera: &Camera, _cursor: mouse::Cursor, bounds: Rectangle) -> Frame {
        // A view with no height shows nothing, whatever the eye.
        let wide = if bounds.height > 0.0 && bounds.width > 0.0 {
            bounds.width / bounds.height
        } else {
            1.0
        };
        Frame {
            shapes: self.part.shapes.clone(),
            drawn: self
                .part
                .stages
                .get(self.stage)
                .map_or_else(Vec::new, |stage| {
                    stage
                        .drawn
                        .iter()
                        .map(|(shape, paint)| Drawn {
                            shape: *shape,
                            placed: PLACED,
                            colour: paint.colour(&self.palette),
                        })
                        .collect()
                }),
            eye: camera.eye(self.part.centre, self.part.reach, wide),
        }
    }

    fn mouse_interaction(
        &self,
        camera: &Camera,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        match camera.held {
            Some(_) => mouse::Interaction::Grabbing,
            None => mouse::Interaction::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(m: Matrix, p: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|row| (0..3).map(|k| m[k][row] * p[k]).sum::<f32>() + m[3][row])
    }

    fn cameras() -> Vec<Camera> {
        let mut cameras = Vec::new();
        for around in [-2.0, 0.0, 0.7] {
            for above in [-FRAC_PI_2, -0.3, 0.6, FRAC_PI_2] {
                for back in [0.3, 1.0, 2.5] {
                    cameras.push(Camera {
                        around,
                        above,
                        back,
                        held: None,
                    });
                }
            }
        }
        cameras
    }

    #[test]
    fn the_eye_looks_at_the_middle_of_the_part() {
        let centre = [30.0, -20.0, 7.0];
        for camera in cameras() {
            let eye = camera.eye(centre, 50.0, 1.5);
            let [x, y, z] = apply(eye.seen, centre);
            assert!(x.abs() < 1e-3 && y.abs() < 1e-3 && z < 0.0, "{camera:?}");
        }
    }

    #[test]
    fn everything_in_reach_is_between_near_and_far_when_the_whole_part_is_in_view() {
        let (centre, reach) = ([30.0, -20.0, 7.0], 50.0);
        for camera in cameras().into_iter().filter(|c| c.back >= 1.0) {
            let eye = camera.eye(centre, reach, 0.5);
            for way in [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]] {
                let edge = std::array::from_fn(|a| centre[a] + way[a] * reach * 0.999);
                let depth = -apply(eye.seen, edge)[2];
                assert!(eye.near <= depth && depth <= eye.far, "{camera:?} {depth}");
            }
        }
    }

    #[test]
    fn the_frames_z_axis_is_never_down_the_picture() {
        for camera in cameras() {
            let eye = camera.eye([0.0; 3], 10.0, 1.5);
            let (low, high) = (apply(eye.seen, [0.0; 3]), apply(eye.seen, [0.0, 0.0, 1.0]));
            assert!(high[1] - low[1] > -1e-5, "{camera:?}");
        }
    }

    #[test]
    fn a_narrow_picture_is_seen_from_farther_back_and_a_wide_one_is_not() {
        let camera = Camera::default();
        let depth = |wide: f32| -apply(camera.eye([0.0; 3], 10.0, wide).seen, [0.0; 3])[2];
        assert_eq!(depth(1.0), depth(2.0));
        assert!(depth(0.5) > depth(1.0) * 1.5, "{}", depth(0.5));
        // The ball's side just touches the side of a narrow picture.
        let across = 10.0 / (depth(0.5).powi(2) - 100.0).sqrt();
        assert!((across - (FOV / 2.0).tan() * 0.5).abs() < 1e-4, "{across}");
    }

    #[test]
    fn dragging_down_lifts_the_eye_and_stops_overhead() {
        let mut camera = Camera::default();
        camera.drag(Point::new(0.0, 0.0), Point::new(0.0, 10.0));
        assert!(camera.above > Camera::default().above);
        camera.drag(Point::new(0.0, 0.0), Point::new(0.0, 5000.0));
        assert_eq!(camera.above, FRAC_PI_2);
    }

    const TEXT: &str = "units mm
stock Box(w=40, l=30, h=10, x=0, y=0, z=0)
tool T1 Endmill(dia=10.0)
setup Top(offset=G54, sits=0 0 0)
frame Low(origin=0 0 -2, normal=0 0 1, u=1 0 0)
curve Rim Loop(frame=Low
    0 0
    40 0
    40 30
    0 30
)
surface Top Region(loop=Rim)
run Face(setup=Top, tool=T1, on=Top, stepover=6.0,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

    #[test]
    #[ignore = "slow"]
    fn a_part_has_a_stage_for_the_blank_and_one_for_each_run() {
        let project = Project::read(TEXT).unwrap();
        let blank = project.stock().unwrap();
        let planned = project.plan().unwrap();
        let found = project.check(&planned, 0.01).unwrap();
        let part = Part::of(
            "a.part".to_string(),
            TEXT,
            &project,
            &blank,
            &planned,
            &found,
        );
        assert_eq!(part.text.len(), TEXT.lines().count());
        assert!(matches!(part.program, Err(NoProgram::Machine)));

        let labels: Vec<&str> = part.stages.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, ["blank", "Face Top"]);
        for stage in &part.stages {
            for (shape, _) in &stage.drawn {
                assert!(*shape < part.shapes.0.len());
            }
        }
        for shape in &part.shapes.0 {
            let corners = if shape.lines { 2 } else { 3 };
            assert_eq!(shape.indices.len() % corners, 0);
            assert!(shape
                .indices
                .iter()
                .all(|i| (*i as usize) < shape.vertices.len()));
            for vertex in &shape.vertices {
                assert!(vertex.iter().all(|f| f.is_finite()));
                let from: f32 = (0..3).map(|a| (vertex[a] - part.centre[a]).powi(2)).sum();
                assert!(from.sqrt() <= part.reach * 1.0001);
                let normal: f32 = vertex[3..].iter().map(|n| n * n).sum();
                // A line's vertex has no normal and a surface's has one of
                // length one, which is how the two are told apart when drawn.
                if shape.lines {
                    assert_eq!(normal, 0.0);
                } else {
                    assert!((normal - 1.0).abs() < 1e-3, "{normal}");
                }
            }
        }
        // Every statement is in the outline in the order it is written, the
        // stock showing the blank and the run its own stage.
        let listed: Vec<_> = part
            .outline
            .iter()
            .map(|e| (outline::word(e.placed.line), e.label.as_deref(), e.stage))
            .collect();
        assert_eq!(
            listed,
            [
                ("units", None, None),
                ("stock", None, Some(0)),
                ("tool", Some("T1"), None),
                ("setup", Some("Top"), None),
                ("frame", Some("Low"), None),
                ("curve", Some("Rim"), None),
                ("surface", Some("Top"), None),
                ("run", Some("Face Top"), Some(1)),
            ]
        );
        assert_eq!(part.outline[7].found, found[0]);
        // The run's path both cuts and repositions, and the cut stock has a
        // surface of its own.
        assert!(part.shapes.0.iter().all(|s| !s.indices.is_empty()));
        assert_ne!(part.shapes.0[0], part.shapes.0[1]);
    }
}
