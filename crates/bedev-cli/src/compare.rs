//! `bedev compare`: one program of a setup against another, run by run.

use std::path::{Path, PathBuf};

use bedev_project::{Compared, How, Place, RunCompared, Which};

use crate::check::Json;

pub const USAGE: &str =
    "usage: cargo bedev compare <old.nc> <new.nc> --machine <file.machine> [--json]";

/// The version `compare --json` says its document is written in. It is
/// another whenever a field is taken away, renamed or means something
/// else; a field put in leaves it as it is.
pub const JSON_VERSION: usize = 1;

/// What follows `compare` on the command line.
#[derive(Debug, PartialEq)]
pub struct Asked {
    pub old: PathBuf,
    pub new: PathBuf,
    /// The machine both programs were written for: they are read with
    /// its words.
    pub machine: PathBuf,
    /// Whether it is said as one JSON document.
    pub json: bool,
}

/// Reads what follows `compare` on the command line. `None` for what is
/// not written as `USAGE` says.
pub fn words(words: &[String]) -> Option<Asked> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut machine = None;
    let mut json = false;
    let mut words = words.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--machine" if machine.is_none() => machine = Some(PathBuf::from(words.next()?)),
            "--json" if !json => json = true,
            path if !path.starts_with('-') && files.len() < 2 => files.push(PathBuf::from(path)),
            _ => return None,
        }
    }
    let new = files.pop()?;
    Some(Asked {
        old: files.pop()?,
        new,
        machine: machine?,
        json,
    })
}

/// Reads the two programs and the machine and says how the new program
/// differs from the old: first whether it does, then what differs
/// outside the runs, then each run. A file's line ends are whatever its
/// system gave it, and are left out. Asked for as JSON, it is said as
/// [`document`] holds it.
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
    if asked.json {
        let name = |file: &Path| {
            file.file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
        };
        let names = [&asked.old, &asked.new, &asked.machine].map(|file| name(file));
        return Ok(document(&compared, &names).text());
    }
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

