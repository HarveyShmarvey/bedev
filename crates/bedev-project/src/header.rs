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
pub(crate) fn digits(fingerprint: u64) -> String {
    format!("{fingerprint:016X}")
}

/// The name of a file without the folders it is in, whichever way they
/// are parted.
pub(crate) fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// A length as a header says it, in a unit `per` millimetres long: to
/// four decimal places, without the noughts that end it.
pub(crate) fn length(mm: f64, per: f64) -> String {
    let text = format!("{:.4}", mm / per);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    match text {
        "-0" => "0".to_string(),
        text => text.to_string(),
    }
}

/// A file a program was written from: its name, without the folders it
/// is in, and the fingerprint of its text, each where it is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub file: Option<String>,
    pub fingerprint: Option<u64>,
}

impl Source {
    /// The file's name and its fingerprint's digits, those that are
    /// known, as a program says them.
    pub(crate) fn words(&self) -> impl Iterator<Item = String> {
        let print = self.fingerprint.map(digits);
        self.file.clone().into_iter().chain(print)
    }
}

/// What a program was written from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenFrom {
    /// The version of what wrote it.
    pub version: &'static str,
    /// The project's file. Its fingerprint is always known.
    pub project: Source,
    /// The machine's file, where its name or its fingerprint is known.
    pub machine: Option<Source>,
}

impl WrittenFrom {
    /// What a program says of it, a comment for each.
    fn said(&self) -> Vec<String> {
        let line = |word: &str, source: &Source| {
            let words: Vec<String> = [word.to_string()]
                .into_iter()
                .chain(source.words())
                .collect();
            words.join(" ")
        };
        let mut said = vec![
            format!("bedev {}", self.version),
            line("project", &self.project),
        ];
        said.extend(
            self.machine
                .as_ref()
                .map(|machine| line("machine", machine)),
        );
        said
    }
}

/// What a program says where paths it holds were planned with its
/// machine's rates: they are then of the machine's file as well as the
/// project's.
pub(crate) const AT_RATES: &str = "paths planned with the machine's rapid rates";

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
    pub fn written_from(&self, machine: &Machine) -> WrittenFrom {
        let name = self.machine.as_deref().map(file_name).map(str::to_string);
        let known = name.is_some() || machine.fingerprint.is_some();
        WrittenFrom {
            version: env!("CARGO_PKG_VERSION"),
            project: Source {
                file: self.file.clone(),
                fingerprint: Some(self.fingerprint),
            },
            machine: known.then_some(Source {
                file: name,
                fingerprint: machine.fingerprint,
            }),
        }
    }

    /// What the program of these runs says of itself when it is written
    /// for a machine: what it was written from, with that its paths were
    /// planned with the machine's rates where those of a setup it holds
    /// were, and then, unless the
    /// setup of its first run turns its header off, the setups it holds,
    /// how many runs, the unit it is written in, the work offsets it
    /// uses and each tool it uses, by its number, with its kind, its
    /// diameter and what else of it is set at the machine. Each run of a
    /// setup whose header is on says its place among the project's runs,
    /// its kind, what it cuts and its tool where its lines begin.
    pub(crate) fn said(&self, machine: &Machine, runs: Range<usize>) -> Said {
        let mut first = self.written_from(machine).said();
        let held = &self.runs[runs.clone()];
        if held.iter().any(|run| self.planned_at_rates(run.setup)) {
            first.push(AT_RATES.to_string());
        }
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
                // A tap's thread stands beside its diameter.
                for (field, value) in [
                    ("pitch", tool.pitch),
                    ("hole_dia", tool.hole_dia),
                    ("stickout", tool.stickout),
                    ("gauge_len", tool.gauge_len),
                ] {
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
