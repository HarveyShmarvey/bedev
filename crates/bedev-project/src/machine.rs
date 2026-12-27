//! Reading a machine's text into a [`Machine`].
//!
//! The file holds what a [`Machine`] holds: the spindle's direction, the
//! joints from the base outward, and the control's words. A line of a
//! program is written one to a statement, in quotes, in the order the
//! program has them.
//!
//! A machine whose programs say their unit states each unit they may be
//! written in on a line that begins `writes`.
//!
//! A machine that takes arcs says so in the lines that begin `arc_`. A
//! file with none of them is a machine that is given every move as a
//! straight one.
//!
//! A machine that is given cuts while the part turns says so in the lines
//! `inverse_time`, `per_minute`, `turn_within` and `turn_rate`.
//!
//! A machine whose programs can be timed whole says how fast each joint
//! moves when the tool does not cut, in lines that begin `rapid_rate`, and
//! how long a tool change takes, in the line `tool_change_time`. It may
//! say how fast a joint gains and loses speed in such a move, in lines
//! that begin `rapid_acceleration`.
//!
//! A machine whose programs may hold comments says how one is written in
//! the lines that begin `comment`.
//!
//! A machine that can be told to wait says how in the line `dwell`, and
//! one with cycles of its own that go down a hole states each in a line
//! that begins `cycle_`, with how its control is told a cycle's feed and
//! to make a cycle after every move where that is not on the cycle's own
//! line.
//!
//! A machine that can be told to shift the tool by what a wear register
//! holds says how in the lines that begin `wear_`.

use crate::header::fingerprint;
use bedev_machine::{
    ArcPlane, Arcs, Brake, Carried, Centre, Comment, Cycles, Joint, Machine, MachineError, Turning,
    Unit, Wearing, Words, Writes,
};
use bedev_math::{P3, V3};

#[cfg(test)]
use crate::text::Of;
use crate::text::{number, numbers, versioned, Body, Old, Statement, Swaps};
use crate::{Fault, ProjectError};

fn fail<T>(line: usize, fault: Fault) -> Result<T, ProjectError> {
    Err(ProjectError { line, fault })
}

/// What stands between quotes, if the text is quoted and nothing else.
fn quoted(text: &str) -> Option<&str> {
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    (!inner.contains('"')).then_some(inner)
}

/// A direction of any length, as one of unit length.
fn direction(line: usize, name: &'static str, v: [f64; 3]) -> Result<V3, ProjectError> {
    match V3::new(v[0], v[1], v[2]).unit() {
        Some(unit) => Ok(unit),
        None => fail(line, Fault::Direction(name)),
    }
}

/// A statement that is one word and what follows it on its line, kept
/// once.
fn once(slot: &mut Option<String>, s: &Statement, way: &'static str) -> Result<(), ProjectError> {
    if s.body.is_some() || s.rest.is_empty() || s.rest.contains(char::is_whitespace) {
        return fail(s.line, Fault::Written(way));
    }
    if slot.replace(s.rest.clone()).is_some() {
        return fail(s.line, Fault::Twice(s.word.clone()));
    }
    Ok(())
}

/// What stands in a machine's `comment` line for what a comment says.
const COMMENT_BLANK: &str = "{text}";

/// One line of a program, in quotes.
fn program_line(
    lines: &mut Vec<String>,
    s: &Statement,
    way: &'static str,
) -> Result<(), ProjectError> {
    match quoted(&s.rest) {
        Some(text) if s.body.is_none() => {
            lines.push(text.to_string());
            Ok(())
        }
        _ => fail(s.line, Fault::Written(way)),
    }
}

/// A statement that is one word and one line of a program in quotes,
/// kept once with the line it is written on.
fn once_line(
    slot: &mut Option<(usize, String)>,
    s: &Statement,
    way: &'static str,
) -> Result<(), ProjectError> {
    let Some(text) = quoted(&s.rest).filter(|_| s.body.is_none()) else {
        return fail(s.line, Fault::Written(way));
    };
    if slot.replace((s.line, text.to_string())).is_some() {
        return fail(s.line, Fault::Twice(s.word.clone()));
    }
    Ok(())
}

fn joint(s: &mut Statement) -> Result<Joint, ProjectError> {
    const WAY: &str =
        "joint Word Linear(carries=, direction=, min=, max=) or joint Word Rotary(carries=, axis=, through=, min=, max=)";
    let line = s.line;
    let found: Vec<&str> = s.rest.split_whitespace().collect();
    let (word, turns) = match found[..] {
        [word, "Linear"] => (word.to_string(), false),
        [word, "Rotary"] => (word.to_string(), true),
        _ => return fail(line, Fault::Written(WAY)),
    };
    let Some(mut body) = s.body.take() else {
        return fail(line, Fault::Written(WAY));
    };
    let carries = match body.need(line, "carries")? {
        (_, "tool") => Carried::Tool,
        (_, "part") => Carried::Part,
        (at, _) => return fail(at, Fault::Value("carries")),
    };
    let min = body.need_number(line, "min")?;
    let max = body.need_number(line, "max")?;
    let joint = if turns {
        let axis = direction(line, "axis", body.need_triple(line, "axis")?)?;
        let [x, y, z] = body.need_triple(line, "through")?;
        Joint::Rotary {
            word,
            carries,
            axis,
            through: P3::new(x, y, z),
            min,
            max,
        }
    } else {
        let direction = direction(line, "direction", body.need_triple(line, "direction")?)?;
        Joint::Linear {
            word,
            carries,
            direction,
            min,
            max,
        }
    };
    body.done(false)?;
    Ok(joint)
}

/// One plane arcs lie in, with the line it is written on.
fn arc_plane(s: &mut Statement) -> Result<ArcPlane, ProjectError> {
    const WAY: &str = "arc_plane Word Word Centre(words=Word Word, select=Word)";
    let line = s.line;
    let found: Vec<&str> = s.rest.split_whitespace().collect();
    let [first, second, "Centre"] = found[..] else {
        return fail(line, Fault::Written(WAY));
    };
    let slides = [first.to_string(), second.to_string()];
    let Some(mut body) = s.body.take() else {
        return fail(line, Fault::Written(WAY));
    };
    let (at, words) = body.need(line, "words")?;
    let words: Vec<&str> = words.split_whitespace().collect();
    let [along_first, along_second] = words[..] else {
        return fail(at, Fault::Value("words"));
    };
    let centre = Centre::FromStart([along_first.to_string(), along_second.to_string()]);
    let select = match body.take("select") {
        None => None,
        Some((at, word)) if word.is_empty() || word.contains(char::is_whitespace) => {
            return fail(at, Fault::Value("select"))
        }
        Some((_, word)) => Some(word.to_string()),
    };
    body.done(false)?;
    Ok(ArcPlane {
        slides,
        select,
        centre,
    })
}

/// A statement that is one word and one number, kept once with its line.
fn once_number(
    slot: &mut Option<(usize, f64)>,
    s: &Statement,
    way: &'static str,
) -> Result<(), ProjectError> {
    let Some(v) = number(&s.rest).filter(|_| s.body.is_none()) else {
        return fail(s.line, Fault::Written(way));
    };
    if slot.replace((s.line, v)).is_some() {
        return fail(s.line, Fault::Twice(s.word.clone()));
    }
    Ok(())
}

/// A count of decimal places: digits and nothing else.
fn places(text: &str) -> Option<usize> {
    let digits = !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
    text.parse().ok().filter(|_| digits)
}

/// Decimal places a field states, if it is there.
fn places_field(body: &mut Body, name: &'static str) -> Result<Option<usize>, ProjectError> {
    match body.take(name) {
        None => Ok(None),
        Some((at, text)) => match places(text) {
            Some(places) => Ok(Some(places)),
            None => fail(at, Fault::Value(name)),
        },
    }
}

/// A joint's word and one number: one joint every program ends at and
/// its value, a slide and where it stands while the part turns, or a
/// joint's most rate.
fn word_number(s: &Statement, way: &'static str) -> Result<(String, f64), ProjectError> {
    let found: Vec<&str> = s.rest.split_whitespace().collect();
    match found[..] {
        [word, value] if s.body.is_none() => match number(value) {
            Some(value) => Ok((word.to_string(), value)),
            None => fail(s.line, Fault::Written(way)),
        },
        _ => fail(s.line, Fault::Written(way)),
    }
}

/// One line of a program that tells a joint's brake to hold or let go:
/// the joint's word and the line, in quotes.
fn brake_line(s: &Statement, way: &'static str) -> Result<(String, String), ProjectError> {
    let rest = s.rest.trim_start();
    let (word, line) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    match quoted(line.trim()) {
        Some(text) if s.body.is_none() && !word.is_empty() => {
            Ok((word.to_string(), text.to_string()))
        }
        _ => fail(s.line, Fault::Written(way)),
    }
}

/// One unit a machine's programs may be written in.
fn writes(s: &mut Statement) -> Result<Writes, ProjectError> {
    const WAY: &str = "writes mm(word=, decimals=) or writes inch(word=, decimals=)";
    let line = s.line;
    let Some(unit) = Unit::of(&s.rest) else {
        return fail(line, Fault::Written(WAY));
    };
    let Some(mut body) = s.body.take() else {
        return fail(line, Fault::Written(WAY));
    };
    let word = match body.need(line, "word")? {
        (at, word) if word.is_empty() || word.contains(char::is_whitespace) => {
            return fail(at, Fault::Value("word"))
        }
        (_, word) => word.to_string(),
    };
    let (at, text) = body.need(line, "decimals")?;
    let Some(decimals) = places(text) else {
        return fail(at, Fault::Value("decimals"));
    };
    let speed_decimals = places_field(&mut body, "speed_decimals")?;
    let feed_decimals = places_field(&mut body, "feed_decimals")?;
    body.done(false)?;
    Ok(Writes {
        unit,
        word,
        decimals,
        speed_decimals,
        feed_decimals,
    })
}

/// The version of a machine's text this build writes, and the newest it
/// reads. A text that says none is of the first.
const VERSION: u32 = 1;

/// The old words of a machine's text: none yet.
#[cfg(not(test))]
const OLD: &[Old] = &[];

