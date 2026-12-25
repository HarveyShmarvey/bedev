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

/// As [`write_whole`] for one file, whose folder is made when it is not
/// there.
pub fn write_making(file: &Path, text: &str) -> Result<(), NotWritten> {
    make_folder(file)?;
    write_whole(&[(file, text)])
}

/// Makes a file that is not there, whole, with the folder it is in. One
/// that is there, though it was made a moment ago by another, is left as
/// it is and said to have changed.
pub fn create(file: &Path, bytes: &[u8]) -> Result<(), NotWritten> {
    make_folder(file)?;
    let new = beside(file);
    let made = fill_new(&new, bytes).and_then(|()| put_new(&new, file));
    let _ = std::fs::remove_file(&new);
    made.map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => NotWritten::Changed(file.to_path_buf()),
        _ => NotWritten::File(file.to_path_buf(), e),
    })
}

/// Why a file was not copied into a folder.
#[derive(Debug)]
pub enum NotCopied {
    /// The file, or the one of its name in the folder, could not be read.
    Read(PathBuf, io::Error),
    /// The folder has a file of that name that holds something else.
    Taken(String),
    /// The copy could not be written.
    Write(PathBuf, io::Error),
}

impl fmt::Display for NotCopied {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotCopied::Read(file, why) | NotCopied::Write(file, why) => {
                write!(f, "{}: {why}", file.display())
            }
            NotCopied::Taken(name) => write!(
                f,
                "another {name} is there already, and it is not written over"
            ),
        }
    }
}

impl std::error::Error for NotCopied {}

/// Copies a file into a folder under its own name, whole, and gives the
/// name. One that is there already with the same bytes is left as it is,
/// and one with others is not written over.
pub fn copy_into(file: &Path, folder: &Path) -> Result<String, NotCopied> {
    let name = file.file_name().unwrap_or(file.as_os_str());
    let name = name.to_string_lossy().into_owned();
    let there = folder.join(&name);
    let bytes = std::fs::read(file).map_err(|e| NotCopied::Read(file.to_path_buf(), e))?;
    let same = |held: Vec<u8>| match held == bytes {
        true => Ok(name.clone()),
        false => Err(NotCopied::Taken(name.clone())),
    };
    match std::fs::read(&there) {
        Ok(held) => same(held),
        Err(e) if e.kind() == ErrorKind::NotFound => match create(&there, &bytes) {
            Ok(()) => Ok(name),
            // Another made it meanwhile.
            Err(NotWritten::Changed(_)) => {
                same(std::fs::read(&there).map_err(|e| NotCopied::Read(there.clone(), e))?)
            }
            Err(NotWritten::File(file, e)) => Err(NotCopied::Write(file, e)),
        },
        Err(e) => Err(NotCopied::Read(there, e)),
    }
}

/// Makes the folder a file is in, when it is not there.
fn make_folder(file: &Path) -> Result<(), NotWritten> {
    match file.parent().filter(|f| !f.as_os_str().is_empty()) {
        Some(folder) => {
            std::fs::create_dir_all(folder).map_err(|e| NotWritten::File(folder.to_path_buf(), e))
        }
        None => Ok(()),
    }
}

/// Makes a file with these bytes, all of them on the disk.
fn fill_new(new: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut made = File::create(new)?;
    made.write_all(bytes)?;
    made.sync_all()
}

/// Gives a file that is whole a second name, where no file is, in one
/// step. On a disk where a file has one name only, the name is taken
/// first with nothing in it, and the file then put in its place.
fn put_new(new: &Path, file: &Path) -> io::Result<()> {
    match std::fs::hard_link(new, file) {
        Err(e) if e.kind() != ErrorKind::AlreadyExists => {}
        linked => return linked,
    }
    take_name(new, file)
}

