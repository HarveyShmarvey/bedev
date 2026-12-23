//! Writing files whole: a text is written beside its file, and takes the
//! file's place in one step once all of it is on the disk, so whatever
//! fails, a file holds all of what it held or all of what it was given.

use std::fmt;
use std::fs::File;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

/// Attempts to put a new file in an old one's place while something else
/// has the old one open.
const RETRIES: usize = 5;

/// Pause between two such attempts.
const PAUSE: Duration = Duration::from_millis(20);

/// Why files were not written.
#[derive(Debug)]
pub enum NotWritten {
    /// The file no longer holds the text the new one was made from.
    Changed(PathBuf),
    /// The file could not be read, written or put in its place.
    File(PathBuf, io::Error),
}

impl fmt::Display for NotWritten {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotWritten::Changed(file) => write!(
                f,
                "{}: the file was changed after it was read, so nothing is written to it",
                file.display()
            ),
            NotWritten::File(file, why) => write!(f, "{}: {why}", file.display()),
        }
    }
}

impl std::error::Error for NotWritten {}

/// A file of nobody else's in the folder a file is in.
fn beside(file: &Path) -> PathBuf {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let mut name = std::ffi::OsString::from(".");
    name.push(file.file_name().unwrap_or_default());
    name.push(format!(".{}.{count}.tmp", std::process::id()));
    file.with_file_name(name)
}

/// The file itself, where `file` is a link to one: what is put in a link's
/// place would leave the file it leads to as it was.
fn itself(file: &Path) -> PathBuf {
    let link = std::fs::symlink_metadata(file).is_ok_and(|m| m.file_type().is_symlink());
    let led = link.then(|| std::fs::canonicalize(file).ok()).flatten();
    led.unwrap_or_else(|| file.to_path_buf())
}

/// Puts one file in another's place in one step, trying again while
/// something else has the other open.
fn put(from: &Path, to: &Path) -> io::Result<()> {
    let mut attempts = 1;
    loop {
        match std::fs::rename(from, to) {
            Err(e) if e.kind() == ErrorKind::PermissionDenied && attempts < RETRIES => {
                attempts += 1;
                thread::sleep(PAUSE);
            }
            tried => return tried,
        }
    }
}

/// A file on its way to be written.
struct Placing {
    file: PathBuf,
    /// Where its text is written first.
    new: PathBuf,
    /// Where what it held is kept until every file is in its place, when it
    /// was there and another follows it.
    old: Option<PathBuf>,
}

/// Writes every text to its file, byte for byte, or none: when one cannot
/// be, those that were are given back what they held, and one that was not
/// there is taken away again. A file that may not be written is refused,
/// and one that is replaced keeps who may do what with it.
pub fn write_whole(files: &[(&Path, &str)]) -> Result<(), NotWritten> {
    write_with(files, |file, text| file.write_all(text.as_bytes()))
}

/// Gives a file new text, whole, only while it holds exactly the text the
/// new one was made from. A file that is gone is not made.
pub fn replace(file: &Path, held: &str, text: &str) -> Result<(), NotWritten> {
    let now = std::fs::read(file).map_err(|e| NotWritten::File(file.to_path_buf(), e))?;
    if now != held.as_bytes() {
        return Err(NotWritten::Changed(file.to_path_buf()));
    }
    write_whole(&[(file, text)])
}

/// As [`write_whole`], with a text put into the file made for it by `fill`.
fn write_with(
    files: &[(&Path, &str)],
    fill: impl Fn(&mut File, &str) -> io::Result<()>,
) -> Result<(), NotWritten> {
    let mut placing: Vec<Placing> = Vec::new();
    let written = files.iter().enumerate().try_for_each(|(i, (file, text))| {
        let there = itself(file);
        placing.push(Placing {
            new: beside(&there),
            file: there,
            old: None,
        });
        let last = i + 1 == files.len();
        prepare(&mut placing[i], text, last, &fill)
            .map_err(|e| NotWritten::File(file.to_path_buf(), e))
    });
    let written = written.and_then(|()| {
        place(&mut placing).map_err(|(i, e)| NotWritten::File(files[i].0.to_path_buf(), e))
    });
    // What was put in its place is no longer beside it.
    for placed in &placing {
        let _ = std::fs::remove_file(&placed.new);
        if let Some(old) = &placed.old {
            let _ = std::fs::remove_file(old);
        }
    }
    written
}

/// Writes a file's text beside it, and keeps what it holds if another file
/// is put in its place after it.
fn prepare(
    placing: &mut Placing,
    text: &str,
    last: bool,
    fill: impl Fn(&mut File, &str) -> io::Result<()>,
) -> io::Result<()> {
    let held = std::fs::metadata(&placing.file).ok();
    let held = held.filter(std::fs::Metadata::is_file);
    if held.as_ref().is_some_and(|m| m.permissions().readonly()) {
        return Err(ErrorKind::PermissionDenied.into());
    }
    let mut new = File::create(&placing.new)?;
    fill(&mut new, text)?;
    new.sync_all()?;
    drop(new);
    if let Some(held) = held {
        // A disk that keeps no permissions has none to give.
        let _ = std::fs::set_permissions(&placing.new, held.permissions());
        if !last {
            let old = placing.old.insert(beside(&placing.file));
            std::fs::copy(&placing.file, old)?;
        }
    }
    Ok(())
}

