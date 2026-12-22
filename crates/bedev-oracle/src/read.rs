//! Reads a program the previous engine wrote into legs between poses.
//!
//! The previous engine wrote one dialect for a three-axis mill, so every
//! pose read here has its axis along +Z of the program's frame. The reader
//! knows exactly the words that dialect used and refuses any other, so a
//! program it does not fully understand is never half read.

use std::fmt;

use bedev_math::{Portable, P3, V3};
use bedev_path::Pose;

/// The farthest a chord may stand from the arc it replaces, in millimetres.
pub const ARC_CHORD: f64 = 0.001;

/// How far an arc's two ends may differ in distance from its centre, in
/// millimetres. The programs carry three decimals, so the ends of a true
/// arc disagree by a little.
const ARC_ENDS: f64 = 0.01;

const INCH: f64 = 25.4;

/// One straight move of the tool tip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Leg {
    pub from: Pose,
    pub to: Pose,
    /// The feed in millimetres a minute when the move cuts. `None` when it
    /// repositions.
    pub feed: Option<f64>,
}

impl Leg {
    pub fn length(&self) -> f64 {
        (self.to.tip - self.from.tip).length()
    }
}

/// The legs of one operation, as the program marked it.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// The operation's title from the program's comment. Empty when the
    /// program gave none.
    pub title: String,
    /// The tool number in the spindle.
    pub tool: u32,
    /// The work offset word in force, `G54` for example.
    pub offset: String,
    pub legs: Vec<Leg>,
    /// How many of the cutting legs were written for the control to offset
    /// by the tool's radius. Their poses are the programmed edge, not where
    /// the tool's centre went.
    pub compensated: usize,
}

/// A whole program, in the order it runs.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Program {
    pub sections: Vec<Section>,
}

impl Program {
    pub fn legs(&self) -> impl Iterator<Item = &Leg> {
        self.sections.iter().flat_map(|s| s.legs.iter())
    }
}

/// Why a program could not be read.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadError {
    /// The line, counted from one.
    pub line: usize,
    pub fault: Fault,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Fault {
    /// A word the previous engine's dialect did not use, or one that is
    /// not a letter and a number.
    Word(String),
    /// A comment or a remark that opens and never closes.
    OpenComment,
    /// A move before any of G00, G01, G02 or G03.
    NoMotionWord,
    /// A cutting move before any feed.
    NoFeed,
    /// A tool change that names no tool.
    NoTool,
    /// A move before any tool is in the spindle.
    NoToolYet,
    /// `G54.1` without its `P` number.
    NoOffsetNumber,
    /// An arc without `I` and `J`.
    NoCentre,
    /// An arc from a position the program has not yet given.
    ArcFromNowhere,
    /// An arc whose ends are not the same distance from its centre.
    ArcEnds { start: f64, end: f64 },
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: ", self.line)?;
        match &self.fault {
            Fault::Word(w) => write!(f, "`{w}` is not a word this reader knows"),
            Fault::OpenComment => write!(f, "a comment or a remark opens and never closes"),
            Fault::NoMotionWord => write!(f, "a move before any motion word"),
            Fault::NoFeed => write!(f, "a cutting move before any feed"),
            Fault::NoTool => write!(f, "a tool change that names no tool"),
            Fault::NoToolYet => write!(f, "a move before any tool is in the spindle"),
            Fault::NoOffsetNumber => write!(f, "G54.1 without its P number"),
            Fault::NoCentre => write!(f, "an arc without I and J"),
            Fault::ArcFromNowhere => write!(f, "an arc from a position not yet given"),
            Fault::ArcEnds { start, end } => write!(
                f,
                "an arc that starts {start:.3} from its centre and ends {end:.3} from it"
            ),
        }
    }
}

impl std::error::Error for ReadError {}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Rapid,
    Line,
    Clockwise,
    Counter,
}

