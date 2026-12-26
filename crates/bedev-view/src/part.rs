//! A project as the 3D view shows it: the stock before any run and after
//! each, with the path that cut it, seen from an eye the mouse turns.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use bedev_machine::{Carried, Joint, Machine};
use bedev_math::{Portable, P3, V3};
use bedev_path::{Motion, Path};
use bedev_project::{Line, Planned, Project, Setup};
use bedev_stock::{Stock, Surface};
use iced::widget::shader::{self, Action};
use iced::{keyboard, mouse, Event, Point, Rectangle, Size};

use crate::drawing::{self, Drawing, Item};
use crate::facts;
use crate::fixtures::{self, Stood};
use crate::ladder::Ladder;
use crate::leftover::{Band, Coloured};
use crate::lines::Numbered;
use crate::misfit::Standing;
use crate::outline::{self, Entry};
use crate::palette::{floats, Palette};
use crate::play::{Played, Playhead};
use crate::program::{self, NoProgram, Program};
use crate::revolved::{self, Of};
use crate::scene::{Blocks, Drawn, Eye, Matrix, Shape, Shapes};
use crate::todo::{Done, Faced, Todo};
use crate::viewport::Frame;
use crate::views::{self, Aim, Hover, Layers};
use crate::words;

/// What a shape of a stage is, which says the colour it is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paint {
    Stock,
    /// The stock seen through, so that the finished part inside it shows.
    Glass,
    /// The finished part.
    Finished,
    /// The moves of a path that cut.
    Cuts,
    /// The moves of a path that reposition.
    Repositions,
    /// The lines of a frame, a curve or a surface.
    Drawn(Regard),
    /// The faces of a surface.
    Faces(Regard),
    /// A part of the tool that stands on a run's path.
    Tool(Of),
    /// What marks a place.
    Marker,
    /// The faces of a fixture, seen through.
    Holds,
    /// The edges of a fixture, lit when it is chosen.
    HoldsEdge(bool),
    /// The machine's rotary axis line, lit when the machine is chosen.
    Rotary(bool),
    /// Wireframe of the machine's linear travel envelope.
    Envelope,
    /// Machine zero origin and linear axis stroke lines.
    MachineZero,
    /// The stock where it stands this far off the finished part.
    Off(Band),
    /// The lines of a surface or a hole in the colour of how far it is
    /// done.
    Did(Done, Regard),
    /// The finished part where it lies on a surface that far done.
    Done(Done),
    /// Optional XY reference grid lying under the stock.
    Grid,
}

/// How much of its cover a fixture's faces keep of the colour of a
/// tool's holder, which is seen through already, and its edges of the
/// colour of what is said quietly.
const HOLDS: f32 = 0.6;
const HOLDS_EDGE: f32 = 0.75;

/// How much a frame, a curve or a surface is attended to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Regard {
    /// It is the chosen statement's, or the surface the chosen run cuts.
    Chosen,
    /// The cursor is on it.
    Hovered,
    Quiet,
    /// A surface or a hole that no run is pointed at, and is neither
    /// chosen nor under the cursor.
    Idle,
}

impl Paint {
    /// How wide the lines of what is painted so are drawn. What is
    /// attended to is drawn wider, and a path's cuts wider than the moves
    /// between them.
    fn width(self) -> f32 {
        match self {
            Paint::Cuts
            | Paint::Drawn(Regard::Hovered)
            | Paint::Did(_, Regard::Hovered)
            | Paint::HoldsEdge(true) => 2.0,
            Paint::Rotary(true) | Paint::MachineZero => 2.2,
            Paint::Marker => 1.6,
            Paint::Drawn(Regard::Chosen) => 2.75,
            Paint::Repositions
            | Paint::Drawn(Regard::Quiet)
            | Paint::Rotary(false)
            | Paint::Did(..)
            | Paint::HoldsEdge(false)
            | Paint::Envelope => 1.25,
            Paint::Stock
            | Paint::Glass
            | Paint::Holds
            | Paint::Finished
            | Paint::Faces(_)
            | Paint::Tool(_)
            | Paint::Done(_)
            | Paint::Off(_)
            | Paint::Drawn(Regard::Idle)
            | Paint::Grid => 1.0,
        }
    }

    pub(crate) fn colour(self, palette: &Palette) -> [f32; 4] {
        let drawn = |regard| match regard {
            Regard::Chosen => (palette.drawn_chosen, palette.face_chosen),
            Regard::Hovered => (palette.drawn_hovered, palette.face_hovered),
            Regard::Quiet => (palette.drawn, palette.face),
            Regard::Idle => (
                palette.drawn.scale_alpha(palette.idle),
                palette.face * palette.idle,
            ),
        };
        floats(match self {
            Paint::Stock | Paint::Finished => palette.stock,
            Paint::Glass => palette.stock.scale_alpha(palette.glass),
            Paint::Cuts => palette.cuts,
            Paint::Repositions => palette.repositions,
            Paint::Drawn(regard) => drawn(regard).0,
            Paint::Faces(regard) => {
                let (colour, cover) = drawn(regard);
                colour.scale_alpha(cover)
            }
            Paint::Tool(Of::Flutes) => palette.tool_flutes,
            Paint::Tool(Of::Body) => palette.tool_body,
            Paint::Tool(Of::Holder) => palette.tool_holder,
            Paint::Marker => palette.marked,
            Paint::Holds => palette.tool_holder.scale_alpha(HOLDS),
            Paint::HoldsEdge(true) => palette.drawn_chosen,
            Paint::HoldsEdge(false) => palette.quiet.scale_alpha(HOLDS_EDGE),
            Paint::Rotary(true) => palette.drawn_chosen,
            Paint::Rotary(false) => palette.drawn_chosen.scale_alpha(0.55),
            Paint::Envelope => palette.quiet.scale_alpha(0.38),
            Paint::MachineZero => palette.accent,
            Paint::Off(band) => palette.off(band),
            Paint::Did(done, _) | Paint::Done(done) => palette.done(done),
            Paint::Grid => palette.quiet.scale_alpha(0.24),
        })
    }
}

/// Takes everything to where it stands already.
pub const PLACED: Matrix = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// The stock at one moment: before any run, or once a run has cut it.
#[derive(Debug, Clone)]
pub struct Stage {
    /// What the window calls the moment.
    pub label: String,
    /// The stock, and the path of the run that left it so: which of the
    /// part's shapes each is, and what it is.
    pub drawn: Vec<(usize, Paint)>,
    /// The run that left the stock so, as it is played. The blank has
    /// none.
    pub played: Option<Arc<Played>>,
    /// The run's tool: which of the part's shapes each part of it is.
    pub tool: Vec<(usize, Paint)>,
    /// Turns the part as the run's setup holds it on the machine. The
    /// blank is in no setup, and is seen as the part's frame has it.
    pub held: Matrix,
    /// What the run's setup is called, in a project with several.
    pub setup: Option<String>,
    /// The machine's rotary axis line, pivot, zero tick and angular sweep arc
    /// in the part's frame for this stage's setup, when the machine has a
    /// rotary joint.
    pub rotary: Option<usize>,
    /// Wireframe of the machine's linear travel envelope in the part's frame.
    pub machine_box: Option<usize>,
    /// Machine zero origin crosshair and linear axis stroke lines in the part's
    /// frame.
    pub machine_zero: Option<usize>,
    /// Radius from `Part::centre` enclosing the machine's travel envelope,
    /// used for clip planes when `machine` is chosen.
    pub machine_hold: f32,
    /// The fixtures of the run's setup: which of the part's each is. The
    /// blank stands in the setup the first run is cut in.
    pub fixtures: Vec<usize>,
}

impl Default for Stage {
    fn default() -> Self {
        Stage {
            label: String::new(),
            drawn: Vec::new(),
            played: None,
            tool: Vec::new(),
            held: PLACED,
            setup: None,
            rotary: None,
            machine_box: None,
            machine_zero: None,
            machine_hold: 0.0,
            fixtures: Vec::new(),
        }
    }
}

/// The turn a setup holds the part with.
fn turned(setup: &Setup) -> Matrix {
    setup.turned.map_or(PLACED, |turned| {
        let column = |v: V3| [v.x as f32, v.y as f32, v.z as f32, 0.0];
        [
            column(turned.x),
            column(turned.y),
            column(turned.z),
            PLACED[3],
        ]
    })
}

/// Everything the window shows of a project.
#[derive(Debug)]
pub struct Part {
    /// The project's file, as it was asked for.
    pub name: String,
    /// The project's text, as it was read.
    pub text: Numbered,
    /// What the project's reader made of that text.
    pub project: Arc<Project>,
    /// The project's program for the machine it names, or why it has none.
    pub program: Result<Program, NoProgram>,
    /// The parsed machine data from the file the project names, when it
    /// could be read.
    pub machine: Option<Arc<Machine>>,
    pub shapes: Arc<Shapes>,
    /// The blank, then the stock after each run, in the runs' order.
    pub stages: Vec<Stage>,
    /// The project's statements, as the outline lists them.
    pub outline: Vec<Entry>,
    /// The project's frames, curves and surfaces, as the 3D view draws
    /// them.
    pub drawing: Drawing,
    /// For each statement of the outline, its tool/surface normal in the
    /// part's frame, when it has one. Used to look square onto it.
    pub normals: Vec<Option<[f32; 3]>>,
    /// A ball that holds the stock and the paths: its centre and its
    /// radius.
    pub centre: [f32; 3],
    pub reach: f32,
    /// The radius of a ball about the same centre that holds the drawing
    /// too, and a tool standing anywhere on a path.
    pub hold: f32,
    /// Each of the project's tools: which of the part's shapes each part
    /// of it is.
    pub tools: Vec<Vec<(usize, Paint)>>,
    /// Which of the part's shapes is the segment that is placed between
    /// two points.
    pub segment: usize,
    /// Which of the part's shapes is what marks a place.
    pub marker: usize,
    /// Which of the part's shapes is the optional XY reference grid.
    pub grid: Option<usize>,
    /// The project's fixtures, in the order its text declares them.
    pub fixtures: Vec<Stood>,
    /// True when none of the project's runs is planned, because its text
    /// could not be: the part is the blank and the drawing, and no more.
    pub bare: bool,
    /// How many runs the project's text has, planned or not.
    pub runs: usize,
    /// Which of the part's shapes is the finished part, once it is made.
    pub finished: Option<usize>,
    /// Which reading of the project's text the part is. The part with its
    /// program written again, or with its finished part put in, is the
    /// same reading.
    pub reading: u64,
}

/// A new reading of a project's text.
pub(crate) fn reading() -> u64 {
    static READINGS: AtomicU64 = AtomicU64::new(0);
    READINGS.fetch_add(1, Ordering::Relaxed)
}

fn at(p: P3) -> [f32; 3] {
    [p.x as f32, p.y as f32, p.z as f32]
}

fn dir(v: V3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}

fn push_segment(shape: &mut Shape, a: P3, b: P3) {
    for p in [a, b] {
        let p = at(p);
        shape.indices.push(shape.vertices.len() as u32);
        shape.vertices.push([p[0], p[1], p[2], 0.0, 0.0, 0.0]);
    }
}

fn to_part_dir(setup: &Setup, v: V3) -> V3 {
    match &setup.turned {
        Some(t) => t.on_part(v),
        None => v,
    }
}

fn to_part_point(setup: &Setup, p_machine: P3) -> P3 {
    P3::ORIGIN + to_part_dir(setup, p_machine - setup.sits)
}

