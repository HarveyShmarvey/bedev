//! What a proposal left out, pressed to see why: the eye goes to the
//! place the reason is at, or to where the whole surface is seen when the
//! reason is at none, and the tool that does not go into a hole stands at
//! its mouth.

use std::sync::Arc;

use bedev_math::{P3, V3};
use bedev_project::{Library, Project, Refusal, Skip, Skipped};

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

/// A tool that does not fit, and where it stands.
pub type Standing = (Arc<Misfit>, Matrix);

/// What is seen of a row of what was left out.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Seen {
    /// The place the reason is at, which is marked.
    Place(P3),
    /// The whole of this statement, for a reason that is at no place of
    /// its own.
    Whole(usize),
}

/// A row of what was left out that is looked at.
#[derive(Debug, Clone)]
pub struct Looked {
    /// Which of what was left out.
    row: usize,
    seen: Seen,
    /// The direction a tool cutting it stands along.
    axis: V3,
    /// The tool that does not fit it, when the core says one does not.
    tool: Option<Arc<Misfit>>,
}

/// The place the reason something was left out is at, where it is at one
/// of its own: where a tool that was tried went into material, the corner,
/// the gap, the overhang or the round no tool fits, and for a hole, which
/// is left out whole, its mouth.
fn spot(skipped: &Skipped, hole: bool) -> Option<P3> {
    match &skipped.why {
        Skip::Refused(Refusal::Touches(tried)) => Some(tried.why.at),
        Skip::Corner { .. } | Skip::Gap { .. } | Skip::Overhung | Skip::FootRound { .. } => {
            Some(skipped.place)
        }
        _ => hole.then_some(skipped.place),
    }
}

impl Window {
    /// Shows why something was left out, in a row of what was. Where the
    /// reason is at a place of its own, or it is a hole, the place is
    /// marked and seen, and the tool that does not fit a hole stands at
    /// its mouth. Where it is not, the eye goes to where the surface,
    /// the statement `statement`, which is the one chosen, is seen whole
    /// from along the axis a tool cutting it stands along. Pressed again,
    /// as it was before.
    pub(crate) fn look_why(
        &mut self,
        row: usize,
        statement: Option<usize>,
        skipped: &Skipped,
        tool: Option<Arc<Misfit>>,
    ) {
        let was = self.looking.looked.take().filter(|was| self.sees(was));
        if let Some(was) = was.as_ref().filter(|was| was.row == row) {
            match was.seen {
                Seen::Place(place) => self.mark(Mark::place(place)),
                Seen::Whole(_) => self.unsee(),
            }
            return;
        }
        let entry = statement.and_then(|at| self.entries().get(at));
        let facts = entry.and_then(|entry| entry.told.facts.as_ref());
        let hole = matches!(facts, Some(Facts::Hole(_)));
        let seen = match (spot(skipped, hole), statement) {
            (Some(place), _) => {
                // Another row at the same place marks it still.
                if self.looking.marked != Some(place) {
                    self.mark(Mark::place(place));
                }
                Some(Seen::Place(place))
            }
            (None, Some(statement))
                if self.looking.chosen == Some(statement) && self.see_whole(skipped.axis) =>
            {
                Some(Seen::Whole(statement))
            }
            // Nothing is drawn of it to see: what was marked for the row
            // before is no longer.
            (None, _) => {
                let was = was.and_then(|was| match was.seen {
                    Seen::Place(place) => Some(place),
                    Seen::Whole(_) => None,
                });
                if let Some(place) = was.filter(|was| self.looking.marked == Some(*was)) {
                    self.mark(Mark::place(place));
                }
                None
            }
        };
        self.looking.looked = seen.map(|seen| Looked {
            row,
            seen,
            axis: skipped.axis,
            tool,
        });
    }

    /// Whether what a row was pressed to see is seen still: its place is
    /// the one marked, or its surface the statement chosen with no place
    /// marked.
    fn sees(&self, looked: &Looked) -> bool {
        match looked.seen {
            Seen::Place(place) => self.looking.marked == Some(place),
            Seen::Whole(statement) => {
                self.looking.marked.is_none() && self.looking.chosen == Some(statement)
            }
        }
    }

    /// The row of what was left out that is looked at, while what it was
    /// pressed to see is seen.
    pub(crate) fn looked(&self) -> Option<usize> {
        let looked = self.looking.looked.as_ref()?;
        (self.project.proposing.is_some() && self.sees(looked)).then_some(looked.row)
    }

    /// The tool that is to stand in the 3D view because it does not fit.
    pub(crate) fn misfit(&self) -> Option<Standing> {
        self.looked()?;
        let looked = self.looking.looked.as_ref()?;
        let Seen::Place(mouth) = looked.seen else {
            return None;
        };
        let at = |x: f64, y: f64, z: f64| [x as f32, y as f32, z as f32];
        let axis = looked.axis;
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
