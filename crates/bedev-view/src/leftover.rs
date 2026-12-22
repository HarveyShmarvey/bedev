//! The stock coloured by how far it stands off the finished part: at
//! size, left standing, the more the warmer, or gouged.
//!
//! How far is the core's to say: each vertex of the stock's surface, as
//! the stock draws it, is asked of `Project::finished`, off the thread
//! that draws. The triangles are then put in the order of their bands, so
//! that one shape is drawn once for each band in that band's colour.
//!
//! The stock's surface is a picture of its field, placed to within a
//! cell, so nothing nearer the finished part than a cell is told apart
//! from it: the bands are cells wide, and the legend says them in
//! millimetres.

use std::sync::Arc;
use std::thread::JoinHandle;

use bedev_math::P3;
use bedev_project::Project;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, opaque, row, text, Space};
use iced::{Center, Element, Fill};

use crate::away::away;
use crate::caught::{caught, joined, Panicked};
use crate::facts::length;
use crate::palette::Palette;
use crate::part::Paint;
use crate::scene::Shape;
use crate::{report, Message, Window, STATUS};

/// How far the stock's surface stands off the finished part, as it is
/// told apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Band {
    /// Inside the finished part by more than is told apart.
    Gouged,
    /// On the finished part, as nearly as is told apart.
    AtSize,
    /// Outside the finished part: a little, more, and more than that.
    Left(Thick),
}

/// How much is left standing, as it is told apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Thick {
    Thin,
    Thicker,
    Thickest,
}

impl Band {
    /// Every band, in the order a coloured shape holds them.
    pub const ALL: [Band; 5] = [
        Band::AtSize,
        Band::Left(Thick::Thin),
        Band::Left(Thick::Thicker),
        Band::Left(Thick::Thickest),
        Band::Gouged,
    ];

    fn place(self) -> usize {
        match self {
            Band::AtSize => 0,
            Band::Left(Thick::Thin) => 1,
            Band::Left(Thick::Thicker) => 2,
            Band::Left(Thick::Thickest) => 3,
            Band::Gouged => 4,
        }
    }
}

/// Where one band ends and the next begins, in millimetres off the
/// finished part.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// Nothing nearer the finished part than this, either side of it, is
    /// told apart from it.
    pub at_size: f64,
    /// What is left standing is thicker past this, and thickest past the
    /// second.
    pub thicker: [f64; 2],
}

impl Limits {
    /// The limits for a stock of cells this size: at size within a cell,
    /// and thicker past two cells and past four.
    pub fn of(cell: f64) -> Limits {
        Limits {
            at_size: cell,
            thicker: [2.0 * cell, 4.0 * cell],
        }
    }

    /// The band of what stands `off` the finished part: outside it when
    /// more than nought, inside it when less.
    pub fn band(&self, off: f64) -> Band {
        if off < -self.at_size {
            Band::Gouged
        } else if off <= self.at_size {
            Band::AtSize
        } else if off <= self.thicker[0] {
            Band::Left(Thick::Thin)
        } else if off <= self.thicker[1] {
            Band::Left(Thick::Thicker)
        } else {
            Band::Left(Thick::Thickest)
        }
    }

    /// What the legend says a band is.
    pub fn says(&self, band: Band) -> String {
        let [thicker, thickest] = self.thicker.map(length);
        let at_size = length(self.at_size);
        match band {
            Band::Gouged => format!("gouged, over {at_size} mm"),
            Band::AtSize => format!("at size, within {at_size} mm"),
            Band::Left(Thick::Thin) => format!("left standing, to {thicker} mm"),
            Band::Left(Thick::Thicker) => format!("left standing, to {thickest} mm"),
            Band::Left(Thick::Thickest) => format!("left standing, over {thickest} mm"),
        }
    }
}

/// A stock's surface with its triangles in the order of their bands.
#[derive(Debug, PartialEq)]
pub struct Coloured {
    /// The stock's own vertices, and its triangles a band after another.
    pub shape: Arc<Shape>,
    /// Where among the shape's indices each band begins, in the order of
    /// [`Band::ALL`], and where the last ends.
    pub from: [u32; Band::ALL.len() + 1],
    pub limits: Limits,
}