/// Builds a dashed line shape for a machine's rotary axis in the part's
/// frame, plus its `through` pivot cross, `0°` reference tick, and
/// `[min°, max°]` angular sweep arc.
fn rotary_shape(machine: &Machine, setup: &Setup, centre: [f32; 3], reach: f32) -> Option<Shape> {
    let (axis_m, through_m, min_deg, max_deg) =
        machine.joints.iter().find_map(|joint| match joint {
            Joint::Rotary {
                axis,
                through,
                min,
                max,
                ..
            } => Some((*axis, *through, *min, *max)),
            Joint::Linear { .. } => None,
        })?;
    let axis = to_part_dir(setup, axis_m);
    let through = to_part_point(setup, through_m);
    let spindle = to_part_dir(setup, machine.spindle);
    let mid = P3::new(centre[0] as f64, centre[1] as f64, centre[2] as f64);
    let along = (mid - through).dot(axis);
    let anchor = through + axis * along;
    let span = f64::from(reach).max(10.0) * 1.35;
    let dashes = 14usize;
    let step = (2.0 * span) / (dashes as f64);
    let mut shape = Shape {
        lines: true,
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    for i in 0..dashes {
        let t0 = -span + i as f64 * step;
        let t1 = t0 + step * 0.62;
        push_segment(&mut shape, anchor + axis * t0, anchor + axis * t1);
    }
    // Perpendicular basis for the 0° reference tick and angular travel arc.
    let perp = spindle - axis * spindle.dot(axis);
    if perp.length() > 1e-6 {
        let zero_dir = perp * (1.0 / perp.length());
        let side_dir = axis.cross(zero_dir);
        let arc_r = f64::from(reach).max(10.0) * 0.28;
        // 0° reference tick from axis outward.
        push_segment(&mut shape, anchor, anchor + zero_dir * (arc_r * 1.25));
        // Angular sweep arc from min_deg to max_deg.
        let sweep = (max_deg - min_deg).clamp(1.0, 360.0);
        let steps = ((sweep / 8.0).ceil() as usize).clamp(8, 64);
        let mut prev: Option<P3> = None;
        for i in 0..=steps {
            let rad = (min_deg + sweep * (i as f64 / steps as f64)).to_radians();
            let dir_pt = zero_dir * rad.pcos() + side_dir * rad.psin();
            let pt = anchor + dir_pt * arc_r;
            if let Some(p0) = prev {
                push_segment(&mut shape, p0, pt);
            }
            prev = Some(pt);
        }
        // Short radial stop ticks at min° and max°.
        for deg in [min_deg, max_deg] {
            let rad = deg.to_radians();
            let dir_pt = zero_dir * rad.pcos() + side_dir * rad.psin();
            push_segment(
                &mut shape,
                anchor + dir_pt * (arc_r * 0.82),
                anchor + dir_pt * (arc_r * 1.12),
            );
        }
        // Pivot crosshair at the declared `through` point.
        let mark = f64::from(reach).max(10.0) * 0.10;
        for u in [axis, zero_dir, side_dir] {
            push_segment(&mut shape, through + u * (-mark), through + u * mark);
        }
    }
    Some(shape)
}

/// Builds the machine's linear travel envelope box and machine zero origin +
/// axis stroke lines in the part's frame.
fn machine_shapes(machine: &Machine, setup: &Setup, reach: f32) -> Option<(Shape, Shape)> {
    let mut slides: Vec<(V3, f64, f64)> = Vec::new();
    for joint in &machine.joints {
        if let Joint::Linear {
            carries,
            direction,
            min,
            max,
            ..
        } = joint
        {
            let dir_m = match carries {
                Carried::Tool => *direction,
                Carried::Part => -*direction,
            };
            slides.push((to_part_dir(setup, dir_m), *min, *max));
        }
    }
    if slides.len() != 3 {
        return None;
    }
    let origin = to_part_point(setup, P3::ORIGIN);
    let [(d0, min0, max0), (d1, min1, max1), (d2, min2, max2)] = [slides[0], slides[1], slides[2]];
    let corner = |a: f64, b: f64, c: f64| origin + d0 * a + d1 * b + d2 * c;
    let mut envelope = Shape {
        lines: true,
        vertices: Vec::with_capacity(24),
        indices: Vec::with_capacity(24),
    };
    let xs = [min0, max0];
    let ys = [min1, max1];
    let zs = [min2, max2];
    for &y in &ys {
        for &z in &zs {
            push_segment(&mut envelope, corner(min0, y, z), corner(max0, y, z));
        }
    }
    for &x in &xs {
        for &z in &zs {
            push_segment(&mut envelope, corner(x, min1, z), corner(x, max1, z));
        }
    }
    for &x in &xs {
        for &y in &ys {
            push_segment(&mut envelope, corner(x, y, min2), corner(x, y, max2));
        }
    }

    let mut zero_axes = Shape {
        lines: true,
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    let tick = (f64::from(reach) * 0.12).clamp(4.0, 20.0);
    // Bold crosshair at machine zero (0, 0, 0).
    for (dir_p, _, _) in &slides {
        push_segment(
            &mut zero_axes,
            origin + *dir_p * (-tick),
            origin + *dir_p * tick,
        );
    }
    // Linear stroke lines through machine zero with min/max stop ticks.
    for (idx, (dir_p, min, max)) in slides.iter().enumerate() {
        let p_min = origin + *dir_p * *min;
        let p_max = origin + *dir_p * *max;
        push_segment(&mut zero_axes, p_min, p_max);
        let perp = slides[(idx + 1) % 3].0;
        let cap = tick * 0.6;
        for end in [p_min, p_max] {
            push_segment(&mut zero_axes, end + perp * (-cap), end + perp * cap);
        }
    }
    Some((envelope, zero_axes))
}

/// Builds a 1-2-5 spaced XY reference grid lying on `z = z_floor`, sized
/// around `centre` and `reach` in the part's frame.
fn reference_grid(centre: [f32; 3], reach: f32, z_floor: f32) -> Shape {
    let half_target = f64::from(reach.max(1.0)) * 1.5;
    let raw_step = (half_target / 6.0).max(1e-3);
    let mut base = 1.0_f64;
    while base * 10.0 <= raw_step {
        base *= 10.0;
    }
    while base > raw_step {
        base *= 0.1;
    }
    let norm = raw_step / base;
    let step = if norm <= 1.5 {
        base
    } else if norm <= 3.5 {
        2.0 * base
    } else if norm <= 7.5 {
        5.0 * base
    } else {
        10.0 * base
    };
    let count = ((half_target / step).ceil() as i32).clamp(4, 16);
    let cx = (f64::from(centre[0]) / step).round() * step;
    let cy = (f64::from(centre[1]) / step).round() * step;
    let half = f64::from(count) * step;
    let z = f64::from(z_floor);
    let lines = (count * 2 + 1) as usize * 2;
    let mut shape = Shape {
        lines: true,
        vertices: Vec::with_capacity(lines * 2),
        indices: Vec::with_capacity(lines * 2),
    };
    for i in -count..=count {
        let off = f64::from(i) * step;
        push_segment(
            &mut shape,
            P3::new(cx - half, cy + off, z),
            P3::new(cx + half, cy + off, z),
        );
        push_segment(
            &mut shape,
            P3::new(cx + off, cy - half, z),
            P3::new(cx + off, cy + half, z),
        );
    }
    shape
}

/// For each statement of `project`, the tool/surface normal in the part's
/// frame that `normal` view aligns to, when the statement has one.
fn normals(project: &Project) -> Vec<Option<[f32; 3]>> {
    let frame_normal = |frame: usize| project.frames.get(frame).map(|f| dir(f.normal));
    let curve_normal = |curve: usize| frame_normal(project.curves.get(curve)?.frame);
    let surface_normal = |surface: usize| curve_normal(project.surfaces.get(surface)?.curve);
    project
        .statements
        .iter()
        .map(|placed| match placed.line {
            Line::Frame => frame_normal(placed.index),
            Line::Curve => curve_normal(placed.index),
            Line::Surface => surface_normal(placed.index),
            Line::Setup => project
                .setups
                .get(placed.index)
                .map(|s| dir(s.turned.map_or(V3::Z, |t| t.on_part(V3::Z)))),
            Line::Run => {
                let run = project.runs.get(placed.index)?;
                run.cut
                    .surface()
                    .and_then(surface_normal)
                    .or_else(|| run.cut.holes().first().copied().and_then(curve_normal))
            }
            _ => None,
        })
        .collect()
}

/// The stock's surface as a shape.
pub fn surface(stock: &Stock) -> Shape {
    shape(stock.surface())
}

/// A closed surface, as `bedev-stock` draws one, as a shape.
pub fn shape(surface: Surface) -> Shape {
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

impl Stage {
    /// True when a playhead is on the stage's run.
    pub fn plays(&self, head: &Playhead) -> bool {
        let played = self.played.as_ref();
        played.is_some_and(|played| Arc::ptr_eq(played, &head.of))
    }
}

impl Part {
    /// The view of a project whose runs are planned: `blank` is its stock
    /// before any run, `planned` holds one path for each run. `text` is what the project was read
    /// from.
    #[cfg(test)]
    pub fn of(
        name: String,
        text: &str,
        project: &Project,
        blank: &Stock,
        planned: &[Planned],
    ) -> Part {
        let shapes: Vec<_> = planned
            .iter()
            .map(|run| Arc::new(surface(&run.after)))
            .collect();
        Self::update(name, text, project, blank, planned, &shapes, None)
    }

    /// The view of a project whose runs are planned: `blank` is its stock
    /// before any run, `planned` holds one path for each run. `text` is
    /// what the project was read from. The shapes `prior` says are still
    /// what they were are reused, so unchanged meshes are neither extracted
    /// nor sent to the graphics card again. `left` holds the surface of the
    /// stock each other run left, in the runs' order.
    pub fn update(
        name: String,
        text: &str,
        project: &Project,
        blank: &Stock,
        planned: &[Planned],
        left: &[Arc<Shape>],
        prior: Option<Prior<'_>>,
    ) -> Part {
        let mut left = left.iter();
        let blank_shape = prior
            .filter(|p| p.same_stock)
            .and_then(|p| p.part.shapes.0.first().cloned())
            .unwrap_or_else(|| Arc::new(surface(blank)));
        let mut shapes = vec![blank_shape];
        let mut stages = vec![Stage {
            label: words::part::BLANK.to_string(),
            drawn: vec![(0, Paint::Stock)],
            ..Stage::default()
        }];
        let several = project.setups.len() > 1;
        // The program is written first, for a run is played in the time
        // the core says it takes there.
        let loaded = program::load_machine(std::path::Path::new(&name), project);
        let (machine, program) = match loaded {
            Ok(machine) => {
                let program = Program::emit(&machine, project, planned);
                (Some(Arc::new(machine)), program)
            }
            Err(why) => (None, Err(why)),
        };
        let time_of = |run: usize| program.as_ref().ok()?.step_times_of(run);
        let mut before = blank;
        for (index, (run, planned)) in project.runs.iter().zip(planned).enumerate() {
            let (word, cuts) = (run.cut.word(), project.cut_names(&run.cut));
            let first = shapes.len();
            let kept = prior.filter(|p| index < p.kept_runs);
            let reused = kept.and_then(|p| p.part.shapes.0.get(first..first + 3));
            if let Some(kept) = reused {
                shapes.extend(kept.iter().cloned());
            } else {
                let made = left.next().cloned();
                shapes.push(made.unwrap_or_else(|| Arc::new(surface(&planned.after))));
                shapes.push(Arc::new(moves(&planned.path, true)));
                shapes.push(Arc::new(moves(&planned.path, false)));
            }
            // A run that is what it was and takes what it did is played
            // as it was, so what was made to play it is kept.
            let time = time_of(index);
            let was = kept.and_then(|p| p.part.stages.get(index + 1)?.played.clone());
            let was = was.filter(|was| was.time() == time);
            let tool = &project.tools[run.tool].tool;
            stages.push(Stage {
                label: format!("{word} {cuts}"),
                drawn: vec![
                    (first, Paint::Stock),
                    (first + 1, Paint::Cuts),
                    (first + 2, Paint::Repositions),
                ],
                played: Some(
                    was.unwrap_or_else(|| Arc::new(Played::of(&planned.path, tool, before, time))),
                ),
                // The tools' shapes are made after the drawing's.
                tool: Vec::new(),
                rotary: None,
                machine_box: None,
                machine_zero: None,
                machine_hold: 0.0,
                fixtures: Vec::new(),
                held: turned(&project.setups[run.setup]),
                setup: several.then(|| project.setups[run.setup].name.clone()),
            });
            before = &planned.after;
        }

        let stocks = shapes.len();
        let every = || shapes[..stocks].iter().flat_map(|s| &s.vertices);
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

        // The drawing's shapes stand after the stock's and the paths'. One
        // that is what it was is the shape it was, so the graphics card
        // keeps it.
        let mut items = Vec::new();
        for (at, made) in drawing::made(project, reach).into_iter().enumerate() {
            let was = |shape: Option<usize>| {
                let part = prior?.part;
                part.shapes.0.get(shape?)
            };
            let drew = prior.and_then(|p| p.part.drawing.items.get(at));
            let mut keep = |shape: Shape, was: Option<&Arc<Shape>>| {
                shapes.push(match was {
                    Some(was) if **was == shape => was.clone(),
                    _ => Arc::new(shape),
                });
                shapes.len() - 1
            };
            let lines = keep(made.lines, was(drew.map(|item| item.lines)));
            let faces = made
                .faces
                .map(|faces| keep(faces, was(drew.and_then(|item| item.faces))));
            if let Some(statement) = project.statement(made.line, made.index) {
                items.push(Item {
                    statement,
                    lines,
                    faces,
                    always: made.always,
                    cut: made.cut,
                    hole: made
                        .walls_of
                        .and_then(|curve| project.statement(Line::Curve, curve)),
                });
            }
        }
        let drawing = Drawing {
            lit: drawing::lit(project, &items),
            brings: drawing::brings(project, &items),
            reach: shapes[stocks..]
                .iter()
                .flat_map(|s| &s.vertices)
                .map(|v| (0..3).map(|a| (v[a] - centre[a]).powi(2)).sum::<f32>())
                .fold(reach * reach, f32::max)
                .sqrt(),
            items,
        };

        let z_floor = shapes
            .first()
            .and_then(|s| s.vertices.iter().map(|v| v[2]).reduce(f32::min))
            .unwrap_or(0.0);
        // The tools' shapes stand after the drawing's, and then the one
        // segment. Each that is what it was is the shape it was.
        let mut keep = |shape: Shape, was: Option<usize>| {
            let was = was.and_then(|was| prior?.part.shapes.0.get(was));
            shapes.push(match was {
                Some(was) if **was == shape => was.clone(),
                _ => Arc::new(shape),
            });
            shapes.len() - 1
        };
        let mut tallest: f32 = 0.0;
        let mut tools = Vec::new();
        for (at, named) in project.tools.iter().enumerate() {
            let was = prior.and_then(|p| p.part.tools.get(at));
            let mut parts = Vec::new();
            for (of, shape) in Of::ALL.into_iter().zip(revolved::shapes(&named.tool)) {
                let Some(shape) = shape else { continue };
                let far = |v: &[f32; 6]| v[..3].iter().map(|c| c * c).sum::<f32>().sqrt();
                tallest = shape.vertices.iter().map(far).fold(tallest, f32::max);
                let paint = Paint::Tool(of);
                let was = was.and_then(|was| was.iter().find(|(_, part)| *part == paint));
                parts.push((keep(shape, was.map(|(shape, _)| *shape)), paint));
            }
            tools.push(parts);
        }
        for (run, stage) in project.runs.iter().zip(stages.iter_mut().skip(1)) {
            stage.tool = tools[run.tool].clone();
        }
        let segment = keep(revolved::segment(), prior.map(|p| p.part.segment));
        let marker = keep(revolved::marker(), prior.map(|p| p.part.marker));
        let grid = Some(keep(
            reference_grid(centre, reach, z_floor),
            prior.and_then(|p| p.part.grid),
        ));
        let mut hold = drawing.reach.max(reach + tallest);
        // The fixtures' shapes stand after those: for each its faces and
        // then its edges.
        let mut fixtures = Vec::new();
        for (at, held) in fixtures::held(project).into_iter().enumerate() {
            let was = prior.and_then(|p| p.part.fixtures.get(at));
            let (faces, edges) = fixtures::shapes(&held.solid);
            let far = |v: &[f32; 6]| {
                let off = (0..3).map(|a| (v[a] - centre[a]).powi(2));
                off.sum::<f32>().sqrt()
            };
            hold = edges.vertices.iter().map(far).fold(hold, f32::max);
            fixtures.push(Stood {
                setup: held.setup,
                statement: held.statement,
                faces: keep(faces, was.map(|was| was.faces)),
                edges: keep(edges, was.map(|was| was.edges)),
            });
        }
        let of_setup = |setup: usize| -> Vec<usize> {
            let all = fixtures.iter().enumerate();
            all.filter(|(_, stood)| stood.setup == setup)
                .map(|(at, _)| at)
                .collect()
        };
        stages[0].fixtures = of_setup(project.runs.first().map_or(0, |run| run.setup));
        for (run, stage) in project.runs.iter().zip(stages.iter_mut().skip(1)) {
            stage.fixtures = of_setup(run.setup);
        }
        if let Some(machine) = &machine {
            let dist = |shape: &Shape| -> f32 {
                shape
                    .vertices
                    .iter()
                    .map(|v| {
                        (0..3)
                            .map(|a| (v[a] - centre[a]).powi(2))
                            .sum::<f32>()
                            .sqrt()
                    })
                    .fold(0.0_f32, f32::max)
            };
            #[derive(Clone, Copy)]
            struct SetupMachine {
                rotary: Option<usize>,
                envelope: Option<usize>,
                zero: Option<usize>,
                hold: f32,
            }
            // Build rotary axis and linear envelope shapes per setup.
            let mut setup_shapes: Vec<SetupMachine> = Vec::with_capacity(project.setups.len());
            for setup in &project.setups {
                let rotary = rotary_shape(machine, setup, centre, reach).map(|shape| {
                    hold = hold.max(dist(&shape));
                    shapes.push(Arc::new(shape));
                    shapes.len() - 1
                });
                let (envelope, zero, m_hold) = match machine_shapes(machine, setup, reach) {
                    Some((env, zero)) => {
                        let m_hold = dist(&env).max(dist(&zero));
                        shapes.push(Arc::new(env));
                        let box_id = shapes.len() - 1;
                        shapes.push(Arc::new(zero));
                        let zero_id = shapes.len() - 1;
                        (Some(box_id), Some(zero_id), m_hold)
                    }
                    None => (None, None, 0.0),
                };
                setup_shapes.push(SetupMachine {
                    rotary,
                    envelope,
                    zero,
                    hold: m_hold,
                });
            }
            if let Some(&m) = setup_shapes.first() {
                stages[0].rotary = m.rotary;
                stages[0].machine_box = m.envelope;
                stages[0].machine_zero = m.zero;
                stages[0].machine_hold = m.hold;
            }
            for (run, stage) in project.runs.iter().zip(stages.iter_mut().skip(1)) {
                if let Some(&m) = setup_shapes.get(run.setup) {
                    stage.rotary = m.rotary;
                    stage.machine_box = m.envelope;
                    stage.machine_zero = m.zero;
                    stage.machine_hold = m.hold;
                }
            }
        }
        let mut outline = outline::entries(project, &stages);
        facts::tell(&mut outline, project, machine.as_deref());
        Part {
            hold,
            tools,
            segment,
            marker,
            grid,
            fixtures,
            program,
            machine,
            text: Numbered::of(text.to_string()),
            project: Arc::new(project.clone()),
            name,
            shapes: Arc::new(Shapes(shapes)),
            outline,
            stages,
            drawing,
            normals: normals(project),
            centre,
            reach,
            bare: false,
            runs: project.runs.len(),
            finished: None,
            reading: reading(),
        }
    }

    /// This part with another program, and all else what it is: its
    /// shapes, stages and paths are the same ones, but that a run the
    /// program gives another time is played by that time.
    pub fn with_program(
        &self,
        program: Result<Program, NoProgram>,
        machine: Option<Arc<Machine>>,
    ) -> Part {
        let mut part = self.with(program, machine, self.shapes.clone(), self.finished);
        // A run the new program gives another time is played by it.
        for (run, stage) in part.stages.iter_mut().skip(1).enumerate() {
            let time = part.program.as_ref().ok();
            let time = time.and_then(|p| p.step_times_of(run));
            if let Some(played) = stage.played.as_mut().filter(|p| p.time() != time) {
                *played = Arc::new(played.retimed(time));
            }
        }
        part
    }

    /// This part with the finished part's shape after its own, and all
    /// else what it is.
    pub fn with_finished(&self, finished: Arc<Shape>) -> Part {
        let mut shapes = self.shapes.0.clone();
        shapes.push(finished);
        let program = match &self.program {
            Ok(program) => Ok(program.clone()),
            Err(why) => Err(why.again()),
        };
        let at = shapes.len() - 1;
        self.with(
            program,
            self.machine.clone(),
            Arc::new(Shapes(shapes)),
            Some(at),
        )
    }

    /// True when `self` is `other` with the finished part put in.
    pub fn finishes(&self, other: &Part) -> bool {
        self.reading == other.reading && self.finished.is_some() && other.finished.is_none()
    }

    fn with(
        &self,
        program: Result<Program, NoProgram>,
        machine: Option<Arc<Machine>>,
        shapes: Arc<Shapes>,
        finished: Option<usize>,
    ) -> Part {
        Part {
            name: self.name.clone(),
            text: self.text.clone(),
            project: self.project.clone(),
            program,
            machine,
            shapes,
            stages: self.stages.clone(),
            outline: self.outline.clone(),
            drawing: self.drawing.clone(),
            normals: self.normals.clone(),
            centre: self.centre,
            reach: self.reach,
            hold: self.hold,
            tools: self.tools.clone(),
            segment: self.segment,
            marker: self.marker,
            grid: self.grid,
            fixtures: self.fixtures.clone(),
            bare: self.bare,
            runs: self.runs,
            finished,
            reading: self.reading,
        }
    }

    /// The view of a project whose text reads and whose runs could not be
    /// planned: the blank, when it could be made, and the drawing. No run
    /// has a stage or a program, and with no blank there is nothing to
    /// draw.
    pub fn bare(name: String, text: &str, project: &Project, blank: Option<&Stock>) -> Part {
        let mut part = match blank {
            Some(blank) => Self::update(name, text, project, blank, &[], &[], None),
            None => Part {
                machine: program::load_machine(std::path::Path::new(&name), project)
                    .ok()
                    .map(Arc::new),
                name,
                text: Numbered::of(text.to_string()),
                project: Arc::new(project.clone()),
                program: Err(NoProgram::Unplanned),
                shapes: Arc::new(Shapes(vec![
                    Arc::new(revolved::segment()),
                    Arc::new(revolved::marker()),
                ])),
                stages: Vec::new(),
                outline: Vec::new(),
                drawing: Drawing::default(),
                normals: normals(project),
                centre: [0.0; 3],
                reach: 1.0,
                hold: 1.0,
                tools: Vec::new(),
                segment: 0,
                marker: 1,
                grid: None,
                fixtures: Vec::new(),
                bare: true,
                runs: project.runs.len(),
                finished: None,
                reading: reading(),
            },
        };
        part.outline = outline::unplanned(project);
        facts::tell(&mut part.outline, project, part.machine.as_deref());
        // The stock still shows the blank, where there is one.
        if blank.is_some() {
            for entry in &mut part.outline {
                if entry.placed.line == bedev_project::Line::Stock {
                    entry.stage = Some(0);
                }
            }
        }
        part.program = Err(NoProgram::Unplanned);
        part.bare = true;
        part
    }
}

/// How many pixels the cursor may move with the button down and still have
/// pressed where it began. Farther, and it is dragging the eye.
const STILL: f32 = 4.0;

/// How far from the place it marks each end of a marker is, in pixels.
const MARKER: f32 = 11.0;

/// Pointer drag, hover and synced camera state kept by the 3D shader widget.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// Current camera pose (kept in sync with `Showing::aim` via `epoch`).
    pub aim: Aim,
    /// Which external update of `aim` we last adopted.
    epoch: u64,
    /// Where the cursor was when it last dragged the eye, or when the
    /// button went down.
    held: Option<Point>,
    /// Where a left-button press went down, until the cursor drags the eye.
    pressed: Option<Point>,
    /// True when Shift was held as the left button went down: a press
    /// chooses alongside what is chosen, and a drag pans.
    also: bool,
    /// True when the active drag pans instead of orbiting.
    panning: bool,
    /// Latest keyboard modifiers seen by the view.
    modifiers: keyboard::Modifiers,
    /// How large the view was last reported to the window to be.
    size: Size,
    /// Last hover state reported to the window.
    hover: Option<Hover>,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            aim: Aim::default(),
            epoch: 0,
            held: None,
            pressed: None,
            also: false,
            panning: false,
            modifiers: keyboard::Modifiers::empty(),
            size: Size::ZERO,
            hover: None,
        }
    }
}

