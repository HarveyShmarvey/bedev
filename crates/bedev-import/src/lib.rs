//! Runs the Python sidecar and reads what it writes. The only door to
//! OpenCascade.
//!
//! The sidecar is a set of batch tools under `sidecar/`, each run once per
//! import with arguments and files and nothing else. `sidecar/CONTRACT.md`
//! says what each takes and writes. This crate starts them, turns a refusal
//! into an error, and reads the files that have a reader here:
//!
//! - `report.json`, the recognition report, as `Report`
//! - `faces.json`, every face's boundary, the directions it lies open from
//!   and the flat ones' walls, as `Model`
//! - `preview.json`, one solid's faces before anything is said of how it
//!   sits, with `model.stl` beside it, as `Preview`
//! - `model.stl` and `mesh.stl` as triangles
//! - `.spline` and `.patch` files as exact b-splines
//!
//! Recognition itself stays in Python. A proposal arrives as a feature
//! statement in the sidecar's own text form and is carried as text.
//!
//! `propose` turns a `Model` into the statements of a `.part` file that
//! say its surfaces, cut from a blank that is the box that bounds it, and
//! `propose_from` does for a blank that is larger. `Proposals::text`
//! writes them. `Sidecar::propose` goes from a STEP file to the proposals.
//!
//! `Sidecar::preview` is the quick look before an import: the solid in the
//! file's own frame. `Preview::turned` turns it as an import with a given
//! `Up` does, `Bounds::with` grows its box into the blank an `Allowance`
//! says, and `PreviewFace::up` says which `Up` puts a flat face on top.

mod blank;
mod faces;
mod options;
mod preview;
mod propose;
mod report;

pub use blank::{Allowance, AllowanceError, Bounds};
pub use faces::{
    About, Arc, Breaking, Curve, Edge, Flat, Leaning, Model, ModelError, Round, RuledLoops, Shape,
    Walls, Within, FACES_SCHEMA, FACES_VERSION,
};
pub use options::{Asking, OptionError, Options};
pub use preview::{Preview, PreviewError, PreviewFace, UpError, PREVIEW_SCHEMA, PREVIEW_VERSION};
pub use propose::{
    propose, propose_from, Apart, Bend, Broken, Corner, Drilled, Edging, Frame, Held, Kind,
    Outline, Proposal, Proposals, Raised, Unsaid, Why,
};
pub use report::{Face, Outcome, Report, ReportError, SolidChoice, Surface, Up, SCHEMA, VERSION};

use bedev_geom::mesh::{parse_stl, StlError, Tri};
use bedev_geom::nurbs::{parse_patch, parse_spline, BSplineCurve, BSplineSurface, ParseError};
use bedev_math::P3;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

/// One solid of a file whose solid was refused, as the file has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OneSolid {
    /// Which solid of the file it is, counted from 1.
    pub solid: u32,
    /// How many faces it has.
    pub faces: u32,
    /// The box that bounds it, in the file's own frame.
    pub bounds: Bounds,
}

/// Why an import did not happen.
#[derive(Debug)]
pub enum ImportError {
    /// The sidecar's Python environment is not where it is installed to.
    NotInstalled { looked_for: PathBuf },
    /// The interpreter could not be started.
    CannotStart {
        program: PathBuf,
        source: std::io::Error,
    },
    /// The sidecar refused the input. It writes no files when it does.
    /// `message` is what it said.
    Refused { tool: &'static str, message: String },
    /// The sidecar failed in a way none of its checks meant: its own bug,
    /// not the input's. `message` is what it said, which names the fault
    /// and where it was raised.
    Fault { tool: &'static str, message: String },
    /// The sidecar refused the setup's solid: none was asked for and the
    /// file has several, or the one asked for is not among them. Holds
    /// the number asked for, how many solids the file has, each of them
    /// where the sidecar says them, and what the sidecar said, which
    /// names its own way of asking.
    Solid {
        tool: &'static str,
        asked: Option<u32>,
        solids: u32,
        /// The file's solids in their order: all of them, or none where
        /// the sidecar's refusal does not list them.
        each: Vec<OneSolid>,
        message: String,
    },
    /// A file the sidecar should have written cannot be read.
    Unreadable {
        path: PathBuf,
        source: std::io::Error,
    },
    /// The report breaks its contract.
    Report(ReportError),
    /// `faces.json` breaks its contract.
    Faces(ModelError),
    /// `preview.json` breaks its contract.
    Preview(PreviewError),
    /// `faces.json` and the report do not hold the same faces: they
    /// differ at the face with this number, from one.
    FacesDiffer { face: usize },
    /// A mesh the sidecar wrote is not an STL.
    Mesh { path: PathBuf, source: StlError },
    /// A curve or surface the sidecar wrote is not well formed.
    Nurbs { path: PathBuf, source: ParseError },
    /// The exact-surface tool ran and wrote neither a curve nor a surface.
    NothingRead { out_dir: PathBuf },
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use ImportError::*;
        match self {
            NotInstalled { looked_for } => write!(
                f,
                "the sidecar is not installed: no interpreter at {}. Run sidecar/setup.sh, or sidecar\\setup.ps1 on Windows",
                looked_for.display()
            ),
            CannotStart { program, source } => {
                write!(f, "cannot start {}: {source}", program.display())
            }
            Refused { tool, message } | Solid { tool, message, .. } => {
                write!(f, "{tool} refused the input: {message}")
            }
            Fault { tool, message } => write!(
                f,
                "{tool} failed, a fault in the sidecar and not in the model: {message}"
            ),
            Unreadable { path, source } => write!(f, "cannot read {}: {source}", path.display()),
            Report(e) => e.fmt(f),
            Faces(e) => e.fmt(f),
            Preview(e) => e.fmt(f),
            FacesDiffer { face } => write!(
                f,
                "faces.json and the report do not hold the same faces: they differ at F{face}"
            ),
            Mesh { path, source } => write!(f, "{}: {source}", path.display()),
            Nurbs { path, source } => write!(f, "{}: {source}", path.display()),
            NothingRead { out_dir } => write!(
                f,
                "the sidecar wrote neither a .spline nor a .patch into {}",
                out_dir.display()
            ),
        }
    }
}

impl std::error::Error for ImportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        use ImportError::*;
        match self {
            CannotStart { source, .. } | Unreadable { source, .. } => Some(source),
            Report(e) => Some(e),
            Faces(e) => Some(e),
            Preview(e) => Some(e),
            Mesh { source, .. } => Some(source),
            Nurbs { source, .. } => Some(source),
            NotInstalled { .. }
            | Refused { .. }
            | Fault { .. }
            | Solid { .. }
            | NothingRead { .. }
            | FacesDiffer { .. } => None,
        }
    }
}

