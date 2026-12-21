//! Which fields a statement needs, and which it has no place for, past
//! what its kind always needs and may have, given what its other fields
//! say. The reader refuses a statement by these rules, and something that
//! offers a statement to be filled in asks the same rules before anything
//! is written, so the two never disagree.

use bedev_surface::ToolSide;
use bedev_tool::Kind;

use crate::takes::{chosen, ENTRIES, SIDES};
use crate::{Line, Project, SurfaceKind, Takes};

/// Where a setup's part x and z point on the machine: both, or neither.
pub(crate) const TURNED: [&str; 2] = ["x", "z"];

/// How deep a drill goes at a time, and how far above where it left off
/// it comes back down to: both, or neither.
pub(crate) const PECKED: [&str; 2] = ["peck", "back"];

/// Fields a statement has all of or none of, by its kind of statement
/// and its kind word.
const TOGETHER: [(Line, Option<&str>, &[&str]); 2] = [
    (Line::Setup, None, &TURNED),
    (Line::Run, Some("Drill"), &PECKED),
];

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
        ("Side" | "Edge", SurfaceKind::Extrude(_)) | ("Side", SurfaceKind::Ruled(_)) => {
            surface.goes_round()
        }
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

/// Whether a `Side` run cut with a tool of this kind states a stepover:
/// only a cutter on a neck goes round more than once.
pub(crate) fn steps_over(tool: Kind) -> bool {
    tool == Kind::TSlotCutter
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
        TOGETHER
            .iter()
            .find(|(line, kind, fields)| {
                *line == self.line && *kind == self.kind && fields.contains(&field)
            })
            .map_or(&[], |(_, _, fields)| fields)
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
        for (line, kind, fields) in TOGETHER {
            let ours = line == self.line && kind == self.kind;
            if ours && fields.iter().any(|field| said(field).is_some()) {
                rules.extend(fields.iter().map(|field| (*field, true)));
            }
        }
        match (self.line, self.kind) {
            (Line::Run, Some(run)) => {
                let entry = said("entry").and_then(|word| chosen(&ENTRIES, word));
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
                let tool =
                    said("tool").and_then(|name| project.tools.iter().find(|t| t.name == name));
                if let (Some(tool), "Side") = (tool, run) {
                    rules.push(("stepover", steps_over(tool.tool.kind)));
                }
            }
            (Line::Surface, Some("Extrude")) => {
                let side = said("side").and_then(|word| chosen(&SIDES, word));
                let has = side.and_then(|side| within(side, said("less").is_some()));
                rules.extend(has.map(|has| ("within", has)));
            }
            _ => {}
        }
        rules
    }
}

#[cfg(test)]
mod tests;
