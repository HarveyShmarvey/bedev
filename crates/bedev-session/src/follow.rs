//! Following a project's file and its machine's: what each is stamped,
//! which tells when it changes, is made or goes, and the project's text
//! read again once it has, with a moment given to an editor that is in
//! the middle of saving it.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, SystemTime};

use bedev_project::Project;

use crate::files::machine_file;

/// Pause before reading again when an editor is mid-save.
pub const SETTLE: Duration = Duration::from_millis(25);

/// Attempts to read a changed file before reporting an I/O fault or empty file.
const RETRIES: usize = 3;

/// A file's modification time and byte length, looked at to detect saves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    modified: Option<SystemTime>,
    len: u64,
}

/// What a file is stamped now. Nothing for a file that is not there.
pub fn stamp(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some(Stamp {
        modified: meta.modified().ok(),
        len: meta.len(),
    })
}

/// The machine's file a project names, beside the project's file, and
/// what it is stamped: what tells when either changes.
pub type MachineStamp = (Option<PathBuf>, Option<Stamp>);

/// The machine's file `project` names beside the project's file `file`,
/// and what it is stamped now.
pub fn machine_stamp(file: &Path, project: &Project) -> MachineStamp {
    let machine = machine_file(file, project);
    let stamped = machine.as_deref().and_then(stamp);
    (machine, stamped)
}

/// A file read, with what it was stamped just before, or why it was not.
type Settled = Result<(Option<Stamp>, String), (Option<Stamp>, std::io::Error)>;

/// Reads `path`, retrying briefly when an editor is replacing or truncating
/// the file mid-save. Once `stop` is set it is read once more and no
/// longer waited for.
fn read_settled(path: &Path, stop: &AtomicBool) -> Settled {
    for attempt in 0..RETRIES {
        let before = stamp(path);
        match std::fs::read_to_string(path) {
            Ok(text) if !text.is_empty() || attempt + 1 == RETRIES => return Ok((before, text)),
            Ok(_) => {}
            Err(err)
                if matches!(
                    err.kind(),
                    ErrorKind::NotFound | ErrorKind::PermissionDenied
                ) && attempt + 1 < RETRIES => {}
            Err(err) => return Err((before, err)),
        }
        if stop.load(Ordering::Relaxed) {
            return match std::fs::read_to_string(path) {
                Ok(text) => Ok((before, text)),
                Err(err) => Err((before, err)),
            };
        }
        thread::park_timeout(SETTLE);
    }
    unreachable!()
}

/// What a look at a followed file found.
#[derive(Debug)]
pub enum Look {
    /// Nothing new: the file holds the text last seen, or still cannot be
    /// read.
    Same,
    /// The file holds this text, which is not the text last seen.
    Text(String),
    /// The file can no longer be read, and could when it was last looked
    /// at.
    Gone(std::io::Error),
}

/// A project's file that was read once, followed from one look at it to
/// the next.
#[derive(Debug)]
pub struct Followed {
    path: PathBuf,
    stamp: Option<Stamp>,
    /// The text last read from it, until that is forgotten.
    text: Option<String>,
    /// True while the file cannot be read.
    faulted: bool,
}

impl Followed {
    /// Reads the file, to be followed from the text it holds now.
    pub fn open(path: &Path) -> std::io::Result<Followed> {
        let stamp = stamp(path);
        let text = std::fs::read_to_string(path)?;
        Ok(Followed {
            path: path.to_path_buf(),
            stamp,
            text: Some(text),
            faulted: false,
        })
    }

    /// The file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The text last read from the file, unless it was forgotten.
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    /// Forgets the text last read, so that whatever the file is next
    /// saved as is new, though it is the same text.
    pub fn forget(&mut self) {
        self.text = None;
    }

    /// True while the file is stamped what it was when it was last read.
    pub fn unchanged(&self) -> bool {
        stamp(&self.path) == self.stamp
    }

    /// Looks at the file, and reads it if it is stamped anew or could not
    /// be read when it was last looked at. `stop` says the reading is no
    /// longer to be waited for.
    pub fn look(&mut self, stop: &AtomicBool) -> Look {
        if self.unchanged() && !self.faulted {
            return Look::Same;
        }
        match read_settled(&self.path, stop) {
            Ok((stamp, text)) => {
                self.stamp = stamp;
                let recovered = std::mem::take(&mut self.faulted);
                if self.text.as_deref() == Some(text.as_str()) && !recovered {
                    return Look::Same;
                }
                self.text = Some(text.clone());
                Look::Text(text)
            }
            Err((stamp, why)) => {
                self.stamp = stamp;
                if std::mem::replace(&mut self.faulted, true) {
                    return Look::Same;
                }
                self.text = None;
                Look::Gone(why)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bedev-session-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_followed_file_says_its_text_once_when_it_changes_goes_and_comes_back() {
        let dir = scratch("follow");
        let file = dir.join("p.part");
        let stop = AtomicBool::new(false);
        assert!(Followed::open(&file).is_err());
        std::fs::write(&file, "one\n").unwrap();
        let mut followed = Followed::open(&file).unwrap();
        assert_eq!(followed.path(), file);
        assert_eq!(followed.text(), Some("one\n"));
        assert!(followed.unchanged());
        assert!(matches!(followed.look(&stop), Look::Same));

        // A text of another length is stamped anew, and is said once.
        std::fs::write(&file, "one more\n").unwrap();
        assert!(!followed.unchanged());
        assert!(matches!(followed.look(&stop), Look::Text(text) if text == "one more\n"));
        assert!(followed.unchanged());
        assert!(matches!(followed.look(&stop), Look::Same));

        // A text forgotten is new when it is read again, though the same.
        followed.forget();
        assert_eq!(followed.text(), None);
        assert!(matches!(followed.look(&stop), Look::Same));
        std::fs::write(&file, "one more!\n").unwrap();
        std::fs::write(&file, "one more\n").unwrap();
        // Whether the stamp tells the two saves apart or not, nothing
        // but that text is said.
        match followed.look(&stop) {
            Look::Text(text) => assert_eq!(text, "one more\n"),
            Look::Same => assert!(followed.unchanged()),
            Look::Gone(why) => panic!("{why}"),
        }

        // A file that goes is said to be gone once, and its text is new
        // when it comes back, though it is what it was.
        std::fs::remove_file(&file).unwrap();
        assert!(matches!(followed.look(&stop), Look::Gone(_)));
        assert_eq!(followed.text(), None);
        assert!(matches!(followed.look(&stop), Look::Same));
        std::fs::write(&file, "one more\n").unwrap();
        assert!(matches!(followed.look(&stop), Look::Text(text) if text == "one more\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_machines_file_is_stamped_beside_the_project_and_tells_when_it_changes() {
        let dir = scratch("stamp");
        let file = dir.join("p.part");
        let stock = "units mm\nstock Box(w=50, l=50, h=20, x=0, y=0, z=0)\n";
        let bare = Project::read(stock).unwrap();
        assert_eq!(machine_stamp(&file, &bare), (None, None));
        let named = Project::read(&format!("{stock}machine \"m.machine\"\n")).unwrap();
        let beside = dir.join("m.machine");
        let missing = machine_stamp(&file, &named);
        assert_eq!(missing, (Some(beside.clone()), None));
        std::fs::write(&beside, "a\n").unwrap();
        let made = machine_stamp(&file, &named);
        assert!(made.1.is_some() && made != missing);
        assert_eq!(machine_stamp(&file, &named), made);
        std::fs::write(&beside, "a longer text\n").unwrap();
        assert_ne!(machine_stamp(&file, &named), made);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
