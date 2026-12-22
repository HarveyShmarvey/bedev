//! `bedev compare`: one program of a setup against another, run by run.

use std::path::{Path, PathBuf};

pub const USAGE: &str = "usage: cargo bedev compare <old.nc> <new.nc> --machine <file.machine>";

/// What follows `compare` on the command line.
#[derive(Debug, PartialEq)]
pub struct Asked {
    pub old: PathBuf,
    pub new: PathBuf,
    /// The machine both programs were written for: they are read with
    /// its words.
    pub machine: PathBuf,
}

/// Reads what follows `compare` on the command line. `None` for what is
/// not written as `USAGE` says.
pub fn words(words: &[String]) -> Option<Asked> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut machine = None;
    let mut words = words.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--machine" if machine.is_none() => machine = Some(PathBuf::from(words.next()?)),
            path if !path.starts_with('-') && files.len() < 2 => files.push(PathBuf::from(path)),
            _ => return None,
        }
    }
    let new = files.pop()?;
    Some(Asked {
        old: files.pop()?,
        new,
        machine: machine?,
    })
}

/// Reads the two programs and the machine and says how the new program
/// differs from the old: first whether it does, then what differs
/// outside the runs, then each run. A file's line ends are whatever its
/// system gave it, and are left out.
pub fn compare(asked: &Asked) -> Result<String, String> {
    let read = |path: &Path| {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()));
        text.map(|text| text.replace('\r', ""))
    };
    let machine = bedev_project::machine(&read(&asked.machine)?)
        .map_err(|e| format!("{}: {e}", asked.machine.display()))?;
    let (old, new) = (read(&asked.old)?, read(&asked.new)?);
    let (was, is) = (asked.old.display(), asked.new.display());
    let compared =
        bedev_project::compare(&machine, &old, &new).map_err(|e| format!("{was} and {is}: {e}"))?;
    let mut lines = compared.lines().into_iter();
    let mut text = String::new();
    if let Some(first) = lines.next() {
        text.push_str(&format!("compared: {was} and {is}: {first}\n"));
    }
    for line in lines {
        text.push_str(&format!("{line}\n"));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_compare_is_asked_for_with_two_programs_and_their_machine() {
        let read = |line: &str| {
            let said: Vec<String> = line.split(' ').map(str::to_string).collect();
            words(&said)
        };
        let asked = Asked {
            old: PathBuf::from("a.nc"),
            new: PathBuf::from("b.nc"),
            machine: PathBuf::from("mill.machine"),
        };
        assert_eq!(read("a.nc b.nc --machine mill.machine"), Some(asked));
        assert_eq!(
            read("--machine mill.machine a.nc b.nc").map(|asked| asked.old),
            Some(PathBuf::from("a.nc"))
        );
        for line in [
            "a.nc b.nc",
            "a.nc --machine mill.machine",
            "a.nc b.nc c.nc --machine mill.machine",
            "a.nc b.nc --machine",
            "a.nc b.nc --machine a.machine --machine b.machine",
            "a.nc b.nc --machine mill.machine --json",
        ] {
            assert_eq!(read(line), None, "{line}");
        }
    }
}
