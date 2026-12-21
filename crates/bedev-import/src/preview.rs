//! A first look at a STEP file, `preview.json` and `model.stl` as
//! `sidecar/CONTRACT.md` defines them: one solid of the file as triangles,
//! the box that bounds it, and its faces, each with the triangles that are
//! its own and, for a flat one, its outward normal. All of it is in the
//! file's own frame, before anything is said of how the model sits.
//!
//! The sidecar reads none of the faces for what they would be cut as, so a
//! preview is quick to have. Which axis is up and the blank's allowance are
//! then turned and grown here, so that changing either needs no sidecar.

use crate::blank::Bounds;
use crate::propose::{axis_of, length, number, DECIMALS};
use crate::report::{Surface, Up};
use bedev_geom::mesh::Tri;
use bedev_math::{P3, V3};
use serde_json::{Map, Value};
use std::fmt;
use std::ops::Range;

/// The schema name every preview carries.
pub const PREVIEW_SCHEMA: &str = "bedev-preview";
/// The schema version this reader understands.
pub const PREVIEW_VERSION: i64 = 1;

/// One solid of a STEP file as it stands, for a person to look at before
/// saying how it sits.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    /// The name of the STEP file, without its folder.
    pub source: String,
    /// Which solid of the file this is, counted from 1.
    pub solid: u32,
    /// How many solids the file has.
    pub solids: u32,
    /// The box that bounds the solid.
    pub bounds: Bounds,
    /// The solid as triangles, wound outward: the same picture an import
    /// gives. Nothing is measured from it.
    pub model: Vec<Tri>,
    /// Every face, in the order and under the ids an import gives them.
    pub faces: Vec<PreviewFace>,
}

/// One face of a previewed solid.
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewFace {
    /// `F` and its place among the faces, from one: the id an import
    /// gives the same face.
    pub id: String,
    pub surface: Surface,
    /// The triangles of the preview's `model` that lie on it.
    pub triangles: Range<usize>,
    /// A flat face's outward normal, at unit length. A part of it too
    /// small to tell from none is none. `None` for a face that is not
    /// flat.
    pub normal: Option<V3>,
}

/// Why a face cannot be the one that faces up.
#[derive(Clone, Debug, PartialEq)]
pub enum UpError {
    /// The face is not flat.
    NotFlat { face: String, surface: Surface },
    /// The face is flat and leans: its normal is along none of the axes.
    Leaning { face: String, normal: V3 },
}

impl fmt::Display for UpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UpError::NotFlat { face, surface } => write!(
                f,
                "{face} is a {} and not flat, so it cannot face up",
                surface.word()
            ),
            UpError::Leaning { face, normal } => write!(
                f,
                "{face} faces ({}, {}, {}), along none of the model's axes, so it cannot face up",
                written(normal.x),
                written(normal.y),
                written(normal.z)
            ),
        }
    }
}

impl std::error::Error for UpError {}

/// A part of a direction as a message says it: to as many decimals as a
/// length is written with. A face that leans by as little as the import
/// tells from an axis is off it in the third decimal, so it never reads as
/// an axis.
fn written(part: f64) -> String {
    number(length(part), DECIMALS)
}

impl PreviewFace {
    /// The axis of the model that points up when this face is on top: the
    /// one its outward normal points along. Only a flat face whose normal
    /// lies along an axis, as near as an import takes a face to lie along
    /// one, has one.
    pub fn up(&self) -> Result<Up, UpError> {
        let normal = self.normal.ok_or_else(|| UpError::NotFlat {
            face: self.id.clone(),
            surface: self.surface.clone(),
        })?;
        axis_of(normal).ok_or_else(|| UpError::Leaning {
            face: self.id.clone(),
            normal,
        })
    }
}

