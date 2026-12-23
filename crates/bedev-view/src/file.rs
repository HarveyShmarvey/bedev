//! Opening a project from the window, making a new one, and importing one
//! from a STEP file; and the machines' files beside a project, listed or
//! one copied there. Each asks the person for a file with the system's own
//! dialog and does its work on a thread of its own, so the window draws
//! while a dialog is open and while the sidecar runs.

use std::collections::VecDeque;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use bedev_import::{Allowance, ImportError, Setup, Sidecar};
use bedev_project::NEW;
use bedev_session::{NoFileName, PROGRAM};
use iced::window::raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WindowHandle,
};

use crate::caught::Panicked;
use crate::jobs::{Job, Order, To};
use crate::library::Unshelved;
use crate::watch::Source;
use crate::{Message, ViewError, Window};

/// What the window asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum Want {
    /// Open a project the person picks.
    Open,
    /// Make a new project where the person says, and open it.
    New,
    /// Have the person pick a STEP file to import.
    Model,
    /// Import a STEP file into a project written where the person says,
    /// and open it.
    Import {
        step: PathBuf,
        /// How the model sits.
        setup: Setup,
        /// How far the blank stands past the model.
        allowance: Allowance,
    },
    /// Open the project in this file.
    Recent(PathBuf),
    /// Take in this file, which was dropped on the window: a project is
    /// opened, and a STEP file is one picked to be imported.
    Dropped(PathBuf),
    /// Write the program of each setup to a file beside where the person
    /// says.
    Program {
        /// The project's file, which the programs are first offered a
        /// place beside.
        project: PathBuf,
        /// Each setup's name and its program, in their order.
        programs: Vec<(String, String)>,
    },
    /// Write the sheet of each setup's program to a file beside where
    /// the person says.
    Sheets {
        /// The project's file, which the sheets are first offered a
        /// place beside.
        project: PathBuf,
        /// Each setup's name and its sheet, in their order.
        sheets: Vec<(String, String)>,
    },
    /// List the machines' files in this folder, the project's.
    Machines(PathBuf),
    /// Have the person pick a machine's file, and copy it into this
    /// folder, the project's, unless it is there already.
    Machine(PathBuf),
}

/// Why what was asked for was not done.
#[derive(Debug)]
pub enum FileError {
    /// The project could not be opened.
    Open(ViewError),
    /// The project's or the program's file could not be written.
    Write(PathBuf, std::io::Error),
    /// The STEP file could not be imported.
    Import(PathBuf, ImportError),
    /// A folder or a file could not be read.
    Read(PathBuf, std::io::Error),
    /// A machine's file was not copied beside the project: another file of
    /// this name is there.
    Taken(String),
    /// A setup's program was not written: the setup's name does not name
    /// a file.
    Unnamed(String),
    /// The setups' programs or sheets were not written: the names of
    /// these two setups differ only in their capitals, and where a
    /// file's name is found whatever its capitals they name one file.
    Capitals(String, String),
    /// A file dropped on the window is neither a project nor a STEP file.
    Dropped(PathBuf),
    /// The library's file was not written.
    Library(Unshelved),
    /// What was doing it panicked.
    Panicked(crate::caught::Panicked),
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FileError::Open(e) => write!(f, "{e}"),
            FileError::Write(path, e) => write!(f, "{}: {e}", path.display()),
            FileError::Import(path, e) => write!(f, "{}: {e}", path.display()),
            FileError::Read(path, e) => write!(f, "{}: {e}", path.display()),
            FileError::Taken(name) => write!(
                f,
                "another {name} is beside the project already, and it is not written over"
            ),
            FileError::Unnamed(setup) => write!(
                f,
                "setup `{setup}` is not written with letters, digits, `_` and `-` alone, so it does not name a file"
            ),
            FileError::Capitals(other, setup) => write!(
                f,
                "setups `{other}` and `{setup}` differ only in their capitals, so their programs name one file"
            ),
            FileError::Dropped(path) => write!(
                f,
                "{}: neither a project (.part) nor a STEP file (.step, .stp)",
                path.display()
            ),
            FileError::Library(e) => write!(f, "{e}"),
            FileError::Panicked(e) => write!(f, "{e}"),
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

/// The last of what a sheet's file ends in.
const SHEET_ENDING: &str = "txt";

/// What the name of a machine's file ends in.
const MACHINE: &str = "machine";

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

