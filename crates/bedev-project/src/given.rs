//! Which fields a statement needs, and which it has no place for, past
//! what its kind always needs and may have, given what its other fields
//! say. The reader refuses a statement by these rules, and something that
//! offers a statement to be filled in asks the same rules before anything
//! is written, so the two never disagree.

use bedev_surface::ToolSide;
use bedev_tool::Kind;

use crate::takes::{chosen, ENTRIES, SIDES, WEARS};
use crate::{Fault, Line, Project, SurfaceKind, Takes};

/// Where a setup's part x and z point on the machine: both, or neither.
pub(crate) const TURNED: [&str; 2] = ["x", "z"];

/// How deep a drill goes at a time, and how far above where it left off
/// it comes back down to: both, or neither.
pub(crate) const PECKED: [&str; 2] = ["peck", "back"];

/// How deep a spot is: its depth, or in its place one of the others.
pub(crate) const SPOT_DEEP: [&str; 3] = ["depth", "mouth", "chamfer"];

/// Fields a statement has all of or none of, by its kind of statement
/// and its kind word.
const TOGETHER: [(Line, Option<&str>, &[&str]); 2] = [
    (Line::Setup, None, &TURNED),
    (Line::Run, Some("Drill"), &PECKED),
];

/// Fields of walls that have no place beside each other, and the fault
/// walls with both are refused with: where one of them is given, the
/// other is refused. The edge at the walls' high end is broken one way
/// or not, and walls that end in a drill's point are a hole's, whose
/// mouth no run breaks, whose foot has no round, and in which nothing
/// stands.
pub(crate) const APART: [(&str, &str, Fault); 5] = [
    (
        "chamfer",
        "round",
        Fault::NotBoth {
            one: "chamfer",
            other: "round",
        },
    ),
    (
        "point",
        "chamfer",
        Fault::NotBoth {
            one: "point",
            other: "chamfer",
        },
    ),
    (
        "point",
        "round",
        Fault::NotBoth {
            one: "point",
            other: "round",
        },
    ),
    ("point", "foot_round", Fault::PointedFoot),
    ("point", "less", Fault::PointedLess),
];

/// Whether walls may end in a drill's point, given the side of them the
/// tool is on and whether their loop is a circle, each where it is
/// known: only the walls of a circle with the tool inside them do.
pub(crate) fn may_point(side: Option<ToolSide>, circle: Option<bool>) -> bool {
    side != Some(ToolSide::Outside) && circle != Some(false)
}

/// Whether the path of a run of this kind, by its kind word, that cuts
/// this surface goes round an arc it writes as chords, and so states how
/// far its chords may lie from the arc. `helix` is whether it comes down
/// a helix. None for a run that states no chord, and for a surface it
/// does not cut.
///
/// A tool goes round a corner that points at it on an arc written as
/// chords: every corner for a tool outside walls, and for a tool inside
/// an outline the corners where it turns inward. It goes beside an arc of
/// the outline on an arc, and a helix is written as chords too.
pub(crate) fn has_arc(run: &str, surface: &SurfaceKind, helix: bool) -> Option<bool> {
    Some(match (run, surface) {
        ("Pocket", SurfaceKind::Region(_)) => surface.goes_round() || helix,
        ("Side", SurfaceKind::Extrude(_)) => surface.goes_round() || helix,
        ("Edge", SurfaceKind::Extrude(_)) | ("Side", SurfaceKind::Ruled(_)) => surface.goes_round(),
        _ => return None,
    })
}

impl SurfaceKind {
    /// Whether a tool that goes round the surface goes round a corner
    /// or along an arc: round every corner of walls it is outside, and
    /// round the corners of a loop it is inside where the loop turns
    /// inward, or beside an arc of it. A region's islands turn inward.
    pub(crate) fn goes_round(&self) -> bool {
        match self {
            SurfaceKind::Region(floor) => !floor.is_convex() || floor.has_arc(),
            SurfaceKind::Extrude(walls) => {
                walls.tool_side() == ToolSide::Outside || !walls.is_convex() || walls.has_arc()
            }
            SurfaceKind::Ruled(walls) => {
                walls.tool_side() == ToolSide::Outside
                    || [walls.low(), walls.high()]
                        .iter()
                        .any(|outline| !outline.is_convex() || outline.has_arc())
            }
        }
    }
}

/// Whether walls with the tool on this side state the loop they stand
/// inside, given whether they leave loops out of the space on the tool's
/// side. Walls with the tool inside them stand inside none, and walls
/// with the tool outside them that leave loops out need one to bound
/// that space. None where they may state one or not.
pub(crate) fn within(side: ToolSide, less: bool) -> Option<bool> {
    match side {
        ToolSide::Inside => Some(false),
        ToolSide::Outside if less => Some(true),
        ToolSide::Outside => None,
    }
}

