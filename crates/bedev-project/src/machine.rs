//! Reading a machine's text into a [`Machine`].
//!
//! The file holds what a [`Machine`] holds: the spindle's direction, the
//! joints from the base outward, and the control's words. A line of a
//! program is written one to a statement, in quotes, in the order the
//! program has them.

use bedev_machine::{Carried, Joint, Machine, MachineError, Words};
use bedev_math::{P3, V3};

use crate::text::{numbers, statements, Statement};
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

/// Reads a machine's text.
pub fn machine(text: &str) -> Result<Machine, ProjectError> {
    let mut units = false;
    let mut spindle = None;
    let mut joints: Vec<(usize, Joint)> = Vec::new();
    let (mut decimals, mut rapid, mut feed, mut feed_rate) = (None, None, None, None);
    let mut offsets: Option<Vec<String>> = None;
    let (mut start, mut ready, mut coolant, mut stop, mut end) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for mut s in statements(text)? {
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
            "stop" => program_line(&mut stop, &s, "stop \"line\"")?,
            "end" => program_line(&mut end, &s, "end \"line\"")?,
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
    let decimals = decimals.ok_or_else(|| lacks("decimals"))?;
    let Ok(decimals) = decimals.parse::<usize>() else {
        return Err(ProjectError {
            line: last,
            fault: Fault::Machine(MachineError::Decimals),
        });
    };
    let lines: Vec<usize> = joints.iter().map(|(line, _)| *line).collect();
    let machine = Machine {
        joints: joints.into_iter().map(|(_, joint)| joint).collect(),
        spindle: spindle.ok_or_else(|| lacks("spindle"))?,
        words: Words {
            decimals,
            rapid: rapid.ok_or_else(|| lacks("rapid"))?,
            feed: feed.ok_or_else(|| lacks("feed"))?,
            feed_rate: feed_rate.ok_or_else(|| lacks("feed_rate"))?,
            offsets: offsets.ok_or_else(|| lacks("offsets"))?,
            start,
            ready,
            coolant,
            stop,
            end,
        },
    };
    if let Err(e) = machine.check() {
        // A fault of one joint is on that joint's line.
        let line = match &e {
            MachineError::Joint(word) | MachineError::Rotary(word) => machine
                .joints
                .iter()
                .position(|j| j.word() == word)
                .map_or(last, |at| lines[at]),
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
        assert_eq!((m.words.stop.len(), m.words.end.len()), (1, 1));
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
}
