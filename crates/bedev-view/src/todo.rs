//! The part as the list of what is still to do: each surface and hole
//! in one of three colours, by whether a run is pointed at it and whether
//! anything is left standing on it, and over the 3D view how many of
//! them are cut.
//!
//! Nothing of it is worked out here. Whether a run is pointed at a
//! surface, and whether a setup reaches it, is what is told of its
//! statement (`facts.rs`), and what stands on it is the report's row for
//! it (`report.rs`), in the report's words.
//!
//! The colours stand on the finished part itself. Which surface a
//! triangle of it lies on is asked of the project's surfaces as the
//! report asks it of a place, off the thread that draws, and the
//! triangles are then put in the order of their surfaces, so that one
//! shape is drawn once for each surface in that surface's colour.

use std::sync::Arc;

use bedev_math::P3;
use bedev_project::{Line, Project};

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, opaque, row, text, Space};
use iced::{Center, Element, Fill};

use crate::away::away;
use crate::caught::Panicked;
use crate::hint::{hinted, Side};
use crate::jobs::{Job, Order, To};
use crate::kit::small;
use crate::kit::STRONG;
use crate::outline::Entry;
use crate::palette::Palette;
use crate::panes::Kind;
use crate::report::{self, Grouped};
use crate::scene::Shape;
use crate::views::Seen;
use crate::words;
use crate::{Message, Window};

/// How far a surface or a hole is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Done {
    /// No run is pointed at it, or none that its setup reaches.
    NotCut,
    /// A run is pointed at it, and material was found standing on it.
    Standing,
    /// A run is pointed at it and nothing was found standing on it.
    Cut,
}

impl Done {
    /// Every one, in the order they are listed: what is most to do first.
    pub const ALL: [Done; 3] = [Done::NotCut, Done::Standing, Done::Cut];

    /// What it is called.
    pub fn word(self) -> &'static str {
        match self {
            Done::NotCut => words::todo::NOT_CUT,
            Done::Standing => words::todo::REST_MATERIAL,
            Done::Cut => words::todo::CUT,
        }
    }
}

/// The part's surfaces and holes, each by how far it is done.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Todo {
    /// For each statement the outline lists, how far it is done and what
    /// the report says of it, for what a run may be pointed at.
    pub of: Vec<Option<(Done, Option<String>)>>,
    /// For each statement, the place what is said of it is said of:
    /// the thickest where material stands on it.
    pub places: Vec<Option<P3>>,
    /// False while what is left standing is not measured yet: until then
    /// nothing is known to stand anywhere.
    pub measured: bool,
}

impl Todo {
    /// How far each of `entries` is done, the project's statements as
    /// the outline lists them with what is told of each. `grouped` is
    /// what the report says is left standing, a surface at a time, and
    /// `measured` whether what is left standing is known.
    pub fn of(entries: &[Entry], grouped: &Grouped, measured: bool) -> Todo {
        let of = entries
            .iter()
            .enumerate()
            .map(|(statement, entry)| {
                let runs = entry.told.runs?;
                let said = grouped.rows.iter().find(|row| row.statement == statement);
                let done = if runs == 0 || entry.told.unreached() {
                    Done::NotCut
                } else if said.is_some_and(|row| row.at.is_some()) {
                    Done::Standing
                } else {
                    Done::Cut
                };
                // What is cut has nothing to say why of.
                let why = said
                    .filter(|_| done != Done::Cut)
                    .and_then(|row| row.first().map(str::to_string));
                Some((done, why))
            })
            .collect();
        let place = |statement: usize| {
            let said = grouped.rows.iter().find(|row| row.statement == statement)?;
            said.places.first().map(|place| place.at)
        };
        let places = (0..entries.len()).map(place).collect();
        Todo {
            of,
            places,
            measured,
        }
    }

    /// How far the statement at this place in the outline is done.
    pub fn done(&self, statement: usize) -> Option<Done> {
        self.of.get(statement)?.as_ref().map(|(done, _)| *done)
    }

