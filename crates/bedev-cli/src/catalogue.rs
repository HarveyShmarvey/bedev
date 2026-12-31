//! `bedev catalogue`: the tools of a maker's catalogue that are what is
//! asked, and one of them put into the library.

use std::path::{Path, PathBuf};

use bedev_open::replace;
use bedev_project::{Catalogue, CatalogueTool, Library, Sought, Unit, KINDS};

pub const USAGE: &str = "usage: cargo bedev catalogue <file.catalogue> [--kind KIND] [--dia N] [--corner N] [--flutes N] [--said WORD]... [--units mm|inch] [--take PART [--library PATH]]";

/// The most tools one asking lists.
const MOST: usize = 20;

/// What follows `catalogue` on the command line.
#[derive(Debug, PartialEq, Default)]
pub struct Asked {
    pub file: PathBuf,
    /// The kind of tool, its diameter, its corner's radius, the least its
    /// flutes are long, and words the maker says of it. The lengths are
    /// in `units`.
    pub kind: Option<String>,
    pub dia: Option<f64>,
    pub corner: Option<f64>,
    pub flutes: Option<f64>,
    pub said: Vec<String>,
    /// The unit the lengths asked are in, and the tools found are listed
    /// in. Millimetres when it is not said.
    pub units: Option<Unit>,
    /// The maker's number of the one tool to put into the library.
    pub take: Option<String>,
    /// The library's file, where it is not the user's own.
    pub library: Option<PathBuf>,
}

/// Reads what follows `catalogue` on the command line. `None` for what
/// is not written as `USAGE` says.
pub fn words(words: &[String]) -> Option<Asked> {
    let mut asked = Asked::default();
    let mut file = None;
    let mut words = words.iter();
    let length = |word: Option<&String>| word?.parse::<f64>().ok().filter(|v| v.is_finite());
    while let Some(word) = words.next() {
        match word.as_str() {
            "--kind" if asked.kind.is_none() => {
                asked.kind = Some(
                    words
                        .next()
                        .filter(|k| KINDS.contains(&k.as_str()))?
                        .clone(),
                );
            }
            "--dia" if asked.dia.is_none() => asked.dia = Some(length(words.next())?),
            "--corner" if asked.corner.is_none() => asked.corner = Some(length(words.next())?),
            "--flutes" if asked.flutes.is_none() => asked.flutes = Some(length(words.next())?),
            "--said" => asked.said.push(words.next()?.clone()),
            "--units" if asked.units.is_none() => asked.units = Some(Unit::of(words.next()?)?),
            "--take" if asked.take.is_none() => asked.take = Some(words.next()?.clone()),
            "--library" if asked.library.is_none() => {
                asked.library = Some(PathBuf::from(words.next()?));
            }
            path if !path.starts_with('-') && file.is_none() => file = Some(PathBuf::from(path)),
            _ => return None,
        }
    }
    asked.file = file?;
    // A library is named only for a tool that goes into it.
    (asked.take.is_some() || asked.library.is_none()).then_some(asked)
}

/// A tool as a `tool` statement's bracket says it.
fn bracket(tool: &CatalogueTool, units: Unit) -> String {
    let fields: Vec<String> = tool
        .fields(units)
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    format!("{}({})", tool.kind, fields.join(", "))
}

/// What `catalogue` gives: what it says, and the library's file with the
/// text it held and the text it is to hold, when a tool goes into it.
pub struct Found {
    pub shown: String,
    pub written: Option<(PathBuf, String, String)>,
}

/// Reads the catalogue and its tables, finds what is asked, and puts the
/// one tool taken into the library's text.
pub fn catalogue(asked: &Asked) -> Result<Found, String> {
    let at = asked.file.display();
    let read =
        |path: &Path| std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()));
    let catalogue = Catalogue::read(&read(&asked.file)?).map_err(|e| format!("{at}: {e}"))?;
    let units = asked.units.unwrap_or(Unit::Mm);
    let per = units.mm();
    let sought = Sought {
        kind: asked.kind.clone(),
        dia: asked.dia.map(|v| v * per),
        corner_radius: asked.corner.map(|v| v * per),
        flute_len: asked.flutes.map(|v| v * per),
        said: asked.said.clone(),
    };
    let folder = asked.file.parent().unwrap_or(Path::new(""));
    let mut tools = Vec::new();
    let mut shown = String::new();
    for table in &catalogue.tables {
        // A table of another kind than the one asked holds nothing asked.
        if sought.kind.as_ref().is_some_and(|k| *k != table.kind) {
            continue;
        }
        let file = folder.join(&table.file);
        let rows = table
            .entries(&read(&file)?)
            .map_err(|e| format!("{at}: {e}"))?;
        if rows.left_out > 0 {
            let left = match rows.left_out {
                1 => "1 row states no diameter in the column named and is".to_string(),
                n => format!("{n} rows state no diameter in the column named and are"),
            };
            shown.push_str(&format!("# {}: {left} left out\n", table.file));
        }
        tools.extend(rows.entries);
    }
    let found = sought.found(&tools);
    let Some(part) = &asked.take else {
        for tool in found.iter().take(MOST) {
            shown.push_str(&format!(
                "{}  {}  # {}\n",
                tool.part,
                bracket(tool, units),
                tool.said
            ));
        }
        shown.push_str(&match found.len() {
            0 => "no tool of the catalogue is what is asked\n".to_string(),
            n if n > MOST => format!("{n} tools are what is asked; the first {MOST} are listed\n"),
            1 => "1 tool is what is asked\n".to_string(),
            n => format!("{n} tools are what is asked\n"),
        });
        return Ok(Found {
            shown,
            written: None,
        });
    };
    let tool = match found.iter().filter(|t| &t.part == part).collect::<Vec<_>>()[..] {
        [one] => *one,
        [] => return Err(format!("{at}: no tool `{part}` is what is asked")),
        _ => {
            return Err(format!(
                "{at}: more than one tool `{part}` is what is asked"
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
    // The first `T` and a number no tool of the library has.
    let name = (1..)
        .map(|n| format!("T{n}"))
        .find(|name| library.tools.iter().all(|t| &t.tool.name != name))
        .ok_or("no name is left for a tool")?;
    let fields = tool.fields(library.units);
    let fields: Vec<(&str, &str)> = fields.iter().map(|(n, v)| (*n, v.as_str())).collect();
    let written = library
        .add_tool(&name, &tool.kind, &fields, Some(&tool.note()))
        .map_err(|e| format!("{}: {e}", place.display()))?;
    shown.push_str(&format!(
        "tool {name} {}  # {}, into {}\n",
        bracket(tool, library.units),
        tool.note(),
        place.display()
    ));
    Ok(Found {
        shown,
        written: Some((place, held, written)),
    })
}

/// Runs `catalogue`: says what it found, and writes the library when a
/// tool goes into it.
pub fn run(asked: &Asked) -> Result<(), String> {
    let found = catalogue(asked)?;
    print!("{}", found.shown);
    if let Some((place, held, written)) = &found.written {
        replace(place, held, written).map_err(|e| e.to_string())?;
    }
    Ok(())
}
