//! What a program says of itself in comments: what it was written from,
//! which is always said, and its header, which a setup may turn off.
//!
//! Nothing here is written as a comment: this is what the comments say,
//! and the machine's own data says how one is written.

use std::ops::Range;

use bedev_machine::{Machine, Unit};

use crate::Project;

/// The fingerprint of a text: FNV-1a over its bytes, 64 bits wide, less
/// a byte-order mark before them and every carriage return, so that a
/// file is the same text however its lines are ended. It tells one text
/// from another that was changed by chance or by hand, and is no proof
/// against a text made to match.
pub fn fingerprint(text: &str) -> u64 {
    const BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    text.bytes()
        .filter(|byte| *byte != b'\r')
        .fold(BASIS, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(PRIME)
        })
}

/// A fingerprint as a program says it: sixteen digits of base sixteen,
/// its letters capitals.
fn digits(fingerprint: u64) -> String {
    format!("{fingerprint:016X}")
}

/// The name of a file without the folders it is in, whichever way they
/// are parted.
pub(crate) fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// A length as a header says it, in a unit `per` millimetres long: to
/// four decimal places, without the noughts that end it.
fn length(mm: f64, per: f64) -> String {
    let text = format!("{:.4}", mm / per);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    match text {
        "-0" => "0".to_string(),
        text => text.to_string(),
    }
}

/// What a program says of itself.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Said {
    /// What is said at its top, a comment for each.
    pub first: Vec<String>,
    /// What is said where each run's lines begin, one for each run. Empty
    /// for a run that says nothing.
    pub runs: Vec<String>,
}

impl Project {
    /// What the program of these runs, written for a machine, was
    /// written from: this version of what wrote it, and the project's
    /// and the machine's files, each by its name where that is known and
    /// by the fingerprint of its text.
    fn written_from(&self, machine: &Machine) -> Vec<String> {
        let mut said = vec![format!("bedev {}", env!("CARGO_PKG_VERSION"))];
        let project: Vec<String> = ["project".to_string()]
            .into_iter()
            .chain(self.file.clone())
            .chain([digits(self.fingerprint)])
            .collect();
        said.push(project.join(" "));
        let name = self.machine.as_deref().map(file_name).map(str::to_string);
        let print = machine.fingerprint.map(digits);
        if name.is_some() || print.is_some() {
            let machine: Vec<String> = ["machine".to_string()]
                .into_iter()
                .chain(name)
                .chain(print)
                .collect();
            said.push(machine.join(" "));
        }
        said
    }

    /// What the program of these runs says of itself when it is written
    /// for a machine: what it was written from, and then, unless the
    /// setup of its first run turns its header off, the setups it holds,
    /// how many runs, the unit it is written in, the work offsets it
    /// uses and each tool it uses, by its number, with its kind, its
    /// diameter and what else of it is set at the machine. Each run of a
    /// setup whose header is on says its place among the project's runs,
    /// its kind, what it cuts and its tool where its lines begin.
    pub(crate) fn said(&self, machine: &Machine, runs: Range<usize>) -> Said {
        let mut first = self.written_from(machine);
        let held = &self.runs[runs.clone()];
        let on = |setup: usize| self.setups[setup].header;
        if held.first().is_some_and(|run| on(run.setup)) {
            let unit = machine
                .words
                .writes_in(self.units)
                .map_or(Unit::Mm, |writes| writes.unit);
            let mut setups: Vec<usize> = Vec::new();
            let mut offsets: Vec<&str> = Vec::new();
            let mut tools: Vec<usize> = Vec::new();
            for run in held {
                if !setups.contains(&run.setup) {
                    setups.push(run.setup);
                }
                let offset = self.setups[run.setup].offset.as_str();
                if !offsets.contains(&offset) {
                    offsets.push(offset);
                }
                if !tools.contains(&run.tool) {
                    tools.push(run.tool);
                }
            }
            tools.sort_by_key(|&tool| self.tools[tool].id.0);
            let names: Vec<&str> = setups
                .iter()
                .map(|&setup| self.setups[setup].name.as_str())
                .collect();
            let count = match held.len() {
                1 => "1 run".to_string(),
                many => format!("{many} runs"),
            };
            first.push(format!(
                "setup {}, {count}, {}",
                names.join(" "),
                unit.word()
            ));
            first.push(format!("offsets {}", offsets.join(" ")));
            for tool in tools {
                let named = &self.tools[tool];
                let tool = &named.tool;
                let mut line = format!(
                    "{} {} dia={}",
                    named.name,
                    tool.kind.name(),
                    length(tool.dia, unit.mm())
                );
                for (field, value) in [("stickout", tool.stickout), ("gauge_len", tool.gauge_len)] {
                    if let Some(value) = value {
                        line.push_str(&format!(" {field}={}", length(value, unit.mm())));
                    }
                }
                if let Some(holder) = &tool.holder {
                    line.push_str(&format!(" holder={holder}"));
                }
                first.push(line);
            }
        }
        let said = runs.map(|i| {
            let run = &self.runs[i];
            if !on(run.setup) {
                return String::new();
            }
            format!(
                "run {} {} {} {}",
                i + 1,
                run.cut.word(),
                self.cut_names(&run.cut),
                self.tools[run.tool].name
            )
        });
        Said {
            first,
            runs: said.collect(),
        }
    }
}