impl From<ReportError> for ImportError {
    fn from(e: ReportError) -> Self {
        ImportError::Report(e)
    }
}

impl From<ModelError> for ImportError {
    fn from(e: ModelError) -> Self {
        ImportError::Faces(e)
    }
}

impl From<PreviewError> for ImportError {
    fn from(e: PreviewError) -> Self {
        ImportError::Preview(e)
    }
}

/// How the model sits, which only a person knows. The sidecar is told and
/// never guesses.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Setup {
    /// Which solid is the part, counted from 1, in a file with several.
    /// Without it such a file is refused.
    pub solid: Option<u32>,
    /// Which axis of the model points along the setup's +z.
    pub up: Up,
    /// How far the blank stands past each side of the model, as the
    /// sidecar's own proposals take it. The faces are read alike whatever
    /// it is, and what `propose_from` makes of them has an `Allowance` of
    /// its own.
    pub allowance: Allowance,
}

impl Setup {
    /// The arguments that say this setup to a sidecar tool. A value left at
    /// its default is not said, so the tool writes what it would without it.
    fn args(&self) -> Vec<String> {
        let mut args = Vec::new();
        if let Some(n) = self.solid {
            args.extend(["--solid".to_string(), n.to_string()]);
        }
        if self.up != Up::default() {
            args.extend(["--up".to_string(), self.up.word().to_string()]);
        }
        if self.allowance != Allowance::default() {
            args.extend(["--allowance".to_string(), self.allowance.words()]);
        }
        args
    }
}

/// What importing a STEP file gives.
#[derive(Clone, Debug, PartialEq)]
pub struct Import {
    /// Every face of the solid, proposed or unsupported.
    pub report: Report,
    /// The same faces as they lie: the flat ones' boundaries and the
    /// walls their loops make.
    pub faces: Model,
    /// The whole solid as triangles, in the frame the setup leaves it in.
    /// A picture: nothing is measured from it. `None` when the mesher
    /// refused the model, which does not stop the import.
    pub model: Option<Vec<Tri>>,
}

/// The exact curves and surfaces read from a STEP file's freeform faces.
#[derive(Clone, Debug, PartialEq)]
pub struct Exact {
    /// The meridian of each full surface of revolution with a b-spline
    /// basis curve.
    pub meridians: Vec<BSplineCurve>,
    /// Each untrimmed b-spline patch.
    pub patches: Vec<BSplineSurface>,
}

/// An installed sidecar: its folder and its interpreter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sidecar {
    dir: PathBuf,
    python: PathBuf,
}

impl Sidecar {
    /// The sidecar in folder `dir`, with the environment its setup script
    /// makes under `.venv`.
    pub fn at(dir: impl Into<PathBuf>) -> Result<Sidecar, ImportError> {
        let dir = dir.into();
        // Where `python -m venv` puts the interpreter on each platform.
        let python = if cfg!(windows) {
            dir.join(".venv").join("Scripts").join("python.exe")
        } else {
            dir.join(".venv").join("bin").join("python")
        };
        if python.is_file() {
            Ok(Sidecar { dir, python })
        } else {
            Err(ImportError::NotInstalled { looked_for: python })
        }
    }

    /// Recognise the faces of a STEP file. The sidecar writes its files
    /// into `out_dir`, which it creates, and this reads the report, the
    /// faces and the model's triangles back.
    pub fn import_step(
        &self,
        model: &Path,
        out_dir: &Path,
        setup: &Setup,
    ) -> Result<Import, ImportError> {
        self.run("import_step.py", model, out_dir, &setup.args())?;
        let report = Report::parse(&read_text(&out_dir.join("report.json"))?)?;
        let faces = Model::parse(&read_text(&out_dir.join("faces.json"))?)?;
        let same = |(shape, face): (&Shape, &Face)| shape.surface == face.surface;
        let differ = (0..report.faces.len().max(faces.faces.len())).find(|&i| {
            !faces
                .faces
                .get(i)
                .zip(report.faces.get(i))
                .is_some_and(same)
        });
        if let Some(at) = differ {
            return Err(ImportError::FacesDiffer { face: at + 1 });
        }
        let stl = out_dir.join("model.stl");
        let model = if stl.is_file() {
            Some(read_stl(&stl)?)
        } else {
            None
        };
        Ok(Import {
            report,
            faces,
            model,
        })
    }

    /// Reads a STEP file and proposes the statements that say its surfaces,
    /// cut from a blank that stands past the model by `allowance`. `setup`
    /// says how the model sits. The sidecar's files go to a folder of this
    /// call's own among the system's temporary ones, removed after.
    pub fn propose(
        &self,
        model: &Path,
        setup: &Setup,
        allowance: &Allowance,
    ) -> Result<Proposals, ImportError> {
        let imported = in_scratch(|out| self.import_step(model, out, setup))?;
        Ok(propose_from(&imported.faces, allowance))
    }

