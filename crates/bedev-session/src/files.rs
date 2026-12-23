//! A project's files: the machine's file a project names, found beside
//! the project's, the two read together, and the names of the files a
//! setup's program and its sheet are written to.

use std::fmt;
use std::path::{Path, PathBuf};

use bedev_machine::Machine;
use bedev_project::{Project, ProjectError};

/// What the name of a program's file ends in.
pub const PROGRAM: &str = "nc";

/// What the name of a sheet's file ends in, in the place of [`PROGRAM`].
pub const SHEET: &str = "sheet.txt";

/// A setup whose name does not name a file: it is not written with
/// letters, digits, `_` and `-` alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoFileName(pub String);

impl fmt::Display for NoFileName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "setup `{}` is not written with letters, digits, `_` and `-` alone, so it does not name a file",
            self.0
        )
    }
}

impl std::error::Error for NoFileName {}

/// The name of the file a setup's program is written to: the name of
/// the project's file less its ending, then the setup's name, then
/// [`PROGRAM`].
pub fn program_name(project: &Path, setup: &str) -> Result<String, NoFileName> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if setup.is_empty() || !setup.chars().all(plain) {
        return Err(NoFileName(setup.to_string()));
    }
    let stem = project
        .file_stem()
        .map_or_else(|| "program".into(), |s| s.to_string_lossy());
    Ok(format!("{stem}.{setup}.{PROGRAM}"))
}

/// Two setups whose names differ only in their capitals: where a file's
/// name is found whatever its capitals, their programs, and their sheets,
/// would be written to one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OneFile {
    pub other: String,
    pub setup: String,
}

impl fmt::Display for OneFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "setups `{}` and `{}` differ only in their capitals, so their programs name one file",
            self.other, self.setup
        )
    }
}

impl std::error::Error for OneFile {}

/// Refuses setups two of whose names differ only in their capitals.
pub fn one_file_each<'a>(setups: impl IntoIterator<Item = &'a String>) -> Result<(), OneFile> {
    let mut before: Vec<&String> = Vec::new();
    for setup in setups {
        if let Some(other) = before.iter().find(|o| o.eq_ignore_ascii_case(setup)) {
            return Err(OneFile {
                other: other.to_string(),
                setup: setup.clone(),
            });
        }
        before.push(setup);
    }
    Ok(())
}

/// The name of the file a setup's sheet is written to, from its
/// program's: [`SHEET`] in the place of [`PROGRAM`].
pub fn sheet_name(program: &str) -> String {
    let stem = program.strip_suffix(PROGRAM).unwrap_or(program);
    format!("{stem}{SHEET}")
}

/// The machine's file a project names, which is looked for beside the
/// project's file. Nothing for a project that names none.
pub fn machine_file(file: &Path, project: &Project) -> Option<PathBuf> {
    let name = project.machine.as_ref()?;
    Some(file.with_file_name(name))
}

/// Why a project's machine was not read.
#[derive(Debug)]
pub enum NoMachine {
    /// The project names no machine.
    NotNamed,
    /// The machine's file could not be opened or read.
    File(PathBuf, std::io::Error),
    /// The machine's text does not read.
    Reads(PathBuf, ProjectError),
}

impl fmt::Display for NoMachine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NoMachine::NotNamed => write!(f, "the project has no `machine` line"),
            NoMachine::File(path, e) => write!(f, "{}: {e}", path.display()),
            NoMachine::Reads(path, e) => write!(f, "{}: {e}", path.display()),
        }
    }
}

impl std::error::Error for NoMachine {}

/// Reads the machine's file that `project` names beside `file`.
pub fn machine_beside(file: &Path, project: &Project) -> Result<Machine, NoMachine> {
    let beside = machine_file(file, project).ok_or(NoMachine::NotNamed)?;
    let text = std::fs::read_to_string(&beside).map_err(|e| NoMachine::File(beside.clone(), e))?;
    bedev_project::machine(&text).map_err(|e| NoMachine::Reads(beside, e))
}

/// A project and the machine it names, as their files say them.
#[derive(Debug)]
pub struct Opened {
    pub project: Project,
    pub machine: Machine,
    /// The machine's file, which is looked for beside the project's.
    pub machine_file: PathBuf,
}

/// Why a project and the machine it names were not read.
#[derive(Debug)]
pub enum NotOpened {
    /// The project's file could not be opened or read.
    File(PathBuf, std::io::Error),
    /// The project's text does not read.
    Project(PathBuf, ProjectError),
    /// The project, whose file this is, names no machine.
    NoMachine(PathBuf),
    /// The machine the project names was not read.
    Machine(NoMachine),
}