impl Camera {
    #[cfg(test)]
    fn eye(&self, centre: [f32; 3], reach: f32, hold: f32, wide: f32, held: Matrix) -> Eye {
        self.aim.eye(centre, reach, hold, wide, held)
    }

    fn sync(&mut self, aim: Aim, epoch: u64) {
        if self.epoch != epoch {
            self.aim = aim;
            self.epoch = epoch;
        }
    }

    fn drag(&mut self, from: Point, to: Point, size: Size) {
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        if self.panning {
            self.aim.pan_by(dx, dy, size);
        } else {
            self.aim.orbit(dx, dy);
        }
    }

    /// Left button went down with the cursor here (orbit / pick).
    pub(crate) fn press(&mut self, at: Option<Point>) {
        self.held = at;
        self.pressed = at;
        self.panning = false;
        self.also = false;
    }

    /// Left button went down with Shift held and the cursor here: a press
    /// chooses alongside what is chosen, and a drag pans.
    fn press_also(&mut self, at: Option<Point>) {
        self.press(at);
        self.panning = at.is_some();
        self.also = at.is_some();
    }

    /// Pan drag started (middle or right button).
    pub(crate) fn start_pan(&mut self, at: Option<Point>) {
        self.held = at;
        self.pressed = None;
        self.panning = at.is_some();
        self.also = false;
    }