impl Coloured {
    /// The indices of the shape that are a band's triangles, from the
    /// first up to the second. Nothing where the band has none.
    pub fn of(&self, band: Band) -> Option<[u32; 2]> {
        let at = band.place();
        let some = [self.from[at], self.from[at + 1]];
        (some[0] < some[1]).then_some(some)
    }
}

/// The surface of a stock, `stock`, with its triangles in the order of
/// their bands. `off` says how far a point stands off the finished part,
/// more than nought outside it. A triangle is of the band its three
/// corners stand in between them.
pub fn coloured(stock: &Shape, limits: Limits, off: &(dyn Fn(P3) -> f64 + Sync)) -> Coloured {
    // The vertices are asked a share at a time, side by side.
    let shares = bedev_stock::most_threads().max(1);
    let each = stock.vertices.len().div_ceil(shares).max(1);
    let asked = bedev_stock::side_by_side(stock.vertices.chunks(each).len(), |share| {
        let vertices = &stock.vertices[share * each..];
        let vertices = &vertices[..each.min(vertices.len())];
        let stands = |v: &[f32; 6]| off(P3::new(v[0].into(), v[1].into(), v[2].into()));
        vertices.iter().map(stands).collect::<Vec<f64>>()
    });
    let stands: Vec<f64> = asked.into_iter().flatten().collect();
    let band = |triangle: &[u32; 3]| {
        let sum: f64 = triangle
            .iter()
            .map(|corner| stands.get(*corner as usize).copied().unwrap_or(0.0))
            .sum();
        limits.band(sum / 3.0).place()
    };
    let triangles = stock.indices.as_chunks::<3>().0;
    let bands: Vec<usize> = triangles.iter().map(band).collect();
    let mut from = [0u32; Band::ALL.len() + 1];
    for band in &bands {
        from[band + 1] += 3;
    }
    for at in 1..from.len() {
        from[at] += from[at - 1];
    }
    let mut next = from;
    let mut indices = vec![0u32; triangles.len() * 3];
    for (triangle, band) in triangles.iter().zip(&bands) {
        let at = next[*band] as usize;
        indices[at..at + 3].copy_from_slice(triangle);
        next[*band] += 3;
    }
    Coloured {
        shape: Arc::new(Shape {
            lines: false,
            vertices: stock.vertices.clone(),
            indices,
        }),
        from,
        limits,
    }
}

/// Which stock is coloured: the reading of the part it is a stage of, and
/// the stage.
pub type Of = (u64, usize);

/// The stock of one stage being coloured, or coloured.
#[derive(Debug)]
pub struct Colouring {
    pub of: Of,
    /// The thread colouring it, until it has.
    making: Option<JoinHandle<Result<Coloured, Panicked>>>,
    /// The stock coloured, once it is, or why it was not.
    pub made: Option<Result<Arc<Coloured>, Panicked>>,
}

impl Colouring {
    /// Begins colouring `stock`, a stage's stock of `project`, on a thread
    /// of its own. Nothing where the project's blank has no cells to say
    /// how finely the stock is drawn.
    pub fn begin(of: Of, project: Arc<Project>, stock: Arc<Shape>) -> Option<Colouring> {
        let limits = Limits::of(project.fineness(0.0).ok()?.cell);
        let making = std::thread::Builder::new()
            .name("bedev colours".to_string())
            .spawn(move || caught(|| coloured(&stock, limits, &|p| project.finished(p))));
        Some(Colouring {
            of,
            making: making.ok(),
            made: None,
        })
    }

    /// True while the stock is still being coloured.
    pub fn making(&self) -> bool {
        self.making.is_some()
    }

    /// Takes in the stock coloured once its thread has ended. True when
    /// it just has.
    pub fn land(&mut self) -> bool {
        if !self.making.as_ref().is_some_and(JoinHandle::is_finished) {
            return false;
        }
        let made = self.making.take().map(|making| joined(making).flatten());
        self.made = made.map(|made| made.map(Arc::new));
        true
    }