/// A comparison as one document: `names` are the names of the old
/// program's file, the new one's and the machine's, without their
/// folders. Times are minutes and lines count from one, what is not
/// known or is the same is `null`, and each `said` is a line the
/// comparison says.
pub fn document(compared: &Compared, names: &[String; 3]) -> Json {
    let text = |text: &str| Json::Text(text.to_string());
    let line = |line: Option<usize>| line.map_or(Json::Null, Json::Count);
    let which = |which: Which| {
        text(match which {
            Which::Old => "old",
            Which::New => "new",
        })
    };
    // The lines stand in the order the fields are gathered in: the
    // first, the header's, the other texts', the machine's own, the
    // runs'.
    let mut lines = compared.lines().into_iter();
    let mut said = || Json::Text(lines.next().unwrap_or_default());
    let first = said();
    let mut header = Vec::new();
    let only = [
        (Which::Old, &compared.header.0),
        (Which::New, &compared.header.1),
    ];
    for (program, says) in only {
        for says in says {
            header.push(Json::Fields(vec![
                ("program", which(program)),
                ("line", text(says)),
                ("said", said()),
            ]));
        }
    }
    let mut other_text = Vec::new();
    for program in &compared.other_text {
        other_text.push(Json::Fields(vec![
            ("program", which(*program)),
            ("said", said()),
        ]));
    }
    let own = compared.own.map_or(Json::Null, |(old, new)| {
        Json::Fields(vec![
            ("old_line", line(old)),
            ("new_line", line(new)),
            ("said", said()),
        ])
    });
    let place = |place: &Option<Place>| {
        place.as_ref().map_or(Json::Null, |place| {
            Json::Fields(vec![
                ("number", Json::Count(place.number)),
                ("place", Json::Count(place.place)),
                ("first", Json::Count(place.first)),
                ("last", Json::Count(place.last)),
                ("lines", Json::Count(place.lines)),
                ("cutting", place.cutting.map_or(Json::Null, Json::Number)),
            ])
        })
    };
    let pair = |pair: Option<(Json, Json)>| {
        pair.map_or(Json::Null, |(old, new)| {
            Json::Fields(vec![("old", old), ("new", new)])
        })
    };
    let changed = |run: &RunCompared| {
        let How::Changed(changed) = &run.how else {
            return Json::Null;
        };
        let count = |(old, new): (usize, usize)| (Json::Count(old), Json::Count(new));
        let moves = changed.moves.as_ref().map_or(Json::Null, |moves| {
            Json::Fields(vec![
                ("old_line", line(moves.old_line)),
                ("new_line", line(moves.new_line)),
                ("old", Json::Count(moves.old)),
                ("new", Json::Count(moves.new)),
            ])
        });
        let feeds = changed.feeds.as_ref().map_or(Json::Null, |feeds| {
            Json::Fields(vec![
                ("moves", Json::Count(feeds.moves)),
                ("old_line", Json::Count(feeds.old_line)),
                ("new_line", Json::Count(feeds.new_line)),
                ("old", Json::Number(feeds.old)),
                ("new", Json::Number(feeds.new)),
            ])
        });
        Json::Fields(vec![
            (
                "tool",
                pair(
                    changed
                        .tool
                        .map(|(old, new)| count((old.0 as usize, new.0 as usize))),
                ),
            ),
            // As it is said: the first of the machine's is 1.
            (
                "offset",
                pair(changed.offset.map(|(old, new)| count((old + 1, new + 1)))),
            ),
            (
                "speed",
                pair(
                    changed
                        .speed
                        .map(|(old, new)| (Json::Number(old), Json::Number(new))),
                ),
            ),
            (
                "coolant",
                pair(
                    changed
                        .coolant
                        .map(|(old, new)| (Json::Flag(old), Json::Flag(new))),
                ),
            ),
            ("moves", moves),
            ("feeds", feeds),
        ])
    };
    let mut runs = Vec::new();
    for run in &compared.runs {
        let how = match run.how {
            How::Same => "same",
            How::Written => "written",
            How::Changed(_) => "changed",
            How::Added => "added",
            How::Removed => "removed",
        };
        runs.push(Json::Fields(vec![
            ("run", text(&run.said)),
            ("how", text(how)),
            ("moved", Json::Flag(run.moved)),
            ("old", place(&run.old)),
            ("new", place(&run.new)),
            ("changed", changed(run)),
            ("said", said()),
        ]));
    }
    Json::Fields(vec![
        ("version", Json::Count(JSON_VERSION)),
        ("old", text(&names[0])),
        ("new", text(&names[1])),
        ("machine", text(&names[2])),
        ("identical", Json::Flag(compared.identical)),
        ("same", Json::Flag(compared.same())),
        ("comments", Json::Flag(compared.comments)),
        ("said", first),
        ("header", Json::List(header)),
        ("other_text", Json::List(other_text)),
        ("own", own),
        ("runs", Json::List(runs)),
    ])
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
            json: false,
        };
        assert_eq!(read("a.nc b.nc --machine mill.machine"), Some(asked));
        assert_eq!(
            read("--machine mill.machine a.nc b.nc").map(|asked| asked.old),
            Some(PathBuf::from("a.nc"))
        );
        assert_eq!(
            read("a.nc b.nc --json --machine mill.machine").map(|asked| asked.json),
            Some(true)
        );
        for line in [
            "a.nc b.nc",
            "a.nc --machine mill.machine",
            "a.nc b.nc c.nc --machine mill.machine",
            "a.nc b.nc --machine",
            "a.nc b.nc --machine a.machine --machine b.machine",
            "a.nc b.nc --machine mill.machine --json --json",
            "a.nc b.nc --machine mill.machine --jsn",
        ] {
            assert_eq!(read(line), None, "{line}");
        }
    }
}
