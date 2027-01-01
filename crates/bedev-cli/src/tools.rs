//! `bedev tools`: which rows of a text of tools from makers are fit and
//! why the rest are not, and one fit tool put into the library.

use std::path::{Path, PathBuf};

use bedev_open::replace;
use bedev_project::{Library, MakerTools};

pub const USAGE: &str = "usage: cargo bedev tools check <file>\n       cargo bedev tools take <file> <part> [--maker NAME] [--name T7] [--library PATH]";

/// What `tools` is asked to do.
#[derive(Debug, PartialEq)]
pub enum Asked {
    Check(PathBuf),
    Take(Take),
}

/// One tool to put into a library.
#[derive(Debug, PartialEq)]
pub struct Take {
    pub file: PathBuf,
    /// The maker's number of the tool.
    pub part: String,
    /// The maker, where two makers have the number.
    pub maker: Option<String>,
    /// The name the tool is to have, in place of the first that is free.
    pub name: Option<String>,
    /// The library, in place of the user's own.
    pub library: Option<PathBuf>,
}

/// Reads what follows `tools` on the command line. `None` for what is
/// not written as `USAGE` says.
pub fn words(words: &[String]) -> Option<Asked> {
    let plain = |word: &String| !word.starts_with('-');
    match words {
        [check, file] if check == "check" && plain(file) => Some(Asked::Check(file.into())),
        [take, file, part, rest @ ..] if take == "take" && plain(file) && plain(part) => {
            let mut asked = Take {
                file: file.into(),
                part: part.clone(),
                maker: None,
                name: None,
                library: None,
            };
            let mut rest = rest.iter();
            while let Some(word) = rest.next() {
                let value = rest.next()?.clone();
                match word.as_str() {
                    "--maker" if asked.maker.is_none() => asked.maker = Some(value),
                    "--name" if asked.name.is_none() => asked.name = Some(value),
                    "--library" if asked.library.is_none() => asked.library = Some(value.into()),
                    _ => return None,
                }
            }
            Some(Asked::Take(asked))
        }
        _ => None,
    }
}

fn read(file: &Path) -> Result<String, String> {
    std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))
}

/// What `tools check` says, and whether every row is fit.
pub fn check(file: &Path) -> Result<(String, bool), String> {
    let at = file.display();
    let text = read(file)?;
    let read = MakerTools::read(&text).map_err(|e| format!("{at}: {e}"))?;
    let mut said = String::new();
    for unfit in &read.unfit {
        let part = match &unfit.part {
            Some(part) => format!(" `{part}`"),
            None => String::new(),
        };
        said.push_str(&format!(
            "unfit: {at}: line {}:{part} {}\n",
            unfit.line, unfit.why
        ));
    }
    for (line, caution) in &read.cautions {
        let tool = read.tools.iter().find(|tool| tool.line == *line);
        let part = tool.map_or(String::new(), |tool| format!(" `{}`", tool.part));
        said.push_str(&format!("look: {at}: line {line}:{part} {caution}\n"));
    }
    let rows = |n: usize| match n {
        1 => "1 row is".to_string(),
        n => format!("{n} rows are"),
    };
    said.push_str(&format!(
        "{at}: {} fit and {} not\n",
        rows(read.tools.len()),
        rows(read.unfit.len())
    ));
    Ok((said, read.unfit.is_empty()))
}

/// What `tools take` says, and the library's place, the text it held
/// and the text it is to hold.
pub fn take(asked: &Take) -> Result<(String, PathBuf, String, String), String> {
    let at = asked.file.display();
    let part = &asked.part;
    let text = read(&asked.file)?;
    let makers = MakerTools::read(&text).map_err(|e| format!("{at}: {e}"))?;
    if let Some(unfit) = makers.unfit.iter().find(|u| u.part.as_ref() == Some(part)) {
        return Err(format!(
            "{at}: line {}: `{part}` is unfit: {}",
            unfit.line, unfit.why
        ));
    }
    let maker = |tool: &&bedev_project::MakerTool| {
        let of = &makers.sources[tool.source].maker;
        asked.maker.as_ref().is_none_or(|maker| maker == of)
    };
    let found: Vec<_> = makers.tools.iter().filter(|t| &t.part == part).collect();
    let tool = match found.iter().copied().filter(maker).collect::<Vec<_>>()[..] {
        [one] => one,
        [] if found.is_empty() => return Err(format!("{at}: no tool is `{part}`")),
        [] => return Err(format!("{at}: no tool `{part}` is of that maker")),
        _ => {
            return Err(format!(
                "{at}: more than one maker has a tool `{part}`: say which with `--maker NAME`"
            ))
        }
    };
    let place = match &asked.library {
        Some(place) => place.clone(),
        None => bedev_project::library_place()
            .ok_or("no library: the system names no place for the user's settings; give one with `--library PATH`")?,
    };
    let held = read(&place)?;
    let library = Library::read(&held).map_err(|e| format!("{}: {e}", place.display()))?;
    // A name is taken by a tool the library reads, and by one written
    // there that it does not read.
    let named: Vec<&str> = held
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("tool "))
        .filter_map(|rest| rest.split_whitespace().next())
        .collect();
    let free = |name: &String| {
        library.tools.iter().all(|t| &t.tool.name != name) && !named.contains(&name.as_str())
    };
    let name = match &asked.name {
        Some(name) if free(name) => name.clone(),
        Some(name) => {
            return Err(format!(
                "{}: it has a tool `{name}` already",
                place.display()
            ))
        }
        // The first `T` and a number no tool of the library has.
        None => (1..)
            .map(|n| format!("T{n}"))
            .find(free)
            .ok_or("no name is left for a tool")?,
    };
    let taken = tool
        .for_library(&makers.sources, library.units)
        .map_err(|e| format!("{at}: line {}: `{part}` is not taken: {e}", tool.line))?;
    let fields: Vec<(&str, &str)> = taken.fields.iter().map(|(n, v)| (*n, v.as_str())).collect();
    let written = library
        .add_tool(&name, &tool.kind, &fields, Some(&taken.note))
        .map_err(|e| format!("{}: {e}", place.display()))?;
    let stated: Vec<String> = fields.iter().map(|(n, v)| format!("{n}={v}")).collect();
    let mut said = format!(
        "tool {name} {}({}, note=\"{}\")  # into {}\n",
        tool.kind,
        stated.join(", "),
        taken.note,
        place.display()
    );
    if !taken.left_out.is_empty() {
        let names: Vec<String> = taken.left_out.iter().map(|n| format!("`{n}`")).collect();
        said.push_str(&format!(
            "left out, for a library's {} does not state it: {}\n",
            tool.kind,
            names.join(", ")
        ));
    }
    Ok((said, place, held, written))
}

/// Runs `tools`: says what it found, and writes the library when a tool
/// goes into it. Whether it is a success.
pub fn run(asked: &Asked) -> Result<bool, String> {
    match asked {
        Asked::Check(file) => {
            let (said, fit) = check(file)?;
            print!("{said}");
            Ok(fit)
        }
        Asked::Take(asked) => {
            let (said, place, held, written) = take(asked)?;
            replace(&place, &held, &written).map_err(|e| e.to_string())?;
            print!("{said}");
            Ok(true)
        }
    }
}