    /// Where to write a file of a kind that goes by `name` and ends in
    /// `ending`, first offered as `offered` in `folder`. Nothing when the
    /// person says nowhere.
    fn place(
        &mut self,
        name: &str,
        ending: &str,
        folder: Option<&Path>,
        offered: &str,
    ) -> Option<PathBuf>;

    /// A folder to write files in, asked for under `title`, which says
    /// what will be written there, and first offered `folder`. Nothing
    /// when the person picks none.
    fn folder(&mut self, title: &str, folder: Option<&Path>) -> Option<PathBuf>;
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

/// The window a dialog stands over, as the system names it. A window
/// gives its name only on the thread that draws it, so it is asked for
/// there and carried to the thread that shows the dialog.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Over {
    window: RawWindowHandle,
    display: RawDisplayHandle,
}

// SAFETY: the two are the system's names for a window and its display,
// plain numbers and addresses that are not read through here. They are
// only handed to the system, as the window a dialog is to stand over,
// which it takes from any thread.
unsafe impl Send for Over {}

impl Over {
    /// The names of `shown`, asked on the thread that draws it. Nothing
    /// when it gives none.
    pub fn of(shown: &(impl HasWindowHandle + HasDisplayHandle)) -> Option<Over> {
        Some(Over {
            window: shown.window_handle().ok()?.as_raw(),
            display: shown.display_handle().ok()?.as_raw(),
        })
    }
}

impl HasWindowHandle for Over {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: the name was the window's own when it was taken, and a
        // dialog that outlives the window is closed with it by the system.
        Ok(unsafe { WindowHandle::borrow_raw(self.window) })
    }
}

impl HasDisplayHandle for Over {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        // SAFETY: as for the window's name.
        Ok(unsafe { DisplayHandle::borrow_raw(self.display) })
    }
}

/// The system's own dialogs, over the window when it is given, or the
/// environment's answers in their place.
pub struct Dialogs {
    pub over: Option<Over>,
    /// Default folder dialogs open in when no more specific folder applies
    /// (typically the active project's folder).
    pub folder: Option<PathBuf>,
}