/// Old words made up for the tests, which no machine was ever written
/// with: a line word, a kind word and a field.
#[cfg(test)]
const OLD: &[Old] = &[
    Old {
        was: "was_rapid",
        now: "rapid",
        of: Of::Line,
    },
    Old {
        was: "WasLinear",
        now: "Linear",
        of: Of::Kind { line: "joint" },
    },
    Old {
        was: "was_min",
        now: "min",
        of: Of::Field {
            line: "joint",
            kind: None,
        },
    },
];

/// Reads a machine's text.
pub fn machine(text: &str) -> Result<Machine, ProjectError> {
    let mut units = false;
    let mut spindle = None;
    let mut joints: Vec<(usize, Joint)> = Vec::new();
    let (mut decimals, mut rapid, mut feed, mut feed_rate) = (None, None, None, None);
    let (mut speed_decimals, mut feed_decimals): (Option<(usize, String)>, _) = (None, None);
    let mut ends: Vec<(usize, (String, f64))> = Vec::new();
    let mut orbits: Vec<(usize, (String, f64))> = Vec::new();
    let mut brakes: Vec<Brake> = Vec::new();
    let mut brake_lines: Vec<(usize, String, String)> = Vec::new();
    let mut offsets: Option<Vec<String>> = None;
    let (mut start, mut ready, mut coolant, mut stop, mut end) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut clockwise, mut counter, mut helix) = (None, None, None);
    let (mut within, mut arc_ends, mut largest) = (None, None, None);
    let mut planes: Vec<(usize, ArcPlane)> = Vec::new();
    let mut setup_change = Vec::new();
    let mut written: Vec<(usize, Writes)> = Vec::new();
    let (mut inverse_time, mut per_minute, mut turn_within) = (None, None, None);
    let mut rates: Vec<(usize, (String, f64))> = Vec::new();
    let mut rapid_rates: Vec<(usize, (String, f64))> = Vec::new();
    let mut rapid_accelerations: Vec<(usize, (String, f64))> = Vec::new();
    let mut tool_change_time = None;
    let mut comment: Option<(usize, [String; 2])> = None;
    let (mut longest, mut capitals, mut marks) = (None, None, None);
    let mut dwell = None;
    let (mut cycle_drill, mut cycle_dwell, mut cycle_tap, mut cycle_cancel) =
        (None, None, None, None);
    let (mut cycle_peck, mut cycle_feed, mut cycle_modal) = (None, None, None);
    let (mut wear_left, mut wear_right, mut wear_off, mut wear_lead) = (None, None, None, None);
    let mut wear_alone = None;
    for mut s in versioned(text, VERSION)? {
        // An old word is read as the word that took its place. Nothing
        // writes a machine's text, so where it stands is not kept.
        let mut swaps = Swaps::new();
        s.new_line(OLD, None, &mut swaps);
        let line = s.word.clone();
        s.new_words(OLD, &line, &mut swaps)?;
        let twice = |s: &Statement| fail(s.line, Fault::Twice(s.word.clone()));
        match s.word.as_str() {
            "units" => {
                if std::mem::replace(&mut units, true) {
                    return twice(&s);
                }
                match (s.rest.as_str(), &s.body) {
                    ("mm", None) => {}
                    ("inch", None) => return fail(s.line, Fault::NotRead("inch".to_string())),
                    _ => return fail(s.line, Fault::Written("units mm")),
                }
            }
            "spindle" => {
                let Some(v) = numbers::<3>(&s.rest).filter(|_| s.body.is_none()) else {
                    return fail(s.line, Fault::Written("spindle x y z"));
                };
                if spindle.replace(direction(s.line, "spindle", v)?).is_some() {
                    return twice(&s);
                }
            }
            "joint" => joints.push((s.line, joint(&mut s)?)),
            "decimals" => {
                const WAY: &str = "decimals 3";
                once(&mut decimals, &s, WAY)?;
                if !s.rest.chars().all(|c| c.is_ascii_digit()) {
                    return fail(s.line, Fault::Written(WAY));
                }
            }
            "speed_decimals" | "feed_decimals" => {
                const WAY: &str = "speed_decimals 0 or feed_decimals 0";
                let slot = if s.word == "speed_decimals" {
                    &mut speed_decimals
                } else {
                    &mut feed_decimals
                };
                let digits = !s.rest.is_empty() && s.rest.chars().all(|c| c.is_ascii_digit());
                if s.body.is_some() || !digits {
                    return fail(s.line, Fault::Written(WAY));
                }
                if slot.replace((s.line, s.rest.clone())).is_some() {
                    return twice(&s);
                }
            }
            "writes" => written.push((s.line, writes(&mut s)?)),
            "rapid" => once(&mut rapid, &s, "rapid Word")?,
            "feed" => once(&mut feed, &s, "feed Word")?,
            "feed_rate" => once(&mut feed_rate, &s, "feed_rate Word")?,
            "offsets" => {
                let words: Vec<String> = s.rest.split_whitespace().map(str::to_string).collect();
                if s.body.is_some() || words.is_empty() {
                    return fail(s.line, Fault::Written("offsets Word Word ..."));
                }
                if offsets.replace(words).is_some() {
                    return twice(&s);
                }
            }
            "start" => program_line(&mut start, &s, "start \"line\"")?,
            "ready" => program_line(&mut ready, &s, "ready \"line\"")?,
            "coolant" => program_line(&mut coolant, &s, "coolant \"line\"")?,
            "setup_change" => program_line(&mut setup_change, &s, "setup_change \"line\"")?,
            "stop" => program_line(&mut stop, &s, "stop \"line\"")?,
            "end" => program_line(&mut end, &s, "end \"line\"")?,
            "end_at" => ends.push((s.line, word_number(&s, "end_at Word 0")?)),
            "orbit_at" => orbits.push((s.line, word_number(&s, "orbit_at Word 0")?)),
            "inverse_time" => once(&mut inverse_time, &s, "inverse_time Word")?,
            "per_minute" => once(&mut per_minute, &s, "per_minute Word")?,
            "turn_within" => once_number(&mut turn_within, &s, "turn_within 0.005")?,
            "turn_rate" => rates.push((s.line, word_number(&s, "turn_rate Word 3600")?)),
            "rapid_rate" => {
                rapid_rates.push((s.line, word_number(&s, "rapid_rate Word 30000")?));
            }
            "rapid_acceleration" => {
                let gain = word_number(&s, "rapid_acceleration Word 5000")?;
                rapid_accelerations.push((s.line, gain));
            }
            "tool_change_time" => once_number(&mut tool_change_time, &s, "tool_change_time 6")?,
            "dwell" => once_line(&mut dwell, &s, "dwell \"G04 P{seconds}\"")?,
            "cycle_drill" => once_line(
                &mut cycle_drill,
                &s,
                "cycle_drill \"G81 {hole} Z{bottom} R{clear} F{feed}\"",
            )?,
            "cycle_dwell" => once_line(
                &mut cycle_dwell,
                &s,
                "cycle_dwell \"G82 {hole} Z{bottom} R{clear} P{seconds} F{feed}\"",
            )?,
            "cycle_tap" => once_line(
                &mut cycle_tap,
                &s,
                "cycle_tap \"G84 {hole} Z{bottom} R{clear} F{feed}\"",
            )?,
            "cycle_peck" => once_line(
                &mut cycle_peck,
                &s,
                "cycle_peck \"CYCLE83({clear},{top},{lift},{bottom},,{first},,{peck},,,1,1,,,,,{back})\"",
            )?,
            "cycle_feed" => once_line(&mut cycle_feed, &s, "cycle_feed \"F{feed}\"")?,
            "cycle_modal" => once_line(&mut cycle_modal, &s, "cycle_modal \"MCALL {cycle}\"")?,
            "cycle_cancel" => once_line(&mut cycle_cancel, &s, "cycle_cancel \"G80\"")?,
            "wear_left" => once_line(&mut wear_left, &s, "wear_left \"G41 D{tool}\"")?,
            "wear_right" => once_line(&mut wear_right, &s, "wear_right \"G42 D{tool}\"")?,
            "wear_off" => once_line(&mut wear_off, &s, "wear_off \"G40\"")?,
            "wear_lead" => once_number(&mut wear_lead, &s, "wear_lead 1")?,
            "wear_alone" => {
                const WAY: &str = "wear_alone yes or wear_alone no";
                once(&mut wear_alone, &s, WAY)?;
                if !matches!(s.rest.as_str(), "yes" | "no") {
                    return fail(s.line, Fault::Written(WAY));
                }
            }
            "clamp" | "release" => {
                let clamps = s.word == "clamp";
                let way = if clamps {
                    "clamp Word \"line\""
                } else {
                    "release Word \"line\""
                };
                let (joint, text) = brake_line(&s, way)?;
                // A joint's lines are its brake's, in their order.
                let at = match brakes.iter().position(|b| b.joint == joint) {
                    Some(at) => at,
                    None => {
                        brakes.push(Brake {
                            joint: joint.clone(),
                            clamp: Vec::new(),
                            release: Vec::new(),
                        });
                        brakes.len() - 1
                    }
                };
                let held = &mut brakes[at];
                brake_lines.push((s.line, joint, text.clone()));
                if clamps {
                    held.clamp.push(text);
                } else {
                    held.release.push(text);
                }
            }
            "arc_clockwise" => once(&mut clockwise, &s, "arc_clockwise Word")?,
            "arc_counter" => once(&mut counter, &s, "arc_counter Word")?,
            "arc_within" => once_number(&mut within, &s, "arc_within 0.002")?,
            "arc_ends" => once_number(&mut arc_ends, &s, "arc_ends 0.002")?,
            "arc_largest" => once_number(&mut largest, &s, "arc_largest 360")?,
            "arc_helix" => {
                const WAY: &str = "arc_helix yes or arc_helix no";
                once(&mut helix, &s, WAY)?;
                if !matches!(s.rest.as_str(), "yes" | "no") {
                    return fail(s.line, Fault::Written(WAY));
                }
            }
            "arc_plane" => planes.push((s.line, arc_plane(&mut s)?)),
            "comment" => {
                // What stands before and after the one blank.
                let ends = quoted(&s.rest)
                    .filter(|_| s.body.is_none())
                    .and_then(|line| line.split_once(COMMENT_BLANK))
                    .filter(|(_, closes)| !closes.contains(COMMENT_BLANK));
                let Some((opens, closes)) = ends else {
                    return fail(s.line, Fault::Written("comment \"({text})\""));
                };
                let ends = [opens.to_string(), closes.to_string()];
                if comment.replace((s.line, ends)).is_some() {
                    return twice(&s);
                }
            }
            "comment_longest" => {
                const WAY: &str = "comment_longest 60";
                let Some(count) = places(&s.rest).filter(|_| s.body.is_none()) else {
                    return fail(s.line, Fault::Written(WAY));
                };
                if longest.replace((s.line, count)).is_some() {
                    return twice(&s);
                }
            }
            "comment_capitals" => {
                const WAY: &str = "comment_capitals yes or comment_capitals no";
                once(&mut capitals, &s, WAY)?;
                if !matches!(s.rest.as_str(), "yes" | "no") {
                    return fail(s.line, Fault::Written(WAY));
                }
            }
            "comment_marks" => {
                let Some(text) = quoted(&s.rest).filter(|_| s.body.is_none()) else {
                    return fail(s.line, Fault::Written("comment_marks \". - _\""));
                };
                let found: String = text.chars().filter(|c| !c.is_whitespace()).collect();
                if marks.replace(found).is_some() {
                    return twice(&s);
                }
            }
            other => return fail(s.line, Fault::Line(other.to_string())),
        }
    }
    let last = text.lines().count().max(1);
    let lacks = |word: &'static str| ProjectError {
        line: last,
        fault: Fault::Lacks(word),
    };
    if !units {
        return Err(lacks("units"));
    }
    // The decimal places are said once: by `decimals`, or by each unit
    // the machine's programs may be written in.
    let decimals = match (decimals, written.first()) {
        (Some(_), Some((line, _))) => return fail(*line, Fault::Twice("decimals".to_string())),
        (None, Some((_, first))) => first.decimals,
        (None, None) => return Err(lacks("decimals")),
        (Some(decimals), None) => match decimals.parse::<usize>() {
            Ok(decimals) => decimals,
            Err(_) => {
                return Err(ProjectError {
                    line: last,
                    fault: Fault::Machine(MachineError::Decimals),
                })
            }
        },
    };
    // So are those of a speed and a feed, where they are said: on each
    // unit's line, on a machine that states its units.
    let own_places = |slot: Option<(usize, String)>| match (slot, written.first()) {
        (None, _) => Ok(None),
        (Some((line, _)), Some(_)) => fail(
            line,
            Fault::Written("writes mm(word=, decimals=, speed_decimals=, feed_decimals=)"),
        ),
        (Some((_, text)), None) => match text.parse::<usize>() {
            Ok(places) => Ok(Some(places)),
            Err(_) => Err(ProjectError {
                line: last,
                fault: Fault::Machine(MachineError::Decimals),
            }),
        },
    };
    let speed_decimals = own_places(speed_decimals)?;
    let feed_decimals = own_places(feed_decimals)?;
    let written_lines: Vec<usize> = written.iter().map(|(line, _)| *line).collect();
    let end_lines: Vec<usize> = ends.iter().map(|(line, _)| *line).collect();
    let orbit_lines: Vec<usize> = orbits.iter().map(|(line, _)| *line).collect();
    let lines: Vec<usize> = joints.iter().map(|(line, _)| *line).collect();
    // A file that says anything of arcs says all a machine needs to take
    // them. Whether it takes a helix it may leave unsaid, and then it
    // takes none.
    let says_arcs = clockwise.is_some()
        || counter.is_some()
        || helix.is_some()
        || within.is_some()
        || arc_ends.is_some()
        || largest.is_some()
        || !planes.is_empty();
    let (mut within_line, mut largest_line) = (last, last);
    let ends_line = arc_ends.map_or(last, |(line, _)| line);
    let plane_lines: Vec<usize> = planes.iter().map(|(line, _)| *line).collect();
    let arcs = if says_arcs {
        let (at, within) = within.ok_or_else(|| lacks("arc_within"))?;
        within_line = at;
        let (at, largest) = largest.ok_or_else(|| lacks("arc_largest"))?;
        largest_line = at;
        if planes.is_empty() {
            return Err(lacks("arc_plane"));
        }
        Some(Arcs {
            clockwise: clockwise.ok_or_else(|| lacks("arc_clockwise"))?,
            counter: counter.ok_or_else(|| lacks("arc_counter"))?,
            within,
            ends: arc_ends.map(|(_, ends)| ends),
            largest,
            helix: helix.as_deref() == Some("yes"),
            planes: planes.into_iter().map(|(_, plane)| plane).collect(),
        })
    } else {
        None
    };
    // So does a file that says anything of cuts while the part turns,
    // but for the most rates, which a joint may be without.
    let says_turning = inverse_time.is_some()
        || per_minute.is_some()
        || turn_within.is_some()
        || !rates.is_empty();
    let mut turn_within_line = last;
    let rate_lines: Vec<usize> = rates.iter().map(|(line, _)| *line).collect();
    let turning = if says_turning {
        let (at, within) = turn_within.ok_or_else(|| lacks("turn_within"))?;
        turn_within_line = at;
        Some(Turning {
            inverse_time: inverse_time.ok_or_else(|| lacks("inverse_time"))?,
            per_minute: per_minute.ok_or_else(|| lacks("per_minute"))?,
            within,
            rates: rates.into_iter().map(|(_, rate)| rate).collect(),
        })
    } else {
        None
    };
    let rapid_lines: Vec<usize> = rapid_rates.iter().map(|(line, _)| *line).collect();
    let gain_lines: Vec<usize> = rapid_accelerations.iter().map(|(line, _)| *line).collect();
    let tool_change_line = tool_change_time.map_or(last, |(line, _)| line);
    // A file that says anything of comments says how one is written.
    let comment_line = comment.as_ref().map_or(last, |(line, _)| *line);
    let comment = match comment {
        Some((_, [opens, closes])) => Some(Comment {
            opens,
            closes,
            longest: longest.map(|(_, count)| count),
            capitals: capitals.as_deref() == Some("yes"),
            marks,
        }),
        None if longest.is_some() || capitals.is_some() || marks.is_some() => {
            return Err(lacks("comment"))
        }
        None => None,
    };
    // A file that states a cycle that goes on after its own line states
    // the line that ends one: a cycle whose line says where its hole is,
    // and every cycle where one is made after every move.
    let cycle_lines: Vec<(usize, String)> = [
        &cycle_drill,
        &cycle_dwell,
        &cycle_tap,
        &cycle_peck,
        &cycle_feed,
        &cycle_modal,
        &cycle_cancel,
    ]
    .into_iter()
    .flatten()
    .cloned()
    .collect();
    let line_of = |slot: Option<(usize, String)>| slot.map(|(_, line)| line);
    let goes_on = cycle_modal.is_some()
        || [&cycle_drill, &cycle_dwell, &cycle_tap, &cycle_peck]
            .into_iter()
            .flatten()
            .any(|(_, line)| line.contains("{hole}"));
    if cycle_cancel.is_none() && goes_on {
        return Err(lacks("cycle_cancel"));
    }
    let cycles = (!cycle_lines.is_empty()).then(|| Cycles {
        drill: line_of(cycle_drill),
        dwell: line_of(cycle_dwell),
        tap: line_of(cycle_tap),
        peck: line_of(cycle_peck),
        cancel: line_of(cycle_cancel),
        feed: line_of(cycle_feed),
        modal: line_of(cycle_modal),
    });
    let dwell_line = dwell.as_ref().map_or(last, |(line, _)| *line);
    // A file that states wear compensation states all three of its
    // words, and its least length only with them.
    let wear_lines: Vec<(usize, String)> = [&wear_left, &wear_right, &wear_off]
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    let wear_lead_line = wear_lead.as_ref().map_or(last, |(line, _)| *line);
    let wear = match (wear_left, wear_right, wear_off) {
        (Some((_, left)), Some((_, right)), Some((_, off))) => Some(Wearing {
            left,
            right,
            off,
            lead: wear_lead.map(|(_, lead)| lead),
            alone: wear_alone.as_deref() == Some("yes"),
        }),
        (None, None, None) if wear_lead.is_none() && wear_alone.is_none() => None,
        (None, ..) => return Err(lacks("wear_left")),
        (_, None, _) => return Err(lacks("wear_right")),
        (.., None) => return Err(lacks("wear_off")),
    };
    let machine = Machine {
        fingerprint: Some(fingerprint(text)),
        joints: joints.into_iter().map(|(_, joint)| joint).collect(),
        spindle: spindle.ok_or_else(|| lacks("spindle"))?,
        words: Words {
            decimals,
            speed_decimals,
            feed_decimals,
            writes: written.into_iter().map(|(_, writes)| writes).collect(),
            rapid: rapid.ok_or_else(|| lacks("rapid"))?,
            feed: feed.ok_or_else(|| lacks("feed"))?,
            feed_rate: feed_rate.ok_or_else(|| lacks("feed_rate"))?,
            offsets: offsets.ok_or_else(|| lacks("offsets"))?,
            start,
            ready,
            coolant,
            setup_change,
            stop,
            end,
            end_at: ends.into_iter().map(|(_, end)| end).collect(),
            orbit_at: orbits.into_iter().map(|(_, orbit)| orbit).collect(),
            brakes,
            arcs,
            turning,
            rapid_rates: rapid_rates.into_iter().map(|(_, rate)| rate).collect(),
            rapid_accelerations: rapid_accelerations
                .into_iter()
                .map(|(_, gain)| gain)
                .collect(),
            tool_change_time: tool_change_time.map(|(_, seconds)| seconds),
            comment,
            dwell: line_of(dwell),
            cycles,
            wear,
        },
    };
    if let Err(e) = machine.check() {
        // A fault of one joint, or of one line about arcs, is on its
        // line.
        let planes = machine.words.arcs.iter().flat_map(|a| &a.planes);
        let line = match &e {
            MachineError::Joint(word)
            | MachineError::Rotary(word)
            | MachineError::SameTurn(word) => machine
                .joints
                .iter()
                .position(|j| j.word() == word)
                .map_or(last, |at| lines[at]),
            MachineError::Units => written_lines.last().copied().unwrap_or(last),
            MachineError::Brake(word) => brake_lines
                .iter()
                .find(|(_, w, _)| w == word)
                .map_or(last, |(line, ..)| *line),
            MachineError::BrakeLine(text) => brake_lines
                .iter()
                .find(|(.., t)| t == text)
                .map_or(last, |(line, ..)| *line),
            MachineError::EndAt(word) => machine
                .words
                .end_at
                .iter()
                .rposition(|(w, _)| w == word)
                .map_or(last, |at| end_lines[at]),
            MachineError::OrbitAt(word) => machine
                .words
                .orbit_at
                .iter()
                .rposition(|(w, _)| w == word)
                .map_or(last, |at| orbit_lines[at]),
            MachineError::ArcWithin => within_line,
            MachineError::ArcEnds => ends_line,
            MachineError::Comment => longest.map_or(comment_line, |(line, _)| line),
            MachineError::TurnWithin => turn_within_line,
            MachineError::TurnRate(word) => machine
                .words
                .turning
                .as_ref()
                .map_or(&[][..], |t| &t.rates[..])
                .iter()
                .rposition(|(w, _)| w == word)
                .map_or(last, |at| rate_lines[at]),
            MachineError::RapidRate(word) => machine
                .words
                .rapid_rates
                .iter()
                .rposition(|(w, _)| w == word)
                .map_or(last, |at| rapid_lines[at]),
            MachineError::RapidAcceleration(word) => machine
                .words
                .rapid_accelerations
                .iter()
                .rposition(|(w, _)| w == word)
                .map_or(last, |at| gain_lines[at]),
            MachineError::ToolChangeTime => tool_change_line,
            MachineError::Dwell => dwell_line,
            MachineError::Cycle(text) => cycle_lines
                .iter()
                .find(|(_, line)| line == text || line.starts_with(text.as_str()))
                .map_or(last, |(line, _)| *line),
            MachineError::CycleSlide => cycle_lines.first().map_or(last, |(line, _)| *line),
            MachineError::Wear(text) => wear_lines
                .iter()
                .find(|(_, line)| line == text)
                .map_or(last, |(line, _)| *line),
            MachineError::WearLead => wear_lead_line,
            MachineError::WearPlane => wear_lines.first().map_or(last, |(line, _)| *line),
            MachineError::ArcLargest => largest_line,
            MachineError::ArcPlane(a, b) => planes
                .enumerate()
                .filter(|(_, p)| p.slides == [a.clone(), b.clone()])
                .last()
                .map_or(last, |(at, _)| plane_lines[at]),
            MachineError::ArcPlanes => planes
                .enumerate()
                .find(|(_, p)| p.select.is_none())
                .map_or(last, |(at, _)| plane_lines[at]),
            _ => last,
        };
        return fail(line, Fault::Machine(e));
    }
    Ok(machine)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) const MILL: &str = "\
# A mill with a table that turns.
units mm

