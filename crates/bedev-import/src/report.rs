//! The sidecar's recognition report, `report.json`, as `sidecar/CONTRACT.md`
//! defines it.
//!
//! The report accounts for every face of the imported solid: each is either
//! proposed as part of a feature or unsupported with a reason. Reading it
//! checks that accounting, so a report in hand is known to be total.

use bedev_math::{P3, V3};
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::fmt;

/// The schema name every report carries.
pub const SCHEMA: &str = "bedev-recognition-report";
/// The schema version this reader understands.
pub const VERSION: i64 = 1;

/// Which axis of the model points along the setup's +z.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Up {
    XPlus,
    XMinus,
    YPlus,
    YMinus,
    #[default]
    ZPlus,
    ZMinus,
}

impl Up {
    pub const ALL: [Up; 6] = [
        Up::XPlus,
        Up::XMinus,
        Up::YPlus,
        Up::YMinus,
        Up::ZPlus,
        Up::ZMinus,
    ];

    /// The word the sidecar takes and reports: `x+`, `z-` and so on.
    pub fn word(self) -> &'static str {
        match self {
            Up::XPlus => "x+",
            Up::XMinus => "x-",
            Up::YPlus => "y+",
            Up::YMinus => "y-",
            Up::ZPlus => "z+",
            Up::ZMinus => "z-",
        }
    }

    /// The axis a word names, if it is one of the six.
    pub fn from_word(word: &str) -> Option<Up> {
        Up::ALL.into_iter().find(|up| up.word() == word)
    }

    /// Which of x, y and z the axis is, from zero.
    pub fn axis(self) -> usize {
        match self {
            Up::XPlus | Up::XMinus => 0,
            Up::YPlus | Up::YMinus => 1,
            Up::ZPlus | Up::ZMinus => 2,
        }
    }

    /// Whether it points the way its axis grows.
    pub fn positive(self) -> bool {
        matches!(self, Up::XPlus | Up::YPlus | Up::ZPlus)
    }

    /// The same axis pointing the other way.
    pub fn opposite(self) -> Up {
        Up::along(self.axis(), !self.positive())
    }

    /// The axis with this number, from zero, pointing this way.
    pub fn along(axis: usize, positive: bool) -> Up {
        match (axis, positive) {
            (0, true) => Up::XPlus,
            (0, false) => Up::XMinus,
            (1, true) => Up::YPlus,
            (1, false) => Up::YMinus,
            (_, true) => Up::ZPlus,
            (_, false) => Up::ZMinus,
        }
    }

    /// The direction the axis points along in the model's own frame.
    pub fn direction(self) -> V3 {
        let one = if self.positive() { 1.0 } else { -1.0 };
        match self.axis() {
            0 => V3::new(one, 0.0, 0.0),
            1 => V3::new(0.0, one, 0.0),
            _ => V3::new(0.0, 0.0, one),
        }
    }

    /// Where a point of the model stands once the model is turned so that
    /// this axis points along the setup's +z: the sidecar's turn, the
    /// quarter or half turn about x or y that `UP_ROTATIONS` in
    /// `sidecar/import_step.py` names, in closed form.
    pub fn turn(self, p: P3) -> P3 {
        let [x, y, z] = self.turned([p.x, p.y, p.z]);
        P3::new(x, y, z)
    }

    /// A direction of the model turned as `turn` turns its points.
    pub(crate) fn turn_direction(self, v: V3) -> V3 {
        let [x, y, z] = self.turned([v.x, v.y, v.z]);
        V3::new(x, y, z)
    }

    fn turned(self, [x, y, z]: [f64; 3]) -> [f64; 3] {
        match self {
            Up::ZPlus => [x, y, z],
            Up::ZMinus => [x, -y, -z],
            Up::YPlus => [x, -z, y],
            Up::YMinus => [x, z, -y],
            Up::XPlus => [-z, y, x],
            Up::XMinus => [z, y, -x],
        }
    }

    /// The axis a direction points along, when it points along one of
    /// the six exactly.
    pub(crate) fn pointing(v: V3) -> Option<Up> {
        Up::ALL.into_iter().find(|up| up.direction() == v)
    }
}

/// The kind of surface under a face, as the kernel names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Surface {
    Plane,
    Cylinder,
    Cone,
    Sphere,
    Torus,
    /// A kind this reader has no name for. New kinds may appear under one
    /// schema version.
    Other(String),
}