    /// What the report says of the statement at this place in the
    /// outline, when it is not cut or something stands on it.
    pub fn why(&self, statement: usize) -> Option<&str> {
        self.of.get(statement)?.as_ref()?.1.as_deref()
    }

    /// The place [`Todo::why`] is said of, where it is said of one.
    pub fn place(&self, statement: usize) -> Option<P3> {
        self.why(statement)?;
        *self.places.get(statement)?
    }

    /// How many surfaces and holes are done so far.
    pub fn count(&self, done: Done) -> usize {
        let is = |of: &&Option<(Done, Option<String>)>| matches!(of, Some((d, _)) if *d == done);
        self.of.iter().filter(is).count()
    }

    /// How many surfaces and holes there are.
    pub fn all(&self) -> usize {
        self.of.iter().flatten().count()
    }

    /// How many of them are cut, as it is said first: `7 of 11 cut`.
    pub fn said(&self) -> String {
        words::todo::cut_of(&self.count(Done::Cut), &self.all())
    }
}

/// What a to-do list is of: the part shown and what checking says of it,
/// each by where it is kept.
type Of = (usize, usize);

/// A to-do list and what it is of.
#[derive(Debug)]
pub struct Listed {
    of: Of,
    pub todo: Arc<Todo>,
}

/// The finished part with its triangles in the order of the surfaces
/// they lie on.
#[derive(Debug, PartialEq)]
pub struct Faced {
    /// The finished part's own vertices, and its triangles a surface
    /// after another.
    pub shape: Arc<Shape>,
    /// Where among the shape's indices the triangles on each of the
    /// project's surfaces begin, in the surfaces' order, then where
    /// those on no surface begin, and where they end.
    pub from: Vec<u32>,
    /// The statement of each of the project's surfaces, as the outline
    /// lists it.
    pub statements: Vec<Option<usize>>,
}

impl Faced {
    /// The indices of the shape that are the triangles on one of the
    /// project's surfaces, from the first up to the second, and after
    /// the last surface those on none. Nothing where there are none.
    pub fn of(&self, surface: usize) -> Option<[u32; 2]> {
        let some = [*self.from.get(surface)?, *self.from.get(surface + 1)?];
        (some[0] < some[1]).then_some(some)
    }
}

/// The finished part, `finished`, with its triangles in the order of the
/// surfaces they lie on, of which there are `surfaces`. `on` says which
/// surface a place lies on, if any: a triangle is on the surface its
/// middle is.
pub fn faced(
    finished: &Shape,
    surfaces: usize,
    on: &(dyn Fn(P3) -> Option<usize> + Sync),
) -> (Arc<Shape>, Vec<u32>) {
    let triangles = finished.indices.as_chunks::<3>().0;
    let middle = |triangle: &[u32; 3]| {
        let mut sum = [0.0f64; 3];
        for corner in triangle {
            let at = finished.vertices.get(*corner as usize);
            for (sum, at) in sum.iter_mut().zip(at.into_iter().flatten()) {
                *sum += f64::from(*at) / 3.0;
            }
        }
        P3::new(sum[0], sum[1], sum[2])
    };
    // The triangles are asked a share at a time, side by side.
    let shares = bedev_stock::most_threads().max(1);
    let each = triangles.len().div_ceil(shares).max(1);
    let asked = bedev_stock::side_by_side(triangles.chunks(each).len(), |share| {
        let triangles = &triangles[share * each..];
        let triangles = &triangles[..each.min(triangles.len())];
        let group =
            |triangle: &[u32; 3]| on(middle(triangle)).map_or(surfaces, |s| s.min(surfaces));
        triangles.iter().map(group).collect::<Vec<usize>>()
    });
    let groups: Vec<usize> = asked.into_iter().flatten().collect();
    let mut from = vec![0u32; surfaces + 2];
    for group in &groups {
        from[group + 1] += 3;
    }
    for at in 1..from.len() {
        from[at] += from[at - 1];
    }
    let mut next = from.clone();
    let mut indices = vec![0u32; triangles.len() * 3];
    for (triangle, group) in triangles.iter().zip(&groups) {
        let at = next[*group] as usize;
        indices[at..at + 3].copy_from_slice(triangle);
        next[*group] += 3;
    }
    let shape = Arc::new(Shape {
        lines: false,
        vertices: finished.vertices.clone(),
        indices,
    });
    (shape, from)
}