    /// The cursor moved to here. With a button down it orbits or pans once
    /// it is more than [`STILL`] from a left-button press. True when the
    /// eye moved or entered a drag.
    pub(crate) fn moved(&mut self, to: Point, size: Size) -> bool {
        let Some(from) = self.held else {
            return false;
        };
        if self.pressed.is_some_and(|at| at.distance(to) <= STILL) {
            return false;
        }
        // An orbit drag starts from where the cursor left the press, so it
        // does not jump. A pan drag starts immediately.
        if self.pressed.take().is_none() {
            self.drag(from, to, size);
        }
        self.held = Some(to);
        true
    }

    /// Left button came up. Where it went down, if the cursor has not
    /// dragged the eye since: that is a press.
    pub(crate) fn release(&mut self) -> Option<Point> {
        self.held = None;
        self.panning = false;
        self.also = false;
        self.pressed.take()
    }

    pub(crate) fn stop_pan(&mut self) {
        self.held = None;
        self.pressed = None;
        self.panning = false;
        self.also = false;
    }

    /// True while actively dragging (orbiting or panning).
    pub(crate) fn dragging(&self) -> bool {
        self.held.is_some() && self.pressed.is_none()
    }
}

/// The shader program of a view showing one stage of a part.
pub struct Showing<'a, Message> {
    pub part: &'a Part,
    /// The part's shapes, and after them the blocks of `ladder` that are
    /// handed to the graphics card. With the stage's stock coloured, its
    /// shape stands between them.
    pub shapes: &'a Arc<Shapes>,
    /// The stock coloured by how far it stands off the finished part
    /// whose shape is among `shapes`, when one is, and whether it is the
    /// stock of this stage: one that is not is not drawn.
    pub leftover: Option<(&'a Coloured, bool)>,
    /// How far each surface and hole is done, while the part is shown as
    /// its to-do list: each is drawn in the colour of that, on the
    /// finished part.
    pub todo: Option<&'a Todo>,
    /// The finished part in the order of its surfaces, whose shape is
    /// among `shapes` where the stock coloured would be, when it is.
    pub faced: Option<&'a Faced>,
    /// The tool that does not fit a hole, and where it stands, when one
    /// is shown. Its shapes are among `shapes`, after the stock coloured.
    pub misfit: Option<&'a Standing>,
    /// Which of the part's stages.
    pub stage: usize,
    /// Where along the stage's run the view is looking.
    pub head: Option<&'a Playhead>,
    /// The rungs made of that run's ladder.
    pub ladder: Option<&'a Ladder>,
    /// Which statement of the part's outline is chosen, if one is.
    pub chosen: Option<usize>,
    /// The statements of the part's outline chosen alongside it.
    pub also: Vec<usize>,
    /// Camera pose owned by the window, and its update counter.
    pub aim: Aim,
    pub aim_epoch: u64,
    /// Which layers of the 3D scene are shown.
    pub layers: Layers,
    /// True while the outline's geometry is open, when every frame and
    /// curve is drawn.
    pub geometry: bool,
    /// The place that is marked, if one is.
    pub marked: Option<P3>,
    pub palette: Palette,
    /// MSAA sample count for the 3D viewport (1 or 4).
    pub samples: u32,
    /// What a press on the 3D view says: the statement of the outline it
    /// chooses, or `None` when empty background is clicked.
    pub choose: fn(Option<usize>) -> Message,
    /// What a press on the 3D view with Shift held says: the statement of
    /// the outline it chooses alongside what is chosen.
    pub choose_also: fn(usize) -> Message,
    /// Camera movement and hover updates reported back to the window.
    pub view: fn(views::Act) -> Message,
}