impl Dialogs {
    fn dialog(&self) -> rfd::FileDialog {
        let dialog = rfd::FileDialog::new();
        match &self.over {
            Some(window) => dialog.set_parent(window),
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
        let mut dialog = self.dialog().add_filter(name, endings);
        if let Some(folder) = self.folder.as_deref().filter(|f| f.is_dir()) {
            dialog = dialog.set_directory(folder);
        }
        dialog.pick_file()
    }

    fn place(
        &mut self,
        name: &str,
        ending: &str,
        folder: Option<&Path>,
        offered: &str,
    ) -> Option<PathBuf> {
        if let Some(answer) = answered() {
            return answer;
        }
        let mut dialog = self
            .dialog()
            .add_filter(name, &[ending])
            .set_file_name(offered);
        if let Some(folder) = folder.or(self.folder.as_deref()).filter(|f| f.is_dir()) {
            dialog = dialog.set_directory(folder);
        }
        dialog.save_file()
    }

    fn folder(&mut self, title: &str, folder: Option<&Path>) -> Option<PathBuf> {
        if let Some(answer) = answered() {
            return answer;
        }
        let mut dialog = self.dialog().set_title(title);
        if let Some(folder) = folder.or(self.folder.as_deref()).filter(|f| f.is_dir()) {
            dialog = dialog.set_directory(folder);
        }
        dialog.pick_folder()
    }
}

/// The whole path of a file, from the folder the window was started in
/// when it is written from there.
pub fn whole(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

fn open(path: &Path, unsaid: Vec<String>) -> Result<Option<Came>, FileError> {
    let source = Source::open(&whole(path)).map_err(FileError::Open)?;
    Ok(Some(Came::Opened(Box::new(Opened { source, unsaid }))))
}

fn write(path: &Path, text: &str) -> Result<(), FileError> {
    std::fs::write(path, text).map_err(|e| FileError::Write(path.to_path_buf(), e))
}

/// Does what the window asked for of a file. It asks for one thing at a
/// time, and waits until something comes of it.
pub(crate) struct Files {
    pub want: Want,
    pub dialogs: Dialogs,
}

/// What is told of what the window asked for of a file.
pub(crate) enum Told {
    /// This is being done, and takes long enough to say so.
    Doing(String),
    /// This came of it, or nothing did.
    Came(Result<Option<Came>, FileError>),
}

impl Job for Files {
    const NAME: &'static str = "filing";
    const ORDER: Order = Order::AtOnce;
    type Made = Told;

    fn work(mut self, to: &mut To<'_, Self>) {
        let sidecar = to.sidecar().to_path_buf();
        let mut doing = |doing| {
            to.give(Told::Doing(doing));
        };
        let came = carry_out(self.want, &mut self.dialogs, &sidecar, &mut doing);
        to.give(Told::Came(came));
    }

    fn take(window: &mut Window, made: Result<Told, Panicked>) {
        match made.unwrap_or_else(|e| Told::Came(Err(FileError::Panicked(e)))) {
            Told::Doing(doing) => window.filing = Some(doing),
            Told::Came(came) => window.filed(came),
        }
    }
}

impl Window {
    /// Takes in what came of what was asked for of a file. This alone lets
    /// the next thing be asked for, so there is never more than one being
    /// done.
    pub(crate) fn filed(&mut self, came: Result<Option<Came>, FileError>) {
        self.filing = None;
        self.update(match came {
            // It is shown once it is watched.
            Ok(Some(Came::Opened(opened))) => {
                self.opening = Some(opened);
                return;
            }
            Ok(Some(Came::Picked(step))) => Message::Picked(step),
            Ok(Some(Came::Wrote(files))) => Message::Wrote(files),
            Ok(Some(Came::Machines(files))) => Message::Machines(files),
            Ok(Some(Came::Machine(name))) => Message::Copied(name),
            Ok(None) => return,
            Err(why) => Message::Unopened(Arc::new(why)),
        });
    }
}

/// What came of what the window asked for.
#[derive(Debug)]
pub enum Came {
    /// This STEP file was picked to be imported.
    Picked(PathBuf),
    /// A project was opened.
    Opened(Box<Opened>),
    /// The setups' programs, or their sheets, were written to these
    /// files, in the setups' order.
    Wrote(Vec<PathBuf>),
    /// The machines' files in the folder asked of, by their names.
    Machines(Vec<String>),
    /// A machine's file stands beside the project under this name.
    Machine(String),
}

/// The names of the machines' files in a folder, in order.
fn machines(folder: &Path) -> Result<Vec<String>, FileError> {
    let unread = |e| FileError::Read(folder.to_path_buf(), e);
    let mut names = Vec::new();
    for found in std::fs::read_dir(folder).map_err(unread)? {
        let path = found.map_err(unread)?.path();
        let machine = path.extension().is_some_and(|ending| ending == MACHINE);
        if machine && path.is_file() {
            if let Some(name) = path.file_name() {
                names.push(name.to_string_lossy().into_owned());
            }
        }
    }
    names.sort();
    Ok(names)
}

/// The name of the file a setup's program is written to: the name of
/// the project's file less its ending, then the setup's name, then the
/// program's ending, as `cargo bedev emit --out` names them.
fn program_name(project: &Path, setup: &str) -> Result<String, FileError> {
    bedev_session::program_name(project, setup)
        .map_err(|NoFileName(setup)| FileError::Unnamed(setup))
}

/// The name of the file a setup's sheet is written to: its program's
/// file's name with `.sheet.txt` in the place of the program's ending,
/// as `cargo bedev emit --sheet --out` names it.
fn sheet_name(project: &Path, setup: &str) -> Result<String, FileError> {
    Ok(bedev_session::sheet_name(&program_name(project, setup)?))
}

/// Refuses setups two of whose names differ only in their capitals, as
/// `cargo bedev emit --out` does: their programs, and their sheets,
/// would be written to one file.
fn apart<'a>(setups: impl Iterator<Item = &'a String> + Clone) -> Result<(), FileError> {
    for (i, setup) in setups.clone().enumerate() {
        let mut before = setups.clone().take(i);
        if let Some(other) = before.find(|other| other.eq_ignore_ascii_case(setup)) {
            return Err(FileError::Capitals(other.clone(), setup.clone()));
        }
    }
    Ok(())
}

/// What a folder is asked for under, to write several setups' programs
/// in: it names every file that will be written there.
pub(crate) fn programs_asked(names: &[String]) -> String {
    format!("write {} in\u{2026}", crate::report::listed(names))
}

/// Asks where the setups' programs of a project are to be written, and
/// writes them there. What is asked names what will be written. One
/// setup's program is first offered under its own name beside the
/// project, and is written to the file that is given, whatever it is
/// called. Several are written under their own names in a folder that is
/// asked for by those names, the project's being offered first. Nothing
/// is asked or written unless every setup's name names a file, and a
/// file of its own.
fn place_programs(
    ask: &mut dyn Ask,
    project: &Path,
    programs: &[(String, String)],
) -> Result<Option<Vec<PathBuf>>, FileError> {
    apart(programs.iter().map(|(setup, _)| setup))?;
    let names = programs
        .iter()
        .map(|(setup, _)| program_name(project, setup))
        .collect::<Result<Vec<_>, _>>()?;
    let files = match &names[..] {
        [one] => match ask.place("program", PROGRAM, project.parent(), one) {
            Some(place) => vec![place],
            None => return Ok(None),
        },
        names => match ask.folder(&programs_asked(names), project.parent()) {
            Some(folder) => names.iter().map(|name| folder.join(name)).collect(),
            None => return Ok(None),
        },
    };
    for (file, (_, text)) in files.iter().zip(programs) {
        write(file, text)?;
    }
    Ok(Some(files))
}

/// Asks where the setups' sheets of a project are to be written, and
/// writes them there, as [`place_programs`] does the programs: one under
/// its own name beside the project, to the file that is given, and
/// several under their own names in a folder that is asked for by them.
fn place_sheets(
    ask: &mut dyn Ask,
    project: &Path,
    sheets: &[(String, String)],
) -> Result<Option<Vec<PathBuf>>, FileError> {
    apart(sheets.iter().map(|(setup, _)| setup))?;
    let names = sheets
        .iter()
        .map(|(setup, _)| sheet_name(project, setup))
        .collect::<Result<Vec<_>, _>>()?;
    let files = match &names[..] {
        [one] => match ask.place("sheet", SHEET_ENDING, project.parent(), one) {
            Some(place) => vec![place],
            None => return Ok(None),
        },
        names => match ask.folder(&programs_asked(names), project.parent()) {
            Some(folder) => names.iter().map(|name| folder.join(name)).collect(),
            None => return Ok(None),
        },
    };
    for (file, (_, text)) in files.iter().zip(sheets) {
        write(file, text)?;
    }
    Ok(Some(files))
}

/// Copies a file into a folder under its own name. One that is there
/// already with the same bytes is left as it is, and one with others is
/// not written over.
fn beside(file: &Path, folder: &Path) -> Result<String, FileError> {
    let name = file.file_name().unwrap_or(file.as_os_str());
    let name = name.to_string_lossy().into_owned();
    let there = folder.join(&name);
    let read = |path: &Path| std::fs::read(path).map_err(|e| FileError::Read(path.into(), e));
    match std::fs::read(&there) {
        Ok(held) if held == read(file)? => Ok(name),
        Ok(_) => Err(FileError::Taken(name)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let copied = std::fs::copy(file, &there);
            copied.map_err(|e| FileError::Write(there, e))?;
            Ok(name)
        }
        Err(e) => Err(FileError::Read(there, e)),
    }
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
) -> Result<Option<Came>, FileError> {
    let named = |path: &Path| {
        let name = path.file_name().unwrap_or(path.as_os_str());
        name.to_string_lossy().into_owned()
    };
    match want {
        Want::Recent(path) => {
            doing(format!("opening {}\u{2026}", named(&path)));
            open(&path, Vec::new())
        }
        Want::Dropped(path) => {
            let ending = path.extension().map(|ending| ending.to_string_lossy());
            match ending.map(|ending| ending.to_ascii_lowercase()).as_deref() {
                Some("part") => {
                    doing(format!("opening {}\u{2026}", named(&path)));
                    open(&path, Vec::new())
                }
                Some("step" | "stp") => match Sidecar::at(sidecar) {
                    Ok(_) => Ok(Some(Came::Picked(path))),
                    Err(e) => Err(FileError::Import(path, e)),
                },
                _ => Err(FileError::Dropped(path)),
            }
        }
        Want::Open => {
            let Some(path) = ask.pick("project", &["part"]) else {
                return Ok(None);
            };
            doing(format!("opening {}\u{2026}", named(&path)));
            open(&path, Vec::new())
        }
        Want::New => {
            let Some(path) = ask.place("project", "part", None, NEW_NAME) else {
                return Ok(None);
            };
            write(&path, NEW)?;
            open(&path, Vec::new())
        }
        Want::Program { project, programs } => {
            Ok(place_programs(ask, &project, &programs)?.map(Came::Wrote))
        }
        Want::Sheets { project, sheets } => {
            Ok(place_sheets(ask, &project, &sheets)?.map(Came::Wrote))
        }
        Want::Machines(folder) => Ok(Some(Came::Machines(machines(&folder)?))),
        Want::Machine(folder) => {
            let Some(file) = ask.pick("machine", &[MACHINE]) else {
                return Ok(None);
            };
            Ok(Some(Came::Machine(beside(&file, &folder)?)))
        }
        Want::Model => {
            let Some(step) = ask.pick("STEP", &["step", "stp"]) else {
                return Ok(None);
            };
            // That the sidecar is not installed is said before the person
            // is asked for anything more.
            match Sidecar::at(sidecar) {
                Ok(_) => Ok(Some(Came::Picked(step))),
                Err(e) => Err(FileError::Import(step, e)),
            }
        }
        Want::Import {
            step,
            setup,
            allowance,
        } => {
            let failed = |e| FileError::Import(step.clone(), e);
            let sidecar = Sidecar::at(sidecar).map_err(failed)?;
            doing(format!("importing {}\u{2026}", named(&step)));
            let proposals = sidecar.propose(&step, &setup, &allowance).map_err(failed)?;
            // Where to write it is asked only once it is imported, so an
            // import refused and tried again asks it once. The project is
            // first offered a place beside the STEP file, and nothing is
            // said to be being done while it is asked.
            doing(String::new());
            let offered = step.with_extension("part");
            let Some(path) = ask.place("project", "part", step.parent(), &named(&offered)) else {
                return Ok(None);
            };
            write(&path, &proposals.text())?;
            let unsaid = proposals.unsaid.iter().map(ToString::to_string);
            open(&path, unsaid.collect())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window that names itself only on the thread it was made on, as
    /// the system's do.
    struct Homebody(std::thread::ThreadId);

    impl HasWindowHandle for Homebody {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            use iced::window::raw_window_handle::WebWindowHandle;
            if std::thread::current().id() != self.0 {
                return Err(HandleError::Unavailable);
            }
            let raw = RawWindowHandle::Web(WebWindowHandle::new(7));
            // SAFETY: the name is of no window and is never used as one.
            Ok(unsafe { WindowHandle::borrow_raw(raw) })
        }
    }

    impl HasDisplayHandle for Homebody {
        fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
            Ok(DisplayHandle::web())
        }
    }

    #[test]
    fn a_dialog_on_another_thread_still_has_the_window_to_stand_over() {
        let window = std::sync::Arc::new(Homebody(std::thread::current().id()));
        let here = window.window_handle().unwrap().as_raw();
        let over = Over::of(&*window).expect("the window names itself here");
        let there = std::thread::spawn(move || {
            // Asked there, the window itself gives nothing.
            assert!(window.window_handle().is_err());
            assert!(Over::of(&*window).is_none());
            over.window_handle()
                .is_ok_and(|handle| handle.as_raw() == over.window)
        });
        assert!(there.join().unwrap());
        assert_eq!(over.window, here);
    }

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

        fn place(
            &mut self,
            _: &str,
            _: &str,
            folder: Option<&Path>,
            offered: &str,
        ) -> Option<PathBuf> {
            let folder = folder.map(|folder| folder.display().to_string());
            self.asked
                .push(format!("place {offered} in {}", folder.unwrap_or_default()));
            self.files.pop_front()
        }

        fn folder(&mut self, title: &str, folder: Option<&Path>) -> Option<PathBuf> {
            let folder = folder.map(|folder| folder.display().to_string());
            self.asked.push(format!(
                "folder {title} from {}",
                folder.unwrap_or_default()
            ));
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
        match carry_out(want, told, &nowhere, &mut |doing| said.push(doing))? {
            Some(Came::Opened(opened)) => Ok(Some(*opened)),
            Some(came) => panic!("{came:?}"),
            None => Ok(None),
        }
    }

    #[test]
    fn a_file_dropped_is_opened_or_picked_to_be_imported_by_what_its_name_ends_in() {
        let dir = scratch("dropped");
        let path = dir.join("Dropped.PART");
        let (mut told, mut said) = (Told::of(&[]), Vec::new());
        // A project is opened, and the person is asked for nothing: one
        // that is not there is said not to be.
        let why = done(Want::Dropped(path.clone()), &mut told, &mut said).unwrap_err();
        assert!(matches!(&why, FileError::Open(ViewError::File(at, _)) if *at == path));
        assert_eq!(said, ["opening Dropped.PART\u{2026}"]);
        // A STEP file is one picked to be imported: without the sidecar
        // that is said, as when one is picked.
        for name in ["model.step", "model.STP"] {
            let step = dir.join(name);
            let why = done(Want::Dropped(step.clone()), &mut told, &mut said);
            assert!(matches!(why, Err(FileError::Import(at, _)) if at == step));
        }
        // Anything else is refused, in words that say what may be dropped.
        let other = dir.join("notes.txt");
        let why = done(Want::Dropped(other.clone()), &mut told, &mut said).unwrap_err();
        assert!(matches!(&why, FileError::Dropped(at) if *at == other));
        assert!(why
            .to_string()
            .ends_with("neither a project (.part) nor a STEP file (.step, .stp)"));
    }

    #[test]
    fn what_is_asked_names_the_files_the_programs_are_written_to() {
        let dir = scratch("program");
        let out = dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let programs = vec![
            ("Top".to_string(), "G21\nM30\n".to_string()),
            ("Side".to_string(), "G20\nM30\n".to_string()),
        ];
        // Several setups' programs go in a folder, which is asked for by
        // the names of the files, and those are the files written.
        let want = Want::Program {
            project: dir.join("plate.part"),
            programs: programs.clone(),
        };
        let mut told = Told::of(&[&out]);
        let came = carry_out(want.clone(), &mut told, &dir, &mut |_| {}).unwrap();
        let files = [out.join("plate.Top.nc"), out.join("plate.Side.nc")];
        assert!(matches!(came, Some(Came::Wrote(at)) if at == files));
        for (file, (_, text)) in files.iter().zip(&programs) {
            assert_eq!(&std::fs::read_to_string(file).unwrap(), text);
        }
        let asked = "folder write plate.Top.nc and plate.Side.nc in\u{2026} from ";
        assert_eq!(told.asked, [format!("{asked}{}", dir.display())]);
        let came = carry_out(want, &mut Told::of(&[]), &dir, &mut |_| {}).unwrap();
        assert!(came.is_none());

        // One setup's program is offered under the name it is written
        // under, and is written to the file that is given and no other.
        let one = Want::Program {
            project: dir.join("plate.part"),
            programs: programs[..1].to_vec(),
        };
        let place = dir.join("made.nc");
        let mut told = Told::of(&[&place]);
        let came = carry_out(one, &mut told, &dir, &mut |_| {}).unwrap();
        assert!(matches!(came, Some(Came::Wrote(at)) if at == [place.clone()]));
        assert_eq!(std::fs::read_to_string(&place).unwrap(), programs[0].1);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        let beside = format!("place plate.Top.nc in {}", dir.display());
        assert_eq!(told.asked, [beside]);

        // A setup whose name names no file has nothing asked or written,
        // nor has any other.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let want = Want::Program {
            project: dir.join("plate.part"),
            programs: vec![
                ("Top".to_string(), "M30\n".to_string()),
                ("..".to_string(), "M30\n".to_string()),
            ],
        };
        let mut told = Told::of(&[&dir]);
        let why = carry_out(want, &mut told, &dir, &mut |_| {});
        assert!(matches!(&why, Err(FileError::Unnamed(setup)) if setup == ".."));
        assert!(told.asked.is_empty());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);