impl Surface {
    pub(crate) fn from_word(word: &str) -> Surface {
        match word {
            "plane" => Surface::Plane,
            "cylinder" => Surface::Cylinder,
            "cone" => Surface::Cone,
            "sphere" => Surface::Sphere,
            "torus" => Surface::Torus,
            other => Surface::Other(other.to_string()),
        }
    }

    /// The kernel's word for the kind.
    pub fn word(&self) -> &str {
        match self {
            Surface::Plane => "plane",
            Surface::Cylinder => "cylinder",
            Surface::Cone => "cone",
            Surface::Sphere => "sphere",
            Surface::Torus => "torus",
            Surface::Other(word) => word,
        }
    }
}

/// What recognition made of one face.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// The face is, or is part of, a proposal.
    Proposed {
        /// The proposal as one feature statement in the sidecar's own text
        /// form. Carried as text: nothing here reads it.
        statement: String,
        /// One line of evidence for the proposal.
        why: String,
        /// The name of the proposal, when several faces share it. Every
        /// member face repeats the same statement.
        group: Option<String>,
    },
    /// No proposal covers the face.
    Unsupported {
        /// The name of the check that refused it: `check`, or `role/check`.
        code: String,
        /// One line saying why.
        reason: String,
        /// The face ids and proposal names the reason speaks of, in the
        /// order it names them.
        refs: Vec<String>,
    },
}

/// One face of the imported solid.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    /// `F1`, `F2` and so on, in the kernel's traversal order.
    pub id: String,
    pub surface: Surface,
    /// The row of the feature checklist the sidecar files the face under,
    /// or `no row`. A label only.
    pub checklist_row: String,
    pub outcome: Outcome,
}

/// Which solid of a file with several was imported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolidChoice {
    /// `S1`, `S2` and so on, in the kernel's import order.
    pub id: String,
    /// How many solids the file holds.
    pub of: u64,
}

/// A recognition report. Lengths are millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// The name of the STEP file, without its folder.
    pub source: String,
    /// Every face of the solid, in order.
    pub faces: Vec<Face>,
    /// Present when the file held more than one solid.
    pub solid: Option<SolidChoice>,
    /// The model axis the import was told is up.
    pub up: Up,
    /// How far the blank was said to stand outside the model, when it was.
    pub allowance: Option<f64>,
}

/// Why text is not a report this reader accepts.
#[derive(Clone, Debug, PartialEq)]
pub enum ReportError {
    /// The text is not JSON, or its top level is not an object.
    NotJson(String),
    /// A field is absent or is not the type the contract gives it. `face`
    /// is the position of the face entry, from zero, when the field is one
    /// of a face's.
    Field {
        face: Option<usize>,
        field: &'static str,
    },
    /// The schema name is not `SCHEMA`.
    Schema(String),
    /// The schema version is not `VERSION`.
    Version(i64),
    /// The units are not millimetres.
    Units(String),
    /// The `up` word is not one of the six.
    Up(String),
    /// The face list is not as long as the declared face count.
    FaceCount { declared: u64, listed: usize },
    /// A face's id is not `F` and its position from one.
    FaceId { position: usize, found: String },
    /// A face's status is neither `proposed` nor `unsupported`.
    Status { face: String, found: String },
    /// A face lists references and the list is empty.
    EmptyRefs { face: String },
    /// A reference names neither a face nor a proposal of the report.
    DanglingRef { face: String, reference: String },
}

impl fmt::Display for ReportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use ReportError::*;
        match self {
            NotJson(e) => write!(f, "the report is not a JSON object: {e}"),
            Field { face: None, field } => {
                write!(f, "the report has no usable `{field}`")
            }
            Field {
                face: Some(i),
                field,
            } => write!(f, "face entry {i} of the report has no usable `{field}`"),
            Schema(found) => write!(f, "the report's schema is `{found}`, not `{SCHEMA}`"),
            Version(found) => write!(f, "the report is version {found}, not {VERSION}"),
            Units(found) => write!(f, "the report's units are `{found}`, not `mm`"),
            Up(found) => write!(f, "the report's up axis `{found}` is not an axis"),
            FaceCount { declared, listed } => write!(
                f,
                "the report declares {declared} faces and lists {listed}"
            ),
            FaceId { position, found } => write!(
                f,
                "face entry {position} of the report is `{found}`, not `F{}`",
                position + 1
            ),
            Status { face, found } => write!(
                f,
                "face {face} has status `{found}`, which is neither proposed nor unsupported"
            ),
            EmptyRefs { face } => write!(f, "face {face} lists no references"),
            DanglingRef { face, reference } => write!(
                f,
                "face {face} refers to `{reference}`, which is neither a face nor a proposal of the report"
            ),
        }
    }
}

