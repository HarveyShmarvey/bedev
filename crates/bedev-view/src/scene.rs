//! What the 3D view can draw: shapes, as the graphics card reads them.

use std::sync::Arc;

/// Floats to a vertex: where it is, then which way its surface looks.
pub const FLOATS: usize = 6;

/// Triangles lit by their normals, or line segments or triangles in one
/// flat colour.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    /// True when `indices` names line segments, two to each; false when it
    /// names triangles, three to each, counter-clockwise from outside.
    pub lines: bool,
    /// A vertex of a line has no normal: its last three floats are zero.
    /// So have the vertices of triangles drawn in one flat colour, which
    /// are seen from either side.
    pub vertices: Vec<[f32; FLOATS]>,
    pub indices: Vec<u32>,
}

/// Every shape a view draws from. Each shape is shared by reference so a
/// reload sends only the shapes that changed to the graphics card.
#[derive(Debug, PartialEq)]
pub struct Shapes(pub Vec<Arc<Shape>>);

/// A matrix as the graphics card reads it: four columns of four.
pub type Matrix = [[f32; 4]; 4];

/// One shape as a frame shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drawn {
    /// Which of the view's shapes.
    pub shape: usize,
    /// Takes the shape to where it stands.
    pub placed: Matrix,
    /// A colour that covers less than all of what is behind it is drawn
    /// over what the frame has drawn before it, and hides nothing drawn
    /// after it.
    pub colour: [f32; 4],
    /// True when the shape is drawn whatever stands before it.
    pub through: bool,
    /// How wide the shape's lines are drawn, in the window's own pixels.
    /// Triangles have no use for it.
    pub width: f32,
    /// Which of the shape's line segments are drawn, from the first of
    /// these up to the second, or all of them. Of triangles, which of
    /// the indices that name their corners.
    pub some: Option<[u32; 2]>,
}

/// Several shapes a frame shows as one thing in one colour, where they
/// stand: a stock's surface in blocks.
#[derive(Debug, Clone, PartialEq)]
pub struct Blocks {
    /// Where among the view's shapes the first block that can be named
    /// is.
    pub first: usize,
    /// The blocks shown, each by how far after the first it is.
    pub shown: Arc<[u32]>,
    /// A colour that covers less than all of what is behind it is seen
    /// through, as a shape of that colour is.
    pub colour: [f32; 4],
    /// How many of the frame's other shapes are drawn before the blocks.
    pub after: usize,
}

/// Where a frame is seen from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Eye {
    /// Takes a point to the eye's own frame, where the eye is at the origin
    /// looking down -Z with +Y up.
    pub seen: Matrix,
    /// Radians from the top of the picture to the bottom.
    pub fov: f32,
    /// How far from the eye the nearest and farthest things drawn are.
    pub near: f32,
    pub far: f32,
}