impl Preview {
    /// The same solid turned so that `up` points along the setup's +z, as
    /// an import with that `up` turns it: its triangles, its box and its
    /// faces' normals.
    pub fn turned(&self, up: Up) -> Preview {
        let turn_tri = |tri: &Tri| Tri {
            v: tri.v.map(|p| up.turn(p)),
        };
        let faces = self
            .faces
            .iter()
            .map(|face| PreviewFace {
                normal: face.normal.map(|n| up.turn_direction(n)),
                ..face.clone()
            })
            .collect();
        Preview {
            source: self.source.clone(),
            solid: self.solid,
            solids: self.solids,
            bounds: self.bounds.turned(up),
            model: self.model.iter().map(turn_tri).collect(),
            faces,
        }
    }

    /// The face a triangle of `model` lies on.
    pub fn face_of(&self, triangle: usize) -> Option<&PreviewFace> {
        self.faces
            .iter()
            .find(|face| face.triangles.contains(&triangle))
    }

    /// Read the text of a `preview.json` and the triangles of the
    /// `model.stl` written beside it, and check that the faces' triangles
    /// are the model's, each once, in order.
    pub fn parse(text: &str, model: Vec<Tri>) -> Result<Preview, PreviewError> {
        let json: Value =
            serde_json::from_str(text).map_err(|e| PreviewError::NotJson(e.to_string()))?;
        let top = Fields {
            map: json.as_object().ok_or(PreviewError::NotJson(
                "the top level is not an object".into(),
            ))?,
            face: None,
        };
        let schema = top.text("schema")?;
        if schema != PREVIEW_SCHEMA {
            return Err(PreviewError::Schema(schema.to_string()));
        }
        let version = top.get("version")?.as_i64().ok_or(top.missing("version"))?;
        if version != PREVIEW_VERSION {
            return Err(PreviewError::Version(version));
        }
        let units = top.text("units")?;
        if units != "mm" {
            return Err(PreviewError::Units(units.to_string()));
        }
        let bounds = Fields::of(top.get("box")?, None, "box")?;
        let mut faces = Vec::new();
        let mut next = 0;
        for (position, entry) in top.list("faces")?.iter().enumerate() {
            let face = Fields::of(entry, Some(position), "faces")?.face(position)?;
            if face.triangles.start != next || face.triangles.end < next {
                return Err(PreviewError::Triangles { face: face.id });
            }
            next = face.triangles.end;
            faces.push(face);
        }
        if next != model.len() {
            return Err(PreviewError::Model {
                said: next,
                found: model.len(),
            });
        }
        Ok(Preview {
            source: top.text("source")?.to_string(),
            solid: top.count("solid")?,
            solids: top.count("solids")?,
            bounds: Bounds {
                min: bounds.point("min")?,
                max: bounds.point("max")?,
            },
            model,
            faces,
        })
    }
}

impl Bounds {
    /// The box that bounds what this one bounds, turned as `Up::turn`
    /// turns the model.
    pub(crate) fn turned(&self, up: Up) -> Bounds {
        let (a, b) = (up.turn(self.min), up.turn(self.max));
        Bounds {
            min: P3::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z)),
            max: P3::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z)),
        }
    }
}

/// Why text is not a `preview.json` this reader accepts.
#[derive(Clone, Debug, PartialEq)]
pub enum PreviewError {
    /// The text is not JSON, or its top level is not an object.
    NotJson(String),
    /// A field is absent or is not the type the contract gives it. `face`
    /// is the position of the face entry, from zero, when the field is one
    /// of a face's.
    Field {
        face: Option<usize>,
        field: &'static str,
    },
    /// The schema name is not `PREVIEW_SCHEMA`.
    Schema(String),
    /// The schema version is not `PREVIEW_VERSION`.
    Version(i64),
    /// The units are not millimetres.
    Units(String),
    /// A face's id is not `F` and its position from one.
    FaceId { position: usize, found: String },
    /// A face's triangles do not start where the one before it ends.
    Triangles { face: String },
    /// The faces' triangles are not as many as the model has.
    Model { said: usize, found: usize },
}