/// What one line said, before any of it takes effect.
#[derive(Default)]
struct Line {
    title: Option<String>,
    mode: Option<Mode>,
    scale: Option<f64>,
    compensate: Option<bool>,
    offset: Option<String>,
    extended_offset: bool,
    tool_change: bool,
    tool: Option<u32>,
    x: Option<f64>,
    y: Option<f64>,
    z: Option<f64>,
    i: Option<f64>,
    j: Option<f64>,
    f: Option<f64>,
    p: Option<f64>,
}

/// The state a program carries from line to line.
struct Reader {
    program: Program,
    mode: Option<Mode>,
    scale: f64,
    compensate: bool,
    offset: String,
    tool: Option<u32>,
    title: String,
    /// The next leg opens a new section.
    fresh: bool,
    feed: Option<f64>,
    at: [Option<f64>; 3],
}

impl Program {
    /// Read a program. The whole text is read or none of it.
    pub fn read(text: &str) -> Result<Program, ReadError> {
        let mut r = Reader {
            program: Program::default(),
            mode: None,
            scale: 1.0,
            compensate: false,
            offset: "G54".to_string(),
            tool: None,
            title: String::new(),
            fresh: true,
            feed: None,
            at: [None; 3],
        };
        for (n, raw) in text.lines().enumerate() {
            let fail = |fault| ReadError { line: n + 1, fault };
            let line = words(raw).map_err(fail)?;
            r.apply(line).map_err(fail)?;
        }
        Ok(r.program)
    }
}

/// Split one line into what it says.
fn words(raw: &str) -> Result<Line, Fault> {
    let mut line = Line::default();
    let mut rest = raw.trim();
    if rest == "%" {
        return Ok(line);
    }
    let mut code = String::new();
    while let Some(open) = rest.find('(') {
        code.push_str(&rest[..open]);
        // The dialect's comments hold brackets of their own, so a comment
        // ends where its opening bracket is matched.
        let mut depth = 0usize;
        let mut close = None;
        for (at, c) in rest[open..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                close = Some(open + at);
                break;
            }
        }
        let close = close.ok_or(Fault::OpenComment)?;
        let comment = rest[open + 1..close].trim();
        if let Some(title) = comment
            .strip_prefix("---")
            .and_then(|c| c.strip_suffix("---"))
        {
            line.title = Some(title.trim().to_string());
        }
        code.push(' ');
        rest = &rest[close + 1..];
    }
    code.push_str(rest);

    // The dialect also sets a remark in square brackets after a title.
    while let Some(open) = code.find('[') {
        let close = code[open..].find(']').ok_or(Fault::OpenComment)? + open;
        let remark: String = code.drain(open..=close).collect();
        if let Some(title) = &mut line.title {
            title.push(' ');
            title.push_str(&remark);
        }
    }

    for word in code.split_whitespace() {
        let bad = || Fault::Word(word.to_string());
        let letter = word.chars().next().ok_or_else(bad)?;
        let digits = &word[letter.len_utf8()..];
        let value: f64 = digits.parse().map_err(|_| bad())?;
        if !value.is_finite() {
            return Err(bad());
        }
        let whole = || -> Result<u32, Fault> {
            if value >= 0.0 && value.fract() == 0.0 && value <= f64::from(u32::MAX) {
                Ok(value as u32)
            } else {
                Err(bad())
            }
        };
        match letter {
            'G' if ((value * 10.0).round() - value * 10.0).abs() > 1e-6 => return Err(bad()),
            'G' => match (value * 10.0).round() as i64 {
                0 => line.mode = Some(Mode::Rapid),
                10 => line.mode = Some(Mode::Line),
                20 => line.mode = Some(Mode::Clockwise),
                30 => line.mode = Some(Mode::Counter),
                200 => line.scale = Some(INCH),
                210 => line.scale = Some(1.0),
                400 => line.compensate = Some(false),
                410 | 420 => line.compensate = Some(true),
                540 | 550 | 560 => line.offset = Some(format!("G{}", whole()?)),
                541 => line.extended_offset = true,
                // The arc plane is XY, positions are absolute, and the
                // tool's length is taken up: the only settings the dialect
                // has for each, and the ones this reader assumes.
                170 | 900 | 430 => {}
                _ => return Err(bad()),
            },
            'M' => match whole()? {
                6 => line.tool_change = true,
                // Spindle, coolant and the end of the program move nothing.
                3 | 5 | 7 | 8 | 9 | 30 => {}
                _ => return Err(bad()),
            },
            'T' => line.tool = Some(whole()?),
            'X' => line.x = Some(value),
            'Y' => line.y = Some(value),
            'Z' => line.z = Some(value),
            'I' => line.i = Some(value),
            'J' => line.j = Some(value),
            'F' => line.f = Some(value),
            'P' => line.p = Some(value),
            // Line numbers, the spindle speed and the two offset registers
            // move nothing.
            'N' | 'S' | 'H' | 'D' => {}
            _ => return Err(bad()),
        }
    }
    Ok(line)
}