/// The finished part of a project being put in the order of its
/// surfaces, or put.
#[derive(Debug)]
pub struct Painting {
    /// Which finished part: where its shape is kept.
    pub of: usize,
    /// What came of it, once it has, or why nothing did.
    pub made: Option<Result<Arc<Faced>, Panicked>>,
}

impl Painting {
    fn making(&self) -> bool {
        self.made.is_none()
    }
}

/// Puts the finished part of a project in the order of its surfaces.
pub(crate) struct Faces {
    project: Arc<Project>,
    finished: Arc<Shape>,
    /// How near a surface a place on it is drawn.
    within: f64,
    /// The statement of each of the project's surfaces.
    statements: Vec<Option<usize>>,
}

impl Faces {
    /// Puts `finished`, the finished part of `project`, in that order.
    /// `entries` are the project's statements as the outline lists them.
    /// Nothing where the project's blank has no cells to say how near a
    /// surface a place on it is drawn.
    fn of(project: Arc<Project>, entries: &[Entry], finished: Arc<Shape>) -> Option<Faces> {
        let within = project.fineness(0.0).ok()?.cell;
        let statements = (0..project.surfaces.len())
            .map(|surface| {
                let is = |e: &Entry| e.placed.line == Line::Surface && e.placed.index == surface;
                entries.iter().position(is)
            })
            .collect();
        Some(Faces {
            project,
            finished,
            within,
            statements,
        })
    }
}

impl Job for Faces {
    const NAME: &'static str = "faces";
    const ORDER: Order = Order::Newest;
    type Made = Faced;

    fn work(self, to: &mut To<'_, Self>) {
        let on = |at: P3| self.project.surface_at(at, self.within);
        let (shape, from) = faced(&self.finished, self.project.surfaces.len(), &on);
        to.give(Faced {
            shape,
            from,
            statements: self.statements,
        });
    }

    fn take(window: &mut Window, made: Result<Faced, Panicked>) {
        match &mut window.project.painting {
            Some(painting) => painting.made = Some(made.map(Arc::new)),
            // The part is no longer shown as its to-do list.
            None => away(made),
        }
    }
}

/// What stands over the 3D view while the part is its to-do list: how
/// many are cut, pressed to open the report, and each colour with what it
/// means and how many are so.
pub fn card<'a>(todo: &Todo, palette: Palette) -> Element<'a, Message> {
    let count = button(text(todo.said()).font(STRONG).wrapping(Wrapping::None))
        .on_press(Message::Front(Kind::Report))
        .padding([2, 8])
        .style(move |_, status| palette.small(true, status));
    let mut rows = column![
        report::heading(words::todo::WORD, palette),
        hinted(count, words::hint::TODO_COUNT, Side::Under, palette),
    ]
    .spacing(3);
    for done in Done::ALL {
        let patch = container(Space::new().width(9).height(9))
            .style(move |_| palette.swatch(palette.done(done)));
        let count = todo.count(done);
        // What there is none of is said quietly.
        let said = small(format!("{} {count}", done.word()));
        let said = if count > 0 {
            said
        } else {
            said.color(palette.quiet)
        };
        rows = rows.push(row![patch, said].spacing(6).align_y(Center));
    }
    if !todo.measured {
        rows = rows.push(small(words::report::MEASURING.to_string()).color(palette.quiet));
    }
    opaque(
        container(rows)
            .padding([6, 9])
            .max_width(260)
            .style(move |_| palette.overlay()),
    )
}