impl<Message> Showing<'_, Message> {
    fn active_aim(&self, camera: &Camera) -> Aim {
        if camera.epoch == self.aim_epoch {
            camera.aim
        } else {
            self.aim
        }
    }

    /// Every statement chosen, the chosen one first.
    fn every_chosen(&self) -> Vec<usize> {
        let also = self.also.iter().copied();
        self.chosen.into_iter().chain(also).collect()
    }

    /// The fixtures as a frame shows them: those of the setup the stage
    /// is cut in while their layer is shown, and whatever the layer or
    /// the stage the one that is chosen and those of a setup that is.
    /// Each is its faces, seen through, and then its edges, which are
    /// lit on the one that is chosen.
    fn fixtures(&self) -> Vec<Drawn> {
        let part = self.part;
        let chosen = self.every_chosen();
        let is = |at: usize, line: Line| {
            let entry = part.outline.get(at);
            entry.is_some_and(|entry| entry.placed.line == line)
        };
        let setups: Vec<usize> = chosen
            .iter()
            .filter(|&&at| is(at, Line::Setup))
            .map(|&at| part.outline[at].placed.index)
            .collect();
        let of_stage = part.stages.get(self.stage).filter(|_| self.layers.fixtures);
        let of_stage = of_stage.map_or(&[][..], |stage| &stage.fixtures);
        let mut drawn = Vec::new();
        for (at, stood) in part.fixtures.iter().enumerate() {
            let lit = stood.statement.is_some_and(|at| chosen.contains(&at));
            if lit || setups.contains(&stood.setup) || of_stage.contains(&at) {
                drawn.push(self.one(stood.faces, Paint::Holds));
                drawn.push(self.one(stood.edges, Paint::HoldsEdge(lit)));
            }
        }
        drawn
    }

    fn machine_chosen(&self) -> bool {
        self.chosen
            .and_then(|at| self.part.outline.get(at))
            .is_some_and(|e| e.placed.line == Line::Machine)
    }

    fn eye(&self, camera: &Camera, bounds: Rectangle) -> Eye {
        // A view with no height shows nothing, whatever the eye.
        let wide = if bounds.height > 0.0 && bounds.width > 0.0 {
            bounds.width / bounds.height
        } else {
            1.0
        };
        let part = self.part;
        let stage = part.stages.get(self.stage);
        let held = stage.map_or(PLACED, |stage| stage.held);
        let hold = if self.machine_chosen() {
            part.hold.max(stage.map_or(0.0, |s| s.machine_hold))
        } else {
            part.hold
        };
        self.active_aim(camera)
            .eye(part.centre, part.reach, hold, wide, held)
    }

    /// Which item of the drawing stands at a point of the window, the view
    /// standing in `bounds`: a face only where the finished part is.
    fn at(&self, camera: &Camera, bounds: Rectangle, point: Point) -> Option<usize> {
        if !self.layers.drawing {
            return None;
        }
        let drawing = &self.part.drawing;
        let chosen = self.every_chosen();
        drawing.pick(
            &self.part.shapes.0,
            &self.eye(camera, bounds),
            [bounds.width, bounds.height],
            [point.x - bounds.x, point.y - bounds.y],
            |item| drawing.shown(item, &chosen, self.geometry),
            |p| self.part.project.finished(p),
        )
    }

    /// Which item of the drawing the cursor is on, when it is not dragging
    /// the eye.
    fn hovered(&self, camera: &Camera, bounds: Rectangle, cursor: mouse::Cursor) -> Option<usize> {
        if camera.dragging() {
            return None;
        }
        self.at(camera, bounds, cursor.position_over(bounds)?)
    }

    /// The finished part's shape, when it is made and its layer is on,
    /// or the part is shown as its to-do list.
    fn finished(&self) -> Option<usize> {
        let shown = self.todo.is_some() || self.layers.get(views::Layer::Finished);
        self.part.finished.filter(|_| shown)
    }

    /// True while the part is shown as its to-do list and nothing is
    /// chosen: then no path and no tool is drawn, and the stock is what
    /// the stage's run left.
    fn listing(&self) -> bool {
        self.todo.is_some() && self.chosen.is_none() && self.also.is_empty()
    }

    /// How the stock is painted: seen through while the finished part is
    /// drawn inside it.
    fn stock(&self) -> Paint {
        match self.finished() {
            Some(_) => Paint::Glass,
            None => Paint::Stock,
        }
    }

    /// Where among the shapes the first block of the ladder is: after
    /// the part's, the stock coloured and the tool that does not fit,
    /// when they are among them.
    fn blocks_from(&self) -> usize {
        self.misfit_from() + self.misfit.map_or(0, |(tool, _)| tool.0.len())
    }

    /// Where among the shapes the first of the tool that does not fit is.
    fn misfit_from(&self) -> usize {
        self.part.shapes.0.len() + usize::from(self.leftover.is_some() || self.faced.is_some())
    }

    /// The tool that does not fit a hole, standing at it.
    fn misfits(&self) -> Vec<Drawn> {
        let Some((tool, placed)) = self.misfit else {
            return Vec::new();
        };
        let parts = tool.0.iter().enumerate();
        parts
            .map(|(at, (_, paint))| Drawn {
                placed: *placed,
                ..self.one(self.misfit_from() + at, *paint)
            })
            .collect()
    }

    /// A stage's stock, whole, as a frame shows it: coloured by how far
    /// it stands off the finished part when it is, a band at a time, and
    /// otherwise its shape in the stock's colour.
    fn whole(&self, shape: usize, drawn: &mut Vec<Drawn>) {
        let Some((coloured, true)) = self.leftover else {
            drawn.push(self.one(shape, self.stock()));
            return;
        };
        let shape = self.part.shapes.0.len();
        for band in Band::ALL {
            // What is at size is the stock still, seen through while the
            // finished part is shown inside it.
            let paint = match band {
                Band::AtSize => self.stock(),
                band => Paint::Off(band),
            };
            drawn.extend(coloured.of(band).map(|some| Drawn {
                some: Some(some),
                ..self.one(shape, paint)
            }));
        }
    }

    /// A shape of a stage as a frame shows it, all of it and where it is.
    fn one(&self, shape: usize, paint: Paint) -> Drawn {
        Drawn {
            shape,
            placed: PLACED,
            colour: paint.colour(&self.palette),
            through: false,
            width: paint.width(),
            some: None,
        }
    }

    /// A stage as a frame shows it with the playhead on its run: the
    /// stock as it is where the playhead is, and the run's path in two
    /// parts, the moves the tool has made and, faintly and through the
    /// stock, the ones to come.
    /// The frame's other shapes are added to `drawn`, and the stock is
    /// given when it is shown in blocks.
    fn played(&self, stage: &Stage, head: &Playhead, drawn: &mut Vec<Drawn>) -> Option<Blocks> {
        let done = head.of.done(head.at);
        // What is to come is mostly inside the stock still, so it is
        // drawn whatever stands before it.
        let faint = |mut one: Drawn| {
            one.colour[3] *= self.palette.to_come;
            one.through = true;
            one
        };
        let mut blocks = None;
        for (shape, paint) in &stage.drawn {
            let (shape, paint) = (*shape, *paint);
            let moves = match paint {
                Paint::Cuts if !self.layers.path => continue,
                Paint::Repositions if !self.layers.path => continue,
                Paint::Stock if !self.layers.stock => continue,
                Paint::Cuts => done.cuts,
                Paint::Repositions => done.repositions,
                Paint::Stock if head.ended() => {
                    self.whole(shape, drawn);
                    continue;
                }
                // The stock is the last rung at or before the playhead,
                // and before the first rung, or while none is made, the
                // stock the run began with.
                Paint::Stock => {
                    let rung = self
                        .ladder
                        .filter(|ladder| Arc::ptr_eq(&ladder.of, &head.of));
                    let held = self.shapes.0.len().saturating_sub(self.blocks_from());
                    match rung.and_then(|ladder| ladder.shown(head.at, held)) {
                        Some(rung) => {
                            blocks = Some(Blocks {
                                first: self.blocks_from(),
                                shown: rung.blocks.clone(),
                                colour: self.stock().colour(&self.palette),
                                after: drawn.len(),
                            });
                        }
                        None => {
                            let stock = self.stock();
                            drawn.extend(self.before().map(|shape| self.one(shape, stock)));
                        }
                    }
                    continue;
                }
                _ => {
                    drawn.push(self.one(shape, paint));
                    continue;
                }
            };
            let one = self.one(shape, paint);
            drawn.push(Drawn {
                some: Some([0, moves[0]]),
                ..one
            });
            drawn.push(faint(Drawn {
                some: Some([moves[1], u32::MAX]),
                ..one
            }));
        }
        // The move the tool is in the middle of is done as far as the
        // tool, and to come from there.
        if self.layers.path {
            if let (Some(([from, to], cuts)), Some(pose)) = (done.moving, head.of.pose(head.at)) {
                let paint = if cuts {
                    Paint::Cuts
                } else {
                    Paint::Repositions
                };
                let part = |from, to| Drawn {
                    placed: revolved::between(at(from), at(to)),
                    ..self.one(self.part.segment, paint)
                };
                drawn.push(part(from, pose.tip));
                drawn.push(faint(part(pose.tip, to)));
            }
        }
        blocks
    }

    /// The shape of the stock the stage's run began with: the stage
    /// before's.
    fn before(&self) -> Option<usize> {
        let before = self.part.stages.get(self.stage.checked_sub(1)?)?;
        let stock = before
            .drawn
            .iter()
            .find(|(_, paint)| *paint == Paint::Stock);
        stock.map(|(shape, _)| *shape)
    }

    /// The tool of a stage's run, standing where the playhead is.
    fn tool(&self, stage: &Stage, head: &Playhead) -> Vec<Drawn> {
        let Some(pose) = head.of.pose(head.at) else {
            return Vec::new();
        };
        let axis = [pose.axis.x as f32, pose.axis.y as f32, pose.axis.z as f32];
        let placed = revolved::standing(at(pose.tip), axis);
        let parts = stage.tool.iter();
        parts
            .map(|(shape, paint)| Drawn {
                placed,
                ..self.one(*shape, *paint)
            })
            .collect()
    }

    /// What marks a place, as a frame shows it from an eye: as large in
    /// the picture wherever it stands, and seen through everything.
    fn marker(&self, place: P3, eye: &Eye, bounds: Rectangle) -> Drawn {
        let place = at(place);
        let seen: f32 = (0..3).map(|k| eye.seen[k][2] * place[k]).sum::<f32>() + eye.seen[3][2];
        // One pixel of the picture is this long where the place is.
        let pixel = (-seen).max(eye.near) * (eye.fov / 2.0).tan() / (bounds.height / 2.0).max(1.0);
        Drawn {
            placed: revolved::marking(place, MARKER * pixel),
            through: true,
            ..self.one(self.part.marker, Paint::Marker)
        }
    }

    /// The drawing as a frame shows it, `hovered` being the item the cursor
    /// is on. Every item is drawn twice: first faintly whatever stands
    /// before it, so it shows through the stock, then in full where
    /// nothing hides it.
    fn drawn(&self, hovered: Option<usize>) -> Vec<Drawn> {
        let drawing = &self.part.drawing;
        let chosen = self.every_chosen();
        let lit = |item: usize| {
            chosen
                .iter()
                .filter_map(|chosen| drawing.lit.get(*chosen))
                .any(|lit| lit.contains(&item))
        };
        let regard = |item: usize| match (lit(item), hovered == Some(item)) {
            (true, _) => Regard::Chosen,
            (false, true) => Regard::Hovered,
            (false, false) if drawing.items[item].always && !drawing.items[item].cut => {
                Regard::Idle
            }
            (false, false) => Regard::Quiet,
        };
        let one = |shape: usize, paint: Paint, through: bool| {
            let mut colour = paint.colour(&self.palette);
            if through {
                colour[3] *= self.palette.hidden;
            }
            Drawn {
                shape,
                placed: PLACED,
                colour,
                through,
                width: paint.width(),
                some: None,
            }
        };
        // While the part is its to-do list, what a run may be pointed at
        // is in the colour of how far it is done, but for what is chosen.
        let did = |item: usize| {
            let done = self.todo?.done(drawing.items[item].statement)?;
            (regard(item) != Regard::Chosen).then_some(done)
        };
        let lines = |item: usize, through: bool| {
            let paint = match did(item) {
                Some(done) => Paint::Did(done, regard(item)),
                None => Paint::Drawn(regard(item)),
            };
            one(drawing.items[item].lines, paint, through)
        };
        let faces = |item: usize, through: bool| {
            let shape = drawing.items[item].faces?;
            // The finished part itself says how far a surface is done:
            // a face over it would hide that, but under the cursor.
            let over = regard(item) == Regard::Hovered;
            match did(item) {
                Some(_) if through || !over => None,
                _ => Some(one(shape, Paint::Faces(regard(item)), through)),
            }
        };
        // Only what is shown: the idle items, the quiet ones, then the
        // hovered one, then the chosen one.
        let mut order: Vec<usize> = (0..drawing.items.len())
            .filter(|item| drawing.shown(*item, &chosen, self.geometry))
            .collect();
        order.sort_by_key(|item| match regard(*item) {
            Regard::Idle => 0,
            Regard::Quiet => 1,
            Regard::Hovered => 2,
            Regard::Chosen => 3,
        });
        // Of lines that lie along each other the last drawn shows where
        // the stock hides them, and the first drawn where it does not.
        let mut drawn = Vec::new();
        drawn.extend(order.iter().filter_map(|item| faces(*item, true)));
        drawn.extend(order.iter().map(|item| lines(*item, true)));
        drawn.extend(order.iter().rev().map(|item| lines(*item, false)));
        drawn.extend(order.iter().filter_map(|item| faces(*item, false)));
        drawn
    }
}