    /// A first look at one solid of a STEP file, `solid` counted from 1,
    /// in the file's own frame: its triangles, its box and its faces. A
    /// file of several solids is refused without one, as an import is.
    /// The sidecar reads none of the faces for what they would be cut as
    /// and writes no project. Its files go to a folder of this call's own
    /// among the system's temporary ones, removed after.
    pub fn preview(&self, model: &Path, solid: Option<u32>) -> Result<Preview, ImportError> {
        in_scratch(|out| {
            let mut args = vec!["--preview".to_string()];
            if let Some(n) = solid {
                args.extend(["--solid".to_string(), n.to_string()]);
            }
            self.run("import_step.py", model, out, &args)?;
            let text = read_text(&out.join("preview.json"))?;
            let triangles = read_stl(&out.join("model.stl"))?;
            Ok(Preview::parse(&text, triangles)?)
        })
    }

    /// Tessellate the freeform faces of a STEP file, the ones no equation
    /// captures, and read the triangles back. A model with no freeform
    /// face is refused.
    pub fn export_mesh(
        &self,
        model: &Path,
        out_dir: &Path,
        setup: &Setup,
    ) -> Result<Vec<Tri>, ImportError> {
        self.run("import_step_mesh.py", model, out_dir, &setup.args())?;
        read_stl(&out_dir.join("mesh.stl"))
    }

    /// Read the freeform faces of a STEP file that can be taken exactly:
    /// full surfaces of revolution about the up axis with a b-spline
    /// basis curve, and untrimmed b-spline patches. A model with none is
    /// refused.
    pub fn export_exact(
        &self,
        model: &Path,
        out_dir: &Path,
        setup: &Setup,
    ) -> Result<Exact, ImportError> {
        self.run("import_step_nurbs.py", model, out_dir, &setup.args())?;
        let mut exact = Exact {
            meridians: Vec::new(),
            patches: Vec::new(),
        };
        for path in numbered(out_dir, "meridian", "spline") {
            let curve = parse_spline(&read_text(&path)?);
            exact
                .meridians
                .push(curve.map_err(|source| ImportError::Nurbs { path, source })?);
        }
        for path in numbered(out_dir, "surface", "patch") {
            let surface = parse_patch(&read_text(&path)?);
            exact
                .patches
                .push(surface.map_err(|source| ImportError::Nurbs { path, source })?);
        }
        if exact.meridians.is_empty() && exact.patches.is_empty() {
            return Err(ImportError::NothingRead {
                out_dir: out_dir.to_path_buf(),
            });
        }
        Ok(exact)
    }

    /// Run one sidecar tool on one input file. Success is a zero exit; a
    /// refusal carries what the tool said on its error stream, and what
    /// its `refused.json` says where it writes one.
    fn run(
        &self,
        tool: &'static str,
        input: &Path,
        out_dir: &Path,
        args: &[String],
    ) -> Result<(), ImportError> {
        // A refusal an earlier run left is not this one's.
        let refusal = out_dir.join(REFUSED);
        let _ = std::fs::remove_file(&refusal);
        let output = Command::new(&self.python)
            .arg(self.dir.join(tool))
            .arg(input)
            .arg("-o")
            .arg(out_dir)
            .args(args)
            .output()
            .map_err(|source| ImportError::CannotStart {
                program: self.python.clone(),
                source,
            })?;
        if output.status.success() {
            return Ok(());
        }
        let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if output.status.code() == Some(FAULT_EXIT) {
            return Err(ImportError::Fault { tool, message });
        }
        // A refusal file that does not read says nothing more than the
        // error stream does.
        let said = std::fs::read_to_string(&refusal).ok();
        Err(match said.as_deref().and_then(refused_solid) {
            Some(RefusedSolid {
                asked,
                solids,
                each,
            }) => ImportError::Solid {
                tool,
                asked,
                solids,
                each,
                message,
            },
            None => ImportError::Refused { tool, message },
        })
    }
}

/// Runs `work` with a folder of its own among the system's temporary
/// ones, which is removed after.
fn in_scratch<T>(work: impl FnOnce(&Path) -> Result<T, ImportError>) -> Result<T, ImportError> {
    /// How many folders this process has made.
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let call = CALLS.fetch_add(1, Ordering::Relaxed);
    let out = std::env::temp_dir().join(format!("bedev_import_{}_{call}", std::process::id()));
    let done = work(&out);
    // A folder left behind is not worth failing the work for.
    let _ = std::fs::remove_dir_all(&out);
    done
}

/// The file a sidecar tool writes, and nothing else, when it refuses in a
/// way its caller can act on.
const REFUSED: &str = "refused.json";

/// The exit status of a sidecar tool that failed in a way none of its
/// checks meant.
const FAULT_EXIT: i32 = 3;

/// What a `refused.json` says of a solid refused.
#[derive(Debug, PartialEq)]
struct RefusedSolid {
    /// The number asked for, if one was.
    asked: Option<u32>,
    /// How many solids the file has.
    solids: u32,
    /// Each of them in order, or none where the file does not list them.
    each: Vec<OneSolid>,
}

/// What a `refused.json` says of a solid refused. None for one that says
/// something else, or does not read. A file with no `each` reads, and
/// lists no solids; one whose `each` is not the file's solids from the
/// first to the last, in order, does not read.
fn refused_solid(text: &str) -> Option<RefusedSolid> {
    let json: serde_json::Value = serde_json::from_str(text).ok()?;
    let said = |field: &str, value: serde_json::Value| json.get(field) == Some(&value);
    if !(said("schema", "bedev-refusal".into())
        && said("version", 1.into())
        && said("refused", "solid".into()))
    {
        return None;
    }
    let number = |value: &serde_json::Value| u32::try_from(value.as_u64()?).ok();
    let solids = number(json.get("solids")?)?;
    let asked = match json.get("asked")? {
        serde_json::Value::Null => None,
        asked => Some(number(asked)?),
    };
    let point = |value: &serde_json::Value| match value.as_array()?.as_slice() {
        [x, y, z] => Some(P3::new(x.as_f64()?, y.as_f64()?, z.as_f64()?)),
        _ => None,
    };
    let one = |value: &serde_json::Value| {
        let bounds = value.get("box")?;
        Some(OneSolid {
            solid: number(value.get("solid")?)?,
            faces: number(value.get("faces")?)?,
            bounds: Bounds {
                min: point(bounds.get("min")?)?,
                max: point(bounds.get("max")?)?,
            },
        })
    };
    let each = match json.get("each") {
        None => Vec::new(),
        Some(each) => {
            let each: Vec<OneSolid> = each.as_array()?.iter().map(one).collect::<Option<_>>()?;
            let in_order = (1..=solids).eq(each.iter().map(|one| one.solid));
            if !in_order {
                return None;
            }
            each
        }
    };
    Some(RefusedSolid {
        asked,
        solids,
        each,
    })
}