fn pose(at: [f64; 3]) -> Pose {
    Pose {
        tip: P3::new(at[0], at[1], at[2]),
        axis: V3::Z,
    }
}

impl Reader {
    fn offset_is(&mut self, offset: String) {
        if self.offset != offset {
            self.offset = offset;
            self.fresh = true;
        }
    }

    fn apply(&mut self, line: Line) -> Result<(), Fault> {
        if let Some(scale) = line.scale {
            self.scale = scale;
        }
        if line.tool_change {
            self.tool = Some(line.tool.ok_or(Fault::NoTool)?);
            self.title.clear();
            self.fresh = true;
        }
        if line.extended_offset {
            let p = line.p.ok_or(Fault::NoOffsetNumber)?;
            self.offset_is(format!("G54.1 P{p}"));
        } else if let Some(offset) = &line.offset {
            self.offset_is(offset.clone());
        }
        if let Some(title) = &line.title {
            self.title = title.clone();
            self.fresh = true;
        }
        if let Some(mode) = line.mode {
            self.mode = Some(mode);
        }
        if let Some(on) = line.compensate {
            self.compensate = on;
        }
        if let Some(f) = line.f {
            self.feed = Some(f * self.scale);
        }
        if line.x.is_none() && line.y.is_none() && line.z.is_none() {
            return Ok(());
        }

        let mode = self.mode.ok_or(Fault::NoMotionWord)?;
        let before = self.at;
        for (slot, word) in self.at.iter_mut().zip([line.x, line.y, line.z]) {
            if let Some(v) = word {
                *slot = Some(v * self.scale);
            }
        }
        let known = |at: [Option<f64>; 3]| Some([at[0]?, at[1]?, at[2]?]);
        let feed = match mode {
            Mode::Rapid => None,
            _ => Some(self.feed.ok_or(Fault::NoFeed)?),
        };
        let arc = matches!(mode, Mode::Clockwise | Mode::Counter);
        let (Some(from), Some(to)) = (known(before), known(self.at)) else {
            // A program opens by lifting before it has said where it is
            // across the table. Nothing can be drawn until it has.
            return if arc {
                Err(Fault::ArcFromNowhere)
            } else {
                Ok(())
            };
        };

        let points = if arc {
            let (Some(i), Some(j)) = (line.i, line.j) else {
                return Err(Fault::NoCentre);
            };
            let centre = [from[0] + i * self.scale, from[1] + j * self.scale];
            chords(from, to, centre, mode == Mode::Clockwise)?
        } else {
            vec![to]
        };

        let tool = self.tool.ok_or(Fault::NoToolYet)?;
        if self.fresh || self.program.sections.is_empty() {
            self.program.sections.push(Section {
                title: self.title.clone(),
                tool,
                offset: self.offset.clone(),
                legs: Vec::new(),
                compensated: 0,
            });
            self.fresh = false;
        }
        let section = self.program.sections.last_mut().expect("just ensured");
        let mut last = from;
        for p in points {
            section.legs.push(Leg {
                from: pose(last),
                to: pose(p),
                feed,
            });
            if feed.is_some() && self.compensate {
                section.compensated += 1;
            }
            last = p;
        }
        Ok(())
    }
}

