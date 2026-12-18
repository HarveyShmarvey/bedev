//! Opening a project from the window, making a new one, and importing one
//! from a STEP file. Each asks the person for a file with the system's own
//! dialog and does its work on a thread of its own, so the window draws
//! while a dialog is open and while the sidecar runs.

use std::collections::VecDeque;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use bedev_import::{ImportError, Setup, Sidecar};
use iced_winit::winit::window::Window as Shown;

use crate::watch::Source;
use crate::ViewError;

/// What the window asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Want {
    /// Open a project the person picks.
    Open,
    /// Make a new project where the person says, and open it.
    New,
    /// Import a STEP file the person picks into a project written where
    /// they say, and open it.
    Import,
    /// Open the project in this file.
    Recent(PathBuf),
}

/// Why what was asked for was not done.
#[derive(Debug)]
pub enum FileError {
    /// The project could not be opened.
    Open(ViewError),
    /// The project's file could not be written.
    Write(PathBuf, std::io::Error),
    /// The STEP file could not be imported.
    Import(PathBuf, ImportError),
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FileError::Open(e) => write!(f, "{e}"),
            FileError::Write(path, e) => write!(f, "{}: {e}", path.display()),
            FileError::Import(path, e) => write!(f, "{}: {e}", path.display()),
        }
    }
}

impl std::error::Error for FileError {}

impl fmt::Debug for Opened {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut opened = f.debug_struct("Opened");
        opened.field("path", &self.source.path());
        opened.field("unsaid", &self.unsaid).finish()
    }
}

/// A project that was opened, to be shown and watched.
pub struct Opened {
    pub source: Source,
    /// What an import could not say of the model, a line for each thing.
    pub unsaid: Vec<String>,
}

/// The text of a new project: its units and a block of stock, which is
/// the least a project's text can hold and be shown.
pub const NEW: &str = "units mm\nstock Box(w=100, l=100, h=20, x=0, y=0, z=0)\n";

/// The name a new project's file is first offered under.
const NEW_NAME: &str = "new.part";

/// The variable of the environment that answers the dialogs: the files
/// they are to give, in the order they are asked for, with `;` between
/// them. While it is set no dialog is shown, and one asked for after the
/// last file gives nothing, as a dialog closed without a file does.
pub const ANSWERS: &str = "BEDEV_DIALOG";

/// What asks the person for files.
pub trait Ask {
    /// A file that is there, of a kind that goes by `name` and ends in one
    /// of `endings`. Nothing when the person picks none.
    fn pick(&mut self, name: &str, endings: &[&str]) -> Option<PathBuf>;

    /// Where to write a project, first offered as `offered` in `folder`.
    /// Nothing when the person says nowhere.
    fn place(&mut self, folder: Option<&Path>, offered: &str) -> Option<PathBuf>;
}

/// The answers the environment gives in the dialogs' place, when it gives
/// any.
fn answers() -> Option<&'static Mutex<VecDeque<PathBuf>>> {
    static ANSWERED: OnceLock<Option<Mutex<VecDeque<PathBuf>>>> = OnceLock::new();
    ANSWERED
        .get_or_init(|| {
            let said = std::env::var_os(ANSWERS)?;
            let files = std::env::split_paths(&said).filter(|file| !file.as_os_str().is_empty());
            Some(Mutex::new(files.collect()))
        })
        .as_ref()
}

/// The system's own dialogs, over the window when it is given, or the
/// environment's answers in their place.
pub struct Dialogs {
    pub over: Option<Arc<Shown>>,
}

impl Dialogs {
    fn dialog(&self) -> rfd::FileDialog {
        let dialog = rfd::FileDialog::new();
        match &self.over {
            Some(window) => dialog.set_parent(&**window),
            None => dialog,
        }
    }
}

/// The next of the environment's answers, when the environment answers.
fn answered() -> Option<Option<PathBuf>> {
    let answers = answers()?;
    Some(answers.lock().ok().and_then(|mut left| left.pop_front()))
}

impl Ask for Dialogs {
    fn pick(&mut self, name: &str, endings: &[&str]) -> Option<PathBuf> {
        if let Some(answer) = answered() {
            return answer;
        }
        self.dialog().add_filter(name, endings).pick_file()
    }

    fn place(&mut self, folder: Option<&Path>, offered: &str) -> Option<PathBuf> {
        if let Some(answer) = answered() {
            return answer;
        }
        let mut dialog = self
            .dialog()
            .add_filter("project", &["part"])
            .set_file_name(offered);
        if let Some(folder) = folder {
            dialog = dialog.set_directory(folder);
        }
        dialog.save_file()
    }
}

