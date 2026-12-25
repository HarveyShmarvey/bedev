//! What a proposal left out, pressed to see why: the eye goes to the
//! hole, and the tool that does not go into it stands at its mouth.

use std::sync::Arc;

use bedev_math::{P3, V3};
use bedev_project::{Library, Project, Skip, Skipped};

use crate::facts::Facts;
use crate::part::Paint;
use crate::report::Mark;
use crate::revolved::{self, Of};
use crate::scene::{Matrix, Shape};
use crate::Window;

/// A tool that does not fit a hole, as the 3D view draws one: a shape for
/// each part of it it has.
#[derive(Debug, PartialEq)]
pub struct Misfit(pub Vec<(Arc<Shape>, Paint)>);

impl Misfit {
    /// The tool the core says does not fit the hole it left out, made to
    /// be drawn. Nothing where it names no tool, or does not say that the
    /// one it names is what does not fit.
    pub fn of(skipped: &Skipped, project: &Project, library: &Library) -> Option<Arc<Self>> {
        let Skip::TapHole {
            tool,
            library: kept,
            ..
        } = &skipped.why
        else {
            return None;
        };
        let mut named = library.tools.iter().map(|tool| &tool.tool);
        let named = match kept {
            true => named.find(|named| named.name == *tool),
            false => project.tools.iter().find(|named| named.name == *tool),
        };
        let shapes = Of::ALL.into_iter().zip(revolved::shapes(&named?.tool));
        let shapes = shapes.filter_map(|(of, shape)| Some((Arc::new(shape?), Paint::Tool(of))));
        Some(Arc::new(Self(shapes.collect())))
    }
}

/// A row of what was left out that is looked at.
#[derive(Debug, Clone)]
pub struct Looked {
    /// Which of what was left out.
    row: usize,
    /// The hole's mouth, which is marked.
    mouth: P3,
    /// The hole's axis, out of its mouth.
    axis: V3,
    /// The tool that does not fit it, when the core says one does not.
    tool: Option<Arc<Misfit>>,
}

/// A tool that does not fit, and where it stands.
pub type Standing = (Arc<Misfit>, Matrix);

impl Window {
    /// Shows why the hole of a statement was left out, in a row of what
    /// was: its mouth is marked and seen, and the tool that does not fit
    /// it stands there. Pressed again, as it was before. A statement that
    /// is no hole has no place the core says, and what was looked at
    /// before it is no longer.
    pub(crate) fn look_why(
        &mut self,
        row: usize,
        statement: Option<usize>,
        tool: Option<Arc<Misfit>>,
    ) {
        let entry = statement.and_then(|at| self.entries().get(at));
        let hole = match entry.and_then(|entry| entry.told.facts.as_ref()) {
            Some(Facts::Hole(hole)) => Some((hole.mouth, hole.heights.axis)),
            _ => None,
        };
        let was = self
            .looking
            .looked
            .take()
            .filter(|was| self.looking.marked == Some(was.mouth));
        match (hole, was) {
            (Some((mouth, axis)), was) if was.as_ref().is_none_or(|was| was.row != row) => {
                // Another row of the same hole marks it still.
                if self.looking.marked != Some(mouth) {
                    self.mark(Mark::place(mouth));
                }
                self.looking.looked = Some(Looked {
                    row,
                    mouth,
                    axis,
                    tool,
                });
            }
            (_, Some(was)) => self.mark(Mark::place(was.mouth)),
            (_, None) => {}
        }
    }

    /// The row of what was left out that is looked at, while the place
    /// it marked is.
    pub(crate) fn looked(&self) -> Option<usize> {
        let looked = self.looking.looked.as_ref()?;
        (self.project.proposing.is_some() && self.looking.marked == Some(looked.mouth))
            .then_some(looked.row)
    }

    /// The tool that is to stand in the 3D view because it does not fit.
    pub(crate) fn misfit(&self) -> Option<Standing> {
        self.looked()?;
        let looked = self.looking.looked.as_ref()?;
        let at = |x: f64, y: f64, z: f64| [x as f32, y as f32, z as f32];
        let (mouth, axis) = (looked.mouth, looked.axis);
        let placed = revolved::standing(at(mouth.x, mouth.y, mouth.z), at(axis.x, axis.y, axis.z));
        Some((looked.tool.clone()?, placed))
    }

    /// Has the tool that does not fit stand among the shapes handed to
    /// the graphics card while it is shown, and no longer.
    pub(crate) fn stand(&mut self) {
        let same = match (&self.misfit(), &self.project.stood) {
            (Some((tool, placed)), Some((stood, at))) => Arc::ptr_eq(tool, stood) && placed == at,
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.hand(self.handed());
        }
    }
}