impl Window {
    /// The to-do list of the part shown, while the part is shown as one
    /// and the text listed is the part's.
    pub(crate) fn todo(&self) -> Option<&Arc<Todo>> {
        let listed = self.project.listed.as_ref()?;
        (self.todo_of() == Some(listed.of)).then_some(&listed.todo)
    }

    /// What the to-do list is to be of: the part shown and what checking
    /// says of it, while the part is shown as its to-do list. Nothing
    /// while the text listed could not be planned, for the part drawn is
    /// then another text's.
    fn todo_of(&self) -> Option<Of> {
        if self.looking.layers.seen != Seen::ToDo || self.project.unplanned.is_some() {
            return None;
        }
        let crate::Show::Part(part) = &self.project.show else {
            return None;
        };
        let checked = self
            .project
            .checked
            .as_ref()
            .filter(|_| self.checked().is_some());
        let checked = checked.map_or(0, |checked| Arc::as_ptr(checked) as usize);
        Some((Arc::as_ptr(part) as usize, checked))
    }

    /// A frame has come: the to-do list is made anew when the part, or
    /// what checking says of it, is no longer what the list is of, and
    /// the finished part is put in the order of its surfaces, off this
    /// thread, and handed to the graphics card once it is. While the part
    /// is not shown as its to-do list there is neither, and nothing is
    /// done.
    pub(crate) fn list(&mut self) {
        let wanted = self.todo_of();
        if self.project.listed.as_ref().map(|listed| listed.of) != wanted {
            self.project.listed = wanted.and_then(|of| {
                let part = self.part()?;
                let checked = self.checked();
                let grouped = report::grouped(&part.outline, &part.project, checked);
                let measured = checked.is_some_and(|checked| checked.leftover.is_some());
                let todo = Arc::new(Todo::of(&part.outline, &grouped, measured));
                Some(Listed { of, todo })
            });
        }
        let wanted = self.painting_of();
        let has = self.project.painting.as_ref().map(|painting| painting.of);
        let making = self.project.painting.as_ref().is_some_and(Painting::making);
        if has != wanted && !making {
            away(self.project.painting.take());
            self.project.painting = wanted.and_then(|of| {
                let part = self.part()?;
                let finished = part.shapes.0.get(part.finished?)?.clone();
                let faces = Faces::of(part.project.clone(), &part.outline, finished)?;
                self.project.jobs.ask(faces);
                Some(Painting { of, made: None })
            });
        }
        // What stands among the shapes is the finished part of the part
        // shown, in the order of its surfaces, or nothing.
        let shown = self.by_surface().map(Arc::as_ptr);
        if shown != self.project.painted.as_ref().map(Arc::as_ptr) {
            self.hand(self.handed());
        }
    }

    /// Which finished part is to be put in the order of its surfaces:
    /// that of the part shown, while it is shown as its to-do list.
    fn painting_of(&self) -> Option<usize> {
        self.todo_of()?;
        let part = self.part()?;
        let finished = part.shapes.0.get(part.finished?)?;
        Some(Arc::as_ptr(finished) as usize)
    }

    /// The finished part of the part shown in the order of its surfaces,
    /// once it is: nothing while the part is not shown as its to-do list.
    pub(crate) fn by_surface(&self) -> Option<&Arc<Faced>> {
        let painting = self.project.painting.as_ref()?;
        let faced = painting.made.as_ref()?.as_ref().ok()?;
        (self.painting_of() == Some(painting.of)).then_some(faced)
    }