/// The files a tool numbers from the second on: `stem.ext`, `stem_2.ext`,
/// `stem_3.ext`, for as long as they exist.
fn numbered(dir: &Path, stem: &str, ext: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut path = dir.join(format!("{stem}.{ext}"));
    while path.is_file() {
        found.push(path);
        path = dir.join(format!("{stem}_{}.{ext}", found.len() + 1));
    }
    found
}

fn read_text(path: &Path) -> Result<String, ImportError> {
    std::fs::read_to_string(path).map_err(|source| ImportError::Unreadable {
        path: path.to_path_buf(),
        source,
    })
}

/// Read an STL file, binary or text.
pub fn read_stl(path: &Path) -> Result<Vec<Tri>, ImportError> {
    let bytes = std::fs::read(path).map_err(|source| ImportError::Unreadable {
        path: path.to_path_buf(),
        source,
    })?;
    parse_stl(&bytes).map_err(|source| ImportError::Mesh {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedev_geom::mesh::Solid;
    use bedev_math::V3;

    fn sidecar_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sidecar")
    }

    fn fixture_path(name: &str) -> PathBuf {
        sidecar_dir().join("fixtures").join(name)
    }

    /// The text of a carried fixture.
    pub(crate) fn fixture(name: &str) -> String {
        let path = fixture_path(name);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// The carried fixtures whose names end this way, sorted.
    pub(crate) fn fixtures_named(ending: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(sidecar_dir().join("fixtures"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.ends_with(ending))
            .collect();
        names.sort();
        names
    }

    /// A fresh folder for one test's sidecar output, removed when dropped.
    struct OutDir(PathBuf);

    impl OutDir {
        fn new(name: &str) -> OutDir {
            let dir =
                std::env::temp_dir().join(format!("bedev_import_{}_{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            OutDir(dir)
        }
    }

    impl Drop for OutDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The installed sidecar. The tests that run it are slow and need it.
    fn sidecar() -> Sidecar {
        Sidecar::at(sidecar_dir()).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn a_setup_says_only_what_differs_from_the_default() {
        assert!(Setup::default().args().is_empty());
        let setup = Setup {
            solid: Some(2),
            up: Up::ZMinus,
            allowance: Allowance::parse("1,bottom=3").unwrap(),
        };
        assert_eq!(
            setup.args(),
            [
                "--solid",
                "2",
                "--up",
                "z-",
                "--allowance",
                "top=1,bottom=3,x-=1,x+=1,y-=1,y+=1"
            ]
        );
    }

    /// A `refused.json` as the sidecar lays it out, with or without the
    /// list of each solid.
    fn refusal(asked: &str, solids: &str, each: Option<&str>) -> String {
        let each = each.map_or(String::new(), |each| format!("  \"each\": {each},\n"));
        format!(
            "{{\n  \"asked\": {asked},\n{each}  \"refused\": \"solid\",\n  \"schema\": \"bedev-refusal\",\n  \"solids\": {solids},\n  \"version\": 1\n}}\n"
        )
    }

    /// One entry of a refusal's `each`.
    fn entry(solid: u32, faces: u32, max: [f64; 3]) -> String {
        format!(
            "{{\"box\": {{\"max\": {max:?}, \"min\": [0.0, 0.0, 0.0]}}, \"faces\": {faces}, \"solid\": {solid}}}"
        )
    }

    #[test]
    fn a_solid_refused_is_read_from_what_the_sidecar_writes() {
        let read = |asked: &str, solids: &str| refused_solid(&refusal(asked, solids, None));
        let bare = |asked, solids| {
            Some(RefusedSolid {
                asked,
                solids,
                each: Vec::new(),
            })
        };
        assert_eq!(read("5", "2"), bare(Some(5), 2));
        assert_eq!(read("null", "3"), bare(None, 3));
        for (asked, solids) in [("-1", "2"), ("5", "null"), ("\"5\"", "2")] {
            assert_eq!(read(asked, solids), None, "{asked} {solids}");
        }
        let other = refusal("5", "2", None).replace("\"solid\"", "\"blank\"");
        assert_eq!(refused_solid(&other), None);
        assert_eq!(refused_solid("not json"), None);
    }

    #[test]
    fn each_solid_of_a_refusal_is_read_in_the_files_order() {
        let list = |entries: &[String]| format!("[{}]", entries.join(", "));
        let pair = [
            entry(1, 12, [60.0, 40.0, 20.0]),
            entry(2, 6, [10.0, 10.0, 5.0]),
        ];
        let read = refused_solid(&refusal("null", "2", Some(&list(&pair)))).unwrap();
        assert_eq!((read.asked, read.solids), (None, 2));
        let origin = P3::new(0.0, 0.0, 0.0);
        assert_eq!(
            read.each,
            [
                OneSolid {
                    solid: 1,
                    faces: 12,
                    bounds: Bounds {
                        min: origin,
                        max: P3::new(60.0, 40.0, 20.0),
                    },
                },
                OneSolid {
                    solid: 2,
                    faces: 6,
                    bounds: Bounds {
                        min: origin,
                        max: P3::new(10.0, 10.0, 5.0),
                    },
                },
            ]
        );
        // A file of no solids lists none.
        let none = refused_solid(&refusal("null", "0", Some("[]"))).unwrap();
        assert!(none.each.is_empty());
        // A list that is not every solid of the file, from the first in
        // order, is not read, and nor is the refusal it is in.
        let swapped = [pair[1].clone(), pair[0].clone()];
        let twice = [pair[0].clone(), pair[0].clone()];
        for (solids, each) in [
            ("2", list(&pair[..1])),
            ("1", list(&pair)),
            ("2", list(&swapped)),
            ("2", list(&twice)),
            ("2", "[]".to_string()),
            ("2", "null".to_string()),
            ("1", "[{\"solid\": 1, \"faces\": 6}]".to_string()),
            (
                "1",
                list(&[entry(1, 6, [1.0, 1.0, 1.0]).replace("6,", "-6,")]),
            ),
            (
                "1",
                list(&[entry(1, 6, [1.0, 1.0, 1.0]).replace("[1.0, 1.0, 1.0]", "[1.0, 1.0]")]),
            ),
        ] {
            let text = refusal("null", solids, Some(&each));
            assert_eq!(refused_solid(&text), None, "{text}");
        }
    }

    #[test]
    fn a_folder_without_the_environment_is_not_an_installed_sidecar() {
        let nowhere = std::env::temp_dir().join("bedev_import_no_sidecar_here");
        match Sidecar::at(&nowhere) {
            Err(ImportError::NotInstalled { looked_for }) => {
                assert!(looked_for.starts_with(&nowhere));
                assert!(looked_for.to_string_lossy().contains(".venv"));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn numbered_files_are_found_in_order_until_one_is_missing() {
        let out = OutDir::new("numbered");
        std::fs::create_dir_all(&out.0).unwrap();
        for name in ["surface.patch", "surface_2.patch", "surface_4.patch"] {
            std::fs::write(out.0.join(name), "").unwrap();
        }
        let found = numbered(&out.0, "surface", "patch");
        assert_eq!(
            found,
            [out.0.join("surface.patch"), out.0.join("surface_2.patch")]
        );
        assert!(numbered(&out.0, "meridian", "spline").is_empty());
    }

    #[test]
    fn every_step_file_has_the_script_that_made_it() {
        let scripts: String = fixtures_named(".py").iter().map(|n| fixture(n)).collect();
        let steps = fixtures_named(".step");
        assert_eq!(steps.len(), 42);
        for step in steps {
            assert!(
                scripts.contains(&format!("\"{step}\"")),
                "{step} has no generator"
            );
        }
    }

    #[test]
    fn the_carried_curves_and_surface_are_well_formed() {
        // A cap's meridian starts on the axis and a funnel's ends near it;
        // both run from their top down.
        for name in fixtures_named(".golden.spline") {
            let curve = parse_spline(&fixture(&name)).unwrap_or_else(|e| panic!("{name}: {e}"));
            let (u0, u1) = curve.domain();
            let (top, bottom) = (curve.eval(u0), curve.eval(u1));
            assert!(top.1 > bottom.1, "{name}: {top:?} to {bottom:?}");
            assert!(top.0 >= 0.0 && bottom.0 >= 0.0, "{name}");
        }
        let patch = parse_patch(&fixture("patch_cap.surface.golden.patch")).unwrap();
        assert_eq!(patch.poles.len(), patch.n_u * patch.n_v);
    }

    #[test]
    fn the_carried_mesh_reads_as_triangles() {
        let tris = read_stl(&fixture_path("freeform_cap.mesh.golden.stl")).unwrap();
        assert!(tris.len() > 50, "{} triangles", tris.len());
        assert!(matches!(
            read_stl(&fixture_path("no_such.stl")),
            Err(ImportError::Unreadable { .. })
        ));
        assert!(matches!(
            read_stl(&fixture_path("block_bore.report.golden.json")),
            Err(ImportError::Mesh { .. })
        ));
    }

    /// Every report golden: the STEP file, the setup, the golden's name.
    fn report_goldens() -> Vec<(&'static str, Setup, &'static str)> {
        let plain = Setup::default();
        let back = Setup {
            up: Up::ZMinus,
            ..plain
        };
        let mut all: Vec<(&str, Setup, &str)> = [
            "block_bore",
            "quadric_boss",
            "pocket_plate",
            "drilled_plate",
            "outer_profile",
            "trim_wire",
            "lip_bore",
            "pocket_post",
            "ledge_face",
            "sunken_bore",
            "disc_step",
            "chamfer_plate",
            "uneven_bevels",
            "rib_head",
            "mushroom",
            "rib_disc",
            "through_chamfer",
            "step_hole",
            "split_hole",
            "open_pocket",
            "block_level",
            "boss_chamfer",
            "round_corners",
            "broken_edges",
            "side_groove",
            "sloped_block",
            "sloped_rim",
            "foot_rounds",
            "footed_bosses",
            "drafted_tube",
            "disc_ribs",
        ]
        .into_iter()
        .map(|name| (name, plain, name))
        .collect();
        all.extend([
            ("through_chamfer", back, "through_chamfer_back"),
            ("rib_disc", back, "rib_disc_back"),
            ("step_hole", back, "step_hole_back"),
            ("split_hole", back, "split_hole_back"),
        ]);
        let solid = Setup {
            solid: Some(1),
            ..plain
        };
        let tilted = Setup {
            up: Up::YPlus,
            ..plain
        };
        let grown = Setup {
            allowance: Allowance::parse("1").unwrap(),
            ..plain
        };
        all.extend([
            ("assembly_pair", solid, "assembly_pair"),
            ("tilted_plate", tilted, "tilted_plate"),
            ("block_outline", grown, "block_outline"),
        ]);
        all
    }

    #[test]
    fn the_golden_table_covers_every_carried_report() {
        let mut tabled: Vec<String> = report_goldens()
            .iter()
            .map(|(_, _, golden)| format!("{golden}.report.golden.json"))
            .collect();
        tabled.sort();
        assert_eq!(tabled, fixtures_named(".report.golden.json"));
    }

    #[test]
    #[ignore = "slow"]
    fn the_sidecar_writes_every_report_as_its_golden_holds_it() {
        let sidecar = sidecar();
        for (step, setup, golden) in report_goldens() {
            let out = OutDir::new(golden);
            let import = sidecar
                .import_step(&fixture_path(&format!("{step}.step")), &out.0, &setup)
                .unwrap_or_else(|e| panic!("{golden}: {e}"));
            let written = std::fs::read_to_string(out.0.join("report.json")).unwrap();
            let held = fixture(&format!("{golden}.report.golden.json"));
            assert!(written == held, "{golden}: report.json is not its golden");
            assert_eq!(import.report, Report::parse(&held).unwrap(), "{golden}");
            let written = std::fs::read_to_string(out.0.join("faces.json")).unwrap();
            let held = fixture(&format!("{golden}.faces.golden.json"));
            assert!(written == held, "{golden}: faces.json is not its golden");
            assert_eq!(import.faces, Model::parse(&held).unwrap(), "{golden}");
            assert_eq!(import.report.up, setup.up, "{golden}");

            // The picture of the model is a closed solid: a point far
            // outside it is outside, by about the distance it was put at.
            let model = import
                .model
                .unwrap_or_else(|| panic!("{golden}: no model.stl"));
            assert!(model.len() >= 12, "{golden}: {} triangles", model.len());
            let far = Solid::new(&model).signed_distance(P3::new(1e4, 1e4, 1e4));
            assert!(far > 9e3, "{golden}: {far}");
        }
    }

    #[test]
    #[ignore = "slow"]
    fn a_preview_turned_and_grown_is_what_an_import_reads_and_writes() {
        /// How far a facet of `model.stl` may stand off the model,
        /// `MODEL_DEFLECTION_MM` in `sidecar/import_step.py`.
        const PICTURE: f64 = 0.1;
        let sidecar = sidecar();
        // `fmt` writes the picture and the box to three decimals, and a
        // number the kernel turned may round the other way at the last.
        let near = |a: P3, b: P3| (a - b).length() <= 2e-3;
        let allowance = Allowance::parse("2,bottom=5,x+=10").unwrap();
        let every = &Up::ALL[..];
        let cases = [
            ("block_bore", Some(1), every),
            ("tilted_plate", None, every),
            ("assembly_pair", Some(2), every),
            ("sloped_block", None, every),
        ];
        for (name, solid, ups) in cases {
            let step = fixture_path(&format!("{name}.step"));
            let started = std::time::Instant::now();
            let preview = sidecar
                .preview(&step, solid)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            eprintln!("{name}: preview in {:?}", started.elapsed());
            assert_eq!(preview.solid, solid.unwrap_or(1), "{name}");
            assert_eq!(preview.source, format!("{name}.step"));
            for (k, &up) in ups.iter().enumerate() {
                let at = format!("{name} up {}", up.word());
                let setup = Setup {
                    solid,
                    up,
                    allowance: Allowance::default(),
                };
                let out = OutDir::new(&format!("preview_{name}_{k}"));
                let import = sidecar
                    .import_step(&step, &out.0, &setup)
                    .unwrap_or_else(|e| panic!("{at}: {e}"));
                let turned = preview.turned(up);

                // The same picture: unturned, the same triangles; turned,
                // the kernel lays its triangles out afresh, and every
                // corner of each picture lies on the other's surface, as
                // near as the mesher keeps to the model's.
                let model = import.model.expect("the model's picture");
                if up == Up::ZPlus {
                    assert_eq!(preview.model, model, "{at}");
                }
                for (from, onto) in [(&turned.model, &model), (&model, &turned.model)] {
                    let onto = Solid::new(onto);
                    for p in from.iter().flat_map(|tri| tri.v) {
                        let off = onto.signed_distance(p).abs();
                        assert!(off <= PICTURE + 2e-3, "{at}: {p:?} is {off} off");
                    }
                }

                // The same box, and the blank it grows into is the stock
                // the project text is written with.
                let (min, max) = (import.faces.min, import.faces.max);
                assert!(
                    near(turned.bounds.min, min) && near(turned.bounds.max, max),
                    "{at}: {:?} {min:?} {max:?}",
                    turned.bounds
                );
                let blank = turned.bounds.with(&allowance);
                let stock = propose_from(&import.faces, &allowance).stock;
                assert!(
                    near(blank.min, stock.min) && near(blank.max, stock.max),
                    "{at}"
                );

                // The same faces, and a flat one faces as the import says;
                // the face whose `up` this is faces up.
                assert_eq!(turned.faces.len(), import.faces.faces.len(), "{at}");
                for (seen, shape) in turned.faces.iter().zip(&import.faces.faces) {
                    assert_eq!(
                        (&seen.id, &seen.surface),
                        (&shape.id, &shape.surface),
                        "{at}"
                    );
                    let normal = shape.flat.as_ref().map(|flat| flat.normal);
                    assert_eq!(seen.normal.is_some(), normal.is_some(), "{at} {}", seen.id);
                    if let (Some(a), Some(b)) = (seen.normal, normal) {
                        assert!((a - b).length() < 1e-8, "{at} {}: {a:?} {b:?}", seen.id);
                    }
                }
                for face in &preview.faces {
                    if face.up() == Ok(up) {
                        let shape = import.faces.face(&face.id).unwrap();
                        assert_eq!(shape.flat.as_ref().unwrap().normal, V3::Z, "{at}");
                    }
                }
            }
        }

        // A slope faces along no axis, and cannot be turned up.
        let slopes = sidecar
            .preview(&fixture_path("sloped_block.step"), None)
            .unwrap();
        let leaning = slopes
            .faces
            .iter()
            .filter(|face| matches!(face.up(), Err(UpError::Leaning { .. })))
            .count();
        assert!(leaning > 0);

        // A file of several solids is refused without one, as an import is.
        let pair = fixture_path("assembly_pair.step");
        match sidecar.preview(&pair, None) {
            Err(ImportError::Solid {
                asked: None,
                solids: 2,
                each,
                ..
            }) => assert_eq!(each, pair_solids()),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    #[ignore = "slow"]
    fn ruled_walls_lie_on_the_faces_of_the_model_they_come_from() {
        let out = OutDir::new("drafted_tube");
        let import = sidecar()
            .import_step(
                &fixture_path("drafted_tube.step"),
                &out.0,
                &Setup::default(),
            )
            .unwrap();
        let proposals = propose(&import.faces);
        let text = proposals.text();
        let project = bedev_project::Project::read(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        let ruled: Vec<&Proposal> = proposals
            .surfaces
            .iter()
            .filter(|p| matches!(p.kind, Kind::Ruled { .. }))
            .collect();
        assert_eq!(ruled.len(), 2);
        // Every point of the model's picture lies on one of its faces, and
        // the finished part the text says has all of them on its surface:
        // as near as the sidecar says the faces lie to the walls, and the
        // text is written.
        let tolerance = import.faces.faces[1].flat.as_ref().unwrap().ruled[0].tolerance;
        let off = ruled
            .iter()
            .map(|p| p.ruled.as_ref().unwrap().off)
            .fold(0.0, f64::max);
        let tris = import.model.expect("the model's picture");
        let mut most: f64 = 0.0;
        for tri in &tris {
            for p in tri.v {
                most = most.max(project.finished(p).abs());
            }
        }
        assert!(tris.len() > 100, "{} triangles", tris.len());
        assert!(most < off + 1e-4 && most < tolerance, "{most}, {off}");
    }

    /// The two solids of `assembly_pair.step` as the file has them: a
    /// plate with a bore, and a block beside it.
    fn pair_solids() -> [OneSolid; 2] {
        let one = |solid, faces, min: [f64; 3], max: [f64; 3]| OneSolid {
            solid,
            faces,
            bounds: Bounds {
                min: P3::new(min[0], min[1], min[2]),
                max: P3::new(max[0], max[1], max[2]),
            },
        };
        [
            one(1, 8, [0.0, 0.0, 0.0], [60.0, 40.0, 10.0]),
            one(2, 6, [80.0, 0.0, 0.0], [100.0, 20.0, 10.0]),
        ]
    }

    #[test]
    #[ignore = "slow"]
    fn a_file_of_several_solids_is_refused_until_one_is_chosen() {
        let out = OutDir::new("assembly_refused");
        let pair = fixture_path("assembly_pair.step");
        match sidecar().import_step(&pair, &out.0, &Setup::default()) {
            Err(ImportError::Solid {
                tool,
                asked: None,
                solids: 2,
                each,
                message,
            }) => {
                assert_eq!(tool, "import_step.py");
                assert!(message.contains("2 solids"), "{message}");
                assert_eq!(each, pair_solids());
            }
            other => panic!("{other:?}"),
        }
        assert!(
            !out.0.join("report.json").exists(),
            "a refusal writes nothing"
        );
        // One past them is refused, by the number asked for, and so is
        // nought: solids are counted from one.
        for asked in [3, 0] {
            let setup = Setup {
                solid: Some(asked),
                ..Setup::default()
            };
            match sidecar().import_step(&pair, &out.0, &setup) {
                Err(ImportError::Solid {
                    asked: said,
                    solids: 2,
                    each,
                    message,
                    ..
                }) => {
                    assert_eq!(said, Some(asked));
                    assert!(message.contains("out of range"), "{message}");
                    assert_eq!(each, pair_solids());
                }
                other => panic!("{other:?}"),
            }
            assert!(!out.0.join("report.json").exists());
        }
        // The other tools that read a solid refuse it alike.
        let setup = Setup {
            solid: Some(3),
            ..Setup::default()
        };
        match sidecar().export_mesh(&pair, &out.0, &setup) {
            Err(ImportError::Solid {
                solids: 2, each, ..
            }) => assert_eq!(each, pair_solids()),
            other => panic!("{other:?}"),
        }
        // A refusal for another reason says nothing of a solid, whatever
        // an earlier one left.
        let bore = fixture_path("block_bore.step");
        let refused = sidecar().export_mesh(&bore, &out.0, &Setup::default());
        assert!(
            matches!(refused, Err(ImportError::Refused { .. })),
            "{refused:?}"
        );
    }

    #[test]
    #[ignore = "slow"]
    fn the_freeform_mesh_is_written_as_its_golden_holds_it() {
        let out = OutDir::new("mesh");
        let sidecar = sidecar();
        let tris = sidecar
            .export_mesh(
                &fixture_path("freeform_cap.step"),
                &out.0,
                &Setup::default(),
            )
            .unwrap();
        let written = std::fs::read_to_string(out.0.join("mesh.stl")).unwrap();
        assert!(
            written == fixture("freeform_cap.mesh.golden.stl"),
            "mesh.stl is not its golden"
        );
        assert_eq!(
            tris,
            read_stl(&fixture_path("freeform_cap.mesh.golden.stl")).unwrap()
        );

        // A model whose every face is an equation has nothing to tessellate.
        let none = OutDir::new("mesh_refused");
        let refused =
            sidecar.export_mesh(&fixture_path("block_bore.step"), &none.0, &Setup::default());
        assert!(
            matches!(refused, Err(ImportError::Refused { .. })),
            "{refused:?}"
        );
        assert!(
            !none.0.join("mesh.stl").exists(),
            "a refusal writes nothing"
        );
    }

    #[test]
    #[ignore = "slow"]
    fn exact_curves_and_surfaces_are_written_as_their_goldens_hold_them() {
        let sidecar = sidecar();
        let exact = |step: &str, out: &OutDir| {
            sidecar.export_exact(&fixture_path(step), &out.0, &Setup::default())
        };
        for (step, golden) in [
            ("spline_cap.step", "spline_cap.meridian.golden.spline"),
            ("spline_funnel.step", "spline_funnel.meridian.golden.spline"),
        ] {
            let out = OutDir::new(step);
            let read = exact(step, &out).unwrap_or_else(|e| panic!("{step}: {e}"));
            let written = std::fs::read_to_string(out.0.join("meridian.spline")).unwrap();
            assert!(
                written == fixture(golden),
                "{step}: meridian.spline is not its golden"
            );
            assert_eq!(read.meridians, [parse_spline(&fixture(golden)).unwrap()]);
            assert!(read.patches.is_empty(), "{step}");
        }
        let out = OutDir::new("patch_cap");
        let read = exact("patch_cap.step", &out).unwrap();
        let written = std::fs::read_to_string(out.0.join("surface.patch")).unwrap();
        let golden = fixture("patch_cap.surface.golden.patch");
        assert!(written == golden, "surface.patch is not its golden");
        assert_eq!(read.patches, [parse_patch(&golden).unwrap()]);

        // A trimmed patch is never read as its whole rectangle.
        let out = OutDir::new("patch_trimmed");
        let refused = exact("patch_trimmed.step", &out);
        assert!(
            matches!(refused, Err(ImportError::Refused { .. })),
            "{refused:?}"
        );
    }

    #[test]
    #[ignore = "slow"]
    fn the_tools_with_no_reader_here_still_write_what_their_goldens_hold() {
        let sidecar = sidecar();
        let out = OutDir::new("dxf");
        sidecar
            .run(
                "import_dxf_profile.py",
                &fixture_path("form_tool.dxf"),
                &out.0,
                &[],
            )
            .unwrap();
        let written = std::fs::read_to_string(out.0.join("profile.svg")).unwrap();
        assert!(
            written == fixture("form_tool.profile.golden.svg"),
            "profile.svg is not its golden"
        );

        for name in ["disc_step", "chamfer_plate"] {
            let out = OutDir::new(&format!("stock_{name}"));
            sidecar
                .run(
                    "import_stock.py",
                    &fixture_path(&format!("{name}.step")),
                    &out.0,
                    &[],
                )
                .unwrap();
            let written = std::fs::read_to_string(out.0.join("proposed_stock.part")).unwrap();
            let held = fixture(&format!("{name}.stock.golden.part"));
            assert!(
                written == held,
                "{name}: proposed_stock.part is not its golden"
            );
        }
    }

    #[test]
    #[ignore = "slow"]
    fn every_carried_model_imports_or_is_refused_whichever_way_is_up() {
        let sidecar = sidecar();
        let allowance = Allowance::parse("2,bottom=5").unwrap();
        let mut faults = Vec::new();
        for step in fixtures_named(".step") {
            for up in Up::ALL {
                let setup = Setup {
                    up,
                    ..Setup::default()
                };
                let asked = format!("{step} --up {}", up.word());
                match sidecar.propose(&fixture_path(&step), &setup, &allowance) {
                    Ok(proposals) => {
                        let text = proposals.text();
                        let project = match bedev_project::Project::read(&text) {
                            Ok(project) => project,
                            Err(e) => {
                                faults.push(format!("{asked}: the text does not read: {e}"));
                                continue;
                            }
                        };
                        let Bounds { min, max } = proposals.stock;
                        let each = 17;
                        let along = |low: f64, high: f64, i: usize| {
                            low + (high - low) * (i as f64 + 0.4871) / each as f64
                        };
                        let kept = (0..each * each * each)
                            .map(|i| {
                                P3::new(
                                    along(min.x, max.x, i % each),
                                    along(min.y, max.y, i / each % each),
                                    along(min.z, max.z, i / each / each),
                                )
                            })
                            .filter(|p| project.finished(*p) < 0.0)
                            .count();
                        if kept == 0 {
                            faults.push(format!("{asked}: the finished part is empty"));
                        }
                    }
                    Err(ImportError::Refused { .. } | ImportError::Solid { .. }) => {}
                    Err(e) => faults.push(format!("{asked}: {e}")),
                }
            }
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    /// The box a `stock Box(...)` statement says, as its low and high
    /// corners.
    fn stock_box(text: &str) -> Bounds {
        let words = text
            .lines()
            .find_map(|line| line.strip_prefix("stock Box("))
            .and_then(|rest| rest.strip_suffix(')'))
            .unwrap_or_else(|| panic!("no stock Box in\n{text}"));
        let value = |key: &str| -> f64 {
            words
                .split(", ")
                .find_map(|word| word.strip_prefix(key)?.strip_prefix('='))
                .and_then(|v| v.parse().ok())
                .unwrap_or_else(|| panic!("no {key} in {words}"))
        };
        let (w, l, h) = (value("w"), value("l"), value("h"));
        let (x, y, z) = (value("x"), value("y"), value("z"));
        Bounds {
            min: P3::new(x, y, z - h),
            max: P3::new(x + w, y + l, z),
        }
    }

    #[test]
    #[ignore = "slow"]
    fn the_sidecar_reads_an_allowance_as_the_import_does() {
        let sidecar = sidecar();
        let model = Model::parse(&fixture("chamfer_plate.faces.golden.json")).unwrap();
        let step = fixture_path("chamfer_plate.step");
        for words in [
            "2",
            "2,bottom=5",
            "top=4",
            "1.5,x+=10,y-=0.25",
            "3,bottom=0",
        ] {
            let allowance = Allowance::parse(words).unwrap();
            let imported = propose_from(&model, &allowance).stock;
            // The words as a person gives them, and as a `Setup` says them.
            let setup = Setup {
                allowance,
                ..Setup::default()
            };
            let said = [
                vec!["--allowance".to_string(), words.to_string()],
                setup.args(),
            ];
            for args in said {
                let out = OutDir::new("stock_allowance");
                sidecar
                    .run("import_stock.py", &step, &out.0, &args)
                    .unwrap_or_else(|e| panic!("{words}: {e}"));
                let text = std::fs::read_to_string(out.0.join("proposed_stock.part")).unwrap();
                let proposed = stock_box(&text);
                let apart = (proposed.min - imported.min)
                    .length()
                    .max((proposed.max - imported.max).length());
                assert!(apart < 1e-6, "{words} {args:?}: {proposed:?} {imported:?}");
            }
        }
    }
}