impl std::error::Error for ReportError {}

/// One JSON object and where it sits, for reading its fields.
struct Entry<'a> {
    map: &'a Map<String, Value>,
    face: Option<usize>,
}

impl<'a> Entry<'a> {
    fn missing(&self, field: &'static str) -> ReportError {
        ReportError::Field {
            face: self.face,
            field,
        }
    }

    fn text(&self, field: &'static str) -> Result<&'a str, ReportError> {
        self.optional_text(field)?.ok_or(self.missing(field))
    }

    fn optional_text(&self, field: &'static str) -> Result<Option<&'a str>, ReportError> {
        match self.map.get(field) {
            None => Ok(None),
            Some(v) => v.as_str().map(Some).ok_or(self.missing(field)),
        }
    }

    fn count(&self, field: &'static str) -> Result<u64, ReportError> {
        self.optional_count(field)?.ok_or(self.missing(field))
    }

    fn optional_count(&self, field: &'static str) -> Result<Option<u64>, ReportError> {
        match self.map.get(field) {
            None => Ok(None),
            Some(v) => v.as_u64().map(Some).ok_or(self.missing(field)),
        }
    }
}

impl Report {
    /// Read the text of a `report.json` and check its accounting.
    pub fn parse(text: &str) -> Result<Report, ReportError> {
        let json: Value =
            serde_json::from_str(text).map_err(|e| ReportError::NotJson(e.to_string()))?;
        let top = Entry {
            map: json.as_object().ok_or(ReportError::NotJson(
                "the top level is not an object".into(),
            ))?,
            face: None,
        };

        let schema = top.text("schema")?;
        if schema != SCHEMA {
            return Err(ReportError::Schema(schema.to_string()));
        }
        let version = top
            .map
            .get("version")
            .and_then(Value::as_i64)
            .ok_or(top.missing("version"))?;
        if version != VERSION {
            return Err(ReportError::Version(version));
        }
        let units = top.text("units")?;
        if units != "mm" {
            return Err(ReportError::Units(units.to_string()));
        }
        let up = match top.optional_text("up")? {
            None => Up::default(),
            Some(word) => Up::from_word(word).ok_or(ReportError::Up(word.to_string()))?,
        };
        let solid = match top.optional_text("solid")? {
            None => None,
            Some(id) => Some(SolidChoice {
                id: id.to_string(),
                of: top.count("solids_total")?,
            }),
        };
        let allowance = match top.map.get("allowance") {
            None => None,
            Some(v) => Some(v.as_f64().ok_or(top.missing("allowance"))?),
        };

        let listed = top
            .map
            .get("faces")
            .and_then(Value::as_array)
            .ok_or(top.missing("faces"))?;
        let declared = top.count("faces_total")?;
        if declared != listed.len() as u64 {
            return Err(ReportError::FaceCount {
                declared,
                listed: listed.len(),
            });
        }
        let faces = listed
            .iter()
            .enumerate()
            .map(|(position, entry)| face(position, entry))
            .collect::<Result<Vec<Face>, ReportError>>()?;

        let report = Report {
            source: top.text("source")?.to_string(),
            faces,
            solid,
            up,
            allowance,
        };
        report.check_refs()?;
        Ok(report)
    }

    /// The names of the report's proposals, each once, in order of first
    /// appearance.
    pub fn proposals(&self) -> Vec<&str> {
        let mut seen = BTreeSet::new();
        self.faces
            .iter()
            .filter_map(Face::proposal)
            .filter(|name| seen.insert(*name))
            .collect()
    }

    /// Every reference names a face or a proposal of this report.
    fn check_refs(&self) -> Result<(), ReportError> {
        let mut names: BTreeSet<&str> = self.faces.iter().map(|f| f.id.as_str()).collect();
        names.extend(self.faces.iter().filter_map(Face::proposal));
        for f in &self.faces {
            if let Outcome::Unsupported { refs, .. } = &f.outcome {
                if let Some(dangling) = refs.iter().find(|r| !names.contains(r.as_str())) {
                    return Err(ReportError::DanglingRef {
                        face: f.id.clone(),
                        reference: dangling.clone(),
                    });
                }
            }
        }
        Ok(())
    }
}

impl Face {
    /// The name of the proposal this face belongs to: its group's name, or
    /// the name its own statement declares.
    pub fn proposal(&self) -> Option<&str> {
        match &self.outcome {
            Outcome::Proposed {
                group: Some(name), ..
            } => Some(name),
            Outcome::Proposed { statement, .. } => statement.split_whitespace().nth(1),
            Outcome::Unsupported { .. } => None,
        }
    }
}

fn face(position: usize, entry: &Value) -> Result<Face, ReportError> {
    let at = Some(position);
    let entry = Entry {
        map: entry.as_object().ok_or(ReportError::Field {
            face: at,
            field: "id",
        })?,
        face: at,
    };
    let id = entry.text("id")?.to_string();
    if id != format!("F{}", position + 1) {
        return Err(ReportError::FaceId {
            position,
            found: id,
        });
    }
    let outcome = match entry.text("status")? {
        "proposed" => Outcome::Proposed {
            statement: entry.text("part")?.to_string(),
            why: entry.text("why")?.to_string(),
            group: entry.optional_text("feature")?.map(str::to_string),
        },
        "unsupported" => Outcome::Unsupported {
            code: entry.text("code")?.to_string(),
            reason: entry.text("reason")?.to_string(),
            refs: refs(&entry, &id)?,
        },
        other => {
            return Err(ReportError::Status {
                face: id,
                found: other.to_string(),
            })
        }
    };
    Ok(Face {
        id,
        surface: Surface::from_word(entry.text("surface")?),
        checklist_row: entry.text("checklist_row")?.to_string(),
        outcome,
    })
}

/// A face's references: absent means none, and present means at least one.
fn refs(entry: &Entry, id: &str) -> Result<Vec<String>, ReportError> {
    let Some(value) = entry.map.get("refs") else {
        return Ok(Vec::new());
    };
    let list = value.as_array().ok_or(entry.missing("refs"))?;
    if list.is_empty() {
        return Err(ReportError::EmptyRefs {
            face: id.to_string(),
        });
    }
    list.iter()
        .map(|r| r.as_str().map(str::to_string).ok_or(entry.missing("refs")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{fixture, fixtures_named};

    const SMALL: &str = r#"{
      "schema": "bedev-recognition-report", "version": 1,
      "source": "a.step", "units": "mm", "faces_total": 2,
      "faces": [
        {"id": "F1", "surface": "plane", "status": "proposed",
         "checklist_row": "1.1", "part": "feature F1_Top Plane(z=15.0)", "why": "topmost"},
        {"id": "F2", "surface": "extrusion", "status": "unsupported",
         "checklist_row": "no row", "code": "surface_not_graduated",
         "reason": "nothing reads it", "refs": ["F1", "F1_Top"]}
      ]
    }"#;

    /// `SMALL` with one piece of its text replaced.
    fn refused(from: &str, to: &str) -> ReportError {
        assert!(SMALL.contains(from), "{from}");
        Report::parse(&SMALL.replacen(from, to, 1)).expect_err("the change must be refused")
    }

    #[test]
    fn a_report_reads_to_its_faces_and_their_outcomes() {
        let r = Report::parse(SMALL).unwrap();
        assert_eq!(
            (r.source.as_str(), r.up, &r.solid),
            ("a.step", Up::ZPlus, &None)
        );
        assert_eq!(r.proposals(), ["F1_Top"]);
        assert_eq!(r.faces[1].surface, Surface::Other("extrusion".to_string()));
        assert_eq!(
            r.faces[1].outcome,
            Outcome::Unsupported {
                code: "surface_not_graduated".to_string(),
                reason: "nothing reads it".to_string(),
                refs: vec!["F1".to_string(), "F1_Top".to_string()],
            }
        );
    }

    #[test]
    fn a_report_that_breaks_its_contract_is_refused_with_the_reason() {
        assert!(matches!(Report::parse("[]"), Err(ReportError::NotJson(_))));
        assert!(matches!(Report::parse("{"), Err(ReportError::NotJson(_))));
        assert_eq!(
            refused("bedev-recognition-report", "something-else"),
            ReportError::Schema("something-else".to_string())
        );
        assert_eq!(
            refused("\"version\": 1", "\"version\": 2"),
            ReportError::Version(2)
        );
        assert_eq!(
            refused("\"mm\"", "\"inch\""),
            ReportError::Units("inch".to_string())
        );
        assert_eq!(
            refused("\"faces_total\": 2", "\"faces_total\": 3"),
            ReportError::FaceCount {
                declared: 3,
                listed: 2
            }
        );
        assert_eq!(
            refused("\"id\": \"F2\"", "\"id\": \"F7\""),
            ReportError::FaceId {
                position: 1,
                found: "F7".to_string()
            }
        );
        assert_eq!(
            refused("\"status\": \"unsupported\"", "\"status\": \"skipped\""),
            ReportError::Status {
                face: "F2".to_string(),
                found: "skipped".to_string()
            }
        );
        assert_eq!(
            refused("\"code\": \"surface_not_graduated\",", ""),
            ReportError::Field {
                face: Some(1),
                field: "code"
            }
        );
        assert_eq!(
            refused("\"why\": \"topmost\"", "\"why\": 3"),
            ReportError::Field {
                face: Some(0),
                field: "why"
            }
        );
        assert_eq!(
            refused("[\"F1\", \"F1_Top\"]", "[]"),
            ReportError::EmptyRefs {
                face: "F2".to_string()
            }
        );
        assert_eq!(
            refused("\"F1_Top\"]", "\"F9\"]"),
            ReportError::DanglingRef {
                face: "F2".to_string(),
                reference: "F9".to_string()
            }
        );
        assert_eq!(
            refused("\"units\": \"mm\",", "\"units\": \"mm\", \"up\": \"w+\","),
            ReportError::Up("w+".to_string())
        );
    }

    #[test]
    fn every_carried_report_accounts_for_every_face() {
        let reports = fixtures_named(".report.golden.json");
        assert_eq!(reports.len(), 38);
        for name in reports {
            let r = Report::parse(&fixture(&name)).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(r.source.ends_with(".step"), "{name}");
            for f in &r.faces {
                match &f.outcome {
                    Outcome::Proposed { statement, why, .. } => {
                        assert!(statement.starts_with("feature "), "{name} {}", f.id);
                        assert!(!why.is_empty(), "{name} {}", f.id);
                        // A face in a group is named by its group; a face
                        // alone is named by its own statement.
                        assert!(statement.contains(f.proposal().unwrap()), "{name} {}", f.id);
                    }
                    Outcome::Unsupported { code, reason, .. } => {
                        assert!(!code.is_empty() && !reason.is_empty(), "{name} {}", f.id);
                        assert!(code.split('/').count() <= 2, "{name} {}: {code}", f.id);
                    }
                }
            }
        }
    }

    #[test]
    fn every_group_names_one_member_face_as_its_own() {
        // A group's name starts with the id of the face its statement is
        // placed at, as in `F27_Pocket`.
        for name in fixtures_named(".report.golden.json") {
            let r = Report::parse(&fixture(&name)).unwrap();
            for group in r.proposals() {
                let members: Vec<&str> = r
                    .faces
                    .iter()
                    .filter(|f| f.proposal() == Some(group))
                    .map(|f| f.id.as_str())
                    .collect();
                let owner = group.split('_').next().unwrap();
                assert!(members.contains(&owner), "{name}: {group} has {members:?}");
            }
        }
    }

    #[test]
    fn the_setup_a_report_was_made_with_is_read_back() {
        let read = |name: &str| Report::parse(&fixture(name)).unwrap();
        let pair = read("assembly_pair.report.golden.json");
        assert_eq!(
            pair.solid,
            Some(SolidChoice {
                id: "S1".to_string(),
                of: 2
            })
        );
        assert_eq!(read("tilted_plate.report.golden.json").up, Up::YPlus);
        assert_eq!(read("rib_disc_back.report.golden.json").up, Up::ZMinus);
        assert_eq!(
            read("block_outline.report.golden.json").allowance,
            Some(1.0)
        );
        assert_eq!(read("block_bore.report.golden.json").allowance, None);
    }

    #[test]
    fn the_six_up_words_are_distinct_and_read_back() {
        for up in Up::ALL {
            assert_eq!(Up::from_word(up.word()), Some(up));
        }
        assert_eq!(Up::from_word("up"), None);
    }
}