impl fmt::Display for PreviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use PreviewError::*;
        match self {
            NotJson(e) => write!(f, "preview.json is not a JSON object: {e}"),
            Field { face: None, field } => write!(f, "preview.json has no usable `{field}`"),
            Field {
                face: Some(i),
                field,
            } => write!(f, "face entry {i} of preview.json has no usable `{field}`"),
            Schema(found) => {
                write!(
                    f,
                    "preview.json's schema is `{found}`, not `{PREVIEW_SCHEMA}`"
                )
            }
            Version(found) => write!(f, "preview.json is version {found}, not {PREVIEW_VERSION}"),
            Units(found) => write!(f, "preview.json's units are `{found}`, not `mm`"),
            FaceId { position, found } => write!(
                f,
                "face entry {position} of preview.json is `{found}`, not `F{}`",
                position + 1
            ),
            Triangles { face } => write!(
                f,
                "the triangles of {face} do not start where the face before it ends"
            ),
            Model { said, found } => write!(
                f,
                "preview.json gives the faces {said} triangles and model.stl has {found}"
            ),
        }
    }
}

impl std::error::Error for PreviewError {}

/// Reads the fields of one JSON object, saying where it sits when one is
/// missing.
struct Fields<'a> {
    map: &'a Map<String, Value>,
    face: Option<usize>,
}

impl<'a> Fields<'a> {
    fn of(
        value: &'a Value,
        face: Option<usize>,
        field: &'static str,
    ) -> Result<Self, PreviewError> {
        match value.as_object() {
            Some(map) => Ok(Fields { map, face }),
            None => Err(PreviewError::Field { face, field }),
        }
    }

    fn missing(&self, field: &'static str) -> PreviewError {
        PreviewError::Field {
            face: self.face,
            field,
        }
    }

