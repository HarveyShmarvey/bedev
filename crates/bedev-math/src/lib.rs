//! Portable, deterministic math. Points, vectors, frames, snapping.
//!
//! Placeholder types. The transplant brings the old `math.rs` (portable
//! functions and `snap`) in here and reconciles these with it.

/// A point in a setup frame, millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct P3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// A direction. Callers that need unit length say so in their own docs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct V3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl V3 {
    pub const Z: V3 = V3 {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    };
}
