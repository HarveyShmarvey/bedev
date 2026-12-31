//! `bedev tools check`: which rows of a text of tools from makers are
//! fit, and why the rest are not.

use std::path::PathBuf;

use bedev_project::MakerTools;

pub const USAGE: &str = "usage: cargo bedev tools check <file>";

/// Reads what follows `tools` on the command line: `check` and one
/// file. `None` for what is not written as `USAGE` says.
pub fn words(words: &[String]) -> Option<PathBuf> {
    match words {
        [check, file] if check == "check" && !file.starts_with('-') => Some(PathBuf::from(file)),
        _ => None,
    }
}

/// What `tools check` says, and whether every row is fit.
pub fn check(file: &PathBuf) -> Result<(String, bool), String> {
    let at = file.display();
    let text = std::fs::read_to_string(file).map_err(|e| format!("{at}: {e}"))?;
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