    fn get(&self, field: &'static str) -> Result<&'a Value, PreviewError> {
        self.map.get(field).ok_or(self.missing(field))
    }

    fn text(&self, field: &'static str) -> Result<&'a str, PreviewError> {
        self.get(field)?.as_str().ok_or(self.missing(field))
    }

    fn list(&self, field: &'static str) -> Result<&'a Vec<Value>, PreviewError> {
        self.get(field)?.as_array().ok_or(self.missing(field))
    }

    fn count(&self, field: &'static str) -> Result<u32, PreviewError> {
        let found = self
            .get(field)?
            .as_u64()
            .and_then(|n| u32::try_from(n).ok());
        found.ok_or(self.missing(field))
    }

    fn numbers<const N: usize>(&self, field: &'static str) -> Result<[f64; N], PreviewError> {
        let found: Option<Vec<f64>> = self.list(field)?.iter().map(Value::as_f64).collect();
        found
            .and_then(|v| <[f64; N]>::try_from(v).ok())
            .ok_or(self.missing(field))
    }

    fn point(&self, field: &'static str) -> Result<P3, PreviewError> {
        let [x, y, z] = self.numbers(field)?;
        Ok(P3::new(x, y, z))
    }

    /// One face entry, at this position among them.
    fn face(&self, position: usize) -> Result<PreviewFace, PreviewError> {
        let id = self.text("id")?;
        if id != format!("F{}", position + 1) {
            return Err(PreviewError::FaceId {
                position,
                found: id.to_string(),
            });
        }
        let [start, end] = self.numbers("triangles")?;
        let index = |v: f64| (v >= 0.0 && v.fract() == 0.0).then_some(v as usize);
        let triangles = match (index(start), index(end)) {
            (Some(start), Some(end)) => start..end,
            _ => return Err(self.missing("triangles")),
        };
        let normal = match self.map.get("normal") {
            None => None,
            Some(_) => {
                let [x, y, z] = self.numbers("normal")?;
                Some(V3::new(x, y, z).unit().ok_or(self.missing("normal"))?)
            }
        };
        Ok(PreviewFace {
            id: id.to_string(),
            surface: Surface::from_word(self.text("surface")?),
            triangles,
            normal,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A preview of the box from 0,0,0 to 10,20,30, its six sides two
    /// triangles each, and a seventh face that is no plane.
    fn boxed() -> Preview {
        let (min, max) = (P3::new(0.0, 0.0, 0.0), P3::new(10.0, 20.0, 30.0));
        let mut faces = Vec::new();
        let mut model = Vec::new();
        for (k, up) in Up::ALL.into_iter().enumerate() {
            let at = if up.positive() { max } else { min };
            let tri = Tri { v: [at, at, at] };
            model.extend([tri, tri]);
            faces.push(PreviewFace {
                id: format!("F{}", k + 1),
                surface: Surface::Plane,
                triangles: 2 * k..2 * k + 2,
                normal: Some(up.direction()),
            });
        }
        faces.push(PreviewFace {
            id: "F7".to_string(),
            surface: Surface::Cylinder,
            triangles: 12..12,
            normal: None,
        });
        Preview {
            source: "box.step".to_string(),
            solid: 1,
            solids: 1,
            bounds: Bounds { min, max },
            model,
            faces,
        }
    }

    #[test]
    fn the_face_pressed_is_the_face_turned_up() {
        let preview = boxed();
        for face in &preview.faces[..6] {
            let up = face.up().unwrap();
            let turned = preview.turned(up);
            let face = turned.faces.iter().find(|f| f.id == face.id).unwrap();
            assert_eq!(face.normal, Some(V3::Z), "{}", face.id);
            // Its triangles stand at the top of the turned box.
            for tri in &turned.model[face.triangles.clone()] {
                assert_eq!(tri.v[0].z, turned.bounds.max.z, "{}", face.id);
            }
        }
        assert_eq!(
            preview.faces[6].up(),
            Err(UpError::NotFlat {
                face: "F7".to_string(),
                surface: Surface::Cylinder
            })
        );
        let leaning = PreviewFace {
            normal: V3::new(0.0, 1.0, 1.0).unit(),
            ..preview.faces[0].clone()
        };
        assert!(matches!(leaning.up(), Err(UpError::Leaning { ref face, .. }) if face == "F1"));
        assert_eq!(
            leaning.up().unwrap_err().to_string(),
            "F1 faces (0, 0.7071, 0.7071), along none of the model's axes, so it cannot face up"
        );
        // The normal of a face of the ribbed disc as the sidecar gives it.
        let leaning = PreviewFace {
            normal: Some(V3::new(
                -0.3841106397986879,
                -0.5121475197315839,
                0.7682212795973759,
            )),
            ..preview.faces[0].clone()
        };
        assert_eq!(
            leaning.up().unwrap_err().to_string(),
            "F1 faces (-0.3841, -0.5121, 0.7682), along none of the model's axes, so it cannot face up"
        );
        // A face that leans by as little as an import tells from an axis
        // still says so; one that leans by less is taken as the axis, as
        // the import takes it.
        let barely = |by: f64| PreviewFace {
            normal: V3::new(by, 0.0, -1.0).unit(),
            ..preview.faces[0].clone()
        };
        assert_eq!(
            barely(2e-3).up().unwrap_err().to_string(),
            "F1 faces (0.002, 0, -1), along none of the model's axes, so it cannot face up"
        );
        assert_eq!(barely(1e-4).up(), Ok(Up::ZMinus));
        assert_eq!(
            UpError::NotFlat {
                face: "F7".to_string(),
                surface: Surface::Cylinder
            }
            .to_string(),
            "F7 is a cylinder and not flat, so it cannot face up"
        );
    }

    #[test]
    fn every_turn_is_a_turn_and_brings_its_axis_up() {
        let p = P3::new(1.0, 2.0, 3.0);
        for up in Up::ALL {
            assert_eq!(up.turn_direction(up.direction()), V3::Z, "{}", up.word());
            // A turn keeps lengths and the hand of the axes.
            let [x, y, z] = [V3::X, V3::Y, V3::Z].map(|v| up.turn_direction(v));
            assert_eq!(x.cross(y), z, "{}", up.word());
            let q = up.turn(p);
            let length = |p: P3| (p - P3::ORIGIN).length();
            assert_eq!(length(q), length(p), "{}", up.word());
        }
        assert_eq!(Up::YPlus.turn(p), P3::new(1.0, -3.0, 2.0));
        assert_eq!(Up::XMinus.turn(p), P3::new(3.0, 2.0, -1.0));
    }

    #[test]
    fn a_turned_box_is_the_box_of_the_turned_corners() {
        let preview = boxed();
        for up in Up::ALL {
            let turned = preview.turned(up);
            let corners: Vec<P3> = turned.model.iter().map(|t| t.v[0]).collect();
            let low = |f: fn(&P3) -> f64| corners.iter().map(f).fold(f64::MAX, f64::min);
            let high = |f: fn(&P3) -> f64| corners.iter().map(f).fold(f64::MIN, f64::max);
            let b = turned.bounds;
            assert_eq!(
                [b.min.x, b.min.y, b.min.z],
                [low(|p| p.x), low(|p| p.y), low(|p| p.z)],
                "{}",
                up.word()
            );
            assert_eq!(
                [b.max.x, b.max.y, b.max.z],
                [high(|p| p.x), high(|p| p.y), high(|p| p.z)],
                "{}",
                up.word()
            );
        }
        let on_side = preview.turned(Up::YPlus).bounds;
        assert_eq!(on_side.max.z - on_side.min.z, 20.0);
    }

    const SMALL: &str = r#"{
 "schema": "bedev-preview",
 "version": 1,
 "source": "small.step",
 "units": "mm",
 "solid": 2,
 "solids": 3,
 "box": {"max": [1.0, 1.0, 1.0], "min": [0.0, 0.0, 0.0]},
 "faces": [
  {"id": "F1", "normal": [0.0, 0.0, 1.0], "surface": "plane", "triangles": [0, 2]},
  {"id": "F2", "surface": "cylinder", "triangles": [2, 3]}
 ]
}
"#;

    fn three() -> Vec<Tri> {
        vec![Tri { v: [P3::ORIGIN; 3] }; 3]
    }

    #[test]
    fn a_preview_reads_and_its_faces_hold_the_model_s_triangles() {
        let preview = Preview::parse(SMALL, three()).unwrap();
        assert_eq!((preview.solid, preview.solids), (2, 3));
        assert_eq!(preview.faces[0].up(), Ok(Up::ZPlus));
        assert_eq!(preview.faces[1].surface, Surface::Cylinder);
        assert_eq!(preview.face_of(2).map(|f| f.id.as_str()), Some("F2"));
        assert_eq!(preview.face_of(3), None);

        let broken = |from: &str, to: &str| Preview::parse(&SMALL.replace(from, to), three());
        assert_eq!(
            broken("[2, 3]", "[1, 3]"),
            Err(PreviewError::Triangles {
                face: "F2".to_string()
            })
        );
        assert_eq!(
            broken("[2, 3]", "[2, 2]"),
            Err(PreviewError::Model { said: 2, found: 3 })
        );
        assert_eq!(
            broken("\"F2\"", "\"F3\""),
            Err(PreviewError::FaceId {
                position: 1,
                found: "F3".to_string()
            })
        );
        assert_eq!(
            broken("bedev-preview", "other"),
            Err(PreviewError::Schema("other".to_string()))
        );
        assert_eq!(
            broken("[0.0, 0.0, 1.0]", "[0.0, 0.0, 0.0]"),
            Err(PreviewError::Field {
                face: Some(0),
                field: "normal"
            })
        );
        assert_eq!(
            broken("\"solids\": 3", "\"solids\": -3"),
            Err(PreviewError::Field {
                face: None,
                field: "solids"
            })
        );
    }
}