impl Takes {
    /// The fields of it that go together with this one, this one among
    /// them: it has all of them or none. Empty for a field that goes
    /// alone, and one it does not have.
    pub fn together(&self, field: &str) -> &'static [&'static str] {
        self.groups()
            .find(|fields| fields.contains(&field))
            .unwrap_or(&[])
    }

    /// The groups of its fields it has all of or none of.
    fn groups(&self) -> impl Iterator<Item = &'static [&'static str]> + '_ {
        let ours = TOGETHER
            .iter()
            .filter(|(line, kind, _)| *line == self.line && *kind == self.kind)
            .map(|(_, _, fields)| *fields);
        let tool = self.tool().map_or(&[][..], Kind::together);
        let has = |field: &&str| self.needs.contains(field) || self.may.contains(field);
        ours.chain(tool.iter().copied())
            .filter(move |fields| fields.iter().all(has))
    }

    /// The kind of tool it is. None for a statement that is no tool.
    fn tool(&self) -> Option<Kind> {
        match (self.line, self.kind) {
            (Line::Tool, Some(word)) => Kind::named(word),
            _ => None,
        }
    }

    /// Past the fields it always needs, those it needs given what these
    /// fields say, whether they are filled in yet or not. `given` is each
    /// field filled in so far with its text, and a field whose text is
    /// empty is as if it were not. `project` is the project it goes
    /// into, whose things its fields name.
    ///
    /// A field the reader refuses as not given is among them, once the
    /// fields its refusal follows from are filled in.
    pub fn needs_given(&self, project: &Project, given: &[(&str, &str)]) -> Vec<&'static str> {
        let rules = self.rules(project, given);
        rules
            .into_iter()
            .filter(|(_, has)| *has)
            .map(|(f, _)| f)
            .collect()
    }

    /// The fields it may have that it has no place for, given what these
    /// fields say. `given` and `project` are as for
    /// [`Takes::needs_given`]. A field among them that is given is
    /// refused when the statement is read.
    pub fn refuses_given(&self, project: &Project, given: &[(&str, &str)]) -> Vec<&'static str> {
        let rules = self.rules(project, given);
        rules
            .into_iter()
            .filter(|(_, has)| !*has)
            .map(|(f, _)| f)
            .collect()
    }

    /// Each field what is given says it has or has not, with true where
    /// it has it.
    fn rules(&self, project: &Project, given: &[(&str, &str)]) -> Vec<(&'static str, bool)> {
        let said = |field: &str| {
            given
                .iter()
                .find(|(name, _)| *name == field)
                .map(|(_, text)| text.trim())
                .filter(|text| !text.is_empty())
        };
        let mut rules = Vec::new();
        for fields in self.groups() {
            if fields.iter().any(|field| said(field).is_some()) {
                rules.extend(fields.iter().map(|field| (*field, true)));
            }
        }
        if let Some(tool) = self.tool() {
            for (field, by) in tool.needed_by() {
                if by.iter().any(|field| said(field).is_some()) {
                    rules.push((field, true));
                }
            }
        }
        match (self.line, self.kind) {
            (Line::Run, Some(run)) => {
                // A run that may say how it comes down and does not comes
                // straight down.
                let unsaid = (self.may.contains(&"entry") && said("entry").is_none())
                    .then_some(ENTRIES[0].1);
                let entry = said("entry")
                    .and_then(|word| chosen(&ENTRIES, word))
                    .or(unsaid);
                if let (Some(has), true) = (entry, self.may.contains(&"ramp")) {
                    let mut fields: Vec<&str> =
                        ENTRIES.iter().flat_map(|(_, f)| *f).copied().collect();
                    fields.sort_unstable();
                    fields.dedup();
                    rules.extend(
                        fields
                            .into_iter()
                            .map(|field| (field, has.contains(&field))),
                    );
                }
                let target = self.target().and_then(|(field, _)| said(field));
                let surface =
                    target.and_then(|name| project.surfaces.iter().find(|s| s.name == name));
                if let (Some(surface), true) = (surface, self.may.contains(&"chord")) {
                    let helix = said("entry") == Some("helix");
                    rules.extend(has_arc(run, &surface.kind, helix).map(|has| ("chord", has)));
                }
                // Walls that lean stand on no floor, and what is cut of
                // them is no walls a floor ends at: the stock left on
                // them is said by another word than that on walls that
                // stand square. There that word is an old one, read as
                // the one that took its place and offered to no one.
                if let (Some(surface), "Side") = (surface, run) {
                    let ruled = matches!(surface.kind, SurfaceKind::Ruled(_));
                    rules.extend(
                        [
                            ("leave_wall", !ruled),
                            ("leave_floor", !ruled),
                            ("leave", ruled),
                        ]
                        .into_iter()
                        .filter(|(_, has)| !has),
                    );
                }
                // Wear compensation comes on and goes off during a lead.
                if said("wear").and_then(|word| chosen(&WEARS, word)) == Some(true) {
                    rules.push(("lead", true));
                }
                if run == "Spot" {
                    // Where one way of saying how deep is given, the
                    // others have no place.
                    match SPOT_DEEP.iter().find(|field| said(field).is_some()) {
                        Some(given) => {
                            let others = SPOT_DEEP.iter().filter(|field| *field != given);
                            rules.extend(others.map(|field| (*field, false)));
                        }
                        None => rules.push(("depth", true)),
                    }
                }
            }
            // A feed for the ways through air ends at a stated height.
            (Line::Setup, _) if said("fast_feed").is_some() => {
                rules.push(("feed_height", true));
            }
            (Line::Surface, Some("Extrude")) => {
                let side = said("side").and_then(|word| chosen(&SIDES, word));
                let has = side.and_then(|side| within(side, said("less").is_some()));
                rules.extend(has.map(|has| ("within", has)));
                for (one, other, _) in APART {
                    for (given, refused) in [(one, other), (other, one)] {
                        if said(given).is_some() {
                            rules.push((refused, false));
                        }
                    }
                }
                let curve =
                    said("loop").and_then(|name| project.curves.iter().find(|c| c.name == name));
                let circle = curve.map(|curve| curve.circle().is_some());
                if !may_point(side, circle) {
                    rules.push(("point", false));
                }
            }
            _ => {}
        }
        // What it always needs, and what it has no place for whatever is
        // said, are not past what its kind says.
        rules.retain(|(field, _)| self.may.contains(field));
        rules
    }
}

#[cfg(test)]
mod tests;