        // Two setups whose names differ only in their capitals would be
        // written to one file where a name is found whatever its
        // capitals: nothing is asked or written, for programs or sheets,
        // and why is said as `cargo bedev emit --out` begins it.
        let alike = vec![
            ("Top".to_string(), "G21\nM30\n".to_string()),
            ("Side".to_string(), "G20\nM30\n".to_string()),
            ("top".to_string(), "G20\nM30\n".to_string()),
        ];
        let wants = [
            Want::Program {
                project: dir.join("plate.part"),
                programs: alike.clone(),
            },
            Want::Sheets {
                project: dir.join("plate.part"),
                sheets: alike,
            },
        ];
        for want in wants {
            let mut told = Told::of(&[&dir]);
            let why = carry_out(want, &mut told, &dir, &mut |_| {}).unwrap_err();
            assert_eq!(
                why.to_string(),
                "setups `Top` and `top` differ only in their capitals, so their programs name one file"
            );
            assert!(told.asked.is_empty());
            assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_sheets_are_written_beside_their_programs_as_emit_names_them() {
        let dir = scratch("sheet");
        let out = dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let sheets = vec![
            ("Top".to_string(), "SETUP SHEET\n\nTop\n".to_string()),
            ("Side".to_string(), "SETUP SHEET\n\nSide\n".to_string()),
        ];
        // Several setups' sheets go in a folder, asked for by the names
        // of the files: each its program's name, ending in `.sheet.txt`.
        let want = Want::Sheets {
            project: dir.join("plate.part"),
            sheets: sheets.clone(),
        };
        let mut told = Told::of(&[&out]);
        let came = carry_out(want, &mut told, &dir, &mut |_| {}).unwrap();
        let files = [
            out.join("plate.Top.sheet.txt"),
            out.join("plate.Side.sheet.txt"),
        ];
        assert!(matches!(came, Some(Came::Wrote(at)) if at == files));
        for (file, (_, text)) in files.iter().zip(&sheets) {
            assert_eq!(&std::fs::read_to_string(file).unwrap(), text);
        }
        let asked = "folder write plate.Top.sheet.txt and plate.Side.sheet.txt in\u{2026} from ";
        assert_eq!(told.asked, [format!("{asked}{}", dir.display())]);

        // One setup's sheet is offered under that name beside the
        // project, and nothing is written when no place is given.
        let one = Want::Sheets {
            project: dir.join("plate.part"),
            sheets: sheets[..1].to_vec(),
        };
        let mut told = Told::of(&[]);
        let came = carry_out(one, &mut told, &dir, &mut |_| {}).unwrap();
        assert!(came.is_none());
        let beside = format!("place plate.Top.sheet.txt in {}", dir.display());
        assert_eq!(told.asked, [beside]);
        let _ = std::fs::remove_dir_all(&dir);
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
    fn the_machines_files_beside_a_project_are_listed_and_one_picked_is_copied_there() {
        let dir = scratch("machines");
        let (project, away) = (dir.join("plate"), dir.join("away"));
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(away.join("deep.machine")).unwrap();
        std::fs::write(project.join("plate.part"), NEW).unwrap();
        std::fs::write(project.join("mill.machine"), "mill\n").unwrap();
        std::fs::write(away.join("lathe.machine"), "lathe\n").unwrap();
        std::fs::write(away.join("mill.machine"), "another mill\n").unwrap();
        let listed = |folder: &Path| {
            let want = Want::Machines(folder.to_path_buf());
            match carry_out(want, &mut Told::of(&[]), &dir, &mut |_| {}) {
                Ok(Some(Came::Machines(files))) => files,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(listed(&project), ["mill.machine"]);
        // A folder that ends as a machine's file does is not one.
        assert_eq!(listed(&away), ["lathe.machine", "mill.machine"]);

        let picked = |file: &Path| {
            let want = Want::Machine(project.clone());
            let mut told = Told::of(&[file]);
            let came = carry_out(want, &mut told, &dir, &mut |_| {});
            assert_eq!(told.asked, ["pick machine"]);
            came
        };
        let came = picked(&away.join("lathe.machine")).unwrap();
        assert!(matches!(came, Some(Came::Machine(name)) if name == "lathe.machine"));
        let copied = std::fs::read_to_string(project.join("lathe.machine")).unwrap();
        assert_eq!(copied, "lathe\n");
        // The same file again, or one that is beside the project already,
        // is the machine as it is.
        for file in [away.join("lathe.machine"), project.join("mill.machine")] {
            let came = picked(&file).unwrap();
            assert!(matches!(came, Some(Came::Machine(_))), "{came:?}");
        }
        // Another of the same name is not written over.
        let why = picked(&away.join("mill.machine")).unwrap_err();
        assert!(matches!(&why, FileError::Taken(name) if name == "mill.machine"));
        assert_eq!(
            why.to_string(),
            "another mill.machine is beside the project already, and it is not written over"
        );
        let kept = std::fs::read_to_string(project.join("mill.machine")).unwrap();
        assert_eq!(kept, "mill\n");
        assert_eq!(listed(&project), ["lathe.machine", "mill.machine"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_comes_of_a_dialog_closed_without_a_file() {
        let folder = std::env::temp_dir();
        for want in [Want::Open, Want::New, Want::Model, Want::Machine(folder)] {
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
        let why = done(Want::Model, &mut told, &mut Vec::new()).err().unwrap();
        assert!(matches!(
            why,
            FileError::Import(_, ImportError::NotInstalled { .. })
        ));
        assert!(why.to_string().contains("the sidecar is not installed"));
        assert_eq!(told.asked, ["pick STEP"]);
        assert!(!dir.join("plate.part").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What `import` is given for a fixture: how the model sits and its
    /// blank.
    fn fixture(name: &str, setup: Setup, allowance: &str) -> Want {
        let sidecar = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sidecar");
        Want::Import {
            step: sidecar.join("fixtures").join(name),
            setup,
            allowance: Allowance::parse(allowance).unwrap(),
        }
    }

    #[test]
    #[ignore = "slow"]
    fn where_an_import_is_written_is_asked_once_it_is_imported_so_one_refused_asks_it_once() {
        let dir = scratch("asked");
        let sidecar = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sidecar");
        let path = dir.join("pair.part");
        let pair = |solid| Setup {
            solid,
            up: bedev_import::Up::ZMinus,
            ..Setup::default()
        };
        // Which of two solids is the part is not guessed, and where to
        // write it is not asked.
        let mut told = Told::of(&[&path]);
        let refused = fixture("assembly_pair.step", pair(None), "2");
        let why = carry_out(refused, &mut told, &sidecar, &mut |_| {}).unwrap_err();
        assert!(
            matches!(
                why,
                FileError::Import(
                    _,
                    ImportError::Solid {
                        asked: None,
                        solids: 2,
                        ..
                    }
                )
            ),
            "{why}"
        );
        assert!(told.asked.is_empty());
        assert!(!path.exists());

        // Tried again it is asked once, and once imported.
        let mut said = Vec::new();
        let chosen = fixture("assembly_pair.step", pair(Some(2)), "2,bottom=5");
        let came = carry_out(chosen, &mut told, &sidecar, &mut |doing| said.push(doing));
        assert!(matches!(came, Ok(Some(Came::Opened(_)))));
        let beside = sidecar.join("fixtures");
        let asked = format!("place assembly_pair.part in {}", beside.display());
        assert_eq!(told.asked, [asked]);
        // Nothing is said to be being done while it is asked.
        assert_eq!(said, ["importing assembly_pair.step\u{2026}", ""]);
        let proposed = Sidecar::at(&sidecar)
            .unwrap()
            .propose(
                &sidecar.join("fixtures/assembly_pair.step"),
                &pair(Some(2)),
                &Allowance::parse("2,bottom=5").unwrap(),
            )
            .unwrap();
        assert_eq!(proposed.allowance.past(bedev_import::Up::ZMinus), 5.0);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), proposed.text());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