    /// The stock coloured, once it is.
    pub fn coloured(&self) -> Option<&Arc<Coloured>> {
        self.made.as_ref()?.as_ref().ok()
    }
}

/// The word of the switch that colours the stock.
pub const WORD: &str = "leftover";

/// The legend that stands over the 3D view while the stock is coloured:
/// each band's colour and what it means, in millimetres, the thickest
/// first and what is gouged last. While the stock is still being coloured
/// it says so, and why when it could not be.
pub fn legend<'a>(colouring: &'a Colouring, palette: Palette) -> Element<'a, Message> {
    let small = |said: String| text(said).size(STATUS).wrapping(Wrapping::None);
    let mut rows = column![report::heading(WORD, palette)].spacing(3);
    match &colouring.made {
        None => rows = rows.push(small(report::MEASURING.to_string()).color(palette.quiet)),
        Some(Err(why)) => {
            rows = rows.push(
                text(why.to_string())
                    .size(STATUS)
                    .color(palette.fault)
                    .wrapping(Wrapping::WordOrGlyph),
            );
        }
        Some(Ok(coloured)) => {
            let order = [
                Band::Left(Thick::Thickest),
                Band::Left(Thick::Thicker),
                Band::Left(Thick::Thin),
                Band::AtSize,
                Band::Gouged,
            ];
            for band in order {
                let patch = container(Space::new().width(9).height(9))
                    .style(move |_| palette.swatch(palette.off(band)));
                // A band the stock has none of is said quietly.
                let said = small(coloured.limits.says(band));
                let said = match coloured.of(band) {
                    Some(_) => said,
                    None => said.color(palette.quiet),
                };
                rows = rows.push(row![patch, said].spacing(6).align_y(Center));
            }
        }
    }
    opaque(
        container(rows)
            .padding([6, 9])
            .max_width(260)
            .style(move |_| palette.card()),
    )
}

impl Window {
    /// The stock of the stage shown, coloured, once it is: nothing while
    /// the leftover is not shown, or is that of another stage.
    pub(crate) fn coloured(&self) -> Option<&Arc<Coloured>> {
        let colouring = self.leftover.as_ref()?;
        let coloured = colouring.coloured()?;
        (self.colouring_of() == Some(colouring.of)).then_some(coloured)
    }

    /// Which stock is to be coloured: that of the stage shown, while the
    /// leftover is shown and the part has runs planned.
    fn colouring_of(&self) -> Option<Of> {
        let part = self.part().filter(|part| !part.bare)?;
        let shown = self.layers.seen == crate::views::Seen::Leftover;
        shown.then_some((part.reading, self.stage))
    }

    /// The shape of the stock of the stage shown.
    fn stage_stock(&self) -> Option<Arc<Shape>> {
        let part = self.part()?;
        let drawn = &part.stages.get(self.stage)?.drawn;
        let (shape, _) = drawn.iter().find(|(_, paint)| *paint == Paint::Stock)?;
        part.shapes.0.get(*shape).cloned()
    }

    /// A frame has come: the stock of the stage shown is coloured, off
    /// this thread, while the leftover is shown, and handed to the
    /// graphics card once it is. One stock is coloured at a time, so that
    /// stages gone through quickly do not each take every core.
    pub(crate) fn colour(&mut self) {
        let wanted = self.colouring_of();
        let landed = self.leftover.as_mut().is_some_and(Colouring::land);
        let has = self.leftover.as_ref().map(|colouring| colouring.of);
        let making = self.leftover.as_ref().is_some_and(Colouring::making);
        if has != wanted && !making {
            away(self.leftover.take());
            self.leftover = wanted.and_then(|of| {
                let project = self.part()?.project.clone();
                Colouring::begin(of, project, self.stage_stock()?)
            });
        }
        // What stands among the shapes is the stock of the stage shown,
        // coloured, or nothing.
        let shown = self.coloured().map(Arc::as_ptr);
        if landed || shown != self.tinted.as_ref().map(Arc::as_ptr) {
            self.hand(self.handed());
        }
    }