    /// What stands over the 3D view while the part is its to-do list.
    pub(crate) fn todo_card(&self) -> Option<Element<'_, Message>> {
        let card = card(self.todo()?, self.looking.palette);
        Some(
            container(card)
                .padding(10)
                .width(Fill)
                .height(Fill)
                .align_x(iced::Left)
                .align_y(iced::Top)
                .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::tests::{told_on_mill, UNDERSIDE};
    use crate::report::{Place, Row};
    use bedev_math::P3;

    fn at(entries: &[Entry], name: &str) -> usize {
        let named = |e: &Entry| e.placed.name.as_deref() == Some(name);
        entries.iter().position(named).unwrap()
    }

    /// A row that says one thing: of a place where it is given one, and
    /// else of the surface.
    fn row(statement: usize, said: &str, at: Option<P3>) -> Row {
        let place = at.map(|at| Place {
            said: said.to_string(),
            at,
            alike: Vec::new(),
        });
        Row {
            statement,
            word: "surface",
            name: String::new(),
            said: Vec::from_iter(at.is_none().then(|| said.to_string())),
            places: Vec::from_iter(place),
            at,
        }
    }

    #[test]
    fn a_surface_is_not_cut_left_standing_or_cut_by_what_is_told_and_reported_of_it() {
        // `Deck` has a run its setup reaches, and `Belly` one its setup
        // does not, which cuts nothing.
        let entries = told_on_mill(UNDERSIDE);
        let (deck, belly) = (at(&entries, "Deck"), at(&entries, "Belly"));
        let none = Grouped::default();
        let todo = Todo::of(&entries, &none, false);
        assert_eq!(todo.done(deck), Some(Done::Cut));
        assert_eq!(todo.done(belly), Some(Done::NotCut));
        // Only what a run may be pointed at is listed.
        assert_eq!(todo.all(), 2);
        assert!(todo.done(at(&entries, "T1")).is_none());
        assert_eq!(todo.said(), "1 of 2 cut");
        assert!(!todo.measured);

        // What the report says stands on a surface a run is pointed at
        // makes it left standing, and why is what the report says of the
        // thickest place on it, which is the place to mark.
        let place = Some(P3::new(1.0, 2.0, -2.0));
        const STANDS: &str =
            "0.400 mm stands on `Deck` at (1.000, 2.000, -2.000): why is not known";
        let grouped = Grouped {
            rows: vec![
                row(deck, STANDS, place),
                row(belly, "not cut: no run is pointed at it", None),
            ],
            elsewhere: Vec::new(),
        };
        let todo = Todo::of(&entries, &grouped, true);
        assert_eq!(todo.done(deck), Some(Done::Standing));
        assert_eq!((todo.why(deck), todo.place(deck)), (Some(STANDS), place));
        assert_eq!(todo.place(belly), None);
        assert_eq!(todo.done(belly), Some(Done::NotCut));
        assert_eq!(todo.why(belly), Some("not cut: no run is pointed at it"));
        assert_eq!(todo.said(), "0 of 2 cut");
        assert_eq!(
            Done::ALL.map(|done| todo.count(done)),
            [1, 1, 0],
            "not cut, left standing, cut"
        );

        // A row that says only what was not judged of a tool leaves the
        // surface cut, with no why.
        let grouped = Grouped {
            rows: vec![row(deck, "`T1` does not state its holder", None)],
            elsewhere: Vec::new(),
        };
        let todo = Todo::of(&entries, &grouped, true);
        assert_eq!((todo.done(deck), todo.why(deck)), (Some(Done::Cut), None));
    }

    #[test]
    fn the_report_s_own_rows_say_why_a_surface_is_not_cut() {
        let project = bedev_project::Project::read(UNDERSIDE).unwrap();
        let entries = told_on_mill(UNDERSIDE);
        let grouped = report::grouped(&entries, &project, None);
        let todo = Todo::of(&entries, &grouped, false);
        let belly = at(&entries, "Belly");
        let said = grouped.rows.iter().find(|row| row.statement == belly);
        assert_eq!(todo.why(belly), said.and_then(Row::first));
        assert_eq!(todo.why(belly), Some("not cut: no run is pointed at it"));
    }
}