/// Takes a name no file has, with nothing in it, and puts a file that is
/// whole in its place.
fn take_name(new: &Path, file: &Path) -> io::Result<()> {
    let mut taken = std::fs::OpenOptions::new();
    drop(taken.write(true).create_new(true).open(file)?);
    put(new, file).inspect_err(|_| {
        let _ = std::fs::remove_file(file);
    })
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

    #[test]
    fn a_file_is_made_whole_with_its_folder_only_where_none_is() {
        let dir = dir("create");
        let file = dir.join("deeper").join("library.txt");
        create(&file, b"units mm\r\n").unwrap();
        let made = held(&dir.join("deeper"));
        assert_eq!(made, holds(&[("library.txt", "units mm\r\n")]));
        // It is there now, and is left as it is, with nothing beside it.
        let refused = create(&file, b"units inch\n").unwrap_err();
        assert!(matches!(&refused, NotWritten::Changed(f) if *f == file));
        assert_eq!(held(&dir.join("deeper")), made);
        // So is a folder in its place.
        let refused = create(&dir.join("deeper"), b"units inch\n").unwrap_err();
        assert!(matches!(&refused, NotWritten::Changed(_)), "{refused:?}");
        assert_eq!(held(&dir.join("deeper")), made);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_made_by_many_at_once_holds_all_of_what_one_of_them_gave() {
        let dir = dir("create-at-once");
        let file = dir.join("library.txt");
        let texts: Vec<String> = (0..8)
            .map(|n| format!("tool T{n}\n").repeat(4000))
            .collect();
        let made: Vec<bool> = thread::scope(|scope| {
            let making: Vec<_> = texts
                .iter()
                .map(|text| scope.spawn(|| create(&file, text.as_bytes()).is_ok()))
                .collect();
            making.into_iter().map(|one| one.join().unwrap()).collect()
        });
        let by: Vec<&String> = texts
            .iter()
            .zip(&made)
            .filter(|(_, made)| **made)
            .map(|(text, _)| text)
            .collect();
        assert_eq!(by.len(), 1, "{made:?}");
        assert_eq!(held(&dir), [("library.txt".to_string(), by[0].clone())]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_text_is_written_whole_where_its_folder_is_not_there_yet() {
        let dir = dir("making");
        let file = dir.join("deeper").join("window.txt");
        write_making(&file, "theme Nord\n").unwrap();
        write_making(&file, "theme Dracula\r\n").unwrap();
        let all = holds(&[("window.txt", "theme Dracula\r\n")]);
        assert_eq!(held(&dir.join("deeper")), all);
        // A file where its folder is to be is why it is not written.
        let under = dir.join("deeper").join("window.txt").join("window.txt");
        let refused = write_making(&under, "theme Nord\n").unwrap_err();
        assert!(matches!(&refused, NotWritten::File(f, _) if *f == file));
        assert_eq!(held(&dir.join("deeper")), all);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_is_copied_byte_for_byte_and_never_over_another() {
        let dir = dir("copy");
        let (away, folder) = (dir.join("away"), dir.join("project"));
        std::fs::create_dir_all(&away).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        // No text: the bytes are copied as they are.
        let bytes = [b'm', 0xff, b'\r', b'\n', 0x00];
        let file = away.join("mill.machine");
        std::fs::write(&file, bytes).unwrap();
        assert_eq!(copy_into(&file, &folder).unwrap(), "mill.machine");
        assert_eq!(std::fs::read(folder.join("mill.machine")).unwrap(), bytes);
        let names = std::fs::read_dir(&folder).unwrap().count();
        assert_eq!(names, 1);
        // Again, and from where it now is, it is the file as it is.
        assert_eq!(copy_into(&file, &folder).unwrap(), "mill.machine");
        let copied = folder.join("mill.machine");
        assert_eq!(copy_into(&copied, &folder).unwrap(), "mill.machine");
        // Another of its name is not written over.
        std::fs::write(&file, "another\n").unwrap();
        let refused = copy_into(&file, &folder).unwrap_err();
        assert!(matches!(&refused, NotCopied::Taken(name) if name == "mill.machine"));
        assert_eq!(std::fs::read(&copied).unwrap(), bytes);
        // One that is not there is not copied, and nothing is made.
        let refused = copy_into(&away.join("lathe.machine"), &folder).unwrap_err();
        assert!(matches!(&refused, NotCopied::Read(f, _) if f.ends_with("away/lathe.machine")));
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_name_is_taken_for_a_whole_file_only_where_none_has_it() {
        let dir = dir("take-name");
        let (new, file) = (dir.join("new"), dir.join("library.txt"));
        fill_new(&new, b"units mm\n").unwrap();
        take_name(&new, &file).unwrap();
        assert_eq!(held(&dir), holds(&[("library.txt", "units mm\n")]));
        fill_new(&new, b"units inch\n").unwrap();
        let refused = take_name(&new, &file).unwrap_err();
        assert_eq!(refused.kind(), ErrorKind::AlreadyExists);
        let both = [("library.txt", "units mm\n"), ("new", "units inch\n")];
        assert_eq!(held(&dir), holds(&both));
        // What is not there to be put in its place leaves no name taken.
        std::fs::remove_file(&file).unwrap();
        take_name(&dir.join("none"), &file).unwrap_err();
        assert_eq!(held(&dir), holds(&[("new", "units inch\n")]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
