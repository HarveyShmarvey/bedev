//! What each path generator refuses before it looks at the stock, asked
//! on its own: of the tool, the choices and what is cut, with nothing
//! planned. Each is the first thing its generator does, so a run one of
//! these refuses is refused by planning for the same reason, and a run
//! they all pass may still be refused once the stock is looked at.

use bedev_surface::{Extrude, Region};
use bedev_tool::{Kind, Tool};

use crate::{
    Boring, Cutting, Drilling, Entry, Feeds, Hole, OpsError, Pass, Siding, Spotting, Tapping,
};

/// What [`crate::drill`] refuses before it looks at the stock.
pub fn drill_sound(holes: &[Hole], tool: &Tool, how: &Drilling) -> Result<(), OpsError> {
    crate::drill::sound(holes, tool, how).map(drop)
}

/// What [`crate::spot`] refuses before it looks at the stock.
pub fn spot_sound(holes: &[Hole], tool: &Tool, how: &Spotting) -> Result<(), OpsError> {
    crate::holes::spot_sound(holes, tool, how)
}

/// What [`crate::tap`] refuses before it looks at the stock.
pub fn tap_sound(holes: &[Hole], tool: &Tool, how: &Tapping) -> Result<(), OpsError> {
    crate::holes::tap_sound(holes, tool, how).map(drop)
}

/// What [`crate::bore`] refuses before it looks at the stock.
pub fn bore_sound(holes: &[Hole], tool: &Tool, with: Kind, how: &Boring) -> Result<(), OpsError> {
    crate::holes::bore_sound(holes, tool, with, how)
}

/// What [`crate::face`] refuses before it looks at the stock.
pub fn face_sound(flat: &Region, tool: &Tool, how: &Cutting) -> Result<(), OpsError> {
    crate::face::sound(flat, tool, how).map(drop)
}

/// What [`crate::pocket_entered`] refuses before it looks at the floor
/// or the stock.
pub fn pocket_sound(
    tool: &Tool,
    how: &Cutting,
    chord: Option<f64>,
    entry: Entry,
) -> Result<(), OpsError> {
    crate::pocket::sound(tool, how, chord, entry).map(drop)
}

/// What [`crate::side_passes`] refuses before it goes round the walls or
/// looks at the stock.
pub fn side_sound(
    walls: &Extrude,
    tool: &Tool,
    how: &Pass,
    more: &Siding,
    chord: Option<f64>,
    lead: Option<f64>,
) -> Result<(), OpsError> {
    crate::side::sound(walls, tool, how, more, chord, lead).map(drop)
}

/// What [`crate::side_worn`] refuses before it goes round the walls or
/// looks at the stock.
pub fn side_worn_sound(
    walls: &Extrude,
    tool: &Tool,
    how: &Pass,
    more: &Siding,
    chord: Option<f64>,
    lead: Option<f64>,
) -> Result<(), OpsError> {
    crate::side::worn_sound(walls, tool, how, more, chord, lead)
}

/// What [`crate::side_ruled`] refuses before it goes along the walls or
/// looks at the stock.
pub fn side_ruled_sound(
    tool: &Tool,
    how: &Pass,
    chord: Option<f64>,
    lead: Option<f64>,
) -> Result<(), OpsError> {
    crate::ruled::sound(tool, how, chord, lead).map(drop)
}

/// What [`crate::side_under`] refuses before it goes round the walls or
/// looks at the stock.
pub fn side_under_sound(
    walls: &Extrude,
    tool: &Tool,
    how: &Pass,
    stepover: Option<f64>,
    chord: Option<f64>,
    lead: Option<f64>,
) -> Result<(), OpsError> {
    crate::under::sound(walls, tool, how, stepover, chord, lead).map(drop)
}

/// What [`crate::edge`] refuses before it goes round the walls or looks
/// at the stock.
pub fn edge_sound(
    walls: &Extrude,
    tool: &Tool,
    how: &Feeds,
    lead: Option<f64>,
) -> Result<(), OpsError> {
    crate::edge::sound(walls, tool, how, lead).map(drop)
}