/// Puts every new file in its place, or, when one cannot be, gives those
/// before it back what they held, and says which could not be.
fn place(placing: &mut [Placing]) -> Result<(), (usize, io::Error)> {
    for i in 0..placing.len() {
        let Err(why) = put(&placing[i].new, &placing[i].file) else {
            continue;
        };
        for before in placing[..i].iter_mut().rev() {
            match &before.old {
                // What cannot be given back is left beside the file: it is
                // all there is of it.
                Some(old) if put(old, &before.file).is_err() => before.old = None,
                Some(_) => {}
                None => {
                    let _ = std::fs::remove_file(&before.file);
                }
            }
        }
        return Err((i, why));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of this test's own, under the system's.
    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bedev-whole-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Every file in a folder with what it holds, by name.
    fn held(dir: &Path) -> Vec<(String, String)> {
        let entries = std::fs::read_dir(dir).unwrap().map(Result::unwrap);
        let mut held: Vec<_> = entries
            .map(|entry| {
                let text = std::fs::read(entry.path()).unwrap_or_default();
                let name = entry.file_name().to_string_lossy().into_owned();
                (name, String::from_utf8(text).unwrap())
            })
            .collect();
        held.sort();
        held
    }

    fn holds(files: &[(&str, &str)]) -> Vec<(String, String)> {
        let own = |(name, text): &(&str, &str)| (name.to_string(), text.to_string());
        files.iter().map(own).collect()
    }

    #[test]
    fn the_file_holds_exactly_the_new_text_and_nothing_is_left_beside_it() {
        let dir = dir("exact");
        let file = dir.join("a.part");
        // Line ends of both kinds, a mark at the front and no line end at
        // the back all stay as they are given.
        let was = "\u{feff}units mm\r\nstock Box(w=1)\r\n# done";
        let text = "\u{feff}units mm\r\nstock Box(w=25)\n# done\r\n";
        std::fs::write(&file, was).unwrap();
        replace(&file, was, text).unwrap();
        assert_eq!(held(&dir), holds(&[("a.part", text)]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_holds_something_else_is_left_alone() {
        let dir = dir("changed");
        let file = dir.join("a.part");
        std::fs::write(&file, "units mm\r\n").unwrap();
        // The same text with another line end is another text.
        let refused = replace(&file, "units mm\n", "units inch\n").unwrap_err();
        assert!(matches!(&refused, NotWritten::Changed(f) if *f == file));
        assert!(refused
            .to_string()
            .ends_with("the file was changed after it was read, so nothing is written to it"));
        assert_eq!(held(&dir), holds(&[("a.part", "units mm\r\n")]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_gone_is_not_made_anew_by_a_change_to_it() {
        let dir = dir("gone");
        let refused = replace(&dir.join("a.part"), "", "units mm\n");
        assert!(matches!(refused, Err(NotWritten::File(..))), "{refused:?}");
        assert!(held(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_write_that_fails_part_way_leaves_every_file_whole() {
        let dir = dir("part-way");
        let [first, second] = ["a.part", "b.part"].map(|name| dir.join(name));
        std::fs::write(&first, "first\n").unwrap();
        std::fs::write(&second, "second\n").unwrap();
        let before = held(&dir);
        // The disk is full once half of a text is on it.
        let full = |file: &mut File, text: &str| {
            file.write_all(&text.as_bytes()[..text.len() / 2])?;
            match text {
                "too long\n" => Err(ErrorKind::StorageFull.into()),
                _ => file.write_all(&text.as_bytes()[text.len() / 2..]),
            }
        };
        let one: &[(&Path, &str)] = &[(&first, "too long\n")];
        let two: &[(&Path, &str)] = &[(&first, "fits\n"), (&second, "too long\n")];
        for files in [one, two] {
            let refused = write_with(files, full).unwrap_err();
            assert!(matches!(&refused, NotWritten::File(f, why)
                    if f == files.last().unwrap().0 && why.kind() == ErrorKind::StorageFull));
            assert_eq!(held(&dir), before);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn files_are_all_put_in_their_places_or_all_are_as_they_were() {
        let dir = dir("all");
        let [there, new, last] = ["there.nc", "new.nc", "z.nc"].map(|name| dir.join(name));
        std::fs::write(&there, "as it was\n").unwrap();
        // A folder stands in the last one's place.
        std::fs::create_dir(&last).unwrap();
        let before = held(&dir);
        let files: &[(&Path, &str)] = &[(&there, "1\n"), (&new, "2\n"), (&last, "3\n")];
        let refused = write_whole(files).unwrap_err();
        assert!(matches!(&refused, NotWritten::File(f, _) if *f == last));
        assert_eq!(held(&dir), before);
        std::fs::remove_dir(&last).unwrap();
        write_whole(files).unwrap();
        let all = [("new.nc", "2\n"), ("there.nc", "1\n"), ("z.nc", "3\n")];
        assert_eq!(held(&dir), holds(&all));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_may_not_be_written_is_refused_and_left_as_it_was() {
        let dir = dir("read-only");
        let file = dir.join("a.part");
        std::fs::write(&file, "held\n").unwrap();
        let open = std::fs::metadata(&file).unwrap().permissions();
        let mut shut = open.clone();
        shut.set_readonly(true);
        std::fs::set_permissions(&file, shut).unwrap();
        let refused = replace(&file, "held\n", "new\n").unwrap_err();
        assert!(
            matches!(&refused, NotWritten::File(_, why) if why.kind() == ErrorKind::PermissionDenied)
        );
        assert_eq!(held(&dir), holds(&[("a.part", "held\n")]));
        std::fs::set_permissions(&file, open).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_leads_where_it_did_and_who_may_read_the_file_stays() {
        use std::os::unix::fs::PermissionsExt;
        let dir = dir("link");
        let (file, link) = (dir.join("a.part"), dir.join("link.part"));
        std::fs::write(&file, "held\n").unwrap();
        std::fs::set_permissions(&file, PermissionsExt::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        replace(&link, "held\n", "new\n").unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new\n");
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