    /// The legend over the 3D view, while the leftover is shown.
    pub(crate) fn legend(&self) -> Option<Element<'_, Message>> {
        let colouring = self.leftover.as_ref()?;
        self.colouring_of()?;
        let legend = legend(colouring, self.palette);
        Some(
            container(legend)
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

    /// A strip of four triangles along x, at heights that put each in a
    /// band of its own, and a fifth under the part.
    fn strip() -> Shape {
        let mut shape = Shape {
            lines: false,
            vertices: Vec::new(),
            indices: Vec::new(),
        };
        for (at, high) in [5.0f32, 0.0, 3.0, 1.5, -2.0].into_iter().enumerate() {
            let x = at as f32;
            let first = shape.vertices.len() as u32;
            for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)] {
                shape.vertices.push([x + dx, dy, high, 0.0, 0.0, 1.0]);
            }
            shape.indices.extend([first, first + 1, first + 2]);
        }
        shape
    }

    #[test]
    fn every_triangle_is_kept_and_stands_among_those_of_its_band() {
        let stock = strip();
        // The finished part is everything under z = 0.
        let made = coloured(&stock, Limits::of(1.0), &|p| p.z);
        assert_eq!(made.shape.vertices, stock.vertices);
        assert_eq!(made.from, [0, 3, 6, 9, 12, 15]);
        let high = |band: Band| {
            let [from, to] = made.of(band).expect("the band has a triangle");
            assert_eq!(to - from, 3);
            let corner = made.shape.indices[from as usize] as usize;
            made.shape.vertices[corner][2]
        };
        assert_eq!(high(Band::AtSize), 0.0);
        assert_eq!(high(Band::Left(Thick::Thin)), 1.5);
        assert_eq!(high(Band::Left(Thick::Thicker)), 3.0);
        assert_eq!(high(Band::Left(Thick::Thickest)), 5.0);
        assert_eq!(high(Band::Gouged), -2.0);
        // Every triangle is there once, with its corners in their order.
        let mut was: Vec<[u32; 3]> = stock.indices.as_chunks::<3>().0.to_vec();
        let mut is: Vec<[u32; 3]> = made.shape.indices.as_chunks::<3>().0.to_vec();
        was.sort_unstable();
        is.sort_unstable();
        assert_eq!(was, is);
    }

    #[test]
    fn a_band_ends_where_the_legend_says_it_does() {
        let limits = Limits::of(0.5);
        assert_eq!(limits.band(0.5), Band::AtSize);
        assert_eq!(limits.band(-0.5), Band::AtSize);
        assert_eq!(limits.band(-0.51), Band::Gouged);
        assert_eq!(limits.band(0.51), Band::Left(Thick::Thin));
        assert_eq!(limits.band(1.0), Band::Left(Thick::Thin));
        assert_eq!(limits.band(2.0), Band::Left(Thick::Thicker));
        assert_eq!(limits.band(2.01), Band::Left(Thick::Thickest));
        assert_eq!(limits.says(Band::AtSize), "at size, within 0.5 mm");
        assert_eq!(limits.says(Band::Gouged), "gouged, over 0.5 mm");
        assert_eq!(
            limits.says(Band::Left(Thick::Thin)),
            "left standing, to 1 mm"
        );
        assert_eq!(
            limits.says(Band::Left(Thick::Thicker)),
            "left standing, to 2 mm"
        );
        assert_eq!(
            limits.says(Band::Left(Thick::Thickest)),
            "left standing, over 2 mm"
        );
    }

    #[test]
    fn a_stock_with_no_triangles_is_coloured_as_nothing() {
        let none = Shape {
            lines: false,
            vertices: Vec::new(),
            indices: Vec::new(),
        };
        let made = coloured(&none, Limits::of(1.0), &|p| p.z);
        assert_eq!(made.from, [0; 6]);
        assert!(Band::ALL.iter().all(|band| made.of(*band).is_none()));
    }
}