spindle 0 0 2

joint X Linear(carries=tool, direction=1 0 0, min=0, max=500)
joint Y Linear(carries=tool, direction=0 3 0, min=0, max=400)
joint Z Linear(carries=tool, direction=0 0 1, min=-400, max=0)
joint A Rotary(carries=part, axis=1 0 0, through=0 200 -300, min=-120, max=120)

decimals 3
rapid G00
feed G01
feed_rate F
offsets G54 G55

start \"%\"
start \"G90 G17\"
ready \"M06 T{tool} (change)\"
ready \"{offset}\"
ready \"M03 S{speed}\"
coolant \"M08\"
stop \"M05\"
end \"M30\"
";

    fn fault(from: &str, to: &str) -> Option<(usize, Fault)> {
        assert!(MILL.contains(from), "{from}");
        machine(&MILL.replacen(from, to, 1))
            .err()
            .map(|e| (e.line, e.fault))
    }

    #[test]
    fn a_machine_with_its_version_is_the_machine_without() {
        let without = machine(MILL).expect("read");
        let with = format!("version 1\n{MILL}");
        let mut read = machine(&with).expect("read");
        // Its fingerprint is its text's, which a file with no version
        // line keeps.
        assert_eq!(without.fingerprint, Some(fingerprint(MILL)));
        assert_eq!(read.fingerprint, Some(fingerprint(&with)));
        read.fingerprint = without.fingerprint;
        assert_eq!(read, without);
        let refused = |text: &str| machine(text).err().map(|e| (e.line, e.fault));
        let newer = Fault::Newer {
            version: "2".to_string(),
            newest: 1,
        };
        // A later version is refused before any line this build may not
        // know.
        assert_eq!(
            refused(&format!("version 2\nhead Fork(\n{MILL}")),
            Some((1, newer))
        );
        assert_eq!(
            refused(&format!("version two\n{MILL}")),
            Some((1, Fault::Written("version 1")))
        );
        assert_eq!(
            refused(&format!("{MILL}version 1\nversion 1\n")),
            Some((
                MILL.lines().count() + 2,
                Fault::Twice("version".to_string())
            ))
        );
    }

    #[test]
    fn a_machines_old_words_are_read_as_the_words_that_took_their_place() {
        let old = MILL
            .replacen("rapid G00", "was_rapid G00", 1)
            .replacen("joint X Linear(", "joint X WasLinear(", 1)
            .replacen("min=0, max=400", "was_min=0, max=400", 1);
        assert_ne!(old, MILL);
        let mut read = machine(&old).expect("read");
        let now = machine(MILL).expect("read");
        read.fingerprint = now.fingerprint;
        assert_eq!(read, now);
        // Said under both names, a line or a field is said twice.
        let refused = |text: &str| machine(text).err().map(|e| e.fault);
        assert_eq!(
            refused(&old.replacen("feed G01", "rapid G00", 1)),
            Some(Fault::Twice("rapid".to_string()))
        );
        assert_eq!(
            refused(&old.replacen("was_min=0, max=400", "was_min=0, min=0, max=400", 1)),
            Some(Fault::Twice("min".to_string()))
        );
    }

    #[test]
    fn a_machine_is_read_into_what_it_says() {
        let m = machine(MILL).expect("read");
        assert_eq!(m.spindle, V3::Z);
        assert_eq!(m.joints.len(), 4);
        assert_eq!(
            m.joints[1],
            Joint::Linear {
                word: "Y".to_string(),
                carries: Carried::Tool,
                direction: V3::Y,
                min: 0.0,
                max: 400.0
            }
        );
        assert_eq!(
            m.joints[3],
            Joint::Rotary {
                word: "A".to_string(),
                carries: Carried::Part,
                axis: V3::X,
                through: P3::new(0.0, 200.0, -300.0),
                min: -120.0,
                max: 120.0
            }
        );
        assert_eq!(m.words.decimals, 3);
        assert_eq!(
            (
                m.words.rapid.as_str(),
                m.words.feed.as_str(),
                m.words.feed_rate.as_str()
            ),
            ("G00", "G01", "F")
        );
        assert_eq!(m.words.offsets, vec!["G54", "G55"]);
        assert_eq!(m.words.start, vec!["%", "G90 G17"]);
        assert_eq!(
            m.words.ready,
            vec!["M06 T{tool} (change)", "{offset}", "M03 S{speed}"]
        );
        assert_eq!(m.words.coolant, vec!["M08"]);
        assert!(m.words.setup_change.is_empty());
        assert_eq!((m.words.stop.len(), m.words.end.len()), (1, 1));
        assert_eq!(m.words.arcs, None);
    }

    /// The lines that say a machine takes arcs.
    const ARCS: &str = "\
arc_clockwise G02
arc_counter G03
arc_within 0.002
arc_largest 180
arc_helix yes
arc_plane X Y Centre(words=I J, select=G17)
arc_plane Z X Centre(words=K I, select=G18)
";

    fn arc_fault(from: &str, to: &str) -> Option<(usize, Fault)> {
        assert!(ARCS.contains(from), "{from}");
        machine(&format!("{MILL}{}", ARCS.replacen(from, to, 1)))
            .err()
            .map(|e| (e.line, e.fault))
    }

    /// The lines that say a machine is given cuts while the part turns.
    const TURNING: &str = "\
inverse_time G93
per_minute G94
turn_within 0.005
turn_rate A 3600
";

    fn turning_fault(from: &str, to: &str) -> Option<(usize, Fault)> {
        assert!(TURNING.contains(from), "{from}");
        machine(&format!("{MILL}{}", TURNING.replacen(from, to, 1)))
            .err()
            .map(|e| (e.line, e.fault))
    }

    /// The lines that say how fast a machine's joints move when the
    /// tool does not cut, and how long it takes to change a tool.
    const CYCLED: &str = "\
dwell \"G04 P{seconds}\"
cycle_drill \"G81 {hole} Z{bottom} R{clear} F{feed}\"
cycle_dwell \"G82 {hole} Z{bottom} R{clear} P{milliseconds} F{feed}\"
cycle_tap \"G84 {hole} Z{bottom} R{clear} F{feed}\"
cycle_cancel \"G80\"
";

    fn cycled_fault(from: &str, to: &str) -> Option<(usize, Fault)> {
        assert!(CYCLED.contains(from), "{from}");
        machine(&format!("{MILL}{}", CYCLED.replacen(from, to, 1)))
            .err()
            .map(|e| (e.line, e.fault))
    }

    /// The lines that say how a machine is told to shift the tool by
    /// what a wear register holds.
    const WORN: &str = "\
wear_left \"G41 D{tool}\"
wear_right \"G42 D{tool}\"
wear_off \"G40\"
wear_lead 1.5
";

    fn worn_fault(from: &str, to: &str) -> Option<(usize, Fault)> {
        assert!(WORN.contains(from), "{from}");
        machine(&format!("{MILL}{ARCS}{}", WORN.replacen(from, to, 1)))
            .err()
            .map(|e| (e.line, e.fault))
    }

    #[test]
    fn a_machine_that_states_words_for_wear_compensation_is_read_with_them() {
        let m = machine(&format!("{MILL}{ARCS}{WORN}")).expect("read");
        let wear = m.words.wear.expect("the words");
        assert_eq!(
            (wear.left.as_str(), wear.right.as_str(), wear.off.as_str()),
            ("G41 D{tool}", "G42 D{tool}", "G40")
        );
        assert_eq!(wear.lead, Some(1.5));
        // A machine may state none of it, or no least length.
        assert_eq!(machine(MILL).expect("read").words.wear, None);
        let any = machine(&format!(
            "{MILL}{ARCS}{}",
            WORN.replace("wear_lead 1.5\n", "")
        ));
        assert_eq!(any.expect("read").words.wear.expect("the words").lead, None);
    }

    #[test]
    fn words_for_wear_compensation_that_are_not_written_right_are_refused_on_their_line() {
        let first = format!("{MILL}{ARCS}").lines().count() + 1;
        let last = first + 2;
        // All three, or none.
        for (at, word) in ["wear_left", "wear_right", "wear_off"]
            .into_iter()
            .enumerate()
        {
            let line = WORN.lines().nth(at).expect("a line");
            assert_eq!(
                worn_fault(&format!("{line}\n"), ""),
                Some((last, Fault::Lacks(word)))
            );
        }
        let alone = machine(&format!("{MILL}{ARCS}wear_lead 1\n")).err();
        assert_eq!(
            alone.map(|e| (e.line, e.fault)),
            Some((first, Fault::Lacks("wear_left")))
        );
        assert_eq!(
            worn_fault("wear_off \"G40\"", "wear_off \"G40\"\nwear_off \"G40\""),
            Some((first + 3, Fault::Twice("wear_off".to_string())))
        );
        let no = |text: &str| Fault::Machine(MachineError::Wear(text.to_string()));
        // A blank that is not the tool's number.
        assert_eq!(
            worn_fault("G41 D{tool}", "G41 D{feed}"),
            Some((first, no("G41 D{feed}")))
        );
        // Words a move's line could not be told from: a move's own, a
        // joint's, and another of the three's.
        assert_eq!(
            worn_fault("G42 D{tool}", "G01 D{tool}"),
            Some((first + 1, no("G01 D{tool}")))
        );
        assert_eq!(
            worn_fault("\"G40\"", "\"X40\""),
            Some((first + 2, no("X40")))
        );
        assert_eq!(
            worn_fault("G42 D{tool}", "G41 E{tool}"),
            Some((first + 1, no("G41 E{tool}")))
        );
        assert_eq!(
            worn_fault("wear_lead 1.5", "wear_lead 0"),
            Some((first + 3, Fault::Machine(MachineError::WearLead)))
        );
        // The shift is made in a plane, so the file states its planes.
        let planeless = machine(&format!("{MILL}{WORN}")).err();
        assert_eq!(
            planeless.map(|e| (e.line, e.fault)),
            Some((
                MILL.lines().count() + 1,
                Fault::Machine(MachineError::WearPlane)
            ))
        );
    }

    #[test]
    fn a_machine_that_states_a_wait_and_its_cycles_is_read_with_them() {
        let m = machine(&format!("{MILL}{CYCLED}")).expect("read");
        assert_eq!(m.words.dwell.as_deref(), Some("G04 P{seconds}"));
        let cycles = m.words.cycles.expect("cycles");
        assert_eq!(
            cycles.drill.as_deref(),
            Some("G81 {hole} Z{bottom} R{clear} F{feed}")
        );
        assert!(cycles
            .dwell
            .is_some_and(|line| line.contains("P{milliseconds}")));
        assert!(cycles.tap.is_some_and(|line| line.starts_with("G84 ")));
        assert_eq!(cycles.cancel.as_deref(), Some("G80"));
        // A machine may state none of it, or some.
        let plain = machine(MILL).expect("read");
        assert_eq!((plain.words.dwell, plain.words.cycles), (None, None));
        let some = CYCLED
            .replace("cycle_dwell", "# cycle_dwell")
            .replace("dwell \"G04", "# \"G04");
        let some = machine(&format!("{MILL}{some}")).expect("read").words;
        let cycles = some.cycles.expect("cycles");
        assert_eq!((some.dwell, cycles.dwell), (None, None));
        assert!(cycles.drill.is_some() && cycles.tap.is_some());
    }

    #[test]
    fn a_wait_or_a_cycle_that_is_not_written_right_is_refused_on_its_line() {
        let first = MILL.lines().count() + 1;
        let lacks = |word: &'static str| Fault::Lacks(word);
        // A cycle with no line that ends one.
        let last = first + 3;
        assert_eq!(
            cycled_fault("cycle_cancel \"G80\"\n", ""),
            Some((last, lacks("cycle_cancel")))
        );
        assert_eq!(
            cycled_fault("cycle_tap \"G84", "cycle_drill \"G84"),
            Some((first + 3, Fault::Twice("cycle_drill".to_string())))
        );
        assert!(matches!(
            cycled_fault("cycle_cancel \"G80\"", "cycle_cancel G80"),
            Some((line, Fault::Written(_))) if line == first + 4
        ));
        // A line that lacks a blank, on its own line, and a wait that
        // says how long in no way.
        let short = "G81 {hole} Z{bottom} F{feed}";
        assert_eq!(
            cycled_fault("G81 {hole} Z{bottom} R{clear} F{feed}", short),
            Some((
                first + 1,
                Fault::Machine(MachineError::Cycle(short.to_string()))
            ))
        );
        assert_eq!(
            cycled_fault("G04 P{seconds}", "G04 P{time}"),
            Some((first, Fault::Machine(MachineError::Dwell)))
        );
    }

    /// The lines of a control that calls its cycles by name, each made
    /// after every move until the call is ended.
    const CALLED: &str = "\
dwell \"G4 F{seconds}\"
cycle_feed \"F{feed}\"
cycle_modal \"MCALL {cycle}\"
cycle_cancel \"MCALL\"
cycle_drill \"CYCLE81({clear},{clear},0,{bottom})\"
cycle_peck \"CYCLE83({clear},{top},{lift},{bottom},,{first},,{peck},0,0,1,1,,,,0,{back})\"
cycle_tap \"CYCLE84({clear},{clear},0,{bottom},,0,3,,{pitch},0,{speed},{speed})\"
";

    #[test]
    fn a_machine_whose_cycles_are_called_by_name_is_read_with_how_they_are() {
        let called = |text: &str| machine(&format!("{MILL}{text}"));
        let cycles = called(CALLED).expect("read").words.cycles.expect("cycles");
        assert_eq!(cycles.feed.as_deref(), Some("F{feed}"));
        assert_eq!(cycles.modal.as_deref(), Some("MCALL {cycle}"));
        assert_eq!(cycles.cancel.as_deref(), Some("MCALL"));
        assert!(cycles.peck.is_some_and(|line| line.starts_with("CYCLE83(")));
        assert!(cycles.tap.is_some_and(|line| line.contains("{pitch}")));
        // Cycles that are each made once, where the tool stands, need no
        // line that ends one.
        let once = CALLED
            .replace("cycle_modal \"MCALL {cycle}\"\n", "")
            .replace("cycle_cancel \"MCALL\"\n", "");
        let cycles = called(&once).expect("read").words.cycles.expect("cycles");
        assert_eq!((cycles.modal, cycles.cancel), (None, None));
        // One made after every move does, and so does one that says
        // where its hole is.
        let fault = |text: &str| called(text).err().map(|e| (e.line, e.fault));
        let first = MILL.lines().count() + 1;
        let last = first + CALLED.lines().count() - 2;
        assert_eq!(
            fault(&CALLED.replace("cycle_cancel \"MCALL\"\n", "")),
            Some((last, Fault::Lacks("cycle_cancel")))
        );
        let placed = once.replace("CYCLE81({clear}", "CYCLE81({hole},{clear}");
        assert_eq!(
            fault(&placed),
            Some((last - 1, Fault::Lacks("cycle_cancel")))
        );
        // Each is said once, and a line that is not sound is refused
        // where it stands.
        assert_eq!(
            fault(&format!("{CALLED}cycle_feed \"F{{feed}}\"\n")),
            Some((last + 2, Fault::Twice("cycle_feed".to_string())))
        );
        let bare = CALLED.replace("MCALL {cycle}", "MCALL");
        assert_eq!(
            fault(&bare),
            Some((
                first + 2,
                Fault::Machine(MachineError::Cycle("MCALL".to_string()))
            ))
        );
        let unfed = once.replace("cycle_feed \"F{feed}\"\n", "");
        assert_eq!(
            fault(&unfed),
            Some((
                first + 1,
                Fault::Machine(MachineError::Cycle(
                    "CYCLE81({clear},{clear},0,{bottom})".to_string()
                ))
            ))
        );
    }

    #[test]
    fn words_for_wear_compensation_may_be_lines_of_their_own_and_name_the_tools_edge() {
        let worn = |text: &str| machine(&format!("{MILL}{ARCS}{text}"));
        let edged = WORN.replace("D{tool}", "D{edge}");
        let wear = worn(&edged).expect("read").words.wear.expect("the words");
        assert_eq!((wear.left.as_str(), wear.alone), ("G41 D{edge}", false));
        let alone = format!("{edged}wear_alone yes\n");
        assert!(
            worn(&alone)
                .expect("read")
                .words
                .wear
                .expect("the words")
                .alone
        );
        let on_moves = format!("{edged}wear_alone no\n");
        assert!(
            !worn(&on_moves)
                .expect("read")
                .words
                .wear
                .expect("the words")
                .alone
        );
        let first = MILL.lines().count() + ARCS.lines().count() + 1;
        let fault = |text: &str| worn(text).err().map(|e| (e.line, e.fault));
        assert!(matches!(
            fault(&format!("{edged}wear_alone maybe\n")),
            Some((line, Fault::Written(_))) if line == first + 4
        ));
        assert!(matches!(
            fault("wear_alone yes\n"),
            Some((_, Fault::Lacks("wear_left")))
        ));
        // A line that readies a tool may say the edge as well.
        let readied = MILL.replace(
            "ready \"{offset}\"",
            "ready \"D{edge}\"\nready \"{offset}\"",
        );
        assert_ne!(readied, MILL);
        let read = machine(&readied).expect("read");
        assert!(read.words.ready.contains(&"D{edge}".to_string()));
    }

    const TIMED: &str = "\
rapid_rate X 30000
rapid_rate Y 30000
rapid_rate Z 20000
rapid_rate A 9000
tool_change_time 6.5
";

    fn timed_fault(from: &str, to: &str) -> Option<(usize, Fault)> {
        assert!(TIMED.contains(from), "{from}");
        machine(&format!("{MILL}{}", TIMED.replacen(from, to, 1)))
            .err()
            .map(|e| (e.line, e.fault))
    }

    #[test]
    fn a_machine_that_says_its_rates_and_its_tool_changes_time_is_read_with_them() {
        let m = machine(&format!("{MILL}{TIMED}")).expect("read");
        let rate = |word: &str, rate: f64| (word.to_string(), rate);
        assert_eq!(
            m.words.rapid_rates,
            [
                rate("X", 30000.0),
                rate("Y", 30000.0),
                rate("Z", 20000.0),
                rate("A", 9000.0)
            ]
        );
        assert_eq!(m.words.tool_change_time, Some(6.5));
        // A machine that says neither is read, and has neither.
        let plain = machine(MILL).expect("read");
        assert!(plain.words.rapid_rates.is_empty());
        assert_eq!(plain.words.tool_change_time, None);
        // Either may be said without the other.
        let rates = machine(&format!(
            "{MILL}{}",
            TIMED.replace("tool_change_time 6.5\n", "")
        ));
        assert_eq!(rates.expect("read").words.tool_change_time, None);
        let change = machine(&format!("{MILL}tool_change_time 0\n")).expect("read");
        assert!(change.words.rapid_rates.is_empty());
        assert_eq!(change.words.tool_change_time, Some(0.0));
    }

    #[test]
    fn a_rate_or_a_tool_changes_time_that_is_not_one_is_refused_with_its_line() {
        let first = MILL.lines().count() + 1;
        let no = |e: MachineError| Fault::Machine(e);
        let rate = |word: &str| no(MachineError::RapidRate(word.to_string()));
        assert!(matches!(
            timed_fault("rapid_rate Y 30000", "rapid_rate Y"),
            Some((line, Fault::Written(_))) if line == first + 1
        ));
        assert!(matches!(
            timed_fault("rapid_rate Y 30000", "rapid_rate Y fast"),
            Some((line, Fault::Written(_))) if line == first + 1
        ));
        assert_eq!(
            timed_fault("rapid_rate Z 20000", "rapid_rate Z 0"),
            Some((first + 2, rate("Z")))
        );
        assert_eq!(
            timed_fault("rapid_rate A 9000", "rapid_rate A 9000\nrapid_rate X 100"),
            Some((first + 4, rate("X")))
        );
        assert_eq!(
            timed_fault("rapid_rate A 9000", "rapid_rate B 9000"),
            Some((first + 3, rate("B")))
        );
        // A rate for some joints and not for all: the fault names the
        // joint without one, at the file's end.
        let last = MILL.lines().count() + TIMED.lines().count() - 1;
        assert_eq!(
            timed_fault("rapid_rate Y 30000\n", ""),
            Some((last, rate("Y")))
        );
        assert_eq!(
            timed_fault("tool_change_time 6.5", "tool_change_time -1"),
            Some((first + 4, no(MachineError::ToolChangeTime)))
        );
        assert_eq!(
            timed_fault(
                "tool_change_time 6.5",
                "tool_change_time 6.5\ntool_change_time 6.5"
            ),
            Some((first + 5, Fault::Twice("tool_change_time".to_string())))
        );
        assert!(matches!(
            timed_fault("tool_change_time 6.5", "tool_change_time soon"),
            Some((line, Fault::Written(_))) if line == first + 4
        ));
    }

    #[test]
    fn a_machine_that_says_how_fast_joints_gain_speed_is_read_with_that() {
        let gains = "rapid_acceleration X 19613.3\nrapid_acceleration Z 9806.65\n";
        let m = machine(&format!("{MILL}{TIMED}{gains}")).expect("read");
        assert_eq!(
            m.words.rapid_accelerations,
            [("X".to_string(), 19613.3), ("Z".to_string(), 9806.65)]
        );
        // A machine that says none has none.
        let plain = machine(&format!("{MILL}{TIMED}")).expect("read");
        assert!(plain.words.rapid_accelerations.is_empty());
        // One that is not written as one, is of no joint, is said twice,
        // is not above nothing or stands with no rates is refused with
        // its line.
        let first = MILL.lines().count() + TIMED.lines().count() + 1;
        let fault = |gains: &str| {
            machine(&format!("{MILL}{TIMED}{gains}"))
                .err()
                .map(|e| (e.line, e.fault))
        };
        let no = |word: &str| Fault::Machine(MachineError::RapidAcceleration(word.to_string()));
        assert!(matches!(
            fault("rapid_acceleration X\n"),
            Some((line, Fault::Written(_))) if line == first
        ));
        assert!(matches!(
            fault("rapid_acceleration X quick\n"),
            Some((line, Fault::Written(_))) if line == first
        ));
        assert_eq!(fault("rapid_acceleration B 100\n"), Some((first, no("B"))));
        assert_eq!(
            fault("rapid_acceleration X 100\nrapid_acceleration Y 0\n"),
            Some((first + 1, no("Y")))
        );
        assert_eq!(
            fault("rapid_acceleration X 100\nrapid_acceleration X 100\n"),
            Some((first + 1, no("X")))
        );
        let bare = machine(&format!("{MILL}rapid_acceleration X 100\n")).err();
        assert_eq!(
            bare.map(|e| (e.line, e.fault)),
            Some((MILL.lines().count() + 1, no("X")))
        );
    }

    #[test]
    fn a_machine_given_cuts_while_the_part_turns_is_read_into_how() {
        let m = machine(&format!("{MILL}{TURNING}")).expect("read");
        assert_eq!(
            m.words.turning,
            Some(Turning {
                inverse_time: "G93".to_string(),
                per_minute: "G94".to_string(),
                within: 0.005,
                rates: vec![("A".to_string(), 3600.0)],
            })
        );
        // A most rate may be left out.
        let unrated = machine(&format!(
            "{MILL}{}",
            TURNING.replace("turn_rate A 3600\n", "")
        ));
        assert_eq!(
            unrated.expect("read").words.turning.map(|t| t.rates),
            Some(Vec::new())
        );
        assert_eq!(machine(MILL).expect("read").words.turning, None);
    }

    #[test]
    fn what_is_said_of_cuts_while_the_part_turns_and_is_not_how_is_refused_with_its_line() {
        assert_eq!(turning_fault("turn_within", "turn_within"), None);
        for word in ["inverse_time", "per_minute", "turn_within"] {
            let line = TURNING
                .lines()
                .find(|l| l.starts_with(word))
                .expect("a line");
            assert_eq!(
                turning_fault(&format!("{line}\n"), ""),
                Some((27, Fault::Lacks(word))),
            );
        }
        assert_eq!(
            turning_fault("per_minute G94", "per_minute G94\nper_minute G94"),
            Some((27, Fault::Twice("per_minute".to_string())))
        );
        assert!(matches!(
            turning_fault("turn_rate A 3600", "turn_rate A"),
            Some((28, Fault::Written(_)))
        ));
        let no = |e: MachineError| Fault::Machine(e);
        assert_eq!(
            turning_fault("turn_within 0.005", "turn_within 0"),
            Some((27, no(MachineError::TurnWithin)))
        );
        assert_eq!(
            turning_fault("turn_rate A 3600", "turn_rate A 3600\nturn_rate X 100"),
            Some((29, no(MachineError::TurnRate("X".to_string()))))
        );
        assert_eq!(
            turning_fault("inverse_time G93", "inverse_time G01"),
            Some((
                28,
                no(MachineError::Words("G01".to_string(), "G01".to_string()))
            ))
        );
    }

    #[test]
    fn a_machine_that_takes_arcs_is_read_into_how_it_takes_them() {
        let m = machine(&format!("{MILL}{ARCS}")).expect("read");
        let arcs = m.words.arcs.expect("arcs");
        assert_eq!(
            (arcs.clockwise.as_str(), arcs.counter.as_str()),
            ("G02", "G03")
        );
        assert_eq!(
            (arcs.within, arcs.largest, arcs.helix),
            (0.002, 180.0, true)
        );
        let word = |w: &str| w.to_string();
        assert_eq!(
            arcs.planes,
            vec![
                ArcPlane {
                    slides: [word("X"), word("Y")],
                    select: Some(word("G17")),
                    centre: Centre::FromStart([word("I"), word("J")]),
                },
                ArcPlane {
                    slides: [word("Z"), word("X")],
                    select: Some(word("G18")),
                    centre: Centre::FromStart([word("K"), word("I")]),
                },
            ]
        );
        // A helix is taken only where the file says so, and one plane
        // needs no line to choose it.
        let one = ARCS
            .replace("arc_helix yes\n", "")
            .replace("arc_plane Z X Centre(words=K I, select=G18)\n", "")
            .replace(", select=G17", "");
        let arcs = machine(&format!("{MILL}{one}"))
            .expect("read")
            .words
            .arcs
            .expect("arcs");
        assert!(!arcs.helix);
        assert_eq!(arcs.planes[0].select, None);
        // How far apart an arc's ends may be is left unsaid or said once.
        assert_eq!(arcs.ends, None);
        let said = ARCS.replacen("arc_largest", "arc_ends 0.001\narc_largest", 1);
        let arcs = machine(&format!("{MILL}{said}"))
            .expect("read")
            .words
            .arcs
            .expect("arcs");
        assert_eq!(arcs.ends, Some(0.001));
    }

    #[test]
    fn what_is_said_of_arcs_and_is_not_how_a_machine_takes_them_is_refused_with_its_line() {
        assert_eq!(arc_fault("arc_within", "arc_within"), None);
        // What a machine needs to take arcs is all there or none of it.
        for word in ["arc_clockwise", "arc_counter", "arc_within", "arc_largest"] {
            let line = ARCS.lines().find(|l| l.starts_with(word)).expect("a line");
            assert_eq!(
                arc_fault(&format!("{line}\n"), ""),
                Some((30, Fault::Lacks(word))),
            );
        }
        assert_eq!(
            arc_fault(
                "arc_plane X Y Centre(words=I J, select=G17)\narc_plane Z X Centre(words=K I, select=G18)\n",
                ""
            ),
            Some((29, Fault::Lacks("arc_plane")))
        );
        assert_eq!(
            arc_fault("arc_counter G03", "arc_counter G03\narc_counter G3"),
            Some((27, Fault::Twice("arc_counter".to_string())))
        );
        assert!(matches!(
            arc_fault("arc_clockwise G02", "arc_clockwise G02 G2"),
            Some((25, Fault::Written(_)))
        ));
        assert!(matches!(
            arc_fault("arc_within 0.002", "arc_within tight"),
            Some((27, Fault::Written(_)))
        ));
        assert!(matches!(
            arc_fault("arc_largest 180", "arc_largest"),
            Some((28, Fault::Written(_)))
        ));
        assert!(matches!(
            arc_fault("arc_helix yes", "arc_helix maybe"),
            Some((29, Fault::Written(_)))
        ));
        assert!(matches!(
            arc_fault("arc_plane X Y Centre", "arc_plane X Y Radius"),
            Some((30, Fault::Written(_)))
        ));
        assert!(matches!(
            arc_fault("arc_plane X Y Centre", "arc_plane X Centre"),
            Some((30, Fault::Written(_)))
        ));
        assert_eq!(
            arc_fault("words=I J, select=G17", "select=G17"),
            Some((30, Fault::Missing("words")))
        );
        assert_eq!(
            arc_fault("words=I J,", "words=I,"),
            Some((30, Fault::Value("words")))
        );
        assert_eq!(
            arc_fault("select=G18", "select=G18, radius=R"),
            Some((31, Fault::Field("radius".to_string())))
        );
        // What reads and is no way to take arcs is on its own line.
        let no = |e: MachineError| Fault::Machine(e);
        assert_eq!(
            arc_fault("arc_within 0.002", "arc_within 0"),
            Some((27, no(MachineError::ArcWithin)))
        );
        assert_eq!(
            arc_fault("arc_within 0.002", "arc_within 0.002\narc_ends -1"),
            Some((28, no(MachineError::ArcEnds)))
        );
        assert_eq!(
            arc_fault("arc_largest 180", "arc_largest 400"),
            Some((28, no(MachineError::ArcLargest)))
        );
        let plane = |a: &str, b: &str| no(MachineError::ArcPlane(a.to_string(), b.to_string()));
        assert_eq!(
            arc_fault("arc_plane Z X", "arc_plane A X"),
            Some((31, plane("A", "X")))
        );
        assert_eq!(
            arc_fault("arc_plane Z X", "arc_plane Y X"),
            Some((31, plane("Y", "X")))
        );
        assert_eq!(
            arc_fault(", select=G17", ""),
            Some((30, no(MachineError::ArcPlanes)))
        );
        let words = |a: &str, b: &str| no(MachineError::Words(a.to_string(), b.to_string()));
        assert_eq!(
            arc_fault("arc_counter G03", "arc_counter G02"),
            Some((31, words("G02", "G02")))
        );
        assert_eq!(
            arc_fault("words=K I", "words=K X"),
            Some((31, words("X", "X")))
        );
    }

    /// The mill with a control that is told the unit of its program.
    fn told() -> String {
        MILL.replacen(
            "decimals 3",
            "writes inch(word=G20, decimals=4)\nwrites mm(word=G21, decimals=3)",
            1,
        )
        .replacen("start \"%\"", "start \"%\"\nstart \"{units}\"", 1)
    }

    #[test]
    fn the_units_a_machines_programs_may_be_written_in_are_read_in_their_order() {
        let m = machine(&told()).expect("read");
        let writes = |unit, word: &str, decimals| Writes {
            unit,
            word: word.to_string(),
            decimals,
            speed_decimals: None,
            feed_decimals: None,
        };
        assert_eq!(
            m.words.writes,
            vec![writes(Unit::Inch, "G20", 4), writes(Unit::Mm, "G21", 3)]
        );
        assert_eq!(m.words.start, vec!["%", "{units}", "G90 G17"]);
        assert!(machine(MILL).expect("read").words.writes.is_empty());

        let fault = |from: &str, to: &str| {
            let text = told();
            assert!(text.contains(from), "{from}");
            let changed = text.replacen(from, to, 1);
            // The line the change is on, from one.
            let line = text[..text.find(from).expect("found")]
                .matches('\n')
                .count()
                + 1;
            machine(&changed)
                .err()
                .map(|e| (e.line + 1 - line, e.fault))
        };
        assert_eq!(fault("writes inch", "writes inch"), None);
        assert!(matches!(
            fault("writes inch(", "writes yard("),
            Some((1, Fault::Written(_)))
        ));
        assert!(matches!(
            fault("writes inch(word=G20, decimals=4)", "writes inch"),
            Some((1, Fault::Written(_)))
        ));
        assert_eq!(fault("word=G20, ", ""), Some((1, Fault::Missing("word"))));
        assert_eq!(
            fault("word=G20", "word=G 20"),
            Some((1, Fault::Value("word")))
        );
        assert_eq!(
            fault(", decimals=4", ""),
            Some((1, Fault::Missing("decimals")))
        );
        assert_eq!(
            fault("decimals=4", "decimals=4.5"),
            Some((1, Fault::Value("decimals")))
        );
        assert_eq!(
            fault("decimals=4", "decimals=4, angle_decimals=2"),
            Some((1, Fault::Field("angle_decimals".to_string())))
        );
        assert_eq!(
            fault("decimals=4", "decimals=4, speed_decimals=x"),
            Some((1, Fault::Value("speed_decimals")))
        );
        assert_eq!(
            fault("decimals=4", "decimals=4, feed_decimals=-1"),
            Some((1, Fault::Value("feed_decimals")))
        );
        assert!(matches!(
            fault("decimals=4", "decimals=4, feed_decimals=12"),
            Some((_, Fault::Machine(MachineError::Decimals)))
        ));
        // The decimal places are said by each unit or by `decimals`, not
        // by both.
        assert_eq!(
            fault("writes inch", "decimals 3\nwrites inch"),
            Some((2, Fault::Twice("decimals".to_string())))
        );
        // What reads and cannot be written with is on the last of the
        // lines.
        let units = Some((2, Fault::Machine(MachineError::Units)));
        assert_eq!(fault("writes inch(word=G20", "writes inch(word=G21"), units);
        assert_eq!(fault("writes inch(word=G20", "writes mm(word=G20"), units);
        let unheld = told().replacen("start \"{units}\"\n", "", 1);
        assert_eq!(
            machine(&unheld).err().map(|e| e.fault),
            Some(Fault::Machine(MachineError::Units))
        );
        // Where the word goes is no line of a machine that states none.
        let unstated = MILL.replacen("start \"%\"", "start \"{units}\"", 1);
        assert_eq!(
            machine(&unstated).err().map(|e| e.fault),
            Some(Fault::Machine(MachineError::Blank("{units}".to_string())))
        );
    }

    #[test]
    fn the_lines_that_stop_for_the_part_to_be_moved_are_read_in_their_order() {
        let stops = "stop \"M05\"\nsetup_change \"M00 (move the part)\"\nsetup_change \"M01\"";
        let m = machine(&MILL.replacen("stop \"M05\"", stops, 1)).expect("read");
        assert_eq!(m.words.setup_change, vec!["M00 (move the part)", "M01"]);
        assert!(matches!(
            fault("stop \"M05\"", "stop \"M05\"\nsetup_change M00"),
            Some((24, Fault::Written(_)))
        ));
        assert_eq!(
            fault("stop \"M05\"", "stop \"M05\"\nsetup_change \"M30\""),
            Some((
                25,
                Fault::Machine(MachineError::SetupChange("M30".to_string()))
            ))
        );
    }

    #[test]
    fn what_is_not_a_machine_is_refused_with_its_line() {
        assert_eq!(fault("units mm", "units mm"), None);
        assert_eq!(fault("units mm\n", ""), Some((23, Fault::Lacks("units"))));
        assert_eq!(
            fault("decimals 3\n", ""),
            Some((23, Fault::Lacks("decimals")))
        );
        assert_eq!(
            fault("spindle 0 0 2\n", ""),
            Some((23, Fault::Lacks("spindle")))
        );
        assert_eq!(
            fault("spindle 0 0 2", "spindle 0 0 0"),
            Some((4, Fault::Direction("spindle")))
        );
        assert!(matches!(
            fault("spindle 0 0 2", "spindle up"),
            Some((4, Fault::Written(_)))
        ));
        assert_eq!(
            fault("carries=part", "carries=both"),
            Some((9, Fault::Value("carries")))
        );
        assert_eq!(
            fault(" through=0 200 -300,", ""),
            Some((9, Fault::Missing("through")))
        );
        assert_eq!(
            fault("min=0, max=400", "min=0, max=400, home=0"),
            Some((7, Fault::Field("home".to_string())))
        );
        assert!(matches!(
            fault("joint Z Linear", "joint Z Screw"),
            Some((8, Fault::Written(_)))
        ));
        assert_eq!(
            fault("rapid G00", "rapid G00\nrapid G0"),
            Some((13, Fault::Twice("rapid".to_string())))
        );
        assert!(matches!(
            fault("stop \"M05\"", "stop M05"),
            Some((23, Fault::Written(_)))
        ));
        assert_eq!(
            fault("end \"M30\"", "finish \"M30\""),
            Some((24, Fault::Line("finish".to_string())))
        );
    }

    #[test]
    fn what_reads_and_is_no_machine_is_refused() {
        // A joint's own fault is on its line.
        assert_eq!(
            fault("min=-400, max=0", "min=0, max=-400"),
            Some((8, Fault::Machine(MachineError::Joint("Z".to_string()))))
        );
        assert_eq!(
            fault("axis=1 0 0", "axis=0 0 1"),
            Some((9, Fault::Machine(MachineError::Rotary("A".to_string()))))
        );
        assert_eq!(
            fault(
                "joint Y Linear(carries=tool, direction=0 3 0, min=0, max=400)\n",
                ""
            ),
            Some((23, Fault::Machine(MachineError::Chain)))
        );
        assert_eq!(
            fault("ready \"{offset}\"\n", ""),
            Some((23, Fault::Machine(MachineError::Missing("offset"))))
        );
        assert_eq!(
            fault("decimals 3", "decimals 12"),
            Some((24, Fault::Machine(MachineError::Decimals)))
        );
    }

    #[test]
    fn a_speed_and_a_feed_may_state_places_of_their_own() {
        let m = machine(MILL).expect("read");
        assert_eq!(
            (m.words.speed_decimals, m.words.feed_decimals),
            (None, None)
        );
        let own = MILL.replacen(
            "decimals 3",
            "decimals 3\nspeed_decimals 0\nfeed_decimals 1",
            1,
        );
        let m = machine(&own).expect("read");
        assert_eq!(
            (
                m.words.decimals,
                m.words.speed_decimals,
                m.words.feed_decimals
            ),
            (3, Some(0), Some(1))
        );
        assert!(matches!(
            fault("decimals 3", "decimals 3\nspeed_decimals 0.5"),
            Some((12, Fault::Written(_)))
        ));
        assert_eq!(
            fault("decimals 3", "decimals 3\nfeed_decimals 1\nfeed_decimals 2"),
            Some((13, Fault::Twice("feed_decimals".to_string())))
        );
        assert_eq!(
            fault("decimals 3", "decimals 3\nspeed_decimals 10"),
            Some((25, Fault::Machine(MachineError::Decimals)))
        );
        // A unit's line states them for the unit, on a machine that
        // states its units, and they are said nowhere else there.
        let units = told().replacen(
            "writes mm(word=G21, decimals=3)",
            "writes mm(word=G21, decimals=3, speed_decimals=0, feed_decimals=1)",
            1,
        );
        let m = machine(&units).expect("read");
        let [inch, mm] = &m.words.writes[..] else {
            panic!("two units")
        };
        assert_eq!((inch.speed_decimals, inch.feed_decimals), (None, None));
        assert_eq!((mm.speed_decimals, mm.feed_decimals), (Some(0), Some(1)));
        let both = told().replacen("rapid G00", "speed_decimals 0\nrapid G00", 1);
        let line = both
            .lines()
            .position(|l| l == "speed_decimals 0")
            .expect("there")
            + 1;
        assert!(matches!(
            machine(&both).err().map(|e| (e.line, e.fault)),
            Some((at, Fault::Written(_))) if at == line
        ));
    }

    #[test]
    fn a_joint_that_turns_may_be_where_every_program_ends() {
        let m = machine(MILL).expect("read");
        assert!(m.words.end_at.is_empty());
        let ends = MILL.replacen("end \"M30\"", "end_at A -90\nend \"M30\"", 1);
        let m = machine(&ends).expect("read");
        assert_eq!(m.words.end_at, vec![("A".to_string(), -90.0)]);
        let at = |line: &str| {
            machine(&MILL.replacen("end \"M30\"", &format!("{line}\nend \"M30\""), 1))
                .err()
                .map(|e| (e.line, e.fault))
        };
        assert!(matches!(at("end_at A"), Some((24, Fault::Written(_)))));
        assert!(matches!(
            at("end_at A level"),
            Some((24, Fault::Written(_)))
        ));
        assert!(matches!(
            at("end_at A 0 B 0"),
            Some((24, Fault::Written(_)))
        ));
        let refused = |word: &str| Fault::Machine(MachineError::EndAt(word.to_string()));
        assert_eq!(at("end_at X 0"), Some((24, refused("X"))));
        assert_eq!(at("end_at A 150"), Some((24, refused("A"))));
        assert_eq!(at("end_at A 0\nend_at A 10"), Some((25, refused("A"))));
        // A line that moves the table among the lines that end a program
        // is still refused: the table is moved by `end_at`.
        assert_eq!(
            at("end \"G00 A0\""),
            Some((
                25,
                Fault::Machine(MachineError::LineMoves("G00 A0".to_string()))
            ))
        );
    }

    #[test]
    fn where_the_slides_stand_while_the_part_turns_is_read_a_slide_to_a_line() {
        let m = machine(MILL).expect("read");
        assert!(m.words.orbit_at.is_empty());
        let stated =
            |lines: &str| MILL.replacen("end \"M30\"", &format!("{lines}\nend \"M30\""), 1);
        let m = machine(&stated("orbit_at Z 0\norbit_at X 250")).expect("read");
        assert_eq!(
            m.words.orbit_at,
            vec![("Z".to_string(), 0.0), ("X".to_string(), 250.0)]
        );
        let at = |lines: &str| machine(&stated(lines)).err().map(|e| (e.line, e.fault));
        assert!(matches!(at("orbit_at Z"), Some((24, Fault::Written(_)))));
        assert!(matches!(
            at("orbit_at Z 0 X 0"),
            Some((24, Fault::Written(_)))
        ));
        let refused = |word: &str| Fault::Machine(MachineError::OrbitAt(word.to_string()));
        assert_eq!(at("orbit_at A 0"), Some((24, refused("A"))));
        assert_eq!(at("orbit_at Z 1"), Some((24, refused("Z"))));
        assert_eq!(at("orbit_at Z 0\norbit_at Z -10"), Some((25, refused("Z"))));
        assert_eq!(
            refused("Z").to_string(),
            "Z may stand at a value while the part turns only if Z is a slide, named once, and the value is within its limits"
        );
    }

    #[test]
    fn the_lines_that_clamp_and_release_a_brake_are_read_in_their_order() {
        assert!(machine(MILL).expect("read").words.brakes.is_empty());
        let braked = MILL.replacen(
            "stop \"M05\"",
            "clamp A \"M10\"\nrelease A \"M11\"\nrelease A \"(free A)\"\nstop \"M05\"",
            1,
        );
        let m = machine(&braked).expect("read");
        assert_eq!(
            m.words.brakes,
            vec![Brake {
                joint: "A".to_string(),
                clamp: vec!["M10".to_string()],
                release: vec!["M11".to_string(), "(free A)".to_string()],
            }]
        );
        let at = |lines: &str| {
            machine(&MILL.replacen("stop \"M05\"", &format!("{lines}\nstop \"M05\""), 1))
                .err()
                .map(|e| (e.line, e.fault))
        };
        assert!(matches!(at("clamp \"M10\""), Some((23, Fault::Written(_)))));
        assert!(matches!(at("clamp A M10"), Some((23, Fault::Written(_)))));
        assert!(matches!(
            at("clamp A(line=M10)"),
            Some((23, Fault::Written(_)))
        ));
        let refused = |word: &str| Fault::Machine(MachineError::Brake(word.to_string()));
        // Both kinds of line are stated, for a joint that turns, and one.
        assert_eq!(at("clamp A \"M10\""), Some((23, refused("A"))));
        assert_eq!(at("release A \"M11\""), Some((23, refused("A"))));
        assert_eq!(
            at("clamp X \"M10\"\nrelease X \"M11\""),
            Some((23, refused("X")))
        );
        assert_eq!(
            at("clamp A \"M10\"\nrelease A \"M11\"\nclamp B \"M12\"\nrelease B \"M13\""),
            Some((25, refused("B")))
        );
        // A line that is the first of another kind could be read two ways.
        let two = |line: &str| Fault::Machine(MachineError::BrakeLine(line.to_string()));
        assert_eq!(
            at("clamp A \"M10\"\nrelease A \"M10\""),
            Some((23, two("M10")))
        );
        assert_eq!(
            at("clamp A \"M05\"\nrelease A \"M11\""),
            Some((23, two("M05")))
        );
        assert_eq!(
            at("clamp A \"M10\"\nrelease A \"G00 A0\""),
            Some((
                26,
                Fault::Machine(MachineError::LineMoves("G00 A0".to_string()))
            ))
        );
    }

    #[test]
    fn how_a_comment_is_written_is_read_or_refused_with_its_line() {
        // A machine that says nothing of comments writes none.
        let plain = machine(MILL).expect("read");
        assert_eq!(plain.words.comment, None);
        let said = |lines: &str| machine(&format!("{MILL}{lines}\n"));
        let m = said("comment \"({text})\"").expect("read");
        assert_eq!(
            m.words.comment,
            Some(Comment {
                opens: "(".to_string(),
                closes: ")".to_string(),
                longest: None,
                capitals: false,
                marks: None,
            })
        );
        let m = said(
            "comment \"; {text}\"\ncomment_longest 40\ncomment_capitals yes\ncomment_marks \". - _ #\"",
        )
        .expect("read");
        assert_eq!(
            m.words.comment,
            Some(Comment {
                opens: "; ".to_string(),
                closes: String::new(),
                longest: Some(40),
                capitals: true,
                marks: Some(".-_#".to_string()),
            })
        );
        let at = |lines: &str| said(lines).err().map(|e| (e.line, e.fault));
        let way = Fault::Written("comment \"({text})\"");
        for unread in [
            "comment text",
            "comment \"()\"",
            "comment \"({text}{text})\"",
            "comment \"({says})\"",
        ] {
            assert_eq!(at(unread), Some((25, way.clone())), "{unread}");
        }
        assert_eq!(
            at("comment \"({text})\"\ncomment \"[{text}]\""),
            Some((26, Fault::Twice("comment".to_string())))
        );
        assert_eq!(
            at("comment \"({text})\"\ncomment_capitals maybe"),
            Some((
                26,
                Fault::Written("comment_capitals yes or comment_capitals no")
            ))
        );
        assert_eq!(
            at("comment \"({text})\"\ncomment_longest many"),
            Some((26, Fault::Written("comment_longest 60")))
        );
        // How long, in capitals or with which marks is said of a comment
        // that is said.
        for alone in [
            "comment_longest 40",
            "comment_capitals yes",
            "comment_marks \".\"",
        ] {
            assert_eq!(at(alone), Some((25, Fault::Lacks("comment"))), "{alone}");
        }
        // Nothing begins it, or its longest line has no room.
        let unsound = Fault::Machine(MachineError::Comment);
        assert_eq!(at("comment \"{text})\""), Some((25, unsound.clone())));
        assert_eq!(
            at("comment \"({text})\"\ncomment_longest 2"),
            Some((26, unsound))
        );
        // A line the program holds would be left out as a comment.
        assert_eq!(
            at("comment \"({text})\"\nstart \"(BY HAND)\""),
            Some((
                26,
                Fault::Machine(MachineError::CommentLine("(BY HAND)".to_string()))
            ))
        );
    }

    #[test]
    fn a_machine_keeps_the_fingerprint_of_its_text_however_its_lines_end() {
        let m = machine(MILL).expect("read");
        assert_eq!(m.fingerprint, Some(fingerprint(MILL)));
        let ended = machine(&MILL.replace('\n', "\r\n")).expect("read");
        assert_eq!(ended.fingerprint, m.fingerprint);
        let other = machine(&MILL.replace("max=500", "max=600")).expect("read");
        assert_ne!(other.fingerprint, m.fingerprint);
    }
}
