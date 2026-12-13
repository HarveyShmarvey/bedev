//! The oracle: what the previous engine did, kept as evidence.
//!
//! `oracle/` holds one folder for each project the previous engine cut,
//! with the program it wrote for it. This crate reads such a program into
//! legs between poses and measures them against a path from the new
//! pipeline, by where the tool cut and within a stated tolerance. A
//! difference is a question to look into. It is never a failed build, and
//! bytes are never compared.

pub mod cases;
pub mod compare;
pub mod read;

use std::path::{Path, PathBuf};
use std::{fs, io};

pub use compare::{compare, legs, Difference, Stray, SPACING, TOLERANCE, TURN_TOLERANCE};
pub use read::{Fault, Leg, Program, ReadError, Section, ARC_CHORD};

/// The ending of a project's folder name.
const FOLDER: &str = ".cam";

/// The name of the old program inside a project's folder.
const PROGRAM: &str = "old.gcode";

/// One project the previous engine cut.
#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    /// The folder's name without its ending.
    pub name: String,
    pub folder: PathBuf,
}

/// Why a project's old program could not be had.
#[derive(Debug)]
pub enum OldError {
    /// The file is there and could not be opened.
    Open(io::Error),
    Read(ReadError),
}

impl std::fmt::Display for OldError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OldError::Open(e) => write!(f, "cannot open the old program: {e}"),
            OldError::Read(e) => write!(f, "cannot read the old program: {e}"),
        }
    }
}

impl std::error::Error for OldError {}

impl Project {
    /// The program the previous engine wrote. `None` when it wrote none,
    /// which is what it did for a project it refused.
    pub fn old(&self) -> Result<Option<Program>, OldError> {
        let text = match fs::read_to_string(self.folder.join(PROGRAM)) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(OldError::Open(e)),
        };
        Program::read(&text).map(Some).map_err(OldError::Read)
    }
}

/// Every project under a folder, by name.
pub fn projects(root: &Path) -> io::Result<Vec<Project>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str().and_then(|n| n.strip_suffix(FOLDER)) else {
            continue;
        };
        if entry.file_type()?.is_dir() {
            found.push(Project {
                name: name.to_string(),
                folder: entry.path(),
            });
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

/// What a set of legs amounts to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tally {
    /// How many legs cut.
    pub cuts: usize,
    /// The length cut, in millimetres.
    pub cut: f64,
    /// The length travelled without cutting, in millimetres.
    pub travel: f64,
    /// The box round every cutting tip, low corner then high. `None` when
    /// nothing cuts.
    pub reach: Option<([f64; 3], [f64; 3])>,
}

/// Count and measure a set of legs.
pub fn tally<'a>(legs: impl IntoIterator<Item = &'a Leg>) -> Tally {
    let mut t = Tally {
        cuts: 0,
        cut: 0.0,
        travel: 0.0,
        reach: None,
    };
    for leg in legs {
        if leg.feed.is_none() {
            t.travel += leg.length();
            continue;
        }
        t.cuts += 1;
        t.cut += leg.length();
        for p in [leg.from.tip, leg.to.tip] {
            let p = [p.x, p.y, p.z];
            let (lo, hi) = t.reach.get_or_insert((p, p));
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tally_keeps_cutting_and_travel_apart() {
        let program = Program::read(
            "M06 T1\nG00 X0.000 Y0.000 Z5.000\nG00 Z1.000\nG01 Z-2.000 F100.000\nG01 X30.000 Y40.000\nG00 Z5.000\n",
        )
        .expect("reads");
        let t = tally(program.legs());
        assert_eq!(t.cuts, 2);
        assert_eq!(t.cut, 53.0);
        assert_eq!(t.travel, 11.0);
        assert_eq!(t.reach, Some(([0.0, 0.0, -2.0], [30.0, 40.0, 1.0])));
    }

    #[test]
    fn nothing_cut_reaches_nowhere() {
        let t = tally(std::iter::empty());
        assert_eq!((t.cuts, t.reach), (0, None));
    }

    #[test]
    fn projects_are_the_folders_with_the_ending_in_name_order() {
        let root = std::env::temp_dir().join(format!("bedev-oracle-{}", std::process::id()));
        for name in ["b.cam", "a.cam", "notes"] {
            fs::create_dir_all(root.join(name)).expect("folder");
        }
        fs::write(root.join("c.cam"), "a file, not a folder").expect("file");
        fs::write(root.join("a.cam").join(PROGRAM), "M06 T1\n").expect("program");
        let found = projects(&root).expect("lists");
        let names: Vec<&str> = found.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["a", "b"]);
        assert_eq!(found[0].old().expect("reads"), Some(Program::default()));
        assert!(found[1].old().expect("absent is not a fault").is_none());
        fs::remove_dir_all(&root).expect("tidy");
    }
}