impl fmt::Display for NotOpened {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotOpened::File(path, e) => write!(f, "{}: {e}", path.display()),
            NotOpened::Project(path, e) => write!(f, "{}: {e}", path.display()),
            NotOpened::NoMachine(path) => {
                write!(f, "{}: {}", path.display(), NoMachine::NotNamed)
            }
            NotOpened::Machine(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for NotOpened {}

/// Reads a project's file and the file of the machine it names. The
/// project is its file's, by name: a program says the name. And it is
/// to be planned for that machine: with its rates, where a setup leaves
/// out stretches of a pass.
pub fn open(path: &Path) -> Result<Opened, NotOpened> {
    let at = || path.to_path_buf();
    let text = std::fs::read_to_string(path).map_err(|e| NotOpened::File(at(), e))?;
    let project = Project::read(&text).map_err(|e| NotOpened::Project(at(), e))?;
    let project = match path.file_name().and_then(|name| name.to_str()) {
        Some(name) => project.from_file(name),
        None => project,
    };
    let machine_file = machine_file(path, &project).ok_or_else(|| NotOpened::NoMachine(at()))?;
    let machine = machine_beside(path, &project).map_err(NotOpened::Machine)?;
    let project = project.planned_for(&machine);
    Ok(Opened {
        project,
        machine,
        machine_file,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cases() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../bedev-oracle/cases")
    }

    #[test]
    fn setups_whose_names_differ_only_in_their_capitals_are_refused() {
        let named = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(one_file_each(&named(&["Top", "Side"])), Ok(()));
        let refused = one_file_each(&named(&["Top", "Side", "top"])).unwrap_err();
        assert_eq!((&*refused.other, &*refused.setup), ("Top", "top"));
    }

    #[test]
    fn a_setups_files_are_named_for_the_project_and_the_setup() {
        let project = Path::new("parts/disc.part");
        assert_eq!(program_name(project, "Top"), Ok("disc.Top.nc".to_string()));
        assert_eq!(sheet_name("disc.Top.nc"), "disc.Top.sheet.txt");
        for setup in ["", "..", "../Top", "a b", "a.b"] {
            let refused = program_name(project, setup);
            assert_eq!(refused, Err(NoFileName(setup.to_string())));
        }
        assert_eq!(
            NoFileName("..".to_string()).to_string(),
            "setup `..` is not written with letters, digits, `_` and `-` alone, so it does not name a file"
        );
        // A project's file with no name still names its programs.
        assert_eq!(
            program_name(Path::new(""), "Top"),
            Ok("program.Top.nc".to_string())
        );
    }

    #[test]
    fn a_project_is_read_with_the_machine_beside_it_by_its_files_name() {
        let file = cases().join("drilled_plate.part");
        let opened = open(&file).unwrap();
        assert_eq!(opened.machine_file, cases().join("mill.machine"));
        assert_eq!(
            machine_file(&file, &opened.project),
            Some(opened.machine_file.clone())
        );
        // Only the file's name is kept, and not the folders before it.
        let text = std::fs::read_to_string(&file).unwrap();
        let named = Project::read(&text)
            .unwrap()
            .from_file("drilled_plate.part");
        assert_eq!(opened.project.file, named.file);
        let beside = machine_beside(&file, &opened.project).unwrap();
        assert_eq!(format!("{beside:?}"), format!("{:?}", opened.machine));
    }

    #[test]
    fn why_a_project_or_its_machine_is_not_read_says_whose_file_it_is() {
        let dir = std::env::temp_dir().join(format!("bedev-session-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("p.part");
        let at = file.display().to_string();

        let gone = open(&file).unwrap_err();
        assert!(matches!(gone, NotOpened::File(..)), "{gone}");
        assert!(gone.to_string().starts_with(&format!("{at}: ")), "{gone}");

        std::fs::write(&file, "units furlongs\n").unwrap();
        let unread = open(&file).unwrap_err();
        assert!(matches!(unread, NotOpened::Project(..)), "{unread}");
        assert!(
            unread.to_string().starts_with(&format!("{at}: ")),
            "{unread}"
        );

        let stock = "units mm\nstock Box(w=50, l=50, h=20, x=0, y=0, z=0)\n";
        std::fs::write(&file, stock).unwrap();
        let unnamed = open(&file).unwrap_err();
        assert_eq!(
            unnamed.to_string(),
            format!("{at}: the project has no `machine` line")
        );
        let project = Project::read(stock).unwrap();
        assert_eq!(machine_file(&file, &project), None);
        assert!(matches!(
            machine_beside(&file, &project),
            Err(NoMachine::NotNamed)
        ));

        // What is wrong with the machine's file is said of that file.
        let named = format!(
            "units mm\nmachine \"m.machine\"\n{}",
            &stock["units mm\n".len()..]
        );
        std::fs::write(&file, &named).unwrap();
        let machine = dir.join("m.machine").display().to_string();
        let missing = open(&file).unwrap_err();
        assert!(
            matches!(&missing, NotOpened::Machine(NoMachine::File(..))),
            "{missing}"
        );
        assert!(
            missing.to_string().starts_with(&format!("{machine}: ")),
            "{missing}"
        );
        std::fs::write(dir.join("m.machine"), "no machine\n").unwrap();
        let unread = open(&file).unwrap_err();
        assert!(
            matches!(&unread, NotOpened::Machine(NoMachine::Reads(..))),
            "{unread}"
        );
        assert!(
            unread.to_string().starts_with(&format!("{machine}: ")),
            "{unread}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