/// The points that stand in for an arc in the XY plane, ending exactly on
/// its stated end. The third coordinate climbs evenly along the way.
fn chords(
    from: [f64; 3],
    to: [f64; 3],
    centre: [f64; 2],
    clockwise: bool,
) -> Result<Vec<[f64; 3]>, Fault> {
    let (sx, sy) = (from[0] - centre[0], from[1] - centre[1]);
    let (ex, ey) = (to[0] - centre[0], to[1] - centre[1]);
    let start = sx.phypot(sy);
    let end = ex.phypot(ey);
    if (start - end).abs() > ARC_ENDS || start <= ARC_ENDS {
        return Err(Fault::ArcEnds { start, end });
    }
    let a0 = sy.patan2(sx);
    let a1 = ey.patan2(ex);
    let turn = std::f64::consts::TAU;
    // The sweep, positive counter-clockwise. An arc that ends where it
    // starts is a full circle.
    let mut sweep = if clockwise { a0 - a1 } else { a1 - a0 };
    if sweep <= 1e-12 {
        sweep += turn;
    }
    let step = 2.0 * (1.0 - (ARC_CHORD / start).min(1.0)).pacos();
    let n = (sweep / step).ceil().max(1.0) as usize;
    let sign = if clockwise { -1.0 } else { 1.0 };
    let mut out = Vec::with_capacity(n);
    for k in 1..n {
        let t = k as f64 / n as f64;
        let (s, c) = (a0 + sign * sweep * t).psin_cos();
        // The radius moves from one end's to the other's, so the last
        // chord meets the stated end without a kink.
        let r = start + (end - start) * t;
        out.push([
            centre[0] + r * c,
            centre[1] + r * s,
            from[2] + (to[2] - from[2]) * t,
        ]);
    }
    out.push(to);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str =
        "%\n(a program)\nG21\nG90 G54 G17\nM06 T5\nM03 S3000.000\nM08\nG00 G43 H5 Z25.000\n";

    fn read(body: &str) -> Program {
        Program::read(&format!("{HEAD}{body}")).expect("reads")
    }

    fn fault(body: &str) -> Fault {
        Program::read(&format!("{HEAD}{body}"))
            .expect_err("refused")
            .fault
    }

    fn tip(p: Pose) -> [f64; 3] {
        [p.tip.x, p.tip.y, p.tip.z]
    }

    #[test]
    fn nothing_is_drawn_until_the_program_has_said_where_it_is() {
        let p = read("G00 X1.000 Y2.000\nG00 Z5.000\nG01 Z-1.000 F300.000\n");
        let legs: Vec<&Leg> = p.legs().collect();
        assert_eq!(legs.len(), 2);
        assert_eq!(tip(legs[0].from), [1.0, 2.0, 25.0]);
        assert_eq!(tip(legs[0].to), [1.0, 2.0, 5.0]);
        assert_eq!(legs[0].feed, None);
        assert_eq!(tip(legs[1].to), [1.0, 2.0, -1.0]);
        assert_eq!(legs[1].feed, Some(300.0));
    }

    #[test]
    fn every_pose_stands_along_the_programs_z() {
        let p = read("G00 X0.000 Y0.000\nG01 X5.000 Z-1.000 F100.000\n");
        assert!(p.legs().all(|l| l.from.axis == V3::Z && l.to.axis == V3::Z));
    }

    #[test]
    fn a_feed_and_a_motion_word_carry_to_the_lines_after() {
        let p = read("G00 X0.000 Y0.000\nG01 X5.000 Y0.000 F800.000\nX5.000 Y5.000\n");
        let legs: Vec<&Leg> = p.legs().collect();
        assert_eq!(legs.len(), 2);
        assert_eq!(legs[1].feed, Some(800.0));
        assert_eq!(tip(legs[1].to), [5.0, 5.0, 25.0]);
    }

    #[test]
    fn a_title_or_a_tool_change_opens_a_section() {
        let p = read(
            "(--- floor: Top with T5 ---)\nG00 X0.000 Y0.000\nG01 X5.000 F100.000\n\
             (a remark)\nG01 X6.000\n\
             (--- side: Notch with T5 ---)\nG01 X7.000\n\
             M06 T2\nG01 X8.000\n",
        );
        let seen: Vec<(&str, u32, usize)> = p
            .sections
            .iter()
            .map(|s| (s.title.as_str(), s.tool, s.legs.len()))
            .collect();
        assert_eq!(
            seen,
            [
                ("floor: Top with T5", 5, 2),
                ("side: Notch with T5", 5, 1),
                ("", 2, 1)
            ]
        );
    }

    #[test]
    fn a_new_work_offset_opens_a_section_and_is_kept() {
        let p = read("G00 X0.000 Y0.000\nG55\nG00 X1.000\nG54.1 P7\nG00 X2.000\n");
        let offsets: Vec<&str> = p.sections.iter().map(|s| s.offset.as_str()).collect();
        assert_eq!(offsets, ["G55", "G54.1 P7"]);
    }

    #[test]
    fn inches_are_read_as_millimetres() {
        let p = read("G20\nG00 X1.000 Y0.000 Z1.000\nG01 X2.000 F10.000\n");
        let leg = p.legs().last().expect("a leg");
        assert_eq!(tip(leg.to), [50.8, 0.0, 25.4]);
        assert_eq!(leg.feed, Some(254.0));
    }

    #[test]
    fn legs_written_for_the_control_to_offset_are_counted() {
        let p = read(
            "G00 X0.000 Y0.000\nG01 G41 D5 X5.000 F100.000\nG01 X6.000\nG01 G40 X7.000\nG01 X8.000\n",
        );
        assert_eq!(p.sections[0].compensated, 2);
        assert_eq!(p.sections[0].legs.len(), 4);
    }

    #[test]
    fn a_comment_may_hold_brackets_of_its_own() {
        let p = read(
            "(--- end points: A (cbore 16.000), B (cbore 16.000) with T4 ---)\n\
             G00 X0.000 Y0.000\nG00 (lift (a little)) Z9.000\n",
        );
        assert_eq!(
            p.sections[0].title,
            "end points: A (cbore 16.000), B (cbore 16.000) with T4"
        );
        assert_eq!(tip(p.sections[0].legs[0].to), [0.0, 0.0, 9.0]);
        assert_eq!(fault("G00 X1.0 (one (two)\n"), Fault::OpenComment);
    }

    #[test]
    fn a_remark_in_square_brackets_joins_the_title() {
        let p = read("G00 X0.000 Y0.000\n(--- copy: T with T9 ---) [inner bowl]\nG00 X1.000\n");
        assert_eq!(p.sections[0].title, "copy: T with T9 [inner bowl]");
        assert_eq!(fault("G00 X1.0 [oops\n"), Fault::OpenComment);
    }

    #[test]
    fn line_numbers_are_skipped() {
        let p = read("N10 G00 X0.000 Y0.000\nN15 (--- floor ---)\nN20 G01 X1.000 F5.000\n");
        assert_eq!(p.sections.len(), 1);
        assert_eq!(p.sections[0].title, "floor");
        assert_eq!(p.sections[0].legs.len(), 1);
    }

    #[test]
    fn an_arc_stays_within_the_chord_tolerance_and_ends_on_its_end() {
        let p = read("G00 X10.000 Y0.000\nG03 X0.000 Y10.000 I-10.000 J0.000 F100.000\n");
        let legs: Vec<&Leg> = p.legs().collect();
        assert!(legs.len() > 8);
        assert_eq!(tip(legs.last().unwrap().to), [0.0, 10.0, 25.0]);
        for l in &legs {
            let mid = [
                (l.from.tip.x + l.to.tip.x) / 2.0,
                (l.from.tip.y + l.to.tip.y) / 2.0,
            ];
            let r = mid[0].phypot(mid[1]);
            assert!((10.0 - ARC_CHORD - 1e-9..=10.0 + 1e-9).contains(&r), "{r}");
            // Counter-clockwise from +X stays in the first quarter.
            assert!(mid[0] > 0.0 && mid[1] > 0.0);
        }
    }

    #[test]
    fn a_clockwise_arc_goes_the_other_way_round() {
        let p = read("G00 X10.000 Y0.000\nG02 X0.000 Y10.000 I-10.000 J0.000 F100.000\n");
        let length: f64 = p.legs().map(Leg::length).sum();
        let three_quarters = 1.5 * std::f64::consts::PI * 10.0;
        assert!((length - three_quarters).abs() < 0.01, "{length}");
        assert!(p.legs().any(|l| l.to.tip.y < -9.0));
    }

    #[test]
    fn an_arc_back_to_its_start_is_a_full_circle() {
        let p = read("G00 X10.000 Y0.000\nG03 X10.000 Y0.000 I-10.000 J0.000 F100.000\n");
        let length: f64 = p.legs().map(Leg::length).sum();
        assert!(
            (length - std::f64::consts::TAU * 10.0).abs() < 0.01,
            "{length}"
        );
    }

    #[test]
    fn an_arc_that_climbs_climbs_evenly() {
        let p = read("G00 X10.000 Y0.000\nG03 X-10.000 Y0.000 Z15.000 I-10.000 J0.000 F100.000\n");
        let legs: Vec<&Leg> = p.legs().collect();
        let half = legs[legs.len() / 2 - 1].to.tip.z;
        assert!((half - 20.0).abs() < 0.2, "{half}");
        assert_eq!(legs.last().unwrap().to.tip.z, 15.0);
    }

    #[test]
    fn what_the_reader_does_not_know_it_refuses() {
        assert_eq!(fault("G91\n"), Fault::Word("G91".into()));
        assert_eq!(fault("G18\n"), Fault::Word("G18".into()));
        assert_eq!(fault("M98 P100\n"), Fault::Word("M98".into()));
        assert_eq!(fault("G00 A90.000\n"), Fault::Word("A90.000".into()));
        assert_eq!(fault("G00 Xabc\n"), Fault::Word("Xabc".into()));
        assert_eq!(fault("G00 X1.0 (oops\n"), Fault::OpenComment);
    }

    #[test]
    fn a_move_that_cannot_be_drawn_is_refused() {
        assert_eq!(fault("G00 X0.000 Y0.000\nG01 X1.000\n"), Fault::NoFeed);
        assert_eq!(fault("M06\n"), Fault::NoTool);
        assert_eq!(fault("G54.1\n"), Fault::NoOffsetNumber);
        assert_eq!(
            fault("G00 X0.000 Y0.000\nG03 X1.000 Y1.000 F5.000\n"),
            Fault::NoCentre
        );
        assert_eq!(
            fault("G03 X1.000 Y1.000 I1.000 J0.000 F5.000\n"),
            Fault::ArcFromNowhere
        );
        assert!(matches!(
            fault("G00 X0.000 Y0.000\nG03 X9.000 Y0.000 I1.000 J0.000 F5.000\n"),
            Fault::ArcEnds { .. }
        ));
        let bare = Program::read("X1.000 Y1.000 Z1.000\nX2.000\n").expect_err("refused");
        assert_eq!((bare.line, bare.fault), (1, Fault::NoMotionWord));
        let no_tool = Program::read("G00 X1.000 Y1.000 Z1.000\nG00 X2.000\n").expect_err("refused");
        assert_eq!((no_tool.line, no_tool.fault), (2, Fault::NoToolYet));
    }
}