impl<Message> shader::Program<Message> for Showing<'_, Message> {
    type State = Camera;
    type Primitive = Frame;

    fn update(
        &self,
        camera: &mut Camera,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        camera.sync(self.aim, self.aim_epoch);
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                camera.modifiers = *modifiers;
                None
            }
            Event::Window(iced::window::Event::RedrawRequested(_))
                if camera.size != bounds.size() && bounds.width > 0.0 && bounds.height > 0.0 =>
            {
                camera.size = bounds.size();
                Some(Action::publish((self.view)(views::Act::Sized(camera.size))))
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let over = cursor.position_over(bounds)?;
                if camera.modifiers.shift() {
                    camera.press_also(Some(over));
                } else {
                    camera.press(Some(over));
                }
                Some(Action::capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Middle | mouse::Button::Right,
            )) => {
                let over = cursor.position_over(bounds)?;
                camera.start_pan(Some(over));
                if camera.hover.take().is_some() {
                    Some(Action::publish((self.view)(views::Act::Hover(None))).and_capture())
                } else {
                    Some(Action::capture())
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                // A press on a drawing item chooses it; a press on empty
                // background clears the choice. With Shift held it is
                // chosen alongside what is, and a press on nothing does
                // nothing.
                let also = camera.also;
                let pressed = camera.release()?;
                let statement = self
                    .at(camera, bounds, pressed)
                    .and_then(|item| self.part.drawing.items.get(item))
                    .map(|item| item.statement);
                match (statement, also) {
                    (Some(statement), true) => Some(Action::publish((self.choose_also)(statement))),
                    (None, true) => None,
                    (statement, false) => Some(Action::publish((self.choose)(statement))),
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(
                mouse::Button::Middle | mouse::Button::Right,
            )) => {
                if camera.panning {
                    camera.stop_pan();
                }
                None
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if camera.held.is_some() {
                    return Some(if camera.moved(*position, bounds.size()) {
                        camera.hover = None;
                        Action::publish((self.view)(views::Act::Moved(camera.aim))).and_capture()
                    } else {
                        Action::capture()
                    });
                }
                let next = cursor.position_over(bounds).and_then(|pos| {
                    let item = self.at(camera, bounds, pos)?;
                    Some(Hover {
                        item,
                        at: Point::new(pos.x - bounds.x, pos.y - bounds.y),
                        size: bounds.size(),
                    })
                });
                let changed = match (camera.hover, next) {
                    (None, None) => false,
                    (Some(a), Some(b)) => a.item != b.item || a.at.distance(b.at) >= 2.0,
                    _ => true,
                };
                if changed {
                    camera.hover = next;
                    Some(Action::publish((self.view)(views::Act::Hover(next))))
                } else {
                    None
                }
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                if camera.hover.take().is_some() {
                    Some(Action::publish((self.view)(views::Act::Hover(None))))
                } else {
                    None
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                camera.aim.wheel(match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 40.0,
                });
                Some(Action::publish((self.view)(views::Act::Moved(camera.aim))).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, camera: &Camera, cursor: mouse::Cursor, bounds: Rectangle) -> Frame {
        let mut blocks = None;
        let mut drawn = Vec::new();
        let mut tool = Vec::new();
        if self.layers.grid {
            if let Some(shape) = self.part.grid {
                drawn.push(self.one(shape, Paint::Grid));
            }
        }
        // The finished part is drawn before the stock it shows through:
        // as the to-do list, once its triangles are in the order of
        // their surfaces, each surface's in the colour of how far it is
        // done, and what lies on no surface in its own.
        match (self.finished(), self.todo.zip(self.faced)) {
            (Some(_), Some((todo, faced))) => {
                let shape = self.part.shapes.0.len();
                let groups = faced.from.len().saturating_sub(1);
                for group in 0..groups {
                    let statement = faced.statements.get(group).copied().flatten();
                    let paint = match statement.and_then(|at| todo.done(at)) {
                        Some(done) => Paint::Done(done),
                        None => Paint::Finished,
                    };
                    drawn.extend(faced.of(group).map(|some| Drawn {
                        some: Some(some),
                        ..self.one(shape, paint)
                    }));
                }
            }
            (Some(shape), _) => drawn.push(self.one(shape, Paint::Finished)),
            (None, _) => {}
        }
        if let Some(stage) = self.part.stages.get(self.stage) {
            let listing = self.listing();
            match self.head.filter(|head| stage.plays(head) && !listing) {
                Some(head) => {
                    blocks = self.played(stage, head, &mut drawn);
                    // One tool is drawn at a time.
                    if self.layers.tool && self.misfit.is_none() {
                        tool = self.tool(stage, head);
                    }
                }
                None => {
                    let whole = stage.drawn.iter().filter(|(_, paint)| match paint {
                        Paint::Stock => self.layers.stock,
                        Paint::Cuts | Paint::Repositions => self.layers.path && !listing,
                        _ => true,
                    });
                    for (shape, paint) in whole {
                        match paint {
                            Paint::Stock => self.whole(*shape, &mut drawn),
                            _ => drawn.push(self.one(*shape, *paint)),
                        }
                    }
                }
            }
        }
        if self.layers.drawing {
            drawn.extend(self.drawn(self.hovered(camera, bounds, cursor)));
        }
        let machine_chosen = self.machine_chosen();
        if let Some(stage) = self.part.stages.get(self.stage) {
            if machine_chosen {
                if let Some(shape) = stage.machine_box {
                    drawn.push(self.one(shape, Paint::Envelope));
                }
                if let Some(shape) = stage.machine_zero {
                    let mut one = self.one(shape, Paint::MachineZero);
                    one.through = true;
                    drawn.push(one);
                }
            }
            if self.layers.drawing || machine_chosen {
                if let Some(shape) = stage.rotary {
                    let mut one = self.one(shape, Paint::Rotary(machine_chosen));
                    one.through = machine_chosen;
                    drawn.push(one);
                }
            }
        }
        drawn.extend(self.fixtures());
        // The tool is seen through, so it is drawn over everything else.
        drawn.extend(tool);
        drawn.extend(self.misfits());
        let eye = self.eye(camera, bounds);
        drawn.extend(self.marked.map(|place| self.marker(place, &eye, bounds)));
        Frame {
            shapes: self.shapes.clone(),
            blocks,
            drawn,
            eye,
            samples: self.samples,
        }
    }

    fn mouse_interaction(
        &self,
        camera: &Camera,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if camera.dragging() {
            mouse::Interaction::Grabbing
        } else if self.hovered(camera, bounds, cursor).is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::{Layer, FOV};
    use std::f32::consts::FRAC_PI_2;

    fn apply(m: Matrix, p: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|row| (0..3).map(|k| m[k][row] * p[k]).sum::<f32>() + m[3][row])
    }

    fn cameras() -> Vec<Camera> {
        let mut cameras = Vec::new();
        for around in [-2.0, 0.0, 0.7] {
            for above in [-FRAC_PI_2, -0.3, 0.6, FRAC_PI_2] {
                for back in [0.3, 1.0, 2.5] {
                    cameras.push(Camera {
                        aim: Aim {
                            around,
                            above,
                            back,
                            pan: [0.0; 3],
                        },
                        ..Camera::default()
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
            let eye = camera.eye(centre, 50.0, 50.0, 1.5, PLACED);
            let [x, y, z] = apply(eye.seen, centre);
            assert!(x.abs() < 1e-3 && y.abs() < 1e-3 && z < 0.0, "{camera:?}");
        }
    }

    #[test]
    fn everything_in_reach_is_between_near_and_far_when_the_whole_part_is_in_view() {
        let (centre, reach) = ([30.0, -20.0, 7.0], 50.0);
        for camera in cameras().into_iter().filter(|c| c.aim.back >= 1.0) {
            // The drawing may reach farther than the stock the picture is
            // fitted to, and is still between the two.
            for hold in [reach, reach * 1.2] {
                let eye = camera.eye(centre, reach, hold, 0.5, PLACED);
                for way in [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]] {
                    let edge = std::array::from_fn(|a| centre[a] + way[a] * hold * 0.999);
                    let depth = -apply(eye.seen, edge)[2];
                    assert!(eye.near <= depth && depth <= eye.far, "{camera:?} {depth}");
                }
            }
        }
    }

    #[test]
    fn what_the_eye_must_hold_does_not_move_it() {
        let camera = Camera::default();
        let (fitted, holding) = (
            camera.eye([1.0, 2.0, 3.0], 10.0, 10.0, 1.5, PLACED),
            camera.eye([1.0, 2.0, 3.0], 10.0, 14.0, 1.5, PLACED),
        );
        assert_eq!(fitted.seen, holding.seen);
        assert!(holding.near < fitted.near && holding.far > fitted.far);
    }

    #[test]
    fn the_frames_z_axis_is_never_down_the_picture() {
        for camera in cameras() {
            let eye = camera.eye([0.0; 3], 10.0, 10.0, 1.5, PLACED);
            let (low, high) = (apply(eye.seen, [0.0; 3]), apply(eye.seen, [0.0, 0.0, 1.0]));
            assert!(high[1] - low[1] > -1e-5, "{camera:?}");
        }
    }

    #[test]
    fn a_part_is_seen_as_its_setup_holds_it() {
        let text = "units mm
stock Box(w=40, l=30, h=10, x=0, y=0, z=0)
setup Up(offset=G54, sits=0 0 0)
setup Over(offset=G55, sits=0 0 0, x=1 0 0, z=0 0 -1)
setup Lean(offset=G56, sits=0 0 0, x=1 0 -1, z=1 0 1)
";
        let project = Project::read(text).unwrap();
        // The part's direction each setup has up, the tool's way out.
        let ups = [[0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [-1.0, 0.0, 1.0]];
        for (setup, up) in project.setups.iter().zip(ups) {
            let length = up.iter().map(|c: &f32| c * c).sum::<f32>().sqrt();
            let on_machine = apply(turned(setup), up.map(|c| c / length));
            for (got, wanted) in on_machine.iter().zip([0.0, 0.0, 1.0]) {
                assert!((got - wanted).abs() < 1e-6, "{} {on_machine:?}", setup.name);
            }
            // From overhead the eye looks straight down it.
            let camera = Camera {
                aim: Aim {
                    above: FRAC_PI_2,
                    ..Aim::default()
                },
                ..Camera::default()
            };
            let centre = [3.0, 4.0, 5.0];
            let eye = camera.eye(centre, 10.0, 10.0, 1.0, turned(setup));
            let over = std::array::from_fn(|a| centre[a] + up[a]);
            let [x, y, z] = apply(eye.seen, over);
            assert!(x.abs() < 1e-5 && y.abs() < 1e-5, "{} {x} {y}", setup.name);
            assert!(z > apply(eye.seen, centre)[2]);
        }
    }

    /// Where a ray from `from` along `way`, one long, first comes inside
    /// the finished part within a ball of `reach` about `centre`, found
    /// by going along it a twentieth of a millimetre at a time.
    fn meets(project: &Project, from: P3, way: V3, centre: P3, reach: f64) -> Option<P3> {
        let middle = (centre - from).dot(way);
        let mut along = (middle - reach).max(0.0);
        while along < middle + reach {
            let place = from + way * along;
            if project.finished(place) < 0.0 {
                return Some(place);
            }
            along += 0.05;
        }
        None
    }

    #[test]
    fn a_press_picks_no_face_the_part_stands_in_front_of() {
        let text = include_str!("../../bedev-oracle/cases/side_slot_setups.part");
        let project = Project::read(text).unwrap();
        let blank = project.stock().unwrap();
        let name = "side_slot_setups.part".to_string();
        let part = Part::bare(name, text, &project, Some(&blank));
        // The faces alone: a line is picked wherever it is drawn.
        let mut shapes = part.shapes.0.clone();
        for item in &part.drawing.items {
            shapes[item.lines] = Arc::new(Shape {
                lines: true,
                vertices: Vec::new(),
                indices: Vec::new(),
            });
        }
        let centre = P3::new(
            f64::from(part.centre[0]),
            f64::from(part.centre[1]),
            f64::from(part.centre[2]),
        );
        let (mut picked, mut hidden) = (0, Vec::new());
        for held in [PLACED, turned(&project.setups[1])] {
            for around in [-2.6, -1.8, -0.6, 0.0, 0.9, 1.7, 2.4, 3.1] {
                for above in [-1.1, -0.4, 0.3, 0.6, 1.2] {
                    let aim = Aim {
                        around,
                        above,
                        ..Aim::default()
                    };
                    let eye = aim.eye(part.centre, part.reach, part.hold, 1.0, held);
                    // The eye's place and the way a press points from it,
                    // in the part's frame: the eye's frame is the part's,
                    // turned and moved.
                    let back = |v: [f32; 3]| -> [f64; 3] {
                        std::array::from_fn(|k| {
                            (0..3).map(|row| f64::from(eye.seen[k][row] * v[row])).sum()
                        })
                    };
                    let [x, y, z] = back([-eye.seen[3][0], -eye.seen[3][1], -eye.seen[3][2]]);
                    let from = P3::new(x, y, z);
                    let scale = 300.0 / (eye.fov / 2.0).tan();
                    for at in [
                        [300.0, 300.0],
                        [220.0, 300.0],
                        [380.0, 330.0],
                        [300.0, 240.0],
                    ] {
                        let ray = [(at[0] - 300.0) / scale, (300.0 - at[1]) / scale, -1.0];
                        let [x, y, z] = back(ray);
                        let way = V3::new(x, y, z);
                        let way = way * way.length().recip();
                        let found = part.drawing.pick(
                            &shapes,
                            &eye,
                            [600.0, 600.0],
                            at,
                            |item| part.drawing.items[item].always,
                            |p| project.finished(p),
                        );
                        let Some(item) = found else {
                            continue;
                        };
                        picked += 1;
                        // Both of the project's surfaces are flat: the
                        // press is on one where the ray first meets the
                        // part in its plane.
                        let faces = &shapes[part.drawing.items[item].faces.unwrap()];
                        let corner = |at: usize| {
                            let v = faces.vertices[faces.indices[at] as usize];
                            P3::new(f64::from(v[0]), f64::from(v[1]), f64::from(v[2]))
                        };
                        let normal = (corner(1) - corner(0)).cross(corner(2) - corner(0));
                        let normal = normal * normal.length().recip();
                        let off = meets(&project, from, way, centre, f64::from(part.reach))
                            .map(|met| (met - corner(0)).dot(normal).abs());
                        if off.is_none_or(|off| off > 0.2) {
                            hidden.push((around, above, at, item, off));
                        }
                    }
                }
            }
        }
        assert!(picked > 0, "no press was on a face");
        assert!(
            hidden.is_empty(),
            "{} of {picked}: {hidden:?}",
            hidden.len()
        );
    }

    #[test]
    fn a_narrow_picture_is_seen_from_farther_back_and_a_wide_one_is_not() {
        let camera = Camera::default();
        let eye = |wide: f32| camera.eye([0.0; 3], 10.0, 10.0, wide, PLACED);
        let depth = |wide: f32| -apply(eye(wide).seen, [0.0; 3])[2];
        assert_eq!(depth(1.0), depth(2.0));
        assert!(depth(0.5) > depth(1.0) * 1.5, "{}", depth(0.5));
        // The ball's side just touches the side of a narrow picture.
        let across = 10.0 / (depth(0.5).powi(2) - 100.0).sqrt();
        assert!((across - (FOV / 2.0).tan() * 0.5).abs() < 1e-4, "{across}");
    }

    #[test]
    fn dragging_down_lifts_the_eye_and_stops_overhead() {
        let size = Size::new(800.0, 600.0);
        let mut camera = Camera::default();
        camera.drag(Point::new(0.0, 0.0), Point::new(0.0, 10.0), size);
        assert!(camera.aim.above > Camera::default().aim.above);
        camera.drag(Point::new(0.0, 0.0), Point::new(0.0, 5000.0), size);
        assert_eq!(camera.aim.above, FRAC_PI_2);
    }

    #[test]
    fn a_press_is_the_button_down_and_up_with_the_cursor_all_but_still() {
        let size = Size::new(800.0, 600.0);
        let down = Point::new(100.0, 80.0);
        let mut camera = Camera::default();
        camera.press(Some(down));
        // The cursor trembles within reach of where it went down, and the
        // eye stays where it is.
        assert!(!camera.moved(Point::new(100.0 + STILL, 80.0), size));
        assert!(!camera.moved(Point::new(100.0, 80.0 - STILL), size));
        assert_eq!(camera.aim.around, Camera::default().aim.around);
        assert_eq!(camera.aim.above, Camera::default().aim.above);
        assert_eq!(camera.release(), Some(down));
        // The button is up: nothing is pressed twice, and the cursor moves
        // nothing.
        assert_eq!(camera.release(), None);
        assert!(!camera.moved(Point::new(300.0, 300.0), size));
        assert_eq!(camera, Camera::default());
    }

    #[test]
    fn a_drag_turns_the_eye_and_is_not_a_press() {
        let size = Size::new(800.0, 600.0);
        let mut camera = Camera::default();
        camera.press(Some(Point::new(100.0, 80.0)));
        // Leaving the press does not move the eye: it is dragged from there.
        assert!(camera.moved(Point::new(100.0 + STILL + 1.0, 80.0), size));
        assert_eq!(camera.aim.around, Camera::default().aim.around);
        assert!(camera.moved(Point::new(150.0, 80.0), size));
        assert!(camera.aim.around < Camera::default().aim.around);
        // Coming back to where the button went down does not make it a
        // press again.
        assert!(camera.moved(Point::new(100.0, 80.0), size));
        assert_eq!(camera.release(), None);

        // A button that went down outside the view neither presses nor
        // drags.
        let mut outside = Camera::default();
        outside.press(None);
        assert!(!outside.moved(Point::new(150.0, 80.0), size));
        assert_eq!(outside.release(), None);
        assert_eq!(outside, Camera::default());
    }

    #[test]
    fn a_press_with_shift_chooses_alongside_and_a_drag_with_it_pans() {
        let size = Size::new(800.0, 600.0);
        let down = Point::new(100.0, 80.0);
        let mut camera = Camera::default();
        camera.press_also(Some(down));
        assert!(!camera.moved(Point::new(100.0 + STILL, 80.0), size));
        assert!(camera.also);
        assert_eq!(camera.release(), Some(down));
        assert_eq!(camera, Camera::default());

        // Once it leaves the press it is a drag, which pans and turns
        // nothing, and is no press.
        let before = camera.aim;
        camera.press_also(Some(down));
        assert!(camera.moved(Point::new(100.0 + STILL + 1.0, 80.0), size));
        assert!(camera.moved(Point::new(150.0, 120.0), size));
        assert_eq!(camera.aim.around, before.around);
        assert_eq!(camera.aim.above, before.above);
        assert_ne!(camera.aim.pan, before.pan);
        assert_eq!(camera.release(), None);
        assert!(!camera.also);

        // A plain press after it chooses in the place of what is chosen.
        camera.press(Some(down));
        assert!(!camera.also);
    }

    #[test]
    fn a_pan_drag_moves_the_pivot_without_turning_the_eye() {
        let size = Size::new(800.0, 600.0);
        let mut camera = Camera::default();
        let before = camera.aim;
        camera.start_pan(Some(Point::new(100.0, 100.0)));
        assert!(camera.moved(Point::new(140.0, 120.0), size));
        assert_eq!(camera.aim.around, before.around);
        assert_eq!(camera.aim.above, before.above);
        assert_ne!(camera.aim.pan, before.pan);
        camera.stop_pan();
        assert!(!camera.dragging());
    }

    /// What a frame draws of a part, its layers as a project with or
    /// without runs shows them.
    fn frame(part: &Part, layers: Layers) -> Vec<Drawn> {
        frame_with(part, layers, &part.shapes, None)
    }

    /// As [`frame`], drawn from `shapes`, a stock coloured among them.
    fn frame_with(
        part: &Part,
        layers: Layers,
        shapes: &Arc<Shapes>,
        leftover: Option<(&Coloured, bool)>,
    ) -> Vec<Drawn> {
        frame_of(part, layers, shapes, leftover, None)
    }

    /// As [`frame_with`], with a statement of the outline chosen.
    fn frame_of(
        part: &Part,
        layers: Layers,
        shapes: &Arc<Shapes>,
        leftover: Option<(&Coloured, bool)>,
        chosen: Option<usize>,
    ) -> Vec<Drawn> {
        let showing: Showing<'_, ()> = Showing {
            part,
            shapes,
            leftover,
            todo: None,
            faced: None,
            misfit: None,
            stage: 0,
            head: None,
            ladder: None,
            chosen,
            also: Vec::new(),
            aim: Aim::default(),
            aim_epoch: 0,
            layers: layers.of(part.runs > 0),
            geometry: false,
            marked: None,
            palette: Palette::default(),
            samples: 4,
            choose: |_| (),
            choose_also: |_| (),
            view: |_| (),
        };
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(400.0, 300.0));
        let drawn = shader::Program::draw(
            &showing,
            &Camera::default(),
            mouse::Cursor::Unavailable,
            bounds,
        );
        drawn.drawn
    }

    #[test]
    fn the_finished_part_is_drawn_inside_the_blank_seen_through() {
        let text = TEXT.split("run ").next().unwrap();
        let project = Project::read(text).unwrap();
        let blank = project.stock().unwrap();
        let part = Part::bare("a.part".to_string(), text, &project, Some(&blank));
        assert_eq!((part.runs, part.finished), (0, None));
        let cover = |drawn: &[Drawn], shape: usize| {
            let one = drawn.iter().find(|d| d.shape == shape);
            one.map(|d| d.colour[3])
        };
        // Until it is made the blank is drawn as it is.
        let layers = Layers::default();
        assert_eq!(cover(&frame(&part, layers), 0), Some(1.0));

        let finished = part.with_finished(Arc::new(crate::solid::shape()));
        let at = finished.finished.expect("it is put in");
        assert_eq!(at, part.shapes.0.len());
        assert!(finished.finishes(&part) && !part.finishes(&finished));
        let kept = part.shapes.0.iter().zip(&finished.shapes.0);
        assert!(kept.into_iter().all(|(a, b)| Arc::ptr_eq(a, b)));
        // Made, it is drawn first and whole, and the blank over it seen
        // through.
        let drawn = frame(&finished, layers);
        assert_eq!(drawn[0].shape, at);
        assert_eq!(drawn[0].colour[3], 1.0);
        let glass = cover(&drawn, 0).expect("the blank is drawn");
        assert!(glass > 0.0 && glass < 1.0, "{glass}");
        // Switched off, the blank is drawn as it is.
        let mut off = layers;
        off.toggle(Layer::Finished, false);
        let drawn = frame(&finished, off);
        assert_eq!((cover(&drawn, at), cover(&drawn, 0)), (None, Some(1.0)));
        // With the stock hidden the finished part stands alone.
        let mut alone = layers;
        alone.toggle(Layer::Stock, false);
        let drawn = frame(&finished, alone);
        assert_eq!((cover(&drawn, at), cover(&drawn, 0)), (Some(1.0), None));
    }

    #[test]
    fn the_fixtures_of_the_setup_shown_are_drawn_seen_through_and_the_chosen_one_lit() {
        let text = "units mm
stock Box(w=100, l=60, h=20, x=0, y=0, z=-20)
tool T1 Endmill(flute_len=20, dia=10.0)
setup Top(offset=G54, sits=0 0 0)
setup Back(offset=G55, sits=0 0 0, x=1 0 0, z=0 0 -1)
fixture Stop Cylinder(setup=Back, dia=12, h=20, base=-12 30 40, axis=0 0 1)
fixture Jaw Box(setup=Top, w=150, l=30, h=40, x=-25, y=-30, z=-48)
";
        let project = Project::read(text).unwrap();
        let blank = project.stock().unwrap();
        let part = Part::bare("a.part".to_string(), text, &project, Some(&blank));
        // Each fixture is of its setup, and its statement's, with its
        // faces and its edges among the part's shapes.
        let [stop, jaw] = part.fixtures[..] else {
            panic!("two fixtures are declared");
        };
        assert_eq!((stop.setup, jaw.setup), (1, 0));
        let statement = |name: &str| {
            let named = |e: &Entry| e.placed.name.as_deref() == Some(name);
            part.outline.iter().position(named)
        };
        assert_eq!(stop.statement, statement("Stop"));
        assert_eq!(jaw.statement, statement("Jaw"));
        for stood in [stop, jaw] {
            assert!(!part.shapes.0[stood.faces].lines && part.shapes.0[stood.edges].lines);
        }
        // The back's stop, written along the machine's z, hangs under
        // the part as the part's frame has it.
        let stops = &part.shapes.0[stop.edges].vertices;
        assert!(stops.iter().all(|v| v[2] < -39.9 && v[2] > -60.1));
        // The eye's far side holds every fixture.
        let far = |v: &[f32; 6]| {
            let off = (0..3).map(|a| (v[a] - part.centre[a]).powi(2));
            off.sum::<f32>().sqrt()
        };
        let edges = [stop, jaw].map(|stood| &part.shapes.0[stood.edges]);
        let farthest = edges.iter().flat_map(|shape| &shape.vertices).map(far);
        assert!(part.hold >= farthest.fold(0.0, f32::max));

        // The blank stands in the first setup: its jaw is drawn, seen
        // through, with its edges over it, and the back's stop is not.
        let layers = Layers::default();
        let drawn = frame(&part, layers);
        let cover = |shape: usize| {
            let one = drawn.iter().find(|d| d.shape == shape);
            one.map(|one| one.colour[3])
        };
        let faces = cover(jaw.faces).expect("the jaw is drawn");
        assert!(faces > 0.0 && faces < 0.5, "{faces}");
        let at = |shape: usize| drawn.iter().position(|d| d.shape == shape);
        assert!(at(jaw.faces) < at(jaw.edges) && at(0) < at(jaw.faces));
        assert_eq!((at(stop.faces), at(stop.edges)), (None, None));
        // Switched off, none is drawn.
        let mut off = layers;
        off.toggle(Layer::Fixtures, false);
        let drawn = frame(&part, off);
        assert!(drawn
            .iter()
            .all(|d| d.shape != jaw.faces && d.shape != jaw.edges));

        // A fixture that is chosen is drawn whatever the layer and the
        // setup, its edges lit and wider.
        let lit = |shape: usize, drawn: &[Drawn]| {
            let one = drawn.iter().find(|d| d.shape == shape)?;
            Some((one.colour, one.width))
        };
        let quiet = lit(jaw.edges, &frame(&part, layers)).unwrap();
        let drawn = frame_of(&part, off, &part.shapes, None, stop.statement);
        let chosen = lit(stop.edges, &drawn).expect("the stop is drawn");
        assert!(chosen.1 > quiet.1 && chosen.0 != quiet.0);
        assert!(lit(jaw.edges, &drawn).is_none());
        // A setup that is chosen shows its fixtures, as they are.
        let back = statement("Back");
        let drawn = frame_of(&part, off, &part.shapes, None, back);
        assert_eq!(lit(stop.edges, &drawn), Some(quiet));
    }

    #[test]
    fn the_stock_coloured_is_drawn_a_band_at_a_time_in_the_place_of_the_stock() {
        use crate::leftover::{coloured, Limits, Thick};
        let project = Project::read(TEXT).unwrap();
        let blank = project.stock().unwrap();
        let part = Part::bare("a.part".to_string(), TEXT, &project, Some(&blank));
        // The blank stands 2 mm over the one surface, and nowhere else
        // off the finished part.
        let limits = Limits {
            at_size: 0.5,
            thicker: [1.0, 3.0],
        };
        let off = |all: &[[f32; 6]]| project.finished_each(all, crate::leftover::point);
        let made = coloured(&part.shapes.0[0], limits, &off);
        let left = made.of(Band::Left(Thick::Thicker)).expect("the top stands");
        let at_size = made.of(Band::AtSize).expect("the sides are at size");
        assert!(made.of(Band::Gouged).is_none());
        assert!(made.of(Band::Left(Thick::Thickest)).is_none());
        let high = |corner: u32| made.shape.vertices[corner as usize][2];
        let top = &made.shape.indices[left[0] as usize..left[1] as usize];
        assert!(top.iter().all(|corner| high(*corner) > -1.0));

        let mut shapes = part.shapes.0.clone();
        shapes.push(made.shape.clone());
        let (among, shapes) = (shapes.len() - 1, Arc::new(Shapes(shapes)));
        let layers = Layers::default();
        let drawn = frame_with(&part, layers, &shapes, Some((&made, true)));
        // The stock's own shape is not drawn, and each band that has
        // triangles is, once, in its own colour.
        assert!(drawn.iter().all(|d| d.shape != 0));
        let bands: Vec<&Drawn> = drawn.iter().filter(|d| d.shape == among).collect();
        let some: Vec<_> = bands.iter().map(|d| d.some).collect();
        assert!(some.contains(&Some(left)) && some.contains(&Some(at_size)));
        let colours: Vec<_> = bands.iter().map(|d| d.colour).collect();
        assert!(colours.iter().all(|c| c[3] == 1.0));
        let palette = Palette::default();
        assert!(colours.contains(&Paint::Stock.colour(&palette)));
        assert!(colours.contains(&Paint::Off(Band::Left(Thick::Thicker)).colour(&palette)));
        // The stock coloured of another stage is not drawn, and with the
        // stock hidden neither is.
        let drawn = frame_with(&part, layers, &shapes, Some((&made, false)));
        assert!(drawn.iter().any(|d| d.shape == 0));
        assert!(drawn.iter().all(|d| d.shape != among));
        let mut hidden = layers;
        hidden.toggle(Layer::Stock, false);
        let drawn = frame_with(&part, hidden, &shapes, Some((&made, true)));
        assert!(drawn.iter().all(|d| d.shape != 0 && d.shape != among));
    }

    #[test]
    fn as_its_to_do_list_the_finished_part_is_drawn_in_the_colour_of_how_far_each_surface_is_done()
    {
        let project = Project::read(TEXT).unwrap();
        let blank = project.stock().unwrap();
        let part = Part::bare("a.part".to_string(), TEXT, &project, Some(&blank));
        let solid = Arc::new(crate::solid::shape());
        let part = part.with_finished(solid.clone());
        let finished = part.finished.unwrap();
        let item = part.drawing.items.iter().find(|item| item.faces.is_some());
        let item = item.expect("the surface has a face");
        let (faces, lines) = (item.faces.unwrap(), item.lines);
        // The half of the finished part with x over nought lies on the
        // one surface, and the rest on none.
        let on = |at: P3| (at.x > 0.0).then_some(0);
        let (shape, from) = crate::todo::faced(&solid, 1, &on);
        assert_eq!(from[0], 0);
        assert!(from[1] > 0 && from[1] < from[2]);
        assert_eq!(from[2] as usize, solid.indices.len());
        let faced = Faced {
            shape: shape.clone(),
            from,
            statements: vec![Some(item.statement)],
        };
        // Every triangle is there once, with its corners in their order.
        let sorted = |shape: &Shape| {
            let mut all: Vec<[u32; 3]> = shape.indices.as_chunks::<3>().0.to_vec();
            all.sort_unstable();
            all
        };
        assert_eq!(sorted(&shape), sorted(&solid));
        assert_eq!(shape.vertices, solid.vertices);
        let mut shapes = part.shapes.0.clone();
        shapes.push(shape);
        let (among, shapes) = (shapes.len() - 1, Arc::new(Shapes(shapes)));

        let listed = |done: Done| {
            let mut of = vec![None; part.outline.len()];
            of[item.statement] = Some((done, None));
            Todo {
                places: vec![None; of.len()],
                of,
                measured: true,
            }
        };
        let frame = |todo: Option<&Todo>, faced: Option<&Faced>, chosen: Option<usize>| {
            let showing: Showing<'_, ()> = Showing {
                part: &part,
                shapes: if faced.is_some() {
                    &shapes
                } else {
                    &part.shapes
                },
                leftover: None,
                todo,
                faced,
                misfit: None,
                stage: 0,
                head: None,
                ladder: None,
                chosen,
                also: Vec::new(),
                aim: Aim::default(),
                aim_epoch: 0,
                layers: Layers::default().of(true),
                geometry: false,
                marked: None,
                palette: Palette::default(),
                samples: 4,
                choose: |_| (),
                choose_also: |_| (),
                view: |_| (),
            };
            let bounds = Rectangle::new(Point::ORIGIN, Size::new(400.0, 300.0));
            let cursor = mouse::Cursor::Unavailable;
            shader::Program::draw(&showing, &Camera::default(), cursor, bounds).drawn
        };
        let palette = Palette::default();
        let of = |drawn: &[Drawn], shape: usize| -> Vec<[f32; 4]> {
            let of = drawn.iter().filter(|d| d.shape == shape && !d.through);
            of.map(|d| d.colour).collect()
        };
        // Plain, the finished part is not drawn while its layer is off,
        // and the face is in the drawing's colour.
        let plain = frame(None, None, None);
        assert!(plain
            .iter()
            .all(|d| d.shape != finished && d.shape != among));
        assert_eq!(
            of(&plain, faces),
            [Paint::Faces(Regard::Quiet).colour(&palette)]
        );
        for done in Done::ALL {
            let todo = listed(done);
            // Until its triangles are in the order of their surfaces the
            // finished part is drawn in its own colour, whatever its
            // layer, and the surface's lines say how far it is done.
            let drawn = frame(Some(&todo), None, None);
            assert_eq!(drawn[0].shape, finished);
            let colour = crate::palette::floats(palette.done(done));
            assert_eq!(of(&drawn, lines), [colour]);
            // No face stands over the finished part to hide it.
            assert!(drawn.iter().all(|d| d.shape != faces));

            // Once they are, what lies on the surface is drawn in the
            // colour of how far it is done, whole, and the rest in the
            // finished part's own.
            let drawn = frame(Some(&todo), Some(&faced), None);
            assert!(drawn.iter().all(|d| d.shape != finished));
            let bands: Vec<&Drawn> = drawn.iter().filter(|d| d.shape == among).collect();
            assert_eq!(bands.len(), 2, "{done:?}");
            assert_eq!((bands[0].some, bands[0].colour), (faced.of(0), colour));
            let own = Paint::Finished.colour(&palette);
            assert_eq!((bands[1].some, bands[1].colour), (faced.of(1), own));
            assert_eq!(colour[3], 1.0);
        }
        // The three are three colours, and none the finished part's own.
        let [a, b, c] = Done::ALL.map(|done| palette.done(done));
        assert!(a != b && b != c && a != c);
        assert!([a, b, c].iter().all(|colour| *colour != palette.stock));
        // What is chosen is lit as it is when the part is plain.
        let todo = listed(Done::NotCut);
        let drawn = frame(Some(&todo), Some(&faced), Some(item.statement));
        let lit = Paint::Faces(Regard::Chosen).colour(&palette);
        assert!(of(&drawn, faces).contains(&lit));
    }

    #[test]
    fn a_project_with_runs_shows_its_finished_part_once_it_is_switched_on() {
        let project = Project::read(TEXT).unwrap();
        let blank = project.stock().unwrap();
        let part = Part::bare("a.part".to_string(), TEXT, &project, Some(&blank));
        let part = part.with_finished(Arc::new(crate::solid::shape()));
        let at = part.finished.unwrap();
        assert_eq!(part.runs, 1);
        let layers = Layers::default();
        let drawn = frame(&part, layers);
        assert!(drawn.iter().all(|d| d.shape != at));
        let mut on = layers;
        on.toggle(Layer::Finished, true);
        let drawn = frame(&part, on);
        assert_eq!(drawn[0].shape, at);
        assert!(drawn.iter().any(|d| d.shape == 0 && d.colour[3] < 1.0));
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
run Face(setup=Top, tool=T1, on=Top, stepover=6.0, stepdown=5,
         feed=800, plunge=300, lift=5, spindle=3000, coolant=on)
";

    #[test]
    #[ignore = "slow"]
    fn a_part_has_a_stage_for_the_blank_and_one_for_each_run() {
        let project = Project::read(TEXT).unwrap();
        let blank = project.stock().unwrap();
        let planned = project.plan().unwrap();
        let part = Part::of("a.part".to_string(), TEXT, &project, &blank, &planned);
        assert_eq!(part.text.len(), TEXT.lines().count());
        assert!(matches!(part.program, Err(NoProgram::Machine)));

        let labels: Vec<&str> = part.stages.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, ["blank", "Face Top"]);
        for stage in &part.stages {
            for (shape, _) in &stage.drawn {
                assert!(*shape < part.shapes.0.len());
            }
        }
        // The drawing's shapes stand after the stock's and the paths', and
        // its faces have no normals.
        let flat: Vec<usize> = part.drawing.items.iter().filter_map(|i| i.faces).collect();
        let drawn: Vec<_> = part
            .drawing
            .items
            .iter()
            .map(|i| (i.statement, i.lines, i.faces))
            .collect();
        assert_eq!(drawn, [(4, 4, None), (5, 5, None), (6, 6, Some(7))]);
        // After the drawing's stand the one tool's one part, a rod that is
        // all flutes, and the segment.
        assert_eq!(part.tools, [vec![(8, Paint::Tool(Of::Flutes))]]);
        assert_eq!((part.segment, part.marker), (9, 10));
        // Last stands the reference grid.
        assert_eq!(part.grid, Some(11));
        assert_eq!(part.shapes.0.len(), 12);
        assert_eq!(part.stages[1].tool, part.tools[0]);
        assert!(part.stages[0].played.is_none() && part.stages[0].tool.is_empty());
        let played = part.stages[1].played.as_ref().expect("the run is played");
        assert_eq!(played.path, planned[0].path);
        assert!(part.hold >= part.drawing.reach && part.hold >= part.reach + 30.0);
        assert_eq!(part.drawing.lit[7], [2]);
        assert!(part.drawing.reach >= part.reach);
        for (at, shape) in part.shapes.0.iter().enumerate().take(8) {
            let corners = if shape.lines { 2 } else { 3 };
            assert_eq!(shape.indices.len() % corners, 0);
            assert!(shape
                .indices
                .iter()
                .all(|i| (*i as usize) < shape.vertices.len()));
            for vertex in &shape.vertices {
                assert!(vertex.iter().all(|f| f.is_finite()));
                let from: f32 = (0..3).map(|a| (vertex[a] - part.centre[a]).powi(2)).sum();
                let reach = if at < 4 {
                    part.reach
                } else {
                    part.drawing.reach
                };
                assert!(from.sqrt() <= reach * 1.0001);
                let normal: f32 = vertex[3..].iter().map(|n| n * n).sum();
                // A line's vertex has no normal and a surface's has one of
                // length one, which is how the two are told apart when drawn.
                if shape.lines || flat.contains(&at) {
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
        // The run's path both cuts and repositions, and the cut stock has a
        // surface of its own.
        assert!(part.shapes.0.iter().all(|s| !s.indices.is_empty()));

        // Read again unchanged, the run is played as it was and the
        // tool's shapes are the ones they were.
        let prior = Prior {
            part: &part,
            same_stock: true,
            kept_runs: 1,
        };
        let name = "a.part".to_string();
        let again = Part::update(name, TEXT, &project, &blank, &planned, &[], Some(prior));
        let kept = again.stages[1].played.as_ref().expect("the run is played");
        assert!(Arc::ptr_eq(kept, played));
        for shape in [8, 9, 10] {
            assert!(Arc::ptr_eq(&again.shapes.0[shape], &part.shapes.0[shape]));
        }
        assert_ne!(part.shapes.0[0], part.shapes.0[1]);
    }
}