/// The whole path of a file, from the folder the window was started in
/// when it is written from there.
pub fn whole(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

fn open(path: &Path, unsaid: Vec<String>) -> Result<Option<Opened>, FileError> {
    let source = Source::open(&whole(path)).map_err(FileError::Open)?;
    Ok(Some(Opened { source, unsaid }))
}

fn write(path: &Path, text: &str) -> Result<(), FileError> {
    std::fs::write(path, text).map_err(|e| FileError::Write(path.to_path_buf(), e))
}

/// Runs the sidecar in `sidecar` on a STEP file and gives the text that
/// says the model's surfaces, with a line for each thing the text cannot
/// say.
fn import(sidecar: &Sidecar, step: &Path) -> Result<(String, Vec<String>), ImportError> {
    // The sidecar's files go to a folder of this run's own, removed after.
    let out = std::env::temp_dir().join(format!("bedev_import_{}", std::process::id()));
    let imported = sidecar.import_step(step, &out, &Setup::default());
    // A folder left behind is not worth failing the import for.
    let _ = std::fs::remove_dir_all(&out);
    let proposals = bedev_import::propose(&imported?.faces);
    let unsaid = proposals.unsaid.iter().map(ToString::to_string).collect();
    Ok((proposals.text(), unsaid))
}

/// Does what the window asked for. `ask` asks the person for the files,
/// `sidecar` is the folder the sidecar is installed in, and `doing` is
/// told what is being done when it may take long. Nothing comes of it
/// when the person picks no file.
pub fn carry_out(
    want: Want,
    ask: &mut dyn Ask,
    sidecar: &Path,
    doing: &mut dyn FnMut(String),
) -> Result<Option<Opened>, FileError> {
    let named = |path: &Path| {
        let name = path.file_name().unwrap_or(path.as_os_str());
        name.to_string_lossy().into_owned()
    };
    match want {
        Want::Recent(path) => {
            doing(format!("opening {}\u{2026}", named(&path)));
            open(&path, Vec::new())
        }
        Want::Open => {
            let Some(path) = ask.pick("project", &["part"]) else {
                return Ok(None);
            };
            doing(format!("opening {}\u{2026}", named(&path)));
            open(&path, Vec::new())
        }
        Want::New => {
            let Some(path) = ask.place(None, NEW_NAME) else {
                return Ok(None);
            };
            write(&path, NEW)?;
            open(&path, Vec::new())
        }
        Want::Import => {
            let Some(step) = ask.pick("STEP", &["step", "stp"]) else {
                return Ok(None);
            };
            let failed = |e| FileError::Import(step.clone(), e);
            // That the sidecar is not installed is said before the person
            // is asked for anything more.
            let sidecar = Sidecar::at(sidecar).map_err(failed)?;
            // The project is first offered a place beside the STEP file.
            let offered = step.with_extension("part");
            let Some(path) = ask.place(step.parent(), &named(&offered)) else {
                return Ok(None);
            };
            doing(format!("importing {}\u{2026}", named(&step)));
            let (text, unsaid) = import(&sidecar, &step).map_err(failed)?;
            write(&path, &text)?;
            open(&path, unsaid)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Answers each question with the next of its files, and keeps what
    /// was asked.
    struct Told {
        files: VecDeque<PathBuf>,
        asked: Vec<String>,
    }

    impl Told {
        fn of(files: &[&Path]) -> Self {
            Self {
                files: files.iter().map(|file| file.to_path_buf()).collect(),
                asked: Vec::new(),
            }
        }
    }

    impl Ask for Told {
        fn pick(&mut self, name: &str, _: &[&str]) -> Option<PathBuf> {
            self.asked.push(format!("pick {name}"));
            self.files.pop_front()
        }

        fn place(&mut self, folder: Option<&Path>, offered: &str) -> Option<PathBuf> {
            let folder = folder.map(|folder| folder.display().to_string());
            self.asked
                .push(format!("place {offered} in {}", folder.unwrap_or_default()));
            self.files.pop_front()
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bedev-file-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn done(
        want: Want,
        told: &mut Told,
        said: &mut Vec<String>,
    ) -> Result<Option<Opened>, FileError> {
        let nowhere = std::env::temp_dir().join("bedev-file-no-sidecar");
        carry_out(want, told, &nowhere, &mut |doing| said.push(doing))
    }

    #[test]
    #[ignore = "slow"]
    fn a_new_project_is_written_where_it_is_asked_for_and_opened() {
        let dir = scratch("new");
        let path = dir.join("made.part");
        let mut told = Told::of(&[&path]);
        let opened = done(Want::New, &mut told, &mut Vec::new())
            .unwrap()
            .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), NEW);
        assert_eq!(opened.source.path(), path);
        // It has its stock to show, and no run.
        assert_eq!(opened.source.part().stages.len(), 1);
        assert!(opened.unsaid.is_empty());

        // It is opened again by its place alone, with nothing asked.
        let mut told = Told::of(&[]);
        let mut said = Vec::new();
        let again = done(Want::Recent(path.clone()), &mut told, &mut said);
        assert_eq!(again.unwrap().unwrap().source.path(), path);
        assert!(told.asked.is_empty());
        assert_eq!(said, ["opening made.part\u{2026}"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_comes_of_a_dialog_closed_without_a_file() {
        for want in [Want::Open, Want::New, Want::Import] {
            let mut told = Told::of(&[]);
            let mut said = Vec::new();
            assert!(done(want, &mut told, &mut said).unwrap().is_none());
            assert_eq!(told.asked.len(), 1);
            assert!(said.is_empty());
        }
    }

    #[test]
    fn a_project_that_does_not_open_says_why() {
        let dir = scratch("unread");
        let path = dir.join("bad.part");
        std::fs::write(&path, "units furlongs\n").unwrap();
        let mut told = Told::of(&[&path]);
        let why = done(Want::Open, &mut told, &mut Vec::new()).err().unwrap();
        assert!(matches!(why, FileError::Open(ViewError::Project(..))));
        assert!(why.to_string().contains("bad.part"));

        let gone = dir.join("gone.part");
        let why = done(Want::Recent(gone), &mut Told::of(&[]), &mut Vec::new());
        assert!(matches!(why, Err(FileError::Open(ViewError::File(..)))));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_import_with_no_sidecar_installed_says_so_and_asks_for_no_place() {
        let dir = scratch("import");
        let step = dir.join("plate.step");
        std::fs::write(&step, "").unwrap();
        let mut told = Told::of(&[&step, &dir.join("plate.part")]);
        let why = done(Want::Import, &mut told, &mut Vec::new())
            .err()
            .unwrap();
        assert!(matches!(
            why,
            FileError::Import(_, ImportError::NotInstalled { .. })
        ));
        assert!(why.to_string().contains("the sidecar is not installed"));
        assert_eq!(told.asked, ["pick STEP"]);
        assert!(!dir.join("plate.part").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
